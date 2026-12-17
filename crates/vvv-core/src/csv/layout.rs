// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Column layout: Stage 1 axis classification and profile-driven x/y/ohlc mapping.

use crate::datetime::{self, Zone};
use crate::profile::{DateTimeOptions, ParsingOptions, SeriesMapping};
use crate::{AxisKind, KeyKind, Point};

use super::error::{CsvError, RowError, parse_error, truncate_value};
use super::records::Record;
use super::values::{parse_datetime, parse_number, parse_number_at};

pub(super) fn classify(
    rows: &[(usize, Vec<&str>)],
) -> Result<(AxisKind, KeyKind, Vec<String>), CsvError> {
    if rows.iter().all(|(_, fields)| fields.len() == 1) {
        return Ok((AxisKind::DiscreteIndexed, KeyKind::Number, Vec::new()));
    }

    let Some((line, fields)) = rows.first() else {
        return Err(CsvError::Empty);
    };
    let Some(first) = fields.first() else {
        return Err(parse_error(*line, 1, "", "empty row"));
    };

    if first.parse::<f64>().is_ok() {
        return Ok((AxisKind::ContinuousNumeric, KeyKind::Number, Vec::new()));
    }
    if datetime::parse(first, None, Zone::Utc, None).is_some() {
        return Ok((AxisKind::ContinuousDateTime, KeyKind::Timestamp, Vec::new()));
    }

    let mut categories = Vec::with_capacity(rows.len());
    for (line, fields) in rows {
        let Some(key) = fields.first() else {
            return Err(parse_error(*line, 1, "", "empty row"));
        };
        if key.is_empty() {
            return Err(parse_error(*line, 1, "", "empty category key"));
        }
        categories.push((*key).to_string());
    }
    Ok((AxisKind::Categorical, KeyKind::Category, categories))
}

pub(super) fn parse_row(
    fields: &[&str],
    line: usize,
    index: usize,
    axis_kind: AxisKind,
) -> Result<Point, CsvError> {
    let Some(first) = fields.first() else {
        return Err(parse_error(line, 1, "", "empty row"));
    };

    if fields.len() == 1 {
        let y = parse_number(first, line, 1, "y")?;
        return Ok(Point { x: index as f64, y });
    }

    if axis_kind == AxisKind::Categorical {
        let second = fields
            .get(1)
            .ok_or_else(|| parse_error(line, 2, "", "missing y value"))?;
        let y = parse_number(second, line, 2, "y")?;
        return Ok(Point { x: index as f64, y });
    }

    let x = if axis_kind == AxisKind::ContinuousDateTime {
        datetime::parse(first, None, Zone::Utc, None)
            .ok_or_else(|| parse_error(line, 1, truncate_value(first), "invalid x timestamp"))?
    } else {
        parse_number(first, line, 1, "x")?
    };
    let second = fields
        .get(1)
        .ok_or_else(|| parse_error(line, 2, "", "missing y value"))?;
    let y = parse_number(second, line, 2, "y")?;
    Ok(Point { x, y })
}

/// Resolved x/y column mapping for one profile.
pub(super) struct Layout {
    /// X column, or `None` when X is the row position.
    pub(super) x: Option<usize>,
    /// Y columns in mapping order.
    pub(super) y: Vec<Column>,
    /// OHLC columns in open, high, low, close order.
    pub(super) ohlc: Option<[Column; 4]>,
    /// Optional volume column for the OHLC bars.
    pub(super) volume: Option<Column>,
    /// Role of the horizontal axis.
    pub(super) axis_kind: AxisKind,
}

/// One mapped Y column and its display name.
pub(super) struct Column {
    pub(super) index: usize,
    pub(super) name: String,
}

impl Layout {
    pub(super) fn resolve(
        mapping: &SeriesMapping,
        parsing: &ParsingOptions,
        headers: Option<&[String]>,
        ncols: usize,
        first: Option<&Record>,
    ) -> Result<Self, CsvError> {
        if ncols == 0 {
            return Err(CsvError::Empty);
        }

        let datetime_mode = mapping.datetime_column.is_some()
            || parsing.datetime.format.is_some()
            || parsing.datetime.epoch.is_some()
            || mapping.x.kind == Some(AxisKind::ContinuousDateTime);

        let x_ref = mapping
            .x
            .column
            .as_deref()
            .or(mapping.datetime_column.as_deref());

        let mut x = match x_ref {
            Some(reference) => Some(resolve_column(reference, headers, ncols)?),
            None if ncols <= 1 && mapping.y.is_empty() => None,
            None => Some(0),
        };
        if mapping.x.kind == Some(AxisKind::DiscreteIndexed) {
            x = None;
        }

        if !mapping.ohlc.is_empty() && mapping.ohlc.len() != 4 {
            return Err(CsvError::Profile(
                "ohlc needs exactly four columns (open,high,low,close)".to_string(),
            ));
        }
        if mapping.volume.is_some() && mapping.ohlc.is_empty() {
            return Err(CsvError::Profile(
                "volume requires four ohlc columns".to_string(),
            ));
        }
        if !mapping.ohlc.is_empty() && !mapping.y.is_empty() {
            return Err(CsvError::Profile(
                "ohlc and y cannot be combined".to_string(),
            ));
        }

        let ohlc = resolve_ohlc(mapping, headers, ncols, x)?;
        let volume = resolve_volume(mapping, headers, ncols, x, ohlc.as_ref())?;
        let y = if ohlc.is_some() {
            Vec::new()
        } else {
            resolve_y(mapping, headers, ncols, x)?
        };

        let first_x = x
            .and_then(|index| first.and_then(|record| record.fields.get(index)))
            .map(String::as_str);
        let axis_kind = match mapping.x.kind {
            Some(kind) => kind,
            None if x.is_none() => AxisKind::DiscreteIndexed,
            None if datetime_mode => AxisKind::ContinuousDateTime,
            None => infer_kind(first_x, &parsing.datetime),
        };
        if ohlc.is_some() && axis_kind != AxisKind::ContinuousDateTime {
            return Err(CsvError::Profile(
                "ohlc requires a datetime X axis; pass datetime-column=<col>, epoch=<s|ms>, or x-kind=continuous-datetime"
                    .to_string(),
            ));
        }

        Ok(Self {
            x,
            y,
            ohlc,
            volume,
            axis_kind,
        })
    }

    pub(super) fn domain_key(&self) -> KeyKind {
        match self.axis_kind {
            AxisKind::Categorical => KeyKind::Category,
            AxisKind::ContinuousDateTime => KeyKind::Timestamp,
            AxisKind::ContinuousNumeric | AxisKind::DiscreteIndexed | AxisKind::Xy => {
                KeyKind::Number
            }
        }
    }

    pub(super) fn parse_row(
        &self,
        record: &Record,
        parsing: &ParsingOptions,
        position: usize,
        category_position: usize,
    ) -> Result<(f64, Vec<f64>, Option<String>), RowError> {
        let mut category = None;
        let x = match self.x {
            None => position as f64,
            Some(index) => {
                let raw = field(record, index)?;
                match self.axis_kind {
                    AxisKind::Categorical => {
                        if raw.is_empty() {
                            return Err(row_error(record.line, index, raw, "empty category key"));
                        }
                        category = Some(raw.to_string());
                        category_position as f64
                    }
                    AxisKind::ContinuousDateTime => {
                        parse_datetime(raw, &parsing.datetime, record.line, index)?
                    }
                    AxisKind::ContinuousNumeric | AxisKind::DiscreteIndexed | AxisKind::Xy => {
                        parse_number_at(raw, parsing.number_locale.as_deref(), record.line, index)?
                    }
                }
            }
        };

        let mut values = Vec::with_capacity(self.y.len());
        for column in &self.y {
            let raw = field(record, column.index)?;
            values.push(parse_number_at(
                raw,
                parsing.number_locale.as_deref(),
                record.line,
                column.index,
            )?);
        }
        Ok((x, values, category))
    }

    pub(super) fn parse_bar(
        &self,
        record: &Record,
        parsing: &ParsingOptions,
    ) -> Result<(f64, [f64; 4], Option<f64>), RowError> {
        let Some(ohlc) = &self.ohlc else {
            return Err(row_error(record.line, 0, "", "ohlc mapping missing"));
        };
        let Some(index) = self.x else {
            return Err(row_error(record.line, 0, "", "ohlc requires an x column"));
        };
        let time = parse_datetime(field(record, index)?, &parsing.datetime, record.line, index)?;

        let mut raws = [""; 4];
        let mut values = [0.0; 4];
        for ((slot, raw), column) in values.iter_mut().zip(raws.iter_mut()).zip(ohlc) {
            let value = field(record, column.index)?;
            *raw = value;
            *slot = parse_number_at(
                value,
                parsing.number_locale.as_deref(),
                record.line,
                column.index,
            )?;
        }

        let [open, high, low, close] = values;
        if high < open.max(close) {
            return Err(row_error(
                record.line,
                ohlc[1].index,
                raws[1],
                "high is below open and close",
            ));
        }
        if low > open.min(close) {
            return Err(row_error(
                record.line,
                ohlc[2].index,
                raws[2],
                "low is above open and close",
            ));
        }

        let volume = match &self.volume {
            Some(column) => Some(parse_number_at(
                field(record, column.index)?,
                parsing.number_locale.as_deref(),
                record.line,
                column.index,
            )?),
            None => None,
        };
        Ok((time, values, volume))
    }
}

fn infer_kind(raw: Option<&str>, datetime: &DateTimeOptions) -> AxisKind {
    let Some(raw) = raw else {
        return AxisKind::ContinuousNumeric;
    };
    if raw.parse::<f64>().is_ok() {
        return AxisKind::ContinuousNumeric;
    }
    if datetime::parse(
        raw,
        datetime.format.as_deref(),
        datetime.zone,
        datetime.epoch,
    )
    .is_some()
    {
        return AxisKind::ContinuousDateTime;
    }
    AxisKind::Categorical
}

/// Resolves one column reference shared by `open` options and `table hide=`.
///
/// An exact, unique header name wins; otherwise a whole number is a 1-based
/// column number. A name shared by several columns is rejected as ambiguous so
/// a reference never silently picks one of them.
pub fn resolve_column_ref(
    reference: &str,
    headers: Option<&[String]>,
    ncols: usize,
) -> Result<usize, String> {
    if let Some(headers) = headers {
        let mut matches = headers
            .iter()
            .enumerate()
            .filter(|(_, name)| name.as_str() == reference);
        match (matches.next(), matches.next()) {
            (Some((index, _)), None) => return Ok(index),
            (Some(_), Some(_)) => {
                return Err(format!(
                    "ambiguous column `{reference}`; use a 1-based column number"
                ));
            }
            (None, _) => {}
        }
    }
    if let Ok(number) = reference.parse::<usize>() {
        if (1..=ncols).contains(&number) {
            return Ok(number - 1);
        }
        return Err(format!(
            "column number `{reference}` is out of range 1..={ncols}"
        ));
    }
    Err(format!("unknown column `{reference}`"))
}

fn resolve_column(
    reference: &str,
    headers: Option<&[String]>,
    ncols: usize,
) -> Result<usize, CsvError> {
    resolve_column_ref(reference, headers, ncols).map_err(CsvError::Profile)
}

fn resolve_ohlc(
    mapping: &SeriesMapping,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
) -> Result<Option<[Column; 4]>, CsvError> {
    if mapping.ohlc.is_empty() {
        return Ok(None);
    }
    let mut columns: Vec<Column> = Vec::with_capacity(4);
    for reference in &mapping.ohlc {
        let index = resolve_column(reference, headers, ncols)?;
        if Some(index) == x {
            return Err(CsvError::Profile(format!(
                "x and ohlc map to the same column `{reference}`"
            )));
        }
        if columns.iter().any(|column| column.index == index) {
            return Err(CsvError::Profile(format!(
                "duplicate ohlc column `{reference}`"
            )));
        }
        columns.push(Column {
            index,
            name: column_name(index, headers, Some(reference)),
        });
    }
    let columns: [Column; 4] = columns.try_into().map_err(|_| {
        CsvError::Profile("ohlc needs exactly four columns (open,high,low,close)".to_string())
    })?;
    Ok(Some(columns))
}

fn resolve_volume(
    mapping: &SeriesMapping,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
    ohlc: Option<&[Column; 4]>,
) -> Result<Option<Column>, CsvError> {
    let Some(reference) = &mapping.volume else {
        return Ok(None);
    };
    let index = resolve_column(reference, headers, ncols)?;
    if Some(index) == x {
        return Err(CsvError::Profile(format!(
            "x and volume map to the same column `{reference}`"
        )));
    }
    if ohlc.is_some_and(|columns| columns.iter().any(|column| column.index == index)) {
        return Err(CsvError::Profile(format!(
            "duplicate volume column `{reference}`"
        )));
    }
    Ok(Some(Column {
        index,
        name: column_name(index, headers, Some(reference)),
    }))
}

fn resolve_y(
    mapping: &SeriesMapping,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
) -> Result<Vec<Column>, CsvError> {
    if mapping.y.is_empty() {
        let index = auto_y(mapping, headers, ncols, x)?;
        return Ok(vec![Column {
            index,
            name: column_name(index, headers, None),
        }]);
    }

    let mut columns: Vec<Column> = Vec::with_capacity(mapping.y.len());
    for reference in &mapping.y {
        let index = resolve_column(reference, headers, ncols)?;
        if Some(index) == x {
            return Err(CsvError::Profile(format!(
                "x and y map to the same column `{reference}`"
            )));
        }
        if columns.iter().any(|column| column.index == index) {
            return Err(CsvError::Profile(format!(
                "duplicate y column `{reference}`"
            )));
        }
        columns.push(Column {
            index,
            name: column_name(index, headers, Some(reference)),
        });
    }
    Ok(columns)
}

fn column_name(index: usize, headers: Option<&[String]>, fallback: Option<&str>) -> String {
    headers
        .and_then(|headers| headers.get(index))
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .or_else(|| fallback.map(str::to_string))
        .unwrap_or_else(|| format!("column {index}"))
}

/// Table column names: header text where present, else `column_1..N`.
pub(super) fn table_columns(header: Option<&[String]>, ncols: usize) -> Vec<String> {
    (0..ncols)
        .map(|index| {
            header
                .and_then(|header| header.get(index))
                .map(|name| name.trim())
                .filter(|name| !name.is_empty())
                .map_or_else(|| format!("column_{}", index + 1), str::to_string)
        })
        .collect()
}

/// One table row padded to `ncols` with empty cells for missing fields.
pub(super) fn padded_row<S: AsRef<str>>(fields: &[S], ncols: usize) -> Vec<String> {
    let mut row: Vec<String> = fields
        .iter()
        .map(|field| field.as_ref().to_string())
        .collect();
    row.resize(ncols, String::new());
    row
}

fn auto_y(
    mapping: &SeriesMapping,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
) -> Result<usize, CsvError> {
    let excluded: Vec<usize> = mapping
        .exclude
        .iter()
        .filter_map(|reference| resolve_column(reference, headers, ncols).ok())
        .collect();
    (0..ncols)
        .find(|index| Some(*index) != x && !excluded.contains(index))
        .ok_or_else(|| CsvError::Profile("no column available for y".to_string()))
}

pub(super) fn field(record: &Record, index: usize) -> Result<&str, RowError> {
    record
        .fields
        .get(index)
        .map(String::as_str)
        .ok_or_else(|| row_error(record.line, index, "", "missing column"))
}

pub(super) fn row_error(
    line: usize,
    index: usize,
    raw: &str,
    message: impl Into<String>,
) -> RowError {
    RowError {
        line,
        column: index + 1,
        value: truncate_value(raw),
        message: message.into(),
    }
}
