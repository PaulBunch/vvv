// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Viewport navigation commands and logical X-coordinate helpers.

use crate::{Anchor, AxisView, CoreState, KeyKind, ViewAxis, ViewMode, Viewport, YAxis};

use super::options::{
    AxesSelector, axis_option, ensure_options, number_arg, ohlc_left_axis_error,
    parse_axes_targets, parse_duration, parse_single_axis, required_arg,
};
use super::syntax::{Command, CommandError, CommandOutput, Effects};

impl CoreState {
    pub(super) fn command_range(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis"])?;
        let axis = axis_option(command)?.unwrap_or(ViewAxis::X);
        if self.is_ohlc() && axis == ViewAxis::Left {
            return Err(ohlc_left_axis_error("range"));
        }
        let min_raw = required_arg(command, 0, "<min>")?;
        let max_raw = required_arg(command, 1, "<max>")?;
        let (min, max) = if axis == ViewAxis::X {
            (
                self.parse_x_coordinate("range", min_raw, "<min>")?,
                self.parse_x_coordinate("range", max_raw, "<max>")?,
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
        *self.view.axis_mut(axis) = AxisView::manual(min, max);
        self.touch_viewport();
        let range = if axis == ViewAxis::X {
            format!("[{}, {}]", self.format_x(min), self.format_x(max))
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
        ensure_options(command, &["axis"])?;
        let factor = number_arg(command, 0, "<factor>")?;
        if factor <= 0.0 {
            return Err(CommandError::execution(
                "zoom: <factor> must be greater than 0",
            ));
        }
        let axis = axis_option(command)?.unwrap_or(ViewAxis::X);
        if self.is_ohlc() && axis == ViewAxis::Left {
            return Err(ohlc_left_axis_error("zoom"));
        }
        let current = self.view.axis(axis);
        let center = (current.min + current.max) / 2.0;
        let half_span = (current.max - current.min) / factor / 2.0;
        let (min, max) = (center - half_span, center + half_span);
        *self.view.axis_mut(axis) = AxisView::manual(min, max);
        self.touch_viewport();
        let range = if axis == ViewAxis::X {
            format!("[{}, {}]", self.format_x(min), self.format_x(max))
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
        ensure_options(command, &["axis"])?;
        let dx_raw = required_arg(command, 0, "<dx>")?;
        let dx = self.parse_x_delta("pan", dx_raw, "<dx>")?;
        let dy = if command.positional.len() > 1 {
            Some(number_arg(command, 1, "[dy]")?)
        } else {
            None
        };
        let y_axis = match axis_option(command)? {
            Some(ViewAxis::Left) => Some(YAxis::Left),
            Some(ViewAxis::Right) => Some(YAxis::Right),
            Some(ViewAxis::X) => {
                return Err(CommandError::execution(
                    "pan: axis=x cannot take dy; use axis=left or axis=right",
                ));
            }
            None => None,
        };
        if self.is_ohlc() && y_axis == Some(YAxis::Left) {
            return Err(ohlc_left_axis_error("pan"));
        }
        if command.options.contains_key("axis") && dy.is_none() {
            return Err(CommandError::execution("pan: axis= requires a dy argument"));
        }
        let target = y_axis.or(dy.map(|_| YAxis::Right));
        if dx != 0.0 {
            let view = self.view.x;
            self.view.x = AxisView::manual(view.min + dx, view.max + dx);
        }
        if let (Some(dy), Some(target)) = (dy, target)
            && dy != 0.0
        {
            let axis = match target {
                YAxis::Left => ViewAxis::Left,
                YAxis::Right => ViewAxis::Right,
            };
            let view = self.view.axis(axis);
            *self.view.axis_mut(axis) = AxisView::manual(view.min + dy, view.max + dy);
        }
        self.touch_viewport();
        Ok(CommandOutput::with_effects(
            format!(
                "panned by dx={} dy={}",
                self.format_x_delta(dx),
                dy.unwrap_or(0.0)
            ),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_fit(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axes"])?;
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "fit: unexpected argument(s) `{}`; options are key=value",
                command.positional.join(" ")
            )));
        }
        let selectors = match command.options.get("axes") {
            Some(value) => parse_axes_targets("fit", value)?,
            None => vec![AxesSelector::All],
        };
        if self.is_ohlc() && selectors.contains(&AxesSelector::Left) {
            return Err(CommandError::execution(
                "fit: the left value axis is not available on OHLC datasets; use axes=all, axes=x or axes=right",
            ));
        }
        let mut axes: Vec<ViewAxis> = Vec::new();
        for selector in &selectors {
            for axis in selector.view_axes() {
                if !axes.contains(&axis) {
                    axes.push(axis);
                }
            }
        }
        if self.is_ohlc() {
            axes.retain(|axis| *axis != ViewAxis::Left);
        }

        let display = self.data.as_ref().map(|dataset| {
            (
                dataset.display_x_bounds(),
                dataset.display_y_bounds(YAxis::Left),
                dataset.display_y_bounds(YAxis::Right),
            )
        });
        for axis in &axes {
            let range = match (axis, &display) {
                (_, None) => None,
                (ViewAxis::X, Some((x, _, _))) => *x,
                (ViewAxis::Left, Some((_, left, _))) => *left,
                (ViewAxis::Right, Some((_, _, right))) => *right,
            };
            let (min, max) = range.map_or((0.0, 1.0), fit_range);
            *self.view.axis_mut(*axis) = AxisView {
                mode: ViewMode::Auto,
                min,
                max,
            };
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

    pub(super) fn command_range_mode(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis", "mode"])?;
        if !command.positional.is_empty() {
            return Err(CommandError::execution(
                "range-mode: takes no positional arguments; use axis=<id> mode=<auto|manual>",
            ));
        }
        let axis_raw = command
            .options
            .get("axis")
            .ok_or_else(|| CommandError::execution("range-mode: missing axis=<x|left|right>"))?;
        let axis = parse_single_axis("range-mode", axis_raw)?;
        if self.is_ohlc() && axis == ViewAxis::Left {
            return Err(ohlc_left_axis_error("range-mode"));
        }
        let mode_raw = command
            .options
            .get("mode")
            .ok_or_else(|| CommandError::execution("range-mode: missing mode=<auto|manual>"))?;
        let mode = ViewMode::from_token(mode_raw).ok_or_else(|| {
            CommandError::execution(format!(
                "range-mode: unknown mode `{mode_raw}`; expected auto or manual"
            ))
        })?;
        self.view.axis_mut(axis).mode = mode;
        self.touch_viewport();
        Ok(CommandOutput::with_effects(
            format!("range-mode {axis} {mode}"),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }
    /// Parses an X coordinate as Unix seconds or, on a timestamp domain, an
    /// ISO-8601 datetime.
    pub(super) fn parse_x_coordinate(
        &self,
        command: &str,
        raw: &str,
        what: &str,
    ) -> Result<f64, CommandError> {
        let timestamp = self.domain_key() == Some(KeyKind::Timestamp);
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

    /// Parses a horizontal pan delta as seconds or, on a timestamp domain, a
    /// duration such as `30m`, `2h`, `1d5h32m` or `-2h30m`.
    fn parse_x_delta(&self, command: &str, raw: &str, what: &str) -> Result<f64, CommandError> {
        let timestamp = self.domain_key() == Some(KeyKind::Timestamp);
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
    pub(super) fn format_x(&self, value: f64) -> String {
        if self.domain_key() == Some(KeyKind::Timestamp) {
            crate::datetime::format_iso8601(value)
        } else {
            format!("{value}")
        }
    }

    /// Formats an X delta (a pan distance) as a duration on a timestamp
    /// domain; a delta must not be printed as an absolute date.
    fn format_x_delta(&self, seconds: f64) -> String {
        if self.domain_key() != Some(KeyKind::Timestamp) {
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

    pub(super) fn anchor_x(&self, x: f64) -> Anchor {
        match self.domain_key() {
            Some(KeyKind::Timestamp) => Anchor::Timestamp(x as i64),
            Some(KeyKind::Category) => {
                let key = if x >= 0.0 {
                    self.series()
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
