// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Status, data-table, and help introspection tests.

use super::support::*;
use crate::command::CATALOG;
use crate::*;

#[test]
fn status_reports_per_axis_modes() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("range 1 2")?;
    let output = state.execute("status")?;
    assert!(output.message.contains("view: x manual"));
    assert!(output.message.contains("left auto"));
    assert!(output.message.contains("right auto"));
    Ok(())
}

#[test]
fn status_returns_structured_payload() -> TestResult {
    let mut state = CoreState::new();
    let path = fixture("simple.csv");
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;
    state.execute("vline 1")?;
    let output = state.execute("status")?;
    let Some(Payload::Status(report)) = output.payload else {
        return Err("missing status payload".into());
    };
    assert_eq!(report.points, 3);
    assert_eq!(report.series, ["y"]);
    assert_eq!(report.datasets.len(), 1);
    assert_eq!(report.datasets[0].id.get(), 1);
    assert_eq!(report.datasets[0].name, "simple");
    assert!(report.datasets[0].displayed);
    assert_eq!(report.focus, "view:1");
    assert_eq!(report.axis, Some(AxisKind::ContinuousNumeric));
    assert_eq!(report.annotations, 1);
    assert_eq!(report.dataset.as_deref(), Some(path.as_path()));
    assert_eq!(
        report.data_range,
        Some(Viewport {
            x_min: 0.0,
            x_max: 2.0,
            y_min: 1.0,
            y_max: 5.0,
        })
    );
    assert!(output.message.contains("points: 3"));
    assert!(output.message.contains("axis: continuous-numeric"));
    assert!(output.message.contains("data: x [0, 2] y [1, 5]"));
    assert!(output.message.contains("viewport: x ["));
    let position = |needle: &str| output.message.find(needle).unwrap_or(usize::MAX);
    assert!(position("dataset:") < position("axis:"));
    assert!(position("axis:") < position("data:"));
    assert!(position("data:") < position("points:"));
    assert!(position("points:") < position("annotations:"));
    assert!(position("annotations:") < position("viewport:"));
    Ok(())
}

#[test]
fn help_lists_catalog_and_single_command() -> TestResult {
    let mut state = CoreState::new();
    let output = state.execute("help")?;
    let Some(Payload::Help(report)) = output.payload else {
        return Err("missing help payload".into());
    };
    assert_eq!(report.commands.len(), CATALOG.len());

    let output = state.execute("help zoom")?;
    let Some(Payload::Help(report)) = output.payload else {
        return Err("missing help payload".into());
    };
    assert_eq!(report.commands.len(), 1);
    assert_eq!(report.commands[0].name, "zoom");
    Ok(())
}

#[test]
fn help_groups_commands_and_aligns_descriptions() -> TestResult {
    let mut state = CoreState::new();
    let output = state.execute("help")?;
    assert_eq!(output.message.lines().next(), Some("Data & Session"));
    assert!(output.message.contains("\n\nViewport & Navigation\n"));
    assert!(output.message.contains("\n  open "));
    assert!(!output.message.contains("\n  open <path>"));
    assert!(!output.message.contains("[Data & Session]"));

    let range = output
        .message
        .lines()
        .find(|line| line.trim_start().starts_with("range "))
        .ok_or("missing range row")?;
    let zoom = output
        .message
        .lines()
        .find(|line| line.trim_start().starts_with("zoom "))
        .ok_or("missing zoom row")?;
    assert_eq!(
        range.find("Set a manual visible range"),
        zoom.find("Zoom one axis")
    );

    let output = state.execute("help zoom")?;
    assert!(
        output
            .message
            .starts_with("zoom <factor> [axis=<id>] [pane=<id>] [view=<id>]\n  Zoom one axis")
    );
    assert!(output.message.contains("aliases: z"));
    assert!(output.message.contains("category: Viewport & Navigation"));
    assert!(output.message.contains("selectors:"));
    assert!(
        output
            .message
            .contains("axis=<bottom|top|left|right|x|y|all>")
    );
    assert!(output.message.contains("examples:"));
    Ok(())
}

#[test]
fn help_open_lists_parsing_options() -> TestResult {
    let mut state = CoreState::new();
    let output = state.execute("help open")?;
    for key in [
        "profile=<name>",
        "delimiter=<char>",
        "comment=<char>",
        "trim=<bool>",
        "header=<bool>",
        "datetime-column=<col>",
        "datetime-format=<template>",
        "zone=<zone>",
        "epoch=<s|ms>",
        "x=<col>",
        "x-kind=<kind>",
        "y=<cols>",
        "ohlc=<cols>",
        "volume=<col>",
        "exclude=<cols>",
        "number-locale=<locale>",
        "on-error=<abort|ignore>",
    ] {
        assert!(
            output.message.contains(key),
            "help open missing `{key}`:\n{}",
            output.message
        );
    }
    Ok(())
}

#[test]
fn help_table_lists_table_options() -> TestResult {
    let mut state = CoreState::new();
    let output = state.execute("help table")?;
    for key in [
        "numbers=<bool>",
        "pad=<n>",
        "hide=<columns>",
        "search=<text>",
    ] {
        assert!(
            output.message.contains(key),
            "help table missing `{key}`:\n{}",
            output.message
        );
    }
    Ok(())
}

#[test]
fn help_catalog_keeps_options_out_of_the_table() -> TestResult {
    let mut state = CoreState::new();
    let catalog = state.execute("help")?;
    let open_row = catalog
        .message
        .lines()
        .find(|line| line.trim_start().starts_with("open "))
        .ok_or("missing open row")?;
    assert!(open_row.contains("Open a local CSV dataset"));
    assert!(
        !open_row.contains("datetime-column"),
        "options belong to `help open`, not the catalog: {open_row}"
    );
    assert!(
        !open_row.contains("<path>"),
        "catalog lists names only, arguments belong to `help open`: {open_row}"
    );

    let detail = state.execute("help open")?;
    assert!(detail.message.contains("datetime-column=<col>"));
    Ok(())
}

#[test]
fn table_command_toggles_the_table_panel() -> TestResult {
    let mut state = CoreState::new();
    assert!(!state.show_table());
    assert!(state.row_numbers(), "row numbers default on");
    let shown = state.execute("table")?;
    assert!(state.show_table());
    assert_eq!(shown.message, "table shown");
    let hidden = state.execute("table")?;
    assert!(!state.show_table());
    assert_eq!(hidden.message, "table hidden");

    let numbers = state.execute("table numbers=true")?;
    assert!(state.show_table());
    assert!(state.row_numbers());
    assert_eq!(numbers.message, "row numbers on");
    assert_eq!(state.table_pad(), 2, "default column gap");
    let plain = state.execute("table numbers=no")?;
    assert!(!state.row_numbers());
    assert!(state.show_table());
    assert_eq!(plain.message, "row numbers off");

    let gap = state.execute("table pad=3")?;
    assert_eq!(state.table_pad(), 3);
    assert!(state.show_table());
    assert_eq!(gap.message, "column gap 3");

    let both = state.execute("table numbers=1 pad=4")?;
    assert!(state.row_numbers());
    assert_eq!(state.table_pad(), 4);
    assert!(state.show_table());
    assert_eq!(both.message, "row numbers on, column gap 4");
    Ok(())
}

#[test]
fn table_command_hides_columns_by_name_and_index() -> TestResult {
    let mut state = CoreState::new();
    assert!(
        state.execute("table hide=x").is_err(),
        "the hidden set needs a dataset"
    );
    state.execute(&open_command(&fixture("simple.csv")))?;

    let by_name = state.execute("table hide=y")?;
    assert!(state.show_table());
    assert_eq!(by_name.message, "hidden y");
    assert_eq!(state.table_columns().visible(), [true, false]);

    let by_index = state.execute("table hide=1")?;
    assert_eq!(by_index.message, "hidden x");
    assert_eq!(
        state.table_columns().visible(),
        [false, true],
        "a new hide= value replaces the hidden set"
    );

    let both = state.execute("table hide=1,y")?;
    assert_eq!(both.message, "hidden x,y");
    assert_eq!(state.table_columns().visible(), [false, false]);

    let cleared = state.execute("table hide=")?;
    assert_eq!(cleared.message, "all columns visible");
    assert_eq!(state.table_columns().visible(), [true, true]);
    Ok(())
}

#[test]
fn table_hide_rejects_unknown_columns_and_indices() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("simple.csv")))?;
    for (line, needle) in [
        ("table hide=z", "unknown column `z`"),
        ("table hide=#x", "unknown column `#x`"),
        ("table hide=0", "out of range 1..=2"),
        ("table hide=3", "out of range 1..=2"),
    ] {
        let error = state.execute(line).expect_err(line);
        assert!(
            matches!(&error, CommandError::Execution(message) if message.contains(needle)),
            "{line}: {error}"
        );
    }
    assert_eq!(
        state.table_columns().visible(),
        [true, true],
        "invalid values change nothing"
    );
    Ok(())
}

#[test]
fn table_hide_accepts_a_literal_hash_name() -> TestResult {
    let dataset = temp_file("hash-name", "csv");
    std::fs::write(&dataset, "x,#1\n1,2\n3,4\n")?;
    let mut state = CoreState::new();
    state.execute(&open_command(&dataset))?;

    let output = state.execute("table hide=#1")?;
    assert_eq!(output.message, "hidden #1");
    assert_eq!(state.table_columns().visible(), [true, false]);

    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn table_hide_rejects_ambiguous_duplicate_names() -> TestResult {
    let dataset = temp_file("duplicate-names", "csv");
    std::fs::write(&dataset, "a,col,col\n1,2,3\n")?;
    let mut state = CoreState::new();
    state.execute(&open_command(&dataset))?;

    let error = state
        .execute("table hide=col")
        .expect_err("a shared name is ambiguous");
    assert!(
        matches!(&error, CommandError::Execution(message)
            if message.contains("ambiguous column `col`")),
        "{error}"
    );

    let hidden = state.execute("table hide=2")?;
    assert_eq!(hidden.message, "hidden col");
    assert_eq!(state.table_columns().visible(), [true, false, true]);

    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn open_resolves_column_refs_by_name_or_one_based_index() -> TestResult {
    let dataset = temp_file("column-refs", "csv");
    std::fs::write(&dataset, "date,a,b\n1,10,100\n2,20,200\n")?;
    let path = quote(&dataset.to_string_lossy());
    let mut state = CoreState::new();

    state.execute(&format!("open {path} x=1 y=3"))?;
    assert_eq!(state.series_count(), 1);
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["b"])
    );

    state.execute(&format!("open {path} x=date y=a,b"))?;
    assert_eq!(state.series_count(), 2);

    for (options, needle) in [
        ("x=1 y=0", "out of range 1..=3"),
        ("x=1 y=9", "out of range 1..=3"),
        ("x=1 y=missing", "unknown column `missing`"),
        ("x=1 y=1", "same column"),
        ("x=1 y=2,2", "duplicate y column"),
    ] {
        let error = state
            .execute(&format!("open {path} {options}"))
            .expect_err(options);
        assert!(
            matches!(&error, CommandError::Execution(message) if message.contains(needle)),
            "{options}: {error}"
        );
    }

    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn table_search_sets_and_clears_the_query() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("simple.csv")))?;
    assert_eq!(state.table_search(), "");

    let set = state.execute("table search=open")?;
    assert!(state.show_table());
    assert_eq!(set.message, "search `open`");
    assert_eq!(state.table_search(), "open");

    let words = state.execute("table search=\"open high\"")?;
    assert_eq!(words.message, "search `open high`");
    assert_eq!(state.table_search(), "open high");

    let cleared = state.execute("table search=")?;
    assert_eq!(cleared.message, "search cleared");
    assert_eq!(state.table_search(), "");
    assert!(state.show_table());
    Ok(())
}

#[test]
fn table_search_is_independent_of_column_visibility() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("simple.csv")))?;

    state.execute("table hide=y")?;
    assert_eq!(state.table_search(), "");

    state.execute("table search=hello")?;
    assert_eq!(state.table_columns().visible(), [true, false]);

    state.execute("table hide=1")?;
    assert_eq!(state.table_search(), "hello");
    assert_eq!(state.table_columns().visible(), [false, true]);
    Ok(())
}

#[test]
fn open_clears_the_table_search() -> TestResult {
    let mut state = CoreState::new();
    let path = open_command(&fixture("simple.csv"));
    state.execute(&path)?;
    state.execute("table search=hello")?;
    state.execute(&path)?;
    assert_eq!(state.table_search(), "");
    Ok(())
}

#[test]
fn table_command_rejects_legacy_forms_and_bad_values() {
    let mut state = CoreState::new();
    for line in ["table numbers", "table pad 2", "table numbers pad 2"] {
        let error = state
            .execute(line)
            .expect_err("positional options must be rejected");
        assert!(
            matches!(&error, CommandError::Execution(message)
                if message.contains("unexpected argument(s)")
                    && message.contains("numbers=true")),
            "{line}: {error}"
        );
    }
    assert!(!state.show_table(), "rejected lines change nothing");
    assert!(state.row_numbers(), "row numbers are on by default");

    for line in ["table pad=0", "table pad=1.5", "table pad=x"] {
        let error = state
            .execute(line)
            .expect_err("invalid pad values must be rejected");
        assert!(
            matches!(&error, CommandError::Execution(message)
                if message.contains("pad must be a whole number >= 1")),
            "{line}: {error}"
        );
    }
    assert!(!state.show_table(), "invalid values show no table");

    let unknown = state
        .execute("table bogus=1")
        .expect_err("unknown options must be rejected");
    assert!(
        matches!(&unknown, CommandError::Execution(message)
            if message.contains("unknown option `bogus`")
                && message.contains("numbers=true")),
        "{unknown}"
    );

    let bad_bool = state
        .execute("table numbers=maybe")
        .expect_err("invalid booleans must be rejected");
    assert!(
        matches!(&bad_bool, CommandError::Execution(message)
            if message.contains("numbers must be true or false")),
        "{bad_bool}"
    );

    assert!(state.execute("table numbers=true pad=0").is_err());
    assert!(
        state.row_numbers(),
        "options are validated before any state changes"
    );
}

#[test]
fn help_view_and_series_style_list_their_keys() -> TestResult {
    let mut state = CoreState::new();
    let detail = state.execute("help view-style")?;
    assert!(
        detail
            .message
            .starts_with("view-style [axes=<list>] [pane=<id>] [view=<id>] [key=value ...]")
    );
    for key in [
        "axes=<bottom|top|left|right|x|y|all>",
        "axis=<bool|auto>",
        "axis-line=<bool|auto>",
        "grid=<bool|auto>",
        "overlay-ratio=<0..=1>",
        "ratio=<0..1>",
        "pane=<id>",
    ] {
        assert!(
            detail.message.contains(key),
            "help view-style missing `{key}`:\n{}",
            detail.message
        );
    }
    assert!(detail.message.contains("category: Views & Layout"));
    assert!(detail.message.contains("examples:"));

    let detail = state.execute("help series-style")?;
    assert!(
        detail
            .message
            .starts_with("series-style [series=<list>] [pane=<id>] [view=<id>] [key=value ...]")
    );
    for key in [
        "volume=<overlay|pane|off|bool>",
        "pane=<id>",
        "series=<id|name>",
        "mark=<line|area|scatter|bars|candles|ohlc-bars>",
        "color=<#rrggbb[,<#rrggbb>]|empty>",
        "line-width=<n>",
        "marker-size=<n>",
        "line-style=<solid|dashed|dotted>",
        "fill-alpha=<0..1>",
        "base=<n>",
        "step=<bool>",
        "y-axis=<left|right>",
        "log=<bool>",
        "stack=<name|empty>",
        "visible=<bool>",
        "band=<0..=1>",
    ] {
        assert!(
            detail.message.contains(key),
            "help series-style missing `{key}`:\n{}",
            detail.message
        );
    }
    assert!(detail.message.contains("category: Series"));
    assert!(!detail.message.contains("aliases:"));
    assert!(!detail.message.contains("dataset=<id|name>"));
    assert!(!detail.message.contains("overlay-height="));
    assert!(!detail.message.contains("overlay-ratio="));
    assert!(detail.message.contains("multi-target"));
    assert!(detail.message.contains("examples:"));

    let catalog = state.execute("help")?;
    assert!(catalog.message.contains("\n\nSeries\n"));
    assert!(catalog.message.contains("\n  view-style "));
    assert!(catalog.message.contains("\n  series-style "));
    let series = catalog.message.find("\n\nSeries\n").ok_or("Series")?;
    let views = catalog
        .message
        .find("\n\nViews & Layout\n")
        .ok_or("Views")?;
    let view_style = catalog
        .message
        .find("\n  view-style ")
        .ok_or("view-style")?;
    let series_style = catalog
        .message
        .find("\n  series-style ")
        .ok_or("series-style")?;
    assert!(series < series_style && series_style < views);
    assert!(views < view_style);
    assert!(!catalog.message.contains("\n  chart "));
    assert!(!catalog.message.contains("\n  chart ["));
    assert_eq!(CATALOG.len(), 29);
    Ok(())
}

#[test]
fn dataset_list_reports_profile_displayed_and_rejects_selectors() -> TestResult {
    let mut state = CoreState::new();
    let empty = state.execute("dataset-list")?;
    assert_eq!(empty.message, "no datasets");
    assert_eq!(
        empty.payload,
        Some(Payload::DatasetList(DatasetListReport {
            datasets: Vec::new()
        }))
    );

    let simple = fixture("simple.csv");
    let timestamp = fixture("timestamp.csv");
    state.execute(&open_command(&simple))?;
    state.execute(&open_command(&timestamp))?;
    let focus = state.focus_snapshot();
    let table = state.table_dataset_id();
    let generation = state.data_generation();
    let output = state.execute("dataset-list")?;
    assert_eq!(state.focus_snapshot(), focus);
    assert_eq!(state.table_dataset_id(), table);
    assert_eq!(state.data_generation(), generation);
    let Some(Payload::DatasetList(report)) = output.payload.clone() else {
        return Err("missing dataset-list payload".into());
    };
    assert_eq!(report.datasets.len(), 2);
    let first = &report.datasets[0];
    assert_eq!(first.id.get(), 1);
    assert_eq!(first.name, "simple");
    assert_eq!(first.path, simple);
    assert!(!first.displayed, "the table switched to the second dataset");
    assert_eq!(first.profile, crate::profile::ParsingProfile::default());
    let second = &report.datasets[1];
    assert_eq!(second.id.get(), 2);
    assert_eq!(second.name, "timestamp");
    assert!(second.displayed);
    assert!(output.message.contains(&format!(
        "id=1 name=simple path={} displayed=false profile=inline delimiter=auto header=true trim=true comment=# on-error=abort",
        simple.display()
    )));
    assert!(output.message.contains(&format!(
        "id=2 name=timestamp path={} displayed=true",
        timestamp.display()
    )));

    for line in [
        "dataset-list view=1",
        "dataset-list dataset=1",
        "dataset-list pane=1",
        "dataset-list extra",
        "dataset-list confirm=true",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    assert_eq!(state.focus_snapshot(), focus);
    Ok(())
}
