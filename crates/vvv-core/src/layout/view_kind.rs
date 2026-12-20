// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};

/// Type of a view.
///
/// `Empty` is the universal kind of a view without series or dataset;
/// `Plot` and `Chart` are series-derived and resolve from the first added
/// series; `Table` is dataset-backed and owns a raw table snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    /// Universal empty view with no series or dataset yet.
    #[default]
    Empty,
    /// Generic Plot view.
    Plot,
    /// OHLC Chart view.
    Chart,
    /// Dataset-backed table view.
    Table,
}

impl ViewKind {
    /// Stable token used by commands, lists and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Plot => "plot",
            Self::Chart => "chart",
            Self::Table => "table",
        }
    }

    /// Parses the stable token produced by [`ViewKind::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "empty" => Some(Self::Empty),
            "plot" => Some(Self::Plot),
            "chart" => Some(Self::Chart),
            "table" => Some(Self::Table),
            _ => None,
        }
    }
}

impl std::fmt::Display for ViewKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
