// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Named parsing-profile data model for raw CSV tables.
//!
//! A [`ParsingProfile`] captures every choice needed to reparse a table
//! identically: field format, datetime handling, column mapping, numeric locale
//! and the error policy. Profiles are serialized as JSON and are meant to be
//! applied by the parser without changing the source file.
//!
//! Enum tokens reuse the existing textual forms ([`AxisKind::as_str`],
//! [`Zone::to_token`], [`EpochUnit::as_str`]) so a profile, the `open` command
//! options and a session all share one vocabulary. Unknown enum tokens are
//! rejected during deserialization instead of falling back to a default, so a
//! hand-edited profile fails loudly rather than silently changing the axis or
//! error mode.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::AxisKind;
use crate::datetime::{EpochUnit, Zone};

/// Schema version written to new profiles.
pub const SCHEMA_VERSION: u32 = 1;

/// A reusable, named recipe for parsing one raw table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParsingProfile {
    /// Profile schema version (see [`SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Human-readable profile name.
    pub name: String,
    /// Stable profile identifier (a UUID string in saved profiles).
    pub id: String,
    /// Field-level format options.
    pub format: FormatOptions,
    /// Datetime column, template, zone and epoch handling.
    pub datetime: DateTimeOptions,
    /// Column used as the horizontal axis.
    pub x: ColumnRef,
    /// Columns to plot as Y series.
    pub y: Vec<String>,
    /// OHLC columns in open, high, low, close order; empty disables bars.
    pub ohlc: Vec<String>,
    /// Volume column for OHLC bars.
    pub volume: Option<String>,
    /// Columns to drop before series mapping.
    pub exclude: Vec<String>,
    /// BCP-47 locale controlling the decimal separator, or `None` for `.`.
    pub number_locale: Option<String>,
    /// What to do with a malformed row.
    pub on_error: OnError,
}

impl Default for ParsingProfile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: String::new(),
            id: String::new(),
            format: FormatOptions::default(),
            datetime: DateTimeOptions::default(),
            x: ColumnRef::default(),
            y: Vec::new(),
            ohlc: Vec::new(),
            volume: None,
            exclude: Vec::new(),
            number_locale: None,
            on_error: OnError::default(),
        }
    }
}

/// Field-level CSV format options.
///
/// `None` delimiter means auto-detect; `quote`/`comment` are the field quote
/// character and the comment-line marker respectively.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatOptions {
    /// Field delimiter; `None` auto-detects (sniffed by the parser).
    pub delimiter: Option<String>,
    /// Field quote character.
    pub quote: Option<char>,
    /// Lines starting with this character are comments.
    pub comment: Option<char>,
    /// Trim surrounding whitespace from each field.
    pub trim: bool,
    /// Whether the first row holds column names.
    pub header: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            delimiter: None,
            quote: Some('"'),
            comment: Some('#'),
            trim: true,
            header: true,
        }
    }
}

/// Datetime handling for the horizontal axis.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DateTimeOptions {
    /// Column holding the datetime value; `None` for an indexed axis.
    pub column: Option<String>,
    /// Explicit format template; parsing is implemented in `datetime`.
    pub format: Option<String>,
    /// Time zone applied when the value carries no offset.
    pub zone: Zone,
    /// Interpret the column as an epoch value in the given unit.
    pub epoch: Option<EpochUnit>,
}

/// Reference to one column, by name or header index, plus an optional axis kind.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnRef {
    /// Column name or numeric index as text; `None` lets the parser choose.
    pub column: Option<String>,
    /// Explicit axis kind; `None` auto-classifies from the data.
    pub kind: Option<AxisKind>,
}

/// What to do with a malformed row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnError {
    /// Fail fast on the first malformed row.
    #[default]
    Abort,
    /// Skip the malformed row and continue.
    Ignore,
}

impl OnError {
    /// Parses the profile token (`abort` or `ignore`).
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "abort" => Some(Self::Abort),
            "ignore" => Some(Self::Ignore),
            _ => None,
        }
    }
}

impl Serialize for AxisKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AxisKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown axis kind `{token}`")))
    }
}

impl Serialize for Zone {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_token())
    }
}

impl<'de> Deserialize<'de> for Zone {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown time zone `{token}`")))
    }
}

impl Serialize for EpochUnit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EpochUnit {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown epoch unit `{token}`")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn full_profile() -> ParsingProfile {
        ParsingProfile {
            schema_version: SCHEMA_VERSION,
            name: "btc-daily".to_string(),
            id: "d7f2b1c0".to_string(),
            format: FormatOptions {
                delimiter: Some(";".to_string()),
                quote: Some('\''),
                comment: Some('!'),
                trim: false,
                header: true,
            },
            datetime: DateTimeOptions {
                column: Some("date".to_string()),
                format: Some("%Y-%m-%d %H:%M:%S".to_string()),
                zone: Zone::Offset(10_800),
                epoch: Some(EpochUnit::Millis),
            },
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::ContinuousDateTime),
            },
            y: vec!["open".to_string(), "close".to_string()],
            ohlc: Vec::new(),
            volume: None,
            exclude: vec!["unused".to_string()],
            number_locale: Some("ru-RU".to_string()),
            on_error: OnError::Ignore,
        }
    }

    #[test]
    fn full_profile_round_trips_through_json() -> TestResult {
        let profile = full_profile();
        let json = serde_json::to_string(&profile)?;
        let parsed: ParsingProfile = serde_json::from_str(&json)?;
        assert_eq!(parsed, profile);
        Ok(())
    }

    #[test]
    fn default_profile_round_trips() -> TestResult {
        let profile = ParsingProfile::default();
        assert_eq!(profile.schema_version, SCHEMA_VERSION);
        assert_eq!(profile.format.delimiter, None);
        assert_eq!(profile.format.quote, Some('"'));
        assert_eq!(profile.format.comment, Some('#'));
        assert!(profile.format.trim);
        assert!(profile.format.header);
        assert_eq!(profile.datetime.zone, Zone::Utc);
        assert_eq!(profile.on_error, OnError::Abort);
        assert!(profile.ohlc.is_empty());
        assert_eq!(profile.volume, None);

        let json = serde_json::to_string(&profile)?;
        let parsed: ParsingProfile = serde_json::from_str(&json)?;
        assert_eq!(parsed, profile);
        Ok(())
    }

    #[test]
    fn ohlc_and_volume_round_trip() -> TestResult {
        let profile = ParsingProfile {
            ohlc: vec![
                "open".to_string(),
                "high".to_string(),
                "low".to_string(),
                "close".to_string(),
            ],
            volume: Some("volume".to_string()),
            ..ParsingProfile::default()
        };
        let json = serde_json::to_string(&profile)?;
        assert!(json.contains("ohlc"));
        assert!(json.contains("volume"));
        assert_eq!(serde_json::from_str::<ParsingProfile>(&json)?, profile);
        Ok(())
    }

    #[test]
    fn partial_json_fills_missing_fields_from_defaults() -> TestResult {
        let parsed: ParsingProfile = serde_json::from_str(r#"{"name":"inline"}"#)?;
        assert_eq!(parsed.name, "inline");
        assert_eq!(parsed.schema_version, SCHEMA_VERSION);
        assert_eq!(parsed.on_error, OnError::Abort);
        assert_eq!(parsed.datetime.zone, Zone::Utc);
        Ok(())
    }

    #[test]
    fn enums_serialize_as_stable_strings() -> TestResult {
        assert_eq!(serde_json::to_value(OnError::Abort)?, json!("abort"));
        assert_eq!(serde_json::to_value(OnError::Ignore)?, json!("ignore"));

        assert_eq!(
            serde_json::to_value(AxisKind::ContinuousDateTime)?,
            json!("continuous-datetime")
        );
        assert_eq!(
            serde_json::to_value(AxisKind::DiscreteIndexed)?,
            json!("discrete-indexed")
        );

        assert_eq!(serde_json::to_value(Zone::Utc)?, json!("UTC"));
        assert_eq!(serde_json::to_value(Zone::Offset(10_800))?, json!("+03:00"));

        assert_eq!(serde_json::to_value(EpochUnit::Seconds)?, json!("seconds"));
        assert_eq!(serde_json::to_value(EpochUnit::Millis)?, json!("millis"));
        Ok(())
    }

    #[test]
    fn enum_tokens_deserialize_from_the_same_strings() -> TestResult {
        assert_eq!(
            serde_json::from_value::<OnError>(json!("ignore"))?,
            OnError::Ignore
        );
        assert_eq!(
            serde_json::from_value::<AxisKind>(json!("continuous-numeric"))?,
            AxisKind::ContinuousNumeric
        );
        assert_eq!(
            serde_json::from_value::<Zone>(json!("-03:30"))?,
            Zone::Offset(-12_600)
        );
        assert_eq!(
            serde_json::from_value::<EpochUnit>(json!("ms"))?,
            EpochUnit::Millis
        );
        Ok(())
    }

    #[test]
    fn unknown_enum_tokens_are_rejected() {
        assert!(serde_json::from_value::<OnError>(json!("concat")).is_err());
        assert!(serde_json::from_value::<AxisKind>(json!("logarithmic")).is_err());
        assert!(serde_json::from_value::<Zone>(json!("Mars/Olympus")).is_err());
        assert!(serde_json::from_value::<EpochUnit>(json!("nanos")).is_err());
    }
}
