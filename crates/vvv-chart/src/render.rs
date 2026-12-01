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
use ferrochart_core::render::{RenderError, Renderer};
use ferrochart_core::text::TextMeasurer;
use ferrochart_plot::Plot;
use ferrochart_render_cpu::CpuRenderer;
use ferrochart_render_wgpu::{GpuContext, WgpuRenderer};
use vvv_core::{Series, Viewport};

use crate::PlotView;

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
    /// One `Plot` for the renderer's lifetime: the GPU backend caches layers
    /// by frame revisions, and a fresh `Plot` restarts them, which replays
    /// stale pixels.
    plot: PlotView,
}

impl fmt::Debug for ChartRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChartRenderer")
            .field("backend", &self.backend)
            .field("plot", &self.plot)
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
            backend: BackendImpl::Cpu(Box::new(CpuRenderer::new())),
            plot: PlotView::new(),
        }
    }

    /// The `wgpu` renderer when `prefer_gpu` and a device is available,
    /// otherwise the CPU renderer.
    #[must_use]
    pub fn with_gpu(prefer_gpu: bool) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        if prefer_gpu && let Ok(ctx) = GpuContext::headless() {
            return Self {
                backend: BackendImpl::Wgpu(Box::new(WgpuRenderer::offscreen(&ctx))),
                plot: PlotView::new(),
            };
        }
        #[cfg(target_arch = "wasm32")]
        let _ = prefer_gpu;
        Self::cpu()
    }

    /// The backend in use.
    #[must_use]
    pub fn backend(&self) -> Backend {
        match self.backend {
            BackendImpl::Wgpu(_) => Backend::Wgpu,
            BackendImpl::Cpu(_) => Backend::Cpu,
        }
    }

    /// Renders `series` on the continuous X axis with real numeric or timestamp
    /// values.
    ///
    /// Mark data is rebuilt only when `data_revision` changes; a viewport-only
    /// change calls `Plot::set_view`. An empty series renders an empty plot.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the plot rejects the data or the viewport, or the
    /// backend cannot draw the frame.
    pub fn render_plot(
        &mut self,
        series: &Series,
        viewport: Viewport,
        data_revision: u64,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        if series.is_empty() {
            return self.render_empty(width, height);
        }

        self.plot.resize(width, height);
        self.plot
            .set_data(series, data_revision)
            .map_err(|_| RenderError::Backend("plot rejected the data"))?;
        self.plot
            .set_view(viewport)
            .map_err(|_| RenderError::Backend("plot rejected the viewport"))?;
        let plot = self.plot.plot_mut();
        draw_plot(plot, 0.0, &mut self.backend)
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
        self.plot.clear();
        self.plot.resize(width, height);
        let plot = self.plot.plot_mut();
        draw_plot(plot, 0.0, &mut self.backend)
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

#[cfg(test)]
mod tests {
    use super::*;
    use vvv_core::{AxisKind, KeyKind, Point};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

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

    const FULL: Viewport = Viewport {
        x_min: 0.0,
        x_max: 63.0,
        y_min: -1.1,
        y_max: 1.1,
    };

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
    fn cpu_render_smoke() -> TestResult {
        let series = sample_series();
        let mut renderer = ChartRenderer::cpu();
        assert_eq!(renderer.backend(), Backend::Cpu);
        renderer.render_plot(&series, FULL, 1, 320, 200)?;
        assert_frame(&renderer)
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
        renderer.render_plot(&series, FULL, 1, 320, 200)?;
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
        renderer.render_plot(&series, FULL, 1, 320, 200)?;
        assert_frame(&renderer)
    }

    #[test]
    fn render_plot_after_empty_and_viewport_change() -> TestResult {
        let series = sample_series();
        let mut renderer = ChartRenderer::cpu();

        renderer.render_empty(320, 200)?;
        let empty = renderer.rgba()?;

        renderer.render_plot(&series, FULL, 1, 320, 200)?;
        let full = renderer.rgba()?;
        assert_ne!(empty, full, "series replayed the cached empty frame");

        let zoomed = Viewport {
            x_min: 10.0,
            x_max: 30.0,
            ..FULL
        };
        // Same data revision: only the view moves.
        renderer.render_plot(&series, zoomed, 1, 320, 200)?;
        assert_ne!(full, renderer.rgba()?, "viewport replayed the cached frame");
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
        renderer.render_plot(&series, viewport, 1, 320, 200)?;
        assert_frame(&renderer)
    }
}
