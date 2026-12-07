// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Progressive `egui` (`eframe`) UI shell for `vvv`.

pub mod app;
mod fonts;
pub mod icons;
mod paint;
pub mod prompt;
pub mod table;
pub mod theme;

pub use app::{VvvApp, launch_gui};
pub use prompt::{CommandPrompt, availability, filter_candidates};

use std::fmt;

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
