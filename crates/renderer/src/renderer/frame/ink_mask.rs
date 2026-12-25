//! The ink masks (#381): which series owns each pixel of each panel's data
//! layer, for the pick's hit test.

use super::*;

/// One panel's ink mask: a renderer-owned `R32Uint` texture, one sample,
/// panel-sized at the display scale. Each texel holds the slot of the
/// topmost series whose drawing (every fill and body, as the resident
/// display draws them) has a channel above 1/255 there, its index in
/// [`Self::owners`] plus one, and 0 where no series inks it. Ownership only,
/// no colour.
///
/// It is recorded series by series in the frame's order, every series'
/// fill and then every series' body, each drawn on its own with its own
/// pipelines; the resolve pass then writes its slot where it inked, so a
/// later pass overwrites an earlier one and a marker over a later series'
/// fill keeps the marker's series. A 3D panel keeps its depth
/// between the series, so a surface behind an earlier one leaves it the
/// owner. It costs 4 bytes per panel pixel, and recording it one panel
/// pass and one resolve pass per series (one more of each for a series
/// with a fill), at the first pick after a display key change.
///
/// Every panel of a registered chart that has been picked has one, whatever
/// its draw style: each layer of a layered document (overlays, subplots,
/// line offset members) is its own panel. It is drawn on demand (#569): the
/// on-screen prepare never draws it, and the pick that reads it
/// ([`Renderer::refresh_ink_masks`]) first draws each panel whose
/// [`ResidentDisplayKey`] changed since its mask was drawn, which is the
/// resident display's invalidation. A frame nothing picks draws no mask; an
/// export never touches one.
///
/// A mask is keyed by its chart and panel, not by a view: it is drawn at
/// the chart's display placement, as the on-screen prepare draws the chart.
/// It goes with its chart ([`ChartMut::remove`]) or a panel the chart no
/// longer draws as; a live chart's mask is in use, so
/// [`Renderer::release_unused_pool_memory`] keeps it.
pub(in crate::renderer) struct InkMask {
    pub(in crate::renderer) chart: ChartId,
    /// The panel's index among the panels its chart draws as
    /// (`Config::panel_layers` order).
    pub(in crate::renderer) panel: usize,
    pub(in crate::renderer) key: ResidentDisplayKey,
    /// Where the panel was placed, in canvas pixels, at the prepare that
    /// last checked the mask.
    pub(in crate::renderer) panel_rect: Rect,
    /// `R32Uint`, panel-sized; `COPY_SRC` for the pick's window read.
    pub(in crate::renderer) texture: TrackedTexture,
    /// The series each slot names, in drawing order: slot `k` is
    /// `owners[k - 1]`. One entry per series the panel draws, shared with
    /// the picks that read the mask.
    pub(in crate::renderer) owners: Arc<[crate::gpu_pick::InkSeries]>,
    /// The box of the mask, in mask texels, that holds this key's ink
    /// (#692): `None` while nothing of this key is drawn. A pick draws only
    /// around its own read window, which is all it reads; outside the box
    /// the mask is 0 and is never read.
    pub(in crate::renderer) drawn: Option<Rect>,
}

/// The least width and height of an ink mask's drawn box, in mask texels
/// (#692): a hover that moves a few pixels reads inside the box the pick
/// before drew. Not a cap; a wider read window draws a wider box.
const INK_BOX_MIN: u32 = 256;

/// The texels of a `(w, h)` mask placed at `origin` that a pick's read
/// window `bounds` (canvas texels, [`crate::gpu_pick::InkRead::bounds`])
/// covers: the whole mask for `None` (a warm-up that reads no window yet),
/// and `None` when they do not meet.
pub(in crate::renderer) fn ink_window(
    bounds: Option<[i64; 4]>,
    origin: [i64; 2],
    (w, h): (u32, u32),
) -> Option<Rect> {
    let [bx0, by0, bx1, by1] = bounds.unwrap_or([
        origin[0],
        origin[1],
        origin[0] + i64::from(w),
        origin[1] + i64::from(h),
    ]);
    let x0 = (bx0 - origin[0]).max(0);
    let y0 = (by0 - origin[1]).max(0);
    let x1 = (bx1 - origin[0]).min(i64::from(w));
    let y1 = (by1 - origin[1]).min(i64::from(h));
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let texel = |v: i64| u32::try_from(v).unwrap_or(u32::MAX);
    Some(Rect {
        x: texel(x0),
        y: texel(y0),
        width: texel(x1 - x0),
        height: texel(y1 - y0),
    })
}

/// Whether `outer` holds every texel of `inner`.
pub(in crate::renderer) fn ink_box_holds(outer: &Rect, inner: &Rect) -> bool {
    let end = |a: u32, b: u32| u64::from(a) + u64::from(b);
    outer.x <= inner.x
        && outer.y <= inner.y
        && end(inner.x, inner.width) <= end(outer.x, outer.width)
        && end(inner.y, inner.height) <= end(outer.y, outer.height)
}

/// The box drawn for read window `window` of a `(w, h)` mask: the window
/// widened about its centre to [`INK_BOX_MIN`] on each axis, inside the
/// mask.
pub(in crate::renderer) fn ink_box(window: Rect, (w, h): (u32, u32)) -> Rect {
    let axis = |start: u32, len: u32, size: u32| {
        // The window lies inside the mask, so `len <= size`.
        let want = len.max(INK_BOX_MIN).min(size);
        let lo = start
            .saturating_sub((want - len.min(want)) / 2)
            .min(size - want);
        (lo, want)
    };
    let (x, width) = axis(window.x, window.width, w);
    let (y, height) = axis(window.y, window.height, h);
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// The mask's texel format: a series slot per texel, so a panel's series
/// count is not capped (rule 10).
pub(in crate::renderer) const INK_MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;

/// The pass that writes one series' slot into a panel's ink mask where the
/// series inked the panel's data layer.
pub(in crate::renderer) struct InkMaskPipeline {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl InkMaskPipeline {
    pub(in crate::renderer) fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy ink mask shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("ink_mask.wgsl").into()),
            },
        );
        let layout = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("figgy ink mask layout"),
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
            "figgy ink mask pipeline layout",
            &[Some(&layout)],
        );
        let pipeline = data_render::RenderPipelineSpec {
            label: "figgy ink mask pipeline",
            layout: &pipeline_layout,
            shader: &shader,
            entries: ("ink_mask_vs", "ink_mask_fs"),
            buffers: &[],
            topology: wgpu::PrimitiveTopology::TriangleList,
            depth_stencil: None,
            multisample: data_render::multisample_state(1),
            target: wgpu::ColorTargetState {
                format: INK_MASK_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            },
        }
        .create(device, cache);
        Self { layout, pipeline }
    }

    /// The bind group that reads the resolved data layer `layer`.
    pub(in crate::renderer) fn source(
        &self,
        device: &wgpu::Device,
        layer: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy ink mask source"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(layer),
            }],
        })
    }

    /// Record the pass that writes `slot` into `mask` wherever the data
    /// layer `source` reads (the same size) has ink, after clearing the mask
    /// to 0 (no ink) when `clear`. `slot` 0 only clears. The write is
    /// scissored to `clip`, the mask's box (#692); the clear is whole.
    pub(in crate::renderer) fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::BindGroup,
        mask: &wgpu::TextureView,
        slot: u32,
        clear: bool,
        clip: Rect,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("figgy ink mask"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: mask,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if clear {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if slot == 0 {
            return;
        }
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, source, &[]);
        // The slot is the instance index, so the pass needs no buffer.
        pass.draw(0..3, slot..slot + 1);
    }
}

/// What the resident preparation of registered charts is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum ResidentPrepare {
    /// A frame the host paints: resident displays, the frame's own state,
    /// and no ink mask.
    Screen,
    /// The ink masks a pick is about to read (#569): the stale masks, and
    /// nothing a frame owns. Each is drawn around the canvas texels the
    /// pick reads (#692, [`crate::gpu_pick::InkRead::bounds`]); `None`
    /// draws whole masks (the pick warm-up).
    Ink(Option<[i64; 4]>),
}

/// The generations a chart's ink masks were last brought up to date at
/// (#569). While none has moved, nothing a mask is drawn from has changed,
/// and a pick reads the masks without preparing the chart again. It is a
/// staleness check only ("Identity and staleness checks" in
/// `ARCHITECTURE.md`, the generation row): a mask is found by its chart and
/// panel. It is conservative: an upload of a column the chart does not read
/// moves it, and the preparation that follows finds every
/// [`ResidentDisplayKey`] unchanged and draws nothing.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::renderer) struct InkStamp {
    /// The chart's document, series, display placement and selection.
    desired: RenderRevision,
    data: RenderRevision,
    /// The pool's allocation epoch counter: one per upload of any column.
    uploads: u64,
    pool_layout_generation: u64,
    target_pipeline_generation: u64,
    font_generation: u64,
    shader_set: ShaderSet,
    /// Whether a 3D panel's lighting pass may be drawn (#564).
    lighting_ready: bool,
    /// A browser's compile queue: a series is drawn once its pipelines
    /// compiled (#299), so an ended compile can add one to a mask.
    settled: u64,
}

impl Renderer {
    /// How many panels' ink masks have been drawn. Test support.
    #[cfg(any(test, feature = "test-internals"))]
    #[doc(hidden)]
    pub fn ink_mask_draw_count(&self) -> u64 {
        self.ink_mask_draws
    }

    fn ink_stamp(&self, state: &ChartRenderState) -> InkStamp {
        InkStamp {
            desired: state.revisions.desired,
            data: state.revisions.data,
            uploads: self.pool.allocation_epoch_counter(),
            pool_layout_generation: self.pool.layout_generation(),
            target_pipeline_generation: self.target_pipeline_generation,
            font_generation: crate::text_render::font_generation(),
            shader_set: self.pipelines.shaders.set,
            lighting_ready: self.lighting_ready(),
            #[cfg(target_arch = "wasm32")]
            settled: self
                .compile_queue
                .as_ref()
                .map_or(0, |queue| queue.settled()),
            #[cfg(not(target_arch = "wasm32"))]
            settled: 0,
        }
    }

    /// Bring the ink masks of registered chart `id` up to date for the
    /// pick that is about to read them (#381, #569): the one point where a
    /// mask is drawn.
    ///
    /// While the chart's [`InkStamp`] has not moved the masks are current
    /// and nothing is done. Otherwise the chart is prepared as the
    /// on-screen prepare prepares it ([`Self::prepare_resident`]: the same
    /// state, display placement and series), into the chart's ink view, and
    /// each panel whose [`ResidentDisplayKey`] changed is drawn again. The
    /// passes are submitted here, so the read the pick submits next sees
    /// them.
    ///
    /// A chart that was never shown has no masks (the pick is refused with
    /// [`FiggyError::NotPrepared`], #498), and a chart drawn from a
    /// streamed display keeps its own pick (rule 8): both are left alone,
    /// as an unknown chart is, which the pick reports.
    pub(in crate::renderer) fn refresh_ink_masks(
        &mut self,
        id: ChartId,
        bounds: Option<[i64; 4]>,
    ) -> Result<()> {
        self.health.check()?;
        // Fonts registered since the last frame move the chart's
        // revisions, as they do before an on-screen prepare.
        self.sync_external_invalidations()?;
        let Some(state) = self.chart_states.get(&id) else {
            return Ok(());
        };
        if !state.inked || self.chart_has_stream_surface(id) {
            return Ok(());
        }
        // Current masks whose boxes hold the window this pick reads
        // (#692).
        let held = self
            .ink_masks
            .iter()
            .filter(|mask| mask.chart == id)
            .all(|mask| {
                let origin = [i64::from(mask.panel_rect.x), i64::from(mask.panel_rect.y)];
                ink_window(bounds, origin, mask.key.size).is_none_or(|window| {
                    mask.drawn
                        .as_ref()
                        .is_some_and(|drawn| ink_box_holds(drawn, &window))
                })
            });
        if held && state.ink_stamp == Some(self.ink_stamp(state)) {
            return Ok(());
        }
        let kept = self
            .chart_states
            .get_mut(&id)
            .and_then(|state| state.ink_view.take());
        let view = self.ink_view(id, kept)?;
        let prepared = self.prepare_resident(
            &[RegisteredPanel {
                chart_id: id,
                view: &view,
            }],
            ResidentPrepare::Ink(bounds),
        );
        // The stamp is read after the preparation, which may itself have
        // created pipelines; a failed one leaves the masks stale.
        let stamp = self
            .chart_states
            .get(&id)
            .filter(|_| prepared.is_ok())
            .map(|state| self.ink_stamp(state));
        if let Some(state) = self.chart_states.get_mut(&id) {
            state.ink_view = Some(view);
            state.ink_stamp = stamp;
        }
        prepared.map(|_| ())
    }

    /// The view chart `id`'s ink masks are prepared into (#569): `kept`
    /// when it still has the chart's panels where the chart's display
    /// placement puts them, a new one otherwise. It holds what a data
    /// layer's draw reads, one transform uniform per panel laid out as
    /// [`Self::create_chart_view`] lays them out, and no raster: its grid
    /// and decoration textures are single transparent texels, and it is
    /// never painted.
    fn ink_view(&self, id: ChartId, kept: Option<ChartView>) -> Result<ChartView> {
        let (config, panel_rect, scale) = self.chart_display_config(id)?;
        let panels = expand_for_render(&config)?;
        let places = panel_places(&config, &panels, panel_rect);
        if let Some(view) = kept
            && view.display_scale.to_bits() == scale.to_bits()
            && view.overlay_views.len() + 1 == places.len()
            && std::iter::once(&view)
                .chain(&view.overlay_views)
                .zip(&places)
                .all(|(view, place)| view.panel_rect == place.rect)
        {
            // Each panel's start table follows the document (#645).
            #[cfg(feature = "genomic")]
            let mut view = view;
            #[cfg(feature = "genomic")]
            for (index, panel) in panels.iter().enumerate() {
                let layer = if index == 0 {
                    &mut view
                } else {
                    &mut view.overlay_views[index - 1]
                };
                data_render::GenomicStarts::refresh(
                    &mut layer.genomic,
                    &self.device,
                    &self.queue,
                    &self.gpu_ledger,
                    &layer.transform_buffer,
                    panel,
                )?;
            }
            return Ok(view);
        }
        let mut places = panels.iter().zip(&places);
        let (base, place) = places
            .next()
            .ok_or(FiggyError::internal("a document draws a base panel"))?;
        let mut view = self.create_ink_panel_view(base, place.rect, scale)?;
        view.overlay_views
            .try_reserve_exact(panels.len() - 1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "ink view panels",
                reason: error.to_string(),
            })?;
        for (panel, place) in places {
            view.overlay_views
                .push(self.create_ink_panel_view(panel, place.rect, scale)?);
        }
        Ok(view)
    }

    /// One panel of an ink view: its transform uniform, and placeholders
    /// for the rasters [`Self::create_panel_view`] draws.
    fn create_ink_panel_view(
        &self,
        config: &Config,
        panel_rect: Rect,
        scale: f32,
    ) -> Result<ChartView> {
        let grid = self.create_layer_texture(&[0; 4], 1, 1)?;
        let decoration = self.create_layer_texture(&[0; 4], 1, 1)?;
        let transform = data_render::scatter_transform_from_config(config);
        let transform_buffer = TrackedBuffer::new(
            &self.gpu_ledger,
            GpuResourceKind::Uniform,
            data_render::create_scatter_transform_uniform_buffer(&self.device, &transform),
        );
        let transform_bg = data_render::create_scatter_transform_bind_group(
            &self.device,
            &self.transform_bgl,
            &transform_buffer,
        );
        // The ink pass draws a genomic series through its genomic entry,
        // so the panel has its start table (#645).
        #[cfg(feature = "genomic")]
        let mut genomic = None;
        #[cfg(feature = "genomic")]
        data_render::GenomicStarts::refresh(
            &mut genomic,
            &self.device,
            &self.queue,
            &self.gpu_ledger,
            &transform_buffer,
            config,
        )?;
        Ok(ChartView {
            grid_texture: grid.texture,
            grid_bind_group: grid.bind_group,
            decoration_texture: decoration.texture,
            decoration_bind_group: decoration.bind_group,
            annotation_underlay: None,
            annotation_overlay: None,
            annotation_map: crate::annotation::AnnotationMap::empty(
                crate::annotation::pixel_space_for_config(config),
            ),
            annotation_selected: None,
            annotation_guides: crate::layout::SnapGuides::NONE,
            annotation_rect: panel_rect,
            layer_stamps: ChartViewLayerStamps {
                grid: 1,
                decoration: 1,
                annotations: 1,
            },
            transform_buffer,
            transform_bg,
            #[cfg(feature = "genomic")]
            genomic,
            content_revision: Arc::new(std::sync::atomic::AtomicU64::new(1)),
            stream_revision: Arc::new(std::sync::atomic::AtomicU64::new(1)),
            panel_rect,
            display_scale: scale,
            grid_space_gen: None,
            tick_warnings: Vec::new(),
            legend_warnings: Vec::new(),
            lattice_warnings: Vec::new(),
            render_warnings: Vec::new(),
            overlay_views: Vec::new(),
            raster_key: None,
            raster_generation: 1,
            raster_source: None,
            annotation_key: None,
        })
    }
}

#[cfg(test)]
impl Renderer {
    /// Show registered chart `id` as `request` sees it and run one
    /// on-screen prepare, so its pick reads drawn ink (#381): letterboxed
    /// onto the request's display panel, or as stored when the panel is the
    /// stored document at 1x. Test support.
    pub(crate) fn shown_for_pick(&mut self, id: ChartId, request: &GpuPickRequest) -> &mut Self {
        let panel = request.display_panel_px;
        let document = self.chart_config(id).unwrap().document_area();
        if request.display_scale != 1.0 || panel != document {
            assert_eq!((panel.x, panel.y), (0, 0), "a display panel at the origin");
            self.set_chart_display(id, Some((panel.width, panel.height)))
                .unwrap();
        }
        let (config, rect, scale) = self.chart_display_config(id).unwrap();
        let chart = Chart::new(config.into_owned());
        let mut view = self
            .create_chart_view(
                &chart,
                rect,
                crate::ViewOptions::new().with_display_scale(scale),
            )
            .unwrap();
        self.prepare_registered(&mut [RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .unwrap();
        self
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// The resolve pass writes a series slot past any 8 or 16 bit range
    /// (rule 10), only where the data layer has a channel above 1/255, and a
    /// later series overwrites an earlier one where both ink: the mask holds
    /// `R32Uint` slots, so a panel's series count is not capped.
    #[test]
    fn the_resolve_pass_writes_any_slot_where_the_series_inked() {
        let (device, queue) = crate::test_gpu::device();
        let pipeline = InkMaskPipeline::new(&device, None);
        let layer = |texels: [[u8; 4]; 4]| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 4,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                texture.as_image_copy(),
                texels.as_flattened(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(16),
                    rows_per_image: None,
                },
                texture.size(),
            );
            texture
        };
        // The first series inks texels 0 and 1, the second 1 and 2 (texel
        // 2 only by its alpha, 2/255); texel 3 carries 1/255, no ink.
        let first = layer([[255, 0, 0, 255], [0, 0, 255, 255], [0; 4], [1, 1, 1, 1]]);
        let second = layer([[0; 4], [255, 255, 255, 255], [0, 0, 0, 2], [1, 1, 1, 1]]);
        let mask = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 4,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: INK_MASK_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mask_view = mask.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (low, high) = (70_001u32, u32::MAX - 1);
        let mut encoder = device.create_command_encoder(&Default::default());
        for (texture, slot, clear) in [(&first, low, true), (&second, high, false)] {
            let source = pipeline.source(&device, &texture.create_view(&Default::default()));
            let whole = Rect {
                x: 0,
                y: 0,
                width: 4,
                height: 1,
            };
            pipeline.record(&mut encoder, &source, &mask_view, slot, clear, whole);
        }
        encoder.copy_texture_to_buffer(
            mask.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: None,
                },
            },
            mask.size(),
        );
        queue.submit([encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the device completes the mask");
        let mapped = readback
            .slice(..)
            .get_mapped_range()
            .expect("the readback maps");
        let slots: Vec<u32> = mapped[..16]
            .chunks_exact(4)
            .map(|texel| u32::from_le_bytes([texel[0], texel[1], texel[2], texel[3]]))
            .collect();
        assert_eq!(slots, [low, high, high, 0]);
    }
}
