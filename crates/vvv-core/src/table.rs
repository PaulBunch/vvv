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

/// Per-column visibility for the data-table panel (`true` = shown).
///
/// Visibility is core state so the `table hide=` command, the in-GUI column
/// menu and future MCP calls all change the same thing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableColumns {
    visible: Vec<bool>,
}

impl TableColumns {
    /// All `count` columns visible (the state of a freshly opened dataset).
    #[must_use]
    pub fn all_visible(count: usize) -> Self {
        Self {
            visible: vec![true; count],
        }
    }

    /// Whether `column` is shown; columns past the known count default to shown.
    #[must_use]
    pub fn is_visible(&self, column: usize) -> bool {
        self.visible.get(column).copied().unwrap_or(true)
    }

    /// Visibility mask in column order.
    #[must_use]
    pub fn visible(&self) -> &[bool] {
        &self.visible
    }

    /// Hides one column.
    pub fn hide(&mut self, column: usize) {
        if let Some(visible) = self.visible.get_mut(column) {
            *visible = false;
        }
    }

    /// Toggles one column.
    pub fn toggle(&mut self, column: usize) {
        if let Some(visible) = self.visible.get_mut(column) {
            *visible = !*visible;
        }
    }

    /// Shows every column.
    pub fn show_all(&mut self) {
        self.visible.fill(true);
    }

    /// Replaces the hidden set: every column visible except `hidden`.
    pub fn set_hidden(&mut self, hidden: &[usize]) {
        self.show_all();
        for &column in hidden {
            self.hide(column);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_hidden_replaces_the_hidden_set() {
        let mut columns = TableColumns::all_visible(3);
        columns.set_hidden(&[1]);
        assert_eq!(columns.visible(), [true, false, true]);
        columns.set_hidden(&[]);
        assert_eq!(columns.visible(), [true, true, true]);
        columns.set_hidden(&[0, 2]);
        assert_eq!(columns.visible(), [false, true, false]);
    }

    #[test]
    fn toggle_and_show_all_flip_the_mask() {
        let mut columns = TableColumns::all_visible(2);
        columns.toggle(0);
        assert!(!columns.is_visible(0));
        assert!(columns.is_visible(1));
        columns.show_all();
        assert!((0..2).all(|column| columns.is_visible(column)));
        assert!(columns.is_visible(9), "unknown columns default to shown");
    }
}
