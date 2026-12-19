// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Multi-view layout, per-view surfaces, input routing and view synchronization.

use std::collections::BTreeMap;

use eframe::egui;

use ferrochart_core::interaction::InputEvent;

use vvv_core::{KeyboardFocus, ViewId};

use crate::app::VvvApp;
use crate::app::input::apply_line;
use crate::app::render::{view_at, view_rects};
use crate::theme;

use super::support::{open_series_fixture, quote, test_app};

fn two_views(app: &mut VvvApp, layout: &str) {
    open_series_fixture(&mut app.core, &mut app.status);
    apply_line(
        &mut app.core,
        &mut app.status,
        &format!("layout split={layout}"),
    );
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    apply_line(
        &mut app.core,
        &mut app.status,
        &format!("open {} x=x y=y place=new", quote(&path)),
    );
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn collect(
    app: &mut VvvApp,
    ctx: &egui::Context,
    rects: &[(ViewId, egui::Rect)],
    events: Vec<egui::Event>,
) -> BTreeMap<ViewId, Vec<InputEvent>> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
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

fn has_event(
    events: &BTreeMap<ViewId, Vec<InputEvent>>,
    view: ViewId,
    f: impl Fn(&InputEvent) -> bool,
) -> bool {
    events.get(&view).is_some_and(|list| list.iter().any(f))
}

#[test]
fn layout_split_right_and_bottom_divide_the_chart() {
    let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 100.0));

    let mut right = test_app();
    two_views(&mut right, "right");
    let rects = view_rects(&right.core, area);
    assert_eq!(rects.len(), 2);
    assert!(rects[0].1.width() < area.width());
    assert!((rects[0].1.height() - area.height()).abs() < 0.01);
    assert!((rects[0].1.right() - rects[1].1.left()).abs() < 0.01);

    let mut bottom = test_app();
    two_views(&mut bottom, "bottom");
    let rects = view_rects(&bottom.core, area);
    assert_eq!(rects.len(), 2);
    assert!((rects[0].1.width() - area.width()).abs() < 0.01);
    assert!(rects[0].1.height() < area.height());
    assert!((rects[0].1.bottom() - rects[1].1.top()).abs() < 0.01);
}

#[test]
fn cpu_render_creates_and_updates_unique_textures_per_view() {
    let mut app = test_app();
    two_views(&mut app, "right");
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let raw = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };

    let mut first = ctx.run_ui(raw(), |ui| app.chart_panel(ui));
    first.textures_delta.clear();
    let views: Vec<ViewId> = app.core.view_ids().collect();
    assert_eq!(views.len(), 2);
    let mut ids = Vec::new();
    let mut names = Vec::new();
    for view in &views {
        let surface = app.surfaces.get(view).expect("surface");
        assert!(surface.rendered.is_some());
        let texture = surface.texture.as_ref().expect("cpu texture");
        ids.push(texture.id());
        names.push(texture.name());
    }
    assert_ne!(ids[0], ids[1], "view textures must be distinct");
    assert_eq!(
        names,
        [
            format!("vvv-chart-{}", views[0].get()),
            format!("vvv-chart-{}", views[1].get())
        ]
    );

    apply_line(&mut app.core, &mut app.status, "view-style grid=false");
    let mut second = ctx.run_ui(raw(), |ui| app.chart_panel(ui));
    for (view, old_id) in views.iter().zip(ids) {
        let surface = app.surfaces.get(view).expect("surface");
        let texture = surface.texture.as_ref().expect("cpu texture");
        assert_eq!(texture.id(), old_id, "texture should be updated in place");
        assert!(
            second.textures_delta.set.contains_key(&old_id),
            "texture was not updated"
        );
    }
    second.textures_delta.clear();
}

#[test]
fn input_routes_by_hit_test_and_captures_drags() {
    let mut app = test_app();
    two_views(&mut app, "right");
    app.sync_surfaces();
    let views: Vec<ViewId> = app.core.view_ids().collect();
    let (left, right) = (views[0], views[1]);
    let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 100.0));
    let rects = view_rects(&app.core, area);
    assert_eq!(view_at(&rects, egui::pos2(10.0, 10.0)), Some(left));
    assert_eq!(view_at(&rects, egui::pos2(150.0, 10.0)), Some(right));

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    app.core.set_keyboard_focus(KeyboardFocus::Table);

    // Pressing inside a view activates it and starts the drag capture.
    let pressed = collect(
        &mut app,
        &ctx,
        &rects,
        vec![button(egui::pos2(10.0, 10.0), true)],
    );
    assert_eq!(app.core.focus_path().view, Some(left));
    assert_eq!(
        crate::app::status::focus_coordinates(&app.core),
        format!("v:{}", left.get())
    );
    assert_eq!(app.core.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(app.capture, Some(left));
    assert!(has_event(&pressed, left, |event| matches!(
        event,
        InputEvent::PointerDown { .. }
    )));
    assert!(!has_event(&pressed, right, |event| matches!(
        event,
        InputEvent::PointerDown { .. }
    )));

    // Moving over the other view keeps forwarding to the captured view only.
    let moved = collect(
        &mut app,
        &ctx,
        &rects,
        vec![egui::Event::PointerMoved(egui::pos2(150.0, 10.0))],
    );
    assert_eq!(app.capture, Some(left));
    assert!(has_event(&moved, left, |event| matches!(
        event,
        InputEvent::PointerMove { .. }
    )));
    assert!(!has_event(&moved, right, |event| matches!(
        event,
        InputEvent::PointerMove { .. }
    )));

    let released = collect(
        &mut app,
        &ctx,
        &rects,
        vec![button(egui::pos2(150.0, 10.0), false)],
    );
    assert_eq!(app.capture, None);
    assert!(has_event(&released, left, |event| matches!(
        event,
        InputEvent::PointerUp { .. }
    )));
    assert!(!has_event(&released, right, |event| matches!(
        event,
        InputEvent::PointerUp { .. }
    )));

    // A new press in the other view activates and captures it.
    let pressed = collect(
        &mut app,
        &ctx,
        &rects,
        vec![button(egui::pos2(150.0, 10.0), true)],
    );
    assert_eq!(app.core.focus_path().view, Some(right));
    assert_eq!(app.capture, Some(right));
    assert!(has_event(&pressed, right, |event| matches!(
        event,
        InputEvent::PointerDown { .. }
    )));
}

#[test]
fn keyboard_events_go_only_to_the_focused_view() {
    let mut app = test_app();
    two_views(&mut app, "right");
    app.sync_surfaces();
    let views: Vec<ViewId> = app.core.view_ids().collect();
    let (left, right) = (views[0], views[1]);
    let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 100.0));
    let rects = view_rects(&app.core, area);
    let ctx = egui::Context::default();
    theme::apply(&ctx);

    let key = egui::Event::Key {
        key: egui::Key::ArrowLeft,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let events = collect(&mut app, &ctx, &rects, vec![key.clone()]);
    assert_eq!(app.core.focus_path().view, Some(right));
    assert!(has_event(&events, right, |event| matches!(
        event,
        InputEvent::Key { .. }
    )));
    assert!(!has_event(&events, left, |event| matches!(
        event,
        InputEvent::Key { .. }
    )));

    app.core.activate_view(left).expect("activate left");
    let events = collect(&mut app, &ctx, &rects, vec![key]);
    assert!(has_event(&events, left, |event| matches!(
        event,
        InputEvent::Key { .. }
    )));
    assert!(!has_event(&events, right, |event| matches!(
        event,
        InputEvent::Key { .. }
    )));
}

#[test]
fn prompt_cancels_the_captured_view_and_blocks_input() {
    let mut app = test_app();
    two_views(&mut app, "right");
    app.sync_surfaces();
    let views: Vec<ViewId> = app.core.view_ids().collect();
    let left = views[0];
    let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 100.0));
    let rects = view_rects(&app.core, area);
    let ctx = egui::Context::default();
    theme::apply(&ctx);

    let _ = collect(
        &mut app,
        &ctx,
        &rects,
        vec![button(egui::pos2(10.0, 10.0), true)],
    );
    assert_eq!(app.capture, Some(left));
    app.prompt.activate();

    let events = collect(
        &mut app,
        &ctx,
        &rects,
        vec![
            egui::Event::PointerMoved(egui::pos2(150.0, 10.0)),
            egui::Event::Key {
                key: egui::Key::ArrowLeft,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert_eq!(app.capture, None);
    assert!(has_event(&events, left, |event| matches!(
        event,
        InputEvent::PointerCancel { .. }
    )));
    assert!(!events.values().flatten().any(|event| matches!(
        event,
        InputEvent::PointerMove { .. } | InputEvent::Key { .. }
    )));
}

#[test]
fn wheel_syncs_x_across_views_and_keeps_y_independent() {
    let mut app = test_app();
    two_views(&mut app, "right");
    let views: Vec<ViewId> = app.core.view_ids().collect();
    let (left, right) = (views[0], views[1]);
    apply_line(
        &mut app.core,
        &mut app.status,
        &format!("view-sync view={},{}", left.get(), right.get()),
    );
    assert_eq!(app.core.sync_groups().len(), 1);
    apply_line(
        &mut app.core,
        &mut app.status,
        &format!("range 0 10 axis=right view={}", left.get()),
    );
    apply_line(
        &mut app.core,
        &mut app.status,
        &format!("range 20 30 axis=right view={}", right.get()),
    );
    let right_left = app.core.view_view_state_for(left).right;
    let right_right = app.core.view_view_state_for(right).right;
    let x_before = app.core.view_view_state_for(left).x;
    let focus_before = app.core.focus_path().view;

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
    let raw = |events: Vec<egui::Event>| egui::RawInput {
        screen_rect: Some(screen),
        events,
        ..egui::RawInput::default()
    };

    let mut first = ctx.run_ui(raw(Vec::new()), |ui| app.chart_panel(ui));
    first.textures_delta.clear();
    let area = screen.shrink(theme::CHART_INSET);
    let rects = view_rects(&app.core, area);
    assert_eq!(rects.len(), 2);
    let pos = rects[0].1.center();

    let mut wheel = ctx.run_ui(
        raw(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ]),
        |ui| app.chart_panel(ui),
    );
    wheel.textures_delta.clear();

    let x_left = app.core.view_view_state_for(left).x;
    let x_right = app.core.view_view_state_for(right).x;
    assert_ne!(x_left, x_before);
    assert_eq!(x_left, x_right, "peer X must follow the source view");
    assert!(x_left.max - x_left.min < x_before.max - x_before.min);
    assert_eq!(app.core.view_view_state_for(left).right, right_left);
    assert_eq!(app.core.view_view_state_for(right).right, right_right);
    assert_eq!(app.core.focus_path().view, focus_before);

    // An idle frame must not echo the state back or re-upload textures.
    let revision = app.core.viewport_revision();
    let mut idle = ctx.run_ui(raw(Vec::new()), |ui| app.chart_panel(ui));
    assert_eq!(app.core.viewport_revision(), revision);
    assert_eq!(app.core.view_view_state_for(left).x, x_left);
    assert_eq!(app.core.view_view_state_for(right).x, x_left);
    assert!(idle.textures_delta.set.is_empty());
    idle.textures_delta.clear();
}

#[test]
fn wheel_without_sync_group_changes_only_the_hovered_view() {
    let mut app = test_app();
    two_views(&mut app, "right");
    assert!(app.core.sync_groups().is_empty());
    let views: Vec<ViewId> = app.core.view_ids().collect();
    let (left, right) = (views[0], views[1]);
    let focus_before = app.core.focus_path().view;

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
    let raw = |events: Vec<egui::Event>| egui::RawInput {
        screen_rect: Some(screen),
        events,
        ..egui::RawInput::default()
    };

    let mut first = ctx.run_ui(raw(Vec::new()), |ui| app.chart_panel(ui));
    first.textures_delta.clear();
    let x_before_left = app.core.view_view_state_for(left).x;
    let x_before_right = app.core.view_view_state_for(right).x;
    let area = screen.shrink(theme::CHART_INSET);
    let rects = view_rects(&app.core, area);
    let pos = rects[0].1.center();

    let mut wheel = ctx.run_ui(
        raw(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ]),
        |ui| app.chart_panel(ui),
    );
    wheel.textures_delta.clear();

    let x_left = app.core.view_view_state_for(left).x;
    let x_right = app.core.view_view_state_for(right).x;
    assert_ne!(x_left, x_before_left);
    assert_eq!(x_right, x_before_right, "peer X must stay independent");
    assert_eq!(app.core.focus_path().view, focus_before);
}
