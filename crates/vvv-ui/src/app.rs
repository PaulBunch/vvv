// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! `eframe` application window: central chart plus a modal `:` command bar.
//!
//! The chart is rendered by [`vvv_chart::ChartRenderer`] into an `egui`
//! texture. The command bar lives in a fixed-height bottom panel; candidate and
//! detail popups are temporary [`egui::Area`] overlays so the chart viewport
//! never changes size when they appear.

use eframe::egui;
use eframe::egui_wgpu;

use ferrochart_core::geom::{Css, PointCss};
use ferrochart_core::interaction::{
    Button, CursorIcon, GesturePhase, InputEvent, Key as EngineKey, Modifiers, PointerKind,
    WheelDelta,
};

use vvv_chart::theme::GRUVBOX_DARK;
use vvv_chart::{Backend, ChartRenderer};
use vvv_core::CoreState;
use vvv_core::command::CommandSpec;

use crate::UiError;
use crate::paint::ChartBlit;
use crate::prompt::CommandPrompt;
use crate::table::{TableAction, TableFilter, TableState};
use crate::theme;

/// Height of the bottom panel, in points: the `30 px` content row plus the
/// `1 px` top separator. Kept constant between idle and command modes so the
/// chart never jumps.
const BOTTOM_HEIGHT: f32 = theme::CHROME_HEIGHT + 1.0;
/// Table panel width: fixed while empty, the default while populated.
const TABLE_WIDTH: f32 = 400.0;
/// Minimum width of the populated table panel.
const TABLE_MIN_WIDTH: f32 = 240.0;

/// Inputs the cached chart texture was rendered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RenderState {
    width: u32,
    height: u32,
    generation: u64,
}

/// `:` command bar plus chart shell.
pub struct VvvApp {
    core: CoreState,
    prompt: CommandPrompt,
    status: String,
    renderer: ChartRenderer,
    /// GPU blit into egui's pass; `None` keeps the texture-upload fallback.
    gpu_blit: Option<ChartBlit>,
    texture: Option<egui::TextureHandle>,
    rendered: Option<RenderState>,
    quit_requested: bool,
    /// A drag started on the chart keeps receiving pointer events outside it.
    chart_capture: bool,
    /// The pointer is currently over the chart (avoids repeated leaves).
    chart_pointer_inside: bool,
    /// Last pointer cursor from the engine, re-applied while the pointer rests.
    chart_cursor: CursorIcon,
    /// Search and column-visibility state for the data-table panel.
    table_filter: TableFilter,
    /// Selected data-table row (the seam for chart linking).
    table_state: TableState,
    /// The table panel was shown last frame (drives keyboard focus on open).
    table_was_open: bool,
}

impl VvvApp {
    /// Creates the application with an empty domain state.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>, core: CoreState) -> Self {
        theme::apply(&cc.egui_ctx);
        let (renderer, gpu_blit) = if let Some(state) = cc.wgpu_render_state.as_ref() {
            (
                ChartRenderer::with_wgpu(
                    state.instance.clone(),
                    state.adapter.clone(),
                    state.device.clone(),
                    state.queue.clone(),
                ),
                Some(ChartBlit::new(&state.device, state.target_format)),
            )
        } else {
            (ChartRenderer::cpu(), None)
        };
        Self {
            core,
            prompt: CommandPrompt::new(),
            status: String::new(),
            renderer,
            gpu_blit,
            texture: None,
            rendered: None,
            quit_requested: false,
            chart_capture: false,
            chart_pointer_inside: false,
            chart_cursor: CursorIcon::Default,
            table_filter: TableFilter::default(),
            table_state: TableState::default(),
            table_was_open: false,
        }
    }

    fn apply_navigation(&mut self, keys: CommandKeys) {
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

    fn run_line(&mut self, line: &str) {
        self.quit_requested = apply_line(&mut self.core, &mut self.status, line);
    }

    /// Opens the command bar from the `:` key; chart navigation is forwarded
    /// to the engine in [`VvvApp::update_chart`].
    fn handle_chart_input(&mut self, ctx: &egui::Context) {
        if self.prompt.is_active() {
            return;
        }
        // A focused text field (the table search box) owns the keys.
        if ctx.egui_wants_keyboard_input() {
            return;
        }

        if ctx.input(|input| input.key_pressed(egui::Key::Colon)) {
            self.prompt.activate();
            return;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Questionmark)) {
            self.run_line("help");
        }
    }

    fn bottom_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let keys = if self.prompt.is_active() {
            CommandKeys::read(ctx)
        } else {
            CommandKeys::default()
        };

        if keys.escape {
            self.prompt.cancel();
        }
        if self.prompt.is_active() {
            self.apply_navigation(keys);
        }

        // Idle is a concrete wall (chrome); command mode is active editing on
        // the canvas, so it borrows the chart background and text colour.
        let background = if self.prompt.is_active() {
            GRUVBOX_DARK.canvas
        } else {
            GRUVBOX_DARK.chrome
        };
        let panel = egui::Panel::bottom("vvv-bottom")
            .exact_size(BOTTOM_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(theme::color(background))
                    .inner_margin(egui::Margin {
                        left: theme::CHROME_INSET_X as i8,
                        right: theme::CHROME_INSET_X as i8,
                        // `1 px` top margin centres the content in the `30 px`
                        // fill left under the separator line.
                        top: 1,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| {
                if self.prompt.is_active() {
                    self.command_line(ui);
                } else {
                    self.status_bar(ui);
                }
            });
        ui.painter().hline(
            panel.response.rect.x_range(),
            panel.response.rect.top() + 0.5,
            egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator)),
        );

        if !self.prompt.is_active() {
            self.handle_idle_clipboard(ctx, panel.response.rect);
        } else if self.status_copy_requested(ctx) {
            ctx.copy_text(status_clipboard_text(&self.status, &self.core));
        }

        if keys.enter
            && self.prompt.is_active()
            && let Some(line) = self.prompt.take_line()
        {
            self.run_line(&line);
        }
    }

    /// Handles clipboard actions for the bottom bar.
    ///
    /// Middle-click pastes the X11/Wayland PRIMARY selection into a closed
    /// command bar. `Ctrl+C` copies the status line only when no text selection
    /// already owns the copy; `TextEdit` and selectable labels handle their own
    /// selections natively.
    fn handle_idle_clipboard(&mut self, ctx: &egui::Context, panel_rect: egui::Rect) {
        if let Some(text) = ctx.input(|input| middle_click_paste(&input.events, panel_rect)) {
            self.prompt.activate();
            self.prompt.insert_text(&text);
            return;
        }

        if self.status_copy_requested(ctx) {
            ctx.copy_text(status_clipboard_text(&self.status, &self.core));
        }
    }

    /// Whether `Ctrl+C` should copy the status line instead of a selection.
    fn status_copy_requested(&self, ctx: &egui::Context) -> bool {
        let copy = ctx.input(|input| copy_requested(&input.events));
        copy && !has_label_selection(ctx) && !command_input_has_selection(ctx)
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        // Dataset name, a short outcome, and compact stats. The full path and
        // ranges stay in the `Ctrl+C` clipboard text.
        let dataset = dataset_name(&self.core);
        let message = display_status(&self.status);
        let points = status_points(&self.core);
        let annotations = self.core.annotations().len();
        // The table row counter lives here, so it must be computed before the
        // table panel draws; `table_rows` refreshes the matched cache itself.
        let rows = table_rows(&self.core, &mut self.table_filter);
        let message_color = if message.starts_with("error") {
            GRUVBOX_DARK.status_danger
        } else {
            GRUVBOX_DARK.text_primary
        };
        let size = ui.available_size();
        ui.allocate_ui_with_layout(
            size,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Right to left, most stable value first: live updates must not
                // shift the labels at the right edge.
                ui.add(egui::Label::new(
                    egui::RichText::new(points)
                        .font(theme::meta_font())
                        .color(theme::color(GRUVBOX_DARK.text_muted)),
                ));
                ui.add_space(theme::STATUS_GAP);
                if annotations > 0 {
                    ui.add(egui::Label::new(
                        egui::RichText::new(format!("{annotations} ann"))
                            .font(theme::meta_font())
                            .color(theme::color(GRUVBOX_DARK.text_muted)),
                    ));
                    ui.add_space(theme::STATUS_GAP);
                }
                if let Some(rows) = rows {
                    ui.add(egui::Label::new(
                        egui::RichText::new(rows)
                            .font(theme::meta_font())
                            .color(theme::color(GRUVBOX_DARK.text_muted)),
                    ));
                    ui.add_space(theme::STATUS_GAP);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(
                        egui::RichText::new(dataset)
                            .font(theme::meta_font())
                            .color(theme::color(GRUVBOX_DARK.text_primary)),
                    ));
                    ui.add_space(theme::STATUS_GAP);
                    if !message.is_empty() {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(message)
                                    .font(theme::meta_font())
                                    .color(theme::color(message_color)),
                            )
                            .truncate(),
                        );
                    }
                });
            },
        );
    }

    fn command_line(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        ui.allocate_ui_with_layout(
            size,
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let font = theme::ui_font();
                let advance = ui.fonts_mut(|fonts| fonts.glyph_width(&font, ':'));
                let (prompt_rect, prompt_response) = ui
                    .allocate_exact_size(egui::vec2(advance, theme::ROW_UI), egui::Sense::click());

                // Ghost text is view-only until `Right` accepts it. Requiring
                // the caret at the end keeps normal arrow-key editing intact.
                let mut ghost =
                    if command_caret_at_end(ui.ctx(), self.prompt.input().chars().count()) {
                        self.prompt.ghost()
                    } else {
                        None
                    };
                let accepted = ghost.is_some()
                    && ui.input(|input| input.modifiers.is_none())
                    && ui.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                    });
                if accepted {
                    self.prompt.accept_ghost();
                    ghost = None;
                }

                let mut line = self.prompt.input().to_string();
                let width = ui.available_width();
                let output = egui::TextEdit::singleline(&mut line)
                    .id(command_input_id())
                    .lock_focus(true)
                    .font(font.clone())
                    .text_color(theme::color(GRUVBOX_DARK.text_primary))
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .align(egui::Align2::LEFT_CENTER)
                    .min_size(egui::vec2(width, theme::ROW_UI))
                    .desired_width(width)
                    .show(ui);
                if line != self.prompt.input() {
                    self.prompt.set_input(&line);
                }
                if self.prompt.take_caret_to_end() {
                    let end = egui::text::CCursor::new(self.prompt.input().chars().count());
                    let mut state = output.state.clone();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(end)));
                    state.store(ui.ctx(), command_input_id());
                }
                // The prompt glyph sits on the editable text's baseline and
                // occupies exactly one mono cell before the first character.
                let color = theme::color(GRUVBOX_DARK.text_primary);
                let colon = ui
                    .painter()
                    .layout_no_wrap(":".to_owned(), font.clone(), color);
                ui.painter().galley(
                    egui::pos2(prompt_rect.left(), output.galley_pos.y),
                    colon,
                    color,
                );
                if let Some(suffix) = ghost {
                    let ghost_color = theme::color(GRUVBOX_DARK.text_disabled);
                    let ghost_pos = egui::pos2(
                        output.galley_pos.x + output.galley.size().x,
                        output.galley_pos.y,
                    );
                    let ghost =
                        ui.painter()
                            .layout_no_wrap(suffix.to_owned(), font.clone(), ghost_color);
                    ui.painter().galley(ghost_pos, ghost, ghost_color);
                }
                if prompt_response.clicked() {
                    output.response.request_focus();
                }
                // Keep keyboard focus in the command line while it is open.
                output.response.request_focus();
            },
        );
    }

    fn table_panel(&mut self, ui: &mut egui::Ui) {
        let generation = self.core.data_generation();
        let numbers = self.core.row_numbers();
        let pad = self.core.table_pad();
        let (table, columns, query) = self.core.table_panel_parts();
        let has_data = !table.rows.is_empty();

        let panel = egui::Panel::right("vvv-table")
            // Full-bleed content: the rows clip at the window edge, and the
            // search/header separators span the whole panel width.
            .frame(
                egui::Frame::NONE
                    .fill(theme::color(GRUVBOX_DARK.raised))
                    .inner_margin(egui::Margin::ZERO),
            )
            // Draw the structural separator ourselves (below) so it uses the
            // `separator` token without any hover highlight.
            .show_separator_line(false);
        // Empty: a snug fixed width around the placeholder; populated:
        // resizable within an explicit minimum (the boundary stops hard at the
        // minimum).
        let panel = if has_data {
            panel
                .resizable(true)
                .default_size(TABLE_WIDTH)
                .min_size(TABLE_MIN_WIDTH)
        } else {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let text_width = ui
                .painter()
                .layout_no_wrap(
                    crate::table::EMPTY_LABEL.to_owned(),
                    font,
                    egui::Color32::WHITE,
                )
                .size()
                .x;
            panel.resizable(false).exact_size(text_width + 2.0 * 20.0)
        };
        let mut action = None;
        let response = panel.show(ui, |ui| {
            let content = ui.max_rect();
            let view = crate::table::TableView {
                keys: !self.prompt.is_active() && self.table_state.focused,
                numbers,
                pad,
            };
            action = crate::table::show(
                ui,
                table,
                generation,
                query,
                &mut self.table_filter,
                columns,
                &mut self.table_state,
                view,
            );
            content
        });
        // Column visibility is core state; apply the panel's request after the
        // frame so the header and body collapse together.
        if let Some(action) = action {
            match action {
                TableAction::Hide(column) => self.core.table_columns_mut().hide(column),
                TableAction::Toggle(column) => self.core.table_columns_mut().toggle(column),
                TableAction::ShowAll => self.core.table_columns_mut().show_all(),
                TableAction::ToggleNumbers => {
                    self.core.set_row_numbers(!self.core.row_numbers());
                }
            }
        }
        // The content rect is the table's real extent; the panel's own response
        // rect can spill a few pixels past the status bar.
        let rect = response.inner;

        // A press anywhere in the panel moves keyboard focus to its rows.
        let pressed_inside = ui.ctx().input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| rect.contains(pos))
        });
        if pressed_inside {
            self.table_state.focused = true;
        }

        // Structural separator between the chart and the table (ui-style
        // `separator`), drawn without any hover highlight.
        ui.painter().vline(
            rect.left() + 0.5,
            rect.y_range(),
            egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator)),
        );

        if has_data {
            // Use the column-resize cursor (vertical bar with left/right
            // arrows) across the whole hoverable band, matching the hit area
            // egui gives the resize handle (grab radius plus interact radius).
            let grab = ui.style().interaction.resize_grab_radius_side
                + ui.style().interaction.interact_radius;
            if let Some(pos) = ui.ctx().input(|input| input.pointer.hover_pos())
                && (pos.x - rect.left()).abs() <= grab
                && rect.y_range().contains(pos.y)
            {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            }
        }
    }

    fn chart_panel(&mut self, ui: &mut egui::Ui) {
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
    fn collect_chart_events(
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

    /// Returns the Level-1 rect and, when open, the Level-2 card rect.
    fn command_overlay(&self, ctx: &egui::Context) -> (egui::Rect, Option<egui::Rect>) {
        let candidates = self.prompt.candidates();
        let selected = self.prompt.selected_index();
        let highlighted = self.prompt.highlighted();
        let width = ctx.content_rect().width();

        // Measure every card while no card is visible, so the first visible
        // frame already knows its size and does not blink.
        if highlighted.is_none() {
            self.warm_level2(ctx, width);
        }

        // Separate areas keep the Level-1 height limit (`10` rows) independent
        // from the Level-2 card: opening the card never moves or clips Level-1.
        let level_1 = egui::Area::new(egui::Id::unique("vvv-level-1"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(0.0, -BOTTOM_HEIGHT))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                self.level1_grid(ui, &candidates, selected, width);
            });
        // Compute the height instead of reading the response rect: `Area`
        // layout uses the previous frame's size, so a just-changed Level-1
        // would place Level-2 one row too low for a frame and make it jitter.
        let level_1_height = level1_height(candidates.len(), width);

        let level_2 = if let Some(spec) = highlighted {
            // A fresh id per command/width/availability makes `Area` run its
            // sizing pass for the new content instead of constraining it to the
            // previous card's height (which caused a scrollbar on larger cards).
            let card_width = width.min(theme::LEVEL2_MAX_WIDTH);
            let id = level2_area_id(
                spec,
                card_width,
                crate::prompt::availability(spec, &self.core),
            );
            let area = egui::Area::new(id)
                .order(egui::Order::Foreground)
                .fade_in(false)
                .anchor(
                    egui::Align2::LEFT_BOTTOM,
                    egui::vec2(0.0, -(BOTTOM_HEIGHT + level_1_height)),
                )
                .show(ctx, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    self.level2_card(ui, spec, width);
                });
            Some(area.response.rect)
        } else {
            None
        };
        (level_1.response.rect, level_2)
    }

    /// Measures every Level-2 card once per width/state.
    ///
    /// `Area` runs a sizing pass on its first frame; doing it in advance while
    /// no card is visible keeps the first visible frame blink-free.
    fn warm_level2(&self, ctx: &egui::Context, width: f32) {
        let card_width = width.min(theme::LEVEL2_MAX_WIDTH);
        let key = (
            card_width.to_bits(),
            self.core.data_generation(),
            self.core.annotations_generation(),
        );
        let key_id = egui::Id::unique("vvv-level-2-warm");
        if ctx.data(|data| data.get_temp::<(u32, u64, u64)>(key_id)) == Some(key) {
            return;
        }

        for spec in vvv_core::command::catalog() {
            let id = level2_area_id(
                spec,
                card_width,
                crate::prompt::availability(spec, &self.core),
            );
            egui::Area::new(id)
                .order(egui::Order::Foreground)
                .fade_in(false)
                .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(0.0, -BOTTOM_HEIGHT))
                .sizing_pass(true)
                .show(ctx, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    self.level2_card(ui, spec, width);
                });
        }

        ctx.data_mut(|data| data.insert_temp(key_id, key));
    }

    fn level2_card(&self, ui: &mut egui::Ui, spec: &CommandSpec, width: f32) -> egui::Rect {
        let card_width = width.min(theme::LEVEL2_MAX_WIDTH);
        let padding = theme::LEVEL2_PADDING;
        let content_width = (card_width - 2.0 * padding).max(0.0);
        let content_height = (theme::LEVEL2_MAX_HEIGHT - 2.0 * padding).max(theme::LINE_UI);
        let card = ui.scope(|ui| {
            ui.set_max_width(card_width);
            egui::Frame::NONE
                .fill(theme::color(GRUVBOX_DARK.card))
                .inner_margin(egui::Margin::same(padding as i8))
                .show(ui, |ui| {
                    ui.set_width(content_width);
                    // Long descriptions stay readable without pushing the card
                    // over the chart: wrap at the card width and scroll inside
                    // a bounded height. The cap is a reserve; normal catalog
                    // entries never reach it.
                    egui::ScrollArea::vertical()
                        .max_height(content_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(content_width);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            // The card is a compact hint: it shows the catalog
                            // description (the first summary line). Option
                            // details are reserved for `help <command>` and the
                            // future HelpReport view, so a long option summary
                            // never pushes the card past its line reserve.
                            let summary = spec.summary.lines().next().unwrap_or(spec.summary);
                            ui.add(
                                egui::Label::new(level2_text(
                                    summary,
                                    theme::color(GRUVBOX_DARK.card_text),
                                ))
                                .wrap(),
                            );
                            if let Some(args) = arguments_text(spec) {
                                ui.add(
                                    egui::Label::new(level2_text(
                                        format!("Args: {args}"),
                                        theme::color(GRUVBOX_DARK.card_text),
                                    ))
                                    .wrap(),
                                );
                            }
                            if !spec.aliases.is_empty() {
                                ui.add(
                                    egui::Label::new(level2_text(
                                        format!("Aliases: {}", spec.aliases.join(", ")),
                                        theme::color(GRUVBOX_DARK.card_text),
                                    ))
                                    .wrap(),
                                );
                            }
                            if let Some(reason) = crate::prompt::availability(spec, &self.core) {
                                ui.add(
                                    egui::Label::new(level2_text(
                                        format!("Unavailable: {reason}"),
                                        theme::color(GRUVBOX_DARK.card_danger),
                                    ))
                                    .wrap(),
                                );
                            }
                        });
                })
        });
        let rect = card.inner.response.rect;
        let separator = egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator));
        ui.painter()
            .hline(rect.x_range(), rect.top() + 0.5, separator);
        if width > card_width + 0.5 {
            ui.painter()
                .vline(rect.right() - 0.5, rect.y_range(), separator);
        }
        rect
    }

    fn level1_grid(
        &self,
        ui: &mut egui::Ui,
        candidates: &[&'static CommandSpec],
        selected: Option<usize>,
        width: f32,
    ) {
        let grid = egui::Frame::NONE
            .fill(theme::color(GRUVBOX_DARK.raised))
            .show(ui, |ui| {
                ui.set_width(width);
                if candidates.is_empty() {
                    ui.add_sized(
                        [width, theme::ROW_UI],
                        egui::Label::new(
                            egui::RichText::new("no matching commands")
                                .font(theme::ui_font())
                                .color(theme::color(GRUVBOX_DARK.text_muted)),
                        ),
                    );
                    return;
                }

                let available = ui.available_width();
                let columns = candidate_columns(available);
                let rows = candidate_rows(candidates.len(), columns);
                // Draw the rows directly instead of a ScrollArea: a scroll
                // viewport clamps to the Area's previous height and clips the
                // last row. The visible column window scrolls instead.
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                self.level1_rows(
                    ui,
                    candidates,
                    selected,
                    columns,
                    rows,
                    available / columns as f32,
                );
            });
        ui.painter().hline(
            grid.response.rect.x_range(),
            grid.response.rect.top() + 0.5,
            egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator)),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn level1_rows(
        &self,
        ui: &mut egui::Ui,
        candidates: &[&'static CommandSpec],
        selected: Option<usize>,
        columns: usize,
        rows: usize,
        column_width: f32,
    ) {
        let first = first_candidate_column(selected, rows, columns, candidates.len());
        for row in 0..rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for column in 0..columns {
                    let index = (first + column) * rows + row;
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(column_width, theme::ROW_UI),
                        egui::Sense::hover(),
                    );
                    let Some(spec) = candidates.get(index) else {
                        continue;
                    };
                    let dimmed = crate::prompt::availability(spec, &self.core).is_some();
                    let selected = selected == Some(index);
                    let color = if selected {
                        if dimmed {
                            GRUVBOX_DARK.text_muted
                        } else {
                            GRUVBOX_DARK.card_text
                        }
                    } else if dimmed {
                        GRUVBOX_DARK.text_disabled
                    } else {
                        GRUVBOX_DARK.text_primary
                    };
                    let galley = ui.painter().layout_no_wrap(
                        spec.name.to_owned(),
                        theme::ui_font(),
                        theme::color(color),
                    );
                    let center_y = rect.center().y;
                    let text_pos = egui::pos2(
                        rect.left() + theme::CANDIDATE_INSET_X,
                        center_y - galley.size().y * 0.5,
                    );
                    if selected {
                        // Inverted text-width plate (Helix) with the one
                        // accent radius (Zed), no border.
                        let plate = egui::Rect::from_min_max(
                            egui::pos2(text_pos.x - 4.0, center_y - 10.0),
                            egui::pos2(text_pos.x + galley.size().x + 4.0, center_y + 10.0),
                        );
                        let fill = if dimmed {
                            GRUVBOX_DARK.selection
                        } else {
                            GRUVBOX_DARK.card
                        };
                        ui.painter().rect_filled(
                            plate,
                            egui::CornerRadius::same(theme::ACCENT_RADIUS),
                            theme::color(fill),
                        );
                    }
                    ui.painter()
                        .with_clip_rect(rect)
                        .galley(text_pos, galley, theme::color(color));
                }
            });
        }
    }
}

/// `Area` id for the Level-2 card.
///
/// `Area` reuses the previous frame's size for the same id, so the id must
/// change whenever the card content can change: command, wrapped width, or
/// availability reason.
fn level2_area_id(spec: &CommandSpec, card_width: f32, reason: Option<&'static str>) -> egui::Id {
    egui::Id::unique(("vvv-level-2", spec.name, card_width.to_bits(), reason))
}

/// Level-2 text with the shared line height.
fn level2_text(text: impl Into<String>, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .font(theme::ui_font())
        .line_height(Some(theme::LINE_UI))
        .color(color)
}

/// Argument signature without repeating the command name.
fn arguments_text(spec: &CommandSpec) -> Option<&str> {
    let args = spec.syntax.strip_prefix(spec.name)?.trim();
    (!args.is_empty()).then_some(args)
}

/// Equal columns that fill the window without a partial column.
fn candidate_columns(width: f32) -> usize {
    (width / 320.0).ceil().max(1.0) as usize
}

/// Rows per visible column: balanced while the catalog fits, capped at
/// [`theme::CANDIDATE_ROWS`].
fn candidate_rows(candidates: usize, columns: usize) -> usize {
    if candidates == 0 || columns == 0 {
        return 1;
    }
    candidates.div_ceil(columns).clamp(1, theme::CANDIDATE_ROWS)
}

/// First logical column of the visible window.
///
/// The selection stays in view; once it leaves the first screen of columns it
/// stays at the right edge, so the next `Tab` scrolls exactly one column.
fn first_candidate_column(
    selected: Option<usize>,
    rows: usize,
    columns: usize,
    candidates: usize,
) -> usize {
    if rows == 0 || columns == 0 {
        return 0;
    }
    let total_columns = candidates.div_ceil(rows);
    let selected_column = selected.unwrap_or(0) / rows;
    let first = selected_column.saturating_sub(columns.saturating_sub(1));
    first.min(total_columns.saturating_sub(columns))
}

/// Deterministic Level-1 height so Level-2 anchors without a frame lag.
fn level1_height(candidates: usize, width: f32) -> f32 {
    if candidates == 0 {
        return theme::ROW_UI;
    }
    let columns = candidate_columns(width);
    candidate_rows(candidates, columns) as f32 * theme::ROW_UI
}

impl eframe::App for VvvApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_chart_input(&ctx);
        // Opening the panel focuses its rows; closing it drops that focus.
        let open = self.core.show_table();
        if !open {
            self.table_state.focused = false;
        } else if !self.table_was_open {
            self.table_state.focused = true;
        }
        self.table_was_open = open;
        self.bottom_panel(ui, &ctx);
        if open {
            self.table_panel(ui);
        }
        self.chart_panel(ui);
        if self.prompt.is_active() {
            let _ = self.command_overlay(&ctx);
        }
        if self.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Converts one `egui` event over the chart into zero or more engine events.
#[allow(clippy::too_many_arguments)]
fn map_chart_event(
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

fn map_pos(pos: egui::Pos2, rect: egui::Rect, pixels_per_point: f32) -> PointCss {
    PointCss {
        x: (pos.x - rect.min.x) * pixels_per_point,
        y: (pos.y - rect.min.y) * pixels_per_point,
    }
}

fn map_modifiers(mods: egui::Modifiers) -> Modifiers {
    Modifiers {
        shift: mods.shift,
        ctrl: mods.ctrl,
        alt: mods.alt,
        meta: mods.command,
    }
}

fn map_button(button: egui::PointerButton) -> Option<Button> {
    match button {
        egui::PointerButton::Primary => Some(Button::Left),
        egui::PointerButton::Secondary => Some(Button::Right),
        egui::PointerButton::Middle => Some(Button::Middle),
        egui::PointerButton::Extra1 | egui::PointerButton::Extra2 => None,
    }
}

fn map_key(key: egui::Key) -> Option<EngineKey> {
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
fn map_wheel(unit: egui::MouseWheelUnit, delta: egui::Vec2) -> WheelDelta {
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

fn apply_cursor(ctx: &egui::Context, cursor: CursorIcon) {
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
fn apply_line(core: &mut CoreState, status: &mut String, line: &str) -> bool {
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

/// Dataset basename for the status bar; the full path stays in the clipboard.
fn dataset_name(core: &CoreState) -> String {
    core.dataset_path()
        .and_then(|path| path.file_name())
        .map_or_else(
            || "no dataset".to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
}

/// Short one-line outcome; path-carrying messages keep only the basename.
fn display_status(status: &str) -> String {
    let line = status.lines().next().unwrap_or("");
    if let Some(path) = line.strip_prefix("opened ") {
        return format!("opened {}", file_name(path));
    }
    if let Some(path) = line.strip_prefix("loaded session ") {
        return format!("loaded {}", file_name(path));
    }
    line.to_string()
}

fn file_name(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

/// Compact point count: the most stable status number, so it sits at the right
/// edge of the status bar.
fn status_points(core: &CoreState) -> String {
    format!("{} pts", core.point_count())
}

/// `matched/total rows` for the status bar, only while the table panel is
/// shown with data; `None` otherwise.
fn table_rows(core: &CoreState, filter: &mut TableFilter) -> Option<String> {
    if !core.show_table() {
        return None;
    }
    let table = core.table();
    if table.rows.is_empty() {
        return None;
    }
    filter.refresh(
        core.table_search(),
        table,
        core.table_columns(),
        core.data_generation(),
    );
    Some(format!(
        "{}/{} rows",
        filter.matched().len(),
        table.rows.len()
    ))
}

/// Full context for the `Ctrl+C` clipboard text.
fn context_text(core: &CoreState) -> String {
    let dataset = core
        .dataset_path()
        .map_or_else(|| "<none>".to_string(), |path| path.display().to_string());
    let viewport = core.viewport();
    let mut text = format!(
        "{} | points {} | x [{:.3}, {:.3}] y [{:.3}, {:.3}]",
        dataset,
        core.point_count(),
        viewport.x_min,
        viewport.x_max,
        viewport.y_min,
        viewport.y_max
    );
    let annotations = core.annotations().len();
    if annotations > 0 {
        text.push_str(&format!(" | annotations {annotations}"));
    }
    text
}

/// Text copied by `Ctrl+C` when no text selection owns the copy.
fn status_clipboard_text(status: &str, core: &CoreState) -> String {
    let message = if status.is_empty() { "ready" } else { status };
    format!("{} | {}", message.replace('\n', " | "), context_text(core))
}

/// Whether this pass saw a copy request. `egui-winit` turns `Ctrl+C` into
/// [`egui::Event::Copy`] before the text field sees a key event.
fn copy_requested(events: &[egui::Event]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, egui::Event::Copy))
}

/// PRIMARY-selection text from a middle click inside `rect`.
fn middle_click_paste(events: &[egui::Event], rect: egui::Rect) -> Option<String> {
    events.iter().find_map(|event| match event {
        egui::Event::MiddleClickPaste { pos, text } if rect.contains(*pos) && !text.is_empty() => {
            Some(text.clone())
        }
        _ => None,
    })
}

/// Whether the user has a label text selection that owns the copy request.
fn has_label_selection(ctx: &egui::Context) -> bool {
    ctx.plugin_opt::<egui::text_selection::LabelSelectionState>()
        .is_some_and(|plugin| plugin.lock().has_selection())
}

/// Stable id of the command input widget.
fn command_input_id() -> egui::Id {
    egui::Id::unique("vvv-command-input")
}

/// Whether the command input holds a non-empty text selection.
fn command_input_has_selection(ctx: &egui::Context) -> bool {
    egui::widgets::text_edit::TextEditState::load(ctx, command_input_id())
        .and_then(|state| state.cursor.char_range())
        .is_some_and(|range| !range.is_empty())
}

/// Whether the command input has no selection and its caret is at `len`.
fn command_caret_at_end(ctx: &egui::Context, len: usize) -> bool {
    egui::widgets::text_edit::TextEditState::load(ctx, command_input_id())
        .and_then(|state| state.cursor.char_range())
        .is_none_or(|range| range.is_empty() && range.primary.index.0 == len)
}

/// Keys the command bar consumes before the text field sees them.
#[derive(Debug, Default, Clone, Copy)]
struct CommandKeys {
    escape: bool,
    enter: bool,
    tab: bool,
    shift_tab: bool,
    ctrl_n: bool,
    ctrl_p: bool,
    up: bool,
    down: bool,
}

impl CommandKeys {
    fn read(ctx: &egui::Context) -> Self {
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

/// Launches the GUI window.
///
/// # Errors
///
/// A [`UiError`] when the native window or graphics context cannot be created.
pub fn launch_gui(core: CoreState) -> Result<(), UiError> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("vvv")
            .with_inner_size([960.0, 600.0]),
        // The blit pipeline is built for egui's pass without MSAA or depth.
        multisampling: 0,
        depth_buffer: 0,
        ..Default::default()
    };

    eframe::run_native(
        "vvv",
        options,
        Box::new(move |cc| Ok(Box::new(VvvApp::new(cc, core)) as Box<dyn eframe::App>)),
    )
    .map_err(|error| UiError::new(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(value: &str) -> String {
        let mut quoted = String::from("\"");
        for ch in value.chars() {
            if ch == '"' || ch == '\\' {
                quoted.push('\\');
            }
            quoted.push(ch);
        }
        quoted.push('"');
        quoted
    }

    fn render_core(core: &CoreState, renderer: &mut ChartRenderer) -> Result<Vec<u8>, String> {
        let data = core.data().ok_or("no dataset")?;
        let prepared = if data.has_bars() {
            renderer.prepare_chart(
                data,
                core.data_generation(),
                core.presentation_revision(),
                core.chart_style(),
                320,
                200,
                1.0,
            )
        } else {
            renderer.prepare_plot(
                data,
                core.data_generation(),
                core.presentation_revision(),
                core.chart_style(),
                320,
                200,
            )
        };
        prepared.map_err(|error| error.to_string())?;
        renderer
            .apply_core_view_state(core.view_state(), core.viewport_revision())
            .map_err(|error| error.to_string())?;
        renderer
            .apply_annotations(
                core.annotations(),
                core.annotations_generation(),
                core.data_generation(),
            )
            .map_err(|error| error.to_string())?;
        renderer
            .render_frame(0.0)
            .map_err(|error| error.to_string())?;
        renderer.rgba().map_err(|error| error.to_string())
    }

    fn open_series_fixture(core: &mut CoreState, status: &mut String) {
        let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
        apply_line(core, status, &format!("open {} x=x y=y", quote(&path)));
    }

    #[test]
    fn ohlc_dataset_renders_candles_and_volume() -> Result<(), String> {
        let mut core = CoreState::new();
        let mut status = String::new();
        let path = format!(
            "{}/../vvv-core/tests/fixtures/ohlc.csv",
            env!("CARGO_MANIFEST_DIR")
        );
        apply_line(
            &mut core,
            &mut status,
            &format!(
                "open {} ohlc=open,high,low,close volume=volume",
                quote(&path)
            ),
        );
        assert!(core.data().is_some_and(|data| data.has_bars()));

        let mut renderer = ChartRenderer::cpu();
        let rgba = render_core(&core, &mut renderer)?;
        assert_eq!(rgba.len(), 320 * 200 * 4);
        Ok(())
    }

    #[test]
    fn chart_grid_command_redraws_without_a_new_dataset() -> Result<(), String> {
        let mut core = CoreState::new();
        let mut status = String::new();
        open_series_fixture(&mut core, &mut status);
        let data_generation = core.data_generation();
        let mut renderer = ChartRenderer::cpu();
        let before = render_core(&core, &mut renderer)?;

        apply_line(&mut core, &mut status, "chart grid=false");
        assert_eq!(core.chart_style().x.grid, Some(false));
        assert_eq!(core.chart_style().left.grid, Some(false));
        assert_eq!(core.chart_style().right.grid, Some(false));
        assert_eq!(
            core.data_generation(),
            data_generation,
            "a chart command must not reload the dataset"
        );

        let after = render_core(&core, &mut renderer)?;
        assert_ne!(before, after, "grid=false must change the rendered frame");
        Ok(())
    }

    #[test]
    fn chart_axes_x_grid_command_redraws_without_a_new_dataset() -> Result<(), String> {
        let mut core = CoreState::new();
        let mut status = String::new();
        open_series_fixture(&mut core, &mut status);
        let data_generation = core.data_generation();
        let mut renderer = ChartRenderer::cpu();
        let before = render_core(&core, &mut renderer)?;

        apply_line(&mut core, &mut status, "chart axes=x grid=false");
        assert_eq!(core.chart_style().x.grid, Some(false));
        assert_eq!(core.chart_style().right.grid, None);
        assert_eq!(core.data_generation(), data_generation);

        let after = render_core(&core, &mut renderer)?;
        assert_ne!(
            before, after,
            "axes=x grid=false must change the rendered frame"
        );
        Ok(())
    }

    #[test]
    fn chart_series_command_reaches_mark_options() -> Result<(), String> {
        let mut core = CoreState::new();
        let mut status = String::new();
        open_series_fixture(&mut core, &mut status);
        let data_generation = core.data_generation();
        let mut renderer = ChartRenderer::cpu();
        let before = render_core(&core, &mut renderer)?;

        apply_line(&mut core, &mut status, "chart series=y mark=scatter");
        assert_eq!(core.data_generation(), data_generation);
        assert_eq!(
            core.data()
                .and_then(|data| data.series.first())
                .map(|series| series.presentation.mark),
            Some(vvv_core::MarkKind::Scatter)
        );

        let after = render_core(&core, &mut renderer)?;
        assert_ne!(before, after, "mark=scatter must reach mark options");
        Ok(())
    }

    #[test]
    fn view_mode_command_reaches_the_renderer() -> Result<(), String> {
        let mut core = CoreState::new();
        let mut status = String::new();
        open_series_fixture(&mut core, &mut status);
        let mut renderer = ChartRenderer::cpu();
        render_core(&core, &mut renderer)?;
        assert!(renderer.y_auto(), "open leaves the right axis automatic");

        apply_line(&mut core, &mut status, "view axis=right mode=manual");
        assert_eq!(
            core.axis_view(vvv_core::ViewAxis::Right).mode,
            vvv_core::ViewMode::Manual
        );

        // Manual mode keeps the current range, so the pixels may match the
        // auto fit; the plot's mode flag is the observable that changed.
        render_core(&core, &mut renderer)?;
        assert!(!renderer.y_auto(), "manual right axis must reach the plot");
        Ok(())
    }

    #[test]
    fn apply_line_reports_success_and_quit() {
        let mut core = CoreState::new();
        let mut status = String::new();
        let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));

        assert!(!apply_line(
            &mut core,
            &mut status,
            &format!("open {}", quote(&path))
        ));
        assert_eq!(status, format!("opened {path}"));
        assert_eq!(core.point_count(), 3);

        assert!(apply_line(&mut core, &mut status, "quit"));
        assert_eq!(status, "quit");
    }

    #[test]
    fn apply_line_reports_errors() {
        let mut core = CoreState::new();
        let mut status = String::new();

        assert!(!apply_line(&mut core, &mut status, "bogus"));
        assert!(status.starts_with("error:"));
    }

    #[test]
    fn apply_line_runs_semicolon_sequences_and_stops_at_quit() {
        let mut core = CoreState::new();
        let mut status = String::new();

        assert!(!apply_line(
            &mut core,
            &mut status,
            "vline 1; bogus; vline 2"
        ));
        assert_eq!(core.annotations().len(), 2);
        assert!(status.contains("vertical line at 1"));
        assert!(status.contains("error:"));
        assert!(status.contains("vertical line at 2"));

        assert!(apply_line(&mut core, &mut status, "vline 3; quit; vline 4"));
        assert_eq!(core.annotations().len(), 3);
        assert_eq!(status, "vertical line at 3; quit");
    }

    #[test]
    fn context_text_summarises_core_state() {
        let core = CoreState::new();
        let text = context_text(&core);
        assert!(text.contains("<none>"));
        assert!(text.contains("points 0"));
        assert!(!text.contains("annotations"));
    }

    #[test]
    fn status_bar_shows_a_short_dataset_and_outcome() {
        let core = CoreState::new();
        assert_eq!(dataset_name(&core), "no dataset");
        assert_eq!(status_points(&core), "0 pts");
        assert_eq!(display_status("opened data/btc.csv"), "opened btc.csv");
        assert_eq!(
            display_status("loaded session runs/a.vvvs"),
            "loaded a.vvvs"
        );
        assert_eq!(display_status("error: bad\nsecond"), "error: bad");
        assert_eq!(display_status(""), "");

        let mut annotated = CoreState::new();
        let _ = annotated.execute("vline 42");
        assert_eq!(annotated.annotations().len(), 1);
    }

    #[test]
    fn table_rows_counts_matches_only_while_the_table_is_shown() {
        let mut core = CoreState::new();
        let mut filter = TableFilter::default();
        assert_eq!(table_rows(&core, &mut filter), None);

        let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
        assert!(core.execute(&format!("open {}", quote(&path))).is_ok());
        let total = core.table().rows.len();
        assert!(total > 0, "fixture filled no table rows");
        assert_eq!(table_rows(&core, &mut filter), None, "hidden table");

        assert!(core.execute("table").is_ok());
        assert_eq!(
            table_rows(&core, &mut filter),
            Some(format!("{total}/{total} rows"))
        );

        core.set_table_search("no-such-cell");
        assert_eq!(
            table_rows(&core, &mut filter),
            Some(format!("0/{total} rows"))
        );
        assert!(filter.matched().is_empty());
    }

    #[test]
    fn context_text_lists_annotations_when_present() {
        let mut core = CoreState::new();
        let _ = core.execute("vline 42");
        let text = context_text(&core);
        assert!(text.contains("annotations 1"));
    }

    #[test]
    fn gpu_path_paints_through_callback() -> Result<(), Box<dyn std::error::Error>> {
        let renderer = ChartRenderer::new();
        if renderer.backend() != Backend::Wgpu {
            return Ok(());
        }
        let Some(device) = renderer.device().cloned() else {
            return Ok(());
        };
        let blit = ChartBlit::new(&device, eframe::egui_wgpu::wgpu::TextureFormat::Bgra8Unorm);
        let mut app = VvvApp {
            core: CoreState::new(),
            prompt: CommandPrompt::new(),
            status: String::new(),
            renderer,
            gpu_blit: Some(blit),
            texture: None,
            rendered: None,
            quit_requested: false,
            chart_capture: false,
            chart_pointer_inside: false,
            chart_cursor: CursorIcon::Default,
            table_filter: TableFilter::default(),
            table_state: TableState::default(),
            table_was_open: false,
        };

        let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
        app.core.execute(&format!("open {}", quote(&path)))?;

        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| app.chart_panel(ui));
        output.textures_delta.clear();

        assert!(app.texture.is_none(), "GPU path uploaded an egui texture");
        let painted = output
            .shapes
            .iter()
            .any(|clipped| matches!(&clipped.shape, egui::Shape::Callback(_)));
        assert!(painted, "GPU path did not add a paint callback");
        Ok(())
    }

    #[test]
    fn render_state_invalidates_on_size_or_generation() {
        let base = RenderState {
            width: 100,
            height: 50,
            generation: 1,
        };
        assert_eq!(
            Some(base),
            Some(RenderState {
                width: 100,
                height: 50,
                generation: 1,
            })
        );
        assert_ne!(
            Some(base),
            Some(RenderState {
                width: 101,
                height: 50,
                generation: 1,
            })
        );
        assert_ne!(
            Some(base),
            Some(RenderState {
                width: 100,
                height: 50,
                generation: 2,
            })
        );
    }

    #[test]
    fn generation_changes_on_open_and_viewport() {
        let mut core = CoreState::new();
        let initial = core.generation();
        let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));

        assert!(core.execute(&format!("open {}", quote(&path))).is_ok());
        let opened = core.generation();
        assert!(opened > initial);

        assert!(core.execute("zoom 1.5").is_ok());
        assert!(core.generation() > opened);
    }

    #[test]
    fn chart_panel_redraws_after_open() {
        let mut app = VvvApp {
            core: CoreState::new(),
            prompt: CommandPrompt::new(),
            status: String::new(),
            renderer: ChartRenderer::cpu(),
            gpu_blit: None,
            texture: None,
            rendered: None,
            quit_requested: false,
            chart_capture: false,
            chart_pointer_inside: false,
            chart_cursor: CursorIcon::Default,
            table_filter: TableFilter::default(),
            table_state: TableState::default(),
            table_was_open: false,
        };
        let ctx = egui::Context::default();
        let raw_input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            ..egui::RawInput::default()
        };

        // First frame: no dataset, so the chart is empty.
        let mut first = ctx.run_ui(raw_input(), |ui| {
            let ctx = ui.ctx().clone();
            app.handle_chart_input(&ctx);
            app.bottom_panel(ui, &ctx);
            app.chart_panel(ui);
        });
        first.textures_delta.clear();
        assert!(app.texture.is_some(), "empty chart texture missing");

        // `:open` in the command bar, then the next frame must show the series.
        let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
        assert!(app.core.execute(&format!("open {}", quote(&path))).is_ok());
        let mut second = ctx.run_ui(raw_input(), |ui| {
            let ctx = ui.ctx().clone();
            app.handle_chart_input(&ctx);
            app.bottom_panel(ui, &ctx);
            app.chart_panel(ui);
        });

        let texture = app.texture.as_ref().expect("chart texture");
        let deltas = second
            .textures_delta
            .set
            .get(&texture.id())
            .expect("texture upload");
        let image = deltas.last().expect("image delta");
        assert!(
            image.image.size()[0] > 100 && image.image.size()[1] > 100,
            "chart texture is too small: {:?}",
            image.image.size()
        );
        let egui::ImageData::Color(color) = &image.image;
        // The first series colour changed with the palette; detect it instead
        // of a hard-coded hue so the test follows the theme.
        let line = GRUVBOX_DARK.series[0];
        let near = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs() < 40;
        let series = color
            .pixels
            .iter()
            .filter(|p| near(p.r(), line.r) && near(p.g(), line.g) && near(p.b(), line.b))
            .count();
        assert!(series > 0, "chart texture has no series pixels");

        let painted = second.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Mesh(mesh)
                if mesh.texture_id == texture.id() && mesh.vertices.len() == 4)
        });
        assert!(painted, "chart texture is not painted");
        second.textures_delta.clear();
    }

    #[test]
    fn status_clipboard_text_includes_status_and_context() {
        let core = CoreState::new();
        let ready = status_clipboard_text("", &core);
        assert!(ready.starts_with("ready | "));
        assert!(ready.contains("<none>"));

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

    fn chart_rect() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0))
    }

    fn test_app() -> VvvApp {
        VvvApp {
            core: CoreState::new(),
            prompt: CommandPrompt::new(),
            status: String::new(),
            renderer: ChartRenderer::cpu(),
            gpu_blit: None,
            texture: None,
            rendered: None,
            quit_requested: false,
            chart_capture: false,
            chart_pointer_inside: false,
            chart_cursor: CursorIcon::Default,
            table_filter: TableFilter::default(),
            table_state: TableState::default(),
            table_was_open: false,
        }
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

    #[test]
    fn level_2_area_id_changes_with_content_inputs() {
        let status = vvv_core::command::find("status").expect("status");
        let save = vvv_core::command::find("save").expect("save");
        let reason = Some("No dataset loaded");

        assert_ne!(
            level2_area_id(status, 400.0, None),
            level2_area_id(save, 400.0, None)
        );
        assert_ne!(
            level2_area_id(save, 400.0, None),
            level2_area_id(save, 400.0, reason)
        );
        assert_ne!(
            level2_area_id(save, 400.0, reason),
            level2_area_id(save, 500.0, reason)
        );
        assert_eq!(
            level2_area_id(save, 400.0, reason),
            level2_area_id(save, 400.0, reason)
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

        let open = render("open");
        let save = render("save");
        assert!(
            save.height() > open.height(),
            "open: {}, save: {}",
            open.height(),
            save.height()
        );
        let expected = 5.0 * theme::LINE_UI + 2.0 * theme::LEVEL2_PADDING;
        assert!(
            (save.height() - expected).abs() < 0.5,
            "save height: {}",
            save.height()
        );
    }

    #[test]
    fn level_2_arguments_strip_the_command_name() {
        let vline = vvv_core::command::find("vline").expect("vline");
        assert_eq!(arguments_text(vline), Some("<x> [label=<text>] [axis=x]"));

        let fit = vvv_core::command::find("fit").expect("fit");
        assert_eq!(arguments_text(fit), Some("[axes=<id>[,<id>...]]"));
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
            tallest < theme::LEVEL2_MAX_HEIGHT,
            "tallest card: {tallest}"
        );
    }

    #[test]
    fn save_card_uses_the_shared_line_height() {
        let app = test_app();
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let save = vvv_core::command::find("save").expect("save");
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
            rect = app.level2_card(ui, save, 1000.0);
        });
        output.textures_delta.clear();

        let expected = 4.0 * theme::LINE_UI + 2.0 * theme::LEVEL2_PADDING;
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
            name: "save",
            aliases: &[],
            syntax: "save [path]",
            summary,
            category: vvv_core::command::Category::DataSession,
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
}
