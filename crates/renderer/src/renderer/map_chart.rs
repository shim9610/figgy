//! The map chart handle (#699): a map chart is registered by
//! [`Renderer::register_map_chart`] and reached only through its
//! [`MapChartId`] (G6), as a radial chart is through its own id. The
//! renderer owns the chart's document ([`MapConfig`]); the tiles are the
//! host's, lent as a [`MapSource`] to each call that reads them (G1).

use super::*;
use crate::map::{MapArena, MapCache, MapConfig, MapError, MapFrame, MapPipelines, MapSource};

/// A registered map chart (#699). Issued by [`Renderer::register_map_chart`];
/// no other chart call takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapChartId(pub(crate) ChartId);

/// One registered map chart: its document and its caches.
pub(super) struct MapEntry {
    config: MapConfig,
    cache: MapCache,
}

/// The calls of one map chart (#699), from [`Renderer::map_chart`]. Every
/// call reads the document the renderer stores for the chart; the calls
/// that draw take the chart's tiles as a [`MapSource`].
pub struct MapChartMut<'r> {
    renderer: &'r mut Renderer,
    id: ChartId,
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
    pub fn register_map_chart(&mut self, config: MapConfig) -> Result<MapChartId> {
        let result = self.register_map_chart_unreported(config);
        self.reported(result)
    }

    fn register_map_chart_unreported(&mut self, config: MapConfig) -> Result<MapChartId> {
        self.health.check()?;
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
        self.map_charts.insert(id, MapEntry { config, cache });
        self.next_chart_id = id_value;
        Ok(MapChartId(id))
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
                self.target_sample_count,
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
    /// nothing. The next prepare draws it.
    pub fn set_config(&mut self, config: MapConfig) -> Result<()> {
        let result = validated(&config).and_then(|()| {
            self.entry()?.config = config;
            Ok(())
        });
        self.renderer.reported(result)
    }

    /// Edits the document through `edit`, on a copy that replaces the
    /// document once it validates; a refused edit changes nothing. A pan
    /// or zoom is an edit of the camera, for example
    /// `map.edit_config(|c| c.camera.zoom += 0.5)`.
    pub fn edit_config<R>(&mut self, edit: impl FnOnce(&mut MapConfig) -> R) -> Result<R> {
        let result = self.config().cloned().and_then(|mut config| {
            let value = edit(&mut config);
            validated(&config)?;
            self.entry()?.config = config;
            Ok(value)
        });
        self.renderer.reported(result)
    }

    fn entry(&mut self) -> Result<&mut MapEntry> {
        self.renderer
            .map_charts
            .get_mut(&self.id)
            .ok_or(FiggyError::UnknownChart { id: self.id })
    }

    /// The chart's document, its cache on the current map pipelines, and
    /// the renderer's tile arena.
    fn state(&mut self) -> Result<(&MapConfig, &mut MapCache, &mut MapArena)> {
        self.renderer.health.check()?;
        self.renderer.ensure_map_pipelines()?;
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
        entry.cache.use_pipelines(pipelines);
        Ok((&entry.config, &mut entry.cache, arena))
    }

    /// Remove the chart with its document. Frames the host still holds stay
    /// valid; the chart's tiles leave the arena as it needs the space.
    pub fn remove(self) -> Result<()> {
        self.renderer.map_charts.remove(&self.id);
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
        self.renderer.frame_prepare();
        let id = self.id;
        let result = self.state().and_then(|(config, cache, arena)| {
            cache.prepare(arena, id, config, source, size, scale)
        });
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
        let id = self.id;
        let (config, cache, arena) = self.state()?;
        let frame = cache.build(arena, id, config, source, size, options.scale)?;
        cache.render_rgba(&frame, options.clear).await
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
        let id = self.id;
        let result = self.state().and_then(|(config, cache, arena)| {
            let frame = cache.build(arena, id, config, source, size, options.scale)?;
            cache.render_rgba_blocking(&frame, options.clear)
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
