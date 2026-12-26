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
use renderer::genomic::{GenomicAxis, GenomicSegment};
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
