//! A chart's canvas surface on the page (#722): the swap chain and its
//! multisampled colour target, at the page renderer's format and sample
//! count. The chart draws only into it (rule 11).

use super::*;

pub(crate) struct CanvasSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The multisampled colour target the frame resolves into the surface
    /// texture; `None` at one sample.
    msaa: Option<(wgpu::Texture, wgpu::TextureView)>,
}

impl CanvasSurface {
    /// The surface of `canvas` at `size`, configured for `renderer`'s
    /// device. A canvas that cannot take the renderer's format is refused.
    pub(crate) fn new(
        renderer: &WindowedRenderer<'static>,
        canvas: HtmlCanvasElement,
        (width, height): (u32, u32),
    ) -> renderer::Result<Self> {
        let surface = renderer
            .instance()
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|error| renderer::FiggyError::SurfaceConfigurationFailed {
                reason: format!("canvas surface: {error}"),
            })?;
        let config = renderer::gpu::try_configure_surface(
            &surface,
            renderer.adapter(),
            renderer.device(),
            width,
            height,
        )?;
        if config.format != renderer.surface_format() {
            return Err(renderer::FiggyError::UnsupportedSurfaceFormat {
                format: config.format,
                reason: format!(
                    "the page renders in {:?}; this canvas offers {:?}",
                    renderer.surface_format(),
                    config.format
                ),
            });
        }
        let mut surface = Self {
            surface,
            config,
            msaa: None,
        };
        surface.msaa = surface.make_msaa(renderer)?;
        Ok(surface)
    }

    /// The surface's size in physical canvas pixels.
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Configure the surface at `width x height`, with a new multisampled
    /// target. On failure the surface keeps its old size.
    pub(crate) fn resize(
        &mut self,
        renderer: &WindowedRenderer<'static>,
        width: u32,
        height: u32,
    ) -> renderer::Result<()> {
        let old = self.size();
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        match self.make_msaa(renderer) {
            Ok(msaa) => {
                self.surface.configure(renderer.device(), &self.config);
                self.msaa = msaa;
                Ok(())
            }
            Err(error) => {
                (self.config.width, self.config.height) = old;
                Err(error)
            }
        }
    }

    fn make_msaa(
        &self,
        renderer: &WindowedRenderer<'static>,
    ) -> renderer::Result<Option<(wgpu::Texture, wgpu::TextureView)>> {
        let samples = renderer.target_sample_count();
        if samples <= 1 {
            return Ok(None);
        }
        let texture = renderer.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("figgy page canvas msaa target"),
            size: wgpu::Extent3d {
                width: self.config.width,
                height: self.config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Some((texture, view)))
    }

    /// Prepare and draw registered charts into this surface.
    pub(crate) fn draw_registered(
        &mut self,
        renderer: &mut WindowedRenderer<'static>,
        clear: Color,
        items: &mut [RegisteredChartDrawItem<'_>],
    ) -> renderer::Result<()> {
        let mut frame = renderer.begin_frame();
        let prepared = frame.prepare_registered(items)?;
        self.present(&frame, clear, &prepared)
    }

    /// [`Self::draw_registered`] for monotonic charts (#271).
    #[cfg(feature = "monotonic")]
    pub(crate) fn draw_monotonic(
        &mut self,
        renderer: &mut WindowedRenderer<'static>,
        clear: Color,
        items: &mut [renderer::MonotonicChartDrawItem<'_>],
    ) -> renderer::Result<()> {
        let mut frame = renderer.begin_frame();
        let prepared = frame.prepare_monotonic(items)?;
        self.present(&frame, clear, &prepared)
    }

    /// Acquire the surface texture, paint `prepared` over `clear` and
    /// present it. The frame guard retires what the frame left once it is
    /// dropped, after the submit.
    fn present(
        &mut self,
        renderer: &Renderer,
        clear: Color,
        prepared: &renderer::PreparedFrame,
    ) -> renderer::Result<()> {
        let size = self.size();
        self.paint(renderer, clear, |pass| {
            renderer.paint_prepared(pass, size, prepared)
        })
    }

    /// Acquire the surface texture, clear it to `clear`, let `draw` paint
    /// into the pass (at the page's sample count, resolved into the
    /// texture) and present it.
    pub(crate) fn paint(
        &mut self,
        renderer: &Renderer,
        clear: Color,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>) -> renderer::Result<()>,
    ) -> renderer::Result<()> {
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(renderer.device(), &self.config);
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    other => return Err(acquire_error(other)),
                }
            }
            other => return Err(acquire_error(other)),
        };
        let target = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (view, resolve_target, store) = match self.msaa.as_ref() {
            Some((_, msaa)) => (msaa, Some(&target), wgpu::StoreOp::Discard),
            None => (&target, None, wgpu::StoreOp::Store),
        };
        let mut encoder =
            renderer
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("figgy page frame encoder"),
                });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("figgy page frame pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear.r),
                            g: f64::from(clear.g),
                            b: f64::from(clear.b),
                            a: f64::from(clear.a),
                        }),
                        store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            draw(&mut pass)?;
        }
        renderer.queue().submit(std::iter::once(encoder.finish()));
        renderer.queue().present(texture);
        Ok(())
    }
}

/// A surface texture that could not be acquired.
fn acquire_error(status: wgpu::CurrentSurfaceTexture) -> renderer::FiggyError {
    renderer::FiggyError::SurfaceConfigurationFailed {
        reason: format!("canvas surface acquisition: {status:?}"),
    }
}
