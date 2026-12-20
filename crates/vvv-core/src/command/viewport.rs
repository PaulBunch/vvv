// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Viewport navigation commands and logical X-coordinate helpers.

use crate::focus::{PRIMARY_PANE, PaneId, ViewId};
use crate::{Anchor, AxisView, CoreState, KeyKind, ViewAxis, ViewMode, Viewport, YAxis};

use super::options::{
    axis_option_for, ensure_max_positional, ensure_options, number_arg, parse_axes_list,
    parse_duration, required_arg,
};
use super::syntax::{Command, CommandError, CommandOutput, Effects};

impl CoreState {
    /// Resolves the target view from `view=` or the focused view.
    pub(super) fn target_view(&self, command: &Command) -> Result<ViewId, CommandError> {
        self.resolve_view(command.options.get("view").map(String::as_str))
            .map_err(|error| CommandError::execution(format!("{}: {error}", command.name)))
    }

    /// Whether the target view is an OHLC (`chart`) view.
    #[must_use]
    pub fn view_is_ohlc(&self, view: ViewId) -> bool {
        self.view_kind_for(view) == Some(crate::ViewKind::Chart)
    }

    /// Error for a graphical-only command aimed at a table view.
    pub(super) fn table_view_error(command: &str, view: ViewId) -> CommandError {
        CommandError::execution(format!(
            "{command}: view {view} is a table view; {command} applies to graphical views"
        ))
    }

    /// Rejects table views for commands that operate on graphical views.
    pub(super) fn ensure_graphical_view(
        &self,
        command: &str,
        view: ViewId,
    ) -> Result<(), CommandError> {
        if self.view_kind_for(view) == Some(crate::ViewKind::Table) {
            return Err(Self::table_view_error(command, view));
        }
        Ok(())
    }

    /// Resolves an explicit `pane=` option for the target view.
    ///
    /// Returns `None` when the command omitted `pane=` (the primary pane is
    /// implied); generic/table/unknown panes are errors.
    pub(super) fn target_pane(
        &self,
        command: &Command,
        view: ViewId,
    ) -> Result<Option<PaneId>, CommandError> {
        let Some(raw) = command.options.get("pane") else {
            return Ok(None);
        };
        let pane = PaneId::parse(raw)
            .map_err(|error| CommandError::execution(format!("{}: {error}", command.name)))?;
        if !self.view_is_ohlc(view) {
            return Err(CommandError::execution(format!(
                "{}: pane= is only available on OHLC views",
                command.name
            )));
        }
        if !self.view_panes(view).contains(&pane) {
            return Err(CommandError::execution(format!(
                "{}: pane {pane} is not available on the target view",
                command.name
            )));
        }
        Ok(Some(pane))
    }

    fn pane_axis_view(&self, view: ViewId, pane: Option<PaneId>, axis: ViewAxis) -> AxisView {
        let Some(content) = self.content(view) else {
            return AxisView::auto();
        };
        match (pane, axis) {
            (Some(pane), ViewAxis::Right) if pane != PRIMARY_PANE => content
                .pane_views
                .get(&pane)
                .map_or_else(AxisView::auto, |state| state.right),
            _ => content.view.axis(axis),
        }
    }

    fn set_pane_axis_view(
        &mut self,
        view: ViewId,
        pane: Option<PaneId>,
        axis: ViewAxis,
        value: AxisView,
    ) {
        let Some(content) = self.content_mut(view) else {
            return;
        };
        match (pane, axis) {
            (Some(pane), ViewAxis::Right) if pane != PRIMARY_PANE => {
                content.pane_views.entry(pane).or_default().right = value;
            }
            _ => *content.view.axis_mut(axis) = value,
        }
    }

    fn pane_axis_bounds(
        &self,
        view: ViewId,
        pane: Option<PaneId>,
        axis: ViewAxis,
    ) -> Option<(f64, f64)> {
        let content = self.content(view)?;
        match (pane, axis) {
            (Some(pane), ViewAxis::Right) if pane != PRIMARY_PANE => {
                let mut bounds: Option<(f64, f64)> = None;
                for named in &content.data.series {
                    let Some(volume) = named.series.bars().and_then(|bars| bars.volume.as_ref())
                    else {
                        continue;
                    };
                    for &value in volume {
                        if !value.is_finite() {
                            continue;
                        }
                        bounds = Some(match bounds {
                            Some((min, max)) => (min.min(value), max.max(value)),
                            None => (value, value),
                        });
                    }
                }
                bounds
            }
            (_, ViewAxis::X) => content.data.display_x_bounds(),
            (_, ViewAxis::Left) => content.data.display_y_bounds(YAxis::Left),
            (_, ViewAxis::Right) => content.data.display_y_bounds(YAxis::Right),
        }
    }

    /// Horizontal domain-key type of the target view.
    pub(super) fn domain_key_for(&self, view: ViewId) -> Option<KeyKind> {
        self.content(view)
            .and_then(|content| content.data.first_series())
            .map(crate::Series::domain_key)
    }

    pub(super) fn command_range(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis", "view", "pane"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("range", view)?;
        let on_ohlc = self.view_is_ohlc(view);
        let pane = self.target_pane(command, view)?;
        let axis = axis_option_for(command, on_ohlc)?.unwrap_or(ViewAxis::X);
        if command.positional.len() > 2 {
            return Err(CommandError::execution(format!(
                "range: unexpected argument(s) `{}`",
                command.positional[2..].join(" ")
            )));
        }
        let min_raw = required_arg(command, 0, "<min>")?;
        let max_raw = required_arg(command, 1, "<max>")?;
        let (min, max) = if axis == ViewAxis::X {
            (
                self.parse_x_coordinate_on(view, "range", min_raw, "<min>")?,
                self.parse_x_coordinate_on(view, "range", max_raw, "<max>")?,
            )
        } else {
            (
                number_arg(command, 0, "<min>")?,
                number_arg(command, 1, "<max>")?,
            )
        };
        if min >= max {
            return Err(CommandError::execution(
                "range: <min> must be less than <max>",
            ));
        }
        self.set_pane_axis_view(view, pane, axis, AxisView::manual(min, max));
        self.touch_viewport();
        let range = if axis == ViewAxis::X {
            format!(
                "[{}, {}]",
                self.format_x_on(view, min),
                self.format_x_on(view, max)
            )
        } else {
            format!("[{min}, {max}]")
        };
        Ok(CommandOutput::with_effects(
            format!("range set to {range} on {axis}"),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_zoom(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis", "view", "pane"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("zoom", view)?;
        let on_ohlc = self.view_is_ohlc(view);
        let pane = self.target_pane(command, view)?;
        ensure_max_positional(command, 1)?;
        let factor = number_arg(command, 0, "<factor>")?;
        if factor <= 0.0 {
            return Err(CommandError::execution(
                "zoom: <factor> must be greater than 0",
            ));
        }
        let axis = axis_option_for(command, on_ohlc)?.unwrap_or(ViewAxis::X);
        let current = self.pane_axis_view(view, pane, axis);
        let center = (current.min + current.max) / 2.0;
        let half_span = (current.max - current.min) / factor / 2.0;
        let (min, max) = (center - half_span, center + half_span);
        self.set_pane_axis_view(view, pane, axis, AxisView::manual(min, max));
        self.touch_viewport();
        let range = if axis == ViewAxis::X {
            format!(
                "[{}, {}]",
                self.format_x_on(view, min),
                self.format_x_on(view, max)
            )
        } else {
            format!("[{min}, {max}]")
        };
        Ok(CommandOutput::with_effects(
            format!("zoom {factor} applied on {axis}; range {range}"),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_pan(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis", "view", "pane"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("pan", view)?;
        let on_ohlc = self.view_is_ohlc(view);
        let pane = self.target_pane(command, view)?;
        ensure_max_positional(command, 2)?;
        let dx_raw = required_arg(command, 0, "<dx>")?;
        let dx = self.parse_x_delta_on(view, "pan", dx_raw, "<dx>")?;
        let dy = if command.positional.len() > 1 {
            Some(number_arg(command, 1, "[dy]")?)
        } else {
            None
        };
        let axis = axis_option_for(command, on_ohlc)?;
        if axis.is_some() && dy.is_none() {
            return Err(CommandError::execution("pan: axis= requires a dy argument"));
        }
        let target = match (axis, dy) {
            (Some(ViewAxis::X), Some(_)) => {
                return Err(CommandError::execution(
                    "pan: axis=x cannot take dy; use axis=left or axis=right",
                ));
            }
            (Some(ViewAxis::X), None) => None,
            (Some(ViewAxis::Left), Some(_)) => Some(YAxis::Left),
            (Some(ViewAxis::Right), Some(_)) => Some(YAxis::Right),
            (None, Some(_)) => Some(YAxis::Right),
            (None, None) => None,
            (Some(ViewAxis::Left | ViewAxis::Right), None) => None,
        };
        if dx != 0.0 {
            let current = self.pane_axis_view(view, None, ViewAxis::X);
            self.set_pane_axis_view(
                view,
                None,
                ViewAxis::X,
                AxisView::manual(current.min + dx, current.max + dx),
            );
        }
        if let (Some(dy), Some(target)) = (dy, target)
            && dy != 0.0
        {
            let axis = match target {
                YAxis::Left => ViewAxis::Left,
                YAxis::Right => ViewAxis::Right,
            };
            let current = self.pane_axis_view(view, pane, axis);
            self.set_pane_axis_view(
                view,
                pane,
                axis,
                AxisView::manual(current.min + dy, current.max + dy),
            );
        }
        self.touch_viewport();
        Ok(CommandOutput::with_effects(
            format!(
                "panned by dx={} dy={}",
                self.format_x_delta_on(view, dx),
                dy.unwrap_or(0.0)
            ),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_fit(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axes", "view", "pane"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("fit", view)?;
        let on_ohlc = self.view_is_ohlc(view);
        let pane = self.target_pane(command, view)?;
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "fit: unexpected argument(s) `{}`; options are key=value",
                command.positional.join(" ")
            )));
        }
        let axes = match command.options.get("axes") {
            Some(value) => parse_axes_list("fit", value, on_ohlc)?,
            None => parse_axes_list("fit", "all", on_ohlc)?,
        };

        for axis in &axes {
            let range = self.pane_axis_bounds(view, pane, *axis);
            let (min, max) = range.map_or((0.0, 1.0), fit_range);
            self.set_pane_axis_view(
                view,
                pane,
                *axis,
                AxisView {
                    mode: ViewMode::Auto,
                    min,
                    max,
                },
            );
        }
        self.touch_viewport();
        let names: Vec<&str> = axes.iter().map(|axis| axis.as_str()).collect();
        Ok(CommandOutput::with_effects(
            format!("fit {}", names.join(",")),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_pin(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis", "view", "pane"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("pin", view)?;
        let on_ohlc = self.view_is_ohlc(view);
        let pane = self.target_pane(command, view)?;
        ensure_max_positional(command, 0)?;
        let axis = axis_option_for(command, on_ohlc)?.unwrap_or(ViewAxis::X);
        let current = self.pane_axis_view(view, pane, axis);
        self.set_pane_axis_view(
            view,
            pane,
            axis,
            AxisView {
                mode: ViewMode::Manual,
                min: current.min,
                max: current.max,
            },
        );
        self.touch_viewport();
        Ok(CommandOutput::with_effects(
            format!("pinned {axis} [{}, {}]", current.min, current.max),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    /// Parses an X coordinate as Unix seconds or, on a timestamp domain, an
    /// ISO-8601 datetime.
    pub(super) fn parse_x_coordinate_on(
        &self,
        view: ViewId,
        command: &str,
        raw: &str,
        what: &str,
    ) -> Result<f64, CommandError> {
        let timestamp = self.domain_key_for(view) == Some(KeyKind::Timestamp);
        if timestamp && let Some(seconds) = crate::datetime::parse_iso8601(raw) {
            return Ok(seconds);
        }
        let expected = if timestamp {
            "Unix seconds or an ISO-8601 datetime"
        } else {
            "a number"
        };
        raw.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| {
                CommandError::execution(format!(
                    "{command}: invalid {what} `{raw}`; expected {expected}"
                ))
            })
    }

    fn parse_x_delta_on(
        &self,
        view: ViewId,
        command: &str,
        raw: &str,
        what: &str,
    ) -> Result<f64, CommandError> {
        let timestamp = self.domain_key_for(view) == Some(KeyKind::Timestamp);
        if timestamp && let Some(seconds) = parse_duration(raw) {
            return Ok(seconds);
        }
        let expected = if timestamp {
            "seconds or a duration like 30m, 2h, 1d5h32m"
        } else {
            "a number"
        };
        raw.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| {
                CommandError::execution(format!(
                    "{command}: invalid {what} `{raw}`; expected {expected}"
                ))
            })
    }

    /// Formats an X coordinate as UTC ISO-8601 on a timestamp domain, else as
    /// a plain number.
    pub(super) fn format_x_on(&self, view: ViewId, value: f64) -> String {
        if self.domain_key_for(view) == Some(KeyKind::Timestamp) {
            crate::datetime::format_iso8601(value)
        } else {
            format!("{value}")
        }
    }

    fn format_x_delta_on(&self, view: ViewId, seconds: f64) -> String {
        if self.domain_key_for(view) != Some(KeyKind::Timestamp) {
            return format!("{seconds}");
        }
        let sign = if seconds < 0.0 { "-" } else { "" };
        let abs = seconds.abs();
        if abs.fract() > f64::EPSILON {
            return format!("{sign}{abs}s");
        }
        let mut remainder = abs as u64;
        let mut out = String::new();
        for (unit, scale) in [
            ("w", 604_800_u64),
            ("d", 86_400),
            ("h", 3_600),
            ("m", 60),
            ("s", 1),
        ] {
            let count = remainder / scale;
            if count > 0 {
                out.push_str(&count.to_string());
                out.push_str(unit);
                remainder %= scale;
            }
        }
        if out.is_empty() {
            out.push_str("0s");
        }
        format!("{sign}{out}")
    }

    /// Builds a logical X anchor for the target view.
    pub(super) fn anchor_x_on(&self, view: ViewId, x: f64) -> Anchor {
        match self.domain_key_for(view) {
            Some(KeyKind::Timestamp) => Anchor::Timestamp(x as i64),
            Some(KeyKind::Category) => {
                let key = if x >= 0.0 {
                    self.content(view)
                        .and_then(|content| content.data.first_series())
                        .and_then(|series| series.categories().get(x as usize))
                        .cloned()
                } else {
                    None
                };
                key.map_or_else(|| Anchor::Category(format!("{x}")), Anchor::Category)
            }
            Some(KeyKind::Number) | None => Anchor::Continuous(x),
        }
    }

    /// Focused-view X formatting.
    pub(super) fn format_x(&self, value: f64) -> String {
        if self.domain_key() == Some(KeyKind::Timestamp) {
            crate::datetime::format_iso8601(value)
        } else {
            format!("{value}")
        }
    }
}

/// Breathing room from the data bounds to the plot edges, per side.
const FIT_PADDING: f64 = 0.03;

/// Expands a degenerate range and adds breathing room, per axis.
fn fit_range(range: (f64, f64)) -> (f64, f64) {
    let (mut min, mut max) = range;
    if min == max {
        min -= 0.5;
        max += 0.5;
    }
    let pad = (max - min) * FIT_PADDING;
    (min - pad, max + pad)
}

/// Expands a degenerate data range and adds breathing room on all four sides.
pub(super) fn fitted(range: Viewport) -> Viewport {
    let (x_min, x_max) = fit_range((range.x_min, range.x_max));
    let (y_min, y_max) = fit_range((range.y_min, range.y_max));
    Viewport {
        x_min,
        x_max,
        y_min,
        y_max,
    }
}
