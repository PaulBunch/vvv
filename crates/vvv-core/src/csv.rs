// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Minimal CSV loader for local numeric series.
//!
//! Each non-empty line that does not start with `#` is one point. Lines with
//! two or more fields use the first two as `x,y`; a single field is a
//! `y` value with the row index as `x`. A numeric first column is a continuous
//! numeric axis; an ISO-8601 date/time first column is a continuous date/time
//! axis. The delimiter is `,`, `;`, or whitespace, detected per line. A first
//! row with no numeric field is treated as a header and skipped. Row order is
//! preserved.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{AxisKind, KeyKind, Point, Series};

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
        /// What was wrong on that line.
        message: String,
    },
    /// The file has no data rows.
    Empty,
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "cannot read {}: {message}", path.display()),
            Self::Parse { line, message } => write!(f, "line {line}: {message}"),
            Self::Empty => f.write_str("no data rows"),
        }
    }
}

impl std::error::Error for CsvError {}

/// Reads and parses a local CSV file into a [`Series`].
///
/// # Errors
///
/// [`CsvError::Io`] when the file cannot be read, or a parse error from
/// [`parse`].
pub fn load(path: &Path) -> Result<Series, CsvError> {
    let text = fs::read_to_string(path).map_err(|error| CsvError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    parse(&text)
}

/// Parses CSV text into a [`Series`].
///
/// # Errors
///
/// [`CsvError::Parse`] for invalid, empty, or non-finite numeric fields, and
/// [`CsvError::Empty`] when no data rows remain after headers and comments.
pub fn parse(text: &str) -> Result<Series, CsvError> {
    let mut rows: Vec<(usize, Vec<&str>)> = Vec::new();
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
    Ok(Series::with_categories(
        points, axis_kind, domain_key, categories,
    ))
}

fn classify(rows: &[(usize, Vec<&str>)]) -> Result<(AxisKind, KeyKind, Vec<String>), CsvError> {
    if rows.iter().all(|(_, fields)| fields.len() == 1) {
        return Ok((AxisKind::DiscreteIndexed, KeyKind::Number, Vec::new()));
    }

    let Some((line, fields)) = rows.first() else {
        return Err(CsvError::Empty);
    };
    let Some(first) = fields.first() else {
        return Err(CsvError::Parse {
            line: *line,
            message: "empty row".to_string(),
        });
    };

    if first.parse::<f64>().is_ok() {
        return Ok((AxisKind::ContinuousNumeric, KeyKind::Number, Vec::new()));
    }
    if parse_timestamp(first).is_some() {
        return Ok((AxisKind::ContinuousDateTime, KeyKind::Timestamp, Vec::new()));
    }

    let mut categories = Vec::with_capacity(rows.len());
    for (line, fields) in rows {
        let Some(key) = fields.first() else {
            return Err(CsvError::Parse {
                line: *line,
                message: "empty row".to_string(),
            });
        };
        if key.is_empty() {
            return Err(CsvError::Parse {
                line: *line,
                message: "empty category key".to_string(),
            });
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
        return Err(CsvError::Parse {
            line,
            message: "empty row".to_string(),
        });
    };

    if fields.len() == 1 {
        let y = parse_number(first, line, "y")?;
        return Ok(Point { x: index as f64, y });
    }

    if axis_kind == AxisKind::Categorical {
        let second = fields.get(1).ok_or_else(|| CsvError::Parse {
            line,
            message: "missing y value".to_string(),
        })?;
        let y = parse_number(second, line, "y")?;
        return Ok(Point { x: index as f64, y });
    }

    let x = if axis_kind == AxisKind::ContinuousDateTime {
        parse_timestamp(first).ok_or_else(|| CsvError::Parse {
            line,
            message: format!("invalid x timestamp `{first}`"),
        })?
    } else {
        parse_number(first, line, "x")?
    };
    let second = fields.get(1).ok_or_else(|| CsvError::Parse {
        line,
        message: "missing y value".to_string(),
    })?;
    let y = parse_number(second, line, "y")?;
    Ok(Point { x, y })
}

/// Parses `YYYY-MM-DD[ T]HH:MM[:SS[.fff]][Z]` as Unix seconds, UTC.
fn parse_timestamp(raw: &str) -> Option<f64> {
    let (date, time) = match raw.find(['T', ' ']) {
        Some(position) => (&raw[..position], Some(&raw[position + 1..])),
        None => (raw, None),
    };

    let mut parts = date.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let mut seconds = days_from_civil(year, month, day) as f64 * 86_400.0;
    if let Some(time) = time {
        let time = time.strip_suffix('Z').unwrap_or(time);
        let mut parts = time.split(':');
        let hour: u32 = parts.next()?.parse().ok()?;
        let minute: u32 = parts.next()?.parse().ok()?;
        let second = parts.next();
        if parts.next().is_some() || hour > 23 || minute > 59 {
            return None;
        }
        seconds += f64::from(hour) * 3600.0 + f64::from(minute) * 60.0;
        if let Some(second) = second {
            let (whole, fraction) = match second.split_once('.') {
                Some((whole, fraction)) => (whole, Some(fraction)),
                None => (second, None),
            };
            let whole: u32 = whole.parse().ok()?;
            if whole > 59 {
                return None;
            }
            seconds += f64::from(whole);
            if let Some(fraction) = fraction {
                if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                let denominator = 10f64.powi(i32::try_from(fraction.len()).ok()?);
                seconds += fraction.parse::<f64>().ok()? / denominator;
            }
        }
    }
    Some(seconds)
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(u8::from(month <= 2));
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn parse_number(raw: &str, line: usize, axis: &str) -> Result<f64, CsvError> {
    if raw.is_empty() {
        return Err(CsvError::Parse {
            line,
            message: format!("empty {axis} value"),
        });
    }
    let value: f64 = raw.parse().map_err(|_| CsvError::Parse {
        line,
        message: format!("invalid {axis} value `{raw}`"),
    })?;
    if !value.is_finite() {
        return Err(CsvError::Parse {
            line,
            message: format!("non-finite {axis} value `{raw}`"),
        });
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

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
}
