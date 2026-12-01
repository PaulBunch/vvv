// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! `eframe` application window: central chart plus a modal `:` command bar.
//!
//! The chart is rendered by [`vvv_chart::ChartRenderer`] into an `egui`
//! texture. The command bar lives in a fixed-height bottom panel; candidate and
//! detail popups are temporary [`egui::Area`] overlays so the chart viewport
//! never changes size when they appear.

use eframe::egui;

use vvv_chart::ChartRenderer;
use vvv_core::CoreState;
use vvv_core::command::CommandSpec;

use crate::UiError;
use crate::prompt::CommandPrompt;

/// Height of the bottom panel, in points. Kept constant between idle and
/// command modes so the chart never jumps.
const BOTTOM_HEIGHT: f32 = 30.0;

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
    texture: Option<egui::TextureHandle>,
    rendered: Option<RenderState>,
    quit_requested: bool,
}

impl VvvApp {
    /// Creates the application with an empty domain state.
    #[must_use]
    pub fn new(_cc: &eframe::CreationContext<'_>, core: CoreState) -> Self {
        Self {
            core,
            prompt: CommandPrompt::new(),
            status: String::new(),
            renderer: ChartRenderer::new(),
            texture: None,
            rendered: None,
            quit_requested: false,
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

    fn run_quiet(&mut self, line: &str) {
        let _ = self.core.execute(line);
    }

    /// Keyboard and wheel navigation when the command bar does not own focus.
    fn handle_chart_input(&mut self, ctx: &egui::Context) {
        if self.prompt.is_active() {
            return;
        }

        if ctx.input(|input| input.key_pressed(egui::Key::Colon)) {
            self.prompt.activate();
            return;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Questionmark)) {
            self.run_line("help");
            return;
        }

        if ctx.input(|input| {
            input.key_pressed(egui::Key::Plus) || input.key_pressed(egui::Key::Equals)
        }) {
            self.run_quiet("zoom 1.25");
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Minus)) {
            self.run_quiet("zoom 0.8");
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Num0)) {
            self.run_quiet("reset");
        }

        let viewport = self.core.viewport();
        let dx = (viewport.x_max - viewport.x_min) * 0.1;
        if ctx.input(|input| input.key_pressed(egui::Key::ArrowLeft)) {
            self.run_quiet(&format!("pan {}", -dx));
        }
        if ctx.input(|input| input.key_pressed(egui::Key::ArrowRight)) {
            self.run_quiet(&format!("pan {dx}"));
        }

        let scroll = ctx.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > f32::EPSILON {
            let factor = if scroll > 0.0 { 1.1 } else { 1.0 / 1.1 };
            self.run_quiet(&format!("zoom {factor}"));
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

        let panel = egui::Panel::bottom("vvv-bottom")
            .exact_size(BOTTOM_HEIGHT)
            .show(ui, |ui| {
                if self.prompt.is_active() {
                    self.command_line(ui);
                } else {
                    self.status_bar(ui);
                }
            });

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

    fn status_bar(&self, ui: &mut egui::Ui) {
        let message = if self.status.is_empty() {
            "ready".to_string()
        } else {
            self.status.replace('\n', " | ")
        };
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(context_text(&self.core)).truncate());
                ui.add_space(12.0);
                ui.add(egui::Label::new(message).truncate());
            });
        });
    }

    fn command_line(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(":").monospace().strong());
            let mut line = self.prompt.input().to_string();
            let width = ui.available_width();
            let response = ui.add_sized(
                [width, 20.0],
                egui::TextEdit::singleline(&mut line)
                    .id(command_input_id())
                    .lock_focus(true),
            );
            if line != self.prompt.input() {
                self.prompt.set_input(&line);
            }
            // Keep keyboard focus in the command line while it is open.
            response.request_focus();
        });
    }

    fn chart_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            let rect = ui.max_rect();
            let pixels_per_point = ui.ctx().pixels_per_point();
            let width = (rect.width() * pixels_per_point).round().max(1.0) as u32;
            let height = (rect.height() * pixels_per_point).round().max(1.0) as u32;

            let state = RenderState {
                width,
                height,
                generation: self.core.generation(),
            };
            if self.rendered != Some(state) {
                self.render_chart(ui.ctx(), width, height);
            }

            if let Some(texture) = &self.texture {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter()
                    .image(texture.id(), rect, uv, egui::Color32::WHITE);
            }

            if self.core.point_count() == 0 {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "No dataset loaded - press : to open a CSV",
                    egui::FontId::proportional(16.0),
                    ui.visuals().text_color(),
                );
            }
        });
    }

    fn render_chart(&mut self, ctx: &egui::Context, width: u32, height: u32) {
        let max_side = ctx.input(|input| input.max_texture_side).max(1) as u32;
        let width = width.clamp(1, max_side);
        let height = height.clamp(1, max_side);
        let generation = self.core.generation();

        let result = match self.core.series() {
            Some(series) if !series.is_empty() => self.renderer.render_plot(
                series,
                self.core.viewport(),
                self.core.data_generation(),
                width,
                height,
            ),
            _ => self.renderer.render_empty(width, height),
        };
        if result.is_err() {
            return;
        }
        let Ok(rgba) = self.renderer.rgba() else {
            return;
        };
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return;
        }

        let image =
            egui::ColorImage::from_rgba_premultiplied([width as usize, height as usize], &rgba);
        self.texture = Some(ctx.load_texture("vvv-chart", image, egui::TextureOptions::LINEAR));
        self.rendered = Some(RenderState {
            width,
            height,
            generation,
        });
    }

    fn command_overlay(&self, ctx: &egui::Context) {
        let candidates = self.prompt.candidates();
        let selected = self.prompt.selected_index();
        let highlighted = self.prompt.highlighted();
        let width = (ctx.content_rect().width() - 24.0).clamp(240.0, 720.0);

        egui::Area::new(egui::Id::unique("vvv-command-overlay"))
            .order(egui::Order::Foreground)
            .anchor(
                egui::Align2::LEFT_BOTTOM,
                egui::vec2(12.0, -(BOTTOM_HEIGHT + 8.0)),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                if let Some(spec) = highlighted {
                    self.level2_card(ui, spec, width);
                }
                self.level1_grid(ui, &candidates, selected, width);
            });
    }

    fn level2_card(&self, ui: &mut egui::Ui, spec: &CommandSpec, width: f32) {
        egui::Frame::NONE
            .fill(ui.visuals().extreme_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(width - 16.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(spec.name).strong());
                    ui.label(egui::RichText::new(spec.category.label()).weak());
                });
                ui.label(spec.summary);
                ui.label(egui::RichText::new(spec.syntax).monospace());
                if !spec.aliases.is_empty() {
                    ui.label(format!("aliases: {}", spec.aliases.join(", ")));
                }
                if spec.syntax.contains("label=") {
                    ui.label("options: label=<text>");
                }
                if let Some(reason) = crate::prompt::availability(spec, &self.core) {
                    ui.colored_label(ui.visuals().warn_fg_color, format!("unavailable: {reason}"));
                }
            });
    }

    fn level1_grid(
        &self,
        ui: &mut egui::Ui,
        candidates: &[&'static CommandSpec],
        selected: usize,
        width: f32,
    ) {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(width - 16.0);
            if candidates.is_empty() {
                ui.label(egui::RichText::new("no matching commands").weak());
                return;
            }

            let columns = ((width / 160.0).floor() as usize).clamp(1, 6);
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    egui::Grid::new("vvv-candidates")
                        .num_columns(columns)
                        .spacing(egui::vec2(16.0, 4.0))
                        .show(ui, |ui| {
                            for (index, spec) in candidates.iter().enumerate() {
                                let dimmed =
                                    crate::prompt::availability(spec, &self.core).is_some();
                                let mut text = egui::RichText::new(spec.name);
                                if dimmed {
                                    text = text.weak();
                                }
                                let _ = ui.selectable_label(index == selected, text);
                                if (index + 1) % columns == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                });
        });
    }
}

impl eframe::App for VvvApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_chart_input(&ctx);
        self.bottom_panel(ui, &ctx);
        self.chart_panel(ui);
        if self.prompt.is_active() {
            self.command_overlay(&ctx);
        }
        if self.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Applies one command line and stores its human-readable outcome in `status`.
///
/// Returns `true` when the command asked the application to quit.
fn apply_line(core: &mut CoreState, status: &mut String, line: &str) -> bool {
    match core.execute(line) {
        Ok(output) => {
            status.clone_from(&output.message);
            output.effects.quit
        }
        Err(error) => {
            *status = format!("error: {error}");
            false
        }
    }
}

/// Compact right-side context for the status bar.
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
            tab: ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab)),
            shift_tab: ctx
                .input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab)),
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
    fn context_text_summarises_core_state() {
        let core = CoreState::new();
        let text = context_text(&core);
        assert!(text.contains("<none>"));
        assert!(text.contains("points 0"));
        assert!(!text.contains("annotations"));
    }

    #[test]
    fn context_text_lists_annotations_when_present() {
        let mut core = CoreState::new();
        let _ = core.execute("vline 42");
        let text = context_text(&core);
        assert!(text.contains("annotations 1"));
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
            renderer: ChartRenderer::new(),
            texture: None,
            rendered: None,
            quit_requested: false,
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
        let blue = color
            .pixels
            .iter()
            .filter(|p| p.b() as i32 > p.r() as i32 + 40 && p.b() > 120)
            .count();
        assert!(blue > 0, "chart texture has no series pixels");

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
}
