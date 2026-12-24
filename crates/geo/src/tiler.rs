//! Cuts the store into the tile pyramid and encodes each tile as FGM.
//!
//! Depth first from level 0: a tile's geometry is clipped (with its buffer)
//! from its parent's, then simplified for the tile's level, quantized,
//! triangulated and written. A tile with nothing in it is skipped with its
//! whole subtree.

use std::collections::{HashMap, HashSet};

use earcut::Earcut;
use model::map::TileId;
use model::map::fgm::{self, LabelParams, SectionData, SectionKind};

use crate::clip::{self, Geo, Pt};
use crate::label::{self, LabelSet};
use crate::store::Layer;
use crate::{GeoError, ImportOptions, ImportStats};

/// Display size of a tile in pixels: the simplification tolerance and the
/// point thinning grid are measured in these pixels.
pub(crate) const TILE_PX: f64 = 512.0;

/// Label anchors are thinned to one per cell this many pixels wide below
/// the deepest level.
pub(crate) const LABEL_CELL_PX: f64 = 64.0;

/// Receives each written tile.
pub(crate) type Emit<'a> = dyn FnMut(TileId, &[u8]) -> Result<(), GeoError> + 'a;

struct Scratch<'a> {
    earcut: Earcut<f64>,
    ring: Vec<[f64; 2]>,
    /// Per vertex of `ring`: its edge to the next vertex is a cut.
    ring_cut: Vec<bool>,
    holes: Vec<u32>,
    tris: Vec<u32>,
    quant: Vec<u32>,
    seen: HashSet<(u32, u32)>,
    out: Vec<u8>,
    sections: Vec<LayerBuffers<'a>>,
    /// Label anchors of the tile being written: (layer, anchor).
    order: Vec<(u32, u32)>,
}

/// One layer's streams for the tile being written.
#[derive(Default)]
struct LayerBuffers<'a> {
    fill_v: Vec<u32>,
    fill_i: Vec<u32>,
    fill_starts: Vec<u32>,
    fill_feat: Vec<u32>,
    /// Edge flags over `fill_v`, packed; empty while no edge is cut.
    fill_cut: Vec<u32>,
    line_v: Vec<u32>,
    line_starts: Vec<u32>,
    line_feat: Vec<u32>,
    point_v: Vec<u32>,
    point_starts: Vec<u32>,
    point_feat: Vec<u32>,
    label_v: Vec<u32>,
    label_starts: Vec<u32>,
    label_feat: Vec<u32>,
    label_params: Vec<LabelParams>,
    strings: Vec<&'a str>,
    string_ids: HashMap<&'a str, u32>,
}

impl LayerBuffers<'_> {
    fn clear(&mut self) {
        for v in [
            &mut self.fill_v,
            &mut self.fill_i,
            &mut self.fill_starts,
            &mut self.fill_feat,
            &mut self.fill_cut,
            &mut self.line_v,
            &mut self.line_starts,
            &mut self.line_feat,
            &mut self.point_v,
            &mut self.point_starts,
            &mut self.point_feat,
            &mut self.label_v,
            &mut self.label_starts,
            &mut self.label_feat,
        ] {
            v.clear();
        }
        self.label_params.clear();
        self.strings.clear();
        self.string_ids.clear();
        self.fill_starts.push(0);
        self.line_starts.push(0);
        self.point_starts.push(0);
        self.label_starts.push(0);
    }
}

/// The deepest level the data needs. Paths: about four pixels per median
/// segment. Points: the first level at which no two distinct points share
/// a pixel, so no point is thinned away there. At most level 20 for paths
/// and 16 for points; an explicit `max_zoom` goes deeper.
pub(crate) fn auto_max_zoom(layers: &[Layer]) -> u8 {
    let mut lengths: Vec<f64> = Vec::new();
    for layer in layers {
        for p in 0..layer.path_count() {
            for w in layer.coords[layer.path(p)].windows(2) {
                let d = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
                if d > 0.0 {
                    lengths.push(d);
                }
            }
        }
    }
    let path_z = if lengths.is_empty() {
        0
    } else {
        let mid = lengths.len() / 2;
        let (_, median, _) = lengths.select_nth_unstable_by(mid, f64::total_cmp);
        (4.0 / (TILE_PX * *median)).log2().ceil().clamp(0.0, 20.0) as u8
    };
    let mut point_z = 0;
    let mut cells: HashSet<(u64, u64)> = HashSet::new();
    let distinct = |z: u32, cells: &mut HashSet<(u64, u64)>| {
        cells.clear();
        let n = TILE_PX * (1u64 << z) as f64;
        for layer in layers {
            for (_, [x, y]) in &layer.points {
                cells.insert(((x * n) as u64, (y * n) as u64));
            }
        }
        cells.len()
    };
    if layers.iter().any(|l| !l.points.is_empty()) {
        let all = distinct(30, &mut cells);
        while point_z < 16 && distinct(u32::from(point_z), &mut cells) < all {
            point_z += 1;
        }
    }
    if lengths.is_empty() && point_z == 0 && layers.iter().all(|l| l.points.is_empty()) {
        return 0;
    }
    path_z.max(point_z)
}

pub(crate) fn run(
    layers: &[Layer],
    opts: &ImportOptions,
    max_zoom: u8,
    emit: &mut Emit<'_>,
) -> Result<ImportStats, GeoError> {
    // Number texts are formatted first so the label sets can borrow them.
    let label_opts: Vec<Option<&crate::LabelOptions>> = layers
        .iter()
        .map(|l| opts.labels.iter().find(|o| o.layer == l.name))
        .collect();
    let numbers: Vec<Vec<Option<String>>> = layers
        .iter()
        .zip(&label_opts)
        .map(|(l, o)| o.map(|o| label::number_texts(l, o)).unwrap_or_default())
        .collect();
    let sets: Vec<Option<LabelSet<'_>>> = layers
        .iter()
        .zip(&label_opts)
        .zip(&numbers)
        .map(|((l, o), n)| o.map(|o| label::build(l, o, n, max_zoom)))
        .collect();
    let mut roots: Vec<Geo> = layers.iter().map(Geo::from_layer).collect();
    for (geo, set) in roots.iter_mut().zip(&sets) {
        if let Some(set) = set {
            geo.labels.extend(
                set.anchors
                    .iter()
                    .enumerate()
                    .map(|(i, a)| (i as u32, a.pos)),
            );
        }
    }
    let mut scratch = Scratch {
        earcut: Earcut::new(),
        ring: Vec::new(),
        ring_cut: Vec::new(),
        holes: Vec::new(),
        tris: Vec::new(),
        quant: Vec::new(),
        seen: HashSet::new(),
        out: Vec::new(),
        sections: (0..layers.len()).map(|_| LayerBuffers::default()).collect(),
        order: Vec::new(),
    };
    let mut stats = ImportStats {
        min_zoom: opts.min_zoom,
        max_zoom,
        ..ImportStats::default()
    };
    let root = TileId { z: 0, x: 0, y: 0 };
    let root_refs: Vec<&Geo> = roots.iter().collect();
    let ctx = Ctx {
        opts,
        max_zoom,
        sets: &sets,
    };
    descend(
        root,
        &root_refs,
        &HashSet::new(),
        &ctx,
        &mut scratch,
        &mut stats,
        emit,
    )?;
    Ok(stats)
}

/// What every tile of one run reads.
struct Ctx<'r, 'a> {
    opts: &'r ImportOptions,
    max_zoom: u8,
    sets: &'r [Option<LabelSet<'a>>],
}

/// `parent_labels` are the label anchors (layer, anchor) the parent tile
/// kept: they place first here, so a label kept at one level is kept at
/// every deeper level.
fn descend<'a>(
    tile: TileId,
    geos: &[&Geo],
    parent_labels: &HashSet<(u32, u32)>,
    ctx: &Ctx<'_, 'a>,
    scratch: &mut Scratch<'a>,
    stats: &mut ImportStats,
    emit: &mut Emit<'_>,
) -> Result<(), GeoError> {
    let (opts, max_zoom) = (ctx.opts, ctx.max_zoom);
    if geos.iter().all(|g| g.is_empty()) {
        return Ok(());
    }
    let mut kept = HashSet::new();
    if tile.z >= opts.min_zoom {
        encode(tile, geos, ctx, parent_labels, &mut kept, scratch, stats)?;
        if !scratch.out.is_empty() {
            emit(tile, &scratch.out)?;
        }
    } else {
        // Above the first level written, every anchor stays eligible.
        kept.clone_from(parent_labels);
    }
    if tile.z >= max_zoom {
        return Ok(());
    }
    let Some(children) = tile.children() else {
        return Ok(());
    };
    let mut clipped: Vec<Geo> = (0..geos.len()).map(|_| Geo::default()).collect();
    for child in children {
        let bounds = buffered(child, opts.buffer);
        for (g, out) in geos.iter().zip(clipped.iter_mut()) {
            g.clip(bounds, out);
        }
        let refs: Vec<&Geo> = clipped.iter().collect();
        descend(child, &refs, &kept, ctx, scratch, stats, emit)?;
    }
    Ok(())
}

fn buffered(tile: TileId, buffer: u32) -> [f64; 4] {
    let [x0, y0, x1, y1] = tile.world_bounds();
    let b = (x1 - x0) * f64::from(buffer) / 65_536.0;
    [x0 - b, y0 - b, x1 + b, y1 + b]
}

/// Encodes one tile into `scratch.out` (left empty when nothing survives)
/// and the label anchors it kept into `kept`.
fn encode<'a>(
    tile: TileId,
    geos: &[&Geo],
    ctx: &Ctx<'_, 'a>,
    parent_labels: &HashSet<(u32, u32)>,
    kept: &mut HashSet<(u32, u32)>,
    s: &mut Scratch<'a>,
    stats: &mut ImportStats,
) -> Result<(), GeoError> {
    let (opts, max_zoom) = (ctx.opts, ctx.max_zoom);
    let scale = (1u64 << tile.z) as f64;
    let [ox, oy, _, _] = tile.world_bounds();
    let tol = if tile.z >= max_zoom {
        0.0
    } else {
        opts.simplify_px / (TILE_PX * scale)
    };
    let tol_sq = tol * tol;
    let q = |p: &Pt| -> (u16, u16) {
        (
            fgm::quantize((p[0] - ox) * scale, opts.buffer),
            fgm::quantize((p[1] - oy) * scale, opts.buffer),
        )
    };
    for (li, geo) in geos.iter().enumerate() {
        let b = &mut s.sections[li];
        b.clear();
        // Fills: one item per ring, in ring order, so the ring's outline
        // can be drawn from the fill's own vertices; the triangles of a
        // polygon index across its rings.
        let mut k = 0;
        while k < geo.polys.len() {
            let feature = geo.polys[k].feature;
            while k < geo.polys.len() && geo.polys[k].feature == feature {
                let poly = geo.polys[k];
                k += 1;
                s.ring.clear();
                s.ring_cut.clear();
                s.holes.clear();
                for r in 0..poly.path_count {
                    let ring = geo.path(poly.first_path + r);
                    let start = s.ring.len();
                    if tol_sq > 0.0 && ring_area(ring).abs() < tol_sq {
                        if r == 0 {
                            break;
                        }
                        continue;
                    }
                    // A kept vertex's edge covers the edges of the
                    // vertices dropped after it: it is a cut only if they
                    // all are. A repeated vertex hands its edge to the one
                    // it repeats, whose own edge has no length.
                    let mut last = None;
                    let mut lead = true;
                    for p in ring {
                        let cut = clip::is_cut(p);
                        if p[2] > tol_sq || tol_sq == 0.0 {
                            let v = q(p);
                            if last != Some(v) {
                                s.ring.push([f64::from(v.0), f64::from(v.1)]);
                                s.ring_cut.push(cut);
                                last = Some(v);
                            } else if let Some(c) = s.ring_cut.last_mut() {
                                *c = cut;
                            }
                        } else if s.ring.len() > start {
                            if let Some(c) = s.ring_cut.last_mut() {
                                *c &= cut;
                            }
                        } else {
                            lead &= cut;
                        }
                    }
                    if s.ring.len() > start
                        && let Some(c) = s.ring_cut.last_mut()
                    {
                        *c &= lead;
                    }
                    if s.ring.len() > start + 1 && s.ring[start] == s.ring[s.ring.len() - 1] {
                        s.ring.pop();
                        s.ring_cut.pop();
                    }
                    if s.ring.len() - start < 3 {
                        s.ring.truncate(start);
                        s.ring_cut.truncate(start);
                        if r == 0 {
                            break;
                        }
                        continue;
                    }
                    if r > 0 || start > 0 {
                        s.holes.push(start as u32);
                    }
                }
                if s.ring.len() < 3 {
                    continue;
                }
                s.earcut
                    .earcut(s.ring.iter().copied(), &s.holes, &mut s.tris);
                if s.tris.is_empty() {
                    continue;
                }
                let base = b.fill_v.len() as u32;
                b.fill_v.extend(
                    s.ring
                        .iter()
                        .map(|&[x, y]| fgm::pack_vertex(x as u16, y as u16)),
                );
                for (k, _) in s.ring_cut.iter().enumerate().filter(|(_, c)| **c) {
                    let v = base as usize + k;
                    if b.fill_cut.len() <= v / 32 {
                        b.fill_cut.resize(v / 32 + 1, 0);
                    }
                    b.fill_cut[v / 32] |= 1 << (v % 32);
                }
                b.fill_i.extend(s.tris.iter().map(|&i| base + i));
                for &hole in &s.holes {
                    b.fill_starts.push(base + hole);
                    b.fill_feat.push(feature);
                }
                b.fill_starts.push(b.fill_v.len() as u32);
                b.fill_feat.push(feature);
            }
        }
        // Lines: one item per run.
        for &(feature, path) in &geo.lines {
            let line = geo.path(path);
            if tol > 0.0 && path_length(line) < tol {
                continue;
            }
            s.quant.clear();
            for p in line {
                if p[2] > tol_sq || tol_sq == 0.0 {
                    let (x, y) = q(p);
                    let v = fgm::pack_vertex(x, y);
                    if s.quant.last() != Some(&v) {
                        s.quant.push(v);
                    }
                }
            }
            if s.quant.len() >= 2 {
                b.line_v.extend_from_slice(&s.quant);
                b.line_starts.push(b.line_v.len() as u32);
                b.line_feat.push(feature);
            }
        }
        // Points: below the deepest level, one per pixel of the tile.
        s.seen.clear();
        for &(feature, [x, y]) in &geo.points {
            if tile.z < max_zoom {
                let cell = (
                    ((x - ox) * scale * TILE_PX).floor() as i64,
                    ((y - oy) * scale * TILE_PX).floor() as i64,
                );
                if !s.seen.insert((cell.0 as u32, cell.1 as u32)) {
                    continue;
                }
            }
            let (qx, qy) = q(&[x, y, 0.0, 0.0]);
            b.point_v.push(fgm::pack_vertex(qx, qy));
            b.point_starts.push(b.point_v.len() as u32);
            b.point_feat.push(feature);
        }
        if let Some(set) = &ctx.sets[li] {
            labels(
                tile,
                li as u32,
                geo,
                set,
                parent_labels,
                kept,
                max_zoom,
                opts.buffer,
                s,
            );
        }
    }
    for b in &mut s.sections {
        if !b.fill_cut.is_empty() {
            b.fill_cut.resize(b.fill_v.len().div_ceil(32), 0);
        }
    }
    let mut sections: Vec<SectionData<'_>> = Vec::new();
    for (li, b) in s.sections.iter().enumerate() {
        if !b.fill_feat.is_empty() {
            sections.push(SectionData {
                layer: li as u32,
                kind: SectionKind::Fill,
                vertices: &b.fill_v,
                indices: &b.fill_i,
                item_starts: &b.fill_starts,
                item_features: &b.fill_feat,
                edge_flags: &b.fill_cut,
                labels: &[],
                strings: &[],
            });
        }
        if !b.line_feat.is_empty() {
            sections.push(SectionData {
                layer: li as u32,
                kind: SectionKind::Line,
                vertices: &b.line_v,
                indices: &[],
                item_starts: &b.line_starts,
                item_features: &b.line_feat,
                edge_flags: &[],
                labels: &[],
                strings: &[],
            });
        }
        if !b.point_feat.is_empty() {
            sections.push(SectionData {
                layer: li as u32,
                kind: SectionKind::Point,
                vertices: &b.point_v,
                indices: &[],
                item_starts: &b.point_starts,
                item_features: &b.point_feat,
                edge_flags: &[],
                labels: &[],
                strings: &[],
            });
        }
        if !b.label_feat.is_empty() {
            sections.push(SectionData {
                layer: li as u32,
                kind: SectionKind::Label,
                vertices: &b.label_v,
                indices: &[],
                item_starts: &b.label_starts,
                item_features: &b.label_feat,
                labels: &b.label_params,
                strings: &b.strings,
                edge_flags: &[],
            });
        }
    }
    if sections.is_empty() {
        s.out.clear();
        return Ok(());
    }
    fgm::write_tile(&sections, opts.buffer, &mut s.out)?;
    stats.tiles += 1;
    stats.bytes += s.out.len() as u64;
    for sec in &sections {
        if sec.kind == SectionKind::Label {
            stats.labels += sec.labels.len() as u64;
            continue;
        }
        stats.vertices += sec.vertices.len() as u64;
        stats.triangles += sec.indices.len() as u64 / 3;
    }
    if let Ok(view) = fgm::TileView::parse(&s.out) {
        stats.label_text_bytes += (s.out.len() - view.gpu_len()) as u64;
    }
    Ok(())
}

/// Writes layer `layer`'s label anchors for `tile` into its buffers: the
/// anchors inside the tile's own rectangle that appear at its level, the
/// parent's kept ones first, then by priority, feature and anchor; below
/// the deepest level one per `LABEL_CELL_PX` cell.
#[allow(clippy::too_many_arguments)]
fn labels<'a>(
    tile: TileId,
    layer: u32,
    geo: &Geo,
    set: &LabelSet<'a>,
    parent_labels: &HashSet<(u32, u32)>,
    kept: &mut HashSet<(u32, u32)>,
    max_zoom: u8,
    buffer: u32,
    s: &mut Scratch<'a>,
) {
    let scale = (1u64 << tile.z) as f64;
    let [ox, oy, ex, ey] = tile.world_bounds();
    s.order.clear();
    for &(anchor, [x, y]) in &geo.labels {
        // Half-open, so an anchor on a shared edge is written once.
        let inside = x >= ox && x < ex && y >= oy && y < ey;
        if inside && set.anchors[anchor as usize].min_level <= tile.z {
            s.order.push((layer, anchor));
        }
    }
    s.order.sort_by_key(|key| {
        let a = &set.anchors[key.1 as usize];
        (
            !parent_labels.contains(key),
            set.priority[a.feature as usize],
            a.feature,
            key.1,
        )
    });
    s.seen.clear();
    let b = &mut s.sections[layer as usize];
    let cells = TILE_PX / LABEL_CELL_PX;
    for &key in &s.order {
        let a = &set.anchors[key.1 as usize];
        let Some(text) = set.text[a.feature as usize] else {
            continue;
        };
        let [x, y] = a.pos;
        if tile.z < max_zoom {
            let cell = (
                (((x - ox) * scale * cells).floor() as u32),
                (((y - oy) * scale * cells).floor() as u32),
            );
            if !s.seen.insert(cell) {
                continue;
            }
        }
        kept.insert(key);
        let next = b.strings.len() as u32;
        let id = *b.string_ids.entry(text).or_insert(next);
        if id == next {
            b.strings.push(text);
        }
        b.label_v.push(fgm::pack_vertex(
            fgm::quantize((x - ox) * scale, buffer),
            fgm::quantize((y - oy) * scale, buffer),
        ));
        b.label_starts.push(b.label_v.len() as u32);
        b.label_feat.push(a.feature);
        b.label_params.push(LabelParams {
            priority: set.priority[a.feature as usize],
            placement: a.placement,
            angle: a.angle,
            run_px: (a.run * TILE_PX * scale).round().min(f64::from(u16::MAX)) as u16,
            text: id,
        });
    }
}

fn ring_area(ring: &[Pt]) -> f64 {
    let n = ring.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

fn path_length(path: &[Pt]) -> f64 {
    path.windows(2)
        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::clip_ring;
    use crate::store::Poly;
    use model::map::fgm::TileView;

    /// A square with a square hole, in world units.
    fn layer() -> Layer {
        let mut l = Layer::new("t");
        let outer = [[0.2, 0.2], [0.7, 0.2], [0.7, 0.7], [0.2, 0.7], [0.2, 0.2]];
        let hole = [[0.3, 0.3], [0.3, 0.4], [0.4, 0.4], [0.4, 0.3], [0.3, 0.3]];
        for ring in [&outer[..], &hole[..]] {
            l.coords.extend_from_slice(ring);
            l.path_starts.push(l.coords.len() as u32);
        }
        l.polys.push(Poly {
            feature: 0,
            first_path: 0,
            path_count: 2,
        });
        l.feature_count = 1;
        l
    }

    /// At every level, the triangles of all tiles, each cut to its own tile
    /// (the buffer overlaps neighbours), cover the polygon's area.
    #[test]
    fn fills_cover_the_polygon_at_every_level() {
        let layers = [layer()];
        let opts = ImportOptions {
            max_zoom: Some(4),
            ..ImportOptions::default()
        };
        let mut area = [0.0f64; 5];
        let mut emit = |tile: TileId, bytes: &[u8]| -> Result<(), GeoError> {
            let view = TileView::parse(bytes).unwrap();
            view.validate().unwrap();
            let s = view.section(0).unwrap();
            let scale = (1u64 << tile.z) as f64;
            let (mut a, mut b) = (Vec::new(), Vec::new());
            for t in 0..s.index_count / 3 {
                let tri: Vec<Pt> = (0..3)
                    .map(|k| {
                        let (x, y) = view.vertex(&s, view.index(&s, 3 * t + k));
                        [
                            fgm::dequantize(x, view.buffer()),
                            fgm::dequantize(y, view.buffer()),
                            0.0,
                            0.0,
                        ]
                    })
                    .collect();
                clip_ring(&tri, [0.0, 0.0, 1.0, 1.0], &mut a, &mut b);
                area[tile.z as usize] += ring_area(&a).abs() / (scale * scale);
            }
            Ok(())
        };
        run(&layers, &opts, 4, &mut emit).unwrap();
        let exact = 0.5 * 0.5 - 0.1 * 0.1;
        for (z, a) in area.iter().enumerate() {
            // Each edge may move by half a quantization step.
            let step = (1.0 + 2.0 / 32.0) / 65_535.0 / (1u64 << z) as f64;
            let perimeter = 4.0 * 0.5 + 4.0 * 0.1;
            assert!(
                (a - exact).abs() < perimeter * step,
                "level {z}: {a} vs {exact}"
            );
        }
    }

    #[test]
    fn empty_tiles_are_not_written() {
        let layers = [layer()];
        let opts = ImportOptions {
            max_zoom: Some(3),
            ..ImportOptions::default()
        };
        let mut tiles = Vec::new();
        run(&layers, &opts, 3, &mut |t, _| {
            tiles.push(t);
            Ok(())
        })
        .unwrap();
        // Level 3: the square spans world 0.2..0.7, tiles 1..=5 of 8 per axis.
        assert_eq!(tiles.iter().filter(|t| t.z == 3).count(), 25);
        assert!(tiles.iter().all(|t| t.z > 0 || (t.x, t.y) == (0, 0)));
    }
}
