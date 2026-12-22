// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

use super::*;
use ferrochart_core::appearance::CrosshairStyle;
use ferrochart_core::frame::{DrawCmd, Frame, LayerId, LineInst};
use ferrochart_core::geom::PointCss;
use ferrochart_core::interaction::{CrosshairMode, Modifiers, PointerKind, WheelDelta};
use ferrochart_plot::AxisId;
use vvv_core::{
    Anchor, Annotation, AxisKind, AxisView, CursorIconMode, CursorLines, KeyKind, NamedSeries,
    OhlcBars, Point, Series, Viewport, YAxis,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn dataset(series: &Series) -> Dataset {
    Dataset::new("test", vec![NamedSeries::new("y", series.clone())])
}

fn ohlc_dataset() -> Dataset {
    let bars = OhlcBars {
        time: vec![0.0, 60.0, 120.0, 180.0, 240.0, 300.0],
        open: vec![100.0, 105.0, 108.0, 110.0, 115.0, 112.0],
        high: vec![110.0, 112.0, 115.0, 118.0, 120.0, 116.0],
        low: vec![95.0, 100.0, 104.0, 108.0, 110.0, 105.0],
        close: vec![105.0, 108.0, 110.0, 115.0, 112.0, 107.0],
        volume: Some(vec![1000.0, 1200.0, 900.0, 1500.0, 1100.0, 800.0]),
    };
    Dataset::new(
        "ohlc",
        vec![NamedSeries::new("ohlc", Series::with_ohlc(bars))],
    )
}

fn overlay_lines(frame: &Frame) -> Vec<LineInst> {
    frame.layers[LayerId::Overlay as usize]
        .cmds
        .iter()
        .flat_map(|cmd| match cmd {
            DrawCmd::Lines(span) => frame.pools.lines[span.range()].to_vec(),
            _ => Vec::new(),
        })
        .collect()
}

fn overlay_label_runs(frame: &Frame) -> usize {
    let color = crate::theme::GRUVBOX_DARK.crosshair_label_text;
    frame.layers[LayerId::Overlay as usize]
        .cmds
        .iter()
        .map(|cmd| match cmd {
            DrawCmd::Text(span) => frame.pools.text_runs[span.range()]
                .iter()
                .filter(|run| run.color == color)
                .count(),
            _ => 0,
        })
        .sum()
}

fn pointer_move_to(renderer: &mut ChartRenderer, pos: PointCss) {
    renderer.handle_input(InputEvent::PointerMove {
        id: 0,
        kind: PointerKind::Mouse,
        pos,
        mods: Modifiers::default(),
        time_ms: 0.0,
    });
}

/// GPU device creation is serialized: several headless `wgpu` contexts
/// created in parallel crash some drivers.
static GPU_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn gpu_lock() -> std::sync::MutexGuard<'static, ()> {
    GPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn sample_series() -> Series {
    let points = (0..64)
        .map(|i| Point {
            x: i as f64,
            y: (i as f64 * 0.2).sin(),
        })
        .collect();
    Series::new(points, AxisKind::ContinuousNumeric, KeyKind::Number)
}

/// A sorted 300k-point series with known spikes at both extremes.
fn large_series(count: usize) -> Series {
    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let mut y = (i as f64 * 0.37).sin() * 100.0;
        if i == count / 3 {
            y = 1000.0;
        } else if i == count / 2 {
            y = -1000.0;
        }
        points.push(Point { x: i as f64, y });
    }
    Series::new(points, AxisKind::ContinuousNumeric, KeyKind::Number)
}

fn large_view(count: usize) -> Viewport {
    Viewport {
        x_min: 0.0,
        x_max: (count - 1) as f64,
        y_min: -1100.0,
        y_max: 1100.0,
    }
}

const LARGE_WIDTH: u32 = 800;
const LARGE_HEIGHT: u32 = 400;
const LARGE_COUNT: usize = 300_000;

const FULL: Viewport = Viewport {
    x_min: 0.0,
    x_max: 63.0,
    y_min: -1.1,
    y_max: 1.1,
};

/// The per-axis view a full viewport maps to: X and the right axis are
/// manual, the left axis is automatic (the chart ignores it).
fn view_state(v: Viewport) -> ViewState {
    ViewState {
        x: AxisView::manual(v.x_min, v.x_max),
        left: AxisView::auto(),
        right: AxisView::manual(v.y_min, v.y_max),
    }
}

fn assert_frame(renderer: &ChartRenderer) -> TestResult {
    let (w, h) = renderer.dimensions().ok_or("no render target")?;
    assert_eq!((w, h), (320, 200));
    let rgba = renderer.rgba()?;
    assert_eq!(rgba.len(), (w * h * 4) as usize);
    assert!(
        rgba.chunks_exact(4).any(|pixel| pixel[3] != 0),
        "frame is fully transparent"
    );
    Ok(())
}

#[test]
fn lilex_covers_cyrillic() {
    let mut engine = TextEngine::new();
    let id = engine
        .add_font(crate::MONO_FONT.to_vec())
        .expect("Lilex parses");
    engine.set_default_font(id);
    // Font 0 requests resolve to Lilex, including Cyrillic and ASCII.
    assert!(engine.has_glyph(0, 'Ж'));
    assert!(engine.has_glyph(0, 'я'));
    assert_eq!(engine.glyph_key(0, 'A').map(|k| k.font), Some(id));
    // Glyphs Lilex lacks still come from the bundled font 0.
    assert_eq!(
        engine
            .glyph_key(0, ferrochart_text::MISSING_GLYPH)
            .map(|k| k.font),
        Some(0)
    );
}

#[test]
fn cpu_render_smoke() -> TestResult {
    let series = sample_series();
    let mut renderer = ChartRenderer::cpu();
    assert_eq!(renderer.backend(), Backend::Cpu);
    renderer.prepare_plot(&dataset(&series), 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.render_frame(0.0)?;
    assert_frame(&renderer)
}

#[test]
fn cpu_render_smoke_with_multiple_series() -> TestResult {
    let first = sample_series();
    let second = Series::new(
        first
            .points()
            .iter()
            .map(|point| Point {
                x: point.x,
                y: point.y * 0.5,
            })
            .collect(),
        AxisKind::ContinuousNumeric,
        KeyKind::Number,
    );
    let data = Dataset::new(
        "test",
        vec![NamedSeries::new("a", first), NamedSeries::new("b", second)],
    );
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_plot(&data, 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.render_frame(0.0)?;
    assert_frame(&renderer)
}

#[test]
fn switches_plot_and_chart() -> TestResult {
    let mut renderer = ChartRenderer::cpu();
    let line = dataset(&sample_series());
    renderer.prepare_plot(&line, 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.render_frame(0.0)?;
    assert_eq!(renderer.rgba()?.len(), 320 * 200 * 4);
    assert!(renderer.pane_layouts_css().is_empty());

    let bars = OhlcBars {
        time: vec![0.0, 60.0, 120.0, 180.0],
        open: vec![100.0, 105.0, 108.0, 110.0],
        high: vec![110.0, 112.0, 115.0, 118.0],
        low: vec![95.0, 100.0, 104.0, 108.0],
        close: vec![105.0, 108.0, 110.0, 115.0],
        volume: Some(vec![1000.0, 1200.0, 900.0, 1500.0]),
    };
    let ohlc = Dataset::new(
        "ohlc",
        vec![NamedSeries::new("ohlc", Series::with_ohlc(bars))],
    );
    renderer.prepare_chart(&ohlc, 2, 0, ChartStyle::default(), 320, 200, 1.0)?;
    renderer.apply_core_view_state(ViewState::default(), 2)?;
    renderer.render_frame(0.0)?;
    assert_eq!(renderer.rgba()?.len(), 320 * 200 * 4);
    assert_eq!(renderer.pane_layouts_css().len(), 1);

    renderer.prepare_plot(&line, 3, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 3)?;
    renderer.render_frame(0.0)?;
    assert_eq!(renderer.rgba()?.len(), 320 * 200 * 4);
    Ok(())
}

#[test]
fn empty_chart_renders() -> TestResult {
    let mut renderer = ChartRenderer::cpu();
    renderer.render_empty(64, 48)?;
    assert_eq!(renderer.dimensions(), Some((64, 48)));
    let rgba = renderer.rgba()?;
    assert_eq!(rgba.len(), 64 * 48 * 4);
    Ok(())
}

#[test]
fn automatic_backend_renders() -> TestResult {
    let _guard = gpu_lock();
    let series = sample_series();
    let mut renderer = ChartRenderer::new();
    renderer.prepare_plot(&dataset(&series), 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.render_frame(0.0)?;
    eprintln!("automatic renderer backend: {:?}", renderer.backend());
    assert_frame(&renderer)
}

#[test]
fn gpu_render_smoke_when_available() -> TestResult {
    let _guard = gpu_lock();
    let series = sample_series();
    let mut renderer = ChartRenderer::with_gpu(true);
    if renderer.backend() != Backend::Wgpu {
        return Ok(());
    }
    renderer.prepare_plot(&dataset(&series), 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.render_frame(0.0)?;
    assert_frame(&renderer)
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn shared_gpu_renders_two_renderers() -> TestResult {
    let _guard = gpu_lock();
    let Ok(ctx) = GpuContext::headless() else {
        return Ok(());
    };
    let gpu = ChartGpu::new(ctx.instance, ctx.adapter, ctx.device, ctx.queue);
    let data = dataset(&sample_series());
    let mut first = gpu.renderer();
    let mut second = gpu.renderer();
    assert_eq!(first.backend(), Backend::Wgpu);
    assert_eq!(second.backend(), Backend::Wgpu);
    for renderer in [&mut first, &mut second] {
        renderer.prepare_plot(&data, 1, 0, ChartStyle::default(), 320, 200)?;
        renderer.apply_core_view_state(view_state(FULL), 1)?;
        renderer.render_frame(0.0)?;
    }
    assert_frame(&first)?;
    assert_frame(&second)?;
    Ok(())
}

#[test]
fn render_plot_after_empty_and_viewport_change() -> TestResult {
    let series = sample_series();
    let mut renderer = ChartRenderer::cpu();

    renderer.render_empty(320, 200)?;
    let empty = renderer.rgba()?;

    renderer.prepare_plot(&dataset(&series), 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.render_frame(0.0)?;
    let full = renderer.rgba()?;
    assert_ne!(empty, full, "series replayed the cached empty frame");

    let zoomed = Viewport {
        x_min: 10.0,
        x_max: 30.0,
        ..FULL
    };
    // Same data revision: only the view moves.
    renderer.apply_core_view_state(view_state(zoomed), 2)?;
    renderer.render_frame(16.0)?;
    assert_ne!(full, renderer.rgba()?, "viewport replayed the cached frame");
    Ok(())
}

#[test]
fn annotations_render_rules() -> TestResult {
    let series = sample_series();
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_plot(&dataset(&series), 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.apply_annotations(&[], 0, 1)?;
    renderer.render_frame(0.0)?;
    let plain = renderer.rgba()?;

    let annotations = [Annotation::VerticalLine {
        x: Anchor::Continuous(32.0),
        label: Some("mid".to_string()),
    }];
    renderer.apply_annotations(&annotations, 1, 1)?;
    renderer.render_frame(16.0)?;
    assert_ne!(plain, renderer.rgba()?);
    Ok(())
}

#[test]
fn large_series_decimates_to_pixel_columns() -> TestResult {
    let series = large_series(LARGE_COUNT);
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_plot(
        &dataset(&series),
        1,
        0,
        ChartStyle::default(),
        LARGE_WIDTH,
        LARGE_HEIGHT,
    )?;
    renderer.apply_core_view_state(view_state(large_view(LARGE_COUNT)), 1)?;
    renderer.render_frame(0.0)?;

    let plot = renderer.plot.plot();
    let frame = plot.frame();
    let span = frame.layers[LayerId::Main as usize]
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Polyline { points, .. } => Some(*points),
            _ => None,
        })
        .max_by_key(|span| span.len)
        .ok_or("no series polyline")?;

    assert!(
        (span.len as usize) <= 4 * LARGE_WIDTH as usize + 8,
        "decimation did not bound the vertices: {}",
        span.len
    );
    assert!((span.len as usize) < LARGE_COUNT / 10);

    let points = &frame.pools.points[span.range()];
    let top = points
        .iter()
        .map(|point| point.y)
        .fold(f32::INFINITY, f32::min);
    let bottom = points
        .iter()
        .map(|point| point.y)
        .fold(f32::NEG_INFINITY, f32::max);
    let layout = plot.layout().plot;
    let (view_min, view_max) = plot.view(AxisId::Right);
    let to_px =
        |value: f64| layout.y + ((view_max - value) / (view_max - view_min)) as f32 * layout.h;
    assert!(
        (top - to_px(1000.0)).abs() <= 1.0,
        "top extreme was decimated away"
    );
    assert!(
        (bottom - to_px(-1000.0)).abs() <= 1.0,
        "bottom extreme was decimated away"
    );
    Ok(())
}

#[test]
fn large_series_pan_zoom_smoke() -> TestResult {
    let series = large_series(LARGE_COUNT);
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_plot(
        &dataset(&series),
        1,
        0,
        ChartStyle::default(),
        LARGE_WIDTH,
        LARGE_HEIGHT,
    )?;
    renderer.apply_core_view_state(view_state(large_view(LARGE_COUNT)), 1)?;
    renderer.render_frame(0.0)?;

    let full = large_view(LARGE_COUNT);
    let center = (full.x_min + full.x_max) * 0.5;
    let started = std::time::Instant::now();
    let frames = 24_u64;
    for revision in 2..=frames {
        let factor = 1.0 - (revision - 1) as f64 * 0.03;
        let half = (full.x_max - full.x_min) * factor * 0.5;
        renderer.apply_core_view_state(
            view_state(Viewport {
                x_min: center - half,
                x_max: center + half,
                ..full
            }),
            revision,
        )?;
        // Data were installed once; this must not rebuild MarkData.
        renderer.prepare_plot(
            &dataset(&series),
            1,
            0,
            ChartStyle::default(),
            LARGE_WIDTH,
            LARGE_HEIGHT,
        )?;
        renderer.render_frame(revision as f64 * 16.0)?;
    }
    assert_eq!(renderer.plot.data_revision(), Some(1));
    eprintln!(
        "large-series pan/zoom: {frames} frames in {:?}",
        started.elapsed()
    );
    Ok(())
}

#[test]
fn large_series_gpu_smoke_when_available() -> TestResult {
    let _guard = gpu_lock();
    let series = large_series(LARGE_COUNT);
    let mut renderer = ChartRenderer::with_gpu(true);
    if renderer.backend() != Backend::Wgpu {
        return Ok(());
    }
    renderer.prepare_plot(
        &dataset(&series),
        1,
        0,
        ChartStyle::default(),
        LARGE_WIDTH,
        LARGE_HEIGHT,
    )?;
    renderer.apply_core_view_state(view_state(large_view(LARGE_COUNT)), 1)?;
    renderer.render_frame(0.0)?;
    assert!(renderer.dimensions().is_some());
    Ok(())
}

#[test]
fn timestamp_series_renders() -> TestResult {
    let start = 1_704_153_600.0;
    let points = (0..32)
        .map(|i| Point {
            x: start + f64::from(i) * 86_400.0,
            y: (f64::from(i) * 0.3).cos(),
        })
        .collect();
    let series = Series::new(points, AxisKind::ContinuousDateTime, KeyKind::Timestamp);
    let viewport = Viewport {
        x_min: start,
        x_max: start + 31.0 * 86_400.0,
        y_min: -1.1,
        y_max: 1.1,
    };
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_plot(&dataset(&series), 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(viewport), 1)?;
    renderer.render_frame(0.0)?;
    assert_frame(&renderer)
}

#[test]
fn wheel_input_zooms_the_live_view() -> TestResult {
    let series = sample_series();
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_plot(&dataset(&series), 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.apply_core_view_state(view_state(FULL), 1)?;
    renderer.render_frame(0.0)?;

    let result = renderer.handle_input(InputEvent::Wheel {
        pos: PointCss { x: 160.0, y: 100.0 },
        delta: WheelDelta::Lines { x: 0.0, y: -1.0 },
        mods: Modifiers::default(),
    });
    assert!(result.consumed);

    renderer.render_frame(16.0)?;
    let live = renderer
        .take_engine_view_state()
        .ok_or("view did not change")?;
    assert!(live.x.max - live.x.min < FULL.x_max - FULL.x_min);
    Ok(())
}

#[test]
fn chart_annotations_render() -> TestResult {
    let bars = OhlcBars {
        time: vec![0.0, 60.0, 120.0, 180.0, 240.0, 300.0],
        open: vec![100.0, 105.0, 108.0, 110.0, 115.0, 112.0],
        high: vec![110.0, 112.0, 115.0, 118.0, 120.0, 116.0],
        low: vec![95.0, 100.0, 104.0, 108.0, 110.0, 105.0],
        close: vec![105.0, 108.0, 110.0, 115.0, 112.0, 107.0],
        volume: Some(vec![1000.0, 1200.0, 900.0, 1500.0, 1100.0, 800.0]),
    };
    let ohlc = Dataset::new(
        "ohlc",
        vec![NamedSeries::new("ohlc", Series::with_ohlc(bars))],
    );
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_chart(&ohlc, 1, 0, ChartStyle::default(), 320, 200, 1.0)?;
    let view = Viewport {
        x_min: 0.0,
        x_max: 300.0,
        y_min: 90.0,
        y_max: 130.0,
    };
    renderer.apply_core_view_state(view_state(view), 1)?;
    let annotations = [
        Annotation::VerticalLine {
            x: Anchor::Timestamp(60),
            label: Some("v".to_string()),
        },
        Annotation::HorizontalLine {
            y: 110.0,
            axis: YAxis::Right,
            label: Some("h".to_string()),
            pane: None,
        },
        Annotation::Zone {
            x1: Anchor::Timestamp(0),
            x2: Anchor::Timestamp(120),
            label: Some("z".to_string()),
        },
    ];
    renderer.apply_annotations(&annotations, 1, 1)?;
    renderer.render_frame(0.0)?;
    assert_frame(&renderer)
}

#[test]
fn renderer_cursor_settings_apply_without_recreating_the_plot() -> TestResult {
    let mut renderer = ChartRenderer::cpu();
    let plot = renderer.plot.plot();
    assert_eq!(plot.crosshair_mode(), CrosshairMode::Hidden);
    assert_eq!(
        plot.crosshair_style(),
        CrosshairStyle {
            vertical: false,
            horizontal: false,
            labels: false,
            dot: None,
        }
    );
    assert!(plot.cursor_crosshair());
    assert!((plot.cursor_radius() - 12.0).abs() < f32::EPSILON);
    assert!(plot.hover_highlight());

    let line = dataset(&sample_series());
    renderer.prepare_plot(&line, 1, 0, ChartStyle::default(), 320, 200)?;
    let settings = CursorSettings {
        lines: CursorLines::Horizontal,
        labels: false,
        highlight: false,
        icon: CursorIconMode::Arrow,
        magnet: true,
        magnet_radius: 20.0,
    };
    renderer.set_cursor_settings(settings);
    let plot = renderer.plot.plot();
    assert_eq!(plot.crosshair_mode(), CrosshairMode::Magnet);
    assert_eq!(
        plot.crosshair_style(),
        CrosshairStyle {
            vertical: false,
            horizontal: true,
            labels: false,
            dot: None,
        }
    );
    assert!(!plot.hover_highlight());
    assert!(!plot.cursor_crosshair());
    assert!((plot.cursor_radius() - 20.0).abs() < f32::EPSILON);
    assert_eq!(renderer.cursor_settings, settings);
    assert_eq!(renderer.plot.data_revision(), Some(1));
    Ok(())
}

#[test]
fn renderer_cursor_settings_survive_engine_switches() -> TestResult {
    let line = dataset(&sample_series());
    let ohlc = ohlc_dataset();
    let mut renderer = ChartRenderer::cpu();
    let settings = CursorSettings {
        lines: CursorLines::Horizontal,
        labels: true,
        highlight: false,
        icon: CursorIconMode::Arrow,
        magnet: true,
        magnet_radius: 20.0,
    };
    renderer.set_cursor_settings(settings);

    renderer.prepare_plot(&line, 1, 0, ChartStyle::default(), 320, 200)?;
    renderer.render_frame(0.0)?;
    let plot = renderer.plot.plot();
    assert_eq!(plot.crosshair_mode(), CrosshairMode::Magnet);
    assert_eq!(
        plot.crosshair_style(),
        CrosshairStyle {
            vertical: false,
            horizontal: true,
            labels: true,
            dot: None,
        }
    );
    assert!(!plot.hover_highlight());
    assert!(!plot.cursor_crosshair());
    assert!((plot.cursor_radius() - 20.0).abs() < f32::EPSILON);

    renderer.prepare_chart(&ohlc, 2, 0, ChartStyle::default(), 320, 200, 1.0)?;
    renderer.render_frame(0.0)?;
    let rect = renderer
        .chart
        .as_ref()
        .ok_or("no chart engine")?
        .pane_layouts_css()
        .into_iter()
        .next()
        .ok_or("no chart pane")?
        .1;
    pointer_move_to(
        &mut renderer,
        PointCss {
            x: rect.x + rect.width * 0.5,
            y: rect.y + rect.height * 0.5,
        },
    );
    renderer.render_frame(16.0)?;
    let frame = renderer.chart.as_ref().ok_or("no chart engine")?.frame();
    assert_eq!(
        overlay_lines(frame).len(),
        1,
        "stored cursor lines were not applied to the chart"
    );
    assert!(
        overlay_label_runs(frame) > 0,
        "stored cursor labels were not applied to the chart"
    );
    assert_eq!(renderer.cursor_settings, settings);

    renderer.prepare_plot(&line, 3, 0, ChartStyle::default(), 320, 200)?;
    let plot = renderer.plot.plot();
    assert_eq!(plot.crosshair_mode(), CrosshairMode::Magnet);
    assert_eq!(
        plot.crosshair_style(),
        CrosshairStyle {
            vertical: false,
            horizontal: true,
            labels: true,
            dot: None,
        }
    );
    assert!(!plot.hover_highlight());
    assert!(!plot.cursor_crosshair());
    assert!((plot.cursor_radius() - 20.0).abs() < f32::EPSILON);
    Ok(())
}

#[test]
fn renderer_cursor_settings_update_the_active_chart() -> TestResult {
    let ohlc = ohlc_dataset();
    let mut renderer = ChartRenderer::cpu();
    renderer.prepare_chart(&ohlc, 1, 0, ChartStyle::default(), 320, 200, 1.0)?;
    renderer.render_frame(0.0)?;
    let rect = renderer
        .chart
        .as_ref()
        .ok_or("no chart engine")?
        .pane_layouts_css()
        .into_iter()
        .next()
        .ok_or("no chart pane")?
        .1;
    pointer_move_to(
        &mut renderer,
        PointCss {
            x: rect.x + rect.width * 0.5,
            y: rect.y + rect.height * 0.5,
        },
    );
    renderer.render_frame(16.0)?;
    assert!(overlay_lines(renderer.chart.as_ref().ok_or("no chart engine")?.frame()).is_empty());

    renderer.set_cursor_settings(CursorSettings {
        lines: CursorLines::Cross,
        labels: false,
        highlight: true,
        icon: CursorIconMode::Cross,
        magnet: true,
        magnet_radius: 12.0,
    });
    renderer.render_frame(32.0)?;
    let lines = overlay_lines(renderer.chart.as_ref().ok_or("no chart engine")?.frame());
    assert_eq!(lines.len(), 2);
    Ok(())
}
