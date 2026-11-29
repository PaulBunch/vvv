// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party chart layer bridging `vvv-core` and the rendering engine.

pub mod render;

pub use render::{Backend, ChartRenderer};

use vvv_core::CoreState;

/// Logical 2D viewport bounds for chart rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartViewport {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
}

impl Default for ChartViewport {
    fn default() -> Self {
        Self {
            x_min: 0.0,
            x_max: 1.0,
            y_min: 0.0,
            y_max: 1.0,
        }
    }
}

/// Returns a short diagnostic summary for the chart layer.
#[must_use]
pub fn summary(core: &CoreState, viewport: ChartViewport) -> String {
    format!(
        "chart viewport [{}, {}] x [{}, {}], series={}",
        viewport.x_min,
        viewport.x_max,
        viewport.y_min,
        viewport.y_max,
        core.series_count()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_viewport_summary() {
        let core = CoreState::new();
        let text = summary(&core, ChartViewport::default());
        assert!(text.contains("series=0"));
    }
}
