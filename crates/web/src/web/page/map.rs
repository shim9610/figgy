//! Map charts on the page (#699, #722): a map chart reads its tiles from a
//! page-level archive that the host fetches over byte ranges, and draws
//! through the page's one renderer into its own canvas surface. Its calls
//! take the chart's id first and are named `map…` (`mapFrame`, `mapOnMove`,
//! …); the JS page's `map(id)` object takes them under their short names.
//!
//! An archive is one [`PmTilesRanges`] reader and one [`MapArchiveId`]:
//! every map chart on it is registered on that id, so the tile arena holds
//! one copy of each tile the charts share. The host fetches what the reader
//! asks for (`_mapRequests`, `_mapSupply`); a payload handed in is copied
//! once into wasm memory, lent to the renderer, which copies it once into
//! the arena, and released once the chart's frame made it resident, unless
//! the archive keeps its tiles (`keepTiles`). A resident tile draws without
//! its payload; one evicted and needed again is fetched again.

use super::*;
use crate::web::convert::{from_js, js_err, json_text, to_js, web_error};
use figgy_geo::{AttributeValue, ByteRange, Fetch, PmTilesRanges};
use renderer::{
    AnnotationLayer, BoundedAnnotationFrame, DecorationId, LayerHit, LayerRef, MapArchiveId,
    MapChartId, MapConfig, MapFeature, MapFrame, MapPick, MapPickTicket, Renderer, TileId,
};
use serde_json::json;
use std::sync::Arc;

/// One archive on the page: its id, the renderer's archive id its charts
/// are registered on, and the byte-range reader.
pub(crate) struct PageArchive {
    id: String,
    archive: MapArchiveId,
    ranges: PmTilesRanges,
    /// Whether the reader keeps every payload handed in until the archive
    /// is removed (`keepTiles`), instead of releasing it once resident.
    keep: bool,
}

/// A map chart's own state on the page: its renderer chart, its archive,
/// the frames last prepared for it, and the host's gesture state. The
/// document lives in the renderer; nothing here copies it.
pub(crate) struct MapState {
    map: MapChartId,
    /// The id of the page archive the chart reads.
    archive: String,
    frame: Arc<MapFrame>,
    annotations: Arc<BoundedAnnotationFrame>,
    /// The document's logical size.
    size: (u32, u32),
    /// The tiles fetched for this chart since its last frame: released
    /// once that frame made them resident. Sized by the tiles in view.
    fetched: Vec<TileId>,
    drag_snap: renderer::layout::DragSnap,
    snap_modifier: bool,
    dragging: bool,
    /// What the gesture in progress moves: a decoration or annotation and
    /// its resize handle, or the camera (a press on the map).
    press: Option<Press>,
    /// The selection's clock: a generation that moves when a pick is
    /// begun (`_mapHit`), on every selection call (`selectDecoration`,
    /// `selectAnnotation`, `clearSelection`, `stepSelection`, `setDocument`,
    /// every press), whether or not it changes anything, and on
    /// every other document change but a camera move or resize. A pick's
    /// step records the tick it was begun at.
    selection_clock: u64,
    /// The tick of the call that set the selection last: a pick's begin
    /// tick, or the tick of any other call. `mapPick` applies a step only
    /// if it was begun after this, so the selection call made last always
    /// wins, whichever finishes first.
    selection_at: u64,
}

/// What a pointer press grabbed.
#[derive(Clone)]
enum Press {
    /// A decoration or annotation, by its element id, and the resize
    /// handle pressed, if any.
    Element(String, Option<String>),
    /// The map itself: moves pan the camera.
    Pan,
}

/// A map chart's calls run on this: the page's renderer, lent to the call,
/// the chart's surface and state, and the archive it reads.
pub(crate) struct MapCtx<'a> {
    renderer: &'a mut WindowedRenderer<'static>,
    surface: &'a mut CanvasSurface,
    s: &'a mut MapState,
    archive: &'a mut PageArchive,
}

/// The renderer chart a removed map chart leaves: removed with it. The
/// archive stays on the page.
pub(super) fn remove_map_state(
    renderer: &mut WindowedRenderer<'static>,
    state: MapState,
) -> Result<(), JsValue> {
    renderer
        .map_chart(state.map)
        .and_then(|chart| chart.remove())
        .map_err(js_err)
}

/// The map document: a `MapConfig` object or its JSON text. Annotation
/// items without an id get one, as on every chart.
fn parse_config(text: &str) -> Result<MapConfig, JsValue> {
    let mut config: MapConfig = serde_json::from_str(text).map_err(js_err)?;
    crate::fill_annotation_ids(&mut config.annotations.items);
    config
        .validate()
        .map_err(|error| web_error("invalid_document", error.to_string()))?;
    Ok(config)
}

fn validate_size(size: (u32, u32)) -> Result<(), JsValue> {
    if size.0 == 0 || size.1 == 0 {
        return Err(web_error(
            "invalid_chart_area",
            "a map chart's logical size must be at least 1x1",
        ));
    }
    Ok(())
}

/// The bytes of a `Uint8Array`, copied once into wasm memory: the copy the
/// reader lends to the renderer.
fn owned(bytes: &js_sys::Uint8Array) -> bytes::Bytes {
    bytes::Bytes::from(bytes.to_vec())
}

fn geo_err(error: figgy_geo::GeoError) -> JsValue {
    web_error("map_archive", error.to_string())
}

/// A feature as the host reads it: its layer and id, the layer's name and
/// its attributes from the archive's metadata.
fn feature_value(ranges: &PmTilesRanges, feature: MapFeature) -> serde_json::Value {
    let mut attributes = serde_json::Map::new();
    for name in ranges.attribute_names(feature.layer) {
        let value = match ranges.attribute(feature, name) {
            Some(AttributeValue::Number(n)) => json!(n),
            Some(AttributeValue::Category(text)) => json!(text),
            None => serde_json::Value::Null,
        };
        attributes.insert(name.to_owned(), value);
    }
    json!({
        "layer": feature.layer,
        "feature": feature.feature,
        "layerName": ranges.layer_name(feature.layer),
        "attributes": attributes,
    })
}

/// A picked feature as the host reads it, with whether the pointer is on
/// its label's text (#699 phase 5).
fn pick_value(ranges: &PmTilesRanges, pick: MapPick) -> serde_json::Value {
    let mut value = feature_value(ranges, pick.feature);
    value["label"] = json!(pick.label);
    value
}

/// A map pick between its steps (#722): begun by the page (`_mapHit`),
/// awaited by `wait()`, which borrows only this step, and applied by the
/// page (`mapPick`, `mapHover`). It records the chart it was begun on and
/// the tick of that chart's selection clock it was begun at.
#[wasm_bindgen]
pub struct FiggyMapHit {
    ticket: Option<MapPickTicket>,
    picked: Option<MapPick>,
    chart: MapChartId,
    begun: u64,
}

#[wasm_bindgen]
impl FiggyMapHit {
    /// Read the step's GPU pick back. Borrows only this step.
    pub async fn wait(&mut self) -> Result<(), JsValue> {
        if let Some(ticket) = self.ticket.take() {
            self.picked = ticket.resolve().await.map_err(js_err)?;
        }
        Ok(())
    }
}

#[wasm_bindgen]
impl FiggyPage {
    /// Add archive `id` from `head`, its first bytes (at least the PMTiles
    /// header and root directory: `HEAD_BYTES`, 16 KiB, or the whole file
    /// when it is shorter). Returns the metadata's byte range
    /// `[offset, length]`, which the host fetches and hands to
    /// `_mapSupplyMetadata`. With `keep_tiles` the reader keeps every
    /// payload until the archive is removed; otherwise a payload is
    /// released once a chart's frame made it resident. The JS page's
    /// `addMapArchive` fetches the head; it fetches the metadata after the
    /// first chart on the archive has its first view, or when a hover or
    /// pick needs it. An id already on the page is refused.
    #[wasm_bindgen(js_name = _addMapArchive, unchecked_return_type = "[number, number]")]
    pub fn add_map_archive(
        &mut self,
        id: String,
        head: js_sys::Uint8Array,
        keep_tiles: bool,
    ) -> Result<js_sys::Array, JsValue> {
        if self.archives.iter().any(|archive| archive.id == id) {
            return Err(web_error(
                "duplicate_id",
                format!("archive '{id}' is already on this page"),
            ));
        }
        let ranges = PmTilesRanges::new(owned(&head)).map_err(geo_err)?;
        let metadata = ranges.metadata_range();
        let archive = self.renderer.register_map_archive().map_err(js_err)?;
        self.archives.try_reserve(1).map_err(js_err)?;
        self.archives.push(PageArchive {
            id,
            archive,
            ranges,
            keep: keep_tiles,
        });
        let range = js_sys::Array::new();
        range.push(&JsValue::from_f64(metadata.offset as f64));
        range.push(&JsValue::from_f64(metadata.length as f64));
        Ok(range)
    }

    /// Hand archive `id` its metadata (the layer table: names, feature
    /// counts and attributes), fetched from `_addMapArchive`'s range.
    #[wasm_bindgen(js_name = _mapSupplyMetadata)]
    pub fn map_supply_metadata(
        &mut self,
        id: &str,
        bytes: js_sys::Uint8Array,
    ) -> Result<(), JsValue> {
        self.archive_mut(id)?
            .ranges
            .supply_metadata(owned(&bytes))
            .map_err(geo_err)
    }

    /// Remove archive `id` and every payload it holds. Refused with
    /// `in_use` while a map chart on the page reads it. Returns whether the
    /// archive was on the page.
    #[wasm_bindgen(js_name = removeMapArchive)]
    pub fn remove_map_archive(&mut self, id: &str) -> Result<bool, JsValue> {
        let Some(index) = self.archives.iter().position(|archive| archive.id == id) else {
            return Ok(false);
        };
        let used = self.charts.iter().any(|chart| match &chart.kind {
            PageKind::Map(state) => state.archive == id,
            _ => false,
        });
        if used {
            return Err(web_error(
                "in_use",
                format!("archive '{id}' is read by a map chart on this page"),
            ));
        }
        self.archives.remove(index);
        Ok(true)
    }

    /// The ids of the archives on the page, in the order they were added.
    #[wasm_bindgen(js_name = mapArchiveIds)]
    pub fn map_archive_ids(&self) -> Vec<String> {
        self.archives.iter().map(|a| a.id.clone()).collect()
    }

    /// The bytes archive `id` holds: the payloads handed in and not
    /// released yet.
    #[wasm_bindgen(js_name = mapArchiveHeldBytes)]
    pub fn map_archive_held_bytes(&self, id: &str) -> Result<f64, JsValue> {
        let archive = self
            .archives
            .iter()
            .find(|archive| archive.id == id)
            .ok_or_else(|| web_error("unknown_archive", format!("no archive '{id}'")))?;
        Ok(archive.ranges.held_bytes() as f64)
    }

    /// Add map chart `id` drawn into `canvas`, reading archive `archive`:
    /// `document` is the map document (`MapConfig`'s shape) and `width` x
    /// `height` its logical size. Its first frame is drawn with the tiles
    /// the archive has; the JS page's `addMapChart` then fetches the
    /// pending ones and draws again until none is pending.
    #[wasm_bindgen(js_name = _addMapChart)]
    pub fn add_map_chart(
        &mut self,
        id: String,
        canvas: HtmlCanvasElement,
        archive: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyMapDocument")] document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        if self.charts.iter().any(|chart| chart.id == id) {
            return Err(web_error(
                "duplicate_id",
                format!("chart '{id}' is already on this page"),
            ));
        }
        validate_size((width, height))?;
        let config = parse_config(&json_text(&document, "document")?)?;
        let archive_id = self.archive_mut(archive)?.archive;
        let pixels = (canvas.width().max(1), canvas.height().max(1));
        let surface = CanvasSurface::new(&self.renderer, canvas, pixels).map_err(js_err)?;
        let map = self
            .renderer
            .register_map_chart_on(config, archive_id)
            .map_err(js_err)?;
        let scale = super::radial_scale(surface.size(), (width, height));
        let ranges = &self
            .archives
            .iter()
            .find(|a| a.id == archive)
            .ok_or_else(|| web_error("unknown_archive", format!("no archive '{archive}'")))?
            .ranges;
        let prepared = prepare(
            &mut self.renderer,
            map,
            ranges,
            (width, height),
            scale,
            renderer::layout::SnapGuides::NONE,
        );
        let (frame, annotations) = match prepared {
            Ok(frames) => frames,
            Err(error) => {
                if let Ok(chart) = self.renderer.map_chart(map) {
                    chart.remove().map_err(js_err)?;
                }
                return Err(error);
            }
        };
        self.charts.try_reserve(1).map_err(js_err)?;
        self.charts.push(PageChart {
            id: id.clone(),
            surface,
            kind: PageKind::Map(MapState {
                map,
                archive: archive.to_owned(),
                frame,
                annotations,
                size: (width, height),
                fetched: Vec::new(),
                drag_snap: renderer::layout::DragSnap::off(),
                snap_modifier: false,
                dragging: false,
                press: None,
                selection_clock: 0,
                selection_at: 0,
            }),
        });
        self.map(&id)?.frame().map(|_| ())
    }

    /// The id of the archive map chart `chart` reads.
    #[wasm_bindgen(js_name = _mapArchiveOf)]
    pub fn map_archive_of(&mut self, chart: &str) -> Result<String, JsValue> {
        Ok(self.map(chart)?.s.archive.clone())
    }

    /// Configure map chart `chart`'s surface at `width x height` physical
    /// pixels; the next frame draws at the new surface scale.
    #[wasm_bindgen(js_name = mapResize)]
    pub fn map_resize(&mut self, chart: &str, width: u32, height: u32) -> Result<(), JsValue> {
        let ctx = self.map(chart)?;
        ctx.surface
            .resize(ctx.renderer, width, height)
            .map_err(js_err)
    }

    /// Prepare and draw map chart `chart`'s frame into its canvas, then
    /// release the payloads fetched for it that the frame made resident.
    /// Returns how many visible tiles are still pending: fetch them
    /// (`_mapRequests`) and draw again.
    #[wasm_bindgen(js_name = _mapFrame)]
    pub fn map_frame(&mut self, chart: &str) -> Result<u32, JsValue> {
        self.map(chart)?.frame()
    }

    /// Prepare map chart `chart`'s frame without drawing it. Returns how
    /// many visible tiles are still pending, as `_mapFrame` does: the page
    /// fetches them first and draws once when they come at once.
    #[wasm_bindgen(js_name = _mapPlan)]
    pub fn map_plan(&mut self, chart: &str) -> Result<u32, JsValue> {
        self.map(chart)?.plan()
    }

    /// The byte ranges map chart `chart`'s pending tiles need next, as a
    /// flat array of `[z, x, y, kind, offset, length]` per range: `kind` 0
    /// is a leaf directory, 1 the tile's payload. Hand each fetched range
    /// to `_mapSupply`, then ask again: a tile behind a leaf directory
    /// needs its payload next.
    #[wasm_bindgen(js_name = _mapRequests)]
    pub fn map_requests(&mut self, chart: &str) -> Result<js_sys::Float64Array, JsValue> {
        let ctx = self.map(chart)?;
        let ids = ctx.s.frame.pending_tile_ids();
        let mut flat = Vec::new();
        flat.try_reserve(ids.len().saturating_mul(6))
            .map_err(js_err)?;
        for id in ids {
            let Some(fetch) = ctx.archive.ranges.request(*id) else {
                continue;
            };
            let (kind, range) = match fetch {
                Fetch::Leaf(range) => (0.0, range),
                Fetch::Tile(range) => (1.0, range),
            };
            flat.extend_from_slice(&[
                f64::from(id.z),
                f64::from(id.x),
                f64::from(id.y),
                kind,
                range.offset as f64,
                range.length as f64,
            ]);
        }
        Ok(js_sys::Float64Array::from(flat.as_slice()))
    }

    /// Hand map chart `chart`'s archive a range `_mapRequests` named:
    /// `kind` 0 a leaf directory at `offset` (`z`, `x`, `y` unused), 1 the
    /// payload of tile `z/x/y`.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = _mapSupply)]
    pub fn map_supply(
        &mut self,
        chart: &str,
        z: u8,
        x: u32,
        y: u32,
        kind: u8,
        offset: f64,
        bytes: js_sys::Uint8Array,
    ) -> Result<(), JsValue> {
        let ctx = self.map(chart)?;
        let bytes = owned(&bytes);
        match kind {
            0 => {
                let range = ByteRange {
                    offset: offset as u64,
                    length: bytes.len() as u64,
                };
                ctx.archive
                    .ranges
                    .supply_leaf(range, bytes)
                    .map_err(geo_err)
            }
            1 => {
                let id = TileId { z, x, y };
                ctx.archive.ranges.supply_tile(id, bytes).map_err(geo_err)?;
                ctx.s.fetched.try_reserve(1).map_err(js_err)?;
                ctx.s.fetched.push(id);
                Ok(())
            }
            _ => Err(web_error(
                "invalid_argument",
                "kind is 0 (leaf) or 1 (tile)",
            )),
        }
    }

    /// Begin the pick of the feature under a physical canvas point of map
    /// chart `chart`, for `mapHover` and `mapPick`.
    #[wasm_bindgen(js_name = _mapHit)]
    pub fn map_hit(&mut self, chart: &str, x: f32, y: f32) -> Result<FiggyMapHit, JsValue> {
        let ctx = self.map(chart)?;
        let point = ctx.document_point(x, y);
        let begun = ctx.next_selection_tick()?;
        let ticket = ctx.s.frame.pick(point).map_err(js_err)?;
        ctx.s.selection_clock = begun;
        Ok(FiggyMapHit {
            ticket: Some(ticket),
            picked: None,
            chart: ctx.s.map,
            begun,
        })
    }

    /// The feature an awaited `_mapHit` step found, with its layer name and
    /// attributes, or `null`. Changes nothing.
    #[wasm_bindgen(js_name = mapHover, unchecked_return_type = "FiggyMapFeature | null")]
    pub fn map_hover(&mut self, chart: &str, hit: FiggyMapHit) -> Result<JsValue, JsValue> {
        let ctx = self.map(chart)?;
        let value = hit.picked.map(|pick| pick_value(&ctx.archive.ranges, pick));
        to_js(&value)
    }

    /// Select the feature an awaited `_mapHit` step found (or, with
    /// `toggle`, toggle it off) and return the selection with its layer
    /// name and attributes, or `null`. The decoration selection is cleared.
    /// A step overtaken since it was begun (by a later pick's begin, or by
    /// any selection call or document change other than a camera move or
    /// resize, applied or not, or because the chart under this id is
    /// another one) changes nothing and returns the selection as it stands.
    #[wasm_bindgen(js_name = mapPick, unchecked_return_type = "FiggyMapFeature | null")]
    pub fn map_pick(
        &mut self,
        chart: &str,
        hit: FiggyMapHit,
        toggle: bool,
    ) -> Result<JsValue, JsValue> {
        let mut ctx = self.map(chart)?;
        if hit.chart != ctx.s.map || hit.begun <= ctx.s.selection_at {
            let value = ctx
                .config()?
                .selected
                .map(|feature| feature_value(&ctx.archive.ranges, feature));
            return to_js(&value);
        }
        let label = hit.picked.is_some_and(|p| p.label);
        let picked = hit.picked.map(|p| p.feature);
        let selected = ctx.edit(|config| {
            config.decorations.selected = None;
            config.selected = if toggle && picked == config.selected {
                None
            } else {
                picked
            };
            config.selected
        })?;
        // The selection is this pick's, as of its begin: a pick begun
        // after it, and still waiting, applies over it.
        ctx.s.selection_at = hit.begun;
        let value = selected.map(|feature| {
            pick_value(
                &ctx.archive.ranges,
                MapPick {
                    feature,
                    label: label && Some(feature) == picked,
                },
            )
        });
        to_js(&value)
    }

    /// Begin map chart `chart`'s PNG export at `scale ×` its logical size:
    /// the step the JS page's `map(id).exportPng` runs, after fetching
    /// what the view still needs.
    #[wasm_bindgen(js_name = _beginMapExportPng)]
    pub fn begin_map_export_png(
        &mut self,
        chart: &str,
        scale: f32,
    ) -> Result<FiggyExportStep, JsValue> {
        self.map(chart)?.begin_export(scale)
    }
}

impl FiggyPage {
    /// Archive `id`.
    fn archive_mut(&mut self, id: &str) -> Result<&mut PageArchive, JsValue> {
        self.archives
            .iter_mut()
            .find(|archive| archive.id == id)
            .ok_or_else(|| web_error("unknown_archive", format!("no archive '{id}' on this page")))
    }

    /// Map chart `id`, with the renderer and its archive lent to its call.
    pub(super) fn map(&mut self, id: &str) -> Result<MapCtx<'_>, JsValue> {
        let entry = self
            .charts
            .iter_mut()
            .find(|chart| chart.id == id)
            .ok_or_else(|| web_error("unknown_chart", format!("no chart '{id}' on this page")))?;
        let PageKind::Map(state) = &mut entry.kind else {
            return Err(web_error(
                "wrong_kind",
                format!("chart '{id}' is not a map chart"),
            ));
        };
        let archive = self
            .archives
            .iter_mut()
            .find(|archive| archive.id == state.archive)
            .ok_or_else(|| web_error("internal", "a map chart's archive left the page"))?;
        Ok(MapCtx {
            renderer: &mut self.renderer,
            surface: &mut entry.surface,
            s: state,
            archive,
        })
    }
}

impl MapCtx<'_> {
    /// Prepare the frame and its annotation layer for the stored document,
    /// draw them into the chart's canvas, and release the payloads fetched
    /// for the chart that are resident now. Returns the pending count.
    pub(super) fn frame(&mut self) -> Result<u32, JsValue> {
        self.plan()?;
        let background = self.config()?.background;
        let (frame, annotations) = (&self.s.frame, &self.s.annotations);
        self.surface
            .paint(self.renderer, background, |pass| {
                frame.draw(pass);
                annotations.draw_overlay(pass);
                Ok(())
            })
            .map_err(js_err)?;
        self.renderer.end_gpu_frame();
        // Every tile fetched for the chart was in its view: drawn now, it
        // is resident, and the archive's charts draw it without the
        // payload. One still pending (a failed parse leaves none) stays.
        let pending = self.s.frame.pending_tile_ids();
        if !self.archive.keep {
            for id in self.s.fetched.drain(..) {
                if !pending.contains(&id) {
                    self.archive.ranges.release(id);
                }
            }
        } else {
            self.s.fetched.clear();
        }
        Ok(u32::try_from(self.s.frame.pending_tiles()).unwrap_or(u32::MAX))
    }

    /// Prepare the chart's frame and keep it, without drawing it: the
    /// pending tiles it lists are the ones `_mapRequests` names. Payloads
    /// fetched for the chart are released by the next drawn frame.
    pub(super) fn plan(&mut self) -> Result<u32, JsValue> {
        let scale = self.surface_scale();
        let (frame, annotations) = prepare(
            self.renderer,
            self.s.map,
            &self.archive.ranges,
            self.s.size,
            scale,
            self.s.drag_snap.guides(),
        )?;
        self.s.frame = frame;
        self.s.annotations = annotations;
        Ok(u32::try_from(self.s.frame.pending_tiles()).unwrap_or(u32::MAX))
    }

    /// Begin the chart's PNG export at `scale ×` its logical size.
    fn begin_export(&mut self, scale: f32) -> Result<FiggyExportStep, JsValue> {
        let options = renderer::ExportOptions::document(scale);
        let size = self.s.size;
        let step = self
            .renderer
            .map_chart(self.s.map)
            .and_then(|mut chart| chart.begin_export_rgba(&self.archive.ranges, size, options))
            .map_err(js_err)?;
        Ok(FiggyExportStep::new(ExportState::from_raster(step)))
    }

    /// [`Self::begin_export`] for the page's `_beginExport`, which writes
    /// PNG only for a map chart (a map tile is GPU geometry: no SVG or
    /// PDF, #699).
    pub(super) fn begin_document_export(
        &mut self,
        format: ExportFormat,
        scale: f32,
    ) -> Result<FiggyExportStep, JsValue> {
        match format {
            ExportFormat::Png => self.begin_export(scale),
            ExportFormat::Svg | ExportFormat::Pdf => Err(web_error(
                "unsupported_export",
                "a map chart exports PNG only",
            )),
        }
    }

    /// Pan the camera by a physical canvas delta: the map follows the
    /// pointer.
    fn pan(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "pan must be finite"));
        }
        let [dx, dy] = self.document_delta(dx, dy);
        self.edit_camera(|camera| {
            let world = world_px(camera.zoom);
            let [x, y] = camera.center_world();
            [
                x - f64::from(dx) / world,
                (y - f64::from(dy) / world).clamp(0.0, 1.0),
            ]
        })
    }

    /// Zoom by `factor` about a physical canvas point, which stays over the
    /// same place of the map.
    fn zoom_at(&mut self, x: f32, y: f32, factor: f64) -> Result<(), JsValue> {
        if !(factor.is_finite() && factor > 0.0) || !x.is_finite() || !y.is_finite() {
            return Err(web_error(
                "invalid_argument",
                "zoom needs a finite point and a positive factor",
            ));
        }
        let point = self.document_point(x, y);
        let plot = self.s.frame.annotation_space().plot;
        let off = [
            f64::from(point[0] - (plot.x + plot.width / 2.0)),
            f64::from(point[1] - (plot.y + plot.height / 2.0)),
        ];
        let mut config = self.config()?.clone();
        let before = world_px(config.camera.zoom);
        let [cx, cy] = config.camera.center_world();
        let at = [cx + off[0] / before, cy + off[1] / before];
        let zoom =
            (config.camera.zoom + factor.log2()).clamp(0.0, f64::from(model::map::tile::MAX_LEVEL));
        let after = world_px(zoom);
        let center = [
            at[0] - off[0] / after,
            (at[1] - off[1] / after).clamp(0.0, 1.0),
        ];
        let [lon, lat] =
            model::map::mercator::world_to_lon_lat(center[0].rem_euclid(1.0), center[1]);
        config.camera = renderer::MapCamera::new(lon, lat, zoom);
        self.adopt(config)
    }

    /// Set the camera's centre to the world point `center` computes.
    fn edit_camera(
        &mut self,
        center: impl FnOnce(&renderer::MapCamera) -> [f64; 2],
    ) -> Result<(), JsValue> {
        let mut config = self.config()?.clone();
        let [x, y] = center(&config.camera);
        let [lon, lat] = model::map::mercator::world_to_lon_lat(x.rem_euclid(1.0), y);
        config.camera = renderer::MapCamera::new(lon, lat, config.camera.zoom);
        self.adopt(config)
    }
}

/// Whether document point `p` lies inside `area` within the resize
/// handles' size of one of its edges: the band where a press selects the
/// data area instead of panning the map.
fn on_edge_band(area: renderer::layout::RectF, p: [f32; 2]) -> bool {
    let band = model::resize::HANDLE_SIZE;
    let (x0, y0) = (area.x, area.y);
    let (x1, y1) = (area.x + area.width, area.y + area.height);
    let inside = p[0] >= x0 && p[0] <= x1 && p[1] >= y0 && p[1] <= y1;
    inside && (p[0] - x0 < band || x1 - p[0] < band || p[1] - y0 < band || y1 - p[1] < band)
}

/// The world's width in logical pixels at `zoom` (512-pixel tiles).
fn world_px(zoom: f64) -> f64 {
    512.0 * zoom.exp2()
}

impl MapCtx<'_> {
    /// The map document as an object.
    fn get_document(&self) -> Result<JsValue, JsValue> {
        to_js(self.config()?)
    }

    /// [`Self::get_document`] as JSON text.
    fn get_document_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.config()?).map_err(js_err)
    }

    /// Replace the document with `text` at logical size `width` x
    /// `height`: validated and prepared before the SSOT changes, so the old
    /// document stays on failure.
    fn set_document_text(&mut self, text: &str, width: u32, height: u32) -> Result<(), JsValue> {
        let tick = self.next_selection_tick()?;
        validate_size((width, height))?;
        let next = parse_config(text)?;
        let scale = super::radial_scale(self.surface.size(), (width, height));
        let (frame, annotations) =
            self.try_document(next, (width, height), scale, self.s.drag_snap.guides())?;
        self.s.frame = frame;
        self.s.annotations = annotations;
        self.s.size = (width, height);
        // A selection call: it overtakes the picks in flight even when the
        // document is the same.
        self.mark_selection(tick);
        Ok(())
    }

    /// Renderer-measured bounds and resize handles of every decoration:
    /// `[{ id, rect, handles }]` in physical canvas pixels.
    fn decorations(&self) -> Result<JsValue, JsValue> {
        let k = self.surface_scale();
        let px = |r: renderer::layout::RectF| vec![r.x * k, r.y * k, r.width * k, r.height * k];
        let (f, c) = (&self.s.frame, self.config()?);
        let values = f
            .decoration_ids()
            .filter_map(|(hit, id)| {
                let b = f.decoration_selection_box(c, hit)?;
                Some(json!({
                    "id": id.element_id(),
                    "rect": px(b.rect()),
                    "handles": b.handles().iter().map(|r| px(*r)).collect::<Vec<_>>(),
                }))
            })
            .collect::<Vec<_>>();
        to_js(&values)
    }

    /// The decoration or annotation under a physical canvas point, as its
    /// element id: what a press there would select. Over the map away from
    /// the title, legend and scale bar it is `undefined` (a press there
    /// pans), except within the resize handles' size of the data area's
    /// edges, or anywhere over the data area once it is selected.
    fn hit_test(&self, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        self.probe(self.document_point(x, y))
    }

    fn probe(&self, point: [f32; 2]) -> Result<Option<String>, JsValue> {
        let (f, c) = (&self.s.frame, self.config()?);
        let hit = self
            .s
            .annotations
            .route_active_layer(c.active_layer, point, || f.decoration_at(c, point));
        let id = match hit {
            Some(LayerHit::Annotation { index, .. }) => {
                return Ok(Some(DecorationId::Annotation(index).element_id()));
            }
            Some(LayerHit::Element(id)) => id,
            // A map chart has no size legend (#798).
            Some(LayerHit::SizeLegend(_)) | None => return Ok(None),
        };
        let Some(key) = f.decoration_id(id) else {
            return Ok(None);
        };
        if key == DecorationId::DataArea
            && c.decorations.selected != Some(key.clone())
            && !on_edge_band(f.annotation_space().plot, point)
        {
            return Ok(None);
        }
        Ok(Some(key.element_id()))
    }

    /// Select a decoration by the id `hitTest` reported, or none; an
    /// `"annotation_<n>"` id selects that drawn annotation.
    fn select_decoration(&mut self, target: Option<String>) -> Result<(), JsValue> {
        let selected = match target {
            Some(name) => Some(
                self.drawn_annotation(&name)
                    .map(DecorationId::Annotation)
                    .or_else(|| {
                        self.s
                            .frame
                            .decoration_ids()
                            .find(|(_, id)| id.element_id() == name)
                            .map(|(_, id)| id)
                    })
                    .ok_or_else(|| web_error("not_found", "unknown decoration"))?,
            ),
            None => None,
        };
        let tick = self.next_selection_tick()?;
        self.edit(|config| {
            config.selected = None;
            config.decorations.selected = selected;
        })?;
        // A selection call, also when the decoration was selected already.
        self.mark_selection(tick);
        self.s.drag_snap.release();
        Ok(())
    }

    /// Put decoration `id` back where the layout places it. Returns whether
    /// the document changed.
    fn reset_decoration_position(&mut self, id: &str) -> Result<bool, JsValue> {
        if self.drawn_annotation(id).is_some() {
            return Err(web_error(
                "wrong_kind",
                "an annotation has no decoration offset: move it with dragAnnotation",
            ));
        }
        let key = self
            .s
            .frame
            .decoration_ids()
            .find(|(_, key)| key.element_id() == id)
            .map(|(_, key)| key)
            .ok_or_else(|| web_error("not_found", "unknown decoration"))?;
        let mut next = self.config()?.clone();
        next.decorations.reset(&key);
        if &next == self.config()? {
            return Ok(false);
        }
        self.adopt(next)?;
        Ok(true)
    }

    /// Pointer press at a physical canvas point: a resize handle of the
    /// selection wins, then the decoration or annotation `hitTest` finds is
    /// selected and dragged by `onMove`; a press on the map pans it. Returns
    /// whether a decoration or annotation is selected.
    fn on_press(&mut self, x: f32, y: f32) -> Result<bool, JsValue> {
        // Every press is a selection call: it keeps, selects or clears a
        // decoration, so a pick begun before it never applies over it.
        let tick = self.next_selection_tick()?;
        let pressed = self.press_at(x, y);
        self.mark_selection(tick);
        pressed
    }

    fn press_at(&mut self, x: f32, y: f32) -> Result<bool, JsValue> {
        let point = self.document_point(x, y);
        self.s.press = None;
        if let Some(selected) = self.selected_target()
            && let Some(handle) = self.handle_at(&selected, point)
        {
            self.begin_gesture();
            self.s.press = Some(Press::Element(selected, Some(handle)));
            return Ok(true);
        }
        match self.probe(point)? {
            Some(id) => {
                self.select_decoration(Some(id.clone()))?;
                self.begin_gesture();
                self.s.press = Some(Press::Element(id, None));
                Ok(true)
            }
            None => {
                self.edit(|config| config.decorations.selected = None)?;
                self.s.drag_snap.release();
                self.s.press = Some(Press::Pan);
                Ok(false)
            }
        }
    }

    /// Pointer move by a physical canvas delta: drags what `onPress`
    /// pressed, or pans the map.
    fn on_move(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        match self.s.press.clone() {
            Some(Press::Element(target, handle)) => {
                let [dx, dy] = self.document_delta(dx, dy);
                self.drag_target(&target, dx, dy, handle)?;
                Ok(())
            }
            Some(Press::Pan) => self.pan(dx, dy),
            None => Ok(()),
        }
    }

    fn on_release(&mut self) {
        self.s.press = None;
        self.s.dragging = false;
        self.s.drag_snap = renderer::layout::DragSnap::off();
    }

    fn set_snap_modifier(&mut self, held: bool) {
        if self.s.snap_modifier == held {
            return;
        }
        self.s.snap_modifier = held;
        self.s.drag_snap.set_enabled(!held && self.s.dragging);
    }

    /// Move decoration (or annotation) `target`, or its resize `handle`, by
    /// a physical canvas delta; returns whether the document changed.
    fn drag_decoration(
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

    /// Move a label by a physical canvas delta (`mapDragLabel`).
    fn drag_label(&mut self, feature: MapFeature, dx: f32, dy: f32) -> Result<bool, JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        let [dx, dy] = self.document_delta(dx, dy);
        let frame = Arc::clone(&self.s.frame);
        let labelled = self
            .config()?
            .layers
            .iter()
            .any(|s| s.layer == feature.layer && s.label.is_some());
        if !labelled {
            return Ok(false);
        }
        let moved = self.edit(|config| frame.drag_label(config, feature, dx, dy))?;
        Ok(matches!(moved, Some(renderer::layout::NudgeResult::Moved)))
    }

    /// Set the layer that receives pointer interaction (`"Base"` or
    /// `"Annotations"`); returns the stored layer.
    fn set_active_layer(&mut self, layer: JsValue) -> Result<JsValue, JsValue> {
        let layer: LayerRef =
            serde_json::from_str(&crate::web::convert::value_text(&layer, "layer")?)
                .map_err(js_err)?;
        let stored = match layer {
            LayerRef::Annotations => LayerRef::Annotations,
            _ => LayerRef::Base,
        };
        let mut next = self.config()?.clone();
        if next.active_layer != stored {
            next.active_layer = stored;
            next.decorations.selected = None;
            self.adopt(next)?;
        }
        to_js(&stored)
    }

    /// The drawn annotations, as a radial chart lists them.
    fn annotations(&self) -> Result<JsValue, JsValue> {
        let k = self.surface_scale();
        let px = |r: renderer::layout::RectF| vec![r.x * k, r.y * k, r.width * k, r.height * k];
        let map = self.s.annotations.annotations();
        let items = &self.config()?.annotations.items;
        let selected =
            AnnotationLayer::selected_index(self.config()?.decorations.selected.as_ref());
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

    fn hit_annotation(&self, x: f32, y: f32) -> Option<String> {
        let map = self.s.annotations.annotations();
        let id = map.hit_test(self.document_point(x, y))?;
        let index = map.element(id)?.index;
        self.config()
            .ok()?
            .annotations
            .items
            .get(index)
            .map(|item| item.id.clone())
    }

    fn select_annotation(&mut self, id: Option<String>) -> Result<(), JsValue> {
        let selected = match id {
            Some(id) => Some(DecorationId::Annotation(crate::annotation_at(
                &self.config()?.annotations.items,
                &id,
            )?)),
            None => None,
        };
        let tick = self.next_selection_tick()?;
        let mut next = self.config()?.clone();
        next.decorations.selected = selected;
        next.selected = None;
        self.adopt(next)?;
        // A selection call, also when the annotation was selected already.
        self.mark_selection(tick);
        Ok(())
    }

    fn selected_annotation(&self) -> Option<String> {
        let config = self.config().ok()?;
        AnnotationLayer::selected_index(config.decorations.selected.as_ref())
            .and_then(|index| config.annotations.items.get(index))
            .map(|item| item.id.clone())
    }

    fn annotation_ids(&self) -> js_sys::Array {
        let array = js_sys::Array::new();
        let items = self.config().map(|c| c.annotations.items.as_slice());
        for item in items.unwrap_or_default() {
            array.push(&JsValue::from_str(&item.id));
        }
        array
    }

    fn annotation_handle(&self, id: &str, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let index = crate::annotation_at(&self.config()?.annotations.items, id)?;
        Ok(self.annotation_handle_at(index, self.document_point(x, y)))
    }

    fn annotation_vertex(&self, id: &str, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let index = crate::annotation_at(&self.config()?.annotations.items, id)?;
        let map = self.s.annotations.annotations();
        Ok(map
            .find(index)
            .and_then(|hit| map.hit_vertex(hit, self.document_point(x, y)))
            .map(|i| format!("v{i}")))
    }

    fn drag_annotation(
        &mut self,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        let index = crate::annotation_at(&self.config()?.annotations.items, id)?;
        let [dx, dy] = self.document_delta(dx, dy);
        self.drag_annotation_at(index, dx, dy, handle)
    }

    fn add_annotation(&mut self, item: JsValue) -> Result<String, JsValue> {
        let mut item: renderer::Annotation = from_js(&item, "annotation")?;
        let mut next = self.config()?.clone();
        let id = crate::claim_annotation_id(&next.annotations.items, &mut item, None)?;
        next.annotations.items.try_reserve(1).map_err(js_err)?;
        next.annotations.items.push(item);
        self.adopt(next)?;
        Ok(id)
    }

    fn add_corner_note(&mut self, text: JsValue, corner: &str) -> Result<String, JsValue> {
        let text: renderer::text::RichText = from_js(&text, "text")?;
        let corner: renderer::NoteAlign =
            serde_json::from_value(serde_json::Value::String(corner.into()))
                .map_err(|_| web_error("invalid_argument", "unknown note corner"))?;
        let mut next = self.config()?.clone();
        let index = next.annotations.add_corner_note(text, corner);
        let items = &mut next.annotations.items;
        let mut note = items.remove(index);
        let id = crate::claim_annotation_id(items, &mut note, None)?;
        items.insert(index, note);
        self.adopt(next)?;
        Ok(id)
    }

    fn set_annotation(&mut self, id: &str, item: JsValue) -> Result<(), JsValue> {
        let mut item: renderer::Annotation = from_js(&item, "annotation")?;
        let mut next = self.config()?.clone();
        let index = crate::annotation_at(&next.annotations.items, id)?;
        crate::claim_annotation_id(&next.annotations.items, &mut item, Some(index))?;
        next.annotations.items[index] = item;
        self.adopt(next)
    }

    fn remove_annotation(&mut self, id: &str) -> Result<(), JsValue> {
        let mut next = self.config()?.clone();
        let index = crate::annotation_at(&next.annotations.items, id)?;
        next.annotations.items.remove(index);
        next.decorations.selected = match next.decorations.selected.take() {
            Some(DecorationId::Annotation(i)) if i == index => None,
            Some(DecorationId::Annotation(i)) if i > index => Some(DecorationId::Annotation(i - 1)),
            other => other,
        };
        self.adopt(next)
    }

    fn set_annotations_visible(&mut self, visible: bool) -> Result<(), JsValue> {
        let mut next = self.config()?.clone();
        next.annotations.visible = visible;
        self.adopt(next)
    }

    /// The `Anchor` at a physical canvas point for `"Ratio"`; a map has no
    /// data anchors until its coordinate axes (phase 4 of #699), so
    /// `"Data"` answers `null`.
    fn pointer_to_anchor(&self, x: f32, y: f32, kind: &str) -> Result<JsValue, JsValue> {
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

    fn annotation_warnings(&self) -> Result<JsValue, JsValue> {
        crate::annotation_warnings_json(
            self.s.annotations.render_warnings(),
            &self.config()?.annotations.items,
        )
    }

    fn annotation_preview(&self, item: JsValue) -> Result<JsValue, JsValue> {
        let item = <renderer::WindowedRenderer<'static> as crate::web::DecorationsPage>::web_parse_annotation(&json_text(&item, "annotation")?)?;
        let placed = crate::radial_annotation_preview(
            &item,
            *self.s.annotations.annotations().space(),
            self.surface_scale(),
        );
        to_js(&crate::annotation_preview_value(&item, placed))
    }

    /// The selection clock's next tick; refused once the counter is
    /// exhausted, before anything changes.
    fn next_selection_tick(&self) -> Result<u64, JsValue> {
        self.s
            .selection_clock
            .checked_add(1)
            .ok_or_else(|| web_error("counter_exhausted", "the map selection clock is exhausted"))
    }

    /// Record that a call other than a pick set the selection at `tick`
    /// (from `next_selection_tick` before the call changed anything).
    fn mark_selection(&mut self, tick: u64) {
        self.s.selection_clock = self.s.selection_clock.max(tick);
        self.s.selection_at = self.s.selection_clock;
    }

    fn clear_selection(&mut self) -> Result<(), JsValue> {
        // A clear overtakes a pick in flight even when nothing was
        // selected: the pick was asked for before "nothing selected".
        let tick = self.next_selection_tick()?;
        self.edit(|config| {
            config.decorations.selected = None;
            config.selected = None;
        })?;
        self.mark_selection(tick);
        self.s.drag_snap.release();
        Ok(())
    }

    /// Step the feature selection (`MapChartMut::step_selection`): `dx`
    /// steps features in the layer, `dy` layers. Returns whether it moved.
    fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool, JsValue> {
        // The renderer steps its stored document itself, so the adopted
        // document below matches the stored one: the step marks the
        // selection itself, and like a clear overtakes a pick in flight
        // even when it does not move.
        let tick = self.next_selection_tick()?;
        let moved = self
            .renderer
            .map_chart(self.s.map)
            .and_then(|mut chart| chart.step_selection(&self.archive.ranges, dx, dy))
            .map_err(js_err)?;
        if moved {
            let config = self.config()?.clone();
            self.adopt(config)?;
        }
        self.mark_selection(tick);
        Ok(moved)
    }

    /// The selected feature with its layer name and attributes, or `null`.
    fn selection(&self) -> Result<JsValue, JsValue> {
        let value = self
            .config()?
            .selected
            .map(|feature| feature_value(&self.archive.ranges, feature));
        to_js(&value)
    }

    fn has_selection(&self) -> bool {
        self.config()
            .is_ok_and(|c| c.decorations.selected.is_some() || c.selected.is_some())
    }

    /// The camera as `{ lon, lat, zoom }`.
    fn camera(&self) -> Result<JsValue, JsValue> {
        to_js(&self.config()?.camera)
    }

    /// Set the camera; refused, changing nothing, outside the Mercator
    /// square or the zoom range.
    fn set_camera(&mut self, lon: f64, lat: f64, zoom: f64) -> Result<(), JsValue> {
        let mut next = self.config()?.clone();
        next.camera = renderer::MapCamera::new(lon, lat, zoom);
        self.adopt(next)
    }
}

impl MapCtx<'_> {
    fn surface_scale(&self) -> f32 {
        super::radial_scale(self.surface.size(), self.s.size)
    }
    fn document_point(&self, x: f32, y: f32) -> [f32; 2] {
        let k = self.surface_scale();
        [x / k, y / k]
    }
    fn document_delta(&self, dx: f32, dy: f32) -> [f32; 2] {
        self.document_point(dx, dy)
    }
    fn selected_target(&self) -> Option<String> {
        self.config()
            .ok()?
            .decorations
            .selected
            .as_ref()
            .map(DecorationId::element_id)
    }
    /// Start a pointer gesture: drags snap until `onRelease`, within the
    /// same reach on screen at every surface scale.
    fn begin_gesture(&mut self) {
        self.s.dragging = true;
        self.s.drag_snap = renderer::layout::DragSnap::new(self.surface_scale());
        self.s.drag_snap.set_enabled(!self.s.snap_modifier);
    }
    fn drawn_annotation(&self, target: &str) -> Option<usize> {
        self.s
            .annotations
            .annotations()
            .entries()
            .find(|(_, e)| e.id().element_id() == target)
            .map(|(_, e)| e.index)
    }
    fn handle_at(&self, target: &str, point: [f32; 2]) -> Option<String> {
        if let Some(index) = self.drawn_annotation(target) {
            return self.annotation_handle_at(index, point);
        }
        let id = self.s.frame.decorations().find(target)?;
        self.s
            .frame
            .decoration_resize_handle(self.config().ok()?, id, point)
            .map(|h| format!("{h:?}"))
    }
    fn resize_handle(&self, target: &str, x: f32, y: f32) -> Option<String> {
        self.handle_at(target, self.document_point(x, y))
    }
    fn annotation_handle_at(&self, index: usize, point: [f32; 2]) -> Option<String> {
        let map = self.s.annotations.annotations();
        let id = map.find(index)?;
        map.hit_resize_handle(id, point).map(|h| format!("{h:?}"))
    }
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
        let id = self
            .s
            .frame
            .decorations()
            .find(target)
            .ok_or_else(|| web_error("not_found", "unknown decoration"))?;
        let handle = handle.map(|name| resize_handle(&name)).transpose()?;
        let mut next = self.config()?.clone();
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
        self.adopt(next)?;
        Ok(true)
    }
    fn drag_annotation_at(
        &mut self,
        index: usize,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        let id = self
            .s
            .annotations
            .annotations()
            .find(index)
            .ok_or_else(|| web_error("stale", "annotation is not drawn in the current frame"))?;
        let map = self.s.annotations.annotations();
        let mut next = self.config()?.clone();
        let result =
            if let Some(vertex) = handle.as_deref().and_then(crate::web::vertex_handle_index) {
                map.drag_vertex(&mut next.annotations, id, vertex, dx, dy)
            } else if let Some(name) = handle {
                map.resize_by(&mut next.annotations, id, resize_handle(&name)?, dx, dy)
            } else {
                map.drag_snapped(&mut next.annotations, id, dx, dy, &mut self.s.drag_snap)
            };
        if result != Some(renderer::layout::NudgeResult::Moved) {
            return Ok(false);
        }
        self.adopt(next)?;
        Ok(true)
    }
    /// The map document, as the renderer stores it.
    fn config(&self) -> Result<&MapConfig, JsValue> {
        self.renderer
            .map_chart_ref(self.s.map)
            .map(|chart| chart.config())
            .map_err(js_err)
    }
    /// Edit the stored document in place, validated before it changes,
    /// and prepare it again.
    fn edit<R>(&mut self, edit: impl FnOnce(&mut MapConfig) -> R) -> Result<R, JsValue> {
        let mut next = self.config()?.clone();
        let result = edit(&mut next);
        self.adopt(next)?;
        Ok(result)
    }
    /// Store `next` and prepare it at `size` and `scale`; on failure the
    /// previous document stays.
    fn try_document(
        &mut self,
        next: MapConfig,
        size: (u32, u32),
        scale: f32,
        guides: renderer::layout::SnapGuides,
    ) -> Result<(Arc<MapFrame>, Arc<BoundedAnnotationFrame>), JsValue> {
        let previous = self.config()?.clone();
        // Every document change but a camera move (or none, a resize)
        // overtakes the picks in flight, whatever it does to the selection.
        let camera_only = {
            let mut probe = previous.clone();
            probe.camera = next.camera;
            probe == next
        };
        let tick = self.next_selection_tick()?;
        self.renderer
            .map_chart(self.s.map)
            .and_then(|mut chart| chart.set_config(next))
            .map_err(js_err)?;
        let prepared = prepare(
            self.renderer,
            self.s.map,
            &self.archive.ranges,
            size,
            scale,
            guides,
        );
        if prepared.is_err() {
            self.renderer
                .map_chart(self.s.map)
                .and_then(|mut chart| chart.set_config(previous))
                .map_err(js_err)?;
        } else if !camera_only {
            self.mark_selection(tick);
        }
        prepared
    }
    /// Validate and prepare an edited document, then adopt it.
    fn adopt(&mut self, next: MapConfig) -> Result<(), JsValue> {
        let scale = self.surface_scale();
        let (frame, annotations) =
            self.try_document(next, self.s.size, scale, self.s.drag_snap.guides())?;
        self.s.frame = frame;
        self.s.annotations = annotations;
        Ok(())
    }
}

/// A resize handle's compass name.
fn resize_handle(name: &str) -> Result<renderer::resize::ResizeHandle, JsValue> {
    use renderer::resize::ResizeHandle::*;
    [N, S, W, E, NW, NE, SW, SE]
        .into_iter()
        .find(|h| format!("{h:?}") == name)
        .ok_or_else(|| web_error("invalid_argument", "unknown resize handle"))
}

/// The map frame and its annotation layer for the stored document, its
/// tiles read from `ranges`, with the snap guides of the drag in progress.
fn prepare(
    renderer: &mut Renderer,
    map: MapChartId,
    ranges: &PmTilesRanges,
    size: (u32, u32),
    scale: f32,
    guides: renderer::layout::SnapGuides,
) -> Result<(Arc<MapFrame>, Arc<BoundedAnnotationFrame>), JsValue> {
    let mut chart = renderer.map_chart(map).map_err(js_err)?;
    let frame = chart
        .prepare_with_guides(ranges, size, scale, guides)
        .map_err(js_err)?;
    let annotations = chart
        .prepare_annotations_with_guides(&frame, guides)
        .map_err(js_err)?;
    Ok((frame, annotations))
}

#[wasm_bindgen]
impl FiggyPage {
    /// The map document as an object (`FiggyMapDocument`).
    #[wasm_bindgen(js_name = mapGetDocument, unchecked_return_type = "FiggyMapDocument")]
    pub fn map_get_document(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.map(chart)?.get_document()
    }

    /// The map document as JSON text, the saved form `setDocumentJson`
    /// reads back.
    #[wasm_bindgen(js_name = mapGetDocumentJson)]
    pub fn map_get_document_json(&mut self, chart: &str) -> Result<String, JsValue> {
        self.map(chart)?.get_document_json()
    }

    /// Replace the document with `document` (an object) at logical size
    /// `width` x `height`; the old document stays on failure.
    #[wasm_bindgen(js_name = mapSetDocument)]
    pub fn map_set_document(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyMapDocument")] document: JsValue,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        let text = json_text(&document, "document")?;
        self.map(chart)?.set_document_text(&text, width, height)
    }

    /// [`Self::map_set_document`] from JSON text.
    #[wasm_bindgen(js_name = mapSetDocumentJson)]
    pub fn map_set_document_json(
        &mut self,
        chart: &str,
        text: &str,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        self.map(chart)?.set_document_text(text, width, height)
    }

    /// The camera as `{ lon, lat, zoom }`.
    #[wasm_bindgen(js_name = mapCamera, unchecked_return_type = "FiggyMapCamera")]
    pub fn map_camera(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.map(chart)?.camera()
    }

    /// Set the camera; refused, changing nothing, outside the Mercator
    /// square or zoom 0 to 31.
    #[wasm_bindgen(js_name = mapSetCamera)]
    pub fn map_set_camera(
        &mut self,
        chart: &str,
        lon: f64,
        lat: f64,
        zoom: f64,
    ) -> Result<(), JsValue> {
        self.map(chart)?.set_camera(lon, lat, zoom)
    }

    /// Pan the map by a physical canvas delta.
    #[wasm_bindgen(js_name = mapPan)]
    pub fn map_pan(&mut self, chart: &str, dx: f32, dy: f32) -> Result<(), JsValue> {
        self.map(chart)?.pan(dx, dy)
    }

    /// Zoom by `factor` (2 is one level in) about a physical canvas point.
    #[wasm_bindgen(js_name = mapZoomAt)]
    pub fn map_zoom_at(&mut self, chart: &str, x: f32, y: f32, factor: f64) -> Result<(), JsValue> {
        self.map(chart)?.zoom_at(x, y, factor)
    }

    /// The selected feature with its layer name and attributes, or `null`.
    #[wasm_bindgen(js_name = mapSelection, unchecked_return_type = "FiggyMapFeature | null")]
    pub fn map_selection(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.map(chart)?.selection()
    }

    /// Step the feature selection: `dx` features within the layer, `dy`
    /// layers (`MapChartMut::step_selection`). Returns whether it moved.
    #[wasm_bindgen(js_name = mapStepSelection)]
    pub fn map_step_selection(&mut self, chart: &str, dx: i32, dy: i32) -> Result<bool, JsValue> {
        self.map(chart)?.step_selection(dx, dy)
    }

    /// Clear the feature and decoration selections.
    #[wasm_bindgen(js_name = mapClearSelection)]
    pub fn map_clear_selection(&mut self, chart: &str) -> Result<(), JsValue> {
        self.map(chart)?.clear_selection()
    }

    /// `true` while a feature, a decoration or an annotation is selected.
    #[wasm_bindgen(js_name = mapHasSelection)]
    pub fn map_has_selection(&mut self, chart: &str) -> Result<bool, JsValue> {
        Ok(self.map(chart)?.has_selection())
    }

    /// Bounds and resize handles of every decoration, in physical canvas
    /// pixels: `[{ id, rect, handles }]`.
    #[wasm_bindgen(js_name = mapDecorations, unchecked_return_type = "FiggyDecorationBox[]")]
    pub fn map_decorations(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.map(chart)?.decorations()
    }

    /// The decoration or annotation a press at a physical canvas point
    /// would select, or `undefined` (a press there pans the map).
    #[wasm_bindgen(js_name = mapHitTest)]
    pub fn map_hit_test(&mut self, chart: &str, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        self.map(chart)?.hit_test(x, y)
    }

    /// Select a decoration by the id `hitTest` reported, or none.
    #[wasm_bindgen(js_name = mapSelectDecoration)]
    pub fn map_select_decoration(
        &mut self,
        chart: &str,
        target: Option<String>,
    ) -> Result<(), JsValue> {
        self.map(chart)?.select_decoration(target)
    }

    /// Put decoration `id` back where the layout places it.
    #[wasm_bindgen(js_name = mapResetDecorationPosition)]
    pub fn map_reset_decoration_position(
        &mut self,
        chart: &str,
        id: &str,
    ) -> Result<bool, JsValue> {
        self.map(chart)?.reset_decoration_position(id)
    }

    /// The compass name of `target`'s resize handle under a point.
    #[wasm_bindgen(js_name = mapResizeHandle)]
    pub fn map_resize_handle(
        &mut self,
        chart: &str,
        target: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        Ok(self.map(chart)?.resize_handle(target, x, y))
    }

    /// Move decoration (or annotation) `target`, or its resize `handle`.
    #[wasm_bindgen(js_name = mapDragDecoration)]
    pub fn map_drag_decoration(
        &mut self,
        chart: &str,
        target: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.map(chart)?.drag_decoration(target, dx, dy, handle)
    }

    /// Move the label of feature `feature` of layer `layer` by a physical
    /// canvas delta (#699 phase 5): a host finds it with `mapHover` or
    /// `mapPick`, whose answer has `label: true` on a label's text. Returns
    /// `false` when no style of the layer draws labels.
    #[wasm_bindgen(js_name = mapDragLabel)]
    pub fn map_drag_label(
        &mut self,
        chart: &str,
        layer: u32,
        feature: u32,
        dx: f32,
        dy: f32,
    ) -> Result<bool, JsValue> {
        self.map(chart)?
            .drag_label(MapFeature::new(layer, feature), dx, dy)
    }

    /// Pointer press at a physical canvas point.
    #[wasm_bindgen(js_name = mapOnPress)]
    pub fn map_on_press(&mut self, chart: &str, x: f32, y: f32) -> Result<bool, JsValue> {
        self.map(chart)?.on_press(x, y)
    }

    /// Pointer move by a physical canvas delta.
    #[wasm_bindgen(js_name = mapOnMove)]
    pub fn map_on_move(&mut self, chart: &str, dx: f32, dy: f32) -> Result<(), JsValue> {
        self.map(chart)?.on_move(dx, dy)
    }

    /// Pointer release: ends the gesture.
    #[wasm_bindgen(js_name = mapOnRelease)]
    pub fn map_on_release(&mut self, chart: &str) -> Result<(), JsValue> {
        self.map(chart)?.on_release();
        Ok(())
    }

    /// Hold or release the snap modifier (Alt / Option).
    #[wasm_bindgen(js_name = mapSetSnapModifier)]
    pub fn map_set_snap_modifier(&mut self, chart: &str, held: bool) -> Result<(), JsValue> {
        self.map(chart)?.set_snap_modifier(held);
        Ok(())
    }

    /// Set the layer that receives pointer interaction.
    #[wasm_bindgen(js_name = mapSetActiveLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn map_set_active_layer(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyLayerRef")] layer: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.map(chart)?.set_active_layer(layer)
    }

    /// The layer that receives pointer interaction.
    #[wasm_bindgen(js_name = mapActiveLayer, unchecked_return_type = "FiggyLayerRef")]
    pub fn map_active_layer(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        let ctx = self.map(chart)?;
        to_js(&ctx.config()?.active_layer)
    }

    /// The drawn annotations.
    #[wasm_bindgen(js_name = mapAnnotations, unchecked_return_type = "FiggyDrawnAnnotation[]")]
    pub fn map_annotations(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.map(chart)?.annotations()
    }

    /// The id of the topmost drawn annotation under a point.
    #[wasm_bindgen(js_name = mapHitAnnotation)]
    pub fn map_hit_annotation(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        Ok(self.map(chart)?.hit_annotation(x, y))
    }

    /// Select annotation `id`, or none.
    #[wasm_bindgen(js_name = mapSelectAnnotation)]
    pub fn map_select_annotation(
        &mut self,
        chart: &str,
        id: Option<String>,
    ) -> Result<(), JsValue> {
        self.map(chart)?.select_annotation(id)
    }

    /// The id of the selected annotation, or `undefined`.
    #[wasm_bindgen(js_name = mapSelectedAnnotation)]
    pub fn map_selected_annotation(&mut self, chart: &str) -> Result<Option<String>, JsValue> {
        Ok(self.map(chart)?.selected_annotation())
    }

    /// The `id` of every annotation, in drawing order.
    #[wasm_bindgen(js_name = mapAnnotationIds, unchecked_return_type = "string[]")]
    pub fn map_annotation_ids(&mut self, chart: &str) -> Result<js_sys::Array, JsValue> {
        Ok(self.map(chart)?.annotation_ids())
    }

    /// The compass name of annotation `id`'s handle under a point.
    #[wasm_bindgen(js_name = mapAnnotationHandle)]
    pub fn map_annotation_handle(
        &mut self,
        chart: &str,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.map(chart)?.annotation_handle(id, x, y)
    }

    /// The vertex handle (`"v<i>"`) of polygon annotation `id` under a
    /// point.
    #[wasm_bindgen(js_name = mapAnnotationVertex)]
    pub fn map_annotation_vertex(
        &mut self,
        chart: &str,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.map(chart)?.annotation_vertex(id, x, y)
    }

    /// Move annotation `id`, or one of its handles.
    #[wasm_bindgen(js_name = mapDragAnnotation)]
    pub fn map_drag_annotation(
        &mut self,
        chart: &str,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.map(chart)?.drag_annotation(id, dx, dy, handle)
    }

    /// Append an `Annotation` object and return its id.
    #[wasm_bindgen(js_name = mapAddAnnotation)]
    pub fn map_add_annotation(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<String, JsValue> {
        self.map(chart)?.add_annotation(item)
    }

    /// Append a text note at the map's `corner`.
    #[wasm_bindgen(js_name = mapAddCornerNote)]
    pub fn map_add_corner_note(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyRichText")] text: JsValue,
        corner: &str,
    ) -> Result<String, JsValue> {
        self.map(chart)?.add_corner_note(text, corner)
    }

    /// Replace annotation `id`.
    #[wasm_bindgen(js_name = mapSetAnnotation)]
    pub fn map_set_annotation(
        &mut self,
        chart: &str,
        id: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<(), JsValue> {
        self.map(chart)?.set_annotation(id, item)
    }

    /// Remove annotation `id`.
    #[wasm_bindgen(js_name = mapRemoveAnnotation)]
    pub fn map_remove_annotation(&mut self, chart: &str, id: &str) -> Result<(), JsValue> {
        self.map(chart)?.remove_annotation(id)
    }

    /// Show or hide the whole annotation layer.
    #[wasm_bindgen(js_name = mapSetAnnotationsVisible)]
    pub fn map_set_annotations_visible(
        &mut self,
        chart: &str,
        visible: bool,
    ) -> Result<(), JsValue> {
        self.map(chart)?.set_annotations_visible(visible)
    }

    /// The `Anchor` at a physical canvas point.
    #[wasm_bindgen(js_name = mapPointerToAnchor, unchecked_return_type = "FiggyAnchor | null")]
    pub fn map_pointer_to_anchor(
        &mut self,
        chart: &str,
        x: f32,
        y: f32,
        kind: &str,
    ) -> Result<JsValue, JsValue> {
        self.map(chart)?.pointer_to_anchor(x, y, kind)
    }

    /// Annotations the current frame skipped, as `[{ index, reason }]`.
    #[wasm_bindgen(js_name = mapAnnotationWarnings, unchecked_return_type = "FiggyAnnotationWarning[]")]
    pub fn map_annotation_warnings(&mut self, chart: &str) -> Result<JsValue, JsValue> {
        self.map(chart)?.annotation_warnings()
    }

    /// Where an annotation not in the document yet would be drawn.
    #[wasm_bindgen(js_name = mapAnnotationPreview, unchecked_return_type = "FiggyAnnotationPreview")]
    pub fn map_annotation_preview(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyAnnotation")] item: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.map(chart)?.annotation_preview(item)
    }
}

/// A link between a map chart and a chart on the page (#699 phase 4),
/// returned by `linkMap` and given back to `unlinkMap`. It holds the
/// renderer's link id only; removing either chart ends the link.
#[wasm_bindgen]
pub struct FiggyMapLink {
    link: renderer::MapLinkId,
}

/// The options of `linkMap`: which side sets the view, the chart's layer,
/// and whether map pixels stay square.
#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct LinkOptions {
    owner: Option<String>,
    layer: Option<renderer::LayerRef>,
    aspect: Option<bool>,
}

#[wasm_bindgen]
impl FiggyPage {
    /// Links map chart `map` and chart `chart` (#699 phase 4): one view,
    /// set by the side the host edited last, with `options.owner`
    /// (`"map"`, the default, or `"chart"`) setting it now and when both
    /// moved. `options.layer` is the chart's plot (`"Base"`, the default,
    /// `{ "Overlay": n }` or `{ "Subplot": i }`, as for `setActiveLayer`);
    /// `options.aspect` (default `true`) keeps map pixels square. The map
    /// must have the chart's document size, so both canvases draw the
    /// same place; refused with `map_link` otherwise, and for what
    /// `Renderer::link_map` refuses.
    #[wasm_bindgen(js_name = linkMap)]
    pub fn link_map(
        &mut self,
        map: &str,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyMapLinkOptions | undefined")] options: JsValue,
    ) -> Result<FiggyMapLink, JsValue> {
        let options: LinkOptions = if options.is_undefined() || options.is_null() {
            LinkOptions::default()
        } else {
            from_js(&options, "options")?
        };
        let owner = match options.owner.as_deref() {
            None | Some("map") => renderer::LinkOwner::Map,
            Some("chart") => renderer::LinkOwner::Chart,
            Some(other) => {
                return Err(web_error(
                    "invalid_argument",
                    format!("owner is \"map\" or \"chart\", not \"{other}\""),
                ));
            }
        };
        let chart_id = self.chart(chart)?.c.chart_id;
        let (map_id, size) = {
            let ctx = self.map(map)?;
            (ctx.s.map, ctx.s.size)
        };
        let document = self
            .renderer
            .chart(chart_id)
            .map_err(js_err)?
            .config()
            .document_area();
        if size != (document.width, document.height) {
            return Err(web_error(
                "map_link",
                format!(
                    "map '{map}' is {}x{} and chart '{chart}' {}x{}: a linked map has the chart's size",
                    size.0, size.1, document.width, document.height
                ),
            ));
        }
        let link = self
            .renderer
            .link_map(
                map_id,
                chart_id,
                options.layer.unwrap_or(renderer::LayerRef::Base),
                owner,
                options.aspect.unwrap_or(true),
            )
            .map_err(js_err)?;
        Ok(FiggyMapLink { link })
    }

    /// Ends `link`; refused with `map_link` once it has ended (or either
    /// chart was removed).
    #[wasm_bindgen(js_name = unlinkMap)]
    pub fn unlink_map(&mut self, link: &FiggyMapLink) -> Result<(), JsValue> {
        self.renderer.unlink_map(link.link).map_err(js_err)
    }

    /// Begin map chart `chart`'s PNG export at `scale ×` its logical size
    /// with its linked charts drawn over it: the step the JS page's
    /// `map(id).exportPngLinked` runs.
    #[wasm_bindgen(js_name = _beginMapExportPngLinked)]
    pub fn begin_map_export_png_linked(
        &mut self,
        chart: &str,
        scale: f32,
    ) -> Result<FiggyExportStep, JsValue> {
        let ctx = self.map(chart)?;
        let options = renderer::ExportOptions::document(scale);
        let step = ctx
            .renderer
            .map_chart(ctx.s.map)
            .and_then(|mut map| {
                map.begin_export_rgba_linked(&ctx.archive.ranges, ctx.s.size, options)
            })
            .map_err(js_err)?;
        Ok(FiggyExportStep::new(ExportState::from_raster(step)))
    }
}
