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
use vvv_core::TableData;

use crate::theme;
use vvv_chart::theme::GRUVBOX_DARK;

/// Placeholder shown when no dataset is loaded.
pub const EMPTY_LABEL: &str = "No dataset";

/// Horizontal padding of a table cell, in points.
const CELL_PAD_X: f32 = 4.0;
/// Gap between the row-number gutter and the first data column.
const GUTTER_GAP: f32 = 8.0;

/// Pure search + column-visibility state for the table.
#[derive(Debug, Clone, Default)]
pub struct TableFilter {
    query: String,
    visible: Vec<bool>,
    matched: Vec<usize>,
    matched_query: String,
    matched_generation: Option<u64>,
    /// Widest character count per column (header included).
    chars: Vec<usize>,
    columns_generation: Option<u64>,
}

impl TableFilter {
    /// The current search substring.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Mutable access for the `egui` search box.
    #[must_use]
    pub fn query_mut(&mut self) -> &mut String {
        &mut self.query
    }

    /// Whether `column` is shown.
    #[must_use]
    pub fn is_visible(&self, column: usize) -> bool {
        self.visible.get(column).copied().unwrap_or(true)
    }

    /// Toggles the visibility of `column`.
    pub fn toggle_column(&mut self, column: usize) {
        if let Some(visible) = self.visible.get_mut(column) {
            *visible = !*visible;
        }
    }

    /// Resizes the visibility vector to the table's column count.
    pub fn set_column_count(&mut self, count: usize) {
        self.visible.resize(count, true);
    }

    /// Whether `row` matches the query: an empty query matches every row,
    /// otherwise any cell containing the substring (case-insensitive).
    #[must_use]
    pub fn matches(&self, row: &[String]) -> bool {
        if self.query.is_empty() {
            return true;
        }
        let needle: Vec<char> = self.query.chars().flat_map(char::to_lowercase).collect();
        row.iter().any(|cell| contains_ci(cell, &needle))
    }

    /// Recomputes the cached matched indices when the query or data changed.
    pub fn refresh(&mut self, table: &TableData, generation: u64) {
        if self.matched_generation != Some(generation) || self.matched_query != self.query {
            self.matched = (0..table.rows.len())
                .filter(|&index| self.matches(&table.rows[index]))
                .collect();
            self.matched_generation = Some(generation);
            self.matched_query.clone_from(&self.query);
        }
    }

    /// Cached matched row indices (call [`refresh`](Self::refresh) first).
    #[must_use]
    pub fn matched(&self) -> &[usize] {
        &self.matched
    }

    /// Clears the search query (the clear button).
    pub fn clear_query(&mut self) {
        self.query.clear();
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

/// Draws the read-only table panel from a [`TableData`] snapshot.
///
/// `generation` is the core `data_generation`, so the matched rows are rebuilt
/// only when a new dataset loads or the query changes.
pub fn show(
    ui: &mut egui::Ui,
    table: &TableData,
    generation: u64,
    filter: &mut TableFilter,
    state: &mut TableState,
    view: TableView,
) {
    filter.set_column_count(table.columns.len());
    if table.rows.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(egui::RichText::new(EMPTY_LABEL).color(theme::color(GRUVBOX_DARK.text_muted)));
        });
        return;
    }

    filter.refresh_columns(table, generation);
    let advance = ui
        .fonts_mut(|fonts| fonts.glyph_width(&egui::TextStyle::Monospace.resolve(ui.style()), '0'));
    let pad = view.pad.max(1);
    let widths: Vec<f32> = filter
        .chars
        .iter()
        .map(|&chars| column_width(chars, pad, advance))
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
    // Column starts are scroll-relative: `0` aligns the first column after the
    // frozen gutter.
    let mut starts = Vec::with_capacity(widths.len());
    let mut content_width = 0.0;
    for width in &widths {
        starts.push(content_width);
        content_width += width;
    }
    let total_width = frozen_left + content_width + theme::CHROME_INSET_X;

    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    let spacing_y = ui.spacing().item_spacing.y;
    let row_step = row_height + spacing_y;

    let (search_bottom, search) = search_row(ui, filter);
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
        &starts,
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

        let header = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // The frozen gutter has no column label and is painted over later.
            let _ = ui
                .allocate_exact_size(egui::vec2(frozen_left, header_height), egui::Sense::hover());
            for (index, name) in table.columns.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(widths[index], header_height),
                    egui::Sense::click(),
                );
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, 0.0, theme::color(GRUVBOX_DARK.border_subtle));
                }
                let color = theme::color(if filter.is_visible(index) {
                    GRUVBOX_DARK.text_primary
                } else {
                    GRUVBOX_DARK.text_disabled
                });
                ui.painter().text(
                    egui::pos2(rect.left() + CELL_PAD_X, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    color,
                );
                if response.clicked() {
                    filter.toggle_column(index);
                }
            }
        });
        // The cells sit right below the search separator; the row rect's bottom
        // is the header's lower edge.
        let header_bottom = header.response.rect.bottom();
        ui.add_space(-spacing_y);
        let scroll_top = ui.cursor().top();

        filter.refresh(table, generation);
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
            let index = ((pos.y - scroll_top + previous_offset) / row_step).floor();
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
            .content_margin(egui::Margin::ZERO)
            .auto_shrink([false, false]);
        if let Some(position) = moved {
            // Scroll only when the row leaves the viewport, and then just far
            // enough to show it; a visible row leaves the offset untouched.
            let top = position as f32 * row_step;
            let content = matched.len() as f32 * row_step - ui.spacing().item_spacing.y;
            let max_offset = (content - viewport_height).max(0.0);
            if let Some(target) = scroll_target(
                top,
                row_height,
                viewport_height,
                previous_offset,
                max_offset,
            ) {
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
                    drawn_offset =
                        Some(scroll_top + (range.start + slot) as f32 * row_step - rect.top());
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
                let mut left = rect.left() + frozen_left;
                for (index, width) in widths.iter().enumerate() {
                    if filter.is_visible(index) {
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
        (header_bottom, scroll_top, viewport_height, half_gap)
    });
    let (header_bottom, scroll_top, viewport_height, half_gap) = output.inner;

    // Frozen gutter: an opaque strip over the scrolled header and rows, with
    // row numbers painted from the shared vertical offset (editor behaviour).
    let panel_left = ui.max_rect().left();
    let panel_right = ui.max_rect().right();
    let matched = filter.matched();
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let first = (scroll_offset / row_step).floor().max(0.0) as usize;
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
                let row_top = scroll_top + index as f32 * row_step - scroll_offset;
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
        let row_top = scroll_top + position as f32 * row_step - scroll_offset;
        if row_top + row_height >= scroll_top && row_top <= scroll_top + viewport_height {
            let ring = egui::Rect::from_min_max(
                // Keep the left edge off the panel separator, which is drawn
                // after this pass at `panel_left + 0.5`.
                egui::pos2(panel_left + 1.0, row_top - half_gap),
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
}

/// Zed-style search row: filled with the window surface, magnifier, borderless
/// input and a clear button that appears only when there is a query. Returns
/// the row's bottom edge and the input response (for focus handling).
fn search_row(ui: &mut egui::Ui, filter: &mut TableFilter) -> (f32, egui::Response) {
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
    let clear_width = 20.0;
    // Reserve one icon width of air between the caret and the clear button, and
    // keep the button close to the panel edge.
    let gap = 20.0;
    let input_width = (row.available_width() - gap - clear_width - 4.0).max(40.0);
    let search = row.add(
        egui::TextEdit::singleline(filter.query_mut())
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text("Search data...")
            .desired_width(input_width),
    );
    row.add_space(gap);
    let (clear_rect, response) =
        row.allocate_exact_size(egui::vec2(clear_width, 20.0), egui::Sense::click());
    let cleared = if filter.query().is_empty() {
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
            clear_rect.shrink(3.0),
            theme::color(GRUVBOX_DARK.text_muted),
        );
        response.clicked()
    };
    if cleared {
        filter.clear_query();
    }
    row.add_space(4.0);
    (row_rect.bottom(), search)
}

/// Cell width: the widest text plus `pad` character cells.
fn column_width(chars: usize, pad: usize, advance: f32) -> f32 {
    (chars + pad.max(1)) as f32 * advance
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
        assert!(filter.matches(&["a".to_string(), "b".to_string()]));
        assert!(filter.matches(&[]));
    }

    #[test]
    fn matches_is_case_insensitive_substring() {
        let mut filter = TableFilter::default();
        *filter.query_mut() = "AB".to_string();
        assert!(filter.matches(&["xabz".to_string()]));
        assert!(!filter.matches(&["xyz".to_string()]));
    }

    #[test]
    fn toggle_column_flips_visibility() {
        let mut filter = TableFilter::default();
        filter.set_column_count(2);
        assert!(filter.is_visible(0));
        filter.toggle_column(0);
        assert!(!filter.is_visible(0));
        assert!(filter.is_visible(1));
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
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            show(ui, &data, 0, &mut filter, &mut state, TableView::default());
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
    fn row_numbers_render_a_gutter() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let data = two_column_table();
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
                &mut filter,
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
    fn clear_query_empties_the_search() {
        let mut filter = TableFilter::default();
        *filter.query_mut() = "needle".to_string();
        filter.clear_query();
        assert_eq!(filter.query(), "");
    }

    #[test]
    fn refresh_recomputes_on_query_change() {
        let data = table(3);
        let mut filter = TableFilter::default();
        filter.refresh(&data, 0);
        assert_eq!(filter.matched(), [0usize, 1, 2]);

        *filter.query_mut() = "v1".to_string();
        filter.refresh(&data, 0);
        assert_eq!(filter.matched(), [1usize]);
    }

    #[test]
    fn refresh_recomputes_on_generation_change() {
        let mut filter = TableFilter::default();
        filter.refresh(&table(2), 1);
        assert_eq!(filter.matched(), [0usize, 1]);

        filter.refresh(&table(1), 2);
        assert_eq!(filter.matched(), [0usize]);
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

    fn frame(
        ctx: &egui::Context,
        data: &TableData,
        filter: &mut TableFilter,
        state: &mut TableState,
        events: Vec<egui::Event>,
    ) {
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
                filter,
                state,
                TableView {
                    keys: true,
                    ..TableView::default()
                },
            );
        });
        output.textures_delta.clear();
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
        *filter.query_mut() = "v1".to_string();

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
                &mut filter,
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
                &mut filter,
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
