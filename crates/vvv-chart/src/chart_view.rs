// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party `Chart` view: OHLC candles and volume over the shared dataset.
//!
//! [`ChartView::set_data`] converts the core columns only on a new dataset
//! revision; navigation moves the engine's time scale.

use ferrochart_core::chart::{ChartDataView, ChartOptions, SeriesData};
use ferrochart_core::data::SeriesId;
use ferrochart_core::frame::{Frame, Invalidation};
use ferrochart_core::geom::SizeCss;
use ferrochart_core::interaction::{InputEvent, InputResult};
use ferrochart_core::text::TextMeasurer;
use ferrochart_core::{Chart, Error};
use vvv_core::{AxisView, Dataset, ViewMode, ViewState};

/// A `Chart` reused across frames with the OHLC columns installed once.
pub struct ChartView {
    chart: Chart,
    candle: SeriesId,
    volume: SeriesId,
    data_revision: Option<u64>,
    /// Core viewport revision already applied to the time scale.
    applied_revision: Option<u64>,
    /// Core X range (Unix seconds) matching the last applied or read-back view.
    synced_x: Option<(f64, f64)>,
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
        Ok(Self {
            chart,
            candle,
            volume,
            data_revision: None,
            applied_revision: None,
            synced_x: None,
        })
    }

    /// The volume series attached to the candles.
    #[must_use]
    pub fn volume(&self) -> SeriesId {
        self.volume
    }

    /// Installs the first OHLC series; `false` when the revision is unchanged.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the chart rejects the data.
    pub fn set_data(&mut self, dataset: &Dataset, revision: u64) -> Result<bool, Error> {
        if self.data_revision == Some(revision) {
            return Ok(false);
        }
        let Some(bars) = dataset.series.iter().find_map(|named| named.series.bars()) else {
            return Ok(false);
        };
        let columns = ferrochart_core::data::OhlcColumns {
            time: bars
                .time
                .iter()
                .map(|s| (s * 1000.0).round() as i64)
                .collect(),
            open: bars.open.clone(),
            high: bars.high.clone(),
            low: bars.low.clone(),
            close: bars.close.clone(),
            volume: bars.volume.clone(),
        };
        self.chart
            .set_data(self.candle, SeriesData::Ohlc(columns))?;
        self.data_revision = Some(revision);
        self.applied_revision = None;
        self.synced_x = None;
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

    /// Applies the core X view once per `revision`; Y always follows the data.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the range is not finite and increasing.
    pub fn apply_view(&mut self, view: ViewState, revision: u64) -> Result<bool, Error> {
        if self.applied_revision == Some(revision) {
            return Ok(false);
        }
        if view.x.mode == ViewMode::Auto {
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
        self.applied_revision = Some(revision);
        self.synced_x = self.visible_seconds();
        Ok(true)
    }

    /// The live X range when interaction moved it since the last sync.
    pub fn take_engine_view_state(&mut self) -> Option<ViewState> {
        let (min, max) = self.visible_seconds()?;
        if self.synced_x == Some((min, max)) {
            return None;
        }
        self.synced_x = Some((min, max));
        Some(ViewState {
            x: AxisView::manual(min, max),
            left: AxisView::auto(),
            right: AxisView::auto(),
        })
    }

    /// Forwards a host event to the chart.
    pub fn handle_input(&mut self, event: InputEvent) -> InputResult {
        self.chart.handle_input(event)
    }

    /// Whether the chart has pending redraw work.
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        self.chart.needs_redraw() != Invalidation::None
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

#[cfg(test)]
mod tests {
    use super::*;
    use ferrochart_core::frame::{DrawCmd, SeriesKind};
    use ferrochart_core::interaction::{Key, Modifiers};
    use ferrochart_core::testing::MonoMeasurer;
    use vvv_core::{NamedSeries, OhlcBars, Series};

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
        Dataset::new(
            "test",
            vec![NamedSeries::new("ohlc", Series::with_ohlc(bars()))],
        )
    }

    fn view() -> Result<ChartView, Box<dyn std::error::Error>> {
        let mut view = ChartView::new()?;
        view.resize(320, 200, 1.0);
        view.set_data(&dataset(), 1)?;
        Ok(view)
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
}
