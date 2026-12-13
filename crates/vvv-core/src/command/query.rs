// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Introspection commands: status, data table, and help.

use crate::{AxisKind, CoreState, Viewport};

use super::catalog::{catalog, find, help_catalog_message, help_detail_message};
use super::options::{parse_option_bool, resolve_hidden_columns};
use super::syntax::{
    Command, CommandError, CommandOutput, Effects, HelpReport, Payload, StatusReport,
};

impl CoreState {
    pub(super) fn command_status(&self) -> CommandOutput {
        let Viewport {
            x_min,
            x_max,
            y_min,
            y_max,
        } = self.viewport();
        let points = self.point_count();
        let series: Vec<String> = self
            .data
            .as_ref()
            .map(|data| data.series_names().map(str::to_string).collect())
            .unwrap_or_default();
        let axis = self.axis_kind();
        let data_range = self.data_range();
        let annotations = self.annotations.len();
        let dataset = self
            .dataset
            .as_ref()
            .map_or_else(|| "<none>".to_string(), |path| path.display().to_string());
        let report = StatusReport {
            dataset: self.dataset.clone(),
            points,
            series: series.clone(),
            axis,
            viewport: self.viewport(),
            view: self.view,
            data_range,
            annotations,
        };
        let axis_label = axis.map_or("<none>", AxisKind::as_str);
        let mut message = format!("dataset: {dataset}\naxis: {axis_label}");
        if !series.is_empty() {
            message.push_str(&format!("\nseries: {}", series.join(", ")));
        }
        if let Some(range) = data_range {
            message.push_str(&format!(
                "\ndata: x [{}, {}] y [{}, {}]",
                self.format_x(range.x_min),
                self.format_x(range.x_max),
                range.y_min,
                range.y_max
            ));
        }
        message.push_str(&format!(
            "\npoints: {points}\nannotations: {annotations}\nviewport: x [{}, {}] y [{y_min}, {y_max}]",
            self.format_x(x_min),
            self.format_x(x_max)
        ));
        let view = self.view;
        if self.is_ohlc() {
            message.push_str(&format!(
                "\nview: x {} [{}, {}] right {} [{}, {}] (left n/a on OHLC)",
                view.x.mode,
                self.format_x(view.x.min),
                self.format_x(view.x.max),
                view.right.mode,
                view.right.min,
                view.right.max
            ));
        } else {
            message.push_str(&format!(
                "\nview: x {} [{}, {}] left {} [{}, {}] right {} [{}, {}]",
                view.x.mode,
                self.format_x(view.x.min),
                self.format_x(view.x.max),
                view.left.mode,
                view.left.min,
                view.left.max,
                view.right.mode,
                view.right.min,
                view.right.max
            ));
        }
        CommandOutput {
            message,
            payload: Some(Payload::Status(report)),
            effects: Effects::default(),
        }
    }

    /// Toggles the data-table side panel; `numbers=`, `pad=` and `search=` set
    /// its options and `hide=` replaces the hidden-column set (bare options
    /// imply the panel is shown).
    pub(super) fn command_table(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        const HINT: &str =
            "options are key=value, e.g. `table numbers=true pad=3 hide=time search=open`";
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "table: unexpected argument(s) `{}`; {HINT}",
                command.positional.join(" ")
            )));
        }
        if command.options.is_empty() {
            self.show_table = !self.show_table;
            return Ok(CommandOutput::new(if self.show_table {
                "table shown".to_string()
            } else {
                "table hidden".to_string()
            }));
        }

        // Validate every option before changing state so a bad value leaves
        // the panel untouched.
        let mut numbers = None;
        let mut pad = None;
        let mut hide = None;
        let mut search = None;
        for (key, value) in &command.options {
            match key.as_str() {
                "numbers" => numbers = Some(parse_option_bool("table", "numbers", value)?),
                "pad" => {
                    let gap = value
                        .parse::<usize>()
                        .ok()
                        .filter(|&gap| gap >= 1)
                        .ok_or_else(|| {
                            CommandError::execution(format!(
                                "table: pad must be a whole number >= 1, got `{value}`"
                            ))
                        })?;
                    pad = Some(gap);
                }
                "hide" => {
                    if self.table.columns.is_empty() {
                        return Err(CommandError::execution(
                            "table: no dataset; open a file first".to_string(),
                        ));
                    }
                    hide = Some(resolve_hidden_columns(&self.table.columns, value)?);
                }
                "search" => search = Some(value.clone()),
                other => {
                    return Err(CommandError::execution(format!(
                        "table: unknown option `{other}`; {HINT}"
                    )));
                }
            }
        }

        self.show_table = true;
        let mut message = Vec::new();
        if let Some(numbers) = numbers {
            self.set_row_numbers(numbers);
            message.push(if numbers {
                "row numbers on".to_string()
            } else {
                "row numbers off".to_string()
            });
        }
        if let Some(pad) = pad {
            self.table_pad = Some(pad);
            message.push(format!("column gap {pad}"));
        }
        if let Some(hidden) = hide {
            self.columns.set_hidden(&hidden);
            if hidden.is_empty() {
                message.push("all columns visible".to_string());
            } else {
                let names: Vec<&str> = hidden
                    .iter()
                    .map(|&index| self.table.columns[index].as_str())
                    .collect();
                message.push(format!("hidden {}", names.join(",")));
            }
        }
        if let Some(query) = search {
            self.set_table_search(&query);
            if query.is_empty() {
                message.push("search cleared".to_string());
            } else {
                message.push(format!("search `{query}`"));
            }
        }
        Ok(CommandOutput::new(message.join(", ")))
    }
    pub(super) fn command_help(&self, command: &Command) -> Result<CommandOutput, CommandError> {
        let query = command.positional.first().cloned();
        let commands = match &query {
            Some(name) => {
                let spec = find(name).ok_or_else(|| {
                    CommandError::execution(format!("help: unknown command `{name}`"))
                })?;
                vec![spec]
            }
            None => catalog().iter().collect(),
        };
        let message = match commands.as_slice() {
            [spec] if query.is_some() => help_detail_message(spec),
            _ => help_catalog_message(&commands),
        };
        Ok(CommandOutput {
            message,
            payload: Some(Payload::Help(HelpReport { query, commands })),
            effects: Effects::default(),
        })
    }
}
