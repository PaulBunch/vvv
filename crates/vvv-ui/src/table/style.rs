// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Table layout tokens and the small painters shared by the panel and its menu.

use eframe::egui;
use vvv_chart::theme::GRUVBOX_DARK;

use crate::theme;

/// Horizontal padding of a table cell, in points.
pub(super) const CELL_PAD_X: f32 = 4.0;
/// Gap between the row-number gutter and the first data column.
pub(super) const GUTTER_GAP: f32 = 8.0;
/// Opaque strip at the header row's right edge that holds the eye button.
pub(super) const EYE_STRIP_WIDTH: f32 = 28.0;
/// Hover plate around the eye (Zed's 22 px wide icon button).
pub(super) const EYE_HOVER_SIZE: f32 = 22.0;
/// Hover plate around the search clear icon (Zed's square Small button).
pub(super) const CLEAR_HOVER_SIZE: f32 = 18.0;
/// Vertical breathing room inside the scrolling row body.
pub(super) const TABLE_PAD_Y: f32 = 6.0;
/// Header labels dissolve into the panel colour over this width before the eye.
pub(super) const HEADER_FADE_WIDTH: f32 = 30.0;
/// Inset of the column menu from the panel's right edge.
pub(super) const MENU_WINDOW_INSET: f32 = 8.0;

/// Column-menu content width; the menu adds a `1 px` border on each side.
pub(super) const MENU_CONTENT_WIDTH: f32 = 200.0;
/// Column-menu border width, mirrored on the frame.
pub(super) const MENU_BORDER: f32 = 1.0;
/// Total menu width (`200` content plus two `1 px` borders).
pub(super) const MENU_WIDTH: f32 = MENU_CONTENT_WIDTH + 2.0 * MENU_BORDER;
/// Menu list cap before it scrolls; larger tables keep every column reachable.
pub(super) const MENU_MAX_LIST_HEIGHT: f32 = 320.0;
/// One column row.
pub(super) const MENU_ROW_HEIGHT: f32 = 24.0;
/// Row text inset: Zed's outer `Base04` plus inner `Base06`.
pub(super) const MENU_ROW_INSET_X: f32 = 10.0;
/// Hover-plate inset from the menu's side edges (Zed `Base04`).
pub(super) const MENU_ROW_GUTTER_X: f32 = 4.0;
/// Vertical breathing room inside the scrolling list.
pub(super) const MENU_LIST_PAD_Y: f32 = 6.0;
/// End-slot check box.
pub(super) const MENU_CHECK_SIZE: f32 = 14.0;
/// Air between the truncated name and the check.
pub(super) const MENU_CHECK_GAP: f32 = 6.0;
/// Check inset from the menu's right edge: outer `4 px` + end-slot `8 px`.
pub(super) const MENU_CHECK_INSET_X: f32 = MENU_ROW_GUTTER_X + 8.0;
/// Footer padding around the full-width button (Zed `p_1p5`).
pub(super) const MENU_FOOTER_PAD: i8 = 6;
/// Footer button height (Zed `ButtonSize::Default`).
pub(super) const MENU_BUTTON_HEIGHT: f32 = 22.0;
/// Air above and below a section header, and therefore above the hover row.
pub(super) const MENU_SECTION_GAP: f32 = 8.0;
/// Floating-surface radius; Zed's `rounded_lg` for an elevated menu.
pub(super) const MENU_RADIUS: u8 = 8;

/// Idle uses the primary text colour, hidden columns use the Zed Gruvbox
/// changed-state colour, and an open menu wins with the focus colour.
pub(super) fn eye_color(popup_open: bool, has_hidden: bool) -> egui::Color32 {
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
pub(super) fn paint_fade(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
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
