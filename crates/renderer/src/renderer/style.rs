//! GPU styles for series: the draw-style variants and their packed
//! parameters, the style sets and style maps, and the create_style_for_series
//! entry points.

use super::*;

/// Discriminant for cached per-style pipeline sets.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum StyleKey {
    Sketch,
    Milkyway,
    Constellation,
}

/// Everything the renderer needs to know about one stylized mode up front;
/// the per-format GPU objects live in the [`StyleSet`] the key maps to.
pub(crate) struct StyleVariant {
    pub(crate) key: StyleKey,
    pub(crate) needs_arc_prefix: bool,
    /// Packs all three vec4 slots mirrored by
    /// [`data_render::ScatterTransform::style_params`].
    pub(crate) pack_params: fn(&DrawStyle) -> [f32; 12],
}

/// sketch: `[0] = (amplitude_px, wavelength_px, seed, 0)`, rest 0.
pub(super) fn pack_sketch_params(style: &DrawStyle) -> [f32; 12] {
    match style.sketch().map(model::internal::fields::sketch_options) {
        Some(model::internal::fields::SketchOptionsFields {
            amplitude_px,
            wavelength_px,
            seed,
        }) => [
            *amplitude_px,
            *wavelength_px,
            *seed as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        None => [0.0; 12],
    }
}

/// milkyway: `[0] = (star_density, ribbon_width_px, ribbon_intensity,
/// seed)`, `[1] = (star_scale, spread_px, faint_bias, planet_rim)`,
/// `[2] = (structure_scale, star_brightness, 0, 0)`.
/// `glow`/`nebula`/`dust` are CPU-raster parameters and never reach the GPU.
pub(super) fn pack_milkyway_params(style: &DrawStyle) -> [f32; 12] {
    match style
        .milkyway()
        .map(model::internal::fields::milkyway_options)
    {
        Some(model::internal::fields::MilkywayOptionsFields {
            star_density,
            ribbon_width_px,
            ribbon_intensity,
            star_scale,
            star_brightness,
            spread_px,
            structure_scale,
            faint_bias,
            glow: _,
            nebula: _,
            dust: _,
            planet_rim,
            seed,
        }) => [
            *star_density,
            *ribbon_width_px,
            *ribbon_intensity,
            *seed as f32,
            *star_scale,
            *spread_px,
            *faint_bias,
            *planet_rim,
            *structure_scale,
            *star_brightness,
            0.0,
            0.0,
        ],
        None => [0.0; 12],
    }
}

/// constellation: `[0] = (star_opacity, line_opacity, 0, 0)`,
/// `[1]`/`[2]` = 0.
/// Only ScatterLine series use this style.
pub(super) fn pack_constellation_params(style: &DrawStyle) -> [f32; 12] {
    match style
        .constellation()
        .map(model::internal::fields::constellation_options)
    {
        Some(model::internal::fields::ConstellationOptionsFields {
            star_opacity,
            line_opacity,
        }) => [
            *star_opacity,
            *line_opacity,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        None => [0.0; 12],
    }
}

pub(super) static SKETCH_VARIANT: StyleVariant = StyleVariant {
    key: StyleKey::Sketch,
    needs_arc_prefix: true,
    pack_params: pack_sketch_params,
};

pub(super) static MILKYWAY_VARIANT: StyleVariant = StyleVariant {
    key: StyleKey::Milkyway,
    // Ribbon profile and every star attribute are arc-length parameterized.
    needs_arc_prefix: true,
    pack_params: pack_milkyway_params,
};

pub(super) static CONSTELLATION_VARIANT: StyleVariant = StyleVariant {
    key: StyleKey::Constellation,
    needs_arc_prefix: false,
    pack_params: pack_constellation_params,
};

/// Style lookup. None for Precise.
pub(crate) fn style_variant(style: &DrawStyle) -> Option<&'static StyleVariant> {
    match style {
        DrawStyle::Precise => None,
        DrawStyle::Sketch(_) => Some(&SKETCH_VARIANT),
        DrawStyle::Milkyway(_) => Some(&MILKYWAY_VARIANT),
        DrawStyle::Constellation(_) => Some(&CONSTELLATION_VARIANT),
        _ => None,
    }
}

/// One style's compiled GPU objects against one target format. Styles differ
/// structurally (sketch swaps entry points; milkyway draws additive star
/// passes and carries baked textures; constellation renders scatter stars
/// plus a connecting line), so the set is an enum and the draw side matches
/// once.
pub(super) enum StyleSet {
    Sketch {
        line: wgpu::RenderPipeline,
        scatter: wgpu::RenderPipeline,
        errorbar: wgpu::RenderPipeline,
        /// The sketch stem (#206): `vs_stem_sketch` into `fs_stem`.
        stem: wgpu::RenderPipeline,
        line_verts: u32,
        /// The single-lane variants (#630) of the members, in
        /// [`SketchMember`] order.
        lanes: [data_render::LaneVariants; 4],
    },
    Milkyway(data_render::MilkywaySet),
    Constellation(data_render::PointConstellationSet),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_style_set(
    key: StyleKey,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    queue: &wgpu::Queue,
    shaders: &mut data_render::ShaderModules,
    transform_bgl: &wgpu::BindGroupLayout,
    style_bgl: &wgpu::BindGroupLayout,
    star_data_bgl: &wgpu::BindGroupLayout,
    surface_format: wgpu::TextureFormat,
    sample_count: u32,
) -> StyleSet {
    match key {
        StyleKey::Sketch => {
            let bgls = [transform_bgl, style_bgl];
            let member = |shaders: &mut data_render::ShaderModules, m| {
                sketch_member(
                    m,
                    device,
                    cache,
                    shaders,
                    bgls,
                    surface_format,
                    sample_count,
                    data_render::SlotLanes::PAIRS,
                )
            };
            StyleSet::Sketch {
                line: member(shaders, SketchMember::Line),
                scatter: member(shaders, SketchMember::Scatter),
                errorbar: member(shaders, SketchMember::Errorbar),
                stem: member(shaders, SketchMember::Stem),
                line_verts: data_render::LINE_SKETCH_VERTICES_PER_INSTANCE,
                lanes: std::array::from_fn(|_| data_render::LaneVariants::default()),
            }
        }
        StyleKey::Milkyway => StyleSet::Milkyway(data_render::create_milkyway_set(
            device,
            cache,
            queue,
            shaders,
            transform_bgl,
            style_bgl,
            star_data_bgl,
            surface_format,
            sample_count,
        )),
        StyleKey::Constellation => {
            StyleSet::Constellation(data_render::create_point_constellation_set(
                device,
                cache,
                queue,
                shaders,
                transform_bgl,
                style_bgl,
                surface_format,
                sample_count,
            ))
        }
    }
}

/// A sketch style member, the index of its lane variants (#630).
#[derive(Clone, Copy)]
pub(super) enum SketchMember {
    Line,
    Scatter,
    Errorbar,
    Stem,
}

impl SketchMember {
    const ALL: [Self; 4] = [Self::Line, Self::Scatter, Self::Errorbar, Self::Stem];
}

/// The sketch member `member` over `lanes` (#630).
#[allow(clippy::too_many_arguments)]
fn sketch_member(
    member: SketchMember,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shaders: &mut data_render::ShaderModules,
    [transform_bgl, style_bgl]: [&wgpu::BindGroupLayout; 2],
    surface_format: wgpu::TextureFormat,
    sample_count: u32,
    lanes: data_render::SlotLanes,
) -> wgpu::RenderPipeline {
    match member {
        SketchMember::Line => data_render::create_line_pipeline(
            device,
            cache,
            shaders.line(),
            &[Some(transform_bgl), Some(style_bgl)],
            data_render::LINE_SLOTS,
            surface_format,
            sample_count,
            ("vs_sketch", "fs_main", "figgy line styled pipeline"),
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::PrimitiveTopology::TriangleStrip,
            None,
            lanes,
        ),
        SketchMember::Scatter => data_render::create_scatter_pipeline(
            device,
            cache,
            shaders.scatter(),
            [transform_bgl, style_bgl],
            surface_format,
            sample_count,
            ("vs_sketch", "fs_sketch", "figgy scatter styled pipeline"),
            None,
            false,
            None,
            lanes,
        ),
        SketchMember::Errorbar => data_render::create_errorbar_pipeline(
            device,
            cache,
            shaders.errorbar(),
            [transform_bgl, style_bgl],
            surface_format,
            sample_count,
            ("vs_sketch", "fs_main", "figgy errorbar styled pipeline"),
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            lanes,
        ),
        SketchMember::Stem => data_render::create_errorbar_pipeline(
            device,
            cache,
            shaders.errorbar(),
            [transform_bgl, style_bgl],
            surface_format,
            sample_count,
            ("vs_stem_sketch", "fs_stem", "figgy stem pipeline"),
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            lanes,
        ),
    }
}

impl StyleSet {
    pub(super) fn lanes(&self) -> &[data_render::LaneVariants] {
        match self {
            Self::Sketch { lanes, .. } => lanes,
            Self::Milkyway(set) => &set.lanes,
            Self::Constellation(set) => &set.lanes,
        }
    }

    /// Whether a frame asked for a lane variant of this set that is not
    /// created yet (#630).
    pub(super) fn has_missed_lanes(&self) -> bool {
        self.lanes()
            .iter()
            .any(data_render::LaneVariants::has_missed)
    }

    /// The lane variants created for this set (#630).
    #[cfg(test)]
    pub(super) fn lane_variant_count(&self) -> usize {
        self.lanes()
            .iter()
            .map(data_render::LaneVariants::len)
            .sum()
    }

    /// Create the lane variants a frame missed (#630).
    pub(super) fn ensure_missed_lanes(
        &mut self,
        shaders: &mut data_render::ShaderModules,
        layouts: &device::PreciseLayouts<'_>,
        sample_count: u32,
    ) {
        let bgls = [layouts.transform_bgl, layouts.style_bgl];
        match self {
            Self::Sketch { lanes, .. } => {
                for member in SketchMember::ALL {
                    let variants = &mut lanes[member as usize];
                    for l in variants.take_missed() {
                        let p = sketch_member(
                            member,
                            layouts.device,
                            layouts.cache,
                            shaders,
                            bgls,
                            layouts.surface_format,
                            sample_count,
                            l,
                        );
                        variants.insert(l, p);
                    }
                }
            }
            Self::Milkyway(set) => set.ensure_missed_lanes(
                layouts.device,
                layouts.cache,
                shaders,
                bgls,
                layouts.surface_format,
                sample_count,
            ),
            Self::Constellation(set) => set.ensure_missed_lanes(
                layouts.device,
                layouts.cache,
                shaders,
                bgls,
                layouts.surface_format,
                sample_count,
            ),
        }
    }
}

pub(super) fn premul_rgba(c: Color) -> [f32; 4] {
    let a = c.a.clamp(0.0, 1.0);
    [c.r * a, c.g * a, c.b * a, a]
}

pub(super) fn scatter_style_slot_gpu(
    slot: &DataScatterPointStyleConfig,
    scale: f32,
    mask_color: u32,
    mask_radius: u32,
    mask_shape: u32,
) -> data_render::ScatterStyleSlotGpu {
    let model::internal::fields::DataScatterPointStyleConfigFields {
        point_color,
        point_shape,
        point_size,
        outline_color,
        outline_width,
        ground,
    } = model::internal::fields::data_scatter_point_style_config(slot);
    let mut mask = 0u32;
    let mut color_premul = [0.0; 4];
    let mut radius_px = 0.0;
    let mut shape_id = 0.0;
    if let Some(c) = *point_color {
        mask |= mask_color;
        color_premul = premul_rgba(c);
    }
    if let Some(size) = *point_size {
        mask |= mask_radius;
        radius_px = size * scale;
    }
    if let Some(shape) = point_shape {
        mask |= mask_shape;
        shape_id = data_render::shape_id(shape) as f32;
    }
    // The outline and the ground (#821): the width at `scale`, as the
    // radius is.
    let mut outline_premul = [0.0; 4];
    let mut ground_premul = [0.0; 4];
    let mut half_px = 0.0;
    if let Some(c) = *outline_color {
        mask |= data_render::STYLE_MASK_OUTLINE_COLOR;
        outline_premul = premul_rgba(c);
    }
    if let Some(width) = *outline_width {
        mask |= data_render::STYLE_MASK_OUTLINE_WIDTH;
        half_px = width.max(0.0) * 0.5 * scale;
    }
    if let Some(c) = *ground {
        mask |= data_render::STYLE_MASK_GROUND;
        ground_premul = premul_rgba(c);
    }
    data_render::ScatterStyleSlotGpu {
        color_premul,
        meta: [radius_px, shape_id, mask as f32, half_px],
        outline_premul,
        ground_premul,
    }
}

/// A scatter series' marker paint at `scale` (#821, #822), in the
/// precise marker's `Style` lanes (`scatter_columnar.wgsl`): the stroke's
/// half-width in `cap_width_px`, the outline colour in `dash[0]`, the
/// ground in `dash[1]` and the `MARKER_*` bits in `primitive_flags`.
pub(super) fn apply_marker_paint(
    s: &mut PrimitiveStyle,
    outline_color: Option<Color>,
    outline_width: Option<f32>,
    ground: Option<Color>,
    scale: f32,
) {
    s.cap_width_px = marker_stroke_half_px(outline_width, scale);
    let mut flags = 0;
    if outline_width.is_some() {
        flags |= data_render::MARKER_OUTLINED;
    }
    if let Some(c) = outline_color {
        s.dash[0] = premul_rgba(c);
        flags |= data_render::MARKER_OUTLINED | data_render::MARKER_OUTLINE_COLOR;
    }
    s.dash[1] = ground.map_or([0.0; 4], premul_rgba);
    s.primitive_flags = flags;
}

/// A marker's stroke half-width in pixels at `scale`: half the series'
/// `outline_width`, 1.5 logical pixels by default (#822).
pub(crate) fn marker_stroke_half_px(outline_width: Option<f32>, scale: f32) -> f32 {
    outline_width.map_or(data_render::MARKER_STROKE_HALF_PX, |w| w.max(0.0) * 0.5) * scale
}

pub(super) fn errorbar_style_slot_gpu(
    slot: &DataErrorBarPointStyleConfig,
    scale: f32,
    mask_color: u32,
    mask_stem_width: u32,
    mask_cap_half: u32,
    mask_cap_width: u32,
) -> data_render::ErrorBarStyleSlotGpu {
    let model::internal::fields::DataErrorBarPointStyleConfigFields {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width: cap_width_px,
    } = model::internal::fields::data_error_bar_point_style_config(slot);
    let mut mask = 0u32;
    let mut color_premul = [0.0; 4];
    let mut stem_width = 0.0;
    let mut cap_half = 0.0;
    let mut cap_width = 0.0;
    if let Some(c) = *error_bar_color {
        mask |= mask_color;
        color_premul = premul_rgba(c);
    }
    if let Some(width) = *error_bar_width {
        mask |= mask_stem_width;
        stem_width = width * scale;
    }
    if let Some(size) = *error_bar_cap_size {
        mask |= mask_cap_half;
        cap_half = size * scale;
    }
    if let Some(width) = *cap_width_px {
        mask |= mask_cap_width;
        cap_width = width * scale;
    }
    data_render::ErrorBarStyleSlotGpu {
        color_premul,
        meta: [stem_width, cap_half, mask as f32, cap_width],
    }
}

pub(super) fn bar_style_slot_gpu(
    slot: &DataBarBinStyleConfig,
    scale: f32,
) -> data_render::BarStyleSlotGpu {
    const MASK_FILL: u32 = 1;
    const MASK_BORDER_COLOR: u32 = 2;
    const MASK_BORDER_WIDTH: u32 = 4;
    const MASK_GAP: u32 = 8;
    const MASK_WIDTH_RATIO: u32 = 16;

    let model::internal::fields::DataBarBinStyleConfigFields {
        fill_color,
        border_color,
        border_width,
        gap_px: slot_gap_px,
        width_ratio: slot_width_ratio,
    } = model::internal::fields::data_bar_bin_style_config(slot);
    let mut mask = 0u32;
    let mut fill_color_premul = [0.0; 4];
    let mut border_color_premul = [0.0; 4];
    let mut border_width_px = 0.0;
    let mut gap_px = 0.0;
    let mut width_ratio = 1.0;
    if let Some(color) = *fill_color {
        mask |= MASK_FILL;
        fill_color_premul = premul_rgba(color);
    }
    if let Some(color) = *border_color {
        mask |= MASK_BORDER_COLOR;
        border_color_premul = premul_rgba(color);
    }
    if let Some(width) = *border_width {
        mask |= MASK_BORDER_WIDTH;
        border_width_px = if width.is_finite() {
            width.max(0.0) * scale
        } else {
            0.0
        };
    }
    if let Some(gap) = *slot_gap_px {
        mask |= MASK_GAP;
        gap_px = if gap.is_finite() {
            gap.max(0.0) * scale
        } else {
            0.0
        };
    }
    if let Some(ratio) = *slot_width_ratio {
        mask |= MASK_WIDTH_RATIO;
        width_ratio = data_render::sanitize_bar_width_ratio(ratio);
    }
    data_render::BarStyleSlotGpu {
        fill_color_premul,
        border_color_premul,
        params: [border_width_px, gap_px, width_ratio, mask as f32],
        material: [0.0; 4],
        finish: [0.0; 4],
        pattern: [0.0; 4],
        pattern_color: [0.0; 4],
    }
}

/// The per-bar overrides of a category bar series as the bar override table
/// its draw, pick and highlight resolve by row: each override's category id
/// is looked up in `categories` (the axis' categories), its colour sets the
/// fill and its style the outline, the material, the corner radius and the
/// emphasis. An override whose category is not on the axis is skipped (the
/// gate rejects it). An empty list binds the empty table.
#[cfg(feature = "bar")]
pub(super) fn category_bar_style_map(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    categories: &[crate::config::Category],
    bars: &crate::data_config::CategoryBarSeries,
    scale: f32,
) -> Result<data_render::BarStyleMap> {
    let overrides: Vec<data_render::BarStyleOverrideGpu> = bars
        .overrides
        .iter()
        .flatten()
        .filter_map(|o| {
            let row = categories
                .iter()
                .position(|c| c.id == o.target.category_id)?;
            Some(bar_override_record(
                u32::try_from(row).ok()?,
                o.color,
                o.style.as_ref(),
                scale,
            ))
        })
        .collect();
    data_render::create_bar_style_map_with_slots(device, layout, &[], &overrides)
}

/// One bar's override row: `color` sets the fill, `style` the outline, the
/// material, the corner radius and the emphasis. A category bar override
/// and a range bar override (#796) write the same row.
#[cfg(feature = "bar")]
fn bar_override_record(
    bin_index: u32,
    color: Option<Color>,
    style: Option<&crate::data_config::CategoryBarStyle>,
    scale: f32,
) -> data_render::BarStyleOverrideGpu {
    use data_render::{
        BAR_STYLE_MASK_BORDER_COLOR, BAR_STYLE_MASK_BORDER_WIDTH, BAR_STYLE_MASK_FILL,
    };
    let mut record = data_render::BarStyleOverrideGpu {
        bin_index,
        ..bytemuck::Zeroable::zeroed()
    };
    let mut mask = 0;
    if let Some(color) = color {
        mask |= BAR_STYLE_MASK_FILL;
        record.fill_color_premul = premul_rgba(color);
    }
    if let Some(style) = style {
        mask |= BAR_STYLE_MASK_BORDER_COLOR
            | BAR_STYLE_MASK_BORDER_WIDTH
            | data_render::BAR_STYLE_MASK_MATERIAL
            | data_render::BAR_STYLE_MASK_PATTERN;
        [record.pattern, record.pattern_color] =
            data_render::fill_pattern_lanes(style.pattern.as_ref());
        record.border_color_premul = premul_rgba(style.outline_color);
        record.params[0] = if style.outline {
            style.outline_width.max(0.0) * scale
        } else {
            0.0
        };
        record.material = data_render::category_bar_material(style);
        record.finish = [
            style.corner_radius.max(0.0) * scale,
            style.emphasis_brightness,
            0.0,
            0.0,
        ];
    }
    record.params[3] = mask as f32;
    record
}

/// The part styles and per-box overrides of a box plot series as the bar
/// style map its draw, pick and highlight resolve (SHADER_COMMON.md §5.15):
/// one style slot per part (`BOX_PART_*`: the body's material, corner radius,
/// emphasis and notch; the median and whisker strokes; the mean and outlier
/// markers) from the series' style, and one override row per part of each
/// overridden box at `row * BOX_PLOT_PARTS + part`, its category id looked up
/// in `categories` (the axis' categories). An override's colour sets the
/// body's fill; its style replaces every part. An override whose category is
/// not on the axis is skipped (the gate rejects it). The rows are written
/// straight into the mapped override buffer, sized by the series'
/// overrides (at most `BOX_PLOT_PARTS` rows each), so any number of
/// categories carries overrides (#107) and nothing is staged on the CPU.
#[cfg(feature = "bar")]
pub(super) fn box_plot_style_map(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    categories: &[crate::config::Category],
    boxes: &crate::data_config::BoxSeries,
    scale: f32,
) -> Result<data_render::BarStyleMap> {
    use data_render::{BOX_PLOT_PARTS, BarStyleOverrideGpu, BarStyleSlotGpu};
    let slots = box_plot_part_slots(&boxes.style, scale);
    let overrides = boxes.overrides.as_deref().unwrap_or_default();
    let capacity = overrides.len().saturating_mul(BOX_PLOT_PARTS as usize);
    let write = |push: &mut dyn FnMut(&BarStyleOverrideGpu)| {
        for o in overrides {
            let Some(row) = box_override_row(o, categories) else {
                continue;
            };
            let parts = o
                .style
                .as_ref()
                .map(|style| box_plot_part_slots(style, scale));
            for part in 0..BOX_PLOT_PARTS {
                let mut slot: BarStyleSlotGpu = match &parts {
                    Some(parts) => parts[part as usize],
                    None => bytemuck::Zeroable::zeroed(),
                };
                if part == data_render::BOX_PART_BODY {
                    // The body takes the whole style's outline as well.
                    if let Some(style) = &o.style {
                        slot.border_color_premul = premul_rgba(style.outline_color);
                        slot.params[0] = if style.outline {
                            style.outline_width.max(0.0) * scale
                        } else {
                            0.0
                        };
                        slot.params[3] = (data_render::BAR_STYLE_MASK_BORDER_COLOR
                            | data_render::BAR_STYLE_MASK_BORDER_WIDTH
                            | data_render::BAR_STYLE_MASK_MATERIAL
                            | data_render::BAR_STYLE_MASK_PATTERN)
                            as f32;
                    }
                    if let Some(color) = o.color {
                        slot.fill_color_premul = premul_rgba(color);
                        slot.params[3] =
                            (slot.params[3] as u32 | data_render::BAR_STYLE_MASK_FILL) as f32;
                    }
                }
                if slot.params[3] == 0.0 {
                    continue;
                }
                push(&BarStyleOverrideGpu {
                    bin_index: row * BOX_PLOT_PARTS + part,
                    _pad: [0; 3],
                    fill_color_premul: slot.fill_color_premul,
                    border_color_premul: slot.border_color_premul,
                    params: slot.params,
                    material: slot.material,
                    finish: slot.finish,
                    pattern: slot.pattern,
                    pattern_color: slot.pattern_color,
                });
            }
        }
    };
    data_render::create_bar_style_map_writing(device, layout, &slots, capacity, write)
}

/// A tile matrix series' glyph table as the bar style map its draw, pick
/// and highlight read (#648, SHADER_COMMON.md §5.28): one slot per glyph
/// (its premultiplied fill and outline, the outline width in render pixels
/// at `scale`, its marker shape and kind, and its box fractions), then one
/// slot per control point of `stops`, the colour bar's ramp, when the
/// series is colour mapped. The slots are written straight into the mapped
/// slot buffer, sized by the table, so any number of glyphs stages nothing
/// on the CPU; there are no per-entry overrides.
#[cfg(feature = "tile_matrix")]
pub(super) fn tile_matrix_style_map(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    tiles: &crate::data_config::TileMatrixSeries,
    stops: &[Color],
    scale: f32,
) -> Result<data_render::BarStyleMap> {
    use crate::data_config::TileShape;
    use data_render::BarStyleSlotGpu;
    use data_render::tile_matrix::{TILE_KIND_MARKER, TILE_KIND_RECT};
    // A letter glyph's outline (#672) follows the lane table's header
    // (`series.rs::tile_matrix_data`), which the fragment stage reads:
    // `params.y` is its first word and `params.z` its segment count, four
    // words each.
    let slot_count = tiles.glyphs.len().saturating_add(stops.len());
    data_render::create_bar_style_map_written(
        device,
        layout,
        slot_count,
        |push| {
            #[cfg_attr(not(feature = "sequence"), allow(unused_mut, unused_variables))]
            let mut next_word = data_render::tile_matrix::TILE_HEADER;
            for glyph in tiles.glyphs.iter() {
                let (kind, shape, segments, aspect) = match &glyph.shape {
                    TileShape::Rect => (TILE_KIND_RECT, 0.0, 0.0, 0.0),
                    TileShape::Marker(shape) => (
                        TILE_KIND_MARKER,
                        data_render::shape_id(shape) as f32,
                        0.0,
                        0.0,
                    ),
                    #[cfg(feature = "sequence")]
                    TileShape::Letter(letter) => {
                        let (count, aspect) =
                            crate::text_render::letter_outline(*letter, &mut |_| {})
                                .unwrap_or((0, 0.0));
                        let first = next_word as f32;
                        next_word = next_word.saturating_add(count.saturating_mul(4));
                        (
                            data_render::tile_matrix::TILE_KIND_LETTER,
                            first,
                            count as f32,
                            aspect,
                        )
                    }
                    // #551: a shape this renderer does not know (or a
                    // letter without the `sequence` feature, which the model
                    // refuses) draws its box; covered by `TileShape::ALL`.
                    _ => (TILE_KIND_RECT, 0.0, 0.0, 0.0),
                };
                let (outline, width) = glyph.outline.as_ref().map_or(([0.0; 4], 0.0), |o| {
                    (premul_rgba(o.color), o.width.max(0.0) * scale)
                });
                push(&BarStyleSlotGpu {
                    fill_color_premul: premul_rgba(glyph.color),
                    border_color_premul: outline,
                    params: [width, shape, segments, kind],
                    material: glyph.bounds,
                    finish: [aspect, 0.0, 0.0, 0.0],
                    ..bytemuck::Zeroable::zeroed()
                });
            }
            for stop in stops {
                push(&BarStyleSlotGpu {
                    fill_color_premul: [stop.r, stop.g, stop.b, stop.a],
                    ..bytemuck::Zeroable::zeroed()
                });
            }
        },
        0,
        |_| {},
    )
}

/// The part colours of a range bar series as the bar style map its draw,
/// pick and highlight read (SHADER_COMMON.md §5.18): the whisker's colour
/// and width, the connector's colour and width, the up, down and total
/// fills of [`RangeColor::Direction`](crate::data_config::RangeColor), the
/// remaining opacity of the progress, then one fill per state of
/// [`RangeColor::State`](crate::data_config::RangeColor) or per row colour
/// of [`RangeColor::ByRow`](crate::data_config::RangeColor). A part the
/// series does not draw has a zero mask. The slots are written straight
/// into the mapped slot buffer, sized by the series' states or row colours,
/// so any number of them stages nothing on the CPU. The series' overrides
/// (#796) follow as override rows keyed by their bar's row.
#[cfg(feature = "bar")]
pub(super) fn range_bar_style_map(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    bars: &crate::data_config::RangeBarSeries,
    scale: f32,
) -> Result<data_render::BarStyleMap> {
    use crate::data_config::RangeColor;
    use data_render::{
        BAR_STYLE_MASK_FILL, BAR_STYLE_MASK_GAP, BAR_STYLE_MASK_WIDTH_RATIO, BarStyleSlotGpu,
        RANGE_SLOT_CONNECTOR, RANGE_SLOT_DOWN, RANGE_SLOT_PROGRESS, RANGE_SLOT_STATES,
        RANGE_SLOT_TOTAL, RANGE_SLOT_UP, RANGE_SLOT_WHISKER,
    };
    let fill = |color: Color| BarStyleSlotGpu {
        fill_color_premul: premul_rgba(color),
        params: [0.0, 0.0, 0.0, BAR_STYLE_MASK_FILL as f32],
        ..bytemuck::Zeroable::zeroed()
    };
    let stroke = |color: Color, width: f32| BarStyleSlotGpu {
        fill_color_premul: premul_rgba(color),
        params: [
            0.0,
            width.max(0.0) * scale,
            0.0,
            (BAR_STYLE_MASK_FILL | BAR_STYLE_MASK_GAP) as f32,
        ],
        ..bytemuck::Zeroable::zeroed()
    };
    let none: BarStyleSlotGpu = bytemuck::Zeroable::zeroed();
    let states: &[crate::data_config::RangeStateStyle] = match &bars.color_by {
        RangeColor::State { styles, .. } => styles,
        RangeColor::Single | RangeColor::Direction { .. } | RangeColor::ByRow { .. } => &[],
        // #551: a variant this renderer does not know; covered by
        // `RangeColor::ALL`. No state slots.
        _ => &[],
    };
    let rows: &[Color] = match &bars.color_by {
        RangeColor::ByRow { colors } => colors,
        RangeColor::Single | RangeColor::Direction { .. } | RangeColor::State { .. } => &[],
        // #551: a variant this renderer does not know; covered by
        // `RangeColor::ALL`. No row slots.
        _ => &[],
    };
    let slot_count = RANGE_SLOT_STATES as usize + states.len() + rows.len();
    let mut parts = [none; RANGE_SLOT_STATES as usize];
    // A whisker without a colour of its own sets only its width: the
    // shader draws it in its bar's fill (#688).
    parts[RANGE_SLOT_WHISKER as usize] = bars.whiskers.as_ref().map_or(none, |w| match w.color {
        Some(color) => stroke(color, w.width),
        None => BarStyleSlotGpu {
            params: [
                0.0,
                w.width.max(0.0) * scale,
                0.0,
                BAR_STYLE_MASK_GAP as f32,
            ],
            ..bytemuck::Zeroable::zeroed()
        },
    });
    parts[RANGE_SLOT_CONNECTOR as usize] = bars
        .connector
        .as_ref()
        .map_or(none, |c| stroke(c.color, c.width));
    if let RangeColor::Direction { up, down, total } = &bars.color_by {
        parts[RANGE_SLOT_UP as usize] = fill(*up);
        parts[RANGE_SLOT_DOWN as usize] = fill(*down);
        parts[RANGE_SLOT_TOTAL as usize] = total.as_ref().map_or(none, |t| fill(t.color));
    }
    parts[RANGE_SLOT_PROGRESS as usize] =
        bars.progress.as_ref().map_or(none, |p| BarStyleSlotGpu {
            params: [
                0.0,
                0.0,
                p.remaining_opacity.clamp(0.0, 1.0),
                BAR_STYLE_MASK_WIDTH_RATIO as f32,
            ],
            ..bytemuck::Zeroable::zeroed()
        });
    let write_slots = |push: &mut dyn FnMut(&BarStyleSlotGpu)| {
        for part in &parts {
            push(part);
        }
        for state in states {
            push(&fill(state.color));
        }
        for color in rows {
            push(&fill(*color));
        }
    };
    // One override row per range bar override (#796), keyed by its row,
    // written straight into the mapped table; a row past `u32` names no
    // bar the draw reaches.
    let overrides = bars.overrides.as_deref().unwrap_or_default();
    let write_overrides = |push: &mut dyn FnMut(&data_render::BarStyleOverrideGpu)| {
        for o in overrides {
            let Ok(row) = u32::try_from(o.row) else {
                continue;
            };
            push(&bar_override_record(row, o.color, o.style.as_ref(), scale));
        }
    };
    data_render::create_bar_style_map_written(
        device,
        layout,
        slot_count,
        write_slots,
        overrides.len(),
        write_overrides,
    )
}

/// The halves of a box plot's violin as the bar style map its draw, pick
/// and highlight read (SHADER_COMMON.md §5.19): one slot per half in
/// [`Violin::halves`](crate::data_config::Violin::halves) order with its
/// fill (the series colour without one), outline colour and width and fill
/// pattern (#901), and one override row per box override, keyed by its
/// category's row: the fill of its violin style, else its colour, and the
/// outline and pattern of its violin style (#796, #901), else the outline
/// of its box style (D7). The rows
/// are written straight into the mapped buffers, so nothing is staged on
/// the CPU.
#[cfg(feature = "bar")]
pub(super) fn violin_style_map(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    categories: &[crate::config::Category],
    boxes: &crate::data_config::BoxSeries,
    violin: &crate::data_config::Violin,
    scale: f32,
) -> Result<data_render::BarStyleMap> {
    use data_render::{
        BAR_STYLE_MASK_BORDER_COLOR, BAR_STYLE_MASK_BORDER_WIDTH, BAR_STYLE_MASK_FILL,
        BarStyleOverrideGpu, BarStyleSlotGpu,
    };
    let outline_width = |on: bool, width: f32| if on { width.max(0.0) * scale } else { 0.0 };
    let half_slot = |half: &crate::data_config::ViolinHalf| {
        let [pattern, pattern_color] = data_render::fill_pattern_lanes(half.style.pattern.as_ref());
        BarStyleSlotGpu {
            fill_color_premul: premul_rgba(half.style.fill.unwrap_or(boxes.color)),
            border_color_premul: premul_rgba(half.style.outline_color),
            params: [
                outline_width(half.style.outline, half.style.outline_width),
                0.0,
                0.0,
                (BAR_STYLE_MASK_FILL
                    | BAR_STYLE_MASK_BORDER_COLOR
                    | BAR_STYLE_MASK_BORDER_WIDTH
                    | data_render::BAR_STYLE_MASK_PATTERN) as f32,
            ],
            pattern,
            pattern_color,
            ..bytemuck::Zeroable::zeroed()
        }
    };
    let write_slots = |push: &mut dyn FnMut(&BarStyleSlotGpu)| {
        for (_, half) in violin.halves() {
            push(&half_slot(half));
        }
    };
    let overrides = boxes.overrides.as_deref().unwrap_or_default();
    let write = |push: &mut dyn FnMut(&BarStyleOverrideGpu)| {
        for o in overrides {
            let Some(row) = box_override_row(o, categories) else {
                continue;
            };
            let mut row_style: BarStyleOverrideGpu = bytemuck::Zeroable::zeroed();
            row_style.bin_index = row;
            let mut mask = 0;
            // The override's own violin style first (#796): its fill, then
            // the override's colour; its outline replaces the box style's.
            if let Some(color) = o.violin.as_ref().and_then(|v| v.fill).or(o.color) {
                row_style.fill_color_premul = premul_rgba(color);
                mask |= BAR_STYLE_MASK_FILL;
            }
            if let Some(violin) = &o.violin {
                row_style.border_color_premul = premul_rgba(violin.outline_color);
                row_style.params[0] = outline_width(violin.outline, violin.outline_width);
                // Its pattern too (#901), none included.
                [row_style.pattern, row_style.pattern_color] =
                    data_render::fill_pattern_lanes(violin.pattern.as_ref());
                mask |= BAR_STYLE_MASK_BORDER_COLOR
                    | BAR_STYLE_MASK_BORDER_WIDTH
                    | data_render::BAR_STYLE_MASK_PATTERN;
            } else if let Some(style) = &o.style {
                row_style.border_color_premul = premul_rgba(style.outline_color);
                row_style.params[0] = outline_width(style.outline, style.outline_width);
                mask |= BAR_STYLE_MASK_BORDER_COLOR | BAR_STYLE_MASK_BORDER_WIDTH;
            }
            if mask != 0 {
                row_style.params[3] = mask as f32;
                push(&row_style);
            }
        }
    };
    data_render::create_bar_style_map_written(
        device,
        layout,
        violin.halves().count(),
        write_slots,
        overrides.len(),
        write,
    )
}

/// A box plot's raw points as the bar style map their draw and highlight
/// read (SHADER_COMMON.md §5.19): one slot with the colour as its fill and
/// the radius in render pixels, the jitter and offset shares and the shape
/// code (`marker.wgsl` base shape id, plus `BOX_POINTS_FILLED` when filled)
/// in its finish.
#[cfg(feature = "bar")]
pub(super) fn box_points_style_map(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    points: &crate::data_config::BoxPoints,
    scale: f32,
) -> Result<data_render::BarStyleMap> {
    use crate::data_config::BoxOutlierShape;
    use data_render::{BAR_STYLE_MASK_FILL, BOX_POINTS_FILLED, BarStyleSlotGpu};
    let style = &points.style;
    let shape = match style.shape {
        BoxOutlierShape::Circle => 0,
        BoxOutlierShape::Square => 1,
        // #551: a variant this renderer does not know; covered by
        // `BoxOutlierShape::ALL`. Drawn as a circle.
        _ => 0,
    } + if style.filled { BOX_POINTS_FILLED } else { 0 };
    let slot = BarStyleSlotGpu {
        fill_color_premul: premul_rgba(style.color),
        // An open point's stroke half-width at `scale` (#822).
        params: [
            data_render::MARKER_STROKE_HALF_PX * scale,
            0.0,
            0.0,
            BAR_STYLE_MASK_FILL as f32,
        ],
        finish: [
            style.size.max(0.0) * 0.5 * scale,
            style.jitter,
            style.offset,
            shape as f32,
        ],
        ..bytemuck::Zeroable::zeroed()
    };
    data_render::create_bar_style_map_written(device, layout, 1, |push| push(&slot), 0, |_| {})
}

/// The three part slots of `style` (SHADER_COMMON.md §5.15): the body's
/// material and finish (corner radius px, emphasis, notch depth share), the
/// strokes (median colour and width, whisker colour and width, cap length
/// share) and the markers (mean colour, outlier colour; mean size px,
/// outlier size px, square, filled). A hidden part has zero sizes.
#[cfg(feature = "bar")]
pub(super) fn box_plot_part_slots(
    style: &crate::data_config::BoxPlotStyle,
    scale: f32,
) -> [data_render::BarStyleSlotGpu; data_render::BOX_PLOT_PARTS as usize] {
    use data_render::{
        BAR_STYLE_MASK_BORDER_COLOR, BAR_STYLE_MASK_BORDER_WIDTH, BAR_STYLE_MASK_FILL,
        BAR_STYLE_MASK_GAP, BAR_STYLE_MASK_MATERIAL, BAR_STYLE_MASK_WIDTH_RATIO, BarStyleSlotGpu,
    };
    let model::internal::fields::BoxPlotStyleFields {
        material,
        corner_radius,
        // The outline is the `Style` lanes' (and an override's body row).
        outline: _,
        outline_width: _,
        outline_color: _,
        median_width,
        median_color,
        median_line_style,
        whisker_width,
        whisker_color,
        caps,
        cap_ratio,
        notched,
        notch_depth,
        show_mean,
        mean_size,
        mean_color,
        show_outliers,
        outlier_size,
        outlier_color,
        outlier_shape,
        outlier_filled,
        texture_strength,
        texture_scale,
        gloss,
        emphasis_brightness,
        pattern,
    } = model::internal::fields::box_plot_style(style);
    let shown = |on: bool, size: f32| if on { size.max(0.0) * scale } else { 0.0 };
    let [pattern, pattern_color] = data_render::fill_pattern_lanes(pattern.as_ref());
    let body = BarStyleSlotGpu {
        fill_color_premul: [0.0; 4],
        border_color_premul: [0.0; 4],
        params: [
            0.0,
            0.0,
            0.0,
            (BAR_STYLE_MASK_MATERIAL | data_render::BAR_STYLE_MASK_PATTERN) as f32,
        ],
        pattern,
        pattern_color,
        material: data_render::flat_body_material(
            *material,
            *texture_strength,
            *texture_scale,
            *gloss,
        ),
        finish: [
            corner_radius.max(0.0) * scale,
            *emphasis_brightness,
            if *notched { notch_depth.max(0.0) } else { 0.0 },
            0.0,
        ],
    };
    // The median's dash spans at `scale` (#901) in the strokes slot's
    // pattern lanes, which no stroke reads as a fill pattern: eight lengths
    // as `Style.dash` holds them, zero past the preset's.
    let mut dash = [[0.0f32; 4]; 2];
    for (slot, length) in dash.iter_mut().flatten().zip(median_line_style.pattern()) {
        *slot = length * scale;
    }
    let strokes = BarStyleSlotGpu {
        fill_color_premul: premul_rgba(*median_color),
        border_color_premul: premul_rgba(*whisker_color),
        params: [
            median_width.max(0.0) * scale,
            whisker_width.max(0.0) * scale,
            if *caps {
                cap_ratio.clamp(0.0, 1.0)
            } else {
                0.0
            },
            (BAR_STYLE_MASK_FILL
                | BAR_STYLE_MASK_BORDER_COLOR
                | BAR_STYLE_MASK_BORDER_WIDTH
                | BAR_STYLE_MASK_GAP
                | BAR_STYLE_MASK_WIDTH_RATIO
                | data_render::BAR_STYLE_MASK_PATTERN) as f32,
        ],
        material: [0.0; 4],
        finish: [0.0; 4],
        pattern: dash[0],
        pattern_color: dash[1],
    };
    // The border width is an open outlier's stroke at `scale` (#822).
    let markers = BarStyleSlotGpu {
        fill_color_premul: premul_rgba(*mean_color),
        border_color_premul: premul_rgba(*outlier_color),
        params: [
            2.0 * data_render::MARKER_STROKE_HALF_PX * scale,
            0.0,
            0.0,
            (BAR_STYLE_MASK_FILL
                | BAR_STYLE_MASK_BORDER_COLOR
                | BAR_STYLE_MASK_BORDER_WIDTH
                | BAR_STYLE_MASK_MATERIAL) as f32,
        ],
        material: [
            shown(*show_mean, *mean_size),
            shown(*show_outliers, *outlier_size),
            match outlier_shape {
                crate::data_config::BoxOutlierShape::Circle => 0.0,
                crate::data_config::BoxOutlierShape::Square => 1.0,
                // #551: a variant this renderer does not know; covered by
                // `BoxOutlierShape::ALL`. Drawn as a circle.
                _ => 0.0,
            },
            if *outlier_filled { 1.0 } else { 0.0 },
        ],
        finish: [0.0; 4],
        pattern: [0.0; 4],
        pattern_color: [0.0; 4],
    };
    [body, strokes, markers]
}

/// Bundle of style bind groups for line, scatter, and errorbar primitives.
/// Built via `Renderer::create_style_for_series*`. Multiple series in one
/// chart can share a single `ChartStyle` (`Series.style: &ChartStyle`).
///
/// The style uniform buffers live inside the bind groups — wgpu keeps bound
/// resources alive, so no named buffer fields are needed.
pub struct ChartStyle {
    pub(super) _charge: crate::gpu_memory::SharedCharge,
    pub(super) line_bg: wgpu::BindGroup,
    /// The buffer `line_bg` binds: a handle, which the monotonic stroke
    /// (#999) binds again in its own group beside the envelope.
    pub(super) line_buf: wgpu::Buffer,
    /// The area fill's `Style` (fill colour, baseline, fill flags), only when
    /// the series' line declares a fill.
    pub(super) area_bg: Option<wgpu::BindGroup>,
    pub(super) scatter_bg: wgpu::BindGroup,
    /// The buffer `scatter_bg` binds: a handle, which the markers of a row
    /// set (#1040, a dimmed series' highlighted rows and a draw order) bind
    /// again in the highlight group beside the pool and the rows.
    pub(super) scatter_buf: wgpu::Buffer,
    pub(super) errorbar_bg: wgpu::BindGroup,
    /// A stem series' `Style` (stem colour, width, dash, direction and
    /// baseline, #206), only when the series declares stems.
    pub(super) stem_bg: Option<wgpu::BindGroup>,
    #[cfg_attr(not(feature = "bar"), allow(dead_code))]
    pub(super) bar_bg: wgpu::BindGroup,
    pub(super) scatter_map: Option<data_render::ScatterStyleMap>,
    pub(super) errorbar_map: Option<data_render::ErrorBarStyleMap>,
    pub(super) bar_map: Option<data_render::BarStyleMap>,
    pub(super) display_scale: f32,
    pub(super) scatter_radius_px: f32,
}

/// One drawable series — `data_config::SeriesConfig` (declarative) plus a
/// `ChartStyle` (GPU uniform buffers). The unit of input to `Renderer::paint`.
#[derive(Clone, Copy)]
pub struct Series<'a> {
    /// Column ids + render type + label. Pure declaration, no GPU state.
    pub config: &'a SeriesConfig,
    /// GPU style created by `Renderer::create_style_for_series`.
    pub style: &'a ChartStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EffectiveSeriesPrimitives {
    pub(super) field: bool,
    pub(super) contour: bool,
    pub(super) line: bool,
    pub(super) scatter: bool,
    pub(super) bar: bool,
    /// A category bar series' bars. Precise mode only, like histogram bars.
    pub(super) category_bars: bool,
    /// A box plot series' boxes. Precise mode only, like category bars.
    pub(super) box_plot: bool,
    /// A range bar series' bars. Precise mode only, like category bars.
    pub(super) range_bars: bool,
    /// A range link series' links (#357). Precise mode only, like the bars
    /// they join.
    pub(super) range_links: bool,
    /// A ribbon series' links (#649). Precise mode only, like the bars: a
    /// stylized mode has no ribbon entry.
    pub(super) ribbon: bool,
    /// A box plot series' violins, with its boxes.
    pub(super) violin: bool,
    /// A box plot series' raw points, with its boxes.
    pub(super) box_points: bool,
    /// A vector (quiver) series' arrows. Precise mode only, like fields.
    pub(super) vector: bool,
    /// A parallel coordinates series' rows (#141). Precise mode only, like
    /// fields: its stroke has no stylized entry.
    pub(super) parallel: bool,
    /// A tree series' edges, markers and wedges (#646). Precise mode only,
    /// like parallel rows.
    pub(super) tree: bool,
    /// A triangle mesh series' fill (#210). Precise mode only, like fields:
    /// a stylized mode has no mesh entry.
    pub(super) mesh: bool,
    /// A triangle mesh series' contour strokes, precise like the fill.
    pub(super) mesh_contour: bool,
    /// A polygon series' polygons (#650). Precise mode only, like fields:
    /// a stylized mode has no polygon entry.
    pub(super) polygon: bool,
    /// A tile matrix series' cells and glyphs (#648). Precise mode only,
    /// like category bars.
    pub(super) tile_matrix: bool,
}

pub(super) fn effective_series_primitives(
    draw_style: &DrawStyle,
    render_type: &DataRenderType,
) -> EffectiveSeriesPrimitives {
    if matches!(draw_style, DrawStyle::Constellation(_)) {
        return EffectiveSeriesPrimitives {
            field: false,
            contour: false,
            line: constellation_supports(render_type),
            scatter: constellation_supports(render_type),
            bar: false,
            category_bars: false,
            box_plot: false,
            range_bars: false,
            range_links: false,
            ribbon: false,
            violin: false,
            box_points: false,
            vector: false,
            parallel: false,
            tree: false,
            mesh: false,
            mesh_contour: false,
            polygon: false,
            tile_matrix: false,
        };
    }
    EffectiveSeriesPrimitives {
        // A field is a precise-mode primitive, for the same reason bars are: a
        // stylized mode has no field entry point, and a precise field inside a
        // sketch panel would mix two visual languages.
        field: matches!(draw_style, DrawStyle::Precise) && has_field(render_type),
        // Contours reuse the precise line pipeline, so like the field they are a
        // precise-mode primitive: a stylized panel has no entry point that would
        // draw them in its own visual language.
        contour: matches!(draw_style, DrawStyle::Precise) && has_contour(render_type),
        // A radar polygon is a precise-mode primitive like the bars: its
        // closing segment has no styled entry, so a stylized chart draws no
        // radar series at all. Streamlines are precise like vectors: their
        // arrowheads have no stylized entry, and a stylized line under
        // precise heads would mix two visual languages.
        line: has_line(render_type)
            && (matches!(draw_style, DrawStyle::Precise)
                || (render_type.radar().is_none() && render_type.streamlines().is_none())),
        scatter: has_scatter(render_type)
            && (matches!(draw_style, DrawStyle::Precise) || render_type.radar().is_none()),
        // Bars are a precise-mode primitive. A stylized mode has no bar entry
        // point, and drawing the precise one inside a sketch/milkyway chart
        // would mix two visual languages in one panel — so a stylized chart
        // draws no bars at all, the same answer `constellation_supports` gives.
        bar: matches!(draw_style, DrawStyle::Precise) && has_bar(render_type),
        // Category bars are precise like histogram bars, for the same reason.
        category_bars: matches!(draw_style, DrawStyle::Precise)
            && render_type.category_bars().is_some(),
        // Boxes are precise like category bars, for the same reason.
        box_plot: matches!(draw_style, DrawStyle::Precise) && render_type.box_plot().is_some(),
        // Range bars are precise like category bars, for the same reason.
        range_bars: matches!(draw_style, DrawStyle::Precise) && render_type.range_bars().is_some(),
        // Links are precise like the bars they join.
        range_links: matches!(draw_style, DrawStyle::Precise)
            && render_type.range_links().is_some(),
        // Ribbons are precise like bars (#649).
        ribbon: cfg!(feature = "ribbon")
            && matches!(draw_style, DrawStyle::Precise)
            && render_type.ribbon().is_some(),
        // A box plot's violins and raw points are drawn with its boxes.
        violin: matches!(draw_style, DrawStyle::Precise)
            && render_type.box_plot().is_some_and(|b| b.violin.is_some()),
        box_points: matches!(draw_style, DrawStyle::Precise)
            && render_type.box_plot().is_some_and(|b| b.points.is_some()),
        // Arrows are a precise-mode primitive for the same reason: no stylized
        // entry draws them, and a precise arrow in a sketch panel would mix
        // two visual languages. A stylized chart draws no arrows.
        vector: matches!(draw_style, DrawStyle::Precise) && has_vector(render_type),
        // A parallel series' rows are precise for the same reason.
        parallel: matches!(draw_style, DrawStyle::Precise) && render_type.parallel().is_some(),
        // A tree's edges are precise for the same reason.
        tree: matches!(draw_style, DrawStyle::Precise) && tree_series(render_type).is_some(),
        // A triangle mesh is a field over triangles: precise for the
        // field's reason (#210).
        mesh: matches!(draw_style, DrawStyle::Precise)
            && matches!(render_type, DataRenderType::TriMesh(mesh) if mesh.fill.is_some()),
        mesh_contour: matches!(draw_style, DrawStyle::Precise)
            && matches!(render_type, DataRenderType::TriMesh(mesh) if mesh.contour.is_some()),
        // Polygons are filled areas: precise for the field's reason (#650).
        // A fish series draws its bands through the polygon entries (#674).
        polygon: matches!(draw_style, DrawStyle::Precise)
            && (render_type.polygons().is_some() || render_type.fish().is_some()),
        // Tile matrices are precise like category bars, for the same reason.
        tile_matrix: cfg!(feature = "tile_matrix")
            && matches!(draw_style, DrawStyle::Precise)
            && render_type.tile_matrix().is_some(),
    }
}

/// Whether a line series with a fill draws it under `draw_style`: the fill
/// follows the line, so it is drawn exactly when the style draws the line.
/// Not part of [`EffectiveSeriesPrimitives`] because the fill is a property of
/// the line (it picks as part of the line, with no pick registry entry of its
/// own).
pub(super) fn series_has_line_fill(draw_style: &DrawStyle, render_type: &DataRenderType) -> bool {
    effective_series_primitives(draw_style, render_type).line
        && extract_line(render_type).is_some_and(|line| line.fill.is_some())
}

/// Whether `style` draws every primitive `render_type` draws in the precise
/// style.
///
/// `false` exactly when the style has no entry point for one of those
/// primitives: Sketch and Milkyway draw line, scatter and errorbar series but
/// not bars, fields, contours or vectors; Constellation draws marker lines
/// (`ScatterLine`) only. Prepare then skips that series without an error, so a
/// host that validates with this predicate can reject the combination
/// instead of drawing an empty plot. It compares the per-style primitive
/// selection prepare itself uses against the precise one, so the two cannot
/// drift apart. Errorbars have no primitive of their own here: they follow the
/// series' scatter, and Constellation drops errorbar series entirely.
///
/// `true` answers for resident drawing. Streaming has its own limits and can
/// still reject a supported combination with an error; see
/// `inspect_streaming_capability`.
pub fn draw_style_supports(style: &DrawStyle, render_type: &DataRenderType) -> bool {
    effective_series_primitives(style, render_type)
        == effective_series_primitives(&DrawStyle::Precise, render_type)
}

/// Whether the constellation style has a rendering for this render type.
///
/// Exhaustive rather than `matches!(rt, ScatterLine { .. })` for the same reason
/// as the predicates below: a new variant defaulting to `false` here would be
/// *correct* — a stylized mode that cannot draw bars should draw nothing rather
/// than something wrong — but it would be correct by accident. The compiler
/// stopping here makes it a decision.
pub(super) fn constellation_supports(rt: &DataRenderType) -> bool {
    use model::internal::fields::XySeriesFields;
    match rt {
        DataRenderType::Xy(xy) => match model::internal::fields::xy_series(xy) {
            XySeriesFields {
                scatter: Some(_),
                line: Some(_),
                errors: None,
                stem: None,
            } => true,
            // Stems are dropped with the series, as error bars are (#206).
            XySeriesFields { stem: Some(_), .. }
            | XySeriesFields { scatter: None, .. }
            | XySeriesFields {
                scatter: Some(_),
                line: None,
                errors: None,
                ..
            }
            | XySeriesFields {
                scatter: Some(_),
                errors: Some(_),
                ..
            } => false,
        },
        DataRenderType::Histogram(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Vector(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        | DataRenderType::Radar(_)
        | DataRenderType::Streamlines(_)
        | DataRenderType::Ternary(_)
        | DataRenderType::Parallel(_)
        | DataRenderType::EnergyLevels(_)
        | DataRenderType::TriMesh(_)
        | DataRenderType::Polygons(_)
        | DataRenderType::Fish(_)
        | DataRenderType::Edges(_)
        | DataRenderType::Feynman(_)
        // Stylized modes need every sample of a line (#271).
        | DataRenderType::MonotonicLine(_) => false,
        _ => false,
    }
}

/// The tree series of `rt` (#646): `None` for every other kind, and for
/// every series without the `hierarchy` feature, whose validation refuses a
/// tree.
pub(super) fn tree_series(rt: &DataRenderType) -> Option<&model::hierarchy::TreeSeries> {
    rt.tree()
}

/// How [`Renderer::create_style_for_series`] sizes a style (#498).
/// [`Self::default`] is scale 1.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StyleOptions {
    /// The display or export scale every pixel size is multiplied by.
    pub display_scale: f32,
}

impl Default for StyleOptions {
    fn default() -> Self {
        Self { display_scale: 1.0 }
    }
}

impl StyleOptions {
    /// The default options: scale 1.
    pub fn new() -> Self {
        Self::default()
    }

    /// These options at `display_scale`.
    pub fn with_display_scale(self, display_scale: f32) -> Self {
        Self { display_scale }
    }
}

impl Renderer {
    /// Build a budget-checked `ChartStyle` from `cfg.render_type`'s
    /// line/scatter/errorbar styles. Missing components default to BLACK / 1 px.
    /// The four uniforms and any mapped-style rows are admitted and charged
    /// together before their GPU buffers are created.
    /// This is a derived snapshot: after editing the series' appearance, mappings
    /// or identity, recreate it before [`Self::prepare`]. That method does not
    /// update caller-owned styles. The registered-chart path manages its own cache.
    ///
    /// [`StyleOptions::with_display_scale`] multiplies every pixel size
    /// (line width, dash lengths, point radius, errorbar widths and cap) by
    /// the scale, for a chart drawn or exported at that scale.
    pub fn create_style_for_series(
        &mut self,
        cfg: &SeriesConfig,
        options: StyleOptions,
    ) -> Result<ChartStyle> {
        let result = self.create_style_for_series_scaled_unreported(cfg, options.display_scale);
        self.reported(result)
    }

    fn create_style_for_series_scaled_unreported(
        &mut self,
        cfg: &SeriesConfig,
        scale: f32,
    ) -> Result<ChartStyle> {
        self.check_device_and_pool()?;
        self.create_style_for_series_scaled_inner(cfg, scale)
    }

    pub(super) fn create_style_for_series_scaled_inner(
        &self,
        cfg: &SeriesConfig,
        scale: f32,
    ) -> Result<ChartStyle> {
        let style_bytes = self.style_allocation_bytes(cfg)?;
        let requested = self
            .gpu_memory_usage()
            .checked_total_bytes()
            .and_then(|bytes| bytes.checked_add(style_bytes))
            .ok_or(FiggyError::GpuResourceLimit {
                resource: "chart style budget",
                requested: u64::MAX,
                limit: self.gpu_ledger.budget_limit(),
            })?;
        if requested > self.gpu_ledger.budget_limit() {
            return Err(FiggyError::GpuResourceLimit {
                resource: "chart style budget",
                requested,
                limit: self.gpu_ledger.budget_limit(),
            });
        }
        // Decorrelates per-series hash patterns in the styled shader entries
        // (star placement, sketch wobble). Derived from the series id, so the
        // result stays deterministic for a given config; renaming a series
        // re-rolls its pattern.
        let model::internal::fields::SeriesConfigFields {
            series_id,
            // Identity and column bindings: not part of the GPU style.
            source_id: _,
            label: _,
            x_column: _,
            y_column: _,
            z_column: _,
            x_segment_column: _,
            y_segment_column: _,
            // The highlight draws with the chart's selection look (#651).
            highlight_rows: _,
            draw_order: _,
            // Where the series is drawn, not how (#903): its own transform
            // (`PrepareContext::series_transforms`).
            pixel_offset: _,
            render_type,
        } = model::internal::fields::series_config(cfg);
        let series_salt = crate::sketch::fnv1a(series_id);
        // A parallel series' rows take its line's colour and width (#141);
        // `extract_line` answers none for it, since its rows are not the
        // polyline through `(x_column, y_column)`.
        let line_style = extract_line(render_type)
            .or_else(|| render_type.parallel().map(|p| Cow::Borrowed(&p.line)))
            .or_else(|| tree_series(render_type).map(|t| Cow::Borrowed(&t.line)));
        let line = match line_style
            .as_deref()
            .map(model::internal::fields::data_line_style_config)
        {
            Some(model::internal::fields::DataLineStyleConfigFields {
                line_style,
                line_color,
                line_width,
                // The fill has its own `Style` (`area` below).
                fill: _,
                fill_color: _,
                fill_pattern: _,
                interpolation,
            }) => {
                let mut s = PrimitiveStyle::from_color_with_width(*line_color, line_width * scale);
                s.pack_dash_pattern(line_style.pattern(), scale);
                // Bits 2-3: the step interpolation mode the line entries read.
                s.primitive_flags = crate::line_step::step_flag_bits(*interpolation);
                s
            }
            None => PrimitiveStyle::from_color_with_width(Color::BLACK, 1.0),
        };
        // The fill's `Style` reinterpretation (SHADER_COMMON.md §2.2): fill
        // colour, the step mode, the fill-to-series bit and the baseline as
        // the pool's `(hi, lo)` pair in `dash[1].xy`.
        let line_config = extract_line(render_type);
        let area = line_config
            .as_deref()
            .and_then(|l| l.fill.as_ref().map(|fill| (l, fill)))
            .map(|(l, fill)| {
                let model::internal::fields::DataLineStyleConfigFields {
                    // Dashes and width belong to the stroke, not the fill.
                    line_style: _,
                    line_width: _,
                    // Read through `effective_fill_color`.
                    line_color: _,
                    fill_color: _,
                    // Matched above.
                    fill: _,
                    fill_pattern,
                    interpolation,
                } = model::internal::fields::data_line_style_config(l);
                let mut s = PrimitiveStyle::from_color(l.effective_fill_color());
                s.primitive_flags = crate::line_step::step_flag_bits(*interpolation);
                // The fill pattern (#901): `dash[0]` at the render scale and
                // its straight colour packed in `shape_id`.
                (s.dash[0], s.shape_id) =
                    data_render::area_fill_pattern_lanes(fill_pattern.as_ref(), scale);
                match fill {
                    LineFill::ToBaseline(baseline) => {
                        let (hi, lo) = crate::data::split_f64_to_f32_pair(*baseline);
                        s.dash[1][0] = hi;
                        s.dash[1][1] = lo;
                    }
                    LineFill::ToSeries(_) => {
                        s.primitive_flags |= crate::line_step::AREA_FILL_TO_SERIES;
                    }
                    // #551: a variant this renderer does not know; covered by
                    // `LineFill::ALL`. The area layer refuses
                    // it, so this style is never drawn.
                    _ => {}
                }
                s.series_salt = series_salt;
                s
            });
        let scatter = match extract_scatter(render_type)
            .as_deref()
            .map(model::internal::fields::data_scatter_style_config)
        {
            Some(model::internal::fields::DataScatterStyleConfigFields {
                point_color,
                point_shape,
                point_size,
                // Per-point styles: the scatter style map below.
                point_style_table: _,
                point_style_index_column: _,
                point_style_overrides: _,
                point_color_map: _,
                point_size_map: _,
                outline_color,
                outline_width,
                ground,
            }) => {
                let mut s = PrimitiveStyle::from_color(*point_color);
                s.point_radius_px = point_size * scale;
                s.shape_id = data_render::shape_id(point_shape);
                apply_marker_paint(&mut s, *outline_color, *outline_width, *ground, scale);
                s
            }
            None => PrimitiveStyle::from_color(Color::BLACK),
        };
        let mut errorbar = match extract_errorbar_style(render_type)
            .map(model::internal::fields::data_error_bar_style_config)
        {
            Some(model::internal::fields::DataErrorBarStyleConfigFields {
                error_bar_color,
                error_bar_width,
                error_bar_cap_size,
                cap_width,
                // Per-point styles: the error-bar style map below.
                error_bar_style_table: _,
                error_bar_style_index_column: _,
                error_bar_style_overrides: _,
            }) => {
                let mut s = PrimitiveStyle::from_color_with_width(
                    *error_bar_color,
                    error_bar_width * scale,
                );
                s.cap_half_px = error_bar_cap_size * scale;
                s.cap_width_px = cap_width * scale;
                s
            }
            None => PrimitiveStyle::from_color(Color::BLACK),
        };
        errorbar.primitive_flags = errorbar_direction_flags(render_type);
        // A stem's `Style` (#206, SHADER_COMMON.md §5.11): its colour, width
        // and dash, `ERRORBAR_STEM` with the direction bit, and the baseline
        // as the pool's `(hi, lo)` pair in `cap_half_px` / `cap_width_px`.
        let stem = match render_type {
            DataRenderType::Xy(xy) => xy.stem.as_ref(),
            _ => None,
        }
        .map(|stem| {
            let model::internal::fields::StemFields {
                baseline,
                direction,
                color,
                width,
                line_style,
            } = model::internal::fields::stem(stem);
            let mut s = PrimitiveStyle::from_color_with_width(*color, width * scale);
            s.pack_dash_pattern(line_style.pattern(), scale);
            let (hi, lo) = crate::data::split_f64_to_f32_pair(*baseline);
            s.cap_half_px = hi;
            s.cap_width_px = lo;
            s.primitive_flags = data_render::ERRORBAR_STEM
                | match direction {
                    crate::data_config::CategoryBarDirection::Vertical => ERRORBAR_HAS_Y,
                    crate::data_config::CategoryBarDirection::Horizontal => ERRORBAR_HAS_X,
                };
            s.series_salt = series_salt;
            s
        });
        // Bars reinterpret the same `Style` bytes — fill, border, gap, baseline,
        // orientation. SHADER_COMMON.md's bar reinterpretation table is the SSoT.
        // A category bar series' lanes are its fill, outline and material
        // (SHADER_COMMON.md §5.13); its layout is prepared with its group.
        // A box plot series' lanes are its body's fill, outline and material
        // (§5.15); its part styles are its bar style map's slots.
        // A range bar series' lanes are a category bar's: its look is a
        // `CategoryBarStyle` (§5.18); its part colours are its bar style
        // map's slots.
        let bar = series_bar_style(render_type, scale);
        let (mut line, mut scatter, mut bar) = (line, scatter, bar);
        line.series_salt = series_salt;
        scatter.series_salt = series_salt;
        errorbar.series_salt = series_salt;
        bar.series_salt = series_salt;
        let scatter_map = match extract_scatter(render_type) {
            Some(sc) => self.create_scatter_style_map_for(&sc, scale)?,
            None => None,
        };
        let errorbar_map = match extract_errorbar_style(render_type) {
            Some(eb) => self.create_errorbar_style_map_for(eb, scale)?,
            None => None,
        };
        let bar_map = match extract_bar(render_type) {
            Some(bar) => self.create_bar_style_map_for(bar, scale)?,
            None => None,
        };
        Ok(self.create_style_from_primitives(
            line,
            area,
            scatter,
            errorbar,
            stem,
            bar,
            scatter_map,
            errorbar_map,
            bar_map,
            scale,
            style_bytes,
        ))
    }

    pub(super) fn style_allocation_bytes(&self, cfg: &SeriesConfig) -> Result<u64> {
        let caps = self.device.limits();
        let max_storage = caps
            .max_buffer_size
            .min(u64::from(caps.max_storage_buffer_binding_size));
        let primitive_uniforms = 4
            + u64::from(extract_line(&cfg.render_type).is_some_and(|line| line.fill.is_some()))
            + u64::from(matches!(
                &cfg.render_type,
                DataRenderType::Xy(crate::data_config::XySeries { stem: Some(_), .. })
            ));
        let mut total = primitive_uniforms * std::mem::size_of::<PrimitiveStyle>() as u64;
        let overflow = || FiggyError::GpuResourceLimit {
            resource: "chart style bytes",
            requested: u64::MAX,
            limit: self.gpu_ledger.budget_limit(),
        };
        let mut add_map = |slots: usize,
                           slot_bytes: u64,
                           overrides: usize,
                           override_row_bytes: u64|
         -> Result<()> {
            let slots = u64::try_from(slots).map_err(|_| overflow())?;
            let overrides = u64::try_from(overrides).map_err(|_| overflow())?;
            let style_bytes = slots.max(1).checked_mul(slot_bytes).ok_or_else(overflow)?;
            let override_bytes = overrides
                .max(1)
                .checked_mul(override_row_bytes)
                .ok_or_else(overflow)?;
            if style_bytes > max_storage || override_bytes > max_storage {
                return Err(FiggyError::GpuResourceLimit {
                    resource: "chart style map buffer",
                    requested: style_bytes.max(override_bytes),
                    limit: max_storage,
                });
            }
            total = total
                .checked_add(style_bytes)
                .and_then(|bytes| bytes.checked_add(override_bytes))
                .and_then(|bytes| bytes.checked_add(16))
                .ok_or_else(overflow)?;
            Ok(())
        };
        if let Some(sc) = extract_scatter(&cfg.render_type) {
            let slots = sc.point_style_table.as_ref().map_or(0, Vec::len);
            let overrides = sc.point_style_overrides.as_ref().map_or(0, |rows| {
                rows.iter()
                    .filter(|row| u32::try_from(row.index).is_ok())
                    .count()
            });
            if sc.point_style_index_column.is_some()
                || slots != 0
                || overrides != 0
                || sc.point_color_map.is_some()
                || sc.point_size_map.is_some()
            {
                add_map(
                    slots,
                    std::mem::size_of::<data_render::ScatterStyleSlotGpu>() as u64,
                    overrides,
                    std::mem::size_of::<data_render::ScatterStyleOverrideGpu>() as u64,
                )?;
            }
        }
        if let Some(eb) = extract_errorbar_style(&cfg.render_type) {
            let slots = eb.error_bar_style_table.as_ref().map_or(0, Vec::len);
            let overrides = eb.error_bar_style_overrides.as_ref().map_or(0, |rows| {
                rows.iter()
                    .filter(|row| u32::try_from(row.index).is_ok())
                    .count()
            });
            if eb.error_bar_style_index_column.is_some() || slots != 0 || overrides != 0 {
                add_map(
                    slots,
                    std::mem::size_of::<data_render::ErrorBarStyleSlotGpu>() as u64,
                    overrides,
                    std::mem::size_of::<data_render::ErrorBarStyleOverrideGpu>() as u64,
                )?;
            }
        }
        if let Some(bar) = extract_bar(&cfg.render_type) {
            let overrides = bar.bar_style_overrides.as_ref().map_or(0, |rows| {
                rows.iter()
                    .filter(|row| u32::try_from(row.index).is_ok())
                    .count()
            });
            if overrides != 0 {
                add_map(
                    1,
                    std::mem::size_of::<data_render::BarStyleSlotGpu>() as u64,
                    overrides,
                    std::mem::size_of::<data_render::BarStyleOverrideGpu>() as u64,
                )?;
            }
        }
        Ok(total)
    }

    /// Shared tail of `create_style_for_series*`: allocate the four style
    /// uniform buffers and bind groups from fully-built values.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn create_style_from_primitives(
        &self,
        line: PrimitiveStyle,
        area: Option<PrimitiveStyle>,
        scatter: PrimitiveStyle,
        errorbar: PrimitiveStyle,
        stem: Option<PrimitiveStyle>,
        bar: PrimitiveStyle,
        scatter_map: Option<data_render::ScatterStyleMap>,
        errorbar_map: Option<data_render::ErrorBarStyleMap>,
        bar_map: Option<data_render::BarStyleMap>,
        display_scale: f32,
        style_bytes: u64,
    ) -> ChartStyle {
        let dev = &self.device;
        let scatter_radius_px = scatter.point_radius_px;
        let line_buf = data_render::create_style_uniform_buffer(dev, &line);
        let area_buf = area.map(|area| data_render::create_style_uniform_buffer(dev, &area));
        let sc_buf = data_render::create_style_uniform_buffer(dev, &scatter);
        let eb_buf = data_render::create_style_uniform_buffer(dev, &errorbar);
        let stem_buf = stem.map(|stem| data_render::create_style_uniform_buffer(dev, &stem));
        let bar_buf = data_render::create_style_uniform_buffer(dev, &bar);
        let tally = crate::gpu_memory::ChargeTally::new();
        tally.add(style_bytes);
        ChartStyle {
            _charge: crate::gpu_memory::shared_charge(
                tally,
                &self.gpu_ledger,
                GpuResourceKind::Uniform,
            ),
            line_bg: data_render::create_style_bind_group(dev, &self.style_bgl, &line_buf),
            line_buf,
            area_bg: area_buf
                .as_ref()
                .map(|buf| data_render::create_style_bind_group(dev, &self.style_bgl, buf)),
            scatter_bg: data_render::create_style_bind_group(dev, &self.style_bgl, &sc_buf),
            scatter_buf: sc_buf,
            errorbar_bg: data_render::create_style_bind_group(dev, &self.style_bgl, &eb_buf),
            stem_bg: stem_buf
                .as_ref()
                .map(|buf| data_render::create_style_bind_group(dev, &self.style_bgl, buf)),
            bar_bg: data_render::create_style_bind_group(dev, &self.style_bgl, &bar_buf),
            scatter_map,
            errorbar_map,
            bar_map,
            display_scale,
            scatter_radius_px,
        }
    }

    pub(super) fn create_scatter_style_map_for(
        &self,
        scatter: &DataScatterStyleConfig,
        scale: f32,
    ) -> Result<Option<data_render::ScatterStyleMap>> {
        use data_render::{STYLE_MASK_COLOR, STYLE_MASK_RADIUS, STYLE_MASK_SHAPE};

        let has_index = scatter.point_style_index_column.is_some();
        let style_slots: Vec<data_render::ScatterStyleSlotGpu> = scatter
            .point_style_table
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|slot| {
                scatter_style_slot_gpu(
                    slot,
                    scale,
                    STYLE_MASK_COLOR,
                    STYLE_MASK_RADIUS,
                    STYLE_MASK_SHAPE,
                )
            })
            .collect();
        let overrides: Vec<data_render::ScatterStyleOverrideGpu> = scatter
            .point_style_overrides
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter_map(|ov| {
                let point_index = u32::try_from(ov.index).ok()?;
                let slot = scatter_style_slot_gpu(
                    &ov.style,
                    scale,
                    STYLE_MASK_COLOR,
                    STYLE_MASK_RADIUS,
                    STYLE_MASK_SHAPE,
                );
                Some(data_render::ScatterStyleOverrideGpu {
                    point_index,
                    _pad: [0; 3],
                    color_premul: slot.color_premul,
                    meta: slot.meta,
                    outline_premul: slot.outline_premul,
                    ground_premul: slot.ground_premul,
                })
            })
            .collect();

        // A continuous value map resolves in the mapped entries too: it needs
        // the per-point path even when no table or override exists.
        let has_value_map = scatter.point_color_map.is_some() || scatter.point_size_map.is_some();
        if !has_index && style_slots.is_empty() && overrides.is_empty() && !has_value_map {
            return Ok(None);
        }
        data_render::create_scatter_style_map(
            &self.device,
            &self.per_point_style_map_bgl,
            &style_slots,
            &overrides,
            data_render::ScatterStyleMapMeta {
                style_count: style_slots.len().min(u32::MAX as usize) as u32,
                override_count: overrides.len().min(u32::MAX as usize) as u32,
                has_index: u32::from(has_index),
                _pad: 0,
            },
        )
        .map(Some)
    }

    pub(super) fn create_errorbar_style_map_for(
        &self,
        errorbar: &DataErrorBarStyleConfig,
        scale: f32,
    ) -> Result<Option<data_render::ErrorBarStyleMap>> {
        const MASK_COLOR: u32 = 1;
        const MASK_STEM_WIDTH: u32 = 2;
        const MASK_CAP_HALF: u32 = 4;
        const MASK_CAP_WIDTH: u32 = 8;

        let has_index = errorbar.error_bar_style_index_column.is_some();
        let style_slots: Vec<data_render::ErrorBarStyleSlotGpu> = errorbar
            .error_bar_style_table
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|slot| {
                errorbar_style_slot_gpu(
                    slot,
                    scale,
                    MASK_COLOR,
                    MASK_STEM_WIDTH,
                    MASK_CAP_HALF,
                    MASK_CAP_WIDTH,
                )
            })
            .collect();
        let overrides: Vec<data_render::ErrorBarStyleOverrideGpu> = errorbar
            .error_bar_style_overrides
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter_map(|ov| {
                let point_index = u32::try_from(ov.index).ok()?;
                let slot = errorbar_style_slot_gpu(
                    &ov.style,
                    scale,
                    MASK_COLOR,
                    MASK_STEM_WIDTH,
                    MASK_CAP_HALF,
                    MASK_CAP_WIDTH,
                );
                Some(data_render::ErrorBarStyleOverrideGpu {
                    point_index,
                    _pad: [0; 3],
                    color_premul: slot.color_premul,
                    meta: slot.meta,
                })
            })
            .collect();

        if !has_index && style_slots.is_empty() && overrides.is_empty() {
            return Ok(None);
        }
        data_render::create_scatter_style_map(
            &self.device,
            &self.per_point_style_map_bgl,
            &style_slots,
            &overrides,
            data_render::ErrorBarStyleMapMeta {
                style_count: style_slots.len().min(u32::MAX as usize) as u32,
                override_count: overrides.len().min(u32::MAX as usize) as u32,
                has_index: u32::from(has_index),
                _pad: 0,
            },
        )
        .map(Some)
    }

    pub(super) fn create_bar_style_map_for(
        &self,
        bar: &DataBarStyleConfig,
        scale: f32,
    ) -> Result<Option<data_render::BarStyleMap>> {
        let overrides: Vec<data_render::BarStyleOverrideGpu> = bar
            .bar_style_overrides
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter_map(|style_override| {
                let bin_index = u32::try_from(style_override.index).ok()?;
                let slot = bar_style_slot_gpu(&style_override.style, scale);
                Some(data_render::BarStyleOverrideGpu {
                    bin_index,
                    _pad: [0; 3],
                    fill_color_premul: slot.fill_color_premul,
                    border_color_premul: slot.border_color_premul,
                    params: slot.params,
                    material: slot.material,
                    finish: slot.finish,
                    pattern: slot.pattern,
                    pattern_color: slot.pattern_color,
                })
            })
            .collect();
        if overrides.is_empty() {
            return Ok(None);
        }
        data_render::create_bar_style_map_with_slots(
            &self.device,
            &self.per_point_style_map_bgl,
            &[],
            &overrides,
        )
        .map(Some)
    }
}

/// The row a box plot override restyles: its `row` on a numeric position
/// axis (#900), else its category's place among `categories` (the axis'
/// categories). `None` for a category not on the axis (the gate rejects
/// it).
#[cfg(feature = "bar")]
fn box_override_row(
    o: &crate::data_config::BoxPlotOverride,
    categories: &[crate::config::Category],
) -> Option<u32> {
    match o.row {
        Some(row) => u32::try_from(row).ok(),
        None => categories
            .iter()
            .position(|c| c.id == o.target.category_id)
            .and_then(|row| u32::try_from(row).ok()),
    }
}

/// The style a series' bar-like body draws with (`ChartStyle::bar_bg`),
/// without its series salt: a histogram's bar, a category bar, box plot or
/// range bar series' look, a range link's colour or a ribbon's colour and
/// dash. A dimmed series' highlighted rows (#1040) draw again with it,
/// marked with their row set (`selection_rows.wgsl`), so the style is built
/// from the configuration each time and never stored.
pub(in crate::renderer) fn series_bar_style(
    render_type: &DataRenderType,
    scale: f32,
) -> PrimitiveStyle {
    match (
        extract_bar(render_type),
        render_type.category_bars(),
        render_type.box_plot(),
        render_type.range_bars(),
    ) {
        (Some(b), _, _, _) => PrimitiveStyle::from_bar(b, scale),
        (None, Some(bars), _, _) => {
            PrimitiveStyle::from_category_bars(bars.color, &bars.style, scale)
        }
        (None, None, Some(boxes), _) => {
            PrimitiveStyle::from_box_plot(boxes.color, &boxes.style, scale)
        }
        (None, None, None, Some(ranges)) => {
            PrimitiveStyle::from_category_bars(ranges.color, &ranges.style, scale)
        }
        (None, None, None, None) => match (render_type.range_links(), render_type.ribbon()) {
            // A range link series' colour (#357, SHADER_COMMON.md §5.18);
            // its width, head and inset are lanes of its group 3.
            (Some(links), _) => PrimitiveStyle::from_color(links.color),
            // A ribbon's colour and its stroke's dash pattern in render
            // pixels (#649, §5.36); its widths are lanes of its group 3,
            // which the pick reads too.
            (None, Some(ribbon)) => {
                let mut s =
                    PrimitiveStyle::from_color_with_width(ribbon.color, ribbon.width * scale);
                s.pack_dash_pattern(ribbon.line_style.pattern(), scale);
                s
            }
            (None, None) => PrimitiveStyle::from_color(Color::BLACK),
        },
    }
}
