// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Progressive `egui` (`eframe`) UI shell for `vvv`.

pub mod prompt;

pub use prompt::{CommandPrompt, filter_candidates, key_hints};

use std::fmt;
use vvv_chart::ChartViewport;
use vvv_core::CoreState;

/// Error returned by the UI shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiError {
    message: String,
}

impl UiError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UiError {}

/// Launches the GUI window.
///
/// Currently a placeholder until `eframe` and `vendor/ferrochart` are wired in Stage 1.
pub fn launch_gui(core: &CoreState) -> Result<(), UiError> {
    let _ = vvv_chart::summary(core, ChartViewport::default());
    Err(UiError::new(
        "GUI shell is not yet initialized; run with --headless or --help",
    ))
}
