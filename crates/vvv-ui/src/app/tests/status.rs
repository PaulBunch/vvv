// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Status bar, clipboard and command-line editing tests.

use std::collections::BTreeMap;

use eframe::egui;

use vvv_core::{CoreState, KeyboardFocus, ViewKind};

use crate::app::VvvApp;
use crate::app::input::apply_line;
use crate::app::status::{
    command_input_id, context_text, copy_requested, dataset_name, display_status,
    focus_coordinates, middle_click_paste, status_clipboard_text, status_points, table_rows,
};

use super::support::{open_series_fixture, quote, test_app};

#[test]
fn focus_coordinates_are_compact_colon_tokens() {
    let core = CoreState::new();
    assert_eq!(focus_coordinates(&core), "");

    let mut core = CoreState::new();
    let mut status = String::new();
    open_series_fixture(&mut core, &mut status);
    assert_eq!(focus_coordinates(&core), "v:1");

    let mut ohlc = CoreState::new();
    let path = format!(
        "{}/../vvv-core/tests/fixtures/ohlc.csv",
        env!("CARGO_MANIFEST_DIR")
    );
    assert!(
        ohlc.execute(&format!(
            "open {} ohlc=open,high,low,close volume=volume",
            quote(&path)
        ))
        .is_ok()
    );
    assert_eq!(focus_coordinates(&ohlc), "v:1");
    assert!(ohlc.execute("series-style volume=pane").is_ok());
    assert_eq!(
        focus_coordinates(&ohlc),
        "v:1 p:1",
        "multiple panes expose the focused pane"
    );
    let view = ohlc.focus_path().view.expect("view");
    assert!(
        ohlc.set_view_active_pane(view, Some(vvv_core::VOLUME_PANE))
            .is_ok()
    );
    assert_eq!(focus_coordinates(&ohlc), "v:1 p:2");
}

#[test]
fn command_bar_keeps_the_focus_path_and_restores_keyboard_focus() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let path = app.core.focus_snapshot();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let raw = |events: Vec<egui::Event>| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        events,
        ..egui::RawInput::default()
    };
    let key = |key: egui::Key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };

    let mut output = ctx.run_ui(raw(vec![key(egui::Key::Colon)]), |ui| {
        app.handle_chart_input(ui.ctx());
    });
    output.textures_delta.clear();
    assert!(app.prompt.is_active());
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::CommandBar);
    assert_eq!(app.core.focus_snapshot(), path);

    let mut output = ctx.run_ui(raw(vec![key(egui::Key::Escape)]), |ui| {
        let ctx = ui.ctx().clone();
        app.bottom_panel(ui, &ctx);
    });
    output.textures_delta.clear();
    assert!(!app.prompt.is_active());
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);

    // Entering a line closes the bar and also restores keyboard focus.
    let mut output = ctx.run_ui(raw(vec![key(egui::Key::Colon)]), |ui| {
        app.handle_chart_input(ui.ctx());
    });
    output.textures_delta.clear();
    app.prompt.set_input("vline 1");
    let mut output = ctx.run_ui(raw(vec![key(egui::Key::Enter)]), |ui| {
        let ctx = ui.ctx().clone();
        app.bottom_panel(ui, &ctx);
    });
    output.textures_delta.clear();
    assert!(!app.prompt.is_active());
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.core.focus_snapshot(), path);
}

#[test]
fn context_text_summarises_core_state() {
    let core = CoreState::new();
    let text = context_text(&core);
    assert_eq!(text, "<none>");
    assert!(!text.contains("points"));
    assert!(!text.contains("annotations"));
}

#[test]
fn status_bar_shows_a_short_dataset_and_outcome() {
    let core = CoreState::new();
    assert_eq!(dataset_name(&core), "no dataset");
    assert_eq!(status_points(&core), None);
    assert_eq!(display_status("opened data/btc.csv"), "opened btc.csv");
    assert_eq!(
        display_status("opened data/series.csv: dataset 1 added; no view created"),
        "opened series.csv: dataset 1 added; no view created"
    );
    assert_eq!(
        display_status("opened data/series.csv: dataset 2 reused; no view created\nskipped 1"),
        "opened series.csv: dataset 2 reused; no view created"
    );
    assert_eq!(display_status("error: bad\nsecond"), "error: bad");
    assert_eq!(display_status(""), "");

    let mut dataset_only = CoreState::new();
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    assert!(
        dataset_only
            .execute(&format!("open {}", quote(&path)))
            .is_ok()
    );
    let view = dataset_only.focus_path().view.expect("table view");
    assert_eq!(dataset_only.view_kind_for(view), Some(ViewKind::Table));
    assert!(dataset_only.view_table_for(view).is_some());
    assert_eq!(dataset_name(&dataset_only), "series.csv");

    let mut annotated = CoreState::new();
    assert!(
        annotated
            .execute(&format!("open {} x=x y=y", quote(&path)))
            .is_ok()
    );
    assert!(annotated.execute("vline 1").is_ok());
    assert_eq!(annotated.annotations().len(), 1);
    assert!(
        status_points(&annotated).is_some_and(|points| points.ends_with(" pts")),
        "graphical view reports points"
    );
}

#[test]
fn table_rows_counts_matches_only_while_a_table_view_is_open() {
    let mut core = CoreState::new();
    let mut filters = BTreeMap::new();
    assert_eq!(table_rows(&core, &mut filters), None);

    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    let open = format!("open {}", quote(&path));
    assert!(core.execute(&open).is_ok());
    let view = core.focus_path().view.expect("table view");
    let total = core.table_data_for(view).expect("table data").rows.len();
    assert!(total > 0, "fixture filled no table rows");
    assert!(core.view_table_for(view).is_some());
    assert_eq!(
        table_rows(&core, &mut filters),
        Some(format!("{total}/{total} rows"))
    );
    let table_context = context_text(&core);
    assert!(
        table_context.contains(&format!("| rows {total}")),
        "{table_context}"
    );
    assert!(!table_context.contains("points"), "{table_context}");

    assert!(core.execute("view-remove confirm=true").is_ok());
    assert_eq!(table_rows(&core, &mut filters), None, "removed table view");
    assert!(core.execute(&open).is_ok());
    let view = core.focus_path().view.expect("table view");

    assert!(core.set_table_search_for(view, "no-such-cell"));
    assert_eq!(
        table_rows(&core, &mut filters),
        Some(format!("0/{total} rows"))
    );
    let filter = filters.get(&view).expect("table filter cache");
    assert!(filter.matched().is_empty());

    let series = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    assert!(
        core.execute(&format!("open {} x=x y=y place=new", quote(&series)))
            .is_ok()
    );
    assert_eq!(core.view_kind_for(view), Some(ViewKind::Table));
    assert_eq!(
        table_rows(&core, &mut filters),
        None,
        "a focused graphical view hides table rows"
    );
    let graph_context = context_text(&core);
    assert!(graph_context.contains(" | points "), "{graph_context}");
    assert!(!graph_context.contains("rows"), "{graph_context}");
    assert!(core.execute(&format!("view-focus {}", view.get())).is_ok());
    assert_eq!(
        table_rows(&core, &mut filters),
        Some(format!("0/{total} rows")),
        "focusing the table view restores its rows"
    );
}

#[test]
fn table_dataset_selector_switches_the_shown_dataset() {
    let mut core = CoreState::new();
    let series = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    assert!(
        core.execute(&format!("open {} x=x y=y", quote(&series)))
            .is_ok()
    );
    let plot = core.focus_path().view.expect("plot view");
    assert!(
        core.view_table_for(plot).is_none(),
        "visual open does not create a table view"
    );

    let ohlc = format!(
        "{}/../vvv-core/tests/fixtures/ohlc.csv",
        env!("CARGO_MANIFEST_DIR")
    );
    assert!(core.execute(&format!("open {}", quote(&ohlc))).is_ok());
    let table = core.focus_path().view.expect("table view");
    assert_eq!(core.view_kind_for(table), Some(ViewKind::Table));
    let state = core.view_table_for(table).expect("table state");
    let data = core.table_data_for(table).expect("table data");
    assert_eq!(data.columns[0], "time");
    assert_eq!(state.columns.visible(), vec![true; data.columns.len()]);
    let revision = core.table_revision();

    assert!(core.execute("table dataset=1").is_ok());
    let state = core.view_table_for(table).expect("table state");
    assert_eq!(state.columns.visible(), [true, true]);
    assert!(core.table_revision() > revision);
    assert_eq!(
        core.table_data_for(table).map(|data| data.columns.clone()),
        Some(vec!["x".to_string(), "y".to_string()])
    );
    assert!(core.activate_view(plot).is_ok());
    assert_eq!(
        core.dataset_path().and_then(|path| path.file_name()),
        Some(std::ffi::OsStr::new("series.csv"))
    );
}

#[test]
fn dataset_only_open_focuses_a_new_table_view() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let before = app.core.focus_snapshot();
    app.core.set_keyboard_focus(KeyboardFocus::Chart);

    let series = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    apply_line(
        &mut app.core,
        &mut app.status,
        &format!("open {}", quote(&series)),
    );
    assert!(
        app.status.ends_with("table view 2 created"),
        "status: {}",
        app.status
    );
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Table);
    assert_ne!(app.core.focus_snapshot(), before);
    assert_eq!(app.core.focus_coordinates(), "v:2");
    let table = app.core.focus_path().view.expect("table view");
    assert_eq!(app.core.view_kind_for(table), Some(ViewKind::Table));
    assert_eq!(
        app.core
            .view_table_for(table)
            .map(|state| state.dataset.get()),
        Some(1)
    );

    app.sync_surfaces();
    assert!(
        app.table_states
            .get(&table)
            .is_some_and(|state| state.focused),
        "new table view owns table keyboard focus"
    );
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Table);
    assert_eq!(app.core.focus_coordinates(), "v:2");
}

#[test]
fn context_text_lists_annotations_on_graphical_views_only() {
    let mut core = CoreState::new();
    core.create_view();
    assert!(core.execute("vline 42").is_ok());
    let empty = context_text(&core);
    assert!(!empty.contains("points"), "{empty}");
    assert!(!empty.contains("annotations"), "{empty}");

    let mut core = CoreState::new();
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    assert!(
        core.execute(&format!("open {} x=x y=y", quote(&path)))
            .is_ok()
    );
    assert!(core.execute("vline 1").is_ok());
    let text = context_text(&core);
    assert!(text.contains("points "), "{text}");
    assert!(text.contains("annotations 1"), "{text}");
}

#[test]
fn status_clipboard_text_includes_status_and_context() {
    let core = CoreState::new();
    let ready = status_clipboard_text("", &core);
    assert_eq!(ready, "ready | <none>");

    let text = status_clipboard_text("error: bad\nsecond", &core);
    assert!(text.contains("error: bad | second"));
}

#[test]
fn clipboard_event_helpers_filter_events() {
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(10.0, 10.0));
    let inside = egui::Event::MiddleClickPaste {
        pos: egui::pos2(5.0, 5.0),
        text: "hello".to_owned(),
    };
    let outside = egui::Event::MiddleClickPaste {
        pos: egui::pos2(50.0, 5.0),
        text: "ignored".to_owned(),
    };

    assert_eq!(
        middle_click_paste(&[inside, outside], rect).as_deref(),
        Some("hello")
    );
    assert_eq!(middle_click_paste(&[], rect), None);

    assert!(!copy_requested(&[egui::Event::Paste("x".to_owned())]));
    assert!(copy_requested(&[egui::Event::Copy]));
}

#[test]
fn right_accepts_the_ghost_and_leaves_the_caret_at_the_end() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    app.prompt.activate();
    app.prompt.set_input("op");

    let raw = |events: Vec<egui::Event>| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        events,
        ..egui::RawInput::default()
    };
    // Two frames: the first requests focus, the second puts the caret at
    // the end and lets the ghost appear.
    for _ in 0..2 {
        let mut output = ctx.run_ui(raw(Vec::new()), |ui| {
            let ctx = ui.ctx().clone();
            app.bottom_panel(ui, &ctx);
        });
        output.textures_delta.clear();
    }
    assert_eq!(app.prompt.ghost(), Some("en"));

    let right = egui::Event::Key {
        key: egui::Key::ArrowRight,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut output = ctx.run_ui(raw(vec![right]), |ui| {
        let ctx = ui.ctx().clone();
        app.bottom_panel(ui, &ctx);
    });
    output.textures_delta.clear();

    assert_eq!(app.prompt.input(), "open");
    let state = egui::widgets::text_edit::TextEditState::load(&ctx, command_input_id())
        .expect("text edit state");
    let range = state.cursor.char_range().expect("cursor range");
    assert_eq!(range.primary.index.0, 4);
}

#[test]
fn tab_moves_the_caret_to_the_end_of_the_substituted_name() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    app.prompt.activate();
    app.prompt.set_input("op");

    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        events: vec![tab],
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        app.bottom_panel(ui, &ctx);
    });
    output.textures_delta.clear();

    assert_eq!(app.prompt.input(), "open");
    let state = egui::widgets::text_edit::TextEditState::load(&ctx, command_input_id())
        .expect("text edit state");
    let range = state.cursor.char_range().expect("cursor range");
    assert_eq!(range.primary.index.0, 4);
}

#[test]
fn history_navigation_moves_the_caret_to_the_end() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    app.prompt.activate();
    app.prompt.remember("open data.csv");
    app.prompt.remember("status");

    let key = |key: egui::Key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let render = |app: &mut VvvApp, event: egui::Event| {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            events: vec![event],
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            app.bottom_panel(ui, &ctx);
        });
        output.textures_delta.clear();
    };

    render(&mut app, key(egui::Key::ArrowUp));
    render(&mut app, key(egui::Key::ArrowUp));
    assert_eq!(app.prompt.input(), "open data.csv");

    render(&mut app, key(egui::Key::ArrowDown));
    assert_eq!(app.prompt.input(), "status");

    let state = egui::widgets::text_edit::TextEditState::load(&ctx, command_input_id())
        .expect("text edit state");
    let range = state.cursor.char_range().expect("cursor range");
    assert_eq!(range.primary.index.0, app.prompt.input().chars().count());
}
