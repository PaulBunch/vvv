// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Domain core for `vvv`: axis model, series, logical annotations, and unified command dispatch.

use std::fmt;

/// Error type for domain core operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError {
    message: String,
}

impl CoreError {
    /// Creates a new core error with the given message.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CoreError {}

/// Headless domain core state.
#[derive(Debug, Default)]
pub struct CoreState {
    series_count: usize,
}

impl CoreState {
    /// Creates an empty domain core state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of loaded series.
    #[must_use]
    pub fn series_count(&self) -> usize {
        self.series_count
    }

    /// Executes a single core command string in headless mode.
    ///
    /// Returns a human-readable status line on success.
    pub fn execute(&self, command: &str) -> Result<String, CoreError> {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return Err(CoreError::new("empty command"));
        }

        match trimmed {
            "status" => Ok(format!(
                "vvv-core {} (series: {})",
                env!("CARGO_PKG_VERSION"),
                self.series_count
            )),
            _ => Err(CoreError::new(format!("unknown command: {trimmed}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_command_succeeds() {
        let state = CoreState::new();
        let out = state.execute("status").expect("status should succeed");
        assert!(out.contains("series: 0"));
    }

    #[test]
    fn empty_command_returns_error() {
        let state = CoreState::new();
        assert!(state.execute("   ").is_err());
    }
}
