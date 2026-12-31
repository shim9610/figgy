//! The cell, phylogeny and network builders of `bio` (#946 batch 2-c):
//! fluorescence image, spatial omics, trajectory, pseudotime trends,
//! phylogeny with tracks and pathway network.
#![cfg(all(
    feature = "bio",
    feature = "field",
    feature = "polygon",
    feature = "hierarchy",
    feature = "network"
))]

use test_gpu::BlockOn as _;
#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::shared_device;

use renderer::bio::{self, BioChart};
use renderer::layout::Rect;
use renderer::{
    Chart, Color, ExportOptions, ExportSource, PickedData, RasterImage, Renderer, RendererDevice,
    encode_png,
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

fn draws(r: &mut Renderer, name: &str, built: &BioChart) {
    let (chart, series) = built;
    let mut size_1x = (0, 0);
    for scale in [1.0f32, 2.0] {
        let img: RasterImage = r
            .export_rgba(
                ExportSource::chart(chart, series),
                ExportOptions::document(scale).with_clear(Color::WHITE),
            )
            .block_on()
            .unwrap_or_else(|e| panic!("{name} {scale}x: {e}"));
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

fn round_trips(name: &str, built: &BioChart) {
    let (chart, series) = built;
    let first = serde_json::to_string(chart.config()).expect("config json");
    let read: renderer::Config = serde_json::from_str(&first).expect("config read");
    let saved = serde_json::to_string(&read).expect("config saved");
    let back: renderer::Config = serde_json::from_str(&saved).expect("config back");
    assert_eq!(
        serde_json::to_string(&back).unwrap(),
        saved,
        "{name} config"
    );
    let text = serde_json::to_string(series).expect("series json");
    let back: Vec<renderer::SeriesConfig> = serde_json::from_str(&text).expect("series back");
    assert_eq!(&back, series, "{name} series");
}

/// `built` registers and draws at 320 x 240.
fn small(r: &mut Renderer, name: &str, built: BioChart) {
    let id = r
        .register_chart(built.0.config().clone(), built.1.clone())
        .unwrap_or_else(|e| panic!("{name} at 320 x 240: {e}"));
    r.chart_mut(id).unwrap().remove().unwrap();
    draws(r, &format!("{name}_small"), &built);
}

/// The 1x pixel of data `(x, y)` in the plot of `config`.
fn px(config: &renderer::Config, x: f64, y: f64) -> (f32, f32) {
    let da = config.data_area().expect("data area");
    let tx = match &config.bottom_x.categories {
        // Category k sits in the middle of the k-th of n equal slots.
        Some(categories) => (x + 0.5) / categories.len() as f64,
        None => (x - config.bottom_x.min) / (config.bottom_x.max - config.bottom_x.min),
    };
    let mut ty = (y - config.left_y.min) / (config.left_y.max - config.left_y.min);
    if config.left_y.inverted {
        ty = 1.0 - ty;
    }
    (
        (da.x as f64 + tx * da.width as f64) as f32,
        ((da.y + da.height) as f64 - ty * da.height as f64) as f32,
    )
}

fn pick(r: &mut Renderer, built: &BioChart, at: (f32, f32)) -> Option<PickedData> {
    let (chart, series) = built;
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .expect("register");
    let document = chart.config().document_area();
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
            2.0,
        ))
        .unwrap()
        .resolve()
        .block_on()
        .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    hit
}

/// A 0..1 hash of `(i, j, k)`.
fn noise(i: usize, j: usize, k: usize) -> f64 {
    let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (k as u64).wrapping_add(0xD1B5);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x as f64 / u64::MAX as f64
}

/// `n` by `n` pixels at 0.25 µm, three channels: blobs, rings and spots.
fn register_channels(r: &mut Renderer, n: usize) -> [renderer::data_config::MatrixRef; 3] {
    let centres: Vec<f64> = (0..n).map(|k| (k as f64 + 0.5) * 0.25).collect();
    r.add_column("fl.x", &centres).unwrap();
    r.add_column("fl.y", &centres).unwrap();
    let mut ids: [Vec<String>; 3] = Default::default();
    let cell = n as f64 / 4.0;
    for i in 0..n {
        let mut cols: [Vec<f32>; 3] = Default::default();
        for j in 0..n {
            let (u, v) = (
                (i as f64 % cell) / cell - 0.5,
                (j as f64 % cell) / cell - 0.5,
            );
            let d = (u * u + v * v).sqrt();
            cols[0].push((100.0 + 2000.0 * (-(d / 0.18).powi(2)).exp()) as f32);
            cols[1].push((70.0 + 1200.0 * (-((d - 0.38) / 0.04).powi(2)).exp()) as f32);
            cols[2].push((90.0 + if noise(i, j, 2) > 0.995 { 2500.0 } else { 0.0 }) as f32);
        }
        for (k, col) in cols.iter().enumerate() {
            let id = format!("fl.{k}.{i}");
            r.add_column(id.clone(), col).unwrap();
            ids[k].push(id);
        }
    }
    ids.map(renderer::data_config::MatrixRef::columns_are_x)
}

fn channels(matrices: [renderer::data_config::MatrixRef; 3]) -> Vec<renderer::ImageChannel> {
    let [dna, membrane, probe] = matrices;
    vec![
        renderer::ImageChannel::new(dna, Color::from_rgb8(40, 90, 255), [150.0, 2000.0])
            .with_name("DNA"),
        renderer::ImageChannel::new(membrane, Color::from_rgb8(40, 230, 60), [90.0, 1200.0])
            .with_name("Membrane"),
        renderer::ImageChannel::new(probe, Color::from_rgb8(255, 40, 220), [200.0, 2400.0])
            .with_name("Probe"),
    ]
}

/// A fluorescence image: rows run down, the legend names the channels,
/// a pick answers the pixel.
#[test]
fn fluorescence_image_adds_the_hosts_channels() {
    let mut r = renderer();
    let matrices = register_channels(&mut r, 96);
    let builder = bio::FluorescenceImage::new("fl.x", "fl.y", channels(matrices))
        .with_title("Cultured cells, three channels");
    let built = builder.build(&r, 760, 700).unwrap();
    draws(&mut r, "fluorescence", &built);
    round_trips("fluorescence", &built);
    let tiny = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "fluorescence", tiny);
    let config = built.0.config();
    assert!(config.left_y.inverted);
    assert_eq!((config.bottom_x.min, config.bottom_x.max), (0.0, 24.0));
    // Interpolated shading blends between pixel centres: cell (i, j)
    // spans centre i to centre i + 1, so pick between two centres.
    match pick(
        &mut r,
        &built,
        px(config, 10.5 * 0.25 + 0.125, 70.5 * 0.25 + 0.125),
    ) {
        Some(PickedData::MatrixCell {
            x_index, y_index, ..
        }) => assert_eq!((x_index, y_index), (10, 70)),
        other => panic!("expected pixel (10, 70), got {other:?}"),
    }
}

/// A 10 by 8 grid of square cells with a cluster each, transcripts in
/// them by gene, and an RGB tissue image under them.
fn register_section(r: &mut Renderer, cols: usize, rows: usize, per_cell: usize) {
    use renderer::RaggedSource;
    let (mut vx, mut vy, mut offsets, mut cluster) = (vec![], vec![], vec![0u32], vec![]);
    let (mut tx, mut ty, mut gene) = (vec![], vec![], vec![]);
    for c in 0..cols {
        for row in 0..rows {
            let (x, y) = (c as f32 * 20.0, row as f32 * 20.0);
            for (px, py) in [
                (x + 1.0, y + 1.0),
                (x + 19.0, y + 1.0),
                (x + 19.0, y + 19.0),
                (x + 1.0, y + 19.0),
            ] {
                vx.push(px);
                vy.push(py);
            }
            offsets.push(vx.len() as u32);
            cluster.push(((c / 3 + row / 3) % 4) as f32);
            for k in 0..per_cell {
                tx.push(x + 2.0 + 16.0 * noise(c, row, 2 * k) as f32);
                ty.push(y + 2.0 + 16.0 * noise(c, row, 2 * k + 1) as f32);
                gene.push((k % 3) as f32);
            }
        }
    }
    r.upsert_ragged(
        "cell.x",
        &RaggedSource {
            values: &vx,
            offsets: &offsets,
        },
    )
    .unwrap();
    r.add_column("cell.y", &vy).unwrap();
    r.add_column("cell.cluster", &cluster).unwrap();
    r.add_column("tx.x", &tx).unwrap();
    r.add_column("tx.y", &ty).unwrap();
    r.add_column("tx.gene", &gene).unwrap();
    // The image: 2 µm pixels over the section, pink to purple.
    let (w, h) = (cols * 10, rows * 10);
    r.add_column(
        "he.x",
        &(0..w).map(|i| i as f64 * 2.0 + 1.0).collect::<Vec<_>>(),
    )
    .unwrap();
    r.add_column(
        "he.y",
        &(0..h).map(|j| j as f64 * 2.0 + 1.0).collect::<Vec<_>>(),
    )
    .unwrap();
    let mut ids: [Vec<String>; 3] = Default::default();
    for i in 0..w {
        for (k, base) in [(0usize, 0.85f32), (1, 0.6), (2, 0.8)] {
            let col: Vec<f32> = (0..h)
                .map(|j| base - 0.25 * noise(i, j, k + 7) as f32)
                .collect();
            let id = format!("he.{k}.{i}");
            r.add_column(id.clone(), &col).unwrap();
            ids[k].push(id);
        }
    }
    let [red, green, blue] = ids.map(renderer::data_config::MatrixRef::columns_are_x);
    let _ = (&red, &green, &blue);
    IMAGE.with(|cell| {
        *cell.borrow_mut() = Some(bio::RgbImage {
            x: "he.x".into(),
            y: "he.y".into(),
            red,
            green,
            blue,
        })
    });
}

thread_local! {
    static IMAGE: std::cell::RefCell<Option<bio::RgbImage>> = const { std::cell::RefCell::new(None) };
}

fn clusters() -> Vec<bio::Class> {
    [(228, 26, 28), (55, 126, 184), (77, 175, 74), (152, 78, 163)]
        .iter()
        .enumerate()
        .map(|(k, &(r, g, b))| bio::Class::new(format!("Type {k}"), Color::from_rgb8(r, g, b)))
        .collect()
}

fn genes() -> Vec<bio::Class> {
    vec![
        bio::Class::new("EPCAM", Color::from_rgb8(255, 200, 0)),
        bio::Class::new("PTPRC", Color::from_rgb8(0, 200, 255)),
        bio::Class::new("COL1A1", Color::from_rgb8(255, 0, 140)),
    ]
}

/// A spatial omics section and a window of it; a pick answers a cell.
#[test]
fn spatial_omics_draws_cells_and_transcripts() {
    let mut r = renderer();
    register_section(&mut r, 10, 8, 20);
    let image = IMAGE.with(|cell| cell.borrow().clone());
    let cells = bio::ClassPolygons::new("cell.x", "cell.y", "cell.cluster", clusters());
    let section = bio::SpatialOmics::new()
        .with_image(image)
        .with_cells(Some(cells.clone()), Some(0.6))
        .with_title("80 cells by type");
    let built = section.build(&r, 900, 720).unwrap();
    draws(&mut r, "spatial", &built);
    round_trips("spatial", &built);
    let tiny = section.build(&r, 320, 240).unwrap();
    small(&mut r, "spatial", tiny);
    // Cell (2, 3) is polygon 2 * 8 + 3.
    let config = built.0.config();
    match pick(
        &mut r,
        &built,
        px(config, 2.0 * 20.0 + 10.0, 3.0 * 20.0 + 10.0),
    ) {
        Some(PickedData::Polygon {
            series_id,
            polygon_index,
            ..
        }) => assert_eq!((series_id.as_str(), polygon_index), ("cells", 19)),
        other => panic!("expected cell 19, got {other:?}"),
    }
    let window = bio::SpatialOmics::new()
        .with_cells(Some(cells), Some(0.0))
        .with_transcripts(Some(bio::ClassPoints {
            x: "tx.x".into(),
            y: "tx.y".into(),
            class: "tx.gene".into(),
            classes: genes(),
        }))
        .with_window(Some(((40.0, 120.0), (40.0, 100.0))))
        .with_title("Transcripts in a window");
    let built = window.build(&r, 900, 700).unwrap();
    assert_eq!(built.0.config().bottom_x.min, 40.0);
    draws(&mut r, "spatial_window", &built);
    round_trips("spatial_window", &built);
}

/// Two branches from a trunk: each cell's embedding and pseudotime, the
/// curves (a NaN row between them).
fn register_trajectory(r: &mut Renderer, cells: usize) {
    let curve = |t: f64, branch: usize| -> (f64, f64) {
        if t < 0.4 {
            (-8.0 + 20.0 * t, -2.0 + 5.0 * t)
        } else {
            let s = t - 0.4;
            let sign = if branch == 0 { 1.0 } else { -1.0 };
            (8.0 * s / 0.6, 0.0 + sign * 14.0 * s)
        }
    };
    let (mut x, mut y, mut time) = (vec![], vec![], vec![]);
    for k in 0..cells {
        let t = noise(k, 0, 1);
        let (cx, cy) = curve(t, k % 2);
        x.push((cx + 1.2 * (noise(k, 1, 2) - 0.5) * 2.0) as f32);
        y.push((cy + 1.2 * (noise(k, 2, 3) - 0.5) * 2.0) as f32);
        time.push(t as f32);
    }
    r.add_column("cell.ux", &x).unwrap();
    r.add_column("cell.uy", &y).unwrap();
    r.add_column("cell.time", &time).unwrap();
    let (mut px, mut py) = (vec![], vec![]);
    for branch in 0..2 {
        for s in 0..=40 {
            let (cx, cy) = curve(s as f64 / 40.0, branch);
            px.push(cx);
            py.push(cy);
        }
        px.push(f64::NAN);
        py.push(f64::NAN);
    }
    r.add_column("path.x", &px).unwrap();
    r.add_column("path.y", &py).unwrap();
    // Trends of three genes over a 50-point grid, and every cell's value.
    let grid: Vec<f64> = (0..50).map(|k| k as f64 / 49.0).collect();
    r.add_column("trend.t", &grid).unwrap();
    for g in 0..3 {
        let f = |t: f64| match g {
            0 => 3.0 * (1.0 - t),
            1 => 3.0 / (1.0 + (-(t - 0.6) * 14.0).exp()),
            _ => 2.5 * (-((t - 0.45) / 0.15).powi(2)).exp(),
        };
        r.add_column(
            format!("trend.{g}"),
            &grid.iter().map(|&t| f(t)).collect::<Vec<_>>(),
        )
        .unwrap();
        r.add_column(
            format!("expr.{g}"),
            &time
                .iter()
                .enumerate()
                .map(|(k, &t)| (f(t as f64) + 0.8 * (noise(k, g + 5, 9) - 0.5)).max(0.0) as f32)
                .collect::<Vec<_>>(),
        )
        .unwrap();
    }
}

/// A trajectory with arrows and named nodes; then gene trends.
#[test]
fn trajectory_and_trends_draw() {
    let mut r = renderer();
    register_trajectory(&mut r, 6000);
    let traj = bio::Trajectory::new("cell.ux", "cell.uy", "cell.time")
        .with_curves(
            Some(("path.x".into(), "path.y".into())),
            vec![bio::Arrowhead {
                // Along the upper branch, a third of the way out.
                from: (0.2 * 8.0 / 0.6, 0.2 * 14.0),
                to: (0.3 * 8.0 / 0.6, 0.3 * 14.0),
            }],
        )
        .with_nodes(vec![
            bio::NamedPoint::new("Progenitors", -8.0, -2.0),
            bio::NamedPoint::new("Branch point", 0.0, 0.0),
            bio::NamedPoint::new("Fate A", 8.0, 8.4),
            bio::NamedPoint::new("Fate B", 8.0, -8.4),
        ])
        .with_title("Differentiation trajectory");
    let built = traj.build(&r, 900, 780).unwrap();
    draws(&mut r, "trajectory", &built);
    round_trips("trajectory", &built);
    let tiny = traj.build(&r, 320, 240).unwrap();
    small(&mut r, "trajectory", tiny);
    let colors = [(200, 60, 45), (36, 110, 190), (40, 150, 80)];
    let genes: Vec<bio::GeneTrend> = (0..3)
        .map(|g| {
            let (r8, g8, b8) = colors[g];
            bio::GeneTrend::new(
                ["SOX2", "GATA1", "MPO"][g],
                Color::from_rgb8(r8, g8, b8),
                "trend.t",
                format!("trend.{g}"),
            )
            .with_cells("cell.time", format!("expr.{g}"))
        })
        .collect();
    let trends = bio::PseudotimeTrends::new(genes)
        .with_branches(vec![bio::NamedPoint::new("Branch point", 0.4, 3.4)])
        .with_title("Gene expression along pseudotime");
    let built = trends.build(&r, 900, 560).unwrap();
    draws(&mut r, "pseudotime", &built);
    round_trips("pseudotime", &built);
    let tiny = trends.build(&r, 320, 240).unwrap();
    small(&mut r, "pseudotime", tiny);
}

/// A balanced binary tree of `tips` tips (a power of two), in pre-order:
/// its parent column, each node's depth in days and a class per node.
fn register_tree(r: &mut Renderer, tips: usize) {
    fn grow(parent: &mut Vec<u32>, depth: &mut Vec<f64>, up: u32, at: f64, leaves: usize) {
        let me = parent.len() as u32;
        parent.push(up);
        depth.push(at);
        if leaves > 1 {
            let step = 1.0 + (me % 5) as f64 * 0.6;
            grow(parent, depth, me, at + step, leaves / 2);
            grow(parent, depth, me, at + step * 1.3, leaves / 2);
        }
    }
    let (mut parent, mut depth) = (vec![], vec![]);
    grow(&mut parent, &mut depth, renderer::TREE_ROOT, 0.0, tips);
    r.upsert_tree("tree", &renderer::TreeSource { parent: &parent })
        .unwrap();
    r.add_column("tree.depth", &depth).unwrap();
    let class: Vec<f32> = (0..parent.len()).map(|v| ((v * 3) % 4) as f32).collect();
    r.add_column("tree.class", &class).unwrap();
    r.add_column(
        "tip.class",
        &(0..tips).map(|t| ((t / 4) % 4) as f32).collect::<Vec<_>>(),
    )
    .unwrap();
    r.add_column("tip.slot", &(0..tips).map(|t| t as f64).collect::<Vec<_>>())
        .unwrap();
    r.add_column(
        "tip.count",
        &(0..tips).map(|t| (t * 7 % 23) as f64).collect::<Vec<_>>(),
    )
    .unwrap();
}

fn phylogeny(tips: usize) -> bio::Phylogeny {
    bio::Phylogeny::new(
        "tree",
        "tree.depth",
        (0..tips).map(|t| format!("tip {t}")).collect(),
    )
    .with_classes(
        Some("tree.class".into()),
        Some("tip.class".into()),
        clusters(),
    )
    .with_bars(Some(bio::TipBars {
        slot: "tip.slot".into(),
        value: "tip.count".into(),
        title: "Mutations".into(),
    }))
    .with_titles(format!("Phylogeny of {tips} genomes"), "Distance")
}

/// A phylogeny with a class strip and bars beside the tips, and the same
/// tree circular.
#[test]
fn phylogeny_lines_tracks_up_with_tips() {
    let mut r = renderer();
    register_tree(&mut r, 32);
    let builder = phylogeny(32);
    let built = builder.build(&r, 1000, 820).unwrap();
    draws(&mut r, "phylogeny", &built);
    round_trips("phylogeny", &built);
    assert_eq!(built.0.config().subplots.len(), 2, "strip and bars");
    let tiny = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "phylogeny", tiny);
    let circular = builder.clone().with_circular(true);
    let built = circular.build(&r, 820, 820).unwrap();
    draws(&mut r, "phylogeny_circular", &built);
    round_trips("phylogeny_circular", &built);
    let tiny = circular.build(&r, 320, 240).unwrap();
    small(&mut r, "phylogeny_circular", tiny);
    // Circular, with tip classes only: no strip, so no legend.
    let circular = bio::Phylogeny::new(
        "tree",
        "tree.depth",
        (0..32).map(|t| format!("tip {t}")).collect(),
    )
    .with_classes(None, Some("tip.class".into()), clusters())
    .with_circular(true)
    .build(&r, 600, 600)
    .unwrap();
    assert!(
        !circular.0.config().legend.visible,
        "no swatches for a strip it does not draw"
    );
}

/// A ring of 24 nodes with three kinds of edges; a pick answers a node.
#[test]
fn pathway_network_draws_nodes_and_edges() {
    let mut r = renderer();
    let n = 24usize;
    let x: Vec<f64> = (0..n)
        .map(|k| (k as f64 / n as f64 * std::f64::consts::TAU).cos() * 5.0)
        .collect();
    let y: Vec<f64> = (0..n)
        .map(|k| (k as f64 / n as f64 * std::f64::consts::TAU).sin() * 5.0)
        .collect();
    r.add_column("node.x", &x).unwrap();
    r.add_column("node.y", &y).unwrap();
    r.add_column(
        "node.fold",
        &(0..n)
            .map(|k| (k as f64 * 0.7).sin() * 2.0)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    r.add_column(
        "node.degree",
        &(0..n).map(|k| (k % 5 + 1) as f64).collect::<Vec<_>>(),
    )
    .unwrap();
    for (id, step) in [("act", 1u32), ("inh", 5), ("bind", 9)] {
        let source: Vec<u32> = (0..n as u32).step_by(2).collect();
        let target: Vec<u32> = source.iter().map(|s| (s + step) % n as u32).collect();
        r.add_column(format!("{id}.s"), &source).unwrap();
        r.add_column(format!("{id}.t"), &target).unwrap();
    }
    let builder = bio::PathwayNetwork::new(
        "node.x",
        "node.y",
        vec![
            bio::EdgeGroup::new("binds", "bind.s", "bind.t", renderer::EdgeHead::None)
                .with_style(Color::from_rgb8(150, 150, 158), 1.4),
            bio::EdgeGroup::new("activates", "act.s", "act.t", renderer::EdgeHead::Arrow),
            bio::EdgeGroup::new("inhibits", "inh.s", "inh.t", renderer::EdgeHead::Bar)
                .with_style(Color::from_rgb8(200, 40, 40), 1.6),
        ],
    )
    .with_color(Some("node.fold".into()), "log2 fold change")
    .with_size(Some("node.degree".into()))
    .with_names(
        (0..n)
            .map(|k| bio::NamedPoint::new(format!("P{k}"), x[k], y[k]))
            .collect(),
    )
    .with_title("A small signalling network");
    let built = builder.build(&r, 900, 760).unwrap();
    draws(&mut r, "network", &built);
    round_trips("network", &built);
    let tiny = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "network", tiny);
    let config = built.0.config();
    let bar = config.colorbar.as_ref().unwrap();
    let majors = renderer::tick::major_ticks(&bar.axis).count();
    assert!(
        (3..=7).contains(&majors),
        "{majors} majors on the network's bar"
    );
    match pick(&mut r, &built, px(config, x[6], y[6])) {
        Some(PickedData::Point {
            series_id,
            point_index,
            ..
        }) => assert_eq!((series_id.as_str(), point_index), ("nodes", 6)),
        other => panic!("expected node 6, got {other:?}"),
    }
}

/// No count limits: a 1,024 x 1,024 image, 20,000 cells with 400,000
/// transcripts, 200,000 trajectory cells, a 4,096-tip tree and a network
/// of 20,000 nodes and 200,000 edges draw.
#[test]
fn large_cell_charts_build_and_draw() {
    let mut r = renderer();
    let matrices = register_channels(&mut r, 1024);
    let built = bio::FluorescenceImage::new("fl.x", "fl.y", channels(matrices))
        .build(&r, 800, 760)
        .unwrap();
    draws(&mut r, "fluorescence_large", &built);
    register_section(&mut r, 200, 100, 20);
    let built = bio::SpatialOmics::new()
        .with_cells(
            Some(bio::ClassPolygons::new(
                "cell.x",
                "cell.y",
                "cell.cluster",
                clusters(),
            )),
            Some(0.8),
        )
        .with_transcripts(Some(bio::ClassPoints {
            x: "tx.x".into(),
            y: "tx.y".into(),
            class: "tx.gene".into(),
            classes: genes(),
        }))
        .build(&r, 1000, 600)
        .unwrap();
    draws(&mut r, "spatial_large", &built);
    register_trajectory(&mut r, 200_000);
    let built = bio::Trajectory::new("cell.ux", "cell.uy", "cell.time")
        .build(&r, 800, 700)
        .unwrap();
    draws(&mut r, "trajectory_large", &built);
    register_tree(&mut r, 4096);
    let built = phylogeny(4096).build(&r, 1000, 1200).unwrap();
    draws(&mut r, "phylogeny_large", &built);
    let n = 20_000usize;
    let x: Vec<f32> = (0..n).map(|k| (noise(k, 0, 0) * 100.0) as f32).collect();
    let y: Vec<f32> = (0..n).map(|k| (noise(k, 1, 0) * 100.0) as f32).collect();
    r.add_column("big.x", &x).unwrap();
    r.add_column("big.y", &y).unwrap();
    let source: Vec<f32> = (0..200_000).map(|e| (e % n) as f32).collect();
    let target: Vec<f32> = (0..200_000).map(|e| ((e * 7919 + 13) % n) as f32).collect();
    r.add_column("big.s", &source).unwrap();
    r.add_column("big.t", &target).unwrap();
    let built = bio::PathwayNetwork::new(
        "big.x",
        "big.y",
        vec![
            bio::EdgeGroup::new("links", "big.s", "big.t", renderer::EdgeHead::None)
                .with_style(Color::from_rgba8(60, 70, 90, 10), 0.6),
        ],
    )
    .build(&r, 1000, 900)
    .unwrap();
    draws(&mut r, "network_large", &built);
}
