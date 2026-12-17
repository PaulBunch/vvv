// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart-level and per-series presentation command.

use crate::focus::PRIMARY_PANE;
use crate::state::ViewContent;
use crate::{
    CoreState, DatasetEntry, DatasetId, LineStyle, MarkKind, PaneId, Presentation, SeriesId,
    VolumeMode, YAxis,
};

use super::options::{
    ChartKey, ColorUpdate, apply_chart_axis_style, parse_axes_list, parse_band, parse_color_option,
    parse_fill_alpha, parse_finite_number, parse_line_width, parse_marker_size, parse_option_bool,
    parse_option_tristate, parse_volume_mode, parse_volume_size, split_strict_list,
    tri_state_label, validate_log_conflicts,
};
use super::syntax::{Command, CommandError, CommandOutput};

impl CoreState {
    /// Sets chart-level and per-series presentation from `key=value` options.
    ///
    /// Every value, the target series and the resulting log axis are validated
    /// before any state changes, so a bad command leaves the chart untouched.
    pub(super) fn command_chart(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        const HINT: &str =
            "options are key=value, e.g. `chart grid=false` or `chart series=close mark=bars`";
        const SERIES_KEYS: &str = "mark, color, line-width, marker-size, line-style, fill-alpha, base, step, y-axis, log, stack, visible, band";
        const OHLC_BLOCKED_KEYS: &[&str] = &["y-axis", "stack", "band"];
        const ALLOWED: &[&str] = &[
            "axes",
            "axis",
            "axis-line",
            "grid",
            "volume",
            "volume-size",
            "pane",
            "view",
            "series",
            "dataset",
            "mark",
            "color",
            "line-width",
            "marker-size",
            "line-style",
            "fill-alpha",
            "base",
            "step",
            "y-axis",
            "log",
            "stack",
            "visible",
            "band",
        ];
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "chart: unexpected argument(s) `{}`; {HINT}",
                command.positional.join(" ")
            )));
        }
        if command.options.is_empty() {
            return Err(CommandError::execution(format!(
                "chart: expected at least one option; {HINT}"
            )));
        }
        super::options::ensure_options(command, ALLOWED)?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);

        let mut axes_value: Option<String> = None;
        let mut axis: Option<Option<bool>> = None;
        let mut axis_line: Option<Option<bool>> = None;
        let mut grid: Option<Option<bool>> = None;
        let mut volume: Option<VolumeMode> = None;
        let mut volume_size: Option<f32> = None;
        let mut pane_ref: Option<&str> = None;
        let mut series_ref: Option<Vec<String>> = None;
        let mut dataset_ref: Option<String> = None;
        let mut mark: Option<MarkKind> = None;
        let mut color: Option<(ColorUpdate, ColorUpdate)> = None;
        let mut line_width: Option<f32> = None;
        let mut marker_size: Option<f32> = None;
        let mut line_style: Option<LineStyle> = None;
        let mut fill_alpha: Option<f32> = None;
        let mut base: Option<f64> = None;
        let mut step: Option<bool> = None;
        let mut y_axis: Option<YAxis> = None;
        let mut log: Option<bool> = None;
        let mut stack: Option<Option<String>> = None;
        let mut visible: Option<bool> = None;
        let mut band: Option<f32> = None;

        for (key, value) in &command.options {
            match key.as_str() {
                "axes" => axes_value = Some(value.clone()),
                "axis" => axis = Some(parse_option_tristate("chart", "axis", value)?),
                "axis-line" => {
                    axis_line = Some(parse_option_tristate("chart", "axis-line", value)?);
                }
                "grid" => grid = Some(parse_option_tristate("chart", "grid", value)?),
                "volume" => volume = Some(parse_volume_mode(value)?),
                "volume-size" => volume_size = Some(parse_volume_size(value)?),
                "pane" => pane_ref = Some(value.as_str()),
                "series" => {
                    if value.trim().is_empty() {
                        return Err(CommandError::execution(
                            "chart: series= needs a name or a 1-based series number",
                        ));
                    }
                    series_ref = Some(split_strict_list("chart", "series", value)?);
                }
                "dataset" => {
                    if value.trim().is_empty() {
                        return Err(CommandError::execution(
                            "chart: dataset= needs a dataset id or name",
                        ));
                    }
                    dataset_ref = Some(value.clone());
                }
                "view" => {}
                "mark" => {
                    mark = Some(MarkKind::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "chart: unknown mark `{value}`; expected line, area, scatter, bars, candles or ohlc-bars"
                        ))
                    })?);
                }
                "color" => color = Some(parse_color_option("chart", value)?),
                "line-width" => line_width = Some(parse_line_width(value)?),
                "marker-size" => marker_size = Some(parse_marker_size(value)?),
                "line-style" => {
                    line_style = Some(LineStyle::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "chart: unknown line-style `{value}`; expected solid, dashed or dotted"
                        ))
                    })?);
                }
                "fill-alpha" => fill_alpha = Some(parse_fill_alpha(value)?),
                "base" => base = Some(parse_finite_number("chart", "base", value)?),
                "step" => step = Some(parse_option_bool("chart", "step", value)?),
                "y-axis" => {
                    y_axis = Some(YAxis::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "chart: unknown y-axis `{value}`; expected left or right"
                        ))
                    })?);
                }
                "log" => log = Some(parse_option_bool("chart", "log", value)?),
                "stack" => stack = Some((!value.is_empty()).then(|| value.clone())),
                "visible" => visible = Some(parse_option_bool("chart", "visible", value)?),
                "band" => band = Some(parse_band(value)?),
                other => {
                    return Err(CommandError::execution(format!(
                        "chart: unknown option `{other}`; {HINT}"
                    )));
                }
            }
        }

        let parsed_axes = match &axes_value {
            Some(value) => Some(parse_axes_list("chart", value, on_ohlc)?),
            None => None,
        };
        let pane = pane_ref
            .map(|raw| {
                PaneId::parse(raw)
                    .map_err(|error| CommandError::execution(format!("chart: {error}")))
            })
            .transpose()?;
        if let Some(pane) = pane {
            if !on_ohlc {
                return Err(CommandError::execution(
                    "chart: pane= is only available on OHLC views",
                ));
            }
            if !self.view_panes(view).contains(&pane) {
                return Err(CommandError::execution(format!(
                    "chart: pane {pane} is not available on the target view"
                )));
            }
        }

        if on_ohlc {
            if volume == Some(VolumeMode::Pane) {
                let has_volume = self.view_data_for(view).is_some_and(|dataset| {
                    dataset.series.iter().any(|named| {
                        named
                            .series
                            .bars()
                            .is_some_and(|bars| bars.volume.is_some())
                    })
                });
                if !has_volume {
                    return Err(CommandError::execution(
                        "chart: volume=pane requires volume data",
                    ));
                }
            }
            let blocked: Vec<&str> = OHLC_BLOCKED_KEYS
                .iter()
                .copied()
                .filter(|key| command.options.contains_key(*key))
                .collect();
            if !blocked.is_empty() {
                let verb = if blocked.len() == 1 { "is" } else { "are" };
                return Err(CommandError::execution(format!(
                    "chart: {} {verb} not applicable to OHLC datasets; supported series options are mark, color, line-width, marker-size, line-style, fill-alpha, base, step, log and visible",
                    blocked.join(", ")
                )));
            }
            let current = self
                .content(view)
                .and_then(|content| content.data.first())
                .map_or(MarkKind::Candles, |named| named.presentation.mark);
            let effective = mark.unwrap_or(current);
            if effective == MarkKind::Scatter && line_width.is_some() {
                return Err(CommandError::execution(
                    "chart: line-width is not applicable to scatter marks; use marker-size",
                ));
            }
            if marker_size.is_some() && effective != MarkKind::Scatter {
                return Err(CommandError::execution(
                    "chart: marker-size is only applicable to scatter marks",
                ));
            }
            for (key, allowed) in [
                (
                    "line-width",
                    matches!(effective, MarkKind::Line | MarkKind::Area),
                ),
                (
                    "line-style",
                    matches!(effective, MarkKind::Line | MarkKind::Area),
                ),
                ("step", matches!(effective, MarkKind::Line | MarkKind::Area)),
                ("base", matches!(effective, MarkKind::Area | MarkKind::Bars)),
            ] {
                if command.options.contains_key(key) && !allowed {
                    return Err(CommandError::execution(format!(
                        "chart: {key} is not applicable to mark={} on OHLC datasets",
                        effective.as_str()
                    )));
                }
            }
        } else if volume.is_some() {
            return Err(CommandError::execution(
                "chart: volume is only available for OHLC datasets",
            ));
        } else if volume_size.is_some() {
            return Err(CommandError::execution(
                "chart: volume-size is only available for OHLC datasets",
            ));
        } else if let Some(kind) = mark
            && matches!(kind, MarkKind::Candles | MarkKind::OhlcBars)
        {
            return Err(CommandError::execution(format!(
                "chart: mark={} is only available for OHLC datasets",
                kind.as_str()
            )));
        }

        let has_axis_chart_keys = axis.is_some() || axis_line.is_some() || grid.is_some();
        let has_chart_keys = has_axis_chart_keys || volume.is_some() || volume_size.is_some();
        let has_series_keys = mark.is_some()
            || color.is_some()
            || line_width.is_some()
            || marker_size.is_some()
            || line_style.is_some()
            || fill_alpha.is_some()
            || base.is_some()
            || step.is_some()
            || y_axis.is_some()
            || log.is_some()
            || stack.is_some()
            || visible.is_some()
            || band.is_some();

        if series_ref.is_some() && !has_series_keys {
            return Err(CommandError::execution(format!(
                "chart: series= needs at least one series option ({SERIES_KEYS})"
            )));
        }
        if dataset_ref.is_some() && !has_series_keys {
            return Err(CommandError::execution(format!(
                "chart: dataset= needs at least one series option ({SERIES_KEYS})"
            )));
        }
        if axes_value.is_some() && !has_axis_chart_keys {
            return Err(CommandError::execution(
                "chart: axes= needs at least one chart option (axis, axis-line, grid)",
            ));
        }
        if let Some(pane) = pane {
            if !has_chart_keys && !has_series_keys {
                return Err(CommandError::execution(
                    "chart: pane= needs at least one option applicable to that pane",
                ));
            }
            if pane != PRIMARY_PANE {
                return Err(CommandError::execution(if has_series_keys {
                    format!(
                        "chart: pane {pane} has no view series; OHLC series belong to pane {}",
                        PRIMARY_PANE.get()
                    )
                } else {
                    format!("chart: chart-level options are not applicable to pane {pane}")
                }));
            }
        }
        if !has_chart_keys && !has_series_keys {
            return Err(CommandError::execution(format!(
                "chart: expected at least one option; {HINT}"
            )));
        }

        let axes = match parsed_axes {
            Some(axes) => axes,
            None => parse_axes_list("chart", "all", on_ohlc)?,
        };
        let mut style = self.view_chart_style_for(view);
        let mut chart_items = Vec::new();
        if axes_value.is_some() {
            let tokens: Vec<&str> = axes.iter().map(|axis| axis.as_str()).collect();
            chart_items.push(format!("axes {}", tokens.join(",")));
        }
        if let Some(value) = axis {
            apply_chart_axis_style(&mut style, &axes, ChartKey::Visible, value);
            chart_items.push(format!("axis {}", tri_state_label(value)));
        }
        if let Some(value) = axis_line {
            apply_chart_axis_style(&mut style, &axes, ChartKey::Line, value);
            chart_items.push(format!("axis-line {}", tri_state_label(value)));
        }
        if let Some(value) = grid {
            apply_chart_axis_style(&mut style, &axes, ChartKey::Grid, value);
            chart_items.push(format!("grid {}", tri_state_label(value)));
        }
        if let Some(value) = volume {
            style.volume = value;
            chart_items.push(format!("volume {}", value.as_str()));
        }
        if let Some(value) = volume_size {
            style.volume_size = value;
            chart_items.push(format!("volume-size {value}"));
        }

        let mut series_apply: Vec<(usize, Presentation, String)> = Vec::new();
        if has_series_keys {
            let content = self.content(view).ok_or_else(|| {
                CommandError::execution("chart: no dataset on the target view; open a file first")
            })?;
            if content.data.series.is_empty() || content.series.is_empty() {
                return Err(CommandError::execution(
                    "chart: no dataset on the target view; open a file first",
                ));
            }
            let dataset_filter = match &dataset_ref {
                Some(reference) => {
                    Some(resolve_dataset_in_view(content, &self.datasets, reference)?)
                }
                None => None,
            };
            let targets = match &series_ref {
                Some(refs) => {
                    let mut indices = Vec::with_capacity(refs.len());
                    for reference in refs {
                        let index = resolve_series_in_view(content, reference, dataset_filter)?;
                        if !indices.contains(&index) {
                            indices.push(index);
                        }
                    }
                    indices
                }
                None => {
                    let candidates: Vec<usize> = content
                        .series
                        .iter()
                        .enumerate()
                        .filter(|(_, series)| dataset_filter.is_none_or(|id| series.dataset == id))
                        .map(|(index, _)| index)
                        .collect();
                    if candidates.len() == 1 {
                        candidates
                    } else if candidates.is_empty() {
                        let suffix = dataset_filter
                            .map(|id| format!(" in dataset {id}"))
                            .unwrap_or_default();
                        return Err(CommandError::execution(format!(
                            "chart: no series{suffix} on the target view"
                        )));
                    } else {
                        let names: Vec<&str> = candidates
                            .iter()
                            .filter_map(|&index| content.data.series.get(index))
                            .map(|named| named.name.as_str())
                            .collect();
                        return Err(CommandError::execution(format!(
                            "chart: dataset has {} series; add series=<name|number> ({})",
                            candidates.len(),
                            names.join(", ")
                        )));
                    }
                }
            };

            let stack_set = stack.is_some();
            let stack_value = stack.flatten();

            let mut updates = Vec::with_capacity(targets.len());
            for target in targets {
                let mut presentation = content.series[target].presentation.clone();
                let mut series_items = Vec::new();
                if let Some(value) = mark {
                    presentation.mark = value;
                    series_items.push(format!("mark {}", presentation.mark));
                }
                if line_width.is_some() && presentation.mark == MarkKind::Scatter {
                    return Err(CommandError::execution(
                        "chart: line-width is not applicable to scatter marks; use marker-size",
                    ));
                }
                if marker_size.is_some() && presentation.mark != MarkKind::Scatter {
                    return Err(CommandError::execution(
                        "chart: marker-size is only applicable to scatter marks",
                    ));
                }
                if let Some((up, down)) = color {
                    match up {
                        ColorUpdate::Unchanged => {}
                        ColorUpdate::Clear => {
                            presentation.color = None;
                            series_items.push("color palette".to_string());
                        }
                        ColorUpdate::Set(value) => {
                            presentation.color = Some(value);
                            series_items.push(format!("color {}", value.to_token()));
                        }
                    }
                    match down {
                        ColorUpdate::Unchanged => {}
                        ColorUpdate::Clear => {
                            presentation.down_color = None;
                            series_items.push("down palette".to_string());
                        }
                        ColorUpdate::Set(value) => {
                            presentation.down_color = Some(value);
                            series_items.push(format!("down {}", value.to_token()));
                        }
                    }
                }
                if let Some(value) = line_width {
                    presentation.line_width = value;
                    series_items.push(format!("line-width {value}"));
                }
                if let Some(value) = marker_size {
                    presentation.marker_size = Some(value);
                    series_items.push(format!("marker-size {value}"));
                }
                if let Some(value) = line_style {
                    presentation.line_style = value;
                    series_items.push(format!("line-style {}", presentation.line_style));
                }
                if let Some(value) = fill_alpha {
                    presentation.fill_alpha = Some(value);
                    series_items.push(format!("fill-alpha {value}"));
                }
                if let Some(value) = base {
                    presentation.base = value;
                    series_items.push(format!("base {value}"));
                }
                if let Some(value) = step {
                    presentation.step = value;
                    series_items.push(format!("step {}", presentation.step));
                }
                if let Some(value) = y_axis {
                    presentation.y_axis = value;
                    series_items.push(format!("y-axis {}", presentation.y_axis));
                }
                if let Some(value) = log {
                    presentation.log = value;
                    series_items.push(format!("log {}", presentation.log));
                }
                if stack_set {
                    presentation.stack = stack_value.clone();
                    match &presentation.stack {
                        Some(value) => {
                            let note = match presentation.mark {
                                MarkKind::Bars | MarkKind::Area => "",
                                MarkKind::Line
                                | MarkKind::Scatter
                                | MarkKind::Candles
                                | MarkKind::OhlcBars => " (inactive until mark=bars|area)",
                            };
                            series_items.push(format!("stack {value}{note}"));
                        }
                        None => series_items.push("stack cleared".to_string()),
                    }
                }
                if let Some(value) = visible {
                    presentation.visible = value;
                    series_items.push(format!("visible {}", presentation.visible));
                }
                if let Some(value) = band {
                    presentation.band = Some(value);
                    series_items.push(format!("band {value}"));
                }

                let stacking_mark = matches!(presentation.mark, MarkKind::Bars | MarkKind::Area);
                if (base.is_some() || stack_set)
                    && stacking_mark
                    && presentation.stack.is_some()
                    && presentation.base != 0.0
                {
                    series_items.push(format!(
                        "base {} ignored while stacked (stacks start at 0)",
                        presentation.base
                    ));
                }

                let name = content.data.series[target].name.clone();
                updates.push((
                    target,
                    presentation,
                    format!("series {name}: {}", series_items.join(", ")),
                ));
            }

            validate_log_conflicts(&content.data, &updates)?;
            series_apply = updates;
        }

        let mut parts = Vec::new();
        if has_chart_keys {
            parts.push(format!("chart {}", chart_items.join(", ")));
        }
        for (_, _, message) in &series_apply {
            parts.push(message.clone());
        }
        let mut changed = false;
        if let Some(content) = self.content_mut(view) {
            for (target, presentation, _) in &series_apply {
                if let (Some(series), Some(named)) = (
                    content.series.get_mut(*target),
                    content.data.series.get_mut(*target),
                ) {
                    series.presentation = presentation.clone();
                    named.presentation = presentation.clone();
                    changed = true;
                }
            }
            if has_chart_keys {
                content.chart_style = style;
                changed = true;
            }
        }
        if changed {
            self.touch_presentation();
        }
        Ok(CommandOutput::new(parts.join("; ")))
    }
}

fn resolve_dataset_in_view(
    content: &ViewContent,
    datasets: &[DatasetEntry],
    reference: &str,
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
            "chart: dataset `{reference}` is not used by the target view"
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
            "chart: unknown dataset `{reference}`"
        ))),
        _ => Err(CommandError::execution(format!(
            "chart: ambiguous dataset `{reference}`; use a Dataset id"
        ))),
    }
}

fn resolve_series_in_view(
    content: &ViewContent,
    reference: &str,
    dataset_filter: Option<DatasetId>,
) -> Result<usize, CommandError> {
    if let Some(id) = SeriesId::parse(reference) {
        if let Some(index) = content.series.iter().position(|series| series.id == id) {
            if let Some(filter) = dataset_filter
                && content.series[index].dataset != filter
            {
                return Err(CommandError::execution(format!(
                    "chart: series `{reference}` does not belong to dataset `{filter}`"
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
            "chart: series number `{reference}` is out of range 1..={max_id}"
        )));
    }
    let mut matches = content
        .data
        .series
        .iter()
        .enumerate()
        .filter(|(index, named)| {
            named.name == reference
                && dataset_filter.is_none_or(|filter| {
                    content
                        .series
                        .get(*index)
                        .is_some_and(|series| series.dataset == filter)
                })
        })
        .map(|(index, _)| index);
    match (matches.next(), matches.next()) {
        (Some(index), None) => Ok(index),
        (Some(_), Some(_)) => Err(CommandError::execution(format!(
            "chart: ambiguous series `{reference}`; use a Series id or dataset="
        ))),
        (None, _) => Err(CommandError::execution(format!(
            "chart: unknown series `{reference}`; use a name or a Series id"
        ))),
    }
}
