// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Input-bridge tests: `egui` event mapping, cursor mapping and command keys.

use std::collections::BTreeMap;

use eframe::egui;

use ferrochart_core::geom::{Css, PointCss};
use ferrochart_core::interaction::{
    CursorIcon, InputEvent, Key as EngineKey, Modifiers, WheelDelta,
};

use vvv_core::ViewId;

use crate::app::VvvApp;
use crate::app::input::{
    CommandKeys, apply_cursor, map_chart_event, map_key, map_modifiers, map_pos, map_wheel,
};

use super::support::{chart_rect, chart_screen_rect, open_series_fixture, test_app};

fn collect_view_events(
    app: &mut VvvApp,
    ctx: &egui::Context,
    rects: &[(ViewId, egui::Rect)],
    events: Vec<egui::Event>,
) -> BTreeMap<ViewId, Vec<InputEvent>> {
    let raw = egui::RawInput {
        screen_rect: Some(chart_screen_rect()),
        events,
        ..egui::RawInput::default()
    };
    let mut out = BTreeMap::new();
    let mut output = ctx.run_ui(raw, |ui| {
        out = app.collect_view_events(ui.ctx(), rects, 1.0);
    });
    output.textures_delta.clear();
    out
}

#[test]
fn wheel_mapping_negates_vertical_delta() {
    assert_eq!(
        map_wheel(egui::MouseWheelUnit::Line, egui::vec2(1.0, 2.0)),
        WheelDelta::Lines { x: 1.0, y: -2.0 }
    );
    assert_eq!(
        map_wheel(egui::MouseWheelUnit::Point, egui::vec2(3.0, -4.0)),
        WheelDelta::Pixels {
            x: Css(3.0),
            y: Css(4.0)
        }
    );
}

#[test]
fn modifiers_map_command_to_meta() {
    let mods = egui::Modifiers {
        alt: true,
        ctrl: true,
        shift: true,
        mac_cmd: false,
        command: true,
    };
    assert_eq!(
        map_modifiers(mods),
        Modifiers {
            shift: true,
            ctrl: true,
            alt: true,
            meta: true,
        }
    );
}

#[test]
fn navigation_keys_map_to_engine_keys() {
    assert_eq!(map_key(egui::Key::ArrowLeft), Some(EngineKey::ArrowLeft));
    assert_eq!(map_key(egui::Key::ArrowRight), Some(EngineKey::ArrowRight));
    assert_eq!(map_key(egui::Key::ArrowUp), Some(EngineKey::ArrowUp));
    assert_eq!(map_key(egui::Key::ArrowDown), Some(EngineKey::ArrowDown));
    assert_eq!(map_key(egui::Key::Home), Some(EngineKey::Home));
    assert_eq!(map_key(egui::Key::End), Some(EngineKey::End));
    assert_eq!(map_key(egui::Key::Space), None);
}

#[test]
fn pointer_positions_map_to_pixels_relative_to_the_chart() {
    let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(100.0, 100.0));
    assert_eq!(
        map_pos(egui::pos2(30.0, 45.0), rect, 2.0),
        PointCss { x: 40.0, y: 50.0 }
    );
}

#[test]
fn engine_cursor_maps_to_an_egui_cursor() {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx().clone();
        apply_cursor(&ctx, CursorIcon::EwResize);
    });
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::ResizeHorizontal
    );
    output.textures_delta.clear();
}

#[test]
fn chart_capture_keeps_dragging_outside() {
    let rect = chart_rect();
    let mut capture = false;
    let mut inside = false;
    let mut out = Vec::new();

    map_chart_event(
        &egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        },
        rect,
        1.0,
        0.0,
        Modifiers::default(),
        None,
        &mut capture,
        &mut inside,
        &mut out,
    );
    assert!(capture);
    assert!(matches!(out.as_slice(), [InputEvent::PointerDown { .. }]));

    out.clear();
    map_chart_event(
        &egui::Event::PointerMoved(egui::pos2(200.0, 200.0)),
        rect,
        1.0,
        1.0,
        Modifiers::default(),
        None,
        &mut capture,
        &mut inside,
        &mut out,
    );
    assert!(capture);
    assert!(matches!(out.as_slice(), [InputEvent::PointerMove { .. }]));

    out.clear();
    map_chart_event(
        &egui::Event::PointerButton {
            pos: egui::pos2(200.0, 200.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        },
        rect,
        1.0,
        2.0,
        Modifiers::default(),
        None,
        &mut capture,
        &mut inside,
        &mut out,
    );
    assert!(!capture);
    assert!(matches!(out.as_slice(), [InputEvent::PointerUp { .. }]));
}

#[test]
fn pointer_leave_is_sent_once_after_leaving_the_chart() {
    let rect = chart_rect();
    let mut capture = false;
    let mut inside = false;
    let mut out = Vec::new();

    map_chart_event(
        &egui::Event::PointerMoved(egui::pos2(10.0, 10.0)),
        rect,
        1.0,
        0.0,
        Modifiers::default(),
        None,
        &mut capture,
        &mut inside,
        &mut out,
    );
    assert!(inside);

    out.clear();
    map_chart_event(
        &egui::Event::PointerMoved(egui::pos2(200.0, 200.0)),
        rect,
        1.0,
        1.0,
        Modifiers::default(),
        None,
        &mut capture,
        &mut inside,
        &mut out,
    );
    assert!(!inside);
    assert!(matches!(out.as_slice(), [InputEvent::PointerLeave]));

    out.clear();
    map_chart_event(
        &egui::Event::PointerMoved(egui::pos2(220.0, 220.0)),
        rect,
        1.0,
        2.0,
        Modifiers::default(),
        None,
        &mut capture,
        &mut inside,
        &mut out,
    );
    assert!(out.is_empty());
}

#[test]
fn prompt_focus_blocks_chart_input() {
    let mut app = test_app();
    app.prompt.activate();
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        events: vec![
            egui::Event::Key {
                key: egui::Key::ArrowLeft,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerMoved(egui::pos2(10.0, 10.0)),
        ],
        ..egui::RawInput::default()
    };

    let mut collected = Vec::new();
    let mut output = ctx.run_ui(raw, |ui| {
        collected = app.collect_chart_events(ui.ctx(), chart_rect(), 1.0);
    });
    output.textures_delta.clear();
    assert!(collected.is_empty());
}

#[test]
fn chart_events_reach_the_engine_when_the_prompt_is_closed() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        events: vec![
            egui::Event::Key {
                key: egui::Key::ArrowLeft,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerMoved(egui::pos2(10.0, 10.0)),
        ],
        ..egui::RawInput::default()
    };

    let mut collected = Vec::new();
    let mut output = ctx.run_ui(raw, |ui| {
        collected = app.collect_chart_events(ui.ctx(), chart_rect(), 1.0);
    });
    output.textures_delta.clear();
    assert!(collected.iter().any(|event| matches!(
        event,
        InputEvent::Key {
            key: EngineKey::ArrowLeft,
            ..
        }
    )));
    assert!(
        collected
            .iter()
            .any(|event| matches!(event, InputEvent::PointerMove { .. }))
    );
}

#[test]
fn shift_tab_is_not_consumed_as_plain_tab() {
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        }],
        ..egui::RawInput::default()
    };
    let mut keys = None;
    let mut output = ctx.run_ui(raw, |ui| {
        keys = Some(CommandKeys::read(ui.ctx()));
    });
    output.textures_delta.clear();
    let keys = keys.expect("keys");
    assert!(keys.shift_tab);
    assert!(!keys.tab);
}

#[test]
fn modal_prompt_and_overlay_leave_each_chart_pointer_once() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    app.run_line("cursor lines=cross labels=true magnet=false");
    app.sync_surfaces();
    let view = app.core.focus_path().view.expect("view");
    let rects = vec![(view, chart_rect())];
    let ctx = egui::Context::default();
    let moved = || vec![egui::Event::PointerMoved(egui::pos2(50.0, 50.0))];
    let has_leave = |events: &BTreeMap<ViewId, Vec<InputEvent>>| {
        events.get(&view).map_or(0, |list| {
            list.iter()
                .filter(|event| matches!(event, InputEvent::PointerLeave))
                .count()
        })
    };

    let inside = collect_view_events(&mut app, &ctx, &rects, moved());
    assert!(inside.get(&view).is_some_and(|list| {
        list.iter()
            .any(|event| matches!(event, InputEvent::PointerMove { .. }))
    }));
    assert!(
        app.surfaces
            .get(&view)
            .is_some_and(|surface| surface.pointer_inside)
    );

    app.prompt.activate();
    let opened = collect_view_events(&mut app, &ctx, &rects, moved());
    assert_eq!(has_leave(&opened), 1);
    assert!(app.surfaces.get(&view).is_some_and(|surface| {
        !surface.pointer_inside && surface.cursor == CursorIcon::Default
    }));
    let again = collect_view_events(&mut app, &ctx, &rects, Vec::new());
    assert!(again.values().all(Vec::is_empty));

    app.prompt.cancel();
    let inside = collect_view_events(&mut app, &ctx, &rects, moved());
    assert!(inside.get(&view).is_some_and(|list| {
        list.iter()
            .any(|event| matches!(event, InputEvent::PointerMove { .. }))
    }));
    app.run_line("help");
    assert!(app.overlay_active());
    let opened = collect_view_events(&mut app, &ctx, &rects, moved());
    assert_eq!(has_leave(&opened), 1);
    let again = collect_view_events(&mut app, &ctx, &rects, Vec::new());
    assert!(again.values().all(Vec::is_empty));
}
