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
/// It is drawn series by series in the frame's order, every series'
/// fill and then every series' body, each drawn on its own with its own
/// pipelines; the resolve pass then writes its slot where it inked, so a
/// later pass overwrites an earlier one and a marker over a later series'
/// fill keeps the marker's series. A 3D panel keeps its depth
/// between the series, so a surface behind an earlier one leaves it the
/// owner. It costs 4 bytes per panel pixel, and drawing it one panel
/// pass and one resolve pass per series (one more of each for a series
/// with a fill), once per display key, when a pick first reads it.
///
/// Every panel of a registered chart has one, whatever its draw style:
/// each layer of a layered document (overlays, subplots, line offset
/// members) is its own panel. The on-screen prepare checks it against its
/// [`ResidentDisplayKey`], which is the resident display's invalidation,
/// and on a change keeps the frame's series as a [`PendingInk`] instead of
/// drawing (#692): a host that never picks never pays for the draw, and a
/// drag that changes the key every frame pays for it once, at the pick.
/// An export never touches it.
///
/// A mask is keyed by its chart and panel, not by the view the chart is
/// drawn into: a chart shown in several views at once has the mask of its
/// most recent on-screen prepare. It goes with its chart
/// ([`ChartMut::remove`]) or a panel the chart no longer draws as; a
/// live chart's mask is in use, so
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
    /// What the mask is drawn from: the series of the last on-screen
    /// prepare that checked it (#692). Kept after a pick draws part of the
    /// mask, so a later pick elsewhere can draw its own part. `None` once
    /// the pool was laid out again or the target pipelines rebuilt, until
    /// the next on-screen prepare.
    pub(in crate::renderer) pending: Option<PendingInk>,
    /// The box of the mask, in mask texels, that holds this key's ink
    /// (#692): `None` while nothing is drawn. A pick draws only around its
    /// own read window, which is all it reads; outside the box the mask is
    /// 0 and is never read.
    pub(in crate::renderer) drawn: Option<Rect>,
}

/// The least width and height of an ink mask's drawn box, in mask texels
/// (#692): a hover that moves a few pixels reads inside the box the pick
/// before drew. Not a cap; a wider read window draws a wider box.
const INK_BOX_MIN: u32 = 256;

/// The texels of a `(w, h)` mask that a pick's read window `bounds`
/// (canvas texels, as [`crate::gpu_pick::InkRead::bounds`]) covers, the
/// mask placed at `origin`; `None` when they do not meet.
fn ink_window(bounds: [i64; 4], origin: [i64; 2], (w, h): (u32, u32)) -> Option<Rect> {
    let x0 = (bounds[0] - origin[0]).max(0);
    let y0 = (bounds[1] - origin[1]).max(0);
    let x1 = (bounds[2] - origin[0]).min(i64::from(w));
    let y1 = (bounds[3] - origin[1]).min(i64::from(h));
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
fn ink_box_holds(outer: &Rect, inner: &Rect) -> bool {
    let end = |a: u32, b: u32| u64::from(a) + u64::from(b);
    outer.x <= inner.x
        && outer.y <= inner.y
        && end(inner.x, inner.width) <= end(outer.x, outer.width)
        && end(inner.y, inner.height) <= end(outer.y, outer.height)
}

/// The box drawn for read window `window` of a `(w, h)` mask: the window
/// widened about its centre to [`INK_BOX_MIN`] on each axis, inside the
/// mask.
fn ink_box(window: Rect, (w, h): (u32, u32)) -> Rect {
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

/// A panel's ink mask draw, deferred from the on-screen prepare to the first
/// pick that reads the mask (#692). It shares the frame's prepared series and
/// piece transforms (refcounted GPU handles, no value copied, rule 2), so a
/// later edit of the chart does not change what it draws; the next prepare
/// that changes the key replaces it. Recorded only while the pool layout and
/// the target pipelines it was prepared against are current (the mask's
/// [`ResidentDisplayKey`] holds both generations): a relayout retires the
/// pool buffer its layers bind.
pub(in crate::renderer) struct PendingInk {
    pub(in crate::renderer) series: Arc<Vec<PreparedSeries>>,
    pub(in crate::renderer) piece_transforms: Arc<PieceTransforms>,
    /// The panel's data pieces, relative to the panel.
    pub(in crate::renderer) pieces: super::composite::DataPieces,
    /// Whether the panel draws with depth and stencil (a 3D camera or a
    /// stencil clip).
    pub(in crate::renderer) depth: bool,
    /// Keeps the view's transform uniform, which the series bind, alive
    /// until the draw is recorded: the host may drop the view between the
    /// prepare and the first pick (#692).
    pub(in crate::renderer) _transform_charge: crate::gpu_memory::SharedCharge,
}

impl Renderer {
    /// Draw the parts of chart `id`'s ink masks that a pick reading the
    /// canvas texels `bounds` ([`crate::gpu_pick::InkRead::bounds`]) needs
    /// (#692), all in one submission batched by
    /// [`INK_MASK_PASSES_PER_SUBMIT`] passes: each series of a panel on its
    /// own into a transient transparent target, as the resident display
    /// draws it, and after each the resolve pass that writes its slot where
    /// it inked, so the topmost owner is left. Every pass is scissored to
    /// the mask's box ([`ink_box`]) around the read window, so a pick
    /// shades only the texels it can read. A mask whose box already holds
    /// the window is not drawn again. A mask that cannot be drawn (the pool
    /// was laid out again, or the target pipelines rebuilt, since its
    /// prepare) keeps the box it holds; one whose box misses the window is
    /// dropped: that panel has no ink until the chart's next on-screen
    /// prepare.
    pub(in crate::renderer) fn record_pending_ink(&mut self, id: ChartId, bounds: [i64; 4]) {
        let (pool_layout, target_pipelines) = (
            self.pool.layout_generation(),
            self.target_pipeline_generation,
        );
        let window = |mask: &InkMask| {
            ink_window(
                bounds,
                [i64::from(mask.panel_rect.x), i64::from(mask.panel_rect.y)],
                mask.key.size,
            )
        };
        let held = |mask: &InkMask, window: &Rect| {
            mask.drawn
                .as_ref()
                .is_some_and(|box_| ink_box_holds(box_, window))
        };
        self.ink_masks.retain_mut(|mask| {
            if mask.chart != id {
                return true;
            }
            if mask.key.pool_layout_generation != pool_layout
                || mask.key.target_pipeline_generation != target_pipelines
            {
                mask.pending = None;
            }
            mask.pending.is_some() || window(mask).is_none_or(|window| held(mask, &window))
        });
        if !self.ink_masks.iter().any(|mask| {
            mask.chart == id
                && mask.pending.is_some()
                && window(mask).is_some_and(|window| !held(mask, &window))
        }) {
            return;
        }
        let pipeline = self.ink_mask_pipeline.get_or_insert_with(|| {
            InkMaskPipeline::new(&self.device, self.pipeline_cache.as_ref())
        });
        let new_encoder = |device: &wgpu::Device| {
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("panel ink masks"),
            })
        };
        let mut encoder: Option<wgpu::CommandEncoder> = None;
        // Series passes recorded into the current command buffer.
        let mut batched = 0usize;
        for mask in self.ink_masks.iter_mut().filter(|mask| mask.chart == id) {
            let Some(window) = window(mask).filter(|window| !held(mask, window)) else {
                continue;
            };
            let Some(pending) = mask.pending.as_ref() else {
                continue;
            };
            let clip = ink_box(window, mask.key.size);
            mask.drawn = Some(clip);
            #[cfg(test)]
            {
                self.ink_mask_draws += 1;
            }
            let (w, h) = mask.key.size;
            // The data layer, drawn as the resident display draws it, into
            // targets that live until the submission completes.
            let layer = super::prepare::panel_texture(
                &self.device,
                &self.gpu_ledger,
                "panel ink layer",
                (w, h),
                1,
                self.surface_format,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            );
            let msaa = (self.target_sample_count > 1).then(|| {
                super::prepare::panel_texture(
                    &self.device,
                    &self.gpu_ledger,
                    "panel ink layer",
                    (w, h),
                    self.target_sample_count,
                    self.surface_format,
                    wgpu::TextureUsages::RENDER_ATTACHMENT,
                )
            });
            let depth = pending.depth.then(|| {
                super::prepare::create_composite_depth(
                    &self.device,
                    &self.gpu_ledger,
                    (w, h),
                    self.target_sample_count,
                )
            });
            let layer_view = layer.create_view(&Default::default());
            let msaa_view = msaa
                .as_ref()
                .map(|texture| texture.create_view(&Default::default()));
            let depth_view = depth
                .as_ref()
                .map(|texture| texture.create_view(&Default::default()));
            let encoder = encoder.get_or_insert_with(|| new_encoder(&self.device));
            let series_list: Vec<_> = pending.series.iter().map(PreparedSeries::layers).collect();
            let own = own_piece_layers(&pending.series, &pending.piece_transforms);
            let all = super::composite::PieceSeries::of(&series_list, &own);
            let source = pipeline.source(&self.device, &layer_view);
            let mask_view = mask.texture.create_view(&Default::default());
            // A panel without series is cleared to no ink.
            if series_list.is_empty() {
                pipeline.record(encoder, &source, &mask_view, 0, true, clip);
            }
            // Each series alone, in the frame's order: every series' fills,
            // then every series' bodies. Its slot overwrites what was
            // recorded before wherever it inks, so a marker over a later
            // series' fill stays the owner. A 3D panel keeps its depth from
            // pass to pass. A series with no fill skips the fill step.
            let mut first = true;
            for steps in [
                super::prepare::CompositeSteps::Fills,
                super::prepare::CompositeSteps::Bodies,
            ] {
                for (index, slot) in (0..series_list.len()).zip(1u32..) {
                    let layers = &series_list[index];
                    if steps == super::prepare::CompositeSteps::Fills
                        && layers.area.is_none()
                        && layers.region.is_none()
                    {
                        continue;
                    }
                    super::prepare::draw_panel_composite(
                        encoder,
                        super::prepare::PanelCompositeTargets {
                            color: msaa_view.as_ref().unwrap_or(&layer_view),
                            resolve: msaa_view.as_ref().map(|_| &layer_view),
                            depth: depth_view.as_ref(),
                            depth_carried: Some(!first),
                            clip: Some(clip),
                        },
                        (w, h),
                        &pending.pieces,
                        all.series(index),
                        steps,
                    );
                    pipeline.record(encoder, &source, &mask_view, slot, first, clip);
                    first = false;
                    // The passes go out in batches, so no command buffer
                    // grows with the series count: a long one can trip a
                    // driver's per-command-buffer time limit (Metal's
                    // watchdog lost the device at 5,000 series in one). The
                    // batch size is not a cap; every series is recorded.
                    batched += 1;
                    if batched == super::prepare::INK_MASK_PASSES_PER_SUBMIT {
                        let full = std::mem::replace(encoder, new_encoder(&self.device));
                        self.queue.submit([full.finish()]);
                        batched = 0;
                    }
                }
            }
        }
        if let Some(encoder) = encoder {
            self.queue.submit([encoder.finish()]);
        }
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
