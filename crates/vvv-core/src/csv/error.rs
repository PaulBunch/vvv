// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Error and result types shared by the CSV loader.

use std::fmt;
use std::path::PathBuf;

use crate::profile::{OnError, ParsingProfile};
use crate::{Dataset, TableData};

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

/// Applies the profile's `on-error` policy to one malformed row.
pub(super) fn record_row_error(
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

pub(super) fn parse_error(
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

pub(super) fn truncate_value(raw: &str) -> String {
    if raw.chars().count() <= MAX_VALUE_LEN {
        return raw.to_string();
    }
    let mut truncated: String = raw.chars().take(MAX_VALUE_LEN - 1).collect();
    truncated.push('…');
    truncated
}
