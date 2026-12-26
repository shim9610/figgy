//! End-to-end verification of the table annotation (`AnnotationKind::Table`,
//! #655, #676) through the public renderer API: cells under their x
//! positions at 1x and 2x, cells beside their y rows, cells outside the
//! zoomed span hidden, the room a fitted layout keeps for the table, the
//! hit test and the offset drag through the chart view's annotation map,
//! the vector export's text, a table far past any count the code could cap,
//! the rule for a ragged table and the JSON round trip.
//!
//! Every cell is drawn in pure red, so a colour predicate attributes a
//! pixel to the table; the expected positions come from the chart's own
//! data area.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{RED, save};
use renderer::config::LayoutState;
use renderer::layout::{ChartArea, NudgeResult, Rect, RectF};
use renderer::{
    Annotation, AnnotationAxis, AnnotationKind, Chart, DockSide, RasterImage, Renderer,
    RendererDevice, TableAnnotation, TableLine, TableStyle,
};
use test_gpu::shared_device;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
}

fn cells(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

/// A red number-at-risk table under the x axis: cells at 0, 5 and 10.
fn at_risk(offset: f32) -> TableAnnotation {
    TableAnnotation::new(
        AnnotationAxis::X,
        DockSide::Bottom,
        offset,
        vec![0.0, 5.0, 10.0],
        vec![
            TableLine::new("Arm A", cells(&["100", "52", "8"])),
            TableLine::new("Arm B", cells(&["98", "71", "30"])),
        ],
    )
    .with_style(TableStyle::new().with_color(RED).with_font_size(14.0))
}

/// Grid, legend and title off, linear axes 0..10 both ways, the layout
/// `state`, the annotation layer holding `items`.
fn chart(items: Vec<Annotation>, state: LayoutState) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 10.0;
    config.left_y.min = 0.0;
    config.left_y.max = 10.0;
    config.annotations.items = items;
    config.annotations.visible = true;
    config.layout_state = state;
    Chart::new(config)
}

fn table(t: TableAnnotation) -> Annotation {
    Annotation::new(AnnotationKind::Table(t))
}

/// The plot rectangle of `chart` in export pixels at `scale`.
fn plot(chart: &Chart, scale: f32) -> RectF {
    let da = chart.config().data_area().expect("data area");
    RectF {
        x: da.x as f32 * scale,
        y: da.y as f32 * scale,
        width: da.width as f32 * scale,
        height: da.height as f32 * scale,
    }
}

fn export(r: &mut Renderer, chart: &Chart, scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, &[]),
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

fn is_red(img: &RasterImage, x: u32, y: u32) -> bool {
    let i = ((y * img.width + x) * 4) as usize;
    let p = &img.rgba[i..i + 4];
    p[0] > 150 && p[1] < 110 && p[2] < 110
}

/// The red pixels inside `[x0, x1) × [y0, y1)`, clamped to the image.
fn red_in(img: &RasterImage, x0: f32, x1: f32, y0: f32, y1: f32) -> usize {
    let cx = |v: f32| (v.max(0.0) as u32).min(img.width);
    let cy = |v: f32| (v.max(0.0) as u32).min(img.height);
    let mut n = 0;
    for y in cy(y0)..cy(y1) {
        for x in cx(x0)..cx(x1) {
            n += usize::from(is_red(img, x, y));
        }
    }
    n
}

/// Each cell is centred on its x position below the plot, `offset` below
/// its edge; nothing of the table is inside the plot; the row labels sit
/// left of the plot. At 1x and 2x.
#[test]
fn an_x_table_draws_cells_under_their_positions_at_1x_and_2x() {
    let mut r = renderer();
    let chart = chart(vec![table(at_risk(30.0))], LayoutState::Fitted);
    for scale in [1.0, 2.0] {
        let img = export(&mut r, &chart, scale);
        save(&format!("table-x-{scale}x"), &img);
        let p = plot(&chart, scale);
        let bottom = p.y + p.height;
        let top = bottom + 30.0 * scale;
        let rows = top + 50.0 * scale;
        assert_eq!(red_in(&img, p.x, p.x + p.width, p.y, bottom), 0);
        for k in [0.0, 0.5, 1.0] {
            let x = p.x + k * p.width;
            let near = red_in(&img, x - 14.0 * scale, x + 14.0 * scale, top, rows);
            assert!(near > 0, "a cell under {k} at {scale}x");
        }
        // Nothing between the offset band and the plot.
        assert_eq!(
            red_in(&img, p.x, p.x + p.width, bottom + 1.0, top - 1.0),
            0,
            "the offset is kept clear at {scale}x"
        );
        // Between the cells at 0.25 and 0.75 of the width: no ink.
        for k in [0.25, 0.75] {
            let x = p.x + k * p.width;
            assert_eq!(
                red_in(&img, x - 4.0 * scale, x + 4.0 * scale, top, rows),
                0,
                "no cell at {k} at {scale}x"
            );
        }
        assert!(
            red_in(&img, 0.0, p.x - 2.0 * scale, top, rows) > 0,
            "the row labels left of the plot at {scale}x"
        );
    }
}

/// A `Y` table right of the plot puts each column's cells on their rows,
/// its headers above the plot.
#[test]
fn a_y_table_draws_columns_beside_their_rows() {
    let mut r = renderer();
    let forest = TableAnnotation::new(
        AnnotationAxis::Y,
        DockSide::Right,
        12.0,
        vec![2.0, 8.0],
        vec![
            TableLine::new("HR", cells(&["0.71", "1.10"])),
            TableLine::new("95% CI", cells(&["0.55-0.92", "0.84-1.44"])),
        ],
    )
    .with_style(TableStyle::new().with_color(RED));
    let chart = chart(vec![table(forest)], LayoutState::Fitted);
    let img = export(&mut r, &chart, 1.0);
    save("table-y", &img);
    let p = plot(&chart, 1.0);
    let right = p.x + p.width;
    assert_eq!(red_in(&img, p.x, right, p.y, p.y + p.height), 0);
    let row = |v: f32| p.y + (1.0 - v / 10.0) * p.height;
    for v in [2.0, 8.0] {
        let y = row(v);
        assert!(
            red_in(&img, right + 12.0, WIDTH as f32, y - 8.0, y + 8.0) > 0,
            "a row at {v}"
        );
    }
    let y = row(5.0);
    assert_eq!(
        red_in(&img, right + 12.0, WIDTH as f32, y - 8.0, y + 8.0),
        0,
        "no row at 5"
    );
    assert!(
        red_in(&img, right, WIDTH as f32, 0.0, p.y - 1.0) > 0,
        "the headers above the plot"
    );
}

/// Zoomed to 0..6, the cell at 10 is hidden and the cell at 5 stays under
/// its position.
#[test]
fn cells_outside_the_zoomed_span_are_hidden() {
    let mut r = renderer();
    let mut chart = chart(vec![table(at_risk(20.0))], LayoutState::Fixed);
    chart.config_mut().bottom_x.max = 6.0;
    let img = export(&mut r, &chart, 1.0);
    save("table-zoomed", &img);
    let p = plot(&chart, 1.0);
    let top = p.y + p.height + 20.0;
    let x5 = p.x + 5.0 / 6.0 * p.width;
    assert!(red_in(&img, x5 - 12.0, x5 + 12.0, top, top + 50.0) > 0);
    assert_eq!(
        red_in(&img, p.x + p.width + 2.0, WIDTH as f32, top, top + 50.0),
        0,
        "the cell at 10 is not drawn past the plot"
    );
}

/// A fitted layout keeps room for the table below the plot: the plot
/// shrinks by at least the offset and the two rows.
#[test]
fn a_fitted_layout_keeps_room_for_the_table() {
    let without = chart(vec![], LayoutState::Fitted);
    let with = chart(vec![table(at_risk(30.0))], LayoutState::Fitted);
    let (a, b) = (plot(&without, 1.0), plot(&with, 1.0));
    assert!(b.height < a.height, "{a:?} -> {b:?}");
    assert!(
        b.y + b.height + 30.0 + 2.0 * 14.0 <= HEIGHT as f32,
        "the band holds the offset and both rows: {b:?}"
    );
    let mut r = renderer();
    let img = export(&mut r, &with, 1.0);
    let bottom = b.y + b.height;
    assert!(red_in(&img, b.x, b.x + b.width, bottom + 30.0, HEIGHT as f32) > 0);
    // The whole table is inside the chart: no red on the last pixel row.
    assert_eq!(
        red_in(&img, 0.0, WIDTH as f32, HEIGHT as f32 - 1.0, HEIGHT as f32),
        0
    );
}

/// The table is hit as one item; a drag moves it away from or toward the
/// plot edge by the drag across the axis and ignores the drag along it; a
/// drag into the plot is refused.
#[test]
fn the_table_hits_and_drags_its_offset() {
    let r = renderer();
    let chart = chart(vec![table(at_risk(30.0))], LayoutState::Fitted);
    let area = chart.config().chart_area.0;
    let view = r
        .create_chart_view(&chart, area, renderer::ViewOptions::new())
        .unwrap();
    let map = view.annotation_map();
    let id = map.find(0).expect("the table is drawn");
    let bounds = map.bounds(id).unwrap();
    let p = plot(&chart, 1.0);
    assert!(bounds.y >= p.y + p.height + 29.0, "{bounds:?} {p:?}");
    let centre = [p.x + 0.5 * p.width, bounds.y + 0.25 * bounds.height];
    assert_eq!(
        map.hit_test(centre)
            .and_then(|h| map.element(h))
            .map(|e| e.index),
        Some(0)
    );

    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.drag_by(&mut layer, id, 25.0, 10.0),
        Some(NudgeResult::Moved)
    );
    let AnnotationKind::Table(moved) = &layer.items[0].kind else {
        unreachable!()
    };
    assert_eq!(moved.offset, 40.0);
    assert_eq!(moved.positions, vec![0.0, 5.0, 10.0]);

    let mut layer = chart.config().annotations.clone();
    let unchanged = layer.clone();
    assert!(matches!(
        map.drag_by(&mut layer, id, 0.0, -31.0),
        Some(NudgeResult::Rejected(_))
    ));
    assert_eq!(layer, unchanged);
}

/// The vector export writes the cells as text.
#[test]
fn the_vector_export_writes_the_cells() {
    let mut r = renderer();
    let chart = chart(vec![table(at_risk(30.0))], LayoutState::Fitted);
    let svg = r
        .export_svg(
            renderer::ExportSource::chart(&chart, &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    // The glyphs are paths: one red group per label and per cell.
    let groups = svg
        .split("<g transform")
        .filter(|g| g.contains("fill=\"#ff0000\""))
        .count();
    assert_eq!(groups, 2 + 6, "two labels and six cells");
}

/// A table of 200,000 positions draws: no count is capped, and only the
/// cells inside the span are drawn.
#[test]
fn a_table_far_past_any_cap_draws() {
    let mut r = renderer();
    let n = 200_000;
    let positions: Vec<f64> = (0..n).map(|i| i as f64 * 0.5).collect();
    let line = TableLine::new("n", (0..n).map(|i| (i % 10).to_string()).collect());
    let t = TableAnnotation::new(
        AnnotationAxis::X,
        DockSide::Bottom,
        20.0,
        positions,
        vec![line.clone(), line.clone(), line],
    )
    .with_style(TableStyle::new().with_color(RED).with_font_size(8.0));
    let chart = chart(vec![table(t)], LayoutState::Fitted);
    let img = export(&mut r, &chart, 1.0);
    let p = plot(&chart, 1.0);
    let top = p.y + p.height + 20.0;
    for k in [0.0, 0.5, 1.0] {
        let x = p.x + k * p.width;
        assert!(red_in(&img, x - 6.0, x + 6.0, top, top + 40.0) > 0, "{k}");
    }
    assert_eq!(
        red_in(&img, p.x + p.width + 8.0, WIDTH as f32, top, top + 40.0),
        0
    );
}

/// A line with a cell count other than the positions' is refused.
#[test]
fn a_ragged_table_is_refused() {
    let mut r = renderer();
    let mut t = at_risk(10.0);
    t.lines[1].cells.pop();
    let chart = chart(vec![table(t)], LayoutState::Fixed);
    let Err(err) = r.register_chart(chart.config().clone(), Vec::new()) else {
        panic!("a ragged table registered");
    };
    assert!(format!("{err}").contains("annotation table"), "{err}");
}

/// The table round-trips through the config document.
#[test]
fn the_table_round_trips_through_the_config() {
    let mut t = at_risk(30.0);
    t.title = Some(renderer::text::RichText::plain(
        "Number at risk",
        RED,
        14.0,
        "",
    ));
    let chart = chart(vec![table(t)], LayoutState::Fitted);
    let json = serde_json::to_string(chart.config()).unwrap();
    assert!(
        json.contains("\"Table\"") && json.contains("Arm A"),
        "{}",
        &json[json.find("annotations").unwrap_or(0)..][..600.min(json.len())]
    );
    let back: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.annotations, chart.config().annotations);
}

/// A table at the largest allowed font exports at 2x: the rule reads the
/// stored sizes, not the scaled ones.
#[test]
fn a_large_font_table_exports_at_2x() {
    let mut r = renderer();
    let mut t = at_risk(10.0);
    t.style.font_size = 160.0;
    t.style.line_gap = 1024.0;
    t.offset = 4096.0;
    let mut t2 = at_risk(10.0);
    t2.style.font_size = 160.0;
    let chart = chart(vec![table(t), table(t2)], LayoutState::Fixed);
    r.register_chart(chart.config().clone(), Vec::new())
        .expect("the stored sizes are in range");
    let img = export(&mut r, &chart, 2.0);
    assert_eq!(img.width, 2 * WIDTH);
}
