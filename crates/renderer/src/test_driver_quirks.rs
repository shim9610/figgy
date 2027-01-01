//! Driver defects the tests measure, so a test limits itself to what the
//! driver draws right instead of widening a tolerance for every backend.

/// Whether a 4x multisampled draw on `device` writes samples of the pixels
/// one row above and one column left of its scissor rectangle.
///
/// Ubuntu 24.04's llvmpipe (mesa-vulkan-drivers 25.2.8-0ubuntu0.24.04.5,
/// LLVM 20.1.2, the lavapipe CI's vulkan jobs run) does: one red fullscreen
/// triangle drawn at 4x under the scissor (30, 20, 120, 90) of a 240x180
/// target tints the 211 pixels of row 19 (x 29 to 149) and column 29 (y 19
/// to 109) with a quarter of its colour, one sample of four, with or
/// without a viewport past the target. At 1 sample it touches none, and
/// neither does a later lavapipe build, DX12 (WARP) or Metal. The WebGPU
/// specification discards every fragment outside the scissor.
pub(crate) fn msaa_scissor_leaks(device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
    const SIZE: (u32, u32) = (16, 16);
    const SCISSOR: [u32; 4] = [4, 4, 8, 8];
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("msaa scissor probe"),
        source: wgpu::ShaderSource::Wgsl(
            "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                 let p = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
                 return vec4(p[i], 0.0, 1.0);
             }
             @fragment fn fs() -> @location(0) vec4<f32> { return vec4(1.0, 0.0, 0.0, 1.0); }"
                .into(),
        ),
    });
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("msaa scissor probe"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: 4,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    });
    let texture = |samples: u32, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("msaa scissor probe"),
            size: wgpu::Extent3d {
                width: SIZE.0,
                height: SIZE.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let samples = texture(4, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let resolved = texture(
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("msaa scissor probe"),
        size: 256 * u64::from(SIZE.1),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let view = samples.create_view(&Default::default());
        let resolve = resolved.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("msaa scissor probe"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: Some(&resolve),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            ..Default::default()
        });
        let [x, y, w, h] = SCISSOR;
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(&pipeline);
        pass.draw(0..3, 0..1);
    }
    encoder.copy_texture_to_buffer(
        resolved.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256),
                rows_per_image: Some(SIZE.1),
            },
        },
        resolved.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    let [x, y, w, h] = SCISSOR;
    (0..SIZE.1).any(|py| {
        (0..SIZE.0).any(|px| {
            let inside = (x..x + w).contains(&px) && (y..y + h).contains(&py);
            let at = (py * 256 + px * 4) as usize;
            !inside && data[at + 3] != 0
        })
    })
}

/// The pixels a draw under `scissor` writes on a driver whose 4x draws
/// leak ([`msaa_scissor_leaks`]): the row above it and the column left of
/// it, each with the corner, as `(x, y)`.
pub(crate) fn msaa_scissor_leak_pixels(
    scissor: crate::layout::Rect,
) -> impl Iterator<Item = (u32, u32)> {
    let crate::layout::Rect {
        x,
        y,
        width,
        height,
    } = scissor;
    let row = (y > 0).then(|| (x.saturating_sub(1)..x + width).map(move |px| (px, y - 1)));
    let column = (x > 0).then(|| (y..y + height).map(move |py| (x - 1, py)));
    row.into_iter()
        .flatten()
        .chain(column.into_iter().flatten())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_leak_pixels_are_the_row_above_and_the_column_left() {
        let r = crate::layout::Rect {
            x: 30,
            y: 20,
            width: 120,
            height: 90,
        };
        let pixels: Vec<_> = super::msaa_scissor_leak_pixels(r).collect();
        assert_eq!(pixels.len(), 211);
        assert!(pixels.contains(&(29, 19)) && pixels.contains(&(149, 19)));
        assert!(pixels.contains(&(29, 109)) && !pixels.contains(&(29, 110)));
    }
}
