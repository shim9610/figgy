//! Tile addresses in the pyramid, and their PMTiles v3 ids.

/// The deepest level a tile id can name. PMTiles v3 ids are 64-bit and
/// cover levels 0 to 31; the map format names this limit (rule G8).
pub const MAX_LEVEL: u8 = 31;

/// One tile of the pyramid: level `z`, column `x` (east) and row `y`
/// (south), both in `0..2^z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    /// The tile, or `None` when `z` is past [`MAX_LEVEL`] or `x` or `y` is
    /// outside the level.
    pub fn new(z: u8, x: u32, y: u32) -> Option<Self> {
        if z > MAX_LEVEL {
            return None;
        }
        let n = 1u64 << z;
        (u64::from(x) < n && u64::from(y) < n).then_some(Self { z, x, y })
    }

    /// The tile's span in world units (`super::mercator`):
    /// `[min_x, min_y, max_x, max_y]`.
    pub fn world_bounds(self) -> [f64; 4] {
        let size = 1.0 / (1u64 << self.z) as f64;
        let x = f64::from(self.x) * size;
        let y = f64::from(self.y) * size;
        [x, y, x + size, y + size]
    }

    /// The parent tile, `None` at level 0.
    pub fn parent(self) -> Option<Self> {
        (self.z > 0).then(|| Self {
            z: self.z - 1,
            x: self.x >> 1,
            y: self.y >> 1,
        })
    }

    /// The four children, `None` at [`MAX_LEVEL`]. Order: (0,0), (1,0),
    /// (0,1), (1,1) in child-local x and y.
    pub fn children(self) -> Option<[Self; 4]> {
        (self.z < MAX_LEVEL).then(|| {
            let (z, x, y) = (self.z + 1, self.x << 1, self.y << 1);
            [
                Self { z, x, y },
                Self { z, x: x + 1, y },
                Self { z, x, y: y + 1 },
                Self {
                    z,
                    x: x + 1,
                    y: y + 1,
                },
            ]
        })
    }

    /// The PMTiles v3 tile id: the count of tiles on every lower level plus
    /// the tile's position on its level's Hilbert curve.
    pub fn pmtiles_id(self) -> u64 {
        let base = ((1u64 << (2 * u32::from(self.z))) - 1) / 3;
        base + hilbert_index(self.z, self.x, self.y)
    }

    /// The tile a PMTiles v3 id names, `None` past the last level.
    pub fn from_pmtiles_id(id: u64) -> Option<Self> {
        let mut z = 0u8;
        let mut base = 0u64;
        loop {
            let count = 1u64 << (2 * u32::from(z));
            if id - base < count {
                let (x, y) = hilbert_point(z, id - base);
                return Some(Self { z, x, y });
            }
            if z == MAX_LEVEL {
                return None;
            }
            base += count;
            z += 1;
        }
    }
}

/// Position of `(x, y)` on the Hilbert curve of order `z`, as the PMTiles
/// v3 specification defines it.
fn hilbert_index(z: u8, x: u32, y: u32) -> u64 {
    let n = 1u64 << z;
    let (mut x, mut y) = (u64::from(x), u64::from(y));
    let mut d = 0u64;
    let mut s = n / 2;
    while s > 0 {
        let rx = u64::from(x & s > 0);
        let ry = u64::from(y & s > 0);
        d += s * s * ((3 * rx) ^ ry);
        rotate(n, &mut x, &mut y, rx, ry);
        s /= 2;
    }
    d
}

/// Inverse of [`hilbert_index`].
fn hilbert_point(z: u8, d: u64) -> (u32, u32) {
    let n = 1u64 << z;
    let (mut x, mut y) = (0u64, 0u64);
    let mut t = d;
    let mut s = 1u64;
    while s < n {
        let rx = 1 & (t / 2);
        let ry = 1 & (t ^ rx);
        rotate(s, &mut x, &mut y, rx, ry);
        x += s * rx;
        y += s * ry;
        t /= 4;
        s *= 2;
    }
    (x as u32, y as u32)
}

fn rotate(n: u64, x: &mut u64, y: &mut u64, rx: u64, ry: u64) {
    if ry == 0 {
        if rx == 1 {
            *x = n - 1 - *x;
            *y = n - 1 - *y;
        }
        core::mem::swap(x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(z: u8, x: u32, y: u32) -> u64 {
        TileId::new(z, x, y).unwrap().pmtiles_id()
    }

    /// Reference values from the PMTiles v3 specification's test suite.
    #[test]
    fn pmtiles_ids_match_the_specification() {
        assert_eq!(id(0, 0, 0), 0);
        assert_eq!(id(1, 1, 0), 4);
        assert_eq!(id(2, 1, 3), 11);
        assert_eq!(id(3, 3, 0), 26);
        assert_eq!(id(20, 0, 0), 366_503_875_925);
        assert_eq!(id(21, 0, 0), 1_466_015_503_701);
        assert_eq!(id(26, 0, 0), 1_501_199_875_790_165);
    }

    #[test]
    fn ids_round_trip() {
        for z in 0..=6u8 {
            let n = 1u32 << z;
            for x in 0..n {
                for y in 0..n {
                    let t = TileId::new(z, x, y).unwrap();
                    assert_eq!(TileId::from_pmtiles_id(t.pmtiles_id()), Some(t));
                }
            }
        }
        let deep = TileId::new(MAX_LEVEL, 123_456_789, 2_000_000_001).unwrap();
        assert_eq!(TileId::from_pmtiles_id(deep.pmtiles_id()), Some(deep));
        let max_id = ((1u64 << 62) - 1) / 3 + (1u64 << 62) - 1;
        assert_eq!(max_id, 6_148_914_691_236_517_204);
        let last = TileId::from_pmtiles_id(max_id).unwrap();
        assert_eq!(last.z, MAX_LEVEL);
        assert_eq!(last.pmtiles_id(), max_id);
        assert_eq!(TileId::from_pmtiles_id(max_id + 1), None);
    }

    #[test]
    fn parent_and_children() {
        let t = TileId::new(5, 17, 9).unwrap();
        for c in t.children().unwrap() {
            assert_eq!(c.parent(), Some(t));
        }
        assert!(TileId::new(2, 4, 0).is_none());
        assert!(TileId::new(32, 0, 0).is_none());
    }
}
