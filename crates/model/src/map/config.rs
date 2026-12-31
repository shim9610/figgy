//! The map chart's document (#699): its camera, background and the style of
//! each archive layer. Tile data is not part of it: the host lends the tiles
//! to each call that needs them (`MapSource`, rule G1).

use crate::color::Color;

use super::mercator;

/// Where the map looks: the longitude and latitude at the centre of the
/// chart's data area (the canvas below the title band, the whole canvas
/// without a title, or wherever the data area was moved or resized) and
/// the fractional zoom level. At zoom `z` the world is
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

    /// The world's width in logical pixels at this zoom.
    pub fn world_px(&self) -> f64 {
        world_px(self.zoom)
    }

    /// The camera after the map moved by `dx`, `dy` logical pixels: the
    /// map follows the pointer, so the centre moves the other way. The
    /// longitude wraps; the latitude stops at the Mercator limit.
    pub fn panned(&self, dx: f64, dy: f64) -> Self {
        let world = self.world_px();
        let [x, y] = self.center_world();
        Self::at_world(x - dx / world, (y - dy / world).clamp(0.0, 1.0), self.zoom)
    }

    /// The camera after zooming by `factor` (2 is one level in) about the
    /// point `offset` logical pixels from the centre of the map's area,
    /// which keeps showing the same place. The zoom stays within
    /// `0..=tile::MAX_LEVEL`.
    pub fn zoomed_at(&self, offset: [f64; 2], factor: f64) -> Self {
        let before = self.world_px();
        let [cx, cy] = self.center_world();
        let at = [cx + offset[0] / before, cy + offset[1] / before];
        let zoom = (self.zoom + factor.log2()).clamp(0.0, f64::from(super::tile::MAX_LEVEL));
        let after = world_px(zoom);
        Self::at_world(
            at[0] - offset[0] / after,
            (at[1] - offset[1] / after).clamp(0.0, 1.0),
            zoom,
        )
    }

    /// The camera whose centre is world point (`x`, `y`), `x` wrapped.
    fn at_world(x: f64, y: f64, zoom: f64) -> Self {
        let [lon, lat] = mercator::world_to_lon_lat(x.rem_euclid(1.0), y);
        Self::new(lon, lat, zoom)
    }
}

/// The world's width in logical pixels at `zoom` (512-pixel tiles).
fn world_px(zoom: f64) -> f64 {
    512.0 * zoom.exp2()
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
    /// The layer's labels, drawn from the label sections of its tiles
    /// (#699 phase 5); `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub label: Option<MapLabelStyle>,
}

/// How a layer's labels are drawn. The text, the anchors and the priorities
/// come from the archive's label sections; the renderer places as many as
/// fit without overlapping, the higher priority first.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapLabelStyle {
    pub font_family: String,
    /// Logical pixels.
    pub font_size: f32,
    pub color: Color,
    /// The outline drawn around each glyph; `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub halo: Option<Color>,
    /// The outline's width in logical pixels.
    #[cfg_attr(feature = "serde", serde(default = "crate::map::config::halo_width"))]
    pub halo_width: f32,
    /// A point whose label is not placed is not drawn either (the label and
    /// its marker are one symbol). Points of the layer draw with their
    /// labels: a point without text then draws nothing. `false` draws every
    /// point as the layer's point style says.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::map::config::visible",
            skip_serializing_if = "crate::map::config::is_visible"
        )
    )]
    pub hide_unplaced_points: bool,
    /// Per-feature offsets of dragged labels, logical pixels from their
    /// anchors, sorted by feature, at most one per feature.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub offsets: Vec<MapLabelOffset>,
}

/// A dragged label's offset from its anchor.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapLabelOffset {
    pub feature: u32,
    /// Logical pixels, x right and y down.
    pub dx: f32,
    pub dy: f32,
}

impl MapLabelStyle {
    /// The documented label: 12 px sans-serif, dark grey with a white halo
    /// 1.5 px wide.
    pub fn new() -> Self {
        Self {
            font_family: "sans-serif".into(),
            font_size: 12.0,
            color: Color::new(0.15, 0.15, 0.15, 1.0),
            halo: Some(Color::WHITE),
            halo_width: 1.5,
            hide_unplaced_points: true,
            offsets: Vec::new(),
        }
    }

    /// The offset of `feature`'s label, `[0, 0]` when it was not dragged.
    pub fn offset(&self, feature: u32) -> [f32; 2] {
        self.offsets
            .binary_search_by_key(&feature, |o| o.feature)
            .map_or([0.0, 0.0], |i| [self.offsets[i].dx, self.offsets[i].dy])
    }
}

#[cfg(feature = "serde")]
fn halo_width() -> f32 {
    1.5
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
            label: None,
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

    /// With labels.
    pub fn with_label(mut self, label: MapLabelStyle) -> Self {
        self.label = Some(label);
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

/// The map's legend: one swatch and name per visible layer style, in
/// document order, in a box at the top right of the map. Drag it through
/// the frame's decorations (`DecorationId::Legend`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapLegend {
    pub font_family: String,
    /// Logical pixels.
    pub font_size: f32,
    pub text_color: Color,
    /// The box behind the entries.
    pub background: Color,
}

impl MapLegend {
    /// The documented legend: 12 px sans-serif, dark text on a translucent
    /// white box.
    pub fn new() -> Self {
        Self {
            font_family: "sans-serif".into(),
            font_size: 12.0,
            text_color: Color::new(0.15, 0.15, 0.15, 1.0),
            background: Color::new(1.0, 1.0, 1.0, 0.85),
        }
    }
}

/// The map's scale bar: a bar of a round length (1, 2 or 5 times a power of
/// ten metres, at most 100 logical pixels) at the camera's latitude, with its
/// length, at the bottom left of the map. Drag it through the frame's
/// decorations (`DecorationId::ScaleBar`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapScaleBar {
    pub font_family: String,
    /// Logical pixels.
    pub font_size: f32,
    pub color: Color,
}

impl MapScaleBar {
    /// The documented scale bar: 11 px sans-serif, dark grey.
    pub fn new() -> Self {
        Self {
            font_family: "sans-serif".into(),
            font_size: 11.0,
            color: Color::new(0.2, 0.2, 0.2, 1.0),
        }
    }

    /// The bar at `camera` for a canvas of logical pixels: its length in
    /// logical pixels and in metres, the largest round length not longer
    /// than `max_px`. Web Mercator stretches by `1 / cos(latitude)`, so the
    /// bar is right at the camera's latitude.
    pub fn length(camera: &MapCamera, max_px: f32) -> (f32, f64) {
        let metres_per_px =
            2.0 * std::f64::consts::PI * mercator::EARTH_RADIUS_M * camera.lat.to_radians().cos()
                / camera.world_px();
        let most = metres_per_px * f64::from(max_px);
        let power = 10f64.powf(most.log10().floor());
        let step = [5.0, 2.0, 1.0]
            .into_iter()
            .map(|m| m * power)
            .find(|&m| m <= most)
            .unwrap_or(power);
        ((step / metres_per_px) as f32, step)
    }

    /// `metres` as the bar's label: metres below 1 km, else kilometres.
    pub fn label(metres: f64) -> String {
        if metres >= 1000.0 {
            format!("{} km", metres / 1000.0)
        } else if metres >= 1.0 {
            format!("{metres} m")
        } else {
            format!("{} cm", metres * 100.0)
        }
    }
}

#[cfg(feature = "serde")]
fn is_default_layout(layout: &crate::DecorationLayout) -> bool {
    *layout == crate::DecorationLayout::new()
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
    /// The map's place (`data_area`), the decorations' offsets and the
    /// selected decoration, in logical pixels. Without a data area the map
    /// fills the canvas below the title.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::DecorationLayout::new",
            skip_serializing_if = "crate::map::config::is_default_layout"
        )
    )]
    pub decorations: crate::DecorationLayout,
    /// The chart's title, above the map; `None` draws none. Its position
    /// is in `decorations`: the offsets and `top_margin` must be 0, and the
    /// wire form is the `{"visible", "text"}` object of a
    /// [`BoundedTitleOptions`](crate::BoundedTitleOptions).
    #[cfg_attr(
        feature = "serde",
        serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "crate::bounded_title::bounded_title_wire"
        )
    )]
    pub chart_title: Option<crate::config::ChartTitleOptions>,
    /// The legend; `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub legend: Option<MapLegend>,
    /// The scale bar; `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub scale_bar: Option<MapScaleBar>,
    /// The dedicated annotation layer, shared with every chart family; its
    /// items are placed in pixels of the canvas, ratios of the map, or at
    /// data coordinates read as (longitude, latitude).
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::AnnotationLayer::new",
            skip_serializing_if = "crate::AnnotationLayer::is_default"
        )
    )]
    pub annotations: crate::AnnotationLayer,
    /// The layer that receives pointer interaction: `Base` or
    /// `Annotations`.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::map::config::base_layer",
            skip_serializing_if = "crate::LayerRef::is_base"
        )
    )]
    pub active_layer: crate::LayerRef,
}

#[cfg(feature = "serde")]
fn base_layer() -> crate::LayerRef {
    crate::LayerRef::Base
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
            decorations: crate::DecorationLayout::new(),
            chart_title: None,
            legend: None,
            scale_bar: None,
            annotations: crate::AnnotationLayer::new(),
            active_layer: crate::LayerRef::Base,
        }
    }

    /// With a plain title: 18 px sans-serif in dark grey, centred above the
    /// map.
    pub fn with_title(mut self, text: &str) -> Self {
        self.chart_title = Some(crate::config::ChartTitleOptions::from_legacy_plain(
            text,
            "sans-serif",
            12.0,
            Color::new(0.1, 0.1, 0.1, 1.0),
        ));
        self
    }

    /// With `legend`.
    pub fn with_legend(mut self, legend: Option<MapLegend>) -> Self {
        self.legend = legend;
        self
    }

    /// With `scale_bar`.
    pub fn with_scale_bar(mut self, scale_bar: Option<MapScaleBar>) -> Self {
        self.scale_bar = scale_bar;
        self
    }

    /// With `annotations`.
    pub fn with_annotations(mut self, annotations: crate::AnnotationLayer) -> Self {
        self.annotations = annotations;
        self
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
        let text_ok = |family: &str, size: f32, colors: &[Color]| {
            !family.is_empty()
                && size.is_finite()
                && (4.0..=128.0).contains(&size)
                && colors.iter().all(color_ok)
        };
        if let Some(l) = &self.legend
            && !text_ok(&l.font_family, l.font_size, &[l.text_color, l.background])
        {
            return Err(MapConfigError::Text);
        }
        if let Some(b) = &self.scale_bar
            && !text_ok(&b.font_family, b.font_size, &[b.color])
        {
            return Err(MapConfigError::Text);
        }
        self.decorations
            .validate_rule()
            .map_err(MapConfigError::Decoration)?;
        self.annotations
            .validate_rule()
            .map_err(MapConfigError::Decoration)?;
        if let Some(title) = &self.chart_title {
            title.text.validate_math().map_err(|error| {
                MapConfigError::Decoration(crate::RuleKind::InvalidMath { error })
            })?;
            if !title.text.within_limits() {
                return Err(MapConfigError::Decoration(crate::RuleKind::BoundedTitle));
            }
            if [title.offset_x, title.offset_y, title.top_margin] != [0.0; 3] {
                return Err(MapConfigError::TitleOffsets);
            }
        }
        for style in &self.layers {
            if !(style.line_width.is_finite() && style.line_width >= 0.0) {
                return Err(MapConfigError::Width);
            }
            if let Some(l) = &style.label {
                if !text_ok(&l.font_family, l.font_size, &[l.color])
                    || !l.halo.as_ref().is_none_or(color_ok)
                {
                    return Err(MapConfigError::Text);
                }
                if !(l.halo_width.is_finite() && (0.0..=8.0).contains(&l.halo_width)) {
                    return Err(MapConfigError::Width);
                }
                if l.offsets
                    .iter()
                    .any(|o| !(o.dx.is_finite() && o.dy.is_finite()))
                    || l.offsets.windows(2).any(|w| w[0].feature >= w[1].feature)
                {
                    return Err(MapConfigError::LabelOffsets);
                }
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
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MapConfigError {
    /// The camera is invalid; the text says how.
    Camera(&'static str),
    /// A line width or point radius is negative or not finite.
    Width,
    /// A colour component is outside `0..=1`.
    Color,
    /// A legend or scale bar font is empty, or its size is outside
    /// `4..=128` px.
    Text,
    /// The title carries offsets or a top margin: its position is in
    /// `decorations`.
    TitleOffsets,
    /// The decorations, the annotation layer or the title broke a rule.
    Decoration(crate::RuleKind),
    /// A label offset is not finite, or a feature has two.
    LabelOffsets,
}

impl core::fmt::Display for MapConfigError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Camera(why) => write!(f, "map camera: {why}"),
            Self::Width => f.write_str("map line width or point radius is negative or not finite"),
            Self::Color => f.write_str("map colour component outside 0..=1"),
            Self::Text => {
                f.write_str("map legend, scale bar or label font empty or outside 4..=128 px")
            }
            Self::TitleOffsets => f.write_str(
                "map title offsets and top margin must be 0: its position is in decorations",
            ),
            Self::Decoration(kind) => write!(f, "map decorations: {kind}"),
            Self::LabelOffsets => {
                f.write_str("map label offsets must be finite, sorted by feature, one per feature")
            }
        }
    }
}

impl std::error::Error for MapConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pan_follows_the_pointer_and_a_zoom_keeps_its_point() {
        let camera = MapCamera::new(127.0, 37.5, 4.0);
        // A pan right by a quarter of the world moves the centre 90° west.
        let quarter = camera.world_px() / 4.0;
        let panned = camera.panned(quarter, 0.0);
        assert!((panned.lon - 37.0).abs() < 1e-9, "{panned:?}");
        assert!((panned.lat - camera.lat).abs() < 1e-9);
        assert_eq!(panned.zoom, camera.zoom);
        // Past the antimeridian the longitude wraps.
        let wrapped = camera.panned(-quarter, 0.0);
        assert!((wrapped.lon - -143.0).abs() < 1e-9, "{wrapped:?}");
        // Dragging down shows the north, up to the Mercator limit.
        let north = camera.panned(0.0, 1e9);
        assert!(north.lat > mercator::MAX_LATITUDE - 1e-9, "{north:?}");
        // A zoom about a point keeps that point's world position.
        let offset = [100.0, -40.0];
        let world_at = |c: &MapCamera| {
            let [x, y] = c.center_world();
            [x + offset[0] / c.world_px(), y + offset[1] / c.world_px()]
        };
        let zoomed = camera.zoomed_at(offset, 2.0);
        assert!((zoomed.zoom - 5.0).abs() < 1e-12);
        let (a, b) = (world_at(&camera), world_at(&zoomed));
        assert!((a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12);
        // The zoom stays within the levels.
        assert_eq!(camera.zoomed_at([0.0, 0.0], 1e-30).zoom, 0.0);
        assert_eq!(
            camera.zoomed_at([0.0, 0.0], 1e30).zoom,
            f64::from(super::super::tile::MAX_LEVEL)
        );
    }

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
        assert!(
            !json.contains("label"),
            "no label field without labels: {json}"
        );
    }

    fn labelled() -> MapConfig {
        let mut label = MapLabelStyle::new();
        label.offsets = vec![
            MapLabelOffset {
                feature: 3,
                dx: 4.0,
                dy: -2.0,
            },
            MapLabelOffset {
                feature: 9,
                dx: 0.0,
                dy: 10.0,
            },
        ];
        MapConfig::new(MapCamera::new(127.0, 37.5, 10.5), Color::WHITE)
            .with_layer(MapLayerStyle::new(2).with_label(label))
    }

    #[test]
    fn label_styles_validate() {
        let ok = labelled();
        assert_eq!(ok.validate(), Ok(()));
        assert_eq!(ok.layers[0].label.as_ref().unwrap().offset(9), [0.0, 10.0]);
        assert_eq!(ok.layers[0].label.as_ref().unwrap().offset(4), [0.0, 0.0]);
        let edit = |f: fn(&mut MapLabelStyle)| {
            let mut c = labelled();
            f(c.layers[0].label.as_mut().unwrap());
            c.validate()
        };
        assert_eq!(
            edit(|l| l.offsets.swap(0, 1)),
            Err(MapConfigError::LabelOffsets)
        );
        assert_eq!(
            edit(|l| l.offsets[1].feature = 3),
            Err(MapConfigError::LabelOffsets)
        );
        assert_eq!(
            edit(|l| l.offsets[0].dx = f32::NAN),
            Err(MapConfigError::LabelOffsets)
        );
        assert_eq!(edit(|l| l.halo_width = 9.0), Err(MapConfigError::Width));
        assert_eq!(edit(|l| l.font_size = 0.0), Err(MapConfigError::Text));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn label_styles_round_trip_through_json() {
        let config = labelled();
        let json = serde_json::to_string(&config).unwrap();
        // Defaults are left out.
        assert!(!json.contains("hide_unplaced_points"), "{json}");
        let back: MapConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, config);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }
}

/// A map chart is the state its decorations' hit map edits
/// (`HitMap<MapConfig>`): a decoration moves in [`MapConfig::decorations`]
/// by the containment rule of [`DecorationLayout`](crate::DecorationLayout).
/// The element the renderer hands in carries the decoration's drawn bounds
/// before its offset, so `measure` is not read.
impl crate::drag::DragConfig for MapConfig {
    type Element = crate::DecorationElement;
    fn nudge(
        &mut self,
        element: crate::DecorationElement,
        measure: &dyn crate::text::MeasureText,
        dx: f32,
        dy: f32,
    ) -> crate::layout::NudgeResult {
        self.decorations.nudge(element, measure, dx, dy)
    }
}
