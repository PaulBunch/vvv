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
fn ohlc_view_and_series_style_support_presentation_and_chrome() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let generation = state.data_generation();

    state.execute("series-style color=#8ec07c")?;
    assert_eq!(
        series_presentation(&state, 0).color,
        Some(Color::rgb(0x8e, 0xc0, 0x7c))
    );

    state.execute("series-style visible=false")?;
    assert!(!series_presentation(&state, 0).visible);

    state.execute("view-style axes=x grid=false")?;
    let style = state.chart_style();
    assert_eq!(style.x.grid, Some(false));
    assert_eq!(style.left.grid, None);
    assert_eq!(style.right.grid, None);

    state.execute("view-style axes=right axis=false")?;
    let style = state.chart_style();
    assert_eq!(style.right.visible, Some(false));
    assert_eq!(style.x.visible, None);
    assert_eq!(style.left.visible, None);

    state.execute("view-style axis=auto")?;
    let style = state.chart_style();
    assert_eq!(style.x.visible, None);
    assert_eq!(style.left.visible, None);
    assert_eq!(style.right.visible, None);

    assert_eq!(state.data_generation(), generation);
    Ok(())
}

#[test]
fn ohlc_volume_mode_and_overlay_ratio_are_validated() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    assert_eq!(series_presentation(&state, 0).volume, VolumeMode::Overlay);
    assert_eq!(state.chart_style().overlay_height, 0.25);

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
        let output = state.execute(&format!("series-style volume={value}"))?;
        assert!(
            output
                .message
                .contains(&format!("volume {}", mode.as_str())),
            "{value}: {}",
            output.message
        );
        assert_eq!(
            series_presentation(&state, 0).volume,
            mode,
            "volume={value}"
        );
    }

    let output = state.execute("view-style overlay-ratio=0.4")?;
    assert!(
        output.message.contains("overlay-ratio 0.4"),
        "{}",
        output.message
    );
    assert!((state.chart_style().overlay_height - 0.4).abs() < 1e-6);

    let output = state.execute("view-style overlay-ratio=1")?;
    assert!(
        output.message.contains("overlay-ratio 1"),
        "{}",
        output.message
    );
    assert_eq!(state.chart_style().overlay_height, 1.0);

    let before_style = state.chart_style();
    let before_volume = series_presentation(&state, 0).volume;
    for line in [
        "view-style overlay-ratio=0",
        "view-style overlay-ratio=1.001",
        "view-style overlay-ratio=nan",
        "view-style overlay-ratio=abc",
        "view-style overlay-height=0.4",
        "series-style volume=maybe",
        "view-style volume-size=0.4",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
        assert_eq!(state.chart_style(), before_style, "changed after `{line}`");
        assert_eq!(
            series_presentation(&state, 0).volume,
            before_volume,
            "volume changed after `{line}`"
        );
    }

    let view = state.focus_path().view.ok_or("view")?;
    state.set_view_primary_pane_area_height_css(view, 240.0);
    let output = state.execute("view-style overlay-ratio=0.001")?;
    assert!(
        output.message.contains("requested 0.001"),
        "{}",
        output.message
    );
    assert!(
        output.message.contains("minimum overlay height 24 px"),
        "{}",
        output.message
    );
    assert!(state.chart_style().overlay_height >= 24.0 / 240.0);
    Ok(())
}

#[test]
fn overlay_ratio_is_rejected_on_plain_datasets() -> TestResult {
    let mut state = open_chart_dataset("chart-volume-size-plain", "x,a\n1,10\n2,20\n", "a")?;
    let style = state.chart_style();
    let error = state.execute("view-style overlay-ratio=0.3").unwrap_err();
    assert_eq!(
        error.to_string(),
        "view-style: overlay-ratio is only available for OHLC datasets"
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
        "view-style pane=1",
        "view-style pane=0 grid=false",
        "view-style pane=abc grid=false",
        "view-style pane=2 grid=false",
        "view-style pane=3 grid=false",
        "series-style pane=2 mark=line",
        "series-style pane=0 mark=line",
        "view-style pane=1 ratio=0.3",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }
    assert_eq!(state.chart_style(), ChartStyle::default());

    // Pane 1 with series or chrome keys is accepted.
    state.execute("series-style pane=1 series=1 mark=line")?;
    assert_eq!(series_presentation(&state, 0).mark, MarkKind::Line);
    state.execute("view-style pane=1 grid=false")?;
    assert_eq!(state.chart_style().right.grid, Some(false));

    // Volume in pane mode makes Pane 2 available.
    state.execute("series-style volume=pane")?;
    assert_eq!(state.view_panes(view), [PRIMARY_PANE, VOLUME_PANE]);
    assert_eq!(state.focus_coordinates(), "v:1 p:1");
    state.set_view_active_pane(view, Some(VOLUME_PANE))?;
    assert_eq!(state.focus_coordinates(), "v:1 p:2");
    state.set_view_active_pane(view, Some(PRIMARY_PANE))?;

    // Pane 2 has its own chrome, height and right scale, but no view series.
    state.execute("view-style pane=2 grid=false axis=false")?;
    let pane_style = state.view_pane_style_for(view, VOLUME_PANE);
    assert_eq!(pane_style.right.grid, Some(false));
    assert_eq!(pane_style.right.visible, Some(false));
    assert_eq!(pane_style.height, DEFAULT_PANE_HEIGHT);
    assert_eq!(state.chart_style().right.visible, None, "primary untouched");

    state.execute("view-style pane=2 ratio=0.4")?;
    assert!((state.view_pane_style_for(view, VOLUME_PANE).height - 0.4).abs() < 1e-6);
    state.execute("view-style pane=1 ratio=0.6")?;
    assert!((state.view_pane_style_for(view, VOLUME_PANE).height - 0.4).abs() < 1e-6);
    for line in [
        "view-style pane=2 ratio=0",
        "view-style pane=2 ratio=1",
        "view-style pane=2 ratio=nan",
        "view-style pane=2 height=0.3",
        "view-style pane=2 overlay-ratio=0.3",
        "view-style pane=2 axes=x grid=false",
        "view-style pane=2 axes=left grid=false",
        "series-style pane=2 mark=line",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }

    let mut clamped = open_ohlc_fixture()?;
    let clamped_view = clamped.focus_path().view.ok_or("view")?;
    clamped.execute("series-style volume=pane")?;
    clamped.set_view_pane_area_height_css(clamped_view, 240.0);
    let output = clamped.execute("view-style pane=2 ratio=0.999")?;
    assert!(
        output.message.contains("minimum pane height 24 px"),
        "{}",
        output.message
    );
    assert!(
        output.message.contains("requested 0.999"),
        "{}",
        output.message
    );
    let volume = clamped
        .view_pane_style_for(clamped_view, VOLUME_PANE)
        .height;
    assert!(volume < 0.9 && volume > 0.89, "clamped height {volume}");
    let main = 1.0 - volume;
    let available = 240.0 - PANE_SEPARATOR_CSS;
    assert!(volume * available >= MIN_PANE_HEIGHT_CSS - 0.5);
    assert!(main * available >= MIN_PANE_HEIGHT_CSS - 0.5);

    let output = clamped.execute("view-style pane=2 ratio=0.001")?;
    assert!(
        output.message.contains("minimum pane height 24 px"),
        "{}",
        output.message
    );
    let volume = clamped
        .view_pane_style_for(clamped_view, VOLUME_PANE)
        .height;
    assert!(volume >= MIN_PANE_HEIGHT_CSS / available - 0.001);

    let output = clamped.execute("view-style pane=1 ratio=0.999")?;
    assert!(
        output.message.contains("minimum pane height 24 px"),
        "{}",
        output.message
    );
    let volume = clamped
        .view_pane_style_for(clamped_view, VOLUME_PANE)
        .height;
    assert!(
        (1.0 - volume) < 0.9 && (1.0 - volume) > 0.89,
        "primary clamped to {}",
        1.0 - volume
    );
    assert!(volume >= MIN_PANE_HEIGHT_CSS / available - 0.001);

    let status = clamped.execute("status")?;
    assert!(
        status.message.contains("focus: view:1 pane:1"),
        "{}",
        status.message
    );
    clamped.set_view_active_pane(clamped_view, Some(VOLUME_PANE))?;
    let status = clamped.execute("status")?;
    assert!(
        status.message.contains("focus: view:1 pane:2"),
        "{}",
        status.message
    );

    state.execute("series-style volume=off")?;
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);
    let error = state.execute("view-style pane=2 grid=false").unwrap_err();
    assert!(
        error.to_string().contains("pane 2 is not available"),
        "{error}"
    );

    let mut plain = open_chart_dataset("chart-pane-plain", "x,a\n1,10\n2,20\n", "a")?;
    let view = plain.focus_path().view.ok_or("view")?;
    assert!(plain.view_panes(view).is_empty());
    let error = plain.execute("view-style pane=1 grid=false").unwrap_err();
    assert!(
        error.to_string().contains("only available on OHLC views"),
        "{error}"
    );
    let error = plain.execute("range 0 1 pane=1").unwrap_err();
    assert!(
        error.to_string().contains("only available on OHLC views"),
        "{error}"
    );
    Ok(())
}

#[test]
fn pane_viewport_commands_target_the_selected_right_scale() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let view = state.focus_path().view.ok_or("view")?;
    state.execute("series-style volume=pane")?;
    let primary_before = state.view_state();

    state.execute("range 100 200 axis=right pane=2")?;
    let pane = state.view_pane_view_state_for(view, VOLUME_PANE);
    assert_eq!(pane.right.mode, ViewMode::Manual);
    assert_eq!((pane.right.min, pane.right.max), (100.0, 200.0));
    assert_eq!(state.view_state(), primary_before, "primary changed");

    state.execute("zoom 2 axis=right pane=2")?;
    let pane = state.view_pane_view_state_for(view, VOLUME_PANE);
    assert!((pane.right.min - 125.0).abs() < 1e-6);
    assert!((pane.right.max - 175.0).abs() < 1e-6);

    state.execute("pan 0 5 axis=right pane=2")?;
    let pane = state.view_pane_view_state_for(view, VOLUME_PANE);
    assert!((pane.right.min - 130.0).abs() < 1e-6);
    assert!((pane.right.max - 180.0).abs() < 1e-6);
    assert_eq!(state.view_state(), primary_before, "primary changed");

    state.execute("pin axis=right pane=2")?;
    assert_eq!(
        state.view_pane_view_state_for(view, VOLUME_PANE).right.mode,
        ViewMode::Manual
    );
    state.execute("fit axes=right pane=2")?;
    assert_eq!(
        state.view_pane_view_state_for(view, VOLUME_PANE).right.mode,
        ViewMode::Auto
    );

    // Shared time navigation with pane= still changes the shared X axis.
    state.execute("range 1704153600 1704171600 pane=2")?;
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_153_600.0);

    for line in [
        "range 0 10 axis=right pane=3",
        "zoom 2 pane=2",
        "fit axis=x pane=2",
        "pin pane=2 axis=left",
    ] {
        if line == "zoom 2 pane=2" {
            assert!(state.execute(line).is_ok(), "valid shared x zoom");
        } else {
            assert!(state.execute(line).is_err(), "accepted `{line}`");
        }
    }

    state.execute("series-style volume=overlay")?;
    let error = state
        .execute("range 0 10 axis=right pane=2")
        .expect_err("pane 2 gone");
    assert!(
        error.to_string().contains("pane 2 is not available"),
        "{error}"
    );
    Ok(())
}

#[test]
fn ohlc_without_volume_rejects_volume_pane() -> TestResult {
    let mut state = CoreState::new();
    let path = quote(&fixture("ohlc.csv").to_string_lossy());
    state.execute(&format!("open {path} ohlc=open,high,low,close"))?;
    let view = state.focus_path().view.ok_or("view")?;
    let error = state.execute("series-style volume=pane").unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: volume=pane requires volume data"
    );
    assert_eq!(series_presentation(&state, 0).volume, VolumeMode::Overlay);
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);
    Ok(())
}

#[test]
fn volume_is_rejected_on_plain_datasets_and_without_an_axis_option() -> TestResult {
    let mut state = open_chart_dataset("chart-volume-plain", "x,a\n1,10\n2,20\n", "a")?;
    let style = state.chart_style();
    let error = state.execute("series-style volume=false").unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: volume is only available for OHLC datasets"
    );
    assert_eq!(state.chart_style(), style);

    let mut ohlc = open_ohlc_fixture()?;
    let style = ohlc.chart_style();
    let error = ohlc
        .execute("view-style axes=x overlay-ratio=0.3")
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "view-style: axes= needs at least one option (axis, axis-line, grid)"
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
        state.execute(&format!("series-style mark={token}"))?;
        assert_eq!(series_presentation(&state, 0).mark, kind, "mark={token}");
    }

    state.execute("series-style fill-alpha=0.4")?;
    assert_eq!(series_presentation(&state, 0).fill_alpha, Some(0.4));
    state.execute("series-style mark=area base=100")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.base, 100.0);
    Ok(())
}

#[test]
fn candles_mark_is_rejected_on_plain_datasets() -> TestResult {
    let mut state = open_chart_dataset("chart-candles-plain", "x,a\n1,10\n2,20\n", "a")?;
    let before = series_presentation(&state, 0).clone();

    let error = state.execute("series-style mark=candles").unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: mark=candles is only available for OHLC datasets"
    );
    assert_eq!(series_presentation(&state, 0), &before);

    let error = state.execute("series-style mark=ohlc-bars").unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: mark=ohlc-bars is only available for OHLC datasets"
    );
    assert_eq!(series_presentation(&state, 0), &before);
    Ok(())
}

#[test]
fn ohlc_series_style_rejects_inapplicable_keys() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let style = state.chart_style();
    let presentation = series_presentation(&state, 0).clone();

    for key in ["y-axis=left", "stack=x", "band=0.5"] {
        let command = format!("series-style {key}");
        assert!(
            matches!(state.execute(&command), Err(CommandError::Execution(message)) if message.contains("not applicable to OHLC datasets")),
            "accepted {command}"
        );
        assert_eq!(state.chart_style(), style);
        assert_eq!(series_presentation(&state, 0), &presentation);
    }

    for (option, expected) in [
        (
            "line-width=2",
            "series-style: line-width is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "line-style=dashed",
            "series-style: line-style is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "step=true",
            "series-style: step is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "base=1",
            "series-style: base is not applicable to mark=candles on OHLC datasets",
        ),
    ] {
        let command = format!("series-style {option}");
        assert!(
            matches!(state.execute(&command), Err(CommandError::Execution(message)) if message == expected),
            "accepted {command}"
        );
        assert_eq!(state.chart_style(), style);
        assert_eq!(series_presentation(&state, 0), &presentation);
    }

    state.execute("series-style fill-alpha=0.5")?;
    assert_eq!(series_presentation(&state, 0).fill_alpha, Some(0.5));

    state.execute("view-style axes=right axis-line=false")?;
    assert_eq!(state.chart_style().right.line_visible, Some(false));
    state.execute("view-style axes=x axis-line=true")?;
    assert_eq!(state.chart_style().x.line_visible, Some(true));
    Ok(())
}

#[test]
fn ohlc_series_style_accepts_close_keys_on_the_matching_marks() -> TestResult {
    let mut state = open_ohlc_fixture()?;

    state.execute(
        "series-style mark=area line-width=3 line-style=dashed step=true base=100 log=true",
    )?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Area);
    assert_eq!(presentation.line_width, 3.0);
    assert_eq!(presentation.line_style, LineStyle::Dashed);
    assert!(presentation.step);
    assert_eq!(presentation.base, 100.0);
    assert!(presentation.log);

    state.execute("series-style mark=bars base=50 fill-alpha=0.4")?;
    let presentation = series_presentation(&state, 0);
    assert_eq!(presentation.mark, MarkKind::Bars);
    assert_eq!(presentation.base, 50.0);
    assert_eq!(presentation.fill_alpha, Some(0.4));

    state.execute("series-style mark=scatter marker-size=5")?;
    assert_eq!(series_presentation(&state, 0).marker_size, Some(5.0));

    state.execute("series-style log=false")?;
    assert!(!series_presentation(&state, 0).log);
    Ok(())
}

#[test]
fn ohlc_series_style_rejects_close_keys_by_mark() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let presentation = series_presentation(&state, 0).clone();

    for (command, expected) in [
        (
            "series-style mark=candles line-width=2",
            "series-style: line-width is not applicable to mark=candles on OHLC datasets",
        ),
        (
            "series-style mark=ohlc-bars line-width=2",
            "series-style: line-width is not applicable to mark=ohlc-bars on OHLC datasets",
        ),
        (
            "series-style mark=scatter line-style=dashed",
            "series-style: line-style is not applicable to mark=scatter on OHLC datasets",
        ),
        (
            "series-style mark=bars line-style=dashed",
            "series-style: line-style is not applicable to mark=bars on OHLC datasets",
        ),
        (
            "series-style mark=scatter step=true",
            "series-style: step is not applicable to mark=scatter on OHLC datasets",
        ),
        (
            "series-style mark=bars step=true",
            "series-style: step is not applicable to mark=bars on OHLC datasets",
        ),
        (
            "series-style mark=line base=1",
            "series-style: base is not applicable to mark=line on OHLC datasets",
        ),
        (
            "series-style mark=scatter line-width=5",
            "series-style: line-width is not applicable to scatter marks; use marker-size",
        ),
        (
            "series-style mark=line marker-size=5",
            "series-style: marker-size is only applicable to scatter marks",
        ),
    ] {
        assert!(
            matches!(state.execute(command), Err(CommandError::Execution(message)) if message == expected),
            "accepted {command}"
        );
        assert_eq!(series_presentation(&state, 0), &presentation);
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

    let error = state.execute("series-style log=true").unwrap_err();
    assert_eq!(
        error.to_string(),
        "series-style: log axis needs positive prices; series `ohlc` has non-positive lows"
    );
    assert_eq!(series_presentation(&state, 0), &before);

    state.execute("series-style log=false")?;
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
