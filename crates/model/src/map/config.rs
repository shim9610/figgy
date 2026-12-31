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
/// layer draws when its colour is set or it is coloured by a column
/// (`fill_by`, `line_by`, `point_by`, #1041).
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
    /// Where each feature's fill colour comes from (#1041): `Single` (the
    /// default) is [`Self::fill`]; `Value` reads row `f` of its column for
    /// feature `f` (the layer-wide feature id) through
    /// [`MapConfig::colorbar`], which owns the range, scale, ramp and
    /// `nan_color` (a feature without a value); `Category` reads row `f` as
    /// a category index into its table, and a feature whose index has no
    /// entry takes [`Self::fill`] (nothing without one). A feature at or
    /// past the column's rows has no value. The column is an ordinary pool
    /// column (`add_column`), one value per feature, never geometry.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "crate::PolygonColor::is_single")
    )]
    pub fill_by: crate::PolygonColor,
    /// Where each feature's line colour comes from, as [`Self::fill_by`]
    /// does for fills; a fill's outline takes it too.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "crate::PolygonColor::is_single")
    )]
    pub line_by: crate::PolygonColor,
    /// Where each feature's point colour comes from, as [`Self::fill_by`]
    /// does for fills.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "crate::PolygonColor::is_single")
    )]
    pub point_by: crate::PolygonColor,
    /// Each point's radius by a value of feature `f` (#1041): row `f` of the
    /// map's column, its domain mapped onto `min_px..max_px` logical pixels
    /// as a bubble chart's; `None` draws every point at
    /// [`Self::point_radius`]. A feature without a value draws no point.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub point_size_map: Option<crate::PointSizeMap>,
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
            fill_by: crate::PolygonColor::Single,
            line_by: crate::PolygonColor::Single,
            point_by: crate::PolygonColor::Single,
            point_size_map: None,
            label: None,
        }
    }

    /// With fills coloured by `by` (#1041).
    pub fn with_fill_by(mut self, by: crate::PolygonColor) -> Self {
        self.fill_by = by;
        self
    }

    /// With lines coloured by `by` (#1041).
    pub fn with_line_by(mut self, by: crate::PolygonColor) -> Self {
        self.line_by = by;
        self
    }

    /// With points coloured by `by` (#1041).
    pub fn with_point_by(mut self, by: crate::PolygonColor) -> Self {
        self.point_by = by;
        self
    }

    /// With points sized by `map` (#1041).
    pub fn with_point_size_map(mut self, map: Option<crate::PointSizeMap>) -> Self {
        self.point_size_map = map;
        self
    }

    /// Whether the layer's fills draw: a colour is set or they are coloured
    /// by a column.
    pub fn draws_fill(&self) -> bool {
        self.fill.is_some() || !self.fill_by.is_single()
    }

    /// Whether the layer's lines draw.
    pub fn draws_line(&self) -> bool {
        self.line.is_some() || !self.line_by.is_single()
    }

    /// Whether the layer's points draw.
    pub fn draws_point(&self) -> bool {
        self.point.is_some() || !self.point_by.is_single()
    }

    /// The columns the style reads, each with what reads it: fill, line
    /// and point colour, then point size.
    pub fn columns(&self) -> [Option<&crate::ColumnId>; 4] {
        [
            colored_column(&self.fill_by),
            colored_column(&self.line_by),
            colored_column(&self.point_by),
            self.point_size_map.as_ref().map(|m| &m.column),
        ]
    }
}

/// The column a colouring reads, when it reads one.
pub fn colored_column(by: &crate::PolygonColor) -> Option<&crate::ColumnId> {
    match by {
        crate::PolygonColor::Value { column } | crate::PolygonColor::Category { column, .. } => {
            Some(column)
        }
        _ => None,
    }
}

impl MapLayerStyle {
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
    /// The map's colour bar and, with it, its one z scale (#1041): the
    /// range, scale, ramp and `nan_color` every layer style coloured by
    /// `Value` reads, as `Config::colorbar` is for a general chart. It is
    /// drawn inside the map along `side`, `length_frac` of the map's side
    /// long; `visible: false` keeps the scale and draws no bar. `None`
    /// draws none, and a style coloured by value is refused without it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub colorbar: Option<crate::config::ColorBarOptions>,
    /// The size legend (#1041): sample markers of a layer style's
    /// `point_size_map`. `series_id` names the style by its `name`; empty,
    /// it explains the first visible style with a size map. It stands in
    /// its `corner` of the map, below (or above) the map's legend when they
    /// share the top right (bottom right) corner. `None` draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub size_legend: Option<crate::size_legend::SizeLegend>,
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
            colorbar: None,
            size_legend: None,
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

    /// With `colorbar` (#1041).
    pub fn with_colorbar(mut self, colorbar: Option<crate::config::ColorBarOptions>) -> Self {
        self.colorbar = colorbar;
        self
    }

    /// With `size_legend` (#1041).
    pub fn with_size_legend(mut self, size_legend: Option<crate::size_legend::SizeLegend>) -> Self {
        self.size_legend = size_legend;
        self
    }

    /// The style whose `point_size_map` the size legend explains: the
    /// visible style named by its `series_id`, or the first visible one
    /// with a size map when that is empty (#1041).
    pub fn size_legend_style(&self) -> Option<&MapLayerStyle> {
        let legend = self.size_legend.as_ref().filter(|l| l.visible)?;
        let sized = || {
            self.layers
                .iter()
                .filter(|s| s.visible && s.point_size_map.is_some())
        };
        if legend.series_id.is_empty() {
            sized().next()
        } else {
            sized().find(|s| s.name.as_deref() == Some(legend.series_id.as_str()))
        }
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
        if let Some(bar) = &self.colorbar {
            bar.validate_bar_rule().map_err(MapConfigError::Colorbar)?;
            if !color_ok(&bar.nan_color) || !color_ok(&bar.border_color) {
                return Err(MapConfigError::Color);
            }
        }
        if let Some(legend) = &self.size_legend {
            legend.validate_rule().map_err(MapConfigError::SizeLegend)?;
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
            for by in [&style.fill_by, &style.line_by, &style.point_by] {
                match by {
                    crate::PolygonColor::Value { column } => {
                        if column.is_empty() {
                            return Err(MapConfigError::Mapping(crate::RuleKind::MapColorColumn));
                        }
                        if self.colorbar.is_none() {
                            return Err(MapConfigError::Mapping(
                                crate::RuleKind::MapColorNeedsColorbar,
                            ));
                        }
                    }
                    crate::PolygonColor::Category { column, categories } => {
                        if column.is_empty() {
                            return Err(MapConfigError::Mapping(crate::RuleKind::MapColorColumn));
                        }
                        if !categories.iter().all(|c| color_ok(&c.color)) {
                            return Err(MapConfigError::Color);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(map) = &style.point_size_map {
                if map.column.is_empty() {
                    return Err(MapConfigError::Mapping(crate::RuleKind::MapColorColumn));
                }
                map.validate_rule().map_err(MapConfigError::Mapping)?;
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
    /// The colour bar broke a rule (#1041).
    Colorbar(crate::RuleKind),
    /// The size legend broke a rule (#1041).
    SizeLegend(crate::RuleKind),
    /// A layer style's colour or size mapping broke a rule (#1041).
    Mapping(crate::RuleKind),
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
            Self::Colorbar(kind) => write!(f, "map colour bar: {kind}"),
            Self::SizeLegend(kind) => write!(f, "map size legend: {kind}"),
            Self::Mapping(kind) => write!(f, "map layer style: {kind}"),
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

    #[test]
    fn value_mappings_validate() {
        let by_value = |column: &str| crate::PolygonColor::Value {
            column: column.into(),
        };
        let base = MapConfig::new(MapCamera::new(0.0, 0.0, 1.0), Color::WHITE)
            .with_colorbar(Some(crate::config::ColorBarOptions::new()));
        let ok = base
            .clone()
            .with_layer(MapLayerStyle::new(0).with_fill_by(by_value("v")))
            .with_layer(
                MapLayerStyle::new(1)
                    .with_point_size_map(Some(crate::PointSizeMap::new("s", 0.0, 10.0, 2.0, 12.0))),
            )
            .with_size_legend(Some(crate::size_legend::SizeLegend::new("")));
        assert_eq!(ok.validate(), Ok(()));
        assert!(ok.layers[0].draws_fill() && !ok.layers[0].draws_line());
        assert_eq!(
            ok.layers[1]
                .columns()
                .map(|c| c.map(|c| c.as_str().to_owned())),
            [None, None, None, Some("s".to_owned())]
        );
        assert_eq!(ok.size_legend_style(), Some(&ok.layers[1]));
        // Colour by value needs the colour bar, which is the map's z scale.
        let mut bad = ok.clone();
        bad.colorbar = None;
        assert_eq!(
            bad.validate(),
            Err(MapConfigError::Mapping(
                crate::RuleKind::MapColorNeedsColorbar
            ))
        );
        // A mapping names its column.
        let bad = base
            .clone()
            .with_layer(MapLayerStyle::new(0).with_line_by(by_value("")));
        assert_eq!(
            bad.validate(),
            Err(MapConfigError::Mapping(crate::RuleKind::MapColorColumn))
        );
        let mut bad = ok.clone();
        bad.layers[1].point_size_map.as_mut().unwrap().column = "".into();
        assert_eq!(
            bad.validate(),
            Err(MapConfigError::Mapping(crate::RuleKind::MapColorColumn))
        );
        // The size map's own rule.
        let mut bad = ok.clone();
        bad.layers[1].point_size_map.as_mut().unwrap().domain_max = f64::NAN;
        assert!(matches!(bad.validate(), Err(MapConfigError::Mapping(_))));
        // A category colour out of range.
        let bad = base.with_layer(
            MapLayerStyle::new(0).with_point_by(crate::PolygonColor::Category {
                column: "k".into(),
                categories: vec![crate::PolygonCategory::new(
                    "a",
                    Color::new(2.0, 0.0, 0.0, 1.0),
                )]
                .into(),
            }),
        );
        assert_eq!(bad.validate(), Err(MapConfigError::Color));
    }

    #[test]
    fn the_colour_bar_and_size_legend_drag_by_their_own_offsets() {
        use crate::drag::DragConfig;
        let mut config = MapConfig::new(MapCamera::new(0.0, 0.0, 1.0), Color::WHITE)
            .with_colorbar(Some(crate::config::ColorBarOptions::new()))
            .with_size_legend(Some(crate::size_legend::SizeLegend::new("")));
        let canvas = (400, 300);
        let element = |id: crate::DecorationId| {
            crate::DecorationElement::new(
                id,
                crate::layout::RectF {
                    x: 100.0,
                    y: 100.0,
                    width: 40.0,
                    height: 40.0,
                },
                canvas,
            )
        };
        let measure = crate::select::tests::FixedMeasure;
        for (id, want) in [
            (crate::DecorationId::ColorBar, [5.0, -3.0]),
            (crate::DecorationId::ColorBarTitle, [5.0, -3.0]),
            (crate::DecorationId::SizeLegend, [5.0, -3.0]),
            (crate::DecorationId::SizeLegendTitle, [5.0, -3.0]),
        ] {
            assert_eq!(
                config.nudge(element(id.clone()), &measure, 5.0, -3.0),
                crate::layout::NudgeResult::Moved,
                "{id:?}"
            );
            assert_eq!(config.decoration_offset(&id), want, "{id:?}");
        }
        // Nothing went to the decorations' own offsets.
        assert_eq!(
            config
                .decorations
                .effective_offset(&crate::DecorationId::ColorBar),
            [0.0, 0.0]
        );
        // Off the canvas is refused.
        let before = config.clone();
        assert!(matches!(
            config.nudge(element(crate::DecorationId::ColorBar), &measure, 900.0, 0.0),
            crate::layout::NudgeResult::Rejected(_)
        ));
        assert_eq!(config, before);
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
        use crate::layout::{NudgeReject, NudgeResult};
        let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
        // The colour bar and the size legend keep their offsets in their
        // own options, as in a general chart (#1041); the same containment
        // rule as the other decorations: the moved box stays on the canvas.
        let Some(offset) = self.own_offset_mut(&element.id) else {
            return self.decorations.nudge(element, measure, dx, dy);
        };
        if !(dx.is_finite() && dy.is_finite()) {
            return reject;
        }
        let r = element
            .base_bounds
            .translated(*offset.0 + dx, *offset.1 + dy);
        let (w, h) = (element.canvas_size.0 as f32, element.canvas_size.1 as f32);
        if r.x < 0.0 || r.y < 0.0 || r.x + r.width > w || r.y + r.height > h {
            return reject;
        }
        *offset.0 += dx;
        *offset.1 += dy;
        NudgeResult::Moved
    }
}

impl MapConfig {
    /// The offset of decoration `id` from its place, logical pixels: the
    /// colour bar's and the size legend's (and their titles') are their
    /// own options' (#1041), the others' are in [`Self::decorations`].
    pub fn decoration_offset(&self, id: &crate::DecorationId) -> [f32; 2] {
        use crate::DecorationId as D;
        let bar = self.colorbar.as_ref();
        let legend = self.size_legend.as_ref();
        match id {
            D::ColorBar => bar.map_or([0.0; 2], |b| [b.offset_x, b.offset_y]),
            D::ColorBarTitle => bar.map_or([0.0; 2], |b| {
                [b.axis.title_option.offset_x, b.axis.title_option.offset_y]
            }),
            D::SizeLegend => legend.map_or([0.0; 2], |l| [l.offset_x, l.offset_y]),
            D::SizeLegendTitle => legend.map_or([0.0; 2], |l| [l.title_offset_x, l.title_offset_y]),
            _ => self.decorations.effective_offset(id),
        }
    }

    fn own_offset_mut(&mut self, id: &crate::DecorationId) -> Option<(&mut f32, &mut f32)> {
        use crate::DecorationId as D;
        match id {
            D::ColorBar => self
                .colorbar
                .as_mut()
                .map(|b| (&mut b.offset_x, &mut b.offset_y)),
            D::ColorBarTitle => self.colorbar.as_mut().map(|b| {
                let t = &mut b.axis.title_option;
                (&mut t.offset_x, &mut t.offset_y)
            }),
            D::SizeLegend => self
                .size_legend
                .as_mut()
                .map(|l| (&mut l.offset_x, &mut l.offset_y)),
            D::SizeLegendTitle => self
                .size_legend
                .as_mut()
                .map(|l| (&mut l.title_offset_x, &mut l.title_offset_y)),
            _ => None,
        }
    }
}
