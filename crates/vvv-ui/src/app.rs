// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! `eframe` application window: central chart plus a modal `:` command bar.
//!
//! The chart is rendered by [`vvv_chart::ChartRenderer`] into an `egui`
//! texture. The command bar lives in a fixed-height bottom panel; candidate and
//! detail popups are temporary [`egui::Area`] overlays so the chart viewport
//! never changes size when they appear.
//!
//! `render` owns the chart panel, `overlay` the command-bar popups, `status`
//! the bottom panel and data table, and `input` the translation of `egui`
//! events into engine input.

mod command_line;
mod id_badges;
mod input;
mod overlay;
mod render;
mod status;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use eframe::egui;

use ferrochart_core::interaction::CursorIcon;

use vvv_chart::{ChartGpu, ChartRenderer};
use vvv_core::{CoreState, KeyboardFocus, Orientation, ViewId};

use crate::UiError;
use crate::paint::ChartBlit;
use crate::prompt::CommandPrompt;
use crate::table::{TableFilter, TableState};
use crate::theme;

use render::RenderState;

/// One view's engine, texture and pointer state.
pub(super) struct ViewSurface {
    pub(super) renderer: ChartRenderer,
    pub(super) texture: Option<egui::TextureHandle>,
    pub(super) rendered: Option<RenderState>,
    pub(super) pointer_inside: bool,
    pub(super) cursor: CursorIcon,
}

impl ViewSurface {
    pub(super) fn new(renderer: ChartRenderer) -> Self {
        Self {
            renderer,
            texture: None,
            rendered: None,
            pointer_inside: false,
            cursor: CursorIcon::Default,
        }
    }
}

/// Active drag of a 1px separator between two views.
#[derive(Debug, Clone, Copy)]
pub(super) struct SeparatorDrag {
    pub(super) first_view: ViewId,
    pub(super) second_view: ViewId,
    pub(super) orientation: Orientation,
    pub(super) area: egui::Rect,
}

/// `:` command bar plus chart shell.
pub struct VvvApp {
    core: CoreState,
    prompt: CommandPrompt,
    status: String,
    /// Shared `wgpu` resources for per-view renderers.
    gpu: Option<ChartGpu>,
    /// GPU blit into egui's pass; `None` keeps the texture-upload fallback.
    gpu_blit: Option<ChartBlit>,
    surfaces: BTreeMap<ViewId, ViewSurface>,
    /// Empty-chart surface used while no view exists.
    empty: Option<ViewSurface>,
    quit_requested: bool,
    /// View that owns the active pointer drag (keeps receiving events outside its rect).
    capture: Option<ViewId>,
    /// Active separator resize drag, kept apart from the view pointer capture.
    pub(super) separator_drag: Option<SeparatorDrag>,
    /// Search and column-visibility state for the data-table panel.
    table_filter: TableFilter,
    /// Selected data-table row (the seam for chart linking).
    table_state: TableState,
    /// The table panel was shown last frame (drives keyboard focus on open).
    table_was_open: bool,
    /// Temporary multiline result shown above the status bar.
    result_overlay: Option<String>,
    /// Vertical scroll offset of the multiline result overlay.
    result_scroll: f32,
    /// Maximum vertical scroll of the current result overlay.
    result_max_scroll: f32,
    /// Canonical command line waiting for the GUI confirmation dialog.
    pending_confirm: Option<String>,
}

impl VvvApp {
    /// Creates the application with an empty domain state.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>, core: CoreState) -> Self {
        theme::apply(&cc.egui_ctx);
        let (gpu, gpu_blit) = if let Some(state) = cc.wgpu_render_state.as_ref() {
            (
                Some(ChartGpu::new(
                    state.instance.clone(),
                    state.adapter.clone(),
                    state.device.clone(),
                    state.queue.clone(),
                )),
                Some(ChartBlit::new(&state.device, state.target_format)),
            )
        } else {
            (None, None)
        };
        Self {
            core,
            prompt: CommandPrompt::new(),
            status: String::new(),
            gpu,
            gpu_blit,
            surfaces: BTreeMap::new(),
            empty: None,
            quit_requested: false,
            capture: None,
            separator_drag: None,
            table_filter: TableFilter::default(),
            table_state: TableState::default(),
            table_was_open: false,
            result_overlay: None,
            result_scroll: 0.0,
            result_max_scroll: 0.0,
            pending_confirm: None,
        }
    }

    /// Creates or drops view surfaces to match the existing views.
    fn sync_surfaces(&mut self) {
        let ids: Vec<ViewId> = self.core.view_ids().collect();
        let mut removed = Vec::new();
        self.surfaces.retain(|id, _| {
            let keep = ids.contains(id);
            if !keep {
                removed.push(*id);
            }
            keep
        });
        if let Some(blit) = self.gpu_blit.as_mut() {
            for id in removed {
                blit.forget(Some(id));
            }
        }
        if self.capture.is_some_and(|id| !ids.contains(&id)) {
            self.capture = None;
        }
        if self
            .separator_drag
            .is_some_and(|drag| !ids.contains(&drag.first_view) || !ids.contains(&drag.second_view))
        {
            self.separator_drag = None;
        }
        for id in ids {
            if !self.surfaces.contains_key(&id) {
                let renderer = self
                    .gpu
                    .as_ref()
                    .map_or_else(ChartRenderer::cpu, ChartGpu::renderer);
                self.surfaces.insert(id, ViewSurface::new(renderer));
            }
        }
        if self.surfaces.is_empty() {
            if self.empty.is_none() {
                let renderer = self
                    .gpu
                    .as_ref()
                    .map_or_else(ChartRenderer::cpu, ChartGpu::renderer);
                self.empty = Some(ViewSurface::new(renderer));
            }
        } else {
            self.empty = None;
            if let Some(blit) = self.gpu_blit.as_mut() {
                blit.forget(None);
            }
        }
    }

    /// Opening the panel focuses its rows; closing it drops that focus.
    /// Structural focus stays untouched.
    fn sync_table_focus(&mut self) {
        let open = self.core.show_table();
        if !open {
            self.table_state.focused = false;
            if self.core.keyboard_focus() == KeyboardFocus::Table {
                self.core.set_keyboard_focus(KeyboardFocus::Chart);
            }
        } else {
            if !self.table_was_open {
                self.table_state.focused = true;
                self.core.set_keyboard_focus(KeyboardFocus::Table);
            }
            // A dataset-only `open` moves keyboard focus to the table even when
            // the panel was already visible.
            if self.core.keyboard_focus() == KeyboardFocus::Table {
                self.table_state.focused = true;
            }
        }
        self.table_was_open = open;
    }
}

impl eframe::App for VvvApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_overlay_input(&ctx);
        self.handle_chart_input(&ctx);
        self.sync_table_focus();
        self.bottom_panel(ui, &ctx);
        if self.core.show_table() {
            self.table_panel(ui);
        }
        self.chart_panel(ui);
        if self.prompt.is_active() {
            let _ = self.command_overlay(&ctx);
        }
        let _ = self.result_overlay(&ctx);
        self.confirm_dialog(&ctx);
        if self.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Launches the GUI window.
///
/// # Errors
///
/// A [`UiError`] when the native window or graphics context cannot be created.
pub fn launch_gui(core: CoreState) -> Result<(), UiError> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("vvv")
            .with_inner_size([960.0, 600.0]),
        // The blit pipeline is built for egui's pass without MSAA or depth.
        multisampling: 0,
        depth_buffer: 0,
        ..Default::default()
    };

    eframe::run_native(
        "vvv",
        options,
        Box::new(move |cc| Ok(Box::new(VvvApp::new(cc, core)) as Box<dyn eframe::App>)),
    )
    .map_err(|error| UiError::new(error.to_string()))
}
