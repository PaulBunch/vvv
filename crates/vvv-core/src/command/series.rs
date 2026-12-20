// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Adding series from an already registered dataset to a view.

use std::collections::BTreeMap;

use crate::focus::PRIMARY_PANE;
use crate::state::{DatasetEntry, DatasetId, ViewContent, ViewSeries};
use crate::{CoreState, MarkKind, Presentation, SERIES_PALETTE, SeriesId, ViewKind, ViewState};

use super::options::{
    ensure_max_positional, ensure_options, profile_from_options, split_strict_list,
};
use super::syntax::{
    Command, CommandError, CommandOutput, Effects, Payload, SeriesListEntry, SeriesListReport,
};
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
        self.ensure_graphical_view("series-add", view)?;
        let current_kind = self
            .view_kind_for(view)
            .ok_or_else(|| CommandError::execution(format!("series-add: unknown view `{view}`")))?;
        let recipe = profile_from_options("series-add", &mapping_opts)?;
        if recipe.mapping.ohlc.is_empty() && recipe.mapping.y.is_empty() {
            return Err(CommandError::execution(
                "series-add: needs y=<columns> or ohlc=<four columns>",
            ));
        }
        let mapping_is_ohlc = !recipe.mapping.ohlc.is_empty();
        match (current_kind, mapping_is_ohlc) {
            (ViewKind::Plot, true) => {
                return Err(CommandError::execution(format!(
                    "series-add: cannot mix OHLC bars into a plot view {view}; use y= mapping or add the series to an empty view"
                )));
            }
            (ViewKind::Chart, false) => {
                return Err(CommandError::execution(format!(
                    "series-add: cannot mix non-OHLC series into a chart view {view}; use ohlc= mapping"
                )));
            }
            _ => {}
        }
        let view_kind = match current_kind {
            ViewKind::Empty if mapping_is_ohlc => ViewKind::Chart,
            ViewKind::Empty => ViewKind::Plot,
            kind => kind,
        };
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
        let _ = self.set_view_kind(view, view_kind);
        let _ = self
            .focus
            .set_view_active_pane(view, (view_kind == ViewKind::Chart).then_some(PRIMARY_PANE));
        self.data_generation = self.data_generation.wrapping_add(1);
        self.touch_presentation();
        if touch_viewport {
            self.touch_viewport();
        }
        let sync_notice = self.sync_revalidate_view(view);
        let added: Vec<String> = names
            .iter()
            .zip(&new_ids)
            .map(|(name, id)| format!("{name} ({id})"))
            .collect();
        let mut message = format!("added {} to view {view}", added.join(", "));
        if let Some(notice) = sync_notice {
            message.push_str(&notice.message(view));
        }
        Ok(CommandOutput::with_effects(
            message,
            Effects {
                viewport_dirty: touch_viewport,
                ..Effects::default()
            },
        ))
    }

    /// Removes one or more series from a view atomically.
    pub(super) fn command_series_remove(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["view", "series", "dataset"])?;
        let series_value = command
            .options
            .get("series")
            .ok_or_else(|| CommandError::execution("series-remove: missing series=<list>"))?;
        let dataset_ref = match command.options.get("dataset") {
            Some(value) if value.trim().is_empty() => {
                return Err(CommandError::execution(
                    "series-remove: dataset= needs a dataset id or name",
                ));
            }
            Some(value) => Some(value.as_str()),
            None => None,
        };
        let view = self.target_view(command)?;
        self.ensure_graphical_view("series-remove", view)?;
        let content = self.content(view).ok_or_else(|| {
            CommandError::execution(format!("series-remove: unknown view `{view}`"))
        })?;
        let dataset_filter = dataset_ref
            .map(|reference| {
                resolve_dataset_in_view(content, &self.datasets, reference, "series-remove")
            })
            .transpose()?;
        let tokens = split_strict_list("series-remove", "series", series_value)?;
        let mut indices: Vec<usize> = Vec::new();
        for token in &tokens {
            let index = resolve_series_in_view(content, token, dataset_filter, "series-remove")?;
            if !indices.contains(&index) {
                indices.push(index);
            }
        }
        let removed: Vec<String> = indices
            .iter()
            .filter_map(|&index| {
                let series = content.series.get(index)?;
                let name = content
                    .data
                    .series
                    .get(index)
                    .map_or("?", |named| named.name.as_str());
                Some(format!("{name} ({})", series.id))
            })
            .collect();
        let mut removal_order = indices;
        removal_order.sort_unstable();
        let freeze_palette = !content.data.has_bars();
        let old_presentations: Vec<Presentation> = content
            .series
            .iter()
            .map(|series| series.presentation.clone())
            .collect();
        let mut preserved_colors: Vec<(usize, Presentation)> = Vec::new();
        let mut removed_before = 0usize;
        for (old_index, presentation) in old_presentations.iter().enumerate() {
            if removal_order.binary_search(&old_index).is_ok() {
                removed_before += 1;
                continue;
            }
            let new_index = old_index - removed_before;
            if freeze_palette && new_index != old_index && presentation.color.is_none() {
                let mut frozen = presentation.clone();
                frozen.color = Some(SERIES_PALETTE[old_index % SERIES_PALETTE.len()]);
                preserved_colors.push((new_index, frozen));
            }
        }
        let content = self.content_mut(view).ok_or_else(|| {
            CommandError::execution(format!("series-remove: unknown view `{view}`"))
        })?;
        for index in removal_order.into_iter().rev() {
            if index < content.series.len() && index < content.data.series.len() {
                content.series.remove(index);
                content.data.series.remove(index);
            }
        }
        for (index, presentation) in preserved_colors {
            if let (Some(series), Some(named)) = (
                content.series.get_mut(index),
                content.data.series.get_mut(index),
            ) {
                series.presentation = presentation.clone();
                named.presentation = presentation;
            }
        }
        let has_bars = content.data.has_bars();
        let is_empty = content.series.is_empty();
        if is_empty {
            content.pane_views.clear();
            content.pane_area_height_css = None;
            content.primary_pane_height_css = None;
        }
        if is_empty {
            let _ = self.set_view_kind(view, ViewKind::Empty);
        } else if !has_bars {
            let _ = self.focus.set_view_active_pane(view, None);
        }
        self.data_generation = self.data_generation.wrapping_add(1);
        self.touch_presentation();
        let sync_notice = self.sync_revalidate_view(view);
        let mut message = format!("removed {} from view {view}", removed.join(", "));
        if let Some(notice) = sync_notice {
            message.push_str(&notice.message(view));
        }
        Ok(CommandOutput::new(message))
    }

    /// Lists the series of a view, including hidden ones.
    pub(super) fn command_series_list(
        &self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["view"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("series-list", view)?;
        let content = self.content(view).ok_or_else(|| {
            CommandError::execution(format!("series-list: unknown view `{view}`"))
        })?;
        let series: Vec<SeriesListEntry> = content
            .series
            .iter()
            .enumerate()
            .map(|(index, series)| {
                let name = content
                    .data
                    .series
                    .get(index)
                    .map_or("", |named| named.name.as_str())
                    .to_string();
                let dataset_name = self.dataset(series.dataset).map_or_else(
                    || series.dataset.to_string(),
                    |entry| entry.name().to_string(),
                );
                SeriesListEntry {
                    id: series.id,
                    name,
                    dataset: series.dataset,
                    dataset_name,
                    dataset_series: series.dataset_series,
                    presentation: series.presentation.clone(),
                }
            })
            .collect();
        let message = if series.is_empty() {
            format!("no series on view {view}")
        } else {
            series
                .iter()
                .map(|entry| {
                    format!(
                        "id={} name={} dataset={}:{} dataset-series={} mark={} visible={}",
                        entry.id,
                        entry.name,
                        entry.dataset,
                        entry.dataset_name,
                        entry.dataset_series,
                        entry.presentation.mark.as_str(),
                        entry.presentation.visible
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        Ok(CommandOutput {
            message,
            payload: Some(Payload::SeriesList(SeriesListReport { view, series })),
            effects: Effects::default(),
        })
    }
}

/// Resolves `dataset=` within the datasets participating in a view.
pub(super) fn resolve_dataset_in_view(
    content: &ViewContent,
    datasets: &[DatasetEntry],
    reference: &str,
    command: &str,
) -> Result<DatasetId, CommandError> {
    let participating: Vec<DatasetId> =
        content
            .series
            .iter()
            .map(|series| series.dataset)
            .fold(Vec::new(), |mut ids, id| {
                if !ids.contains(&id) {
                    ids.push(id);
                }
                ids
            });
    if let Some(id) = DatasetId::parse(reference) {
        if participating.contains(&id) {
            return Ok(id);
        }
        return Err(CommandError::execution(format!(
            "{command}: dataset `{reference}` is not used by the target view"
        )));
    }
    let mut matches: Vec<DatasetId> = Vec::new();
    for id in participating {
        if let Some(entry) = datasets.iter().find(|entry| entry.id == id)
            && entry.name() == reference
            && !matches.contains(&id)
        {
            matches.push(id);
        }
    }
    match matches.as_slice() {
        [id] => Ok(*id),
        [] => Err(CommandError::execution(format!(
            "{command}: unknown dataset `{reference}`"
        ))),
        _ => Err(CommandError::execution(format!(
            "{command}: ambiguous dataset `{reference}`; use a Dataset id"
        ))),
    }
}

/// Resolves one `series=` reference inside a view.
pub(super) fn resolve_series_in_view(
    content: &ViewContent,
    reference: &str,
    dataset_filter: Option<DatasetId>,
    command: &str,
) -> Result<usize, CommandError> {
    if let Some(id) = SeriesId::parse(reference) {
        if let Some(index) = content.series.iter().position(|series| series.id == id) {
            if let Some(filter) = dataset_filter
                && content.series[index].dataset != filter
            {
                return Err(CommandError::execution(format!(
                    "{command}: series `{reference}` does not belong to dataset `{filter}`"
                )));
            }
            return Ok(index);
        }
        let max_id = content
            .series
            .iter()
            .map(|series| series.id.get())
            .max()
            .unwrap_or(0);
        return Err(CommandError::execution(format!(
            "{command}: series number `{reference}` is out of range 1..={max_id}"
        )));
    }
    let all: Vec<usize> = content
        .data
        .series
        .iter()
        .enumerate()
        .filter(|(_, named)| named.name == reference)
        .map(|(index, _)| index)
        .collect();
    if all.is_empty() {
        return Err(CommandError::execution(format!(
            "{command}: unknown series `{reference}`; use a name or a Series id"
        )));
    }
    if let Some(filter) = dataset_filter {
        let filtered: Vec<usize> = all
            .iter()
            .copied()
            .filter(|&index| {
                content
                    .series
                    .get(index)
                    .is_some_and(|series| series.dataset == filter)
            })
            .collect();
        return match filtered.as_slice() {
            [index] => Ok(*index),
            [] => Err(CommandError::execution(format!(
                "{command}: series `{reference}` does not belong to dataset `{filter}`"
            ))),
            _ => Err(CommandError::execution(format!(
                "{command}: ambiguous series `{reference}`; use a Series id or dataset="
            ))),
        };
    }
    match all.as_slice() {
        [index] => Ok(*index),
        _ => Err(CommandError::execution(format!(
            "{command}: ambiguous series `{reference}`; use a Series id or dataset="
        ))),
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
