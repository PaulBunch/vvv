// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

use super::*;

use crate::Viewport;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn quote(path: &str) -> String {
    format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
}

fn open_series(state: &mut CoreState) -> TestResult {
    state.execute(&format!(
        "open {} x=x y=y place=replace",
        quote(&fixture("simple.csv"))
    ))?;
    Ok(())
}

#[test]
fn open_creates_focuses_and_reuses_the_root_view() -> TestResult {
    let mut state = CoreState::new();
    assert_eq!(state.focus_path().view, None);
    assert_eq!(state.focus_coordinates(), "");
    assert!(matches!(
        state.resolve_view(None),
        Err(FocusError::NoFocusedView)
    ));

    open_series(&mut state)?;
    assert_eq!(state.focus_path().view, Some(ViewId(1)));
    assert_eq!(state.focus_coordinates(), "v:1");
    assert_eq!(state.resolve_view(None)?, ViewId(1));

    // `open place=replace` replaces content of the focused view; focus and id stay.
    state.execute(&format!(
        "open {} x=x y=y place=replace",
        quote(&fixture("simple.csv"))
    ))?;
    assert_eq!(state.focus_path().view, Some(ViewId(1)));
    assert_eq!(
        state.focus_state().view_ids().collect::<Vec<_>>(),
        [ViewId(1)]
    );
    Ok(())
}

#[test]
fn ohlc_open_sets_the_primary_pane() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {} ohlc=open,high,low,close volume=volume",
        quote(&fixture("ohlc.csv"))
    ))?;
    assert_eq!(state.focus_coordinates(), "v:1");
    assert_eq!(state.focus_state().active_pane(), Some(PRIMARY_PANE));

    // Replacement keeps the view type and rejects an incompatible mapping.
    let error = state
        .execute(&format!(
            "open {} x=x y=y place=replace",
            quote(&fixture("simple.csv"))
        ))
        .expect_err("chart view rejects plot mapping");
    assert!(error.to_string().contains("chart view"), "{error}");
    assert_eq!(state.focus_state().active_pane(), Some(PRIMARY_PANE));

    // An empty view has no chart pane.
    state.execute("view-add")?;
    assert_eq!(state.focus_coordinates(), "v:2");
    assert_eq!(state.focus_state().active_pane(), None);
    open_series(&mut state)?;
    assert_eq!(state.focus_coordinates(), "v:2");
    assert_eq!(state.focus_state().active_pane(), None);
    Ok(())
}

#[test]
fn failed_open_does_not_create_a_view() {
    let mut state = CoreState::new();
    let missing = fixture("missing.csv");
    assert!(state.execute(&format!("open {}", quote(&missing))).is_err());
    assert_eq!(state.focus_path().view, None);
    assert_eq!(state.focus_coordinates(), "");
}

#[test]
fn view_ids_are_monotonic_and_never_reused() -> TestResult {
    let mut state = CoreState::new();
    assert_eq!(state.create_view().get(), 1);
    let two = state.create_view();
    assert_eq!(two.get(), 2);
    assert_eq!(state.focus_path().view, Some(two));

    state.remove_view(two)?;
    assert_eq!(state.focus_path().view, Some(ViewId(1)));
    let three = state.create_view();
    assert_eq!(three.get(), 3, "removed ids are not reused");
    assert_eq!(state.focus_path().view, Some(three));

    state.remove_view(three)?;
    state.remove_view(ViewId(1))?;
    assert_eq!(state.focus_path().view, None);
    assert_eq!(state.create_view().get(), 4);
    Ok(())
}

#[test]
fn moving_a_view_keeps_ids_and_focus() -> TestResult {
    let mut state = CoreState::new();
    let one = state.create_view();
    let two = state.create_view();
    let three = state.create_view();
    state.activate_view(one)?;
    let before = state.focus_snapshot();

    state.move_view(three, 0)?;
    assert_eq!(state.focus_path().view, Some(one));
    assert_eq!(
        state.focus_state().view_ids().collect::<Vec<_>>(),
        [three, one, two]
    );
    assert_eq!(state.focus_snapshot().active, before.active);
    assert_eq!(state.focus_snapshot().next_view_id, before.next_view_id);
    Ok(())
}

#[test]
fn activation_updates_mru_and_restores_the_remembered_pane() -> TestResult {
    let mut state = CoreState::new();
    let one = state.create_view();
    let two = state.create_view();
    state.set_view_active_pane(one, Some(PaneId(2)))?;
    state.activate_view(one)?;
    assert_eq!(state.focus_coordinates(), "v:1 p:2");
    assert_eq!(state.focus_state().mru(), &[one, two]);

    state.activate_view(two)?;
    assert_eq!(state.focus_path().view, Some(two));
    assert_eq!(state.focus_state().active_pane(), None);
    assert_eq!(state.focus_state().mru(), &[two, one]);

    state.activate_view(one)?;
    assert_eq!(state.focus_state().active_pane(), Some(PaneId(2)));
    state.set_view_active_pane(one, Some(PRIMARY_PANE))?;
    assert_eq!(state.focus_coordinates(), "v:1");
    assert!(matches!(
        state.activate_view(ViewId(9)),
        Err(FocusError::UnknownView(ViewId(9)))
    ));
    Ok(())
}

#[test]
fn remove_focused_falls_back_to_mru_then_neighbours_then_none() -> TestResult {
    let mut state = CoreState::new();
    let one = state.create_view();
    let two = state.create_view();
    let three = state.create_view();

    // MRU first: activate 1, 3, 2 -> removing 2 picks 3.
    state.activate_view(one)?;
    state.activate_view(three)?;
    state.activate_view(two)?;
    state.remove_view(two)?;
    assert_eq!(state.focus_path().view, Some(three));

    // Removing a non-focused view leaves focus unchanged.
    state.remove_view(one)?;
    assert_eq!(state.focus_path().view, Some(three));

    // No MRU alternative: right neighbour, then left, then none.
    let snapshot = FocusSnapshot {
        next_view_id: 4,
        views: vec![
            ViewFocusSnapshot {
                id: ViewId(1),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
            ViewFocusSnapshot {
                id: ViewId(2),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
            ViewFocusSnapshot {
                id: ViewId(3),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
        ],
        active: FocusPath {
            view: Some(ViewId(2)),
            pane: None,
        },
        mru: vec![ViewId(2)],
        layout: None,
    };
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(snapshot);
    assert_eq!(restored.focus_path().view, Some(ViewId(2)));
    restored.remove_view(ViewId(2))?;
    assert_eq!(restored.focus_path().view, Some(ViewId(3)));

    let snapshot = FocusSnapshot {
        next_view_id: 3,
        views: vec![
            ViewFocusSnapshot {
                id: ViewId(1),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
            ViewFocusSnapshot {
                id: ViewId(2),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
        ],
        active: FocusPath {
            view: Some(ViewId(2)),
            pane: None,
        },
        mru: vec![ViewId(2)],
        layout: None,
    };
    restored.restore_focus_snapshot(snapshot);
    restored.remove_view(ViewId(2))?;
    assert_eq!(restored.focus_path().view, Some(ViewId(1)));

    restored.remove_view(ViewId(1))?;
    assert_eq!(restored.focus_path().view, None);
    assert_eq!(restored.focus_coordinates(), "");
    Ok(())
}

#[test]
fn view_selector_resolves_without_moving_focus_and_never_falls_back() -> TestResult {
    let mut state = CoreState::new();
    let one = state.create_view();
    let two = state.create_view();
    let three = state.create_view();
    state.activate_view(three)?;
    let before = state.focus_snapshot();

    assert_eq!(state.resolve_view(None)?, three);
    assert_eq!(state.resolve_view(Some("1"))?, one);
    assert_eq!(state.resolve_view(Some("2"))?, two);
    assert_eq!(state.resolve_view(Some("03"))?, three);
    assert_eq!(state.focus_snapshot(), before, "view= never moves focus");

    assert!(matches!(
        state.resolve_view(Some("9")),
        Err(FocusError::UnknownView(ViewId(9)))
    ));
    assert_eq!(state.focus_snapshot(), before, "no fallback mutation");
    for bad in ["", "0", "abc", "-1", "+1", "1.0", "99999999999"] {
        assert!(
            matches!(
                state.resolve_view(Some(bad)),
                Err(FocusError::InvalidViewSelector(_))
            ),
            "{bad}"
        );
        assert_eq!(state.focus_snapshot(), before);
    }
    Ok(())
}

#[test]
fn preview_and_viewport_updates_are_no_ops_on_the_focus_path() -> TestResult {
    let mut state = CoreState::new();
    open_series(&mut state)?;
    let before = state.focus_snapshot();

    // Picker preview resolves a target without touching core focus.
    assert_eq!(state.resolve_view(Some("1"))?, ViewId(1));
    // Wheel/pan feedback updates the viewport, not the focus path.
    state.record_engine_viewport(Viewport {
        x_min: 0.0,
        x_max: 4.0,
        y_min: 0.0,
        y_max: 6.0,
    });
    state.record_engine_view_state(crate::ViewState::default());
    assert_eq!(state.focus_snapshot(), before);

    // Transient keyboard focus does not change the path either.
    state.enter_keyboard_focus(KeyboardFocus::CommandBar);
    state.enter_keyboard_focus(KeyboardFocus::Modal);
    assert_eq!(state.focus_snapshot(), before);
    Ok(())
}

#[test]
fn keyboard_focus_restores_without_changing_the_focus_path() -> TestResult {
    let mut state = CoreState::new();
    open_series(&mut state)?;
    let path = state.focus_snapshot();
    assert_eq!(state.keyboard_focus(), KeyboardFocus::Chart);

    state.enter_keyboard_focus(KeyboardFocus::CommandBar);
    assert_eq!(state.keyboard_focus(), KeyboardFocus::CommandBar);
    assert_eq!(state.focus_snapshot(), path);

    state.enter_keyboard_focus(KeyboardFocus::Picker);
    state.restore_keyboard_focus();
    assert_eq!(state.keyboard_focus(), KeyboardFocus::CommandBar);
    state.restore_keyboard_focus();
    assert_eq!(state.keyboard_focus(), KeyboardFocus::Chart);
    assert_eq!(state.focus_snapshot(), path);

    // Restoring with an empty stack is a no-op.
    state.restore_keyboard_focus();
    assert_eq!(state.keyboard_focus(), KeyboardFocus::Chart);
    Ok(())
}

#[test]
fn focus_snapshot_round_trips_through_json() -> TestResult {
    let mut state = CoreState::new();
    open_series(&mut state)?;
    let one = ViewId(1);
    let two = state.create_view();
    state.set_view_active_pane(two, Some(PaneId(2)))?;
    state.activate_view(one)?;

    let json = serde_json::to_string(&state.focus_snapshot())?;
    let snapshot: FocusSnapshot = serde_json::from_str(&json)?;
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(snapshot);

    assert_eq!(restored.focus_path(), state.focus_path());
    assert_eq!(
        restored.focus_state().view_ids().collect::<Vec<_>>(),
        [one, two]
    );
    assert_eq!(restored.focus_state().mru(), state.focus_state().mru());
    assert_eq!(restored.focus_state().next_view_id(), 3);
    restored.activate_view(two)?;
    assert_eq!(restored.focus_state().active_pane(), Some(PaneId(2)));
    assert_eq!(restored.create_view().get(), 3, "ids stay unique");

    // Transient state is not persisted.
    state.set_keyboard_focus(KeyboardFocus::Modal);
    assert!(!json.contains("modal") && !json.contains("keyboard"));
    Ok(())
}

#[test]
fn restoring_missing_targets_falls_back_deterministically() -> TestResult {
    let snapshot = FocusSnapshot {
        next_view_id: 2,
        views: vec![
            ViewFocusSnapshot {
                id: ViewId(1),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
            ViewFocusSnapshot {
                id: ViewId(4),
                active_pane: Some(PaneId(2)),
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
        ],
        active: FocusPath {
            view: ViewId::new(9),
            pane: None,
        },
        mru: vec![ViewId(9), ViewId(4), ViewId(4)],
        layout: None,
    };
    let restored = FocusState::from_snapshot(snapshot);
    assert_eq!(restored.focused_view(), Some(ViewId(4)), "MRU fallback");
    assert_eq!(restored.active_pane(), Some(PaneId(2)));
    assert_eq!(restored.next_view_id(), 5, "next id stays above max");
    assert_eq!(restored.mru(), &[ViewId(4)]);

    // No MRU target: first available view.
    let snapshot = FocusSnapshot {
        next_view_id: 1,
        views: vec![
            ViewFocusSnapshot {
                id: ViewId(3),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
            ViewFocusSnapshot {
                id: ViewId(2),
                active_pane: None,
                kind: ViewKind::Plot,
                cursor: CursorSettings::default(),
            },
        ],
        active: FocusPath {
            view: ViewId::new(9),
            pane: None,
        },
        mru: Vec::new(),
        layout: None,
    };
    let restored = FocusState::from_snapshot(snapshot);
    assert_eq!(restored.focused_view(), Some(ViewId(3)));
    assert_eq!(restored.next_view_id(), 4);

    // Empty views: focus absent until the first open creates a view.
    let restored = FocusState::from_snapshot(FocusSnapshot::default());
    assert_eq!(restored.focused_view(), None);
    assert_eq!(restored.next_view_id(), 1);
    Ok(())
}

#[test]
fn restoring_drops_invalid_and_duplicate_records() -> TestResult {
    let snapshot: FocusSnapshot = serde_json::from_str(
        r#"{
            "next_view_id": 1,
            "views": [
                {"id": 0, "active_pane": 1},
                {"id": 2, "active_pane": 0},
                {"id": 2, "active_pane": 1},
                {"id": 3, "active_pane": 2}
            ],
            "active": {"view": 2, "pane": 1},
            "mru": [9, 3, 3, 0]
        }"#,
    )?;
    let restored = FocusState::from_snapshot(snapshot);
    assert_eq!(
        restored.view_ids().collect::<Vec<_>>(),
        [ViewId(2), ViewId(3)]
    );
    assert_eq!(restored.focused_view(), Some(ViewId(2)));
    assert_eq!(restored.active_pane(), Some(PRIMARY_PANE));
    assert_eq!(restored.mru(), &[ViewId(2), ViewId(3)]);
    assert_eq!(restored.next_view_id(), 4);
    Ok(())
}

#[test]
fn focus_coordinates_use_compact_colon_tokens() {
    let empty = FocusPath::default();
    assert_eq!(empty.coordinates(), "");
    let view_only = FocusPath {
        view: ViewId::new(2),
        pane: None,
    };
    assert_eq!(view_only.coordinates(), "v:2");
    let primary = FocusPath {
        view: ViewId::new(3),
        pane: Some(PRIMARY_PANE),
    };
    assert_eq!(primary.coordinates(), "v:3");
    let secondary = FocusPath {
        view: ViewId::new(3),
        pane: Some(PaneId(2)),
    };
    assert_eq!(secondary.coordinates(), "v:3 p:2");
    assert!(!secondary.coordinates().contains('='));
    assert!(!secondary.coordinates().contains("panel"));
    assert!(!secondary.coordinates().contains("group"));
}

#[test]
fn view_and_pane_id_parsing_and_formatting() {
    let id: ViewId = "12".parse().expect("valid id");
    assert_eq!(id.get(), 12);
    assert_eq!(id.to_string(), "12");
    assert!(ViewId::new(0).is_none());
    for bad in ["0", "", "x", "-1", "+1"] {
        assert!(matches!(
            ViewId::parse(bad),
            Err(FocusError::InvalidViewSelector(_))
        ));
    }
    let pane: PaneId = "2".parse().expect("valid pane id");
    assert_eq!(pane.get(), 2);
    assert_eq!(pane.to_string(), "2");
    assert!(PaneId::new(0).is_none());
    for bad in ["0", "", "x", "-1", "+1"] {
        assert!(matches!(
            PaneId::parse(bad),
            Err(FocusError::InvalidPaneSelector(_))
        ));
    }
}

#[test]
fn snapshot_round_trips_layout_tree_and_view_kinds() -> TestResult {
    let mut state = CoreState::new();
    state.execute("view-add")?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute("view-add split=bottom")?;
    let two = state.focus_path().view.ok_or("view two")?;
    state.execute(&format!("layout view={} ratio=0.3", one.get()))?;

    let snapshot = state.focus_snapshot();
    let json = serde_json::to_string(&snapshot)?;
    let decoded: FocusSnapshot = serde_json::from_str(&json)?;
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(decoded);

    assert_eq!(restored.focus_path(), state.focus_path());
    assert_eq!(restored.view_ids().collect::<Vec<_>>(), [one, two]);
    assert_eq!(restored.view_kind_for(one), Some(ViewKind::Empty));
    assert_eq!(restored.view_kind_for(two), Some(ViewKind::Empty));
    assert_eq!(restored.view_ratio_for(one), Some(0.3));
    assert_eq!(restored.focus_snapshot().layout, snapshot.layout);
    Ok(())
}

#[test]
fn snapshot_round_trips_table_kind_and_restores_it_empty() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("open {}", quote(&fixture("simple.csv"))))?;
    let view = state.focus_path().view.ok_or("table view")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Table));

    let json = serde_json::to_string(&state.focus_snapshot())?;
    assert!(json.contains("\"kind\":\"table\""), "{json}");
    let decoded: FocusSnapshot = serde_json::from_str(&json)?;
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(decoded);
    assert_eq!(restored.view_kind_for(view), Some(ViewKind::Empty));
    assert!(restored.view_table_for(view).is_none());
    Ok(())
}

#[test]
fn snapshot_round_trips_live_view_kinds_and_restores_them_empty() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("open {} x=x y=y", quote(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute(&format!(
        "open {} ohlc=open,high,low,close place=new",
        quote(&fixture("ohlc.csv"))
    ))?;
    let two = state.focus_path().view.ok_or("view two")?;
    assert_eq!(state.view_kind_for(one), Some(ViewKind::Plot));
    assert_eq!(state.view_kind_for(two), Some(ViewKind::Chart));

    let json = serde_json::to_string(&state.focus_snapshot())?;
    assert!(json.contains("\"kind\":\"plot\""), "{json}");
    assert!(json.contains("\"kind\":\"chart\""), "{json}");
    let decoded: FocusSnapshot = serde_json::from_str(&json)?;
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(decoded);
    assert_eq!(restored.view_kind_for(one), Some(ViewKind::Empty));
    assert_eq!(restored.view_kind_for(two), Some(ViewKind::Empty));

    let old: FocusSnapshot = serde_json::from_str(
        r#"{
            "next_view_id": 3,
            "views": [
                {"id": 1, "kind": "plot"},
                {"id": 2, "kind": "chart"}
            ],
            "active": {"view": 1},
            "mru": [1]
        }"#,
    )?;
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(old);
    assert_eq!(restored.view_kind_for(ViewId(1)), Some(ViewKind::Empty));
    assert_eq!(restored.view_kind_for(ViewId(2)), Some(ViewKind::Empty));
    Ok(())
}

#[test]
fn snapshot_missing_or_invalid_layout_falls_back_to_linear() -> TestResult {
    let missing: FocusSnapshot = serde_json::from_str(
        r#"{
            "next_view_id": 4,
            "views": [
                {"id": 3, "kind": "plot"},
                {"id": 2, "kind": "chart"}
            ],
            "active": {"view": 2},
            "mru": [2]
        }"#,
    )?;
    let restored = FocusState::from_snapshot(missing);
    assert_eq!(
        restored.view_ids().collect::<Vec<_>>(),
        [ViewId(3), ViewId(2)]
    );
    assert_eq!(restored.view_kind(ViewId(2)), Some(ViewKind::Empty));
    assert_eq!(restored.view_ratio(ViewId(3)), Some(0.5));
    assert_eq!(restored.view_ratio(ViewId(2)), Some(0.5));

    let invalid: FocusSnapshot = serde_json::from_str(
        r#"{
            "next_view_id": 4,
            "views": [
                {"id": 3, "kind": "plot"},
                {"id": 2, "kind": "chart"}
            ],
            "active": {"view": 2},
            "mru": [2],
            "layout": {
                "root": {
                    "kind": "split",
                    "orientation": "horizontal",
                    "ratio": 1.0,
                    "first": {"kind": "leaf", "view": 3},
                    "second": {"kind": "leaf", "view": 2}
                }
            }
        }"#,
    )?;
    let restored = FocusState::from_snapshot(invalid);
    assert_eq!(
        restored.view_ids().collect::<Vec<_>>(),
        [ViewId(3), ViewId(2)]
    );
    assert!(restored.layout_tree().is_valid());
    assert_eq!(restored.focused_view(), Some(ViewId(2)));
    Ok(())
}

#[test]
fn snapshot_legacy_layout_without_branch_ids_normalizes_deterministically() -> TestResult {
    let legacy: FocusSnapshot = serde_json::from_str(
        r#"{
            "next_view_id": 4,
            "views": [
                {"id": 1, "kind": "plot"},
                {"id": 2, "kind": "empty"},
                {"id": 3, "kind": "empty"}
            ],
            "active": {"view": 1},
            "mru": [1],
            "layout": {
                "root": {
                    "kind": "split",
                    "orientation": "vertical",
                    "ratio": 0.3,
                    "first": {"kind": "leaf", "view": 1},
                    "second": {
                        "kind": "split",
                        "orientation": "horizontal",
                        "ratio": 0.4,
                        "first": {"kind": "leaf", "view": 2},
                        "second": {"kind": "leaf", "view": 3}
                    }
                }
            }
        }"#,
    )?;
    let state = FocusState::from_snapshot(legacy);
    assert_eq!(
        state.view_ids().collect::<Vec<_>>(),
        [ViewId(1), ViewId(2), ViewId(3)]
    );
    let tree = state.layout_tree();
    assert_eq!(tree.root_branch().map(|id| id.get()), Some(1));
    assert_eq!(tree.parent_branch(ViewId(1)).map(|id| id.get()), Some(1));
    assert_eq!(tree.parent_branch(ViewId(2)).map(|id| id.get()), Some(2));
    assert_eq!(tree.parent_branch(ViewId(3)).map(|id| id.get()), Some(2));
    assert_eq!(state.view_ratio(ViewId(1)), Some(0.3));
    assert_eq!(state.view_ratio(ViewId(2)), Some(0.4));
    let json = serde_json::to_string(&state.snapshot())?;
    assert!(json.contains("\"next_branch_id\":3"), "{json}");
    Ok(())
}
