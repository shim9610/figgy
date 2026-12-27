//! Stem charts with a panel below (#656, #657): a mutation lollipop plot
//! over a protein's domains, and an MS/MS spectrum over a mirrored library
//! spectrum.

use super::{BioChart, INK, NamedPoint, range_of};
use crate::config::{LegendCorner, TickVisibility};
use crate::data_config::{DataScatterStyleConfig, Stem, XySeries};
use crate::{
    Anchor, Annotation, CellRef, Chart, Color, ColumnId, DataRenderType, NoteAlign, Renderer,
    Result, ScatterShape, SeriesConfig, Subplot, SubplotTextScale,
};

/// One class of stems: its positions and heights, the host's, one series.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StemClass {
    pub label: String,
    pub color: Color,
    pub x: ColumnId,
    pub y: ColumnId,
}

impl StemClass {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            x: x.into(),
            y: y.into(),
        }
    }
}

/// The domains of a [`MutationLollipop`]'s protein as the host's columns:
/// one row per domain, its lane (0 for a single row of domains), first and
/// last residue; the names and colours are configuration, one per row.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DomainTrack {
    pub lane: ColumnId,
    pub start: ColumnId,
    pub end: ColumnId,
    pub names: Vec<String>,
    pub colors: Vec<Color>,
}

impl DomainTrack {
    pub fn new(
        lane: impl Into<ColumnId>,
        start: impl Into<ColumnId>,
        end: impl Into<ColumnId>,
        names: Vec<String>,
        colors: Vec<Color>,
    ) -> Self {
        Self {
            lane: lane.into(),
            start: start.into(),
            end: end.into(),
            names,
            colors,
        }
    }

    /// The range bar series of the domains, named inside their bars.
    #[cfg(feature = "bar")]
    fn series(&self) -> SeriesConfig {
        use crate::RangeBarSeries;
        use crate::data_config::{CategoryBarLabels, RangeColor};
        let mut bars = RangeBarSeries::new(Color::from_rgb8(86, 132, 196), self.start.as_str())
            .with_slot_width(Some(1.0));
        if !self.colors.is_empty() {
            bars = bars.with_color_by(RangeColor::ByRow {
                colors: self.colors.clone(),
            });
        }
        bars.labels.placement = CategoryBarLabels::InsideOrBeside;
        bars.labels.text = self.names.clone();
        bars.labels.contrast_ink = Some([Color::from_rgb8(30, 30, 30), Color::WHITE]);
        SeriesConfig::new(
            "domains",
            self.lane.as_str(),
            self.end.as_str(),
            DataRenderType::RangeBars(bars),
        )
    }
}

/// The stem series of `classes`, ids `{prefix}.{k}`: stems in `stem` (the
/// class colour when `None`), `head` px markers in the class colour.
fn stems(
    prefix: &str,
    classes: &[StemClass],
    stem: Option<Color>,
    head: f32,
    legend: bool,
) -> Vec<SeriesConfig> {
    classes
        .iter()
        .enumerate()
        .map(|(k, c)| {
            let series = SeriesConfig::new(
                format!("{prefix}.{k}"),
                c.x.as_str(),
                c.y.as_str(),
                DataRenderType::Xy(
                    XySeries::scatter(
                        DataScatterStyleConfig::new()
                            .with_point_color(c.color)
                            .with_point_shape(ScatterShape::CircleFilled)
                            .with_point_size(head),
                    )
                    .with_stem(Some(
                        Stem::new()
                            .with_color(stem.unwrap_or(c.color))
                            .with_width(if stem.is_some() { 1.0 } else { 1.6 }),
                    )),
                ),
            );
            if legend {
                series.label(&c.label)
            } else {
                series
            }
        })
        .collect()
}

/// Names centred over their points, a little above.
fn names_over(names: &[NamedPoint], lift: f64) -> Vec<Annotation> {
    names
        .iter()
        .map(|n| {
            Annotation::text(
                Anchor::Data {
                    x: n.x,
                    y: n.y + lift,
                },
                &n.name,
                INK,
                12.0,
            )
            .with_align(NoteAlign::Center)
        })
        .collect()
}

/// A lower panel's config: no legend, grid or y labels, x linked to the
/// main panel's.
fn lower_panel(width: u32, top: u32, height: u32, x_title: &str) -> Chart {
    let mut panel = Chart::placed(0, top, width, height).with_x_title(x_title);
    let config = panel.config_mut();
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_minor_x = false;
    panel
}

/// A mutation lollipop plot: mutated samples per residue as stems with a
/// head, one series per mutation class, the host's hotspots named, over a
/// track of the protein's domains that follows the same residue axis.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MutationLollipop {
    pub classes: Vec<StemClass>,
    /// The protein's length in residues.
    pub length: f64,
    #[cfg_attr(feature = "serde", serde(default))]
    pub domains: Option<DomainTrack>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub names: Vec<NamedPoint>,
}

impl MutationLollipop {
    pub fn new(classes: Vec<StemClass>, length: f64) -> Self {
        Self {
            classes,
            length,
            domains: None,
            names: Vec::new(),
        }
    }

    pub fn with_domains(mut self, domains: Option<DomainTrack>) -> Self {
        self.domains = domains;
        self
    }

    pub fn with_names(mut self, names: Vec<NamedPoint>) -> Self {
        self.names = names;
        self
    }

    /// `width` × `height` in all; with domains the stems take the top
    /// 80 % and the domain track the rest.
    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        // The protein's residues, and any stem the host places past them.
        let (x_lo, x_hi) = range_of(r, self.classes.iter().map(|c| c.x.as_str()))?
            .map_or((0.0, self.length), |(lo, hi)| {
                (lo.min(0.0), hi.max(self.length))
            });
        // The domains, also one that runs past the declared length.
        let (x_lo, x_hi) = match &self.domains {
            Some(d) => range_of(r, [d.start.as_str(), d.end.as_str()])?
                .map_or((x_lo, x_hi), |(lo, hi)| (x_lo.min(lo), x_hi.max(hi))),
            None => (x_lo, x_hi),
        };
        let top = range_of(r, self.classes.iter().map(|c| c.y.as_str()))?.map_or(1.0, |(_, hi)| hi);
        let y_max = (top * 1.18).ceil().max(1.0);
        let main_height = if self.domains.is_some() {
            height * 4 / 5
        } else {
            height
        };
        let mut chart = Chart::placed(0, 0, width, main_height)
            .with_title("Mutations across the protein")
            .with_y_title("Mutated samples")
            .with_x_title(if self.domains.is_some() {
                ""
            } else {
                "Residue"
            });
        chart.set_x_range(x_lo, x_hi);
        chart.set_y_range(0.0, y_max);
        {
            let config = chart.config_mut();
            config.grid.show_major_x = false;
            config.grid.show_minor_x = false;
            if self.domains.is_some() {
                // The track below carries the residue numbers.
                config.bottom_x.label_style.visible = false;
            }
            config.annotations.items = names_over(&self.names, y_max * 0.035);
        }
        let mut series = stems(
            "class",
            &self.classes,
            Some(Color::from_rgb8(160, 160, 160)),
            7.0,
            true,
        );
        let mut chart = chart.with_legend_from(&series);
        chart.config_mut().legend.corner = LegendCorner::TopRight;
        if let Some(domains) = &self.domains {
            super::check(r, [domains.start.as_str(), domains.end.as_str()])?;
            // Every lane the host uses, half a lane of room on each side.
            let (low, high) = super::facts(r, &domains.lane)?.range.unwrap_or((0.0, 0.0));
            series.push(Self::domain_series(domains)?);
            let mut track = lower_panel(width, main_height, height - main_height, "Residue");
            track.set_x_range(x_lo, x_hi);
            track.set_y_range(low - 0.6, high + 0.6);
            {
                let config = track.config_mut();
                config.grid.show_major_y = false;
                config.grid.show_minor_y = false;
                config.left_y.label_style.visible = false;
                config.left_y.tick = TickVisibility::None;
                config.left_y.line_visible = false;
                config.right_y.tick = TickVisibility::None;
                #[cfg(feature = "bar")]
                config.set_bar_groups(Some(
                    crate::data_config::BarGroups::new()
                        .with_direction(crate::data_config::CategoryBarDirection::Horizontal)
                        .with_group_width(0.7)
                        .with_bar_gap(0.0),
                ));
            }
            let mut subplot = Subplot::new(track.config().clone(), &["domains"]);
            subplot.link_x = Some(CellRef::Parent);
            // The panel's text reads at the main panel's sizes.
            subplot.text_scale = SubplotTextScale::Fixed;
            chart.config_mut().subplots.push(subplot);
        }
        super::finish(&mut chart);
        Ok((chart, series))
    }

    #[cfg(feature = "bar")]
    fn domain_series(domains: &DomainTrack) -> Result<SeriesConfig> {
        Ok(domains.series())
    }

    #[cfg(not(feature = "bar"))]
    fn domain_series(_: &DomainTrack) -> Result<SeriesConfig> {
        Err(crate::FiggyError::InvalidConfig {
            field: "domains",
            kind: crate::RuleKind::FeatureDisabled {
                feature: "bar".into(),
            },
        })
    }
}

/// An annotated MS/MS spectrum: the measured peaks as head-less stems, one
/// series per ion class (b, y, unmatched), matched peaks named, over a
/// library spectrum that hangs down from the shared zero line in a panel
/// whose intensity axis is inverted. Intensities are the host's (percent
/// of the base peak, say).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MirrorSpectrum {
    pub measured: Vec<StemClass>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub library: Vec<StemClass>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub names: Vec<NamedPoint>,
}

impl MirrorSpectrum {
    pub fn new(measured: Vec<StemClass>) -> Self {
        Self {
            measured,
            library: Vec::new(),
            names: Vec::new(),
        }
    }

    pub fn with_library(mut self, library: Vec<StemClass>) -> Self {
        self.library = library;
        self
    }

    pub fn with_names(mut self, names: Vec<NamedPoint>) -> Self {
        self.names = names;
        self
    }

    /// `width` × `height` in all; with a library the measured spectrum takes
    /// the top 56 %.
    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let all_x = self
            .measured
            .iter()
            .chain(&self.library)
            .map(|c| c.x.as_str());
        let (x_lo, x_hi) = super::padded(range_of(r, all_x)?, 0.03, (0.0, 1.0));
        let top =
            range_of(r, self.measured.iter().map(|c| c.y.as_str()))?.map_or(1.0, |(_, hi)| hi);
        let mirrored = !self.library.is_empty();
        let main_height = if mirrored { height * 14 / 25 } else { height };
        let mut chart = Chart::placed(0, 0, width, main_height)
            .with_title("MS/MS spectrum")
            .with_y_title("Measured")
            .with_x_title(if mirrored { "" } else { "m/z" });
        chart.set_x_range(x_lo, x_hi);
        chart.set_y_range(0.0, top * 1.25);
        {
            let config = chart.config_mut();
            config.grid.show_major_x = false;
            config.grid.show_minor_x = false;
            if mirrored {
                // The mirror below carries the m/z numbers.
                config.bottom_x.label_style.visible = false;
            }
            config.annotations.items = names_over(&self.names, top * 0.03);
        }
        let mut series = stems("measured", &self.measured, None, 0.0, true);
        let mut chart = chart.with_legend_from(&series);
        chart.config_mut().legend.corner = LegendCorner::TopRight;
        if mirrored {
            let low =
                range_of(r, self.library.iter().map(|c| c.y.as_str()))?.map_or(1.0, |(_, hi)| hi);
            let mut mirror = lower_panel(width, main_height, height - main_height, "m/z")
                .with_y_title("Library");
            mirror.config_mut().left_y.inverted = true;
            mirror.set_x_range(x_lo, x_hi);
            mirror.set_y_range(0.0, low * 1.1);
            let library = stems("library", &self.library, None, 0.0, false);
            let mut subplot = Subplot::new(mirror.config().clone(), &[])
                .with_series(library.iter().map(|s| s.series_id.clone()).collect());
            subplot.link_x = Some(CellRef::Parent);
            // The panel's text reads at the main panel's sizes.
            subplot.text_scale = SubplotTextScale::Fixed;
            chart.config_mut().subplots.push(subplot);
            series.extend(library);
        }
        super::finish(&mut chart);
        Ok((chart, series))
    }
}
