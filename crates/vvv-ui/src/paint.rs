// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! GPU blit of the chart's offscreen texture into egui's render pass.
//!
//! The renderer uses eframe's `wgpu` device, so the texture can be sampled
//! directly by an [`egui_wgpu::CallbackTrait`] instead of reading it back to
//! CPU and uploading it as an egui texture.

use std::collections::BTreeMap;

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};

use vvv_chart::ChartRenderer;
use vvv_core::ViewId;

const BLIT_WGSL: &str = r"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.pos = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    return o;
}

// The chart's pixels are sRGB-encoded (like the CPU backend's).
@fragment
fn fs_encoded(v: VOut) -> @location(0) vec4f {
    return textureSample(tex, samp, v.uv);
}

// For an sRGB target, which encodes again on write.
@fragment
fn fs_linear(v: VOut) -> @location(0) vec4f {
    let c = textureSample(tex, samp, v.uv);
    let lo = c.rgb / 12.92;
    let hi = pow((c.rgb + 0.055) / 1.055, vec3f(2.4));
    return vec4f(select(hi, lo, c.rgb <= vec3f(0.04045)), c.a);
}
";

/// Pipeline, sampler and bind groups cached per view texture.
pub(crate) struct ChartBlit {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    device: wgpu::Device,
    /// Bind group per view (and the empty-chart surface), rebuilt when that
    /// renderer replaces its texture on a size change.
    bound: BTreeMap<Option<ViewId>, (wgpu::Texture, wgpu::BindGroup)>,
}

impl ChartBlit {
    pub(crate) fn new(device: &wgpu::Device, target: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vvv chart blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT_WGSL.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vvv chart blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vvv chart blit"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vvv chart blit"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(if target.is_srgb() {
                    "fs_linear"
                } else {
                    "fs_encoded"
                }),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        // The texture has the viewport's pixel size, so nearest sampling
        // copies pixels 1:1.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vvv chart blit"),
            ..wgpu::SamplerDescriptor::default()
        });
        Self {
            pipeline,
            layout,
            sampler,
            device: device.clone(),
            bound: BTreeMap::new(),
        }
    }

    /// Drops the cached bind group of a removed view (or the empty surface).
    pub(crate) fn forget(&mut self, view: Option<ViewId>) {
        self.bound.remove(&view);
    }

    /// The paint callback for the renderer's current offscreen texture.
    pub(crate) fn paint(
        &mut self,
        view: Option<ViewId>,
        renderer: &ChartRenderer,
    ) -> Option<ChartPaint> {
        let texture = renderer.offscreen_texture()?;
        if self
            .bound
            .get(&view)
            .is_none_or(|(bound, _)| bound != texture)
        {
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vvv chart blit"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(renderer.offscreen_view()?),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.bound.insert(view, (texture.clone(), bind));
        }
        let (_, bind) = self.bound.get(&view)?;
        Some(ChartPaint {
            pipeline: self.pipeline.clone(),
            bind: bind.clone(),
        })
    }
}

/// Draws the chart's offscreen texture over the callback's viewport.
#[derive(Clone)]
pub(crate) struct ChartPaint {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

impl egui_wgpu::CallbackTrait for ChartPaint {
    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        _resources: &egui_wgpu::CallbackResources,
    ) {
        // egui has set the viewport to the callback's rect and the scissor
        // to its clip rect; one triangle covers the viewport.
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.draw(0..3, 0..1);
    }
}
