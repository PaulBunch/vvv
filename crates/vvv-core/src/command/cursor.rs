// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Per-view cursor mode command.

use crate::{CoreState, CursorLines, CursorMode, ViewKind};

use super::options::{ensure_options, parse_option_bool};
use super::syntax::{Command, CommandError, CommandOutput};

const CURSOR_HINT: &str =
    "options are key=value, e.g. `cursor mode=follow` or `cursor mode=magnet lines=vertical`";

impl CoreState {
    /// Sets cursor mode, crosshair lines, labels and Plot highlight on a view.
    ///
    /// Every option, target and precondition is validated before any state
    /// changes, so a bad command leaves the view untouched.
    pub(super) fn command_cursor(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        const ALLOWED: &[&str] = &["mode", "labels", "lines", "highlight", "view"];
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "cursor: unexpected argument(s) `{}`; {CURSOR_HINT}",
                command.positional.join(" ")
            )));
        }
        ensure_options(command, ALLOWED)?;

        let mode_raw = command.options.get("mode").ok_or_else(|| {
            CommandError::execution(format!(
                "cursor: missing mode=off|follow|magnet; {CURSOR_HINT}"
            ))
        })?;
        let mode = CursorMode::from_token(mode_raw).ok_or_else(|| {
            CommandError::execution(format!(
                "cursor: unknown mode `{mode_raw}`; expected off, follow or magnet"
            ))
        })?;
        let labels = command
            .options
            .get("labels")
            .map(|value| parse_option_bool("cursor", "labels", value))
            .transpose()?;
        let lines = command
            .options
            .get("lines")
            .map(|value| {
                CursorLines::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!(
                        "cursor: unknown lines `{value}`; expected cross, horizontal or vertical"
                    ))
                })
            })
            .transpose()?;
        let highlight = command
            .options
            .get("highlight")
            .map(|value| parse_option_bool("cursor", "highlight", value))
            .transpose()?;

        let view = self.target_view(command)?;
        let kind = self
            .view_kind_for(view)
            .ok_or_else(|| CommandError::execution(format!("cursor: unknown view `{view}`")))?;
        match kind {
            ViewKind::Table => {
                return Err(CommandError::execution(format!(
                    "cursor: view {view} is a table view; cursor applies only to plot and chart views"
                )));
            }
            ViewKind::Empty => {
                return Err(CommandError::execution(format!(
                    "cursor: view {view} is empty; cursor requires a plot or chart view with series"
                )));
            }
            ViewKind::Plot | ViewKind::Chart => {
                if self.view_series_for(view).is_empty() {
                    return Err(CommandError::execution(format!(
                        "cursor: view {view} has no series; cursor requires a plot or chart view with series"
                    )));
                }
            }
        }
        if highlight.is_some() && kind == ViewKind::Chart {
            return Err(CommandError::execution(format!(
                "cursor: highlight= is only available on plot views; view {view} is a chart view"
            )));
        }

        let mut next = self.view_cursor_settings_for(view);
        next.mode = mode;
        if let Some(lines) = lines {
            next.lines = lines;
        }
        if let Some(labels) = labels {
            next.labels = labels;
        }
        if let Some(highlight) = highlight {
            next.highlight = highlight;
        }
        let Some(content) = self.content_mut(view) else {
            return Err(CommandError::execution(format!(
                "cursor: unknown view `{view}`"
            )));
        };
        content.cursor = next;
        Ok(CommandOutput::new(format!(
            "cursor: mode={} labels={} lines={} highlight={}",
            next.mode.as_str(),
            next.labels,
            next.lines.as_str(),
            next.highlight
        )))
    }
}
