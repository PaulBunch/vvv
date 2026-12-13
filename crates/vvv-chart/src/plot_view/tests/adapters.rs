// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Axis option adapter tests: chart style, axis kind and auto visibility.

use ferrochart_plot::{AxisFormat, AxisId};
use vvv_core::{
    AxisKind, AxisStyle, ChartStyle, Dataset, KeyKind, NamedSeries, Point, Series, Viewport,
};

use super::support::{TestResult, dataset, numeric_series};
use crate::plot_view::PlotView;

#[test]
fn chart_style_maps_axis_flags() -> TestResult {
    let side = AxisStyle {
        visible: Some(false),
        line_visible: Some(true),
        grid: Some(false),
    };
    let style = ChartStyle {
        x: side,
        left: side,
        right: side,
        ..ChartStyle::default()
    };
    let mut view = PlotView::new();
    assert!(view.set_data_styled(&dataset(&numeric_series()), 1, 1, style)?);
    for id in [AxisId::X, AxisId::Right] {
        let axis = view.plot().axis(id);
        assert!(!axis.visible, "{id:?} labels");
        assert!(axis.line_visible, "{id:?} line");
        assert!(!axis.grid, "{id:?} grid");
    }
    Ok(())
}

#[test]
fn chart_style_targets_each_axis_independently() -> TestResult {
    let data = dataset(&numeric_series());
    let mut view = PlotView::new();

    // X-only chrome leaves both Y sides at their defaults.
    let style = ChartStyle {
        x: AxisStyle {
            visible: Some(false),
            line_visible: Some(true),
            grid: Some(false),
        },
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 1, style)?;
    let x = view.plot().axis(AxisId::X);
    assert!(!x.visible, "X labels");
    assert!(x.line_visible, "X line");
    assert!(!x.grid, "X grid");
    let right = view.plot().axis(AxisId::Right);
    assert!(right.visible, "Y labels keep their default");
    assert!(!right.line_visible, "Y line keeps its default");
    assert!(right.grid, "Y grid keeps its default");

    // A grid flag on both Y sides follows the shared horizontal grid.
    let style = ChartStyle {
        left: AxisStyle {
            grid: Some(false),
            ..AxisStyle::default()
        },
        right: AxisStyle {
            grid: Some(false),
            ..AxisStyle::default()
        },
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 2, style)?;
    assert!(!view.plot().axis(AxisId::Left).grid, "left grid");
    assert!(!view.plot().axis(AxisId::Right).grid, "right grid");
    assert!(view.plot().axis(AxisId::X).grid, "X grid keeps its default");
    Ok(())
}

#[test]
fn auto_grid_follows_the_axis_kind() -> TestResult {
    let mut view = PlotView::new();
    view.set_data_styled(&dataset(&numeric_series()), 1, 1, ChartStyle::default())?;
    assert!(view.plot().axis(AxisId::X).grid, "numeric X grid");
    assert!(view.plot().axis(AxisId::Right).grid, "numeric Y grid");

    let timestamp = Series::new(
        vec![
            Point { x: 0.0, y: 1.0 },
            Point {
                x: 86_400.0,
                y: 2.0,
            },
        ],
        AxisKind::ContinuousDateTime,
        KeyKind::Timestamp,
    );
    let dated = Dataset::new("d", vec![NamedSeries::new("y", timestamp)]);
    view.set_data_styled(&dated, 2, 1, ChartStyle::default())?;
    assert!(view.plot().axis(AxisId::X).grid, "date X grid");

    let category = Series::with_categories(
        vec![Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 2.0 }],
        AxisKind::Categorical,
        KeyKind::Category,
        vec!["a".to_string(), "b".to_string()],
    );
    let cats = Dataset::new("c", vec![NamedSeries::new("y", category)]);
    view.set_data_styled(&cats, 3, 1, ChartStyle::default())?;
    assert!(!view.plot().axis(AxisId::X).grid, "category X grid");
    Ok(())
}

#[test]
fn auto_hides_unused_y_axis_and_explicit_visibility_shows_it() -> TestResult {
    let data = dataset(&numeric_series());
    let mut view = PlotView::new();
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    assert!(!view.plot().axis(AxisId::Left).visible);
    assert!(view.plot().axis(AxisId::Right).visible);

    let style = ChartStyle {
        x: AxisStyle {
            visible: Some(true),
            ..AxisStyle::default()
        },
        left: AxisStyle {
            visible: Some(true),
            ..AxisStyle::default()
        },
        right: AxisStyle {
            visible: Some(true),
            ..AxisStyle::default()
        },
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 2, style)?;
    let left = view.plot().axis(AxisId::Left);
    assert!(left.visible);
    assert!(!left.line_visible, "axis lines stay hidden under auto");
    Ok(())
}

#[test]
fn auto_keeps_axis_lines_hidden() -> TestResult {
    let data = dataset(&numeric_series());
    let mut view = PlotView::new();
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    for id in [AxisId::X, AxisId::Right] {
        let axis = view.plot().axis(id);
        assert!(axis.visible, "{id:?} labels");
        assert!(!axis.line_visible, "{id:?} line is hidden by default");
    }

    let side = AxisStyle {
        line_visible: Some(true),
        ..AxisStyle::default()
    };
    let style = ChartStyle {
        x: side,
        left: side,
        right: side,
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 2, style)?;
    for id in [AxisId::X, AxisId::Right] {
        assert!(view.plot().axis(id).line_visible, "{id:?} line shown");
    }
    Ok(())
}

#[test]
fn timestamp_axis_uses_date_format_and_milliseconds() -> TestResult {
    let seconds = 1_704_153_600.0;
    let series = Series::new(
        vec![
            Point { x: seconds, y: 1.0 },
            Point {
                x: seconds + 86_400.0,
                y: 2.0,
            },
        ],
        AxisKind::ContinuousDateTime,
        KeyKind::Timestamp,
    );
    let mut view = PlotView::new();
    view.set_data(&dataset(&series), 1)?;

    assert_eq!(
        view.plot().axis(AxisId::X).format,
        AxisFormat::Date { utc_offset_min: 0 }
    );

    view.apply_core_view(
        Viewport {
            x_min: seconds,
            x_max: seconds + 86_400.0,
            y_min: 0.0,
            y_max: 3.0,
        },
        1,
    )?;
    assert_eq!(
        view.plot().view(AxisId::X),
        (seconds * 1000.0, (seconds + 86_400.0) * 1000.0)
    );
    Ok(())
}
