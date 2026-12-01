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
