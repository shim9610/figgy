//! Map exports: the frame rendered at four samples per pixel into its own
//! target, resolved, and read back as straight-alpha RGBA8.

use crate::RasterImage;
use crate::annotation::BoundedAnnotationFrame;
use crate::gpu_memory::{GpuResourceKind, TrackedBuffer, TrackedTexture};
use crate::gpu_readback::{GpuReadback, ReadbackError};

use super::create::EXPORT_SAMPLES;
use super::{MapCache, MapError, MapFrame};

/// An export's submitted work and the resources it keeps alive until its
/// readback completes.
pub(crate) struct MapRgbaJob {
    readback: GpuReadback,
    size: (u32, u32),
    stride: u64,
    _targets: [TrackedTexture; 2],
    _buffer: TrackedBuffer,
    #[cfg(target_arch = "wasm32")]
    scopes: Option<crate::renderer::BrowserErrorScopes>,
}

/// A readback failure as the map chart reports it.
pub(super) fn readback_error(error: ReadbackError) -> crate::FiggyError {
    match error {
        ReadbackError::Poll(error) | ReadbackError::Health(error) => error,
        ReadbackError::Canceled(error) => MapError::Gpu(error.to_string()).into(),
        ReadbackError::Map(error) => MapError::Gpu(error.to_string()).into(),
        ReadbackError::Range(error) => MapError::Gpu(error.to_string()).into(),
    }
}

/// A submitted map export (#722): its job and handles onto the device, so
/// the readback needs no borrow of the renderer.
pub(crate) struct MapTicket {
    job: MapRgbaJob,
    gpu: crate::RendererDevice,
    format: wgpu::TextureFormat,
}

impl MapTicket {
    /// Wait for the map, read the image and end the export as
    /// [`MapCache::render_rgba`] does.
    pub(crate) async fn resolve(mut self) -> crate::Result<RasterImage> {
        let waited = self.job.readback.wait().await.map_err(readback_error);
        self.end(waited)
    }

    /// [`Self::resolve`], polling the device on this thread.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn resolve_blocking(mut self) -> crate::Result<RasterImage> {
        let waited = self.job.readback.wait_blocking().map_err(readback_error);
        self.end(waited)
    }

    fn end(self, waited: crate::Result<()>) -> crate::Result<RasterImage> {
        let result = waited.and_then(|()| finish(self.job, self.format));
        end(&self.gpu, result)
    }
}

/// The export's work is done and its resources dropped: end the frame, and
/// fail on a GPU error that reached the device meanwhile.
fn end(
    gpu: &crate::RendererDevice,
    result: crate::Result<RasterImage>,
) -> crate::Result<RasterImage> {
    crate::renderer::retire_on_completion(gpu.ledger(), gpu.queue());
    let image = result?;
    gpu.health().check()?;
    Ok(image)
}

impl MapCache {
    /// Render `frame` over `clear`, submit it and return the ticket that
    /// reads it back (#722). A map chart waits for no background compile.
    pub(crate) fn begin_rgba(
        &self,
        frame: &MapFrame,
        layer: &BoundedAnnotationFrame,
        clear: crate::Color,
    ) -> crate::Result<crate::ExportTicket> {
        self.gpu().health().check()?;
        #[cfg(not(target_arch = "wasm32"))]
        let job = crate::renderer::native_export_scoped_blocking(
            self.gpu().device(),
            || self.submit(frame, layer, clear),
            std::convert::identity,
        )?;
        #[cfg(target_arch = "wasm32")]
        let mut job = self.submit(frame, layer, clear)?;
        #[cfg(target_arch = "wasm32")]
        let draw = job
            .scopes
            .take()
            .map(crate::renderer::BrowserErrorScopes::request_all);
        let ticket = MapTicket {
            job,
            gpu: self.gpu().clone(),
            format: self.pipelines().format,
        };
        Ok(crate::ExportTicket::map(
            ticket,
            self.gpu().health().clone(),
            #[cfg(target_arch = "wasm32")]
            draw,
        ))
    }

    /// Render `frame` over `clear` and read it back.
    pub(crate) async fn render_rgba(
        &self,
        frame: &MapFrame,
        layer: &BoundedAnnotationFrame,
        clear: crate::Color,
    ) -> crate::Result<RasterImage> {
        self.gpu().health().check()?;
        #[cfg(not(target_arch = "wasm32"))]
        let result = crate::renderer::native_export_scoped(
            self.gpu().device(),
            self.render_rgba_inner(frame, layer, clear),
            std::convert::identity,
        )
        .await;
        #[cfg(target_arch = "wasm32")]
        let result = self.render_rgba_inner(frame, layer, clear).await;
        self.render_rgba_end(result)
    }

    /// [`Self::render_rgba`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn render_rgba_blocking(
        &self,
        frame: &MapFrame,
        layer: &BoundedAnnotationFrame,
        clear: crate::Color,
    ) -> crate::Result<RasterImage> {
        self.gpu().health().check()?;
        let result = crate::renderer::native_export_scoped_blocking(
            self.gpu().device(),
            || {
                let mut job = self.submit(frame, layer, clear)?;
                job.readback.wait_blocking().map_err(readback_error)?;
                finish(job, self.pipelines().format)
            },
            std::convert::identity,
        );
        self.render_rgba_end(result)
    }

    async fn render_rgba_inner(
        &self,
        frame: &MapFrame,
        layer: &BoundedAnnotationFrame,
        clear: crate::Color,
    ) -> crate::Result<RasterImage> {
        #[cfg_attr(not(target_arch = "wasm32"), allow(unused_mut))]
        let mut job = self.submit(frame, layer, clear)?;
        #[cfg(target_arch = "wasm32")]
        if let Some(scopes) = job.scopes.take() {
            scopes.request_all().finish().await?;
        }
        job.readback.wait().await.map_err(readback_error)?;
        finish(job, self.pipelines().format)
    }

    /// The export's work is done and its resources dropped: end the frame,
    /// and fail on a GPU error that reached the device meanwhile.
    fn render_rgba_end(&self, result: crate::Result<RasterImage>) -> crate::Result<RasterImage> {
        end(self.gpu(), result)
    }

    fn submit(
        &self,
        frame: &MapFrame,
        layer: &BoundedAnnotationFrame,
        clear: crate::Color,
    ) -> crate::Result<MapRgbaJob> {
        let (width, height) = frame.size;
        let device = self.gpu().device();
        let limits = device.limits();
        let stride = (u64::from(width) * 4).div_ceil(256) * 256;
        let bytes = stride * u64::from(height);
        if width > limits.max_texture_dimension_2d
            || height > limits.max_texture_dimension_2d
            || bytes > limits.max_buffer_size
        {
            return Err(MapError::Size.into());
        }
        let ledger = self.gpu().ledger();
        let texel = u64::from(width) * u64::from(height) * 4;
        let needed = ledger
            .total_bytes()
            .saturating_add(texel * u64::from(EXPORT_SAMPLES + 1) + bytes);
        let limit = ledger.budget_limit();
        if needed > limit {
            return Err(MapError::Budget { needed, limit }.into());
        }
        #[cfg(target_arch = "wasm32")]
        let browser_scopes = crate::renderer::BrowserErrorScopes::push(device, "map export")?;
        let format = self.pipelines().format;
        let texture = |label: &'static str, samples: u32, kind: GpuResourceKind| {
            let usage = if samples > 1 {
                wgpu::TextureUsages::RENDER_ATTACHMENT
            } else {
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
            };
            let texture = crate::renderer::create_texture_checked(
                device,
                &wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                },
                label,
            )?;
            crate::Result::Ok(TrackedTexture::new(ledger, kind, texture))
        };
        // gpu-alloc: MsaaTarget
        let msaa = texture(
            "map export samples",
            EXPORT_SAMPLES,
            GpuResourceKind::MsaaTarget,
        )?;
        // gpu-alloc: ExportTarget
        let resolved = texture("map export", 1, GpuResourceKind::ExportTarget)?;
        // gpu-alloc: Readback
        let buffer = crate::renderer::gpu_checked(device, "map readback", || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("map readback"),
                size: bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?;
        let buffer = TrackedBuffer::new(ledger, GpuResourceKind::Readback, buffer);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let view = msaa.create_view(&Default::default());
            let resolve = resolved.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("map export"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: Some(&resolve),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear.r),
                            g: f64::from(clear.g),
                            b: f64::from(clear.b),
                            a: f64::from(clear.a),
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                ..Default::default()
            });
            frame.draw_export(&mut pass);
        }
        // The decorations and the annotation layer: a single-sample pass
        // over the resolved tiles.
        if frame.has_overlay() || layer.draws_overlay() {
            let resolve = resolved.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("map export decorations"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &resolve,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            frame.draw_export_overlay(&mut pass);
            layer.draw_overlay_export(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &resolved,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride as u32),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.gpu().queue().submit([encoder.finish()]);
        let readback = GpuReadback::map(device, self.gpu().health(), &buffer, None);
        Ok(MapRgbaJob {
            readback,
            size: (width, height),
            stride,
            _targets: [msaa, resolved],
            _buffer: buffer,
            #[cfg(target_arch = "wasm32")]
            scopes: Some(browser_scopes),
        })
    }
}

/// After the job's wait: the target as straight-alpha RGBA8, in the
/// target's encoding.
fn finish(mut job: MapRgbaJob, format: wgpu::TextureFormat) -> crate::Result<RasterImage> {
    let (width, height) = job.size;
    let stride = job.stride as usize;
    let row = width as usize * 4;
    let mut rgba = job
        .readback
        .finish(|data| {
            let mut rgba = Vec::with_capacity(row * height as usize);
            for line in data.chunks_exact(stride) {
                rgba.extend_from_slice(&line[..row]);
            }
            rgba
        })
        .map_err(readback_error)?;
    let bgra = matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    );
    for pixel in rgba.chunks_exact_mut(4) {
        if bgra {
            pixel.swap(0, 2);
        }
        unpremultiply(pixel, format.is_srgb());
    }
    Ok(RasterImage {
        width,
        height,
        rgba,
    })
}

/// One premultiplied pixel as straight alpha; an sRGB target's values are
/// divided in linear light.
fn unpremultiply(pixel: &mut [u8], srgb: bool) {
    let alpha = f32::from(pixel[3]) / 255.0;
    if pixel[3] == 0 || pixel[3] == 255 {
        return;
    }
    for c in pixel.iter_mut().take(3) {
        let mut v = f32::from(*c) / 255.0;
        if srgb {
            v = if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            };
        }
        v = (v / alpha).clamp(0.0, 1.0);
        if srgb {
            v = if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
        }
        *c = (v * 255.0).round() as u8;
    }
}
