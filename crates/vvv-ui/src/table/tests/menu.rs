// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Column-visibility dropdown tests.

use eframe::egui;
use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::TableColumns;

use super::support::{
    columns_menu_frame, columns_menu_frame_numbers, count_rects_narrower_than, count_segments,
    divider_ys, pointer, rects, rendered_text, text_rects,
};
use crate::table::TableAction;
use crate::table::menu::columns_menu;
use crate::table::style::{
    MENU_CHECK_GAP, MENU_CHECK_INSET_X, MENU_CHECK_SIZE, MENU_CONTENT_WIDTH, MENU_LIST_PAD_Y,
    MENU_ROW_GUTTER_X, MENU_ROW_HEIGHT, MENU_ROW_INSET_X, MENU_SECTION_GAP, MENU_WIDTH,
};
use crate::theme;

#[test]
fn dropdown_lists_every_column_and_toggles_it() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string()];
    let mut columns = TableColumns::all_visible(names.len());
    columns.hide(1);

    let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let text = rendered_text(&output);
    for expected in ["alpha", "beta", "Show all"] {
        assert!(text.contains(expected), "{expected} missing: {text:?}");
    }

    // Click the first row's checkbox.
    let pos = text_rects(&output)
        .into_iter()
        .find(|(_, label)| label == "alpha")
        .expect("first row not rendered")
        .0
        .center();
    columns_menu_frame(
        &ctx,
        &columns,
        &names,
        vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
    );
    let (_, action) = columns_menu_frame(&ctx, &columns, &names, vec![pointer(pos, false)]);
    assert_eq!(action, Some(TableAction::Toggle(0)));
    if let Some(TableAction::Toggle(index)) = action {
        columns.toggle(index);
    }
    assert!(!columns.is_visible(0), "the row hid the first column");
    assert!(!columns.is_visible(1), "other rows are untouched");
}

#[test]
fn sections_share_one_vertical_rhythm() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let texts = text_rects(&output);
    let center = |label: &str| {
        texts.iter().find(|(_, text)| text == label).map_or_else(
            || panic!("{label} not rendered"),
            |(rect, _)| rect.center().y,
        )
    };
    let header = ctx.fonts_mut(|fonts| fonts.row_height(&theme::tag_font()));
    let gap_to_row = header * 0.5 + MENU_SECTION_GAP + MENU_ROW_HEIGHT * 0.5;

    let columns = center("Columns");
    assert!(
        (columns - (MENU_SECTION_GAP + header * 0.5)).abs() < 0.5,
        "the first header must not stick to the top edge"
    );
    assert!(
        (center("alpha") - columns - gap_to_row).abs() < 0.5,
        "the gap above and below a header must match"
    );
    assert!(
        (center("Numbers") - center("Rows") - gap_to_row).abs() < 0.5,
        "the Rows section follows the same rhythm"
    );

    let dividers = divider_ys(&output);
    assert_eq!(dividers.len(), 2, "one divider per section edge");
    let list_bottom = MENU_SECTION_GAP
        + header
        + MENU_SECTION_GAP
        + names.len() as f32 * MENU_ROW_HEIGHT
        + MENU_LIST_PAD_Y;
    assert!(
        (dividers[0] - list_bottom).abs() < 0.5,
        "the column list keeps its bottom padding before the divider"
    );
    let rows_bottom =
        MENU_SECTION_GAP + header + MENU_SECTION_GAP + MENU_ROW_HEIGHT + MENU_LIST_PAD_Y;
    assert!(
        (dividers[1] - dividers[0] - rows_bottom).abs() < 0.5,
        "the Rows section keeps the same bottom padding"
    );
}

#[test]
fn row_hover_plate_is_inset_from_the_menu_edges() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (layout, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let pos = text_rects(&layout)
        .into_iter()
        .find(|(_, label)| label == "alpha")
        .expect("first row not rendered")
        .0
        .center();
    let (output, _) =
        columns_menu_frame(&ctx, &columns, &names, vec![egui::Event::PointerMoved(pos)]);
    let expected_width = MENU_CONTENT_WIDTH - 2.0 * MENU_ROW_GUTTER_X;
    assert!(
        rects(&output).iter().any(|rect| {
            (rect.width() - expected_width).abs() < 0.5
                && (rect.left() - MENU_ROW_GUTTER_X).abs() < 0.5
        }),
        "hover plate must lift off both side edges"
    );
}

#[test]
fn columns_menu_has_a_fixed_202_px_width() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(300.0, 300.0),
        )),
        ..egui::RawInput::default()
    };
    let mut content_width = 0.0;
    let mut output = ctx.run_ui(raw, |ui| {
        columns_menu(ui, &columns, &names, false);
        content_width = ui.min_rect().width();
    });
    output.textures_delta.clear();
    assert_eq!(content_width, MENU_CONTENT_WIDTH);
    assert_eq!(MENU_WIDTH, 202.0, "200 content plus two 1 px borders");
}

#[test]
fn check_is_drawn_only_for_visible_columns() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()];
    let mut columns = TableColumns::all_visible(names.len());
    columns.hide(1);
    let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let check_segments = count_segments(&output, theme::color(GRUVBOX_DARK.focus));
    assert_eq!(
        check_segments,
        2 * 2,
        "one two-segment check per visible column, none for the hidden one"
    );
}

#[test]
fn rows_have_no_standard_checkbox() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    assert_eq!(
        count_rects_narrower_than(&output, 30.0),
        0,
        "a stock checkbox would paint a small square"
    );
}

#[test]
fn clicking_anywhere_in_a_row_toggles_it() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (layout, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let pos = text_rects(&layout)
        .into_iter()
        .find(|(_, label)| label == "alpha")
        .expect("first row not rendered")
        .0
        .center();
    columns_menu_frame(&ctx, &columns, &names, vec![]);
    columns_menu_frame(
        &ctx,
        &columns,
        &names,
        vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
    );
    let (_, action) = columns_menu_frame(&ctx, &columns, &names, vec![pointer(pos, false)]);
    assert_eq!(action, Some(TableAction::Toggle(0)));
}

#[test]
fn long_column_name_is_truncated_with_an_ellipsis() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let long = "a".repeat(80);
    let names = vec![long.clone()];
    let columns = TableColumns::all_visible(names.len());
    let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let text = rendered_text(&output);
    assert!(text.contains('…'), "truncation marker missing: {text:?}");
    assert!(!text.contains(&long), "the full name must not fit");
    let max = MENU_CONTENT_WIDTH
        - MENU_ROW_INSET_X
        - MENU_CHECK_INSET_X
        - MENU_CHECK_SIZE
        - MENU_CHECK_GAP;
    let truncated = text_rects(&output)
        .into_iter()
        .find(|(_, label)| label.contains('…'))
        .expect("truncated label not rendered");
    assert!(truncated.0.width() <= max + 0.5);
}

#[test]
fn row_numbers_toggle_has_its_own_menu_row() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (output, _) = columns_menu_frame_numbers(&ctx, &columns, &names, false, vec![]);
    let text = rendered_text(&output);
    for expected in ["Columns", "Rows", "Numbers"] {
        assert!(text.contains(expected), "{expected} missing: {text:?}");
    }
    let pos = text_rects(&output)
        .into_iter()
        .find(|(_, label)| label == "Numbers")
        .expect("row-number row not rendered")
        .0
        .center();
    columns_menu_frame_numbers(
        &ctx,
        &columns,
        &names,
        false,
        vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
    );
    let (_, action) =
        columns_menu_frame_numbers(&ctx, &columns, &names, false, vec![pointer(pos, false)]);
    assert_eq!(action, Some(TableAction::ToggleNumbers));
}

#[test]
fn row_numbers_check_follows_the_flag() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (off, _) = columns_menu_frame_numbers(&ctx, &columns, &names, false, vec![]);
    let (on, _) = columns_menu_frame_numbers(&ctx, &columns, &names, true, vec![]);
    let focus = theme::color(GRUVBOX_DARK.focus);
    assert_eq!(count_segments(&off, focus), 2, "only the alpha check");
    assert_eq!(
        count_segments(&on, focus),
        4,
        "the gutter adds one two-segment check"
    );
}

#[test]
fn show_all_click_returns_show_all() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let pos = text_rects(&output)
        .into_iter()
        .find(|(_, label)| label == "Show all")
        .expect("footer button not rendered")
        .0
        .center();
    columns_menu_frame(
        &ctx,
        &columns,
        &names,
        vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
    );
    let (_, action) = columns_menu_frame(&ctx, &columns, &names, vec![pointer(pos, false)]);
    assert_eq!(action, Some(TableAction::ShowAll));
}

#[test]
fn row_hover_does_not_move_content() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (plain, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let pos = text_rects(&plain)
        .into_iter()
        .find(|(_, label)| label == "alpha")
        .expect("first row not rendered")
        .0
        .center();
    let (hovered, _) =
        columns_menu_frame(&ctx, &columns, &names, vec![egui::Event::PointerMoved(pos)]);
    assert_eq!(text_rects(&plain), text_rects(&hovered));
}

#[test]
fn columns_menu_render_smoke_draws_names_and_footer() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let names = vec!["alpha".to_string(), "beta".to_string()];
    let columns = TableColumns::all_visible(names.len());
    let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
    let text = rendered_text(&output);
    for expected in ["Columns", "Rows", "Numbers", "alpha", "beta", "Show all"] {
        assert!(text.contains(expected), "{expected} missing: {text:?}");
    }
    assert!(
        !text.contains("Second use"),
        "ScrollArea id clash: {text:?}"
    );
}
