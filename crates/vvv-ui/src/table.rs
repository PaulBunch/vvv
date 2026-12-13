// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Read-only data-table panel: case-insensitive search, per-column visibility,
//! keyboard row navigation and virtualized rows.
//!
//! [`TableFilter`] holds the pure query/visibility state and caches the matched
//! row indices so a large table is scanned only when the query or the dataset
//! changes, never per frame. [`show`] draws the panel from a
//! [`TableData`](vvv_core::TableData) snapshot.

mod menu;
mod nav;
mod show;
mod style;
mod types;

pub use show::show;
pub use types::{EMPTY_LABEL, TableAction, TableFilter, TableState, TableView};

#[cfg(test)]
mod tests;
