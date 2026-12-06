// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Stage 1 minimal acceptance scenario at the domain-core level.
//!
//! Rendering and smooth pan/zoom are covered by the `vvv-chart` render tests;
//! this test ties the command surface, CSV parsing, logical annotations and the
//! session round-trip together.

use std::path::{Path, PathBuf};

use vvv_core::{AxisKind, CoreState, Viewport};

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

fn temp_session(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "vvv-acceptance-{}-{name}.session.vvv",
        std::process::id()
    ))
}

#[test]
fn minimal_acceptance_scenario() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("simple.csv");
    let mut state = CoreState::new();
    state.execute(&open_command(&path))?;
    assert_eq!(state.point_count(), 3);
    assert_eq!(state.axis_kind(), Some(AxisKind::ContinuousNumeric));

    // Pan and zoom the logical viewport, then annotate in domain coordinates.
    state.execute("zoom 2")?;
    state.execute("pan 0.25")?;
    state.execute("vline 0.5 label=\"entry\"")?;
    state.execute("zone 1 1.5 label=\"band\"")?;
    let viewport = state.viewport();
    assert_ne!(viewport, Viewport::default());
    let annotations = state.annotations().to_vec();

    let session = temp_session("roundtrip");
    state.execute(&format!("save {}", quote(&session.to_string_lossy())))?;

    // Reopening the series starts a clean session; loading the saved one
    // restores the annotations and the viewport.
    let mut restored = CoreState::new();
    restored.execute(&open_command(&path))?;
    assert!(restored.annotations().is_empty());
    restored.execute(&format!(
        "load-session {}",
        quote(&session.to_string_lossy())
    ))?;
    let _ = std::fs::remove_file(&session);

    assert_eq!(restored.point_count(), 3);
    assert_eq!(restored.annotations(), annotations.as_slice());
    assert_eq!(restored.viewport(), viewport);
    Ok(())
}
