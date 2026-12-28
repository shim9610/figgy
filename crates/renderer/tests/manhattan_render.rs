//! Manhattan and QQ plots (#658) through the public renderer API: SNPs on a
//! genomic x axis (#645) in two series split by chromosome parity, the
//! genome-wide significance line, and the QQ plot of observed against
//! expected −log10 p in a subplot. Nothing here is new renderer code: the
//! tests pin that the existing parts compose into the chart, at 1x and 2x.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, data_to_px, export, is_blue, is_green, is_magenta, is_red, markers,
    pixel_at, renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::layout::{ChartArea, Rect};
use renderer::{Annotation, AnnotationAxis, Chart, Config, Renderer, SeriesConfig};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
/// −log10(5e-8), the genome-wide threshold.
const GENOME_WIDE: f64 = 7.301_029_995_663_981;

/// Four chromosomes, 2 Mbp to 0.5 Mbp.
fn genome() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("1", 2.0e6),
        GenomicSegment::new("2", 1.5e6),
        GenomicSegment::new("3", 1.0e6),
        GenomicSegment::new("4", 0.5e6),
    ])
}

/// A plot with no grid, legend, axes or labels, so the only ink is the
/// SNPs and the significance line, over 0..10 in −log10 p.
fn manhattan_config() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.title_option.visible = false;
    }
    let genome = genome();
    let (min, max) = genome.full_range();
    config.bottom_x.min = min;
    config.bottom_x.max = max;
    config.bottom_x.genomic = Some(genome);
    config.left_y.min = 0.0;
    config.left_y.max = 10.0;
    config.annotations.items = vec![Annotation::reference_line(
        AnnotationAxis::Y,
        GENOME_WIDE,
        GREEN,
        2.0,
    )];
    config
}

/// SNPs as (chromosome index, position, −log10 p).
type Snp = (u32, f64, f64);

/// The study: two SNPs on each chromosome, the lead one on chromosome 2
/// above the line.
const SNPS: [Snp; 8] = [
    (0, 0.5e6, 2.0),
    (0, 1.5e6, 4.0),
    (1, 0.4e6, 9.0),
    (1, 1.1e6, 3.0),
    (2, 0.3e6, 5.0),
    (2, 0.8e6, 1.0),
    (3, 0.1e6, 6.0),
    (3, 0.4e6, 2.5),
];

/// Registers the rows of each parity as its own series' columns (odd
/// chromosomes are indices 0 and 2), as a host splits a summary file: each
/// row once. Returns the rows of each half in registration order.
fn upload(r: &mut Renderer, snps: &[Snp]) -> [Vec<Snp>; 2] {
    let mut halves: [Vec<Snp>; 2] = Default::default();
    for &snp in snps {
        halves[(snp.0 % 2) as usize].push(snp);
    }
    for (k, half) in halves.iter().enumerate() {
        let chr: Vec<u32> = half.iter().map(|s| s.0).collect();
        let pos: Vec<f64> = half.iter().map(|s| s.1).collect();
        let p: Vec<f64> = half.iter().map(|s| s.2).collect();
        for (name, column) in [
            ("chr", &chr as &dyn renderer::ColumnSource),
            ("pos", &pos),
            ("p", &p),
        ] {
            let id = format!("{name}.{k}");
            r.remove_column(&id).unwrap();
            r.add_column(id, column).unwrap();
        }
    }
    halves
}

/// The two halves: odd chromosomes red, even ones blue.
fn series() -> [SeriesConfig; 2] {
    [("odd", RED, 0), ("even", BLUE, 1)].map(|(id, color, k)| {
        markers(id, &format!("pos.{k}"), &format!("p.{k}"), color)
            .with_x_segment_column(Some(format!("chr.{k}").into()))
    })
}

/// Each SNP lands at its chromosome's start plus its position in its
/// half's colour, and the genome-wide line runs across the plot at
/// −log10(5e-8), at 1x and 2x.
#[test]
fn snps_land_on_their_chromosomes_beside_the_significance_line() {
    let mut r = renderer();
    let halves = upload(&mut r, &SNPS);
    let config = manhattan_config();
    let genome = genome();
    let chart = Chart::new(config);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series(), scale);
        save(&format!("manhattan-{scale}x"), &img);
        for (k, half) in halves.iter().enumerate() {
            for &(chr, pos, p) in half {
                let at = data_to_px(
                    &chart,
                    genome.locate(chr, pos).unwrap(),
                    p,
                    f64::from(scale),
                );
                let pixel = pixel_at(&img, at);
                let painted = if k == 0 {
                    is_red(&pixel)
                } else {
                    is_blue(&pixel)
                };
                assert!(painted, "chr {chr} at {pos} ({scale}x): {pixel:?}");
            }
        }
        // The line, across the plot away from any SNP: chromosome 4's end.
        let g = genome.locate(3, 0.45e6).unwrap();
        let at = data_to_px(&chart, g, GENOME_WIDE, f64::from(scale));
        assert!(
            is_green(&pixel_at(&img, at)),
            "the line at {at:?} ({scale}x)"
        );
        let below = data_to_px(&chart, g, GENOME_WIDE - 0.5, f64::from(scale));
        assert!(
            !is_green(&pixel_at(&img, below)),
            "the line is thin ({scale}x)"
        );
    }
}

/// The GPU pick at `at` (canvas pixels at `scale`): the series and the row
/// of its half hit.
fn pick(
    r: &mut Renderer,
    config: &Config,
    series: &[SeriesConfig],
    scale: f32,
    at: (f64, f64),
) -> Option<(String, usize)> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        },
        scale,
        6.0,
    );
    let hit = test_gpu::block_on(
        r.shown(id, &request)
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    match hit {
        Some(renderer::PickedData::Point {
            series_id,
            point_index,
            ..
        }) => Some((series_id, point_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

/// A click on any SNP picks its row in its own half, at 1x and 2x; the
/// picked ring is drawn on its marker, and stepping the selection walks to
/// the half's next row.
#[test]
fn a_snp_picks_rings_and_steps_in_its_half() {
    let mut r = renderer();
    let halves = upload(&mut r, &SNPS);
    let config = manhattan_config();
    let genome = genome();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        for (k, half) in halves.iter().enumerate() {
            for (row, &(chr, pos, p)) in half.iter().enumerate() {
                let at = data_to_px(
                    &chart,
                    genome.locate(chr, pos).unwrap(),
                    p,
                    f64::from(scale),
                );
                let id = if k == 0 { "odd" } else { "even" };
                assert_eq!(
                    pick(&mut r, &config, &series(), scale, at),
                    Some((id.into(), row)),
                    "chr {chr} at {pos} ({scale}x)"
                );
            }
        }
    }
    // The lead SNP: row 0 of the even half.
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "even".into(),
                point_index: 0,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(3.0),
    );
    let ringed = Chart::new(picked.clone());
    let (chr, pos, p) = halves[1][0];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &ringed, &series(), scale);
        save(&format!("manhattan-ring-{scale}x"), &img);
        let (cx, cy) = data_to_px(
            &ringed,
            genome.locate(chr, pos).unwrap(),
            p,
            f64::from(scale),
        );
        let (mut near, mut far) = (0, 0);
        for (i, px) in img.rgba.chunks_exact(4).enumerate() {
            if is_magenta(px) {
                let x = (i as u32 % img.width) as f64 + 0.5;
                let y = (i as u32 / img.width) as f64 + 0.5;
                if (x - cx).hypot(y - cy) < 20.0 * f64::from(scale) {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 20, "{scale}x: {near} ring pixels at the lead SNP");
        assert_eq!(far, 0, "{scale}x: ring pixels away from the lead SNP");
    }
    let len = |id: &str| {
        let k = usize::from(id.ends_with(".1"));
        halves[k].len().into()
    };
    assert_eq!(picked.step_selection(&series(), 1, 0, len), Ok(true));
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { series_id, point_index: 1, .. } if series_id == "even"
    ));
}

/// The QQ plot as a subplot below the Manhattan plot: each SNP at its
/// expected and observed −log10 p, and the y = x diagonal, at 1x and 2x.
#[test]
fn a_qq_subplot_places_the_quantiles_and_the_diagonal() {
    let mut r = renderer();
    upload(&mut r, &SNPS);
    // The host sorts the observed values and computes the expected ones.
    let mut observed: Vec<f64> = SNPS.iter().map(|s| s.2).collect();
    observed.sort_by(|a, b| b.total_cmp(a));
    let n = observed.len() as f64;
    let expected: Vec<f64> = (0..observed.len())
        .map(|i| -((i as f64 + 0.5) / n).log10())
        .collect();
    r.add_column("qq.e", &expected).unwrap();
    r.add_column("qq.o", &observed).unwrap();
    r.add_column("qq.d", &[0.0, 10.0].as_slice()).unwrap();
    let base = manhattan_config();
    let mut qq = base.clone();
    qq.bottom_x.genomic = None;
    qq.bottom_x.min = 0.0;
    qq.bottom_x.max = 2.0;
    qq.annotations.items.clear();
    qq.chart_area.0.y = HEIGHT;
    let mut document = base;
    document.subplots.push(
        renderer::Subplot::new(qq.clone(), &["qq", "diagonal"]).with_text_scale(Default::default()),
    );
    let diagonal = {
        use renderer::data_config::{DataLineStyleConfig, DataRenderType, XySeries};
        SeriesConfig::new(
            "diagonal",
            "qq.d",
            "qq.d",
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_color(GREEN)
                    .with_line_width(3.0),
            )),
        )
    };
    let all = {
        let [odd, even] = series();
        vec![odd, even, markers("qq", "qq.e", "qq.o", MAGENTA), diagonal]
    };
    let chart = Chart::new(document);
    let qq_chart = Chart::new(qq);
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &all),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("manhattan-qq-{scale}x"), &img);
        for (i, (&e, &o)) in expected.iter().zip(&observed).enumerate() {
            let at = data_to_px(&qq_chart, e, o, f64::from(scale));
            assert!(is_magenta(&pixel_at(&img, at)), "quantile {i} ({scale}x)");
        }
        // The diagonal where no quantile lies: expected 1.8.
        let at = data_to_px(&qq_chart, 1.8, 1.8, f64::from(scale));
        assert!(
            is_green(&pixel_at(&img, at)),
            "diagonal at {at:?} ({scale}x)"
        );
    }
}

/// The document (genomic axis, significance line) reads back from JSON as
/// the same value and draws the same image, at 1x and 2x.
#[test]
fn the_manhattan_document_round_trips_through_json() {
    let mut r = renderer();
    upload(&mut r, &SNPS);
    let config = manhattan_config();
    let json = serde_json::to_string(&config).unwrap();
    let read: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(read, config);
    assert_eq!(serde_json::to_string(&read).unwrap(), json);
    for scale in [1.0f32, 2.0] {
        let before = export(&mut r, &Chart::new(config.clone()), &series(), scale);
        let after = export(&mut r, &Chart::new(read.clone()), &series(), scale);
        assert!(before.rgba == after.rgba, "{scale}x");
    }
}

/// Three million SNPs over the four chromosomes draw and pick with no cap
/// or thinning (CLAUDE.md rule 10): the one SNP above the line is drawn
/// where it belongs and a click there picks its row, at 1x and 2x.
#[test]
fn three_million_snps_draw_and_pick() {
    let mut r = harness::renderer_with(512 * 1024 * 1024);
    let genome = genome();
    let (_, total) = genome.full_range();
    let n = 3_000_000u32;
    let lead = 2_100_017u32;
    let snps: Vec<Snp> = (0..n)
        .filter_map(|i| {
            // Evenly over the genome, in chromosome order.
            let g = (f64::from(i) + 0.5) / f64::from(n) * total;
            let (chr, start) = (0..4u32)
                .map(|c| (c, genome.locate(c, 0.0).unwrap()))
                .filter(|&(_, start)| start <= g)
                .last()?;
            let pos = (g - start).min(genome.segments[chr as usize].length);
            let p = if i == lead {
                9.0
            } else {
                (f64::from(i % 997) / 997.0) * 4.0
            };
            Some((chr, pos, p))
        })
        .collect();
    let halves = upload(&mut r, &snps);
    assert_eq!(halves[0].len() + halves[1].len(), n as usize);
    let (k, row) = halves
        .iter()
        .enumerate()
        .find_map(|(k, half)| half.iter().position(|s| s.2 > 8.0).map(|row| (k, row)))
        .unwrap();
    let (chr, pos, p) = halves[k][row];
    let config = manhattan_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series(), scale);
        save(&format!("manhattan-3m-{scale}x"), &img);
        let at = data_to_px(
            &chart,
            genome.locate(chr, pos).unwrap(),
            p,
            f64::from(scale),
        );
        let pixel = pixel_at(&img, at);
        assert!(
            if k == 0 {
                is_red(&pixel)
            } else {
                is_blue(&pixel)
            },
            "lead SNP ({scale}x)"
        );
        let id = if k == 0 { "odd" } else { "even" };
        assert_eq!(
            pick(&mut r, &config, &series(), scale, at),
            Some((id.into(), row)),
            "{scale}x"
        );
    }
}
