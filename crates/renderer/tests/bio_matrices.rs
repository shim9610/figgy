//! The tile matrix builders of `bio` (#946 batch 2): oncoprint, UpSet, dot
//! plot, clustered heat map and sequence alignment, end to end through the
//! public API. Each builds over registered columns, draws at 1x and 2x,
//! answers a pick at a known cell placed by the host's order and
//! round-trips its document as JSON; a missing column is refused.
#![cfg(all(feature = "bio", feature = "tile_matrix", feature = "tracks"))]

use test_gpu::BlockOn as _;
#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::shared_device;

use renderer::bio::{self, BioChart, MarginBars};
use renderer::layout::Rect;
use renderer::{
    Chart, ExportOptions, ExportSource, FiggyError, PickedData, RasterImage, Renderer,
    RendererDevice, encode_png,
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

/// Exports `built` at 1x and 2x as a document, checks the sizes and that
/// each image holds ink, and writes the PNGs for a look.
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

/// Once saved, the document re-serializes unchanged, and the series read
/// back equal.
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

/// The 1x pixel at the middle of the cell in x slot `sx` and y slot `sy`
/// of the main panel: slot k spans k ± 0.5 on both axes.
fn cell_px(chart: &Chart, sx: usize, sy: usize) -> (f32, f32) {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let span = |axis: &renderer::config::AxisOptions| match axis.categories.as_ref() {
        Some(categories) => (-0.5, categories.len() as f64 - 0.5),
        None => (axis.min, axis.max),
    };
    let (x0, x1) = span(&cfg.bottom_x);
    let (y0, y1) = span(&cfg.left_y);
    let tx = (sx as f64 - x0) / (x1 - x0);
    let ty = (sy as f64 - y0) / (y1 - y0);
    (
        (da.x as f64 + tx * da.width as f64) as f32,
        ((da.y + da.height) as f64 - ty * da.height as f64) as f32,
    )
}

/// Registers `built`, shows it once and picks at pixel `at`.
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

/// The pixels of `built` at 1x that are not grey or white.
fn coloured(r: &mut Renderer, built: &BioChart) -> usize {
    let img = r
        .export_rgba(
            ExportSource::chart(&built.0, &built.1),
            ExportOptions::document(1.0).with_clear(renderer::Color::WHITE),
        )
        .block_on()
        .unwrap();
    img.rgba
        .chunks_exact(4)
        .filter(|p| p[..3].iter().max().unwrap() - p[..3].iter().min().unwrap() > 20)
        .count()
}

/// `built` at the size of a small canvas (320 x 240) registers (every
/// panel keeps a plot) and draws.
fn small(r: &mut Renderer, name: &str, built: BioChart) {
    let id = r
        .register_chart(built.0.config().clone(), built.1.clone())
        .unwrap_or_else(|e| panic!("{name} at 320 x 240: {e}"));
    r.chart_mut(id).unwrap().remove().unwrap();
    draws(r, &format!("{name}_small"), &built);
}

fn names(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{}", i + 1)).collect()
}

fn slot_of(order: &[u32], index: u32) -> usize {
    order.iter().position(|&i| i == index).expect("in order")
}

/// An oncoprint of 6 genes by 20 samples, both axes sorted by the host:
/// the cell of a known alteration is where the orders put it, and its pick
/// is that entry.
#[test]
fn oncoprint_places_alterations_by_the_hosts_orders() {
    let mut r = renderer();
    let (genes, samples) = (6u32, 20u32);
    let (mut sample, mut gene, mut code) = (vec![], vec![], vec![]);
    for s in 0..samples {
        for g in 0..genes {
            if (s * 7 + g * 3) % 5 < 2 {
                sample.push(s);
                gene.push(g);
                code.push((s + g) % 5);
            }
        }
    }
    let altered: Vec<f32> = (0..samples)
        .map(|s| sample.iter().filter(|&&x| x == s).count() as f32)
        .collect();
    let percent: Vec<f32> = (0..genes)
        .map(|g| gene.iter().filter(|&&x| x == g).count() as f32 * 100.0 / samples as f32)
        .collect();
    r.add_column("onco.sample", &sample).unwrap();
    r.add_column("onco.gene", &gene).unwrap();
    r.add_column("onco.code", &code).unwrap();
    r.add_column(
        "onco.sample.index",
        &(0..samples).map(|s| s as f32).collect::<Vec<_>>(),
    )
    .unwrap();
    r.add_column("onco.sample.count", &altered).unwrap();
    r.add_column(
        "onco.gene.index",
        &(0..genes).map(|g| g as f32).collect::<Vec<_>>(),
    )
    .unwrap();
    r.add_column("onco.gene.percent", &percent).unwrap();
    let sample_order: Vec<u32> = (0..samples).rev().collect();
    let gene_order: Vec<u32> = vec![3, 0, 5, 1, 4, 2];
    let builder = bio::Oncoprint::new(
        "onco.sample",
        "onco.gene",
        "onco.code",
        names("S", samples as usize),
        names("Gene ", genes as usize),
    )
    .with_orders(Some(sample_order.clone()), Some(gene_order.clone()))
    .with_bars(
        Some(MarginBars::new("onco.sample.index", "onco.sample.count")),
        Some(MarginBars::new("onco.gene.index", "onco.gene.percent").with_title("Altered (%)")),
    );
    let built = builder.build(&r, 1000, 480).unwrap();
    draws(&mut r, "oncoprint", &built);
    let compact = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "oncoprint", compact);
    round_trips("oncoprint", &built);
    // An amplification (code 0, the whole cell) at a known sample and gene.
    let i = code.iter().position(|&c| c == 0).expect("an amplification");
    let at = cell_px(
        &built.0,
        slot_of(&sample_order, sample[i]),
        slot_of(&gene_order, gene[i]),
    );
    assert_eq!(point_index(pick(&mut r, &built, at), "alterations"), i);
    // A track's value axis holds the largest count.
    let top = &built.0.config().subplots[0].config.left_y;
    let most = altered.iter().copied().fold(0.0f32, f32::max) as f64;
    assert!(top.max >= most, "sample bars 0..{} hold {most}", top.max);
    // A missing column is refused.
    let missing = bio::Oncoprint::new("onco.sample", "nope", "onco.code", vec![], vec![]);
    assert!(matches!(
        missing.build(&r, 400, 300),
        Err(FiggyError::UnknownColumn { .. })
    ));
}

/// An UpSet plot of 3 sets and 6 intersections: the bars hold the largest
/// intersection, and a pick of a bar answers its intersection.
#[test]
fn upset_draws_sizes_over_the_membership() {
    let mut r = renderer();
    let bits = [0b001u32, 0b010, 0b011, 0b100, 0b111, 0b101];
    let sizes = [300.0f32, 220.0, 120.0, 90.0, 40.0, 25.0];
    let n = bits.len();
    r.add_column("up.position", &(0..n).map(|i| i as f32).collect::<Vec<_>>())
        .unwrap();
    r.add_column("up.size", &sizes.to_vec()).unwrap();
    let (mut column, mut set, mut member, mut lx, mut ly) =
        (vec![], vec![], vec![], vec![], vec![]);
    for (i, &b) in bits.iter().enumerate() {
        for k in 0..3u32 {
            column.push(i as u32);
            set.push(k);
            member.push(b >> k & 1);
        }
        let (low, high) = (b.trailing_zeros(), 31 - b.leading_zeros());
        if high > low {
            lx.extend([i as f32, i as f32, f32::NAN]);
            ly.extend([low as f32, high as f32, f32::NAN]);
        }
    }
    r.add_column("up.column", &column).unwrap();
    r.add_column("up.set", &set).unwrap();
    r.add_column("up.member", &member).unwrap();
    r.add_column("up.link.x", &lx).unwrap();
    r.add_column("up.link.y", &ly).unwrap();
    let set_sizes: Vec<f32> = (0..3)
        .map(|k| {
            bits.iter()
                .zip(sizes)
                .filter(|(b, _)| *b >> k & 1 == 1)
                .map(|(_, s)| s)
                .sum()
        })
        .collect();
    r.add_column("up.set.size", &set_sizes).unwrap();
    r.add_column("up.set.row", &vec![0.0f32, 1.0, 2.0]).unwrap();
    let built = bio::UpSet::new(
        "up.position",
        "up.size",
        "up.column",
        "up.set",
        "up.member",
        vec!["Liver".into(), "Kidney".into(), "Heart".into()],
    )
    .with_connectors("up.link.x", "up.link.y")
    .with_set_sizes(Some(
        MarginBars::new("up.set.row", "up.set.size").with_title("Set size"),
    ))
    .build(&r, 900, 600)
    .unwrap();
    draws(&mut r, "upset", &built);
    let compact = bio::UpSet::new(
        "up.position",
        "up.size",
        "up.column",
        "up.set",
        "up.member",
        vec!["Liver".into(), "Kidney".into(), "Heart".into()],
    )
    .with_set_sizes(Some(MarginBars::new("up.set.row", "up.set.size")));
    let built_small = compact.build(&r, 320, 240).unwrap();
    small(&mut r, "upset", built_small);
    round_trips("upset", &built);
    let y = &built.0.config().left_y;
    assert!(
        y.min <= 0.0 && y.max >= 300.0,
        "bars 0..300 in {}..{}",
        y.min,
        y.max
    );
    // The second bar, halfway up.
    let cfg = built.0.config();
    let da = cfg.data_area().unwrap();
    let x = da.x as f32 + da.width as f32 * (1.5 / n as f32);
    let y = (da.y + da.height) as f32 - da.height as f32 * (110.0 / y.max as f32);
    match pick(&mut r, &built, (x, y)) {
        Some(PickedData::HistogramBin {
            series_id,
            bin_index,
            ..
        }) => assert_eq!((series_id.as_str(), bin_index), ("intersections", 1)),
        Some(PickedData::Point {
            series_id,
            point_index,
            ..
        }) => assert_eq!((series_id.as_str(), point_index), ("intersections", 1)),
        other => panic!("expected intersection 1, got {other:?}"),
    }
}

/// A dot plot with a size key: the colour bar spans the host's means, and
/// a pick of a dot answers its entry.
#[test]
fn dot_plot_maps_the_hosts_fractions_and_means() {
    let mut r = renderer();
    let (genes, groups) = (5u32, 4u32);
    let (mut gene, mut group, mut fraction, mut mean) = (vec![], vec![], vec![], vec![]);
    for g in 0..genes {
        for c in 0..groups {
            gene.push(g);
            group.push(c);
            fraction.push(if g % groups == c { 0.95f32 } else { 0.2 });
            mean.push((g + c) as f32 * 0.4);
        }
    }
    r.add_column("dot.gene", &gene).unwrap();
    r.add_column("dot.group", &group).unwrap();
    r.add_column("dot.fraction", &fraction).unwrap();
    r.add_column("dot.mean", &mean).unwrap();
    r.add_column("key.column", &vec![0u32, 1, 2, 3]).unwrap();
    r.add_column("key.row", &vec![0u32; 4]).unwrap();
    r.add_column("key.fraction", &vec![0.25f32, 0.5, 0.75, 1.0])
        .unwrap();
    let builder = bio::DotPlot::new(
        "dot.gene",
        "dot.group",
        "dot.fraction",
        "dot.mean",
        names("Marker ", genes as usize),
        names("Type ", groups as usize),
    )
    .with_key(Some(bio::SizeKey {
        column: "key.column".into(),
        row: "key.row".into(),
        fraction: "key.fraction".into(),
        labels: ["25%", "50%", "75%", "100%"].map(String::from).to_vec(),
    }));
    let built = builder.build(&r, 820, 560).unwrap();
    draws(&mut r, "dotplot", &built);
    let compact = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "dotplot", compact);
    round_trips("dotplot", &built);
    let bar = built.0.config().colorbar.as_ref().unwrap();
    assert_eq!((bar.axis.min, bar.axis.max), (0.0, 2.8f32 as f64));
    // A handful of majors on the bar, not the default 0.2 step over the
    // whole range (blind test 0.20).
    let majors = renderer::tick::major_ticks(&bar.axis).count();
    assert!(
        (3..=7).contains(&majors),
        "{majors} majors on the dot plot's bar"
    );
    // Gene 2 in group 2 is a large dot: entry 2 * groups + 2.
    let at = cell_px(&built.0, 2, 2);
    assert_eq!(
        point_index(pick(&mut r, &built, at), "expression"),
        (2 * groups + 2) as usize
    );
}

/// A clustered heat map of 4 genes by 6 samples with both trees and a
/// strip: each axis' order is its tree's leaves, and a pick of a cell
/// answers its row-major entry.
#[cfg(feature = "hierarchy")]
#[test]
fn clustered_heatmap_orders_cells_by_the_trees() {
    let mut r = renderer();
    let (rows, cols) = (4usize, 6usize);
    let values: Vec<f32> = (0..rows * cols)
        .map(|i| ((i * 37 % 11) as f32 - 5.0) / 2.5)
        .collect();
    r.add_column("heat.values", &values).unwrap();
    // Rows: ((a, b), (c, d)) in pre-order; the leaves visit rows 2, 0, 3, 1.
    let row_parent = vec![renderer::TREE_ROOT, 0, 1, 1, 0, 4, 4];
    let row_height = vec![2.0f32, 1.0, 0.0, 0.0, 1.5, 0.0, 0.0];
    r.upsert_tree(
        "heat.row.tree",
        &renderer::TreeSource {
            parent: &row_parent,
        },
    )
    .unwrap();
    r.add_column("heat.row.height", &row_height).unwrap();
    // Columns: (((a, b), c), ((d, e), f)).
    let col_parent = vec![renderer::TREE_ROOT, 0, 1, 2, 2, 1, 0, 6, 7, 7, 6];
    let col_height = vec![3.0f32, 2.0, 1.0, 0.0, 0.0, 0.0, 2.5, 1.2, 0.0, 0.0, 0.0];
    r.upsert_tree(
        "heat.col.tree",
        &renderer::TreeSource {
            parent: &col_parent,
        },
    )
    .unwrap();
    r.add_column("heat.col.height", &col_height).unwrap();
    r.add_column("strip.sample", &(0..cols as u32).collect::<Vec<_>>())
        .unwrap();
    r.add_column("strip.row", &vec![0u32; cols]).unwrap();
    r.add_column(
        "strip.class",
        &(0..cols as u32).map(|c| c % 2).collect::<Vec<_>>(),
    )
    .unwrap();
    let row_leaves = vec![2u32, 0, 3, 1];
    let col_leaves = vec![5u32, 1, 3, 0, 4, 2];
    let builder = bio::ClusteredHeatmap::new("heat.values", names("Gene ", rows), names("S", cols))
        .with_trees(
            Some(bio::Clustering {
                tree: "heat.row.tree".into(),
                height: "heat.row.height".into(),
                leaves: row_leaves.clone(),
            }),
            Some(bio::Clustering {
                tree: "heat.col.tree".into(),
                height: "heat.col.height".into(),
                leaves: col_leaves.clone(),
            }),
        )
        .with_strips(vec![bio::SampleStrip {
            sample: "strip.sample".into(),
            row: "strip.row".into(),
            class: "strip.class".into(),
            classes: vec![
                bio::Class::new("Tumour", renderer::Color::from_rgb8(200, 80, 60)),
                bio::Class::new("Normal", renderer::Color::from_rgb8(90, 160, 110)),
            ],
            name: "Tissue".into(),
        }]);
    let built = builder.build(&r, 760, 700).unwrap();
    draws(&mut r, "clustered_heatmap", &built);
    let compact = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "clustered_heatmap", compact);
    round_trips("clustered_heatmap", &built);
    // The colour bar is symmetric around 0 and holds every value.
    let bar = built.0.config().colorbar.as_ref().unwrap();
    let reach = values.iter().fold(0.0f32, |m, v| m.max(v.abs())) as f64;
    assert_eq!((bar.axis.min, bar.axis.max), (-reach, reach));
    let majors = renderer::tick::major_ticks(&bar.axis).count();
    assert!(
        (3..=7).contains(&majors),
        "{majors} majors on the heat map's bar"
    );
    // The strip is named beside it, on the side of the row names (blind
    // test 0.20: strips stood unnamed over the map).
    let named: Vec<_> = built
        .0
        .config()
        .subplots
        .iter()
        .filter_map(|sub| sub.config.right_y.categories.as_ref())
        .filter(|names| names.len() == 1 && names[0].label == "Tissue")
        .collect();
    assert_eq!(named.len(), 1, "the strip's name is drawn once");
    // Row 0 (slot 1), column 4 (slot 4): entry 0 * cols + 4.
    let at = cell_px(&built.0, slot_of(&col_leaves, 4), slot_of(&row_leaves, 0));
    assert_eq!(point_index(pick(&mut r, &built, at), "values"), 4);
    // A tree that is not registered is refused when the chart is.
    let missing = bio::ClusteredHeatmap::new("heat.values", names("Gene ", rows), names("S", cols))
        .with_trees(
            Some(bio::Clustering {
                tree: "nope".into(),
                height: "heat.row.height".into(),
                leaves: row_leaves,
            }),
            None,
        )
        .build(&r, 760, 700)
        .unwrap();
    assert!(
        r.register_chart(missing.0.config().clone(), missing.1)
            .is_err()
    );
}

/// An alignment of 5 sequences over 30 positions with gaps: the first
/// sequence is the top row, a pick answers the row-major entry, and the
/// conservation track holds the scores.
#[test]
fn msa_draws_the_first_sequence_on_top() {
    let mut r = renderer();
    let (rows, positions) = (5usize, 30usize);
    let codes: Vec<u32> = (0..rows * positions)
        .map(|i| {
            let (row, col) = (i / positions, i % positions);
            if (10..13).contains(&col) && row % 2 == 1 {
                20 // a gap: past the alphabet
            } else {
                ((col * 3 + row * (col % 4 == 0) as usize) % 20) as u32
            }
        })
        .collect();
    r.add_column("msa.codes", &codes).unwrap();
    r.add_column(
        "msa.position",
        &(0..positions).map(|p| p as f32).collect::<Vec<_>>(),
    )
    .unwrap();
    r.add_column(
        "msa.conservation",
        &(0..positions)
            .map(|p| if p % 4 == 0 { 0.6f32 } else { 1.0 })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let builder = bio::Msa::new("msa.codes", names("seq", rows))
        .with_conservation("msa.position", "msa.conservation");
    let built = builder.build(&r, 1100, 360).unwrap();
    draws(&mut r, "msa", &built);
    let compact = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "msa", compact);
    round_trips("msa", &built);
    let x = &built.0.config().bottom_x;
    assert_eq!((x.min, x.max), (-0.5, positions as f64 - 0.5));
    // Sequence 0 is the top row (slot rows - 1); position 7.
    let at = cell_px(&built.0, 7, rows - 1);
    assert_eq!(point_index(pick(&mut r, &built, at), "alignment"), 7);
    // Sequence 3, position 20: entry 3 * positions + 20, slot 1.
    let at = cell_px(&built.0, 20, rows - 1 - 3);
    assert_eq!(
        point_index(pick(&mut r, &built, at), "alignment"),
        3 * positions + 20
    );
    assert!(matches!(
        bio::Msa::new("nope", vec![]).build(&r, 400, 300),
        Err(FiggyError::UnknownColumn { .. })
    ));
}

/// No count is capped (rule 10): an alignment of 64 sequences over 4096
/// positions and an oncoprint of 3000 samples build and draw.
#[test]
fn large_matrices_build_and_draw() {
    let mut r = renderer();
    let (rows, positions) = (64usize, 4096usize);
    let codes: Vec<u32> = (0..rows * positions).map(|i| (i % 21) as u32).collect();
    r.add_column("big.codes", &codes).unwrap();
    let built = bio::Msa::new("big.codes", names("s", rows))
        .build(&r, 1200, 700)
        .unwrap();
    assert_eq!(built.0.config().bottom_x.max, positions as f64 - 0.5);
    draws(&mut r, "msa_large", &built);
    let samples = 3000u32;
    let sample: Vec<u32> = (0..samples).collect();
    let gene: Vec<u32> = (0..samples).map(|s| s % 8).collect();
    let code: Vec<u32> = (0..samples).map(|s| s % 5).collect();
    r.add_column("big.sample", &sample).unwrap();
    r.add_column("big.gene", &gene).unwrap();
    r.add_column("big.code", &code).unwrap();
    let built = bio::Oncoprint::new(
        "big.sample",
        "big.gene",
        "big.code",
        names("S", samples as usize),
        names("G", 8),
    )
    .build(&r, 1200, 500)
    .unwrap();
    draws(&mut r, "oncoprint_large", &built);
    // A cell under a pixel wide still draws: the gaps shrink with it (a
    // fixed 1.5 px gap left no cell at all).
    let ink = coloured(&mut r, &built);
    assert!(
        ink > 20_000,
        "3000 samples draw their alterations ({ink} coloured pixels)"
    );
}
