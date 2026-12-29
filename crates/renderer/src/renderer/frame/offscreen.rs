//! A chart drawn offscreen and blitted, for browsers that refuse a viewport
//! reaching past the attachment (#987).
//!
//! The paint of a chart sets viewports that may reach past the target on
//! any side (#573): a chart partly off the target keeps its pixel grid and
//! is cut by the scissors. The WebGPU specification allows such viewports;
//! a browser that still keeps the older rule (Safari 27) invalidates the
//! whole pass instead. On such a browser every chart a prepare returns is
//! drawn whole, by the same paint, into a texture of the size of its
//! viewports' union, where every viewport lies inside, and
//! [`Renderer::paint_prepared_to`] blits only the part on the target, at
//! the same place: the chart is cut, never squeezed or moved (rule 11).
//! Every other device paints directly, exactly as before.
//!
//! The texture holds premultiplied colour over transparent, which the blit
//! blends over the target the way the chart's own draws blend: the same
//! image within the rounding of one 8-bit store. A stream display keeps the
//! direct paint (rule 8).

use super::*;

/// The blit pipeline of [`ChartOffscreen`]s and [`DrawnOffscreen`]s at one
/// target format and sample count, with its bind group layout: shared
/// handles, so a frame that blits itself holds a clone.
#[derive(Clone)]
pub(crate) struct OffscreenBlit {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    format: wgpu::TextureFormat,
    sample_count: u32,
}

impl OffscreenBlit {
    pub(crate) fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy offscreen chart shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("offscreen.wgsl").into()),
            },
        );
        let layout = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("figgy offscreen chart layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            },
        );
        let pipeline_layout = data_render::RenderPipelineSpec::layout(
            device,
            "figgy offscreen chart pipeline layout",
            &[Some(&layout)],
        );
        let pipeline = data_render::RenderPipelineSpec {
            label: "figgy offscreen chart pipeline",
            layout: &pipeline_layout,
            shader: &shader,
            entries: ("offscreen_vs", "offscreen_fs"),
            buffers: &[],
            topology: wgpu::PrimitiveTopology::TriangleList,
            depth_stencil: None,
            multisample: data_render::multisample_state(sample_count),
            target: wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            },
        }
        .create(device, cache);
        Self {
            layout,
            pipeline,
            format,
            sample_count,
        }
    }

    fn serves(&self, format: wgpu::TextureFormat, sample_count: u32) -> bool {
        self.format == format && self.sample_count == sample_count
    }
}

/// A prepared frame's charts drawn offscreen (#987): the texture and where
/// it lies, in the prepared coordinates the paint's viewports use.
pub(in crate::renderer) struct ChartOffscreen {
    pub(in crate::renderer) texture: Arc<OffscreenTexture>,
    bind_group: wgpu::BindGroup,
    bounds: Rect,
}

/// A texture a chart is drawn offscreen into (#987, #986), charged to the
/// ledger as a panel texture for as long as a prepared frame or the
/// renderer's reuse lists hold it. Unlike a [`TrackedTexture`] it is never
/// destroyed explicitly: a command buffer the host recorded from a frame
/// and has not submitted yet keeps it alive through its bind group, so a
/// host that drops the frame before it submits still pastes the chart
/// (the pattern of the line arc buffers, [`crate::gpu_memory::GpuByteCharge`]).
pub(in crate::renderer) struct OffscreenTexture {
    texture: wgpu::Texture,
    /// Its view and the blit's bind group over it, made once with the
    /// texture and kept while it is reused, so a host that prepares every
    /// frame does not make them again each time (#986). The bind group is
    /// kept with the blit layout it was made for (allocation identity).
    view: wgpu::TextureView,
    bind_group: Option<(wgpu::BindGroupLayout, wgpu::BindGroup)>,
    _charge: crate::gpu_memory::GpuByteCharge,
}

impl std::ops::Deref for OffscreenTexture {
    type Target = wgpu::Texture;
    fn deref(&self) -> &wgpu::Texture {
        &self.texture
    }
}

impl std::fmt::Debug for ChartOffscreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChartOffscreen")
            .field("bounds", &self.bounds)
            .finish_non_exhaustive()
    }
}

/// The multisampled draw targets kept between prepares, by size: one per
/// chart size drawn lately, so a frame of several charts allocates none
/// once they are drawn. A target not used by the last [`SCRATCH_KEPT`]
/// draws is released. This bounds a cache of render targets, not data.
pub(in crate::renderer) const SCRATCH_KEPT: usize = 4;

/// Pack `origin` into a first instance: each coordinate biased by 32768
/// into 16 bits, as `offscreen.wgsl` reads it. `None` outside that range,
/// which no visible chart reaches: a viewport is at most
/// `maxTextureDimension2D` (16,384 at most on any adapter) wide.
fn pack_origin([x, y]: [i64; 2]) -> Option<u32> {
    let biased = |v: i64| u32::try_from(v + 32_768).ok().filter(|v| *v <= 0xffff);
    Some(biased(x)? | (biased(y)? << 16))
}

/// The union of every rect a paint of `items` sets a viewport to (each
/// panel and its annotation layer), `None` when a stream display is among
/// them (it keeps the direct paint, rule 8) or nothing is drawn.
pub(in crate::renderer) fn offscreen_bounds(items: &[PreparedItem]) -> Option<Rect> {
    let mut union: Option<(u64, u64, u64, u64)> = None;
    for item in items {
        if item.stream_display.is_some() {
            return None;
        }
        for r in [item.view.panel_rect, item.view.annotation_rect] {
            if r.width == 0 || r.height == 0 {
                continue;
            }
            let (x0, y0) = (u64::from(r.x), u64::from(r.y));
            let (x1, y1) = (x0 + u64::from(r.width), y0 + u64::from(r.height));
            union = Some(match union {
                None => (x0, y0, x1, y1),
                Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
            });
        }
    }
    // An even corner keeps the 2x2 derivative quads where the direct paint
    // at the same offset has them (dash ends follow their parity).
    let (x0, y0, x1, y1) = union?;
    let (x0, y0) = (x0 & !1, y0 & !1);
    Some(Rect {
        x: u32::try_from(x0).ok()?,
        y: u32::try_from(y0).ok()?,
        width: u32::try_from(x1 - x0).ok()?,
        height: u32::try_from(y1 - y0).ok()?,
    })
}

#[cfg(any(feature = "radial", feature = "map"))]
/// A frame that draws itself (a radial or map frame, an annotation layer
/// over one) drawn offscreen at its prepare (#987), on a browser that
/// refuses viewports past the attachment: its own draw, at the corner of a
/// texture of its size, and the blit that pastes the part on a host's
/// target where the direct draw would put it. The frame owns the texture,
/// which holds premultiplied colour over transparent; the frame's draws are
/// premultiplied too, so the image is the direct draw's within the rounding
/// of one 8-bit store.
pub(crate) struct DrawnOffscreen {
    texture: TrackedTexture,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

#[cfg(any(feature = "radial", feature = "map"))]
impl std::fmt::Debug for DrawnOffscreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrawnOffscreen")
            .field("size", &(self.texture.width(), self.texture.height()))
            .finish_non_exhaustive()
    }
}

#[cfg(any(feature = "radial", feature = "map"))]
impl DrawnOffscreen {
    /// The GPU bytes a frame of `size` drawn offscreen holds: one texel of
    /// four bytes per pixel. Its multisampled draw target lives only while
    /// the draw is recorded and submitted.
    pub(crate) fn bytes((width, height): (u32, u32)) -> u64 {
        u64::from(width) * u64::from(height) * 4
    }

    /// `record` drawn into a cleared texture of `size` with `blit`'s format,
    /// through a transient draw target at `blit`'s sample count when
    /// `multisampled` (geometry the host's samples cut) or straight into
    /// the texture otherwise (a fullscreen draw every sample of a pixel
    /// shades alike), and submitted.
    pub(crate) fn draw(
        gpu: &crate::RendererDevice,
        blit: &OffscreenBlit,
        (width, height): (u32, u32),
        multisampled: bool,
        record: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) -> Result<Self> {
        let device = gpu.device();
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        // gpu-alloc: PanelTexture
        let texture = super::create_texture_checked(
            device,
            &wgpu::TextureDescriptor {
                label: Some("figgy offscreen frame"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: blit.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            "offscreen frame texture",
        )?;
        let texture = TrackedTexture::new(gpu.ledger(), GpuResourceKind::PanelTexture, texture);
        let samples = if multisampled { blit.sample_count } else { 1 };
        let scratch = if samples > 1 {
            // gpu-alloc: MsaaTarget
            let scratch = super::create_texture_checked(
                device,
                &wgpu::TextureDescriptor {
                    label: Some("figgy offscreen frame samples"),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format: blit.format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                },
                "offscreen frame samples",
            )?;
            Some(TrackedTexture::new(
                gpu.ledger(),
                GpuResourceKind::MsaaTarget,
                scratch,
            ))
        } else {
            None
        };
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let scratch_view = scratch
            .as_ref()
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("figgy offscreen frame encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("figgy offscreen frame pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scratch_view.as_ref().unwrap_or(&view),
                    depth_slice: None,
                    resolve_target: scratch_view.as_ref().map(|_| &view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: if scratch_view.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                ..Default::default()
            });
            record(&mut pass);
        }
        gpu.queue().submit(std::iter::once(encoder.finish()));
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy offscreen frame bind group"),
            layout: &blit.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        Ok(Self {
            texture,
            bind_group,
            pipeline: blit.pipeline.clone(),
        })
    }

    /// Paste the part of the texture on `target` into `pass`, the texture's
    /// corner at `rect`'s, `rect` in the target's coordinates before its
    /// offset (where the direct draw sets its viewport), inside the host's
    /// clip.
    pub(crate) fn paint(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: data_render::PaintTarget,
        rect: Rect,
    ) {
        blit_visible(pass, &self.pipeline, &self.bind_group, target, rect);
    }
}

/// Blit the texture bound by `bind_group`, whose corner lies at `bounds`
/// of `target` (before its offset), over the part of `bounds` on the
/// target and inside its clip: the viewport is that part, so it never
/// leaves the attachment.
fn blit_visible(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
    target: data_render::PaintTarget,
    bounds: Rect,
) {
    let Some(visible) = target.clamp(bounds) else {
        return;
    };
    let Some(packed) = pack_origin(target.origin(bounds)) else {
        return;
    };
    pass.set_viewport(
        visible.x as f32,
        visible.y as f32,
        visible.width as f32,
        visible.height as f32,
        0.0,
        1.0,
    );
    pass.set_scissor_rect(visible.x, visible.y, visible.width, visible.height);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, packed..packed + 1);
}

impl PreparedFrame {
    /// Whether the frame's charts were drawn offscreen for a browser that
    /// refuses viewports past the attachment (#987). Test support.
    #[cfg(feature = "test-internals")]
    pub fn drawn_offscreen(&self) -> bool {
        self.offscreen.is_some()
    }
}

impl Renderer {
    /// Draw every prepared chart offscreen and blit it (#987), as on a
    /// browser that refuses viewports past the attachment, or as the device
    /// decides (`false`). Test support.
    #[cfg(feature = "test-internals")]
    pub fn force_offscreen_paint(&mut self, on: bool) {
        self.caps.offscreen_paint = on;
    }

    /// The browser's answer to a viewport past the attachment (#987):
    /// `Some(true)` refused, `Some(false)` drawn, `None` not answered yet
    /// (or natively). Test support.
    #[cfg(feature = "test-internals")]
    pub fn browser_outer_viewport_answer() -> Option<bool> {
        super::device::outer_viewport_answer()
    }

    /// Whether this renderer draws every prepared chart offscreen: on a
    /// browser that refuses viewports past the attachment, and until the
    /// probe has answered (#987), and on a 1-sample host (#986). Natively,
    /// only on a 1-sample host, unless a test forces it.
    pub(in crate::renderer) fn paints_offscreen(&self) -> bool {
        self.refuses_outer_viewports() || self.draws_above_host_samples()
    }

    /// Whether the target refuses viewports past the attachment (#987), the
    /// reason frames that draw themselves (radial, map) draw offscreen:
    /// their pipelines keep the host's count, so a 1-sample host alone is
    /// no reason (#986).
    fn refuses_outer_viewports(&self) -> bool {
        self.caps.offscreen_paint || super::device::browser_refuses_outer_viewports()
    }

    /// Whether the pipelines draw at another sample count than the host's
    /// pass (#986): a 1-sample host's charts are drawn offscreen at the
    /// preferred count and blitted at the host's.
    pub(in crate::renderer) fn draws_above_host_samples(&self) -> bool {
        self.target_sample_count != self.host_sample_count
    }

    /// The blit pipeline for the renderer's target, created with the first
    /// chart drawn offscreen and again after a target change.
    fn ensure_offscreen_blit(&mut self) -> &OffscreenBlit {
        // The blit is recorded into the host's pass, at its count (#986).
        let (format, samples) = (self.surface_format, self.host_sample_count);
        let blit = match self.offscreen_blit.take() {
            Some(blit) if blit.serves(format, samples) => blit,
            _ => OffscreenBlit::new(&self.device, self.pipeline_cache.as_ref(), format, samples),
        };
        self.offscreen_blit.insert(blit)
    }

    #[cfg(any(feature = "radial", feature = "map"))]
    /// The blit a frame that draws itself (radial, map, their annotation
    /// layers) takes to its prepare to draw offscreen (#987): `None` when
    /// the target takes viewports past the attachment.
    pub(crate) fn self_drawn_offscreen(&mut self) -> Option<OffscreenBlit> {
        self.refuses_outer_viewports()
            .then(|| self.ensure_offscreen_blit().clone())
    }

    /// `frame` with its charts drawn offscreen when this renderer paints
    /// that way ([`Self::paints_offscreen`]); unchanged otherwise, or when
    /// the charts are larger than a texture can be (they cannot be drawn
    /// directly either) or carry a stream display.
    pub(in crate::renderer) fn with_offscreen(
        &mut self,
        mut frame: PreparedFrame,
    ) -> Result<PreparedFrame> {
        if !self.paints_offscreen() {
            return Ok(frame);
        }
        // A 1-sample host's frame cannot paint directly: its pipelines
        // draw at another count than the host's pass (#986). A stream
        // display never reaches it (the streaming runtime keeps the
        // host's count).
        let required = self.draws_above_host_samples();
        let Some(bounds) = offscreen_bounds(&frame.items) else {
            if required && frame.items.iter().any(|item| item.stream_display.is_some()) {
                return Err(FiggyError::internal(
                    "a stream display on a renderer drawing above the host's sample count",
                ));
            }
            return Ok(frame);
        };
        let max = self.caps.max_texture_dimension_2d;
        if bounds.width > max || bounds.height > max {
            if required {
                return Err(FiggyError::GpuResourceLimit {
                    resource: "offscreen chart texture (the charts a 1-sample host draws)",
                    requested: u64::from(bounds.width.max(bounds.height)),
                    limit: u64::from(max),
                });
            }
            return Ok(frame);
        }
        let (format, samples) = (self.surface_format, self.target_sample_count);
        let layout = self.ensure_offscreen_blit().layout.clone();
        let size = (bounds.width, bounds.height);
        let texture = self.offscreen_texture(size, format, &layout);
        let scratch_view = (samples > 1).then(|| self.offscreen_scratch(size, format, samples));
        let view = &texture.view;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("figgy offscreen chart encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("figgy offscreen chart pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scratch_view.as_ref().unwrap_or(view),
                    depth_slice: None,
                    resolve_target: scratch_view.as_ref().map(|_| view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: if scratch_view.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                ..Default::default()
            });
            let target = data_render::PaintTarget::new(size)
                .with_offset([-(bounds.x as i32), -(bounds.y as i32)]);
            self.paint_prepared_items(
                &mut pass,
                target,
                &frame.items,
                true,
                &|_| super::composite::DataSteps::ALL,
                &mut data_render::DrawCursor::all(),
            )?;
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        let Some((_, bind_group)) = texture.bind_group.clone() else {
            return Err(FiggyError::internal(
                "an offscreen chart texture without its bind group",
            ));
        };
        frame.offscreen = Some(ChartOffscreen {
            texture,
            bind_group,
            bounds,
        });
        Ok(frame)
    }

    /// A one-sample texture of `size` for a chart drawn offscreen: one that
    /// was free at the last submission boundary when there is one, so no
    /// command buffer the host recorded from an earlier frame and has not
    /// submitted can read what this prepare draws (#986); a new one
    /// otherwise. A host that drops its frame and ends its GPU frame before
    /// the next prepare (egui_figure does) reuses the same texture.
    fn offscreen_texture(
        &mut self,
        (width, height): (u32, u32),
        format: wgpu::TextureFormat,
        layout: &wgpu::BindGroupLayout,
    ) -> Arc<OffscreenTexture> {
        let reused = self
            .offscreen_free
            .iter()
            .position(|t| t.width() == width && t.height() == height && t.format() == format);
        let mut texture = match reused {
            Some(index) => self.offscreen_free.swap_remove(index),
            None => {
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("figgy offscreen chart"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let bytes = crate::gpu_memory::texture_bytes(&texture);
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                Arc::new(OffscreenTexture {
                    texture,
                    view,
                    bind_group: None,
                    _charge: crate::gpu_memory::GpuByteCharge::new(
                        &self.gpu_ledger,
                        GpuResourceKind::PanelTexture,
                        bytes,
                    ),
                })
            }
        };
        // The blit's bind group over it, made again only when the blit was
        // rebuilt with another layout. The texture is this call's alone
        // here: a free one is held by no frame, a new one by nothing else.
        if let Some(unique) = Arc::get_mut(&mut texture)
            && unique.bind_group.as_ref().map(|(l, _)| l) != Some(layout)
        {
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("figgy offscreen chart bind group"),
                layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&unique.view),
                }],
            });
            unique.bind_group = Some((layout.clone(), bind_group));
        }
        // Textures freed since the last boundary are released rather than
        // kept, so a host that never ends a GPU frame holds no more than
        // its live frames' (dropping is safe: a recorded command buffer
        // keeps its own reference).
        self.offscreen_textures.retain(|t| Arc::strong_count(t) > 1);
        self.offscreen_textures.push(Arc::clone(&texture));
        texture
    }

    /// At a submission boundary: the offscreen textures no prepared frame
    /// holds any more become free for the next prepare, and the free ones
    /// no prepare took since the last boundary are released (their charge
    /// retires as any dropped texture's does).
    pub(in crate::renderer) fn release_offscreen_textures(&mut self) {
        let free = |t: &Arc<OffscreenTexture>| Arc::strong_count(t) == 1;
        self.offscreen_free.clear();
        let mut kept = 0;
        for index in 0..self.offscreen_textures.len() {
            if free(&self.offscreen_textures[index]) {
                continue;
            }
            self.offscreen_textures.swap(kept, index);
            kept += 1;
        }
        self.offscreen_free
            .extend(self.offscreen_textures.drain(kept..));
    }

    /// The multisampled draw target of `size`, kept for the next prepare
    /// of a chart of that size ([`SCRATCH_KEPT`]). The draw that uses it is
    /// submitted before the next one is recorded, so one target serves
    /// every chart of its size.
    fn offscreen_scratch(
        &mut self,
        (width, height): (u32, u32),
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> wgpu::TextureView {
        let fits = |(t, _): &(TrackedTexture, wgpu::TextureView)| {
            t.width() == width
                && t.height() == height
                && t.format() == format
                && t.sample_count() == samples
        };
        let entry = match self.offscreen_scratches.iter().position(fits) {
            Some(index) => self.offscreen_scratches.remove(index),
            None => {
                let texture = TrackedTexture::new(
                    &self.gpu_ledger,
                    GpuResourceKind::MsaaTarget,
                    self.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("figgy offscreen chart samples"),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: samples,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    }),
                );
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                (texture, view)
            }
        };
        let view = entry.1.clone();
        self.offscreen_scratches.insert(0, entry);
        self.offscreen_scratches.truncate(SCRATCH_KEPT);
        view
    }

    /// Blit the part of `offscreen` on `target` into `pass`, at the place
    /// the direct paint would draw it, inside the host's clip.
    pub(in crate::renderer) fn paint_offscreen(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: data_render::PaintTarget,
        offscreen: &ChartOffscreen,
    ) -> Result<()> {
        let Some(blit) = self.offscreen_blit.as_ref() else {
            return Err(FiggyError::StalePreparedFrame {
                reason: "the offscreen blit pipeline is gone".into(),
            });
        };
        let _ = &offscreen.texture;
        blit_visible(
            pass,
            &blit.pipeline,
            &offscreen.bind_group,
            target,
            offscreen.bounds,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_packs_as_the_blit_reads_it() {
        let unpack = |p: u32| [i64::from(p & 0xffff) - 32_768, i64::from(p >> 16) - 32_768];
        for origin in [[0, 0], [-25, 40], [-16_384, 16_383], [8_000, -3]] {
            assert_eq!(unpack(pack_origin(origin).unwrap()), origin);
        }
        assert_eq!(pack_origin([-32_769, 0]), None);
        assert_eq!(pack_origin([0, 32_768]), None);
    }

    #[test]
    fn the_blit_unpacks_the_origin_as_it_is_packed() {
        let wgsl = include_str!("offscreen.wgsl");
        assert!(wgsl.contains("i32(packed & 0xffffu), i32(packed >> 16u)"));
        assert!(wgsl.contains("vec2<i32>(32768, 32768)"));
    }
}
