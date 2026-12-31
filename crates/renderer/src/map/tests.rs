//! Map chart internals (#699): the host's draw path into a region of a
//! larger target, tile seams on a single-sample target, the camera's tile
//! placement, and eviction from a small tile arena.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use model::map::fgm::{self, SectionData, SectionKind};

use super::prepare::{View, physical_size};
use super::*;
use crate::RendererDevice;
use crate::layout::Rect;
use crate::renderer::ChartId;

pub(crate) struct Archive {
    tiles: HashMap<TileId, Vec<u8>>,
    pending: HashSet<TileId>,
    max_level: u8,
}

impl MapSource for Archive {
    fn max_level(&self) -> u8 {
        self.max_level
    }
    fn tile(&self, id: TileId) -> TileReply<'_> {
        if self.pending.contains(&id) {
            return TileReply::Pending;
        }
        self.tiles
            .get(&id)
            .map_or(TileReply::Empty, |b| TileReply::Ready(b))
    }
}

fn v(x: f64, y: f64) -> u32 {
    fgm::pack_vertex(
        fgm::quantize(x, fgm::DEFAULT_BUFFER),
        fgm::quantize(y, fgm::DEFAULT_BUFFER),
    )
}

/// A tile filled over `[x0, y0, x1, y1]` (tile-local) in layer 0.
fn rect_tile([x0, y0, x1, y1]: [f64; 4]) -> Vec<u8> {
    let vertices = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    let mut out = Vec::new();
    fgm::write_tile(
        &[SectionData {
            layer: 0,
            kind: SectionKind::Fill,
            vertices: &vertices,
            indices: &[0, 1, 2, 0, 2, 3],
            item_starts: &[0, 4],
            item_features: &[0],
            edge_flags: &[],
            labels: &[],
            strings: &[],
        }],
        fgm::DEFAULT_BUFFER,
        &mut out,
    )
    .unwrap();
    out
}

fn chart_id(sequence: u64) -> ChartId {
    ChartId::for_test(sequence)
}

/// A column pool with no column: what a map that reads none binds.
fn empty_pool(gpu: &RendererDevice) -> crate::data_render::column_pool::ColumnPool {
    crate::data_render::column_pool::ColumnPool::new(
        crate::data_render::GpuAllocCtx::new(gpu.device(), gpu.queue(), gpu.ledger()),
        64 * 1024,
    )
    .unwrap()
}

fn setup(samples: u32) -> (MapCache, MapArena) {
    let (device, queue) = crate::test_gpu::device();
    let pipelines =
        MapPipelines::create(&device, None, wgpu::TextureFormat::Rgba8Unorm, samples).unwrap();
    let gpu = RendererDevice::new(device, queue).expect("figgy poll thread");
    let arena = MapArena::new(gpu.clone()).unwrap();
    (MapCache::new(gpu, &pipelines), arena)
}

/// `draw` into a `size` target of `samples` samples cleared to green, read
/// back as RGBA8 rows.
fn pixels(
    gpu: &RendererDevice,
    size: (u32, u32),
    samples: u32,
    draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
) -> Vec<[u8; 4]> {
    let device = gpu.device();
    let texture = |samples: u32, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
        })
    };
    let resolved = texture(
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let msaa = (samples > 1).then(|| texture(samples, wgpu::TextureUsages::RENDER_ATTACHMENT));
    let stride = (size.0 * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride * size.1),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let resolved_view = resolved.create_view(&Default::default());
        let msaa_view = msaa.as_ref().map(|t| t.create_view(&Default::default()));
        let (view, resolve) = match &msaa_view {
            Some(m) => (m, Some(&resolved_view)),
            None => (&resolved_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::GREEN),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        draw(&mut pass);
    }
    encoder.copy_texture_to_buffer(
        resolved.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(size.1),
            },
        },
        wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue().submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(stride as usize)
        .flat_map(|row| row[..size.0 as usize * 4].chunks_exact(4))
        .map(|p| p.try_into().unwrap())
        .collect()
}

/// Four level-1 tiles, each filled to the edge of its buffer with
/// half-transparent black.
pub(crate) fn seam_archive() -> (Archive, MapConfig) {
    let mut tiles = HashMap::new();
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        tiles.insert(TileId { z: 1, x, y }, rect_tile([-0.03, -0.03, 1.03, 1.03]));
    }
    let archive = Archive {
        tiles,
        pending: HashSet::new(),
        max_level: 1,
    };
    let config = MapConfig::new(MapCamera::new(0.0, 0.0, 1.0), crate::Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_fill(crate::Color::new(0.0, 0.0, 0.0, 0.5)));
    (archive, config)
}

#[test]
fn buffered_geometry_draws_once_on_a_single_sample_target() {
    let (mut cache, mut arena) = setup(1);
    let (archive, config) = seam_archive();
    for scale in [1.0f32, 1.37] {
        let frame = cache
            .prepare(
                &mut arena,
                chart_id(1),
                &config,
                &archive,
                &empty_pool(cache.gpu()),
                (300, 300),
                scale,
                1.0,
                crate::layout::SnapGuides::NONE,
            )
            .unwrap();
        let size = frame.size();
        let image = pixels(cache.gpu(), size, 1, |pass| frame.draw(pass));
        let first = image[0];
        assert!(first[0] > 120 && first[0] < 135, "{first:?}");
        for (i, p) in image.iter().enumerate() {
            assert_eq!(
                *p,
                first,
                "pixel {}, {} at {scale}x",
                i as u32 % size.0,
                i as u32 / size.0
            );
        }
    }
}

#[test]
fn a_region_draw_matches_the_whole_draw_and_touches_nothing_else() {
    let (mut cache, mut arena) = setup(1);
    let (archive, config) = seam_archive();
    let frame = cache
        .prepare(
            &mut arena,
            chart_id(1),
            &config,
            &archive,
            &empty_pool(cache.gpu()),
            (200, 150),
            1.0,
            1.0,
            crate::layout::SnapGuides::NONE,
        )
        .unwrap();
    let whole = pixels(cache.gpu(), (200, 150), 1, |pass| frame.draw(pass));
    let area = Rect {
        x: 37,
        y: 21,
        width: 200,
        height: 150,
    };
    let target = (300, 220);
    let region = pixels(cache.gpu(), target, 1, |pass| {
        frame.draw_in(pass, target, area).unwrap()
    });
    for y in 0..target.1 {
        for x in 0..target.0 {
            let p = region[(y * target.0 + x) as usize];
            let inside = (37..237).contains(&x) && (21..171).contains(&y);
            if inside {
                assert_eq!(p, whole[((y - 21) * 200 + (x - 37)) as usize], "{x}, {y}");
            } else {
                assert_eq!(p, [0, 255, 0, 255], "outside the area: {x}, {y}");
            }
        }
    }
    // A clipped target: the map keeps its place and is cut (rule 11).
    let clipped = pixels(cache.gpu(), target, 1, |pass| {
        frame
            .draw_to(
                pass,
                crate::PaintTarget::new(target).with_clip(Rect {
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 220,
                }),
                area,
            )
            .unwrap()
    });
    for y in 21..171 {
        for x in 0..target.0 {
            let p = clipped[(y * target.0 + x) as usize];
            if (37..100).contains(&x) {
                assert_eq!(p, whole[((y - 21) * 200 + (x - 37)) as usize]);
            } else {
                assert_eq!(p, [0, 255, 0, 255]);
            }
        }
    }
    let wrong = Rect { width: 199, ..area };
    let _ = pixels(cache.gpu(), target, 1, |pass| {
        assert!(matches!(
            frame.draw_in(pass, target, wrong),
            Err(crate::FiggyError::StalePreparedFrame { .. })
        ));
    });
}

#[test]
fn neighbouring_tiles_share_their_scissor_edges() {
    let config = MapConfig::new(MapCamera::new(12.3, -45.6, 7.37), crate::Color::WHITE);
    for scale in [1.0f32, 1.25, 2.0] {
        let size = physical_size((333, 251), scale).unwrap();
        let view = View::new(&config, 20, size, scale, 1.0);
        assert_eq!(view.level, 7);
        let ([i0, i1], [j0, j1]) = view.range();
        let mut covered = vec![0u8; (size.0 * size.1) as usize];
        for j in j0..=j1 {
            for i in i0..=i1 {
                if let Some(r) = view.clip(i, j, size) {
                    for y in r.y..r.y + r.height {
                        for x in r.x..r.x + r.width {
                            covered[(y * size.0 + x) as usize] += 1;
                        }
                    }
                }
            }
        }
        assert!(covered.iter().all(|&c| c == 1), "every pixel once");
    }
    // The level follows the whole zoom and stops at the archive's depth.
    let deep = MapConfig::new(MapCamera::new(0.0, 0.0, 12.9), crate::Color::WHITE);
    assert_eq!(View::new(&deep, 20, (100, 100), 1.0, 1.0).level, 12);
    assert_eq!(View::new(&deep, 9, (100, 100), 1.0, 1.0).level, 9);
}

#[test]
fn a_small_arena_evicts_and_grows_but_never_drops_a_live_frame_tile() {
    let (device, queue) = crate::test_gpu::device();
    let pipelines =
        MapPipelines::create(&device, None, wgpu::TextureFormat::Rgba8Unorm, 1).unwrap();
    let gpu = RendererDevice::new(device, queue).expect("figgy poll thread");
    let tile_bytes = rect_tile([0.0, 0.0, 1.0, 1.0]).len() as u64;
    // Room for four tiles.
    let mut arena = MapArena::with_capacity(gpu.clone(), tile_bytes.div_ceil(16) * 16 * 4).unwrap();
    let mut cache = MapCache::new(gpu, &pipelines);
    let mut tiles = HashMap::new();
    for y in 0..8u32 {
        for x in 0..8u32 {
            tiles.insert(TileId { z: 3, x, y }, rect_tile([0.0, 0.0, 1.0, 1.0]));
        }
    }
    let archive = Archive {
        tiles,
        pending: HashSet::new(),
        max_level: 3,
    };
    let style = |lon: f64| {
        MapConfig::new(MapCamera::new(lon, 0.0, 3.0), crate::Color::WHITE)
            .with_layer(MapLayerStyle::new(0).with_fill(crate::Color::BLACK))
    };
    // A 512 x 512 view at zoom 3 shows 2 x 2 tiles (aligned) or 3 x 3.
    let (capacity, _) = arena.stats();
    let a = cache
        .prepare(
            &mut arena,
            chart_id(1),
            &style(-157.5),
            &archive,
            &empty_pool(cache.gpu()),
            (512, 512),
            1.0,
            1.0,
            crate::layout::SnapGuides::NONE,
        )
        .unwrap();
    assert!(arena.stats().1 >= 2);
    // A map without value mappings never compiles the value pipelines
    // (#1041).
    assert!(!cache.has_value_pipelines());
    drop(a);
    // Panning far away, with the earlier frame gone, reuses the space.
    for step in 0..6 {
        let lon = -157.5 + 45.0 * f64::from(step);
        cache
            .prepare(
                &mut arena,
                chart_id(1),
                &style(lon),
                &archive,
                &empty_pool(cache.gpu()),
                (256, 256),
                1.0,
                1.0,
                crate::layout::SnapGuides::NONE,
            )
            .unwrap();
    }
    let (after, resident) = arena.stats();
    assert_eq!(after, capacity, "eviction made room: no growth");
    assert!(resident <= 4, "{resident} resident");
    // A frame the host keeps holds its tiles: the next view grows instead.
    let kept = cache
        .prepare(
            &mut arena,
            chart_id(1),
            &style(0.0),
            &archive,
            &empty_pool(cache.gpu()),
            (512, 512),
            1.0,
            1.0,
            crate::layout::SnapGuides::NONE,
        )
        .unwrap();
    let image = pixels(cache.gpu(), kept.size(), 1, |pass| kept.draw(pass));
    let _other = cache
        .prepare(
            &mut arena,
            chart_id(1),
            &style(135.0),
            &archive,
            &empty_pool(cache.gpu()),
            (512, 512),
            1.0,
            1.0,
            crate::layout::SnapGuides::NONE,
        )
        .unwrap();
    assert!(arena.stats().0 > capacity, "grew while a frame was alive");
    let again = pixels(cache.gpu(), kept.size(), 1, |pass| kept.draw(pass));
    assert_eq!(image, again, "the kept frame draws as it did");
    assert!(image.iter().all(|p| *p == [0, 0, 0, 255]), "black tiles");
}

#[test]
fn selection_style_and_camera_edits_copy_no_resident_tile_again() {
    let (mut cache, mut arena) = setup(1);
    let (archive, config) = seam_archive();
    let prepare = |cache: &mut MapCache, arena: &mut MapArena, config: &MapConfig| {
        cache
            .prepare(
                arena,
                chart_id(1),
                config,
                &archive,
                &empty_pool(cache.gpu()),
                (300, 300),
                1.0,
                1.0,
                crate::layout::SnapGuides::NONE,
            )
            .unwrap()
    };
    let first = prepare(&mut cache, &mut arena, &config);
    assert_eq!(arena.copies, 4, "the four visible tiles, once");
    let mut edited = config.clone();
    edited.selected = Some(MapFeature::new(0, 0));
    let selected = prepare(&mut cache, &mut arena, &edited);
    assert!(!Arc::ptr_eq(&first, &selected), "a new frame");
    edited.layers[0].fill = Some(crate::Color::BLACK);
    edited.highlight.width = 4.0;
    prepare(&mut cache, &mut arena, &edited);
    // A pan and a zoom inside the same level and tiles.
    edited.camera.lon += 10.0;
    edited.camera.zoom = 1.4;
    prepare(&mut cache, &mut arena, &edited);
    assert_eq!(arena.copies, 4, "no resident tile copied again");
}

/// A tile the host dropped once it was resident (#722) draws from the arena
/// while it stays; once evicted it is asked for again, and a source without
/// it answers `Pending`: the frame lists it and draws it once it is handed
/// in again, copied once more.
#[test]
fn an_evicted_tile_the_host_dropped_is_asked_for_again() {
    let (device, queue) = crate::test_gpu::device();
    let pipelines =
        MapPipelines::create(&device, None, wgpu::TextureFormat::Rgba8Unorm, 1).unwrap();
    let gpu = RendererDevice::new(device, queue).expect("figgy poll thread");
    let tile_bytes = rect_tile([0.0, 0.0, 1.0, 1.0]).len() as u64;
    let mut arena = MapArena::with_capacity(gpu.clone(), tile_bytes.div_ceil(16) * 16 * 4).unwrap();
    let mut cache = MapCache::new(gpu, &pipelines);
    let mut tiles = HashMap::new();
    for y in 0..8u32 {
        for x in 0..8u32 {
            tiles.insert(TileId { z: 3, x, y }, rect_tile([0.0, 0.0, 1.0, 1.0]));
        }
    }
    let full = Archive {
        tiles,
        pending: HashSet::new(),
        max_level: 3,
    };
    // The host dropped every payload: each tile not resident is pending.
    let dropped = Archive {
        tiles: HashMap::new(),
        pending: full.tiles.keys().copied().collect(),
        max_level: 3,
    };
    let style = |lon: f64| {
        MapConfig::new(MapCamera::new(lon, 0.0, 3.0), crate::Color::WHITE)
            .with_layer(MapLayerStyle::new(0).with_fill(crate::Color::BLACK))
    };
    let prepare = |cache: &mut MapCache, arena: &mut MapArena, lon, source: &Archive| {
        cache
            .prepare(
                arena,
                chart_id(1),
                &style(lon),
                source,
                &empty_pool(cache.gpu()),
                (256, 256),
                1.0,
                1.0,
                crate::layout::SnapGuides::NONE,
            )
            .unwrap()
    };
    let home = -157.5;
    let first = prepare(&mut cache, &mut arena, home, &full);
    assert!(first.pending_tile_ids().is_empty());
    let copied = arena.copies;
    drop(first);
    // Resident: drawn without the payload.
    let again = prepare(&mut cache, &mut arena, home + 1.0, &dropped);
    assert!(
        again.pending_tile_ids().is_empty(),
        "resident tiles need no payload"
    );
    assert_eq!(arena.copies, copied);
    drop(again);
    // Panning far away evicts them.
    for step in 1..6 {
        drop(prepare(
            &mut cache,
            &mut arena,
            home + 45.0 * f64::from(step),
            &full,
        ));
    }
    let back = prepare(&mut cache, &mut arena, home, &dropped);
    assert!(
        !back.pending_tile_ids().is_empty(),
        "evicted and dropped: pending"
    );
    let wanted = back.pending_tile_ids().to_vec();
    drop(back);
    let copies = arena.copies;
    let fetched = prepare(&mut cache, &mut arena, home, &full);
    assert!(fetched.pending_tile_ids().is_empty());
    assert_eq!(
        arena.copies - copies,
        wanted.len() as u64,
        "each handed in again, copied once"
    );
}

/// A rectangle tile with a label section whose text is long: the string
/// table is most of the payload.
fn labelled_tile() -> Vec<u8> {
    let vertices = [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)];
    let anchors = [v(0.5, 0.5)];
    let labels = [fgm::LabelParams {
        priority: 0,
        placement: fgm::LabelPlacement::Area,
        angle: 0,
        run_px: 0,
        text: 0,
    }];
    let name = "대한민국 ".repeat(400);
    let strings = [name.as_str()];
    let mut out = Vec::new();
    fgm::write_tile(
        &[
            SectionData {
                layer: 0,
                kind: SectionKind::Fill,
                vertices: &vertices,
                indices: &[0, 1, 2, 0, 2, 3],
                item_starts: &[0, 4],
                item_features: &[0],
                labels: &[],
                strings: &[],
                edge_flags: &[],
            },
            SectionData {
                layer: 0,
                kind: SectionKind::Label,
                vertices: &anchors,
                indices: &[],
                item_starts: &[0, 1],
                item_features: &[0],
                labels: &labels,
                strings: &strings,
                edge_flags: &[],
            },
        ],
        fgm::DEFAULT_BUFFER,
        &mut out,
    )
    .unwrap();
    out
}

/// The arena holds a labelled tile's bytes up to its string tables, never
/// its text (#699 phase 5): an arena exactly that size takes the tile
/// without growing.
#[test]
fn a_labelled_tile_copies_only_the_bytes_before_its_text() {
    let (device, queue) = crate::test_gpu::device();
    let gpu = RendererDevice::new(device, queue).expect("figgy poll thread");
    let bytes = labelled_tile();
    let view = fgm::TileView::parse(&bytes).unwrap();
    view.validate().unwrap();
    let gpu_len = view.gpu_len() as u64;
    assert!(
        gpu_len * 4 < bytes.len() as u64,
        "{gpu_len} of {}",
        bytes.len()
    );
    // The payload up to its text, then one 16-byte line of label slots.
    let needed = gpu_len.div_ceil(16) * 16 + 16;
    let mut arena = MapArena::with_capacity(gpu, needed).unwrap();
    arena
        .ensure(chart_id(1), TileId { z: 0, x: 0, y: 0 }, &bytes, &view, 1)
        .unwrap();
    assert_eq!(arena.stats(), (needed, 1), "no growth: the text stayed out");
    assert_eq!(arena.copies, 1);
}

/// A tile filled over `[x0, y0, x1, y1]` (tile-local) in layer 0, as
/// feature `feature`.
fn feature_tile([x0, y0, x1, y1]: [f64; 4], feature: u32) -> Vec<u8> {
    let vertices = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    let mut out = Vec::new();
    fgm::write_tile(
        &[SectionData {
            layer: 0,
            kind: SectionKind::Fill,
            vertices: &vertices,
            indices: &[0, 1, 2, 0, 2, 3],
            item_starts: &[0, 4],
            item_features: &[feature],
            edge_flags: &[],
            labels: &[],
            strings: &[],
        }],
        fgm::DEFAULT_BUFFER,
        &mut out,
    )
    .unwrap();
    out
}

/// On a browser that refuses viewports past the attachment (#987), a map
/// frame is drawn offscreen at its prepare, through the target's samples,
/// and a draw pastes the part on the target: the map keeps its place and
/// size and is cut by the target and the clip (rule 11), within the
/// rounding of one 8-bit store. A pick then draws into a target of the
/// frame's size, cut to the pointer's pixel, and answers as the direct
/// pick does. A frame drawn directly before is drawn again.
#[test]
fn an_offscreen_map_frame_is_cut_where_the_target_cuts_it_and_picks_alike() {
    let mut tiles = HashMap::new();
    tiles.insert(
        TileId { z: 1, x: 0, y: 0 },
        feature_tile([0.0, 0.0, 1.0, 1.0], 3),
    );
    tiles.insert(
        TileId { z: 1, x: 1, y: 1 },
        feature_tile([0.1, 0.1, 0.6, 0.5], 7),
    );
    let archive = Archive {
        tiles,
        pending: HashSet::new(),
        max_level: 1,
    };
    let config = MapConfig::new(MapCamera::new(0.0, 0.0, 1.0), crate::Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_fill(crate::Color::new(0.1, 0.2, 0.7, 0.6)));
    let size = (240, 180);
    let clip = Rect {
        x: 30,
        y: 20,
        width: 120,
        height: 90,
    };
    let placements = [
        crate::PaintTarget::new(size),
        crate::PaintTarget::new(size).with_offset([-40, -26]),
        crate::PaintTarget::new(size).with_offset([60, 30]),
        crate::PaintTarget::new((180, 120)).with_offset([-16, 10]),
        crate::PaintTarget::new(size)
            .with_offset([-16, 10])
            .with_clip(clip),
    ];
    let area = Rect {
        x: 0,
        y: 0,
        width: size.0,
        height: size.1,
    };
    for samples in [1, 4] {
        let (mut cache, mut arena) = setup(samples);
        let prepare = |cache: &mut MapCache, arena: &mut MapArena| {
            cache
                .prepare(
                    arena,
                    chart_id(1),
                    &config,
                    &archive,
                    &empty_pool(cache.gpu()),
                    size,
                    1.0,
                    1.0,
                    crate::layout::SnapGuides::NONE,
                )
                .unwrap()
        };
        let draw = |cache: &MapCache, frame: &MapFrame, target: crate::PaintTarget| {
            pixels(cache.gpu(), target.size(), samples, |pass| {
                frame.draw_to(pass, target, area).unwrap()
            })
        };
        let picks = |frame: &Arc<MapFrame>| -> Vec<Option<MapPick>> {
            (0..size.1)
                .step_by(7)
                .flat_map(|y| (0..size.0).step_by(7).map(move |x| [x as f32, y as f32]))
                .map(|at| frame.pick(at).unwrap().resolve_blocking().unwrap())
                .collect()
        };
        let frame = prepare(&mut cache, &mut arena);
        assert!(frame.offscreen.is_none());
        let direct: Vec<_> = placements
            .iter()
            .map(|&t| draw(&cache, &frame, t))
            .collect();
        let want = picks(&frame);
        let features: HashSet<_> = want.iter().flatten().map(|p| p.feature).collect();
        assert_eq!(features.len(), 2, "{samples}x: both features answer");
        assert!(want.contains(&None), "{samples}x: the background answers");
        let device = cache.gpu().device().clone();
        cache.offscreen = Some(crate::renderer::OffscreenBlit::new(
            &device,
            None,
            wgpu::TextureFormat::Rgba8Unorm,
            samples,
        ));
        let frame = prepare(&mut cache, &mut arena);
        assert!(
            frame.offscreen.is_some(),
            "{samples}x: drawn again offscreen"
        );
        // On a driver whose 4x draws leak one pixel past a scissor's top
        // and left edges, the direct draw tints the pixels just outside the
        // host's clip: they are not compared there, and the pasted draw must
        // leave them untouched as everywhere outside the clip (rule 11).
        let leaks = samples > 1
            && crate::test_driver_quirks::msaa_scissor_leaks(
                cache.gpu().device(),
                cache.gpu().queue(),
            );
        for (k, (&target, want)) in placements.iter().zip(&direct).enumerate() {
            let got = draw(&cache, &frame, target);
            let width = target.size().0;
            let skipped: HashSet<usize> = target
                .clip()
                .filter(|_| leaks)
                .into_iter()
                .flat_map(crate::test_driver_quirks::msaa_scissor_leak_pixels)
                .map(|(x, y)| (y * width + x) as usize)
                .collect();
            if let Some(clip) = target.clip() {
                for (i, p) in got.iter().enumerate() {
                    let (x, y) = (i as u32 % width, i as u32 / width);
                    let inside = (clip.x..clip.x + clip.width).contains(&x)
                        && (clip.y..clip.y + clip.height).contains(&y);
                    assert!(
                        inside || *p == [0, 255, 0, 255],
                        "{samples}x placement {k}: ({x}, {y}) outside the clip is drawn"
                    );
                }
            }
            let worst = got
                .iter()
                .zip(want)
                .enumerate()
                .filter(|(i, _)| !skipped.contains(i))
                .flat_map(|(_, (a, b))| (0..4).map(move |c| a[c].abs_diff(b[c])))
                .max()
                .unwrap();
            assert!(worst <= 1, "{samples}x placement {k}: {worst} levels");
            let ink = want.iter().filter(|p| **p != [255, 255, 255, 255]).count();
            assert!(ink > 200, "{samples}x placement {k}: {ink} pixels of map");
        }
        assert_eq!(picks(&frame), want, "{samples}x: picks");
    }
}

/// Every map pipeline, plain and with value mappings (#1041), and the label
/// pipelines beside each, fit WebGPU's default limits: a browser that
/// grants only those (eight storage buffers per shader stage) still draws
/// maps and their labels. The other map tests open the adapter's limits,
/// which hid a ninth storage buffer in the label draw's vertex stage.
#[test]
fn every_map_pipeline_fits_the_default_limits() {
    let instance = crate::test_gpu::instance();
    let adapter = crate::test_gpu::adapter(&instance);
    let (device, _queue) = crate::test_gpu::request_device(
        &adapter,
        &wgpu::DeviceDescriptor {
            label: Some("map default limits"),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        },
    );
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    for samples in [1, 4] {
        let plain =
            MapPipelines::create(&device, None, wgpu::TextureFormat::Rgba8Unorm, samples).unwrap();
        let values = plain.with_values(&device, None);
        for set in [&plain, &values] {
            LabelPipelines::create(&device, None, set);
        }
    }
    let error = crate::test_gpu::block_on(scope.pop());
    assert!(error.is_none(), "{error:?}");
}
