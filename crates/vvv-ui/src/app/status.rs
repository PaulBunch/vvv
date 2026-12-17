// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Bottom panel: the idle status bar, the command line and the data-table
//! panel, plus the status/clipboard helpers they share.

use eframe::egui;

use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::{CoreState, KeyboardFocus};

use crate::table::{TableAction, TableFilter};
use crate::theme;

use super::VvvApp;
use super::input::CommandKeys;

/// Height of the bottom panel, in points: the `30 px` content row plus the
/// `1 px` top separator. Kept constant between idle and command modes so the
/// chart never jumps.
pub(super) const BOTTOM_HEIGHT: f32 = theme::CHROME_HEIGHT + 1.0;
/// Table panel width: fixed while empty, the default while populated.
const TABLE_WIDTH: f32 = 400.0;
/// Minimum width of the populated table panel.
const TABLE_MIN_WIDTH: f32 = 240.0;

impl VvvApp {
    pub(super) fn bottom_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let keys = if self.prompt.is_active() {
            CommandKeys::read(ctx)
        } else {
            CommandKeys::default()
        };

        if keys.escape {
            self.prompt.cancel();
            self.core.restore_keyboard_focus();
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

        if keys.enter && self.prompt.is_active() {
            let line = self.prompt.take_line();
            self.core.restore_keyboard_focus();
            if let Some(line) = line {
                self.run_line(&line);
            }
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
            self.core.enter_keyboard_focus(KeyboardFocus::CommandBar);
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
        let focus = focus_coordinates(&self.core);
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
                // shift the labels at the right edge. Focus coordinates own the
                // section nearest the right window edge.
                if !focus.is_empty() {
                    ui.add(egui::Label::new(
                        egui::RichText::new(focus)
                            .font(theme::meta_font())
                            .color(theme::color(GRUVBOX_DARK.text_muted)),
                    ));
                    ui.add_space(theme::STATUS_GAP);
                }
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
        let focus = focus_coordinates(&self.core);
        let size = ui.available_size();
        ui.allocate_ui_with_layout(
            size,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if !focus.is_empty() {
                    ui.add(egui::Label::new(
                        egui::RichText::new(focus)
                            .font(theme::meta_font())
                            .color(theme::color(GRUVBOX_DARK.text_muted)),
                    ));
                    ui.add_space(theme::STATUS_GAP);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    self.command_input(ui);
                });
            },
        );
    }

    fn command_input(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 0.0;
        let font = theme::ui_font();
        let advance = ui.fonts_mut(|fonts| fonts.glyph_width(&font, ':'));
        let (prompt_rect, prompt_response) =
            ui.allocate_exact_size(egui::vec2(advance, theme::ROW_UI), egui::Sense::click());

        // Ghost text is view-only until `Right` accepts it. Requiring
        // the caret at the end keeps normal arrow-key editing intact.
        let mut ghost = if command_caret_at_end(ui.ctx(), self.prompt.input().chars().count()) {
            self.prompt.ghost()
        } else {
            None
        };
        let accepted = ghost.is_some()
            && ui.input(|input| input.modifiers.is_none())
            && ui
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight));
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
            let ghost = ui
                .painter()
                .layout_no_wrap(suffix.to_owned(), font.clone(), ghost_color);
            ui.painter().galley(ghost_pos, ghost, ghost_color);
        }
        if prompt_response.clicked() {
            output.response.request_focus();
        }
        // Keep keyboard focus in the command line while it is open.
        output.response.request_focus();
    }

    pub(super) fn table_panel(&mut self, ui: &mut egui::Ui) {
        let generation = self.core.table_revision();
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
            if !self.prompt.is_active() {
                self.core.set_keyboard_focus(KeyboardFocus::Table);
            }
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
}

/// Compact focus coordinates for the status and command bars.
pub(super) fn focus_coordinates(core: &CoreState) -> String {
    core.focus_coordinates()
}

/// Focused view dataset, falling back to the dataset selected for the table
/// when no view is focused (dataset-only sessions).
fn display_dataset_path(core: &CoreState) -> Option<&std::path::Path> {
    core.dataset_path().or_else(|| {
        core.table_dataset_id()
            .and_then(|id| core.dataset(id))
            .map(|entry| entry.path.as_path())
    })
}

/// Dataset basename for the status bar; the full path stays in the clipboard.
pub(super) fn dataset_name(core: &CoreState) -> String {
    display_dataset_path(core)
        .and_then(|path| path.file_name())
        .map_or_else(
            || "no dataset".to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
}

/// Short one-line outcome; path-carrying messages keep only the basename.
pub(super) fn display_status(status: &str) -> String {
    let line = status.lines().next().unwrap_or("");
    if let Some(rest) = line.strip_prefix("opened ") {
        if let Some((path, detail)) = rest.split_once(": dataset ") {
            return format!("opened {}: dataset {detail}", file_name(path));
        }
        return format!("opened {}", file_name(rest));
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
pub(super) fn status_points(core: &CoreState) -> String {
    format!("{} pts", core.point_count())
}

/// `matched/total rows` for the status bar, only while the table panel is
/// shown with data; `None` otherwise.
pub(super) fn table_rows(core: &CoreState, filter: &mut TableFilter) -> Option<String> {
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
        core.table_revision(),
    );
    Some(format!(
        "{}/{} rows",
        filter.matched().len(),
        table.rows.len()
    ))
}

/// Full context for the `Ctrl+C` clipboard text.
pub(super) fn context_text(core: &CoreState) -> String {
    let dataset = display_dataset_path(core)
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
pub(super) fn status_clipboard_text(status: &str, core: &CoreState) -> String {
    let message = if status.is_empty() { "ready" } else { status };
    format!("{} | {}", message.replace('\n', " | "), context_text(core))
}

/// Whether this pass saw a copy request. `egui-winit` turns `Ctrl+C` into
/// [`egui::Event::Copy`] before the text field sees a key event.
pub(super) fn copy_requested(events: &[egui::Event]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, egui::Event::Copy))
}

/// PRIMARY-selection text from a middle click inside `rect`.
pub(super) fn middle_click_paste(events: &[egui::Event], rect: egui::Rect) -> Option<String> {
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
pub(super) fn command_input_id() -> egui::Id {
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
