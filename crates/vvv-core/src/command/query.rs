// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Introspection commands: status, data table, and help.

use crate::profile::ParsingProfile;
use crate::state::{DatasetSummary, TableViewState};
use crate::{AxisKind, CoreState, CursorSettings, ViewKind, Viewport};

use super::catalog::{catalog, find, help_catalog_message, help_detail_message};
use super::options::{
    ensure_max_positional, ensure_options, parse_option_bool, resolve_hidden_columns,
};
use super::syntax::{
    Command, CommandError, CommandOutput, DatasetListEntry, DatasetListReport, Effects, HelpReport,
    Payload, StatusReport,
};

impl CoreState {
    pub(super) fn command_status(&self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &[])?;
        ensure_max_positional(command, 0)?;
        let Viewport {
            x_min,
            x_max,
            y_min,
            y_max,
        } = self.viewport();
        let points = self.point_count();
        let series: Vec<String> = self
            .data()
            .map(|data| data.series_names().map(str::to_string).collect())
            .unwrap_or_default();
        let axis = self.axis_kind();
        let data_range = self.data_range();
        let annotations = self.annotations().len();
        let dataset_path = self.dataset_path().map(std::path::Path::to_path_buf);
        let datasets: Vec<DatasetSummary> = self
            .datasets
            .iter()
            .map(|entry| DatasetSummary {
                id: entry.id,
                name: entry.name().to_string(),
                path: entry.path.clone(),
                displayed: self.dataset_displayed(entry.id),
            })
            .collect();
        let coordinates = self.focus_coordinates_full();
        let focus = if coordinates.is_empty() {
            "<none>".to_string()
        } else {
            coordinates
        };
        let table_dataset = self
            .focus_path()
            .view
            .filter(|&view| self.view_table_for(view).is_some())
            .or_else(|| {
                self.view_ids()
                    .find(|&view| self.view_table_for(view).is_some())
            })
            .and_then(|view| self.view_table_for(view).map(|state| state.dataset));
        let report = StatusReport {
            dataset: dataset_path.clone(),
            datasets: datasets.clone(),
            focus: focus.clone(),
            table_dataset,
            points,
            series: series.clone(),
            axis,
            viewport: self.viewport(),
            view: self.view_state(),
            data_range,
            annotations,
            sync_groups: self.sync_groups().to_vec(),
        };
        let dataset_label = dataset_path
            .as_ref()
            .map_or_else(|| "<none>".to_string(), |path| path.display().to_string());
        let datasets_label = if datasets.is_empty() {
            "<none>".to_string()
        } else {
            datasets
                .iter()
                .map(|entry| {
                    let displayed = if entry.displayed { " displayed" } else { "" };
                    format!(
                        "{}={} {}{}",
                        entry.id,
                        entry.name,
                        entry.path.display(),
                        displayed
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        let axis_label = axis.map_or("<none>", AxisKind::as_str);
        let mut message = format!(
            "dataset: {dataset_label}\ndatasets: {datasets_label}\nfocus: {focus}\naxis: {axis_label}"
        );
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
        let view = self.view_state();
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
        if !self.sync_groups().is_empty() {
            let groups = self
                .sync_groups()
                .iter()
                .map(|group| {
                    let members = group
                        .members
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",");
                    format!("{members} axes={}", group.scope.axes_label())
                })
                .collect::<Vec<_>>()
                .join("; ");
            message.push_str(&format!("\nsync: {groups}"));
        }
        Ok(CommandOutput {
            message,
            payload: Some(Payload::Status(report)),
            effects: Effects::default(),
        })
    }

    /// Configures a table view: target from `view=` or the focused view,
    /// initialize an empty view with `dataset=`, and set `numbers=`, `pad=`,
    /// `hide=` and `search=`. Never moves focus.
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
            return Err(CommandError::execution("table: needs options or dataset="));
        }
        let mut dataset_ref = None;
        let mut numbers = None;
        let mut pad = None;
        let mut hide_value = None;
        let mut search = None;
        for (key, value) in &command.options {
            match key.as_str() {
                "view" => {}
                "dataset" => {
                    if value.trim().is_empty() {
                        return Err(CommandError::execution(
                            "table: dataset= needs a dataset id or name",
                        ));
                    }
                    dataset_ref = Some(value.as_str());
                }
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
                "hide" => hide_value = Some(value.as_str()),
                "search" => search = Some(value.clone()),
                other => {
                    if matches!(
                        other,
                        "pane" | "axis" | "axes" | "series" | "group" | "panel"
                    ) {
                        return Err(CommandError::execution(format!(
                            "table: selector `{other}=` is not supported by this command"
                        )));
                    }
                    return Err(CommandError::execution(format!(
                        "table: unknown option `{other}`; {HINT}"
                    )));
                }
            }
        }
        let has_update = dataset_ref.is_some()
            || numbers.is_some()
            || pad.is_some()
            || hide_value.is_some()
            || search.is_some();
        let view = self.target_view(command)?;
        let kind = self
            .view_kind_for(view)
            .ok_or_else(|| CommandError::execution(format!("table: unknown view `{view}`")))?;
        if matches!(kind, ViewKind::Plot | ViewKind::Chart) {
            return Err(CommandError::execution(format!(
                "table: view {view} is a {} view; table applies to empty or table views",
                kind.as_str()
            )));
        }
        if !has_update {
            return Err(CommandError::execution("table: needs options or dataset="));
        }

        let current = self.view_table_for(view).cloned();
        let final_dataset = match dataset_ref {
            Some(reference) => Some(
                self.resolve_dataset_ref(reference)
                    .map_err(|message| CommandError::execution(format!("table: {message}")))?,
            ),
            None => current.as_ref().map(|state| state.dataset),
        };
        if kind == ViewKind::Empty && final_dataset.is_none() {
            return Err(CommandError::execution(format!(
                "table: view {view} is empty; specify dataset=<id|name> to create a table view"
            )));
        }
        let hidden_columns = match hide_value {
            Some(value) => {
                let Some(id) = final_dataset else {
                    return Err(CommandError::execution(
                        "table: no dataset; open a file first",
                    ));
                };
                let Some(entry) = self.dataset(id) else {
                    return Err(CommandError::execution(format!(
                        "table: unknown dataset `{id}`"
                    )));
                };
                Some(resolve_hidden_columns(&entry.table.columns, value)?)
            }
            None => None,
        };

        let mut message = Vec::new();
        let mut next = match current.clone() {
            Some(mut state) => {
                if dataset_ref.is_some() {
                    let Some(target) = final_dataset else {
                        return Err(CommandError::execution(
                            "table: no dataset; open a file first",
                        ));
                    };
                    if state.dataset != target {
                        let columns = self
                            .dataset(target)
                            .map_or(0, |entry| entry.table.columns.len());
                        state.dataset = target;
                        state.columns = crate::TableColumns::all_visible(columns);
                        state.search.clear();
                    }
                    message.push(format!("dataset {target}"));
                }
                state
            }
            None => {
                let Some(id) = final_dataset else {
                    return Err(CommandError::execution(format!(
                        "table: view {view} is empty; specify dataset=<id|name> to create a table view"
                    )));
                };
                let columns = self
                    .dataset(id)
                    .map_or(0, |entry| entry.table.columns.len());
                message.push(format!("dataset {id}"));
                TableViewState::new(id, columns)
            }
        };
        if let Some(numbers) = numbers {
            next.row_numbers = numbers;
            message.push(if numbers {
                "row numbers on".to_string()
            } else {
                "row numbers off".to_string()
            });
        }
        if let Some(pad) = pad {
            next.pad = Some(pad);
            message.push(format!("column gap {pad}"));
        }
        if let Some(hidden) = hidden_columns {
            let dataset = next.dataset;
            let names: Vec<String> = {
                let Some(entry) = self.dataset(dataset) else {
                    return Err(CommandError::execution(format!(
                        "table: unknown dataset `{dataset}`"
                    )));
                };
                hidden
                    .iter()
                    .map(|&index| entry.table.columns[index].clone())
                    .collect()
            };
            next.columns.set_hidden(&hidden);
            if hidden.is_empty() {
                message.push("all columns visible".to_string());
            } else {
                message.push(format!("hidden {}", names.join(",")));
            }
        }
        if let Some(query) = search {
            next.search = query.clone();
            if query.is_empty() {
                message.push("search cleared".to_string());
            } else {
                message.push(format!("search `{query}`"));
            }
        }
        let created = kind == ViewKind::Empty;
        let changed = created || current.as_ref() != Some(&next);
        if let Some(content) = self.content_mut(view) {
            content.table = Some(next);
            content.cursor = CursorSettings::default();
        }
        if created {
            let _ = self.set_view_kind(view, ViewKind::Table);
            let _ = self.focus.set_view_active_pane(view, None);
        }
        if changed {
            self.touch_table();
        }
        Ok(CommandOutput::new(message.join(", ")))
    }

    /// Lists registered session datasets without changing focus or state.
    pub(super) fn command_dataset_list(
        &self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &[])?;
        ensure_max_positional(command, 0)?;
        let datasets: Vec<DatasetListEntry> = self
            .datasets
            .iter()
            .map(|entry| DatasetListEntry {
                id: entry.id,
                name: entry.name().to_string(),
                path: entry.path.clone(),
                displayed: self.dataset_displayed(entry.id),
                profile: entry.profile.clone(),
            })
            .collect();
        let message = if datasets.is_empty() {
            "no datasets".to_string()
        } else {
            datasets
                .iter()
                .map(|entry| {
                    format!(
                        "id={} name={} path={} displayed={} profile={}",
                        entry.id,
                        entry.name,
                        entry.path.display(),
                        entry.displayed,
                        profile_label(&entry.profile)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        Ok(CommandOutput {
            message,
            payload: Some(Payload::DatasetList(DatasetListReport { datasets })),
            effects: Effects::default(),
        })
    }

    pub(super) fn command_help(&self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &[])?;
        ensure_max_positional(command, 1)?;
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

/// Compact parsing-profile summary for `dataset-list` text output.
fn profile_label(profile: &ParsingProfile) -> String {
    let name = if profile.name.is_empty() {
        "inline"
    } else {
        profile.name.as_str()
    };
    let delimiter = profile
        .parsing
        .format
        .delimiter
        .as_deref()
        .unwrap_or("auto");
    let comment = profile
        .parsing
        .format
        .comment
        .map_or_else(|| "off".to_string(), |ch| ch.to_string());
    let on_error = match profile.parsing.on_error {
        crate::profile::OnError::Abort => "abort",
        crate::profile::OnError::Ignore => "ignore",
    };
    format!(
        "{name} delimiter={delimiter} header={} trim={} comment={comment} on-error={on_error}",
        profile.parsing.format.header, profile.parsing.format.trim
    )
}
