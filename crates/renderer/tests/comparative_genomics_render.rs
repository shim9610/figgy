//! Comparative genomics and splicing views (#668, #670) built from
//! existing series, as `examples/comparative_genomics.rs` builds them:
//! ribbons (#649) on a circular genomic axis holding two genomes (a
//! synteny plot), and splice-junction arcs whose lanes come from a column
//! over a coverage fill on a genomic window (a sashimi plot). The parts
//! are tested on their own in `ribbon_render.rs` and `genomic_render.rs`;
//! these tests pin that they compose, at 1x and 2x, and that a junction
//! picks and steps as a ribbon link.
#![cfg(all(feature = "ribbon", not(target_arch = "wasm32")))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, RED, data_to_px, export, is_blue, is_red_soft as is_red, pixel_at,
    renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{DataLineStyleConfig, LineFill, PointSizeMap, XySeries};
use renderer::genomic::{
    GenomicAxis, GenomicCompression, GenomicInterval, GenomicRow, GenomicRowScale, GenomicSegment,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    ArcSide, Chart, Color, ColumnSource, Config, DataRenderType, PolarInterpolation, PolarOptions,
    Renderer, RibbonEnd, RibbonLane, RibbonMode, RibbonSeries, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const GREEN: Color = Color::new(0.0, 0.6, 0.0, 1.0);

fn is_green(p: &[u8]) -> bool {
    p[3] > 180 && p[1] > 110 && p[0] < 60 && p[2] < 60
}

/// A chart with no grid, legend, axis ink or labels, so the only ink is
/// the series.
fn bare_config() -> Config {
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
    config
}

fn add(r: &mut Renderer, columns: &[(&str, &dyn ColumnSource)]) {
    r.add_columns(columns).expect("upload");
}

/// Genome A (two chromosomes) then genome B (two), on one axis.
fn two_genomes() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("A1", 300.0),
        GenomicSegment::new("A2", 200.0),
        GenomicSegment::new("B1", 260.0),
        GenomicSegment::new("B2", 240.0),
    ])
    .with_gap_fraction(0.2)
}

/// A circular synteny plot: the ring as a thick line along each
/// chromosome at radius 97 (green), and one block from A1 100..140 to B2
/// 60..100 (red) through the centre. Each block end lies in its own
/// genome's chromosome on the rim, the ring follows the circle inside each
/// chromosome, and the gap between two chromosomes has no ring ink.
#[test]
fn a_circular_synteny_plot_places_blocks_in_both_genomes() {
    let mut r = renderer();
    let genomic = two_genomes();
    let nan = f64::NAN;
    add(
        &mut r,
        &[
            (
                "ring.x",
                &vec![
                    0.0, 300.0, nan, 0.0, 200.0, nan, 0.0, 260.0, nan, 0.0, 240.0,
                ],
            ),
            (
                "ring.y",
                &vec![
                    97.0, 97.0, nan, 97.0, 97.0, nan, 97.0, 97.0, nan, 97.0, 97.0,
                ],
            ),
            ("ring.seg", &vec![0u32, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3]),
            ("a0", &vec![100.0]),
            ("a1", &vec![140.0]),
            ("aseg", &vec![0u32]),
            ("b0", &vec![60.0]),
            ("b1", &vec![100.0]),
            ("bseg", &vec![3u32]),
        ],
    );
    let ring = SeriesConfig::new(
        "ring",
        "ring.x",
        "ring.y",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(GREEN)
                .with_line_width(6.0),
        )),
    )
    .with_x_segment_column(Some("ring.seg".into()));
    let end = |from: &str, to: &str, seg: &str| {
        RibbonEnd::new(from, Some(to.into()), RibbonLane::Fixed(92.0))
            .with_segment(Some(seg.into()))
    };
    let block = SeriesConfig::of_kind(
        "block",
        "",
        "",
        DataRenderType::Ribbon(RibbonSeries::new(
            end("a0", "a1", "aseg"),
            end("b0", "b1", "bseg"),
            RibbonMode::Band,
            RED,
        )),
    );
    let mut config = bare_config();
    let mut polar = PolarOptions::default();
    polar.interpolation = PolarInterpolation::Arc { pieces: 64 };
    config.set_polar(Some(polar));
    let (min, max) = genomic.full_range();
    config.bottom_x.min = min;
    config.bottom_x.max = max;
    config.bottom_x.genomic = Some(genomic.clone());
    config.left_y.min = 0.0;
    config.left_y.max = 100.0;
    let chart = Chart::new(config);
    let series = [ring, block];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("synteny-circos-{scale}x"), &img);
        let scaled = chart.config().scaled(scale);
        let g = scaled.polar_geometry().unwrap();
        let map = scaled.polar_angle_map().unwrap();
        let at = |value: f64, radius: f64| {
            let angle = map.screen_angle(value);
            let radius = f64::from(g.radius) * radius / 100.0;
            (
                f64::from(g.center[0]) + angle.cos() * radius,
                f64::from(g.center[1]) - angle.sin() * radius,
            )
        };
        // The block's ends, just inside their lane, in A1 and in B2.
        for (segment, position, what) in [(0, 120.0, "A1 end"), (3, 80.0, "B2 end")] {
            let value = genomic.locate(segment, position).unwrap();
            assert!(
                is_red(&pixel_at(&img, at(value, 89.0))[..]),
                "{what} at {scale}x"
            );
        }
        // The block's ends are not at the bare positions' angles.
        assert!(
            !is_red(&pixel_at(&img, at(80.0, 89.0))[..]),
            "bare at {scale}x"
        );
        // The ring: on the circle at each chromosome's middle and a third
        // of the way in, where a chord between its ends would pass inside.
        for (segment, length) in [(0u32, 300.0), (1, 200.0), (2, 260.0), (3, 240.0)] {
            for position in [length / 3.0, length / 2.0] {
                let value = genomic.locate(segment, position).unwrap();
                assert!(
                    is_green(&pixel_at(&img, at(value, 97.0))[..]),
                    "ring {segment} {position} at {scale}x"
                );
            }
        }
        // The gap between A2 and B1: no ring.
        let gap = (genomic.locate(1, 200.0).unwrap() + genomic.locate(2, 0.0).unwrap()) / 2.0;
        assert!(
            !is_green(&pixel_at(&img, at(gap, 97.0))[..]),
            "gap at {scale}x"
        );
    }
}

/// The sashimi window: segment 1 (chr2), 1,000..3,000.
fn window() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 5_000.0),
        GenomicSegment::new("chr2", 4_000.0),
    ])
}

/// The junctions' donor, acceptor and baseline (the coverage there).
const JUNCTIONS: [(f64, f64, f64); 3] = [
    (1_300.0, 1_700.0, 40.0),
    (1_300.0, 2_500.0, 20.0),
    (1_900.0, 2_500.0, 30.0),
];
/// The arcs' curvature.
const CURVATURE: f32 = 0.4;

fn upload_sashimi(r: &mut Renderer) {
    let position: Vec<f64> = (0..200).map(|k| 1_000.0 + 10.0 * f64::from(k)).collect();
    let depth: Vec<f64> = position
        .iter()
        .map(|&p| {
            if (1_100.0..1_300.0).contains(&p)
                || (1_700.0..1_900.0).contains(&p)
                || (2_500.0..2_800.0).contains(&p)
            {
                40.0
            } else {
                1.0
            }
        })
        .collect();
    let n = position.len();
    add(
        r,
        &[
            ("cov.pos", &position),
            ("cov.depth", &depth),
            ("cov.chr", &vec![1u32; n]),
            ("jx.donor", &JUNCTIONS.map(|j| j.0).to_vec()),
            ("jx.acceptor", &JUNCTIONS.map(|j| j.1).to_vec()),
            ("jx.base", &JUNCTIONS.map(|j| j.2).to_vec()),
            ("jx.count", &vec![200.0, 20.0, 120.0]),
            ("jx.chr", &vec![1u32; JUNCTIONS.len()]),
        ],
    );
}

fn sashimi_series() -> [SeriesConfig; 2] {
    let coverage = SeriesConfig::new(
        "coverage",
        "cov.pos",
        "cov.depth",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(RED)
                .with_line_width(1.0)
                .with_fill(Some(LineFill::ToBaseline(0.0)))
                .with_fill_color(Some(RED)),
        )),
    )
    .with_x_segment_column(Some("cov.chr".into()));
    let end = |column: &str| {
        RibbonEnd::new(column, None, RibbonLane::Column("jx.base".into()))
            .with_segment(Some("jx.chr".into()))
    };
    let arcs = SeriesConfig::of_kind(
        "junctions",
        "",
        "",
        DataRenderType::Ribbon(
            RibbonSeries::new(
                end("jx.donor"),
                end("jx.acceptor"),
                RibbonMode::Stroke,
                BLUE,
            )
            .with_arc_side(ArcSide::Positive)
            .with_curvature(Some(CURVATURE))
            .with_weight(Some("jx.count".into()))
            .with_size_map(Some(PointSizeMap::new("jx.count", 0.0, 200.0, 1.0, 6.0))),
        ),
    );
    [coverage, arcs]
}

fn sashimi_config() -> Config {
    let genomic = window();
    let mut config = bare_config();
    config.bottom_x.min = genomic.locate(1, 1_000.0).unwrap();
    config.bottom_x.max = genomic.locate(1, 3_000.0).unwrap();
    config.bottom_x.genomic = Some(genomic);
    config.left_y.min = 0.0;
    config.left_y.max = 100.0;
    config
}

/// The top of junction `k`'s arc, in canvas pixels: an arc between ends on
/// one lane is a cubic whose control points stand the curvature's
/// fraction of the span off the lane, so its middle is three quarters of
/// that above the lane, half way between its ends.
fn apex(chart: &Chart, k: usize, scale: f64) -> (f64, f64) {
    let genomic = window();
    let (donor, acceptor, base) = JUNCTIONS[k];
    let p = data_to_px(chart, genomic.locate(1, donor).unwrap(), base, scale);
    let q = data_to_px(chart, genomic.locate(1, acceptor).unwrap(), base, scale);
    let lift = 0.75 * f64::from(CURVATURE) * (q.0 - p.0).abs();
    ((p.0 + q.0) / 2.0, p.1 - lift)
}

/// Each junction's arc rises from its own baseline column over the
/// coverage, between its donor and acceptor in chr2 (not at the bare
/// positions), at 1x and 2x; the coverage fills under it.
#[test]
fn junction_arcs_rise_from_their_baselines_in_the_window() {
    let mut r = renderer();
    upload_sashimi(&mut r);
    let chart = Chart::new(sashimi_config());
    let series = sashimi_series();
    let genomic = window();
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("sashimi-{scale}x"), &img);
        for k in 0..JUNCTIONS.len() {
            let top = apex(&chart, k, s);
            assert!(is_blue(&pixel_at(&img, top)[..]), "arc {k} at {scale}x");
            // Above the apex, outside every arc: no stroke.
            assert!(
                !is_blue(&pixel_at(&img, (top.0, top.1 - 12.0 * s))[..]),
                "above arc {k} at {scale}x"
            );
        }
        // An arc leaves its donor at its baseline.
        let (donor, _, base) = JUNCTIONS[0];
        let at = data_to_px(&chart, genomic.locate(1, donor).unwrap(), base, s);
        assert!(is_blue(&pixel_at(&img, (at.0 + 1.0, at.1 - 2.0 * s))[..]));
        // The coverage fills an exon.
        let exon = data_to_px(&chart, genomic.locate(1, 1_200.0).unwrap(), 20.0, s);
        assert!(is_red(&pixel_at(&img, exon)[..]), "coverage at {scale}x");
    }
}

/// A click on a junction's arc picks that junction (its row in the
/// junction columns), on the arc and not over the coverage; stepping
/// walks the junctions in row order.
#[test]
fn a_junction_picks_and_steps_as_a_link() {
    let mut r = renderer();
    upload_sashimi(&mut r);
    let config = sashimi_config();
    let chart = Chart::new(config.clone());
    let series = sashimi_series();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
        for k in 0..JUNCTIONS.len() {
            let top = apex(&chart, k, f64::from(scale));
            let request = renderer::GpuPickRequest::new(
                [top.0 as f32, top.1 as f32],
                Rect {
                    x: 0,
                    y: 0,
                    width: (WIDTH as f32 * scale) as u32,
                    height: (HEIGHT as f32 * scale) as u32,
                },
                scale,
                4.0,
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
            match hit {
                Some(renderer::PickedData::HistogramBin {
                    series_id,
                    bin_index,
                    ..
                }) => {
                    assert_eq!(
                        (series_id.as_str(), bin_index),
                        ("junctions", k),
                        "{scale}x"
                    )
                }
                other => panic!("junction {k} at {scale}x picked {other:?}"),
            }
        }
        r.chart_mut(id).unwrap().remove().unwrap();
    }
    let len = |id: &str| id.starts_with("jx.").then_some(JUNCTIONS.len());
    let mut stepped = config;
    stepped.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "junctions".into(),
                bin_index: 0,
                half: None,
            }]),
        );
    for k in [1usize, 2] {
        assert_eq!(stepped.step_selection(&series, 1, 0, len), Ok(true));
        assert!(matches!(
            stepped.picked_data.as_ref().unwrap().refs[0],
            PickedDataRef::HistogramBin { bin_index, .. } if bin_index == k
        ));
    }
}

/// Rule 10: a column-backed sashimi has no count limit. 200,000 junctions
/// over a million coverage bins draw; the last junction's arc is drawn
/// where its rows place it.
#[test]
fn two_hundred_thousand_junctions_over_a_million_bins_draw() {
    let mut r = renderer();
    let bins = 1_000_000usize;
    let position: Vec<f64> = (0..bins).map(|k| 1_000.0 + 0.002 * k as f64).collect();
    let depth: Vec<f64> = (0..bins).map(|k| 1.0 + (k % 7) as f64).collect();
    let junctions = 200_000usize;
    let mut donor: Vec<f64> = (0..junctions).map(|k| 1_050.0 + (k % 900) as f64).collect();
    let mut acceptor: Vec<f64> = donor.iter().map(|d| d + 20.0).collect();
    // The last junction: the test's three junction 1 (1,300..2,500).
    *donor.last_mut().unwrap() = JUNCTIONS[1].0;
    *acceptor.last_mut().unwrap() = JUNCTIONS[1].1;
    let mut base = vec![10.0; junctions];
    *base.last_mut().unwrap() = JUNCTIONS[1].2;
    add(
        &mut r,
        &[
            ("cov.pos", &position),
            ("cov.depth", &depth),
            ("cov.chr", &vec![1u32; bins]),
            ("jx.donor", &donor),
            ("jx.acceptor", &acceptor),
            ("jx.base", &base),
            ("jx.count", &vec![200.0; junctions]),
            ("jx.chr", &vec![1u32; junctions]),
        ],
    );
    let chart = Chart::new(sashimi_config());
    let img = export(&mut r, &chart, &sashimi_series(), 1.0);
    save("sashimi-scale", &img);
    assert!(is_blue(&pixel_at(&img, apex(&chart, 1, 1.0))[..]));
}

/// Genome B (B1, B2) in row 0 and genome A (A1, A2) in row 1 of one
/// stacked axis (#668).
fn stacked_genomes() -> GenomicAxis {
    two_genomes().with_rows(Some(
        vec![
            GenomicRow::new("genome B", vec![2u32, 3]),
            GenomicRow::new("genome A", vec![0u32, 1]),
        ]
        .into(),
    ))
}

/// One block from A2 50..100 (row 1) to B1 100..150 (row 0), between
/// lanes 0.9 and 0.1.
fn stacked_block(r: &mut Renderer) -> SeriesConfig {
    add(
        r,
        &[
            ("a0", &vec![50.0]),
            ("a1", &vec![100.0]),
            ("aseg", &vec![1u32]),
            ("b0", &vec![100.0]),
            ("b1", &vec![150.0]),
            ("bseg", &vec![2u32]),
        ],
    );
    let end = |from: &str, to: &str, seg: &str, lane: f64| {
        RibbonEnd::new(from, Some(to.into()), RibbonLane::Fixed(lane))
            .with_segment(Some(seg.into()))
    };
    SeriesConfig::of_kind(
        "block",
        "",
        "",
        DataRenderType::Ribbon(RibbonSeries::new(
            end("a0", "a1", "aseg", 0.9),
            end("b0", "b1", "bseg", 0.1),
            RibbonMode::Band,
            RED,
        )),
    )
}

fn stacked_config(genomic: &GenomicAxis) -> Config {
    let mut config = bare_config();
    let (min, max) = genomic.full_range();
    config.bottom_x.min = min;
    config.bottom_x.max = max;
    config.bottom_x.genomic = Some(genomic.clone());
    config.left_y.min = -0.2;
    config.left_y.max = 1.2;
    config
}

/// #668: each end of a block lies in its own row's segment, placed from
/// that row's start, at 1x and 2x; a block end is not where the segment
/// would be on one unstacked axis.
#[test]
fn stacked_rows_place_each_block_end_in_its_row() {
    let mut r = renderer();
    let genomic = stacked_genomes();
    let block = stacked_block(&mut r);
    let chart = Chart::new(stacked_config(&genomic));
    let series = [block];
    // Each row starts at 0: B1 is the first segment of row 0, A2 the
    // second of row 1.
    assert_eq!(genomic.locate(2, 125.0), Some(125.0));
    let a2 = genomic.locate(1, 75.0).unwrap();
    assert!(a2 > 300.0, "A2 follows A1 in its row");
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("synteny-rows-{scale}x"), &img);
        let px = |x: f64, y: f64| pixel_at(&img, data_to_px(&chart, x, y, f64::from(scale)));
        assert!(is_red(&px(a2, 0.87)[..]), "A2 end at {scale}x");
        assert!(is_red(&px(125.0, 0.13)[..]), "B1 end at {scale}x");
        // On one unstacked axis B1 would start after A1 and A2.
        let unstacked = two_genomes().locate(2, 125.0).unwrap();
        assert!(
            !is_red(&px(unstacked, 0.13)[..]),
            "B1 is not at its unstacked place at {scale}x"
        );
    }
}

/// Genome B half as long as genome A, its rows filled to one width
/// (#668, `GenomicRowScale::Fill`).
fn filled_genomes() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("A1", 300.0),
        GenomicSegment::new("A2", 200.0),
        GenomicSegment::new("B1", 130.0),
        GenomicSegment::new("B2", 120.0),
    ])
    .with_gap_fraction(0.2)
    .with_rows(Some(
        vec![
            GenomicRow::new("genome B", vec![2u32, 3]),
            GenomicRow::new("genome A", vec![0u32, 1]),
        ]
        .into(),
    ))
}

/// #668: filled rows stretch the short genome to the long one's width.
/// B's last base pair ends where A's does, a block end on B1 lies at its
/// stretched place and not at its shared-scale place, at 1x and 2x; it
/// picks as its row, the axis round trips, and filled rows refuse a
/// compression.
#[test]
fn filled_rows_stretch_each_genome_to_the_axis() {
    let mut r = renderer();
    let shared = filled_genomes();
    let genomic = shared.clone().with_row_scale(GenomicRowScale::Fill);
    let ends = |axis: &GenomicAxis| {
        axis.starts()
            .map(|drawn| drawn.end())
            .fold(0.0f64, f64::max)
    };
    assert!((ends(&genomic) - ends(&shared)).abs() < 1e-9);
    let b2_end = genomic.locate(3, 120.0).unwrap();
    let a2_end = genomic.locate(1, 200.0).unwrap();
    assert!((b2_end - a2_end).abs() < 1e-9, "{b2_end} vs {a2_end}");
    // B1 125 is as many times further along as genome A is longer.
    let stretch = shared.locate(1, 200.0).unwrap() / shared.locate(3, 120.0).unwrap();
    assert!(stretch > 1.8);
    let filled = genomic.locate(2, 125.0).unwrap();
    assert!((filled - stretch * shared.locate(2, 125.0).unwrap()).abs() < 1e-9);
    // Row axes read the same stretch.
    let row = genomic.row_axis(0).unwrap();
    assert_eq!(row.locate(2, 125.0), Some(filled));
    assert_eq!(
        row.resolve(filled).map(|(s, p)| (s, p.round())),
        Some((2, 125.0))
    );

    add(
        &mut r,
        &[
            ("a0", &vec![50.0]),
            ("a1", &vec![100.0]),
            ("aseg", &vec![1u32]),
            ("b0", &vec![100.0]),
            ("b1", &vec![125.0]),
            ("bseg", &vec![2u32]),
        ],
    );
    let end = |from: &str, to: &str, seg: &str, lane: f64| {
        RibbonEnd::new(from, Some(to.into()), RibbonLane::Fixed(lane))
            .with_segment(Some(seg.into()))
    };
    let block = SeriesConfig::of_kind(
        "block",
        "",
        "",
        DataRenderType::Ribbon(RibbonSeries::new(
            end("a0", "a1", "aseg", 0.9),
            end("b0", "b1", "bseg", 0.1),
            RibbonMode::Band,
            RED,
        )),
    );
    let config = stacked_config(&genomic);
    let chart = Chart::new(config.clone());
    let series = [block];
    let b_mid = genomic.locate(2, 112.5).unwrap();
    let shared_mid = shared.locate(2, 112.5).unwrap();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("synteny-rows-filled-{scale}x"), &img);
        let px = |x: f64, y: f64| pixel_at(&img, data_to_px(&chart, x, y, f64::from(scale)));
        assert!(is_red(&px(b_mid, 0.13)[..]), "B1 end stretched at {scale}x");
        assert!(
            !is_red(&px(shared_mid, 0.13)[..]),
            "B1 end not at its shared place at {scale}x"
        );
    }

    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
    let at = data_to_px(&chart, b_mid, 0.13, 1.0);
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        2.0,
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
    assert!(
        matches!(&hit, Some(renderer::PickedData::HistogramBin { series_id, bin_index: 0, .. }) if series_id == "block"),
        "{hit:?}"
    );

    let json = serde_json::to_string(&config).unwrap();
    assert!(json.contains("\"row_scale\":\"Fill\""), "{json}");
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back, config);
    assert!(
        !serde_json::to_string(&stacked_config(&shared))
            .unwrap()
            .contains("row_scale")
    );
    let compressed =
        genomic.with_compress(Some(GenomicCompression::new(vec![GenomicInterval::new(
            0, 10.0, 20.0,
        )])));
    assert!(compressed.validate().is_err());
}

/// #668: a stacked axis survives a JSON round trip, a line on it is
/// refused by name, and so is a stacked y axis.
#[test]
fn stacked_rows_round_trip_and_refuse_lines() {
    let genomic = stacked_genomes();
    let config = stacked_config(&genomic);
    let json = serde_json::to_string(&config).unwrap();
    assert!(json.contains("\"rows\""));
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back, config);

    let mut r = renderer();
    add(
        &mut r,
        &[
            ("lx", &vec![0.0, 100.0]),
            ("ly", &vec![0.0, 0.0]),
            ("ls", &vec![2u32, 2]),
        ],
    );
    let line = SeriesConfig::new(
        "line",
        "lx",
        "ly",
        DataRenderType::Xy(XySeries::line(DataLineStyleConfig::new())),
    )
    .with_x_segment_column(Some("ls".into()));
    let error = r.register_chart(config.clone(), vec![line]).unwrap_err();
    assert!(
        format!("{error}").contains("not drawn on a genomic axis with rows"),
        "{error}"
    );
    let mut y = config;
    y.left_y.genomic = y.bottom_x.genomic.take();
    assert!(r.register_chart(y, Vec::new()).is_err());
}

/// #668, rule 10: a thousand rows of a hundred scaffolds each, and a
/// block from each row's first scaffold to the next row's 51st, draw.
#[test]
fn a_thousand_stacked_rows_draw() {
    let mut r = renderer();
    let rows = 1_000u32;
    let per = 100u32;
    let segments: Vec<GenomicSegment> = (0..rows * per)
        .map(|k| GenomicSegment::new(format!("s{k}"), 10.0 + f64::from(k % 7)))
        .collect();
    let row_list: Vec<GenomicRow> = (0..rows)
        .map(|r| {
            GenomicRow::new(
                format!("g{r}"),
                (r * per..(r + 1) * per).collect::<Vec<u32>>(),
            )
        })
        .collect();
    let genomic = GenomicAxis::new(segments).with_rows(Some(row_list.into()));
    let links = (rows - 1) as usize;
    // Every link spans the whole stack, so the overlapping bands make ink
    // at any pixel size of a row.
    let lane0 = vec![0.0; links];
    let lane1 = vec![f64::from(rows) - 1.0; links];
    add(
        &mut r,
        &[
            ("s0", &vec![0.0; links]),
            ("s1", &vec![5.0; links]),
            (
                "sseg",
                &(0..rows - 1).map(|k| k * per).collect::<Vec<u32>>(),
            ),
            ("t0", &vec![2.0; links]),
            ("t1", &vec![8.0; links]),
            (
                "tseg",
                &(1..rows).map(|k| k * per + 50).collect::<Vec<u32>>(),
            ),
            ("l0", &lane0),
            ("l1", &lane1),
        ],
    );
    let end = |from: &str, to: &str, seg: &str, lane: &str| {
        RibbonEnd::new(from, Some(to.into()), RibbonLane::Column(lane.into()))
            .with_segment(Some(seg.into()))
    };
    let series = [SeriesConfig::of_kind(
        "links",
        "",
        "",
        DataRenderType::Ribbon(RibbonSeries::new(
            end("s0", "s1", "sseg", "l0"),
            end("t0", "t1", "tseg", "l1"),
            RibbonMode::Band,
            RED,
        )),
    )];
    let mut config = stacked_config(&genomic);
    config.left_y.min = -0.5;
    config.left_y.max = f64::from(rows) - 0.5;
    let chart = Chart::new(config);
    let img = export(&mut r, &chart, &series, 1.0);
    let red = img.rgba.chunks_exact(4).filter(|p| is_red(p)).count();
    assert!(red > 0, "the links draw");
}

/// The sashimi window with its introns squeezed (#670): chr2's three
/// exons kept, every other span drawn 10% of the 700 kept bp wide.
fn compressed_window() -> GenomicAxis {
    window().with_compress(Some(
        GenomicCompression::new(vec![
            GenomicInterval::new(1, 1_100.0, 1_300.0),
            GenomicInterval::new(1, 1_700.0, 1_900.0),
            GenomicInterval::new(1, 2_500.0, 2_800.0),
        ])
        .with_squeezed_fraction(0.1),
    ))
}

/// #670: on a compressed axis the coverage fill, the junction arcs and the
/// exons' range bars all land through the compression, at 1x and 2x: an
/// exon keeps its base pairs at full scale, an intron is narrow, and
/// nothing is drawn where the bare positions would be.
#[test]
fn compressed_introns_draw_every_series_through_the_compression() {
    let mut r = renderer();
    upload_sashimi(&mut r);
    add(
        &mut r,
        &[
            ("ex.lane", &vec![90.0; 3]),
            ("ex.start", &vec![1_100.0, 1_700.0, 2_500.0]),
            ("ex.end", &vec![1_300.0, 1_900.0, 2_800.0]),
            ("ex.chr", &vec![1u32; 3]),
        ],
    );
    let genomic = compressed_window();
    let mut config = sashimi_config();
    config.bottom_x.min = genomic.locate(1, 1_000.0).unwrap();
    config.bottom_x.max = genomic.locate(1, 3_000.0).unwrap();
    config.bottom_x.genomic = Some(genomic.clone());
    config.set_bar_groups(Some(
        renderer::data_config::BarGroups::new()
            .with_direction(renderer::data_config::CategoryBarDirection::Horizontal)
            .with_group_width(4.0)
            .with_bar_gap(0.0),
    ));
    let chart = Chart::new(config);
    let mut series = sashimi_series().to_vec();
    series.push(
        SeriesConfig::new(
            "exons",
            "ex.lane",
            "ex.end",
            DataRenderType::RangeBars(
                renderer::data_config::RangeBarSeries::new(GREEN, "ex.start")
                    .with_slot_width(Some(1.0)),
            ),
        )
        .with_x_segment_column(Some("ex.chr".into())),
    );
    // An exon keeps its 200 bp; the 400 bp intron after it is 70 wide.
    let exon = genomic.locate(1, 1_300.0).unwrap() - genomic.locate(1, 1_100.0).unwrap();
    let intron = genomic.locate(1, 1_700.0).unwrap() - genomic.locate(1, 1_300.0).unwrap();
    assert!((exon - 200.0).abs() < 1e-9 && (intron - 70.0).abs() < 1e-9);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("sashimi-compressed-{scale}x"), &img);
        let px = |p: f64, y: f64| {
            pixel_at(
                &img,
                data_to_px(&chart, genomic.locate(1, p).unwrap(), y, s),
            )
        };
        // Each exon's coverage and bar, at its compressed place.
        for p in [1_200.0, 1_800.0, 2_650.0] {
            assert!(is_red(&px(p, 20.0)[..]), "coverage at {p}, {scale}x");
            assert!(is_green(&px(p, 90.0)[..]), "exon bar at {p}, {scale}x");
        }
        // The squeezed intron between two exons carries no bar.
        assert!(!is_green(&px(1_500.0, 90.0)[..]), "intron at {scale}x");
        // The first junction's arc, from 1,300 to 1,700 on its baseline,
        // peaks over its compressed middle.
        let (donor, acceptor, base) = JUNCTIONS[0];
        let p = data_to_px(&chart, genomic.locate(1, donor).unwrap(), base, s);
        let q = data_to_px(&chart, genomic.locate(1, acceptor).unwrap(), base, s);
        let lift = 0.75 * f64::from(CURVATURE) * (q.0 - p.0).abs();
        assert!(
            is_blue(&pixel_at(&img, ((p.0 + q.0) / 2.0, p.1 - lift))[..]),
            "arc at {scale}x"
        );
        // Without the compression the third exon would be far right of
        // where it is drawn; there is no bar there.
        let bare = window().locate(1, 2_650.0).unwrap();
        if bare < chart.config().bottom_x.max {
            let at = data_to_px(&chart, bare, 90.0, s);
            assert!(!is_green(&pixel_at(&img, at)[..]), "bare place at {scale}x");
        }
    }
}

/// #670: a pick on a compressed axis finds each junction's arc at its
/// compressed apex (the compressed pick kernels), at 1x and 2x, and a
/// dashed coverage line measures its dashes through the compression (the
/// compressed dash scan): its ink stays over the exons.
#[test]
fn compressed_junctions_pick_and_dash_through_the_compression() {
    let mut r = renderer();
    upload_sashimi(&mut r);
    let genomic = compressed_window();
    let mut config = sashimi_config();
    config.bottom_x.min = genomic.locate(1, 1_000.0).unwrap();
    config.bottom_x.max = genomic.locate(1, 3_000.0).unwrap();
    config.bottom_x.genomic = Some(genomic.clone());
    let chart = Chart::new(config.clone());
    let mut series = sashimi_series();
    if let DataRenderType::Xy(xy) = &mut series[0].render_type
        && let Some(line) = xy.line.as_mut()
    {
        line.line_style = renderer::line::LineStylePreset::Dash;
        line.line_width = 3.0;
        line.fill = None;
    }
    let compressed_apex = |k: usize, scale: f64| {
        let (donor, acceptor, base) = JUNCTIONS[k];
        let p = data_to_px(&chart, genomic.locate(1, donor).unwrap(), base, scale);
        let q = data_to_px(&chart, genomic.locate(1, acceptor).unwrap(), base, scale);
        let lift = 0.75 * f64::from(CURVATURE) * (q.0 - p.0).abs();
        ((p.0 + q.0) / 2.0, p.1 - lift)
    };
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("sashimi-compressed-dashed-{scale}x"), &img);
        // Some red dash ink over the exon at 2,500-2,800 bp.
        let red = (0..30).any(|k| {
            let at = data_to_px(
                &chart,
                genomic.locate(1, 2_510.0 + 10.0 * f64::from(k)).unwrap(),
                40.0,
                s,
            );
            is_red(&pixel_at(&img, at)[..])
        });
        assert!(red, "dashed coverage over the third exon at {scale}x");
        let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
        for k in 0..JUNCTIONS.len() {
            let top = compressed_apex(k, s);
            let request = renderer::GpuPickRequest::new(
                [top.0 as f32, top.1 as f32],
                Rect {
                    x: 0,
                    y: 0,
                    width: (WIDTH as f32 * scale) as u32,
                    height: (HEIGHT as f32 * scale) as u32,
                },
                scale,
                4.0,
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
            match hit {
                Some(renderer::PickedData::HistogramBin {
                    series_id,
                    bin_index,
                    ..
                }) => assert_eq!(
                    (series_id.as_str(), bin_index),
                    ("junctions", k),
                    "{scale}x"
                ),
                other => panic!("compressed junction {k} at {scale}x picked {other:?}"),
            }
        }
        r.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// #670: the ticks inside a compressed segment stand only in kept
/// intervals and print base pairs, and a compressed axis survives a JSON
/// round trip.
#[test]
fn compressed_ticks_print_base_pairs_and_round_trip() {
    let genomic = compressed_window();
    let mut config = sashimi_config();
    config.bottom_x.min = genomic.locate(1, 1_000.0).unwrap();
    config.bottom_x.max = genomic.locate(1, 3_000.0).unwrap();
    config.bottom_x.genomic = Some(genomic.clone());
    let ticks: Vec<f64> = renderer::tick::major_ticks(&config.bottom_x).collect();
    assert!(!ticks.is_empty());
    let start = genomic.locate(1, 0.0).unwrap();
    for t in ticks {
        let position = genomic.expand_position(1, t - start);
        assert!(genomic.is_kept(1, position), "tick at {position} bp");
    }
    let json = serde_json::to_string(&config).unwrap();
    assert!(json.contains("\"compress\""));
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back, config);
}
