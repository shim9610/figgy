//! The frame's globals and clear colour, the prepared frame's decorations,
//! picks and draw, and the pick ticket.

use super::*;

/// The globals of a frame of `chart` laid out as `l`, `width x height`
/// physical pixels, drawn into a target of `format`.
pub(super) fn frame_globals(
    chart: &RadialChart,
    l: &layout::Layout,
    window: crate::layout::Rect,
    format: wgpu::TextureFormat,
) -> Globals {
    Globals {
        // The region drawn is the window (#615): its size, and its corner
        // in the chart next to the shadow flag.
        size: [
            window.width as f32,
            window.height as f32,
            l.sectors.len() as f32,
            2.0,
        ],
        background: [
            chart.background.r,
            chart.background.g,
            chart.background.b,
            chart.background.a,
        ],
        light: [
            chart.style.light[0],
            chart.style.light[1],
            chart.style.light[2],
            0.0,
        ],
        shadow: [
            if chart.style.shadow { 1.0 } else { 0.0 },
            window.x as f32,
            window.y as f32,
            0.0,
        ],
        groups: l.groups,
        meta: [
            if chart.split.is_some() { 2.0 } else { 1.0 },
            if format.is_srgb() { 1.0 } else { 0.0 },
            l.holes[0],
            l.holes[1],
        ],
    }
}

/// The clear colour of an export over `background`: transparent for
/// [`RadialExportBackground::Transparent`], the options' own otherwise.
pub(super) fn export_clear(
    clear: crate::Color,
    background: RadialExportBackground,
) -> crate::Color {
    match background {
        RadialExportBackground::Transparent => crate::Color::new(0.0, 0.0, 0.0, 0.0),
        _ => clear,
    }
}

impl RadialFrame {
    /// The frame's decorations, the plot area, the title and every slice
    /// label with its leader line, on the common `HitMap` / `Selectable` /
    /// `Draggable` / `Resizable` contract with the chart as the state. Each
    /// element places its parts from the chart it is asked about, with the
    /// one placement the label raster draws with, so pass the chart this
    /// frame was prepared from; a drag edits that chart's `decorations`.
    /// The elements measure text themselves: any `MeasureText` may be
    /// passed. Hit-test through [`Self::decoration_at`], which names nothing
    /// outside the canvas.
    pub fn decorations(&self) -> &crate::HitMap<RadialChart> {
        &self.decorations
    }
    /// The topmost decoration at `position` (chart-local logical pixels) of
    /// `chart`, the chart this frame was prepared from; nothing outside the
    /// canvas.
    pub fn decoration_at(&self, chart: &RadialChart, position: [f32; 2]) -> Option<crate::HitId> {
        let canvas = self.space.panel;
        if position.iter().any(|v| !v.is_finite()) || !canvas.contains(position[0], position[1]) {
            return None;
        }
        self.decorations.hit_test(
            chart,
            &crate::CpuTextMeasure::default(),
            position[0],
            position[1],
        )
    }
    /// The hit-map entry of decoration `id`, when the frame draws it.
    pub fn decoration(&self, id: &model::DecorationId) -> Option<crate::HitId> {
        self.decorations.find(&id.element_id())
    }
    /// Every decoration this frame draws, with its hit-map entry: the plot
    /// area, the title, then the slice labels in slice order, main circle
    /// first, then the legend (#825).
    pub fn decoration_ids<'a>(
        &'a self,
        chart: &'a RadialChart,
    ) -> impl Iterator<Item = (crate::HitId, model::DecorationId)> + 'a {
        let labels = (0..chart.group_count())
            .flat_map(|group| {
                (0..chart.group_len(group)).map(move |index| RadialTarget { group, index })
            })
            .map(model::DecorationId::RadialLabel);
        [
            model::DecorationId::DataArea,
            model::DecorationId::ChartTitle,
        ]
        .into_iter()
        .chain(labels)
        .chain(std::iter::once(model::DecorationId::Legend))
        .filter_map(|id| Some((self.decoration(&id)?, id)))
    }
    /// The id of decoration `hit` of `chart`.
    pub fn decoration_id(
        &self,
        chart: &RadialChart,
        hit: crate::HitId,
    ) -> Option<model::DecorationId> {
        self.decoration_ids(chart)
            .find(|(h, _)| *h == hit)
            .map(|(_, id)| id)
    }
    /// The drawn bounds of decoration `hit` of `chart`, its leader line
    /// included.
    pub fn decoration_bounds(
        &self,
        chart: &RadialChart,
        hit: crate::HitId,
    ) -> Option<crate::layout::RectF> {
        use model::select::SelectionGeometry;
        self.decorations
            .get(hit)?
            .bounds(chart, &crate::CpuTextMeasure::default())
    }
    /// Move decoration `hit` of `chart` by a pointer delta through the
    /// common `Draggable` policy, writing `chart.decorations`; `None` for an
    /// unknown hit. A rejected move leaves the chart unchanged. Prepare a
    /// new frame before drawing or hit-testing again.
    pub fn drag_decoration(
        &self,
        chart: &mut RadialChart,
        hit: crate::HitId,
        dx: f32,
        dy: f32,
    ) -> Option<crate::layout::NudgeResult> {
        Some(self.decorations.get(hit)?.as_draggable()?.drag_by(
            chart,
            &crate::CpuTextMeasure::default(),
            dx,
            dy,
        ))
    }
    /// [`Self::drag_decoration`] with the move snapped to guides first
    /// (#440, #465), through the common [`crate::HitMap::drag_snapped`]:
    /// the title and the slice labels snap their drawn box to the centres
    /// of the canvas and the plot area and to the edges and centres of the
    /// other decorations, within `snap`'s reach. `snap` is the gesture
    /// state the host keeps from press to release; it keeps the guides of
    /// the move for [`crate::RadialChartMut::prepare_with_guides`]. A gesture
    /// whose snapping is off ([`crate::layout::DragSnap::off`]) moves as
    /// [`Self::drag_decoration`] does.
    pub fn drag_decoration_snapped(
        &self,
        chart: &mut RadialChart,
        hit: crate::HitId,
        dx: f32,
        dy: f32,
        snap: &mut crate::layout::DragSnap,
    ) -> Option<crate::layout::NudgeResult> {
        let areas = crate::layout::SnapAreas::new(Some(self.space.panel), Some(self.space.plot));
        self.decorations.drag_snapped(
            hit,
            chart,
            &crate::CpuTextMeasure::default(),
            None,
            dx,
            dy,
            areas,
            snap,
        )
    }
    /// The resize handle of decoration `hit` (the plot area) at `position`.
    pub fn decoration_resize_handle(
        &self,
        chart: &RadialChart,
        hit: crate::HitId,
        position: [f32; 2],
    ) -> Option<crate::resize::ResizeHandle> {
        self.decorations
            .get(hit)?
            .as_resizable()?
            .hit_resize_handle(
                chart,
                &crate::CpuTextMeasure::default(),
                position[0],
                position[1],
            )
    }
    /// Resize decoration `hit` (the plot area) of `chart` by dragging
    /// `handle`; both edges move or neither does.
    pub fn resize_decoration(
        &self,
        chart: &mut RadialChart,
        hit: crate::HitId,
        handle: crate::resize::ResizeHandle,
        dx: f32,
        dy: f32,
    ) -> Option<crate::layout::NudgeResult> {
        Some(self.decorations.get(hit)?.as_resizable()?.resize_by(
            chart,
            &crate::CpuTextMeasure::default(),
            handle,
            dx,
            dy,
        ))
    }
    /// The selection box of decoration `hit` of `chart`, inside the canvas:
    /// a title wider than the canvas is selected as what the canvas shows.
    pub fn decoration_selection_box(
        &self,
        chart: &RadialChart,
        hit: crate::HitId,
    ) -> Option<crate::SelectionBox> {
        self.decorations
            .selection_box(hit, chart, &crate::CpuTextMeasure::default())
            .map(|b| b.clipped_to(self.space.panel))
    }
    /// True when annotation GPU storage is shared (e.g. hover/material-only edits).
    pub fn shares_annotations_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self._annotations, &other._annotations)
    }
    /// The anchor space of this frame for the annotation layer, in logical
    /// pixels: the canvas and the plot area, without value axes (ratio
    /// anchors only).
    pub fn annotation_space(&self) -> model::annotation::PixelSpace {
        self.space
    }
    /// Request the slice drawn under `position` (chart-local logical
    /// pixels): the visible surface nearest the camera, with tilt, gap,
    /// rounding, explode and the hover lift, picked on the GPU by the draw's
    /// own sector ray-march and occlusion rule from this frame's sectors.
    /// Resolve the ticket with [`RadialPickTicket::resolve`]; a position
    /// outside the canvas, or not finite, resolves to `None` at once.
    pub fn pick(self: &Arc<Self>, position: [f32; 2]) -> crate::Result<RadialPickTicket> {
        self.request_pick(position, false)
    }
    /// [`Self::pick`] on the unlifted surfaces, for hover hysteresis: a host
    /// keeps the previous hover while the pointer is in its unraised
    /// footprint, even where the lifted surface moved away.
    pub fn pick_at_rest(self: &Arc<Self>, position: [f32; 2]) -> crate::Result<RadialPickTicket> {
        self.request_pick(position, true)
    }
    fn request_pick(
        self: &Arc<Self>,
        position: [f32; 2],
        rest: bool,
    ) -> crate::Result<RadialPickTicket> {
        if position.iter().any(|v| !v.is_finite()) || self.targets.is_empty() {
            return Ok(RadialPickTicket::none());
        }
        let pixel = [position[0] * self.scale, position[1] * self.scale];
        if pixel[0] < 0.0
            || pixel[1] < 0.0
            || pixel[0] >= self.size.0 as f32
            || pixel[1] >= self.size.1 as f32
        {
            return Ok(RadialPickTicket::none());
        }
        self.gpu.health().check()?;
        let device = self.gpu.device();
        // gpu-alloc: PickScratch
        let query = gpu_created(device, "radial pick query", || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("radial pick query"),
                contents: bytemuck::bytes_of(&RadialPickQueryGpu {
                    pixel,
                    count: self.targets.len() as u32,
                    rest: u32::from(rest),
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        })?;
        let query = TrackedBuffer::new(self.gpu.ledger(), GpuResourceKind::PickScratch, query);
        // gpu-alloc: PickScratch
        let result = gpu_created(device, "radial pick result", || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("radial pick result"),
                size: RADIAL_PICK_RESULT_BYTES,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        })?;
        let result = TrackedBuffer::new(self.gpu.ledger(), GpuResourceKind::PickScratch, result);
        // gpu-alloc: Readback
        let readback = gpu_created(device, "radial pick readback", || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("radial pick readback"),
                size: RADIAL_PICK_RESULT_BYTES,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?;
        let readback = TrackedBuffer::new(self.gpu.ledger(), GpuResourceKind::Readback, readback);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("radial pick"),
            layout: &self.pick_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: query.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.sectors.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: result.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("radial pick"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("radial pick"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pick_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&result, 0, &readback, 0, RADIAL_PICK_RESULT_BYTES);
        self.gpu.queue().submit([encoder.finish()]);
        Ok(RadialPickTicket {
            pending: Some(PendingRadialPick {
                frame: Arc::clone(self),
                readback: GpuReadback::map(self.gpu.device(), self.gpu.health(), &readback, None),
                _readback: readback,
                _scratch: [query, result],
            }),
        })
    }
    /// The CPU twin's pick on this frame's sectors, for the GPU pick's
    /// agreement test only.
    #[cfg(feature = "test-internals")]
    #[doc(hidden)]
    pub fn cpu_twin_pick(&self, position: [f32; 2], rest: bool) -> Option<RadialTarget> {
        crate::pick::cpu_twin::radial_pick(
            &self.geometry,
            &self.targets,
            position,
            self.scale,
            self.size,
            rest,
        )
    }

    /// Physical target dimensions, rounded from logical size times scale.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
    /// The part of the chart this frame draws, in its physical pixels
    /// (#615): the `visible` rectangle of
    /// [`crate::RadialChartMut::prepare_visible`], or the whole chart. A
    /// draw into an area of [`Self::size`] draws only this part of it;
    /// picks and decorations still answer for the whole chart.
    pub fn window(&self) -> crate::layout::Rect {
        self.window
    }
    /// Draw the frame at the top-left corner of the pass's attachment, which
    /// has this frame's size, the renderer's format and its target sample
    /// count: [`Self::draw_in`] with the whole attachment as the region.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let area = self.area_at([0, 0]);
        let whole = crate::PaintTarget::new(self.size);
        let window = self.window_in(area);
        self.record(
            pass,
            self.target_pipeline(),
            &self.bind_group,
            whole,
            area,
            window,
        );
    }
    /// Draw the frame into `area` of the pass's attachment, a target of
    /// `target_size` physical pixels with the renderer's format and target
    /// sample count (#572), as a Cartesian chart draws into its chart area
    /// through [`crate::Renderer::paint_prepared`]: the viewport is `area`,
    /// which may reach past the target, and the scissor is `area` clipped to
    /// the target. An area wholly outside the target records nothing.
    /// Nothing outside `area` is touched; the host decides the pass's
    /// clear/load policy. A host that draws inside a clipped region of its
    /// UI, or places the chart partly left of or above the target, calls
    /// [`Self::draw_to`] instead.
    ///
    /// `area` is in physical pixels and has this frame's [`Self::size`]:
    /// prepare the frame at the area's logical size and the host's scale.
    /// Another size records nothing and returns
    /// [`crate::FiggyError::StalePreparedFrame`]; prepare again for it.
    ///
    /// Picks, hover and decorations take chart-local logical pixels: map a
    /// pointer at target pixel `p` through the same area, as
    /// `[(p[0] - area.x as f32) / scale, (p[1] - area.y as f32) / scale]`.
    ///
    /// # See also
    ///
    /// [`Self::draw_to`], for a host whose region is clipped (a scroll
    /// area) or may lie partly left of or above the target. Use `draw_in`
    /// when the area is on the target and nothing clips it but the target.
    pub fn draw_in(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target_size: (u32, u32),
        area: crate::layout::Rect,
    ) -> crate::Result<()> {
        self.draw_to(pass, crate::PaintTarget::new(target_size), area)
    }
    /// [`Self::draw_in`] into a [`crate::PaintTarget`] (#581): the target's
    /// size with the host's clip and a signed offset. The viewport is
    /// `area` moved by the offset, which may start left of or above the
    /// target, and the scissor is that rectangle cut by the target and the
    /// clip, so the chart keeps its place and size and nothing outside the
    /// clip is touched. A pointer at target pixel `p` maps through
    /// `area` moved by the offset. [`crate::PaintTarget::place`] gives the
    /// `area` and the target for a signed corner.
    ///
    /// # See also
    ///
    /// [`Self::draw_in`], which takes the target's size alone: the same
    /// draw with no clip and no offset.
    pub fn draw_to(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: crate::PaintTarget,
        area: crate::layout::Rect,
    ) -> crate::Result<()> {
        let clip = self.placed(target, area)?;
        if let Some(clip) = clip {
            if let Some(offscreen) = &self.offscreen {
                offscreen.paint(pass, target, self.window_in(area));
                return Ok(());
            }
            let pipeline = self.target_pipeline();
            self.record(pass, pipeline, &self.bind_group, target, area, clip);
        }
        Ok(())
    }
    /// The window drawn by the export's draw into a texture of its size with
    /// `blit`'s format (#987): what [`Self::draw_to`] pastes on a browser
    /// that refuses viewports past the attachment. The fullscreen draw
    /// shades every sample of a pixel alike, so it needs no samples.
    pub(super) fn draw_offscreen(
        &self,
        blit: &crate::renderer::OffscreenBlit,
    ) -> crate::Result<crate::renderer::DrawnOffscreen> {
        let size = (self.window.width, self.window.height);
        crate::renderer::DrawnOffscreen::draw(&self.gpu, blit, size, false, |pass| {
            let corner = [-(self.window.x as i32), -(self.window.y as i32)];
            let target = crate::PaintTarget::new(size).with_offset(corner);
            let area = self.area_at([0, 0]);
            let whole = crate::layout::Rect {
                x: 0,
                y: 0,
                width: size.0,
                height: size.1,
            };
            self.record(pass, &self.pipeline, &self.bind_group, target, area, whole);
        })
    }
    /// Whether the frame was drawn offscreen at its prepare (#987). Test
    /// support.
    #[cfg(feature = "test-internals")]
    pub fn drawn_offscreen(&self) -> bool {
        self.offscreen.is_some()
    }
    /// The export's draw into its own single-sample target, with
    /// `bind_group` in place of the frame's own when given: an export's
    /// background override
    /// ([`crate::RadialChartMut::export_rgba_with_background`]).
    pub(super) fn draw_export(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bind_group: Option<&wgpu::BindGroup>,
    ) {
        let area = self.area_at([0, 0]);
        let bind_group = bind_group.unwrap_or(&self.bind_group);
        let whole = crate::PaintTarget::new(self.size);
        let window = self.window_in(area);
        self.record(pass, &self.pipeline, bind_group, whole, area, window);
    }
    /// The scissor of a draw of this frame into `area` of `target`: `None`
    /// when the area lies wholly outside the target or its clip, and an
    /// error when the area does not have the frame's size.
    fn placed(
        &self,
        target: crate::PaintTarget,
        area: crate::layout::Rect,
    ) -> crate::Result<Option<crate::layout::Rect>> {
        if (area.width, area.height) != self.size {
            return Err(crate::FiggyError::StalePreparedFrame {
                reason: format!(
                    "radial frame of {}x{} px drawn into an area of {}x{} px",
                    self.size.0, self.size.1, area.width, area.height
                ),
            });
        }
        Ok(target.clamp(self.window_in(area)))
    }
    /// The frame's window ([`Self::window`]) inside `area`, the chart's
    /// region: where the frame's pixels are drawn.
    fn window_in(&self, area: crate::layout::Rect) -> crate::layout::Rect {
        crate::layout::Rect {
            x: area.x + self.window.x,
            y: area.y + self.window.y,
            width: self.window.width,
            height: self.window.height,
        }
    }
    /// The frame's area with its top-left corner at `origin`.
    fn area_at(&self, [x, y]: [u32; 2]) -> crate::layout::Rect {
        crate::layout::Rect {
            x,
            y,
            width: self.size.0,
            height: self.size.1,
        }
    }
    /// Whether the frame draws the host's target with a multisampled
    /// pipeline: for the renderer's target-change test.
    #[cfg(test)]
    pub(crate) fn draws_multisampled(&self) -> bool {
        self.target.is_some()
    }
    /// The pipeline for the host's target: the multisampled one when the
    /// renderer's target is multisampled.
    fn target_pipeline(&self) -> &wgpu::RenderPipeline {
        self.target.as_ref().unwrap_or(&self.pipeline)
    }
    fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        bind_group: &wgpu::BindGroup,
        target: crate::PaintTarget,
        area: crate::layout::Rect,
        clip: crate::layout::Rect,
    ) {
        target.set_viewport(pass, self.window_in(area));
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl RadialPickTicket {
    fn none() -> Self {
        Self { pending: None }
    }
    /// The slice the GPU picked, or `None` where no sector is drawn. The
    /// bundle's poll thread completes the wait on native (see
    /// [`RendererDevice::new`]).
    pub async fn resolve(mut self) -> crate::Result<Option<RadialTarget>> {
        if let Some(pending) = &mut self.pending {
            pending
                .readback
                .wait()
                .await
                .map_err(radial_readback_error)?;
        }
        self.finish()
    }

    /// [`Self::resolve`], polling the device on this thread until the pick
    /// completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_blocking(mut self) -> crate::Result<Option<RadialTarget>> {
        if let Some(pending) = &mut self.pending {
            pending
                .readback
                .wait_blocking()
                .map_err(radial_readback_error)?;
        }
        self.finish()
    }

    /// The pick if it has completed, or the ticket back, without blocking.
    pub fn try_resolve(mut self) -> crate::Result<crate::TryResolve<Option<RadialTarget>, Self>> {
        if let Some(pending) = &mut self.pending
            && !pending
                .readback
                .poll_ready()
                .map_err(radial_readback_error)?
        {
            return Ok(crate::TryResolve::Pending(self));
        }
        self.finish().map(crate::TryResolve::Ready)
    }

    /// After a wait: the sector the result names.
    fn finish(&mut self) -> crate::Result<Option<RadialTarget>> {
        let Some(mut pending) = self.pending.take() else {
            return Ok(None);
        };
        let result = pending
            .readback
            .finish(|mapped| *bytemuck::from_bytes::<RadialPickResultGpu>(mapped))
            .map_err(radial_readback_error)?;
        if result.hit == 0 {
            return Ok(None);
        }
        pending
            .frame
            .targets
            .get(result.index as usize)
            .copied()
            .map(Some)
            .ok_or_else(|| {
                RadialError::Gpu("radial pick returned no sector of the frame".into()).into()
            })
    }
}
