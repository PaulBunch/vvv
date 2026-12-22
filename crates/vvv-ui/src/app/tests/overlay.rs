// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Command-bar overlay tests: Level-1 window arithmetic and the Level-2 card.

use eframe::egui;

use vvv_core::KeyboardFocus;
use vvv_core::command::CommandSpec;

use crate::app::overlay::{
    arguments_text, candidate_columns, candidate_rows, first_candidate_column, level1_height,
    level2_area_id,
};
use crate::theme;

use super::support::{open_series_fixture, test_app};

#[test]
fn candidate_columns_fill_the_window_without_a_partial_column() {
    assert_eq!(candidate_columns(959.0), 3);
    assert_eq!(candidate_columns(1568.0), 5);
    assert_eq!(candidate_columns(1920.0), 6);
    assert_eq!(candidate_columns(2560.0), 8);
    assert_eq!(candidate_columns(320.0), 1);
}

#[test]
fn candidate_rows_balance_then_cap_at_ten() {
    assert_eq!(candidate_rows(3, 3), 1);
    assert_eq!(candidate_rows(14, 3), 5);
    assert_eq!(candidate_rows(30, 3), 10);
    assert_eq!(candidate_rows(31, 3), 10);
    assert_eq!(candidate_rows(100, 6), 10);
}

#[test]
fn candidate_window_scrolls_one_column_at_the_edge() {
    // Three visible columns of ten rows over a hundred candidates.
    assert_eq!(first_candidate_column(None, 10, 3, 100), 0);
    assert_eq!(first_candidate_column(Some(0), 10, 3, 100), 0);
    assert_eq!(first_candidate_column(Some(29), 10, 3, 100), 0);
    // Leaving the last visible column scrolls exactly one column right.
    assert_eq!(first_candidate_column(Some(30), 10, 3, 100), 1);
    assert_eq!(first_candidate_column(Some(49), 10, 3, 100), 2);
    // `Shift+Tab` mirrors the same window arithmetic.
    assert_eq!(first_candidate_column(Some(9), 10, 3, 100), 0);
    assert_eq!(first_candidate_column(Some(99), 10, 3, 100), 7);
    // Catalogs that fit in the first screen never scroll.
    assert_eq!(first_candidate_column(Some(13), 5, 3, 14), 0);
}

#[test]
fn level_2_area_id_changes_with_content_inputs() {
    let status = vvv_core::command::find("status").expect("status");
    let table = vvv_core::command::find("table").expect("table");
    let reason = Some("No annotations to clear");

    assert_ne!(
        level2_area_id(status, 400.0, None),
        level2_area_id(table, 400.0, None)
    );
    assert_ne!(
        level2_area_id(table, 400.0, None),
        level2_area_id(table, 400.0, reason)
    );
    assert_ne!(
        level2_area_id(table, 400.0, reason),
        level2_area_id(table, 500.0, reason)
    );
    assert_eq!(
        level2_area_id(table, 400.0, reason),
        level2_area_id(table, 400.0, reason)
    );
}

#[test]
fn level_2_card_grows_after_a_shorter_card() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    app.prompt.activate();

    let raw = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(420.0, 700.0),
        )),
        ..egui::RawInput::default()
    };
    let mut render = |input: &str| {
        app.prompt.set_input(input);
        let mut rect = None;
        // The first frame is `Area`'s sizing pass; read the visible one.
        for _ in 0..2 {
            let mut output = ctx.run_ui(raw(), |ui| {
                let ctx = ui.ctx().clone();
                rect = app.command_overlay(&ctx).1;
            });
            output.textures_delta.clear();
        }
        rect.expect("level 2 card")
    };

    let short = render("status");
    let long = render("open");
    assert!(
        long.height() > short.height(),
        "status: {}, open: {}",
        short.height(),
        long.height()
    );
}

#[test]
fn level_2_arguments_strip_the_command_name() {
    let vline = vvv_core::command::find("vline").expect("vline");
    assert_eq!(
        arguments_text(vline),
        Some("<x> [label=<text>] [axis=<id>] [view=<id>]")
    );

    let fit = vvv_core::command::find("fit").expect("fit");
    assert_eq!(
        arguments_text(fit),
        Some("[axes=<list>] [pane=<id>] [view=<id>]")
    );
}

#[test]
fn normal_level_2_cards_stay_under_the_scroll_cap() {
    let app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let raw = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(320.0, 700.0),
        )),
        ..egui::RawInput::default()
    };

    let mut tallest: f32 = 0.0;
    for spec in vvv_core::command::catalog() {
        let mut rect = egui::Rect::NOTHING;
        let mut output = ctx.run_ui(raw(), |ui| {
            ui.set_width(320.0);
            rect = app.level2_card(ui, spec, 320.0);
        });
        output.textures_delta.clear();
        tallest = tallest.max(rect.height());
    }

    assert!(tallest > 0.0);
    assert!(
        tallest <= theme::LEVEL2_MAX_HEIGHT,
        "tallest card: {tallest}"
    );
}

#[test]
fn status_card_uses_the_shared_line_height() {
    let app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let status = vvv_core::command::find("status").expect("status");
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };
    let mut rect = egui::Rect::NOTHING;
    let mut output = ctx.run_ui(raw, |ui| {
        ui.set_width(1000.0);
        rect = app.level2_card(ui, status, 1000.0);
    });
    output.textures_delta.clear();

    let expected = 2.0 * theme::LINE_UI + 2.0 * theme::LEVEL2_PADDING;
    assert!(
        (rect.height() - expected).abs() < 0.5,
        "height {} expected {expected}",
        rect.height()
    );
}

#[test]
fn level_2_wraps_and_caps_a_long_summary() {
    let app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);

    let summary: &'static str = Box::leak("word ".repeat(200).into_boxed_str());
    let spec = CommandSpec {
        name: "long",
        aliases: &[],
        syntax: "long [path]",
        summary,
        category: vvv_core::command::Category::DataSession,
        positionals: &[],
        options: &[],
        selectors: &[],
        target: vvv_core::command::TargetClass::Global,
        availability: vvv_core::command::Availability::Always,
        examples: &[],
    };
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };
    let mut rect = egui::Rect::NOTHING;
    let mut output = ctx.run_ui(raw, |ui| {
        ui.set_width(1000.0);
        rect = app.level2_card(ui, &spec, 1000.0);
    });
    output.textures_delta.clear();

    assert!((rect.width() - theme::LEVEL2_MAX_WIDTH).abs() < 0.5);
    assert!(
        (rect.height() - theme::LEVEL2_MAX_HEIGHT).abs() < 0.5,
        "card height: {}",
        rect.height()
    );
    assert!(
        rect.height() > 3.0 * theme::LINE_UI,
        "long summary did not wrap"
    );
}

#[test]
fn level_1_height_includes_vertical_padding() {
    let padding = 2.0 * theme::CANDIDATE_PADDING_Y;
    assert_eq!(level1_height(0, 1000.0), theme::ROW_UI + padding);
    assert_eq!(level1_height(3, 1000.0), theme::ROW_UI + padding);
    assert_eq!(level1_height(30, 1000.0), 8.0 * theme::ROW_UI + padding);
}

#[test]
fn level_1_rows_are_inset_from_the_popup_edges() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    app.prompt.activate();
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };

    let mut rect = egui::Rect::NOTHING;
    let mut output = ctx.run_ui(raw.clone(), |ui| {
        let ctx = ui.ctx().clone();
        rect = app.command_overlay(&ctx).0;
    });
    output.textures_delta.clear();
    let mut output = ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        rect = app.command_overlay(&ctx).0;
    });
    output.textures_delta.clear();

    let expected = level1_height(app.prompt.candidates().len(), rect.width());
    assert!(
        (rect.height() - expected).abs() < 0.5,
        "level 1 height {} expected {expected}",
        rect.height()
    );

    let mut text_rects = Vec::new();
    for clipped in &output.shapes {
        collect_text_rects(&clipped.shape, rect, &mut text_rects);
    }
    assert!(!text_rects.is_empty(), "no Level-1 text painted");
    let padding = theme::CANDIDATE_PADDING_Y;
    for text_rect in text_rects {
        assert!(
            text_rect.top() >= rect.top() + padding - 0.5
                && text_rect.bottom() <= rect.bottom() - padding + 0.5,
            "Level-1 text {text_rect:?} inside popup {rect:?} violates {padding}px padding"
        );
    }
}

fn collect_text_rects(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<egui::Rect>) {
    match shape {
        egui::Shape::Text(text) => {
            let rect = text.galley.rect.translate(text.pos.to_vec2());
            if clip.contains_rect(rect) {
                out.push(rect);
            }
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_text_rects(shape, clip, out);
            }
        }
        _ => {}
    }
}

#[test]
fn command_bar_renders_level_1_and_level_2() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    app.prompt.activate();
    let raw = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };

    let mut level_1_height = 0.0;
    let mut level_1 = ctx.run_ui(raw(), |ui| {
        let ctx = ui.ctx().clone();
        app.bottom_panel(ui, &ctx);
        level_1_height = app.command_overlay(&ctx).0.height();
    });
    level_1.textures_delta.clear();
    assert!(app.prompt.highlighted().is_none());

    app.prompt.cycle_next();
    assert!(app.prompt.highlighted().is_some());
    let mut level_2_height = 0.0;
    let mut level_2 = ctx.run_ui(raw(), |ui| {
        let ctx = ui.ctx().clone();
        app.bottom_panel(ui, &ctx);
        level_2_height = app.command_overlay(&ctx).0.height();
    });
    level_2.textures_delta.clear();
    assert_eq!(level_1_height, level_2_height);
}

fn escape_event() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn raw_input(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        events,
        ..egui::RawInput::default()
    }
}

fn run_overlay_frame(
    app: &mut crate::app::VvvApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> Option<egui::Rect> {
    let mut rect = None;
    let mut output = ctx.run_ui(raw_input(events), |ui| {
        app.handle_overlay_input(ui.ctx());
        rect = app.result_overlay(ui.ctx());
    });
    output.textures_delta.clear();
    rect
}

fn rendered_overlay_height(app: &mut crate::app::VvvApp, ctx: &egui::Context) -> f32 {
    let _ = run_overlay_frame(app, ctx, Vec::new());
    run_overlay_frame(app, ctx, Vec::new())
        .expect("result overlay")
        .height()
}

#[test]
fn multiline_result_opens_overlay_and_escape_closes_it() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let path = app.core.focus_snapshot();
    app.core.set_keyboard_focus(KeyboardFocus::Chart);
    app.run_line("status");
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Modal);
    assert_eq!(app.core.focus_snapshot(), path);
    assert!(
        app.result_overlay
            .as_deref()
            .is_some_and(|text| text.contains("\nfocus:")),
        "overlay: {:?}",
        app.result_overlay
    );

    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let _ = run_overlay_frame(&mut app, &ctx, Vec::new());
    let mut output = ctx.run_ui(raw_input(vec![escape_event()]), |ui| {
        let ctx = ui.ctx().clone();
        app.handle_overlay_input(&ctx);
    });
    output.textures_delta.clear();
    assert!(app.result_overlay.is_none());
    assert!(!app.overlay_active());
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);
}

#[test]
fn list_payload_opens_the_result_overlay() {
    let mut app = test_app();
    app.run_line("dataset-list");
    assert_eq!(app.result_overlay.as_deref(), Some("no datasets"));
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Modal);
    app.dismiss_overlay();
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);

    app.run_line("view-add");
    app.run_line("view-list");
    assert!(
        app.result_overlay
            .as_deref()
            .is_some_and(|text| text.contains("v:1 empty") && text.contains("(focused)")),
        "view-list overlay: {:?}",
        app.result_overlay
    );
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Modal);
    app.dismiss_overlay();
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    app.run_line("view-list format=list");
    assert!(
        app.result_overlay
            .as_deref()
            .is_some_and(|text| text.contains("type=empty") && text.contains("focused=true")),
        "flat view-list overlay: {:?}",
        app.result_overlay
    );
    app.dismiss_overlay();
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
}

#[test]
fn clear_annotations_waits_for_gui_confirmation_and_preserves_focus() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    app.core.set_keyboard_focus(KeyboardFocus::Chart);
    app.run_line("vline 1");
    let path = app.core.focus_snapshot();

    app.run_line("clear-annotations");
    assert_eq!(app.pending_confirm.as_deref(), Some("clear-annotations"));
    assert_eq!(app.core.annotations().len(), 1);
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Modal);
    assert_eq!(app.core.focus_snapshot(), path);

    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let mut output = ctx.run_ui(raw_input(Vec::new()), |ui| {
        let ctx = ui.ctx().clone();
        app.confirm_dialog(&ctx);
    });
    output.textures_delta.clear();
    let mut output = ctx.run_ui(raw_input(vec![escape_event()]), |ui| {
        let ctx = ui.ctx().clone();
        app.handle_overlay_input(&ctx);
    });
    output.textures_delta.clear();

    assert!(app.pending_confirm.is_none());
    assert_eq!(app.core.annotations().len(), 1);
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);

    app.run_line("clear-annotations");
    assert!(app.pending_confirm.is_some());
    app.accept_pending_confirm();
    assert!(app.pending_confirm.is_none());
    assert!(app.core.annotations().is_empty());
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);
    assert_eq!(app.status, "annotations cleared");
}

#[test]
fn overlay_closes_on_click_outside_but_keeps_inside_press() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    app.run_line("help");
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let rect = run_overlay_frame(&mut app, &ctx, Vec::new()).expect("overlay");
    let press = |pos: egui::Pos2| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_overlay_frame(&mut app, &ctx, vec![press(rect.center())]);
    assert!(
        app.result_overlay.is_some(),
        "inside press closed the overlay"
    );

    let outside = egui::pos2(rect.max.x + 20.0, rect.max.y + 20.0);
    let _ = run_overlay_frame(&mut app, &ctx, vec![press(outside)]);
    assert!(
        app.result_overlay.is_none(),
        "outside click kept the overlay"
    );
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
}

#[test]
fn overlay_keys_scroll_its_content() {
    let mut app = test_app();
    app.run_line("help");
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let _ = run_overlay_frame(&mut app, &ctx, Vec::new());
    let _ = run_overlay_frame(&mut app, &ctx, Vec::new());
    assert_eq!(app.result_scroll, 0.0);

    let _ = run_overlay_frame(&mut app, &ctx, vec![key_event(egui::Key::ArrowDown)]);
    assert!(app.result_scroll > 0.0, "scroll: {}", app.result_scroll);
    let after_down = app.result_scroll;

    let _ = run_overlay_frame(&mut app, &ctx, vec![key_event(egui::Key::PageDown)]);
    assert!(
        app.result_scroll > after_down,
        "scroll: {}",
        app.result_scroll
    );
    let after_page = app.result_scroll;

    let _ = run_overlay_frame(&mut app, &ctx, vec![key_event(egui::Key::ArrowUp)]);
    assert!(
        app.result_scroll < after_page,
        "scroll: {}",
        app.result_scroll
    );
    let after_up = app.result_scroll;

    let _ = run_overlay_frame(&mut app, &ctx, vec![key_event(egui::Key::PageUp)]);
    assert!(
        app.result_scroll < after_up,
        "scroll: {}",
        app.result_scroll
    );
}

#[test]
fn overlay_height_is_stable_and_capped() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);

    app.run_line("status");
    let first = rendered_overlay_height(&mut app, &ctx);
    app.dismiss_overlay();
    app.run_line("series-list");
    let _ = rendered_overlay_height(&mut app, &ctx);
    app.dismiss_overlay();
    app.run_line("status");
    let second = rendered_overlay_height(&mut app, &ctx);
    assert!(
        (first - second).abs() < 0.5,
        "status height changed: {first} vs {second}"
    );
    app.dismiss_overlay();

    app.run_line("help");
    let help = rendered_overlay_height(&mut app, &ctx);
    assert!(
        (help - theme::OVERLAY_MAX_HEIGHT).abs() < 0.5,
        "help height {help} expected {}",
        theme::OVERLAY_MAX_HEIGHT
    );
}

#[test]
fn overlay_scroll_stops_at_bottom_without_spring() {
    let mut app = test_app();
    app.run_line("help");
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let _ = run_overlay_frame(&mut app, &ctx, Vec::new());
    let _ = run_overlay_frame(&mut app, &ctx, Vec::new());
    assert!(app.result_max_scroll > 0.0);
    for _ in 0..20 {
        let _ = run_overlay_frame(&mut app, &ctx, vec![key_event(egui::Key::PageDown)]);
    }
    assert!(
        (app.result_scroll - app.result_max_scroll).abs() < 0.5,
        "scroll {} max {}",
        app.result_scroll,
        app.result_max_scroll
    );
    let bottom = app.result_scroll;
    for _ in 0..3 {
        let _ = run_overlay_frame(&mut app, &ctx, Vec::new());
    }
    assert!(
        (app.result_scroll - bottom).abs() < 0.5,
        "scroll sprang from {bottom} to {}",
        app.result_scroll
    );
    let _ = run_overlay_frame(&mut app, &ctx, vec![key_event(egui::Key::ArrowDown)]);
    assert!(
        (app.result_scroll - bottom).abs() < 0.5,
        "arrow down overscrolled to {}",
        app.result_scroll
    );
}

#[test]
fn confirm_dialog_uses_canonical_name_and_y_n_keys() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    app.core.set_keyboard_focus(KeyboardFocus::Chart);
    app.run_line("vline 1");
    let path = app.core.focus_snapshot();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let key_frame = |app: &mut crate::app::VvvApp, key: egui::Key| {
        let mut output = ctx.run_ui(raw_input(vec![key_event(key)]), |ui| {
            app.handle_overlay_input(ui.ctx());
        });
        output.textures_delta.clear();
    };

    app.run_line("ca");
    assert_eq!(app.pending_confirm.as_deref(), Some("clear-annotations"));
    key_frame(&mut app, egui::Key::N);
    assert!(app.pending_confirm.is_none());
    assert_eq!(app.core.annotations().len(), 1);
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);

    app.run_line("ca view=1");
    assert_eq!(
        app.pending_confirm.as_deref(),
        Some("clear-annotations view=1")
    );
    key_frame(&mut app, egui::Key::Y);
    assert!(app.pending_confirm.is_none());
    assert!(app.core.annotations().is_empty());
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);

    app.run_line("vline 2");
    app.run_line("ca");
    key_frame(&mut app, egui::Key::Enter);
    assert!(app.pending_confirm.is_some(), "Enter no longer confirms");
    assert_eq!(app.core.annotations().len(), 1);
    key_frame(&mut app, egui::Key::Y);
    assert!(app.core.annotations().is_empty());
}

#[test]
fn clear_annotations_unavailable_reports_reason_without_dialog() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    app.core.set_keyboard_focus(KeyboardFocus::Chart);
    let path = app.core.focus_snapshot();

    app.run_line("clear-annotations");
    assert!(app.pending_confirm.is_none());
    assert!(!app.overlay_active());
    assert_eq!(app.status, "clear-annotations: No annotations to clear");
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);

    app.run_line("ca");
    assert!(app.pending_confirm.is_none());
    assert_eq!(app.status, "clear-annotations: No annotations to clear");
}
