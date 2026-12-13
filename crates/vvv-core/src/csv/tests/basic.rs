// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Stage 1 (no profile) parsing: detection, errors and file loading.

use std::path::Path;

use crate::csv::{CsvError, load, parse};
use crate::{AxisKind, KeyKind, Point};

use super::support::TestResult;

#[test]
fn parses_header_and_two_columns() -> TestResult {
    let series = parse("x,y\n0,1\n1,3\n2,5\n")?;
    assert_eq!(series.axis_kind(), AxisKind::ContinuousNumeric);
    assert_eq!(series.domain_key(), KeyKind::Number);
    assert_eq!(
        series.points(),
        [
            Point { x: 0.0, y: 1.0 },
            Point { x: 1.0, y: 3.0 },
            Point { x: 2.0, y: 5.0 },
        ]
    );
    Ok(())
}

#[test]
fn classifies_iso_timestamp_x_and_keeps_row_order() -> TestResult {
    let series = parse("date,close\n2024-01-03,11\n2024-01-02,10\n")?;
    assert_eq!(series.axis_kind(), AxisKind::ContinuousDateTime);
    assert_eq!(series.domain_key(), KeyKind::Timestamp);
    assert_eq!(series.points()[0].x, 1_704_240_000.0);
    assert_eq!(series.points()[1].x, 1_704_153_600.0);
    assert_eq!(series.points()[0].y, 11.0);
    assert_eq!(series.points()[1].y, 10.0);
    Ok(())
}

#[test]
fn parses_timestamp_time_formats() -> TestResult {
    let series = parse("time,value\n2024-01-02T03:04:05Z,1\n2024-01-02 03:04:06.500,2\n")?;
    assert_eq!(series.points()[0].x, 1_704_164_645.0);
    assert_eq!(series.points()[1].x, 1_704_164_646.5);
    Ok(())
}

#[test]
fn classifies_categorical_x_and_keeps_keys() -> TestResult {
    let series = parse("name,value\nB,20\nA,10\n")?;
    assert_eq!(series.axis_kind(), AxisKind::Categorical);
    assert_eq!(series.domain_key(), KeyKind::Category);
    let keys: Vec<&str> = series.categories().iter().map(String::as_str).collect();
    assert_eq!(keys, ["B", "A"]);
    assert_eq!(
        series.points(),
        [Point { x: 0.0, y: 20.0 }, Point { x: 1.0, y: 10.0 }]
    );
    Ok(())
}

#[test]
fn parses_without_header() -> TestResult {
    let series = parse("0,1\n1,3\n")?;
    assert_eq!(series.len(), 2);
    Ok(())
}

#[test]
fn parses_whitespace_and_semicolon_delimiters() -> TestResult {
    let whitespace = parse("x y\n0  1\n1\t3\n")?;
    assert_eq!(whitespace.len(), 2);
    assert_eq!(whitespace.points()[1], Point { x: 1.0, y: 3.0 });

    let semicolon = parse("x;y\n0;1\n1;3\n")?;
    assert_eq!(semicolon.len(), 2);
    assert_eq!(semicolon.points()[1], Point { x: 1.0, y: 3.0 });
    Ok(())
}

#[test]
fn single_column_uses_row_index_as_x() -> TestResult {
    let series = parse("value\n10\n20\n30\n")?;
    assert_eq!(series.axis_kind(), AxisKind::DiscreteIndexed);
    assert_eq!(series.domain_key(), KeyKind::Number);
    assert_eq!(
        series.points(),
        [
            Point { x: 0.0, y: 10.0 },
            Point { x: 1.0, y: 20.0 },
            Point { x: 2.0, y: 30.0 },
        ]
    );
    Ok(())
}

#[test]
fn skips_comments_and_blank_lines() -> TestResult {
    let series = parse("# header\n\n0 1\n# middle\n1 3\n\n")?;
    assert_eq!(series.len(), 2);
    Ok(())
}

#[test]
fn ignores_columns_after_the_first_two() -> TestResult {
    let series = parse("0,1,high,low\n1,3,4,2\n")?;
    assert_eq!(series.points()[1], Point { x: 1.0, y: 3.0 });
    Ok(())
}

#[test]
fn rejects_empty_and_header_only_input() {
    assert!(matches!(parse(""), Err(CsvError::Empty)));
    assert!(matches!(parse("# only comments\n\n"), Err(CsvError::Empty)));
    assert!(matches!(parse("x,y\n"), Err(CsvError::Empty)));
}

#[test]
fn rejects_invalid_and_non_finite_values() {
    assert!(matches!(
        parse("0,1\n1,oops\n"),
        Err(CsvError::Parse { line: 2, .. })
    ));
    assert!(matches!(
        parse("0,1\n1,NaN\n"),
        Err(CsvError::Parse { line: 2, .. })
    ));
    assert!(matches!(
        parse("0,1\n1,inf\n"),
        Err(CsvError::Parse { line: 2, .. })
    ));
    assert!(matches!(
        parse("0,,1\n"),
        Err(CsvError::Parse { line: 1, .. })
    ));
}

#[test]
fn does_not_treat_a_bad_first_data_row_as_a_header() {
    assert!(matches!(
        parse("0,oops\n1,2\n"),
        Err(CsvError::Parse { line: 1, .. })
    ));
}

#[test]
fn load_reports_missing_files() {
    let error = load(Path::new("this-file-does-not-exist.csv"));
    assert!(matches!(error, Err(CsvError::Io { .. })));
}
