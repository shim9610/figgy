//! A karyotype of chromosome ideograms (#679): the cytogenetic bands of
//! each chromosome filled by stain, the chromosome outlines, and tracks of
//! calls (copy number, fusions) beside them.
//!
//! The host computes every shape (rule 1): each band, outline and call is
//! a polygon the host built from its band table, with the rounded ends and
//! the constriction at each centromere drawn in. The builder maps the stain
//! and call codes to colours, places the chromosomes along x and position
//! down y, and reads the y range from the band columns.

use std::sync::Arc;

use super::{BioChart, Class, INK, check, facts, finish};
use crate::config::Category;
use crate::{
    Chart, Color, ColumnId, DataRenderType, PolygonCategory, PolygonColor, PolygonOutline,
    PolygonSeries, Renderer, Result, SeriesConfig,
};

/// Polygons whose class code (`0..classes.len()`) picks their fill: the
/// host's x vertices as a ragged column (one group per polygon) and y
/// vertices as a column of the same length.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ClassPolygons {
    pub x: ColumnId,
    pub y: ColumnId,
    /// The class code of each polygon.
    pub class: ColumnId,
    pub classes: Vec<Class>,
}

impl ClassPolygons {
    pub fn new(
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
        class: impl Into<ColumnId>,
        classes: Vec<Class>,
    ) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            class: class.into(),
            classes,
        }
    }
}

/// The conventional colours of the cytoband stain classes, in the order of
/// the UCSC `gieStain` codes: gneg, gpos25, gpos50, gpos75, gpos100, acen,
/// gvar, stalk.
pub fn cytoband_stains() -> Vec<Class> {
    [
        ("gneg", [255, 255, 255]),
        ("gpos25", [200, 200, 200]),
        ("gpos50", [150, 150, 150]),
        ("gpos75", [100, 100, 100]),
        ("gpos100", [20, 20, 20]),
        ("acen", [200, 60, 60]),
        ("gvar", [170, 200, 230]),
        ("stalk", [120, 150, 200]),
    ]
    .into_iter()
    .map(|(name, [r, g, b])| Class::new(name, Color::from_rgb8(r, g, b)))
    .collect()
}

/// A karyotype: one ideogram per chromosome along a categorical x axis
/// (chromosome `k` at x = k), position down an inverted y axis.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Karyotype {
    /// The chromosome names, in karyotype order.
    pub chromosomes: Vec<String>,
    /// The bands, by stain ([`cytoband_stains`]).
    pub bands: ClassPolygons,
    /// The chromosome outlines (x ragged, y), drawn as lines over the
    /// bands.
    pub outlines: Option<(ColumnId, ColumnId)>,
    /// Calls beside the chromosomes, such as gains and losses.
    pub calls: Option<ClassPolygons>,
    /// The y axis title, naming the position unit ("Position (Mb)").
    pub position_title: String,
    pub title: String,
}

impl Default for Karyotype {
    fn default() -> Self {
        Self::new(Vec::new(), ClassPolygons::default())
    }
}

impl Karyotype {
    pub fn new(chromosomes: Vec<String>, bands: ClassPolygons) -> Self {
        Self {
            chromosomes,
            bands,
            outlines: None,
            calls: None,
            position_title: "Position (Mb)".into(),
            title: String::new(),
        }
    }

    pub fn with_outlines(mut self, outlines: Option<(ColumnId, ColumnId)>) -> Self {
        self.outlines = outlines;
        self
    }

    pub fn with_calls(mut self, calls: Option<ClassPolygons>) -> Self {
        self.calls = calls;
        self
    }

    pub fn with_position_title(mut self, title: impl Into<String>) -> Self {
        self.position_title = title.into();
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        check(r, [self.bands.class.as_str()])?;
        let mut top = facts(r, &self.bands.y)?.range.map_or(1.0, |(_, hi)| hi);
        if let Some((_, y)) = &self.outlines {
            top = top.max(facts(r, y)?.range.map_or(top, |(_, hi)| hi));
        }
        if let Some(calls) = &self.calls {
            check(r, [calls.class.as_str()])?;
            top = top.max(facts(r, &calls.y)?.range.map_or(top, |(_, hi)| hi));
        }
        let mut chart = Chart::sized(width, height)
            .with_title(&self.title)
            .with_x_title("Chromosome")
            .with_y_title(&self.position_title);
        chart.set_y_range(0.0, top * 1.02);
        {
            let config = chart.config_mut();
            config.legend.visible = false;
            config.grid.show_major_x = false;
            config.grid.show_major_y = false;
            config.grid.show_minor_y = false;
            config.left_y.inverted = true;
            let names: Arc<[Category]> = self
                .chromosomes
                .iter()
                .map(|c| Category::new(c.as_str(), c.as_str()))
                .collect();
            config.bottom_x.categories = Some(names);
        }
        let mut series = vec![classed("bands", &self.bands)];
        if let Some((x, y)) = &self.outlines {
            series.push(SeriesConfig::new(
                "chromosomes",
                x.as_str(),
                y.as_str(),
                DataRenderType::Polygons(
                    PolygonSeries::new(INK)
                        .with_fill_opacity(0.0)
                        .with_outline(Some(PolygonOutline::new(1.0))),
                ),
            ));
        }
        if let Some(calls) = &self.calls {
            series.push(classed("calls", calls));
        }
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// Polygons filled by their class.
pub(crate) fn classed(id: &str, polygons: &ClassPolygons) -> SeriesConfig {
    let categories: Arc<[PolygonCategory]> = polygons
        .classes
        .iter()
        .map(|c| PolygonCategory::new(c.label.as_str(), c.color))
        .collect();
    SeriesConfig::new(
        id,
        polygons.x.as_str(),
        polygons.y.as_str(),
        DataRenderType::Polygons(
            PolygonSeries::new(INK).with_color_by(PolygonColor::Category {
                column: polygons.class.clone(),
                categories,
            }),
        ),
    )
}
