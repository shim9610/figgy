//! A flat panel's composite as four 1-sample passes (#978).
//!
//! On an Apple GPU a 4x MSAA pass blends every fragment into four samples
//! of tile memory, which made a whole-view line of a million segments cost
//! an M4 about 400 ms. A flat panel's resident display is drawn there as
//! four 1-sample passes instead, pass `k` with its viewport moved by minus
//! [`centre::SAMPLE_OFFSETS`]`[k]` and its depth range set to
//! [`centre::PASS_DEPTH`]`[k]`, each into its own layer of one texture, and
//! averaged into the display as the resolve averages the samples. The
//! modules of such a device are compiled with the pixel-centre wrapper
//! (`data_render::centre`), so each pass holds what one sample of the 4x
//! target holds: coverage at the sample, shading at the pixel centre.
//!
//! The pipelines are a second [`TargetPipelines`] at one sample over the
//! renderer's own shader modules, created by the first panel drawn this way
//! and holding only what such panels draw with. Every other GPU never
//! creates any of it.

use super::*;
use crate::data_render::centre;

/// The four passes' pipelines and the average.
pub(in crate::renderer) struct FourPass {
    /// The one-sample pipelines of the renderer's shader set, against
    /// `format`.
    pub(in crate::renderer) pipelines: TargetPipelines,
    pub(in crate::renderer) format: wgpu::TextureFormat,
    average: FourPassAverage,
}

impl FourPass {
    pub(in crate::renderer) fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        pipelines: TargetPipelines,
        format: wgpu::TextureFormat,
    ) -> Self {
        Self {
            pipelines,
            format,
            average: FourPassAverage::new(device, cache, format),
        }
    }

    pub(in crate::renderer) fn average(&self) -> &FourPassAverage {
        &self.average
    }
}

/// The pass that averages the four layers into the panel's texture.
pub(in crate::renderer) struct FourPassAverage {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl FourPassAverage {
    pub(in crate::renderer) fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        format: wgpu::TextureFormat,
    ) -> Self {
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy four pass average shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("four_pass.wgsl").into()),
            },
        );
        let layout = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("figgy four pass average layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                }],
            },
        );
        let pipeline_layout = data_render::RenderPipelineSpec::layout(
            device,
            "figgy four pass average pipeline layout",
            &[Some(&layout)],
        );
        let pipeline = data_render::RenderPipelineSpec {
            label: "figgy four pass average pipeline",
            layout: &pipeline_layout,
            shader: &shader,
            entries: ("four_pass_vs", "four_pass_fs"),
            buffers: &[],
            topology: wgpu::PrimitiveTopology::TriangleList,
            depth_stencil: None,
            multisample: data_render::multisample_state(1),
            target: wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            },
        }
        .create(device, cache);
        Self { layout, pipeline }
    }

    /// Record the pass that writes the average of `passes`' four layers
    /// into `target` (the same size), inside `clip`; the rest of `target`
    /// is cleared.
    pub(in crate::renderer) fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        passes: &wgpu::Texture,
        target: &wgpu::TextureView,
        clip: Rect,
    ) {
        let layers = passes.create_view(&wgpu::TextureViewDescriptor {
            label: Some("figgy four pass layers"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy four pass average source"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&layers),
            }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("figgy four pass average"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if clip.width == 0 || clip.height == 0 {
            return;
        }
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The texture the four passes draw into: one sample, four layers in
/// `format`, one per pass, each the panel's size plus `PASS_MARGIN` on
/// every side ([`pass_origin`]). It holds what the 4x target
/// held, so it is charged as that target was.
pub(in crate::renderer) fn passes_texture(
    device: &wgpu::Device,
    ledger: &Arc<crate::gpu_memory::GpuLedger>,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
) -> TrackedTexture {
    TrackedTexture::new(
        ledger,
        GpuResourceKind::MsaaTarget,
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("panel four pass layers"),
            size: {
                let (width, height) = passes_extent((w, h));
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: PASSES,
                }
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }),
    )
}

/// The passes, one per sample of the 4x target they stand in for.
pub(in crate::renderer) const PASSES: u32 = centre::SAMPLE_OFFSETS.len() as u32;

/// The render target view of pass `k`'s layer.
pub(in crate::renderer) fn layer_view(passes: &wgpu::Texture, k: u32) -> wgpu::TextureView {
    passes.create_view(&wgpu::TextureViewDescriptor {
        label: Some("figgy four pass layer"),
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_array_layer: k,
        array_layer_count: Some(1),
        ..Default::default()
    })
}

/// Pass `k`'s viewport over a `(w, h)` composite: at [`pass_origin`],
/// inside its layer, its depth range the pass's one depth.
pub(in crate::renderer) fn pass_viewport(
    pass: &mut wgpu::RenderPass<'_>,
    (w, h): (u32, u32),
    k: usize,
) {
    let [x, y] = pass_origin(k);
    let depth = centre::PASS_DEPTH[k];
    pass.set_viewport(x, y, w as f32, h as f32, depth, depth);
}

/// Where pass `k`'s viewport starts in its layer: the panel's corner moved
/// by minus sample `k`'s offset, `PASS_MARGIN` pixels in, so the viewport
/// lies inside the layer, which is `2 * PASS_MARGIN` larger than the panel
/// each way (Safari drops a pass whose viewport leaves its target).
pub(in crate::renderer) fn pass_origin(k: usize) -> [f32; 2] {
    let [ox, oy] = centre::SAMPLE_OFFSETS[k];
    let margin = centre::PASS_MARGIN as f32;
    [margin - ox, margin - oy]
}

/// The size of each layer of a `(w, h)` panel's passes texture.
pub(in crate::renderer) fn passes_extent((w, h): (u32, u32)) -> (u32, u32) {
    (w + 2 * centre::PASS_MARGIN, h + 2 * centre::PASS_MARGIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pass's viewport lies inside its layer, as Safari requires
    /// (#978: a viewport left of the layer made Safari drop the pass), and
    /// is moved by exactly minus its sample's offset from the panel's
    /// corner `PASS_MARGIN` in, which the average reads back.
    #[test]
    fn every_pass_viewport_stays_inside_its_layer() {
        let margin = centre::PASS_MARGIN as f32;
        for (w, h) in [(1, 1), (2, 3), (360, 260), (1200, 700), (8192, 1)] {
            let (lw, lh) = passes_extent((w, h));
            for k in 0..PASSES as usize {
                let [x, y] = pass_origin(k);
                assert!(x >= 0.0 && y >= 0.0, "pass {k}: origin ({x}, {y})");
                assert!(
                    x + w as f32 <= lw as f32 && y + h as f32 <= lh as f32,
                    "pass {k}: viewport ({x}, {y}, {w}, {h}) leaves its {lw}x{lh} layer"
                );
                let [ox, oy] = centre::SAMPLE_OFFSETS[k];
                assert_eq!([x - margin, y - margin], [-ox, -oy], "pass {k}");
            }
        }
        // Even, so derivative quads keep the panel's pixel parity, and the
        // average and the wrapper's position read the same margin.
        assert_eq!(centre::PASS_MARGIN % 2, 0);
        assert!(
            include_str!("four_pass.wgsl").contains("vec2<i32>(position.xy) + vec2<i32>(2, 2)")
                && centre::PASS_MARGIN == 2,
            "four_pass.wgsl reads the layers at the margin"
        );
    }
}
