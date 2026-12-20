// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Per-view table state accessors.

use super::{CoreState, TableViewState};
use crate::{DatasetId, TableColumns, TableData, ViewId};

impl CoreState {
    /// Table state of an explicit view, if it is a table view.
    #[must_use]
    pub fn view_table_for(&self, view: ViewId) -> Option<&TableViewState> {
        self.views
            .get(&view)
            .and_then(|content| content.table.as_ref())
    }

    /// Raw table snapshot of an explicit table view's dataset.
    #[must_use]
    pub fn table_data_for(&self, view: ViewId) -> Option<&TableData> {
        let dataset = self.view_table_for(view)?.dataset;
        self.dataset(dataset).map(|entry| &entry.table)
    }

    /// Mutable column visibility of an explicit table view.
    ///
    /// Returns `None` for unknown or non-table views; bumps `table_revision`.
    pub fn table_columns_mut_for(&mut self, view: ViewId) -> Option<&mut TableColumns> {
        self.view_table_for(view)?;
        self.touch_table();
        self.views
            .get_mut(&view)
            .and_then(|content| content.table.as_mut())
            .map(|state| &mut state.columns)
    }

    /// Replaces column visibility on an explicit table view.
    pub fn set_table_columns_for(&mut self, view: ViewId, columns: TableColumns) -> bool {
        {
            let Some(state) = self
                .views
                .get_mut(&view)
                .and_then(|content| content.table.as_mut())
            else {
                return false;
            };
            if state.columns == columns {
                return true;
            }
            state.columns = columns;
        }
        self.touch_table();
        true
    }

    /// Replaces the hidden set on an explicit table view.
    pub fn hide_table_columns_for(&mut self, view: ViewId, hidden: &[usize]) -> bool {
        {
            let Some(state) = self
                .views
                .get_mut(&view)
                .and_then(|content| content.table.as_mut())
            else {
                return false;
            };
            let mut columns = state.columns.clone();
            columns.set_hidden(hidden);
            if state.columns == columns {
                return true;
            }
            state.columns = columns;
        }
        self.touch_table();
        true
    }

    /// Switches an explicit table view to another dataset, resetting hidden
    /// columns and search while keeping row numbers and pad.
    pub fn set_table_dataset_for(
        &mut self,
        view: ViewId,
        dataset: DatasetId,
        column_count: usize,
    ) -> bool {
        {
            let Some(state) = self
                .views
                .get_mut(&view)
                .and_then(|content| content.table.as_mut())
            else {
                return false;
            };
            if state.dataset == dataset {
                return true;
            }
            state.dataset = dataset;
            state.columns = TableColumns::all_visible(column_count);
            state.search.clear();
        }
        self.touch_table();
        true
    }

    /// Sets the row-number gutter of an explicit table view.
    pub fn set_table_row_numbers_for(&mut self, view: ViewId, on: bool) -> bool {
        {
            let Some(state) = self
                .views
                .get_mut(&view)
                .and_then(|content| content.table.as_mut())
            else {
                return false;
            };
            if state.row_numbers == on {
                return true;
            }
            state.row_numbers = on;
        }
        self.touch_table();
        true
    }

    /// Sets the column gap of an explicit table view.
    pub fn set_table_pad_for(&mut self, view: ViewId, pad: usize) -> bool {
        {
            let Some(state) = self
                .views
                .get_mut(&view)
                .and_then(|content| content.table.as_mut())
            else {
                return false;
            };
            if state.pad == Some(pad) {
                return true;
            }
            state.pad = Some(pad);
        }
        self.touch_table();
        true
    }

    /// Replaces the search substring of an explicit table view.
    pub fn set_table_search_for(&mut self, view: ViewId, query: &str) -> bool {
        {
            let Some(state) = self
                .views
                .get_mut(&view)
                .and_then(|content| content.table.as_mut())
            else {
                return false;
            };
            if state.search == query {
                return true;
            }
            state.search.clear();
            state.search.push_str(query);
        }
        self.touch_table();
        true
    }

    /// Raw rows, column visibility and editable search of an explicit table
    /// view (split so the UI can edit the query while reading the table).
    #[must_use]
    pub fn table_parts_for(
        &mut self,
        view: ViewId,
    ) -> Option<(&TableData, &TableColumns, &mut String)> {
        let dataset = self.view_table_for(view)?.dataset;
        let entry = self.datasets.iter().find(|entry| entry.id == dataset)?;
        let state = self.views.get_mut(&view)?.table.as_mut()?;
        Some((&entry.table, &state.columns, &mut state.search))
    }
}
