// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! OHLC dataset and OHLC-specific chart tests.

use super::support::*;
use crate::*;

#[test]
fn ohlc_accepts_right_value_axis_and_x_navigation() -> TestResult {
    let mut state = open_ohlc_fixture()?;

    state.execute("range 1704153600 1704171600 axis=right")?;
    let right = state.axis_view(ViewAxis::Right);
    assert_eq!(right.mode, ViewMode::Manual);
    assert_eq!((right.min, right.max), (1_704_153_600.0, 1_704_171_600.0));

    state.execute("zoom 2 axis=right")?;
    let right = state.axis_view(ViewAxis::Right);
    assert_eq!(right.mode, ViewMode::Manual);
    assert!((right.min - 1_704_158_100.0).abs() < 1e-6);
    assert!((right.max - 1_704_167_100.0).abs() < 1e-6);

    state.execute("pan 1 2")?;
    let right = state.axis_view(ViewAxis::Right);
    assert_eq!(right.mode, ViewMode::Manual);
    assert!((right.min - 1_704_158_102.0).abs() < 1e-6);
    assert!((right.max - 1_704_167_102.0).abs() < 1e-6);

    state.execute("pan 1 2 axis=right")?;
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);

    state.execute("pin axis=right")?;
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);

    state.execute("range 1704153600 1704171600")?;
    let x = state.axis_view(ViewAxis::X);
    assert_eq!(x.mode, ViewMode::Manual);
    assert_eq!((x.min, x.max), (1_704_153_600.0, 1_704_171_600.0));

    state.execute("zoom 2")?;
    state.execute("pan 100")?;
    state.execute("fit")?;
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
    let status = state.execute("status")?;
    assert!(
        status.message.contains("(left n/a on OHLC)"),
        "{}",
        status.message
    );
    Ok(())
}

#[test]
fn ohlc_rejects_left_value_axis() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let before = state.view_state();

    for (command, expected) in [
        (
            "range 0 10 axis=left",
            "range: the left value axis is not available on OHLC datasets; use axis=right",
        ),
        (
            "zoom 2 axis=left",
            "zoom: the left value axis is not available on OHLC datasets; use axis=right",
        ),
        (
            "pin axis=left",
            "pin: the left value axis is not available on OHLC datasets; use axis=right",
        ),
        (
            "pan 1 1 axis=left",
            "pan: the left value axis is not available on OHLC datasets; use axis=right",
        ),
        (
            "fit axes=left",
            "fit: the left value axis is not available on OHLC datasets; use axes=all, axes=x or axes=right",
        ),
        (
            "hline 100 axis=left",
            "hline: the left value axis is not available on OHLC datasets; use axis=right",
        ),
    ] {
        assert!(
            matches!(state.execute(command), Err(CommandError::Execution(message)) if message == expected),
            "accepted {command}"
        );
        assert_eq!(state.view_state(), before, "view changed after `{command}`");
    }
    Ok(())
}

#[test]
fn ohlc_chart_supports_color_visible_axis_grid() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let generation = state.data_generation();

    state.execute("chart color=#8ec07c")?;
    assert_eq!(
        series_presentation(&state, 0).color,
        Some(Color::rgb(0x8e, 0xc0, 0x7c))
    );

    state.execute("chart visible=false")?;
    assert!(!series_presentation(&state, 0).visible);

    state.execute("chart axes=x grid=false")?;
    let style = state.chart_style();
    assert_eq!(style.x.grid, Some(false));
    assert_eq!(style.left.grid, None);
    assert_eq!(style.right.grid, None);

    state.execute("chart axes=right axis=false")?;
    let style = state.chart_style();
    assert_eq!(style.right.visible, Some(false));
    assert_eq!(style.x.visible, None);
    assert_eq!(style.left.visible, None);

    state.execute("chart axis=auto")?;
    let style = state.chart_style();
    assert_eq!(style.x.visible, None);
    assert_eq!(style.left.visible, None);
    assert_eq!(style.right.visible, None);

    assert_eq!(state.data_generation(), generation);
    Ok(())
}

#[test]
fn ohlc_chart_sets_volume_mode_and_size() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    assert_eq!(state.chart_style().volume, VolumeMode::Overlay);
    assert_eq!(state.chart_style().volume_size, 0.25);

    for (value, mode) in [
        ("false", VolumeMode::Off),
        ("0", VolumeMode::Off),
        ("no", VolumeMode::Off),
        ("off", VolumeMode::Off),
        ("yes", VolumeMode::Overlay),
        ("true", VolumeMode::Overlay),
        ("1", VolumeMode::Overlay),
        ("overlay", VolumeMode::Overlay),
        ("pane", VolumeMode::Pane),
    ] {
        let output = state.execute(&format!("chart volume={value}"))?;
        assert!(
            output
                .message
                .contains(&format!("chart volume {}", mode.as_str())),
            "{value}: {}",
            output.message
        );
        assert_eq!(state.chart_style().volume, mode, "volume={value}");
    }

    let output = state.execute("chart volume-size=0.4")?;
    assert!(
        output.message.contains("volume-size 0.4"),
        "{}",
        output.message
    );
    assert!((state.chart_style().volume_size - 0.4).abs() < 1e-6);

    let before = state.chart_style();
    for line in [
        "chart volume-size=0.04",
        "chart volume-size=0.51",
        "chart volume-size=nan",
        "chart volume-size=abc",
        "chart volume=maybe",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.chart_style(), before, "changed after `{line}`");
    }
    Ok(())
}

#[test]
fn volume_size_is_rejected_on_plain_datasets() -> TestResult {
    let mut state = open_chart_dataset("chart-volume-size-plain", "x,a\n1,10\n2,20\n", "a")?;
    let style = state.chart_style();
    let error = state.execute("chart volume-size=0.3").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: volume-size is only available for OHLC datasets"
    );
    assert_eq!(state.chart_style(), style);
    Ok(())
}

#[test]
fn pane_selector_is_validated_for_ohlc_views() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let view = state.focus_path().view.ok_or("view")?;
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);

    for line in [
        "chart pane=1",
        "chart pane=0 grid=false",
        "chart pane=abc grid=false",
        "chart pane=2 grid=false",
        "chart pane=3 grid=false",
        "chart pane=2 mark=line",
        "chart pane=2 series=1 mark=line",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    assert_eq!(state.chart_style(), ChartStyle::default());

    // Pane 1 with series or chart keys is accepted.
    state.execute("chart pane=1 series=1 mark=line")?;
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Line);

    // Volume in pane mode makes Pane 2 available, but it still has no view
    // series or chart-level options yet.
    state.execute("chart volume=pane")?;
    assert_eq!(state.view_panes(view), [PRIMARY_PANE, VOLUME_PANE]);
    assert!(state.execute("chart pane=2 mark=line").is_err());
    assert!(state.execute("chart pane=2 grid=false").is_err());
    state.execute("chart volume=off")?;
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);

    let mut plain = open_chart_dataset("chart-pane-plain", "x,a\n1,10\n2,20\n", "a")?;
    let view = plain.focus_path().view.ok_or("view")?;
    assert!(plain.view_panes(view).is_empty());
    assert!(plain.execute("chart pane=1 grid=false").is_err());
    Ok(())
}

#[test]
fn ohlc_without_volume_rejects_volume_pane() -> TestResult {
    let mut state = CoreState::new();
    let path = quote(&fixture("ohlc.csv").to_string_lossy());
    state.execute(&format!("open {path} ohlc=open,high,low,close"))?;
    let view = state.focus_path().view.ok_or("view")?;
    let error = state.execute("chart volume=pane").unwrap_err();
    assert_eq!(error.to_string(), "chart: volume=pane requires volume data");
    assert_eq!(state.chart_style().volume, VolumeMode::Overlay);
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);
    Ok(())
}

#[test]
fn volume_is_rejected_on_plain_datasets_and_without_an_axis_option() -> TestResult {
    let mut state = open_chart_dataset("chart-volume-plain", "x,a\n1,10\n2,20\n", "a")?;
    let style = state.chart_style();
    let error = state.execute("chart volume=false").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: volume is only available for OHLC datasets"
    );
    assert_eq!(state.chart_style(), style);

    // `volume` is chart-level but not axis-scoped, so `axes=` still needs a
    // real axis option next to it.
    let mut ohlc = open_ohlc_fixture()?;
    let style = ohlc.chart_style();
    let error = ohlc.execute("chart axes=x volume=false").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: axes= needs at least one chart option (axis, axis-line, grid)"
    );
    assert_eq!(ohlc.chart_style(), style);
    Ok(())
}

#[test]
fn ohlc_defaults_to_candles_and_accepts_every_mark() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Candles);

    for (token, kind) in [
        ("candles", MarkKind::Candles),
        ("line", MarkKind::Line),
        ("area", MarkKind::Area),
        ("scatter", MarkKind::Scatter),
        ("bars", MarkKind::Bars),
        ("ohlc-bars", MarkKind::OhlcBars),
        ("ohlc", MarkKind::OhlcBars),
    ] {
        state.execute(&format!("chart mark={token}"))?;
        assert_eq!(series_presentation(&state, 0).mark, kind, "mark={token}");
    }

    // `fill-alpha` applies to every OHLC mark; `base` needs `area`/`bars`.
    state.execute("chart fill-alpha=0.4")?;
    assert_eq!(series_presentation(&state, 0).fill_alpha, Some(0.4));
    state.execute("chart mark=area base=100")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.base, 100.0);
    Ok(())
}

#[test]
fn candles_mark_is_rejected_on_plain_datasets() -> TestResult {
    let mut state = open_chart_dataset("chart-candles-plain", "x,a\n1,10\n2,20\n", "a")?;
    let before = series_presentation(&state, 0).clone();

    let error = state.execute("chart mark=candles").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: mark=candles is only available for OHLC datasets"
    );
    assert_eq!(series_presentation(&state, 0), &before);

    let error = state.execute("chart mark=ohlc-bars").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: mark=ohlc-bars is only available for OHLC datasets"
    );
    assert_eq!(series_presentation(&state, 0), &before);
    Ok(())
}

#[test]
fn ohlc_chart_rejects_inapplicable_keys() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let style = state.chart_style();
    let presentation = series_presentation(&state, 0).clone();

    // These stay unavailable on OHLC datasets for every mark.
    for key in ["y-axis=left", "stack=x", "band=0.5"] {
        let command = format!("chart {key}");
        assert!(
            matches!(state.execute(&command), Err(CommandError::Execution(message)) if message.contains("not applicable to OHLC datasets")),
            "accepted {command}"
        );
        assert_eq!(
            state.chart_style(),
            style,
            "style changed after `{command}`"
        );
        assert_eq!(
            series_presentation(&state, 0),
            &presentation,
            "presentation changed after `{command}`"
        );
    }

    // Candles (the default) do not apply the close-projection-only keys.
    for (option, expected) in [
        (
            "line-width=2",
            "chart: line-width is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "line-style=dashed",
            "chart: line-style is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "step=true",
            "chart: step is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "base=1",
            "chart: base is not applicable to mark=candles on OHLC datasets",
        ),
    ] {
        let command = format!("chart {option}");
        assert!(
            matches!(state.execute(&command), Err(CommandError::Execution(message)) if message == expected),
            "accepted {command}"
        );
        assert_eq!(
            state.chart_style(),
            style,
            "style changed after `{command}`"
        );
        assert_eq!(
            series_presentation(&state, 0),
            &presentation,
            "presentation changed after `{command}`"
        );
    }

    // `fill-alpha` is supported on OHLC and changes the series.
    state.execute("chart fill-alpha=0.5")?;
    assert_eq!(series_presentation(&state, 0).fill_alpha, Some(0.5));

    // `axis-line` is supported on OHLC: it changes the chart-level style.
    state.execute("chart axes=right axis-line=false")?;
    assert_eq!(state.chart_style().right.line_visible, Some(false));
    state.execute("chart axes=x axis-line=true")?;
    assert_eq!(state.chart_style().x.line_visible, Some(true));
    Ok(())
}

#[test]
fn ohlc_chart_accepts_close_keys_on_the_matching_marks() -> TestResult {
    let mut state = open_ohlc_fixture()?;

    // Area: line-width, line-style, step, base and log all apply.
    state.execute("chart mark=area line-width=3 line-style=dashed step=true base=100 log=true")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Area);
    assert_eq!(presentation.line_width, 3.0);
    assert_eq!(presentation.line_style, LineStyle::Dashed);
    assert!(presentation.step);
    assert_eq!(presentation.base, 100.0);
    assert!(presentation.log);

    // Bars: base and fill-alpha apply.
    state.execute("chart mark=bars base=50 fill-alpha=0.4")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Bars);
    assert_eq!(presentation.base, 50.0);
    assert_eq!(presentation.fill_alpha, Some(0.4));

    // Scatter: marker-size is the marker diameter.
    state.execute("chart mark=scatter marker-size=5")?;
    assert_eq!(series_presentation(&state, 0).marker_size, Some(5.0));

    // `log=false` is always accepted, even on non-positive prices.
    state.execute("chart log=false")?;
    assert!(!series_presentation(&state, 0).log);
    Ok(())
}

#[test]
fn ohlc_chart_rejects_close_keys_by_mark() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let presentation = series_presentation(&state, 0).clone();

    for (command, expected) in [
        (
            "chart mark=candles line-width=2",
            "chart: line-width is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "chart mark=ohlc-bars line-width=2",
            "chart: line-width is not applicable to mark=ohlc-bars on OHLC datasets",
        ),
        (
            "chart mark=scatter line-style=dashed",
            "chart: line-style is not applicable to mark=scatter on OHLC datasets",
        ),
        (
            "chart mark=bars line-style=dashed",
            "chart: line-style is not applicable to mark=bars on OHLC datasets",
        ),
        (
            "chart mark=scatter step=true",
            "chart: step is not applicable to mark=scatter on OHLC datasets",
        ),
        (
            "chart mark=bars step=true",
            "chart: step is not applicable to mark=bars on OHLC datasets",
        ),
        (
            "chart mark=line base=1",
            "chart: base is not applicable to mark=line on OHLC datasets",
        ),
        (
            "chart mark=scatter line-width=5",
            "chart: line-width is not applicable to scatter marks; use marker-size",
        ),
        (
            "chart mark=line marker-size=5",
            "chart: marker-size is only applicable to scatter marks",
        ),
    ] {
        assert!(
            matches!(state.execute(command), Err(CommandError::Execution(message)) if message == expected),
            "accepted {command}"
        );
        assert_eq!(
            series_presentation(&state, 0),
            &presentation,
            "presentation changed after `{command}`"
        );
    }
    Ok(())
}

#[test]
fn ohlc_log_rejects_non_positive_prices() -> TestResult {
    let dataset = temp_file("ohlc-log-negative", "csv");
    std::fs::write(
        &dataset,
        "time,open,high,low,close\n2024-01-02T00:00:00Z,100,110,95,105\n2024-01-02T01:00:00Z,105,112,-1,108\n",
    )?;
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {} datetime-column=time ohlc=open,high,low,close",
        quote(&dataset.to_string_lossy())
    ))?;
    let _ = std::fs::remove_file(&dataset);
    let before = series_presentation(&state, 0).clone();

    let error = state.execute("chart log=true").unwrap_err();
    assert_eq!(
        error.to_string(),
        "chart: log axis needs positive prices; series `ohlc` has non-positive lows"
    );
    assert_eq!(series_presentation(&state, 0), &before);

    // Disabling log is always accepted.
    state.execute("chart log=false")?;
    assert!(!series_presentation(&state, 0).log);
    Ok(())
}

#[test]
fn ohlc_annotations_are_accepted() -> TestResult {
    let mut state = open_ohlc_fixture()?;

    state.execute("vline 1704153600")?;
    state.execute("hline 100")?;
    state.execute("zone 1704153600 1704171600")?;
    assert_eq!(state.annotations().len(), 3);
    assert!(state.execute("hline 100 axis=y").is_ok());
    assert_eq!(state.annotations().len(), 4);

    assert!(matches!(
        state.execute("hline 100 axis=left"),
        Err(CommandError::Execution(message))
            if message == "hline: the left value axis is not available on OHLC datasets; use axis=right"
    ));
    assert_eq!(state.annotations().len(), 4);

    assert!(state.execute("status")?.message.contains("annotations: 4"));
    Ok(())
}

#[test]
fn failed_ohlc_open_keeps_previous_bars() -> TestResult {
    let path = quote(&fixture("ohlc.csv").to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {path} ohlc=open,high,low,close volume=volume"
    ))?;
    let before = state.data_range();

    assert!(matches!(
        state.execute(&format!("open {path} ohlc=open,high,low,close y=close")),
        Err(CommandError::Execution(_))
    ));
    assert_eq!(state.data_range(), before);
    assert!(state.data().is_some_and(Dataset::has_bars));
    Ok(())
}
