// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View-family commands: explicit X synchronization groups.

use crate::{CoreState, SyncScope, ViewId};

use super::options::{ensure_max_positional, ensure_options, parse_option_bool, split_strict_list};
use super::syntax::{Command, CommandError, CommandOutput};

impl CoreState {
    /// Creates or clears an explicit X synchronization group.
    ///
    /// All selectors, compatibility checks and group changes are validated
    /// before any group is modified; `view=` never moves focus.
    pub(super) fn command_view_sync(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["view", "axes", "enabled"])?;
        let raw_views = command
            .options
            .get("view")
            .ok_or_else(|| CommandError::execution("view-sync: missing view=<id>[,<id>...]"))?;
        let tokens = split_strict_list("view-sync", "view", raw_views)?;
        let mut views = Vec::with_capacity(tokens.len());
        for token in tokens {
            let view = ViewId::parse(&token).map_err(|_| {
                CommandError::execution(format!("view-sync: invalid view id `{token}`"))
            })?;
            if !views.contains(&view) {
                views.push(view);
            }
        }
        for &view in &views {
            if self.view_data_for(view).is_none() {
                return Err(CommandError::execution(format!(
                    "view-sync: unknown view `{view}`"
                )));
            }
        }
        let scope = parse_sync_axes(command.options.get("axes").map(String::as_str))?;
        let enabled = match command.options.get("enabled") {
            Some(value) => parse_option_bool("view-sync", "enabled", value)?,
            None => true,
        };
        let list = views
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        if enabled {
            if views.len() < 2 {
                return Err(CommandError::execution(
                    "view-sync: enabled=true needs at least two distinct views",
                ));
            }
            self.validate_sync_views(&views)
                .map_err(|reason| CommandError::execution(format!("view-sync: {reason}")))?;
            self.sync_enable_views(&views, scope);
            Ok(CommandOutput::new(format!(
                "sync group {list} axes={}",
                scope.axes_label()
            )))
        } else {
            self.sync_disable_views(&views);
            Ok(CommandOutput::new(format!("sync disabled for {list}")))
        }
    }
}

fn parse_sync_axes(value: Option<&str>) -> Result<SyncScope, CommandError> {
    let Some(value) = value else {
        return Ok(SyncScope::x_axis());
    };
    let tokens = split_strict_list("view-sync", "axes", value)?;
    for token in tokens {
        match token.to_ascii_lowercase().as_str() {
            "x" => {}
            "left" | "right" | "y" | "all" => {
                return Err(CommandError::execution(
                    "view-sync: value-axis synchronization is not supported yet; only axes=x is supported",
                ));
            }
            other => {
                return Err(CommandError::execution(format!(
                    "view-sync: unsupported axes `{other}`; only axes=x is supported"
                )));
            }
        }
    }
    Ok(SyncScope::x_axis())
}
