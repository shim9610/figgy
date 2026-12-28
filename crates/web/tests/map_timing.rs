#![cfg(all(target_arch = "wasm32", feature = "map"))]
//! Map interaction timings on a page (#699): drag-pan, wheel zoom across
//! levels, continuous hover, click selection and decoration drag, each from
//! the input call to the finished frame (the GPU's submitted work done),
//! for one canvas and for three, with warm tiles and with tiles that must
//! be fetched; picks in flight beside other charts' frames; the cost of a
//! refetch after eviction. Not a `*_browser` test, so CI does not run it:
//!
//! ```sh
//! cargo test -p figgy --target wasm32-unknown-unknown --test map_timing \
//!   --no-run --message-format=json > build.jsonl
//! for run in 1 2 3; do xvfb-run -a node ci/wasm_browser_test.cjs build.jsonl; done
//! ```
//!
//! The "fetch" reads the archive from wasm memory: network latency is not
//! part of these numbers.

use std::io::Cursor;

use figgy::FiggyPage;
use renderer::{Color, MapCamera, MapConfig, MapLayerStyle, MapLegend, MapScaleBar};
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::*;

mod support;
use support::{canvas_800x500, js_text, value};

wasm_bindgen_test_configure!(run_in_browser);

/// 48 x 24 wobbly polygons of 768 vertices ("countries") and 600 polylines
/// of 200 vertices ("roads"), levels 0–6.
fn archive() -> Vec<u8> {
    let mut land = String::new();
    for i in 0..48 {
        for j in 0..24 {
            if !land.is_empty() {
                land.push(',');
            }
            let (cx, cy) = (-176.25 + f64::from(i) * 7.5, -69.0 + f64::from(j) * 6.0);
            let mut ring = String::new();
            for k in 0..=768 {
                let a = f64::from(k % 768) / 768.0 * std::f64::consts::TAU;
                let r = 1.0 + 0.25 * (a * 5.0 + f64::from(i + j)).sin();
                if k > 0 {
                    ring.push(',');
                }
                ring.push_str(&format!(
                    "[{},{}]",
                    cx + 3.0 * r * a.cos(),
                    cy + 2.4 * r * a.sin()
                ));
            }
            land.push_str(&format!(
                r#"{{"type":"Feature","properties":{{"name":"c{i}_{j}"}},"geometry":{{"type":"Polygon","coordinates":[[{ring}]]}}}}"#
            ));
        }
    }
    let mut roads = String::new();
    for r in 0..600u32 {
        if !roads.is_empty() {
            roads.push(',');
        }
        let (x0, y0) = (
            -170.0 + f64::from(r % 40) * 8.5,
            -60.0 + f64::from(r / 40) * 8.0,
        );
        let mut line = String::new();
        for k in 0..200 {
            let t = f64::from(k) / 199.0;
            if k > 0 {
                line.push(',');
            }
            line.push_str(&format!(
                "[{},{}]",
                x0 + 12.0 * t,
                y0 + 2.0 * (t * 20.0 + f64::from(r)).sin()
            ));
        }
        roads.push_str(&format!(
            r#"{{"type":"Feature","properties":{{"kind":"road"}},"geometry":{{"type":"LineString","coordinates":[{line}]}}}}"#
        ));
    }
    let mut importer = figgy_geo::Importer::new(figgy_geo::ImportOptions {
        max_zoom: Some(6),
        ..figgy_geo::ImportOptions::default()
    });
    let fc = |f: &str| format!(r#"{{"type":"FeatureCollection","features":[{f}]}}"#);
    importer.add_geojson("land", fc(&land).as_bytes()).unwrap();
    importer
        .add_geojson("roads", fc(&roads).as_bytes())
        .unwrap();
    let mut out = Cursor::new(Vec::new());
    importer.write_pmtiles(&mut out).unwrap();
    out.into_inner()
}

fn document(lon: f64, lat: f64, zoom: f64) -> String {
    let config = MapConfig::new(MapCamera::new(lon, lat, zoom), Color::WHITE)
        .with_layer(
            MapLayerStyle::new(0)
                .with_fill(Color::new(0.8, 0.3, 0.2, 1.0))
                .with_line(Color::new(0.1, 0.1, 0.1, 1.0), 1.0),
        )
        .with_layer(MapLayerStyle::new(1).with_line(Color::new(0.2, 0.2, 0.7, 1.0), 1.5))
        .with_title("Timing")
        .with_legend(Some(MapLegend::new()))
        .with_scale_bar(Some(MapScaleBar::new()));
    serde_json::to_string(&config).unwrap()
}

fn bytes(archive: &[u8], offset: f64, length: f64) -> js_sys::Uint8Array {
    let (offset, length) = (offset as usize, length as usize);
    js_sys::Uint8Array::from(&archive[offset..(offset + length).min(archive.len())])
}

fn now() -> f64 {
    js_sys::eval("performance.now()").unwrap().as_f64().unwrap()
}

thread_local! {
    static FETCHED_BYTES: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Draw chart `id`, fetching what it needs; returns the payloads fetched.
fn load(page: &mut FiggyPage, id: &str, archive: &[u8]) -> usize {
    let mut tiles = 0;
    for _ in 0..32 {
        if page.map_frame(id).unwrap() == 0 {
            return tiles;
        }
        let requests = page.map_requests(id).unwrap().to_vec();
        for r in requests.chunks_exact(6) {
            let kind = r[3] as u8;
            tiles += usize::from(kind == 1);
            if kind == 1 {
                FETCHED_BYTES.with(|b| b.set(b.get() + r[5]));
            }
            page.map_supply(
                id,
                r[0] as u8,
                r[1] as u32,
                r[2] as u32,
                kind,
                r[4],
                bytes(archive, r[4], r[5]),
            )
            .unwrap();
        }
    }
    panic!("{id} still pending");
}

async fn gpu_done(page: &FiggyPage) {
    JsFuture::from(page.submitted_work()).await.unwrap();
}

async fn setup(archive: &[u8], charts: &[&str], keep: bool) -> FiggyPage {
    let mut page = FiggyPage::create(JsValue::UNDEFINED).await.unwrap();
    let head = bytes(archive, 0.0, 16384.0);
    let range = page.add_map_archive("w".into(), head, keep).unwrap();
    let (o, l) = (
        range.get(0).as_f64().unwrap(),
        range.get(1).as_f64().unwrap(),
    );
    page.map_supply_metadata("w", bytes(archive, o, l)).unwrap();
    for id in charts {
        page.add_map_chart(
            (*id).into(),
            canvas_800x500(),
            "w",
            js_text(&document(0.0, 0.0, 2.0)),
            800,
            500,
        )
        .unwrap();
        load(&mut page, id, archive);
    }
    gpu_done(&page).await;
    page
}

struct Stats(Vec<f64>, Vec<f64>);

impl Stats {
    fn line(&mut self, name: &str, fetched: usize) -> String {
        self.0.sort_by(f64::total_cmp);
        self.1.sort_by(f64::total_cmp);
        let n = self.0.len();
        let cpu = if self.1.is_empty() {
            String::new()
        } else {
            let m = self.1.len();
            format!(
                "; CPU part median {:.1} ms, worst {:.1} ms",
                self.1[m / 2],
                self.1[m - 1]
            )
        };
        format!(
            "{name}: n {n}, median {:.1} ms, p90 {:.1} ms, worst {:.1} ms, tiles fetched {fetched}{cpu}",
            self.0[n / 2],
            self.0[(n * 9 / 10).min(n - 1)],
            self.0[n - 1]
        )
    }
}

/// A tick: `input` on chart `charts[0]`, then every chart in `charts`
/// drawn (fetching what it needs), to the finished GPU work.
async fn tick(
    page: &mut FiggyPage,
    archive: &[u8],
    charts: &[&str],
    input: impl FnOnce(&mut FiggyPage),
) -> (f64, usize, f64) {
    let t = now();
    input(page);
    let mut fetched = 0;
    for id in charts {
        fetched += load(page, id, archive);
    }
    let cpu = now() - t;
    gpu_done(page).await;
    (now() - t, fetched, cpu)
}

async fn gestures(archive: &[u8], charts: &[&str], out: &mut Vec<String>) {
    let label = format!("{} canvas", charts.len());
    let mut page = setup(archive, charts, false).await;
    for id in charts {
        page.map_set_camera(id, 10.0, 20.0, 4.0).unwrap();
        load(&mut page, id, archive);
    }
    // Drag-pan: 60 moves of 12 px, cold (new tiles), then the same back
    // and forth again, warm.
    for pass in ["cold", "warm"] {
        let mut s = Stats(Vec::new(), Vec::new());
        let mut fetched = 0;
        for k in 0..60 {
            let dx = if pass == "cold" || k < 30 {
                -12.0
            } else {
                12.0
            };
            let (ms, f, cpu) = tick(&mut page, archive, charts, |p| {
                for id in charts {
                    p.map_pan(id, dx, 4.0 * (k as f32 / 10.0).sin()).unwrap();
                }
            })
            .await;
            s.0.push(ms);
            s.1.push(cpu);
            fetched += f;
        }
        out.push(s.line(&format!("{label}, pan {pass}"), fetched));
        if pass == "cold" {
            // Back over the same ground, so the warm pass is warm.
            for _ in 0..30 {
                for id in charts {
                    page.map_pan(id, 12.0, 0.0).unwrap();
                }
            }
            for id in charts {
                load(&mut page, id, archive);
            }
            gpu_done(&page).await;
        }
    }
    // Wheel zoom from level 2 to 6 and back: 1.25x a notch.
    for pass in ["cold", "warm"] {
        for id in charts {
            page.map_set_camera(id, -40.0, -10.0, 2.0).unwrap();
        }
        let mut s = Stats(Vec::new(), Vec::new());
        let mut fetched = 0;
        let steps = (4.0f64 / 1.25f64.log2()).round() as usize;
        for k in 0..steps * 2 {
            let factor = if k < steps { 1.25 } else { 0.8 };
            let (ms, f, cpu) = tick(&mut page, archive, charts, |p| {
                for id in charts {
                    p.map_zoom_at(id, 400.0, 250.0, factor).unwrap();
                }
            })
            .await;
            s.0.push(ms);
            s.1.push(cpu);
            fetched += f;
        }
        out.push(s.line(&format!("{label}, wheel zoom 2→6→2 {pass}"), fetched));
    }
    // Continuous hover: one pick per move, awaited, no redraw.
    for id in charts {
        page.map_set_camera(id, 10.0, 20.0, 4.0).unwrap();
        load(&mut page, id, archive);
    }
    gpu_done(&page).await;
    let mut s = Stats(Vec::new(), Vec::new());
    for k in 0..60 {
        let t = now();
        let mut hit = page
            .map_hit(charts[0], 100.0 + 10.0 * k as f32, 250.0)
            .unwrap();
        hit.wait().await.unwrap();
        page.map_hover(charts[0], hit).unwrap();
        s.0.push(now() - t);
    }
    let first = s.0[0];
    out.push(s.line(&format!("{label}, hover (first {first:.1} ms)"), 0));
    // Click selection: pick, select, draw.
    let mut s = Stats(Vec::new(), Vec::new());
    for k in 0..20 {
        let t = now();
        let mut hit = page
            .map_hit(charts[0], 150.0 + 25.0 * k as f32, 250.0)
            .unwrap();
        hit.wait().await.unwrap();
        page.map_pick(charts[0], hit, false).unwrap();
        load(&mut page, charts[0], archive);
        gpu_done(&page).await;
        s.0.push(now() - t);
    }
    out.push(s.line(&format!("{label}, click select"), 0));
    page.map_clear_selection(charts[0]).unwrap();
    // Decoration drag: the title, 30 moves of 3 px.
    load(&mut page, charts[0], archive);
    let decorations = value(&page.map_decorations(charts[0]).unwrap());
    let title = decorations
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "chart_title")
        .unwrap()["rect"]
        .clone();
    let (tx, ty) = (
        title[0].as_f64().unwrap() + title[2].as_f64().unwrap() / 2.0,
        title[1].as_f64().unwrap() + title[3].as_f64().unwrap() / 2.0,
    );
    assert!(page.map_on_press(charts[0], tx as f32, ty as f32).unwrap());
    let mut s = Stats(Vec::new(), Vec::new());
    for _ in 0..30 {
        let (ms, _, cpu) = tick(&mut page, archive, &charts[..1], |p| {
            p.map_on_move(charts[0], 3.0, 1.0).unwrap()
        })
        .await;
        s.0.push(ms);
        s.1.push(cpu);
    }
    page.map_on_release(charts[0]).unwrap();
    out.push(s.line(&format!("{label}, decoration drag"), 0));
}

#[wasm_bindgen_test(async)]
async fn map_interaction_timings() {
    let archive = archive();
    let mut out = vec![format!("archive {} KB", archive.len() / 1024)];
    // Warm the pipelines once, outside the measurements.
    drop(setup(&archive, &["warm"], false).await);
    gestures(&archive, &["a"], &mut out).await;
    gestures(&archive, &["a", "b", "c"], &mut out).await;

    // Picks beside other charts: a frame of chart b while a pick of chart a
    // is in flight, against the same frame with none.
    let mut page = setup(&archive, &["a", "b"], false).await;
    for id in ["a", "b"] {
        page.map_set_camera(id, 10.0, 20.0, 4.0).unwrap();
        load(&mut page, id, &archive);
    }
    gpu_done(&page).await;
    let mut alone = Stats(Vec::new(), Vec::new());
    let mut beside = Stats(Vec::new(), Vec::new());
    for k in 0..20 {
        let (ms, _, _) = tick(&mut page, &archive, &["b"], |p| {
            p.map_pan("b", 1.0, 0.0).unwrap()
        })
        .await;
        alone.0.push(ms);
        let mut hit = page.map_hit("a", 100.0 + 20.0 * k as f32, 250.0).unwrap();
        let (ms, _, _) = tick(&mut page, &archive, &["b"], |p| {
            p.map_pan("b", -1.0, 0.0).unwrap()
        })
        .await;
        beside.0.push(ms);
        hit.wait().await.unwrap();
        page.map_hover("a", hit).unwrap();
    }
    out.push(alone.line("chart b frame, no pick in flight", 0));
    out.push(beside.line("chart b frame, chart a's pick in flight", 0));
    // A burst of 20 hovers begun at once (pointer moves faster than the
    // picks resolve): time to the last result.
    let t = now();
    let mut hits: Vec<_> = (0..20)
        .map(|k| page.map_hit("a", 100.0 + 25.0 * k as f32, 250.0).unwrap())
        .collect();
    for hit in &mut hits {
        hit.wait().await.unwrap();
    }
    let burst = now() - t;
    let t = now();
    let mut one = page.map_hit("a", 300.0, 250.0).unwrap();
    one.wait().await.unwrap();
    out.push(format!(
        "20 hovers in flight at once: last resolved after {burst:.1} ms; one alone {:.1} ms",
        now() - t
    ));
    drop(page);

    // Refetch after eviction: a released archive, the start view loaded,
    // then a raster sweep over the world at level 6 until twice the
    // arena's first 4 MiB was fetched, which evicts the start view, then
    // back to it.
    let mut page = setup(&archive, &["a"], false).await;
    page.map_set_camera("a", -150.0, 40.0, 6.0).unwrap();
    let t = now();
    let first = load(&mut page, "a", &archive);
    gpu_done(&page).await;
    let cold = now() - t;
    FETCHED_BYTES.with(|b| b.set(0.0));
    let held = |page: &FiggyPage| page.map_archive_held_bytes("w").unwrap();
    assert_eq!(held(&page), 0.0);
    let mut swept = 0;
    let mut frames = 0;
    'sweep: for row in 0..8 {
        for col in 0..48 {
            let lon = -170.0 + 7.5 * f64::from(col);
            let lat = 60.0 - 15.0 * f64::from(row);
            page.map_set_camera("a", lon, lat, 6.0).unwrap();
            swept += load(&mut page, "a", &archive);
            frames += 1;
            if swept > 600 {
                break 'sweep;
            }
        }
    }
    gpu_done(&page).await;
    out.push(format!(
        "sweep payload bytes {:.0} KB; gpu memory {}",
        FETCHED_BYTES.with(|b| b.get()) / 1024.0,
        support::text_of(&page.gpu_memory_status().unwrap())
    ));
    page.map_set_camera("a", -150.0, 40.0, 6.0).unwrap();
    let t = now();
    let again = load(&mut page, "a", &archive);
    let again_cpu = now() - t;
    gpu_done(&page).await;
    let back = now() - t;
    let t = now();
    load(&mut page, "a", &archive);
    let warm_cpu = now() - t;
    gpu_done(&page).await;
    let warm = now() - t;
    out.push(format!(
        "refetch: start view {first} tiles {cold:.1} ms; sweep {frames} frames fetched {swept} tiles; back: {again} tiles refetched, {back:.1} ms (CPU {again_cpu:.1} ms); same view warm {warm:.1} ms (CPU {warm_cpu:.1} ms)"
    ));
    for line in &out {
        console_log!("MAPTIMING {line}");
    }
}

/// A map with 100,000 scatter points linked over it (#699 phase 4), against
/// the map alone: a drag-pan tick draws the map, and with the link also the
/// chart, whose ranges followed the pan, to the finished GPU work.
#[wasm_bindgen_test(async)]
async fn linked_scatter_timings() {
    use renderer::config::AxisScale;
    use renderer::data_config::{DataRenderType, DataScatterStyleConfig, ScatterShape, XySeries};
    let archive = archive();
    let mut page = setup(&archive, &["a"], false).await;
    let mut map: MapConfig =
        serde_json::from_str(&page.map_get_document_json("a").unwrap()).unwrap();
    map.camera = MapCamera::new(10.0, 45.0, 5.0);
    map.decorations.data_area = Some(renderer::layout::RectF {
        x: 130.0,
        y: 60.0,
        width: 600.0,
        height: 360.0,
    });
    page.map_set_document_json("a", &serde_json::to_string(&map).unwrap(), 800, 500)
        .unwrap();
    load(&mut page, "a", &archive);
    gpu_done(&page).await;
    let mut alone = pan_ticks(&mut page, &archive, &[]).await;

    // 100,000 points over the view, deterministic.
    let n = 100_000;
    let mut seed = 0x2545_f491u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        f64::from(seed) / f64::from(u32::MAX)
    };
    let lon: Vec<f64> = (0..n).map(|_| -10.0 + 40.0 * next()).collect();
    let lat: Vec<f64> = (0..n).map(|_| 30.0 + 28.0 * next()).collect();
    page.add_chart("c".into(), canvas_800x500()).unwrap();
    page.register_column_f64("lon", js_sys::Float64Array::from(&lon[..]))
        .unwrap();
    page.register_column_f64("lat", js_sys::Float64Array::from(&lat[..]))
        .unwrap();
    let mut config = renderer::default::default_config();
    config.chart_area = renderer::layout::ChartArea(renderer::layout::Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 500,
    });
    config.background = None;
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.left_y.scale = AxisScale::WebMercator;
    config.left_y.min = 30.0;
    config.left_y.max = 58.0;
    config.bottom_x.min = -10.0;
    config.bottom_x.max = 30.0;
    config.bottom_x.major_spacing = 5.0;
    config.left_y.major_spacing = 5.0;
    page.set_config_json("c", &serde_json::to_string(&config).unwrap())
        .unwrap();
    let series = vec![renderer::SeriesConfig::new(
        "points",
        "lon",
        "lat",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::new(0.1, 0.2, 0.9, 0.8))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(3.0)
                .with_point_style_table(None)
                .with_point_style_index_column(None)
                .with_point_style_overrides(None)
                .with_point_color_map(None)
                .with_point_size_map(None),
        )),
    )];
    page.set_series_json("c", &serde_json::to_string(&series).unwrap())
        .unwrap();
    // The chart alone: each tick shifts its x range and draws it.
    for _ in 0..3 {
        page.frame("c").unwrap();
        gpu_done(&page).await;
    }
    let mut chart_alone = Stats(Vec::new(), Vec::new());
    for k in 0..30 {
        let shift = if k % 2 == 0 { 0.1 } else { -0.1 };
        config.bottom_x.min += shift;
        config.bottom_x.max += shift;
        let t = now();
        page.set_config_json("c", &serde_json::to_string(&config).unwrap())
            .unwrap();
        page.frame("c").unwrap();
        chart_alone.1.push(now() - t);
        gpu_done(&page).await;
        chart_alone.0.push(now() - t);
    }
    let _link = page
        .link_map("a", "c", js_sys::JSON::parse(r#"{"owner":"map"}"#).unwrap())
        .unwrap();
    // Warm the chart's pipelines outside the measurement.
    for _ in 0..3 {
        page.frame("c").unwrap();
        gpu_done(&page).await;
    }
    let mut linked = pan_ticks(&mut page, &archive, &["c"]).await;
    let out = [
        alone.line("map alone, pan tick", 0),
        chart_alone.line("100,000 scatter points alone, range shift tick", 0),
        linked.line("map + 100,000 linked scatter points, pan tick", 0),
    ];
    for line in &out {
        console_log!("MAPTIMING {line}");
    }
}

/// 30 drag-pan ticks of map `a`, each drawing the map and then `charts`,
/// to the finished GPU work.
async fn pan_ticks(page: &mut FiggyPage, archive: &[u8], charts: &[&str]) -> Stats {
    let mut s = Stats(Vec::new(), Vec::new());
    for k in 0..30 {
        let dx = if k % 2 == 0 { 6.0 } else { -6.0 };
        let t = now();
        page.map_pan("a", dx, 0.0).unwrap();
        load(page, "a", archive);
        for id in charts {
            page.frame(id).unwrap();
        }
        s.1.push(now() - t);
        gpu_done(page).await;
        s.0.push(now() - t);
    }
    s
}
