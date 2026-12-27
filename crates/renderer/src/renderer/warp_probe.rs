//! TEMPORARY probe for the WARP device loss after #922; not for merging.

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
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM,
        mapped_at_creation: false,
    });
    let _ = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &[0; 16],
        usage: wgpu::BufferUsages::UNIFORM,
    });
    drop(buffer);
    crate::test_gpu::block_on(scope.pop()).is_none()
}

#[test]
fn warp_probe_field_cell_style() {
    for (name, source) in VARIANTS {
        let instance = crate::test_gpu::instance();
        let adapter = crate::test_gpu::adapter(&instance);
        let (device, _queue) = crate::test_gpu::request_device(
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
        let module_error = crate::test_gpu::block_on(errors.pop());
        eprintln!("WARP PROBE {name}: module error {module_error:?}, alive {}", alive(&device));
        for (vs, fs) in [("vs_main", "fs_main"), ("vs_main", "fs_field_cell_style")] {
            let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let _pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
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
            let error = crate::test_gpu::block_on(errors.pop());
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
        let error = crate::test_gpu::block_on(errors.pop());
        eprintln!("WARP PROBE {name} pick_field_cell_style: error {error:?}, alive {}", alive(&device));
    }
}
