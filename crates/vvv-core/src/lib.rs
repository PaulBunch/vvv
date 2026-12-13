// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Domain core for `vvv`: axis model, series, logical annotations, and unified command dispatch.

pub mod command;
pub mod csv;
pub mod datetime;
mod display;
pub mod ohlc;
pub mod presentation;
pub mod profile;
pub mod profile_store;
pub mod session;
pub mod table;

pub use command::{
    Command, CommandError, CommandOutput, CommandSpec, Effects, HelpReport, Payload, StatusReport,
    catalog, find, parse,
};
pub use ohlc::OhlcBars;
pub use presentation::{
    AxisStyle, ChartStyle, Color, LineStyle, MarkKind, Presentation, SERIES_PALETTE, YAxis,
};
pub use table::{TableColumns, TableData};

use std::fmt;
use std::path::{Path, PathBuf};

/// Role of the horizontal axis for a dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisKind {
    /// Continuous numeric X; intervals take space.
    ContinuousNumeric,
    /// Continuous date/time X; intervals take space.
    ContinuousDateTime,
    /// Equal-width slots indexed by a domain key (market bars, row indexes).
    DiscreteIndexed,
    /// Two continuous axes without a mandatory time order.
    ///
    /// Deliberately parsed as continuous numeric for now (X is a number,
    /// `KeyKind::Number`); the scatter/XY distinction lands in task 2.5.
    Xy,
    /// Named categories without a numeric metric on the X axis.
    Categorical,
}

impl AxisKind {
    /// Stable token used by status output and session files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ContinuousNumeric => "continuous-numeric",
            Self::ContinuousDateTime => "continuous-datetime",
            Self::DiscreteIndexed => "discrete-indexed",
            Self::Xy => "xy",
            Self::Categorical => "categorical",
        }
    }

    /// Parses the stable token produced by [`AxisKind::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "continuous-numeric" => Some(Self::ContinuousNumeric),
            "continuous-datetime" => Some(Self::ContinuousDateTime),
            "discrete-indexed" => Some(Self::DiscreteIndexed),
            "xy" => Some(Self::Xy),
            "categorical" => Some(Self::Categorical),
            _ => None,
        }
    }
}

impl fmt::Display for AxisKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Type of the horizontal domain key on a discrete axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// Numeric key (continuous X or a numeric row index).
    Number,
    /// Unix timestamp in seconds, UTC.
    Timestamp,
    /// Named category key.
    Category,
}

/// A typed anchor on the horizontal axis.
#[derive(Debug, Clone, PartialEq)]
pub enum Anchor {
    /// Continuous numeric X coordinate.
    Continuous(f64),
    /// Unix timestamp in seconds, UTC.
    Timestamp(i64),
    /// Category key; never a slot index.
    Category(String),
}

impl Anchor {
    /// Stable textual form: `x:<number>`, `t:<seconds>`, or `c:<key>`.
    #[must_use]
    pub fn to_token(&self) -> String {
        match self {
            Self::Continuous(x) => format!("x:{x}"),
            Self::Timestamp(timestamp) => format!("t:{timestamp}"),
            Self::Category(key) => format!("c:{key}"),
        }
    }

    /// Parses the stable token produced by [`Anchor::to_token`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        let (prefix, rest) = token.split_once(':')?;
        match prefix {
            "x" => rest.parse().ok().map(Self::Continuous),
            "t" => rest.parse().ok().map(Self::Timestamp),
            "c" => Some(Self::Category(rest.to_string())),
            _ => None,
        }
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_token())
    }
}

/// Whether an axis follows its drawn data or keeps a fixed visible range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// Follow the drawn data (vendor `AxisRange::Auto`).
    Auto,
    /// Keep a fixed visible range.
    Manual,
}

impl ViewMode {
    /// Stable token used by `status` and session files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
        }
    }

    /// Parses the stable token produced by [`ViewMode::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "auto" => Some(Self::Auto),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

impl fmt::Display for ViewMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One axis' visible range and auto/manual mode.
///
/// `range` is kept even while the axis is automatic: `fit` and `open` fill it
/// from the drawn data, and `view mode=manual` keeps the current visible range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisView {
    /// Whether the axis follows its data or a fixed range.
    pub mode: ViewMode,
    /// Visible range start in domain coordinates.
    pub min: f64,
    /// Visible range end in domain coordinates.
    pub max: f64,
}

impl AxisView {
    /// An automatic axis with the default `[0, 1]` range.
    #[must_use]
    pub const fn auto() -> Self {
        Self {
            mode: ViewMode::Auto,
            min: 0.0,
            max: 1.0,
        }
    }

    /// A manual axis pinned to `[min, max]`.
    #[must_use]
    pub const fn manual(min: f64, max: f64) -> Self {
        Self {
            mode: ViewMode::Manual,
            min,
            max,
        }
    }

    /// Whether the axis follows its data.
    #[must_use]
    pub const fn is_auto(self) -> bool {
        matches!(self.mode, ViewMode::Auto)
    }
}

/// Axis identifier used by single-axis commands (`axis=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewAxis {
    /// Horizontal X axis.
    X,
    /// Left value axis.
    Left,
    /// Right value axis.
    Right,
}

impl ViewAxis {
    /// Stable token used by the command parser and session files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// Parses the stable token produced by [`ViewAxis::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "x" => Some(Self::X),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

impl fmt::Display for ViewAxis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Per-axis view state for X, left Y and right Y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewState {
    /// Horizontal axis.
    pub x: AxisView,
    /// Left value axis.
    pub left: AxisView,
    /// Right value axis.
    pub right: AxisView,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            x: AxisView::auto(),
            left: AxisView::auto(),
            right: AxisView::auto(),
        }
    }
}

impl ViewState {
    /// The logical viewport: X plus the right (primary) value axis.
    #[must_use]
    pub const fn viewport(self) -> Viewport {
        Viewport {
            x_min: self.x.min,
            x_max: self.x.max,
            y_min: self.right.min,
            y_max: self.right.max,
        }
    }

    /// One axis' view.
    #[must_use]
    pub const fn axis(self, axis: ViewAxis) -> AxisView {
        match axis {
            ViewAxis::X => self.x,
            ViewAxis::Left => self.left,
            ViewAxis::Right => self.right,
        }
    }

    /// Mutable access to one axis' view.
    pub fn axis_mut(&mut self, axis: ViewAxis) -> &mut AxisView {
        match axis {
            ViewAxis::X => &mut self.x,
            ViewAxis::Left => &mut self.left,
            ViewAxis::Right => &mut self.right,
        }
    }

    /// All axes with explicit ranges and their stored modes.
    #[must_use]
    pub const fn auto_from_viewport(viewport: Viewport) -> Self {
        Self {
            x: AxisView {
                mode: ViewMode::Auto,
                min: viewport.x_min,
                max: viewport.x_max,
            },
            left: AxisView {
                mode: ViewMode::Auto,
                min: viewport.y_min,
                max: viewport.y_max,
            },
            right: AxisView {
                mode: ViewMode::Auto,
                min: viewport.y_min,
                max: viewport.y_max,
            },
        }
    }

    /// X and right pinned to `viewport`, left left automatic (old sessions).
    #[must_use]
    pub fn from_viewport_manual(viewport: Viewport) -> Self {
        Self {
            x: AxisView::manual(viewport.x_min, viewport.x_max),
            left: AxisView::auto(),
            right: AxisView::manual(viewport.y_min, viewport.y_max),
        }
    }
}

/// Logical 2D viewport in domain coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// Left domain coordinate.
    pub x_min: f64,
    /// Right domain coordinate.
    pub x_max: f64,
    /// Bottom domain coordinate.
    pub y_min: f64,
    /// Top domain coordinate.
    pub y_max: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            x_min: 0.0,
            x_max: 1.0,
            y_min: 0.0,
            y_max: 1.0,
        }
    }
}

/// One 2D point in domain coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Domain X coordinate.
    pub x: f64,
    /// Domain Y coordinate.
    pub y: f64,
}

/// A single loaded 2D series in domain coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    axis_kind: AxisKind,
    domain_key: KeyKind,
    categories: Vec<String>,
    points: Vec<Point>,
    bars: Option<OhlcBars>,
}

impl Series {
    /// Wraps points into a series with an explicit axis and domain-key type.
    #[must_use]
    pub fn new(points: Vec<Point>, axis_kind: AxisKind, domain_key: KeyKind) -> Self {
        Self {
            axis_kind,
            domain_key,
            categories: Vec::new(),
            points,
            bars: None,
        }
    }

    /// Wraps points into a categorical series with ordered category keys.
    #[must_use]
    pub fn with_categories(
        points: Vec<Point>,
        axis_kind: AxisKind,
        domain_key: KeyKind,
        categories: Vec<String>,
    ) -> Self {
        Self {
            axis_kind,
            domain_key,
            categories,
            points,
            bars: None,
        }
    }

    /// Wraps OHLC bars as a timestamp-indexed series.
    ///
    /// shortcut: points are the close projection until the columnar cache.
    #[must_use]
    pub fn with_ohlc(bars: OhlcBars) -> Self {
        let points = bars
            .time
            .iter()
            .zip(&bars.close)
            .map(|(&x, &y)| Point { x, y })
            .collect();
        Self {
            axis_kind: AxisKind::ContinuousDateTime,
            domain_key: KeyKind::Timestamp,
            categories: Vec::new(),
            points,
            bars: Some(bars),
        }
    }

    /// The role of the horizontal axis.
    #[must_use]
    pub fn axis_kind(&self) -> AxisKind {
        self.axis_kind
    }

    /// The type of the horizontal domain key.
    #[must_use]
    pub fn domain_key(&self) -> KeyKind {
        self.domain_key
    }

    /// Ordered category keys on a categorical X axis, if any.
    #[must_use]
    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    /// The series points in file order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// The OHLC bars behind this series, when it is an OHLC series.
    #[must_use]
    pub fn bars(&self) -> Option<&OhlcBars> {
        self.bars.as_ref()
    }

    /// Whether the series carries OHLC bars.
    #[must_use]
    pub fn is_ohlc(&self) -> bool {
        self.bars.is_some()
    }

    /// Number of points.
    #[must_use]
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Whether the series has no points.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Domain bounds of the series, or `None` when empty.
    ///
    /// For a categorical axis the X bounds cover the full slots `[0, n]`
    /// (each category is one slot wide), not only the point centers.
    #[must_use]
    pub fn bounds(&self) -> Option<Viewport> {
        if let Some(bars) = &self.bars {
            let first = *bars.time.first()?;
            let mut bounds = Viewport {
                x_min: first,
                x_max: first,
                y_min: f64::INFINITY,
                y_max: f64::NEG_INFINITY,
            };
            for &time in &bars.time {
                bounds.x_min = bounds.x_min.min(time);
                bounds.x_max = bounds.x_max.max(time);
            }
            for (&low, &high) in bars.low.iter().zip(&bars.high) {
                bounds.y_min = bounds.y_min.min(low);
                bounds.y_max = bounds.y_max.max(high);
            }
            return (bounds.y_min <= bounds.y_max).then_some(bounds);
        }
        let mut points = self.points.iter();
        let first = points.next()?;
        let mut bounds = Viewport {
            x_min: first.x,
            x_max: first.x,
            y_min: first.y,
            y_max: first.y,
        };
        for point in points {
            bounds.x_min = bounds.x_min.min(point.x);
            bounds.x_max = bounds.x_max.max(point.x);
            bounds.y_min = bounds.y_min.min(point.y);
            bounds.y_max = bounds.y_max.max(point.y);
        }
        if self.axis_kind == AxisKind::Categorical {
            bounds.x_min = bounds.x_min.min(0.0);
            bounds.x_max = (bounds.x_max + 1.0).max(self.categories.len() as f64);
        }
        Some(bounds)
    }
}

/// One named series from a parsed table.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedSeries {
    /// Column name the series was parsed from.
    pub name: String,
    /// The parsed points.
    pub series: Series,
    /// How the series is drawn.
    pub presentation: Presentation,
}

impl NamedSeries {
    /// Wraps a series under a display name.
    #[must_use]
    pub fn new(name: impl Into<String>, series: Series) -> Self {
        Self {
            name: name.into(),
            series,
            presentation: Presentation::default(),
        }
    }
}

/// A table parsed into one or more named series that share one X axis.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dataset {
    /// Dataset display name, usually the file stem.
    pub name: String,
    /// Series in mapping order.
    pub series: Vec<NamedSeries>,
}

impl Dataset {
    /// Wraps named series under a dataset name.
    #[must_use]
    pub fn new(name: impl Into<String>, series: Vec<NamedSeries>) -> Self {
        Self {
            name: name.into(),
            series,
        }
    }

    /// Number of series.
    #[must_use]
    pub fn len(&self) -> usize {
        self.series.len()
    }

    /// Whether the dataset has no series.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.series.is_empty()
    }

    /// The first series, if any.
    #[must_use]
    pub fn first(&self) -> Option<&NamedSeries> {
        self.series.first()
    }

    /// The first series' points, if any.
    #[must_use]
    pub fn first_series(&self) -> Option<&Series> {
        self.first().map(|named| &named.series)
    }

    /// Series names in mapping order.
    pub fn series_names(&self) -> impl Iterator<Item = &str> {
        self.series.iter().map(|named| named.name.as_str())
    }

    /// Whether any series carries OHLC bars.
    #[must_use]
    pub fn has_bars(&self) -> bool {
        self.series.iter().any(|named| named.series.is_ohlc())
    }

    /// Total points across all series.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.series.iter().map(|named| named.series.len()).sum()
    }

    /// Union of the series bounds, or `None` when every series is empty.
    #[must_use]
    pub fn bounds(&self) -> Option<Viewport> {
        self.series
            .iter()
            .filter_map(|named| named.series.bounds())
            .reduce(|a, b| Viewport {
                x_min: a.x_min.min(b.x_min),
                x_max: a.x_max.max(b.x_max),
                y_min: a.y_min.min(b.y_min),
                y_max: a.y_max.max(b.y_max),
            })
    }
}

/// A user annotation anchored to logical domain coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    /// Vertical marker line at a typed domain anchor.
    VerticalLine {
        /// Logical X anchor (never a raw row index).
        x: Anchor,
        /// Optional label.
        label: Option<String>,
    },
    /// Horizontal marker line at domain coordinate `y` on a value axis.
    HorizontalLine {
        /// Domain Y coordinate.
        y: f64,
        /// Value axis the line is measured against.
        axis: crate::YAxis,
        /// Optional label.
        label: Option<String>,
    },
    /// Highlighted interval `[x1, x2]` on the X axis.
    Zone {
        /// Interval start anchor.
        x1: Anchor,
        /// Interval end anchor.
        x2: Anchor,
        /// Optional label.
        label: Option<String>,
    },
}

/// Default spaces between data-table columns.
pub const DEFAULT_TABLE_PAD: usize = 2;

/// Headless domain core state.
#[derive(Debug)]
pub struct CoreState {
    pub(crate) dataset: Option<PathBuf>,
    pub(crate) session_path: Option<PathBuf>,
    pub(crate) profile: Option<crate::profile::ParsingProfile>,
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

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn simple_csv_open() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/simple.csv")
            .display()
            .to_string()
            .replace('\\', "\\\\");
        format!("open \"{path}\"")
    }

    #[test]
    fn default_state_is_empty() {
        let state = CoreState::new();
        assert_eq!(state.series_count(), 0);
        assert_eq!(state.point_count(), 0);
        assert!(state.dataset_path().is_none());
        assert!(state.series().is_none());
        assert!(state.axis_kind().is_none());
        assert!(state.domain_key().is_none());
        assert!(state.data_range().is_none());
        assert!(state.annotations().is_empty());
        assert_eq!(state.viewport(), Viewport::default());
        assert_eq!(state.chart_style(), ChartStyle::default());
        assert_eq!(state.generation(), 0);
        assert_eq!(state.data_generation(), 0);
        assert_eq!(state.presentation_revision(), 0);
        assert_eq!(state.viewport_revision(), 0);
        assert_eq!(state.annotations_generation(), 0);
    }

    #[test]
    fn set_chart_style_bumps_the_presentation_revision() {
        let mut state = CoreState::new();
        let side = AxisStyle {
            visible: Some(false),
            line_visible: Some(true),
            grid: Some(false),
        };
        let style = ChartStyle {
            x: side,
            left: side,
            right: side,
            ..ChartStyle::default()
        };
        state.set_chart_style(style);
        assert_eq!(state.chart_style(), style);
        assert_eq!(state.presentation_revision(), 1);

        state.set_chart_style(ChartStyle::default());
        assert_eq!(state.chart_style(), ChartStyle::default());
        assert_eq!(state.presentation_revision(), 2);
    }

    #[test]
    fn set_series_presentation_bumps_only_for_a_valid_index() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&simple_csv_open())?;
        let revision = state.presentation_revision();
        let presentation = Presentation {
            mark: MarkKind::Bars,
            ..Presentation::default()
        };

        assert!(state.set_series_presentation(0, presentation.clone()));
        assert_eq!(state.presentation_revision(), revision + 1);
        assert_eq!(
            state
                .data()
                .and_then(|data| data.series.first())
                .map(|named| &named.presentation),
            Some(&presentation)
        );

        assert!(!state.set_series_presentation(9, Presentation::default()));
        assert_eq!(state.presentation_revision(), revision + 1);
        Ok(())
    }

    #[test]
    fn successful_open_bumps_the_presentation_revision() -> TestResult {
        let mut state = CoreState::new();
        assert_eq!(state.presentation_revision(), 0);
        state.execute(&simple_csv_open())?;
        assert_eq!(state.presentation_revision(), 1);
        Ok(())
    }

    #[test]
    fn failed_open_keeps_the_presentation_revision() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&simple_csv_open())?;
        let revision = state.presentation_revision();
        let missing = std::env::temp_dir().join(format!(
            "vvv-missing-presentation-{}.csv",
            std::process::id()
        ));

        assert!(
            state
                .execute(&format!("open \"{}\"", missing.display()))
                .is_err()
        );
        assert_eq!(state.presentation_revision(), revision);
        assert_eq!(state.series_count(), 1);
        Ok(())
    }

    #[test]
    fn table_panel_parts_share_the_search_string() {
        let mut state = CoreState::new();
        assert_eq!(state.table_search(), "");

        state.set_table_search("open high");
        let (_, _, query) = state.table_panel_parts();
        assert_eq!(query, "open high", "the panel edits the core value");
        query.push('!');
        assert_eq!(state.table_search(), "open high!", "edits write back");

        state.set_table_search("");
        let (_, _, query) = state.table_panel_parts();
        assert!(query.is_empty(), "clearing the command clears the panel");
    }

    #[test]
    fn axis_kind_round_trips_through_its_token() {
        for kind in [
            AxisKind::ContinuousNumeric,
            AxisKind::ContinuousDateTime,
            AxisKind::DiscreteIndexed,
            AxisKind::Xy,
            AxisKind::Categorical,
        ] {
            assert_eq!(AxisKind::from_token(kind.as_str()), Some(kind));
            assert_eq!(AxisKind::from_token(&kind.to_string()), Some(kind));
        }
        assert_eq!(AxisKind::from_token("unknown"), None);
    }

    #[test]
    fn anchor_round_trips_through_its_token() {
        for anchor in [
            Anchor::Continuous(1.5),
            Anchor::Timestamp(1_704_153_600),
            Anchor::Category("Q1: north".to_string()),
        ] {
            assert_eq!(Anchor::from_token(&anchor.to_token()), Some(anchor.clone()));
        }
        assert_eq!(Anchor::from_token("q:1"), None);
    }

    #[test]
    fn series_bounds_cover_all_points() {
        let series = Series::new(
            vec![
                Point { x: 2.0, y: -1.0 },
                Point { x: -3.0, y: 4.0 },
                Point { x: 0.0, y: 1.0 },
            ],
            AxisKind::ContinuousNumeric,
            KeyKind::Number,
        );
        assert_eq!(series.len(), 3);
        assert!(!series.is_empty());
        assert_eq!(series.axis_kind(), AxisKind::ContinuousNumeric);
        assert_eq!(series.domain_key(), KeyKind::Number);
        assert_eq!(
            series.bounds(),
            Some(Viewport {
                x_min: -3.0,
                x_max: 2.0,
                y_min: -1.0,
                y_max: 4.0,
            })
        );
        assert!(
            Series::new(Vec::new(), AxisKind::Xy, KeyKind::Number)
                .bounds()
                .is_none()
        );
    }

    #[test]
    fn with_ohlc_projects_close_and_bounds() {
        let bars = OhlcBars {
            time: vec![100.0, 200.0],
            open: vec![10.0, 20.0],
            high: vec![15.0, 25.0],
            low: vec![8.0, 18.0],
            close: vec![12.0, 22.0],
            volume: None,
        };
        let series = Series::with_ohlc(bars);
        assert_eq!(series.len(), 2);
        assert!(!series.is_empty());
        assert!(series.is_ohlc());
        assert_eq!(series.axis_kind(), AxisKind::ContinuousDateTime);
        assert_eq!(series.domain_key(), KeyKind::Timestamp);
        assert!(series.categories().is_empty());
        assert_eq!(
            series.points(),
            [Point { x: 100.0, y: 12.0 }, Point { x: 200.0, y: 22.0 },]
        );
        assert_eq!(
            series.bounds(),
            Some(Viewport {
                x_min: 100.0,
                x_max: 200.0,
                y_min: 8.0,
                y_max: 25.0,
            })
        );
        assert!(Series::with_ohlc(OhlcBars::default()).bounds().is_none());
    }

    #[test]
    fn categorical_bounds_cover_full_slots() {
        let series = Series::with_categories(
            vec![Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 2.0 }],
            AxisKind::Categorical,
            KeyKind::Category,
            vec!["B".to_string(), "A".to_string()],
        );
        assert_eq!(
            series.bounds(),
            Some(Viewport {
                x_min: 0.0,
                x_max: 2.0,
                y_min: 1.0,
                y_max: 2.0,
            })
        );
    }

    #[test]
    fn annotation_anchors_survive_viewport_change_and_prepend() {
        let mut state = CoreState::new();
        state.data = Some(Dataset::new(
            "test",
            vec![NamedSeries::new(
                "close",
                Series::new(
                    vec![Point { x: 5.0, y: 1.0 }, Point { x: 6.0, y: 2.0 }],
                    AxisKind::ContinuousDateTime,
                    KeyKind::Timestamp,
                ),
            )],
        ));
        state.annotations.push(Annotation::VerticalLine {
            x: Anchor::Timestamp(5),
            label: Some("entry".to_string()),
        });
        state.annotations.push(Annotation::Zone {
            x1: Anchor::Timestamp(5),
            x2: Anchor::Timestamp(6),
            label: None,
        });
        let anchors = state.annotations().to_vec();

        state.view = crate::ViewState::from_viewport_manual(Viewport {
            x_min: 4.0,
            x_max: 7.0,
            y_min: 0.0,
            y_max: 3.0,
        });
        if let Some(named) = state.data.as_mut().and_then(|data| data.series.first_mut()) {
            named
                .series
                .points
                .splice(0..0, [Point { x: 3.0, y: 0.0 }, Point { x: 4.0, y: 0.5 }]);
        }

        assert_eq!(state.annotations(), anchors.as_slice());
        assert_eq!(state.annotations()[0], anchors[0]);
    }
}
