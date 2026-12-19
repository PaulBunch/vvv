// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Explicit axis model: axis kind, domain key, and per-axis view state.

use std::fmt;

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

/// Per-axis state of one auxiliary chart pane.
///
/// Auxiliary panes share the chart's time axis (`ViewState::x`); only their
/// right price scale has independent auto/manual state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneViewState {
    /// Right value axis of the pane.
    pub right: AxisView,
}

impl Default for PaneViewState {
    fn default() -> Self {
        Self {
            right: AxisView::auto(),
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
