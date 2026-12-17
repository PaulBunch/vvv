// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart and per-series presentation tests.

use super::support::*;
use crate::*;

#[test]
fn chart_command_sets_tristate_chart_keys() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    let output = state.execute("chart axis=false axis-line=auto grid=1")?;
    assert!(output.message.contains("axis off"));
    assert!(output.message.contains("grid on"));
    assert_eq!(state.chart_style(), all_axes(Some(false), None, Some(true)));
    assert_eq!(state.presentation_revision(), 1);

    state.execute("chart axis=yes axis-line=0 grid=auto")?;
    assert_eq!(state.chart_style(), all_axes(Some(true), Some(false), None));
    assert_eq!(state.presentation_revision(), 2);
    Ok(())
}

#[test]
fn chart_command_addresses_series_by_name_and_index() -> TestResult {
    let mut state = open_chart_dataset("chart-address", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    state.execute("chart series=a mark=bars")?;
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Bars);
    assert_eq!(series_presentation(&state, 1).mark, MarkKind::Line);

    state.execute("chart series=2 line-style=dashed")?;
    assert_eq!(series_presentation(&state, 1).line_style, LineStyle::Dashed);
    Ok(())
}

#[test]
fn chart_command_selects_area_mark() -> TestResult {
    let mut state = open_chart_dataset("chart-area", "x,a\n1,10\n2,20\n", "a")?;
    state.execute("chart mark=area")?;
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Area);
    Ok(())
}

#[test]
fn chart_marker_size_applies_to_scatter_only() -> TestResult {
    let mut state = open_chart_dataset("chart-marker-size", "x,a\n1,10\n2,20\n", "a")?;
    let output = state.execute("chart mark=scatter marker-size=7")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Scatter);
    assert_eq!(presentation.marker_size, Some(7.0));
    assert!(
        output.message.contains("marker-size 7"),
        "{}",
        output.message
    );

    state.execute("chart mark=line")?;
    let before = series_presentation(&state, 0).clone();
    let error = state.execute("chart marker-size=5").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: marker-size is only applicable to scatter marks"
    );
    assert_eq!(series_presentation(&state, 0), &before);
    Ok(())
}

#[test]
fn chart_line_width_is_rejected_on_scatter() -> TestResult {
    let mut state = open_chart_dataset("chart-line-width-scatter", "x,a\n1,10\n2,20\n", "a")?;
    state.execute("chart mark=scatter")?;
    let before = series_presentation(&state, 0).clone();
    let error = state.execute("chart line-width=3").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: line-width is not applicable to scatter marks; use marker-size"
    );
    assert_eq!(series_presentation(&state, 0), &before);

    // Switching to scatter and setting line-width in one command also fails.
    let error = state
        .execute("chart mark=scatter line-width=3")
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: line-width is not applicable to scatter marks; use marker-size"
    );
    Ok(())
}

#[test]
fn chart_marker_size_validates_every_target_before_mutating() -> TestResult {
    let mut state = open_chart_dataset(
        "chart-marker-size-atomic",
        "x,a,b\n1,10,100\n2,20,200\n",
        "a,b",
    )?;
    state.execute("chart series=a mark=scatter")?;
    let before = series_presentation(&state, 0).clone();
    // `a` is scatter but `b` is still a line, so the whole command fails.
    let error = state.execute("chart series=a,b marker-size=7").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: marker-size is only applicable to scatter marks"
    );
    assert_eq!(series_presentation(&state, 0), &before);
    assert_eq!(series_presentation(&state, 1).marker_size, None);
    Ok(())
}

#[test]
fn chart_command_reports_inactive_stack_for_line_and_scatter() -> TestResult {
    let mut state = open_chart_dataset("chart-stack-note", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;

    let output = state.execute("chart series=a stack=total")?;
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

    // The same key on a stacking mark has no warning.
    state.execute("chart series=a mark=bars")?;
    let output = state.execute("chart series=a stack=total")?;
    assert!(!output.message.contains("inactive"), "{}", output.message);

    // Clearing the stack never warns.
    let output = state.execute("chart series=b stack=total")?;
    assert!(output.message.contains("inactive"));
    let output = state.execute("chart series=b stack=")?;
    assert!(output.message.contains("stack cleared"));
    assert_eq!(series_presentation(&state, 1).stack, None);
    Ok(())
}

#[test]
fn chart_command_warns_when_base_is_ignored_while_stacked() -> TestResult {
    let mut state = open_chart_dataset("chart-stack-base", "x,a\n1,10\n2,20\n", "a")?;

    let output = state.execute("chart mark=bars stack=total base=100")?;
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

    // Setting base on an already-stacked series warns too.
    let output = state.execute("chart base=50")?;
    assert!(
        output.message.contains("base 50 ignored while stacked"),
        "{}",
        output.message
    );

    // A zero base or an unstacked series does not warn.
    let mut plain = open_chart_dataset("chart-base-plain", "x,a\n1,10\n2,20\n", "a")?;
    let output = plain.execute("chart mark=bars base=100")?;
    assert!(!output.message.contains("ignored"), "{}", output.message);
    Ok(())
}

#[test]
fn chart_command_rejects_bad_series_references() -> TestResult {
    let mut state = open_chart_dataset("chart-bad-ref", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    for (line, expected) in [
        ("chart series=nope mark=bars", "unknown series"),
        ("chart series=9 mark=bars", "out of range"),
        ("chart series= mark=bars", "needs a name"),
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
    let error = ambiguous.execute("chart series=dup mark=bars").unwrap_err();
    assert!(error.to_string().contains("ambiguous series"));
    let _ = std::fs::remove_file(&duplicate);
    Ok(())
}

#[test]
fn chart_command_resolves_omitted_series() -> TestResult {
    let mut single = open_chart_dataset("chart-single", "x,close\n1,10\n2,20\n", "close")?;
    single.execute("chart mark=scatter")?;
    assert_eq!(series_presentation(&single, 0).mark, MarkKind::Scatter);

    let mut many = open_chart_dataset("chart-many", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let error = many.execute("chart mark=scatter").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("dataset has 2 series"), "{message}");
    assert!(message.contains("a, b"), "{message}");

    let mut empty = CoreState::new();
    let error = empty.execute("chart mark=scatter").unwrap_err();
    assert!(error.to_string().contains("no focused view"));
    empty.create_view();
    let error = empty.execute("chart mark=scatter").unwrap_err();
    assert!(error.to_string().contains("no dataset"));

    let error = many.execute("chart series=a").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("needs at least one series option")
    );
    let error = many.execute("chart axis=false series=a").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("needs at least one series option")
    );
    assert_eq!(many.chart_style(), ChartStyle::default());
    Ok(())
}

#[test]
fn chart_command_applies_every_series_key_and_clears_color_and_stack() -> TestResult {
    let mut state = open_chart_dataset("chart-all-keys", "x,close\n1,10\n2,20\n", "close")?;
    state.execute(
        "chart mark=bars color=#112233 line-width=1.5 line-style=dotted fill-alpha=0.4 base=100 step=true y-axis=left log=true stack=vol visible=false",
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

    state.execute("chart color= stack=")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, None);
    assert_eq!(presentation.stack, None);
    Ok(())
}

#[test]
fn chart_color_sets_up_and_down_colors() -> TestResult {
    let mut state = open_chart_dataset("chart-color-pair", "x,a\n1,10\n2,20\n", "a")?;

    state.execute("chart color=#112233")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0x112233)));
    assert_eq!(presentation.down_color, None);

    // Whitespace around the two elements is trimmed.
    state.execute("chart color=\"#112233, #445566\"")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0x112233)));
    assert_eq!(presentation.down_color, Some(Color::hex(0x445566)));

    // A single color leaves the down color untouched.
    state.execute("chart color=#aabbcc")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0xaabbcc)));
    assert_eq!(presentation.down_color, Some(Color::hex(0x445566)));

    // Only the down side is set; up stays untouched.
    state.execute("chart color=,#ddeeff")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0xaabbcc)));
    assert_eq!(presentation.down_color, Some(Color::hex(0xddeeff)));

    // Only the up side is set; down stays untouched.
    state.execute("chart color=#010203,")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, Some(Color::hex(0x010203)));
    assert_eq!(presentation.down_color, Some(Color::hex(0xddeeff)));

    // A fully empty value clears both sides.
    let output = state.execute("chart color=")?;
    assert!(
        output.message.contains("color palette"),
        "{}",
        output.message
    );
    assert!(
        output.message.contains("down palette"),
        "{}",
        output.message
    );
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.color, None);
    assert_eq!(presentation.down_color, None);
    Ok(())
}

#[test]
fn chart_color_rejects_more_than_two_colors_atomically() -> TestResult {
    let mut state = open_chart_dataset("chart-color-atomic", "x,a\n1,10\n2,20\n", "a")?;
    let revision = state.presentation_revision();
    let before = series_presentation(&state, 0).clone();

    let error = state
        .execute("chart color=#112233,#445566,#778899")
        .unwrap_err();
    assert!(
        error.to_string().contains("at most two colors"),
        "{}",
        error
    );
    assert_eq!(state.presentation_revision(), revision);
    assert_eq!(series_presentation(&state, 0), &before);
    Ok(())
}

#[test]
fn chart_command_sets_band() -> TestResult {
    let mut state = open_chart_dataset("chart-band", "x,a\n1,10\n2,20\n", "a")?;
    let output = state.execute("chart mark=bars band=0.5")?;
    assert!(output.message.contains("mark bars"), "{}", output.message);
    assert!(output.message.contains("band 0.5"), "{}", output.message);
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Bars);
    assert_eq!(presentation.band, Some(0.5));
    Ok(())
}

#[test]
fn chart_command_rejects_removed_histogram_and_bins() -> TestResult {
    let mut state = open_chart_dataset("chart-removed-histogram", "x,a\n1,10\n2,20\n", "a")?;
    let revision = state.presentation_revision();
    let before = series_presentation(&state, 0).clone();

    for line in ["chart mark=histogram", "chart bins=20"] {
        assert!(
            state.execute(line).is_err(),
            "expected an error for `{line}`"
        );
        assert_eq!(
            state.presentation_revision(),
            revision,
            "revision changed after `{line}`"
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
fn chart_command_rejects_bad_band_atomically() -> TestResult {
    let mut state = open_chart_dataset("chart-band-atomic", "x,a\n1,10\n2,20\n", "a")?;
    let revision = state.presentation_revision();
    let before = series_presentation(&state, 0).clone();

    for line in ["chart band=0", "chart band=1.5", "chart band=nan"] {
        assert!(
            state.execute(line).is_err(),
            "expected an error for `{line}`"
        );
        assert_eq!(
            state.presentation_revision(),
            revision,
            "revision changed after `{line}`"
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
fn chart_command_is_atomic_on_invalid_values() -> TestResult {
    let mut state = open_chart_dataset("chart-atomic", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let style = state.chart_style();
    let revision = state.presentation_revision();
    let first = series_presentation(&state, 0).clone();
    let second = series_presentation(&state, 1).clone();

    for line in [
        "chart",
        "chart grid=false extra",
        "chart mark=stars",
        "chart color=red",
        "chart line-width=0",
        "chart line-width=nan",
        "chart line-style=wavy",
        "chart fill-alpha=1.5",
        "chart fill-alpha=-0.1",
        "chart fill-alpha=nan",
        "chart base=nan",
        "chart base=inf",
        "chart step=maybe",
        "chart y-axis=top",
        "chart grid=maybe",
        "chart axis=false mark=stars",
        "chart series=nope mark=bars",
        "chart series=9 mark=bars",
        "chart series=a",
        "chart series=a grid=false",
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
fn chart_command_log_conflict_names_the_series() -> TestResult {
    let mut state = open_chart_dataset("chart-log", "x,a,b\n1,10,0\n2,20,5\n", "a,b")?;
    let error = state.execute("chart series=a log=true").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("log axis"), "{message}");
    assert!(message.contains("`b`"), "{message}");
    assert!(!series_presentation(&state, 0).log);

    let mut single = open_chart_dataset("chart-log-self", "x,a\n1,0\n2,5\n", "a")?;
    let error = single.execute("chart log=true").unwrap_err();
    assert!(error.to_string().contains("`a`"), "{error}");

    let mut hidden = open_chart_dataset("chart-log-hidden", "x,a,b\n1,10,0\n2,20,5\n", "a,b")?;
    hidden.execute("chart series=b visible=false")?;
    hidden.execute("chart series=a log=true")?;
    assert!(series_presentation(&hidden, 0).log);
    Ok(())
}

#[test]
fn chart_command_combines_chart_and_series_keys() -> TestResult {
    let mut state = open_chart_dataset("chart-combined", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let output = state.execute("chart grid=false series=a mark=scatter")?;
    assert!(output.message.contains("chart grid off"));
    assert!(output.message.contains("series a: mark scatter"));
    assert_eq!(state.chart_style().x.grid, Some(false));
    assert_eq!(state.chart_style().left.grid, Some(false));
    assert_eq!(state.chart_style().right.grid, Some(false));
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Scatter);
    Ok(())
}

#[test]
fn chart_command_is_case_insensitive_and_has_alias() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("CHART GRID=FALSE AXIS-LINE=YES")?;
    assert_eq!(state.chart_style().x.grid, Some(false));
    assert_eq!(state.chart_style().left.grid, Some(false));
    assert_eq!(state.chart_style().right.grid, Some(false));
    assert_eq!(state.chart_style().x.line_visible, Some(true));

    state.execute("c AXIS=AUTO")?;
    assert_eq!(state.chart_style().x.visible, None);
    assert_eq!(state.chart_style().left.visible, None);
    assert_eq!(state.chart_style().right.visible, None);
    Ok(())
}

#[test]
fn chart_command_axes_selector_targets_axis_keys() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();

    // x targets only the horizontal axis.
    state.execute("chart axes=x axis=false axis-line=true")?;
    let style = state.chart_style();
    assert_eq!(style.x.visible, Some(false));
    assert_eq!(style.x.line_visible, Some(true));
    assert_eq!(style.left, AxisStyle::default());
    assert_eq!(style.right, AxisStyle::default());

    // left / right target only their own Y side.
    state.execute("chart axes=left axis=false")?;
    assert_eq!(state.chart_style().left.visible, Some(false));
    assert_eq!(
        state.chart_style().x,
        AxisStyle {
            visible: Some(false),
            line_visible: Some(true),
            grid: None,
        },
        "axes=left must not touch X"
    );
    assert_eq!(state.chart_style().right, AxisStyle::default());
    state.execute("chart axes=right axis=false")?;
    assert_eq!(state.chart_style().right.visible, Some(false));
    assert_eq!(state.chart_style().left.visible, Some(false));

    // y targets both Y sides, all targets every axis.
    let mut both = CoreState::new();
    both.create_view();
    both.execute("chart axes=y axis-line=true")?;
    assert_eq!(both.chart_style().x, AxisStyle::default());
    assert_eq!(both.chart_style().left.line_visible, Some(true));
    assert_eq!(both.chart_style().right.line_visible, Some(true));

    let mut all = CoreState::new();
    all.create_view();
    all.execute("chart axes=all axis=false")?;
    assert_eq!(all.chart_style(), all_axes(Some(false), None, None));
    Ok(())
}

#[test]
fn chart_command_default_axes_selector_is_all() -> TestResult {
    let mut explicit = CoreState::new();
    explicit.create_view();
    explicit.execute("chart axes=all grid=false")?;
    let mut omitted = CoreState::new();
    omitted.create_view();
    omitted.execute("chart grid=false")?;
    assert_eq!(omitted.chart_style(), explicit.chart_style());
    assert_eq!(omitted.chart_style(), all_axes(None, None, Some(false)));
    Ok(())
}

#[test]
fn chart_command_grid_y_selector_drives_both_y_axes() -> TestResult {
    let mut x_only = CoreState::new();
    x_only.create_view();
    x_only.execute("chart axes=x grid=false")?;
    assert_eq!(x_only.chart_style().x.grid, Some(false));
    assert_eq!(x_only.chart_style().left.grid, None);
    assert_eq!(x_only.chart_style().right.grid, None);

    for selector in ["y", "left", "right", "bottom"] {
        let mut state = CoreState::new();
        state.create_view();
        if selector == "bottom" {
            state.execute("chart axes=bottom grid=false")?;
            assert_eq!(state.chart_style().x.grid, Some(false));
            assert_eq!(state.chart_style().left.grid, None);
            assert_eq!(state.chart_style().right.grid, None);
            continue;
        }
        state.execute(&format!("chart axes={selector} grid=false"))?;
        let style = state.chart_style();
        assert_eq!(style.x.grid, None, "axes={selector} touched X");
        assert_eq!(style.left.grid, Some(false), "axes={selector} left");
        assert_eq!(style.right.grid, Some(false), "axes={selector} right");
    }
    Ok(())
}

#[test]
fn chart_command_rejects_bad_axes_usage() -> TestResult {
    let mut state = open_chart_dataset("chart-axes-bad", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let style = state.chart_style();
    let revision = state.presentation_revision();

    let error = state.execute("chart axes=top grid=false").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("no axis on the top side"), "{message}");
    let error = state.execute("chart axes=left2 grid=false").unwrap_err();
    assert!(error.to_string().contains("unknown axis"), "{error}");

    // axes without a chart key is rejected, including series-only usage.
    let error = state.execute("chart axes=x").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("needs at least one chart option"),
        "{error}"
    );
    let error = state
        .execute("chart axes=x series=a mark=bars")
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("needs at least one chart option"),
        "{error}"
    );

    assert_eq!(
        state.chart_style(),
        style,
        "style changed after a rejected axes command"
    );
    assert_eq!(state.presentation_revision(), revision);
    Ok(())
}

#[test]
fn chart_command_combines_axes_chart_and_series_keys() -> TestResult {
    let mut state =
        open_chart_dataset("chart-axes-combined", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    let output = state.execute("chart axes=left axis=false series=a mark=scatter")?;
    assert!(output.message.contains("axes left"));
    assert!(output.message.contains("axis off"));
    assert!(output.message.contains("series a: mark scatter"));
    assert_eq!(state.chart_style().left.visible, Some(false));
    assert_eq!(state.chart_style().x.visible, None);
    assert_eq!(state.chart_style().right.visible, None);
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Scatter);
    Ok(())
}

#[test]
fn chart_command_axes_list_targets_each_listed_axis() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("chart axes=x,right grid=false axis-line=true")?;
    let style = state.chart_style();
    // Any Y selector drives both Y sides for the shared horizontal grid.
    assert_eq!(style.x.grid, Some(false));
    assert_eq!(style.right.grid, Some(false));
    assert_eq!(style.left.grid, Some(false));
    assert_eq!(style.x.line_visible, Some(true));
    assert_eq!(style.right.line_visible, Some(true));
    assert_eq!(style.left.line_visible, None);
    Ok(())
}

#[test]
fn chart_command_series_list_applies_the_same_keys() -> TestResult {
    let mut state = open_chart_dataset(
        "chart-series-list",
        "x,a,b,c\n1,10,100,1000\n2,20,200,2000\n",
        "a,b,c",
    )?;
    let output = state.execute("chart series=1,3 mark=bars visible=false")?;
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

    // Names work too, and list order does not change the targets.
    state.execute("chart series=c,a line-style=dashed")?;
    assert_eq!(series_presentation(&state, 0).line_style, LineStyle::Dashed);
    assert_eq!(series_presentation(&state, 1).line_style, LineStyle::Solid);
    assert_eq!(series_presentation(&state, 2).line_style, LineStyle::Dashed);
    Ok(())
}

#[test]
fn chart_command_rejects_bad_series_lists_atomically() -> TestResult {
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
        "chart series=, mark=bars",
        "chart series=1,nope mark=bars",
        "chart series=0 mark=bars",
        "chart series=all mark=bars",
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
