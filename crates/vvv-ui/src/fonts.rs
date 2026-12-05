// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! One monospace family for the whole UI.
//!
//! The same Lilex bytes drive the chart text engine (`vvv_chart::MONO_FONT`),
//! so the shell and the plot share one family.

use std::sync::Arc;

use eframe::egui;
use vvv_chart::MONO_FONT;

/// Registers Lilex as the primary monospace family.
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "vvv-mono".to_owned(),
        Arc::new(egui::FontData::from_static(MONO_FONT)),
    );
    if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        list.insert(0, "vvv-mono".to_owned());
    }
    ctx.set_fonts(fonts);
}
