//! Where a map chart puts a longitude and a latitude on its canvas, in
//! logical pixels and f64 (#699 phase 4): the camera at the centre of the
//! data area, `512 × 2^zoom` pixels per world, the y axis stretched by a
//! link's ratio. The map link and the map's data-anchored annotations read
//! the same placement the tiles are drawn with (`prepare::View`).

use model::map::{MapCamera, mercator};

use super::prepare::TILE_PX;
use crate::layout::RectF;

/// One map's placement on its canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub(crate) camera: MapCamera,
    /// The data area, logical pixels of the map's canvas.
    pub(crate) area: RectF,
    /// How much taller than wide the world is drawn (1: conformal).
    pub(crate) stretch: f64,
}

/// Latitude in degrees from the Web Mercator ordinate `atanh(sin φ)`,
/// within the square: `atan(sinh π)` rounds one ulp past
/// [`crate::config::AxisScale::MERCATOR_MAX_LATITUDE`], which a Web Mercator axis
/// refuses.
pub(crate) fn latitude(mercator_y: f64) -> f64 {
    let max = crate::config::AxisScale::MERCATOR_MAX_LATITUDE;
    mercator_y.sinh().atan().to_degrees().clamp(-max, max)
}

/// The Web Mercator ordinate of the square's edge, `π`.
pub(crate) const MERCATOR_EDGE: f64 = core::f64::consts::PI;

impl Placement {
    /// Logical pixels per world along x.
    pub(crate) fn world_px(&self) -> f64 {
        TILE_PX * self.camera.zoom.exp2()
    }

    fn center(&self) -> [f64; 2] {
        [
            f64::from(self.area.x) + f64::from(self.area.width) * 0.5,
            f64::from(self.area.y) + f64::from(self.area.height) * 0.5,
        ]
    }

    /// The longitude at canvas x `x`.
    pub(crate) fn lon_at(&self, x: f64) -> f64 {
        self.camera.lon + (x - self.center()[0]) / self.world_px() * 360.0
    }

    /// The world y (0 at the north edge of the square, 1 at the south) at
    /// canvas y `y`.
    fn world_y_at(&self, y: f64) -> f64 {
        self.camera.center_world()[1] + (y - self.center()[1]) / (self.world_px() * self.stretch)
    }

    /// The latitude at canvas y `y`, clamped to the square.
    pub(crate) fn lat_at(&self, y: f64) -> f64 {
        let m = (0.5 - self.world_y_at(y)) * 2.0 * core::f64::consts::PI;
        latitude(m.clamp(-MERCATOR_EDGE, MERCATOR_EDGE))
    }

    /// The canvas point of (`lon`, `lat`).
    #[cfg(test)]
    pub(crate) fn point(&self, lon: f64, lat: f64) -> [f64; 2] {
        let [cx, cy] = self.center();
        let [wx, wy] = mercator::lon_lat_to_world(lon, lat);
        let [ex, ey] = self.camera.center_world();
        let px = self.world_px();
        [cx + (wx - ex) * px, cy + (wy - ey) * px * self.stretch]
    }

    /// The canvas rows of the square's north and south edges.
    pub(crate) fn world_rows(&self) -> [f64; 2] {
        let [_, cy] = self.center();
        let ey = self.camera.center_world()[1];
        let px = self.world_px() * self.stretch;
        [cy - ey * px, cy + (1.0 - ey) * px]
    }
}

/// The view a chart's x range (longitudes) and y range (latitudes) over
/// its data area `area` asks of a map: its camera, and the stretch that
/// draws the y range over the area's height. `None` when the view is wider
/// than the world (zoom below 0) or deeper than `max_zoom`, or a range is
/// empty.
pub(crate) fn view_of(
    area: RectF,
    x: [f64; 2],
    y: [f64; 2],
    max_zoom: f64,
) -> Option<(MapCamera, f64)> {
    let (w, h) = (f64::from(area.width), f64::from(area.height));
    let span = x[1] - x[0];
    let (m0, m1) = (mercator::mercator_y(y[0]), mercator::mercator_y(y[1]));
    if !(span > 0.0 && m1 > m0 && w > 0.0 && h > 0.0) {
        return None;
    }
    let world_px = w * 360.0 / span;
    let zoom = (world_px / TILE_PX).log2();
    if !(zoom.is_finite() && (0.0..=max_zoom).contains(&zoom)) {
        return None;
    }
    let stretch = h / ((m1 - m0) / (2.0 * core::f64::consts::PI)) / world_px;
    let camera = MapCamera::new((x[0] + x[1]) * 0.5, latitude((m0 + m1) * 0.5), zoom);
    Some((camera, stretch))
}

/// The latitudes a conformal map shows over `height` pixels about the
/// middle of `y` when `x` spans `width` pixels: `y` widened or narrowed
/// about its Mercator middle, moved inside the square when it reaches past
/// an edge, and the whole square when it is taller than the world.
pub(crate) fn conformal_y(width: f64, height: f64, x: [f64; 2], y: [f64; 2]) -> [f64; 2] {
    let (m0, m1) = (mercator::mercator_y(y[0]), mercator::mercator_y(y[1]));
    let half = (x[1] - x[0]).to_radians() * height / width * 0.5;
    let edge = MERCATOR_EDGE;
    if half >= edge {
        return [latitude(-edge), latitude(edge)];
    }
    let middle = ((m0 + m1) * 0.5).clamp(-edge + half, edge - half);
    [latitude(middle - half), latitude(middle + half)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(zoom: f64, stretch: f64) -> Placement {
        Placement {
            camera: MapCamera::new(10.0, 50.0, zoom),
            area: RectF {
                x: 40.0,
                y: 30.0,
                width: 400.0,
                height: 300.0,
            },
            stretch,
        }
    }

    #[test]
    fn the_centre_of_the_area_is_the_camera() {
        let p = placement(6.0, 1.0);
        assert!((p.lon_at(240.0) - 10.0).abs() < 1e-12);
        assert!((p.lat_at(180.0) - 50.0).abs() < 1e-9);
        let [x, y] = p.point(10.0, 50.0);
        assert!(
            (x - 240.0).abs() < 1e-9 && (y - 180.0).abs() < 1e-9,
            "{x} {y}"
        );
    }

    #[test]
    fn point_and_the_inverse_agree_stretched_or_not() {
        for stretch in [1.0, 0.5, 2.5] {
            let p = placement(9.3, stretch);
            for (lon, lat) in [(9.5, 49.8), (10.4, 50.3), (10.0, 50.0)] {
                let [x, y] = p.point(lon, lat);
                assert!((p.lon_at(x) - lon).abs() < 1e-9, "{stretch} {lon}");
                assert!((p.lat_at(y) - lat).abs() < 1e-9, "{stretch} {lat}");
            }
        }
    }

    /// A chart view becomes the camera and stretch that place its corners
    /// on the corners of its area.
    #[test]
    fn view_of_places_the_ranges_on_the_area_edges() {
        let area = RectF {
            x: 60.0,
            y: 20.0,
            width: 500.0,
            height: 320.0,
        };
        for (x, y) in [
            ([-3.0, 4.0], [40.0, 44.0]),
            ([120.0, 121.0], [-33.9, -33.0]),
        ] {
            let (camera, stretch) = view_of(area, x, y, 31.0).expect("view");
            let p = Placement {
                camera,
                area,
                stretch,
            };
            let left = p.point(x[0], y[1]);
            let right = p.point(x[1], y[0]);
            assert!((left[0] - 60.0).abs() < 1e-6 && (left[1] - 20.0).abs() < 1e-6);
            assert!((right[0] - 560.0).abs() < 1e-6 && (right[1] - 340.0).abs() < 1e-6);
            // The conformal y range draws with no stretch.
            let y = conformal_y(500.0, 320.0, x, y);
            let (_, conformal) = view_of(area, x, y, 31.0).expect("view");
            assert!((conformal - 1.0).abs() < 1e-9, "{conformal}");
        }
        assert!(view_of(area, [-400.0, 400.0], [0.0, 10.0], 31.0).is_none());
        assert!(view_of(area, [0.0, 1e-9], [0.0, 1e-9], 31.0).is_none());
        assert!(view_of(area, [1.0, 0.0], [0.0, 10.0], 31.0).is_none());
    }

    #[test]
    fn a_conformal_range_past_an_edge_moves_inside_the_square() {
        let y = conformal_y(400.0, 300.0, [0.0, 90.0], [80.0, 85.0]);
        assert!(
            y[1] <= mercator::MAX_LATITUDE + 1e-12 && y[0] < 80.0,
            "{y:?}"
        );
        let whole = conformal_y(100.0, 300.0, [-180.0, 180.0], [0.0, 1.0]);
        assert!(
            (whole[1] - mercator::MAX_LATITUDE).abs() < 1e-9,
            "{whole:?}"
        );
    }
}
