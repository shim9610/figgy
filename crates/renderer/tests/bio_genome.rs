//! The genome browser builder of `bio` (#946 batch 2): gene models over
//! coverage on a genomic axis, and with junction arcs and the genes below,
//! a sashimi plot, plain and with the introns compressed.
#![cfg(all(feature = "bio", feature = "genomic", feature = "ribbon"))]

use test_gpu::BlockOn as _;
#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::shared_device;

use renderer::bio::{self, BioChart, CoverageTrack, GeneModels, GenomicXy, Junctions};
use renderer::genomic::{GenomicAxis, GenomicCompression, GenomicInterval, GenomicSegment};
use renderer::layout::Rect;
use renderer::{
    Chart, Color, ExportOptions, ExportSource, FiggyError, PickedData, RasterImage, Renderer,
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

fn genome() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 2.0e6),
        GenomicSegment::new("chr2", 1.5e6),
        GenomicSegment::new("chr3", 1.0e6),
    ])
}

/// Exons of 3 genes in 2 lanes on chr2 at 400..700 kb, the introns, the
/// strand marks and a coverage track with junctions.
fn register(r: &mut Renderer) -> Vec<(f64, f64)> {
    let exons: Vec<(f64, f64, f64)> = vec![
        (0.0, 410e3, 420e3),
        (0.0, 450e3, 460e3),
        (0.0, 500e3, 512e3),
        (1.0, 430e3, 436e3),
        (1.0, 480e3, 490e3),
        (0.0, 600e3, 615e3),
        (0.0, 660e3, 690e3),
    ];
    let col = |f: &dyn Fn(&(f64, f64, f64)) -> f64| exons.iter().map(f).collect::<Vec<f64>>();
    r.add_column("exon.lane", &col(&|e| e.0)).unwrap();
    r.add_column("exon.start", &col(&|e| e.1)).unwrap();
    r.add_column("exon.end", &col(&|e| e.2)).unwrap();
    r.add_column("exon.seg", &vec![1u32; exons.len()]).unwrap();
    let nan = f64::NAN;
    r.add_column(
        "intron.x",
        &vec![410e3, 512e3, nan, 430e3, 490e3, nan, 600e3, 690e3, nan],
    )
    .unwrap();
    r.add_column(
        "intron.y",
        &vec![0.0, 0.0, nan, 1.0, 1.0, nan, 0.0, 0.0, nan],
    )
    .unwrap();
    r.add_column("intron.seg", &vec![1u32; 9]).unwrap();
    r.add_column("fwd.x", &vec![470e3, 630e3]).unwrap();
    r.add_column("fwd.y", &vec![0.0, 0.0]).unwrap();
    r.add_column("fwd.seg", &vec![1u32; 2]).unwrap();
    r.add_column("rev.x", &vec![460e3]).unwrap();
    r.add_column("rev.y", &vec![1.0]).unwrap();
    r.add_column("rev.seg", &vec![1u32; 1]).unwrap();
    let bins: Vec<f64> = (0..300).map(|b| 400e3 + (b as f64 + 0.5) * 1e3).collect();
    let depth: Vec<f64> = bins
        .iter()
        .map(|&x| {
            if exons.iter().any(|e| x >= e.1 && x <= e.2) {
                40.0 + (x / 7e3).sin() * 6.0
            } else {
                2.0
            }
        })
        .collect();
    r.add_column("cov.pos", &bins).unwrap();
    r.add_column("cov.depth", &depth).unwrap();
    r.add_column("cov.seg", &vec![1u32; bins.len()]).unwrap();
    r.add_column("jx.donor", &vec![420e3, 460e3, 420e3, 615e3])
        .unwrap();
    r.add_column("jx.acceptor", &vec![450e3, 500e3, 500e3, 660e3])
        .unwrap();
    r.add_column("jx.count", &vec![80.0, 60.0, 12.0, 70.0])
        .unwrap();
    r.add_column("jx.base", &vec![42.0, 42.0, 42.0, 42.0])
        .unwrap();
    r.add_column("jx.seg", &vec![1u32; 4]).unwrap();
    exons.iter().map(|e| (e.1, e.2)).collect()
}

fn genes() -> GeneModels {
    GeneModels::new("exon.lane", "exon.start", "exon.end", "exon.seg")
        .with_introns(Some(GenomicXy::new("intron.x", "intron.y", "intron.seg")))
        .with_strands(
            Some(GenomicXy::new("fwd.x", "fwd.y", "fwd.seg")),
            Some(GenomicXy::new("rev.x", "rev.y", "rev.seg")),
        )
}

/// Gene models over coverage: the window is the host's, the gene lanes
/// fit, and a pick of an exon answers its row.
#[test]
fn genome_tracks_stack_genes_over_coverage() {
    let mut r = renderer();
    let exons = register(&mut r);
    let builder = bio::GenomeTracks::new(genome(), 1, 400e3, 700e3)
        .with_genes(Some(genes()))
        .with_coverage(vec![CoverageTrack::new(
            "Read depth",
            Color::from_rgb8(150, 60, 40),
            "cov.pos",
            "cov.depth",
            "cov.seg",
        )])
        .with_title("RNA-seq over chr2:400-700 kb");
    let built = builder.build(&r, 1200, 600).unwrap();
    draws(&mut r, "genome_tracks", &built);
    round_trips("genome_tracks", &built);
    let tiny = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "genome_tracks", tiny);
    let config = built.0.config();
    let axis = genome();
    let (from, to) = (
        axis.locate(1, 400e3).unwrap(),
        axis.locate(1, 700e3).unwrap(),
    );
    assert_eq!((config.bottom_x.min, config.bottom_x.max), (from, to));
    assert!(
        config.left_y.min <= 0.0 && config.left_y.max >= 1.0,
        "both lanes"
    );
    // Exon 4 (lane 1, 480..490 kb), at its middle.
    let x = axis.locate(1, 0.5 * (exons[4].0 + exons[4].1)).unwrap();
    match pick(&mut r, &built, px(config, x, 1.0)) {
        Some(PickedData::HistogramBin {
            series_id,
            bin_index,
            ..
        }) => assert_eq!((series_id.as_str(), bin_index), ("exons", 4)),
        other => panic!("expected exon 4, got {other:?}"),
    }
    // A window outside its segment is refused, as is a missing column.
    assert!(matches!(
        bio::GenomeTracks::new(genome(), 7, 0.0, 1.0).build(&r, 400, 300),
        Err(FiggyError::InvalidConfig { .. })
    ));
    let missing =
        bio::GenomeTracks::new(genome(), 1, 400e3, 700e3).with_coverage(vec![CoverageTrack::new(
            "x",
            Color::BLACK,
            "nope",
            "cov.depth",
            "cov.seg",
        )]);
    assert!(matches!(
        missing.build(&r, 400, 300),
        Err(FiggyError::UnknownColumn { .. })
    ));
}

/// A sashimi plot: two coverage tracks with junction arcs over the gene,
/// then the same columns with the introns compressed.
#[test]
fn sashimi_draws_junctions_and_compresses_introns() {
    let mut r = renderer();
    let exons = register(&mut r);
    let track = |label: &str, color| {
        CoverageTrack::new(label, color, "cov.pos", "cov.depth", "cov.seg").with_junctions(Some(
            Junctions {
                donor: "jx.donor".into(),
                acceptor: "jx.acceptor".into(),
                count: "jx.count".into(),
                base: "jx.base".into(),
                segment: "jx.seg".into(),
            },
        ))
    };
    let tracks = vec![
        track("Control", Color::from_rgb8(178, 34, 34)),
        track("Knockdown", Color::from_rgb8(30, 100, 170)),
    ];
    let plain = bio::GenomeTracks::new(genome(), 1, 400e3, 700e3)
        .with_genes(Some(genes()))
        .with_coverage(tracks.clone())
        .with_genes_below(true)
        .with_title("Sashimi plot");
    let built = plain.build(&r, 1200, 720).unwrap();
    draws(&mut r, "sashimi", &built);
    round_trips("sashimi", &built);
    let tiny = plain.build(&r, 320, 240).unwrap();
    small(&mut r, "sashimi", tiny);
    // The arcs have room over the deepest bin.
    assert!(built.0.config().left_y.max > 46.0 * 1.5);
    // The host's kept intervals: the exons, sorted, each one padded.
    let mut sorted = exons.clone();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let keep: Vec<GenomicInterval> = sorted
        .iter()
        .map(|&(a, b)| GenomicInterval::new(1, a - 2e3, b + 2e3))
        .collect();
    let unsorted: Vec<GenomicInterval> = exons
        .iter()
        .map(|&(a, b)| GenomicInterval::new(1, a, b))
        .collect();
    let refused = bio::GenomeTracks::new(
        genome().with_compress(Some(GenomicCompression::new(unsorted))),
        1,
        400e3,
        700e3,
    )
    .with_coverage(vec![CoverageTrack::new(
        "x",
        Color::BLACK,
        "cov.pos",
        "cov.depth",
        "cov.seg",
    )])
    .build(&r, 600, 400)
    .unwrap();
    // The builder passes the host's axis on; registration checks it.
    assert!(matches!(
        r.register_chart(refused.0.config().clone(), refused.1.clone()),
        Err(FiggyError::InvalidConfig { .. })
    ));
    let compressed_axis = genome().with_compress(Some(
        GenomicCompression::new(keep).with_squeezed_fraction(0.03),
    ));
    let compressed = bio::GenomeTracks::new(compressed_axis, 1, 400e3, 700e3)
        .with_genes(Some(genes()))
        .with_coverage(tracks)
        .with_genes_below(true)
        .with_title("Sashimi plot, introns compressed");
    let built = compressed.build(&r, 1200, 720).unwrap();
    draws(&mut r, "sashimi_compressed", &built);
    round_trips("sashimi_compressed", &built);
}

/// `count` chromosomes of `bands` bands each, the k-th `100 - k` Mb long
/// (at least 20), every band a rectangle `0.36` slots wide with the
/// centromere band narrower; stain codes cycle through the table. Returns
/// the band count.
fn register_karyotype(r: &mut Renderer, count: usize, bands: usize) -> usize {
    let (mut bx, mut by, mut bo, mut stain) = (Vec::new(), Vec::new(), vec![0u32], Vec::new());
    let (mut cx, mut cy, mut co) = (Vec::new(), Vec::new(), vec![0u32]);
    let (mut gx, mut gy, mut go, mut kind) = (Vec::new(), Vec::new(), vec![0u32], Vec::new());
    for k in 0..count {
        let x = k as f32;
        let length = (100.0 - k as f32).max(20.0);
        let step = length / bands as f32;
        for b in 0..bands {
            let half = if b == bands / 3 { 0.07 } else { 0.18 };
            let (a, e) = (b as f32 * step, (b + 1) as f32 * step);
            for (vx, vy) in [(x - half, a), (x + half, a), (x + half, e), (x - half, e)] {
                bx.push(vx);
                by.push(vy);
            }
            bo.push(bx.len() as u32);
            stain.push(if b == bands / 3 {
                5.0f32
            } else {
                (b % 5) as f32
            });
        }
        for (vx, vy) in [
            (x - 0.18, 0.0),
            (x + 0.18, 0.0),
            (x + 0.18, length),
            (x - 0.18, length),
        ] {
            cx.push(vx);
            cy.push(vy);
        }
        co.push(cx.len() as u32);
        if k % 2 == 0 {
            let (a, e) = (0.22 + x, 0.3 + x);
            for (vx, vy) in [(a, 10.0), (e, 10.0), (e, 0.5 * length), (a, 0.5 * length)] {
                gx.push(vx);
                gy.push(vy);
            }
            go.push(gx.len() as u32);
            kind.push((k / 2 % 2) as f32);
        }
    }
    use renderer::RaggedSource;
    let ragged = |r: &mut Renderer, id: &str, values: &Vec<f32>, offsets: &Vec<u32>| {
        r.upsert_ragged(id, &RaggedSource { values, offsets })
            .unwrap();
    };
    ragged(r, "band.x", &bx, &bo);
    r.add_column("band.y", &by).unwrap();
    r.add_column("band.stain", &stain).unwrap();
    ragged(r, "chrom.x", &cx, &co);
    r.add_column("chrom.y", &cy).unwrap();
    ragged(r, "call.x", &gx, &go);
    r.add_column("call.y", &gy).unwrap();
    r.add_column("call.kind", &kind).unwrap();
    bo.len() - 1
}

fn karyotype(count: usize) -> bio::Karyotype {
    let names = (1..=count).map(|k| k.to_string()).collect();
    bio::Karyotype::new(
        names,
        bio::ClassPolygons::new("band.x", "band.y", "band.stain", bio::cytoband_stains()),
    )
    .with_outlines(Some(("chrom.x".into(), "chrom.y".into())))
    .with_calls(Some(bio::ClassPolygons::new(
        "call.x",
        "call.y",
        "call.kind",
        vec![
            bio::Class::new("gain", Color::from_rgb8(215, 48, 39)),
            bio::Class::new("loss", Color::from_rgb8(69, 117, 180)),
        ],
    )))
    .with_title("Karyotype with copy-number calls")
}

/// A karyotype: the chromosomes in the host's order, bands by stain, and
/// a pick of a band answers its polygon.
#[test]
fn karyotype_draws_the_hosts_bands() {
    let mut r = renderer();
    register_karyotype(&mut r, 12, 10);
    let builder = karyotype(12);
    let built = builder.build(&r, 1000, 600).unwrap();
    draws(&mut r, "karyotype", &built);
    round_trips("karyotype", &built);
    let tiny = builder.build(&r, 320, 240).unwrap();
    small(&mut r, "karyotype", tiny);
    let config = built.0.config();
    assert!(config.left_y.inverted, "position runs down");
    assert!(config.left_y.max >= 100.0, "the longest chromosome fits");
    // Chromosome 3 (x = 2), band 7 (of 10, 98 Mb long).
    let y = 98.0 / 10.0 * 7.5;
    match pick(&mut r, &built, px(config, 2.0, y)) {
        Some(PickedData::Polygon {
            series_id,
            polygon_index,
            ..
        }) => assert_eq!((series_id.as_str(), polygon_index), ("bands", 2 * 10 + 7)),
        other => panic!("expected band 27, got {other:?}"),
    }
}

/// No count limit: 400 chromosomes of 60 bands draw.
#[test]
fn large_karyotype_builds_and_draws() {
    let mut r = renderer();
    let bands = register_karyotype(&mut r, 400, 60);
    assert_eq!(bands, 24_000);
    let built = karyotype(400).build(&r, 1600, 600).unwrap();
    draws(&mut r, "karyotype_large", &built);
}
