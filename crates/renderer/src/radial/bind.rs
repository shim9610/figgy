//! Frame sizes and the frame and export bind groups.

use super::*;

impl RadialCache {
    /// The physical size of `chart`'s frame at logical `size` and `scale`,
    /// after the checks every frame passes: a valid chart whose shown
    /// labels have text, a canvas of at least 1x1 at a scale of at least 0.5
    /// (#904: a canvas below 160x160 is laid out with smaller reserves),
    /// inside the device's texture limit. An export draws the whole chart,
    /// so it takes this size.
    pub(super) fn frame_size(
        &self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
    ) -> crate::Result<(u32, u32)> {
        let physical = self.chart_size(chart, size, scale)?;
        self.fits_texture(physical)?;
        Ok(physical)
    }

    /// [`Self::frame_size`] without the texture limit: the chart's physical
    /// size, which a frame drawn in a window ([`Self::window`]) may take
    /// past the limit (#615).
    pub(super) fn chart_size(
        &self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
    ) -> crate::Result<(u32, u32)> {
        chart
            .validate()
            .map_err(|error| RadialError::Invalid(error.into_kind()))?;
        if !chart.labels_have_text() {
            return Err(RadialError::Invalid(crate::RuleKind::RadialLabelWithoutText).into());
        }
        if size.0 == 0 || size.1 == 0 || !scale.is_finite() || scale < 0.5 {
            return Err(RadialError::Invalid(crate::RuleKind::RadialCanvasSize).into());
        }
        let width = (size.0 as f64 * f64::from(scale)).round();
        let height = (size.1 as f64 * f64::from(scale)).round();
        // A dimension past u32 is past every device's texture limit too.
        if width > f64::from(u32::MAX) || height > f64::from(u32::MAX) {
            return Err(self.texture_limit((u32::MAX, u32::MAX)).into());
        }
        Ok((width as u32, height as u32))
    }

    /// The window of a chart of `physical` pixels that a frame draws
    /// (#615): `visible`, a non-empty rectangle inside the chart in its
    /// physical pixels, or the whole chart for `None`. Only the window has
    /// to fit the device's texture limit.
    pub(super) fn window(
        &self,
        physical: (u32, u32),
        visible: Option<crate::layout::Rect>,
    ) -> crate::Result<crate::layout::Rect> {
        let whole = crate::layout::Rect {
            x: 0,
            y: 0,
            width: physical.0,
            height: physical.1,
        };
        let window = visible.unwrap_or(whole);
        if window.width == 0 || window.height == 0 || !window.within(&whole) {
            return Err(RadialError::Invalid(crate::RuleKind::RadialVisibleWindow).into());
        }
        self.fits_texture((window.width, window.height))?;
        Ok(window)
    }

    /// `window` grown so the shader's lifted inside glyphs read only texels
    /// of the label raster (#615): a hovered slice's inside glyphs are read
    /// from the rows below by up to the largest lift, and bilinearly from
    /// the next texel on each side, so the window takes those rows and one
    /// pixel around it, inside the chart and the texture limit. A chart
    /// whose slices cannot lift keeps `window`. Where the limit or the
    /// chart's edge cuts the growth, a lifted glyph near that edge may draw
    /// less of itself than the whole chart's frame does.
    pub(super) fn lift_reach(
        &self,
        chart: &RadialChart,
        physical: (u32, u32),
        window: crate::layout::Rect,
    ) -> crate::layout::Rect {
        // The largest lift over every node, each by its own style, as the
        // layout reads it per slice.
        let lift_of = |style: &model::RadialStyle| {
            f64::from(style.hover_lift.max(0.0))
                * f64::from(style.tilt_degrees.to_radians().sin().abs())
        };
        let most = (0..chart.group_count())
            .flat_map(|group| {
                (0..chart.group_len(group))
                    .filter_map(move |index| chart.slice(model::RadialTarget { group, index }))
            })
            .map(|s| lift_of(s.style.as_ref().unwrap_or(&chart.style)))
            .fold(lift_of(&chart.style), f64::max);
        let lift = most * f64::from(physical.0.max(physical.1)) / 2.0;
        if !(lift > 0.0) {
            return window;
        }
        let limit = self.gpu.device().limits().max_texture_dimension_2d;
        let reach = (lift.ceil() as u32).saturating_add(1);
        let grow = |lo: u32, length: u32, whole: u32, before: u32, after: u32| {
            let start = lo.saturating_sub(before);
            let end = lo.saturating_add(length).saturating_add(after).min(whole);
            // Cut at the limit, keeping the window itself.
            let end = end.min(start.saturating_add(limit)).max(lo + length);
            (start.max(end.saturating_sub(limit)).min(lo), end)
        };
        let (x0, x1) = grow(window.x, window.width, physical.0, 1, 1);
        let (y0, y1) = grow(window.y, window.height, physical.1, 1, reach);
        crate::layout::Rect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }

    /// Refuses a texture of `size` physical pixels past the device's limit,
    /// naming both (#615).
    fn fits_texture(&self, size: (u32, u32)) -> crate::Result<()> {
        let limit = self.gpu.device().limits().max_texture_dimension_2d;
        if size.0 > limit || size.1 > limit {
            return Err(self.texture_limit(size).into());
        }
        Ok(())
    }

    fn texture_limit(&self, size: (u32, u32)) -> RadialError {
        RadialError::TextureLimit {
            size,
            limit: self.gpu.device().limits().max_texture_dimension_2d,
        }
    }

    /// The GPU inputs of one frame of layout `l`: its `globals`, its sectors
    /// and the bind group that reads them with the label texture `labels`.
    pub(super) fn bind_frame(
        &self,
        globals: &Globals,
        l: &layout::Layout,
        labels: &TrackedTexture,
    ) -> crate::Result<(TrackedBuffer, TrackedBuffer, wgpu::BindGroup)> {
        let device = self.gpu.device();
        // gpu-alloc: Uniform
        let uniform = gpu_created(device, "radial globals", || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("radial globals"),
                contents: bytemuck::bytes_of(globals),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        })?;
        let uniform = TrackedBuffer::new(self.gpu.ledger(), GpuResourceKind::Uniform, uniform);
        // gpu-alloc: FieldTable
        let sectors = gpu_created(device, "radial sectors", || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("radial sectors"),
                contents: bytemuck::cast_slice(&l.sectors),
                usage: wgpu::BufferUsages::STORAGE,
            })
        })?;
        let sectors = TrackedBuffer::new(self.gpu.ledger(), GpuResourceKind::FieldTable, sectors);
        let bind_group = self.frame_bind_group(&uniform, &sectors, labels);
        Ok((uniform, sectors, bind_group))
    }

    /// The bind group of one frame: its globals, its sectors and its label
    /// texture.
    fn frame_bind_group(
        &self,
        uniform: &TrackedBuffer,
        sectors: &TrackedBuffer,
        labels: &TrackedTexture,
    ) -> wgpu::BindGroup {
        self.gpu
            .device()
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("radial frame"),
                layout: &self.pipelines.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: sectors.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(
                            &labels.create_view(&Default::default()),
                        ),
                    },
                ],
            })
    }

    /// The bind group that draws `frame` over `background` instead of its
    /// chart's (#313): a uniform of the frame's globals with the background
    /// replaced, next to the frame's own sectors and label texture. The
    /// frame, the renderer's cache and the chart are not changed. `None`
    /// for [`RadialExportBackground::Document`], which draws the frame as
    /// it is.
    pub(super) fn export_bind_group(
        &self,
        frame: &RadialFrame,
        background: RadialExportBackground,
    ) -> crate::Result<Option<(TrackedBuffer, wgpu::BindGroup)>> {
        let color = match background {
            RadialExportBackground::Document => return Ok(None),
            RadialExportBackground::Transparent => crate::Color::new(0.0, 0.0, 0.0, 0.0),
            RadialExportBackground::Color(color) => color,
        };
        let components = [color.r, color.g, color.b, color.a];
        if !components
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        {
            return Err(RadialError::Invalid(crate::RuleKind::RadialTextOrBackground).into());
        }
        self.admit(std::mem::size_of::<Globals>() as u64)?;
        let globals = Globals {
            background: components,
            ..frame.globals
        };
        let device = self.gpu.device();
        // gpu-alloc: Uniform
        let uniform = gpu_created(device, "radial export globals", || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("radial export globals"),
                contents: bytemuck::bytes_of(&globals),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        })?;
        let uniform = TrackedBuffer::new(self.gpu.ledger(), GpuResourceKind::Uniform, uniform);
        let bind_group = self.frame_bind_group(&uniform, &frame.sectors, &frame._annotations);
        Ok(Some((uniform, bind_group)))
    }
}
