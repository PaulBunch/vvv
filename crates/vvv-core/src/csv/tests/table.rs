// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Raw table snapshots next to the parsed series.

use crate::AxisKind;
use crate::csv::{parse_with_profile, parse_with_table};
use crate::profile::{ColumnRef, FormatOptions, ParsingProfile, SeriesMapping};

use super::support::{TestResult, numeric_profile};

#[test]
fn table_retains_the_header_and_raw_rows() -> TestResult {
    let (series, table) = parse_with_table("x,y\n0,1\n1,3\n")?;
    assert_eq!(series.len(), 2);
    assert_eq!(table.columns, vec!["x", "y"]);
    assert_eq!(table.rows, vec![vec!["0", "1"], vec!["1", "3"]]);
    assert_eq!(table.x, Some(0));
    assert_eq!(table.series, vec![1]);
    assert!(table.is_plotted(0));
    assert!(table.is_plotted(1));
    Ok(())
}

#[test]
fn table_synthesizes_names_without_a_header() -> TestResult {
    let (_, table) = parse_with_table("0,1\n1,3\n")?;
    assert_eq!(table.columns, vec!["column_1", "column_2"]);
    assert_eq!(table.rows, vec![vec!["0", "1"], vec!["1", "3"]]);
    assert_eq!(table.x, Some(0));
    Ok(())
}

#[test]
fn table_has_no_x_column_for_a_single_column_file() -> TestResult {
    let (_, table) = parse_with_table("1\n3\n")?;
    assert_eq!(table.x, None);
    assert_eq!(table.series, vec![0]);
    assert!(table.is_plotted(0));
    Ok(())
}

#[test]
fn profile_table_synthesizes_names_without_a_header() -> TestResult {
    let mut profile = numeric_profile("1", "2");
    profile.parsing.format = FormatOptions {
        header: false,
        ..FormatOptions::default()
    };
    let result = parse_with_profile("0,1\n1,3\n", &profile)?;
    assert_eq!(result.table.columns, vec!["column_1", "column_2"]);
    assert_eq!(result.table.x, Some(0));
    Ok(())
}

#[test]
fn table_keeps_excluded_columns_out_of_the_series() -> TestResult {
    let profile = ParsingProfile {
        mapping: SeriesMapping {
            exclude: vec!["skip".to_string()],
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
    assert_eq!(result.dataset.series_names().collect::<Vec<_>>(), ["y"]);
    assert_eq!(result.table.columns, vec!["x", "skip", "y"]);
    assert_eq!(result.table.rows, vec![vec!["1", "0", "2"]]);
    assert_eq!(result.table.x, Some(0));
    assert_eq!(result.table.series, vec![2]);
    assert!(result.table.is_plotted(0));
    assert!(!result.table.is_plotted(1));
    assert!(result.table.is_plotted(2));
    Ok(())
}
