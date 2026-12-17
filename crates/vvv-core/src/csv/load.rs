// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Public entry points: reading a file, raw table parsing and profile mapping.

use std::fs;
use std::path::Path;

use crate::profile::{ParsingOptions, ParsingProfile, SeriesMapping};
use crate::{AxisKind, Dataset, NamedSeries, OhlcBars, Point, Series, TableData};

use super::error::{CsvError, ParseSummary, ProfileParse, record_row_error};
use super::layout::{Layout, classify, padded_row, parse_row, row_error, table_columns};
use super::records::{Record, collect_records, resolve_delimiter, split_fields};
use super::values::{parse_datetime, parse_number_at};

/// Raw table rows with their physical line numbers.
pub(crate) struct RawTable {
    pub(crate) columns: Vec<String>,
    pub(crate) headers: Option<Vec<String>>,
    pub(crate) rows: Vec<Record>,
    pub(crate) ncols: usize,
}

/// Reads and parses a local CSV file into a [`Series`].
///
/// # Errors
///
/// [`CsvError::Io`] when the file cannot be read, or a parse error from
/// [`parse`].
pub fn load(path: &Path) -> Result<Series, CsvError> {
    let text = read(path)?;
    parse(&text)
}

/// Reads and parses a local CSV file by applying a [`ParsingProfile`].
///
/// # Errors
///
/// [`CsvError::Io`] when the file cannot be read, or any error from
/// [`parse_with_profile`].
pub fn load_with_profile(path: &Path, profile: &ParsingProfile) -> Result<ProfileParse, CsvError> {
    let text = read(path)?;
    parse_with_profile(&text, profile)
}

/// Reads a local CSV file, keeping the raw rows next to the series.
///
/// # Errors
///
/// [`CsvError::Io`] when the file cannot be read, or any error from
/// [`parse_with_table`].
pub fn load_with_table(path: &Path) -> Result<(Series, TableData), CsvError> {
    let text = read(path)?;
    parse_with_table(&text)
}

fn read(path: &Path) -> Result<String, CsvError> {
    fs::read_to_string(path).map_err(|error| CsvError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

/// Parses CSV text into a [`Series`] using Stage 1 auto-detection.
///
/// # Errors
///
/// [`CsvError::Parse`] for invalid, empty, or non-finite numeric fields, and
/// [`CsvError::Empty`] when no data rows remain after headers and comments.
pub fn parse(text: &str) -> Result<Series, CsvError> {
    parse_with_table(text).map(|(series, _)| series)
}

/// Parses CSV text with Stage 1 auto-detection and keeps the raw rows.
///
/// # Errors
///
/// [`CsvError::Parse`] for invalid, empty, or non-finite numeric fields, and
/// [`CsvError::Empty`] when no data rows remain after headers and comments.
pub fn parse_with_table(text: &str) -> Result<(Series, TableData), CsvError> {
    let mut rows: Vec<(usize, Vec<&str>)> = Vec::new();
    let mut header: Option<Vec<String>> = None;
    let mut first_row = true;

    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let fields = split_fields(line);
        if first_row {
            first_row = false;
            // A first row with no numeric field is a header.
            if fields.iter().all(|field| field.parse::<f64>().is_err()) {
                header = Some(fields.iter().map(|field| (*field).to_string()).collect());
                continue;
            }
        }
        rows.push((line_number, fields));
    }

    if rows.is_empty() {
        return Err(CsvError::Empty);
    }

    let (axis_kind, domain_key, categories) = classify(&rows)?;
    let mut points = Vec::with_capacity(rows.len());
    for (index, (line, fields)) in rows.iter().enumerate() {
        points.push(parse_row(fields, *line, index, axis_kind)?);
    }
    let series = Series::with_categories(points, axis_kind, domain_key, categories);

    let ncols = rows
        .iter()
        .map(|(_, fields)| fields.len())
        .max()
        .unwrap_or(0)
        .max(header.as_ref().map_or(0, Vec::len));
    // The no-profile parser reads X from the first column and Y from the second.
    let x = (ncols > 1).then_some(0);
    let series_column = usize::from(ncols > 1);
    let table = TableData::new(
        table_columns(header.as_deref(), ncols),
        rows.iter()
            .map(|(_, fields)| padded_row(fields, ncols))
            .collect(),
        x,
        vec![series_column],
    );
    Ok((series, table))
}

/// Parses CSV text into one series by applying a [`ParsingProfile`].
///
/// Honors the parsing section (delimiter, quote, comment, trim, header,
/// datetime template/zone/epoch, locale and on-error) and the mapping section.
///
/// # Errors
///
/// [`CsvError::Parse`] on the first malformed row in abort mode,
/// [`CsvError::Profile`] for an unsatisfiable column mapping, and
/// [`CsvError::Empty`] when no data rows parse.
pub fn parse_with_profile(text: &str, profile: &ParsingProfile) -> Result<ProfileParse, CsvError> {
    let raw = parse_table_only(text, &profile.parsing)?;
    apply_mapping_to_raw(&raw, &profile.parsing, &profile.mapping)
}

/// Parses CSV text into a raw table without applying any series mapping.
pub(crate) fn parse_table_only(text: &str, parsing: &ParsingOptions) -> Result<RawTable, CsvError> {
    let delimiter = resolve_delimiter(text, &parsing.format);
    let records = collect_records(text, &parsing.format, delimiter.as_deref());

    let (headers, data_start) = if parsing.format.header {
        match records.first() {
            Some(record) => (Some(record.fields.clone()), 1),
            None => return Err(CsvError::Empty),
        }
    } else {
        (None, 0)
    };
    let ncols = records
        .iter()
        .map(|record| record.fields.len())
        .max()
        .unwrap_or(0);
    if ncols == 0 {
        return Err(CsvError::Empty);
    }
    let rows: Vec<Record> = records.into_iter().skip(data_start).collect();
    if rows.is_empty() {
        return Err(CsvError::Empty);
    }

    Ok(RawTable {
        columns: table_columns(headers.as_deref(), ncols),
        headers,
        rows,
        ncols,
    })
}

/// Raw table view of already-parsed rows (for mapping reuse without re-reading).
pub(crate) fn raw_from_table(table: &TableData, parsing: &ParsingOptions) -> RawTable {
    let header = parsing.format.header && !table.columns.is_empty();
    let headers = header.then(|| table.columns.clone());
    let offset = if header { 2 } else { 1 };
    RawTable {
        columns: table.columns.clone(),
        headers,
        rows: table
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| Record {
                line: index + offset,
                fields: row.clone(),
            })
            .collect(),
        ncols: table.columns.len(),
    }
}

/// Builds the raw [`TableData`] snapshot with no mapped columns.
pub(crate) fn raw_table_data(raw: &RawTable) -> TableData {
    TableData::new(
        raw.columns.clone(),
        raw.rows
            .iter()
            .map(|record| padded_row(&record.fields, raw.ncols))
            .collect(),
        None,
        Vec::new(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColumnKind {
    Numeric,
    DateTime,
    Text,
}

fn cell_kind(raw: &str, parsing: &ParsingOptions) -> ColumnKind {
    if raw.is_empty() {
        return ColumnKind::Text;
    }
    let datetime_first = parsing.datetime.epoch.is_some()
        || parsing
            .datetime
            .format
            .as_deref()
            .is_some_and(|format| !format.is_empty());
    if datetime_first && parse_datetime(raw, &parsing.datetime, 0, 0).is_ok() {
        return ColumnKind::DateTime;
    }
    if parse_number_at(raw, parsing.number_locale.as_deref(), 0, 0).is_ok() {
        return ColumnKind::Numeric;
    }
    if parse_datetime(raw, &parsing.datetime, 0, 0).is_ok() {
        return ColumnKind::DateTime;
    }
    ColumnKind::Text
}

fn column_kinds(raw: &RawTable, parsing: &ParsingOptions) -> Vec<ColumnKind> {
    (0..raw.ncols)
        .map(|column| {
            raw.rows
                .first()
                .and_then(|row| row.fields.get(column))
                .map_or(ColumnKind::Text, |value| cell_kind(value, parsing))
        })
        .collect()
}

/// Validates every cell against the column type inferred from the first row.
pub(crate) fn validate_raw(
    raw: &RawTable,
    parsing: &ParsingOptions,
) -> Result<ParseSummary, CsvError> {
    let kinds = column_kinds(raw, parsing);
    let mut summary = ParseSummary::default();
    for row in &raw.rows {
        let error = if row.fields.len() < raw.ncols {
            Some(row_error(row.line, row.fields.len(), "", "missing column"))
        } else {
            let mut first = None;
            for (column, kind) in kinds.iter().enumerate() {
                let value = row.fields.get(column).map_or("", String::as_str);
                let result = match kind {
                    ColumnKind::Numeric => {
                        parse_number_at(value, parsing.number_locale.as_deref(), row.line, column)
                            .map(|_| ())
                    }
                    ColumnKind::DateTime => {
                        parse_datetime(value, &parsing.datetime, row.line, column).map(|_| ())
                    }
                    ColumnKind::Text => Ok(()),
                };
                if let Err(error) = result {
                    first = Some(error);
                    break;
                }
            }
            first
        };
        if let Some(error) = error {
            record_row_error(error, parsing.on_error, &mut summary)?;
        } else {
            summary.parsed += 1;
        }
    }
    Ok(summary)
}

/// Strict automatic mapping: only the two unambiguous cases from the model.
pub(crate) fn detect_auto_mapping(
    raw: &RawTable,
    parsing: &ParsingOptions,
) -> Option<SeriesMapping> {
    let kinds = column_kinds(raw, parsing);
    if raw.ncols == 1 && kinds.first() == Some(&ColumnKind::Numeric) {
        let mut mapping = SeriesMapping::default();
        mapping.x.kind = Some(AxisKind::DiscreteIndexed);
        return Some(mapping);
    }
    if raw.ncols == 2 {
        let time = kinds.iter().position(|kind| *kind == ColumnKind::DateTime);
        let numeric = kinds.iter().position(|kind| *kind == ColumnKind::Numeric);
        if let (Some(time), Some(_)) = (time, numeric)
            && kinds[1 - time] == ColumnKind::Numeric
        {
            let mut mapping = SeriesMapping::default();
            mapping.x.column = Some((time + 1).to_string());
            mapping.x.kind = Some(AxisKind::ContinuousDateTime);
            return Some(mapping);
        }
    }
    None
}

/// Applies a mapping to fresh raw rows (with their original line numbers).
pub(crate) fn apply_mapping_to_raw(
    raw: &RawTable,
    parsing: &ParsingOptions,
    mapping: &SeriesMapping,
) -> Result<ProfileParse, CsvError> {
    let headers = raw.headers.as_deref();
    let data = &raw.rows;
    let layout = Layout::resolve(mapping, parsing, headers, raw.ncols, data.first())?;

    let mut summary = ParseSummary::default();
    if layout.ohlc.is_some() {
        let mut bars = OhlcBars {
            time: Vec::with_capacity(data.len()),
            open: Vec::with_capacity(data.len()),
            high: Vec::with_capacity(data.len()),
            low: Vec::with_capacity(data.len()),
            close: Vec::with_capacity(data.len()),
            volume: layout
                .volume
                .as_ref()
                .map(|_| Vec::with_capacity(data.len())),
        };
        for record in data {
            match layout.parse_bar(record, parsing) {
                Ok((time, [open, high, low, close], volume)) => {
                    if bars.time.last().is_some_and(|&last| time <= last) {
                        let index = layout.x.unwrap_or(0);
                        let error = row_error(record.line, index, "", "timestamp must increase");
                        record_row_error(error, parsing.on_error, &mut summary)?;
                        continue;
                    }
                    bars.time.push(time);
                    bars.open.push(open);
                    bars.high.push(high);
                    bars.low.push(low);
                    bars.close.push(close);
                    if let (Some(values), Some(volume)) = (&mut bars.volume, volume) {
                        values.push(volume);
                    }
                    summary.parsed += 1;
                }
                Err(error) => record_row_error(error, parsing.on_error, &mut summary)?,
            }
        }
        if bars.is_empty() {
            return Err(CsvError::Empty);
        }
        let series_columns = layout
            .ohlc
            .iter()
            .flatten()
            .chain(layout.volume.iter())
            .map(|column| column.index)
            .collect();
        return Ok(ProfileParse {
            dataset: Dataset::new(
                String::new(),
                vec![NamedSeries::new("ohlc", Series::with_ohlc(bars))],
            ),
            table: TableData::new(
                raw.columns.clone(),
                data.iter()
                    .map(|record| padded_row(&record.fields, raw.ncols))
                    .collect(),
                layout.x,
                series_columns,
            ),
            summary,
        });
    }

    let mut points: Vec<Vec<Point>> = vec![Vec::with_capacity(data.len()); layout.y.len()];
    let mut categories = Vec::new();

    for record in data {
        match layout.parse_row(record, parsing, summary.parsed, categories.len()) {
            Ok((x, values, category)) => {
                if let Some(category) = category {
                    categories.push(category);
                }
                for (series_points, y) in points.iter_mut().zip(values) {
                    series_points.push(Point { x, y });
                }
                summary.parsed += 1;
            }
            Err(error) => record_row_error(error, parsing.on_error, &mut summary)?,
        }
    }

    if points.iter().all(Vec::is_empty) {
        return Err(CsvError::Empty);
    }

    let series = layout
        .y
        .iter()
        .zip(points)
        .map(|(column, points)| {
            NamedSeries::new(
                column.name.clone(),
                Series::with_categories(
                    points,
                    layout.axis_kind,
                    layout.domain_key(),
                    categories.clone(),
                ),
            )
        })
        .collect();

    Ok(ProfileParse {
        dataset: Dataset::new(String::new(), series),
        table: TableData::new(
            raw.columns.clone(),
            data.iter()
                .map(|record| padded_row(&record.fields, raw.ncols))
                .collect(),
            layout.x,
            layout.y.iter().map(|column| column.index).collect(),
        ),
        summary,
    })
}

/// Applies a mapping to an already stored table without re-reading the file.
pub(crate) fn apply_mapping_to_table(
    table: &TableData,
    parsing: &ParsingOptions,
    mapping: &SeriesMapping,
) -> Result<ProfileParse, CsvError> {
    let raw = raw_from_table(table, parsing);
    apply_mapping_to_raw(&raw, parsing, mapping)
}
