// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Column metrics, keyboard navigation and scroll/snap math for the table.

use eframe::egui;

use super::style::CELL_PAD_X;
use super::types::TableState;

/// Longest prefix of `text` that fits `max_width` once an ellipsis is appended.
pub(super) fn truncate_to_width(
    ui: &egui::Ui,
    text: &str,
    font: &egui::FontId,
    max_width: f32,
) -> String {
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
pub(super) fn column_width(chars: usize, pad: usize, advance: f32) -> f32 {
    (chars + pad.max(1)) as f32 * advance
}

/// Last visible column: text plus its left cell padding, without the
/// inter-column gap; the table's right padding owns that space instead.
pub(super) fn last_column_width(chars: usize, advance: f32) -> f32 {
    chars as f32 * advance + CELL_PAD_X
}

/// Horizontal navigation: `Home`/`End` jump to the edges, `Left`/`Right` snap to
/// the previous/next column start. Consumes those keys while the table owns the
/// keyboard, so the chart does not pan; disabled while a text field has focus.
pub(super) fn navigate_columns(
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
pub(super) fn scroll_target(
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
pub(super) fn column_snap(current: f32, starts: &[f32], max: f32, forward: bool) -> f32 {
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
pub(super) fn navigate(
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
