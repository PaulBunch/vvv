// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart-panel tests: rendering paths, texture invalidation and repaint.

use eframe::egui;

use ferrochart_core::interaction::CursorIcon;
use vvv_chart::theme::GRUVBOX_DARK;
use vvv_chart::{Backend, ChartRenderer};
use vvv_core::{CoreState, CursorIconMode, CursorLines, CursorSettings};

use crate::app::ViewSurface;
use crate::app::input::apply_line;
use crate::app::render::{RenderState, view_rects};
use crate::paint::ChartBlit;

use super::support::{
    chart_screen_rect, open_series_fixture, quote, render_core, run_chart_frame, test_app,
    view_pixels,
};

#[test]
fn ohlc_dataset_renders_candles_and_volume() -> Result<(), String> {
    let mut core = CoreState::new();
    let mut status = String::new();
    let path = format!(
        "{}/../vvv-core/tests/fixtures/ohlc.csv",
        env!("CARGO_MANIFEST_DIR")
    );
    apply_line(
        &mut core,
        &mut status,
        &format!(
            "open {} ohlc=open,high,low,close volume=volume",
            quote(&path)
        ),
    );
    assert!(core.data().is_some_and(|data| data.has_bars()));

    let mut renderer = ChartRenderer::cpu();
    let rgba = render_core(&core, &mut renderer)?;
    assert_eq!(rgba.len(), 320 * 200 * 4);
    Ok(())
}

#[test]
fn gui_reports_pane_area_height_and_clamps_view_style_height() {
    let mut app = test_app();
    let path = format!(
        "{}/../vvv-core/tests/fixtures/ohlc.csv",
        env!("CARGO_MANIFEST_DIR")
    );
    app.run_line(&format!(
        "open {} ohlc=open,high,low,close volume=volume",
        quote(&path)
    ));
    app.run_line("series-style volume=pane");
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| app.chart_panel(ui));
    output.textures_delta.clear();
    let view = app.core.focus_path().view.expect("view");
    assert!(
        app.core
            .view_pane_area_height_css(view)
            .is_some_and(|height| height > 0.0),
        "pane area height was not reported"
    );
    let primary = app
        .core
        .view_primary_pane_area_height_css(view)
        .expect("primary pane height was not reported");
    assert!(primary > 0.0, "primary pane height {primary}");
    app.run_line("view-style pane=2 ratio=0.999");
    assert!(
        app.status.contains("minimum pane height 24 px"),
        "{}",
        app.status
    );
    let height = app
        .core
        .view_pane_style_for(view, vvv_core::VOLUME_PANE)
        .height;
    assert!(height > 0.0 && height < 0.999, "height {height}");
    app.run_line("view-style overlay-ratio=0.001");
    assert!(
        app.status.contains("minimum overlay height 24 px"),
        "{}",
        app.status
    );
    assert!(app.status.contains("requested 0.001"), "{}", app.status);
    let overlay = app.core.chart_style().overlay_height;
    assert!(
        overlay >= 24.0 / primary - 1e-6,
        "overlay {overlay} with primary {primary}"
    );
}

#[test]
fn gui_reports_layout_area_and_clamps_layout_ratio() {
    let mut app = test_app();
    app.run_line("view-add");
    app.run_line("view-add split=right");
    let first = app.core.view_ids().next().expect("first view");
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| app.chart_panel(ui));
    output.textures_delta.clear();
    let (width, _) = app.core.layout_area_css().expect("layout area");
    assert!(width > 0.0, "layout area width {width}");

    app.run_line(&format!("layout view={} ratio=0.01", first.get()));
    assert!(app.status.contains("requested 0.01"), "{}", app.status);
    assert!(
        app.status.contains("minimum view width 96 px"),
        "{}",
        app.status
    );
    let ratio = app.core.view_ratio_for(first).expect("ratio");
    let available = width - vvv_core::VIEW_SEPARATOR_CSS;
    assert!(
        ratio * available >= vvv_core::MIN_VIEW_WIDTH_CSS - 0.5,
        "ratio {ratio} left {} px",
        ratio * available
    );
}

#[test]
fn pointer_hover_and_wheel_do_not_change_the_focus_path() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let path = app.core.focus_snapshot();
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        events: vec![
            egui::Event::PointerMoved(egui::pos2(400.0, 300.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| app.chart_panel(ui));
    output.textures_delta.clear();
    assert_eq!(app.core.focus_snapshot(), path);
}

#[test]
fn chart_grid_command_redraws_without_a_new_dataset() -> Result<(), String> {
    let mut core = CoreState::new();
    let mut status = String::new();
    open_series_fixture(&mut core, &mut status);
    let data_generation = core.data_generation();
    let mut renderer = ChartRenderer::cpu();
    let before = render_core(&core, &mut renderer)?;

    apply_line(&mut core, &mut status, "view-style grid=false");
    assert_eq!(core.chart_style().x.grid, Some(false));
    assert_eq!(core.chart_style().left.grid, Some(false));
    assert_eq!(core.chart_style().right.grid, Some(false));
    assert_eq!(
        core.data_generation(),
        data_generation,
        "a chart command must not reload the dataset"
    );

    let after = render_core(&core, &mut renderer)?;
    assert_ne!(before, after, "grid=false must change the rendered frame");
    Ok(())
}

#[test]
fn chart_axes_x_grid_command_redraws_without_a_new_dataset() -> Result<(), String> {
    let mut core = CoreState::new();
    let mut status = String::new();
    open_series_fixture(&mut core, &mut status);
    let data_generation = core.data_generation();
    let mut renderer = ChartRenderer::cpu();
    let before = render_core(&core, &mut renderer)?;

    apply_line(&mut core, &mut status, "view-style axes=x grid=false");
    assert_eq!(core.chart_style().x.grid, Some(false));
    assert_eq!(core.chart_style().right.grid, None);
    assert_eq!(core.data_generation(), data_generation);

    let after = render_core(&core, &mut renderer)?;
    assert_ne!(
        before, after,
        "axes=x grid=false must change the rendered frame"
    );
    Ok(())
}

#[test]
fn chart_series_command_reaches_mark_options() -> Result<(), String> {
    let mut core = CoreState::new();
    let mut status = String::new();
    open_series_fixture(&mut core, &mut status);
    let data_generation = core.data_generation();
    let mut renderer = ChartRenderer::cpu();
    let before = render_core(&core, &mut renderer)?;

    apply_line(&mut core, &mut status, "series-style series=y mark=scatter");
    assert_eq!(core.data_generation(), data_generation);
    assert_eq!(
        core.data()
            .and_then(|data| data.series.first())
            .map(|series| series.presentation.mark),
        Some(vvv_core::MarkKind::Scatter)
    );

    let after = render_core(&core, &mut renderer)?;
    assert_ne!(before, after, "mark=scatter must reach mark options");
    Ok(())
}

#[test]
fn pin_command_reaches_the_renderer() -> Result<(), String> {
    let mut core = CoreState::new();
    let mut status = String::new();
    open_series_fixture(&mut core, &mut status);
    let mut renderer = ChartRenderer::cpu();
    render_core(&core, &mut renderer)?;
    assert!(renderer.y_auto(), "open leaves the right axis automatic");

    let before = core.axis_view(vvv_core::ViewAxis::Right);
    apply_line(&mut core, &mut status, "pin axis=right");
    let after = core.axis_view(vvv_core::ViewAxis::Right);
    assert_eq!(after.mode, vvv_core::ViewMode::Manual);
    assert_eq!((after.min, after.max), (before.min, before.max));

    // Manual mode keeps the current range, so the pixels may match the
    // auto fit; the plot's mode flag is the observable that changed.
    render_core(&core, &mut renderer)?;
    assert!(!renderer.y_auto(), "manual right axis must reach the plot");
    Ok(())
}

#[test]
fn gpu_path_paints_through_callback() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = ChartRenderer::new();
    if renderer.backend() != Backend::Wgpu {
        return Ok(());
    }
    let Some(device) = renderer.device().cloned() else {
        return Ok(());
    };
    let blit = ChartBlit::new(&device, eframe::egui_wgpu::wgpu::TextureFormat::Bgra8Unorm);
    let mut app = test_app();
    app.gpu_blit = Some(blit);

    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    app.core
        .execute(&format!("open {} x=x y=y", quote(&path)))?;
    let view = app.core.focus_path().view.expect("view");
    app.surfaces.insert(view, ViewSurface::new(renderer));

    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| app.chart_panel(ui));
    output.textures_delta.clear();

    assert!(
        app.surfaces
            .get(&view)
            .is_some_and(|surface| surface.texture.is_none()),
        "GPU path uploaded an egui texture"
    );
    let painted = output
        .shapes
        .iter()
        .any(|clipped| matches!(&clipped.shape, egui::Shape::Callback(_)));
    assert!(painted, "GPU path did not add a paint callback");
    Ok(())
}

#[test]
fn render_state_invalidates_on_size_or_generation() {
    let base = RenderState {
        width: 100,
        height: 50,
        generation: 1,
        data_generation: 0,
        presentation_revision: 0,
        viewport_revision: 0,
        annotations_generation: 0,
    };
    assert_eq!(
        Some(base),
        Some(RenderState {
            width: 100,
            height: 50,
            ..base
        })
    );
    assert_ne!(
        Some(base),
        Some(RenderState {
            width: 101,
            height: 50,
            ..base
        })
    );
    assert_ne!(
        Some(base),
        Some(RenderState {
            generation: 2,
            ..base
        })
    );
}

#[test]
fn generation_changes_on_open_and_viewport() {
    let mut core = CoreState::new();
    let initial = core.generation();
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));

    assert!(
        core.execute(&format!("open {} x=x y=y", quote(&path)))
            .is_ok()
    );
    let opened = core.generation();
    assert!(opened > initial);

    assert!(core.execute("zoom 1.5").is_ok());
    assert!(core.generation() > opened);
}

#[test]
fn chart_panel_redraws_after_open() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    let raw_input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..egui::RawInput::default()
    };

    // First frame: no dataset, so the chart is empty.
    let mut first = ctx.run_ui(raw_input(), |ui| {
        let ctx = ui.ctx().clone();
        app.handle_chart_input(&ctx);
        app.bottom_panel(ui, &ctx);
        app.chart_panel(ui);
    });
    first.textures_delta.clear();
    assert!(
        app.empty
            .as_ref()
            .and_then(|surface| surface.texture.as_ref())
            .is_some(),
        "empty chart texture missing"
    );

    // `:open` in the command bar, then the next frame must show the series.
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    assert!(
        app.core
            .execute(&format!("open {} x=x y=y", quote(&path)))
            .is_ok()
    );
    let mut second = ctx.run_ui(raw_input(), |ui| {
        let ctx = ui.ctx().clone();
        app.handle_chart_input(&ctx);
        app.bottom_panel(ui, &ctx);
        app.chart_panel(ui);
    });

    let view = app.core.focus_path().view.expect("view");
    let texture = app
        .surfaces
        .get(&view)
        .and_then(|surface| surface.texture.as_ref())
        .expect("chart texture");
    let deltas = second
        .textures_delta
        .set
        .get(&texture.id())
        .expect("texture upload");
    let image = deltas.last().expect("image delta");
    assert!(
        image.image.size()[0] > 100 && image.image.size()[1] > 100,
        "chart texture is too small: {:?}",
        image.image.size()
    );
    let egui::ImageData::Color(color) = &image.image;
    // The first series colour changed with the palette; detect it instead
    // of a hard-coded hue so the test follows the theme.
    let line = GRUVBOX_DARK.series[0];
    let near = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs() < 40;
    let series = color
        .pixels
        .iter()
        .filter(|p| near(p.r(), line.r) && near(p.g(), line.g) && near(p.b(), line.b))
        .count();
    assert!(series > 0, "chart texture has no series pixels");

    let painted = second.shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Mesh(mesh)
            if mesh.texture_id == texture.id() && mesh.vertices.len() == 4)
    });
    assert!(painted, "chart texture is not painted");
    second.textures_delta.clear();
}

#[test]
fn cursor_defaults_to_off_and_follow_repaints_with_crosshair() -> Result<(), String> {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let view = app.core.focus_path().view.ok_or("focus view")?;
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);

    run_chart_frame(&mut app, &ctx, Vec::new());
    run_chart_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0))],
    );
    let off_default = view_pixels(&app, view)?;
    let defaults = app.core.view_cursor_settings_for(view);
    assert_eq!(defaults, CursorSettings::default());
    assert_eq!(defaults.lines, CursorLines::Off);
    assert!(!defaults.labels);
    assert!(defaults.highlight);
    assert_eq!(defaults.icon, CursorIconMode::Cross);
    assert_eq!(
        app.surfaces.get(&view).map(|surface| surface.cursor),
        Some(CursorIcon::Crosshair),
        "default mouse icon is the crosshair"
    );

    app.run_line("cursor lines=cross labels=true magnet=false");
    assert!(app.status.starts_with("cursor:"), "{}", app.status);
    run_chart_frame(&mut app, &ctx, Vec::new());
    let follow = view_pixels(&app, view)?;
    assert_ne!(
        follow, off_default,
        "follow cursor did not reach the renderer"
    );

    app.run_line("cursor lines=off labels=false");
    run_chart_frame(&mut app, &ctx, Vec::new());
    let off = view_pixels(&app, view)?;
    assert_eq!(off, off_default, "default cursor must match explicit off");
    Ok(())
}

#[test]
fn cursor_arrow_icon_replaces_the_default_crosshair_cursor() -> Result<(), String> {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let view = app.core.focus_path().view.ok_or("focus view")?;
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let pointer = egui::pos2(400.0, 300.0);
    run_chart_frame(&mut app, &ctx, Vec::new());
    run_chart_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pointer)]);
    assert_eq!(
        app.surfaces.get(&view).map(|surface| surface.cursor),
        Some(CursorIcon::Crosshair)
    );

    app.run_line("cursor icon=arrow");
    assert_eq!(
        app.core.view_cursor_settings_for(view).icon,
        CursorIconMode::Arrow
    );
    run_chart_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pointer)]);
    assert_eq!(
        app.surfaces.get(&view).map(|surface| surface.cursor),
        Some(CursorIcon::Default),
        "arrow icon must replace the default crosshair cursor"
    );
    Ok(())
}

#[test]
fn cursor_settings_apply_to_the_explicit_view_without_moving_focus() -> Result<(), String> {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    apply_line(&mut app.core, &mut app.status, "layout split=right");
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    apply_line(
        &mut app.core,
        &mut app.status,
        &format!("open {} x=x y=y place=new", quote(&path)),
    );
    let views: Vec<_> = app.core.view_ids().collect();
    assert_eq!(views.len(), 2);
    let (left, right) = (views[0], views[1]);
    assert_eq!(app.core.focus_path().view, Some(right));

    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let rects = view_rects(&app.core, chart_screen_rect());
    let left_center = rects[0].1.center();
    run_chart_frame(&mut app, &ctx, Vec::new());
    run_chart_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(left_center)]);
    let left_off = view_pixels(&app, left)?;
    let right_off = view_pixels(&app, right)?;

    let focus = app.core.focus_path().clone();
    app.run_line(&format!(
        "cursor lines=cross labels=true highlight=false view={}",
        left.get()
    ));
    assert!(app.status.starts_with("cursor:"), "{}", app.status);
    assert_eq!(
        app.core.focus_path(),
        &focus,
        "view= targeting must not move focus"
    );
    let left_settings = app.core.view_cursor_settings_for(left);
    assert_eq!(left_settings.lines, CursorLines::Cross);
    assert!(left_settings.labels);
    assert!(!left_settings.highlight);
    assert_eq!(
        app.core.view_cursor_settings_for(right),
        CursorSettings::default()
    );

    run_chart_frame(&mut app, &ctx, Vec::new());
    let left_follow = view_pixels(&app, left)?;
    let right_after = view_pixels(&app, right)?;
    assert_ne!(
        left_follow, left_off,
        "the explicit view did not receive cursor settings"
    );
    assert_eq!(
        right_after, right_off,
        "the other view must keep its default cursor"
    );
    Ok(())
}

#[test]
fn modal_prompt_redraws_without_the_crosshair() -> Result<(), String> {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let view = app.core.focus_path().view.ok_or("focus view")?;
    app.run_line("cursor lines=cross labels=true highlight=false");
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);

    let pointer = egui::pos2(400.0, 300.0);
    run_chart_frame(&mut app, &ctx, Vec::new());
    run_chart_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pointer)]);
    let with_crosshair = view_pixels(&app, view)?;
    assert!(
        app.surfaces
            .get(&view)
            .is_some_and(|surface| surface.pointer_inside)
    );

    app.prompt.activate();
    run_chart_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pointer)]);
    let without_crosshair = view_pixels(&app, view)?;
    assert!(
        app.surfaces
            .get(&view)
            .is_some_and(|surface| !surface.pointer_inside)
    );
    assert_ne!(
        with_crosshair, without_crosshair,
        "opening the prompt did not clear and redraw the crosshair"
    );
    Ok(())
}
