//! One call per chart that is built from existing parts (#946), behind the
//! `bio` feature.
//!
//! Each builder takes the ids of columns the host has already registered
//! (`Renderer::add_column` and the other `ColumnSource` calls) and a few
//! options, and returns an ordinary [`Chart`] and its series. From there the
//! host draws, picks, edits, saves and exports the chart with the calls it
//! uses for any other chart; a builder adds no series kind, shader or
//! drawing path, so every interaction is that of the parts it uses.
//!
//! A builder writes configuration only (CLAUDE.md rules 1 and 2):
//!
//! - It computes no data. −log10 p, a gene's class, a Kaplan–Meier
//!   estimate, a density or the positions of named points are the host's,
//!   passed as columns or as [`NamedPoint`](crate::bio::NamedPoint)s.
//! - It reads no column values and keeps no reference to them. `build`
//!   borrows the renderer to check that each named column is registered and
//!   resident (a streamed source is refused with
//!   [`crate::RuleKind::StreamedBioChart`]), and to read the column's length
//!   and range, the scalar statistics the pool keeps, for the axis ranges.
//! - Nothing is copied: every value stays in the GPU column pool, once.
//!   Classes are drawn from one column set through a point style table and
//!   the host's class column, and two charts over the same data name the
//!   same columns.
//!
//! No count is capped: classes, rows, names and table lines are whatever
//! the host passes, and colour lists cycle.

use crate::{
    Anchor, Annotation, AnnotationAxis, AnnotationKind, AnnotationLineStyle, ArrowStyle, Chart,
    Color, FiggyError, LogicalColumn, NoteAlign, Renderer, Result, SeriesConfig, StreamStatistics,
};

#[cfg(feature = "field")]
mod cells;
#[cfg(all(feature = "genomic", feature = "ribbon", feature = "tracks"))]
mod circos;
mod clinical;
mod expression;
#[cfg(all(feature = "genomic", feature = "ribbon"))]
mod genome;
mod gwas;
#[cfg(feature = "field")]
mod hic;
#[cfg(feature = "polygon")]
mod karyotype;
#[cfg(all(feature = "tile_matrix", feature = "tracks"))]
mod matrix;
#[cfg(feature = "network")]
mod network;
#[cfg(all(feature = "hierarchy", feature = "tile_matrix", feature = "tracks"))]
mod phylo;
mod protein;
#[cfg(feature = "bar")]
mod sequence;
mod spectra;
#[cfg(all(feature = "genomic", feature = "ribbon"))]
mod synteny;
mod volcano;

#[cfg(all(feature = "field", feature = "polygon"))]
pub use cells::SpatialOmics;
#[cfg(feature = "field")]
pub use cells::{
    Arrowhead, ClassPoints, FluorescenceImage, GeneTrend, PseudotimeTrends, RgbImage, Trajectory,
};
#[cfg(all(feature = "genomic", feature = "ribbon", feature = "tracks"))]
pub use circos::{Circos, CircosRing, RingKind};
#[cfg(feature = "bar")]
pub use clinical::{ForestPlot, SwimmerEvent, SwimmerPlot};
pub use clinical::{ForestRow, KaplanMeier, KaplanMeierArm, SpiderGroup, SpiderPlot};
pub use expression::{Biplot, Embedding, EmbeddingColor, Ridge, RidgelinePlot, ScoreGroup};
#[cfg(all(feature = "genomic", feature = "ribbon"))]
pub use genome::{CoverageTrack, GeneModels, GenomeTracks, GenomicXy, Junctions};
#[cfg(feature = "genomic")]
pub use gwas::Manhattan;
pub use gwas::QqPlot;
#[cfg(feature = "field")]
pub use hic::HicMap;
#[cfg(feature = "polygon")]
pub use karyotype::{ClassPolygons, Karyotype, cytoband_stains};
#[cfg(all(feature = "tile_matrix", feature = "tracks", feature = "hierarchy"))]
pub use matrix::{ClusteredHeatmap, Clustering, SampleStrip};
#[cfg(all(feature = "tile_matrix", feature = "tracks"))]
pub use matrix::{
    DotPlot, MarginBars, Msa, Oncoprint, Residue, SizeKey, UpSet, alteration_glyphs, amino_acids,
};
#[cfg(feature = "network")]
pub use network::{EdgeGroup, PathwayNetwork};
#[cfg(all(feature = "hierarchy", feature = "tile_matrix", feature = "tracks"))]
pub use phylo::{Phylogeny, TipBars};
#[cfg(feature = "field")]
pub use protein::PaeMatrix;
#[cfg(feature = "molecule")]
pub use protein::PlddtStructure;
#[cfg(all(feature = "bar", feature = "sequence"))]
pub use sequence::SequenceLogo;
#[cfg(feature = "bar")]
pub use sequence::{LogoLetter, Sbs96};
pub use spectra::{DomainTrack, MirrorSpectrum, MutationLollipop, StemClass};
#[cfg(all(feature = "genomic", feature = "ribbon"))]
pub use synteny::{GenomeDotPlot, Intervals, LinearSynteny, LinkEnd, Links};
pub use volcano::{MaPlot, Volcano};

/// A chart and its series, as every builder returns them: pass them to
/// `ExportSource::chart`, `Renderer::register_chart` or any other call that
/// takes a chart's document.
pub type BioChart = (Chart, Vec<SeriesConfig>);

/// One class of a class column: the code `k` of the column draws in the
/// `k`-th class's colour, and the legend names it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Class {
    pub label: String,
    pub color: Color,
}

impl Class {
    pub fn new(label: impl Into<String>, color: Color) -> Self {
        Self {
            label: label.into(),
            color,
        }
    }
}

/// A point the host names, at its data coordinates: a gene on a volcano
/// plot, a loading's tip on a biplot. The builder places the name beside
/// it; which points to name is the host's choice.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NamedPoint {
    pub name: String,
    pub x: f64,
    pub y: f64,
}

impl NamedPoint {
    pub fn new(name: impl Into<String>, x: f64, y: f64) -> Self {
        Self {
            name: name.into(),
            x,
            y,
        }
    }
}

/// What a builder reads of a registered column: its length and the range of
/// its finite values (`None` when it has none).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Facts {
    pub(crate) len: u64,
    pub(crate) range: Option<(f64, f64)>,
}

/// The facts of column `id`: refused when it is not registered or is a
/// streamed source (rule 8).
pub(crate) fn facts(r: &Renderer, id: &str) -> Result<Facts> {
    match r.logical_column(id) {
        None => Err(FiggyError::UnknownColumn { id: id.to_string() }),
        Some(LogicalColumn::Streamed(_)) => Err(FiggyError::InvalidConfig {
            field: "bio",
            kind: crate::RuleKind::StreamedBioChart,
        }),
        Some(column) => Ok(Facts {
            len: column.len(),
            range: match column.statistics() {
                StreamStatistics::Known(Some(bounds)) => Some((bounds.min, bounds.max)),
                _ => None,
            },
        }),
    }
}

/// The union of the finite ranges of `ids`, each checked by [`facts`].
pub(crate) fn range_of<'a>(
    r: &Renderer,
    ids: impl IntoIterator<Item = &'a str>,
) -> Result<Option<(f64, f64)>> {
    let mut out: Option<(f64, f64)> = None;
    for id in ids {
        if let Some((lo, hi)) = facts(r, id)?.range {
            out = Some(out.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
    }
    Ok(out)
}

/// Checks that each of `ids` is a registered, resident column.
pub(crate) fn check<'a>(r: &Renderer, ids: impl IntoIterator<Item = &'a str>) -> Result<()> {
    for id in ids {
        facts(r, id)?;
    }
    Ok(())
}

/// `range` widened by `fraction` of its span on each side; a single value
/// gets ±0.5, no range `fallback`.
pub(crate) fn padded(range: Option<(f64, f64)>, fraction: f64, fallback: (f64, f64)) -> (f64, f64) {
    match range {
        Some((lo, hi)) if hi > lo => {
            let pad = (hi - lo) * fraction;
            (lo - pad, hi + pad)
        }
        Some((lo, _)) => (lo - 0.5, lo + 0.5),
        None => fallback,
    }
}

/// Fits the layout once and hands the chart over as a placed document
/// (`LayoutState::Fixed`): the builder chose the ranges and the place of
/// every part, so registering the chart or reading it back fits nothing
/// again, and the registered chart draws and picks what the export draws.
pub(crate) fn finish(chart: &mut Chart) {
    chart.fit_layout();
    chart.config_mut().layout_state = crate::LayoutState::Fixed;
}

/// A chart of `width` × `height` with its titles.
pub(crate) fn titled(width: u32, height: u32, title: &str, x: &str, y: &str) -> Chart {
    Chart::sized(width, height)
        .with_title(title)
        .with_x_title(x)
        .with_y_title(y)
}

/// A reference line across the plot, dashed when `dashed`.
pub(crate) fn reference(axis: AnnotationAxis, value: f64, dashed: bool) -> Annotation {
    let line = Annotation::reference_line(axis, value, Color::from_rgb8(90, 90, 90), 1.0);
    if dashed {
        line.with_line_style(crate::line::LineStylePreset::Dash)
    } else {
        line
    }
}

/// A straight line from `from` to `to` in data coordinates: an arrow
/// without a head.
pub(crate) fn segment(from: (f64, f64), to: (f64, f64), color: Color, width: f32) -> Annotation {
    Annotation::new(AnnotationKind::Arrow {
        from: Anchor::Data {
            x: from.0,
            y: from.1,
        },
        to: Anchor::Data { x: to.0, y: to.1 },
        style: ArrowStyle::new()
            .with_line(
                AnnotationLineStyle::new()
                    .with_color(color)
                    .with_width(width),
            )
            .with_head_length(0.0)
            .with_head_width(0.0),
        text: None,
    })
}

/// The ink of names and table text.
pub(crate) const INK: Color = Color::new(40.0 / 255.0, 40.0 / 255.0, 40.0 / 255.0, 1.0);

/// Names for `points`, each beside its point with a leader, on the side its
/// x lies on relative to `centre`; a name moves up until it clears the
/// names already placed on its side. `gap` is the vertical room one name
/// takes, `dx` how far a name sits from its point, in data units.
pub(crate) fn leader_names(
    points: &[NamedPoint],
    centre: f64,
    dx: f64,
    gap: f64,
) -> Vec<Annotation> {
    // Lowest first, so a name moves up past the ones below it. The order
    // is over indices: the host's points are not copied.
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&a, &b| points[a].y.total_cmp(&points[b].y));
    let mut placed: [Vec<f64>; 2] = Default::default();
    let mut out = Vec::with_capacity(points.len() * 2);
    for i in order {
        let point = &points[i];
        let side = usize::from(point.x >= centre);
        let mut y = point.y + gap;
        while placed[side].iter().any(|&other| (other - y).abs() < gap) {
            y += gap * 0.5;
        }
        placed[side].push(y);
        let at = Anchor::Data {
            x: point.x + if side == 1 { dx } else { -dx },
            y,
        };
        let align = if side == 1 {
            NoteAlign::Left
        } else {
            NoteAlign::Right
        };
        out.push(Annotation::text(at.clone(), &point.name, INK, 13.0).with_align(align));
        out.push(Annotation::new(AnnotationKind::Arrow {
            from: at,
            to: Anchor::Data {
                x: point.x,
                y: point.y,
            },
            style: ArrowStyle::new()
                .with_line(AnnotationLineStyle::new().with_color(INK).with_width(0.8))
                .with_head_length(0.0)
                .with_head_width(0.0),
            text: None,
        }));
    }
    out
}
