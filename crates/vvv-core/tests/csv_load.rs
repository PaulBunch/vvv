// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Integration tests for loading local CSV series through `vvv-core`.

use std::path::{Path, PathBuf};

use vvv_core::{AxisKind, CommandError, CoreState, DatasetId, KeyKind, Viewport, csv};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn open_command(path: &Path) -> String {
    format!("open {}", quote(&path.to_string_lossy()))
}

fn quote(value: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in value.chars() {
        if ch == '"' || ch == '\\' {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
}

#[test]
fn load_reads_points_and_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let series = csv::load(&fixture("simple.csv"))?;
    assert_eq!(series.len(), 3);
    assert_eq!(
        series.bounds(),
        Some(Viewport {
            x_min: 0.0,
            x_max: 2.0,
            y_min: 1.0,
            y_max: 5.0,
        })
    );
    Ok(())
}

#[test]
fn open_updates_state_and_status() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("simple.csv");
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;

    assert_eq!(state.dataset_path(), Some(path.as_path()));
    assert_eq!(state.series_count(), 1);
    assert_eq!(state.point_count(), 3);
    assert!(state.series().is_some());

    let output = state.execute("status")?;
    assert!(
        output
            .message
            .contains(&format!("dataset: {}", path.display()))
    );
    assert!(output.message.contains("points: 3"));
    assert!(output.message.contains("axis: continuous-numeric"));
    assert!(output.message.contains("data: x [0, 2] y [1, 5]"));
    Ok(())
}

#[test]
fn load_classifies_axis_from_the_x_column() -> Result<(), Box<dyn std::error::Error>> {
    let numeric = csv::load(&fixture("simple.csv"))?;
    assert_eq!(numeric.axis_kind(), AxisKind::ContinuousNumeric);
    assert_eq!(numeric.domain_key(), KeyKind::Number);

    let timestamp = csv::load(&fixture("timestamp.csv"))?;
    assert_eq!(timestamp.axis_kind(), AxisKind::ContinuousDateTime);
    assert_eq!(timestamp.domain_key(), KeyKind::Timestamp);
    assert_eq!(timestamp.len(), 2);
    Ok(())
}

#[test]
fn failed_open_leaves_state_unchanged() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("simple.csv");
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;
    let before = state.viewport();

    for name in ["missing.csv", "empty.csv", "invalid.csv"] {
        let error = state.execute(&open_command(&fixture(name)));
        assert!(matches!(error, Err(CommandError::Execution(_))));
        assert_eq!(state.dataset_path(), Some(path.as_path()));
        assert_eq!(state.point_count(), 3);
        assert_eq!(state.viewport(), before);
    }
    Ok(())
}

#[test]
fn parse_errors_include_the_line_number() {
    let error = csv::load(&fixture("invalid.csv"));
    assert!(
        matches!(&error, Err(csv::CsvError::Parse { line: 3, .. })),
        "unexpected result: {error:?}"
    );
}

#[test]
fn empty_file_is_reported_as_no_data() {
    let error = csv::load(&fixture("empty.csv"));
    assert!(matches!(error, Err(csv::CsvError::Empty)));
}

#[test]
fn open_retains_a_tabular_snapshot() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("simple.csv");
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;

    let id = DatasetId::new(1).ok_or("dataset id")?;
    let table = &state.dataset(id).ok_or("dataset")?.table;
    assert_eq!(table.columns, vec!["x", "y"]);
    assert_eq!(
        table.rows,
        vec![vec!["0", "1"], vec!["1", "3"], vec!["2", "5"]]
    );
    assert_eq!(table.x, Some(0));
    assert_eq!(table.series, vec![1]);
    Ok(())
}

#[test]
fn empty_file_leaves_no_dataset_or_table_view() {
    let mut state = CoreState::new();
    assert!(state.datasets().is_empty());

    let error = state.execute(&open_command(&fixture("empty.csv")));
    assert!(error.is_err());
    assert!(state.datasets().is_empty());
    assert!(state.view_ids().next().is_none());
}
