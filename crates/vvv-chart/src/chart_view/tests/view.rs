// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Viewport application and live view read-back tests.

use ferrochart_core::geom::PointCss;
use ferrochart_core::interaction::{InputEvent, Key, Modifiers};
use ferrochart_core::price_scale::ScaleSide;
use ferrochart_core::testing::MonoMeasurer;
use vvv_core::{
    AxisView, ChartStyle, Dataset, NamedSeries, OhlcBars, PRIMARY_PANE, PaneStyle, PaneViewState,
    Series, VOLUME_PANE, ViewMode, ViewState, VolumeMode,
};

use super::support::{TestResult, dataset, view};
use crate::chart_view::ChartView;

#[test]
fn pane_separator_spans_the_view_with_the_separator_token() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 2.0);
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let panes = [(
        VOLUME_PANE,
        PaneStyle {
            height: 0.25,
            ..PaneStyle::default()
        },
    )];
    view.set_data_styled_with_panes(&data, 1, 1, ChartStyle::default(), &panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    let frame = view.frame();
    let separator = frame
        .pools
        .lines
        .iter()
        .find(|line| {
            line.stroke.color == crate::theme::GRUVBOX_DARK.separator
                && (line.from.y - line.to.y).abs() < 0.01
        })
        .ok_or("no pane separator")?;
    assert_eq!(separator.from.x, 0.0);
    assert_eq!(separator.to.x, frame.size_px.w);
    assert_eq!(separator.stroke.width, ferrochart_core::geom::Px(2.0));
    assert!(
        view.pane_area_height_css()
            .is_some_and(|height| height > 0.0)
    );
    Ok(())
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

fn long_view() -> Result<ChartView, Box<dyn std::error::Error>> {
    let n = 60;
    let bars = OhlcBars {
        time: (0..n).map(|i| i as f64 * 60.0).collect(),
        open: vec![100.0; n],
        high: vec![105.0; n],
        low: vec![95.0; n],
        close: vec![101.0; n],
        volume: None,
    };
    let mut named = NamedSeries::new("ohlc", Series::with_ohlc(bars));
    named.presentation.mark = vvv_core::MarkKind::Candles;
    let data = Dataset::new("test", vec![named]);
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data(&data, 1)?;
    Ok(view)
}

#[test]
fn fractional_manual_x_round_trips_through_seconds() -> TestResult {
    let mut view = long_view()?;
    let state = ViewState {
        x: AxisView::manual(330.0, 870.0),
        left: AxisView::auto(),
        right: AxisView::auto(),
    };
    assert!(view.apply_view(state, 10)?);
    assert_eq!(view.take_engine_view_state(), None);
    view.build_frame(0.0, &MonoMeasurer);
    let live = view.take_engine_view_state().ok_or("no read-back")?;
    assert_eq!(live.x.mode, ViewMode::Manual);
    assert!((live.x.min - 330.0).abs() < 1e-3, "x min {}", live.x.min);
    assert!((live.x.max - 870.0).abs() < 1e-3, "x max {}", live.x.max);
    assert_eq!(view.take_engine_view_state(), None);
    Ok(())
}

#[test]
fn fractional_x_pan_and_sync_do_not_drift() -> TestResult {
    let mut a = long_view()?;
    let mut b = long_view()?;
    a.build_frame(0.0, &MonoMeasurer);
    b.build_frame(0.0, &MonoMeasurer);
    let state = ViewState {
        x: AxisView::manual(330.0, 870.0),
        left: AxisView::auto(),
        right: AxisView::auto(),
    };
    assert!(a.apply_view(state, 1)?);
    assert!(b.apply_view(state, 1)?);
    a.build_frame(0.0, &MonoMeasurer);
    b.build_frame(0.0, &MonoMeasurer);
    assert_eq!(a.take_engine_view_state(), None);
    assert_eq!(b.take_engine_view_state(), None);

    a.handle_input(InputEvent::Key {
        key: Key::ArrowLeft,
        pressed: true,
        mods: Modifiers::default(),
    });
    let moved = a
        .take_engine_view_state()
        .ok_or("pan produced no read-back")?;
    assert_eq!(moved.x.mode, ViewMode::Manual);
    assert!(
        moved.x.min < 330.0,
        "pan did not move left: {}",
        moved.x.min
    );
    b.apply_view(moved, 2)?;
    assert_eq!(b.take_engine_view_state(), None, "sync echoed back");
    b.build_frame(0.0, &MonoMeasurer);
    let a_range = a.chart.time_scale().visible_range();
    let b_range = b.chart.time_scale().visible_range();
    assert!(
        (a_range.0 - b_range.0).abs() < 1e-6,
        "x drift {} vs {}",
        a_range.0,
        b_range.0
    );
    assert!(
        (a_range.1 - b_range.1).abs() < 1e-6,
        "x drift {} vs {}",
        a_range.1,
        b_range.1
    );
    Ok(())
}

#[test]
fn empty_time_index_view_is_a_no_op() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let state = ViewState {
        x: AxisView::manual(0.0, 100.0),
        left: AxisView::auto(),
        right: AxisView::auto(),
    };
    assert!(view.apply_view(state, 1)?);
    assert_eq!(view.take_engine_view_state(), None);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.take_engine_view_state(), None);
    let auto = ViewState {
        x: AxisView::auto(),
        ..ViewState::default()
    };
    assert!(view.apply_view(auto, 2)?);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.take_engine_view_state(), None);
    Ok(())
}

#[test]
fn secondary_pane_view_is_applied_and_read_back_without_touching_primary() -> TestResult {
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    let pane = view.volume_pane.ok_or("no volume pane")?;

    let primary = ViewState {
        x: AxisView::auto(),
        left: AxisView::auto(),
        right: AxisView::manual(90.0, 130.0),
    };
    assert!(view.apply_view(primary, 10)?);
    let secondary = PaneViewState {
        right: AxisView::manual(10.0, 20.0),
    };
    assert!(view.apply_pane_view(VOLUME_PANE, secondary, 10)?);
    assert!(!view.apply_pane_view(VOLUME_PANE, secondary, 10)?);
    view.build_frame(0.0, &MonoMeasurer);

    let scale = view
        .chart
        .price_scale(pane, ScaleSide::Right)
        .ok_or("no pane scale")?;
    assert_eq!(scale.range(), (10.0, 20.0));
    assert!(!scale.auto_scale());
    let main_pane = view.chart.main_pane();
    let main_scale = view
        .chart
        .price_scale(main_pane, ScaleSide::Right)
        .ok_or("no main scale")?;
    assert_eq!(main_scale.range(), (90.0, 130.0));
    assert!(!main_scale.auto_scale());

    // Applying a manual pane range is already in sync.
    assert!(view.take_engine_pane_view_states().is_empty());

    // An interactive change on the pane's scale is read back once.
    view.chart
        .price_scale(pane, ScaleSide::Right)
        .ok_or("no pane scale")?
        .set_range(30.0, 40.0)?;
    let states = view.take_engine_pane_view_states();
    assert_eq!(states.len(), 1, "expected one pane read-back");
    assert_eq!(states[0].0, VOLUME_PANE);
    assert_eq!(states[0].1.right.mode, ViewMode::Manual);
    assert!((states[0].1.right.min - 30.0).abs() < 1e-6);
    assert!((states[0].1.right.max - 40.0).abs() < 1e-6);
    assert!(view.take_engine_pane_view_states().is_empty());
    Ok(())
}

#[test]
fn pane_layouts_css_cover_primary_and_volume_panes() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 2.0);
    view.set_data(&dataset(), 1)?;
    view.build_frame(0.0, &MonoMeasurer);
    let layouts = view.pane_layouts_css();
    assert_eq!(layouts.len(), 1);
    assert_eq!(layouts[0].0, PRIMARY_PANE);
    assert!(layouts[0].1.width > 0.0 && layouts[0].1.height > 0.0);

    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let panes = [(VOLUME_PANE, PaneStyle::default())];
    view.set_data_styled_with_panes(&data, 1, 2, ChartStyle::default(), &panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    let layouts = view.pane_layouts_css();
    assert_eq!(layouts.len(), 2);
    assert_eq!(layouts[0].0, PRIMARY_PANE);
    assert_eq!(layouts[1].0, VOLUME_PANE);
    for (_, rect) in &layouts {
        assert!(rect.x >= 0.0 && rect.y >= 0.0, "{rect:?}");
        assert!(rect.right() <= 160.0 + 0.01, "{rect:?}");
        assert!(rect.bottom() <= 100.0 + 0.01, "{rect:?}");
    }
    assert!(layouts[1].1.y >= layouts[0].1.bottom() - 0.01);
    Ok(())
}

#[test]
fn click_points_map_to_logical_panes() -> TestResult {
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let mut view = ChartView::new()?;
    view.resize(320, 200, 2.0);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    let main = view.chart.main_pane();
    let pane = view.volume_pane.ok_or("no volume pane")?;
    let main_plot = view.chart.pane_layout(main).ok_or("main")?.plot;
    let pane_plot = view.chart.pane_layout(pane).ok_or("pane")?.plot;
    let main_mid = (main_plot.y + main_plot.h * 0.5) / 2.0;
    let pane_mid = (pane_plot.y + pane_plot.h * 0.5) / 2.0;
    assert_eq!(
        view.pane_at(PointCss {
            x: 40.0,
            y: main_mid
        }),
        Some(PRIMARY_PANE)
    );
    assert_eq!(
        view.pane_at(PointCss {
            x: 40.0,
            y: pane_mid
        }),
        Some(VOLUME_PANE)
    );
    assert_eq!(
        view.pane_at(PointCss { x: 40.0, y: 99.0 }),
        None,
        "below the panes is outside"
    );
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
