//! TEMPORARY probe for the WARP device loss after #922; not for merging.
//! Each shader variant builds its pipelines in its own process, so one
//! lost device cannot hide the next result.

#[path = "support/gpu.rs"]
mod test_gpu;

const VARIANTS: [(&str, &str); 5] = [
    ("a_827", include_str!("warp_probe/a_827.wgsl")),
    ("b_922", include_str!("warp_probe/b_922.wgsl")),
    ("c_now", include_str!("warp_probe/c_now.wgsl")),
    ("d_fixed", include_str!("warp_probe/d_fixed.wgsl")),
    ("e_const", include_str!("warp_probe/e_const.wgsl")),
];

fn alive(device: &wgpu::Device) -> bool {
    use wgpu::util::DeviceExt;
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let _ = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &[0; 16],
        usage: wgpu::BufferUsages::UNIFORM,
    });
    test_gpu::block_on(scope.pop()).is_none()
}

#[test]
fn probe_all() {
    let exe = std::env::current_exe().unwrap();
    for (name, _) in VARIANTS {
        let out = std::process::Command::new(&exe)
            .args(["probe_one", "--exact", "--nocapture", "--test-threads=1"])
            .env("WARP_PROBE_VARIANT", name)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr).into_owned()
            + &String::from_utf8_lossy(&out.stdout);
        for line in text.lines().filter(|l| l.contains("WARP PROBE") || l.contains("panicked") || l.contains("Error")) {
            eprintln!("{line}");
        }
        eprintln!("WARP PROBE {name}: process exit {:?}", out.status);
    }
}

#[test]
fn probe_one() {
    let Ok(want) = std::env::var("WARP_PROBE_VARIANT") else {
        return;
    };
    let (name, source) = VARIANTS.into_iter().find(|v| v.0 == want).unwrap();
    let instance = test_gpu::instance();
    let adapter = test_gpu::adapter(&instance);
    let (device, _queue) = test_gpu::request_device(
        &adapter,
        &wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        },
    );
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(name),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let module_error = test_gpu::block_on(errors.pop());
    eprintln!("WARP PROBE {name}: module error {module_error:?}, alive {}", alive(&device));
    for fs in ["fs_main", "fs_field_cell_style"] {
        let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let _pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let error = test_gpu::block_on(errors.pop());
        eprintln!("WARP PROBE {name} {fs}: error {error:?}, alive {}", alive(&device));
    }
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let _compute = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("pick"),
        layout: None,
        module: &module,
        entry_point: Some("pick_field_cell_style"),
        compilation_options: Default::default(),
        cache: None,
    });
    let error = test_gpu::block_on(errors.pop());
    eprintln!("WARP PROBE {name} pick_field_cell_style: error {error:?}, alive {}", alive(&device));
}
