//! The pick ink mask is drawn on demand (#569): a frame nothing picks draws
//! no mask, and the pick that reads a mask first draws each panel whose
//! data layer changed since its mask was drawn. `Renderer::ink_mask_draw_count`
//! (`test-internals`) counts the panels drawn.
//!
//! A pick answers from the chart as it stands, at its display placement:
//! after a data change with or without a frame in between, during a
//! sliding monotonic append, after a resize, on overlays and subplots and
//! on a 3D panel. A frame prepared before a pick still paints after it.
//!
//! A pick draws a mask only in a box around the window it reads (#692): at
//! least 256 x 256 mask texels, inside the panel. A later pick whose window
//! lies in the box draws nothing; one outside it draws its own box, and a
//! panel whose window the pick does not meet is not drawn. The counts below
//! place each pick against those boxes.
//!
//! Grid, legend, title and axis lines are off, so the only ink is the data.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, RED, markers, upload};
use test_gpu::BlockOn as _;
use test_gpu::shared_device;

use renderer::config::AxisOptions;
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, ChartId, Config, GpuPickRequest, LayerRef, MonotonicAppend, MonotonicChartDrawItem,
    MonotonicChartId, MonotonicRange, MonotonicSlices, OverlayLayer, PickResult,
    RegisteredChartDrawItem, Renderer, RendererDevice, SeriesConfig, View3d,
};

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

/// A bare chart whose area starts at `x`: x over 0..10, y over 0..100,
/// nothing drawn but data.
fn bare_at(x: u32) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x,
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
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 100.0);
    chart.config().clone()
}

/// One on-screen prepare of chart `id`, as a host's frame runs it. The view
/// and the prepared frame are dropped: a pick needs neither.
fn draw(r: &mut Renderer, id: ChartId) {
    let (config, panel, scale) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &chart,
            panel,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    r.prepare_registered(&mut [RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])
    .unwrap();
}

/// Where `(x, y)` of the axes `axes` gives lands on `config` at `scale`.
fn placed_on(
    config: &Config,
    axes: impl Fn(&Config) -> (AxisOptions, AxisOptions),
    x: f64,
    y: f64,
) -> (f32, f32) {
    let area = config.data_area().unwrap().0;
    let (ax, ay, aw, ah) = (
        area.x as f32,
        area.y as f32,
        area.width as f32,
        area.height as f32,
    );
    let (x_axis, y_axis) = axes(config);
    let fx = renderer::layout::axis_fraction(x, &x_axis, aw);
    let fy = renderer::layout::axis_fraction(y, &y_axis, ah);
    (ax + aw * fx, ay + ah * (1.0 - fy))
}

/// [`placed_on`] the config chart `id` is displayed with.
fn placed(r: &Renderer, id: ChartId, x: f64, y: f64) -> (f32, f32) {
    let (config, _, _) = r.chart(id).unwrap().display_config();
    placed_on(&config, base_axes, x, y)
}

fn base_axes(c: &Config) -> (AxisOptions, AxisOptions) {
    (c.bottom_x.clone(), c.left_y.clone())
}

fn overlay_axes(c: &Config) -> (AxisOptions, AxisOptions) {
    let (x, y) = c.scaling_axes(Some(0));
    (x.clone(), y.clone())
}

/// The layer `result` places series `id` on.
fn layer_of(result: &PickResult, id: &str) -> LayerRef {
    let datum = result.nearest.iter().find(|datum| datum.series_id == id);
    datum.expect("the series answers").layer
}

fn request(r: &Renderer, id: ChartId, at: (f32, f32), reach: f32) -> GpuPickRequest {
    let (_, panel, scale) = r.chart(id).unwrap().display_config();
    let document = r.chart(id).unwrap().config().document_area();
    let display = Rect {
        x: panel.x,
        y: panel.y,
        width: ((document.x + document.width) as f32 * scale) as u32,
        height: ((document.y + document.height) as f32 * scale) as u32,
    };
    GpuPickRequest::new([at.0, at.1], display, scale, reach)
}

fn pick(r: &mut Renderer, id: ChartId, at: (f32, f32), reach: f32) -> PickResult {
    let request = request(r, id, at, reach);
    r.chart_mut(id)
        .unwrap()
        .pick(request)
        .unwrap()
        .resolve_full_blocking()
        .unwrap()
}

fn hit_series(result: &PickResult) -> Option<(&str, usize)> {
    result
        .hit
        .as_ref()
        .map(|hit| (hit.series_id.as_str(), hit.point_index))
}

/// One dot at `(2, 20)` on a bare chart, shown once.
fn one_dot(r: &mut Renderer) -> ChartId {
    upload(r, "bx", vec![2.0]);
    upload(r, "by", vec![20.0]);
    let id = r
        .register_chart(bare_at(0), vec![markers("dot", "bx", "by", BLUE)])
        .unwrap();
    draw(r, id);
    id
}

fn move_dot(r: &mut Renderer, x: f64, y: f64) {
    r.upsert_column("bx", &harness::col(vec![x])).unwrap();
    r.upsert_column("by", &harness::col(vec![y])).unwrap();
}

/// Changed frames with no pick draw and allocate no mask. The first pick after a change
/// draws the panel once, and a later pick of the unchanged chart inside the
/// box it drew draws nothing; a hover outside the box draws its own (#692).
#[test]
fn a_frame_nothing_picks_draws_no_mask() {
    let mut r = renderer();
    let id = one_dot(&mut r);
    assert_eq!(r.ink_mask_draw_count(), 0, "the first prepare draws none");
    for step in 0..8 {
        move_dot(&mut r, 2.0 + f64::from(step) * 0.5, 20.0);
        draw(&mut r, id);
    }
    assert_eq!(r.ink_mask_draw_count(), 0, "eight changed frames, no pick");
    // No mask is allocated either: the live bytes grow by at least the
    // mask (4 bytes per panel pixel) at the first pick, not before.
    let unpicked = r.gpu_memory_usage().live_bytes();

    let at = placed(&r, id, 5.5, 20.0);
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 1, "the first pick draws the mask");
    let mask = 4 * u64::from(WIDTH) * u64::from(HEIGHT);
    let picked = r.gpu_memory_usage().live_bytes();
    assert!(
        picked >= unpicked + mask,
        "the mask is allocated by the first pick: {unpicked} -> {picked}, mask {mask}"
    );
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    // A hover that moves inside the box over an unchanged chart, and a
    // frame that redraws it unchanged, draw nothing. The box is centred on
    // `at` (295, 229): x 167..423, y 102..358.
    let near = placed(&r, id, 4.5, 40.0);
    assert_eq!(pick(&mut r, id, near, 1.0).hit, None);
    draw(&mut r, id);
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 1, "an unchanged chart draws none");
    // A hover above the box, at (377, 91), draws a box of its own (#692):
    // x 224..480, y 0..256, which holds `at` again.
    let away = placed(&r, id, 8.0, 80.0);
    assert_eq!(pick(&mut r, id, away, 1.0).hit, None);
    assert_eq!(r.ink_mask_draw_count(), 2, "a hover outside the box");
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 2);

    // One more change, shown and then picked: one more mask, whose box
    // around (345, 114), x 216..472 and y 0..256, holds `at`.
    move_dot(&mut r, 7.0, 70.0);
    draw(&mut r, id);
    assert_eq!(r.ink_mask_draw_count(), 2);
    let new = placed(&r, id, 7.0, 70.0);
    assert_eq!(hit_series(&pick(&mut r, id, new, 1.0)), Some(("dot", 0)));
    assert_eq!(
        pick(&mut r, id, at, 1.0).hit,
        None,
        "the old place is empty"
    );
    assert_eq!(r.ink_mask_draw_count(), 3);
}

/// An upload of a column the chart does not read moves the stamp and no
/// key: the next pick prepares the chart and draws nothing.
#[test]
fn an_unrelated_upload_draws_no_mask() {
    let mut r = renderer();
    let id = one_dot(&mut r);
    let at = placed(&r, id, 2.0, 20.0);
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 1);
    upload(&mut r, "elsewhere", vec![1.0, 2.0, 3.0]);
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 1);
}

/// A pick right after a data change, before any frame shows it, reads the
/// ink of the chart as it now stands: the nearest datum and the ink come
/// from the same data. The frame that follows draws no mask, and the pick
/// after it answers the same. Both places lie in one box (#692): the box
/// around `old` (181, 229) is x 53..309, y 102..358 and holds `new`
/// (246, 183).
#[test]
fn a_pick_right_after_a_data_change_reads_the_new_ink() {
    let mut r = renderer();
    let id = one_dot(&mut r);
    let old = placed(&r, id, 2.0, 20.0);
    let new = placed(&r, id, 4.0, 40.0);
    assert_eq!(hit_series(&pick(&mut r, id, old, 1.0)), Some(("dot", 0)));
    move_dot(&mut r, 4.0, 40.0);
    let before = (pick(&mut r, id, old, 1.0), pick(&mut r, id, new, 1.0));
    assert_eq!(before.0.hit, None, "the old place is empty");
    assert_eq!(hit_series(&before.1), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 2);
    draw(&mut r, id);
    let after = (pick(&mut r, id, old, 1.0), pick(&mut r, id, new, 1.0));
    assert_eq!(after.0.hit, before.0.hit);
    assert_eq!(hit_series(&after.1), hit_series(&before.1));
    assert_eq!(r.ink_mask_draw_count(), 2, "the frame's mask was drawn");
}

/// A series edit (the marker's colour does not move ink, its removal does)
/// is picked up without a frame.
#[test]
fn a_pick_right_after_a_series_edit_reads_the_new_ink() {
    let mut r = renderer();
    upload(&mut r, "bx", vec![2.0]);
    upload(&mut r, "by", vec![20.0]);
    upload(&mut r, "cx", vec![7.0]);
    upload(&mut r, "cy", vec![70.0]);
    let both = vec![
        markers("dot", "bx", "by", BLUE),
        markers("other", "cx", "cy", RED),
    ];
    let id = r.register_chart(bare_at(0), both.clone()).unwrap();
    draw(&mut r, id);
    let other = placed(&r, id, 7.0, 70.0);
    assert_eq!(
        hit_series(&pick(&mut r, id, other, 1.0)),
        Some(("other", 0))
    );
    r.chart_mut(id)
        .unwrap()
        .set_series(both[..1].to_vec())
        .unwrap();
    assert_eq!(pick(&mut r, id, other, 1.0).hit, None);
    let dot = placed(&r, id, 2.0, 20.0);
    assert_eq!(hit_series(&pick(&mut r, id, dot, 1.0)), Some(("dot", 0)));
}

/// After a resize of the display the pick reads a mask drawn at the new
/// placement, with or without a frame in between.
#[test]
fn a_pick_after_a_resize_reads_the_new_placement() {
    for shown in [false, true] {
        let mut r = renderer();
        let id = one_dot(&mut r);
        let at = placed(&r, id, 2.0, 20.0);
        assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
        r.chart_mut(id)
            .unwrap()
            .set_display(Some((2 * WIDTH, 2 * HEIGHT)))
            .unwrap();
        if shown {
            draw(&mut r, id);
        }
        let resized = placed(&r, id, 2.0, 20.0);
        assert!(
            (resized.0 - 2.0 * at.0).abs() < 2.0 && (resized.1 - 2.0 * at.1).abs() < 2.0,
            "the display doubled: {at:?} -> {resized:?}"
        );
        assert_eq!(
            hit_series(&pick(&mut r, id, resized, 1.0)),
            Some(("dot", 0)),
            "shown {shown}"
        );
        // An empty place inside the box drawn around `resized` (361, 458),
        // x 233..489 and y 330..586 (#692).
        let empty = placed(&r, id, 3.0, 30.0);
        assert_eq!(pick(&mut r, id, empty, 1.0).hit, None, "shown {shown}");
        assert_eq!(r.ink_mask_draw_count(), 2, "shown {shown}");
    }
}

/// `prepare_picking` draws the masks of a chart that has been shown, so
/// the first pick draws none; before the first frame it draws none and the
/// pick is still refused.
#[test]
fn prepare_picking_draws_the_masks_ahead_of_the_pick() {
    let mut r = renderer();
    upload(&mut r, "bx", vec![2.0]);
    upload(&mut r, "by", vec![20.0]);
    let id = r
        .register_chart(bare_at(0), vec![markers("dot", "bx", "by", BLUE)])
        .unwrap();
    r.chart_mut(id).unwrap().prepare_picking().unwrap();
    assert_eq!(r.ink_mask_draw_count(), 0, "not shown yet");
    let at = placed(&r, id, 2.0, 20.0);
    let refused = request(&r, id, at, 1.0);
    assert!(matches!(
        r.chart_mut(id).unwrap().pick(refused),
        Err(renderer::FiggyError::NotPrepared { .. })
    ));
    draw(&mut r, id);
    r.chart_mut(id).unwrap().prepare_picking().unwrap();
    assert_eq!(r.ink_mask_draw_count(), 1);
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 1);
}

/// A frame prepared before a pick still paints after it: the pick's
/// preparation writes no view, cache or pipeline the frame captured.
#[test]
fn a_frame_prepared_before_a_pick_paints_after_it() {
    let mut r = renderer();
    let id = one_dot(&mut r);
    let (config, panel, scale) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &chart,
            panel,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    let prepared = r
        .prepare_registered(&mut [RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .unwrap();
    let at = placed(&r, id, 2.0, 20.0);
    assert_eq!(hit_series(&pick(&mut r, id, at, 1.0)), Some(("dot", 0)));
    assert_eq!(r.ink_mask_draw_count(), 1);
    let image = harness::capture_prepared(&mut r, &prepared, (WIDTH, HEIGHT));
    let dot = harness::pixel_rounded(&image, at.0, at.1);
    assert!(harness::is_blue_rgba(dot), "the dot is painted: {dot:?}");
}

/// Each panel of a layered document has a mask of its own: a pick draws
/// the panels its window meets, an edit of one layer's data draws that
/// layer's again, and each layer hits with its own datum. The base and the
/// overlay share the left panel, the subplot has the right one; each pick
/// below lies in its panel's box (#692): the left box, drawn around `base`
/// (165, 237), is x 37..293 and y 104..360.
#[test]
fn overlays_and_subplots_draw_their_own_masks() {
    let mut r = renderer();
    upload(&mut r, "bx", vec![2.0]);
    upload(&mut r, "by", vec![20.0]);
    upload(&mut r, "ox", vec![150.0]);
    upload(&mut r, "oy", vec![25.0]);
    upload(&mut r, "sx", vec![3.0]);
    upload(&mut r, "sy", vec![30.0]);
    let mut x_axis = AxisOptions::overlay_x("own x", RED);
    x_axis.out_margin = 50.0;
    let mut chart = Chart::new(bare_at(0));
    chart.config_mut().overlays.push(
        OverlayLayer::new()
            .with_y_axis(AxisOptions::overlay_y("own y", RED))
            .with_link_x(false)
            .with_x_axis(x_axis)
            .with_series(vec!["over".into()]),
    );
    chart.set_overlay_x_range(0, 100.0, 200.0);
    chart.set_overlay_y_range(0, 0.0, 50.0);
    let mut config = chart.config().clone();
    config
        .subplots
        .push(renderer::Subplot::new(bare_at(WIDTH), &["sub"]));
    let series = vec![
        markers("base", "bx", "by", BLUE),
        markers("over", "ox", "oy", RED),
        markers("sub", "sx", "sy", RED),
    ];
    let id = r.register_chart(config, series).unwrap();
    draw(&mut r, id);
    let shown = r.chart(id).unwrap().display_config().0.into_owned();
    let base = placed_on(&shown, base_axes, 2.0, 20.0);
    let over = placed_on(&shown, overlay_axes, 150.0, 25.0);
    let sub = placed_on(&shown.subplots[0].config, base_axes, 3.0, 30.0);

    assert_eq!(hit_series(&pick(&mut r, id, base, 1.0)), Some(("base", 0)));
    assert_eq!(
        r.ink_mask_draw_count(),
        2,
        "base and overlay; the pick does not read the subplot"
    );
    let hit = pick(&mut r, id, over, 1.0);
    assert_eq!(hit_series(&hit), Some(("over", 0)));
    assert_eq!(layer_of(&hit, "over"), LayerRef::Overlay(0));
    assert_eq!(r.ink_mask_draw_count(), 2);
    let hit = pick(&mut r, id, sub, 1.0);
    assert_eq!(hit_series(&hit), Some(("sub", 0)));
    assert_eq!(layer_of(&hit, "sub"), LayerRef::Subplot(0));
    assert_eq!(
        r.ink_mask_draw_count(),
        3,
        "the subplot's, at its first pick"
    );

    // The overlay's point moves inside the left box; no frame shows it
    // before the pick.
    r.upsert_column("ox", &harness::col(vec![160.0])).unwrap();
    let moved = placed_on(&shown, overlay_axes, 160.0, 25.0);
    assert_eq!(hit_series(&pick(&mut r, id, moved, 1.0)), Some(("over", 0)));
    assert_eq!(pick(&mut r, id, over, 1.0).hit, None);
    assert_eq!(r.ink_mask_draw_count(), 4, "only the overlay's mask");
    // The subplot's point moves, and a frame shows it.
    r.upsert_column("sy", &harness::col(vec![60.0])).unwrap();
    draw(&mut r, id);
    let moved = placed_on(&shown.subplots[0].config, base_axes, 3.0, 60.0);
    assert_eq!(hit_series(&pick(&mut r, id, moved, 1.0)), Some(("sub", 0)));
    assert_eq!(pick(&mut r, id, sub, 1.0).hit, None);
    assert_eq!(hit_series(&pick(&mut r, id, base, 1.0)), Some(("base", 0)));
    assert_eq!(r.ink_mask_draw_count(), 5, "only the subplot's mask");
}

/// A 3D panel's mask is drawn through its camera on demand: the pick at a
/// drawn marker hits it, and after the heights change the pick reads the
/// new ink without a frame.
#[test]
fn a_3d_panel_draws_its_mask_on_demand() {
    let mut r = renderer();
    upload(&mut r, "x3", vec![0.5]);
    upload(&mut r, "y3", vec![0.5]);
    upload(&mut r, "z3", vec![0.2]);
    let mut config = bare_at(0);
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = 0.0;
        axis.max = 1.0;
    }
    config.set_view_3d(Some(View3d::default()));
    let mut cloud = markers("cloud", "x3", "y3", RED);
    cloud.z_column = Some("z3".into());
    let id = r.register_chart(config, vec![cloud]).unwrap();
    draw(&mut r, id);
    assert_eq!(r.ink_mask_draw_count(), 0);

    // Where the marker is drawn: the centre of the pixels the series
    // changes in an export of the chart as it stands.
    let marker = |r: &mut Renderer| {
        let export = |r: &mut Renderer, series: &[SeriesConfig]| {
            let chart = Chart::new(r.chart(id).unwrap().config().clone());
            r.export_rgba(
                renderer::ExportSource::chart(&chart, series),
                renderer::ExportOptions::document(1.0),
            )
            .block_on()
            .unwrap()
        };
        let series = r.chart(id).unwrap().series().to_vec();
        let (with, without) = (export(r, &series), export(r, &[]));
        let (mut x, mut y, mut n) = (0.0f32, 0.0f32, 0.0f32);
        for (index, (a, b)) in with
            .rgba
            .chunks_exact(4)
            .zip(without.rgba.chunks_exact(4))
            .enumerate()
        {
            if a != b {
                x += (index as u32 % with.width) as f32 + 0.5;
                y += (index as u32 / with.width) as f32 + 0.5;
                n += 1.0;
            }
        }
        assert!(n > 0.0, "the marker is drawn");
        (x / n, y / n)
    };
    let low = marker(&mut r);
    assert_eq!(hit_series(&pick(&mut r, id, low, 1.0)), Some(("cloud", 0)));
    assert_eq!(r.ink_mask_draw_count(), 1);

    r.upsert_column("z3", &harness::col(vec![0.9])).unwrap();
    let high = marker(&mut r);
    assert!(
        (high.1 - low.1).abs() > 20.0,
        "the marker moved on screen: {low:?} -> {high:?}"
    );
    assert_eq!(hit_series(&pick(&mut r, id, high, 1.0)), Some(("cloud", 0)));
    assert_eq!(
        pick(&mut r, id, low, 1.0).hit,
        None,
        "the old place is empty"
    );
    assert_eq!(r.ink_mask_draw_count(), 2);
}

const INTERVAL: f64 = 0.25;

fn sample(index: usize) -> f64 {
    50.0 + 30.0 * (index as f64 * 0.4).sin()
}

fn show_monotonic(r: &mut Renderer, id: MonotonicChartId) {
    let config = r.monotonic_chart_ref(id).unwrap().config().clone();
    let chart = Chart::new(config.clone());
    let mut view = r
        .create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())
        .unwrap();
    r.prepare_monotonic(&mut [MonotonicChartDrawItem {
        chart: id,
        view: &mut view,
    }])
    .unwrap();
}

/// The hit of a monotonic pick at sample `index`, placed by the chart's
/// document as it stands.
fn monotonic_hit(r: &mut Renderer, id: MonotonicChartId, index: usize) -> Option<usize> {
    let config = r.monotonic_chart_ref(id).unwrap().config().clone();
    let at = placed_on(&config, base_axes, index as f64 * INTERVAL, sample(index));
    r.monotonic_chart(id)
        .unwrap()
        .pick(GpuPickRequest::new(
            [at.0, at.1],
            config.chart_area.0,
            1.0,
            2.0,
        ))
        .unwrap()
        .resolve_blocking()
        .unwrap()
        .map(|hit| hit.point_index)
}

/// During a sliding append the frames draw no mask, and a pick between an
/// append and its frame reads the window as the append left it: the kept
/// point under the cursor answers its logical sample index (M6), and the
/// frame that follows draws nothing more.
#[test]
fn a_sliding_monotonic_append_draws_its_mask_on_demand() {
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(
            bare_at(0),
            vec![SeriesConfig::monotonic_line("m", "g", 0).color(BLUE)],
        )
        .unwrap();
    // Sparse: every sample is kept. The window is 0..10, 40 samples.
    let values: Vec<f64> = (0..80).map(sample).collect();
    r.monotonic_chart(id)
        .unwrap()
        .set_monotonic(
            "g",
            &MonotonicSlices::new(0.0, INTERVAL, &[&values[..40]]),
            MonotonicRange::X {
                min: 0.0,
                max: 10.0,
            },
        )
        .unwrap();
    show_monotonic(&mut r, id);
    let mut len = 40;
    let mut slide = |r: &mut Renderer, by: usize| {
        r.monotonic_chart(id)
            .unwrap()
            .append_monotonic(
                "g",
                &MonotonicSlices::new(0.0, INTERVAL, &[&values[len..len + by]]),
                MonotonicAppend::new(true),
            )
            .unwrap();
        len += by;
    };
    for _ in 0..5 {
        slide(&mut r, 2);
        show_monotonic(&mut r, id);
    }
    assert_eq!(r.ink_mask_draw_count(), 0, "five slides, no pick");

    // Shown, then picked.
    assert_eq!(monotonic_hit(&mut r, id, 30), Some(30));
    assert_eq!(r.ink_mask_draw_count(), 1);
    // Appended, picked, then shown: sample 49 entered the window with this
    // slide, and sample 12 left it.
    slide(&mut r, 4);
    assert_eq!(monotonic_hit(&mut r, id, 49), Some(49));
    assert_eq!(monotonic_hit(&mut r, id, 30), Some(30));
    assert_eq!(r.ink_mask_draw_count(), 2);
    show_monotonic(&mut r, id);
    assert_eq!(monotonic_hit(&mut r, id, 49), Some(49));
    assert_eq!(monotonic_hit(&mut r, id, 30), Some(30));
    assert_eq!(r.ink_mask_draw_count(), 2, "the frame's mask was drawn");
}
