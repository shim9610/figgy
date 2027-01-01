//! The radial frame's layout: its sectors, and the one placement of each of
//! its decorations (the title, the plot area and every slice label with its
//! leader line), [`emit_decoration`], which the label raster draws with and
//! the frame's `HitMap<RadialChart>` answers hits, selection boxes and drag
//! containment from.
use super::*;
use crate::data_render::MaterialGpu;
use crate::decoration::scaled_rich_text;
use crate::decoration_render::CanvasSink;
use crate::raster::Canvas;
use crate::sketch::DecoStroker;
use crate::text_render::{FontPolicy, font_line_metrics, measure_plain_text, measure_rich_text};
use model::internal::sink::{DrawnPart, Parts, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use model::layout::{NudgeReject, NudgeResult, RectF};
use model::resize::{Resizable, ResizeHandle};
use model::select::{Selectable, SelectionGeometry};
use model::{Color, DecorationElement, DecorationId, Draggable, HitMap, MeasureText, TextExtents};
use std::f32::consts::TAU;

pub(super) struct Layout {
    pub sectors: Vec<Sector>,
    pub groups: [[f32; 4]; 2],
    pub holes: [f32; 2],
    pub annotations: Vec<u8>,
    pub decorations: HitMap<RadialChart>,
    pub targets: Vec<RadialTarget>,
    /// Anchor space for the annotation layer: the plot area with no value
    /// axes, so only ratio anchors can be placed on a radial chart.
    pub space: model::annotation::PixelSpace,
}
/// The radial layout's text measure: a text measured at the frame's scale
/// and expressed in logical pixels, as the label raster draws it.
struct FrameMeasure {
    scale: f32,
}
impl MeasureText for FrameMeasure {
    fn measure_rich(&self, rt: &model::text::RichText) -> TextExtents {
        let m = measure_rich_text(&scaled_rich_text(rt, self.scale), FontPolicy::Standard);
        TextExtents {
            width: m.width / self.scale,
            ascent: m.ascent / self.scale,
            descent: m.descent / self.scale,
        }
    }
    fn font_line(&self, family: &str, size: f32) -> TextExtents {
        let m = font_line_metrics(family, size * self.scale, FontPolicy::Standard);
        TextExtents {
            width: 0.0,
            ascent: m.ascent / self.scale,
            descent: m.descent / self.scale,
        }
    }
}
/// The share of the layout's fixed reserves a canvas of logical `size`
/// keeps (#904): all of them from 160 logical pixels in each dimension
/// (the layout every release drew), and in proportion to the smaller
/// dimension below that, so a small pie keeps its proportions.
fn reserve_share(size: (u32, u32)) -> f32 {
    (size.0.min(size.1) as f32 / 160.0).min(1.0)
}
/// The height of the radial title band: the room a default title needs
/// above the circles (70 logical pixels), grown for a taller title, or the
/// plain 24 pixel margin without a title; the fixed parts take `share`
/// of themselves ([`reserve_share`]).
fn title_band(title: &model::config::ChartTitleOptions, measure: &FrameMeasure, share: f32) -> f32 {
    if !title.visible || title.text.segments.is_empty() {
        return 24. * share;
    }
    let m = measure.measure_rich(&title.text);
    let baseline = (42. * share).max(m.ascent + 12. * share);
    (70. * share).max(baseline + m.descent + 20. * share)
}
fn width(c: &RadialChart, text: &str, size: f32) -> f32 {
    measure_plain_text(
        text,
        &c.font_family,
        size,
        false,
        false,
        FontPolicy::Standard,
    )
    .width
}
/// The drawn lines of a slice's label: its SSOT text split at its line
/// breaks. The layout draws these strings and formats nothing.
fn text_lines(slice: &RadialSlice) -> std::str::Split<'_, char> {
    slice.text.as_deref().unwrap_or_default().split('\n')
}
fn projected(s: &Sector, angle: f32, r: f32) -> (f32, f32) {
    let mid = s.arc[0] + s.arc[1] * 0.5;
    let cs = s.arc[2].cos();
    let sn = s.arc[2].sin();
    (
        s.geometry[0] + s.geometry[2] * (r * angle.cos() + s.detail[0] * mid.cos()),
        s.geometry[1]
            + s.geometry[2] * ((r * angle.sin() + s.detail[0] * mid.sin()) * cs - s.arc[3] * sn),
    )
}

/// The frame a radial chart is laid out in, in logical pixels: the canvas,
/// the title band at its top, the automatic plot area below it and the
/// plot area the chart resolves from it.
#[derive(Clone, Copy)]
struct Frame {
    canvas: RectF,
    scale: f32,
    band: f32,
    automatic: RectF,
    area: RectF,
    /// The share of the fixed reserves the canvas keeps ([`reserve_share`]).
    share: f32,
}
fn frame(chart: &RadialChart, size: (u32, u32), scale: f32) -> crate::Result<Frame> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let share = reserve_share(size);
    let band = title_band(&chart.resolved_title(), &FrameMeasure { scale }, share);
    let edge = 24.0 * share;
    let bottom = h - edge;
    let automatic = RectF {
        x: edge,
        y: band,
        width: w - 2.0 * edge,
        height: bottom - band,
    };
    // Below 160 (#904) the automatic plot area may be smaller than the
    // 80 x 60 a plot area the host places must keep: it is drawn as it
    // is, and the circle's smallest radius decides whether it fits. A
    // placed plot area resolves as on every canvas.
    let area = match chart.decorations.data_area {
        None if share < 1.0 => automatic,
        _ => chart
            .decorations
            .resolve_data_area(automatic)
            .map_err(RadialError::Invalid)?,
    };
    Ok(Frame {
        canvas: RectF {
            x: 0.,
            y: 0.,
            width: w,
            height: h,
        },
        scale,
        band,
        automatic,
        area,
        share,
    })
}

/// Where a node's label is drawn: its own placement, except that on a
/// sunburst only the outermost ring has outside labels; an inner ring's
/// `Outside` draws inside its band (#140).
pub(super) fn placement(
    chart: &RadialChart,
    target: RadialTarget,
    slice: &RadialSlice,
) -> RadialLabels {
    let own = slice.labels.unwrap_or(chart.labels);
    if own == RadialLabels::Outside && chart.is_sunburst() && target.group + 1 < chart.group_count()
    {
        RadialLabels::Inside
    } else {
        own
    }
}

/// Where one circle of the chart sits: its nodes, shape, start angle and
/// total, and its centre and radius in logical pixels. Group 0 is the main
/// circle, group 1 the detail circle of a split; on a sunburst (#140) group
/// `k` is ring `k` of the one circle, its band between `hole` and 1 of
/// `radius`.
struct Circle<'a> {
    chart: &'a RadialChart,
    group: usize,
    /// The nodes of a plain circle; a sunburst ring reads its nodes through
    /// the chart's ring walk.
    slices: Option<&'a [RadialSlice]>,
    start: f32,
    center: [f32; 2],
    /// The outer radius of this circle's band, logical pixels.
    radius: f32,
    /// The inner radius of the band as a fraction of `radius`.
    hole: f32,
    max_explode: f32,
    /// The ring whose inside labels move outside when too small to read,
    /// and, per ring, the labels that did (#357): on the outermost ring (or
    /// a pie or donut) always, on an inner sunburst ring only with
    /// `InnerLabelFallback::Outside`.
    eligible: usize,
    demoted: Demoted,
}

/// Per ring and node, whether its inside label moved outside (#357). Sized
/// by the approved sunburst limits (`MAX_SUNBURST_DEPTH` rings of
/// `MAX_RADIAL_SLICES` nodes).
type Demoted = [[bool; MAX_RADIAL_SLICES]; model::radial::MAX_SUNBURST_DEPTH];

/// The outside labels of one side of a circle, at most every node of every
/// ring: each one's leader anchor, ring and node.
type SideLabels = (
    [((f32, f32), usize, usize); MAX_RADIAL_SLICES * model::radial::MAX_SUNBURST_DEPTH],
    usize,
);

/// Whether `demoted` moves node `index` of ring `group` outside.
fn is_demoted(demoted: &Demoted, group: usize, index: usize) -> bool {
    demoted
        .get(group)
        .and_then(|ring| ring.get(index))
        .copied()
        .unwrap_or(false)
}
impl<'a> Circle<'a> {
    fn len(&self) -> usize {
        match self.slices {
            Some(slices) => slices.len(),
            None => self.chart.group_len(self.group),
        }
    }
    fn node(&self, index: usize) -> Option<&'a RadialSlice> {
        match self.slices {
            Some(slices) => slices.get(index),
            None => self.chart.slice(RadialTarget {
                group: self.group,
                index,
            }),
        }
    }
    /// The angles of node `index`: both ends from the same cumulative sum
    /// (`RadialChart::node_span`), so no f32 wedge increments accumulate
    /// and the last node leaves no rounding hole.
    fn span(&self, index: usize) -> Option<(f32, f32)> {
        let (a, b) = self.chart.node_span(RadialTarget {
            group: self.group,
            index,
        })?;
        Some((self.start + a as f32 * TAU, self.start + b as f32 * TAU))
    }
    /// The label placement of node `index`: its own ([`placement`]), or
    /// `Outside` for an inside label too small to read that moved outside
    /// (#357).
    fn placement(&self, index: usize, slice: &RadialSlice) -> RadialLabels {
        if is_demoted(&self.demoted, self.group, index) {
            return RadialLabels::Outside;
        }
        placement(
            self.chart,
            RadialTarget {
                group: self.group,
                index,
            },
            slice,
        )
    }
}
fn circle<'a>(chart: &'a RadialChart, f: &Frame, g: usize) -> crate::Result<Circle<'a>> {
    let (area, share) = (f.area, f.share);
    let sunburst = chart.is_sunburst();
    if g >= chart.group_count() {
        return Err(RadialError::Invalid(if sunburst {
            crate::RuleKind::SunburstRing
        } else {
            crate::RuleKind::RadialNoDetail
        })
        .into());
    }
    let (slices, kind, start) = match (sunburst, g, &chart.split) {
        (true, _, _) => (
            None,
            chart.kind,
            chart.start_angle_degrees.rem_euclid(360.0).to_radians(),
        ),
        (false, 0, _) => (
            Some(chart.slices.as_slice()),
            chart.kind,
            chart.start_angle_degrees.rem_euclid(360.0).to_radians(),
        ),
        (false, _, Some(split)) => (
            Some(split.children.as_slice()),
            split.kind,
            -std::f32::consts::FRAC_PI_2,
        ),
        (false, _, None) => {
            return Err(RadialError::Invalid(crate::RuleKind::RadialNoDetail).into());
        }
    };
    let (top, bottom) = (area.y, area.y + area.height);
    let (left, right) = if chart.split.is_none() {
        (area.x, area.x + area.width)
    } else if g == 0 {
        let gap = 48. * share;
        (area.x, area.x + (area.width + gap) * 0.6 - gap)
    } else {
        let gap = 48. * share;
        (area.x + (area.width + gap) * 0.6, area.x + area.width)
    };
    // The nodes the circle's geometry is measured over: a plain circle's
    // slices, or every node of a sunburst (its rings share one centre and
    // one outer radius) with its effective label placement.
    let nodes = || {
        let plain = slices.map(|slices| {
            slices.iter().enumerate().map(move |(index, s)| {
                let target = RadialTarget { group: g, index };
                (s, target, placement(chart, target, s))
            })
        });
        let tree = slices.is_none().then(|| {
            (0..chart.group_count()).flat_map(move |group| {
                (0..chart.group_len(group)).filter_map(move |index| {
                    let target = RadialTarget { group, index };
                    let s = chart.slice(target)?;
                    Some((s, target, placement(chart, target, s)))
                })
            })
        });
        plain
            .into_iter()
            .flatten()
            .chain(tree.into_iter().flatten())
    };
    let max_explode = nodes()
        .filter(|(s, _, _)| s.value > 0.0)
        .map(|(s, _, _)| s.explode)
        .fold(0.0, f32::max);
    let sn = chart.style.tilt_degrees.to_radians().sin();
    // Reserve the maximum lift even at rest: interaction must not resize the chart.
    let max_lift = nodes()
        .map(|(s, _, _)| s.style.as_ref().unwrap_or(&chart.style).hover_lift)
        .fold(0.0, f32::max);
    let max_depth = nodes()
        .map(|(s, _, _)| s.style.as_ref().unwrap_or(&chart.style).depth)
        .fold(chart.style.depth, f32::max);
    let shadow_margin = if nodes().any(|(s, _, _)| s.style.as_ref().unwrap_or(&chart.style).shadow)
    {
        0.55
    } else {
        0.25
    };
    let extent = nodes()
        .filter(|(s, _, _)| s.value > 0.0)
        .map(|(s, _, _)| {
            let style = s.style.as_ref().unwrap_or(&chart.style);
            let tilt = style.tilt_degrees.to_radians();
            2.0 * tilt.cos() * (1.0 + max_explode)
                + (max_depth + max_lift) * tilt.sin()
                + shadow_margin
        })
        .fold(0.0, f32::max);
    // The ring whose inside labels may move outside (#357): the outermost
    // ring of a sunburst, whose leaders reach the rim, or the circle itself.
    let eligible = if sunburst {
        chart.group_count().saturating_sub(1)
    } else {
        g
    };
    // The outer radius of the whole circle for the inside labels that
    // `demoted` moves outside: the outside labels need a margin beside it.
    // The second value says whether the margin the labels need was cut.
    let full_radius = |demoted: &Demoted| -> (f32, bool) {
        let effective = |target: RadialTarget, p: RadialLabels| {
            if is_demoted(demoted, target.group, target.index) {
                RadialLabels::Outside
            } else {
                p
            }
        };
        // The automatic area already reserves 24 logical pixels at both
        // outer edges (and either side of the split). Keep the original
        // default geometry while leaving room for all eight resize handles.
        let mut margin = 0.0;
        if nodes().any(|(_, t, p)| effective(t, p) == RadialLabels::Outside) {
            let max_label = nodes()
                .filter(|(s, t, p)| {
                    s.value > 0.0 && s.visible && effective(*t, *p) == RadialLabels::Outside
                })
                .flat_map(|(s, _, _)| text_lines(s))
                .map(|line| width(chart, line, chart.font_size))
                .fold(0.0, f32::max);
            margin = max_label + 12.0;
        }
        // Labels cannot consume the entire chart. Keep the existing geometry
        // when it fits, and cap their reserved margin on a crowded canvas.
        let wanted = margin;
        margin = margin.min(((right - left) * 0.5 - 40.0 * share * (1.0 + max_explode)).max(0.));
        let radius = ((right - left - 2.0 * margin) / (2.0 * (1.0 + max_explode)))
            .min((bottom - top) / extent);
        let radius = if !sunburst && g == 1 {
            radius * 0.76
        } else {
            radius
        };
        (radius, margin < wanted)
    };
    // An inside label of the eligible ring that would be drawn below the
    // readable minimum moves outside with a leader (#357); the outside
    // labels' margin shrinks the circle, so the test runs again until no
    // more labels move. Each pass moves at least one label or stops.
    let mut demoted: Demoted = [[false; MAX_RADIAL_SLICES]; model::radial::MAX_SUNBURST_DEPTH];
    // The smallest radius a circle is drawn at (#904: in proportion below
    // 160).
    let smallest = 32.0 * share;
    let (mut radius, mut cut) = full_radius(&demoted);
    let eligible_start = if sunburst || g == 0 {
        chart.start_angle_degrees.rem_euclid(360.0).to_radians()
    } else {
        start
    };
    // The rings whose small labels move outside: the eligible one, and on
    // a sunburst that asks for it every inner ring too.
    let pull_inner =
        sunburst && chart.inner_label_fallback == model::radial::InnerLabelFallback::Outside;
    let rings = if pull_inner {
        0..chart.group_count()
    } else {
        eligible..eligible + 1
    };
    loop {
        let mut moved = demoted;
        for ring in rings.clone().take(model::radial::MAX_SUNBURST_DEPTH) {
            let (band_inner, band_outer) = if sunburst {
                ring_band(kind.inner_radius(), ring, chart.group_count())
            } else {
                (kind.inner_radius(), 1.0)
            };
            for index in 0..chart.group_len(ring).min(MAX_RADIAL_SLICES) {
                let target = RadialTarget { group: ring, index };
                let Some(slice) = (match slices {
                    Some(slices) if ring == g => slices.get(index),
                    _ => chart.slice(target),
                }) else {
                    continue;
                };
                // An inner ring's `Outside` draws inside its band (#140),
                // so its effective placement is the one tested.
                if moved[ring][index]
                    || slice.value <= 0.0
                    || !slice.visible
                    || placement(chart, target, slice) != RadialLabels::Inside
                {
                    continue;
                }
                let Some((from, to)) = chart.node_span(target) else {
                    continue;
                };
                let tilt = slice
                    .style
                    .as_ref()
                    .unwrap_or(&chart.style)
                    .tilt_degrees
                    .to_radians();
                let outer = radius * band_outer;
                let hole = band_inner / band_outer;
                let band = Band {
                    outer,
                    inner: outer * hole,
                    centre: outer * ((hole + 1.0) * 0.5).max(0.6),
                    start: eligible_start + from as f32 * TAU,
                    span: (to - from) as f32 * TAU,
                    tilt,
                };
                if !label_fits(chart, slice, band, 1.0) {
                    moved[ring][index] = true;
                }
            }
        }
        if moved == demoted {
            break;
        }
        let (shrunk, shrunk_cut) = full_radius(&moved);
        // Moving labels outside never makes the chart too small to draw.
        // An inside label that stays draws smaller, as on every canvas;
        // below 160 it also stays where moving it outside would cut it
        // (#904).
        if shrunk < smallest || (share < 1.0 && shrunk_cut) {
            break;
        }
        demoted = moved;
        radius = shrunk;
        cut = shrunk_cut;
    }
    if radius < smallest {
        let outside = nodes().any(|(s, t, p)| {
            s.value > 0.0
                && s.visible
                && (p == RadialLabels::Outside || is_demoted(&demoted, t.group, t.index))
        });
        return Err(RadialError::Invalid(if share < 1.0 && outside {
            crate::RuleKind::RadialLabelsNoRoom
        } else {
            crate::RuleKind::RadialDataAreaTooSmall
        })
        .into());
    }
    // Below 160 a label is never cut: the canvas must hold the labels'
    // margin beside the circle (#904). At 160 and above the layout stays
    // as every release drew it.
    if share < 1.0 && cut {
        return Err(RadialError::Invalid(crate::RuleKind::RadialLabelsNoRoom).into());
    }
    let center = [
        (left + right) * 0.5,
        (top + bottom) * 0.5 + chart.style.depth * sn * radius * 0.5,
    ];
    // A sunburst's rings split the band between the hole and the rim into
    // equal depths: ring `k` of `d` runs from `h + (1 - h) k / d` to
    // `h + (1 - h) (k + 1) / d` of the radius (`ring_band`).
    let (radius, hole) = if sunburst {
        let (inner, outer) = ring_band(kind.inner_radius(), g, chart.group_count());
        (radius * outer, inner / outer)
    } else {
        (radius, kind.inner_radius())
    };
    Ok(Circle {
        chart,
        group: g,
        slices,
        start,
        center,
        radius,
        hole,
        max_explode,
        eligible,
        demoted,
    })
}

/// The band of ring `ring` of `depth` rings between the hole `hole` and the
/// rim, as fractions of the circle's radius: `(inner, outer)`.
fn ring_band(hole: f32, ring: usize, depth: usize) -> (f32, f32) {
    let step = (1.0 - hole) / depth.max(1) as f32;
    (hole + step * ring as f32, hole + step * (ring + 1) as f32)
}

/// The sector of slice `index` of circle `g`, in physical pixels, or `None`
/// for a slice without a value. Both of its angles come from the same
/// cumulative sum, so no f32 wedge increments accumulate and the last slice
/// leaves no rounding hole.
fn sector(
    chart: &RadialChart,
    c: &Circle<'_>,
    g: usize,
    index: usize,
    scale: f32,
) -> Option<Sector> {
    let slice = c.node(index)?;
    // A slice without a value, or a hidden one (#832), keeps its angle and
    // has no sector: nothing is drawn, picked or labelled there.
    if slice.value == 0.0 || !slice.visible {
        return None;
    }
    let (a, b) = c.span(index)?;
    let style = slice.style.as_ref().unwrap_or(&chart.style);
    let target = RadialTarget { group: g, index };
    let amount = chart.interaction.amount(target);
    let radius_px = c.radius * scale;
    let tilt = style.tilt_degrees.to_radians();
    let vertical_lift = style.hover_lift * amount;
    // How far the lifted top face moves up the screen, in physical pixels.
    // Computed once here; the inside labels, the shader's moving inside
    // glyphs and their hit regions all read it from `effects[3]`.
    let label_lift = vertical_lift * tilt.sin() * radius_px;
    let [pattern, pattern_color] = crate::data_render::fill_pattern_lanes(style.pattern.as_ref());
    Some(Sector {
        pattern,
        pattern_color,
        geometry: [c.center[0] * scale, c.center[1] * scale, radius_px, c.hole],
        arc: [a, b - a, tilt, style.depth],
        color: [slice.color.r, slice.color.g, slice.color.b, 1.0],
        material: MaterialGpu::pack(
            style.material,
            style.roughness,
            style.texture_strength,
            style.texture_scale,
            style.gloss,
            // Two rings' same-index nodes do not share grain; a plain
            // circle's seeds are unchanged (group 0).
            (g * 97 + index) as f32 * 13.17,
            style.texture_angle_degrees.rem_euclid(360.0).to_radians(),
            amount * style.hover_brightness,
        ),
        rounding: [style.inner_corner, style.outer_corner, vertical_lift, 0.0],
        outline: [
            if style.outline.rim { 1.0 } else { 0.0 },
            if style.outline.separators { 1.0 } else { 0.0 },
            if style.outline.emphasis { amount } else { 0.0 },
            style.outline.width * scale,
        ],
        outline_color: [
            style.outline.color.r,
            style.outline.color.g,
            style.outline.color.b,
            style.outline.color.a,
        ],
        light: [
            style.light[0],
            style.light[1],
            style.light[2],
            if style.shadow { 1.0 } else { 0.0 },
        ],
        effects: [
            // Output pixels per logical pixel: the material reads the
            // radius in logical pixels (#790).
            scale,
            0.0,
            if c.placement(index, slice) == RadialLabels::Inside
                && !raster_moves_inside_labels(chart)
            {
                1.0
            } else {
                0.0
            },
            label_lift,
        ],
        detail: [
            slice.explode,
            style.gap_degrees.to_radians().min((b - a) * 0.2),
            style.bevel,
            0.0,
        ],
    })
}

/// One line of plain label text, `size` logical pixels high, with its
/// baseline origin at `(x, y)`, measured once at the frame's scale.
#[allow(clippy::too_many_arguments)]
fn plain_line(
    sink: &mut dyn Sink,
    family: &str,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
    scale: f32,
) {
    plain_line_turned(sink, family, text, x, y, size, color, scale, None);
}

/// [`plain_line`] turned by `rotation` (degrees about a centre, logical
/// pixels), the rotation every sink and hit test reads from the placed
/// text.
#[allow(clippy::too_many_arguments)]
fn plain_line_turned(
    sink: &mut dyn Sink,
    family: &str,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
    scale: f32,
    rotation: Option<(f32, (f32, f32))>,
) {
    if text.is_empty() || color.a == 0. {
        return;
    }
    let m = measure_plain_text(
        text,
        family,
        size * scale,
        false,
        false,
        FontPolicy::Standard,
    );
    sink.text(
        Slot::Above,
        &PlacedText {
            text: TextRef::Plain {
                text,
                family,
                size,
                color,
            },
            origin: (x, y),
            extents: TextExtents {
                width: m.width / scale,
                ascent: m.ascent / scale,
                descent: m.descent / scale,
            },
            rotation,
            outline: None,
        },
    );
}

/// The luminance the inside-label ink is chosen by.
fn ink_luminance(r: f32, g: f32, b: f32) -> f32 {
    r * 0.2126 + g * 0.7152 + b * 0.0722
}

/// The ink of an inside label without a colour of its own, on a slice of
/// colour `slice`: white on a dark slice, the chart's `label_color` on a
/// light one. A light `label_color` (a chart on a dark background) would
/// not stand off a light slice, which takes black instead.
fn inside_label_ink(slice: [f32; 4], label_color: crate::Color) -> crate::Color {
    if ink_luminance(slice[0], slice[1], slice[2]) < 0.5 {
        crate::Color::WHITE
    } else if ink_luminance(label_color.r, label_color.g, label_color.b) >= 0.5 {
        crate::Color::BLACK
    } else {
        label_color
    }
}

/// The scale (at most 1) that fits an inside label's horizontal box,
/// `width` by `height` physical pixels, on the face of sector `s` with its
/// centre at radius `at` (a fraction of the sector's outer radius), along
/// the sector's bisector (#357).
///
/// The box is measured in the sector's own frame: on the face (the top
/// view, the screen height divided by the tilt's cosine) its extent along
/// the bisector is `width |cos θ| + height |sin θ|` and across it
/// `width |sin θ| + height |cos θ|`, for the bisector's angle θ. The
/// extent along the bisector stays within the band's thickness and above
/// the inner radius, the extent across it within the arc through its
/// centre, all with a 5 % allowance, and the box's outer corners within
/// the outer radius. A label at the top or bottom of a thin ring
/// runs along the ring and keeps its size; one at its side runs across the
/// band and is held to its thickness.
#[cfg(test)]
fn inside_fit(s: &Sector, at: f32, width: f32, height: f32) -> f32 {
    inside_fit_at(s, at, s.arc[0] + s.arc[1] * 0.5, width, height)
}

/// [`inside_fit`] for a label centred at `angle` within the sector's arc
/// instead of on its bisector (#357): the box is held along and across the
/// radius through `angle`, and the arc from `angle` to the nearer edge holds
/// half its width across. At the bisector it is [`inside_fit`].
#[cfg(test)]
fn inside_fit_at(s: &Sector, at: f32, angle: f32, width: f32, height: f32) -> f32 {
    let outer = s.geometry[2];
    let band = Band {
        outer,
        inner: outer * s.geometry[3],
        centre: outer * at,
        start: s.arc[0],
        span: s.arc[1],
        tilt: s.arc[2],
    };
    band.fit(angle, width, height)
}

/// The face an inside label is fitted to: a band between two radii over
/// an arc, in one unit of length (logical or physical pixels) and radians.
#[derive(Clone, Copy)]
struct Band {
    outer: f32,
    inner: f32,
    /// The radius the label's centre sits on.
    centre: f32,
    start: f32,
    span: f32,
    tilt: f32,
}

impl Band {
    /// The scale at which a `width` × `height` horizontal box centred at
    /// `angle` fits the band ([`inside_fit_at`]), at most 1.
    fn fit(&self, angle: f32, width: f32, height: f32) -> f32 {
        let (outer, inner, centre) = (self.outer, self.inner, self.centre);
        let height = height / self.tilt.cos().max(0.05);
        let (c, n) = (angle.cos().abs(), angle.sin().abs());
        // Half extents along and across the radius, at full size.
        let along = (width * c + height * n).max(1.0) * 0.5;
        let across = (width * n + height * c).max(1.0) * 0.5;
        let slack = 1.05;
        let mut fit = ((outer - inner) * slack / (2.0 * along)).min(1.0);
        // The inner edge stays outside the hole or the ring inside.
        fit = fit.min((centre - inner).max(0.0) * slack / along);
        // The arc from the box's centre to the nearer edge holds half its
        // width across the radius.
        let to_edge = (angle - self.start)
            .min(self.start + self.span - angle)
            .max(0.0);
        fit = fit.min(to_edge * centre * slack / across);
        // The outer corners stay inside the rim:
        // `(centre + k along)² + (k across)² <= outer²`.
        let a = along * along + across * across;
        let b = 2.0 * centre * along;
        let c0 = centre * centre - outer * outer * slack * slack;
        if c0 < 0.0 {
            fit = fit.min((-b + (b * b - 4.0 * a * c0).sqrt()) / (2.0 * a));
        }
        fit.max(0.0)
    }

    /// [`inside_anchor`] on this band: the angle, the fit, and whether the
    /// label is drawn upright (rotated a quarter turn).
    fn anchor(&self, width: f32, height: f32) -> (f32, f32, bool) {
        let best_of = |w: f32, h: f32| {
            let mid = self.start + self.span * 0.5;
            let mut best = (mid, self.fit(mid, w, h));
            for stop in &INSIDE_STOPS[1..] {
                let angle = mid + stop * self.span;
                let fit = self.fit(angle, w, h);
                if fit > best.1 * 1.05 + 1e-6 {
                    best = (angle, fit);
                }
            }
            best
        };
        let (angle, fit) = best_of(width, height);
        // A label that cannot keep its size horizontally may read upright,
        // bottom to top as a y axis title does, where its lines then run
        // along a thin ring at its side (#357). Flat charts only: on a
        // tilted face an upright label would lean with the view.
        if fit < 1.0 && self.tilt == 0.0 {
            let (up_angle, up_fit) = best_of(height, width);
            if up_fit > fit * 1.05 + 1e-6 {
                return (up_angle, up_fit, true);
            }
        }
        (angle, fit, false)
    }
}

/// Where along its arc an inside label is tried, as offsets from the
/// bisector in fractions of the arc, nearest first (#357).
const INSIDE_STOPS: [f32; 19] = [
    0.0, -0.05, 0.05, -0.1, 0.1, -0.15, 0.15, -0.2, 0.2, -0.25, 0.25, -0.3, 0.3, -0.35, 0.35, -0.4,
    0.4, -0.45, 0.45,
];

/// The angle along a sector's arc where an inside label of `width` ×
/// `height` fits largest, and that fit (#357). A horizontal label on the
/// bisector of a wide slice at the side of a thin ring runs across the ring
/// and is held to its thickness; sliding it along the arc towards the top
/// or bottom lets it run along the ring. The bisector is kept unless a
/// stop fits at least 5% larger; among those, the nearest to the bisector
/// that fits largest wins. A label still smaller than its size may read
/// upright instead (`true`). A display parameter: the label's text, colour
/// and slice do not change.
fn inside_anchor(s: &Sector, at: f32, width: f32, height: f32) -> (f32, f32, bool) {
    let outer = s.geometry[2];
    Band {
        outer,
        inner: outer * s.geometry[3],
        centre: outer * at,
        start: s.arc[0],
        span: s.arc[1],
        tilt: s.arc[2],
    }
    .anchor(width, height)
}

/// The smallest size an inside label is drawn at, logical pixels (#357):
/// a label that would have to shrink below it to fit its slice's face
/// moves outside with a leader when its slice is on the outermost ring
/// (`Circle::placement`), and is hidden (not drawn, not hit) on an inner
/// sunburst ring, instead of being drawn too small to read. A chart whose
/// own `font_size` is smaller draws at that size. A display parameter: the
/// label's text and colour do not change.
pub(crate) const MIN_INSIDE_LABEL_PX: f32 = 12.0;

/// The fitted font size, in physical pixels, of slice `index`'s inside
/// label on circle `g`, with its sector and the label's centre: the size
/// that fits the slice's face, or `None` when the slice has no face or the
/// label would be smaller than [`MIN_INSIDE_LABEL_PX`] (hidden). The emit
/// and the hit map read the same answer.
fn inside_label(
    chart: &RadialChart,
    f: &Frame,
    c: &Circle<'_>,
    g: usize,
    index: usize,
) -> Option<InsideLabel> {
    let scale = f.scale;
    let s = sector(chart, c, g, index, scale)?;
    let slice = c.node(index)?;
    let r = (s.geometry[3] + 1.0) * 0.5;
    let fs = chart.font_size * scale;
    let line_count = text_lines(slice).count();
    let text_width = text_lines(slice)
        .map(|s| width(chart, s, fs))
        .fold(0.0, f32::max);
    // Keep inside glyphs anchored to their slice, so the cached hover
    // translation and the hit region still agree. Fit the text to the
    // available face instead of rejecting the chart.
    let (angle, fit, upright) =
        inside_anchor(&s, r.max(0.6), text_width, fs * line_count as f32 * 1.2);
    let fitted = (fs * fit).max(scale);
    let floor = MIN_INSIDE_LABEL_PX.min(chart.font_size) * scale;
    (fitted >= floor * (1.0 - 1e-4)).then_some(InsideLabel {
        sector: s,
        size: fitted,
        at: r,
        angle,
        upright,
    })
}

/// Where and how large an inside label is drawn ([`inside_label`]).
struct InsideLabel {
    sector: Sector,
    /// The font size, physical pixels.
    size: f32,
    /// The radius of its centre, as a fraction of the sector's radius.
    at: f32,
    /// The angle of its centre along the arc.
    angle: f32,
    /// Drawn rotated a quarter turn, reading bottom to top.
    upright: bool,
}

/// Whether `slice`'s inside label fits `band` (lengths at `scale`) at no
/// less than the readable minimum, as [`inside_label`] decides on a sector.
fn label_fits(chart: &RadialChart, slice: &RadialSlice, band: Band, scale: f32) -> bool {
    let fs = chart.font_size * scale;
    let line_count = text_lines(slice).count();
    if line_count == 0 {
        return true;
    }
    let text_width = text_lines(slice)
        .map(|s| width(chart, s, fs))
        .fold(0.0, f32::max);
    let (_, fit, _) = band.anchor(text_width, fs * line_count as f32 * 1.2);
    let floor = MIN_INSIDE_LABEL_PX.min(chart.font_size) * scale;
    (fs * fit).max(scale) >= floor * (1.0 - 1e-4)
}

/// The inside label of slice `index` of circle `g`: its lines on the
/// slice's face, at the face's lifted place, or at its unlifted place when
/// `at_rest` (the raster while the shader lifts the inside glyphs). Nothing
/// when the label is hidden ([`inside_label`]).
fn emit_inside(
    chart: &RadialChart,
    f: &Frame,
    c: &Circle<'_>,
    g: usize,
    index: usize,
    at_rest: bool,
    sink: &mut dyn Sink,
) {
    let scale = f.scale;
    let Some(InsideLabel {
        sector: s,
        size: fs,
        at: r,
        angle,
        upright,
    }) = inside_label(chart, f, c, g, index)
    else {
        return;
    };
    let Some(slice) = c.node(index) else {
        return;
    };
    let (x, mut y) = projected(&s, angle, r.max(0.6));
    if !at_rest {
        y -= s.effects[3];
    }
    let line_count = text_lines(slice).count();
    let color = slice
        .label_color
        .unwrap_or_else(|| inside_label_ink(s.color, chart.label_color));
    let offset = chart
        .decorations
        .effective_offset(&DecorationId::RadialLabel(RadialTarget { group: g, index }));
    // An upright label turns a quarter turn about its centre (#357).
    let rotation = upright.then_some((-90.0, (x / scale + offset[0], y / scale + offset[1])));
    for (i, line) in text_lines(slice).enumerate() {
        plain_line_turned(
            sink,
            &chart.font_family,
            line,
            (x - width(chart, line, fs) * 0.5) / scale + offset[0],
            (y + (i as f32 * 1.2 - (line_count - 1) as f32 * 0.6 + 0.45) * fs) / scale + offset[1],
            fs / scale,
            color,
            scale,
            rotation,
        );
    }
}

/// The gap, in logical pixels, between the end of an outside label's
/// leader line and the edge its text is aligned to (#1053), so the line
/// does not run into the letters. The text keeps its place.
const LEADER_GAP: f32 = 3.0;

/// The outside labels of circle `g` on one side, in stacking order: each
/// label's leader anchor (physical pixels) and slice index, sorted by the
/// anchor's height, ties in slice order. At most [`MAX_RADIAL_SLICES`].
fn side_labels(
    chart: &RadialChart,
    f: &Frame,
    c: &Circle<'_>,
    g: usize,
    left_side: bool,
    scale: f32,
) -> SideLabels {
    let mut labels = [((0.0, 0.0), 0, 0); MAX_RADIAL_SLICES * model::radial::MAX_SUNBURST_DEPTH];
    let mut n = 0;
    // A sunburst stacks every ring's outside labels with the outermost
    // ring's (#357): an inner ring has no stack of its own.
    let sunburst = chart.is_sunburst();
    if sunburst && g != c.eligible {
        return (labels, 0);
    }
    let rings = if sunburst {
        0..chart.group_count()
    } else {
        g..g + 1
    };
    for ring in rings {
        let own;
        let rc = if ring == g {
            c
        } else {
            let Ok(other) = circle(chart, f, ring) else {
                continue;
            };
            own = other;
            &own
        };
        for index in 0..rc.len() {
            let Some(slice) = rc.node(index) else {
                continue;
            };
            if rc.placement(index, slice) != RadialLabels::Outside {
                continue;
            }
            let Some(s) = sector(chart, rc, ring, index, scale) else {
                continue;
            };
            let mid = s.arc[0] + s.arc[1] * 0.5;
            if (mid.cos() < 0.0) != left_side {
                continue;
            }
            // The leader starts just past the node's own rim: an inner
            // ring's leader crosses the outer rings (#357).
            let mut anchor = projected(&s, mid, 1.015);
            // The front silhouette is the bottom of the extruded wall, not the
            // top rim: leaders must not cross the visible face.
            if mid.sin() > 0.0 {
                anchor.1 += s.arc[3] * s.arc[2].sin() * s.geometry[2];
            }
            // A validated chart has at most `MAX_RADIAL_SLICES` nodes per
            // ring; the write stays total for any other chart.
            let Some(slot) = labels.get_mut(n) else {
                break;
            };
            *slot = (anchor, ring, index);
            n += 1;
        }
    }
    labels[..n].sort_unstable_by(|a, b| {
        a.0.1
            .total_cmp(&b.0.1)
            .then(a.1.cmp(&b.1))
            .then(a.2.cmp(&b.2))
    });
    (labels, n)
}

/// The colour of the leader lines.
const LEADER: Color = Color {
    r: 0.48,
    g: 0.53,
    b: 0.6,
    a: 0.75,
};

/// The outside labels of circle `g` on one side, each its leader line
/// (from the slice's rim to an elbow beside the circle, then to the text)
/// and its lines, stacked so they keep apart: all of them, or only slice
/// `only`'s. The leader starts at the slice and follows the label's offset
/// from its elbow on: it is a part of the label.
fn emit_outside(
    chart: &RadialChart,
    f: &Frame,
    c: &Circle<'_>,
    g: usize,
    left_side: bool,
    only: Option<RadialTarget>,
    sink: &mut dyn Sink,
) {
    let scale = f.scale;
    let (labels, n) = side_labels(chart, f, c, g, left_side, scale);
    let labels = &labels[..n];
    let (top, bottom) = (f.area.y, f.area.y + f.area.height);
    let intervals = n.saturating_sub(1) as f32;
    let fs = (chart.font_size * scale)
        .min((bottom - top) * scale / (2.4 + 2.7 * intervals))
        .max(scale);
    let min = top * scale + fs;
    let max = (bottom * scale - fs * 1.4).max(min);
    let step = (fs * 2.7).min((max - min) / intervals.max(1.));
    let mut ys = [0.0f32; MAX_RADIAL_SLICES * model::radial::MAX_SUNBURST_DEPTH];
    let mut prev = min - step;
    for ((anchor, _, _), y) in labels.iter().zip(&mut ys) {
        *y = anchor.1.clamp(min, max).max(prev + step);
        prev = *y;
    }
    if let Some(last) = ys[..n].last().copied() {
        let shift = (last - max).max(0.0);
        for y in &mut ys[..n] {
            *y -= shift;
        }
    }
    let elbow = (c.center[0]
        + if left_side {
            -c.radius * (1.0 + c.max_explode) - 12.0
        } else {
            c.radius * (1.0 + c.max_explode) + 12.0
        })
        * scale;
    let leader = StrokeStyle {
        width: 1.0,
        color: LEADER,
        dash: &[],
        tag: "radial_leader",
    };
    let logical = |x: f32, y: f32| [x / scale, y / scale];
    for ((anchor, ring, index), y) in labels.iter().zip(ys) {
        let target = RadialTarget {
            group: *ring,
            index: *index,
        };
        if only.is_some_and(|only| only != target) {
            continue;
        }
        let slice = if *ring == g {
            c.node(*index)
        } else {
            chart.slice(target)
        };
        let Some(slice) = slice else {
            continue;
        };
        let tx = elbow + if left_side { -8.0 * scale } else { 8.0 * scale };
        let offset = chart
            .decorations
            .effective_offset(&DecorationId::RadialLabel(target));
        let (ox, oy) = (offset[0] * scale, offset[1] * scale);
        let elbow = logical(elbow + ox, y + oy);
        sink.stroke(Slot::Above, logical(anchor.0, anchor.1), elbow, &leader);
        let end = tx
            + if left_side {
                LEADER_GAP * scale
            } else {
                -LEADER_GAP * scale
            };
        sink.stroke(Slot::Above, elbow, logical(end + ox, y + oy), &leader);
        for (i, line) in text_lines(slice).enumerate() {
            let x = if left_side {
                tx - width(chart, line, fs)
            } else {
                tx
            };
            plain_line(
                sink,
                &chart.font_family,
                line,
                x / scale + offset[0],
                (y + (i as f32 * 1.2 - 0.15) * fs) / scale + offset[1],
                fs / scale,
                slice.label_color.unwrap_or(chart.label_color),
                scale,
            );
        }
    }
}

/// The title, centred in its band across the canvas and moved by its
/// offset in `decorations`. A title wider than the canvas runs off it; the
/// canvas clips it.
fn emit_title(chart: &RadialChart, f: &Frame, sink: &mut dyn Sink) {
    let mut title = chart.resolved_title();
    let offset = chart
        .decorations
        .effective_offset(&DecorationId::ChartTitle);
    (title.offset_x, title.offset_y) = (offset[0], offset[1]);
    model::select::emit_chart_title_in(
        &title,
        f.canvas,
        f.band,
        &FrameMeasure { scale: f.scale },
        sink,
    );
}

/// The legend (#825), in its corner of the canvas below the title band and
/// moved by its offset in `decorations`: the shared legend box
/// ([`model::select::emit_legend_in`]). A legend that reaches past the
/// canvas runs off it; the canvas clips it.
fn emit_legend(chart: &RadialChart, f: &Frame, sink: &mut dyn Sink) {
    let Some(legend) = &chart.legend else {
        return;
    };
    let offset = chart.decorations.effective_offset(&DecorationId::Legend);
    let below_title = RectF {
        x: f.canvas.x,
        y: f.canvas.y + f.band,
        width: f.canvas.width,
        height: f.canvas.height - f.band,
    };
    model::select::emit_legend_in(
        legend,
        below_title,
        (offset[0], offset[1]),
        &FrameMeasure { scale: f.scale },
        sink,
        // The radial frame places in logical pixels; its sink scales them.
        1.0,
    );
}

/// The one placement of decoration `id` of `chart` on a canvas of logical
/// `size` at `scale`, in logical pixels: the plot area (a rectangle that
/// paints nothing), the title, or a slice label with its leader line. The
/// label raster draws with it and the frame's hit map answers from it.
/// Returns `false` when the chart cannot be laid out at that size.
pub(super) fn emit_decoration(
    chart: &RadialChart,
    size: (u32, u32),
    scale: f32,
    id: &DecorationId,
    sink: &mut dyn Sink,
) -> bool {
    // The frame's methods take the host's chart, which may differ from the
    // prepared one: a chart that does not validate cannot be laid out.
    if chart.validate().is_err() {
        return false;
    }
    let Ok(f) = frame(chart, size, scale) else {
        return false;
    };
    match id {
        DecorationId::DataArea => sink.rect(Slot::Above, f.area, None, None),
        DecorationId::ChartTitle => emit_title(chart, &f, sink),
        DecorationId::Legend => emit_legend(chart, &f, sink),
        DecorationId::RadialLabel(t) => {
            let Ok(c) = circle(chart, &f, t.group) else {
                return false;
            };
            let Some(slice) = c.node(t.index) else {
                return true;
            };
            // A hidden slice (#832) has no label.
            if !slice.visible {
                return true;
            }
            match c.placement(t.index, slice) {
                RadialLabels::Inside => emit_inside(chart, &f, &c, t.group, t.index, false, sink),
                RadialLabels::Outside => {
                    let Some(s) = sector(chart, &c, t.group, t.index, scale) else {
                        return true;
                    };
                    let left = (s.arc[0] + s.arc[1] * 0.5).cos() < 0.0;
                    // A sunburst's outside labels are stacked on its
                    // outermost ring, an inner ring's pulled-out ones too.
                    if c.group == c.eligible {
                        emit_outside(chart, &f, &c, t.group, left, Some(*t), sink);
                    } else if let Ok(outer) = circle(chart, &f, c.eligible) {
                        emit_outside(chart, &f, &outer, c.eligible, left, Some(*t), sink);
                    }
                }
                RadialLabels::None => {}
                // #551: a variant this renderer does not know; covered by
                // `RadialLabels::ALL`. No label is drawn.
                _ => {}
            }
        }
        _ => {}
    }
    true
}

/// One decoration of a radial frame in its `HitMap<RadialChart>`: the plot
/// area, the title or a slice label. It carries the frame's logical size
/// and scale; its parts are placed from the chart by [`emit_decoration`] on
/// every query, so its hit region, selection box and drag follow what is
/// drawn. It lays itself out with the renderer's own text measure, so the
/// `measure` the traits pass is not read.
#[derive(Clone, Debug)]
pub(crate) struct RadialDecoration {
    id: DecorationId,
    size: (u32, u32),
    scale: f32,
    /// The automatic plot area of the frame: the region the plot area
    /// resolves, moves and resizes in.
    automatic: RectF,
}
impl RadialDecoration {
    /// The element of the decorations' drag policy: the decoration with its
    /// drawn bounds before its offset. Dragging moves its text (the leader
    /// line keeps its start on the slice), so a move is contained on the
    /// text it draws, intersected with the canvas.
    fn element(&self, chart: &RadialChart) -> Option<DecorationElement> {
        let base = match self.id {
            DecorationId::DataArea => self.automatic,
            _ => {
                // The legend is its box; a title or a label its text.
                let boxed = self.id == DecorationId::Legend;
                let mut text: Option<RectF> = None;
                emit_decoration(
                    chart,
                    self.size,
                    self.scale,
                    &self.id,
                    &mut Parts(&mut |part| {
                        let r = match part {
                            DrawnPart::Text(r) => r,
                            DrawnPart::Rect(r) if boxed => r,
                            _ => return,
                        };
                        text = Some(text.map_or(r, |u| model::internal::sink::union(u, r)));
                    }),
                );
                let shown = intersection(
                    text?,
                    RectF {
                        x: 0.,
                        y: 0.,
                        width: self.size.0 as f32,
                        height: self.size.1 as f32,
                    },
                )?;
                let offset = chart.decorations.effective_offset(&self.id);
                shown.translated(-offset[0], -offset[1])
            }
        };
        Some(DecorationElement::new(self.id.clone(), base, self.size))
    }
}
/// The overlap of two rectangles, `None` when they do not overlap.
fn intersection(a: RectF, b: RectF) -> Option<RectF> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    (x1 > x0 && y1 > y0).then_some(RectF {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}
impl Selectable<RadialChart> for RadialDecoration {
    fn emit(&self, chart: &RadialChart, _: &dyn MeasureText, sink: &mut dyn Sink) -> bool {
        emit_decoration(chart, self.size, self.scale, &self.id, sink)
    }
    /// An outside label is its leader line and its text: it is outlined,
    /// and hit, part by part.
    fn outlines_parts(&self, chart: &RadialChart) -> bool {
        match &self.id {
            // Where the label is drawn this frame: an inside label too
            // small to read moves outside (#357).
            DecorationId::RadialLabel(t) => frame(chart, self.size, self.scale)
                .ok()
                .and_then(|f| circle(chart, &f, t.group).ok())
                .and_then(|c| c.node(t.index).map(|s| c.placement(t.index, s)))
                .is_some_and(|p| p == RadialLabels::Outside),
            _ => false,
        }
    }
    fn as_draggable(&self) -> Option<&dyn Draggable<RadialChart>> {
        Some(self)
    }
    fn as_resizable(&self) -> Option<&dyn Resizable<RadialChart>> {
        (self.id == DecorationId::DataArea).then_some(self)
    }
    /// The plot region sits behind the title, legend and labels.
    fn is_background(&self) -> bool {
        self.id == DecorationId::DataArea
    }
    fn element_id(&self) -> String {
        self.id.element_id()
    }
}
impl Draggable<RadialChart> for RadialDecoration {
    /// The element without measured bounds: [`Self::drag_by`] measures them
    /// on the chart it moves.
    fn nudge_element(&self) -> DecorationElement {
        DecorationElement::new(self.id.clone(), self.automatic, self.size)
    }
    fn drag_by(
        &self,
        chart: &mut RadialChart,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        match self.element(chart) {
            Some(element) => model::drag::DragConfig::nudge(chart, element, measure, dx, dy),
            None => NudgeResult::Rejected(NudgeReject::OutOfBounds),
        }
    }
    /// The decoration policy of the snap (#440): every decoration but the
    /// plot region snaps while it drags, as
    /// [`DecorationElement`]'s `Draggable` says.
    fn snaps(&self, chart: &RadialChart) -> bool {
        Draggable::<model::DecorationLayout>::snaps(&self.nudge_element(), &chart.decorations)
    }
}
impl Resizable<RadialChart> for RadialDecoration {
    fn resize_targets(
        &self,
        handle: ResizeHandle,
    ) -> (Option<DecorationElement>, Option<DecorationElement>) {
        self.nudge_element().resize_targets(handle)
    }
    /// Both edges move together or not at all, as on a Cartesian chart.
    fn resize_by(
        &self,
        chart: &mut RadialChart,
        measure: &dyn MeasureText,
        handle: ResizeHandle,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        self.nudge_element()
            .resize_by(&mut chart.decorations, measure, handle, dx, dy)
    }
}

/// The colour of the split connectors.
const CONNECTOR: Color = Color {
    r: 0.55,
    g: 0.58,
    b: 0.62,
    a: 0.65,
};

/// Chrome, no element: the two connectors from the split slice of a split
/// chart to its detail circle `other` (centre, radius and tilt, physical
/// pixels), from the frame's `sectors`. Nothing without a split.
pub(super) fn emit_split_connectors(
    chart: &RadialChart,
    sectors: &[Sector],
    other: [f32; 4],
    scale: f32,
    sink: &mut dyn Sink,
) {
    let Some(split) = &chart.split else {
        return;
    };
    // A hidden parent (#832) has no sector to connect from.
    if !chart
        .slices
        .get(split.slice_index)
        .is_some_and(|s| s.visible)
    {
        return;
    }
    let parent = chart.slices[..split.slice_index]
        .iter()
        .filter(|s| s.value > 0.0 && s.visible)
        .count();
    let Some(sector) = sectors.get(parent) else {
        return;
    };
    let style = StrokeStyle {
        width: 1.0,
        color: CONNECTOR,
        dash: &[],
        tag: "radial_split_connector",
    };
    for (a, dy) in [(sector.arc[0], -0.8), (sector.arc[0] + sector.arc[1], 0.8)] {
        let from = projected(sector, a, 1.025);
        let to = (
            other[0] - other[2] * 0.6,
            other[1] + other[2] * other[3] * dy,
        );
        sink.stroke(
            Slot::Above,
            [from.0 / scale, from.1 / scale],
            [to.0 / scale, to.1 / scale],
            &style,
        );
    }
}

/// Where [`layout`] places the title, the labels, their leader lines and
/// the split connectors.
pub(super) enum Labels<'a> {
    /// Nowhere: the frame's sectors and hit map only.
    None,
    /// Into the frame's label raster, inside labels at rest while the shader
    /// lifts them, with the selected decoration's selection box and the
    /// snap guides of the drag in progress (#440, #465).
    #[cfg_attr(not(test), allow(dead_code))]
    Raster(crate::layout::SnapGuides),
    /// [`Self::Raster`] into a raster of the window `.1` of the chart, a
    /// rectangle in its physical pixels (#615): the raster's pixel (0, 0)
    /// is the window's corner.
    Window(crate::layout::SnapGuides, crate::layout::Rect),
    /// Into `sink` in logical pixels, inside labels at their lifted place,
    /// without a selection box: the vector export.
    Into(&'a mut dyn Sink),
}

pub(super) fn layout(
    chart: &RadialChart,
    size: (u32, u32),
    scale: f32,
    labels: Labels<'_>,
) -> crate::Result<Layout> {
    let w = size.0 as f32;
    let h = size.1 as f32;
    let whole = || crate::layout::Rect {
        x: 0,
        y: 0,
        width: (w * scale).round() as u32,
        height: (h * scale).round() as u32,
    };
    let (guides, window) = match labels {
        Labels::Raster(guides) => (Some(guides), whole()),
        Labels::Window(guides, window) => (Some(guides), window),
        _ => (
            None,
            crate::layout::Rect {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
        ),
    };
    let annotate = guides.is_some();
    // The window's corner in logical pixels: the raster's origin. At 1x and
    // 2x it is exact, so the window's pixels are the whole raster's.
    let origin = if annotate {
        [window.x as f32 / scale, window.y as f32 / scale]
    } else {
        [0.0, 0.0]
    };
    let mut canvas = Canvas::new(window.width, window.height)
        .ok_or(RadialError::Invalid(crate::RuleKind::RadialLabelCanvas))?;
    let f = frame(chart, size, scale)?;
    let mut out = Layout {
        sectors: Vec::new(),
        groups: [[0.0; 4]; 2],
        holes: [0.0; 2],
        annotations: Vec::new(),
        decorations: HitMap::for_state(),
        targets: Vec::new(),
        space: model::annotation::PixelSpace {
            panel: f.canvas,
            plot: f.area,
            x: model::annotation::AxisSpace::NONE,
            y: model::annotation::AxisSpace::NONE,
        },
    };
    let element = |id: DecorationId| RadialDecoration {
        id,
        size,
        scale,
        automatic: f.automatic,
    };
    // Back to front: the plot area first, then the title and the labels in
    // the order they are drawn; a later element wins where two overlap.
    let measure = FrameMeasure { scale };
    let register = |map: &mut HitMap<RadialChart>, id: DecorationId| {
        let e = element(id);
        if e.bounds(chart, &measure).is_some() {
            map.register(e);
        }
    };
    register(&mut out.decorations, DecorationId::DataArea);
    register(&mut out.decorations, DecorationId::ChartTitle);
    let mut raster = None;
    let mut paint: Option<&mut dyn Sink> = match labels {
        Labels::None => None,
        Labels::Raster(_) | Labels::Window(..) => {
            let sink: &mut dyn Sink = raster.insert(CanvasSink::placed(
                None,
                Some(&mut canvas),
                DecoStroker::Precise,
                FontPolicy::Standard,
                origin,
                scale,
            ));
            Some(sink)
        }
        Labels::Into(sink) => Some(sink),
    };
    if let Some(paint) = paint.as_deref_mut() {
        emit_title(chart, &f, paint);
    }
    // While the shader lifts the inside glyphs, they are rastered at rest.
    let inside_at_rest = annotate && !raster_moves_inside_labels(chart);
    // Main ring first, then ring by ring (a split's detail circle second),
    // so the sector buffer's order is the targets' order.
    for g in 0..chart.group_count() {
        let c = circle(chart, &f, g)?;
        // The two circle lanes of the uniform describe the main circle and
        // a split's detail circle; a sunburst's rings share the first.
        if g < out.groups.len() {
            out.groups[g] = [
                c.center[0] * scale,
                c.center[1] * scale,
                c.radius * scale,
                chart.style.tilt_degrees.to_radians().cos(),
            ];
            out.holes[g] = c.hole;
        }
        for index in 0..c.len() {
            if let Some(s) = sector(chart, &c, g, index, scale) {
                out.targets.push(RadialTarget { group: g, index });
                out.sectors.push(s);
            }
        }
        for index in 0..c.len() {
            let Some(slice) = c.node(index) else {
                continue;
            };
            // A hidden inside label (too small to read, #357) is neither
            // drawn nor hit.
            if slice.value > 0.0
                && slice.visible
                && c.placement(index, slice) == RadialLabels::Inside
                && inside_label(chart, &f, &c, g, index).is_some()
            {
                if let Some(paint) = paint.as_deref_mut() {
                    emit_inside(chart, &f, &c, g, index, inside_at_rest, paint);
                }
                register(
                    &mut out.decorations,
                    DecorationId::RadialLabel(RadialTarget { group: g, index }),
                );
            }
        }
        for left_side in [true, false] {
            if let Some(paint) = paint.as_deref_mut() {
                emit_outside(chart, &f, &c, g, left_side, None, paint);
            }
            let (labels, n) = side_labels(chart, &f, &c, g, left_side, scale);
            for (_, ring, index) in &labels[..n] {
                register(
                    &mut out.decorations,
                    DecorationId::RadialLabel(RadialTarget {
                        group: *ring,
                        index: *index,
                    }),
                );
            }
        }
    }
    if let Some(paint) = paint.as_deref_mut() {
        emit_split_connectors(chart, &out.sectors, out.groups[1], scale, paint);
    }
    // The legend over the labels and the connectors, and hit before them
    // (#825).
    if let Some(paint) = paint {
        emit_legend(chart, &f, paint);
    }
    register(&mut out.decorations, DecorationId::Legend);
    if let Some(raster) = raster {
        raster
            .finish()
            .map_err(|error| RadialError::Gpu(error.to_string()))?;
    }
    if annotate {
        // The highlight of the selected decoration is its selection box,
        // from the same parts its hit test answers from.
        if let Some(selected) = &chart.decorations.selected
            && let Some(id) = out.decorations.find(&selected.element_id())
            && let Some(selection) = out.decorations.selection_box(id, chart, &measure)
        {
            // The guides of the drag in progress go with the selection box
            // (#440); an export lays out without them (`Labels::Into`).
            let selection = selection.with_snap_guides(guides.unwrap_or_default());
            crate::decoration_render::draw_selection_box(&mut canvas, &selection, origin, scale);
        }
        out.annotations = canvas.into_rgba();
    }
    Ok(out)
}

/// The layout the frames of `chart` draw with at logical `size` (#832),
/// from the same [`layout`] a frame is prepared with, at scale 1.
pub(crate) fn query(chart: &RadialChart, size: (u32, u32)) -> crate::Result<RadialLayout> {
    let l = layout(chart, size, 1.0, Labels::None)?;
    let f = frame(chart, size, 1.0)?;
    let (outer_radius, inner_radius, center) = if chart.is_sunburst() {
        // The outermost ring's band ends at the rim; the hole is the
        // chart's.
        let rim = circle(chart, &f, chart.group_count().saturating_sub(1))?;
        (
            rim.radius,
            rim.radius * chart.kind.inner_radius(),
            rim.center,
        )
    } else {
        let main = circle(chart, &f, 0)?;
        (main.radius, main.radius * main.hole, main.center)
    };
    let measure = crate::CpuTextMeasure::default();
    let mut labels = Vec::new();
    for group in 0..chart.group_count() {
        for index in 0..chart.group_len(group) {
            let target = RadialTarget { group, index };
            let bounds = l
                .decorations
                .find(&DecorationId::RadialLabel(target).element_id())
                .and_then(|hit| l.decorations.get(hit))
                .and_then(|label| label.bounds(chart, &measure));
            if let Some(bounds) = bounds {
                labels.push((target, bounds));
            }
        }
    }
    Ok(RadialLayout {
        center,
        inner_radius,
        outer_radius,
        labels,
    })
}

#[cfg(test)]
mod title_tests {
    use super::*;
    use model::{Color, DecorationId};
    /// The text the title or the first label draws, at its place in `l`'s
    /// frame: the union of its text parts, so a label is measured without
    /// its leader line.
    fn bounds(l: &Layout, c: &RadialChart, title: bool) -> Option<crate::layout::RectF> {
        let id = if title {
            DecorationId::ChartTitle
        } else {
            DecorationId::RadialLabel(RadialTarget::main(0))
        };
        let element = l.decorations.get(l.decorations.find(&id.element_id())?)?;
        let mut text: Option<RectF> = None;
        element.emit(
            c,
            &crate::CpuTextMeasure::default(),
            &mut Parts(&mut |part| {
                if let DrawnPart::Text(r) = part {
                    text = Some(text.map_or(r, |u| model::internal::sink::union(u, r)));
                }
            }),
        );
        text
    }
    fn crop(bytes: &[u8], r: crate::layout::RectF, scale: f32) -> Vec<u8> {
        let width = (800. * scale) as usize;
        let height = (520. * scale) as usize;
        let front = &bytes[bytes.len() - width * height * 4..];
        let x0 = (r.x * scale).floor().max(0.) as usize;
        let x1 = ((r.x + r.width) * scale).ceil().min(width as f32) as usize;
        let y0 = (r.y * scale).floor().max(0.) as usize;
        let y1 = ((r.y + r.height) * scale).ceil().min(height as f32) as usize;
        (y0..y1)
            .flat_map(|y| {
                front[(y * width + x0) * 4..(y * width + x1) * 4]
                    .iter()
                    .copied()
            })
            .collect()
    }
    /// A flat sector of a 200 px ring between `inner` and 1 of it, over
    /// `span` radians centred on `mid` (screen angle, y down).
    fn ring_sector(inner: f32, mid: f32, span: f32) -> Sector {
        let mut s: Sector = bytemuck::Zeroable::zeroed();
        s.geometry = [0.0, 0.0, 200.0, inner];
        s.arc = [mid - span * 0.5, span, 0.0, 0.0];
        s
    }

    // The inside fit measures a label in its sector's frame (#357): a
    // horizontal label at the bottom of a thin ring runs along the ring and
    // keeps its size, the same label at the ring's side runs across the
    // band and is held to its thickness, and a fitted label's corners stay
    // inside the rim. The fit no longer bounds both of a label's sides by
    // the smaller of the arc and the thickness.
    #[test]
    fn an_inside_label_fits_along_its_ring() {
        use std::f32::consts::FRAC_PI_2;
        // The outer ring of a three-ring sunburst: 0.75..1 of 200 px, a
        // 50 px band, over 160 degrees.
        let span = 160f32.to_radians();
        let (width, height) = (120.0, 2.0 * 16.0 * 1.2);
        let bottom = ring_sector(0.75, FRAC_PI_2, span);
        assert_eq!(inside_fit(&bottom, 0.875, width, height), 1.0);
        let side = ring_sector(0.75, 0.0, span);
        let fit = inside_fit(&side, 0.875, width, height);
        assert!(fit * width <= 50.0 * 1.05 + 1e-3, "{fit}");
        assert!(fit < 0.5, "{fit}");
        // A label too large for any ring shrinks until its outer corners
        // are inside the rim.
        let fit = inside_fit(&bottom, 0.875, 400.0, height);
        let (along, across) = (fit * height * 0.5, fit * 400.0 * 0.5);
        assert!(
            (175.0 + along).hypot(across) <= 200.0 * 1.05 + 1e-2,
            "{fit}"
        );
        // A narrow sector holds a label to its arc.
        let narrow = ring_sector(0.75, FRAC_PI_2, 0.1);
        let fit = inside_fit(&narrow, 0.875, width, height);
        assert!(fit * width <= 0.1 * 175.0 * 1.05 + 1e-3, "{fit}");
    }

    // An inside label without a colour of its own stands off its slice:
    // white on a dark slice, the chart's label colour on a light one, and
    // black on a light slice when the label colour is itself light (a chart
    // on a dark background, as the `portfolio` theme styles it).
    #[test]
    fn an_inside_label_stands_off_its_slice() {
        let pastel = [0.57, 0.62, 0.96, 1.0];
        let navy = [0.07, 0.09, 0.15, 1.0];
        let dark_ink = Color::new(0.1, 0.1, 0.2, 1.0);
        let pale_ink = Color::new(0.85, 0.88, 0.95, 1.0);
        assert_eq!(inside_label_ink(navy, dark_ink), Color::WHITE);
        assert_eq!(inside_label_ink(navy, pale_ink), Color::WHITE);
        assert_eq!(inside_label_ink(pastel, dark_ink), dark_ink);
        assert_eq!(inside_label_ink(pastel, pale_ink), Color::BLACK);

        // Drawn: a pale label colour on pastel slices paints dark glyphs,
        // and a slice's own label colour still wins.
        let mut c = RadialChart::new()
            .with_labels(RadialLabels::Inside)
            .with_background(Color::new(0.07, 0.09, 0.15, 1.0))
            .with_label_color(pale_ink)
            .with_slices(vec![
                RadialSlice::new("A", 50., Color::new(0.57, 0.62, 0.96, 1.0)),
                RadialSlice::new("B", 50., Color::new(0.93, 0.65, 0.73, 1.0)),
            ]);
        c.format_labels();
        let glyphs = |c: &RadialChart, scale: f32| {
            let l = layout(
                c,
                (800, 520),
                scale,
                Labels::Raster(crate::layout::SnapGuides::NONE),
            )
            .unwrap();
            let label = bounds(&l, c, false).unwrap();
            let ink: Vec<[u8; 3]> = crop(&l.annotations, label, scale)
                .chunks_exact(4)
                .filter(|p| p[3] > 200)
                .map(|p| [p[0], p[1], p[2]])
                .collect();
            assert!(!ink.is_empty(), "{scale}x: the inside label drew no ink");
            ink
        };
        for scale in [1., 2.] {
            assert!(
                glyphs(&c, scale).iter().all(|p| p.iter().all(|&v| v < 40)),
                "{scale}x: a pale label colour on a pastel slice draws black"
            );
            let mut own = c.clone();
            own.slices[0].label_color = Some(Color::WHITE);
            assert!(
                glyphs(&own, scale)
                    .iter()
                    .any(|p| p.iter().all(|&v| v > 215)),
                "{scale}x: the slice's own label colour is kept"
            );
        }
    }

    #[test]
    fn title_and_label_styles_render_independently() {
        let mut c = RadialChart::new().with_slices(vec![
            RadialSlice::new("A", 30., Color::BLACK),
            RadialSlice::new("B", 70., Color::BLACK),
        ]);
        c.set_title_text("Independent title");
        c.format_labels();
        for scale in [1., 2.] {
            let original = layout(
                &c,
                (800, 520),
                scale,
                Labels::Raster(crate::layout::SnapGuides::NONE),
            )
            .unwrap();
            let tb = bounds(&original, &c, true).unwrap();
            let lb = bounds(&original, &c, false).unwrap();
            let title_ink = crop(&original.annotations, tb, scale);
            assert!(title_ink.chunks_exact(4).any(|p| p[3] != 0));
            let saved = c.clone();
            c.font_size *= 1.25;
            c.label_color = Color::new(0.8, 0.1, 0.1, 1.);
            let labels = layout(
                &c,
                (800, 520),
                scale,
                Labels::Raster(crate::layout::SnapGuides::NONE),
            )
            .unwrap();
            assert_eq!(bounds(&labels, &c, true), Some(tb));
            assert_eq!(
                crop(&labels.annotations, tb, scale),
                title_ink,
                "label edits changed title pixels"
            );
            assert!(bounds(&labels, &c, false).unwrap().height > lb.height);
            c = saved.clone();
            c.chart_title.as_mut().unwrap().text.font_size += 6.;
            let sized = layout(
                &c,
                (800, 520),
                scale,
                Labels::Raster(crate::layout::SnapGuides::NONE),
            )
            .unwrap();
            assert!(bounds(&sized, &c, true).unwrap().height > tb.height);
            let label = bounds(&sized, &c, false).unwrap();
            assert!(
                (label.height - lb.height).abs() < 0.01 && (label.width - lb.width).abs() < 0.01,
                "title edit resized label glyphs"
            );
            c = saved.clone();
            c.chart_title.as_mut().unwrap().text.color = Color::new(0.1, 0.7, 0.1, 1.);
            let colored = layout(
                &c,
                (800, 520),
                scale,
                Labels::Raster(crate::layout::SnapGuides::NONE),
            )
            .unwrap();
            assert_ne!(crop(&colored.annotations, tb, scale), title_ink);
            assert_eq!(
                crop(&colored.annotations, lb, scale),
                crop(&original.annotations, lb, scale),
                "title color changed label pixels"
            );
            c = saved.clone();
            c.chart_title.as_mut().unwrap().text.segments[0].bold = true;
            c.chart_title.as_mut().unwrap().text.segments[1].superscript = true;
            let rich = layout(
                &c,
                (800, 520),
                scale,
                Labels::Raster(crate::layout::SnapGuides::NONE),
            )
            .unwrap();
            assert_ne!(
                crop(&rich.annotations, tb, scale),
                title_ink,
                "rich text is actually painted"
            );
            c.chart_title.as_mut().unwrap().visible = false;
            let hidden = layout(
                &c,
                (800, 520),
                scale,
                Labels::Raster(crate::layout::SnapGuides::NONE),
            )
            .unwrap();
            assert!(bounds(&hidden, &c, true).is_none());
            c = saved;
        }
    }

    // An outside label's leader line stops short of its text (#1053): it
    // ends LEADER_GAP before the edge the text is aligned to, on both sides
    // of the circle, at 1x and 2x, and for labels of two lines. Before the
    // fix the stroke ended exactly at that edge and ran into the letters.
    #[test]
    fn outside_leader_lines_stop_short_of_their_text() {
        let colors = [
            Color::from_rgb8(31, 119, 180),
            Color::from_rgb8(255, 127, 14),
            Color::from_rgb8(44, 160, 44),
            Color::from_rgb8(214, 39, 40),
            Color::from_rgb8(148, 103, 189),
        ];
        let mut c = RadialChart::new()
            .with_labels(RadialLabels::Outside)
            .with_slices(
                ["Alpha", "Beta", "Gamma", "Delta", "Epsilon"]
                    .iter()
                    .zip(colors)
                    .enumerate()
                    .map(|(i, (name, color))| RadialSlice::new(*name, 10.0 + 7.0 * i as f64, color))
                    .collect(),
            );
        c.format_labels();
        for scale in [1., 2.] {
            let l = layout(&c, (800, 520), scale, Labels::None).unwrap();
            let (mut left, mut right) = (0, 0);
            for index in 0..c.slices.len() {
                let id = DecorationId::RadialLabel(RadialTarget::main(index));
                let element = l
                    .decorations
                    .get(l.decorations.find(&id.element_id()).unwrap())
                    .unwrap();
                let mut text: Option<RectF> = None;
                let mut lines = 0;
                let mut end: Option<[f32; 2]> = None;
                element.emit(
                    &c,
                    &crate::CpuTextMeasure::default(),
                    &mut Parts(&mut |part| match part {
                        DrawnPart::Text(r) => {
                            lines += 1;
                            text = Some(text.map_or(r, |u| model::internal::sink::union(u, r)));
                        }
                        DrawnPart::Segment { b, .. } => end = Some(b),
                        _ => {}
                    }),
                );
                let (text, end) = (text.unwrap(), end.unwrap());
                assert!(lines >= 2, "{scale}x: name and value lines");
                let gap = if end[0] <= text.x {
                    right += 1;
                    text.x - end[0]
                } else {
                    left += 1;
                    end[0] - (text.x + text.width)
                };
                assert!(
                    (gap - LEADER_GAP).abs() < 1e-3,
                    "{scale}x: slice {index} leader ends {gap} px from its text"
                );
            }
            assert!(left > 0 && right > 0, "{scale}x: labels on both sides");
        }
    }
}
