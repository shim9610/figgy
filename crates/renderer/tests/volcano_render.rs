//! Volcano and MA plots (#652) through the public renderer API: genes in
//! three marker series by significance class (the host's split), the fold
//! change and p thresholds as reference lines, a gene's name as a text
//! annotation with a leader to its point, and the MA plot as a subplot.
//! Nothing here is new renderer code: the tests pin that the existing
//! parts compose into the chart, at 1x and 2x.
#![cfg(not(target_arch = "wasm32"))]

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
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Anchor, Annotation, AnnotationAxis, Chart, Color, Config, Renderer, SeriesConfig, Subplot,
};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
/// The grey of the not-significant genes.
const GREY: Color = Color::new(0.5, 0.5, 0.5, 1.0);

fn is_grey(p: &[u8]) -> bool {
    p[3] > 200 && (100..160).contains(&p[0]) && p[0] == p[1] && p[1] == p[2]
}

/// A panel with no grid, legend, axes or labels over `x` and `y`.
fn panel(x: (f64, f64), y: (f64, f64)) -> Config {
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
    (config.bottom_x.min, config.bottom_x.max) = x;
    (config.left_y.min, config.left_y.max) = y;
    config
}

/// The volcano panel: fold change −4..4, −log10 p 0..10, the p = 0.05 and
/// |fold| = 1 thresholds in green.
fn volcano_config() -> Config {
    let mut config = panel((-4.0, 4.0), (0.0, 10.0));
    config.annotations.items = vec![
        Annotation::reference_line(AnnotationAxis::X, -1.0, GREEN, 2.0),
        Annotation::reference_line(AnnotationAxis::X, 1.0, GREEN, 2.0),
        Annotation::reference_line(AnnotationAxis::Y, -(0.05f64).log10(), GREEN, 2.0),
    ];
    config
}

/// (fold, −log10 p, mean) of each class: up, down, not significant.
const GENES: [&[(f64, f64, f64)]; 3] = [
    &[(2.0, 6.0, 4.0), (3.0, 8.0, 8.0)],
    &[(-2.5, 7.0, 6.0), (-1.6, 4.0, 10.0)],
    &[(0.2, 0.5, 5.0), (-0.4, 0.8, 9.0), (0.6, 2.5, 3.0)],
];
const COLORS: [Color; 3] = [RED, BLUE, GREY];

fn upload(r: &mut Renderer, genes: [&[(f64, f64, f64)]; 3]) {
    for (k, class) in genes.iter().enumerate() {
        let fold: Vec<f64> = class.iter().map(|g| g.0).collect();
        let log_p: Vec<f64> = class.iter().map(|g| g.1).collect();
        let mean: Vec<f64> = class.iter().map(|g| g.2).collect();
        for (name, column) in [("fold", &fold), ("logp", &log_p), ("mean", &mean)] {
            let id = format!("{name}.{k}");
            r.remove_column(&id).unwrap();
            r.add_column(id, column).unwrap();
        }
    }
}

const IDS: [&str; 3] = ["up", "down", "ns"];

/// The three class series of `x` against `y` (column prefixes).
fn series(x: &str, y: &str) -> Vec<SeriesConfig> {
    (0..3)
        .map(|k| {
            markers(
                if x == "fold" {
                    IDS[k].to_string()
                } else {
                    format!("ma.{}", IDS[k])
                }
                .as_str(),
                &format!("{x}.{k}"),
                &format!("{y}.{k}"),
                COLORS[k],
            )
        })
        .collect()
}

fn painted(k: usize, p: &[u8]) -> bool {
    match k {
        0 => is_red(p),
        1 => is_blue(p),
        _ => is_grey(p),
    }
}

/// Each gene lands in its class's colour at its fold change and p, and the
/// thresholds run across the plot, at 1x and 2x.
#[test]
fn genes_land_in_their_class_colour_beside_the_thresholds() {
    let mut r = renderer();
    upload(&mut r, GENES);
    let chart = Chart::new(volcano_config());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series("fold", "logp"), scale);
        save(&format!("volcano-{scale}x"), &img);
        for (k, class) in GENES.iter().enumerate() {
            for &(fold, log_p, _) in *class {
                let pixel = pixel_at(&img, data_to_px(&chart, fold, log_p, s));
                assert!(
                    painted(k, &pixel),
                    "class {k} at {fold} ({scale}x): {pixel:?}"
                );
            }
        }
        for (x, y) in [(-1.0, 9.0), (1.0, 9.0), (-3.5, -(0.05f64).log10())] {
            let at = data_to_px(&chart, x, y, s);
            assert!(
                is_green(&pixel_at(&img, at)),
                "threshold at ({x}, {y}) ({scale}x)"
            );
        }
    }
}

/// A gene's name label, anchored in data coordinates beside its point, and
/// its leader draw where they are anchored at 1x and 2x.
#[test]
fn a_named_gene_draws_its_label_and_leader() {
    let mut r = renderer();
    upload(&mut r, GENES);
    let mut config = volcano_config();
    let (fold, log_p, _) = GENES[0][1];
    let label = Anchor::Data {
        x: fold + 0.5,
        y: log_p + 1.0,
    };
    config.annotations.items.push(
        Annotation::text(label.clone(), "GENE", MAGENTA, 16.0)
            .with_align(renderer::NoteAlign::Left),
    );
    config
        .annotations
        .items
        .push(Annotation::new(renderer::AnnotationKind::Arrow {
            from: label,
            to: Anchor::Data { x: fold, y: log_p },
            style: renderer::ArrowStyle::new().with_line(
                renderer::AnnotationLineStyle::new()
                    .with_color(MAGENTA)
                    .with_width(2.0),
            ),
            text: None,
        }));
    let chart = Chart::new(config);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series("fold", "logp"), scale);
        save(&format!("volcano-label-{scale}x"), &img);
        // The text starts at the anchor and runs right.
        let (x, y) = data_to_px(&chart, fold + 0.5, log_p + 1.0, s);
        let region = (
            x as u32,
            (y - 12.0 * s) as u32,
            (x + 60.0 * s) as u32,
            (y + 12.0 * s) as u32,
        );
        assert!(
            harness::bbox(&img, region, is_magenta).is_some(),
            "label ({scale}x)"
        );
        // The leader's middle.
        let at = data_to_px(&chart, fold + 0.25, log_p + 0.5, s);
        assert!(is_magenta(&pixel_at(&img, at)), "leader ({scale}x)");
    }
}

/// The GPU pick at `at` (canvas pixels at `scale`).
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

/// A click on a gene picks its row in its class's series at 1x and 2x; the
/// picked gene is ringed and the selection steps within its class.
#[test]
fn a_gene_picks_rings_and_steps_in_its_class() {
    let mut r = renderer();
    upload(&mut r, GENES);
    let config = volcano_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        for (k, class) in GENES.iter().enumerate() {
            for (row, &(fold, log_p, _)) in class.iter().enumerate() {
                let at = data_to_px(&chart, fold, log_p, f64::from(scale));
                assert_eq!(
                    pick(&mut r, &config, &series("fold", "logp"), scale, at),
                    Some((IDS[k].into(), row)),
                    "class {k} row {row} ({scale}x)"
                );
            }
        }
    }
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "down".into(),
                point_index: 0,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(3.0),
    );
    let ringed = Chart::new(picked.clone());
    let (fold, log_p, _) = GENES[1][0];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed, &series("fold", "logp"), scale);
        save(&format!("volcano-ring-{scale}x"), &img);
        let (cx, cy) = data_to_px(&ringed, fold, log_p, s);
        let (mut near, mut far) = (0, 0);
        for (i, px) in img.rgba.chunks_exact(4).enumerate() {
            if is_magenta(px) {
                let x = (i as u32 % img.width) as f64 + 0.5;
                let y = (i as u32 / img.width) as f64 + 0.5;
                if (x - cx).hypot(y - cy) < 20.0 * s {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 20, "{scale}x: {near} ring pixels");
        assert_eq!(far, 0, "{scale}x: ring pixels away from the gene");
    }
    let len = |id: &str| id.ends_with(".1").then_some(GENES[1].len());
    assert_eq!(
        picked.step_selection(&series("fold", "logp"), 1, 0, len),
        Ok(true)
    );
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { series_id, point_index: 1, .. } if series_id == "down"
    ));
}

/// The MA plot as a subplot below the volcano: each gene at its mean and
/// fold change in its class's colour, at 1x and 2x; the document reads
/// back from JSON as the same value and draws the same pixels.
#[test]
fn an_ma_subplot_places_the_genes_and_round_trips() {
    let mut r = renderer();
    upload(&mut r, GENES);
    let mut ma = panel((0.0, 12.0), (-4.0, 4.0));
    ma.chart_area.0.y = HEIGHT;
    let ma_ids: Vec<String> = IDS.iter().map(|id| format!("ma.{id}")).collect();
    let mut document = volcano_config();
    document.subplots.push(Subplot::new(
        ma.clone(),
        &ma_ids.iter().map(String::as_str).collect::<Vec<_>>(),
    ));
    let mut all = series("fold", "logp");
    all.extend(series("mean", "fold"));
    let chart = Chart::new(document.clone());
    let ma_chart = Chart::new(ma);
    let draw = |r: &mut Renderer, config: &Config, scale: f32| {
        r.export_rgba(
            renderer::ExportSource::chart(&Chart::new(config.clone()), &all),
            renderer::ExportOptions::document(scale),
        )
        .block_on()
        .unwrap()
    };
    let json = serde_json::to_string(&document).unwrap();
    let read: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(read, document);
    assert_eq!(serde_json::to_string(&read).unwrap(), json);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = draw(&mut r, chart.config(), scale);
        save(&format!("volcano-ma-{scale}x"), &img);
        for (k, class) in GENES.iter().enumerate() {
            for &(fold, _, mean) in *class {
                let pixel = pixel_at(&img, data_to_px(&ma_chart, mean, fold, s));
                assert!(painted(k, &pixel), "MA class {k} at {mean} ({scale}x)");
            }
        }
        assert!(img.rgba == draw(&mut r, &read, scale).rgba, "{scale}x");
    }
}

/// Three million genes draw and pick with no cap or thinning (CLAUDE.md
/// rule 10): the most significant gene, alone at the top, is drawn where
/// it belongs and a click there picks its row, at 1x and 2x.
#[test]
fn three_million_genes_draw_and_pick() {
    let mut r = harness::renderer_with(512 * 1024 * 1024);
    let n = 3_000_000usize;
    let lead = 1_234_567usize;
    // Three columns of three million f64 values fill most of a 128 MiB
    // storage binding (lavapipe's); the other classes stay small.
    let ns: Vec<(f64, f64, f64)> = (0..1000)
        .map(|i| {
            let t = f64::from(i) / 1000.0;
            (
                1.8 * t - 0.9,
                1.0 + f64::from(i % 101) / 101.0,
                2.0 + 10.0 * t,
            )
        })
        .collect();
    let up: Vec<(f64, f64, f64)> = (0..n)
        .map(|i| {
            let t = i as f64 / n as f64;
            if i == lead {
                (3.0, 9.0, 6.0)
            } else {
                (1.0 + 1.5 * t, 1.5 + 4.0 * t, 2.0 + 10.0 * t)
            }
        })
        .collect();
    upload(&mut r, [&up, &[(-2.0, 5.0, 4.0)], &ns]);
    let config = volcano_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series("fold", "logp"), scale);
        save(&format!("volcano-3m-{scale}x"), &img);
        let at = data_to_px(&chart, 3.0, 9.0, f64::from(scale));
        assert!(is_red(&pixel_at(&img, at)), "the lead gene ({scale}x)");
        assert_eq!(
            pick(&mut r, &config, &series("fold", "logp"), scale, at),
            Some(("up".into(), lead)),
            "{scale}x"
        );
    }
}
