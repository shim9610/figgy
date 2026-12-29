//! The dedicated annotation layer: reference lines, spans, text boxes and
//! arrows drawn by one shared CPU raster pass for every chart family.
//!
//! The layer is two panel-sized premultiplied RGBA8 textures. The *underlay*
//! (spans) is composited below the data and the *overlay* (lines, text,
//! arrows and the selection box) above every decoration, both with the
//! fullscreen textured pipeline the Cartesian renderer already uses for its
//! grid and decoration rasters. A chart family contributes exactly one
//! thing: its [`PixelSpace`] (the anchor ↔ pixel conversion of the frame).
//! Family shaders and decoration rasters are untouched, and an annotation
//! edit re-rasterizes only this layer.
//!
//! Hit testing uses the same measured geometry as the raster through an
//! [`AnnotationMap`], a [`HitMap`] of the layer: the renderer measures
//! text at the output scale when it registers an element, and the model's
//! `Selectable` / `Draggable` / `Resizable` implementations for
//! [`AnnotationElement`] turn pointer deltas back into anchors.

use std::sync::Arc;

#[cfg(any(feature = "radial", feature = "map"))]
use crate::RendererDevice;
use crate::config::{AxisOptions, AxisScale, Config};
use crate::decoration::scaled_rich_text;
#[cfg(any(feature = "radial", feature = "map"))]
use crate::gpu_memory::GpuLedger;
#[cfg(feature = "map")]
use crate::gpu_memory::GpuResourceKind;
use crate::gpu_memory::TrackedTexture;
use crate::layout::RectF;
#[cfg(test)]
use crate::raster::Canvas;
use crate::render_warning::{AnnotationSkip, RenderWarning};
use crate::text_render::{FontPolicy, measure_rich_text};
use crate::{CpuTextMeasure, HitId, HitMap};
#[cfg(any(feature = "radial", feature = "map"))]
use model::DecorationId;
pub use model::annotation::AnnotationGeometry;
use model::annotation::geometry;
pub(crate) use model::annotation::{
    Anchor, Annotation, AnnotationAxis, AnnotationElement, AnnotationKind, AnnotationSpace,
    AxisMap, AxisSpace, MeasuredText, PixelSpace,
};
use model::drag::DragConfig;
use model::internal::sink::Sink;
#[cfg(test)]
use model::internal::sink::Slot;
use model::select::SelectionGeometry;
use model::{AnnotationLayer, LayerRef, layout::NudgeResult};

/// The anchor space of a Cartesian chart: the document area is the panel,
/// the data area the plot, and `bottom_x` / `left_y` the two value axes (the
/// axes the data transform draws against; a polar chart has none).
/// Logarithmic ranges are guarded the same way the data transform guards
/// them.
///
/// The panel is [`Config::document_area`], where the annotation overlay is
/// drawn and hit-tested (#414): text boxes and arrows may sit over sibling
/// subplots beside the chart area (#418). Without subplots it is the chart
/// area. Anchors still resolve against the chart's own plot and axes.
pub fn pixel_space_for_config(config: &Config) -> PixelSpace {
    let panel = RectF::from_rect(&config.document_area());
    let plot = config
        .data_area()
        .map(|area| RectF::from_rect(&area.0))
        .unwrap_or_else(|_| RectF::from_rect(&config.chart_area.0));
    // A polar, ternary or 3D chart has no separable axes: data anchors,
    // reference lines and spans are reported as `NoValueAxis` skips, and
    // ratio anchors stay relative to the data area.
    let (x, y) =
        if config.polar().is_some() || config.ternary().is_some() || config.view_3d().is_some() {
            (AxisSpace::NONE, AxisSpace::NONE)
        } else {
            (
                axis_space(&config.bottom_x, plot.width),
                axis_space(&config.left_y, plot.height),
            )
        };
    PixelSpace { panel, plot, x, y }
}

/// The anchor space of `axis` drawn `len` logical pixels long (#249).
fn axis_space(axis: &AxisOptions, len: f32) -> AxisSpace {
    let map = match axis.scale {
        // Category `i` is centred at coordinate `i`, where category bars
        // and boxes are centred.
        // A category window (#205) maps its slots linearly.
        _ if axis.categories.is_some() && axis.category_window.is_some() => {
            let (min, max) = axis.data_range();
            AxisMap::Linear { min, max }
        }
        _ if axis.categories.is_some() => AxisMap::Index {
            count: axis.category_count().unwrap_or(0),
        },
        AxisScale::Linear => AxisMap::Linear {
            min: axis.min,
            max: axis.max,
        },
        AxisScale::Logarithmic => {
            let (min, max) = crate::chart::guarded_log_range(axis.min, axis.max);
            AxisMap::Log { min, max }
        }
        AxisScale::Probability(scale) => {
            let (min, max) = crate::layout::guarded_probability_range(axis.min, axis.max);
            AxisMap::Probability { scale, min, max }
        }
        AxisScale::WebMercator => {
            let (min, max) = crate::layout::guarded_mercator_range(axis.min, axis.max);
            AxisMap::Mercator { min, max }
        }
        // #551: a variant this renderer does not know; covered by
        // `AxisScale::ALL`. No value maps onto it,
        // so no item anchored to its values is drawn.
        _ => AxisMap::Index { count: 0 },
    };
    AxisSpace {
        map,
        inverted: axis.inverted,
        breaks: crate::layout::BreakMap::of(axis, len),
    }
}

/// Renderer-measured annotation hit map for one frame. Coordinates and drag
/// deltas are logical pixels in the frame's own space: chart-local for
/// the radial chart; for Cartesian charts, the config pixel space of the
/// chart's [`HitMap`], where `chart_area` sits at its own `x` / `y`.
pub struct AnnotationMap {
    state: AnnotationLayer,
    space: PixelSpace,
    /// The logical rect the layer covers, where a pointer reaches its items:
    /// the raster's (the document's area on a Cartesian chart, #414), the
    /// panel for a map that drew nothing.
    reach: RectF,
    map: HitMap<AnnotationLayer>,
    entries: Vec<(HitId, AnnotationElement)>,
    warnings: Vec<RenderWarning>,
}

impl AnnotationMap {
    pub(crate) fn empty(space: PixelSpace) -> Self {
        Self {
            state: AnnotationLayer::empty(),
            space,
            reach: space.panel,
            map: HitMap::for_state(),
            entries: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn hit_map(&self) -> &HitMap<AnnotationLayer> {
        &self.map
    }

    /// The layer state the map was built from.
    pub fn layer(&self) -> &AnnotationLayer {
        &self.state
    }

    /// The anchor space of the frame, for hosts that place new items at a
    /// pointer position or convert anchor kinds.
    pub fn space(&self) -> &PixelSpace {
        &self.space
    }

    /// Items the raster skipped, as `RenderWarning::AnnotationSkipped`.
    pub fn warnings(&self) -> &[RenderWarning] {
        &self.warnings
    }

    /// The common hit-map contract: a hit can be queried for identity,
    /// bounds, selection box, drag and handles. Nothing is selected
    /// implicitly. Where padded hit regions overlap the item the point is
    /// visually on wins, and later items win ties
    /// ([`crate::HitMap::hit_test`], #272).
    pub fn hit_test(&self, position: [f32; 2]) -> Option<HitId> {
        if position.iter().any(|v| !v.is_finite()) || !self.reach.contains(position[0], position[1])
        {
            return None;
        }
        self.map.hit_test(
            &self.state,
            &CpuTextMeasure::default(),
            position[0],
            position[1],
        )
    }

    pub fn element(&self, id: HitId) -> Option<&AnnotationElement> {
        self.entries.iter().find(|(i, _)| *i == id).map(|(_, e)| e)
    }

    pub fn entries(&self) -> impl Iterator<Item = (HitId, &AnnotationElement)> {
        self.entries.iter().map(|(id, e)| (*id, e))
    }

    /// The hit id of `DecorationId::Annotation(index)`, when that item was
    /// drawn.
    pub fn find(&self, index: usize) -> Option<HitId> {
        self.entries
            .iter()
            .find(|(_, e)| e.index == index)
            .map(|(id, _)| *id)
    }

    pub fn bounds(&self, id: HitId) -> Option<RectF> {
        self.map
            .get(id)?
            .bounds(&self.state, &CpuTextMeasure::default())
    }

    pub fn selection_box(&self, id: HitId) -> Option<crate::SelectionBox> {
        self.map
            .selection_box(id, &self.state, &CpuTextMeasure::default())
    }

    /// Update the chart's SSOT through the common Draggable policy, then
    /// refresh the layer. Reuse this map only until the frame's layout,
    /// size or font set changes.
    pub fn drag_by(
        &self,
        layer: &mut AnnotationLayer,
        id: HitId,
        dx: f32,
        dy: f32,
    ) -> Option<NudgeResult> {
        Some(
            self.map
                .get(id)?
                .as_draggable()?
                .drag_by(layer, &CpuTextMeasure::default(), dx, dy),
        )
    }

    /// [`Self::drag_by`] with the move snapped to guides first (#440): a
    /// text box or arrow snaps to the centres of the frame's panel and plot
    /// and to the edges and centres of the other text boxes and arrows,
    /// within `snap`'s reach ([`crate::HitMap::drag_snapped`]). `snap`
    /// keeps the guides of the move, in this map's frame, for
    /// [`crate::Renderer::refresh_annotations`] ([`crate::AnnotationRefresh::with_guides`]).
    pub fn drag_snapped(
        &self,
        layer: &mut AnnotationLayer,
        id: HitId,
        dx: f32,
        dy: f32,
        snap: &mut crate::layout::DragSnap,
    ) -> Option<NudgeResult> {
        let areas = crate::layout::SnapAreas::new(Some(self.space.panel), Some(self.space.plot));
        self.map.drag_snapped(
            id,
            layer,
            &CpuTextMeasure::default(),
            None,
            dx,
            dy,
            areas,
            snap,
        )
    }

    pub fn hit_resize_handle(
        &self,
        id: HitId,
        position: [f32; 2],
    ) -> Option<crate::resize::ResizeHandle> {
        self.map.get(id)?.as_resizable()?.hit_resize_handle(
            &self.state,
            &CpuTextMeasure::default(),
            position[0],
            position[1],
        )
    }

    pub fn resize_by(
        &self,
        layer: &mut AnnotationLayer,
        id: HitId,
        handle: crate::resize::ResizeHandle,
        dx: f32,
        dy: f32,
    ) -> Option<NudgeResult> {
        Some(self.map.get(id)?.as_resizable()?.resize_by(
            layer,
            &CpuTextMeasure::default(),
            handle,
            dx,
            dy,
        ))
    }

    /// The vertex of a polygon item whose handle square covers `position`.
    pub fn hit_vertex(&self, id: HitId, position: [f32; 2]) -> Option<usize> {
        self.element(id)?
            .hit_vertex(&self.state, position[0], position[1])
    }

    /// Move one vertex of a polygon item by a screen delta, through the
    /// item's anchor space; `None` for an item that is not a drawn
    /// polygon.
    pub fn drag_vertex(
        &self,
        layer: &mut AnnotationLayer,
        id: HitId,
        vertex: usize,
        dx: f32,
        dy: f32,
    ) -> Option<NudgeResult> {
        let element = self.element(id)?;
        if !matches!(
            layer.items.get(element.index).map(|item| &item.kind),
            Some(AnnotationKind::Polygon { .. })
        ) {
            return None;
        }
        let mut moved = element.clone();
        moved.handle = Some(model::annotation::AnnotationHandle::Vertex(vertex));
        Some(layer.nudge(moved, &CpuTextMeasure::default(), dx, dy))
    }
}

/// What a pointer hit on the active layer's route names: an annotation item
/// or an element of the chart's own hit map (the Cartesian
/// [`HitMap::for_active_layer`] map or the radial frame's
/// [`RadialFrame::decorations`](crate::radial::RadialFrame::decorations)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerHit {
    /// An annotation item: its index in `annotations.items` (the
    /// `DecorationId::Annotation(index)` it selects) and its id in the
    /// frame's [`AnnotationMap`].
    Annotation { index: usize, id: HitId },
    /// An element of the chart's own hit map.
    Element(HitId),
    /// A part of the size legend (#798), which reads its series and so is
    /// not an element of the config's hit map.
    SizeLegend(model::size_legend::SizeLegendRef),
}

impl AnnotationMap {
    /// Whether pointer events reach the annotation items: only while the
    /// annotation layer is the active layer and is shown. `layer` is the
    /// document's current annotation layer (its `visible` flag never
    /// re-rasterizes, so the map's own copy may be older).
    pub fn receives_pointer(active: LayerRef, layer: &AnnotationLayer) -> bool {
        active == LayerRef::Annotations && layer.visible
    }

    /// The pointer route of the active layer: the annotation items sit on
    /// top of the chart's own hit map while `active` is
    /// [`LayerRef::Annotations`] (and the layer is shown), so a hit on an
    /// item wins and anything else falls through to `below`, the chart's
    /// own hit test. While another layer is active the items are not part
    /// of the route at all and every click passes through to `below`.
    pub fn route(
        &self,
        active: LayerRef,
        layer: &AnnotationLayer,
        position: [f32; 2],
        below: impl FnOnce() -> Option<HitId>,
    ) -> Option<LayerHit> {
        self.route_when(Self::receives_pointer(active, layer), position, below)
    }

    fn route_when(
        &self,
        receives_pointer: bool,
        position: [f32; 2],
        below: impl FnOnce() -> Option<HitId>,
    ) -> Option<LayerHit> {
        if receives_pointer
            && let Some(id) = self.hit_test(position)
            && let Some(element) = self.element(id)
        {
            return Some(LayerHit::Annotation {
                index: element.index,
                id,
            });
        }
        below().map(LayerHit::Element)
    }
}

/// One rasterization of an annotation layer: the canvas reference the GPU
/// marks are tested against (#603).
#[cfg(test)]
pub(crate) struct AnnotationRaster {
    /// Premultiplied RGBA8, `None` when no span was drawn.
    pub underlay: Option<Vec<u8>>,
    /// Premultiplied RGBA8, `None` when nothing was drawn above the data.
    pub overlay: Option<Vec<u8>>,
    pub map: AnnotationMap,
}

/// What one rasterization needs.
pub(crate) struct RasterRequest<'a> {
    pub layer: &'a AnnotationLayer,
    /// The frame's anchor space, in the map's logical coordinates.
    pub space: PixelSpace,
    /// The logical origin of the raster's top-left pixel (the chart area's
    /// origin for Cartesian charts, zero for the radial chart).
    pub origin: [f32; 2],
    /// Raster size in physical pixels.
    pub size: (u32, u32),
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// The display or export scale the layer's pixel values already carry
    /// (#205): a Cartesian frame draws a scaled config at `scale` 1 and
    /// carries its scale here, so the items' dash patterns, which are in
    /// logical pixels at 1x, scale with their widths (#861). 1 where the
    /// items are unscaled (the radial chart's layer, drawn at `scale`).
    pub carried: f32,
    /// The item whose selection box is drawn on the overlay.
    pub selected: Option<usize>,
    /// The snap guides of the drag in progress, drawn with that selection
    /// box (#440); [`crate::layout::SnapGuides::NONE`] for every export.
    pub guides: crate::layout::SnapGuides,
    pub policy: FontPolicy,
    /// The document whose subplots' markers the layer draws (#205), after
    /// its items; `None` for a chart without subplots (the radial chart).
    pub markers: Option<&'a crate::config::Config>,
}

/// Measure a text block in logical pixels: the renderer's glyph stack at
/// the raster's physical scale, so the hit map and the raster agree at every
/// output scale.
fn measure(
    text: &model::text::RichText,
    padding: f32,
    scale: f32,
    policy: FontPolicy,
) -> Option<MeasuredText> {
    if text.segments.is_empty() {
        return None;
    }
    let m = measure_rich_text(&scaled_rich_text(text, scale), policy);
    Some(MeasuredText::new(
        [
            m.width / scale + padding * 2.0,
            m.height() / scale + padding * 2.0,
        ],
        m.ascent / scale,
        padding,
        text.font_size,
    ))
}

fn skip_reason(
    kind: &AnnotationKind,
    space: &PixelSpace,
    text_size: Option<[f32; 2]>,
) -> AnnotationSkip {
    let axes = space.value_axes();
    let finite_anchor = |a: &Anchor| match *a {
        Anchor::Data { x, y } => x.is_finite() && y.is_finite(),
        Anchor::Ratio { x, y } => x.is_finite() && y.is_finite(),
        // #551: a variant this renderer does not know; covered by
        // `Anchor::ALL`. Skipped as non-finite.
        _ => false,
    };
    let axis_has_values = |axis: AnnotationAxis| match axis {
        AnnotationAxis::X => axes[0],
        AnnotationAxis::Y => axes[1],
    };
    let anchor_has_axes = |a: &Anchor| !matches!(a, Anchor::Data { .. }) || (axes[0] && axes[1]);
    match kind {
        AnnotationKind::ReferenceLine { axis, value, .. } => {
            if !value.is_finite() {
                AnnotationSkip::NonFinite
            } else if !axis_has_values(*axis) {
                AnnotationSkip::NoValueAxis
            } else {
                AnnotationSkip::OutOfRange
            }
        }
        AnnotationKind::Span { axis, from, to, .. } => {
            if !from.is_finite() || !to.is_finite() {
                AnnotationSkip::NonFinite
            } else if !axis_has_values(*axis) {
                AnnotationSkip::NoValueAxis
            } else {
                AnnotationSkip::OutOfRange
            }
        }
        AnnotationKind::Text { anchor, .. } => {
            if text_size.is_none() {
                AnnotationSkip::EmptyText
            } else if !finite_anchor(anchor) {
                AnnotationSkip::NonFinite
            } else if !anchor_has_axes(anchor) {
                AnnotationSkip::NoValueAxis
            } else {
                AnnotationSkip::OutOfRange
            }
        }
        AnnotationKind::Arrow { from, to, .. } => {
            if !finite_anchor(from) || !finite_anchor(to) {
                AnnotationSkip::NonFinite
            } else if !anchor_has_axes(from) || !anchor_has_axes(to) {
                AnnotationSkip::NoValueAxis
            } else {
                AnnotationSkip::OutOfRange
            }
        }
        AnnotationKind::Rect { from, to, .. }
        | AnnotationKind::Ellipse { from, to, .. }
        | AnnotationKind::Image { from, to, .. } => {
            if !finite_anchor(from) || !finite_anchor(to) {
                AnnotationSkip::NonFinite
            } else if !anchor_has_axes(from) || !anchor_has_axes(to) {
                AnnotationSkip::NoValueAxis
            } else {
                AnnotationSkip::OutOfRange
            }
        }
        AnnotationKind::Polygon { vertices, .. } => {
            if !vertices.iter().all(finite_anchor) {
                AnnotationSkip::NonFinite
            } else if !vertices.iter().all(anchor_has_axes) {
                AnnotationSkip::NoValueAxis
            } else {
                AnnotationSkip::OutOfRange
            }
        }
        // A kind this renderer does not know has no place to draw.
        _ => AnnotationSkip::OutOfRange,
    }
}

/// The annotation raster's sink: one canvas per slot, each created by the
/// first part placed into it, so a layer with nothing below (or above) the
/// data has no texture for that slot. Test support (#603).
#[cfg(test)]
struct LayerSink {
    underlay: Option<Canvas>,
    overlay: Option<Canvas>,
    size: (u32, u32),
    origin: [f32; 2],
    scale: f32,
    carried: f32,
    policy: FontPolicy,
    /// The first text that could not be drawn; [`rasterize`] returns it.
    text_error: Option<crate::FiggyError>,
}

#[cfg(test)]
impl LayerSink {
    fn ensure(&mut self, slot: Slot) {
        let (w, h) = self.size;
        let canvas = match slot {
            Slot::Below => &mut self.underlay,
            Slot::Above => &mut self.overlay,
        };
        if canvas.is_none() {
            *canvas = Canvas::new(w, h);
        }
    }

    fn canvas_sink(&mut self) -> crate::decoration_render::CanvasSink<'_> {
        crate::decoration_render::CanvasSink::placed(
            self.underlay.as_mut(),
            self.overlay.as_mut(),
            crate::sketch::DecoStroker::Precise,
            self.policy,
            self.origin,
            self.scale,
        )
        .carrying(self.carried)
    }
}

#[cfg(test)]
impl Sink for LayerSink {
    fn text(&mut self, slot: Slot, text: &model::internal::sink::PlacedText<'_>) {
        self.ensure(slot);
        if self.text_error.is_some() {
            return;
        }
        let drawn = {
            let mut sink = self.canvas_sink();
            sink.text(slot, text);
            sink.finish()
        };
        if let Err(error) = drawn {
            self.text_error = Some(error);
        }
    }

    fn stroke(
        &mut self,
        slot: Slot,
        a: [f32; 2],
        b: [f32; 2],
        style: &model::internal::sink::StrokeStyle<'_>,
    ) {
        self.ensure(slot);
        let mut sink = self.canvas_sink();
        sink.stroke(slot, a, b, style);
        // A stroke draws no text, so the sink ends without an error; its
        // end paints the stroke it holds (#589).
        let _no_text = sink.finish();
    }

    fn rect(
        &mut self,
        slot: Slot,
        rect: RectF,
        fill: Option<model::Color>,
        border: Option<model::internal::sink::Border<'_>>,
    ) {
        if fill.is_none() && border.is_none() {
            return;
        }
        self.ensure(slot);
        self.canvas_sink().rect(slot, rect, fill, border);
    }

    fn triangle(&mut self, slot: Slot, points: [[f32; 2]; 3], color: model::Color) {
        self.ensure(slot);
        self.canvas_sink().triangle(slot, points, color);
    }

    fn path(
        &mut self,
        slot: Slot,
        segments: &[model::internal::sink::PathSegment],
        style: &model::internal::sink::StrokeStyle<'_>,
    ) {
        self.ensure(slot);
        self.canvas_sink().path(slot, segments, style);
    }

    fn polygon(
        &mut self,
        slot: Slot,
        points: &[[f32; 2]],
        fill: Option<model::Color>,
        border: Option<&model::internal::sink::StrokeStyle<'_>>,
    ) {
        if fill.is_none() && border.is_none() {
            return;
        }
        self.ensure(slot);
        self.canvas_sink().polygon(slot, points, fill, border);
    }

    fn ramp(&mut self, slot: Slot, rect: RectF, bar: &model::config::ColorBarOptions) {
        self.ensure(slot);
        self.canvas_sink().ramp(slot, rect, bar);
    }

    fn image(&mut self, slot: Slot, rect: RectF, clip: RectF, png: &std::sync::Arc<[u8]>) {
        self.ensure(slot);
        self.canvas_sink().image(slot, rect, clip, png);
    }
}

/// Rasterize `request.layer` into the underlay and overlay and register the
/// drawn items in an [`AnnotationMap`]. Items are drawn in index order; a
/// hidden or unplaceable item is skipped and, when unplaceable, reported.
/// Each item is placed once, through [`AnnotationElement::emit`]: the
/// canvas sink paints the parts and the hit map's sinks read the same parts.
/// A text that cannot be drawn (a glyph above `MAX_GLYPH_PX`) is an error.
/// The canvas reference of [`place_marks`]: test support (#603).
#[cfg(test)]
pub(crate) fn rasterize(request: &RasterRequest<'_>) -> crate::Result<AnnotationRaster> {
    let (w, h) = request.size;
    let scale = request.scale;
    let origin = request.origin;
    let Some(mut map) = layer_map(request) else {
        return Ok(AnnotationRaster {
            underlay: None,
            overlay: None,
            map: empty_layer_map(request),
        });
    };
    let mut sink = LayerSink {
        underlay: None,
        overlay: None,
        size: (w, h),
        origin,
        scale,
        carried: request.carried,
        policy: request.policy,
        text_error: None,
    };
    if let Some(selection) = place_layer(request, &mut sink, &mut map) {
        sink.ensure(Slot::Above);
        if let Some(c) = sink.overlay.as_mut() {
            crate::decoration_render::draw_selection_box(c, &selection, origin, scale);
        }
    }
    if let Some(error) = sink.text_error {
        return Err(error);
    }
    Ok(AnnotationRaster {
        underlay: sink.underlay.map(Canvas::into_rgba),
        overlay: sink.overlay.map(Canvas::into_rgba),
        map,
    })
}

/// [`rasterize`] for the GPU (#603): the layer placed into `marks`' scenes
/// and written to the GPU, and its hit map. The same placement, hit map
/// and selection box as the raster's.
pub(crate) fn place_marks(
    request: &RasterRequest<'_>,
    marks: &mut crate::annotation_marks::LayerMarks,
    gpu: crate::annotation_marks::MarkGpu<'_>,
    reuse: bool,
    admit: &mut dyn FnMut(u64) -> crate::Result<()>,
) -> crate::Result<AnnotationMap> {
    let Some(mut map) = layer_map(request) else {
        marks.below.clear((0, 0));
        marks.above.clear((0, 0));
        marks.underlay = None;
        marks.overlay = None;
        return Ok(empty_layer_map(request));
    };
    let mut sink = crate::annotation_marks::MarkSink::new(
        &mut marks.below,
        &mut marks.above,
        &mut marks.cells,
        request.size,
        request.origin,
        request.scale,
        request.carried,
        request.policy,
    );
    if let Some(selection) = place_layer(request, &mut sink, &mut map) {
        sink.selection(&selection);
    }
    sink.finish(gpu, admit)?;
    marks.upload(gpu, reuse)?;
    Ok(map)
}

/// The hit map of a layer drawn at `request`'s size and scale, before its
/// items are placed; `None` for a layer of no pixels.
fn layer_map(request: &RasterRequest<'_>) -> Option<AnnotationMap> {
    let (w, h) = request.size;
    let scale = request.scale;
    if w == 0 || h == 0 || scale <= 0.0 || !scale.is_finite() {
        return None;
    }
    let mut map = empty_layer_map(request);
    map.reach = RectF {
        x: request.origin[0],
        y: request.origin[1],
        width: w as f32 / scale,
        height: h as f32 / scale,
    };
    Some(map)
}

/// The hit map of a layer that places nothing.
fn empty_layer_map(request: &RasterRequest<'_>) -> AnnotationMap {
    let mut map = AnnotationMap::empty(request.space);
    map.state = request.layer.clone();
    map
}

/// Place `request.layer` into `sink` and register the drawn items in
/// `map`, in index order ([`emit_annotation_layer`]); the selection box of
/// the selected item, with the drag's snap guides, for the caller to draw
/// over the layer.
fn place_layer(
    request: &RasterRequest<'_>,
    sink: &mut dyn Sink,
    map: &mut AnnotationMap,
) -> Option<crate::SelectionBox> {
    let mut registered = Vec::new();
    emit_annotation_layer(request, sink, &mut |placed| match placed {
        Ok(element) => registered.push(element),
        Err(warning) => map.warnings.push(warning),
    });
    for element in registered {
        let id = map.map.register(element.clone());
        map.entries.push((id, element));
    }
    let index = request.selected?;
    let id = map.find(index)?;
    let selection = map.selection_box(id)?;
    Some(selection.with_snap_guides(request.guides))
}

/// Place every item of `request.layer` into `sink`, in index order, through
/// [`AnnotationElement::emit`]: the one placement of the layer, which the
/// raster paints and the vector export writes. A hidden item is skipped; an
/// item that cannot be placed is reported to `placed` as its warning, a
/// placed one as its element.
pub(crate) fn emit_annotation_layer(
    request: &RasterRequest<'_>,
    sink: &mut dyn Sink,
    placed: &mut dyn FnMut(Result<AnnotationElement, RenderWarning>),
) {
    for (index, item) in request.layer.items.iter().enumerate() {
        if !item.visible {
            continue;
        }
        match place_item(index, item, request.space, request.scale, request.policy) {
            Ok(element) => {
                element.emit(request.layer, sink);
                placed(Ok(element));
            }
            Err(reason) => placed(Err(RenderWarning::AnnotationSkipped { index, reason })),
        }
    }
    // The insets' markers (#205): placed from the SSOT on every draw, so
    // they follow the insets and the view. They are not selectable.
    if let Some(document) = request.markers {
        document.emit_inset_markers(sink);
    }
}

/// Measure `item` at `scale` and check that it has a position in `space`:
/// the element [`emit_annotation_layer`] registers as `items[index]`, or why
/// the raster skips it. Visibility is the caller's to check.
fn place_item(
    index: usize,
    item: &Annotation,
    space: PixelSpace,
    scale: f32,
    policy: FontPolicy,
) -> Result<AnnotationElement, AnnotationSkip> {
    let measured = match &item.kind {
        AnnotationKind::ReferenceLine { label, .. } => {
            label.as_ref().and_then(|t| measure(t, 0.0, scale, policy))
        }
        AnnotationKind::Span { .. }
        | AnnotationKind::Rect { .. }
        | AnnotationKind::Ellipse { .. }
        | AnnotationKind::Polygon { .. }
        | AnnotationKind::Image { .. } => None,
        AnnotationKind::Text {
            text, box_style, ..
        } => measure(
            text,
            box_style.as_ref().map_or(0.0, |b| b.padding),
            scale,
            policy,
        ),
        AnnotationKind::Arrow { text, .. } => {
            text.as_ref().and_then(|t| measure(t, 0.0, scale, policy))
        }
        _ => None,
    };
    let text_size = measured.map(|m| m.size);
    if let AnnotationKind::Table(table) = &item.kind {
        let metrics = table.measure(&ScaledMeasure { scale, policy });
        if model::annotation::table_geometry(table, &space, &metrics).is_none() {
            return Err(table_skip_reason(table, &space));
        }
        return Ok(AnnotationElement::new(index, space, None, None).with_table(Some(metrics)));
    }
    if geometry(&item.kind, &space, text_size).is_none() {
        return Err(skip_reason(&item.kind, &space, text_size));
    }
    Ok(AnnotationElement::new(index, space, measured, None))
}

/// Why a table annotation is not drawn: its axis has no values, or the
/// block misses the panel.
fn table_skip_reason(
    table: &model::annotation::TableAnnotation,
    space: &PixelSpace,
) -> AnnotationSkip {
    let axes = space.value_axes();
    let has_values = match table.axis {
        AnnotationAxis::X => axes[0],
        AnnotationAxis::Y => axes[1],
    };
    if has_values {
        AnnotationSkip::OutOfRange
    } else {
        AnnotationSkip::NoValueAxis
    }
}

/// Text measured the way the annotation raster draws it: at `scale`
/// physical pixels per logical pixel in `policy`, reported in logical
/// pixels (the frame measure of `radial_layout.rs`).
struct ScaledMeasure {
    scale: f32,
    policy: FontPolicy,
}

impl model::text::MeasureText for ScaledMeasure {
    fn measure_rich(&self, rt: &model::text::RichText) -> model::text::TextExtents {
        let m = measure_rich_text(&scaled_rich_text(rt, self.scale), self.policy);
        model::text::TextExtents {
            width: m.width / self.scale,
            ascent: m.ascent / self.scale,
            descent: m.descent / self.scale,
        }
    }
    fn measure_plain(&self, text: &str, family: &str, size: f32) -> model::text::TextExtents {
        let m = crate::text_render::measure_plain_text(
            text,
            family,
            size * self.scale,
            false,
            false,
            self.policy,
        );
        model::text::TextExtents {
            width: m.width / self.scale,
            ascent: m.ascent / self.scale,
            descent: m.descent / self.scale,
        }
    }
    fn font_line(&self, family: &str, size: f32) -> model::text::TextExtents {
        let m = crate::text_render::font_line_metrics(family, size * self.scale, self.policy);
        model::text::TextExtents {
            width: 0.0,
            ascent: m.ascent / self.scale,
            descent: m.descent / self.scale,
        }
    }
}

/// Where an annotation item that is not part of a layer yet would be drawn
/// ([`preview_annotation`], #312).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct AnnotationPreview {
    /// The item's screen geometry, the one its hit bounds and raster share:
    /// a span's or a reference line's whole extent before a broken axis'
    /// gaps are cut out of it, a text block's rectangle, an arrow's ends, a
    /// shape's polygon clipped to the plot.
    pub geometry: AnnotationGeometry,
    /// The union of every part the raster paints for the item, its label
    /// included: the bounds the hit map gives it once it is drawn.
    pub bounds: RectF,
}

/// Place `item` the way the annotation raster places an item of a layer in
/// a frame of anchor space `space` (the space an [`AnnotationMap`] reports,
/// [`pixel_space_for_config`] of the drawn config), measuring its text at
/// `scale` physical pixels per logical pixel with `policy`, without drawing
/// or registering anything. `item` is in the space's pixel units, so a
/// display-scaled frame takes an item scaled the same way
/// ([`Annotation::scale_in_place`]). `item.visible` is not consulted: this is
/// the item as it is drawn once shown. An item the raster would skip
/// returns the reason it reports for it.
pub fn preview_annotation(
    item: &Annotation,
    space: PixelSpace,
    scale: f32,
    policy: FontPolicy,
) -> std::result::Result<AnnotationPreview, AnnotationSkip> {
    let element = place_item(0, item, space, scale, policy)?;
    // The element reads its item from a layer: a one-item layer holding a
    // shown copy of this configuration.
    let layer = AnnotationLayer::new()
        .with_visible(true)
        .with_items(vec![item.clone().with_visible(true)]);
    let geometry = element.geometry(&layer).ok_or(AnnotationSkip::OutOfRange)?;
    let bounds = SelectionGeometry::bounds(&element, &layer, &CpuTextMeasure::default())
        .ok_or(AnnotationSkip::OutOfRange)?;
    Ok(AnnotationPreview { geometry, bounds })
}

#[cfg(any(feature = "radial", feature = "map"))]
/// The selected annotation index named by the radial chart's decoration
/// selection.
pub(crate) fn selected_index(selected: Option<&DecorationId>) -> Option<usize> {
    AnnotationLayer::selected_index(selected)
}

// GPU side of the radial chart's annotation layer.

#[cfg(any(feature = "radial", feature = "map"))]
/// The marks pipelines of the radial and map charts' annotation layer
/// (#603), created on the first frame that has an annotation to draw.
pub(crate) struct AnnotationMarksPipeline {
    pub bindings: crate::annotation_marks::MarkBindings,
    /// The single-sample pipeline: exports, and a single-sample host target.
    pub pipeline: wgpu::RenderPipeline,
    /// The host target's pipeline when it is multisampled (#572), from the
    /// same module.
    pub target: Option<wgpu::RenderPipeline>,
}

#[cfg(any(feature = "radial", feature = "map"))]
impl AnnotationMarksPipeline {
    pub fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        ledger: &Arc<GpuLedger>,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        let bindings = crate::annotation_marks::MarkBindings::new(device, ledger);
        let pipeline = |samples| {
            crate::annotation_marks::create_mark_pipeline(device, cache, &bindings, format, samples)
        };
        let target = (sample_count > 1).then(|| pipeline(sample_count));
        let pipeline = pipeline(1);
        Self {
            bindings,
            pipeline,
            target,
        }
    }
}

/// One uploaded annotation raster and its bind group.
pub(crate) struct LayerTexture {
    pub texture: TrackedTexture,
    pub bind_group: wgpu::BindGroup,
}

#[cfg(feature = "map")]
/// The fullscreen textured pipeline of the map chart's decoration raster
/// (title, legend, scale bar), created with the map's first frame.
pub(crate) struct AnnotationPipeline {
    pub layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    /// The single-sample pipeline: exports, and a single-sample host target.
    pub pipeline: wgpu::RenderPipeline,
    /// The host target's pipeline when it is multisampled (#572), from the
    /// same module.
    pub target: Option<wgpu::RenderPipeline>,
}

#[cfg(feature = "map")]
impl AnnotationPipeline {
    #[cfg(feature = "map")]
    pub fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        let layout = crate::data_render::create_texture_bind_group_layout(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("figgy annotation sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shader = crate::data_render::ShaderModules::fullscreen(device);
        let pipeline = |samples| {
            crate::data_render::create_fullscreen_textured_pipeline_with_sample_count(
                device, cache, &shader, &layout, format, samples,
            )
        };
        let target = (sample_count > 1).then(|| pipeline(sample_count));
        let pipeline = pipeline(1);
        Self {
            layout,
            sampler,
            pipeline,
            target,
        }
    }

    pub(crate) fn upload(
        &self,
        gpu: &RendererDevice,
        ledger: &Arc<GpuLedger>,
        label: &str,
        size: (u32, u32),
        rgba: &[u8],
    ) -> crate::Result<LayerTexture> {
        let device = gpu.device();
        // gpu-alloc: PanelTexture
        let texture = crate::renderer::create_texture_checked(
            device,
            &wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            "annotation texture",
        )?;
        let texture = TrackedTexture::new(ledger, GpuResourceKind::PanelTexture, texture);
        gpu.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 4),
                rows_per_image: Some(size.1),
            },
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
        let bind_group = crate::data_render::create_texture_bind_group(
            device,
            &self.layout,
            &texture.create_view(&Default::default()),
            &self.sampler,
        );
        Ok(LayerTexture {
            texture,
            bind_group,
        })
    }
}

/// The GPU marks of one radial annotation layer, shared between frames
/// that differ only in the layer's `visible` flag.
pub(crate) struct AnnotationRasters {
    overlay: Option<crate::annotation_marks::MarkLayer>,
    map: AnnotationMap,
}

/// The annotation layer of one radial chart frame: its texture and its hit
/// map. Draw [`Self::draw_overlay`] (or [`Self::draw_overlay_in`]) after the
/// chart frame, into the same attachment and the same region as the frame;
/// it is a no-op for a hidden layer and for a layer that draws nothing. The
/// radial chart has no value axes, so the layer draws no span below the
/// slices.
pub struct BoundedAnnotationFrame {
    rasters: Arc<AnnotationRasters>,
    /// `None` until the renderer has drawn an annotation; a layer with no
    /// textures never needs the pipeline. The single-sample pipeline.
    pipeline: Option<wgpu::RenderPipeline>,
    /// The host target's pipeline when it is multisampled (#572).
    target: Option<wgpu::RenderPipeline>,
    visible: bool,
    size: (u32, u32),
    /// The part of the chart the marks cover, in its physical pixels: the
    /// whole chart, or a radial frame's window (#615).
    window: crate::layout::Rect,
    /// The layer drawn offscreen at its prepare, on a browser that refuses
    /// viewports past the attachment (#987): [`Self::draw_overlay_to`]
    /// pastes the part on the target. `None` where layers draw directly.
    #[cfg(any(feature = "radial", feature = "map"))]
    offscreen: Option<crate::renderer::DrawnOffscreen>,
}

#[cfg(feature = "map")]
/// The whole of a chart of `size` physical pixels, as a window.
pub(crate) fn whole(size: (u32, u32)) -> crate::layout::Rect {
    whole_window(size)
}

#[cfg(any(feature = "radial", feature = "map"))]
fn whole_window(size: (u32, u32)) -> crate::layout::Rect {
    crate::layout::Rect {
        x: 0,
        y: 0,
        width: size.0,
        height: size.1,
    }
}

impl BoundedAnnotationFrame {
    /// Renderer-measured annotation hit map, in chart-local logical pixels.
    pub fn annotations(&self) -> &AnnotationMap {
        &self.rasters.map
    }

    /// Items the raster skipped, as `RenderWarning::AnnotationSkipped`.
    pub fn render_warnings(&self) -> &[RenderWarning] {
        self.rasters.map.warnings()
    }

    /// The pointer route of a radial chart whose active layer is `active`
    /// (an `Overlay` reads as `Base`): while the annotation layer is active
    /// and shown, its items sit on top of every decoration of the frame,
    /// which all stay registered below them; otherwise the items are not
    /// part of the route and the decorations answer alone. `decorations`
    /// names the decoration at `position` when the items do not take it:
    /// the radial frame's `decoration_at`, in the same chart-local
    /// coordinates. Slices are not part of either map and keep answering
    /// through the frame's GPU `pick` on every layer.
    pub fn route_active_layer(
        &self,
        active: LayerRef,
        position: [f32; 2],
        decorations: impl FnOnce() -> Option<HitId>,
    ) -> Option<LayerHit> {
        self.rasters.map.route_when(
            active.bounded() == LayerRef::Annotations && self.visible,
            position,
            decorations,
        )
    }

    /// Physical size of the chart frame the layer is drawn over.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The part of the chart the layer draws, in its physical pixels: the
    /// window of the radial frame it was prepared for
    /// ([`crate::RadialFrame::window`], #615), or the whole chart.
    pub fn window(&self) -> crate::layout::Rect {
        self.window
    }

    /// The window inside `area`, the chart's region: the layer's viewport.
    fn window_in(&self, area: crate::layout::Rect) -> crate::layout::Rect {
        crate::layout::Rect {
            x: area.x + self.window.x,
            y: area.y + self.window.y,
            width: self.window.width,
            height: self.window.height,
        }
    }

    /// `true` when [`Self::draw_overlay`] draws something.
    pub fn draws_overlay(&self) -> bool {
        self.visible && self.rasters.overlay.is_some()
    }

    /// True when the GPU rasters are shared (a `visible` toggle only).
    pub fn shares_rasters_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.rasters, &other.rasters)
    }

    /// Draw the layer at the top-left corner of the pass's attachment, as
    /// [`crate::RadialFrame::draw`] draws the frame: [`Self::draw_overlay_in`]
    /// with the whole attachment as the region.
    pub fn draw_overlay(&self, pass: &mut wgpu::RenderPass<'_>) {
        let area = self.area_at_origin();
        let window = self.window_in(area);
        self.draw(
            pass,
            self.target.as_ref(),
            crate::PaintTarget::new(self.size),
            area,
            window,
        );
    }

    /// Draw the layer into `area` of a target of `target_size` physical
    /// pixels, the region its chart frame was drawn into with
    /// [`crate::RadialFrame::draw_in`] (#572): the viewport is `area`, the
    /// scissor `area` clipped to the target. `area` has this layer's
    /// [`Self::size`]; another size records nothing and returns
    /// [`crate::FiggyError::StalePreparedFrame`].
    ///
    /// # See also
    ///
    /// [`Self::draw_overlay_to`], after [`crate::RadialFrame::draw_to`]:
    /// for a region a host clips or places partly off the target.
    pub fn draw_overlay_in(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target_size: (u32, u32),
        area: crate::layout::Rect,
    ) -> crate::Result<()> {
        self.draw_overlay_to(pass, crate::PaintTarget::new(target_size), area)
    }

    /// [`Self::draw_overlay_in`] into a [`crate::PaintTarget`] (#581), the
    /// one its chart frame was drawn into with
    /// [`crate::RadialFrame::draw_to`]: the viewport is `area` moved by the
    /// target's offset, the scissor that rectangle cut by the target and its
    /// clip.
    ///
    /// # See also
    ///
    /// [`Self::draw_overlay_in`], after [`crate::RadialFrame::draw_in`]:
    /// the same draw with the target's size alone.
    pub fn draw_overlay_to(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: crate::PaintTarget,
        area: crate::layout::Rect,
    ) -> crate::Result<()> {
        if (area.width, area.height) != self.size {
            return Err(crate::FiggyError::StalePreparedFrame {
                reason: format!(
                    "radial annotation layer of {}x{} px drawn into an area of {}x{} px",
                    self.size.0, self.size.1, area.width, area.height
                ),
            });
        }
        if let Some(clip) = target.clamp(self.window_in(area)) {
            #[cfg(any(feature = "radial", feature = "map"))]
            if let Some(offscreen) = &self.offscreen {
                offscreen.paint(pass, target, self.window_in(area));
                return Ok(());
            }
            self.draw(pass, self.target.as_ref(), target, area, clip);
        }
        Ok(())
    }

    #[cfg(any(feature = "radial", feature = "map"))]
    /// The window drawn as [`Self::draw_overlay_to`] draws it into a
    /// texture of its size with `blit`'s format and samples (#987): what
    /// that call pastes on a browser that refuses viewports past the
    /// attachment. `None` for a layer that draws nothing.
    fn draw_offscreen(
        &self,
        gpu: &crate::RendererDevice,
        blit: &crate::renderer::OffscreenBlit,
    ) -> crate::Result<Option<crate::renderer::DrawnOffscreen>> {
        if !self.draws_overlay() {
            return Ok(None);
        }
        let size = (self.window.width, self.window.height);
        let multisampled = self.target.is_some();
        crate::renderer::DrawnOffscreen::draw(gpu, blit, size, multisampled, |pass| {
            let corner = [-(self.window.x as i32), -(self.window.y as i32)];
            let target = crate::PaintTarget::new(size).with_offset(corner);
            let whole = whole_window(size);
            self.draw(
                pass,
                self.target.as_ref(),
                target,
                self.area_at_origin(),
                whole,
            );
        })
        .map(Some)
    }

    /// Whether the layer was drawn offscreen at its prepare (#987). Test
    /// support.
    #[cfg(all(feature = "test-internals", any(feature = "radial", feature = "map")))]
    pub fn drawn_offscreen(&self) -> bool {
        self.offscreen.is_some()
    }

    #[cfg(any(feature = "radial", feature = "map"))]
    /// The export's draw into its own single-sample target.
    pub(crate) fn draw_overlay_export(&self, pass: &mut wgpu::RenderPass<'_>) {
        let area = self.area_at_origin();
        let window = self.window_in(area);
        self.draw(pass, None, crate::PaintTarget::new(self.size), area, window);
    }

    fn area_at_origin(&self) -> crate::layout::Rect {
        crate::layout::Rect {
            x: 0,
            y: 0,
            width: self.size.0,
            height: self.size.1,
        }
    }

    /// Record the overlay with `target`, or the single-sample pipeline when
    /// `None`, at `area` clipped to `clip`; nothing for a hidden layer or a
    /// layer that draws nothing.
    fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: Option<&wgpu::RenderPipeline>,
        to: crate::PaintTarget,
        area: crate::layout::Rect,
        clip: crate::layout::Rect,
    ) {
        let (Some(layer), Some(pipeline)) = (
            self.rasters.overlay.as_ref().filter(|_| self.visible),
            target.or(self.pipeline.as_ref()),
        ) else {
            return;
        };
        to.set_viewport(pass, self.window_in(area));
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        layer.record(pass, pipeline);
    }
}

#[cfg(any(feature = "radial", feature = "map"))]
/// Everything the raster depends on besides the layer's `visible` flag.
///
/// The key owns every field of the [`RasterRequest`] the raster is drawn
/// from, and [`Self::request`] builds that request from the key alone, so a
/// field the raster reads that the key does not compare does not compile.
/// The layer is held with `visible` cleared: a visibility toggle shares
/// the rasters (the frame is keyed on `visible` separately), and a new
/// layer field is a compile error here, where its place in the key is
/// decided.
#[derive(Clone, PartialEq)]
struct RasterKey {
    layer: AnnotationLayer,
    space: PixelSpace,
    origin: [f32; 2],
    size: (u32, u32),
    scale: f32,
    selected: Option<usize>,
    guides: crate::layout::SnapGuides,
    policy: FontPolicy,
    fonts: u64,
}

#[cfg(any(feature = "radial", feature = "map"))]
impl RasterKey {
    #[cfg(any(feature = "radial", feature = "map"))]
    fn request(&self) -> RasterRequest<'_> {
        let RasterKey {
            layer,
            space,
            origin,
            size,
            scale,
            selected,
            guides,
            policy,
            fonts: _,
        } = self;
        RasterRequest {
            layer,
            space: *space,
            origin: *origin,
            size: *size,
            scale: *scale,
            carried: 1.0,
            selected: *selected,
            guides: *guides,
            policy: *policy,
            // The radial chart has no subplots to mark.
            markers: None,
        }
    }
}

#[cfg(any(feature = "radial", feature = "map"))]
/// Per-renderer cache of the radial chart's annotation layer: one GPU
/// layer of marks per distinct input, one frame per layer and visibility.
pub(crate) struct RadialAnnotationCache {
    format: wgpu::TextureFormat,
    sample_count: u32,
    pipeline: Option<AnnotationMarksPipeline>,
    /// The placement's scenes and text cells, kept to reuse their capacity
    /// and the baked texts; the GPU layers move into each frame's rasters.
    marks: crate::annotation_marks::LayerMarks,
    rasters: Option<(RasterKey, Arc<AnnotationRasters>)>,
    frame: Option<(RasterKey, bool, Arc<BoundedAnnotationFrame>)>,
}

#[cfg(any(feature = "radial", feature = "map"))]
impl RadialAnnotationCache {
    #[cfg(any(feature = "radial", feature = "map"))]
    pub fn new(format: wgpu::TextureFormat, sample_count: u32) -> Self {
        Self {
            format,
            sample_count,
            pipeline: None,
            marks: Default::default(),
            rasters: None,
            frame: None,
        }
    }

    #[cfg(feature = "radial")]
    pub fn clear(&mut self) {
        self.rasters = None;
        self.frame = None;
    }

    /// The key of marks of `window`, a part of the chart in its physical
    /// pixels: its pixel (0, 0) is the window's corner, at logical
    /// `window / scale`, exact at 1x and 2x (#615).
    fn key(
        layer: &AnnotationLayer,
        space: PixelSpace,
        window: crate::layout::Rect,
        scale: f32,
        selected: Option<usize>,
        guides: crate::layout::SnapGuides,
    ) -> RasterKey {
        RasterKey {
            layer: {
                let model::internal::fields::AnnotationLayerFields { visible: _, items } =
                    model::internal::fields::annotation_layer(layer);
                AnnotationLayer::new()
                    .with_visible(false)
                    .with_items(items.clone())
            },
            space,
            origin: [window.x as f32 / scale, window.y as f32 / scale],
            size: (window.width, window.height),
            scale,
            selected,
            guides,
            policy: FontPolicy::Standard,
            fonts: crate::text_render::font_generation(),
        }
    }

    /// The annotation frame for `layer` in `space` over a chart frame of
    /// `size` physical pixels, covering its `window` (the whole chart, or a
    /// radial frame's window, #615); the marks are placed at `scale`
    /// physical pixels per logical pixel. With
    /// `keep` false (an export, #469) the cached raster and frame are reused
    /// when they match but never replaced, so the frame drawn on screen
    /// stays cached. `admit` is asked for the GPU bytes new marks allocate,
    /// before any is allocated.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        gpu: &RendererDevice,
        ledger: &Arc<GpuLedger>,
        layer: &AnnotationLayer,
        space: PixelSpace,
        size: (u32, u32),
        window: crate::layout::Rect,
        scale: f32,
        selected: Option<usize>,
        guides: crate::layout::SnapGuides,
        keep: bool,
        offscreen: Option<&crate::renderer::OffscreenBlit>,
        admit: &mut dyn FnMut(u64) -> crate::Result<()>,
    ) -> crate::Result<Arc<BoundedAnnotationFrame>> {
        let key = Self::key(layer, space, window, scale, selected, guides);
        // A layer is drawn offscreen for the screen only, never for an
        // export (#987).
        let offscreen = offscreen.filter(|_| keep);
        if let Some((k, visible, frame)) = &self.frame
            && *k == key
            && *visible == layer.visible
            && frame.size == size
            && (offscreen.is_none() || frame.offscreen.is_some() || !frame.draws_overlay())
        {
            return Ok(Arc::clone(frame));
        }
        let rasters = match &self.rasters {
            Some((k, rasters)) if *k == key => Arc::clone(rasters),
            _ => {
                let device = gpu.device();
                // The marks pipeline is compiled on the first frame that has
                // an annotation to draw, not by the renderer constructor.
                let pipeline = match &mut self.pipeline {
                    Some(pipeline) => pipeline,
                    slot => slot.insert(AnnotationMarksPipeline::new(
                        device,
                        gpu.pipeline_cache(),
                        ledger,
                        self.format,
                        self.sample_count,
                    )),
                };
                let mark_gpu = crate::annotation_marks::MarkGpu {
                    device,
                    queue: gpu.queue(),
                    ledger,
                    bindings: &pipeline.bindings,
                    max_texture_dimension: device.limits().max_texture_dimension_2d,
                };
                // Never written in place: a frame still drawn holds the
                // previous layer.
                let mut map = place_marks(&key.request(), &mut self.marks, mark_gpu, false, admit)?;
                // A pointer reaches the items across the whole chart, as on
                // a frame of the whole chart: a window cuts only what is
                // drawn (#615), and a host may hit-test the last frame's
                // layer after a scroll moved the shown part past it.
                if window != whole_window(size) && map.reach.width > 0.0 {
                    map.reach = RectF {
                        x: 0.0,
                        y: 0.0,
                        width: size.0 as f32 / scale,
                        height: size.1 as f32 / scale,
                    };
                }
                // The radial space has no value axes: a span is skipped
                // with a warning and the layer has no underlay.
                self.marks.underlay = None;
                let rasters = Arc::new(AnnotationRasters {
                    overlay: self.marks.overlay.take(),
                    map,
                });
                if keep {
                    self.rasters = Some((key.clone(), Arc::clone(&rasters)));
                }
                rasters
            }
        };
        let mut frame = BoundedAnnotationFrame {
            rasters,
            pipeline: self.pipeline.as_ref().map(|p| p.pipeline.clone()),
            target: self.pipeline.as_ref().and_then(|p| p.target.clone()),
            visible: layer.visible,
            size,
            window,
            offscreen: None,
        };
        if let Some(blit) = offscreen.filter(|_| frame.draws_overlay()) {
            admit(crate::renderer::DrawnOffscreen::bytes((
                window.width,
                window.height,
            )))?;
            frame.offscreen = frame.draw_offscreen(gpu, blit)?;
        }
        let frame = Arc::new(frame);
        if keep {
            self.frame = Some((key, layer.visible, Arc::clone(&frame)));
        }
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::RichText;
    use crate::{AnnotationLineStyle, BoxStyle};
    use model::Color;

    fn space() -> PixelSpace {
        PixelSpace {
            panel: RectF {
                x: 0.,
                y: 0.,
                width: 200.,
                height: 120.,
            },
            plot: RectF {
                x: 40.,
                y: 10.,
                width: 140.,
                height: 90.,
            },
            x: AxisSpace {
                map: AxisMap::Linear { min: 0., max: 10. },
                inverted: false,
                breaks: crate::layout::BreakMap::IDENTITY,
            },
            y: AxisSpace {
                map: AxisMap::Linear { min: 0., max: 1. },
                inverted: false,
                breaks: crate::layout::BreakMap::IDENTITY,
            },
        }
    }

    fn pixel(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    // The pointer route: the items answer on top only while the annotation
    // layer is active and shown; elsewhere, and where no item is, the chart's
    // own hit test below answers. Routing never re-rasterizes.
    #[test]
    fn route_puts_items_on_top_only_for_the_active_annotation_layer() {
        let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut layer =
            AnnotationLayer::new()
                .with_visible(true)
                .with_items(vec![Annotation::new(AnnotationKind::Span {
                    axis: AnnotationAxis::X,
                    from: 2.,
                    to: 4.,
                    fill: Color::from_rgba(1., 0., 0., 0.5),
                })]);
        let map = rasterize(&RasterRequest {
            layer: &layer,
            space: space(),
            origin: [0., 0.],
            size: (200, 120),
            scale: 1.,
            carried: 1.0,
            selected: None,
            guides: crate::layout::SnapGuides::NONE,
            policy: FontPolicy::Standard,
            markers: None,
        })
        .unwrap()
        .map;
        let span = map.find(0).unwrap();
        let inside = [80., 50.];
        let outside = [150., 50.];
        let below = map_below();
        let element = |p: [f32; 2]| (p == outside || p == inside).then_some(below);
        assert_eq!(
            map.route(LayerRef::Annotations, &layer, inside, || element(inside)),
            Some(LayerHit::Annotation { index: 0, id: span })
        );
        assert_eq!(
            map.route(LayerRef::Annotations, &layer, outside, || element(outside)),
            Some(LayerHit::Element(below))
        );
        assert_eq!(
            map.route(LayerRef::Annotations, &layer, [-5., -5.], || None),
            None
        );
        for active in [LayerRef::Base, LayerRef::Overlay(0)] {
            assert_eq!(
                map.route(active, &layer, inside, || element(inside)),
                Some(LayerHit::Element(below)),
                "{active:?}"
            );
            assert_eq!(map.route(active, &layer, inside, || None), None);
        }
        layer.visible = false;
        assert!(!AnnotationMap::receives_pointer(
            LayerRef::Annotations,
            &layer
        ));
        assert_eq!(
            map.route(LayerRef::Annotations, &layer, inside, || element(inside)),
            Some(LayerHit::Element(below))
        );
    }

    /// Some id of another map, standing in for the chart's own hit test.
    fn map_below() -> HitId {
        let mut map = HitMap::<AnnotationLayer>::for_state();
        let _ = map.register(AnnotationElement::new(0, space(), None, None));
        map.register(AnnotationElement::new(1, space(), None, None))
    }

    #[test]
    fn raster_splits_underlay_and_overlay_and_reports_skips() {
        let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let layer = AnnotationLayer::new().with_visible(true).with_items(vec![
            Annotation::new(AnnotationKind::Span {
                axis: AnnotationAxis::X,
                from: 2.,
                to: 4.,
                fill: Color::from_rgba(1., 0., 0., 0.5),
            }),
            Annotation::new(AnnotationKind::ReferenceLine {
                axis: AnnotationAxis::Y,
                value: 0.5,
                style: AnnotationLineStyle::new()
                    .with_color(Color::BLACK)
                    .with_width(2.)
                    .with_style(Default::default()),
                label: Some(RichText::plain("half", Color::BLACK, 10., "")),
                below: false,
            }),
            Annotation::new(AnnotationKind::ReferenceLine {
                axis: AnnotationAxis::X,
                value: f64::NAN,
                style: Default::default(),
                label: None,
                below: false,
            }),
            Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Ratio { x: 0.1, y: 0.1 },
                text: RichText::plain("", Color::BLACK, 10., ""),
                box_style: None,
                align: Default::default(),
                angle_degrees: None,
            }),
            Annotation::new(AnnotationKind::Arrow {
                from: Anchor::Data { x: 1., y: 0.1 },
                to: Anchor::Data { x: 9., y: 0.9 },
                style: Default::default(),
                text: None,
            }),
            Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Ratio { x: 0.1, y: 0.1 },
                text: RichText::plain("hidden", Color::BLACK, 10., ""),
                box_style: None,
                align: Default::default(),
                angle_degrees: None,
            })
            .with_visible(false),
        ]);
        for scale in [1.0f32, 2.0] {
            let (w, h) = ((200. * scale) as u32, (120. * scale) as u32);
            let raster = rasterize(&RasterRequest {
                layer: &layer,
                space: space(),
                origin: [0., 0.],
                size: (w, h),
                scale,
                carried: 1.0,
                selected: Some(1),
                guides: crate::layout::SnapGuides::NONE,
                policy: FontPolicy::Standard,
                markers: None,
            })
            .unwrap();
            let underlay = raster.underlay.expect("span draws an underlay");
            let overlay = raster.overlay.expect("line and arrow draw an overlay");
            // The span covers x in 2..4 -> 68..96 logical px, every plot row.
            let inside = pixel(&underlay, w, (80. * scale) as u32, (50. * scale) as u32);
            assert_eq!(inside, [128, 0, 0, 128], "{scale}");
            let outside = pixel(&underlay, w, (120. * scale) as u32, (50. * scale) as u32);
            assert_eq!(outside, [0, 0, 0, 0]);
            // The span never reaches the overlay; the line sits at y = 55.
            assert_eq!(
                pixel(&overlay, w, (80. * scale) as u32, (30. * scale) as u32),
                [0; 4]
            );
            let on_line = pixel(&overlay, w, (80. * scale) as u32, (55. * scale) as u32);
            assert!(on_line[3] > 200, "{scale}: {on_line:?}");
            assert_eq!(
                raster.map.warnings(),
                &[
                    RenderWarning::AnnotationSkipped {
                        index: 2,
                        reason: AnnotationSkip::NonFinite
                    },
                    RenderWarning::AnnotationSkipped {
                        index: 3,
                        reason: AnnotationSkip::EmptyText
                    }
                ]
            );
            let drawn: Vec<usize> = raster.map.entries().map(|(_, e)| e.index).collect();
            assert_eq!(drawn, [0, 1, 4]);
            // Later items win where they overlap. The arrow runs from
            // (54, 91) to (166, 19) and hits only on its drawn shaft and
            // head, so it wins where it crosses the line at (110, 55) and
            // nowhere else on the line.
            let hit = raster.map.hit_test([175., 55.]).expect("line is hit");
            assert_eq!(raster.map.element(hit).unwrap().index, 1);
            assert_eq!(
                raster
                    .map
                    .hit_test([70., 98.])
                    .map(|id| raster.map.element(id).unwrap().index),
                Some(0)
            );
            let index_at = |p: [f32; 2]| {
                raster
                    .map
                    .hit_test(p)
                    .map(|id| raster.map.element(id).unwrap().index)
            };
            assert_eq!(index_at([110., 55.]), Some(4));
            assert_eq!(index_at([80., 55.]), Some(1));
            assert_eq!(index_at([80., 64.]), Some(0));
            assert_eq!(raster.map.hit_test([5., 5.]), None);
            let selection = raster.map.selection_box(hit).unwrap();
            assert_eq!(selection.handles().len(), 2);
        }
    }

    #[test]
    fn radial_space_rejects_data_anchors_with_a_warning() {
        let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut s = space();
        s.x = AxisSpace::NONE;
        s.y = AxisSpace::NONE;
        let layer = AnnotationLayer::new().with_visible(true).with_items(vec![
            Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Data { x: 1., y: 1. },
                text: RichText::plain("data", Color::BLACK, 10., ""),
                box_style: None,
                align: Default::default(),
                angle_degrees: None,
            }),
            Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Ratio { x: 0.2, y: 0.2 },
                text: RichText::plain("ratio", Color::BLACK, 10., ""),
                box_style: Some(BoxStyle::default()),
                align: Default::default(),
                angle_degrees: None,
            }),
            Annotation::new(AnnotationKind::Span {
                axis: AnnotationAxis::X,
                from: 0.,
                to: 1.,
                fill: Color::BLACK,
            }),
        ]);
        let raster = rasterize(&RasterRequest {
            layer: &layer,
            space: s,
            origin: [0., 0.],
            size: (200, 120),
            scale: 1.,
            carried: 1.0,
            selected: None,
            guides: crate::layout::SnapGuides::NONE,
            policy: FontPolicy::Standard,
            markers: None,
        })
        .unwrap();
        assert!(raster.underlay.is_none());
        assert!(raster.overlay.is_some());
        assert_eq!(
            raster.map.warnings(),
            &[
                RenderWarning::AnnotationSkipped {
                    index: 0,
                    reason: AnnotationSkip::NoValueAxis
                },
                RenderWarning::AnnotationSkipped {
                    index: 2,
                    reason: AnnotationSkip::NoValueAxis
                }
            ]
        );
        assert_eq!(raster.map.entries().count(), 1);
    }

    /// A preview places an item exactly as the raster places it as an
    /// item of a layer, at every scale, and reports the raster's skip
    /// reason for one it would not draw; it ignores `visible` (#312).
    #[test]
    fn preview_matches_the_rasterized_item() {
        let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let items = [
            Annotation::new(AnnotationKind::ReferenceLine {
                axis: AnnotationAxis::Y,
                value: 0.5,
                style: AnnotationLineStyle::default(),
                label: Some(RichText::plain("half", Color::BLACK, 10., "")),
                below: false,
            }),
            Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Data { x: 5., y: 0.5 },
                text: RichText::plain("note", Color::BLACK, 12., ""),
                box_style: Some(BoxStyle::default()),
                align: Default::default(),
                angle_degrees: None,
            }),
            Annotation::new(AnnotationKind::Arrow {
                from: Anchor::Ratio { x: 0.1, y: 0.9 },
                to: Anchor::Data { x: 8., y: 0.8 },
                style: Default::default(),
                text: Some(RichText::plain("up", Color::BLACK, 10., "")),
            }),
            Annotation::new(AnnotationKind::Rect {
                from: Anchor::Data { x: -2., y: 0.2 },
                to: Anchor::Data { x: 3., y: 0.6 },
                style: Default::default(),
            }),
        ];
        for scale in [1.0f32, 2.0] {
            let layer = AnnotationLayer::new()
                .with_visible(true)
                .with_items(items.to_vec());
            let raster = rasterize(&RasterRequest {
                layer: &layer,
                space: space(),
                origin: [0., 0.],
                size: ((200. * scale) as u32, (120. * scale) as u32),
                scale,
                carried: 1.0,
                selected: None,
                guides: crate::layout::SnapGuides::NONE,
                policy: FontPolicy::Standard,
                markers: None,
            })
            .unwrap();
            for (index, item) in items.iter().enumerate() {
                let id = raster.map.find(index).expect("drawn");
                let element = raster.map.element(id).unwrap();
                let preview =
                    preview_annotation(item, space(), scale, FontPolicy::Standard).unwrap();
                assert_eq!(Some(preview.geometry), element.geometry(&layer), "{index}");
                assert_eq!(Some(preview.bounds), raster.map.bounds(id), "{index}");
                let hidden = item.clone().with_visible(false);
                assert_eq!(
                    preview_annotation(&hidden, space(), scale, FontPolicy::Standard)
                        .unwrap()
                        .bounds,
                    preview.bounds
                );
            }
        }
        let skipped = Annotation::new(AnnotationKind::Span {
            axis: AnnotationAxis::X,
            from: 20.,
            to: 30.,
            fill: Color::BLACK,
        });
        assert_eq!(
            preview_annotation(&skipped, space(), 1., FontPolicy::Standard),
            Err(AnnotationSkip::OutOfRange)
        );
        let empty = Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Ratio { x: 0.5, y: 0.5 },
            text: RichText::plain("", Color::BLACK, 10., ""),
            box_style: None,
            align: Default::default(),
            angle_degrees: None,
        });
        assert_eq!(
            preview_annotation(&empty, space(), 1., FontPolicy::Standard),
            Err(AnnotationSkip::EmptyText)
        );
    }

    #[test]
    fn cartesian_space_follows_the_config_axes() {
        let mut config = crate::default::default_config();
        config.bottom_x.min = -1.;
        config.bottom_x.max = 3.;
        config.left_y.scale = AxisScale::Logarithmic;
        config.left_y.min = 1.;
        config.left_y.max = 100.;
        config.left_y.inverted = true;
        let s = pixel_space_for_config(&config);
        let da = RectF::from_rect(&config.data_area().unwrap().0);
        assert_eq!(s.plot, da);
        assert_eq!(s.panel, RectF::from_rect(&config.chart_area.0));
        assert_eq!(
            s.value_to_px(AnnotationAxis::X, 1.),
            Some(da.x + da.width * 0.5)
        );
        // Inverted log axis: 10 is halfway, 0 has no position.
        let mid = s.value_to_px(AnnotationAxis::Y, 10.).unwrap();
        assert!((mid - (da.y + da.height * 0.5)).abs() < 1e-3);
        assert_eq!(s.value_to_px(AnnotationAxis::Y, 0.), None);
        assert_eq!(s.value_axes(), [true, true]);
    }

    // #418: with a subplot beside the chart area the panel (where text boxes
    // and arrows may sit) is the document area; the plot, the axes and so
    // every anchor stay the chart's own.
    #[test]
    fn cartesian_space_panel_is_the_document_area() {
        let config = crate::default::default_config();
        let alone = pixel_space_for_config(&config);
        let mut document = config.clone();
        let mut sibling = config.clone();
        let area = config.chart_area.0;
        sibling.chart_area.0.x = area.x + area.width;
        document.subplots.push(
            crate::Subplot::new(sibling, &[])
                .with_series(Vec::new())
                .with_text_scale(Default::default()),
        );
        let s = pixel_space_for_config(&document);
        assert_eq!(s.panel, RectF::from_rect(&document.document_area()));
        assert_eq!(s.panel.width, 2.0 * area.width as f32);
        assert_eq!(s.plot, alone.plot);
        assert_eq!((s.x, s.y), (alone.x, alone.y));
        let anchor = Anchor::Ratio { x: 1.5, y: 0.5 };
        assert_eq!(s.anchor_to_px(&anchor), alone.anchor_to_px(&anchor));
    }

    // #440: the snap guides of an annotation drag are drawn on the overlay
    // with that item's selection box, and only there.
    #[test]
    fn annotation_snap_guides_draw_with_the_selection_box() {
        let layer = AnnotationLayer::new()
            .with_visible(true)
            .with_items(vec![Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Ratio { x: 0.2, y: 0.3 },
                text: RichText::plain("Note", Color::BLACK, 12., ""),
                box_style: None,
                align: Default::default(),
                angle_degrees: None,
            })]);
        let guides = crate::layout::SnapGuides::new(
            Some(crate::layout::SnapGuide {
                from: [100.0, 0.0],
                to: [100.0, 120.0],
            }),
            None,
        );
        let magenta = |rgba: &[u8]| {
            rgba.chunks_exact(4)
                .filter(|px| px[3] > 0 && px[0] > 170 && px[1] < 110 && px[2] > 90 && px[2] < px[0])
                .count()
        };
        let draw = |selected, guides| {
            rasterize(&RasterRequest {
                layer: &layer,
                space: space(),
                origin: [0., 0.],
                size: (200, 120),
                scale: 1.,
                carried: 1.0,
                selected,
                guides,
                policy: FontPolicy::Standard,
                markers: None,
            })
            .unwrap()
            .overlay
            .unwrap()
        };
        assert!(magenta(&draw(Some(0), guides)) > 100);
        assert_eq!(magenta(&draw(Some(0), crate::layout::SnapGuides::NONE)), 0);
        // No selection, no guide.
        assert_eq!(magenta(&draw(None, guides)), 0);
    }
}
