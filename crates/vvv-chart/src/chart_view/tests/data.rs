// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Dataset installation and presentation mapping tests.

use ferrochart_core::frame::{DrawCmd, LineDash, SeriesKind};
use ferrochart_core::geom::{Css, PointCss, Rgba};
use ferrochart_core::interaction::{Button, InputEvent, Modifiers, PointerKind};
use ferrochart_core::pane::PaneAppearance;
use ferrochart_core::price_scale::{PriceScaleMode, ScaleSide};
use ferrochart_core::testing::MonoMeasurer;
use vvv_core::{
    AxisStyle, ChartStyle, Color, Dataset, NamedSeries, OhlcBars, PaneStyle, Series, VOLUME_PANE,
    VolumeMode,
};

use super::support::{
    TestResult, axis_lines, candle_generation, dataset, has_candle, has_candle_after, has_draw,
    view,
};
use crate::chart_view::ChartView;

#[test]
fn renders_candles_and_volume() -> TestResult {
    let mut view = view()?;
    view.build_frame(0.0, &MonoMeasurer);
    let mut candle = false;
    let mut volume = false;
    for cmd in &view.frame().layers[1].cmds {
        if let DrawCmd::Series(draw) = cmd {
            candle |= draw.kind == SeriesKind::Candlestick;
            volume |= draw.kind == SeriesKind::Volume;
        }
    }
    assert!(candle, "no candlestick draw");
    assert!(volume, "no volume draw");
    Ok(())
}

#[test]
fn chart_volume_switch_hides_the_volume_overlay_for_candles_and_lines() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();

    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(
        has_draw(&view, SeriesKind::Volume),
        "volume is on by default"
    );

    data.series[0].presentation.volume = VolumeMode::Off;
    view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(
        !has_draw(&view, SeriesKind::Volume),
        "volume stayed visible with candles"
    );
    let volume = view.volume().ok_or("no volume")?;
    assert!(
        view.chart
            .series_options(volume)
            .is_some_and(|opts| !opts.visible)
    );

    data.series[0].presentation.mark = vvv_core::MarkKind::Line;
    view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(
        !has_draw(&view, SeriesKind::Volume),
        "volume stayed visible with a line mark"
    );

    data.series[0].presentation.volume = VolumeMode::Overlay;
    view.set_data_styled(&data, 1, 4, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(has_draw(&view, SeriesKind::Volume), "volume did not return");
    Ok(())
}

#[test]
fn volume_overlay_uses_the_configured_height() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let data = dataset();
    let style = ChartStyle {
        overlay_height: 0.4,
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 1, style)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 1);
    let main = view.chart.main_pane();
    let scale = view.chart.volume_scale(main).ok_or("no volume scale")?;
    assert_eq!(scale.margins(), (0.6, 0.0));
    let volume = view.volume().ok_or("no volume")?;
    assert_eq!(view.chart.series_pane(volume), Some(main));
    assert!(has_draw(&view, SeriesKind::Volume));
    let full = ChartStyle {
        overlay_height: 1.0,
        ..style
    };
    view.set_data_styled(&data, 1, 2, full)?;
    view.build_frame(0.0, &MonoMeasurer);
    let full_scale = view.chart.volume_scale(main).ok_or("no volume scale")?;
    assert_eq!(full_scale.margins(), (0.0, 0.0));
    Ok(())
}

#[test]
fn volume_pane_shares_time_and_keeps_manual_drag() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let pane_style = ChartStyle::default();
    let panes = [(VOLUME_PANE, PaneStyle::default())];
    view.set_data_styled_with_panes(&data, 1, 1, pane_style, &panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 2);
    let main = view.chart.main_pane();
    let volume_pane = view.volume_pane.ok_or("no volume pane")?;
    assert_ne!(main, volume_pane);
    let volume = view.volume().ok_or("no volume")?;
    assert_eq!(view.chart.series_pane(volume), Some(volume_pane));
    assert!(has_draw(&view, SeriesKind::Volume));
    let main_layout = view.chart.pane_layout(main).ok_or("no main layout")?;
    let vol_layout = view
        .chart
        .pane_layout(volume_pane)
        .ok_or("no volume layout")?;
    let share = vol_layout.plot.h / (main_layout.plot.h + vol_layout.plot.h);
    assert!((share - 0.25).abs() < 0.02, "volume share {share}");
    assert_eq!(main_layout.plot.x, vol_layout.plot.x);
    assert_eq!(main_layout.plot.w, vol_layout.plot.w);
    assert!(view.chart.price_scale(main, ScaleSide::Right).is_some());
    assert!(
        view.chart
            .price_scale(volume_pane, ScaleSide::Right)
            .is_some()
    );

    // A manual separator drag survives a presentation revision with the same
    // mode and size.
    view.chart.set_pane_stretch(volume_pane, 0.1)?;
    view.chart.set_pane_stretch(main, 1.0)?;
    data.series[0].presentation.color = Some(Color::hex(0x00FF66));
    view.set_data_styled_with_panes(&data, 1, 2, pane_style, &panes)?;
    let kept = view.chart.pane_stretch(volume_pane).ok_or("no stretch")?;
    assert!((kept - 0.1).abs() < 1e-6, "manual drag reset to {kept}");

    // A new pane height resets the stretch to the requested share.
    let wider_panes = [(
        VOLUME_PANE,
        PaneStyle {
            height: 0.4,
            ..PaneStyle::default()
        },
    )];
    view.set_data_styled_with_panes(&data, 1, 3, pane_style, &wider_panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    let main_layout = view.chart.pane_layout(main).ok_or("no main layout")?;
    let vol_layout = view
        .chart
        .pane_layout(volume_pane)
        .ok_or("no volume layout")?;
    let share = vol_layout.plot.h / (main_layout.plot.h + vol_layout.plot.h);
    assert!((share - 0.4).abs() < 0.02, "volume share {share}");
    Ok(())
}

#[test]
fn volume_mode_off_drops_the_pane_and_restores() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let style = ChartStyle::default();
    view.set_data_styled(&data, 1, 1, style)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 2);

    data.series[0].presentation.volume = VolumeMode::Off;
    view.set_data_styled(&data, 1, 2, style)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 1, "empty volume pane left");
    assert!(view.volume().is_none(), "volume series left");
    assert!(view.volume_pane.is_none());
    assert!(!has_draw(&view, SeriesKind::Volume));

    // Back to Pane: the pane and series are recreated with the candle data.
    data.series[0].presentation.volume = VolumeMode::Pane;
    view.set_data_styled(&data, 1, 3, style)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 2);
    assert!(view.volume().is_some());
    assert!(has_draw(&view, SeriesKind::Volume));

    // Pane -> Overlay collapses the pane and draws in the main pane.
    data.series[0].presentation.volume = VolumeMode::Overlay;
    view.set_data_styled(&data, 1, 4, style)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 1);
    let main = view.chart.main_pane();
    let volume = view.volume().ok_or("no volume")?;
    assert_eq!(view.chart.series_pane(volume), Some(main));
    assert!(has_draw(&view, SeriesKind::Volume));

    // Overlay -> Off keeps the series hidden in place; showing restores it.
    data.series[0].presentation.volume = VolumeMode::Off;
    view.set_data_styled(&data, 1, 5, style)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(!has_draw(&view, SeriesKind::Volume));
    let volume = view.volume().ok_or("volume removed from overlay off")?;
    assert!(
        view.chart
            .series_options(volume)
            .is_some_and(|opts| !opts.visible)
    );
    data.series[0].presentation.volume = VolumeMode::Overlay;
    view.set_data_styled(&data, 1, 6, style)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(has_draw(&view, SeriesKind::Volume), "volume did not return");
    Ok(())
}

#[test]
fn volume_pane_is_not_created_without_volume_data() -> TestResult {
    let no_volume = OhlcBars {
        time: vec![0.0, 60.0, 120.0],
        open: vec![100.0; 3],
        high: vec![105.0; 3],
        low: vec![95.0; 3],
        close: vec![101.0; 3],
        volume: None,
    };
    let mut named = NamedSeries::new("ohlc", Series::with_ohlc(no_volume));
    named.presentation.mark = vvv_core::MarkKind::Candles;
    named.presentation.volume = VolumeMode::Pane;
    let data = Dataset::new("test", vec![named]);
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(view.chart.panes().count(), 1);
    assert!(view.volume().is_none());
    assert!(!has_draw(&view, SeriesKind::Volume));
    Ok(())
}

#[test]
fn chart_area_defaults_to_quarter_alpha_up_and_down_fills() -> TestResult {
    let mut data = dataset();
    data.series[0].presentation.mark = vvv_core::MarkKind::Area;
    data.series[0].presentation.base = 100.0;

    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Baseline);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    let theme = crate::theme::GRUVBOX_DARK;
    assert_eq!(options.top_fill, Some(theme.up.with_alpha(64)));
    assert_eq!(options.bottom_fill, Some(theme.down.with_alpha(64)));
    assert_eq!(options.down_color, Some(theme.down));
    Ok(())
}

#[test]
fn set_data_is_revisioned() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let data = dataset();
    assert!(view.set_data(&data, 1)?);
    assert!(!view.set_data(&data, 1)?);
    assert!(view.set_data(&data, 2)?);
    Ok(())
}

#[test]
fn presentation_color_and_visibility_apply_without_reloading() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    assert!(view.set_data_styled(&data, 1, 1, ChartStyle::default())?);
    assert!(has_candle_after(&mut view));
    let generation = candle_generation(&view);

    // A presentation-only change recolors the candles without reloading
    // the OHLC columns (their data generation stays the same).
    data.series[0].presentation.color = Some(Color::hex(0x00FF66));
    assert!(view.set_data_styled(&data, 1, 2, ChartStyle::default())?);
    assert_eq!(
        view.chart
            .series_options(view.candle)
            .and_then(|opts| opts.color),
        Some(Rgba::hex(0x00FF66))
    );
    assert!(has_candle_after(&mut view));
    assert_eq!(
        candle_generation(&view),
        generation,
        "a presentation change reloaded the OHLC columns"
    );

    // Hiding removes the draws but not the data; showing restores them.
    data.series[0].presentation.visible = false;
    assert!(view.set_data_styled(&data, 1, 3, ChartStyle::default())?);
    view.build_frame(0.0, &MonoMeasurer);
    assert!(!has_candle(&view), "a hidden series is drawn");
    let volume = view.volume().ok_or("no volume")?;
    assert!(
        view.chart
            .series_options(volume)
            .is_some_and(|opts| !opts.visible)
    );

    data.series[0].presentation.visible = true;
    assert!(view.set_data_styled(&data, 1, 4, ChartStyle::default())?);
    assert!(has_candle_after(&mut view));
    Ok(())
}

#[test]
fn chart_style_axis_line_flags_reach_the_appearance() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let data = dataset();
    view.set_data(&data, 1)?;
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(axis_lines(&view), 0, "axis lines are hidden by default");
    assert!(!view.chart.appearance().price_axis_line);
    assert!(!view.chart.appearance().time_axis_line);
    assert!(view.chart.appearance().price_axis);
    assert!(view.chart.appearance().time_axis);

    let style = ChartStyle {
        x: AxisStyle {
            line_visible: Some(true),
            ..AxisStyle::default()
        },
        right: AxisStyle {
            line_visible: Some(true),
            ..AxisStyle::default()
        },
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 2, style)?;
    assert!(view.chart.appearance().price_axis_line);
    assert!(view.chart.appearance().time_axis_line);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(axis_lines(&view), 2, "price and time lines");

    let style = ChartStyle {
        x: AxisStyle {
            line_visible: Some(true),
            ..AxisStyle::default()
        },
        right: AxisStyle {
            line_visible: Some(false),
            ..AxisStyle::default()
        },
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 3, style)?;
    assert!(!view.chart.appearance().price_axis_line);
    assert!(view.chart.appearance().price_axis);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(axis_lines(&view), 1, "only the time line remains");

    let style = ChartStyle {
        x: AxisStyle {
            line_visible: Some(false),
            ..AxisStyle::default()
        },
        right: AxisStyle {
            line_visible: Some(false),
            ..AxisStyle::default()
        },
        ..ChartStyle::default()
    };
    view.set_data_styled(&data, 1, 4, style)?;
    assert!(!view.chart.appearance().time_axis_line);
    assert!(view.chart.appearance().time_axis);
    assert!(!view.chart.appearance().price_axis_line);
    view.build_frame(0.0, &MonoMeasurer);
    assert_eq!(axis_lines(&view), 0);
    Ok(())
}

#[test]
fn presentation_colors_candle_and_volume() -> TestResult {
    let mut view = view()?;
    let mut data = dataset();
    let up = Color::hex(0x00FF66);
    let down = Color::hex(0xFB4934);
    data.series[0].presentation.color = Some(up);
    data.series[0].presentation.down_color = Some(down);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;

    let candle = view
        .chart
        .series_options(view.candle)
        .ok_or("no candle options")?;
    assert_eq!(candle.color, Some(Rgba::hex(up.to_rgb24())));
    assert_eq!(candle.down_color, Some(Rgba::hex(down.to_rgb24())));

    let volume_id = view.volume().ok_or("no volume")?;
    let volume = view
        .chart
        .series_options(volume_id)
        .ok_or("no volume options")?;
    assert_eq!(volume.color, Some(Rgba::hex(up.to_rgb24()).with_alpha(110)));
    assert_eq!(
        volume.down_color,
        Some(Rgba::hex(down.to_rgb24()).with_alpha(110))
    );

    view.build_frame(0.0, &MonoMeasurer);
    let draw = view.frame().layers[1]
        .cmds
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::Series(draw) if draw.kind == SeriesKind::Candlestick => Some(*draw),
            _ => None,
        })
        .ok_or("no candle draw")?;
    let style = view.frame().styles[draw.style.0 as usize];
    assert_eq!(style.up, Rgba::hex(up.to_rgb24()));
    assert_eq!(style.down, Rgba::hex(down.to_rgb24()));
    Ok(())
}

#[test]
fn mark_switches_between_candles_and_a_close_projection() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    data.series[0].presentation.mark = vvv_core::MarkKind::Candles;
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    assert!(has_candle_after(&mut view));
    assert!(view.close_series.is_none());
    let generation = candle_generation(&view);

    data.series[0].presentation.mark = vvv_core::MarkKind::Line;
    view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(!has_candle(&view), "candles are hidden for a line mark");
    assert!(
        has_draw(&view, SeriesKind::Volume),
        "volume follows the series, not the mark"
    );
    assert!(has_draw(&view, SeriesKind::Line), "no close line draw");
    let (kind, _) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Line);
    assert!(view.close_columns.is_some(), "no close projection");

    data.series[0].presentation.mark = vvv_core::MarkKind::Candles;
    view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
    assert!(has_candle_after(&mut view));
    assert!(view.close_series.is_none());
    let volume = view.volume().ok_or("no volume")?;
    assert!(
        view.chart
            .series_options(volume)
            .is_some_and(|opts| opts.visible)
    );
    assert_eq!(
        candle_generation(&view),
        generation,
        "a mark switch reloaded the OHLC columns"
    );
    Ok(())
}

#[test]
fn fill_alpha_fades_candles_and_base_reaches_the_close_projection() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    let up = Color::hex(0x00FF66);
    data.series[0].presentation.color = Some(up);
    data.series[0].presentation.fill_alpha = Some(0.4);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;

    let candle = view
        .chart
        .series_options(view.candle)
        .ok_or("no candle options")?;
    assert_eq!(candle.color, Some(Rgba::hex(up.to_rgb24()).with_alpha(102)));
    // Volume keeps its theme alpha regardless of `fill-alpha`.
    let volume_id = view.volume().ok_or("no volume")?;
    let volume = view
        .chart
        .series_options(volume_id)
        .ok_or("no volume options")?;
    assert_eq!(volume.color, Some(Rgba::hex(up.to_rgb24()).with_alpha(110)));

    // Area: a Baseline filled to the base with the fill alpha; above the
    // base uses the up color, below it the theme down color.
    let theme = crate::theme::GRUVBOX_DARK;
    data.series[0].presentation.mark = vvv_core::MarkKind::Area;
    data.series[0].presentation.base = 100.0;
    view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Baseline);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert!((options.base_value - 100.0).abs() < 1e-9);
    assert_eq!(
        options.top_fill,
        Some(Rgba::hex(up.to_rgb24()).with_alpha(102))
    );
    assert_eq!(options.bottom_fill, Some(theme.down.with_alpha(102)));
    assert_eq!(options.down_color, Some(theme.down));

    // Bars: a Histogram with the base and an alpha-tinted color.
    data.series[0].presentation.mark = vvv_core::MarkKind::Bars;
    view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Histogram);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert!((options.base_value - 100.0).abs() < 1e-9);
    assert_eq!(
        options.color,
        Some(Rgba::hex(up.to_rgb24()).with_alpha(102))
    );
    Ok(())
}

#[test]
fn close_projection_options_reach_each_mark() -> TestResult {
    let mut data = dataset();
    data.series[0].presentation.line_width = 3.0;
    data.series[0].presentation.line_style = vvv_core::LineStyle::Dashed;
    data.series[0].presentation.step = true;
    data.series[0].presentation.base = 100.0;
    data.series[0].presentation.color = Some(Color::hex(0x00FF66));

    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;

    // Line: every line option reaches the projection series.
    data.series[0].presentation.mark = vvv_core::MarkKind::Line;
    view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Line);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert_eq!(options.line_width, Css(3.0));
    assert_eq!(options.line_style, LineDash::Dashed);
    assert!(options.step);
    assert!((options.base_value - 100.0).abs() < 1e-9);

    // Area: a Baseline keeps the same line options and base.
    data.series[0].presentation.mark = vvv_core::MarkKind::Area;
    view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Baseline);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert_eq!(options.line_width, Css(3.0));
    assert_eq!(options.line_style, LineDash::Dashed);
    assert!(options.step);
    assert!((options.base_value - 100.0).abs() < 1e-9);

    // Bars: a Histogram keeps the base and the line options it uses.
    data.series[0].presentation.mark = vvv_core::MarkKind::Bars;
    view.set_data_styled(&data, 1, 4, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Histogram);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert_eq!(options.line_width, Css(3.0));
    assert_eq!(options.line_style, LineDash::Dashed);
    assert!(options.step);
    assert!((options.base_value - 100.0).abs() < 1e-9);

    // Scatter: `line_width` is the dot diameter of a Points series.
    data.series[0].presentation.mark = vvv_core::MarkKind::Scatter;
    view.set_data_styled(&data, 1, 5, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Points);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert_eq!(options.line_width, Css(3.0));
    assert!((options.base_value - 100.0).abs() < 1e-9);
    Ok(())
}

#[test]
fn scatter_marker_size_sets_the_points_line_width() -> TestResult {
    let mut data = dataset();
    data.series[0].presentation.mark = vvv_core::MarkKind::Scatter;
    data.series[0].presentation.marker_size = Some(7.0);

    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    let (kind, id) = view.close_series.ok_or("no close series")?;
    assert_eq!(kind, SeriesKind::Points);
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert_eq!(options.line_width, Css(7.0));

    // Without `marker-size` the Points diameter stays at the 3.0 default.
    data.series[0].presentation.marker_size = None;
    view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
    let options = view.chart.series_options(id).ok_or("no close options")?;
    assert_eq!(options.line_width, Css(3.0));
    Ok(())
}

#[test]
fn presentation_log_switches_the_price_scale_mode() -> TestResult {
    let mut data = dataset();
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    let pane = view.chart.main_pane();

    let mode = |view: &mut ChartView| {
        view.chart
            .price_scale(pane, ScaleSide::Right)
            .map(|scale| scale.mode())
    };
    assert_eq!(mode(&mut view), Some(PriceScaleMode::Normal));

    data.series[0].presentation.log = true;
    view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
    assert_eq!(mode(&mut view), Some(PriceScaleMode::Logarithmic));

    data.series[0].presentation.log = false;
    view.set_data_styled(&data, 1, 3, ChartStyle::default())?;
    assert_eq!(mode(&mut view), Some(PriceScaleMode::Normal));
    Ok(())
}

#[test]
fn overlay_height_and_pane_height_are_independent() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let style = ChartStyle {
        overlay_height: 0.6,
        ..ChartStyle::default()
    };
    let panes = [(
        VOLUME_PANE,
        PaneStyle {
            height: 0.3,
            ..PaneStyle::default()
        },
    )];
    view.set_data_styled_with_panes(&data, 1, 1, style, &panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    let main = view.chart.main_pane();
    let pane = view.volume_pane.ok_or("no volume pane")?;
    let main_layout = view.chart.pane_layout(main).ok_or("no main layout")?;
    let pane_layout = view.chart.pane_layout(pane).ok_or("no pane layout")?;
    let share = pane_layout.plot.h / (main_layout.plot.h + pane_layout.plot.h);
    assert!((share - 0.3).abs() < 0.02, "pane share {share}");

    data.series[0].presentation.volume = VolumeMode::Overlay;
    view.set_data_styled_with_panes(&data, 1, 2, style, &panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    let scale = view.chart.volume_scale(main).ok_or("no volume scale")?;
    let (top, bottom) = scale.margins();
    assert!((top - 0.4).abs() < 1e-6 && bottom.abs() < 1e-6);
    Ok(())
}

#[test]
fn secondary_pane_chrome_reaches_the_engine() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let pane_style = PaneStyle {
        right: AxisStyle {
            visible: Some(false),
            line_visible: Some(false),
            grid: Some(false),
        },
        height: 0.25,
    };
    let panes = [(VOLUME_PANE, pane_style)];
    view.set_data_styled_with_panes(&data, 1, 1, ChartStyle::default(), &panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    let main = view.chart.main_pane();
    let pane = view.volume_pane.ok_or("no volume pane")?;
    assert_eq!(
        view.chart.pane_appearance(pane),
        Some(PaneAppearance {
            price_axis: Some(false),
            price_axis_line: Some(false),
            grid_horizontal: Some(false),
            grid_vertical: None,
        })
    );
    let main_plot = view.chart.pane_layout(main).ok_or("main")?.plot;
    let pane_plot = view.chart.pane_layout(pane).ok_or("pane")?.plot;
    let grid = crate::theme::GRUVBOX_DARK.chart_theme().grid;
    let horizontal_grid = |top: f32, bottom: f32| {
        view.frame()
            .pools
            .lines
            .iter()
            .filter(|line| {
                line.stroke.color == grid
                    && (line.from.y - line.to.y).abs() < 0.01
                    && line.from.y > top
                    && line.from.y < bottom
            })
            .count()
    };
    assert!(horizontal_grid(main_plot.y, main_plot.bottom()) > 0);
    assert_eq!(horizontal_grid(pane_plot.y, pane_plot.bottom()), 0);
    Ok(())
}

#[test]
fn vendor_drag_keeps_panes_at_minimum_height() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    data.series[0].presentation.volume = VolumeMode::Pane;
    let panes = [(
        VOLUME_PANE,
        PaneStyle {
            height: 0.25,
            ..PaneStyle::default()
        },
    )];
    view.set_data_styled_with_panes(&data, 1, 1, ChartStyle::default(), &panes)?;
    view.build_frame(0.0, &MonoMeasurer);
    let main = view.chart.main_pane();
    let pane = view.volume_pane.ok_or("no volume pane")?;
    let separator_y = view.chart.pane_layout(pane).ok_or("pane")?.plot.y - 0.5;
    let mods = Modifiers::default();
    view.handle_input(InputEvent::PointerDown {
        id: 0,
        kind: PointerKind::Mouse,
        pos: PointCss {
            x: 100.0,
            y: separator_y,
        },
        button: Button::Left,
        mods,
        time_ms: 0.0,
    });
    view.handle_input(InputEvent::PointerMove {
        id: 0,
        kind: PointerKind::Mouse,
        pos: PointCss { x: 100.0, y: 0.0 },
        mods,
        time_ms: 16.0,
    });
    view.handle_input(InputEvent::PointerUp {
        id: 0,
        kind: PointerKind::Mouse,
        pos: PointCss { x: 100.0, y: 0.0 },
        button: Button::Left,
        mods,
        time_ms: 32.0,
    });
    view.build_frame(0.0, &MonoMeasurer);
    let main_h = view.chart.pane_layout(main).ok_or("main")?.plot.h;
    let pane_h = view.chart.pane_layout(pane).ok_or("pane")?.plot.h;
    assert!(
        main_h >= 24.0 && pane_h >= 24.0,
        "drag below vendor minimum: main {main_h}, volume {pane_h}"
    );
    Ok(())
}

#[test]
fn ohlc_bars_mark_draws_a_native_ohlc_bar_series() -> TestResult {
    let mut view = ChartView::new()?;
    view.resize(320, 200, 1.0);
    let mut data = dataset();
    data.series[0].presentation.mark = vvv_core::MarkKind::OhlcBars;
    view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
    view.build_frame(0.0, &MonoMeasurer);
    assert!(has_draw(&view, SeriesKind::OhlcBar), "no OHLC-bar draw");
    assert!(!has_candle(&view), "candles stayed visible");
    assert!(
        has_draw(&view, SeriesKind::Volume),
        "volume is hidden under ohlc-bars"
    );
    assert!(view.ohlc_bar_series.is_some());

    // Switching back to candles removes the OHLC-bar series.
    data.series[0].presentation.mark = vvv_core::MarkKind::Candles;
    view.set_data_styled(&data, 1, 2, ChartStyle::default())?;
    assert!(view.ohlc_bar_series.is_none());
    assert!(has_candle_after(&mut view));
    Ok(())
}
