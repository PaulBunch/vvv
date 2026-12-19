// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared dark palette for the chart and the `egui` shell.
//!
//! The palette is a Rust const, not a runtime JSON/CSS file: colours are
//! type-checked, included at compile time, and one role map is shared by the
//! chart and the shell. A second theme is a second `Palette` const.
//!
//! The current values are the Zed "Gruvbox Dark" theme roles. The theme file
//! is MIT-licensed; only colour values are used here, not the JSON file.

use ferrochart_core::geom::{Css, Rgba};
use ferrochart_core::theme::Theme;
use vvv_core::presentation::{Color, SERIES_PALETTE};

/// Opaque vendor colour from a shared series token.
const fn series_color(color: Color) -> Rgba {
    Rgba::hex(color.to_rgb24())
}

/// Theme name shown by a future theme picker.
pub const NAME: &str = "Gruvbox Dark";

/// Empty space kept inside each chart/plot view around its content, in CSS px.
pub const VIEW_PADDING: f32 = 8.0;

/// Gruvbox Dark roles used by both the chart and the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Window and gutters (`editor.background`).
    pub window: Rgba,
    /// Chart plane (`editor.background`).
    pub canvas: Rgba,
    /// Status and command bar (`status_bar.background`).
    pub chrome: Rgba,
    /// Level-1 popup and panels (`panel.background`).
    pub raised: Rgba,
    /// Level-2 card: the light inverse surface (calmer cream).
    pub card: Rgba,
    /// Structural separator between adjacent surfaces (`border`).
    pub separator: Rgba,
    /// Internal hover and inactive border (`border.variant`).
    pub border_subtle: Rgba,
    /// Command input, status text, command names and axis labels (`text`).
    pub text_primary: Rgba,
    /// Descriptions and weaker body text.
    pub text_secondary: Rgba,
    /// Aliases, units and compact statistics (`text.muted`).
    pub text_muted: Rgba,
    /// Unavailable commands and disabled affordances (`text.disabled`).
    pub text_disabled: Rgba,
    /// Text on the light Level-2 card (`panel.background`).
    pub card_text: Rgba,
    /// Muted text on the light Level-2 card (`border`).
    pub card_muted: Rgba,
    /// Caret, focus ring and links (`text.accent`).
    pub focus: Rgba,
    /// Selected unavailable command plate (`element.selected`).
    pub selection: Rgba,
    /// Chart grid.
    pub grid: Rgba,
    /// Axis line colour (`line_visible` controls whether it is drawn).
    pub axis_line: Rgba,
    /// Crosshair lines.
    pub crosshair: Rgba,
    /// Crosshair label plate.
    pub crosshair_label_bg: Rgba,
    /// Crosshair label text.
    pub crosshair_label_text: Rgba,
    /// Annotation lines and plates.
    pub annotation: Rgba,
    /// Errors and destructive actions (`error`).
    pub danger: Rgba,
    /// Error text on the dark status bar; a lightened Gruvbox red.
    pub status_danger: Rgba,
    /// Error text on the light Level-2 card.
    pub card_danger: Rgba,
    /// Warnings (`warning`).
    pub warn: Rgba,
    /// Success (`success`).
    pub ok: Rgba,
    /// Up candle and volume (`diff.plus`).
    pub up: Rgba,
    /// Down candle and volume (`diff.minus`).
    pub down: Rgba,
    /// Series colors, assigned in order.
    pub series: [Rgba; 8],
}

/// Gruvbox Dark palette.
pub const GRUVBOX_DARK: Palette = Palette {
    window: Rgba::hex(0x282828),
    canvas: Rgba::hex(0x282828),
    chrome: Rgba::hex(0x4C4642),
    raised: Rgba::hex(0x3A3735),
    card: Rgba::hex(0xEBDBB2),
    separator: Rgba::hex(0x5B534D),
    border_subtle: Rgba::hex(0x494340),
    text_primary: Rgba::hex(0xFBF1C7),
    text_secondary: Rgba::hex(0xEBDBB2),
    text_muted: Rgba::hex(0xC5B597),
    text_disabled: Rgba::hex(0x998B78),
    card_text: Rgba::hex(0x3A3735),
    card_muted: Rgba::hex(0x5B534D),
    focus: Rgba::hex(0x83A598),
    selection: Rgba::hex(0x5B524C),
    // No grid token in the Zed theme; this is the suggested near-text value.
    grid: Rgba::hex(0x3F3F3D),
    axis_line: Rgba::hex(0x3F3F3D),
    crosshair: Rgba::hex(0xC5B597),
    crosshair_label_bg: Rgba::hex(0x3A3735),
    crosshair_label_text: Rgba::hex(0xFBF1C7),
    annotation: Rgba::hex(0xC5B597),
    danger: Rgba::hex(0xFB4934),
    status_danger: Rgba::hex(0xFF8A7A),
    // Darker than Gruvbox red so the calmer card keeps AA contrast.
    card_danger: Rgba::hex(0xA81F18),
    warn: Rgba::hex(0xF9BD2F),
    ok: Rgba::hex(0xB8BB26),
    up: Rgba::hex(0xB8BB26),
    down: Rgba::hex(0xFB4934),
    // Bright Gruvbox hues ordered by prominence: warm/bright first, the
    // muted blue kept but pushed back, cream last. The values live in
    // `vvv_core::presentation::SERIES_PALETTE` so series defaults and the
    // chart share one source.
    series: [
        series_color(SERIES_PALETTE[0]),
        series_color(SERIES_PALETTE[1]),
        series_color(SERIES_PALETTE[2]),
        series_color(SERIES_PALETTE[3]),
        series_color(SERIES_PALETTE[4]),
        series_color(SERIES_PALETTE[5]),
        series_color(SERIES_PALETTE[6]),
        series_color(SERIES_PALETTE[7]),
    ],
};

impl Palette {
    /// The chart-side `ferrochart` theme for this palette.
    #[must_use]
    pub const fn chart_theme(&self) -> Theme {
        Theme {
            background: self.canvas,
            // Axis labels are data-adjacent; keep them readable but muted.
            text: self.text_muted,
            grid: self.grid,
            // The axis line follows `line_visible`; use the structural token so
            // `chart axis-line=1` is visible on the chart plane.
            axis_line: self.axis_line,
            separator: self.separator,
            up: self.up,
            down: self.down,
            up_wick: self.up,
            down_wick: self.down,
            volume_up: self.up.with_alpha(110),
            volume_down: self.down.with_alpha(110),
            crosshair: self.crosshair,
            crosshair_label_bg: self.crosshair_label_bg,
            crosshair_label_text: self.crosshair_label_text,
            font_size: Css(12.0),
            axis_padding: Css(6.0),
            line: self.series[0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_theme_uses_a_visible_axis_line_colour() {
        let theme = GRUVBOX_DARK.chart_theme();
        assert_eq!(theme.axis_line, GRUVBOX_DARK.axis_line);
        assert_ne!(theme.axis_line, GRUVBOX_DARK.canvas);
        assert_eq!(theme.separator, GRUVBOX_DARK.separator);
    }
}
