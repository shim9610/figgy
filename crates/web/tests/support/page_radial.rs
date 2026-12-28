//! A page with one radial chart (#722), its calls forwarded with the
//! chart's id under the names `FiggyBoundedChart` had, so each radial
//! browser test keeps one radial chart on its own page. Tests of a radial
//! chart beside other charts use the page directly and the free functions
//! here.
#![allow(dead_code)]

use figgy::*;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;

/// The id the one radial chart of a [`PageRadial`] has.
pub const RADIAL: &str = "radial";

pub struct PageRadial {
    pub page: FiggyPage,
    pub id: String,
}

/// Compile the radial pipelines, then add radial chart `id` to `page`, as
/// the JS page's `addRadialChart` does.
pub async fn add_radial(
    page: &mut FiggyPage,
    id: &str,
    canvas: HtmlCanvasElement,
    family: &str,
    document: JsValue,
    width: u32,
    height: u32,
) -> Result<(), JsValue> {
    let mut step = page.begin_prewarm(None, "radial", None)?;
    while !step.is_done() {
        step.wait().await?;
        page.continue_prewarm(&mut step)?;
    }
    page.add_radial_chart(id.into(), canvas, family, document, width, height)
}

/// Radial chart `id`'s frame, once the GPU has finished it.
pub async fn radial_first_frame_ready(page: &mut FiggyPage, id: &str) -> Result<(), JsValue> {
    page.radial_frame(id)?;
    wasm_bindgen_futures::JsFuture::from(page.submitted_work()).await?;
    Ok(())
}

/// Chart `id`'s export as `format` at `scale`, in its steps.
pub async fn export_chart(
    page: &mut FiggyPage,
    id: &str,
    format: &str,
    scale: f32,
) -> Result<JsValue, JsValue> {
    let step = page.begin_export(id, format, scale)?;
    run_export_step(page, step).await
}

/// Run an export step to its image or document.
pub async fn run_export_step(
    page: &mut FiggyPage,
    mut step: FiggyExportStep,
) -> Result<JsValue, JsValue> {
    loop {
        match step.next().as_str() {
            "wait" => step.wait().await?,
            "continue" => page.continue_export(&mut step)?,
            "png" => return Ok(step.take_png()?.into()),
            "document" => return step.take_document(),
            other => return Err(JsValue::from_str(&format!("export step {other}"))),
        }
    }
}

impl PageRadial {
    /// A page with one radial chart on `canvas`, as
    /// `FiggyBoundedChart.create` made one.
    pub async fn create(
        canvas: HtmlCanvasElement,
        family: &str,
        document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<PageRadial, JsValue> {
        let mut page = FiggyPage::create(JsValue::UNDEFINED).await?;
        add_radial(&mut page, RADIAL, canvas, family, document, width, height).await?;
        Ok(PageRadial {
            page,
            id: RADIAL.into(),
        })
    }

    pub fn supported_families() -> js_sys::Array {
        FiggyPage::radial_families()
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        self.page.radial_resize(&self.id, width, height)
    }

    pub fn frame(&mut self) -> Result<(), JsValue> {
        self.page.radial_frame(&self.id)
    }

    pub async fn first_frame_ready(&mut self) -> Result<(), JsValue> {
        radial_first_frame_ready(&mut self.page, &self.id).await
    }

    pub async fn export_png(&mut self, scale: f32) -> Result<js_sys::Uint8Array, JsValue> {
        Ok(export_chart(&mut self.page, &self.id, "png", scale)
            .await?
            .into())
    }

    pub async fn export_png_with_background(
        &mut self,
        scale: f32,
        background: JsValue,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let step = self
            .page
            .begin_radial_export_png(&self.id, scale, background)?;
        Ok(run_export_step(&mut self.page, step).await?.into())
    }

    pub async fn export_svg(&mut self, scale: f32) -> Result<String, JsValue> {
        Ok(export_chart(&mut self.page, &self.id, "svg", scale)
            .await?
            .as_string()
            .unwrap_or_default())
    }

    pub async fn export_pdf(&mut self, scale: f32) -> Result<js_sys::Uint8Array, JsValue> {
        Ok(export_chart(&mut self.page, &self.id, "pdf", scale)
            .await?
            .into())
    }

    pub async fn hit_test(&mut self, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let mut hit = self.page.radial_decoration_at(&self.id, x, y)?;
        hit.wait().await?;
        Ok(hit.decoration())
    }

    pub async fn on_press(&mut self, x: f32, y: f32) -> Result<bool, JsValue> {
        let mut hit = self.page.radial_begin_press(&self.id, x, y)?;
        hit.wait().await?;
        self.page.radial_press(&self.id, hit)
    }

    pub async fn pick(&mut self, x: f32, y: f32, toggle: bool) -> Result<JsValue, JsValue> {
        let mut hit = self.page.radial_hit(&self.id, x, y)?;
        hit.wait().await?;
        self.page.radial_pick(&self.id, hit, toggle)
    }

    pub async fn hover(
        &mut self,
        x: Option<f32>,
        y: Option<f32>,
        dt: f32,
    ) -> Result<bool, JsValue> {
        let hit = match x.zip(y) {
            Some((x, y)) => {
                let mut hit = self.page.radial_hit(&self.id, x, y)?;
                hit.wait().await?;
                Some(hit)
            }
            None => None,
        };
        self.page.radial_hover(&self.id, hit, dt)
    }

    pub fn set_document(
        &mut self,
        document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.page
            .radial_set_document(&self.id, document, width, height)
    }

    pub fn set_document_json(
        &mut self,
        text: &str,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.page
            .radial_set_document_json(&self.id, text, width, height)
    }

    pub fn select_decoration(&mut self, target: Option<String>) -> Result<(), JsValue> {
        self.page.radial_select_decoration(&self.id, target)
    }

    pub fn reset_decoration_position(&mut self, id: &str) -> Result<bool, JsValue> {
        self.page.radial_reset_decoration_position(&self.id, id)
    }

    pub fn regenerate_labels(&mut self, rewrite_user_text: bool) -> Result<(), JsValue> {
        self.page
            .radial_regenerate_labels(&self.id, rewrite_user_text)
    }

    pub fn resize_handle(&mut self, target: &str, x: f32, y: f32) -> Option<String> {
        self.page
            .radial_resize_handle(&self.id, target, x, y)
            .expect("the radial chart is on the page")
    }

    pub fn drag_decoration(
        &mut self,
        target: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.page
            .radial_drag_decoration(&self.id, target, dx, dy, handle)
    }

    pub fn on_move(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        self.page.radial_on_move(&self.id, dx, dy)
    }

    pub fn set_snap_modifier(&mut self, held: bool) -> Result<(), JsValue> {
        self.page.radial_set_snap_modifier(&self.id, held)
    }

    pub fn apply_theme(&mut self, name: &str) -> Result<(), JsValue> {
        self.page.radial_apply_theme(&self.id, name)
    }

    pub fn apply_theme_with_palette(
        &mut self,
        name: &str,
        cycle: ColorCycle,
    ) -> Result<(), JsValue> {
        self.page
            .radial_apply_theme_with_palette(&self.id, name, cycle)
    }

    pub fn set_active_layer(&mut self, layer: JsValue) -> Result<JsValue, JsValue> {
        self.page.radial_set_active_layer(&self.id, layer)
    }

    pub fn hit_annotation(&mut self, x: f32, y: f32) -> Option<String> {
        self.page
            .radial_hit_annotation(&self.id, x, y)
            .expect("the radial chart is on the page")
    }

    pub fn select_annotation(&mut self, id: Option<String>) -> Result<(), JsValue> {
        self.page.radial_select_annotation(&self.id, id)
    }

    pub fn annotation_handle(
        &mut self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.page.radial_annotation_handle(&self.id, id, x, y)
    }

    pub fn annotation_vertex(
        &mut self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.page.radial_annotation_vertex(&self.id, id, x, y)
    }

    pub fn drag_annotation(
        &mut self,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.page
            .radial_drag_annotation(&self.id, id, dx, dy, handle)
    }

    pub fn add_annotation(&mut self, item: JsValue) -> Result<String, JsValue> {
        self.page.radial_add_annotation(&self.id, item)
    }

    pub fn add_corner_note(&mut self, text: JsValue, corner: &str) -> Result<String, JsValue> {
        self.page.radial_add_corner_note(&self.id, text, corner)
    }

    pub fn set_annotation(&mut self, id: &str, item: JsValue) -> Result<(), JsValue> {
        self.page.radial_set_annotation(&self.id, id, item)
    }

    pub fn remove_annotation(&mut self, id: &str) -> Result<(), JsValue> {
        self.page.radial_remove_annotation(&self.id, id)
    }

    pub fn set_annotations_visible(&mut self, visible: bool) -> Result<(), JsValue> {
        self.page.radial_set_annotations_visible(&self.id, visible)
    }

    pub fn pointer_to_anchor(&mut self, x: f32, y: f32, kind: &str) -> Result<JsValue, JsValue> {
        self.page.radial_pointer_to_anchor(&self.id, x, y, kind)
    }

    pub fn annotation_preview(&mut self, item: JsValue) -> Result<JsValue, JsValue> {
        self.page.radial_annotation_preview(&self.id, item)
    }

    pub fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool, JsValue> {
        self.page.radial_step_selection(&self.id, dx, dy)
    }

    pub fn get_document(&mut self) -> Result<JsValue, JsValue> {
        self.page.radial_get_document(&self.id)
    }

    pub fn get_document_json(&mut self) -> Result<String, JsValue> {
        self.page.radial_get_document_json(&self.id)
    }

    pub fn decorations(&mut self) -> Result<JsValue, JsValue> {
        self.page.radial_decorations(&self.id)
    }

    pub fn on_release(&mut self) -> Result<(), JsValue> {
        self.page.radial_on_release(&self.id)
    }

    pub fn theme_names(&mut self) -> js_sys::Array {
        self.page
            .radial_theme_names(&self.id)
            .expect("the radial chart is on the page")
    }

    pub fn active_layer(&mut self) -> Result<JsValue, JsValue> {
        self.page.radial_active_layer(&self.id)
    }

    pub fn annotations(&mut self) -> Result<JsValue, JsValue> {
        self.page.radial_annotations(&self.id)
    }

    pub fn selected_annotation(&mut self) -> Option<String> {
        self.page
            .radial_selected_annotation(&self.id)
            .expect("the radial chart is on the page")
    }

    pub fn annotation_ids(&mut self) -> js_sys::Array {
        self.page
            .radial_annotation_ids(&self.id)
            .expect("the radial chart is on the page")
    }

    pub fn annotation_warnings(&mut self) -> Result<JsValue, JsValue> {
        self.page.radial_annotation_warnings(&self.id)
    }

    pub fn clear_selection(&mut self) -> Result<(), JsValue> {
        self.page.radial_clear_selection(&self.id)
    }

    pub fn has_selection(&mut self) -> bool {
        self.page
            .radial_has_selection(&self.id)
            .expect("the radial chart is on the page")
    }
}
