// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Dataset installation and presentation mapping tests.

use ferrochart_core::Error;
use ferrochart_core::frame::LineDash;
use ferrochart_core::geom::{Css, Rgba};
use ferrochart_plot::{AxisId, MarkId, MarkKind as PlotMarkKind};
use vvv_core::{
    Anchor, Annotation, AxisKind, ChartStyle, Color, Dataset, KeyKind, LineStyle, MarkKind,
    NamedSeries, Point, SERIES_PALETTE, Series, Viewport, YAxis,
};

use super::support::{TestResult, constant_series, dataset, full, numeric_series};
use crate::plot_view::PlotView;

#[test]
fn installs_data_once_per_revision() -> TestResult {
    let series = numeric_series();
    let mut view = PlotView::new();

    assert!(view.set_data(&dataset(&series), 1)?);
    assert!(!view.set_data(&dataset(&series), 1)?);

    assert!(view.apply_core_view(full(), 1)?);
    assert!(!view.apply_core_view(
        Viewport {
            x_min: 10.0,
            x_max: 20.0,
            ..full()
        },
        1
    )?);

    for (revision, viewport) in [
        (2, full()),
        (
            3,
            Viewport {
                x_min: 10.0,
                x_max: 20.0,
                ..full()
            },
        ),
    ] {
        view.apply_core_view(viewport, revision)?;
        assert!(!view.set_data(&dataset(&series), 1)?);
    }
    assert!(view.set_data(&dataset(&series), 2)?);
    Ok(())
}

#[test]
fn multiple_series_get_one_mark_and_palette_color_each() -> TestResult {
    let first = numeric_series();
    let second = Series::new(
        first
            .points()
            .iter()
            .map(|point| Point {
                x: point.x,
                y: point.y + 1.0,
            })
            .collect(),
        AxisKind::ContinuousNumeric,
        KeyKind::Number,
    );
    let dataset = Dataset::new(
        "test",
        vec![NamedSeries::new("a", first), NamedSeries::new("b", second)],
    );

    let mut view = PlotView::new();
    assert!(view.set_data(&dataset, 1)?);
    let marks: Vec<MarkId> = view.plot().marks().collect();
    assert_eq!(marks.len(), 2);
    let colors: Vec<_> = marks
        .iter()
        .filter_map(|id| view.plot().mark_options(*id).and_then(|opts| opts.color))
        .collect();
    assert_eq!(
        colors,
        [
            crate::theme::GRUVBOX_DARK.series[0],
            crate::theme::GRUVBOX_DARK.series[1],
        ]
    );
    assert_eq!(
        view.plot().mark_data(marks[1]).map(|data| data.x.len()),
        Some(64)
    );

    // A later dataset with fewer series drops the extra mark.
    let single = Dataset::new("one", vec![NamedSeries::new("a", numeric_series())]);
    assert!(view.set_data(&single, 2)?);
    assert_eq!(view.plot().marks().count(), 1);
    Ok(())
}

#[test]
fn multiple_marks_use_independent_axes_and_visibility() -> TestResult {
    let mut left = NamedSeries::new("left", numeric_series());
    left.presentation.y_axis = YAxis::Left;
    left.presentation.mark = MarkKind::Line;
    let mut right = NamedSeries::new("right", numeric_series());
    right.presentation.y_axis = YAxis::Right;
    right.presentation.mark = MarkKind::Area;
    right.presentation.visible = false;
    let data = Dataset::new("test", vec![left, right]);

    let mut view = PlotView::new();
    view.set_data(&data, 1)?;
    let marks: Vec<MarkId> = view.plot().marks().collect();
    assert_eq!(marks.len(), 2);
    let left_opts = view
        .plot()
        .mark_options(marks[0])
        .ok_or("no left options")?;
    assert_eq!(left_opts.y_axis, AxisId::Left);
    assert!(left_opts.visible);
    let right_opts = view
        .plot()
        .mark_options(marks[1])
        .ok_or("no right options")?;
    assert_eq!(right_opts.y_axis, AxisId::Right);
    assert!(!right_opts.visible);
    assert!(view.plot().axis(AxisId::Left).visible, "left axis used");
    assert!(
        !view.plot().axis(AxisId::Right).visible,
        "right axis with only a hidden series should be hidden"
    );

    let mut shown = data.clone();
    shown.series[1].presentation.visible = true;
    view.set_data_styled(&shown, 1, 2, ChartStyle::default())?;
    let right_opts = view
        .plot()
        .mark_options(marks[1])
        .ok_or("no right options")?;
    assert!(right_opts.visible);
    assert!(
        view.plot().axis(AxisId::Right).visible,
        "right axis follows visibility"
    );
    Ok(())
}

#[test]
fn presentation_maps_color_width_dash_and_axis() -> TestResult {
    let mut named = NamedSeries::new("a", numeric_series());
    named.presentation.color = Some(Color::hex(0x12_3456));
    named.presentation.line_width = 3.5;
    named.presentation.line_style = LineStyle::Dashed;
    named.presentation.y_axis = YAxis::Left;
    let dataset = Dataset::new("test", vec![named]);

    let mut view = PlotView::new();
    assert!(view.set_data(&dataset, 1)?);
    let id = view.marks.first().copied().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.color, Some(Rgba::hex(0x12_3456)));
    assert_eq!(options.line_width, Css(3.5));
    assert_eq!(options.line_style, LineDash::Dashed);
    assert_eq!(options.y_axis, AxisId::Left);
    assert!(view.plot().axis(AxisId::Left).visible);

    // Option-only changes keep the mark id and its data.
    let mut named = dataset.series[0].clone();
    named.presentation.line_width = 1.0;
    assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);
    assert_eq!(view.marks.first().copied(), Some(id));
    assert_eq!(view.plot().mark_data(id).map(|data| data.y.len()), Some(64));
    Ok(())
}

#[test]
fn scatter_marker_size_sets_the_point_size() -> TestResult {
    let mut named = NamedSeries::new("a", numeric_series());
    named.presentation.mark = MarkKind::Scatter;
    named.presentation.marker_size = Some(7.0);
    let data = Dataset::new("test", vec![named]);

    let mut view = PlotView::new();
    assert!(view.set_data(&data, 1)?);
    let id = *view.marks.first().ok_or("no mark")?;
    let points = view.plot().mark_data(id).ok_or("no data")?;
    assert_eq!(points.size, Some(vec![7.0; 64]));

    // A presentation-only marker-size change refreshes the mark data.
    let mut updated = data.clone();
    updated.series[0].presentation.marker_size = Some(11.0);
    assert!(view.set_data_styled(&updated, 1, 2, ChartStyle::default())?);
    let points = view.plot().mark_data(id).ok_or("no data")?;
    assert_eq!(points.size, Some(vec![11.0; 64]));

    // `line-width` alone no longer sizes scatter dots.
    let mut named = NamedSeries::new("a", numeric_series());
    named.presentation.mark = MarkKind::Scatter;
    named.presentation.line_width = 7.0;
    assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);
    let id = *view.marks.first().ok_or("no mark")?;
    let data = view.plot().mark_data(id).ok_or("no data")?;
    assert_eq!(data.size, None);
    Ok(())
}

#[test]
fn presentation_maps_down_color() -> TestResult {
    let mut named = NamedSeries::new("a", numeric_series());
    named.presentation.mark = MarkKind::Bars;
    named.presentation.down_color = Some(Color::hex(0xFB_4934));
    let dataset = Dataset::new("test", vec![named]);

    let mut view = PlotView::new();
    assert!(view.set_data(&dataset, 1)?);
    let id = *view.marks.first().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.down_color, Some(Rgba::hex(0xFB_4934)));

    // Unset keeps the theme down color.
    let mut named = NamedSeries::new("a", numeric_series());
    named.presentation.mark = MarkKind::Bars;
    assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);
    let id = *view.marks.first().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.down_color, None);
    Ok(())
}

#[test]
fn presentation_maps_area_fill_and_step() -> TestResult {
    let mut named = NamedSeries::new("a", numeric_series());
    named.presentation.mark = MarkKind::Area;
    named.presentation.fill_alpha = Some(0.4);
    named.presentation.base = 100.0;
    named.presentation.step = true;
    let dataset = Dataset::new("test", vec![named]);

    let mut view = PlotView::new();
    assert!(view.set_data(&dataset, 1)?);
    let id = *view.marks.first().ok_or("no mark")?;
    assert_eq!(view.plot().mark_kind(id), Some(PlotMarkKind::Area));
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert!((options.fill_alpha - 0.4).abs() < f32::EPSILON);
    // The area edge stays opaque; only the fill fades.
    assert_eq!(options.color.ok_or("no color")?.a, 255);
    // Below the base the area uses the theme down color by default.
    assert_eq!(options.down_color, Some(crate::theme::GRUVBOX_DARK.down));
    assert_eq!(options.base_value, 100.0);
    assert!(options.step_line);
    Ok(())
}

#[test]
fn fill_alpha_applies_to_fill_marks_but_not_lines() -> TestResult {
    let mut view = PlotView::new();

    let mut bars = NamedSeries::new("a", numeric_series());
    bars.presentation.mark = MarkKind::Bars;
    bars.presentation.fill_alpha = Some(0.5);
    view.set_data(&Dataset::new("test", vec![bars]), 1)?;
    let id = *view.marks.first().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.color.ok_or("no color")?.a, 128);

    let mut line = NamedSeries::new("a", numeric_series());
    line.presentation.fill_alpha = Some(0.5);
    view.set_data(&Dataset::new("test", vec![line]), 2)?;
    let id = *view.marks.first().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.color.ok_or("no color")?.a, 255, "line has no fill");

    // Unset: bars stay opaque, area falls back to the 0.25 fill.
    let mut bars = NamedSeries::new("a", numeric_series());
    bars.presentation.mark = MarkKind::Bars;
    view.set_data(&Dataset::new("test", vec![bars]), 3)?;
    let id = *view.marks.first().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.color.ok_or("no color")?.a, 255);
    assert!((options.fill_alpha - 1.0).abs() < f32::EPSILON);

    let mut area = NamedSeries::new("a", numeric_series());
    area.presentation.mark = MarkKind::Area;
    view.set_data(&Dataset::new("test", vec![area]), 4)?;
    let id = *view.marks.first().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert!((options.fill_alpha - 0.25).abs() < f32::EPSILON);
    assert_eq!(
        options.down_color,
        Some(crate::theme::GRUVBOX_DARK.down),
        "area below the base uses the theme down color"
    );
    Ok(())
}

#[test]
fn bars_apply_band() -> TestResult {
    let mut bars = Dataset::new("bars", vec![NamedSeries::new("a", numeric_series())]);
    bars.series[0].presentation.mark = MarkKind::Bars;
    bars.series[0].presentation.band = Some(0.6);
    let mut view = PlotView::new();
    view.set_data_styled(&bars, 1, 1, ChartStyle::default())?;
    let id = *view.marks.first().ok_or("no mark")?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.band, 0.6);

    let mut default_bars = Dataset::new("default", vec![NamedSeries::new("a", numeric_series())]);
    default_bars.series[0].presentation.mark = MarkKind::Bars;
    view.set_data_styled(&default_bars, 2, 1, ChartStyle::default())?;
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert!(options.band.is_nan(), "bars keep the vendor default gap");
    Ok(())
}

#[test]
fn presentation_revision_updates_marks_without_a_new_dataset() -> TestResult {
    let mut series = NamedSeries::new("a", numeric_series());
    series.presentation.color = Some(Color::hex(0x12_3456));
    let data = Dataset::new("test", vec![series]);
    let mut view = PlotView::new();
    assert!(view.set_data_styled(&data, 1, 1, ChartStyle::default())?);
    let id = *view.marks.first().ok_or("no mark")?;
    let before = view.plot().mark_data(id).ok_or("no data")?;
    let (x_before, y_before) = (before.x.clone(), before.y.clone());

    let mut updated = data.clone();
    updated.series[0].presentation.line_width = 4.0;
    updated.series[0].presentation.color = Some(Color::hex(0xFF_0000));
    assert!(view.set_data_styled(&updated, 1, 2, ChartStyle::default())?);
    assert_eq!(view.marks.first().copied(), Some(id));
    let options = view.plot().mark_options(id).ok_or("no options")?;
    assert_eq!(options.line_width, Css(4.0));
    assert_eq!(options.color, Some(Rgba::hex(0xFF_0000)));
    let after = view.plot().mark_data(id).ok_or("no data")?;
    assert_eq!(after.x, x_before);
    assert_eq!(after.y, y_before);

    assert!(!view.set_data_styled(&updated, 1, 2, ChartStyle::default())?);

    let mut switched = updated.clone();
    switched.series[0].presentation.mark = MarkKind::Scatter;
    assert!(view.set_data_styled(&switched, 1, 3, ChartStyle::default())?);
    let new_id = *view.marks.first().ok_or("no mark")?;
    assert_eq!(view.plot().mark_kind(new_id), Some(PlotMarkKind::Scatter));
    assert_eq!(
        view.plot().mark_data(new_id).map(|data| data.y.len()),
        Some(64)
    );
    Ok(())
}

#[test]
fn explicit_palette_color_on_a_later_series_is_kept() -> TestResult {
    let mut explicit = NamedSeries::new("b", numeric_series());
    explicit.presentation.color = Some(SERIES_PALETTE[0]);
    let data = Dataset::new(
        "test",
        vec![NamedSeries::new("a", numeric_series()), explicit],
    );
    let mut view = PlotView::new();
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    let id = *view.marks.get(1).ok_or("no mark")?;
    let color = view
        .plot()
        .mark_options(id)
        .and_then(|options| options.color);
    assert_eq!(color, Some(Rgba::hex(SERIES_PALETTE[0].to_rgb24())));
    Ok(())
}

#[test]
fn mark_switch_keeps_data_and_annotations() -> TestResult {
    let mut named = NamedSeries::new("a", numeric_series());
    named.presentation.mark = MarkKind::Line;
    let mut view = PlotView::new();
    assert!(view.set_data(&Dataset::new("test", vec![named.clone()]), 1)?);
    let old = view.marks.first().copied().ok_or("no mark")?;
    let data = view.plot().mark_data(old).ok_or("no data")?;
    let (x_before, y_before) = (data.x.clone(), data.y.clone());

    let annotation = Annotation::VerticalLine {
        x: Anchor::Continuous(10.0),
        label: Some("entry".to_string()),
    };
    assert!(view.apply_annotations(std::slice::from_ref(&annotation), 1, 1)?);
    assert_eq!(view.rules.len(), 1);

    named.presentation.mark = MarkKind::Scatter;
    assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);

    let new = view.marks.first().copied().ok_or("no mark")?;
    assert_eq!(view.plot().mark_kind(new), Some(PlotMarkKind::Scatter));
    let data = view.plot().mark_data(new).ok_or("no data")?;
    assert_eq!(data.x, x_before);
    assert_eq!(data.y, y_before);
    assert_eq!(view.marks.len(), 1, "the index slot is reused");

    // The caller reinstalls annotations for the new data revision; the
    // logical anchor is unchanged, so the rule resolves the same way.
    assert!(view.apply_annotations(&[annotation], 1, 2)?);
    assert_eq!(view.rules.len(), 1);
    Ok(())
}

#[test]
fn log_axis_rejects_non_positive_values() -> TestResult {
    let mut named = NamedSeries::new("a", constant_series(0.0));
    named.presentation.log = true;
    let mut view = PlotView::new();
    let result = view.set_data(&Dataset::new("test", vec![named]), 1);
    assert!(matches!(result, Err(Error::InvalidArgument(_))));
    assert_eq!(
        view.data_revision(),
        None,
        "a rejected dataset is not installed"
    );

    let mut named = NamedSeries::new("a", constant_series(2.0));
    named.presentation.log = true;
    assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);
    assert_eq!(
        view.plot().axis(AxisId::Right).kind,
        ferrochart_plot::AxisKind::Log
    );
    Ok(())
}

#[test]
fn stacked_bars_extend_the_axis_beyond_overlay() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    fn bars(stack: Option<&str>) -> Dataset {
        let stack = stack.map(str::to_string);
        let mut a = NamedSeries::new("a", constant_series(1.0));
        a.presentation.mark = MarkKind::Bars;
        a.presentation.stack = stack.clone();
        let mut b = NamedSeries::new("b", constant_series(1.0));
        b.presentation.mark = MarkKind::Bars;
        b.presentation.stack = stack;
        Dataset::new("test", vec![a, b])
    }

    let mut overlay = PlotView::new();
    overlay.resize(400, 240);
    overlay.set_data(&bars(None), 1)?;
    overlay.plot_mut().build_frame(0.0, &MonoMeasurer);
    let overlay_top = overlay.plot().view(AxisId::Right).1;

    let mut stacked = PlotView::new();
    stacked.resize(400, 240);
    stacked.set_data(&bars(Some("volume")), 1)?;
    stacked.plot_mut().build_frame(0.0, &MonoMeasurer);
    let stacked_top = stacked.plot().view(AxisId::Right).1;

    assert!(overlay_top < 1.5, "overlay top {overlay_top}");
    assert!(stacked_top > 1.5, "stacked top {stacked_top}");
    assert!(stacked_top > overlay_top + 0.5);
    Ok(())
}
