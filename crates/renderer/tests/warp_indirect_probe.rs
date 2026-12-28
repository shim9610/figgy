//! Throwaway WARP probe (never merged): plain wgpu draws that narrow which
//! indirect draws lose their output on WARP 1.0.21+.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/gpu.rs"]
mod test_gpu;

const SIZE: u32 = 64;
const N: u32 = 16;

const SHADER: &str = r#"
struct Out { @builtin(position) pos: vec4<f32> };
@group(0) @binding(0) var<storage, read> cells: array<u32>;

fn quad(corner: u32, cell: u32) -> vec4<f32> {
    var c = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
                                vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    let k = cell % 16u;
    let g = vec2<f32>(f32(k % 4u), f32(k / 4u));
    let p = (g + 0.25 + c[corner] * 0.5) / 4.0 * 2.0 - 1.0;
    return vec4<f32>(p, 0.0, 1.0);
}
@vertex fn vs_plain(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    return Out(quad(v % 6u, i));
}
// The cell comes from a storage buffer: a wrong or stale read moves quads.
@vertex fn vs_storage(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    let cell = cells[4u + (i % 16u)];
    if (cell == 0u) { return Out(vec4<f32>(2.0, 2.0, 0.0, 1.0)); }
    return Out(quad(v % 6u, cell - 1u));
}
@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(1.0, 1.0, 1.0, 1.0); }

// Like the star pass: four groups, a uniform with a dynamic offset in group
// 1, a texture in group 2, the cells in group 3.
struct Heavy { scale: vec4<f32> };
@group(1) @binding(0) var<uniform> heavy: Heavy;
@group(2) @binding(0) var heavy_tex: texture_2d<f32>;
@group(3) @binding(0) var<storage, read> heavy_cells: array<u32>;
@vertex fn vs_heavy(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    let cell = heavy_cells[4u + (i % 16u)] + cells[0] * 0u;
    let t = textureLoad(heavy_tex, vec2<i32>(0, 0), 0).r;
    if (cell == 0u || heavy.scale.x != 1.0 || t < 0.5) { return Out(vec4<f32>(2.0, 2.0, 0.0, 1.0)); }
    return Out(quad(v % 6u, cell - 1u));
}

// args[0..4] = draw args, args[4..20] = cell + 1 per instance.
@group(0) @binding(0) var<storage, read_write> out_words: array<u32>;
@group(0) @binding(1) var<uniform> want: vec4<u32>;
@compute @workgroup_size(1) fn write_args() {
    out_words[0] = want.x; out_words[1] = want.y; out_words[2] = 0u; out_words[3] = 0u;
}
@compute @workgroup_size(16) fn write_cells(@builtin(local_invocation_index) i: u32) {
    out_words[4u + i] = i + 1u;
}
"#;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Draw {
    Direct,
    Indirect,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Writer {
    Cpu,
    ComputeSameEncoder,
    ComputeEarlierSubmit,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Vs {
    Plain,
    /// Cells in a buffer of their own.
    Storage,
    /// Cells after the args, in the indirect buffer itself (map labels).
    StorageInArgsBuffer,
    /// Four bind groups, a dynamic-offset uniform and a texture.
    Heavy,
}

#[derive(Clone, Copy, Debug)]
struct Case {
    draw: Draw,
    args: Writer,
    cells: Writer,
    vs: Vs,
    /// A direct draw with another pipeline before / after in the same pass.
    other_before: bool,
    other_after: bool,
    instances: u32,
}

fn compute_pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, entry: &str) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

fn run(device: &wgpu::Device, queue: &wgpu::Queue, case: Case) -> usize {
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
    let render = |entry: &str| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(entry),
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
        })
    };
    let main = if case.vs == Vs::Heavy {
        heavy_pipeline(device, &module)
    } else {
        render(if case.vs == Vs::Plain { "vs_plain" } else { "vs_storage" })
    };
    let other = render("vs_storage");
    let usage = wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
    let make = || {
        device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 80, usage, mapped_at_creation: false })
    };
    let args_buf = make();
    let cells_own = make();
    let cells_buf = if case.vs == Vs::StorageInArgsBuffer { &args_buf } else { &cells_own };
    // A separate cells buffer for the "other" draw: one quad in cell 0.
    let other_cells = make();
    let mut one = vec![0u32; 20];
    one[4] = 1;
    queue.write_buffer(&other_cells, 0, bytemuck_words(&one).as_slice());
    let want = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let args_words = [6u32, case.instances, 0, 0];
    queue.write_buffer(&want, 0, bytemuck_words(&args_words).as_slice());
    let cell_words: Vec<u32> = (0..16).map(|i| i + 1).collect();
    if case.args == Writer::Cpu {
        queue.write_buffer(&args_buf, 0, bytemuck_words(&args_words).as_slice());
    }
    if case.cells == Writer::Cpu {
        queue.write_buffer(cells_buf, 16, bytemuck_words(&cell_words).as_slice());
    }
    let args_cp = compute_pipeline(device, &module, "write_args");
    let cells_cp = compute_pipeline(device, &module, "write_cells");
    let args_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &args_cp.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: args_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: want.as_entire_binding() },
        ],
    });
    let cells_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &cells_cp.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: cells_buf.as_entire_binding() }],
    });
    let encode_compute = |e: &mut wgpu::CommandEncoder, which: Writer| {
        let mut pass = e.begin_compute_pass(&Default::default());
        if case.args == which {
            pass.set_pipeline(&args_cp);
            pass.set_bind_group(0, &args_bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        if case.cells == which && case.vs != Vs::Plain {
            pass.set_pipeline(&cells_cp);
            pass.set_bind_group(0, &cells_bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
    };
    {
        let mut e = device.create_command_encoder(&Default::default());
        encode_compute(&mut e, Writer::ComputeEarlierSubmit);
        queue.submit([e.finish()]);
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (SIZE * SIZE * 4) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut e = device.create_command_encoder(&Default::default());
    encode_compute(&mut e, Writer::ComputeSameEncoder);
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
        let other_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &other.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: other_cells.as_entire_binding() }],
        });
        let draw_other = |pass: &mut wgpu::RenderPass<'_>| {
            pass.set_pipeline(&other);
            pass.set_bind_group(0, &other_bg, &[]);
            pass.draw(0..6, 0..1);
        };
        if case.other_before {
            draw_other(&mut pass);
        }
        pass.set_pipeline(&main);
        let heavy_groups;
        if case.vs == Vs::Heavy {
            heavy_groups = heavy_bind_groups(device, queue, &main, cells_buf, &other_cells);
            pass.set_bind_group(0, &heavy_groups.0, &[]);
            pass.set_bind_group(1, &heavy_groups.1, &[256]);
            pass.set_bind_group(2, &heavy_groups.2, &[]);
            pass.set_bind_group(3, &heavy_groups.3, &[]);
        } else if case.vs != Vs::Plain {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &main.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: cells_buf.as_entire_binding() }],
            });
            pass.set_bind_group(0, &bg, &[]);
        }
        match case.draw {
            Draw::Direct => pass.draw(0..6, 0..case.instances),
            Draw::Indirect => pass.draw_indirect(&args_buf, 0),
        }
        if case.other_after {
            draw_other(&mut pass);
        }
    }
    e.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE * 4), rows_per_image: None },
        },
        wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
    );
    queue.submit([e.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = readback.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(4).filter(|p| p[0] > 128).count()
}

fn heavy_pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule) -> wgpu::RenderPipeline {
    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
    let v = wgpu::ShaderStages::VERTEX;
    let storage = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only: true },
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let layouts = [
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[entry(0, v, storage)] }),
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[entry(0, v, wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: None,
            })],
        }),
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[entry(0, v, wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            })],
        }),
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[entry(0, v, storage)] }),
    ];
    let refs: Vec<Option<&wgpu::BindGroupLayout>> = layouts.iter().map(Some).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &refs,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_heavy"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn heavy_bind_groups(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::RenderPipeline,
    cells: &wgpu::Buffer,
    other: &wgpu::Buffer,
) -> (wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup) {
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 512,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&uniform, 256, bytemuck_words(&[1.0f32.to_bits(), 0, 0, 0]).as_slice());
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &[255, 255, 255, 255],
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: None },
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    let tview = texture.create_view(&Default::default());
    let bg = |group: u32, resource: wgpu::BindingResource<'_>| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(group),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource }],
        })
    };
    (
        bg(0, other.as_entire_binding()),
        bg(1, wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &uniform, offset: 0, size: wgpu::BufferSize::new(16) })),
        bg(2, wgpu::BindingResource::TextureView(&tview)),
        bg(3, cells.as_entire_binding()),
    )
}

fn bytemuck_words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[test]
fn indirect_probe() {
    let (device, queue) = test_gpu::device();
    let base = Case {
        draw: Draw::Indirect,
        args: Writer::ComputeSameEncoder,
        cells: Writer::ComputeSameEncoder,
        vs: Vs::Storage,
        other_before: false,
        other_after: false,
        instances: N,
    };
    let mut cases = Vec::new();
    for draw in [Draw::Direct, Draw::Indirect] {
        for vs in [Vs::Plain, Vs::Storage, Vs::StorageInArgsBuffer] {
            for args in [Writer::Cpu, Writer::ComputeSameEncoder, Writer::ComputeEarlierSubmit] {
                for cells in [Writer::Cpu, Writer::ComputeSameEncoder, Writer::ComputeEarlierSubmit] {
                    if vs == Vs::Plain && cells != Writer::Cpu {
                        continue;
                    }
                    if vs == Vs::StorageInArgsBuffer && cells != args {
                        continue;
                    }
                    if draw == Draw::Direct && args != Writer::Cpu {
                        continue;
                    }
                    cases.push(Case { draw, vs, args, cells, ..base });
                }
            }
        }
    }
    for (before, after) in [(true, false), (false, true), (true, true)] {
        cases.push(Case { other_before: before, other_after: after, ..base });
        cases.push(Case { other_before: before, other_after: after, vs: Vs::Plain, cells: Writer::Cpu, ..base });
    }
    cases.push(Case { instances: 100_000, ..base });
    for args in [Writer::Cpu, Writer::ComputeSameEncoder] {
        for cells in [Writer::Cpu, Writer::ComputeSameEncoder] {
            for draw in [Draw::Direct, Draw::Indirect] {
                if draw == Draw::Direct && args != Writer::Cpu {
                    continue;
                }
                cases.push(Case { draw, args, cells, vs: Vs::Heavy, ..base });
            }
        }
    }
    for case in cases {
        let lit = run(&device, &queue, case);
        let expect = 16 * 64 + if case.other_before || case.other_after { 0 } else { 0 };
        let mark = if lit == expect { "ok" } else { "WRONG" };
        eprintln!(
            "PROBE {mark} {:?} vs={:?} args={:?} cells={:?} before={} after={} n={}: {lit} lit (expect {expect})",
            case.draw, case.vs, case.args, case.cells, case.other_before, case.other_after, case.instances
        );
    }
}

const MULTI_SHADER: &str = r#"
struct Out { @builtin(position) pos: vec4<f32> };
@group(0) @binding(0) var<uniform> base: vec4<u32>;
@vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    var c = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
                                vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    let k = (base.x + i) % 16u;
    let g = vec2<f32>(f32(k % 4u), f32(k / 4u));
    let p = (g + 0.25 + c[v % 6u] * 0.5) / 4.0 * 2.0 - 1.0;
    return Out(vec4<f32>(p, 0.0, 1.0));
}
@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(1.0, 1.0, 1.0, 1.0); }
@group(0) @binding(0) var<storage, read_write> out_args: array<u32>;
@group(0) @binding(1) var<uniform> want: vec4<u32>;
@compute @workgroup_size(1) fn write_args() {
    out_args[want.z] = 6u; out_args[want.z + 1u] = want.y; out_args[want.z + 2u] = 0u; out_args[want.z + 3u] = 0u;
}
"#;

/// `draws` indirect draws of 4 instances each (cells 4k..4k+3), args written
/// by compute: in one pass or one pass each, args in one buffer at offsets or
/// in a buffer each.
fn run_multi(device: &wgpu::Device, queue: &wgpu::Queue, draws: u32, passes_each: bool, shared_args: bool, compute_writes: bool, split: bool) -> usize {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(MULTI_SHADER.into()),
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
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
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
    let cp = compute_pipeline(device, &module, "write_args");
    let usage = wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
    let shared = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16 * draws as u64, usage, mapped_at_creation: false });
    let own: Vec<wgpu::Buffer> = (0..draws)
        .map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage, mapped_at_creation: false }))
        .collect();
    let mut ec = device.create_command_encoder(&Default::default());
    let mut e = device.create_command_encoder(&Default::default());
    let mut keep = Vec::new();
    for k in 0..draws {
        let (buf, word) = if shared_args { (&shared, 4 * k) } else { (&own[k as usize], 0) };
        let words = [6u32, 4, 0, 0];
        if compute_writes {
            let want = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            queue.write_buffer(&want, 0, &bytemuck_words(&[0, 4, word, 0]));
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &cp.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: want.as_entire_binding() },
                ],
            });
            let enc = if split { &mut ec } else { &mut e };
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&cp);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);
            drop(pass);
            keep.push(want);
        } else {
            queue.write_buffer(buf, 4 * word as u64, &bytemuck_words(&words));
        }
    }
    let bases: Vec<wgpu::BindGroup> = (0..draws)
        .map(|k| {
            let b = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            queue.write_buffer(&b, 0, &bytemuck_words(&[4 * k, 0, 0, 0]));
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
            });
            keep.push(b);
            bg
        })
        .collect();
    let begin = |e: &mut wgpu::CommandEncoder, clear: bool| -> wgpu::RenderPass<'static> {
        e.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        })
        .forget_lifetime()
    };
    if passes_each {
        for k in 0..draws {
            let mut pass = begin(&mut e, k == 0);
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bases[k as usize], &[]);
            let (buf, off) = if shared_args { (&shared, 16 * k as u64) } else { (&own[k as usize], 0) };
            pass.draw_indirect(buf, off);
        }
    } else {
        let mut pass = begin(&mut e, true);
        pass.set_pipeline(&pipeline);
        for k in 0..draws {
            pass.set_bind_group(0, &bases[k as usize], &[]);
            let (buf, off) = if shared_args { (&shared, 16 * k as u64) } else { (&own[k as usize], 0) };
            pass.draw_indirect(buf, off);
        }
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (SIZE * SIZE * 4) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    e.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE * 4), rows_per_image: None },
        },
        wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
    );
    queue.submit([ec.finish(), e.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = readback.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(4).filter(|p| p[0] > 128).count()
}

#[test]
fn multi_indirect_probe() {
    let (device, queue) = test_gpu::device();
    for (compute_writes, split) in [(false, false), (true, false), (true, true)] {
        for passes_each in [false, true] {
            for shared_args in [false, true] {
                // Twice: the second frame reuses nothing but the device.
                for frame in 0..2 {
                    let lit = run_multi(&device, &queue, 4, passes_each, shared_args, compute_writes, split);
                    let mark = if lit == 1024 { "ok" } else { "WRONG" };
                    eprintln!("PROBE {mark} multi frame={frame} compute_writes={compute_writes} split_encoder={split} passes_each={passes_each} shared_args={shared_args}: {lit} lit (expect 1024)");
                }
            }
        }
    }
}
