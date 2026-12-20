// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Panel render tests: search field, header clicks, eye marker and smoke runs.

use eframe::egui;
use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::TableColumns;

use super::support::{
    count_strokes, frame, pointer, rendered_text, table, two_column_table, wide_table,
};
use crate::table::style::eye_color;
use crate::table::{TableAction, TableFilter, TableState, TableView, show};
use crate::theme;

#[test]
fn search_box_shows_the_core_query() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = two_column_table();
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let columns = TableColumns::all_visible(data.columns.len());
    let mut query = "open high".to_string();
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
            &data,
            0,
            &mut query,
            &mut filter,
            &columns,
            &mut state,
            TableView::default(),
        );
    });
    output.textures_delta.clear();
    assert!(rendered_text(&output).contains("open high"));
}

#[test]
fn clicking_a_header_hides_the_column() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = two_column_table();
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let pos = egui::pos2(20.0, theme::CHROME_HEIGHT + 15.0);

    // The first frame registers the header rects for hit-testing.
    frame(&ctx, &data, &mut filter, &mut state, vec![]);
    frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
    );
    let action = frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![pointer(pos, false)],
    );

    assert_eq!(action, Some(TableAction::Hide(0)));
}

#[test]
fn clicking_the_eye_does_not_hide_a_column_under_it() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = wide_table();
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    // The header row is wide enough that a cell sits under the eye strip.
    let pos = egui::pos2(590.0, theme::CHROME_HEIGHT + 15.0);

    frame(&ctx, &data, &mut filter, &mut state, vec![]);
    frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
    );
    let action = frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![pointer(pos, false)],
    );

    assert_eq!(action, None, "the eye covers the header it floats over");
}

#[test]
fn eye_colour_tracks_open_and_hidden_state() {
    assert_eq!(
        eye_color(true, true),
        theme::color(GRUVBOX_DARK.focus),
        "an open menu wins over the hidden-column marker"
    );
    assert_eq!(eye_color(true, false), theme::color(GRUVBOX_DARK.focus));
    assert_eq!(
        eye_color(false, true),
        theme::color(GRUVBOX_DARK.warn),
        "hidden columns use the changed-state colour"
    );
    assert_eq!(
        eye_color(false, false),
        theme::color(GRUVBOX_DARK.text_primary),
        "an idle eye matches the primary text"
    );
}

#[test]
fn row_numbers_toggle_does_not_touch_the_eye_colour() {
    // The eye tracks `TableColumns` only; the gutter lives in the core.
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = two_column_table();
    let mut columns = TableColumns::all_visible(data.columns.len());
    columns.hide(1);
    let warn = theme::color(GRUVBOX_DARK.warn);
    let render = |numbers: bool| {
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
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
                &data,
                0,
                &mut String::new(),
                &mut filter,
                &columns,
                &mut state,
                TableView {
                    numbers,
                    ..TableView::default()
                },
            );
        });
        output.textures_delta.clear();
        count_strokes(&output, warn)
    };
    let off = render(false);
    assert!(off > 0, "a hidden column paints the eye with `warn`");
    assert_eq!(render(true), off, "the gutter must not recolour the eye");
}

#[test]
fn render_smoke_draws_rows() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(10);
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let columns = TableColumns::all_visible(data.columns.len());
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
            &data,
            0,
            &mut String::new(),
            &mut filter,
            &columns,
            &mut state,
            TableView {
                keys: true,
                ..TableView::default()
            },
        );
    });
    output.textures_delta.clear();
    let text = rendered_text(&output);
    // A body cell must render; a ScrollArea id clash would replace the rows
    // with egui's "Second use of ScrollArea" debug overlay.
    assert!(text.contains("v3"), "table body did not render: {text:?}");
    assert!(
        !text.contains("Second use"),
        "ScrollArea id clash: {text:?}"
    );
}

#[test]
fn empty_table_renders_the_placeholder_label() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = vvv_core::TableData::default();
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let columns = TableColumns::all_visible(0);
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
            &data,
            0,
            &mut String::new(),
            &mut filter,
            &columns,
            &mut state,
            TableView::default(),
        );
    });
    output.textures_delta.clear();
    let text = rendered_text(&output);
    assert!(
        text.contains(crate::table::EMPTY_LABEL),
        "empty table did not render the placeholder: {text:?}"
    );
}

#[test]
fn large_table_is_virtualized() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(100_000);
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let columns = TableColumns::all_visible(data.columns.len());
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400.0, 600.0),
        )),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        show(
            ui,
            &data,
            0,
            &mut String::new(),
            &mut filter,
            &columns,
            &mut state,
            TableView {
                keys: true,
                ..TableView::default()
            },
        );
    });
    output.textures_delta.clear();
    assert!(
        output.shapes.len() < 1000,
        "large table was not virtualized: {} shapes",
        output.shapes.len()
    );
}
