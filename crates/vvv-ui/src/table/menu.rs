// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Search row and the column-visibility dropdown built from shared section and
//! row primitives.

use eframe::egui;
use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::TableColumns;

use super::nav::truncate_to_width;
use super::style::{
    CLEAR_HOVER_SIZE, MENU_BUTTON_HEIGHT, MENU_CHECK_GAP, MENU_CHECK_INSET_X, MENU_CHECK_SIZE,
    MENU_CONTENT_WIDTH, MENU_FOOTER_PAD, MENU_LIST_PAD_Y, MENU_MAX_LIST_HEIGHT, MENU_ROW_GUTTER_X,
    MENU_ROW_HEIGHT, MENU_ROW_INSET_X, MENU_SECTION_GAP,
};
use super::types::TableAction;
use crate::theme;

/// Zed-style search row: filled with the window surface, magnifier, borderless
/// input and a clear button that appears only when there is a query. Returns
/// the row's bottom edge and the input response (for focus handling).
pub(super) fn search_row(ui: &mut egui::Ui, query: &mut String) -> (f32, egui::Response) {
    let row_rect = ui
        .allocate_exact_size(
            egui::vec2(ui.available_width(), theme::CHROME_HEIGHT),
            egui::Sense::hover(),
        )
        .0;
    ui.painter()
        .rect_filled(row_rect, 0.0, theme::color(GRUVBOX_DARK.window));
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 0.0;
    // The hint matches the row-number gutter colour (Zed's `text_disabled`).
    row.visuals_mut().weak_text_color = Some(theme::color(GRUVBOX_DARK.text_disabled));
    row.add_space(theme::CHROME_INSET_X);
    let icon = row
        .allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover())
        .0;
    crate::icons::search(row.painter(), icon, theme::color(GRUVBOX_DARK.text_muted));
    row.add_space(6.0);
    let clear_width = CLEAR_HOVER_SIZE;
    // Reserve one icon width of air between the caret and the clear button, and
    // keep the button close to the panel edge.
    let gap = 20.0;
    let input_width = (row.available_width() - gap - clear_width - 4.0).max(40.0);
    let search = row.add(
        egui::TextEdit::singleline(query)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text("Search data...")
            .desired_width(input_width),
    );
    row.add_space(gap);
    let (clear_rect, response) = row.allocate_exact_size(
        egui::vec2(clear_width, CLEAR_HOVER_SIZE),
        egui::Sense::click(),
    );
    let cleared = if query.is_empty() {
        false
    } else {
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.hovered() {
            row.painter().rect_filled(
                clear_rect,
                theme::ACCENT_RADIUS,
                theme::color(GRUVBOX_DARK.border_subtle),
            );
        }
        crate::icons::close(
            row.painter(),
            clear_rect.shrink((CLEAR_HOVER_SIZE - 14.0) * 0.5),
            theme::color(GRUVBOX_DARK.text_primary),
        );
        response.clicked()
    };
    if cleared {
        query.clear();
    }
    row.add_space(4.0);
    (row_rect.bottom(), search)
}

/// One menu row: hover plate, ellipsis-truncated label and a right-aligned
/// check when `checked`. Shared by every section so row geometry has one home.
fn menu_row(
    ui: &mut egui::Ui,
    label: &str,
    checked: bool,
    font: &egui::FontId,
    text_color: egui::Color32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(MENU_CONTENT_WIDTH, MENU_ROW_HEIGHT),
        egui::Sense::click(),
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(egui::vec2(MENU_ROW_GUTTER_X, 0.0)),
            theme::ACCENT_RADIUS,
            theme::color(GRUVBOX_DARK.border_subtle),
        );
    }
    let text_left = rect.left() + MENU_ROW_INSET_X;
    let text_right = rect.right() - MENU_CHECK_INSET_X - MENU_CHECK_SIZE - MENU_CHECK_GAP;
    let label = truncate_to_width(ui, label, font, (text_right - text_left).max(0.0));
    ui.painter().text(
        egui::pos2(text_left, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        text_color,
    );
    if checked {
        let center = egui::pos2(
            rect.right() - MENU_CHECK_INSET_X - MENU_CHECK_SIZE * 0.5,
            rect.center().y,
        );
        crate::icons::check(
            ui.painter(),
            egui::Rect::from_center_size(center, egui::Vec2::splat(MENU_CHECK_SIZE)),
            theme::color(GRUVBOX_DARK.focus),
        );
    }
    response.clicked()
}

/// Muted section title centred in its own line box, so [`MENU_SECTION_GAP`]
/// above and below the box read as one rhythm.
fn section_header(ui: &mut egui::Ui, title: &str) {
    let font = theme::tag_font();
    let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(MENU_CONTENT_WIDTH, height), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.left() + MENU_ROW_INSET_X, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        font,
        theme::color(GRUVBOX_DARK.text_muted),
    );
}

/// Edge-to-edge divider between menu sections.
fn section_divider(ui: &egui::Ui) {
    let left = ui.min_rect().left();
    ui.painter().hline(
        left..=(left + MENU_CONTENT_WIDTH),
        ui.cursor().top(),
        egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.border_subtle)),
    );
}

/// Column-visibility dropdown: a `Columns` and a `Rows` section, each a muted
/// header over full-width rows with a right-aligned check, then an edge-to-edge
/// divider and a full-width `Show all` button. Returns the requested change for
/// the caller to apply to the core.
pub(super) fn columns_menu(
    ui: &mut egui::Ui,
    columns: &TableColumns,
    names: &[String],
    numbers: bool,
) -> Option<TableAction> {
    let mut action = None;
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let text_color = theme::color(GRUVBOX_DARK.text_primary);
    ui.set_width(MENU_CONTENT_WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;

    ui.add_space(MENU_SECTION_GAP);
    section_header(ui, "Columns");
    ui.add_space(MENU_SECTION_GAP);
    egui::ScrollArea::vertical()
        .max_height(MENU_MAX_LIST_HEIGHT)
        .content_margin(egui::Margin::ZERO)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(MENU_CONTENT_WIDTH);
            for (index, name) in names.iter().enumerate() {
                if menu_row(ui, name, columns.is_visible(index), &font, text_color) {
                    action = Some(TableAction::Toggle(index));
                }
            }
            ui.add_space(MENU_LIST_PAD_Y);
        });
    section_divider(ui);

    ui.add_space(MENU_SECTION_GAP);
    section_header(ui, "Rows");
    ui.add_space(MENU_SECTION_GAP);
    if menu_row(ui, "Numbers", numbers, &font, text_color) {
        action = Some(TableAction::ToggleNumbers);
    }
    ui.add_space(MENU_LIST_PAD_Y);
    section_divider(ui);

    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(MENU_FOOTER_PAD, MENU_FOOTER_PAD))
        .show(ui, |ui| {
            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), MENU_BUTTON_HEIGHT),
                egui::Sense::click(),
            );
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.hovered() {
                ui.painter().rect_filled(
                    rect,
                    theme::ACCENT_RADIUS,
                    theme::color(GRUVBOX_DARK.border_subtle),
                );
            }
            ui.painter().rect_stroke(
                rect,
                theme::ACCENT_RADIUS,
                egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.border_subtle)),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Show all",
                font,
                text_color,
            );
            if response.clicked() {
                action = Some(TableAction::ShowAll);
            }
        });
    action
}
