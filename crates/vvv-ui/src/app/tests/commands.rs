// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Command-line execution tests: outcomes, errors and `;` sequences.

use vvv_core::{CoreState, KeyboardFocus, ViewKind};

use crate::app::command_line::apply_line_collect;
use crate::app::input::apply_line;

use super::support::quote;

#[test]
fn help_opens_overlay_without_echoing_its_first_line_in_status() {
    let mut core = CoreState::new();
    let mut status = String::from("previous");

    let outcome = apply_line_collect(&mut core, &mut status, "help");
    assert!(
        outcome
            .overlay
            .as_deref()
            .is_some_and(|text| text.contains("open"))
    );
    assert!(status.is_empty(), "status: {status}");
}

#[test]
fn apply_line_reports_success_and_quit() {
    let mut core = CoreState::new();
    let mut status = String::new();
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));

    assert!(!apply_line(
        &mut core,
        &mut status,
        &format!("open {} x=x y=y", quote(&path))
    ));
    assert_eq!(status, format!("opened {path}"));
    assert_eq!(core.point_count(), 3);

    assert!(apply_line(&mut core, &mut status, "quit"));
    assert_eq!(status, "quit");
}

#[test]
fn apply_line_reports_errors() {
    let mut core = CoreState::new();
    let mut status = String::new();

    assert!(!apply_line(&mut core, &mut status, "bogus"));
    assert!(status.starts_with("error:"));
}

#[test]
fn apply_line_runs_semicolon_sequences_and_stops_at_quit() {
    let mut core = CoreState::new();
    core.create_view();
    let mut status = String::new();

    assert!(!apply_line(
        &mut core,
        &mut status,
        "vline 1; bogus; vline 2"
    ));
    assert_eq!(core.annotations().len(), 2);
    assert!(status.contains("vertical line at 1"));
    assert!(status.contains("error:"));
    assert!(status.contains("vertical line at 2"));

    assert!(apply_line(&mut core, &mut status, "vline 3; quit; vline 4"));
    assert_eq!(core.annotations().len(), 3);
    assert_eq!(status, "vertical line at 3; quit");
}

#[test]
fn apply_line_reports_dataset_only_open() {
    let mut core = CoreState::new();
    let mut status = String::new();
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));

    assert!(!apply_line(
        &mut core,
        &mut status,
        &format!("open {}", quote(&path))
    ));
    assert_eq!(
        status,
        format!("opened {path}: dataset 1 added; table view 1 created")
    );
    assert_eq!(core.point_count(), 0);
    let table = core.focus_path().view.expect("table view");
    assert_eq!(core.view_kind_for(table), Some(ViewKind::Table));
    assert!(core.view_table_for(table).is_some());
    assert_eq!(core.keyboard_focus(), KeyboardFocus::Table);
    assert_eq!(core.focus_coordinates(), "v:1");

    assert!(!apply_line(
        &mut core,
        &mut status,
        &format!("open {}", quote(&path))
    ));
    assert_eq!(
        status,
        format!("opened {path}: dataset 1 reused; table view 2 created")
    );
    assert_eq!(core.focus_coordinates(), "v:2");
}
