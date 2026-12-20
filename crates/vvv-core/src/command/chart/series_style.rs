// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

use crate::focus::{PRIMARY_PANE, PaneId, VOLUME_PANE};
use crate::state::ViewContent;
use crate::{Annotation, CoreState, LineStyle, MarkKind, Presentation, ViewId, VolumeMode, YAxis};

use super::super::options::{
    ColorUpdate, parse_band, parse_color_option, parse_fill_alpha, parse_finite_number,
    parse_line_width, parse_marker_size, parse_option_bool, parse_volume_mode, split_strict_list,
    validate_log_conflicts,
};
use super::super::series::resolve_series_in_view;
use super::super::syntax::{Command, CommandError, CommandOutput};

const SERIES_STYLE_HINT: &str = "options are key=value, e.g. `series-style mark=bars` or `series-style series=close volume=pane`";

impl CoreState {
    /// Sets presentation of existing series without adding or removing any.
    pub(in crate::command) fn command_series_style(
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
        super::super::options::ensure_options(command, ALLOWED)?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("series-style", view)?;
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
        let axis_move = if y_axis.is_some() {
            // Annotations are axis-bound: when a y-axis change empties an axis
            // while the opposite axis still has visible series, they follow the
            // series there. Mixed or temporarily hidden data keeps them put.
            let used = |updates: &[(usize, Presentation, String)], side: YAxis| {
                content
                    .data
                    .series
                    .iter()
                    .enumerate()
                    .any(|(index, named)| {
                        let presentation = updates
                            .iter()
                            .find_map(|(target, presentation, _)| {
                                (*target == index).then_some(presentation)
                            })
                            .unwrap_or(&named.presentation);
                        presentation.visible && presentation.y_axis == side
                    })
            };
            let old_left = used(&[], YAxis::Left);
            let old_right = used(&[], YAxis::Right);
            let new_left = used(&updates, YAxis::Left);
            let new_right = used(&updates, YAxis::Right);
            if old_left && !new_left && new_right {
                Some((YAxis::Left, YAxis::Right))
            } else if old_right && !new_right && new_left {
                Some((YAxis::Right, YAxis::Left))
            } else {
                None
            }
        } else {
            None
        };
        let mut parts: Vec<String> = updates
            .iter()
            .map(|(_, _, message)| message.clone())
            .collect();
        let mut cleared = 0usize;
        let mut moved = 0usize;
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
            if let Some((from, to)) = axis_move {
                for annotation in &mut content.annotations {
                    if let Annotation::HorizontalLine { axis, .. } = annotation
                        && *axis == from
                    {
                        *axis = to;
                        moved += 1;
                    }
                }
            }
        }
        self.touch_presentation();
        if cleared > 0 {
            self.touch_annotations();
            let plural = if cleared == 1 { "" } else { "s" };
            parts.push(format!("cleared {cleared} pane annotation{plural}"));
        }
        if moved > 0 {
            self.touch_annotations();
            let plural = if moved == 1 { "" } else { "s" };
            if let Some((_, to)) = axis_move {
                parts.push(format!("moved {moved} annotation{plural} to {to} axis"));
            }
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
