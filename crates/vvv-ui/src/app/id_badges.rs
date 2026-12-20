// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View and pane ID badges shown while the command line is active.
//!
//! Badges are painter-only: they never allocate pointer interaction.

use std::collections::BTreeMap;

use eframe::egui;

use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::{CoreState, LayoutRect, ViewId};

use crate::theme;

use super::ViewSurface;

/// One badge target: a view or a pane rect and its address label.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct IdBadge {
    pub(super) rect: egui::Rect,
    pub(super) text: String,
}

fn pane_target(view_rect: egui::Rect, layout: LayoutRect, first: bool) -> egui::Rect {
    let top = view_rect.top() + if first { 0.0 } else { layout.y };
    let bottom = view_rect.top() + layout.bottom();
    egui::Rect::from_min_max(
        egui::pos2(view_rect.left(), top),
        egui::pos2(view_rect.right(), bottom.max(top)),
    )
}

/// Badge list for all visible views and panes; empty while `visible` is false.
pub(super) fn id_badges(
    core: &CoreState,
    rects: &[(ViewId, egui::Rect)],
    surfaces: &BTreeMap<ViewId, ViewSurface>,
    visible: bool,
) -> Vec<IdBadge> {
    if !visible {
        return Vec::new();
    }
    let mut badges = Vec::new();
    for &(view, view_rect) in rects {
        let prefix = match core.view_branch_for(view) {
            Some(branch) => format!("b:{branch} v:{}", view.get()),
            None => format!("v:{}", view.get()),
        };
        let panes = core.view_panes(view);
        let layouts = surfaces
            .get(&view)
            .map(|surface| surface.renderer.pane_layouts_css())
            .unwrap_or_default();
        if panes.len() > 1 && !layouts.is_empty() {
            for (index, (pane, layout)) in layouts.into_iter().enumerate() {
                badges.push(IdBadge {
                    rect: pane_target(view_rect, layout, index == 0),
                    text: format!("{prefix} p:{}", pane.get()),
                });
            }
        } else {
            badges.push(IdBadge {
                rect: view_rect,
                text: prefix,
            });
        }
    }
    badges
}

/// Paints each badge as a small plate flush with its target rect's top-right.
pub(super) fn paint_id_badges(ui: &egui::Ui, badges: &[IdBadge]) {
    let text_color = theme::color(GRUVBOX_DARK.card_text);
    let fill = theme::color(GRUVBOX_DARK.card);
    let border = egui::Stroke::new(1.0, theme::color(GRUVBOX_DARK.separator));
    let pad = egui::vec2(6.0, 3.0);
    for badge in badges {
        let painter = ui.painter().with_clip_rect(badge.rect);
        let galley = painter.layout_no_wrap(badge.text.clone(), theme::meta_font(), text_color);
        let size = galley.size() + pad * 2.0;
        let plate = egui::Rect::from_min_size(
            egui::pos2(badge.rect.right() - size.x, badge.rect.top()),
            size,
        );
        painter.rect_filled(plate, egui::CornerRadius::ZERO, fill);
        // Top and right edges coincide with the view boundary, so only the
        // left and bottom edges carry the frame.
        painter.vline(plate.left() + 0.5, plate.y_range(), border);
        painter.hline(plate.x_range(), plate.bottom() - 0.5, border);
        painter.galley(plate.min + pad, galley, text_color);
    }
}
