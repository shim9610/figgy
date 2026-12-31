//! Primitive styles on the GPU: PrimitiveStyle and its uniform, the shape
//! ids, and the per-point style maps of scatter, error-bar and bar series.

use super::*;

/// The style `shape_id` that marks a selection entry's style as a
/// highlight's (#651, `common/style.wgsl`): its instances are the rows of a
/// row set, `cap_half_px` (as bits) the set's lane base. No marker shape
/// takes it.
pub(crate) const SELECTION_ROWS_SHAPE: u32 = 0xffff_fffe;

/// The `primitive_flags` bit of a lit highlight's style (#1040,
/// `common/style.wgsl`): a histogram's highlight entry draws its bins as
/// the body draws them.
#[cfg(feature = "bar")]
pub(crate) const SELECTION_LIT: u32 = 0x8000_0000;

/// Per-primitive style uniform. 80 bytes, 16-byte aligned.
///
/// One struct serves all three primitive shaders; each reads its own fields
/// and ignores the rest. Field order mirrors WGSL `Style` byte-for-byte.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PrimitiveStyle {
    pub color_premul: [f32; 4], // offset 0
    /// Line / errorbar stem thickness in pixels.
    pub line_width_px: f32, // offset 16
    /// Scatter point radius in pixels.
    pub point_radius_px: f32, // offset 20
    /// Errorbar cap half-length in pixels.
    pub cap_half_px: f32, // offset 24
    /// Errorbar cap stroke thickness in pixels.
    pub cap_width_px: f32, // offset 28
    /// Stable GPU marker-shape code — see [`shape_id`].
    pub shape_id: u32, // offset 32
    /// Number of valid scalars in `dash`; 0 = solid. Bars draw no dashes: a
    /// histogram selection outline's `Style` holds the selected bin's global
    /// index here instead (see `from_bar`).
    pub dash_len: u32, // offset 36
    /// Per-series decorrelation salt (FNV-1a of `series_id`, written by
    /// `Renderer::create_style_for_series*`). Sketch/constellation shader
    /// entries XOR it into their hash seeds so series with identical
    /// sampling don't share star/wobble patterns; precise entries ignore it.
    pub series_salt: u32, // offset 40
    /// Primitive-specific feature bits. Errorbar uses bit 0 for Y and bit 1
    /// for X; other primitive shaders ignore this field.
    pub primitive_flags: u32, // offset 44
    /// Up to 8 sequential `[on, off, ...]` pixel lengths: `dash[0]` first,
    /// then `dash[1]`.
    pub dash: [[f32; 4]; 2], // offset 48 → 80 byte
}

const _: () = assert!(std::mem::size_of::<PrimitiveStyle>() == 80);

pub(crate) const ERRORBAR_HAS_Y: u32 = 1 << 0;

pub(crate) const ERRORBAR_HAS_X: u32 = 1 << 1;

/// A stem series' style (#206): one quad per point from the baseline, which
/// `cap_half_px` / `cap_width_px` hold as its `(hi, lo)` pair. Bits 2-4 are
/// the line step and fill flags (`line_step.rs`).
pub(crate) const ERRORBAR_STEM: u32 = 1 << 5;

/// Renderer policy for histogram width ratios. Invalid host values inherit the
/// full-bin default instead of poisoning bar geometry with NaN.
pub(crate) fn sanitize_bar_width_ratio(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

impl PrimitiveStyle {
    /// Convert a straight-RGBA `Color` to the premultiplied form expected by
    /// the `PREMULTIPLIED_ALPHA_BLENDING` pipeline.
    pub fn from_color(c: Color) -> Self {
        Self::from_color_with_width(c, 1.0)
    }

    /// `line_width_px` is the pixel thickness for line series. Every other
    /// option gets a neutral default: 4 px point radius, 3 px cap half-length,
    /// 1 px cap stroke, filled circle, solid line.
    pub fn from_color_with_width(c: Color, line_width_px: f32) -> Self {
        let a = c.a.clamp(0.0, 1.0);
        Self {
            color_premul: [c.r * a, c.g * a, c.b * a, a],
            line_width_px,
            point_radius_px: 4.0,
            cap_half_px: 3.0,
            cap_width_px: 1.0,
            shape_id: shape_id(&ScatterShape::CircleFilled),
            dash_len: 0,
            series_salt: 0,
            primitive_flags: 0,
            dash: [[0.0; 4]; 2],
        }
    }

    /// A bar's style — the `Style` reinterpretation documented in
    /// **SHADER_COMMON.md**'s bar `Style` reinterpretation table, which is the
    /// SSoT for this mapping. Change
    /// one without the other and a bar's colour, border, or baseline goes
    /// silently wrong.
    ///
    /// `scale` multiplies the pixel dimensions for high-DPI export, exactly as
    /// the other `create_style_for_series` at a display scale paths do.
    ///
    /// A selected bin's outline starts from this style and then reinterprets
    /// three lanes (`selection_prepare.rs`, `vs_bar_selection*`):
    /// `color_premul` holds the highlight colour, `line_width_px` the outline
    /// width (unscaled) and `dash_len` the bin's global index, the key the
    /// mapped entry resolves the bin's overrides by.
    pub fn from_bar(bar: &crate::data_config::DataBarStyleConfig, scale: f32) -> Self {
        let model::internal::fields::DataBarStyleConfigFields {
            fill_color,
            border_color,
            border_width,
            baseline,
            gap_px,
            width_ratio,
            orientation,
            // Per-bin overrides go to the bar style map, which the mapped
            // draw and selection entries resolve on the GPU.
            bar_style_overrides: _,
        } = model::internal::fields::data_bar_style_config(bar);
        let premul = |c: Color| {
            let a = c.a.clamp(0.0, 1.0);
            [c.r * a, c.g * a, c.b * a, a]
        };
        // The baseline crosses as the pool's (hi, lo) f32 pair so a large
        // absolute base keeps its small deltas — a single f32 would not.
        let (base_hi, base_lo) = crate::data::split_f64_to_f32_pair(*baseline);
        Self {
            color_premul: premul(*fill_color),
            line_width_px: border_width.max(0.0) * scale,
            point_radius_px: 0.0,
            cap_half_px: gap_px.max(0.0) * scale,
            cap_width_px: sanitize_bar_width_ratio(*width_ratio),
            shape_id: match orientation {
                crate::data_config::BarOrientation::Vertical => 0,
                crate::data_config::BarOrientation::Horizontal => 1,
            },
            dash_len: 0,
            series_salt: 0,
            primitive_flags: 0,
            dash: [premul(*border_color), [base_hi, base_lo, 0.0, 0.0]],
        }
    }

    /// A category bar series' style — the category bar lanes of the `Style`
    /// reinterpretation (SHADER_COMMON.md §5.13): the fill colour, the
    /// outline width (0 without an outline) and colour, and the material.
    /// The group layout, the corner radius and the emphasis are the series'
    /// `CategoryBarParamsGpu`, which the pick reads too.
    ///
    /// The selected bar's highlight starts from this style and then holds
    /// the highlight colour in `color_premul` and the outline width
    /// (unscaled) in `line_width_px`, like a histogram bin's.
    pub fn from_category_bars(
        color: Color,
        style: &crate::data_config::CategoryBarStyle,
        scale: f32,
    ) -> Self {
        let premul = |c: Color| {
            let a = c.a.clamp(0.0, 1.0);
            [c.r * a, c.g * a, c.b * a, a]
        };
        let mut s = Self::from_color(color);
        s.line_width_px = if style.outline {
            style.outline_width.max(0.0) * scale
        } else {
            0.0
        };
        s.point_radius_px = 0.0;
        s.cap_half_px = 0.0;
        s.cap_width_px = 0.0;
        s.shape_id = 0;
        s.dash = [premul(style.outline_color), category_bar_material(style)];
        s
    }

    /// A box plot series' style: the body's lanes of the `Style`
    /// reinterpretation (SHADER_COMMON.md §5.15), as a category bar's: the
    /// fill colour, the outline width (0 without an outline) and colour, and
    /// the material. The group layout is the series' `CategoryBarParamsGpu`;
    /// the part styles (corner radius and notch, strokes, markers) are its
    /// bar style map's slots, which the pick reads too.
    ///
    /// The selected box's highlight starts from this style and then holds
    /// the highlight colour in `color_premul` and the outline width
    /// (unscaled) in `line_width_px`, like a category bar's.
    pub fn from_box_plot(
        color: Color,
        style: &crate::data_config::BoxPlotStyle,
        scale: f32,
    ) -> Self {
        let premul = |c: Color| {
            let a = c.a.clamp(0.0, 1.0);
            [c.r * a, c.g * a, c.b * a, a]
        };
        let mut s = Self::from_color(color);
        s.line_width_px = if style.outline {
            style.outline_width.max(0.0) * scale
        } else {
            0.0
        };
        s.point_radius_px = 0.0;
        s.cap_half_px = 0.0;
        s.cap_width_px = 0.0;
        s.shape_id = 0;
        s.dash = [
            premul(style.outline_color),
            flat_body_material(
                style.material,
                style.texture_strength,
                style.texture_scale,
                style.gloss,
            ),
        ];
        s
    }

    pub(crate) fn pack_dash_pattern(&mut self, pattern: &[f32], scale: f32) {
        let capacity: usize = self.dash.iter().map(|lane| lane.len()).sum();
        self.dash.iter_mut().flatten().for_each(|slot| *slot = 0.0);
        for (slot, length) in self.dash.iter_mut().flatten().zip(pattern.iter()) {
            *slot = *length * scale;
        }
        self.dash_len = pattern.len().min(capacity) as u32;
    }
}

/// Map a [`ScatterShape`] to the stable `Style.shape_id` uniform value.
pub fn shape_id(shape: &ScatterShape) -> u32 {
    match shape {
        ScatterShape::Circle => 0,
        ScatterShape::Square => 1,
        ScatterShape::Triangle => 2,
        ScatterShape::Diamond => 3,
        ScatterShape::Cross => 4,
        ScatterShape::CircleFilled => 5,
        ScatterShape::SquareFilled => 6,
        ScatterShape::TriangleFilled => 7,
        ScatterShape::DiamondFilled => 8,
        ScatterShape::TriangleDown => 9,
        ScatterShape::TriangleLeft => 10,
        ScatterShape::TriangleRight => 11,
        ScatterShape::Plus => 12,
        ScatterShape::Pentagon => 13,
        ScatterShape::Hexagon => 14,
        ScatterShape::Octagon => 15,
        ScatterShape::Star => 16,
        ScatterShape::TriangleDownFilled => 17,
        ScatterShape::TriangleLeftFilled => 18,
        ScatterShape::TriangleRightFilled => 19,
        ScatterShape::PlusFilled => 20,
        ScatterShape::CrossFilled => 21,
        ScatterShape::PentagonFilled => 22,
        ScatterShape::HexagonFilled => 23,
        ScatterShape::OctagonFilled => 24,
        ScatterShape::StarFilled => 25,
        ScatterShape::Tick => 26,
        // A shape this renderer does not know draws as a circle.
        _ => 0,
    }
}

/// Bind-group layout for the style uniform. `VERTEX_FRAGMENT` because the
/// line vertex shader reads `line_width_px`.
pub fn create_style_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy primitive style bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE,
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

pub fn create_style_uniform_buffer(device: &wgpu::Device, style: &PrimitiveStyle) -> wgpu::Buffer {
    // gpu-alloc: caller
    // ChartStyle owns one aggregate, budget-checked charge.
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("figgy primitive style uniform"),
        contents: bytemuck::bytes_of(style),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    })
}

pub fn create_style_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy primitive style bg"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    })
}

/// `ScatterStyleSlotGpu::meta[2]` / `ScatterStyleOverrideGpu::meta[2]` bit:
/// the slot sets the colour. The scatter shader's `STYLE_MASK_COLOR`.
pub(crate) const STYLE_MASK_COLOR: u32 = 1;
/// The slot sets the radius (`STYLE_MASK_RADIUS`; the picker's
/// `PICK_STYLE_MASK_RADIUS`).
pub(crate) const STYLE_MASK_RADIUS: u32 = 2;
/// The slot sets the shape (`STYLE_MASK_SHAPE`; the picker's
/// `PICK_STYLE_MASK_SHAPE`).
pub(crate) const STYLE_MASK_SHAPE: u32 = 4;
/// The slot sets the outline colour (#821; `STYLE_MASK_OUTLINE_COLOR`).
pub(crate) const STYLE_MASK_OUTLINE_COLOR: u32 = 8;
/// The slot sets the outline width (#821; `STYLE_MASK_OUTLINE_WIDTH`; the
/// picker's `PICK_STYLE_MASK_OUTLINE_WIDTH`).
pub(crate) const STYLE_MASK_OUTLINE_WIDTH: u32 = 16;
/// The slot sets the ground (#821; `STYLE_MASK_GROUND`).
pub(crate) const STYLE_MASK_GROUND: u32 = 32;
/// `Style.primitive_flags` bits of a precise marker (#821), the shader's
/// `MARKER_OUTLINED` and `MARKER_OUTLINE_COLOR`: a filled shape draws its
/// outline; the outline has its own colour.
pub(crate) const MARKER_OUTLINED: u32 = 1;
pub(crate) const MARKER_OUTLINE_COLOR: u32 = 2;
/// The pick ring's `Style.primitive_flags` bit `RING_OUTLINED`: the series
/// outlines its filled markers.
pub(crate) const RING_OUTLINED: u32 = 4;

/// GPU kinds of `model::Material`, in variant order. The WGSL constants of
/// `common/material.wgsl` (SHADER_COMMON.md §5.9).
pub(crate) const MATERIAL_FLAT: u32 = 0;
pub(crate) const MATERIAL_MATTE: u32 = 1;
pub(crate) const MATERIAL_CERAMIC: u32 = 2;
pub(crate) const MATERIAL_BRUSHED_METAL: u32 = 3;
pub(crate) const MATERIAL_PAPER: u32 = 4;
pub(crate) const MATERIAL_WOOD: u32 = 5;
pub(crate) const MATERIAL_SATIN_METAL: u32 = 6;
pub(crate) const MATERIAL_TOON: u32 = 7;
pub(crate) const MATERIAL_ENAMEL: u32 = 8;
pub(crate) const MATERIAL_HATCH: u32 = 9;
pub(crate) const MATERIAL_PEARL: u32 = 10;

/// A category bar's material lanes: `(kind, texture strength, texture
/// scale, gloss)`, the `material` of `BarStyleSlotGpu` and `Style.dash[1]`.
pub(crate) fn category_bar_material(style: &crate::data_config::CategoryBarStyle) -> [f32; 4] {
    flat_body_material(
        style.material,
        style.texture_strength,
        style.texture_scale,
        style.gloss,
    )
}

/// A flat body's material lanes: `(kind, texture strength, texture scale,
/// gloss)`, as a category bar's and a box's `Style.dash[1]` and the
/// `material` of their style slots.
pub(crate) fn flat_body_material(
    material: crate::Material,
    texture_strength: f32,
    texture_scale: f32,
    gloss: f32,
) -> [f32; 4] {
    let kind = MaterialGpu::pack(material, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0).params[0];
    [kind, texture_strength, texture_scale, gloss]
}

/// The roughness a bar or a box is shaded with: `RadialStyle`'s default.
/// Bar and box styles have no roughness of their own; the bar module's
/// `CATEGORY_BAR_ROUGHNESS` is held to this twin.
#[cfg(test)]
pub(crate) const FLAT_BODY_ROUGHNESS: f32 = 0.35;

/// Per-instance material of a bar, a box or a sector. 32 bytes; mirrors
/// WGSL `Material` of `common/material.wgsl` (SHADER_COMMON.md §5.9).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct MaterialGpu {
    /// Kind, roughness, texture strength, texture scale.
    pub(crate) params: [f32; 4],
    /// Gloss, seed, texture angle (radians), emphasis brightness.
    pub(crate) finish: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<MaterialGpu>() == 32);

impl MaterialGpu {
    /// Pack a material and its parameters. `angle` is in radians;
    /// `emphasis` is the hover or selection brightness, added after shading.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pack(
        material: model::Material,
        roughness: f32,
        strength: f32,
        scale: f32,
        gloss: f32,
        seed: f32,
        angle: f32,
        emphasis: f32,
    ) -> Self {
        use model::Material;
        let kind = match material {
            Material::Flat => MATERIAL_FLAT,
            Material::Matte => MATERIAL_MATTE,
            Material::Ceramic => MATERIAL_CERAMIC,
            Material::BrushedMetal => MATERIAL_BRUSHED_METAL,
            Material::Paper => MATERIAL_PAPER,
            Material::Wood => MATERIAL_WOOD,
            Material::SatinMetal => MATERIAL_SATIN_METAL,
            Material::Toon => MATERIAL_TOON,
            Material::Enamel => MATERIAL_ENAMEL,
            Material::Hatch => MATERIAL_HATCH,
            Material::Pearl => MATERIAL_PEARL,
            // #551: a variant this renderer does not know; covered by
            // `Material::ALL`. Drawn flat, unlit.
            _ => MATERIAL_FLAT,
        };
        Self {
            params: [kind as f32, roughness, strength, scale],
            finish: [gloss, seed, angle, emphasis],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ScatterStyleSlotGpu {
    pub color_premul: [f32; 4],
    /// `(radius_px, shape_id as f32, mask_bits as f32, outline half-width
    /// px)`.
    pub meta: [f32; 4],
    /// The outline colour, premultiplied, under `STYLE_MASK_OUTLINE_COLOR`
    /// (#821).
    pub outline_premul: [f32; 4],
    /// The ground of an open shape, premultiplied, under
    /// `STYLE_MASK_GROUND` (#821).
    pub ground_premul: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<ScatterStyleSlotGpu>() == 64);

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ScatterStyleOverrideGpu {
    pub point_index: u32,
    pub _pad: [u32; 3],
    pub color_premul: [f32; 4],
    /// `(radius_px, shape_id as f32, mask_bits as f32, outline half-width
    /// px)`.
    pub meta: [f32; 4],
    /// As [`ScatterStyleSlotGpu::outline_premul`].
    pub outline_premul: [f32; 4],
    /// As [`ScatterStyleSlotGpu::ground_premul`].
    pub ground_premul: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<ScatterStyleOverrideGpu>() == 80);

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ScatterStyleMapMeta {
    pub style_count: u32,
    pub override_count: u32,
    pub has_index: u32,
    pub _pad: u32,
}

const _: () = assert!(std::mem::size_of::<ScatterStyleMapMeta>() == 16);

/// GPU-side per-point style map. The bind group keeps all backing buffers alive.
///
/// Layout (group 2 in the mapped precise scatter/errorbar pipelines). Bindings
/// 0..4 are already used by the constellation scatter entries in the same WGSL
/// module, so mapped precise entries use bindings 5..7.
/// - binding 5: [`ScatterStyleSlotGpu`] array.
/// - binding 6: [`ScatterStyleOverrideGpu`] array.
/// - binding 7: [`ScatterStyleMapMeta`].
pub struct ScatterStyleMap {
    pub bind_group: wgpu::BindGroup,
    pub has_index: bool,
    pub(super) style_buf: wgpu::Buffer,
    pub(super) override_buf: wgpu::Buffer,
    pub(super) meta: ScatterStyleMapMeta,
}

impl ScatterStyleMap {
    pub(crate) fn stream_bind_group(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        global_base: u32,
        tally: &crate::gpu_memory::ChargeTally,
    ) -> crate::Result<wgpu::BindGroup> {
        let stream_meta = ScatterStyleMapMeta {
            _pad: global_base,
            ..self.meta
        };
        let meta_buf = crate::gpu_memory::charged_buffer_init(
            tally,
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("figgy streamed point style map meta"),
                contents: bytemuck::bytes_of(&stream_meta),
                usage: wgpu::BufferUsages::UNIFORM,
            },
        )?;
        Ok(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy streamed point style map bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.style_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: self.override_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: meta_buf.as_entire_binding(),
                },
            ],
        }))
    }
}

/// An error-bar style table slot: `color_premul` and `(width px, cap half
/// px, mask bits, cap width px)`, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ErrorBarStyleSlotGpu {
    pub color_premul: [f32; 4],
    pub meta: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<ErrorBarStyleSlotGpu>() == 32);

/// An error-bar style override: the point index, three pads and a slot,
/// 48 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ErrorBarStyleOverrideGpu {
    pub point_index: u32,
    pub _pad: [u32; 3],
    pub color_premul: [f32; 4],
    pub meta: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<ErrorBarStyleOverrideGpu>() == 48);

pub type ErrorBarStyleMapMeta = ScatterStyleMapMeta;

pub type ErrorBarStyleMap = ScatterStyleMap;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BarStyleSlotGpu {
    pub fill_color_premul: [f32; 4],
    pub border_color_premul: [f32; 4],
    /// `(border_width_px, gap_px, width_ratio, mask_bits as f32)`.
    pub params: [f32; 4],
    /// Category bars only, under `BAR_STYLE_MASK_MATERIAL`: `(material
    /// kind, texture strength, texture scale, gloss)`.
    pub material: [f32; 4],
    /// Category bars only: `(corner_radius_px, emphasis brightness, 0, 0)`.
    pub finish: [f32; 4],
    /// Under `BAR_STYLE_MASK_PATTERN` (#790): `(kind, spacing, line width,
    /// has colour)`, spacing and width in logical pixels
    /// (`fill_pattern.wgsl`, SHADER_COMMON.md §5.37).
    pub pattern: [f32; 4],
    /// The pattern's premultiplied colour when `pattern[3]` is 1.
    pub pattern_color: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<BarStyleSlotGpu>() == 112);

/// `BarStyleSlotGpu::params[3]` bit: the record sets the material and the
/// finish of a category bar (`bar_columnar.wgsl`'s
/// `BAR_STYLE_MASK_MATERIAL`).
#[cfg(any(test, feature = "bar"))]
pub(crate) const BAR_STYLE_MASK_MATERIAL: u32 = 32;
/// `BarStyleSlotGpu::params[3]` bit: the record sets the fill pattern
/// (#790, `BAR_STYLE_MASK_PATTERN`).
#[cfg(any(test, feature = "bar"))]
pub(crate) const BAR_STYLE_MASK_PATTERN: u32 = 64;

/// The GPU lanes of a fill pattern (#790): `(kind, spacing, line width,
/// has colour)` and the premultiplied colour; kind 0 (no pattern) for
/// `None`. Kinds are `FillPatternKind` in declaration order from 1.
pub(crate) fn fill_pattern_lanes(pattern: Option<&model::FillPattern>) -> [[f32; 4]; 2] {
    let Some(pattern) = pattern else {
        return [[0.0; 4]; 2];
    };
    let kind = match pattern.kind {
        model::FillPatternKind::Diagonal => 1.0,
        model::FillPatternKind::AntiDiagonal => 2.0,
        model::FillPatternKind::Horizontal => 3.0,
        model::FillPatternKind::Vertical => 4.0,
        model::FillPatternKind::Cross => 5.0,
        model::FillPatternKind::DiagonalCross => 6.0,
        model::FillPatternKind::Dots => 7.0,
        // #551: a kind this renderer does not know draws no pattern;
        // covered by `FillPatternKind::ALL`.
        _ => 0.0,
    };
    let color = pattern.color.map(|c| {
        let a = c.a.clamp(0.0, 1.0);
        [c.r * a, c.g * a, c.b * a, a]
    });
    [
        [
            kind,
            pattern.spacing,
            pattern.line_width,
            if color.is_some() { 1.0 } else { 0.0 },
        ],
        color.unwrap_or([0.0; 4]),
    ]
}
/// A line fill's pattern lanes (#901, SHADER_COMMON.md §2.2): the
/// `(kind, spacing, line width, has colour)` of [`fill_pattern_lanes`]
/// with the spacing and width at `scale` (the fill's `Style` has no scale
/// of its own), and the pattern's straight colour packed four 8-bit
/// channels to a word, red lowest (`unpack4x8unorm`). Zeros without a
/// pattern.
pub(crate) fn area_fill_pattern_lanes(
    pattern: Option<&model::FillPattern>,
    scale: f32,
) -> ([f32; 4], u32) {
    let [mut lanes, _] = fill_pattern_lanes(pattern);
    lanes[1] *= scale;
    lanes[2] *= scale;
    let packed = pattern.and_then(|p| p.color).map_or(0, |c| {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        byte(c.r) | byte(c.g) << 8 | byte(c.b) << 16 | byte(c.a) << 24
    });
    (lanes, packed)
}

/// The colour a fill pattern's lines take over `base` where they cover it
/// fully (#790), drawn over the fill: the pattern's own colour, or the
/// automatic contrast of `fill_pattern_apply` (`fill_pattern.wgsl`),
/// `base` darkened by `FILL_PATTERN_AUTO_AMOUNT` or lightened when its
/// luminance is below `FILL_PATTERN_DARK`; its alpha times `base`'s, as
/// the draw lays the ink over a translucent fill (#936). For the geometry
/// a legend swatch draws the pattern with; the draw's fill computes it per
/// pixel.
pub(crate) fn fill_pattern_ink(pattern: &model::FillPattern, base: model::Color) -> model::Color {
    let ink = match pattern.color {
        Some(color) => color,
        None => fill_pattern_auto_ink(base),
    };
    model::Color {
        a: ink.a * base.a.clamp(0.0, 1.0),
        ..ink
    }
}

/// The automatic contrast of a fill pattern without a colour over `base`
/// ([`fill_pattern_ink`]), at full alpha: the ink of an opaque fill, which
/// a translucent fill's alpha then scales (#936).
pub(crate) fn fill_pattern_auto_ink(base: model::Color) -> model::Color {
    model::Color {
        a: 1.0,
        ..model::FillPattern::auto_ink(base)
    }
}

/// `BarStyleSlotGpu::params[3]` bits of `bar_columnar.wgsl`: the record sets
/// the fill, the border colour, the border width, the gap or the width
/// ratio.
#[cfg(any(test, feature = "bar"))]
pub(crate) const BAR_STYLE_MASK_FILL: u32 = 1;
#[cfg(any(test, feature = "bar"))]
pub(crate) const BAR_STYLE_MASK_BORDER_COLOR: u32 = 2;
#[cfg(any(test, feature = "bar"))]
pub(crate) const BAR_STYLE_MASK_BORDER_WIDTH: u32 = 4;
#[cfg(any(test, feature = "bar"))]
pub(crate) const BAR_STYLE_MASK_GAP: u32 = 8;
#[cfg(any(test, feature = "bar"))]
pub(crate) const BAR_STYLE_MASK_WIDTH_RATIO: u32 = 16;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BarStyleOverrideGpu {
    pub bin_index: u32,
    pub _pad: [u32; 3],
    pub fill_color_premul: [f32; 4],
    pub border_color_premul: [f32; 4],
    /// `(border_width_px, gap_px, width_ratio, mask_bits as f32)`.
    pub params: [f32; 4],
    /// See [`BarStyleSlotGpu::material`].
    pub material: [f32; 4],
    /// See [`BarStyleSlotGpu::finish`].
    pub finish: [f32; 4],
    /// See [`BarStyleSlotGpu::pattern`].
    pub pattern: [f32; 4],
    /// See [`BarStyleSlotGpu::pattern_color`].
    pub pattern_color: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<BarStyleOverrideGpu>() == 128);

pub type BarStyleMapMeta = ScatterStyleMapMeta;

/// GPU-side sparse histogram-bin style map. It deliberately shares the
/// generic mapped-style bind-group layout (bindings 5..7), while its record
/// bytes are bar-specific and consumed only by `bar_columnar.wgsl`.
pub struct BarStyleMap {
    pub bind_group: wgpu::BindGroup,
}

pub fn create_per_point_style_map_bind_group_layout(
    device: &wgpu::Device,
) -> wgpu::BindGroupLayout {
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy per-point style map bgl"),
            entries: &[
                storage(5),
                storage(6),
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        },
    )
}

/// A per-point style map of scatter slots ([`ScatterStyleSlotGpu`],
/// [`ScatterStyleOverrideGpu`]) or error-bar slots
/// ([`ErrorBarStyleSlotGpu`], [`ErrorBarStyleOverrideGpu`]).
pub fn create_scatter_style_map<S: bytemuck::Pod, O: bytemuck::Pod>(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    style_slots: &[S],
    overrides: &[O],
    meta: ScatterStyleMapMeta,
) -> crate::Result<ScatterStyleMap> {
    let dummy_style = [S::zeroed()];
    let dummy_override = [O::zeroed()];
    let style_slots = if style_slots.is_empty() {
        &dummy_style[..]
    } else {
        style_slots
    };
    let overrides = if overrides.is_empty() {
        &dummy_override[..]
    } else {
        overrides
    };
    // gpu-alloc: caller
    let style_buf = crate::renderer::gpu_checked(device, "scatter style rows", || {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("figgy scatter style rows"),
            contents: bytemuck::cast_slice(style_slots),
            usage: wgpu::BufferUsages::STORAGE,
        })
    })?;
    // gpu-alloc: caller
    let override_buf = crate::renderer::gpu_checked(device, "scatter style override rows", || {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("figgy scatter style override rows"),
            contents: bytemuck::cast_slice(overrides),
            usage: wgpu::BufferUsages::STORAGE,
        })
    })?;
    // gpu-alloc: caller
    let meta_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("figgy scatter style map meta"),
        contents: bytemuck::bytes_of(&meta),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy scatter style map bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 5,
                resource: style_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: override_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: meta_buf.as_entire_binding(),
            },
        ],
    });
    Ok(ScatterStyleMap {
        bind_group,
        has_index: meta.has_index != 0,
        style_buf,
        override_buf,
        meta,
    })
}

/// A bar style map with style slots: the box plot's part slots
/// (SHADER_COMMON.md §5.15). An empty slot list binds one padding row.
pub fn create_bar_style_map_with_slots(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    slots: &[BarStyleSlotGpu],
    overrides: &[BarStyleOverrideGpu],
) -> crate::Result<BarStyleMap> {
    create_bar_style_map_writing(device, layout, slots, overrides.len(), |push| {
        for row in overrides {
            push(row);
        }
    })
}

/// [`create_bar_style_map_with_slots`] with the override rows written
/// straight into the override buffer's mapping at creation: `write` pushes
/// each row, up to `capacity` of them (rows past it are dropped), and the
/// rows it pushes are the ones the map reads. Nothing is staged on the
/// CPU, so the row count is the caller's, not a fixed table's. No rows (or
/// a zero capacity) binds one padding row, as WebGPU has no zero-size
/// binding.
pub(crate) fn create_bar_style_map_writing(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    slots: &[BarStyleSlotGpu],
    capacity: usize,
    write: impl FnOnce(&mut dyn FnMut(&BarStyleOverrideGpu)),
) -> crate::Result<BarStyleMap> {
    create_bar_style_map_written(
        device,
        layout,
        slots.len(),
        |push| {
            for slot in slots {
                push(slot);
            }
        },
        capacity,
        write,
    )
}

/// [`create_bar_style_map_writing`] with the style slots written straight
/// into the slot buffer's mapping too: `write_slots` pushes up to
/// `slot_count` slots (pushes past it are dropped, slots it does not push
/// read as zero), so a series with any number of part styles (a range bar
/// series' states) stages nothing on the CPU. No slots binds one padding
/// row.
pub(crate) fn create_bar_style_map_written(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    slot_count: usize,
    write_slots: impl FnOnce(&mut dyn FnMut(&BarStyleSlotGpu)),
    capacity: usize,
    write: impl FnOnce(&mut dyn FnMut(&BarStyleOverrideGpu)),
) -> crate::Result<BarStyleMap> {
    const ROW: usize = std::mem::size_of::<BarStyleOverrideGpu>();
    const SLOT: usize = std::mem::size_of::<BarStyleSlotGpu>();
    let mapped = |buffer: &wgpu::Buffer, resource: &'static str| {
        buffer
            .slice(..)
            .get_mapped_range_mut()
            .map_err(|error| crate::FiggyError::GpuValidation {
                resource,
                reason: error.to_string(),
            })
    };
    // gpu-alloc: caller
    let style_buf = crate::renderer::create_buffer_checked(
        device,
        &wgpu::BufferDescriptor {
            label: Some("figgy bar style slots"),
            size: (slot_count.max(1) as u64).saturating_mul(SLOT as u64),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: true,
        },
        "bar style slots",
    )?;
    {
        let mut view = mapped(&style_buf, "bar style slots")?;
        let mut pushed = 0usize;
        write_slots(&mut |slot| {
            if pushed < slot_count {
                let at = pushed * SLOT;
                view.slice(at..at + SLOT)
                    .copy_from_slice(bytemuck::bytes_of(slot));
                pushed += 1;
            }
        });
    }
    style_buf.unmap();
    // gpu-alloc: caller
    let override_buf = crate::renderer::create_buffer_checked(
        device,
        &wgpu::BufferDescriptor {
            label: Some("figgy histogram style override rows"),
            size: (capacity.max(1) as u64).saturating_mul(ROW as u64),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: true,
        },
        "bar style override rows",
    )?;
    let mut written = 0usize;
    {
        let mut view = mapped(&override_buf, "bar style override rows")?;
        write(&mut |row| {
            if written < capacity {
                let at = written * ROW;
                view.slice(at..at + ROW)
                    .copy_from_slice(bytemuck::bytes_of(row));
                written += 1;
            }
        });
    }
    override_buf.unmap();
    let meta = BarStyleMapMeta {
        style_count: slot_count.min(u32::MAX as usize) as u32,
        override_count: written.min(u32::MAX as usize) as u32,
        has_index: 0,
        _pad: 0,
    };
    // gpu-alloc: caller
    let meta_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("figgy histogram style map meta"),
        contents: bytemuck::bytes_of(&meta),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy histogram style map bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 5,
                resource: style_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: override_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: meta_buf.as_entire_binding(),
            },
        ],
    });
    Ok(BarStyleMap { bind_group })
}

#[cfg(test)]
mod fill_pattern_ink_tests {
    use super::{fill_pattern_auto_ink, fill_pattern_ink};

    /// A legend swatch's pattern ink over a translucent fill takes the
    /// fill's alpha, as the draw lays it over the fill (#936): a coloured
    /// ink its own alpha times the fill's, the automatic contrast the
    /// fill's; over an opaque fill both keep their own.
    #[test]
    fn the_ink_takes_the_fill_alpha() {
        let fill = model::Color::new(0.84, 0.33, 0.08, 0.35);
        let coloured = model::FillPattern::new(model::FillPatternKind::Vertical)
            .with_color(Some(model::Color::new(0.46, 0.18, 0.04, 0.5)));
        let ink = fill_pattern_ink(&coloured, fill);
        assert_eq!((ink.r, ink.g, ink.b), (0.46, 0.18, 0.04));
        assert!((ink.a - 0.175).abs() < 1e-6, "{ink:?}");
        let auto = model::FillPattern::new(model::FillPatternKind::Vertical);
        let ink = fill_pattern_ink(&auto, fill);
        assert!((ink.a - 0.35).abs() < 1e-6, "{ink:?}");
        assert!((ink.r - 0.84 * 0.55).abs() < 1e-6, "{ink:?}");
        assert_eq!(fill_pattern_auto_ink(fill).a, 1.0);
        let opaque = model::Color::new(0.84, 0.33, 0.08, 1.0);
        assert_eq!(fill_pattern_ink(&coloured, opaque).a, 0.5);
        assert_eq!(fill_pattern_ink(&auto, opaque).a, 1.0);
    }
}
