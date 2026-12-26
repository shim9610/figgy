//! Feynman diagrams (#234): a DataLess series drawn on the CPU and
//! composited in the data slot, written as vector parts in SVG and PDF.
//! Every pixel test exports at 1x and 2x.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{export, renderer_rgba as renderer};

use renderer::layout::{ChartArea, Rect};
use renderer::{Chart, Color, DataRenderType, RasterImage, Renderer, SeriesConfig};
use renderer::{FeynmanSeries, FeynmanVertex, ParticleLine, Propagator, VertexMarker, VertexRole};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;

fn series(id: &str, diagram: FeynmanSeries) -> SeriesConfig {
    SeriesConfig::new(
        id,
        String::new(),
        String::new(),
        DataRenderType::Feynman(diagram),
    )
}

/// A plain chart over 0..1 on both axes, no grid, title, legend or axis
/// lines.
fn chart() -> Chart {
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
    config.chart_title.visible = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.line_visible = false;
    }
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 1.0);
    chart.set_y_range(0.0, 1.0);
    chart
}

fn vertex(id: &str, role: VertexRole, at: Option<[f64; 2]>) -> FeynmanVertex {
    FeynmanVertex::new(id, role).with_at(at)
}

/// Bhabha's s channel, unplaced.
fn s_channel() -> FeynmanSeries {
    FeynmanSeries::new()
        .with_vertices(vec![
            vertex("e-", VertexRole::Incoming, None),
            vertex("e+", VertexRole::Incoming, None),
            vertex("v1", VertexRole::Internal, None),
            vertex("v2", VertexRole::Internal, None),
            vertex("mu-", VertexRole::Outgoing, None),
            vertex("mu+", VertexRole::Outgoing, None),
        ])
        .with_propagators(vec![
            Propagator::new("p1", "e-", "v1", ParticleLine::Fermion),
            Propagator::new("p2", "v1", "e+", ParticleLine::Fermion),
            Propagator::new("g", "v1", "v2", ParticleLine::Photon),
            Propagator::new("p3", "v2", "mu-", ParticleLine::Fermion),
            Propagator::new("p4", "mu+", "v2", ParticleLine::Fermion),
        ])
}

/// The export pixel of data point `(x, y)`.
fn at(chart: &Chart, x: f64, y: f64, scale: f32) -> (u32, u32) {
    let da = chart.config().data_area().expect("data area");
    let px = da.x as f64 + x * da.width as f64;
    let py = da.y as f64 + (1.0 - y) * da.height as f64;
    (
        (px * scale as f64).round() as u32,
        (py * scale as f64).round() as u32,
    )
}

fn ink(p: &[u8]) -> bool {
    p[3] > 100
}

/// Whether ink lies within `r` export pixels of `(x, y)`.
fn near(img: &RasterImage, (x, y): (u32, u32), r: u32) -> bool {
    (y.saturating_sub(r)..=(y + r).min(img.height - 1)).any(|py| {
        (x.saturating_sub(r)..=(x + r).min(img.width - 1)).any(|px| {
            let i = ((py * img.width + px) * 4) as usize;
            ink(&img.rgba[i..i + 4])
        })
    })
}

const PARTICLES: [ParticleLine; 12] = [
    ParticleLine::Plain,
    ParticleLine::Fermion,
    ParticleLine::AntiFermion,
    ParticleLine::Photon,
    ParticleLine::ChargedBoson,
    ParticleLine::Gluon,
    ParticleLine::Scalar,
    ParticleLine::ChargedScalar,
    ParticleLine::Ghost,
    ParticleLine::Majorana,
    ParticleLine::Graviton,
    ParticleLine::DoubleLine,
];

/// Every particle on its own row, from x 0.25 to 0.75, between hidden
/// markers.
fn rows() -> FeynmanSeries {
    let mut diagram = FeynmanSeries::default();
    for (k, particle) in PARTICLES.iter().enumerate() {
        let y = 0.06 + k as f64 * 0.08;
        for (end, x) in [("a", 0.25), ("b", 0.75)] {
            diagram.vertices.push(
                vertex(&format!("{k}{end}"), VertexRole::Internal, Some([x, y]))
                    .with_marker(Some(VertexMarker::Hidden)),
            );
        }
        diagram.propagators.push(Propagator::new(
            format!("{k}"),
            format!("{k}a"),
            format!("{k}b"),
            *particle,
        ));
    }
    diagram
}

#[test]
fn every_particle_draws_between_its_vertices() {
    let mut r = renderer();
    let chart = chart();
    let list = [series("rows", rows())];
    for scale in [1.0f32, 2.0] {
        let image = export(&mut r, &chart, &list, scale);
        for (k, particle) in PARTICLES.iter().enumerate() {
            let y = 0.06 + k as f64 * 0.08;
            // Ink along the line (within its wave or coil) ...
            for x in [0.3, 0.5, 0.7] {
                let reach = (11.0 * scale) as u32;
                assert!(
                    near(&image, at(&chart, x, y, scale), reach),
                    "{scale}x {particle:?} at {x}"
                );
            }
            // ... and none past its ends.
            assert!(
                !near(&image, at(&chart, 0.1, y, scale), (4.0 * scale) as u32),
                "{scale}x {particle:?} before its start"
            );
        }
    }
}

#[test]
fn a_provisional_layout_draws_as_its_commit() {
    let mut r = renderer();
    let chart = chart();
    let id = r
        .register_chart(chart.config().clone(), vec![series("d", s_channel())])
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let provisional = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        // The internal vertices sit at the quarters, dots drawn.
        assert!(near(&provisional, at(&chart, 0.25, 0.5, scale), 1));
        assert!(near(&provisional, at(&chart, 0.75, 0.5, scale), 1));
        let committed = if scale == 1.0 {
            assert!(
                r.chart_mut(id)
                    .unwrap()
                    .place_feynman_vertices("d")
                    .unwrap()
            );
            let diagram = r.chart(id).unwrap().series()[0]
                .render_type
                .feynman()
                .unwrap()
                .clone();
            assert!(diagram.vertices.iter().all(|v| v.at.is_some()), "committed");
            assert!(
                !r.chart_mut(id)
                    .unwrap()
                    .place_feynman_vertices("d")
                    .unwrap(),
                "nothing left to place"
            );
            r.export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap()
        } else {
            r.export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap()
        };
        assert!(
            provisional.rgba == committed.rgba,
            "{scale}x: the commit draws what was drawn"
        );
    }
    assert!(
        r.chart_mut(id)
            .and_then(|mut chart| chart.place_feynman_vertices("missing"))
            .is_err()
    );
}

#[test]
fn an_ssot_edit_of_the_diagram_redraws_it() {
    let mut r = renderer();
    let chart = chart();
    let mut diagram = s_channel();
    diagram.place_vertices().unwrap();
    let id = r
        .register_chart(chart.config().clone(), vec![series("d", diagram.clone())])
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let before = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert!(near(&before, at(&chart, 0.25, 0.5, scale), 1));
        let mut moved = diagram.clone();
        moved.vertices[2].at = Some([0.25, 0.9]);
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("d", moved)])
            .unwrap();
        let after = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert!(
            near(&after, at(&chart, 0.25, 0.9, scale), 1),
            "{scale}x new"
        );
        assert!(
            !near(&after, at(&chart, 0.25, 0.5, scale), 1),
            "{scale}x old place cleared"
        );
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("d", diagram.clone())])
            .unwrap();
    }
}

#[test]
fn auto_fit_all_fits_the_vertices() {
    let mut r = renderer();
    let mut chart = chart();
    chart.set_x_range(-10.0, 10.0);
    chart.set_y_range(-10.0, 10.0);
    let id = r
        .register_chart(chart.config().clone(), vec![series("d", s_channel())])
        .unwrap();
    let ticket = r.chart(id).unwrap().begin_auto_fit_all(0.0).unwrap();
    let resolved = ticket.resolve_blocking().unwrap();
    r.commit_auto_fit_all(resolved).unwrap();
    let config = r.chart(id).unwrap().config();
    let (x, y) = (&config.bottom_x, &config.left_y);
    assert!(
        x.min <= 0.0 && x.min > -1.0 && x.max >= 1.0 && x.max < 2.0,
        "{x:?}"
    );
    assert!(
        y.min <= 1.0 / 3.0 + 1e-9 && y.min > -1.0 && y.max >= 2.0 / 3.0 - 1e-9 && y.max < 2.0,
        "{:?}",
        (y.min, y.max)
    );
}

// The one-call range fit (#297) fits a diagram to its vertices too, read
// from the SSOT: the fit of the existing layer path, with no column.
#[test]
fn fit_ranges_fits_the_vertices() {
    let r = renderer();
    let mut chart = chart();
    chart.set_x_range(-10.0, 10.0);
    chart.set_y_range(-10.0, 10.0);
    let mut specs = [series("d", s_channel())];
    r.fit_ranges(&mut chart, &mut specs).unwrap();
    let (x, y) = (&chart.config().bottom_x, &chart.config().left_y);
    assert!(
        x.min <= 0.0 && x.min > -1.0 && x.max >= 1.0 && x.max < 2.0,
        "{:?}",
        (x.min, x.max)
    );
    assert!(
        y.min <= 1.0 / 3.0 + 1e-9 && y.min > -1.0 && y.max >= 2.0 / 3.0 - 1e-9 && y.max < 2.0,
        "{:?}",
        (y.min, y.max)
    );
    assert!(specs[0].render_type.feynman().unwrap().has_unplaced());
}

#[test]
fn svg_and_pdf_carry_the_diagram_as_vector_curves() {
    let mut r = renderer();
    let chart = chart();
    let list = [series("d", s_channel())];
    for scale in [1.0f32, 2.0] {
        let svg = r
            .export_svg(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert!(!svg.contains("<image"), "{scale}x: no data image");
        // The photon is one path of cubics; the fermions straight strokes.
        let photon = svg
            .lines()
            .find(|line| line.contains("<path") && line.contains('C'))
            .expect("a curved path");
        assert!(photon.matches('C').count() > 10, "{scale}x: {photon}");
        let pdf = r
            .export_pdf(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        assert!(!String::from_utf8_lossy(&pdf).contains("/Subtype /Image"));
    }
}

#[cfg(feature = "serde")]
#[test]
fn a_document_with_the_diagram_round_trips_and_draws_the_same() {
    let mut r = renderer();
    let chart = chart();
    let list = vec![series("d", s_channel())];
    let json = serde_json::to_string(&list).unwrap();
    let back: Vec<SeriesConfig> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, list);
    for scale in [1.0f32, 2.0] {
        assert!(
            export(&mut r, &chart, &list, scale).rgba == export(&mut r, &chart, &back, scale).rgba
        );
    }
}

#[test]
fn a_streamed_display_refuses_the_diagram() {
    // The series reads no column, so a stream has nothing to feed (rule 8):
    // the model's rule refuses columns on it.
    let mut columns = series("d", s_channel());
    columns.x_column = "x".into();
    let chart = chart();
    let mut r = renderer();
    assert!(
        r.register_chart(chart.config().clone(), vec![columns])
            .is_err()
    );
}

/// The panel that owns a diagram decides its X axis (#720): a numeric
/// subplot under a categorical root registers and draws, and a categorical
/// subplot under a numeric root is refused.
#[test]
fn a_diagram_is_checked_against_the_panel_that_owns_it() {
    let mut r = renderer();
    let numeric = chart();
    let mut categorical = numeric.config().clone();
    categorical.bottom_x.categories = Some(vec![renderer::config::Category::new("s", "S")].into());
    let with_subplot = |root: &renderer::Config, child: &renderer::Config| {
        let mut root = root.clone();
        root.subplots = vec![renderer::Subplot::new(child.clone(), &["d"])];
        root
    };
    let id = r
        .register_chart(
            with_subplot(&categorical, numeric.config()),
            vec![series("d", s_channel())],
        )
        .expect("a numeric subplot holds a diagram under a categorical root");
    let config = r.chart(id).unwrap().config().clone();
    let held = Chart::new(config);
    let list = [series("d", s_channel())];
    let image = export(&mut r, &held, &list, 1.0);
    assert!(image.rgba.chunks(4).any(|p| p[3] > 0), "the diagram draws");
    assert!(
        r.register_chart(
            with_subplot(numeric.config(), &categorical),
            vec![series("d", s_channel())],
        )
        .is_err(),
        "a categorical subplot refuses a diagram under a numeric root"
    );
}

/// A ladder of `rungs` rungs between two rails, legs at both ends.
fn ladder(rungs: usize) -> FeynmanSeries {
    let mut diagram = FeynmanSeries::default();
    for (id, role) in [
        ("in_a", VertexRole::Incoming),
        ("in_b", VertexRole::Incoming),
        ("out_a", VertexRole::Outgoing),
        ("out_b", VertexRole::Outgoing),
    ] {
        diagram.vertices.push(vertex(id, role, None));
    }
    for k in 0..rungs {
        for rail in ["a", "b"] {
            diagram
                .vertices
                .push(vertex(&format!("{rail}{k}"), VertexRole::Internal, None));
        }
        let particle = if k % 10 == 0 {
            ParticleLine::Photon
        } else {
            ParticleLine::Plain
        };
        diagram.propagators.push(Propagator::new(
            format!("r{k}"),
            format!("a{k}"),
            format!("b{k}"),
            particle,
        ));
        if k > 0 {
            for rail in ["a", "b"] {
                diagram.propagators.push(Propagator::new(
                    format!("{rail}{k}-"),
                    format!("{rail}{}", k - 1),
                    format!("{rail}{k}"),
                    ParticleLine::Fermion,
                ));
            }
        }
    }
    let last = rungs - 1;
    for (leg, from, to) in [
        ("la", "in_a".to_string(), "a0".to_string()),
        ("lb", "in_b".to_string(), "b0".to_string()),
        ("ra", format!("a{last}"), "out_a".to_string()),
        ("rb", format!("b{last}"), "out_b".to_string()),
    ] {
        diagram
            .propagators
            .push(Propagator::new(leg, from, to, ParticleLine::Fermion));
    }
    diagram
}

#[test]
fn thousands_of_rungs_lay_out_and_draw_with_no_count_limit() {
    // Rule 10: no count limit. 5,000 rungs: 10,004 vertices and 15,002
    // propagators lay out, draw and export; the times are printed, never
    // capped.
    let diagram = ladder(5_000);
    assert_eq!(diagram.vertices.len(), 10_004);
    assert_eq!(diagram.propagators.len(), 15_002);
    let start = std::time::Instant::now();
    let positions = diagram.positions().expect("the layout");
    let layout = start.elapsed();
    assert!(
        positions
            .iter()
            .all(|p| p[0].is_finite() && p[1].is_finite())
    );
    // The barycentric layout pulls a long ladder's rails together in its
    // middle (each rung pulls its ends to their mean); vertices that meet
    // are spread apart, so every one keeps a place of its own.
    let a = positions[diagram.vertex_row("a2500").unwrap()];
    let b = positions[diagram.vertex_row("b2500").unwrap()];
    assert!(a != b, "{a:?} {b:?}");
    let mut r = renderer();
    let chart = chart();
    let list = [series("ladder", diagram)];
    for scale in [1.0f32, 2.0] {
        let start = std::time::Instant::now();
        let image = export(&mut r, &chart, &list, scale);
        eprintln!(
            "Feynman ladder: layout {layout:?}, 10,004 vertices + 15,002 propagators exported at \
             {scale}x in {:?}",
            start.elapsed()
        );
        assert!(
            near(&image, at(&chart, a[0], a[1], scale), 2),
            "{scale}x rail"
        );
    }
}

#[test]
fn line_colours_and_widths_follow_their_overrides() {
    let mut r = renderer();
    let chart = chart();
    let mut diagram = rows();
    diagram.propagators.truncate(1);
    diagram.vertices.truncate(2);
    diagram.propagators[0].color = Some(Color::from_rgb8(255, 0, 0));
    diagram.propagators[0].width_px = Some(6.0);
    let list = [series("d", diagram)];
    for scale in [1.0f32, 2.0] {
        let image = export(&mut r, &chart, &list, scale);
        let (x, y) = at(&chart, 0.5, 0.06, scale);
        let i = ((y * image.width + x) * 4) as usize;
        let p = &image.rgba[i..i + 4];
        assert!(
            p[0] > 200 && p[1] < 60 && p[2] < 60 && p[3] > 200,
            "{scale}x {p:?}"
        );
        // Six logical pixels wide: ink two pixels above the centre line.
        assert!(
            near(&image, (x, y - (2.0 * scale) as u32), 0),
            "{scale}x width"
        );
    }
}

// Interactions (rule 6).

fn pick(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
    at: (u32, u32),
) -> Option<renderer::PickedData> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .unwrap();
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        },
        scale,
        4.0 * scale,
    );
    let hit = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    hit
}

/// The s channel committed, with a label on the photon.
fn labelled() -> FeynmanSeries {
    let mut diagram = s_channel();
    diagram.place_vertices().unwrap();
    diagram.propagators[2].label = Some(renderer::text::RichText::plain(
        "γ*",
        Color::BLACK,
        14.0,
        "",
    ));
    diagram
}

#[test]
fn vertices_propagators_and_labels_pick_with_their_rows() {
    let mut r = renderer();
    let chart = chart();
    let list = [series("d", labelled())];
    for scale in [1.0f32, 2.0] {
        let hit = pick(&mut r, &chart, &list, scale, at(&chart, 0.25, 0.5, scale));
        assert!(
            matches!(
                hit,
                Some(renderer::PickedData::FeynmanVertex {
                    vertex_index: 2,
                    ..
                })
            ),
            "{scale}x vertex: {hit:?}"
        );
        // On the photon's axis, between its wiggles' crests.
        let hit = pick(&mut r, &chart, &list, scale, at(&chart, 0.4, 0.5, scale));
        assert!(
            matches!(
                hit,
                Some(renderer::PickedData::FeynmanPropagator {
                    propagator_index: 2,
                    ..
                })
            ),
            "{scale}x photon: {hit:?}"
        );
        // The photon's label sits above its middle.
        let (x, y) = at(&chart, 0.5, 0.5, scale);
        let hit = pick(&mut r, &chart, &list, scale, (x, y - (16.0 * scale) as u32));
        assert!(
            matches!(
                hit,
                Some(renderer::PickedData::FeynmanLabel {
                    part: renderer::FeynmanLabelPart::Propagator,
                    index: 2,
                    ..
                })
            ),
            "{scale}x label: {hit:?}"
        );
        let hit = pick(&mut r, &chart, &list, scale, at(&chart, 0.5, 0.95, scale));
        assert_eq!(hit, None, "{scale}x empty");
    }
}

/// Whether the picked colour (the default gold) lies in `rect`, export
/// pixels.
fn gold_in(img: &RasterImage, rect: (u32, u32, u32, u32)) -> bool {
    let (x0, y0, x1, y1) = rect;
    (y0..=y1.min(img.height - 1)).any(|y| {
        (x0..=x1.min(img.width - 1)).any(|x| {
            let i = ((y * img.width + x) * 4) as usize;
            let p = &img.rgba[i..i + 4];
            p[3] > 100 && p[0] > 200 && p[1] > 150 && p[2] < 90
        })
    })
}

/// The square of half side `r` about `(x, y)`.
fn around((x, y): (u32, u32), r: u32) -> (u32, u32, u32, u32) {
    (x.saturating_sub(r), y.saturating_sub(r), x + r, y + r)
}

/// The diagram the highlight tests pick from: the s channel committed,
/// a label on the photon, a momentum arrow under it and a label on v1.
fn every_label() -> FeynmanSeries {
    let mut diagram = labelled();
    diagram.vertices[2].label = Some(renderer::text::RichText::plain("v", Color::BLACK, 16.0, ""));
    diagram.propagators[2].momentum = Some(
        renderer::MomentumArrow::new(renderer::text::RichText::plain("q", Color::BLACK, 16.0, ""))
            .with_side(renderer::MomentumSide::Right),
    );
    diagram
}

#[test]
fn every_picked_part_is_drawn_in_the_picked_style() {
    use renderer::PickedDataRef as Ref;
    let mut r = renderer();
    let mut chart = chart();
    let diagram = every_label();
    let list = [series("d", diagram.clone())];
    // The label blocks in drawing order: the photon's, its momentum's,
    // then v1's, in logical pixels.
    let config = chart.config().clone();
    let space = renderer::pixel_space_for_config(&config);
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let mut texts = Vec::new();
    diagram
        .emit(
            &space,
            None,
            &measure,
            &mut renderer::sink::Parts(&mut |part| {
                if let renderer::DrawnPart::Text(rect) = part {
                    texts.push(rect);
                }
            }),
        )
        .unwrap();
    assert_eq!(texts.len(), 3);
    let label = |k: usize, scale: f32| {
        let t: renderer::layout::RectF = texts[k];
        let pad = 5.0;
        (
            ((t.x - pad) * scale).max(0.0) as u32,
            ((t.y - pad) * scale).max(0.0) as u32,
            ((t.x + t.width + pad) * scale) as u32,
            ((t.y + t.height + pad) * scale) as u32,
        )
    };
    let label_ref = |part, index| Ref::FeynmanLabel {
        source_id: None,
        series_id: "d".into(),
        part,
        index,
    };
    for scale in [1.0f32, 2.0] {
        let r6 = (6.0 * scale) as u32;
        let cases: Vec<(&str, Ref, (u32, u32, u32, u32))> = vec![
            (
                "an internal vertex",
                Ref::FeynmanVertex {
                    source_id: None,
                    series_id: "d".into(),
                    vertex_index: 2,
                },
                around(at(&chart, 0.25, 0.5, scale), r6),
            ),
            (
                "a leg end",
                Ref::FeynmanVertex {
                    source_id: None,
                    series_id: "d".into(),
                    vertex_index: 4,
                },
                around(at(&chart, 1.0, 2.0 / 3.0, scale), r6),
            ),
            (
                "a propagator",
                Ref::FeynmanPropagator {
                    source_id: None,
                    series_id: "d".into(),
                    propagator_index: 0,
                },
                around(at(&chart, 0.125, (2.0 / 3.0 + 0.5) / 2.0, scale), r6),
            ),
            (
                "the propagator label",
                label_ref(renderer::FeynmanLabelPart::Propagator, 2),
                label(0, scale),
            ),
            (
                "the momentum label",
                label_ref(renderer::FeynmanLabelPart::Momentum, 2),
                label(1, scale),
            ),
            (
                "the vertex label",
                label_ref(renderer::FeynmanLabelPart::Vertex, 2),
                label(2, scale),
            ),
        ];
        chart.config_mut().picked_data = None;
        let plain = export(&mut r, &chart, &list, scale);
        for (name, reference, place) in cases {
            assert!(!gold_in(&plain, place), "{scale}x {name}: unpicked");
            chart.config_mut().picked_data =
                Some(renderer::DataSelectionsConfig::new().with_refs(vec![reference]));
            let picked = export(&mut r, &chart, &list, scale);
            assert!(gold_in(&picked, place), "{scale}x {name}: picked");
            chart.config_mut().picked_data = None;
        }
    }
}

#[test]
fn plot_area_and_decoration_drags_keep_the_diagram_on_its_data() {
    use renderer::layout::{Element, NudgeResult, Side};
    let mut r = renderer();
    let mut base = chart();
    {
        // Decorations to drag: a title, a legend and labelled axes.
        let text = |s: &str| renderer::text::RichText::plain(s, Color::BLACK, 12.0, "");
        let config = base.config_mut();
        config.chart_title.visible = true;
        config.chart_title.text = text("Bhabha scattering");
        config.legend.visible = true;
        config.legend.content = text("s channel");
        for axis in [&mut config.bottom_x, &mut config.left_y] {
            axis.line_visible = true;
            axis.title_option.visible = true;
            axis.title_option.text = text("axis");
            axis.label_style.label_visible = true;
        }
    }
    let list = [series("d", labelled())];
    let measure = renderer::CpuTextMeasure::for_style(&base.config().draw_style);
    let edits: [(&str, Element, f32, f32); 8] = [
        ("plot-area drag", Element::DataArea, 24.0, 12.0),
        (
            "plot-area resize",
            Element::DataAreaEdge(Side::Right),
            -40.0,
            0.0,
        ),
        (
            "plot-area resize, top",
            Element::DataAreaEdge(Side::Top),
            0.0,
            20.0,
        ),
        ("title drag", Element::ChartTitle, 10.0, 4.0),
        ("legend drag", Element::Legend, -30.0, 10.0),
        ("axis drag", Element::Axis(Side::Bottom), 0.0, 6.0),
        ("axis title drag", Element::AxisTitle(Side::Left), -4.0, 8.0),
        (
            "tick label drag",
            Element::AxisLabel(Side::Bottom),
            0.0,
            3.0,
        ),
    ];
    for (name, element, dx, dy) in edits {
        let moves_plot = matches!(element, Element::DataArea | Element::DataAreaEdge(_));
        let mut config = base.config().clone();
        assert_eq!(
            config.nudge(element, &measure, dx, dy),
            NudgeResult::Moved,
            "{name}"
        );
        let chart = Chart::new(config);
        for scale in [1.0f32, 2.0] {
            // The diagram is drawn on its data where the edited layout puts
            // it: the vertex v1 at (0.25, 0.5), the photon's middle.
            let image = export(&mut r, &chart, &list, scale);
            assert!(
                near(&image, at(&chart, 0.25, 0.5, scale), 1),
                "{scale}x {name}: the vertex"
            );
            assert!(
                near(&image, at(&chart, 0.5, 0.5, scale), (5.0 * scale) as u32),
                "{scale}x {name}: the photon"
            );
            // It picks where it is drawn.
            let hit = pick(&mut r, &chart, &list, scale, at(&chart, 0.25, 0.5, scale));
            assert!(
                matches!(
                    hit,
                    Some(renderer::PickedData::FeynmanVertex {
                        vertex_index: 2,
                        ..
                    })
                ),
                "{scale}x {name}: {hit:?}"
            );
        }
        if moves_plot {
            assert_ne!(
                chart.config().data_area(),
                base.config().data_area(),
                "{name} moves the plot"
            );
        }
    }
}

#[test]
fn a_vertex_drag_moves_its_lines_and_the_first_drag_commits() {
    let mut r = renderer();
    let chart = chart();
    let id = r
        .register_chart(chart.config().clone(), vec![series("d", s_channel())])
        .unwrap();
    let da = chart.config().data_area().unwrap().0;
    // Up a fifth of the plot.
    let dy = -(da.height as f32) * 0.2;
    let moved = r
        .chart_mut(id)
        .unwrap()
        .drag_feynman("d", renderer::FeynmanHit::Vertex(2), 0.0, dy)
        .unwrap();
    assert_eq!(moved, renderer::layout::NudgeResult::Moved);
    let diagram = r.chart(id).unwrap().series()[0]
        .render_type
        .feynman()
        .unwrap()
        .clone();
    assert!(diagram.vertices.iter().all(|v| v.at.is_some()), "committed");
    let v1 = diagram.vertices[2].at.unwrap();
    assert!(
        (v1[0] - 0.25).abs() < 1e-6 && (v1[1] - 0.7).abs() < 1e-3,
        "{v1:?}"
    );
    for scale in [1.0f32, 2.0] {
        let image = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert!(
            near(&image, at(&chart, 0.25, 0.7, scale), 1),
            "{scale}x vertex"
        );
        assert!(
            !near(&image, at(&chart, 0.25, 0.5, scale), 1),
            "{scale}x old"
        );
        // The fermion from e⁻ (0, 2/3) follows it.
        assert!(
            near(&image, at(&chart, 0.125, (2.0 / 3.0 + 0.7) / 2.0, scale), 2),
            "{scale}x line"
        );
    }
    // A bend and a label drag.
    assert_eq!(
        r.chart_mut(id)
            .unwrap()
            .drag_feynman("d", renderer::FeynmanHit::Propagator(2), 0.0, -30.0)
            .unwrap(),
        renderer::layout::NudgeResult::Moved
    );
    assert!(
        r.chart(id).unwrap().series()[0]
            .render_type
            .feynman()
            .unwrap()
            .propagators[2]
            .bend
            .is_some()
    );
    // A label moves through the value-label drag, in logical pixels: the
    // host edits its series and registers it again. The panel drag
    // refuses it.
    assert!(
        r.chart_mut(id)
            .and_then(|mut chart| chart.drag_feynman(
                "d",
                renderer::FeynmanHit::Label(renderer::FeynmanLabelPart::Vertex, 0),
                3.0,
                4.0
            ))
            .is_err()
    );
    let mut list = r.chart(id).unwrap().series().to_vec();
    assert_eq!(
        list[0].render_type.feynman_mut().unwrap().drag_label(
            renderer::FeynmanLabelPart::Vertex,
            0,
            3.0,
            4.0
        ),
        renderer::layout::NudgeResult::Moved
    );
    r.chart_mut(id).unwrap().set_series(list).unwrap();
    assert_eq!(
        r.chart(id).unwrap().series()[0]
            .render_type
            .feynman()
            .unwrap()
            .vertices[0]
            .label_offset,
        [3.0, 4.0]
    );
    assert!(
        r.chart_mut(id)
            .and_then(|mut chart| chart.drag_feynman(
                "missing",
                renderer::FeynmanHit::Vertex(0),
                1.0,
                1.0
            ))
            .is_err()
    );
}

#[test]
fn a_pick_inside_a_break_gap_answers_nothing() {
    use renderer::config::{AxisBreak, AxisBreakStyle, AxisBreaks, BreakMark};
    let mut r = renderer();
    let mut chart = chart();
    chart.config_mut().left_y.breaks = Some(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(0.55, 0.62)])
            .with_style(AxisBreakStyle::Continuous)
            .with_gap_px(40.0)
            .with_mark(BreakMark::default())
            .with_frame_each_panel(false)
            .with_sizing(Default::default()),
    );
    // A vertical photon from (0.5, 0.2) to (0.5, 0.9) crosses the cut.
    let diagram = FeynmanSeries::new()
        .with_vertices(vec![
            vertex("a", VertexRole::Internal, Some([0.5, 0.2])),
            vertex("b", VertexRole::Internal, Some([0.5, 0.9])),
        ])
        .with_propagators(vec![Propagator::new("g", "a", "b", ParticleLine::Plain)]);
    let list = [series("d", diagram)];
    for scale in [1.0f32, 2.0] {
        let space = renderer::pixel_space_for_config(&chart.config().scaled(scale));
        use renderer::AnnotationSpace as _;
        let below = space
            .value_to_px(renderer::AnnotationAxis::Y, 0.5499)
            .unwrap();
        let above = space
            .value_to_px(renderer::AnnotationAxis::Y, 0.6201)
            .unwrap();
        let x = space.value_to_px(renderer::AnnotationAxis::X, 0.5).unwrap();
        let mid = ((below + above) / 2.0).round() as u32;
        let hit = pick(&mut r, &chart, &list, scale, (x.round() as u32, mid));
        assert_eq!(hit, None, "{scale}x gap");
        let hit = pick(
            &mut r,
            &chart,
            &list,
            scale,
            (x.round() as u32, below.round() as u32 + 8),
        );
        assert!(
            matches!(hit, Some(renderer::PickedData::FeynmanPropagator { .. })),
            "{scale}x below the gap: {hit:?}"
        );
    }
}

#[test]
fn a_diagram_draws_under_the_annotation_layer() {
    let mut r = renderer();
    let mut chart = chart();
    // An annotation line across the middle, over the diagram.
    chart
        .config_mut()
        .annotations
        .items
        .push(renderer::Annotation::new(
            renderer::AnnotationKind::ReferenceLine {
                axis: renderer::AnnotationAxis::Y,
                value: 0.2,
                style: renderer::AnnotationLineStyle::new()
                    .with_color(Color::from_rgb8(0, 0, 255))
                    .with_width(3.0)
                    .with_style(renderer::line::LineStylePreset::Solid),
                label: None,
                below: false,
            },
        ));
    let list = [series("d", labelled())];
    for scale in [1.0f32, 2.0] {
        let image = export(&mut r, &chart, &list, scale);
        assert!(
            near(&image, at(&chart, 0.25, 0.5, scale), 1),
            "{scale}x vertex"
        );
        let (x, y) = at(&chart, 0.9, 0.2, scale);
        let i = ((y * image.width + x) * 4) as usize;
        assert!(image.rgba[i + 2] > 200, "{scale}x annotation");
    }
}

// Checks of the paths the tests above reach only indirectly (#234).

#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
mod svg_parts;

#[test]
fn vertex_and_momentum_labels_pick_with_their_part() {
    let mut r = renderer();
    let chart = chart();
    let mut diagram = labelled();
    diagram.vertices[2].label = Some(renderer::text::RichText::plain("v", Color::BLACK, 16.0, ""));
    diagram.propagators[2].momentum = Some(
        renderer::MomentumArrow::new(renderer::text::RichText::plain("q", Color::BLACK, 16.0, ""))
            .with_side(renderer::MomentumSide::Right),
    );
    let list = [series("d", diagram.clone())];
    let config = chart.config();
    let space = renderer::pixel_space_for_config(config);
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    // The emit's text blocks in drawing order: the propagator label (row
    // 2), the momentum label (row 2), then the vertex label (row 0).
    let mut texts = Vec::new();
    diagram
        .emit(
            &space,
            None,
            &measure,
            &mut renderer::sink::Parts(&mut |part| {
                if let renderer::DrawnPart::Text(rect) = part {
                    texts.push(rect);
                }
            }),
        )
        .unwrap();
    assert_eq!(texts.len(), 3);
    for (part, index, rect) in [
        (renderer::FeynmanLabelPart::Vertex, 2, texts[2]),
        (renderer::FeynmanLabelPart::Momentum, 2, texts[1]),
    ] {
        for scale in [1.0f32, 2.0] {
            let centre = (
                ((rect.x + rect.width / 2.0) * scale).round() as u32,
                ((rect.y + rect.height / 2.0) * scale).round() as u32,
            );
            let hit = pick(&mut r, &chart, &list, scale, centre);
            assert!(
                matches!(
                    hit,
                    Some(renderer::PickedData::FeynmanLabel { part: p, index: i, .. })
                        if p == part && i == index
                ),
                "{scale}x {part:?}: {hit:?}"
            );
        }
    }
}

#[test]
fn a_diagram_draws_and_drags_in_a_subplot_and_an_overlay() {
    let mut r = renderer();
    let mut chart = chart();
    // The parent on the top half, a subplot on the bottom half; the
    // overlay's y axis runs over 0..2.
    chart.config_mut().chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT / 2,
    });
    let mut sub = chart.config().clone();
    sub.chart_area = ChartArea(Rect {
        x: 0,
        y: HEIGHT / 2,
        width: WIDTH,
        height: HEIGHT / 2,
    });
    let mut overlay = renderer::OverlayLayer::default();
    overlay.y_axis.min = 0.0;
    overlay.y_axis.max = 2.0;
    overlay.series = vec!["over".into()];
    let config = chart.config_mut();
    config.overlays.push(overlay);
    config
        .subplots
        .push(renderer::Subplot::new(sub, &["below"]).with_text_scale(Default::default()));
    let pair = |a: [f64; 2], b: [f64; 2]| {
        FeynmanSeries::new()
            .with_vertices(vec![
                vertex("a", VertexRole::Internal, Some(a)),
                vertex("b", VertexRole::Internal, Some(b)),
            ])
            .with_propagators(vec![Propagator::new("l", "a", "b", ParticleLine::Plain)])
    };
    let list = vec![
        series("over", pair([0.2, 1.0], [0.4, 1.0])),
        series("below", pair([0.6, 0.5], [0.8, 0.5])),
    ];
    let id = r
        .register_chart(chart.config().clone(), list.clone())
        .unwrap();
    // Each series is placed in its own panel's space.
    let document = chart.config();
    let over_space = renderer::pixel_space_for_config(&document.overlay_panel(0).unwrap());
    let below_space = renderer::pixel_space_for_config(&document.subplot_config(0).unwrap());
    use renderer::AnnotationSpace as _;
    let point = |space: &renderer::PixelSpace, p: [f64; 2]| {
        (
            space
                .value_to_px(renderer::AnnotationAxis::X, p[0])
                .unwrap(),
            space
                .value_to_px(renderer::AnnotationAxis::Y, p[1])
                .unwrap(),
        )
    };
    let over_mid = point(&over_space, [0.3, 1.0]);
    let below_mid = point(&below_space, [0.7, 0.5]);
    assert!(
        below_mid.1 > (HEIGHT / 2) as f32,
        "{below_mid:?} in the subplot"
    );
    for scale in [1.0f32, 2.0] {
        let image = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        for (name, (x, y)) in [("overlay", over_mid), ("subplot", below_mid)] {
            let at = ((x * scale).round() as u32, (y * scale).round() as u32);
            assert!(near(&image, at, 2), "{scale}x {name} line at {at:?}");
        }
    }
    // A drag converts its delta in the subplot's own space: 20 px up is
    // 20 px of the subplot's y axis.
    let plot = below_space.plot_rect();
    assert_eq!(
        r.chart_mut(id)
            .unwrap()
            .drag_feynman("below", renderer::FeynmanHit::Vertex(0), 0.0, -20.0)
            .unwrap(),
        renderer::layout::NudgeResult::Moved
    );
    let moved = r
        .chart(id)
        .unwrap()
        .series()
        .iter()
        .find(|s| s.series_id == "below")
        .and_then(|s| s.render_type.feynman())
        .unwrap()
        .vertices[0]
        .at
        .unwrap();
    let want = 0.5 + 20.0 / f64::from(plot.height);
    assert!((moved[1] - want).abs() < 1e-3, "{moved:?} want {want}");
    // In the overlay, 20 px is 20 px of its 0..2 axis.
    let plot = over_space.plot_rect();
    r.chart_mut(id)
        .unwrap()
        .drag_feynman("over", renderer::FeynmanHit::Vertex(0), 0.0, -20.0)
        .unwrap();
    let moved = r
        .chart(id)
        .unwrap()
        .series()
        .iter()
        .find(|s| s.series_id == "over")
        .and_then(|s| s.render_type.feynman())
        .unwrap()
        .vertices[0]
        .at
        .unwrap();
    let want = 1.0 + 2.0 * 20.0 / f64::from(plot.height);
    assert!((moved[1] - want).abs() < 1e-3, "{moved:?} want {want}");
}

/// A scalar between two vertices, bent 60 degrees: a dashed arc.
fn bent_scalar() -> FeynmanSeries {
    let mut diagram = FeynmanSeries::new()
        .with_vertices(vec![
            vertex("a", VertexRole::Internal, Some([0.2, 0.4])),
            vertex("b", VertexRole::Internal, Some([0.8, 0.4])),
        ])
        .with_propagators(vec![Propagator::new("s", "a", "b", ParticleLine::Scalar)]);
    diagram.propagators[0].bend = Some(60.0);
    diagram.propagators[0].color = Some(Color::from_rgb8(255, 0, 0));
    diagram
}

#[test]
fn a_bent_scalar_is_one_dashed_curve_in_every_output() {
    let mut r = renderer();
    let chart = chart();
    let list = [series("d", bent_scalar())];
    for scale in [1.0f32, 2.0] {
        // SVG: one path, cubic segments, one dash pattern along it.
        let svg = r
            .export_svg(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let paths: Vec<&str> = svg
            .lines()
            .filter(|line| line.contains("stroke=\"#ff0000\""))
            .collect();
        assert_eq!(paths.len(), 1, "{scale}x one path: {paths:?}");
        assert!(paths[0].contains("stroke-dasharray"), "{scale}x dashed");
        assert_eq!(paths[0].matches('M').count(), 1, "{scale}x one subpath");
        assert!(paths[0].matches('C').count() >= 2, "{scale}x cubics");
        // PDF: the same curve, read back as one curved stroke.
        let pdf = r
            .export_pdf(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let file = pdf_structure::read(&pdf);
        let size = (
            (WIDTH as f32 * scale).round() as u32,
            (HEIGHT as f32 * scale).round() as u32,
        );
        let curves = pdf_structure::content_parts(&file, size)
            .into_iter()
            .filter(|part| matches!(part, svg_parts::ReadPart::Curve { .. }))
            .count();
        assert!(curves >= 1, "{scale}x PDF curve");
        // The raster: dashes along the arc, ink and gaps in turn, the gaps
        // shorter than the dashes (6 px on, 4 px off).
        let image = export(&mut r, &chart, &list, scale);
        // The arc as the emit draws it, in export pixels: a move, then
        // cubics of (control, control, end) each.
        let config = chart.config().scaled(scale);
        let space = renderer::pixel_space_for_config(&config);
        let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
        let mut arc = Vec::new();
        bent_scalar()
            .emit(
                &space,
                None,
                &measure,
                &mut renderer::sink::Parts(&mut |part| {
                    if let renderer::DrawnPart::Path { points, .. } = part {
                        arc = points;
                    }
                }),
            )
            .unwrap();
        let cubics = (arc.len() - 1) / 3;
        assert!(cubics >= 2, "{scale}x arc: {} points", arc.len());
        let point = |t: f32| {
            let k = ((t * cubics as f32) as usize).min(cubics - 1);
            let u = t * cubics as f32 - k as f32;
            let [p0, c1, c2, p1] = [arc[3 * k], arc[3 * k + 1], arc[3 * k + 2], arc[3 * k + 3]];
            let w = [
                (1.0 - u).powi(3),
                3.0 * u * (1.0 - u).powi(2),
                3.0 * u * u * (1.0 - u),
                u.powi(3),
            ];
            [
                w[0] * p0[0] + w[1] * c1[0] + w[2] * c2[0] + w[3] * p1[0],
                w[0] * p0[1] + w[1] * c1[1] + w[2] * c2[1] + w[3] * p1[1],
            ]
        };
        let samples = 400;
        let inked: Vec<bool> = (0..=samples)
            .map(|k| {
                let p = point(k as f32 / samples as f32);
                let (x, y) = (p[0].round() as u32, p[1].round() as u32);
                let i = ((y * image.width + x) * 4) as usize;
                image.rgba[i + 3] > 100
            })
            .collect();
        let switches = inked.windows(2).filter(|w| w[0] != w[1]).count();
        let ink = inked.iter().filter(|i| **i).count() as f32 / inked.len() as f32;
        assert!(switches > 10, "{scale}x dashes along the arc: {switches}");
        assert!((0.45..0.8).contains(&ink), "{scale}x ink share {ink}");
    }
}

#[test]
fn the_vector_parts_are_clipped_to_each_break_piece() {
    use renderer::config::{AxisBreak, AxisBreakStyle, AxisBreaks, BreakMark};
    let mut r = renderer();
    let mut chart = chart();
    chart.config_mut().bottom_x.breaks = Some(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(0.45, 0.55)])
            .with_style(AxisBreakStyle::Continuous)
            .with_gap_px(24.0)
            .with_mark(BreakMark::default())
            .with_frame_each_panel(false)
            .with_sizing(Default::default()),
    );
    let mut diagram = bent_scalar();
    diagram.propagators[0].bend = None;
    diagram.propagators[0].particle = ParticleLine::Photon;
    let list = [series("d", diagram)];
    for scale in [1.0f32, 2.0] {
        let svg = r
            .export_svg(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        // Once per piece, each inside its own clip.
        assert_eq!(
            svg.matches("stroke=\"#ff0000\"").count(),
            2,
            "{scale}x a photon per piece"
        );
        let mut clipped = 0;
        let mut open: Vec<bool> = Vec::new();
        for line in svg.lines() {
            if line.starts_with("<g clip-path") {
                open.push(true);
            } else if line.starts_with("<g") {
                open.push(false);
            } else if line.starts_with("</g>") {
                open.pop();
            }
            if line.contains("stroke=\"#ff0000\"") && open.contains(&true) {
                clipped += 1;
            }
        }
        assert_eq!(clipped, 2, "{scale}x both inside a clip");
    }
}

#[test]
fn a_leg_end_picks_through_the_renderer_and_drags() {
    let mut r = renderer();
    let chart = chart();
    let list = [series("d", labelled())];
    let diagram = labelled();
    // mu- (row 4) ends the line from v2 (0.25, 0.5)… at (1, 2/3): 2 px
    // back along that line from the leg end, inside the plot.
    let leg = diagram.vertices[4].at.unwrap();
    let v2 = diagram.vertices[3].at.unwrap();
    for scale in [1.0f32, 2.0] {
        let da = chart.config().data_area().unwrap().0;
        let px = |p: [f64; 2]| {
            [
                da.x as f64 + p[0] * da.width as f64,
                da.y as f64 + (1.0 - p[1]) * da.height as f64,
            ]
        };
        let (a, b) = (px(leg), px(v2));
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]);
        let near_leg = (
            ((a[0] + d[0] / l * 2.0) * scale as f64).round() as u32,
            ((a[1] + d[1] / l * 2.0) * scale as f64).round() as u32,
        );
        let hit = pick(&mut r, &chart, &list, scale, near_leg);
        assert!(
            matches!(
                hit,
                Some(renderer::PickedData::FeynmanVertex {
                    vertex_index: 4,
                    ..
                })
            ),
            "{scale}x: {hit:?}"
        );
    }
    let id = r
        .register_chart(chart.config().clone(), list.to_vec())
        .unwrap();
    let height = chart.config().data_area().unwrap().0.height as f64;
    assert_eq!(
        r.chart_mut(id)
            .unwrap()
            .drag_feynman("d", renderer::FeynmanHit::Vertex(4), 0.0, -10.0)
            .unwrap(),
        renderer::layout::NudgeResult::Moved
    );
    let moved = r.chart(id).unwrap().series()[0]
        .render_type
        .feynman()
        .unwrap()
        .vertices[4]
        .at
        .unwrap();
    assert!(
        (moved[1] - (leg[1] + 10.0 / height)).abs() < 1e-3 && (moved[0] - leg[0]).abs() < 1e-6,
        "{moved:?}"
    );
}

#[test]
fn a_diagram_zoomed_a_million_times_draws_and_picks_at_1x_and_2x() {
    // One straight line of each kind, each crossing the view: a photon, a
    // gluon, a dashed scalar and a fermion, 0.2..0.8 in x, 1e-7 apart in y.
    let particles = [
        ParticleLine::Photon,
        ParticleLine::Gluon,
        ParticleLine::Scalar,
        ParticleLine::Fermion,
    ];
    let mut diagram = FeynmanSeries::default();
    for (k, particle) in particles.into_iter().enumerate() {
        let y = 0.5 - 1.5e-7 + 1e-7 * k as f64;
        diagram.vertices.push(vertex(
            &format!("a{k}"),
            VertexRole::Internal,
            Some([0.2, y]),
        ));
        diagram.vertices.push(vertex(
            &format!("b{k}"),
            VertexRole::Internal,
            Some([0.8, y]),
        ));
        diagram.propagators.push(Propagator::new(
            format!("p{k}"),
            format!("a{k}"),
            format!("b{k}"),
            particle,
        ));
    }
    let list = [series("d", diagram)];
    let mut r = renderer();
    let mut chart = chart();
    chart.set_x_range(0.5 - 5e-7, 0.5 + 5e-7);
    chart.set_y_range(0.5 - 5e-7, 0.5 + 5e-7);
    for scale in [1.0f32, 2.0] {
        let started = std::time::Instant::now();
        let image = export(&mut r, &chart, &list, scale);
        let drawn = started.elapsed();
        assert!(drawn.as_secs_f64() < 30.0, "{scale}x drew in {drawn:?}");
        for k in 0..particles.len() {
            let y = 0.5 - 1.5e-7 + 1e-7 * k as f64;
            let (x, py) = at(&chart, 0.5, (y - (0.5 - 5e-7)) / 1e-6, scale);
            // The data-unit helper maps 0..1: rescale to the zoomed axis.
            assert!(
                near(&image, (x, py), (6.0 * scale) as u32),
                "{scale}x line {k} at the middle"
            );
            let hit = pick(&mut r, &chart, &list, scale, (x, py));
            assert!(
                matches!(
                    hit,
                    Some(renderer::PickedData::FeynmanPropagator { propagator_index, .. })
                        if propagator_index == k
                ),
                "{scale}x line {k}: {hit:?}"
            );
        }
    }
}

// The label scale: every label is measured, drawn, picked, boxed, dragged
// and exported at `style.label_scale` times its stored size.

/// The label blocks `diagram` emits on `chart`, in drawing order, logical
/// pixels.
fn label_rects(chart: &Chart, diagram: &FeynmanSeries) -> Vec<renderer::layout::RectF> {
    let config = chart.config();
    let space = renderer::pixel_space_for_config(config);
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let mut texts = Vec::new();
    diagram
        .emit(
            &space,
            None,
            &measure,
            &mut renderer::sink::Parts(&mut |part| {
                if let renderer::DrawnPart::Text(rect) = part {
                    texts.push(rect);
                }
            }),
        )
        .unwrap();
    texts
}

/// Whether ink lies in `rect` (logical pixels) of an export at `scale`.
fn ink_in(img: &RasterImage, rect: renderer::layout::RectF, scale: f32) -> bool {
    let (x0, y0) = ((rect.x * scale) as u32, (rect.y * scale) as u32);
    let x1 = (((rect.x + rect.width) * scale) as u32).min(img.width - 1);
    let y1 = (((rect.y + rect.height) * scale) as u32).min(img.height - 1);
    (y0..=y1).any(|y| {
        (x0..=x1).any(|x| {
            let i = ((y * img.width + x) * 4) as usize;
            ink(&img.rgba[i..i + 4])
        })
    })
}

/// The SVG glyph uses' x positions: their span across a text block.
fn glyph_span(svg: &str) -> f32 {
    let xs: Vec<f32> = svg
        .lines()
        .filter(|line| line.starts_with("<use"))
        .filter_map(|line| line.split("x=\"").nth(1)?.split('"').next()?.parse().ok())
        .collect();
    assert!(xs.len() >= 2, "{svg}");
    let max = xs.iter().copied().fold(f32::MIN, f32::max);
    let min = xs.iter().copied().fold(f32::MAX, f32::min);
    max - min
}

#[test]
fn labels_draw_pick_drag_and_export_at_the_label_scale() {
    let mut r = renderer();
    let mut chart = chart();
    // No tick labels: the diagram's label is the only text.
    chart
        .config_mut()
        .apply_axis_preset(renderer::AxisPreset::Hidden);
    let mut small = labelled();
    small.style.label_scale = 1.0;
    let mut large = small.clone();
    large.style.label_scale = 3.0;
    let one = label_rects(&chart, &small)[0];
    let three = label_rects(&chart, &large)[0];
    assert!(
        (three.width - 3.0 * one.width).abs() < 0.01,
        "{one:?} {three:?}"
    );
    assert!(
        (three.height - 3.0 * one.height).abs() < 0.01,
        "{one:?} {three:?}"
    );
    // The part of the large block right of the small one: drawn, picked
    // and boxed only at the larger scale.
    let beyond = renderer::layout::RectF {
        x: one.x + one.width + 2.0,
        y: three.y,
        width: three.x + three.width - (one.x + one.width + 2.0),
        height: three.height,
    };
    assert!(beyond.width > 10.0, "{beyond:?}");
    let centre = |scale: f32| {
        (
            ((beyond.x + beyond.width / 2.0) * scale).round() as u32,
            ((beyond.y + beyond.height / 2.0) * scale).round() as u32,
        )
    };
    let label = renderer::PickedDataRef::FeynmanLabel {
        source_id: None,
        series_id: "d".into(),
        part: renderer::FeynmanLabelPart::Propagator,
        index: 2,
    };
    let edge = |scale: f32| {
        around(
            (
                ((three.x + three.width + 2.0) * scale).round() as u32,
                ((three.y + three.height / 2.0) * scale).round() as u32,
            ),
            (3.0 * scale) as u32,
        )
    };
    let id = r
        .register_chart(chart.config().clone(), vec![series("d", small.clone())])
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let registered = |r: &mut Renderer| {
            r.export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap()
        };
        // Drawn at its scale, and redrawn when the SSOT's scale changes.
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("d", small.clone())])
            .unwrap();
        assert!(ink_in(&registered(&mut r), one, scale), "{scale}x small");
        assert!(
            !ink_in(&registered(&mut r), beyond, scale),
            "{scale}x small"
        );
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("d", large.clone())])
            .unwrap();
        assert!(ink_in(&registered(&mut r), beyond, scale), "{scale}x large");
        // Hover and click pick the scaled block.
        let small_list = [series("d", small.clone())];
        let large_list = [series("d", large.clone())];
        let hit = pick(&mut r, &chart, &large_list, scale, centre(scale));
        assert!(
            matches!(
                hit,
                Some(renderer::PickedData::FeynmanLabel {
                    part: renderer::FeynmanLabelPart::Propagator,
                    index: 2,
                    ..
                })
            ),
            "{scale}x large: {hit:?}"
        );
        let hit = pick(&mut r, &chart, &small_list, scale, centre(scale));
        assert!(
            !matches!(hit, Some(renderer::PickedData::FeynmanLabel { .. })),
            "{scale}x small: {hit:?}"
        );
        // The picked highlight boxes the scaled block.
        let mut picked = Chart::new(chart.config().clone());
        picked.config_mut().picked_data =
            Some(renderer::DataSelectionsConfig::new().with_refs(vec![label.clone()]));
        assert!(gold_in(
            &export(&mut r, &picked, &large_list, scale),
            edge(scale)
        ));
        assert!(!gold_in(
            &export(&mut r, &picked, &small_list, scale),
            edge(scale)
        ));
    }
    r.chart_mut(id).unwrap().remove().unwrap();
    // A label drag moves the scaled block by the drag, logical pixels.
    let mut dragged = large.clone();
    dragged.drag_label(renderer::FeynmanLabelPart::Propagator, 2, 10.0, 5.0);
    let moved = label_rects(&chart, &dragged)[0];
    assert!((moved.x - (three.x + 10.0)).abs() < 1e-3, "{moved:?}");
    assert!((moved.y - (three.y + 5.0)).abs() < 1e-3, "{moved:?}");
    assert_eq!((moved.width, moved.height), (three.width, three.height));
    // SVG writes the glyphs at the scaled size: the block spans three
    // times as far; PDF writes a different page.
    for scale in [1.0f32, 2.0] {
        let svg = |diagram: &FeynmanSeries, r: &mut Renderer| {
            r.export_svg(
                renderer::ExportSource::chart(&chart, &[series("d", diagram.clone())]),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        };
        let ratio = glyph_span(&svg(&large, &mut r)) / glyph_span(&svg(&small, &mut r));
        assert!((ratio - 3.0).abs() < 0.05, "{scale}x: {ratio}");
        let pdf = |diagram: &FeynmanSeries, r: &mut Renderer| {
            r.export_pdf(
                renderer::ExportSource::chart(&chart, &[series("d", diagram.clone())]),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        };
        assert_ne!(pdf(&large, &mut r), pdf(&small, &mut r), "{scale}x PDF");
    }
}

#[cfg(feature = "serde")]
#[test]
fn a_document_with_a_label_scale_round_trips_and_draws_the_same() {
    let mut r = renderer();
    let chart = chart();
    let mut diagram = labelled();
    diagram.style.label_scale = 2.5;
    let list = vec![series("d", diagram)];
    let json = serde_json::to_string(&list).unwrap();
    assert!(json.contains("\"label_scale\":2.5"), "{json}");
    let back: Vec<SeriesConfig> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, list);
    for scale in [1.0f32, 2.0] {
        assert!(
            export(&mut r, &chart, &list, scale).rgba == export(&mut r, &chart, &back, scale).rgba
        );
    }
}

/// The s channel committed, its outer vertices labelled `e⁻`, `e⁺`, `μ⁻`
/// and `μ⁺` in the default (empty) family, each charge built by `sign`.
fn charged(sign: fn(char) -> Vec<renderer::text::RichSegment>) -> FeynmanSeries {
    use renderer::text::{RichSegment, RichText};
    let mut diagram = s_channel();
    diagram.place_vertices().unwrap();
    for (k, (letter, charge)) in [
        (0, ('e', '⁻')),
        (1, ('e', '⁺')),
        (4, ('μ', '⁻')),
        (5, ('μ', '⁺')),
    ] {
        let mut segments = vec![RichSegment::plain(letter)];
        segments.extend(sign(charge));
        diagram.vertices[k].label =
            Some(RichText::plain("", Color::BLACK, 16.0, "").with_segments(segments));
    }
    diagram
}

/// #353: vertex labels whose charges are literal Unicode segments (`⁻`,
/// `⁺`, which no bundled face has) draw exactly as the same labels with a
/// superscript `-` and `+` segment, in PNG at 1x and 2x and in SVG, never
/// as the .notdef box. The literal characters stay in the series.
#[test]
fn literal_unicode_charges_draw_as_superscript_signs() {
    use renderer::text::RichSegment;
    let literal = [series("d", charged(|c| vec![RichSegment::plain(c)]))];
    let styled = [series(
        "d",
        charged(|c| renderer::text::rich_segments_from_text(&c.to_string())),
    )];
    let boxed = [series(
        "d",
        charged(|_| vec![RichSegment::plain('\u{10FFFF}')]),
    )];
    let render_type = &literal[0].render_type;
    let label = &render_type.feynman().unwrap().vertices[0].label;
    let kept = label.as_ref().unwrap().segments[1].clone();
    assert_eq!(
        (kept.text, kept.superscript),
        ('⁻', false),
        "data keeps the character"
    );
    let styled_sign = &styled[0].render_type.feynman().unwrap().vertices[0]
        .label
        .as_ref()
        .unwrap()
        .segments[1];
    assert_eq!((styled_sign.text, styled_sign.superscript), ('-', true));

    let mut r = renderer();
    // Room around the diagram: the outer vertices sit on its edges and
    // their labels outside them.
    let mut chart = chart();
    chart.set_x_range(-0.5, 1.5);
    chart.set_y_range(-0.5, 1.5);
    let bare = [series("d", charged(|_| Vec::new()))];
    for scale in [1.0f32, 2.0] {
        let drawn = export(&mut r, &chart, &literal, scale);
        assert!(
            drawn.rgba != export(&mut r, &chart, &bare, scale).rgba,
            "{scale}x: the charges draw"
        );
        assert!(
            drawn.rgba == export(&mut r, &chart, &styled, scale).rgba,
            "{scale}x: the literal charges draw as superscript signs"
        );
        let notdef = export(&mut r, &chart, &boxed, scale);
        // Only the charges differ from the boxed labels, so every pixel
        // that differs lies in a label: the charges are drawn, not boxed.
        let differ = drawn
            .rgba
            .chunks_exact(4)
            .zip(notdef.rgba.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(differ > 0, "{scale}x: a charge draws the .notdef box");

        let mut svg = |list: &[SeriesConfig]| {
            r.export_svg(
                renderer::ExportSource::chart(&chart, list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        };
        let literal_svg = svg(&literal);
        assert_eq!(literal_svg, svg(&styled), "{scale}x SVG");
        assert_ne!(literal_svg, svg(&boxed), "{scale}x SVG");
        let mut pdf = |list: &[SeriesConfig]| {
            r.export_pdf(
                renderer::ExportSource::chart(&chart, list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        };
        assert!(pdf(&literal) == pdf(&styled), "{scale}x PDF");
    }
}

/// #411: the electron–positron fixture of the issue: fixed outer vertices
/// at (0.15, 0.26 / 0.74) and (0.85, 0.26 / 0.74), the default style, and
/// 25 px host labels `e⁺`, `e⁻`, `μ⁺` and `μ⁻` on a 1000 × 800 chart.
fn annihilation(labelled: bool) -> (Chart, FeynmanSeries) {
    use renderer::text::RichText;
    let mut chart = chart();
    chart.set_area(0, 0, 1000, 800);
    chart.fit_layout();
    let at = |x, y| Some([x, y]);
    let mut vertices = vec![
        vertex("e+", VertexRole::Incoming, at(0.15, 0.74)),
        vertex("e-", VertexRole::Incoming, at(0.15, 0.26)),
        vertex("v1", VertexRole::Internal, at(0.36, 0.5)),
        vertex("v2", VertexRole::Internal, at(0.64, 0.5)),
        vertex("mu+", VertexRole::Outgoing, at(0.85, 0.74)),
        vertex("mu-", VertexRole::Outgoing, at(0.85, 0.26)),
    ];
    if labelled {
        for (k, text) in [(0, "e⁺"), (1, "e⁻"), (4, "μ⁺"), (5, "μ⁻")] {
            vertices[k].label = Some(RichText::plain(text, Color::BLACK, 25.0, ""));
        }
    }
    let line = |id: &str, from: &str, to: &str, particle| Propagator::new(id, from, to, particle);
    let diagram = FeynmanSeries::new()
        .with_vertices(vertices)
        .with_propagators(vec![
            line("p0", "e+", "v1", ParticleLine::AntiFermion),
            line("p1", "e-", "v1", ParticleLine::Fermion),
            line("p2", "v1", "v2", ParticleLine::Photon),
            line("p3", "v2", "mu+", ParticleLine::AntiFermion),
            line("p4", "v2", "mu-", ParticleLine::Fermion),
        ]);
    (chart, diagram)
}

/// The least distance, in export pixels, from a pixel of `labelled`'s ink
/// that `bare` lacks (a label's glyphs) to a pixel of `bare`'s ink (the
/// legs and markers), both within `rect` (logical pixels) widened by
/// `margin`.
fn label_clearance(
    labelled: &RasterImage,
    bare: &RasterImage,
    rect: renderer::layout::RectF,
    margin: f32,
    scale: f32,
) -> f32 {
    let x0 = ((rect.x - margin) * scale).max(0.0) as u32;
    let y0 = ((rect.y - margin) * scale).max(0.0) as u32;
    let x1 = (((rect.x + rect.width + margin) * scale) as u32).min(bare.width - 1);
    let y1 = (((rect.y + rect.height + margin) * scale) as u32).min(bare.height - 1);
    let at = |img: &RasterImage, x: u32, y: u32| {
        ink(&img.rgba[((y * img.width + x) * 4) as usize..][..4])
    };
    let mut least = f32::INFINITY;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if !at(labelled, x, y) || at(bare, x, y) {
                continue;
            }
            for v in y0..=y1 {
                for u in x0..=x1 {
                    if at(bare, u, v) {
                        let d = (x as f32 - u as f32).hypot(y as f32 - v as f32);
                        least = least.min(d);
                    }
                }
            }
        }
    }
    least
}

// #411: at the default style every external label of the issue's fixture
// keeps a visible gap between its glyph ink and its leg, at 1x and 2x,
// and still picks and drags where it is drawn.
#[test]
fn external_labels_keep_a_gap_from_their_legs_at_1x_and_2x() {
    let mut r = renderer();
    let (chart, diagram) = annihilation(true);
    let (_, bare) = annihilation(false);
    let rects = label_rects(&chart, &diagram);
    assert_eq!(rects.len(), 4);
    for scale in [1.0, 2.0] {
        let with = export(&mut r, &chart, &[series("qed", diagram.clone())], scale);
        let without = export(&mut r, &chart, &[series("qed", bare.clone())], scale);
        // Only the labels move: every pixel away from their blocks is the
        // bare diagram's, byte for byte.
        let away = |x: u32, y: u32| {
            let (x, y) = (x as f32 / scale, y as f32 / scale);
            rects.iter().all(|r| {
                x < r.x - 2.0
                    || x > r.x + r.width + 2.0
                    || y < r.y - 2.0
                    || y > r.y + r.height + 2.0
            })
        };
        for y in 0..with.height {
            for x in 0..with.width {
                let i = ((y * with.width + x) * 4) as usize;
                if away(x, y) {
                    assert_eq!(
                        with.rgba[i..i + 4],
                        without.rgba[i..i + 4],
                        "{scale}x ({x}, {y})"
                    );
                }
            }
        }
        for (k, rect) in rects.iter().enumerate() {
            let gap = label_clearance(&with, &without, *rect, 16.0, scale);
            assert!(gap.is_finite(), "{scale}x label {k}: no ink found");
            assert!(
                gap >= 3.0 * scale,
                "{scale}x label {k}: {gap} px from its leg"
            );
        }
    }
    // The label picks at its drawn centre and drags from there.
    let rect = rects[2];
    let list = [series("qed", diagram.clone())];
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), list.to_vec())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let request = renderer::GpuPickRequest::new(
            [
                (rect.x + rect.width / 2.0) * scale,
                (rect.y + rect.height / 2.0) * scale,
            ],
            Rect {
                x: 0,
                y: 0,
                width: (1000.0 * scale) as u32,
                height: (800.0 * scale) as u32,
            },
            scale,
            4.0 * scale,
        );
        let hit = test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap();
        assert!(
            matches!(
                hit,
                Some(renderer::PickedData::FeynmanLabel {
                    part: renderer::FeynmanLabelPart::Vertex,
                    index: 4,
                    ..
                })
            ),
            "{scale}x: {hit:?}"
        );
    }
    r.chart_mut(id).unwrap().remove().unwrap();
    let mut dragged = diagram.clone();
    dragged.drag_label(renderer::FeynmanLabelPart::Vertex, 4, 10.0, -6.0);
    let moved = label_rects(&chart, &dragged)[2];
    assert!((moved.x - rect.x - 10.0).abs() < 1e-3 && (moved.y - rect.y + 6.0).abs() < 1e-3);
}

/// #517: the electron–muon scattering fixture of the issue on a 1080 × 720
/// chart with its title and a fitted layout: the automatic layout
/// committed, then `e_out` moved to (1.15, 0.68), so the diagram's vertices
/// span x 0..1.15 and its incoming labels sit left of x 0.
fn electron_muon() -> (Chart, FeynmanSeries) {
    use renderer::text::RichText;
    let mut chart = chart();
    chart.set_area(0, 0, 1080, 720);
    chart.config_mut().chart_title.visible = true;
    chart.config_mut().chart_title.text =
        RichText::plain("Electron–muon scattering", Color::BLACK, 16.0, "");
    chart.fit_layout();
    let label = |text: &str| Some(RichText::plain(text, Color::BLACK, 12.0, ""));
    let labelled =
        |id: &str, role, text: &str| FeynmanVertex::new(id, role).with_label(label(text));
    let mut diagram = FeynmanSeries::new()
        .with_vertices(vec![
            labelled("e_in", VertexRole::Incoming, "e⁻  p₁"),
            labelled("mu_in", VertexRole::Incoming, "μ⁻  p₂"),
            FeynmanVertex::new("e", VertexRole::Internal),
            FeynmanVertex::new("mu", VertexRole::Internal),
            labelled("e_out", VertexRole::Outgoing, "e⁻  p₃"),
            labelled("mu_out", VertexRole::Outgoing, "μ⁻  p₄"),
        ])
        .with_propagators(vec![
            Propagator::new("electron_in", "e_in", "e", ParticleLine::Fermion),
            Propagator::new("muon_in", "mu_in", "mu", ParticleLine::Fermion),
            Propagator::new("exchange", "e", "mu", ParticleLine::Photon),
            Propagator::new("electron_out", "e", "e_out", ParticleLine::Fermion),
            Propagator::new("muon_out", "mu", "mu_out", ParticleLine::Fermion),
        ]);
    diagram.place_vertices().unwrap();
    diagram.vertices[4].at = Some([1.15, 0.68]);
    (chart, diagram)
}

/// The data area of `chart`, logical pixels.
fn plot_rect(chart: &Chart) -> renderer::layout::RectF {
    renderer::pixel_space_for_config(chart.config()).plot
}

/// Whether `inner` lies inside `outer`.
fn rect_inside(inner: renderer::layout::RectF, outer: renderer::layout::RectF) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

/// Whether two exports have the same pixels in the column `x` (export
/// pixels) between the rows `y0..y1`.
fn same_column(a: &RasterImage, b: &RasterImage, x: u32, y0: u32, y1: u32) -> bool {
    (y0..y1.min(a.height)).all(|y| {
        let i = ((y * a.width + x) * 4) as usize;
        a.rgba[i..i + 4] == b.rgba[i..i + 4]
    })
}

/// #517: after a fit, every label of the issue's diagram is inside the
/// plot, through both fit paths, and an export at 1x and 2x draws them
/// whole: each label's ink is in its block, and the plot's left and right
/// edge columns, where a clipped label would be cut, are the unlabelled
/// diagram's.
#[test]
fn an_automatic_fit_keeps_external_labels_inside_the_plot() {
    let (chart, diagram) = electron_muon();
    let list = [series("scattering", diagram.clone())];
    let mut unlabelled = diagram.clone();
    for vertex in &mut unlabelled.vertices {
        vertex.label = None;
    }
    let bare = [series("scattering", unlabelled)];
    // The vertex extent alone, padded, leaves the incoming labels outside
    // the plot: the issue's clipping.
    let mut vertices_only = Chart::new(chart.config().clone());
    vertices_only.auto_fit_layer_extent(
        renderer::LayerRef::Base,
        &renderer::FitExtent {
            min: 0.0,
            max: 1.15,
            min_positive: Some(1.15),
        },
        &renderer::FitExtent::EMPTY,
        renderer::FIT_RANGES_PADDING,
    );
    let before = label_rects(&vertices_only, &diagram);
    assert!(
        before
            .iter()
            .any(|rect| !rect_inside(*rect, plot_rect(&vertices_only))),
        "the fixture reproduces the issue: {before:?}"
    );

    let mut r = renderer();
    let mut fitted = Chart::new(chart.config().clone());
    fitted.set_x_range(-10.0, 10.0);
    let mut specs = list.clone();
    r.fit_ranges(&mut fitted, &mut specs).unwrap();
    let id = r
        .register_chart(chart.config().clone(), list.to_vec())
        .unwrap();
    let ticket = r.chart(id).unwrap().begin_auto_fit_all(0.05).unwrap();
    let resolved = ticket.resolve_blocking().unwrap();
    r.commit_auto_fit_all(resolved).unwrap();
    let committed = Chart::new(r.chart(id).unwrap().config().clone());
    r.chart_mut(id).unwrap().remove().unwrap();

    for (path, fitted) in [("fit_ranges", &fitted), ("auto_fit_all", &committed)] {
        let plot = plot_rect(fitted);
        let x = &fitted.config().bottom_x;
        // The vertices stay in, with at least the padding of their fit.
        assert!(x.min < 0.0 && x.max > 1.15, "{path}: {:?}", (x.min, x.max));
        let rects = label_rects(fitted, &diagram);
        assert_eq!(rects.len(), 4, "{path}");
        // The incoming labels (rows 0 and 1) and the outgoing ones.
        for (k, rect) in rects.iter().enumerate() {
            assert!(
                rect_inside(*rect, plot),
                "{path}: label {k} {rect:?} outside the plot {plot:?}"
            );
        }
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, fitted, &list, scale);
            for (k, rect) in rects.iter().enumerate() {
                assert!(ink_in(&img, *rect, scale), "{path} {scale}x: label {k}");
            }
            let (y0, y1) = (
                (plot.y * scale) as u32,
                ((plot.y + plot.height) * scale) as u32,
            );
            let left = (plot.x * scale).ceil() as u32;
            let right = ((plot.x + plot.width) * scale).floor() as u32 - 1;
            let plain = export(&mut r, fitted, &bare, scale);
            assert!(
                [left, right]
                    .into_iter()
                    .all(|x| same_column(&img, &plain, x, y0, y1)),
                "{path} {scale}x: a label reaches the plot's edge"
            );
        }
    }
    // A second fit keeps the fitted range.
    let mut again = Chart::new(fitted.config().clone());
    r.fit_ranges(&mut again, &mut specs).unwrap();
    let (a, b) = (&again.config().bottom_x, &fitted.config().bottom_x);
    assert!(
        (a.min - b.min).abs() < 1e-9 && (a.max - b.max).abs() < 1e-9,
        "{:?}",
        ((a.min, a.max), (b.min, b.max))
    );
}
