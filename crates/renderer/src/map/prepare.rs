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

use super::frame::{DrawCall, DrawGpu, DrawKind, GlobalsGpu, MapFrame, StyleGpu};
use super::{MapArena, MapConfig, MapError, MapPipelines, MapSource, TileId, TileReply};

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
    world_px: f64,
    center: [f64; 2],
    half: [f64; 2],
}

impl View {
    pub(crate) fn new(config: &MapConfig, max_level: u8, (w, h): (u32, u32), scale: f32) -> Self {
        let zoom = config.camera.zoom;
        let level = (zoom.floor().clamp(0.0, f64::from(MAX_DRAW_LEVEL)) as u8)
            .min(max_level.min(MAX_DRAW_LEVEL));
        Self {
            level,
            n: f64::from(1u32 << level),
            world_px: TILE_PX * zoom.exp2() * f64::from(scale),
            center: config.camera.center_world(),
            half: [f64::from(w) * 0.5, f64::from(h) * 0.5],
        }
    }

    /// The frame-local position of tile edge `i` (unwrapped: worlds repeat
    /// east and west) on `axis`, at a level `up` above the view's.
    pub(crate) fn edge(&self, axis: usize, i: i64, up: u8) -> f64 {
        let n = self.n / f64::from(1u32 << up);
        (i as f64 / n - self.center[axis]) * self.world_px + self.half[axis]
    }

    /// The tile edge in physical pixels, `up` levels above the view's.
    pub(crate) fn tile_px(&self, up: u8) -> f64 {
        self.world_px / self.n * f64::from(1u32 << up)
    }

    /// The unwrapped tile columns and the rows in view, inclusive.
    pub(crate) fn range(&self) -> ([i64; 2], [i64; 2]) {
        let span = |axis: usize| {
            let lo = (self.center[axis] - self.half[axis] / self.world_px) * self.n;
            let hi = (self.center[axis] + self.half[axis] / self.world_px) * self.n;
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

/// One tile to draw: its payload, its place in the arena and on the frame,
/// and the scissor it draws in (its own rectangle, or a pending
/// descendant's).
struct Placed<'s> {
    view: TileView<'s>,
    base: u32,
    origin: [f32; 2],
    size: f32,
    buffer: f32,
    clip: Rect,
}

/// A map chart's caches: its pipelines and its last frame.
pub(crate) struct MapCache {
    gpu: RendererDevice,
    pipelines: MapPipelines,
    cached: Option<(MapConfig, (u32, u32), u32, Arc<MapFrame>)>,
}

impl MapCache {
    pub(crate) fn new(gpu: RendererDevice, pipelines: &MapPipelines) -> Self {
        Self {
            gpu,
            pipelines: pipelines.clone(),
            cached: None,
        }
    }

    /// Draw with `pipelines` once the renderer's target changed.
    pub(crate) fn use_pipelines(&mut self, pipelines: &MapPipelines) {
        if self.pipelines.format != pipelines.format
            || self.pipelines.sample_count != pipelines.sample_count
        {
            self.pipelines = pipelines.clone();
            self.cached = None;
        }
    }

    pub(crate) fn gpu(&self) -> &RendererDevice {
        &self.gpu
    }

    pub(crate) fn pipelines(&self) -> &MapPipelines {
        &self.pipelines
    }

    /// The frame of `config` at logical `size` and `scale`, the tiles read
    /// from `source`. The last frame is returned again while the document,
    /// size and scale are unchanged and it had no pending tile.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        &mut self,
        arena: &mut MapArena,
        chart: ChartId,
        config: &MapConfig,
        source: &dyn MapSource,
        size: (u32, u32),
        scale: f32,
    ) -> crate::Result<Arc<MapFrame>> {
        if let Some((cached, s, k, frame)) = &self.cached
            && cached == config
            && *s == size
            && *k == scale.to_bits()
            && frame.pending == 0
        {
            return Ok(Arc::clone(frame));
        }
        let frame = Arc::new(self.build(arena, chart, config, source, size, scale)?);
        self.cached = Some((config.clone(), size, scale.to_bits(), Arc::clone(&frame)));
        Ok(frame)
    }

    /// A new frame, never cached: an export's.
    pub(crate) fn build(
        &self,
        arena: &mut MapArena,
        chart: ChartId,
        config: &MapConfig,
        source: &dyn MapSource,
        size: (u32, u32),
        scale: f32,
    ) -> crate::Result<MapFrame> {
        let physical = physical_size(size, scale)?;
        let (epoch, live) = arena.begin()?;
        let view = View::new(config, source.max_level(), physical, scale);
        let mut pending = 0usize;
        let mut tiles: Vec<Placed<'_>> = Vec::new();
        let ([i0, i1], [j0, j1]) = view.range();
        let n = 1i64 << view.level;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let Some(clip) = view.clip(i, j, physical) else {
                    continue;
                };
                // Coordinates below 2^30 fit a u32.
                let id = TileId {
                    z: view.level,
                    x: i.rem_euclid(n) as u32,
                    y: j as u32,
                };
                let mut up = 0u8;
                let mut reply = source.tile(id);
                if reply == TileReply::Pending {
                    pending += 1;
                }
                // A pending tile shows its nearest ancestor the source has,
                // in the tile's own scissor.
                while reply == TileReply::Pending && up < view.level {
                    up += 1;
                    reply = source.tile(TileId {
                        z: id.z - up,
                        x: id.x >> up,
                        y: id.y >> up,
                    });
                }
                let TileReply::Ready(payload) = reply else {
                    continue;
                };
                let tile = TileId {
                    z: id.z - up,
                    x: id.x >> up,
                    y: id.y >> up,
                };
                let parsed =
                    TileView::parse(payload).map_err(|error| MapError::Tile { id: tile, error })?;
                let base = arena.ensure(chart, tile, payload, epoch)?;
                let (ia, ja) = (i.div_euclid(1 << up), j.div_euclid(1 << up));
                tiles.push(Placed {
                    view: parsed,
                    base,
                    origin: [view.edge(0, ia, up) as f32, view.edge(1, ja, up) as f32],
                    size: view.tile_px(up) as f32,
                    buffer: parsed.buffer() as f32 / 65_536.0,
                    clip,
                });
            }
        }
        let (records, calls) = draws(config, &tiles, physical)?;
        let styles = styles(config, scale, self.pipelines.format.is_srgb());
        let globals = GlobalsGpu {
            size: [physical.0 as f32, physical.1 as f32],
            selected: config
                .selected
                .map_or([0, 0], |f| [f.layer.wrapping_add(1), f.feature]),
            background: color(config.background, self.pipelines.format.is_srgb()),
            highlight: color(config.highlight.color, self.pipelines.format.is_srgb()),
            widen: [
                config.highlight.width * 0.5 * scale,
                PICK_REACH * scale,
                0.0,
                0.0,
            ],
        };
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
        let arena_buffer = arena.buffer();
        let device = self.gpu.device();
        let bind_group = crate::renderer::gpu_checked(device, "map bind group", || {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("map chart"),
                layout: &self.pipelines.layout,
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
                ],
            })
        })?;
        Ok(MapFrame {
            gpu: self.gpu.clone(),
            size: physical,
            scale,
            target: self.pipelines.target.clone(),
            export: self.pipelines.export_set().clone(),
            pick: self.pipelines.pick.clone(),
            bind_group,
            calls,
            pending,
            _globals: globals,
            _draws: records,
            _styles: styles,
            _arena: arena_buffer,
            _live: live,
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

/// How far past a line or point a pick still takes it, in logical pixels.
pub(crate) const PICK_REACH: f32 = 3.0;

/// `c` (straight alpha, sRGB-encoded) premultiplied, in the encoding of a
/// target that stores sRGB (`srgb`, converted to linear) or not. Done once
/// per frame here, so no vertex or fragment converts a colour.
fn color(c: crate::Color, srgb: bool) -> [f32; 4] {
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

/// The frame's draw records and calls: the background, then each visible
/// layer style in document order, its fills, lines and points, each over
/// every tile in view.
fn draws(
    config: &MapConfig,
    tiles: &[Placed<'_>],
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
                (DrawKind::Fill, style.fill.is_some()),
                (
                    // An opaque line looks the same blended once or twice at a
                    // join; only a translucent one pays for the join test.
                    if style.line.is_some_and(|c| c.a < 1.0) {
                        DrawKind::LineJoined
                    } else {
                        DrawKind::Line
                    },
                    style.line.is_some() && style.line_width > 0.0,
                ),
                (
                    DrawKind::Point,
                    style.point.is_some() && style.point_radius > 0.0,
                ),
            ]
        };
        for (kind, drawn) in kinds {
            if !drawn {
                continue;
            }
            for tile in tiles {
                for index in 0..tile.view.section_count() {
                    let Some(section) = tile.view.section(index) else {
                        continue;
                    };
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
                    records.push(DrawGpu {
                        origin: tile.origin,
                        size: tile.size,
                        buffer: tile.buffer,
                        vertices: word(section.vertices),
                        indices: word(section.indices),
                        items: word(section.vertex_items),
                        starts: word(section.item_starts),
                        widths: u32::from(section.kind as u8)
                            | u32::from(section.index_width) << 8
                            | u32::from(section.item_width) << 16,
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
