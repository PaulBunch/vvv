// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Headless domain core state shared by the CLI, GUI, and future MCP.

use std::path::{Path, PathBuf};

use crate::focus::{FocusState, KeyboardFocus};
use crate::profile::ParsingProfile;
use crate::{
    Annotation, AxisKind, AxisView, ChartStyle, Dataset, KeyKind, Presentation, Series,
    TableColumns, TableData, ViewAxis, ViewState, Viewport,
};

/// Default spaces between data-table columns.
pub const DEFAULT_TABLE_PAD: usize = 2;

/// Headless domain core state.
#[derive(Debug)]
pub struct CoreState {
    pub(crate) dataset: Option<PathBuf>,
    pub(crate) session_path: Option<PathBuf>,
    pub(crate) profile: Option<ParsingProfile>,
    pub(crate) profile_store: Option<PathBuf>,
    pub(crate) data: Option<Dataset>,
    pub(crate) chart_style: ChartStyle,
    pub(crate) table: TableData,
    pub(crate) columns: TableColumns,
    pub(crate) view: ViewState,
    pub(crate) annotations: Vec<Annotation>,
    pub(crate) generation: u64,
    pub(crate) data_generation: u64,
    pub(crate) presentation_revision: u64,
    pub(crate) viewport_revision: u64,
    pub(crate) annotations_generation: u64,
    pub(crate) show_table: bool,
    pub(crate) show_row_numbers: bool,
    pub(crate) table_pad: Option<usize>,
    pub(crate) table_search: String,
    pub(crate) focus: FocusState,
    pub(crate) keyboard_focus: KeyboardFocus,
    pub(crate) keyboard_focus_return: Vec<KeyboardFocus>,
}

impl Default for CoreState {
    fn default() -> Self {
        Self {
            dataset: None,
            session_path: None,
            profile: None,
            profile_store: None,
            data: None,
            chart_style: ChartStyle::default(),
            table: TableData::default(),
            columns: TableColumns::default(),
            view: ViewState::default(),
            annotations: Vec::new(),
            generation: 0,
            data_generation: 0,
            presentation_revision: 0,
            viewport_revision: 0,
            annotations_generation: 0,
            show_table: false,
            show_row_numbers: true,
            table_pad: None,
            table_search: String::new(),
            focus: FocusState::default(),
            keyboard_focus: KeyboardFocus::default(),
            keyboard_focus_return: Vec::new(),
        }
    }
}

impl CoreState {
    /// Creates an empty domain core state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of loaded series.
    #[must_use]
    pub fn series_count(&self) -> usize {
        self.data.as_ref().map_or(0, Dataset::len)
    }

    /// The parsed dataset, if any.
    #[must_use]
    pub fn data(&self) -> Option<&Dataset> {
        self.data.as_ref()
    }

    /// The raw tabular snapshot behind the dataset (empty before `open`).
    #[must_use]
    pub fn table(&self) -> &TableData {
        &self.table
    }

    /// Per-column visibility for the data-table panel.
    #[must_use]
    pub fn table_columns(&self) -> &TableColumns {
        &self.columns
    }

    /// Mutable column visibility (header clicks and the column menu).
    #[must_use]
    pub fn table_columns_mut(&mut self) -> &mut TableColumns {
        &mut self.columns
    }

    /// Whether the data-table side panel is shown.
    #[must_use]
    pub fn show_table(&self) -> bool {
        self.show_table
    }

    /// Whether the data table draws its original row-number gutter.
    #[must_use]
    pub fn row_numbers(&self) -> bool {
        self.show_row_numbers
    }

    /// Sets the row-number gutter (the column menu and `table numbers=`).
    pub fn set_row_numbers(&mut self, on: bool) {
        self.show_row_numbers = on;
    }

    /// Spaces between table columns; `2` until `table pad=<n>` overrides it.
    #[must_use]
    pub fn table_pad(&self) -> usize {
        self.table_pad.unwrap_or(DEFAULT_TABLE_PAD)
    }

    /// Current data-table search substring (shared by `table search=` and the
    /// GUI search box).
    #[must_use]
    pub fn table_search(&self) -> &str {
        &self.table_search
    }

    /// Replaces the data-table search substring (`table search=` and the GUI
    /// search box edit this same value).
    pub fn set_table_search(&mut self, query: &str) {
        self.table_search = query.to_string();
    }

    /// Raw rows, column visibility and the editable search string for the
    /// data-table panel (split so the panel can edit the query while reading
    /// the table).
    #[must_use]
    pub fn table_panel_parts(&mut self) -> (&TableData, &TableColumns, &mut String) {
        (&self.table, &self.columns, &mut self.table_search)
    }

    /// Path recorded by `open`, if any.
    #[must_use]
    pub fn dataset_path(&self) -> Option<&Path> {
        self.dataset.as_deref()
    }

    /// Path recorded by `save` / `load-session`, if any.
    #[must_use]
    pub fn session_path(&self) -> Option<&Path> {
        self.session_path.as_deref()
    }

    /// Number of points across all loaded series.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.data.as_ref().map_or(0, Dataset::point_count)
    }

    /// The first loaded series, if any.
    #[must_use]
    pub fn series(&self) -> Option<&Series> {
        self.data.as_ref().and_then(Dataset::first_series)
    }

    /// Union of the loaded series bounds, if any.
    #[must_use]
    pub fn data_range(&self) -> Option<Viewport> {
        self.data.as_ref().and_then(Dataset::bounds)
    }

    /// Axis kind of the loaded dataset, if any.
    #[must_use]
    pub fn axis_kind(&self) -> Option<AxisKind> {
        self.series().map(Series::axis_kind)
    }

    /// Horizontal domain-key type of the loaded dataset, if any.
    #[must_use]
    pub fn domain_key(&self) -> Option<KeyKind> {
        self.series().map(Series::domain_key)
    }

    /// The current logical viewport (X plus the right value axis).
    ///
    /// This is the desired/persisted viewport. Interactive pan/zoom updates it
    /// through [`record_engine_view_state`](Self::record_engine_view_state)
    /// without bumping [`viewport_revision`](Self::viewport_revision).
    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.view.viewport()
    }

    /// Per-axis modes and ranges for X, left and right.
    #[must_use]
    pub fn view_state(&self) -> ViewState {
        self.view
    }

    /// One axis' mode and range.
    #[must_use]
    pub fn axis_view(&self, axis: ViewAxis) -> AxisView {
        self.view.axis(axis)
    }

    /// Monotonic counter bumped only when a command changes the desired
    /// viewport (`open`, `range`, `zoom`, `pan`, `fit`, session load).
    ///
    /// The UI applies the core viewport to the plot once per revision; engine
    /// pan/zoom does not bump it.
    #[must_use]
    pub fn viewport_revision(&self) -> u64 {
        self.viewport_revision
    }

    /// Stores the live viewport reported by the chart engine.
    ///
    /// Only X and the right value axis are carried by a [`Viewport`]; the
    /// modes are left untouched.
    ///
    /// Deliberately does not bump `viewport_revision` (no echo back into the
    /// plot) or `generation` (the texture already shows this view).
    pub fn record_engine_viewport(&mut self, viewport: Viewport) {
        self.view.x.min = viewport.x_min;
        self.view.x.max = viewport.x_max;
        self.view.right.min = viewport.y_min;
        self.view.right.max = viewport.y_max;
    }

    /// Mirrors the chart engine's per-axis modes and ranges into the core.
    ///
    /// Deliberately does not bump `viewport_revision` (no echo back into the
    /// plot) or `generation` (the texture already shows this view).
    pub fn record_engine_view_state(&mut self, view: ViewState) {
        self.view = view;
    }

    /// Monotonic counter bumped after every successfully executed command.
    ///
    /// Consumers that cache derived views (the chart texture) compare it to
    /// know when the dataset or viewport changed.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Monotonic counter bumped only when the loaded dataset changes.
    ///
    /// Chart adapters compare it to rebuild mark data only on a new dataset,
    /// not on viewport commands.
    #[must_use]
    pub fn data_generation(&self) -> u64 {
        self.data_generation
    }

    /// Chart-level axis chrome: ticks/labels, axis line and grid.
    #[must_use]
    pub fn chart_style(&self) -> ChartStyle {
        self.chart_style
    }

    /// Applies already-validated chart-level presentation.
    ///
    /// Bumps [`presentation_revision`](Self::presentation_revision) so the
    /// chart layer re-applies axis options on the next frame.
    pub fn set_chart_style(&mut self, style: ChartStyle) {
        self.chart_style = style;
        self.touch_presentation();
    }

    /// Monotonic counter bumped when chart or series presentation changes.
    ///
    /// `open` bumps it because it replaces the series; chart adapters compare
    /// it together with [`data_generation`](Self::data_generation) to re-apply
    /// axes and mark options without rebuilding on every frame.
    #[must_use]
    pub fn presentation_revision(&self) -> u64 {
        self.presentation_revision
    }

    /// Applies an already-validated presentation to the series at `index`.
    ///
    /// Returns `false` and leaves the revision unchanged when no series exists
    /// at `index`.
    pub fn set_series_presentation(&mut self, index: usize, presentation: Presentation) -> bool {
        let Some(named) = self
            .data
            .as_mut()
            .and_then(|data| data.series.get_mut(index))
        else {
            return false;
        };
        named.presentation = presentation;
        self.touch_presentation();
        true
    }

    pub(crate) fn touch_presentation(&mut self) {
        self.presentation_revision = self.presentation_revision.wrapping_add(1);
    }

    /// Monotonic counter bumped only when annotations change.
    ///
    /// Chart adapters compare it to rebuild rules and labels only on an
    /// annotation change, not on viewport commands.
    #[must_use]
    pub fn annotations_generation(&self) -> u64 {
        self.annotations_generation
    }

    /// Annotations in insertion order.
    #[must_use]
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }
}
