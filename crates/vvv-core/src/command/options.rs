// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared option and selector parsers used by the command implementations.

use std::collections::BTreeMap;

use crate::datetime::{EpochUnit, Zone};
use crate::profile::{OnError, ParsingProfile};
use crate::{AxisKind, AxisStyle, ChartStyle, Color, Dataset, Presentation, ViewAxis};

use super::syntax::{Command, CommandError};

pub(super) fn profile_from_options(
    options: &BTreeMap<String, String>,
) -> Result<ParsingProfile, CommandError> {
    let mut profile = ParsingProfile::default();
    for (key, value) in options {
        match key.as_str() {
            "delimiter" => profile.format.delimiter = Some(value.clone()),
            "header" => profile.format.header = parse_option_bool("open", "header", value)?,
            "comment" => profile.format.comment = parse_option_char("comment", value)?,
            "trim" => profile.format.trim = parse_option_bool("open", "trim", value)?,
            "datetime-column" => profile.datetime.column = Some(value.clone()),
            "datetime-format" => profile.datetime.format = Some(value.clone()),
            "zone" => {
                profile.datetime.zone = Zone::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown zone `{value}`"))
                })?;
            }
            "epoch" => {
                profile.datetime.epoch = Some(EpochUnit::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown epoch unit `{value}`"))
                })?);
            }
            "x" => profile.x.column = Some(value.clone()),
            "x-kind" => {
                profile.x.kind = Some(AxisKind::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown axis kind `{value}`"))
                })?);
            }
            "y" => profile.y = split_list(value),
            "ohlc" => {
                let columns = split_list(value);
                if columns.len() != 4 {
                    return Err(CommandError::execution(
                        "open: ohlc= needs exactly four columns (open,high,low,close)",
                    ));
                }
                profile.ohlc = columns;
            }
            "volume" => profile.volume = (!value.is_empty()).then(|| value.clone()),
            "exclude" => profile.exclude = split_list(value),
            "number-locale" => {
                profile.number_locale = (!value.is_empty()).then(|| value.clone());
            }
            "on-error" => {
                profile.on_error = OnError::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown on-error mode `{value}`"))
                })?;
            }
            other => {
                return Err(CommandError::execution(format!(
                    "open: unknown option `{other}`"
                )));
            }
        }
    }
    if profile.volume.is_some() && profile.ohlc.is_empty() {
        return Err(CommandError::execution(
            "open: volume= requires ohlc= with four columns",
        ));
    }
    if !profile.ohlc.is_empty() && !profile.y.is_empty() {
        return Err(CommandError::execution(
            "open: ohlc= cannot be combined with y=",
        ));
    }
    Ok(profile)
}

pub(super) fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

/// Data-table `hide=` value: exact column names or 1-based column numbers.
pub(super) fn resolve_hidden_columns(
    columns: &[String],
    value: &str,
) -> Result<Vec<usize>, CommandError> {
    let mut hidden = Vec::new();
    for token in value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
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

pub(super) fn parse_line_width(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|width| width.is_finite() && *width > 0.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: line-width must be a finite number > 0, got `{value}`"
            ))
        })
}

pub(super) fn parse_marker_size(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|size| size.is_finite() && *size > 0.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: marker-size must be a finite number > 0, got `{value}`"
            ))
        })
}

/// Area fill opacity: a finite number in `0..=1`.
pub(super) fn parse_fill_alpha(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|alpha| alpha.is_finite() && (0.0..=1.0).contains(alpha))
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: fill-alpha must be a finite number in 0..=1, got `{value}`"
            ))
        })
}

/// Bar slot fraction: a finite number in `0..=1` with a positive width.
pub(super) fn parse_band(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|band| band.is_finite() && *band > 0.0 && *band <= 1.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: band must be a finite number in 0..=1, got `{value}`"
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

/// Axis selector for the `axes=` chart option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AxesSelector {
    /// All axes (`x`, `left`, `right`).
    All,
    /// Horizontal X axis.
    X,
    /// Left value axis.
    Left,
    /// Right value axis.
    Right,
    /// Both value axes.
    Y,
}

impl AxesSelector {
    pub(super) fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "all" => Some(Self::All),
            "x" => Some(Self::X),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "y" => Some(Self::Y),
            _ => None,
        }
    }

    pub(super) const fn token(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::X => "x",
            Self::Left => "left",
            Self::Right => "right",
            Self::Y => "y",
        }
    }

    /// Axes that a `fit` selector targets.
    pub(super) fn view_axes(self) -> Vec<ViewAxis> {
        match self {
            Self::X => vec![ViewAxis::X],
            Self::Left => vec![ViewAxis::Left],
            Self::Right => vec![ViewAxis::Right],
            Self::Y => vec![ViewAxis::Left, ViewAxis::Right],
            Self::All => vec![ViewAxis::X, ViewAxis::Left, ViewAxis::Right],
        }
    }

    /// Axes that `axis` and `axis-line` apply to.
    pub(super) fn axis_styles(self, style: &mut ChartStyle) -> Vec<&mut AxisStyle> {
        match self {
            Self::X => vec![&mut style.x],
            Self::Left => vec![&mut style.left],
            Self::Right => vec![&mut style.right],
            Self::Y => vec![&mut style.left, &mut style.right],
            Self::All => vec![&mut style.x, &mut style.left, &mut style.right],
        }
    }

    /// Axes that `grid` applies to.
    ///
    /// The vendor draws one horizontal grid per plane from a single Y axis, so
    /// any Y selector drives both Y sides; `x` touches only the vertical grid.
    pub(super) fn grid_styles(self, style: &mut ChartStyle) -> Vec<&mut AxisStyle> {
        match self {
            Self::X => vec![&mut style.x],
            Self::Left | Self::Right | Self::Y => vec![&mut style.left, &mut style.right],
            Self::All => vec![&mut style.x, &mut style.left, &mut style.right],
        }
    }
}

/// Parses a comma-separated `axes=` value into selectors.
///
/// Each item is `all`, `x`, `left`, `right` or `y`; duplicates are allowed
/// because applying the same value twice is idempotent.
pub(super) fn parse_axes_targets(
    command: &str,
    value: &str,
) -> Result<Vec<AxesSelector>, CommandError> {
    let tokens = split_list(value);
    if tokens.is_empty() {
        return Err(CommandError::execution(format!(
            "{command}: axes= needs at least one of all, x, left, right or y"
        )));
    }
    tokens
        .iter()
        .map(|token| {
            AxesSelector::from_token(token).ok_or_else(|| {
                CommandError::execution(format!(
                    "{command}: unknown axes `{token}`; expected all, x, left, right or y"
                ))
            })
        })
        .collect()
}

/// Series target: an exact unique name wins, otherwise a 1-based series number.
pub(super) fn resolve_series_ref(
    dataset: &Dataset,
    reference: &str,
) -> Result<usize, CommandError> {
    let mut matches = dataset
        .series
        .iter()
        .enumerate()
        .filter(|(_, named)| named.name == reference);
    match (matches.next(), matches.next()) {
        (Some((index, _)), None) => return Ok(index),
        (Some(_), Some(_)) => {
            return Err(CommandError::execution(format!(
                "chart: ambiguous series `{reference}`; use a 1-based series number"
            )));
        }
        (None, _) => {}
    }
    if let Ok(number) = reference.parse::<usize>() {
        if (1..=dataset.series.len()).contains(&number) {
            return Ok(number - 1);
        }
        return Err(CommandError::execution(format!(
            "chart: series number `{reference}` is out of range 1..={}",
            dataset.series.len()
        )));
    }
    Err(CommandError::execution(format!(
        "chart: unknown series `{reference}`; use a name or a 1-based series number"
    )))
}

/// Rejects a log axis whose visible series on the prospective side have
/// non-positive values, naming the first offending series.
///
/// `updates` is the set of pending presentations, so multi-target commands
/// validate the final axis against every series that will share it.
pub(super) fn validate_log_conflicts(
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
                // OHLC prices span low..high, so every low and high must be
                // positive for a log price axis.
                if bars.low.iter().any(|&low| low <= 0.0)
                    || bars.high.iter().any(|&high| high <= 0.0)
                {
                    return Err(CommandError::execution(format!(
                        "chart: log axis needs positive prices; series `{}` has non-positive lows",
                        named.name
                    )));
                }
            } else if named.series.points().iter().any(|point| point.y <= 0.0) {
                return Err(CommandError::execution(format!(
                    "chart: log axis on the {} side needs positive values; series `{}` has non-positive Y",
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
/// unit `s`, `m`, `h`, `d` or `w`, into seconds. Segments may be fractional
/// and combined (`1d5h32m`, `-2h30m`, `1.5h`). A bare number is not a
/// duration so callers can fall back to seconds.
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

/// Rejects any option key not in `allowed`.
pub(super) fn ensure_options(command: &Command, allowed: &[&str]) -> Result<(), CommandError> {
    for key in command.options.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(CommandError::execution(format!(
                "{}: unknown option `{key}`",
                command.name
            )));
        }
    }
    Ok(())
}

/// Parses the optional `axis=` option into exactly one axis.
pub(super) fn axis_option(command: &Command) -> Result<Option<ViewAxis>, CommandError> {
    command
        .options
        .get("axis")
        .map(|value| parse_single_axis(&command.name, value))
        .transpose()
}

/// Left value axis is not rendered on OHLC datasets, so it cannot be targeted.
pub(super) fn ohlc_left_axis_error(command: &str) -> CommandError {
    CommandError::execution(format!(
        "{command}: the left value axis is not available on OHLC datasets; use axis=right"
    ))
}

/// One axis id: `x`, `left` or `right`; a comma list is rejected.
pub(super) fn parse_single_axis(command: &str, value: &str) -> Result<ViewAxis, CommandError> {
    if value.contains(',') {
        return Err(CommandError::execution(format!(
            "{command}: axis= takes exactly one axis, got `{value}`"
        )));
    }
    ViewAxis::from_token(value).ok_or_else(|| {
        CommandError::execution(format!(
            "{command}: unknown axis `{value}`; expected x, left or right"
        ))
    })
}
