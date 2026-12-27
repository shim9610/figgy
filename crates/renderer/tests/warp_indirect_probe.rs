//! Throwaway WARP probe (never merged): plain wgpu draws whose instance
//! count comes from an indirect buffer written by the CPU or by a compute
//! pass, against a direct draw.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/gpu.rs"]
mod test_gpu;

const SIZE: u32 = 64;
const N: u32 = 16;

const SHADER: &str = r#"
struct Out { @builtin(position) pos: vec4<f32> };
fn quad(corner: u32, cell: u32) -> vec4<f32> {
    var c = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
                                vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    let k = cell % 16u;
    let g = vec2<f32>(f32(k % 4u), f32(k / 4u));
    let p = (g + 0.25 + c[corner] * 0.5) / 4.0 * 2.0 - 1.0;
    return vec4<f32>(p, 0.0, 1.0);
}
@vertex fn vs_instanced(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    return Out(quad(v % 6u, i));
}
@vertex fn vs_flat(@builtin(vertex_index) v: u32) -> Out {
    return Out(quad(v % 6u, v / 6u));
}
@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(1.0, 1.0, 1.0, 1.0); }

@group(0) @binding(0) var<storage, read_write> args: array<u32>;
@group(0) @binding(1) var<uniform> want: vec4<u32>;
@compute @workgroup_size(1) fn write_args() {
    args[0] = want.x; args[1] = want.y; args[2] = 0u; args[3] = 0u;
}
"#;

#[derive(Clone, Copy, Debug)]
enum Args {
    Direct,
    Cpu,
    Compute,
    ComputeEarlierSubmit,
}

fn run(device: &wgpu::Device, queue: &wgpu::Queue, args: Args, instanced: bool, n: u32) -> usize {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(if instanced { "vs_instanced" } else { "vs_flat" }),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let (vertices, instances) = if instanced { (6, n) } else { (6 * n, 1) };
    let indirect = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16,
        usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let want = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let words = [vertices, instances, 0u32, 0u32];
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    queue.write_buffer(&want, 0, &bytes);
    if matches!(args, Args::Cpu) {
        queue.write_buffer(&indirect, 0, &bytes);
    }
    let compute = || {
        let cp = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("write_args"),
            compilation_options: Default::default(),
            cache: None,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &cp.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: indirect.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: want.as_entire_binding() },
            ],
        });
        (cp, bg)
    };
    if matches!(args, Args::ComputeEarlierSubmit) {
        let (cp, bg) = compute();
        let mut e = device.create_command_encoder(&Default::default());
        {
            let mut pass = e.begin_compute_pass(&Default::default());
            pass.set_pipeline(&cp);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        queue.submit([e.finish()]);
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (SIZE * SIZE * 4) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut e = device.create_command_encoder(&Default::default());
    if matches!(args, Args::Compute) {
        let (cp, bg) = compute();
        let mut pass = e.begin_compute_pass(&Default::default());
        pass.set_pipeline(&cp);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    {
        let mut pass = e.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        match args {
            Args::Direct => pass.draw(0..vertices, 0..instances),
            _ => pass.draw_indirect(&indirect, 0),
        }
    }
    e.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE * 4),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
    );
    queue.submit([e.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = readback.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(4).filter(|p| p[0] > 128).count()
}

#[test]
fn indirect_probe() {
    let (device, queue) = test_gpu::device();
    for n in [N, 100_000] {
        for instanced in [true, false] {
            for args in [Args::Direct, Args::Cpu, Args::Compute, Args::ComputeEarlierSubmit] {
                let lit = run(&device, &queue, args, instanced, n);
                eprintln!(
                    "PROBE indirect n={n} {} {:?}: {lit} lit pixels (expect {})",
                    if instanced { "instanced" } else { "flat" },
                    args,
                    N * 8 * 8
                );
            }
        }
    }
}
