// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared helpers for the command-surface tests.

use std::path::PathBuf;

use crate::*;

pub(super) type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn fixture(name: &str) -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

pub(super) fn open_command(path: &std::path::Path) -> String {
    format!("open {}", quote(&path.to_string_lossy()))
}

pub(super) fn quote(value: &str) -> String {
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

pub(super) fn temp_file(name: &str, extension: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vvv-{name}-{}.{extension}", std::process::id()))
}

pub(super) fn open_chart_dataset(
    name: &str,
    body: &str,
    y: &str,
) -> Result<CoreState, Box<dyn std::error::Error>> {
    let dataset = temp_file(name, "csv");
    std::fs::write(&dataset, body)?;
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {} x=x y={y}",
        quote(&dataset.to_string_lossy())
    ))?;
    let _ = std::fs::remove_file(&dataset);
    Ok(state)
}

pub(super) fn series_presentation(state: &CoreState, index: usize) -> &Presentation {
    state
        .data()
        .and_then(|data| data.series.get(index))
        .map(|named| &named.presentation)
        .expect("missing series presentation")
}

/// A [`ChartStyle`] with the same axis chrome on `x`, `left` and `right`.
pub(super) fn all_axes(
    visible: Option<bool>,
    line_visible: Option<bool>,
    grid: Option<bool>,
) -> ChartStyle {
    let side = AxisStyle {
        visible,
        line_visible,
        grid,
    };
    ChartStyle {
        x: side,
        left: side,
        right: side,
        ..ChartStyle::default()
    }
}

pub(super) fn open_ohlc_fixture() -> Result<CoreState, Box<dyn std::error::Error>> {
    let path = quote(&fixture("ohlc.csv").to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {path} ohlc=open,high,low,close volume=volume"
    ))?;
    Ok(state)
}
