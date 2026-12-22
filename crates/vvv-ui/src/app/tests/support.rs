// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared fixtures for the app test modules.

use std::collections::BTreeMap;

use eframe::egui;

use vvv_chart::ChartRenderer;
use vvv_core::{CoreState, ViewId};

use crate::app::VvvApp;
use crate::app::input::apply_line;
use crate::prompt::CommandPrompt;

pub(super) fn quote(value: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in value.chars() {
        if ch == '"' || ch == '\\' {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
}

pub(super) fn render_core(
    core: &CoreState,
    renderer: &mut ChartRenderer,
) -> Result<Vec<u8>, String> {
    let data = core.data().ok_or("no dataset")?;
    let prepared = if data.has_bars() {
        renderer.prepare_chart(
            data,
            core.data_generation(),
            core.presentation_revision(),
            core.chart_style(),
            320,
            200,
            1.0,
        )
    } else {
        renderer.prepare_plot(
            data,
            core.data_generation(),
            core.presentation_revision(),
            core.chart_style(),
            320,
            200,
        )
    };
    prepared.map_err(|error| error.to_string())?;
    renderer
        .apply_core_view_state(core.view_state(), core.viewport_revision())
        .map_err(|error| error.to_string())?;
    renderer
        .apply_annotations(
            core.annotations(),
            core.annotations_generation(),
            core.data_generation(),
        )
        .map_err(|error| error.to_string())?;
    renderer
        .render_frame(0.0)
        .map_err(|error| error.to_string())?;
    renderer.rgba().map_err(|error| error.to_string())
}

pub(super) fn open_series_fixture(core: &mut CoreState, status: &mut String) {
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    apply_line(core, status, &format!("open {} x=x y=y", quote(&path)));
}

pub(super) fn chart_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0))
}

pub(super) fn chart_screen_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))
}

pub(super) fn run_chart_frame(app: &mut VvvApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(chart_screen_rect()),
        time: Some(0.0),
        events,
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| app.chart_panel(ui));
    output.textures_delta.clear();
}

pub(super) fn view_pixels(app: &VvvApp, view: ViewId) -> Result<Vec<u8>, String> {
    app.surfaces
        .get(&view)
        .ok_or_else(|| format!("no surface for view {}", view.get()))?
        .renderer
        .rgba()
        .map_err(|error| error.to_string())
}

pub(super) fn test_app() -> VvvApp {
    VvvApp {
        core: CoreState::new(),
        prompt: CommandPrompt::new(),
        status: String::new(),
        gpu: None,
        gpu_blit: None,
        surfaces: BTreeMap::new(),
        empty: None,
        quit_requested: false,
        capture: None,
        separator_drag: None,
        table_filters: BTreeMap::new(),
        table_states: BTreeMap::new(),
        result_overlay: None,
        result_scroll: 0.0,
        result_max_scroll: 0.0,
        pending_confirm: None,
    }
}
