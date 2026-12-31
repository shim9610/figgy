//! The map chart's decorations (#699): its place on the canvas (the data
//! area), the title, the legend and the scale bar. One placement of each,
//! [`emit_decoration`], is what the decoration raster draws and what the
//! frame's `HitMap<MapConfig>` answers hits, selection boxes and drags from.

use model::internal::sink::{Border, DrawnPart, Parts, PlacedText, Sink, Slot, TextRef};
use model::layout::{NudgeReject, NudgeResult, RectF};
use model::map::{MapConfig, MapLegend, MapScaleBar};
use model::resize::{Resizable, ResizeHandle};
use model::select::Selectable;
use model::{Color, DecorationElement, DecorationId, Draggable, HitMap, MeasureText, TextExtents};

use crate::decoration::scaled_rich_text;
use crate::decoration_render::CanvasSink;
use crate::raster::Canvas;
use crate::sketch::DecoStroker;
use crate::text_render::{FontPolicy, font_line_metrics, measure_plain_text, measure_rich_text};

/// The map's text measure: a text measured at the frame's scale and
/// expressed in logical pixels, as the decoration raster draws it.
pub(super) struct FrameMeasure {
    pub(super) scale: f32,
}

impl MeasureText for FrameMeasure {
    fn measure_rich(&self, rt: &model::text::RichText) -> TextExtents {
        let m = measure_rich_text(&scaled_rich_text(rt, self.scale), FontPolicy::Standard);
        TextExtents {
            width: m.width / self.scale,
            ascent: m.ascent / self.scale,
            descent: m.descent / self.scale,
        }
    }
    fn font_line(&self, family: &str, size: f32) -> TextExtents {
        let m = font_line_metrics(family, size * self.scale, FontPolicy::Standard);
        TextExtents {
            width: 0.0,
            ascent: m.ascent / self.scale,
            descent: m.descent / self.scale,
        }
    }
}

/// A plain text's extents in logical pixels at `scale`.
fn plain(text: &str, family: &str, size: f32, scale: f32) -> TextExtents {
    let m = measure_plain_text(
        text,
        family,
        size * scale,
        false,
        false,
        FontPolicy::Standard,
    );
    TextExtents {
        width: m.width / scale,
        ascent: m.ascent / scale,
        descent: m.descent / scale,
    }
}

/// Where a map chart is laid out, in logical pixels: the canvas, the title
/// band at its top (none without a title), the automatic data area below
/// it and the data area the document resolves from it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub(super) canvas: RectF,
    pub(super) scale: f32,
    pub(super) band: f32,
    pub(super) automatic: RectF,
    pub(super) area: RectF,
}

/// The height of the title band: the title's line with 8 px above and 10
/// below, or nothing without a title, so a map without one fills its
/// canvas.
fn title_band(config: &MapConfig, measure: &FrameMeasure) -> f32 {
    match &config.chart_title {
        Some(t) if t.visible && !t.text.segments.is_empty() => {
            let m = measure.measure_rich(&t.text);
            8.0 + m.ascent + m.descent + 10.0
        }
        _ => 0.0,
    }
}

/// The frame of `config` on a canvas of logical `size` at `scale`; `None`
/// when its data area does not resolve.
pub(super) fn frame(config: &MapConfig, size: (u32, u32), scale: f32) -> Option<Frame> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let band = title_band(config, &FrameMeasure { scale }).min(h);
    let automatic = RectF {
        x: 0.0,
        y: band,
        width: w,
        height: h - band,
    };
    let area = config.decorations.resolve_data_area(automatic).ok()?;
    Some(Frame {
        canvas: RectF {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
        },
        scale,
        band,
        automatic,
        area,
    })
}

/// The data area of `config` on a canvas of logical `size`, at scale 1:
/// where a map link reads the map's place (#699 phase 4). `None` when it
/// does not resolve.
pub(crate) fn data_area(config: &MapConfig, size: (u32, u32)) -> Option<RectF> {
    frame(config, size, 1.0).map(|f| f.area)
}

/// The inset of the legend and the scale bar from the map's edges.
const INSET: f32 = 10.0;
/// The legend's padding, swatch edge and gap after the swatch.
const PAD: f32 = 8.0;
const SWATCH: f32 = 12.0;
const GAP: f32 = 6.0;

/// The name the legend gives style `index` of `config`.
fn layer_name(config: &MapConfig, index: usize) -> String {
    let style = &config.layers[index];
    style
        .name
        .clone()
        .unwrap_or_else(|| format!("Layer {}", style.layer))
}

fn emit_title(config: &MapConfig, f: &Frame, sink: &mut dyn Sink) {
    let Some(mut title) = config.chart_title.clone() else {
        return;
    };
    let offset = config
        .decorations
        .effective_offset(&DecorationId::ChartTitle);
    (title.offset_x, title.offset_y) = (offset[0], offset[1]);
    // The band is the title's line with 8 px above; the shared placement
    // puts the baseline at its own margin below `top`.
    model::select::emit_chart_title_in(
        &title,
        f.canvas,
        f.band,
        &FrameMeasure { scale: f.scale },
        sink,
    );
}

fn emit_legend(config: &MapConfig, legend: &MapLegend, f: &Frame, sink: &mut dyn Sink) {
    // The visible styles, each with its name and its measured text.
    let rows = || {
        config
            .layers
            .iter()
            .enumerate()
            .filter(|(_, s)| s.visible)
            .map(|(i, s)| {
                let name = layer_name(config, i);
                let m = plain(&name, &legend.font_family, legend.font_size, f.scale);
                (s, name, m)
            })
    };
    let (count, text_w) = rows().fold((0usize, 0.0f32), |(n, w), r| (n + 1, w.max(r.2.width)));
    if count == 0 {
        return;
    }
    let line = font_line_metrics(
        &legend.font_family,
        legend.font_size * f.scale,
        FontPolicy::Standard,
    );
    let (ascent, descent) = (line.ascent / f.scale, line.descent / f.scale);
    let row = (ascent + descent).max(SWATCH) + 4.0;
    let width = PAD + SWATCH + GAP + text_w + PAD;
    let height = PAD * 2.0 + row * count as f32 - 4.0;
    let offset = config.decorations.effective_offset(&DecorationId::Legend);
    // Beside a colour bar on its side (#1041); the whole area without one.
    let area = legend_area(config, f);
    let x = area.x + area.width - INSET - width + offset[0];
    let y = area.y + INSET + offset[1];
    sink.rect(
        Slot::Above,
        RectF {
            x,
            y,
            width,
            height,
        },
        Some(legend.background),
        Some(Border {
            color: Color::new(0.0, 0.0, 0.0, 0.2),
            width: 1.0,
            tag: "legend",
        }),
    );
    for (k, (style, name, m)) in rows().enumerate() {
        let top = y + PAD + row * k as f32;
        let swatch = RectF {
            x: x + PAD,
            y: top + (row - 4.0 - SWATCH) * 0.5,
            width: SWATCH,
            height: SWATCH,
        };
        let ink = style
            .fill
            .or(style.line)
            .or(style.point)
            .unwrap_or(legend.text_color);
        let border = style
            .line
            .filter(|_| style.fill.is_some())
            .map(|color| Border {
                color,
                width: style.line_width.clamp(1.0, 3.0),
                tag: "legend swatch",
            });
        sink.rect(Slot::Above, swatch, Some(ink), border);
        let baseline = top + (row - 4.0 - (ascent + descent)) * 0.5 + ascent;
        sink.text(
            Slot::Above,
            &PlacedText {
                text: TextRef::Plain {
                    text: &name,
                    family: &legend.font_family,
                    size: legend.font_size,
                    color: legend.text_color,
                },
                origin: (x + PAD + SWATCH + GAP, baseline),
                extents: m,
                rotation: None,
                outline: None,
            },
        );
    }
}

fn emit_scale_bar(config: &MapConfig, bar: &MapScaleBar, f: &Frame, sink: &mut dyn Sink) {
    let (length, metres) = MapScaleBar::length(&config.camera, 100.0);
    let label = MapScaleBar::label(metres);
    let m = plain(&label, &bar.font_family, bar.font_size, f.scale);
    let offset = config.decorations.effective_offset(&DecorationId::ScaleBar);
    let x = f.area.x + INSET + offset[0];
    let bottom = f.area.y + f.area.height - INSET + offset[1];
    // The bar: a 3 px band, its length the scale, with 6 px end ticks.
    sink.rect(
        Slot::Above,
        RectF {
            x,
            y: bottom - 3.0,
            width: length,
            height: 3.0,
        },
        Some(bar.color),
        None,
    );
    for end in [x, x + length - 1.5] {
        sink.rect(
            Slot::Above,
            RectF {
                x: end,
                y: bottom - 8.0,
                width: 1.5,
                height: 8.0,
            },
            Some(bar.color),
            None,
        );
    }
    sink.text(
        Slot::Above,
        &PlacedText {
            text: TextRef::Plain {
                text: &label,
                family: &bar.font_family,
                size: bar.font_size,
                color: bar.color,
            },
            origin: (x, bottom - 11.0 - m.descent),
            extents: m,
            rotation: None,
            outline: None,
        },
    );
}

/// The union of the rectangles and texts `emit` places.
fn drawn_bounds(emit: impl FnOnce(&mut dyn Sink)) -> Option<RectF> {
    let mut drawn: Option<RectF> = None;
    emit(&mut Parts(&mut |part| {
        let r = match part {
            DrawnPart::Text(r) | DrawnPart::Rect(r) => r,
            _ => return,
        };
        drawn = Some(drawn.map_or(r, |u| model::internal::sink::union(u, r)));
    }));
    drawn
}

/// The colour bar's strip on the map (#1041): inside the data area along
/// its `side`, its length `length_frac` of the area's edge less the insets,
/// placed by `align` and inset with its labels and title (at their own
/// place) in a box; then moved by the bar's own offset. Returns the strip,
/// the box, and the box before the offset (the band the legends leave to
/// it). The general chart's emit code draws it around the strip.
fn colorbar_place(
    bar: &model::config::ColorBarOptions,
    f: &Frame,
    measure: &FrameMeasure,
) -> Option<(RectF, RectF, RectF)> {
    use model::config::BarAlign;
    use model::layout::Side;
    let vertical = matches!(bar.side, Side::Left | Side::Right);
    let room = |edge: f32| (edge - 2.0 * (INSET + PAD)).max(0.0) * bar.length_frac.clamp(0.0, 1.0);
    let thick = bar.thickness_px.max(0.0);
    let strip = if vertical {
        RectF {
            x: 0.0,
            y: 0.0,
            width: thick,
            height: room(f.area.height),
        }
    } else {
        RectF {
            x: 0.0,
            y: 0.0,
            width: room(f.area.width),
            height: thick,
        }
    };
    if strip.width <= 0.0 || strip.height <= 0.0 {
        return None;
    }
    // The bar with its labels and its title at their own place: the title's
    // drag offset moves the title alone.
    let title = [
        bar.axis.title_option.offset_x,
        bar.axis.title_option.offset_y,
    ];
    let pieces = [
        drawn_bounds(|sink| {
            model::internal::chrome::emit_colorbar_at(
                bar,
                strip,
                Some(model::internal::chrome::ColorBarPiece::Bar),
                measure,
                sink,
            )
        }),
        drawn_bounds(|sink| {
            model::internal::chrome::emit_colorbar_at(
                bar,
                strip,
                Some(model::internal::chrome::ColorBarPiece::Title),
                measure,
                sink,
            )
        })
        .map(|r| r.translated(-title[0], -title[1])),
    ];
    let content = pieces
        .into_iter()
        .flatten()
        .reduce(model::internal::sink::union)?;
    let (w, h) = (content.width + 2.0 * PAD, content.height + 2.0 * PAD);
    let along = |start: f32, edge: f32, size: f32| match bar.align {
        BarAlign::Start => start + INSET,
        BarAlign::End => start + edge - INSET - size,
        _ => start + (edge - size) * 0.5,
    };
    let (bx, by) = match bar.side {
        Side::Left => (f.area.x + INSET, along(f.area.y, f.area.height, h)),
        Side::Right => (
            f.area.x + f.area.width - INSET - w,
            along(f.area.y, f.area.height, h),
        ),
        Side::Top => (along(f.area.x, f.area.width, w), f.area.y + INSET),
        _ => (
            along(f.area.x, f.area.width, w),
            f.area.y + f.area.height - INSET - h,
        ),
    };
    let (dx, dy) = (
        bx + PAD - content.x + bar.offset_x,
        by + PAD - content.y + bar.offset_y,
    );
    let home = RectF {
        x: bx,
        y: by,
        width: w,
        height: h,
    };
    Some((
        strip.translated(dx, dy),
        home.translated(bar.offset_x, bar.offset_y),
        home,
    ))
}

/// The part of the data area the map's legend and size legend take their
/// corners in: all of it, less the band along its side the colour bar
/// takes when it shows (at its place before a drag, so dragging the bar
/// moves nothing else).
fn legend_area(config: &MapConfig, f: &Frame) -> RectF {
    use model::layout::Side;
    let Some(bar) = config.colorbar.as_ref().filter(|b| b.visible) else {
        return f.area;
    };
    let Some((_, _, home)) = colorbar_place(bar, f, &FrameMeasure { scale: f.scale }) else {
        return f.area;
    };
    let a = f.area;
    let (left, top) = (a.x, a.y);
    let (right, bottom) = (a.x + a.width, a.y + a.height);
    let (l, t, r, b) = match bar.side {
        Side::Left => ((home.x + home.width).min(right), top, right, bottom),
        Side::Right => (left, top, home.x.max(left), bottom),
        Side::Top => (left, (home.y + home.height).min(bottom), right, bottom),
        _ => (left, top, right, home.y.max(top)),
    };
    RectF {
        x: l,
        y: t,
        width: r - l,
        height: b - t,
    }
}

fn emit_colorbar(
    config: &MapConfig,
    f: &Frame,
    piece: model::internal::chrome::ColorBarPiece,
    sink: &mut dyn Sink,
) {
    let Some(bar) = config.colorbar.as_ref().filter(|b| b.visible) else {
        return;
    };
    let measure = FrameMeasure { scale: f.scale };
    let Some((strip, back, _)) = colorbar_place(bar, f, &measure) else {
        return;
    };
    if piece == model::internal::chrome::ColorBarPiece::Bar {
        let background = config
            .legend
            .as_ref()
            .map_or(Color::new(1.0, 1.0, 1.0, 0.85), |l| l.background);
        sink.rect(
            Slot::Above,
            back,
            Some(background),
            Some(Border {
                color: Color::new(0.0, 0.0, 0.0, 0.2),
                width: 1.0,
                tag: "colorbar",
            }),
        );
    }
    model::internal::chrome::emit_colorbar_at(bar, strip, Some(piece), &measure, sink);
}

/// The size legend on the map (#1041): the general chart's, explaining the
/// first visible style sized by a column (or the one it names), in its
/// corner of the data area, after the map's legend when that shares it.
fn emit_size_legend(
    config: &MapConfig,
    f: &Frame,
    part: model::size_legend::SizeLegendPart,
    sink: &mut dyn Sink,
) {
    let (Some(legend), Some(style)) = (config.size_legend.as_ref(), config.size_legend_style())
    else {
        return;
    };
    let Some(map) = style.point_size_map.as_ref() else {
        return;
    };
    let beside = config
        .legend
        .as_ref()
        .filter(|_| legend.corner == model::legend::LegendCorner::TopRight)
        .and_then(|l| drawn_bounds(|sink| emit_legend(config, l, f, sink)));
    // The points' own colour, or a neutral grey when a column colours them.
    let color = style
        .point
        .filter(|_| style.point_by.is_single())
        .unwrap_or(Color::new(0.45, 0.45, 0.45, 1.0));
    model::internal::chrome::emit_map_size_legend(
        legend,
        map,
        color,
        legend_area(config, f),
        beside,
        Some(part),
        &FrameMeasure { scale: f.scale },
        sink,
    );
}

/// The one placement of decoration `id` of `config` on a canvas of logical
/// `size` at `scale`: the data area (a rectangle that paints nothing), the
/// title, the legend or the scale bar. The raster draws with it and the
/// frame's hit map answers from it. `false` when the document cannot be
/// laid out at that size.
pub(super) fn emit_decoration(
    config: &MapConfig,
    size: (u32, u32),
    scale: f32,
    id: &DecorationId,
    sink: &mut dyn Sink,
) -> bool {
    if config.validate().is_err() {
        return false;
    }
    let Some(f) = frame(config, size, scale) else {
        return false;
    };
    match id {
        DecorationId::DataArea => sink.rect(Slot::Above, f.area, None, None),
        DecorationId::ChartTitle => emit_title(config, &f, sink),
        DecorationId::Legend => {
            if let Some(legend) = &config.legend {
                emit_legend(config, legend, &f, sink);
            }
        }
        DecorationId::ScaleBar => {
            if let Some(bar) = &config.scale_bar {
                emit_scale_bar(config, bar, &f, sink);
            }
        }
        DecorationId::ColorBar => emit_colorbar(
            config,
            &f,
            model::internal::chrome::ColorBarPiece::Bar,
            sink,
        ),
        DecorationId::ColorBarTitle => emit_colorbar(
            config,
            &f,
            model::internal::chrome::ColorBarPiece::Title,
            sink,
        ),
        DecorationId::SizeLegend => {
            emit_size_legend(config, &f, model::size_legend::SizeLegendPart::Box, sink)
        }
        DecorationId::SizeLegendTitle => {
            emit_size_legend(config, &f, model::size_legend::SizeLegendPart::Title, sink)
        }
        _ => {}
    }
    true
}

/// One decoration of a map frame in its `HitMap<MapConfig>`. Its parts are
/// placed from the document by [`emit_decoration`] on every query, so its
/// hit region, selection box and drag follow what is drawn. It measures
/// with the renderer's own text measure; the `measure` the traits pass is
/// not read.
#[derive(Clone, Debug)]
pub(crate) struct MapDecoration {
    id: DecorationId,
    size: (u32, u32),
    scale: f32,
    /// The automatic data area: the region the data area resolves, moves
    /// and resizes in.
    automatic: RectF,
}

impl MapDecoration {
    /// The element of the decorations' drag policy: the decoration with its
    /// drawn bounds before its offset.
    fn element(&self, config: &MapConfig) -> Option<DecorationElement> {
        let base = match self.id {
            DecorationId::DataArea => self.automatic,
            _ => {
                let drawn = drawn_bounds(|sink| {
                    emit_decoration(config, self.size, self.scale, &self.id, sink);
                });
                // The colour bar's and the size legend's offsets are their
                // own options' (#1041), the others' the decorations'.
                let offset = config.decoration_offset(&self.id);
                drawn?.translated(-offset[0], -offset[1])
            }
        };
        Some(DecorationElement::new(self.id.clone(), base, self.size))
    }
}

impl Selectable<MapConfig> for MapDecoration {
    fn emit(&self, config: &MapConfig, _: &dyn MeasureText, sink: &mut dyn Sink) -> bool {
        emit_decoration(config, self.size, self.scale, &self.id, sink)
    }
    fn as_draggable(&self) -> Option<&dyn Draggable<MapConfig>> {
        Some(self)
    }
    fn as_resizable(&self) -> Option<&dyn Resizable<MapConfig>> {
        (self.id == DecorationId::DataArea).then_some(self)
    }
    /// The map's region sits behind the title, legend and scale bar.
    fn is_background(&self) -> bool {
        self.id == DecorationId::DataArea
    }
    fn element_id(&self) -> String {
        self.id.element_id()
    }
}

impl Draggable<MapConfig> for MapDecoration {
    fn nudge_element(&self) -> DecorationElement {
        DecorationElement::new(self.id.clone(), self.automatic, self.size)
    }
    fn drag_by(
        &self,
        config: &mut MapConfig,
        measure: &dyn MeasureText,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        match self.element(config) {
            Some(element) => model::drag::DragConfig::nudge(config, element, measure, dx, dy),
            None => NudgeResult::Rejected(NudgeReject::OutOfBounds),
        }
    }
    fn snaps(&self, config: &MapConfig) -> bool {
        Draggable::<model::DecorationLayout>::snaps(&self.nudge_element(), &config.decorations)
    }
}

impl Resizable<MapConfig> for MapDecoration {
    fn resize_targets(
        &self,
        handle: ResizeHandle,
    ) -> (Option<DecorationElement>, Option<DecorationElement>) {
        self.nudge_element().resize_targets(handle)
    }
    fn resize_by(
        &self,
        config: &mut MapConfig,
        measure: &dyn MeasureText,
        handle: ResizeHandle,
        dx: f32,
        dy: f32,
    ) -> NudgeResult {
        self.nudge_element()
            .resize_by(&mut config.decorations, measure, handle, dx, dy)
    }
}

/// The decorations of `config` on a canvas of logical `size` at `scale`:
/// their hit map, the frame, and with `raster` the RGBA8 raster of the
/// title, legend, scale bar and the selected decoration's selection box
/// (with `guides`), `None` when it draws nothing.
pub(super) fn layout(
    config: &MapConfig,
    size: (u32, u32),
    scale: f32,
    raster: Option<crate::layout::SnapGuides>,
) -> crate::Result<(HitMap<MapConfig>, Frame, Option<Vec<u8>>)> {
    let f = frame(config, size, scale).ok_or(super::MapError::Size)?;
    let mut map = HitMap::for_state();
    let measure = FrameMeasure { scale };
    let element = |id: DecorationId| MapDecoration {
        id,
        size,
        scale,
        automatic: f.automatic,
    };
    let ids = [
        DecorationId::DataArea,
        DecorationId::ChartTitle,
        DecorationId::ScaleBar,
        DecorationId::Legend,
        DecorationId::ColorBar,
        DecorationId::ColorBarTitle,
        DecorationId::SizeLegend,
        DecorationId::SizeLegendTitle,
    ];
    // Back to front: the data area first, a later element wins where two
    // overlap.
    for id in ids.iter().cloned() {
        let e = element(id);
        if model::select::SelectionGeometry::bounds(&e, config, &measure).is_some() {
            map.register(e);
        }
    }
    let Some(guides) = raster else {
        return Ok((map, f, None));
    };
    let selected = config
        .decorations
        .selected
        .as_ref()
        .and_then(|s| map.find(&s.element_id()))
        .and_then(|id| map.selection_box(id, config, &measure));
    let draws = config.chart_title.as_ref().is_some_and(|t| t.visible)
        || config.legend.is_some()
        || config.scale_bar.is_some()
        || config.colorbar.as_ref().is_some_and(|b| b.visible)
        || config.size_legend_style().is_some()
        || selected.is_some();
    if !draws {
        return Ok((map, f, None));
    }
    let physical = super::prepare::physical_size(size, scale)?;
    let mut canvas = Canvas::new(physical.0, physical.1).ok_or(super::MapError::Size)?;
    {
        let mut sink = CanvasSink::placed(
            None,
            Some(&mut canvas),
            DecoStroker::Precise,
            FontPolicy::Standard,
            [0.0, 0.0],
            scale,
        );
        for id in &ids[1..] {
            emit_decoration(config, size, scale, id, &mut sink);
        }
        sink.finish()
            .map_err(|error| super::MapError::Gpu(error.to_string()))?;
    }
    if let Some(selection) = selected {
        crate::decoration_render::draw_selection_box(
            &mut canvas,
            &selection.with_snap_guides(guides),
            [0.0, 0.0],
            scale,
        );
    }
    Ok((map, f, Some(canvas.into_rgba())))
}

impl super::MapFrame {
    /// The frame's size in logical pixels.
    pub fn logical_size(&self) -> (u32, u32) {
        self.logical
    }

    /// The frame's decorations, the data area, the title, the legend and
    /// the scale bar, on the common `HitMap` / `Selectable` / `Draggable` /
    /// `Resizable` contract with the document as the state. Each element
    /// places its parts from the document it is asked about, so pass the
    /// document this frame was prepared from; a drag edits its
    /// `decorations`. Hit-test through [`Self::decoration_at`].
    pub fn decorations(&self) -> &HitMap<MapConfig> {
        &self.decorations
    }

    /// The topmost decoration at `position` (chart-local logical pixels) of
    /// `config`, the document this frame was prepared from; nothing outside
    /// the canvas. Over the data area away from the title, legend and scale
    /// bar it names the data area: pick the features there with
    /// [`Self::pick`].
    pub fn decoration_at(&self, config: &MapConfig, position: [f32; 2]) -> Option<crate::HitId> {
        let canvas = self.space.panel;
        if position.iter().any(|v| !v.is_finite()) || !canvas.contains(position[0], position[1]) {
            return None;
        }
        self.decorations.hit_test(
            config,
            &crate::CpuTextMeasure::default(),
            position[0],
            position[1],
        )
    }

    /// The hit-map entry of decoration `id`, when the frame draws it.
    pub fn decoration(&self, id: &DecorationId) -> Option<crate::HitId> {
        self.decorations.find(&id.element_id())
    }

    /// Every decoration this frame draws, with its hit-map entry: the data
    /// area, the title, the scale bar and the legend, back to front.
    pub fn decoration_ids(&self) -> impl Iterator<Item = (crate::HitId, DecorationId)> + '_ {
        [
            DecorationId::DataArea,
            DecorationId::ChartTitle,
            DecorationId::ScaleBar,
            DecorationId::Legend,
        ]
        .into_iter()
        .filter_map(|id| Some((self.decoration(&id)?, id)))
    }

    /// The id of decoration `hit`.
    pub fn decoration_id(&self, hit: crate::HitId) -> Option<DecorationId> {
        self.decoration_ids()
            .find(|(h, _)| *h == hit)
            .map(|(_, id)| id)
    }

    /// The drawn bounds of decoration `hit` of `config`.
    pub fn decoration_bounds(&self, config: &MapConfig, hit: crate::HitId) -> Option<RectF> {
        model::select::SelectionGeometry::bounds(
            self.decorations.get(hit)?,
            config,
            &crate::CpuTextMeasure::default(),
        )
    }

    /// Move decoration `hit` of `config` by a pointer delta through the
    /// common `Draggable` policy, writing `config.decorations`; `None` for
    /// an unknown hit. A rejected move leaves the document unchanged. Set
    /// the edited document on the chart and prepare again before drawing
    /// or hit-testing.
    pub fn drag_decoration(
        &self,
        config: &mut MapConfig,
        hit: crate::HitId,
        dx: f32,
        dy: f32,
    ) -> Option<NudgeResult> {
        Some(self.decorations.get(hit)?.as_draggable()?.drag_by(
            config,
            &crate::CpuTextMeasure::default(),
            dx,
            dy,
        ))
    }

    /// [`Self::drag_decoration`] with the move snapped to guides first
    /// (#440), through the common [`crate::HitMap::drag_snapped`]: the
    /// title, legend and scale bar snap their drawn box to the centres of
    /// the canvas and the data area and to the edges and centres of the
    /// other decorations. `snap` keeps the guides of the move for
    /// [`crate::MapChartMut::prepare_with_guides`].
    pub fn drag_decoration_snapped(
        &self,
        config: &mut MapConfig,
        hit: crate::HitId,
        dx: f32,
        dy: f32,
        snap: &mut crate::layout::DragSnap,
    ) -> Option<NudgeResult> {
        let areas = crate::layout::SnapAreas::new(Some(self.space.panel), Some(self.space.plot));
        self.decorations.drag_snapped(
            hit,
            config,
            &crate::CpuTextMeasure::default(),
            None,
            dx,
            dy,
            areas,
            snap,
        )
    }

    /// Move the label of `feature` by a pointer delta in logical pixels
    /// (#699 phase 5): its offset in the label style of every style of its
    /// layer that labels it is written or added, keeping `offsets` sorted
    /// by feature, and removed when the label is back at its anchor (an
    /// entry marks a dragged label). A host finds the label with a pick whose
    /// [`crate::MapPick::label`] is set. The offset stays within the data
    /// area's size each way; the frame keeps the dragged text inside the
    /// data area and places it before the other labels. `None` when no
    /// style of the layer has labels. Set the edited document on the chart
    /// and prepare again before drawing or picking.
    pub fn drag_label(
        &self,
        config: &mut MapConfig,
        feature: model::map::MapFeature,
        dx: f32,
        dy: f32,
    ) -> Option<NudgeResult> {
        if !(dx.is_finite() && dy.is_finite()) {
            return Some(NudgeResult::Rejected(NudgeReject::OutOfBounds));
        }
        let area = self.space.plot;
        let mut found = false;
        for style in &mut config.layers {
            if style.layer != feature.layer {
                continue;
            }
            let Some(label) = style.label.as_mut() else {
                continue;
            };
            found = true;
            let [x, y] = label.offset(feature.feature);
            let moved = model::map::MapLabelOffset {
                feature: feature.feature,
                dx: (x + dx).clamp(-area.width, area.width),
                dy: (y + dy).clamp(-area.height, area.height),
            };
            // An entry marks a dragged label, which places first: a label
            // dragged back to its anchor has none.
            let home = moved.dx == 0.0 && moved.dy == 0.0;
            match label
                .offsets
                .binary_search_by_key(&feature.feature, |o| o.feature)
            {
                Ok(i) if home => {
                    label.offsets.remove(i);
                }
                Ok(i) => label.offsets[i] = moved,
                Err(_) if home => {}
                Err(i) => label.offsets.insert(i, moved),
            }
        }
        found.then_some(NudgeResult::Moved)
    }

    /// The resize handle of decoration `hit` (the data area) at `position`.
    pub fn decoration_resize_handle(
        &self,
        config: &MapConfig,
        hit: crate::HitId,
        position: [f32; 2],
    ) -> Option<ResizeHandle> {
        self.decorations
            .get(hit)?
            .as_resizable()?
            .hit_resize_handle(
                config,
                &crate::CpuTextMeasure::default(),
                position[0],
                position[1],
            )
    }

    /// Resize decoration `hit` (the data area) of `config` by dragging
    /// `handle`; both edges move or neither does.
    pub fn resize_decoration(
        &self,
        config: &mut MapConfig,
        hit: crate::HitId,
        handle: ResizeHandle,
        dx: f32,
        dy: f32,
    ) -> Option<NudgeResult> {
        Some(self.decorations.get(hit)?.as_resizable()?.resize_by(
            config,
            &crate::CpuTextMeasure::default(),
            handle,
            dx,
            dy,
        ))
    }

    /// The selection box of decoration `hit` of `config`, inside the
    /// canvas.
    pub fn decoration_selection_box(
        &self,
        config: &MapConfig,
        hit: crate::HitId,
    ) -> Option<crate::SelectionBox> {
        self.decorations
            .selection_box(hit, config, &crate::CpuTextMeasure::default())
            .map(|b| b.clipped_to(self.space.panel))
    }

    /// The anchor space of this frame for the annotation layer, in logical
    /// pixels: the canvas and the data area, without value axes (ratio
    /// anchors only until the map's coordinate axes, phase 4 of #699).
    pub fn annotation_space(&self) -> model::annotation::PixelSpace {
        self.space
    }
}
