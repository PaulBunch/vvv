// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Read-only data-table panel: case-insensitive search, per-column visibility,
//! keyboard row navigation and virtualized rows.
//!
//! [`TableFilter`] holds the pure query/visibility state and caches the matched
//! row indices so a large table is scanned only when the query or the dataset
//! changes, never per frame. [`show`] draws the panel from a [`TableData`]
//! snapshot.

use eframe::egui;
use eframe::egui::emath::GuiRounding;
use vvv_core::{TableColumns, TableData};

use crate::theme;
use vvv_chart::theme::GRUVBOX_DARK;

/// Placeholder shown when no dataset is loaded.
pub const EMPTY_LABEL: &str = "No dataset";

/// Horizontal padding of a table cell, in points.
const CELL_PAD_X: f32 = 4.0;
/// Gap between the row-number gutter and the first data column.
const GUTTER_GAP: f32 = 8.0;
/// Opaque strip at the header row's right edge that holds the eye button.
const EYE_STRIP_WIDTH: f32 = 28.0;
/// Hover plate around the eye (Zed's 22 px wide icon button).
const EYE_HOVER_SIZE: f32 = 22.0;
/// Hover plate around the search clear icon (Zed's square Small button).
const CLEAR_HOVER_SIZE: f32 = 18.0;
/// Vertical breathing room inside the scrolling row body.
const TABLE_PAD_Y: f32 = 6.0;
/// Header labels dissolve into the panel colour over this width before the eye.
const HEADER_FADE_WIDTH: f32 = 30.0;
/// Inset of the column menu from the panel's right edge.
const MENU_WINDOW_INSET: f32 = 8.0;

/// Column-menu content width; the menu adds a `1 px` border on each side.
const MENU_CONTENT_WIDTH: f32 = 200.0;
/// Column-menu border width, mirrored on the frame.
const MENU_BORDER: f32 = 1.0;
/// Total menu width (`200` content plus two `1 px` borders).
const MENU_WIDTH: f32 = MENU_CONTENT_WIDTH + 2.0 * MENU_BORDER;
/// Menu list cap before it scrolls; larger tables keep every column reachable.
const MENU_MAX_LIST_HEIGHT: f32 = 320.0;
/// One column row.
const MENU_ROW_HEIGHT: f32 = 24.0;
/// Row text inset: Zed's outer `Base04` plus inner `Base06`.
const MENU_ROW_INSET_X: f32 = 10.0;
/// Hover-plate inset from the menu's side edges (Zed `Base04`).
const MENU_ROW_GUTTER_X: f32 = 4.0;
/// Vertical breathing room inside the scrolling list.
const MENU_LIST_PAD_Y: f32 = 6.0;
/// End-slot check box.
const MENU_CHECK_SIZE: f32 = 14.0;
/// Air between the truncated name and the check.
const MENU_CHECK_GAP: f32 = 6.0;
/// Check inset from the menu's right edge: outer `4 px` + end-slot `8 px`.
const MENU_CHECK_INSET_X: f32 = MENU_ROW_GUTTER_X + 8.0;
/// Footer padding around the full-width button (Zed `p_1p5`).
const MENU_FOOTER_PAD: i8 = 6;
/// Footer button height (Zed `ButtonSize::Default`).
const MENU_BUTTON_HEIGHT: f32 = 22.0;
/// Air above and below a section header, and therefore above the hover row.
const MENU_SECTION_GAP: f32 = 8.0;
/// Floating-surface radius; Zed's `rounded_lg` for an elevated menu.
const MENU_RADIUS: u8 = 8;

/// A column-visibility change requested by the table panel. The app applies
/// it to [`vvv_core::CoreState`] after the frame draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAction {
    /// Hide the column under the click.
    Hide(usize),
    /// Hide or show one column from the menu.
    Toggle(usize),
    /// Show every column again.
    ShowAll,
    /// Show or hide the row-number gutter.
    ToggleNumbers,
}

/// Pure search cache for the table; the query string itself and column
/// visibility live in the core so `table search=` / `table hide=` and the GUI
/// share one state.
#[derive(Debug, Clone, Default)]
pub struct TableFilter {
    matched: Vec<usize>,
    matched_query: String,
    matched_generation: Option<u64>,
    /// Visibility the matches were computed with; a change re-runs the search.
    matched_visible: Vec<bool>,
    /// Widest character count per column (header included).
    chars: Vec<usize>,
    columns_generation: Option<u64>,
}

impl TableFilter {
    /// Whether `row` matches `query`: an empty query matches every row,
    /// otherwise any visible cell containing the substring (case-insensitive).
    #[must_use]
    pub fn matches(&self, query: &str, row: &[String], columns: &TableColumns) -> bool {
        if query.is_empty() {
            return true;
        }
        let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
        row.iter()
            .enumerate()
            .any(|(column, cell)| columns.is_visible(column) && contains_ci(cell, &needle))
    }

    /// Recomputes the cached matched indices when the query, data or column
    /// visibility changed.
    pub fn refresh(
        &mut self,
        query: &str,
        table: &TableData,
        columns: &TableColumns,
        generation: u64,
    ) {
        if self.matched_generation != Some(generation)
            || self.matched_query != query
            || self.matched_visible != columns.visible()
        {
            self.matched = (0..table.rows.len())
                .filter(|&index| self.matches(query, &table.rows[index], columns))
                .collect();
            self.matched_generation = Some(generation);
            self.matched_query = query.to_string();
            self.matched_visible = columns.visible().to_vec();
        }
    }

    /// Cached matched row indices (call [`refresh`](Self::refresh) first).
    #[must_use]
    pub fn matched(&self) -> &[usize] {
        &self.matched
    }

    /// Recomputes the column character widths and numeric flags only when the
    /// dataset or its column set changed.
    fn refresh_columns(&mut self, table: &TableData, generation: u64) {
        if self.columns_generation == Some(generation) && self.chars.len() == table.columns.len() {
            return;
        }
        self.chars = table
            .columns
            .iter()
            .map(|name| name.chars().count())
            .collect();
        for (index, width) in self.chars.iter_mut().enumerate() {
            for row in &table.rows {
                let len = row.get(index).map_or(0, |cell| cell.chars().count());
                *width = (*width).max(len);
            }
        }
        self.columns_generation = Some(generation);
    }
}

/// Case-insensitive substring test without lowercasing a copy of the whole
/// cell; the table scans every cell on each query change.
fn contains_ci(haystack: &str, needle: &[char]) -> bool {
    let mut window: Vec<char> = Vec::with_capacity(needle.len());
    for ch in haystack.chars() {
        for lower in ch.to_lowercase() {
            window.push(lower);
            if window.len() > needle.len() {
                window.remove(0);
            }
            if window.len() == needle.len() && window == needle {
                return true;
            }
        }
    }
    false
}

/// Selected data-table row (an index into [`TableData::rows`]); the seam for
/// chart linking, not wired in this session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TableState {
    /// Selected raw row index, or `None` for no selection.
    pub selected: Option<usize>,
    /// The table owns the keyboard: arrows and Page keys navigate rows.
    pub focused: bool,
    /// The search field owns the text cursor (horizontal keys edit it).
    pub search_focus: bool,
}

/// Per-frame display inputs that are neither data nor filter state.
#[derive(Debug, Clone, Copy)]
pub struct TableView {
    /// Row navigation keys are live (the table owns the keyboard).
    pub keys: bool,
    /// Show the original row-number gutter.
    pub numbers: bool,
    /// Spaces between columns (minimum `1`).
    pub pad: usize,
}

impl Default for TableView {
    fn default() -> Self {
        Self {
            keys: false,
            numbers: false,
            pad: vvv_core::DEFAULT_TABLE_PAD,
        }
    }
}

/// Idle uses the primary text colour, hidden columns use the Zed Gruvbox
/// changed-state colour, and an open menu wins with the focus colour.
fn eye_color(popup_open: bool, has_hidden: bool) -> egui::Color32 {
    let role = if popup_open {
        GRUVBOX_DARK.focus
    } else if has_hidden {
        GRUVBOX_DARK.warn
    } else {
        GRUVBOX_DARK.text_primary
    };
    theme::color(role)
}

/// Paints a horizontal dissolve from transparent to `color` with an eased
/// profile, so neither edge reads as a sharp vertical boundary.
fn paint_fade(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    const STEPS: usize = 16;
    let mut mesh = egui::Mesh::default();
    for step in 0..=STEPS {
        let t = step as f32 / STEPS as f32;
        let eased = t * t * (3.0 - 2.0 * t);
        let alpha = (eased * 255.0).round() as u8;
        let x = rect.left() + rect.width() * t;
        let vertex = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
        mesh.colored_vertex(egui::pos2(x, rect.top()), vertex);
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), vertex);
    }
    for step in 0..STEPS {
        let index = (step * 2) as u32;
        mesh.add_triangle(index, index + 1, index + 2);
        mesh.add_triangle(index + 1, index + 2, index + 3);
    }
    painter.add(egui::Shape::mesh(mesh));
}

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

/// Zed-style search row: filled with the window surface, magnifier, borderless
/// input and a clear button that appears only when there is a query. Returns
/// the row's bottom edge and the input response (for focus handling).
fn search_row(ui: &mut egui::Ui, query: &mut String) -> (f32, egui::Response) {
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
fn columns_menu(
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

/// Longest prefix of `text` that fits `max_width` once an ellipsis is appended.
fn truncate_to_width(ui: &egui::Ui, text: &str, font: &egui::FontId, max_width: f32) -> String {
    let width = |candidate: &str| {
        ui.painter()
            .layout_no_wrap(candidate.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    };
    if width(text) <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if width(&candidate) <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let mut truncated: String = chars[..low].iter().collect();
    truncated.push('…');
    truncated
}

/// Cell width: the widest text plus `pad` character cells.
fn column_width(chars: usize, pad: usize, advance: f32) -> f32 {
    (chars + pad.max(1)) as f32 * advance
}

/// Last visible column: text plus its left cell padding, without the
/// inter-column gap; the table's right padding owns that space instead.
fn last_column_width(chars: usize, advance: f32) -> f32 {
    chars as f32 * advance + CELL_PAD_X
}

/// Horizontal navigation: `Home`/`End` jump to the edges, `Left`/`Right` snap to
/// the previous/next column start. Consumes those keys while the table owns the
/// keyboard, so the chart does not pan; disabled while a text field has focus.
fn navigate_columns(
    ui: &egui::Ui,
    starts: &[f32],
    total_width: f32,
    viewport: f32,
    current: f32,
    enabled: bool,
) -> Option<f32> {
    if !enabled {
        return None;
    }
    let home = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Home));
    let end = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::End));
    let left = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft));
    let right =
        ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight));
    if !(home || end || left || right) {
        return None;
    }
    let max = (total_width - viewport).max(0.0);
    let target = if home {
        0.0
    } else if end {
        max
    } else if right {
        column_snap(current, starts, max, true)
    } else {
        column_snap(current, starts, max, false)
    };
    Some(target.clamp(0.0, max))
}

/// Offset needed to show the row at `top` fully, or `None` when the current
/// offset already does. Whole pixels keep the motion from oscillating.
fn scroll_target(
    top: f32,
    row_height: f32,
    viewport: f32,
    offset: f32,
    max_offset: f32,
) -> Option<f32> {
    let target = if top < offset {
        top
    } else if top + row_height > offset + viewport {
        top + row_height - viewport
    } else {
        return None;
    };
    Some(target.round().clamp(0.0, max_offset))
}

/// Next/previous column start (`max` when there is no further column).
fn column_snap(current: f32, starts: &[f32], max: f32, forward: bool) -> f32 {
    if forward {
        starts
            .iter()
            .copied()
            .find(|&start| start > current + 0.5)
            .unwrap_or(max)
    } else {
        starts
            .iter()
            .rev()
            .copied()
            .find(|&start| start < current - 0.5)
            .unwrap_or(0.0)
    }
}

/// Moves the selection with arrows / PageUp / PageDown and consumes those keys
/// so the chart does not also pan. Returns the new position within `matched`.
fn navigate(
    ui: &egui::Ui,
    matched: &[usize],
    page: usize,
    state: &mut TableState,
) -> Option<usize> {
    let down = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
    let up = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
    let page_down =
        ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown));
    let page_up = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp));
    if matched.is_empty() || !(down || up || page_down || page_up) {
        return None;
    }
    let step = if page_down || page_up {
        page as isize
    } else {
        1
    };
    let delta = if up || page_up { -step } else { step };
    let last = matched.len() - 1;
    let current = state
        .selected
        .and_then(|raw| matched.iter().position(|&row| row == raw));
    let position = match current {
        Some(current) => (current as isize + delta).clamp(0, last as isize) as usize,
        // Down starts at the first row, Up at the last.
        None if delta < 0 => last,
        None => 0,
    };
    state.selected = Some(matched[position]);
    Some(position)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: usize) -> TableData {
        TableData::new(
            vec!["x".to_string(), "y".to_string(), "z".to_string()],
            (0..rows)
                .map(|index| {
                    vec![
                        format!("{index}"),
                        format!("{}", index * 2),
                        format!("v{index}"),
                    ]
                })
                .collect(),
            Some(0),
            vec![1],
        )
    }

    #[test]
    fn empty_query_matches_every_row() {
        let filter = TableFilter::default();
        let columns = TableColumns::default();
        assert!(filter.matches("", &["a".to_string(), "b".to_string()], &columns));
        assert!(filter.matches("", &[], &columns));
    }

    #[test]
    fn matches_is_case_insensitive_substring() {
        let filter = TableFilter::default();
        let columns = TableColumns::default();
        assert!(filter.matches("AB", &["xabz".to_string()], &columns));
        assert!(!filter.matches("AB", &["xyz".to_string()], &columns));
    }

    #[test]
    fn multi_word_query_matches_the_phrase() {
        let data = TableData::new(
            vec!["alpha".to_string(), "beta".to_string()],
            vec![
                vec!["open high".to_string(), "1".to_string()],
                vec!["open low".to_string(), "2".to_string()],
            ],
            Some(0),
            vec![0],
        );
        let mut filter = TableFilter::default();
        let columns = TableColumns::all_visible(data.columns.len());
        filter.refresh("open high", &data, &columns, 0);
        assert_eq!(filter.matched(), [0]);
    }

    #[test]
    fn search_box_shows_the_core_query() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        let mut query = "open high".to_string();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                &data,
                0,
                &mut query,
                &mut filter,
                &columns,
                &mut state,
                TableView::default(),
            );
        });
        output.textures_delta.clear();
        assert!(rendered_text(&output).contains("open high"));
    }

    #[test]
    fn clicking_a_header_hides_the_column() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let pos = egui::pos2(20.0, theme::CHROME_HEIGHT + 15.0);

        // The first frame registers the header rects for hit-testing.
        frame(&ctx, &data, &mut filter, &mut state, vec![]);
        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        let action = frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![pointer(pos, false)],
        );

        assert_eq!(action, Some(TableAction::Hide(0)));
    }

    fn wide_table() -> TableData {
        TableData::new(
            (0..30).map(|index| format!("col{index}")).collect(),
            vec![(0..30).map(|index| index.to_string()).collect()],
            Some(0),
            vec![1],
        )
    }

    #[test]
    fn clicking_the_eye_does_not_hide_a_column_under_it() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = wide_table();
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        // The header row is wide enough that a cell sits under the eye strip.
        let pos = egui::pos2(590.0, theme::CHROME_HEIGHT + 15.0);

        frame(&ctx, &data, &mut filter, &mut state, vec![]);
        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        let action = frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![pointer(pos, false)],
        );

        assert_eq!(action, None, "the eye covers the header it floats over");
    }

    fn positions_for(
        ctx: &egui::Context,
        data: &TableData,
        filter: &mut TableFilter,
        columns: &TableColumns,
        state: &mut TableState,
    ) -> Vec<(f32, f32, String)> {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                data,
                0,
                &mut String::new(),
                filter,
                columns,
                state,
                TableView::default(),
            );
        });
        output.textures_delta.clear();
        label_positions(&output)
    }

    #[test]
    fn hidden_columns_collapse_their_space() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(3);
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let mut columns = TableColumns::all_visible(data.columns.len());
        let left = |positions: &[(f32, f32, String)], label: &str| -> f32 {
            positions
                .iter()
                .find(|(_, _, text)| text == label)
                .map_or_else(|| panic!("{label} not rendered"), |(left, _, _)| *left)
        };

        let before = positions_for(&ctx, &data, &mut filter, &columns, &mut state);
        let (x, y) = (left(&before, "x"), left(&before, "y"));
        columns.hide(0);
        let after = positions_for(&ctx, &data, &mut filter, &columns, &mut state);

        assert!(
            !after.iter().any(|(_, _, text)| text == "x"),
            "a hidden header is not drawn"
        );
        assert_eq!(left(&after, "y"), x, "the neighbour takes x's place");
        assert!(
            ((left(&after, "z") - left(&after, "y")) - (y - x)).abs() < 0.5,
            "z keeps its width and moves up one slot"
        );
        assert!(
            (left(&after, "v0") - left(&after, "z")).abs() < 0.5,
            "body cells follow the collapsed header"
        );
    }

    fn columns_menu_frame(
        ctx: &egui::Context,
        columns: &TableColumns,
        names: &[String],
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Option<TableAction>) {
        columns_menu_frame_numbers(ctx, columns, names, false, events)
    }

    fn columns_menu_frame_numbers(
        ctx: &egui::Context,
        columns: &TableColumns,
        names: &[String],
        numbers: bool,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Option<TableAction>) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(300.0, 300.0),
            )),
            events,
            ..egui::RawInput::default()
        };
        let mut action = None;
        let mut output = ctx.run_ui(raw, |ui| {
            action = columns_menu(ui, columns, names, numbers);
        });
        output.textures_delta.clear();
        (output, action)
    }

    #[test]
    fn dropdown_lists_every_column_and_toggles_it() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string()];
        let mut columns = TableColumns::all_visible(names.len());
        columns.hide(1);

        let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let text = rendered_text(&output);
        for expected in ["alpha", "beta", "Show all"] {
            assert!(text.contains(expected), "{expected} missing: {text:?}");
        }

        // Click the first row's checkbox.
        let pos = text_rects(&output)
            .into_iter()
            .find(|(_, label)| label == "alpha")
            .expect("first row not rendered")
            .0
            .center();
        columns_menu_frame(
            &ctx,
            &columns,
            &names,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        let (_, action) = columns_menu_frame(&ctx, &columns, &names, vec![pointer(pos, false)]);
        assert_eq!(action, Some(TableAction::Toggle(0)));
        if let Some(TableAction::Toggle(index)) = action {
            columns.toggle(index);
        }
        assert!(!columns.is_visible(0), "the row hid the first column");
        assert!(!columns.is_visible(1), "other rows are untouched");
    }

    fn walk_shapes(shape: &egui::Shape, visit: &mut dyn FnMut(&egui::Shape)) {
        visit(shape);
        if let egui::Shape::Vec(inner) = shape {
            for shape in inner {
                walk_shapes(shape, visit);
            }
        }
    }

    fn text_rects(output: &egui::FullOutput) -> Vec<(egui::Rect, String)> {
        let mut out = Vec::new();
        for clipped in &output.shapes {
            walk_shapes(&clipped.shape, &mut |shape| {
                if let egui::Shape::Text(text) = shape {
                    out.push((
                        egui::Rect::from_min_size(text.pos, text.galley.size()),
                        text.galley.text().to_owned(),
                    ));
                }
            });
        }
        out
    }

    fn count_rects_narrower_than(output: &egui::FullOutput, width: f32) -> usize {
        let mut count = 0;
        for clipped in &output.shapes {
            walk_shapes(&clipped.shape, &mut |shape| {
                if let egui::Shape::Rect(rect) = shape
                    && rect.rect.width() < width
                {
                    count += 1;
                }
            });
        }
        count
    }

    fn count_segments(output: &egui::FullOutput, color: egui::Color32) -> usize {
        let mut count = 0;
        for clipped in &output.shapes {
            walk_shapes(&clipped.shape, &mut |shape| {
                if let egui::Shape::LineSegment { stroke, .. } = shape
                    && stroke.color == color
                {
                    count += 1;
                }
            });
        }
        count
    }

    /// Paths and circles stroked in `color` (the eye icon uses both).
    fn count_strokes(output: &egui::FullOutput, color: egui::Color32) -> usize {
        let mut count = 0;
        for clipped in &output.shapes {
            walk_shapes(&clipped.shape, &mut |shape| match shape {
                egui::Shape::Path(path) if matches!(path.stroke.color, egui::epaint::ColorMode::Solid(c) if c == color) =>
                {
                    count += 1;
                }
                egui::Shape::Circle(circle) if circle.stroke.color == color => count += 1,
                _ => {}
            });
        }
        count
    }

    fn rects(output: &egui::FullOutput) -> Vec<egui::Rect> {
        let mut out = Vec::new();
        for clipped in &output.shapes {
            walk_shapes(&clipped.shape, &mut |shape| {
                if let egui::Shape::Rect(rect) = shape {
                    out.push(rect.rect);
                }
            });
        }
        out
    }

    fn focus_ring(output: &egui::FullOutput) -> Option<egui::Rect> {
        let color = theme::color(GRUVBOX_DARK.focus);
        let mut ring = None;
        for clipped in &output.shapes {
            walk_shapes(&clipped.shape, &mut |shape| {
                if let egui::Shape::Rect(rect) = shape
                    && rect.stroke.color == color
                    && rect.stroke.width > 0.0
                {
                    ring = Some(rect.rect);
                }
            });
        }
        ring
    }

    fn divider_ys(output: &egui::FullOutput) -> Vec<f32> {
        let color = theme::color(GRUVBOX_DARK.border_subtle);
        let mut out = Vec::new();
        for clipped in &output.shapes {
            walk_shapes(&clipped.shape, &mut |shape| {
                if let egui::Shape::LineSegment { points, stroke } = shape
                    && stroke.color == color
                    && (points[0].y - points[1].y).abs() < 0.1
                {
                    out.push(points[0].y);
                }
            });
        }
        out
    }

    #[test]
    fn sections_share_one_vertical_rhythm() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let texts = text_rects(&output);
        let center = |label: &str| {
            texts.iter().find(|(_, text)| text == label).map_or_else(
                || panic!("{label} not rendered"),
                |(rect, _)| rect.center().y,
            )
        };
        let header = ctx.fonts_mut(|fonts| fonts.row_height(&theme::tag_font()));
        let gap_to_row = header * 0.5 + MENU_SECTION_GAP + MENU_ROW_HEIGHT * 0.5;

        let columns = center("Columns");
        assert!(
            (columns - (MENU_SECTION_GAP + header * 0.5)).abs() < 0.5,
            "the first header must not stick to the top edge"
        );
        assert!(
            (center("alpha") - columns - gap_to_row).abs() < 0.5,
            "the gap above and below a header must match"
        );
        assert!(
            (center("Numbers") - center("Rows") - gap_to_row).abs() < 0.5,
            "the Rows section follows the same rhythm"
        );

        let dividers = divider_ys(&output);
        assert_eq!(dividers.len(), 2, "one divider per section edge");
        let list_bottom = MENU_SECTION_GAP
            + header
            + MENU_SECTION_GAP
            + names.len() as f32 * MENU_ROW_HEIGHT
            + MENU_LIST_PAD_Y;
        assert!(
            (dividers[0] - list_bottom).abs() < 0.5,
            "the column list keeps its bottom padding before the divider"
        );
        let rows_bottom =
            MENU_SECTION_GAP + header + MENU_SECTION_GAP + MENU_ROW_HEIGHT + MENU_LIST_PAD_Y;
        assert!(
            (dividers[1] - dividers[0] - rows_bottom).abs() < 0.5,
            "the Rows section keeps the same bottom padding"
        );
    }

    #[test]
    fn row_hover_plate_is_inset_from_the_menu_edges() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (layout, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let pos = text_rects(&layout)
            .into_iter()
            .find(|(_, label)| label == "alpha")
            .expect("first row not rendered")
            .0
            .center();
        let (output, _) =
            columns_menu_frame(&ctx, &columns, &names, vec![egui::Event::PointerMoved(pos)]);
        let expected_width = MENU_CONTENT_WIDTH - 2.0 * MENU_ROW_GUTTER_X;
        assert!(
            rects(&output).iter().any(|rect| {
                (rect.width() - expected_width).abs() < 0.5
                    && (rect.left() - MENU_ROW_GUTTER_X).abs() < 0.5
            }),
            "hover plate must lift off both side edges"
        );
    }

    #[test]
    fn eye_colour_tracks_open_and_hidden_state() {
        assert_eq!(
            eye_color(true, true),
            theme::color(GRUVBOX_DARK.focus),
            "an open menu wins over the hidden-column marker"
        );
        assert_eq!(eye_color(true, false), theme::color(GRUVBOX_DARK.focus));
        assert_eq!(
            eye_color(false, true),
            theme::color(GRUVBOX_DARK.warn),
            "hidden columns use the changed-state colour"
        );
        assert_eq!(
            eye_color(false, false),
            theme::color(GRUVBOX_DARK.text_primary),
            "an idle eye matches the primary text"
        );
    }

    #[test]
    fn columns_menu_has_a_fixed_202_px_width() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(300.0, 300.0),
            )),
            ..egui::RawInput::default()
        };
        let mut content_width = 0.0;
        let mut output = ctx.run_ui(raw, |ui| {
            columns_menu(ui, &columns, &names, false);
            content_width = ui.min_rect().width();
        });
        output.textures_delta.clear();
        assert_eq!(content_width, MENU_CONTENT_WIDTH);
        assert_eq!(MENU_WIDTH, 202.0, "200 content plus two 1 px borders");
    }

    #[test]
    fn check_is_drawn_only_for_visible_columns() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()];
        let mut columns = TableColumns::all_visible(names.len());
        columns.hide(1);
        let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let check_segments = count_segments(&output, theme::color(GRUVBOX_DARK.focus));
        assert_eq!(
            check_segments,
            2 * 2,
            "one two-segment check per visible column, none for the hidden one"
        );
    }

    #[test]
    fn rows_have_no_standard_checkbox() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        assert_eq!(
            count_rects_narrower_than(&output, 30.0),
            0,
            "a stock checkbox would paint a small square"
        );
    }

    #[test]
    fn clicking_anywhere_in_a_row_toggles_it() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (layout, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let pos = text_rects(&layout)
            .into_iter()
            .find(|(_, label)| label == "alpha")
            .expect("first row not rendered")
            .0
            .center();
        columns_menu_frame(&ctx, &columns, &names, vec![]);
        columns_menu_frame(
            &ctx,
            &columns,
            &names,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        let (_, action) = columns_menu_frame(&ctx, &columns, &names, vec![pointer(pos, false)]);
        assert_eq!(action, Some(TableAction::Toggle(0)));
    }

    #[test]
    fn long_column_name_is_truncated_with_an_ellipsis() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let long = "a".repeat(80);
        let names = vec![long.clone()];
        let columns = TableColumns::all_visible(names.len());
        let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let text = rendered_text(&output);
        assert!(text.contains('…'), "truncation marker missing: {text:?}");
        assert!(!text.contains(&long), "the full name must not fit");
        let max = MENU_CONTENT_WIDTH
            - MENU_ROW_INSET_X
            - MENU_CHECK_INSET_X
            - MENU_CHECK_SIZE
            - MENU_CHECK_GAP;
        let truncated = text_rects(&output)
            .into_iter()
            .find(|(_, label)| label.contains('…'))
            .expect("truncated label not rendered");
        assert!(truncated.0.width() <= max + 0.5);
    }

    #[test]
    fn row_numbers_toggle_has_its_own_menu_row() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (output, _) = columns_menu_frame_numbers(&ctx, &columns, &names, false, vec![]);
        let text = rendered_text(&output);
        for expected in ["Columns", "Rows", "Numbers"] {
            assert!(text.contains(expected), "{expected} missing: {text:?}");
        }
        let pos = text_rects(&output)
            .into_iter()
            .find(|(_, label)| label == "Numbers")
            .expect("row-number row not rendered")
            .0
            .center();
        columns_menu_frame_numbers(
            &ctx,
            &columns,
            &names,
            false,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        let (_, action) =
            columns_menu_frame_numbers(&ctx, &columns, &names, false, vec![pointer(pos, false)]);
        assert_eq!(action, Some(TableAction::ToggleNumbers));
    }

    #[test]
    fn row_numbers_check_follows_the_flag() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (off, _) = columns_menu_frame_numbers(&ctx, &columns, &names, false, vec![]);
        let (on, _) = columns_menu_frame_numbers(&ctx, &columns, &names, true, vec![]);
        let focus = theme::color(GRUVBOX_DARK.focus);
        assert_eq!(count_segments(&off, focus), 2, "only the alpha check");
        assert_eq!(
            count_segments(&on, focus),
            4,
            "the gutter adds one two-segment check"
        );
    }

    #[test]
    fn row_numbers_toggle_does_not_touch_the_eye_colour() {
        // The eye tracks `TableColumns` only; the gutter lives in the core.
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
        let mut columns = TableColumns::all_visible(data.columns.len());
        columns.hide(1);
        let warn = theme::color(GRUVBOX_DARK.warn);
        let render = |numbers: bool| {
            let mut filter = TableFilter::default();
            let mut state = TableState::default();
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 400.0),
                )),
                ..egui::RawInput::default()
            };
            let mut output = ctx.run_ui(raw, |ui| {
                show(
                    ui,
                    &data,
                    0,
                    &mut String::new(),
                    &mut filter,
                    &columns,
                    &mut state,
                    TableView {
                        numbers,
                        ..TableView::default()
                    },
                );
            });
            output.textures_delta.clear();
            count_strokes(&output, warn)
        };
        let off = render(false);
        assert!(off > 0, "a hidden column paints the eye with `warn`");
        assert_eq!(render(true), off, "the gutter must not recolour the eye");
    }

    #[test]
    fn show_all_click_returns_show_all() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let pos = text_rects(&output)
            .into_iter()
            .find(|(_, label)| label == "Show all")
            .expect("footer button not rendered")
            .0
            .center();
        columns_menu_frame(
            &ctx,
            &columns,
            &names,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        let (_, action) = columns_menu_frame(&ctx, &columns, &names, vec![pointer(pos, false)]);
        assert_eq!(action, Some(TableAction::ShowAll));
    }

    #[test]
    fn row_hover_does_not_move_content() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (plain, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let pos = text_rects(&plain)
            .into_iter()
            .find(|(_, label)| label == "alpha")
            .expect("first row not rendered")
            .0
            .center();
        let (hovered, _) =
            columns_menu_frame(&ctx, &columns, &names, vec![egui::Event::PointerMoved(pos)]);
        assert_eq!(text_rects(&plain), text_rects(&hovered));
    }

    #[test]
    fn columns_menu_render_smoke_draws_names_and_footer() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let names = vec!["alpha".to_string(), "beta".to_string()];
        let columns = TableColumns::all_visible(names.len());
        let (output, _) = columns_menu_frame(&ctx, &columns, &names, vec![]);
        let text = rendered_text(&output);
        for expected in ["Columns", "Rows", "Numbers", "alpha", "beta", "Show all"] {
            assert!(text.contains(expected), "{expected} missing: {text:?}");
        }
        assert!(
            !text.contains("Second use"),
            "ScrollArea id clash: {text:?}"
        );
    }

    fn two_column_table() -> TableData {
        TableData::new(
            vec!["alpha".to_string(), "beta".to_string()],
            vec![
                vec!["aaa".to_string(), "111".to_string()],
                vec!["aaaa".to_string(), "-2.5".to_string()],
            ],
            Some(0),
            vec![0],
        )
    }

    #[test]
    fn columns_are_sized_from_header_and_cells() {
        let mut filter = TableFilter::default();
        filter.refresh_columns(&two_column_table(), 0);
        assert_eq!(filter.chars, [5, 4]);

        filter.refresh_columns(&two_column_table(), 0);
        assert_eq!(filter.chars, [5, 4]);
    }

    #[test]
    fn column_width_adds_the_configured_gap() {
        let advance = 7.0;
        assert_eq!(column_width(5, 2, advance), 49.0);
        assert_eq!(column_width(5, 3, advance), 56.0);
        assert_eq!(column_width(5, 0, advance), 42.0, "gap is at least one");
    }

    fn label_positions(output: &egui::FullOutput) -> Vec<(f32, f32, String)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(f32, f32, String)>) {
            match shape {
                egui::Shape::Text(text) => out.push((
                    text.pos.x,
                    text.pos.x + text.galley.size().x,
                    text.galley.text().to_owned(),
                )),
                egui::Shape::Vec(inner) => {
                    for shape in inner {
                        walk(shape, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in &output.shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn header_and_body_share_a_column_left_edge() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                &data,
                0,
                &mut String::new(),
                &mut filter,
                &columns,
                &mut state,
                TableView::default(),
            );
        });
        output.textures_delta.clear();
        let positions = label_positions(&output);
        let edges = |text: &str| {
            positions
                .iter()
                .find(|(_, _, label)| label == text)
                .map_or_else(
                    || panic!("{text} not rendered"),
                    |(left, right, _)| (*left, *right),
                )
        };
        assert_eq!(
            edges("alpha").0,
            edges("aaa").0,
            "header and cell left edges"
        );
        assert!(
            (edges("111").0 - edges("beta").0).abs() < 0.5,
            "values are left-aligned like header names"
        );
        assert!((edges("-2.5").0 - edges("beta").0).abs() < 0.5);
    }

    #[test]
    fn first_row_is_inset_below_the_header() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(3);
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                &data,
                0,
                &mut String::new(),
                &mut filter,
                &columns,
                &mut state,
                TableView::default(),
            );
        });
        output.textures_delta.clear();
        let first_top = text_rects(&output)
            .into_iter()
            .find(|(_, text)| text == "v0")
            .expect("first body row not rendered")
            .0
            .top();
        let header_bottom = theme::CHROME_HEIGHT * 2.0;
        assert!(
            first_top >= header_bottom + TABLE_PAD_Y - 0.5,
            "the first row must sit below the inner top padding"
        );
        assert!(first_top < header_bottom + TABLE_PAD_Y + theme::ROW_UI);
    }

    #[test]
    fn content_is_padded_by_two_character_cells() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        let positions = positions_for(&ctx, &data, &mut filter, &columns, &mut state);
        let alpha_left = positions
            .iter()
            .find(|(_, _, text)| text == "alpha")
            .expect("alpha header not rendered")
            .0;
        let font = egui::TextStyle::Monospace.resolve(&ctx.style_of(egui::Theme::Dark));
        let advance = ctx.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        assert!(
            (alpha_left - (2.0 * advance + CELL_PAD_X)).abs() < 0.5,
            "first column starts after two character cells of padding"
        );
    }

    #[test]
    fn last_visible_column_has_no_trailing_gap() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        // The first frame registers the header rects for hover.
        let positions = positions_for(&ctx, &data, &mut filter, &columns, &mut state);
        let beta_left = positions
            .iter()
            .find(|(_, _, text)| text == "beta")
            .expect("beta header not rendered")
            .0;
        let pos = egui::pos2(beta_left + 1.0, theme::CHROME_HEIGHT + 15.0);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            events: vec![egui::Event::PointerMoved(pos)],
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                &data,
                0,
                &mut String::new(),
                &mut filter,
                &columns,
                &mut state,
                TableView::default(),
            );
        });
        output.textures_delta.clear();
        let font = egui::TextStyle::Monospace.resolve(&ctx.style_of(egui::Theme::Dark));
        let advance = ctx.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        let expected = last_column_width(data.columns[1].chars().count(), advance);
        assert!(
            rects(&output).iter().any(|rect| {
                (rect.top() - theme::CHROME_HEIGHT).abs() < 0.5
                    && (rect.height() - theme::CHROME_HEIGHT).abs() < 0.5
                    && (rect.width() - expected).abs() < 0.5
            }),
            "the last header hover must not include the inter-column gap"
        );
    }

    #[test]
    fn row_numbers_render_a_gutter() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                &data,
                0,
                &mut String::new(),
                &mut filter,
                &columns,
                &mut state,
                TableView {
                    numbers: true,
                    ..TableView::default()
                },
            );
        });
        output.textures_delta.clear();
        let text = rendered_text(&output);
        for expected in ["1", "2"] {
            assert!(text.contains(expected), "{expected} missing: {text:?}");
        }
        assert!(!text.contains('#'), "service gutter has no label: {text:?}");

        // The gutter must not shift the header away from the body cells.
        let positions = label_positions(&output);
        let left = |text: &str| {
            positions
                .iter()
                .find(|(_, _, label)| label == text)
                .map_or_else(|| panic!("{text} not rendered"), |(x, _, _)| *x)
        };
        assert!(
            (left("alpha") - left("aaa")).abs() < 0.5,
            "gutter keeps columns aligned"
        );
    }

    #[test]
    fn column_keys_snap_to_column_starts() {
        let starts = [0.0, 10.0, 20.0, 30.0];
        assert_eq!(column_snap(0.0, &starts, 15.0, true), 10.0);
        assert_eq!(column_snap(10.0, &starts, 15.0, true), 20.0);
        assert_eq!(column_snap(5.0, &starts, 15.0, false), 0.0);
        assert_eq!(
            column_snap(30.0, &starts, 15.0, true),
            15.0,
            "no next column: clamp to the right edge"
        );
    }

    #[test]
    fn scrolling_happens_only_when_the_row_leaves_the_viewport() {
        // Viewport 100 high, rows 16 high.
        assert_eq!(scroll_target(80.0, 16.0, 100.0, 0.0, 500.0), None);
        assert_eq!(scroll_target(96.0, 16.0, 100.0, 0.0, 500.0), Some(12.0));
        assert_eq!(scroll_target(10.0, 16.0, 100.0, 20.0, 500.0), Some(10.0));
        assert_eq!(scroll_target(0.0, 16.0, 100.0, 5.0, 500.0), Some(0.0));
        assert_eq!(
            scroll_target(490.0, 16.0, 100.0, 400.0, 400.0),
            Some(400.0),
            "clamped at the content end"
        );
    }

    #[test]
    fn refresh_recomputes_on_query_change() {
        let data = table(3);
        let mut filter = TableFilter::default();
        let columns = TableColumns::all_visible(data.columns.len());
        filter.refresh("", &data, &columns, 0);
        assert_eq!(filter.matched(), [0usize, 1, 2]);

        filter.refresh("v1", &data, &columns, 0);
        assert_eq!(filter.matched(), [1usize]);
    }

    #[test]
    fn refresh_recomputes_on_generation_change() {
        let mut filter = TableFilter::default();
        let columns = TableColumns::default();
        filter.refresh("", &table(2), &columns, 1);
        assert_eq!(filter.matched(), [0usize, 1]);

        filter.refresh("", &table(1), &columns, 2);
        assert_eq!(filter.matched(), [0usize]);
    }

    #[test]
    fn search_ignores_hidden_columns() {
        let data = two_column_table();
        let mut filter = TableFilter::default();
        let mut columns = TableColumns::all_visible(data.columns.len());
        filter.refresh("111", &data, &columns, 0);
        assert_eq!(filter.matched(), [0], "beta matches while visible");

        columns.hide(1);
        filter.refresh("111", &data, &columns, 0);
        assert!(filter.matched().is_empty(), "hidden cells are not searched");

        filter.refresh("aaaa", &data, &columns, 0);
        assert_eq!(filter.matched(), [1], "visible columns still match");

        columns.show_all();
        filter.refresh("111", &data, &columns, 0);
        assert_eq!(filter.matched(), [0], "showing a column re-runs the search");
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn frame(
        ctx: &egui::Context,
        data: &TableData,
        filter: &mut TableFilter,
        state: &mut TableState,
        events: Vec<egui::Event>,
    ) -> Option<TableAction> {
        frame_query(ctx, data, "", filter, state, events)
    }

    fn frame_query(
        ctx: &egui::Context,
        data: &TableData,
        query: &str,
        filter: &mut TableFilter,
        state: &mut TableState,
        events: Vec<egui::Event>,
    ) -> Option<TableAction> {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            events,
            ..egui::RawInput::default()
        };
        let columns = TableColumns::all_visible(data.columns.len());
        let mut query = query.to_string();
        let mut action = None;
        let mut output = ctx.run_ui(raw, |ui| {
            action = show(
                ui,
                data,
                0,
                &mut query,
                filter,
                &columns,
                state,
                TableView {
                    keys: true,
                    ..TableView::default()
                },
            );
        });
        output.textures_delta.clear();
        action
    }

    fn frame_output(
        ctx: &egui::Context,
        data: &TableData,
        filter: &mut TableFilter,
        columns: &TableColumns,
        state: &mut TableState,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            events,
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                data,
                0,
                &mut String::new(),
                filter,
                columns,
                state,
                TableView {
                    keys: true,
                    ..TableView::default()
                },
            );
        });
        output.textures_delta.clear();
        output
    }

    #[test]
    fn keyboard_navigation_reveals_the_scroll_padding() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(40);
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);

        for _ in 0..10 {
            frame_output(
                &ctx,
                &data,
                &mut filter,
                &columns,
                &mut state,
                vec![key(egui::Key::PageDown)],
            );
        }
        let bottom = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
        let last_bottom = text_rects(&bottom)
            .into_iter()
            .find(|(_, text)| text == "v39")
            .expect("last row not rendered")
            .0
            .bottom();
        assert!(
            last_bottom <= 400.0 - TABLE_PAD_Y + 0.5,
            "the bottom padding must be visible at the last row"
        );

        for _ in 0..10 {
            frame_output(
                &ctx,
                &data,
                &mut filter,
                &columns,
                &mut state,
                vec![key(egui::Key::PageUp)],
            );
        }
        let top = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
        let first_top = text_rects(&top)
            .into_iter()
            .find(|(_, text)| text == "v0")
            .expect("first row not rendered")
            .0
            .top();
        let header_bottom = theme::CHROME_HEIGHT * 2.0;
        assert!(
            first_top >= header_bottom + TABLE_PAD_Y - 0.5,
            "the top padding must be visible at the first row"
        );
    }

    #[test]
    fn keyboard_scroll_keeps_the_focus_ring_inside_the_body() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(40);
        let mut filter = TableFilter::default();
        let mut state = TableState {
            focused: true,
            ..TableState::default()
        };
        let columns = TableColumns::all_visible(data.columns.len());
        frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);

        // Two pages land on an interior row at the bottom of the viewport.
        for _ in 0..2 {
            frame_output(
                &ctx,
                &data,
                &mut filter,
                &columns,
                &mut state,
                vec![key(egui::Key::PageDown)],
            );
        }
        let bottom = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
        let body_top = theme::CHROME_HEIGHT * 2.0;
        let ring = focus_ring(&bottom).expect("bottom focus ring not drawn");
        assert!(
            ring.top() >= body_top - 0.5 && ring.bottom() <= 400.0 + 0.5,
            "bottom focus ring clipped: {ring:?}"
        );

        // Walk back to the second row so an interior row sits at the top edge.
        while state.selected.unwrap_or(0) > 1 {
            frame_output(
                &ctx,
                &data,
                &mut filter,
                &columns,
                &mut state,
                vec![key(egui::Key::ArrowUp)],
            );
        }
        let top = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
        let ring = focus_ring(&top).expect("top focus ring not drawn");
        assert!(
            ring.top() >= body_top + 0.5 && ring.bottom() <= 400.0 + 0.5,
            "top focus ring hidden under the header separator: {ring:?}"
        );
    }

    #[test]
    fn keys_move_the_selection_and_clamp() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(40);
        let mut filter = TableFilter::default();
        let mut state = TableState::default();

        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![key(egui::Key::ArrowDown)],
        );
        assert_eq!(state.selected, Some(0));
        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![key(egui::Key::ArrowDown)],
        );
        assert_eq!(state.selected, Some(1));
        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![key(egui::Key::ArrowUp)],
        );
        assert_eq!(state.selected, Some(0));
        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![key(egui::Key::ArrowUp)],
        );
        assert_eq!(state.selected, Some(0), "arrow up clamps at the first row");

        for _ in 0..40 {
            frame(
                &ctx,
                &data,
                &mut filter,
                &mut state,
                vec![key(egui::Key::PageDown)],
            );
        }
        assert_eq!(state.selected, Some(39), "pages clamp at the last row");
        for _ in 0..40 {
            frame(
                &ctx,
                &data,
                &mut filter,
                &mut state,
                vec![key(egui::Key::PageUp)],
            );
        }
        assert_eq!(state.selected, Some(0));
    }

    #[test]
    fn keys_navigate_only_matched_rows() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(10);
        let mut filter = TableFilter::default();
        let mut state = TableState::default();

        frame_query(
            &ctx,
            &data,
            "v1",
            &mut filter,
            &mut state,
            vec![key(egui::Key::ArrowDown)],
        );
        assert_eq!(state.selected, Some(1));
        frame_query(
            &ctx,
            &data,
            "v1",
            &mut filter,
            &mut state,
            vec![key(egui::Key::ArrowDown)],
        );
        assert_eq!(state.selected, Some(1), "no next match");
    }

    fn rendered_text(output: &egui::FullOutput) -> String {
        fn walk_shape(shape: &egui::Shape, text: &mut String) {
            match shape {
                egui::Shape::Text(text_shape) => {
                    text.push_str(text_shape.galley.text());
                    text.push('\n');
                }
                egui::Shape::Vec(inner) => {
                    for shape in inner {
                        walk_shape(shape, text);
                    }
                }
                _ => {}
            }
        }
        let mut text = String::new();
        for clipped in &output.shapes {
            walk_shape(&clipped.shape, &mut text);
        }
        text
    }

    #[test]
    fn render_smoke_draws_rows() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(10);
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                &data,
                0,
                &mut String::new(),
                &mut filter,
                &columns,
                &mut state,
                TableView {
                    keys: true,
                    ..TableView::default()
                },
            );
        });
        output.textures_delta.clear();
        let text = rendered_text(&output);
        // A body cell must render; a ScrollArea id clash would replace the rows
        // with egui's "Second use of ScrollArea" debug overlay.
        assert!(text.contains("v3"), "table body did not render: {text:?}");
        assert!(
            !text.contains("Second use"),
            "ScrollArea id clash: {text:?}"
        );
    }

    #[test]
    fn large_table_is_virtualized() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = table(100_000);
        let mut filter = TableFilter::default();
        let mut state = TableState::default();
        let columns = TableColumns::all_visible(data.columns.len());
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 600.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(
                ui,
                &data,
                0,
                &mut String::new(),
                &mut filter,
                &columns,
                &mut state,
                TableView {
                    keys: true,
                    ..TableView::default()
                },
            );
        });
        output.textures_delta.clear();
        assert!(
            output.shapes.len() < 1000,
            "large table was not virtualized: {} shapes",
            output.shapes.len()
        );
    }
}
