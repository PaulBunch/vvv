// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Viewport navigation commands and logical X-coordinate helpers.

use crate::focus::ViewId;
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

    /// Whether the target view holds OHLC bars.
    #[must_use]
    pub fn view_is_ohlc(&self, view: ViewId) -> bool {
        self.content(view)
            .is_some_and(|content| content.data.has_bars())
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
        ensure_options(command, &["axis", "view"])?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);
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
        if let Some(content) = self.content_mut(view) {
            *content.view.axis_mut(axis) = AxisView::manual(min, max);
        }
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
        ensure_options(command, &["axis", "view"])?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);
        ensure_max_positional(command, 1)?;
        let factor = number_arg(command, 0, "<factor>")?;
        if factor <= 0.0 {
            return Err(CommandError::execution(
                "zoom: <factor> must be greater than 0",
            ));
        }
        let axis = axis_option_for(command, on_ohlc)?.unwrap_or(ViewAxis::X);
        let current = self
            .content(view)
            .map_or_else(AxisView::auto, |content| content.view.axis(axis));
        let center = (current.min + current.max) / 2.0;
        let half_span = (current.max - current.min) / factor / 2.0;
        let (min, max) = (center - half_span, center + half_span);
        if let Some(content) = self.content_mut(view) {
            *content.view.axis_mut(axis) = AxisView::manual(min, max);
        }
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
        ensure_options(command, &["axis", "view"])?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);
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
        if let Some(content) = self.content_mut(view) {
            if dx != 0.0 {
                let x = content.view.x;
                content.view.x = AxisView::manual(x.min + dx, x.max + dx);
            }
            if let (Some(dy), Some(target)) = (dy, target)
                && dy != 0.0
            {
                let axis = match target {
                    YAxis::Left => ViewAxis::Left,
                    YAxis::Right => ViewAxis::Right,
                };
                let current = content.view.axis(axis);
                *content.view.axis_mut(axis) = AxisView::manual(current.min + dy, current.max + dy);
            }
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
        ensure_options(command, &["axes", "view"])?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);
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

        let display = self.content(view).map(|content| {
            (
                content.data.display_x_bounds(),
                content.data.display_y_bounds(YAxis::Left),
                content.data.display_y_bounds(YAxis::Right),
            )
        });
        if let Some(content) = self.content_mut(view) {
            for axis in &axes {
                let range = match (axis, &display) {
                    (_, None) => None,
                    (ViewAxis::X, Some((x, _, _))) => *x,
                    (ViewAxis::Left, Some((_, left, _))) => *left,
                    (ViewAxis::Right, Some((_, _, right))) => *right,
                };
                let (min, max) = range.map_or((0.0, 1.0), fit_range);
                *content.view.axis_mut(*axis) = AxisView {
                    mode: ViewMode::Auto,
                    min,
                    max,
                };
            }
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
        ensure_options(command, &["axis", "view"])?;
        let view = self.target_view(command)?;
        let on_ohlc = self.view_is_ohlc(view);
        ensure_max_positional(command, 0)?;
        let axis = axis_option_for(command, on_ohlc)?.unwrap_or(ViewAxis::X);
        let current = self
            .content(view)
            .map_or_else(AxisView::auto, |content| content.view.axis(axis));
        if let Some(content) = self.content_mut(view) {
            *content.view.axis_mut(axis) = AxisView {
                mode: ViewMode::Manual,
                min: current.min,
                max: current.max,
            };
        }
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
