// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared fixtures, render harnesses and shape walkers for the table tests.

use eframe::egui;
use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::{TableColumns, TableData};

use crate::table::menu::columns_menu;
use crate::table::{TableAction, TableFilter, TableState, TableView, show};
use crate::theme;

pub(super) fn table(rows: usize) -> TableData {
    TableData::new(
        vec!["x".to_string(), "y".to_string(), "z".to_string()],
        (0..rows)
            .map(|index| {
                vec![
                    format!("{index}"),
                    format!("{}", index * 2),
                    format!("v{index}"),
                ]
            })
            .collect(),
        Some(0),
        vec![1],
    )
}

pub(super) fn wide_table() -> TableData {
    TableData::new(
        (0..30).map(|index| format!("col{index}")).collect(),
        vec![(0..30).map(|index| index.to_string()).collect()],
        Some(0),
        vec![1],
    )
}

pub(super) fn positions_for(
    ctx: &egui::Context,
    data: &TableData,
    filter: &mut TableFilter,
    columns: &TableColumns,
    state: &mut TableState,
) -> Vec<(f32, f32, String)> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(600.0, 400.0),
        )),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        show(
            ui,
            data,
            0,
            &mut String::new(),
            filter,
            columns,
            state,
            TableView::default(),
        );
    });
    output.textures_delta.clear();
    label_positions(&output)
}

pub(super) fn columns_menu_frame(
    ctx: &egui::Context,
    columns: &TableColumns,
    names: &[String],
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<TableAction>) {
    columns_menu_frame_numbers(ctx, columns, names, false, events)
}

pub(super) fn columns_menu_frame_numbers(
    ctx: &egui::Context,
    columns: &TableColumns,
    names: &[String],
    numbers: bool,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<TableAction>) {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(300.0, 300.0),
        )),
        events,
        ..egui::RawInput::default()
    };
    let mut action = None;
    let mut output = ctx.run_ui(raw, |ui| {
        action = columns_menu(ui, columns, names, numbers);
    });
    output.textures_delta.clear();
    (output, action)
}

pub(super) fn walk_shapes(shape: &egui::Shape, visit: &mut dyn FnMut(&egui::Shape)) {
    visit(shape);
    if let egui::Shape::Vec(inner) = shape {
        for shape in inner {
            walk_shapes(shape, visit);
        }
    }
}

pub(super) fn text_rects(output: &egui::FullOutput) -> Vec<(egui::Rect, String)> {
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::Text(text) = shape {
                out.push((
                    egui::Rect::from_min_size(text.pos, text.galley.size()),
                    text.galley.text().to_owned(),
                ));
            }
        });
    }
    out
}

pub(super) fn count_rects_narrower_than(output: &egui::FullOutput, width: f32) -> usize {
    let mut count = 0;
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::Rect(rect) = shape
                && rect.rect.width() < width
            {
                count += 1;
            }
        });
    }
    count
}

pub(super) fn count_segments(output: &egui::FullOutput, color: egui::Color32) -> usize {
    let mut count = 0;
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::LineSegment { stroke, .. } = shape
                && stroke.color == color
            {
                count += 1;
            }
        });
    }
    count
}

/// Paths and circles stroked in `color` (the eye icon uses both).
pub(super) fn count_strokes(output: &egui::FullOutput, color: egui::Color32) -> usize {
    let mut count = 0;
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| match shape {
            egui::Shape::Path(path) if matches!(path.stroke.color, egui::epaint::ColorMode::Solid(c) if c == color) =>
            {
                count += 1;
            }
            egui::Shape::Circle(circle) if circle.stroke.color == color => count += 1,
            _ => {}
        });
    }
    count
}

pub(super) fn rects(output: &egui::FullOutput) -> Vec<egui::Rect> {
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::Rect(rect) = shape {
                out.push(rect.rect);
            }
        });
    }
    out
}

pub(super) fn focus_ring(output: &egui::FullOutput) -> Option<egui::Rect> {
    let color = theme::color(GRUVBOX_DARK.focus);
    let mut ring = None;
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::Rect(rect) = shape
                && rect.stroke.color == color
                && rect.stroke.width > 0.0
            {
                ring = Some(rect.rect);
            }
        });
    }
    ring
}

pub(super) fn divider_ys(output: &egui::FullOutput) -> Vec<f32> {
    let color = theme::color(GRUVBOX_DARK.border_subtle);
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk_shapes(&clipped.shape, &mut |shape| {
            if let egui::Shape::LineSegment { points, stroke } = shape
                && stroke.color == color
                && (points[0].y - points[1].y).abs() < 0.1
            {
                out.push(points[0].y);
            }
        });
    }
    out
}

pub(super) fn two_column_table() -> TableData {
    TableData::new(
        vec!["alpha".to_string(), "beta".to_string()],
        vec![
            vec!["aaa".to_string(), "111".to_string()],
            vec!["aaaa".to_string(), "-2.5".to_string()],
        ],
        Some(0),
        vec![0],
    )
}

pub(super) fn label_positions(output: &egui::FullOutput) -> Vec<(f32, f32, String)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(f32, f32, String)>) {
        match shape {
            egui::Shape::Text(text) => out.push((
                text.pos.x,
                text.pos.x + text.galley.size().x,
                text.galley.text().to_owned(),
            )),
            egui::Shape::Vec(inner) => {
                for shape in inner {
                    walk(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

pub(super) fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

pub(super) fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

pub(super) fn frame(
    ctx: &egui::Context,
    data: &TableData,
    filter: &mut TableFilter,
    state: &mut TableState,
    events: Vec<egui::Event>,
) -> Option<TableAction> {
    frame_query(ctx, data, "", filter, state, events)
}

pub(super) fn frame_query(
    ctx: &egui::Context,
    data: &TableData,
    query: &str,
    filter: &mut TableFilter,
    state: &mut TableState,
    events: Vec<egui::Event>,
) -> Option<TableAction> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(600.0, 400.0),
        )),
        events,
        ..egui::RawInput::default()
    };
    let columns = TableColumns::all_visible(data.columns.len());
    let mut query = query.to_string();
    let mut action = None;
    let mut output = ctx.run_ui(raw, |ui| {
        action = show(
            ui,
            data,
            0,
            &mut query,
            filter,
            &columns,
            state,
            TableView {
                keys: true,
                ..TableView::default()
            },
        );
    });
    output.textures_delta.clear();
    action
}

pub(super) fn frame_output(
    ctx: &egui::Context,
    data: &TableData,
    filter: &mut TableFilter,
    columns: &TableColumns,
    state: &mut TableState,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(600.0, 400.0),
        )),
        events,
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        show(
            ui,
            data,
            0,
            &mut String::new(),
            filter,
            columns,
            state,
            TableView {
                keys: true,
                ..TableView::default()
            },
        );
    });
    output.textures_delta.clear();
    output
}

pub(super) fn rendered_text(output: &egui::FullOutput) -> String {
    fn walk_shape(shape: &egui::Shape, text: &mut String) {
        match shape {
            egui::Shape::Text(text_shape) => {
                text.push_str(text_shape.galley.text());
                text.push('\n');
            }
            egui::Shape::Vec(inner) => {
                for shape in inner {
                    walk_shape(shape, text);
                }
            }
            _ => {}
        }
    }
    let mut text = String::new();
    for clipped in &output.shapes {
        walk_shape(&clipped.shape, &mut text);
    }
    text
}
