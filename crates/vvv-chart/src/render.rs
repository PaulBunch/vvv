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
use ferrochart_core::interaction::{InputEvent, InputResult};
use ferrochart_core::render::{RenderError, Renderer};
use ferrochart_core::text::TextMeasurer;
use ferrochart_plot::Plot;
use ferrochart_render_cpu::CpuRenderer;
use ferrochart_render_wgpu::{GpuContext, WgpuRenderer};
use ferrochart_text::TextEngine;
use vvv_core::{Annotation, ChartStyle, Dataset, ViewState};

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
        }
    }

    /// The `wgpu` renderer when `prefer_gpu` and a device is available,
    /// otherwise the CPU renderer.
    #[must_use]
    pub fn with_gpu(prefer_gpu: bool) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        if prefer_gpu && let Ok(ctx) = GpuContext::headless() {
            let device = ctx.device.clone();
            let mut renderer = WgpuRenderer::offscreen(&ctx);
            if let Ok(id) = renderer
                .text_engine_mut()
                .add_font(crate::MONO_FONT.to_vec())
            {
                renderer.text_engine_mut().set_default_font(id);
            }
            return Self {
                backend: BackendImpl::Wgpu(Box::new(renderer)),
                device: Some(device),
                plot: PlotView::new(),
                chart: None,
                active: ActiveView::Plot,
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
        let mut renderer = WgpuRenderer::offscreen(&ctx);
        if let Ok(id) = renderer
            .text_engine_mut()
            .add_font(crate::MONO_FONT.to_vec())
        {
            renderer.text_engine_mut().set_default_font(id);
        }
        Self {
            backend: BackendImpl::Wgpu(Box::new(renderer)),
            device: Some(device),
            plot: PlotView::new(),
            chart: None,
            active: ActiveView::Plot,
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
            .set_data_styled(dataset, data_revision, presentation_revision, style)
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
mod tests {
    use super::*;
    use ferrochart_core::frame::{DrawCmd, LayerId};
    use ferrochart_core::geom::PointCss;
    use ferrochart_core::interaction::{Modifiers, WheelDelta};
    use ferrochart_plot::AxisId;
    use vvv_core::{
        Anchor, Annotation, AxisKind, AxisView, KeyKind, NamedSeries, OhlcBars, Point, Series,
        Viewport, YAxis,
    };

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn dataset(series: &Series) -> Dataset {
        Dataset::new("test", vec![NamedSeries::new("y", series.clone())])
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
}
