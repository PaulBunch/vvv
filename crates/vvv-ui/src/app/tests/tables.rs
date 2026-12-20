// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Table-view layout, focus, cache and lifecycle tests.

use eframe::egui;

use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::{KeyboardFocus, ViewId, ViewKind};

use crate::app::VvvApp;
use crate::app::render::view_rects;
use crate::theme;

use super::support::{quote, test_app};

fn screen_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))
}

fn raw(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(screen_rect()),
        events,
        ..egui::RawInput::default()
    }
}

fn frame(app: &mut VvvApp, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    let mut output = ctx.run_ui(raw(events), |ui| app.chart_panel(ui));
    output.textures_delta.clear();
    output
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn walk(shape: &egui::Shape, visit: &mut dyn FnMut(&egui::Shape)) {
    visit(shape);
    if let egui::Shape::Vec(inner) = shape {
        for shape in inner {
            walk(shape, visit);
        }
    }
}

fn texts(output: &egui::FullOutput) -> Vec<(egui::Pos2, String)> {
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut |shape| {
            if let egui::Shape::Text(text) = shape {
                out.push((text.pos, text.galley.text().to_owned()));
            }
        });
    }
    out
}

fn rects_for(app: &VvvApp) -> Vec<(ViewId, egui::Rect)> {
    view_rects(&app.core, screen_rect())
}

fn series_fixture() -> String {
    format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"))
}

fn ohlc_fixture() -> String {
    format!(
        "{}/../vvv-core/tests/fixtures/ohlc.csv",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn table_view_renders_in_its_layout_cell_beside_a_chart() {
    let mut app = test_app();
    let series = series_fixture();
    app.run_line(&format!("open {} x=x y=y", quote(&series)));
    let chart = app.core.focus_path().view.expect("chart view");
    app.run_line(&format!("open {} place=new split=right", quote(&series)));
    let table = app.core.focus_path().view.expect("table view");
    assert_eq!(app.core.view_kind_for(table), Some(ViewKind::Table));

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let output = frame(&mut app, &ctx, Vec::new());

    let rects = rects_for(&app);
    assert_eq!(rects.len(), 2);
    let chart_rect = rects
        .iter()
        .find(|(view, _)| *view == chart)
        .map(|(_, rect)| *rect)
        .expect("chart rect");
    let table_rect = rects
        .iter()
        .find(|(view, _)| *view == table)
        .map(|(_, rect)| *rect)
        .expect("table rect");
    assert!(chart_rect.right() <= table_rect.left());
    assert!((table_rect.left() - chart_rect.right() - vvv_core::VIEW_SEPARATOR_CSS).abs() < 0.01);
    assert!((chart_rect.height() - table_rect.height()).abs() < 0.01);
    assert!(table_rect.right() <= screen_rect().right() + 0.01);

    assert!(app.surfaces.contains_key(&chart));
    assert!(
        !app.surfaces.contains_key(&table),
        "table view must not own a chart surface"
    );
    assert!(
        app.table_states
            .get(&table)
            .is_some_and(|state| state.focused)
    );
    assert!(app.table_filters.contains_key(&table));

    let raised = theme::color(GRUVBOX_DARK.raised);
    let painted = output.shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Rect(rect)
            if rect.fill == raised
                && rect.rect.contains(table_rect.center())
                && rect.rect.width() <= table_rect.width() + 0.5)
    });
    assert!(painted, "table cell background was not painted in its rect");

    let labels = texts(&output);
    for header in ["x", "y"] {
        assert!(
            labels
                .iter()
                .any(|(pos, text)| text == header && table_rect.contains(*pos)),
            "missing table header `{header}` in the table cell"
        );
    }
    assert!(
        !labels.iter().any(|(_, text)| text.contains("Empty")),
        "table view must not show the chart empty hint"
    );
}

#[test]
fn multiple_table_views_keep_independent_state_and_caches() {
    let mut app = test_app();
    let series = series_fixture();
    let ohlc = ohlc_fixture();
    app.run_line(&format!("open {}", quote(&series)));
    let first = app.core.focus_path().view.expect("first table");
    app.run_line(&format!("open {} place=new split=right", quote(&ohlc)));
    let second = app.core.focus_path().view.expect("second table");
    assert_ne!(first, second);

    app.run_line(&format!(
        "table view={} search=2 hide=y numbers=false pad=4",
        first.get()
    ));
    app.run_line(&format!(
        "table view={} search=2024 hide=volume",
        second.get()
    ));
    assert_eq!(app.core.focus_path().view, Some(second));

    let first_state = app.core.view_table_for(first).expect("first state");
    assert_eq!(first_state.dataset.get(), 1);
    assert_eq!(first_state.search, "2");
    assert_eq!(first_state.columns.visible(), [true, false]);
    assert!(!first_state.row_numbers);
    assert_eq!(first_state.pad, Some(4));
    let second_state = app.core.view_table_for(second).expect("second state");
    assert_eq!(second_state.dataset.get(), 2);
    assert_eq!(second_state.search, "2024");
    assert_eq!(
        second_state.columns.visible(),
        [true, true, true, true, true, false]
    );
    assert!(second_state.row_numbers);
    assert_eq!(second_state.pad, None);

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let output = frame(&mut app, &ctx, Vec::new());
    let labels = texts(&output);
    let rendered: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
    assert!(rendered.contains(&"x"), "{rendered:?}");
    assert!(!rendered.contains(&"y"), "first table hid column y");
    assert!(rendered.contains(&"time"), "{rendered:?}");
    assert!(rendered.contains(&"open"), "{rendered:?}");
    assert!(!rendered.contains(&"volume"), "second table hid volume");
    assert!(
        !rendered.iter().any(|text| text.contains("Second use")),
        "table scroll ids collided across views"
    );

    let first_filter = app.table_filters.get(&first).expect("first filter");
    assert_eq!(first_filter.matched().len(), 1);
    let second_filter = app.table_filters.get(&second).expect("second filter");
    assert_eq!(second_filter.matched().len(), 6);

    if let Some(state) = app.table_states.get_mut(&first) {
        state.selected = Some(2);
    }
    if let Some(state) = app.table_states.get_mut(&second) {
        state.selected = Some(0);
    }
    let rects = rects_for(&app);
    let (_, first_rect) = rects
        .iter()
        .find(|(view, _)| *view == first)
        .expect("first rect");
    let (_, second_rect) = rects
        .iter()
        .find(|(view, _)| *view == second)
        .expect("second rect");
    assert!(first_rect.left() < second_rect.left());
    assert_eq!(
        app.table_states
            .get(&first)
            .and_then(|state| state.selected),
        Some(2)
    );
    assert_eq!(
        app.table_states
            .get(&second)
            .and_then(|state| state.selected),
        Some(0)
    );
}

#[test]
fn clicking_table_view_focuses_it_and_chart_click_clears_table_focus() {
    let mut app = test_app();
    let series = series_fixture();
    app.run_line(&format!("open {} x=x y=y", quote(&series)));
    let chart = app.core.focus_path().view.expect("chart view");
    app.run_line(&format!("open {} place=new split=right", quote(&series)));
    let table = app.core.focus_path().view.expect("table view");
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Table);

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    frame(&mut app, &ctx, Vec::new());
    let rects = rects_for(&app);
    let chart_rect = rects
        .iter()
        .find(|(view, _)| *view == chart)
        .map(|(_, rect)| *rect)
        .expect("chart rect");
    let table_rect = rects
        .iter()
        .find(|(view, _)| *view == table)
        .map(|(_, rect)| *rect)
        .expect("table rect");

    let chart_pos = chart_rect.center();
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(chart_pos),
            button(chart_pos, true),
            button(chart_pos, false),
        ],
    );
    assert_eq!(app.core.focus_path().view, Some(chart));
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert!(
        app.table_states
            .get(&table)
            .is_none_or(|state| !state.focused),
        "chart click clears table focus"
    );

    let table_pos = egui::pos2(
        table_rect.center().x,
        table_rect.top() + 3.0 * theme::CHROME_HEIGHT,
    );
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(table_pos),
            button(table_pos, true),
        ],
    );
    assert_eq!(app.core.focus_path().view, Some(table));
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Table);
    assert!(
        app.table_states
            .get(&table)
            .is_some_and(|state| state.focused)
    );
    frame(&mut app, &ctx, vec![button(table_pos, false)]);
    if let Some(state) = app.table_states.get_mut(&table) {
        state.selected = None;
    }

    frame(&mut app, &ctx, vec![key(egui::Key::ArrowDown)]);
    assert_eq!(
        app.table_states
            .get(&table)
            .and_then(|state| state.selected),
        Some(0),
        "keyboard navigation works on the focused table view"
    );
    assert_eq!(app.core.focus_path().view, Some(table));
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Table);

    app.prompt.activate();
    app.core.enter_keyboard_focus(KeyboardFocus::CommandBar);
    frame(&mut app, &ctx, vec![key(egui::Key::ArrowDown)]);
    assert_eq!(
        app.table_states
            .get(&table)
            .and_then(|state| state.selected),
        Some(0),
        "prompt blocks table keyboard navigation"
    );
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::CommandBar);
}

#[test]
fn view_remove_removes_table_view_and_its_ui_caches() {
    let mut app = test_app();
    let series = series_fixture();
    app.run_line(&format!("open {}", quote(&series)));
    let view = app.core.focus_path().view.expect("table view");
    let listing = app
        .core
        .execute("view-list format=list")
        .expect("view-list");
    assert!(
        listing.message.contains("type=table"),
        "{}",
        listing.message
    );

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    frame(&mut app, &ctx, Vec::new());
    assert!(app.table_filters.contains_key(&view));
    assert!(app.table_states.contains_key(&view));

    app.run_line("view-remove confirm=true");
    assert_eq!(app.core.view_ids().count(), 0);
    assert!(app.core.view_table_for(view).is_none());
    frame(&mut app, &ctx, Vec::new());
    assert!(app.table_filters.is_empty(), "closed table filter cache");
    assert!(app.table_states.is_empty(), "closed table state cache");
    assert!(app.surfaces.is_empty(), "closed table surface");
}

#[test]
fn dataset_only_open_creates_a_focused_table_view_that_renders() {
    let mut app = test_app();
    let series = series_fixture();
    app.run_line(&format!("open {}", quote(&series)));
    let view = app.core.focus_path().view.expect("table view");
    assert_eq!(app.core.view_kind_for(view), Some(ViewKind::Table));
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Table);
    assert_eq!(app.core.focus_coordinates(), format!("v:{}", view.get()));

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let output = frame(&mut app, &ctx, Vec::new());
    assert!(
        app.table_states
            .get(&view)
            .is_some_and(|state| state.focused)
    );
    let labels = texts(&output);
    let rendered: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
    assert!(rendered.contains(&"x"), "{rendered:?}");
    assert!(rendered.contains(&"y"), "{rendered:?}");
}

#[test]
fn table_only_layout_separator_drag_resizes_and_keeps_focus() {
    let mut app = test_app();
    let series = series_fixture();
    let ohlc = ohlc_fixture();
    app.run_line(&format!("open {}", quote(&series)));
    let first = app.core.focus_path().view.expect("first table");
    app.run_line(&format!("open {} place=new split=right", quote(&ohlc)));
    let second = app.core.focus_path().view.expect("second table");

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    frame(&mut app, &ctx, Vec::new());
    let rects = rects_for(&app);
    let first_rect = rects
        .iter()
        .find(|(view, _)| *view == first)
        .map(|(_, rect)| *rect)
        .expect("first rect");
    let before = app.core.view_ratio_for(first).expect("ratio");
    let separator = egui::pos2(first_rect.right() + 0.5, first_rect.center().y);
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(separator),
            button(separator, true),
        ],
    );
    assert!(app.separator_drag.is_some());
    let target_x = first_rect.right() - 120.0;
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(egui::pos2(
            target_x,
            first_rect.center().y,
        ))],
    );
    let after = app.core.view_ratio_for(first).expect("ratio");
    assert!(after < before, "ratio {before} -> {after}");
    assert_eq!(app.core.focus_path().view, Some(second));
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Table);
    frame(
        &mut app,
        &ctx,
        vec![button(egui::pos2(target_x, first_rect.center().y), false)],
    );
    assert!(app.separator_drag.is_none());
}
