// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Cursor settings mapping and crosshair overlay tests for `ChartView`.

use ferrochart_core::appearance::{CrosshairStyle, DotStyle};
use ferrochart_core::frame::{DrawCmd, LayerId, LineInst};
use ferrochart_core::geom::PointCss;
use ferrochart_core::interaction::{CrosshairMode, InputEvent, Modifiers, PointerKind};
use ferrochart_core::testing::MonoMeasurer;
use vvv_core::{CursorLines, CursorMode, CursorSettings};

use super::support::{TestResult, view};
use crate::chart_view::ChartView;

fn overlay_lines(view: &ChartView) -> Vec<LineInst> {
    let frame = view.frame();
    frame.layers[LayerId::Overlay as usize]
        .cmds
        .iter()
        .flat_map(|cmd| match cmd {
            DrawCmd::Lines(span) => frame.pools.lines[span.range()].to_vec(),
            _ => Vec::new(),
        })
        .collect()
}

fn overlay_label_runs(view: &ChartView) -> usize {
    let frame = view.frame();
    let color = crate::theme::GRUVBOX_DARK.crosshair_label_text;
    frame.layers[LayerId::Overlay as usize]
        .cmds
        .iter()
        .map(|cmd| match cmd {
            DrawCmd::Text(span) => frame.pools.text_runs[span.range()]
                .iter()
                .filter(|run| run.color == color)
                .count(),
            _ => 0,
        })
        .sum()
}

fn pointer_move(view: &mut ChartView, pos: PointCss) {
    view.handle_input(InputEvent::PointerMove {
        id: 0,
        kind: PointerKind::Mouse,
        pos,
        mods: Modifiers::default(),
        time_ms: 0.0,
    });
}

fn main_pane_center(view: &ChartView) -> Result<PointCss, Box<dyn std::error::Error>> {
    let pane = view.chart.main_pane();
    let plot = view.chart.pane_layout(pane).ok_or("no pane layout")?.plot;
    Ok(PointCss {
        x: (plot.x + plot.w * 0.5) / view.dpr,
        y: (plot.y + plot.h * 0.5) / view.dpr,
    })
}

#[test]
fn chart_cursor_defaults_to_off() -> TestResult {
    let view = ChartView::new()?;
    assert_eq!(view.chart.crosshair_mode(), CrosshairMode::Hidden);
    assert_eq!(view.chart.crosshair_style(), CrosshairStyle::default());
    Ok(())
}

#[test]
fn cursor_settings_map_to_chart_engine_and_keep_dot() -> TestResult {
    let mut view = ChartView::new()?;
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
                view.set_cursor_settings(CursorSettings {
                    mode,
                    lines,
                    labels,
                    highlight: false,
                });
                assert_eq!(view.chart.crosshair_mode(), engine_mode);
                assert_eq!(
                    view.chart.crosshair_style(),
                    CrosshairStyle {
                        vertical,
                        horizontal,
                        labels,
                        dot: None,
                    }
                );
            }
        }
    }

    // `highlight` is Plot-only; the existing dot is preserved.
    let dot = DotStyle::default();
    view.chart.set_crosshair_style(CrosshairStyle {
        dot: Some(dot),
        ..CrosshairStyle::default()
    });
    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Follow,
        lines: CursorLines::Vertical,
        labels: false,
        highlight: false,
    });
    assert_eq!(view.chart.crosshair_mode(), CrosshairMode::Normal);
    assert_eq!(
        view.chart.crosshair_style(),
        CrosshairStyle {
            vertical: true,
            horizontal: false,
            labels: false,
            dot: Some(dot),
        }
    );
    Ok(())
}

#[test]
fn chart_cursor_settings_are_idempotent_and_keep_data() -> TestResult {
    let mut view = view()?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.data_revision, Some(1));
    let settings = CursorSettings {
        mode: CursorMode::Follow,
        lines: CursorLines::Horizontal,
        labels: false,
        highlight: false,
    };
    view.set_cursor_settings(settings);
    assert!(view.needs_redraw());
    view.build_frame(0.0, &MonoMeasurer);
    view.set_cursor_settings(settings);
    assert_eq!(view.data_revision, Some(1));
    assert!(
        !view.needs_redraw(),
        "unchanged settings invalidated the chart"
    );
    Ok(())
}

#[test]
fn chart_crosshair_renders_by_mode_lines_and_labels() -> TestResult {
    let mut view = view()?;
    view.build_frame(0.0, &MonoMeasurer);
    let pos = main_pane_center(&view)?;

    pointer_move(&mut view, pos);
    view.build_frame(0.0, &MonoMeasurer);
    assert!(overlay_lines(&view).is_empty());
    assert_eq!(overlay_label_runs(&view), 0);

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Follow,
        ..CursorSettings::default()
    });
    pointer_move(
        &mut view,
        PointCss {
            x: pos.x + 1.0,
            y: pos.y + 1.0,
        },
    );
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(overlay_lines(&view).len(), 2);
    assert!(
        overlay_label_runs(&view) > 0,
        "crosshair labels did not render"
    );

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Follow,
        labels: false,
        ..CursorSettings::default()
    });
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(overlay_lines(&view).len(), 2);
    assert_eq!(overlay_label_runs(&view), 0);

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Follow,
        lines: CursorLines::Horizontal,
        labels: false,
        ..CursorSettings::default()
    });
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(overlay_lines(&view).len(), 1);

    view.set_cursor_settings(CursorSettings {
        mode: CursorMode::Magnet,
        labels: false,
        ..CursorSettings::default()
    });
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(overlay_lines(&view).len(), 2);
    Ok(())
}
