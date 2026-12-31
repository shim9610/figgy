//! Map features coloured and sized by a value column (#1041): one value per
//! layer-wide feature id, added with `add_column` and read in place by the
//! map shader. Colour by value through the colour bar, by category through
//! a table, a missing value in the colour bar's `nan_color`, point radii
//! through a size map, the highlight and the pick on the mapped radius, a
//! column upload drawing again, the colour bar and size legend on the map,
//! and counts past any size the code could cap.
#![cfg(all(not(target_arch = "wasm32"), feature = "map"))]

use std::collections::HashMap;

use model::map::fgm::{self, SectionData, SectionKind};
use renderer::Color;
use renderer::data_config::{PointSizeMap, SizeScale};
use renderer::{
    ColorBarOptions, ColorMap, DecorationId, ExportOptions, MapCamera, MapConfig, MapFeature,
    MapLayerStyle, MapSource, PolygonCategory, PolygonColor, RasterImage, Renderer, TileId,
    TileReply, layout::NudgeResult,
};

const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);
const BLUE: Color = Color::new(0.0, 0.0, 1.0, 1.0);
const GREEN: Color = Color::new(0.0, 1.0, 0.0, 1.0);
const MAGENTA: Color = Color::new(1.0, 0.0, 1.0, 1.0);
const GREY: Color = Color::new(0.5, 0.5, 0.5, 1.0);

#[derive(Default)]
struct Archive {
    tiles: HashMap<TileId, Vec<u8>>,
}

impl MapSource for Archive {
    fn max_level(&self) -> u8 {
        0
    }
    fn tile(&self, id: TileId) -> TileReply<'_> {
        self.tiles
            .get(&id)
            .map_or(TileReply::Empty, |bytes| TileReply::Ready(bytes))
    }
}

fn v(x: f64, y: f64) -> u32 {
    fgm::pack_vertex(
        fgm::quantize(x, fgm::DEFAULT_BUFFER),
        fgm::quantize(y, fgm::DEFAULT_BUFFER),
    )
}

struct Section {
    layer: u32,
    kind: SectionKind,
    vertices: Vec<u32>,
    indices: Vec<u32>,
    starts: Vec<u32>,
}

impl Section {
    /// Rectangles, one feature each (ids 0, 1, …).
    fn rects(layer: u32, rects: &[[f64; 4]]) -> Self {
        let mut s = Self {
            layer,
            kind: SectionKind::Fill,
            vertices: Vec::new(),
            indices: Vec::new(),
            starts: vec![0],
        };
        for (k, [x0, y0, x1, y1]) in rects.iter().copied().enumerate() {
            s.vertices
                .extend([v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]);
            let b = 4 * k as u32;
            s.indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
            s.starts.push(b + 4);
        }
        s
    }
    /// Horizontal lines, one feature each.
    fn lines(layer: u32, ys: &[f64]) -> Self {
        let mut s = Self {
            layer,
            kind: SectionKind::Line,
            vertices: Vec::new(),
            indices: Vec::new(),
            starts: vec![0],
        };
        for (k, y) in ys.iter().copied().enumerate() {
            s.vertices.extend([v(0.1, y), v(0.9, y)]);
            s.starts.push(2 * (k as u32 + 1));
        }
        s
    }
    /// Points, one feature each.
    fn points(layer: u32, points: &[[f64; 2]]) -> Self {
        Self {
            layer,
            kind: SectionKind::Point,
            vertices: points.iter().map(|p| v(p[0], p[1])).collect(),
            indices: Vec::new(),
            starts: (0..=points.len() as u32).collect(),
        }
    }
}

fn archive(sections: &[Section]) -> Archive {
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
            edge_flags: &[],
            labels: &[],
            strings: &[],
        })
        .collect();
    let mut out = Vec::new();
    fgm::write_tile(&data, fgm::DEFAULT_BUFFER, &mut out).unwrap();
    let mut archive = Archive::default();
    archive.tiles.insert(TileId { z: 0, x: 0, y: 0 }, out);
    archive
}

fn headless() -> Renderer {
    let mut renderer =
        Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer");
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .expect("GPU picking");
    renderer
}

/// A red-to-blue colour bar over `0..1` with a magenta `nan_color`; hidden
/// unless `visible`, so a pixel test reads the map alone.
fn colorbar(visible: bool) -> ColorBarOptions {
    let mut bar = ColorBarOptions::new();
    bar.visible = visible;
    bar.colormap = ColorMap::Custom {
        stops: vec![RED, BLUE],
    };
    bar.nan_color = MAGENTA;
    bar.axis.min = 0.0;
    bar.axis.max = 1.0;
    bar.axis.major_spacing = 0.25;
    bar
}

fn config() -> MapConfig {
    MapConfig::new(MapCamera::new(0.0, 0.0, 0.0), Color::WHITE)
}

fn pixel(image: &RasterImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.rgba[i..i + 4].try_into().unwrap()
}

fn near(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tolerance)
}

fn rgba8(c: Color) -> [u8; 4] {
    [c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8)
}

fn save(image: &RasterImage, name: &str) {
    if let Some(dir) = std::env::var_os("FIGGY_MAP_PNG_DIR") {
        let png = renderer::encode_png(image).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
    }
}

fn export(
    renderer: &mut Renderer,
    map: renderer::MapChartId,
    a: &Archive,
    scale: f32,
) -> RasterImage {
    renderer
        .map_chart(map)
        .unwrap()
        .export_rgba_blocking(a, (512, 512), ExportOptions::panel(scale))
        .unwrap()
}

/// Three squares across the middle of the world, features 0, 1 and 2,
/// their centres at x = 102.4, 256 and 409.6, y = 256 (zoom 0, 512 px).
fn squares() -> Archive {
    archive(&[Section::rects(
        0,
        &[
            [0.15, 0.45, 0.25, 0.55],
            [0.45, 0.45, 0.55, 0.55],
            [0.75, 0.45, 0.85, 0.55],
        ],
    )])
}

#[test]
fn fills_take_the_colour_bar_colour_of_their_value_and_nan_without_one() {
    let mut renderer = headless();
    let a = squares();
    // Feature 3 has no row: it would read past the column.
    renderer
        .add_column("v", &vec![0.0f64, 0.5, f64::NAN])
        .unwrap();
    let map = renderer
        .register_map_chart(
            config()
                .with_layer(
                    MapLayerStyle::new(0).with_fill_by(PolygonColor::Value { column: "v".into() }),
                )
                .with_colorbar(Some(colorbar(false))),
        )
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &a, scale);
        save(&image, &format!("map_value_fill_{scale}x.png"));
        let s = scale as u32;
        let at = |x: u32, y: u32| pixel(&image, x * s, y * s);
        assert_eq!(at(102, 256), rgba8(RED), "value 0 at {scale}x");
        // The ramp's middle, blended as the colour bar blends it.
        let mid = rgba8(colorbar(false).colormap.sample(0.5));
        assert!(
            near(at(256, 256), mid, 1),
            "value 0.5: {:?} vs {mid:?}",
            at(256, 256)
        );
        assert_eq!(at(409, 256), rgba8(MAGENTA), "NaN at {scale}x");
        assert_eq!(at(20, 20), [255, 255, 255, 255], "the background");
    }
}

#[test]
fn lines_take_their_category_colour_and_their_own_past_the_table() {
    let mut renderer = headless();
    let a = archive(&[Section::lines(1, &[0.2, 0.5, 0.8])]);
    renderer.add_column("k", &vec![1.0f32, 0.0, 7.0]).unwrap();
    let table: std::sync::Arc<[PolygonCategory]> = vec![
        PolygonCategory::new("a", RED),
        PolygonCategory::new("b", GREEN),
    ]
    .into();
    let map = renderer
        .register_map_chart(
            config().with_layer(MapLayerStyle::new(1).with_line(GREY, 8.0).with_line_by(
                PolygonColor::Category {
                    column: "k".into(),
                    categories: table,
                },
            )),
        )
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &a, scale);
        let s = scale as u32;
        let at = |y: u32| pixel(&image, 256 * s, y * s);
        assert_eq!(at(102), rgba8(GREEN), "category 1 at {scale}x");
        assert_eq!(at(256), rgba8(RED), "category 0 at {scale}x");
        assert_eq!(at(410), rgba8(GREY), "past the table: its own colour");
    }
}

/// Points at the world's centre and left, sized by `r` over 0..10 onto
/// 4..24 px by radius.
fn sized(renderer: &mut Renderer, selected: Option<MapFeature>) -> (renderer::MapChartId, Archive) {
    let a = archive(&[Section::points(2, &[[0.5, 0.5], [0.2, 0.5], [0.8, 0.5]])]);
    if renderer
        .add_column("r", &vec![10.0f64, 0.0, f64::NAN])
        .is_err()
    {
        // Already there from an earlier call on this renderer.
    }
    let mut size = PointSizeMap::new("r", 0.0, 10.0, 4.0, 24.0);
    size.scale = SizeScale::Radius;
    let map = renderer
        .register_map_chart(
            config()
                .with_layer(
                    MapLayerStyle::new(2)
                        .with_point(GREEN, 3.0)
                        .with_point_size_map(Some(size)),
                )
                .with_selected(selected),
        )
        .unwrap();
    (map, a)
}

#[test]
fn points_take_their_mapped_radius_and_skip_without_a_value() {
    let mut renderer = headless();
    let (map, a) = sized(&mut renderer, None);
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &a, scale);
        save(&image, &format!("map_value_size_{scale}x.png"));
        let s = scale as u32;
        let at = |x: u32, y: u32| pixel(&image, x * s, y * s);
        // Feature 0: radius 24 at (256, 256).
        assert_eq!(at(256 + 22, 256), rgba8(GREEN), "inside radius 24");
        assert_eq!(at(256 + 26, 256), [255; 4], "past it");
        // Feature 1: radius 4 at (102.4, 256).
        assert_eq!(at(102, 256), rgba8(GREEN));
        assert_eq!(at(102 + 7, 256), [255; 4], "past radius 4");
        // Feature 2 has no value: no point.
        assert_eq!(at(409, 256), [255; 4], "no value, no point");
    }
}

#[test]
fn the_highlight_and_the_pick_use_the_mapped_radius() {
    let mut renderer = headless();
    let (map, a) = sized(&mut renderer, Some(MapFeature::new(2, 0)));
    let amber = [255, 166, 0, 255];
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &a, scale);
        let s = scale as u32;
        // Radius 24 widened by 1: the ring at 24.5 is the highlight.
        assert_eq!(pixel(&image, (256 + 24) * s, 256 * s), amber, "{scale}x");
        assert_ne!(pixel(&image, (256 + 27) * s, 256 * s), amber);
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&a, (512, 512), scale)
            .unwrap();
        let at = |x: f32| {
            frame
                .pick([x, 256.0])
                .unwrap()
                .resolve_blocking()
                .unwrap()
                .map(|p| p.feature)
        };
        // 20 px from the centre: inside the mapped radius, far past the
        // style's 3.
        assert_eq!(at(276.0), Some(MapFeature::new(2, 0)), "{scale}x");
        assert_eq!(at(256.0 + 30.0), None, "past radius + reach");
        assert_eq!(at(409.6), None, "a point without a value is not drawn");
    }
}

#[test]
fn a_column_upload_draws_again_and_a_missing_column_is_refused() {
    let mut renderer = headless();
    let a = squares();
    let style = MapLayerStyle::new(0).with_fill_by(PolygonColor::Value { column: "w".into() });
    let map = renderer
        .register_map_chart(
            config()
                .with_layer(style)
                .with_colorbar(Some(colorbar(false))),
        )
        .unwrap();
    let missing = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&a, (512, 512), 1.0)
        .unwrap_err();
    assert!(
        matches!(&missing, renderer::FiggyError::UnknownColumn { id } if id == "w"),
        "{missing:?}"
    );
    renderer.add_column("w", &vec![0.0f64; 3]).unwrap();
    let first = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&a, (512, 512), 1.0)
        .unwrap();
    let again = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&a, (512, 512), 1.0)
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &again), "nothing changed");
    // An unrelated column's upload draws again too: the pool moved.
    renderer.add_column("other", &vec![1.0f64; 4]).unwrap();
    renderer.remove_column("w").unwrap();
    renderer.add_column("w", &vec![1.0f64; 3]).unwrap();
    let after = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&a, (512, 512), 1.0)
        .unwrap();
    assert!(!std::sync::Arc::ptr_eq(&first, &after));
    let image = export(&mut renderer, map, &a, 1.0);
    assert_eq!(pixel(&image, 256, 256), rgba8(BLUE), "the new values");
}

#[test]
fn a_streamed_column_is_refused() {
    let mut renderer = headless();
    renderer
        .register_streamed_columns(vec![renderer::StreamColumn {
            id: "s".into(),
            len: 3,
            revision: 1,
            encoding: renderer::StreamEncoding::ScalarF32,
            replay: renderer::StreamReplay::RandomAccess,
            statistics: renderer::StreamStatistics::Unknown,
        }])
        .unwrap();
    let map = renderer
        .register_map_chart(
            config()
                .with_layer(
                    MapLayerStyle::new(0).with_fill_by(PolygonColor::Value { column: "s".into() }),
                )
                .with_colorbar(Some(colorbar(false))),
        )
        .unwrap();
    let error = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&squares(), (512, 512), 1.0)
        .unwrap_err();
    assert!(
        matches!(
            error,
            renderer::FiggyError::InvalidConfig {
                kind: renderer::RuleKind::StreamedMapColumn,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn features_past_any_count_the_code_could_cap_draw_their_values() {
    // 70,000 points (past 16-bit ids and any table size) in one section:
    // all but the last in a corner with value 0, the last at the centre
    // with value 1.
    let n = 70_000usize;
    let mut points = vec![[0.05, 0.05]; n];
    points[n - 1] = [0.5, 0.5];
    let a = archive(&[Section::points(2, &points)]);
    let mut values = vec![0.0f32; n];
    values[n - 1] = 1.0;
    let mut renderer = headless();
    renderer.add_column("big", &values).unwrap();
    let map = renderer
        .register_map_chart(
            config()
                .with_layer(MapLayerStyle::new(2).with_point(GREY, 6.0).with_point_by(
                    PolygonColor::Value {
                        column: "big".into(),
                    },
                ))
                .with_colorbar(Some(colorbar(false))),
        )
        .unwrap();
    let image = export(&mut renderer, map, &a, 1.0);
    assert_eq!(pixel(&image, 256, 256), rgba8(BLUE), "feature {}", n - 1);
    assert_eq!(pixel(&image, 25, 25), rgba8(RED), "the others");
}

#[test]
fn the_colour_bar_and_size_legend_draw_select_and_drag_at_1x_and_2x() {
    let mut renderer = headless();
    let (_, a) = sized(&mut renderer, None);
    let mut size = PointSizeMap::new("r", 0.0, 10.0, 4.0, 24.0);
    size.scale = SizeScale::Radius;
    let mut document = config()
        .with_layer(
            MapLayerStyle::new(2)
                .with_point(GREEN, 3.0)
                .with_point_size_map(Some(size))
                .with_point_by(PolygonColor::Value { column: "r".into() }),
        )
        .with_colorbar(Some(colorbar(true)))
        .with_size_legend(Some(renderer::size_legend::SizeLegend::new("")));
    let map = renderer.register_map_chart(document.clone()).unwrap();
    for scale in [1.0f32, 2.0] {
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&a, (512, 512), scale)
            .unwrap();
        let image = export(&mut renderer, map, &a, scale);
        save(&image, &format!("map_value_legends_{scale}x.png"));
        let s = scale as u32;
        for id in [
            DecorationId::ColorBar,
            DecorationId::SizeLegend,
            DecorationId::SizeLegendTitle,
        ] {
            let hit = frame.decoration(&id);
            if id == DecorationId::SizeLegendTitle {
                // The size legend has no title here.
                assert!(hit.is_none());
                continue;
            }
            let hit = hit.unwrap_or_else(|| panic!("{id:?} is registered"));
            let r = frame.decoration_bounds(&document, hit).unwrap();
            // Inside the map's data area, and inked.
            assert!(
                r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= 512.0 && r.y + r.height <= 512.0,
                "{id:?} {r:?}"
            );
            let centre = [r.x + r.width * 0.5, r.y + r.height * 0.5];
            assert_eq!(frame.decoration_at(&document, centre), Some(hit), "{id:?}");
            let inked = (r.y as u32..(r.y + r.height) as u32)
                .flat_map(|y| (r.x as u32..(r.x + r.width) as u32).map(move |x| (x, y)))
                .filter(|&(x, y)| pixel(&image, x * s, y * s) != [255; 4])
                .count();
            assert!(inked > 20, "{id:?} draws at {scale}x");
        }
    }
    // A drag moves the colour bar through its own offsets, and the strip
    // with it; off the canvas is refused.
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&a, (512, 512), 1.0)
        .unwrap();
    let bar = frame.decoration(&DecorationId::ColorBar).unwrap();
    let before = frame.decoration_bounds(&document, bar).unwrap();
    assert_eq!(
        frame.drag_decoration(&mut document, bar, -30.0, 12.0),
        Some(NudgeResult::Moved)
    );
    let moved = document.colorbar.as_ref().unwrap();
    assert_eq!((moved.offset_x, moved.offset_y), (-30.0, 12.0));
    let after = frame.decoration_bounds(&document, bar).unwrap();
    assert_eq!((after.x, after.y), (before.x - 30.0, before.y + 12.0));
    let kept = document.clone();
    assert!(matches!(
        frame.drag_decoration(&mut document, bar, 900.0, 0.0),
        Some(NudgeResult::Rejected(_))
    ));
    assert_eq!(document, kept);
    // The size legend moves toward the centre through its own offsets.
    let legend = frame.decoration(&DecorationId::SizeLegend).unwrap();
    let r = frame.decoration_bounds(&document, legend).unwrap();
    let dy = if r.y + r.height * 0.5 < 256.0 {
        40.0
    } else {
        -40.0
    };
    assert_eq!(
        frame.drag_decoration(&mut document, legend, 0.0, dy),
        Some(NudgeResult::Moved)
    );
    assert_eq!(document.size_legend.as_ref().unwrap().offset_y, dy);
}

#[cfg(feature = "serde")]
#[test]
fn the_document_round_trips_with_its_mappings() {
    let mut size = PointSizeMap::new("r", 0.0, 10.0, 4.0, 24.0);
    size.scale = SizeScale::Radius;
    let document = config()
        .with_layer(
            MapLayerStyle::new(0)
                .with_fill_by(PolygonColor::Value { column: "v".into() })
                .with_line_by(PolygonColor::Category {
                    column: "k".into(),
                    categories: vec![PolygonCategory::new("a", RED)].into(),
                }),
        )
        .with_layer(MapLayerStyle::new(2).with_point_size_map(Some(size)))
        .with_colorbar(Some(colorbar(true)))
        .with_size_legend(Some(renderer::size_legend::SizeLegend::new("")));
    let json = serde_json::to_string(&document).unwrap();
    let back: MapConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, document);
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
    // A style without mappings writes none of the new fields.
    let plain = serde_json::to_string(&config().with_layer(MapLayerStyle::new(0))).unwrap();
    for field in [
        "fill_by",
        "line_by",
        "point_by",
        "point_size_map",
        "colorbar",
        "size_legend",
    ] {
        assert!(!plain.contains(field), "{field} in {plain}");
    }
}
