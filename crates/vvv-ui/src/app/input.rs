// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Input bridge: command-line execution and the `egui` event translation that
//! the engines consume. Navigation math itself stays in the engines.

use std::collections::BTreeMap;

use eframe::egui;

use ferrochart_core::geom::{Css, PointCss};
use ferrochart_core::interaction::{
    Button, CursorIcon, GesturePhase, InputEvent, Key as EngineKey, Modifiers, PointerKind,
    WheelDelta,
};

use vvv_core::command::{Payload, find, parse, split_sequence};
use vvv_core::{CommandOutput, CoreState, KeyboardFocus, ViewId};

use super::VvvApp;

impl VvvApp {
    pub(super) fn apply_navigation(&mut self, keys: CommandKeys) {
        if keys.tab || keys.ctrl_n {
            self.prompt.cycle_next();
        }
        if keys.shift_tab || keys.ctrl_p {
            self.prompt.cycle_previous();
        }
        if keys.up {
            self.prompt.history_previous();
        }
        if keys.down {
            self.prompt.history_next();
        }
    }

    pub(super) fn run_line(&mut self, line: &str) {
        let outcome = apply_line_collect(&mut self.core, &mut self.status, line);
        self.quit_requested = outcome.quit;
        if let Some(part) = outcome.confirm {
            if !self.overlay_active() {
                self.core.enter_keyboard_focus(KeyboardFocus::Modal);
            }
            self.result_overlay = None;
            self.pending_confirm = Some(part);
        } else if let Some(message) = outcome.overlay {
            if !self.overlay_active() {
                self.core.enter_keyboard_focus(KeyboardFocus::Modal);
            }
            self.result_overlay = Some(message);
            self.result_scroll = 0.0;
            self.result_max_scroll = 0.0;
        }
    }

    /// Opens the command bar from the `:` key; chart navigation is forwarded
    /// to the engine in [`VvvApp::update_chart`].
    pub(super) fn handle_chart_input(&mut self, ctx: &egui::Context) {
        if self.prompt.is_active() || self.overlay_active() {
            return;
        }
        // A focused text field (the table search box) owns the keys.
        if ctx.egui_wants_keyboard_input() {
            return;
        }

        if ctx.input(|input| input.key_pressed(egui::Key::Colon)) {
            self.core.enter_keyboard_focus(KeyboardFocus::CommandBar);
            self.prompt.activate();
            return;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Questionmark)) {
            self.run_line("help");
        }
    }

    /// Routes this frame's `egui` events to the view under the pointer, the
    /// captured drag view, or the focused view for keyboard input.
    pub(super) fn collect_view_events(
        &mut self,
        ctx: &egui::Context,
        rects: &[(ViewId, egui::Rect)],
        pixels_per_point: f32,
    ) -> BTreeMap<ViewId, Vec<InputEvent>> {
        let mut out: BTreeMap<ViewId, Vec<InputEvent>> = BTreeMap::new();
        if self.prompt.is_active() || self.overlay_active() {
            if let Some(view) = self.capture.take() {
                out.entry(view)
                    .or_default()
                    .push(InputEvent::PointerCancel { id: 0 });
            }
            for surface in self.surfaces.values_mut() {
                surface.pointer_inside = false;
            }
            if let Some(empty) = self.empty.as_mut() {
                empty.pointer_inside = false;
            }
            return out;
        }

        let time_ms = ctx.input(|input| input.time * 1000.0);
        let wants_keyboard = ctx.egui_wants_keyboard_input();
        let rect_of = |view: ViewId| {
            rects
                .iter()
                .find(|(id, _)| *id == view)
                .map(|(_, rect)| *rect)
        };
        let hit = |pos: egui::Pos2| {
            rects
                .iter()
                .find(|(_, rect)| rect.contains(pos))
                .map(|(view, _)| *view)
        };

        ctx.input(|input| {
            let pointer = input.pointer.hover_pos();
            for event in &input.events {
                if wants_keyboard && matches!(event, egui::Event::Key { .. }) {
                    continue;
                }
                match event {
                    egui::Event::PointerMoved(_) => {
                        let mods = map_modifiers(input.modifiers);
                        if let Some(cap) = self.capture {
                            if let (Some(rect), Some(surface)) =
                                (rect_of(cap), self.surfaces.get_mut(&cap))
                            {
                                let mut captured = true;
                                map_chart_event(
                                    event,
                                    rect,
                                    pixels_per_point,
                                    time_ms,
                                    mods,
                                    pointer,
                                    &mut captured,
                                    &mut surface.pointer_inside,
                                    out.entry(cap).or_default(),
                                );
                            }
                            for (view, _) in rects {
                                if *view == cap {
                                    continue;
                                }
                                if let Some(surface) = self.surfaces.get_mut(view)
                                    && surface.pointer_inside
                                {
                                    surface.pointer_inside = false;
                                    out.entry(*view).or_default().push(InputEvent::PointerLeave);
                                }
                            }
                        } else {
                            for (view, rect) in rects {
                                let Some(surface) = self.surfaces.get_mut(view) else {
                                    continue;
                                };
                                let mut captured = false;
                                map_chart_event(
                                    event,
                                    *rect,
                                    pixels_per_point,
                                    time_ms,
                                    mods,
                                    pointer,
                                    &mut captured,
                                    &mut surface.pointer_inside,
                                    out.entry(*view).or_default(),
                                );
                            }
                        }
                    }
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        ..
                    } => {
                        if map_button(*button).is_none() {
                            continue;
                        }
                        let mods = map_modifiers(input.modifiers);
                        if *pressed && self.capture.is_none() {
                            let Some(view) = hit(*pos) else {
                                continue;
                            };
                            let Some(rect) = rect_of(view) else {
                                continue;
                            };
                            let _ = self.core.activate_view(view);
                            self.table_state.focused = false;
                            if self.core.keyboard_focus() == KeyboardFocus::Table {
                                self.core.set_keyboard_focus(KeyboardFocus::Chart);
                            }
                            let Some(surface) = self.surfaces.get_mut(&view) else {
                                continue;
                            };
                            let mut captured = false;
                            map_chart_event(
                                event,
                                rect,
                                pixels_per_point,
                                time_ms,
                                mods,
                                pointer,
                                &mut captured,
                                &mut surface.pointer_inside,
                                out.entry(view).or_default(),
                            );
                            if captured {
                                self.capture = Some(view);
                            }
                        } else if let Some(cap) = self.capture {
                            let Some(rect) = rect_of(cap) else {
                                self.capture = None;
                                continue;
                            };
                            let Some(surface) = self.surfaces.get_mut(&cap) else {
                                self.capture = None;
                                continue;
                            };
                            let mut captured = true;
                            map_chart_event(
                                event,
                                rect,
                                pixels_per_point,
                                time_ms,
                                mods,
                                pointer,
                                &mut captured,
                                &mut surface.pointer_inside,
                                out.entry(cap).or_default(),
                            );
                            if !captured {
                                self.capture = None;
                            }
                        } else if !*pressed {
                            let Some(view) = hit(*pos) else {
                                continue;
                            };
                            let Some(rect) = rect_of(view) else {
                                continue;
                            };
                            let Some(surface) = self.surfaces.get_mut(&view) else {
                                continue;
                            };
                            let mut captured = false;
                            map_chart_event(
                                event,
                                rect,
                                pixels_per_point,
                                time_ms,
                                mods,
                                pointer,
                                &mut captured,
                                &mut surface.pointer_inside,
                                out.entry(view).or_default(),
                            );
                        }
                    }
                    egui::Event::PointerGone => {
                        if let Some(cap) = self.capture.take() {
                            if let (Some(rect), Some(surface)) =
                                (rect_of(cap), self.surfaces.get_mut(&cap))
                            {
                                let mut captured = true;
                                map_chart_event(
                                    event,
                                    rect,
                                    pixels_per_point,
                                    time_ms,
                                    Modifiers::default(),
                                    pointer,
                                    &mut captured,
                                    &mut surface.pointer_inside,
                                    out.entry(cap).or_default(),
                                );
                            }
                            for (view, _) in rects {
                                if *view == cap {
                                    continue;
                                }
                                if let Some(surface) = self.surfaces.get_mut(view)
                                    && surface.pointer_inside
                                {
                                    surface.pointer_inside = false;
                                    out.entry(*view).or_default().push(InputEvent::PointerLeave);
                                }
                            }
                        } else {
                            for (view, rect) in rects {
                                let Some(surface) = self.surfaces.get_mut(view) else {
                                    continue;
                                };
                                if !surface.pointer_inside {
                                    continue;
                                }
                                let mut captured = false;
                                map_chart_event(
                                    event,
                                    *rect,
                                    pixels_per_point,
                                    time_ms,
                                    Modifiers::default(),
                                    pointer,
                                    &mut captured,
                                    &mut surface.pointer_inside,
                                    out.entry(*view).or_default(),
                                );
                            }
                        }
                    }
                    egui::Event::MouseWheel { .. } | egui::Event::Zoom(_) => {
                        if let Some(pos) = pointer
                            && let Some(view) = hit(pos)
                            && let Some(rect) = rect_of(view)
                            && let Some(surface) = self.surfaces.get_mut(&view)
                        {
                            let mods = map_modifiers(input.modifiers);
                            let mut captured = self.capture == Some(view);
                            map_chart_event(
                                event,
                                rect,
                                pixels_per_point,
                                time_ms,
                                mods,
                                pointer,
                                &mut captured,
                                &mut surface.pointer_inside,
                                out.entry(view).or_default(),
                            );
                        }
                    }
                    egui::Event::Key { .. } => {
                        let Some(view) = self.core.focus_path().view else {
                            continue;
                        };
                        let Some(rect) = rect_of(view) else {
                            continue;
                        };
                        let Some(surface) = self.surfaces.get_mut(&view) else {
                            continue;
                        };
                        let mods = map_modifiers(input.modifiers);
                        let mut captured = self.capture == Some(view);
                        map_chart_event(
                            event,
                            rect,
                            pixels_per_point,
                            time_ms,
                            mods,
                            pointer,
                            &mut captured,
                            &mut surface.pointer_inside,
                            out.entry(view).or_default(),
                        );
                    }
                    _ => {}
                }
            }
            if input
                .pointer
                .button_double_clicked(egui::PointerButton::Primary)
                && let Some(pos) = pointer
                && let Some(view) = hit(pos)
                && let Some(rect) = rect_of(view)
            {
                out.entry(view).or_default().push(InputEvent::DoubleClick {
                    pos: map_pos(pos, rect, pixels_per_point),
                    button: Button::Left,
                });
            }
        });
        out
    }

    /// Legacy single-rect collector used by mapping tests.
    #[cfg(test)]
    pub(super) fn collect_chart_events(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        pixels_per_point: f32,
    ) -> Vec<InputEvent> {
        if self.prompt.is_active() {
            return Vec::new();
        }
        if let Some(view) = self
            .core
            .focus_path()
            .view
            .or_else(|| self.core.view_ids().next())
        {
            let mut routed = self.collect_view_events(ctx, &[(view, rect)], pixels_per_point);
            return routed.remove(&view).unwrap_or_default();
        }
        let mut events = Vec::new();
        let mut capture = false;
        let mut inside = false;
        let time_ms = ctx.input(|input| input.time * 1000.0);
        let wants_keyboard = ctx.egui_wants_keyboard_input();
        ctx.input(|input| {
            let mods = map_modifiers(input.modifiers);
            let pointer = input.pointer.hover_pos();
            for event in &input.events {
                if wants_keyboard && matches!(event, egui::Event::Key { .. }) {
                    continue;
                }
                map_chart_event(
                    event,
                    rect,
                    pixels_per_point,
                    time_ms,
                    mods,
                    pointer,
                    &mut capture,
                    &mut inside,
                    &mut events,
                );
            }
            if input
                .pointer
                .button_double_clicked(egui::PointerButton::Primary)
                && let Some(pos) = pointer.filter(|pos| rect.contains(*pos))
            {
                events.push(InputEvent::DoubleClick {
                    pos: map_pos(pos, rect, pixels_per_point),
                    button: Button::Left,
                });
            }
        });
        events
    }
}

/// Converts one `egui` event over the chart into zero or more engine events.
#[allow(clippy::too_many_arguments)]
pub(super) fn map_chart_event(
    event: &egui::Event,
    rect: egui::Rect,
    pixels_per_point: f32,
    time_ms: f64,
    current_mods: Modifiers,
    pointer: Option<egui::Pos2>,
    capture: &mut bool,
    inside: &mut bool,
    out: &mut Vec<InputEvent>,
) {
    match event {
        egui::Event::PointerMoved(pos) => {
            let within = rect.contains(*pos);
            if within {
                *inside = true;
            }
            if within || *capture {
                out.push(InputEvent::PointerMove {
                    id: 0,
                    kind: PointerKind::Mouse,
                    pos: map_pos(*pos, rect, pixels_per_point),
                    mods: current_mods,
                    time_ms,
                });
            } else if *inside {
                *inside = false;
                out.push(InputEvent::PointerLeave);
            }
        }
        egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers,
        } => {
            let within = rect.contains(*pos);
            if !within && !*capture {
                return;
            }
            let Some(button) = map_button(*button) else {
                return;
            };
            let point = map_pos(*pos, rect, pixels_per_point);
            let mods = map_modifiers(*modifiers);
            if *pressed {
                if within {
                    *inside = true;
                }
                *capture = true;
                out.push(InputEvent::PointerDown {
                    id: 0,
                    kind: PointerKind::Mouse,
                    pos: point,
                    button,
                    mods,
                    time_ms,
                });
            } else {
                *capture = false;
                out.push(InputEvent::PointerUp {
                    id: 0,
                    kind: PointerKind::Mouse,
                    pos: point,
                    button,
                    mods,
                    time_ms,
                });
            }
        }
        egui::Event::PointerGone => {
            *inside = false;
            if *capture {
                *capture = false;
                out.push(InputEvent::PointerCancel { id: 0 });
            } else {
                out.push(InputEvent::PointerLeave);
            }
        }
        egui::Event::MouseWheel {
            unit,
            delta,
            modifiers,
            ..
        } => {
            if let Some(pos) = pointer.filter(|pos| rect.contains(*pos)) {
                out.push(InputEvent::Wheel {
                    pos: map_pos(pos, rect, pixels_per_point),
                    delta: map_wheel(*unit, *delta),
                    mods: map_modifiers(*modifiers),
                });
            }
        }
        egui::Event::Zoom(scale) => {
            if let Some(pos) = pointer.filter(|pos| rect.contains(*pos)) {
                out.push(InputEvent::Pinch {
                    phase: GesturePhase::Update,
                    center: map_pos(pos, rect, pixels_per_point),
                    scale: *scale,
                });
            }
        }
        egui::Event::Key {
            key,
            pressed,
            modifiers,
            ..
        } => {
            if let Some(key) = map_key(*key) {
                out.push(InputEvent::Key {
                    key,
                    pressed: *pressed,
                    mods: map_modifiers(*modifiers),
                });
            }
        }
        _ => {}
    }
}

pub(super) fn map_pos(pos: egui::Pos2, rect: egui::Rect, pixels_per_point: f32) -> PointCss {
    PointCss {
        x: (pos.x - rect.min.x) * pixels_per_point,
        y: (pos.y - rect.min.y) * pixels_per_point,
    }
}

pub(super) fn map_modifiers(mods: egui::Modifiers) -> Modifiers {
    Modifiers {
        shift: mods.shift,
        ctrl: mods.ctrl,
        alt: mods.alt,
        meta: mods.command,
    }
}

pub(super) fn map_button(button: egui::PointerButton) -> Option<Button> {
    match button {
        egui::PointerButton::Primary => Some(Button::Left),
        egui::PointerButton::Secondary => Some(Button::Right),
        egui::PointerButton::Middle => Some(Button::Middle),
        egui::PointerButton::Extra1 | egui::PointerButton::Extra2 => None,
    }
}

pub(super) fn map_key(key: egui::Key) -> Option<EngineKey> {
    match key {
        egui::Key::ArrowLeft => Some(EngineKey::ArrowLeft),
        egui::Key::ArrowRight => Some(EngineKey::ArrowRight),
        egui::Key::ArrowUp => Some(EngineKey::ArrowUp),
        egui::Key::ArrowDown => Some(EngineKey::ArrowDown),
        egui::Key::Home => Some(EngineKey::Home),
        egui::Key::End => Some(EngineKey::End),
        egui::Key::Escape => Some(EngineKey::Escape),
        egui::Key::Delete => Some(EngineKey::Delete),
        egui::Key::Enter => Some(EngineKey::Enter),
        _ => None,
    }
}

/// `egui` scroll deltas point in the content direction; the engine's wheel
/// convention is DOM-like (positive y scrolls down).
pub(super) fn map_wheel(unit: egui::MouseWheelUnit, delta: egui::Vec2) -> WheelDelta {
    match unit {
        egui::MouseWheelUnit::Point => WheelDelta::Pixels {
            x: Css(delta.x),
            y: Css(-delta.y),
        },
        egui::MouseWheelUnit::Line => WheelDelta::Lines {
            x: delta.x,
            y: -delta.y,
        },
        egui::MouseWheelUnit::Page => WheelDelta::Lines {
            x: delta.x * 10.0,
            y: -delta.y * 10.0,
        },
    }
}

pub(super) fn apply_cursor(ctx: &egui::Context, cursor: CursorIcon) {
    ctx.set_cursor_icon(match cursor {
        CursorIcon::Default => egui::CursorIcon::Default,
        CursorIcon::Crosshair => egui::CursorIcon::Crosshair,
        CursorIcon::Grab => egui::CursorIcon::Grab,
        CursorIcon::Grabbing => egui::CursorIcon::Grabbing,
        CursorIcon::EwResize => egui::CursorIcon::ResizeHorizontal,
        CursorIcon::NsResize => egui::CursorIcon::ResizeVertical,
        CursorIcon::Pointer => egui::CursorIcon::PointingHand,
        CursorIcon::Move => egui::CursorIcon::Move,
        _ => egui::CursorIcon::Default,
    });
}

/// Result of one interactive command line.
pub(super) struct LineOutcome {
    pub(super) quit: bool,
    /// Full multiline result or list payload to show in the temporary overlay.
    pub(super) overlay: Option<String>,
    /// Command part that waits for confirmation.
    pub(super) confirm: Option<String>,
}

fn opens_result_overlay(output: &CommandOutput) -> bool {
    output.message.contains('\n')
        || matches!(
            output.payload,
            Some(Payload::DatasetList(_) | Payload::SeriesList(_))
        )
}

fn canonical_command_line(part: &str) -> String {
    let trimmed = part.trim();
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let rest = &trimmed[end..];
    match parse(trimmed) {
        Ok(command) => match find(&command.name) {
            Some(spec) => format!("{}{rest}", spec.name),
            None => trimmed.to_string(),
        },
        Err(_) => trimmed.to_string(),
    }
}

/// Applies one command line and reports overlay/confirm needs.
///
/// `;`-separated commands run in order; an error is reported but does not stop
/// the rest of the line, while `quit` does.
pub(super) fn apply_line_collect(
    core: &mut CoreState,
    status: &mut String,
    line: &str,
) -> LineOutcome {
    let mut messages = Vec::new();
    let mut quit = false;
    let mut overlay = None;
    let mut confirm = None;
    for part in split_sequence(line) {
        if let Ok(parsed) = parse(part)
            && let Some(spec) = find(&parsed.name)
            && let Some(reason) = spec.unavailable_reason_for(core, &parsed)
        {
            messages.push(format!("{}: {reason}", spec.name));
            continue;
        }
        match core.execute(part) {
            Ok(output) => {
                quit |= output.effects.quit;
                if opens_result_overlay(&output) {
                    overlay = Some(output.message.clone());
                }
                messages.push(output.message);
                if quit {
                    break;
                }
            }
            Err(error) => {
                if error.is_confirmation_required() {
                    if confirm.is_none() {
                        confirm = Some(canonical_command_line(part));
                    }
                } else {
                    messages.push(format!("error: {error}"));
                }
            }
        }
    }
    if !messages.is_empty() {
        *status = messages.join("; ");
    }
    LineOutcome {
        quit,
        overlay,
        confirm,
    }
}

/// Applies one command line and returns whether the application should quit.
#[cfg(test)]
pub(super) fn apply_line(core: &mut CoreState, status: &mut String, line: &str) -> bool {
    apply_line_collect(core, status, line).quit
}

/// Keys the command bar consumes before the text field sees them.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct CommandKeys {
    pub(super) escape: bool,
    pub(super) enter: bool,
    pub(super) tab: bool,
    pub(super) shift_tab: bool,
    pub(super) ctrl_n: bool,
    pub(super) ctrl_p: bool,
    pub(super) up: bool,
    pub(super) down: bool,
}

impl CommandKeys {
    pub(super) fn read(ctx: &egui::Context) -> Self {
        Self {
            escape: ctx
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)),
            enter: ctx
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)),
            // `consume_key` ignores extra Shift/Alt, so the specific
            // Shift+Tab binding must be consumed before plain Tab.
            shift_tab: ctx
                .input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab)),
            tab: ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab)),
            ctrl_n: ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::N)),
            ctrl_p: ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::P)),
            up: ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)),
            down: ctx
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)),
        }
    }
}
