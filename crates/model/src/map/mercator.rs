//! The Web Mercator projection (EPSG:3857) in normalized world units.
//!
//! World units put the whole projected square in `[0, 1] × [0, 1]`: x grows
//! east from longitude −180°, y grows south from latitude
//! [`MAX_LATITUDE`]. A tile at level `z` covers `1 / 2^z` of each axis,
//! so tile `(x, y)` spans `[x / 2^z, (x + 1) / 2^z]` (see
//! [`super::TileId::world_bounds`]).

use core::f64::consts::PI;

/// The sphere Web Mercator projects, in metres (WGS 84's semi-major axis).
pub const EARTH_RADIUS_M: f64 = 6_378_137.0;

/// The latitude, in degrees, at which the Web Mercator square ends:
/// `atan(sinh(π))`. Latitudes beyond it are clamped to it.
pub const MAX_LATITUDE: f64 = 85.051_128_779_806_59;

/// Longitude and latitude in degrees to world units. Latitude is clamped to
/// `±MAX_LATITUDE`; longitude is not wrapped. Non-finite input stays
/// non-finite.
pub fn lon_lat_to_world(lon: f64, lat: f64) -> [f64; 2] {
    let lat = lat.clamp(-MAX_LATITUDE, MAX_LATITUDE);
    let x = (lon + 180.0) / 360.0;
    let phi = lat.to_radians();
    let y = 0.5 - (PI / 4.0 + phi / 2.0).tan().ln() / (2.0 * PI);
    [x, y]
}

/// World units back to longitude and latitude in degrees.
pub fn world_to_lon_lat(x: f64, y: f64) -> [f64; 2] {
    let lon = x * 360.0 - 180.0;
    let lat = (PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees();
    [lon, lat]
}

/// Latitude in degrees to the Web Mercator ordinate `ln(tan(π/4 + φ/2))`,
/// the value `AxisScale::WebMercator` places on an axis. Clamped like
/// [`lon_lat_to_world`].
pub fn mercator_y(lat: f64) -> f64 {
    let phi = lat.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    (PI / 4.0 + phi / 2.0).tan().ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_and_origin() {
        assert_eq!(lon_lat_to_world(-180.0, 0.0)[0], 0.0);
        assert_eq!(lon_lat_to_world(180.0, 0.0)[0], 1.0);
        let [_, y] = lon_lat_to_world(0.0, 0.0);
        assert!((y - 0.5).abs() < 1e-15);
        let [_, top] = lon_lat_to_world(0.0, 90.0);
        assert!(top.abs() < 1e-12, "{top}");
        let [_, bottom] = lon_lat_to_world(0.0, -90.0);
        assert!((bottom - 1.0).abs() < 1e-12, "{bottom}");
    }

    #[test]
    fn round_trip() {
        for &(lon, lat) in &[(126.978, 37.5665), (-74.006, 40.7128), (151.2, -33.87)] {
            let [x, y] = lon_lat_to_world(lon, lat);
            let [lon2, lat2] = world_to_lon_lat(x, y);
            assert!((lon - lon2).abs() < 1e-9 && (lat - lat2).abs() < 1e-9);
        }
    }

    #[test]
    fn mercator_y_matches_world() {
        let lat = 37.5665;
        let [_, y] = lon_lat_to_world(0.0, lat);
        assert!((mercator_y(lat) - (0.5 - y) * 2.0 * PI).abs() < 1e-12);
    }
}
