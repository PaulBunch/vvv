// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party `Chart` view: OHLC candles and volume over the shared dataset.
//!
//! [`ChartView::set_data_styled`] converts the core columns only on a new
//! dataset revision and applies presentation on its own revision, so a
//! presentation-only change never rebuilds the OHLC columns. Annotations are a
//! first-party [`LayerPlugin`] drawn in logical coordinates, so pan, zoom and
//! prepends need no layer rebuild.

use ferrochart_core::appearance::{Appearance, GridLines};
use ferrochart_core::chart::{ChartDataView, ChartOptions, SeriesData, SeriesOptions};
use ferrochart_core::data::{LayerPluginId, SeriesId, ValueColumns};
use ferrochart_core::drawing::{FrameBuilder, Label};
use ferrochart_core::frame::{Frame, Invalidation, LineDash, SeriesKind, StrokeStyle, TextAlign};
use ferrochart_core::geom::{Css, PointPx, RectPx, Rgba, SizeCss};
use ferrochart_core::interaction::{InputEvent, InputResult};
use ferrochart_core::plugin::{LayerCtx, LayerPlugin, LayerPosition};
use ferrochart_core::price_scale::{PriceScaleMode, ScaleSide};
use ferrochart_core::text::TextMeasurer;
use ferrochart_core::{Chart, Error};
use vvv_core::{
    Anchor, Annotation, AxisView, ChartStyle, Dataset, LineStyle, MarkKind, ViewMode, ViewState,
};

/// A `Chart` reused across frames with the OHLC columns installed once.
pub struct ChartView {
    chart: Chart,
    candle: SeriesId,
    volume: SeriesId,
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
    /// The annotation overlay, rebuilt only on a new revision pair.
    annotations_layer: Option<LayerPluginId>,
    /// `(annotations revision, data revision)` of the installed layer.
    annotations_revision: Option<(u64, u64)>,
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
            ..ChartOptions::default()
        });
        let candle = chart.add_candlestick()?;
        let volume = chart.add_volume(candle)?;
        // Auto X keeps the same 3% air as the Plot; `fit` and a double-click
        // both use this single engine-side margin.
        chart.set_fit_margin(0.03);
        Ok(Self {
            chart,
            candle,
            volume,
            close_columns: None,
            close_series: None,
            ohlc_columns: None,
            ohlc_bar_series: None,
            data_revision: None,
            presentation_revision: None,
            applied_revision: None,
            synced_view: None,
            annotations_layer: None,
            annotations_revision: None,
        })
    }

    /// The volume series attached to the candles.
    #[must_use]
    pub fn volume(&self) -> SeriesId {
        self.volume
    }

    /// Installs the first OHLC series; `false` when only the view is unchanged.
    ///
    /// Thin wrapper over [`set_data_styled`](Self::set_data_styled) for callers
    /// without presentation state: it uses presentation revision `0` and the
    /// default [`ChartStyle`].
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the chart rejects the data.
    pub fn set_data(&mut self, dataset: &Dataset, revision: u64) -> Result<bool, Error> {
        self.set_data_styled(dataset, revision, 0, ChartStyle::default())
    }

    /// Installs the OHLC columns and presentation when either revision changes.
    ///
    /// A new `data_revision` replaces the columns; a presentation-only change
    /// updates series options and chart appearance without touching the data.
    /// Returns whether anything was applied.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the chart rejects the data or the
    /// options.
    pub fn set_data_styled(
        &mut self,
        dataset: &Dataset,
        data_revision: u64,
        presentation_revision: u64,
        style: ChartStyle,
    ) -> Result<bool, Error> {
        let data_changed = self.data_revision != Some(data_revision);
        let presentation_changed = self.presentation_revision != Some(presentation_revision);
        if !data_changed && !presentation_changed {
            return Ok(false);
        }

        if data_changed {
            let Some(bars) = dataset.series.iter().find_map(|named| named.series.bars()) else {
                return Ok(false);
            };
            let time: Vec<i64> = bars
                .time
                .iter()
                .map(|s| (s * 1000.0).round() as i64)
                .collect();
            let columns = ferrochart_core::data::OhlcColumns {
                time: time.clone(),
                open: bars.open.clone(),
                high: bars.high.clone(),
                low: bars.low.clone(),
                close: bars.close.clone(),
                volume: bars.volume.clone(),
            };
            self.chart
                .set_data(self.candle, SeriesData::Ohlc(columns.clone()))?;
            self.ohlc_columns = Some(columns.clone());
            if let Some(id) = self.ohlc_bar_series {
                self.chart.set_data(id, SeriesData::Ohlc(columns))?;
            }
            // The same points feed the close-projection series of the other
            // marks; it is installed once and only refilled on a data change.
            let close = ValueColumns {
                time,
                value: bars.close.clone(),
                color: None,
            };
            self.close_columns = Some(close.clone());
            if let Some((_, id)) = self.close_series {
                self.chart.set_data(id, SeriesData::Value(close))?;
            }
            self.data_revision = Some(data_revision);
            self.applied_revision = None;
            self.synced_view = None;
        }

        if presentation_changed {
            let theme = *self.chart.theme();
            if let Some(presentation) = dataset
                .series
                .iter()
                .find(|named| named.series.bars().is_some())
                .map(|named| &named.presentation)
            {
                let candles = presentation.mark == MarkKind::Candles;
                // `fill-alpha` fades the candle bodies and wicks; volume keeps
                // its theme alpha. Without an explicit color the theme color
                // is faded too, so `fill-alpha` works on the default look.
                let fill_alpha = presentation.fill_alpha.unwrap_or(1.0);
                let alpha_byte = (fill_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                let tinted = |color: Option<vvv_core::Color>, fallback: Rgba| {
                    color.map_or_else(
                        || (fill_alpha < 1.0).then(|| fallback.with_alpha(alpha_byte)),
                        |c| Some(Rgba::hex(c.to_rgb24()).with_alpha(alpha_byte)),
                    )
                };
                let color = presentation.color.map(|c| Rgba::hex(c.to_rgb24()));
                let down_color = presentation.down_color.map(|c| Rgba::hex(c.to_rgb24()));

                let mut candle = *self
                    .chart
                    .series_options(self.candle)
                    .ok_or(Error::UnknownId)?;
                candle.color = tinted(presentation.color, theme.up);
                candle.down_color = tinted(presentation.down_color, theme.down);
                candle.visible = presentation.visible && candles;
                self.chart.set_series_options(self.candle, candle)?;

                // The volume follows the candle colors but stays translucent,
                // as the theme's own volume colors do. It follows the series
                // visibility and the chart-level volume switch, not the mark,
                // so it stays under a close projection or OHLC-bars mark.
                let translucent = |c: vvv_core::Color| Rgba::hex(c.to_rgb24()).with_alpha(110);
                let mut volume = *self
                    .chart
                    .series_options(self.volume)
                    .ok_or(Error::UnknownId)?;
                volume.color = presentation.color.map(translucent);
                volume.down_color = presentation.down_color.map(translucent);
                volume.visible = presentation.visible && style.volume;
                self.chart.set_series_options(self.volume, volume)?;

                // `mark=ohlc-bars` uses its own native `OhlcBar` series,
                // created lazily and dropped when another mark takes over.
                if presentation.mark == MarkKind::OhlcBars {
                    let options = SeriesOptions {
                        color: tinted(presentation.color, theme.up),
                        down_color: tinted(presentation.down_color, theme.down),
                        line_width: Css(presentation.line_width),
                        visible: presentation.visible,
                        ..SeriesOptions::default()
                    };
                    if let Some(id) = self.ohlc_bar_series {
                        let mut current = *self.chart.series_options(id).ok_or(Error::UnknownId)?;
                        current.color = options.color;
                        current.down_color = options.down_color;
                        current.line_width = options.line_width;
                        current.visible = options.visible;
                        self.chart.set_series_options(id, current)?;
                    } else {
                        let id = self.chart.add_series(
                            self.chart.main_pane(),
                            SeriesKind::OhlcBar,
                            options,
                        )?;
                        if let Some(columns) = &self.ohlc_columns {
                            self.chart.set_data(id, SeriesData::Ohlc(columns.clone()))?;
                        }
                        self.ohlc_bar_series = Some(id);
                    }
                } else if let Some(id) = self.ohlc_bar_series.take() {
                    self.chart.remove_series(id)?;
                }

                // Native close-projection types: a `Baseline` fills to the
                // base instead of a gradient to the pane edge, `Histogram`
                // bars grow from the base, and `Points` draws the close dots.
                let desired = match presentation.mark {
                    MarkKind::Candles | MarkKind::OhlcBars => None,
                    MarkKind::Line => Some(SeriesKind::Line),
                    MarkKind::Area => Some(SeriesKind::Baseline),
                    MarkKind::Scatter => Some(SeriesKind::Points),
                    MarkKind::Bars => Some(SeriesKind::Histogram),
                };
                let close_alpha = presentation.fill_alpha.unwrap_or(match presentation.mark {
                    // Match the plot's 0.25 area fill instead of the old 0.30.
                    MarkKind::Area => 0.25,
                    _ => 1.0,
                });
                let close_alpha = (close_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                let close_options = |kind: SeriesKind| -> SeriesOptions {
                    let mut options = SeriesOptions {
                        color,
                        down_color,
                        // A `Points` series draws dots whose diameter is its
                        // `line_width`; scatter sizing comes from `marker-size`.
                        line_width: Css(if kind == SeriesKind::Points {
                            presentation.marker_size.unwrap_or(3.0)
                        } else {
                            presentation.line_width
                        }),
                        line_style: line_dash(presentation.line_style),
                        base_value: presentation.base,
                        step: presentation.step,
                        visible: presentation.visible,
                        ..SeriesOptions::default()
                    };
                    match kind {
                        SeriesKind::Baseline => {
                            // Split the fill at the base: the line above the
                            // base uses the up color, below it the down color,
                            // so the two sides read as up/down like candles.
                            let up = color.unwrap_or(theme.up);
                            let down = down_color.unwrap_or(theme.down);
                            options.down_color = Some(down);
                            options.top_fill = Some(up.with_alpha(close_alpha));
                            options.bottom_fill = Some(down.with_alpha(close_alpha));
                        }
                        SeriesKind::Histogram | SeriesKind::Points => {
                            let fallback = if kind == SeriesKind::Histogram {
                                theme.up
                            } else {
                                theme.line
                            };
                            options.color = Some(color.unwrap_or(fallback).with_alpha(close_alpha));
                        }
                        _ => {}
                    }
                    options
                };

                let current = self.close_series.map(|(kind, _)| kind);
                if desired != current {
                    if let Some((_, id)) = self.close_series.take() {
                        self.chart.remove_series(id)?;
                    }
                    if let Some(kind) = desired {
                        let options = close_options(kind);
                        let id = self
                            .chart
                            .add_series(self.chart.main_pane(), kind, options)?;
                        if let Some(close) = &self.close_columns {
                            self.chart.set_data(id, SeriesData::Value(close.clone()))?;
                        }
                        self.close_series = Some((kind, id));
                    }
                } else if let Some((kind, id)) = self.close_series {
                    self.chart.set_series_options(id, close_options(kind))?;
                }

                // A log presentation switches the right price scale for the
                // whole pane; the mode is refreshed on every revision so a
                // change back to linear also takes effect.
                let mode = if presentation.log {
                    PriceScaleMode::Logarithmic
                } else {
                    PriceScaleMode::Normal
                };
                let pane = self.chart.main_pane();
                if let Some(scale) = self.chart.price_scale(pane, ScaleSide::Right) {
                    scale.set_mode(mode)?;
                }
            }

            let padding = self.chart.appearance().padding;
            self.chart.set_appearance(Appearance {
                price_axis: style.right.visible.unwrap_or(true),
                // Axis lines match the plot: hidden unless explicitly enabled.
                price_axis_line: style.right.line_visible.unwrap_or(false),
                time_axis: style.x.visible.unwrap_or(true),
                time_axis_line: style.x.line_visible.unwrap_or(false),
                grid: GridLines {
                    horizontal: style.right.grid.unwrap_or(true),
                    vertical: style.x.grid.unwrap_or(true),
                },
                padding,
            });
            self.presentation_revision = Some(presentation_revision);
        }

        Ok(true)
    }

    /// Sets the size in CSS pixels from the physical size and pixel ratio.
    pub fn resize(&mut self, width_px: u32, height_px: u32, dpr: f32) {
        let dpr = dpr.max(f32::EPSILON);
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

    /// Installs the core annotations as a logical-coordinate overlay.
    ///
    /// Rebuilds the layer when the annotation or data revision changes; the
    /// plugin recomputes its coordinates every frame, so pan, zoom and
    /// prepends need no new layer. Returns whether the layer was rebuilt.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the chart rejects the layer change.
    pub fn apply_annotations(
        &mut self,
        annotations: &[Annotation],
        revision: u64,
        data_revision: u64,
    ) -> Result<bool, Error> {
        if self.annotations_revision == Some((revision, data_revision)) {
            return Ok(false);
        }
        if let Some(id) = self.annotations_layer.take() {
            self.chart.remove_layer(id)?;
        }
        if !annotations.is_empty() {
            let pane = self.chart.main_pane();
            let id = self.chart.add_layer(
                Some(pane),
                Box::new(AnnotationOverlay {
                    items: annotations.to_vec(),
                }),
            )?;
            self.annotations_layer = Some(id);
        }
        self.annotations_revision = Some((revision, data_revision));
        Ok(true)
    }

    /// Whether the right price scale follows its automatic range.
    #[must_use]
    pub fn right_axis_auto(&mut self) -> bool {
        let pane = self.chart.main_pane();
        self.chart
            .price_scale(pane, ScaleSide::Right)
            .is_none_or(|scale| scale.auto_scale())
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

/// Overlay drawing the core annotations in logical coordinates.
struct AnnotationOverlay {
    items: Vec<Annotation>,
}

/// Vendor dash pattern for a core line style.
fn line_dash(style: LineStyle) -> LineDash {
    match style {
        LineStyle::Solid => LineDash::Solid,
        LineStyle::Dashed => LineDash::Dashed,
        LineStyle::Dotted => LineDash::Dotted,
    }
}

impl LayerPlugin for AnnotationOverlay {
    fn position(&self) -> LayerPosition {
        LayerPosition::AboveSeries
    }

    fn build(&self, ctx: &LayerCtx<'_>, out: &mut FrameBuilder<'_>) {
        let Some(coords) = ctx.coords() else {
            return;
        };
        let plot = coords.plot();
        let font = ctx.font(Css(12.0));
        // The plot's label plates use half its 6 px axis padding.
        let pad = ctx.px(Css(3.0)).0;
        let stroke = StrokeStyle {
            width: ctx.px(Css(1.0)),
            color: crate::theme::GRUVBOX_DARK.annotation,
            dash: LineDash::Solid,
        };
        let label_color = crate::theme::GRUVBOX_DARK.canvas;

        for item in &self.items {
            match item {
                Annotation::VerticalLine { x, label } => {
                    let Some(xp) = anchor_ms(x).and_then(|ms| coords.x_of(ms)) else {
                        continue;
                    };
                    if xp < plot.x || xp > plot.right() {
                        continue;
                    }
                    out.line(
                        PointPx { x: xp, y: plot.y },
                        PointPx {
                            x: xp,
                            y: plot.bottom(),
                        },
                        stroke,
                    );
                    if let Some(label) = label {
                        let line_h = ctx.line_height(font);
                        let h = line_h + 2.0 * pad;
                        let w = ctx.text_width(label, font) + 2.0 * pad;
                        let cx = inside_x(plot, w * 0.5, xp);
                        // The plate touches the bottom edge of the plot.
                        let cy = inside_y(plot, h * 0.5, plot.bottom() - h * 0.5);
                        out.rect(
                            RectPx {
                                x: cx - w * 0.5,
                                y: cy - h * 0.5,
                                w,
                                h,
                            },
                            stroke.color,
                        );
                        out.text(
                            PointPx { x: cx, y: cy },
                            label,
                            Label {
                                font,
                                color: label_color,
                                align: TextAlign::Center,
                                bg: None,
                            },
                        );
                    }
                }
                Annotation::HorizontalLine { y, label, .. } => {
                    let Some(yp) = coords.y_of(*y) else {
                        continue;
                    };
                    if yp < plot.y || yp > plot.bottom() {
                        continue;
                    }
                    out.line(
                        PointPx { x: plot.x, y: yp },
                        PointPx {
                            x: plot.right(),
                            y: yp,
                        },
                        stroke,
                    );
                    if let Some(label) = label {
                        let line_h = ctx.line_height(font);
                        let h = line_h + 2.0 * pad;
                        let w = ctx.text_width(label, font) + 2.0 * pad;
                        let cy = inside_y(plot, h * 0.5, yp);
                        // The plate touches the right edge of the plot.
                        let plate_x = (plot.right() - w).max(plot.x);
                        out.rect(
                            RectPx {
                                x: plate_x,
                                y: cy - h * 0.5,
                                w,
                                h,
                            },
                            stroke.color,
                        );
                        out.text(
                            PointPx {
                                x: plate_x + w - pad,
                                y: cy,
                            },
                            label,
                            Label {
                                font,
                                color: label_color,
                                align: TextAlign::Right,
                                bg: None,
                            },
                        );
                    }
                }
                Annotation::Zone { x1, x2, label } => {
                    let (Some(a), Some(b)) = (
                        anchor_ms(x1).and_then(|ms| coords.x_of(ms)),
                        anchor_ms(x2).and_then(|ms| coords.x_of(ms)),
                    ) else {
                        continue;
                    };
                    let (lo, hi) = (a.min(b), a.max(b));
                    if hi < plot.x || lo > plot.right() {
                        continue;
                    }
                    let left = lo.max(plot.x);
                    let right = hi.min(plot.right());
                    out.rect(
                        RectPx {
                            x: left,
                            y: plot.y,
                            w: (right - left).max(0.0),
                            h: plot.h,
                        },
                        stroke.color.with_alpha(0x1F),
                    );
                    if let Some(label) = label {
                        let line_h = ctx.line_height(font);
                        let text_w = ctx.text_width(label, font);
                        let zone_w = right - left;
                        // A zone too narrow for the padded label centres it over
                        // the band; otherwise it sits at the left with a pad.
                        let (x, align) = if text_w + 2.0 * pad > zone_w {
                            (
                                inside_x(plot, text_w * 0.5, (left + right) * 0.5),
                                TextAlign::Center,
                            )
                        } else {
                            let x = (left + pad)
                                .min(plot.right() - text_w - pad)
                                .max(plot.x + pad);
                            (x, TextAlign::Left)
                        };
                        let y = inside_y(plot, line_h * 0.5, plot.y + pad + line_h * 0.5);
                        out.text(
                            PointPx { x, y },
                            label,
                            Label {
                                font,
                                color: stroke.color,
                                align,
                                bg: None,
                            },
                        );
                    }
                }
            }
        }
    }
}

/// Milliseconds for a logical X anchor; `None` for categories (the chart has
/// no category slots).
fn anchor_ms(anchor: &Anchor) -> Option<i64> {
    match anchor {
        Anchor::Timestamp(seconds) => Some(*seconds * 1000),
        Anchor::Continuous(x) => Some((*x * 1000.0).round() as i64),
        Anchor::Category(_) => None,
    }
}

/// Keeps a centred label inside `plot`.
fn inside_x(plot: RectPx, half_w: f32, x: f32) -> f32 {
    let min = plot.x + half_w;
    let max = (plot.right() - half_w).max(min);
    x.clamp(min, max)
}

/// Keeps a centred label inside `plot`.
fn inside_y(plot: RectPx, half_h: f32, y: f32) -> f32 {
    let min = plot.y + half_h;
    let max = (plot.bottom() - half_h).max(min);
    y.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrochart_core::frame::{DrawCmd, LayerId, SeriesKind};
    use ferrochart_core::interaction::{Key, Modifiers};
    use ferrochart_core::testing::MonoMeasurer;
    use vvv_core::{AxisStyle, Color, NamedSeries, OhlcBars, Series, YAxis};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn bars() -> OhlcBars {
        OhlcBars {
            time: vec![0.0, 60.0, 120.0, 180.0, 240.0, 300.0],
            open: vec![100.0, 105.0, 108.0, 110.0, 115.0, 112.0],
            high: vec![110.0, 112.0, 115.0, 118.0, 120.0, 116.0],
            low: vec![95.0, 100.0, 104.0, 108.0, 110.0, 105.0],
            close: vec![105.0, 108.0, 110.0, 115.0, 112.0, 107.0],
            volume: Some(vec![1000.0, 1200.0, 900.0, 1500.0, 1100.0, 800.0]),
        }
    }

    fn dataset() -> Dataset {
        let mut named = NamedSeries::new("ohlc", Series::with_ohlc(bars()));
        // An OHLC dataset opens as candles, as the core open command sets it.
        named.presentation.mark = vvv_core::MarkKind::Candles;
        Dataset::new("test", vec![named])
    }

    fn view() -> Result<ChartView, Box<dyn std::error::Error>> {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        view.set_data(&dataset(), 1)?;
        Ok(view)
    }

    fn has_candle(view: &ChartView) -> bool {
        has_draw(view, SeriesKind::Candlestick)
    }

    fn has_draw(view: &ChartView, kind: SeriesKind) -> bool {
        view.frame().layers[1]
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Series(draw) if draw.kind == kind))
    }

    /// Data generation of the candle draw: it changes only when the OHLC
    /// columns are replaced.
    fn candle_generation(view: &ChartView) -> Option<u64> {
        view.frame().layers[1]
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Series(draw) if draw.kind == SeriesKind::Candlestick => {
                    Some(draw.generation)
                }
                _ => None,
            })
    }

    fn annotation_lines(view: &ChartView) -> usize {
        view.frame()
            .pools
            .lines
            .iter()
            .filter(|line| line.stroke.color == crate::theme::GRUVBOX_DARK.annotation)
            .count()
    }

    #[test]
    fn renders_candles_and_volume() -> TestResult {
        let mut view = view()?;
        view.build_frame(0.0, &MonoMeasurer);
        let mut candle = false;
        let mut volume = false;
        for cmd in &view.frame().layers[1].cmds {
            if let DrawCmd::Series(draw) = cmd {
                candle |= draw.kind == SeriesKind::Candlestick;
                volume |= draw.kind == SeriesKind::Volume;
            }
        }
        assert!(candle, "no candlestick draw");
        assert!(volume, "no volume draw");
        Ok(())
    }

    #[test]
    fn chart_volume_switch_hides_the_volume_overlay_for_candles_and_lines() -> TestResult {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        let mut data = dataset();
        let hidden = ChartStyle {
            volume: false,
            ..ChartStyle::default()
        };

        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        view.build_frame(0.0, &MonoMeasurer);
        assert!(
            has_draw(&view, SeriesKind::Volume),
            "volume is on by default"
        );

        view.set_data_styled(&data, 1, 2, hidden)?;
        view.build_frame(0.0, &MonoMeasurer);
        assert!(
            !has_draw(&view, SeriesKind::Volume),
            "volume stayed visible with candles"
        );
        assert!(
            view.chart
                .series_options(view.volume)
                .is_some_and(|opts| !opts.visible)
        );

        data.series[0].presentation.mark = vvv_core::MarkKind::Line;
        view.set_data_styled(&data, 1, 3, hidden)?;
        view.build_frame(0.0, &MonoMeasurer);
        assert!(
            !has_draw(&view, SeriesKind::Volume),
            "volume stayed visible with a line mark"
        );

        view.set_data_styled(&data, 1, 4, ChartStyle::default())?;
        view.build_frame(0.0, &MonoMeasurer);
        assert!(has_draw(&view, SeriesKind::Volume), "volume did not return");
        Ok(())
    }

    #[test]
    fn chart_area_defaults_to_quarter_alpha_up_and_down_fills() -> TestResult {
        let mut data = dataset();
        data.series[0].presentation.mark = vvv_core::MarkKind::Area;
        data.series[0].presentation.base = 100.0;

        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Baseline);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        let theme = crate::theme::GRUVBOX_DARK;
        assert_eq!(options.top_fill, Some(theme.up.with_alpha(64)));
        assert_eq!(options.bottom_fill, Some(theme.down.with_alpha(64)));
        assert_eq!(options.down_color, Some(theme.down));
        Ok(())
    }

    #[test]
    fn set_data_is_revisioned() -> TestResult {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        let data = dataset();
        assert!(view.set_data(&data, 1)?);
        assert!(!view.set_data(&data, 1)?);
        assert!(view.set_data(&data, 2)?);
        Ok(())
    }

    #[test]
    fn presentation_color_and_visibility_apply_without_reloading() -> TestResult {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        let mut data = dataset();
        assert!(view.set_data_styled(&data, 1, 1, ChartStyle::default())?);
        assert!(has_candle_after(&mut view));
        let generation = candle_generation(&view);

        // A presentation-only change recolors the candles without reloading
        // the OHLC columns (their data generation stays the same).
        data.series[0].presentation.color = Some(Color::hex(0x00FF66));
        assert!(view.set_data_styled(&data, 1, 2, ChartStyle::default())?);
        assert_eq!(
            view.chart
                .series_options(view.candle)
                .and_then(|opts| opts.color),
            Some(Rgba::hex(0x00FF66))
        );
        assert!(has_candle_after(&mut view));
        assert_eq!(
            candle_generation(&view),
            generation,
            "a presentation change reloaded the OHLC columns"
        );

        // Hiding removes the draws but not the data; showing restores them.
        data.series[0].presentation.visible = false;
        assert!(view.set_data_styled(&data, 1, 3, ChartStyle::default())?);
        view.build_frame(0.0, &MonoMeasurer);
        assert!(!has_candle(&view), "a hidden series is drawn");
        assert!(
            view.chart
                .series_options(view.volume)
                .is_some_and(|opts| !opts.visible)
        );

        data.series[0].presentation.visible = true;
        assert!(view.set_data_styled(&data, 1, 4, ChartStyle::default())?);
        assert!(has_candle_after(&mut view));
        Ok(())
    }

    fn has_candle_after(view: &mut ChartView) -> bool {
        view.build_frame(0.0, &MonoMeasurer);
        has_candle(view)
    }

    #[test]
    fn right_axis_manual_view_is_read_back_once() -> TestResult {
        let mut view = view()?;
        let state = ViewState {
            x: AxisView::auto(),
            left: AxisView::auto(),
            right: AxisView::manual(90.0, 130.0),
        };
        assert!(view.apply_view(state, 10)?);
        view.build_frame(0.0, &MonoMeasurer);
        let live = view.take_engine_view_state().ok_or("no read-back")?;
        assert_eq!(live.right.mode, ViewMode::Manual);
        assert!((live.right.min - 90.0).abs() < 1e-6);
        assert!((live.right.max - 130.0).abs() < 1e-6);
        assert_eq!(view.take_engine_view_state(), None);
        Ok(())
    }

    #[test]
    fn right_axis_auto_mode_is_read_back() -> TestResult {
        let mut view = view()?;
        let state = ViewState {
            x: AxisView::auto(),
            left: AxisView::auto(),
            right: AxisView::auto(),
        };
        assert!(view.apply_view(state, 10)?);
        view.build_frame(0.0, &MonoMeasurer);
        let live = view.take_engine_view_state().ok_or("no read-back")?;
        assert_eq!(live.right.mode, ViewMode::Auto);
        assert_eq!(view.take_engine_view_state(), None);
        Ok(())
    }

    #[test]
    fn manual_ranges_are_exact_without_extra_air() -> TestResult {
        let n = 60;
        let long = OhlcBars {
            time: (0..n).map(|i| i as f64 * 60.0).collect(),
            open: vec![100.0; n],
            high: vec![105.0; n],
            low: vec![95.0; n],
            close: vec![101.0; n],
            volume: None,
        };
        let mut named = NamedSeries::new("ohlc", Series::with_ohlc(long));
        named.presentation.mark = vvv_core::MarkKind::Candles;
        let data = Dataset::new("test", vec![named]);

        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        view.set_data(&data, 1)?;
        let state = ViewState {
            x: AxisView::manual(600.0, 1200.0),
            left: AxisView::auto(),
            right: AxisView::manual(90.0, 130.0),
        };
        assert!(view.apply_view(state, 10)?);
        view.build_frame(0.0, &MonoMeasurer);

        // X: the requested index span, no padding.
        let (from, to) = view.chart.time_scale().visible_range();
        assert!((from - 10.0).abs() < 1e-6, "x from {from}");
        assert!((to - 20.0).abs() < 1e-6, "x to {to}");

        // Right price: the exact range, zero margins.
        let pane = view.chart.main_pane();
        let (lo, hi) = view
            .chart
            .visible_price_range(pane)
            .ok_or("no price range")?;
        assert!((lo - 90.0).abs() < 1e-6, "price low {lo}");
        assert!((hi - 130.0).abs() < 1e-6, "price high {hi}");
        let scale = view
            .chart
            .price_scale(pane, ScaleSide::Right)
            .ok_or("no right scale")?;
        assert_eq!(scale.margins(), (0.0, 0.0));
        Ok(())
    }

    #[test]
    fn auto_right_range_restores_air_margins() -> TestResult {
        let mut view = view()?;
        let state = ViewState {
            x: AxisView::auto(),
            left: AxisView::auto(),
            right: AxisView::auto(),
        };
        assert!(view.apply_view(state, 10)?);
        view.build_frame(0.0, &MonoMeasurer);
        let pane = view.chart.main_pane();
        let scale = view
            .chart
            .price_scale(pane, ScaleSide::Right)
            .ok_or("no right scale")?;
        assert_eq!(scale.margins(), (0.1, 0.1));
        assert!(scale.auto_scale());
        Ok(())
    }

    #[test]
    fn auto_x_leaves_air_around_the_bars() -> TestResult {
        let mut view = view()?;
        let state = ViewState {
            x: AxisView::auto(),
            left: AxisView::auto(),
            right: AxisView::auto(),
        };
        assert!(view.apply_view(state, 10)?);
        view.build_frame(0.0, &MonoMeasurer);

        // Six bars occupy indices 0..=5; auto should pad half a slot plus 3%
        // on each side, so the first and last bar are not flush with the edge.
        let ts = view.chart.time_scale();
        let (from, to) = ts.visible_range();
        let spacing = ts.bar_spacing();
        assert!(from < -0.5, "first bar flush at {from}");
        assert!(to > 5.5, "last bar flush at {to}");
        assert!(to - from > 6.0, "no x air: span {}", to - from);
        assert!(
            spacing >= ts.effective_min_spacing(),
            "spacing {spacing} below min {}",
            ts.effective_min_spacing()
        );
        Ok(())
    }

    #[test]
    fn annotations_draw_lines_rects_and_labels() -> TestResult {
        let mut view = view()?;
        view.build_frame(0.0, &MonoMeasurer);
        let before = (
            view.frame().pools.lines.len(),
            view.frame().pools.rects.len(),
            view.frame().pools.text.len(),
        );

        let annotations = vec![
            Annotation::VerticalLine {
                x: Anchor::Continuous(120.0),
                label: Some("v".to_string()),
            },
            Annotation::HorizontalLine {
                y: 110.0,
                axis: YAxis::Right,
                label: Some("h".to_string()),
            },
            Annotation::Zone {
                x1: Anchor::Continuous(60.0),
                x2: Anchor::Continuous(240.0),
                label: Some("z".to_string()),
            },
        ];
        assert!(view.apply_annotations(&annotations, 1, 1)?);
        view.build_frame(0.0, &MonoMeasurer);
        let after = (
            view.frame().pools.lines.len(),
            view.frame().pools.rects.len(),
            view.frame().pools.text.len(),
        );
        assert!(after.0 > before.0, "no annotation lines");
        assert!(after.1 > before.1, "no zone or label plates");
        assert!(after.2 > before.2, "no annotation labels");
        Ok(())
    }

    #[test]
    fn annotations_follow_pan_and_zoom() -> TestResult {
        let mut view = view()?;
        let annotations = vec![Annotation::VerticalLine {
            x: Anchor::Continuous(120.0),
            label: None,
        }];
        assert!(view.apply_annotations(&annotations, 1, 1)?);

        let window = |min: f64, max: f64| ViewState {
            x: AxisView::manual(min, max),
            left: AxisView::auto(),
            right: AxisView::auto(),
        };

        assert!(view.apply_view(window(60.0, 240.0), 2)?);
        view.build_frame(0.0, &MonoMeasurer);
        assert!(annotation_lines(&view) > 0, "inside annotation missing");

        // Far left: index 2 is past the right edge, so the line is clipped.
        assert!(view.apply_view(window(0.0, 60.0), 3)?);
        view.build_frame(0.0, &MonoMeasurer);
        assert_eq!(annotation_lines(&view), 0, "outside annotation drawn");
        Ok(())
    }

    #[test]
    fn annotations_survive_a_prepend() -> TestResult {
        let mut view = view()?;
        let annotations = vec![Annotation::VerticalLine {
            x: Anchor::Timestamp(0),
            label: None,
        }];
        assert!(view.apply_annotations(&annotations, 1, 1)?);

        let older = OhlcBars {
            time: (-5..=5).map(|i| f64::from(i) * 60.0).collect(),
            open: vec![100.0; 11],
            high: vec![105.0; 11],
            low: vec![95.0; 11],
            close: vec![101.0; 11],
            volume: None,
        };
        let prepended = Dataset::new(
            "older",
            vec![NamedSeries::new("ohlc", Series::with_ohlc(older))],
        );
        assert!(view.set_data_styled(&prepended, 2, 1, ChartStyle::default())?);
        assert!(view.apply_annotations(&annotations, 1, 2)?);

        let state = ViewState {
            x: AxisView::manual(-200.0, 200.0),
            left: AxisView::auto(),
            right: AxisView::auto(),
        };
        assert!(view.apply_view(state, 4)?);
        view.build_frame(0.0, &MonoMeasurer);
        assert!(annotation_lines(&view) > 0, "annotation lost after prepend");
        Ok(())
    }

    #[test]
    fn apply_annotations_is_idempotent_per_revision_pair() -> TestResult {
        let mut view = view()?;
        let annotations = vec![Annotation::VerticalLine {
            x: Anchor::Continuous(120.0),
            label: None,
        }];
        assert!(view.apply_annotations(&annotations, 1, 1)?);
        assert!(!view.apply_annotations(&annotations, 1, 1)?);
        assert!(view.apply_annotations(&annotations, 1, 2)?);
        Ok(())
    }

    #[test]
    fn view_is_read_back_once() -> TestResult {
        let mut view = view()?;
        let state = ViewState {
            x: AxisView::manual(60.0, 240.0),
            left: AxisView::auto(),
            right: AxisView::auto(),
        };
        assert!(view.apply_view(state, 1)?);
        assert_eq!(view.take_engine_view_state(), None);

        view.build_frame(0.0, &MonoMeasurer);
        view.handle_input(InputEvent::Key {
            key: Key::ArrowLeft,
            pressed: true,
            mods: Modifiers::default(),
        });
        let live = view.take_engine_view_state().ok_or("no read-back")?;
        assert_eq!(live.x.mode, ViewMode::Manual);
        Ok(())
    }

    fn axis_lines(view: &ChartView) -> usize {
        let frame = view.frame();
        frame.layers[LayerId::Main as usize]
            .cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::Lines(span) => Some(span.range()),
                _ => None,
            })
            .flat_map(|range| frame.pools.lines.get(range).unwrap_or(&[]))
            .filter(|line| line.stroke.color == crate::theme::GRUVBOX_DARK.axis_line)
            .count()
    }

    #[test]
    fn chart_style_axis_line_flags_reach_the_appearance() -> TestResult {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        let data = dataset();
        view.set_data(&data, 1)?;
        view.build_frame(0.0, &MonoMeasurer);
        assert_eq!(axis_lines(&view), 0, "axis lines are hidden by default");
        assert!(!view.chart.appearance().price_axis_line);
        assert!(!view.chart.appearance().time_axis_line);
        assert!(view.chart.appearance().price_axis);
        assert!(view.chart.appearance().time_axis);

        let style = ChartStyle {
            x: AxisStyle {
                line_visible: Some(true),
                ..AxisStyle::default()
            },
            right: AxisStyle {
                line_visible: Some(true),
                ..AxisStyle::default()
            },
            ..ChartStyle::default()
        };
        view.set_data_styled(&data, 1, 2, style)?;
        assert!(view.chart.appearance().price_axis_line);
        assert!(view.chart.appearance().time_axis_line);
        view.build_frame(0.0, &MonoMeasurer);
        assert_eq!(axis_lines(&view), 2, "price and time lines");

        let style = ChartStyle {
            x: AxisStyle {
                line_visible: Some(true),
                ..AxisStyle::default()
            },
            right: AxisStyle {
                line_visible: Some(false),
                ..AxisStyle::default()
            },
            ..ChartStyle::default()
        };
        view.set_data_styled(&data, 1, 3, style)?;
        assert!(!view.chart.appearance().price_axis_line);
        assert!(view.chart.appearance().price_axis);
        view.build_frame(0.0, &MonoMeasurer);
        assert_eq!(axis_lines(&view), 1, "only the time line remains");

        let style = ChartStyle {
            x: AxisStyle {
                line_visible: Some(false),
                ..AxisStyle::default()
            },
            right: AxisStyle {
                line_visible: Some(false),
                ..AxisStyle::default()
            },
            ..ChartStyle::default()
        };
        view.set_data_styled(&data, 1, 4, style)?;
        assert!(!view.chart.appearance().time_axis_line);
        assert!(view.chart.appearance().time_axis);
        assert!(!view.chart.appearance().price_axis_line);
        view.build_frame(0.0, &MonoMeasurer);
        assert_eq!(axis_lines(&view), 0);
        Ok(())
    }

    #[test]
    fn presentation_colors_candle_and_volume() -> TestResult {
        let mut view = view()?;
        let mut data = dataset();
        let up = Color::hex(0x00FF66);
        let down = Color::hex(0xFB4934);
        data.series[0].presentation.color = Some(up);
        data.series[0].presentation.down_color = Some(down);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;

        let candle = view
            .chart
            .series_options(view.candle)
            .ok_or("no candle options")?;
        assert_eq!(candle.color, Some(Rgba::hex(up.to_rgb24())));
        assert_eq!(candle.down_color, Some(Rgba::hex(down.to_rgb24())));

        let volume = view
            .chart
            .series_options(view.volume)
            .ok_or("no volume options")?;
        assert_eq!(volume.color, Some(Rgba::hex(up.to_rgb24()).with_alpha(110)));
        assert_eq!(
            volume.down_color,
            Some(Rgba::hex(down.to_rgb24()).with_alpha(110))
        );

        view.build_frame(0.0, &MonoMeasurer);
        let draw = view.frame().layers[1]
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::Series(draw) if draw.kind == SeriesKind::Candlestick => Some(*draw),
                _ => None,
            })
            .ok_or("no candle draw")?;
        let style = view.frame().styles[draw.style.0 as usize];
        assert_eq!(style.up, Rgba::hex(up.to_rgb24()));
        assert_eq!(style.down, Rgba::hex(down.to_rgb24()));
        Ok(())
    }

    #[test]
    fn mark_switches_between_candles_and_a_close_projection() -> TestResult {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        let mut data = dataset();
        data.series[0].presentation.mark = vvv_core::MarkKind::Candles;
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        assert!(has_candle_after(&mut view));
        assert!(view.close_series.is_none());
        let generation = candle_generation(&view);

        data.series[0].presentation.mark = vvv_core::MarkKind::Line;
        view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
        view.build_frame(0.0, &MonoMeasurer);
        assert!(!has_candle(&view), "candles are hidden for a line mark");
        assert!(
            has_draw(&view, SeriesKind::Volume),
            "volume follows the series, not the mark"
        );
        assert!(has_draw(&view, SeriesKind::Line), "no close line draw");
        let (kind, _) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Line);
        assert!(view.close_columns.is_some(), "no close projection");

        data.series[0].presentation.mark = vvv_core::MarkKind::Candles;
        view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
        assert!(has_candle_after(&mut view));
        assert!(view.close_series.is_none());
        assert!(
            view.chart
                .series_options(view.volume)
                .is_some_and(|opts| opts.visible)
        );
        assert_eq!(
            candle_generation(&view),
            generation,
            "a mark switch reloaded the OHLC columns"
        );
        Ok(())
    }

    #[test]
    fn fill_alpha_fades_candles_and_base_reaches_the_close_projection() -> TestResult {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        let mut data = dataset();
        let up = Color::hex(0x00FF66);
        data.series[0].presentation.color = Some(up);
        data.series[0].presentation.fill_alpha = Some(0.4);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;

        let candle = view
            .chart
            .series_options(view.candle)
            .ok_or("no candle options")?;
        assert_eq!(candle.color, Some(Rgba::hex(up.to_rgb24()).with_alpha(102)));
        // Volume keeps its theme alpha regardless of `fill-alpha`.
        let volume = view
            .chart
            .series_options(view.volume)
            .ok_or("no volume options")?;
        assert_eq!(volume.color, Some(Rgba::hex(up.to_rgb24()).with_alpha(110)));

        // Area: a Baseline filled to the base with the fill alpha; above the
        // base uses the up color, below it the theme down color.
        let theme = crate::theme::GRUVBOX_DARK;
        data.series[0].presentation.mark = vvv_core::MarkKind::Area;
        data.series[0].presentation.base = 100.0;
        view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Baseline);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert!((options.base_value - 100.0).abs() < 1e-9);
        assert_eq!(
            options.top_fill,
            Some(Rgba::hex(up.to_rgb24()).with_alpha(102))
        );
        assert_eq!(options.bottom_fill, Some(theme.down.with_alpha(102)));
        assert_eq!(options.down_color, Some(theme.down));

        // Bars: a Histogram with the base and an alpha-tinted color.
        data.series[0].presentation.mark = vvv_core::MarkKind::Bars;
        view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Histogram);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert!((options.base_value - 100.0).abs() < 1e-9);
        assert_eq!(
            options.color,
            Some(Rgba::hex(up.to_rgb24()).with_alpha(102))
        );
        Ok(())
    }

    #[test]
    fn close_projection_options_reach_each_mark() -> TestResult {
        let mut data = dataset();
        data.series[0].presentation.line_width = 3.0;
        data.series[0].presentation.line_style = vvv_core::LineStyle::Dashed;
        data.series[0].presentation.step = true;
        data.series[0].presentation.base = 100.0;
        data.series[0].presentation.color = Some(Color::hex(0x00FF66));

        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;

        // Line: every line option reaches the projection series.
        data.series[0].presentation.mark = vvv_core::MarkKind::Line;
        view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Line);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert_eq!(options.line_width, Css(3.0));
        assert_eq!(options.line_style, LineDash::Dashed);
        assert!(options.step);
        assert!((options.base_value - 100.0).abs() < 1e-9);

        // Area: a Baseline keeps the same line options and base.
        data.series[0].presentation.mark = vvv_core::MarkKind::Area;
        view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Baseline);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert_eq!(options.line_width, Css(3.0));
        assert_eq!(options.line_style, LineDash::Dashed);
        assert!(options.step);
        assert!((options.base_value - 100.0).abs() < 1e-9);

        // Bars: a Histogram keeps the base and the line options it uses.
        data.series[0].presentation.mark = vvv_core::MarkKind::Bars;
        view.set_data_styled(&data, 1, 4, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Histogram);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert_eq!(options.line_width, Css(3.0));
        assert_eq!(options.line_style, LineDash::Dashed);
        assert!(options.step);
        assert!((options.base_value - 100.0).abs() < 1e-9);

        // Scatter: `line_width` is the dot diameter of a Points series.
        data.series[0].presentation.mark = vvv_core::MarkKind::Scatter;
        view.set_data_styled(&data, 1, 5, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Points);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert_eq!(options.line_width, Css(3.0));
        assert!((options.base_value - 100.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn scatter_marker_size_sets_the_points_line_width() -> TestResult {
        let mut data = dataset();
        data.series[0].presentation.mark = vvv_core::MarkKind::Scatter;
        data.series[0].presentation.marker_size = Some(7.0);

        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let (kind, id) = view.close_series.ok_or("no close series")?;
        assert_eq!(kind, SeriesKind::Points);
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert_eq!(options.line_width, Css(7.0));

        // Without `marker-size` the Points diameter stays at the 3.0 default.
        data.series[0].presentation.marker_size = None;
        view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
        let options = view.chart.series_options(id).ok_or("no close options")?;
        assert_eq!(options.line_width, Css(3.0));
        Ok(())
    }

    #[test]
    fn presentation_log_switches_the_price_scale_mode() -> TestResult {
        let mut data = dataset();
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let pane = view.chart.main_pane();

        let mode = |view: &mut ChartView| {
            view.chart
                .price_scale(pane, ScaleSide::Right)
                .map(|scale| scale.mode())
        };
        assert_eq!(mode(&mut view), Some(PriceScaleMode::Normal));

        data.series[0].presentation.log = true;
        view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
        assert_eq!(mode(&mut view), Some(PriceScaleMode::Logarithmic));

        data.series[0].presentation.log = false;
        view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
        assert_eq!(mode(&mut view), Some(PriceScaleMode::Normal));
        Ok(())
    }

    #[test]
    fn ohlc_bars_mark_draws_a_native_ohlc_bar_series() -> TestResult {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        let mut data = dataset();
        data.series[0].presentation.mark = vvv_core::MarkKind::OhlcBars;
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        view.build_frame(0.0, &MonoMeasurer);
        assert!(has_draw(&view, SeriesKind::OhlcBar), "no OHLC-bar draw");
        assert!(!has_candle(&view), "candles stayed visible");
        assert!(
            has_draw(&view, SeriesKind::Volume),
            "volume is hidden under ohlc-bars"
        );
        assert!(view.ohlc_bar_series.is_some());

        // Switching back to candles removes the OHLC-bar series.
        data.series[0].presentation.mark = vvv_core::MarkKind::Candles;
        view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
        assert!(view.ohlc_bar_series.is_none());
        assert!(has_candle_after(&mut view));
        Ok(())
    }

    #[test]
    fn annotation_label_plates_touch_the_plot_edge() -> TestResult {
        let mut view = view()?;
        let annotations = vec![
            Annotation::VerticalLine {
                x: Anchor::Continuous(120.0),
                label: Some("v".to_string()),
            },
            Annotation::HorizontalLine {
                y: 110.0,
                axis: YAxis::Right,
                label: Some("h".to_string()),
            },
        ];
        assert!(view.apply_annotations(&annotations, 1, 1)?);
        view.build_frame(0.0, &MonoMeasurer);
        let plot = view.chart.layout().plot;
        let plates: Vec<_> = view
            .frame()
            .pools
            .rects
            .iter()
            .filter(|r| r.color == crate::theme::GRUVBOX_DARK.annotation)
            .map(|r| r.rect)
            .collect();
        assert_eq!(plates.len(), 2, "one plate per labelled line");
        let vertical = plates
            .iter()
            .find(|r| (r.y + r.h - plot.bottom()).abs() < 0.01)
            .ok_or("vertical plate not on the plot bottom")?;
        assert!(vertical.w > 0.0 && vertical.h > 0.0);
        let horizontal = plates
            .iter()
            .find(|r| (r.x + r.w - plot.right()).abs() < 0.01)
            .ok_or("horizontal plate not on the plot right")?;
        assert!(horizontal.w > 0.0 && horizontal.h > 0.0);
        Ok(())
    }
}
