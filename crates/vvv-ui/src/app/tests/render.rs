// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart-panel tests: rendering paths, texture invalidation and repaint.

use eframe::egui;

use ferrochart_core::interaction::CursorIcon;

use vvv_chart::theme::GRUVBOX_DARK;
use vvv_chart::{Backend, ChartRenderer};
use vvv_core::CoreState;

use crate::app::VvvApp;
use crate::app::input::apply_line;
use crate::app::render::RenderState;
use crate::paint::ChartBlit;
use crate::prompt::CommandPrompt;
use crate::table::{TableFilter, TableState};

use super::support::{open_series_fixture, quote, render_core, test_app};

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

    apply_line(&mut core, &mut status, "chart grid=false");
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

    apply_line(&mut core, &mut status, "chart axes=x grid=false");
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

    apply_line(&mut core, &mut status, "chart series=y mark=scatter");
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

    let mut removed = CoreState::new();
    let error = removed
        .execute("range-mode axis=right mode=manual")
        .expect_err("range-mode is removed");
    assert!(error.to_string().contains("unknown command"), "{error}");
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
    let mut app = VvvApp {
        core: CoreState::new(),
        prompt: CommandPrompt::new(),
        status: String::new(),
        renderer,
        gpu_blit: Some(blit),
        texture: None,
        rendered: None,
        quit_requested: false,
        chart_capture: false,
        chart_pointer_inside: false,
        chart_cursor: CursorIcon::Default,
        table_filter: TableFilter::default(),
        table_state: TableState::default(),
        table_was_open: false,
    };

    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    app.core
        .execute(&format!("open {} x=x y=y", quote(&path)))?;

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

    assert!(app.texture.is_none(), "GPU path uploaded an egui texture");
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
    };
    assert_eq!(
        Some(base),
        Some(RenderState {
            width: 100,
            height: 50,
            generation: 1,
        })
    );
    assert_ne!(
        Some(base),
        Some(RenderState {
            width: 101,
            height: 50,
            generation: 1,
        })
    );
    assert_ne!(
        Some(base),
        Some(RenderState {
            width: 100,
            height: 50,
            generation: 2,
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
    let mut app = VvvApp {
        core: CoreState::new(),
        prompt: CommandPrompt::new(),
        status: String::new(),
        renderer: ChartRenderer::cpu(),
        gpu_blit: None,
        texture: None,
        rendered: None,
        quit_requested: false,
        chart_capture: false,
        chart_pointer_inside: false,
        chart_cursor: CursorIcon::Default,
        table_filter: TableFilter::default(),
        table_state: TableState::default(),
        table_was_open: false,
    };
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
    assert!(app.texture.is_some(), "empty chart texture missing");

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

    let texture = app.texture.as_ref().expect("chart texture");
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
