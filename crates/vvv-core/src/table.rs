// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Raw tabular snapshot of a parsed CSV for read-only inspection.
//!
//! [`TableData`] keeps the source strings exactly as the parser saw them, plus
//! the mapping from each dataset series back to its source column. That lets a
//! UI show every column (including ones excluded from the chart) while marking
//! the ones that are plotted. The chart never reads this; it is a sibling of
//! [`Dataset`](crate::Dataset).

/// Parsed rows and the dataset's source-column mapping.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableData {
    /// Column names in source order (header names or `column_N`).
    pub columns: Vec<String>,
    /// Raw string rows, each padded to [`columns`](Self::columns) length.
    pub rows: Vec<Vec<String>>,
    /// Source column used as X, or `None` when X is the row position.
    pub x: Option<usize>,
    /// Source column index of each dataset series, in series order.
    pub series: Vec<usize>,
}

impl TableData {
    /// Wraps columns, rows, the X source column and the series-to-source-column mapping.
    #[must_use]
    pub fn new(
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        x: Option<usize>,
        series: Vec<usize>,
    ) -> Self {
        Self {
            columns,
            rows,
            x,
            series,
        }
    }

    /// Whether no rows were retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Whether `column` feeds the chart as X or as a Y series.
    #[must_use]
    pub fn is_plotted(&self, column: usize) -> bool {
        self.x == Some(column) || self.series.contains(&column)
    }
}
