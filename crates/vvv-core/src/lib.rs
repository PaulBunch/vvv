// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Domain core for `vvv`: axis model, series, logical annotations, and unified command dispatch.

pub mod command;
pub mod csv;
mod cursor;
pub mod datetime;
mod display;
pub mod layout;
pub mod ohlc;
pub mod presentation;
pub mod profile;
pub mod profile_store;
pub mod table;

mod annotation;
mod axis;
mod clamp;
mod focus;
mod series;
mod state;
mod sync;

pub use annotation::{Anchor, Annotation};
pub use axis::{
    AxisKind, AxisView, KeyKind, PaneViewState, ViewAxis, ViewMode, ViewState, Viewport,
};
pub use command::{
    Availability, Command, CommandError, CommandOutput, CommandSpec, DatasetListEntry,
    DatasetListReport, Effects, HelpReport, OptionSpec, Payload, PositionalSpec, SelectorSpec,
    SeriesListEntry, SeriesListReport, StatusReport, TargetClass, ValueKind, ViewListEntry,
    ViewListReport, catalog, find, parse,
};
pub use cursor::{CursorIconMode, CursorLines, CursorSettings};
pub use focus::{
    FocusError, FocusPath, FocusSnapshot, FocusState, KeyboardFocus, PRIMARY_PANE, PaneId,
    VOLUME_PANE, ViewFocusSnapshot, ViewId,
};
pub use layout::{
    LayoutError, LayoutLeaf, LayoutNode, LayoutRect, LayoutSeparator, LayoutTree,
    MIN_VIEW_HEIGHT_CSS, MIN_VIEW_WIDTH_CSS, Orientation, VIEW_SEPARATOR_CSS,
    VIEW_SEPARATOR_HIT_CSS, ViewKind,
};
pub use ohlc::OhlcBars;
pub use presentation::{
    AxisStyle, ChartStyle, Color, DEFAULT_OVERLAY_HEIGHT, DEFAULT_PANE_HEIGHT, LineStyle,
    MIN_PANE_HEIGHT_CSS, MarkKind, PANE_SEPARATOR_CSS, PaneStyle, Presentation, SERIES_PALETTE,
    VolumeMode, YAxis,
};
pub use series::{Dataset, NamedSeries, Point, Series};
pub use state::{
    CoreState, DEFAULT_TABLE_PAD, DatasetEntry, DatasetId, DatasetSummary, SeriesId, SplitSide,
    TableViewState, ViewSeries,
};
pub use sync::{SyncGroup, SyncScope};
pub use table::{TableColumns, TableData};

#[cfg(test)]
mod tests;
