// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Logical annotations anchored to domain coordinates.

use std::fmt;

use crate::focus::PaneId;

/// A typed anchor on the horizontal axis.
#[derive(Debug, Clone, PartialEq)]
pub enum Anchor {
    /// Continuous numeric X coordinate.
    Continuous(f64),
    /// Unix timestamp in seconds, UTC.
    Timestamp(i64),
    /// Category key; never a slot index.
    Category(String),
}

impl Anchor {
    /// Stable textual form: `x:<number>`, `t:<seconds>`, or `c:<key>`.
    #[must_use]
    pub fn to_token(&self) -> String {
        match self {
            Self::Continuous(x) => format!("x:{x}"),
            Self::Timestamp(timestamp) => format!("t:{timestamp}"),
            Self::Category(key) => format!("c:{key}"),
        }
    }

    /// Parses the stable token produced by [`Anchor::to_token`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        let (prefix, rest) = token.split_once(':')?;
        match prefix {
            "x" => rest.parse().ok().map(Self::Continuous),
            "t" => rest.parse().ok().map(Self::Timestamp),
            "c" => Some(Self::Category(rest.to_string())),
            _ => None,
        }
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_token())
    }
}

/// A user annotation anchored to logical domain coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    /// Vertical marker line at a typed domain anchor.
    VerticalLine {
        /// Logical X anchor (never a raw row index).
        x: Anchor,
        /// Optional label.
        label: Option<String>,
    },
    /// Horizontal marker line at domain coordinate `y` on a value axis.
    HorizontalLine {
        /// Domain Y coordinate.
        y: f64,
        /// Value axis the line is measured against.
        axis: crate::YAxis,
        /// Optional label.
        label: Option<String>,
        /// Chart pane the line belongs to; `None` on pane-less views or as
        /// the primary-pane default for older/plain annotations.
        pane: Option<PaneId>,
    },
    /// Highlighted interval `[x1, x2]` on the X axis.
    Zone {
        /// Interval start anchor.
        x1: Anchor,
        /// Interval end anchor.
        x2: Anchor,
        /// Optional label.
        label: Option<String>,
    },
}
