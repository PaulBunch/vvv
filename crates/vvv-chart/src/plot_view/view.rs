// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Viewport application, live view read-back, input forwarding and frame
//! lifecycle for the plot.

use ferrochart_core::Error;
use ferrochart_core::frame::Invalidation;
use ferrochart_core::geom::SizeCss;
use ferrochart_core::interaction::{InputEvent, InputResult};
use ferrochart_plot::{AxisId, AxisOptions};
use vvv_core::{AxisView, ViewMode, ViewState, Viewport};

use super::PlotView;

impl PlotView {
    /// Applies the core desired viewport once per `revision`.
    ///
    /// Kept for callers that only carry X and the right value axis: X and the
    /// right axis become manual and the left axis stays automatic.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the viewport is not finite and increasing.
    pub fn apply_core_view(&mut self, viewport: Viewport, revision: u64) -> Result<bool, Error> {
        self.apply_core_view_state(ViewState::from_viewport_manual(viewport), revision)
    }

    /// Applies the core X view and either fixes the right Y range or lets both
    /// value axes follow their drawn data.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the viewport is not finite and increasing.
    pub fn apply_core_view_auto_y(
        &mut self,
        viewport: Viewport,
        revision: u64,
        y_auto: bool,
    ) -> Result<bool, Error> {
        let view = if y_auto {
            ViewState {
                x: AxisView::manual(viewport.x_min, viewport.x_max),
                left: AxisView::auto(),
                right: AxisView {
                    mode: ViewMode::Auto,
                    min: viewport.y_min,
                    max: viewport.y_max,
                },
            }
        } else {
            ViewState::from_viewport_manual(viewport)
        };
        self.apply_core_view_state(view, revision)
    }

    /// Applies per-axis modes and ranges once per `revision`.
    ///
    /// Every axis returns to its configured range (automatic axes follow the
    /// drawn data), then each manual axis is pinned with [`Plot::set_view`].
    /// An automatic X axis is never pinned.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if a manual range is not finite and
    /// increasing.
    pub fn apply_core_view_state(&mut self, view: ViewState, revision: u64) -> Result<bool, Error> {
        if self.applied_revision == Some(revision) {
            return Ok(false);
        }
        self.plot.fit();
        // The fit event belongs to this command, not to the user.
        for event in self.plot.drain_events() {
            let _ = event;
        }
        for (id, axis, scale) in [
            (AxisId::X, view.x, self.x_scale),
            (AxisId::Left, view.left, 1.0),
            (AxisId::Right, view.right, 1.0),
        ] {
            if axis.mode == ViewMode::Manual {
                self.plot.set_view(id, axis.min * scale, axis.max * scale)?;
            }
        }
        self.applied_revision = Some(revision);
        // Automatic ranges settle during the next frame; the first read-back
        // after rendering sees them.
        self.synced_view = Some(self.live_view_state());
        Ok(true)
    }

    /// Whether the right value axis follows its automatic range.
    #[must_use]
    pub fn y_auto(&self) -> bool {
        self.plot.axis_auto(AxisId::Right)
    }

    /// The live per-axis view, translated from `Plot` units back to core units.
    #[must_use]
    pub fn live_view_state(&self) -> ViewState {
        let view = |id, scale: f64| {
            let (min, max) = self.plot.view(id);
            AxisView {
                mode: if self.plot.axis_auto(id) {
                    ViewMode::Auto
                } else {
                    ViewMode::Manual
                },
                min: min / scale,
                max: max / scale,
            }
        };
        ViewState {
            x: view(AxisId::X, self.x_scale),
            left: view(AxisId::Left, 1.0),
            right: view(AxisId::Right, 1.0),
        }
    }

    /// The live viewport, translated from `Plot` units back to core units.
    #[must_use]
    pub fn live_view(&self) -> Viewport {
        self.live_view_state().viewport()
    }

    /// Returns the live per-axis view when it differs from the last synced one.
    ///
    /// The UI writes the returned value into the core without bumping the
    /// desired-viewport revision, so it is not applied back to the plot.
    pub fn take_engine_view_state(&mut self) -> Option<ViewState> {
        if self.marks.is_empty() {
            return None;
        }
        let live = self.live_view_state();
        if self.synced_view == Some(live) {
            return None;
        }
        self.synced_view = Some(live);
        Some(live)
    }

    /// Returns the live X/right viewport when it differs from the last sync.
    pub fn take_engine_view(&mut self) -> Option<Viewport> {
        self.take_engine_view_state().map(ViewState::viewport)
    }

    /// Forwards a host event to the plot.
    pub fn handle_input(&mut self, event: InputEvent) -> InputResult {
        self.plot.handle_input(event)
    }

    /// Whether the plot has pending redraw work (input, kinetic, data).
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        self.plot.needs_redraw() != Invalidation::None
    }

    /// Removes the marks and restores default axes, keeping the `Plot` itself.
    pub fn clear(&mut self) {
        for id in self.marks.drain(..) {
            let _ = self.plot.remove_mark(id);
        }
        if self.data_revision.take().is_some() {
            let _ = self.plot.set_axis(AxisId::X, AxisOptions::default());
            self.x_scale = 1.0;
        }
        self.remove_annotation_rules();
        self.categories.clear();
        self.presentation_revision = None;
        self.annotations_revision = None;
        self.applied_revision = None;
        self.synced_view = None;
    }

    /// Resizes the plot; CSS pixels equal physical pixels (device ratio 1).
    pub fn resize(&mut self, width: u32, height: u32) {
        self.plot.resize(
            SizeCss {
                w: width as f32,
                h: height as f32,
            },
            1.0,
        );
    }
}
