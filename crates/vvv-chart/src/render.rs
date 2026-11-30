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

use ferrochart_core::ChartOptions;
use ferrochart_core::chart::Chart;
use ferrochart_core::geom::SizeCss;
use ferrochart_core::render::{RenderError, Renderer};
use ferrochart_core::text::TextMeasurer;
use ferrochart_render_cpu::CpuRenderer;
use ferrochart_render_wgpu::{GpuContext, WgpuRenderer};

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
#[derive(Debug)]
pub struct ChartRenderer {
    backend: BackendImpl,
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
    /// # Errors
    ///
    /// A [`RenderError`] if the backend cannot draw the frame.
    pub fn render(&mut self, chart: &mut Chart, now_ms: f64) -> Result<(), RenderError> {
        match &mut self.backend {
            BackendImpl::Wgpu(renderer) => draw(chart, now_ms, renderer.as_mut()),
            BackendImpl::Cpu(renderer) => draw(chart, now_ms, renderer.as_mut()),
        }
    }

    /// Renders an empty chart (axes and background, no series) at the given
    /// physical pixel size.
    ///
    /// The UI shell uses this as a placeholder until the CSV loader can supply
    /// real series, keeping the chart render path exercised end to end.
    ///
    /// # Errors
    ///
    /// A [`RenderError`] if the backend cannot draw the frame.
    pub fn render_empty(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        let mut chart = Chart::new(ChartOptions::default());
        chart.resize(
            SizeCss {
                w: width as f32,
                h: height as f32,
            },
            1.0,
        );
        self.render(&mut chart, 0.0)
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

fn draw<R: BackendRenderer>(
    chart: &mut Chart,
    now_ms: f64,
    renderer: &mut R,
) -> Result<(), RenderError> {
    chart.build_frame(now_ms, &renderer.measurer());
    renderer.render(chart.frame(), &chart.data_view())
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
        let mut chart = sample_chart()?;
        let mut renderer = ChartRenderer::new();
        renderer.render(&mut chart, 0.0)?;
        eprintln!("automatic renderer backend: {:?}", renderer.backend());
        assert_frame(&renderer)
    }
}
