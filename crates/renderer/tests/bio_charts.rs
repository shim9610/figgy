//! The `bio` builders (#946), end to end through the public API: each
//! builds over registered columns, draws at 1x and 2x, answers a pick at a
//! known row and round-trips its document as JSON. The builders add no
//! drawing path, so these tests check what the builder writes: the series
//! name the host's columns, the ranges hold the data, the picks report the
//! host's rows.
#![cfg(feature = "bio")]

use test_gpu::BlockOn as _;
#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::shared_device;

use renderer::bio::{self, BioChart, NamedPoint};
use renderer::layout::Rect;
use renderer::{
    Chart, ExportOptions, ExportSource, FiggyError, PickedData, RasterImage, Renderer,
    RendererDevice, RuleKind, encode_png,
};

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut renderer = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .expect("GPU picking");
    renderer
}

fn probe_dir() -> String {
    let dir = std::env::var("FIGGY_PROBE_DIR")
        .unwrap_or_else(|_| env!("CARGO_TARGET_TMPDIR").to_string());
    std::fs::create_dir_all(&dir).expect("create probe directory");
    dir
}

/// Exports `built` at 1x and 2x as a document and checks each image's size
/// and that it holds ink besides the white ground; writes the PNGs for a
/// look.
fn draws(r: &mut Renderer, name: &str, built: &BioChart) {
    let (chart, series) = built;
    let mut size_1x = (0, 0);
    for scale in [1.0f32, 2.0] {
        let img: RasterImage = r
            .export_rgba(
                ExportSource::chart(chart, series),
                ExportOptions::document(scale).with_clear(renderer::Color::WHITE),
            )
            .block_on()
            .unwrap_or_else(|e| panic!("{name} {scale}x: {e}"));
        // A document holds the chart and its subplots; 2x is twice 1x.
        if scale == 1.0 {
            size_1x = (img.width, img.height);
        } else {
            assert_eq!(
                (img.width, img.height),
                (size_1x.0 * 2, size_1x.1 * 2),
                "{name}"
            );
        }
        let inked = img
            .rgba
            .chunks_exact(4)
            .filter(|p| p[0] < 200 || p[1] < 200 || p[2] < 200)
            .count();
        assert!(inked > 500, "{name} {scale}x draws ({inked} inked pixels)");
        let png = encode_png(&img).expect("encode png");
        std::fs::write(format!("{}/bio_{name}_{scale}x.png", probe_dir()), png).expect("write png");
    }
}

/// The document survives a JSON round trip unchanged.
fn round_trips(name: &str, built: &BioChart) {
    let (chart, series) = built;
    // Once saved, the document re-serializes unchanged.
    let first = serde_json::to_string(chart.config()).expect("config json");
    let read: renderer::Config = serde_json::from_str(&first).expect("config read");
    let config = serde_json::to_string(&read).expect("config saved");
    let back: renderer::Config = serde_json::from_str(&config).expect("config back");
    let again = serde_json::to_string(&back).unwrap();
    if again != config {
        let at = again
            .bytes()
            .zip(config.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(again.len().min(config.len()));
        let from = at.saturating_sub(200);
        panic!(
            "{name} config re-serializes differently at byte {at}:\n  saved: {}\n  again: {}",
            &config[from..(at + 200).min(config.len())],
            &again[from..(at + 200).min(again.len())]
        );
    }
    let text = serde_json::to_string(series).expect("series json");
    let back: Vec<renderer::SeriesConfig> = serde_json::from_str(&text).expect("series back");
    assert_eq!(&back, series, "{name} series");
}

/// Data `(x, y)` of the main panel → pixel at 1x.
fn data_px(chart: &Chart, x: f64, y: f64) -> (f32, f32) {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let axis = &cfg.bottom_x;
    let tx = if axis.scale == renderer::config::AxisScale::Logarithmic {
        (x.ln() - axis.min.ln()) / (axis.max.ln() - axis.min.ln())
    } else {
        (x - axis.min) / (axis.max - axis.min)
    };
    // A categorical axis puts category k at k, its band k ± 0.5.
    let (y_min, y_max) = match cfg.left_y.categories.as_ref() {
        Some(categories) => (-0.5, categories.len() as f64 - 0.5),
        None => (cfg.left_y.min, cfg.left_y.max),
    };
    let ty = (y - y_min) / (y_max - y_min);
    (
        (da.x as f64 + tx * da.width as f64) as f32,
        ((da.y + da.height) as f64 - ty * da.height as f64) as f32,
    )
}

/// Registers `built` and picks at pixel `at`.
fn pick(r: &mut Renderer, built: &BioChart, at: (f32, f32)) -> Option<PickedData> {
    let (chart, series) = built;
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .expect("register");
    let document = chart.config().document_area();
    // A pick answers for a chart that has been shown.
    let (config, panel, scale) = r.chart(id).unwrap().display_config();
    let shown = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &shown,
            panel,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .expect("view");
    r.prepare_registered(&mut [renderer::RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])
    .expect("prepare");
    let hit = r
        .chart_mut(id)
        .unwrap()
        .pick_data(renderer::GpuPickRequest::new(
            [at.0, at.1],
            Rect {
                x: panel.x,
                y: panel.y,
                width: (document.x + document.width) as u32,
                height: (document.y + document.height) as u32,
            },
            1.0,
            4.0,
        ))
        .unwrap()
        .resolve()
        .block_on()
        .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    hit
}

fn point_index(hit: Option<PickedData>, series: &str) -> usize {
    match hit {
        Some(PickedData::Point {
            series_id,
            point_index,
            ..
        }) if series_id == series => point_index,
        other => panic!("expected a point of {series}, got {other:?}"),
    }
}

/// A small deterministic generator (xorshift64*).
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

// ───── Volcano and MA ───────────────────────────────────────────────────────

/// A study of `n` genes: fold, −log10 p, mean and class (0 up, 1 down,
/// 2 not significant); gene 0 is the most significant.
fn study(r: &mut Renderer, n: usize) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut fold, mut log_p, mut mean, mut class) = (vec![], vec![], vec![], vec![]);
    for i in 0..n {
        let f = if i == 0 { 3.5 } else { 4.0 * rng.unit() - 2.0 };
        let p = if i == 0 {
            12.0
        } else {
            6.0 * rng.unit() * f.abs() / 2.0
        };
        fold.push(f);
        log_p.push(p);
        mean.push(2.0 + 10.0 * rng.unit());
        let significant = p >= -(0.05f64).log10() && f.abs() >= 1.0;
        class.push(match (significant, f > 0.0) {
            (true, true) => 0.0f32,
            (true, false) => 1.0,
            _ => 2.0,
        });
    }
    r.add_column("fold", &fold).unwrap();
    r.add_column("logp", &log_p).unwrap();
    r.add_column("mean", &mean).unwrap();
    r.add_column("class", &class).unwrap();
}

#[test]
fn volcano_and_ma() {
    let mut r = renderer();
    study(&mut r, 5000);
    let volcano = bio::Volcano::new("fold", "logp")
        .with_class("class")
        .with_names(vec![NamedPoint::new("TOP1", 3.5, 12.0)])
        .build(&r, 900, 700)
        .unwrap();
    draws(&mut r, "volcano", &volcano);
    round_trips("volcano", &volcano);
    let at = data_px(&volcano.0, 3.5, 12.0);
    assert_eq!(point_index(pick(&mut r, &volcano, at), "genes"), 0);

    let ma = bio::MaPlot::new("mean", "fold")
        .with_class("class")
        .build(&r, 900, 600)
        .unwrap();
    draws(&mut r, "ma", &ma);
    round_trips("ma", &ma);
}

/// Whether segments `a0`–`a1` and `b0`–`b1` cross inside both.
fn segments_cross(a0: (f32, f32), a1: (f32, f32), b0: (f32, f32), b1: (f32, f32)) -> bool {
    let side = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    side(b0, b1, a0) * side(b0, b1, a1) < 0.0 && side(a0, a1, b0) * side(a0, a1, b1) < 0.0
}

/// The names' leaders of a built volcano or MA plot, in pixels: from the
/// name's end to its point.
fn leaders(chart: &Chart) -> Vec<((f32, f32), (f32, f32))> {
    use renderer::{Anchor, AnnotationKind};
    let cfg = chart.config();
    let da = cfg.data_area().unwrap();
    let px = |anchor: &Anchor| match *anchor {
        Anchor::Ratio { x, y } => (
            da.x as f32 + x * da.width as f32,
            da.y as f32 + y * da.height as f32,
        ),
        Anchor::Data { x, y } => data_px(chart, x, y),
        _ => unreachable!("the builders anchor to the plot or the data"),
    };
    cfg.annotations
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            AnnotationKind::Arrow { from, to, .. } => Some((px(from), px(to))),
            _ => None,
        })
        .collect()
}

// The blind test of 0.20: ten genes named in the upper corners of a volcano
// plot got leaders that crossed, names over other genes and a legend the
// significance line ran through. The names now line the plot's edges, no
// two leaders cross, every name ends clear of its point's side of the plot
// and the legend sits clear of the threshold lines; also for an MA plot.
#[test]
fn volcano_names_do_not_cross_and_the_legend_clears_the_lines() {
    use renderer::SelectionGeometry as _;
    let mut r = renderer();
    study(&mut r, 5000);
    // The ten most significant genes of the blind test, close together in
    // the upper corners.
    let names: Vec<NamedPoint> = [
        (-5.9, 12.7),
        (-6.1, 11.4),
        (-5.3, 10.8),
        (-4.8, 10.75),
        (-6.5, 10.75),
        (-6.0, 10.8),
        (6.4, 14.3),
        (5.4, 11.15),
        (5.0, 10.75),
        (4.5, 10.75),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(x, y))| NamedPoint::new(format!("GENE{:05}", 200 + i * 7), x, y))
    .collect();
    let volcano = bio::Volcano::new("fold", "logp")
        .with_class("class")
        .with_names(names.clone())
        .build(&r, 1000, 800)
        .unwrap();
    draws(&mut r, "volcano names", &volcano);
    let ma = bio::MaPlot::new("mean", "fold")
        .with_class("class")
        .with_names(
            names
                .iter()
                .map(|n| NamedPoint::new(n.name.clone(), 2.0 + n.x.abs() * 2.0, n.x))
                .collect(),
        )
        .build(&r, 1000, 800)
        .unwrap();
    draws(&mut r, "ma names", &ma);
    for (what, built) in [("volcano", &volcano), ("ma", &ma)] {
        let chart = &built.0;
        let lines = leaders(chart);
        assert_eq!(lines.len(), names.len(), "{what}: one leader per name");
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                assert!(
                    !segments_cross(a.0, a.1, b.0, b.1),
                    "{what}: leaders {a:?} and {b:?} cross"
                );
            }
        }
        let cfg = chart.config();
        let measure = renderer::CpuTextMeasure::for_style(&cfg.draw_style);
        let legend = renderer::LegendElement
            .bounds(cfg, &measure)
            .expect("legend");
        for (from, _) in &lines {
            let inside = from.0 >= legend.x
                && from.0 <= legend.x + legend.width
                && from.1 >= legend.y
                && from.1 <= legend.y + legend.height;
            assert!(!inside, "{what}: a leader starts in the legend");
        }
    }
    // The volcano's legend clears its threshold lines: |fold| = 1 and the
    // p = 0.05 line.
    let cfg = volcano.0.config();
    let measure = renderer::CpuTextMeasure::for_style(&cfg.draw_style);
    let legend = renderer::LegendElement
        .bounds(cfg, &measure)
        .expect("legend");
    let (left, _) = data_px(&volcano.0, -1.0, 0.0);
    let (right, _) = data_px(&volcano.0, 1.0, 0.0);
    let (_, p) = data_px(&volcano.0, 0.0, -(0.05f64).log10());
    for x in [left, right] {
        assert!(
            x < legend.x || x > legend.x + legend.width,
            "a fold line crosses the legend"
        );
    }
    assert!(
        p < legend.y || p > legend.y + legend.height,
        "the p line crosses the legend"
    );
}

/// A column that is not registered is refused by name, before anything is
/// built.
#[test]
fn unknown_columns_are_refused() {
    let r = renderer();
    let Err(err) = bio::Volcano::new("nope", "logp").build(&r, 400, 300) else {
        panic!("an unknown column is refused");
    };
    assert!(matches!(err, FiggyError::UnknownColumn { id } if id == "nope"));
    let _ = RuleKind::StreamedBioChart;
}

// ───── Manhattan and QQ ─────────────────────────────────────────────────────

#[cfg(feature = "genomic")]
#[test]
fn manhattan_and_qq() {
    use renderer::genomic::{GenomicAxis, GenomicSegment};
    let mut r = renderer();
    let genome = GenomicAxis::new(
        (1..=6)
            .map(|k| GenomicSegment::new(format!("chr{k}"), 1.0e6 * (7 - k) as f64))
            .collect::<Vec<_>>(),
    );
    let mut rng = Rng(7);
    let (mut segment, mut position, mut log_p) = (vec![], vec![], vec![]);
    for k in 0..6u32 {
        let length = 1.0e6 * (6 - k) as f64;
        for i in 0..2000 {
            segment.push(k);
            position.push(length * i as f64 / 2000.0);
            log_p.push(if k == 2 && i == 1000 {
                11.0
            } else {
                -rng.unit().max(1e-9).log10()
            });
        }
    }
    r.add_column("seg", &segment).unwrap();
    r.add_column("pos", &position).unwrap();
    r.add_column("p", &log_p).unwrap();
    let built = bio::Manhattan::new("seg", "pos", "p", genome)
        .build(&r, 1200, 500)
        .unwrap();
    draws(&mut r, "manhattan", &built);
    round_trips("manhattan", &built);

    let n = 3000;
    let mut observed: Vec<f64> = (0..n).map(|_| -rng.unit().max(1e-12).log10()).collect();
    observed.sort_by(|a, b| b.total_cmp(a));
    let expected: Vec<f64> = (0..n)
        .map(|i| -((i as f64 + 0.5) / n as f64).log10())
        .collect();
    r.add_column("qq.e", &expected).unwrap();
    r.add_column("qq.o", &observed).unwrap();
    let qq = bio::QqPlot::new("qq.e", "qq.o")
        .build(&r, 600, 600)
        .unwrap();
    draws(&mut r, "qq", &qq);
    round_trips("qq", &qq);
    let at = data_px(&qq.0, expected[0], observed[0]);
    assert_eq!(point_index(pick(&mut r, &qq, at), "variants"), 0);
}

// ───── PAE and pLDDT ────────────────────────────────────────────────────────

#[cfg(feature = "field")]
#[test]
fn pae_matrix() {
    use renderer::data_config::MatrixRef;
    let mut r = renderer();
    let n = 60;
    let residues: Vec<f64> = (1..=n).map(f64::from).collect();
    r.add_column("res", &residues).unwrap();
    let mut columns = Vec::new();
    for i in 0..n {
        let values: Vec<f64> = (0..n)
            .map(|j| (0.5 + 0.6 * (i as f64 - j as f64).abs()).min(31.0))
            .collect();
        let id = format!("pae{i}");
        r.add_column(id.clone(), &values).unwrap();
        columns.push(id);
    }
    let built = bio::PaeMatrix::new("res", MatrixRef::columns_are_x(columns))
        .build(&r, 700, 620)
        .unwrap();
    draws(&mut r, "pae", &built);
    round_trips("pae", &built);
    let at = data_px(&built.0, 11.0, 31.0);
    match pick(&mut r, &built, at) {
        Some(PickedData::MatrixCell {
            x_index, y_index, ..
        }) => assert_eq!((x_index, y_index), (10, 30)),
        other => panic!("expected a matrix cell, got {other:?}"),
    }
}

#[cfg(feature = "molecule")]
#[test]
fn plddt_structure() {
    let mut r = renderer();
    // A helix of 40 residues, then a strand of 20.
    let n = 60;
    let (mut x, mut y, mut z, mut ss, mut plddt) = (vec![], vec![], vec![], vec![], vec![]);
    for i in 0..n {
        let t = i as f64;
        if i < 40 {
            x.push(2.3 * (t * 1.745).cos());
            y.push(2.3 * (t * 1.745).sin());
            z.push(1.5 * t);
            ss.push(1.0);
        } else {
            x.push(8.0 + 3.3 * (t - 40.0) * 0.3);
            y.push(4.0);
            z.push(60.0 - 3.3 * (t - 40.0));
            ss.push(2.0);
        }
        plddt.push(40.0 + t);
    }
    for (id, values) in [
        ("ca.x", &x),
        ("ca.y", &y),
        ("ca.z", &z),
        ("ss", &ss),
        ("plddt", &plddt),
    ] {
        r.add_column(id, values).unwrap();
    }
    let built = bio::PlddtStructure::new("ca.x", "ca.y", "ca.z", "ss", "plddt")
        .build(&r, 700, 620)
        .unwrap();
    draws(&mut r, "plddt", &built);
    round_trips("plddt", &built);
}

// ───── Clinical ─────────────────────────────────────────────────────────────

#[test]
fn kaplan_meier() {
    let mut r = renderer();
    let mut arms = Vec::new();
    for (k, hazard) in [0.02, 0.04].into_iter().enumerate() {
        let time: Vec<f64> = (0..=48).map(f64::from).collect();
        let survival: Vec<f64> = time.iter().map(|t| (-hazard * t).exp()).collect();
        r.add_column(format!("t{k}"), &time).unwrap();
        r.add_column(format!("s{k}"), &survival).unwrap();
        let censor_t = [10.5f64, 22.5, 37.5];
        let censor_s: Vec<f64> = censor_t
            .iter()
            .map(|t| (-hazard * t.floor()).exp())
            .collect();
        r.add_column(format!("ct{k}"), &censor_t.as_slice())
            .unwrap();
        r.add_column(format!("cs{k}"), &censor_s).unwrap();
        let color = if k == 0 {
            renderer::Color::from_rgb8(36, 110, 190)
        } else {
            renderer::Color::from_rgb8(200, 60, 45)
        };
        arms.push(
            bio::KaplanMeierArm::new(
                ["Treatment", "Control"][k],
                color,
                format!("t{k}"),
                format!("s{k}"),
            )
            .with_censored(format!("ct{k}"), format!("cs{k}"))
            .with_at_risk(
                (0..5)
                    .map(|j| (120 - j * 10 * (k as i32 + 1)).to_string())
                    .collect(),
            ),
        );
    }
    let built = bio::KaplanMeier::new(arms)
        .with_at_risk_times(vec![0.0, 12.0, 24.0, 36.0, 48.0])
        .build(&r, 900, 680)
        .unwrap();
    draws(&mut r, "kaplan_meier", &built);
    round_trips("kaplan_meier", &built);
    let at = data_px(&built.0, 37.5, (-0.04f64 * 37.0).exp());
    assert_eq!(point_index(pick(&mut r, &built, at), "arm.1.censored"), 2);
}

#[cfg(feature = "bar")]
#[test]
fn forest_and_swimmer() {
    let mut r = renderer();
    // Row 0 is the pooled estimate; studies on rows 1..=6.
    let est = [0.82, 0.64, 0.91, 0.58, 0.77, 1.05];
    let low: Vec<f64> = est.iter().map(|e| e * 0.75).collect();
    let high: Vec<f64> = est.iter().map(|e| e * 1.33).collect();
    let rows: Vec<f64> = (1..=6).map(f64::from).collect();
    r.add_column("f.row", &rows).unwrap();
    r.add_column("f.est", &est.as_slice()).unwrap();
    r.add_column("f.low", &low).unwrap();
    r.add_column("f.high", &high).unwrap();
    let mut names = vec!["Pooled".to_string()];
    names.extend((1..=6).map(|k| format!("Study {k}")));
    let ratios: Vec<String> = std::iter::once("0.78".to_string())
        .chain(est.iter().map(|e| format!("{e:.2}")))
        .collect();
    let built = bio::ForestPlot::new(names, "f.row", "f.est", "f.low", "f.high")
        .ratios()
        .with_pooled(Some(bio::ForestRow {
            row: 0.0,
            estimate: 0.78,
            low: 0.7,
            high: 0.87,
        }))
        .with_columns(vec![renderer::TableLine::new("HR", ratios)])
        .build(&r, 1000, 560)
        .unwrap();
    draws(&mut r, "forest", &built);
    round_trips("forest", &built);
    let at = data_px(&built.0, est[3], 4.0);
    assert_eq!(point_index(pick(&mut r, &built, at), "estimates"), 3);

    let n = 12;
    let row: Vec<f64> = (0..n).map(f64::from).collect();
    let start = vec![0.0; n as usize];
    let end: Vec<f64> = (0..n).map(|k| 3.0 + 2.0 * f64::from(k)).collect();
    let response: Vec<f64> = (0..n).map(|k| f64::from(k % 3)).collect();
    r.add_column("s.row", &row).unwrap();
    r.add_column("s.start", &start).unwrap();
    r.add_column("s.end", &end).unwrap();
    r.add_column("s.resp", &response).unwrap();
    let ev_t: Vec<f64> = (0..n).map(|k| 1.0 + f64::from(k)).collect();
    r.add_column("s.ev.t", &ev_t).unwrap();
    r.add_column("s.ev.row", &row).unwrap();
    let names = (0..n).map(|k| format!("P{:02}", k + 1)).collect();
    let built = bio::SwimmerPlot::new(names, "s.row", "s.start", "s.end")
        .with_response(
            "s.resp",
            vec![
                bio::Class::new("Complete", renderer::Color::from_rgb8(27, 120, 55)),
                bio::Class::new("Partial", renderer::Color::from_rgb8(90, 174, 97)),
                bio::Class::new("Stable", renderer::Color::from_rgb8(200, 200, 200)),
            ],
        )
        .with_events(vec![bio::SwimmerEvent::new(
            "First response",
            renderer::ScatterShape::TriangleFilled,
            renderer::Color::from_rgb8(30, 30, 30),
            "s.ev.t",
            "s.ev.row",
        )])
        .build(&r, 900, 700)
        .unwrap();
    draws(&mut r, "swimmer", &built);
    round_trips("swimmer", &built);
    let at = data_px(&built.0, 6.0, 5.0);
    assert_eq!(point_index(pick(&mut r, &built, at), "events.0"), 5);
}

#[test]
fn spider() {
    let mut r = renderer();
    let mut groups = Vec::new();
    for (k, depth) in [-60.0, 10.0].into_iter().enumerate() {
        let (mut t, mut c) = (vec![], vec![]);
        for patient in 0..5 {
            for scan in 0..8 {
                t.push(6.0 * f64::from(scan));
                c.push(depth * f64::from(scan) / 7.0 + f64::from(patient) * 4.0);
            }
            t.push(f64::NAN);
            c.push(f64::NAN);
        }
        r.add_column(format!("sp.t{k}"), &t).unwrap();
        r.add_column(format!("sp.c{k}"), &c).unwrap();
        groups.push(bio::SpiderGroup::new(
            ["Responders", "Progressors"][k],
            [
                renderer::Color::from_rgb8(36, 110, 190),
                renderer::Color::from_rgb8(200, 60, 45),
            ][k],
            format!("sp.t{k}"),
            format!("sp.c{k}"),
        ));
    }
    let built = bio::SpiderPlot::new(groups).build(&r, 900, 640).unwrap();
    draws(&mut r, "spider", &built);
    round_trips("spider", &built);
}

// ───── Expression ───────────────────────────────────────────────────────────

#[test]
fn embedding_ridgeline_biplot() {
    let mut r = renderer();
    let mut rng = Rng(11);
    let (mut x, mut y, mut cluster, mut value) = (vec![], vec![], vec![], vec![]);
    let centres = [(-5.0, 2.0), (4.0, 4.0), (1.0, -5.0)];
    for i in 0..30_000 {
        let k = i % 3;
        let (cx, cy) = centres[k];
        x.push((cx + 2.0 * (rng.unit() - 0.5) * 2.0) as f32);
        y.push((cy + 2.0 * (rng.unit() - 0.5) * 2.0) as f32);
        cluster.push(k as f32);
        value.push((4.0 * rng.unit()) as f32);
    }
    // Cell 0 at a known place.
    x[0] = 9.0;
    y[0] = 9.0;
    r.add_column("u.x", &x).unwrap();
    r.add_column("u.y", &y).unwrap();
    r.add_column("u.c", &cluster).unwrap();
    r.add_column("u.v", &value).unwrap();
    let classes = ["T", "B", "Mono"]
        .iter()
        .zip([[214, 96, 77], [66, 133, 196], [90, 174, 97]])
        .map(|(n, [r, g, b])| bio::Class::new(*n, renderer::Color::from_rgb8(r, g, b)))
        .collect();
    let built = bio::Embedding::new("u.x", "u.y")
        .with_clusters("u.c", classes)
        .with_names(vec![NamedPoint::new("T", -5.0, 2.0)])
        .build(&r, 800, 720)
        .unwrap();
    draws(&mut r, "embedding_clusters", &built);
    round_trips("embedding_clusters", &built);
    let at = data_px(&built.0, 9.0, 9.0);
    assert_eq!(point_index(pick(&mut r, &built, at), "cells"), 0);
    let built = bio::Embedding::new("u.x", "u.y")
        .with_value("u.v", renderer::ColorMap::Viridis, 0.0, 4.0, "Expression")
        .build(&r, 800, 720)
        .unwrap();
    draws(&mut r, "embedding_value", &built);

    let grid: Vec<f64> = (0..121).map(|i| 6.0 * f64::from(i) / 120.0).collect();
    r.add_column("rg.x", &grid).unwrap();
    let mut ridges = Vec::new();
    for k in 0..5 {
        let mean = 1.0 + 0.8 * k as f64;
        let d: Vec<f64> = grid
            .iter()
            .map(|x| (-0.5 * ((x - mean) / 0.5).powi(2)).exp())
            .collect();
        r.add_column(format!("rg.d{k}"), &d).unwrap();
        ridges.push(bio::Ridge::new(
            format!("Type {k}"),
            renderer::Color::from_rgb8(60 + 40 * k as u8, 120, 200 - 30 * k as u8),
            "rg.x",
            format!("rg.d{k}"),
        ));
    }
    let built = bio::RidgelinePlot::new(ridges).build(&r, 800, 700).unwrap();
    draws(&mut r, "ridgeline", &built);
    round_trips("ridgeline", &built);

    let mut groups = Vec::new();
    for (k, (cx, cy)) in [(-4.0, 0.0), (3.0, 3.0)].into_iter().enumerate() {
        let sx: Vec<f64> = (0..40).map(|_| cx + 2.0 * rng.unit() - 1.0).collect();
        let sy: Vec<f64> = (0..40).map(|_| cy + 2.0 * rng.unit() - 1.0).collect();
        r.add_column(format!("pc.x{k}"), &sx).unwrap();
        r.add_column(format!("pc.y{k}"), &sy).unwrap();
        groups.push(bio::ScoreGroup::new(
            ["Control", "Drug"][k],
            [
                renderer::Color::from_rgb8(120, 120, 120),
                renderer::Color::from_rgb8(214, 96, 77),
            ][k],
            format!("pc.x{k}"),
            format!("pc.y{k}"),
        ));
    }
    let lx = [5.0, -4.0, 1.0];
    let ly = [1.0, 2.0, -5.0];
    r.add_column("ld.x", &lx.as_slice()).unwrap();
    r.add_column("ld.y", &ly.as_slice()).unwrap();
    let names = ["MKI67", "CDKN1A", "HMOX1"]
        .iter()
        .enumerate()
        .map(|(k, n)| NamedPoint::new(*n, lx[k], ly[k]))
        .collect();
    let built = bio::Biplot::new(groups)
        .with_loadings("ld.x", "ld.y", names)
        .with_explained(41.8, 23.6)
        .build(&r, 800, 720)
        .unwrap();
    draws(&mut r, "biplot", &built);
    round_trips("biplot", &built);
}

// ───── Stems over a panel ───────────────────────────────────────────────────

#[test]
fn lollipop_and_mirror_spectrum() {
    let mut r = renderer();
    let residues = [45.0, 120.0, 250.0, 251.0, 400.0];
    let counts = [3.0, 7.0, 25.0, 4.0, 9.0];
    r.add_column("lp.x", &residues.as_slice()).unwrap();
    r.add_column("lp.y", &counts.as_slice()).unwrap();
    r.add_column("lp.x2", &[300.0, 500.0].as_slice()).unwrap();
    r.add_column("lp.y2", &[5.0, 2.0].as_slice()).unwrap();
    // The SH2 domain on a second lane.
    r.add_column("dom.lane", &[0.0, 1.0].as_slice()).unwrap();
    r.add_column("dom.start", &[81.5, 383.5].as_slice())
        .unwrap();
    r.add_column("dom.end", &[338.5, 468.5].as_slice()).unwrap();
    let built = bio::MutationLollipop::new(
        vec![
            bio::StemClass::new(
                "Missense",
                renderer::Color::from_rgb8(46, 139, 87),
                "lp.x",
                "lp.y",
            ),
            bio::StemClass::new(
                "Truncating",
                renderer::Color::from_rgb8(30, 30, 30),
                "lp.x2",
                "lp.y2",
            ),
        ],
        600.0,
    )
    .with_domains(Some(bio::DomainTrack::new(
        "dom.lane",
        "dom.start",
        "dom.end",
        vec!["Kinase".into(), "SH2".into()],
        vec![
            renderer::Color::from_rgb8(86, 132, 196),
            renderer::Color::from_rgb8(214, 120, 64),
        ],
    )))
    .with_names(vec![NamedPoint::new("R250Q", 250.0, 25.0)])
    .build(&r, 1100, 620)
    .unwrap();
    draws(&mut r, "lollipop", &built);
    round_trips("lollipop", &built);
    // The track holds every lane the host uses.
    let track = &built.0.config().subplots[0].config.left_y;
    assert!(
        track.min < -0.4 && track.max > 1.4,
        "lanes 0 and 1 in {}..{}",
        track.min,
        track.max
    );
    let at = data_px(&built.0, 250.0, 25.0);
    assert_eq!(point_index(pick(&mut r, &built, at), "class.0"), 2);

    let mz: Vec<f64> = (0..30).map(|i| 150.0 + 35.0 * f64::from(i)).collect();
    let int: Vec<f64> = (0..30).map(|i| 10.0 + f64::from((i * 37) % 90)).collect();
    r.add_column("ms.mz", &mz).unwrap();
    r.add_column("ms.int", &int).unwrap();
    let built = bio::MirrorSpectrum::new(vec![bio::StemClass::new(
        "b ions",
        renderer::Color::from_rgb8(31, 119, 180),
        "ms.mz",
        "ms.int",
    )])
    .with_library(vec![bio::StemClass::new(
        "library",
        renderer::Color::from_rgb8(90, 90, 90),
        "ms.mz",
        "ms.int",
    )])
    .build(&r, 1100, 700)
    .unwrap();
    draws(&mut r, "mirror", &built);
    round_trips("mirror", &built);
}

// ───── Sequences ────────────────────────────────────────────────────────────

#[cfg(feature = "bar")]
#[test]
fn sbs96_and_logo() {
    let mut r = renderer();
    let mut rng = Rng(5);
    let position: Vec<f32> = (0..96).map(|i| i as f32).collect();
    let value: Vec<f32> = (0..96)
        .map(|i| {
            (1.0 + 4.0 * rng.unit()
                + if (32..48).contains(&i) && i % 4 == 2 {
                    12.0
                } else {
                    0.0
                }) as f32
        })
        .collect();
    r.add_column("sbs.pos", &position).unwrap();
    r.add_column("sbs.val", &value).unwrap();
    let built = bio::Sbs96::new("sbs.pos", "sbs.val")
        .build(&r, 1300, 500)
        .unwrap();
    draws(&mut r, "sbs96", &built);
    round_trips("sbs96", &built);

    #[cfg(feature = "sequence")]
    {
        let n = 12;
        let pos: Vec<f32> = (0..n).map(|i| i as f32).collect();
        r.add_column("logo.pos", &pos).unwrap();
        for (b, base) in ['A', 'C', 'G', 'T'].into_iter().enumerate() {
            let h: Vec<f32> = (0..n)
                .map(|i| if i % 4 == b { 1.4 } else { 0.15 } as f32)
                .collect();
            r.add_column(format!("logo.{base}"), &h).unwrap();
        }
        let built = bio::SequenceLogo::new("logo.pos", bio::LogoLetter::nucleotides("logo."))
            .build(&r, 900, 360)
            .unwrap();
        draws(&mut r, "logo", &built);
        round_trips("logo", &built);
    }
}

/// Every builder's axes hold every value the host gives, also values
/// before the usual origin (screening times, a start before baseline) and
/// past a declared length: no fixed axis end cuts data (the class of the
/// lollipop lane bug Bugbot found on #950).
#[test]
fn axes_hold_values_past_the_usual_origin() {
    let mut r = renderer();
    let c = renderer::Color::from_rgb8(36, 110, 190);
    let x_of = |built: &BioChart| (built.0.config().bottom_x.min, built.0.config().bottom_x.max);
    // Kaplan-Meier: a censor mark past the last step.
    r.add_column("km.t", &[0.0, 5.0, 10.0].as_slice()).unwrap();
    r.add_column("km.s", &[1.0, 0.8, 0.6].as_slice()).unwrap();
    r.add_column("km.ct", &[14.0].as_slice()).unwrap();
    r.add_column("km.cs", &[0.6].as_slice()).unwrap();
    let km = bio::KaplanMeier::new(vec![
        bio::KaplanMeierArm::new("Arm", c, "km.t", "km.s").with_censored("km.ct", "km.cs"),
    ])
    .build(&r, 600, 400)
    .unwrap();
    assert!(x_of(&km).1 >= 14.0, "KM {:?}", x_of(&km));
    // Spider: a screening visit before baseline.
    r.add_column("sp.t", &[-4.0, 0.0, 6.0].as_slice()).unwrap();
    r.add_column("sp.c", &[5.0, 0.0, -20.0].as_slice()).unwrap();
    let spider = bio::SpiderPlot::new(vec![bio::SpiderGroup::new("All", c, "sp.t", "sp.c")])
        .build(&r, 600, 400)
        .unwrap();
    assert!(x_of(&spider).0 < -4.0, "spider {:?}", x_of(&spider));
    // Lollipop: a stem and a domain past the declared length.
    r.add_column("lo.x", &[100.0, 650.0].as_slice()).unwrap();
    r.add_column("lo.y", &[3.0, 2.0].as_slice()).unwrap();
    r.add_column("lo.lane", &[0.0].as_slice()).unwrap();
    r.add_column("lo.start", &[600.0].as_slice()).unwrap();
    r.add_column("lo.end", &[700.0].as_slice()).unwrap();
    let lollipop = bio::MutationLollipop::new(
        vec![bio::StemClass::new("Missense", c, "lo.x", "lo.y")],
        600.0,
    )
    .with_domains(Some(bio::DomainTrack::new(
        "lo.lane",
        "lo.start",
        "lo.end",
        vec!["Tail".into()],
        vec![c],
    )))
    .build(&r, 800, 500)
    .unwrap();
    assert!(x_of(&lollipop).1 >= 700.0, "lollipop {:?}", x_of(&lollipop));
    draws(&mut r, "lollipop_past_length", &lollipop);
}

/// Swimmer: a start before baseline.
#[cfg(feature = "bar")]
#[test]
fn swimmer_axis_holds_a_start_before_baseline() {
    let r = renderer();
    let mut r = r;
    r.add_column("sw.row", &[0.0, 1.0].as_slice()).unwrap();
    r.add_column("sw.start", &[-3.0, 0.0].as_slice()).unwrap();
    r.add_column("sw.end", &[5.0, 8.0].as_slice()).unwrap();
    let built = bio::SwimmerPlot::new(
        vec!["P1".into(), "P2".into()],
        "sw.row",
        "sw.start",
        "sw.end",
    )
    .build(&r, 600, 400)
    .unwrap();
    assert!(
        built.0.config().bottom_x.min < -3.0,
        "{}",
        built.0.config().bottom_x.min
    );
}
