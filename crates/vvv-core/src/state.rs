// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Headless domain core state shared by the CLI, GUI, and future MCP.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::focus::{FocusState, KeyboardFocus, PRIMARY_PANE, PaneId, VOLUME_PANE, ViewId};
use crate::profile::ParsingProfile;
use crate::sync::SyncGroup;
use crate::{
    Annotation, AxisKind, AxisView, ChartStyle, Dataset, KeyKind, PaneStyle, PaneViewState,
    Presentation, Series, TableColumns, TableData, ViewAxis, ViewState, Viewport, VolumeMode,
};

/// Default spaces between data-table columns.
pub const DEFAULT_TABLE_PAD: usize = 2;

/// Session-scoped dataset number (`1`, `2`, ...); never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DatasetId(pub(crate) u32);

impl DatasetId {
    /// Builds a valid dataset id; zero is not a valid id.
    #[must_use]
    pub const fn new(raw: u32) -> Option<Self> {
        if raw == 0 { None } else { Some(Self(raw)) }
    }

    /// Returns the numeric id.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Parses a bare positive decimal id.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        raw.parse::<u32>().ok().and_then(Self::new)
    }
}

impl fmt::Display for DatasetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// View-scoped series number (`1`, `2`, ...); reused when a series leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeriesId(pub(crate) u32);

impl SeriesId {
    /// Builds a valid series id; zero is not a valid id.
    #[must_use]
    pub const fn new(raw: u32) -> Option<Self> {
        if raw == 0 { None } else { Some(Self(raw)) }
    }

    /// Returns the numeric id.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Parses a bare positive decimal id.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        raw.parse::<u32>().ok().and_then(Self::new)
    }
}

impl fmt::Display for SeriesId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Side of the layout or of a new view relative to the focused view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitSide {
    /// Left side (before the focused view).
    Left,
    /// Right side (after the focused view).
    #[default]
    Right,
    /// Top side (before the focused view).
    Top,
    /// Bottom side (after the focused view).
    Bottom,
}

impl SplitSide {
    /// Stable token used by `layout`, `open` and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// Parses the stable token produced by [`SplitSide::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
}

impl fmt::Display for SplitSide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One registered session dataset and its parsed table.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetEntry {
    /// Session-scoped dataset number.
    pub id: DatasetId,
    /// Source file path.
    pub path: PathBuf,
    /// Stable hash of the file content.
    pub fingerprint: String,
    /// Parsing recipe recorded for this dataset.
    pub profile: ParsingProfile,
    /// Parsed series from the initial mapping; per-view mappings live on views.
    pub dataset: Dataset,
    /// Raw table snapshot and mapped-column metadata.
    pub table: TableData,
}

impl DatasetEntry {
    /// Display name of the dataset (usually the file stem).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.dataset.name
    }
}

/// One series resolved on a view, with its dataset source and presentation.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewSeries {
    /// View-scoped `Series id`.
    pub id: SeriesId,
    /// Source dataset id.
    pub dataset: DatasetId,
    /// Index of the series in the source dataset.
    pub dataset_series: usize,
    /// How the series is drawn on this view.
    pub presentation: Presentation,
}

/// Public view of one session dataset for `status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatasetSummary {
    /// Session-scoped dataset number.
    pub id: DatasetId,
    /// Display name.
    pub name: String,
    /// Source file path.
    pub path: PathBuf,
    /// Whether the dataset is displayed in the focused view or the open table.
    pub displayed: bool,
}

/// Per-view content: resolved series, materialized data and view-only state.
#[derive(Debug, Clone, Default)]
pub(crate) struct ViewContent {
    pub(crate) series: Vec<ViewSeries>,
    pub(crate) data: Dataset,
    pub(crate) chart_style: ChartStyle,
    pub(crate) pane_styles: BTreeMap<PaneId, PaneStyle>,
    pub(crate) pane_views: BTreeMap<PaneId, PaneViewState>,
    /// CSS height of the rendered pane area reported by the host, used to
    /// clamp pane height fractions to the vendor minimum.
    pub(crate) pane_area_height_css: Option<f32>,
    /// CSS height of the primary pane reported by the host, used to clamp the
    /// overlay fraction to the vendor minimum.
    pub(crate) primary_pane_height_css: Option<f32>,
    pub(crate) view: ViewState,
    pub(crate) annotations: Vec<Annotation>,
}

static EMPTY_TABLE: TableData = TableData {
    columns: Vec::new(),
    rows: Vec::new(),
    x: None,
    series: Vec::new(),
};

static EMPTY_PANE_STYLES: BTreeMap<PaneId, PaneStyle> = BTreeMap::new();

/// Headless domain core state.
#[derive(Debug)]
pub struct CoreState {
    pub(crate) profile: Option<ParsingProfile>,
    pub(crate) profile_store: Option<PathBuf>,
    pub(crate) datasets: Vec<DatasetEntry>,
    pub(crate) next_dataset_id: u32,
    pub(crate) table_dataset: Option<DatasetId>,
    pub(crate) columns: TableColumns,
    pub(crate) generation: u64,
    pub(crate) data_generation: u64,
    pub(crate) table_revision: u64,
    pub(crate) presentation_revision: u64,
    pub(crate) viewport_revision: u64,
    pub(crate) layout_revision: u64,
    pub(crate) annotations_generation: u64,
    pub(crate) show_table: bool,
    pub(crate) show_row_numbers: bool,
    pub(crate) table_pad: Option<usize>,
    pub(crate) table_search: String,
    pub(crate) layout: SplitSide,
    pub(crate) layout_area_css: Option<(f32, f32)>,
    pub(crate) focus: FocusState,
    pub(crate) keyboard_focus: KeyboardFocus,
    pub(crate) keyboard_focus_return: Vec<KeyboardFocus>,
    pub(crate) views: BTreeMap<ViewId, ViewContent>,
    pub(crate) sync_groups: Vec<SyncGroup>,
}

impl Default for CoreState {
    fn default() -> Self {
        Self {
            profile: None,
            profile_store: None,
            datasets: Vec::new(),
            next_dataset_id: 1,
            table_dataset: None,
            columns: TableColumns::default(),
            generation: 0,
            data_generation: 0,
            table_revision: 0,
            presentation_revision: 0,
            viewport_revision: 0,
            layout_revision: 0,
            annotations_generation: 0,
            show_table: false,
            show_row_numbers: true,
            table_pad: None,
            table_search: String::new(),
            layout: SplitSide::default(),
            layout_area_css: None,
            focus: FocusState::default(),
            keyboard_focus: KeyboardFocus::default(),
            keyboard_focus_return: Vec::new(),
            views: BTreeMap::new(),
            sync_groups: Vec::new(),
        }
    }
}

impl CoreState {
    /// Creates an empty domain core state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registered session datasets in creation order.
    #[must_use]
    pub fn datasets(&self) -> &[DatasetEntry] {
        &self.datasets
    }

    /// Looks up a dataset by its session id.
    #[must_use]
    pub fn dataset(&self, id: DatasetId) -> Option<&DatasetEntry> {
        self.datasets.iter().find(|entry| entry.id == id)
    }

    /// Current global view layout/placement side.
    #[must_use]
    pub fn layout(&self) -> SplitSide {
        self.layout
    }

    /// Existing views in layout order.
    pub fn view_ids(&self) -> impl Iterator<Item = ViewId> + '_ {
        self.focus.view_ids()
    }

    /// Materialized data of an explicit view, if the view exists.
    #[must_use]
    pub fn view_data_for(&self, view: ViewId) -> Option<&Dataset> {
        self.views.get(&view).map(|content| &content.data)
    }

    /// Logical chart panes available on an OHLC view.
    ///
    /// The primary pane always exists on an OHLC view; the volume pane exists
    /// when the view has volume data and its volume mode is `Pane`.
    #[must_use]
    pub fn view_panes(&self, view: ViewId) -> Vec<PaneId> {
        let Some(content) = self.content(view) else {
            return Vec::new();
        };
        if self.view_kind_for(view) != Some(crate::ViewKind::Chart) {
            return Vec::new();
        }
        let mut panes = vec![PRIMARY_PANE];
        if !content.data.has_bars() {
            return panes;
        }
        let has_volume = content.data.series.iter().any(|named| {
            named
                .series
                .bars()
                .is_some_and(|bars| bars.volume.is_some())
        });
        let volume_in_pane =
            content
                .series
                .iter()
                .zip(&content.data.series)
                .any(|(series, named)| {
                    named
                        .series
                        .bars()
                        .is_some_and(|bars| bars.volume.is_some())
                        && series.presentation.volume == VolumeMode::Pane
                });
        if volume_in_pane && has_volume {
            panes.push(VOLUME_PANE);
        }
        panes
    }

    /// Series resolved on the focused view, in mapping order.
    #[must_use]
    pub fn view_series(&self) -> &[ViewSeries] {
        self.focused_content()
            .map_or(&[], |content| content.series.as_slice())
    }

    /// Series resolved on an explicit view.
    #[must_use]
    pub fn view_series_for(&self, view: ViewId) -> &[ViewSeries] {
        self.views
            .get(&view)
            .map_or(&[], |content| content.series.as_slice())
    }

    /// Annotations of an explicit view.
    #[must_use]
    pub fn view_annotations_for(&self, view: ViewId) -> &[Annotation] {
        self.views
            .get(&view)
            .map_or(&[], |content| content.annotations.as_slice())
    }

    /// Chart-level style of an explicit view.
    #[must_use]
    pub fn view_chart_style_for(&self, view: ViewId) -> ChartStyle {
        self.views
            .get(&view)
            .map_or_else(ChartStyle::default, |content| content.chart_style)
    }

    /// Chrome and height of an auxiliary pane of an explicit view.
    #[must_use]
    pub fn view_pane_style_for(&self, view: ViewId, pane: PaneId) -> PaneStyle {
        self.views
            .get(&view)
            .and_then(|content| content.pane_styles.get(&pane).copied())
            .unwrap_or_default()
    }

    /// Auxiliary pane styles of an explicit view, keyed by pane id.
    #[must_use]
    pub fn view_pane_styles_for(&self, view: ViewId) -> &BTreeMap<PaneId, PaneStyle> {
        self.views
            .get(&view)
            .map_or(&EMPTY_PANE_STYLES, |content| &content.pane_styles)
    }

    /// CSS height of the pane area reported by the host, if any.
    #[must_use]
    pub fn view_pane_area_height_css(&self, view: ViewId) -> Option<f32> {
        self.views
            .get(&view)
            .and_then(|content| content.pane_area_height_css)
    }

    /// Records the CSS height of the rendered pane area for a view.
    ///
    /// Headless callers have no pixel layout; the GUI reports the height so
    /// pane-height commands can respect the vendor minimum pane size.
    pub fn set_view_pane_area_height_css(&mut self, view: ViewId, height_css: f32) {
        if let Some(content) = self.views.get_mut(&view) {
            let height = (height_css.is_finite() && height_css > 0.0).then_some(height_css);
            if content.pane_area_height_css != height {
                content.pane_area_height_css = height;
            }
        }
    }

    /// CSS height of the primary pane reported by the host, if any.
    #[must_use]
    pub fn view_primary_pane_area_height_css(&self, view: ViewId) -> Option<f32> {
        self.views
            .get(&view)
            .and_then(|content| content.primary_pane_height_css)
    }

    /// Records the CSS height of the rendered primary pane for a view.
    pub fn set_view_primary_pane_area_height_css(&mut self, view: ViewId, height_css: f32) {
        if let Some(content) = self.views.get_mut(&view) {
            let height = (height_css.is_finite() && height_css > 0.0).then_some(height_css);
            if content.primary_pane_height_css != height {
                content.primary_pane_height_css = height;
            }
        }
    }

    /// Per-axis state of an explicit auxiliary chart pane.
    ///
    /// The primary pane's right scale lives in [`ViewState::right`] and is
    /// returned by [`Self::view_view_state_for`].
    #[must_use]
    pub fn view_pane_view_state_for(&self, view: ViewId, pane: PaneId) -> PaneViewState {
        let Some(content) = self.views.get(&view) else {
            return PaneViewState::default();
        };
        if pane == PRIMARY_PANE {
            PaneViewState {
                right: content.view.right,
            }
        } else {
            content.pane_views.get(&pane).copied().unwrap_or_default()
        }
    }

    /// Records the live right-axis state of an auxiliary pane.
    pub fn record_engine_pane_view_state_for(
        &mut self,
        view: ViewId,
        pane: PaneId,
        state: PaneViewState,
    ) {
        if pane == PRIMARY_PANE {
            if let Some(content) = self.views.get_mut(&view) {
                content.view.right = state.right;
            }
            return;
        }
        if let Some(content) = self.views.get_mut(&view) {
            content.pane_views.insert(pane, state);
        }
    }

    /// Per-axis state of an explicit view.
    #[must_use]
    pub fn view_view_state_for(&self, view: ViewId) -> ViewState {
        self.views
            .get(&view)
            .map_or_else(ViewState::default, |content| content.view)
    }

    /// Selected dataset shown by the data-table panel.
    #[must_use]
    pub fn table_dataset_id(&self) -> Option<DatasetId> {
        self.table_dataset
    }

    /// Revision bumped when the table dataset or its displayed state changes.
    #[must_use]
    pub fn table_revision(&self) -> u64 {
        self.table_revision
    }

    pub(crate) fn focused_content(&self) -> Option<&ViewContent> {
        self.focus
            .focused_view()
            .and_then(|view| self.views.get(&view))
    }

    pub(crate) fn focused_content_mut(&mut self) -> Option<&mut ViewContent> {
        let view = self.focus.focused_view()?;
        self.views.get_mut(&view)
    }

    pub(crate) fn content(&self, view: ViewId) -> Option<&ViewContent> {
        self.views.get(&view)
    }

    pub(crate) fn content_mut(&mut self, view: ViewId) -> Option<&mut ViewContent> {
        self.views.get_mut(&view)
    }

    pub(crate) fn touch_table(&mut self) {
        self.table_revision = self.table_revision.wrapping_add(1);
    }

    /// Whether a dataset feeds the focused view or is shown in the open table.
    pub(crate) fn dataset_displayed(&self, id: DatasetId) -> bool {
        let in_view = self.focus.focused_view().is_some()
            && self.view_series().iter().any(|series| series.dataset == id);
        in_view || (self.show_table && self.table_dataset == Some(id))
    }

    /// Returns the number of loaded series on the focused view.
    #[must_use]
    pub fn series_count(&self) -> usize {
        self.data().map_or(0, Dataset::len)
    }

    /// The parsed dataset of the focused view, if any.
    #[must_use]
    pub fn data(&self) -> Option<&Dataset> {
        self.focused_content().map(|content| &content.data)
    }

    /// The raw tabular snapshot of the selected table dataset (empty before `open`).
    #[must_use]
    pub fn table(&self) -> &TableData {
        self.table_dataset
            .and_then(|id| self.dataset(id))
            .map_or(&EMPTY_TABLE, |entry| &entry.table)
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
        let table = self
            .table_dataset
            .and_then(|id| self.datasets.iter().find(|entry| entry.id == id))
            .map_or(&EMPTY_TABLE, |entry| &entry.table);
        (table, &self.columns, &mut self.table_search)
    }

    /// Path of the focused view's dataset, if it has series.
    #[must_use]
    pub fn dataset_path(&self) -> Option<&Path> {
        let content = self.focused_content()?;
        let dataset = content.series.first()?.dataset;
        self.dataset(dataset).map(|entry| entry.path.as_path())
    }

    /// Number of points across all loaded series of the focused view.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.data().map_or(0, Dataset::point_count)
    }

    /// The first loaded series of the focused view, if any.
    #[must_use]
    pub fn series(&self) -> Option<&Series> {
        self.data().and_then(Dataset::first_series)
    }

    /// Union of the loaded series bounds of the focused view, if any.
    #[must_use]
    pub fn data_range(&self) -> Option<Viewport> {
        self.data().and_then(Dataset::bounds)
    }

    /// Axis kind of the focused view's dataset, if any.
    #[must_use]
    pub fn axis_kind(&self) -> Option<AxisKind> {
        self.series().map(Series::axis_kind)
    }

    /// Horizontal domain-key type of the focused view's dataset, if any.
    #[must_use]
    pub fn domain_key(&self) -> Option<KeyKind> {
        self.series().map(Series::domain_key)
    }

    /// The current logical viewport of the focused view.
    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.view_state().viewport()
    }

    /// Per-axis modes and ranges for X, left and right of the focused view.
    #[must_use]
    pub fn view_state(&self) -> ViewState {
        self.focused_content()
            .map_or_else(ViewState::default, |content| content.view)
    }

    /// One axis' mode and range of the focused view.
    #[must_use]
    pub fn axis_view(&self, axis: ViewAxis) -> AxisView {
        self.view_state().axis(axis)
    }

    /// Monotonic counter bumped only when a command changes the desired
    /// viewport (`open`, `range`, `zoom`, `pan`, `fit`, `pin`).
    #[must_use]
    pub fn viewport_revision(&self) -> u64 {
        self.viewport_revision
    }

    /// Stores the live viewport reported by the chart engine on the focused view.
    pub fn record_engine_viewport(&mut self, viewport: Viewport) {
        if let Some(content) = self.focused_content_mut() {
            content.view.x.min = viewport.x_min;
            content.view.x.max = viewport.x_max;
            content.view.right.min = viewport.y_min;
            content.view.right.max = viewport.y_max;
        }
    }

    /// Mirrors the chart engine's per-axis modes and ranges on the focused view
    /// and synchronizes enabled axes to compatible peer views.
    pub fn record_engine_view_state(&mut self, state: ViewState) {
        if let Some(view) = self.focus.focused_view() {
            self.record_engine_view_state_for(view, state);
        }
    }

    /// Writes a view's live engine state and propagates its enabled axes to the
    /// members of its explicit sync group.
    ///
    /// Without an explicit sync group only the source view is written. Peers are
    /// never read back, so recording a peer cannot echo or oscillate. The
    /// viewport revision is bumped only when a peer axis actually changes.
    pub fn record_engine_view_state_for(&mut self, view: ViewId, state: ViewState) {
        if !self.views.contains_key(&view) {
            return;
        }
        let Some(group) = self.sync_group_for(view).cloned() else {
            if let Some(source) = self.views.get_mut(&view) {
                source.view = state;
            }
            return;
        };
        let scope = group.scope;
        let mut changed = false;
        for peer_id in &group.members {
            if *peer_id == view {
                continue;
            }
            let Some(peer) = self.views.get_mut(peer_id) else {
                continue;
            };
            if scope.x && peer.view.x != state.x {
                peer.view.x = state.x;
                changed = true;
            }
            if scope.left && peer.view.left != state.left {
                peer.view.left = state.left;
                changed = true;
            }
            if scope.right && peer.view.right != state.right {
                peer.view.right = state.right;
                changed = true;
            }
        }
        if let Some(source) = self.views.get_mut(&view) {
            source.view = state;
        }
        if changed {
            self.viewport_revision = self.viewport_revision.wrapping_add(1);
        }
    }

    /// Monotonic counter bumped after every successfully executed command.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Monotonic counter bumped when the focused view's data changes.
    #[must_use]
    pub fn data_generation(&self) -> u64 {
        self.data_generation
    }

    /// Chart-level axis chrome of the focused view.
    #[must_use]
    pub fn chart_style(&self) -> ChartStyle {
        self.focused_content()
            .map_or_else(ChartStyle::default, |content| content.chart_style)
    }

    /// Applies already-validated chart-level presentation to the focused view.
    pub fn set_chart_style(&mut self, style: ChartStyle) {
        if let Some(content) = self.focused_content_mut() {
            content.chart_style = style;
            self.touch_presentation();
        }
    }

    /// Monotonic counter bumped when chart or series presentation changes.
    #[must_use]
    pub fn presentation_revision(&self) -> u64 {
        self.presentation_revision
    }

    /// Applies an already-validated presentation to the series at `index` of
    /// the focused view.
    pub fn set_series_presentation(&mut self, index: usize, presentation: Presentation) -> bool {
        let Some(content) = self.focused_content_mut() else {
            return false;
        };
        let (Some(named), Some(series)) = (
            content.data.series.get_mut(index),
            content.series.get_mut(index),
        ) else {
            return false;
        };
        named.presentation = presentation.clone();
        series.presentation = presentation;
        self.touch_presentation();
        true
    }

    pub(crate) fn touch_presentation(&mut self) {
        self.presentation_revision = self.presentation_revision.wrapping_add(1);
    }

    /// Monotonic counter bumped only when annotations change.
    #[must_use]
    pub fn annotations_generation(&self) -> u64 {
        self.annotations_generation
    }

    /// Annotations of the focused view in insertion order.
    #[must_use]
    pub fn annotations(&self) -> &[Annotation] {
        self.focused_content()
            .map_or(&[], |content| content.annotations.as_slice())
    }
}
