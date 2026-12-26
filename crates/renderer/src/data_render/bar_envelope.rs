//! GPU-only subpixel histogram envelope, prepared before painting.
// Without the `bar` feature (#620) no histogram is drawn: the pipelines are
// never built, and only the types and the label remain.
#![cfg_attr(not(feature = "bar"), allow(dead_code, unused_imports))]
use super::*;
use crate::gpu_memory::{
    ChargeTally, GpuLedger, GpuResourceKind, SharedCharge, charged_buffer, charged_buffer_init,
};
use std::sync::Arc;

/// The label of the envelope's compute pipeline.
pub(crate) const ENVELOPE_SCAN_LABEL: &str = "histogram pixel maxima";

pub(crate) struct Pipelines {
    compute: wgpu::ComputePipeline,
    render: wgpu::RenderPipeline,
    compute_layout: wgpu::BindGroupLayout,
    render_layout: wgpu::BindGroupLayout,
    map_layout: wgpu::BindGroupLayout,
}

#[derive(Clone)]
pub struct Snapshot {
    pipeline: wgpu::RenderPipeline,
    data: wgpu::BindGroup,
    map: wgpu::BindGroup,
    pixels: u32,
    /// The params uniform and the winners `data` binds (handles to the
    /// same buffers): the vector export's envelope emit (#752) binds them
    /// beside its output.
    params: wgpu::Buffer,
    winners: wgpu::Buffer,
    _charge: SharedCharge,
}

impl Pipelines {
    #[cfg(feature = "bar")]
    pub(crate) fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        shader: &wgpu::ShaderModule,
        transform: &wgpu::BindGroupLayout,
        style: &wgpu::BindGroupLayout,
        map: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let make_layout = |compute: bool| {
            let visibility = if compute {
                wgpu::ShaderStages::COMPUTE
            } else {
                wgpu::ShaderStages::VERTEX
            };
            let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty: wgpu::BindingType::Buffer {
                    ty,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            };
            crate::gpu_compile::bind_group_layout(
                &device,
                &wgpu::BindGroupLayoutDescriptor {
                    label: Some("histogram envelope data"),
                    entries: &[
                        buffer(0, wgpu::BufferBindingType::Storage { read_only: true }),
                        buffer(1, wgpu::BufferBindingType::Uniform),
                        buffer(
                            if compute { 3 } else { 2 },
                            wgpu::BufferBindingType::Storage {
                                read_only: !compute,
                            },
                        ),
                    ],
                },
            )
        };
        let compute_layout = make_layout(true);
        let render_layout = make_layout(false);
        let layout = |last: &wgpu::BindGroupLayout| {
            crate::gpu_compile::pipeline_layout(
                &device,
                &wgpu::PipelineLayoutDescriptor {
                    label: Some("histogram envelope pipeline layout"),
                    bind_group_layouts: &[Some(transform), Some(style), Some(map), Some(last)],
                    immediate_size: 0,
                },
            )
        };
        let compute = crate::gpu_compile::compute_pipeline(
            &device,
            cache,
            &wgpu::ComputePipelineDescriptor {
                label: Some(ENVELOPE_SCAN_LABEL),
                layout: Some(&layout(&compute_layout)),
                module: shader,
                entry_point: Some("reduce_bar_envelope"),
                compilation_options: Default::default(),
                cache: None,
            },
        );
        let render_pipeline_layout = layout(&render_layout);
        let render = RenderPipelineSpec {
            label: "histogram envelope fill",
            layout: &render_pipeline_layout,
            shader,
            entries: ("vs_bar_envelope", "fs_bar_envelope"),
            buffers: &[],
            topology: wgpu::PrimitiveTopology::TriangleList,
            depth_stencil: None,
            multisample: multisample_state(samples),
            target: blended_target(format, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        }
        .create(device, cache);
        Self {
            compute,
            render,
            compute_layout,
            render_layout,
            map_layout: map.clone(),
        }
    }

    #[cfg(feature = "bar")]
    pub(crate) fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ledger: &Arc<GpuLedger>,
        pool: &wgpu::Buffer,
        edges: ColumnHandle,
        values: ColumnHandle,
        pixels: u32,
        transform: &wgpu::BindGroup,
        style: &wgpu::BindGroup,
        style_map: Option<&wgpu::BindGroup>,
    ) -> crate::Result<Snapshot> {
        let tally = ChargeTally::default();
        let pixels = pixels.max(1);
        let count = bar_instance_count(edges.len_values, values.len_values);
        let params = [
            (edges.byte_range().start / 8) as u32,
            (values.byte_range().start / 8) as u32,
            count,
            pixels,
        ];
        let uniform = charged_buffer_init(
            &tally,
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("histogram envelope params"),
                contents: bytemuck::cast_slice(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            },
        )?;
        let winners = charged_buffer(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some("histogram envelope winners"),
                size: u64::from(pixels) * 4,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            },
        )?;
        let bg = |layout: &wgpu::BindGroupLayout, binding| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("histogram envelope data"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: pool.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding,
                        resource: winners.as_entire_binding(),
                    },
                ],
            })
        };
        let compute_data = bg(&self.compute_layout, 3);
        let data = bg(&self.render_layout, 2);
        let map = match style_map {
            Some(map) => map.clone(),
            None => create_bar_style_map_with_slots(device, &self.map_layout, &[], &[])?.bind_group,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("histogram envelope preparation"),
        });
        if count != 0 {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("histogram envelope reduction"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.compute);
            pass.set_bind_group(0, transform, &[]);
            pass.set_bind_group(1, style, &[]);
            pass.set_bind_group(2, &map, &[]);
            pass.set_bind_group(3, &compute_data, &[]);
            let groups = count.div_ceil(64);
            pass.dispatch_workgroups(groups.min(65535), groups.div_ceil(65535), 1);
        }
        queue.submit([encoder.finish()]);
        Ok(Snapshot {
            pipeline: self.render.clone(),
            data,
            map,
            pixels,
            params: uniform,
            winners,
            _charge: Arc::new(tally.into_charge(ledger, GpuResourceKind::Uniform)),
        })
    }
}

impl Snapshot {
    /// The pixel columns the envelope covers: one winner each.
    pub(crate) fn pixels(&self) -> u32 {
        self.pixels
    }

    /// The style map the envelope resolves its winners' styles with.
    pub(crate) fn style_map(&self) -> &wgpu::BindGroup {
        &self.map
    }

    /// The params uniform and the winners buffer.
    pub(crate) fn buffers(&self) -> (&wgpu::Buffer, &wgpu::Buffer) {
        (&self.params, &self.winners)
    }

    pub(crate) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        transform: &wgpu::BindGroup,
        style: &wgpu::BindGroup,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, transform, &[]);
        pass.set_bind_group(1, style, &[]);
        pass.set_bind_group(2, &self.map, &[]);
        pass.set_bind_group(3, &self.data, &[]);
        pass.draw(0..6, 0..self.pixels);
    }
}
