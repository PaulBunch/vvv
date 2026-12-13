// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared fixtures for the `ChartView` tests.

use ferrochart_core::frame::{DrawCmd, LayerId, SeriesKind};
use ferrochart_core::testing::MonoMeasurer;
use vvv_core::{Dataset, NamedSeries, OhlcBars, Series};

use crate::chart_view::ChartView;

pub(super) type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn bars() -> OhlcBars {
    OhlcBars {
        time: vec![0.0, 60.0, 120.0, 180.0, 240.0, 300.0],
        open: vec![100.0, 105.0, 108.0, 110.0, 115.0, 112.0],
        high: vec![110.0, 112.0, 115.0, 118.0, 120.0, 116.0],
        low: vec![95.0, 100.0, 104.0, 108.0, 110.0, 105.0],
        close: vec![105.0, 108.0, 110.0, 115.0, 112.0, 107.0],
        volume: Some(vec![1000.0, 1200.0, 900.0, 1500.0, 1100.0, 800.0]),
    }
}

pub(super) fn dataset() -> Dataset {
    let mut named = NamedSeries::new("ohlc", Series::with_ohlc(bars()));
    // An OHLC dataset opens as candles, as the core open command sets it.
    named.presentation.mark = vvv_core::MarkKind::Candles;
    Dataset::new("test", vec![named])
}

pub(super) fn view() -> Result<ChartView, Box<dyn std::error::Error>> {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data(&dataset(), 1)?;
    Ok(view)
}

pub(super) fn has_candle(view: &ChartView) -> bool {
    has_draw(view, SeriesKind::Candlestick)
}

pub(super) fn has_draw(view: &ChartView, kind: SeriesKind) -> bool {
    view.frame().layers[1]
        .cmds
        .iter()
        .any(|cmd| matches!(cmd, DrawCmd::Series(draw) if draw.kind == kind))
}

/// Data generation of the candle draw: it changes only when the OHLC
/// columns are replaced.
pub(super) fn candle_generation(view: &ChartView) -> Option<u64> {
    view.frame().layers[1]
        .cmds
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::Series(draw) if draw.kind == SeriesKind::Candlestick => Some(draw.generation),
            _ => None,
        })
}

pub(super) fn annotation_lines(view: &ChartView) -> usize {
    view.frame()
        .pools
        .lines
        .iter()
        .filter(|line| line.stroke.color == crate::theme::GRUVBOX_DARK.annotation)
        .count()
}

pub(super) fn has_candle_after(view: &mut ChartView) -> bool {
    view.build_frame(0.0, &MonoMeasurer);
    has_candle(view)
}

pub(super) fn axis_lines(view: &ChartView) -> usize {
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
