// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared option and selector parsers used by the command implementations.

use std::collections::BTreeMap;

use crate::datetime::{EpochUnit, Zone};
use crate::profile::{OnError, ParsingProfile};
use crate::{AxisKind, ChartStyle, Color, Dataset, Presentation, ViewAxis, VolumeMode};

use super::syntax::{Command, CommandError};

/// Reserved selector keys; a command that does not list one rejects it clearly.
const RESERVED_SELECTORS: &[&str] = &[
    "view", "pane", "axis", "axes", "series", "dataset", "group", "panel",
];

/// Parses inline parsing/mapping options into a profile recipe.
pub(super) fn profile_from_options(
    command: &str,
    options: &BTreeMap<String, String>,
) -> Result<ParsingProfile, CommandError> {
    let mut profile = ParsingProfile::default();
    for (key, value) in options {
        match key.as_str() {
            "delimiter" => profile.parsing.format.delimiter = Some(value.clone()),
            "header" => {
                profile.parsing.format.header = parse_option_bool(command, "header", value)?;
            }
            "comment" => profile.parsing.format.comment = parse_option_char("comment", value)?,
            "trim" => profile.parsing.format.trim = parse_option_bool(command, "trim", value)?,
            "datetime-column" => profile.mapping.datetime_column = Some(value.clone()),
            "datetime-format" => profile.parsing.datetime.format = Some(value.clone()),
            "zone" => {
                profile.parsing.datetime.zone = Zone::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("{command}: unknown zone `{value}`"))
                })?;
            }
            "epoch" => {
                profile.parsing.datetime.epoch =
                    Some(EpochUnit::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!("{command}: unknown epoch unit `{value}`"))
                    })?);
            }
            "x" => profile.mapping.x.column = Some(value.clone()),
            "x-kind" => {
                profile.mapping.x.kind = Some(AxisKind::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("{command}: unknown axis kind `{value}`"))
                })?);
            }
            "y" => profile.mapping.y = split_strict_list(command, "y", value)?,
            "ohlc" => {
                let columns = split_strict_list(command, "ohlc", value)?;
                if columns.len() != 4 {
                    return Err(CommandError::execution(format!(
                        "{command}: ohlc= needs exactly four columns (open,high,low,close)"
                    )));
                }
                profile.mapping.ohlc = columns;
            }
            "volume" => profile.mapping.volume = (!value.is_empty()).then(|| value.clone()),
            "exclude" => profile.mapping.exclude = split_strict_list(command, "exclude", value)?,
            "number-locale" => {
                profile.parsing.number_locale = (!value.is_empty()).then(|| value.clone());
            }
            "on-error" => {
                profile.parsing.on_error = OnError::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("{command}: unknown on-error mode `{value}`"))
                })?;
            }
            other => {
                return Err(CommandError::execution(format!(
                    "{command}: unknown option `{other}`"
                )));
            }
        }
    }
    if profile.mapping.volume.is_some() && profile.mapping.ohlc.is_empty() {
        return Err(CommandError::execution(format!(
            "{command}: volume= requires ohlc= with four columns"
        )));
    }
    if !profile.mapping.ohlc.is_empty() && !profile.mapping.y.is_empty() {
        return Err(CommandError::execution(format!(
            "{command}: ohlc= cannot be combined with y="
        )));
    }
    Ok(profile)
}

/// Comma-separated list; an empty value or empty item is rejected.
pub(super) fn split_strict_list(
    command: &str,
    key: &str,
    value: &str,
) -> Result<Vec<String>, CommandError> {
    if value.trim().is_empty() {
        return Err(CommandError::execution(format!(
            "{command}: {key}= needs at least one item"
        )));
    }
    let mut items = Vec::new();
    for raw in value.split(',') {
        let item = raw.trim();
        if item.is_empty() {
            return Err(CommandError::execution(format!(
                "{command}: {key}= has an empty list item"
            )));
        }
        items.push(item.to_string());
    }
    Ok(items)
}

/// Data-table `hide=` value: exact column names or 1-based column numbers.
///
/// An empty value means "show all columns".
pub(super) fn resolve_hidden_columns(
    columns: &[String],
    value: &str,
) -> Result<Vec<usize>, CommandError> {
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut hidden = Vec::new();
    for raw in value.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            return Err(CommandError::execution(
                "table: hide= has an empty column item".to_string(),
            ));
        }
        let index = crate::csv::resolve_column_ref(token, Some(columns), columns.len())
            .map_err(|message| CommandError::execution(format!("table: {message}")))?;
        hidden.push(index);
    }
    hidden.sort_unstable();
    hidden.dedup();
    Ok(hidden)
}

pub(super) fn parse_option_bool(
    command: &str,
    key: &str,
    value: &str,
) -> Result<bool, CommandError> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err(CommandError::execution(format!(
            "{command}: {key} must be true or false, got `{value}`"
        ))),
    }
}

/// Tri-state chart option: `auto` is `None`, otherwise the boolean synonyms.
pub(super) fn parse_option_tristate(
    command: &str,
    key: &str,
    value: &str,
) -> Result<Option<bool>, CommandError> {
    match value.to_ascii_lowercase().as_str() {
        "auto" => Ok(None),
        "true" | "1" | "yes" => Ok(Some(true)),
        "false" | "0" | "no" => Ok(Some(false)),
        _ => Err(CommandError::execution(format!(
            "{command}: {key} must be true, false or auto, got `{value}`"
        ))),
    }
}

pub(super) fn parse_line_width(command: &str, value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|width| width.is_finite() && *width > 0.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: line-width must be a finite number > 0, got `{value}`"
            ))
        })
}

pub(super) fn parse_marker_size(command: &str, value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|size| size.is_finite() && *size > 0.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: marker-size must be a finite number > 0, got `{value}`"
            ))
        })
}

/// Area fill opacity: a finite number in `0..=1`.
pub(super) fn parse_fill_alpha(command: &str, value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|alpha| alpha.is_finite() && (0.0..=1.0).contains(alpha))
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: fill-alpha must be a finite number in 0..=1, got `{value}`"
            ))
        })
}

/// Bar slot fraction: a finite number in `0..=1` with a positive width.
pub(super) fn parse_band(command: &str, value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|band| band.is_finite() && *band > 0.0 && *band <= 1.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: band must be a finite number in 0..=1, got `{value}`"
            ))
        })
}

/// Parses `volume=`: `overlay`, `pane`, `off` or boolean synonyms.
pub(super) fn parse_volume_mode(command: &str, value: &str) -> Result<VolumeMode, CommandError> {
    match value.to_ascii_lowercase().as_str() {
        "overlay" | "true" | "1" | "yes" => Ok(VolumeMode::Overlay),
        "pane" => Ok(VolumeMode::Pane),
        "off" | "false" | "0" | "no" => Ok(VolumeMode::Off),
        _ => Err(CommandError::execution(format!(
            "{command}: volume must be overlay, pane, off or a boolean, got `{value}`"
        ))),
    }
}

/// Ratio in the open interval `(0, 1)` for panes and view layout shares.
///
/// The vendor lays panes out by any finite positive stretch factor, so a
/// fraction in `(0, 1)` maps directly to a valid stretch pair
/// (`fraction`, `1 - fraction`); the GUI enforces pixel minimums from the
/// host-reported extents.
pub(super) fn parse_ratio(command: &str, key: &str, value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|ratio| crate::clamp::valid_share(*ratio))
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: {key} must be a finite number in 0..1 (exclusive), got `{value}`"
            ))
        })
}

/// Overlay ratio in the half-open interval `(0, 1]`.
pub(super) fn parse_overlay_ratio(
    command: &str,
    key: &str,
    value: &str,
) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|ratio| crate::clamp::valid_overlay_share(*ratio))
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: {key} must be a finite number in 0..=1 (excluding 0), got `{value}`"
            ))
        })
}

/// A finite number option.
pub(super) fn parse_finite_number(
    command: &str,
    key: &str,
    value: &str,
) -> Result<f64, CommandError> {
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: {key} must be a finite number, got `{value}`"
            ))
        })
}

pub(super) fn tri_state_label(value: Option<bool>) -> &'static str {
    match value {
        None => "auto",
        Some(true) => "on",
        Some(false) => "off",
    }
}

/// One axis token in the symmetric naming model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AxisToken {
    Bottom,
    Top,
    Left,
    Right,
    X,
    Y,
    All,
}

impl AxisToken {
    fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "bottom" => Some(Self::Bottom),
            "top" => Some(Self::Top),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

fn parse_axis_token(command: &str, value: &str) -> Result<AxisToken, CommandError> {
    if value.contains(',') {
        return Err(CommandError::execution(format!(
            "{command}: axis= takes exactly one axis, got `{value}`"
        )));
    }
    let token = value.trim();
    AxisToken::from_token(token).ok_or_else(|| {
        CommandError::execution(format!(
            "{command}: unknown axis `{token}`; expected bottom, top, left, right, x, y or all"
        ))
    })
}

fn expand_axis_token(
    command: &str,
    token: AxisToken,
    on_ohlc: bool,
    axes_left_error: bool,
) -> Result<Vec<ViewAxis>, CommandError> {
    let left_error = if axes_left_error {
        CommandError::execution(format!(
            "{command}: the left value axis is not available on OHLC datasets; use axes=all, axes=x or axes=right"
        ))
    } else {
        ohlc_left_axis_error(command)
    };
    match token {
        AxisToken::Bottom | AxisToken::X => Ok(vec![ViewAxis::X]),
        AxisToken::Top => Err(CommandError::execution(format!(
            "{command}: no axis on the top side"
        ))),
        AxisToken::Left => {
            if on_ohlc {
                Err(left_error)
            } else {
                Ok(vec![ViewAxis::Left])
            }
        }
        AxisToken::Right => Ok(vec![ViewAxis::Right]),
        AxisToken::Y => {
            if on_ohlc {
                Ok(vec![ViewAxis::Right])
            } else {
                Ok(vec![ViewAxis::Left, ViewAxis::Right])
            }
        }
        AxisToken::All => {
            if on_ohlc {
                Ok(vec![ViewAxis::X, ViewAxis::Right])
            } else {
                Ok(vec![ViewAxis::X, ViewAxis::Left, ViewAxis::Right])
            }
        }
    }
}

/// Resolves `axis=` to exactly one existing axis of the target view.
pub(super) fn parse_single_axis(
    command: &str,
    value: &str,
    on_ohlc: bool,
) -> Result<ViewAxis, CommandError> {
    let token = parse_axis_token(command, value)?;
    let axes = expand_axis_token(command, token, on_ohlc, false)?;
    match axes.as_slice() {
        [axis] => Ok(*axis),
        _ => Err(CommandError::execution(format!(
            "{command}: axis={value} matches multiple axes; use a concrete side or axes="
        ))),
    }
}

/// Parses the optional `axis=` option for one-axis viewport commands.
pub(super) fn axis_option_for(
    command: &Command,
    on_ohlc: bool,
) -> Result<Option<ViewAxis>, CommandError> {
    command
        .options
        .get("axis")
        .map(|value| parse_single_axis(&command.name, value, on_ohlc))
        .transpose()
}

/// Resolves `axes=` (a comma list of sides and groups) to existing axes,
/// deduplicated in first-occurrence order.
pub(super) fn parse_axes_list(
    command: &str,
    value: &str,
    on_ohlc: bool,
) -> Result<Vec<ViewAxis>, CommandError> {
    let tokens = split_strict_list(command, "axes", value)?;
    let mut axes = Vec::new();
    for token in tokens {
        let parsed = AxisToken::from_token(&token).ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: unknown axis `{token}`; expected bottom, top, left, right, x, y or all"
            ))
        })?;
        for axis in expand_axis_token(command, parsed, on_ohlc, true)? {
            if !axes.contains(&axis) {
                axes.push(axis);
            }
        }
    }
    Ok(axes)
}

/// Horizontal axis for `vline`/`zone`: only `x` or `bottom`.
pub(super) fn horizontal_axis_option(command: &Command) -> Result<ViewAxis, CommandError> {
    let Some(value) = command.options.get("axis") else {
        return Ok(ViewAxis::X);
    };
    let token = parse_axis_token(&command.name, value)?;
    match token {
        AxisToken::Bottom | AxisToken::X => Ok(ViewAxis::X),
        _ => Err(CommandError::execution(format!(
            "{}: axis must be x or bottom; {} marks the horizontal axis",
            command.name, command.name
        ))),
    }
}

/// Value axis for `hline`: `left`, `right` or a single-axis `y` group.
pub(super) fn value_axis_option(
    command: &Command,
    on_ohlc: bool,
) -> Result<crate::YAxis, CommandError> {
    let Some(value) = command.options.get("axis") else {
        return Ok(crate::YAxis::Right);
    };
    let token = parse_axis_token(&command.name, value)?;
    match token {
        AxisToken::Left => {
            if on_ohlc {
                Err(ohlc_left_axis_error(&command.name))
            } else {
                Ok(crate::YAxis::Left)
            }
        }
        AxisToken::Right => Ok(crate::YAxis::Right),
        AxisToken::Y => {
            if on_ohlc {
                Ok(crate::YAxis::Right)
            } else {
                Err(CommandError::execution(format!(
                    "{}: axis=y matches multiple axes; use axis=left or axis=right",
                    command.name
                )))
            }
        }
        AxisToken::Bottom | AxisToken::X | AxisToken::Top | AxisToken::All => {
            Err(CommandError::execution(format!(
                "{}: axis must be left or right; {} marks a value axis",
                command.name, command.name
            )))
        }
    }
}

/// Rejects a log axis whose visible series on the prospective side have
/// non-positive values, naming the first offending series.
pub(super) fn validate_log_conflicts(
    command: &str,
    dataset: &Dataset,
    updates: &[(usize, Presentation, String)],
) -> Result<(), CommandError> {
    for (_, prospective, _) in updates {
        if !prospective.log {
            continue;
        }
        let side = prospective.y_axis;
        for (index, named) in dataset.series.iter().enumerate() {
            let presentation = updates
                .iter()
                .find(|(target, _, _)| *target == index)
                .map(|(_, pending, _)| pending)
                .unwrap_or(&named.presentation);
            if !presentation.visible || presentation.y_axis != side {
                continue;
            }
            if let Some(bars) = named.series.bars() {
                if bars.low.iter().any(|&low| low <= 0.0)
                    || bars.high.iter().any(|&high| high <= 0.0)
                {
                    return Err(CommandError::execution(format!(
                        "{command}: log axis needs positive prices; series `{}` has non-positive lows",
                        named.name
                    )));
                }
            } else if named.series.points().iter().any(|point| point.y <= 0.0) {
                return Err(CommandError::execution(format!(
                    "{command}: log axis on the {} side needs positive values; series `{}` has non-positive Y",
                    side.as_str(),
                    named.name
                )));
            }
        }
    }
    Ok(())
}

/// One channel of the `chart color=<up>[,<down>]` update.
#[derive(Debug, Clone, Copy)]
pub(super) enum ColorUpdate {
    /// Leave the current color untouched.
    Unchanged,
    /// Return to the theme/palette default.
    Clear,
    /// Set an explicit color.
    Set(Color),
}

/// Parses `#up`, `#up,#down`, an empty value (clear both) or an empty side
/// in a pair (leave that side unchanged).
pub(super) fn parse_color_option(
    command: &str,
    value: &str,
) -> Result<(ColorUpdate, ColorUpdate), CommandError> {
    if value.trim().is_empty() {
        return Ok((ColorUpdate::Clear, ColorUpdate::Clear));
    }
    let parse = |raw: &str| -> Result<ColorUpdate, CommandError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Ok(ColorUpdate::Unchanged);
        }
        Color::from_token(raw).map(ColorUpdate::Set).ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: unknown color `{raw}`; expected #rrggbb"
            ))
        })
    };

    if !value.contains(',') {
        return Ok((parse(value)?, ColorUpdate::Unchanged));
    }

    let mut parts = value.split(',');
    let up = parts.next().unwrap_or_default();
    let down = parts.next().unwrap_or_default();
    if parts.next().is_some() {
        return Err(CommandError::execution(format!(
            "{command}: color= takes at most two colors (up,down)"
        )));
    }
    Ok((parse(up)?, parse(down)?))
}

/// Parses `[+-]<segment>...` where each segment is `<number><unit>` with
/// unit `s`, `m`, `h`, `d` or `w`, into seconds.
pub(super) fn parse_duration(raw: &str) -> Option<f64> {
    let (sign, body) = match raw.as_bytes().first().copied()? {
        b'+' => (1.0, &raw[1..]),
        b'-' => (-1.0, &raw[1..]),
        _ => (1.0, raw),
    };
    if body.is_empty() {
        return None;
    }
    let mut total = 0.0;
    let mut rest = body;
    while !rest.is_empty() {
        let number_end = rest
            .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
            .unwrap_or(rest.len());
        if number_end == 0 {
            return None;
        }
        let number = rest[..number_end].parse::<f64>().ok()?;
        if !number.is_finite() {
            return None;
        }
        rest = &rest[number_end..];
        let unit = rest.chars().next()?;
        let scale = match unit.to_ascii_lowercase() {
            's' => 1.0,
            'm' => 60.0,
            'h' => 3_600.0,
            'd' => 86_400.0,
            'w' => 604_800.0,
            _ => return None,
        };
        total += number * scale;
        rest = &rest[unit.len_utf8()..];
    }
    Some(sign * total)
}

fn parse_option_char(key: &str, value: &str) -> Result<Option<char>, CommandError> {
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (None, _) => Ok(None),
        (Some(ch), None) => Ok(Some(ch)),
        _ => Err(CommandError::execution(format!(
            "open: {key} must be one character, got `{value}`"
        ))),
    }
}

pub(super) fn required_arg<'a>(
    command: &'a Command,
    index: usize,
    what: &str,
) -> Result<&'a str, CommandError> {
    command
        .positional
        .get(index)
        .map(String::as_str)
        .ok_or_else(|| CommandError::execution(format!("{}: missing {what}", command.name)))
}

pub(super) fn number_arg(command: &Command, index: usize, what: &str) -> Result<f64, CommandError> {
    let raw = required_arg(command, index, what)?;
    let value = raw.parse::<f64>().map_err(|_| {
        CommandError::execution(format!("{}: invalid {what} `{raw}`", command.name))
    })?;
    if !value.is_finite() {
        return Err(CommandError::execution(format!(
            "{}: {what} must be finite",
            command.name
        )));
    }
    Ok(value)
}

pub(super) fn label_option(command: &Command) -> Option<String> {
    command.options.get("label").cloned()
}

/// Rejects unexpected positional arguments beyond `max`.
pub(super) fn ensure_max_positional(command: &Command, max: usize) -> Result<(), CommandError> {
    if command.positional.len() > max {
        return Err(CommandError::execution(format!(
            "{}: unexpected argument(s) `{}`",
            command.name,
            command.positional[max..].join(" ")
        )));
    }
    Ok(())
}

/// Shared `confirm=true` policy for destructive commands.
///
/// A missing key asks for confirmation; an explicit non-true value is a
/// validation error. Validation of the command itself runs before this helper.
pub(super) fn ensure_confirmed(command: &Command) -> Result<(), CommandError> {
    if let Some(value) = command.options.get("confirm") {
        if parse_option_bool(&command.name, "confirm", value)? {
            return Ok(());
        }
        return Err(CommandError::execution(format!(
            "{}: confirm must be true; repeat with confirm=true",
            command.name
        )));
    }
    Err(CommandError::confirmation_required(format!(
        "{}: destructive command; repeat with confirm=true",
        command.name
    )))
}

/// Rejects any option key not in `allowed`.
pub(super) fn ensure_options(command: &Command, allowed: &[&str]) -> Result<(), CommandError> {
    for key in command.options.keys() {
        if !allowed.contains(&key.as_str()) {
            if RESERVED_SELECTORS.contains(&key.as_str()) {
                return Err(CommandError::execution(format!(
                    "{}: selector `{key}=` is not supported by this command",
                    command.name
                )));
            }
            return Err(CommandError::execution(format!(
                "{}: unknown option `{key}`",
                command.name
            )));
        }
    }
    Ok(())
}

/// Left value axis is not rendered on OHLC datasets, so it cannot be targeted.
pub(super) fn ohlc_left_axis_error(command: &str) -> CommandError {
    CommandError::execution(format!(
        "{command}: the left value axis is not available on OHLC datasets; use axis=right"
    ))
}

/// Applies one axis key to a single [`crate::AxisStyle`].
pub(super) fn apply_axis_style(style: &mut crate::AxisStyle, key: ChartKey, value: Option<bool>) {
    match key {
        ChartKey::Visible => style.visible = value,
        ChartKey::Line => style.line_visible = value,
        ChartKey::Grid => style.grid = value,
    }
}

/// Applies one axis key to a chart-style axis set.
pub(super) fn apply_chart_axis_style(
    style: &mut ChartStyle,
    axes: &[ViewAxis],
    key: ChartKey,
    value: Option<bool>,
) {
    for axis in axes {
        match key {
            ChartKey::Visible | ChartKey::Line => {
                let slot = match axis {
                    ViewAxis::X => &mut style.x,
                    ViewAxis::Left => &mut style.left,
                    ViewAxis::Right => &mut style.right,
                };
                apply_axis_style(slot, key, value);
            }
            ChartKey::Grid => match axis {
                ViewAxis::X => style.x.grid = value,
                // The vendor draws one horizontal grid per plane from a single
                // Y axis, so any Y side drives both stored Y slots.
                ViewAxis::Left | ViewAxis::Right => {
                    style.left.grid = value;
                    style.right.grid = value;
                }
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChartKey {
    Visible,
    Line,
    Grid,
}
