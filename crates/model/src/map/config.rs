//! The map chart's document (#699): its camera, background and the style of
//! each archive layer. Tile data is not part of it: the host lends the tiles
//! to each call that needs them (`MapSource`, rule G1).

use crate::color::Color;

use super::mercator;

/// Where the map looks: the longitude and latitude at the centre of the
/// chart and the fractional zoom level. At zoom `z` the world is
/// `512 × 2^z` logical pixels wide (512-pixel tiles).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapCamera {
    /// Longitude in degrees.
    pub lon: f64,
    /// Latitude in degrees, within `±mercator::MAX_LATITUDE`.
    pub lat: f64,
    /// Zoom level, from 0.
    pub zoom: f64,
}

impl MapCamera {
    /// A camera at `lon`, `lat` and `zoom`.
    pub const fn new(lon: f64, lat: f64, zoom: f64) -> Self {
        Self { lon, lat, zoom }
    }

    /// The centre in world units (`mercator`).
    pub fn center_world(&self) -> [f64; 2] {
        mercator::lon_lat_to_world(self.lon, self.lat)
    }
}

/// How one layer of the archive is drawn. Each kind of geometry in the
/// layer draws when its colour is set.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapLayerStyle {
    /// The layer's index in the archive's layer table.
    pub layer: u32,
    /// Hidden layers draw nothing.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::map::config::visible",
            skip_serializing_if = "crate::map::config::is_visible"
        )
    )]
    pub visible: bool,
    /// Polygon fill colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub fill: Option<Color>,
    /// Line colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub line: Option<Color>,
    /// Line width in logical pixels.
    #[cfg_attr(feature = "serde", serde(default = "crate::map::config::line_width"))]
    pub line_width: f32,
    /// Point colour.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub point: Option<Color>,
    /// Point radius in logical pixels.
    #[cfg_attr(feature = "serde", serde(default = "crate::map::config::point_radius"))]
    pub point_radius: f32,
    /// The layer's name in the legend; `None` lists it as `Layer <n>`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub name: Option<String>,
}

impl MapLayerStyle {
    /// Layer `layer`, visible, drawing nothing until a colour is set; lines
    /// 1 px wide and points 3 px in radius once they are.
    pub const fn new(layer: u32) -> Self {
        Self {
            layer,
            visible: true,
            fill: None,
            line: None,
            line_width: 1.0,
            point: None,
            point_radius: 3.0,
            name: None,
        }
    }

    /// With a name for the legend.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// With a fill colour.
    pub const fn with_fill(mut self, color: Color) -> Self {
        self.fill = Some(color);
        self
    }

    /// With a line colour and width.
    pub const fn with_line(mut self, color: Color, width: f32) -> Self {
        self.line = Some(color);
        self.line_width = width;
        self
    }

    /// With a point colour and radius.
    pub const fn with_point(mut self, color: Color, radius: f32) -> Self {
        self.point = Some(color);
        self.point_radius = radius;
        self
    }
}

#[cfg(feature = "serde")]
fn visible() -> bool {
    true
}

#[cfg(feature = "serde")]
fn is_visible(v: &bool) -> bool {
    *v
}

#[cfg(feature = "serde")]
fn line_width() -> f32 {
    1.0
}

#[cfg(feature = "serde")]
fn point_radius() -> f32 {
    3.0
}

/// One feature of the archive: its layer (the index in the archive's layer
/// table) and its layer-wide feature id, dense from 0 (`crates/model/MAP.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapFeature {
    pub layer: u32,
    pub feature: u32,
}

impl MapFeature {
    /// Feature `feature` of layer `layer`.
    pub const fn new(layer: u32, feature: u32) -> Self {
        Self { layer, feature }
    }
}

/// How the selected feature is drawn: its outline, line or point again in
/// `color`, `width` logical pixels wider than its style (a fill's outline
/// is `width` wide).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapHighlight {
    pub color: Color,
    pub width: f32,
}

impl MapHighlight {
    /// The documented highlight: amber, 2 px.
    pub const fn new() -> Self {
        Self {
            color: Color {
                r: 1.0,
                g: 0.65,
                b: 0.0,
                a: 1.0,
            },
            width: 2.0,
        }
    }

    #[cfg(feature = "serde")]
    fn is_default(&self) -> bool {
        *self == Self::new()
    }
}

#[cfg(feature = "serde")]
fn highlight() -> MapHighlight {
    MapHighlight::new()
}

/// A map chart's document: the single source of truth the renderer stores
/// for a registered map chart.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapConfig {
    pub camera: MapCamera,
    /// Painted under the layers.
    pub background: Color,
    /// Drawn in order: later layers over earlier ones.
    pub layers: Vec<MapLayerStyle>,
    /// The selected feature, drawn with [`Self::highlight`] in every tile
    /// and level that holds it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub selected: Option<MapFeature>,
    /// How [`Self::selected`] is drawn.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::map::config::highlight",
            skip_serializing_if = "MapHighlight::is_default"
        )
    )]
    pub highlight: MapHighlight,
}

impl MapConfig {
    /// A map at `camera` over `background`, with no layers.
    pub fn new(camera: MapCamera, background: Color) -> Self {
        Self {
            camera,
            background,
            layers: Vec::new(),
            selected: None,
            highlight: MapHighlight::new(),
        }
    }

    /// With `feature` selected.
    pub fn with_selected(mut self, feature: Option<MapFeature>) -> Self {
        self.selected = feature;
        self
    }

    /// With `style` drawn over the layers before it.
    pub fn with_layer(mut self, style: MapLayerStyle) -> Self {
        self.layers.push(style);
        self
    }

    /// Checks the document: a finite camera with a zoom from 0 to 31 and a
    /// latitude within the Mercator square, finite non-negative widths and
    /// radii, and colours in `0..=1`.
    pub fn validate(&self) -> Result<(), MapConfigError> {
        let c = &self.camera;
        if !(c.lon.is_finite() && c.lat.is_finite() && c.zoom.is_finite()) {
            return Err(MapConfigError::Camera("not finite"));
        }
        if c.lat.abs() > mercator::MAX_LATITUDE {
            return Err(MapConfigError::Camera(
                "latitude beyond the Mercator square",
            ));
        }
        if !(0.0..=f64::from(super::tile::MAX_LEVEL)).contains(&c.zoom) {
            return Err(MapConfigError::Camera("zoom outside 0..=31"));
        }
        let color_ok = |c: &Color| [c.r, c.g, c.b, c.a].iter().all(|v| (0.0..=1.0).contains(v));
        if !color_ok(&self.background) || !color_ok(&self.highlight.color) {
            return Err(MapConfigError::Color);
        }
        if !(self.highlight.width.is_finite() && self.highlight.width >= 0.0) {
            return Err(MapConfigError::Width);
        }
        for style in &self.layers {
            if !(style.line_width.is_finite() && style.line_width >= 0.0) {
                return Err(MapConfigError::Width);
            }
            if !(style.point_radius.is_finite() && style.point_radius >= 0.0) {
                return Err(MapConfigError::Width);
            }
            if [style.fill, style.line, style.point]
                .iter()
                .flatten()
                .any(|c| !color_ok(c))
            {
                return Err(MapConfigError::Color);
            }
        }
        Ok(())
    }
}

/// Why a [`MapConfig`] was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MapConfigError {
    /// The camera is invalid; the text says how.
    Camera(&'static str),
    /// A line width or point radius is negative or not finite.
    Width,
    /// A colour component is outside `0..=1`.
    Color,
}

impl core::fmt::Display for MapConfigError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Camera(why) => write!(f, "map camera: {why}"),
            Self::Width => f.write_str("map line width or point radius is negative or not finite"),
            Self::Color => f.write_str("map colour component outside 0..=1"),
        }
    }
}

impl std::error::Error for MapConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates() {
        let ok = MapConfig::new(MapCamera::new(127.0, 37.5, 10.5), Color::WHITE)
            .with_layer(MapLayerStyle::new(0).with_fill(Color::BLACK));
        assert_eq!(ok.validate(), Ok(()));
        let mut bad = ok.clone();
        bad.camera.zoom = 40.0;
        assert!(matches!(bad.validate(), Err(MapConfigError::Camera(_))));
        let mut bad = ok.clone();
        bad.layers[0].line_width = -1.0;
        assert_eq!(bad.validate(), Err(MapConfigError::Width));
        let mut bad = ok;
        bad.layers[0].fill = Some(Color {
            r: 2.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        });
        assert_eq!(bad.validate(), Err(MapConfigError::Color));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn round_trips_through_json() {
        let config = MapConfig::new(MapCamera::new(127.0, 37.5, 10.5), Color::WHITE).with_layer(
            MapLayerStyle::new(0)
                .with_fill(Color::BLACK)
                .with_line(Color::WHITE, 2.0),
        );
        let json = serde_json::to_string(&config).unwrap();
        assert!(
            !json.contains("visible") && !json.contains("\"point\""),
            "{json}"
        );
        let back: MapConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, config);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }
}
