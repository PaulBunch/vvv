// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared fixtures and assertions helpers for the `csv` test modules.

use crate::csv::ProfileParse;
use crate::profile::{ColumnRef, FormatOptions, ParsingProfile, SeriesMapping};
use crate::{AxisKind, Series};

pub(super) type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn numeric_profile(x: &str, y: &str) -> ParsingProfile {
    ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some(x.to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec![y.to_string()],
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    }
}

pub(super) fn first_series(result: &ProfileParse) -> &Series {
    result.dataset.first_series().expect("first series")
}

pub(super) fn locale_profile(locale: &str) -> ParsingProfile {
    let mut profile = numeric_profile("x", "y");
    profile.parsing.format = FormatOptions {
        delimiter: Some(";".to_string()),
        ..FormatOptions::default()
    };
    profile.parsing.number_locale = Some(locale.to_string());
    profile
}

pub(super) fn ohlc_profile() -> ParsingProfile {
    ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("time".to_string()),
                kind: Some(AxisKind::ContinuousDateTime),
            },
            ohlc: ["open", "high", "low", "close"]
                .iter()
                .map(|column| (*column).to_string())
                .collect(),
            volume: Some("volume".to_string()),
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    }
}
