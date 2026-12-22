// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Cursor command, settings persistence and view-lifecycle tests.

use super::support::*;
use crate::command::Category;
use crate::*;

fn open_plot(state: &mut CoreState) -> Result<ViewId, Box<dyn std::error::Error>> {
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    state.focus_path().view.ok_or_else(|| "plot view".into())
}

#[test]
fn cursor_defaults_are_off_cross_labels_and_highlight() -> TestResult {
    let defaults = CursorSettings::default();
    assert_eq!(defaults.mode, CursorMode::Off);
    assert_eq!(defaults.lines, CursorLines::Cross);
    assert!(defaults.labels);
    assert!(defaults.highlight);

    let state = CoreState::new();
    assert_eq!(state.cursor_settings(), defaults);
    let absent = ViewId::new(1).ok_or("view id")?;
    assert_eq!(state.view_cursor_settings_for(absent), defaults);

    let mut state = CoreState::new();
    let view = open_plot(&mut state)?;
    assert_eq!(state.cursor_settings(), defaults);
    assert_eq!(state.view_cursor_settings_for(view), defaults);
    Ok(())
}

#[test]
fn cursor_is_in_catalog_with_metadata() -> TestResult {
    let spec = find("cursor").ok_or("cursor")?;
    assert!(spec.aliases.is_empty());
    assert_eq!(spec.category, Category::ViewsLayout);
    assert_eq!(spec.target, TargetClass::Targeted);
    assert_eq!(spec.availability, Availability::Always);
    assert!(spec.positionals.is_empty());
    assert_eq!(
        spec.syntax,
        "cursor mode=off|follow|magnet [labels=<bool>] [lines=<cross|horizontal|vertical>] [highlight=<bool>] [view=<id>]"
    );
    let keys: Vec<&str> = spec.options.iter().map(|option| option.key).collect();
    assert_eq!(keys, ["mode", "labels", "lines", "highlight"]);
    let selectors: Vec<&str> = spec.selectors.iter().map(|selector| selector.key).collect();
    assert_eq!(selectors, ["view"]);
    assert!((1..=3).contains(&spec.examples.len()));
    Ok(())
}

#[test]
fn cursor_parses_modes_lines_and_bool_synonyms_case_insensitively() -> TestResult {
    let mut state = CoreState::new();
    open_plot(&mut state)?;

    for (token, expected) in [
        ("off", CursorMode::Off),
        ("OFF", CursorMode::Off),
        ("follow", CursorMode::Follow),
        ("FoLLoW", CursorMode::Follow),
        ("magnet", CursorMode::Magnet),
        ("MAGNET", CursorMode::Magnet),
    ] {
        state.execute(&format!("cursor mode={token}"))?;
        assert_eq!(state.cursor_settings().mode, expected, "{token}");
    }
    for (token, expected) in [
        ("cross", CursorLines::Cross),
        ("CROSS", CursorLines::Cross),
        ("horizontal", CursorLines::Horizontal),
        ("Horizontal", CursorLines::Horizontal),
        ("vertical", CursorLines::Vertical),
        ("VERTICAL", CursorLines::Vertical),
    ] {
        state.execute(&format!("cursor mode=follow lines={token}"))?;
        assert_eq!(state.cursor_settings().lines, expected, "{token}");
    }
    for (token, expected) in [
        ("true", true),
        ("TRUE", true),
        ("1", true),
        ("yes", true),
        ("YES", true),
        ("false", false),
        ("FALSE", false),
        ("0", false),
        ("no", false),
        ("No", false),
    ] {
        state.execute(&format!(
            "cursor mode=follow labels={token} highlight={token}"
        ))?;
        let settings = state.cursor_settings();
        assert_eq!(settings.labels, expected, "labels {token}");
        assert_eq!(settings.highlight, expected, "highlight {token}");
    }

    let output = state.execute("cursor mode=magnet labels=no lines=VERTICAL highlight=0")?;
    assert_eq!(
        output.message,
        "cursor: mode=magnet labels=false lines=vertical highlight=false"
    );
    Ok(())
}

#[test]
fn cursor_rejects_invalid_requests_atomically() -> TestResult {
    let mut state = CoreState::new();
    let plot = open_plot(&mut state)?;
    let baseline = CursorSettings::default();
    for (line, needle) in [
        ("cursor", "missing mode"),
        ("cursor labels=false", "missing mode"),
        ("cursor mode=snap", "unknown mode"),
        ("cursor mode=follow lines=diagonal", "unknown lines"),
        (
            "cursor mode=follow labels=maybe",
            "labels must be true or false",
        ),
        (
            "cursor mode=follow highlight=maybe",
            "highlight must be true or false",
        ),
        ("cursor mode=follow extra=1", "unknown option `extra`"),
        ("cursor mode=follow pane=1", "selector `pane=`"),
        ("cursor follow", "unexpected argument(s)"),
        ("cursor mode=follow view=99", "unknown view `99`"),
    ] {
        let error = state.execute(line).expect_err(line);
        assert!(
            error.to_string().contains(needle),
            "`{line}`: expected `{needle}`, got `{error}`"
        );
        assert_eq!(
            state.view_cursor_settings_for(plot),
            baseline,
            "`{line}` mutated settings"
        );
    }

    let empty = state.create_view();
    let error = state
        .execute("cursor mode=follow")
        .expect_err("empty view must be rejected");
    assert!(error.to_string().contains("empty"), "{error}");
    assert_eq!(state.view_kind_for(empty), Some(ViewKind::Empty));

    state.execute(&open_command(&fixture("simple.csv")))?;
    let table = state.focus_path().view.ok_or("table view")?;
    assert_eq!(state.view_kind_for(table), Some(ViewKind::Table));
    let error = state
        .execute("cursor mode=follow")
        .expect_err("table view must be rejected");
    assert!(error.to_string().contains("table"), "{error}");
    Ok(())
}

#[test]
fn cursor_accepts_plot_and_chart_but_rejects_highlight_on_chart() -> TestResult {
    let mut state = CoreState::new();
    let plot = open_plot(&mut state)?;
    state.execute("cursor mode=follow lines=horizontal")?;
    assert_eq!(
        state.view_cursor_settings_for(plot),
        CursorSettings {
            mode: CursorMode::Follow,
            lines: CursorLines::Horizontal,
            labels: true,
            highlight: true,
        }
    );

    let mut chart_state = open_ohlc_fixture()?;
    let chart = chart_state.focus_path().view.ok_or("chart view")?;
    assert_eq!(chart_state.view_kind_for(chart), Some(ViewKind::Chart));
    let before = chart_state.view_cursor_settings_for(chart);
    let error = chart_state
        .execute("cursor mode=magnet highlight=false")
        .expect_err("highlight is Plot-only");
    assert!(
        error.to_string().contains("highlight") && error.to_string().contains("plot views"),
        "{error}"
    );
    assert_eq!(chart_state.view_cursor_settings_for(chart), before);
    chart_state.execute("cursor mode=magnet labels=false lines=vertical")?;
    assert_eq!(
        chart_state.view_cursor_settings_for(chart),
        CursorSettings {
            mode: CursorMode::Magnet,
            lines: CursorLines::Vertical,
            labels: false,
            highlight: true,
        }
    );
    Ok(())
}

#[test]
fn cursor_updates_only_provided_keys() -> TestResult {
    let mut state = CoreState::new();
    open_plot(&mut state)?;
    state.execute("cursor mode=follow labels=false lines=horizontal highlight=false")?;
    state.execute("cursor mode=magnet")?;
    assert_eq!(
        state.cursor_settings(),
        CursorSettings {
            mode: CursorMode::Magnet,
            lines: CursorLines::Horizontal,
            labels: false,
            highlight: false,
        }
    );
    state.execute("cursor mode=off lines=vertical")?;
    assert_eq!(
        state.cursor_settings(),
        CursorSettings {
            mode: CursorMode::Off,
            lines: CursorLines::Vertical,
            labels: false,
            highlight: false,
        }
    );
    state.execute("cursor mode=follow labels=yes")?;
    assert_eq!(
        state.cursor_settings(),
        CursorSettings {
            mode: CursorMode::Follow,
            lines: CursorLines::Vertical,
            labels: true,
            highlight: false,
        }
    );
    Ok(())
}

#[test]
fn cursor_view_selector_targets_without_moving_focus() -> TestResult {
    let mut state = CoreState::new();
    let one = open_plot(&mut state)?;
    let two = state.create_view();
    state.execute(&format!("series-add view={} dataset=1 x=x y=y", two.get()))?;
    assert_eq!(state.focus_path().view, Some(two));
    let focus = state.focus_path().clone();

    let output =
        state.execute("cursor mode=magnet labels=no lines=vertical highlight=no view=1")?;
    assert_eq!(
        output.message,
        "cursor: mode=magnet labels=false lines=vertical highlight=false"
    );
    assert_eq!(state.focus_path(), &focus);
    assert_eq!(state.focus_path().view, Some(two));
    assert_eq!(
        state.view_cursor_settings_for(one),
        CursorSettings {
            mode: CursorMode::Magnet,
            lines: CursorLines::Vertical,
            labels: false,
            highlight: false,
        }
    );
    assert_eq!(
        state.view_cursor_settings_for(two),
        CursorSettings::default()
    );
    Ok(())
}

#[test]
fn cursor_settings_round_trip_in_snapshot_and_legacy_defaults() -> TestResult {
    let mut state = CoreState::new();
    let view = open_plot(&mut state)?;
    state.execute("cursor mode=magnet labels=false lines=horizontal")?;
    let settings = state.cursor_settings();
    let snapshot = state.focus_snapshot();
    let json = serde_json::to_string(&snapshot)?;
    assert!(json.contains("\"mode\":\"magnet\""), "{json}");
    assert!(json.contains("\"lines\":\"horizontal\""), "{json}");
    let decoded: FocusSnapshot = serde_json::from_str(&json)?;
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(decoded);
    assert_eq!(restored.view_cursor_settings_for(view), settings);
    assert_eq!(restored.cursor_settings(), settings);

    let legacy: FocusSnapshot = serde_json::from_str(
        r#"{
            "next_view_id": 2,
            "views": [{"id": 1, "kind": "plot"}],
            "active": {"view": 1},
            "mru": [1]
        }"#,
    )?;
    let mut restored = CoreState::new();
    restored.restore_focus_snapshot(legacy);
    assert_eq!(restored.view_kind_for(view), Some(ViewKind::Empty));
    assert_eq!(
        restored.view_cursor_settings_for(view),
        CursorSettings::default()
    );

    let minimal: CursorSettings = serde_json::from_str(r#"{"mode":"follow"}"#)?;
    assert_eq!(
        minimal,
        CursorSettings {
            mode: CursorMode::Follow,
            ..CursorSettings::default()
        }
    );
    assert_eq!(serde_json::to_string(&CursorMode::Magnet)?, "\"magnet\"");
    assert_eq!(
        serde_json::to_string(&CursorLines::Vertical)?,
        "\"vertical\""
    );
    Ok(())
}

#[test]
fn visual_open_replace_preserves_cursor_only_on_graphical_views() -> TestResult {
    let mut state = CoreState::new();
    let path = fixture("simple.csv");
    let view = open_plot(&mut state)?;
    state.execute("cursor mode=magnet labels=false lines=vertical highlight=false")?;
    let settings = state.cursor_settings();
    state.execute(&format!(
        "{} x=x y=y place=replace view={}",
        open_command(&path),
        view.get()
    ))?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Plot));
    assert_eq!(state.view_cursor_settings_for(view), settings);

    state.execute("series-remove series=1")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Empty));
    assert_eq!(
        state.view_cursor_settings_for(view),
        settings,
        "empty view remembers cursor settings"
    );
    state.execute(&format!(
        "{} x=x y=y place=replace view={}",
        open_command(&path),
        view.get()
    ))?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Plot));
    assert_eq!(
        state.view_cursor_settings_for(view),
        CursorSettings::default()
    );

    let mut chart_state = open_ohlc_fixture()?;
    let chart = chart_state.focus_path().view.ok_or("chart view")?;
    chart_state.execute("cursor mode=follow labels=no lines=horizontal")?;
    let chart_settings = chart_state.view_cursor_settings_for(chart);
    chart_state.execute(&format!(
        "{} ohlc=open,high,low,close place=replace view={}",
        open_command(&fixture("ohlc.csv")),
        chart.get()
    ))?;
    assert_eq!(chart_state.view_kind_for(chart), Some(ViewKind::Chart));
    assert_eq!(chart_state.view_cursor_settings_for(chart), chart_settings);
    Ok(())
}

#[test]
fn series_remove_remembers_cursor_while_table_conversion_resets_it() -> TestResult {
    let mut state = CoreState::new();
    let view = open_plot(&mut state)?;
    state.execute("cursor mode=follow labels=false lines=vertical highlight=false")?;
    let settings = state.cursor_settings();

    state.execute("series-remove series=1")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Empty));
    assert_eq!(state.view_cursor_settings_for(view), settings);
    state.execute("series-add dataset=1 x=x y=y")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Plot));
    assert_eq!(state.view_cursor_settings_for(view), settings);

    state.execute("series-remove series=1")?;
    assert_eq!(state.view_cursor_settings_for(view), settings);
    state.execute("table dataset=1")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Table));
    assert_eq!(
        state.view_cursor_settings_for(view),
        CursorSettings::default()
    );

    let mut state = CoreState::new();
    let plot = open_plot(&mut state)?;
    state.execute("cursor mode=magnet labels=no lines=horizontal highlight=no")?;
    state.execute(&format!(
        "{} place=replace view={}",
        open_command(&fixture("simple.csv")),
        plot.get()
    ))?;
    assert_eq!(state.view_kind_for(plot), Some(ViewKind::Table));
    assert_eq!(
        state.view_cursor_settings_for(plot),
        CursorSettings::default()
    );
    state.execute(&format!(
        "{} x=x y=y place=replace view={}",
        open_command(&fixture("simple.csv")),
        plot.get()
    ))?;
    assert_eq!(state.view_kind_for(plot), Some(ViewKind::Plot));
    assert_eq!(
        state.view_cursor_settings_for(plot),
        CursorSettings::default()
    );
    Ok(())
}
