// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Command execution entry points and shared state-touch helpers.

use crate::CoreState;

use super::catalog::{CommandSpec, find};
use super::options::{ensure_max_positional, ensure_options};
use super::syntax::{Command, CommandError, CommandOutput, Effects, parse, split_sequence};

impl CoreState {
    /// Executes one command line against this state.
    ///
    /// # Errors
    ///
    /// [`CommandError`] for parse errors, unknown commands, and invalid
    /// arguments.
    pub fn execute(&mut self, line: &str) -> Result<CommandOutput, CommandError> {
        let command = parse(line)?;
        let spec = find(&command.name)
            .ok_or_else(|| CommandError::execution(format!("unknown command: {}", command.name)))?;
        let output = self.execute_command(spec, &command)?;
        self.generation = self.generation.wrapping_add(1);
        Ok(output)
    }

    /// Executes `;`-separated commands in order.
    ///
    /// Errors are returned in place and do not stop the sequence; a command
    /// that requests quit ends it.
    pub fn execute_sequence(&mut self, line: &str) -> Vec<Result<CommandOutput, CommandError>> {
        let mut results = Vec::new();
        for part in split_sequence(line) {
            let result = self.execute(part);
            let quit = result.as_ref().is_ok_and(|output| output.effects.quit);
            results.push(result);
            if quit {
                break;
            }
        }
        results
    }

    /// Executes a multi-line script, skipping blank lines and `#` comments.
    ///
    /// Stops after a command that requests quit.
    ///
    /// # Errors
    ///
    /// The first [`CommandError`], prefixed with its line number.
    pub fn execute_script(&mut self, script: &str) -> Result<Vec<CommandOutput>, CommandError> {
        let mut outputs = Vec::new();
        for (index, line) in script.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let output = self
                .execute(trimmed)
                .map_err(|error| error.with_line(index + 1))?;
            let quit = output.effects.quit;
            outputs.push(output);
            if quit {
                break;
            }
        }
        Ok(outputs)
    }

    fn execute_command(
        &mut self,
        spec: &CommandSpec,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        match spec.name {
            "open" => self.command_open(command),
            "profile-save" => self.command_profile_save(command),
            "profile-list" => self.command_profile_list(command),
            "profile-delete" => self.command_profile_delete(command),
            "dataset-list" => self.command_dataset_list(command),
            "layout" => self.command_layout(command),
            "range" => self.command_range(command),
            "zoom" => self.command_zoom(command),
            "pan" => self.command_pan(command),
            "fit" => self.command_fit(command),
            "pin" => self.command_pin(command),
            "vline" => self.command_vline(command),
            "hline" => self.command_hline(command),
            "zone" => self.command_zone(command),
            "clear-annotations" => self.command_clear_annotations(command),
            "view-style" => self.command_view_style(command),
            "cursor" => self.command_cursor(command),
            "series-style" => self.command_series_style(command),
            "series-add" => self.command_series_add(command),
            "series-remove" => self.command_series_remove(command),
            "series-list" => self.command_series_list(command),
            "view-add" => self.command_view_add(command),
            "view-focus" => self.command_view_focus(command),
            "view-remove" => self.command_view_remove(command),
            "view-list" => self.command_view_list(command),
            "view-sync" => self.command_view_sync(command),
            "status" => self.command_status(command),
            "table" => self.command_table(command),
            "help" => self.command_help(command),
            "quit" => {
                ensure_options(command, &[])?;
                ensure_max_positional(command, 0)?;
                Ok(CommandOutput::with_effects(
                    "quit".to_string(),
                    Effects {
                        quit: true,
                        ..Effects::default()
                    },
                ))
            }
            other => Err(CommandError::execution(format!("unknown command: {other}"))),
        }
    }

    pub(super) fn is_ohlc(&self) -> bool {
        self.data().is_some_and(crate::Dataset::has_bars)
    }

    pub(super) fn touch_viewport(&mut self) {
        self.viewport_revision = self.viewport_revision.wrapping_add(1);
    }

    pub(super) fn touch_annotations(&mut self) {
        self.annotations_generation = self.annotations_generation.wrapping_add(1);
    }
}
