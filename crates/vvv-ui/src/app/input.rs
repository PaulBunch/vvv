// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Input bridge: command-line execution and the `egui` event translation that
//! the engines consume. Navigation math itself stays in the engines.

use eframe::egui;

use ferrochart_core::geom::{Css, PointCss};
use ferrochart_core::interaction::{
    Button, CursorIcon, GesturePhase, InputEvent, Key as EngineKey, Modifiers, PointerKind,
    WheelDelta,
};

use vvv_core::{CoreState, KeyboardFocus};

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
        self.quit_requested = apply_line(&mut self.core, &mut self.status, line);
    }

    /// Opens the command bar from the `:` key; chart navigation is forwarded
    /// to the engine in [`VvvApp::update_chart`].
    pub(super) fn handle_chart_input(&mut self, ctx: &egui::Context) {
        if self.prompt.is_active() {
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

/// Applies one command line and stores its human-readable outcome in `status`.
///
/// `;`-separated commands run in order; an error is reported but does not stop
/// the rest of the line, while `quit` does.
///
/// Returns `true` when a command asked the application to quit.
pub(super) fn apply_line(core: &mut CoreState, status: &mut String, line: &str) -> bool {
    let mut messages = Vec::new();
    let mut quit = false;
    for result in core.execute_sequence(line) {
        match result {
            Ok(output) => {
                quit |= output.effects.quit;
                messages.push(output.message);
            }
            Err(error) => messages.push(format!("error: {error}")),
        }
    }
    if !messages.is_empty() {
        *status = messages.join("; ");
    }
    quit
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
