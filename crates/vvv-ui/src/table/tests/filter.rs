// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Search-cache and column-metric tests.

use vvv_core::{TableColumns, TableData};

use super::support::{table, two_column_table};
use crate::table::TableFilter;

#[test]
fn empty_query_matches_every_row() {
    let filter = TableFilter::default();
    let columns = TableColumns::default();
    assert!(filter.matches("", &["a".to_string(), "b".to_string()], &columns));
    assert!(filter.matches("", &[], &columns));
}

#[test]
fn matches_is_case_insensitive_substring() {
    let filter = TableFilter::default();
    let columns = TableColumns::default();
    assert!(filter.matches("AB", &["xabz".to_string()], &columns));
    assert!(!filter.matches("AB", &["xyz".to_string()], &columns));
}

#[test]
fn multi_word_query_matches_the_phrase() {
    let data = TableData::new(
        vec!["alpha".to_string(), "beta".to_string()],
        vec![
            vec!["open high".to_string(), "1".to_string()],
            vec!["open low".to_string(), "2".to_string()],
        ],
        Some(0),
        vec![0],
    );
    let mut filter = TableFilter::default();
    let columns = TableColumns::all_visible(data.columns.len());
    filter.refresh("open high", &data, &columns, 0);
    assert_eq!(filter.matched(), [0]);
}

#[test]
fn columns_are_sized_from_header_and_cells() {
    let mut filter = TableFilter::default();
    filter.refresh_columns(&two_column_table(), 0);
    assert_eq!(filter.chars, [5, 4]);

    filter.refresh_columns(&two_column_table(), 0);
    assert_eq!(filter.chars, [5, 4]);
}

#[test]
fn refresh_recomputes_on_query_change() {
    let data = table(3);
    let mut filter = TableFilter::default();
    let columns = TableColumns::all_visible(data.columns.len());
    filter.refresh("", &data, &columns, 0);
    assert_eq!(filter.matched(), [0usize, 1, 2]);

    filter.refresh("v1", &data, &columns, 0);
    assert_eq!(filter.matched(), [1usize]);
}

#[test]
fn refresh_recomputes_on_generation_change() {
    let mut filter = TableFilter::default();
    let columns = TableColumns::default();
    filter.refresh("", &table(2), &columns, 1);
    assert_eq!(filter.matched(), [0usize, 1]);

    filter.refresh("", &table(1), &columns, 2);
    assert_eq!(filter.matched(), [0usize]);
}

#[test]
fn search_ignores_hidden_columns() {
    let data = two_column_table();
    let mut filter = TableFilter::default();
    let mut columns = TableColumns::all_visible(data.columns.len());
    filter.refresh("111", &data, &columns, 0);
    assert_eq!(filter.matched(), [0], "beta matches while visible");

    columns.hide(1);
    filter.refresh("111", &data, &columns, 0);
    assert!(filter.matched().is_empty(), "hidden cells are not searched");

    filter.refresh("aaaa", &data, &columns, 0);
    assert_eq!(filter.matched(), [1], "visible columns still match");

    columns.show_all();
    filter.refresh("111", &data, &columns, 0);
    assert_eq!(filter.matched(), [0], "showing a column re-runs the search");
}
