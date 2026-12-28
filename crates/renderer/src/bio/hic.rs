//! A Hi-C contact map (#663): the contact frequency of every pair of bins
//! of a region, as a square symmetric map or turned 45° with the distance
//! between the two bins up the y axis, as genome browsers show it.
//!
//! The host computes every value read as data: the contacts, already
//! normalized, at the resolution it picked. The builder colours the cells
//! through a logarithmic white-to-red scale; the turned view uploads
//! nothing more (`FieldProjection::Diagonal`).

use super::{BioChart, check, facts, finish, titled};
use crate::config::AxisScale;
use crate::data_config::{FieldProjection, MatrixRef};
use crate::format::{LabelFormat, PlainNumberFormat};
use crate::{Color, ColorMap, ColumnId, DataRenderType, Renderer, Result, SeriesConfig};

/// A Hi-C contact map over one region.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct HicMap {
    /// The bin centres, one per row and column of the matrix, in the unit
    /// the axis titles name.
    pub position: ColumnId,
    /// The matrix's columns, one per bin.
    pub matrix: MatrixRef,
    /// The colour scale's range of contacts (logarithmic); none: the
    /// largest contact and a thousandth of it.
    pub contacts: Option<(f64, f64)>,
    /// Turned 45° with the distance between bins up to this value along y;
    /// none draws the square map.
    pub distance: Option<f64>,
    /// The axis titles' unit ("Position (Mb)").
    pub position_title: String,
    pub title: String,
}

impl Default for HicMap {
    fn default() -> Self {
        Self::new("", MatrixRef::columns_are_x(Vec::<String>::new()))
    }
}

impl HicMap {
    pub fn new(position: impl Into<ColumnId>, matrix: MatrixRef) -> Self {
        Self {
            position: position.into(),
            matrix,
            contacts: None,
            distance: None,
            position_title: "Position (Mb)".into(),
            title: String::new(),
        }
    }

    pub fn with_contacts(mut self, contacts: Option<(f64, f64)>) -> Self {
        self.contacts = contacts;
        self
    }

    pub fn with_distance(mut self, distance: Option<f64>) -> Self {
        self.distance = distance;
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
        let position = facts(r, &self.position)?;
        check(r, self.matrix.columns.iter().map(String::as_str))?;
        let (lo, hi) = position.range.unwrap_or((0.0, 1.0));
        let half = if position.len > 1 {
            0.5 * (hi - lo) / (position.len - 1) as f64
        } else {
            0.5
        };
        let (low, high) = (lo - half, hi + half);
        let contacts = match self.contacts {
            Some(range) => range,
            None => {
                let mut top = 0.0f64;
                for column in self.matrix.columns.iter() {
                    if let Some((_, max)) = facts(r, column)?.range {
                        top = top.max(max);
                    }
                }
                let top = if top > 0.0 { top } else { 1.0 };
                (top / 1000.0, top)
            }
        };
        let y_title = match self.distance {
            Some(_) => self.position_title.replace("Position", "Distance"),
            None => self.position_title.clone(),
        };
        let mut chart = titled(width, height, &self.title, &self.position_title, &y_title);
        chart.set_x_range(low, high);
        match self.distance {
            Some(distance) => chart.set_y_range(0.0, distance),
            // Rows run down from the top, as in every contact map viewer.
            None => chart.set_y_range(low, high),
        }
        {
            let config = chart.config_mut();
            config.grid.show_major_x = false;
            config.grid.show_minor_x = false;
            config.grid.show_major_y = false;
            config.grid.show_minor_y = false;
            config.left_y.inverted = self.distance.is_none();
            config.legend.visible = false;
            let mut bar = crate::default::default_colorbar_options();
            bar.colormap = ColorMap::Custom {
                stops: vec![
                    Color::WHITE,
                    Color::from_rgb8(252, 187, 161),
                    Color::from_rgb8(239, 59, 44),
                    Color::from_rgb8(103, 0, 13),
                ],
            };
            bar.axis.scale = AxisScale::Logarithmic;
            bar.axis.min = contacts.0;
            bar.axis.max = contacts.1;
            bar.axis.major_spacing = 1.0;
            bar.axis.label_style.format = LabelFormat::Plain(PlainNumberFormat::AUTO);
            config.colorbar = Some(bar);
        }
        let mut chart = chart.with_colorbar_title("Contacts");
        let mut series = SeriesConfig::heatmap(
            "contacts",
            self.position.as_str(),
            self.position.as_str(),
            self.matrix.clone(),
        );
        if let (Some(_), DataRenderType::Field(field)) = (self.distance, &mut series.render_type) {
            field.projection = FieldProjection::Diagonal;
        }
        finish(&mut chart);
        Ok((chart, vec![series]))
    }
}
