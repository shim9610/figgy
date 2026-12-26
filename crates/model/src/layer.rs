//! Layer addressing, the annotation layer container, overlay layers and
//! subplots.
//!
//! This module defines the public SSOT types that overlay layers (axes of
//! their own or the parent's over the shared plot), subplots and the dedicated annotation layer share: the layer
//! address ([`LayerRef`]), the annotation container ([`AnnotationLayer`]),
//! the overlay layer ([`OverlayLayer`]) and the subplot ([`Subplot`], whose
//! axis links name a chart by [`CellRef`]). Expansion into internal panels
//! lives in `crate::expand`, hit-map routing in
//! [`crate::select::HitMap::for_active_layer`], and the annotation item kinds
//! in [`crate::annotation`]. Every chart family carries the same
//! `active_layer` / `annotations` pair so one selection API covers all of them.

/// Which layer of a chart document receives pointer interaction.
///
/// This is document state, one level above element selection
/// (`DecorationLayout::selected`, `picked_data`): it decides
/// which layer's elements are registered in the hit map, not which element is
/// selected. `Base` is the default and exists on every chart, so a document
/// without the field routes the pointer to the chart's own elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LayerRef {
    /// The chart's own series, axes and decorations.
    Base,
    /// An overlay layer by index into the document's overlay list. The
    /// radial chart has no overlays; a setter must fall back to `Base` there and
    /// whenever the index is out of range.
    Overlay(usize),
    /// The dedicated annotation layer.
    Annotations,
    /// A subplot by index into the document's subplot list: its own chart
    /// with its own axes. Out of range, it reads as `Base`.
    Subplot(usize),
    /// Overlay `overlay` of subplot `subplot` (an overlay layer inside that
    /// subplot, with its own or linked X and Y axes). An overlay index past the subplot's list reads as the
    /// subplot itself; a subplot index past the list reads as `Base`.
    SubplotOverlay(usize, usize),
}

impl LayerRef {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Base,
        Self::Overlay(0),
        Self::Annotations,
        Self::Subplot(0),
        Self::SubplotOverlay(0, 0),
    ];
}

/// [`LayerRef::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn layer_ref_all_lists_every_variant() {
    const ARMS: usize = 5;
    let position = |value: &LayerRef| match value {
        LayerRef::Base => 0,
        LayerRef::Overlay(_) => 1,
        LayerRef::Annotations => 2,
        LayerRef::Subplot(_) => 3,
        LayerRef::SubplotOverlay(..) => 4,
    };
    let positions: Vec<usize> = LayerRef::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl LayerRef {
    /// `true` for the default layer; used to omit the field from JSON.
    pub fn is_base(&self) -> bool {
        matches!(self, Self::Base)
    }

    /// The layer as the radial chart and the legacy documents read it: they
    /// have no overlays and no subplots, so those indices fall back to
    /// `Base`.
    pub fn bounded(self) -> Self {
        match self {
            Self::Overlay(_) | Self::Subplot(_) | Self::SubplotOverlay(..) => Self::Base,
            layer => layer,
        }
    }
}

/// The `set_active_layer` of the radial chart: store the
/// layer with the overlay fallback and, when it actually changes, clear the
/// decoration selection, which names an element of the previous layer's
/// pointer route (a decoration below the annotations, or an
/// `Annotation(index)`). The data selection lives in the chart's own fields
/// and is kept, as `picked_*` is on Cartesian charts.
pub(crate) fn set_bounded_active_layer(
    active: &mut LayerRef,
    decorations: &mut crate::DecorationLayout,
    layer: LayerRef,
) -> LayerRef {
    let layer = layer.bounded();
    if active.bounded() != layer {
        decorations.selected = None;
    }
    *active = layer;
    layer
}

/// The dedicated annotation layer of a chart document.
///
/// Composited as two textures (an underlay below the data and an overlay
/// above every decoration) but toggled, selected and edited as one unit.
/// Items are addressed by index as `DecorationId::Annotation(index)`; see
/// [`crate::annotation`] for the item kinds and the interaction policy.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::annotation_layer")
)]
#[non_exhaustive]
pub struct AnnotationLayer {
    /// Skips the layer's composite draws without re-rasterizing anything.
    pub visible: bool,
    /// The annotations in draw order. Omitted from JSON when empty.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Vec::is_empty"))]
    pub items: Vec<crate::annotation::Annotation>,
}

impl AnnotationLayer {
    /// The documented default, built without the `helpers` feature: the
    /// value `AnnotationLayer::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::annotation_layer()
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::items`], for chained construction.
    pub fn with_items(mut self, items: Vec<crate::annotation::Annotation>) -> Self {
        self.items = items;
        self
    }
}

impl AnnotationLayer {
    /// `true` when nothing differs from the default; used to omit the field
    /// from JSON so existing documents serialize byte-identically.
    pub fn is_default(&self) -> bool {
        *self == crate::defaults::annotation_layer()
    }

    /// A layer with no items, visible: a document without annotations
    /// (#266).
    pub fn empty() -> Self {
        crate::defaults::annotation_layer()
    }
}

/// One overlay layer of a Cartesian document: series drawn over the shared
/// data area, scaled by axes of their own or by the parent's.
///
/// Each side is linked or the overlay's own. By default the overlay follows
/// the parent's X axis (`link_x`) and has a Y axis of its own, drawn on the
/// right (`y_axis`). With `link_x` off it has an X axis of its own too,
/// `x_axis`, drawn on the top side; with `link_y` on it follows the parent's
/// left Y axis and draws none. A linked side keeps the overlay's own axis
/// settings, so unlinking it again restores them.
///
/// An overlay holds only what may differ from the parent `Config`: its axes,
/// the ids of the series it owns and an optional legend of its own. The
/// chart area, the chart title, the shared legend, the grid, the colourbar
/// and `draw_style` exist exactly once, on the parent, so a document has one
/// plot rectangle. Expansion (`Config::expand`) turns the parent and its
/// overlays into one internal panel each; those panels are never
/// serialized.
///
/// Series are referenced by `series_id` from the chart's single series list,
/// so the series declarations, their styles, column references and picking
/// stay in that list. A series id listed by no overlay belongs to the
/// base layer; an id listed by two overlays is a configuration error.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::overlay_layer")
)]
#[non_exhaustive]
pub struct OverlayLayer {
    /// The overlay's own Y axis, drawn on the right side of the data area.
    /// Its `min` / `max` / `scale` / `inverted` are the data-to-pixel mapping
    /// of the overlay's series. `out_margin` contributes to the shared right
    /// margin; the group takes the widest band of the parent and every
    /// overlay (`Config::margins`). Unused while `link_y` is on.
    pub y_axis: crate::config::AxisOptions,
    /// `true` (default, omitted): the overlay's series are scaled by the
    /// parent's `bottom_x`. `false`: by `x_axis`.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "is_true"))]
    pub link_x: bool,
    /// The overlay's own X axis, drawn on the top side of the data area while
    /// `link_x` is off, as `y_axis` is on the right. `out_margin` contributes
    /// to the shared top margin, as `y_axis`'s does to the right one. Omitted
    /// from JSON while it is the default.
    #[cfg_attr(
        feature = "serde",
        serde(skip_serializing_if = "OverlayLayer::x_axis_is_default")
    )]
    pub x_axis: crate::config::AxisOptions,
    /// `false` (default, omitted): the overlay's series are scaled by
    /// `y_axis`. `true`: by the parent's `left_y`, and the overlay draws no Y
    /// axis.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "is_false"))]
    pub link_y: bool,
    /// Ids of the series this layer scales. Each id may appear in at most one
    /// overlay; ids with no matching series declaration are ignored.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Vec::is_empty"))]
    pub series: Vec<String>,
    /// An optional legend drawn in this layer's panel. `None` (the default)
    /// means the parent's single merged legend lists every layer's series.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub legend: Option<crate::legend::Legend>,
}

impl OverlayLayer {
    /// The documented default, built without the `helpers` feature: the
    /// value `OverlayLayer::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::overlay_layer()
    }

    /// Sets [`Self::y_axis`], for chained construction.
    pub fn with_y_axis(mut self, y_axis: crate::config::AxisOptions) -> Self {
        self.y_axis = y_axis;
        self
    }

    /// Sets [`Self::link_x`], for chained construction.
    pub fn with_link_x(mut self, link_x: bool) -> Self {
        self.link_x = link_x;
        self
    }

    /// Sets [`Self::x_axis`], for chained construction.
    pub fn with_x_axis(mut self, x_axis: crate::config::AxisOptions) -> Self {
        self.x_axis = x_axis;
        self
    }

    /// Sets [`Self::link_y`], for chained construction.
    pub fn with_link_y(mut self, link_y: bool) -> Self {
        self.link_y = link_y;
        self
    }

    /// Sets [`Self::series`], for chained construction.
    pub fn with_series(mut self, series: Vec<String>) -> Self {
        self.series = series;
        self
    }

    /// Sets [`Self::legend`], for chained construction.
    pub fn with_legend(mut self, legend: Option<crate::legend::Legend>) -> Self {
        self.legend = legend;
        self
    }
}

impl OverlayLayer {
    /// `true` when this overlay scales `series_id`.
    pub fn owns_series(&self, series_id: &str) -> bool {
        self.series.iter().any(|id| id == series_id)
    }

    /// The X axis the overlay's series are scaled by: `x_axis`, or `None`
    /// while `link_x` is on (the parent's `bottom_x`).
    pub fn own_x(&self) -> Option<&crate::config::AxisOptions> {
        (!self.link_x).then_some(&self.x_axis)
    }

    /// The Y axis the overlay's series are scaled by: `y_axis`, or `None`
    /// while `link_y` is on (the parent's `left_y`).
    pub fn own_y(&self) -> Option<&crate::config::AxisOptions> {
        (!self.link_y).then_some(&self.y_axis)
    }

    #[cfg(feature = "serde")]
    fn x_axis_is_default(axis: &crate::config::AxisOptions) -> bool {
        *axis == crate::defaults::axis_options_x()
    }
}

#[cfg(feature = "serde")]
fn is_true(value: &bool) -> bool {
    *value
}

#[cfg(feature = "serde")]
fn is_false(value: &bool) -> bool {
    !*value
}

/// A chart of the document that a link can point at: the parent (the
/// document's own `Config`) or one of its subplots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CellRef {
    /// The document's own chart.
    Parent,
    /// `subplots[index]`.
    Subplot(usize),
}

impl CellRef {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Parent, Self::Subplot(0)];
}

/// [`CellRef::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn cell_ref_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &CellRef| match value {
        CellRef::Parent => 0,
        CellRef::Subplot(_) => 1,
    };
    let positions: Vec<usize> = CellRef::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// One more chart drawn in the same document: a subplot.
///
/// A subplot is a complete Cartesian chart of its own: its `config` carries
/// its own `chart_area` (in the parent's surface coordinates), all four
/// axes, title, grid, legend, colourbar, style and overlay layers
/// (`config.overlays`). Nothing is shared with the parent or the other
/// subplots unless a link says so: `link_x` / `link_y` make this subplot's
/// `bottom_x` / `left_y` range, scale, direction and tick spacing follow
/// another chart's, whose values are then the only ones that count (the linked fields are
/// kept equal to them by `Config::sync_subplot_links`).
///
/// Series are referenced by id from the document's single series list, as
/// overlays reference theirs. The document covers the union of every chart
/// area (`Config::document_area`), keeps one annotation layer (on the
/// parent) and one interaction target (`Config::active_layer`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::subplot")
)]
#[non_exhaustive]
pub struct Subplot {
    /// The subplot's chart. Its own `subplots` must be empty (one level of
    /// nesting), its `annotations` default (the document has one annotation
    /// layer) and its `active_layer` is ignored. Written without the
    /// document's `version` (#499).
    #[cfg_attr(feature = "serde", serde(with = "crate::config::version::nested"))]
    pub config: crate::config::Config,
    /// Ids of the series this subplot draws, including the ones its own
    /// overlays scale. Each id may belong to at most one subplot and to no
    /// parent overlay; ids with no declaration are ignored. Omitted from JSON
    /// when empty.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Vec::is_empty"))]
    pub series: Vec<String>,
    /// `None` (default, omitted): the X axis is this subplot's own. `Some`:
    /// `bottom_x` follows the target's `bottom_x` range, scale, direction and
    /// tick spacing (`major_spacing`, `minor_count`, `log_ticks`); its style
    /// stays its own.
    /// The target must be the parent or a subplot with a lower index.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub link_x: Option<CellRef>,
    /// The same for `left_y` and the target's `left_y`.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub link_y: Option<CellRef>,
    /// What this subplot magnifies, marked on the parent (#205): a window
    /// rectangle on the parent's plot and connectors to this subplot's plot,
    /// placed from the SSOT on every draw, so they follow a moved, resized
    /// or zoomed inset and a parent view change. `None` (default, omitted)
    /// marks nothing.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub marker: Option<InsetMarker>,
    /// How this subplot's text follows the size of its cell (#292). `Auto`
    /// (default, omitted) draws its text at the stored sizes times
    /// [`Config::subplot_text_factor`](crate::config::Config::subplot_text_factor);
    /// `Fixed` draws the stored sizes as they are.
    #[cfg_attr(
        feature = "serde",
        serde(skip_serializing_if = "SubplotTextScale::is_auto")
    )]
    pub text_scale: SubplotTextScale,
    /// Where this inset sits in its parent's plot (#392). `Some`: the owner
    /// of the inset's placement. `config.chart_area` is then a frame derived
    /// from it, rewritten by every call that moves the parent's plot
    /// ([`Config::follow_parent_areas`](crate::config::Config::follow_parent_areas)):
    /// the anchor mapped into the parent's data area, grown to the size the
    /// inset's own plot needs and kept inside the parent's plot. The clamp
    /// is never written back, so a parent that grows again gets the
    /// remembered placement exactly. `None` (default, omitted): the frame
    /// owns the placement. The first call that moves the parent's plot
    /// writes the anchor from the frame; a frame drag or resize and
    /// [`Config::set_subplot_area`](crate::config::Config::set_subplot_area)
    /// write it from the placed frame, and clear it for a frame placed
    /// outside every plot. A host that assigns an anchored inset's
    /// `chart_area` itself places it through `set_subplot_area` instead, or
    /// clears the anchor: otherwise the next move of the parent derives the
    /// frame from the anchor again.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub anchor: Option<InsetAnchor>,
    /// `Some`: this subplot is a track docked to one side of another panel's
    /// plot (#647), such as an annotation strip, a bar track or a dendrogram
    /// beside a heatmap. Its frame (`config.chart_area`) is then derived from
    /// that plot and the dock by every call that moves the parent's plot
    /// ([`Config::follow_parent_areas`](crate::config::Config::follow_parent_areas)):
    /// along the side its plot spans the parent's plot exactly, across it the
    /// track sits past the tracks docked before it on the same side. The
    /// parent's decorations on that side (axis, ticks, labels, axis title)
    /// are drawn past the docked tracks. A dock needs the link of the shared
    /// axis to the same parent (`link_y` on the left and right, `link_x` on
    /// the top and bottom) and no `anchor`. `None` (default, omitted): the
    /// frame or the anchor owns the placement.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub dock: Option<TrackDock>,
}

impl Subplot {
    /// Sets [`Self::config`], for chained construction.
    pub fn with_config(mut self, config: crate::config::Config) -> Self {
        self.config = config;
        self
    }

    /// Sets [`Self::series`], for chained construction.
    pub fn with_series(mut self, series: Vec<String>) -> Self {
        self.series = series;
        self
    }

    /// Sets [`Self::marker`], for chained construction.
    pub fn with_marker(mut self, marker: Option<InsetMarker>) -> Self {
        self.marker = marker;
        self
    }

    /// Sets [`Self::anchor`], for chained construction.
    pub fn with_anchor(mut self, anchor: Option<InsetAnchor>) -> Self {
        self.anchor = anchor;
        self
    }

    /// Sets [`Self::dock`], for chained construction. Sets no link: see
    /// [`Self::docked`].
    pub fn with_dock(mut self, dock: Option<TrackDock>) -> Self {
        self.dock = dock;
        self
    }

    /// The dock that places this subplot: [`Self::dock`] with the `tracks`
    /// feature, else `None` (validation refuses a dock without it), so a
    /// build without tracks compiles no placement, shift or drag of one.
    #[inline]
    pub(crate) fn placed_dock(&self) -> Option<TrackDock> {
        #[cfg(feature = "tracks")]
        {
            self.dock
        }
        #[cfg(not(feature = "tracks"))]
        {
            None
        }
    }

    /// A track drawing `config`, docked to `side` of `parent`'s plot,
    /// `thickness` logical pixels thick, with no gap (#647). The shared
    /// axis is linked to `parent` (`link_y` on the left and right, `link_x`
    /// on the top and bottom), so the track shares its categories, order,
    /// range and direction. A ring (`Outer`, `Inner`, #666) links `link_x`:
    /// it shares the parent's angle axis.
    pub fn docked(
        config: crate::config::Config,
        parent: CellRef,
        side: DockSide,
        thickness: f32,
    ) -> Self {
        let mut subplot = crate::defaults::subplot()
            .with_config(config)
            .with_dock(Some(TrackDock::new(parent, side, thickness)));
        if side.shares_x() {
            subplot.link_x = Some(parent);
        } else {
            subplot.link_y = Some(parent);
        }
        subplot
    }
}

/// The side of a plot a track is docked to ([`TrackDock::side`], #647).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum DockSide {
    Left,
    Right,
    Top,
    Bottom,
    /// A ring round a polar parent's outer ring (#666): the track's plot
    /// is an annulus `gap` past the parent's ring, `thickness` thick.
    Outer,
    /// A ring inside a polar parent's inner ring (its hole, #666): the
    /// track's plot is an annulus `gap` inside it, `thickness` thick.
    Inner,
}

impl DockSide {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
        Self::Outer,
        Self::Inner,
    ];

    /// Whether a track on this side shares the parent's X axis (top and
    /// bottom, and the rings of a polar parent, whose angle is X); a track
    /// on the left or right shares its Y axis.
    pub fn shares_x(self) -> bool {
        matches!(self, Self::Top | Self::Bottom | Self::Outer | Self::Inner)
    }

    /// Whether this side docks a ring to a polar parent (#666) rather than
    /// a track to a side of a rectangular plot.
    pub fn is_ring(self) -> bool {
        matches!(self, Self::Outer | Self::Inner)
    }

    /// The layout side of the same name; `None` for a ring.
    pub fn side(self) -> Option<crate::layout::Side> {
        match self {
            Self::Left => Some(crate::layout::Side::Left),
            Self::Right => Some(crate::layout::Side::Right),
            Self::Top => Some(crate::layout::Side::Top),
            Self::Bottom => Some(crate::layout::Side::Bottom),
            Self::Outer | Self::Inner => None,
        }
    }
}

/// Without the `tracks` feature a dock is refused by name and places
/// nothing (#620, #647).
#[cfg(all(test, not(feature = "tracks")))]
#[test]
fn a_dock_is_refused_without_the_tracks_feature() {
    let mut config = crate::defaults::config();
    let track = crate::defaults::config();
    config.subplots.push(Subplot::docked(
        track,
        CellRef::Parent,
        DockSide::Left,
        24.0,
    ));
    assert_eq!(
        config.validate_subplots(),
        Err(crate::RuleKind::FeatureDisabled {
            feature: "tracks".into()
        })
    );
    assert_eq!(config.subplots[0].placed_dock(), None);
    let before = config.subplots[0].config.chart_area.0;
    config.place_docked_tracks();
    assert_eq!(config.subplots[0].config.chart_area.0, before);
}

/// [`DockSide::ALL`] lists every variant once, in declaration order (#551).
#[cfg(test)]
#[test]
fn dock_side_all_lists_every_variant() {
    const ARMS: usize = 6;
    let position = |value: &DockSide| match value {
        DockSide::Left => 0,
        DockSide::Right => 1,
        DockSide::Top => 2,
        DockSide::Bottom => 3,
        DockSide::Outer => 4,
        DockSide::Inner => 5,
    };
    let positions: Vec<usize> = DockSide::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// Where a docked track sits ([`Subplot::dock`], #647).
///
/// Tracks docked to the same side of the same parent stack outward in
/// subplot order: the first sits `gap` past the parent's plot edge, each
/// next one `gap` past the plot of the one before. The track's plot is
/// `thickness` across the side and spans the parent's plot along it; its
/// frame adds its own margins around that plot.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::track_dock")
)]
#[non_exhaustive]
pub struct TrackDock {
    /// The panel whose plot the track hugs: the document or a subplot with
    /// a lower index than the track.
    pub parent: CellRef,
    pub side: DockSide,
    /// Logical pixels between the previous track's plot on this side (or
    /// the parent's plot edge, for the first) and this track's plot, at
    /// least 0. Default 0, omitted from JSON.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "is_zero"))]
    pub gap: f32,
    /// The track's plot thickness across the side in logical pixels, at
    /// least [`TrackDock::MIN_THICKNESS`].
    pub thickness: f32,
}

#[cfg(feature = "serde")]
fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

impl TrackDock {
    /// The thinnest plot a track keeps, in logical pixels: what a plot
    /// keeps visible to be grabbed elsewhere.
    pub const MIN_THICKNESS: f32 = crate::layout::MIN_VISIBLE_DATA_AREA_PX as f32;

    /// A track on `side` of `parent`'s plot, `thickness` thick, with no gap.
    pub fn new(parent: CellRef, side: DockSide, thickness: f32) -> Self {
        Self {
            parent,
            side,
            gap: 0.0,
            thickness,
        }
    }

    /// Sets [`Self::gap`], for chained construction.
    pub fn with_gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Sets [`Self::thickness`], for chained construction.
    pub fn with_thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness;
        self
    }

    /// Logical pixels the track takes from the parent's plot edge outward:
    /// its gap and its thickness.
    pub fn extent(&self) -> f32 {
        self.gap + self.thickness
    }
}

/// An inset's placement in its parent's plot ([`Subplot::anchor`], #392).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct InsetAnchor {
    /// The panel whose data area holds the inset.
    pub parent: CellRef,
    /// The frame's edges as fractions of the parent's data area,
    /// `[[left, right], [top, bottom]]`.
    pub frame: [[f64; 2]; 2],
}

impl InsetAnchor {
    /// An inset over panel `parent` with its frame's edges at `frame`:
    /// fractions of the parent's data area, `[[left, right], [top, bottom]]`.
    pub fn new(parent: CellRef, frame: [[f64; 2]; 2]) -> Self {
        Self { parent, frame }
    }

    /// Sets [`Self::parent`], for chained construction.
    pub fn with_parent(mut self, parent: CellRef) -> Self {
        self.parent = parent;
        self
    }

    /// Sets [`Self::frame`], for chained construction.
    pub fn with_frame(mut self, frame: [[f64; 2]; 2]) -> Self {
        self.frame = frame;
        self
    }
}

/// How a subplot's text follows the size of its cell
/// ([`Subplot::text_scale`], #292).
///
/// A subplot's `config` stores its text sizes in logical pixels, as a chart
/// of the parent's size would. With `Auto` the subplot's chart title, axis
/// titles, tick labels, legend (text and symbols), colourbar labels and
/// title, category group headers and value labels are drawn at those sizes
/// times one factor chosen from the cell,
/// [`Config::subplot_text_factor`](crate::config::Config::subplot_text_factor).
/// The factor is a display parameter: it is computed from the chart areas
/// whenever the subplot's chart is resolved
/// ([`Config::subplot_config`](crate::config::Config::subplot_config)) and
/// never stored, so the document keeps the sizes it was written with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum SubplotTextScale {
    /// Draw the text at the stored sizes times the cell's factor.
    #[default]
    Auto,
    /// Draw the text at the stored sizes.
    Fixed,
}

impl SubplotTextScale {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Auto, Self::Fixed];
}

/// [`SubplotTextScale::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn subplot_text_scale_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &SubplotTextScale| match value {
        SubplotTextScale::Auto => 0,
        SubplotTextScale::Fixed => 1,
    };
    let positions: Vec<usize> = SubplotTextScale::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl SubplotTextScale {
    /// `true` for the default, `Auto`; used to omit the field from JSON.
    pub fn is_auto(&self) -> bool {
        *self == Self::Auto
    }
}

/// The mark of what an inset magnifies (#205), drawn on the parent's
/// annotation layer under the insets: the window clipped to the parent's
/// plot, and two connectors from the window's facing corners to the
/// inset's plot. Not selectable: the inset itself is.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::inset_marker")
)]
#[non_exhaustive]
pub struct InsetMarker {
    /// The window in the parent's data coordinates, `[[x0, x1], [y0, y1]]`.
    /// `None` (default, omitted) derives it from the inset
    /// ([`crate::config::Config::inset_window`]).
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub window: Option<[[f64; 2]; 2]>,
    /// The window's border and the connectors.
    pub line: crate::annotation::AnnotationLineStyle,
    /// Whether the connectors are drawn. Default `true`.
    pub connectors: bool,
}

impl InsetMarker {
    /// The documented default, built without the `helpers` feature: the
    /// value `InsetMarker::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::inset_marker()
    }

    /// Sets [`Self::window`], for chained construction.
    pub fn with_window(mut self, window: Option<[[f64; 2]; 2]>) -> Self {
        self.window = window;
        self
    }

    /// Sets [`Self::line`], for chained construction.
    pub fn with_line(mut self, line: crate::annotation::AnnotationLineStyle) -> Self {
        self.line = line;
        self
    }

    /// Sets [`Self::connectors`], for chained construction.
    pub fn with_connectors(mut self, connectors: bool) -> Self {
        self.connectors = connectors;
        self
    }
}

impl Subplot {
    /// A subplot drawing `config` with the series `series` names, its axes
    /// its own and no inset marker.
    pub fn new(config: crate::config::Config, series: &[&str]) -> Self {
        let mut subplot = crate::defaults::subplot();
        subplot.config = config;
        subplot.series = series.iter().map(|id| (*id).to_owned()).collect();
        subplot
    }

    /// The subplot with its x axis following `target`'s `bottom_x` range,
    /// scale and ticks.
    pub fn with_link_x(mut self, target: CellRef) -> Self {
        self.link_x = Some(target);
        self
    }

    /// The subplot with its y axis following `target`'s `left_y` range,
    /// scale and ticks.
    pub fn with_link_y(mut self, target: CellRef) -> Self {
        self.link_y = Some(target);
        self
    }

    /// The subplot with its text following its cell (`Auto`, the default)
    /// or drawn at its stored sizes (`Fixed`) (#292).
    pub fn with_text_scale(mut self, text_scale: SubplotTextScale) -> Self {
        self.text_scale = text_scale;
        self
    }

    /// `true` when this subplot draws `series_id`, on its base layer or on
    /// one of its overlays.
    pub fn owns_series(&self, series_id: &str) -> bool {
        self.series.iter().any(|id| id == series_id)
            || self
                .config
                .overlays
                .iter()
                .any(|overlay| overlay.owns_series(series_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_is_the_default_layer() {
        assert_eq!(crate::defaults::layer_ref(), LayerRef::Base);
        assert!(LayerRef::Base.is_base());
        assert!(!LayerRef::Overlay(0).is_base());
        assert!(!LayerRef::Annotations.is_base());
        assert!(!LayerRef::Subplot(0).is_base());
        assert_eq!(LayerRef::Subplot(1).bounded(), LayerRef::Base);
        assert_eq!(LayerRef::SubplotOverlay(1, 0).bounded(), LayerRef::Base);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn subplots_round_trip_and_omit_their_defaults() {
        let json = serde_json::to_value(crate::defaults::subplot()).unwrap();
        assert!(json.get("config").is_some());
        for key in ["series", "link_x", "link_y", "marker", "text_scale", "dock"] {
            assert!(json.get(key).is_none(), "{key}: {json}");
        }
        let subplot = Subplot {
            series: vec!["flow".into()],
            link_x: Some(CellRef::Parent),
            link_y: Some(CellRef::Subplot(0)),
            ..crate::defaults::subplot()
        };
        let json = serde_json::to_value(&subplot).unwrap();
        assert_eq!(json["link_x"], serde_json::json!("Parent"));
        assert_eq!(json["link_y"], serde_json::json!({"Subplot": 0}));
        let back: Subplot = serde_json::from_value(json).unwrap();
        assert_eq!(back, subplot);
        for (layer, text) in [
            (LayerRef::Subplot(2), r#"{"Subplot":2}"#),
            (
                LayerRef::SubplotOverlay(2, 1),
                r#"{"SubplotOverlay":[2,1]}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&layer).unwrap(), text);
            assert_eq!(serde_json::from_str::<LayerRef>(text).unwrap(), layer);
        }
    }

    #[test]
    fn bounded_layers_fall_back_and_clear_the_decoration_selection_on_change() {
        use crate::decoration::DecorationId;
        assert_eq!(LayerRef::Overlay(0).bounded(), LayerRef::Base);
        assert_eq!(LayerRef::Annotations.bounded(), LayerRef::Annotations);
        let mut active = LayerRef::Base;
        let mut decorations = crate::DecorationLayout {
            selected: Some(DecorationId::Legend),
            ..crate::defaults::decoration_layout()
        };
        // An overlay is stored as `Base`, which is no change: the selection stays.
        assert_eq!(
            set_bounded_active_layer(&mut active, &mut decorations, LayerRef::Overlay(2)),
            LayerRef::Base
        );
        assert_eq!(decorations.selected, Some(DecorationId::Legend));
        assert_eq!(
            set_bounded_active_layer(&mut active, &mut decorations, LayerRef::Annotations),
            LayerRef::Annotations
        );
        assert_eq!(active, LayerRef::Annotations);
        assert_eq!(decorations.selected, None);
        decorations.selected = Some(DecorationId::Annotation(1));
        set_bounded_active_layer(&mut active, &mut decorations, LayerRef::Annotations);
        assert_eq!(decorations.selected, Some(DecorationId::Annotation(1)));
        set_bounded_active_layer(&mut active, &mut decorations, LayerRef::Base);
        assert_eq!(decorations.selected, None);
        // A raw out-of-range value read from JSON counts as `Base`.
        active = LayerRef::Overlay(5);
        decorations.selected = Some(DecorationId::Legend);
        set_bounded_active_layer(&mut active, &mut decorations, LayerRef::Base);
        assert_eq!(active, LayerRef::Base);
        assert_eq!(decorations.selected, Some(DecorationId::Legend));
    }

    // The radial chart stores its layer through the shared setter, reads an
    // `Overlay` as `Base`, and keeps `Annotations` through JSON.
    #[test]
    fn the_radial_chart_sets_and_reads_its_active_layer() {
        use crate::decoration::DecorationId;
        macro_rules! check {
            ($chart:ty, $data:expr) => {{
                let mut c = crate::defaults::radial_chart();
                let select_data: fn(&mut $chart) = $data;
                assert_eq!(c.active_layer(), LayerRef::Base);
                c.active_layer = LayerRef::Overlay(1);
                assert_eq!(c.active_layer(), LayerRef::Base);
                c.decorations.selected = Some(DecorationId::Annotation(0));
                select_data(&mut c);
                let with_data = c.clone();
                assert_eq!(c.set_active_layer(LayerRef::Annotations), LayerRef::Annotations);
                assert_eq!(c.decorations.selected, None);
                let mut expected = with_data.clone();
                expected.active_layer = LayerRef::Annotations;
                expected.decorations.selected = None;
                assert_eq!(c, expected, "only the layer and the decoration selection change");
                #[cfg(feature = "serde")]
                {
                    let json = serde_json::to_value(&c).unwrap();
                    assert_eq!(json["active_layer"], serde_json::json!("Annotations"));
                    let back: $chart = serde_json::from_value(json).unwrap();
                    assert_eq!(back, c);
                    let mut legacy = serde_json::to_value(crate::defaults::radial_chart()).unwrap();
                    assert!(legacy.get("active_layer").is_none());
                    legacy["active_layer"] = serde_json::json!({ "Overlay": 0 });
                    let read: $chart = serde_json::from_value(legacy).unwrap();
                    assert_eq!(read.active_layer(), LayerRef::Base);
                }
            }};
        }
        check!(crate::radial::RadialChart, |c| {
            c.interaction.selected = Some(crate::radial::RadialTarget::main(0))
        });
    }

    // The legacy documents carry their layer for the readers, reading an
    // overlay as `Base`.
    #[test]
    fn legacy_documents_read_their_active_layer() {
        macro_rules! check {
            ($new:expr) => {{
                let mut c = $new;
                assert_eq!(c.active_layer(), LayerRef::Base);
                c.active_layer = LayerRef::Overlay(1);
                assert_eq!(c.active_layer(), LayerRef::Base);
                c.active_layer = LayerRef::Annotations;
                assert_eq!(c.active_layer(), LayerRef::Annotations);
            }};
        }
        check!(crate::defaults::categorical_chart());
        check!(crate::defaults::box_plot_chart());
        check!(crate::defaults::radar_chart());
    }

    #[test]
    fn annotation_layer_defaults_to_visible() {
        let layer = crate::defaults::annotation_layer();
        assert!(layer.visible);
        assert!(layer.is_default());
        assert!(
            !AnnotationLayer {
                visible: false,
                items: Vec::new()
            }
            .is_default()
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn layer_ref_round_trips_by_name_and_index() {
        for (layer, json) in [
            (LayerRef::Base, r#""Base""#),
            (LayerRef::Overlay(2), r#"{"Overlay":2}"#),
            (LayerRef::Annotations, r#""Annotations""#),
        ] {
            assert_eq!(serde_json::to_string(&layer).unwrap(), json);
            let back: LayerRef = serde_json::from_str(json).unwrap();
            assert_eq!(back, layer);
        }
    }

    #[test]
    fn overlay_layer_defaults_to_an_unassigned_right_axis() {
        let layer = crate::defaults::overlay_layer();
        assert_eq!(layer.y_axis, crate::defaults::axis_options_y());
        assert!(layer.series.is_empty());
        assert!(layer.legend.is_none());
        assert!(!layer.owns_series("a"));
        let layer = OverlayLayer {
            series: vec!["a".into()],
            ..crate::defaults::overlay_layer()
        };
        assert!(layer.owns_series("a"));
        assert!(!layer.owns_series("b"));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn overlay_layer_omits_its_optional_keys_and_round_trips() {
        let json = serde_json::to_value(crate::defaults::overlay_layer()).unwrap();
        assert!(json.get("y_axis").is_some());
        assert!(json.get("series").is_none(), "{json}");
        assert!(json.get("legend").is_none(), "{json}");
        let back: OverlayLayer = serde_json::from_value(json).unwrap();
        assert_eq!(back, crate::defaults::overlay_layer());

        let layer = OverlayLayer {
            series: vec!["pressure".into()],
            legend: Some(crate::defaults::legend()),
            ..crate::defaults::overlay_layer()
        };
        let json = serde_json::to_value(&layer).unwrap();
        assert_eq!(json["series"], serde_json::json!(["pressure"]));
        assert!(json["legend"].is_object());
        let back: OverlayLayer = serde_json::from_value(json).unwrap();
        assert_eq!(back, layer);
        // A document written with only the axis still parses.
        let partial: OverlayLayer = serde_json::from_str(r#"{"series":["a"]}"#).unwrap();
        assert_eq!(partial.y_axis, crate::defaults::overlay_layer().y_axis);
        assert_eq!(partial.series, vec!["a".to_string()]);
    }

    // The link keys are omitted while they hold their defaults, so a
    // document written before they existed re-serializes unchanged, and each
    // round-trips once set.
    #[cfg(feature = "serde")]
    #[test]
    fn overlay_links_are_omitted_by_default_and_round_trip() {
        let json = serde_json::to_value(crate::defaults::overlay_layer()).unwrap();
        for key in ["link_x", "x_axis", "link_y"] {
            assert!(json.get(key).is_none(), "{key}: {json}");
        }
        let old = r#"{"series":["a"]}"#;
        let parsed: OverlayLayer = serde_json::from_str(old).unwrap();
        assert!(parsed.link_x && !parsed.link_y);
        assert_eq!(parsed.x_axis, crate::defaults::axis_options_x());
        assert!(parsed.own_x().is_none());
        assert_eq!(parsed.own_y(), Some(&parsed.y_axis));

        let mut layer = crate::defaults::overlay_layer();
        layer.link_x = false;
        layer.x_axis.min = 10.0;
        layer.x_axis.max = 20.0;
        layer.link_y = true;
        let json = serde_json::to_value(&layer).unwrap();
        assert_eq!(json["link_x"], serde_json::json!(false));
        assert_eq!(json["link_y"], serde_json::json!(true));
        assert_eq!(json["x_axis"]["min"], serde_json::json!(10.0));
        let back: OverlayLayer = serde_json::from_value(json).unwrap();
        assert_eq!(back, layer);
        assert_eq!(back.own_x(), Some(&layer.x_axis));
        assert!(back.own_y().is_none());
        // A linked side keeps its own axis in the document.
        let mut relinked = layer.clone();
        relinked.link_x = true;
        let json = serde_json::to_value(&relinked).unwrap();
        assert!(json.get("link_x").is_none());
        assert_eq!(json["x_axis"]["min"], serde_json::json!(10.0));
        assert_eq!(
            serde_json::from_value::<OverlayLayer>(json).unwrap(),
            relinked
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn annotation_layer_reads_missing_keys_as_defaults() {
        let layer: AnnotationLayer = serde_json::from_str("{}").unwrap();
        assert_eq!(layer, crate::defaults::annotation_layer());
        let hidden: AnnotationLayer = serde_json::from_str(r#"{"visible":false}"#).unwrap();
        assert!(!hidden.visible);
        assert_eq!(
            serde_json::to_string(&hidden).unwrap(),
            r#"{"visible":false}"#
        );
    }
}
