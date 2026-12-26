//! Docked tracks (#647) through the public renderer API: tracks drawn by
//! existing series beside a parent's plot line up with its categories at 1x
//! and 2x, follow the parent's plot, stack outward, pick their own marks
//! and export the same bytes twice.
#![cfg(feature = "tracks")]
use test_gpu::BlockOn as _;

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, GREEN, RED, col, flat_style, is_blue, is_green, is_red, pixel};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{BarGroups, CategoryBarDirection, CategoryBarMode};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CategoryBarSeries, CellRef, Chart, Color, ColumnSource, Config, DataRenderType, DockSide,
    LayerRef, RasterImage, Renderer, RendererDevice, SeriesConfig, Subplot, TrackDock,
};

const WIDTH: u32 = 560;
const HEIGHT: u32 = 360;
/// Rows of the heatmap stand-in, bottom to top.
const ROWS: usize = 5;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_columns(&[
        (
            "row",
            &col((0..ROWS).map(|i| i as f64).collect()) as &dyn ColumnSource,
        ),
        (
            "value",
            &col((0..ROWS).map(|i| 2.0 + i as f64).collect()) as &dyn ColumnSource,
        ),
        (
            "count",
            &col((0..ROWS).map(|i| 1.0 + (i % 3) as f64).collect()) as &dyn ColumnSource,
        ),
    ])
    .unwrap();
    r
}

fn hbars(id: &str, value: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        value,
        "row",
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color)
                .with_style(flat_style())
                .with_labels(Default::default())
                .with_label_format(Default::default()),
        ),
    )
}

/// A chart of horizontal bars over `ROWS` categories on `left_y`, values
/// `0..max` across: no grid, legend or title.
fn bar_chart(max: f64) -> Config {
    let mut config = renderer::default::default_config();
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.chart_title.visible = false;
    config.left_y.categories = Some(
        (0..ROWS)
            .map(|i| Category::new(format!("g{i}"), format!("Gene {i}")))
            .collect(),
    );
    config.bottom_x.min = 0.0;
    config.bottom_x.max = max;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.95)
            .with_bar_gap(0.0),
    ));
    config
}

/// A track drawing horizontal bars, its own axes reduced to their lines.
fn track(series: &str, side: DockSide, thickness: f32, gap: f32) -> Subplot {
    let mut chart = bar_chart(4.0);
    chart.bottom_x.out_margin = 0.0;
    chart.left_y.out_margin = 0.0;
    chart.right_y.out_margin = 0.0;
    chart.top_x.out_margin = 0.0;
    chart.left_y.label_style.visible = false;
    chart.bottom_x.label_style.visible = false;
    Subplot::docked(chart, CellRef::Parent, side, thickness)
        .with_dock(Some(
            TrackDock::new(CellRef::Parent, side, thickness).with_gap(gap),
        ))
        .with_series(vec![series.into()])
}

/// The parent (red bars) with a green track on its left and two on its
/// right (blue, then green again further out).
fn document() -> (Chart, Vec<SeriesConfig>) {
    let mut config = bar_chart(8.0);
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.left_y.out_margin = 110.0;
    config.right_y.out_margin = 120.0;
    config
        .subplots
        .push(track("left", DockSide::Left, 40.0, 0.0));
    config
        .subplots
        .push(track("right", DockSide::Right, 30.0, 6.0));
    config
        .subplots
        .push(track("outer", DockSide::Right, 24.0, 4.0));
    let series = vec![
        hbars("heat", "value", RED),
        hbars("left", "count", GREEN),
        hbars("right", "count", BLUE),
        hbars("outer", "value", GREEN),
    ];
    (Chart::new(config), series)
}

fn bbox(
    img: &RasterImage,
    region: (u32, u32, u32, u32),
    pred: fn(&[u8]) -> bool,
) -> Option<(u32, u32, u32, u32)> {
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for y in region.1..region.3.min(img.height) {
        for x in region.0..region.2.min(img.width) {
            if pred(pixel(img, x, y)) {
                let b = found.get_or_insert((x, y, x, y));
                *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
            }
        }
    }
    found
}

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

/// Each row's bar in every track spans the same rows as the parent's bar
/// of that row, at 1x and 2x; the tracks sit beside the plot in stacking
/// order, and a second export is byte-equal.
#[test]
fn track_marks_line_up_with_the_parent_rows_at_1x_and_2x() {
    let mut r = renderer();
    let (chart, series) = document();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("docked_tracks_{scale}x"), &img);
        assert_eq!(img.rgba, export(&mut r, &chart, &series, scale).rgba);
        let mut placed = chart.config().clone();
        placed.place_docked_tracks();
        // Export pixels start at the document's corner.
        let origin = chart.config().document_area();
        assert_eq!(origin, placed.document_area());
        let mut da = placed.data_area().unwrap().0;
        da.x -= origin.x;
        da.y -= origin.y;
        let s = |v: u32| (v as f32 * scale).round() as u32;
        let (x0, x1) = (s(da.x), s(da.x + da.width));
        let row_h = da.height as f32 / ROWS as f32;
        for row in 0..ROWS {
            // Row 0 at the bottom; probe the middle half of the slot.
            let top = da.y as f32 + row_h * (ROWS - 1 - row) as f32;
            let (y0, y1) = (
                ((top + row_h * 0.25) * scale) as u32,
                ((top + row_h * 0.75) * scale) as u32,
            );
            let heat = bbox(&img, (x0, y0, x1, y1), is_red).expect("parent bar");
            let left = bbox(&img, (0, y0, x0, y1), is_green).expect("left track bar");
            let right = bbox(&img, (x1, y0, x1 + s(36), y1), is_blue).expect("right track bar");
            let outer =
                bbox(&img, (x1 + s(36), y0, img.width, y1), is_green).expect("outer track bar");
            // Full rows: every track's bar covers the row as the parent's.
            for (name, b) in [("left", left), ("right", right), ("outer", outer)] {
                assert_eq!((b.1, b.3), (heat.1, heat.3), "{scale}x row {row} {name}");
            }
            // The left track ends at the plot; the right ones start past
            // their gaps, the outer past the first.
            assert!(left.2 < x0, "{scale}x {left:?} {x0}");
            assert!(left.0 >= x0 - s(40) - 1, "{scale}x {left:?}");
            assert!(
                right.0 >= x1 + s(6) - 1 && right.2 <= x1 + s(36),
                "{scale}x {right:?}"
            );
            assert!(outer.0 >= x1 + s(40) - 1, "{scale}x {outer:?}");
        }
    }
}

/// Moving the parent's plot carries the tracks: a registered chart whose
/// plot is dragged redraws its tracks on the new plot, and the pick finds a
/// track's bar on the track's layer.
#[test]
fn tracks_follow_the_parent_and_pick_their_own_bars() {
    let mut r = renderer();
    let (chart, series) = document();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let measure = renderer::CpuTextMeasure::for_style(&chart.config().draw_style);
    let mut moved = r.chart(id).unwrap().config().clone();
    assert_eq!(
        moved.nudge(
            renderer::layout::Element::DataAreaEdge(renderer::layout::Side::Top),
            &measure,
            0.0,
            30.0
        ),
        renderer::layout::NudgeResult::Moved
    );
    r.chart_mut(id).unwrap().set_config(moved.clone()).unwrap();
    let stored = r.chart(id).unwrap().config().clone();
    let da = stored.data_area().unwrap().0;
    let left = stored.subplot_config(0).unwrap().data_area().unwrap().0;
    assert_eq!((left.y, left.height), (da.y, da.height));
    assert_eq!(left.x + left.width, da.x);

    // Pick the left track's bar of the top row on the track's layer.
    r.chart_mut(id)
        .unwrap()
        .set_active_layer(LayerRef::Subplot(0))
        .unwrap();
    let row_h = da.height as f32 / ROWS as f32;
    let at = [left.x as f32 + 2.5, da.y as f32 + row_h * 0.5];
    let request = renderer::GpuPickRequest::new(at, stored.document_area(), 1.0, 0.0);
    harness::show_for_pick(&mut r, id, &request);
    let picked = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    match picked {
        Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index: index,
            ..
        }) => {
            assert_eq!(series_id, "left");
            assert_eq!(index, ROWS - 1);
        }
        other => panic!("expected the left track's top bar, got {other:?}"),
    }
}
