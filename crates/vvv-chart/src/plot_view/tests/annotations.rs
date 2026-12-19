// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Annotation rule and logical anchor tests.

use ferrochart_core::frame::LineDash;
use ferrochart_core::geom::Css;
use ferrochart_plot::RuleLabelPlace;
use vvv_core::{Anchor, Annotation, YAxis};

use super::support::{TestResult, dataset, full, numeric_series};
use crate::plot_view::PlotView;
use crate::plot_view::annotations::resolve_anchor;

#[test]
fn annotations_rebuild_only_on_annotation_or_data_change() -> TestResult {
    let series = numeric_series();
    let mut view = PlotView::new();
    view.set_data(&dataset(&series), 1)?;
    let annotations = [
        Annotation::VerticalLine {
            x: Anchor::Continuous(5.0),
            label: Some("entry".to_string()),
        },
        Annotation::HorizontalLine {
            y: 2.0,
            axis: YAxis::Right,
            label: None,
            pane: None,
        },
        Annotation::Zone {
            x1: Anchor::Continuous(10.0),
            x2: Anchor::Continuous(20.0),
            label: Some("band".to_string()),
        },
    ];

    assert!(view.apply_annotations(&annotations, 1, 1)?);
    assert!(!view.apply_annotations(&annotations, 1, 1)?);

    view.apply_core_view(full(), 1)?;
    view.resize(320, 200);
    assert!(!view.apply_annotations(&annotations, 1, 1)?);

    view.set_data(&dataset(&series), 2)?;
    assert!(view.apply_annotations(&annotations, 1, 2)?);
    assert!(!view.apply_annotations(&annotations, 1, 2)?);
    Ok(())
}

#[test]
fn category_anchor_resolves_to_current_slot() {
    let categories = vec!["A".to_string(), "B".to_string()];
    assert_eq!(
        resolve_anchor(&Anchor::Category("B".to_string()), &categories, 1.0),
        Some(1.5)
    );

    let prepended = vec!["Z".to_string(), "A".to_string(), "B".to_string()];
    assert_eq!(
        resolve_anchor(&Anchor::Category("B".to_string()), &prepended, 1.0),
        Some(2.5)
    );
    assert_eq!(
        resolve_anchor(&Anchor::Category("missing".to_string()), &prepended, 1.0),
        None
    );
}

#[test]
fn timestamp_anchors_scale_to_plot_milliseconds() {
    assert_eq!(
        resolve_anchor(&Anchor::Timestamp(5), &[], 1000.0),
        Some(5000.0)
    );
    assert_eq!(
        resolve_anchor(&Anchor::Continuous(1.5), &[], 1.0),
        Some(1.5)
    );
}

#[test]
fn annotations_use_solid_annotation_style() {
    let view = PlotView::new();
    assert_eq!(
        view.plot().theme().background,
        crate::theme::GRUVBOX_DARK.canvas
    );
    let rule = view
        .rule_for(&Annotation::HorizontalLine {
            y: 1.0,
            axis: YAxis::Right,
            label: Some("entry".to_string()),
            pane: None,
        })
        .expect("horizontal rule");
    assert_eq!(rule.color, Some(crate::theme::GRUVBOX_DARK.annotation));
    assert_eq!(rule.line_style, LineDash::Solid);
    assert_eq!(rule.line_width, Css(1.0));
    assert!(rule.label_bg);
    assert_eq!(rule.label_place, RuleLabelPlace::Inside);
}

#[test]
fn annotation_labels_are_drawn_inside_the_plot() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let series = numeric_series();
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data(&dataset(&series), 1)?;
    view.apply_core_view(full(), 1)?;
    let annotations = [
        Annotation::VerticalLine {
            x: Anchor::Continuous(20.0),
            label: Some("vline".to_string()),
        },
        Annotation::HorizontalLine {
            y: 0.5,
            axis: YAxis::Right,
            label: Some("hline".to_string()),
            pane: None,
        },
        Annotation::Zone {
            x1: Anchor::Continuous(30.0),
            x2: Anchor::Continuous(50.0),
            label: Some("zone".to_string()),
        },
    ];
    view.apply_annotations(&annotations, 1, 1)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    let plot = view.plot();
    let area = plot.layout().plot;
    let frame = plot.frame();
    let find = |needle: &str| {
        frame
            .pools
            .text_runs
            .iter()
            .find(|run| frame.pools.text.get(run.text.range()) == Some(needle))
    };
    let vline = find("vline").expect("vertical rule label").pos;
    let hline = find("hline").expect("horizontal rule label").pos;
    let zone_run = find("zone").expect("zone label");
    let zone = zone_run.pos;
    assert!(zone_run.bg.is_none(), "zone label must be text only");

    for p in [vline, hline, zone] {
        assert!(
            p.x >= area.x && p.x <= area.right() && p.y >= area.y && p.y <= area.bottom(),
            "label outside the plot: {p:?} in {area:?}"
        );
    }
    // Vertical rule labels at the bottom, horizontal at the right, zone at
    // the top: the graph side of each axis, not the axis gutter.
    assert!(vline.y > area.y + area.h * 0.5, "vline not at the bottom");
    assert!(hline.x > area.x + area.w * 0.5, "hline not at the right");
    assert!(zone.y < area.y + area.h * 0.5, "zone not at the top");
    Ok(())
}

#[test]
fn horizontal_annotation_is_hidden_with_an_unused_axis() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let series = numeric_series();
    let mut data = dataset(&series);
    data.series[0].presentation.y_axis = YAxis::Left;
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data(&data, 1)?;
    view.apply_core_view(full(), 1)?;
    let annotations = [
        Annotation::HorizontalLine {
            y: 0.5,
            axis: YAxis::Left,
            label: Some("left-line".to_string()),
            pane: None,
        },
        Annotation::HorizontalLine {
            y: 0.5,
            axis: YAxis::Right,
            label: Some("right-line".to_string()),
            pane: None,
        },
    ];
    view.apply_annotations(&annotations, 1, 1)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    let frame = view.plot().frame();
    let has = |needle: &str| {
        frame
            .pools
            .text_runs
            .iter()
            .any(|run| frame.pools.text.get(run.text.range()) == Some(needle))
    };
    assert!(has("left-line"), "annotation on the used axis vanished");
    assert!(!has("right-line"), "annotation on the hidden axis leaked");
    Ok(())
}

#[test]
fn zone_label_disappears_when_the_band_leaves_the_view() -> TestResult {
    use ferrochart_core::testing::MonoMeasurer;

    let series = numeric_series();
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data(&dataset(&series), 1)?;
    view.apply_core_view(full(), 1)?;
    let annotations = [
        Annotation::Zone {
            x1: Anchor::Continuous(-60.0),
            x2: Anchor::Continuous(-40.0),
            label: Some("off-left".to_string()),
        },
        Annotation::Zone {
            x1: Anchor::Continuous(100.0),
            x2: Anchor::Continuous(120.0),
            label: Some("off-right".to_string()),
        },
        Annotation::Zone {
            x1: Anchor::Continuous(-10.0),
            x2: Anchor::Continuous(10.0),
            label: Some("partial".to_string()),
        },
    ];
    view.apply_annotations(&annotations, 1, 1)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);

    let frame = view.plot().frame();
    let has = |needle: &str| {
        frame
            .pools
            .text_runs
            .iter()
            .any(|run| frame.pools.text.get(run.text.range()) == Some(needle))
    };
    assert!(!has("off-left"), "off-view left zone label leaked");
    assert!(!has("off-right"), "off-view right zone label leaked");
    assert!(has("partial"), "partially visible zone label missing");
    Ok(())
}
