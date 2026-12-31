//! The scatter transform: the uniform every data shader maps data to the
//! panel with, its bind group and its derivation from a Config.

use super::*;

/// Shared transform uniform for scatter / line / errorbar shaders.
///
/// 320 bytes (eight `vec2<f32>` fields, one `array<vec4<f32>, 3>` at
/// offset 64, stride 16, two polar `vec4<f32>` at 112 and 128, two
/// ternary `vec4<f32>` at 144 and 160, the break table
/// `array<vec4<f32>, 6>` at 176, its `vec4<f32>` info at 272, the
/// probability scale codes at 288, the marker window at 304 and the fade at
/// 320, WGSL
/// uniform layout). Pixel sizes (point radius, cap half-length) live in
/// [`PrimitiveStyle`]; shaders convert them to NDC via `pixel_to_ndc`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ScatterTransform {
    pub data_min: [f32; 2],    // offset 0
    pub data_max: [f32; 2],    // offset 8
    pub data_min_lo: [f32; 2], // offset 16
    pub data_max_lo: [f32; 2], // offset 24
    /// Per-axis flag: 0.0 = linear, 1.0 = log10.
    pub scale_log: [f32; 2], // offset 32
    /// `(2 / chart_w, 2 / chart_h)` — 1 pixel in NDC. Shaders multiply pixel
    /// sizes (line width, point radius, cap half-length) by this.
    pub pixel_to_ndc: [f32; 2], // offset 40
    /// Affine from an axis-normalized SSoT coordinate into panel `t`.
    /// Layout margins belong here, never in `data_min` / `data_max`.
    pub data_to_panel_scale: [f32; 2], // offset 48
    pub data_to_panel_offset: [f32; 2], // offset 56
    /// Generic per-panel style parameter slots mirrored by WGSL `Transform`,
    /// packed by the renderer's style table (`StyleVariant::pack_params`, flat
    /// `[f32; 12]` split into three vec4 slots). All zeros in precise mode —
    /// the precise entry points never read them. Sketch:
    /// `[0] = [amplitude_px, wavelength_px, seed as f32, 0.0]`, rest 0;
    /// milkyway: `[0] = [star_density, ribbon_width_px,
    /// ribbon_intensity, seed as f32]`, `[1] = [star_scale, spread_px,
    /// faint_bias, planet_rim]`, `[2] = [structure_scale, star_brightness,
    /// 0, 0]`; constellation: `[0] = [star_opacity, line_opacity, 0.0,
    /// 0.0]`, rest 0. Seeds are stored as f32 (exact up to 2^24) and shaders
    /// recover them via `u32(...)`. Independently of style, `[2][2]` is
    /// reserved for the global point-base u32 bit pattern (resident: zero).
    /// Streamed point/errorbar entries recover it with `bitcast<u32>`, not
    /// numeric conversion, preserving global identities above 2^24.
    pub style_params: [[f32; 4]; 3], // offset 64 → 112 byte
    /// `Config.polar`, all zero in a rectangular chart: `(flag, zero angle
    /// in radians, radians per angle-axis value signed by the direction,
    /// inner radius fraction)`. With the flag set, `data_to_ndc` maps the x column
    /// to an angle around the data area's centre and the y axis fraction to
    /// a radius between the inner ring and `polar_extent[3]`.
    pub polar_angle: [f32; 4], // offset 112
    /// `(sector start, sector end in angle-axis values; end <= start is the
    /// full circle, arc pieces per line segment or 0 for chords, outer radius
    /// in pixels)`.
    pub polar_extent: [f32; 4], // offset 128 → 144 byte
    /// `Config.ternary`, all zero otherwise: the corners L (x's 100 %) and T
    /// (y's 100 %) in NDC, `(L.x, L.y, T.x, T.y)`. With the flag in
    /// `ternary_r` set, a ternary entry places a sample at the corners
    /// weighted by its three components (`ternary_ndc`).
    pub ternary_lt: [f32; 4], // offset 144
    /// `(R.x, R.y, flag, 0)`: the corner R (c's 100 %) in NDC and 1 for a
    /// ternary chart.
    pub ternary_r: [f32; 4], // offset 160
    /// Broken axes (#200): up to [`MAX_AXIS_BREAKS`](crate::config::MAX_AXIS_BREAKS)
    /// cuts per axis, x in `[0, 3)` and y in `[3, 6)`, each `(from, to,
    /// start, end)`: the raw `t` interval of the cut values and the gap it
    /// is drawn as ([`crate::layout::BreakKnot`]), in the shader's `t`,
    /// which the `inverted` swap of `data_min` / `data_max` has already
    /// mirrored. Unused entries are zero.
    pub breaks: [[f32; 4]; 6], // offset 176
    /// `(cuts on x, cuts on y, piece scale x, piece scale y)`; zero cuts is
    /// the identity.
    pub break_info: [f32; 4], // offset 272
    /// Probability axes (#209): `(code x, code y, 0, 0)`, 0 for a linear or
    /// logarithmic axis, 1 normal, 2 Weibull, 3 logistic, 4 Web Mercator
    /// (#699, `probability_code`). On a probability axis `scale_log` is 0
    /// and `data_min` / `data_max` hold `F⁻¹` of the axis bounds; on a Web
    /// Mercator axis they hold the bounds' latitudes.
    pub scale_prob: [f32; 4], // offset 288
    /// Where a marker's centre must lie for the marker to be drawn when
    /// the chart draws markers whole past the plot edge (#895,
    /// `Config::clip_markers`): `(x0, y0, x1, y1)` in the panel's NDC, the
    /// data area or the piece this transform draws. All zero (`x1 <= x0`)
    /// keeps every marker, clipped by the scissor as before.
    pub marker_window: [f32; 4], // offset 304
    /// The dimmed selection look (#1040, `RowsLook::Dim`): `(fade, 0, 0,
    /// 0)`, where a body fragment entry multiplies its premultiplied colour
    /// by `1 - fade`. Zero, an exact multiply by one, on every transform
    /// but a dimmed series' own (`ScatterTransform::faded`); highlight, picked and
    /// pick entries never read it.
    pub fade: [f32; 4], // offset 320 → 336 byte
}

/// The fade of [`ScatterTransform`] that draws a series at full opacity.
pub const NO_FADE: [f32; 4] = [0.0; 4];

/// The marker window of [`ScatterTransform`] that keeps every marker
/// (#895): the chart clips them at the plot edge.
pub const NO_MARKER_WINDOW: [f32; 4] = [0.0; 4];

impl ScatterTransform {
    /// The marker window (#895) of the band `[x0, x1, y0, y1]` of the data
    /// area, as fractions in the shader's `t`, in this transform's panel
    /// NDC, widened by a thousandth of a pixel so a marker exactly at an
    /// axis end stays inside it. The band is placed by the unshifted map
    /// of a `Panels` axis: a piece's own transform moves its samples there.
    pub(crate) fn marker_window_of(&self, band: [f64; 4]) -> [f32; 4] {
        let ndc = |f: f64, axis: usize| {
            (f * f64::from(self.data_to_panel_scale[axis])
                + f64::from(self.data_to_panel_offset[axis]))
                * 2.0
                - 1.0
        };
        let slack = |axis: usize| f64::from(self.pixel_to_ndc[axis]) * 1e-3;
        [
            (ndc(band[0], 0) - slack(0)) as f32,
            (ndc(band[2], 1) - slack(1)) as f32,
            (ndc(band[1], 0) + slack(0)) as f32,
            (ndc(band[3], 1) + slack(1)) as f32,
        ]
    }
}

/// The probability codes of a chart with no probability axis.
#[cfg(any(test, feature = "test-internals"))]
pub const NO_PROBABILITY: [f32; 4] = [0.0; 4];

/// The shader's scale code of a Web Mercator axis (#699): `data_min` /
/// `data_max` hold the latitudes of the axis bounds in degrees, and the
/// shader places a value relative to the lower bound.
pub(crate) const MERCATOR_CODE: f32 = 4.0;

/// The shader's code for `scale` (`Transform.scale_prob`): 0 for a linear
/// or logarithmic axis, 1 normal, 2 Weibull, 3 logistic, 4 Web Mercator.
pub(crate) fn probability_code(scale: &crate::config::AxisScale) -> f32 {
    use crate::config::{AxisScale, ProbabilityScale};
    match scale {
        AxisScale::Linear | AxisScale::Logarithmic => 0.0,
        AxisScale::Probability(ProbabilityScale::Normal) => 1.0,
        AxisScale::Probability(ProbabilityScale::Weibull) => 2.0,
        AxisScale::Probability(ProbabilityScale::Logistic) => 3.0,
        AxisScale::WebMercator => MERCATOR_CODE,
        // #551: a variant this renderer does not know; covered by
        // `AxisScale::ALL`. No probability transform.
        _ => 0.0,
    }
}

impl ScatterTransform {
    /// The lowest shader set a pipeline that reads this transform can be
    /// (`shader_assembly::AssemblySet`, #299): [`AssemblySet::Mercator`]
    /// when either axis has a Web Mercator scale, [`AssemblySet::Full`]
    /// when either holds cuts or has a probability scale or the chart is
    /// polar, [`AssemblySet::Basic`] otherwise.
    ///
    /// [`AssemblySet::Mercator`]: crate::shader_assembly::AssemblySet::Mercator
    /// [`AssemblySet::Full`]: crate::shader_assembly::AssemblySet::Full
    /// [`AssemblySet::Basic`]: crate::shader_assembly::AssemblySet::Basic
    pub(crate) fn shader_set_needed(&self) -> crate::shader_assembly::AssemblySet {
        use crate::shader_assembly::AssemblySet;
        if self.scale_prob[0] == MERCATOR_CODE || self.scale_prob[1] == MERCATOR_CODE {
            AssemblySet::Mercator
        } else if self.break_info[0] > 0.0
            || self.break_info[1] > 0.0
            || self.scale_prob[0] > 0.5
            || self.scale_prob[1] > 0.5
            || self.polar_angle[0] > 0.5
        {
            AssemblySet::Full
        } else {
            AssemblySet::Basic
        }
    }
}

impl ScatterTransform {
    /// This transform with everything it places moved by `offset_px` render
    /// pixels, x right and y down (#903, `SeriesConfig::pixel_offset` times
    /// the display or export scale). Only the panel offset moves: it is
    /// applied after the axis map and the break remap (`axis_pair_to_t`),
    /// so the move is the same number of pixels on every axis scale, broken
    /// or not, and the marker window and every other field stay put. One
    /// pixel of the target is `pixel_to_ndc / 2` of panel `t`; NDC y is up.
    pub(crate) fn moved_by_px(mut self, offset_px: [f32; 2]) -> Self {
        self.data_to_panel_offset[0] += offset_px[0] * self.pixel_to_ndc[0] * 0.5;
        self.data_to_panel_offset[1] -= offset_px[1] * self.pixel_to_ndc[1] * 0.5;
        self
    }

    /// This transform with its bodies drawn at `opacity` (#1040, the
    /// dimmed selection look): the fade every body fragment entry applies.
    pub(crate) fn faded(mut self, opacity: f32) -> Self {
        self.fade = [1.0 - opacity.clamp(0.0, 1.0), 0.0, 0.0, 0.0];
        self
    }
}

/// The break table entries of an unbroken chart.
pub const NO_BREAKS: [[f32; 4]; 6] = [[0.0; 4]; 6];
/// The break info of an unbroken chart.
pub const NO_BREAK_INFO: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// `(breaks, break_info)` of [`ScatterTransform`] for the x axis `x` and
/// the y axis `y`, drawn `lens` (the data area's width and height) long
/// (#249): their [`crate::layout::BreakMap`]s in the shader's `t`,
/// mirrored on an inverted axis, where the shader's `t` runs from the
/// axis' far end.
pub(crate) fn break_constants(
    x: &crate::config::AxisOptions,
    y: &crate::config::AxisOptions,
    lens: [f32; 2],
) -> ([[f32; 4]; 6], [f32; 4]) {
    let mut breaks = NO_BREAKS;
    let mut info = NO_BREAK_INFO;
    for (axis, options) in [x, y].into_iter().enumerate() {
        // A `Panels` axis has no cut remap: each piece is drawn at its own
        // linear map ([`panels_scale`], `DataPieces`).
        if panels_scale(options, lens[axis]).is_some() {
            continue;
        }
        let map = crate::layout::BreakMap::of(options, lens[axis]);
        let knots = map.knots();
        info[axis] = knots.len() as f32;
        info[2 + axis] = map.scale() as f32;
        for (k, knot) in knots.iter().enumerate() {
            let entry = if options.inverted {
                // The mirror of the cuts: the last one first.
                let knot = knots[knots.len() - 1 - k];
                [
                    1.0 - knot.to,
                    1.0 - knot.from,
                    1.0 - knot.end,
                    1.0 - knot.start,
                ]
            } else {
                [knot.from, knot.to, knot.start, knot.end]
            };
            breaks[3 * axis + k] = entry.map(|v| v as f32);
        }
    }
    (breaks, info)
}

/// The piece scale of a broken axis drawn as [`AxisBreakStyle::Panels`]
/// (#200) drawn `len` logical pixels long, `None` for any other axis. Such
/// an axis' transform maps data at
/// its first piece's linear map (the shader's `t` times this scale) and each
/// piece is drawn with that map moved by the piece's shift, so every piece
/// keeps its own linear scale and a mark crossing a gap is clipped at each
/// piece's edge.
///
/// [`AxisBreakStyle::Panels`]: crate::config::AxisBreakStyle::Panels
pub(crate) fn panels_scale(axis: &crate::config::AxisOptions, len: f32) -> Option<f64> {
    let style = axis.breaks.as_ref()?.style;
    let map = crate::layout::BreakMap::of(axis, len);
    (style == crate::config::AxisBreakStyle::Panels && map.is_broken()).then(|| map.scale())
}

/// Admission headroom for one immutable streamed point/errorbar transform.
pub(crate) const STREAM_POINT_TRANSFORM_BYTES: u64 = std::mem::size_of::<ScatterTransform>() as u64;

/// Snapshot transform metadata with an exact global point identity. The
/// caller must admit [`STREAM_POINT_TRANSFORM_BYTES`] before allocation and
/// validate that its local draw range fits the global u32 index domain.
///
/// The bind group owns the uniform's GPU handle; its matching charge must be
/// retained by the same prepared packet. No source payload is copied, and the
/// shared view transform is never rewritten. Arc-driven line/star identities
/// have their own replay state and must not use this point-base field.
pub(crate) fn create_stream_point_transform_bind_group(
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    transform: &ScatterTransform,
    global_base: u32,
) -> crate::Result<(wgpu::BindGroup, crate::gpu_memory::SharedCharge)> {
    let mut chunk_transform = *transform;
    chunk_transform.style_params[2][2] = f32::from_bits(global_base);
    let tally = crate::gpu_memory::ChargeTally::new();
    let buffer = crate::gpu_memory::charged_buffer_init(
        &tally,
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("figgy streamed point transform"),
            contents: bytemuck::bytes_of(&chunk_transform),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    )?;
    let bind_group = create_scatter_transform_bind_group(device, layout, &buffer);
    let charge = crate::gpu_memory::shared_charge(
        tally,
        ledger,
        crate::gpu_memory::GpuResourceKind::Uniform,
    );
    Ok((bind_group, charge))
}

/// Allocate the transform uniform buffer with `COPY_DST` so subsequent
/// updates can use `queue.write_buffer` instead of recreating it.
pub fn create_scatter_transform_uniform_buffer(
    device: &wgpu::Device,
    transform: &ScatterTransform,
) -> wgpu::Buffer {
    // gpu-alloc: caller
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("figgy scatter transform uniform"),
        contents: bytemuck::bytes_of(transform),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    })
}

/// Overwrite the uniform buffer in place. Call on resize or autoscale change.
pub fn update_scatter_transform(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    transform: &ScatterTransform,
) {
    queue.write_buffer(buffer, 0, bytemuck::bytes_of(transform));
}

/// Bind-group layout for the transform uniform. Render entries use it in the
/// vertex/fragment stages; exact histogram/field picking uses the same bytes in
/// compute so hit geometry cannot diverge from the draw transform.
pub fn create_scatter_transform_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy scatter transform bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT.union(wgpu::ShaderStages::COMPUTE),
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        },
    )
}

/// Bind the transform uniform buffer into the layout above.
pub fn create_scatter_transform_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy scatter transform bg"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    })
}

/// Build a [`ScatterTransform`] from a `Config`.
///
/// The transform copies the Config SSoT axis range into `(hi, lo)` fields.
/// Data-area placement is a separate affine, so layout margins can never
/// silently replace the range the GPU draws against.
pub fn scatter_transform_from_config(config: &Config) -> ScatterTransform {
    let ca = &config.chart_area.0;
    let chart_w = ca.width.max(1) as f32;
    let chart_h = ca.height.max(1) as f32;

    use crate::config::AxisScale;
    // A categorical axis is linear over its category range (and refuses a
    // probability scale in validation).
    let log_x = matches!(config.bottom_x.scale, AxisScale::Logarithmic)
        && config.bottom_x.categories.is_none();
    let log_y =
        matches!(config.left_y.scale, AxisScale::Logarithmic) && config.left_y.categories.is_none();
    let prob_x = if config.bottom_x.categories.is_none() {
        probability_code(&config.bottom_x.scale)
    } else {
        0.0
    };
    let prob_y = if config.left_y.categories.is_none() {
        probability_code(&config.left_y.scale)
    } else {
        0.0
    };

    // For log and probability axes, guard only the axis range. Data values
    // still follow the shader's out-of-domain handling. A probability axis
    // holds `F⁻¹` of its bounds (#209), in f64 before the hi/lo split.
    let to_log = |v: f64| v.log10();
    let axis_range = |axis: &crate::config::AxisOptions, log: bool, prob: f32| {
        if log {
            let (min, max) = crate::chart::guarded_log_range(axis.min, axis.max);
            (to_log(min), to_log(max))
        } else if prob == MERCATOR_CODE {
            crate::layout::guarded_mercator_range(axis.min, axis.max)
        } else if prob > 0.0 {
            let (min, max) = crate::layout::guarded_probability_range(axis.min, axis.max);
            let forward = |p: f64| axis.scale.forward(p).unwrap_or(0.0);
            (forward(min), forward(max))
        } else {
            axis.data_range()
        }
    };
    let (data_min_x, data_max_x) = axis_range(&config.bottom_x, log_x, prob_x);
    let (data_min_y, data_max_y) = axis_range(&config.left_y, log_y, prob_y);

    let scale_log = [if log_x { 1.0 } else { 0.0 }, if log_y { 1.0 } else { 0.0 }];
    let scale_prob = [prob_x, prob_y, 0.0, 0.0];

    // 1 px in NDC: NDC spans 2 across chart_w pixels.
    let pixel_to_ndc = [2.0 / chart_w, 2.0 / chart_h];

    // Per-style shader parameters, packed by the style table's `pack_params`
    // (renderer/style.rs). Precise mode writes zeros — the precise entry points
    // never read them, so the output is unaffected. The export path's
    // `Config::scaled` already multiplied the style's pixel dims (e.g. sketch
    // amplitude/wavelength) by the DPI scale; pack functions read them as-is.
    let packed = match crate::renderer::style_variant(&config.draw_style) {
        Some(v) => (v.pack_params)(&config.draw_style),
        None => [0.0; 12],
    };
    let style_params = [
        [packed[0], packed[1], packed[2], packed[3]],
        [packed[4], packed[5], packed[6], packed[7]],
        [packed[8], packed[9], packed[10], packed[11]],
    ];
    let orient_axis = |min: f64, max: f64, inverted: bool| {
        if inverted { (max, min) } else { (min, max) }
    };
    let (data_to_panel_scale, data_to_panel_offset) = config.data_area().map_or_else(
        |_| ([1.0, 1.0], [0.0, 0.0]),
        |area| {
            let da = area.0;
            let rel_x = (da.x as i64 - ca.x as i64) as f64;
            let rel_y = (da.y as i64 - ca.y as i64) as f64;
            let chart_w64 = f64::from(chart_w);
            let chart_h64 = f64::from(chart_h);
            let sx = rel_x / chart_w64;
            let ex = (rel_x + f64::from(da.width)) / chart_w64;
            let sy = (chart_h64 - (rel_y + f64::from(da.height))) / chart_h64;
            let ey = (chart_h64 - rel_y) / chart_h64;
            ([(ex - sx) as f32, (ey - sy) as f32], [sx as f32, sy as f32])
        },
    );

    let (data_min_x, data_max_x) = orient_axis(data_min_x, data_max_x, config.bottom_x.inverted);
    let (data_min_y, data_max_y) = orient_axis(data_min_y, data_max_y, config.left_y.inverted);
    // A Web Mercator axis (#699) holds its first bound's latitude and that
    // plus the Mercator span between the bounds in degrees, computed here
    // in f64: the shader places a value relative to the first bound, and
    // the span is the `range` its callers form (`probability.wgsl`).
    let mercator_span = |min: f64, max: f64, prob: f32| {
        if prob != MERCATOR_CODE {
            return max;
        }
        let forward = |v: f64| {
            crate::config::AxisScale::WebMercator
                .forward(v)
                .unwrap_or(0.0)
        };
        min + (forward(max) - forward(min)).to_degrees()
    };
    let data_max_x = mercator_span(data_min_x, data_max_x, prob_x);
    let data_max_y = mercator_span(data_min_y, data_max_y, prob_y);
    // A `Panels` axis maps at its first piece's linear map: `t` times the
    // piece scale, a range shortened by that factor from its start.
    // The axes' drawn lengths (#249): the data area's width and height.
    let lens = config
        .data_area()
        .map_or([0.0; 2], |area| [area.0.width as f32, area.0.height as f32]);
    let at_first_piece = |min: f64, max: f64, axis: &crate::config::AxisOptions, len: f32| {
        panels_scale(axis, len).map_or(max, |scale| min + (max - min) / scale)
    };
    let data_max_x = at_first_piece(data_min_x, data_max_x, &config.bottom_x, lens[0]);
    let data_max_y = at_first_piece(data_min_y, data_max_y, &config.left_y, lens[1]);
    let (min_x_hi, min_x_lo) = crate::data::split_f64_to_f32_pair(data_min_x);
    let (max_x_hi, max_x_lo) = crate::data::split_f64_to_f32_pair(data_max_x);
    let (min_y_hi, min_y_lo) = crate::data::split_f64_to_f32_pair(data_min_y);
    let (max_y_hi, max_y_lo) = crate::data::split_f64_to_f32_pair(data_max_y);
    let (polar_angle, polar_extent) = transform_constants(config);
    let (ternary_lt, ternary_r) = ternary_constants(config, *ca, chart_w, chart_h);
    let (breaks, break_info) = break_constants(&config.bottom_x, &config.left_y, lens);
    let mut transform = ScatterTransform {
        data_min: [min_x_hi, min_y_hi],
        data_max: [max_x_hi, max_y_hi],
        data_min_lo: [min_x_lo, min_y_lo],
        data_max_lo: [max_x_lo, max_y_lo],
        scale_log,
        pixel_to_ndc,
        data_to_panel_scale,
        data_to_panel_offset,
        style_params,
        polar_angle,
        polar_extent,
        ternary_lt,
        ternary_r,
        breaks,
        break_info,
        scale_prob,
        marker_window: NO_MARKER_WINDOW,
        fade: NO_FADE,
    };
    // Markers drawn whole past the plot edge (#895): a marker is kept
    // where its centre lies in the data area. Only a rectangular chart
    // takes the setting.
    if !config.clips_markers() && matches!(config.coordinates(), ::model::Coordinates::Cartesian) {
        transform.marker_window = transform.marker_window_of([0.0, 1.0, 0.0, 1.0]);
    }
    transform
}

/// `(ternary_lt, ternary_r)` of [`ScatterTransform`] for `config`: the
/// triangle's corners ([`Config::ternary_geometry`]) in the NDC of the
/// panel `ca` of `chart_w × chart_h` pixels, all zero for any other chart.
pub(crate) fn ternary_constants(
    config: &Config,
    ca: crate::layout::Rect,
    chart_w: f32,
    chart_h: f32,
) -> ([f32; 4], [f32; 4]) {
    let Some(geometry) = config.ternary_geometry() else {
        return ([0.0; 4], [0.0; 4]);
    };
    let ndc = |p: [f32; 2]| {
        [
            (p[0] - ca.x as f32) / chart_w * 2.0 - 1.0,
            1.0 - (p[1] - ca.y as f32) / chart_h * 2.0,
        ]
    };
    let [l, t, r] = geometry.corners.map(ndc);
    ([l[0], l[1], t[0], t[1]], [r[0], r[1], 1.0, 0.0])
}

/// `(polar_angle, polar_extent)` of [`ScatterTransform`] for `config`: all
/// zero for a rectangular chart. The angle words are the chart's
/// [`AngleMap`](crate::AngleMap): a numeric angle axis reads its
/// values in the angle unit from the zero angle inside the sector, and a
/// categorical one puts category `i` at `i / n` of the turn or the sector,
/// its window `[0, n]`.
pub(crate) fn transform_constants(config: &Config) -> ([f32; 4], [f32; 4]) {
    let (Some(_), Some(map), Some(geometry)) = (
        config.polar(),
        config.polar_angle_map(),
        config.polar_geometry(),
    ) else {
        return ([0.0; 4], [0.0; 4]);
    };
    let [start, end] = map.window.unwrap_or([0.0, 0.0]);
    (
        [
            1.0,
            map.zero_radians as f32,
            map.radians_per_value as f32,
            config.polar_inner_fraction(),
        ],
        [
            start as f32,
            end as f32,
            crate::line_step::arc_pieces(config.polar()) as f32,
            geometry.radius,
        ],
    )
}
