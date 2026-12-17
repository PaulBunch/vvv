// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Stage 1 minimal acceptance scenario at the domain-core level.
//!
//! Rendering and smooth pan/zoom are covered by the `vvv-chart` render tests;
//! this test ties the command surface, CSV parsing, logical annotations, the
//! dataset registry and focus state together.

use std::path::{Path, PathBuf};

use vvv_core::{AxisKind, CoreState, KeyboardFocus, Viewport};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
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

fn open_command(path: &Path) -> String {
    format!("open {}", quote(&path.to_string_lossy()))
}

#[test]
fn minimal_acceptance_scenario() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("timestamp.csv");
    let mut state = CoreState::new();
    state.execute(&open_command(&path))?;
    assert_eq!(state.point_count(), 2);
    assert_eq!(state.axis_kind(), Some(AxisKind::ContinuousDateTime));

    // Pan and zoom the logical viewport, then annotate in domain coordinates.
    state.execute("zoom 2")?;
    state.execute("pan 1h")?;
    state.execute("vline 2024-01-02 label=\"entry\"")?;
    state.execute("zone 2024-01-02 2024-01-03 label=\"band\"")?;
    let viewport = state.viewport();
    assert_ne!(viewport, Viewport::default());
    let annotations = state.annotations().to_vec();
    let focus_path = state.focus_snapshot();

    // Opening an ambiguous two-numeric-column file adds only a dataset,
    // switches the table panel and moves keyboard focus to the table.
    let ambiguous = fixture("simple.csv");
    let output = state.execute(&open_command(&ambiguous))?;
    assert!(output.message.contains("no view created"));
    assert_eq!(state.datasets().len(), 2);
    assert_eq!(state.focus_snapshot(), focus_path);
    assert_eq!(state.keyboard_focus(), KeyboardFocus::Table);
    assert!(state.show_table());
    assert_eq!(state.annotations(), annotations.as_slice());
    assert_eq!(state.viewport(), viewport);

    let status = state.execute("status")?;
    assert!(status.message.contains("datasets:"));
    assert!(
        status
            .message
            .contains(&format!("dataset: {}", path.display()))
    );

    // Focus snapshot round-trips independently of the removed session commands.
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(focus_path);
    assert_eq!(restored.focus_path(), state.focus_path());
    assert_eq!(restored.focus_coordinates(), "v:1");
    Ok(())
}
