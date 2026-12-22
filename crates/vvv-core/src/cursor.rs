// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Per-view cursor and crosshair settings.

use serde::{Deserialize, Serialize};

/// Cursor mode over a graphical view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorMode {
    /// Crosshair and crosshair mouse icon are off.
    #[default]
    Off,
    /// Crosshair follows the pointer without snapping to data.
    Follow,
    /// Crosshair snaps to the nearest drawn element or layer.
    Magnet,
}

impl CursorMode {
    /// Stable token used by commands and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Follow => "follow",
            Self::Magnet => "magnet",
        }
    }

    /// Parses the stable token produced by [`CursorMode::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "follow" => Some(Self::Follow),
            "magnet" => Some(Self::Magnet),
            _ => None,
        }
    }
}

impl std::fmt::Display for CursorMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Drawn crosshair line shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorLines {
    /// Both horizontal and vertical lines.
    #[default]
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
            Self::Cross => "cross",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }

    /// Parses the stable token produced by [`CursorLines::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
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

/// Per-view cursor and crosshair settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorSettings {
    /// Cursor mode (default `off`).
    pub mode: CursorMode,
    /// Drawn crosshair line shape (default `cross`).
    pub lines: CursorLines,
    /// Show axis coordinate labels (default `true`).
    pub labels: bool,
    /// Highlight the hovered drawn element (default `true`, Plot only).
    pub highlight: bool,
}

impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            mode: CursorMode::Off,
            lines: CursorLines::Cross,
            labels: true,
            highlight: true,
        }
    }
}
