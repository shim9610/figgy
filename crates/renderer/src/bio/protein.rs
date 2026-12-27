//! A structure prediction's confidence (#667): the predicted aligned error
//! matrix and the structure coloured by pLDDT.

#[cfg(any(feature = "field", feature = "molecule"))]
use super::{BioChart, facts, titled};
#[cfg(any(feature = "field", feature = "molecule"))]
use crate::{Color, ColorMap, ColumnId, Renderer, Result};

/// A colourbar over `0..max`, ticked every `spacing`, in `map`.
#[cfg(any(feature = "field", feature = "molecule"))]
fn colorbar(
    chart: crate::Chart,
    map: ColorMap,
    max: f64,
    spacing: f64,
    title: &str,
) -> crate::Chart {
    let mut chart = chart;
    let mut bar = crate::default::default_colorbar_options();
    bar.colormap = map;
    bar.axis.min = 0.0;
    bar.axis.max = max;
    bar.axis.major_spacing = spacing;
    chart.config_mut().colorbar = Some(bar);
    chart.with_colorbar_title(title)
}

/// A predicted aligned error (PAE) matrix: the expected error in Å at
/// residue `j` (y) when the prediction is aligned on residue `i` (x), as a
/// heatmap from dark green (confident) to white.
///
/// The host registers one coordinate column of the residue numbers and the
/// matrix as columns ([`crate::data_config::MatrixRef`]), as for any
/// heatmap; a pick answers the cell `(i, j)`.
#[cfg(feature = "field")]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PaeMatrix {
    /// The residue numbers, one per row and column of the matrix.
    pub residue: ColumnId,
    /// The matrix's columns.
    pub matrix: crate::data_config::MatrixRef,
    /// The colourbar's top, in Å (30 by default).
    #[cfg_attr(feature = "serde", serde(default = "pae_max"))]
    pub max_error: f64,
}

#[cfg(feature = "field")]
fn pae_max() -> f64 {
    30.0
}

#[cfg(feature = "field")]
impl PaeMatrix {
    pub fn new(residue: impl Into<ColumnId>, matrix: crate::data_config::MatrixRef) -> Self {
        Self {
            residue: residue.into(),
            matrix,
            max_error: pae_max(),
        }
    }

    pub fn with_max_error(mut self, max_error: f64) -> Self {
        self.max_error = max_error;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let residue = facts(r, &self.residue)?;
        super::check(r, self.matrix.columns.iter().map(String::as_str))?;
        let (lo, hi) = residue.range.unwrap_or((1.0, residue.len.max(1) as f64));
        let mut chart = titled(
            width,
            height,
            "Predicted aligned error",
            "Aligned residue",
            "Scored residue",
        );
        chart.set_x_range(lo - 0.5, hi + 0.5);
        chart.set_y_range(lo - 0.5, hi + 0.5);
        chart.config_mut().legend.visible = false;
        let rgb = Color::from_rgb8;
        let mut chart = colorbar(
            chart,
            ColorMap::Custom {
                stops: vec![
                    rgb(0, 68, 27),
                    rgb(65, 171, 93),
                    rgb(199, 233, 192),
                    Color::WHITE,
                ],
            },
            self.max_error,
            5.0,
            "Expected error (Å)",
        );
        let series = vec![crate::SeriesConfig::heatmap(
            "pae",
            self.residue.as_str(),
            self.residue.as_str(),
            self.matrix.clone(),
        )];
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

/// The confidence bands of a structure prediction over pLDDT 0–100: below
/// 50 orange, 50–70 yellow, 70–90 light blue, above 90 dark blue.
#[cfg(feature = "molecule")]
fn plddt_bands() -> ColorMap {
    let stops = (0..21)
        .map(|k| match k * 5 {
            v if v < 50 => Color::from_rgb8(255, 125, 69),
            v if v < 70 => Color::from_rgb8(255, 219, 19),
            v if v < 90 => Color::from_rgb8(101, 203, 243),
            _ => Color::from_rgb8(0, 83, 214),
        })
        .collect();
    ColorMap::Custom { stops }
}

/// A predicted structure as a cartoon (Cα trace and secondary structure)
/// coloured by its pLDDT in the four confidence bands, on a 3D chart whose
/// box follows the trace's extent. A row set (`Renderer::upsert_row_set`)
/// named in `highlight` stands out, as the residues a PAE selection names.
#[cfg(feature = "molecule")]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlddtStructure {
    pub x: ColumnId,
    pub y: ColumnId,
    pub z: ColumnId,
    /// The secondary structure code per residue (`CartoonSeries`).
    pub structure: ColumnId,
    /// pLDDT per residue, 0–100.
    pub plddt: ColumnId,
    /// A row set of residues to highlight.
    #[cfg_attr(feature = "serde", serde(default))]
    pub highlight: Option<String>,
}

#[cfg(feature = "molecule")]
impl PlddtStructure {
    pub fn new(
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
        z: impl Into<ColumnId>,
        structure: impl Into<ColumnId>,
        plddt: impl Into<ColumnId>,
    ) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            z: z.into(),
            structure: structure.into(),
            plddt: plddt.into(),
            highlight: None,
        }
    }

    pub fn with_highlight(mut self, row_set: Option<String>) -> Self {
        self.highlight = row_set;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        use crate::view3d::{AmbientOcclusion, DepthCue, Outline3d};
        use crate::{CartoonColor, CartoonSeries, CartoonStyle, DataRenderType, Material, View3d};
        let extent = [
            facts(r, &self.x)?.range,
            facts(r, &self.y)?.range,
            facts(r, &self.z)?.range,
        ];
        super::check(r, [self.structure.as_str(), self.plddt.as_str()])?;
        let mut chart = titled(
            width,
            height,
            "Structure, coloured by pLDDT",
            "x (Å)",
            "y (Å)",
        );
        let config = chart.config_mut();
        config.legend.visible = false;
        let mut spans = [0.0; 3];
        for (k, axis) in [
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ]
        .into_iter()
        .enumerate()
        {
            let (lo, hi) = extent[k].unwrap_or((0.0, 1.0));
            axis.min = (lo - 3.0).floor();
            axis.max = (hi + 3.0).ceil();
            spans[k] = axis.max - axis.min;
        }
        config.right_y.title_option = config.bottom_x.title_option.clone();
        config.right_y.label_style = config.bottom_x.label_style.clone();
        config.right_y.title_option.text = crate::text::RichText::plain(
            "z (Å)",
            config.bottom_x.title_option.text.color,
            config.bottom_x.title_option.text.font_size,
            "",
        );
        let largest = spans
            .iter()
            .copied()
            .fold(0.0, f64::max)
            .max(f64::MIN_POSITIVE);
        config.set_view_3d(Some(
            View3d::new()
                .with_azimuth_degrees(30.0)
                .with_elevation_degrees(16.0)
                .with_box_aspect(Some(spans.map(|s| s / largest)))
                .with_depth_cue(Some(DepthCue::new()))
                .with_outline(Some(Outline3d::new()))
                .with_ambient_occlusion(Some(AmbientOcclusion::new())),
        ));
        let mut chart = colorbar(chart, plddt_bands(), 100.0, 10.0, "pLDDT");
        let series = vec![
            crate::SeriesConfig::cartoon(
                "structure",
                self.x.as_str(),
                self.y.as_str(),
                self.z.as_str(),
                self.structure.as_str(),
            )
            .with_render_type(DataRenderType::Cartoon(
                CartoonSeries::new(self.structure.as_str())
                    .with_value(Some(self.plddt.clone()))
                    .with_style(Some(
                        CartoonStyle::new()
                            .with_color(CartoonColor::Value)
                            .with_material(Material::Matte)
                            .with_gloss(0.15)
                            .with_emphasis_brightness(0.45),
                    )),
            ))
            .with_highlight_rows(self.highlight.clone()),
        ];
        super::finish(&mut chart);
        Ok((chart, series))
    }
}
