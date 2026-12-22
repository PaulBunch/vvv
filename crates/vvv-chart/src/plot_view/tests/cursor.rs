// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Cursor settings mapping, overlay rendering and drawn-geometry hit tests.

use ferrochart_core::appearance::CrosshairStyle;
use ferrochart_core::frame::{DrawCmd, LayerId, LineInst};
use ferrochart_core::geom::PointCss;
use ferrochart_core::interaction::{CrosshairMode, InputEvent, Modifiers, PointerKind};
use ferrochart_core::testing::MonoMeasurer;
use ferrochart_plot::{AxisId, MarkId, Plot};
use vvv_core::{
    AxisKind, AxisView, ChartStyle, CursorLines, CursorMode, CursorSettings, Dataset, KeyKind,
    MarkKind, NamedSeries, Point, Series, ViewState, Viewport,
};

use super::support::{TestResult, dataset, numeric_series};
use crate::plot_view::PlotView;

fn move_pointer(view: &mut PlotView, x: f32, y: f32) {
    view.handle_input(InputEvent::PointerMove {
        id: 0,
        kind: PointerKind::Mouse,
        pos: PointCss { x, y },
        mods: Modifiers::default(),
        time_ms: 0.0,
    });
}

fn layer_lines(plot: &Plot, layer: LayerId) -> Vec<LineInst> {
    let frame = plot.frame();
    frame.layers[layer as usize]
        .cmds
        .iter()
        .flat_map(|cmd| match cmd {
            DrawCmd::Lines(span) => frame.pools.lines[span.range()].to_vec(),
            _ => Vec::new(),
        })
        .collect()
}

fn layer_text_runs(plot: &Plot, layer: LayerId) -> usize {
    plot.frame().layers[layer as usize]
        .cmds
        .iter()
        .map(|cmd| match cmd {
            DrawCmd::Text(span) => span.len as usize,
            _ => 0,
        })
        .sum()
}

fn stacked_series(name: &str, value: f64) -> NamedSeries {
    let mut named = NamedSeries::new(
        name,
        Series::new(
            vec![Point { x: 0.0, y: value }, Point { x: 1.0, y: value }],
            AxisKind::ContinuousNumeric,
            KeyKind::Number,
        ),
    );
    named.presentation.mark = MarkKind::Bars;
    named.presentation.stack = Some("total".to_string());
    named
}

fn geometry_view(data: &Dataset) -> Result<PlotView, Box<dyn std::error::Error>> {
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data_styled(data, 1, 1, ChartStyle::default())?;
    let state = ViewState {
        x: AxisView::manual(-0.5, 1.5),
        left: AxisView::auto(),
        right: AxisView::manual(0.0, 6.0),
    };
    view.apply_core_view_state(state, 1)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    Ok(view)
}

fn loaded_view() -> Result<PlotView, Box<dyn std::error::Error>> {
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data(&dataset(&numeric_series()), 1)?;
    view.apply_core_view(
        Viewport {
            x_min: -100.0,
            x_max: 200.0,
            y_min: -2.0,
            y_max: 2.0,
        },
        1,
    )?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    Ok(view)
}

#[test]
fn default_cursor_is_off_with_highlight() {
    let view = PlotView::new();
    assert_eq!(view.plot().crosshair_mode(), CrosshairMode::Hidden);
    assert_eq!(view.plot().crosshair_style(), CrosshairStyle::default());
    assert!(view.plot().hover_highlight());

    let mut view = PlotView::new();
    view.set_cursor_settings(CursorSettings::default());
    assert_eq!(view.plot().crosshair_mode(), CrosshairMode::Hidden);
    assert_eq!(view.plot().crosshair_style(), CrosshairStyle::default());
    assert!(view.plot().hover_highlight());
}

#[test]
fn cursor_settings_map_to_plot_engine() {
    let mut view = PlotView::new();
    for (mode, engine_mode) in [
        (CursorMode::Off, CrosshairMode::Hidden),
        (CursorMode::Follow, CrosshairMode::Normal),
        (CursorMode::Magnet, CrosshairMode::Magnet),
    ] {
        for (lines, vertical, horizontal) in [
            (CursorLines::Cross, true, true),
            (CursorLines::Horizontal, false, true),
            (CursorLines::Vertical, true, false),
        ] {
            for labels in [true, false] {
                for highlight in [true, false] {
                    view.set_cursor_settings(CursorSettings {
                        mode,
                        lines,
                        labels,
                        highlight,
                    });
                    assert_eq!(view.plot().crosshair_mode(), engine_mode);
                    assert_eq!(
                        view.plot().crosshair_style(),
                        CrosshairStyle {
                            vertical,
                            horizontal,
                            labels,
                            dot: None,
                        }
                    );
                    assert_eq!(view.plot().hover_highlight(), highlight);
                }
            }
        }
    }
}

#[test]
fn cursor_settings_are_idempotent_without_rebuilding_data() -> TestResult {
    let mut view = PlotView::new();
    view.resize(400, 240);
    view.set_data(&dataset(&numeric_series()), 1)?;
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    let settings = CursorSettings {
        mode: CursorMode::Follow,
        lines: CursorLines::Vertical,
        labels: false,
        highlight: false,
    };
    view.set_cursor_settings(settings);
    assert_eq!(view.data_revision(), Some(1));
    assert!(
        view.needs_redraw(),
        "changed settings did not request a frame"
    );
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    let revision = view.data_revision();
    view.set_cursor_settings(settings);
    assert_eq!(view.data_revision(), revision);
    assert!(
        !view.needs_redraw(),
        "unchanged settings invalidated the overlay"
    );
    Ok(())
}

#[test]
fn cursor_modes_render_overlay_lines_and_labels() -> TestResult {
    let mut view = loaded_view()?;
    let rect = view.plot().layout().plot;
    let (px, py) = (rect.x + 2.0, rect.y + rect.h * 0.5);
    assert!(
        view.plot().hit_test(PointCss { x: px, y: py }).is_none(),
        "fixture pointer is over data"
    );

    move_pointer(&mut view, px, py);
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    assert!(layer_lines(view.plot(), LayerId::Overlay).is_empty());
    assert_eq!(layer_text_runs(view.plot(), LayerId::Overlay), 0);

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Follow,
        ..CursorSettings::default()
    });
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    assert_eq!(layer_lines(view.plot(), LayerId::Overlay).len(), 2);
    assert_eq!(layer_text_runs(view.plot(), LayerId::Overlay), 2);

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Follow,
        labels: false,
        ..CursorSettings::default()
    });
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    assert_eq!(layer_lines(view.plot(), LayerId::Overlay).len(), 2);
    assert_eq!(layer_text_runs(view.plot(), LayerId::Overlay), 0);

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Follow,
        lines: CursorLines::Horizontal,
        labels: false,
        ..CursorSettings::default()
    });
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    assert_eq!(layer_lines(view.plot(), LayerId::Overlay).len(), 1);

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Magnet,
        labels: false,
        ..CursorSettings::default()
    });
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    assert_eq!(layer_lines(view.plot(), LayerId::Overlay).len(), 2);
    Ok(())
}

#[test]
fn stacked_marks_hit_drawn_layers() -> TestResult {
    for kind in [MarkKind::Bars, MarkKind::Area] {
        let mut first = stacked_series("a", 2.0);
        first.presentation.mark = kind;
        let mut second = stacked_series("b", 3.0);
        second.presentation.mark = kind;
        let data = Dataset::new("stack", vec![first, second]);
        let view = geometry_view(&data)?;
        let plot = view.plot();
        let ids: Vec<MarkId> = plot.marks().collect();
        assert_eq!(ids.len(), 2);
        let x = plot
            .value_to_px(AxisId::X, 0.0)
            .ok_or("x has no position")?
            .to_css(1.0)
            .0;
        let check = |value: f64, mark: MarkId, upper: f64| -> TestResult {
            let y = plot
                .value_to_px(AxisId::Right, value)
                .ok_or("y has no position")?
                .to_css(1.0)
                .0;
            let hit = plot
                .hit_test(PointCss { x, y })
                .ok_or("no hit in the drawn layer")?;
            assert_eq!(hit.mark, mark);
            assert!(
                (hit.y - upper).abs() < 1e-9,
                "drawn upper edge {} vs {upper}",
                hit.y
            );
            let edge = plot
                .value_to_px(AxisId::Right, upper)
                .ok_or("edge has no position")?
                .to_css(1.0)
                .0;
            assert!(
                (hit.pos.y - edge).abs() < 1.0,
                "anchor {} vs edge {edge}",
                hit.pos.y
            );
            Ok(())
        };
        check(4.0, ids[1], 5.0)?;
        check(1.0, ids[0], 2.0)?;
    }
    Ok(())
}

#[test]
fn base_shifts_the_drawn_band_and_keeps_the_upper_anchor() -> TestResult {
    let build = |base: f64| -> Result<PlotView, Box<dyn std::error::Error>> {
        let mut named = NamedSeries::new(
            "bars",
            Series::new(
                vec![Point { x: 0.0, y: 5.0 }, Point { x: 1.0, y: 5.0 }],
                AxisKind::ContinuousNumeric,
                KeyKind::Number,
            ),
        );
        named.presentation.mark = MarkKind::Bars;
        named.presentation.base = base;
        let data = Dataset::new("base", vec![named]);
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let state = ViewState {
            x: AxisView::manual(-0.5, 1.5),
            left: AxisView::auto(),
            right: AxisView::manual(0.0, 6.0),
        };
        view.apply_core_view_state(state, 1)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);
        Ok(view)
    };

    let with_base = build(2.0)?;
    let plot = with_base.plot();
    let mark = plot.marks().next().ok_or("no bar mark")?;
    let x = plot
        .value_to_px(AxisId::X, 0.0)
        .ok_or("x has no position")?
        .to_css(1.0)
        .0;
    let above = plot
        .value_to_px(AxisId::Right, 3.0)
        .ok_or("y has no position")?
        .to_css(1.0)
        .0;
    let hit = plot
        .hit_test(PointCss { x, y: above })
        .ok_or("bar above the base missed")?;
    assert_eq!(hit.mark, mark);
    assert!((hit.y - 5.0).abs() < 1e-9);
    let edge = plot
        .value_to_px(AxisId::Right, 5.0)
        .ok_or("edge has no position")?
        .to_css(1.0)
        .0;
    assert!((hit.pos.y - edge).abs() < 1.0);
    let below = plot
        .value_to_px(AxisId::Right, 1.0)
        .ok_or("below y")?
        .to_css(1.0)
        .0;
    assert!(
        plot.hit_test(PointCss { x, y: below }).is_none(),
        "bar drawn below its base"
    );

    let no_base = build(0.0)?;
    let plot = no_base.plot();
    let x = plot
        .value_to_px(AxisId::X, 0.0)
        .ok_or("x has no position")?
        .to_css(1.0)
        .0;
    let below = plot
        .value_to_px(AxisId::Right, 1.0)
        .ok_or("below y")?
        .to_css(1.0)
        .0;
    assert!(
        plot.hit_test(PointCss { x, y: below }).is_some(),
        "bar without a base missed"
    );
    Ok(())
}

#[test]
fn magnet_crosshair_snaps_to_stacked_upper_edge() -> TestResult {
    let data = Dataset::new(
        "stack",
        vec![stacked_series("a", 2.0), stacked_series("b", 3.0)],
    );
    let mut view = geometry_view(&data)?;
    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Magnet,
        lines: CursorLines::Cross,
        labels: false,
        highlight: false,
    });
    let x = view
        .plot()
        .value_to_px(AxisId::X, 0.0)
        .ok_or("x has no position")?
        .to_css(1.0)
        .0;
    let y = view
        .plot()
        .value_to_px(AxisId::Right, 3.0)
        .ok_or("y has no position")?
        .to_css(1.0)
        .0;
    move_pointer(&mut view, x, y);
    view.plot_mut().build_frame(0.0, &MonoMeasurer);
    let lines = layer_lines(view.plot(), LayerId::Overlay);
    let horizontal = lines
        .iter()
        .find(|line| (line.from.y - line.to.y).abs() < f32::EPSILON)
        .ok_or("no horizontal crosshair line")?;
    let edge = view
        .plot()
        .value_to_px(AxisId::Right, 5.0)
        .ok_or("edge has no position")?
        .to_css(1.0)
        .0;
    let expected = edge.floor() + 0.5;
    assert!(
        (horizontal.from.y - expected).abs() < 0.01,
        "magnet y {} vs {expected}",
        horizontal.from.y
    );
    Ok(())
}
