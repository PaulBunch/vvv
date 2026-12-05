// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared dark palette for the chart and the `egui` shell.
//!
//! The chart theme and the shell colors come from one role map so a series
//! cannot drift from the command bar or the status bar.

use ferrochart_core::geom::{Css, Rgba};
use ferrochart_core::theme::Theme;

/// Stage 1 dark-theme roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Window and gutters.
    pub window: Rgba,
    /// Chart plane.
    pub canvas: Rgba,
    /// Status bar, command bar and Level-1 popup.
    pub chrome: Rgba,
    /// Level-2 card, hover and selected row.
    pub raised: Rgba,
    /// Separators and popup frames.
    pub border_subtle: Rgba,
    /// Level-2 frame and active borders.
    pub border_strong: Rgba,
    /// Command input, titles and values.
    pub text_primary: Rgba,
    /// Descriptions, axis labels and status message.
    pub text_secondary: Rgba,
    /// Aliases, units and secondary muted text.
    pub text_muted: Rgba,
    /// Unavailable commands and disabled affordances.
    pub text_disabled: Rgba,
    /// Caret, focus ring and selected-row bar.
    pub focus: Rgba,
    /// Selected row fill.
    pub selection: Rgba,
    /// Chart grid.
    pub grid: Rgba,
    /// Chart axes.
    pub axis_line: Rgba,
    /// Crosshair lines.
    pub crosshair: Rgba,
    /// Crosshair label plate.
    pub crosshair_label_bg: Rgba,
    /// Crosshair label text.
    pub crosshair_label_text: Rgba,
    /// Annotation lines and plates.
    pub annotation: Rgba,
    /// Errors and destructive actions.
    pub danger: Rgba,
    /// Warnings and unavailable commands.
    pub warn: Rgba,
    /// Success.
    pub ok: Rgba,
    /// Up candle and volume.
    pub up: Rgba,
    /// Down candle and volume.
    pub down: Rgba,
    /// Series colors, assigned in order.
    pub series: [Rgba; 8],
}

/// Stage 1 dark palette.
pub const DARK: Palette = Palette {
    window: Rgba::hex(0x111216),
    canvas: Rgba::hex(0x15161A),
    chrome: Rgba::hex(0x1B1C21),
    raised: Rgba::hex(0x23252B),
    border_subtle: Rgba::hex(0x2A2C33),
    border_strong: Rgba::hex(0x3A3D46),
    text_primary: Rgba::hex(0xD8DAE0),
    text_secondary: Rgba::hex(0xA0A4AE),
    text_muted: Rgba::hex(0x8A8E99),
    text_disabled: Rgba::hex(0x737782),
    focus: Rgba::hex(0x6FA8FF),
    selection: Rgba::hex(0x2A3549),
    grid: Rgba::hex(0x23252B),
    axis_line: Rgba::hex(0x34373F),
    crosshair: Rgba::hex(0x8A8F9C),
    crosshair_label_bg: Rgba::hex(0x2A2C33),
    crosshair_label_text: Rgba::hex(0xE6E8ED),
    annotation: Rgba::hex(0x9AA3B2),
    danger: Rgba::hex(0xE06C75),
    warn: Rgba::hex(0xD9A441),
    ok: Rgba::hex(0x6FBF8F),
    up: Rgba::hex(0x3FB58A),
    down: Rgba::hex(0xE06C75),
    series: [
        Rgba::hex(0x5B9DFF),
        Rgba::hex(0xE3A857),
        Rgba::hex(0x49BFA3),
        Rgba::hex(0xB48CF2),
        Rgba::hex(0xE27A93),
        Rgba::hex(0x56C1DC),
        Rgba::hex(0xB4C46B),
        Rgba::hex(0xC9A27E),
    ],
};

impl Palette {
    /// The chart-side `ferrochart` theme for this palette.
    #[must_use]
    pub const fn chart_theme(&self) -> Theme {
        Theme {
            background: self.canvas,
            text: self.text_secondary,
            grid: self.grid,
            // Stage 1 draws only the grid; the axis lines are hidden.
            axis_line: self.canvas,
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
