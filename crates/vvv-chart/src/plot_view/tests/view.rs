// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Viewport application, live view read-back and input tests.

use ferrochart_plot::{AxisId, AxisRange};
use vvv_core::{
    AxisKind, AxisView, ChartStyle, Dataset, KeyKind, MarkKind, NamedSeries, Point, Series,
    ViewState, Viewport, YAxis,
};

use super::support::{TestResult, dataset, full, numeric_series};
use crate::plot_view::PlotView;

#[test]
fn auto_y_refits_each_axis_after_a_series_moves() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let bars = |name: &str| {
        let mut named = NamedSeries::new(
            name,
            Series::new(
                vec![Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 1.0 }],
                AxisKind::ContinuousNumeric,
                KeyKind::Number,
            ),
        );
        named.presentation.mark = MarkKind::Bars;
        named.presentation.stack = Some("total".to_string());
        named
    };
    let mut large = NamedSeries::new(
        "large",
        Series::new(
            (0..64)
                .map(|index| Point {
                    x: index as f64,
                    y: 20.0,
                })
                .collect(),
            AxisKind::ContinuousNumeric,
            KeyKind::Number,
        ),
    );
    large.presentation.mark = MarkKind::Bars;
    let data = Dataset::new("test", vec![bars("a"), bars("b"), large]);
    let viewport = Viewport {
        x_min: 0.0,
        x_max: 63.0,
        y_min: 0.0,
        y_max: 33.0,
    };

    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    view.apply_core_view_auto_y(viewport, 1, true)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    let right_before = view.plot().view(AxisId::Right).1;
    assert!(
        right_before > 10.0,
        "large bars should reach the right axis: {right_before}"
    );

    let mut moved = data.clone();
    moved.series[2].presentation.y_axis = YAxis::Left;
    view.set_data_styled(&moved, 1, 2, ChartStyle::default())?;
    view.apply_core_view_auto_y(viewport, 1, true)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    let right_after = view.plot().view(AxisId::Right).1;
    let left_after = view.plot().view(AxisId::Left).1;
    assert!(
        right_after < 5.0,
        "right axis dropped the large bars: {right_after}"
    );
    assert!(
        left_after > 10.0,
        "left axis picked up the large bars: {left_after}"
    );
    Ok(())
}

#[test]
fn view_padding_insets_the_plot_area() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let data = dataset(&numeric_series());
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    let layout = view.plot().layout();
    let pad = crate::theme::VIEW_PADDING;
    assert_eq!(layout.plot.x, pad);
    assert_eq!(layout.plot.y, pad);
    assert_eq!(layout.left_axis.x, pad);
    assert_eq!(layout.x_axis.y + layout.x_axis.h, 240.0 - pad);
    assert_eq!(layout.right_axis.x + layout.right_axis.w, 400.0 - pad);
    Ok(())
}

#[test]
fn applies_auto_x_and_y_axes() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let data = dataset(&numeric_series());
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    assert!(view.apply_core_view_state(ViewState::default(), 1)?);
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    assert!(view.plot().axis_auto(AxisId::X));
    assert!(view.plot().axis_auto(AxisId::Left));
    assert!(view.plot().axis_auto(AxisId::Right));
    // Auto margins match the Chart: 3% on X, 10% on both value axes.
    assert_eq!(
        view.plot().axis(AxisId::X).range,
        AxisRange::Auto {
            include_zero: false,
            margin: 0.03,
        }
    );
    assert_eq!(
        view.plot().axis(AxisId::Right).range,
        AxisRange::Auto {
            include_zero: false,
            margin: 0.10,
        }
    );
    // An automatic X is handed to the data, never pinned by the host.
    let (x_min, x_max) = view.plot().view(AxisId::X);
    assert!(x_max > x_min);
    Ok(())
}

#[test]
fn applies_manual_ranges_per_axis() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let mut left = NamedSeries::new("left", numeric_series());
    left.presentation.y_axis = YAxis::Left;
    let mut right = NamedSeries::new("right", numeric_series());
    right.presentation.y_axis = YAxis::Right;
    let data = Dataset::new("test", vec![left, right]);

    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    let state = ViewState {
        x: AxisView::manual(10.0, 20.0),
        left: AxisView::manual(-4.0, 4.0),
        right: AxisView::manual(0.0, 100.0),
    };
    assert!(view.apply_core_view_state(state, 1)?);
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    assert!(!view.plot().axis_auto(AxisId::X));
    assert!(!view.plot().axis_auto(AxisId::Left));
    assert!(!view.plot().axis_auto(AxisId::Right));
    assert_eq!(view.plot().view(AxisId::X), (10.0, 20.0));
    assert_eq!(view.plot().view(AxisId::Left), (-4.0, 4.0));
    assert_eq!(view.plot().view(AxisId::Right), (0.0, 100.0));
    Ok(())
}

#[test]
fn manual_x_does_not_pin_an_auto_y() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let data = dataset(&numeric_series());
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    let state = ViewState {
        x: AxisView::manual(10.0, 20.0),
        left: AxisView::auto(),
        right: AxisView::auto(),
    };
    view.apply_core_view_state(state, 1)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    assert_eq!(view.plot().view(AxisId::X), (10.0, 20.0));
    assert!(!view.plot().axis_auto(AxisId::X));
    assert!(view.plot().axis_auto(AxisId::Left));
    assert!(view.plot().axis_auto(AxisId::Right));
    Ok(())
}

#[test]
fn manual_y_stays_fixed_across_presentation_changes() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let data = dataset(&numeric_series());
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    assert!(view.apply_core_view_auto_y(full(), 1, false)?);

    let mut updated = data.clone();
    updated.series[0].presentation.line_width = 4.0;
    view.set_data_styled(&updated, 1, 2, ChartStyle::default())?;
    view.apply_core_view_auto_y(full(), 1, false)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    assert_eq!(
        view.plot().view(AxisId::Right),
        (full().y_min, full().y_max)
    );
    Ok(())
}

#[test]
fn categorical_view_shows_the_last_slot() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let series = Series::with_categories(
        vec![
            Point { x: 0.0, y: 1.0 },
            Point { x: 1.0, y: 2.0 },
            Point { x: 2.0, y: 3.0 },
        ],
        AxisKind::Categorical,
        KeyKind::Category,
        vec!["a".to_string(), "b".to_string(), "c".to_string()],
    );
    let dataset = Dataset::new("test", vec![NamedSeries::new("y", series)]);
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data(&dataset, 1)?;
    view.apply_core_view(
        Viewport {
            x_min: -0.09,
            x_max: 3.09,
            y_min: 0.0,
            y_max: 4.0,
        },
        1,
    )?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    // The last point sits at slot center 2.5 and must stay inside the plot.
    let area = view.plot().layout().plot;
    let x = view
        .plot()
        .value_to_px(AxisId::X, 2.5)
        .ok_or("x has no position")?
        .to_css(1.0)
        .0;
    assert!(
        x >= area.x && x <= area.right(),
        "last category at {x} is outside {area:?}"
    );
    Ok(())
}

#[test]
fn viewport_change_moves_the_visible_range() -> TestResult {
    let series = numeric_series();
    let mut view = PlotView::new();
    view.set_data(&dataset(&series), 1)?;

    view.apply_core_view(full(), 1)?;
    assert_eq!(view.plot().view(AxisId::X), (0.0, 63.0));

    view.apply_core_view(
        Viewport {
            x_min: 10.0,
            x_max: 20.0,
            ..full()
        },
        2,
    )?;
    assert_eq!(view.plot().view(AxisId::X), (10.0, 20.0));
    Ok(())
}

#[test]
fn keyboard_navigation_moves_the_visible_range() -> TestResult {
    use ferrochart_core::interaction::{InputEvent, Key, Modifiers};
    use ferrochart_core::testing::MonoMeasurer;

    let series = numeric_series();
    let mut view = PlotView::new();
    view.set_data(&dataset(&series), 1)?;
    view.apply_core_view(full(), 1)?;
    // Key navigation uses the plot rectangle, so lay it out first.
    view.resize(320, 200);
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    let pressed = |key| InputEvent::Key {
        key,
        pressed: true,
        mods: Modifiers::default(),
    };

    let before = view.live_view();
    view.handle_input(pressed(Key::ArrowLeft));
    let panned = view.live_view();
    assert!(panned.x_min < before.x_min && panned.x_max < before.x_max);

    view.handle_input(pressed(Key::End));
    assert_eq!(view.live_view().x_max, 63.0);
    view.handle_input(pressed(Key::Home));
    assert_eq!(view.live_view().x_min, 0.0);
    Ok(())
}

#[test]
fn two_plot_views_apply_sync_without_echo() -> TestResult {
    let series = numeric_series();
    let data = dataset(&series);
    let mut a = PlotView::new();
    let mut b = PlotView::new();
    a.set_data(&data, 1)?;
    b.set_data(&data, 1)?;
    let state = ViewState {
        x: AxisView::manual(10.0, 20.0),
        left: AxisView::auto(),
        right: AxisView::auto(),
    };
    a.apply_core_view_state(state, 1)?;
    b.apply_core_view_state(state, 1)?;
    assert_eq!(a.take_engine_view_state(), None);
    assert_eq!(b.take_engine_view_state(), None);

    a.plot_mut().set_view(AxisId::X, 12.0, 22.0)?;
    let live = a.take_engine_view_state().ok_or("no read-back")?;
    assert_eq!(live.x.mode, vvv_core::ViewMode::Manual);
    b.apply_core_view_state(live, 2)?;
    assert_eq!(b.take_engine_view_state(), None, "apply echoed back");
    assert_eq!(a.live_view_state().x, b.live_view_state().x);
    Ok(())
}

#[test]
fn engine_view_is_read_back_once() -> TestResult {
    let series = numeric_series();
    let mut view = PlotView::new();
    view.set_data(&dataset(&series), 1)?;
    view.apply_core_view(full(), 1)?;
    assert_eq!(view.take_engine_view(), None);

    // Simulate an interactive pan inside the engine.
    view.plot_mut().set_view(AxisId::X, 5.0, 12.0)?;
    assert_eq!(
        view.take_engine_view(),
        Some(Viewport {
            x_min: 5.0,
            x_max: 12.0,
            ..full()
        })
    );
    assert_eq!(view.take_engine_view(), None);
    Ok(())
}

#[test]
fn hit_test_finds_the_point_under_the_pointer() -> TestResult {
    use ferrochart_core::geom::PointCss;
    use ferrochart_core::testing::MonoMeasurer;

    let series = numeric_series();
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data(&dataset(&series), 1)?;
    view.apply_core_view(full(), 1)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    let plot = view.plot();
    let x = plot
        .value_to_px(AxisId::X, 20.0)
        .ok_or("x has no position")?;
    let expected_y = (20.0_f64 * 0.2).sin();
    let y = plot
        .value_to_px(AxisId::Right, expected_y)
        .ok_or("y has no position")?;
    let hit = plot
        .hit_test(PointCss {
            x: x.to_css(1.0).0,
            y: y.to_css(1.0).0,
        })
        .ok_or("no point under the pointer")?;

    assert_eq!(hit.index, 20);
    assert!((hit.x - 20.0).abs() < 1e-9);
    assert!((hit.y - expected_y).abs() < 1e-9);
    Ok(())
}
