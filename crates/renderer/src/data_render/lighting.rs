//! The lighting post pass of a 3D panel (#564): outlines and ambient
//! occlusion, from the panel composite's depth, after its series drew.
//!
//! One small module, assembled with `assembled!` from the shared
//! `common/view_depth.wgsl` (also spliced by the depth cue) and
//! `data_render/lighting/`. It is assembled twice, differing only in the
//! depth input: `lighting_depth_single.wgsl` reads a single-sample target's
//! depth and `lighting_depth_multi.wgsl` a multisampled one's, since WGSL
//! types the two textures differently. A renderer compiles the one its
//! target's sample count needs: one pipeline per target (format and sample
//! count), created only when a 3D panel turns outlines or ambient occlusion
//! on, never prewarmed, through `gpu_compile` and the pipeline cache; in a
//! browser through the compile queue, the frame drawing without the effect
//! until it is ready.
//!
//! The pass reads the composite's existing depth-stencil through its depth
//! aspect and draws one fullscreen triangle into the composite's colour
//! target, resolving it when the target is multisampled. No texture is
//! added: the depth attachment gains `TEXTURE_BINDING` and is stored only
//! while a panel has the effect on. Appearance only (rule 1): it darkens
//! colour and inks outlines, never alpha, and no pick runs it.

use super::RenderPipelineSpec;
use crate::config::Config;
use model::view3d::Projection3d;

/// The module for a single-sample target.
pub(crate) const LIGHTING_SHADER_SINGLE: crate::shader_assembly::Assembled =
    // Left out without `three_d` (#620).
    if cfg!(feature = "three_d") {
            crate::shader_assembly::assembled!(
                "data_render/common/view_depth.wgsl",
                "data_render/lighting/lighting_depth_single.wgsl",
                "data_render/lighting/lighting_post.wgsl",
            )
        } else {
            crate::shader_assembly::Assembled::COMPILED_OUT
        };

/// The module for a multisampled target.
pub(crate) const LIGHTING_SHADER_MULTI: crate::shader_assembly::Assembled =
    // Left out without `three_d` (#620).
    if cfg!(feature = "three_d") {
            crate::shader_assembly::assembled!(
                "data_render/common/view_depth.wgsl",
                "data_render/lighting/lighting_depth_multi.wgsl",
                "data_render/lighting/lighting_post.wgsl",
            )
        } else {
            crate::shader_assembly::Assembled::COMPILED_OUT
        };

/// The pipeline's label on a single-sample target, as the browser's
/// compile queue names it.
pub(crate) const LIGHTING_PIPELINE_LABEL: &str = "figgy lighting post pipeline";
/// The pipeline's label on a multisampled target.
pub(crate) const LIGHTING_MSAA_PIPELINE_LABEL: &str = "figgy lighting post msaa pipeline";

/// The label of the pipeline a target of `sample_count` compiles.
pub(crate) fn lighting_pipeline_label(sample_count: u32) -> &'static str {
    if sample_count > 1 {
        LIGHTING_MSAA_PIPELINE_LABEL
    } else {
        LIGHTING_PIPELINE_LABEL
    }
}

/// The module a target of `sample_count` compiles.
pub(crate) fn lighting_shader(sample_count: u32) -> crate::shader_assembly::Assembled {
    if sample_count > 1 {
        LIGHTING_SHADER_MULTI
    } else {
        LIGHTING_SHADER_SINGLE
    }
}

/// GPU twin: `lighting/lighting_post.wgsl::Lighting`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LightingParamsGpu {
    /// Outline radius (px, 0 off), occlusion radius (px, 0 off), occlusion
    /// strength, the outline's depth step threshold (px).
    pub radii: [f32; 4],
    /// The outline colour, premultiplied.
    pub outline_color: [f32; 4],
    /// Output pixels per unit of linear view depth, the perspective
    /// linearization constant, the outline's ink under one pixel, unused.
    pub depth: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<LightingParamsGpu>() == 48);

/// The lighting post pass of a 3D panel of `config` drawn at
/// `display_scale` through `camera`: `None` for a flat panel or one with
/// neither outlines nor ambient occlusion on. Widths and radii are the
/// model's logical pixels times the display scale, so an export at 2x
/// draws them twice as many output pixels wide.
pub(crate) fn lighting_params(
    config: &Config,
    display_scale: f32,
    camera: &super::surface_mesh::View3dGpu,
) -> Option<LightingParamsGpu> {
    let view = config.view_3d()?;
    if view.outline.is_none() && view.ambient_occlusion.is_none() {
        return None;
    }
    let scale = if display_scale.is_finite() && display_scale > 0.0 {
        display_scale
    } else {
        1.0
    };
    // Output pixels per box half-diagonal (the camera's `flags.z`), and the
    // half-diagonals per unit of linear depth: 2 for an orthographic
    // camera (depth 0..1 spans the unit ball's diameter), `distance − 1`
    // for a perspective one (linear depth is `w / near`, near at
    // `distance − 1` half-diagonals, `view_depth.wgsl`).
    let pixels = camera.flags[2];
    let units = match view.projection {
        Projection3d::Perspective => (view.distance - 1.0) as f32,
        _ => 2.0,
    };
    let (outline_px, thin, color) = match &view.outline {
        Some(outline) => {
            let w = outline.width * scale;
            let c = outline.color;
            (
                w.max(1.0),
                w.min(1.0),
                [c.r * c.a, c.g * c.a, c.b * c.a, c.a],
            )
        }
        None => (0.0, 0.0, [0.0; 4]),
    };
    let (radius_px, strength) = match &view.ambient_occlusion {
        Some(occlusion) => (occlusion.radius * scale, occlusion.strength),
        None => (0.0, 0.0),
    };
    Some(LightingParamsGpu {
        radii: [
            outline_px,
            radius_px,
            strength,
            (OUTLINE_STEP_PX * scale + OUTLINE_STEP_PER_RADIUS * outline_px)
                .max(OUTLINE_STEP_PER_BOX * pixels),
        ],
        outline_color: color,
        depth: [
            pixels * units,
            super::surface_mesh::depth_linearization(view),
            thin,
            0.0,
        ],
    })
}

/// The smallest depth step an outline marks, in logical pixels: a step
/// shallower than this (a gentle curve, a bump) is not a discontinuity.
const OUTLINE_STEP_PX: f32 = 2.0;
/// The step threshold's growth with the outline radius: a wider outline
/// compares farther neighbours, whose second difference on a curved face
/// is larger.
const OUTLINE_STEP_PER_RADIUS: f32 = 0.75;
/// The smallest step an outline marks as a fraction of the box's
/// half-diagonal in output pixels: a display parameter from the box, so
/// parts that touch (an atom against its bonded neighbour) are not each
/// outlined, while real depth gaps and silhouettes are.
const OUTLINE_STEP_PER_BOX: f32 = 0.02;

/// Group 0 of the pass: the depth (binding 0, multisampled on a
/// multisampled target) and the parameters (binding 1).
pub(crate) fn create_lighting_bind_group_layout(
    device: &wgpu::Device,
    sample_count: u32,
) -> wgpu::BindGroupLayout {
    crate::gpu_compile::bind_group_layout(
        device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy lighting bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: sample_count > 1,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        },
    )
}

/// The pass's module, layout and pipeline for one target.
pub(crate) struct LightingPipeline {
    pub(crate) bgl: wgpu::BindGroupLayout,
    pub(crate) pipeline: wgpu::RenderPipeline,
}

impl LightingPipeline {
    /// Compile the module and the pipeline for a `target_format` target of
    /// `sample_count`.
    pub(crate) fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy lighting post"),
                source: wgpu::ShaderSource::Wgsl(lighting_shader(sample_count).source().into()),
            },
        );
        let bgl = create_lighting_bind_group_layout(device, sample_count);
        let layout = RenderPipelineSpec::layout(device, "figgy lighting layout", &[Some(&bgl)]);
        let pipeline = RenderPipelineSpec {
            label: lighting_pipeline_label(sample_count),
            layout: &layout,
            shader: &shader,
            entries: ("vs_lighting", "fs_lighting"),
            buffers: &[],
            topology: wgpu::PrimitiveTopology::TriangleList,
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: sample_count,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            target: wgpu::ColorTargetState {
                format: target_format,
                // Colour: outline·ink + composite·(1 − a); alpha kept, so
                // the panel never turns translucent.
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            },
        }
        .create(device, cache);
        Self { bgl, pipeline }
    }

    /// Record the pass over a panel composite: `color` (the multisampled
    /// target, resolved into `resolve`, or the single-sample target),
    /// reading `depth` (the composite's depth-stencil), scissored to
    /// `scissor` (`x, y, width, height` in target pixels).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &self,
        device: &wgpu::Device,
        ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        resolve: Option<&wgpu::TextureView>,
        depth: &wgpu::Texture,
        params: &LightingParamsGpu,
        scissor: [u32; 4],
    ) {
        use wgpu::util::DeviceExt;
        let buffer = crate::gpu_memory::TrackedBuffer::new(
            ledger,
            crate::gpu_memory::GpuResourceKind::Uniform,
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("figgy lighting params"),
                contents: bytemuck::bytes_of(params),
                usage: wgpu::BufferUsages::UNIFORM,
            }),
        );
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor {
            label: Some("figgy lighting depth"),
            aspect: wgpu::TextureAspect::DepthOnly,
            ..Default::default()
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy lighting bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffer.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("panel lighting"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: if resolve.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            ..Default::default()
        });
        let [x, y, w, h] = scissor;
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
