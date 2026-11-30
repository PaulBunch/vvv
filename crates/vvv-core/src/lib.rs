// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Domain core for `vvv`: axis model, series, logical annotations, and unified command dispatch.

pub mod command;
pub mod csv;

pub use command::{
    Command, CommandError, CommandOutput, CommandSpec, Effects, HelpReport, Payload, StatusReport,
    catalog, find, parse,
};

use std::path::{Path, PathBuf};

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
    points: Vec<Point>,
}

impl Series {
    /// Wraps points into a series.
    #[must_use]
    pub fn new(points: Vec<Point>) -> Self {
        Self { points }
    }

    /// The series points in file order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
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

    /// Exact domain bounds of the points, or `None` when empty.
    #[must_use]
    pub fn bounds(&self) -> Option<Viewport> {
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
        Some(bounds)
    }
}

/// A user annotation anchored to logical domain coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    /// Vertical marker line at domain coordinate `x`.
    VerticalLine {
        /// Domain X coordinate.
        x: f64,
        /// Optional label.
        label: Option<String>,
    },
    /// Horizontal marker line at domain coordinate `y`.
    HorizontalLine {
        /// Domain Y coordinate.
        y: f64,
        /// Optional label.
        label: Option<String>,
    },
    /// Highlighted interval `[x1, x2]` on the X axis.
    Zone {
        /// Interval start.
        x1: f64,
        /// Interval end.
        x2: f64,
        /// Optional label.
        label: Option<String>,
    },
}

/// Headless domain core state.
#[derive(Debug, Default)]
pub struct CoreState {
    pub(crate) dataset: Option<PathBuf>,
    pub(crate) session_path: Option<PathBuf>,
    pub(crate) series: Option<Series>,
    pub(crate) series_count: usize,
    pub(crate) viewport: Viewport,
    pub(crate) annotations: Vec<Annotation>,
    pub(crate) generation: u64,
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
        self.series_count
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

    /// Number of points in the active dataset.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.series.as_ref().map_or(0, Series::len)
    }

    /// The loaded series, if any.
    #[must_use]
    pub fn series(&self) -> Option<&Series> {
        self.series.as_ref()
    }

    /// Exact domain bounds of the loaded series, if any.
    #[must_use]
    pub fn data_range(&self) -> Option<Viewport> {
        self.series.as_ref().and_then(Series::bounds)
    }

    /// The current logical viewport.
    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    /// Monotonic counter bumped after every successfully executed command.
    ///
    /// Consumers that cache derived views (the chart texture) compare it to
    /// know when the dataset or viewport changed.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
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

    #[test]
    fn default_state_is_empty() {
        let state = CoreState::new();
        assert_eq!(state.series_count(), 0);
        assert_eq!(state.point_count(), 0);
        assert!(state.dataset_path().is_none());
        assert!(state.series().is_none());
        assert!(state.data_range().is_none());
        assert!(state.annotations().is_empty());
        assert_eq!(state.viewport(), Viewport::default());
        assert_eq!(state.generation(), 0);
    }

    #[test]
    fn series_bounds_cover_all_points() {
        let series = Series::new(vec![
            Point { x: 2.0, y: -1.0 },
            Point { x: -3.0, y: 4.0 },
            Point { x: 0.0, y: 1.0 },
        ]);
        assert_eq!(series.len(), 3);
        assert!(!series.is_empty());
        assert_eq!(
            series.bounds(),
            Some(Viewport {
                x_min: -3.0,
                x_max: 2.0,
                y_min: -1.0,
                y_max: 4.0,
            })
        );
        assert!(Series::new(Vec::new()).bounds().is_none());
    }
}
