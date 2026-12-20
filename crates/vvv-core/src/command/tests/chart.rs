// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View chrome (`view-style`) and series presentation (`series-style`) tests.

use super::support::*;
use crate::*;

#[test]
fn view_style_sets_tristate_chrome_keys() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    let output = state.execute("view-style axis=false axis-line=auto grid=1")?;
    assert!(output.message.contains("axis off"));
    assert!(output.message.contains("grid on"));
    assert_eq!(state.chart_style(), all_axes(Some(false), None, Some(true)));
    assert_eq!(state.presentation_revision(), 1);

    state.execute("view-style axis=yes axis-line=0 grid=auto")?;
    assert_eq!(state.chart_style(), all_axes(Some(true), Some(false), None));
    assert_eq!(state.presentation_revision(), 2);
    Ok(())
}

#[test]
fn chart_command_is_gone_without_alias() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    assert!(find("chart").is_none());
    for line in ["chart grid=false", "c grid=false"] {
        let error = state.execute(line).expect_err(line);
        assert!(
            error.to_string().contains("unknown command"),
            "{line}: {error}"
        );
    }
    let error = state.execute("help chart").expect_err("help chart");
    assert!(error.to_string().contains("unknown command"), "{error}");
    Ok(())
}

#[test]
fn view_style_rejects_series_keys_and_selectors() -> TestResult {
    let mut state = open_chart_dataset("view-style-reject", "x,a\n1,10\n2,20\n", "a")?;
    let style = state.chart_style();
    let revision = state.presentation_revision();
    for line in [
        "view-style series=a mark=bars",
        "view-style dataset=1 grid=false",
        "view-style mark=bars",
        "view-style color=#112233",
        "view-style visible=false",
        "view-style volume=off",
        "view-style volume-size=0.3",
        "view-style view=1",
        "view-style pane=1",
        "view-style ratio=0.3",
        "view-style height=0.3",
        "view-style overlay-height=0.3",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.chart_style(), style, "style changed after `{line}`");
        assert_eq!(
            state.presentation_revision(),
            revision,
            "rev after `{line}`"
        );
    }
    Ok(())
}

#[test]
fn series_style_rejects_chrome_keys_and_dataset() -> TestResult {
    let mut state = open_chart_dataset("series-style-reject", "x,a\n1,10\n2,20\n", "a")?;
    let style = state.chart_style();
    let revision = state.presentation_revision();
    let before = series_presentation(&state, 0).clone();
    for line in [
        "series-style grid=false",
        "series-style axes=x grid=false",
        "series-style axis=false",
        "series-style axis-line=true",
        "series-style overlay-ratio=0.3",
        "series-style dataset=1 mark=bars",
        "series-style series=a",
        "series-style pane=1",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.chart_style(), style, "style changed after `{line}`");
        assert_eq!(
            state.presentation_revision(),
            revision,
            "rev after `{line}`"
        );
        assert_eq!(
            series_presentation(&state, 0),
            &before,
            "series changed after `{line}`"
        );
    }
    Ok(())
}

#[test]
fn series_style_addresses_series_by_name_and_index() -> TestResult {
    let mut state = open_chart_dataset("chart-address", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    state.execute("series-style series=a mark=bars")?;
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Bars);
    assert_eq!(series_presentation(&state, 1).mark, MarkKind::Line);

    state.execute("series-style series=2 line-style=dashed")?;
    assert_eq!(series_presentation(&state, 1).line_style, LineStyle::Dashed);
    Ok(())
}

#[test]
fn series_style_selects_area_mark() -> TestResult {
    let mut state = open_chart_dataset("chart-area", "x,a\n1,10\n2,20\n", "a")?;
    state.execute("series-style mark=area")?;
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Area);
    Ok(())
}

#[test]
fn series_style_marker_size_applies_to_scatter_only() -> TestResult {
    let mut state = open_chart_dataset("chart-marker-size", "x,a\n1,10\n2,20\n", "a")?;
    let output = state.execute("series-style mark=scatter marker-size=7")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Scatter);
    assert_eq!(presentation.marker_size, Some(7.0));
    assert!(
        output.message.contains("marker-size 7"),
        "{}",
        output.message
    );

    state.execute("series-style mark=line")?;
    let before = series_presentation(&state, 0).clone();
    let error = state.execute("series-style marker-size=5").unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: marker-size is only applicable to scatter marks"
    );
    assert_eq!(series_presentation(&state, 0), &before);
    Ok(())
}

#[test]
fn series_style_line_width_is_rejected_on_scatter() -> TestResult {
    let mut state = open_chart_dataset("chart-line-width-scatter", "x,a\n1,10\n2,20\n", "a")?;
    state.execute("series-style mark=scatter")?;
    let before = series_presentation(&state, 0).clone();
    let error = state.execute("series-style line-width=3").unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: line-width is not applicable to scatter marks; use marker-size"
    );
    assert_eq!(series_presentation(&state, 0), &before);

    let error = state
        .execute("series-style mark=scatter line-width=3")
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: line-width is not applicable to scatter marks; use marker-size"
    );
    Ok(())
}

#[test]
fn series_style_marker_size_validates_every_target_before_mutating() -> TestResult {
    let mut state = open_chart_dataset(
        "chart-marker-size-atomic",
        "x,a,b\n1,10,100\n2,20,200\n",
        "a,b",
    )?;
    state.execute("series-style series=a mark=scatter")?;
    let before = series_presentation(&state, 0).clone();
    let error = state
        .execute("series-style series=a,b marker-size=7")
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: marker-size is only applicable to scatter marks"
    );
    assert_eq!(series_presentation(&state, 0), &before);
    assert_eq!(series_presentation(&state, 1).marker_size, None);
    Ok(())
}

#[test]
fn series_style_reports_inactive_stack_for_line_and_scatter() -> TestResult {
    let mut state = open_chart_dataset("chart-stack-note", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;

    let output = state.execute("series-style series=a stack=total")?;
    assert!(
        output
            .message
            .contains("stack total (inactive until mark=bars|area)"),
        "{}",
        output.message
    );
    assert_eq!(
        series_presentation(&state, 0).stack.as_deref(),
        Some("total")
    );

    state.execute("series-style series=a mark=bars")?;
    let output = state.execute("series-style series=a stack=total")?;
    assert!(!output.message.contains("inactive"), "{}", output.message);

    let output = state.execute("series-style series=b stack=total")?;
    assert!(output.message.contains("inactive"));
    let output = state.execute("series-style series=b stack=")?;
    assert!(output.message.contains("stack cleared"));
    assert_eq!(series_presentation(&state, 1).stack, None);
    Ok(())
}

#[test]
fn series_style_warns_when_base_is_ignored_while_stacked() -> TestResult {
    let mut state = open_chart_dataset("chart-stack-base", "x,a\n1,10\n2,20\n", "a")?;

    let output = state.execute("series-style mark=bars stack=total base=100")?;
    assert!(
        output.message.contains("base 100 ignored while stacked"),
        "{}",
        output.message
    );
    assert_eq!(
        series_presentation(&state, 0).stack.as_deref(),
        Some("total")
    );
    assert_eq!(series_presentation(&state, 0).base, 100.0);

    let output = state.execute("series-style base=50")?;
    assert!(
        output.message.contains("base 50 ignored while stacked"),
        "{}",
        output.message
    );

    let mut plain = open_chart_dataset("chart-base-plain", "x,a\n1,10\n2,20\n", "a")?;
    let output = plain.execute("series-style mark=bars base=100")?;
    assert!(!output.message.contains("ignored"), "{}", output.message);
    Ok(())
}

#[test]
fn series_style_rejects_bad_series_references() -> TestResult {
    let mut state = open_chart_dataset("chart-bad-ref", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    for (line, expected) in [
        ("series-style series=nope mark=bars", "unknown series"),
        ("series-style series=9 mark=bars", "out of range"),
        ("series-style series= mark=bars", "needs a name"),
    ] {
        let error = state.execute(line).unwrap_err();
        assert!(error.to_string().contains(expected), "`{line}`: {error}");
    }

    let duplicate = temp_file("chart-dup-names", "csv");
    std::fs::write(&duplicate, "x,dup,dup\n1,10,20\n2,20,30\n")?;
    let mut ambiguous = CoreState::new();
    ambiguous.execute(&format!(
        "open {} x=1 y=2,3",
        quote(&duplicate.to_string_lossy())
    ))?;
    let error = ambiguous
        .execute("series-style series=dup mark=bars")
        .unwrap_err();
    assert!(error.to_string().contains("ambiguous series"));
    let _ = std::fs::remove_file(&duplicate);
    Ok(())
}

#[test]
fn series_style_resolves_omitted_series() -> TestResult {
    let mut single = open_chart_dataset("chart-single", "x,close\n1,10\n2,20\n", "close")?;
    single.execute("series-style mark=scatter")?;
    assert_eq!(series_presentation(&single, 0).mark, MarkKind::Scatter);

    let mut many = open_chart_dataset("chart-many", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let error = many.execute("series-style mark=scatter").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("dataset has 2 series"), "{message}");
    assert!(message.contains("a, b"), "{message}");

    let mut empty = CoreState::new();
    let error = empty.execute("series-style mark=scatter").unwrap_err();
    assert!(error.to_string().contains("no focused view"));
    empty.create_view();
    let error = empty.execute("series-style mark=scatter").unwrap_err();
    assert!(error.to_string().contains("no dataset"));

    let error = many.execute("series-style series=a").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("needs at least one series option")
    );
    assert_eq!(many.chart_style(), ChartStyle::default());
    Ok(())
}

#[test]
fn series_style_applies_every_series_key_and_clears_color_and_stack() -> TestResult {
    let mut state = open_chart_dataset("chart-all-keys", "x,close\n1,10\n2,20\n", "close")?;
    state.execute(
        "series-style mark=bars color=#112233 line-width=1.5 line-style=dotted fill-alpha=0.4 base=100 step=true y-axis=left log=true stack=vol visible=false",
    )?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Bars);
    assert_eq!(presentation.color, Some(Color::hex(0x112233)));
    assert_eq!(presentation.line_width, 1.5);
    assert_eq!(presentation.line_style, LineStyle::Dotted);
    assert_eq!(presentation.fill_alpha, Some(0.4));
    assert_eq!(presentation.base, 100.0);
    assert!(presentation.step);
    assert_eq!(presentation.y_axis, YAxis::Left);
    assert!(presentation.log);
    assert_eq!(presentation.stack.as_deref(), Some("vol"));
    assert!(!presentation.visible);

    state.execute("series-style color= stack=")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, None);
    assert_eq!(presentation.stack, None);
    Ok(())
}

#[test]
fn series_style_color_sets_up_and_down_colors() -> TestResult {
    let mut state = open_chart_dataset("chart-color-pair", "x,a\n1,10\n2,20\n", "a")?;

    state.execute("series-style color=#112233")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0x112233)));
    assert_eq!(presentation.down_color, None);

    state.execute("series-style color=\"#112233, #445566\"")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0x112233)));
    assert_eq!(presentation.down_color, Some(Color::hex(0x445566)));

    state.execute("series-style color=#aabbcc")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0xaabbcc)));
    assert_eq!(presentation.down_color, Some(Color::hex(0x445566)));

    state.execute("series-style color=,#ddeeff")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0xaabbcc)));
    assert_eq!(presentation.down_color, Some(Color::hex(0xddeeff)));

    state.execute("series-style color=#010203,")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0x010203)));
    assert_eq!(presentation.down_color, Some(Color::hex(0xddeeff)));

    let output = state.execute("series-style color=")?;
    assert!(output.message.contains("color palette"));
    assert!(output.message.contains("down palette"));
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, None);
    assert_eq!(presentation.down_color, None);
    Ok(())
}

#[test]
fn series_style_color_rejects_more_than_two_colors_atomically() -> TestResult {
    let mut state = open_chart_dataset("chart-color-atomic", "x,a\n1,10\n2,20\n", "a")?;
    let revision = state.presentation_revision();
    let before = series_presentation(&state, 0).clone();

    let error = state
        .execute("series-style color=#112233,#445566,#778899")
        .unwrap_err();
    assert!(error.to_string().contains("at most two colors"), "{error}");
    assert_eq!(state.presentation_revision(), revision);
    assert_eq!(series_presentation(&state, 0), &before);
    Ok(())
}

#[test]
fn series_style_sets_band() -> TestResult {
    let mut state = open_chart_dataset("chart-band", "x,a\n1,10\n2,20\n", "a")?;
    let output = state.execute("series-style mark=bars band=0.5")?;
    assert!(output.message.contains("mark bars"), "{}", output.message);
    assert!(output.message.contains("band 0.5"), "{}", output.message);
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Bars);
    assert_eq!(presentation.band, Some(0.5));
    Ok(())
}

#[test]
fn series_style_rejects_removed_histogram_and_bins() -> TestResult {
    let mut state = open_chart_dataset("chart-removed-histogram", "x,a\n1,10\n2,20\n", "a")?;
    let revision = state.presentation_revision();
    let before = series_presentation(&state, 0).clone();

    for line in ["series-style mark=histogram", "series-style bins=20"] {
        assert!(
            state.execute(line).is_err(),
            "expected an error for `{line}`"
        );
        assert_eq!(state.presentation_revision(), revision);
        assert_eq!(series_presentation(&state, 0), &before);
    }
    Ok(())
}

#[test]
fn series_style_rejects_bad_band_atomically() -> TestResult {
    let mut state = open_chart_dataset("chart-band-atomic", "x,a\n1,10\n2,20\n", "a")?;
    let revision = state.presentation_revision();
    let before = series_presentation(&state, 0).clone();

    for line in [
        "series-style band=0",
        "series-style band=1.5",
        "series-style band=nan",
    ] {
        assert!(
            state.execute(line).is_err(),
            "expected an error for `{line}`"
        );
        assert_eq!(state.presentation_revision(), revision);
        assert_eq!(series_presentation(&state, 0), &before);
    }
    Ok(())
}

#[test]
fn series_style_is_atomic_on_invalid_values() -> TestResult {
    let mut state = open_chart_dataset("chart-atomic", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let style = state.chart_style();
    let revision = state.presentation_revision();
    let first = series_presentation(&state, 0).clone();
    let second = series_presentation(&state, 1).clone();

    for line in [
        "series-style",
        "series-style grid=false extra",
        "series-style mark=stars",
        "series-style color=red",
        "series-style line-width=0",
        "series-style line-width=nan",
        "series-style line-style=wavy",
        "series-style fill-alpha=1.5",
        "series-style fill-alpha=-0.1",
        "series-style fill-alpha=nan",
        "series-style base=nan",
        "series-style base=inf",
        "series-style step=maybe",
        "series-style y-axis=top",
        "series-style grid=maybe",
        "series-style axis=false mark=stars",
        "series-style series=nope mark=bars",
        "series-style series=9 mark=bars",
        "series-style series=a",
        "series-style series=a grid=false",
    ] {
        assert!(
            state.execute(line).is_err(),
            "expected an error for `{line}`"
        );
        assert_eq!(state.chart_style(), style, "style changed after `{line}`");
        assert_eq!(
            state.presentation_revision(),
            revision,
            "revision changed after `{line}`"
        );
        assert_eq!(
            series_presentation(&state, 0),
            &first,
            "series a changed after `{line}`"
        );
        assert_eq!(
            series_presentation(&state, 1),
            &second,
            "series b changed after `{line}`"
        );
    }
    Ok(())
}

#[test]
fn series_style_log_conflict_names_the_series() -> TestResult {
    let mut state = open_chart_dataset("chart-log", "x,a,b\n1,10,0\n2,20,5\n", "a,b")?;
    let error = state.execute("series-style series=a log=true").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("log axis"), "{message}");
    assert!(message.contains("`b`"), "{message}");
    assert!(!series_presentation(&state, 0).log);

    let mut single = open_chart_dataset("chart-log-self", "x,a\n1,0\n2,5\n", "a")?;
    let error = single.execute("series-style log=true").unwrap_err();
    assert!(error.to_string().contains("`a`"), "{error}");

    let mut hidden = open_chart_dataset("chart-log-hidden", "x,a,b\n1,10,0\n2,20,5\n", "a,b")?;
    hidden.execute("series-style series=b visible=false")?;
    hidden.execute("series-style series=a log=true")?;
    assert!(series_presentation(&hidden, 0).log);
    Ok(())
}

#[test]
fn view_style_is_case_insensitive() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("VIEW-STYLE GRID=FALSE AXIS-LINE=YES")?;
    assert_eq!(state.chart_style().x.grid, Some(false));
    assert_eq!(state.chart_style().left.grid, Some(false));
    assert_eq!(state.chart_style().right.grid, Some(false));
    assert_eq!(state.chart_style().x.line_visible, Some(true));

    state.execute("view-style AXIS=AUTO")?;
    assert_eq!(state.chart_style().x.visible, None);
    assert_eq!(state.chart_style().left.visible, None);
    assert_eq!(state.chart_style().right.visible, None);
    Ok(())
}

#[test]
fn view_style_axes_selector_targets_axis_keys() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();

    state.execute("view-style axes=x axis=false axis-line=true")?;
    let style = state.chart_style();
    assert_eq!(style.x.visible, Some(false));
    assert_eq!(style.x.line_visible, Some(true));
    assert_eq!(style.left, AxisStyle::default());
    assert_eq!(style.right, AxisStyle::default());

    state.execute("view-style axes=left axis=false")?;
    assert_eq!(state.chart_style().left.visible, Some(false));
    assert_eq!(
        state.chart_style().x,
        AxisStyle {
            visible: Some(false),
            line_visible: Some(true),
            grid: None,
        }
    );
    assert_eq!(state.chart_style().right, AxisStyle::default());
    state.execute("view-style axes=right axis=false")?;
    assert_eq!(state.chart_style().right.visible, Some(false));
    assert_eq!(state.chart_style().left.visible, Some(false));

    let mut both = CoreState::new();
    both.create_view();
    both.execute("view-style axes=y axis-line=true")?;
    assert_eq!(both.chart_style().x, AxisStyle::default());
    assert_eq!(both.chart_style().left.line_visible, Some(true));
    assert_eq!(both.chart_style().right.line_visible, Some(true));

    let mut all = CoreState::new();
    all.create_view();
    all.execute("view-style axes=all axis=false")?;
    assert_eq!(all.chart_style(), all_axes(Some(false), None, None));
    Ok(())
}

#[test]
fn view_style_default_axes_selector_is_all() -> TestResult {
    let mut explicit = CoreState::new();
    explicit.create_view();
    explicit.execute("view-style axes=all grid=false")?;
    let mut omitted = CoreState::new();
    omitted.create_view();
    omitted.execute("view-style grid=false")?;
    assert_eq!(omitted.chart_style(), explicit.chart_style());
    assert_eq!(omitted.chart_style(), all_axes(None, None, Some(false)));
    Ok(())
}

#[test]
fn view_style_grid_y_selector_drives_both_y_axes() -> TestResult {
    let mut x_only = CoreState::new();
    x_only.create_view();
    x_only.execute("view-style axes=x grid=false")?;
    assert_eq!(x_only.chart_style().x.grid, Some(false));
    assert_eq!(x_only.chart_style().left.grid, None);
    assert_eq!(x_only.chart_style().right.grid, None);

    for selector in ["y", "left", "right", "bottom"] {
        let mut state = CoreState::new();
        state.create_view();
        if selector == "bottom" {
            state.execute("view-style axes=bottom grid=false")?;
            assert_eq!(state.chart_style().x.grid, Some(false));
            assert_eq!(state.chart_style().left.grid, None);
            assert_eq!(state.chart_style().right.grid, None);
            continue;
        }
        state.execute(&format!("view-style axes={selector} grid=false"))?;
        let style = state.chart_style();
        assert_eq!(style.x.grid, None, "axes={selector} touched X");
        assert_eq!(style.left.grid, Some(false), "axes={selector} left");
        assert_eq!(style.right.grid, Some(false), "axes={selector} right");
    }
    Ok(())
}

#[test]
fn view_style_rejects_bad_axes_usage() -> TestResult {
    let mut state = open_chart_dataset("chart-axes-bad", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let style = state.chart_style();
    let revision = state.presentation_revision();

    let error = state.execute("view-style axes=top grid=false").unwrap_err();
    assert!(
        error.to_string().contains("no axis on the top side"),
        "{error}"
    );
    let error = state
        .execute("view-style axes=left2 grid=false")
        .unwrap_err();
    assert!(error.to_string().contains("unknown axis"), "{error}");

    let error = state.execute("view-style axes=x").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("axes= needs at least one option"),
        "{error}"
    );
    assert!(state.execute("view-style series=a mark=bars").is_err());

    assert_eq!(state.chart_style(), style);
    assert_eq!(state.presentation_revision(), revision);
    Ok(())
}

#[test]
fn view_style_axes_list_targets_each_listed_axis() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("view-style axes=x,right grid=false axis-line=true")?;
    let style = state.chart_style();
    assert_eq!(style.x.grid, Some(false));
    assert_eq!(style.right.grid, Some(false));
    assert_eq!(style.left.grid, Some(false));
    assert_eq!(style.x.line_visible, Some(true));
    assert_eq!(style.right.line_visible, Some(true));
    assert_eq!(style.left.line_visible, None);
    Ok(())
}

#[test]
fn series_style_series_list_applies_the_same_keys() -> TestResult {
    let mut state = open_chart_dataset(
        "chart-series-list",
        "x,a,b,c\n1,10,100,1000\n2,20,200,2000\n",
        "a,b,c",
    )?;
    let output = state.execute("series-style series=1,3 mark=bars visible=false")?;
    assert!(
        output
            .message
            .contains("series a: mark bars, visible false")
    );
    assert!(
        output
            .message
            .contains("series c: mark bars, visible false")
    );
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Bars);
    assert_eq!(series_presentation(&state, 1).mark, MarkKind::Line);
    assert_eq!(series_presentation(&state, 2).mark, MarkKind::Bars);
    assert!(!series_presentation(&state, 0).visible);
    assert!(series_presentation(&state, 1).visible);
    assert!(!series_presentation(&state, 2).visible);

    state.execute("series-style series=c,a line-style=dashed")?;
    assert_eq!(series_presentation(&state, 0).line_style, LineStyle::Dashed);
    assert_eq!(series_presentation(&state, 1).line_style, LineStyle::Solid);
    assert_eq!(series_presentation(&state, 2).line_style, LineStyle::Dashed);
    Ok(())
}

#[test]
fn series_style_rejects_bad_series_lists_atomically() -> TestResult {
    let mut state = open_chart_dataset(
        "chart-series-list-bad",
        "x,a,b\n1,10,100\n2,20,200\n",
        "a,b",
    )?;
    let style = state.chart_style();
    let revision = state.presentation_revision();
    let first = series_presentation(&state, 0).clone();
    let second = series_presentation(&state, 1).clone();

    for line in [
        "series-style series=, mark=bars",
        "series-style series=1,nope mark=bars",
        "series-style series=0 mark=bars",
        "series-style series=all mark=bars",
    ] {
        assert!(
            state.execute(line).is_err(),
            "expected an error for `{line}`"
        );
        assert_eq!(state.chart_style(), style, "style changed after `{line}`");
        assert_eq!(state.presentation_revision(), revision);
        assert_eq!(
            series_presentation(&state, 0),
            &first,
            "a changed after `{line}`"
        );
        assert_eq!(
            series_presentation(&state, 1),
            &second,
            "b changed after `{line}`"
        );
    }
    Ok(())
}
