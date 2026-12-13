// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Column-width, padding and gutter geometry tests.

use eframe::egui;
use vvv_core::TableColumns;

use super::support::{
    label_positions, positions_for, rects, rendered_text, table, text_rects, two_column_table,
};
use crate::table::nav::{column_width, last_column_width};
use crate::table::style::{CELL_PAD_X, TABLE_PAD_Y};
use crate::table::{TableFilter, TableState, TableView, show};
use crate::theme;

#[test]
fn hidden_columns_collapse_their_space() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(3);
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let mut columns = TableColumns::all_visible(data.columns.len());
    let left = |positions: &[(f32, f32, String)], label: &str| -> f32 {
        positions
            .iter()
            .find(|(_, _, text)| text == label)
            .map_or_else(|| panic!("{label} not rendered"), |(left, _, _)| *left)
    };

    let before = positions_for(&ctx, &data, &mut filter, &columns, &mut state);
    let (x, y) = (left(&before, "x"), left(&before, "y"));
    columns.hide(0);
    let after = positions_for(&ctx, &data, &mut filter, &columns, &mut state);

    assert!(
        !after.iter().any(|(_, _, text)| text == "x"),
        "a hidden header is not drawn"
    );
    assert_eq!(left(&after, "y"), x, "the neighbour takes x's place");
    assert!(
        ((left(&after, "z") - left(&after, "y")) - (y - x)).abs() < 0.5,
        "z keeps its width and moves up one slot"
    );
    assert!(
        (left(&after, "v0") - left(&after, "z")).abs() < 0.5,
        "body cells follow the collapsed header"
    );
}

#[test]
fn column_width_adds_the_configured_gap() {
    let advance = 7.0;
    assert_eq!(column_width(5, 2, advance), 49.0);
    assert_eq!(column_width(5, 3, advance), 56.0);
    assert_eq!(column_width(5, 0, advance), 42.0, "gap is at least one");
}

#[test]
fn header_and_body_share_a_column_left_edge() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = two_column_table();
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
            TableView::default(),
        );
    });
    output.textures_delta.clear();
    let positions = label_positions(&output);
    let edges = |text: &str| {
        positions
            .iter()
            .find(|(_, _, label)| label == text)
            .map_or_else(
                || panic!("{text} not rendered"),
                |(left, right, _)| (*left, *right),
            )
    };
    assert_eq!(
        edges("alpha").0,
        edges("aaa").0,
        "header and cell left edges"
    );
    assert!(
        (edges("111").0 - edges("beta").0).abs() < 0.5,
        "values are left-aligned like header names"
    );
    assert!((edges("-2.5").0 - edges("beta").0).abs() < 0.5);
}

#[test]
fn first_row_is_inset_below_the_header() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(3);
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
            TableView::default(),
        );
    });
    output.textures_delta.clear();
    let first_top = text_rects(&output)
        .into_iter()
        .find(|(_, text)| text == "v0")
        .expect("first body row not rendered")
        .0
        .top();
    let header_bottom = theme::CHROME_HEIGHT * 2.0;
    assert!(
        first_top >= header_bottom + TABLE_PAD_Y - 0.5,
        "the first row must sit below the inner top padding"
    );
    assert!(first_top < header_bottom + TABLE_PAD_Y + theme::ROW_UI);
}

#[test]
fn content_is_padded_by_two_character_cells() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = two_column_table();
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let columns = TableColumns::all_visible(data.columns.len());
    let positions = positions_for(&ctx, &data, &mut filter, &columns, &mut state);
    let alpha_left = positions
        .iter()
        .find(|(_, _, text)| text == "alpha")
        .expect("alpha header not rendered")
        .0;
    let font = egui::TextStyle::Monospace.resolve(&ctx.style_of(egui::Theme::Dark));
    let advance = ctx.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
    assert!(
        (alpha_left - (2.0 * advance + CELL_PAD_X)).abs() < 0.5,
        "first column starts after two character cells of padding"
    );
}

#[test]
fn last_visible_column_has_no_trailing_gap() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = two_column_table();
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let columns = TableColumns::all_visible(data.columns.len());
    // The first frame registers the header rects for hover.
    let positions = positions_for(&ctx, &data, &mut filter, &columns, &mut state);
    let beta_left = positions
        .iter()
        .find(|(_, _, text)| text == "beta")
        .expect("beta header not rendered")
        .0;
    let pos = egui::pos2(beta_left + 1.0, theme::CHROME_HEIGHT + 15.0);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(600.0, 400.0),
        )),
        events: vec![egui::Event::PointerMoved(pos)],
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
    let font = egui::TextStyle::Monospace.resolve(&ctx.style_of(egui::Theme::Dark));
    let advance = ctx.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
    let expected = last_column_width(data.columns[1].chars().count(), advance);
    assert!(
        rects(&output).iter().any(|rect| {
            (rect.top() - theme::CHROME_HEIGHT).abs() < 0.5
                && (rect.height() - theme::CHROME_HEIGHT).abs() < 0.5
                && (rect.width() - expected).abs() < 0.5
        }),
        "the last header hover must not include the inter-column gap"
    );
}

#[test]
fn row_numbers_render_a_gutter() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = two_column_table();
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
                numbers: true,
                ..TableView::default()
            },
        );
    });
    output.textures_delta.clear();
    let text = rendered_text(&output);
    for expected in ["1", "2"] {
        assert!(text.contains(expected), "{expected} missing: {text:?}");
    }
    assert!(!text.contains('#'), "service gutter has no label: {text:?}");

    // The gutter must not shift the header away from the body cells.
    let positions = label_positions(&output);
    let left = |text: &str| {
        positions
            .iter()
            .find(|(_, _, label)| label == text)
            .map_or_else(|| panic!("{text} not rendered"), |(x, _, _)| *x)
    };
    assert!(
        (left("alpha") - left("aaa")).abs() < 0.5,
        "gutter keeps columns aligned"
    );
}
