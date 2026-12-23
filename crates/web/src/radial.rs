//! Raw WASM host for the radial chart (pie, donut, detail ring), the
//! DataLess chart: the renderer owns all geometry.
//!
//! The JS class keeps the name `FiggyBoundedChart` and the `"radial"` family
//! argument hosts already pass. A categorical bar chart and a box plot are
//! Cartesian charts and a radar chart is a polar one: their documents open
//! through `FiggyChart.setCategoricalDocument`,
//! `FiggyChart.setBoxplotDocument` and `FiggyChart.setRadarDocument`,
//! and their family names are errors naming those methods.
use crate::web::convert::{from_js, js_err, json_text, to_js, web_error};
use renderer::{
    AnnotationLayer, BoundedAnnotationFrame, DecorationId, FiggyError, LayerHit, LayerRef,
    RadialChart, RadialChartId, RadialExportBackground, RadialFrame, RadialPickTicket,
    RadialTarget, Renderer, RendererDevice,
};
use serde_json::json;
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
/// A radial pick request read back: the slice the GPU picked, if any.
async fn picked(
    ticket: Result<RadialPickTicket, FiggyError>,
) -> Result<Option<RadialTarget>, JsValue> {
    ticket.map_err(js_err)?.resolve().await.map_err(js_err)
}
/// The slice under `point` of a radial frame, keeping the hovered slice
/// while the pointer is in its unlifted footprint (hover hysteresis).
async fn radial_at(
    frame: &Arc<RadialFrame>,
    point: [f32; 2],
    hovered: Option<RadialTarget>,
) -> Result<Option<RadialTarget>, JsValue> {
    if let Some(hit) = picked(frame.pick(point)).await? {
        return Ok(Some(hit));
    }
    Ok(picked(frame.pick_at_rest(point))
        .await?
        .filter(|t| Some(*t) == hovered))
}
/// Whether data is drawn under `p`; a radial frame picks on the GPU.
async fn has_data(frame: &Arc<RadialFrame>, p: [f32; 2]) -> Result<bool, JsValue> {
    Ok(picked(frame.pick(p)).await?.is_some() || picked(frame.pick_at_rest(p)).await?.is_some())
}
/// The column pool of a radial chart's own renderer: a radial chart uses
/// no column.
const RADIAL_POOL_BYTES: u64 = 64 * 1024;
/// The families [`FiggyRadialChart::create`] opens (#315).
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
            "categorical bar charts are Cartesian charts: open the document with FiggyChart.setCategoricalDocument",
        )),
        "boxplot" => Err(web_error(
            "wrong_family",
            "box plots are Cartesian charts: open the document with FiggyChart.setBoxplotDocument",
        )),
        "radar" => Err(web_error(
            "wrong_family",
            "radar charts are polar charts: open the document with FiggyChart.setRadarDocument",
        )),
        _ => Err(web_error(
            "wrong_family",
            "unknown chart family: FiggyBoundedChart opens \"radial\" documents",
        )),
    }
}
/// Validate a radial document for a logical canvas of `size`.
fn validate(chart: &RadialChart, size: (u32, u32)) -> Result<(), JsValue> {
    if size.0 < 160 || size.1 < 160 {
        return Err(web_error(
            "invalid_chart_area",
            "radial chart canvas must be at least 160x160 pixels",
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
        serde_json::from_str(&text).map_err(|error| refused(&error.to_string()))?;
    if ![color.r, color.g, color.b, color.a]
        .iter()
        .all(|c| (0.0..=1.0).contains(c))
    {
        return Err(refused("a component is outside 0 to 1"));
    }
    Ok(RadialExportBackground::Color(color))
}
/// The browser host of one radial document, exported to JavaScript as
/// `FiggyBoundedChart`.
///
/// A chart made by [`Self::create`] requests its own adapter and device. A
/// chart made by [`Self::create_on`] draws on a `FiggyChart`'s device and
/// queue instead (#313): its own surface on its own canvas, the same
/// device-loss record, and the same GPU ledger and memory budget. Disposing
/// either chart (`free()`) drops only its own handles: the device lives while
/// the other holds it, and a dispose never destroys a device another chart
/// still draws on. Disposing the last chart on the device destroys it, since
/// figgy requested it, once the work submitted on it completes (#322).
#[wasm_bindgen(js_name = FiggyBoundedChart)]
pub struct FiggyRadialChart {
    surface: wgpu::Surface<'static>,
    _instance: wgpu::Instance,
    _adapter: wgpu::Adapter,
    gpu: RendererDevice,
    surface_config: wgpu::SurfaceConfiguration,
    /// The renderer the chart draws through (#512), and the radial chart
    /// registered on it: the renderer owns the document, so the wrapper
    /// keeps no copy of it.
    renderer: Renderer,
    radial: RadialChartId,
    frame: Arc<RadialFrame>,
    annotations: Arc<BoundedAnnotationFrame>,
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
#[wasm_bindgen(js_class = FiggyBoundedChart)]
impl FiggyRadialChart {
    /// The chart families `create` opens, as an array of strings (#315):
    /// `["radial"]`. The categorical, box plot and radar families moved to
    /// `FiggyChart` (`setCategoricalDocument`, `setBoxplotDocument`,
    /// `setRadarDocument`); passing one of them to `create` is an error
    /// naming that method.
    ///
    /// JS: `FiggyBoundedChart.supportedFamilies() // ["radial"]`
    #[wasm_bindgen(js_name = supportedFamilies, unchecked_return_type = "string[]")]
    pub fn supported_families() -> js_sys::Array {
        crate::web::convert::js_names(SUPPORTED_FAMILIES)
    }
    /// A radial chart on its own device, drawn to `canvas`: `document` is
    /// the radial document object (`getDocument`'s shape) and `width` x
    /// `height` its logical size. One GPU surface; no kernel PNG transport
    /// is used for interactive frames.
    pub async fn create(
        canvas: HtmlCanvasElement,
        family: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyRadialDocument")] document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<FiggyRadialChart, JsValue> {
        console_error_panic_hook::set_once();
        let chart = parse_chart(family, &json_text(&document, "document")?)?;
        validate(&chart, (width, height))?;
        let instance = renderer::gpu::create_instance();
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(js_err)?;
        let adapter = renderer::gpu::request_adapter_for_surface(&instance, &surface)
            .await
            .map_err(js_err)?;
        // figgy requests this device, so it is destroyed once the last
        // chart drawing on it is disposed (#322).
        let gpu = RendererDevice::request(&adapter).await.map_err(js_err)?;
        Self::create_with(
            canvas,
            surface,
            instance,
            adapter,
            gpu,
            chart,
            (width, height),
        )
        .await
    }
    /// A radial chart on `parent`'s device and queue (#313), drawn to its
    /// own `canvas`: a promise of the `FiggyBoundedChart`, which validates
    /// the document as [`Self::create`] does but requests no adapter and no
    /// device.
    ///
    /// Lifetime: the chart holds clones of the parent's handles. Disposing
    /// it (`free()`) never destroys the parent's device, and disposing the
    /// parent leaves this chart drawing; the device lives while either
    /// holds it, and disposing the last of them destroys it (#322). Both share one device-loss record, so a lost device fails
    /// the next frame, export or pick of each with the loss, and one GPU
    /// ledger and memory budget: the parent's `gpuMemoryStatus` counts
    /// this chart's allocations, and the one budget bounds both charts.
    /// Both submit to the one queue in call order; a wait on
    /// either (`firstFrameReady`, an export) completes with the work
    /// submitted before it, the other chart's included. An async call
    /// (an export, a pick) borrows only this chart: while it is pending,
    /// `free()` on this chart throws as on every wasm-bindgen object
    /// (await it first), and disposing the parent does not cancel it.
    #[wasm_bindgen(js_name = createOn, unchecked_return_type = "Promise<FiggyBoundedChart>")]
    pub fn create_on(
        parent: &crate::web::FiggyPage,
        canvas: HtmlCanvasElement,
        family: String,
        #[wasm_bindgen(unchecked_param_type = "FiggyRadialDocument")] document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<js_sys::Promise, JsValue> {
        let text = json_text(&document, "document")?;
        let created = Self::create_on_device_of(parent, canvas, family, text, width, height);
        Ok(wasm_bindgen_futures::future_to_promise(async move {
            created.await.map(JsValue::from)
        }))
    }
    /// Configure `surface` for `gpu` and build the chart's renderer and first
    /// frame: the part [`Self::create`] and [`Self::create_on`] share.
    async fn create_with(
        canvas: HtmlCanvasElement,
        surface: wgpu::Surface<'static>,
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        gpu: RendererDevice,
        chart: RadialChart,
        (width, height): (u32, u32),
    ) -> Result<FiggyRadialChart, JsValue> {
        let config = renderer::gpu::try_configure_surface(
            &surface,
            &adapter,
            gpu.device(),
            canvas.width(),
            canvas.height(),
        )
        .map_err(js_err)?;
        // A radial chart uses no column: the smallest pool.
        let mut renderer = Renderer::try_new_async(gpu.clone(), config.format, RADIAL_POOL_BYTES)
            .await
            .map_err(js_err)?;
        let radial = renderer
            .register_radial_chart_async(chart)
            .await
            .map_err(js_err)?;
        let scale = surface_scale(&config, (width, height));
        let (frame, annotations) = prepare(
            &mut renderer,
            radial,
            (width, height),
            scale,
            renderer::layout::SnapGuides::NONE,
        )?;
        Ok(Self {
            surface,
            _instance: instance,
            _adapter: adapter,
            gpu,
            surface_config: config,
            renderer,
            radial,
            frame,
            annotations,
            size: (width, height),
            drag_snap: renderer::layout::DragSnap::off(),
            snap_modifier: false,
            dragging: false,
            press: None,
        })
    }
    /// The radial document as an object (`FiggyRadialDocument`, #499).
    #[wasm_bindgen(js_name = getDocument, unchecked_return_type = "FiggyRadialDocument")]
    pub fn get_document(&self) -> Result<JsValue, JsValue> {
        to_js(self.chart()?)
    }
    /// [`Self::get_document`] as JSON text, the saved form
    /// `setDocumentJson` and `create` (after `JSON.parse`) read back.
    #[wasm_bindgen(js_name = getDocumentJson)]
    pub fn get_document_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.chart()?).map_err(js_err)
    }
    /// Replace the document with `document` (an object) at logical size
    /// `width` x `height`: validated and prepared before the SSOT changes,
    /// so the old chart stays on failure.
    #[wasm_bindgen(js_name = setDocument)]
    pub fn set_document(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyRadialDocument")] document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.set_document_text(&json_text(&document, "document")?, width, height)
    }
    /// [`Self::set_document`] from JSON text, the form `getDocumentJson`
    /// writes.
    #[wasm_bindgen(js_name = setDocumentJson)]
    pub fn set_document_json(
        &mut self,
        text: &str,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.set_document_text(text, width, height)
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        self.surface_config.width = width.max(1);
        self.surface_config.height = height.max(1);
        self.surface
            .configure(self.gpu.device(), &self.surface_config);
    }
    pub fn frame(&mut self) -> Result<(), JsValue> {
        let scale = self.surface_scale();
        let (frame, annotations) = prepare(
            &mut self.renderer,
            self.radial,
            self.size,
            scale,
            self.drag_snap.guides(),
        )?;
        self.frame = frame;
        self.annotations = annotations;
        let surface = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface
                    .configure(self.gpu.device(), &self.surface_config);
                return Ok(());
            }
            e => {
                return Err(web_error(
                    "surface_acquire_failed",
                    format!("surface acquisition: {e:?}"),
                ));
            }
        };
        let view = surface.texture.create_view(&Default::default());
        let mut encoder = self
            .gpu
            .device()
            .create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            // Fixed order: the frame paints its own background, then every
            // annotation and the annotation selection box above all
            // decorations.
            self.frame.draw(&mut pass);
            self.annotations.draw_overlay(&mut pass);
        }
        self.gpu.queue().submit([encoder.finish()]);
        self.gpu.queue().present(surface);
        self.renderer.end_gpu_frame();
        Ok(())
    }
    /// Submit one frame and wait for actual GPU completion. Hosts must await
    /// this before publishing Ready; rejected completion (including device
    /// loss) is returned to the caller instead of reporting an unusable chart.
    #[wasm_bindgen(js_name = firstFrameReady)]
    pub async fn first_frame_ready(&mut self) -> Result<(), JsValue> {
        self.frame()?;
        renderer::wait_browser_submitted_work(self.gpu.queue())
            .await
            .map_err(|error| web_error("gpu_wait", error))
    }

    /// The chart as PNG bytes at `scale ×` its logical size, over the
    /// document's own background.
    #[wasm_bindgen(js_name = exportPng)]
    pub async fn export_png(&mut self, scale: f32) -> Result<js_sys::Uint8Array, JsValue> {
        self.export_png_over(scale, RadialExportBackground::Document)
            .await
    }
    /// [`Self::export_png`] over another background (#313): `"document"`
    /// (the chart's own, as `exportPng` draws it), `"transparent"` (no
    /// background: only the slices, labels and annotations) or a colour
    /// object `{ r, g, b, a }` (components `0..=1`). The override is the
    /// export's alone: the document, its selection and the image on screen
    /// are unchanged. Any other value throws `code` `"export_background"`
    /// before anything is drawn.
    #[wasm_bindgen(js_name = exportPngWithBackground)]
    pub async fn export_png_with_background(
        &mut self,
        scale: f32,
        #[wasm_bindgen(unchecked_param_type = "\"document\" | \"transparent\" | FiggyColor")]
        background: JsValue,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let background = export_background(&background)?;
        self.export_png_over(scale, background).await
    }
    /// The chart as an SVG document at `scale ×` resolution: the slices and
    /// background as one image, the title, labels, leader lines and
    /// annotations as vector content.
    #[wasm_bindgen(js_name = exportSvg)]
    pub async fn export_svg(&mut self, scale: f32) -> Result<String, JsValue> {
        self.renderer
            .radial_chart(self.radial)
            .map_err(js_err)?
            .export_svg(self.size, renderer::ExportOptions::document(scale))
            .await
            .map_err(js_err)
    }

    /// [`Self::export_svg`] as one-page PDF bytes.
    #[wasm_bindgen(js_name = exportPdf)]
    pub async fn export_pdf(&mut self, scale: f32) -> Result<js_sys::Uint8Array, JsValue> {
        let bytes = self
            .renderer
            .radial_chart(self.radial)
            .map_err(js_err)?
            .export_pdf(self.size, renderer::ExportOptions::document(scale))
            .await
            .map_err(js_err)?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }
    /// Renderer-measured bounds and resize handles of every decoration:
    /// `[{ id, rect, handles }]`, rects `[x, y, width, height]` in physical
    /// canvas pixels, as `FiggyChart.decorationBounds` reports them (#499).
    #[wasm_bindgen(unchecked_return_type = "FiggyDecorationBox[]")]
    pub fn decorations(&self) -> Result<JsValue, JsValue> {
        let k = self.surface_scale();
        let px = |r: renderer::layout::RectF| vec![r.x * k, r.y * k, r.width * k, r.height * k];
        let entry = |id: &DecorationId, b: renderer::SelectionBox| {
            json!({
                "id": id.element_id(),
                "rect": px(b.rect()),
                "handles": b.handles().iter().map(|r| px(*r)).collect::<Vec<_>>(),
            })
        };
        let (f, c) = (&self.frame, self.chart()?);
        let values = f
            .decoration_ids(c)
            .filter_map(|(hit, id)| Some(entry(&id, f.decoration_selection_box(c, hit)?)))
            .collect::<Vec<_>>();
        to_js(&values)
    }
    /// The topmost decoration under a point, as its stable id, or
    /// `undefined` (#499: the name and units of `FiggyChart.hitTest`).
    /// While the annotation layer is active (and shown) its drawn items sit
    /// on top of every decoration and answer as `"annotation_<n>"`, `<n>`
    /// the item's place in the annotation list; on the base layer they are
    /// not registered and clicks pass through them. Over drawn data the
    /// plot area answers only while it is selected, so a press there picks
    /// the data instead.
    ///
    /// Asynchronous: over the plot area it asks whether data is drawn
    /// there, which the radial chart answers with its GPU pick.
    ///
    /// `x`, `y` are physical canvas pixels. Resolves to the plain id
    /// string, not JSON.
    #[wasm_bindgen(js_name = hitTest)]
    pub async fn hit_test(&self, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let point = self.document_point(x, y);
        self.decoration_at(point).await
    }
    /// Select a decoration by the id `hitTest` reported, or none.
    /// An `"annotation_<n>"` id selects that drawn annotation
    /// (`decorations.selected = Annotation(n)`).
    #[wasm_bindgen(js_name = selectDecoration)]
    pub fn select_decoration(&mut self, target: Option<String>) -> Result<(), JsValue> {
        let selected = match target {
            Some(name) => Some(
                self.drawn_annotation(&name)
                    .map(DecorationId::Annotation)
                    .or_else(|| {
                        self.frame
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
    #[wasm_bindgen(js_name = resetDecorationPosition)]
    pub fn reset_decoration_position(&mut self, id: &str) -> Result<bool, JsValue> {
        if self.drawn_annotation(id).is_some() {
            return Err(web_error(
                "wrong_kind",
                "an annotation has no decoration offset: move it with dragAnnotation",
            ));
        }
        let key = self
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
    #[wasm_bindgen(js_name = regenerateLabels)]
    pub fn regenerate_labels(
        &mut self,
        #[wasm_bindgen(js_name = rewriteUserText)] rewrite_user_text: bool,
    ) -> Result<(), JsValue> {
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
    #[wasm_bindgen(js_name = resizeHandle)]
    pub fn resize_handle(&self, target: &str, x: f32, y: f32) -> Option<String> {
        self.handle_at(target, self.document_point(x, y))
    }
    /// Move decoration (or annotation) `target`, or its resize `handle`, by
    /// a pointer delta in physical canvas pixels; returns whether the
    /// document changed. Inside a pointer gesture (`onPress` ..
    /// `onRelease`) a move snaps to guides; outside one it is the delta.
    #[wasm_bindgen(js_name = dragDecoration)]
    pub fn drag_decoration(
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
    /// Pointer press at a physical canvas point (#499, as `FiggyChart.onPress`):
    /// starts a gesture. A resize handle of the selected decoration or
    /// annotation wins, then the decoration or annotation `hitTest` finds
    /// is selected; `onMove` drags what was pressed until `onRelease`.
    /// While the gesture lasts, moves snap to the canvas and plot centres
    /// and to the other decorations (or annotations) within 6 px, and
    /// `frame` draws the guides with the selection box (#440, #465); handle
    /// drags do not snap. A press on nothing clears the decoration
    /// selection. Resolves to whether something is selected.
    ///
    /// Asynchronous: over the plot area it asks the GPU pick whether data
    /// is drawn there.
    #[wasm_bindgen(js_name = onPress)]
    pub async fn on_press(&mut self, x: f32, y: f32) -> Result<bool, JsValue> {
        let point = self.document_point(x, y);
        self.press = None;
        if let Some(selected) = self.selected_target()
            && let Some(handle) = self.handle_at(&selected, point)
        {
            self.begin_gesture();
            self.press = Some((selected, Some(handle)));
            return Ok(true);
        }
        match self.decoration_at(point).await? {
            Some(id) => {
                self.select_decoration(Some(id.clone()))?;
                self.begin_gesture();
                self.press = Some((id, None));
                Ok(true)
            }
            None => {
                self.edit(|chart| chart.decorations.selected = None)?;
                self.drag_snap.release();
                Ok(false)
            }
        }
    }
    /// Pointer move by a physical canvas delta (#499, as `FiggyChart.onMove`):
    /// drags or resizes what `onPress` pressed. A move without a press, or
    /// one the element refuses, changes nothing.
    #[wasm_bindgen(js_name = onMove)]
    pub fn on_move(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        let Some((target, handle)) = self.press.clone() else {
            return Ok(());
        };
        let [dx, dy] = self.document_delta(dx, dy);
        self.drag_target(&target, dx, dy, handle)?;
        Ok(())
    }
    /// Pointer release (#499, as `FiggyChart.onRelease`): ends the gesture;
    /// the guides go and the next `frame` draws without them.
    #[wasm_bindgen(js_name = onRelease)]
    pub fn on_release(&mut self) -> Result<(), JsValue> {
        self.press = None;
        self.dragging = false;
        self.drag_snap = renderer::layout::DragSnap::off();
        Ok(())
    }
    /// Hold or release the snap modifier (Alt / Option, #440): while it is
    /// held, a drag follows the pointer exactly and shows no guide;
    /// released, the gesture in progress snaps again. A host calls it from
    /// its key or pointer events (`event.altKey`).
    ///
    /// JS: `chart.setSnapModifier(event.altKey);`
    #[wasm_bindgen(js_name = setSnapModifier)]
    pub fn set_snap_modifier(&mut self, held: bool) -> Result<(), JsValue> {
        if self.snap_modifier == held {
            return Ok(());
        }
        self.snap_modifier = held;
        // Only a gesture in progress snaps again: outside one the state
        // stays off.
        self.drag_snap.set_enabled(!held && self.dragging);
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
    #[wasm_bindgen(js_name = applyTheme)]
    pub fn apply_theme(&mut self, name: &str) -> Result<(), JsValue> {
        let mut next = self.chart()?.clone();
        next.apply_theme(name)
            .map_err(crate::web::convert::theme_error)?;
        self.adopt(next)
    }
    /// [`Self::apply_theme`] with the palette preset `cycle` on the
    /// top-level slices instead of the family's colours (#357). Refused,
    /// changing nothing, as [`Self::apply_theme`] refuses the name.
    #[wasm_bindgen(js_name = applyThemeWithPalette)]
    pub fn apply_theme_with_palette(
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
    #[wasm_bindgen(js_name = themeNames, unchecked_return_type = "string[]")]
    pub fn theme_names(&self) -> js_sys::Array {
        crate::web::convert::js_names(renderer::theme::ThemeFamily::NAMES)
    }
    /// Set the layer that receives pointer interaction: `"Base"` or
    /// `"Annotations"` (the radial chart has no overlays, so an
    /// `{ "Overlay": n }` is stored as `"Base"`). A change clears the
    /// decoration selection (`decorations.selected`, an annotation
    /// included); the data selection is kept. Returns the stored layer.
    /// Drawn pixels never depend on it.
    #[wasm_bindgen(js_name = setActiveLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn set_active_layer(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyLayerRef")] layer: JsValue,
    ) -> Result<JsValue, JsValue> {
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
    #[wasm_bindgen(js_name = activeLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn active_layer(&self) -> Result<JsValue, JsValue> {
        to_js(&self.chart()?.active_layer())
    }

    // Annotation layer, addressed by id (#499) as on `FiggyChart`.
    // Coordinates are physical canvas pixels like the pointer methods; the
    // layer's items live in the document.

    /// The drawn annotations: `index`, `id`, `element`, `kind`, the
    /// selection box `rect` and `handles` in physical canvas pixels, and
    /// `selected`. Skipped items are listed by `annotationWarnings` instead.
    #[wasm_bindgen(unchecked_return_type = "FiggyDrawnAnnotation[]")]
    pub fn annotations(&self) -> Result<JsValue, JsValue> {
        let k = self.surface_scale();
        let px = |r: renderer::layout::RectF| vec![r.x * k, r.y * k, r.width * k, r.height * k];
        let map = self.annotations.annotations();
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
    #[wasm_bindgen(js_name = hitAnnotation)]
    pub fn hit_annotation(&self, x: f32, y: f32) -> Option<String> {
        let map = self.annotations.annotations();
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
    #[wasm_bindgen(js_name = selectAnnotation)]
    pub fn select_annotation(&mut self, id: Option<String>) -> Result<(), JsValue> {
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
    #[wasm_bindgen(js_name = selectedAnnotation)]
    pub fn selected_annotation(&self) -> Option<String> {
        let chart = self.chart().ok()?;
        AnnotationLayer::selected_index(chart.decorations.selected.as_ref())
            .and_then(|index| chart.annotations.items.get(index))
            .map(|item| item.id.clone())
    }
    /// The `id` of every annotation, in drawing order, as an array of
    /// strings: `""` for an item without one (#315). Like
    /// `FiggyChart.annotationIds`.
    #[wasm_bindgen(js_name = annotationIds, unchecked_return_type = "string[]")]
    pub fn annotation_ids(&self) -> js_sys::Array {
        let array = js_sys::Array::new();
        let items = self.chart().map(|chart| chart.annotations.items.as_slice());
        for item in items.unwrap_or_default() {
            array.push(&JsValue::from_str(&item.id));
        }
        array
    }
    /// The compass name of annotation `id`'s live handle under a point.
    #[wasm_bindgen(js_name = annotationHandle)]
    pub fn annotation_handle(&self, id: &str, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let index = crate::annotation_at(&self.chart()?.annotations.items, id)?;
        Ok(self.annotation_handle_at(index, self.document_point(x, y)))
    }
    /// The vertex handle (`"v<i>"`) of polygon annotation `id` under a
    /// point.
    #[wasm_bindgen(js_name = annotationVertex)]
    pub fn annotation_vertex(&self, id: &str, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let index = crate::annotation_at(&self.chart()?.annotations.items, id)?;
        // An annotation not drawn in the current frame has no handle.
        let map = self.annotations.annotations();
        Ok(map
            .find(index)
            .and_then(|hit| map.hit_vertex(hit, self.document_point(x, y)))
            .map(|i| format!("v{i}")))
    }
    /// Move annotation `id`, or one of its handles (a compass name or a
    /// polygon vertex `"v<i>"`), by a pointer delta in physical canvas
    /// pixels. Returns `false` for a rejected move; the document is
    /// unchanged then.
    #[wasm_bindgen(js_name = dragAnnotation)]
    pub fn drag_annotation(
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
    #[wasm_bindgen(js_name = addAnnotation)]
    pub fn add_annotation(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<String, JsValue> {
        let mut item: renderer::Annotation = from_js(&item, "annotation")?;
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
    #[wasm_bindgen(js_name = addCornerNote)]
    pub fn add_corner_note(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyRichText")] text: JsValue,
        corner: &str,
    ) -> Result<String, JsValue> {
        let text: renderer::text::RichText = from_js(&text, "text")?;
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
    #[wasm_bindgen(js_name = setAnnotation)]
    pub fn set_annotation(
        &mut self,
        id: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<(), JsValue> {
        let mut item: renderer::Annotation = from_js(&item, "annotation")?;
        let mut next = self.chart()?.clone();
        let index = crate::annotation_at(&next.annotations.items, id)?;
        crate::claim_annotation_id(&next.annotations.items, &mut item, Some(index))?;
        next.annotations.items[index] = item;
        self.adopt(next)
    }
    /// Remove annotation `id`; the selection follows or clears.
    #[wasm_bindgen(js_name = removeAnnotation)]
    pub fn remove_annotation(&mut self, id: &str) -> Result<(), JsValue> {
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
    #[wasm_bindgen(js_name = setAnnotationsVisible)]
    pub fn set_annotations_visible(&mut self, visible: bool) -> Result<(), JsValue> {
        let mut next = self.chart()?.clone();
        next.annotations.visible = visible;
        self.adopt(next)
    }
    /// The `Anchor` at a physical canvas point for `"Data"` or `"Ratio"`;
    /// `null` when the point has no such position (a radial chart has no
    /// data anchors).
    #[wasm_bindgen(js_name = pointerToAnchor, unchecked_return_type = "FiggyAnchor | null")]
    pub fn pointer_to_anchor(&self, x: f32, y: f32, kind: &str) -> Result<JsValue, JsValue> {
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
            .annotations
            .annotations()
            .space()
            .px_to_anchor(self.document_point(x, y), kind);
        to_js(&anchor)
    }
    /// Annotations the current frame skipped, as `[{ index, reason }]`.
    #[wasm_bindgen(js_name = annotationWarnings, unchecked_return_type = "FiggyAnnotationWarning[]")]
    pub fn annotation_warnings(&self) -> Result<JsValue, JsValue> {
        crate::annotation_warnings_json(
            self.annotations.render_warnings(),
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
    #[wasm_bindgen(js_name = annotationPreview, unchecked_return_type = "FiggyAnnotationPreview")]
    pub fn annotation_preview(
        &self,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<JsValue, JsValue> {
        let item = <renderer::WindowedRenderer<'static> as crate::web::DecorationsPage>::web_parse_annotation(&json_text(&item, "annotation")?)?;
        let placed = crate::radial_annotation_preview(
            &item,
            *self.annotations.annotations().space(),
            self.surface_scale(),
        );
        to_js(&crate::annotation_preview_value(&item, placed))
    }
    /// Select the data under a physical canvas point (or, with `toggle`,
    /// toggle it off) and resolve to the selection: the slice, or `null`.
    /// Asynchronous: the radial chart picks on the GPU, like
    /// `FiggyChart.pickData`.
    #[wasm_bindgen(unchecked_return_type = "FiggyRadialTarget | null")]
    pub async fn pick(&mut self, x: f32, y: f32, toggle: bool) -> Result<JsValue, JsValue> {
        self.edit(|chart| chart.decorations.selected = None)?;
        let point = self.document_point(x, y);
        let hit = radial_at(&self.frame, point, self.chart()?.interaction.hovered).await?;
        let selected = self.edit(|chart| {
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
    /// Hover the data under a physical canvas point (`undefined` leaves the
    /// chart) and advance the hover animation by `dt` seconds; resolves to
    /// whether the chart changed. Asynchronous: the radial chart picks on
    /// the GPU.
    pub async fn hover(
        &mut self,
        x: Option<f32>,
        y: Option<f32>,
        dt: f32,
    ) -> Result<bool, JsValue> {
        let hit = match x.zip(y) {
            Some((x, y)) => {
                let point = self.document_point(x, y);
                radial_at(&self.frame, point, self.chart()?.interaction.hovered).await?
            }
            None => None,
        };
        self.edit(|chart| chart.interaction.animate_hover(hit, dt.min(0.1), 0.16))
    }
    /// Clear the decoration and data selections. The guides of a drag in
    /// progress go with them (#440): they belong to the element they were
    /// shown for.
    #[wasm_bindgen(js_name = clearSelection)]
    pub fn clear_selection(&mut self) -> Result<(), JsValue> {
        self.edit(|chart| {
            chart.decorations.selected = None;
            chart.interaction.selected = None;
        })?;
        self.drag_snap.release();
        Ok(())
    }
    /// Move the data selection to the next slice with a value (#499, the
    /// signature of `FiggyChart.stepSelection`): `dx` or, when `dx` is 0,
    /// `dy` gives the direction (positive steps forward, negative back),
    /// wrapping at either end. Returns whether the selection moved;
    /// `(0, 0)` moves nothing.
    #[wasm_bindgen(js_name = stepSelection)]
    pub fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool, JsValue> {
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
    #[wasm_bindgen(js_name = hasSelection)]
    pub fn has_selection(&self) -> bool {
        self.chart().is_ok_and(|chart| {
            chart.decorations.selected.is_some() || chart.interaction.selected.is_some()
        })
    }
}

impl FiggyRadialChart {
    /// The scale the surface shows the chart at; every frame, and the hit
    /// maps an edit answers from until the next frame, are prepared at it.
    fn surface_scale(&self) -> f32 {
        surface_scale(&self.surface_config, self.size)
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
        // The deltas are document logical pixels, shown one to one on the
        // canvas: the reach is the same on screen at every surface scale.
        self.dragging = true;
        self.drag_snap = renderer::layout::DragSnap::new(1.0);
        self.drag_snap.set_enabled(!self.snap_modifier);
    }
    /// The topmost decoration at a logical `point`, as its id.
    async fn decoration_at(&self, point: [f32; 2]) -> Result<Option<String>, JsValue> {
        let (f, c) = (&self.frame, self.chart()?);
        let hit = self
            .annotations
            .route_active_layer(c.active_layer(), point, || f.decoration_at(c, point));
        let id = match hit {
            Some(LayerHit::Annotation { index, .. }) => {
                return Ok(Some(DecorationId::Annotation(index).element_id()));
            }
            Some(LayerHit::Element(id)) => id,
            None => return Ok(None),
        };
        let Some(key) = f.decoration_id(c, id) else {
            return Ok(None);
        };
        if key == DecorationId::DataArea
            && c.decorations.selected != Some(key.clone())
            && has_data(f, point).await?
        {
            return Ok(None);
        }
        Ok(Some(key.element_id()))
    }
    /// The drawn annotation an `"annotation_<n>"` id names, as its index.
    fn drawn_annotation(&self, target: &str) -> Option<usize> {
        self.annotations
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
        let id = self.frame.decorations().find(target)?;
        self.frame
            .decoration_resize_handle(self.chart().ok()?, id, point)
            .map(|h| format!("{h:?}"))
    }
    /// The compass name of annotation `index`'s handle at a logical point.
    fn annotation_handle_at(&self, index: usize, point: [f32; 2]) -> Option<String> {
        // An annotation not drawn in the current frame has no handle.
        let map = self.annotations.annotations();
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
            Some(h) => self.frame.resize_decoration(&mut next, id, h, dx, dy),
            None => self
                .frame
                .drag_decoration_snapped(&mut next, id, dx, dy, &mut self.drag_snap),
        };
        if result != Some(renderer::layout::NudgeResult::Moved) {
            return Ok(false);
        }
        let scale = self.surface_scale();
        let (frame, annotations) =
            self.try_document(next, self.size, scale, self.drag_snap.guides())?;
        self.frame = frame;
        self.annotations = annotations;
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
        let map = self.annotations.annotations();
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
                map.drag_snapped(&mut next.annotations, id, dx, dy, &mut self.drag_snap)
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
        self.annotations
            .annotations()
            .find(index)
            .ok_or_else(|| web_error("stale", "annotation is not drawn in the current frame"))
    }
    /// The radial document, as the renderer stores it (#512).
    fn chart(&self) -> Result<&RadialChart, JsValue> {
        self.renderer
            .radial_chart_ref(self.radial)
            .map(|radial| radial.chart())
            .map_err(js_err)
    }
    /// Edit the stored document in place, validated before it changes.
    fn edit<R>(&mut self, edit: impl FnOnce(&mut RadialChart) -> R) -> Result<R, JsValue> {
        self.renderer
            .radial_chart(self.radial)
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
            .radial_chart(self.radial)
            .and_then(|mut radial| radial.set_chart(next))
            .map_err(js_err)?;
        let prepared = prepare(&mut self.renderer, self.radial, size, scale, guides);
        if prepared.is_err() {
            let restored = self
                .renderer
                .radial_chart(self.radial)
                .and_then(|mut radial| radial.set_chart(previous));
            restored.map_err(js_err)?;
        }
        prepared
    }
    /// Validate and prepare an edited document, then adopt it; the previous
    /// chart and frames stay on failure.
    fn adopt(&mut self, next: RadialChart) -> Result<(), JsValue> {
        validate(&next, self.size)?;
        let scale = self.surface_scale();
        let (frame, annotations) =
            self.try_document(next, self.size, scale, self.drag_snap.guides())?;
        self.frame = frame;
        self.annotations = annotations;
        Ok(())
    }
    /// The document edit of `setDocument` and `setDocumentJson`.
    fn set_document_text(&mut self, text: &str, width: u32, height: u32) -> Result<(), JsValue> {
        let next = parse_chart("radial", text)?;
        validate(&next, (width, height))?;
        let scale = surface_scale(&self.surface_config, (width, height));
        let (frame, annotations) =
            self.try_document(next, (width, height), scale, self.drag_snap.guides())?;
        self.frame = frame;
        self.annotations = annotations;
        self.size = (width, height);
        Ok(())
    }
    /// A PNG of the chart at `scale` over `background`.
    async fn export_png_over(
        &mut self,
        scale: f32,
        background: RadialExportBackground,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let bytes = self
            .renderer
            .radial_chart(self.radial)
            .map_err(js_err)?
            .export_png_with_background(
                self.size,
                renderer::ExportOptions::document(scale),
                background,
            )
            .await
            .map_err(js_err)?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }
    /// [`Self::create_on`] for Rust callers: the chart itself rather than a
    /// promise. The parent is read before the returned future starts, so
    /// the future borrows nothing.
    pub fn create_on_device_of(
        parent: &crate::web::FiggyPage,
        canvas: HtmlCanvasElement,
        family: String,
        value: String,
        width: u32,
        height: u32,
    ) -> impl std::future::Future<Output = Result<FiggyRadialChart, JsValue>> + 'static {
        console_error_panic_hook::set_once();
        let (gpu, instance, adapter) = parent.shared_gpu();
        async move {
            let chart = parse_chart(&family, &value)?;
            validate(&chart, (width, height))?;
            let surface = instance
                .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
                .map_err(js_err)?;
            Self::create_with(
                canvas,
                surface,
                instance,
                adapter,
                gpu,
                chart,
                (width, height),
            )
            .await
        }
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

/// The scale a surface of `config`'s size shows a chart of logical `size` at.
fn surface_scale(config: &wgpu::SurfaceConfiguration, size: (u32, u32)) -> f32 {
    (config.width as f32 / size.0.max(1) as f32)
        .min(config.height as f32 / size.1.max(1) as f32)
        .clamp(0.5, 4.)
}
