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

/// The font size of a named point's name.
const NAME_SIZE: f32 = 13.0;

/// Name `points` of the fitted `chart` in two columns along the plot's
/// left and right edges, each name joined to its point by a leader: a point
/// left of `centre` (in x) is named in the left column, the others in the
/// right one. The columns start at the plot's top, the right one below a
/// legend in the top-right corner, one name per line from the highest
/// point down, and two names whose leaders would cross trade lines, so no
/// two leaders on a side cross. The names are anchored to the plot (ratio
/// anchors), so they stay at its edges, and the leaders end on the points
/// (data anchors). Their places are read from the chart's plot and ranges,
/// so this runs after the chart's layout is fitted.
///
/// Appearance only (rule 1): the host chose the points and their
/// positions; this chooses where their names are drawn.
pub(crate) fn name_points(chart: &mut Chart, points: &[NamedPoint], centre: f64) {
    if points.is_empty() {
        return;
    }
    let config = chart.config();
    let Ok(plot) = config.data_area() else {
        return;
    };
    let measure = crate::CpuTextMeasure::for_style(&config.draw_style);
    let (w, h) = (plot.width as f32, plot.height as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (x_axis, y_axis) = (&config.bottom_x, &config.left_y);
    // The point's place in the plot, as ratios from its top-left corner.
    let ratio = |p: &NamedPoint| -> (f32, f32) {
        let fx = (p.x - x_axis.min) / (x_axis.max - x_axis.min);
        let fy = (p.y - y_axis.min) / (y_axis.max - y_axis.min);
        (fx as f32, 1.0 - fy as f32)
    };
    const PAD: f32 = 6.0;
    const LEADER_GAP: f32 = 3.0;
    let line = (NAME_SIZE * 1.45).ceil();
    let legend_bottom = (config.legend.visible
        && config.legend.corner == crate::config::LegendCorner::TopRight)
        .then(|| {
            use crate::SelectionGeometry as _;
            crate::LegendElement.bounds(config, &measure)
        })
        .flatten()
        .map_or(0.0, |b| (b.y + b.height - plot.y as f32).max(0.0));
    let widths: Vec<f32> = points
        .iter()
        .map(|p| {
            use crate::text::MeasureText as _;
            measure
                .measure_rich(&crate::text::RichText::plain(&p.name, INK, NAME_SIZE, ""))
                .width
        })
        .collect();
    let mut notes = Vec::with_capacity(points.len() * 2);
    for right in [false, true] {
        // This side's points, highest first; the order is over indices, so
        // the host's points are not copied.
        let mut side: Vec<usize> = (0..points.len())
            .filter(|&i| (points[i].x >= centre) == right)
            .collect();
        side.sort_by(|&a, &b| ratio(&points[a]).1.total_cmp(&ratio(&points[b]).1));
        let top = PAD + if right { legend_bottom } else { 0.0 };
        // Line k of this side, in pixels from the plot's top.
        let line_y = |k: usize| top + line * (k as f32 + 0.5);
        // Where name `i` on line `k` starts its leader, in plot pixels.
        let leader_start = |i: usize, k: usize| -> (f32, f32) {
            let reach = PAD + widths[i] + LEADER_GAP;
            (if right { w - reach } else { reach }, line_y(k))
        };
        let point_px = |i: usize| {
            let (fx, fy) = ratio(&points[i]);
            (fx * w, fy * h)
        };
        // Line of each name, by position in `side`; trade crossing pairs.
        let mut lines: Vec<usize> = (0..side.len()).collect();
        let pairs = side.len() * side.len();
        for _ in 0..=pairs {
            let mut traded = false;
            for a in 0..side.len() {
                for b in a + 1..side.len() {
                    let (ia, ib) = (side[a], side[b]);
                    if segments_cross(
                        leader_start(ia, lines[a]),
                        point_px(ia),
                        leader_start(ib, lines[b]),
                        point_px(ib),
                    ) {
                        lines.swap(a, b);
                        traded = true;
                    }
                }
            }
            if !traded {
                break;
            }
        }
        for (slot, &i) in side.iter().enumerate() {
            let k = lines[slot];
            let y = line_y(k) / h;
            let (x, align) = if right {
                (1.0 - PAD / w, NoteAlign::Right)
            } else {
                (PAD / w, NoteAlign::Left)
            };
            notes.push(
                Annotation::text(Anchor::Ratio { x, y }, &points[i].name, INK, NAME_SIZE)
                    .with_align(align),
            );
            let (sx, _) = leader_start(i, k);
            notes.push(Annotation::new(AnnotationKind::Arrow {
                from: Anchor::Ratio { x: sx / w, y },
                to: Anchor::Data {
                    x: points[i].x,
                    y: points[i].y,
                },
                style: ArrowStyle::new()
                    .with_line(AnnotationLineStyle::new().with_color(INK).with_width(0.8))
                    .with_head_length(0.0)
                    .with_head_width(0.0),
                text: None,
            }));
        }
    }
    chart.config_mut().annotations.items.extend(notes);
}

/// Whether the segments `a0`–`a1` and `b0`–`b1` cross at a point inside
/// both.
fn segments_cross(a0: (f32, f32), a1: (f32, f32), b0: (f32, f32), b1: (f32, f32)) -> bool {
    let side = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (d1, d2) = (side(b0, b1, a0), side(b0, b1, a1));
    let (d3, d4) = (side(a0, a1, b0), side(a0, a1, b1));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}
