//! Radial charts on the page (#722): the radial (pie, donut, detail ring)
//! DataLess chart, drawn by the page's one renderer into its own canvas
//! surface, as `FiggyBoundedChart` drew it on a renderer of its own before.
//! Its calls take the chart's id first and are named `radial…`
//! (`radialGetDocument`, `radialOnMove`, …); the JS page's `radial(id)`
//! object takes the former names. A categorical bar chart, a box plot and
//! a radar chart are Cartesian or polar charts: their documents open
//! through the chart calls `setCategoricalDocument`, `setBoxplotDocument`
//! and `setRadarDocument`, and their family names are errors naming those
//! calls.
//!
//! A GPU pick (hover, pick, press, hit test) is a step (`FiggyRadialHit`):
//! begun on the page, awaited without it, then applied by the page.

use super::*;
use crate::web::convert::{from_js_strict, js_err, json_text, to_js, web_error};
use renderer::{
    AnnotationLayer, BoundedAnnotationFrame, DecorationId, LayerHit, LayerRef, RadialChart,
    RadialChartId, RadialExportBackground, RadialFrame, RadialPickTicket, RadialTarget, Renderer,
};
use serde_json::json;
use std::sync::Arc;

/// The families `addRadialChart` opens (#315).
const SUPPORTED_FAMILIES: &[&str] = &["radial"];

/// The radial document of `family`. The three former bounded families name
/// the `FiggyChart` method that opens their documents.
fn parse_chart(family: &str, value: &str) -> Result<RadialChart, JsValue> {
    match family {
        "radial" => {
            let mut chart: RadialChart = serde_json::from_str(value).map_err(js_err)?;
            // A slice without its drawn text gets the one its label format
            // writes, and a generated text (`text_generated`) is written
            // again from the document's values and format (#313); a text
            // the host wrote is drawn as it is.
            chart.regenerate_labels();
            crate::fill_annotation_ids(&mut chart.annotations.items);
            Ok(chart)
        }
        "categorical" => Err(web_error(
            "wrong_family",
            "categorical bar charts are Cartesian charts: open the document with the chart call setCategoricalDocument",
        )),
        "boxplot" => Err(web_error(
            "wrong_family",
            "box plots are Cartesian charts: open the document with the chart call setBoxplotDocument",
        )),
        "radar" => Err(web_error(
            "wrong_family",
            "radar charts are polar charts: open the document with the chart call setRadarDocument",
        )),
        _ => Err(web_error(
            "wrong_family",
            "unknown chart family: addRadialChart opens \"radial\" documents",
        )),
    }
}
/// Validate a radial document for a logical canvas of `size`.
fn validate(chart: &RadialChart, size: (u32, u32)) -> Result<(), JsValue> {
    if size.0 == 0 || size.1 == 0 {
        return Err(web_error(
            "invalid_chart_area",
            "radial chart canvas must be at least 1x1 pixels",
        ));
    }
    chart.validate().map_err(|error| js_err(error.into_kind()))
}
/// What an export draws under the chart (#313): `"document"`,
/// `"transparent"` or a colour object `{ r, g, b, a }` with components
/// `0..=1`. Anything else is an `Error` with `code` `"export_background"`.
fn export_background(value: &JsValue) -> Result<RadialExportBackground, JsValue> {
    match value.as_string().as_deref() {
        Some("document") => return Ok(RadialExportBackground::Document),
        Some("transparent") => return Ok(RadialExportBackground::Transparent),
        _ => {}
    }
    let refused = |reason: &str| {
        crate::web::convert::coded_error(
            &format!(
                "the export background is not \"document\", \"transparent\" or a colour \
                 {{ r, g, b, a }} with components 0 to 1: {reason}"
            ),
            "export_background",
            [],
        )
    };
    let text = json_text(value, "background").map_err(|_| refused("not a colour object"))?;
    let color: renderer::Color =
        crate::read_strict(&text, "background").map_err(|error| refused(&error))?;
    if ![color.r, color.g, color.b, color.a]
        .iter()
        .all(|c| (0.0..=1.0).contains(c))
    {
        return Err(refused("a component is outside 0 to 1"));
    }
    Ok(RadialExportBackground::Color(color))
}

/// A radial chart's own state on the page: its renderer chart and the
/// frames last prepared for it, and the host's gesture state. The document
/// lives in the renderer; nothing here copies it.
pub(crate) struct RadialState {
    radial: RadialChartId,
    frame: Arc<RadialFrame>,
    annotations: Arc<BoundedAnnotationFrame>,
    /// The document's logical size.
    size: (u32, u32),
    /// The snap state of the pointer gesture in progress (#440, #465), kept
    /// from `onPress` to `onRelease`; off outside a gesture, so a
    /// `dragDecoration` call outside one moves by the pointer delta.
    drag_snap: renderer::layout::DragSnap,
    /// Whether the snap modifier (Alt / Option) is held
    /// (`setSnapModifier`).
    snap_modifier: bool,
    /// Whether a pointer gesture is in progress (`onPress`).
    dragging: bool,
    /// What the gesture in progress moves (#499): the decoration or
    /// annotation id `onPress` selected and the resize handle it pressed,
    /// if any. Host gesture state, never the document.
    press: Option<(String, Option<String>)>,
}

/// A radial chart's calls run on this: the page's renderer, lent to the
/// call, and the chart's surface and state. It lives for one call.
pub(crate) struct RadialCtx<'a> {
    renderer: &'a mut WindowedRenderer<'static>,
    surface: &'a mut CanvasSurface,
    s: &'a mut RadialState,
}

/// The renderer chart a removed radial chart leaves: removed with it.
pub(super) fn remove_radial_state(
    renderer: &mut WindowedRenderer<'static>,
    state: RadialState,
) -> Result<(), JsValue> {
    renderer
        .radial_chart(state.radial)
        .and_then(|chart| chart.remove())
        .map_err(js_err)
}

/// What a radial pick step answers once its GPU picks are read back.
enum HitKind {
    /// The slice under the point, for `hover` and `pick`, keeping the slice
    /// hovered when the step began while the pointer is in its unlifted
    /// footprint (hover hysteresis).
    Slice { hovered: Option<RadialTarget> },
    /// The decoration under the point (`hitTest`): `found`, unless it is
    /// the plot area (`data_area`) and data is drawn there.
    Decoration {
        found: Option<String>,
        data_area: bool,
    },
    /// A press (`onPress`): the selection's resize handle under the point,
    /// or else the decoration `hitTest` finds.
    Press {
        handle: Option<(String, String)>,
        found: Option<String>,
        data_area: bool,
    },
}

/// A radial chart's GPU pick between its steps (#722): begun by the page
/// (`_radialHit`, `_radialDecorationAt`, `_radialBeginPress`), awaited by
/// `wait()`, which borrows only this step, and applied by the page
/// (`radialHover`, `radialPick`, `radialPress`), or read (`decoration()`).
/// A slice it read back is checked against the document when it is
/// applied: an edit in between that removed it refuses the apply.
#[wasm_bindgen]
pub struct FiggyRadialHit {
    kind: HitKind,
    /// The picks at the point and at rest, until `wait()` reads them.
    tickets: Option<(RadialPickTicket, RadialPickTicket)>,
    /// What they read: the slice at the point and the slice at rest.
    picked: (Option<RadialTarget>, Option<RadialTarget>),
}

impl FiggyRadialHit {
    fn new(kind: HitKind, tickets: Option<(RadialPickTicket, RadialPickTicket)>) -> Self {
        Self {
            kind,
            tickets,
            picked: (None, None),
        }
    }

    /// The slice under the point (`radial_at` before #722).
    fn slice(&self) -> Option<RadialTarget> {
        let hovered = match self.kind {
            HitKind::Slice { hovered } => hovered,
            _ => None,
        };
        self.picked
            .0
            .or(self.picked.1.filter(|t| Some(*t) == hovered))
    }

    /// Whether data is drawn under the point.
    fn has_data(&self) -> bool {
        self.picked.0.is_some() || self.picked.1.is_some()
    }

    /// The decoration a decoration or press probe found.
    fn found(&self) -> Option<String> {
        match &self.kind {
            HitKind::Decoration { found, data_area }
            | HitKind::Press {
                found, data_area, ..
            } => found.clone().filter(|_| !(*data_area && self.has_data())),
            HitKind::Slice { .. } => None,
        }
    }
}

#[wasm_bindgen]
impl FiggyRadialHit {
    /// Read the step's GPU picks back. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        if let Some((at, rest)) = self.tickets.take() {
            let at = at.resolve().await.map_err(js_err)?;
            let rest = rest.resolve().await.map_err(js_err)?;
            self.picked = (at, rest);
        }
        Ok(())
    }

    /// The decoration a `_radialDecorationAt` step found, as its stable id,
    /// or `undefined` (#499: what `hitTest` resolves to).
    pub fn decoration(&self) -> Option<String> {
        self.found()
    }
}

#[wasm_bindgen]
impl FiggyPage {
    /// The chart families `addRadialChart` opens, as an array of strings
    /// (#315): `["radial"]`. The categorical, box plot and radar families
    /// are chart documents (`setCategoricalDocument`, `setBoxplotDocument`,
    /// `setRadarDocument`); passing one of them is an error naming that
    /// call.
    #[wasm_bindgen(js_name = radialFamilies, unchecked_return_type = "string[]")]
    pub fn radial_families() -> js_sys::Array {
        crate::web::convert::js_names(SUPPORTED_FAMILIES)
    }

    /// Add a radial chart drawn into `canvas` under `id`: `document` is the
    /// radial document object (`getDocument`'s shape) and `width` x
    /// `height` its logical size. It draws through the page's renderer at
    /// its sample count. An id already on the page is refused. Without the
    /// radial pipelines compiled (the `"radial"` prewarm, which the JS
    /// page's `addRadialChart` runs first) they are created here.
    #[wasm_bindgen(js_name = addRadialChart)]
    pub fn add_radial_chart(
        &mut self,
        id: String,
        canvas: HtmlCanvasElement,
        family: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyRadialDocument")] document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        if self.charts.iter().any(|chart| chart.id == id) {
            return Err(web_error(
                "duplicate_id",
                format!("chart '{id}' is already on this page"),
            ));
        }
        let chart = parse_chart(family, &json_text(&document, "document")?)?;
        validate(&chart, (width, height))?;
        let pixels = (canvas.width().max(1), canvas.height().max(1));
        let surface = CanvasSurface::new(&self.renderer, canvas, pixels).map_err(js_err)?;
        let radial = self.renderer.register_radial_chart(chart).map_err(js_err)?;
        let scale = surface_scale(surface.size(), (width, height));
        let prepared = prepare(
            &mut self.renderer,
            radial,
            (width, height),
            scale,
            renderer::layout::SnapGuides::NONE,
        );
        let (frame, annotations) = match prepared {
            Ok(frames) => frames,
            Err(error) => {
                if let Ok(chart) = self.renderer.radial_chart(radial) {
                    chart.remove().map_err(js_err)?;
                }
                return Err(error);
            }
        };
        let state = RadialState {
            radial,
            frame,
            annotations,
            size: (width, height),
            drag_snap: renderer::layout::DragSnap::off(),
            snap_modifier: false,
            dragging: false,
            press: None,
        };
        self.charts.push(PageChart {
            id: id.clone(),
            surface,
            kind: PageKind::Radial(state),
        });
        self.radial(&id)?.frame()
    }

    /// Configure radial chart `chart`'s surface at `width x height`
    /// physical pixels; the next frame draws at the new surface scale.
    #[wasm_bindgen(js_name = radialResize)]
    pub fn radial_resize(&mut self, chart: &str, width: u32, height: u32) -> Result<(), JsValue> {
        let ctx = self.radial(chart)?;
        ctx.surface
            .resize(ctx.renderer, width, height)
            .map_err(js_err)
    }

    /// Prepare and draw radial chart `chart`'s frame into its canvas.
    #[wasm_bindgen(js_name = radialFrame)]
    pub fn radial_frame(&mut self, chart: &str) -> Result<(), JsValue> {
        self.radial(chart)?.frame()
    }

    /// Begin the pick of the slice under a physical canvas point of radial
    /// chart `chart`, for `radialHover` and `radialPick`.
    #[wasm_bindgen(js_name = _radialHit)]
    pub fn radial_hit(&mut self, chart: &str, x: f32, y: f32) -> Result<FiggyRadialHit, JsValue> {
        let ctx = self.radial(chart)?;
        let point = ctx.document_point(x, y);
        let hovered = ctx.chart()?.interaction.hovered;
        Ok(FiggyRadialHit::new(
            HitKind::Slice { hovered },
            Some(ctx.tickets(point)?),
        ))
    }

    /// Begin finding the decoration under a physical canvas point
    /// (`hitTest`): the step's `decoration()` answers once it is awaited.
    #[wasm_bindgen(js_name = _radialDecorationAt)]
    pub fn radial_decoration_at(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
    ) -> Result<FiggyRadialHit, JsValue> {
        let ctx = self.radial(chart)?;
        let point = ctx.document_point(x, y);
        let (found, data_area) = ctx.decoration_probe(point)?;
        let tickets = if data_area {
            Some(ctx.tickets(point)?)
        } else {
            None
        };
        Ok(FiggyRadialHit::new(
            HitKind::Decoration { found, data_area },
            tickets,
        ))
    }

    /// Begin a pointer press at a physical canvas point; `radialPress`
    /// applies it once it is awaited.
    #[wasm_bindgen(js_name = _radialBeginPress)]
    pub fn radial_begin_press(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
    ) -> Result<FiggyRadialHit, JsValue> {
        let ctx = self.radial(chart)?;
        let point = ctx.document_point(x, y);
        ctx.s.press = None;
        if let Some(selected) = ctx.selected_target()
            && let Some(handle) = ctx.handle_at(&selected, point)
        {
            return Ok(FiggyRadialHit::new(
                HitKind::Press {
                    handle: Some((selected, handle)),
                    found: None,
                    data_area: false,
                },
                None,
            ));
        }
        let (found, data_area) = ctx.decoration_probe(point)?;
        let tickets = if data_area {
            Some(ctx.tickets(point)?)
        } else {
            None
        };
        Ok(FiggyRadialHit::new(
            HitKind::Press {
                handle: None,
                found,
                data_area,
            },
            tickets,
        ))
    }

    /// Pointer press (#499, as the chart's `onPress`), applied from its
    /// awaited step: starts a gesture. A resize handle of the selected
    /// decoration or annotation wins, then the decoration or annotation
    /// `hitTest` finds is selected; `onMove` drags what was pressed until
    /// `onRelease`. While the gesture lasts, moves snap to the canvas and
    /// plot centres and to the other decorations (or annotations) within 6
    /// px, and `frame` draws the guides with the selection box (#440,
    /// #465); handle drags do not snap. A press on nothing clears the
    /// decoration selection. Returns whether something is selected.
    #[wasm_bindgen(js_name = radialPress)]
    pub fn radial_press(&mut self, chart: &str, hit: FiggyRadialHit) -> Result<bool, JsValue> {
        let mut ctx = self.radial(chart)?;
        if let HitKind::Press {
            handle: Some((selected, handle)),
            ..
        } = &hit.kind
        {
            ctx.begin_gesture();
            ctx.s.press = Some((selected.clone(), Some(handle.clone())));
            return Ok(true);
        }
        match hit.found() {
            Some(id) => {
                ctx.select_decoration(Some(id.clone()))?;
                ctx.begin_gesture();
                ctx.s.press = Some((id, None));
                Ok(true)
            }
            None => {
                ctx.edit(|chart| chart.decorations.selected = None)?;
                ctx.s.drag_snap.release();
                Ok(false)
            }
        }
    }

    /// Select the slice an awaited `_radialHit` step found (or, with
    /// `toggle`, toggle it off) and return the selection: the slice, or
    /// `null`. The decoration selection is cleared.
    #[wasm_bindgen(js_name = radialPick, unchecked_return_type = "FiggyRadialTarget | null")]
    pub fn radial_pick(
        &mut self,
        chart: &str,
        hit: FiggyRadialHit,
        toggle: bool,
    ) -> Result<JsValue, JsValue> {
        let mut ctx = self.radial(chart)?;
        ctx.edit(|chart| chart.decorations.selected = None)?;
        let hit = hit.slice();
        let selected = ctx.edit(|chart| {
            let interaction = &mut chart.interaction;
            interaction.selected = if toggle && hit == interaction.selected {
                None
            } else {
                hit
            };
            interaction.selected
        })?;
        to_js(&json!(selected))
    }

    /// Hover the slice an awaited `_radialHit` step found (`undefined`: the
    /// pointer left the chart) and advance the hover animation by `dt`
    /// seconds; returns whether the chart changed.
    #[wasm_bindgen(js_name = radialHover)]
    pub fn radial_hover(
        &mut self,
        chart: &str,
        hit: Option<FiggyRadialHit>,
        dt: f32,
    ) -> Result<bool, JsValue> {
        let hit = hit.and_then(|hit| hit.slice());
        self.radial(chart)?
            .edit(|chart| chart.interaction.animate_hover(hit, dt.min(0.1), 0.16))
    }

    /// Begin radial chart `chart`'s PNG export at `scale ×` its logical
    /// size over `background` (#313): `"document"` (the chart's own, as
    /// `exportPng` draws it), `"transparent"` (no background: only the
    /// slices, labels and annotations) or a colour object `{ r, g, b, a }`
    /// (components `0..=1`). The override is the export's alone. Any other
    /// value throws `code` `"export_background"` before anything is drawn.
    /// The JS page's `radial(id).exportPngWithBackground` runs the steps.
    #[wasm_bindgen(js_name = _beginRadialExportPng)]
    pub fn begin_radial_export_png(
        &mut self,
        chart: &str,
        scale: f32,
        #[wasm_bindgen(unchecked_param_type = "\"document\" | \"transparent\" | FiggyColor")]
        background: JsValue,
    ) -> Result<FiggyExportStep, JsValue> {
        let background = export_background(&background)?;
        self.radial(chart)?.begin_export(
            ExportFormat::Png,
            scale,
            background,
            renderer::VectorData::Image,
            renderer::VectorText::Outlines,
            None,
        )
    }
}

impl FiggyPage {
    /// Radial chart `id`, with the renderer lent to its call.
    pub(super) fn radial(&mut self, id: &str) -> Result<RadialCtx<'_>, JsValue> {
        let entry = self
            .charts
            .iter_mut()
            .find(|chart| chart.id == id)
            .ok_or_else(|| web_error("unknown_chart", format!("no chart '{id}' on this page")))?;
        match &mut entry.kind {
            PageKind::Radial(state) => Ok(RadialCtx {
                renderer: &mut self.renderer,
                surface: &mut entry.surface,
                s: state,
            }),
            _ => Err(web_error(
                "wrong_kind",
                format!("chart '{id}' is not a radial chart"),
            )),
        }
    }
}

impl RadialCtx<'_> {
    /// Prepare the frame and its annotation layer for the stored document
    /// and draw them into the chart's canvas.
    fn frame(&mut self) -> Result<(), JsValue> {
        let scale = self.surface_scale();
        let (frame, annotations) = prepare(
            self.renderer,
            self.s.radial,
            self.s.size,
            scale,
            self.s.drag_snap.guides(),
        )?;
        self.s.frame = frame;
        self.s.annotations = annotations;
        let (frame, annotations) = (&self.s.frame, &self.s.annotations);
        // Fixed order: the frame paints its own background, then every
        // annotation and the annotation selection box above all
        // decorations.
        self.surface
            .paint(self.renderer, Color::WHITE, |pass| {
                frame.draw(pass);
                annotations.draw_overlay(pass);
                Ok(())
            })
            .map_err(js_err)?;
        self.renderer.end_gpu_frame();
        Ok(())
    }

    /// The radial chart's picks at a logical `point` and at rest there.
    fn tickets(&self, point: [f32; 2]) -> Result<(RadialPickTicket, RadialPickTicket), JsValue> {
        Ok((
            self.s.frame.pick(point).map_err(js_err)?,
            self.s.frame.pick_at_rest(point).map_err(js_err)?,
        ))
    }

    /// The topmost decoration at a logical `point`, as its id, and whether
    /// it is the plot area, which answers only where no data is drawn
    /// unless it is selected: the step then reads the GPU pick.
    fn decoration_probe(&self, point: [f32; 2]) -> Result<(Option<String>, bool), JsValue> {
        let (f, c) = (&self.s.frame, self.chart()?);
        let hit = self
            .s
            .annotations
            .route_active_layer(c.active_layer(), point, || f.decoration_at(c, point));
        let id = match hit {
            Some(LayerHit::Annotation { index, .. }) => {
                return Ok((Some(DecorationId::Annotation(index).element_id()), false));
            }
            Some(LayerHit::Element(id)) => id,
            // A radial chart has no size legend (#798).
            Some(LayerHit::SizeLegend(_)) | None => return Ok((None, false)),
        };
        let Some(key) = f.decoration_id(c, id) else {
            return Ok((None, false));
        };
        let data_area =
            key == DecorationId::DataArea && c.decorations.selected != Some(key.clone());
        Ok((Some(key.element_id()), data_area))
    }

    /// Begin the chart's export as `format` at `scale ×` its logical size,
    /// its slices written as `vector_data` (#792) and its text as `text`
    /// (#793) in SVG and PDF, on `paper` (#904).
    fn begin_export(
        &mut self,
        format: ExportFormat,
        scale: f32,
        background: RadialExportBackground,
        vector_data: renderer::VectorData,
        text: renderer::VectorText,
        paper: Option<renderer::PaperSize>,
    ) -> Result<FiggyExportStep, JsValue> {
        let mut options = renderer::ExportOptions::document(scale)
            .with_vector_data(vector_data)
            .with_text(text);
        options.paper = paper;
        let size = self.s.size;
        let mut chart = self.renderer.radial_chart(self.s.radial).map_err(js_err)?;
        let state = match format {
            ExportFormat::Png => chart
                .begin_export_rgba(size, options, background)
                .map(ExportState::from_raster),
            ExportFormat::Svg => chart
                .begin_export_svg(size, options)
                .map(ExportState::from_vector),
            ExportFormat::Pdf => chart
                .begin_export_pdf(size, options)
                .map(ExportState::from_vector),
        }
        .map_err(js_err)?;
        Ok(FiggyExportStep::new(state).on_radial(self.s.radial))
    }

    /// [`Self::begin_export`] over the document's own background: what
    /// the page's `_beginExport` (slices as an image) and
    /// `_beginExportMarks` (slices as paths) begin for a radial chart.
    pub(super) fn begin_document_export(
        &mut self,
        format: ExportFormat,
        scale: f32,
        vector_data: renderer::VectorData,
        text: renderer::VectorText,
        paper: Option<renderer::PaperSize>,
    ) -> Result<FiggyExportStep, JsValue> {
        self.begin_export(
            format,
            scale,
            RadialExportBackground::Document,
            vector_data,
            text,
            paper,
        )
    }
}

impl RadialCtx<'_> {
    /// The radial document as an object (`FiggyRadialDocument`, #499).
    pub(crate) fn get_document(&self) -> Result<JsValue, JsValue> {
        to_js(self.chart()?)
    }

    /// [`Self::get_document`] as JSON text, the saved form
    /// `setDocumentJson` and `create` (after `JSON.parse`) read back.
    pub(crate) fn get_document_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.chart()?).map_err(js_err)
    }

    /// Replace the document with `document` (an object) at logical size
    /// `width` x `height`: validated and prepared before the SSOT changes,
    /// so the old chart stays on failure.
    pub(crate) fn set_document(
        &mut self,
        document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.set_document_text(&json_text(&document, "document")?, width, height)
    }

    /// [`Self::set_document`] from JSON text, the form `getDocumentJson`
    /// writes.
    pub(crate) fn set_document_json(
        &mut self,
        text: &str,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.set_document_text(text, width, height)
    }

    /// Renderer-measured bounds and resize handles of every decoration:
    /// `[{ id, rect, handles }]`, rects `[x, y, width, height]` in physical
    /// canvas pixels, as `FiggyChart.decorationBounds` reports them (#499).
    pub(crate) fn decorations(&self) -> Result<JsValue, JsValue> {
        let k = self.surface_scale();
        let px = |r: renderer::layout::RectF| vec![r.x * k, r.y * k, r.width * k, r.height * k];
        let entry = |id: &DecorationId, b: renderer::SelectionBox| {
            json!({
                "id": id.element_id(),
                "rect": px(b.rect()),
                "handles": b.handles().iter().map(|r| px(*r)).collect::<Vec<_>>(),
            })
        };
        let (f, c) = (&self.s.frame, self.chart()?);
        let values = f
            .decoration_ids(c)
            .filter_map(|(hit, id)| Some(entry(&id, f.decoration_selection_box(c, hit)?)))
            .collect::<Vec<_>>();
        to_js(&values)
    }

    /// Where the chart is drawn (#832): the main circle and every drawn
    /// slice label's bounds, in physical canvas pixels like
    /// [`Self::decorations`], from the renderer's own layout
    /// (`RadialChartRef::layout`).
    pub(crate) fn layout(&self) -> Result<JsValue, JsValue> {
        let k = self.surface_scale();
        let l = self
            .renderer
            .radial_chart_ref(self.s.radial)
            .and_then(|radial| radial.layout(self.s.size))
            .map_err(js_err)?;
        let labels = l
            .labels
            .iter()
            .map(|(t, r)| {
                json!({
                    "group": t.group,
                    "index": t.index,
                    "rect": [r.x * k, r.y * k, r.width * k, r.height * k],
                })
            })
            .collect::<Vec<_>>();
        to_js(&json!({
            "center": [l.center[0] * k, l.center[1] * k],
            "inner_radius": l.inner_radius * k,
            "outer_radius": l.outer_radius * k,
            "labels": labels,
        }))
    }

    /// Select a decoration by the id `hitTest` reported, or none.
    /// An `"annotation_<n>"` id selects that drawn annotation
    /// (`decorations.selected = Annotation(n)`).
    pub(crate) fn select_decoration(&mut self, target: Option<String>) -> Result<(), JsValue> {
        let selected = match target {
            Some(name) => Some(
                self.drawn_annotation(&name)
                    .map(DecorationId::Annotation)
                    .or_else(|| {
                        self.s
                            .frame
                            .decoration_ids(self.chart().ok()?)
                            .find(|(_, id)| id.element_id() == name)
                            .map(|(_, id)| id)
                    })
                    .ok_or_else(|| web_error("not_found", "unknown decoration"))?,
            ),
            None => None,
        };
        self.clear_selection()?;
        self.edit(|chart| chart.decorations.selected = selected)
    }

    /// Put the decoration `id` (an id [`Self::decorations`] lists, such as
    /// `"chart_title"` or `"radial_label_0_1"`) back where the layout places
    /// it (#313): its stored offset is removed, and for `"data_area"` the
    /// explicit plot region too (`DecorationLayout::reset`). Not a drag by
    /// the negative offset: nothing is left stored. Returns whether the
    /// document changed. An unknown id, and an annotation (which has a
    /// position of its own, not an offset), throw.
    pub(crate) fn reset_decoration_position(&mut self, id: &str) -> Result<bool, JsValue> {
        if self.drawn_annotation(id).is_some() {
            return Err(web_error(
                "wrong_kind",
                "an annotation has no decoration offset: move it with dragAnnotation",
            ));
        }
        let key = self
            .s
            .frame
            .decoration_ids(self.chart()?)
            .find(|(_, key)| key.element_id() == id)
            .map(|(_, key)| key)
            .ok_or_else(|| web_error("not_found", "unknown decoration"))?;
        let mut next = self.chart()?.clone();
        next.decorations.reset(&key);
        if &next == self.chart()? {
            return Ok(false);
        }
        self.adopt(next)?;
        Ok(true)
    }

    /// Rewrite the automatic slice labels from the document's values and
    /// label format (#313): each generated text (`text_generated`) and each
    /// missing one, as `RadialChart::regenerate_labels` writes them; a text
    /// the host wrote stays. With `rewrite_user_text`, every text is
    /// rewritten, the host's included (`RadialChart::format_labels`).
    /// `setDocument` already regenerates the generated texts of the
    /// document it is given; this is the call for an explicit rewrite.
    pub(crate) fn regenerate_labels(&mut self, rewrite_user_text: bool) -> Result<(), JsValue> {
        let mut next = self.chart()?.clone();
        if rewrite_user_text {
            next.format_labels();
        } else {
            next.regenerate_labels();
        }
        self.adopt(next)
    }

    /// The compass name of decoration (or annotation) `target`'s resize
    /// handle under a point, or `undefined`. `x`, `y` are physical canvas
    /// pixels.
    pub(crate) fn resize_handle(&self, target: &str, x: f32, y: f32) -> Option<String> {
        self.handle_at(target, self.document_point(x, y))
    }

    /// Move decoration (or annotation) `target`, or its resize `handle`, by
    /// a pointer delta in physical canvas pixels; returns whether the
    /// document changed. Inside a pointer gesture (`onPress` ..
    /// `onRelease`) a move snaps to guides; outside one it is the delta.
    pub(crate) fn drag_decoration(
        &mut self,
        target: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        let [dx, dy] = self.document_delta(dx, dy);
        self.drag_target(target, dx, dy, handle)
    }

    /// Pointer move by a physical canvas delta (#499, as `FiggyChart.onMove`):
    /// drags or resizes what `onPress` pressed. A move without a press, or
    /// one the element refuses, changes nothing.
    pub(crate) fn on_move(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        let Some((target, handle)) = self.s.press.clone() else {
            return Ok(());
        };
        let [dx, dy] = self.document_delta(dx, dy);
        self.drag_target(&target, dx, dy, handle)?;
        Ok(())
    }

    /// Pointer release (#499, as `FiggyChart.onRelease`): ends the gesture;
    /// the guides go and the next `frame` draws without them.
    pub(crate) fn on_release(&mut self) -> Result<(), JsValue> {
        self.s.press = None;
        self.s.dragging = false;
        self.s.drag_snap = renderer::layout::DragSnap::off();
        Ok(())
    }

    /// Hold or release the snap modifier (Alt / Option, #440): while it is
    /// held, a drag follows the pointer exactly and shows no guide;
    /// released, the gesture in progress snaps again. A host calls it from
    /// its key or pointer events (`event.altKey`).
    ///
    /// JS: `chart.setSnapModifier(event.altKey);`
    pub(crate) fn set_snap_modifier(&mut self, held: bool) -> Result<(), JsValue> {
        if self.s.snap_modifier == held {
            return Ok(());
        }
        self.s.snap_modifier = held;
        // Only a gesture in progress snaps again: outside one the state
        // stays off.
        self.s.drag_snap.set_enabled(!held && self.s.dragging);
        Ok(())
    }

    /// Apply the radial member of the theme family `name` (#291, #295:
    /// `gallery`, `cool-slate`, `midnight`, `warm-paper`, `dashboard` or
    /// `dashboard-dark`, as
    /// [`Self::theme_names`] lists them): the background, label look, material, view,
    /// slice shape and outline, the palette on the top-level slices and the
    /// theme's tint on the slices below them. Values, labels, the slice
    /// structure and the kind stay. A name that is not a family changes
    /// nothing and throws `code` `"theme_unknown_name"` with the family
    /// `names`.
    pub(crate) fn apply_theme(&mut self, name: &str) -> Result<(), JsValue> {
        let mut next = self.chart()?.clone();
        next.apply_theme(name)
            .map_err(crate::web::convert::theme_error)?;
        self.adopt(next)
    }

    /// [`Self::apply_theme`] with the palette preset `cycle` on the
    /// top-level slices instead of the family's colours (#357). Refused,
    /// changing nothing, as [`Self::apply_theme`] refuses the name.
    pub(crate) fn apply_theme_with_palette(
        &mut self,
        name: &str,
        cycle: crate::web::convert::ColorCycle,
    ) -> Result<(), JsValue> {
        let family =
            renderer::theme::ThemeFamily::parse(name).map_err(crate::web::convert::theme_error)?;
        let mut next = self.chart()?.clone();
        family
            .radial()
            .with_palette(cycle.resolve()?)
            .apply(&mut next);
        self.adopt(next)
    }

    /// The theme names (#291, #295), as an array of strings: the four
    /// families.
    pub(crate) fn theme_names(&self) -> js_sys::Array {
        crate::web::convert::js_names(renderer::theme::ThemeFamily::NAMES)
    }

    /// Set the layer that receives pointer interaction: `"Base"` or
    /// `"Annotations"` (the radial chart has no overlays, so an
    /// `{ "Overlay": n }` is stored as `"Base"`). A change clears the
    /// decoration selection (`decorations.selected`, an annotation
    /// included); the data selection is kept. Returns the stored layer.
    /// Drawn pixels never depend on it.
    pub(crate) fn set_active_layer(&mut self, layer: JsValue) -> Result<JsValue, JsValue> {
        let layer: LayerRef =
            serde_json::from_str(&crate::web::convert::value_text(&layer, "layer")?)
                .map_err(js_err)?;
        let mut next = self.chart()?.clone();
        let stored = next.set_active_layer(layer);
        if &next != self.chart()? {
            self.adopt(next)?;
        }
        to_js(&stored)
    }

    /// The layer that receives pointer interaction.
    pub(crate) fn active_layer(&self) -> Result<JsValue, JsValue> {
        to_js(&self.chart()?.active_layer())
    }

    // Annotation layer, addressed by id (#499) as on `FiggyChart`.
    // Coordinates are physical canvas pixels like the pointer methods; the
    // layer's items live in the document.

    /// The drawn annotations: `index`, `id`, `element`, `kind`, the
    /// selection box `rect` and `handles` in physical canvas pixels, and
    /// `selected`. Skipped items are listed by `annotationWarnings` instead.
    pub(crate) fn annotations(&self) -> Result<JsValue, JsValue> {
        let k = self.surface_scale();
        let px = |r: renderer::layout::RectF| vec![r.x * k, r.y * k, r.width * k, r.height * k];
        let map = self.s.annotations.annotations();
        let items = &self.chart()?.annotations.items;
        let selected = AnnotationLayer::selected_index(self.chart()?.decorations.selected.as_ref());
        let values = map
            .entries()
            .filter_map(|(id, e)| {
                let item = items.get(e.index)?;
                let b = map.selection_box(id)?;
                Some(json!({
                    "index": e.index,
                    "id": item.id,
                    "element": e.id().element_id(),
                    "kind": crate::annotation_kind_name(&item.kind),
                    "rect": px(b.rect()),
                    "handles": b.handles().iter().map(|r| px(*r)).collect::<Vec<_>>(),
                    "selected": selected == Some(e.index),
                }))
            })
            .collect::<Vec<_>>();
        to_js(&values)
    }

    /// The id of the topmost drawn annotation under a point, or
    /// `undefined`; `""` for an item without an id, as
    /// `FiggyChart.hitAnnotation` reports it.
    pub(crate) fn hit_annotation(&self, x: f32, y: f32) -> Option<String> {
        let map = self.s.annotations.annotations();
        let id = map.hit_test(self.document_point(x, y))?;
        let index = map.element(id)?.index;
        self.chart()
            .ok()?
            .annotations
            .items
            .get(index)
            .map(|item| item.id.clone())
    }

    /// Select annotation `id` (`decorations.selected = Annotation(index)`)
    /// or none. Clears the data and decoration selections like
    /// `selectDecoration`. An unknown id throws `code` `"not_found"`.
    pub(crate) fn select_annotation(&mut self, id: Option<String>) -> Result<(), JsValue> {
        let selected = match id {
            Some(id) => Some(DecorationId::Annotation(crate::annotation_at(
                &self.chart()?.annotations.items,
                &id,
            )?)),
            None => None,
        };
        let mut next = self.chart()?.clone();
        next.decorations.selected = selected;
        next.interaction.selected = None;
        self.adopt(next)
    }

    /// The id of the selected annotation, or `undefined`.
    pub(crate) fn selected_annotation(&self) -> Option<String> {
        let chart = self.chart().ok()?;
        AnnotationLayer::selected_index(chart.decorations.selected.as_ref())
            .and_then(|index| chart.annotations.items.get(index))
            .map(|item| item.id.clone())
    }

    /// The `id` of every annotation, in drawing order, as an array of
    /// strings: `""` for an item without one (#315). Like
    /// `FiggyChart.annotationIds`.
    pub(crate) fn annotation_ids(&self) -> js_sys::Array {
        let array = js_sys::Array::new();
        let items = self.chart().map(|chart| chart.annotations.items.as_slice());
        for item in items.unwrap_or_default() {
            array.push(&JsValue::from_str(&item.id));
        }
        array
    }

    /// The compass name of annotation `id`'s live handle under a point.
    pub(crate) fn annotation_handle(
        &self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        let index = crate::annotation_at(&self.chart()?.annotations.items, id)?;
        Ok(self.annotation_handle_at(index, self.document_point(x, y)))
    }

    /// The vertex handle (`"v<i>"`) of polygon annotation `id` under a
    /// point.
    pub(crate) fn annotation_vertex(
        &self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        let index = crate::annotation_at(&self.chart()?.annotations.items, id)?;
        // An annotation not drawn in the current frame has no handle.
        let map = self.s.annotations.annotations();
        Ok(map
            .find(index)
            .and_then(|hit| map.hit_vertex(hit, self.document_point(x, y)))
            .map(|i| format!("v{i}")))
    }

    /// Move annotation `id`, or one of its handles (a compass name or a
    /// polygon vertex `"v<i>"`), by a pointer delta in physical canvas
    /// pixels. Returns `false` for a rejected move; the document is
    /// unchanged then.
    pub(crate) fn drag_annotation(
        &mut self,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        let index = crate::annotation_at(&self.chart()?.annotations.items, id)?;
        let [dx, dy] = self.document_delta(dx, dy);
        self.drag_annotation_at(index, dx, dy, handle)
    }

    /// Append an `Annotation` object and return its id (#499): an item
    /// without one takes the first free `"annotation-<n>"`; an id another
    /// annotation has throws `code` `"duplicate_id"`.
    pub(crate) fn add_annotation(&mut self, item: JsValue) -> Result<String, JsValue> {
        let mut item: renderer::Annotation = from_js_strict(&item, "annotation")?;
        let mut next = self.chart()?.clone();
        let id = crate::claim_annotation_id(&next.annotations.items, &mut item, None)?;
        next.annotations.items.try_reserve(1).map_err(js_err)?;
        next.annotations.items.push(item);
        self.adopt(next)?;
        Ok(id)
    }

    /// Append a text note at the plot's `corner` (a `NoteAlign` name:
    /// `"TopLeft"`, `"Top"`, ..., `"BottomRight"`), its block inside the
    /// plot, and return its id (#258, #499). `text` is a `RichText`
    /// object; the note owns it. It is an ordinary text annotation.
    pub(crate) fn add_corner_note(
        &mut self,
        text: JsValue,
        corner: &str,
    ) -> Result<String, JsValue> {
        let text: renderer::text::RichText = from_js_strict(&text, "text")?;
        let corner: renderer::NoteAlign =
            serde_json::from_value(serde_json::Value::String(corner.into()))
                .map_err(|_| web_error("invalid_argument", "unknown note corner"))?;
        let mut next = self.chart()?.clone();
        let index = next.annotations.add_corner_note(text, corner);
        let items = &mut next.annotations.items;
        let mut note = items.remove(index);
        let id = crate::claim_annotation_id(items, &mut note, None)?;
        items.insert(index, note);
        self.adopt(next)?;
        Ok(id)
    }

    /// Replace annotation `id` with an `Annotation` object; the item keeps
    /// `id` when it has none. Refused, changing nothing, as
    /// `FiggyChart.setAnnotation` refuses.
    pub(crate) fn set_annotation(&mut self, id: &str, item: JsValue) -> Result<(), JsValue> {
        let mut item: renderer::Annotation = from_js_strict(&item, "annotation")?;
        let mut next = self.chart()?.clone();
        let index = crate::annotation_at(&next.annotations.items, id)?;
        crate::claim_annotation_id(&next.annotations.items, &mut item, Some(index))?;
        next.annotations.items[index] = item;
        self.adopt(next)
    }

    /// Remove annotation `id`; the selection follows or clears.
    pub(crate) fn remove_annotation(&mut self, id: &str) -> Result<(), JsValue> {
        let mut next = self.chart()?.clone();
        let index = crate::annotation_at(&next.annotations.items, id)?;
        next.annotations.items.remove(index);
        next.decorations.selected = match next.decorations.selected.take() {
            Some(DecorationId::Annotation(i)) if i == index => None,
            Some(DecorationId::Annotation(i)) if i > index => Some(DecorationId::Annotation(i - 1)),
            other => other,
        };
        self.adopt(next)
    }

    /// Show or hide the whole annotation layer without re-rasterizing it.
    pub(crate) fn set_annotations_visible(&mut self, visible: bool) -> Result<(), JsValue> {
        let mut next = self.chart()?.clone();
        next.annotations.visible = visible;
        self.adopt(next)
    }

    /// The `Anchor` at a physical canvas point for `"Data"` or `"Ratio"`;
    /// `null` when the point has no such position (a radial chart has no
    /// data anchors).
    pub(crate) fn pointer_to_anchor(&self, x: f32, y: f32, kind: &str) -> Result<JsValue, JsValue> {
        let kind = match kind {
            "Data" => renderer::AnchorKind::Data,
            "Ratio" => renderer::AnchorKind::Ratio,
            _ => {
                return Err(web_error(
                    "invalid_argument",
                    "anchor kind must be \"Data\" or \"Ratio\"",
                ));
            }
        };
        use renderer::AnnotationSpace;
        let anchor = self
            .s
            .annotations
            .annotations()
            .space()
            .px_to_anchor(self.document_point(x, y), kind);
        to_js(&anchor)
    }

    /// Annotations the current frame skipped, as `[{ index, reason }]`.
    pub(crate) fn annotation_warnings(&self) -> Result<JsValue, JsValue> {
        crate::annotation_warnings_json(
            self.s.annotations.render_warnings(),
            &self.chart()?.annotations.items,
        )
    }

    /// Where an annotation that is not part of the document yet would be
    /// drawn (#334), with the contract of `FiggyChart.annotationPreview`:
    /// placed by the annotation layer's own placement code in the current
    /// frame's anchor space, its text measured at the scale the canvas
    /// shows the chart at. The document, the selection and the raster stay
    /// as they are. `item` is an `Annotation`, the shape `addAnnotation`
    /// takes, checked like `FiggyChart.annotationPreview` checks it
    /// (codes `annotation_json`, `annotation_invalid`).
    ///
    /// Returns `{ kind, visible, drawn, canvas, document }`. `canvas`
    /// is the shape in physical canvas pixels and `document` in document
    /// logical pixels, each `{ shape, points | rect, bounds }`: `shape` is
    /// `"text"` (`rect` `[x, y, w, h]`), `"arrow"` (`points`, its two ends)
    /// or `"polygon"` (a shape's outline), and `bounds` is everything the
    /// raster paints for it, labels included. The radial chart has no value
    /// axes, so a reference line, a span and a data anchor are never drawn.
    /// An item the raster would skip has `drawn: false` and the `reason`
    /// `annotationWarnings` would give (`NonFinite`, `NoValueAxis`,
    /// `OutOfRange`, `EmptyText`). `visible: false` (a hidden item) is
    /// placed as it is drawn once shown.
    /// JS: `const p = chart.annotationPreview(item);`
    pub(crate) fn annotation_preview(&self, item: JsValue) -> Result<JsValue, JsValue> {
        let item = <renderer::WindowedRenderer<'static> as crate::web::DecorationsPage>::web_parse_annotation(&json_text(&item, "annotation")?)?;
        let placed = crate::radial_annotation_preview(
            &item,
            *self.s.annotations.annotations().space(),
            self.surface_scale(),
        );
        to_js(&crate::annotation_preview_value(&item, placed))
    }

    /// Clear the decoration and data selections. The guides of a drag in
    /// progress go with them (#440): they belong to the element they were
    /// shown for.
    pub(crate) fn clear_selection(&mut self) -> Result<(), JsValue> {
        self.edit(|chart| {
            chart.decorations.selected = None;
            chart.interaction.selected = None;
        })?;
        self.s.drag_snap.release();
        Ok(())
    }

    /// Move the data selection to the next slice with a value (#499, the
    /// signature of `FiggyChart.stepSelection`): `dx` or, when `dx` is 0,
    /// `dy` gives the direction (positive steps forward, negative back),
    /// wrapping at either end. Returns whether the selection moved;
    /// `(0, 0)` moves nothing.
    pub(crate) fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool, JsValue> {
        let direction = if dx != 0 { dx } else { dy };
        if direction == 0 {
            return Ok(false);
        }
        self.edit(|chart| {
            let before = chart.interaction.selected;
            chart.step_selection(direction < 0);
            chart.interaction.selected != before
        })
    }

    /// `true` while a decoration, an annotation or a slice is selected.
    pub(crate) fn has_selection(&self) -> bool {
        self.chart().is_ok_and(|chart| {
            chart.decorations.selected.is_some() || chart.interaction.selected.is_some()
        })
    }
}

impl RadialCtx<'_> {
    /// The scale the surface shows the chart at; every frame, and the hit
    /// maps an edit answers from until the next frame, are prepared at it.
    fn surface_scale(&self) -> f32 {
        surface_scale(self.surface.size(), self.s.size)
    }
    /// A physical canvas point in the document's logical pixels: the chart
    /// is drawn from the canvas origin at the surface scale.
    fn document_point(&self, x: f32, y: f32) -> [f32; 2] {
        let k = self.surface_scale();
        [x / k, y / k]
    }
    /// A physical canvas delta in the document's logical pixels.
    fn document_delta(&self, dx: f32, dy: f32) -> [f32; 2] {
        self.document_point(dx, dy)
    }
    /// The element id of the selected decoration or annotation.
    fn selected_target(&self) -> Option<String> {
        self.chart()
            .ok()?
            .decorations
            .selected
            .as_ref()
            .map(DecorationId::element_id)
    }
    /// Start a pointer gesture: drags snap until `onRelease`.
    fn begin_gesture(&mut self) {
        // The deltas are document logical pixels, shown at the surface
        // scale: the reach is the same on screen at every scale, as on a
        // Cartesian chart.
        self.s.dragging = true;
        self.s.drag_snap = renderer::layout::DragSnap::new(self.surface_scale());
        self.s.drag_snap.set_enabled(!self.s.snap_modifier);
    }
    /// The drawn annotation an `"annotation_<n>"` id names, as its index.
    fn drawn_annotation(&self, target: &str) -> Option<usize> {
        self.s
            .annotations
            .annotations()
            .entries()
            .find(|(_, e)| e.id().element_id() == target)
            .map(|(_, e)| e.index)
    }
    /// The resize handle of `target` at a logical `point`.
    fn handle_at(&self, target: &str, point: [f32; 2]) -> Option<String> {
        if let Some(index) = self.drawn_annotation(target) {
            return self.annotation_handle_at(index, point);
        }
        let id = self.s.frame.decorations().find(target)?;
        self.s
            .frame
            .decoration_resize_handle(self.chart().ok()?, id, point)
            .map(|h| format!("{h:?}"))
    }
    /// The compass name of annotation `index`'s handle at a logical point.
    fn annotation_handle_at(&self, index: usize, point: [f32; 2]) -> Option<String> {
        // An annotation not drawn in the current frame has no handle.
        let map = self.s.annotations.annotations();
        let id = map.find(index)?;
        map.hit_resize_handle(id, point).map(|h| format!("{h:?}"))
    }
    /// Move decoration or annotation `target` by a logical delta.
    fn drag_target(
        &mut self,
        target: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        if let Some(index) = self.drawn_annotation(target) {
            return self.drag_annotation_at(index, dx, dy, handle);
        }
        use renderer::resize::ResizeHandle::*;
        let id = self
            .s
            .frame
            .decorations()
            .find(target)
            .ok_or_else(|| web_error("not_found", "unknown decoration"))?;
        let handle = handle
            .map(|name| {
                [N, S, W, E, NW, NE, SW, SE]
                    .into_iter()
                    .find(|h| format!("{h:?}") == name)
                    .ok_or_else(|| web_error("invalid_argument", "unknown resize handle"))
            })
            .transpose()?;
        // The radial decorations edit the chart they are placed from.
        let mut next = self.chart()?.clone();
        // Inside a gesture a move snaps to guides (#440, #465) and goes
        // through the element's own drag policy; outside one, the snap
        // state is off and the move is the pointer delta. A resize does
        // not snap.
        let result = match handle {
            Some(h) => self.s.frame.resize_decoration(&mut next, id, h, dx, dy),
            None => {
                self.s
                    .frame
                    .drag_decoration_snapped(&mut next, id, dx, dy, &mut self.s.drag_snap)
            }
        };
        if result != Some(renderer::layout::NudgeResult::Moved) {
            return Ok(false);
        }
        let scale = self.surface_scale();
        let (frame, annotations) =
            self.try_document(next, self.s.size, scale, self.s.drag_snap.guides())?;
        self.s.frame = frame;
        self.s.annotations = annotations;
        Ok(true)
    }
    /// Move annotation `index`, or its handle, by a logical delta.
    fn drag_annotation_at(
        &mut self,
        index: usize,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        use renderer::resize::ResizeHandle::*;
        let id = self.annotation_hit_id(index)?;
        let map = self.s.annotations.annotations();
        let mut next = self.chart()?.clone();
        let result =
            if let Some(vertex) = handle.as_deref().and_then(crate::web::vertex_handle_index) {
                map.drag_vertex(&mut next.annotations, id, vertex, dx, dy)
            } else if let Some(name) = handle {
                let h = [N, S, W, E, NW, NE, SW, SE]
                    .into_iter()
                    .find(|h| format!("{h:?}") == name)
                    .ok_or_else(|| web_error("invalid_argument", "unknown resize handle"))?;
                map.resize_by(&mut next.annotations, id, h, dx, dy)
            } else {
                // Snapped inside a gesture (#440): a text box or arrow
                // snaps, and the guides are drawn with its selection box
                // until `on_release`.
                map.drag_snapped(&mut next.annotations, id, dx, dy, &mut self.s.drag_snap)
            };
        // A rejected move leaves no guide (`DragSnap::settle`); the next
        // `frame` draws without it.
        if result != Some(renderer::layout::NudgeResult::Moved) {
            return Ok(false);
        }
        self.adopt(next)?;
        Ok(true)
    }
    fn annotation_hit_id(&self, index: usize) -> Result<renderer::HitId, JsValue> {
        self.s
            .annotations
            .annotations()
            .find(index)
            .ok_or_else(|| web_error("stale", "annotation is not drawn in the current frame"))
    }
    /// The radial document, as the renderer stores it (#512).
    fn chart(&self) -> Result<&RadialChart, JsValue> {
        self.renderer
            .radial_chart_ref(self.s.radial)
            .map(|radial| radial.chart())
            .map_err(js_err)
    }
    /// Edit the stored document in place, validated before it changes.
    fn edit<R>(&mut self, edit: impl FnOnce(&mut RadialChart) -> R) -> Result<R, JsValue> {
        self.renderer
            .radial_chart(self.s.radial)
            .and_then(|mut radial| radial.edit_chart(edit))
            .map_err(js_err)
    }
    /// Store `next` as the document and prepare it at `size` and `scale`.
    /// A document that does not validate or lay out is refused, and the
    /// previous document stays (the edit is rolled back), as do the frames.
    fn try_document(
        &mut self,
        next: RadialChart,
        size: (u32, u32),
        scale: f32,
        guides: renderer::layout::SnapGuides,
    ) -> Result<(Arc<RadialFrame>, Arc<BoundedAnnotationFrame>), JsValue> {
        let previous = self.chart()?.clone();
        self.renderer
            .radial_chart(self.s.radial)
            .and_then(|mut radial| radial.set_chart(next))
            .map_err(js_err)?;
        let prepared = prepare(&mut self.renderer, self.s.radial, size, scale, guides);
        if prepared.is_err() {
            let restored = self
                .renderer
                .radial_chart(self.s.radial)
                .and_then(|mut radial| radial.set_chart(previous));
            restored.map_err(js_err)?;
        }
        prepared
    }
    /// Validate and prepare an edited document, then adopt it; the previous
    /// chart and frames stay on failure.
    fn adopt(&mut self, next: RadialChart) -> Result<(), JsValue> {
        validate(&next, self.s.size)?;
        let scale = self.surface_scale();
        let (frame, annotations) =
            self.try_document(next, self.s.size, scale, self.s.drag_snap.guides())?;
        self.s.frame = frame;
        self.s.annotations = annotations;
        Ok(())
    }
    /// The document edit of `setDocument` and `setDocumentJson`.
    fn set_document_text(&mut self, text: &str, width: u32, height: u32) -> Result<(), JsValue> {
        let next = parse_chart("radial", text)?;
        validate(&next, (width, height))?;
        let scale = surface_scale(self.surface.size(), (width, height));
        let (frame, annotations) =
            self.try_document(next, (width, height), scale, self.s.drag_snap.guides())?;
        self.s.frame = frame;
        self.s.annotations = annotations;
        self.s.size = (width, height);
        Ok(())
    }
}

#[wasm_bindgen]
impl FiggyPage {
    /// The radial document as an object (`FiggyRadialDocument`, #499).
    #[wasm_bindgen(js_name = radialGetDocument, unchecked_return_type = "FiggyRadialDocument")]
    pub fn radial_get_document(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.radial(chart)?.get_document()
    }

    /// [`Self::radial_get_document`] as JSON text, the saved form
    /// `setDocumentJson` and `create` (after `JSON.parse`) read back.
    #[wasm_bindgen(js_name = radialGetDocumentJson)]
    pub fn radial_get_document_json(&mut self, chart: &str) -> Result<String, JsValue> {
        self.radial(chart)?.get_document_json()
    }

    /// Replace the document with `document` (an object) at logical size
    /// `width` x `height`: validated and prepared before the SSOT changes,
    /// so the old chart stays on failure.
    #[wasm_bindgen(js_name = radialSetDocument)]
    pub fn radial_set_document(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyRadialDocument")] document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.set_document(document, width, height)
    }

    /// [`Self::radial_set_document`] from JSON text, the form `getDocumentJson`
    /// writes.
    #[wasm_bindgen(js_name = radialSetDocumentJson)]
    pub fn radial_set_document_json(
        &mut self,
        chart: &str,
        text: &str,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.set_document_json(text, width, height)
    }

    /// Renderer-measured bounds and resize handles of every decoration:
    /// `[{ id, rect, handles }]`, rects `[x, y, width, height]` in physical
    /// canvas pixels, as `FiggyChart.decorationBounds` reports them (#499).
    #[wasm_bindgen(js_name = radialDecorations, unchecked_return_type = "FiggyDecorationBox[]")]
    pub fn radial_decorations(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.radial(chart)?.decorations()
    }

    /// Where the chart is drawn (#832): `{ center, inner_radius,
    /// outer_radius, labels: [{ group, index, rect }] }` in physical canvas
    /// pixels, the circle at rest and each drawn slice label's bounds with
    /// its leader line, as every frame draws them.
    #[wasm_bindgen(js_name = radialLayout, unchecked_return_type = "FiggyRadialLayout")]
    pub fn radial_layout(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.radial(chart)?.layout()
    }

    /// Select a decoration by the id `hitTest` reported, or none.
    /// An `"annotation_<n>"` id selects that drawn annotation
    /// (`decorations.selected = Annotation(n)`).
    #[wasm_bindgen(js_name = radialSelectDecoration)]
    pub fn radial_select_decoration(
        &mut self,
        chart: &str,
        target: Option<String>,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.select_decoration(target)
    }

    /// Put the decoration `id` (an id [`Self::radial_decorations`] lists, such as
    /// `"chart_title"` or `"radial_label_0_1"`) back where the layout places
    /// it (#313): its stored offset is removed, and for `"data_area"` the
    /// explicit plot region too (`DecorationLayout::reset`). Not a drag by
    /// the negative offset: nothing is left stored. Returns whether the
    /// document changed. An unknown id, and an annotation (which has a
    /// position of its own, not an offset), throw.
    #[wasm_bindgen(js_name = radialResetDecorationPosition)]
    pub fn radial_reset_decoration_position(
        &mut self,
        chart: &str,
        id: &str,
    ) -> Result<bool, JsValue> {
        self.radial(chart)?.reset_decoration_position(id)
    }

    /// Rewrite the automatic slice labels from the document's values and
    /// label format (#313): each generated text (`text_generated`) and each
    /// missing one, as `RadialChart::regenerate_labels` writes them; a text
    /// the host wrote stays. With `rewrite_user_text`, every text is
    /// rewritten, the host's included (`RadialChart::format_labels`).
    /// `setDocument` already regenerates the generated texts of the
    /// document it is given; this is the call for an explicit rewrite.
    #[wasm_bindgen(js_name = radialRegenerateLabels)]
    pub fn radial_regenerate_labels(
        &mut self,
        chart: &str,
        #[wasm_bindgen(js_name = rewriteUserText)] rewrite_user_text: bool,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.regenerate_labels(rewrite_user_text)
    }

    /// The compass name of decoration (or annotation) `target`'s resize
    /// handle under a point, or `undefined`. `x`, `y` are physical canvas
    /// pixels.
    #[wasm_bindgen(js_name = radialResizeHandle)]
    pub fn radial_resize_handle(
        &mut self,
        chart: &str,
        target: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        Ok(self.radial(chart)?.resize_handle(target, x, y))
    }

    /// Move decoration (or annotation) `target`, or its resize `handle`, by
    /// a pointer delta in physical canvas pixels; returns whether the
    /// document changed. Inside a pointer gesture (`onPress` ..
    /// `onRelease`) a move snaps to guides; outside one it is the delta.
    #[wasm_bindgen(js_name = radialDragDecoration)]
    pub fn radial_drag_decoration(
        &mut self,
        chart: &str,
        target: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.radial(chart)?.drag_decoration(target, dx, dy, handle)
    }

    /// Pointer move by a physical canvas delta (#499, as `FiggyChart.onMove`):
    /// drags or resizes what `onPress` pressed. A move without a press, or
    /// one the element refuses, changes nothing.
    #[wasm_bindgen(js_name = radialOnMove)]
    pub fn radial_on_move(&mut self, chart: &str, dx: f32, dy: f32) -> Result<(), JsValue> {
        self.radial(chart)?.on_move(dx, dy)
    }

    /// Pointer release (#499, as `FiggyChart.onRelease`): ends the gesture;
    /// the guides go and the next `frame` draws without them.
    #[wasm_bindgen(js_name = radialOnRelease)]
    pub fn radial_on_release(&mut self, chart: &str) -> Result<(), JsValue> {
        self.radial(chart)?.on_release()
    }

    /// Hold or release the snap modifier (Alt / Option, #440): while it is
    /// held, a drag follows the pointer exactly and shows no guide;
    /// released, the gesture in progress snaps again. A host calls it from
    /// its key or pointer events (`event.altKey`).
    ///
    /// JS: `chart.setSnapModifier(event.altKey);`
    #[wasm_bindgen(js_name = radialSetSnapModifier)]
    pub fn radial_set_snap_modifier(&mut self, chart: &str, held: bool) -> Result<(), JsValue> {
        self.radial(chart)?.set_snap_modifier(held)
    }

    /// Apply the radial member of the theme family `name` (#291, #295:
    /// `gallery`, `cool-slate`, `midnight`, `warm-paper`, `dashboard` or
    /// `dashboard-dark`, as
    /// [`Self::radial_theme_names`] lists them): the background, label look, material, view,
    /// slice shape and outline, the palette on the top-level slices and the
    /// theme's tint on the slices below them. Values, labels, the slice
    /// structure and the kind stay. A name that is not a family changes
    /// nothing and throws `code` `"theme_unknown_name"` with the family
    /// `names`.
    #[wasm_bindgen(js_name = radialApplyTheme)]
    pub fn radial_apply_theme(&mut self, chart: &str, name: &str) -> Result<(), JsValue> {
        self.radial(chart)?.apply_theme(name)
    }

    /// [`Self::radial_apply_theme`] with the palette preset `cycle` on the
    /// top-level slices instead of the family's colours (#357). Refused,
    /// changing nothing, as [`Self::radial_apply_theme`] refuses the name.
    #[wasm_bindgen(js_name = radialApplyThemeWithPalette)]
    pub fn radial_apply_theme_with_palette(
        &mut self,
        chart: &str,
        name: &str,
        cycle: crate::web::convert::ColorCycle,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.apply_theme_with_palette(name, cycle)
    }

    /// The theme names (#291, #295), as an array of strings: the four
    /// families.
    #[wasm_bindgen(js_name = radialThemeNames, unchecked_return_type = "string[]")]
    pub fn radial_theme_names(&mut self, chart: &str) -> Result<js_sys::Array, JsValue> {
        Ok(self.radial(chart)?.theme_names())
    }

    /// Set the layer that receives pointer interaction: `"Base"` or
    /// `"Annotations"` (the radial chart has no overlays, so an
    /// `{ "Overlay": n }` is stored as `"Base"`). A change clears the
    /// decoration selection (`decorations.selected`, an annotation
    /// included); the data selection is kept. Returns the stored layer.
    /// Drawn pixels never depend on it.
    #[wasm_bindgen(js_name = radialSetActiveLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn radial_set_active_layer(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyLayerRef")] layer: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.radial(chart)?.set_active_layer(layer)
    }

    /// The layer that receives pointer interaction.
    #[wasm_bindgen(js_name = radialActiveLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn radial_active_layer(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.radial(chart)?.active_layer()
    }

    /// The drawn annotations: `index`, `id`, `element`, `kind`, the
    /// selection box `rect` and `handles` in physical canvas pixels, and
    /// `selected`. Skipped items are listed by `annotationWarnings` instead.
    #[wasm_bindgen(js_name = radialAnnotations, unchecked_return_type = "FiggyDrawnAnnotation[]")]
    pub fn radial_annotations(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.radial(chart)?.annotations()
    }

    /// The id of the topmost drawn annotation under a point, or
    /// `undefined`; `""` for an item without an id, as
    /// `FiggyChart.hitAnnotation` reports it.
    #[wasm_bindgen(js_name = radialHitAnnotation)]
    pub fn radial_hit_annotation(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        Ok(self.radial(chart)?.hit_annotation(x, y))
    }

    /// Select annotation `id` (`decorations.selected = Annotation(index)`)
    /// or none. Clears the data and decoration selections like
    /// `selectDecoration`. An unknown id throws `code` `"not_found"`.
    #[wasm_bindgen(js_name = radialSelectAnnotation)]
    pub fn radial_select_annotation(
        &mut self,
        chart: &str,
        id: Option<String>,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.select_annotation(id)
    }

    /// The id of the selected annotation, or `undefined`.
    #[wasm_bindgen(js_name = radialSelectedAnnotation)]
    pub fn radial_selected_annotation(&mut self, chart: &str) -> Result<Option<String>, JsValue> {
        Ok(self.radial(chart)?.selected_annotation())
    }

    /// The `id` of every annotation, in drawing order, as an array of
    /// strings: `""` for an item without one (#315). Like
    /// `FiggyChart.annotationIds`.
    #[wasm_bindgen(js_name = radialAnnotationIds, unchecked_return_type = "string[]")]
    pub fn radial_annotation_ids(&mut self, chart: &str) -> Result<js_sys::Array, JsValue> {
        Ok(self.radial(chart)?.annotation_ids())
    }

    /// The compass name of annotation `id`'s live handle under a point.
    #[wasm_bindgen(js_name = radialAnnotationHandle)]
    pub fn radial_annotation_handle(
        &mut self,
        chart: &str,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.radial(chart)?.annotation_handle(id, x, y)
    }

    /// The vertex handle (`"v<i>"`) of polygon annotation `id` under a
    /// point.
    #[wasm_bindgen(js_name = radialAnnotationVertex)]
    pub fn radial_annotation_vertex(
        &mut self,
        chart: &str,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.radial(chart)?.annotation_vertex(id, x, y)
    }

    /// Move annotation `id`, or one of its handles (a compass name or a
    /// polygon vertex `"v<i>"`), by a pointer delta in physical canvas
    /// pixels. Returns `false` for a rejected move; the document is
    /// unchanged then.
    #[wasm_bindgen(js_name = radialDragAnnotation)]
    pub fn radial_drag_annotation(
        &mut self,
        chart: &str,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.radial(chart)?.drag_annotation(id, dx, dy, handle)
    }

    /// Append an `Annotation` object and return its id (#499): an item
    /// without one takes the first free `"annotation-<n>"`; an id another
    /// annotation has throws `code` `"duplicate_id"`.
    #[wasm_bindgen(js_name = radialAddAnnotation)]
    pub fn radial_add_annotation(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<String, JsValue> {
        self.radial(chart)?.add_annotation(item)
    }

    /// Append a text note at the plot's `corner` (a `NoteAlign` name:
    /// `"TopLeft"`, `"Top"`, ..., `"BottomRight"`), its block inside the
    /// plot, and return its id (#258, #499). `text` is a `RichText`
    /// object; the note owns it. It is an ordinary text annotation.
    #[wasm_bindgen(js_name = radialAddCornerNote)]
    pub fn radial_add_corner_note(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyRichText")] text: JsValue,
        corner: &str,
    ) -> Result<String, JsValue> {
        self.radial(chart)?.add_corner_note(text, corner)
    }

    /// Replace annotation `id` with an `Annotation` object; the item keeps
    /// `id` when it has none. Refused, changing nothing, as
    /// `FiggyChart.setAnnotation` refuses.
    #[wasm_bindgen(js_name = radialSetAnnotation)]
    pub fn radial_set_annotation(
        &mut self,
        chart: &str,
        id: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.set_annotation(id, item)
    }

    /// Remove annotation `id`; the selection follows or clears.
    #[wasm_bindgen(js_name = radialRemoveAnnotation)]
    pub fn radial_remove_annotation(&mut self, chart: &str, id: &str) -> Result<(), JsValue> {
        self.radial(chart)?.remove_annotation(id)
    }

    /// Show or hide the whole annotation layer without re-rasterizing it.
    #[wasm_bindgen(js_name = radialSetAnnotationsVisible)]
    pub fn radial_set_annotations_visible(
        &mut self,
        chart: &str,
        visible: bool,
    ) -> Result<(), JsValue> {
        self.radial(chart)?.set_annotations_visible(visible)
    }

    /// The `Anchor` at a physical canvas point for `"Data"` or `"Ratio"`;
    /// `null` when the point has no such position (a radial chart has no
    /// data anchors).
    #[wasm_bindgen(js_name = radialPointerToAnchor, unchecked_return_type = "FiggyAnchor | null")]
    pub fn radial_pointer_to_anchor(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
        kind: &str,
    ) -> Result<JsValue, JsValue> {
        self.radial(chart)?.pointer_to_anchor(x, y, kind)
    }

    /// Annotations the current frame skipped, as `[{ index, reason }]`.
    #[wasm_bindgen(js_name = radialAnnotationWarnings, unchecked_return_type = "FiggyAnnotationWarning[]")]
    pub fn radial_annotation_warnings(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.radial(chart)?.annotation_warnings()
    }

    /// Where an annotation that is not part of the document yet would be
    /// drawn (#334), with the contract of `FiggyChart.annotationPreview`:
    /// placed by the annotation layer's own placement code in the current
    /// frame's anchor space, its text measured at the scale the canvas
    /// shows the chart at. The document, the selection and the raster stay
    /// as they are. `item` is an `Annotation`, the shape `addAnnotation`
    /// takes, checked like `FiggyChart.annotationPreview` checks it
    /// (codes `annotation_json`, `annotation_invalid`).
    ///
    /// Returns `{ kind, visible, drawn, canvas, document }`. `canvas`
    /// is the shape in physical canvas pixels and `document` in document
    /// logical pixels, each `{ shape, points | rect, bounds }`: `shape` is
    /// `"text"` (`rect` `[x, y, w, h]`), `"arrow"` (`points`, its two ends)
    /// or `"polygon"` (a shape's outline), and `bounds` is everything the
    /// raster paints for it, labels included. The radial chart has no value
    /// axes, so a reference line, a span and a data anchor are never drawn.
    /// An item the raster would skip has `drawn: false` and the `reason`
    /// `annotationWarnings` would give (`NonFinite`, `NoValueAxis`,
    /// `OutOfRange`, `EmptyText`). `visible: false` (a hidden item) is
    /// placed as it is drawn once shown.
    /// JS: `const p = chart.annotationPreview(item);`
    #[wasm_bindgen(js_name = radialAnnotationPreview, unchecked_return_type = "FiggyAnnotationPreview")]
    pub fn radial_annotation_preview(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.radial(chart)?.annotation_preview(item)
    }

    /// Clear the decoration and data selections. The guides of a drag in
    /// progress go with them (#440): they belong to the element they were
    /// shown for.
    #[wasm_bindgen(js_name = radialClearSelection)]
    pub fn radial_clear_selection(&mut self, chart: &str) -> Result<(), JsValue> {
        self.radial(chart)?.clear_selection()
    }

    /// Move the data selection to the next slice with a value (#499, the
    /// signature of `FiggyChart.stepSelection`): `dx` or, when `dx` is 0,
    /// `dy` gives the direction (positive steps forward, negative back),
    /// wrapping at either end. Returns whether the selection moved;
    /// `(0, 0)` moves nothing.
    #[wasm_bindgen(js_name = radialStepSelection)]
    pub fn radial_step_selection(
        &mut self,
        chart: &str,
        dx: i32,
        dy: i32,
    ) -> Result<bool, JsValue> {
        self.radial(chart)?.step_selection(dx, dy)
    }

    /// `true` while a decoration, an annotation or a slice is selected.
    #[wasm_bindgen(js_name = radialHasSelection)]
    pub fn radial_has_selection(&mut self, chart: &str) -> Result<bool, JsValue> {
        Ok(self.radial(chart)?.has_selection())
    }
}

/// The radial frame and its annotation layer for the stored document, with
/// the snap guides of the drag in progress (#440): drawn with the selected
/// decoration's or annotation's selection box, never stored in the chart.
fn prepare(
    renderer: &mut Renderer,
    radial: RadialChartId,
    size: (u32, u32),
    scale: f32,
    guides: renderer::layout::SnapGuides,
) -> Result<(Arc<RadialFrame>, Arc<BoundedAnnotationFrame>), JsValue> {
    let mut radial = renderer.radial_chart(radial).map_err(js_err)?;
    let frame = radial
        .prepare_with_guides(size, scale, guides)
        .map_err(js_err)?;
    let annotations = radial
        .prepare_annotations_with_guides(size, scale, guides)
        .map_err(js_err)?;
    Ok((frame, annotations))
}

/// The scale a surface of `pixels` shows a chart of logical `size` at.
fn surface_scale(pixels: (u32, u32), size: (u32, u32)) -> f32 {
    (pixels.0 as f32 / size.0.max(1) as f32)
        .min(pixels.1 as f32 / size.1.max(1) as f32)
        .clamp(0.5, 4.)
}
