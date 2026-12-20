// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Command-bar overlays: the Level-1 candidate grid and the Level-2 card.
//!
//! Both live in temporary [`egui::Area`] overlays so the chart viewport never
//! changes size when they appear.

use eframe::egui;

use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::command::CommandSpec;

use crate::theme;

use super::VvvApp;
use super::status::BOTTOM_HEIGHT;

impl VvvApp {
    /// Returns the Level-1 rect and, when open, the Level-2 card rect.
    pub(super) fn command_overlay(&self, ctx: &egui::Context) -> (egui::Rect, Option<egui::Rect>) {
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

    pub(super) fn level2_card(
        &self,
        ui: &mut egui::Ui,
        spec: &CommandSpec,
        width: f32,
    ) -> egui::Rect {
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
            .inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: theme::CANDIDATE_PADDING_Y as i8,
                bottom: theme::CANDIDATE_PADDING_Y as i8,
            })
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

    pub(super) fn overlay_active(&self) -> bool {
        self.result_overlay.is_some() || self.pending_confirm.is_some()
    }

    pub(super) fn handle_overlay_input(&mut self, ctx: &egui::Context) {
        if !self.overlay_active() {
            return;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.dismiss_overlay();
            return;
        }
        if self.pending_confirm.is_some() {
            let (yes, no) = ctx.input_mut(|input| {
                (
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Y),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::N),
                )
            });
            if yes {
                self.accept_pending_confirm();
            } else if no {
                self.dismiss_overlay();
            }
            return;
        }
        if self.result_overlay.is_none() {
            return;
        }
        let (down, up, page_down, page_up) = ctx.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown),
                input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
            )
        });
        if down || up || page_down || page_up {
            let line = theme::LINE_UI;
            let page = (theme::OVERLAY_MAX_HEIGHT - 2.0 * theme::LEVEL2_PADDING - line).max(line);
            let mut delta = 0.0;
            if down {
                delta += line;
            }
            if page_down {
                delta += page;
            }
            if up {
                delta -= line;
            }
            if page_up {
                delta -= page;
            }
            self.result_scroll = (self.result_scroll + delta).clamp(0.0, self.result_max_scroll);
        }
    }

    pub(super) fn dismiss_overlay(&mut self) {
        if self.pending_confirm.take().is_some() || self.result_overlay.take().is_some() {
            self.core.restore_keyboard_focus();
        }
        self.result_scroll = 0.0;
        self.result_max_scroll = 0.0;
    }

    pub(super) fn accept_pending_confirm(&mut self) {
        let Some(part) = self.pending_confirm.take() else {
            return;
        };
        self.core.restore_keyboard_focus();
        self.run_line(&format!("{part} confirm=true"));
    }

    /// Temporary scrollable overlay for multiline command results.
    pub(super) fn result_overlay(&mut self, ctx: &egui::Context) -> Option<egui::Rect> {
        let text = self.result_overlay.clone()?;
        let padding = theme::LEVEL2_PADDING;
        let width = (ctx.content_rect().width() * 0.8).clamp(320.0, theme::LEVEL2_MAX_WIDTH * 1.5);
        let content_width = (width - 2.0 * padding).max(0.0);
        let content_max_height = (theme::OVERLAY_MAX_HEIGHT - 2.0 * padding).max(theme::LINE_UI);
        let text_height = overlay_text_height(ctx, &text, content_width);
        let computed_max = (text_height - content_max_height).max(0.0);
        let max_scroll = if self.result_max_scroll > 0.0 {
            self.result_max_scroll
        } else {
            computed_max
        };
        let desired_height = text_height.min(content_max_height) + 2.0 * padding;
        let scroll = self.result_scroll.clamp(0.0, max_scroll);
        let mut clamped_scroll = scroll;
        let mut actual_max_scroll = max_scroll;
        let area_id = egui::Id::unique((
            "vvv-result-overlay",
            width.to_bits(),
            desired_height.to_bits(),
            text.as_str(),
        ));
        let area = egui::Area::new(area_id)
            .default_size(egui::vec2(width, desired_height))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                egui::Frame::NONE
                    .fill(theme::color(GRUVBOX_DARK.card))
                    .stroke(egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator)))
                    .inner_margin(egui::Margin::same(padding as i8))
                    .show(ui, |ui| {
                        ui.set_width(content_width);
                        let output = egui::ScrollArea::vertical()
                            .id_salt("vvv-result-overlay-scroll")
                            .max_height(content_max_height)
                            .auto_shrink([false, true])
                            .vertical_scroll_offset(scroll)
                            .show(ui, |ui| {
                                ui.set_width(content_width);
                                ui.add(
                                    egui::Label::new(level2_text(
                                        text.as_str(),
                                        theme::color(GRUVBOX_DARK.card_text),
                                    ))
                                    .wrap()
                                    .selectable(true),
                                );
                            });
                        actual_max_scroll =
                            (output.content_size.y - output.inner_rect.height()).max(0.0);
                        clamped_scroll = output
                            .state
                            .clamped_offset()
                            .y
                            .clamp(0.0, actual_max_scroll);
                    });
            });
        let rect = area.response.rect;
        let pressed_outside = ctx.input(|input| {
            input.pointer.primary_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !rect.contains(pos))
        });
        if pressed_outside {
            self.dismiss_overlay();
        } else {
            self.result_scroll = clamped_scroll;
            self.result_max_scroll = actual_max_scroll;
        }
        Some(rect)
    }

    /// Minimal confirmation dialog for destructive commands without `confirm=true`.
    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(part) = self.pending_confirm.clone() else {
            return;
        };
        let mut confirm = false;
        let mut cancel = false;
        let padding = theme::LEVEL2_PADDING;
        let card_text = theme::color(GRUVBOX_DARK.card_text);
        let area = egui::Area::new(egui::Id::unique("vvv-confirm-dialog"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(theme::color(GRUVBOX_DARK.card))
                    .stroke(egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator)))
                    .inner_margin(egui::Margin::same(padding as i8))
                    .show(ui, |ui| {
                        ui.set_max_width(theme::LEVEL2_MAX_WIDTH);
                        ui.add(egui::Label::new(level2_text(
                            "Confirm destructive command?",
                            card_text,
                        )));
                        ui.add(egui::Label::new(level2_text(&part, card_text)));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if dialog_button(ui, " Y\u{0331}es").clicked() {
                                confirm = true;
                            }
                            if dialog_button(ui, "N\u{0331}o").clicked() {
                                cancel = true;
                            }
                        });
                    });
            });
        let rect = area.response.rect;
        if ctx.input(|input| {
            input.pointer.primary_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !rect.contains(pos))
        }) {
            cancel = true;
        }
        if confirm {
            self.accept_pending_confirm();
        } else if cancel {
            self.dismiss_overlay();
        }
    }
}

/// Small dialog button with hover, shared hover/border colour and pointer cursor.
fn dialog_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(88.0, theme::ROW_UI), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let text_color = theme::color(GRUVBOX_DARK.card_text);
    let hover = theme::color(GRUVBOX_DARK.text_muted);
    let fill = if response.hovered() {
        hover
    } else {
        theme::color(GRUVBOX_DARK.card)
    };
    let corner = egui::CornerRadius::same(theme::ACCENT_RADIUS);
    ui.painter().rect_filled(rect, corner, fill);
    ui.painter().rect_stroke(
        rect,
        corner,
        egui::Stroke::new(1.0, hover),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        theme::ui_font(),
        text_color,
    );
    response
}

/// Exact wrapped text height for the result overlay sizing pass.
fn overlay_text_height(ctx: &egui::Context, text: &str, width: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_format(
        text.to_owned(),
        egui::text::TextFormat {
            font_id: theme::ui_font(),
            color: theme::color(GRUVBOX_DARK.card_text),
            line_height: Some(theme::LINE_UI),
            ..Default::default()
        },
    );
    job.wrap.max_width = width;
    ctx.fonts_mut(|fonts| fonts.layout_job(job)).size().y
}

/// `Area` id for the Level-2 card.
///
/// `Area` reuses the previous frame's size for the same id, so the id must
/// change whenever the card content can change: command, wrapped width, or
/// availability reason.
pub(super) fn level2_area_id(
    spec: &CommandSpec,
    card_width: f32,
    reason: Option<&'static str>,
) -> egui::Id {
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
pub(super) fn arguments_text(spec: &CommandSpec) -> Option<&str> {
    let args = spec.syntax.strip_prefix(spec.name)?.trim();
    (!args.is_empty()).then_some(args)
}

/// Equal columns that fill the window without a partial column.
pub(super) fn candidate_columns(width: f32) -> usize {
    (width / 320.0).ceil().max(1.0) as usize
}

/// Rows per visible column: balanced while the catalog fits, capped at
/// [`theme::CANDIDATE_ROWS`].
pub(super) fn candidate_rows(candidates: usize, columns: usize) -> usize {
    if candidates == 0 || columns == 0 {
        return 1;
    }
    candidates.div_ceil(columns).clamp(1, theme::CANDIDATE_ROWS)
}

/// First logical column of the visible window.
///
/// The selection stays in view; once it leaves the first screen of columns it
/// stays at the right edge, so the next `Tab` scrolls exactly one column.
pub(super) fn first_candidate_column(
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
pub(super) fn level1_height(candidates: usize, width: f32) -> f32 {
    let padding = 2.0 * theme::CANDIDATE_PADDING_Y;
    if candidates == 0 {
        return theme::ROW_UI + padding;
    }
    let columns = candidate_columns(width);
    candidate_rows(candidates, columns) as f32 * theme::ROW_UI + padding
}
