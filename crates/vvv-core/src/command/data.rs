// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Data loading and parsing-profile commands.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::csv::{ParseSummary, ProfileParse};
use crate::focus::{KeyboardFocus, PRIMARY_PANE};
use crate::profile::ParsingProfile;
use crate::state::{DatasetEntry, DatasetId, SplitSide, TableViewState, ViewContent, ViewSeries};
use crate::{CoreState, CursorSettings, Dataset, MarkKind, SeriesId, ViewKind, ViewState};

use super::options::{ensure_max_positional, ensure_options, profile_from_options, required_arg};
use super::syntax::{Command, CommandError, CommandOutput, Effects};
use super::viewport::fitted;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlaceMode {
    Replace,
    New,
}

enum Prepared {
    Visualize {
        existing: Option<DatasetId>,
        new_entry: Option<DatasetEntry>,
        dataset: Dataset,
        table: crate::TableData,
        summary: ParseSummary,
    },
    DatasetOnly {
        existing: Option<DatasetId>,
        new_entry: Option<DatasetEntry>,
        summary: ParseSummary,
    },
}

impl CoreState {
    pub(super) fn command_open(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        let raw_path = required_arg(command, 0, "<path>")?;
        ensure_max_positional(command, 1)?;
        let path = PathBuf::from(raw_path);

        let mut place = None;
        let mut split = None;
        let mut view_selector = None;
        let mut profile_name = None;
        let mut inline = BTreeMap::new();
        for (key, value) in &command.options {
            match key.as_str() {
                "place" => place = Some(value.as_str()),
                "split" => split = Some(value.as_str()),
                "view" => view_selector = Some(value.as_str()),
                "profile" => profile_name = Some(value.as_str()),
                "delimiter" | "comment" | "trim" | "header" | "datetime-format" | "zone"
                | "epoch" | "number-locale" | "on-error" | "x" | "x-kind" | "y" | "ohlc"
                | "volume" | "exclude" | "datetime-column" => {
                    inline.insert(key.clone(), value.clone());
                }
                other => {
                    if matches!(
                        other,
                        "pane" | "axis" | "axes" | "series" | "dataset" | "group" | "panel"
                    ) {
                        return Err(CommandError::execution(format!(
                            "open: selector `{other}=` is not supported by this command"
                        )));
                    }
                    return Err(CommandError::execution(format!(
                        "open: unknown option `{other}`"
                    )));
                }
            }
        }

        let place_mode = match place {
            None => None,
            Some(value) => Some(match value.to_ascii_lowercase().as_str() {
                "replace" => PlaceMode::Replace,
                "new" => PlaceMode::New,
                _ => {
                    return Err(CommandError::execution(format!(
                        "open: unknown place `{value}`; expected replace or new"
                    )));
                }
            }),
        };
        let split_side = match split {
            None => None,
            Some(value) => Some(SplitSide::from_token(value).ok_or_else(|| {
                CommandError::execution(format!(
                    "open: unknown split `{value}`; expected left, right, top or bottom"
                ))
            })?),
        };

        let resolved_view = view_selector
            .map(|raw| {
                self.resolve_view(Some(raw))
                    .map_err(|error| CommandError::execution(format!("open: {error}")))
            })
            .transpose()?;

        let (recipe, explicit_mapping, active_profile) = if let Some(name) = profile_name {
            if !inline.is_empty() {
                return Err(CommandError::execution(
                    "open: profile=<name> cannot be combined with inline options",
                ));
            }
            let profile = crate::profile_store::find_in(&self.profile_store_path(), name)
                .map_err(|error| CommandError::execution(format!("open: {error}")))?
                .ok_or_else(|| {
                    CommandError::execution(format!("open: unknown profile `{name}`"))
                })?;
            let explicit = !profile.mapping.is_empty();
            (profile.clone(), explicit, Some(profile))
        } else if !inline.is_empty() {
            let profile = profile_from_options("open", &inline)?;
            let explicit = inline.keys().any(|key| {
                matches!(
                    key.as_str(),
                    "x" | "x-kind" | "y" | "ohlc" | "volume" | "exclude" | "datetime-column"
                )
            });
            (profile.clone(), explicit, Some(profile))
        } else {
            (ParsingProfile::default(), false, None)
        };
        if explicit_mapping && recipe.mapping.ohlc.is_empty() && recipe.mapping.y.is_empty() {
            return Err(CommandError::execution(
                "open: explicit mapping needs y=<columns> or ohlc=<four columns>",
            ));
        }

        let text = fs::read_to_string(&path).map_err(|error| {
            CommandError::execution(format!("open: cannot read {}: {error}", path.display()))
        })?;
        let fingerprint = content_fingerprint(&text);
        let parsing = recipe.parsing.clone();
        let existing_index = self.datasets.iter().position(|entry| {
            entry.path == path
                && entry.fingerprint == fingerprint
                && entry.profile.parsing == parsing
        });

        let prepared = if let Some(index) = existing_index {
            let id = self.datasets[index].id;
            if explicit_mapping {
                let parsed = crate::csv::apply_mapping_to_table(
                    &self.datasets[index].table,
                    &parsing,
                    &recipe.mapping,
                )
                .map_err(open_csv_error)?;
                Prepared::Visualize {
                    existing: Some(id),
                    new_entry: None,
                    dataset: parsed.dataset,
                    table: parsed.table,
                    summary: parsed.summary,
                }
            } else {
                let raw = crate::csv::raw_from_table(&self.datasets[index].table, &parsing);
                let validation =
                    crate::csv::validate_raw(&raw, &parsing).map_err(open_csv_error)?;
                match crate::csv::detect_auto_mapping(&raw, &parsing) {
                    Some(mapping) => {
                        let parsed = crate::csv::apply_mapping_to_raw(&raw, &parsing, &mapping)
                            .map_err(open_csv_error)?;
                        Prepared::Visualize {
                            existing: Some(id),
                            new_entry: None,
                            dataset: parsed.dataset,
                            table: parsed.table,
                            summary: parsed.summary,
                        }
                    }
                    None => Prepared::DatasetOnly {
                        existing: Some(id),
                        new_entry: None,
                        summary: validation,
                    },
                }
            }
        } else {
            let raw = crate::csv::parse_table_only(&text, &parsing).map_err(open_csv_error)?;
            if explicit_mapping {
                let parsed = crate::csv::apply_mapping_to_raw(&raw, &parsing, &recipe.mapping)
                    .map_err(open_csv_error)?;
                let new_entry =
                    new_dataset_entry(self.next_dataset_id, &path, &fingerprint, &recipe, &parsed);
                Prepared::Visualize {
                    existing: None,
                    new_entry: Some(new_entry),
                    dataset: parsed.dataset,
                    table: parsed.table,
                    summary: parsed.summary,
                }
            } else {
                let validation =
                    crate::csv::validate_raw(&raw, &parsing).map_err(open_csv_error)?;
                match crate::csv::detect_auto_mapping(&raw, &parsing) {
                    Some(mapping) => {
                        let parsed = crate::csv::apply_mapping_to_raw(&raw, &parsing, &mapping)
                            .map_err(open_csv_error)?;
                        let new_entry = new_dataset_entry(
                            self.next_dataset_id,
                            &path,
                            &fingerprint,
                            &recipe,
                            &parsed,
                        );
                        Prepared::Visualize {
                            existing: None,
                            new_entry: Some(new_entry),
                            dataset: parsed.dataset,
                            table: parsed.table,
                            summary: parsed.summary,
                        }
                    }
                    None => {
                        let table = crate::csv::raw_table_data(&raw);
                        let id = DatasetId(self.next_dataset_id.max(1));
                        let new_entry = DatasetEntry {
                            id,
                            path: path.clone(),
                            fingerprint: fingerprint.clone(),
                            profile: recipe.clone(),
                            dataset: Dataset::new(dataset_name(&path), Vec::new()),
                            table,
                        };
                        Prepared::DatasetOnly {
                            existing: None,
                            new_entry: Some(new_entry),
                            summary: validation,
                        }
                    }
                }
            }
        };

        let effective_place = place_mode.unwrap_or(PlaceMode::New);
        if view_selector.is_some() && place_mode.is_none() {
            return Err(CommandError::execution(
                "open: view= requires explicit place=replace (default placement is place=new)",
            ));
        }
        if matches!(place_mode, Some(PlaceMode::New)) && view_selector.is_some() {
            return Err(CommandError::execution(
                "open: place=new cannot be combined with view=; use place=replace to target an existing view",
            ));
        }
        if split_side.is_some() && !matches!(place_mode, Some(PlaceMode::New)) {
            return Err(CommandError::execution(
                "open: split= requires explicit place=new",
            ));
        }
        let replace_target = if matches!(effective_place, PlaceMode::Replace) {
            resolved_view.or_else(|| self.focus.focused_view())
        } else {
            None
        };

        match prepared {
            Prepared::DatasetOnly {
                existing,
                new_entry,
                summary,
            } => {
                let (dataset_id, added) = if let Some(id) = existing {
                    (id, false)
                } else {
                    let Some(entry) = new_entry else {
                        return Err(CommandError::execution("open: missing dataset entry"));
                    };
                    let id = entry.id;
                    self.datasets.push(entry);
                    self.next_dataset_id = self.next_dataset_id.max(id.get().saturating_add(1));
                    (id, true)
                };
                let column_count = self
                    .dataset(dataset_id)
                    .map_or(0, |entry| entry.table.columns.len());
                let replaced =
                    matches!(effective_place, PlaceMode::Replace) && replace_target.is_some();
                let view = match effective_place {
                    PlaceMode::Replace => match replace_target {
                        Some(id) => id,
                        None => self.create_placed_view(ViewKind::Table, self.layout),
                    },
                    PlaceMode::New => {
                        let side = split_side.unwrap_or(self.layout);
                        self.create_placed_view(ViewKind::Table, side)
                    }
                };
                let content = ViewContent {
                    table: Some(TableViewState::new(dataset_id, column_count)),
                    ..ViewContent::default()
                };
                self.views.insert(view, content);
                let _ = self.set_view_kind(view, ViewKind::Table);
                let _ = self.focus.set_view_active_pane(view, None);
                self.activate_view(view)
                    .map_err(|error| CommandError::execution(format!("open: {error}")))?;
                self.touch_table();
                let sync_notice = self.sync_revalidate_view(view);
                self.set_keyboard_focus(KeyboardFocus::Table);
                self.profile = active_profile;
                let mut message = format!(
                    "opened {}: dataset {dataset_id} {}; table view {view} {}",
                    path.display(),
                    if added { "added" } else { "reused" },
                    if replaced { "replaced" } else { "created" }
                );
                if let Some(notice) = sync_notice {
                    message.push_str(&notice.message(view));
                }
                if summary.skipped > 0 {
                    message.push_str(&format!("\n{summary}"));
                }
                Ok(CommandOutput::new(message))
            }
            Prepared::Visualize {
                existing,
                new_entry,
                mut dataset,
                table,
                summary,
            } => {
                dataset.name = dataset_name(&path);
                for named in &mut dataset.series {
                    if named.series.is_ohlc() {
                        named.presentation.mark = MarkKind::Candles;
                    }
                }
                let range = dataset.bounds().ok_or_else(|| {
                    CommandError::execution(format!("open: {}: no data rows", path.display()))
                })?;
                let has_bars = dataset.has_bars();
                let mapping_kind = if has_bars {
                    ViewKind::Chart
                } else {
                    ViewKind::Plot
                };
                let dataset_id = existing
                    .or_else(|| new_entry.as_ref().map(|entry| entry.id))
                    .ok_or_else(|| CommandError::execution("open: missing dataset id"))?;
                let existing_kind = replace_target.and_then(|id| self.view_kind_for(id));
                if let Some(kind @ (ViewKind::Plot | ViewKind::Chart)) = existing_kind
                    && kind != mapping_kind
                {
                    let message = if kind == ViewKind::Plot {
                        "open: target view is a plot view; use y= mapping instead of ohlc="
                    } else {
                        "open: target view is a chart view; use ohlc= mapping instead of y="
                    };
                    return Err(CommandError::execution(message));
                }
                let view_kind = match existing_kind {
                    Some(ViewKind::Plot) => ViewKind::Plot,
                    Some(ViewKind::Chart) => ViewKind::Chart,
                    Some(ViewKind::Empty | ViewKind::Table) | None => mapping_kind,
                };
                let chart_style = replace_target
                    .and_then(|view| self.content(view))
                    .map_or_else(crate::ChartStyle::default, |content| content.chart_style);
                let pane_styles = replace_target
                    .and_then(|view| self.content(view))
                    .map_or_else(Default::default, |content| content.pane_styles.clone());
                let pane_area_height_css = replace_target
                    .and_then(|view| self.content(view))
                    .and_then(|content| content.pane_area_height_css);
                let primary_pane_height_css = replace_target
                    .and_then(|view| self.content(view))
                    .and_then(|content| content.primary_pane_height_css);
                let cursor = match existing_kind {
                    Some(ViewKind::Plot | ViewKind::Chart) => replace_target
                        .and_then(|view| self.content(view))
                        .map_or_else(CursorSettings::default, |content| content.cursor),
                    _ => CursorSettings::default(),
                };
                let series: Vec<ViewSeries> = dataset
                    .series
                    .iter()
                    .enumerate()
                    .map(|(index, named)| ViewSeries {
                        id: SeriesId(u32::try_from(index + 1).unwrap_or(u32::MAX)),
                        dataset: dataset_id,
                        dataset_series: index,
                        presentation: named.presentation.clone(),
                    })
                    .collect();

                if existing.is_none() {
                    // Reuse keeps the registered dataset and its initial mapping;
                    // the view owns its own materialized mapping.
                    let Some(mut entry) = new_entry else {
                        return Err(CommandError::execution("open: missing dataset entry"));
                    };
                    entry.profile = recipe.clone();
                    entry.dataset = dataset.clone();
                    entry.table = table.clone();
                    let id = entry.id;
                    self.datasets.push(entry);
                    self.next_dataset_id = self.next_dataset_id.max(id.get().saturating_add(1));
                }

                let view = match effective_place {
                    PlaceMode::Replace => match replace_target {
                        Some(id) => id,
                        None => self.create_placed_view(view_kind, self.layout),
                    },
                    PlaceMode::New => {
                        let side = split_side.unwrap_or(self.layout);
                        self.create_placed_view(view_kind, side)
                    }
                };
                let content = ViewContent {
                    series,
                    data: dataset,
                    chart_style,
                    pane_styles,
                    pane_views: Default::default(),
                    pane_area_height_css,
                    primary_pane_height_css,
                    view: ViewState::auto_from_viewport(fitted(range)),
                    annotations: Vec::new(),
                    table: None,
                    cursor,
                };
                self.views.insert(view, content);
                let _ = self.set_view_kind(view, view_kind);
                let _ = self.focus.set_view_active_pane(
                    view,
                    (view_kind == ViewKind::Chart).then_some(PRIMARY_PANE),
                );
                self.profile = active_profile;
                self.data_generation = self.data_generation.wrapping_add(1);
                self.touch_presentation();
                self.touch_viewport();
                self.touch_annotations();
                let sync_notice = self.sync_revalidate_view(view);

                let mut message = format!("opened {}", path.display());
                if summary.skipped > 0 {
                    message.push_str(&format!("\n{summary}"));
                }
                if let Some(notice) = sync_notice {
                    message.push_str(&notice.message(view));
                }
                Ok(CommandOutput::with_effects(
                    message,
                    Effects {
                        viewport_dirty: true,
                        annotations_dirty: true,
                        quit: false,
                    },
                ))
            }
        }
    }

    fn profile_store_path(&self) -> PathBuf {
        self.profile_store
            .clone()
            .unwrap_or_else(crate::profile_store::path)
    }

    pub(super) fn command_profile_save(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &[])?;
        ensure_max_positional(command, 1)?;
        let name = required_arg(command, 0, "<name>")?.to_string();
        let mut profile = self.profile.clone().ok_or_else(|| {
            CommandError::execution(
                "profile-save: no active profile; open with options or profile=<name> first",
            )
        })?;
        profile.name.clone_from(&name);
        if profile.id.is_empty() {
            profile.id = crate::profile_store::new_id();
        }
        crate::profile_store::upsert_at(&self.profile_store_path(), profile.clone())
            .map_err(|error| CommandError::execution(format!("profile-save: {error}")))?;
        self.profile = Some(profile);
        Ok(CommandOutput::new(format!("saved profile `{name}`")))
    }

    pub(super) fn command_profile_list(
        &self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &[])?;
        ensure_max_positional(command, 0)?;
        let profiles = crate::profile_store::load_from(&self.profile_store_path())
            .map_err(|error| CommandError::execution(format!("profile-list: {error}")))?;
        let message = if profiles.is_empty() {
            "no saved profiles".to_string()
        } else {
            let mut text = String::from("saved profiles:");
            for profile in &profiles {
                text.push_str(&format!("\n  {}", profile.name));
            }
            text
        };
        Ok(CommandOutput::new(message))
    }

    pub(super) fn command_profile_delete(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &[])?;
        ensure_max_positional(command, 1)?;
        let name = required_arg(command, 0, "<name>")?;
        let removed = crate::profile_store::delete_at(&self.profile_store_path(), name)
            .map_err(|error| CommandError::execution(format!("profile-delete: {error}")))?;
        if !removed {
            return Err(CommandError::execution(format!(
                "profile-delete: unknown profile `{name}`"
            )));
        }
        if self
            .profile
            .as_ref()
            .is_some_and(|profile| profile.name == name)
        {
            self.profile = None;
        }
        Ok(CommandOutput::new(format!("deleted profile `{name}`")))
    }
}

fn new_dataset_entry(
    next_id: u32,
    path: &Path,
    fingerprint: &str,
    recipe: &ParsingProfile,
    parsed: &ProfileParse,
) -> DatasetEntry {
    let mut dataset = parsed.dataset.clone();
    dataset.name = dataset_name(path);
    DatasetEntry {
        id: DatasetId(next_id.max(1)),
        path: path.to_path_buf(),
        fingerprint: fingerprint.to_string(),
        profile: recipe.clone(),
        dataset,
        table: parsed.table.clone(),
    }
}

fn open_csv_error(error: crate::csv::CsvError) -> CommandError {
    CommandError::execution(format!("open: {error}"))
}

fn content_fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Dataset display name from the opened path.
fn dataset_name(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
