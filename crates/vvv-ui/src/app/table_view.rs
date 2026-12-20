// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Rendering of dataset table views inside their layout cells.

use eframe::egui;

use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::{KeyboardFocus, ViewId};

use crate::theme;

use super::VvvApp;

impl VvvApp {
    /// Draws one table view inside its layout cell with its own UI caches.
    pub(super) fn table_view_cell(
        &mut self,
        ui: &mut egui::Ui,
        view: ViewId,
        view_rect: egui::Rect,
    ) {
        let blocked = self.prompt.is_active() || self.overlay_active();
        let pressed_inside = !blocked
            && self.separator_drag.is_none()
            && ui.ctx().input(|input| {
                input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| view_rect.contains(pos))
            });
        if pressed_inside {
            let _ = self.core.activate_view(view);
            self.core.set_keyboard_focus(KeyboardFocus::Table);
            for (&id, state) in self.table_states.iter_mut() {
                state.focused = id == view;
            }
        }
        let Some(core_state) = self.core.view_table_for(view) else {
            return;
        };
        let numbers = core_state.row_numbers;
        let pad = core_state.gap();
        let focused = !blocked
            && self.core.keyboard_focus() == KeyboardFocus::Table
            && self.core.focus_path().view == Some(view);
        let generation = self.core.table_revision();
        let clip = view_rect.intersect(ui.clip_rect());
        let mut cell = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("vvv-table-view", view.get()))
                .max_rect(view_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        cell.set_clip_rect(clip);
        cell.painter()
            .rect_filled(view_rect, 0.0, theme::color(GRUVBOX_DARK.raised));
        let Some((table, columns, query)) = self.core.table_parts_for(view) else {
            return;
        };
        let filter = self.table_filters.entry(view).or_default();
        let state = self.table_states.entry(view).or_default();
        if focused || pressed_inside {
            state.focused = true;
        }
        let keys = focused && state.focused;
        let action = crate::table::show(
            &mut cell,
            table,
            generation,
            query,
            filter,
            columns,
            state,
            crate::table::TableView { keys, numbers, pad },
        );
        if let Some(action) = action {
            match action {
                crate::table::TableAction::Hide(column) => {
                    if let Some(columns) = self.core.table_columns_mut_for(view) {
                        columns.hide(column);
                    }
                }
                crate::table::TableAction::Toggle(column) => {
                    if let Some(columns) = self.core.table_columns_mut_for(view) {
                        columns.toggle(column);
                    }
                }
                crate::table::TableAction::ShowAll => {
                    if let Some(columns) = self.core.table_columns_mut_for(view) {
                        columns.show_all();
                    }
                }
                crate::table::TableAction::ToggleNumbers => {
                    let _ = self.core.set_table_row_numbers_for(view, !numbers);
                }
            }
        }
    }
}
