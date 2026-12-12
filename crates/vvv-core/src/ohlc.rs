// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Columnar OHLCV bars projected onto the shared series model.

/// One OHLCV bar per timestamp; every vector has the same length.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OhlcBars {
    /// Bar timestamps as Unix seconds, matching [`Viewport`](crate::Viewport).
    pub time: Vec<f64>,
    /// Opening price.
    pub open: Vec<f64>,
    /// Highest price.
    pub high: Vec<f64>,
    /// Lowest price.
    pub low: Vec<f64>,
    /// Closing price.
    pub close: Vec<f64>,
    /// Traded volume per bar, when the source supplies it.
    pub volume: Option<Vec<f64>>,
}

impl OhlcBars {
    /// Number of bars.
    #[must_use]
    pub fn len(&self) -> usize {
        self.time.len()
    }

    /// Whether there are no bars.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.time.is_empty()
    }
}
