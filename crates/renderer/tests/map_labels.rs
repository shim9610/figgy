//! Map labels end to end (#699 phase 5): label sections lent through a
//! `MapSource`, baked into the atlas, placed on the GPU without overlap in
//! priority order, drawn, picked and highlighted, and exported at 1x and
//! 2x.
#![cfg(all(not(target_arch = "wasm32"), feature = "map"))]

use std::collections::HashMap;

use model::layout::NudgeResult;
use model::map::fgm::{self, LabelParams, LabelPlacement, SectionData, SectionKind};
use renderer::{
    Color, ExportOptions, MapCamera, MapConfig, MapFeature, MapLabelOffset, MapLabelStyle,
    MapLayerStyle, MapPick, MapSource, RasterImage, Renderer, TileId, TileReply,
};

const GREEN: Color = Color::new(0.0, 1.0, 0.0, 1.0);
const BLACK: Color = Color::new(0.0, 0.0, 0.0, 1.0);
const BLUE: Color = Color::new(0.0, 0.0, 1.0, 1.0);
const MAGENTA: Color = Color::new(1.0, 0.0, 1.0, 1.0);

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

const ROOT: TileId = TileId { z: 0, x: 0, y: 0 };

/// A vertex at tile-local `(x, y)`; at zoom 0 the tile is the 512 px frame.
fn v(x: f64, y: f64) -> u32 {
    fgm::pack_vertex(
        fgm::quantize(x, fgm::DEFAULT_BUFFER),
        fgm::quantize(y, fgm::DEFAULT_BUFFER),
    )
}

/// One label: frame position (px at zoom 0), feature, priority, text.
struct Label {
    at: [f64; 2],
    feature: u32,
    priority: u16,
    placement: LabelPlacement,
    angle: u16,
    run_px: u16,
    text: &'static str,
}

fn point_label(at: [f64; 2], feature: u32, priority: u16, text: &'static str) -> Label {
    Label {
        at,
        feature,
        priority,
        placement: LabelPlacement::Point,
        angle: 0,
        run_px: 0,
        text,
    }
}

/// A tile with layer 1's points at the point labels' anchors and its
/// label section, and layer 2's horizontal line with its line labels.
fn labelled(points: &[Label], lines: &[Label]) -> Vec<u8> {
    let px = |p: [f64; 2]| v(p[0] / 512.0, p[1] / 512.0);
    let point_vertices: Vec<u32> = points.iter().map(|l| px(l.at)).collect();
    let point_starts: Vec<u32> = (0..=points.len() as u32).collect();
    let point_features: Vec<u32> = points.iter().map(|l| l.feature).collect();
    let section = |labels: &[Label]| {
        let mut strings: Vec<&str> = Vec::new();
        let params: Vec<LabelParams> = labels
            .iter()
            .map(|l| {
                let text = match strings.iter().position(|s| *s == l.text) {
                    Some(i) => i as u32,
                    None => {
                        strings.push(l.text);
                        strings.len() as u32 - 1
                    }
                };
                LabelParams {
                    priority: l.priority,
                    placement: l.placement,
                    angle: l.angle,
                    run_px: l.run_px,
                    text,
                }
            })
            .collect();
        let vertices: Vec<u32> = labels.iter().map(|l| px(l.at)).collect();
        let starts: Vec<u32> = (0..=labels.len() as u32).collect();
        let features: Vec<u32> = labels.iter().map(|l| l.feature).collect();
        (vertices, starts, features, params, strings)
    };
    let p = section(points);
    let l = section(lines);
    let line_vertices = [v(0.05, 0.5), v(0.95, 0.5)];
    let mut data = vec![SectionData {
        layer: 1,
        kind: SectionKind::Point,
        vertices: &point_vertices,
        indices: &[],
        item_starts: &point_starts,
        item_features: &point_features,
        edge_flags: &[],
        labels: &[],
        strings: &[],
    }];
    if !points.is_empty() {
        data.push(SectionData {
            layer: 1,
            kind: SectionKind::Label,
            vertices: &p.0,
            indices: &[],
            item_starts: &p.1,
            item_features: &p.2,
            edge_flags: &[],
            labels: &p.3,
            strings: &p.4,
        });
    }
    if !lines.is_empty() {
        data.push(SectionData {
            layer: 2,
            kind: SectionKind::Line,
            vertices: &line_vertices,
            indices: &[],
            item_starts: &[0, 2],
            item_features: &[0],
            edge_flags: &[],
            labels: &[],
            strings: &[],
        });
        data.push(SectionData {
            layer: 2,
            kind: SectionKind::Label,
            vertices: &l.0,
            indices: &[],
            item_starts: &l.1,
            item_features: &l.2,
            edge_flags: &[],
            labels: &l.3,
            strings: &l.4,
        });
    }
    let mut out = Vec::new();
    fgm::write_tile(&data, fgm::DEFAULT_BUFFER, &mut out).unwrap();
    fgm::TileView::parse(&out).unwrap().validate().unwrap();
    out
}

fn archive(points: &[Label], lines: &[Label]) -> Archive {
    let mut archive = Archive::default();
    archive.tiles.insert(ROOT, labelled(points, lines));
    archive
}

/// Black 16 px text without a halo, beside green markers of radius 4.
fn label_style() -> MapLabelStyle {
    MapLabelStyle {
        font_size: 16.0,
        color: BLACK,
        halo: None,
        ..MapLabelStyle::new()
    }
}

fn config(label: MapLabelStyle) -> MapConfig {
    MapConfig::new(MapCamera::new(0.0, 0.0, 0.0), Color::WHITE).with_layer(
        MapLayerStyle::new(1)
            .with_point(GREEN, 4.0)
            .with_label(label),
    )
}

fn headless() -> Renderer {
    Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer")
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

/// Pixels in the logical rectangle `[x0, y0, x1, y1]` of an image at
/// `scale` that `test` accepts.
fn count(image: &RasterImage, scale: u32, r: [u32; 4], test: impl Fn([u8; 4]) -> bool) -> usize {
    let mut n = 0;
    for y in r[1] * scale..r[3] * scale {
        for x in r[0] * scale..r[2] * scale {
            if test(pixel(image, x, y)) {
                n += 1;
            }
        }
    }
    n
}

fn dark(p: [u8; 4]) -> bool {
    p[0] < 100 && p[1] < 100 && p[2] < 100
}

fn green(p: [u8; 4]) -> bool {
    p[1] > 200 && p[0] < 60 && p[2] < 60
}

fn export(
    renderer: &mut Renderer,
    map: renderer::MapChartId,
    archive: &Archive,
    scale: f32,
) -> RasterImage {
    renderer
        .map_chart(map)
        .unwrap()
        .export_rgba_blocking(archive, (512, 512), ExportOptions::panel(scale))
        .unwrap()
}

#[test]
fn point_labels_draw_beside_their_markers_at_1x_and_2x() {
    let mut renderer = headless();
    let archive = archive(
        &[
            point_label([100.0, 100.0], 0, 0, "Seoul"),
            point_label([300.0, 400.0], 1, 0, "Busan"),
        ],
        &[],
    );
    let map = renderer.register_map_chart(config(label_style())).unwrap();
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &archive, scale);
        save(&image, &format!("map_labels_points_{scale}x.png"));
        let s = scale as u32;
        for [x, y] in [[100, 100], [300, 400]] {
            // The marker, then the text from 4 + 3 px past its centre,
            // vertically centred on it.
            assert!(green(pixel(&image, x * s, y * s)), "marker at {x},{y}");
            let ink = count(&image, s, [x + 7, y - 8, x + 70, y + 8], dark);
            assert!(ink > 40 * (s * s) as usize, "text beside {x},{y}: {ink}");
            assert_eq!(count(&image, s, [x - 60, y - 8, x - 6, y + 8], dark), 0);
            assert_eq!(count(&image, s, [x + 7, y + 12, x + 70, y + 30], dark), 0);
        }
    }
}

#[test]
fn overlapping_labels_keep_the_higher_priority_and_hide_the_other_marker() {
    let mut renderer = headless();
    // Two labels 6 px apart: their texts overlap, so one is kept; the
    // lower priority value places first.
    let archive = archive(
        &[
            point_label([200.0, 200.0], 0, 7, "Daejeon"),
            point_label([200.0, 206.0], 1, 2, "Sejong"),
        ],
        &[],
    );
    let map = renderer.register_map_chart(config(label_style())).unwrap();
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &archive, scale);
        save(&image, &format!("map_labels_collide_{scale}x.png"));
        let s = scale as u32;
        assert!(
            green(pixel(&image, 200 * s, 206 * s + 2 * s)),
            "the kept marker"
        );
        assert!(
            !green(pixel(&image, 200 * s, 200 * s - 2 * s)),
            "the other is hidden"
        );
        let ink = count(&image, s, [207, 190, 280, 222], dark);
        assert!(ink > 40 * (s * s) as usize, "one text: {ink}");
    }
    // Every point draws when unplaced markers are not hidden.
    renderer
        .map_chart(map)
        .unwrap()
        .edit_config(|c| {
            c.layers[0].label.as_mut().unwrap().hide_unplaced_points = false;
        })
        .unwrap();
    let image = export(&mut renderer, map, &archive, 1.0);
    assert!(green(pixel(&image, 200, 198)));
    assert!(green(pixel(&image, 200, 208)));
}

#[test]
fn a_label_takes_its_feature_in_picks_and_shows_the_selection() {
    let mut renderer = headless();
    let archive = archive(&[point_label([100.0, 100.0], 9, 0, "Incheon")], &[]);
    let map = renderer.register_map_chart(config(label_style())).unwrap();
    for scale in [1.0f32, 2.0] {
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&archive, (512, 512), scale)
            .unwrap();
        let at = |x: f32, y: f32| frame.pick([x, y]).unwrap().resolve_blocking().unwrap();
        let label = MapPick {
            feature: MapFeature::new(1, 9),
            label: true,
        };
        assert_eq!(at(130.0, 100.0), Some(label), "its text");
        assert_eq!(
            at(100.0, 100.0),
            Some(MapPick {
                label: false,
                ..label
            }),
            "its marker"
        );
        assert_eq!(at(130.0, 140.0), None);
    }
    // The selected label's halo takes the highlight colour.
    renderer
        .map_chart(map)
        .unwrap()
        .edit_config(|c| {
            c.selected = Some(MapFeature::new(1, 9));
            c.highlight.color = MAGENTA;
        })
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &archive, scale);
        save(&image, &format!("map_labels_selected_{scale}x.png"));
        let s = scale as u32;
        let magenta = |p: [u8; 4]| p[0] > 200 && p[2] > 200 && p[1] < 80;
        assert!(count(&image, s, [105, 88, 180, 112], magenta) > 20);
    }
}

#[test]
fn line_labels_follow_the_line_when_its_straight_run_holds_them() {
    let mut renderer = headless();
    let line = |run_px: u16, angle: u16| Label {
        at: [256.0, 256.0],
        feature: 0,
        priority: 0,
        placement: LabelPlacement::Line,
        angle,
        run_px,
        text: "Gyeongbu Expressway",
    };
    let config = MapConfig::new(MapCamera::new(0.0, 0.0, 0.0), Color::WHITE).with_layer(
        MapLayerStyle::new(2)
            .with_line(BLUE, 2.0)
            .with_label(label_style()),
    );
    // A chart per archive: the tile arena keeps a chart's tiles resident.
    let chart = |renderer: &mut Renderer| renderer.register_map_chart(config.clone()).unwrap();
    let map = chart(&mut renderer);
    // Straight for 400 px: the text sits centred on the anchor.
    let long = archive(&[], &[line(400, 0)]);
    for scale in [1.0f32, 2.0] {
        let image = export(&mut renderer, map, &long, scale);
        save(&image, &format!("map_labels_line_{scale}x.png"));
        let s = scale as u32;
        let left = count(&image, s, [170, 246, 256, 266], dark);
        let right = count(&image, s, [256, 246, 342, 266], dark);
        assert!(left > 50 && right > 50, "{left} {right}");
    }
    // Straight for 40 px only: no room for the text.
    let short = archive(&[], &[line(40, 0)]);
    let map_short = chart(&mut renderer);
    let image = export(&mut renderer, map_short, &short, 1.0);
    assert_eq!(count(&image, 1, [150, 240, 360, 272], dark), 0);
    // Pointing west (half a turn): drawn upright, the same as east.
    let map_west = chart(&mut renderer);
    let west = export(
        &mut renderer,
        map_west,
        &archive(&[], &[line(400, 32768)]),
        1.0,
    );
    let east = export(&mut renderer, map, &long, 1.0);
    assert_eq!(
        count(&west, 1, [150, 240, 360, 272], dark),
        count(&east, 1, [150, 240, 360, 272], dark)
    );
}

#[test]
fn a_dragged_label_draws_at_its_offset() {
    let mut renderer = headless();
    let archive = archive(&[point_label([100.0, 100.0], 4, 0, "Gwangju")], &[]);
    let mut style = label_style();
    style.offsets = vec![MapLabelOffset {
        feature: 4,
        dx: 0.0,
        dy: 60.0,
    }];
    let map = renderer.register_map_chart(config(style)).unwrap();
    let image = export(&mut renderer, map, &archive, 1.0);
    assert_eq!(count(&image, 1, [107, 92, 180, 108], dark), 0, "moved away");
    assert!(
        count(&image, 1, [107, 152, 180, 168], dark) > 40,
        "at its offset"
    );
    assert!(
        green(pixel(&image, 100, 100)),
        "the marker stays at its point"
    );
}

#[test]
fn label_sections_past_any_count_draw() {
    let mut renderer = headless();
    // 70 000 labels (past a 16-bit count) of ten features spread over the
    // frame: every candidate is gathered and sorted; the ones that fit are
    // drawn.
    let labels: Vec<Label> = (0..70_000u32)
        .map(|i| {
            point_label(
                [
                    16.0 + f64::from(i % 240) * 2.0,
                    16.0 + f64::from(i / 240) * 1.6,
                ],
                i % 10,
                (i % 50) as u16,
                "x",
            )
        })
        .collect();
    let archive = archive(&labels, &[]);
    let map = renderer.register_map_chart(config(label_style())).unwrap();
    let image = export(&mut renderer, map, &archive, 1.0);
    save(&image, "map_labels_many.png");
    assert!(count(&image, 1, [0, 0, 512, 512], dark) > 500);
}

/// A drag found by a pick on the text moves the label, keeps the marker on
/// its point, and wins over a label that placed first before the drag.
#[test]
fn a_label_picked_on_its_text_drags_and_places_first() {
    let mut renderer = headless();
    // Daejeon places first (priority 2) and covers the place Ulsan is
    // dragged to.
    let archive = archive(
        &[
            point_label([200.0, 300.0], 0, 2, "Daejeon"),
            point_label([200.0, 100.0], 5, 9, "Ulsan"),
        ],
        &[],
    );
    let map = renderer.register_map_chart(config(label_style())).unwrap();
    for scale in [1.0f32, 2.0] {
        let s = scale as u32;
        renderer
            .map_chart(map)
            .unwrap()
            .set_config(config(label_style()))
            .unwrap();
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&archive, (512, 512), scale)
            .unwrap();
        let pick = frame
            .pick([225.0, 100.0])
            .unwrap()
            .resolve_blocking()
            .unwrap();
        let pick = pick.expect("Ulsan's text");
        assert_eq!(pick.feature, MapFeature::new(1, 5));
        assert!(pick.label);
        let mut config = renderer.map_chart(map).unwrap().config().unwrap().clone();
        assert_eq!(
            frame.drag_label(&mut config, pick.feature, 0.0, 120.0),
            Some(NudgeResult::Moved)
        );
        assert_eq!(
            frame.drag_label(&mut config, pick.feature, 0.0, 80.0),
            Some(NudgeResult::Moved)
        );
        let offsets = &config.layers[0].label.as_ref().unwrap().offsets;
        assert_eq!(
            offsets,
            &[MapLabelOffset {
                feature: 5,
                dx: 0.0,
                dy: 200.0
            }]
        );
        renderer.map_chart(map).unwrap().set_config(config).unwrap();
        let image = export(&mut renderer, map, &archive, scale);
        save(&image, &format!("map_labels_dragged_{scale}x.png"));
        assert_eq!(
            count(&image, s, [207, 92, 280, 108], dark),
            0,
            "Ulsan's text left its place"
        );
        assert!(green(pixel(&image, 200 * s, 100 * s)), "its marker stays");
        let ink = count(&image, s, [207, 292, 280, 308], dark);
        assert!(
            ink > 40 * (s * s) as usize,
            "Ulsan's text at its offset: {ink}"
        );
        assert!(
            !green(pixel(&image, 200 * s, 300 * s)),
            "Daejeon gave way, its marker with it"
        );
        // The moved text picks as the label.
        let frame = renderer
            .map_chart(map)
            .unwrap()
            .prepare(&archive, (512, 512), scale)
            .unwrap();
        let moved = frame
            .pick([225.0, 300.0])
            .unwrap()
            .resolve_blocking()
            .unwrap();
        assert_eq!(moved, Some(pick));
    }
}

/// A label dragged past the data area stops at its edge, and its offset
/// stops growing at the area's size.
#[test]
fn a_label_dragged_past_the_edge_stays_inside_the_data_area() {
    let mut renderer = headless();
    let archive = archive(&[point_label([400.0, 200.0], 3, 0, "Pohang")], &[]);
    let map = renderer.register_map_chart(config(label_style())).unwrap();
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&archive, (512, 512), 1.0)
        .unwrap();
    let mut config = renderer.map_chart(map).unwrap().config().unwrap().clone();
    let feature = MapFeature::new(1, 3);
    for _ in 0..4 {
        frame.drag_label(&mut config, feature, 500.0, 0.0).unwrap();
    }
    let offset = config.layers[0].label.as_ref().unwrap().offset(3);
    assert_eq!(offset, [512.0, 0.0], "the area's width");
    renderer.map_chart(map).unwrap().set_config(config).unwrap();
    for scale in [1.0f32, 2.0] {
        let s = scale as u32;
        let image = export(&mut renderer, map, &archive, scale);
        save(&image, &format!("map_labels_edge_{scale}x.png"));
        let ink = count(&image, s, [440, 192, 512, 208], dark);
        assert!(
            ink > 40 * (s * s) as usize,
            "the text at the right edge: {ink}"
        );
        assert!(green(pixel(&image, 400 * s, 200 * s)), "the marker stays");
    }
}

/// Drags in any order keep the offsets sorted by feature, and the document
/// keeps them; a layer without labels answers `None`.
#[test]
fn drags_keep_offsets_sorted_and_survive_the_document() {
    let mut renderer = headless();
    let archive = archive(
        &[
            point_label([100.0, 100.0], 1, 0, "A"),
            point_label([100.0, 300.0], 7, 0, "B"),
            point_label([300.0, 300.0], 4, 0, "C"),
        ],
        &[],
    );
    let map = renderer.register_map_chart(config(label_style())).unwrap();
    let frame = renderer
        .map_chart(map)
        .unwrap()
        .prepare(&archive, (512, 512), 1.0)
        .unwrap();
    let mut config = renderer.map_chart(map).unwrap().config().unwrap().clone();
    for feature in [7, 1, 4, 7] {
        frame
            .drag_label(&mut config, MapFeature::new(1, feature), 3.0, -2.0)
            .unwrap();
    }
    let offsets = &config.layers[0].label.as_ref().unwrap().offsets;
    let order: Vec<(u32, f32)> = offsets.iter().map(|o| (o.feature, o.dx)).collect();
    assert_eq!(order, [(1, 3.0), (4, 3.0), (7, 6.0)]);
    // Back at its anchor, a label has no entry, so it no longer places
    // first; a zero move adds none.
    frame
        .drag_label(&mut config, MapFeature::new(1, 4), -3.0, 2.0)
        .unwrap();
    frame
        .drag_label(&mut config, MapFeature::new(1, 9), 0.0, 0.0)
        .unwrap();
    let left: Vec<u32> = config.layers[0]
        .label
        .as_ref()
        .unwrap()
        .offsets
        .iter()
        .map(|o| o.feature)
        .collect();
    assert_eq!(left, [1, 7]);
    assert_eq!(
        frame.drag_label(&mut config, MapFeature::new(0, 1), 1.0, 1.0),
        None
    );
    let json = serde_json::to_string(&config).unwrap();
    let back: MapConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, config);
    renderer.map_chart(map).unwrap().set_config(back).unwrap();
}
