// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Per-view cursor and crosshair settings.

use serde::{Deserialize, Serialize};

/// Drawn crosshair line shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorLines {
    /// Crosshair is off.
    #[default]
    Off,
    /// Both horizontal and vertical lines.
    Cross,
    /// Horizontal line only.
    Horizontal,
    /// Vertical line only.
    Vertical,
}

impl CursorLines {
    /// Stable token used by commands and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Cross => "cross",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }

    /// Parses the stable token produced by [`CursorLines::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "cross" => Some(Self::Cross),
            "horizontal" => Some(Self::Horizontal),
            "vertical" => Some(Self::Vertical),
            _ => None,
        }
    }
}

impl std::fmt::Display for CursorLines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Mouse cursor icon over a graphical view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorIconMode {
    /// Crosshair icon.
    #[default]
    Cross,
    /// Default arrow icon.
    Arrow,
}

impl CursorIconMode {
    /// Stable token used by commands and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cross => "cross",
            Self::Arrow => "arrow",
        }
    }

    /// Parses the stable token produced by [`CursorIconMode::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "cross" => Some(Self::Cross),
            "arrow" => Some(Self::Arrow),
            _ => None,
        }
    }
}

impl std::fmt::Display for CursorIconMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Per-view cursor and crosshair settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorSettings {
    /// Drawn crosshair line shape (default `off`).
    pub lines: CursorLines,
    /// Show axis coordinate labels (default `false`).
    pub labels: bool,
    /// Highlight the hovered drawn element (default `true`, Plot only).
    pub highlight: bool,
    /// Mouse cursor icon over the view (default `cross`).
    pub icon: CursorIconMode,
    /// Snap the crosshair to the nearest drawn element (default `false`).
    pub magnet: bool,
    /// Magnet snap radius in CSS px (default `12.0`).
    pub magnet_radius: f32,
}

impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            lines: CursorLines::Off,
            labels: false,
            highlight: true,
            icon: CursorIconMode::Cross,
            magnet: false,
            magnet_radius: 12.0,
        }
    }
}
