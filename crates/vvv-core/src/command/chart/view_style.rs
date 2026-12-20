// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

use crate::clamp::{adjusted_message, clamp_share, min_fraction};
use crate::focus::{PRIMARY_PANE, PaneId};
use crate::{CoreState, MIN_PANE_HEIGHT_CSS};

use super::super::options::{
    ChartKey, apply_axis_style, apply_chart_axis_style, parse_axes_list, parse_option_tristate,
    parse_overlay_ratio, parse_ratio, split_strict_list, tri_state_label,
};
use super::super::syntax::{Command, CommandError, CommandOutput};
use super::height::{
    clamp_aux_height, clamp_primary_height, distribute_aux_heights, min_pane_fraction,
    ratio_message,
};

const VIEW_STYLE_HINT: &str =
    "options are key=value, e.g. `view-style grid=false` or `view-style overlay-ratio=0.3`";

impl CoreState {
    /// Sets view chrome (axes, grid, overlay height) and auxiliary pane chrome.
    ///
    /// Every value, selector and combination is validated before any state
    /// changes, so a bad command leaves the view untouched.
    pub(in crate::command) fn command_view_style(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        const ALLOWED: &[&str] = &[
            "axes",
            "axis",
            "axis-line",
            "grid",
            "overlay-ratio",
            "ratio",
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
        super::super::options::ensure_options(command, ALLOWED)?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("view-style", view)?;
        let on_ohlc = self.view_is_ohlc(view);
        let pane = self.target_pane(command, view)?;
        let secondary = pane.filter(|&pane| pane != PRIMARY_PANE);

        let mut axes_value: Option<String> = None;
        let mut axis: Option<Option<bool>> = None;
        let mut axis_line: Option<Option<bool>> = None;
        let mut grid: Option<Option<bool>> = None;
        let mut overlay_ratio: Option<f32> = None;
        let mut pane_ratio: Option<f32> = None;
        for (key, value) in &command.options {
            match key.as_str() {
                "axes" => axes_value = Some(value.clone()),
                "axis" => axis = Some(parse_option_tristate("view-style", "axis", value)?),
                "axis-line" => {
                    axis_line = Some(parse_option_tristate("view-style", "axis-line", value)?);
                }
                "grid" => grid = Some(parse_option_tristate("view-style", "grid", value)?),
                "overlay-ratio" => {
                    overlay_ratio =
                        Some(parse_overlay_ratio("view-style", "overlay-ratio", value)?);
                }
                "ratio" => pane_ratio = Some(parse_ratio("view-style", "ratio", value)?),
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
        let has_setting = has_axis_keys || overlay_ratio.is_some() || pane_ratio.is_some();
        if !has_setting {
            return Err(CommandError::execution(format!(
                "view-style: expected at least one option; {VIEW_STYLE_HINT}"
            )));
        }

        if let Some(pane) = secondary {
            if overlay_ratio.is_some() {
                return Err(CommandError::execution(format!(
                    "view-style: overlay-ratio= applies to the main pane overlay, not pane {pane}"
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
            if let Some(value) = pane_ratio {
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
                items.push(ratio_message(applied, value));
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

        if pane_ratio.is_some() && pane.is_none() {
            return Err(CommandError::execution(
                "view-style: ratio= needs an explicit pane= (for example pane=2 or pane=1)",
            ));
        }
        if !on_ohlc && overlay_ratio.is_some() {
            return Err(CommandError::execution(
                "view-style: overlay-ratio is only available for OHLC datasets",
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
        if let Some(value) = overlay_ratio {
            let applied = match self
                .view_primary_pane_area_height_css(view)
                .map(|height| min_fraction(MIN_PANE_HEIGHT_CSS, height))
            {
                Some(min) if min <= 1.0 => clamp_share(value, min, 1.0),
                _ => value,
            };
            style.overlay_height = applied;
            items.push(adjusted_message(
                "overlay-ratio",
                applied,
                value,
                &format!("minimum overlay height {MIN_PANE_HEIGHT_CSS} px"),
            ));
        }
        if let Some(value) = pane_ratio {
            let panes = self.view_panes(view);
            if panes.len() <= 1 {
                return Err(CommandError::execution(
                    "view-style: ratio= needs an auxiliary pane (for example pane=2)",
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
            items.push(ratio_message(applied, value));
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
