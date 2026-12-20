// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View lifecycle, layout tree commands and view listing tests.

use super::support::*;
use crate::layout::BranchId;
use crate::*;

fn branch(raw: u32) -> Result<BranchId, Box<dyn std::error::Error>> {
    BranchId::new(raw).ok_or_else(|| "invalid branch id".into())
}

#[test]
fn view_open_creates_empty_views_and_focuses_them() -> TestResult {
    let mut state = CoreState::new();
    let output = state.execute("view-open")?;
    assert_eq!(output.message, "created empty view 1");
    let one = state.focus_path().view.ok_or("view one")?;
    assert_eq!(state.view_kind_for(one), Some(ViewKind::Empty));
    assert!(state.view_data_for(one).is_some_and(Dataset::is_empty));
    assert!(state.view_panes(one).is_empty());
    assert_eq!(state.focus_state().active_pane(), None);
    assert_eq!(state.focus_coordinates(), "v:1");
    let error = state
        .execute(&format!("view-focus {} pane=1", one.get()))
        .expect_err("empty view has no panes");
    assert!(error.to_string().contains("OHLC"), "{error}");

    let output = state.execute("view-open split=left")?;
    assert_eq!(output.message, "created empty view 2");
    let two = state.focus_path().view.ok_or("view two")?;
    assert_eq!(state.view_kind_for(two), Some(ViewKind::Empty));
    assert!(state.view_panes(two).is_empty());
    assert_eq!(state.focus_coordinates(), "v:2");
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [two, one]);
    assert!(state.layout_revision() >= 2);

    let before = state.focus_snapshot();
    for line in [
        "view-open type=chart",
        "view-open type=plot",
        "view-open type=bogus",
        "view-open split=centre",
        "view-open view=1",
        "view-open place=new",
        "view-open extra",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.focus_snapshot(), before, "changed by `{line}`");
    }
    Ok(())
}

#[test]
fn view_focus_activates_view_and_validates_pane() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let plot = state.focus_path().view.ok_or("plot view")?;
    state.execute(&format!(
        "{} ohlc=open,high,low,close place=new",
        open_command(&fixture("ohlc.csv"))
    ))?;
    let chart = state.focus_path().view.ok_or("chart view")?;

    let output = state.execute(&format!("view-focus {}", plot.get()))?;
    assert_eq!(output.message, format!("focused view {plot}"));
    assert_eq!(state.focus_path().view, Some(plot));
    assert_eq!(state.focus_state().active_pane(), None);

    let output = state.execute(&format!("view-focus {} pane=1", chart.get()))?;
    assert_eq!(output.message, format!("focused view {chart} pane 1"));
    assert_eq!(state.focus_path().view, Some(chart));
    assert_eq!(state.focus_state().active_pane(), Some(PRIMARY_PANE));

    state.execute(&format!("view-focus {}", plot.get()))?;
    state.execute(&format!("view-focus {}", chart.get()))?;
    assert_eq!(state.focus_state().active_pane(), Some(PRIMARY_PANE));

    let focus = state.focus_snapshot();
    for line in [
        "view-focus 9",
        "view-focus abc",
        "view-focus 0",
        "view-focus",
        &format!("view-focus {} pane=1", plot.get()),
        &format!("view-focus {} pane=2", chart.get()),
        &format!("view-focus {} pane=abc", chart.get()),
        &format!("view-focus {} view=1", chart.get()),
        &format!("view-focus {} extra", chart.get()),
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.focus_snapshot(), focus, "changed by `{line}`");
    }
    Ok(())
}

#[test]
fn view_close_requires_confirm_and_applies_focus_fallback() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute("vline 1")?;
    state.execute("view-open")?;
    let two = state.focus_path().view.ok_or("view two")?;
    state.execute("view-open")?;
    let three = state.focus_path().view.ok_or("view three")?;
    assert_eq!(state.focus_path().view, Some(three));

    let error = state.execute("view-close").expect_err("needs confirm");
    assert!(error.is_confirmation_required(), "{error}");
    assert_eq!(state.view_ids().count(), 3);

    let error = state
        .execute("view-close view=9")
        .expect_err("unknown view before confirm");
    assert!(matches!(error, CommandError::Execution(_)), "{error}");

    let output = state.execute(&format!("view-close view={} confirm=true", two.get()))?;
    assert_eq!(output.message, format!("closed view {two}"));
    assert_eq!(state.focus_path().view, Some(three));
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [one, three]);
    assert_eq!(state.datasets().len(), 1);
    assert_eq!(state.view_series_for(one).len(), 1);
    assert_eq!(state.view_annotations_for(one).len(), 1);

    let output = state.execute("view-close confirm=true")?;
    assert_eq!(
        output.message,
        format!("closed view {three}; focused view {one}")
    );
    assert_eq!(state.focus_path().view, Some(one));

    let output = state.execute("view-close confirm=true")?;
    assert_eq!(output.message, "closed view 1; no focused view");
    assert_eq!(state.focus_path().view, None);
    assert!(state.view_ids().next().is_none());
    assert_eq!(state.datasets().len(), 1);

    state.execute("view-open")?;
    let reopened = state.focus_path().view.ok_or("reopened view")?;
    state.execute("series-add dataset=1 x=x y=y")?;
    assert_eq!(state.view_series_for(reopened)[0].id.get(), 1);
    Ok(())
}

#[test]
fn view_list_reports_layout_focus_kind_and_payload() -> TestResult {
    let mut state = CoreState::new();
    let empty = state.execute("view-list")?;
    assert_eq!(empty.message, "no views");
    assert_eq!(
        empty.payload,
        Some(Payload::ViewList(ViewListReport {
            views: Vec::new(),
            root_branch: None,
            layout: None,
        }))
    );

    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute("view-open split=bottom")?;
    let two = state.focus_path().view.ok_or("view two")?;
    let focus = state.focus_snapshot();

    let output = state.execute("view-list")?;
    assert_eq!(state.focus_snapshot(), focus);
    let Some(Payload::ViewList(report)) = output.payload.clone() else {
        return Err("missing view-list payload".into());
    };
    assert_eq!(report.views.len(), 2);
    let first = &report.views[0];
    assert_eq!(first.id, one);
    assert_eq!(first.kind, ViewKind::Plot);
    assert!(!first.focused);
    assert_eq!(first.dataset.map(DatasetId::get), Some(1));
    assert_eq!(first.dataset_name.as_deref(), Some("simple"));
    assert_eq!(first.series, 1);
    assert_eq!(first.position, 1);
    assert_eq!(first.ratio, Some(0.5));
    assert_eq!(first.branch, Some(branch(1)?));
    let second = &report.views[1];
    assert_eq!(second.id, two);
    assert_eq!(second.kind, ViewKind::Empty);
    assert!(second.focused);
    assert_eq!(second.dataset, None);
    assert_eq!(second.series, 0);
    assert_eq!(second.position, 2);
    assert_eq!(second.ratio, Some(0.5));
    assert_eq!(second.branch, Some(branch(1)?));
    assert_eq!(report.root_branch, Some(branch(1)?));
    let layout = report.layout.ok_or("layout tree")?;
    assert_eq!(layout.parent_branch(one), Some(branch(1)?));
    assert_eq!(layout.parent_branch(two), Some(branch(1)?));

    assert_eq!(
        output.message,
        format!(
            "layout:\nb:1 vertical ratio=0.5\n├── v:{one} plot dataset=1:simple series=1\n└── v:{two} empty dataset=<none> series=0 (focused)"
        )
    );
    let tree_upper = state.execute("view-list format=TREE")?;
    assert_eq!(tree_upper.message, output.message);

    let flat = state.execute("view-list format=list")?;
    assert_eq!(
        flat.message,
        format!(
            "id={one} type=plot focused=false branch=b1 dataset=1:simple series=1 position=1 ratio=0.5\nid={two} type=empty focused=true branch=b1 dataset=<none> series=0 position=2 ratio=0.5"
        )
    );
    assert_eq!(flat.payload, output.payload);

    let focus = state.focus_snapshot();
    for line in [
        "view-list view=1",
        "view-list dataset=1",
        "view-list extra",
        "view-list confirm=true",
        "view-list format=bogus",
        "view-list format=",
        "view-list format",
        "view-list format=tree extra",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.focus_snapshot(), focus, "changed by `{line}`");
    }
    Ok(())
}

#[test]
fn view_list_tree_renders_root_leaf_and_nested_connectors() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    let root_leaf = state.execute("view-list")?;
    assert_eq!(
        root_leaf.message,
        format!("v:{one} plot dataset=1:simple series=1 (focused)")
    );

    state.execute("view-open split=right")?;
    let two = state.focus_path().view.ok_or("view two")?;
    state.execute(&format!("view-focus {}", one.get()))?;
    state.execute("view-open split=bottom")?;
    let three = state.focus_path().view.ok_or("view three")?;
    state.execute(&format!("view-focus {}", two.get()))?;
    state.execute("view-open split=bottom")?;
    let four = state.focus_path().view.ok_or("view four")?;
    state.execute(&format!("layout view={} ratio=0.4", one.get()))?;

    let output = state.execute("view-list")?;
    let expected = [
        "layout:".to_string(),
        "b:1 horizontal ratio=0.5".to_string(),
        "├── b:2 vertical ratio=0.4".to_string(),
        format!("│   ├── v:{one} plot dataset=1:simple series=1"),
        format!("│   └── v:{three} empty dataset=<none> series=0"),
        "└── b:3 vertical ratio=0.5".to_string(),
        format!("    ├── v:{two} empty dataset=<none> series=0"),
        format!("    └── v:{four} empty dataset=<none> series=0 (focused)"),
    ]
    .join("\n");
    assert_eq!(output.message, expected);
    let Some(Payload::ViewList(report)) = output.payload else {
        return Err("missing view-list payload".into());
    };
    let ids: Vec<_> = report.views.iter().map(|entry| entry.id).collect();
    assert_eq!(ids, [one, three, two, four]);
    assert_eq!(report.root_branch, Some(branch(1)?));
    let layout = report.layout.ok_or("layout tree")?;
    assert_eq!(layout.parent_branch(one), Some(branch(2)?));
    assert_eq!(layout.parent_branch(three), Some(branch(2)?));
    assert_eq!(layout.parent_branch(two), Some(branch(3)?));
    assert_eq!(layout.parent_branch(four), Some(branch(3)?));
    assert!(
        report
            .views
            .iter()
            .all(|entry| entry.focused == (entry.id == four))
    );
    Ok(())
}

#[test]
fn layout_moves_views_and_sets_ratios_atomically() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute("view-open")?;
    let two = state.focus_path().view.ok_or("view two")?;
    state.execute("view-open")?;
    let three = state.focus_path().view.ok_or("view three")?;
    let focus = state.focus_path().clone();

    let revision = state.layout_revision();
    let output = state.execute(&format!(
        "layout view={} move=left relative-to={}",
        three.get(),
        one.get()
    ))?;
    assert!(output.message.contains("moved view"), "{}", output.message);
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [three, one, two]);
    assert!(state.layout_revision() > revision);
    assert_eq!(state.focus_path(), &focus);

    let revision = state.layout_revision();
    state.execute(&format!("layout view={} ratio=0.3", two.get()))?;
    assert!(state.layout_revision() > revision);
    assert_eq!(state.view_ratio_for(two), Some(0.3));
    assert_eq!(state.focus_path(), &focus);

    let revision = state.layout_revision();
    state.execute(&format!("layout view={} ratio=0.001", two.get()))?;
    assert!(state.layout_revision() > revision);
    let small = state.view_ratio_for(two).ok_or("small ratio")?;
    assert!((small - 0.001).abs() < 1e-6, "small ratio {small}");
    assert_eq!(state.focus_path(), &focus);

    let revision = state.layout_revision();
    let focus_snapshot = state.focus_snapshot();
    for line in [
        format!("layout view={} ratio=0", two.get()),
        format!("layout view={} ratio=1", two.get()),
        format!("layout view={} ratio=abc", two.get()),
        format!(
            "layout view={} move=left relative-to={}",
            two.get(),
            two.get()
        ),
        format!("layout view={} move=left relative-to=9", two.get()),
        format!(
            "layout view={} move=bogus relative-to={}",
            two.get(),
            one.get()
        ),
        format!("layout view={} move=left ratio=0.5", two.get()),
        "layout relative-to=1".to_string(),
        "layout view=1".to_string(),
        format!("layout split=left view={}", one.get()),
        "layout split=left move=right".to_string(),
        "layout place=new".to_string(),
    ] {
        assert!(state.execute(&line).is_err(), "accepted `{line}`");
        assert_eq!(
            state.layout_revision(),
            revision,
            "layout changed by `{line}`"
        );
        assert_eq!(
            state.focus_snapshot(),
            focus_snapshot,
            "focus changed by `{line}`"
        );
    }

    let mut single = CoreState::new();
    single.execute("view-open")?;
    let only = single.focus_path().view.ok_or("only view")?;
    let error = single
        .execute("layout ratio=0.5")
        .expect_err("root leaf has no parent split");
    assert!(error.to_string().contains("no parent split"), "{error}");
    assert_eq!(single.view_ratio_for(only), None);
    Ok(())
}

#[test]
fn layout_ratio_uses_reported_area_to_keep_minimum_view_size() -> TestResult {
    let mut horizontal = CoreState::new();
    horizontal.execute("view-open")?;
    let one = horizontal.focus_path().view.ok_or("view one")?;
    horizontal.execute("view-open split=right")?;
    let two = horizontal.focus_path().view.ok_or("view two")?;
    horizontal.set_layout_area_css(1000.0, 600.0);
    let output = horizontal.execute(&format!("layout view={} ratio=0.01", one.get()))?;
    assert!(
        output.message.contains("requested 0.01"),
        "{}",
        output.message
    );
    assert!(
        output.message.contains("minimum view width 96 px"),
        "{}",
        output.message
    );
    let available = 1000.0 - VIEW_SEPARATOR_CSS;
    let ratio = horizontal.view_ratio_for(one).ok_or("view one ratio")?;
    assert!(
        ratio * available >= MIN_VIEW_WIDTH_CSS - 0.5,
        "ratio {ratio}"
    );
    assert!((horizontal.view_ratio_for(two).ok_or("view two ratio")? - (1.0 - ratio)).abs() < 1e-6);

    let mut vertical = CoreState::new();
    vertical.execute("view-open")?;
    let one = vertical.focus_path().view.ok_or("view one")?;
    vertical.execute("view-open split=bottom")?;
    vertical.set_layout_area_css(800.0, 500.0);
    let output = vertical.execute(&format!("layout view={} ratio=0.01", one.get()))?;
    assert!(
        output.message.contains("minimum view height 24 px"),
        "{}",
        output.message
    );
    let available = 500.0 - VIEW_SEPARATOR_CSS;
    let ratio = vertical.view_ratio_for(one).ok_or("view one ratio")?;
    assert!(
        ratio * available >= MIN_VIEW_HEIGHT_CSS - 0.5,
        "ratio {ratio}"
    );
    Ok(())
}

#[test]
fn open_replacement_preserves_view_kind_and_rejects_mismatch() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let plot = state.focus_path().view.ok_or("plot view")?;
    assert_eq!(state.view_kind_for(plot), Some(ViewKind::Plot));

    let error = state
        .execute(&format!(
            "{} ohlc=open,high,low,close place=replace",
            open_command(&fixture("ohlc.csv"))
        ))
        .expect_err("plot view rejects OHLC mapping");
    assert!(error.to_string().contains("plot view"), "{error}");
    assert_eq!(state.datasets().len(), 1, "no dataset registered on error");
    assert_eq!(state.view_kind_for(plot), Some(ViewKind::Plot));
    assert_eq!(state.view_series_for(plot).len(), 1);

    // An empty target accepts either mapping and sets the resulting kind.
    state.execute("view-open")?;
    let empty = state.focus_path().view.ok_or("empty view")?;
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Empty));
    state.execute(&format!(
        "{} x=x y=y place=replace",
        open_command(&fixture("simple.csv"))
    ))?;
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Plot));
    let error = state
        .execute(&format!(
            "{} ohlc=open,high,low,close place=replace",
            open_command(&fixture("ohlc.csv"))
        ))
        .expect_err("plot view rejects OHLC mapping");
    assert!(error.to_string().contains("plot view"), "{error}");
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Plot));

    state.execute("view-open")?;
    let chart = state.focus_path().view.ok_or("empty chart view")?;
    assert_eq!(state.view_kind_for(chart), Some(ViewKind::Empty));
    state.execute(&format!(
        "{} ohlc=open,high,low,close place=replace",
        open_command(&fixture("ohlc.csv"))
    ))?;
    assert_eq!(state.view_kind_for(chart), Some(ViewKind::Chart));
    assert!(state.view_is_ohlc(chart));
    assert_eq!(state.focus_path().view, Some(chart));
    let error = state
        .execute(&format!(
            "{} x=x y=y place=replace",
            open_command(&fixture("simple.csv"))
        ))
        .expect_err("chart view rejects plot mapping");
    assert!(error.to_string().contains("chart view"), "{error}");
    assert_eq!(state.view_kind_for(chart), Some(ViewKind::Chart));
    assert_eq!(state.datasets().len(), 2);
    Ok(())
}

#[test]
fn table_view_has_kind_dataset_and_zero_series_in_view_list() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("simple.csv")))?;
    let view = state.focus_path().view.ok_or("table view")?;
    let focus = state.focus_snapshot();
    let output = state.execute("view-list")?;
    assert_eq!(state.focus_snapshot(), focus);
    let Some(Payload::ViewList(report)) = output.payload.clone() else {
        return Err("missing view-list payload".into());
    };
    assert_eq!(report.views.len(), 1);
    let entry = &report.views[0];
    assert_eq!(entry.kind, ViewKind::Table);
    assert_eq!(entry.dataset, Some(DatasetId::new(1).ok_or("id")?));
    assert_eq!(entry.dataset_name.as_deref(), Some("simple"));
    assert_eq!(entry.series, 0, "table views report zero series");
    assert_eq!(entry.branch, None);
    assert_eq!(report.root_branch, None);
    let layout = report.layout.ok_or("layout tree")?;
    assert_eq!(layout.parent_branch(view), None);
    assert_eq!(
        output.message,
        format!("v:{view} table dataset=1:simple series=0 (focused)")
    );
    let flat = state.execute("view-list format=list")?;
    assert_eq!(
        flat.message,
        format!(
            "id={view} type=table focused=true branch=- dataset=1:simple series=0 position=1 ratio=-"
        )
    );
    Ok(())
}

#[test]
fn view_close_removes_table_view_and_keeps_dataset() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("simple.csv")))?;
    let view = state.focus_path().view.ok_or("table view")?;
    let output = state.execute("view-close confirm=true")?;
    assert_eq!(output.message, "closed view 1; no focused view");
    assert_eq!(state.view_ids().count(), 0);
    assert_eq!(state.datasets().len(), 1);
    assert!(state.view_table_for(view).is_none());
    Ok(())
}

#[test]
fn table_views_reject_graphical_commands_and_accept_focus_and_layout() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("simple.csv")))?;
    let table = state.focus_path().view.ok_or("table view")?;
    state.execute("view-open split=right")?;
    let other = state.focus_path().view.ok_or("other view")?;
    state.execute(&format!("view-focus {}", table.get()))?;
    assert_eq!(state.focus_path().view, Some(table));
    assert_eq!(state.focus_state().active_pane(), None);
    assert!(state.view_panes(table).is_empty());
    assert!(!state.view_is_ohlc(table));

    for line in [
        format!("series-list view={}", table.get()),
        format!("series-remove view={} series=1", table.get()),
        format!("series-add view={} dataset=1 x=x y=y", table.get()),
        format!("series-style view={} mark=line", table.get()),
        format!("view-style view={} grid=false", table.get()),
        format!("view-sync view={},{}", table.get(), other.get()),
        format!("range 0 1 view={}", table.get()),
        format!("zoom 2 view={}", table.get()),
        format!("pan 1 view={}", table.get()),
        format!("fit view={}", table.get()),
        format!("pin view={}", table.get()),
        format!("vline 1 view={}", table.get()),
        format!("hline 1 view={}", table.get()),
        format!("zone 1 2 view={}", table.get()),
        format!("clear-annotations view={}", table.get()),
    ] {
        let error = state.execute(&line).expect_err(&line);
        assert!(error.to_string().contains("table view"), "{line}: {error}");
    }
    let error = state
        .execute(&format!("view-focus {} pane=1", table.get()))
        .expect_err("table view has no panes");
    assert!(error.to_string().contains("OHLC"), "{error}");

    let output = state.execute(&format!("layout view={} ratio=0.4", table.get()))?;
    assert!(output.message.contains("ratio 0.4"), "{}", output.message);
    let output = state.execute(&format!("view-focus {}", other.get()))?;
    assert_eq!(output.message, format!("focused view {other}"));
    assert_eq!(state.focus_path().view, Some(other));
    Ok(())
}

#[test]
fn layout_moves_relative_to_branch_and_root_without_changing_focus() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute("view-open")?;
    let two = state.focus_path().view.ok_or("view two")?;
    state.execute("view-open")?;
    let three = state.focus_path().view.ok_or("view three")?;
    // root b1 H(v1, b2 H(v2, v3))
    assert_eq!(state.layout_tree().root_branch(), Some(branch(1)?));
    assert_eq!(state.view_branch_for(one), Some(branch(1)?));
    assert_eq!(state.view_branch_for(two), Some(branch(2)?));
    assert_eq!(state.view_branch_for(three), Some(branch(2)?));
    let focus = state.focus_path().clone();

    let output = state.execute(&format!(
        "layout view={} move=right relative-to=b2",
        one.get()
    ))?;
    assert_eq!(
        output.message,
        format!("layout: moved view {one} right of branch b2")
    );
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [two, three, one]);
    assert_eq!(state.focus_path(), &focus);
    assert_eq!(state.layout_tree().root_branch(), Some(branch(3)?));
    assert_eq!(state.view_branch_for(one), Some(branch(3)?));
    assert_eq!(state.view_branch_for(two), Some(branch(2)?));

    let output = state.execute(&format!(
        "layout view={} move=left relative-to=ROOT",
        two.get()
    ))?;
    assert_eq!(
        output.message,
        format!("layout: moved view {two} left of root (branch b3)")
    );
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [two, three, one]);
    assert_eq!(state.focus_path(), &focus);
    assert_eq!(state.layout_tree().root_branch(), Some(branch(4)?));
    assert_eq!(state.view_branch_for(two), Some(branch(4)?));
    assert_eq!(state.view_branch_for(three), Some(branch(3)?));
    assert_eq!(state.view_branch_for(one), Some(branch(3)?));
    Ok(())
}

#[test]
fn layout_relative_to_rejects_invalid_anchors_atomically() -> TestResult {
    let mut state = CoreState::new();
    state.execute("view-open")?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute("view-open")?;
    let revision = state.layout_revision();
    let focus = state.focus_snapshot();
    for alias in [
        "b:1", "v:1", "view:1", "view1", "v1", "branch1", "branch:1", "r", "b0", "b",
    ] {
        let line = format!("layout view={} move=left relative-to={alias}", one.get());
        let error = state.execute(&line).expect_err(&line);
        assert!(
            error
                .to_string()
                .contains("relative-to must be a view id, b<id> or root"),
            "{line}: {error}"
        );
        assert_eq!(state.layout_revision(), revision, "mutated by `{line}`");
        assert_eq!(state.focus_snapshot(), focus, "mutated by `{line}`");
    }
    let error = state
        .execute(&format!(
            "layout view={} move=left relative-to=b99",
            one.get()
        ))
        .expect_err("unknown branch");
    assert_eq!(error.to_string(), "layout: unknown branch `b99`");
    let error = state
        .execute(&format!(
            "layout view={} move=left relative-to=9",
            one.get()
        ))
        .expect_err("unknown view");
    assert_eq!(error.to_string(), "layout: unknown view `9`");
    let error = state
        .execute(&format!(
            "layout view={} move=left relative-to={}",
            one.get(),
            one.get()
        ))
        .expect_err("same view");
    assert_eq!(
        error.to_string(),
        "layout: a view cannot be placed relative to itself"
    );
    assert_eq!(state.layout_revision(), revision);
    assert_eq!(state.focus_snapshot(), focus);

    let mut single = CoreState::new();
    single.execute("view-open")?;
    let only = single.focus_path().view.ok_or("only view")?;
    let revision = single.layout_revision();
    let focus = single.focus_snapshot();
    let error = single
        .execute(&format!(
            "layout view={} move=left relative-to=root",
            only.get()
        ))
        .expect_err("root leaf has no root branch");
    assert_eq!(
        error.to_string(),
        "layout: the layout root has no split branch"
    );
    assert_eq!(single.layout_revision(), revision);
    assert_eq!(single.focus_snapshot(), focus);
    Ok(())
}

#[test]
fn series_add_sets_empty_view_kind_and_series_remove_restores_empty() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    state.execute("view-open")?;
    let empty = state.focus_path().view.ok_or("empty view")?;
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Empty));

    state.execute(&format!(
        "series-add view={} dataset=1 x=x y=y",
        empty.get()
    ))?;
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Plot));
    assert!(state.view_panes(empty).is_empty());
    assert_eq!(state.focus_state().active_pane_for(empty), None);
    state.execute(&format!("series-remove view={} series=1", empty.get()))?;
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Empty));
    assert!(state.view_series_for(empty).is_empty());
    assert!(state.view_panes(empty).is_empty());
    assert_eq!(state.focus_state().active_pane_for(empty), None);

    state.execute(&format!(
        "{} ohlc=open,high,low,close place=new",
        open_command(&fixture("ohlc.csv"))
    ))?;
    state.execute(&format!(
        "series-add view={} dataset=2 ohlc=open,high,low,close",
        empty.get()
    ))?;
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Chart));
    assert!(state.view_is_ohlc(empty));
    assert_eq!(state.view_panes(empty), [PRIMARY_PANE]);
    assert_eq!(
        state.focus_state().active_pane_for(empty),
        Some(PRIMARY_PANE)
    );
    state.execute(&format!("series-remove view={} series=1", empty.get()))?;
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Empty));
    assert!(state.view_panes(empty).is_empty());
    assert!(!state.view_is_ohlc(empty));
    assert_eq!(state.focus_state().active_pane_for(empty), None);
    Ok(())
}
