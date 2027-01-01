//! The map chart handle (#699): a map chart is registered by
//! [`Renderer::register_map_chart`] and reached only through its
//! [`MapChartId`] (G6), as a radial chart is through its own id. The
//! renderer owns the chart's document ([`MapConfig`]); the tiles are the
//! host's, lent as a [`MapSource`] to each call that reads them (G1).

use super::*;
use crate::map::{
    MapArena, MapCache, MapConfig, MapError, MapFeature, MapFrame, MapPipelines, MapSource,
};

/// A registered map chart (#699). Issued by [`Renderer::register_map_chart`];
/// no other chart call takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapChartId(pub(crate) ChartId);

/// The tiles of one archive, shared by the map charts that read it
/// (#699, #722). Issued by [`Renderer::register_map_archive`]; charts
/// registered on it with [`Renderer::register_map_chart_on`] share its
/// resident tiles in the tile arena, so a tile two charts draw is copied
/// into the arena once. It holds nothing itself: the tiles leave the arena
/// as it needs the space, as for a removed chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapArchiveId(pub(crate) ChartId);

/// One registered map chart: its document, its caches and the archive its
/// resident tiles are keyed by.
pub(super) struct MapEntry {
    pub(super) config: MapConfig,
    cache: MapCache,
    archive: ChartId,
    /// Moves on every edit of the document (the generation pattern): a
    /// map link ([`Renderer::link_map`]) compares it to tell which side
    /// moved since it last synced.
    pub(super) revision: RenderRevision,
    /// How much taller than wide the world is drawn: 1 unless a linked
    /// chart with its own aspect stretches the map (#699 phase 4). Renderer
    /// state, never part of the document.
    pub(super) stretch: f64,
}

impl MapEntry {
    /// Replaces the document and moves the revision.
    pub(super) fn replace(&mut self, config: MapConfig) -> Result<()> {
        self.revision = self.revision.successor("map chart revision")?;
        self.config = config;
        Ok(())
    }
}

/// The calls of one map chart (#699), from [`Renderer::map_chart`]. Every
/// call reads the document the renderer stores for the chart; the calls
/// that draw take the chart's tiles as a [`MapSource`].
pub struct MapChartMut<'r> {
    renderer: &'r mut Renderer,
    id: ChartId,
}

/// The read-only calls of one map chart, from [`Renderer::map_chart_ref`].
#[derive(Clone, Copy)]
pub struct MapChartRef<'r> {
    id: MapChartId,
    entry: &'r MapEntry,
}

impl std::fmt::Debug for MapChartRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapChartRef")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl<'r> MapChartRef<'r> {
    /// The chart's id.
    pub fn id(&self) -> MapChartId {
        self.id
    }

    /// The chart's document, as the renderer stores it.
    pub fn config(&self) -> &'r MapConfig {
        &self.entry.config
    }
}

impl std::fmt::Debug for MapChartMut<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapChartMut")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

fn validated(config: &MapConfig) -> Result<()> {
    config
        .validate()
        .map_err(|error| FiggyError::Map(MapError::Invalid(error)))
}

impl Renderer {
    /// Registers map chart `config` (#699) and returns its id: the renderer
    /// stores the document, validated first ([`MapConfig::validate`]).
    /// Nothing is drawn until [`MapChartMut::prepare`]. The first map chart
    /// creates the renderer's map pipelines. A map chart draws into RGBA8
    /// or BGRA8 targets, linear or sRGB; on another target format this is
    /// `FiggyError::Map(MapError::TargetFormat)`.
    ///
    /// The chart's tiles are its own in the tile arena; charts that read
    /// one archive share them when registered on it
    /// ([`Self::register_map_chart_on`]).
    pub fn register_map_chart(&mut self, config: MapConfig) -> Result<MapChartId> {
        let result = self.register_map_chart_unreported(config, None);
        self.reported(result)
    }

    /// Registers a map archive (#722): an id the map charts that read one
    /// archive are registered on ([`Self::register_map_chart_on`]), so a
    /// tile they draw is copied into the tile arena once and every one of
    /// them draws that copy. Every source lent to a chart on the archive
    /// must serve the same tiles: the arena knows a tile by the archive
    /// and the tile id only.
    pub fn register_map_archive(&mut self) -> Result<MapArchiveId> {
        let result = self.check_device().and_then(|()| self.issue_chart_id());
        self.reported(result.map(MapArchiveId))
    }

    /// [`Self::register_map_chart`] on `archive`: the chart shares the
    /// archive's resident tiles with the other charts registered on it. An
    /// archive of another renderer is `FiggyError::UnknownChart`.
    pub fn register_map_chart_on(
        &mut self,
        config: MapConfig,
        archive: MapArchiveId,
    ) -> Result<MapChartId> {
        let result = if archive.0.renderer_identity == self.renderer_identity
            && archive.0.sequence <= self.next_chart_id
        {
            self.register_map_chart_unreported(config, Some(archive.0))
        } else {
            Err(FiggyError::UnknownChart { id: archive.0 })
        };
        self.reported(result)
    }

    /// The next chart id, issued: a chart's or an archive's.
    pub(super) fn issue_chart_id(&mut self) -> Result<ChartId> {
        let sequence = self
            .next_chart_id
            .checked_add(1)
            .ok_or(FiggyError::CounterExhausted {
                counter: "chart id",
            })?;
        self.next_chart_id = sequence;
        Ok(ChartId {
            renderer_identity: self.renderer_identity,
            sequence,
        })
    }

    fn register_map_chart_unreported(
        &mut self,
        config: MapConfig,
        archive: Option<ChartId>,
    ) -> Result<MapChartId> {
        self.check_device_and_pool()?;
        validated(&config)?;
        self.ensure_map_pipelines()?;
        let id_value = self
            .next_chart_id
            .checked_add(1)
            .ok_or(FiggyError::CounterExhausted {
                counter: "chart id",
            })?;
        let pipelines = self
            .pipelines
            .map
            .as_ref()
            .ok_or(FiggyError::internal("the map pipelines were just created"))?;
        let cache = MapCache::new(self.renderer_device(), pipelines);
        let id = ChartId {
            renderer_identity: self.renderer_identity,
            sequence: id_value,
        };
        self.map_charts
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "map chart",
                reason: error.to_string(),
            })?;
        self.map_charts.insert(
            id,
            MapEntry {
                config,
                cache,
                archive: archive.unwrap_or(id),
                revision: RenderRevision::initial(self.renderer_identity),
                stretch: 1.0,
            },
        );
        self.next_chart_id = id_value;
        Ok(MapChartId(id))
    }

    /// The read-only calls of map chart `id`, for a caller that holds the
    /// renderer shared (as [`Self::radial_chart_ref`]).
    pub fn map_chart_ref(&self, id: MapChartId) -> Result<MapChartRef<'_>> {
        let entry = self
            .map_charts
            .get(&id.0)
            .ok_or(FiggyError::UnknownChart { id: id.0 })?;
        Ok(MapChartRef { id, entry })
    }

    /// The calls of map chart `id`.
    pub fn map_chart(&mut self, id: MapChartId) -> Result<MapChartMut<'_>> {
        if !self.map_charts.contains_key(&id.0) {
            return Err(FiggyError::UnknownChart { id: id.0 });
        }
        Ok(MapChartMut {
            renderer: self,
            id: id.0,
        })
    }

    /// Create the map pipelines for the renderer's target when they are
    /// missing: with the first map chart, and after a target change.
    pub(in crate::renderer) fn ensure_map_pipelines(&mut self) -> Result<()> {
        if self.pipelines.map.is_none() {
            let pipelines = MapPipelines::create(
                &self.device,
                self.pipeline_cache.as_ref(),
                self.surface_format,
                // Map frames are drawn into the host's pass (#986).
                self.host_sample_count,
            )?;
            self.pipelines.map = Some(pipelines);
        }
        Ok(())
    }
}

impl MapChartMut<'_> {
    /// The chart's handle.
    pub fn id(&self) -> MapChartId {
        MapChartId(self.id)
    }

    /// The chart's document, as the renderer stores it.
    pub fn config(&self) -> Result<&MapConfig> {
        self.renderer
            .map_charts
            .get(&self.id)
            .map(|entry| &entry.config)
            .ok_or(FiggyError::UnknownChart { id: self.id })
    }

    /// Replaces the document, validated first; a refused document changes
    /// nothing. The next prepare draws it, and a chart linked to the map
    /// follows at once.
    pub fn set_config(&mut self, config: MapConfig) -> Result<()> {
        let result = validated(&config)
            .and_then(|()| self.entry()?.replace(config))
            .and_then(|()| self.sync_links());
        self.renderer.reported(result)
    }

    /// Brings the charts linked to this map to its edited view (#699).
    fn sync_links(&mut self) -> Result<()> {
        self.renderer
            .sync_map_links(super::map_link::Side::Map(self.id))
    }

    /// Edits the document through `edit`, on a copy that replaces the
    /// document once it validates; a refused edit changes nothing. A pan
    /// or zoom is an edit of the camera, for example
    /// `map.edit_config(|c| c.camera.zoom += 0.5)`.
    pub fn edit_config<R>(&mut self, edit: impl FnOnce(&mut MapConfig) -> R) -> Result<R> {
        let result = self.config().cloned().and_then(|mut config| {
            let value = edit(&mut config);
            validated(&config)?;
            self.entry()?.replace(config)?;
            self.sync_links()?;
            Ok(value)
        });
        self.renderer.reported(result)
    }

    /// Steps the selection ([`MapConfig::selected`]) by `dx` features and
    /// `dy` layers. Feature ids are dense per layer, so the next feature is
    /// the next id, wrapping at the layer's [`MapSource::feature_count`];
    /// a source that does not know the count stops at id 0 and steps
    /// forward without wrapping. A layer step moves to the layer of the
    /// next (or previous) visible layer style, wrapping, at feature 0.
    /// Without a selection any step selects feature 0 of the first visible
    /// style's layer. `true` when the selection moved; nothing else is
    /// read, so no tile is touched.
    pub fn step_selection(&mut self, source: &dyn MapSource, dx: i32, dy: i32) -> Result<bool> {
        let result = self
            .config()
            .map(|config| (config.selected, step(config, source, dx, dy)));
        let (selected, next) = self.renderer.reported(result)?;
        let moved = next != selected;
        if moved {
            self.edit_config(|c| c.selected = next)?;
        }
        Ok(moved)
    }

    /// The key of the chart's resident tiles: its archive, or the chart
    /// itself when it was registered on none.
    fn archive(&self) -> Result<ChartId> {
        self.renderer
            .map_charts
            .get(&self.id)
            .map(|entry| entry.archive)
            .ok_or(FiggyError::UnknownChart { id: self.id })
    }

    fn entry(&mut self) -> Result<&mut MapEntry> {
        self.renderer
            .map_charts
            .get_mut(&self.id)
            .ok_or(FiggyError::UnknownChart { id: self.id })
    }

    /// The chart's document, its cache on the current map pipelines, the
    /// renderer's tile arena and the link's stretch, after every link of
    /// the chart synced ([`Renderer::link_map`]).
    fn state(
        &mut self,
    ) -> Result<(
        &MapConfig,
        &mut MapCache,
        &mut MapArena,
        f64,
        &crate::data_render::column_pool::ColumnPool,
    )> {
        self.renderer.health.check()?;
        self.renderer
            .sync_map_links(super::map_link::Side::Map(self.id))?;
        self.renderer.ensure_map_pipelines()?;
        let offscreen = self.renderer.self_drawn_offscreen();
        let renderer = &mut *self.renderer;
        if renderer.map_arena.is_none() {
            renderer.map_arena = Some(MapArena::new(renderer.renderer_device())?);
        }
        let pipelines = renderer
            .pipelines
            .map
            .as_ref()
            .ok_or(FiggyError::internal("the map pipelines were just ensured"))?;
        let entry = renderer
            .map_charts
            .get_mut(&self.id)
            .ok_or(FiggyError::UnknownChart { id: self.id })?;
        let arena = renderer
            .map_arena
            .as_mut()
            .ok_or(FiggyError::internal("the map arena was just created"))?;
        // Streaming is not extended to map value columns (rule 8, G5).
        if entry
            .config
            .layers
            .iter()
            .flat_map(|style| style.columns())
            .flatten()
            .any(|id| renderer.streaming_sources.contains_key(id))
        {
            return Err(FiggyError::InvalidConfig {
                field: "map layer style",
                kind: crate::RuleKind::StreamedMapColumn,
            });
        }
        entry.cache.use_pipelines(pipelines);
        entry.cache.offscreen = offscreen;
        Ok((
            &entry.config,
            &mut entry.cache,
            arena,
            entry.stretch,
            &renderer.pool,
        ))
    }

    /// Remove the chart with its document. Frames the host still holds stay
    /// valid; the chart's tiles leave the arena as it needs the space.
    pub fn remove(self) -> Result<()> {
        self.renderer.map_charts.remove(&self.id);
        self.renderer
            .forget_map_links(super::map_link::Side::Map(self.id));
        Ok(())
    }

    /// The chart at logical `size` and `scale`, its tiles read from
    /// `source`: the level is the camera's whole zoom, capped by the
    /// source's [`MapSource::max_level`] (deeper views overzoom it); the
    /// visible tiles not yet resident are copied once into the tile arena.
    /// A pending tile shows its nearest ancestor the source has, and
    /// [`MapFrame::pending_tiles`] counts it. The last frame is returned
    /// again while the document, size and scale are unchanged and it had
    /// no pending tile.
    ///
    /// Draw the frame with [`MapFrame::draw`] (or `draw_in`, `draw_to`)
    /// into a target of the renderer's format and sample count. Like every
    /// `prepare*`, outside a frame guard it first retires what earlier
    /// frames left.
    pub fn prepare(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        scale: f32,
    ) -> Result<Arc<MapFrame>> {
        self.prepare_with_guides(source, size, scale, crate::layout::SnapGuides::NONE)
    }

    /// [`Self::prepare`] with `guides`, the snap guides of the decoration
    /// drag in progress (a host's [`crate::layout::DragSnap::guides`],
    /// #440), drawn with the selected decoration's selection box; nothing
    /// without a selected decoration. Exports never draw them.
    pub fn prepare_with_guides(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        scale: f32,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<MapFrame>> {
        self.renderer.frame_prepare();
        let id = self.archive()?;
        let result = self
            .state()
            .and_then(|(config, cache, arena, stretch, pool)| {
                cache.prepare(
                    arena, id, config, source, pool, size, scale, stretch, guides,
                )
            });
        self.renderer.reported(result)
    }

    /// The annotation layer of the document ([`MapConfig::annotations`])
    /// over `frame`, a frame this chart prepared: its texture and its hit
    /// map, cached while the layer, the frame's size and the selection are
    /// unchanged. Draw it after the frame, into the same region
    /// (`draw_overlay`, `draw_overlay_in`, `draw_overlay_to`). Items anchor
    /// by ratio of the canvas or the data area, or at data coordinates
    /// read as (longitude, latitude) through the camera (#699 phase 4).
    pub fn prepare_annotations(
        &mut self,
        frame: &MapFrame,
    ) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        self.prepare_annotations_with_guides(frame, crate::layout::SnapGuides::NONE)
    }

    /// [`Self::prepare_annotations`] with `guides`, the snap guides of the
    /// annotation drag in progress, drawn with the selected annotation's
    /// selection box.
    pub fn prepare_annotations_with_guides(
        &mut self,
        frame: &MapFrame,
        guides: crate::layout::SnapGuides,
    ) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let result = self
            .state()
            .and_then(|(config, cache, _, _, _)| annotations(cache, config, frame, guides, true));
        self.renderer.reported(result)
    }

    /// Render the chart at logical `size` and `options.scale`, over
    /// `options.clear`, with four samples per pixel, and read it back as
    /// straight-alpha RGBA8. A map chart has one panel, so `options.scope`
    /// does not change the image. Pending tiles show their ancestors, as in
    /// a prepared frame.
    pub async fn export_rgba(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<RasterImage> {
        let id = self.archive()?;
        let (config, cache, arena, stretch, pool) = self.state()?;
        let frame = cache.build(
            arena,
            id,
            config,
            source,
            pool,
            size,
            options.scale,
            stretch,
            crate::layout::SnapGuides::NONE,
        )?;
        let layer = annotations(
            cache,
            config,
            &frame,
            crate::layout::SnapGuides::NONE,
            false,
        )?;
        cache.render_rgba(&frame, &layer, options.clear).await
    }

    /// [`Self::export_rgba`] in two halves (#722): draw and submit the
    /// export now, and return a ticket that reads it back without
    /// borrowing the renderer, so the source is lent only to this call. A
    /// map chart waits for no background compile, so this never returns
    /// [`crate::ExportStep::NotReady`].
    pub fn begin_export_rgba(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<crate::ExportStep> {
        let id = self.archive()?;
        let result = self
            .state()
            .and_then(|(config, cache, arena, stretch, pool)| {
                let frame = cache.build(
                    arena,
                    id,
                    config,
                    source,
                    pool,
                    size,
                    options.scale,
                    stretch,
                    crate::layout::SnapGuides::NONE,
                )?;
                let layer = annotations(
                    cache,
                    config,
                    &frame,
                    crate::layout::SnapGuides::NONE,
                    false,
                )?;
                cache.begin_rgba(&frame, &layer, options.clear)
            });
        Ok(crate::ExportStep::Submitted(
            self.renderer.reported(result)?,
        ))
    }

    /// [`Self::begin_export_rgba`] with the charts linked to the map
    /// ([`Renderer::link_map`], #699 phase 4) over it: the map, then each
    /// linked chart's document export at the same scale on a transparent
    /// background, in link order, each drawn at the origin and cut at the
    /// map's edges. Each chart exports the view the link gives it. While a
    /// chart's export waits for background compiles (a browser), this
    /// returns [`crate::ExportStep::NotReady`] and submits no map.
    ///
    /// The charts are composed over the map when the ticket is read, in
    /// straight-alpha RGBA8 as their exports are, one image at a time.
    pub fn begin_export_rgba_linked(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<crate::ExportStep> {
        let result = self.begin_linked(source, size, options);
        self.renderer.reported(result)
    }

    fn begin_linked(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<crate::ExportStep> {
        self.renderer
            .sync_map_links(super::map_link::Side::Map(self.id))?;
        let charts = self.renderer.linked_charts(self.id).count();
        let mut tickets = Vec::new();
        tickets
            .try_reserve_exact(charts)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "linked export tickets",
                reason: error.to_string(),
            })?;
        for index in 0..charts {
            let Some(chart) = self.renderer.linked_charts(self.id).nth(index) else {
                break;
            };
            let chart_options = crate::ExportOptions::document(options.scale);
            match self
                .renderer
                .begin_export_rgba(crate::ExportSource::Registered(chart), chart_options)?
            {
                crate::ExportStep::Submitted(ticket) => tickets.push(ticket),
                waiting => return Ok(waiting),
            }
        }
        match self.begin_export_rgba(source, size, options)? {
            crate::ExportStep::Submitted(map) => Ok(crate::ExportStep::Submitted(
                crate::ExportTicket::linked(map, tickets),
            )),
            waiting => Ok(waiting),
        }
    }

    /// [`Self::export_rgba`], polling the device on this thread until the
    /// readback completes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_rgba_blocking(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<RasterImage> {
        let id = self.archive()?;
        let result = self
            .state()
            .and_then(|(config, cache, arena, stretch, pool)| {
                let frame = cache.build(
                    arena,
                    id,
                    config,
                    source,
                    pool,
                    size,
                    options.scale,
                    stretch,
                    crate::layout::SnapGuides::NONE,
                )?;
                let layer = annotations(
                    cache,
                    config,
                    &frame,
                    crate::layout::SnapGuides::NONE,
                    false,
                )?;
                cache.render_rgba_blocking(&frame, &layer, options.clear)
            });
        self.renderer.reported(result)
    }

    /// [`Self::export_rgba`], encoded as PNG bytes in memory.
    pub async fn export_png(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        let image = self.export_rgba(source, size, options).await?;
        crate::encode_png(&image)
    }

    /// [`Self::export_png`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_png_blocking(
        &mut self,
        source: &dyn MapSource,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> Result<Vec<u8>> {
        let image = self.export_rgba_blocking(source, size, options)?;
        crate::encode_png(&image)
    }
}

/// The annotation layer of `config` over `frame`; `keep` false (an
/// export) leaves the cached layer as it is.
fn annotations(
    cache: &mut MapCache,
    config: &MapConfig,
    frame: &MapFrame,
    guides: crate::layout::SnapGuides,
    keep: bool,
) -> Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
    let selected = crate::annotation::selected_index(config.decorations.selected.as_ref());
    let guides = selected.map_or(crate::layout::SnapGuides::NONE, |_| guides);
    let space = frame.annotation_space();
    let scale = frame.scale;
    let gpu = cache.gpu().clone();
    let whole = crate::annotation::whole(frame.size);
    let ledger = gpu.ledger();
    let (used, limit) = (ledger.total_bytes(), ledger.budget_limit());
    cache.annotations.prepare(
        &gpu,
        gpu.ledger(),
        &config.annotations,
        space,
        frame.size,
        whole,
        scale,
        selected,
        guides,
        keep,
        cache.offscreen.clone().as_ref(),
        &mut |bytes| {
            let needed = used.saturating_add(bytes);
            if needed > limit {
                return Err(MapError::Budget { needed, limit }.into());
            }
            Ok(())
        },
    )
}

/// The archive layers of `config`'s visible styles, each once, in style
/// order.
fn style_layers(config: &MapConfig) -> impl Iterator<Item = u32> + '_ {
    let visible = || config.layers.iter().filter(|s| s.visible);
    visible()
        .enumerate()
        .filter(move |&(i, s)| !visible().take(i).any(|t| t.layer == s.layer))
        .map(|(_, s)| s.layer)
}

/// `config`'s selection after a step of `dx` features and `dy` layers
/// (`MapChartMut::step_selection`).
fn step(config: &MapConfig, source: &dyn MapSource, dx: i32, dy: i32) -> Option<MapFeature> {
    let selected = config.selected;
    let Some(first) = style_layers(config).next() else {
        return selected;
    };
    if dx == 0 && dy == 0 {
        return selected;
    }
    let Some(current) = selected else {
        return Some(MapFeature::new(first, 0));
    };
    if dy != 0 {
        let at = style_layers(config)
            .position(|l| l == current.layer)
            .unwrap_or(0) as i64;
        let n = style_layers(config).count() as i64;
        let to = (at + i64::from(dy)).rem_euclid(n) as usize;
        return style_layers(config)
            .nth(to)
            .map(|layer| MapFeature::new(layer, 0));
    }
    let id = i64::from(current.feature) + i64::from(dx);
    let feature = match source.feature_count(current.layer) {
        Some(0) => return selected,
        Some(n) => id.rem_euclid(n as i64),
        None => id.max(0),
    };
    Some(MapFeature::new(
        current.layer,
        u32::try_from(feature).unwrap_or(u32::MAX),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two charts on one archive copy a tile into the arena once and both
    /// draw it; a chart on no archive keeps its own copy (#722).
    #[test]
    fn charts_on_one_archive_share_their_resident_tiles() {
        let mut renderer =
            Renderer::headless_blocking(crate::HeadlessOptions::new()).expect("headless renderer");
        let (archive, config) = crate::map::tests::seam_archive();
        let shared = renderer.register_map_archive().unwrap();
        let a = renderer
            .register_map_chart_on(config.clone(), shared)
            .unwrap();
        let mut moved = config.clone();
        moved.camera.lon += 5.0;
        let b = renderer.register_map_chart_on(moved, shared).unwrap();
        let alone = renderer.register_map_chart(config).unwrap();
        let copies = |renderer: &Renderer| renderer.map_arena.as_ref().unwrap().copies;
        let draw = |renderer: &mut Renderer, id| {
            let frame = renderer
                .map_chart(id)
                .unwrap()
                .prepare(&archive, (300, 300), 1.0)
                .unwrap();
            assert_eq!(frame.pending_tiles(), 0);
        };
        draw(&mut renderer, a);
        assert_eq!(copies(&renderer), 4, "the four visible tiles, once");
        draw(&mut renderer, b);
        assert_eq!(
            copies(&renderer),
            4,
            "the second chart draws the same copies"
        );
        let one = renderer
            .map_chart(a)
            .unwrap()
            .export_rgba_blocking(&archive, (300, 300), crate::ExportOptions::panel(1.0))
            .unwrap();
        draw(&mut renderer, alone);
        assert_eq!(copies(&renderer), 8, "a chart on no archive has its own");
        let own = renderer
            .map_chart(alone)
            .unwrap()
            .export_rgba_blocking(&archive, (300, 300), crate::ExportOptions::panel(1.0))
            .unwrap();
        assert!(one.rgba == own.rgba, "the shared tiles draw the same image");
        // An archive of another renderer is refused.
        let mut other =
            Renderer::headless_blocking(crate::HeadlessOptions::new()).expect("headless renderer");
        let foreign = other.register_map_archive().unwrap();
        assert!(matches!(
            renderer.register_map_chart_on(
                MapConfig::new(
                    crate::map::MapCamera::new(0.0, 0.0, 0.0),
                    crate::Color::WHITE
                ),
                foreign
            ),
            Err(FiggyError::UnknownChart { .. })
        ));
    }
}
