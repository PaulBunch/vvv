// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart viewport: applying the core view and reading the live one back.

use ferrochart_core::Error;
use ferrochart_core::price_scale::ScaleSide;
use vvv_core::{AxisView, ViewMode, ViewState};

use super::ChartView;

impl ChartView {
    /// Applies the core per-axis view once per `revision`.
    ///
    /// X follows the desired mode; the right price scale is made automatic or
    /// pinned to the requested range. The left axis is ignored: the `Chart`
    /// only has a right price scale (a documented limitation).
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the range is not finite and increasing.
    pub fn apply_view(&mut self, view: ViewState, revision: u64) -> Result<bool, Error> {
        if self.applied_revision == Some(revision) {
            return Ok(false);
        }
        let x_mode = view.x.mode;
        if x_mode == ViewMode::Auto {
            // The engine applies the 3% margin configured in `new`, so `fit`
            // and the double-click fit share one source of truth.
            self.chart.fit_content();
        } else {
            let from_ms = (view.x.min * 1000.0).round() as i64;
            let to_ms = (view.x.max * 1000.0).round() as i64;
            let range = {
                let index = self.chart.data_view().time_index();
                if index.is_empty() {
                    None
                } else {
                    let from = index.lower_bound(from_ms);
                    let mut to = index.lower_bound(to_ms);
                    if to <= from {
                        to = from + 1;
                    }
                    Some((from, to))
                }
            };
            if let Some((from, to)) = range {
                self.chart
                    .time_scale()
                    .set_visible_range(from as f64, to as f64)?;
            }
        }

        let pane = self.chart.main_pane();
        if let Some(scale) = self.chart.price_scale(pane, ScaleSide::Right) {
            match view.right.mode {
                ViewMode::Auto => {
                    scale.set_auto_scale(true);
                    // 10% air above and below, matching the `Chart` price fit.
                    scale.set_margins(0.1, 0.1)?;
                }
                ViewMode::Manual => {
                    // A manual range is exact: no extra air is added.
                    scale.set_range(view.right.min, view.right.max)?;
                    scale.set_margins(0.0, 0.0)?;
                }
            }
        }

        self.applied_revision = Some(revision);
        self.synced_view = Some(self.snapshot_view(x_mode));
        Ok(true)
    }

    /// The live per-axis view when it moved since the last sync.
    pub fn take_engine_view_state(&mut self) -> Option<ViewState> {
        let (min, max) = self.visible_seconds()?;
        let pane = self.chart.main_pane();
        let (right_mode, right_range) = match self.chart.price_scale(pane, ScaleSide::Right) {
            Some(scale) => (
                if scale.auto_scale() {
                    ViewMode::Auto
                } else {
                    ViewMode::Manual
                },
                scale.range(),
            ),
            None => (ViewMode::Auto, (0.0, 1.0)),
        };
        // A moved X range is interactive pan/zoom; the stored mode only holds
        // while the range is the one that was applied.
        let x_mode = match &self.synced_view {
            Some(synced) if (synced.x.min, synced.x.max) == (min, max) => synced.x.mode,
            _ => ViewMode::Manual,
        };
        let live = ViewState {
            x: AxisView {
                mode: x_mode,
                min,
                max,
            },
            left: AxisView::auto(),
            right: AxisView {
                mode: right_mode,
                min: right_range.0,
                max: right_range.1,
            },
        };
        if self.synced_view == Some(live) {
            return None;
        }
        self.synced_view = Some(live);
        Some(live)
    }

    /// The live core view, captured after applying a desired one.
    fn snapshot_view(&mut self, x_mode: ViewMode) -> ViewState {
        let x = match self.visible_seconds() {
            Some((min, max)) => AxisView {
                mode: x_mode,
                min,
                max,
            },
            None => AxisView::auto(),
        };
        let pane = self.chart.main_pane();
        let right = match self.chart.price_scale(pane, ScaleSide::Right) {
            Some(scale) => AxisView {
                mode: if scale.auto_scale() {
                    ViewMode::Auto
                } else {
                    ViewMode::Manual
                },
                min: scale.range().0,
                max: scale.range().1,
            },
            None => AxisView::auto(),
        };
        ViewState {
            x,
            left: AxisView::auto(),
            right,
        }
    }

    /// Visible range in Unix seconds, clamped to the bar extent.
    fn visible_seconds(&mut self) -> Option<(f64, f64)> {
        let (from, to) = self.chart.time_scale().visible_range();
        let index = self.chart.data_view().time_index();
        if index.is_empty() {
            return None;
        }
        let first = index.first_index();
        let last = index.end_index() - 1;
        let at = |i: f64| {
            index
                .time_at((i.round() as i64).clamp(first, last))
                .map(|ms| ms as f64 / 1000.0)
        };
        Some((at(from)?, at(to)?))
    }
}
