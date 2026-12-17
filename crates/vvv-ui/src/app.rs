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

mod input;
mod overlay;
mod render;
mod status;

#[cfg(test)]
mod tests;

use eframe::egui;

use ferrochart_core::interaction::CursorIcon;

use vvv_chart::ChartRenderer;
use vvv_core::{CoreState, KeyboardFocus};

use crate::UiError;
use crate::paint::ChartBlit;
use crate::prompt::CommandPrompt;
use crate::table::{TableFilter, TableState};
use crate::theme;

use render::RenderState;

/// `:` command bar plus chart shell.
pub struct VvvApp {
    core: CoreState,
    prompt: CommandPrompt,
    status: String,
    renderer: ChartRenderer,
    /// GPU blit into egui's pass; `None` keeps the texture-upload fallback.
    gpu_blit: Option<ChartBlit>,
    texture: Option<egui::TextureHandle>,
    rendered: Option<RenderState>,
    quit_requested: bool,
    /// A drag started on the chart keeps receiving pointer events outside it.
    chart_capture: bool,
    /// The pointer is currently over the chart (avoids repeated leaves).
    chart_pointer_inside: bool,
    /// Last pointer cursor from the engine, re-applied while the pointer rests.
    chart_cursor: CursorIcon,
    /// Search and column-visibility state for the data-table panel.
    table_filter: TableFilter,
    /// Selected data-table row (the seam for chart linking).
    table_state: TableState,
    /// The table panel was shown last frame (drives keyboard focus on open).
    table_was_open: bool,
}

impl VvvApp {
    /// Creates the application with an empty domain state.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>, core: CoreState) -> Self {
        theme::apply(&cc.egui_ctx);
        let (renderer, gpu_blit) = if let Some(state) = cc.wgpu_render_state.as_ref() {
            (
                ChartRenderer::with_wgpu(
                    state.instance.clone(),
                    state.adapter.clone(),
                    state.device.clone(),
                    state.queue.clone(),
                ),
                Some(ChartBlit::new(&state.device, state.target_format)),
            )
        } else {
            (ChartRenderer::cpu(), None)
        };
        Self {
            core,
            prompt: CommandPrompt::new(),
            status: String::new(),
            renderer,
            gpu_blit,
            texture: None,
            rendered: None,
            quit_requested: false,
            chart_capture: false,
            chart_pointer_inside: false,
            chart_cursor: CursorIcon::Default,
            table_filter: TableFilter::default(),
            table_state: TableState::default(),
            table_was_open: false,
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
