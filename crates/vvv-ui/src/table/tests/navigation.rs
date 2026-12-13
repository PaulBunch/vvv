// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Keyboard navigation, column snapping and scroll-offset tests.

use eframe::egui;
use vvv_core::TableColumns;

use super::support::{focus_ring, frame, frame_output, frame_query, key, table, text_rects};
use crate::table::nav::{column_snap, scroll_target};
use crate::table::style::TABLE_PAD_Y;
use crate::table::{TableFilter, TableState};
use crate::theme;

#[test]
fn column_keys_snap_to_column_starts() {
    let starts = [0.0, 10.0, 20.0, 30.0];
    assert_eq!(column_snap(0.0, &starts, 15.0, true), 10.0);
    assert_eq!(column_snap(10.0, &starts, 15.0, true), 20.0);
    assert_eq!(column_snap(5.0, &starts, 15.0, false), 0.0);
    assert_eq!(
        column_snap(30.0, &starts, 15.0, true),
        15.0,
        "no next column: clamp to the right edge"
    );
}

#[test]
fn scrolling_happens_only_when_the_row_leaves_the_viewport() {
    // Viewport 100 high, rows 16 high.
    assert_eq!(scroll_target(80.0, 16.0, 100.0, 0.0, 500.0), None);
    assert_eq!(scroll_target(96.0, 16.0, 100.0, 0.0, 500.0), Some(12.0));
    assert_eq!(scroll_target(10.0, 16.0, 100.0, 20.0, 500.0), Some(10.0));
    assert_eq!(scroll_target(0.0, 16.0, 100.0, 5.0, 500.0), Some(0.0));
    assert_eq!(
        scroll_target(490.0, 16.0, 100.0, 400.0, 400.0),
        Some(400.0),
        "clamped at the content end"
    );
}

#[test]
fn keyboard_navigation_reveals_the_scroll_padding() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(40);
    let mut filter = TableFilter::default();
    let mut state = TableState::default();
    let columns = TableColumns::all_visible(data.columns.len());
    frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);

    for _ in 0..10 {
        frame_output(
            &ctx,
            &data,
            &mut filter,
            &columns,
            &mut state,
            vec![key(egui::Key::PageDown)],
        );
    }
    let bottom = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
    let last_bottom = text_rects(&bottom)
        .into_iter()
        .find(|(_, text)| text == "v39")
        .expect("last row not rendered")
        .0
        .bottom();
    assert!(
        last_bottom <= 400.0 - TABLE_PAD_Y + 0.5,
        "the bottom padding must be visible at the last row"
    );

    for _ in 0..10 {
        frame_output(
            &ctx,
            &data,
            &mut filter,
            &columns,
            &mut state,
            vec![key(egui::Key::PageUp)],
        );
    }
    let top = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
    let first_top = text_rects(&top)
        .into_iter()
        .find(|(_, text)| text == "v0")
        .expect("first row not rendered")
        .0
        .top();
    let header_bottom = theme::CHROME_HEIGHT * 2.0;
    assert!(
        first_top >= header_bottom + TABLE_PAD_Y - 0.5,
        "the top padding must be visible at the first row"
    );
}

#[test]
fn keyboard_scroll_keeps_the_focus_ring_inside_the_body() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(40);
    let mut filter = TableFilter::default();
    let mut state = TableState {
        focused: true,
        ..TableState::default()
    };
    let columns = TableColumns::all_visible(data.columns.len());
    frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);

    // Two pages land on an interior row at the bottom of the viewport.
    for _ in 0..2 {
        frame_output(
            &ctx,
            &data,
            &mut filter,
            &columns,
            &mut state,
            vec![key(egui::Key::PageDown)],
        );
    }
    let bottom = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
    let body_top = theme::CHROME_HEIGHT * 2.0;
    let ring = focus_ring(&bottom).expect("bottom focus ring not drawn");
    assert!(
        ring.top() >= body_top - 0.5 && ring.bottom() <= 400.0 + 0.5,
        "bottom focus ring clipped: {ring:?}"
    );

    // Walk back to the second row so an interior row sits at the top edge.
    while state.selected.unwrap_or(0) > 1 {
        frame_output(
            &ctx,
            &data,
            &mut filter,
            &columns,
            &mut state,
            vec![key(egui::Key::ArrowUp)],
        );
    }
    let top = frame_output(&ctx, &data, &mut filter, &columns, &mut state, vec![]);
    let ring = focus_ring(&top).expect("top focus ring not drawn");
    assert!(
        ring.top() >= body_top + 0.5 && ring.bottom() <= 400.0 + 0.5,
        "top focus ring hidden under the header separator: {ring:?}"
    );
}

#[test]
fn keys_move_the_selection_and_clamp() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(40);
    let mut filter = TableFilter::default();
    let mut state = TableState::default();

    frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![key(egui::Key::ArrowDown)],
    );
    assert_eq!(state.selected, Some(0));
    frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![key(egui::Key::ArrowDown)],
    );
    assert_eq!(state.selected, Some(1));
    frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![key(egui::Key::ArrowUp)],
    );
    assert_eq!(state.selected, Some(0));
    frame(
        &ctx,
        &data,
        &mut filter,
        &mut state,
        vec![key(egui::Key::ArrowUp)],
    );
    assert_eq!(state.selected, Some(0), "arrow up clamps at the first row");

    for _ in 0..40 {
        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![key(egui::Key::PageDown)],
        );
    }
    assert_eq!(state.selected, Some(39), "pages clamp at the last row");
    for _ in 0..40 {
        frame(
            &ctx,
            &data,
            &mut filter,
            &mut state,
            vec![key(egui::Key::PageUp)],
        );
    }
    assert_eq!(state.selected, Some(0));
}

#[test]
fn keys_navigate_only_matched_rows() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let data = table(10);
    let mut filter = TableFilter::default();
    let mut state = TableState::default();

    frame_query(
        &ctx,
        &data,
        "v1",
        &mut filter,
        &mut state,
        vec![key(egui::Key::ArrowDown)],
    );
    assert_eq!(state.selected, Some(1));
    frame_query(
        &ctx,
        &data,
        "v1",
        &mut filter,
        &mut state,
        vec![key(egui::Key::ArrowDown)],
    );
    assert_eq!(state.selected, Some(1), "no next match");
}
