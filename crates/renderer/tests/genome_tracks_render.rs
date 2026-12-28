//! Genome browser tracks (#665) through the public renderer API: a window
//! inside one chromosome of a genomic x axis (#645), whose ticks walk base
//! pairs in that chromosome, over a gene track (exons as range bars,
//! introns as a line, strand arrows as markers, lanes from the host) and a
//! coverage track in a subplot that follows the same x. The tracks are
//! existing series; the tests pin that they compose, and that the
//! position labels draw, hit, drag, fit and round-trip as tick labels do.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, data_to_px, export, is_blue, is_green, is_magenta, is_red, pixel_at,
    renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, DataLineStyleConfig, DataRenderType, DataScatterStyleConfig,
    RangeBarSeries, ScatterShape, XySeries,
};
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::layout::{ChartArea, NudgeResult, Rect, RectF, Side};
use renderer::sink::{Border, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use renderer::{
    AxisLabelElement, CellRef, Chart, Color, ColorBarOptions, Config, CpuTextMeasure, Draggable,
    HitMap, Renderer, Selectable, SeriesConfig, Subplot,
};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
/// Chromosome 2's window, in base pairs.
const WINDOW: (f64, f64) = (0.5e6, 0.9e6);

fn genome() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 1.0e6),
        GenomicSegment::new("chr2", 2.0e6),
    ])
}

/// Drawn coordinate of `pos` base pairs into chromosome 2.
fn chr2(pos: f64) -> f64 {
    genome().locate(1, pos).unwrap()
}

/// A panel at `y` over the window of chromosome 2, with no grid, legend
/// or axis ink, so the only ink is the series.
fn panel(y: u32, y_range: (f64, f64)) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y,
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
    config.bottom_x.genomic = Some(genome());
    config.bottom_x.min = chr2(WINDOW.0);
    config.bottom_x.max = chr2(WINDOW.1);
    config.left_y.min = y_range.0;
    config.left_y.max = y_range.1;
    config
}

/// The gene track: lanes 0 and 1, exons 0.5 of a lane tall.
fn genes_config() -> Config {
    let mut config = panel(0, (-0.5, 1.5));
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.5)
            .with_bar_gap(0.0),
    ));
    config
}

/// (lane, exons, forward, arrow position) of the two genes.
type Gene = (f64, [(f64, f64); 2], bool, f64);
const GENES: [Gene; 2] = [
    (1.0, [(0.52e6, 0.54e6), (0.60e6, 0.62e6)], true, 0.57e6),
    (0.0, [(0.58e6, 0.60e6), (0.78e6, 0.80e6)], false, 0.69e6),
];
/// The coverage: 1 kb bins over the window, depth 4, 12 or 16.
fn depth(k: usize) -> f64 {
    [4.0, 12.0, 16.0][(k / 40) % 3]
}
const BINS: usize = 400;

fn upload(r: &mut Renderer) {
    let mut exon = (Vec::new(), Vec::new(), Vec::new());
    let mut intron = (Vec::new(), Vec::new());
    for &(lane, exons, ..) in &GENES {
        for (from, to) in exons {
            exon.0.push(lane);
            exon.1.push(from);
            exon.2.push(to);
        }
        intron.0.extend([exons[0].0, exons[1].1, f64::NAN]);
        intron.1.extend([lane, lane, f64::NAN]);
    }
    let arrows = [true, false].map(|forward| {
        let gene = GENES.iter().find(|g| g.2 == forward).unwrap();
        (vec![gene.3], vec![gene.0])
    });
    let positions: Vec<f64> = (0..BINS)
        .map(|k| WINDOW.0 + (k as f64 + 0.5) * 1.0e3)
        .collect();
    let depths: Vec<f64> = (0..BINS).map(depth).collect();
    let chr = |n: usize| vec![1u32; n];
    let columns: [(&str, &dyn renderer::ColumnSource); 13] = [
        ("exon.lane", &exon.0),
        ("exon.start", &exon.1),
        ("exon.end", &exon.2),
        ("exon.chr", &chr(exon.0.len())),
        ("intron.x", &intron.0),
        ("intron.y", &intron.1),
        ("intron.chr", &chr(intron.0.len())),
        ("arrow.x.0", &arrows[0].0),
        ("arrow.y.0", &arrows[0].1),
        ("arrow.x.1", &arrows[1].0),
        ("arrow.y.1", &arrows[1].1),
        ("arrow.chr", &chr(1)),
        ("cov.chr", &chr(BINS)),
    ];
    for (id, column) in columns {
        r.add_column(id, column).unwrap();
    }
    r.add_column("cov.pos", &positions).unwrap();
    r.add_column("cov.depth", &depths).unwrap();
}

/// A 3 px line in `color`.
fn line(color: Color) -> DataRenderType {
    DataRenderType::Xy(XySeries::line(
        DataLineStyleConfig::new()
            .with_line_color(color)
            .with_line_width(3.0),
    ))
}

fn gene_series() -> Vec<SeriesConfig> {
    let exons = SeriesConfig::new(
        "exons",
        "exon.lane",
        "exon.end",
        DataRenderType::RangeBars(
            RangeBarSeries::new(RED, "exon.start").with_slot_width(Some(1.0)),
        ),
    )
    .with_x_segment_column(Some("exon.chr".into()));
    let introns = SeriesConfig::new("introns", "intron.x", "intron.y", line(GREEN))
        .with_x_segment_column(Some("intron.chr".into()));
    let arrows = [
        ("forward", ScatterShape::TriangleRightFilled),
        ("reverse", ScatterShape::TriangleLeftFilled),
    ]
    .into_iter()
    .enumerate()
    .map(|(k, (id, shape))| {
        SeriesConfig::new(
            id,
            format!("arrow.x.{k}"),
            format!("arrow.y.{k}"),
            DataRenderType::Xy(XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_color(BLUE)
                    .with_point_shape(shape)
                    .with_point_size(12.0),
            )),
        )
        .with_x_segment_column(Some("arrow.chr".into()))
    });
    let mut all = vec![introns, exons];
    all.extend(arrows);
    all
}

fn coverage_series() -> SeriesConfig {
    SeriesConfig::new("coverage", "cov.pos", "cov.depth", line(MAGENTA))
        .with_x_segment_column(Some("cov.chr".into()))
}

/// The coverage panel below the gene panel, following its x.
fn coverage_config() -> Config {
    panel(HEIGHT, (0.0, 20.0))
}

/// The document: the gene track, the coverage track as its subplot.
fn document() -> Config {
    let mut config = genes_config();
    let mut track = Subplot::new(coverage_config(), &["coverage"]);
    track.link_x = Some(CellRef::Parent);
    config.subplots.push(track);
    config
}

fn all_series() -> Vec<SeriesConfig> {
    let mut all = gene_series();
    all.push(coverage_series());
    all
}

/// Every track's rows land at their positions in chromosome 2, in their
/// colours, at 1x and 2x: exons, the intron line between them, the strand
/// arrows and the coverage in the subplot.
#[test]
fn the_tracks_place_every_row_in_the_window() {
    let mut r = renderer();
    upload(&mut r);
    let chart = Chart::new(document());
    let genes = Chart::new(genes_config());
    let coverage = Chart::new(coverage_config());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &all_series()),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("genome-tracks-{scale}x"), &img);
        for &(lane, exons, _, arrow) in &GENES {
            for (from, to) in exons {
                let at = data_to_px(&genes, chr2((from + to) * 0.5), lane, s);
                assert!(is_red(&pixel_at(&img, at)), "exon {from} ({scale}x)");
            }
            // The intron between the first exon and the arrow.
            let gap = (exons[0].1 + arrow) * 0.5;
            let at = data_to_px(&genes, chr2(gap), lane, s);
            assert!(is_green(&pixel_at(&img, at)), "intron at {gap} ({scale}x)");
            let at = data_to_px(&genes, chr2(arrow), lane, s);
            assert!(is_blue(&pixel_at(&img, at)), "arrow at {arrow} ({scale}x)");
        }
        for k in [5, 60, 100, 250] {
            let pos = WINDOW.0 + (k as f64 + 0.5) * 1.0e3;
            let at = data_to_px(&coverage, chr2(pos), depth(k), s);
            assert!(is_magenta(&pixel_at(&img, at)), "bin {k} ({scale}x)");
        }
        // Nothing at the rows' bare positions (chromosome 1's coordinates).
        let bare = data_to_px(&genes, GENES[0].1[0].0 + 1.0e4, GENES[0].0, s);
        assert!(!is_red(&pixel_at(&img, bare)), "bare ({scale}x)");
    }
}

/// The GPU pick at `at` (canvas pixels at `scale`) in a panel of its own.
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
    let area = config.chart_area.0;
    let request = renderer::GpuPickRequest::new(
        [
            at.0 as f32,
            (at.1 - f64::from(area.y) * f64::from(scale)) as f32,
        ],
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
        })
        | Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index: point_index,
            ..
        }) => Some((series_id, point_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

/// A click on an exon, an arrow or a coverage bin picks its row, at 1x and
/// 2x; the picked exon is ringed where it is drawn and the selection steps
/// to the next exon.
#[test]
fn exons_arrows_and_coverage_pick_ring_and_step() {
    let mut r = renderer();
    upload(&mut r);
    let genes = genes_config();
    let genes_chart = Chart::new(genes.clone());
    let mut coverage = coverage_config();
    coverage.chart_area.0.y = 0;
    let coverage_chart = Chart::new(coverage.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let mut row = 0;
        for &(lane, exons, forward, arrow) in &GENES {
            for (from, to) in exons {
                let at = data_to_px(&genes_chart, chr2((from + to) * 0.5), lane, s);
                assert_eq!(
                    pick(&mut r, &genes, &gene_series(), scale, at),
                    Some(("exons".into(), row)),
                    "exon {row} ({scale}x)"
                );
                row += 1;
            }
            let at = data_to_px(&genes_chart, chr2(arrow), lane, s);
            let id = if forward { "forward" } else { "reverse" };
            assert_eq!(
                pick(&mut r, &genes, &gene_series(), scale, at),
                Some((id.into(), 0)),
                "arrow {id} ({scale}x)"
            );
        }
        for k in [5, 100, 250] {
            let pos = WINDOW.0 + (k as f64 + 0.5) * 1.0e3;
            let at = data_to_px(&coverage_chart, chr2(pos), depth(k), s);
            assert_eq!(
                pick(&mut r, &coverage, &[coverage_series()], scale, at),
                Some(("coverage".into(), k)),
                "bin {k} ({scale}x)"
            );
        }
    }
    // Exon 2 (the second gene's first) is ringed where it is drawn.
    let mut ringed = genes.clone();
    ringed.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "exons".into(),
                bin_index: 2,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    let ringed_chart = Chart::new(ringed.clone());
    let (lane, exons, ..) = GENES[1];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed_chart, &gene_series(), scale);
        save(&format!("genome-tracks-ring-{scale}x"), &img);
        let (x0, y) = data_to_px(&ringed_chart, chr2(exons[0].0), lane, s);
        let (x1, _) = data_to_px(&ringed_chart, chr2(exons[0].1), lane, s);
        let (mut near, mut far) = (0, 0);
        for (i, p) in img.rgba.chunks_exact(4).enumerate() {
            if is_magenta(p) {
                let x = (i as u32 % img.width) as f64 + 0.5;
                let py = (i as u32 / img.width) as f64 + 0.5;
                if x > x0 - 6.0 * s && x < x1 + 6.0 * s && (py - y).abs() < 50.0 * s {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 20, "{scale}x: {near} ring pixels on the exon");
        assert_eq!(far, 0, "{scale}x: ring pixels away from the exon");
    }
    let len = |id: &str| id.starts_with("exon.").then_some(4);
    // Horizontal bars step along y.
    assert_eq!(ringed.step_selection(&gene_series(), 0, 1, len), Ok(true));
    assert!(matches!(
        ringed.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::HistogramBin { bin_index: 3, .. }
    ));
}

#[derive(Default)]
struct TextLog(Vec<(String, RectF)>);

impl Sink for TextLog {
    fn text(&mut self, _slot: Slot, text: &PlacedText<'_>) {
        let shown = match text.text {
            TextRef::Plain { text, .. } => text.to_owned(),
            TextRef::Rich(rich) => rich.segments.iter().map(|s| s.text).collect(),
            _ => return,
        };
        self.0.push((shown, text.rect()));
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(&mut self, _: Slot, _: RectF, _: Option<Color>, _: Option<Border<'_>>) {}
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[renderer::sink::PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(&mut self, _: Slot, _: &[[f32; 2]], _: Option<Color>, _: Option<&StrokeStyle<'_>>) {}
    fn ramp(&mut self, _: Slot, _: RectF, _: &ColorBarOptions) {}
}

/// The texts and boxes the bottom axis' tick-label element draws.
fn labels(config: &Config) -> Vec<(String, RectF)> {
    let measure = CpuTextMeasure::for_style(&config.draw_style);
    let mut log = TextLog::default();
    AxisLabelElement { side: Side::Bottom }.emit(config, &measure, &mut log);
    log.0
}

/// A chart with the bottom axis' labels and ticks shown, laid out.
fn labelled(min: f64, max: f64) -> Chart {
    let mut config = panel(0, (0.0, 1.0));
    config.bottom_x.label_style.visible = true;
    config.bottom_x.label_style.label_visible = true;
    config.bottom_x.tick = TickVisibility::Outside;
    config.bottom_x.min = min;
    config.bottom_x.max = max;
    let mut chart = Chart::new(config);
    chart.fit_layout();
    chart
}

/// Inside chromosome 2 the axis labels base-pair positions, the first led
/// by the chromosome's name; over both chromosomes it names them. The
/// position labels are the tick-label element: a click on one hits it, a
/// drag moves them all, and `fit_layout` keeps them in the chart.
#[test]
fn position_labels_hit_drag_and_fit_as_tick_labels() {
    let zoomed = labelled(chr2(WINDOW.0), chr2(WINDOW.1));
    let drawn = labels(zoomed.config());
    let texts: Vec<&str> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(texts.first(), Some(&"chr2:0.50 Mb"), "{texts:?}");
    // Crowded labels are thinned as on a linear axis: at least two stay.
    assert!(texts.len() >= 2, "{texts:?}");
    assert!(
        texts[1..]
            .iter()
            .all(|t| t.ends_with(" Mb") && !t.contains(':')),
        "{texts:?}"
    );
    let (min, max) = genome().full_range();
    let whole: Vec<String> = labels(labelled(min, max).config())
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert_eq!(whole, ["chr1", "chr2"]);
    // Every label lies inside the chart area after the layout fit.
    for (text, rect) in &drawn {
        assert!(
            rect.x >= 0.0 && rect.x + rect.width <= WIDTH as f32 + 0.5,
            "{text} at {rect:?}"
        );
        assert!(rect.y + rect.height <= HEIGHT as f32, "{text} at {rect:?}");
    }
    let config = zoomed.config().clone();
    let measure = CpuTextMeasure::for_style(&config.draw_style);
    let element = AxisLabelElement { side: Side::Bottom };
    let (cx, cy) = drawn[1].1.center();
    let map = HitMap::standard_chart();
    let hit = map.hit_test(&config, &measure, cx, cy).expect("a hit");
    assert_eq!(map.get(hit).unwrap().element_id(), element.element_id());
    let mut moved = config.clone();
    assert_eq!(
        element.drag_by(&mut moved, &measure, 0.0, 6.0),
        NudgeResult::Moved
    );
    let after = labels(&moved);
    assert!((after[1].1.y - drawn[1].1.y - 6.0).abs() < 1e-3);
}

/// The position labels draw where they are placed at 1x and 2x, and the
/// document (genomic axis, tracks, subplot) reads back from JSON as the
/// same value and draws the same pixels.
#[test]
fn position_labels_draw_and_the_document_round_trips() {
    let mut r = renderer();
    upload(&mut r);
    let chart = labelled(chr2(WINDOW.0), chr2(WINDOW.1));
    let first = labels(chart.config())[0].1;
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[], scale);
        save(&format!("genome-tracks-labels-{scale}x"), &img);
        let s = |v: f32| (v * scale) as u32;
        let region = (
            s(first.x),
            s(first.y),
            s(first.x + first.width),
            s(first.y + first.height),
        );
        assert!(
            harness::bbox(&img, region, |p| p[3] > 200
                && p[0] < 140
                && p[1] < 140
                && p[2] < 140)
            .is_some(),
            "the first label draws ({scale}x)"
        );
    }
    let config = document();
    let json = serde_json::to_string(&config).unwrap();
    let read: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(read, config);
    assert_eq!(serde_json::to_string(&read).unwrap(), json);
    for scale in [1.0f32, 2.0] {
        let draw = |config: &Config, r: &mut Renderer| {
            r.export_rgba(
                renderer::ExportSource::chart(&Chart::new(config.clone()), &all_series()),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        };
        assert!(
            draw(&config, &mut r).rgba == draw(&read, &mut r).rgba,
            "{scale}x"
        );
    }
}

/// 100,000 exons along chromosome 2 and a million coverage bins draw and
/// pick in the window with no cap or thinning (CLAUDE.md rule 10), at 1x
/// and 2x.
#[test]
fn a_hundred_thousand_exons_and_a_million_bins_draw_and_pick() {
    let mut r = harness::renderer_with(512 * 1024 * 1024);
    let exons = 100_000usize;
    // Exon k spans 10 bp from 20 k bp; the one at 0.7 Mb is 6 kb long.
    let lead = 35_000usize;
    let start: Vec<f64> = (0..exons).map(|k| 20.0 * k as f64).collect();
    let end: Vec<f64> = (0..exons)
        .map(|k| 20.0 * k as f64 + if k == lead { 6.0e3 } else { 10.0 })
        .collect();
    let lane = vec![0.0f64; exons];
    let chr = vec![1u32; exons];
    let bins = 1_000_000usize;
    let pos: Vec<f64> = (0..bins).map(|k| 2.0 * k as f64 + 1.0).collect();
    let depth: Vec<f64> = (0..bins)
        .map(|k| if k % 2 == 0 { 8.0 } else { 9.0 })
        .collect();
    let bin_chr = vec![1u32; bins];
    let columns: [(&str, &dyn renderer::ColumnSource); 7] = [
        ("exon.lane", &lane),
        ("exon.start", &start),
        ("exon.end", &end),
        ("exon.chr", &chr),
        ("cov.pos", &pos),
        ("cov.depth", &depth),
        ("cov.chr", &bin_chr),
    ];
    for (id, column) in columns {
        r.add_column(id, column).unwrap();
    }
    let exon_series = gene_series().into_iter().nth(1).unwrap();
    let mut genes = genes_config();
    genes.left_y.min = -0.5;
    genes.left_y.max = 0.5;
    let genes_chart = Chart::new(genes.clone());
    let mut coverage = coverage_config();
    coverage.chart_area.0.y = 0;
    let coverage_chart = Chart::new(coverage.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &genes_chart, &[exon_series.clone()], scale);
        save(&format!("genome-tracks-100k-{scale}x"), &img);
        let middle = 20.0 * lead as f64 + 3.0e3;
        let at = data_to_px(&genes_chart, chr2(middle), 0.0, s);
        assert!(is_red(&pixel_at(&img, at)), "the long exon ({scale}x)");
        assert_eq!(
            pick(&mut r, &genes, &[exon_series.clone()], scale, at),
            Some(("exons".into(), lead)),
            "{scale}x"
        );
        let img = export(&mut r, &coverage_chart, &[coverage_series()], scale);
        save(&format!("genome-tracks-1m-{scale}x"), &img);
        // Bin 350,000 at 0.700001 Mb, depth 8 to 9: the stroke covers it.
        let k = 350_000usize;
        let at = data_to_px(&coverage_chart, chr2(pos[k]), 8.5, s);
        assert!(is_magenta(&pixel_at(&img, at)), "the coverage ({scale}x)");
        let picked = pick(&mut r, &coverage, &[coverage_series()], scale, at);
        let (id, row) = picked.expect("a bin");
        assert_eq!(id, "coverage");
        // A pixel column holds hundreds of bins: the pick is one of them.
        let px_bins = (WINDOW.1 - WINDOW.0) / 2.0 / f64::from(WIDTH);
        assert!(
            (row as f64 - k as f64).abs() <= 4.0 * px_bins,
            "picked bin {row} ({scale}x)"
        );
    }
}
