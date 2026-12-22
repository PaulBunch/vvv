// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party `Chart` view: OHLC candles and volume over the shared dataset.
//!
//! [`ChartView::set_data_styled`] converts the core columns only on a new
//! dataset revision and applies presentation on its own revision, so a
//! presentation-only change never rebuilds the OHLC columns. Annotations are a
//! first-party [`LayerPlugin`](ferrochart_core::plugin::LayerPlugin) drawn in
//! logical coordinates, so pan, zoom and prepends need no layer rebuild.

use std::collections::BTreeMap;

use ferrochart_core::appearance::{Appearance, CrosshairStyle, Padding};
use ferrochart_core::chart::{ChartDataView, ChartOptions};
use ferrochart_core::data::{LayerPluginId, PaneId, SeriesId, ValueColumns};
use ferrochart_core::frame::{Frame, Invalidation, SeriesKind};
use ferrochart_core::geom::{Css, PointCss, RectPx, SizeCss};
use ferrochart_core::interaction::{CrosshairMode, InputEvent, InputResult};
use ferrochart_core::price_scale::ScaleSide;
use ferrochart_core::text::TextMeasurer;
use ferrochart_core::{Chart, Error};
use vvv_core::{
    CursorIconMode, CursorLines, CursorSettings, LayoutRect, PRIMARY_PANE, PaneId as CorePaneId,
    PaneViewState, VOLUME_PANE, ViewState, VolumeMode,
};

mod annotations;
mod data;
mod view;

#[cfg(test)]
mod tests;

/// A `Chart` reused across frames with the OHLC columns installed once.
pub struct ChartView {
    chart: Chart,
    candle: SeriesId,
    volume: Option<SeriesId>,
    volume_pane: Option<PaneId>,
    /// Applied volume mode, overlay height and pane height; a manual
    /// separator drag is kept while this triple does not change.
    volume_config: Option<(VolumeMode, f32, f32)>,
    has_volume: bool,
    /// Close projection of the bars, for the non-candle marks.
    close_columns: Option<ValueColumns>,
    /// The line-like series drawn when the mark is not `candles`.
    close_series: Option<(SeriesKind, SeriesId)>,
    /// OHLC columns cached for the `ohlc-bars` series, refilled with the data.
    ohlc_columns: Option<ferrochart_core::data::OhlcColumns>,
    /// The `OhlcBar` series drawn lazily for `mark=ohlc-bars`.
    ohlc_bar_series: Option<SeriesId>,
    data_revision: Option<u64>,
    /// Core presentation revision already applied to series and appearance.
    presentation_revision: Option<u64>,
    /// Core viewport revision already applied to the scales.
    applied_revision: Option<u64>,
    /// Core view matching the last applied or read-back live view.
    synced_view: Option<ViewState>,
    /// Core right-scale state of auxiliary panes matching the engine.
    synced_panes: BTreeMap<CorePaneId, PaneViewState>,
    /// Core viewport revision already applied to each auxiliary pane.
    applied_pane_revisions: BTreeMap<CorePaneId, u64>,
    /// Last pixel ratio used for layout hit tests.
    dpr: f32,
    /// The annotation overlay layers, one per pane, rebuilt on a revision or
    /// pane-set change.
    annotations_layers: Vec<LayerPluginId>,
    /// `(annotations revision, data revision, pane set)` of the installed layers.
    annotations_revision: Option<(u64, u64, Vec<PaneId>)>,
}

impl ChartView {
    /// Candles with a volume histogram in the same pane.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the chart rejects the initial series.
    pub fn new() -> Result<Self, Error> {
        let mut chart = Chart::new(ChartOptions {
            theme: crate::theme::GRUVBOX_DARK.chart_theme(),
            appearance: Appearance {
                padding: Padding::all(Css(crate::theme::VIEW_PADDING)),
                ..Appearance::default()
            },
            ..ChartOptions::default()
        });
        let candle = chart.add_candlestick()?;
        // Auto X keeps the same 3% air as the Plot; `fit` and a double-click
        // both use this single engine-side margin.
        chart.set_fit_margin(0.03);
        let mut view = Self {
            chart,
            candle,
            volume: None,
            volume_pane: None,
            volume_config: None,
            has_volume: false,
            close_columns: None,
            close_series: None,
            ohlc_columns: None,
            ohlc_bar_series: None,
            data_revision: None,
            presentation_revision: None,
            applied_revision: None,
            synced_view: None,
            synced_panes: BTreeMap::new(),
            applied_pane_revisions: BTreeMap::new(),
            dpr: 1.0,
            annotations_layers: Vec::new(),
            annotations_revision: None,
        };
        view.set_cursor_settings(CursorSettings::default());
        Ok(view)
    }

    /// Applies cursor settings; the highlight is Plot-only and ignored here.
    pub fn set_cursor_settings(&mut self, settings: CursorSettings) {
        let (vertical, horizontal) = match settings.lines {
            CursorLines::Off => (false, false),
            CursorLines::Cross => (true, true),
            CursorLines::Horizontal => (false, true),
            CursorLines::Vertical => (true, false),
        };
        let active = settings.lines != CursorLines::Off || settings.labels;
        let mode = if !active {
            CrosshairMode::Hidden
        } else if settings.magnet {
            CrosshairMode::Magnet
        } else {
            CrosshairMode::Normal
        };
        if self.chart.crosshair_mode() != mode {
            self.chart.set_crosshair_mode(mode);
        }
        let style = CrosshairStyle {
            vertical,
            horizontal,
            labels: settings.labels,
            dot: self.chart.crosshair_style().dot,
        };
        if self.chart.crosshair_style() != style {
            self.chart.set_crosshair_style(style);
        }
        self.chart
            .set_cursor_crosshair(settings.icon == CursorIconMode::Cross);
        self.chart.set_cursor_radius(settings.magnet_radius);
    }

    /// The volume series, or `None` when hidden or the data has no volume.
    #[must_use]
    pub fn volume(&self) -> Option<SeriesId> {
        self.volume
    }

    /// Sets the size in CSS pixels from the physical size and pixel ratio.
    pub fn resize(&mut self, width_px: u32, height_px: u32, dpr: f32) {
        let dpr = dpr.max(f32::EPSILON);
        self.dpr = dpr;
        self.chart.resize(
            SizeCss {
                w: width_px as f32 / dpr,
                h: height_px as f32 / dpr,
            },
            dpr,
        );
    }

    /// Builds the frame for the current state.
    pub fn build_frame(&mut self, now_ms: f64, text: &dyn TextMeasurer) {
        self.chart.build_frame(now_ms, text);
    }

    /// The last built frame.
    #[must_use]
    pub fn frame(&self) -> &Frame {
        self.chart.frame()
    }

    /// Read-only data for renderers.
    #[must_use]
    pub fn data_view(&self) -> ChartDataView<'_> {
        self.chart.data_view()
    }

    /// Whether the right price scale follows its automatic range.
    #[must_use]
    pub fn right_axis_auto(&mut self) -> bool {
        let pane = self.chart.main_pane();
        self.chart
            .price_scale(pane, ScaleSide::Right)
            .is_none_or(|scale| scale.auto_scale())
    }

    /// CSS height of the stacked pane area from the last built layout.
    ///
    /// Includes the separators between panes; `None` before the first frame
    /// or when the layout has no area yet.
    #[must_use]
    pub fn pane_area_height_css(&self) -> Option<f32> {
        let first = self.chart.panes().next()?;
        let last = self.chart.panes().last()?;
        let top = self.chart.pane_layout(first)?.plot.y;
        let bottom = self.chart.pane_layout(last)?.plot.bottom();
        let height = bottom - top;
        (height > 0.0).then_some(height / self.dpr)
    }

    /// CSS height of the primary pane's plot area from the last built layout.
    ///
    /// `None` before the first frame or when the layout has no area yet.
    #[must_use]
    pub fn primary_pane_height_css(&self) -> Option<f32> {
        let height = self.chart.pane_layout(self.chart.main_pane())?.plot.h;
        (height > 0.0).then_some(height / self.dpr)
    }

    /// CSS rects of the existing panes from the last built layout.
    ///
    /// Primary pane first, then the volume pane; coordinates are relative to
    /// the view surface.
    #[must_use]
    pub fn pane_layouts_css(&self) -> Vec<(CorePaneId, LayoutRect)> {
        let mut panes = Vec::new();
        let main = self.chart.main_pane();
        if let Some(layout) = self.chart.pane_layout(main)
            && let Some(rect) = css_rect(layout.plot, self.dpr)
        {
            panes.push((PRIMARY_PANE, rect));
        }
        if let Some(volume) = self.volume_pane
            && let Some(layout) = self.chart.pane_layout(volume)
            && let Some(rect) = css_rect(layout.plot, self.dpr)
        {
            panes.push((VOLUME_PANE, rect));
        }
        panes
    }

    /// Logical pane under a CSS point, using the last built layout.
    #[must_use]
    pub fn pane_at(&self, pos: PointCss) -> Option<CorePaneId> {
        let y = pos.y * self.dpr;
        if let Some(pane) = self.volume_pane
            && let Some(layout) = self.chart.pane_layout(pane)
            && y >= layout.plot.y
            && y <= layout.plot.bottom()
        {
            return Some(VOLUME_PANE);
        }
        let main = self.chart.main_pane();
        self.chart
            .pane_layout(main)
            .filter(|layout| y >= layout.plot.y && y <= layout.plot.bottom())
            .map(|_| PRIMARY_PANE)
    }

    /// Forward a host event to the chart.
    pub fn handle_input(&mut self, event: InputEvent) -> InputResult {
        self.chart.handle_input(event)
    }

    /// Whether the chart has pending redraw work.
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        self.chart.needs_redraw() != Invalidation::None
    }
}

fn css_rect(plot: RectPx, dpr: f32) -> Option<LayoutRect> {
    (plot.w > 0.0 && plot.h > 0.0).then_some(LayoutRect {
        x: plot.x / dpr,
        y: plot.y / dpr,
        width: plot.w / dpr,
        height: plot.h / dpr,
    })
}
