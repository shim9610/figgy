//! Molecules on a 3D chart: [`DataRenderType::Molecule`] (#560).
//!
//! A molecule series draws atoms as spheres and the bonds between them as
//! cylinders, in the box of a 3D chart (`Config.view_3d`), as ball-and-stick,
//! spacefill or licorice. It reads
//!
//! - `x_column`, `y_column` and `z_column`: the atom centres, one row per
//!   atom, in data units on `bottom_x`, `left_y` and `right_y`;
//! - [`MoleculeSeries::elements`]: the atomic number of each atom (1 for
//!   hydrogen, 6 for carbon, ...), which picks its colour and its van der
//!   Waals radius;
//! - optionally [`MoleculeSeries::radius`] (a radius per atom in data units,
//!   in place of the element's), [`MoleculeSeries::chain`] and
//!   [`MoleculeSeries::residue`] (integer ids the colour modes read) and
//!   [`MoleculeSeries::value`] (a value per atom mapped through
//!   `Config.colorbar`);
//! - optionally [`MoleculeSeries::bonds`]: two atom-index columns, one row
//!   per bond, and an optional bond order column.
//!
//! The host computes every value the reader reads as data: the coordinates,
//! the elements, the ids and values, and the bonds. The renderer never
//! infers a bond from distances and never parses a file format (PDB,
//! mmCIF). It computes appearance only: the sphere and cylinder impostors,
//! the colour of an element, a chain or a residue, the colour mapping of a
//! value, the radii the representation draws, shading and the picked
//! highlight, in the shader on every draw and never stored.
//!
//! [`DataRenderType::Molecule`]: crate::data_config::DataRenderType::Molecule

use crate::color::Color;
use crate::config::Config;
use crate::data::ColumnId;
use crate::data_config::{DataRenderType, SeriesConfig};
use crate::material::Material;

/// Atoms and bonds drawn as spheres and cylinders. See the
/// [module documentation](self).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct MoleculeSeries {
    /// The atomic number of each atom, one row per atom.
    pub elements: ColumnId,
    /// A radius per atom in data units, in place of the element's van der
    /// Waals radius; `None` (omitted from JSON) uses the element's.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub radius: Option<ColumnId>,
    /// An integer chain id per atom, read by [`MoleculeColor::Chain`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub chain: Option<ColumnId>,
    /// An integer residue id per atom, read by [`MoleculeColor::Residue`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub residue: Option<ColumnId>,
    /// A value per atom, mapped through `Config.colorbar` by
    /// [`MoleculeColor::Value`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub value: Option<ColumnId>,
    /// The bonds the host supplies; `None` (omitted from JSON) draws no
    /// bonds.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub bonds: Option<MoleculeBonds>,
    /// The look; `None` (omitted from JSON) is [`MoleculeStyle::new`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub style: Option<MoleculeStyle>,
}

impl MoleculeSeries {
    /// A molecule whose atoms have the atomic numbers in `elements`, with no
    /// bonds, the element radii and the default look.
    pub fn new(elements: impl Into<ColumnId>) -> Self {
        Self {
            elements: elements.into(),
            radius: None,
            chain: None,
            residue: None,
            value: None,
            bonds: None,
            style: None,
        }
    }

    /// Sets [`Self::elements`], for chained construction.
    pub fn with_elements(mut self, elements: ColumnId) -> Self {
        self.elements = elements;
        self
    }

    /// Sets [`Self::radius`], for chained construction.
    pub fn with_radius(mut self, radius: Option<ColumnId>) -> Self {
        self.radius = radius;
        self
    }

    /// Sets [`Self::chain`], for chained construction.
    pub fn with_chain(mut self, chain: Option<ColumnId>) -> Self {
        self.chain = chain;
        self
    }

    /// Sets [`Self::residue`], for chained construction.
    pub fn with_residue(mut self, residue: Option<ColumnId>) -> Self {
        self.residue = residue;
        self
    }

    /// Sets [`Self::value`], for chained construction.
    pub fn with_value(mut self, value: Option<ColumnId>) -> Self {
        self.value = value;
        self
    }

    /// Sets [`Self::bonds`], for chained construction.
    pub fn with_bonds(mut self, bonds: Option<MoleculeBonds>) -> Self {
        self.bonds = bonds;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: Option<MoleculeStyle>) -> Self {
        self.style = style;
        self
    }

    /// The look this series draws with: [`Self::style`] or the default.
    pub fn resolved_style(&self) -> std::borrow::Cow<'_, MoleculeStyle> {
        match &self.style {
            Some(style) => std::borrow::Cow::Borrowed(style),
            None => std::borrow::Cow::Owned(MoleculeStyle::new()),
        }
    }

    /// Every column the series names besides its coordinates, in a fixed
    /// order: the elements, then each optional per-atom column, then the
    /// bond columns.
    pub fn columns(&self) -> impl Iterator<Item = &ColumnId> {
        std::iter::once(&self.elements)
            .chain(self.radius.iter())
            .chain(self.chain.iter())
            .chain(self.residue.iter())
            .chain(self.value.iter())
            .chain(self.bonds.iter().flat_map(MoleculeBonds::columns))
    }

    /// A molecule's own rules:
    ///
    /// - it names its element column, and each optional column it names is
    ///   not empty;
    /// - a bond list names both endpoint columns;
    /// - a colour mode that reads a column names it (`Chain`, `Residue`,
    ///   `Value`);
    /// - its style is in range.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if self.elements.is_empty() {
            return Err(crate::RuleKind::MoleculeElements);
        }
        let named = |column: &Option<ColumnId>| column.as_deref().is_none_or(|c| !c.is_empty());
        if !(named(&self.radius)
            && named(&self.chain)
            && named(&self.residue)
            && named(&self.value))
        {
            return Err(crate::RuleKind::MoleculeColumnEmpty);
        }
        if let Some(bonds) = &self.bonds
            && (bonds.from.is_empty() || bonds.to.is_empty() || !named(&bonds.order))
        {
            return Err(crate::RuleKind::MoleculeBondColumns);
        }
        let style = self.resolved_style();
        match style.color {
            MoleculeColor::Chain if self.chain.is_none() => {
                return Err(crate::RuleKind::MoleculeColorColumn);
            }
            MoleculeColor::Residue if self.residue.is_none() => {
                return Err(crate::RuleKind::MoleculeColorColumn);
            }
            MoleculeColor::Value if self.value.is_none() => {
                return Err(crate::RuleKind::MoleculeColorColumn);
            }
            MoleculeColor::Uniform(c) if ![c.r, c.g, c.b, c.a].iter().all(|v| v.is_finite()) => {
                return Err(crate::RuleKind::MoleculeStyle);
            }
            _ => {}
        }
        style.validate_rule()
    }
}

/// The bonds of a molecule: bond `b` joins atom `from[b]` and atom `to[b]`
/// (row indices of the atom columns), drawn `order[b]` times side by side
/// when an order column is given.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct MoleculeBonds {
    /// The first atom of each bond, an atom row index.
    pub from: ColumnId,
    /// The second atom of each bond, an atom row index.
    pub to: ColumnId,
    /// The bond order (1, 2 or 3) of each bond; `None` (omitted from JSON)
    /// draws every bond single. An order outside `1..=3` draws single.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub order: Option<ColumnId>,
}

impl MoleculeBonds {
    /// Bonds from the atom index columns `from` and `to`, all single.
    pub fn new(from: impl Into<ColumnId>, to: impl Into<ColumnId>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            order: None,
        }
    }

    /// Sets [`Self::from`], for chained construction.
    pub fn with_from(mut self, from: ColumnId) -> Self {
        self.from = from;
        self
    }

    /// Sets [`Self::to`], for chained construction.
    pub fn with_to(mut self, to: ColumnId) -> Self {
        self.to = to;
        self
    }

    /// Sets [`Self::order`], for chained construction.
    pub fn with_order(mut self, order: Option<ColumnId>) -> Self {
        self.order = order;
        self
    }

    /// The bond columns: `from`, `to` and the order column when named.
    pub fn columns(&self) -> impl Iterator<Item = &ColumnId> {
        [&self.from, &self.to].into_iter().chain(self.order.iter())
    }
}

/// How the atoms and bonds are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum MoleculeRepresentation {
    /// Spheres of [`MoleculeStyle::atom_scale`] times each atom's radius,
    /// joined by cylinders of [`MoleculeStyle::bond_radius`].
    #[default]
    BallAndStick,
    /// Spheres of each atom's full radius; no bonds are drawn.
    Spacefill,
    /// Cylinders of [`MoleculeStyle::bond_radius`] with spheres of the same
    /// radius at the atoms, so each bond ends in a round cap.
    Licorice,
}

impl MoleculeRepresentation {
    /// One value of every variant, in declaration order. Not a host API
    /// (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::BallAndStick, Self::Spacefill, Self::Licorice];

    /// Whether this representation draws the bonds.
    pub fn draws_bonds(self) -> bool {
        !matches!(self, Self::Spacefill)
    }
}

/// What colours an atom (and the half of each bond at it).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum MoleculeColor {
    /// The element's conventional colour (CPK: carbon grey, oxygen red,
    /// nitrogen blue, ...).
    #[default]
    Element,
    /// A colour per chain id ([`MoleculeSeries::chain`]).
    Chain,
    /// A colour per residue id ([`MoleculeSeries::residue`]).
    Residue,
    /// The value column ([`MoleculeSeries::value`]) through
    /// `Config.colorbar`.
    Value,
    /// One colour for every atom.
    Uniform(Color),
}

impl MoleculeColor {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Element,
        Self::Chain,
        Self::Residue,
        Self::Value,
        Self::Uniform(Color::BLACK),
    ];
}

/// The look of a molecule series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "MoleculeStyle::new")
)]
#[non_exhaustive]
pub struct MoleculeStyle {
    /// Ball-and-stick (the default), spacefill or licorice.
    pub representation: MoleculeRepresentation,
    /// What colours the atoms; `Element` by default.
    pub color: MoleculeColor,
    /// The fraction of each atom's radius a ball-and-stick sphere is drawn
    /// at, in `(0, 1]`; 0.25 by default.
    pub atom_scale: f32,
    /// The bond cylinder radius in data units (on `bottom_x`), positive;
    /// 0.15 by default (ångström for coordinates in ångström).
    pub bond_radius: f32,
    /// The shading; `Ceramic` by default. `Flat` draws unlit discs.
    pub material: Material,
    /// The specular strength of a lit material, in `0..=1`.
    pub gloss: f32,
    /// The brightness the picked atom or bond gains, in `0..=1`.
    pub emphasis_brightness: f32,
}

impl MoleculeStyle {
    /// The documented default: ball-and-stick, element colours, spheres at
    /// a quarter of the van der Waals radius, bonds 0.15 thick, ceramic.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            representation: MoleculeRepresentation::BallAndStick,
            color: MoleculeColor::Element,
            atom_scale: 0.25,
            bond_radius: 0.15,
            material: Material::Ceramic,
            gloss: 0.5,
            emphasis_brightness: 0.25,
        }
    }

    /// Sets [`Self::representation`], for chained construction.
    pub fn with_representation(mut self, representation: MoleculeRepresentation) -> Self {
        self.representation = representation;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: MoleculeColor) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::atom_scale`], for chained construction.
    pub fn with_atom_scale(mut self, atom_scale: f32) -> Self {
        self.atom_scale = atom_scale;
        self
    }

    /// Sets [`Self::bond_radius`], for chained construction.
    pub fn with_bond_radius(mut self, bond_radius: f32) -> Self {
        self.bond_radius = bond_radius;
        self
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::emphasis_brightness`], for chained construction.
    pub fn with_emphasis_brightness(mut self, emphasis_brightness: f32) -> Self {
        self.emphasis_brightness = emphasis_brightness;
        self
    }

    fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let in_unit = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        let ok = self.atom_scale.is_finite()
            && self.atom_scale > 0.0
            && self.atom_scale <= 1.0
            && self.bond_radius.is_finite()
            && self.bond_radius > 0.0
            && in_unit(self.gloss)
            && in_unit(self.emphasis_brightness);
        if ok {
            Ok(())
        } else {
            Err(crate::RuleKind::MoleculeStyle)
        }
    }
}

impl DataRenderType {
    /// The molecule this series draws, if it is one (#560).
    ///
    /// Without the `molecule` feature (#620) this is `None`: such a series
    /// is refused (`Config::validate_series`).
    pub fn molecule(&self) -> Option<&MoleculeSeries> {
        if !cfg!(feature = "molecule") {
            return None;
        }
        match self {
            DataRenderType::Molecule(molecule) => Some(molecule),
            _ => None,
        }
    }
}

impl Config {
    /// The chart-level rules of molecule series (#560): a molecule is drawn
    /// in the box of a 3D panel, names its height column (`z_column`) and
    /// its coordinate columns, needs `Config.colorbar` for value colours,
    /// and its box axes are linear (a sphere's radius is a length in data
    /// units, which a logarithmic axis does not have).
    pub(crate) fn validate_molecule_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        // Without the `molecule` feature `validate_series` has refused every
        // molecule already (#620).
        if !cfg!(feature = "molecule") {
            return Ok(());
        }
        for item in series {
            let DataRenderType::Molecule(molecule) = &item.render_type else {
                continue;
            };
            molecule.validate_rule()?;
            let chart = self.series_chart(&item.series_id);
            if chart.view_3d().is_none() {
                return Err(crate::RuleKind::MoleculeNeedsView3d);
            }
            if item.x_column.is_empty() || item.y_column.is_empty() {
                return Err(crate::RuleKind::MoleculeCoordinateColumns);
            }
            if item.z_column.as_deref().is_none_or(str::is_empty) {
                return Err(crate::RuleKind::MoleculeWithoutZColumn);
            }
            let linear = |axis: &crate::config::AxisOptions| {
                matches!(axis.scale, crate::config::AxisScale::Linear)
            };
            if !(linear(&chart.bottom_x) && linear(&chart.left_y) && linear(&chart.right_y)) {
                return Err(crate::RuleKind::MoleculeAxisScale);
            }
            if matches!(molecule.resolved_style().color, MoleculeColor::Value)
                && chart.colorbar.is_none()
            {
                return Err(crate::RuleKind::MoleculeNeedsColorbar);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_variant_is_listed_once_in_order() {
        const REPRESENTATIONS: usize = 3;
        let position = |value: &MoleculeRepresentation| match value {
            MoleculeRepresentation::BallAndStick => 0,
            MoleculeRepresentation::Spacefill => 1,
            MoleculeRepresentation::Licorice => 2,
        };
        assert_eq!(MoleculeRepresentation::ALL.len(), REPRESENTATIONS);
        for (i, value) in MoleculeRepresentation::ALL.iter().enumerate() {
            assert_eq!(position(value), i);
        }
        const COLORS: usize = 5;
        let position = |value: &MoleculeColor| match value {
            MoleculeColor::Element => 0,
            MoleculeColor::Chain => 1,
            MoleculeColor::Residue => 2,
            MoleculeColor::Value => 3,
            MoleculeColor::Uniform(_) => 4,
        };
        assert_eq!(MoleculeColor::ALL.len(), COLORS);
        for (i, value) in MoleculeColor::ALL.iter().enumerate() {
            assert_eq!(position(value), i);
        }
    }

    #[test]
    fn a_molecule_names_what_it_reads() {
        assert_eq!(
            MoleculeSeries::new("").validate_rule(),
            Err(crate::RuleKind::MoleculeElements)
        );
        assert_eq!(
            MoleculeSeries::new("el")
                .with_bonds(Some(MoleculeBonds::new("a", "")))
                .validate_rule(),
            Err(crate::RuleKind::MoleculeBondColumns)
        );
        assert_eq!(
            MoleculeSeries::new("el")
                .with_radius(Some(String::new()))
                .validate_rule(),
            Err(crate::RuleKind::MoleculeColumnEmpty)
        );
        for color in [
            MoleculeColor::Chain,
            MoleculeColor::Residue,
            MoleculeColor::Value,
        ] {
            assert_eq!(
                MoleculeSeries::new("el")
                    .with_style(Some(MoleculeStyle::new().with_color(color)))
                    .validate_rule(),
                Err(crate::RuleKind::MoleculeColorColumn),
                "{color:?}"
            );
        }
        for style in [
            MoleculeStyle::new().with_atom_scale(0.0),
            MoleculeStyle::new().with_atom_scale(1.5),
            MoleculeStyle::new().with_bond_radius(f32::NAN),
            MoleculeStyle::new().with_gloss(2.0),
            MoleculeStyle::new().with_emphasis_brightness(-0.5),
        ] {
            assert_eq!(
                MoleculeSeries::new("el")
                    .with_style(Some(style))
                    .validate_rule(),
                Err(crate::RuleKind::MoleculeStyle)
            );
        }
        assert_eq!(
            MoleculeSeries::new("el")
                .with_chain(Some("ch".into()))
                .with_bonds(Some(
                    MoleculeBonds::new("a", "b").with_order(Some("o".into()))
                ))
                .with_style(Some(MoleculeStyle::new().with_color(MoleculeColor::Chain)))
                .validate_rule(),
            Ok(())
        );
    }

    #[test]
    fn the_columns_are_listed_in_a_fixed_order() {
        let m = MoleculeSeries::new("el")
            .with_radius(Some("r".into()))
            .with_value(Some("v".into()))
            .with_bonds(Some(
                MoleculeBonds::new("a", "b").with_order(Some("o".into())),
            ));
        let names: Vec<&str> = m.columns().map(String::as_str).collect();
        assert_eq!(names, ["el", "r", "v", "a", "b", "o"]);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_molecule_round_trips_with_absent_parts_omitted() {
        let bare = SeriesConfig::new(
            "m",
            "x",
            "y",
            DataRenderType::Molecule(MoleculeSeries::new("el")),
        )
        .with_z_column(Some("z".into()));
        let json = serde_json::to_string(&bare).unwrap();
        assert!(!json.contains("bonds") && !json.contains("style"), "{json}");
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, bare);

        let full = bare.clone().with_render_type(DataRenderType::Molecule(
            MoleculeSeries::new("el")
                .with_radius(Some("r".into()))
                .with_chain(Some("c".into()))
                .with_residue(Some("res".into()))
                .with_value(Some("v".into()))
                .with_bonds(Some(
                    MoleculeBonds::new("a", "b").with_order(Some("o".into())),
                ))
                .with_style(Some(
                    MoleculeStyle::new()
                        .with_representation(MoleculeRepresentation::Licorice)
                        .with_color(MoleculeColor::Uniform(Color::new(0.2, 0.4, 0.6, 1.0)))
                        .with_material(Material::Enamel),
                )),
        ));
        let json = serde_json::to_string(&full).unwrap();
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, full);
        // A partial style fills the rest from the default.
        let partial: MoleculeStyle =
            serde_json::from_str(r#"{"representation":"Spacefill"}"#).unwrap();
        assert_eq!(
            partial,
            MoleculeStyle::new().with_representation(MoleculeRepresentation::Spacefill)
        );
    }

    fn atoms(id: &str, bonds: Option<MoleculeBonds>) -> SeriesConfig {
        SeriesConfig::new(
            id,
            format!("{id}.x"),
            format!("{id}.y"),
            DataRenderType::Molecule(MoleculeSeries::new(format!("{id}.el")).with_bonds(bonds)),
        )
        .with_z_column(Some(format!("{id}.z")))
    }

    fn chart_3d() -> Config {
        let mut config = crate::defaults::config();
        config.set_view_3d(Some(crate::view3d::View3d::new()));
        config
    }

    #[test]
    fn a_molecule_is_drawn_on_linear_3d_axes_with_its_height() {
        let item = atoms("m", None);
        assert_eq!(
            crate::defaults::config().validate_molecule_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::MoleculeNeedsView3d)
        );
        let config = chart_3d();
        assert_eq!(
            config.validate_molecule_series(std::slice::from_ref(&item)),
            Ok(())
        );
        assert_eq!(config.drawn_z_column(&item), Some("m.z"));
        let flat = item.clone().with_z_column(None);
        assert_eq!(
            config.validate_molecule_series(&[flat]),
            Err(crate::RuleKind::MoleculeWithoutZColumn)
        );
        let mut log = chart_3d();
        log.right_y.scale = crate::config::AxisScale::Logarithmic;
        assert_eq!(
            log.validate_molecule_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::MoleculeAxisScale)
        );
        let mut by_value = item.clone();
        if let DataRenderType::Molecule(m) = &mut by_value.render_type {
            m.value = Some("m.v".into());
            m.style = Some(MoleculeStyle::new().with_color(MoleculeColor::Value));
        }
        assert_eq!(
            config.validate_molecule_series(std::slice::from_ref(&by_value)),
            Err(crate::RuleKind::MoleculeNeedsColorbar)
        );
        let mut with_bar = chart_3d();
        with_bar.colorbar = Some(crate::defaults::color_bar_options());
        assert_eq!(with_bar.validate_molecule_series(&[by_value]), Ok(()));
        // The table of chart rules runs it.
        assert!(crate::defaults::config().validate_series(&[item]).is_err());
    }

    #[test]
    fn step_selection_walks_atoms_and_bonds() {
        use crate::config::{DataSelectionsConfig, PickedDataRef};
        let list = [
            atoms("a", Some(MoleculeBonds::new("a.from", "a.to"))),
            atoms("b", None),
            atoms("c", Some(MoleculeBonds::new("c.from", "c.to"))),
        ];
        let len = |id: &str| match id {
            "a.from" => Some(6),
            "a.to" => Some(5),
            "c.from" | "c.to" => Some(2),
            _ => Some(10),
        };
        let mut config = chart_3d();
        config.picked_data =
            Some(
                DataSelectionsConfig::new().with_refs(vec![PickedDataRef::MoleculeBond {
                    source_id: None,
                    series_id: "a".into(),
                    bond_index: 3,
                }]),
            );
        let at = |config: &Config| config.picked_data.as_ref().unwrap().refs[0].clone();
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(true));
        assert!(matches!(
            at(&config),
            PickedDataRef::MoleculeBond { bond_index: 4, .. }
        ));
        // The shorter endpoint column bounds the bonds.
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(false));
        // The next molecule with bonds, past the one without.
        assert_eq!(config.step_selection(&list, 0, 1, len), Ok(true));
        assert!(matches!(
            at(&config),
            PickedDataRef::MoleculeBond { ref series_id, bond_index: 1, .. } if series_id == "c"
        ));
        // Atoms step as points.
        config.picked_data =
            Some(
                DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
                    source_id: None,
                    series_id: "b".into(),
                    point_index: 8,
                }]),
            );
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(true));
        assert!(matches!(
            at(&config),
            PickedDataRef::Point { point_index: 9, .. }
        ));
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(false));
    }
}

/// Without the `molecule` feature a molecule or a cartoon is refused by
/// name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "molecule")))]
#[test]
fn a_molecule_series_is_refused_without_the_feature() {
    let config = crate::defaults::config();
    for item in [
        SeriesConfig::molecule("m", "x", "y", "z", "elements"),
        SeriesConfig::cartoon("c", "x", "y", "z", "structure"),
    ] {
        let error = config
            .validate_series(std::slice::from_ref(&item))
            .unwrap_err();
        assert_eq!(error.series_id.as_deref(), Some(item.series_id.as_str()));
        assert_eq!(
            error.kind,
            crate::RuleKind::FeatureDisabled {
                feature: "molecule".into()
            }
        );
    }
}
