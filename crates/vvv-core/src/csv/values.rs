// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Cell value parsing: numbers with an optional numeric locale, and datetimes.

use crate::datetime;
use crate::profile::ParsingProfile;

use super::error::{CsvError, RowError, parse_error, truncate_value};
use super::layout::row_error;

pub(super) fn parse_number(
    raw: &str,
    line: usize,
    column: usize,
    axis: &str,
) -> Result<f64, CsvError> {
    if raw.is_empty() {
        return Err(parse_error(line, column, "", format!("empty {axis} value")));
    }
    let value: f64 = raw.parse().map_err(|_| {
        parse_error(
            line,
            column,
            truncate_value(raw),
            format!("invalid {axis} value"),
        )
    })?;
    if !value.is_finite() {
        return Err(parse_error(
            line,
            column,
            truncate_value(raw),
            format!("non-finite {axis} value"),
        ));
    }
    Ok(value)
}

pub(super) fn parse_datetime(
    raw: &str,
    profile: &ParsingProfile,
    line: usize,
    index: usize,
) -> Result<f64, RowError> {
    datetime::parse(
        raw,
        profile.datetime.format.as_deref(),
        profile.datetime.zone,
        profile.datetime.epoch,
    )
    .ok_or_else(|| row_error(line, index, raw, "invalid timestamp"))
}

pub(super) fn parse_number_at(
    raw: &str,
    locale: Option<&str>,
    line: usize,
    index: usize,
) -> Result<f64, RowError> {
    if raw.is_empty() {
        return Err(row_error(line, index, raw, "empty value"));
    }
    let normalized = normalize_number(raw, locale);
    let value: f64 = normalized
        .parse()
        .map_err(|_| row_error(line, index, raw, "invalid number"))?;
    if !value.is_finite() {
        return Err(row_error(line, index, raw, "non-finite number"));
    }
    Ok(value)
}

/// Normalizes a numeric cell for an explicit locale.
///
/// Without a locale the cell must already use `.` as the decimal separator.
/// With a locale, whitespace is dropped; a comma-decimal locale also treats
/// `.` as a thousands separator and converts `,` to `.`, while a dot-decimal
/// locale drops `,` thousands separators. Grouping is only stripped when it
/// forms valid 3-digit groups; otherwise the cell is left alone and fails to
/// parse instead of being silently concatenated.
fn normalize_number(raw: &str, locale: Option<&str>) -> String {
    let Some(locale) = locale else {
        return raw.to_string();
    };
    let compact: String = raw
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '\u{a0}')
        .collect();
    if decimal_separator(locale) == Some(',') {
        if compact.contains(',') && compact.contains('.') {
            strip_grouping(&compact, '.', ',').unwrap_or(compact)
        } else {
            compact.replace(',', ".")
        }
    } else if compact.contains(',') {
        strip_grouping(&compact, ',', '.').unwrap_or(compact)
    } else {
        compact
    }
}

/// Strips `grouping` from the integer part when it forms valid 3-digit groups,
/// keeping `decimal` as the only fraction separator.
fn strip_grouping(value: &str, grouping: char, decimal: char) -> Option<String> {
    let (integer, fraction) = match value.split_once(decimal) {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (value, None),
    };
    if fraction.is_some_and(|fraction| fraction.contains([grouping, decimal])) {
        return None;
    }
    if !has_valid_grouping(integer, grouping) {
        return None;
    }
    let integer = integer.replace(grouping, "");
    Some(match fraction {
        Some(fraction) => format!("{integer}.{fraction}"),
        None => integer,
    })
}

/// Whether `integer` has a sign, a 1-3 digit first group and 3-digit groups.
fn has_valid_grouping(integer: &str, separator: char) -> bool {
    let digits = integer.strip_prefix(['-', '+']).unwrap_or(integer);
    let mut groups = digits.split(separator);
    let Some(first) = groups.next() else {
        return false;
    };
    if first.is_empty() || first.len() > 3 || !first.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let mut grouped = false;
    for group in groups {
        grouped = true;
        if group.len() != 3 || !group.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
    }
    grouped
}

/// Decimal separator for a BCP-47 locale: `Some(',')` for the curated
/// comma-decimal languages below, `None` for the `.` default.
///
/// Curated subset of CLDR, not a full locale database.
fn decimal_separator(locale: &str) -> Option<char> {
    const COMMA_DECIMAL: [&str; 25] = [
        "ru", "de", "fr", "es", "pt", "it", "nl", "pl", "cs", "sk", "hu", "ro", "bg", "uk", "be",
        "sr", "hr", "sl", "tr", "id", "vi", "da", "no", "sv", "fi",
    ];
    let language = locale.split(['-', '_']).next().map(str::to_ascii_lowercase);
    let comma = language.is_some_and(|language| COMMA_DECIMAL.contains(&language.as_str()));
    comma.then_some(',')
}
