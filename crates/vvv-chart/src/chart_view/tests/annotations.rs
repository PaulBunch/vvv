// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Annotation overlay tests.

use ferrochart_core::testing::MonoMeasurer;
use vvv_core::{
    Anchor, Annotation, AxisView, ChartStyle, Dataset, NamedSeries, OhlcBars, Series, ViewState,
    YAxis,
};

use super::support::{TestResult, annotation_lines, view};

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
