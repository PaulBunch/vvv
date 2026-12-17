// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Adding series from an already registered dataset to a view.

use std::collections::BTreeMap;

use crate::focus::PRIMARY_PANE;
use crate::state::{DatasetEntry, DatasetId, ViewSeries};
use crate::{CoreState, MarkKind, SeriesId, ViewState};

use super::options::profile_from_options;
use super::syntax::{Command, CommandError, CommandOutput, Effects};
use super::viewport::fitted;

const PARSING_KEYS: &[&str] = &[
    "delimiter",
    "header",
    "trim",
    "comment",
    "datetime-format",
    "zone",
    "epoch",
    "number-locale",
    "on-error",
    "profile",
];

const UNSUPPORTED_SELECTORS: &[&str] = &["pane", "axis", "axes", "series", "group", "panel"];

impl CoreState {
    /// Adds one or more mapped series from a registered dataset to a view
    /// without reading the source file.
    ///
    /// Every selector, column reference and duplicate check runs before any
    /// state changes, so a failed command leaves the view untouched.
    pub(super) fn command_series_add(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "series-add: unexpected argument(s) `{}`",
                command.positional.join(" ")
            )));
        }
        let mut dataset_ref: Option<&str> = None;
        let mut mapping_opts = BTreeMap::new();
        for (key, value) in &command.options {
            match key.as_str() {
                "dataset" => {
                    if value.trim().is_empty() {
                        return Err(CommandError::execution(
                            "series-add: dataset= needs a dataset id or name",
                        ));
                    }
                    dataset_ref = Some(value.as_str());
                }
                "view" => {}
                "x" | "x-kind" | "y" | "ohlc" | "volume" | "exclude" | "datetime-column" => {
                    mapping_opts.insert(key.clone(), value.clone());
                }
                other if PARSING_KEYS.contains(&other) => {
                    return Err(CommandError::execution(format!(
                        "series-add: parsing option `{other}=` is not supported; mapping uses the registered dataset table"
                    )));
                }
                other if UNSUPPORTED_SELECTORS.contains(&other) => {
                    return Err(CommandError::execution(format!(
                        "series-add: selector `{other}=` is not supported by this command"
                    )));
                }
                other => {
                    return Err(CommandError::execution(format!(
                        "series-add: unknown option `{other}`"
                    )));
                }
            }
        }
        let dataset_ref = dataset_ref
            .ok_or_else(|| CommandError::execution("series-add: missing dataset=<id|name>"))?;
        let view = self.target_view(command)?;
        let recipe = profile_from_options("series-add", &mapping_opts)?;
        if recipe.mapping.ohlc.is_empty() && recipe.mapping.y.is_empty() {
            return Err(CommandError::execution(
                "series-add: needs y=<columns> or ohlc=<four columns>",
            ));
        }
        let (dataset_id, dataset_name, parsed) = {
            let entry = resolve_session_dataset(&self.datasets, dataset_ref)?;
            let parsed = crate::csv::apply_mapping_to_table(
                &entry.table,
                &entry.profile.parsing,
                &recipe.mapping,
            )
            .map_err(|error| CommandError::execution(format!("series-add: {error}")))?;
            (entry.id, entry.name().to_string(), parsed)
        };
        let mut dataset = parsed.dataset;
        for named in &mut dataset.series {
            if named.series.is_ohlc() {
                named.presentation.mark = MarkKind::Candles;
            }
        }
        let new_has_bars = dataset.has_bars();
        let (existing_len, was_empty, manual_view, new_ids) = {
            let content = self.content(view).ok_or_else(|| {
                CommandError::execution(format!("series-add: unknown view `{view}`"))
            })?;
            let existing_series = &content.series;
            let existing_data = &content.data;
            let was_empty = existing_series.is_empty() && existing_data.series.is_empty();
            if !was_empty {
                if existing_data.has_bars() != new_has_bars {
                    let message = if existing_data.has_bars() {
                        "series-add: cannot mix non-OHLC series with OHLC bars on one view"
                    } else {
                        "series-add: cannot mix OHLC bars with non-OHLC series on one view"
                    };
                    return Err(CommandError::execution(message));
                }
                if let Some(first) = existing_series.first()
                    && existing_series
                        .iter()
                        .any(|series| series.dataset != dataset_id)
                {
                    return Err(CommandError::execution(format!(
                        "series-add: view {view} already shows dataset {}; one dataset per view until cross-dataset series",
                        first.dataset
                    )));
                }
            }
            let mut used: Vec<u32> = existing_series
                .iter()
                .map(|series| series.id.get())
                .collect();
            let mut new_ids = Vec::with_capacity(dataset.series.len());
            for named in &dataset.series {
                let duplicate_existing =
                    existing_series.iter().enumerate().any(|(index, series)| {
                        series.dataset == dataset_id
                            && existing_data
                                .series
                                .get(index)
                                .is_some_and(|existing| existing.name == named.name)
                    });
                if duplicate_existing {
                    return Err(CommandError::execution(format!(
                        "series-add: series `{}` is already on view {view}",
                        named.name
                    )));
                }
                if dataset
                    .series
                    .iter()
                    .filter(|other| other.name == named.name)
                    .count()
                    > 1
                {
                    return Err(CommandError::execution(format!(
                        "series-add: series `{}` is duplicated in this command",
                        named.name
                    )));
                }
                let mut next: u32 = 1;
                loop {
                    if !used.contains(&next) {
                        break;
                    }
                    next = next
                        .checked_add(1)
                        .ok_or_else(|| CommandError::execution("series-add: no free Series id"))?;
                }
                used.push(next);
                new_ids.push(SeriesId(next));
            }
            let manual = !(content.view.x.is_auto()
                && content.view.left.is_auto()
                && content.view.right.is_auto());
            (existing_data.series.len(), was_empty, manual, new_ids)
        };
        let names: Vec<String> = dataset
            .series
            .iter()
            .map(|named| named.name.clone())
            .collect();
        let bounds = dataset.bounds();
        let view_series: Vec<ViewSeries> = dataset
            .series
            .iter()
            .enumerate()
            .map(|(offset, named)| ViewSeries {
                id: new_ids[offset],
                dataset: dataset_id,
                dataset_series: existing_len + offset,
                presentation: named.presentation.clone(),
            })
            .collect();
        let touch_viewport = was_empty && !manual_view;
        let content = self
            .content_mut(view)
            .ok_or_else(|| CommandError::execution(format!("series-add: unknown view `{view}`")))?;
        if content.data.name.is_empty() {
            content.data.name = dataset_name;
        }
        content.data.series.extend(dataset.series);
        content.series.extend(view_series);
        if touch_viewport && let Some(range) = bounds {
            content.view = ViewState::auto_from_viewport(fitted(range));
        }
        let has_bars = content.data.has_bars();
        let _ = self
            .focus
            .set_view_active_pane(view, has_bars.then_some(PRIMARY_PANE));
        self.data_generation = self.data_generation.wrapping_add(1);
        self.touch_presentation();
        if touch_viewport {
            self.touch_viewport();
        }
        let added: Vec<String> = names
            .iter()
            .zip(&new_ids)
            .map(|(name, id)| format!("{name} ({id})"))
            .collect();
        Ok(CommandOutput::with_effects(
            format!("added {} to view {view}", added.join(", ")),
            Effects {
                viewport_dirty: touch_viewport,
                ..Effects::default()
            },
        ))
    }
}

fn resolve_session_dataset<'a>(
    datasets: &'a [DatasetEntry],
    reference: &str,
) -> Result<&'a DatasetEntry, CommandError> {
    if let Some(id) = DatasetId::parse(reference) {
        return datasets.iter().find(|entry| entry.id == id).ok_or_else(|| {
            CommandError::execution(format!("series-add: unknown dataset `{reference}`"))
        });
    }
    let matches: Vec<&DatasetEntry> = datasets
        .iter()
        .filter(|entry| entry.name() == reference)
        .collect();
    match matches.as_slice() {
        [entry] => Ok(entry),
        [] => Err(CommandError::execution(format!(
            "series-add: unknown dataset `{reference}`"
        ))),
        _ => Err(CommandError::execution(format!(
            "series-add: ambiguous dataset `{reference}`; use a Dataset id"
        ))),
    }
}
