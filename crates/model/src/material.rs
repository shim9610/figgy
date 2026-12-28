//! The surface material of a bar, a box or a sector.
//!
//! One enum serves category bars, boxes and the radial chart, and a name has one look: a
//! bar, a box and a flat (zero depth, zero tilt) pie top drawn with the same
//! material and parameters are shaded by the same function. A bar or a box is
//! a flat body: its normal is constant, so the looks that only respond to a
//! changing normal (`Toon`, `Pearl`) are rejected there, see
//! [`Material::supported_on_flat_body`].

/// Procedural surface material. The variant order is the GPU material kind,
/// so a name has one number in every family.
///
/// `#[non_exhaustive]` (#551): materials are added in patch releases, so a
/// `match` outside `figgy-model` takes a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Material {
    /// The fill color, unlit. Ignores every material parameter.
    Flat,
    Matte,
    Ceramic,
    BrushedMetal,
    Paper,
    Wood,
    SatinMetal,
    Toon,
    Enamel,
    Hatch,
    Pearl,
}

impl Material {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Flat,
        Self::Matte,
        Self::Ceramic,
        Self::BrushedMetal,
        Self::Paper,
        Self::Wood,
        Self::SatinMetal,
        Self::Toon,
        Self::Enamel,
        Self::Hatch,
        Self::Pearl,
    ];
}

/// [`Material::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn material_all_lists_every_variant() {
    const ARMS: usize = 11;
    let position = |value: &Material| match value {
        Material::Flat => 0,
        Material::Matte => 1,
        Material::Ceramic => 2,
        Material::BrushedMetal => 3,
        Material::Paper => 4,
        Material::Wood => 5,
        Material::SatinMetal => 6,
        Material::Toon => 7,
        Material::Enamel => 8,
        Material::Hatch => 9,
        Material::Pearl => 10,
    };
    let positions: Vec<usize> = Material::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl Material {
    /// Whether the material has a visible look on a flat body (a bar or a
    /// box). `Toon` quantizes and `Pearl` tints by how the normal turns away
    /// from the light and the viewer; on a flat body the normal is constant,
    /// so both would draw as `Flat` with a uniform shift. Sectors accept
    /// every material.
    pub fn supported_on_flat_body(self) -> bool {
        !matches!(self, Material::Toon | Material::Pearl)
    }
}

/// The line pattern of a [`FillPattern`] (#790). `#[non_exhaustive]`:
/// patterns may be added in patch releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum FillPatternKind {
    /// Lines falling to the right on screen, at 45 degrees (`\`).
    Diagonal,
    /// Lines rising to the right on screen, at 45 degrees (`/`).
    AntiDiagonal,
    Horizontal,
    Vertical,
    /// Horizontal and vertical lines.
    Cross,
    /// Both diagonals.
    DiagonalCross,
    /// Dots on a square grid; `line_width` is their diameter.
    Dots,
}

impl FillPatternKind {
    /// Every variant, in declaration order: the GPU pattern kind is the
    /// position plus one (0 is no pattern). Not a host API.
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Diagonal,
        Self::AntiDiagonal,
        Self::Horizontal,
        Self::Vertical,
        Self::Cross,
        Self::DiagonalCross,
        Self::Dots,
    ];
}

/// A line or dot pattern drawn over a bar's, a box's or a sector's fill and
/// any material (#790). Appearance only: it changes no value, extent or
/// pick. Separate from [`Material::Hatch`], which stays as it was.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::fill_pattern")
)]
#[non_exhaustive]
pub struct FillPattern {
    pub kind: FillPatternKind,
    /// Distance between neighbouring lines (or dots), in logical pixels:
    /// the same at every export scale. `2..=64`.
    pub spacing: f32,
    /// Line width (dot diameter) in logical pixels, `0.25..=spacing`.
    pub line_width: f32,
    /// The pattern's colour. `None` darkens the fill, or lightens a fill
    /// darker than luminance 0.2, so the pattern shows on any colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<crate::color::Color>,
}

impl FillPattern {
    /// A pattern of `kind` at the default spacing (8 px) and line width
    /// (1.5 px), in the automatic contrast colour.
    pub fn new(kind: FillPatternKind) -> Self {
        Self {
            kind,
            ..crate::defaults::fill_pattern()
        }
    }

    /// Sets [`Self::spacing`], for chained construction.
    pub fn with_spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    /// Sets [`Self::line_width`], for chained construction.
    pub fn with_line_width(mut self, line_width: f32) -> Self {
        self.line_width = line_width;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<crate::color::Color>) -> Self {
        self.color = color;
        self
    }

    /// The pattern's ink over a fill of `base`: its colour, or
    /// [`Self::auto_ink`]. Not a host API.
    #[doc(hidden)]
    pub fn ink(&self, base: crate::color::Color) -> crate::color::Color {
        self.color.unwrap_or_else(|| Self::auto_ink(base))
    }

    /// The automatic contrast of a pattern without a colour over `base`
    /// (#790): `base` darkened by 45 %, or lightened by 45 % toward white
    /// when `base` is darker than luminance 0.2, as `fill_pattern.wgsl`
    /// applies it per pixel. Not a host API.
    #[doc(hidden)]
    pub fn auto_ink(base: crate::color::Color) -> crate::color::Color {
        const AMOUNT: f32 = 0.45;
        const DARK: f32 = 0.2;
        let luma = 0.2126 * base.r + 0.7152 * base.g + 0.0722 * base.b;
        let to = |c: f32| {
            if luma < DARK {
                c + (1.0 - c) * AMOUNT
            } else {
                c * (1.0 - AMOUNT)
            }
        };
        crate::color::Color {
            r: to(base.r),
            g: to(base.g),
            b: to(base.b),
            a: base.a,
        }
    }

    /// The pattern's rules: a spacing in `2..=64`, a line width in
    /// `0.25..=spacing` and colour channels in `0..=1`.
    pub fn is_valid(&self) -> bool {
        let finite_in = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
        finite_in(self.spacing, 2.0, 64.0)
            && finite_in(self.line_width, 0.25, self.spacing)
            && self.color.is_none_or(|c| {
                [c.r, c.g, c.b, c.a]
                    .into_iter()
                    .all(|v| finite_in(v, 0.0, 1.0))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[Material] = Material::ALL;

    #[test]
    fn flat_bodies_support_all_but_toon_and_pearl() {
        let unsupported: Vec<Material> = ALL
            .iter()
            .copied()
            .filter(|m| !m.supported_on_flat_body())
            .collect();
        assert_eq!(unsupported, [Material::Toon, Material::Pearl]);
    }

    #[test]
    fn all_lists_every_variant_in_kind_order() {
        for (kind, material) in ALL.iter().copied().enumerate() {
            assert_eq!(material as usize, kind);
        }
        assert_eq!(crate::defaults::material(), Material::Flat);
    }

    #[test]
    fn fill_pattern_rules() {
        let pattern = FillPattern::new(FillPatternKind::Dots);
        assert!(pattern.is_valid());
        assert!(!pattern.with_spacing(1.0).is_valid());
        assert!(!pattern.with_spacing(65.0).is_valid());
        assert!(!pattern.with_line_width(9.0).is_valid());
        assert!(!pattern.with_line_width(f32::NAN).is_valid());
        let red = crate::color::Color::from_rgb8(200, 0, 0);
        assert!(pattern.with_color(Some(red)).is_valid());
        let bad = crate::color::Color { r: 2.0, ..red };
        assert!(!pattern.with_color(Some(bad)).is_valid());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn fill_patterns_serialize_without_an_unset_colour() {
        let pattern = FillPattern::new(FillPatternKind::DiagonalCross);
        let text = serde_json::to_string(&pattern).unwrap();
        assert_eq!(
            text,
            r#"{"kind":"DiagonalCross","spacing":8.0,"line_width":1.5}"#
        );
        assert_eq!(serde_json::from_str::<FillPattern>(&text).unwrap(), pattern);
        let kind: FillPattern = serde_json::from_str(r#"{"kind":"Dots"}"#).unwrap();
        assert_eq!(kind, FillPattern::new(FillPatternKind::Dots));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn variants_serialize_as_their_names() {
        for &material in ALL {
            let text = serde_json::to_string(&material).unwrap();
            assert_eq!(text, format!("\"{material:?}\""));
            assert_eq!(serde_json::from_str::<Material>(&text).unwrap(), material);
        }
    }
}
