//! Map links (#699 phase 4): a Cartesian chart with a linear longitude x
//! axis and a Web Mercator latitude y axis follows a map chart, or the map
//! follows the chart. A point at (lon, lat) in the chart lands on the map's
//! feature at the same place, at 1x and 2x, for both owners, with and
//! without the aspect lock; the follower's edits take over the view; the
//! links refuse what cannot follow a map.
#![cfg(all(not(target_arch = "wasm32"), feature = "map"))]

use std::collections::HashMap;

use model::map::fgm::{self, SectionData, SectionKind};
use model::map::mercator;
use renderer::config::{AxisOptions, AxisScale};
use renderer::data_config::DataScatterStyleConfig;
use renderer::layout::{ChartArea, Rect, RectF};
use renderer::{
    Color, Config, DataRenderType, ExportOptions, ExportStep, FiggyError, LayerRef, LinkOwner,
    MapCamera, MapConfig, MapError, MapLayerStyle, MapLinkError, MapSource, RasterImage, Renderer,
    ScatterShape, SeriesConfig, TileId, TileReply,
};

#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::BlockOn as _;

const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);
const GREEN: Color = Color::new(0.0, 1.0, 0.0, 1.0);
const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
/// The places every test draws, on the map and in the chart.
const PLACES: [(f64, f64); 3] = [(10.0, 50.0), (10.18, 50.1), (9.84, 49.92)];
const LEVEL: u8 = 8;

/// Tiles of every level to 8 holding a point feature at each place.
struct Points(HashMap<TileId, Vec<u8>>);

impl MapSource for Points {
    fn max_level(&self) -> u8 {
        LEVEL
    }
    fn tile(&self, id: TileId) -> TileReply<'_> {
        self.0
            .get(&id)
            .map_or(TileReply::Empty, |bytes| TileReply::Ready(bytes))
    }
}

fn points() -> Points {
    let mut by_tile: HashMap<TileId, Vec<u32>> = HashMap::new();
    for (level, (lon, lat)) in (0..=LEVEL).flat_map(|z| PLACES.map(|p| (z, p))) {
        let n = f64::from(1u32 << level);
        let [wx, wy] = mercator::lon_lat_to_world(lon, lat);
        let (tx, ty) = ((wx * n).floor(), (wy * n).floor());
        // Each tile whose buffer holds the point draws it, as a tiler
        // writes it: a circle at a seam is not cut by the scissor.
        for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
            let (x, y) = (tx + f64::from(dx), ty + f64::from(dy));
            let local = [wx * n - x, wy * n - y];
            let reach = f64::from(fgm::DEFAULT_BUFFER) / 65_536.0;
            if x < 0.0
                || y < 0.0
                || x >= n
                || y >= n
                || local.iter().any(|t| *t < -reach || *t > 1.0 + reach)
            {
                continue;
            }
            let vertex = fgm::pack_vertex(
                fgm::quantize(local[0], fgm::DEFAULT_BUFFER),
                fgm::quantize(local[1], fgm::DEFAULT_BUFFER),
            );
            by_tile
                .entry(TileId {
                    z: level,
                    x: x as u32,
                    y: y as u32,
                })
                .or_default()
                .push(vertex);
        }
    }
    let tiles = by_tile
        .into_iter()
        .map(|(id, vertices)| {
            let starts: Vec<u32> = (0..=vertices.len() as u32).collect();
            let features: Vec<u32> = (0..vertices.len() as u32).collect();
            let mut out = Vec::new();
            fgm::write_tile(
                &[SectionData {
                    layer: 0,
                    kind: SectionKind::Point,
                    vertices: &vertices,
                    indices: &[],
                    item_starts: &starts,
                    item_features: &features,
                    edge_flags: &[],
                    labels: &[],
                    strings: &[],
                }],
                fgm::DEFAULT_BUFFER,
                &mut out,
            )
            .unwrap();
            (id, out)
        })
        .collect();
    Points(tiles)
}

/// A map of the places as green points, its data area one the chart's
/// margins can take: the tick labels keep their room around it.
fn map_config(camera: MapCamera) -> MapConfig {
    let mut config = MapConfig::new(camera, Color::WHITE)
        .with_layer(MapLayerStyle::new(0).with_point(GREEN, 6.0));
    config.decorations.data_area = Some(MAP_AREA);
    config
}

const MAP_AREA: RectF = RectF {
    x: 130.0,
    y: 50.0,
    width: 300.0,
    height: 220.0,
};

/// A chart of the places as red squares over a transparent background:
/// longitude on a linear x axis, latitude on a Web Mercator y axis, with
/// the default margins, ticks and labels.
fn chart_config() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.background = None;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.left_y.scale = AxisScale::WebMercator;
    config.bottom_x.min = 9.5;
    config.bottom_x.max = 10.5;
    config.left_y.min = 49.7;
    config.left_y.max = 50.3;
    config.bottom_x.major_spacing = 0.2;
    config.left_y.major_spacing = 0.2;
    config
}

fn series() -> Vec<SeriesConfig> {
    vec![SeriesConfig::new(
        "places",
        "lon",
        "lat",
        DataRenderType::Xy(renderer::data_config::XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(RED)
                .with_point_shape(ScatterShape::SquareFilled)
                .with_point_size(4.0)
                .with_point_style_table(None)
                .with_point_style_index_column(None)
                .with_point_style_overrides(None)
                .with_point_color_map(None)
                .with_point_size_map(None),
        )),
    )]
}

fn headless() -> Renderer {
    let mut renderer =
        Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer");
    let lon: Vec<f64> = PLACES.iter().map(|p| p.0).collect();
    let lat: Vec<f64> = PLACES.iter().map(|p| p.1).collect();
    renderer
        .add_columns(&[
            ("lon", &lon as &dyn renderer::ColumnSource),
            ("lat", &lat as &dyn renderer::ColumnSource),
        ])
        .unwrap();
    renderer
}

/// Where the map draws (`lon`, `lat`), logical pixels, from the map's
/// document alone: the camera at the centre of the data area, the y axis
/// `stretch` times the x one.
fn on_map(config: &MapConfig, area: RectF, stretch: f64, lon: f64, lat: f64) -> [f64; 2] {
    let px = 512.0 * config.camera.zoom.exp2();
    let [wx, wy] = mercator::lon_lat_to_world(lon, lat);
    let [ex, ey] = config.camera.center_world();
    [
        f64::from(area.x) + f64::from(area.width) / 2.0 + (wx - ex) * px,
        f64::from(area.y) + f64::from(area.height) / 2.0 + (wy - ey) * px * stretch,
    ]
}

/// The x and y axes `layer` of `config` draws with.
fn layer_axes(config: &Config, layer: LayerRef) -> (AxisOptions, AxisOptions) {
    match layer {
        LayerRef::Overlay(i) => (
            config.overlays[i].x_axis.clone(),
            config.overlays[i].y_axis.clone(),
        ),
        _ => (config.bottom_x.clone(), config.left_y.clone()),
    }
}

/// Where the chart's base axes put (`lon`, `lat`), logical pixels.
fn on_chart(config: &Config, lon: f64, lat: f64) -> [f64; 2] {
    on_layer(config, LayerRef::Base, lon, lat)
}

/// Where the axes of `layer` put (`lon`, `lat`), logical pixels.
fn on_layer(config: &Config, layer: LayerRef, lon: f64, lat: f64) -> [f64; 2] {
    let area = config.data_area().unwrap().0;
    let merc = mercator::mercator_y;
    let (x, y) = layer_axes(config, layer);
    let tx = (lon - x.min) / (x.max - x.min);
    let ty = (merc(lat) - merc(y.min)) / (merc(y.max) - merc(y.min));
    [
        f64::from(area.x) + tx * f64::from(area.width),
        f64::from(area.y + area.height) - ty * f64::from(area.height),
    ]
}

/// The red-weighted centroid of `color`'s ink within 12 px of `at`.
fn centroid(image: &RasterImage, at: [f64; 2], red: bool) -> Option<[f64; 2]> {
    let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
    let (cx, cy) = (at[0] as i64, at[1] as i64);
    for y in (cy - 12).max(0)..(cy + 12).min(i64::from(image.height)) {
        for x in (cx - 12).max(0)..(cx + 12).min(i64::from(image.width)) {
            let i = ((y as u32 * image.width + x as u32) * 4) as usize;
            let [r, g, b, _] = image.rgba[i..i + 4].try_into().unwrap();
            let w = if red {
                (r > 128 && g < 100 && b < 100).then_some(f64::from(r))
            } else {
                (g > 128 && r < 100 && b < 100).then_some(f64::from(g))
            };
            if let Some(w) = w {
                sx += (x as f64 + 0.5) * w;
                sy += (y as f64 + 0.5) * w;
                sw += w;
            }
        }
    }
    (sw > 0.0).then(|| [sx / sw, sy / sw])
}

fn linked_export(renderer: &mut Renderer, map: renderer::MapChartId, scale: f32) -> RasterImage {
    match renderer
        .map_chart(map)
        .unwrap()
        .begin_export_rgba_linked(&points(), (WIDTH, HEIGHT), ExportOptions::panel(scale))
        .unwrap()
    {
        ExportStep::Submitted(ticket) => ticket.resolve().block_on().unwrap(),
        _ => panic!("a native export does not wait"),
    }
}

fn save(image: &RasterImage, name: &str) {
    if let Some(dir) = std::env::var_os("FIGGY_MAP_PNG_DIR") {
        let png = renderer::encode_png(image).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
    }
}

/// The map's data area, as its document resolves it on the chart's canvas.
fn map_area(config: &MapConfig) -> RectF {
    config.decorations.data_area.unwrap_or(RectF {
        x: 0.0,
        y: 0.0,
        width: WIDTH as f32,
        height: HEIGHT as f32,
    })
}

/// In the linked export the chart's red squares sit on the map's green
/// points, within half a pixel, at 1x and 2x; `stretch` is the map's y
/// stretch, from the chart's ranges when it has no aspect lock.
fn assert_aligned(
    renderer: &mut Renderer,
    map: renderer::MapChartId,
    chart: renderer::ChartId,
    case: &str,
) {
    assert_layer_aligned(renderer, map, chart, LayerRef::Base, case);
}

fn assert_layer_aligned(
    renderer: &mut Renderer,
    map: renderer::MapChartId,
    chart: renderer::ChartId,
    layer: LayerRef,
    case: &str,
) {
    let chart_config = renderer.chart(chart).unwrap().config().clone();
    let config = renderer.map_chart_ref(map).unwrap().config().clone();
    let area = map_area(&config);
    let merc = mercator::mercator_y;
    let (x_axis, y_axis) = layer_axes(&chart_config, layer);
    let span = (merc(y_axis.max) - merc(y_axis.min)) / std::f64::consts::TAU;
    let x_px =
        f64::from(chart_config.data_area().unwrap().0.width) * 360.0 / (x_axis.max - x_axis.min);
    let stretch = f64::from(chart_config.data_area().unwrap().0.height) / span / x_px;
    for (lon, lat) in PLACES {
        let a = on_map(&config, area, stretch, lon, lat);
        let b = on_layer(&chart_config, layer, lon, lat);
        let gap = (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
        assert!(
            gap < 1e-6,
            "{case}: the documents place ({lon}, {lat}) {gap} px apart"
        );
    }
    for scale in [1.0f32, 2.0] {
        let image = linked_export(renderer, map, scale);
        save(&image, &format!("map_link_{case}_{scale}x.png"));
        assert_eq!(
            (image.width, image.height),
            (WIDTH * scale as u32, HEIGHT * scale as u32)
        );
        let alone = renderer
            .map_chart(map)
            .unwrap()
            .export_rgba_blocking(&points(), (WIDTH, HEIGHT), ExportOptions::panel(scale))
            .unwrap();
        for (lon, lat) in PLACES {
            let at = on_layer(&chart_config, layer, lon, lat);
            let at = [at[0] * f64::from(scale), at[1] * f64::from(scale)];
            let red = centroid(&image, at, true)
                .unwrap_or_else(|| panic!("{case} {scale}x: no chart point at {at:?}"));
            let green = centroid(&alone, at, false)
                .unwrap_or_else(|| panic!("{case} {scale}x: no map point at {at:?}"));
            for (what, c) in [("chart", red), ("map", green)] {
                let off = (c[0] - at[0]).abs().max((c[1] - at[1]).abs());
                assert!(
                    off <= 0.5,
                    "{case} {scale}x: {what} point ({lon}, {lat}) {off} px off"
                );
            }
        }
    }
}

#[test]
fn a_chart_follows_the_map_and_lands_on_its_features() {
    let mut renderer = headless();
    let config = map_config(MapCamera::new(10.0, 50.0, 8.4));
    let map = renderer.register_map_chart(config).unwrap();
    let chart = renderer.register_chart(chart_config(), series()).unwrap();
    renderer
        .link_map(map, chart, LayerRef::Base, LinkOwner::Map, true)
        .unwrap();
    let placed = renderer
        .chart(chart)
        .unwrap()
        .config()
        .data_area()
        .unwrap()
        .0;
    assert_eq!(
        placed,
        Rect {
            x: 130,
            y: 50,
            width: 300,
            height: 220
        },
        "the chart's data area is the map's"
    );
    assert_aligned(&mut renderer, map, chart, "map_owner");
}

#[test]
fn the_map_follows_a_chart_with_and_without_the_aspect_lock() {
    for aspect in [true, false] {
        let mut renderer = headless();
        let map = renderer
            .register_map_chart(map_config(MapCamera::new(0.0, 0.0, 2.0)))
            .unwrap();
        let chart = renderer.register_chart(chart_config(), series()).unwrap();
        let asked = renderer.chart(chart).unwrap().config().left_y.clone();
        renderer
            .link_map(map, chart, LayerRef::Base, LinkOwner::Chart, aspect)
            .unwrap();
        let config = renderer.chart(chart).unwrap().config().clone();
        let area = config.data_area().unwrap().0;
        assert_eq!(
            renderer
                .map_chart_ref(map)
                .unwrap()
                .config()
                .decorations
                .data_area,
            Some(RectF {
                x: area.x as f32,
                y: area.y as f32,
                width: area.width as f32,
                height: area.height as f32,
            }),
            "the map's data area is the chart's"
        );
        if aspect {
            assert_ne!(
                (config.left_y.min, config.left_y.max),
                (asked.min, asked.max)
            );
        } else {
            assert_eq!(
                (config.left_y.min, config.left_y.max),
                (asked.min, asked.max)
            );
        }
        assert_aligned(
            &mut renderer,
            map,
            chart,
            if aspect { "conformal" } else { "stretched" },
        );
        // The map's pick reads the drawn, stretched places.
        for scale in [1.0f32, 2.0] {
            let frame = renderer
                .map_chart(map)
                .unwrap()
                .prepare(&points(), (WIDTH, HEIGHT), scale)
                .unwrap();
            for (lon, lat) in PLACES {
                let [x, y] = on_chart(&config, lon, lat);
                let at = |x: f64, y: f64| {
                    frame
                        .pick([x as f32, y as f32])
                        .unwrap()
                        .resolve_blocking()
                        .unwrap()
                        .map(|p| p.feature)
                };
                let hit = at(x, y)
                    .unwrap_or_else(|| panic!("{aspect} {scale}x: no pick at ({lon}, {lat})"));
                assert_eq!(hit.layer, 0);
                assert_eq!(at(x, y + 12.0), None, "{aspect} {scale}x: past the point");
            }
        }
    }
}

#[test]
fn the_side_that_moved_sets_the_view() {
    let mut renderer = headless();
    let map = renderer
        .register_map_chart(map_config(MapCamera::new(10.0, 50.0, 8.4)))
        .unwrap();
    let chart = renderer.register_chart(chart_config(), series()).unwrap();
    renderer
        .link_map(map, chart, LayerRef::Base, LinkOwner::Map, true)
        .unwrap();
    // A pan of the follower moves the owner at once.
    let mut panned = renderer.chart(chart).unwrap().config().clone();
    panned.bottom_x.min += 0.1;
    panned.bottom_x.max += 0.1;
    renderer
        .chart_mut(chart)
        .unwrap()
        .set_config(panned)
        .unwrap();
    let lon = renderer.map_chart_ref(map).unwrap().config().camera.lon;
    assert!(
        (lon - 10.1).abs() < 1e-9,
        "the map followed the chart: {lon}"
    );
    assert_aligned(&mut renderer, map, chart, "chart_moved");
    // A zoom of the map moves the chart at once.
    let before = renderer.chart(chart).unwrap().config().bottom_x.clone();
    renderer
        .map_chart(map)
        .unwrap()
        .edit_config(|c| c.camera = MapCamera::new(10.0, 50.0, 8.7))
        .unwrap();
    let after = renderer.chart(chart).unwrap().config().bottom_x.clone();
    let ratio = (before.max - before.min) / (after.max - after.min);
    assert!(
        (ratio - 0.3f64.exp2()).abs() < 1e-9,
        "the chart followed the map: {ratio}"
    );
    assert_aligned(&mut renderer, map, chart, "map_moved");
    // An unchanged pair syncs nothing.
    let stamp = renderer.chart(chart).unwrap().render_stamp();
    renderer
        .map_chart(map)
        .unwrap()
        .prepare(&points(), (WIDTH, HEIGHT), 1.0)
        .unwrap();
    assert_eq!(renderer.chart(chart).unwrap().render_stamp(), stamp);
}

fn link_error(result: renderer::Result<renderer::MapLinkId>) -> MapLinkError {
    match result {
        Err(FiggyError::Map(MapError::Link(error))) => error,
        other => panic!("not a link refusal: {other:?}"),
    }
}

#[test]
fn links_refuse_what_cannot_follow_a_map() {
    let mut renderer = headless();
    let map = renderer
        .register_map_chart(map_config(MapCamera::new(10.0, 50.0, 8.4)))
        .unwrap();
    let mut linear = chart_config();
    linear.left_y.scale = AxisScale::Linear;
    let linear = renderer.register_chart(linear, series()).unwrap();
    assert_eq!(
        link_error(renderer.link_map(map, linear, LayerRef::Base, LinkOwner::Map, true)),
        MapLinkError::Axes
    );
    let mut inverted = chart_config();
    inverted.left_y.inverted = true;
    let inverted = renderer.register_chart(inverted, series()).unwrap();
    assert_eq!(
        link_error(renderer.link_map(map, inverted, LayerRef::Base, LinkOwner::Map, true)),
        MapLinkError::Axes
    );
    let chart = renderer.register_chart(chart_config(), series()).unwrap();
    for layer in [
        LayerRef::Annotations,
        LayerRef::Overlay(3),
        LayerRef::Subplot(0),
    ] {
        assert_eq!(
            link_error(renderer.link_map(map, chart, layer, LinkOwner::Map, true)),
            MapLinkError::Layer,
            "{layer:?}"
        );
    }
    // Wider than the world: no zoom shows it.
    let mut wide = chart_config();
    wide.bottom_x.min = -400.0;
    wide.bottom_x.max = 400.0;
    let wide = renderer.register_chart(wide, series()).unwrap();
    assert_eq!(
        link_error(renderer.link_map(map, wide, LayerRef::Base, LinkOwner::Chart, true)),
        MapLinkError::View
    );
    let link = renderer
        .link_map(map, chart, LayerRef::Base, LinkOwner::Map, true)
        .unwrap();
    // One plot follows one map.
    let other = renderer
        .register_map_chart(map_config(MapCamera::new(0.0, 0.0, 1.0)))
        .unwrap();
    assert_eq!(
        link_error(renderer.link_map(other, chart, LayerRef::Base, LinkOwner::Map, true)),
        MapLinkError::Taken
    );
    // A map takes any number of charts.
    let second = renderer.register_chart(chart_config(), series()).unwrap();
    renderer
        .link_map(map, second, LayerRef::Base, LinkOwner::Map, true)
        .unwrap();
    // Unlinking keeps the view; a removed chart takes its links along.
    let kept = renderer.chart(chart).unwrap().config().bottom_x.clone();
    renderer.unlink_map(link).unwrap();
    assert_eq!(renderer.chart(chart).unwrap().config().bottom_x, kept);
    assert!(matches!(
        renderer.unlink_map(link),
        Err(FiggyError::Map(MapError::Link(MapLinkError::Unknown)))
    ));
    renderer
        .link_map(other, chart, LayerRef::Base, LinkOwner::Map, true)
        .unwrap();
    renderer.chart_mut(chart).unwrap().remove().unwrap();
    renderer
        .map_chart(other)
        .unwrap()
        .prepare(&points(), (WIDTH, HEIGHT), 1.0)
        .unwrap();
}

#[test]
fn map_annotations_anchor_at_longitude_and_latitude() {
    use renderer::{Anchor, Annotation, AnnotationKind, AnnotationLayer};
    let mut renderer = headless();
    let (lon, lat) = PLACES[1];
    let note = Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Data { x: lon, y: lat },
        text: renderer::text::RichText::plain("x", Color::BLACK, 12.0, ""),
        box_style: None,
        align: Default::default(),
        angle_degrees: None,
    });
    let config = map_config(MapCamera::new(10.0, 50.0, 8.4))
        .with_annotations(AnnotationLayer::new().with_items(vec![note]));
    let area = map_area(&config);
    let map = renderer.register_map_chart(config.clone()).unwrap();
    let at = on_map(&config, area, 1.0, lon, lat);
    for scale in [1.0f32, 2.0] {
        let mut chart = renderer.map_chart(map).unwrap();
        let frame = chart.prepare(&points(), (WIDTH, HEIGHT), scale).unwrap();
        let layer = chart.prepare_annotations(&frame).unwrap();
        assert!(layer.render_warnings().is_empty());
        let id = layer.annotations().entries().next().unwrap().0;
        let bounds = layer.annotations().bounds(id).unwrap();
        assert!(
            bounds.contains(at[0] as f32, at[1] as f32),
            "{scale}x: {bounds:?} misses {at:?}"
        );
    }
}

/// An overlay with its own axes follows the map: its ranges move, the
/// base keeps its own, and the shared data area is the map's.
#[test]
fn an_overlay_layer_follows_the_map() {
    let mut renderer = headless();
    let map = renderer
        .register_map_chart(map_config(MapCamera::new(10.0, 50.0, 8.4)))
        .unwrap();
    let mut config = chart_config();
    config.left_y.scale = AxisScale::Linear;
    config.left_y.min = 0.0;
    config.left_y.max = 1.0;
    let base_x = config.bottom_x.clone();
    let mut x_axis = chart_config().bottom_x;
    x_axis.min = 0.0;
    x_axis.max = 1.0;
    let y_axis = chart_config().left_y;
    config.overlays = vec![
        renderer::OverlayLayer::new()
            .with_link_x(false)
            .with_x_axis(x_axis)
            .with_y_axis(y_axis)
            .with_series(vec!["places".into()]),
    ];
    let chart = renderer.register_chart(config, series()).unwrap();
    // The base's linear y axis cannot follow; the overlay's can.
    assert_eq!(
        link_error(renderer.link_map(map, chart, LayerRef::Base, LinkOwner::Map, true)),
        MapLinkError::Axes
    );
    renderer
        .link_map(map, chart, LayerRef::Overlay(0), LinkOwner::Map, true)
        .unwrap();
    let linked = renderer.chart(chart).unwrap().config().clone();
    assert_eq!(
        linked.bottom_x.min, base_x.min,
        "the base keeps its x range"
    );
    assert!(linked.overlays[0].x_axis.max < 11.0 && linked.overlays[0].x_axis.min > 9.0);
    assert_aligned_overlay(&mut renderer, map, chart);
}

fn assert_aligned_overlay(
    renderer: &mut Renderer,
    map: renderer::MapChartId,
    chart: renderer::ChartId,
) {
    assert_layer_aligned(renderer, map, chart, LayerRef::Overlay(0), "overlay");
}

/// A subplot with its own axes leads the map: the map takes the subplot's
/// data area, in the canvas the whole document covers, and its view.
#[test]
fn a_subplot_leads_the_map() {
    let mut renderer = headless();
    let map = renderer
        .register_map_chart(map_config(MapCamera::new(0.0, 0.0, 1.0)))
        .unwrap();
    let mut parent = chart_config();
    parent.left_y.scale = AxisScale::Linear;
    parent.left_y.min = 0.0;
    parent.left_y.max = 1.0;
    let mut inner = chart_config();
    inner.chart_area = ChartArea(Rect {
        x: WIDTH,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    parent.subplots = vec![renderer::Subplot::new(inner, &["places"])];
    let chart = renderer.register_chart(parent, series()).unwrap();
    renderer
        .link_map(map, chart, LayerRef::Subplot(0), LinkOwner::Chart, true)
        .unwrap();
    let config = renderer.chart(chart).unwrap().config().clone();
    let sub = &config.subplots[0].config;
    let area = sub.data_area().unwrap().0;
    let followed = renderer.map_chart_ref(map).unwrap().config().clone();
    let placed = followed.decorations.data_area.unwrap();
    assert_eq!(placed.x, area.x as f32, "in the document's canvas");
    assert_eq!(
        (placed.width, placed.height),
        (area.width as f32, area.height as f32)
    );
    let merc = mercator::mercator_y;
    for (lon, lat) in PLACES {
        let a = on_map(&followed, placed, 1.0, lon, lat);
        let tx = (lon - sub.bottom_x.min) / (sub.bottom_x.max - sub.bottom_x.min);
        let ty = (merc(lat) - merc(sub.left_y.min)) / (merc(sub.left_y.max) - merc(sub.left_y.min));
        let b = [
            f64::from(area.x) + tx * f64::from(area.width),
            f64::from(area.y + area.height) - ty * f64::from(area.height),
        ];
        let gap = (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
        assert!(gap < 1e-6, "({lon}, {lat}) {gap} px apart");
    }
    // The parent's base plot is free: it can follow another map.
    let other = renderer
        .register_map_chart(map_config(MapCamera::new(0.0, 0.0, 1.0)))
        .unwrap();
    assert_eq!(
        link_error(renderer.link_map(other, chart, LayerRef::Subplot(0), LinkOwner::Map, true)),
        MapLinkError::Taken
    );
}

/// Dragging and resizing either side's plot area moves the other: the
/// map's data area through its decoration drag, the chart's through its
/// own nudge.
#[test]
fn plot_area_drags_on_either_side_carry_the_other() {
    use renderer::layout::{Element, NudgeResult, Side};
    let mut renderer = headless();
    let map = renderer
        .register_map_chart(map_config(MapCamera::new(10.0, 50.0, 8.4)))
        .unwrap();
    let chart = renderer.register_chart(chart_config(), series()).unwrap();
    renderer
        .link_map(map, chart, LayerRef::Base, LinkOwner::Map, true)
        .unwrap();
    // The map's data area, dragged and then resized on its frame.
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&points(), (WIDTH, HEIGHT), 1.0)
        .unwrap();
    let hit = frame
        .decoration_ids()
        .find(|(_, id)| *id == renderer::DecorationId::DataArea)
        .unwrap()
        .0;
    let mut edited = renderer.map_chart_ref(map).unwrap().config().clone();
    assert_eq!(
        frame.drag_decoration(&mut edited, hit, -12.0, 8.0),
        Some(NudgeResult::Moved)
    );
    let corner = {
        let area = edited.decorations.data_area.unwrap();
        [area.x + area.width, area.y + area.height / 2.0]
    };
    drop(frame);
    renderer
        .map_chart(map)
        .unwrap()
        .set_config(edited.clone())
        .unwrap();
    let moved = renderer
        .chart(chart)
        .unwrap()
        .config()
        .data_area()
        .unwrap()
        .0;
    let want = edited.decorations.data_area.unwrap();
    assert_eq!(
        (moved.x as f32, moved.y as f32),
        (want.x, want.y),
        "the chart's area moved"
    );
    assert_aligned(&mut renderer, map, chart, "map area dragged");
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&points(), (WIDTH, HEIGHT), 1.0)
        .unwrap();
    let handle = frame
        .decoration_resize_handle(&edited, hit, corner)
        .unwrap();
    assert_eq!(
        frame.resize_decoration(&mut edited, hit, handle, -30.0, 0.0),
        Some(NudgeResult::Moved)
    );
    drop(frame);
    renderer
        .map_chart(map)
        .unwrap()
        .set_config(edited.clone())
        .unwrap();
    let resized = renderer
        .chart(chart)
        .unwrap()
        .config()
        .data_area()
        .unwrap()
        .0;
    assert_eq!(
        resized.width as f32,
        edited.decorations.data_area.unwrap().width
    );
    assert_aligned(&mut renderer, map, chart, "map area resized");

    // The chart's plot area, dragged and resized through its nudge.
    let measure = renderer::CpuTextMeasure::default();
    for (name, element, dx, dy) in [
        ("chart plot drag", Element::DataArea, 16.0, -6.0),
        (
            "chart plot resize",
            Element::DataAreaEdge(Side::Right),
            -24.0,
            0.0,
        ),
    ] {
        let mut config = renderer.chart(chart).unwrap().config().clone();
        assert_eq!(
            config.nudge(element, &measure, dx, dy),
            NudgeResult::Moved,
            "{name}"
        );
        let area = config.data_area().unwrap().0;
        renderer
            .chart_mut(chart)
            .unwrap()
            .set_config(config)
            .unwrap();
        let followed = map_area(renderer.map_chart_ref(map).unwrap().config());
        assert_eq!(
            (followed.x, followed.y, followed.width),
            (area.x as f32, area.y as f32, area.width as f32),
            "{name}: the map's area follows"
        );
        assert_aligned(&mut renderer, map, chart, name);
    }
}
