// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Explicit view synchronization groups, compatibility checks, data-mutation
//! detaching and per-view accessors.

use std::path::PathBuf;

use super::support::*;
use crate::*;

fn open_simple(state: &mut CoreState) -> Result<ViewId, Box<dyn std::error::Error>> {
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    Ok(state
        .focus_path()
        .view
        .ok_or_else(|| std::io::Error::other("view"))?)
}

fn open_temp_xy(
    state: &mut CoreState,
    name: &str,
    body: &str,
) -> Result<(PathBuf, ViewId), Box<dyn std::error::Error>> {
    let path = temp_file(name, "csv");
    std::fs::write(&path, body)?;
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;
    let view = state
        .focus_path()
        .view
        .ok_or_else(|| std::io::Error::other("view"))?;
    Ok((path, view))
}

fn cleanup(paths: &[PathBuf]) {
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn recording_without_a_group_only_writes_the_source_view() -> TestResult {
    let mut state = CoreState::new();
    let one = open_simple(&mut state)?;
    let two = open_simple(&mut state)?;
    assert!(state.sync_groups().is_empty());
    assert_eq!(state.view_sync_scope_for(one), SyncScope::none());
    assert_eq!(state.view_sync_scope_for(two), SyncScope::none());

    let peer_before = state.view_view_state_for(two);
    let revision = state.viewport_revision();
    let live = ViewState {
        x: AxisView::manual(10.0, 20.0),
        left: AxisView::manual(1.0, 2.0),
        right: AxisView::manual(3.0, 4.0),
    };
    state.record_engine_view_state_for(one, live);
    assert_eq!(state.view_view_state_for(one), live);
    assert_eq!(state.view_view_state_for(two), peer_before);
    assert_eq!(state.viewport_revision(), revision);
    Ok(())
}

#[test]
fn explicit_group_syncs_x_only_without_echo_or_oscillation() -> TestResult {
    let mut state = CoreState::new();
    let one = open_simple(&mut state)?;
    let two = open_simple(&mut state)?;
    let focus = state.focus_snapshot();

    let output = state.execute("view-sync view=1,2")?;
    assert!(output.message.contains("axes=x"), "{}", output.message);
    assert_eq!(state.focus_snapshot(), focus);
    assert_eq!(
        state.sync_groups(),
        [SyncGroup {
            members: vec![one, two],
            scope: SyncScope::x_axis(),
        }]
    );
    assert_eq!(state.view_sync_scope_for(one), SyncScope::x_axis());

    let peer_before = state.view_view_state_for(two);
    let revision = state.viewport_revision();
    let live = ViewState {
        x: AxisView::manual(10.0, 20.0),
        left: AxisView::manual(1.0, 2.0),
        right: AxisView::manual(3.0, 4.0),
    };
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

    // A peer source propagates X back, but its value axes never echo to the
    // original source.
    let source_before = state.view_view_state_for(one);
    let peer_live = ViewState {
        x: AxisView::manual(30.0, 40.0),
        left: AxisView::manual(5.0, 6.0),
        right: AxisView::manual(7.0, 8.0),
    };
    state.record_engine_view_state_for(two, peer_live);
    assert_eq!(state.view_view_state_for(two), peer_live);
    let source = state.view_view_state_for(one);
    assert_eq!(source.x, peer_live.x);
    assert_eq!(source.left, source_before.left);
    assert_eq!(source.right, source_before.right);
    assert_eq!(state.viewport_revision(), revision + 2);
    state.record_engine_view_state_for(two, peer_live);
    assert_eq!(state.viewport_revision(), revision + 2);

    // Pan/zoom commands and viewport ranges do not change group membership.
    state.execute("range 0 5 view=1")?;
    state.execute("zoom 2 view=2")?;
    state.execute("pan 1 view=1")?;
    assert_eq!(
        state.sync_groups(),
        [SyncGroup {
            members: vec![one, two],
            scope: SyncScope::x_axis(),
        }]
    );
    Ok(())
}

#[test]
fn view_sync_validation_rejects_invalid_requests_atomically() -> TestResult {
    let mut state = CoreState::new();
    let one = open_simple(&mut state)?;
    let two = open_simple(&mut state)?;
    state.execute("view-sync view=1,2")?;
    state.execute(&format!(
        "{} x=date y=close",
        open_command(&fixture("timestamp.csv"))
    ))?;
    let timestamp_view = state.focus_path().view.ok_or("timestamp view")?;
    let empty = state.create_view();
    let groups_before = state.sync_groups().to_vec();
    let focus_before = state.focus_snapshot();

    let cases: &[(&str, &str)] = &[
        ("view-sync", "missing view="),
        ("view-sync view=1", "at least two"),
        ("view-sync view=1,1", "at least two"),
        ("view-sync view=abc", "invalid view id"),
        ("view-sync view=1,9", "unknown view"),
        ("view-sync view=1,2 extra", "unexpected argument"),
        ("view-sync view=1,2 bogus=1", "unknown option"),
        (
            "view-sync view=1,2 enabled=maybe",
            "enabled must be true or false",
        ),
        ("view-sync view=1,2 axes=left", "value-axis"),
        ("view-sync view=1,2 axes=right", "value-axis"),
        ("view-sync view=1,2 axes=y", "value-axis"),
        ("view-sync view=1,2 axes=all", "value-axis"),
        ("view-sync view=1,2 axes=bottom", "unsupported axes"),
        ("view-sync view=1,2 axes=", "axes= needs at least one item"),
        (
            &format!("view-sync view=1,{}", empty.get()),
            "has no series",
        ),
        (
            &format!("view-sync view=1,{}", timestamp_view.get()),
            "incompatible X axis kinds",
        ),
    ];
    for (line, needle) in cases {
        let error = state.execute(line).expect_err(line);
        assert!(
            error.to_string().contains(needle),
            "`{line}`: expected `{needle}`, got `{error}`"
        );
        assert_eq!(state.sync_groups(), groups_before.as_slice(), "{line}");
        assert_eq!(state.focus_snapshot(), focus_before, "{line}");
    }
    assert_eq!(
        state.sync_groups()[0].members,
        [one, two],
        "failed commands leave existing groups untouched"
    );
    Ok(())
}

#[test]
fn sync_group_requires_intersection_over_the_whole_composition() -> TestResult {
    let mut state = CoreState::new();
    let (path_a, a) = open_temp_xy(&mut state, "sync-range-a", "x,y\n0,1\n10,2\n")?;
    let (path_b, b) = open_temp_xy(&mut state, "sync-range-b", "x,y\n5,1\n15,2\n")?;
    let (path_c, c) = open_temp_xy(&mut state, "sync-range-c", "x,y\n12,1\n20,2\n")?;
    let (path_d, d) = open_temp_xy(&mut state, "sync-range-d", "x,y\n10,1\n20,2\n")?;
    let paths = [path_a, path_b, path_c, path_d];

    // Ranges come from data, not the current viewport.
    state.execute(&format!("range 100 200 view={}", a.get()))?;
    state.execute(&format!("view-sync view={},{}", a.get(), b.get()))?;
    assert_eq!(state.sync_groups()[0].members, [a, b]);

    // c intersects b but not a, so the three-view composition has no common X.
    let error = state
        .execute(&format!(
            "view-sync view={},{},{}",
            a.get(),
            b.get(),
            c.get()
        ))
        .expect_err("no common intersection");
    assert!(error.to_string().contains("do not intersect"), "{error}");
    assert_eq!(state.sync_groups()[0].members, [a, b]);

    // b and c intersect, replacing the b membership and dissolving {a}.
    state.execute(&format!("view-sync view={},{}", b.get(), c.get()))?;
    assert_eq!(state.sync_groups().len(), 1);
    assert_eq!(state.sync_groups()[0].members, [b, c]);
    assert_eq!(state.view_sync_scope_for(a), SyncScope::none());

    // Closed-interval touching is accepted: a ends at 10 and d starts at 10.
    state.execute(&format!("view-sync view={},{}", a.get(), d.get()))?;
    assert_eq!(state.sync_groups().len(), 2);
    assert_eq!(state.sync_groups()[0].members, [a, d]);
    assert_eq!(state.sync_groups()[1].members, [b, c]);

    // Independent groups do not leak viewport updates into each other.
    let live = ViewState {
        x: AxisView::manual(4.0, 6.0),
        left: AxisView::manual(1.0, 2.0),
        right: AxisView::manual(3.0, 4.0),
    };
    let b_before = state.view_view_state_for(b);
    let c_before = state.view_view_state_for(c);
    state.record_engine_view_state_for(a, live);
    assert_eq!(state.view_view_state_for(d).x, live.x);
    assert_eq!(state.view_view_state_for(b).x, b_before.x);
    assert_eq!(state.view_view_state_for(c).x, c_before.x);

    cleanup(&paths);
    Ok(())
}

#[test]
fn view_sync_is_declarative_and_disable_dissolves_groups() -> TestResult {
    let mut state = CoreState::new();
    let one = open_simple(&mut state)?;
    let two = open_simple(&mut state)?;
    let three = open_simple(&mut state)?;
    let four = open_simple(&mut state)?;
    let focus = state.focus_snapshot();

    state.execute("view-sync view=1,2")?;
    assert_eq!(state.sync_groups()[0].members, [one, two]);

    // New composition detaches the selected views from former groups.
    state.execute("view-sync view=2,3")?;
    assert_eq!(state.sync_groups().len(), 1);
    assert_eq!(state.sync_groups()[0].members, [two, three]);
    assert_eq!(state.view_sync_scope_for(one), SyncScope::none());

    // Full composition replaces the group; duplicates collapse.
    state.execute("view-sync view=1,2,3,2")?;
    assert_eq!(state.sync_groups().len(), 1);
    assert_eq!(state.sync_groups()[0].members, [one, two, three]);

    // A subset re-declaration removes the unlisted member.
    state.execute("view-sync view=2,3")?;
    assert_eq!(state.sync_groups()[0].members, [two, three]);
    assert_eq!(state.view_sync_scope_for(one), SyncScope::none());

    // Two explicit groups can coexist.
    state.execute("view-sync view=1,4")?;
    assert_eq!(state.sync_groups().len(), 2);
    assert_eq!(state.sync_groups()[0].members, [one, four]);
    assert_eq!(state.sync_groups()[1].members, [two, three]);

    // Disabling one member detaches it and dissolves a one-member group.
    state.execute("view-sync view=2 enabled=false")?;
    assert_eq!(state.sync_groups().len(), 1);
    assert_eq!(state.sync_groups()[0].members, [one, four]);
    assert_eq!(state.view_sync_scope_for(two), SyncScope::none());
    assert_eq!(state.view_sync_scope_for(three), SyncScope::none());

    // Disabling is idempotent.
    state.execute("view-sync view=2 enabled=no")?;
    state.execute("view-sync view=1,4 enabled=0")?;
    assert!(state.sync_groups().is_empty());
    state.execute("view-sync view=1,4 enabled=false")?;
    assert!(state.sync_groups().is_empty());

    // Boolean synonyms and case-insensitive axes are accepted.
    state.execute("view-sync view=1,2 axes=X enabled=yes")?;
    assert_eq!(
        state.sync_groups(),
        [SyncGroup {
            members: vec![one, two],
            scope: SyncScope::x_axis(),
        }]
    );
    assert_eq!(state.focus_snapshot(), focus, "view-sync never moves focus");
    Ok(())
}

#[test]
fn series_remove_detaches_empty_view_and_does_not_rejoin_automatically() -> TestResult {
    let mut state = CoreState::new();
    let one = open_simple(&mut state)?;
    let two = open_simple(&mut state)?;
    state.execute("view-sync view=1,2")?;

    let output = state.execute(&format!("series-remove view={} series=1", one.get()))?;
    assert!(output.message.contains("detached"), "{}", output.message);
    assert!(output.message.contains("dissolved"), "{}", output.message);
    assert!(state.sync_groups().is_empty());
    assert_eq!(state.view_sync_scope_for(one), SyncScope::none());
    assert!(!state.view_series_for(two).is_empty());

    // Restoring compatible data does not rejoin the old group.
    let output = state.execute(&format!("series-add view={} dataset=1 x=x y=y", one.get()))?;
    assert!(!output.message.contains("sync:"), "{}", output.message);
    assert!(state.sync_groups().is_empty());

    // Compatibility still permits an explicit new group.
    let output = state.execute("view-sync view=1,2")?;
    assert!(output.message.contains("sync group"), "{}", output.message);
    assert_eq!(state.sync_groups()[0].members, [one, two]);
    Ok(())
}

#[test]
fn series_mutations_keep_compatible_groups_and_detach_incompatible_views() -> TestResult {
    let path = temp_file("sync-series-kinds", "csv");
    std::fs::write(&path, "x,label,y,z,w\n0,a,1,10,100\n10,b,2,20,200\n")?;
    let open = format!("{} x=x y=y", open_command(&path));
    let mut state = CoreState::new();
    state.execute(&open)?;
    let one = state.focus_path().view.ok_or("one")?;
    state.execute(&open)?;
    let two = state.focus_path().view.ok_or("two")?;
    state.execute("series-add view=1 dataset=1 x=x y=z")?;
    state.execute("view-sync view=1,2")?;

    // Removing one of two series keeps the same X domain and the group.
    let output = state.execute("series-remove view=1 series=1")?;
    assert!(!output.message.contains("detached"), "{}", output.message);
    assert_eq!(state.sync_groups()[0].members, [one, two]);

    // Adding a series with a categorical X column makes the view's X kinds
    // mixed; the changed view detaches while the peer keeps its data.
    let output = state.execute("series-add view=1 dataset=1 x=label y=w")?;
    assert!(output.message.contains("detached"), "{}", output.message);
    assert!(state.sync_groups().is_empty());
    assert_eq!(state.view_series_for(two).len(), 1);

    let _ = std::fs::remove_file(path);
    Ok(())
}

#[test]
fn open_replace_revalidates_groups_and_never_auto_rejoins() -> TestResult {
    let mut state = CoreState::new();
    let (path_a, a) = open_temp_xy(&mut state, "sync-replace-a", "x,y\n0,1\n10,2\n")?;
    let (path_a_again, b) = open_temp_xy(&mut state, "sync-replace-b", "x,y\n0,1\n10,2\n")?;
    let (path_b, _) = open_temp_xy(&mut state, "sync-replace-c", "x,y\n20,1\n30,2\n")?;
    state.execute("view-sync view=1,2")?;
    let focus = state.focus_snapshot();

    // A compatible replacement preserves the active group.
    let output = state.execute(&format!(
        "{} x=x y=y place=replace view={}",
        open_command(&path_a),
        a.get()
    ))?;
    assert!(!output.message.contains("sync:"), "{}", output.message);
    assert_eq!(state.sync_groups()[0].members, [a, b]);

    // A disjoint replacement succeeds but detaches the changed view.
    let output = state.execute(&format!(
        "{} x=x y=y place=replace view={}",
        open_command(&path_b),
        a.get()
    ))?;
    assert!(output.message.contains("detached"), "{}", output.message);
    assert!(output.message.contains("dissolved"), "{}", output.message);
    assert!(state.sync_groups().is_empty());
    assert_eq!(state.focus_snapshot(), focus);
    assert_eq!(state.view_sync_scope_for(b), SyncScope::none());

    // Reopening compatible data again does not restore the group.
    let output = state.execute(&format!(
        "{} x=x y=y place=replace view={}",
        open_command(&path_a_again),
        a.get()
    ))?;
    assert!(!output.message.contains("sync:"), "{}", output.message);
    assert!(state.sync_groups().is_empty());

    cleanup(&[path_a, path_a_again, path_b]);
    Ok(())
}

#[test]
fn remove_view_removes_membership_and_dissolves_short_groups() -> TestResult {
    let mut state = CoreState::new();
    let one = open_simple(&mut state)?;
    let two = open_simple(&mut state)?;
    let three = open_simple(&mut state)?;
    state.execute("view-sync view=1,2,3")?;

    state.remove_view(one)?;
    assert_eq!(state.sync_groups()[0].members, [two, three]);
    state.remove_view(three)?;
    assert!(state.sync_groups().is_empty());
    Ok(())
}

#[test]
fn categorical_sync_is_rejected_and_disable_is_idempotent() -> TestResult {
    let mut state = CoreState::new();
    let open = format!(
        "{} x=name y=value",
        open_command(&fixture("categories.csv"))
    );
    state.execute(&open)?;
    state.execute(&open)?;
    let error = state
        .execute("view-sync view=1,2")
        .expect_err("categorical sync must be rejected");
    assert!(error.to_string().contains("categorical"), "{error}");
    assert!(state.sync_groups().is_empty());
    state.execute("view-sync view=1,2 enabled=false")?;
    assert!(state.sync_groups().is_empty());
    Ok(())
}

#[test]
fn status_reports_active_sync_groups() -> TestResult {
    let mut state = CoreState::new();
    let one = open_simple(&mut state)?;
    let two = open_simple(&mut state)?;
    state.execute("view-sync view=1,2")?;
    let output = state.execute("status")?;
    assert!(
        output.message.contains("\nsync: 1,2 axes=x"),
        "{}",
        output.message
    );
    let Some(Payload::Status(report)) = output.payload else {
        return Err("missing status payload".into());
    };
    assert_eq!(
        report.sync_groups,
        [SyncGroup {
            members: vec![one, two],
            scope: SyncScope::x_axis(),
        }]
    );
    state.execute("view-sync view=1,2 enabled=false")?;
    let output = state.execute("status")?;
    assert!(!output.message.contains("\nsync:"), "{}", output.message);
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
