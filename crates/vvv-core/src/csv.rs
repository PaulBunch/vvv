// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Minimal CSV loader for local numeric series.
//!
//! Each non-empty line that does not start with `#` is one point. Lines with
//! two or more numeric fields use the first two as `x,y`; a single field is a
//! `y` value with the row index as `x`. The delimiter is `,`, `;`, or
//! whitespace, detected per line. A first row with no numeric field is treated
//! as a header and skipped.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Point, Series};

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
    let mut points = Vec::new();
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
        points.push(parse_row(&fields, line_number, points.len())?);
    }

    if points.is_empty() {
        return Err(CsvError::Empty);
    }
    Ok(Series::new(points))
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

fn parse_row(fields: &[&str], line: usize, index: usize) -> Result<Point, CsvError> {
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

    let x = parse_number(first, line, "x")?;
    let second = fields.get(1).ok_or_else(|| CsvError::Parse {
        line,
        message: "missing y value".to_string(),
    })?;
    let y = parse_number(second, line, "y")?;
    Ok(Point { x, y })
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
