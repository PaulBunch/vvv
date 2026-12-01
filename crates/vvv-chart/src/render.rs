// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Render backend selection and the `egui` integration boundary.
//!
//! The frame is produced by [`Chart::build_frame`] and drawn either by
//! `wgpu` into an offscreen `Rgba8Unorm` texture or, when no GPU adapter or
//! device is available (or on the web, where device creation is async), by
//! `tiny-skia` into a CPU pixmap.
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

use ferrochart_core::ChartOptions;
use ferrochart_core::chart::{Chart, SeriesData, SeriesOptions};
use ferrochart_core::data::{SeriesId, ValueColumns};
use ferrochart_core::frame::SeriesKind;
use ferrochart_core::geom::SizeCss;
use ferrochart_core::price_scale::ScaleSide;
use ferrochart_core::render::{RenderError, Renderer};
use ferrochart_core::text::TextMeasurer;
use ferrochart_render_cpu::CpuRenderer;
use ferrochart_render_wgpu::{GpuContext, WgpuRenderer};
use vvv_core::{Point, Viewport};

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

/// Owns the selected renderer and draws chart frames with it.
pub struct ChartRenderer {
    backend: BackendImpl,
    /// Chart reused by [`render_series`](Self::render_series) and
    /// [`render_empty`](Self::render_empty).
    ///
    /// The GPU backend caches its background and main layers by the frame's
    /// layer revisions. A freshly built chart restarts those revisions, so
    /// rendering a new chart every frame would make the cache look valid and
    /// replay stale pixels; one persistent chart keeps them increasing.
    chart: Option<Chart>,
    series: Option<SeriesId>,
}

impl fmt::Debug for ChartRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChartRenderer")
            .field("backend", &self.backend)
            .field("has_chart", &self.chart.is_some())
            .field("series", &self.series)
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
            chart: None,
            series: None,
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
                chart: None,
                series: None,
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

    /// Builds the chart frame and draws it.
    ///
    /// The caller owns `chart`; a renderer draws one chart's frames in
    /// sequence (the GPU backend caches layers by the frame revisions). Use
    /// [`render_series`](Self::render_series) or
    /// [`render_empty`](Self::render_empty) when the chart belongs to the
    /// renderer.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the backend cannot draw the frame.
    pub fn render(&mut self, chart: &mut Chart, now_ms: f64) -> Result<(), RenderError> {
        render_backend(&mut self.backend, chart, now_ms)
    }

    /// Renders an empty chart (axes and background, no series) at the given
    /// physical pixel size.
    ///
    /// The UI shell uses this while no series is loaded or the loaded series is
    /// empty, keeping the chart render path exercised end to end.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the backend cannot draw the frame.
    pub fn render_empty(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        let chart = self
            .chart
            .get_or_insert_with(|| Chart::new(ChartOptions::default()));
        chart.resize(
            SizeCss {
                w: width as f32,
                h: height as f32,
            },
            1.0,
        );
        if let Some(id) = self.series.take() {
            chart
                .remove_series(id)
                .map_err(|_| RenderError::Backend("chart rejected the series"))?;
        }
        render_backend(&mut self.backend, chart, 0.0)
    }

    /// Renders a loaded series as a line on the chart's discrete X axis, with
    /// the visible X span and Y range taken from `viewport`.
    ///
    /// Each series point occupies one logical X slot in file order; the
    /// viewport's `x_min..x_max` selects the slots to show and `y_min..y_max`
    /// fixes the price scale. An empty `points` slice falls back to
    /// [`render_empty`](Self::render_empty).
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the series is rejected or the backend cannot draw
    /// the frame.
    pub fn render_series(
        &mut self,
        points: &[Point],
        viewport: Viewport,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        if points.is_empty() {
            return self.render_empty(width, height);
        }

        let chart = self
            .chart
            .get_or_insert_with(|| Chart::new(ChartOptions::default()));
        chart.resize(
            SizeCss {
                w: width as f32,
                h: height as f32,
            },
            1.0,
        );
        let id = match self.series {
            Some(id) => id,
            None => {
                let pane = chart.main_pane();
                let id = chart
                    .add_series(pane, SeriesKind::Line, SeriesOptions::default())
                    .map_err(|_| RenderError::Backend("chart rejected the series"))?;
                self.series = Some(id);
                id
            }
        };

        // The engine's X axis is discrete, so point order maps to slot index.
        let time: Vec<i64> = (0..points.len() as i64).collect();
        let value: Vec<f64> = points.iter().map(|point| point.y).collect();
        chart
            .set_data(
                id,
                SeriesData::Value(ValueColumns {
                    time,
                    value,
                    color: None,
                }),
            )
            .map_err(|_| RenderError::Backend("chart rejected the series"))?;

        let (from, to) = visible_span(points, viewport);
        chart
            .time_scale()
            .set_visible_range(from, to)
            .map_err(|_| RenderError::Backend("chart rejected the visible range"))?;
        let pane = chart.main_pane();
        if let Some(scale) = chart.price_scale(pane, ScaleSide::Right) {
            // An invalid Y viewport keeps the automatic scale.
            let _ = scale.set_range(viewport.y_min, viewport.y_max);
        }

        render_backend(&mut self.backend, chart, 0.0)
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

/// Both backend renderers expose a text measurer for `Chart::build_frame`.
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

fn render_backend(
    backend: &mut BackendImpl,
    chart: &mut Chart,
    now_ms: f64,
) -> Result<(), RenderError> {
    match backend {
        BackendImpl::Wgpu(renderer) => draw(chart, now_ms, renderer.as_mut()),
        BackendImpl::Cpu(renderer) => draw(chart, now_ms, renderer.as_mut()),
    }
}

fn draw<R: BackendRenderer>(
    chart: &mut Chart,
    now_ms: f64,
    renderer: &mut R,
) -> Result<(), RenderError> {
    chart.build_frame(now_ms, &renderer.measurer());
    renderer.render(chart.frame(), &chart.data_view())
}

/// Logical slot span `from..to` covering `viewport.x_min..x_max`.
///
/// Points are expected in ascending X order (the CSV loader keeps file order).
/// The span always has `from < to`, even when the viewport lies between points
/// or outside the data.
fn visible_span(points: &[Point], viewport: Viewport) -> (f64, f64) {
    let last = points.len() - 1;
    let start = points
        .partition_point(|point| point.x < viewport.x_min)
        .min(last);
    let end = points
        .partition_point(|point| point.x <= viewport.x_max)
        .max(start + 1)
        .min(points.len());
    (start as f64, end as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrochart_core::chart::{SeriesData, SeriesOptions};
    use ferrochart_core::data::ValueColumns;
    use ferrochart_core::frame::SeriesKind;
    use ferrochart_core::geom::SizeCss;
    use ferrochart_core::{Chart, ChartOptions};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// GPU device creation is serialized: several headless `wgpu` contexts
    /// created in parallel crash some drivers.
    static GPU_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn gpu_lock() -> std::sync::MutexGuard<'static, ()> {
        GPU_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn sample_chart() -> Result<Chart, ferrochart_core::Error> {
        let mut chart = Chart::new(ChartOptions::default());
        chart.resize(SizeCss { w: 320.0, h: 200.0 }, 1.0);
        let line = chart.add_series(
            chart.main_pane(),
            SeriesKind::Line,
            SeriesOptions::default(),
        )?;
        let time: Vec<i64> = (0..64).map(|i| i * 60_000).collect();
        let value: Vec<f64> = (0..time.len()).map(|i| (i as f64 * 0.2).sin()).collect();
        chart.set_data(
            line,
            SeriesData::Value(ValueColumns {
                time,
                value,
                color: None,
            }),
        )?;
        Ok(chart)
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
    fn cpu_render_smoke() -> TestResult {
        let mut chart = sample_chart()?;
        let mut renderer = ChartRenderer::cpu();
        assert_eq!(renderer.backend(), Backend::Cpu);
        renderer.render(&mut chart, 0.0)?;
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
        let mut chart = sample_chart()?;
        let mut renderer = ChartRenderer::new();
        renderer.render(&mut chart, 0.0)?;
        eprintln!("automatic renderer backend: {:?}", renderer.backend());
        assert_frame(&renderer)
    }

    fn sample_points() -> Vec<Point> {
        (0..64)
            .map(|i| Point {
                x: i as f64,
                y: (i as f64 * 0.2).sin(),
            })
            .collect()
    }

    const FULL: Viewport = Viewport {
        x_min: 0.0,
        x_max: 63.0,
        y_min: -1.1,
        y_max: 1.1,
    };

    #[test]
    fn renders_series_after_empty_and_viewport_change() -> TestResult {
        let _guard = gpu_lock();
        let points = sample_points();
        let mut renderer = ChartRenderer::new();

        renderer.render_empty(320, 200)?;
        let empty = renderer.rgba()?;

        renderer.render_series(&points, FULL, 320, 200)?;
        let full = renderer.rgba()?;
        assert_ne!(empty, full, "series replayed the cached empty frame");

        let zoomed = Viewport {
            x_min: 10.0,
            x_max: 30.0,
            ..FULL
        };
        renderer.render_series(&points, zoomed, 320, 200)?;
        assert_ne!(full, renderer.rgba()?, "viewport replayed the cached frame");
        Ok(())
    }

    #[test]
    fn renders_series_line() -> TestResult {
        let points = sample_points();
        let mut renderer = ChartRenderer::cpu();
        renderer.render_empty(320, 200)?;
        let empty = renderer.rgba()?;

        renderer.render_series(&points, FULL, 320, 200)?;
        assert_frame(&renderer)?;
        assert_ne!(empty, renderer.rgba()?);
        Ok(())
    }

    #[test]
    fn changing_viewport_changes_the_frame() -> TestResult {
        let points = sample_points();
        let mut renderer = ChartRenderer::cpu();
        renderer.render_series(&points, FULL, 320, 200)?;
        let full = renderer.rgba()?;

        let zoned = Viewport {
            x_min: 10.0,
            x_max: 30.0,
            ..FULL
        };
        renderer.render_series(&points, zoned, 320, 200)?;
        let zoomed = renderer.rgba()?;
        assert_ne!(full, zoomed);

        let taller = Viewport {
            y_min: -2.0,
            y_max: 2.0,
            ..FULL
        };
        renderer.render_series(&points, taller, 320, 200)?;
        assert_ne!(zoomed, renderer.rgba()?);
        Ok(())
    }

    #[test]
    fn visible_span_tracks_the_x_viewport() {
        let points = sample_points();
        assert_eq!(
            visible_span(
                &points,
                Viewport {
                    x_min: 10.0,
                    x_max: 20.0,
                    ..FULL
                }
            ),
            (10.0, 21.0)
        );
        // Outside the data on the right and on the left: one slot at the edge.
        assert_eq!(
            visible_span(
                &points,
                Viewport {
                    x_min: 100.0,
                    x_max: 200.0,
                    ..FULL
                }
            ),
            (63.0, 64.0)
        );
        assert_eq!(
            visible_span(
                &points,
                Viewport {
                    x_min: -200.0,
                    x_max: -100.0,
                    ..FULL
                }
            ),
            (0.0, 1.0)
        );
    }
}
