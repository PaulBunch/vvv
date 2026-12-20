// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Data loading, open modes, dataset registry and parsing-profile tests.

use super::support::*;
use crate::*;

#[test]
fn open_resets_viewport_and_records_path() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("vline 1")?;
    state.execute("range 5 10")?;
    let path = fixture("simple.csv");
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;
    assert_eq!(state.series_count(), 1);
    assert_eq!(state.point_count(), 3);
    assert_eq!(state.dataset_path(), Some(path.as_path()));
    let range = Viewport {
        x_min: 0.0,
        x_max: 2.0,
        y_min: 1.0,
        y_max: 5.0,
    };
    assert_eq!(state.data_range(), Some(range));
    let view = state.viewport();
    assert!((view.x_min - -0.06).abs() < 1e-9);
    assert!((view.x_max - 2.06).abs() < 1e-9);
    assert!((view.y_min - 0.88).abs() < 1e-9);
    assert!((view.y_max - 5.12).abs() < 1e-9);
    assert!(state.annotations().is_empty());
    Ok(())
}

#[test]
fn failed_open_keeps_previous_state() -> TestResult {
    let mut state = CoreState::new();
    let path = fixture("simple.csv");
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;
    state.execute("vline 1")?;
    let before = state.viewport();

    let missing = fixture("missing.csv");
    assert!(matches!(
        state.execute(&open_command(&missing)),
        Err(CommandError::Execution(_))
    ));
    assert_eq!(state.dataset_path(), Some(path.as_path()));
    assert_eq!(state.point_count(), 3);
    assert_eq!(state.viewport(), before);
    assert_eq!(state.annotations().len(), 1);

    let empty = fixture("empty.csv");
    assert!(matches!(
        state.execute(&open_command(&empty)),
        Err(CommandError::Execution(_))
    ));
    assert_eq!(state.dataset_path(), Some(path.as_path()));
    Ok(())
}

#[test]
fn invalid_csv_is_reported_with_line_number() {
    let mut state = CoreState::new();
    let error = state.execute(&open_command(&fixture("invalid.csv")));
    assert!(matches!(error, Err(CommandError::Execution(message)) if message.contains("line 3")));
    assert!(state.dataset_path().is_none());
    assert!(state.datasets().is_empty());
    assert!(state.focus_path().view.is_none());
}

#[test]
fn ambiguous_open_creates_a_focused_table_view() -> TestResult {
    let mut state = CoreState::new();
    let path = fixture("simple.csv");
    let output = state.execute(&open_command(&path))?;
    assert!(
        output
            .message
            .starts_with(&format!("opened {}", path.display()))
    );
    assert!(
        output
            .message
            .contains("dataset 1 added; table view 1 created")
    );
    assert_eq!(state.datasets().len(), 1);
    assert_eq!(
        state
            .dataset(DatasetId::new(1).ok_or("id")?)
            .map(|entry| entry.path.as_path()),
        Some(path.as_path())
    );
    let view = state.focus_path().view.ok_or("table view")?;
    assert_eq!(view.get(), 1);
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Table));
    assert_eq!(
        state.view_table_for(view).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );
    let table = state.view_table_for(view).ok_or("table state")?;
    assert!(table.row_numbers, "row numbers default on");
    assert_eq!(table.pad, None);
    assert_eq!(table.gap(), DEFAULT_TABLE_PAD);
    assert_eq!(table.search, "");
    assert_eq!(table.columns.visible(), [true, true]);
    assert_eq!(state.keyboard_focus(), KeyboardFocus::Table);
    assert_eq!(state.focus_coordinates(), "v:1");
    assert!(state.data().is_some_and(Dataset::is_empty));
    assert_eq!(state.point_count(), 0);
    assert_eq!(state.data_generation(), 0);
    assert!(state.table_revision() > 0);
    assert!(state.view_panes(view).is_empty());
    assert!(!state.view_is_ohlc(view));
    let data = state.table_data_for(view).ok_or("table data")?;
    assert_eq!(data.columns, ["x", "y"]);
    assert_eq!(data.rows.len(), 3);
    Ok(())
}

#[test]
fn auto_single_numeric_column_visualizes_with_index_x() -> TestResult {
    let dataset = temp_file("single-column", "csv");
    std::fs::write(&dataset, "value\n10\n20\n30\n")?;
    let mut state = CoreState::new();
    state.execute(&open_command(&dataset))?;
    assert_eq!(state.focus_path().view, Some(ViewId::new(1).ok_or("view")?));
    assert_eq!(state.axis_kind(), Some(AxisKind::DiscreteIndexed));
    assert_eq!(state.domain_key(), Some(KeyKind::Number));
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["value"])
    );
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 0.0,
            x_max: 2.0,
            y_min: 10.0,
            y_max: 30.0,
        })
    );
    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn auto_timestamp_and_one_numeric_column_visualizes() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;
    assert!(state.focus_path().view.is_some());
    assert_eq!(state.axis_kind(), Some(AxisKind::ContinuousDateTime));
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["close"])
    );
    assert_eq!(state.point_count(), 2);
    Ok(())
}

#[test]
fn ohlc_without_mapping_creates_a_table_view() -> TestResult {
    let mut state = CoreState::new();
    let output = state.execute(&open_command(&fixture("ohlc.csv")))?;
    assert!(output.message.contains("table view 1 created"));
    let view = state.focus_path().view.ok_or("table view")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Table));
    assert!(state.view_series_for(view).is_empty());
    assert!(state.view_panes(view).is_empty());
    assert_eq!(state.datasets().len(), 1);
    assert!(state.view_table_for(view).is_some());
    assert_eq!(state.keyboard_focus(), KeyboardFocus::Table);
    Ok(())
}

#[test]
fn explicit_mapping_requires_y_or_ohlc() {
    let path = quote(&fixture("simple.csv").to_string_lossy());
    let mut state = CoreState::new();
    let error = state
        .execute(&format!("open {path} x=x"))
        .expect_err("mapping without y/ohlc must fail");
    assert!(
        error
            .to_string()
            .contains("explicit mapping needs y=<columns> or ohlc=<four columns>"),
        "{error}"
    );
    assert!(state.datasets().is_empty());
    assert!(state.focus_path().view.is_none());
}

#[test]
fn open_places_new_views_by_default_and_focuses_them() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    assert_eq!(one.get(), 1);
    assert_eq!(state.layout(), SplitSide::Right);

    state.execute(&format!(
        "{} x=date y=close",
        open_command(&fixture("timestamp.csv"))
    ))?;
    let two = state.focus_path().view.ok_or("view two")?;
    assert_eq!(two.get(), 2);
    assert_eq!(state.focus_coordinates(), "v:2");
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [one, two]);
    assert_eq!(state.view_series_for(one).len(), 1);
    assert_eq!(state.view_series_for(two).len(), 1);
    Ok(())
}

#[test]
fn open_explicit_split_places_relative_to_focus_without_changing_layout() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;

    state.execute(&format!(
        "{} x=date y=close place=new split=left",
        open_command(&fixture("timestamp.csv"))
    ))?;
    let two = state.focus_path().view.ok_or("view two")?;
    assert_eq!(state.layout(), SplitSide::Right);
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [two, one]);

    state.execute("layout split=bottom")?;
    assert_eq!(state.layout(), SplitSide::Bottom);
    state.execute(&format!(
        "{} x=x y=y place=new",
        open_command(&fixture("simple.csv"))
    ))?;
    let three = state.focus_path().view.ok_or("view three")?;
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [two, three, one]);
    Ok(())
}

#[test]
fn open_rejects_invalid_placement_combinations() -> TestResult {
    let path = quote(&fixture("simple.csv").to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!("open {path} x=x y=y"))?;
    let one = state.focus_path().view.ok_or("view one")?;

    for (line, needle) in [
        (format!("open {path} x=x y=y view=1"), "place=replace"),
        (
            format!("open {path} x=x y=y place=new view=1"),
            "place=new cannot be combined with view=",
        ),
        (
            format!("open {path} x=x y=y split=right"),
            "split= requires explicit place=new",
        ),
        (
            format!("open {path} x=x y=y place=replace split=bottom"),
            "split= requires explicit place=new",
        ),
        (
            format!("open {path} x=x y=y place=sideways"),
            "unknown place",
        ),
        (format!("open {path} x=x y=y split=centre"), "unknown split"),
    ] {
        let error = state.execute(&line).expect_err(&line);
        assert!(error.to_string().contains(needle), "`{line}`: {error}");
    }
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [one]);
    Ok(())
}

#[test]
fn open_dataset_only_uses_standard_placement_rules() -> TestResult {
    let path = quote(&fixture("simple.csv").to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!("open {path}"))?;
    let one = state.focus_path().view.ok_or("view one")?;
    assert_eq!(state.view_kind_for(one), Some(ViewKind::Table));

    let error = state
        .execute(&format!("open {path} split=left"))
        .expect_err("split without place=new");
    assert!(
        error
            .to_string()
            .contains("split= requires explicit place=new"),
        "{error}"
    );
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [one]);

    state.execute(&format!("open {path} place=new split=left"))?;
    let two = state.focus_path().view.ok_or("view two")?;
    assert_ne!(two, one);
    assert_eq!(state.view_kind_for(two), Some(ViewKind::Table));
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [two, one]);

    let error = state
        .execute(&format!("open {path} view={}", one.get()))
        .expect_err("view without place=replace");
    assert!(
        error
            .to_string()
            .contains("view= requires explicit place=replace"),
        "{error}"
    );
    assert_eq!(state.focus_path().view, Some(two));

    let error = state
        .execute(&format!("open {path} place=new view={}", one.get()))
        .expect_err("place=new with view");
    assert!(
        error
            .to_string()
            .contains("place=new cannot be combined with view="),
        "{error}"
    );
    let error = state
        .execute(&format!("open {path} place=replace split=left"))
        .expect_err("replace with split");
    assert!(
        error
            .to_string()
            .contains("split= requires explicit place=new"),
        "{error}"
    );
    let error = state
        .execute(&format!("open {path} place=sideways"))
        .expect_err("bad place");
    assert!(error.to_string().contains("unknown place"), "{error}");
    let error = state
        .execute(&format!("open {path} split=centre"))
        .expect_err("bad split");
    assert!(error.to_string().contains("unknown split"), "{error}");
    assert_eq!(
        state.datasets().len(),
        1,
        "validation errors register nothing"
    );

    let output = state.execute(&format!("open {path} place=replace view={}", one.get()))?;
    assert!(
        output
            .message
            .contains(&format!("table view {one} replaced")),
        "{}",
        output.message
    );
    assert_eq!(state.view_kind_for(one), Some(ViewKind::Table));
    assert_eq!(state.focus_path().view, Some(one));
    assert_eq!(state.view_ids().collect::<Vec<_>>(), [two, one]);
    Ok(())
}

#[test]
fn open_dataset_only_replaces_a_graphical_view_with_a_table_view() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let view = state.focus_path().view.ok_or("view")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Plot));
    let output = state.execute(&format!(
        "{} place=replace",
        open_command(&fixture("simple.csv"))
    ))?;
    assert!(
        output.message.contains("table view 1 replaced"),
        "{}",
        output.message
    );
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Table));
    assert!(state.view_series_for(view).is_empty());
    assert!(state.data().is_some_and(Dataset::is_empty));
    assert_eq!(
        state.view_table_for(view).map(|table| table.dataset),
        Some(DatasetId::new(1).ok_or("id")?)
    );
    assert!(state.view_panes(view).is_empty());
    Ok(())
}

#[test]
fn visual_open_does_not_mutate_existing_table_views() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("simple.csv")))?;
    let table_view = state.focus_path().view.ok_or("table view")?;
    state.execute("table hide=y search=1 pad=4 numbers=false")?;
    state.execute(&format!(
        "{} x=date y=close",
        open_command(&fixture("timestamp.csv"))
    ))?;
    let visual = state.focus_path().view.ok_or("visual view")?;
    assert_ne!(visual, table_view);
    assert_eq!(state.view_kind_for(visual), Some(ViewKind::Plot));
    assert!(state.view_table_for(visual).is_none());
    let table = state.view_table_for(table_view).ok_or("table state")?;
    assert_eq!(table.dataset, DatasetId::new(1).ok_or("id")?);
    assert_eq!(table.columns.visible(), [true, false]);
    assert_eq!(table.search, "1");
    assert_eq!(table.pad, Some(4));
    assert!(!table.row_numbers);
    Ok(())
}

#[test]
fn layout_command_sets_global_side_without_moving_focus() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    let focus = state.focus_path().clone();
    assert_eq!(state.layout(), SplitSide::Right);

    let output = state.execute("layout")?;
    assert_eq!(output.message, "layout: right");
    state.execute("layout split=top")?;
    assert_eq!(state.layout(), SplitSide::Top);
    assert_eq!(state.focus_path(), &focus);
    assert_eq!(state.focus_path().view, Some(one));

    for line in [
        "layout place=new",
        "layout split=center",
        "layout split=left view=1",
        "layout split=left pane=1",
        "layout right",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    assert_eq!(state.layout(), SplitSide::Top);
    Ok(())
}

#[test]
fn dataset_entry_mapping_is_not_overwritten_by_reuse() -> TestResult {
    let dataset = temp_file("reuse-mapping", "csv");
    std::fs::write(&dataset, "x,a,b\n1,10,100\n2,20,200\n")?;
    let path = quote(&dataset.to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!("open {path} x=x y=a"))?;
    assert_eq!(
        state.datasets()[0]
            .dataset
            .series_names()
            .collect::<Vec<_>>(),
        ["a"]
    );
    state.execute(&format!("open {path} x=x y=b"))?;
    assert_eq!(state.datasets().len(), 1);
    assert_eq!(
        state.datasets()[0]
            .dataset
            .series_names()
            .collect::<Vec<_>>(),
        ["a"],
        "reuse for another view keeps the registered mapping"
    );
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["b"])
    );
    assert!(state.datasets()[0].name().contains("reuse-mapping"));
    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn dataset_identity_reuses_and_parsing_changes_create_new_ids() -> TestResult {
    let dataset = temp_file("identity", "csv");
    std::fs::write(&dataset, "x,a,b\n1,10,100\n2,20,200\n")?;
    let path = quote(&dataset.to_string_lossy());
    let mut state = CoreState::new();

    state.execute(&format!("open {path} x=x y=a"))?;
    assert_eq!(state.datasets().len(), 1);
    let first_id = state.datasets()[0].id;
    assert_eq!(first_id.get(), 1);
    assert_eq!(state.view_series().len(), 1);
    assert_eq!(state.view_series()[0].dataset, first_id);
    assert_eq!(state.view_series()[0].dataset_series, 0);

    // Same path, content and parsing options reuse the same dataset id.
    state.execute(&format!("open {path} x=x y=a"))?;
    assert_eq!(state.datasets().len(), 1);
    assert_eq!(state.datasets()[0].id, first_id);

    // Mapping change reuses the dataset id and updates the view series.
    state.execute(&format!("open {path} x=x y=b"))?;
    assert_eq!(state.datasets().len(), 1);
    assert_eq!(state.datasets()[0].id, first_id);
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["b"])
    );

    // A different parsing option set creates a new dataset with a new id.
    state.execute(&format!("open {path} delimiter=, x=x y=a"))?;
    assert_eq!(state.datasets().len(), 2);
    assert_eq!(state.datasets()[1].id.get(), 2);
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["a"])
    );

    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn view_selector_replaces_without_moving_focus() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view one")?;
    let two = state.create_view();
    assert_eq!(state.focus_path().view, Some(two));

    let output = state.execute(&format!(
        "{} place=replace view={}",
        open_command(&fixture("timestamp.csv")),
        one.get()
    ))?;
    assert!(output.message.starts_with("opened"));
    assert_eq!(state.focus_path().view, Some(two));
    assert_eq!(state.view_series_for(one).len(), 1);
    assert_eq!(
        state
            .view_series_for(one)
            .first()
            .map(|series| series.dataset),
        Some(DatasetId(2))
    );
    assert!(state.view_series_for(two).is_empty());
    Ok(())
}

#[test]
fn open_maps_multiple_y_series_and_lists_them_in_status() -> TestResult {
    let dataset = temp_file("multi", "csv");
    std::fs::write(&dataset, "date,a,b\n1,10,100\n2,20,200\n")?;
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {} x=date y=a,b",
        quote(&dataset.to_string_lossy())
    ))?;

    assert_eq!(state.series_count(), 2);
    assert_eq!(state.point_count(), 4);
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 1.0,
            x_max: 2.0,
            y_min: 10.0,
            y_max: 200.0,
        })
    );
    let data = state.data().ok_or("missing dataset")?;
    assert!(!data.name.is_empty());
    assert_eq!(data.series_names().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(state.view_series().len(), 2);
    assert_eq!(state.view_series()[0].id.get(), 1);
    assert_eq!(state.view_series()[1].id.get(), 2);

    let output = state.execute("status")?;
    assert!(output.message.contains("series: a, b"));
    let Some(Payload::Status(report)) = output.payload else {
        return Err("missing status payload".into());
    };
    assert_eq!(report.series, ["a", "b"]);

    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn open_inline_profile_builds_options() -> TestResult {
    let dataset = temp_file("inline", "csv");
    std::fs::write(&dataset, "! note\n1;2\n3;4\n")?;
    let path = quote(&dataset.to_string_lossy());

    let mut state = CoreState::new();
    state.execute(&format!(
        "open {path} delimiter=; header=false comment=! trim=true x=1 y=2"
    ))?;
    assert_eq!(state.point_count(), 2);
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 1.0,
            x_max: 3.0,
            y_min: 2.0,
            y_max: 4.0,
        })
    );
    assert!(state.profile.is_some());

    let error = state.execute(&format!("open {path} bogus=1"));
    assert!(
        matches!(error, Err(CommandError::Execution(message)) if message.contains("unknown option `bogus`"))
    );
    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn profile_save_list_delete_and_reopen_by_name() -> TestResult {
    let dataset = temp_file("profiles", "csv");
    std::fs::write(
        &dataset,
        "date;open;close\n02/01/2024;5;6\n03/01/2024;7;8\n",
    )?;
    let store = temp_file("profiles", "json");
    let _ = std::fs::remove_file(&store);
    let path = quote(&dataset.to_string_lossy());

    let mut state = CoreState::new();
    state.profile_store = Some(store.clone());
    state.execute(&format!(
        "open {path} delimiter=; datetime-column=date datetime-format=%d/%m/%Y x=date y=open"
    ))?;
    let points = state.series().map(|series| series.points().to_vec());
    state.execute("profile-save btc")?;
    assert!(state.execute("profile-list")?.message.contains("btc"));

    let mut reopened = CoreState::new();
    reopened.profile_store = Some(store.clone());
    reopened.execute(&format!("open {path} profile=btc"))?;
    assert_eq!(
        reopened.series().map(|series| series.points().to_vec()),
        points
    );
    assert_eq!(reopened.axis_kind(), Some(AxisKind::ContinuousDateTime));

    reopened.execute("profile-delete btc")?;
    assert_eq!(
        reopened.execute("profile-list")?.message,
        "no saved profiles"
    );

    let _ = std::fs::remove_file(&dataset);
    let _ = std::fs::remove_file(&store);
    Ok(())
}

#[test]
fn open_ohlc_builds_bars() -> TestResult {
    let path = quote(&fixture("ohlc.csv").to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {path} ohlc=open,high,low,close volume=volume"
    ))?;

    assert_eq!(state.point_count(), 6);
    assert_eq!(state.axis_kind(), Some(AxisKind::ContinuousDateTime));
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 1_704_153_600.0,
            x_max: 1_704_171_600.0,
            y_min: 95.0,
            y_max: 120.0,
        })
    );
    let series = state.series().ok_or("missing series")?;
    assert!(series.is_ohlc());
    let bars = series.bars().ok_or("missing bars")?;
    assert_eq!(bars.len(), 6);
    assert_eq!(bars.volume.as_ref().map(Vec::len), Some(6));

    let output = state.execute("status")?;
    assert!(output.message.contains("series: ohlc"));
    Ok(())
}

#[test]
fn profile_reopen_preserves_ohlc_bars() -> TestResult {
    let dataset = temp_file("ohlc-profile", "csv");
    std::fs::write(
        &dataset,
        "time,open,high,low,close\n2024-01-02T00:00:00Z,100,110,95,105\n2024-01-02T01:00:00Z,105,112,100,108\n",
    )?;
    let store = temp_file("ohlc-profiles", "json");
    let _ = std::fs::remove_file(&store);
    let path = quote(&dataset.to_string_lossy());

    let mut state = CoreState::new();
    state.profile_store = Some(store.clone());
    state.execute(&format!(
        "open {path} datetime-column=time ohlc=open,high,low,close"
    ))?;
    let bars = state.series().and_then(Series::bars).cloned();
    assert!(bars.is_some());
    state.execute("profile-save ohlc")?;

    let mut reopened = CoreState::new();
    reopened.profile_store = Some(store.clone());
    reopened.execute(&format!("open {path} profile=ohlc"))?;
    assert_eq!(reopened.series().and_then(Series::bars).cloned(), bars);
    assert_eq!(reopened.axis_kind(), Some(AxisKind::ContinuousDateTime));

    let _ = std::fs::remove_file(&dataset);
    let _ = std::fs::remove_file(&store);
    Ok(())
}

#[test]
fn open_profile_reports_skipped_rows() -> TestResult {
    let dataset = temp_file("skipped", "csv");
    std::fs::write(&dataset, "x,y\n1,2\n3,oops\n")?;
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {} on-error=ignore x=x y=y",
        quote(&dataset.to_string_lossy())
    ))?;
    assert_eq!(state.point_count(), 1);
    assert_eq!(state.series().map(|series| series.points()[0].y), Some(2.0));
    Ok(())
}

#[test]
fn profile_errors_are_reported() {
    let mut state = CoreState::new();
    state.profile_store = Some(temp_file("errors", "json"));
    assert!(matches!(
        state.execute("profile-save x"),
        Err(CommandError::Execution(message)) if message.contains("no active profile")
    ));

    let path = quote(&fixture("simple.csv").to_string_lossy());
    assert!(matches!(
        state.execute(&format!("open {path} profile=missing")),
        Err(CommandError::Execution(message)) if message.contains("unknown profile")
    ));
    assert!(matches!(
        state.execute(&format!("open {path} profile=x delimiter=,")),
        Err(CommandError::Execution(message)) if message.contains("cannot be combined")
    ));
    assert!(matches!(
        state.execute("profile-delete missing"),
        Err(CommandError::Execution(message)) if message.contains("unknown profile")
    ));
}

#[test]
fn open_rejects_bad_inline_option_values() {
    let path = quote(&fixture("simple.csv").to_string_lossy());
    let mut state = CoreState::new();
    for option in [
        "on-error=concat",
        "zone=Mars/Olympus",
        "epoch=nanos",
        "x-kind=logarithmic",
        "header=maybe",
    ] {
        assert!(
            matches!(
                state.execute(&format!("open {path} {option}")),
                Err(CommandError::Execution(_))
            ),
            "accepted {option}"
        );
    }
}

#[test]
fn open_parsing_only_options_keep_automatic_mapping() -> TestResult {
    let path = fixture("timestamp.csv");
    let mut state = CoreState::new();
    state.execute(&format!("{} trim=true", open_command(&path)))?;
    assert!(state.focus_path().view.is_some());
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["close"])
    );

    let store = temp_file("auto-profile", "json");
    let _ = std::fs::remove_file(&store);
    state.profile_store = Some(store.clone());
    state.execute("profile-save auto")?;
    let mut reopened = CoreState::new();
    reopened.profile_store = Some(store.clone());
    reopened.execute(&format!(
        "open {} profile=auto",
        quote(&path.to_string_lossy())
    ))?;
    assert_eq!(reopened.axis_kind(), Some(AxisKind::ContinuousDateTime));
    assert_eq!(
        reopened.series().map(|series| series.points().len()),
        Some(2)
    );
    let _ = std::fs::remove_file(&store);
    Ok(())
}

#[test]
fn open_rejects_mapping_conflicts_and_empty_lists() {
    let path = quote(&fixture("ohlc.csv").to_string_lossy());
    let mut state = CoreState::new();
    for (options, needle) in [
        ("ohlc=open,high,low", "needs exactly four columns"),
        ("volume=volume", "requires ohlc="),
        (
            "ohlc=open,high,low,close y=close",
            "cannot be combined with y=",
        ),
        ("y=open,", "empty list item"),
        ("ohlc=open,,low,close", "empty list item"),
        ("x=x y=", "needs at least one item"),
    ] {
        let error = state
            .execute(&format!("open {path} {options}"))
            .expect_err(options);
        assert!(error.to_string().contains(needle), "{options}: {error}");
    }
    assert!(state.datasets().is_empty());
}
