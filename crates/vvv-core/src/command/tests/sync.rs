// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View synchronization, per-view accessors and sync scope tests.

use super::support::*;
use crate::*;

#[test]
fn sync_propagates_x_and_leaves_value_axes_independent() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let two = state.focus_path().view.ok_or("view two")?;
    assert_eq!(state.focus_path().view, Some(two));
    let peer_before = state.view_view_state_for(two);

    let live = ViewState {
        x: AxisView::manual(10.0, 20.0),
        left: AxisView::manual(1.0, 2.0),
        right: AxisView::manual(3.0, 4.0),
    };
    let revision = state.viewport_revision();
    state.record_engine_view_state_for(one, live);
    assert_eq!(state.view_view_state_for(one), live);
    let peer = state.view_view_state_for(two);
    assert_eq!(peer.x, live.x);
    assert_eq!(peer.left, peer_before.left);
    assert_eq!(peer.right, peer_before.right);
    assert_eq!(state.viewport_revision(), revision + 1);

    // Recording the same live state changes nothing and does not bump again.
    state.record_engine_view_state_for(one, live);
    assert_eq!(state.viewport_revision(), revision + 1);

    // A peer recording its own state never echoes its Y back to the source.
    let peer_live = ViewState {
        x: live.x,
        left: AxisView::manual(5.0, 6.0),
        right: AxisView::manual(7.0, 8.0),
    };
    state.record_engine_view_state_for(two, peer_live);
    let source = state.view_view_state_for(one);
    assert_eq!(source.x, live.x);
    assert_eq!(source.left, live.left);
    assert_eq!(source.right, live.right);
    assert_eq!(state.viewport_revision(), revision + 1);
    Ok(())
}

#[test]
fn sync_scope_flags_and_axis_kind_gate_propagation() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("one")?;
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let two = state.focus_path().view.ok_or("two")?;
    state.execute(&format!(
        "{} x=date y=close",
        open_command(&fixture("timestamp.csv"))
    ))?;
    let three = state.focus_path().view.ok_or("three")?;
    let two_before = state.view_view_state_for(two);
    let three_before = state.view_view_state_for(three);

    state.set_view_sync_scope_for(
        one,
        SyncScope {
            x: false,
            left: false,
            right: true,
        },
    );
    let live = ViewState {
        x: AxisView::manual(10.0, 20.0),
        left: AxisView::manual(1.0, 2.0),
        right: AxisView::manual(30.0, 40.0),
    };
    state.record_engine_view_state_for(one, live);
    let peer = state.view_view_state_for(two);
    assert_eq!(peer.x, two_before.x, "x disabled");
    assert_eq!(peer.left, two_before.left, "left disabled");
    assert_eq!(peer.right, live.right, "right enabled");

    // Same-kind peer syncs; a different AxisKind view stays untouched.
    state.set_view_sync_scope_for(one, SyncScope::default());
    let x = AxisView::manual(50.0, 60.0);
    let updated = ViewState {
        x,
        left: live.left,
        right: live.right,
    };
    state.record_engine_view_state_for(one, updated);
    assert_eq!(state.view_view_state_for(two).x, x);
    assert_eq!(state.view_view_state_for(two).left, two_before.left);
    assert_eq!(state.view_view_state_for(three), three_before);

    // The focused-view wrapper writes the focused view (view 3) and does not
    // sync across incompatible kinds.
    state.record_engine_view_state(updated);
    assert_eq!(state.view_view_state_for(three), updated);
    assert_eq!(state.view_view_state_for(two).x, x);
    assert_eq!(state.view_view_state_for(two).right, live.right);
    Ok(())
}

#[test]
fn per_view_accessors_report_data_and_ohlc_kind() -> TestResult {
    let mut state = CoreState::new();
    let missing = ViewId::new(99).ok_or("id")?;
    assert!(state.view_data_for(missing).is_none());
    assert!(!state.view_is_ohlc(missing));

    let empty = state.create_view();
    assert!(state.view_data_for(empty).is_some_and(Dataset::is_empty));
    assert!(!state.view_is_ohlc(empty));
    assert!(state.view_panes(empty).is_empty());

    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let generic = state.focus_path().view.ok_or("generic")?;
    assert_eq!(
        state
            .view_data_for(generic)
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["y"])
    );
    assert!(!state.view_is_ohlc(generic));

    let ohlc = open_ohlc_fixture()?;
    let bars = ohlc.focus_path().view.ok_or("bars")?;
    assert!(ohlc.view_is_ohlc(bars));
    assert_eq!(
        ohlc.view_data_for(bars)
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["ohlc"])
    );
    assert_eq!(ohlc.view_panes(bars), [PRIMARY_PANE]);
    Ok(())
}
