// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Domain core for `vvv`: axis model, series, logical annotations, and unified command dispatch.

pub mod command;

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
    pub(crate) points: usize,
    pub(crate) series_count: usize,
    pub(crate) viewport: Viewport,
    pub(crate) annotations: Vec<Annotation>,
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

    /// Number of points in the active dataset (0 until the CSV loader lands).
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.points
    }

    /// The current logical viewport.
    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.viewport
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
        assert!(state.annotations().is_empty());
        assert_eq!(state.viewport(), Viewport::default());
    }
}
