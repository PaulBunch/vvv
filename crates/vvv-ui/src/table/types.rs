// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Table state: the pure search cache, per-frame view inputs and the
//! column-visibility action the panel reports back to the app.

use vvv_core::{TableColumns, TableData};

/// Placeholder shown when no dataset is loaded.
pub const EMPTY_LABEL: &str = "No dataset";

/// A column-visibility change requested by the table panel. The app applies
/// it to [`vvv_core::CoreState`] after the frame draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAction {
    /// Hide the column under the click.
    Hide(usize),
    /// Hide or show one column from the menu.
    Toggle(usize),
    /// Show every column again.
    ShowAll,
    /// Show or hide the row-number gutter.
    ToggleNumbers,
}

/// Pure search cache for the table; the query string itself and column
/// visibility live in the core so `table search=` / `table hide=` and the GUI
/// share one state.
#[derive(Debug, Clone, Default)]
pub struct TableFilter {
    matched: Vec<usize>,
    matched_query: String,
    matched_generation: Option<u64>,
    /// Visibility the matches were computed with; a change re-runs the search.
    matched_visible: Vec<bool>,
    /// Widest character count per column (header included).
    pub(super) chars: Vec<usize>,
    columns_generation: Option<u64>,
}

impl TableFilter {
    /// Whether `row` matches `query`: an empty query matches every row,
    /// otherwise any visible cell containing the substring (case-insensitive).
    #[must_use]
    pub fn matches(&self, query: &str, row: &[String], columns: &TableColumns) -> bool {
        if query.is_empty() {
            return true;
        }
        let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
        row.iter()
            .enumerate()
            .any(|(column, cell)| columns.is_visible(column) && contains_ci(cell, &needle))
    }

    /// Recomputes the cached matched indices when the query, data or column
    /// visibility changed.
    pub fn refresh(
        &mut self,
        query: &str,
        table: &TableData,
        columns: &TableColumns,
        generation: u64,
    ) {
        if self.matched_generation != Some(generation)
            || self.matched_query != query
            || self.matched_visible != columns.visible()
        {
            self.matched = (0..table.rows.len())
                .filter(|&index| self.matches(query, &table.rows[index], columns))
                .collect();
            self.matched_generation = Some(generation);
            self.matched_query = query.to_string();
            self.matched_visible = columns.visible().to_vec();
        }
    }

    /// Cached matched row indices (call [`refresh`](Self::refresh) first).
    #[must_use]
    pub fn matched(&self) -> &[usize] {
        &self.matched
    }

    /// Recomputes the column character widths and numeric flags only when the
    /// dataset or its column set changed.
    pub(super) fn refresh_columns(&mut self, table: &TableData, generation: u64) {
        if self.columns_generation == Some(generation) && self.chars.len() == table.columns.len() {
            return;
        }
        self.chars = table
            .columns
            .iter()
            .map(|name| name.chars().count())
            .collect();
        for (index, width) in self.chars.iter_mut().enumerate() {
            for row in &table.rows {
                let len = row.get(index).map_or(0, |cell| cell.chars().count());
                *width = (*width).max(len);
            }
        }
        self.columns_generation = Some(generation);
    }
}

/// Case-insensitive substring test without lowercasing a copy of the whole
/// cell; the table scans every cell on each query change.
fn contains_ci(haystack: &str, needle: &[char]) -> bool {
    let mut window: Vec<char> = Vec::with_capacity(needle.len());
    for ch in haystack.chars() {
        for lower in ch.to_lowercase() {
            window.push(lower);
            if window.len() > needle.len() {
                window.remove(0);
            }
            if window.len() == needle.len() && window == needle {
                return true;
            }
        }
    }
    false
}

/// Selected data-table row (an index into [`TableData::rows`]); the seam for
/// chart linking, not wired in this session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TableState {
    /// Selected raw row index, or `None` for no selection.
    pub selected: Option<usize>,
    /// The table owns the keyboard: arrows and Page keys navigate rows.
    pub focused: bool,
    /// The search field owns the text cursor (horizontal keys edit it).
    pub search_focus: bool,
}

/// Per-frame display inputs that are neither data nor filter state.
#[derive(Debug, Clone, Copy)]
pub struct TableView {
    /// Row navigation keys are live (the table owns the keyboard).
    pub keys: bool,
    /// Show the original row-number gutter.
    pub numbers: bool,
    /// Spaces between columns (minimum `1`).
    pub pad: usize,
}

impl Default for TableView {
    fn default() -> Self {
        Self {
            keys: false,
            numbers: false,
            pad: vvv_core::DEFAULT_TABLE_PAD,
        }
    }
}
