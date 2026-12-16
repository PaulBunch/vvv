// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Data loading, sessions, and parsing-profile commands.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::profile::ParsingProfile;
use crate::{CoreState, Dataset, MarkKind, NamedSeries, TableColumns, ViewState};

use super::options::{profile_from_options, required_arg};
use super::syntax::{Command, CommandError, CommandOutput, Effects};
use super::viewport::fitted;

impl CoreState {
    pub(super) fn command_open(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        let raw = required_arg(command, 0, "<path>")?;
        let path = PathBuf::from(raw);
        let profile = self.resolve_open_profile(&command.options)?;

        let (mut dataset, summary, table) = match &profile {
            Some(profile) => {
                let parsed = crate::csv::load_with_profile(&path, profile)
                    .map_err(|error| CommandError::execution(format!("open: {error}")))?;
                (parsed.dataset, Some(parsed.summary), parsed.table)
            }
            None => {
                let (series, table) = crate::csv::load_with_table(&path)
                    .map_err(|error| CommandError::execution(format!("open: {error}")))?;
                (
                    Dataset::new(String::new(), vec![NamedSeries::new("values", series)]),
                    None,
                    table,
                )
            }
        };
        dataset.name = dataset_name(&path);
        if dataset.has_bars()
            && let Some(named) = dataset
                .series
                .iter_mut()
                .find(|named| named.series.is_ohlc())
        {
            named.presentation.mark = MarkKind::Candles;
        }
        let range = dataset.bounds().ok_or_else(|| {
            CommandError::execution(format!("open: {}: no data rows", path.display()))
        })?;

        self.dataset = Some(path.clone());
        self.session_path = None;
        self.data = Some(dataset);
        self.table = table;
        self.columns = TableColumns::all_visible(self.table.columns.len());
        self.table_search.clear();
        self.profile = profile;
        self.data_generation = self.data_generation.wrapping_add(1);
        self.touch_presentation();
        self.view = ViewState::auto_from_viewport(fitted(range));
        self.touch_viewport();
        self.annotations.clear();
        self.touch_annotations();
        let has_bars = self.is_ohlc();
        self.focus.open_view(has_bars);

        let mut message = format!("opened {}", path.display());
        if let Some(summary) = summary
            && summary.skipped > 0
        {
            message.push_str(&format!("\n{summary}"));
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

    fn resolve_open_profile(
        &self,
        options: &BTreeMap<String, String>,
    ) -> Result<Option<ParsingProfile>, CommandError> {
        if options.is_empty() {
            return Ok(None);
        }
        if let Some(name) = options.get("profile") {
            if options.len() > 1 {
                return Err(CommandError::execution(
                    "open: profile=<name> cannot be combined with inline options",
                ));
            }
            let profile = crate::profile_store::find_in(&self.profile_store_path(), name)
                .map_err(|error| CommandError::execution(format!("open: {error}")))?
                .ok_or_else(|| {
                    CommandError::execution(format!("open: unknown profile `{name}`"))
                })?;
            return Ok(Some(profile));
        }
        profile_from_options(options).map(Some)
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

    pub(super) fn command_profile_list(&self) -> Result<CommandOutput, CommandError> {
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

    pub(super) fn command_save(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        let path = match command.positional.first() {
            Some(raw) if !raw.is_empty() => PathBuf::from(raw),
            _ => self
                .dataset
                .as_ref()
                .map(|dataset| dataset.with_extension("session.vvv"))
                .ok_or_else(|| {
                    CommandError::execution("save: no dataset open; pass a session path")
                })?,
        };
        crate::session::save(self, &path)
            .map_err(|error| CommandError::execution(format!("save: {error}")))?;
        self.session_path = Some(path.clone());
        Ok(CommandOutput::new(format!("saved {}", path.display())))
    }

    pub(super) fn command_load_session(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        let path = PathBuf::from(required_arg(command, 0, "<path>")?);
        crate::session::load(self, &path)
            .map_err(|error| CommandError::execution(format!("load-session: {error}")))?;
        self.session_path = Some(path.clone());
        Ok(CommandOutput::with_effects(
            format!("loaded session {}", path.display()),
            Effects {
                viewport_dirty: true,
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }
}

/// Dataset display name from the opened path.
fn dataset_name(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
