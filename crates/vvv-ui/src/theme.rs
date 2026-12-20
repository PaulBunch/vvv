// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! `egui` style for the Stage 1 dark shell.
//!
//! The palette lives in [`vvv_chart::theme`] so the chart and the shell share
//! one role map. Rounding and shadows are disabled here, once, instead of per
//! widget.

use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle, vec2};
use ferrochart_core::geom::Rgba;
use vvv_chart::theme::GRUVBOX_DARK;

/// Primary UI text: command input, Level-1 and Level-2.
pub const TEXT_UI: f32 = 13.0;
/// Secondary text: status bar, chart axis, numeric readouts.
pub const TEXT_META: f32 = 12.0;
/// Provenance tag.
pub const TEXT_TAG: f32 = 10.0;
/// Command-bar line height: between Helix `20/15` and Zed `33/14`.
pub const ROW_UI: f32 = 24.0;
/// Level-2 text line height, so wrapped descriptions stay readable.
pub const LINE_UI: f32 = 20.0;
/// Stable status/command bar height.
pub const CHROME_HEIGHT: f32 = 30.0;
/// Left inset inside a Level-1 candidate cell.
pub const CANDIDATE_INSET_X: f32 = 12.0;
/// Vertical inset above and below the Level-1 candidate rows.
pub const CANDIDATE_PADDING_Y: f32 = 4.0;
/// Chrome inset; equals the candidate inset so `:` lines up with Level-1.
pub const CHROME_INSET_X: f32 = CANDIDATE_INSET_X;
/// Maximum visible Level-1 rows.
pub const CANDIDATE_ROWS: usize = 10;

/// Group gap in the status bar.
pub const STATUS_GAP: f32 = 24.0;
/// Level-2 card padding.
pub const LEVEL2_PADDING: f32 = 12.0;
/// Single accent radius shared by every widget and the Level-1 plate.
pub const ACCENT_RADIUS: u8 = 2;
/// Level-2 maximum width: 54 em at the primary text size.
pub const LEVEL2_MAX_WIDTH: f32 = 54.0 * TEXT_UI;
/// Level-2 visible lines before the card scrolls.
pub const LEVEL2_MAX_LINES: usize = 7;
/// Level-2 maximum height before the card scrolls: seven lines plus padding.
pub const LEVEL2_MAX_HEIGHT: f32 = LEVEL2_MAX_LINES as f32 * LINE_UI + 2.0 * LEVEL2_PADDING;
/// Maximum visible lines in the temporary multiline result overlay.
pub const OVERLAY_MAX_LINES: usize = 24;
/// Result overlay maximum height before its content scrolls.
pub const OVERLAY_MAX_HEIGHT: f32 = OVERLAY_MAX_LINES as f32 * LINE_UI + 2.0 * LEVEL2_PADDING;

/// Converts a chart palette color to an `egui` color.
#[must_use]
pub const fn color(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied_const(c.r, c.g, c.b, c.a)
}

/// Primary monospace text.
#[must_use]
pub const fn ui_font() -> FontId {
    FontId::new(TEXT_UI, FontFamily::Monospace)
}

/// Secondary monospace text.
#[must_use]
pub const fn meta_font() -> FontId {
    FontId::new(TEXT_META, FontFamily::Monospace)
}

/// Provenance-tag text.
#[must_use]
pub const fn tag_font() -> FontId {
    FontId::new(TEXT_TAG, FontFamily::Monospace)
}

/// Applies the dark shell style, square geometry and monospace type scale.
pub fn apply(ctx: &egui::Context) {
    crate::fonts::install(ctx);
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let visuals = &mut style.visuals;
    let text_primary = color(GRUVBOX_DARK.text_primary);
    let text_secondary = color(GRUVBOX_DARK.text_secondary);
    let border = color(GRUVBOX_DARK.border_subtle);

    visuals.dark_mode = true;
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(color(GRUVBOX_DARK.text_muted));
    visuals.hyperlink_color = color(GRUVBOX_DARK.focus);
    visuals.window_fill = color(GRUVBOX_DARK.raised);
    visuals.window_stroke = Stroke::new(1.0, color(GRUVBOX_DARK.separator));
    visuals.window_corner_radius = egui::CornerRadius::ZERO;
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.menu_corner_radius = egui::CornerRadius::ZERO;
    visuals.panel_fill = color(GRUVBOX_DARK.chrome);
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.extreme_bg_color = color(GRUVBOX_DARK.window);
    visuals.text_edit_bg_color = Some(color(GRUVBOX_DARK.window));
    visuals.code_bg_color = color(GRUVBOX_DARK.window);
    visuals.faint_bg_color = color(GRUVBOX_DARK.chrome);
    visuals.warn_fg_color = color(GRUVBOX_DARK.warn);
    visuals.error_fg_color = color(GRUVBOX_DARK.danger);
    visuals.striped = false;
    visuals.button_frame = false;
    visuals.image_loading_spinners = false;
    visuals.selection.bg_fill = color(GRUVBOX_DARK.selection);
    visuals.selection.stroke = Stroke::new(1.0, color(GRUVBOX_DARK.focus));
    visuals.text_cursor.stroke = Stroke::new(2.0, color(GRUVBOX_DARK.focus));

    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(ACCENT_RADIUS);
        widget.expansion = 0.0;
    }

    visuals.widgets.noninteractive.bg_fill = color(GRUVBOX_DARK.chrome);
    visuals.widgets.noninteractive.weak_bg_fill = color(GRUVBOX_DARK.chrome);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, text_secondary);

    visuals.widgets.inactive.bg_fill = color(GRUVBOX_DARK.chrome);
    visuals.widgets.inactive.weak_bg_fill = color(GRUVBOX_DARK.chrome);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, text_secondary);

    visuals.widgets.hovered.bg_fill = color(GRUVBOX_DARK.raised);
    visuals.widgets.hovered.weak_bg_fill = color(GRUVBOX_DARK.raised);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, color(GRUVBOX_DARK.separator));
    // Zero width keeps the hover text color but hides the panel resize
    // handle's highlight; the resize cursor still appears on hover.
    visuals.widgets.hovered.fg_stroke = Stroke::new(0.0, text_primary);

    visuals.widgets.active.bg_fill = color(GRUVBOX_DARK.selection);
    visuals.widgets.active.weak_bg_fill = color(GRUVBOX_DARK.selection);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, color(GRUVBOX_DARK.focus));
    visuals.widgets.active.fg_stroke = Stroke::new(0.0, text_primary);

    visuals.widgets.open.bg_fill = color(GRUVBOX_DARK.raised);
    visuals.widgets.open.weak_bg_fill = color(GRUVBOX_DARK.raised);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, color(GRUVBOX_DARK.separator));
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, text_primary);

    style.spacing.item_spacing = vec2(8.0, 4.0);
    style.spacing.button_padding = vec2(8.0, 4.0);
    style.spacing.interact_size = vec2(0.0, 20.0);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.window_margin = egui::Margin::same(8);
    // No fade at scroll edges: shadows are reserved for floating surfaces.
    style.spacing.scroll.fade.strength = 0.0;

    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(TEXT_META, FontFamily::Monospace),
    );
    for text_style in [
        TextStyle::Body,
        TextStyle::Monospace,
        TextStyle::Button,
        TextStyle::Heading,
    ] {
        style
            .text_styles
            .insert(text_style, FontId::new(TEXT_UI, FontFamily::Monospace));
    }

    ctx.set_style_of(egui::Theme::Dark, style);
}
