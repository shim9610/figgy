//! The map chart end to end (#699): FGM tiles lent through a `MapSource`,
//! prepared, exported at 1x and 2x, with pending tiles, overzoom, tile seams
//! and archives past any size the code could cap.
#![cfg(all(not(target_arch = "wasm32"), feature = "map"))]

use std::collections::{HashMap, HashSet};

use model::map::fgm::{self, SectionData, SectionKind};
use renderer::{
    Color, DecorationId, ExportOptions, MapCamera, MapConfig, MapFeature, MapLayerStyle, MapLegend,
    MapScaleBar, MapSource, RasterImage, Renderer, TileId, TileReply,
    layout::{NudgeResult, RectF},
};

const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);
const BLUE: Color = Color::new(0.0, 0.0, 1.0, 1.0);
const GREEN: Color = Color::new(0.0, 1.0, 0.0, 1.0);

/// An in-memory archive; the ids in `pending` answer `Pending`.
#[derive(Default)]
struct Archive {
    tiles: HashMap<TileId, Vec<u8>>,
    pending: HashSet<TileId>,
    max_level: u8,
    /// Every layer's feature count, when the archive knows it.
    features: Option<u64>,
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
            .map_or(TileReply::Empty, |bytes| TileReply::Ready(bytes))
    }
    fn feature_count(&self, _layer: u32) -> Option<u64> {
        self.features
    }
}

fn id(z: u8, x: u32, y: u32) -> TileId {
    TileId { z, x, y }
}

/// A vertex at tile-local `(x, y)` (0..1 across the tile).
fn v(x: f64, y: f64) -> u32 {
    fgm::pack_vertex(
        fgm::quantize(x, fgm::DEFAULT_BUFFER),
        fgm::quantize(y, fgm::DEFAULT_BUFFER),
    )
}

/// One section's streams, owned.
struct Section {
    layer: u32,
    kind: SectionKind,
    vertices: Vec<u32>,
    indices: Vec<u32>,
    starts: Vec<u32>,
    /// Fill edge flags; empty for none.
    edge_flags: Vec<u32>,
}

impl Section {
    /// A rectangle `[x0, x1] x [y0, y1]` as two triangles.
    fn rect(layer: u32, [x0, y0, x1, y1]: [f64; 4]) -> Self {
        Self {
            layer,
            kind: SectionKind::Fill,
            vertices: vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)],
            indices: vec![0, 1, 2, 0, 2, 3],
            starts: vec![0, 4],
            edge_flags: Vec::new(),
        }
    }
    /// One polyline.
    fn line(layer: u32, points: &[[f64; 2]]) -> Self {
        Self {
            layer,
            kind: SectionKind::Line,
            vertices: points.iter().map(|p| v(p[0], p[1])).collect(),
            indices: Vec::new(),
            starts: vec![0, points.len() as u32],
            edge_flags: Vec::new(),
        }
    }
    /// Points.
    fn points(layer: u32, points: &[[f64; 2]]) -> Self {
        Self {
            layer,
            kind: SectionKind::Point,
            vertices: points.iter().map(|p| v(p[0], p[1])).collect(),
            indices: Vec::new(),
            starts: (0..=points.len() as u32).collect(),
            edge_flags: Vec::new(),
        }
    }
}

fn tile(sections: &[Section]) -> Vec<u8> {
    let features: Vec<Vec<u32>> = sections
        .iter()
        .map(|s| (0..s.starts.len() as u32 - 1).collect())
        .collect();
    let data: Vec<SectionData<'_>> = sections
        .iter()
        .zip(&features)
        .map(|(s, f)| SectionData {
            layer: s.layer,
            kind: s.kind,
            vertices: &s.vertices,
            indices: &s.indices,
            item_starts: &s.starts,
            item_features: f,
            edge_flags: &s.edge_flags,
            labels: &[],
            strings: &[],
        })
        .collect();
    let mut out = Vec::new();
    fgm::write_tile(&data, fgm::DEFAULT_BUFFER, &mut out).unwrap();
    fgm::TileView::parse(&out).unwrap().validate().unwrap();
    out
}

/// The world at zoom 0 fills a 512 x 512 frame centred on (0, 0).
fn config(zoom: f64) -> MapConfig {
    MapConfig::new(MapCamera::new(0.0, 0.0, zoom), Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_fill(RED))
        .with_layer(MapLayerStyle::new(1).with_line(BLUE, 8.0))
        .with_layer(MapLayerStyle::new(2).with_point(GREEN, 10.0))
}

/// A fill square, a horizontal line and one point in tile 0/0/0.
fn world() -> Archive {
    let mut archive = Archive::default();
    archive.tiles.insert(
        id(0, 0, 0),
        tile(&[
            Section::rect(0, [0.25, 0.25, 0.75, 0.75]),
            Section::line(1, &[[0.1, 0.1], [0.5, 0.1], [0.9, 0.1]]),
            Section::points(2, &[[0.5, 0.9]]),
        ]),
    );
    archive
}

fn pixel(image: &RasterImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.rgba[i..i + 4].try_into().unwrap()
}

fn save(image: &RasterImage, name: &str) {
    if let Some(dir) = std::env::var_os("FIGGY_MAP_PNG_DIR") {
        let png = renderer::encode_png(image).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
    }
}

fn headless() -> Renderer {
    Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer")
}

#[test]
fn fills_lines_and_points_export_at_1x_and_2x() {
    let mut renderer = headless();
    let archive = world();
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    for scale in [1.0f32, 2.0] {
        let image = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(scale))
            .unwrap();
        save(&image, &format!("map_{scale}x.png"));
        let s = scale as u32;
        assert_eq!((image.width, image.height), (512 * s, 512 * s));
        let at = |x: u32, y: u32| pixel(&image, x * s, y * s);
        assert_eq!(at(256, 256), [255, 0, 0, 255], "the square's fill");
        assert_eq!(at(20, 300), [255, 255, 255, 255], "the background");
        assert_eq!(
            at(150, 51),
            [0, 0, 255, 255],
            "the line, 8 px wide at y = 51.2"
        );
        assert_eq!(
            at(150, 60),
            [255, 255, 255, 255],
            "beyond the line's half-width"
        );
        assert_eq!(at(256, 461), [0, 255, 0, 255], "the point at y = 460.8");
        assert_eq!(
            at(256, 475),
            [255, 255, 255, 255],
            "beyond the point's radius"
        );
        // The line's round cap reaches its half-width past the last vertex.
        assert_eq!(at(463, 51), [0, 0, 255, 255]);
        assert_eq!(at(470, 51), [255, 255, 255, 255]);
    }
}

#[test]
fn prepare_reuses_its_frame_until_something_changes() {
    let mut renderer = headless();
    let archive = world();
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    let mut chart = renderer.map_chart(map).unwrap();
    let a = chart.prepare(&archive, (400, 300), 1.0).unwrap();
    let b = chart.prepare(&archive, (400, 300), 1.0).unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b));
    assert_eq!(a.size(), (400, 300));
    assert_eq!(a.pending_tiles(), 0);
    chart.edit_config(|c| c.camera.zoom = 0.5).unwrap();
    let c = chart.prepare(&archive, (400, 300), 1.0).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&a, &c));
    let d = chart.prepare(&archive, (400, 300), 2.0).unwrap();
    assert_eq!(d.size(), (800, 600));
    assert!(chart.edit_config(|c| c.camera.zoom = -1.0).is_err());
    assert_eq!(chart.config().unwrap().camera.zoom, 0.5, "a refused edit");
}

#[test]
fn a_pending_tile_shows_its_parent() {
    let mut renderer = headless();
    let mut archive = world();
    archive.max_level = 1;
    // Level 1: each quadrant filled blue, except 1/0/0, which is pending.
    for (x, y) in [(1, 0), (0, 1), (1, 1)] {
        archive.tiles.insert(
            id(1, x, y),
            tile(&[Section::rect(0, [-0.1, -0.1, 1.1, 1.1])]),
        );
    }
    archive.pending.insert(id(1, 0, 0));
    let config = MapConfig::new(MapCamera::new(0.0, 0.0, 1.0), Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_fill(RED));
    let map = renderer.register_map_chart(config).unwrap();
    let mut chart = renderer.map_chart(map).unwrap();
    let frame = chart.prepare(&archive, (1024, 1024), 1.0).unwrap();
    assert_eq!(frame.pending_tiles(), 1);
    assert_eq!(frame.pending_tile_ids(), [id(1, 0, 0)]);
    let image = chart
        .export_rgba_blocking(&archive, (1024, 1024), ExportOptions::panel(1.0))
        .unwrap();
    save(&image, "map_pending.png");
    // The pending quadrant (top left) shows level 0: the square's corner at
    // its lower right, white elsewhere.
    assert_eq!(pixel(&image, 100, 100), [255, 255, 255, 255]);
    assert_eq!(pixel(&image, 400, 400), [255, 0, 0, 255]);
    // The ready quadrants are filled to their edges.
    assert_eq!(pixel(&image, 1000, 20), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 20, 1000), [255, 0, 0, 255]);
    // The parent is cut at the pending tile's edge: below it, tile 1/0/1
    // is ready and red, and the parent's white corner does not show.
    assert_eq!(pixel(&image, 100, 600), [255, 0, 0, 255]);
}

#[test]
fn an_ancestor_shown_for_many_pending_tiles_draws_as_itself() {
    // Levels 1 and 2 all pending: every tile shows level 0, now drawn once in the
    // pending block's joined scissor. The picture is level 0's own.
    let mut renderer = headless();
    let mut pending = world();
    pending.max_level = 2;
    for level in 1..=2 {
        for y in 0..1 << level {
            for x in 0..1 << level {
                pending.pending.insert(id(level, x, y));
            }
        }
    }
    let mut only_root = world();
    only_root.max_level = 0;
    let a = renderer.register_map_chart(config(2.0)).unwrap();
    let b = renderer.register_map_chart(config(2.0)).unwrap();
    // The frame's draw calls, read from its debug form.
    let draws = |frame: &renderer::MapFrame| {
        let text = format!("{frame:?}");
        let rest = &text[text.find("draws: ").unwrap() + 7..];
        rest[..rest.find(',').unwrap()].parse::<usize>().unwrap()
    };
    let root_draws = draws(
        &renderer
            .map_chart(b)
            .unwrap()
            .prepare(&only_root, (2048, 2048), 1.0)
            .unwrap(),
    );
    let mut chart = renderer.map_chart(a).unwrap();
    let frame = chart.prepare(&pending, (2048, 2048), 1.0).unwrap();
    assert_eq!(frame.pending_tiles(), 16);
    // One draw per section, as level 0 alone, not one per pending tile.
    assert_eq!(draws(&frame), root_draws);
    let fallback = chart
        .export_rgba_blocking(&pending, (2048, 2048), ExportOptions::panel(1.0))
        .unwrap();
    let own = renderer
        .map_chart(b)
        .unwrap()
        .export_rgba_blocking(&only_root, (2048, 2048), ExportOptions::panel(1.0))
        .unwrap();
    save(&fallback, "map_pending_block.png");
    assert!(
        fallback.rgba == own.rgba,
        "the fallback differs from level 0 drawn alone"
    );
}

#[test]
fn a_repeated_world_lists_a_pending_tile_once() {
    let mut renderer = headless();
    let mut archive = world();
    archive.pending.insert(id(0, 0, 0));
    // Zoom 0 on a wide frame shows tile 0/0/0 three times.
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&archive, (1400, 512), 1.0)
        .unwrap();
    assert_eq!(frame.pending_tile_ids(), [id(0, 0, 0)]);
    assert_eq!(frame.pending_tiles(), 1);
}

#[test]
fn deeper_views_overzoom_the_deepest_level() {
    let mut renderer = headless();
    let archive = world();
    // Zoom 3 at the square's top-left corner (tile-local 0.25, 0.25 is
    // world (0.25, 0.25), lon -90, lat 66.51...).
    let [lon, lat] = model::map::mercator::world_to_lon_lat(0.25, 0.25);
    let config = MapConfig::new(MapCamera::new(lon, lat, 3.0), Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_fill(RED));
    let map = renderer.register_map_chart(config).unwrap();
    let image = renderer
        .map_chart(map)
        .unwrap()
        .export_rgba_blocking(&archive, (200, 200), ExportOptions::panel(1.0))
        .unwrap();
    save(&image, "map_overzoom.png");
    // The corner is at the frame's centre: red below and right of it.
    assert_eq!(pixel(&image, 150, 150), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 50, 50), [255, 255, 255, 255]);
    assert_eq!(pixel(&image, 150, 50), [255, 255, 255, 255]);
    assert_eq!(pixel(&image, 50, 150), [255, 255, 255, 255]);
}

#[test]
fn buffered_geometry_draws_once_at_tile_seams() {
    let mut renderer = headless();
    let mut archive = Archive {
        max_level: 1,
        ..Default::default()
    };
    // Every level-1 tile is covered to the edge of its buffer, so the
    // buffers of neighbours overlap; a half-transparent fill drawn twice
    // there would be darker.
    // The rings' edges along the buffer are where the tile clip cut them:
    // they lie outside the tile's pixels, so an outline never draws a seam.
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        archive.tiles.insert(
            id(1, x, y),
            tile(&[Section::rect(0, [-0.03, -0.03, 1.03, 1.03])]),
        );
    }
    let half = Color::new(0.0, 0.0, 0.0, 0.5);
    for outline in [false, true] {
        let mut style = MapLayerStyle::new(0).with_fill(half);
        if outline {
            style = style.with_line(BLUE, 4.0);
        }
        let config = MapConfig::new(MapCamera::new(0.0, 0.0, 1.0), Color::WHITE).with_layer(style);
        let map = renderer.register_map_chart(config).unwrap();
        // A fractional scale puts the seam between pixels.
        let image = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (300, 300), ExportOptions::panel(1.37))
            .unwrap();
        save(&image, &format!("map_seams_{outline}.png"));
        let first = pixel(&image, 0, 0);
        for y in 0..image.height {
            for x in 0..image.width {
                assert_eq!(pixel(&image, x, y), first, "pixel {x}, {y} ({outline})");
            }
        }
    }
}

/// `frame` drawn into a single-sampled target of the renderer's format
/// over white, read back as RGBA8.
fn draw_single_sampled(renderer: &Renderer, frame: &renderer::MapFrame) -> RasterImage {
    let (w, h) = frame.size();
    let device = renderer.device().clone();
    let queue = renderer.queue().clone();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("map single-sampled target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let row = (w * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("map single-sampled readback"),
        size: u64::from(row) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("map single-sampled paint"),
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
        frame.draw(&mut pass);
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .unwrap();
    let data = slice.get_mapped_range().unwrap();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let start = (y * row) as usize;
        rgba.extend_from_slice(&data[start..start + (w * 4) as usize]);
    }
    drop(data);
    buffer.unmap();
    RasterImage {
        width: w,
        height: h,
        rgba,
    }
}

#[test]
fn single_sampled_targets_draw_buffered_geometry_once() {
    // A single-sampled target has no per-pixel clip test: the scissor,
    // whose edges are whole pixels, is the tile's clip (the `_clipped`
    // fragment entries serve multisampled targets only).
    let mut renderer = headless();
    let mut archive = Archive {
        max_level: 1,
        ..Default::default()
    };
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        archive.tiles.insert(
            id(1, x, y),
            tile(&[Section::rect(0, [-0.03, -0.03, 1.03, 1.03])]),
        );
    }
    let half = Color::new(0.0, 0.0, 0.0, 0.5);
    let config = MapConfig::new(MapCamera::new(0.0, 0.0, 1.0), Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_fill(half));
    let map = renderer.register_map_chart(config).unwrap();
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&archive, (300, 300), 1.37)
        .unwrap();
    let image = draw_single_sampled(&renderer, &frame);
    save(&image, "map_seams_single_sampled.png");
    let first = pixel(&image, 0, 0);
    assert!(
        first[0] > 100 && first[0] < 155,
        "half black over white: {first:?}"
    );
    for y in 0..image.height {
        for x in 0..image.width {
            assert_eq!(pixel(&image, x, y), first, "pixel {x}, {y}");
        }
    }
}

#[test]
fn fill_outlines_draw_from_the_rings() {
    let mut renderer = headless();
    let mut archive = Archive::default();
    // A square with a square hole: two rings, two items of one feature,
    // the triangles indexing across them (as the importer writes them).
    let ring = |a: f64, b: f64| [v(a, a), v(b, a), v(b, b), v(a, b)];
    let mut vertices = ring(0.2, 0.8).to_vec();
    vertices.extend(ring(0.4, 0.6));
    #[rustfmt::skip]
    let indices = vec![
        0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5,
        2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
    ];
    let section = Section {
        layer: 0,
        kind: SectionKind::Fill,
        vertices,
        indices,
        starts: vec![0, 4, 8],
        edge_flags: Vec::new(),
    };
    archive.tiles.insert(id(0, 0, 0), tile(&[section]));
    let config = MapConfig::new(MapCamera::new(0.0, 0.0, 0.0), Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_fill(RED).with_line(BLUE, 4.0));
    let map = renderer.register_map_chart(config).unwrap();
    for scale in [1.0f32, 2.0] {
        let image = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(scale))
            .unwrap();
        save(&image, &format!("map_outline_{scale}x.png"));
        let s = scale as u32;
        let at = |x: u32, y: u32| pixel(&image, x * s, y * s);
        // Outer ring at 102.4 and 409.6, hole at 204.8 and 307.2.
        assert_eq!(at(256, 102), [0, 0, 255, 255], "the outer ring's top edge");
        assert_eq!(
            at(409, 256),
            [0, 0, 255, 255],
            "the outer ring's right edge"
        );
        assert_eq!(
            at(102, 256),
            [0, 0, 255, 255],
            "the closing edge, last vertex to first"
        );
        assert_eq!(at(204, 256), [0, 0, 255, 255], "the hole's closing edge");
        assert_eq!(at(256, 307), [0, 0, 255, 255], "the hole's bottom edge");
        assert_eq!(at(150, 150), [255, 0, 0, 255], "the fill");
        assert_eq!(at(256, 256), [255, 255, 255, 255], "inside the hole");
        assert_eq!(at(60, 60), [255, 255, 255, 255], "outside");
    }
}

#[test]
fn outlines_skip_the_edges_a_clip_made_at_1x_and_2x() {
    // The left half of a square, cut by a clip at x = 0.5: its ring's
    // edge 1, from (0.5, 0.2) to (0.5, 0.8), carries an edge flag and is
    // not stroked. Its neighbours, the top and bottom edges, keep their
    // whole ends for a translucent line too: the edge that is not drawn
    // takes no join pixels from them.
    let mut renderer = headless();
    let mut archive = Archive::default();
    let section = Section {
        layer: 0,
        kind: SectionKind::Fill,
        vertices: vec![v(0.2, 0.2), v(0.5, 0.2), v(0.5, 0.8), v(0.2, 0.8)],
        indices: vec![0, 1, 2, 0, 2, 3],
        starts: vec![0, 4],
        edge_flags: vec![1 << 1],
    };
    archive.tiles.insert(id(0, 0, 0), tile(&[section]));
    for line in [BLUE, Color::new(0.0, 0.0, 1.0, 0.5)] {
        let config = MapConfig::new(MapCamera::new(0.0, 0.0, 0.0), Color::WHITE)
            .with_layer(MapLayerStyle::new(0).with_fill(RED).with_line(line, 4.0));
        let map = renderer.register_map_chart(config).unwrap();
        for scale in [1.0f32, 2.0] {
            let image = renderer
                .map_chart(map)
                .unwrap()
                .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(scale))
                .unwrap();
            save(&image, &format!("map_cut_edge_{}_{scale}x.png", line.a));
            let s = scale as u32;
            let at = |x: u32, y: u32| pixel(&image, x * s, y * s);
            // The cut edge at x = 256: fill to its left, background to its
            // right, no stroke on either side.
            for y in 120..390 {
                assert_eq!(at(254, y), [255, 0, 0, 255], "fill left of the cut, y {y}");
                assert_eq!(
                    at(257, y),
                    [255, 255, 255, 255],
                    "no stroke right of the cut, y {y}"
                );
            }
            // The top and bottom edges are stroked evenly up to the cut.
            let (top, bottom) = (at(200, 102), at(200, 409));
            assert!(top[2] > 100 && bottom[2] > 100, "{top:?} {bottom:?}");
            for x in 150..=255 {
                assert_eq!(at(x, 102), top, "top edge at x {x}");
                assert_eq!(at(x, 409), bottom, "bottom edge at x {x}");
            }
            // Their round ends reach past the corner, into pixels nearer
            // the cut edge than to them: they draw there all the same.
            assert_ne!(at(256, 103), [255, 255, 255, 255], "the top edge's end");
            assert_ne!(at(256, 408), [255, 255, 255, 255], "the bottom edge's end");
        }
    }
}

#[test]
fn translucent_lines_are_not_darker_at_joins() {
    let mut renderer = headless();
    let mut archive = Archive::default();
    // A zigzag with sharp and shallow joins, and a ring whose closing join
    // is sharp; before #699's join fix every join blended twice.
    let zigzag = [
        [0.1, 0.2],
        [0.3, 0.45],
        [0.35, 0.15],
        [0.6, 0.4],
        [0.9, 0.35],
    ];
    let ring = [v(0.2, 0.6), v(0.8, 0.7), v(0.5, 0.75), v(0.25, 0.9)];
    archive.tiles.insert(
        id(0, 0, 0),
        tile(&[
            Section::line(0, &zigzag),
            Section {
                layer: 1,
                kind: SectionKind::Fill,
                vertices: ring.to_vec(),
                indices: vec![0, 1, 2, 0, 2, 3],
                starts: vec![0, 4],
                edge_flags: Vec::new(),
            },
        ]),
    );
    let half = Color::new(0.0, 0.0, 0.0, 0.5);
    let config = MapConfig::new(MapCamera::new(0.0, 0.0, 0.0), Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_line(half, 12.0))
        .with_layer(MapLayerStyle::new(1).with_line(half, 12.0));
    let map = renderer.register_map_chart(config).unwrap();
    for scale in [1.0f32, 2.0] {
        let image = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(scale))
            .unwrap();
        save(&image, &format!("map_joins_{scale}x.png"));
        let s = scale as u32;
        // Inside a straight stretch the line blends once.
        let once = pixel(&image, 256 * s, 333 * s)[0];
        let mut darkest = 255u8;
        for y in 0..image.height {
            for x in 0..image.width {
                darkest = darkest.min(pixel(&image, x, y)[0]);
            }
        }
        assert!(
            once < 200,
            "the probe lies on the ring's first edge: {once}"
        );
        // Every pixel around a join is drawn, once: no gap where the two
        // segments hand a pixel over.
        let joins = zigzag
            .iter()
            .chain(&[[0.2, 0.6], [0.8, 0.7], [0.5, 0.75], [0.25, 0.9]]);
        let reach = (5.0 * scale) as i32;
        for &[jx, jy] in joins {
            let (cx, cy) = ((jx * 512.0) as f32 * scale, (jy * 512.0) as f32 * scale);
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    if dx * dx + dy * dy > reach * reach {
                        continue;
                    }
                    let (x, y) = ((cx as i32 + dx) as u32, (cy as i32 + dy) as u32);
                    let r = pixel(&image, x, y)[0];
                    assert!(
                        r.abs_diff(once) <= 1,
                        "pixel {x}, {y} near the join at {jx}, {jy}: {r} against {once} at {scale}x"
                    );
                }
            }
        }
        assert!(
            darkest >= once.saturating_sub(1),
            "a join is darker than the line: {darkest} < {once} at {scale}x"
        );
    }
}

#[test]
fn worlds_repeat_east_and_west() {
    let mut renderer = headless();
    let archive = world();
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    // A frame three worlds wide shows the square three times.
    let image = renderer
        .map_chart(map)
        .unwrap()
        .export_rgba_blocking(&archive, (1536, 512), ExportOptions::panel(1.0))
        .unwrap();
    for world in 0..3 {
        assert_eq!(pixel(&image, 256 + 512 * world, 256), [255, 0, 0, 255]);
        assert_eq!(pixel(&image, 20 + 512 * world, 300), [255, 255, 255, 255]);
    }
}

/// G8 / rule 10: nothing in the map path caps a count. One tile carries
/// 200,000 points and 1,000 sections; 1,000 layer styles draw them.
#[test]
fn archives_past_any_count_draw() {
    let mut renderer = headless();
    let points: Vec<[f64; 2]> = (0..200_000)
        .map(|i| {
            let t = f64::from(i) / 200_000.0;
            [0.05 + 0.9 * t, 0.5 + 0.3 * (t * 40.0).sin()]
        })
        .collect();
    let mut sections = vec![Section::points(0, &points)];
    // Layer `l` is a 4 px square in a 40-column grid below the points.
    let corner = |layer: u32| {
        [
            0.05 + 0.0225 * f64::from(layer % 40),
            0.82 + 0.0064 * f64::from(layer / 40),
        ]
    };
    for layer in 1..1000u32 {
        let [x, y] = corner(layer);
        sections.push(Section::rect(layer, [x, y, x + 0.008, y + 0.008]));
    }
    let mut archive = Archive::default();
    archive.tiles.insert(id(0, 0, 0), tile(&sections));
    let mut config = MapConfig::new(MapCamera::new(0.0, 0.0, 0.0), Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_point(BLUE, 1.0));
    for layer in 1..1000u32 {
        config = config.with_layer(MapLayerStyle::new(layer).with_fill(RED));
    }
    let map = renderer.register_map_chart(config).unwrap();
    let mut chart = renderer.map_chart(map).unwrap();
    let frame = chart.prepare(&archive, (512, 512), 1.0).unwrap();
    assert_eq!(frame.pending_tiles(), 0);
    let image = chart
        .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(1.0))
        .unwrap();
    save(&image, "map_many.png");
    let blue = (0..image.height)
        .flat_map(|y| (0..image.width).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = pixel(&image, x, y);
            p[2] > 200 && p[0] < 100
        })
        .count();
    assert!(blue > 5_000, "the points draw: {blue} blue pixels");
    for layer in [1, 500, 999] {
        let [x, y] = corner(layer);
        let p = pixel(&image, (x * 512.0) as u32 + 2, (y * 512.0) as u32 + 2);
        assert_eq!(p, [255, 0, 0, 255], "layer {layer}'s square");
    }
}

#[test]
fn a_bad_payload_is_refused_with_its_tile() {
    let mut renderer = headless();
    let mut archive = Archive::default();
    archive.tiles.insert(id(0, 0, 0), b"not a tile".to_vec());
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    let error = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&archive, (256, 256), 1.0)
        .unwrap_err();
    assert!(
        matches!(
            error,
            renderer::FiggyError::Map(renderer::MapError::Tile { id, .. }) if id == self::id(0, 0, 0)
        ),
        "{error:?}"
    );
}

#[test]
fn picks_take_the_feature_on_top_at_1x_and_2x() {
    let mut renderer = headless();
    let mut archive = world();
    // A second point, inside the square: the point layer draws over the
    // fill, so it takes the pick there.
    archive.tiles.insert(
        id(0, 0, 0),
        tile(&[
            Section::rect(0, [0.25, 0.25, 0.75, 0.75]),
            Section::line(1, &[[0.1, 0.1], [0.5, 0.1], [0.9, 0.1]]),
            Section::points(2, &[[0.5, 0.9], [0.6, 0.6]]),
        ]),
    );
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    for scale in [1.0f32, 2.0] {
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&archive, (512, 512), scale)
            .unwrap();
        let at = |x: f32, y: f32| {
            let pick = frame.pick([x, y]).unwrap().resolve_blocking().unwrap();
            assert!(pick.is_none_or(|p| !p.label), "no labels here");
            pick.map(|p| p.feature)
        };
        assert_eq!(at(256.0, 256.0), Some(MapFeature::new(0, 0)), "the fill");
        assert_eq!(
            at(307.2, 307.2),
            Some(MapFeature::new(2, 1)),
            "a point over it"
        );
        assert_eq!(at(20.0, 300.0), None, "the background");
        assert_eq!(at(150.0, 51.0), Some(MapFeature::new(1, 0)), "the line");
        // Half-width 4 and a 3 px reach: 7.5 px from the line's axis.
        assert_eq!(at(150.0, 58.0), Some(MapFeature::new(1, 0)), "near it");
        assert_eq!(at(150.0, 60.0), None, "beyond the reach");
        assert_eq!(
            at(256.0, 471.0),
            Some(MapFeature::new(2, 0)),
            "near a point"
        );
        assert_eq!(at(256.0, 476.0), None);
        assert_eq!(at(-1.0, 10.0), None, "outside the frame");
        assert_eq!(at(f32::NAN, 10.0), None);
    }
}

#[test]
fn the_selected_feature_is_highlighted_at_1x_and_2x() {
    let mut renderer = headless();
    let archive = world();
    let amber = [255, 166, 0, 255];
    for (selected, inside, outside) in [
        // The line: drawn again 1 px wider each side in the highlight.
        (MapFeature::new(1, 0), [150, 54], [150, 58]),
        // The square's outline: its style's line (none here, so 1 px)
        // widened by 1 px each side, over the fill's edge at x = 128.
        (MapFeature::new(0, 0), [128, 256], [131, 256]),
        // The point: its radius 10 widened by 1.
        (MapFeature::new(2, 0), [256, 470], [256, 474]),
    ] {
        let map = renderer
            .register_map_chart(config(0.0).with_selected(Some(selected)))
            .unwrap();
        for scale in [1.0f32, 2.0] {
            let image = renderer
                .map_chart(map)
                .unwrap()
                .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(scale))
                .unwrap();
            save(
                &image,
                &format!("map_highlight_{}_{scale}x.png", selected.layer),
            );
            let s = scale as u32;
            let at = |[x, y]: [u32; 2]| pixel(&image, x * s, y * s);
            assert_eq!(at(inside), amber, "{selected:?} at {scale}x");
            assert_ne!(at(outside), amber, "{selected:?} at {scale}x");
            // Nothing else changes.
            if selected.layer != 0 {
                assert_eq!(at([256, 256]), [255, 0, 0, 255]);
            }
        }
    }
    // A selection in a layer no visible style draws, or of a feature no
    // tile holds, highlights nothing.
    let plain = renderer.register_map_chart(config(0.0)).unwrap();
    let reference = renderer
        .map_chart(plain)
        .unwrap()
        .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(1.0))
        .unwrap();
    for selected in [MapFeature::new(7, 0), MapFeature::new(1, 5)] {
        let map = renderer
            .register_map_chart(config(0.0).with_selected(Some(selected)))
            .unwrap();
        let image = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(1.0))
            .unwrap();
        assert_eq!(image.rgba, reference.rgba, "{selected:?}");
    }
}

#[test]
fn step_selection_walks_dense_feature_ids_and_layers() {
    let mut renderer = headless();
    let mut archive = world();
    archive.features = Some(3);
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    let mut chart = renderer.map_chart(map).unwrap();
    let selected = |chart: &renderer::MapChartMut<'_>| chart.config().unwrap().selected;
    assert!(!chart.step_selection(&archive, 0, 0).unwrap());
    assert!(chart.step_selection(&archive, 1, 0).unwrap());
    assert_eq!(selected(&chart), Some(MapFeature::new(0, 0)), "the first");
    chart.step_selection(&archive, 1, 0).unwrap();
    assert_eq!(selected(&chart), Some(MapFeature::new(0, 1)));
    chart.step_selection(&archive, -2, 0).unwrap();
    assert_eq!(selected(&chart), Some(MapFeature::new(0, 2)), "wraps back");
    chart.step_selection(&archive, 1, 0).unwrap();
    assert_eq!(selected(&chart), Some(MapFeature::new(0, 0)), "wraps on");
    chart.step_selection(&archive, 0, 1).unwrap();
    assert_eq!(selected(&chart), Some(MapFeature::new(1, 0)), "next layer");
    chart.step_selection(&archive, 0, 2).unwrap();
    assert_eq!(
        selected(&chart),
        Some(MapFeature::new(0, 0)),
        "wraps layers"
    );
    // A source without counts stops at 0 and runs on without wrapping.
    archive.features = None;
    assert!(!chart.step_selection(&archive, -1, 0).unwrap());
    chart.step_selection(&archive, 5, 0).unwrap();
    assert_eq!(selected(&chart), Some(MapFeature::new(0, 5)));
}

#[cfg(feature = "serde")]
#[test]
fn the_document_round_trips_with_its_selection() {
    let config = config(3.5)
        .with_selected(Some(MapFeature::new(2, 41)))
        .with_layer(MapLayerStyle::new(3).with_name("roads"));
    let json = serde_json::to_string(&config).unwrap();
    let back: MapConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, config);
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
    // A phase 2 document (no selection, highlight or names) reads back
    // with the defaults and saves unchanged.
    let old = r#"{"camera":{"lon":0.0,"lat":0.0,"zoom":1.0},"background":{"r":1.0,"g":1.0,"b":1.0,"a":1.0},"layers":[{"layer":0,"line_width":1.0,"point_radius":3.0}]}"#;
    let read: MapConfig = serde_json::from_str(old).unwrap();
    assert_eq!(read.selected, None);
    assert_eq!(serde_json::to_string(&read).unwrap(), old);
}

/// `config(0)` with a title, a legend and a scale bar.
fn decorated() -> MapConfig {
    let mut c = config(0.0)
        .with_title("World")
        .with_legend(Some(MapLegend::new()))
        .with_scale_bar(Some(MapScaleBar::new()));
    c.layers[0] = c.layers[0].clone().with_name("land");
    c
}

/// How many pixels of `image` in `r` (logical, at `s`) are dark: text and
/// bar ink.
fn dark(image: &RasterImage, r: RectF, s: u32) -> usize {
    let (x0, y0) = ((r.x.max(0.0) as u32) * s, (r.y.max(0.0) as u32) * s);
    let (x1, y1) = (
        (((r.x + r.width) as u32) * s).min(image.width),
        (((r.y + r.height) as u32) * s).min(image.height),
    );
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = pixel(image, x, y);
            p[0] < 120 && p[1] < 120 && p[2] < 120
        })
        .count()
}

#[test]
fn the_title_legend_and_scale_bar_draw_over_the_map_at_1x_and_2x() {
    let mut renderer = headless();
    let archive = world();
    let map = renderer.register_map_chart(decorated()).unwrap();
    for scale in [1.0f32, 2.0] {
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&archive, (512, 560), scale)
            .unwrap();
        let config = renderer.map_chart(map).unwrap().config().unwrap().clone();
        let ids: Vec<DecorationId> = frame.decoration_ids().map(|(_, id)| id).collect();
        assert_eq!(
            ids,
            [
                DecorationId::DataArea,
                DecorationId::ChartTitle,
                DecorationId::ScaleBar,
                DecorationId::Legend
            ]
        );
        let bounds = |id: DecorationId| {
            frame
                .decoration_bounds(&config, frame.decoration(&id).unwrap())
                .unwrap()
        };
        let area = bounds(DecorationId::DataArea);
        // The title band takes the top; the map fills the rest.
        assert!(area.y > 20.0 && area.y < 48.0, "{area:?}");
        assert_eq!((area.x, area.width), (0.0, 512.0));
        assert!((area.y + area.height - 560.0).abs() < 1e-3);
        let title = bounds(DecorationId::ChartTitle);
        assert!(title.y + title.height <= area.y, "{title:?} above {area:?}");
        assert!((title.x + title.width * 0.5 - 256.0).abs() < 1.0, "centred");
        let legend = bounds(DecorationId::Legend);
        assert!(legend.x + legend.width <= 502.5 && legend.y >= area.y + 9.5);
        let bar = bounds(DecorationId::ScaleBar);
        assert!(bar.x >= 9.5 && bar.y + bar.height <= 550.5, "{bar:?}");

        let image = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 560), ExportOptions::panel(scale))
            .unwrap();
        save(&image, &format!("map_decorated_{scale}x.png"));
        let s = scale as u32;
        assert!(dark(&image, title, s) > 20 * s as usize, "the title's ink");
        assert!(
            dark(&image, legend, s) > 20 * s as usize,
            "the legend's text"
        );
        assert!(
            dark(&image, bar, s) > 40 * s as usize,
            "the bar and its label"
        );
        // The legend's swatch is the land's red; the box sits on white.
        let at = |x: f32, y: f32| pixel(&image, (x * scale) as u32, (y * scale) as u32);
        assert_eq!(at(legend.x + 14.0, legend.y + 14.0), [255, 0, 0, 255]);
        // The map moved down by the band: the square's centre is the
        // area's centre.
        let centre = [256.0, area.y + area.height * 0.5];
        assert_eq!(at(centre[0], centre[1]), [255, 0, 0, 255]);
        let pick = frame.pick(centre).unwrap().resolve_blocking().unwrap();
        assert_eq!(pick.map(|p| p.feature), Some(MapFeature::new(0, 0)));
        // Above the area, in the title band, no feature is picked.
        assert_eq!(
            frame
                .pick([256.0, 2.0])
                .unwrap()
                .resolve_blocking()
                .unwrap(),
            None
        );
    }
}

#[test]
fn a_map_without_decorations_draws_as_before() {
    let mut renderer = headless();
    let archive = world();
    // `config` has none: the map fills the canvas (the phase 2 tests check
    // its pixels). A legend over the map is the only change it makes.
    let plain = renderer.register_map_chart(config(0.0)).unwrap();
    let frame = renderer
        .map_chart(plain)
        .unwrap()
        .prepare(&archive, (512, 512), 1.0)
        .unwrap();
    let config = config(0.0);
    let area = frame
        .decoration_bounds(&config, frame.decoration(&DecorationId::DataArea).unwrap())
        .unwrap();
    assert_eq!(
        area,
        RectF {
            x: 0.0,
            y: 0.0,
            width: 512.0,
            height: 512.0
        }
    );
    assert_eq!(frame.decoration_ids().count(), 1, "only the data area");
}

#[test]
fn decorations_drag_snap_and_the_map_resizes() {
    let mut renderer = headless();
    let archive = world();
    let map = renderer.register_map_chart(decorated()).unwrap();
    let mut config = renderer.map_chart(map).unwrap().config().unwrap().clone();
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&archive, (512, 560), 1.0)
        .unwrap();
    let legend = frame.decoration(&DecorationId::Legend).unwrap();
    let before = frame.decoration_bounds(&config, legend).unwrap();
    // The legend is on top where it overlaps the map.
    let inside = [before.x + 4.0, before.y + 4.0];
    assert_eq!(frame.decoration_at(&config, inside), Some(legend));
    assert_eq!(frame.decoration_at(&config, [-1.0, 4.0]), None);
    assert_eq!(
        frame.drag_decoration(&mut config, legend, -40.0, 25.0),
        Some(NudgeResult::Moved)
    );
    assert_eq!(
        config.decorations.effective_offset(&DecorationId::Legend),
        [-40.0, 25.0]
    );
    let moved = frame.decoration_bounds(&config, legend).unwrap();
    assert_eq!((moved.x, moved.y), (before.x - 40.0, before.y + 25.0));
    // Off the canvas is refused and changes nothing.
    let kept = config.clone();
    assert!(matches!(
        frame.drag_decoration(&mut config, legend, 900.0, 0.0),
        Some(NudgeResult::Rejected(_))
    ));
    assert_eq!(config, kept);
    // A snapped drag of the title lands on the canvas centre line.
    let title = frame.decoration(&DecorationId::ChartTitle).unwrap();
    let mut snap = renderer::layout::DragSnap::new(1.0);
    frame
        .drag_decoration_snapped(&mut config, title, 3.0, 0.0, &mut snap)
        .unwrap();
    let t = frame.decoration_bounds(&config, title).unwrap();
    assert!(
        (t.x + t.width * 0.5 - 256.0).abs() < 0.5,
        "snapped back {t:?}"
    );
    // The data area resizes from its corner; the map follows it.
    let area = frame.decoration(&DecorationId::DataArea).unwrap();
    let a = frame.decoration_bounds(&config, area).unwrap();
    let corner = [a.x + a.width, a.y + a.height];
    let handle = frame
        .decoration_resize_handle(&config, area, corner)
        .expect("the corner handle");
    assert_eq!(
        frame.resize_decoration(&mut config, area, handle, -112.0, -120.0),
        Some(NudgeResult::Moved)
    );
    let resized = config.decorations.data_area.unwrap();
    assert_eq!((resized.width, resized.height), (400.0, a.height - 120.0));
    renderer
        .map_chart(map)
        .unwrap()
        .set_config(config.clone())
        .unwrap();
    let image = renderer
        .map_chart(map)
        .unwrap()
        .export_rgba_blocking(&archive, (512, 560), ExportOptions::panel(1.0))
        .unwrap();
    save(&image, "map_resized.png");
    let centre = [
        resized.x + resized.width * 0.5,
        resized.y + resized.height * 0.5,
    ];
    assert_eq!(
        pixel(&image, centre[0] as u32, centre[1] as u32),
        [255, 0, 0, 255]
    );
    // Right of the area the map is cut: the background shows.
    assert_eq!(pixel(&image, 450, 300), [255, 255, 255, 255]);
}

#[test]
fn the_selected_decoration_draws_its_selection_box() {
    let mut renderer = headless();
    let archive = world();
    let map = renderer.register_map_chart(decorated()).unwrap();
    let export = |renderer: &mut Renderer| {
        renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 560), ExportOptions::panel(1.0))
            .unwrap()
    };
    let plain = export(&mut renderer);
    renderer
        .map_chart(map)
        .unwrap()
        .edit_config(|c| c.decorations.selected = Some(DecorationId::Legend))
        .unwrap();
    let selected = export(&mut renderer);
    save(&selected, "map_legend_selected.png");
    assert_ne!(plain.rgba, selected.rgba);
    // A frame is rebuilt for the selection, with no tile copied again
    // (checked by the unit tests), and the same frame comes back while
    // nothing changes.
    let mut chart = renderer.map_chart(map).unwrap();
    let a = chart.prepare(&archive, (512, 560), 1.0).unwrap();
    let b = chart.prepare(&archive, (512, 560), 1.0).unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b));
}

#[test]
fn the_annotation_layer_draws_over_the_map_and_exports() {
    use renderer::{Anchor, Annotation, AnnotationKind, AnnotationLayer, BoxStyle};
    let mut renderer = headless();
    let archive = world();
    let note = Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio { x: 0.2, y: 0.8 },
        text: renderer::text::RichText::plain("note", Color::BLACK, 14.0, ""),
        box_style: Some(
            BoxStyle::new()
                .with_fill(Color::WHITE)
                .with_border_color(Color::BLACK)
                .with_border_width(1.0)
                .with_padding(8.0),
        ),
        align: Default::default(),
        angle_degrees: None,
    });
    let config = config(0.0).with_annotations(AnnotationLayer::new().with_items(vec![note]));
    let map = renderer.register_map_chart(config.clone()).unwrap();
    for scale in [1.0f32, 2.0] {
        let mut chart = renderer.map_chart(map).unwrap();
        let frame = chart.prepare(&archive, (512, 512), scale).unwrap();
        let layer = chart.prepare_annotations(&frame).unwrap();
        assert!(layer.draws_overlay());
        assert!(layer.render_warnings().is_empty());
        assert_eq!(layer.size(), frame.size());
        let again = chart.prepare_annotations(&frame).unwrap();
        assert!(layer.shares_rasters_with(&again), "cached");
        let id = layer.annotations().entries().next().unwrap().0;
        let bounds = layer.annotations().bounds(id).unwrap();
        // Anchored at 20 % across and 80 % down the map.
        assert!(bounds.contains(102.4, 409.6), "{bounds:?}");
        let image = chart
            .export_rgba_blocking(&archive, (512, 512), ExportOptions::panel(scale))
            .unwrap();
        save(&image, &format!("map_annotation_{scale}x.png"));
        assert!(dark(&image, bounds, scale as u32) > 10, "the note's text");
    }
}

#[cfg(feature = "serde")]
#[test]
fn decorations_round_trip_and_title_offsets_are_refused() {
    let mut config = decorated();
    config.decorations = config.decorations.clone().with_data_area(Some(RectF {
        x: 10.0,
        y: 40.0,
        width: 300.0,
        height: 200.0,
    }));
    config.decorations.selected = Some(DecorationId::ScaleBar);
    let json = serde_json::to_string(&config).unwrap();
    let back: MapConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, config);
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
    // The title is written without offsets: they live in `decorations`.
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(value["chart_title"].get("offset_x").is_none());
    let mut bad = decorated();
    bad.chart_title.as_mut().unwrap().offset_x = 5.0;
    assert_eq!(bad.validate(), Err(renderer::MapConfigError::TitleOffsets));
    let mut bad = decorated();
    bad.legend.as_mut().unwrap().font_size = 0.0;
    assert_eq!(bad.validate(), Err(renderer::MapConfigError::Text));
}

/// Run `future` on this thread; the renderer's poll thread completes the
/// readback's map and wakes it.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(std::sync::Arc::new(Unpark(std::thread::current())));
    let mut context = std::task::Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::park();
    }
}

/// A map export in two halves (#722) is the awaited export's image at 1x
/// and 2x. The source is lent to the first half only, and the renderer is
/// free while the ticket is pending: another export runs before it
/// resolves.
#[test]
fn a_map_export_ticket_resolves_to_the_awaited_image() {
    let mut renderer = headless();
    let map = renderer
        .register_map_chart(config(0.0).with_title("Ticket"))
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let options = ExportOptions::panel(scale);
        let archive = world();
        let expected = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 512), options)
            .unwrap();
        let begin = |renderer: &mut Renderer| {
            let archive = world();
            match renderer
                .map_chart(map)
                .unwrap()
                .begin_export_rgba(&archive, (512, 512), options)
                .unwrap()
            {
                renderer::ExportStep::Submitted(ticket) => ticket,
                renderer::ExportStep::NotReady(_) => {
                    panic!("a map export waits for no compile")
                }
            }
        };
        let first = begin(&mut renderer);
        let second = begin(&mut renderer);
        let between = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&archive, (512, 512), options)
            .unwrap();
        assert!(between.rgba == expected.rgba);
        for ticket in [second, first] {
            let image = block_on(ticket.resolve()).unwrap();
            assert_eq!(
                (image.width, image.height),
                (expected.width, expected.height)
            );
            assert!(image.rgba == expected.rgba, "{scale}x");
        }
    }
}

/// A resident tile draws from the arena without its payload (#722): once
/// prepared, the source may forget it (answer `Pending`), and the export
/// at 1x and 2x is the same image, with nothing pending.
#[test]
fn a_resident_tile_draws_after_the_source_releases_it() {
    let mut renderer = headless();
    let map = renderer.register_map_chart(config(0.0)).unwrap();
    let archive = world();
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&archive, (512, 512), 1.0)
        .unwrap();
    assert_eq!(frame.pending_tiles(), 0);
    let mut released = Archive {
        max_level: archive.max_level,
        ..Archive::default()
    };
    released.pending.insert(id(0, 0, 0));
    for scale in [1.0f32, 2.0] {
        let options = ExportOptions::panel(scale);
        let mut chart = renderer.map_chart(map).unwrap();
        let expected = chart
            .export_rgba_blocking(&archive, (512, 512), options)
            .unwrap();
        let image = chart
            .export_rgba_blocking(&released, (512, 512), options)
            .unwrap();
        assert!(image.rgba == expected.rgba, "{scale}x");
    }
    let mut edited = renderer.map_chart(map).unwrap();
    edited.edit_config(|c| c.camera.lon = 3.0).unwrap();
    let frame = edited.prepare(&released, (512, 512), 1.0).unwrap();
    assert_eq!(frame.pending_tiles(), 0, "resident, so not pending");
}
