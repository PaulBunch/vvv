// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart-level and per-series presentation command.

use crate::{CoreState, Dataset, LineStyle, MarkKind, Presentation, YAxis};

use super::options::{
    AxesSelector, ColorUpdate, parse_axes_targets, parse_band, parse_color_option,
    parse_fill_alpha, parse_finite_number, parse_line_width, parse_marker_size, parse_option_bool,
    parse_option_tristate, resolve_series_ref, split_list, tri_state_label, validate_log_conflicts,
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
        // Keys that stay unavailable on OHLC datasets regardless of the mark.
        const OHLC_BLOCKED_KEYS: &[&str] = &["y-axis", "stack", "band"];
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

        let mut axes: Option<Vec<AxesSelector>> = None;
        let mut axis: Option<Option<bool>> = None;
        let mut axis_line: Option<Option<bool>> = None;
        let mut grid: Option<Option<bool>> = None;
        let mut volume: Option<bool> = None;
        let mut series_ref: Option<Vec<String>> = None;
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
                "axes" => axes = Some(parse_axes_targets("chart", value)?),
                "axis" => axis = Some(parse_option_tristate("chart", "axis", value)?),
                "axis-line" => {
                    axis_line = Some(parse_option_tristate("chart", "axis-line", value)?);
                }
                "grid" => grid = Some(parse_option_tristate("chart", "grid", value)?),
                "volume" => volume = Some(parse_option_bool("chart", "volume", value)?),
                "series" => {
                    let refs = split_list(value);
                    if refs.is_empty() {
                        return Err(CommandError::execution(
                            "chart: series= needs a name or a 1-based series number",
                        ));
                    }
                    series_ref = Some(refs);
                }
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

        if self.is_ohlc() {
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
            // The close-projection-only keys are valid only for the marks the
            // vendor engine actually applies them to. An OHLC dataset has a
            // single series, so the effective mark is the requested one or the
            // current presentation's.
            let current = self
                .data
                .as_ref()
                .and_then(Dataset::first)
                .map_or(MarkKind::Candles, |named| named.presentation.mark);
            let effective = mark.unwrap_or(current);
            // Scatter dots are sized by `marker-size`, not `line-width`.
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
            if axes
                .as_ref()
                .is_some_and(|selectors| selectors.contains(&AxesSelector::Left))
            {
                return Err(CommandError::execution(
                    "chart: the left value axis is not available on OHLC datasets; use axes=all, axes=x or axes=right",
                ));
            }
        } else if volume.is_some() {
            return Err(CommandError::execution(
                "chart: volume is only available for OHLC datasets",
            ));
        } else if let Some(kind) = mark
            && matches!(kind, MarkKind::Candles | MarkKind::OhlcBars)
        {
            return Err(CommandError::execution(format!(
                "chart: mark={} is only available for OHLC datasets",
                kind.as_str()
            )));
        }

        // `volume` is chart-level but not axis-scoped: it never satisfies an
        // `axes=` selector on its own.
        let has_axis_chart_keys = axis.is_some() || axis_line.is_some() || grid.is_some();
        let has_chart_keys = has_axis_chart_keys || volume.is_some();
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
        if axes.is_some() && !has_axis_chart_keys {
            return Err(CommandError::execution(
                "chart: axes= needs at least one chart option (axis, axis-line, grid)",
            ));
        }

        let mut selectors = axes.clone().unwrap_or_else(|| vec![AxesSelector::All]);
        if self.is_ohlc() {
            for selector in &mut selectors {
                if *selector == AxesSelector::Y {
                    *selector = AxesSelector::Right;
                }
            }
        }
        let mut style = self.chart_style;
        let mut chart_items = Vec::new();
        if axes.is_some() {
            let tokens: Vec<&str> = selectors.iter().map(|selector| selector.token()).collect();
            chart_items.push(format!("axes {}", tokens.join(",")));
        }
        if let Some(value) = axis {
            for selector in &selectors {
                for axis_style in (*selector).axis_styles(&mut style) {
                    axis_style.visible = value;
                }
            }
            chart_items.push(format!("axis {}", tri_state_label(value)));
        }
        if let Some(value) = axis_line {
            for selector in &selectors {
                for axis_style in (*selector).axis_styles(&mut style) {
                    axis_style.line_visible = value;
                }
            }
            chart_items.push(format!("axis-line {}", tri_state_label(value)));
        }
        if let Some(value) = grid {
            for selector in &selectors {
                for axis_style in (*selector).grid_styles(&mut style) {
                    axis_style.grid = value;
                }
            }
            chart_items.push(format!("grid {}", tri_state_label(value)));
        }
        if let Some(value) = volume {
            style.volume = value;
            chart_items.push(format!("volume {value}"));
        }

        let mut series_apply: Vec<(usize, Presentation, String)> = Vec::new();
        if has_series_keys {
            let dataset = self
                .data
                .as_ref()
                .ok_or_else(|| CommandError::execution("chart: no dataset; open a file first"))?;
            let mut targets = match &series_ref {
                Some(refs) => {
                    let mut indices = Vec::with_capacity(refs.len());
                    for reference in refs {
                        let index = resolve_series_ref(dataset, reference)?;
                        if !indices.contains(&index) {
                            indices.push(index);
                        }
                    }
                    indices
                }
                None if dataset.series.len() == 1 => vec![0],
                None => {
                    let names: Vec<&str> = dataset
                        .series
                        .iter()
                        .map(|named| named.name.as_str())
                        .collect();
                    return Err(CommandError::execution(format!(
                        "chart: dataset has {} series; add series=<name|number> ({})",
                        dataset.series.len(),
                        names.join(", ")
                    )));
                }
            };
            targets.sort_unstable();

            // A comma-separated `series=` applies the same series keys to each
            // listed target. `stack` is the only non-Copy value; own it once.
            let stack_set = stack.is_some();
            let stack_value = stack.flatten();

            let mut updates = Vec::with_capacity(targets.len());
            for target in targets {
                let mut presentation = dataset.series[target].presentation.clone();
                let mut series_items = Vec::new();
                if let Some(value) = mark {
                    presentation.mark = value;
                    series_items.push(format!("mark {}", presentation.mark));
                }
                // Scatter sizing is its own key; reject a mixed key before any
                // target is mutated, so a multi-series command stays atomic.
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

                // Stacked bars/areas always grow from 0, so a non-zero base is
                // silently ineffective; say so only when this command touches
                // `base` or `stack`, and only for marks that actually stack.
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

                let name = dataset.series[target].name.clone();
                updates.push((
                    target,
                    presentation,
                    format!("series {name}: {}", series_items.join(", ")),
                ));
            }

            validate_log_conflicts(dataset, &updates)?;
            series_apply = updates;
        }

        let mut parts = Vec::new();
        if has_chart_keys {
            parts.push(format!("chart {}", chart_items.join(", ")));
        }
        for (target, presentation, message) in series_apply {
            if !self.set_series_presentation(target, presentation) {
                return Err(CommandError::execution(
                    "chart: series disappeared before it could be updated",
                ));
            }
            parts.push(message);
        }
        if has_chart_keys {
            self.set_chart_style(style);
        }
        Ok(CommandOutput::new(parts.join("; ")))
    }
}
