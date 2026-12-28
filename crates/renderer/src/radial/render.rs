//! The cache, the export boundary and the raster exports.

use super::*;

impl RadialCache {
    /// Drop internal frame/annotation references. External frames stay valid.
    /// Their resources retire at the renderer's next boundary.
    pub(crate) fn clear_cache(&mut self) {
        self.cached = None;
        self.annotations_cached = None;
        self.annotation_layer.clear();
    }
    /// The frame the last prepare cached, if any.
    pub(crate) fn cached_frame(&self) -> Option<Arc<RadialFrame>> {
        self.cached
            .as_ref()
            .map(|(_, _, _, _, frame)| Arc::clone(frame))
    }
    /// The boundary an export reports once its work completed: the
    /// bundle's one retirement path (#512), which retires nothing while a
    /// frame is open on the bundle; the batch then waits for that frame's
    /// end.
    pub(crate) fn retire(&self) {
        crate::renderer::retire_on_completion(self.gpu.ledger(), self.gpu.queue());
    }
    /// Render `chart` at logical `size` and `options.scale`, over
    /// `options.clear`, and read it back as straight-alpha RGBA8 (#160).
    /// Available on native and WASM; includes the model's current
    /// hover/selection. A radial chart has one panel, so `options.scope` does
    /// not change the image. [`Self::export_png`] encodes it.
    pub(crate) async fn export_rgba(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<RasterImage> {
        self.export_rgba_with_background(chart, size, options, RadialExportBackground::Document)
            .await
    }

    /// [`Self::export_rgba`] over `background` instead of the chart's own
    /// (#313): transparent, or another colour. The override is the
    /// export's alone: the chart is read, never edited, and the frame
    /// [`Self::prepare`] returns for it keeps drawing the chart's
    /// background (the export binds its own copy of the frame's globals).
    pub(crate) async fn export_rgba_with_background(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> crate::Result<RasterImage> {
        let frame = self.export_frame(chart, size, options.scale)?;
        let annotations = self.export_annotations(&frame, chart, options.scale)?;
        let bound = self.export_bind_group(&frame, background)?;
        let clear = export_clear(options.clear, background);
        self.render_rgba(frame.size, clear, |pass| {
            frame.draw_export(pass, bound.as_ref().map(|(_, bind_group)| bind_group));
            annotations.draw_overlay_export(pass);
        })
        .await
    }

    /// [`Self::export_rgba`], polling the device on this thread until the
    /// readback completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_rgba_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<RasterImage> {
        self.export_rgba_with_background_blocking(
            chart,
            size,
            options,
            RadialExportBackground::Document,
        )
    }

    /// [`Self::export_rgba_with_background`], polling the device on this
    /// thread until the readback completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_rgba_with_background_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> crate::Result<RasterImage> {
        let frame = self.export_frame(chart, size, options.scale)?;
        let annotations = self.export_annotations(&frame, chart, options.scale)?;
        let bound = self.export_bind_group(&frame, background)?;
        let clear = export_clear(options.clear, background);
        self.render_rgba_blocking(frame.size, clear, |pass| {
            frame.draw_export(pass, bound.as_ref().map(|(_, bind_group)| bind_group));
            annotations.draw_overlay_export(pass);
        })
    }

    /// [`Self::export_png`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_png_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<Vec<u8>> {
        let image = self.export_rgba_blocking(chart, size, options)?;
        crate::encode_png(&image)
    }

    /// [`Self::export_rgba`], encoded as PNG bytes in memory.
    pub(crate) async fn export_png(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<Vec<u8>> {
        let image = self.export_rgba(chart, size, options).await?;
        crate::encode_png(&image)
    }

    /// [`Self::export_rgba_with_background`], encoded as PNG bytes in memory.
    pub(crate) async fn export_png_with_background(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> crate::Result<Vec<u8>> {
        let image = self
            .export_rgba_with_background(chart, size, options, background)
            .await?;
        crate::encode_png(&image)
    }

    /// Render `draw` into a cleared target of `width x height` physical
    /// pixels in the renderer's format and read it back as straight-alpha
    /// RGBA8 (linear, whatever the format's encoding).
    ///
    /// The export path every radial export goes through, with the same
    /// guards as [`crate::Renderer`]'s exports (#160): the device health is
    /// checked first, the work runs inside out-of-memory, validation and
    /// internal error scopes (native: around the whole render; browser:
    /// pushed before the first resource and popped before the readback), the
    /// completion of its transient resources is attached, and the health is
    /// checked again, so a GPU error during the export fails it.
    pub(super) async fn render_rgba(
        &self,
        size: (u32, u32),
        clear: crate::color::Color,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) -> crate::Result<RasterImage> {
        self.gpu.health().check()?;
        #[cfg(not(target_arch = "wasm32"))]
        let result = crate::renderer::native_export_scoped(
            self.gpu.device(),
            self.render_rgba_inner(size, clear, draw),
            std::convert::identity,
        )
        .await;
        #[cfg(target_arch = "wasm32")]
        let result = self.render_rgba_inner(size, clear, draw).await;
        self.render_rgba_end(result)
    }

    /// [`Self::render_rgba`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn render_rgba_blocking(
        &self,
        size: (u32, u32),
        clear: crate::color::Color,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) -> crate::Result<RasterImage> {
        self.gpu.health().check()?;
        let result = crate::renderer::native_export_scoped_blocking(
            self.gpu.device(),
            || {
                let mut job = self.render_rgba_submit(size, clear, draw)?;
                job.readback
                    .wait_blocking()
                    .map_err(radial_readback_error)?;
                self.render_rgba_finish(job)
            },
            std::convert::identity,
        );
        self.render_rgba_end(result)
    }

    /// The export's submission and readback have completed and its
    /// transient target and readback buffer are dropped: end the frame, and
    /// fail the export on a GPU error that reached the uncaptured-error
    /// handler meanwhile (a browser scope resolves asynchronously).
    fn render_rgba_end(&self, result: crate::Result<RasterImage>) -> crate::Result<RasterImage> {
        self.retire();
        let image = result?;
        self.gpu.health().check()?;
        Ok(image)
    }

    async fn render_rgba_inner(
        &self,
        size: (u32, u32),
        clear: crate::color::Color,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) -> crate::Result<RasterImage> {
        let mut job = self.render_rgba_submit(size, clear, draw)?;
        #[cfg(target_arch = "wasm32")]
        if let Some(scopes) = job.scopes.take() {
            scopes.request_all().finish().await?;
        }
        job.readback.wait().await.map_err(radial_readback_error)?;
        self.render_rgba_finish(job)
    }

    /// The draw half of a radial export: render `draw` into a cleared
    /// target, copy it into the readback buffer and request the map.
    fn render_rgba_submit(
        &self,
        (width, height): (u32, u32),
        clear: crate::color::Color,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) -> crate::Result<RadialRgbaJob> {
        let stride = (u64::from(width) * 4).div_ceil(256) * 256;
        let bytes = stride * u64::from(height);
        if bytes > self.gpu.device().limits().max_buffer_size {
            return Err(RadialError::Invalid(crate::RuleKind::RadialReadbackLimit).into());
        }
        self.admit(u64::from(width) * u64::from(height) * 4 + bytes)?;
        let device = self.gpu.device();
        #[cfg(target_arch = "wasm32")]
        let browser_scopes = crate::renderer::BrowserErrorScopes::push(device, "radial export")?;
        // gpu-alloc: ExportTarget
        let target = crate::renderer::create_texture_checked(
            device,
            &wgpu::TextureDescriptor {
                label: Some("radial export"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.pipelines.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            },
            "radial export target",
        )?;
        let target = TrackedTexture::new(self.gpu.ledger(), GpuResourceKind::ExportTarget, target);
        // gpu-alloc: Readback
        let buffer = gpu_created(device, "radial readback", || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("radial readback"),
                size: bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?;
        let buffer = TrackedBuffer::new(self.gpu.ledger(), GpuResourceKind::Readback, buffer);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let view = target.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("radial export"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear.r),
                            g: f64::from(clear.g),
                            b: f64::from(clear.b),
                            a: f64::from(clear.a),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            draw(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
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
        self.gpu.queue().submit([encoder.finish()]);
        let readback = GpuReadback::map(device, self.gpu.health(), &buffer, None);
        Ok(RadialRgbaJob {
            readback,
            size: (width, height),
            stride,
            _target: target,
            _buffer: buffer,
            #[cfg(target_arch = "wasm32")]
            scopes: Some(browser_scopes),
        })
    }

    /// After the job's wait: read the target back as straight-alpha RGBA8
    /// (linear, whatever the format's encoding).
    fn render_rgba_finish(&self, job: RadialRgbaJob) -> crate::Result<RasterImage> {
        rgba_finish(job, self.pipelines.format)
    }
}

/// After a job's wait: read the target of `format` back as straight-alpha
/// RGBA8 (linear, whatever the format's encoding).
fn rgba_finish(mut job: RadialRgbaJob, format: wgpu::TextureFormat) -> crate::Result<RasterImage> {
    let (width, height) = job.size;
    let stride = job.stride;
    let mut rgba = job
        .readback
        .finish(|data| {
            let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
            for row in data.chunks_exact(stride as usize) {
                rgba.extend_from_slice(&row[..width as usize * 4]);
            }
            rgba
        })
        .map_err(radial_readback_error)?;
    for pixel in rgba.chunks_exact_mut(4) {
        if matches!(
            format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        ) {
            pixel.swap(0, 2);
        }
        if pixel[3] > 0 && pixel[3] < 255 {
            for i in 0..3 {
                let alpha = f32::from(pixel[3]) / 255.0;
                let mut c = f32::from(pixel[i]) / 255.0;
                if format.is_srgb() {
                    c = if c <= 0.04045 {
                        c / 12.92
                    } else {
                        ((c + 0.055) / 1.055).powf(2.4)
                    };
                }
                c = (c / alpha).clamp(0.0, 1.0);
                if format.is_srgb() {
                    c = if c <= 0.0031308 {
                        c * 12.92
                    } else {
                        1.055 * c.powf(1.0 / 2.4) - 0.055
                    };
                }
                pixel[i] = (c * 255.0).round() as u8;
            }
        }
    }
    Ok(RasterImage {
        width,
        height,
        rgba,
    })
}

impl RadialCache {
    /// [`Self::export_rgba_with_background`]'s draw, submitted (#722): the
    /// ticket reads it back without the renderer.
    pub(crate) fn begin_export_rgba(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        background: RadialExportBackground,
    ) -> crate::Result<crate::ExportTicket> {
        self.gpu.health().check()?;
        let frame = self.export_frame(chart, size, options.scale)?;
        let annotations = self.export_annotations(&frame, chart, options.scale)?;
        let bound = self.export_bind_group(&frame, background)?;
        let clear = export_clear(options.clear, background);
        let submit = || {
            self.render_rgba_submit(frame.size, clear, |pass| {
                frame.draw_export(pass, bound.as_ref().map(|(_, bind_group)| bind_group));
                annotations.draw_overlay_export(pass);
            })
        };
        self.submitted_ticket(submit)
    }

    /// [`Self::write_vector`] in two steps (#722): the frame image is drawn
    /// and submitted now, and [`Self::finish_vector`] writes it and the
    /// rest; `Err` holds the finished document when the slices are written
    /// as marks (#792), with no image to wait for.
    pub(crate) fn begin_vector(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
        pdf: bool,
    ) -> crate::Result<Result<(RadialVectorJob, crate::ExportTicket), crate::VectorDocument>> {
        let physical = self.frame_size(chart, size, options.scale)?;
        let mut out = crate::vector_export::VectorFileOut::new(
            pdf,
            physical,
            crate::vector_export::Page::on_paper(size, options.paper)?,
            options.text,
        )?;
        let frame = self.vector_frame(chart, size, options.scale, options.vector_data)?;
        if frame.gpu.is_none() {
            self.write_vector_rest(
                chart,
                size,
                options.scale,
                &frame,
                None,
                options.clear,
                out.out(),
            )?;
            return Ok(Err(out.finish()?));
        }
        let ticket = self.submitted_ticket(|| {
            self.render_rgba_submit(frame.size, options.clear, |pass| {
                self.draw_vector_frame(pass, &frame)
            })
        })?;
        let job = RadialVectorJob {
            chart: chart.clone(),
            size,
            scale: options.scale,
            frame,
            out,
            clear: options.clear,
        };
        Ok(Ok((job, ticket)))
    }

    /// Write a stepped vector export's image and the rest of its document.
    pub(crate) fn finish_vector(
        &self,
        job: RadialVectorJob,
        image: RasterImage,
    ) -> crate::Result<crate::VectorDocument> {
        let RadialVectorJob {
            chart,
            size,
            scale,
            frame,
            mut out,
            clear,
        } = job;
        self.write_vector_rest(&chart, size, scale, &frame, Some(image), clear, out.out())?;
        out.finish()
    }

    /// Run `submit` inside the export's error scopes (native: around the
    /// submission; browser: popped before returning) and wrap its job.
    fn submitted_ticket(
        &self,
        submit: impl FnOnce() -> crate::Result<RadialRgbaJob>,
    ) -> crate::Result<crate::ExportTicket> {
        #[cfg(not(target_arch = "wasm32"))]
        let job = crate::renderer::native_export_scoped_blocking(
            self.gpu.device(),
            submit,
            std::convert::identity,
        )?;
        #[cfg(target_arch = "wasm32")]
        let mut job = submit()?;
        #[cfg(target_arch = "wasm32")]
        let draw = job
            .scopes
            .take()
            .map(crate::renderer::BrowserErrorScopes::request_all);
        let ticket = RadialTicket {
            job,
            gpu: self.gpu.clone(),
            format: self.pipelines.format,
        };
        Ok(crate::ExportTicket::radial(
            ticket,
            self.gpu.health().clone(),
            #[cfg(target_arch = "wasm32")]
            draw,
        ))
    }
}

impl RadialTicket {
    /// Wait for the map, read the image and end the export as
    /// [`RadialCache::render_rgba`] does.
    pub(crate) async fn resolve(mut self) -> crate::Result<RasterImage> {
        let waited = self
            .job
            .readback
            .wait()
            .await
            .map_err(radial_readback_error);
        self.finish(waited)
    }

    /// [`Self::resolve`], polling the device on this thread.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn resolve_blocking(mut self) -> crate::Result<RasterImage> {
        let waited = self
            .job
            .readback
            .wait_blocking()
            .map_err(radial_readback_error);
        self.finish(waited)
    }

    fn finish(self, waited: crate::Result<()>) -> crate::Result<RasterImage> {
        let result = waited.and_then(|()| rgba_finish(self.job, self.format));
        crate::renderer::retire_on_completion(self.gpu.ledger(), self.gpu.queue());
        let image = result?;
        self.gpu.health().check()?;
        Ok(image)
    }
}
