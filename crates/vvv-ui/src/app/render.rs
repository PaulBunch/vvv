// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart panel: cached texture or GPU blit, core viewport sync, and the
//! translation of this frame's `egui` events into engine input.

use eframe::egui;
use eframe::egui_wgpu;

use ferrochart_core::interaction::{Button, CursorIcon, InputEvent};

use vvv_chart::Backend;
use vvv_chart::theme::GRUVBOX_DARK;

use crate::theme;

use super::VvvApp;
use super::input::{apply_cursor, map_chart_event, map_modifiers, map_pos};

/// Inputs the cached chart texture was rendered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RenderState {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) generation: u64,
}

impl VvvApp {
    pub(super) fn chart_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::color(GRUVBOX_DARK.canvas)))
            .show(ui, |ui| {
                let rect = ui.max_rect().shrink(theme::CHART_INSET);
                // Clicking the chart hands the keyboard back to chart navigation.
                let pressed_inside = ui.ctx().input(|input| {
                    input.pointer.any_pressed()
                        && input
                            .pointer
                            .interact_pos()
                            .is_some_and(|pos| rect.contains(pos))
                });
                if pressed_inside {
                    self.table_state.focused = false;
                    if self.core.keyboard_focus() == vvv_core::KeyboardFocus::Table {
                        self.core.set_keyboard_focus(vvv_core::KeyboardFocus::Chart);
                    }
                }
                let pixels_per_point = ui.ctx().pixels_per_point();
                let width = (rect.width() * pixels_per_point).round().max(1.0) as u32;
                let height = (rect.height() * pixels_per_point).round().max(1.0) as u32;

                self.update_chart(ui.ctx(), rect, width, height);

                let mut painted = false;
                if self.renderer.backend() == Backend::Wgpu
                    && let Some(blit) = self.gpu_blit.as_mut()
                    && let Some(paint) = blit.paint(&self.renderer)
                {
                    ui.painter()
                        .add(egui_wgpu::Callback::new_paint_callback(rect, paint));
                    painted = true;
                }
                if !painted && let Some(texture) = &self.texture {
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    ui.painter()
                        .image(texture.id(), rect, uv, egui::Color32::WHITE);
                }

                if self.core.point_count() == 0 {
                    let painter = ui.painter().with_clip_rect(rect);
                    let color = theme::color(GRUVBOX_DARK.text_secondary);
                    let mut job = egui::text::LayoutJob {
                        halign: egui::Align::Center,
                        wrap: egui::text::TextWrapping {
                            max_width: rect.width().max(1.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    job.append(
                        "No dataset loaded - press : to open a CSV",
                        0.0,
                        egui::text::TextFormat {
                            font_id: theme::ui_font(),
                            color,
                            ..Default::default()
                        },
                    );
                    let galley = painter.layout_job(job);
                    let pos = rect.center() - galley.rect.center().to_vec2();
                    painter.galley(pos, galley, color);
                }
            });
    }

    /// Synchronizes the desired core viewport, forwards input, renders when
    /// needed and reads the live engine viewport back.
    fn update_chart(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        width: u32,
        height: u32,
    ) -> bool {
        let max_side = ctx.input(|input| input.max_texture_side).max(1) as u32;
        let width = width.clamp(1, max_side);
        let height = height.clamp(1, max_side);
        let events = self.collect_chart_events(ctx, rect, ctx.pixels_per_point());
        let state = RenderState {
            width,
            height,
            generation: self.core.generation(),
        };
        if self.rendered == Some(state) && events.is_empty() && !self.renderer.needs_redraw() {
            // Keep the axis resize cursor while the pointer rests on an axis;
            // egui resets the OS cursor every frame otherwise.
            if !self.prompt.is_active() && self.chart_pointer_inside {
                apply_cursor(ctx, self.chart_cursor);
            }
            return false;
        }

        let now_ms = ctx.input(|input| input.time * 1000.0);
        let has_data = self.core.data().is_some_and(|data| data.point_count() > 0);
        if has_data {
            if let Some(data) = self.core.data() {
                let prepared = if data.has_bars() {
                    self.renderer.prepare_chart(
                        data,
                        self.core.data_generation(),
                        self.core.presentation_revision(),
                        self.core.chart_style(),
                        width,
                        height,
                        ctx.pixels_per_point(),
                    )
                } else {
                    self.renderer.prepare_plot(
                        data,
                        self.core.data_generation(),
                        self.core.presentation_revision(),
                        self.core.chart_style(),
                        width,
                        height,
                    )
                };
                if prepared.is_err() {
                    return false;
                }
            }
            if self
                .renderer
                .apply_core_view_state(self.core.view_state(), self.core.viewport_revision())
                .is_err()
            {
                return false;
            }
            if self
                .renderer
                .apply_annotations(
                    self.core.annotations(),
                    self.core.annotations_generation(),
                    self.core.data_generation(),
                )
                .is_err()
            {
                return false;
            }
            let mut pointer_event = false;
            for event in events {
                let is_pointer = matches!(
                    &event,
                    InputEvent::PointerMove { .. }
                        | InputEvent::PointerDown { .. }
                        | InputEvent::PointerUp { .. }
                        | InputEvent::PointerCancel { .. }
                        | InputEvent::PointerLeave
                        | InputEvent::DoubleClick { .. }
                );
                let result = self.renderer.handle_input(event);
                if is_pointer {
                    self.chart_cursor = result.cursor;
                    pointer_event = true;
                }
            }
            if !self.prompt.is_active() && (self.chart_pointer_inside || pointer_event) {
                apply_cursor(ctx, self.chart_cursor);
            }
            if self.renderer.render_frame(now_ms).is_err() {
                return false;
            }
            if let Some(live) = self.renderer.take_engine_view_state() {
                self.core.record_engine_view_state(live);
                ctx.request_repaint();
            }
        } else {
            self.chart_capture = false;
            self.chart_pointer_inside = false;
            self.chart_cursor = CursorIcon::Default;
            if self.renderer.render_empty(width, height).is_err() {
                return false;
            }
        }

        if self.renderer.backend() == Backend::Wgpu && self.gpu_blit.is_some() {
            // The callback samples the offscreen texture directly; never read
            // it back to CPU or upload it as an egui texture.
            self.texture = None;
            self.rendered = Some(state);
            if self.renderer.needs_redraw() {
                ctx.request_repaint();
            }
            return true;
        }

        let Ok(rgba) = self.renderer.rgba() else {
            return false;
        };
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return false;
        }

        let image =
            egui::ColorImage::from_rgba_premultiplied([width as usize, height as usize], &rgba);
        self.texture = Some(ctx.load_texture("vvv-chart", image, egui::TextureOptions::LINEAR));
        self.rendered = Some(state);
        if self.renderer.needs_redraw() {
            ctx.request_repaint();
        }
        true
    }

    /// Converts this frame's `egui` events over the chart into engine input.
    pub(super) fn collect_chart_events(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        pixels_per_point: f32,
    ) -> Vec<InputEvent> {
        let mut events = Vec::new();
        if self.prompt.is_active() {
            if self.chart_capture {
                events.push(InputEvent::PointerCancel { id: 0 });
                self.chart_capture = false;
            }
            self.chart_pointer_inside = false;
            return events;
        }

        let time_ms = ctx.input(|input| input.time * 1000.0);
        // A focused text field (e.g. the table search) owns the keyboard; do not
        // also forward its arrow keys to the chart.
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
                    &mut self.chart_capture,
                    &mut self.chart_pointer_inside,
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
