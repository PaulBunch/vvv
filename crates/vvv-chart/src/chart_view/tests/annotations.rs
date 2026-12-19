// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Annotation overlay tests.

use ferrochart_core::chart::{SeriesData, SeriesOptions};
use ferrochart_core::frame::SeriesKind;
use ferrochart_core::pane::PaneOptions;
use ferrochart_core::testing::MonoMeasurer;
use vvv_core::{
    Anchor, Annotation, AxisView, ChartStyle, Dataset, NamedSeries, OhlcBars, PRIMARY_PANE, Series,
    VOLUME_PANE, ViewState, VolumeMode, YAxis,
};

fn pane_dataset() -> Dataset {
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    data
}

use super::support::{TestResult, annotation_lines, dataset, view};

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
            pane: None,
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
fn annotations_draw_in_every_pane_with_split_labels() -> TestResult {
    let mut view = view()?;
    view.set_data_styled(&pane_dataset(), 1, 1, ChartStyle::default())?;
    let annotations = vec![
        Annotation::VerticalLine {
            x: Anchor::Continuous(120.0),
            label: Some("vline".to_string()),
        },
        Annotation::HorizontalLine {
            y: 110.0,
            axis: YAxis::Right,
            label: Some("hline".to_string()),
            pane: None,
        },
        Annotation::Zone {
            x1: Anchor::Continuous(60.0),
            x2: Anchor::Continuous(240.0),
            label: Some("zone".to_string()),
        },
    ];
    assert!(view.apply_annotations(&annotations, 1, 1)?);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 2);
    // A vline in both panes and an hline only in main.
    assert_eq!(
        annotation_lines(&view),
        3,
        "expected two vlines and one hline"
    );
    let frame = view.frame();
    let zone_color = crate::theme::GRUVBOX_DARK.annotation.with_alpha(0x1F);
    let zones = frame
        .pools
        .rects
        .iter()
        .filter(|r| r.color == zone_color)
        .count();
    assert_eq!(zones, 2, "zone missing from a pane");
    let labels = |needle: &str| {
        frame
            .pools
            .text_runs
            .iter()
            .filter(|run| frame.pools.text.get(run.text.range()) == Some(needle))
            .count()
    };
    assert_eq!(labels("vline"), 1, "vline label duplicated");
    assert_eq!(labels("hline"), 1, "hline label duplicated");
    assert_eq!(labels("zone"), 1, "zone label duplicated");

    let main_plot = view
        .chart
        .pane_layout(view.chart.main_pane())
        .ok_or("main layout")?
        .plot;
    let volume_pane = view.volume_pane.ok_or("volume pane")?;
    let volume_plot = view
        .chart
        .pane_layout(volume_pane)
        .ok_or("volume layout")?
        .plot;
    let label_y = |needle: &str| {
        frame
            .pools
            .text_runs
            .iter()
            .find(|run| frame.pools.text.get(run.text.range()) == Some(needle))
            .map(|run| run.pos.y)
    };
    let in_pane =
        |y: f32, plot: ferrochart_core::geom::RectPx| y >= plot.y - 0.5 && y <= plot.bottom() + 0.5;
    let vline_y = label_y("vline").ok_or("missing vline label")?;
    assert!(
        in_pane(vline_y, volume_plot),
        "vline label at {vline_y} not in bottom pane {volume_plot:?}"
    );
    assert!(
        !in_pane(vline_y, main_plot),
        "vline label at {vline_y} still in the main pane {main_plot:?}"
    );
    let zone_y = label_y("zone").ok_or("missing zone label")?;
    assert!(
        in_pane(zone_y, main_plot),
        "zone label at {zone_y} not in the main pane {main_plot:?}"
    );
    assert!(
        !in_pane(zone_y, volume_plot),
        "zone label at {zone_y} leaked into the bottom pane {volume_plot:?}"
    );
    assert!(
        zone_y < main_plot.y + main_plot.h * 0.5,
        "zone label at {zone_y} is not near the top of the main pane"
    );
    let hline_y = label_y("hline").ok_or("missing hline label")?;
    assert!(
        in_pane(hline_y, main_plot),
        "hline label at {hline_y} left the main pane"
    );
    Ok(())
}

#[test]
fn vertical_labels_stay_above_the_last_of_three_panes() -> TestResult {
    let mut view = view()?;
    let _ = view.chart.add_pane(PaneOptions::default());
    let third = view.chart.add_pane(PaneOptions::default());
    let series = view
        .chart
        .add_series(third, SeriesKind::Line, SeriesOptions::default())?;
    let columns = view.close_columns.clone().ok_or("no close columns")?;
    view.chart.set_data(series, SeriesData::Value(columns))?;
    let annotations = vec![Annotation::VerticalLine {
        x: Anchor::Continuous(120.0),
        label: Some("vline".to_string()),
    }];
    assert!(view.apply_annotations(&annotations, 1, 1)?);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 3);
    let frame = view.frame();
    let label_y = frame
        .pools
        .text_runs
        .iter()
        .find(|run| frame.pools.text.get(run.text.range()) == Some("vline"))
        .map(|run| run.pos.y)
        .ok_or("missing label")?;
    let third_plot = view.chart.pane_layout(third).ok_or("third layout")?.plot;
    assert!(
        label_y >= third_plot.y && label_y <= third_plot.bottom(),
        "label at {label_y} not in the bottom pane {third_plot:?}"
    );
    Ok(())
}

#[test]
fn horizontal_annotations_draw_on_their_target_pane() -> TestResult {
    let mut view = view()?;
    view.set_data_styled(&pane_dataset(), 1, 1, ChartStyle::default())?;
    let annotations = vec![
        Annotation::HorizontalLine {
            y: 110.0,
            axis: YAxis::Right,
            label: Some("price".to_string()),
            pane: Some(PRIMARY_PANE),
        },
        Annotation::HorizontalLine {
            y: 1000.0,
            axis: YAxis::Right,
            label: Some("volume".to_string()),
            pane: Some(VOLUME_PANE),
        },
    ];
    assert!(view.apply_annotations(&annotations, 1, 1)?);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(annotation_lines(&view), 2, "one line per target pane");
    let frame = view.frame();
    let label_y = |needle: &str| {
        frame
            .pools
            .text_runs
            .iter()
            .find(|run| frame.pools.text.get(run.text.range()) == Some(needle))
            .map(|run| run.pos.y)
    };
    let main_plot = view
        .chart
        .pane_layout(view.chart.main_pane())
        .ok_or("main layout")?
        .plot;
    let volume_plot = view
        .chart
        .pane_layout(view.volume_pane.ok_or("volume pane")?)
        .ok_or("volume layout")?
        .plot;
    let in_pane =
        |y: f32, plot: ferrochart_core::geom::RectPx| y >= plot.y - 0.5 && y <= plot.bottom() + 0.5;
    let price_y = label_y("price").ok_or("missing price label")?;
    assert!(
        in_pane(price_y, main_plot),
        "price label at {price_y} not in main pane {main_plot:?}"
    );
    let volume_y = label_y("volume").ok_or("missing volume label")?;
    assert!(
        in_pane(volume_y, volume_plot),
        "volume label at {volume_y} not in volume pane {volume_plot:?}"
    );
    assert!(
        !in_pane(volume_y, main_plot),
        "volume label at {volume_y} leaked into the main pane"
    );
    Ok(())
}

#[test]
fn pane_switch_rebuilds_annotation_layers_without_new_revisions() -> TestResult {
    let mut view = view()?;
    let annotations = vec![
        Annotation::VerticalLine {
            x: Anchor::Continuous(120.0),
            label: Some("vline".to_string()),
        },
        Annotation::HorizontalLine {
            y: 110.0,
            axis: YAxis::Right,
            label: Some("hline".to_string()),
            pane: None,
        },
    ];
    assert!(view.apply_annotations(&annotations, 1, 1)?);
    view.set_data_styled(&pane_dataset(), 1, 2, ChartStyle::default())?;
    // Same annotation and data revisions, but the pane set changed.
    assert!(view.apply_annotations(&annotations, 1, 1)?);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(
        annotation_lines(&view),
        3,
        "annotation layers not rebuilt for two panes"
    );

    let mut off = pane_dataset();
    off.series[0].presentation.volume = VolumeMode::Off;
    view.set_data_styled(&off, 1, 3, ChartStyle::default())?;
    assert!(view.apply_annotations(&annotations, 1, 1)?);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 1);
    assert_eq!(
        annotation_lines(&view),
        2,
        "secondary annotation layer leaked after pane removal"
    );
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
            pane: None,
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

    // A single pane is also the bottom pane: the vertical labels sit on its
    // bottom edge while hline keeps the main-pane right edge.
    let horizontal = plates
        .iter()
        .find(|r| (r.x + r.w - plot.right()).abs() < 0.01)
        .ok_or("horizontal plate not on the plot right")?;
    assert!(horizontal.w > 0.0 && horizontal.h > 0.0);

    let zone = Annotation::Zone {
        x1: Anchor::Continuous(60.0),
        x2: Anchor::Continuous(240.0),
        label: Some("z".to_string()),
    };
    view.set_data_styled(&dataset(), 1, 2, ChartStyle::default())?;
    assert!(view.apply_annotations(&[zone], 2, 1)?);
    view.build_frame(0.0, &MonoMeasurer);
    let frame = view.frame();
    let zone_y = frame
        .pools
        .text_runs
        .iter()
        .find(|run| frame.pools.text.get(run.text.range()) == Some("z"))
        .map(|run| run.pos.y)
        .ok_or("zone label missing")?;
    assert!(
        zone_y < plot.y + plot.h * 0.5,
        "zone label at {zone_y} not near the top"
    );
    Ok(())
}
