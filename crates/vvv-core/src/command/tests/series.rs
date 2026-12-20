// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! `series-add` tests: registered-table mapping, ids, duplicates and errors.

use super::support::*;
use crate::*;

#[test]
fn series_add_uses_registered_table_without_file_io() -> TestResult {
    let dataset = temp_file("series-add-table", "csv");
    std::fs::write(&dataset, "x,a,b\n1,10,100\n2,20,200\n")?;
    let path = quote(&dataset.to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!("open {path} x=x y=a"))?;
    let view = state.focus_path().view.ok_or("view")?;
    std::fs::remove_file(&dataset)?;

    let output = state.execute("series-add dataset=1 x=x y=b")?;
    assert!(output.message.contains("b"), "{}", output.message);
    assert_eq!(state.focus_path().view, Some(view));
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["a", "b"])
    );
    let series = state.view_series();
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].id.get(), 1);
    assert_eq!(series[1].id.get(), 2);
    assert_eq!(series[0].dataset_series, 0);
    assert_eq!(series[1].dataset_series, 1);
    assert_eq!(
        state
            .data()
            .and_then(Dataset::first_series)
            .map(Series::len),
        Some(2)
    );
    Ok(())
}

#[test]
fn series_add_assigns_smallest_free_ids_and_multiple_y() -> TestResult {
    let mut state = open_chart_dataset("series-add-ids", "x,a,b,c\n1,1,2,3\n2,4,5,6\n", "a")?;
    state.execute("series-add dataset=1 x=x y=b,c")?;
    assert_eq!(
        state
            .view_series()
            .iter()
            .map(|series| series.id.get())
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["a", "b", "c"])
    );
    Ok(())
}

#[test]
fn series_add_reuses_a_freed_series_id() -> TestResult {
    let mut state = open_chart_dataset("series-add-gap", "x,a,b,c\n1,1,2,3\n2,4,5,6\n", "a,b")?;
    let view = state.focus_path().view.ok_or("view")?;
    let content = state.content_mut(view).ok_or("content")?;
    content.series.remove(1);
    content.data.series.remove(1);

    state.execute("series-add dataset=1 x=x y=c")?;
    let series = state.view_series();
    assert_eq!(
        series
            .iter()
            .map(|series| (series.id.get(), series.dataset_series))
            .collect::<Vec<_>>(),
        [(1, 0), (2, 1)]
    );
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["a", "c"])
    );
    Ok(())
}

#[test]
fn series_add_rejects_duplicates_and_bad_columns_atomically() -> TestResult {
    let mut state = open_chart_dataset("series-add-dup", "x,a,b\n1,1,2\n2,4,5\n", "a")?;
    let names: Vec<String> = state
        .data()
        .map(|data| data.series_names().map(str::to_string).collect())
        .unwrap_or_default();
    let revision = state.presentation_revision();
    let data_generation = state.data_generation();

    for line in [
        "series-add dataset=1 x=x y=a",
        "series-add dataset=1 x=x y=b,missing",
        "series-add dataset=1 x=x y=7",
        "series-add dataset=1 x=x y=b y2=1",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(
            state
                .data()
                .map(|data| data.series_names().map(str::to_string).collect::<Vec<_>>()),
            Some(names.clone()),
            "changed after `{line}`"
        );
        assert_eq!(state.presentation_revision(), revision, "{line}");
        assert_eq!(state.data_generation(), data_generation, "{line}");
    }
    Ok(())
}

#[test]
fn series_add_validates_selectors_and_options() -> TestResult {
    let mut state = open_chart_dataset("series-add-options", "x,a,b\n1,1,2\n2,4,5\n", "a")?;
    for line in [
        "series-add x=x y=b",
        "series-add dataset=9 x=x y=b",
        "series-add dataset=1 pane=1 x=x y=b",
        "series-add dataset=1 axis=x x=x y=b",
        "series-add dataset=1 axes=x x=x y=b",
        "series-add dataset=1 series=1 x=x y=b",
        "series-add dataset=1 group=1 x=x y=b",
        "series-add dataset=1 panel=1 x=x y=b",
        "series-add dataset=1 delimiter=; x=x y=b",
        "series-add dataset=1 header=false x=x y=b",
        "series-add dataset=1 profile=x x=x y=b",
        "series-add dataset=1 x=x",
        "series-add dataset=1 extra x=x y=b",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    Ok(())
}

#[test]
fn series_add_rejects_ambiguous_dataset_name() -> TestResult {
    let root = std::env::temp_dir().join(format!("vvv-series-add-{}", std::process::id()));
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
    state.create_view();
    let error = state
        .execute("series-add dataset=same x=x y=y")
        .expect_err("ambiguous name");
    assert!(error.to_string().contains("ambiguous dataset"), "{error}");
    state.execute("series-add dataset=1 x=x y=y")?;
    assert_eq!(state.series_count(), 1);

    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn series_add_explicit_view_does_not_move_focus() -> TestResult {
    let mut state = open_chart_dataset("series-add-view", "x,a,b\n1,1,2\n2,4,5\n", "a")?;
    let one = state.focus_path().view.ok_or("view")?;
    let two = state.create_view();
    assert_eq!(state.focus_path().view, Some(two));

    state.execute(&format!("series-add view={} dataset=1 x=x y=b", one.get()))?;
    assert_eq!(state.view_series_for(one).len(), 2);
    assert!(state.view_series_for(two).is_empty());
    assert_eq!(state.focus_path().view, Some(two));

    let error = state
        .execute("series-add view=9 dataset=1 x=x y=b")
        .expect_err("unknown view");
    assert!(error.to_string().contains("unknown view `9`"), "{error}");
    Ok(())
}

#[test]
fn series_add_enforces_one_dataset_per_non_empty_view() -> TestResult {
    let first = temp_file("series-add-one", "csv");
    let second = temp_file("series-add-two", "csv");
    std::fs::write(&first, "x,a\n1,1\n2,2\n")?;
    std::fs::write(&second, "x,b\n1,3\n2,4\n")?;
    let mut state = CoreState::new();
    state.execute(&format!("open {} x=x y=a", quote(&first.to_string_lossy())))?;
    let one = state.focus_path().view.ok_or("view one")?;
    state.execute(&format!(
        "open {} x=x y=b",
        quote(&second.to_string_lossy())
    ))?;

    let error = state
        .execute(&format!("series-add view={} dataset=2 x=x y=b", one.get()))
        .expect_err("cross-dataset series");
    assert!(
        error.to_string().contains("already shows dataset"),
        "{error}"
    );
    assert_eq!(state.view_series_for(one).len(), 1);

    let empty = state.create_view();
    state.execute(&format!(
        "series-add view={} dataset=2 x=x y=b",
        empty.get()
    ))?;
    assert_eq!(state.view_series_for(empty).len(), 1);

    let _ = std::fs::remove_file(&first);
    let _ = std::fs::remove_file(&second);
    Ok(())
}

#[test]
fn series_add_rejects_mixing_ohlc_bars_and_plain_series() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("ohlc.csv")))?;
    let view = state.create_view();
    state.execute(&format!(
        "series-add view={} dataset=1 datetime-column=time y=close",
        view.get()
    ))?;
    assert!(!state.view_is_ohlc(view));
    let error = state
        .execute(&format!(
            "series-add view={} dataset=1 datetime-column=time ohlc=open,high,low,close",
            view.get()
        ))
        .expect_err("ohlc on non-OHLC view");
    assert!(error.to_string().contains("cannot mix"), "{error}");

    let mut bars = CoreState::new();
    bars.execute(&open_command(&fixture("ohlc.csv")))?;
    bars.execute("view-open")?;
    let view = bars.focus_path().view.ok_or("empty view")?;
    assert_eq!(bars.view_kind_for(view), Some(ViewKind::Empty));
    let output = bars.execute(&format!(
        "series-add view={} dataset=1 datetime-column=time ohlc=open,high,low,close volume=volume",
        view.get()
    ))?;
    assert!(output.message.contains("ohlc"), "{}", output.message);
    assert!(bars.view_is_ohlc(view));
    assert_eq!(series_presentation(&bars, 0).mark, MarkKind::Candles);
    assert_eq!(bars.view_panes(view), [PRIMARY_PANE]);

    let error = bars
        .execute(&format!(
            "series-add view={} dataset=1 datetime-column=time y=close",
            view.get()
        ))
        .expect_err("plain series on OHLC view");
    assert!(error.to_string().contains("cannot mix"), "{error}");
    Ok(())
}

#[test]
fn series_remove_handles_multi_target_dedup_ids_and_other_views() -> TestResult {
    let mut state = open_chart_dataset(
        "series-remove-multi",
        "x,a,b,c\n1,1,2,3\n2,4,5,6\n",
        "a,b,c",
    )?;
    let one = state.focus_path().view.ok_or("view one")?;
    let two = state.create_view();
    state.execute(&format!("series-add view={} dataset=1 x=x y=a", two.get()))?;
    let focus = state.focus_snapshot();
    let data_generation = state.data_generation();
    let presentation_revision = state.presentation_revision();

    let output = state.execute("series-remove view=1 series=2,a,b")?;
    assert!(output.message.contains("removed"), "{}", output.message);
    assert_eq!(state.focus_snapshot(), focus);
    assert_eq!(state.data_generation(), data_generation + 1);
    assert_eq!(state.presentation_revision(), presentation_revision + 1);
    assert_eq!(
        state
            .view_series_for(one)
            .iter()
            .map(|series| series.id.get())
            .collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(
        state
            .view_data_for(one)
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["c"])
    );
    assert_eq!(state.view_series_for(two).len(), 1);
    assert_eq!(state.datasets().len(), 1);

    state.execute(&format!(
        "series-add view={} dataset=1 x=x y=b,a",
        one.get()
    ))?;
    assert_eq!(
        state
            .view_series_for(one)
            .iter()
            .map(|series| series.id.get())
            .collect::<Vec<_>>(),
        [3, 1, 2]
    );
    assert_eq!(state.focus_snapshot(), focus);
    Ok(())
}

#[test]
fn series_remove_preserves_remaining_series_colors() -> TestResult {
    let mut state = open_chart_dataset(
        "series-remove-colors",
        "x,a,b,c\n1,1,2,3\n2,4,5,6\n",
        "a,b,c",
    )?;
    state.execute("series-style series=2 color=#112233")?;
    state.execute("series-remove series=1")?;
    let series = state.view_series();
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].id.get(), 2);
    assert_eq!(series[0].presentation.color, Some(Color::hex(0x112233)));
    assert_eq!(series[1].id.get(), 3);
    assert_eq!(
        series[1].presentation.color,
        Some(SERIES_PALETTE[2 % SERIES_PALETTE.len()])
    );
    let named = state.data().ok_or("data")?;
    assert_eq!(
        named.series[0].presentation.color,
        Some(Color::hex(0x112233))
    );
    assert_eq!(
        named.series[1].presentation.color,
        Some(SERIES_PALETTE[2 % SERIES_PALETTE.len()])
    );
    Ok(())
}

#[test]
fn series_remove_resets_empty_view_kind_and_clears_ohlc_panes() -> TestResult {
    let mut state = open_chart_dataset("series-remove-last", "x,a\n1,1\n2,2\n", "a")?;
    let view = state.focus_path().view.ok_or("view")?;
    let focus_path = state.focus_path().clone();
    state.execute("series-remove series=a dataset=1")?;
    assert!(state.view_ids().any(|id| id == view));
    assert!(state.view_series_for(view).is_empty());
    assert!(state.view_data_for(view).is_some_and(Dataset::is_empty));
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Empty));
    assert_eq!(state.datasets().len(), 1);
    assert_eq!(state.focus_path(), &focus_path);
    state.execute("series-add dataset=1 x=x y=a")?;
    assert_eq!(state.view_kind_for(view), Some(ViewKind::Plot));
    assert_eq!(state.view_series()[0].id.get(), 1);

    let mut bars = open_ohlc_fixture()?;
    let view = bars.focus_path().view.ok_or("ohlc view")?;
    assert!(!bars.view_panes(view).is_empty());
    bars.execute("series-remove series=ohlc")?;
    assert!(bars.view_data_for(view).is_some_and(Dataset::is_empty));
    assert!(bars.view_panes(view).is_empty());
    assert!(!bars.view_is_ohlc(view), "the empty view has no chart type");
    assert_eq!(bars.view_kind_for(view), Some(ViewKind::Empty));
    assert_eq!(bars.focus_state().active_pane_for(view), None);
    assert_eq!(bars.datasets().len(), 1);
    Ok(())
}

#[test]
fn series_remove_is_atomic_and_validates_all_targets() -> TestResult {
    let mut state = open_chart_dataset("series-remove-atomic", "x,a,b\n1,1,2\n2,4,5\n", "a,b")?;
    let focus = state.focus_snapshot();
    let data_generation = state.data_generation();
    let presentation_revision = state.presentation_revision();
    for line in [
        "series-remove",
        "series-remove series=",
        "series-remove series=1,",
        "series-remove series=1,missing",
        "series-remove series=1,9",
        "series-remove series=a dataset=9",
        "series-remove series=a dataset=2",
        "series-remove series=a view=9",
        "series-remove series=a pane=1",
        "series-remove series=a axis=x",
        "series-remove series=a delimiter=;",
        "series-remove series=a extra",
        "series-remove series=a series=b",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.focus_snapshot(), focus, "focus changed for `{line}`");
        assert_eq!(
            state.data_generation(),
            data_generation,
            "data changed for `{line}`"
        );
        assert_eq!(
            state.presentation_revision(),
            presentation_revision,
            "presentation changed for `{line}`"
        );
        assert_eq!(state.view_series().len(), 2, "series changed for `{line}`");
    }
    assert_eq!(
        state
            .data()
            .map(|data| data.series_names().collect::<Vec<_>>()),
        Some(vec!["a", "b"])
    );
    Ok(())
}

#[test]
fn series_remove_rejects_ambiguous_names_and_resolves_dataset() -> TestResult {
    let mut state =
        open_chart_dataset("series-remove-dup", "x,dup,dup\n1,10,20\n2,20,30\n", "2,3")?;
    let error = state
        .execute("series-remove series=dup")
        .expect_err("ambiguous name");
    assert!(error.to_string().contains("ambiguous series"), "{error}");
    assert_eq!(state.view_series().len(), 2);
    state.execute("series-remove series=1")?;
    assert_eq!(
        state
            .view_series()
            .iter()
            .map(|series| series.id.get())
            .collect::<Vec<_>>(),
        [2]
    );
    state.execute("series-remove dataset=1 series=dup")?;
    assert!(state.view_series().is_empty());
    Ok(())
}

#[test]
fn series_list_reports_hidden_series_and_is_read_only() -> TestResult {
    let mut state = open_chart_dataset("series-list", "x,a,b\n1,1,2\n2,4,5\n", "a,b")?;
    state.execute("series-style series=2 mark=bars visible=false")?;
    let one = state.focus_path().view.ok_or("view one")?;
    let two = state.create_view();
    let dataset_name = state
        .dataset(DatasetId(1))
        .ok_or("dataset")?
        .name()
        .to_string();
    let focus = state.focus_snapshot();
    let data_generation = state.data_generation();
    let presentation_revision = state.presentation_revision();

    let output = state.execute("series-list view=1")?;
    assert_eq!(state.focus_snapshot(), focus);
    assert_eq!(state.data_generation(), data_generation);
    assert_eq!(state.presentation_revision(), presentation_revision);
    let Some(Payload::SeriesList(report)) = output.payload else {
        return Err("missing series-list payload".into());
    };
    assert_eq!(report.view, one);
    assert_eq!(report.series.len(), 2);
    assert_eq!(report.series[0].id.get(), 1);
    assert_eq!(report.series[0].name, "a");
    assert_eq!(report.series[0].dataset.get(), 1);
    assert_eq!(report.series[0].dataset_name, dataset_name);
    assert_eq!(report.series[0].dataset_series, 0);
    assert_eq!(report.series[0].presentation.mark, MarkKind::Line);
    assert!(report.series[0].presentation.visible);
    assert_eq!(report.series[1].id.get(), 2);
    assert_eq!(report.series[1].name, "b");
    assert_eq!(report.series[1].presentation.mark, MarkKind::Bars);
    assert!(!report.series[1].presentation.visible);
    assert!(
        output
            .message
            .contains(&format!("id=1 name=a dataset=1:{dataset_name}"))
    );
    assert!(output.message.contains("mark=line visible=true"));
    assert!(output.message.contains("id=2 name=b"));
    assert!(output.message.contains("mark=bars visible=false"));

    let empty = state.execute(&format!("series-list view={}", two.get()))?;
    assert_eq!(empty.message, format!("no series on view {}", two.get()));
    let Some(Payload::SeriesList(report)) = empty.payload else {
        return Err("missing empty series-list payload".into());
    };
    assert_eq!(report.view, two);
    assert!(report.series.is_empty());
    assert_eq!(state.focus_path().view, Some(two));

    for line in [
        "series-list view=9",
        "series-list series=1",
        "series-list dataset=1",
        "series-list extra",
        "series-list confirm=true",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    Ok(())
}

#[test]
fn series_remove_requires_existing_view_and_respects_focus() -> TestResult {
    let mut state = open_chart_dataset("series-remove-focus", "x,a\n1,1\n2,2\n", "a")?;
    let one = state.focus_path().view.ok_or("view one")?;
    let two = state.create_view();
    let focus_path = state.focus_path().clone();
    let error = state
        .execute("series-remove view=9 series=a")
        .expect_err("unknown view");
    assert!(error.to_string().contains("unknown view `9`"), "{error}");
    state.execute(&format!("series-remove view={} series=a", one.get()))?;
    assert!(state.view_series_for(one).is_empty());
    assert!(state.view_ids().any(|id| id == one));
    assert_eq!(state.view_kind_for(one), Some(ViewKind::Empty));
    assert_eq!(state.focus_path().view, Some(two));
    assert_eq!(state.focus_path(), &focus_path);
    Ok(())
}
