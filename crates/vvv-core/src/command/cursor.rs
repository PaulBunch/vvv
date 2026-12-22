// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Per-view cursor settings command.

use crate::{CoreState, CursorIconMode, CursorLines, ViewKind};

use super::options::{ensure_options, parse_option_bool};
use super::syntax::{Command, CommandError, CommandOutput};

const CURSOR_HINT: &str =
    "options are key=value, e.g. `cursor lines=cross` or `cursor lines=cross magnet=true`";

const SETTING_KEYS: &[&str] = &[
    "lines",
    "labels",
    "highlight",
    "icon",
    "magnet",
    "magnet-radius",
];

impl CoreState {
    /// Sets cursor lines, labels, Plot highlight, icon, magnet and radius on a view.
    ///
    /// Every option, target and precondition is validated before any state
    /// changes, so a bad command leaves the view untouched.
    pub(super) fn command_cursor(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        const ALLOWED: &[&str] = &[
            "lines",
            "labels",
            "highlight",
            "icon",
            "magnet",
            "magnet-radius",
            "view",
        ];
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "cursor: unexpected argument(s) `{}`; {CURSOR_HINT}",
                command.positional.join(" ")
            )));
        }
        ensure_options(command, ALLOWED)?;
        if !SETTING_KEYS
            .iter()
            .any(|key| command.options.contains_key(*key))
        {
            return Err(CommandError::execution(format!(
                "cursor: at least one setting is required (lines=, labels=, highlight=, icon=, magnet= or magnet-radius=); {CURSOR_HINT}"
            )));
        }

        let lines = command
            .options
            .get("lines")
            .map(|value| {
                CursorLines::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!(
                        "cursor: unknown lines `{value}`; expected off, cross, horizontal or vertical"
                    ))
                })
            })
            .transpose()?;
        let labels = command
            .options
            .get("labels")
            .map(|value| parse_option_bool("cursor", "labels", value))
            .transpose()?;
        let highlight = command
            .options
            .get("highlight")
            .map(|value| parse_option_bool("cursor", "highlight", value))
            .transpose()?;
        let icon = command
            .options
            .get("icon")
            .map(|value| {
                CursorIconMode::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!(
                        "cursor: unknown icon `{value}`; expected cross or arrow"
                    ))
                })
            })
            .transpose()?;
        let magnet = command
            .options
            .get("magnet")
            .map(|value| parse_option_bool("cursor", "magnet", value))
            .transpose()?;
        let magnet_radius = command
            .options
            .get("magnet-radius")
            .map(|value| {
                value
                    .parse::<f32>()
                    .ok()
                    .filter(|radius| radius.is_finite() && *radius > 0.0)
                    .ok_or_else(|| {
                        CommandError::execution(format!(
                            "cursor: magnet-radius must be a finite number > 0, got `{value}`"
                        ))
                    })
            })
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
        if let Some(lines) = lines {
            next.lines = lines;
        }
        if let Some(labels) = labels {
            next.labels = labels;
        }
        if let Some(highlight) = highlight {
            next.highlight = highlight;
        }
        if let Some(icon) = icon {
            next.icon = icon;
        }
        if let Some(magnet) = magnet {
            next.magnet = magnet;
        }
        if let Some(magnet_radius) = magnet_radius {
            next.magnet_radius = magnet_radius;
        }
        let Some(content) = self.content_mut(view) else {
            return Err(CommandError::execution(format!(
                "cursor: unknown view `{view}`"
            )));
        };
        content.cursor = next;
        Ok(CommandOutput::new(format!(
            "cursor: lines={} labels={} highlight={} icon={} magnet={} magnet-radius={}",
            next.lines, next.labels, next.highlight, next.icon, next.magnet, next.magnet_radius
        )))
    }
}
