// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Public entry points: reading a file and the no-profile / profile parsers.

use std::fs;
use std::path::Path;

use crate::profile::ParsingProfile;
use crate::{Dataset, NamedSeries, OhlcBars, Point, Series, TableData};

use super::error::{CsvError, ParseSummary, ProfileParse, record_row_error};
use super::layout::{Layout, classify, padded_row, parse_row, row_error, table_columns};
use super::records::{collect_records, resolve_delimiter, split_fields};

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
/// column/template/zone/epoch, and `on_error`. With `OnError::Ignore`, bad
/// rows are skipped and summarized; with `OnError::Abort` the first bad row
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
