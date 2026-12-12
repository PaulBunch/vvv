// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Minimal CSV loader for local numeric series.
//!
//! The no-profile path ([`parse`] / [`load`]) keeps the Stage 1 behavior: each
//! non-empty line that does not start with `#` is one point, the delimiter is
//! `,`, `;`, or whitespace, and a first row with no numeric field is a header.
//!
//! The profile path ([`parse_with_profile`]) honors a [`ParsingProfile`]:
//! delimiter, quote, comment, trim, header detection, the datetime template /
//! zone / epoch from `datetime`, and the `abort` / `ignore` error policy.
//! Malformed rows carry `line`, `column`, the offending value and a message;
//! `ignore` collects a bounded summary instead of silently yielding `NaN`.
//!
//! shortcut: quoted fields may contain delimiters and doubled quotes but not
//! embedded newlines; add streaming records when such files appear.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::datetime::{self, Zone};
use crate::profile::{DateTimeOptions, FormatOptions, OnError, ParsingProfile};
use crate::{AxisKind, Dataset, KeyKind, NamedSeries, OhlcBars, Point, Series, TableData};

/// Maximum number of full malformed-row errors kept in a [`ParseSummary`].
pub const MAX_DETAILED_ERRORS: usize = 20;

/// Longest offending value kept in an error (matches binjr's ellipsis cap).
const MAX_VALUE_LEN: usize = 100;

/// Error from reading or parsing a CSV series.
#[derive(Debug)]
pub enum CsvError {
    /// The file could not be read.
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Operating-system error message.
        message: String,
    },
    /// A row could not be parsed.
    Parse {
        /// 1-based line number.
        line: usize,
        /// 1-based column number, or `0` when the row as a whole is wrong.
        column: usize,
        /// Truncated offending value, when there is one.
        value: String,
        /// What was wrong on that line.
        message: String,
    },
    /// The profile's column mapping cannot be satisfied.
    Profile(String),
    /// The file has no data rows.
    Empty,
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "cannot read {}: {message}", path.display()),
            Self::Parse {
                line,
                column,
                value,
                message,
            } => {
                write!(f, "line {line}")?;
                if *column > 0 {
                    write!(f, ", column {column}")?;
                }
                write!(f, ": {message}")?;
                if !value.is_empty() {
                    write!(f, " `{value}`")?;
                }
                Ok(())
            }
            Self::Profile(message) => write!(f, "invalid profile: {message}"),
            Self::Empty => f.write_str("no data rows"),
        }
    }
}

impl std::error::Error for CsvError {}

/// One malformed row with context for reporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowError {
    /// 1-based line number.
    pub line: usize,
    /// 1-based column number.
    pub column: usize,
    /// Truncated offending value.
    pub value: String,
    /// What was wrong on that row.
    pub message: String,
}

impl fmt::Display for RowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.line, self.column, self.message
        )?;
        if !self.value.is_empty() {
            write!(f, " `{}`", self.value)?;
        }
        Ok(())
    }
}

impl RowError {
    fn into_csv_error(self) -> CsvError {
        CsvError::Parse {
            line: self.line,
            column: self.column,
            value: self.value,
            message: self.message,
        }
    }
}

/// Bounded malformed-row summary for profile-driven parsing.
///
/// `errors` keeps the first [`MAX_DETAILED_ERRORS`] full errors; `error_count`
/// is the total, so the remainder can be reported as a counter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParseSummary {
    /// Rows that became points.
    pub parsed: usize,
    /// Rows skipped because they were malformed.
    pub skipped: usize,
    /// Total number of malformed rows (equal to `skipped` today).
    pub error_count: usize,
    /// The first [`MAX_DETAILED_ERRORS`] full errors.
    pub errors: Vec<RowError>,
}

impl fmt::Display for ParseSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "parsed {}, skipped {} ({} errors)",
            self.parsed, self.skipped, self.error_count
        )?;
        for error in &self.errors {
            write!(f, "\n{error}")?;
        }
        let hidden = self.error_count.saturating_sub(self.errors.len());
        if hidden > 0 {
            write!(f, "\n... {hidden} more errors")?;
        }
        Ok(())
    }
}

/// Applies the profile's `on-error` policy to one malformed row.
fn record_row_error(
    error: RowError,
    profile: &ParsingProfile,
    summary: &mut ParseSummary,
) -> Result<(), CsvError> {
    summary.error_count += 1;
    summary.skipped += 1;
    if summary.errors.len() < MAX_DETAILED_ERRORS {
        summary.errors.push(error.clone());
    }
    if profile.on_error == OnError::Abort {
        return Err(error.into_csv_error());
    }
    Ok(())
}

/// Successful result of profile-driven parsing.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileParse {
    /// One named series per mapped Y column.
    pub dataset: Dataset,
    /// Raw rows retained for read-only inspection.
    pub table: TableData,
    /// Parsed/skipped counts and the first malformed rows.
    pub summary: ParseSummary,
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
/// Honors `format` (delimiter, quote, comment, trim, header), the datetime
/// column/template/zone/epoch, and `on_error`. With [`OnError::Ignore`], bad
/// rows are skipped and summarized; with [`OnError::Abort`] the first bad row
/// is returned as [`CsvError::Parse`].
///
/// # Errors
///
/// [`CsvError::Parse`] on the first malformed row in abort mode,
/// [`CsvError::Profile`] for an unsatisfiable column mapping, and
/// [`CsvError::Empty`] when no data rows parse.
pub fn parse_with_profile(text: &str, profile: &ParsingProfile) -> Result<ProfileParse, CsvError> {
    let delimiter = resolve_delimiter(text, &profile.format);
    let records = collect_records(text, &profile.format, delimiter.as_deref());

    let (headers, data_start) = if profile.format.header {
        match records.first() {
            Some(record) => (Some(record.fields.as_slice()), 1),
            None => return Err(CsvError::Empty),
        }
    } else {
        (None, 0)
    };
    let data = &records[data_start..];
    if data.is_empty() {
        return Err(CsvError::Empty);
    }

    let ncols = records
        .iter()
        .map(|record| record.fields.len())
        .max()
        .unwrap_or(0);
    let layout = Layout::resolve(profile, headers, ncols, data.first())?;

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
            match layout.parse_bar(record, profile) {
                Ok((time, [open, high, low, close], volume)) => {
                    if bars.time.last().is_some_and(|&last| time <= last) {
                        let index = layout.x.unwrap_or(0);
                        let error = row_error(record.line, index, "", "timestamp must increase");
                        record_row_error(error, profile, &mut summary)?;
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
                Err(error) => record_row_error(error, profile, &mut summary)?,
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
                table_columns(headers, ncols),
                data.iter()
                    .map(|record| padded_row(&record.fields, ncols))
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
        match layout.parse_row(record, profile, summary.parsed, categories.len()) {
            Ok((x, values, category)) => {
                if let Some(category) = category {
                    categories.push(category);
                }
                for (series_points, y) in points.iter_mut().zip(values) {
                    series_points.push(Point { x, y });
                }
                summary.parsed += 1;
            }
            Err(error) => record_row_error(error, profile, &mut summary)?,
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
            table_columns(headers, ncols),
            data.iter()
                .map(|record| padded_row(&record.fields, ncols))
                .collect(),
            layout.x,
            layout.y.iter().map(|column| column.index).collect(),
        ),
        summary,
    })
}

fn classify(rows: &[(usize, Vec<&str>)]) -> Result<(AxisKind, KeyKind, Vec<String>), CsvError> {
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

fn split_fields(line: &str) -> Vec<&str> {
    let delimiter = if line.contains(',') {
        Some(',')
    } else if line.contains(';') {
        Some(';')
    } else {
        None
    };
    match delimiter {
        Some(delimiter) => line.split(delimiter).map(str::trim).collect(),
        None => line.split_whitespace().collect(),
    }
}

fn parse_row(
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

fn parse_number(raw: &str, line: usize, column: usize, axis: &str) -> Result<f64, CsvError> {
    if raw.is_empty() {
        return Err(parse_error(line, column, "", format!("empty {axis} value")));
    }
    let value: f64 = raw.parse().map_err(|_| {
        parse_error(
            line,
            column,
            truncate_value(raw),
            format!("invalid {axis} value"),
        )
    })?;
    if !value.is_finite() {
        return Err(parse_error(
            line,
            column,
            truncate_value(raw),
            format!("non-finite {axis} value"),
        ));
    }
    Ok(value)
}

fn parse_error(
    line: usize,
    column: usize,
    value: impl Into<String>,
    message: impl Into<String>,
) -> CsvError {
    CsvError::Parse {
        line,
        column,
        value: value.into(),
        message: message.into(),
    }
}

fn truncate_value(raw: &str) -> String {
    if raw.chars().count() <= MAX_VALUE_LEN {
        return raw.to_string();
    }
    let mut truncated: String = raw.chars().take(MAX_VALUE_LEN - 1).collect();
    truncated.push('…');
    truncated
}

/// One physical CSV record.
struct Record {
    line: usize,
    fields: Vec<String>,
}

/// Resolved x/y column mapping for one profile.
struct Layout {
    /// X column, or `None` when X is the row position.
    x: Option<usize>,
    /// Y columns in mapping order.
    y: Vec<Column>,
    /// OHLC columns in open, high, low, close order.
    ohlc: Option<[Column; 4]>,
    /// Optional volume column for the OHLC bars.
    volume: Option<Column>,
    /// Role of the horizontal axis.
    axis_kind: AxisKind,
}

/// One mapped Y column and its display name.
struct Column {
    index: usize,
    name: String,
}

impl Layout {
    fn resolve(
        profile: &ParsingProfile,
        headers: Option<&[String]>,
        ncols: usize,
        first: Option<&Record>,
    ) -> Result<Self, CsvError> {
        if ncols == 0 {
            return Err(CsvError::Empty);
        }

        let datetime_mode = profile.datetime.column.is_some()
            || profile.datetime.format.is_some()
            || profile.datetime.epoch.is_some()
            || profile.x.kind == Some(AxisKind::ContinuousDateTime);

        let x_ref = profile
            .x
            .column
            .as_deref()
            .or(profile.datetime.column.as_deref());

        let mut x = match x_ref {
            Some(reference) => Some(resolve_column(reference, headers, ncols)?),
            None if ncols <= 1 && profile.y.is_empty() => None,
            None => Some(0),
        };
        if profile.x.kind == Some(AxisKind::DiscreteIndexed) {
            x = None;
        }

        if !profile.ohlc.is_empty() && profile.ohlc.len() != 4 {
            return Err(CsvError::Profile(
                "ohlc needs exactly four columns (open,high,low,close)".to_string(),
            ));
        }
        if profile.volume.is_some() && profile.ohlc.is_empty() {
            return Err(CsvError::Profile(
                "volume requires four ohlc columns".to_string(),
            ));
        }
        if !profile.ohlc.is_empty() && !profile.y.is_empty() {
            return Err(CsvError::Profile(
                "ohlc and y cannot be combined".to_string(),
            ));
        }

        let ohlc = resolve_ohlc(profile, headers, ncols, x)?;
        let volume = resolve_volume(profile, headers, ncols, x, ohlc.as_ref())?;
        let y = if ohlc.is_some() {
            Vec::new()
        } else {
            resolve_y(profile, headers, ncols, x)?
        };

        let first_x = x
            .and_then(|index| first.and_then(|record| record.fields.get(index)))
            .map(String::as_str);
        let axis_kind = match profile.x.kind {
            Some(kind) => kind,
            None if x.is_none() => AxisKind::DiscreteIndexed,
            None if datetime_mode => AxisKind::ContinuousDateTime,
            None => infer_kind(first_x, &profile.datetime),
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

    fn domain_key(&self) -> KeyKind {
        match self.axis_kind {
            AxisKind::Categorical => KeyKind::Category,
            AxisKind::ContinuousDateTime => KeyKind::Timestamp,
            AxisKind::ContinuousNumeric | AxisKind::DiscreteIndexed | AxisKind::Xy => {
                KeyKind::Number
            }
        }
    }

    fn parse_row(
        &self,
        record: &Record,
        profile: &ParsingProfile,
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
                        parse_datetime(raw, profile, record.line, index)?
                    }
                    AxisKind::ContinuousNumeric | AxisKind::DiscreteIndexed | AxisKind::Xy => {
                        parse_number_at(raw, profile.number_locale.as_deref(), record.line, index)?
                    }
                }
            }
        };

        let mut values = Vec::with_capacity(self.y.len());
        for column in &self.y {
            let raw = field(record, column.index)?;
            values.push(parse_number_at(
                raw,
                profile.number_locale.as_deref(),
                record.line,
                column.index,
            )?);
        }
        Ok((x, values, category))
    }

    fn parse_bar(
        &self,
        record: &Record,
        profile: &ParsingProfile,
    ) -> Result<(f64, [f64; 4], Option<f64>), RowError> {
        let Some(ohlc) = &self.ohlc else {
            return Err(row_error(record.line, 0, "", "ohlc mapping missing"));
        };
        let Some(index) = self.x else {
            return Err(row_error(record.line, 0, "", "ohlc requires an x column"));
        };
        let time = parse_datetime(field(record, index)?, profile, record.line, index)?;

        let mut raws = [""; 4];
        let mut values = [0.0; 4];
        for ((slot, raw), column) in values.iter_mut().zip(raws.iter_mut()).zip(ohlc) {
            let value = field(record, column.index)?;
            *raw = value;
            *slot = parse_number_at(
                value,
                profile.number_locale.as_deref(),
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
                profile.number_locale.as_deref(),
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
    profile: &ParsingProfile,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
) -> Result<Option<[Column; 4]>, CsvError> {
    if profile.ohlc.is_empty() {
        return Ok(None);
    }
    let mut columns: Vec<Column> = Vec::with_capacity(4);
    for reference in &profile.ohlc {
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
    profile: &ParsingProfile,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
    ohlc: Option<&[Column; 4]>,
) -> Result<Option<Column>, CsvError> {
    let Some(reference) = &profile.volume else {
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
    profile: &ParsingProfile,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
) -> Result<Vec<Column>, CsvError> {
    if profile.y.is_empty() {
        let index = auto_y(profile, headers, ncols, x)?;
        return Ok(vec![Column {
            index,
            name: column_name(index, headers, None),
        }]);
    }

    let mut columns: Vec<Column> = Vec::with_capacity(profile.y.len());
    for reference in &profile.y {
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
fn table_columns(header: Option<&[String]>, ncols: usize) -> Vec<String> {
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
fn padded_row<S: AsRef<str>>(fields: &[S], ncols: usize) -> Vec<String> {
    let mut row: Vec<String> = fields
        .iter()
        .map(|field| field.as_ref().to_string())
        .collect();
    row.resize(ncols, String::new());
    row
}

fn auto_y(
    profile: &ParsingProfile,
    headers: Option<&[String]>,
    ncols: usize,
    x: Option<usize>,
) -> Result<usize, CsvError> {
    let excluded: Vec<usize> = profile
        .exclude
        .iter()
        .filter_map(|reference| resolve_column(reference, headers, ncols).ok())
        .collect();
    (0..ncols)
        .find(|index| Some(*index) != x && !excluded.contains(index))
        .ok_or_else(|| CsvError::Profile("no column available for y".to_string()))
}

fn field(record: &Record, index: usize) -> Result<&str, RowError> {
    record
        .fields
        .get(index)
        .map(String::as_str)
        .ok_or_else(|| row_error(record.line, index, "", "missing column"))
}

fn row_error(line: usize, index: usize, raw: &str, message: impl Into<String>) -> RowError {
    RowError {
        line,
        column: index + 1,
        value: truncate_value(raw),
        message: message.into(),
    }
}

fn parse_datetime(
    raw: &str,
    profile: &ParsingProfile,
    line: usize,
    index: usize,
) -> Result<f64, RowError> {
    datetime::parse(
        raw,
        profile.datetime.format.as_deref(),
        profile.datetime.zone,
        profile.datetime.epoch,
    )
    .ok_or_else(|| row_error(line, index, raw, "invalid timestamp"))
}

fn parse_number_at(
    raw: &str,
    locale: Option<&str>,
    line: usize,
    index: usize,
) -> Result<f64, RowError> {
    if raw.is_empty() {
        return Err(row_error(line, index, raw, "empty value"));
    }
    let normalized = normalize_number(raw, locale);
    let value: f64 = normalized
        .parse()
        .map_err(|_| row_error(line, index, raw, "invalid number"))?;
    if !value.is_finite() {
        return Err(row_error(line, index, raw, "non-finite number"));
    }
    Ok(value)
}

/// Normalizes a numeric cell for an explicit locale.
///
/// Without a locale the cell must already use `.` as the decimal separator.
/// With a locale, whitespace is dropped; a comma-decimal locale also treats
/// `.` as a thousands separator and converts `,` to `.`, while a dot-decimal
/// locale drops `,` thousands separators. Grouping is only stripped when it
/// forms valid 3-digit groups; otherwise the cell is left alone and fails to
/// parse instead of being silently concatenated.
fn normalize_number(raw: &str, locale: Option<&str>) -> String {
    let Some(locale) = locale else {
        return raw.to_string();
    };
    let compact: String = raw
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '\u{a0}')
        .collect();
    if decimal_separator(locale) == Some(',') {
        if compact.contains(',') && compact.contains('.') {
            strip_grouping(&compact, '.', ',').unwrap_or(compact)
        } else {
            compact.replace(',', ".")
        }
    } else if compact.contains(',') {
        strip_grouping(&compact, ',', '.').unwrap_or(compact)
    } else {
        compact
    }
}

/// Strips `grouping` from the integer part when it forms valid 3-digit groups,
/// keeping `decimal` as the only fraction separator.
fn strip_grouping(value: &str, grouping: char, decimal: char) -> Option<String> {
    let (integer, fraction) = match value.split_once(decimal) {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (value, None),
    };
    if fraction.is_some_and(|fraction| fraction.contains([grouping, decimal])) {
        return None;
    }
    if !has_valid_grouping(integer, grouping) {
        return None;
    }
    let integer = integer.replace(grouping, "");
    Some(match fraction {
        Some(fraction) => format!("{integer}.{fraction}"),
        None => integer,
    })
}

/// Whether `integer` has a sign, a 1-3 digit first group and 3-digit groups.
fn has_valid_grouping(integer: &str, separator: char) -> bool {
    let digits = integer.strip_prefix(['-', '+']).unwrap_or(integer);
    let mut groups = digits.split(separator);
    let Some(first) = groups.next() else {
        return false;
    };
    if first.is_empty() || first.len() > 3 || !first.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let mut grouped = false;
    for group in groups {
        grouped = true;
        if group.len() != 3 || !group.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
    }
    grouped
}

/// Decimal separator for a BCP-47 locale: `Some(',')` for the curated
/// comma-decimal languages below, `None` for the `.` default.
///
/// Curated subset of CLDR, not a full locale database.
fn decimal_separator(locale: &str) -> Option<char> {
    const COMMA_DECIMAL: [&str; 25] = [
        "ru", "de", "fr", "es", "pt", "it", "nl", "pl", "cs", "sk", "hu", "ro", "bg", "uk", "be",
        "sr", "hr", "sl", "tr", "id", "vi", "da", "no", "sv", "fi",
    ];
    let language = locale.split(['-', '_']).next().map(str::to_ascii_lowercase);
    let comma = language.is_some_and(|language| COMMA_DECIMAL.contains(&language.as_str()));
    comma.then_some(',')
}

fn resolve_delimiter(text: &str, format: &FormatOptions) -> Option<String> {
    if let Some(configured) = &format.delimiter {
        let decoded = configured.replace("\\t", "\t");
        if decoded.is_empty() || decoded == "space" {
            return None;
        }
        return Some(decoded);
    }
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = format.comment
            && line.starts_with(comment)
        {
            continue;
        }
        if line.contains(',') {
            return Some(",".to_string());
        }
        if line.contains(';') {
            return Some(";".to_string());
        }
        if line.contains('\t') {
            return Some("\t".to_string());
        }
        return None;
    }
    None
}

fn collect_records(text: &str, format: &FormatOptions, delimiter: Option<&str>) -> Vec<Record> {
    let mut records = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let content = if format.trim { raw.trim() } else { raw };
        if content.trim().is_empty() {
            continue;
        }
        if let Some(comment) = format.comment
            && content.trim_start().starts_with(comment)
        {
            continue;
        }
        let mut fields = split_line(content, delimiter, format.quote);
        if format.trim {
            for field in &mut fields {
                let trimmed = field.trim().to_string();
                *field = trimmed;
            }
        }
        records.push(Record { line, fields });
    }
    records
}

fn split_line(line: &str, delimiter: Option<&str>, quote: Option<char>) -> Vec<String> {
    let Some(delimiter) = delimiter else {
        return line.split_whitespace().map(str::to_string).collect();
    };
    let delim: Vec<char> = delimiter.chars().collect();
    let chars: Vec<char> = line.chars().collect();
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut index = 0;

    while index < chars.len() {
        let ch = chars[index];
        if in_quotes {
            if Some(ch) == quote {
                // Doubled quote inside a quoted field is a literal quote.
                if chars.get(index + 1) == Some(&ch) {
                    current.push(ch);
                    index += 2;
                    continue;
                }
                in_quotes = false;
                index += 1;
            } else {
                current.push(ch);
                index += 1;
            }
        } else if Some(ch) == quote {
            in_quotes = true;
            index += 1;
        } else if chars[index..].starts_with(&delim) {
            fields.push(std::mem::take(&mut current));
            index += delim.len();
        } else {
            current.push(ch);
            index += 1;
        }
    }

    fields.push(current);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Viewport;
    use crate::profile::ColumnRef;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn numeric_profile(x: &str, y: &str) -> ParsingProfile {
        ParsingProfile {
            x: ColumnRef {
                column: Some(x.to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec![y.to_string()],
            ..ParsingProfile::default()
        }
    }

    fn first_series(result: &ProfileParse) -> &Series {
        result.dataset.first_series().expect("first series")
    }

    fn locale_profile(locale: &str) -> ParsingProfile {
        ParsingProfile {
            format: FormatOptions {
                delimiter: Some(";".to_string()),
                ..FormatOptions::default()
            },
            number_locale: Some(locale.to_string()),
            ..numeric_profile("x", "y")
        }
    }

    fn ohlc_profile() -> ParsingProfile {
        ParsingProfile {
            x: ColumnRef {
                column: Some("time".to_string()),
                kind: Some(AxisKind::ContinuousDateTime),
            },
            ohlc: ["open", "high", "low", "close"]
                .iter()
                .map(|column| (*column).to_string())
                .collect(),
            volume: Some("volume".to_string()),
            ..ParsingProfile::default()
        }
    }

    #[test]
    fn parses_header_and_two_columns() -> TestResult {
        let series = parse("x,y\n0,1\n1,3\n2,5\n")?;
        assert_eq!(series.axis_kind(), AxisKind::ContinuousNumeric);
        assert_eq!(series.domain_key(), KeyKind::Number);
        assert_eq!(
            series.points(),
            [
                Point { x: 0.0, y: 1.0 },
                Point { x: 1.0, y: 3.0 },
                Point { x: 2.0, y: 5.0 },
            ]
        );
        Ok(())
    }

    #[test]
    fn classifies_iso_timestamp_x_and_keeps_row_order() -> TestResult {
        let series = parse("date,close\n2024-01-03,11\n2024-01-02,10\n")?;
        assert_eq!(series.axis_kind(), AxisKind::ContinuousDateTime);
        assert_eq!(series.domain_key(), KeyKind::Timestamp);
        assert_eq!(series.points()[0].x, 1_704_240_000.0);
        assert_eq!(series.points()[1].x, 1_704_153_600.0);
        assert_eq!(series.points()[0].y, 11.0);
        assert_eq!(series.points()[1].y, 10.0);
        Ok(())
    }

    #[test]
    fn parses_timestamp_time_formats() -> TestResult {
        let series = parse("time,value\n2024-01-02T03:04:05Z,1\n2024-01-02 03:04:06.500,2\n")?;
        assert_eq!(series.points()[0].x, 1_704_164_645.0);
        assert_eq!(series.points()[1].x, 1_704_164_646.5);
        Ok(())
    }

    #[test]
    fn classifies_categorical_x_and_keeps_keys() -> TestResult {
        let series = parse("name,value\nB,20\nA,10\n")?;
        assert_eq!(series.axis_kind(), AxisKind::Categorical);
        assert_eq!(series.domain_key(), KeyKind::Category);
        let keys: Vec<&str> = series.categories().iter().map(String::as_str).collect();
        assert_eq!(keys, ["B", "A"]);
        assert_eq!(
            series.points(),
            [Point { x: 0.0, y: 20.0 }, Point { x: 1.0, y: 10.0 }]
        );
        Ok(())
    }

    #[test]
    fn parses_without_header() -> TestResult {
        let series = parse("0,1\n1,3\n")?;
        assert_eq!(series.len(), 2);
        Ok(())
    }

    #[test]
    fn parses_whitespace_and_semicolon_delimiters() -> TestResult {
        let whitespace = parse("x y\n0  1\n1\t3\n")?;
        assert_eq!(whitespace.len(), 2);
        assert_eq!(whitespace.points()[1], Point { x: 1.0, y: 3.0 });

        let semicolon = parse("x;y\n0;1\n1;3\n")?;
        assert_eq!(semicolon.len(), 2);
        assert_eq!(semicolon.points()[1], Point { x: 1.0, y: 3.0 });
        Ok(())
    }

    #[test]
    fn single_column_uses_row_index_as_x() -> TestResult {
        let series = parse("value\n10\n20\n30\n")?;
        assert_eq!(series.axis_kind(), AxisKind::DiscreteIndexed);
        assert_eq!(series.domain_key(), KeyKind::Number);
        assert_eq!(
            series.points(),
            [
                Point { x: 0.0, y: 10.0 },
                Point { x: 1.0, y: 20.0 },
                Point { x: 2.0, y: 30.0 },
            ]
        );
        Ok(())
    }

    #[test]
    fn skips_comments_and_blank_lines() -> TestResult {
        let series = parse("# header\n\n0 1\n# middle\n1 3\n\n")?;
        assert_eq!(series.len(), 2);
        Ok(())
    }

    #[test]
    fn ignores_columns_after_the_first_two() -> TestResult {
        let series = parse("0,1,high,low\n1,3,4,2\n")?;
        assert_eq!(series.points()[1], Point { x: 1.0, y: 3.0 });
        Ok(())
    }

    #[test]
    fn rejects_empty_and_header_only_input() {
        assert!(matches!(parse(""), Err(CsvError::Empty)));
        assert!(matches!(parse("# only comments\n\n"), Err(CsvError::Empty)));
        assert!(matches!(parse("x,y\n"), Err(CsvError::Empty)));
    }

    #[test]
    fn rejects_invalid_and_non_finite_values() {
        assert!(matches!(
            parse("0,1\n1,oops\n"),
            Err(CsvError::Parse { line: 2, .. })
        ));
        assert!(matches!(
            parse("0,1\n1,NaN\n"),
            Err(CsvError::Parse { line: 2, .. })
        ));
        assert!(matches!(
            parse("0,1\n1,inf\n"),
            Err(CsvError::Parse { line: 2, .. })
        ));
        assert!(matches!(
            parse("0,,1\n"),
            Err(CsvError::Parse { line: 1, .. })
        ));
    }

    #[test]
    fn does_not_treat_a_bad_first_data_row_as_a_header() {
        assert!(matches!(
            parse("0,oops\n1,2\n"),
            Err(CsvError::Parse { line: 1, .. })
        ));
    }

    #[test]
    fn load_reports_missing_files() {
        let error = load(Path::new("this-file-does-not-exist.csv"));
        assert!(matches!(error, Err(CsvError::Io { .. })));
    }

    #[test]
    fn profile_default_auto_detects_delimiter_and_header() -> TestResult {
        let result = parse_with_profile("x,y\n0,1\n1,3\n", &ParsingProfile::default())?;
        assert_eq!(
            first_series(&result).axis_kind(),
            AxisKind::ContinuousNumeric
        );
        assert_eq!(
            first_series(&result).points(),
            [Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 3.0 }]
        );
        assert_eq!(result.summary.parsed, 2);
        assert_eq!(result.summary.skipped, 0);
        Ok(())
    }

    #[test]
    fn profile_parses_quoted_fields_with_embedded_delimiter() -> TestResult {
        let profile = ParsingProfile {
            format: FormatOptions {
                delimiter: Some(",".to_string()),
                ..FormatOptions::default()
            },
            x: ColumnRef {
                column: Some("name".to_string()),
                kind: Some(AxisKind::Categorical),
            },
            y: vec!["value".to_string()],
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("name,value\n\"a,b\",10\n", &profile)?;
        assert_eq!(first_series(&result).axis_kind(), AxisKind::Categorical);
        assert_eq!(first_series(&result).categories(), ["a,b".to_string()]);
        assert_eq!(first_series(&result).points(), [Point { x: 0.0, y: 10.0 }]);
        Ok(())
    }

    #[test]
    fn profile_applies_delimiter_comment_trim_and_header() -> TestResult {
        let profile = ParsingProfile {
            format: FormatOptions {
                delimiter: Some(";".to_string()),
                comment: Some('!'),
                trim: true,
                header: true,
                ..FormatOptions::default()
            },
            ..numeric_profile("x", "y")
        };
        let text = "! note\nx;y\n 1 ; 2 \n 3 ; 4 \n";
        let result = parse_with_profile(text, &profile)?;
        assert_eq!(
            first_series(&result).points(),
            [Point { x: 1.0, y: 2.0 }, Point { x: 3.0, y: 4.0 }]
        );
        Ok(())
    }

    #[test]
    fn profile_without_header_uses_column_indexes() -> TestResult {
        let profile = ParsingProfile {
            format: FormatOptions {
                delimiter: Some(";".to_string()),
                header: false,
                ..FormatOptions::default()
            },
            ..numeric_profile("1", "2")
        };
        let result = parse_with_profile("1;2\n3;4\n", &profile)?;
        assert_eq!(
            first_series(&result).points(),
            [Point { x: 1.0, y: 2.0 }, Point { x: 3.0, y: 4.0 }]
        );
        Ok(())
    }

    #[test]
    fn profile_reports_bad_timestamp_with_line_column_and_value() {
        let profile = ParsingProfile {
            datetime: DateTimeOptions {
                column: Some("t".to_string()),
                format: Some("%Y-%m-%d".to_string()),
                ..DateTimeOptions::default()
            },
            x: ColumnRef {
                column: Some("t".to_string()),
                kind: Some(AxisKind::ContinuousDateTime),
            },
            y: vec!["v".to_string()],
            ..ParsingProfile::default()
        };
        let error = parse_with_profile("t,v\nbad,1\n", &profile).err();
        assert!(matches!(
            error,
            Some(CsvError::Parse {
                line: 2,
                column: 1,
                ref value,
                ..
            }) if value == "bad"
        ));
    }

    #[test]
    fn profile_reports_bad_number_with_line_column_and_value() {
        let profile = numeric_profile("x", "y");
        let error = parse_with_profile("x,y\n1,oops\n", &profile).err();
        assert!(matches!(
            error,
            Some(CsvError::Parse {
                line: 2,
                column: 2,
                ref value,
                ..
            }) if value == "oops"
        ));
    }

    #[test]
    fn profile_ignore_skips_bad_rows_and_summarizes() -> TestResult {
        let profile = ParsingProfile {
            on_error: OnError::Ignore,
            ..numeric_profile("x", "y")
        };
        let result = parse_with_profile("x,y\n1,2\n3,oops\n5,6\n", &profile)?;
        assert_eq!(first_series(&result).points().len(), 2);
        assert_eq!(result.summary.parsed, 2);
        assert_eq!(result.summary.skipped, 1);
        assert_eq!(result.summary.error_count, 1);
        assert_eq!(result.summary.errors.len(), 1);
        assert!(
            result
                .summary
                .to_string()
                .contains("parsed 2, skipped 1 (1 errors)")
        );
        Ok(())
    }

    #[test]
    fn profile_abort_stops_at_the_first_bad_row() {
        let profile = numeric_profile("x", "y");
        let error = parse_with_profile("x,y\n1,2\n3,oops\n5,6\n", &profile).err();
        assert!(matches!(
            error,
            Some(CsvError::Parse {
                line: 3,
                column: 2,
                ..
            })
        ));
    }

    #[test]
    fn profile_caps_the_detailed_error_count() -> TestResult {
        let profile = ParsingProfile {
            on_error: OnError::Ignore,
            ..numeric_profile("x", "y")
        };
        let mut text = String::from("x,y\n");
        for row in 0..25 {
            text.push_str(&format!("{row},oops\n"));
        }
        text.push_str("99,1\n");

        let result = parse_with_profile(&text, &profile)?;
        assert_eq!(result.summary.parsed, 1);
        assert_eq!(result.summary.skipped, 25);
        assert_eq!(result.summary.error_count, 25);
        assert_eq!(result.summary.errors.len(), MAX_DETAILED_ERRORS);
        assert!(result.summary.to_string().contains("5 more errors"));
        Ok(())
    }

    #[test]
    fn profile_applies_datetime_template() -> TestResult {
        let profile = ParsingProfile {
            datetime: DateTimeOptions {
                column: Some("date".to_string()),
                format: Some("%d/%m/%Y".to_string()),
                ..DateTimeOptions::default()
            },
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: None,
            },
            y: vec!["v".to_string()],
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("date,v\n02/01/2024,5\n", &profile)?;
        assert_eq!(
            first_series(&result).axis_kind(),
            AxisKind::ContinuousDateTime
        );
        assert_eq!(first_series(&result).domain_key(), KeyKind::Timestamp);
        assert_eq!(
            first_series(&result).points(),
            [Point {
                x: 1_704_153_600.0,
                y: 5.0,
            }]
        );
        Ok(())
    }

    #[test]
    fn parses_ohlc_and_volume() -> TestResult {
        let result = parse_with_profile(
            "time,open,high,low,close,volume\n2024-01-02T00:00:00Z,100,110,95,105,1000\n2024-01-02T01:00:00Z,105,112,100,108,1200\n",
            &ohlc_profile(),
        )?;
        let series = first_series(&result);
        assert_eq!(result.dataset.series[0].name, "ohlc");
        assert!(series.is_ohlc());
        assert_eq!(series.axis_kind(), AxisKind::ContinuousDateTime);
        assert_eq!(series.domain_key(), KeyKind::Timestamp);
        assert_eq!(series.len(), 2);
        assert_eq!(
            series.points(),
            [
                Point {
                    x: 1_704_153_600.0,
                    y: 105.0,
                },
                Point {
                    x: 1_704_157_200.0,
                    y: 108.0,
                },
            ]
        );
        let bars = series.bars().ok_or("missing bars")?;
        assert_eq!(bars.time, [1_704_153_600.0, 1_704_157_200.0]);
        assert_eq!(bars.open, [100.0, 105.0]);
        assert_eq!(bars.high, [110.0, 112.0]);
        assert_eq!(bars.low, [95.0, 100.0]);
        assert_eq!(bars.close, [105.0, 108.0]);
        assert_eq!(bars.volume, Some(vec![1000.0, 1200.0]));
        assert_eq!(
            series.bounds(),
            Some(Viewport {
                x_min: 1_704_153_600.0,
                x_max: 1_704_157_200.0,
                y_min: 95.0,
                y_max: 112.0,
            })
        );
        assert_eq!(result.summary.parsed, 2);
        Ok(())
    }

    #[test]
    fn ohlc_requires_datetime_x() {
        let profile = ParsingProfile {
            x: ColumnRef {
                column: Some("t".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            ohlc: ohlc_profile().ohlc,
            ..ParsingProfile::default()
        };
        let error = parse_with_profile("t,open,high,low,close\n1,100,110,95,105\n", &profile);
        assert!(matches!(
            error,
            Err(CsvError::Profile(message)) if message.contains("ohlc requires a datetime X axis")
        ));
    }

    #[test]
    fn ohlc_rejects_y_and_duplicate_columns() {
        let text = "time,open,high,low,close\n2024-01-02T00:00:00Z,100,110,95,105\n";
        let mut profile = ohlc_profile();
        profile.volume = None;

        profile.y = vec!["close".to_string()];
        assert!(matches!(
            parse_with_profile(text, &profile),
            Err(CsvError::Profile(message)) if message.contains("ohlc and y")
        ));

        profile.y.clear();
        profile.ohlc = vec![
            "open".to_string(),
            "open".to_string(),
            "low".to_string(),
            "close".to_string(),
        ];
        assert!(matches!(
            parse_with_profile(text, &profile),
            Err(CsvError::Profile(message)) if message.contains("duplicate ohlc column")
        ));

        profile.ohlc = ohlc_profile().ohlc;
        profile.x.column = Some("open".to_string());
        assert!(matches!(
            parse_with_profile(text, &profile),
            Err(CsvError::Profile(message)) if message.contains("x and ohlc")
        ));

        profile.x.column = Some("time".to_string());
        profile.volume = Some("close".to_string());
        assert!(matches!(
            parse_with_profile(text, &profile),
            Err(CsvError::Profile(message)) if message.contains("duplicate volume column")
        ));

        profile.volume = Some("volume".to_string());
        profile.ohlc.clear();
        assert!(matches!(
            parse_with_profile(text, &profile),
            Err(CsvError::Profile(message)) if message.contains("volume requires four ohlc")
        ));
    }

    #[test]
    fn ohlc_rejects_invalid_bounds() -> TestResult {
        let text = "time,open,high,low,close\n2024-01-02T00:00:00Z,100,90,95,105\n2024-01-02T01:00:00Z,105,112,100,108\n";
        let mut profile = ohlc_profile();
        profile.volume = None;
        assert!(matches!(
            parse_with_profile(text, &profile),
            Err(CsvError::Parse { message, .. }) if message.contains("high is below")
        ));

        profile.on_error = OnError::Ignore;
        let result = parse_with_profile(text, &profile)?;
        assert_eq!(result.summary.parsed, 1);
        assert_eq!(result.summary.skipped, 1);
        assert_eq!(first_series(&result).len(), 1);
        Ok(())
    }

    #[test]
    fn ohlc_rejects_non_increasing_time() -> TestResult {
        let text = "time,open,high,low,close\n2024-01-02T01:00:00Z,100,110,95,105\n2024-01-02T00:00:00Z,105,112,100,108\n";
        let mut profile = ohlc_profile();
        profile.volume = None;
        assert!(matches!(
            parse_with_profile(text, &profile),
            Err(CsvError::Parse { message, .. }) if message.contains("timestamp must increase")
        ));

        profile.on_error = OnError::Ignore;
        let result = parse_with_profile(text, &profile)?;
        assert_eq!(result.summary.parsed, 1);
        assert_eq!(result.summary.skipped, 1);
        let series = first_series(&result);
        assert_eq!(series.len(), 1);
        assert_eq!(series.bars().map(OhlcBars::len), Some(1));
        Ok(())
    }

    #[test]
    fn table_maps_ohlc_columns() -> TestResult {
        let result = parse_with_profile(
            "time,open,high,low,close,volume\n2024-01-02T00:00:00Z,100,110,95,105,1000\n",
            &ohlc_profile(),
        )?;
        assert_eq!(result.table.x, Some(0));
        assert_eq!(result.table.series, [1, 2, 3, 4, 5]);
        assert_eq!(result.table.columns[0], "time");
        assert_eq!(result.table.columns[5], "volume");
        Ok(())
    }

    #[test]
    fn ohlc_without_volume() -> TestResult {
        let mut profile = ohlc_profile();
        profile.volume = None;
        let result = parse_with_profile(
            "time,open,high,low,close,volume\n2024-01-02T00:00:00Z,100,110,95,105,1000\n",
            &profile,
        )?;
        let series = first_series(&result);
        assert_eq!(series.bars().and_then(|bars| bars.volume.as_ref()), None);
        assert_eq!(result.table.series, [1, 2, 3, 4]);
        Ok(())
    }

    #[test]
    fn profile_applies_epoch_millis() -> TestResult {
        let profile = ParsingProfile {
            datetime: DateTimeOptions {
                column: Some("t".to_string()),
                epoch: Some(crate::datetime::EpochUnit::Millis),
                ..DateTimeOptions::default()
            },
            x: ColumnRef {
                column: Some("t".to_string()),
                kind: None,
            },
            y: vec!["v".to_string()],
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("t,v\n1704164645000,1\n", &profile)?;
        assert_eq!(first_series(&result).points()[0].x, 1_704_164_645.0);
        Ok(())
    }

    #[test]
    fn profile_number_locale_accepts_decimal_comma() -> TestResult {
        let profile = ParsingProfile {
            format: FormatOptions {
                delimiter: Some(";".to_string()),
                ..FormatOptions::default()
            },
            number_locale: Some("ru-RU".to_string()),
            ..numeric_profile("x", "y")
        };
        let result = parse_with_profile("x;y\n1,5;2,5\n", &profile)?;
        assert_eq!(first_series(&result).points(), [Point { x: 1.5, y: 2.5 }]);
        Ok(())
    }

    #[test]
    fn profile_number_locale_dot_decimal_drops_thousands_comma() -> TestResult {
        let result = parse_with_profile("x;y\n1,234.56;2\n", &locale_profile("en-US"))?;
        assert_eq!(
            first_series(&result).points(),
            [Point { x: 1234.56, y: 2.0 }]
        );
        Ok(())
    }

    #[test]
    fn profile_number_locale_comma_decimal_handles_thousands_dot() -> TestResult {
        let profile = locale_profile("ru-RU");
        let result = parse_with_profile("x;y\n1.234,56;2\n", &profile)?;
        assert_eq!(
            first_series(&result).points(),
            [Point { x: 1234.56, y: 2.0 }]
        );

        let result = parse_with_profile("x;y\n1,5;2\n", &profile)?;
        assert_eq!(first_series(&result).points(), [Point { x: 1.5, y: 2.0 }]);
        Ok(())
    }

    #[test]
    fn profile_without_number_locale_keeps_strict_dot_decimal() {
        let profile = ParsingProfile {
            format: FormatOptions {
                delimiter: Some(";".to_string()),
                ..FormatOptions::default()
            },
            ..numeric_profile("x", "y")
        };
        let error = parse_with_profile("x;y\n1,234.56;2\n", &profile).err();
        assert!(matches!(
            error,
            Some(CsvError::Parse {
                line: 2,
                column: 1,
                ..
            })
        ));
    }

    #[test]
    fn profile_number_locale_rejects_bad_thousands_grouping() {
        let error = parse_with_profile("x;y\n1,5;2\n", &locale_profile("en-US")).err();
        assert!(matches!(
            error,
            Some(CsvError::Parse {
                line: 2,
                column: 1,
                ..
            })
        ));

        let error = parse_with_profile("x;y\n1.23,45;2\n", &locale_profile("ru-RU")).err();
        assert!(matches!(
            error,
            Some(CsvError::Parse {
                line: 2,
                column: 1,
                ..
            })
        ));
    }

    #[test]
    fn profile_rejects_an_unknown_column() {
        let profile = numeric_profile("missing", "y");
        let error = parse_with_profile("x,y\n1,2\n", &profile).err();
        assert!(matches!(error, Some(CsvError::Profile(message)) if message.contains("missing")));
    }

    #[test]
    fn profile_uses_only_resolvable_exclude_columns() -> TestResult {
        let profile = ParsingProfile {
            exclude: vec!["skip".to_string(), "unknown".to_string()],
            x: ColumnRef {
                column: Some("x".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: Vec::new(),
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("x,skip,y\n1,0,2\n", &profile)?;
        assert_eq!(first_series(&result).points(), [Point { x: 1.0, y: 2.0 }]);
        Ok(())
    }

    #[test]
    fn profile_maps_multiple_y_columns() -> TestResult {
        let profile = ParsingProfile {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["open".to_string(), "close".to_string()],
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("date,open,close\n1,10,11\n2,20,21\n", &profile)?;
        assert_eq!(result.dataset.len(), 2);
        assert_eq!(
            result.dataset.series_names().collect::<Vec<_>>(),
            ["open", "close"]
        );
        assert_eq!(
            result.dataset.series[0].series.points(),
            [Point { x: 1.0, y: 10.0 }, Point { x: 2.0, y: 20.0 }]
        );
        assert_eq!(
            result.dataset.series[1].series.points(),
            [Point { x: 1.0, y: 11.0 }, Point { x: 2.0, y: 21.0 }]
        );
        assert_eq!(result.summary.parsed, 2);
        Ok(())
    }

    #[test]
    fn profile_reads_y_in_mapping_order_from_any_position() -> TestResult {
        let profile = ParsingProfile {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["open".to_string(), "close".to_string()],
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("close,date,open\n11,1,10\n21,2,20\n", &profile)?;
        assert_eq!(
            result.dataset.series_names().collect::<Vec<_>>(),
            ["open", "close"]
        );
        assert_eq!(
            result.dataset.series[0].series.points(),
            [Point { x: 1.0, y: 10.0 }, Point { x: 2.0, y: 20.0 }]
        );
        assert_eq!(
            result.dataset.series[1].series.points(),
            [Point { x: 1.0, y: 11.0 }, Point { x: 2.0, y: 21.0 }]
        );
        Ok(())
    }

    #[test]
    fn profile_rejects_duplicate_y_columns() {
        let profile = ParsingProfile {
            x: ColumnRef {
                column: Some("x".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["open".to_string(), "open".to_string()],
            ..ParsingProfile::default()
        };
        let error = parse_with_profile("x,open\n1,2\n", &profile).err();
        assert!(
            matches!(error, Some(CsvError::Profile(message)) if message.contains("duplicate y column"))
        );
    }

    #[test]
    fn resolve_column_ref_prefers_unique_names_then_one_based_numbers() {
        let headers = ["a".to_string(), "col".to_string(), "col".to_string()];
        assert_eq!(resolve_column_ref("a", Some(&headers), 3), Ok(0));
        assert_eq!(resolve_column_ref("1", Some(&headers), 3), Ok(0));
        assert_eq!(resolve_column_ref("3", Some(&headers), 3), Ok(2));
        assert_eq!(resolve_column_ref("2", None, 3), Ok(1));
        assert_eq!(
            resolve_column_ref("0", Some(&headers), 3),
            Err("column number `0` is out of range 1..=3".to_string())
        );
        assert_eq!(
            resolve_column_ref("4", Some(&headers), 3),
            Err("column number `4` is out of range 1..=3".to_string())
        );
        assert_eq!(
            resolve_column_ref("col", Some(&headers), 3),
            Err("ambiguous column `col`; use a 1-based column number".to_string())
        );
        assert_eq!(
            resolve_column_ref("missing", Some(&headers), 3),
            Err("unknown column `missing`".to_string())
        );

        let hash = ["#1".to_string(), "y".to_string()];
        assert_eq!(resolve_column_ref("#1", Some(&hash), 2), Ok(0));
    }

    #[test]
    fn profile_rejects_y_on_the_x_column() {
        let profile = ParsingProfile {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["date".to_string()],
            ..ParsingProfile::default()
        };
        let error = parse_with_profile("date,close\n1,2\n", &profile).err();
        assert!(
            matches!(error, Some(CsvError::Profile(message)) if message.contains("same column"))
        );
    }

    #[test]
    fn profile_indexed_x_kind_uses_the_row_position() -> TestResult {
        let profile = ParsingProfile {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::DiscreteIndexed),
            },
            y: vec!["open".to_string()],
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("date,open\n9,10\n8,20\n", &profile)?;
        assert_eq!(first_series(&result).axis_kind(), AxisKind::DiscreteIndexed);
        assert_eq!(
            first_series(&result).points(),
            [Point { x: 0.0, y: 10.0 }, Point { x: 1.0, y: 20.0 }]
        );
        Ok(())
    }

    #[test]
    fn profile_names_an_auto_selected_y_from_the_header() -> TestResult {
        let profile = ParsingProfile {
            x: ColumnRef {
                column: Some("x".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("x,value\n1,2\n", &profile)?;
        assert_eq!(result.dataset.series_names().collect::<Vec<_>>(), ["value"]);
        Ok(())
    }

    #[test]
    fn table_retains_the_header_and_raw_rows() -> TestResult {
        let (series, table) = parse_with_table("x,y\n0,1\n1,3\n")?;
        assert_eq!(series.len(), 2);
        assert_eq!(table.columns, vec!["x", "y"]);
        assert_eq!(table.rows, vec![vec!["0", "1"], vec!["1", "3"]]);
        assert_eq!(table.x, Some(0));
        assert_eq!(table.series, vec![1]);
        assert!(table.is_plotted(0));
        assert!(table.is_plotted(1));
        Ok(())
    }

    #[test]
    fn table_synthesizes_names_without_a_header() -> TestResult {
        let (_, table) = parse_with_table("0,1\n1,3\n")?;
        assert_eq!(table.columns, vec!["column_1", "column_2"]);
        assert_eq!(table.rows, vec![vec!["0", "1"], vec!["1", "3"]]);
        assert_eq!(table.x, Some(0));
        Ok(())
    }

    #[test]
    fn table_has_no_x_column_for_a_single_column_file() -> TestResult {
        let (_, table) = parse_with_table("1\n3\n")?;
        assert_eq!(table.x, None);
        assert_eq!(table.series, vec![0]);
        assert!(table.is_plotted(0));
        Ok(())
    }

    #[test]
    fn profile_table_synthesizes_names_without_a_header() -> TestResult {
        let profile = ParsingProfile {
            format: FormatOptions {
                header: false,
                ..FormatOptions::default()
            },
            ..numeric_profile("1", "2")
        };
        let result = parse_with_profile("0,1\n1,3\n", &profile)?;
        assert_eq!(result.table.columns, vec!["column_1", "column_2"]);
        assert_eq!(result.table.x, Some(0));
        Ok(())
    }

    #[test]
    fn table_keeps_excluded_columns_out_of_the_series() -> TestResult {
        let profile = ParsingProfile {
            exclude: vec!["skip".to_string()],
            x: ColumnRef {
                column: Some("x".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: Vec::new(),
            ..ParsingProfile::default()
        };
        let result = parse_with_profile("x,skip,y\n1,0,2\n", &profile)?;
        assert_eq!(result.dataset.series_names().collect::<Vec<_>>(), ["y"]);
        assert_eq!(result.table.columns, vec!["x", "skip", "y"]);
        assert_eq!(result.table.rows, vec![vec!["1", "0", "2"]]);
        assert_eq!(result.table.x, Some(0));
        assert_eq!(result.table.series, vec![2]);
        assert!(result.table.is_plotted(0));
        assert!(!result.table.is_plotted(1));
        assert!(result.table.is_plotted(2));
        Ok(())
    }
}
