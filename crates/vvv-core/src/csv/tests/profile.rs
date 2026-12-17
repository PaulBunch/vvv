// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Profile-driven parsing: format options, mapping, error policy and summary.

use crate::csv::{CsvError, MAX_DETAILED_ERRORS, parse_with_profile, resolve_column_ref};
use crate::profile::{
    ColumnRef, DateTimeOptions, FormatOptions, OnError, ParsingProfile, SeriesMapping,
};
use crate::{AxisKind, KeyKind, Point};

use super::support::{TestResult, first_series, numeric_profile};

#[test]
fn profile_default_auto_detects_delimiter_and_header() -> TestResult {
    let result = parse_with_profile("x,y\n0,1\n1,3\n", &ParsingProfile::default())?;
    assert_eq!(
        first_series(&result).axis_kind(),
        AxisKind::ContinuousNumeric
    );
    assert_eq!(
        first_series(&result).points(),
        [Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 3.0 }]
    );
    assert_eq!(result.summary.parsed, 2);
    assert_eq!(result.summary.skipped, 0);
    Ok(())
}

#[test]
fn profile_parses_quoted_fields_with_embedded_delimiter() -> TestResult {
    let mut profile = ParsingProfile::default();
    profile.parsing.format = FormatOptions {
        delimiter: Some(",".to_string()),
        ..FormatOptions::default()
    };
    profile.mapping = SeriesMapping {
        x: ColumnRef {
            column: Some("name".to_string()),
            kind: Some(AxisKind::Categorical),
        },
        y: vec!["value".to_string()],
        ..SeriesMapping::default()
    };
    let result = parse_with_profile("name,value\n\"a,b\",10\n", &profile)?;
    assert_eq!(first_series(&result).axis_kind(), AxisKind::Categorical);
    assert_eq!(first_series(&result).categories(), ["a,b".to_string()]);
    assert_eq!(first_series(&result).points(), [Point { x: 0.0, y: 10.0 }]);
    Ok(())
}

#[test]
fn profile_applies_delimiter_comment_trim_and_header() -> TestResult {
    let mut profile = numeric_profile("x", "y");
    profile.parsing.format = FormatOptions {
        delimiter: Some(";".to_string()),
        comment: Some('!'),
        trim: true,
        header: true,
        ..FormatOptions::default()
    };
    let text = "! note\nx;y\n 1 ; 2 \n 3 ; 4 \n";
    let result = parse_with_profile(text, &profile)?;
    assert_eq!(
        first_series(&result).points(),
        [Point { x: 1.0, y: 2.0 }, Point { x: 3.0, y: 4.0 }]
    );
    Ok(())
}

#[test]
fn profile_without_header_uses_column_indexes() -> TestResult {
    let mut profile = numeric_profile("1", "2");
    profile.parsing.format = FormatOptions {
        delimiter: Some(";".to_string()),
        header: false,
        ..FormatOptions::default()
    };
    let result = parse_with_profile("1;2\n3;4\n", &profile)?;
    assert_eq!(
        first_series(&result).points(),
        [Point { x: 1.0, y: 2.0 }, Point { x: 3.0, y: 4.0 }]
    );
    Ok(())
}

#[test]
fn profile_reports_bad_timestamp_with_line_column_and_value() {
    let mut profile = ParsingProfile::default();
    profile.parsing.datetime = DateTimeOptions {
        format: Some("%Y-%m-%d".to_string()),
        ..DateTimeOptions::default()
    };
    profile.mapping = SeriesMapping {
        x: ColumnRef {
            column: Some("t".to_string()),
            kind: Some(AxisKind::ContinuousDateTime),
        },
        y: vec!["v".to_string()],
        ..SeriesMapping::default()
    };
    let error = parse_with_profile("t,v\nbad,1\n", &profile).err();
    assert!(matches!(
        error,
        Some(CsvError::Parse {
            line: 2,
            column: 1,
            ref value,
            ..
        }) if value == "bad"
    ));
}

#[test]
fn profile_reports_bad_number_with_line_column_and_value() {
    let profile = numeric_profile("x", "y");
    let error = parse_with_profile("x,y\n1,oops\n", &profile).err();
    assert!(matches!(
        error,
        Some(CsvError::Parse {
            line: 2,
            column: 2,
            ref value,
            ..
        }) if value == "oops"
    ));
}

#[test]
fn profile_ignore_skips_bad_rows_and_summarizes() -> TestResult {
    let mut profile = numeric_profile("x", "y");
    profile.parsing.on_error = OnError::Ignore;
    let result = parse_with_profile("x,y\n1,2\n3,oops\n5,6\n", &profile)?;
    assert_eq!(first_series(&result).points().len(), 2);
    assert_eq!(result.summary.parsed, 2);
    assert_eq!(result.summary.skipped, 1);
    assert_eq!(result.summary.error_count, 1);
    assert_eq!(result.summary.errors.len(), 1);
    assert!(
        result
            .summary
            .to_string()
            .contains("parsed 2, skipped 1 (1 errors)")
    );
    Ok(())
}

#[test]
fn profile_abort_stops_at_the_first_bad_row() {
    let profile = numeric_profile("x", "y");
    let error = parse_with_profile("x,y\n1,2\n3,oops\n5,6\n", &profile).err();
    assert!(matches!(
        error,
        Some(CsvError::Parse {
            line: 3,
            column: 2,
            ..
        })
    ));
}

#[test]
fn profile_caps_the_detailed_error_count() -> TestResult {
    let mut profile = numeric_profile("x", "y");
    profile.parsing.on_error = OnError::Ignore;
    let mut text = String::from("x,y\n");
    for row in 0..25 {
        text.push_str(&format!("{row},oops\n"));
    }
    text.push_str("99,1\n");

    let result = parse_with_profile(&text, &profile)?;
    assert_eq!(result.summary.parsed, 1);
    assert_eq!(result.summary.skipped, 25);
    assert_eq!(result.summary.error_count, 25);
    assert_eq!(result.summary.errors.len(), MAX_DETAILED_ERRORS);
    assert!(result.summary.to_string().contains("5 more errors"));
    Ok(())
}

#[test]
fn profile_applies_datetime_template() -> TestResult {
    let mut profile = ParsingProfile::default();
    profile.parsing.datetime = DateTimeOptions {
        format: Some("%d/%m/%Y".to_string()),
        ..DateTimeOptions::default()
    };
    profile.mapping = SeriesMapping {
        x: ColumnRef {
            column: Some("date".to_string()),
            kind: None,
        },
        y: vec!["v".to_string()],
        ..SeriesMapping::default()
    };
    let result = parse_with_profile("date,v\n02/01/2024,5\n", &profile)?;
    assert_eq!(
        first_series(&result).axis_kind(),
        AxisKind::ContinuousDateTime
    );
    assert_eq!(first_series(&result).domain_key(), KeyKind::Timestamp);
    assert_eq!(
        first_series(&result).points(),
        [Point {
            x: 1_704_153_600.0,
            y: 5.0,
        }]
    );
    Ok(())
}

#[test]
fn profile_rejects_an_unknown_column() {
    let profile = numeric_profile("missing", "y");
    let error = parse_with_profile("x,y\n1,2\n", &profile).err();
    assert!(matches!(error, Some(CsvError::Profile(message)) if message.contains("missing")));
}

#[test]
fn profile_uses_only_resolvable_exclude_columns() -> TestResult {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            exclude: vec!["skip".to_string(), "unknown".to_string()],
            x: ColumnRef {
                column: Some("x".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: Vec::new(),
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let result = parse_with_profile("x,skip,y\n1,0,2\n", &profile)?;
    assert_eq!(first_series(&result).points(), [Point { x: 1.0, y: 2.0 }]);
    Ok(())
}

#[test]
fn profile_maps_multiple_y_columns() -> TestResult {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["open".to_string(), "close".to_string()],
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let result = parse_with_profile("date,open,close\n1,10,11\n2,20,21\n", &profile)?;
    assert_eq!(result.dataset.len(), 2);
    assert_eq!(
        result.dataset.series_names().collect::<Vec<_>>(),
        ["open", "close"]
    );
    assert_eq!(
        result.dataset.series[0].series.points(),
        [Point { x: 1.0, y: 10.0 }, Point { x: 2.0, y: 20.0 }]
    );
    assert_eq!(
        result.dataset.series[1].series.points(),
        [Point { x: 1.0, y: 11.0 }, Point { x: 2.0, y: 21.0 }]
    );
    assert_eq!(result.summary.parsed, 2);
    Ok(())
}

#[test]
fn profile_reads_y_in_mapping_order_from_any_position() -> TestResult {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["open".to_string(), "close".to_string()],
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let result = parse_with_profile("close,date,open\n11,1,10\n21,2,20\n", &profile)?;
    assert_eq!(
        result.dataset.series_names().collect::<Vec<_>>(),
        ["open", "close"]
    );
    assert_eq!(
        result.dataset.series[0].series.points(),
        [Point { x: 1.0, y: 10.0 }, Point { x: 2.0, y: 20.0 }]
    );
    assert_eq!(
        result.dataset.series[1].series.points(),
        [Point { x: 1.0, y: 11.0 }, Point { x: 2.0, y: 21.0 }]
    );
    Ok(())
}

#[test]
fn profile_rejects_duplicate_y_columns() {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("x".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["open".to_string(), "open".to_string()],
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let error = parse_with_profile("x,open\n1,2\n", &profile).err();
    assert!(
        matches!(error, Some(CsvError::Profile(message)) if message.contains("duplicate y column"))
    );
}

#[test]
fn resolve_column_ref_prefers_unique_names_then_one_based_numbers() {
    let headers = ["a".to_string(), "col".to_string(), "col".to_string()];
    assert_eq!(resolve_column_ref("a", Some(&headers), 3), Ok(0));
    assert_eq!(resolve_column_ref("1", Some(&headers), 3), Ok(0));
    assert_eq!(resolve_column_ref("3", Some(&headers), 3), Ok(2));
    assert_eq!(resolve_column_ref("2", None, 3), Ok(1));
    assert_eq!(
        resolve_column_ref("0", Some(&headers), 3),
        Err("column number `0` is out of range 1..=3".to_string())
    );
    assert_eq!(
        resolve_column_ref("4", Some(&headers), 3),
        Err("column number `4` is out of range 1..=3".to_string())
    );
    assert_eq!(
        resolve_column_ref("col", Some(&headers), 3),
        Err("ambiguous column `col`; use a 1-based column number".to_string())
    );
    assert_eq!(
        resolve_column_ref("missing", Some(&headers), 3),
        Err("unknown column `missing`".to_string())
    );

    let hash = ["#1".to_string(), "y".to_string()];
    assert_eq!(resolve_column_ref("#1", Some(&hash), 2), Ok(0));
}

#[test]
fn profile_rejects_y_on_the_x_column() {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            y: vec!["date".to_string()],
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let error = parse_with_profile("date,close\n1,2\n", &profile).err();
    assert!(matches!(error, Some(CsvError::Profile(message)) if message.contains("same column")));
}

#[test]
fn profile_indexed_x_kind_uses_the_row_position() -> TestResult {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("date".to_string()),
                kind: Some(AxisKind::DiscreteIndexed),
            },
            y: vec!["open".to_string()],
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let result = parse_with_profile("date,open\n9,10\n8,20\n", &profile)?;
    assert_eq!(first_series(&result).axis_kind(), AxisKind::DiscreteIndexed);
    assert_eq!(
        first_series(&result).points(),
        [Point { x: 0.0, y: 10.0 }, Point { x: 1.0, y: 20.0 }]
    );
    Ok(())
}

#[test]
fn profile_names_an_auto_selected_y_from_the_header() -> TestResult {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            x: ColumnRef {
                column: Some("x".to_string()),
                kind: Some(AxisKind::ContinuousNumeric),
            },
            ..SeriesMapping::default()
        },
        ..ParsingProfile::default()
    };
    let result = parse_with_profile("x,value\n1,2\n", &profile)?;
    assert_eq!(result.dataset.series_names().collect::<Vec<_>>(), ["value"]);
    Ok(())
}

#[test]
fn profile_applies_epoch_millis() -> TestResult {
    let mut profile = ParsingProfile::default();
    profile.parsing.datetime = DateTimeOptions {
        epoch: Some(crate::datetime::EpochUnit::Millis),
        ..DateTimeOptions::default()
    };
    profile.mapping = SeriesMapping {
        x: ColumnRef {
            column: Some("t".to_string()),
            kind: None,
        },
        y: vec!["v".to_string()],
        ..SeriesMapping::default()
    };
    let result = parse_with_profile("t,v\n1704164645000,1\n", &profile)?;
    assert_eq!(first_series(&result).points()[0].x, 1_704_164_645.0);
    Ok(())
}
