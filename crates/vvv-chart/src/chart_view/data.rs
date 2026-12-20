// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Dataset installation: core OHLC columns and presentation revisions.

use ferrochart_core::Error;
use ferrochart_core::appearance::{Appearance, GridLines};
use ferrochart_core::chart::{SeriesData, SeriesOptions};
use ferrochart_core::data::{SeriesId, ValueColumns};
use ferrochart_core::frame::SeriesKind;
use ferrochart_core::geom::{Css, Rgba};
use ferrochart_core::pane::{PaneAppearance, PaneOptions};
use ferrochart_core::price_scale::{PriceScaleMode, ScaleSide};
use vvv_core::{
    AxisStyle, ChartStyle, DEFAULT_OVERLAY_HEIGHT, DEFAULT_PANE_HEIGHT, Dataset, MarkKind,
    PaneId as CorePaneId, PaneStyle, Presentation, VOLUME_PANE, VolumeMode,
};

use super::ChartView;
use super::annotations::line_dash;

impl ChartView {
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
        self.set_data_styled_with_panes(dataset, data_revision, presentation_revision, style, &[])
    }

    /// Installs the OHLC columns, presentation and auxiliary pane styles when
    /// either revision changes.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the chart rejects the data, the options
    /// or the pane style.
    pub fn set_data_styled_with_panes(
        &mut self,
        dataset: &Dataset,
        data_revision: u64,
        presentation_revision: u64,
        style: ChartStyle,
        pane_styles: &[(CorePaneId, PaneStyle)],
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
            self.has_volume = bars.volume.is_some();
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
            self.applied_pane_revisions.clear();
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
                // visibility and the series volume mode, not the mark, so it
                // stays under a close projection or OHLC-bars mark.
                let pane_height = pane_style_for(pane_styles, VOLUME_PANE)
                    .map_or(DEFAULT_PANE_HEIGHT, |style| style.height);
                self.sync_volume(
                    presentation,
                    presentation.volume,
                    style.overlay_height,
                    pane_height,
                )?;
                self.apply_auxiliary_pane_style(pane_styles)?;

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
        } else if data_changed
            && let Some(presentation) = dataset
                .series
                .iter()
                .find(|named| named.series.bars().is_some())
                .map(|named| &named.presentation)
        {
            let pane_height = pane_style_for(pane_styles, VOLUME_PANE)
                .map_or(DEFAULT_PANE_HEIGHT, |style| style.height);
            self.sync_volume(
                presentation,
                presentation.volume,
                style.overlay_height,
                pane_height,
            )?;
            self.apply_auxiliary_pane_style(pane_styles)?;
        }

        Ok(true)
    }

    /// Applies the secondary pane's right-axis chrome from core state.
    fn apply_auxiliary_pane_style(
        &mut self,
        pane_styles: &[(CorePaneId, PaneStyle)],
    ) -> Result<(), Error> {
        let Some(pane) = self.volume_pane else {
            return Ok(());
        };
        let style = pane_style_for(pane_styles, VOLUME_PANE).unwrap_or_default();
        self.chart
            .set_pane_appearance(pane, pane_appearance(style.right))
    }

    /// Places the volume series for the chart style: overlay in the main pane,
    /// its own pane, or hidden. Re-creates the series when its pane changes
    /// (the vendor cannot move a series between panes).
    fn sync_volume(
        &mut self,
        presentation: &Presentation,
        mode: VolumeMode,
        overlay_height: f32,
        pane_height: f32,
    ) -> Result<(), Error> {
        let overlay_height = sanitize_overlay_height(overlay_height, DEFAULT_OVERLAY_HEIGHT);
        let pane_height = sanitize_height(pane_height, DEFAULT_PANE_HEIGHT);
        let main = self.chart.main_pane();
        // `Off` hides an overlay volume in place; a volume pane is dropped.
        let in_main = self.volume.and_then(|id| self.chart.series_pane(id)) == Some(main);
        let want_pane = mode == VolumeMode::Pane && self.has_volume;
        let want_series = self.has_volume && (mode != VolumeMode::Off || in_main);
        let mut pane_created = false;
        if want_pane && self.volume_pane.is_none() {
            let pane = self.chart.add_pane(PaneOptions {
                stretch_factor: pane_height,
            });
            self.volume_pane = Some(pane);
            pane_created = true;
        }
        let target = if !want_series {
            None
        } else if want_pane {
            self.volume_pane
        } else {
            Some(main)
        };
        if let Some(id) = self.volume {
            let current = self.chart.series_pane(id);
            if !want_series || current != target {
                let _ = self.chart.remove_series(id);
                self.volume = None;
            }
        }
        if !want_pane && let Some(pane) = self.volume_pane.take() {
            let _ = self.chart.remove_pane(pane);
            self.synced_panes.remove(&VOLUME_PANE);
            self.applied_pane_revisions.remove(&VOLUME_PANE);
        }
        if want_series
            && self.volume.is_none()
            && let Some(pane) = target
        {
            let options = volume_options(self.candle, presentation, mode);
            let id = self.chart.add_series(pane, SeriesKind::Volume, options)?;
            self.volume = Some(id);
        } else if let Some(id) = self.volume {
            let options = volume_options(self.candle, presentation, mode);
            self.chart.set_series_options(id, options)?;
        }
        let config = (mode, overlay_height, pane_height);
        if self.volume_config != Some(config) || pane_created {
            if want_pane {
                if let Some(pane) = self.volume_pane {
                    self.chart.set_pane_stretch(main, 1.0 - pane_height)?;
                    self.chart.set_pane_stretch(pane, pane_height)?;
                }
            } else if mode == VolumeMode::Overlay
                && let Some(scale) = self.chart.volume_scale(main)
            {
                scale.set_margins(1.0 - overlay_height, 0.0)?;
            }
        }
        self.volume_config = Some(config);
        Ok(())
    }
}

fn sanitize_overlay_height(value: f32, default: f32) -> f32 {
    if value.is_finite() && value > 0.0 && value <= 1.0 {
        value
    } else {
        default
    }
}

fn sanitize_height(value: f32, default: f32) -> f32 {
    if value.is_finite() && value > 0.0 && value < 1.0 {
        value
    } else {
        default
    }
}

fn pane_style_for(pane_styles: &[(CorePaneId, PaneStyle)], pane: CorePaneId) -> Option<PaneStyle> {
    pane_styles
        .iter()
        .find(|(id, _)| *id == pane)
        .map(|(_, style)| *style)
}

fn pane_appearance(right: AxisStyle) -> PaneAppearance {
    PaneAppearance {
        price_axis: right.visible,
        price_axis_line: right.line_visible,
        grid_horizontal: right.grid,
        grid_vertical: None,
    }
}

/// Volume options follow the candle colors but stay translucent, as the theme's
/// own volume colors do.
fn volume_options(
    source: SeriesId,
    presentation: &Presentation,
    mode: VolumeMode,
) -> SeriesOptions {
    let translucent = |c: vvv_core::Color| Rgba::hex(c.to_rgb24()).with_alpha(110);
    let mut options = SeriesOptions::volume_of(source);
    options.color = presentation.color.map(translucent);
    options.down_color = presentation.down_color.map(translucent);
    options.visible = presentation.visible && mode != VolumeMode::Off;
    options
}
