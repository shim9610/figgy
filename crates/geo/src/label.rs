//! Label anchors (#699 phase 5): where each labelled feature's name may be
//! drawn, its priority and its text, computed once before the pyramid is
//! cut.
//!
//! - **Points** are labelled at the feature's first point.
//! - **Areas** at the feature's `LABEL_X`/`LABEL_Y` (longitude, latitude)
//!   when the layer has both, otherwise at the pole of inaccessibility of
//!   its largest outer ring (polylabel), the interior point farthest from
//!   the ring's edges.
//! - **Lines** at candidates along each path, `LINE_SPACING_PX` apart at
//!   the deepest level. Candidate `k` (counted from 1) first appears at the
//!   coarsest level whose spacing divides its position, so the candidates
//!   of a level are a subset of the next level's.
//!
//! The tiler distributes the anchors like points, writes each into the one
//! tile whose own rectangle holds it, and thins them per level
//! ([`crate::tiler`]).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use model::map::fgm::LabelPlacement;
use model::map::mercator;

use crate::store::{AttrKind, Layer};
use crate::{LabelOptions, tiler::TILE_PX};

/// Line label candidates are this far apart at the deepest level, in
/// pixels of a 512-pixel tile; at each shallower level the spacing doubles.
pub(crate) const LINE_SPACING_PX: f64 = 256.0;
/// A line is straight around a candidate while its direction stays within
/// this many degrees of the candidate's.
pub(crate) const LINE_STRAIGHT_DEG: f64 = 15.0;

/// One label anchor.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Anchor {
    pub feature: u32,
    pub pos: [f64; 2],
    pub placement: LabelPlacement,
    /// The coarsest level the anchor appears at.
    pub min_level: u8,
    /// 1/65536 of a turn, clockwise from east (lines).
    pub angle: u16,
    /// The straight run centred on the anchor, in world units (lines).
    pub run: f64,
}

/// One layer's labels: its anchors and every feature's priority and text.
#[derive(Debug, Default)]
pub(crate) struct LabelSet<'a> {
    pub anchors: Vec<Anchor>,
    /// Per feature: lower places first.
    pub priority: Vec<u16>,
    /// Per feature: its text, `None` for an unlabelled feature.
    pub text: Vec<Option<&'a str>>,
}

/// The text of a number attribute: the shortest form that reads back as
/// the same `f32`.
pub(crate) fn number_text(v: f32) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// Formats every number value a layer's label attributes name, so the label
/// set can borrow the text. One string per feature that needs one.
pub(crate) fn number_texts(layer: &Layer, opts: &LabelOptions) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = vec![None; layer.feature_count as usize];
    for (f, slot) in out.iter_mut().enumerate() {
        for name in &opts.text {
            let Some(&a) = layer.attr_lookup.get(name) else {
                continue;
            };
            let attr = &layer.attrs[a];
            let Some(&bits) = attr.values.get(f) else {
                continue;
            };
            match attr.kind {
                AttrKind::Number => {
                    let v = f32::from_bits(bits);
                    if v.is_finite() {
                        *slot = Some(number_text(v));
                    }
                    break;
                }
                AttrKind::Category { .. } if bits != u32::MAX => break,
                AttrKind::Category { .. } => {}
            }
        }
    }
    out
}

/// The labels of `layer` under `opts`; `numbers` is [`number_texts`]'s
/// answer for the same layer.
pub(crate) fn build<'a>(
    layer: &'a Layer,
    opts: &LabelOptions,
    numbers: &'a [Option<String>],
    max_zoom: u8,
) -> LabelSet<'a> {
    let n = layer.feature_count as usize;
    let mut text: Vec<Option<&'a str>> = vec![None; n];
    for (f, slot) in text.iter_mut().enumerate() {
        for name in &opts.text {
            let Some(&a) = layer.attr_lookup.get(name) else {
                continue;
            };
            let attr = &layer.attrs[a];
            let Some(&bits) = attr.values.get(f) else {
                continue;
            };
            match &attr.kind {
                AttrKind::Number => {
                    if let Some(s) = numbers.get(f).and_then(Option::as_deref) {
                        *slot = Some(s);
                        break;
                    }
                }
                AttrKind::Category { categories, .. } => {
                    if let Some(s) = categories.get(bits as usize) {
                        if !s.trim().is_empty() {
                            *slot = Some(s.as_str());
                            break;
                        }
                    }
                }
            }
        }
    }
    let mut anchors = Vec::new();
    // Points: the first point of each labelled feature.
    let mut seen = vec![false; n];
    for &(feature, pos) in &layer.points {
        let f = feature as usize;
        if text[f].is_some() && !seen[f] {
            seen[f] = true;
            anchors.push(point_anchor(feature, pos, LabelPlacement::Point));
        }
    }
    // Areas: one anchor per labelled feature with a polygon.
    let label_xy = (
        layer.attr_lookup.get("LABEL_X").copied(),
        layer.attr_lookup.get("LABEL_Y").copied(),
    );
    let mut largest: Vec<Option<(f64, u32)>> = vec![None; n];
    for (i, poly) in layer.polys.iter().enumerate() {
        let ring = &layer.coords[layer.path(poly.first_path)];
        let area = ring_area(ring).abs();
        let slot = &mut largest[poly.feature as usize];
        if slot.is_none_or(|(a, _)| area > a) {
            *slot = Some((area, i as u32));
        }
    }
    let mut area_of = vec![0.0f64; n];
    for (f, slot) in largest.iter().enumerate() {
        let Some((area, poly)) = *slot else { continue };
        area_of[f] = area;
        if text[f].is_none() {
            continue;
        }
        let given = match label_xy {
            (Some(ax), Some(ay)) => {
                let lon = f32::from_bits(layer.attrs[ax].values[f]);
                let lat = f32::from_bits(layer.attrs[ay].values[f]);
                (matches!(layer.attrs[ax].kind, AttrKind::Number)
                    && matches!(layer.attrs[ay].kind, AttrKind::Number)
                    && lon.is_finite()
                    && lat.is_finite())
                .then(|| mercator::lon_lat_to_world(f64::from(lon), f64::from(lat)))
            }
            _ => None,
        };
        let pos = given.unwrap_or_else(|| {
            let poly = layer.polys[poly as usize];
            let rings: Vec<&[[f64; 2]]> = (poly.first_path..poly.first_path + poly.path_count)
                .map(|p| &layer.coords[layer.path(p)])
                .collect();
            polylabel(&rings)
        });
        anchors.push(point_anchor(f as u32, pos, LabelPlacement::Area));
    }
    // Lines: candidates along every path of a labelled feature.
    let mut length_of = vec![0.0f64; n];
    let spacing = LINE_SPACING_PX / (TILE_PX * (1u64 << max_zoom) as f64);
    for &(feature, path) in &layer.lines {
        let line = &layer.coords[layer.path(path)];
        length_of[feature as usize] += path_length(line);
        if text[feature as usize].is_some() {
            line_anchors(feature, line, spacing, max_zoom, &mut anchors);
        }
    }
    let priority = priorities(layer, opts, &area_of, &length_of);
    LabelSet {
        anchors,
        priority,
        text,
    }
}

fn point_anchor(feature: u32, pos: [f64; 2], placement: LabelPlacement) -> Anchor {
    Anchor {
        feature,
        pos,
        placement,
        min_level: 0,
        angle: 0,
        run: 0.0,
    }
}

/// Per-feature priority: the rank of the priority attribute (missing
/// values last), else larger areas, then longer lines, then input order.
/// Ranks are spread over `u16`; equal values share a priority.
fn priorities(layer: &Layer, opts: &LabelOptions, area: &[f64], length: &[f64]) -> Vec<u16> {
    let n = layer.feature_count as usize;
    let key: Vec<f64> = match opts.priority.as_ref().and_then(|p| {
        let a = *layer.attr_lookup.get(&p.attribute)?;
        matches!(layer.attrs[a].kind, AttrKind::Number).then_some((a, p.ascending))
    }) {
        Some((a, ascending)) => (0..n)
            .map(|f| {
                let v = f64::from(f32::from_bits(layer.attrs[a].values[f]));
                match (v.is_finite(), ascending) {
                    (false, _) => f64::INFINITY,
                    (true, true) => v,
                    (true, false) => -v,
                }
            })
            .collect(),
        None => (0..n).map(|f| -(area[f] + length[f])).collect(),
    };
    let mut order: Vec<u32> = (0..n as u32).collect();
    order.sort_by(|&a, &b| key[a as usize].total_cmp(&key[b as usize]).then(a.cmp(&b)));
    let mut out = vec![0u16; n];
    let last = n.saturating_sub(1).max(1) as f64;
    let mut rank = 0usize;
    for (i, &f) in order.iter().enumerate() {
        if i > 0 && key[f as usize] != key[order[i - 1] as usize] {
            rank = i;
        }
        out[f as usize] = (rank as f64 / last * f64::from(u16::MAX)).round() as u16;
    }
    out
}

/// Candidates every `spacing` world units along `line`, from one spacing
/// after its start; each records the line's straight run around it.
fn line_anchors(
    feature: u32,
    line: &[[f64; 2]],
    spacing: f64,
    max_zoom: u8,
    out: &mut Vec<Anchor>,
) {
    if line.len() < 2 || spacing <= 0.0 {
        return;
    }
    let mut k: u64 = 1;
    let mut walked = 0.0;
    for seg in 0..line.len() - 1 {
        let (a, b) = (line[seg], line[seg + 1]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if len == 0.0 {
            continue;
        }
        while (k as f64) * spacing <= walked + len {
            let t = ((k as f64) * spacing - walked) / len;
            let pos = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let (run, dir) = straight_run(line, seg, pos);
            let turn = dir[1].atan2(dir[0]) / std::f64::consts::TAU;
            let angle = (turn.rem_euclid(1.0) * 65_536.0).round() as u32 % 65_536;
            // Candidate k first shows at the level whose spacing, 2^(max - z)
            // deepest spacings, divides its position.
            let tz = k.trailing_zeros().min(u32::from(max_zoom));
            out.push(Anchor {
                feature,
                pos,
                placement: LabelPlacement::Line,
                min_level: max_zoom - tz as u8,
                angle: angle as u16,
                run,
            });
            k += 1;
        }
        walked += len;
    }
}

/// How far `line` stays within `LINE_STRAIGHT_DEG` of segment `seg`'s
/// direction on both sides of `pos`, as a run centred on `pos` (twice the
/// shorter side), and the direction of that run.
fn straight_run(line: &[[f64; 2]], seg: usize, pos: [f64; 2]) -> (f64, [f64; 2]) {
    let dir = |i: usize| {
        let (a, b) = (line[i], line[i + 1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l == 0.0 {
            None
        } else {
            Some([dx / l, dy / l])
        }
    };
    let Some(d0) = dir(seg) else {
        return (0.0, [1.0, 0.0]);
    };
    let cos_max = LINE_STRAIGHT_DEG.to_radians().cos();
    let dist = |p: [f64; 2], q: [f64; 2]| ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
    // Forward: to the end of the last segment that keeps the direction.
    let mut fwd = dist(pos, line[seg + 1]);
    let mut end = line[seg + 1];
    for i in seg + 1..line.len() - 1 {
        match dir(i) {
            Some(d) if d[0] * d0[0] + d[1] * d0[1] >= cos_max => {
                fwd += dist(line[i], line[i + 1]);
                end = line[i + 1];
            }
            Some(_) => break,
            None => {}
        }
    }
    let mut back = dist(line[seg], pos);
    let mut start = line[seg];
    for i in (0..seg).rev() {
        match dir(i) {
            Some(d) if d[0] * d0[0] + d[1] * d0[1] >= cos_max => {
                back += dist(line[i], line[i + 1]);
                start = line[i];
            }
            Some(_) => break,
            None => {}
        }
    }
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let l = (dx * dx + dy * dy).sqrt();
    let d = if l == 0.0 { d0 } else { [dx / l, dy / l] };
    (2.0 * fwd.min(back), d)
}

fn ring_area(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

fn path_length(path: &[[f64; 2]]) -> f64 {
    path.windows(2)
        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
        .sum()
}

/// A square cell of the polylabel search: its centre, half size, the
/// signed distance from its centre to the polygon's edges (positive
/// inside) and the best distance any point of the cell can reach.
#[derive(Clone, Copy)]
struct Cell {
    c: [f64; 2],
    h: f64,
    d: f64,
    max: f64,
}

impl Cell {
    fn new(c: [f64; 2], h: f64, rings: &[&[[f64; 2]]]) -> Self {
        let d = signed_distance(c, rings);
        Self {
            c,
            h,
            d,
            max: d + h * std::f64::consts::SQRT_2,
        }
    }
}

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.max == other.max
    }
}
impl Eq for Cell {}
impl PartialOrd for Cell {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Cell {
    fn cmp(&self, other: &Self) -> Ordering {
        self.max.total_cmp(&other.max)
    }
}

/// The pole of inaccessibility of a polygon (outer ring first, then its
/// holes), to 1/1000 of its bounding box's shorter side (Mapbox's
/// polylabel algorithm).
pub(crate) fn polylabel(rings: &[&[[f64; 2]]]) -> [f64; 2] {
    let outer = rings[0];
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for p in outer {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let size = w.min(h);
    if !(size > 0.0) {
        return [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
    }
    let precision = size / 1000.0;
    let half = size / 2.0;
    let mut queue = BinaryHeap::new();
    let mut x = x0;
    while x < x1 {
        let mut y = y0;
        while y < y1 {
            queue.push(Cell::new([x + half, y + half], half, rings));
            y += size;
        }
        x += size;
    }
    let mut best = Cell::new(centroid(outer), 0.0, rings);
    let bbox = Cell::new([x0 + w / 2.0, y0 + h / 2.0], 0.0, rings);
    if bbox.d > best.d {
        best = bbox;
    }
    while let Some(cell) = queue.pop() {
        if cell.d > best.d {
            best = cell;
        }
        if cell.max - best.d <= precision {
            continue;
        }
        let h = cell.h / 2.0;
        for (dx, dy) in [(-h, -h), (h, -h), (-h, h), (h, h)] {
            queue.push(Cell::new([cell.c[0] + dx, cell.c[1] + dy], h, rings));
        }
    }
    best.c
}

fn centroid(ring: &[[f64; 2]]) -> [f64; 2] {
    let (mut x, mut y, mut a) = (0.0, 0.0, 0.0);
    let n = ring.len();
    for i in 0..n {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        let f = p[0] * q[1] - q[0] * p[1];
        x += (p[0] + q[0]) * f;
        y += (p[1] + q[1]) * f;
        a += f * 3.0;
    }
    if a == 0.0 {
        ring.first().copied().unwrap_or([0.0, 0.0])
    } else {
        [x / a, y / a]
    }
}

/// Distance from `p` to the polygon's nearest edge, negative outside.
fn signed_distance(p: [f64; 2], rings: &[&[[f64; 2]]]) -> f64 {
    let mut inside = false;
    let mut best = f64::INFINITY;
    for ring in rings {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + n - 1) % n]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            best = best.min(seg_dist_sq(p, a, b));
        }
    }
    let d = best.sqrt();
    if inside { d } else { -d }
}

fn seg_dist_sq(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (mut x, mut y) = (a[0], a[1]);
    let (dx, dy) = (b[0] - x, b[1] - y);
    if dx != 0.0 || dy != 0.0 {
        let t = ((p[0] - x) * dx + (p[1] - y) * dy) / (dx * dx + dy * dy);
        if t > 1.0 {
            x = b[0];
            y = b[1];
        } else if t > 0.0 {
            x += dx * t;
            y += dy * t;
        }
    }
    (p[0] - x).powi(2) + (p[1] - y).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polylabel_finds_the_interior_of_a_concave_ring() {
        // A "C": the centroid and the bounding box centre lie in the gap.
        let ring = [
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [3.0, 2.0],
            [3.0, 3.0],
            [0.0, 3.0],
        ];
        let p = polylabel(&[&ring]);
        assert!(signed_distance(p, &[&ring]) > 0.45, "{p:?}");
        assert!(p[0] < 1.0, "{p:?}");
    }

    #[test]
    fn line_candidates_nest_by_level() {
        // A straight line 8 spacings long at max level 3.
        let spacing = LINE_SPACING_PX / (TILE_PX * 8.0);
        let line = [[0.1, 0.5], [0.1 + 8.5 * spacing, 0.5]];
        let mut out = Vec::new();
        line_anchors(0, &line, spacing, 3, &mut out);
        let levels: Vec<u8> = out.iter().map(|a| a.min_level).collect();
        assert_eq!(levels, [3, 2, 3, 1, 3, 2, 3, 0]);
        // Straight: the run is centred and limited by the nearer end.
        let mid = out[3];
        assert!((mid.run - 8.0 * spacing).abs() < 1e-12);
        assert_eq!(mid.angle, 0);
    }

    #[test]
    fn straight_runs_stop_at_corners() {
        let line = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let (run, dir) = straight_run(&line, 0, [0.75, 0.0]);
        assert!((run - 0.5).abs() < 1e-12);
        assert!((dir[0] - 1.0).abs() < 1e-12);
        // Southward (y grows south): a quarter turn clockwise from east.
        let mut out = Vec::new();
        line_anchors(0, &line, 1.5, 0, &mut out);
        assert_eq!(out[0].angle, 16_384);
    }
}
