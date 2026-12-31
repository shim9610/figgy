//! A map chart's cache and its prepare: the camera's level and visible
//! tiles, the fallback for pending tiles, and the frame's GPU records. The
//! CPU work grows with the screen (tiles and sections in view), never with
//! the archive.

use std::sync::Arc;

use model::map::{SectionKind, TileView};
use wgpu::util::DeviceExt;

use crate::RendererDevice;
use crate::gpu_memory::{GpuResourceKind, TrackedBuffer};
use crate::layout::Rect;
use crate::renderer::ChartId;

use super::frame::{
    DrawCall, DrawGpu, DrawKind, GlobalsGpu, MapFrame, Overlay, StyleGpu, ValueStyleGpu,
};
use super::{MapArena, MapConfig, MapError, MapPipelines, MapSource, TileId, TileReply};
use crate::annotation::AnnotationPipeline;
use crate::data_render::column_pool::ColumnPool;
use crate::layout::SnapGuides;

/// A tile's edge in logical pixels at its own level.
pub(crate) const TILE_PX: f64 = 512.0;
/// The deepest level a map draws (G8: 64-bit tile ids).
const MAX_DRAW_LEVEL: u8 = 30;

/// A frame's physical size: `size` at `scale`, both checked.
pub(crate) fn physical_size(size: (u32, u32), scale: f32) -> crate::Result<(u32, u32)> {
    if !scale.is_finite() || scale < 0.5 || size.0 == 0 || size.1 == 0 {
        return Err(MapError::Size.into());
    }
    let w = (f64::from(size.0) * f64::from(scale)).round();
    let h = (f64::from(size.1) * f64::from(scale)).round();
    if w < 1.0 || h < 1.0 || w > f64::from(u32::MAX) || h > f64::from(u32::MAX) {
        return Err(MapError::Size.into());
    }
    Ok((w as u32, h as u32))
}

/// Where the camera puts the tiles of one level on a frame of `w x h`
/// physical pixels: the level, and each tile edge's frame-local position,
/// computed in f64 (relative to the eye) so the f32 the GPU gets is exact
/// at every zoom.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    pub(crate) level: u8,
    /// Tiles per side at `level`.
    n: f64,
    /// The world's edge in physical pixels on each axis: the y one is the
    /// x one times the link's stretch (1 unless a chart stretches it,
    /// #699 phase 4).
    world_px: [f64; 2],
    center: [f64; 2],
    half: [f64; 2],
}

impl View {
    pub(crate) fn new(
        config: &MapConfig,
        max_level: u8,
        (w, h): (u32, u32),
        scale: f32,
        stretch: f64,
    ) -> Self {
        let zoom = config.camera.zoom;
        let world_px = TILE_PX * zoom.exp2() * f64::from(scale);
        let level = (zoom.floor().clamp(0.0, f64::from(MAX_DRAW_LEVEL)) as u8)
            .min(max_level.min(MAX_DRAW_LEVEL));
        Self {
            level,
            n: f64::from(1u32 << level),
            world_px: [world_px, world_px * stretch],
            center: config.camera.center_world(),
            half: [f64::from(w) * 0.5, f64::from(h) * 0.5],
        }
    }

    /// The frame-local position of tile edge `i` (unwrapped: worlds repeat
    /// east and west) on `axis`, at a level `up` above the view's.
    pub(crate) fn edge(&self, axis: usize, i: i64, up: u8) -> f64 {
        let n = self.n / f64::from(1u32 << up);
        (i as f64 / n - self.center[axis]) * self.world_px[axis] + self.half[axis]
    }

    /// The tile edge in physical pixels, `up` levels above the view's,
    /// along x (the y edge is it times the stretch).
    pub(crate) fn tile_px(&self, up: u8) -> f64 {
        self.world_px[0] / self.n * f64::from(1u32 << up)
    }

    /// The unwrapped tile columns and the rows in view, inclusive.
    pub(crate) fn range(&self) -> ([i64; 2], [i64; 2]) {
        let span = |axis: usize| {
            let lo = (self.center[axis] - self.half[axis] / self.world_px[axis]) * self.n;
            let hi = (self.center[axis] + self.half[axis] / self.world_px[axis]) * self.n;
            [lo.floor() as i64, hi.floor() as i64]
        };
        let rows = span(1);
        let last = self.n as i64 - 1;
        (span(0), [rows[0].max(0), rows[1].min(last)])
    }

    /// The scissor of tile `(i, j)`: its edges rounded, cut by the frame.
    /// Neighbours round their shared edge alike, so no pixel is drawn by
    /// two tiles and none is missed.
    pub(crate) fn clip(&self, i: i64, j: i64, (w, h): (u32, u32)) -> Option<Rect> {
        let cut = |v: f64, max: u32| v.round().clamp(0.0, f64::from(max)) as u32;
        let (x0, x1) = (cut(self.edge(0, i, 0), w), cut(self.edge(0, i + 1, 0), w));
        let (y0, y1) = (cut(self.edge(1, j, 0), h), cut(self.edge(1, j + 1, 0), h));
        (x1 > x0 && y1 > y0).then_some(Rect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        })
    }
}

/// The annotation layer's anchor space (#699 phase 4): the map's data area
/// as the plot, longitude on x and latitude on a Web Mercator y, the values
/// at the area's edges as the camera places them. `Anchor::Data` items sit
/// at (lon, lat) on the tiles, exactly while the area stays inside the
/// rows the world covers; past them the edge latitude is the square's.
fn annotation_space(
    config: &MapConfig,
    canvas: crate::layout::RectF,
    area: crate::layout::RectF,
    stretch: f64,
) -> model::annotation::PixelSpace {
    use model::annotation::{AxisMap, AxisSpace};
    let place = super::placement::Placement {
        camera: config.camera,
        area,
        stretch,
    };
    let (left, top) = (f64::from(area.x), f64::from(area.y));
    let (right, bottom) = (left + f64::from(area.width), top + f64::from(area.height));
    let axis = |map| AxisSpace {
        map,
        inverted: false,
        breaks: crate::layout::BreakMap::IDENTITY,
    };
    model::annotation::PixelSpace {
        panel: canvas,
        plot: area,
        x: axis(AxisMap::Linear {
            min: place.lon_at(left),
            max: place.lon_at(right),
        }),
        y: axis(AxisMap::Mercator {
            min: place.lat_at(bottom),
            max: place.lat_at(top),
        }),
    }
}

/// One tile to draw: its payload, its place in the arena and on the frame,
/// and the scissor it draws in (its own rectangle, or a pending
/// descendant's).
struct Placed {
    /// The tile drawn (the pending tile's ancestor when it stands in).
    id: TileId,
    sections: Arc<[model::map::fgm::SectionView]>,
    base: u32,
    /// Its label slots' word offset from `base`, its label count and what
    /// its slots were baked against (#699 phase 5).
    slots: u32,
    labels: u32,
    label_stamp: Option<(u64, u64)>,
    origin: [f32; 2],
    size: f32,
    buffer: f32,
    clip: Rect,
}

impl Placed {
    /// Whether `other` draws the same tile at the same place (an ancestor
    /// shown for pending tiles, a world copy apart) and its scissor follows
    /// this one's on the right, edge to edge.
    fn joins_right(&self, other: &Placed) -> bool {
        self.same_tile(other)
            && self.clip.y == other.clip.y
            && self.clip.height == other.clip.height
            && self.clip.x + self.clip.width == other.clip.x
    }

    fn same_tile(&self, other: &Placed) -> bool {
        self.base == other.base && self.origin == other.origin && self.size == other.size
    }
}

/// Joins runs of one ancestor in consecutive rows that span the same
/// columns, so an ancestor shown for a block of pending tiles is drawn once
/// in the block's scissor. Scissors stay disjoint and cover the same pixels,
/// so the frame is unchanged; only repeated draws of one tile go. In place:
/// a run that joins the one above it is dropped.
fn join_rows(tiles: &mut Vec<Placed>) {
    let mut kept = 0;
    for k in 0..tiles.len() {
        let joined = (0..kept).rev().find(|&above| {
            let (a, b) = (&tiles[above], &tiles[k]);
            a.same_tile(b)
                && a.clip.x == b.clip.x
                && a.clip.width == b.clip.width
                && a.clip.y + a.clip.height == b.clip.y
        });
        match joined {
            Some(above) => {
                let height = tiles[k].clip.height;
                tiles[above].clip.height += height;
            }
            None => {
                tiles.swap(kept, k);
                kept += 1;
            }
        }
    }
    tiles.truncate(kept);
}

/// A map chart's caches: its pipelines and its last frame.
pub(crate) struct MapCache {
    gpu: RendererDevice,
    pipelines: MapPipelines,
    /// The value pipelines (#1041), created by the chart's first frame
    /// whose styles map a value; a chart without value mappings never
    /// compiles them.
    values: Option<MapPipelines>,
    cached: Option<(FrameKey, Arc<MapFrame>)>,
    /// The fullscreen textured pipeline the decoration raster is drawn
    /// with, created by the first frame that has a decoration to draw.
    overlay: Option<AnnotationPipeline>,
    /// The chart's annotation layer.
    pub(crate) annotations: crate::annotation::RadialAnnotationCache,
    /// The cells of the tile being baked, reused (#699 phase 5): sized by
    /// one tile's labels.
    label_cells: Vec<u32>,
    /// The blit the frames and layers prepared next draw offscreen with, on
    /// a browser that refuses viewports past the attachment (#987); set by
    /// the renderer before each prepare, `None` where it paints directly.
    pub(crate) offscreen: Option<crate::renderer::OffscreenBlit>,
}

/// What a frame is built from besides the tiles: the document, the logical
/// size, the scale's bits, the snap guides drawn with the selection box
/// and the font generation.
#[derive(PartialEq)]
struct FrameKey {
    config: MapConfig,
    size: (u32, u32),
    scale: u32,
    /// The link's stretch's bits (#699 phase 4).
    stretch: u64,
    guides: SnapGuides,
    fonts: u64,
    /// The column pool's generations when the document reads columns
    /// (#1041): any upload, removal or move of a column draws again.
    pool: Option<PoolStamp>,
}

/// The column pool's state a frame that reads columns was built against:
/// its public, layout and allocation generations (`ARCHITECTURE.md`,
/// "Identity and staleness checks": generation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PoolStamp(u32, u64, u64);

impl PoolStamp {
    fn of(config: &MapConfig, pool: &ColumnPool) -> Option<Self> {
        config
            .layers
            .iter()
            .any(|style| style.columns().iter().any(Option::is_some))
            .then(|| {
                Self(
                    pool.generation(),
                    pool.layout_generation(),
                    pool.allocation_epoch_counter(),
                )
            })
    }
}

impl MapCache {
    pub(crate) fn new(gpu: RendererDevice, pipelines: &MapPipelines) -> Self {
        Self {
            gpu,
            pipelines: pipelines.clone(),
            values: None,
            cached: None,
            overlay: None,
            annotations: crate::annotation::RadialAnnotationCache::new(
                pipelines.format,
                pipelines.sample_count,
            ),
            label_cells: Vec::new(),
            offscreen: None,
        }
    }

    /// Draw with `pipelines` once the renderer's target changed.
    pub(crate) fn use_pipelines(&mut self, pipelines: &MapPipelines) {
        if self.pipelines.format != pipelines.format
            || self.pipelines.sample_count != pipelines.sample_count
        {
            self.pipelines = pipelines.clone();
            self.values = None;
            self.cached = None;
            self.overlay = None;
            self.annotations = crate::annotation::RadialAnnotationCache::new(
                pipelines.format,
                pipelines.sample_count,
            );
        }
    }

    pub(crate) fn gpu(&self) -> &RendererDevice {
        &self.gpu
    }

    pub(crate) fn pipelines(&self) -> &MapPipelines {
        &self.pipelines
    }

    /// Whether the chart has compiled the value pipelines (#1041).
    #[cfg(test)]
    pub(crate) fn has_value_pipelines(&self) -> bool {
        self.values.is_some()
    }

    /// The frame of `config` at logical `size` and `scale`, the tiles read
    /// from `source`, with the snap guides `guides` drawn with the selected
    /// decoration's selection box. The last frame is returned again while
    /// the document, size, scale and guides are unchanged and it had no
    /// pending tile.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        &mut self,
        arena: &mut MapArena,
        chart: ChartId,
        config: &MapConfig,
        source: &dyn MapSource,
        pool: &ColumnPool,
        size: (u32, u32),
        scale: f32,
        stretch: f64,
        guides: SnapGuides,
    ) -> crate::Result<Arc<MapFrame>> {
        let guides = if config.decorations.selected.is_some() {
            guides
        } else {
            SnapGuides::NONE
        };
        let fonts = crate::text_render::font_generation();
        let stamp = PoolStamp::of(config, pool);
        if let Some((key, frame)) = &self.cached
            && key.config == *config
            && key.size == size
            && key.scale == scale.to_bits()
            && key.stretch == stretch.to_bits()
            && key.guides == guides
            && key.fonts == fonts
            && key.pool == stamp
            && frame.pending.is_empty()
            // A frame drawn directly before the renderer began to draw
            // offscreen is drawn again (#987).
            && (self.offscreen.is_none() || frame.offscreen.is_some())
        {
            return Ok(Arc::clone(frame));
        }
        let mut frame = self.build(
            arena, chart, config, source, pool, size, scale, stretch, guides,
        )?;
        // On a browser that refuses viewports past the attachment, the
        // frame is drawn once here, as a draw at the target's corner draws
        // it, and a draw pastes the part on the host's target (#987).
        if let Some(blit) = &self.offscreen {
            self.admit_offscreen(frame.size)?;
            frame.offscreen = Some(frame.draw_offscreen(blit)?);
        }
        let frame = Arc::new(frame);
        self.cached = Some((
            FrameKey {
                config: config.clone(),
                size,
                scale: scale.to_bits(),
                stretch: stretch.to_bits(),
                guides,
                fonts,
                pool: stamp,
            },
            Arc::clone(&frame),
        ));
        Ok(frame)
    }

    /// A new frame, never cached: an export's (without guides).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build(
        &mut self,
        arena: &mut MapArena,
        chart: ChartId,
        config: &MapConfig,
        source: &dyn MapSource,
        pool: &ColumnPool,
        size: (u32, u32),
        scale: f32,
        stretch: f64,
        guides: SnapGuides,
    ) -> crate::Result<MapFrame> {
        // The value mappings first: a column the document names that the
        // pool lacks refuses the frame before any tile work (#1041).
        let srgb = self.pipelines.format.is_srgb();
        let (values, stops) = value_styles(config, pool, scale)?;
        let reads_columns = PoolStamp::of(config, pool).is_some();
        // A document that maps a value draws with the value pipelines,
        // created here the first time; every other one with the plain set.
        let set = if reads_columns {
            let gpu = &self.gpu;
            let plain = &self.pipelines;
            self.values
                .get_or_insert_with(|| plain.with_values(&gpu.device(), gpu.pipeline_cache()))
                .clone()
        } else {
            self.pipelines.clone()
        };
        let physical = physical_size(size, scale)?;
        // The decorations first: they place the data area the tiles draw in.
        let (decorations, layout, raster) =
            super::decorate::layout(config, size, scale, Some(guides))?;
        let overlay = match raster {
            Some(rgba) => Some(self.upload_overlay(physical, &rgba)?),
            None => None,
        };
        let area = physical_area(layout.area, scale, physical);
        let (epoch, live) = arena.begin()?;
        let view = View::new(
            config,
            source.max_level(),
            (area.width.max(1), area.height.max(1)),
            scale,
            stretch,
        );
        let offset = [area.x as f32, area.y as f32];
        let mut pending: Vec<TileId> = Vec::new();
        let mut tiles: Vec<Placed> = Vec::new();
        let ([i0, i1], [j0, j1]) = view.range();
        let n = 1i64 << view.level;
        for j in j0..=j1 {
            for i in i0..=i1 {
                if area.width == 0 || area.height == 0 {
                    break;
                }
                let Some(clip) = view.clip(i, j, (area.width, area.height)) else {
                    continue;
                };
                let clip = Rect {
                    x: clip.x + area.x,
                    y: clip.y + area.y,
                    ..clip
                };
                // Coordinates below 2^30 fit a u32.
                let id = TileId {
                    z: view.level,
                    x: i.rem_euclid(n) as u32,
                    y: j as u32,
                };
                // A resident tile draws from the arena without asking the
                // source; a pending one shows its nearest ancestor that is
                // resident or that the source has, in the tile's own
                // scissor.
                let mut up = 0u8;
                let placed = loop {
                    let tile = TileId {
                        z: id.z - up,
                        x: id.x >> up,
                        y: id.y >> up,
                    };
                    if let Some(resident) = arena.resident(chart, tile, epoch)? {
                        break Some((tile, resident));
                    }
                    match source.tile(tile) {
                        TileReply::Ready(payload) => {
                            let parsed = TileView::parse(payload)
                                .map_err(|error| MapError::Tile { id: tile, error })?;
                            break Some((
                                tile,
                                arena.ensure(chart, tile, payload, &parsed, epoch)?,
                            ));
                        }
                        TileReply::Pending => {
                            // A world repeated east and west asks for the
                            // same tile again; the list names it once.
                            if up == 0 && !pending.contains(&id) {
                                pending.push(id);
                            }
                            if up >= view.level {
                                break None;
                            }
                            up += 1;
                        }
                        TileReply::Empty => break None,
                    }
                };
                let Some((drawn, resident)) = placed else {
                    continue;
                };
                let (ia, ja) = (i.div_euclid(1 << up), j.div_euclid(1 << up));
                let placed = Placed {
                    id: drawn,
                    slots: resident.table.slots,
                    labels: resident.table.labels,
                    label_stamp: resident.label_stamp,
                    sections: resident.table.sections,
                    base: resident.base,
                    origin: [
                        view.edge(0, ia, up) as f32 + offset[0],
                        view.edge(1, ja, up) as f32 + offset[1],
                    ],
                    size: view.tile_px(up) as f32,
                    buffer: resident.table.buffer as f32 / 65_536.0,
                    clip,
                };
                // An ancestor shown for several pending tiles in a row is
                // drawn once, in their joined scissor (the row's tiles come
                // in order, so its run is the last entry).
                if let Some(last) = tiles.last_mut().filter(|last| last.joins_right(&placed)) {
                    last.clip.width += placed.clip.width;
                    continue;
                }
                tiles.push(placed);
            }
        }
        join_rows(&mut tiles);
        self.bake_labels(arena, chart, config, source, &mut tiles, &mut pending)?;
        let (mut records, calls) = draws(config, &tiles, physical)?;
        let (first_record, label_records, candidates) =
            label_records(config, &tiles, area, &mut records)?;
        let styles = styles(config, scale, self.pipelines.format.is_srgb());
        let mut globals = GlobalsGpu {
            size: [physical.0 as f32, physical.1 as f32],
            selected: config
                .selected
                .map_or([0, 0], |f| [f.layer.wrapping_add(1), f.feature]),
            background: color(config.background, self.pipelines.format.is_srgb()),
            highlight: color(config.highlight.color, self.pipelines.format.is_srgb()),
            widen: [
                config.highlight.width * 0.5 * scale,
                PICK_REACH * scale,
                stretch as f32,
                0.0,
            ],
            ramp_range: [0.0; 4],
            ramp_info: [0, u32::from(srgb) * super::frame::TARGET_SRGB, 0, 0],
            nan_color: [0.0; 4],
        };
        if let Some(bar) = &config.colorbar {
            let log = matches!(bar.axis.scale, model::config::AxisScale::Logarithmic);
            let bound = |value: f64| {
                let (hi, lo) =
                    crate::data::split_f64_to_f32_pair(if log { value.log10() } else { value });
                [hi, lo]
            };
            let [min_hi, min_lo] = bound(bar.axis.min);
            let [max_hi, max_lo] = bound(bar.axis.max);
            globals.ramp_range = [min_hi, min_lo, max_hi, max_lo];
            globals.ramp_info[0] = u32::try_from(bar.colormap.stops().len())
                .map_err(|_| crate::FiggyError::internal("colour bar stop count"))?;
            if log {
                globals.ramp_info[1] |= super::frame::RAMP_LOG;
            }
            globals.nan_color = color(bar.nan_color, srgb);
        }
        let globals = self.upload(
            "map globals",
            bytemuck::bytes_of(&globals),
            wgpu::BufferUsages::UNIFORM,
        )?;
        let records = self.upload(
            "map draws",
            bytemuck::cast_slice(&records),
            wgpu::BufferUsages::STORAGE,
        )?;
        let styles = self.upload(
            "map styles",
            bytemuck::cast_slice(&styles),
            wgpu::BufferUsages::STORAGE,
        )?;
        let values = self.upload(
            "map value styles",
            bytemuck::cast_slice(&values),
            wgpu::BufferUsages::STORAGE,
        )?;
        let stops = self.upload(
            "map value colours",
            bytemuck::cast_slice(&stops),
            wgpu::BufferUsages::STORAGE,
        )?;
        let arena_buffer = arena.buffer();
        let labels = if candidates > 0 {
            Some(arena.labels.place(
                &set,
                super::labels::LabelInput {
                    config,
                    scale,
                    srgb: self.pipelines.format.is_srgb(),
                    area,
                    first_record,
                    records: label_records,
                    candidates,
                    map_globals: &globals,
                    arena: &arena_buffer,
                    draws: &records,
                },
            )?)
        } else {
            None
        };
        let device = self.gpu.device();
        let bind_group = crate::renderer::gpu_checked(device, "map bind group", || {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("map chart"),
                layout: &set.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: globals.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: arena_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: records.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: styles.as_entire_binding(),
                    },
                    // The pool is read in place, never copied (rule 2). A
                    // document that reads no column binds the colours in
                    // its place: nothing reads it, and binding the pool
                    // would make the device clear its unwritten bytes.
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: if reads_columns {
                            pool.buffer().as_entire_binding()
                        } else {
                            stops.as_entire_binding()
                        },
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: values.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: stops.as_entire_binding(),
                    },
                ],
            })
        })?;
        Ok(MapFrame {
            gpu: self.gpu.clone(),
            size: physical,
            logical: size,
            scale,
            decorations,
            space: annotation_space(config, layout.canvas, layout.area, stretch),
            overlay,
            target: set.target.clone(),
            export: set.export_set().clone(),
            pick: set.pick.clone(),
            bind_group,
            calls,
            labels,
            pending,
            _globals: globals,
            _draws: records,
            _styles: styles,
            _values: values,
            _stops: stops,
            _arena: arena_buffer,
            _live: live,
            offscreen: None,
        })
    }

    /// Bake the labels of the tiles in view whose slots are not baked
    /// against the atlas's generation and the document's font families
    /// (#699 phase 5), asking `source` for their payloads. A tile the
    /// source has pending is listed in `pending` and drawn without its
    /// labels until it arrives. When the atlas fills, it starts a new
    /// generation once and the tiles in view are baked again.
    fn bake_labels(
        &mut self,
        arena: &mut MapArena,
        chart: ChartId,
        config: &MapConfig,
        source: &dyn MapSource,
        tiles: &mut [Placed],
        pending: &mut Vec<TileId>,
    ) -> crate::Result<()> {
        use std::hash::{Hash, Hasher};
        // The font family of each labelled layer: its first visible
        // labelled style's. Sized by the document's styles.
        let mut families: Vec<(u32, &str)> = Vec::new();
        for style in config.layers.iter().filter(|s| s.visible) {
            if let Some(label) = &style.label
                && !families.iter().any(|(layer, _)| *layer == style.layer)
            {
                families.push((style.layer, label.font_family.as_str()));
            }
        }
        if families.is_empty() || tiles.iter().all(|t| t.labels == 0) {
            return Ok(());
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        families.hash(&mut hasher);
        let families_hash = hasher.finish();
        arena.labels.sync_fonts()?;
        let mut restarted = false;
        'bake: loop {
            let stamp = (arena.labels.generation(), families_hash);
            for i in 0..tiles.len() {
                if tiles[i].labels == 0 || tiles[i].label_stamp == Some(stamp) {
                    continue;
                }
                let id = tiles[i].id;
                match source.tile(id) {
                    TileReply::Ready(payload) => {
                        let view = TileView::parse(payload)
                            .map_err(|error| MapError::Tile { id, error })?;
                        let baked = super::labels::bake_tile(
                            arena,
                            chart,
                            id,
                            payload,
                            &view,
                            &families,
                            stamp,
                            &mut self.label_cells,
                        )?;
                        if !baked {
                            if restarted {
                                // One frame's labels fill the whole atlas:
                                // the rest stay without cells.
                                break 'bake;
                            }
                            restarted = true;
                            arena.labels.reset()?;
                            continue 'bake;
                        }
                    }
                    TileReply::Pending => {
                        if !pending.contains(&id) {
                            pending.push(id);
                        }
                        continue;
                    }
                    TileReply::Empty => continue,
                }
                // A tile drawn twice (worlds repeat east and west) is baked
                // once.
                let base = tiles[i].base;
                for t in tiles.iter_mut().filter(|t| t.base == base) {
                    t.label_stamp = Some(stamp);
                }
            }
            break;
        }
        Ok(())
    }

    /// Refuse a frame of `physical` pixels drawn offscreen (#987) past the
    /// memory budget.
    fn admit_offscreen(&self, physical: (u32, u32)) -> crate::Result<()> {
        let ledger = self.gpu.ledger();
        let needed = ledger
            .total_bytes()
            .saturating_add(crate::renderer::DrawnOffscreen::bytes(physical));
        let limit = ledger.budget_limit();
        if needed > limit {
            return Err(MapError::Budget { needed, limit }.into());
        }
        Ok(())
    }

    /// The decoration raster (`physical` pixels, premultiplied RGBA8) as
    /// a texture with the pipelines that draw it.
    fn upload_overlay(&mut self, physical: (u32, u32), rgba: &[u8]) -> crate::Result<Overlay> {
        let ledger = self.gpu.ledger();
        let needed = ledger
            .total_bytes()
            .saturating_add(u64::from(physical.0) * u64::from(physical.1) * 4);
        let limit = ledger.budget_limit();
        if needed > limit {
            return Err(MapError::Budget { needed, limit }.into());
        }
        let gpu = &self.gpu;
        let (format, samples) = (self.pipelines.format, self.pipelines.sample_count);
        let pipeline = self.overlay.get_or_insert_with(|| {
            AnnotationPipeline::new(&gpu.device(), gpu.pipeline_cache(), format, samples)
        });
        let layer = pipeline.upload(gpu, gpu.ledger(), "map decorations", physical, rgba)?;
        Ok(Overlay {
            layer,
            pipeline: pipeline.pipeline.clone(),
            target: pipeline.target.clone(),
        })
    }

    fn upload(
        &self,
        label: &'static str,
        contents: &[u8],
        usage: wgpu::BufferUsages,
    ) -> crate::Result<TrackedBuffer> {
        let device = self.gpu.device();
        // gpu-alloc: Uniform
        let buffer = crate::renderer::gpu_checked(device, label, || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        })?;
        Ok(TrackedBuffer::new(
            self.gpu.ledger(),
            GpuResourceKind::Uniform,
            buffer,
        ))
    }
}

/// The data area `area` (logical pixels) in physical pixels: its edges
/// rounded, cut by the frame of `physical` pixels.
fn physical_area(area: crate::layout::RectF, scale: f32, (w, h): (u32, u32)) -> Rect {
    let cut = |v: f32, max: u32| (v * scale).round().clamp(0.0, max as f32) as u32;
    let (x0, x1) = (cut(area.x, w), cut(area.x + area.width, w));
    let (y0, y1) = (cut(area.y, h), cut(area.y + area.height, h));
    Rect {
        x: x0,
        y: y0,
        width: x1.saturating_sub(x0),
        height: y1.saturating_sub(y0),
    }
}

/// How far past a line or point a pick still takes it, in logical pixels.
pub(crate) const PICK_REACH: f32 = 3.0;

/// `c` (straight alpha, sRGB-encoded) premultiplied, in the encoding of a
/// target that stores sRGB (`srgb`, converted to linear) or not. Done once
/// per frame here, so no vertex or fragment converts a colour.
pub(crate) fn color(c: crate::Color, srgb: bool) -> [f32; 4] {
    let channel = |v: f32| {
        if !srgb {
            v
        } else if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [
        channel(c.r) * c.a,
        channel(c.g) * c.a,
        channel(c.b) * c.a,
        c.a,
    ]
}

/// The layer styles in document order, sizes in physical pixels. Never
/// empty: a storage binding holds at least one element.
fn styles(config: &MapConfig, scale: f32, srgb: bool) -> Vec<StyleGpu> {
    let none = [0.0; 4];
    let mut styles: Vec<StyleGpu> = config
        .layers
        .iter()
        .map(|s| StyleGpu {
            fill: s.fill.map_or(none, |c| color(c, srgb)),
            line: s.line.map_or(none, |c| color(c, srgb)),
            point: s.point.map_or(none, |c| color(c, srgb)),
            sizes: [
                s.line_width * 0.5 * scale,
                s.point_radius * scale,
                f32::from_bits(s.layer),
                0.0,
            ],
        })
        .collect();
    if styles.is_empty() {
        styles.push(bytemuck::Zeroable::zeroed());
    }
    styles
}

/// Each layer style's value mappings (#1041), in document order like
/// [`styles`], and the colours they read: the colour bar's ramp stops,
/// then each style's category colours. Both are sized by the document
/// (its styles, its ramp and its category tables), never by the data, and
/// neither is empty: a storage binding holds at least one element. The
/// values themselves stay in the pool; only their lane bases are written.
fn value_styles(
    config: &MapConfig,
    pool: &ColumnPool,
    scale: f32,
) -> crate::Result<(Vec<ValueStyleGpu>, Vec<[f32; 4]>)> {
    use super::frame::{BY_CATEGORY, BY_SINGLE, BY_VALUE};
    let column = |id: &model::ColumnId| -> crate::Result<(u32, u32)> {
        let handle =
            pool.handle_for(id.as_str())
                .ok_or_else(|| crate::FiggyError::UnknownColumn {
                    id: id.as_str().to_owned(),
                })?;
        let base = u32::try_from(handle.offset / 4)
            .map_err(|_| crate::FiggyError::internal("map value column lane base"))?;
        // A feature id is a u32: rows past it are never read.
        let rows = u32::try_from(handle.len_values).unwrap_or(u32::MAX);
        Ok((base, rows))
    };
    let mut stops: Vec<[f32; 4]> = Vec::new();
    if let Some(bar) = &config.colorbar {
        stops.extend(bar.colormap.stops().iter().map(|c| [c.r, c.g, c.b, c.a]));
    }
    let mut values: Vec<ValueStyleGpu> = Vec::new();
    for style in &config.layers {
        let mut record: ValueStyleGpu = bytemuck::Zeroable::zeroed();
        for (kind, by) in [&style.fill_by, &style.line_by, &style.point_by]
            .into_iter()
            .enumerate()
        {
            match by {
                crate::PolygonColor::Value { column: id } => {
                    (record.bases[kind], record.rows[kind]) = column(id)?;
                    record.modes[kind] = BY_VALUE;
                }
                crate::PolygonColor::Category {
                    column: id,
                    categories,
                } => {
                    (record.bases[kind], record.rows[kind]) = column(id)?;
                    record.modes[kind] = BY_CATEGORY;
                    record.tables[kind] = u32::try_from(stops.len())
                        .map_err(|_| crate::FiggyError::internal("map category table"))?;
                    record.counts[kind] = u32::try_from(categories.len())
                        .map_err(|_| crate::FiggyError::internal("map category table"))?;
                    stops.extend(
                        categories
                            .iter()
                            .map(|c| [c.color.r, c.color.g, c.color.b, c.color.a]),
                    );
                }
                // A single colour (or one this release does not map) keeps
                // the style's fixed colour.
                _ => record.modes[kind] = BY_SINGLE,
            }
        }
        if let Some(map) = &style.point_size_map {
            (record.bases[3], record.rows[3]) = column(&map.column)?;
            record.modes[3] = match map.scale {
                model::SizeScale::Area => SIZE_AREA,
                _ => SIZE_RADIUS,
            };
            let (min_hi, min_lo) = crate::data::split_f64_to_f32_pair(map.domain_min);
            let (max_hi, max_lo) = crate::data::split_f64_to_f32_pair(map.domain_max);
            record.size_domain = [min_hi, min_lo, max_hi, max_lo];
            record.size_px = [map.min_px * scale, map.max_px * scale, 0.0, 0.0];
        }
        values.push(record);
    }
    if values.is_empty() {
        values.push(bytemuck::Zeroable::zeroed());
    }
    if stops.is_empty() {
        stops.push([0.0; 4]);
    }
    Ok((values, stops))
}

/// `MapValueStyle::modes.w` (`MAP_SIZE_*` in `map.wgsl`): no size map, or
/// one by radius or by area.
const SIZE_RADIUS: u32 = 1;
const SIZE_AREA: u32 = 2;

/// The frame's draw records and calls: the background, then each visible
/// layer style in document order, its fills, lines and points, each over
/// every tile in view.
fn draws(
    config: &MapConfig,
    tiles: &[Placed],
    (w, h): (u32, u32),
) -> crate::Result<(Vec<DrawGpu>, Vec<DrawCall>)> {
    let mut records = vec![DrawGpu {
        origin: [0.0; 2],
        size: 0.0,
        buffer: 0.0,
        vertices: 0,
        indices: 0,
        items: 0,
        starts: 0,
        widths: 0,
        vertex_count: 0,
        style: u32::MAX,
        features: 0,
        clip: [0.0, 0.0, w as f32, h as f32],
    }];
    let mut calls = vec![DrawCall {
        kind: DrawKind::Fill,
        vertices: 3,
        record: 0,
        clip: Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
    }];
    // The selected feature's highlight, drawn after every layer with the
    // first visible style of its layer.
    let highlight = config.selected.and_then(|f| {
        config
            .layers
            .iter()
            .position(|s| s.visible && s.layer == f.layer)
    });
    let passes = config
        .layers
        .iter()
        .enumerate()
        .filter(|(_, style)| style.visible)
        .map(|(i, style)| (i, style, false))
        .chain(highlight.map(|i| (i, &config.layers[i], true)));
    for (style_index, style, highlighting) in passes {
        let kinds = if highlighting {
            [
                (DrawKind::LineHighlight, true),
                (DrawKind::PointHighlight, true),
                (DrawKind::Fill, false),
            ]
        } else {
            [
                (DrawKind::Fill, style.draws_fill()),
                (
                    // An opaque line looks the same blended once or twice at a
                    // join; only a translucent one pays for the join test. A
                    // line coloured by a column (#1041) may be translucent.
                    if style.line.is_some_and(|c| c.a < 1.0) || !style.line_by.is_single() {
                        DrawKind::LineJoined
                    } else {
                        DrawKind::Line
                    },
                    style.draws_line() && style.line_width > 0.0,
                ),
                (
                    // A labelled layer's points may draw only with their
                    // placed labels, as the label pass's markers.
                    DrawKind::Point,
                    style.draws_point()
                        && (style.point_radius > 0.0 || style.point_size_map.is_some())
                        && !style.label.as_ref().is_some_and(|l| l.hide_unplaced_points),
                ),
            ]
        };
        for (kind, drawn) in kinds {
            if !drawn {
                continue;
            }
            for tile in tiles {
                for section in tile.sections.iter() {
                    if section.layer != style.layer {
                        continue;
                    }
                    // The line style also strokes the outlines of the
                    // layer's fills: a fill item is one ring, and every
                    // vertex of a ring starts a segment.
                    let vertices = match (kind, section.kind) {
                        (DrawKind::Fill, SectionKind::Fill) => Some(section.index_count),
                        (
                            DrawKind::Line | DrawKind::LineJoined | DrawKind::LineHighlight,
                            SectionKind::Fill,
                        ) => section.vertex_count.checked_mul(6),
                        (
                            DrawKind::Line | DrawKind::LineJoined | DrawKind::LineHighlight,
                            SectionKind::Line,
                        ) => section.vertex_count.saturating_sub(1).checked_mul(6),
                        (DrawKind::Point | DrawKind::PointHighlight, SectionKind::Point) => {
                            section.vertex_count.checked_mul(6)
                        }
                        _ => continue,
                    }
                    .ok_or(MapError::Gpu(
                        "a tile section has more vertices than one draw can address".into(),
                    ))?;
                    if vertices == 0 {
                        continue;
                    }
                    let record = u32::try_from(records.len())
                        .map_err(|_| crate::FiggyError::internal("map draw record index"))?;
                    let word = |offset: u32| tile.base + offset / 4;
                    // A fill's outline reads no triangles: its record
                    // carries the edge flags in their place.
                    let outline_flags = kind != DrawKind::Fill
                        && section.kind == SectionKind::Fill
                        && section.edge_flags != 0;
                    let indices = if outline_flags {
                        word(section.edge_flags)
                    } else {
                        word(section.indices)
                    };
                    records.push(DrawGpu {
                        origin: tile.origin,
                        size: tile.size,
                        buffer: tile.buffer,
                        vertices: word(section.vertices),
                        indices,
                        items: word(section.vertex_items),
                        starts: word(section.item_starts),
                        widths: u32::from(section.kind as u8)
                            | u32::from(section.index_width) << 8
                            | u32::from(section.item_width) << 16
                            | u32::from(outline_flags) << 24,
                        vertex_count: section.vertex_count,
                        style: style_index as u32,
                        features: word(section.item_features),
                        clip: [
                            tile.clip.x as f32,
                            tile.clip.y as f32,
                            (tile.clip.x + tile.clip.width) as f32,
                            (tile.clip.y + tile.clip.height) as f32,
                        ],
                    });
                    calls.push(DrawCall {
                        kind,
                        vertices,
                        record,
                        clip: tile.clip,
                    });
                }
            }
        }
    }
    Ok((records, calls))
}

/// The label records (#699 phase 5), appended to `records`: one per label
/// section of a labelled visible style's layer in each tile in view, the
/// section's label parameters in `indices`, its first label slot in
/// `items` and its first candidate in `starts`. A tile drawn twice at one
/// place (an ancestor standing in for several pending tiles) gives its
/// labels once. Returns the first label record, the record count and the
/// candidate count.
fn label_records(
    config: &MapConfig,
    tiles: &[Placed],
    area: Rect,
    records: &mut Vec<DrawGpu>,
) -> crate::Result<(u32, u32, u32)> {
    let index = |len: usize| {
        u32::try_from(len).map_err(|_| crate::FiggyError::internal("map draw record index"))
    };
    let first = index(records.len())?;
    let mut candidates = 0u32;
    for (style_index, style) in config.layers.iter().enumerate() {
        if !style.visible || style.label.is_none() {
            continue;
        }
        for (t, tile) in tiles.iter().enumerate() {
            if tile.labels == 0
                || tiles[..t]
                    .iter()
                    .any(|o| o.base == tile.base && o.origin == tile.origin)
            {
                continue;
            }
            let word = |offset: u32| tile.base + offset / 4;
            let mut slot = tile.base + tile.slots;
            for section in tile.sections.iter() {
                if section.kind != SectionKind::Label {
                    continue;
                }
                if section.layer == style.layer && section.item_count > 0 {
                    records.push(DrawGpu {
                        origin: tile.origin,
                        size: tile.size,
                        buffer: tile.buffer,
                        vertices: word(section.vertices),
                        indices: word(section.label_params),
                        items: slot,
                        starts: candidates,
                        widths: u32::from(section.kind as u8),
                        vertex_count: section.item_count,
                        style: style_index as u32,
                        features: word(section.item_features),
                        clip: [
                            area.x as f32,
                            area.y as f32,
                            (area.x + area.width) as f32,
                            (area.y + area.height) as f32,
                        ],
                    });
                    candidates =
                        candidates
                            .checked_add(section.item_count)
                            .ok_or(MapError::Gpu(
                                "more map label candidates in view than a u32 counts".into(),
                            ))?;
                }
                slot += section.item_count;
            }
        }
    }
    Ok((first, index(records.len())? - first, candidates))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(base: u32, [x, y, width, height]: [u32; 4]) -> Placed {
        Placed {
            id: TileId { z: 0, x: 0, y: 0 },
            sections: Arc::from(Vec::new()),
            base,
            slots: 0,
            labels: 0,
            label_stamp: None,
            origin: [0.0, 0.0],
            size: 256.0,
            buffer: 0.0,
            clip: Rect {
                x,
                y,
                width,
                height,
            },
        }
    }

    /// Rows already joined across, as `build` leaves them.
    fn joined(tiles: Vec<Placed>) -> Vec<[u32; 5]> {
        let mut tiles = tiles;
        join_rows(&mut tiles);
        let mut out: Vec<[u32; 5]> = tiles
            .iter()
            .map(|t| [t.base, t.clip.x, t.clip.y, t.clip.width, t.clip.height])
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn an_ancestor_pending_in_a_block_is_drawn_once() {
        // Four rows of one ancestor (base 7), each already joined across.
        let rows = (0..4).map(|r| placed(7, [0, r * 64, 256, 64])).collect();
        assert_eq!(joined(rows), [[7, 0, 0, 256, 256]]);
    }

    #[test]
    fn runs_join_only_where_they_line_up() {
        // Row 0: the ancestor over the whole width. Row 1: a resident tile
        // (base 3) cuts the ancestor's run in two. Row 2: whole width again.
        let tiles = vec![
            placed(7, [0, 0, 256, 64]),
            placed(7, [0, 64, 64, 64]),
            placed(3, [64, 64, 64, 64]),
            placed(7, [128, 64, 128, 64]),
            placed(7, [0, 128, 256, 64]),
        ];
        assert_eq!(
            joined(tiles),
            [
                [3, 64, 64, 64, 64],
                [7, 0, 0, 256, 64],
                [7, 0, 64, 64, 64],
                [7, 0, 128, 256, 64],
                [7, 128, 64, 128, 64],
            ]
        );
    }

    #[test]
    fn world_copies_stay_apart() {
        let mut copy = placed(7, [0, 64, 256, 64]);
        copy.origin = [256.0, 0.0];
        assert_eq!(
            joined(vec![placed(7, [0, 0, 256, 64]), copy]),
            [[7, 0, 0, 256, 64], [7, 0, 64, 256, 64]]
        );
    }
}
