//! Tile geometry: paths with a per-vertex importance, clipped from a parent
//! tile into its children.
//!
//! Rings are stored open (the closing vertex is implied). A vertex's
//! importance is the squared distance, in world units, at which
//! Douglas–Peucker would first drop it (`f64::INFINITY` for path ends and
//! clip intersections), so a level keeps the vertices whose importance
//! exceeds its squared tolerance. This is the scheme of geojson-vt.

use crate::store::{Layer, Poly};

/// One vertex: world x, world y, importance.
pub(crate) type Pt = [f64; 3];

/// The geometry of one layer inside one tile (or the whole world at the
/// root).
#[derive(Clone, Debug, Default)]
pub(crate) struct Geo {
    pub pts: Vec<Pt>,
    /// Path `i` is `pts[starts[i]..starts[i + 1]]`.
    pub starts: Vec<u32>,
    pub polys: Vec<Poly>,
    pub lines: Vec<(u32, u32)>,
    pub points: Vec<(u32, [f64; 2])>,
    /// `(anchor, position)` of every label anchor: the anchor indexes the
    /// layer's label set.
    pub labels: Vec<(u32, [f64; 2])>,
}

impl Geo {
    pub(crate) fn is_empty(&self) -> bool {
        self.polys.is_empty()
            && self.lines.is_empty()
            && self.points.is_empty()
            && self.labels.is_empty()
    }

    pub(crate) fn path(&self, i: u32) -> &[Pt] {
        &self.pts[self.starts[i as usize] as usize..self.starts[i as usize + 1] as usize]
    }

    fn begin(&mut self) {
        if self.starts.is_empty() {
            self.starts.push(0);
        }
    }

    fn push_path(&mut self, path: &[Pt]) -> u32 {
        self.begin();
        self.pts.extend_from_slice(path);
        self.starts.push(self.pts.len() as u32);
        (self.starts.len() - 2) as u32
    }

    /// The whole layer, with importances computed and rings opened.
    pub(crate) fn from_layer(layer: &Layer) -> Self {
        let mut geo = Self {
            starts: vec![0],
            ..Self::default()
        };
        let mut scratch: Vec<Pt> = Vec::new();
        for poly in &layer.polys {
            let first = geo.starts.len() as u32 - 1;
            let mut count = 0;
            for p in poly.first_path..poly.first_path + poly.path_count {
                load(&layer.coords[layer.path(p)], true, &mut scratch);
                if scratch.len() >= 3 {
                    geo.push_path(&scratch);
                    count += 1;
                } else if p == poly.first_path {
                    break;
                }
            }
            if count > 0 {
                geo.polys.push(Poly {
                    feature: poly.feature,
                    first_path: first,
                    path_count: count,
                });
            }
        }
        for &(feature, path) in &layer.lines {
            load(&layer.coords[layer.path(path)], false, &mut scratch);
            if scratch.len() >= 2 {
                let i = geo.push_path(&scratch);
                geo.lines.push((feature, i));
            }
        }
        geo.points.extend_from_slice(&layer.points);
        geo
    }

    /// The part of this geometry inside `bounds` (`[min_x, min_y, max_x,
    /// max_y]` in world units).
    pub(crate) fn clip(&self, bounds: [f64; 4], out: &mut Self) {
        out.pts.clear();
        out.starts.clear();
        out.starts.push(0);
        out.polys.clear();
        out.lines.clear();
        out.points.clear();
        out.labels.clear();
        let mut a: Vec<Pt> = Vec::new();
        let mut b: Vec<Pt> = Vec::new();
        for poly in &self.polys {
            let first = out.starts.len() as u32 - 1;
            let mut count = 0;
            for p in poly.first_path..poly.first_path + poly.path_count {
                let ring = self.path(p);
                match classify(ring, bounds) {
                    Side::Outside => {}
                    Side::Inside => {
                        out.push_path(ring);
                        count += 1;
                    }
                    Side::Crossing => {
                        clip_ring(ring, bounds, &mut a, &mut b);
                        if a.len() >= 3 {
                            out.push_path(&a);
                            count += 1;
                        }
                    }
                }
                if count == 0 {
                    // The outer ring is gone: so are its holes.
                    break;
                }
            }
            if count > 0 {
                out.polys.push(Poly {
                    feature: poly.feature,
                    first_path: first,
                    path_count: count,
                });
            }
        }
        for &(feature, path) in &self.lines {
            let line = self.path(path);
            match classify(line, bounds) {
                Side::Outside => {}
                Side::Inside => {
                    let i = out.push_path(line);
                    out.lines.push((feature, i));
                }
                Side::Crossing => clip_line(line, bounds, feature, &mut a, out),
            }
        }
        for &(feature, [x, y]) in &self.points {
            if x >= bounds[0] && x <= bounds[2] && y >= bounds[1] && y <= bounds[3] {
                out.points.push((feature, [x, y]));
            }
        }
        for &(anchor, [x, y]) in &self.labels {
            if x >= bounds[0] && x <= bounds[2] && y >= bounds[1] && y <= bounds[3] {
                out.labels.push((anchor, [x, y]));
            }
        }
    }
}

/// Copies a path into `out` with Douglas–Peucker importances. A ring loses
/// its closing vertex.
fn load(coords: &[[f64; 2]], ring: bool, out: &mut Vec<Pt>) {
    out.clear();
    out.extend(coords.iter().map(|&[x, y]| [x, y, 0.0]));
    if ring {
        // Treat the ring as closed for the importances, then open it.
        if out.len() >= 2 && out[0][..2] == out[out.len() - 1][..2] {
            out.pop();
        }
        if out.len() < 3 {
            return;
        }
        let first = out[0];
        out.push(first);
        importance(out);
        out.pop();
    } else {
        importance(out);
    }
}

/// Douglas–Peucker importances over a whole path, iteratively.
fn importance(pts: &mut [Pt]) {
    let n = pts.len();
    if n == 0 {
        return;
    }
    pts[0][2] = f64::INFINITY;
    pts[n - 1][2] = f64::INFINITY;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((first, last)) = stack.pop() {
        if last <= first + 1 {
            continue;
        }
        let (mut best, mut index) = (0.0f64, first);
        let (a, b) = (pts[first], pts[last]);
        for (i, p) in pts.iter().enumerate().take(last).skip(first + 1) {
            let d = seg_dist_sq(p, &a, &b);
            if d > best {
                best = d;
                index = i;
            }
        }
        if best > 0.0 {
            pts[index][2] = best;
            stack.push((first, index));
            stack.push((index, last));
        }
    }
}

fn seg_dist_sq(p: &Pt, a: &Pt, b: &Pt) -> f64 {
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
    let (ex, ey) = (p[0] - x, p[1] - y);
    ex * ex + ey * ey
}

enum Side {
    Inside,
    Outside,
    Crossing,
}

fn classify(path: &[Pt], b: [f64; 4]) -> Side {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for p in path {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    if min_x >= b[0] && max_x <= b[2] && min_y >= b[1] && max_y <= b[3] {
        Side::Inside
    } else if max_x < b[0] || min_x > b[2] || max_y < b[1] || min_y > b[3] {
        Side::Outside
    } else {
        Side::Crossing
    }
}

/// Sutherland–Hodgman against the four edges of `b`. The result is in `a`.
pub(crate) fn clip_ring(ring: &[Pt], b: [f64; 4], a: &mut Vec<Pt>, tmp: &mut Vec<Pt>) {
    a.clear();
    a.extend_from_slice(ring);
    for edge in 0..4 {
        tmp.clear();
        let n = a.len();
        if n == 0 {
            return;
        }
        let inside = |p: &Pt| match edge {
            0 => p[0] >= b[0],
            1 => p[0] <= b[2],
            2 => p[1] >= b[1],
            _ => p[1] <= b[3],
        };
        for i in 0..n {
            let cur = a[i];
            let prev = a[(i + n - 1) % n];
            let (ci, pi) = (inside(&cur), inside(&prev));
            if ci {
                if !pi {
                    tmp.push(intersect(&prev, &cur, edge, b));
                }
                tmp.push(cur);
            } else if pi {
                tmp.push(intersect(&prev, &cur, edge, b));
            }
        }
        core::mem::swap(a, tmp);
    }
}

fn intersect(p: &Pt, q: &Pt, edge: usize, b: [f64; 4]) -> Pt {
    let (axis, value) = match edge {
        0 => (0, b[0]),
        1 => (0, b[2]),
        2 => (1, b[1]),
        _ => (1, b[3]),
    };
    let t = (value - p[axis]) / (q[axis] - p[axis]);
    let mut r = [
        p[0] + (q[0] - p[0]) * t,
        p[1] + (q[1] - p[1]) * t,
        f64::INFINITY,
    ];
    r[axis] = value;
    r
}

/// Liang–Barsky per segment; each run of kept segments becomes a line.
fn clip_line(line: &[Pt], b: [f64; 4], feature: u32, piece: &mut Vec<Pt>, out: &mut Geo) {
    piece.clear();
    let flush = |piece: &mut Vec<Pt>, out: &mut Geo| {
        if piece.len() >= 2 {
            piece[0][2] = f64::INFINITY;
            let last = piece.len() - 1;
            piece[last][2] = f64::INFINITY;
            let i = out.push_path(piece);
            out.lines.push((feature, i));
        }
        piece.clear();
    };
    for w in line.windows(2) {
        let (p, q) = (w[0], w[1]);
        match clip_segment(p, q, b) {
            None => flush(piece, out),
            Some((t0, t1)) => {
                let at = |t: f64, src: &Pt| -> Pt {
                    if t == 0.0 {
                        p
                    } else if t == 1.0 {
                        *src
                    } else {
                        [
                            p[0] + (q[0] - p[0]) * t,
                            p[1] + (q[1] - p[1]) * t,
                            f64::INFINITY,
                        ]
                    }
                };
                if piece.is_empty() || t0 > 0.0 {
                    flush(piece, out);
                    piece.push(at(t0, &q));
                }
                piece.push(at(t1, &q));
                if t1 < 1.0 {
                    flush(piece, out);
                }
            }
        }
    }
    flush(piece, out);
}

fn clip_segment(p: Pt, q: Pt, b: [f64; 4]) -> Option<(f64, f64)> {
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for (den, num) in [
        (-dx, p[0] - b[0]),
        (dx, b[2] - p[0]),
        (-dy, p[1] - b[1]),
        (dy, b[3] - p[1]),
    ] {
        if den == 0.0 {
            if num < 0.0 {
                return None;
            }
        } else {
            let t = num / den;
            if den < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 <= t1).then_some((t0, t1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        [x, y, 0.0]
    }

    #[test]
    fn ring_clipped_to_box() {
        let ring = [pt(-1.0, -1.0), pt(2.0, -1.0), pt(2.0, 2.0), pt(-1.0, 2.0)];
        let (mut a, mut b) = (Vec::new(), Vec::new());
        clip_ring(&ring, [0.0, 0.0, 1.0, 1.0], &mut a, &mut b);
        assert_eq!(a.len(), 4);
        for p in &a {
            assert!((p[0] == 0.0 || p[0] == 1.0) && (p[1] == 0.0 || p[1] == 1.0));
        }
    }

    #[test]
    fn line_split_into_pieces() {
        // In, out, in again.
        let line = [pt(0.1, 0.5), pt(2.0, 0.5), pt(2.0, 0.6), pt(0.2, 0.6)];
        let mut geo = Geo {
            starts: vec![0],
            ..Geo::default()
        };
        let mut piece = Vec::new();
        clip_line(&line, [0.0, 0.0, 1.0, 1.0], 7, &mut piece, &mut geo);
        assert_eq!(geo.lines.len(), 2);
        let first = geo.path(geo.lines[0].1);
        assert_eq!(first[0][..2], [0.1, 0.5]);
        assert_eq!(first[1][..2], [1.0, 0.5]);
        let second = geo.path(geo.lines[1].1);
        assert_eq!(second[0][..2], [1.0, 0.6]);
        assert_eq!(second[1][..2], [0.2, 0.6]);
    }

    #[test]
    fn importances_follow_douglas_peucker() {
        let mut pts = vec![pt(0.0, 0.0), pt(1.0, 0.1), pt(2.0, 0.0), pt(3.0, 1.0)];
        importance(&mut pts);
        assert!(pts[0][2].is_infinite() && pts[3][2].is_infinite());
        assert!(pts[2][2] > pts[1][2]);
    }
}
