// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Datetime parsing for CSV parsing profiles.
//!
//! Converts a datetime cell into Unix seconds (UTC, `f64`) from one of three
//! sources: an explicit format template, an epoch value, or the built-in
//! ISO-8601 auto-detect. This is the hand-rolled replacement for a
//! `chrono`/`time` dependency, scoped to the formats market and time-series
//! data actually use.
//!
//! shortcut: `zone` is UTC or a fixed offset only; IANA names and `local`
//! (which need the host timezone database) are deferred until a concrete need.

use std::fmt;

/// Fixed time zone applied when a value carries no explicit offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zone {
    /// UTC; no adjustment.
    #[default]
    Utc,
    /// Fixed offset east of UTC, in seconds (`+03:00` == `10_800`).
    Offset(i32),
}

impl Zone {
    /// Stable textual form: `UTC` or `+HH:MM` / `-HH:MM`.
    #[must_use]
    pub fn to_token(self) -> String {
        match self {
            Self::Utc => "UTC".to_string(),
            Self::Offset(seconds) => {
                let sign = if seconds < 0 { '-' } else { '+' };
                let abs = seconds.unsigned_abs();
                let hours = abs / 3600;
                let minutes = (abs % 3600) / 60;
                format!("{sign}{hours:02}:{minutes:02}")
            }
        }
    }

    /// Parses `UTC`, `Z`, `+HH`, `+HHMM`, `+HH:MM`, or `-HH[:MM]`.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        if token.eq_ignore_ascii_case("utc") || token.eq_ignore_ascii_case("z") {
            return Some(Self::Utc);
        }
        parse_offset(token).map(Self::Offset)
    }
}

impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_token())
    }
}

/// Unit for an epoch timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpochUnit {
    /// Seconds since the Unix epoch.
    Seconds,
    /// Milliseconds since the Unix epoch.
    Millis,
}

impl EpochUnit {
    /// Stable token used by profile/session files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Seconds => "seconds",
            Self::Millis => "millis",
        }
    }

    /// Parses the token produced by [`EpochUnit::as_str`] (plus `s`/`ms`).
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "seconds" | "s" => Some(Self::Seconds),
            "millis" | "ms" => Some(Self::Millis),
            _ => None,
        }
    }
}

impl fmt::Display for EpochUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parses a datetime cell into Unix seconds (UTC).
///
/// `epoch` takes precedence; otherwise an explicit non-empty `format` template
/// is used, and finally the built-in ISO-8601 auto-detect.
#[must_use]
pub fn parse(
    value: &str,
    format: Option<&str>,
    zone: Zone,
    epoch: Option<EpochUnit>,
) -> Option<f64> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(unit) = epoch {
        return parse_epoch(value, unit);
    }
    match format {
        Some(template) if !template.is_empty() => parse_template(value, template, zone),
        _ => parse_iso(value),
    }
}

/// Parses `+HH`, `+HHMM`, `+HH:MM` and signed equivalents into offset seconds.
fn parse_offset(token: &str) -> Option<i32> {
    let (sign, body) = match token.as_bytes().first().copied()? {
        b'+' => (1_i32, &token[1..]),
        b'-' => (-1_i32, &token[1..]),
        _ => (1_i32, token),
    };
    let (hours, minutes) = match body.split_once(':') {
        Some((hours, minutes)) => (hours.parse::<i32>().ok()?, minutes.parse::<i32>().ok()?),
        None if body.len() == 4 => {
            let packed = body.parse::<i32>().ok()?;
            (packed / 100, packed % 100)
        }
        None => (body.parse::<i32>().ok()?, 0),
    };
    if minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3600 + minutes * 60))
}

fn parse_epoch(value: &str, unit: EpochUnit) -> Option<f64> {
    let raw = value.parse::<f64>().ok()?;
    if !raw.is_finite() {
        return None;
    }
    Some(match unit {
        EpochUnit::Seconds => raw,
        EpochUnit::Millis => raw / 1000.0,
    })
}

fn parse_template(value: &str, template: &str, zone: Zone) -> Option<f64> {
    let (year, month, day, hour, minute, second, fraction) = scan(value, template)?;
    let mut seconds = days_from_civil(year, month, day) as f64 * 86_400.0
        + f64::from(hour) * 3600.0
        + f64::from(minute) * 60.0
        + f64::from(second)
        + fraction;
    // A time in an east-of-UTC zone is earlier in UTC.
    seconds -= match zone {
        Zone::Utc => 0.0,
        Zone::Offset(offset) => offset as f64,
    };
    Some(seconds)
}

/// Walks `template` and `value` in lockstep, returning the decoded fields.
#[allow(clippy::type_complexity)]
fn scan(value: &str, template: &str) -> Option<(i32, u32, u32, u32, u32, u32, f64)> {
    let value = value.as_bytes();
    let template = template.as_bytes();
    let mut vi = 0;
    let mut ti = 0;
    let (mut year, mut month, mut day) = (None, None, None);
    let (mut hour, mut minute, mut second) = (None, None, None);
    let mut fraction = 0.0_f64;

    while ti < template.len() {
        if template[ti] == b'%' {
            ti += 1;
            match *template.get(ti)? {
                b'Y' => year = Some(read_digits(value, &mut vi, 4)? as i32),
                b'm' => month = Some(read_digits(value, &mut vi, 2)? as u32),
                b'd' => day = Some(read_digits(value, &mut vi, 2)? as u32),
                b'H' => hour = Some(read_digits(value, &mut vi, 2)? as u32),
                b'M' => minute = Some(read_digits(value, &mut vi, 2)? as u32),
                b'S' => second = Some(read_digits(value, &mut vi, 2)? as u32),
                b'f' => fraction = read_fraction(value, &mut vi)?,
                _ => return None,
            }
            ti += 1;
        } else if template[ti] == b' ' {
            // A space in the template matches any run of whitespace.
            while vi < value.len() && value[vi].is_ascii_whitespace() {
                vi += 1;
            }
            ti += 1;
        } else {
            if vi >= value.len() || value[vi] != template[ti] {
                return None;
            }
            vi += 1;
            ti += 1;
        }
    }

    if vi != value.len() {
        return None;
    }

    let year = year?;
    let month = month?;
    let day = day?;
    let hour = hour.unwrap_or(0);
    let minute = minute.unwrap_or(0);
    let second = second.unwrap_or(0);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    Some((year, month, day, hour, minute, second, fraction))
}

/// Reads 1..=max ASCII digits, advancing `index`, as a `u64`.
fn read_digits(bytes: &[u8], index: &mut usize, max: usize) -> Option<u64> {
    let mut value: u64 = 0;
    let mut count = 0;
    while *index < bytes.len() && count < max {
        let byte = bytes[*index];
        if !byte.is_ascii_digit() {
            break;
        }
        value = value * 10 + u64::from(byte - b'0');
        *index += 1;
        count += 1;
    }
    (count > 0).then_some(value)
}

/// Reads 1+ digits as a fraction in `[0, 1)`.
fn read_fraction(bytes: &[u8], index: &mut usize) -> Option<f64> {
    let start = *index;
    let mut count = 0;
    while *index < bytes.len() && bytes[*index].is_ascii_digit() {
        *index += 1;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let numerator = std::str::from_utf8(&bytes[start..*index])
        .ok()?
        .parse::<f64>()
        .ok()?;
    let denominator = 10_f64.powi(count);
    Some(numerator / denominator)
}

/// Parses `YYYY-MM-DD[ T]HH:MM[:SS[.fff]][Z]` as Unix seconds, UTC.
///
/// Kept in sync with the auto-detect previously inline in `csv.rs`.
fn parse_iso(raw: &str) -> Option<f64> {
    let (date, time) = match raw.find(['T', ' ']) {
        Some(position) => (&raw[..position], Some(&raw[position + 1..])),
        None => (raw, None),
    };

    let mut parts = date.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let mut seconds = days_from_civil(year, month, day) as f64 * 86_400.0;
    if let Some(time) = time {
        let time = time.strip_suffix('Z').unwrap_or(time);
        let mut parts = time.split(':');
        let hour: u32 = parts.next()?.parse().ok()?;
        let minute: u32 = parts.next()?.parse().ok()?;
        let second = parts.next();
        if parts.next().is_some() || hour > 23 || minute > 59 {
            return None;
        }
        seconds += f64::from(hour) * 3600.0 + f64::from(minute) * 60.0;
        if let Some(second) = second {
            let (whole, fraction) = match second.split_once('.') {
                Some((whole, fraction)) => (whole, Some(fraction)),
                None => (second, None),
            };
            let whole: u32 = whole.parse().ok()?;
            if whole > 59 {
                return None;
            }
            seconds += f64::from(whole);
            if let Some(fraction) = fraction {
                if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                let denominator = 10f64.powi(i32::try_from(fraction.len()).ok()?);
                seconds += fraction.parse::<f64>().ok()? / denominator;
            }
        }
    }
    Some(seconds)
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
///
/// Duplicate of the copy in `csv.rs`; `csv` will switch to this one when the
/// profile-driven parser lands (task 2.2.3).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(u8::from(month <= 2));
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2024-01-02 00:00:00 UTC.
    const JAN_2_2024: f64 = 1_704_153_600.0;

    fn parse_with(template: &str, value: &str) -> Option<f64> {
        parse(value, Some(template), Zone::Utc, None)
    }

    #[test]
    fn epoch_seconds_and_millis() {
        assert_eq!(
            parse("1704164645", None, Zone::Utc, Some(EpochUnit::Seconds)),
            Some(1_704_164_645.0)
        );
        assert_eq!(
            parse("1704164645000", None, Zone::Utc, Some(EpochUnit::Millis)),
            Some(1_704_164_645.0)
        );
        assert_eq!(
            parse("1704164645.5", None, Zone::Utc, Some(EpochUnit::Seconds)),
            Some(1_704_164_645.5)
        );
    }

    #[test]
    fn iso_fallback_matches_previous_behavior() {
        // No template => built-in ISO auto-detect (same as csv.rs).
        assert_eq!(parse("2024-01-02", None, Zone::Utc, None), Some(JAN_2_2024));
        assert_eq!(
            parse("2024-01-02T03:04:05Z", None, Zone::Utc, None),
            Some(1_704_164_645.0)
        );
        assert_eq!(
            parse("2024-01-02 03:04:06.500", None, Zone::Utc, None),
            Some(1_704_164_646.5)
        );
        assert_eq!(parse("not-a-date", None, Zone::Utc, None), None);
    }

    #[test]
    fn template_date_only_and_full() {
        assert_eq!(parse_with("%Y-%m-%d", "2024-01-02"), Some(JAN_2_2024));
        assert_eq!(
            parse_with("%Y-%m-%d %H:%M:%S", "2024-01-02 03:04:05"),
            Some(1_704_164_645.0)
        );
    }

    #[test]
    fn template_with_reordered_fields() {
        assert_eq!(
            parse_with("%d/%m/%Y %H:%M:%S", "02/01/2024 03:04:05"),
            Some(1_704_164_645.0)
        );
    }

    #[test]
    fn template_with_fraction() {
        assert_eq!(
            parse_with("%Y-%m-%dT%H:%M:%S.%f", "2024-01-02T03:04:05.500"),
            Some(1_704_164_645.5)
        );
    }

    #[test]
    fn template_applies_zone_offset() {
        // 03:04:05 in +03:00 is 00:04:05 UTC.
        let expected = JAN_2_2024 + 4.0 * 60.0 + 5.0;
        assert_eq!(
            parse(
                "2024-01-02 03:04:05",
                Some("%Y-%m-%d %H:%M:%S"),
                Zone::Offset(10_800),
                None
            ),
            Some(expected)
        );
    }

    #[test]
    fn template_rejects_mismatched_or_invalid_values() {
        assert_eq!(parse_with("%Y-%m-%d %H:%M:%S", "2024-01-02T03:04:05"), None);
        assert_eq!(parse_with("%Y-%m-%d %H:%M:%S", "2024-13-02 03:04:05"), None);
        assert_eq!(parse_with("%Y-%m-%d %H:%M:%S", "2024-01-02 25:00:00"), None);
        assert_eq!(
            parse_with("%Y-%m-%d %H:%M:%S", "2024-01-02 03:04:05x"),
            None
        );
    }

    #[test]
    fn empty_and_whitespace_reject() {
        assert_eq!(parse("", None, Zone::Utc, None), None);
        assert_eq!(parse("   ", None, Zone::Utc, None), None);
    }

    #[test]
    fn zone_and_epoch_tokens_round_trip() {
        assert_eq!(Zone::from_token("UTC"), Some(Zone::Utc));
        assert_eq!(Zone::from_token("z"), Some(Zone::Utc));
        assert_eq!(Zone::from_token("+03:00"), Some(Zone::Offset(10_800)));
        assert_eq!(Zone::from_token("-0330"), Some(Zone::Offset(-12_600)));
        assert_eq!(Zone::Offset(10_800).to_token(), "+03:00");

        assert_eq!(EpochUnit::from_token("seconds"), Some(EpochUnit::Seconds));
        assert_eq!(EpochUnit::from_token("ms"), Some(EpochUnit::Millis));
        assert_eq!(EpochUnit::Millis.as_str(), "millis");
    }
}
