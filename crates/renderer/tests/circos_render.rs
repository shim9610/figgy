//! The Circos plot of the `circos` example (#666) through the public
//! renderer API: the ideogram's cytobands and the heatmap ring are polar
//! range bars on the genome axis, the rings are docked inside the
//! ideogram, and each stands where its data puts it at 1x and 2x; a band
//! and a heatmap bin pick as their rows on their own layers, and a million
//! intervals and a million points draw.
#![cfg(all(
    feature = "genomic",
    feature = "ribbon",
    feature = "tracks",
    feature = "bar"
))]
use test_gpu::BlockOn as _;

#[path = "../examples/support/circos.rs"]
mod circos;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::shared_device;

use renderer::{Chart, Color, Config, LayerRef, RasterImage, Renderer, RendererDevice};

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init")
}

fn export(r: &mut Renderer, chart: &Chart, scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, &circos::series()),
        renderer::ExportOptions::document(scale).with_clear(Color::WHITE),
    )
    .block_on()
    .unwrap()
}

/// The pixel of chromosome `chr` at `position` (bp), at the middle of the
/// annulus of `panel` (the parent for `None`), in `config`'s pixels.
fn at(config: &Config, panel: Option<usize>, chr: u32, position: f64) -> [f32; 2] {
    let ring = match panel {
        None => config.clone(),
        Some(index) => config.subplot_config(index).unwrap(),
    };
    let g = ring.polar_geometry().unwrap();
    let genome = config.bottom_x.genomic.as_ref().unwrap();
    let angle = config
        .polar_angle_map()
        .unwrap()
        .screen_angle(genome.locate(chr, position).unwrap());
    let r = 0.5 * (g.inner_radius + g.radius);
    [
        g.center[0] + r * angle.cos() as f32,
        g.center[1] - r * angle.sin() as f32,
    ]
}

fn near(p: &[u8], c: Color, tolerance: i32) -> bool {
    [c.r, c.g, c.b]
        .iter()
        .zip(p)
        .all(|(&want, &got)| ((want * 255.0).round() as i32 - i32::from(got)).abs() <= tolerance)
}

fn probe(img: &RasterImage, p: [f32; 2]) -> Vec<u8> {
    harness::pixel(img, p[0] as u32, p[1] as u32).to_vec()
}

/// The centromere of chromosome `chr` (`register_bands`).
fn centromere(chr: usize) -> f64 {
    (circos::CHROMOSOMES[chr].1 * 0.4 / 1.0e6).round() * 1.0e6
}

/// Each centromere is drawn red in the ideogram's ring, every heatmap bin
/// in one of its classes' colours in its ring, the copy-number and coverage
/// rings stand inside the heatmap ring, and the rings fill the ideogram's
/// hole in order, at 1x and 2x; a second export is byte-equal.
#[test]
fn rings_stand_in_order_inside_the_ideogram_at_1x_and_2x() {
    let mut r = renderer();
    circos::register(&mut r).unwrap();
    let (chart, _) = circos::document();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, scale);
        harness::save_png(&format!("circos_{scale}x"), &img);
        assert_eq!(img.rgba, export(&mut r, &chart, scale).rgba);
        let config = chart.config().scaled(scale);
        for chr in [0u32, 5, 12, 22] {
            // Inside the first of the two centromere bands, clear of the
            // seam between them.
            let p = probe(
                &img,
                at(&config, None, chr, centromere(chr as usize) - 0.7e6),
            );
            // The band is about 1.4 px wide at 1x: its colour blends with
            // its neighbours' at the probe, but stays red.
            assert!(
                i32::from(p[0]) - i32::from(p[1]) > 40 && p[1].abs_diff(p[2]) <= 12,
                "chr{chr} centromere {p:?} at {scale}x"
            );
        }
        for (chr, bin) in [(0u32, 3usize), (0, 30), (7, 12), (19, 4)] {
            let mid = (bin as f64 + 0.5) * 5.0e6;
            let p = probe(&img, at(&config, Some(1), chr, mid));
            assert!(
                circos::CLASSES.iter().any(|&c| near(&p, c, 12)),
                "chr{chr} bin {bin}: {p:?} at {scale}x"
            );
        }
        // The rings' annuli stand inside one another, in dock order.
        let parent = config.polar_geometry().unwrap();
        let mut outer = parent.inner_radius;
        for (index, (_, _, _, _, gap)) in circos::RINGS.iter().enumerate() {
            let g = config
                .subplot_config(index)
                .unwrap()
                .polar_geometry()
                .unwrap();
            assert!(
                (g.radius - (outer - gap * scale)).abs() <= 1.5,
                "ring {index}"
            );
            outer = g.inner_radius;
        }
        assert_eq!(outer, 0.0, "the links fill the rest of the hole");
    }
}

fn pick(
    r: &mut Renderer,
    id: renderer::ChartId,
    layer: LayerRef,
    at: [f32; 2],
) -> Option<(String, usize)> {
    let config = r.chart(id).unwrap().config().clone();
    r.chart_mut(id).unwrap().set_active_layer(layer).unwrap();
    let request = renderer::GpuPickRequest::new(at, config.document_area(), 1.0, 0.0);
    harness::show_for_pick(r, id, &request);
    match test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap()
    {
        Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index,
            ..
        }) => Some((series_id, bin_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

/// A heatmap bin picks as its row on the heatmap ring's layer, and a
/// centromere band as its row on the ideogram's.
#[test]
fn a_bin_and_a_band_pick_as_their_rows() {
    let mut r = renderer();
    circos::register(&mut r).unwrap();
    let (chart, series) = circos::document();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(chart.config().clone(), series).unwrap();
    let config = r.chart(id).unwrap().config().clone();
    // Chromosome 1's bin 30 is row 30: its bins come first.
    let p = at(&config, Some(1), 0, 30.5 * 5.0e6);
    assert_eq!(
        pick(&mut r, id, LayerRef::Subplot(1), p),
        Some(("heat".into(), 30))
    );
    let p = at(&config, None, 0, centromere(0) - 0.7e6);
    let Some((series, row)) = pick(&mut r, id, LayerRef::Base, p) else {
        panic!("no band picked");
    };
    assert_eq!(series, "ideogram");
    // The first centromere band is the row whose end is the centromere.
    let mut bands = renderer();
    let rows = circos::register_bands(&mut bands).unwrap();
    assert!(row < rows);
}

/// A million heatmap intervals and a million copy-number points over the
/// genome register and draw on their rings (rule 10).
#[test]
fn a_million_intervals_and_points_draw() {
    const N: usize = 1_000_000;
    let mut r = renderer();
    // The cytobands and links as the example has them; the heatmap and
    // copy-number columns are the million below.
    circos::register_bands(&mut r).unwrap();
    circos::register_links(&mut r).unwrap();
    let total: f64 = circos::CHROMOSOMES.iter().map(|c| c.1).sum();
    let (mut start, mut end, mut chr, mut class) = (vec![], vec![], vec![], vec![]);
    let step = total / N as f64;
    for (k, &(_, length)) in circos::CHROMOSOMES.iter().enumerate() {
        let mut x = 0.0;
        while x < length {
            start.push(x);
            end.push((x + step).min(length));
            chr.push(k as u32);
            class.push((start.len() % 7) as f64);
            x += step;
        }
    }
    let rows = start.len();
    assert!(rows >= N - 23);
    r.add_column("heat.start", &start).unwrap();
    r.add_column("heat.end", &end).unwrap();
    r.add_column("heat.chr", &chr).unwrap();
    r.add_column("heat.class", &class).unwrap();
    r.add_column("heat.lane", &vec![0.5; rows]).unwrap();
    let mid: Vec<f64> = start.iter().zip(&end).map(|(a, b)| 0.5 * (a + b)).collect();
    let ratio: Vec<f64> = (0..rows)
        .map(|i| ((i % 200) as f64 - 100.0) / 100.0)
        .collect();
    r.add_column("bin.pos", &mid).unwrap();
    r.add_column("bin.chr", &chr).unwrap();
    r.add_column("bin.ratio", &ratio).unwrap();
    r.add_column("bin.depth", &vec![30.0; rows]).unwrap();
    let (chart, _) = circos::document();
    let img = export(&mut r, &chart, 1.0);
    harness::save_png("circos_million", &img);
    let config = chart.config().clone();
    for c in [0u32, 9, 22] {
        let p = probe(&img, at(&config, Some(1), c, 20.0e6));
        assert!(p[..3] != [255, 255, 255], "heat ring chr{c}");
        let p = probe(&img, at(&config, Some(0), c, 20.0e6));
        assert!(p[..3] != [255, 255, 255], "points chr{c}");
    }
}

/// With the genome axis compressed (#670) around chromosome 1's
/// centromere, the ideogram's polar range bars draw through the
/// compressed pipelines: the centromere band stands at its compressed
/// angle at 1x and 2x and picks as its row.
#[test]
fn compressed_polar_bands_draw_and_pick_at_their_compressed_angle() {
    let mut r = renderer();
    circos::register(&mut r).unwrap();
    let (chart, series) = circos::document();
    let mut config = chart.config().clone();
    let keep =
        renderer::genomic::GenomicInterval::new(0, centromere(0) - 20.0e6, centromere(0) + 20.0e6);
    let genome = config.bottom_x.genomic.take().unwrap().with_compress(Some(
        renderer::genomic::GenomicCompression::new(vec![keep]).with_squeezed_fraction(0.05),
    ));
    config.bottom_x.genomic = Some(genome);
    let chart = Chart::new(config);
    let compressed = chart.config().clone();
    // The kept 40 Mb now span far more of the turn than uncompressed.
    let genome = compressed.bottom_x.genomic.as_ref().unwrap();
    let angle = |p: f64| genome.locate(0, p).unwrap();
    assert!(
        angle(centromere(0) + 20.0e6) - angle(centromere(0) - 20.0e6)
            > 0.5 * (angle(circos::CHROMOSOMES[0].1) - angle(0.0)),
        "the kept interval dominates chromosome 1"
    );
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::document(scale).with_clear(Color::WHITE),
            )
            .block_on()
            .unwrap();
        harness::save_png(&format!("circos_compressed_{scale}x"), &img);
        let config = compressed.scaled(scale);
        let p = probe(&img, at(&config, None, 0, centromere(0) - 0.7e6));
        assert!(
            i32::from(p[0]) - i32::from(p[1]) > 40 && p[1].abs_diff(p[2]) <= 12,
            "compressed chr1 centromere {p:?} at {scale}x"
        );
    }
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(compressed.clone(), series).unwrap();
    let config = r.chart(id).unwrap().config().clone();
    let p = at(&config, None, 0, centromere(0) - 0.7e6);
    let Some((picked, _)) = pick(&mut r, id, LayerRef::Base, p) else {
        panic!("no compressed band picked");
    };
    assert_eq!(picked, "ideogram");
}
