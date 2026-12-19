// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View chrome (`view-style`) and per-series presentation (`series-style`).

use crate::focus::{PRIMARY_PANE, PaneId, VOLUME_PANE};
use crate::state::ViewContent;
use crate::{
    Annotation, CoreState, LineStyle, MIN_PANE_HEIGHT_CSS, MarkKind, PANE_SEPARATOR_CSS,
    Presentation, ViewId, VolumeMode, YAxis,
};

use super::options::{
    ChartKey, ColorUpdate, apply_axis_style, apply_chart_axis_style, parse_axes_list, parse_band,
    parse_color_option, parse_fill_alpha, parse_finite_number, parse_fraction_height,
    parse_line_width, parse_marker_size, parse_option_bool, parse_option_tristate,
    parse_volume_mode, split_strict_list, tri_state_label, validate_log_conflicts,
};
use super::series::resolve_series_in_view;
use super::syntax::{Command, CommandError, CommandOutput};

const VIEW_STYLE_HINT: &str =
    "options are key=value, e.g. `view-style grid=false` or `view-style overlay-height=0.3`";
const SERIES_STYLE_HINT: &str = "options are key=value, e.g. `series-style mark=bars` or `series-style series=close volume=pane`";

impl CoreState {
    /// Sets view chrome (axes, grid, overlay height) and auxiliary pane chrome.
    ///
    /// Every value, selector and combination is validated before any state
    /// changes, so a bad command leaves the view untouched.
    pub(super) fn command_view_style(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        const ALLOWED: &[&str] = &[
            "axes",
            "axis",
            "axis-line",
            "grid",
            "overlay-height",
            "height",
            "pane",
            "view",
        ];
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "view-style: unexpected argument(s) `{}`; {VIEW_STYLE_HINT}",
                command.positional.join(" ")
            )));
        }
        if command.options.is_empty() {
            return Err(CommandError::execution(format!(
                "view-style: expected at least one option; {VIEW_STYLE_HINT}"
            )));
        }
        super::options::ensure_options(command, ALLOWED)?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);
        let pane = self.target_pane(command, view)?;
        let secondary = pane.filter(|&pane| pane != PRIMARY_PANE);

        let mut axes_value: Option<String> = None;
        let mut axis: Option<Option<bool>> = None;
        let mut axis_line: Option<Option<bool>> = None;
        let mut grid: Option<Option<bool>> = None;
        let mut overlay_height: Option<f32> = None;
        let mut height: Option<f32> = None;
        for (key, value) in &command.options {
            match key.as_str() {
                "axes" => axes_value = Some(value.clone()),
                "axis" => axis = Some(parse_option_tristate("view-style", "axis", value)?),
                "axis-line" => {
                    axis_line = Some(parse_option_tristate("view-style", "axis-line", value)?);
                }
                "grid" => grid = Some(parse_option_tristate("view-style", "grid", value)?),
                "overlay-height" => {
                    overlay_height = Some(parse_fraction_height(
                        "view-style",
                        "overlay-height",
                        value,
                    )?);
                }
                "height" => height = Some(parse_fraction_height("view-style", "height", value)?),
                "pane" | "view" => {}
                other => {
                    return Err(CommandError::execution(format!(
                        "view-style: unknown option `{other}`; {VIEW_STYLE_HINT}"
                    )));
                }
            }
        }

        let has_axis_keys = axis.is_some() || axis_line.is_some() || grid.is_some();
        if axes_value.is_some() && !has_axis_keys {
            return Err(CommandError::execution(
                "view-style: axes= needs at least one option (axis, axis-line, grid)",
            ));
        }
        let has_setting = has_axis_keys || overlay_height.is_some() || height.is_some();
        if !has_setting {
            return Err(CommandError::execution(format!(
                "view-style: expected at least one option; {VIEW_STYLE_HINT}"
            )));
        }

        if let Some(pane) = secondary {
            if overlay_height.is_some() {
                return Err(CommandError::execution(format!(
                    "view-style: overlay-height= applies to the main pane overlay, not pane {pane}"
                )));
            }
            if let Some(value) = &axes_value {
                parse_secondary_axes(value, pane)?;
            }
            let mut pane_style = self.view_pane_style_for(view, pane);
            let mut items = Vec::new();
            if axes_value.is_some() {
                items.push("axes right".to_string());
            }
            if let Some(value) = axis {
                apply_axis_style(&mut pane_style.right, ChartKey::Visible, value);
                items.push(format!("axis {}", tri_state_label(value)));
            }
            if let Some(value) = axis_line {
                apply_axis_style(&mut pane_style.right, ChartKey::Line, value);
                items.push(format!("axis-line {}", tri_state_label(value)));
            }
            if let Some(value) = grid {
                apply_axis_style(&mut pane_style.right, ChartKey::Grid, value);
                items.push(format!("grid {}", tri_state_label(value)));
            }
            if let Some(value) = height {
                let panes = self.view_panes(view);
                let min = min_pane_fraction(panes.len(), self.view_pane_area_height_css(view));
                let heights: Vec<(PaneId, f32)> = panes
                    .iter()
                    .copied()
                    .filter(|&id| id != PRIMARY_PANE)
                    .map(|id| {
                        let height = if id == pane {
                            pane_style.height
                        } else {
                            self.view_pane_style_for(view, id).height
                        };
                        (id, height)
                    })
                    .collect();
                let applied = clamp_aux_height(value, pane, &heights, min);
                pane_style.height = applied;
                items.push(height_message(applied, value));
            }
            if let Some(content) = self.content_mut(view) {
                content.pane_styles.insert(pane, pane_style);
            }
            self.touch_presentation();
            return Ok(CommandOutput::new(format!(
                "view-style pane {pane}: {}",
                items.join(", ")
            )));
        }

        if height.is_some() && pane.is_none() {
            return Err(CommandError::execution(
                "view-style: height= needs an explicit pane= (for example pane=2 or pane=1)",
            ));
        }
        if !on_ohlc && overlay_height.is_some() {
            return Err(CommandError::execution(
                "view-style: overlay-height is only available for OHLC datasets",
            ));
        }
        let axes = match &axes_value {
            Some(value) => parse_axes_list("view-style", value, on_ohlc)?,
            None => parse_axes_list("view-style", "all", on_ohlc)?,
        };
        let mut style = self.view_chart_style_for(view);
        let mut items = Vec::new();
        if axes_value.is_some() {
            let tokens: Vec<&str> = axes.iter().map(|axis| axis.as_str()).collect();
            items.push(format!("axes {}", tokens.join(",")));
        }
        if let Some(value) = axis {
            apply_chart_axis_style(&mut style, &axes, ChartKey::Visible, value);
            items.push(format!("axis {}", tri_state_label(value)));
        }
        if let Some(value) = axis_line {
            apply_chart_axis_style(&mut style, &axes, ChartKey::Line, value);
            items.push(format!("axis-line {}", tri_state_label(value)));
        }
        if let Some(value) = grid {
            apply_chart_axis_style(&mut style, &axes, ChartKey::Grid, value);
            items.push(format!("grid {}", tri_state_label(value)));
        }
        if let Some(value) = overlay_height {
            style.overlay_height = value;
            items.push(format!("overlay-height {value}"));
        }
        if let Some(value) = height {
            let panes = self.view_panes(view);
            if panes.len() <= 1 {
                return Err(CommandError::execution(
                    "view-style: height= needs an auxiliary pane (for example pane=2)",
                ));
            }
            let min = min_pane_fraction(panes.len(), self.view_pane_area_height_css(view));
            let applied = clamp_primary_height(value, panes.len(), min);
            let aux_panes: Vec<PaneId> = panes
                .into_iter()
                .filter(|&pane| pane != PRIMARY_PANE)
                .collect();
            let current: Vec<f32> = aux_panes
                .iter()
                .map(|&pane| self.view_pane_style_for(view, pane).height)
                .collect();
            let distributed = distribute_aux_heights(&current, 1.0 - applied, min);
            if let Some(content) = self.content_mut(view) {
                for (pane, height) in aux_panes.iter().zip(distributed) {
                    content.pane_styles.entry(*pane).or_default().height = height;
                }
            }
            items.push(height_message(applied, value));
        }
        if let Some(content) = self.content_mut(view) {
            content.chart_style = style;
        }
        self.touch_presentation();
        Ok(CommandOutput::new(format!(
            "view-style: {}",
            items.join(", ")
        )))
    }

    /// Sets presentation of existing series without adding or removing any.
    pub(super) fn command_series_style(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        const SERIES_KEYS: &str = "mark, color, line-width, marker-size, line-style, fill-alpha, base, step, y-axis, log, stack, visible, band, volume";
        const OHLC_BLOCKED_KEYS: &[&str] = &["y-axis", "stack", "band"];
        const ALLOWED: &[&str] = &[
            "pane",
            "view",
            "confirm",
            "series",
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
            "volume",
        ];
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "series-style: unexpected argument(s) `{}`; {SERIES_STYLE_HINT}",
                command.positional.join(" ")
            )));
        }
        if command.options.is_empty() {
            return Err(CommandError::execution(format!(
                "series-style: expected at least one option; {SERIES_STYLE_HINT}"
            )));
        }
        super::options::ensure_options(command, ALLOWED)?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);
        if let Some(pane) = self.target_pane(command, view)?
            && pane != PRIMARY_PANE
        {
            return Err(CommandError::execution(format!(
                "series-style: pane {pane} has no view series; OHLC series belong to pane {}",
                PRIMARY_PANE.get()
            )));
        }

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
        let mut volume: Option<VolumeMode> = None;
        let mut confirm: Option<bool> = None;

        for (key, value) in &command.options {
            match key.as_str() {
                "confirm" => {
                    confirm = Some(parse_option_bool("series-style", "confirm", value)?);
                }
                "pane" | "view" => {}
                "series" => {
                    if value.trim().is_empty() {
                        return Err(CommandError::execution(
                            "series-style: series= needs a name or a 1-based series number",
                        ));
                    }
                    series_ref = Some(split_strict_list("series-style", "series", value)?);
                }
                "mark" => {
                    mark = Some(MarkKind::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "series-style: unknown mark `{value}`; expected line, area, scatter, bars, candles or ohlc-bars"
                        ))
                    })?);
                }
                "color" => color = Some(parse_color_option("series-style", value)?),
                "line-width" => line_width = Some(parse_line_width("series-style", value)?),
                "marker-size" => marker_size = Some(parse_marker_size("series-style", value)?),
                "line-style" => {
                    line_style = Some(LineStyle::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "series-style: unknown line-style `{value}`; expected solid, dashed or dotted"
                        ))
                    })?);
                }
                "fill-alpha" => fill_alpha = Some(parse_fill_alpha("series-style", value)?),
                "base" => base = Some(parse_finite_number("series-style", "base", value)?),
                "step" => step = Some(parse_option_bool("series-style", "step", value)?),
                "y-axis" => {
                    y_axis = Some(YAxis::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "series-style: unknown y-axis `{value}`; expected left or right"
                        ))
                    })?);
                }
                "log" => log = Some(parse_option_bool("series-style", "log", value)?),
                "stack" => stack = Some((!value.is_empty()).then(|| value.clone())),
                "visible" => visible = Some(parse_option_bool("series-style", "visible", value)?),
                "band" => band = Some(parse_band("series-style", value)?),
                "volume" => volume = Some(parse_volume_mode("series-style", value)?),
                other => {
                    return Err(CommandError::execution(format!(
                        "series-style: unknown option `{other}`; {SERIES_STYLE_HINT}"
                    )));
                }
            }
        }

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
            || band.is_some()
            || volume.is_some();

        if series_ref.is_some() && !has_series_keys {
            return Err(CommandError::execution(format!(
                "series-style: series= needs at least one series option ({SERIES_KEYS})"
            )));
        }
        if !has_series_keys {
            return Err(CommandError::execution(format!(
                "series-style: expected at least one series option ({SERIES_KEYS})"
            )));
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
                        "series-style: volume=pane requires volume data",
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
                    "series-style: {} {verb} not applicable to OHLC datasets; supported series options are mark, color, line-width, marker-size, line-style, fill-alpha, base, step, log, visible and volume",
                    blocked.join(", ")
                )));
            }
        } else if volume.is_some() {
            return Err(CommandError::execution(
                "series-style: volume is only available for OHLC datasets",
            ));
        } else if let Some(kind) = mark
            && matches!(kind, MarkKind::Candles | MarkKind::OhlcBars)
        {
            return Err(CommandError::execution(format!(
                "series-style: mark={} is only available for OHLC datasets",
                kind.as_str()
            )));
        }

        let content = self.content(view).ok_or_else(|| {
            CommandError::execution(
                "series-style: no dataset on the target view; open a file first",
            )
        })?;
        if content.data.series.is_empty() || content.series.is_empty() {
            return Err(CommandError::execution(
                "series-style: no dataset on the target view; open a file first",
            ));
        }
        let targets = match &series_ref {
            Some(refs) => {
                let mut indices = Vec::with_capacity(refs.len());
                for reference in refs {
                    let index = resolve_series_in_view(content, reference, None, "series-style")?;
                    if !indices.contains(&index) {
                        indices.push(index);
                    }
                }
                indices
            }
            None => {
                if content.series.len() == 1 {
                    vec![0]
                } else {
                    let names: Vec<&str> = content
                        .data
                        .series
                        .iter()
                        .map(|named| named.name.as_str())
                        .collect();
                    return Err(CommandError::execution(format!(
                        "series-style: dataset has {} series; add series=<name|number> ({})",
                        content.series.len(),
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
            let effective = presentation.mark;
            if effective == MarkKind::Scatter && line_width.is_some() {
                return Err(CommandError::execution(
                    "series-style: line-width is not applicable to scatter marks; use marker-size",
                ));
            }
            if marker_size.is_some() && effective != MarkKind::Scatter {
                return Err(CommandError::execution(
                    "series-style: marker-size is only applicable to scatter marks",
                ));
            }
            if on_ohlc {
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
                            "series-style: {key} is not applicable to mark={} on OHLC datasets",
                            effective.as_str()
                        )));
                    }
                }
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
            if let Some(value) = volume {
                presentation.volume = value;
                series_items.push(format!("volume {}", value.as_str()));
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

        validate_log_conflicts("series-style", &content.data, &updates)?;
        if confirm == Some(false) {
            return Err(CommandError::execution(
                "series-style: confirm must be true; repeat with confirm=true",
            ));
        }
        let current_panes = self.view_panes(view);
        let next_panes = prospective_panes(content, &updates);
        let removed_panes: Vec<PaneId> = current_panes
            .into_iter()
            .filter(|pane| !next_panes.contains(pane))
            .collect();
        let clears_annotations = !removed_panes.is_empty()
            && content.annotations.iter().any(|annotation| {
                matches!(
                    annotation,
                    Annotation::HorizontalLine {
                        pane: Some(target),
                        ..
                    } if removed_panes.contains(target)
                )
            });
        if clears_annotations && confirm != Some(true) {
            let labels = removed_panes
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            return Err(CommandError::confirmation_required(format!(
                "series-style: removing pane {labels} would clear its annotations; repeat with confirm=true"
            )));
        }
        let mut parts: Vec<String> = updates
            .iter()
            .map(|(_, _, message)| message.clone())
            .collect();
        let mut cleared = 0usize;
        if let Some(content) = self.content_mut(view) {
            for (target, presentation, _) in &updates {
                if let (Some(series), Some(named)) = (
                    content.series.get_mut(*target),
                    content.data.series.get_mut(*target),
                ) {
                    series.presentation = presentation.clone();
                    named.presentation = presentation.clone();
                }
            }
            if !removed_panes.is_empty() {
                let before = content.annotations.len();
                content.annotations.retain(|annotation| {
                    !matches!(
                        annotation,
                        Annotation::HorizontalLine {
                            pane: Some(target),
                            ..
                        } if removed_panes.contains(target)
                    )
                });
                cleared = before - content.annotations.len();
            }
        }
        self.touch_presentation();
        if cleared > 0 {
            self.touch_annotations();
            let plural = if cleared == 1 { "" } else { "s" };
            parts.push(format!("cleared {cleared} pane annotation{plural}"));
        }
        self.normalize_active_pane(view);
        if parts.is_empty() {
            parts.push("series-style applied".to_string());
        }
        Ok(CommandOutput::new(parts.join("; ")))
    }

    /// Keeps a view's remembered active pane valid after pane availability
    /// changes (for example hiding the volume pane).
    pub(crate) fn normalize_active_pane(&mut self, view: ViewId) {
        let panes = self.view_panes(view);
        if panes.len() > 1 {
            return;
        }
        let focused = self.focus.path().view == Some(view);
        if focused
            && self
                .focus
                .active_pane()
                .is_some_and(|pane| !panes.contains(&pane))
        {
            let fallback = panes.first().copied();
            let _ = self.focus.set_view_active_pane(view, fallback);
        }
    }
}

fn prospective_panes(
    content: &ViewContent,
    updates: &[(usize, Presentation, String)],
) -> Vec<PaneId> {
    if !content.data.has_bars() {
        return Vec::new();
    }
    let mut panes = vec![PRIMARY_PANE];
    let has_volume = content.data.series.iter().any(|named| {
        named
            .series
            .bars()
            .is_some_and(|bars| bars.volume.is_some())
    });
    let volume_in_pane = content
        .series
        .iter()
        .enumerate()
        .zip(&content.data.series)
        .any(|((index, series), named)| {
            let presentation = updates
                .iter()
                .find(|(target, _, _)| *target == index)
                .map_or(&series.presentation, |(_, presentation, _)| presentation);
            named
                .series
                .bars()
                .is_some_and(|bars| bars.volume.is_some())
                && presentation.volume == VolumeMode::Pane
        });
    if volume_in_pane && has_volume {
        panes.push(VOLUME_PANE);
    }
    panes
}

/// Minimum fraction of the pane area one pane may occupy, when the host has
/// reported the rendered pane area. Matches the vendor drag clamp.
fn min_pane_fraction(panes: usize, area_css: Option<f32>) -> Option<f32> {
    if panes <= 1 {
        return None;
    }
    let area = area_css.filter(|value| value.is_finite() && *value > 0.0)?;
    let available = area - PANE_SEPARATOR_CSS * (panes - 1) as f32;
    if available <= 0.0 {
        return None;
    }
    let min = MIN_PANE_HEIGHT_CSS / available;
    (min * panes as f32 <= 1.0).then_some(min)
}

fn ceil_thousandth(value: f32) -> f32 {
    (value * 1000.0).ceil() / 1000.0
}

fn floor_thousandth(value: f32) -> f32 {
    (value * 1000.0).floor() / 1000.0
}

fn clamp_aux_height(
    requested: f32,
    pane: PaneId,
    heights: &[(PaneId, f32)],
    min: Option<f32>,
) -> f32 {
    let Some(min) = min else {
        return requested;
    };
    let others: f32 = heights
        .iter()
        .filter(|(id, _)| *id != pane)
        .map(|(_, height)| *height)
        .sum();
    let upper = 1.0 - others - min;
    if upper < min {
        return requested;
    }
    if requested < min {
        ceil_thousandth(min).min(upper)
    } else if requested > upper {
        floor_thousandth(upper).max(min)
    } else {
        requested
    }
}

fn clamp_primary_height(requested: f32, panes: usize, min: Option<f32>) -> f32 {
    let Some(min) = min else {
        return requested;
    };
    let lower = ceil_thousandth(min);
    let upper = floor_thousandth(1.0 - (panes - 1) as f32 * min);
    if lower > upper {
        return requested;
    }
    requested.clamp(lower, upper)
}

/// Splits `remaining` among auxiliary panes keeping their proportions, while
/// giving every pane at least `min` when the host height is known.
fn distribute_aux_heights(current: &[f32], remaining: f32, min: Option<f32>) -> Vec<f32> {
    let count = current.len();
    if count == 0 {
        return Vec::new();
    }
    let min = min.unwrap_or(0.0);
    let mut values = current.to_vec();
    let mut fixed = vec![false; count];
    loop {
        let fixed_count = fixed.iter().filter(|&&is_fixed| is_fixed).count();
        let free_budget = remaining - fixed_count as f32 * min;
        let free: Vec<usize> = (0..count).filter(|&i| !fixed[i]).collect();
        if free.is_empty() {
            break;
        }
        let sum: f32 = free.iter().map(|&i| current[i]).sum();
        let mut violations = Vec::new();
        for &i in &free {
            let share = if sum > 0.0 {
                current[i] / sum
            } else {
                1.0 / free.len() as f32
            };
            let value = free_budget * share;
            if value < min {
                violations.push(i);
            }
            values[i] = value;
        }
        if violations.is_empty() {
            break;
        }
        for i in violations {
            fixed[i] = true;
            values[i] = min;
        }
    }
    values
}

fn height_message(applied: f32, requested: f32) -> String {
    if (applied - requested).abs() <= f32::EPSILON {
        format!("height {applied}")
    } else {
        format!(
            "height {applied} (requested {requested}; minimum pane height {MIN_PANE_HEIGHT_CSS} px)"
        )
    }
}

/// Secondary panes expose only their right value axis; the time axis is shared
/// with the primary pane.
fn parse_secondary_axes(value: &str, pane: PaneId) -> Result<(), CommandError> {
    let tokens = split_strict_list("view-style", "axes", value)?;
    for token in tokens {
        match token.to_ascii_lowercase().as_str() {
            "right" | "y" | "all" => {}
            _ => {
                return Err(CommandError::execution(format!(
                    "view-style: pane {pane} has only a right value axis; the time axis is shared"
                )));
            }
        }
    }
    Ok(())
}
