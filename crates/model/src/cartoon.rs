//! Cartoons on a 3D chart: [`DataRenderType::Cartoon`] (#562).
//!
//! A cartoon series draws the backbone trace of proteins and nucleic acids
//! in the box of a 3D chart (`Config.view_3d`): a smooth tube through coil,
//! helices as a flat ribbon or as cylinders, β-strands as flat arrows and
//! nucleic-acid backbones as a tube. It reads
//!
//! - `x_column`, `y_column` and `z_column`: the trace atom of each residue
//!   (Cα for an amino acid, P or C4′ for a nucleotide), one row per residue
//!   in chain order, in data units on `bottom_x`, `left_y` and `right_y`;
//! - [`CartoonSeries::structure`]: the secondary structure of each residue
//!   as a [`SecondaryStructure`] code;
//! - optionally [`CartoonSeries::chain`] (an integer chain id per residue:
//!   the trace never joins two residues of different chains),
//!   [`CartoonSeries::residue`] (an integer residue id the residue colour
//!   mode reads) and [`CartoonSeries::value`] (a value per residue mapped
//!   through `Config.colorbar`).
//!
//! The host computes every value the reader reads as data: the trace, the
//! secondary structure (from the file's HELIX and SHEET records, DSSP or
//! another tool), the chain and residue ids and the values. The renderer
//! never assigns secondary structure and never parses a file format. It
//! computes appearance only, in the vertex shader on every draw and never
//! stored: the spline through the trace, the frame of each cross-section
//! (from the local trace shape: the pleat normal on a strand, the curvature
//! normal on a helix), the tube, ribbon, cylinder and arrow, the colours
//! and shading, and the picked highlight.
//!
//! Nucleic-acid bases and ligands are drawn beside the cartoon by a
//! molecule series ([`crate::molecule`]).
//!
//! [`DataRenderType::Cartoon`]: crate::data_config::DataRenderType::Cartoon

use crate::color::Color;
use crate::config::Config;
use crate::data::ColumnId;
use crate::data_config::{DataRenderType, SeriesConfig};
use crate::material::Material;

/// The secondary structure of a residue, as its code in
/// [`CartoonSeries::structure`]. Any other value in the column draws as
/// [`Self::Coil`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SecondaryStructure {
    /// A loop or turn: a round tube (code 0).
    #[default]
    Coil,
    /// An α-helix (or any helix): a ribbon or a cylinder (code 1).
    Helix,
    /// A β-strand: a flat arrow, its head at the strand's last residue
    /// (code 2).
    Strand,
    /// A nucleotide of DNA or RNA: a round backbone tube (code 3).
    Nucleic,
}

impl SecondaryStructure {
    /// One value of every variant, in declaration order. Not a host API
    /// (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Coil, Self::Helix, Self::Strand, Self::Nucleic];

    /// The code the structure column holds for this structure.
    pub fn code(self) -> f64 {
        match self {
            Self::Coil => 0.0,
            Self::Helix => 1.0,
            Self::Strand => 2.0,
            Self::Nucleic => 3.0,
        }
    }

    /// The structure a column value draws as: [`Self::Coil`] for any value
    /// that is not one of the codes.
    pub fn from_code(code: f64) -> Self {
        match code {
            c if c == 1.0 => Self::Helix,
            c if c == 2.0 => Self::Strand,
            c if c == 3.0 => Self::Nucleic,
            _ => Self::Coil,
        }
    }
}

/// A residue trace drawn as a cartoon. See the
/// [module documentation](self).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct CartoonSeries {
    /// The [`SecondaryStructure`] code of each residue, one row per residue.
    pub structure: ColumnId,
    /// An integer chain id per residue: two consecutive residues of
    /// different chains are not joined. `None` (omitted from JSON) draws
    /// every residue in one chain.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub chain: Option<ColumnId>,
    /// An integer residue id per residue, read by [`CartoonColor::Residue`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub residue: Option<ColumnId>,
    /// A value per residue, mapped through `Config.colorbar` by
    /// [`CartoonColor::Value`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub value: Option<ColumnId>,
    /// The look; `None` (omitted from JSON) is [`CartoonStyle::new`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub style: Option<CartoonStyle>,
}

impl CartoonSeries {
    /// A cartoon whose residues have the secondary-structure codes in
    /// `structure`, in one chain, with the default look.
    pub fn new(structure: impl Into<ColumnId>) -> Self {
        Self {
            structure: structure.into(),
            chain: None,
            residue: None,
            value: None,
            style: None,
        }
    }

    /// Sets [`Self::structure`], for chained construction.
    pub fn with_structure(mut self, structure: ColumnId) -> Self {
        self.structure = structure;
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

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: Option<CartoonStyle>) -> Self {
        self.style = style;
        self
    }

    /// The look this series draws with: [`Self::style`] or the default.
    pub fn resolved_style(&self) -> std::borrow::Cow<'_, CartoonStyle> {
        match &self.style {
            Some(style) => std::borrow::Cow::Borrowed(style),
            None => std::borrow::Cow::Owned(CartoonStyle::new()),
        }
    }

    /// Every column the series names besides its coordinates, in a fixed
    /// order: the structure, then each optional per-residue column.
    pub fn columns(&self) -> impl Iterator<Item = &ColumnId> {
        std::iter::once(&self.structure)
            .chain(self.chain.iter())
            .chain(self.residue.iter())
            .chain(self.value.iter())
    }

    /// A cartoon's own rules:
    ///
    /// - it names its structure column, and each optional column it names
    ///   is not empty;
    /// - a colour mode that reads a column names it (`Chain`, `Residue`,
    ///   `Value`);
    /// - its style is in range.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if self.structure.is_empty() {
            return Err(crate::RuleKind::CartoonStructure);
        }
        let named = |column: &Option<ColumnId>| column.as_deref().is_none_or(|c| !c.is_empty());
        if !(named(&self.chain) && named(&self.residue) && named(&self.value)) {
            return Err(crate::RuleKind::CartoonColumnEmpty);
        }
        let style = self.resolved_style();
        match style.color {
            CartoonColor::Chain if self.chain.is_none() => {
                return Err(crate::RuleKind::CartoonColorColumn);
            }
            CartoonColor::Residue if self.residue.is_none() => {
                return Err(crate::RuleKind::CartoonColorColumn);
            }
            CartoonColor::Value if self.value.is_none() => {
                return Err(crate::RuleKind::CartoonColorColumn);
            }
            CartoonColor::Uniform(c) if ![c.r, c.g, c.b, c.a].iter().all(|v| v.is_finite()) => {
                return Err(crate::RuleKind::CartoonStyle);
            }
            _ => {}
        }
        style.validate_rule()
    }
}

/// How a helix is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CartoonHelix {
    /// A flat ribbon following the trace, its face turned out from the
    /// helix axis (the curvature normal).
    #[default]
    Ribbon,
    /// A cylinder along the helix axis.
    Cylinder,
}

impl CartoonHelix {
    /// One value of every variant, in declaration order. Not a host API
    /// (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Ribbon, Self::Cylinder];
}

/// What colours a residue's span of the cartoon.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CartoonColor {
    /// A colour per secondary structure: helices red, strands yellow, coil
    /// light grey, nucleic acids orange.
    #[default]
    Structure,
    /// A colour per chain id ([`CartoonSeries::chain`]).
    Chain,
    /// A colour per residue id ([`CartoonSeries::residue`]).
    Residue,
    /// The value column ([`CartoonSeries::value`]) through
    /// `Config.colorbar`.
    Value,
    /// One colour for every residue.
    Uniform(Color),
}

impl CartoonColor {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Structure,
        Self::Chain,
        Self::Residue,
        Self::Value,
        Self::Uniform(Color::BLACK),
    ];
}

/// The look of a cartoon series. Lengths are in data units on `bottom_x`
/// (ångström for coordinates in ångström).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "CartoonStyle::new")
)]
#[non_exhaustive]
pub struct CartoonStyle {
    /// A ribbon (the default) or a cylinder for helices.
    pub helix: CartoonHelix,
    /// What colours the residues; `Structure` by default.
    pub color: CartoonColor,
    /// The coil tube's radius, positive; 0.3 by default.
    pub tube_radius: f32,
    /// The full width of a helix ribbon and a strand, positive; 1.6 by
    /// default.
    pub ribbon_width: f32,
    /// The thickness of a helix ribbon and a strand, positive; 0.4 by
    /// default.
    pub ribbon_thickness: f32,
    /// The full width of a strand's arrowhead at its base, positive; 2.6 by
    /// default.
    pub arrow_width: f32,
    /// The radius of a helix cylinder, positive; 2.0 by default.
    pub cylinder_radius: f32,
    /// The nucleic-acid backbone tube's radius, positive; 0.8 by default.
    pub nucleic_radius: f32,
    /// The shading; `Ceramic` by default. `Flat` draws unlit.
    pub material: Material,
    /// The specular strength of a lit material, in `0..=1`.
    pub gloss: f32,
    /// The brightness the picked residue gains, in `0..=1`.
    pub emphasis_brightness: f32,
}

impl CartoonStyle {
    /// The documented default: helix ribbons, structure colours, a 0.3
    /// tube, 1.6 wide and 0.4 thick ribbons and strands, 2.6 wide
    /// arrowheads, 2.0 helix cylinders, a 0.8 nucleic tube, ceramic.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            helix: CartoonHelix::Ribbon,
            color: CartoonColor::Structure,
            tube_radius: 0.3,
            ribbon_width: 1.6,
            ribbon_thickness: 0.4,
            arrow_width: 2.6,
            cylinder_radius: 2.0,
            nucleic_radius: 0.8,
            material: Material::Ceramic,
            gloss: 0.5,
            emphasis_brightness: 0.25,
        }
    }

    /// Sets [`Self::helix`], for chained construction.
    pub fn with_helix(mut self, helix: CartoonHelix) -> Self {
        self.helix = helix;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: CartoonColor) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::tube_radius`], for chained construction.
    pub fn with_tube_radius(mut self, tube_radius: f32) -> Self {
        self.tube_radius = tube_radius;
        self
    }

    /// Sets [`Self::ribbon_width`], for chained construction.
    pub fn with_ribbon_width(mut self, ribbon_width: f32) -> Self {
        self.ribbon_width = ribbon_width;
        self
    }

    /// Sets [`Self::ribbon_thickness`], for chained construction.
    pub fn with_ribbon_thickness(mut self, ribbon_thickness: f32) -> Self {
        self.ribbon_thickness = ribbon_thickness;
        self
    }

    /// Sets [`Self::arrow_width`], for chained construction.
    pub fn with_arrow_width(mut self, arrow_width: f32) -> Self {
        self.arrow_width = arrow_width;
        self
    }

    /// Sets [`Self::cylinder_radius`], for chained construction.
    pub fn with_cylinder_radius(mut self, cylinder_radius: f32) -> Self {
        self.cylinder_radius = cylinder_radius;
        self
    }

    /// Sets [`Self::nucleic_radius`], for chained construction.
    pub fn with_nucleic_radius(mut self, nucleic_radius: f32) -> Self {
        self.nucleic_radius = nucleic_radius;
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
        let positive = |v: f32| v.is_finite() && v > 0.0;
        let ok = positive(self.tube_radius)
            && positive(self.ribbon_width)
            && positive(self.ribbon_thickness)
            && positive(self.arrow_width)
            && positive(self.cylinder_radius)
            && positive(self.nucleic_radius)
            && in_unit(self.gloss)
            && in_unit(self.emphasis_brightness);
        if ok {
            Ok(())
        } else {
            Err(crate::RuleKind::CartoonStyle)
        }
    }
}

impl DataRenderType {
    /// The cartoon this series draws, if it is one (#562).
    ///
    /// Without the `molecule` feature (#620) this is `None`: such a series
    /// is refused (`Config::validate_series`).
    pub fn cartoon(&self) -> Option<&CartoonSeries> {
        if !cfg!(feature = "molecule") {
            return None;
        }
        match self {
            DataRenderType::Cartoon(cartoon) => Some(cartoon),
            _ => None,
        }
    }
}

impl Config {
    /// The chart-level rules of cartoon series (#562): a cartoon is drawn
    /// in the box of a 3D panel, names its height column (`z_column`) and
    /// its coordinate columns, needs `Config.colorbar` for value colours,
    /// and its box axes are linear (a tube's radius is a length in data
    /// units, which a logarithmic axis does not have).
    pub(crate) fn validate_cartoon_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        // Without the `molecule` feature `validate_series` has refused every
        // cartoon already (#620).
        if !cfg!(feature = "molecule") {
            return Ok(());
        }
        for item in series {
            let DataRenderType::Cartoon(cartoon) = &item.render_type else {
                continue;
            };
            cartoon.validate_rule()?;
            let chart = self.series_chart(&item.series_id);
            if chart.view_3d().is_none() {
                return Err(crate::RuleKind::CartoonNeedsView3d);
            }
            if item.x_column.is_empty() || item.y_column.is_empty() {
                return Err(crate::RuleKind::CartoonCoordinateColumns);
            }
            if item.z_column.as_deref().is_none_or(str::is_empty) {
                return Err(crate::RuleKind::CartoonWithoutZColumn);
            }
            let linear = |axis: &crate::config::AxisOptions| {
                matches!(axis.scale, crate::config::AxisScale::Linear)
            };
            if !(linear(&chart.bottom_x) && linear(&chart.left_y) && linear(&chart.right_y)) {
                return Err(crate::RuleKind::CartoonAxisScale);
            }
            if matches!(cartoon.resolved_style().color, CartoonColor::Value)
                && chart.colorbar.is_none()
            {
                return Err(crate::RuleKind::CartoonNeedsColorbar);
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
        let position = |value: &SecondaryStructure| match value {
            SecondaryStructure::Coil => 0,
            SecondaryStructure::Helix => 1,
            SecondaryStructure::Strand => 2,
            SecondaryStructure::Nucleic => 3,
        };
        assert_eq!(SecondaryStructure::ALL.len(), 4);
        for (i, value) in SecondaryStructure::ALL.iter().enumerate() {
            assert_eq!(position(value), i);
            assert_eq!(value.code(), i as f64);
            assert_eq!(SecondaryStructure::from_code(value.code()), *value);
        }
        for other in [-1.0, 0.5, 4.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                SecondaryStructure::from_code(other),
                SecondaryStructure::Coil
            );
        }
        let position = |value: &CartoonHelix| match value {
            CartoonHelix::Ribbon => 0,
            CartoonHelix::Cylinder => 1,
        };
        assert_eq!(CartoonHelix::ALL.len(), 2);
        for (i, value) in CartoonHelix::ALL.iter().enumerate() {
            assert_eq!(position(value), i);
        }
        let position = |value: &CartoonColor| match value {
            CartoonColor::Structure => 0,
            CartoonColor::Chain => 1,
            CartoonColor::Residue => 2,
            CartoonColor::Value => 3,
            CartoonColor::Uniform(_) => 4,
        };
        assert_eq!(CartoonColor::ALL.len(), 5);
        for (i, value) in CartoonColor::ALL.iter().enumerate() {
            assert_eq!(position(value), i);
        }
    }

    #[test]
    fn a_cartoon_names_what_it_reads() {
        assert_eq!(
            CartoonSeries::new("").validate_rule(),
            Err(crate::RuleKind::CartoonStructure)
        );
        assert_eq!(
            CartoonSeries::new("ss")
                .with_chain(Some(String::new()))
                .validate_rule(),
            Err(crate::RuleKind::CartoonColumnEmpty)
        );
        for color in [
            CartoonColor::Chain,
            CartoonColor::Residue,
            CartoonColor::Value,
        ] {
            assert_eq!(
                CartoonSeries::new("ss")
                    .with_style(Some(CartoonStyle::new().with_color(color)))
                    .validate_rule(),
                Err(crate::RuleKind::CartoonColorColumn),
                "{color:?}"
            );
        }
        for style in [
            CartoonStyle::new().with_tube_radius(0.0),
            CartoonStyle::new().with_ribbon_width(-1.0),
            CartoonStyle::new().with_ribbon_thickness(f32::NAN),
            CartoonStyle::new().with_arrow_width(f32::INFINITY),
            CartoonStyle::new().with_cylinder_radius(0.0),
            CartoonStyle::new().with_nucleic_radius(0.0),
            CartoonStyle::new().with_gloss(2.0),
            CartoonStyle::new().with_emphasis_brightness(-0.5),
            CartoonStyle::new().with_color(CartoonColor::Uniform(Color::new(
                f32::NAN,
                0.0,
                0.0,
                1.0,
            ))),
        ] {
            assert_eq!(
                CartoonSeries::new("ss")
                    .with_style(Some(style))
                    .validate_rule(),
                Err(crate::RuleKind::CartoonStyle)
            );
        }
        assert_eq!(
            CartoonSeries::new("ss")
                .with_chain(Some("ch".into()))
                .with_style(Some(CartoonStyle::new().with_color(CartoonColor::Chain)))
                .validate_rule(),
            Ok(())
        );
    }

    #[test]
    fn the_columns_are_listed_in_a_fixed_order() {
        let c = CartoonSeries::new("ss")
            .with_chain(Some("c".into()))
            .with_value(Some("v".into()));
        let names: Vec<&str> = c.columns().map(String::as_str).collect();
        assert_eq!(names, ["ss", "c", "v"]);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_cartoon_round_trips_with_absent_parts_omitted() {
        let bare = SeriesConfig::new(
            "c",
            "x",
            "y",
            DataRenderType::Cartoon(CartoonSeries::new("ss")),
        )
        .with_z_column(Some("z".into()));
        let json = serde_json::to_string(&bare).unwrap();
        assert!(!json.contains("chain") && !json.contains("style"), "{json}");
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, bare);

        let full = bare.clone().with_render_type(DataRenderType::Cartoon(
            CartoonSeries::new("ss")
                .with_chain(Some("c".into()))
                .with_residue(Some("res".into()))
                .with_value(Some("v".into()))
                .with_style(Some(
                    CartoonStyle::new()
                        .with_helix(CartoonHelix::Cylinder)
                        .with_color(CartoonColor::Uniform(Color::new(0.2, 0.4, 0.6, 1.0)))
                        .with_tube_radius(0.5)
                        .with_material(Material::Enamel),
                )),
        ));
        let json = serde_json::to_string(&full).unwrap();
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, full);
        // A partial style fills the rest from the default.
        let partial: CartoonStyle = serde_json::from_str(r#"{"helix":"Cylinder"}"#).unwrap();
        assert_eq!(
            partial,
            CartoonStyle::new().with_helix(CartoonHelix::Cylinder)
        );
    }

    fn trace(id: &str) -> SeriesConfig {
        SeriesConfig::new(
            id,
            format!("{id}.x"),
            format!("{id}.y"),
            DataRenderType::Cartoon(CartoonSeries::new(format!("{id}.ss"))),
        )
        .with_z_column(Some(format!("{id}.z")))
    }

    fn chart_3d() -> Config {
        let mut config = crate::defaults::config();
        config.set_view_3d(Some(crate::view3d::View3d::new()));
        config
    }

    #[test]
    fn a_cartoon_is_drawn_on_linear_3d_axes_with_its_height() {
        let item = trace("c");
        assert_eq!(
            crate::defaults::config().validate_cartoon_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::CartoonNeedsView3d)
        );
        let config = chart_3d();
        assert_eq!(
            config.validate_cartoon_series(std::slice::from_ref(&item)),
            Ok(())
        );
        assert_eq!(config.drawn_z_column(&item), Some("c.z"));
        let flat = item.clone().with_z_column(None);
        assert_eq!(
            config.validate_cartoon_series(&[flat]),
            Err(crate::RuleKind::CartoonWithoutZColumn)
        );
        let mut log = chart_3d();
        log.bottom_x.scale = crate::config::AxisScale::Logarithmic;
        assert_eq!(
            log.validate_cartoon_series(std::slice::from_ref(&item)),
            Err(crate::RuleKind::CartoonAxisScale)
        );
        let mut by_value = item.clone();
        if let DataRenderType::Cartoon(c) = &mut by_value.render_type {
            c.value = Some("c.v".into());
            c.style = Some(CartoonStyle::new().with_color(CartoonColor::Value));
        }
        assert_eq!(
            config.validate_cartoon_series(std::slice::from_ref(&by_value)),
            Err(crate::RuleKind::CartoonNeedsColorbar)
        );
        let mut with_bar = chart_3d();
        with_bar.colorbar = Some(crate::defaults::color_bar_options());
        assert_eq!(with_bar.validate_cartoon_series(&[by_value]), Ok(()));
        // The table of chart rules runs it.
        assert!(crate::defaults::config().validate_series(&[item]).is_err());
    }

    #[test]
    fn step_selection_walks_residues() {
        use crate::config::{DataSelectionsConfig, PickedDataRef};
        let list = [trace("a"), trace("b")];
        let len = |id: &str| match id {
            "a.ss" => Some(4),
            _ => Some(10),
        };
        let mut config = chart_3d();
        config.picked_data =
            Some(
                DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
                    source_id: None,
                    series_id: "a".into(),
                    point_index: 2,
                }]),
            );
        let at = |config: &Config| config.picked_data.as_ref().unwrap().refs[0].clone();
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(true));
        assert!(matches!(
            at(&config),
            PickedDataRef::Point { point_index: 3, .. }
        ));
        // The shortest column bounds the residues.
        assert_eq!(config.step_selection(&list, 1, 0, len), Ok(false));
        assert_eq!(config.step_selection(&list, 0, 1, len), Ok(true));
        assert!(matches!(
            at(&config),
            PickedDataRef::Point { ref series_id, .. } if series_id == "b"
        ));
    }
}
