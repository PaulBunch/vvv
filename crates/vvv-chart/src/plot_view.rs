// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party `Plot` view: one plot, one mark and the dataset revision.
//!
//! [`PlotView::set_data`] rebuilds mark columns only when the caller reports a
//! new dataset revision. Viewport changes only move the plot view, so repeated
//! redraws on pan/zoom do not allocate new `MarkData`.

use ferrochart_core::appearance::{CrosshairStyle, Padding};
use ferrochart_core::geom::Css;
use ferrochart_core::interaction::CrosshairMode;
use ferrochart_plot::{MarkId, Plot, PlotOptions, RuleId};
use vvv_core::{CursorLines, CursorMode, CursorSettings, ViewState};

mod adapters;
mod annotations;
mod data;
mod view;

#[cfg(test)]
mod tests;

/// A `Plot` reused across frames with data rebuilt only on a new dataset.
#[derive(Debug)]
pub struct PlotView {
    plot: Plot,
    marks: Vec<MarkId>,
    rules: Vec<RuleId>,
    categories: Vec<String>,
    data_revision: Option<u64>,
    /// Core presentation revision already applied to axes and marks.
    presentation_revision: Option<u64>,
    /// Core viewport revision already applied to the plot.
    applied_revision: Option<u64>,
    /// Core viewport matching the last applied or read-back live view.
    synced_view: Option<ViewState>,
    /// `(annotations generation, data generation)` of the installed rules.
    annotations_revision: Option<(u64, u64)>,
    /// Core timestamps are Unix seconds; `Plot` date axes expect UTC ms.
    x_scale: f64,
}

impl Default for PlotView {
    fn default() -> Self {
        Self::new()
    }
}

impl PlotView {
    /// An empty plot with the default theme and axes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            plot: Plot::new(PlotOptions {
                theme: crate::theme::GRUVBOX_DARK.chart_theme(),
                padding: Padding::all(Css(crate::theme::VIEW_PADDING)),
                crosshair_mode: CrosshairMode::Hidden,
                crosshair_style: CrosshairStyle::default(),
                ..PlotOptions::default()
            }),
            marks: Vec::new(),
            rules: Vec::new(),
            categories: Vec::new(),
            data_revision: None,
            presentation_revision: None,
            applied_revision: None,
            synced_view: None,
            annotations_revision: None,
            x_scale: 1.0,
        }
    }

    /// The plot itself, for reads such as `view` and `axis`.
    #[must_use]
    pub fn plot(&self) -> &Plot {
        &self.plot
    }

    /// Applies cursor mode, crosshair shape/labels and hover highlight.
    pub fn set_cursor_settings(&mut self, settings: CursorSettings) {
        let mode = match settings.mode {
            CursorMode::Off => CrosshairMode::Hidden,
            CursorMode::Follow => CrosshairMode::Normal,
            CursorMode::Magnet => CrosshairMode::Magnet,
        };
        let (vertical, horizontal) = match settings.lines {
            CursorLines::Cross => (true, true),
            CursorLines::Horizontal => (false, true),
            CursorLines::Vertical => (true, false),
        };
        let dot = self.plot.crosshair_style().dot;
        self.plot.set_crosshair_mode(mode);
        self.plot.set_crosshair_style(CrosshairStyle {
            vertical,
            horizontal,
            labels: settings.labels,
            dot,
        });
        self.plot.set_hover_highlight(settings.highlight);
    }

    /// Revision of the installed dataset, if any.
    #[must_use]
    pub fn data_revision(&self) -> Option<u64> {
        self.data_revision
    }

    pub(crate) fn plot_mut(&mut self) -> &mut Plot {
        &mut self.plot
    }
}
