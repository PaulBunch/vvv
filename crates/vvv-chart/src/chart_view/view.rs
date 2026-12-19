// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart viewport: applying the core view and reading the live one back.

use ferrochart_core::Error;
use ferrochart_core::data::TimeIndex;
use ferrochart_core::price_scale::ScaleSide;
use vvv_core::{
    AxisView, PRIMARY_PANE, PaneId as CorePaneId, PaneViewState, VOLUME_PANE, ViewMode, ViewState,
};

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
            if !(view.x.min.is_finite() && view.x.max.is_finite()) {
                return Err(Error::InvalidArgument(
                    "the visible range must be finite with from < to",
                ));
            }
            let range = {
                let index = self.chart.data_view().time_index();
                if index.is_empty() {
                    None
                } else {
                    index_of_time_ms(index, view.x.min * 1000.0)
                        .zip(index_of_time_ms(index, view.x.max * 1000.0))
                }
            };
            if let Some((from, to)) = range {
                self.chart.time_scale().set_visible_range(from, to)?;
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

    /// Applies the core right-axis state of an auxiliary pane once per
    /// `revision`, without touching the primary pane.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the range is not finite and increasing.
    pub fn apply_pane_view(
        &mut self,
        pane: CorePaneId,
        state: PaneViewState,
        revision: u64,
    ) -> Result<bool, Error> {
        if self.applied_pane_revisions.get(&pane) == Some(&revision) {
            return Ok(false);
        }
        let Some(vendor_pane) = self.vendor_pane_for(pane) else {
            return Ok(false);
        };
        if let Some(scale) = self.chart.price_scale(vendor_pane, ScaleSide::Right) {
            match state.right.mode {
                ViewMode::Auto => {
                    scale.set_auto_scale(true);
                    scale.set_margins(0.1, 0.1)?;
                }
                ViewMode::Manual => {
                    scale.set_range(state.right.min, state.right.max)?;
                    scale.set_margins(0.0, 0.0)?;
                }
            }
            let live = PaneViewState {
                right: AxisView {
                    mode: if scale.auto_scale() {
                        ViewMode::Auto
                    } else {
                        ViewMode::Manual
                    },
                    min: scale.range().0,
                    max: scale.range().1,
                },
            };
            self.synced_panes.insert(pane, live);
        }
        self.applied_pane_revisions.insert(pane, revision);
        Ok(true)
    }

    /// Live auxiliary pane states that changed since the last read-back.
    pub fn take_engine_pane_view_states(&mut self) -> Vec<(CorePaneId, PaneViewState)> {
        let Some(vendor_pane) = self.volume_pane else {
            return Vec::new();
        };
        let Some(scale) = self.chart.price_scale(vendor_pane, ScaleSide::Right) else {
            return Vec::new();
        };
        let live = PaneViewState {
            right: AxisView {
                mode: if scale.auto_scale() {
                    ViewMode::Auto
                } else {
                    ViewMode::Manual
                },
                min: scale.range().0,
                max: scale.range().1,
            },
        };
        if self.synced_panes.get(&VOLUME_PANE) == Some(&live) {
            return Vec::new();
        }
        self.synced_panes.insert(VOLUME_PANE, live);
        vec![(VOLUME_PANE, live)]
    }

    fn vendor_pane_for(&self, pane: CorePaneId) -> Option<ferrochart_core::data::PaneId> {
        if pane == PRIMARY_PANE {
            Some(self.chart.main_pane())
        } else if pane == VOLUME_PANE {
            self.volume_pane
        } else {
            None
        }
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

    /// Visible range in Unix seconds, interpolated from the fractional logical
    /// indices and extrapolated beyond the data.
    fn visible_seconds(&mut self) -> Option<(f64, f64)> {
        let (from, to) = self.chart.time_scale().visible_range();
        let index = self.chart.data_view().time_index();
        let at = |i: f64| time_of_index_ms(index, i).map(|ms| ms / 1000.0);
        Some((at(from)?, at(to)?))
    }
}

/// Spacing used to extrapolate times when the axis has a single slot (ms).
const DEFAULT_STEP_MS: f64 = 60_000.0;

fn step_ms(index: &TimeIndex, at_end: bool) -> f64 {
    let (first, end) = (index.first_index(), index.end_index());
    let pair = if at_end {
        (index.time_at(end - 2), index.time_at(end - 1))
    } else {
        (index.time_at(first), index.time_at(first + 1))
    };
    match pair {
        (Some(a), Some(b)) if b > a => (b - a) as f64,
        _ => DEFAULT_STEP_MS,
    }
}

/// Logical index of `time_ms`: exact on slots, interpolated between them and
/// extrapolated outside; `None` without data or for a non-finite time.
fn index_of_time_ms(index: &TimeIndex, time_ms: f64) -> Option<f64> {
    if index.is_empty() || !time_ms.is_finite() {
        return None;
    }
    let (first, last) = (index.first_index(), index.end_index() - 1);
    let (t0, t1) = (index.time_at(first)? as f64, index.time_at(last)? as f64);
    if time_ms > t1 {
        return Some(last as f64 + (time_ms - t1) / step_ms(index, true));
    }
    if time_ms < t0 {
        return Some(first as f64 - (t0 - time_ms) / step_ms(index, false));
    }
    let pos = index.times().partition_point(|&t| (t as f64) < time_ms);
    let j = first + i64::try_from(pos).ok()?;
    let tj = index.time_at(j)? as f64;
    if tj == time_ms {
        return Some(j as f64);
    }
    let tp = index.time_at(j - 1)? as f64;
    Some((j - 1) as f64 + (time_ms - tp) / (tj - tp))
}

/// Time in milliseconds of the fractional logical index `i` (the inverse of
/// [`index_of_time_ms`]).
fn time_of_index_ms(index: &TimeIndex, i: f64) -> Option<f64> {
    if index.is_empty() || !i.is_finite() {
        return None;
    }
    let (first, last) = (index.first_index(), index.end_index() - 1);
    let (t0, t1) = (index.time_at(first)? as f64, index.time_at(last)? as f64);
    if i >= last as f64 {
        return Some(t1 + (i - last as f64) * step_ms(index, true));
    }
    if i <= first as f64 {
        return Some(t0 - (first as f64 - i) * step_ms(index, false));
    }
    let j = i.floor() as i64;
    let a = index.time_at(j)? as f64;
    let b = index.time_at(j + 1)? as f64;
    Some(a + (i - j as f64) * (b - a))
}
