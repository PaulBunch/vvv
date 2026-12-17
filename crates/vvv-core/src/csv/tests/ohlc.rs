// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! OHLC bars: bar mapping, bounds validation and the retained table columns.

use crate::csv::{CsvError, parse_with_profile};
use crate::profile::{ColumnRef, OnError, ParsingProfile, SeriesMapping};
use crate::{AxisKind, KeyKind, OhlcBars, Point, Viewport};

use super::support::{TestResult, first_series, ohlc_profile};

#[test]
fn parses_ohlc_and_volume() -> TestResult {
    let result = parse_with_profile(
        "time,open,high,low,close,volume\n2024-01-02T00:00:00Z,100,110,95,105,1000\n2024-01-02T01:00:00Z,105,112,100,108,1200\n",
        &ohlc_profile(),
    )?;
    let series = first_series(&result);
    assert_eq!(result.dataset.series[0].name, "ohlc");
    assert!(series.is_ohlc());
    assert_eq!(series.axis_kind(), AxisKind::ContinuousDateTime);
    assert_eq!(series.domain_key(), KeyKind::Timestamp);
    assert_eq!(series.len(), 2);
    assert_eq!(
        series.points(),
        [
            Point {
                x: 1_704_153_600.0,
                y: 105.0,
            },
            Point {
                x: 1_704_157_200.0,
                y: 108.0,
            },
        ]
    );
    let bars = series.bars().ok_or("missing bars")?;
    assert_eq!(bars.time, [1_704_153_600.0, 1_704_157_200.0]);
    assert_eq!(bars.open, [100.0, 105.0]);
    assert_eq!(bars.high, [110.0, 112.0]);
    assert_eq!(bars.low, [95.0, 100.0]);
    assert_eq!(bars.close, [105.0, 108.0]);
    assert_eq!(bars.volume, Some(vec![1000.0, 1200.0]));
    assert_eq!(
        series.bounds(),
        Some(Viewport {
            x_min: 1_704_153_600.0,
            x_max: 1_704_157_200.0,
            y_min: 95.0,
            y_max: 112.0,
        })
    );
    assert_eq!(result.summary.parsed, 2);
    Ok(())
}

#[test]
fn ohlc_requires_datetime_x() {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("t".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            ohlc: ohlc_profile().mapping.ohlc,
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let error = parse_with_profile("t,open,high,low,close\n1,100,110,95,105\n", &profile);
    assert!(matches!(
        error,
        Err(CsvError::Profile(message)) if message.contains("ohlc requires a datetime X axis")
    ));
}

#[test]
fn ohlc_rejects_y_and_duplicate_columns() {
    let text = "time,open,high,low,close\n2024-01-02T00:00:00Z,100,110,95,105\n";
    let mut profile = ohlc_profile();
    profile.mapping.volume = None;

    profile.mapping.y = vec!["close".to_string()];
    assert!(matches!(
        parse_with_profile(text, &profile),
        Err(CsvError::Profile(message)) if message.contains("ohlc and y")
    ));

    profile.mapping.y.clear();
    profile.mapping.ohlc = vec![
        "open".to_string(),
        "open".to_string(),
        "low".to_string(),
        "close".to_string(),
    ];
    assert!(matches!(
        parse_with_profile(text, &profile),
        Err(CsvError::Profile(message)) if message.contains("duplicate ohlc column")
    ));

    profile.mapping.ohlc = ohlc_profile().mapping.ohlc;
    profile.mapping.x.column = Some("open".to_string());
    assert!(matches!(
        parse_with_profile(text, &profile),
        Err(CsvError::Profile(message)) if message.contains("x and ohlc")
    ));

    profile.mapping.x.column = Some("time".to_string());
    profile.mapping.volume = Some("close".to_string());
    assert!(matches!(
        parse_with_profile(text, &profile),
        Err(CsvError::Profile(message)) if message.contains("duplicate volume column")
    ));

    profile.mapping.volume = Some("volume".to_string());
    profile.mapping.ohlc.clear();
    assert!(matches!(
        parse_with_profile(text, &profile),
        Err(CsvError::Profile(message)) if message.contains("volume requires four ohlc")
    ));
}

#[test]
fn ohlc_rejects_invalid_bounds() -> TestResult {
    let text = "time,open,high,low,close\n2024-01-02T00:00:00Z,100,90,95,105\n2024-01-02T01:00:00Z,105,112,100,108\n";
    let mut profile = ohlc_profile();
    profile.mapping.volume = None;
    assert!(matches!(
        parse_with_profile(text, &profile),
        Err(CsvError::Parse { message, .. }) if message.contains("high is below")
    ));

    profile.parsing.on_error = OnError::Ignore;
    let result = parse_with_profile(text, &profile)?;
    assert_eq!(result.summary.parsed, 1);
    assert_eq!(result.summary.skipped, 1);
    assert_eq!(first_series(&result).len(), 1);
    Ok(())
}

#[test]
fn ohlc_rejects_non_increasing_time() -> TestResult {
    let text = "time,open,high,low,close\n2024-01-02T01:00:00Z,100,110,95,105\n2024-01-02T00:00:00Z,105,112,100,108\n";
    let mut profile = ohlc_profile();
    profile.mapping.volume = None;
    assert!(matches!(
        parse_with_profile(text, &profile),
        Err(CsvError::Parse { message, .. }) if message.contains("timestamp must increase")
    ));

    profile.parsing.on_error = OnError::Ignore;
    let result = parse_with_profile(text, &profile)?;
    assert_eq!(result.summary.parsed, 1);
    assert_eq!(result.summary.skipped, 1);
    let series = first_series(&result);
    assert_eq!(series.len(), 1);
    assert_eq!(series.bars().map(OhlcBars::len), Some(1));
    Ok(())
}

#[test]
fn table_maps_ohlc_columns() -> TestResult {
    let result = parse_with_profile(
        "time,open,high,low,close,volume\n2024-01-02T00:00:00Z,100,110,95,105,1000\n",
        &ohlc_profile(),
    )?;
    assert_eq!(result.table.x, Some(0));
    assert_eq!(result.table.series, [1, 2, 3, 4, 5]);
    assert_eq!(result.table.columns[0], "time");
    assert_eq!(result.table.columns[5], "volume");
    Ok(())
}

#[test]
fn ohlc_without_volume() -> TestResult {
    let mut profile = ohlc_profile();
    profile.mapping.volume = None;
    let result = parse_with_profile(
        "time,open,high,low,close,volume\n2024-01-02T00:00:00Z,100,110,95,105,1000\n",
        &profile,
    )?;
    let series = first_series(&result);
    assert_eq!(series.bars().and_then(|bars| bars.volume.as_ref()), None);
    assert_eq!(result.table.series, [1, 2, 3, 4]);
    Ok(())
}
