// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Render backend selection and the `egui` integration boundary.
//!
//! Frames come from [`Plot::build_frame`] and are drawn either by `wgpu` into
//! an offscreen `Rgba8Unorm` texture or, when no GPU adapter or device is
//! available (or on the web, where device creation is async), by `tiny-skia`
//! into a CPU pixmap.
//!
//! `egui` contract:
//!
//! - GPU: build the renderer on the eframe/`egui_wgpu` device and bind
//!   [`WgpuRenderer::offscreen_view`] in an `egui_wgpu::CallbackTrait`
//!   (`PaintCallback`), or upload [`ChartRenderer::rgba`] as a texture. A
//!   headless device (the default here, for smoke tests and CLI) cannot share
//!   textures with eframe's device, so the texture upload also works there.
//! - CPU: upload [`ChartRenderer::rgba`], which is premultiplied RGBA8, the
//!   layout `egui::ColorImage` expects.
//!
//! Both backends produce the same premultiplied RGBA8 bytes for the same
//! frame.

use std::fmt;

use ferrochart_core::chart::ChartDataView;
use ferrochart_core::geom::PointCss;
use ferrochart_core::interaction::{InputEvent, InputResult};
use ferrochart_core::render::{RenderError, Renderer};
use ferrochart_core::text::TextMeasurer;
use ferrochart_plot::Plot;
use ferrochart_render_cpu::CpuRenderer;
use ferrochart_render_wgpu::{GpuContext, SharedResources, WgpuRenderer};
use ferrochart_text::TextEngine;
use vvv_core::{
    Annotation, ChartStyle, CursorSettings, Dataset, LayoutRect, PaneId as CorePaneId, PaneStyle,
    PaneViewState, ViewState,
};

use crate::{ChartView, PlotView};

/// Which engine the renderer draws this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Plot,
    Chart,
}

/// Which renderer a [`ChartRenderer`] chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Wgpu,
    Cpu,
}

#[derive(Debug)]
enum BackendImpl {
    Wgpu(Box<WgpuRenderer>),
    Cpu(Box<CpuRenderer>),
}

/// Shared offscreen `wgpu` resources for several [`ChartRenderer`]s.
///
/// Each renderer keeps its own offscreen target and layer caches; the
/// pipelines and glyph atlases are shared, so a multi-view host creates one
/// [`ChartGpu`] and a renderer per view.
#[derive(Debug)]
pub struct ChartGpu {
    ctx: GpuContext,
    shared: SharedResources,
}

impl ChartGpu {
    /// Builds shared offscreen resources from the host's `wgpu` objects.
    #[must_use]
    pub fn new(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Self {
        let ctx = GpuContext {
            instance,
            adapter,
            device,
            queue,
        };
        let shared = SharedResources::offscreen(&ctx);
        Self { ctx, shared }
    }

    /// The shared `wgpu` device.
    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.ctx.device
    }

    /// A renderer with its own offscreen target and caches on the shared
    /// resources, using the Lilex mono font.
    #[must_use]
    pub fn renderer(&self) -> ChartRenderer {
        let renderer = with_mono_font(WgpuRenderer::offscreen_shared(&self.ctx, &self.shared));
        ChartRenderer {
            backend: BackendImpl::Wgpu(Box::new(renderer)),
            device: Some(self.ctx.device.clone()),
            plot: PlotView::new(),
            chart: None,
            active: ActiveView::Plot,
            cursor_settings: CursorSettings::default(),
        }
    }
}

/// Owns the selected renderer and the reused [`PlotView`].
pub struct ChartRenderer {
    backend: BackendImpl,
    /// The `wgpu` device, shared with the host when it created the renderer.
    device: Option<wgpu::Device>,
    /// One `Plot` for the renderer's lifetime: the GPU backend caches layers
    /// by frame revisions, and a fresh `Plot` restarts them, which replays
    /// stale pixels.
    plot: PlotView,
    /// One `Chart` for the renderer's lifetime, created lazily for OHLC data.
    chart: Option<Box<ChartView>>,
    active: ActiveView,
    /// Cursor settings applied to whichever engine is active.
    cursor_settings: CursorSettings,
}

impl fmt::Debug for ChartRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChartRenderer")
            .field("backend", &self.backend)
            .field("shared_device", &self.device.is_some())
            .field("plot", &self.plot)
            .field("active", &self.active)
            .field("chart_ready", &self.chart.is_some())
            .finish()
    }
}

impl Default for ChartRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl ChartRenderer {
    /// Tries the `wgpu` backend and falls back to the `tiny-skia` CPU renderer
    /// when no adapter or device can be created.
    #[must_use]
    pub fn new() -> Self {
        Self::with_gpu(true)
    }

    /// The `tiny-skia` CPU renderer, without touching `wgpu`.
    #[must_use]
    pub fn cpu() -> Self {
        Self {
            backend: BackendImpl::Cpu(Box::new(CpuRenderer::with_text_engine(text_engine()))),
            device: None,
            plot: PlotView::new(),
            chart: None,
            active: ActiveView::Plot,
            cursor_settings: CursorSettings::default(),
        }
    }

    /// The `wgpu` renderer when `prefer_gpu` and a device is available,
    /// otherwise the CPU renderer.
    #[must_use]
    pub fn with_gpu(prefer_gpu: bool) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        if prefer_gpu && let Ok(ctx) = GpuContext::headless() {
            let device = ctx.device.clone();
            let renderer = with_mono_font(WgpuRenderer::offscreen(&ctx));
            return Self {
                backend: BackendImpl::Wgpu(Box::new(renderer)),
                device: Some(device),
                plot: PlotView::new(),
                chart: None,
                active: ActiveView::Plot,
                cursor_settings: CursorSettings::default(),
            };
        }
        #[cfg(target_arch = "wasm32")]
        let _ = prefer_gpu;
        Self::cpu()
    }

    /// A GPU renderer sharing the host's `wgpu` device, so the host can sample
    /// the offscreen texture in its own render pass.
    #[must_use]
    pub fn with_wgpu(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Self {
        let ctx = GpuContext {
            instance,
            adapter,
            device: device.clone(),
            queue,
        };
        let renderer = with_mono_font(WgpuRenderer::offscreen(&ctx));
        Self {
            backend: BackendImpl::Wgpu(Box::new(renderer)),
            device: Some(device),
            plot: PlotView::new(),
            chart: None,
            active: ActiveView::Plot,
            cursor_settings: CursorSettings::default(),
        }
    }

    /// Stores cursor settings and applies them to the active engine.
    pub fn set_cursor_settings(&mut self, settings: CursorSettings) {
        self.cursor_settings = settings;
        self.apply_cursor_settings();
    }

    fn apply_cursor_settings(&mut self) {
        match self.active {
            ActiveView::Plot => self.plot.set_cursor_settings(self.cursor_settings),
            ActiveView::Chart => {
                if let Some(chart) = self.chart.as_mut() {
                    chart.set_cursor_settings(self.cursor_settings);
                }
            }
        }
    }

    /// Switches the active engine, dropping the GPU layer cache on a change:
    /// the cache is keyed by frame revisions, and the other engine's frame
    /// would otherwise replay its pixels.
    fn set_active(&mut self, active: ActiveView) {
        if self.active == active {
            return;
        }
        self.active = active;
        match &mut self.backend {
            BackendImpl::Wgpu(renderer) => renderer.invalidate_cache(),
            BackendImpl::Cpu(_) => {}
        }
        self.apply_cursor_settings();
    }

    /// The `wgpu` device when the GPU backend is active.
    #[must_use]
    pub fn device(&self) -> Option<&wgpu::Device> {
        self.device.as_ref()
    }

    /// The GPU backend's offscreen texture, ready to sample in the host's
    /// render pass.
    #[must_use]
    pub fn offscreen_texture(&self) -> Option<&wgpu::Texture> {
        match &self.backend {
            BackendImpl::Wgpu(renderer) => renderer.offscreen_texture(),
            BackendImpl::Cpu(_) => None,
        }
    }

    /// A view of [`offscreen_texture`](Self::offscreen_texture) for binding.
    #[must_use]
    pub fn offscreen_view(&self) -> Option<&wgpu::TextureView> {
        match &self.backend {
            BackendImpl::Wgpu(renderer) => renderer.offscreen_view(),
            BackendImpl::Cpu(_) => None,
        }
    }

    /// The backend in use.
    #[must_use]
    pub fn backend(&self) -> Backend {
        match self.backend {
            BackendImpl::Wgpu(_) => Backend::Wgpu,
            BackendImpl::Cpu(_) => Backend::Cpu,
        }
    }

    /// Resizes the target and installs the dataset and presentation when
    /// either revision changes.
    ///
    /// Mark data is rebuilt only on a new dataset; presentation-only changes
    /// update axes and mark options, and the viewport is applied separately by
    /// [`apply_core_view`](Self::apply_core_view).
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the plot rejects the data.
    pub fn prepare_plot(
        &mut self,
        dataset: &Dataset,
        data_revision: u64,
        presentation_revision: u64,
        style: ChartStyle,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        self.set_active(ActiveView::Plot);
        self.plot.resize(width, height);
        self.plot
            .set_data_styled(dataset, data_revision, presentation_revision, style)
            .map_err(|_| RenderError::Backend("plot rejected the data"))?;
        Ok(())
    }

    /// Installs OHLC candles and volume and applies presentation. The market
    /// chart is created once and reused; only a new dataset revision replaces
    /// its columns, while a presentation revision only updates its options.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the chart cannot be created or rejects the data.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_chart(
        &mut self,
        dataset: &Dataset,
        data_revision: u64,
        presentation_revision: u64,
        style: ChartStyle,
        width: u32,
        height: u32,
        dpr: f32,
    ) -> Result<(), RenderError> {
        self.prepare_chart_with_panes(
            dataset,
            data_revision,
            presentation_revision,
            style,
            &[],
            width,
            height,
            dpr,
        )
    }

    /// Installs OHLC candles, volume, view style and auxiliary pane styles.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the chart cannot be created or rejects the data.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_chart_with_panes(
        &mut self,
        dataset: &Dataset,
        data_revision: u64,
        presentation_revision: u64,
        style: ChartStyle,
        pane_styles: &[(CorePaneId, PaneStyle)],
        width: u32,
        height: u32,
        dpr: f32,
    ) -> Result<(), RenderError> {
        if self.chart.is_none() {
            self.chart =
                Some(Box::new(ChartView::new().map_err(|_| {
                    RenderError::Backend("chart could not be created")
                })?));
        }
        let chart = self
            .chart
            .as_mut()
            .ok_or(RenderError::Backend("chart could not be created"))?;
        chart.resize(width, height, dpr);
        chart
            .set_data_styled_with_panes(
                dataset,
                data_revision,
                presentation_revision,
                style,
                pane_styles,
            )
            .map_err(|_| RenderError::Backend("chart rejected the data"))?;
        self.set_active(ActiveView::Chart);
        Ok(())
    }

    /// Applies per-axis modes and ranges once per `revision`.
    ///
    /// The chart ignores the left value axis: it only has a right price scale
    /// (a documented limitation).
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the engine rejects a manual range.
    pub fn apply_core_view_state(
        &mut self,
        view: ViewState,
        revision: u64,
    ) -> Result<(), RenderError> {
        match self.active {
            ActiveView::Plot => self
                .plot
                .apply_core_view_state(view, revision)
                .map(|_| ())
                .map_err(|_| RenderError::Backend("plot rejected the viewport")),
            ActiveView::Chart => match self.chart.as_mut() {
                Some(chart) => chart
                    .apply_view(view, revision)
                    .map(|_| ())
                    .map_err(|_| RenderError::Backend("chart rejected the viewport")),
                None => Ok(()),
            },
        }
    }

    /// Applies auxiliary pane axis states once per `revision`.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the engine rejects a manual range.
    pub fn apply_core_pane_view_state(
        &mut self,
        panes: &[(CorePaneId, PaneViewState)],
        revision: u64,
    ) -> Result<(), RenderError> {
        if self.active == ActiveView::Chart
            && let Some(chart) = self.chart.as_mut()
        {
            for &(pane, state) in panes {
                chart
                    .apply_pane_view(pane, state, revision)
                    .map_err(|_| RenderError::Backend("chart rejected the pane viewport"))?;
            }
        }
        Ok(())
    }

    /// CSS height of the chart pane area from the last rendered layout.
    #[must_use]
    pub fn pane_area_height_css(&self) -> Option<f32> {
        if self.active != ActiveView::Chart {
            return None;
        }
        self.chart
            .as_ref()
            .and_then(|chart| chart.pane_area_height_css())
    }

    /// CSS height of the primary chart pane from the last rendered layout.
    #[must_use]
    pub fn primary_pane_height_css(&self) -> Option<f32> {
        if self.active != ActiveView::Chart {
            return None;
        }
        self.chart
            .as_ref()
            .and_then(|chart| chart.primary_pane_height_css())
    }

    /// CSS rects of the active chart's panes; empty for a plot view.
    #[must_use]
    pub fn pane_layouts_css(&self) -> Vec<(CorePaneId, LayoutRect)> {
        if self.active != ActiveView::Chart {
            return Vec::new();
        }
        self.chart
            .as_ref()
            .map(|chart| chart.pane_layouts_css())
            .unwrap_or_default()
    }

    /// Logical chart pane under a CSS point, when the chart engine is active.
    #[must_use]
    pub fn chart_pane_at(&self, pos: PointCss) -> Option<CorePaneId> {
        if self.active != ActiveView::Chart {
            return None;
        }
        self.chart.as_ref().and_then(|chart| chart.pane_at(pos))
    }

    /// Live auxiliary pane states that changed since the last read-back.
    pub fn take_engine_pane_view_states(&mut self) -> Vec<(CorePaneId, PaneViewState)> {
        match self.active {
            ActiveView::Plot => Vec::new(),
            ActiveView::Chart => self
                .chart
                .as_mut()
                .map(|chart| chart.take_engine_pane_view_states())
                .unwrap_or_default(),
        }
    }

    /// Installs the core annotations: plot rules for an X–Y dataset, a
    /// logical-coordinate overlay on the market chart.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the active engine rejects an annotation.
    pub fn apply_annotations(
        &mut self,
        annotations: &[Annotation],
        revision: u64,
        data_revision: u64,
    ) -> Result<(), RenderError> {
        match self.active {
            ActiveView::Plot => self
                .plot
                .apply_annotations(annotations, revision, data_revision)
                .map(|_| ())
                .map_err(|_| RenderError::Backend("plot rejected an annotation")),
            ActiveView::Chart => match self.chart.as_mut() {
                Some(chart) => chart
                    .apply_annotations(annotations, revision, data_revision)
                    .map(|_| ())
                    .map_err(|_| RenderError::Backend("chart rejected an annotation")),
                None => Ok(()),
            },
        }
    }

    /// Forwards a host input event to the active engine.
    pub fn handle_input(&mut self, event: InputEvent) -> InputResult {
        match self.active {
            ActiveView::Plot => self.plot.handle_input(event),
            ActiveView::Chart => match self.chart.as_mut() {
                Some(chart) => chart.handle_input(event),
                None => self.plot.handle_input(event),
            },
        }
    }

    /// The live per-axis modes and ranges when they changed since the last sync.
    pub fn take_engine_view_state(&mut self) -> Option<ViewState> {
        match self.active {
            ActiveView::Plot => self.plot.take_engine_view_state(),
            ActiveView::Chart => self
                .chart
                .as_mut()
                .and_then(|chart| chart.take_engine_view_state()),
        }
    }

    /// Whether the active engine's right value axis follows its automatic
    /// range.
    #[must_use]
    pub fn y_auto(&mut self) -> bool {
        match self.active {
            ActiveView::Plot => self.plot.y_auto(),
            ActiveView::Chart => self
                .chart
                .as_mut()
                .is_none_or(|chart| chart.right_axis_auto()),
        }
    }

    /// Whether the active engine has pending redraw work.
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        match self.active {
            ActiveView::Plot => self.plot.needs_redraw(),
            ActiveView::Chart => self
                .chart
                .as_ref()
                .is_some_and(|chart| chart.needs_redraw()),
        }
    }

    /// Builds and draws a frame. `now_ms` drives kinetic panning and must use
    /// the same clock as the input events' `time_ms`.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the backend cannot draw the frame.
    pub fn render_frame(&mut self, now_ms: f64) -> Result<(), RenderError> {
        match self.active {
            ActiveView::Plot => {
                let plot = self.plot.plot_mut();
                draw_plot(plot, now_ms, &mut self.backend)
            }
            ActiveView::Chart => self.render_chart(now_ms),
        }
    }

    fn render_chart(&mut self, now_ms: f64) -> Result<(), RenderError> {
        let chart = self
            .chart
            .as_mut()
            .ok_or(RenderError::Backend("no chart to draw"))?;
        match &mut self.backend {
            BackendImpl::Wgpu(renderer) => draw_chart(chart, now_ms, renderer.as_mut()),
            BackendImpl::Cpu(renderer) => draw_chart(chart, now_ms, renderer.as_mut()),
        }
    }

    /// Renders an empty plot (axes and background, no series) at the given
    /// physical pixel size.
    ///
    /// The UI shell uses this while no dataset is loaded or the loaded series
    /// is empty.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the backend cannot draw the frame.
    pub fn render_empty(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        self.set_active(ActiveView::Plot);
        self.plot.clear();
        self.plot.resize(width, height);
        self.render_frame(0.0)
    }

    /// Size of the last rendered frame in physical pixels.
    #[must_use]
    pub fn dimensions(&self) -> Option<(u32, u32)> {
        match &self.backend {
            BackendImpl::Wgpu(renderer) => renderer
                .offscreen_texture()
                .map(|texture| (texture.width(), texture.height())),
            BackendImpl::Cpu(renderer) => renderer
                .pixmap()
                .map(|pixmap| (pixmap.width(), pixmap.height())),
        }
    }

    /// The last frame as tightly packed premultiplied RGBA8 rows, ready for an
    /// `egui` texture upload.
    ///
    /// # Errors
    ///
    /// [`RenderError::InvalidSize`] if nothing was rendered yet, or
    /// [`RenderError::Backend`] if the GPU read-back fails.
    pub fn rgba(&self) -> Result<Vec<u8>, RenderError> {
        match &self.backend {
            #[cfg(not(target_arch = "wasm32"))]
            BackendImpl::Wgpu(renderer) => renderer.read_pixels(),
            #[cfg(target_arch = "wasm32")]
            BackendImpl::Wgpu(_) => Err(RenderError::Backend(
                "GPU read-back is not available on the web",
            )),
            BackendImpl::Cpu(renderer) => renderer
                .pixmap()
                .map(|pixmap| pixmap.data().to_vec())
                .ok_or(RenderError::InvalidSize),
        }
    }
}

/// Installs Lilex as the default text-engine font, keeping the bundled
/// ASCII/symbol subset as the fallback for glyphs Lilex lacks.
fn with_mono_font(mut renderer: WgpuRenderer) -> WgpuRenderer {
    if let Ok(id) = renderer
        .text_engine_mut()
        .add_font(crate::MONO_FONT.to_vec())
    {
        renderer.text_engine_mut().set_default_font(id);
    }
    renderer
}

/// Lilex answers `FontId(0)`; the bundled ASCII/symbol subset stays the
/// fallback for glyphs Lilex lacks (`□ ▲ ▼`).
fn text_engine() -> TextEngine {
    let mut engine = TextEngine::new();
    if let Ok(id) = engine.add_font(crate::MONO_FONT.to_vec()) {
        engine.set_default_font(id);
    }
    engine
}

/// Both backend renderers expose a text measurer for `Plot::build_frame`.
trait BackendRenderer: Renderer {
    fn measurer(&self) -> impl TextMeasurer + '_;
}

impl BackendRenderer for WgpuRenderer {
    fn measurer(&self) -> impl TextMeasurer + '_ {
        WgpuRenderer::measurer(self)
    }
}

impl BackendRenderer for CpuRenderer {
    fn measurer(&self) -> impl TextMeasurer + '_ {
        CpuRenderer::measurer(self)
    }
}

fn draw_plot(plot: &mut Plot, now_ms: f64, backend: &mut BackendImpl) -> Result<(), RenderError> {
    match backend {
        BackendImpl::Wgpu(renderer) => draw(plot, now_ms, renderer.as_mut()),
        BackendImpl::Cpu(renderer) => draw(plot, now_ms, renderer.as_mut()),
    }
}

fn draw<R: BackendRenderer>(
    plot: &mut Plot,
    now_ms: f64,
    renderer: &mut R,
) -> Result<(), RenderError> {
    plot.build_frame(now_ms, &renderer.measurer());
    renderer.render(plot.frame(), &ChartDataView::empty())
}

fn draw_chart<R: BackendRenderer>(
    chart: &mut ChartView,
    now_ms: f64,
    renderer: &mut R,
) -> Result<(), RenderError> {
    chart.build_frame(now_ms, &renderer.measurer());
    renderer.render(chart.frame(), &chart.data_view())
}

#[cfg(test)]
mod tests;
