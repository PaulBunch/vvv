// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Panel renderer: search row, virtualized rows, frozen gutter, focus ring and
//! the column-visibility control.

use eframe::egui;
use eframe::egui::emath::GuiRounding;
use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::{TableColumns, TableData};

use super::menu::{columns_menu, search_row};
use super::nav::{column_width, last_column_width, navigate, navigate_columns, scroll_target};
use super::style::{
    CELL_PAD_X, EYE_HOVER_SIZE, EYE_STRIP_WIDTH, GUTTER_GAP, HEADER_FADE_WIDTH, MENU_BORDER,
    MENU_RADIUS, MENU_WIDTH, MENU_WINDOW_INSET, TABLE_PAD_Y, eye_color, paint_fade,
};
use super::types::{EMPTY_LABEL, TableAction, TableFilter, TableState, TableView};
use crate::theme;

/// Draws the read-only table panel from a [`TableData`] snapshot.
///
/// `generation` is the core `data_generation`, so the matched rows are rebuilt
/// only when a new dataset, query or column visibility changes. Returns the
/// visibility change the user requested, if any; the caller applies it to the
/// core after the frame so the header and body collapse on the same frame.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    table: &TableData,
    generation: u64,
    query: &mut String,
    filter: &mut TableFilter,
    columns: &TableColumns,
    state: &mut TableState,
    view: TableView,
) -> Option<TableAction> {
    if table.rows.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(egui::RichText::new(EMPTY_LABEL).color(theme::color(GRUVBOX_DARK.text_muted)));
        });
        return None;
    }

    filter.refresh_columns(table, generation);
    let advance = ui
        .fonts_mut(|fonts| fonts.glyph_width(&egui::TextStyle::Monospace.resolve(ui.style()), '0'));
    let pad = view.pad.max(1);
    // Horizontal padding is two character cells, rounded like other UI
    // spacers, so the header and body share the same left edge.
    let pad_x = 2.0 * advance.round_ui();
    let last_visible = (0..table.columns.len())
        .rev()
        .find(|&index| columns.is_visible(index));
    let widths: Vec<f32> = filter
        .chars
        .iter()
        .enumerate()
        .map(|(index, &chars)| {
            if Some(index) == last_visible {
                last_column_width(chars, advance)
            } else {
                column_width(chars, pad, advance)
            }
        })
        .collect();
    // Row numbers show the original 1-based row, so filtering never renumbers.
    let number_width = if view.numbers {
        table.rows.len().to_string().len() as f32 * advance + 2.0 * CELL_PAD_X
    } else {
        0.0
    };
    // Without row numbers there is no gutter: no opaque strip and no leading
    // padding, so columns start at the panel edge.
    let frozen_left = if view.numbers {
        theme::CHROME_INSET_X + number_width + GUTTER_GAP
    } else {
        0.0
    };
    // Visible column starts are scroll-relative: `0` aligns the first visible
    // column after the frozen gutter. Hidden columns take no width, so the
    // neighbours collapse over the freed space.
    let mut visible_starts = Vec::with_capacity(widths.len());
    let mut content_width = 0.0;
    for (index, width) in widths.iter().enumerate() {
        if columns.is_visible(index) {
            visible_starts.push(pad_x + content_width);
            content_width += width;
        }
    }
    let total_width = frozen_left + pad_x + content_width + pad_x;

    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    let spacing_y = ui.spacing().item_spacing.y;
    let row_step = row_height + spacing_y;

    let (search_bottom, search) = search_row(ui, query);
    if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
        // Tab toggles between the search field and row navigation.
        state.search_focus = !state.search_focus;
        if state.search_focus {
            ui.memory_mut(|memory| memory.request_focus(search.id));
        } else {
            ui.memory_mut(|memory| memory.surrender_focus(search.id));
        }
    } else {
        state.search_focus = search.has_focus();
    }

    let separator = egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator));
    let viewport_width = ui.available_width();
    // Row backgrounds and the focus ring share the panel width; the scroll clip
    // trims whatever sticks out.
    let band_width = viewport_width.max(total_width);
    let hscroll_id = ui.make_persistent_id("vvv-table-hscroll");
    let h_offset = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(hscroll_id))
        .unwrap_or(0.0);
    let column_target = navigate_columns(
        ui,
        &visible_starts,
        total_width,
        viewport_width,
        h_offset,
        view.keys && !state.search_focus,
    );

    // Pull the scroll content up to the search separator, cancelling the
    // parent's item spacing between the two.
    ui.add_space(-spacing_y);

    // One horizontal scroll holds the header and the body, so columns stay
    // aligned and move together. The body keeps vertical virtualization.
    // shortcut: the body's vertical scrollbar travels with wide content; pin it
    // when wide-table polish reaches Stage 3.
    let mut area = egui::ScrollArea::horizontal()
        .id_salt("vvv-table-columns")
        // egui's floating scroll style insets content by 4px; the table owns
        // its own padding tokens.
        .content_margin(egui::Margin::ZERO)
        .auto_shrink([false, false]);
    if let Some(target) = column_target {
        area = area.horizontal_scroll_offset(target);
    }
    let mut scroll_offset = 0.0;
    let mut hovered = None;
    let output = area.show(ui, |ui| {
        ui.set_min_width(total_width);
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let header_height = theme::CHROME_HEIGHT;
        // Hide after the rows are drawn, so the header and body collapse on the
        // same frame instead of the body racing one frame ahead.
        let mut hidden = None;

        let header = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // The frozen gutter has no column label and is painted over later.
            let _ = ui
                .allocate_exact_size(egui::vec2(frozen_left, header_height), egui::Sense::hover());
            ui.add_space(pad_x);
            for (index, name) in table.columns.iter().enumerate() {
                if !columns.is_visible(index) {
                    continue;
                }
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(widths[index], header_height),
                    egui::Sense::click(),
                );
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, 0.0, theme::color(GRUVBOX_DARK.border_subtle));
                }
                ui.painter().text(
                    egui::pos2(rect.left() + CELL_PAD_X, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    theme::color(GRUVBOX_DARK.text_primary),
                );
                if response.clicked() {
                    hidden = Some(index);
                }
            }
        });
        // The cells sit right below the search separator; the row rect's bottom
        // is the header's lower edge.
        let header_bottom = header.response.rect.bottom();
        ui.add_space(-spacing_y);
        let scroll_top = ui.cursor().top();

        filter.refresh(query.as_str(), table, columns, generation);
        let matched = filter.matched();
        let viewport_height = ui.available_height();
        let page = ((viewport_height / row_step).floor() as usize).max(1);
        let scroll_id = ui.make_persistent_id("vvv-table-scroll-top");
        // Resolve the click before the rows are drawn so the highlight never
        // lags a row behind (rows paint before their click response is known).
        let click = ui.ctx().input(|input| {
            input
                .pointer
                .primary_clicked()
                .then(|| input.pointer.interact_pos())
                .flatten()
        });
        let previous_offset = ui
            .ctx()
            .data(|data| data.get_temp::<f32>(scroll_id))
            .unwrap_or(0.0);
        // Clicking the floating scroll bar or anywhere outside the panel must
        // not select a row underneath the pointer.
        let viewport = ui.clip_rect();
        let body_right = viewport.right()
            - (ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin);
        if let Some(pos) = click
            && (scroll_top..scroll_top + viewport_height).contains(&pos.y)
            && (viewport.left()..body_right).contains(&pos.x)
        {
            let index = ((pos.y - scroll_top - TABLE_PAD_Y + previous_offset) / row_step).floor();
            if index >= 0.0
                && let Some(&raw) = matched.get(index as usize)
            {
                state.selected = Some(raw);
                state.focused = true;
            }
        }
        let moved = if view.keys {
            navigate(ui, matched, page, state)
        } else {
            None
        };

        let half_gap = ui.spacing().item_spacing.y * 0.5;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("vvv-table-rows")
            .content_margin(egui::Margin::symmetric(0, TABLE_PAD_Y as i8))
            .auto_shrink([false, false]);
        if let Some(position) = moved {
            // Scroll only when the row leaves the viewport, and then just far
            // enough to show it; a visible row leaves the offset untouched.
            let top = TABLE_PAD_Y + position as f32 * row_step;
            let content = TABLE_PAD_Y + matched.len() as f32 * row_step
                - ui.spacing().item_spacing.y
                + TABLE_PAD_Y;
            let max_offset = (content - viewport_height).max(0.0);
            // Between the edges, include the selection band's half-gap so the
            // focus ring is not clipped. This shifts by half a row gap and does
            // not expose the neighbouring row behind the clip.
            let target = if position == 0 {
                Some(0.0)
            } else if position + 1 == matched.len() {
                Some(max_offset)
            } else {
                scroll_target(
                    top - half_gap,
                    row_height + 2.0 * half_gap,
                    viewport_height,
                    previous_offset,
                    max_offset,
                )
            };
            if let Some(target) = target {
                area = area.vertical_scroll_offset(target);
            }
        }
        let text_color = ui.visuals().text_color();
        let mut hovered_row = None;
        // Row rects are offset by the scroll area; recover the exact offset the
        // rows were painted at so the gutter and ring cannot drift a frame away.
        let mut drawn_offset = None;
        area.show_rows(ui, row_height, matched.len(), |ui, range| {
            for (slot, &raw) in matched[range.clone()].iter().enumerate() {
                let row = &table.rows[raw];
                let (rect, response) = ui
                    .allocate_exact_size(egui::vec2(total_width, row_height), egui::Sense::click());
                if slot == 0 {
                    drawn_offset = Some(
                        scroll_top + TABLE_PAD_Y + (range.start + slot) as f32 * row_step
                            - rect.top(),
                    );
                }
                // The highlight band spans the midpoints between rows and the
                // full panel width, so it matches the focus ring.
                let band = egui::Rect::from_min_max(
                    egui::pos2(rect.left(), rect.top() - half_gap),
                    egui::pos2(rect.left() + band_width, rect.bottom() + half_gap),
                );
                if state.selected == Some(raw) {
                    ui.painter()
                        .rect_filled(band, 0.0, theme::color(GRUVBOX_DARK.selection));
                } else if response.hovered() {
                    hovered_row = Some(raw);
                    ui.painter()
                        .rect_filled(band, 0.0, theme::color(GRUVBOX_DARK.border_subtle));
                }
                let mut left = rect.left() + frozen_left + pad_x;
                for (index, width) in widths.iter().enumerate() {
                    if !columns.is_visible(index) {
                        continue;
                    }
                    let text = row.get(index).map_or("", String::as_str);
                    if !text.is_empty() {
                        ui.painter().text(
                            egui::pos2(left + CELL_PAD_X, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            text,
                            font.clone(),
                            text_color,
                        );
                    }
                    left += width;
                }
            }
        });
        // Offset the rows were actually painted at; `state.offset` after `end`
        // may already be clamped or physics-adjusted for the next frame.
        let rows_offset = drawn_offset.unwrap_or(previous_offset);
        ui.ctx()
            .data_mut(|data| data.insert_temp(scroll_id, rows_offset));
        scroll_offset = rows_offset;
        hovered = hovered_row;
        (header_bottom, scroll_top, viewport_height, half_gap, hidden)
    });
    let (header_bottom, scroll_top, viewport_height, half_gap, hidden) = output.inner;

    let panel_left = ui.max_rect().left();
    let panel_right = ui.max_rect().right();

    // Headers dissolve into the panel colour before the opaque eye strip, so a
    // scrolled label never runs straight into the control. The gradient reaches
    // full opacity exactly at the strip edge; the strip then continues the same
    // `raised` colour, so no vertical seam is left between them.
    let fade_right = panel_right - EYE_STRIP_WIDTH;
    let fade_left = (fade_right - HEADER_FADE_WIDTH).max(panel_left);
    paint_fade(
        ui.painter(),
        egui::Rect::from_min_max(
            egui::pos2(fade_left, header_bottom - theme::CHROME_HEIGHT),
            egui::pos2(fade_right, header_bottom),
        ),
        theme::color(GRUVBOX_DARK.raised),
    );

    // Floating column-visibility control: an opaque strip at the header row's
    // right edge, painted after the scrolling headers so they pass under it.
    let eye_strip = egui::Rect::from_min_max(
        egui::pos2(
            panel_right - EYE_STRIP_WIDTH,
            header_bottom - theme::CHROME_HEIGHT,
        ),
        egui::pos2(panel_right, header_bottom),
    );
    let eye = ui
        .interact(
            eye_strip,
            ui.make_persistent_id("vvv-table-columns"),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let eye_hover =
        egui::Rect::from_center_size(eye_strip.center(), egui::Vec2::splat(EYE_HOVER_SIZE));
    let popup_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&eye));
    let has_hidden = columns.visible().iter().any(|visible| !visible);
    ui.painter()
        .rect_filled(eye_strip, 0.0, theme::color(GRUVBOX_DARK.raised));
    if eye.hovered() && !popup_open {
        ui.painter().rect_filled(
            eye_hover,
            theme::ACCENT_RADIUS,
            theme::color(GRUVBOX_DARK.border_subtle),
        );
    }
    let icon_color = eye_color(popup_open, has_hidden);
    crate::icons::eye(
        ui.painter(),
        egui::Rect::from_center_size(eye_strip.center(), egui::Vec2::splat(14.0)),
        icon_color,
    );
    let frame = egui::Frame::NONE
        .fill(theme::color(GRUVBOX_DARK.raised))
        .stroke(egui::Stroke::new(
            MENU_BORDER,
            theme::color(GRUVBOX_DARK.border_subtle),
        ))
        .corner_radius(MENU_RADIUS)
        .shadow(egui::epaint::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: egui::Color32::from_black_alpha(56),
        })
        .inner_margin(egui::Margin::ZERO);
    let popup_action = egui::Popup::menu(&eye)
        .align(egui::RectAlign::BOTTOM_END)
        .anchor(egui::pos2(
            panel_right - MENU_WINDOW_INSET,
            eye_hover.bottom(),
        ))
        .gap(0.0)
        .width(MENU_WIDTH)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(frame)
        .show(|ui| columns_menu(ui, columns, &table.columns, view.numbers))
        .and_then(|response| response.inner);
    let action = hidden.map(TableAction::Hide).or(popup_action);

    // Frozen gutter: an opaque strip over the scrolled header and rows, with
    // row numbers painted from the shared vertical offset (editor behaviour).
    let matched = filter.matched();
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let first = ((scroll_offset - TABLE_PAD_Y) / row_step).floor().max(0.0) as usize;
    let count = (viewport_height / row_step).ceil() as usize + 2;
    let body_rect = egui::Rect::from_min_max(
        egui::pos2(panel_left, scroll_top),
        egui::pos2(panel_right, scroll_top + viewport_height),
    );

    if frozen_left > 0.0 {
        let strip = egui::Rect::from_min_max(
            egui::pos2(panel_left, search_bottom),
            egui::pos2(panel_left + frozen_left, ui.max_rect().bottom()),
        );
        let painter = ui.painter();
        painter.rect_filled(strip, 0.0, theme::color(GRUVBOX_DARK.raised));
        if view.numbers {
            let painter = painter.with_clip_rect(body_rect);
            let number_right = panel_left + theme::CHROME_INSET_X + number_width - CELL_PAD_X;
            for index in first..(first + count).min(matched.len()) {
                let row_top = scroll_top + TABLE_PAD_Y + index as f32 * row_step - scroll_offset;
                if row_top + row_height < scroll_top || row_top > scroll_top + viewport_height {
                    continue;
                }
                let gutter_band = egui::Rect::from_min_max(
                    egui::pos2(strip.left(), row_top - half_gap),
                    egui::pos2(strip.right(), row_top + row_height + half_gap),
                );
                if state.selected == Some(matched[index]) {
                    painter.rect_filled(gutter_band, 0.0, theme::color(GRUVBOX_DARK.selection));
                } else if hovered == Some(matched[index]) {
                    painter.rect_filled(gutter_band, 0.0, theme::color(GRUVBOX_DARK.border_subtle));
                }
                painter.text(
                    egui::pos2(number_right, row_top + row_height * 0.5),
                    egui::Align2::RIGHT_CENTER,
                    (matched[index] + 1).to_string(),
                    font.clone(),
                    theme::color(GRUVBOX_DARK.text_disabled),
                );
            }
        }
    }

    // Focus ring around the selected row, spanning the full panel width so it
    // reaches into the gutter and up to the panel edges.
    if state.focused
        && let Some(raw) = state.selected
        && let Some(position) = matched.iter().position(|&row| row == raw)
    {
        let row_top = scroll_top + TABLE_PAD_Y + position as f32 * row_step - scroll_offset;
        if row_top + row_height >= scroll_top && row_top <= scroll_top + viewport_height {
            let ring = egui::Rect::from_min_max(
                // Keep the left edge off the panel separator, which is drawn
                // after this pass at `panel_left + 0.5`. The top edge is also
                // kept below the header separator, which is painted after the
                // ring and would otherwise hide its top border.
                egui::pos2(
                    panel_left + 1.0,
                    (row_top - half_gap).max(body_rect.top() + 1.0),
                ),
                egui::pos2(panel_right, row_top + row_height + half_gap),
            );
            // Clip to the body band so the ring hides under the header while
            // scrolling instead of riding over it.
            ui.painter().with_clip_rect(body_rect).rect_stroke(
                ring,
                0.0,
                egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.focus)),
                egui::StrokeKind::Inside,
            );
        }
    }

    // Edge-to-edge separators, repainted over the frozen strip.
    ui.painter()
        .hline(ui.max_rect().x_range(), header_bottom, separator);
    ui.painter()
        .hline(ui.max_rect().x_range(), search_bottom, separator);
    ui.ctx()
        .data_mut(|data| data.insert_temp(hscroll_id, output.state.clamped_offset().x));

    action
}
