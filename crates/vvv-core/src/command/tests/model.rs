// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Command-model conformance tests: selectors, datasets, tables, axes and
//! `CommandSpec` metadata.

use super::support::*;
use crate::command::CATALOG;
use crate::*;

#[test]
fn view_selector_targets_without_moving_focus() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;
    let one = state.focus_path().view.ok_or("root view")?;
    let two = state.create_view();
    assert_eq!(state.focus_path().view, Some(two));

    state.execute("range 0 1")?;
    assert_eq!(state.view_view_state_for(two).x.mode, ViewMode::Manual);
    assert_eq!(state.view_view_state_for(one).x.mode, ViewMode::Auto);

    state.execute("range 5 6 view=1")?;
    assert_eq!(
        state.focus_path().view,
        Some(two),
        "view= never moves focus"
    );
    assert_eq!(
        (
            state.view_view_state_for(one).x.min,
            state.view_view_state_for(one).x.max
        ),
        (5.0, 6.0)
    );
    assert_eq!(
        (
            state.view_view_state_for(two).x.min,
            state.view_view_state_for(two).x.max
        ),
        (0.0, 1.0)
    );

    let error = state
        .execute("range 0 1 view=9")
        .expect_err("unknown view must fail");
    assert!(error.to_string().contains("unknown view `9`"), "{error}");
    let error = state
        .execute("range 0 1 view=abc")
        .expect_err("malformed view must fail");
    assert!(
        error.to_string().contains("invalid view selector"),
        "{error}"
    );
    assert_eq!(state.focus_path().view, Some(two));
    Ok(())
}

#[test]
fn targeted_commands_require_a_focused_view_when_no_selector_is_given() {
    let mut state = CoreState::new();
    for line in [
        "range 0 1",
        "zoom 2",
        "pan 1",
        "fit",
        "pin",
        "vline 1",
        "hline 1",
        "zone 1 2",
        "clear-annotations",
        "view-style grid=false",
        "series-style mark=line",
    ] {
        let error = state.execute(line).expect_err(line);
        assert!(
            error.to_string().contains("no focused view"),
            "{line}: {error}"
        );
    }
}

#[test]
fn global_commands_reject_selectors_and_extra_arguments() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;
    for line in [
        "status view=1",
        "status dataset=1",
        "status extra",
        "help view=1",
        "help a b",
        "profile-list view=1",
        "profile-list extra",
        "profile-save name view=1",
        "profile-delete name axis=x",
        "quit view=1",
        "quit extra",
        "table view=1",
        "table pane=1",
        "table axis=x",
        "table series=1",
        "table extra",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    Ok(())
}

#[test]
fn unsupported_selectors_are_rejected_by_commands() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    for line in [
        "range 0 1 dataset=1",
        "fit pane=1",
        "pin series=1",
        "vline 1 dataset=1",
        "hline 1 pane=1",
        "clear-annotations axis=x",
        "chart pane=1 grid=false",
        "chart series=x grid=false",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    Ok(())
}

#[test]
fn annotations_and_viewport_target_explicit_views() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;
    let one = state.focus_path().view.ok_or("root view")?;
    let two = state.create_view();

    state.execute("vline 2024-01-02 view=1")?;
    state.execute("hline 5 axis=right view=1")?;
    state.execute("zone 2024-01-02 2024-01-03 view=1")?;
    assert_eq!(state.view_annotations_for(one).len(), 3);
    assert!(state.annotations().is_empty(), "focused view untouched");
    assert_eq!(state.focus_path().view, Some(two));

    state.execute("zoom 2 view=1")?;
    state.execute("pan 1h view=1")?;
    state.execute("pin view=1")?;
    assert_eq!(state.view_view_state_for(one).x.mode, ViewMode::Manual);
    assert_eq!(state.focus_path().view, Some(two));

    state.execute("clear-annotations view=1 confirm=true")?;
    assert!(state.view_annotations_for(one).is_empty());
    assert_eq!(state.focus_path().view, Some(two));

    state.execute("fit view=1")?;
    assert_eq!(state.view_view_state_for(one).x.mode, ViewMode::Auto);
    assert_eq!(state.focus_path().view, Some(two));

    let error = state.execute("vline 1 view=9").expect_err("unknown view");
    assert!(error.to_string().contains("unknown view"), "{error}");
    let error = state
        .execute("clear-annotations view=2 confirm=true")
        .expect_err("empty target view");
    assert!(
        error.to_string().contains("no annotations to clear"),
        "{error}"
    );
    assert!(!error.is_confirmation_required(), "{error}");
    Ok(())
}

#[test]
fn chart_targets_view_series_ids_and_dataset() -> TestResult {
    let dataset = temp_file("chart-targets", "csv");
    std::fs::write(&dataset, "x,a,b\n1,10,100\n2,20,200\n")?;
    let path = quote(&dataset.to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!("open {path} x=x y=a,b"))?;
    let one = state.focus_path().view.ok_or("root view")?;
    let two = state.create_view();
    assert_eq!(state.focus_path().view, Some(two));

    state.execute("series-style view=1 series=2 mark=bars")?;
    assert_eq!(
        state.view_series_for(one)[1].presentation.mark,
        MarkKind::Bars
    );
    assert_eq!(
        state.view_series_for(one)[0].presentation.mark,
        MarkKind::Line
    );
    assert_eq!(state.focus_path().view, Some(two));

    state.execute("series-style view=1 series=a line-style=dashed")?;
    assert_eq!(
        state.view_series_for(one)[0].presentation.line_style,
        LineStyle::Dashed
    );

    state.execute("series-style view=1 series=b visible=false")?;
    assert!(!state.view_series_for(one)[1].presentation.visible);

    state.execute("view-style view=1 grid=false")?;
    assert_eq!(state.view_chart_style_for(one).x.grid, Some(false));
    assert_eq!(state.chart_style().x.grid, None);
    assert_eq!(state.focus_path().view, Some(two));

    let error = state
        .execute("series-style view=1 dataset=1 series=b mark=bars")
        .expect_err("dataset not supported");
    assert!(error.to_string().contains("not supported"), "{error}");
    let error = state
        .execute("series-style view=1 series=9 mark=bars")
        .expect_err("out of range series id");
    assert!(error.to_string().contains("out of range"), "{error}");
    let error = state
        .execute("series-style view=1 series=nope mark=bars")
        .expect_err("unknown series");
    assert!(error.to_string().contains("unknown series"), "{error}");

    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn chart_rejects_ambiguous_series_name_without_id_or_dataset() -> TestResult {
    let dataset = temp_file("chart-dup-series", "csv");
    std::fs::write(&dataset, "x,dup,dup\n1,10,20\n2,20,30\n")?;
    let path = quote(&dataset.to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!("open {path} x=1 y=2,3"))?;
    let error = state
        .execute("series-style series=dup mark=bars")
        .expect_err("duplicate names must be ambiguous");
    assert!(error.to_string().contains("ambiguous series"), "{error}");
    state.execute("series-style series=2 mark=bars")?;
    assert_eq!(state.view_series()[1].presentation.mark, MarkKind::Bars);
    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn series_ids_restart_on_view_replacement() -> TestResult {
    let dataset = temp_file("series-ids", "csv");
    std::fs::write(&dataset, "x,a,b\n1,10,100\n2,20,200\n")?;
    let path = quote(&dataset.to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!("open {path} x=x y=a,b"))?;
    assert_eq!(
        state
            .view_series()
            .iter()
            .map(|series| series.id.get())
            .collect::<Vec<_>>(),
        [1, 2]
    );
    state.execute(&format!("open {path} x=x y=a"))?;
    assert_eq!(
        state
            .view_series()
            .iter()
            .map(|series| series.id.get())
            .collect::<Vec<_>>(),
        [1]
    );
    state.execute(&format!("open {path} x=x y=b,a"))?;
    assert_eq!(
        state
            .view_series()
            .iter()
            .map(|series| (series.id.get(), series.dataset_series))
            .collect::<Vec<_>>(),
        [(1, 0), (2, 1)]
    );
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["b", "a"])
    );
    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn table_views_are_per_view_and_graphical_views_are_independent() -> TestResult {
    let mut state = CoreState::new();
    let simple = fixture("simple.csv");
    state.execute(&open_command(&simple))?;
    let table_one = state.focus_path().view.ok_or("table one")?;
    assert_eq!(state.view_kind_for(table_one), Some(ViewKind::Table));
    assert_eq!(
        state.view_table_for(table_one).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );

    let timestamp = fixture("timestamp.csv");
    state.execute(&format!("{} x=date y=close", open_command(&timestamp)))?;
    let plot = state.focus_path().view.ok_or("plot view")?;
    assert_ne!(plot, table_one);
    assert_eq!(state.view_kind_for(plot), Some(ViewKind::Plot));
    assert!(state.view_table_for(plot).is_none());
    assert_eq!(
        state.view_table_for(table_one).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );

    state.execute(&format!("{} place=new", open_command(&simple)))?;
    let table_two = state.focus_path().view.ok_or("table two")?;
    assert_ne!(table_two, table_one);
    assert_eq!(state.view_kind_for(table_two), Some(ViewKind::Table));
    assert_eq!(
        state.view_table_for(table_two).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );

    let output = state.execute("table dataset=2 hide=date")?;
    assert!(output.message.contains("dataset 2"), "{}", output.message);
    assert_eq!(
        state.view_table_for(table_two).map(|table| table.dataset),
        Some(DatasetId::new(2).ok_or("id")?)
    );
    assert_eq!(
        state
            .view_table_for(table_two)
            .ok_or("table two")?
            .columns
            .visible(),
        [false, true]
    );
    assert_eq!(
        state.view_table_for(table_one).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );
    assert_eq!(
        state
            .view_table_for(table_one)
            .ok_or("table one")?
            .columns
            .visible(),
        [true, true]
    );
    assert_eq!(state.focus_path().view, Some(table_two));

    state.execute("table dataset=timestamp")?;
    assert_eq!(
        state.view_table_for(table_two).map(|table| table.dataset),
        Some(DatasetId::new(2).ok_or("id")?)
    );
    state.execute("table dataset=1")?;
    assert_eq!(
        state
            .view_table_for(table_two)
            .ok_or("table two")?
            .columns
            .visible(),
        [true, true],
        "switching datasets resets hidden columns"
    );
    let error = state
        .execute("table dataset=9")
        .expect_err("unknown dataset");
    assert!(error.to_string().contains("unknown dataset"), "{error}");
    assert_eq!(
        state.view_table_for(table_two).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );
    Ok(())
}

#[test]
fn table_dataset_name_must_be_unique() -> TestResult {
    let root = std::env::temp_dir().join(format!("vvv-table-{}", std::process::id()));
    let first_dir = root.join("a");
    let second_dir = root.join("b");
    std::fs::create_dir_all(&first_dir)?;
    std::fs::create_dir_all(&second_dir)?;
    let first = first_dir.join("same.csv");
    let second = second_dir.join("same.csv");
    std::fs::write(&first, "x,y\n1,2\n3,4\n")?;
    std::fs::write(&second, "x,y\n5,6\n7,8\n")?;

    let mut state = CoreState::new();
    state.execute(&open_command(&first))?;
    state.execute(&open_command(&second))?;
    let error = state
        .execute("table dataset=same")
        .expect_err("duplicate names require an id");
    assert!(error.to_string().contains("ambiguous dataset"), "{error}");
    state.execute("table dataset=1")?;
    let view = state.focus_path().view.ok_or("table view")?;
    assert_eq!(
        state.view_table_for(view).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );
    assert_eq!(
        state.table_data_for(view).ok_or("table data")?.rows[0],
        ["1", "2"]
    );

    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn status_reports_datasets_and_focus() -> TestResult {
    let mut state = CoreState::new();
    let simple = fixture("simple.csv");
    let timestamp = fixture("timestamp.csv");
    state.execute(&open_command(&simple))?;
    let output = state.execute("status")?;
    let Some(Payload::Status(report)) = output.payload.clone() else {
        return Err("missing status payload".into());
    };
    assert_eq!(report.focus, "view:1");
    assert_eq!(report.dataset, None);
    assert_eq!(report.table_dataset, Some(DatasetId(1)));
    assert_eq!(report.datasets.len(), 1);
    assert!(
        report.datasets[0].displayed,
        "dataset shown in the focused table view"
    );
    assert!(output.message.contains("dataset: <none>"));
    assert!(output.message.contains("focus: view:1"));
    assert!(
        output
            .message
            .contains(&format!("1=simple {}", simple.display()))
    );
    let position = |needle: &str| output.message.find(needle).unwrap_or(usize::MAX);
    assert!(position("dataset:") < position("datasets:"));
    assert!(position("datasets:") < position("focus:"));
    assert!(position("focus:") < position("axis:"));

    state.execute(&open_command(&timestamp))?;
    let output = state.execute("status")?;
    let Some(Payload::Status(report)) = output.payload else {
        return Err("missing status payload".into());
    };
    assert_eq!(report.focus, "view:2");
    assert_eq!(report.dataset, Some(timestamp));
    assert_eq!(
        report.table_dataset,
        Some(DatasetId(1)),
        "the first table view keeps dataset 1"
    );
    assert_eq!(report.datasets.len(), 2);
    assert!(
        report.datasets[0].displayed,
        "dataset 1 is shown in the table view"
    );
    assert!(
        report.datasets[1].displayed,
        "dataset 2 feeds the focused graphical view"
    );
    assert!(output.message.contains("displayed"));
    Ok(())
}

#[test]
fn axes_use_symmetric_side_and_group_names() -> TestResult {
    let mut generic = open_chart_dataset("axes-names", "x,a\n0,1\n1,2\n", "a")?;
    generic.execute("range 0 10 axis=bottom")?;
    assert_eq!(generic.viewport().x_min, 0.0);
    assert_eq!(generic.axis_view(ViewAxis::X).mode, ViewMode::Manual);
    assert!(generic.execute("range 0 10 axis=top").is_err());
    assert!(generic.execute("range 0 10 axis=left2").is_err());
    assert!(generic.execute("range 0 10 axis=y").is_err());
    assert!(generic.execute("range 0 10 axis=all").is_err());
    assert!(generic.execute("fit axes=").is_err());
    assert!(generic.execute("fit axes=x,").is_err());
    assert!(generic.execute("fit axes=x,,right").is_err());
    assert!(generic.execute("fit axes=x,right,x").is_ok());

    let mut ohlc = open_ohlc_fixture()?;
    assert!(ohlc.execute("range 0 10 axis=y").is_ok());
    assert_eq!(ohlc.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
    assert!(ohlc.execute("range 0 10 axis=all").is_err());
    assert!(ohlc.execute("fit axes=y").is_ok());
    assert_eq!(ohlc.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
    assert!(ohlc.execute("fit axes=all").is_ok());
    assert!(ohlc.execute("fit axes=bottom,right").is_ok());
    assert!(ohlc.execute("range 0 10 axis=top").is_err());
    assert!(ohlc.execute("hline 1 axis=y").is_ok());
    assert!(matches!(
        ohlc.annotations().last(),
        Some(Annotation::HorizontalLine {
            axis: YAxis::Right,
            ..
        })
    ));
    Ok(())
}

#[test]
fn fit_and_pin_reject_unknown_and_extra_arguments() -> TestResult {
    let mut state = open_chart_dataset("fit-pin-args", "x,a\n0,1\n1,2\n", "a")?;
    for line in [
        "fit extra",
        "fit mode=auto",
        "pin extra",
        "pin mode=manual",
        "range 0 1 mode=auto",
        "range 0 1 extra",
        "zoom 2 extra",
        "pan 1 2 3",
        "vline 1 2",
        "hline",
        "zone 1 2 3",
        "clear-annotations extra",
        "view-style extra grid=false",
        "table numbers extra",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    let error = state.execute("range 0 1 mode=auto").expect_err("mode");
    assert_eq!(error.to_string(), "range: unknown option `mode`");
    Ok(())
}

#[test]
fn removed_and_reserved_commands_are_absent() -> TestResult {
    let names: Vec<&str> = CATALOG.iter().map(|spec| spec.name).collect();
    assert_eq!(
        names,
        [
            "open",
            "profile-save",
            "profile-list",
            "profile-delete",
            "dataset-list",
            "range",
            "zoom",
            "pan",
            "fit",
            "pin",
            "vline",
            "hline",
            "zone",
            "clear-annotations",
            "view-style",
            "cursor",
            "series-style",
            "series-add",
            "series-remove",
            "series-list",
            "view-add",
            "view-focus",
            "view-remove",
            "view-list",
            "layout",
            "view-sync",
            "status",
            "table",
            "help",
            "quit",
        ]
    );
    for absent in [
        "save",
        "load-session",
        "range-mode",
        "views",
        "counts",
        "screenshot",
        "reset",
        "view-open",
        "view-close",
    ] {
        assert!(find(absent).is_none(), "`{absent}` must not exist");
    }
    let mut state = CoreState::new();
    for line in [
        "save",
        "load-session x",
        "range-mode axis=x mode=auto",
        "view-open",
        "view-close confirm=true",
    ] {
        let error = state.execute(line).expect_err(line);
        assert!(
            error.to_string().contains("unknown command"),
            "{line}: {error}"
        );
        assert!(!error.to_string().contains("fit"), "{line}: {error}");
    }
    let error = state.execute("help save").expect_err("removed help");
    assert!(error.to_string().contains("unknown command"), "{error}");
    Ok(())
}

#[test]
fn command_spec_metadata_describes_every_command() -> TestResult {
    for spec in CATALOG.iter() {
        assert!(!spec.syntax.is_empty(), "{} syntax", spec.name);
        assert!(!spec.summary.is_empty(), "{} summary", spec.name);
        assert!(
            (1..=3).contains(&spec.examples.len()),
            "{} examples",
            spec.name
        );
        assert!(spec.summary.lines().count() == 1, "{} summary", spec.name);
    }
    let global = [
        "profile-save",
        "profile-list",
        "profile-delete",
        "dataset-list",
        "view-list",
        "status",
        "help",
        "quit",
    ];
    for name in global {
        let spec = find(name).ok_or(name)?;
        assert_eq!(spec.target, TargetClass::Global, "{name}");
        assert!(spec.selectors.is_empty(), "{name} selectors");
    }
    let targeted = [
        "range",
        "zoom",
        "pan",
        "fit",
        "pin",
        "vline",
        "hline",
        "zone",
        "clear-annotations",
        "view-style",
        "series-style",
        "series-add",
        "series-remove",
        "series-list",
        "view-remove",
        "layout",
        "view-sync",
        "table",
    ];
    for name in targeted {
        let spec = find(name).ok_or(name)?;
        assert_eq!(spec.target, TargetClass::Targeted, "{name}");
        assert!(
            spec.selectors.iter().any(|selector| selector.key == "view"),
            "{name} must accept view="
        );
    }
    for name in ["view-add", "view-focus"] {
        let spec = find(name).ok_or(name)?;
        assert_eq!(spec.target, TargetClass::Targeted, "{name}");
        assert!(!spec.selectors.iter().any(|selector| selector.key == "view"));
    }
    assert_eq!(
        find("open").map(|spec| spec.target),
        Some(TargetClass::DataAndView)
    );
    assert_eq!(
        find("open")
            .and_then(|spec| spec.selectors.first())
            .map(|selector| selector.key),
        Some("view")
    );
    let table = find("table").ok_or("table")?;
    assert_eq!(table.target, TargetClass::Targeted);
    for key in ["view", "dataset"] {
        assert!(
            table.selectors.iter().any(|selector| selector.key == key),
            "table missing selector {key}"
        );
    }
    let view_style = find("view-style").ok_or("view-style")?;
    for key in ["axes", "view", "pane"] {
        assert!(
            view_style
                .selectors
                .iter()
                .any(|selector| selector.key == key),
            "view-style missing selector {key}"
        );
    }
    let series_style = find("series-style").ok_or("series-style")?;
    for key in ["series", "view", "pane"] {
        assert!(
            series_style
                .selectors
                .iter()
                .any(|selector| selector.key == key),
            "series-style missing selector {key}"
        );
    }
    assert_eq!(
        find("clear-annotations").map(|spec| spec.availability),
        Some(Availability::NeedsAnnotations)
    );

    let mut state = CoreState::new();
    let clear = find("clear-annotations").ok_or("clear")?;
    assert_eq!(
        clear.unavailable_reason(&state),
        Some("No annotations to clear")
    );
    state.create_view();
    assert_eq!(
        clear.unavailable_reason(&state),
        Some("No annotations to clear")
    );
    state.execute("vline 1")?;
    assert_eq!(clear.unavailable_reason(&state), None);

    let save_profile = find("profile-save").ok_or("profile-save")?;
    assert_eq!(
        save_profile.unavailable_reason(&CoreState::new()),
        Some("No active profile")
    );
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    assert_eq!(save_profile.unavailable_reason(&state), None);

    let detail = state.execute("help table")?;
    assert!(detail.message.contains("selectors:"));
    assert!(detail.message.contains("view=<id>"));
    assert!(detail.message.contains("dataset=<id|name>"));
    assert!(detail.message.contains("options:"));
    assert!(detail.message.contains("numbers=<bool>"));
    assert!(detail.message.contains("examples:"));
    assert!(detail.message.contains("table dataset=2"));
    Ok(())
}

#[test]
fn dataset_and_series_ids_parse_and_display() -> TestResult {
    assert_eq!(DatasetId::parse("2"), DatasetId::new(2));
    assert_eq!(DatasetId::parse("0"), None);
    assert_eq!(DatasetId::parse("x"), None);
    assert_eq!(DatasetId::new(3).ok_or("id")?.to_string(), "3");
    assert_eq!(SeriesId::parse("7"), SeriesId::new(7));
    assert_eq!(SeriesId::parse("-1"), None);
    assert_eq!(SeriesId::new(4).ok_or("id")?.to_string(), "4");
    Ok(())
}

#[test]
fn open_view_selector_validates_even_for_dataset_only_files() -> TestResult {
    let mut state = CoreState::new();
    let path = quote(&fixture("simple.csv").to_string_lossy());
    let error = state
        .execute(&format!("open {path} view=9"))
        .expect_err("unknown view");
    assert!(error.to_string().contains("unknown view `9`"), "{error}");
    assert!(state.datasets().is_empty());

    state.execute(&open_command(&fixture("timestamp.csv")))?;
    let view = state.focus_path().view.ok_or("view")?;
    let error = state
        .execute(&format!("open {path} view={}", view.get()))
        .expect_err("dataset-only view needs place=replace");
    assert!(
        error
            .to_string()
            .contains("view= requires explicit place=replace"),
        "{error}"
    );
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Plot));

    let output = state.execute(&format!("open {path} place=replace view={}", view.get()))?;
    assert!(
        output
            .message
            .contains(&format!("table view {view} replaced")),
        "{}",
        output.message
    );
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Table));
    assert_eq!(state.focus_path().view, Some(view));
    Ok(())
}

#[test]
fn table_hide_rejects_empty_list_items() -> TestResult {
    let mut state = CoreState::new();
    assert!(state.execute(&open_command(&fixture("simple.csv"))).is_ok());
    let error = state.execute("table hide=1,,2").expect_err("empty item");
    assert!(error.to_string().contains("empty column item"), "{error}");
    let error = state.execute("table hide=,").expect_err("empty item");
    assert!(error.to_string().contains("empty column item"), "{error}");
    Ok(())
}
