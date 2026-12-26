//! A multichannel image (`DataRenderType::ChannelImage`, #662) through the
//! public renderer API: the additive drawing at 1x and 2x, the window,
//! gamma and visibility of each channel, the pick, the selection outline,
//! `step_selection`, the registration rules and a channel count past any
//! fixed size.
//!
//! House pattern (mirrors `rgb_image_render.rs`): every assertion names the
//! pixel a cell lands on through the `Centers` lattice (the cell of column
//! `c`, row `r` is the unit box around `(1 + c, 1 + r)`), and the expected
//! colour is the documented sum, computed here from the cell's values.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    cell, col as col_f64, data_to_px, pixel_at as pixel, renderer_16mib as renderer,
    save_png as save, to8,
};

use renderer::ColumnSource;
use renderer::View3d;
use renderer::data_config::{MatrixOrientation, MatrixRef, Shading};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    ChannelImageSeries, Chart, Color, DataRenderType, DataSelectionsConfig, FiggyError,
    GpuPickRequest, ImageChannel, PickedDataRef, RasterImage, Renderer, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// The lattice: three columns by two rows of unit cells centred at
/// `x = 1..=3`, `y = 1..=2`.
const COLS: usize = 3;
const ROWS: usize = 2;

const NAN: f64 = f64::NAN;

/// The three channels: a nuclear stain in blue, a membrane marker in green
/// and a probe in magenta, each with its own window.
const COLORS: [[f32; 3]; 3] = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 1.0]];
const WINDOWS: [[f64; 2]; 3] = [[100.0, 300.0], [0.0, 10.0], [0.0, 2.0]];

/// The test card: channel `k`'s value at cell `(c, r)`. Each cell reads a
/// different mix: one channel alone, two, a sum past 1 (clamped), all three
/// at full (white), none (unpainted) and a quarter of each.
fn value(c: usize, r: usize, k: usize) -> f64 {
    let cell: [f64; 3] = match (c, r) {
        (0, 0) => [200.0, NAN, NAN],
        (1, 0) => [100.0, 5.0, NAN],
        (2, 0) => [400.0, 0.0, 1.0],
        (0, 1) => [300.0, 10.0, 2.0],
        (1, 1) => [NAN, NAN, NAN],
        (2, 1) => [150.0, 2.5, 0.5],
        _ => unreachable!("off the card"),
    };
    cell[k]
}

/// The cell where no channel has a value: unpainted and not picked.
const EMPTY: (usize, usize) = (1, 1);

fn center(c: usize, r: usize) -> (f64, f64) {
    (1.0 + c as f64, 1.0 + r as f64)
}

/// Uploads `{prefix}_x`, `{prefix}_y` and channel `k`'s grid as
/// `{prefix}_k{k}_{c}` (one constituent column per lattice column) for
/// `channels` channels whose values `value(c, r, k)` gives.
fn upload(
    r: &mut Renderer,
    prefix: &str,
    cols: usize,
    rows: usize,
    channels: usize,
    value: impl Fn(usize, usize, usize) -> f64,
) -> Vec<Vec<String>> {
    let x = col_f64((0..cols).map(|c| center(c, 0).0).collect());
    let y = col_f64((0..rows).map(|r| center(0, r).1).collect());
    let mut grids = Vec::new();
    let mut ids = Vec::new();
    for k in 0..channels {
        let mut channel_ids = Vec::new();
        for c in 0..cols {
            grids.push(col_f64((0..rows).map(|r| value(c, r, k)).collect()));
            channel_ids.push(format!("{prefix}_k{k}_{c}"));
        }
        ids.push(channel_ids);
    }
    let x_id = format!("{prefix}_x");
    let y_id = format!("{prefix}_y");
    let mut batch: Vec<(&str, &dyn ColumnSource)> = vec![(&x_id, &x), (&y_id, &y)];
    for (id, column) in ids.iter().flatten().zip(&grids) {
        batch.push((id.as_str(), column));
    }
    r.add_columns(&batch).expect("image upload");
    ids
}

fn matrix(columns: &[String]) -> MatrixRef {
    MatrixRef::new(columns.to_vec(), MatrixOrientation::ColumnsAreX)
}

fn rgb(c: [f32; 3]) -> Color {
    Color::new(c[0], c[1], c[2], 1.0)
}

/// The card's three channels over `{prefix}_x`, `{prefix}_y`.
fn card_channels(ids: &[Vec<String>]) -> Vec<ImageChannel> {
    (0..3)
        .map(|k| {
            ImageChannel::new(matrix(&ids[k]), rgb(COLORS[k]), WINDOWS[k])
                .with_name(["DAPI", "GFP", "FISH"][k])
        })
        .collect()
}

fn image(prefix: &str, channels: Vec<ImageChannel>) -> SeriesConfig {
    SeriesConfig::channel_image(
        "img",
        format!("{prefix}_x"),
        format!("{prefix}_y"),
        channels,
    )
}

/// Grid, legend and axes off, no colourbar, a brown plot background; the
/// lattice's cells sit inside 0.5..3.5 by 0.5..2.5, with room past them on
/// every side.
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
    config.colorbar = None;
    // A background no cell of the card paints, so a white cell and an
    // unpainted one differ.
    config.plot_background = Some(Color::from_rgb8(90, 60, 30));
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 4.0);
    chart.set_y_range(0.0, 3.0);
    chart
}

/// The documented colour of a cell: each drawn channel adds
/// `color · clamp((v − lo) / (hi − lo), 0, 1)^gamma`, a missing value adds
/// nothing, and the sum is clamped to 1. `None` where no channel has a
/// value.
fn expected(channels: &[ImageChannel], values: &[f64]) -> Option<Color> {
    let mut sum = [0.0f64; 3];
    let mut any = false;
    for (channel, v) in channels.iter().zip(values) {
        if !channel.visible || !v.is_finite() {
            continue;
        }
        any = true;
        let [lo, hi] = channel.window;
        let t = ((v - lo) / (hi - lo))
            .clamp(0.0, 1.0)
            .powf(f64::from(channel.gamma));
        let c = channel.color;
        for (s, w) in sum.iter_mut().zip([c.r, c.g, c.b]) {
            *s += f64::from(w) * t;
        }
    }
    any.then(|| {
        let s = sum.map(|s| s.min(1.0) as f32);
        Color::new(s[0], s[1], s[2], 1.0)
    })
}

/// The pixel is `want` within the two rounding steps (f32 channel maths,
/// 8-bit quantization).
fn assert_colour_at(img: &RasterImage, at: (f64, f64), want: Color, what: &str) {
    let got = pixel(img, at).map(i32::from);
    let expected = [to8(want.r), to8(want.g), to8(want.b), to8(want.a)];
    assert!(
        got.iter().zip(expected).all(|(g, e)| (*g - e).abs() <= 2),
        "{what} at px {at:?}: got {got:?}, expected {expected:?}"
    );
}

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::panel(scale),
    )
    .block_on()
    .unwrap()
}

/// Checks every cell of the card against `expected` at `scale`, and that
/// nothing is painted past the lattice (the brown background shows).
fn assert_card(
    img: &RasterImage,
    chart: &Chart,
    channels: &[ImageChannel],
    scale: f64,
    what: &str,
) {
    let background = pixel(img, data_to_px(chart, 0.3, 1.0, scale));
    assert_eq!(background, [90, 60, 30, 255], "{what}: the plot background");
    for c in 0..COLS {
        for row in 0..ROWS {
            let (x, y) = center(c, row);
            let at = data_to_px(chart, x, y, scale);
            let values: Vec<f64> = (0..channels.len()).map(|k| value(c, row, k)).collect();
            match expected(channels, &values) {
                None => assert_eq!(
                    pixel(img, at),
                    background,
                    "{what}: ({c}, {row}) has no drawn value and is unpainted at {scale}x"
                ),
                Some(want) => assert_colour_at(
                    img,
                    at,
                    want,
                    &format!("{what}: the centre of ({c}, {row}) at {scale}x"),
                ),
            }
        }
    }
    for (x, y) in [(3.7, 1.0), (2.0, 0.3), (2.0, 2.7)] {
        assert_eq!(
            pixel(img, data_to_px(chart, x, y, scale)),
            background,
            "{what}: ({x}, {y}) is past the lattice at {scale}x"
        );
    }
}

/// The channels add: one alone, two mixed, a sum past 1 clamped, white, a
/// cell with no value unpainted, at 1x and 2x; a cell edge sits where the
/// lattice puts it.
#[test]
fn channels_add_their_colours_at_1x_and_2x() {
    let mut r = renderer();
    let ids = upload(&mut r, "img", COLS, ROWS, 3, value);
    let chart = chart();
    let channels = card_channels(&ids);
    let series = [image("img", channels.clone())];
    for scale in [1.0f64, 2.0] {
        let img = export(&mut r, &chart, &series, scale as f32);
        save(&format!("channel-image-{scale}x"), &img);
        assert_eq!(
            (img.width, img.height),
            (
                (WIDTH as f64 * scale) as u32,
                (HEIGHT as f64 * scale) as u32
            )
        );
        assert_card(&img, &chart, &channels, scale, "three channels");
        // The edge between (0, 0) and (1, 0) is at x = 1.5.
        let left = expected(&channels, &[200.0, NAN, NAN]).unwrap();
        let right = expected(&channels, &[100.0, 5.0, NAN]).unwrap();
        assert_colour_at(
            &img,
            data_to_px(&chart, 1.45, 1.0, scale),
            left,
            "0.45 to (1, 0)",
        );
        assert_colour_at(
            &img,
            data_to_px(&chart, 1.55, 1.0, scale),
            right,
            "0.55 to (1, 0)",
        );
    }
    // The documented sums, spelled out for three of the cells.
    assert_eq!(
        expected(&channels, &[400.0, 0.0, 1.0]),
        Some(Color::new(0.5, 0.0, 1.0, 1.0)),
        "blue 1 plus magenta 0.5 clamps blue"
    );
    assert_eq!(
        expected(&channels, &[300.0, 10.0, 2.0]),
        Some(Color::new(1.0, 1.0, 1.0, 1.0)),
        "all three at full are white"
    );
    assert_eq!(expected(&channels, &[NAN, NAN, NAN]), None);
}

/// A channel's gamma bends its ramp, a hidden channel adds nothing (a cell
/// only it covered goes unpainted), and an image with every channel hidden
/// paints nothing. The edits rewrite only the channel table: the same
/// columns are drawn.
#[test]
fn gamma_and_visibility_edit_one_channel() {
    let mut r = renderer();
    let ids = upload(&mut r, "img", COLS, ROWS, 3, value);
    let chart = chart();
    let mut channels = card_channels(&ids);
    channels[1] = channels[1].clone().with_gamma(2.0);
    let img = export(&mut r, &chart, &[image("img", channels.clone())], 1.0);
    save("channel-image-gamma", &img);
    assert_card(&img, &chart, &channels, 1.0, "green at gamma 2");
    assert_eq!(
        expected(&channels, &[100.0, 5.0, NAN]),
        Some(Color::new(0.0, 0.25, 0.0, 1.0)),
        "a half-way green at gamma 2 is a quarter"
    );
    channels[0] = channels[0].clone().with_visible(false);
    let img = export(&mut r, &chart, &[image("img", channels.clone())], 1.0);
    save("channel-image-hidden", &img);
    assert_card(&img, &chart, &channels, 1.0, "blue hidden");
    assert_eq!(
        expected(&channels, &[200.0, NAN, NAN]),
        None,
        "the cell only blue covered is unpainted"
    );
    for channel in &mut channels {
        channel.visible = false;
    }
    let img = export(&mut r, &chart, &[image("img", channels.clone())], 1.0);
    let background = pixel(&img, data_to_px(&chart, 0.3, 1.0, 1.0));
    for c in 0..COLS {
        for row in 0..ROWS {
            let (x, y) = center(c, row);
            assert_eq!(
                pixel(&img, data_to_px(&chart, x, y, 1.0)),
                background,
                "every channel hidden: ({c}, {row}) is unpainted"
            );
        }
    }
}

/// Interpolated shading blends each channel between the sample points
/// before its window, gamma and colour apply.
#[test]
fn interpolated_shading_blends_each_channel() {
    let mut r = renderer();
    // One green channel over a 2 by 2 lattice of 0, 1, 1, 0: the centre of
    // the quad is the mean, 0.5.
    let ids = upload(&mut r, "lerp", 2, 2, 1, |c, row, _| ((c + row) % 2) as f64);
    let chart = chart();
    let channel = ImageChannel::new(matrix(&ids[0]), Color::new(0.0, 1.0, 0.0, 1.0), [0.0, 1.0]);
    let series = [
        image("lerp", Vec::new()).with_render_type(DataRenderType::ChannelImage(
            ChannelImageSeries::new(vec![channel]).with_shading(Shading::Interpolated),
        )),
    ];
    let img = export(&mut r, &chart, &series, 1.0);
    save("channel-image-interpolated", &img);
    assert_colour_at(
        &img,
        data_to_px(&chart, 1.5, 1.5, 1.0),
        Color::new(0.0, 0.5, 0.0, 1.0),
        "the quad's centre",
    );
    assert_colour_at(
        &img,
        data_to_px(&chart, 1.1, 1.1, 1.0),
        Color::new(0.0, 0.18, 0.0, 1.0),
        "near the zero corner: 0.1 · 0.9 + 0.9 · 0.1",
    );
}

fn request(at: (f64, f64)) -> GpuPickRequest {
    GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        0.0,
    )
}

/// The pick answers the cell the image painted, including a cell only one
/// channel covers, nothing at the cell without a value or past the lattice;
/// the picked cell steps over the grid and is outlined.
#[test]
fn the_pick_steps_and_outlines_the_cell() {
    let mut r = renderer();
    let ids = upload(&mut r, "img", COLS, ROWS, 3, value);
    let chart = chart();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(
            chart.config().clone(),
            vec![image("img", card_channels(&ids))],
        )
        .unwrap();
    let mut pick = |at: (f64, f64)| {
        cell(
            test_gpu::block_on(
                r.chart_mut(id)
                    .unwrap()
                    .pick_data(request(at))
                    .unwrap()
                    .resolve(),
            )
            .unwrap(),
        )
    };
    for c in 0..COLS {
        for row in 0..ROWS {
            let (x, y) = center(c, row);
            let want = ((c, row) != EMPTY).then_some((c, row));
            assert_eq!(
                pick(data_to_px(&chart, x, y, 1.0)),
                want,
                "the centre of ({c}, {row})"
            );
        }
    }
    assert_eq!(
        pick(data_to_px(&chart, 0.3, 1.0, 1.0)),
        None,
        "past the lattice"
    );
    r.chart_mut(id).unwrap().remove().unwrap();

    // `step_selection` walks the lattice as any matrix cell.
    let mut stepped = chart.config().clone();
    stepped.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::MatrixCell {
                source_id: None,
                series_id: "img".into(),
                x_index: 0,
                y_index: 0,
            }]),
        );
    let series = vec![image("img", card_channels(&ids))];
    let len = |id: &str| match id {
        "img_x" => Some(COLS),
        "img_y" => Some(ROWS),
        _ => Some(ROWS),
    };
    assert_eq!(stepped.step_selection(&series, 1, 1, len), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::MatrixCell {
            x_index: 1,
            y_index: 1,
            ..
        }
    ));

    // The picked highlight outlines the cell (2, 0), 1.5..2.5 by 0.5..1.5.
    let mut chart = chart;
    let highlight = Color::new(1.0, 0.5, 0.0, 1.0);
    let width_px = 3.0f32;
    chart.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::MatrixCell {
                source_id: None,
                series_id: "img".into(),
                x_index: 2,
                y_index: 0,
            }])
            .with_highlight_color(highlight)
            .with_outline_width_px(width_px)
            .with_point_radius_extra_px(0.0)
            .with_contour_width_extra_px(0.0),
    );
    let img = export(&mut r, &chart, &series, 1.0);
    save("channel-image-selected", &img);
    let (left, top) = data_to_px(&chart, 2.5, 1.5, 1.0);
    let (right, bottom) = data_to_px(&chart, 3.5, 0.5, 1.0);
    let is_selection =
        |p: [u8; 4]| p[3] > 180 && p[0] > 180 && (100..=155).contains(&p[1]) && p[2] < 50;
    let mut near_each_edge = [0usize; 4];
    for y in 0..img.height {
        for x in 0..img.width {
            let p = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            if !is_selection(pixel(&img, p)) {
                continue;
            }
            let distances = [p.0 - left, right - p.0, p.1 - top, bottom - p.1];
            let nearest = distances.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                nearest >= -1.0 && nearest <= f64::from(width_px) + 1.0,
                "highlight pixel {p:?} is {nearest:.2} px from the nearest edge"
            );
            let k = distances
                .iter()
                .position(|d| (*d - nearest).abs() < 1e-9)
                .unwrap();
            near_each_edge[k] += 1;
        }
    }
    for (k, n) in near_each_edge.iter().enumerate() {
        assert!(*n >= 4, "edge {k} carries {n} of the outline's pixels");
    }
}

/// The cells a row set highlights (#651), as `y * x_cells + x`, are
/// outlined exactly as the same cells picked, at 1x and 2x; a row past the
/// lattice draws nothing, and a picked cell exports as its row.
#[test]
fn highlighted_cells_outline_as_picked_cells() {
    let mut r = renderer();
    let ids = upload(&mut r, "img", COLS, ROWS, 3, value);
    let rows = [2u32, 3, 99];
    r.upsert_row_set("sel", &renderer::RowSetSource { rows: &&rows[..] })
        .unwrap();
    let plain = vec![image("img", card_channels(&ids))];
    let mut highlighted = plain.clone();
    highlighted[0].highlight_rows = Some("sel".into());
    let look = DataSelectionsConfig::new()
        .with_highlight_color(Color::new(1.0, 0.5, 0.0, 1.0))
        .with_outline_width_px(3.0);
    let cells = [(2, 0), (0, 1)];
    let mut picked = chart();
    picked.config_mut().picked_data = Some(
        look.clone().with_refs(
            cells
                .iter()
                .map(|&(x_index, y_index)| PickedDataRef::MatrixCell {
                    source_id: None,
                    series_id: "img".into(),
                    x_index,
                    y_index,
                })
                .collect(),
        ),
    );
    let mut linked = chart();
    linked.config_mut().picked_data = Some(look);
    for scale in [1.0f32, 2.0] {
        let want = export(&mut r, &picked, &plain, scale);
        assert!(
            want.rgba != export(&mut r, &chart(), &plain, scale).rgba,
            "{scale}x: the picked outlines draw"
        );
        let got = export(&mut r, &linked, &highlighted, scale);
        assert!(
            got.rgba == want.rgba,
            "{scale}x: highlighted cells outline as picked ones"
        );
    }
    let id = r.register_chart(picked.config().clone(), plain).unwrap();
    let exported: Vec<u32> = r.chart(id).unwrap().selected_rows("img").unwrap().collect();
    assert_eq!(exported, [2, 3]);
}

/// Registration names what a channel image cannot read: no channel,
/// channels on different lattices, a bad window or gamma, an opacity past
/// 1, a 3D view, a polar chart, an unregistered column of a later channel
/// and a streamed source.
#[test]
fn registration_names_what_a_channel_image_cannot_read() {
    let mut r = renderer();
    let ids = upload(&mut r, "img", COLS, ROWS, 3, value);
    let chart = chart();
    let reason = |r: &mut Renderer, config: &renderer::Config, series: SeriesConfig| {
        let what = format!("{:?}", series.render_type);
        match r.register_chart(config.clone(), vec![series]) {
            Err(FiggyError::InvalidSeriesConfig { kind: reason, .. }) => reason,
            other => panic!("registered {what}: {other:?}"),
        }
    };
    let with = |edit: &dyn Fn(&mut Vec<ImageChannel>)| {
        let mut channels = card_channels(&ids);
        edit(&mut channels);
        image("img", channels)
    };
    use renderer::RuleKind;
    let cases: Vec<(SeriesConfig, RuleKind)> = vec![
        (with(&|c| c.clear()), RuleKind::ImageNoChannels),
        (
            with(&|c| {
                c[2].matrix.columns.truncate(COLS - 1);
            }),
            RuleKind::ImageChannelColumns,
        ),
        (
            with(&|c| c[1].matrix.orientation = MatrixOrientation::ColumnsAreY),
            RuleKind::ImageChannelLattice,
        ),
        (
            with(&|c| c[0].window = [1.0, 1.0]),
            RuleKind::ImageChannelWindow,
        ),
        (
            with(&|c| c[0].window = [2.0, 1.0]),
            RuleKind::ImageChannelWindow,
        ),
        (
            with(&|c| c[1].window = [NAN, 1.0]),
            RuleKind::ImageChannelWindow,
        ),
        (with(&|c| c[2].gamma = 0.0), RuleKind::ImageChannelGamma),
        (
            with(&|c| c[2].gamma = f32::NAN),
            RuleKind::ImageChannelGamma,
        ),
    ];
    for (series, want) in cases {
        assert_eq!(reason(&mut r, chart.config(), series), want);
    }
    let mut opaque = image("img", card_channels(&ids));
    if let DataRenderType::ChannelImage(series) = &mut opaque.render_type {
        series.opacity = 1.5;
    }
    assert_eq!(
        reason(&mut r, chart.config(), opaque),
        RuleKind::ImageOpacity
    );
    let mut three_d = chart.config().clone();
    three_d.set_view_3d(Some(View3d::default()));
    assert_eq!(
        reason(&mut r, &three_d, image("img", card_channels(&ids))),
        RuleKind::View3dImage
    );
    let mut polar = chart.config().clone();
    polar.set_polar(Some(renderer::PolarOptions::default()));
    assert_eq!(
        reason(&mut r, &polar, image("img", card_channels(&ids))),
        RuleKind::PolarImage
    );
    let unregistered = with(&|c| c[2].matrix.columns[0] = "nowhere".into());
    assert!(
        r.register_chart(chart.config().clone(), vec![unregistered])
            .is_err(),
        "an unregistered column of the third channel is refused"
    );
    // A streamed source is refused before any chunk is requested (rule 8).
    let streamed = |id: &str| renderer::StreamColumn {
        id: id.into(),
        len: COLS as u64,
        revision: 1,
        encoding: renderer::StreamEncoding::ScalarF32,
        replay: renderer::StreamReplay::RandomAccess,
        statistics: renderer::StreamStatistics::Unknown,
    };
    r.register_streamed_columns(vec![streamed("st_x"), streamed("st_y")])
        .unwrap();
    let mut over_stream = image("img", card_channels(&ids));
    over_stream.x_column = "st_x".into();
    over_stream.y_column = "st_y".into();
    let id = r
        .register_chart(chart.config().clone(), vec![over_stream])
        .expect("registration admits the columns; the streaming inspector names the rule");
    match r.inspect_streaming_capability(id) {
        Err(FiggyError::InvalidSeriesConfig {
            series_id,
            kind: reason,
        }) => {
            assert_eq!(series_id, "img");
            assert_eq!(reason, RuleKind::StreamedImage);
        }
        other => panic!(
            "expected the streamed rejection, got {:?}",
            other.map(|_| ())
        ),
    }
    r.chart_mut(id).unwrap().remove().unwrap();
    // No colourbar is needed: the chart has none and the image registers.
    let id = r
        .register_chart(
            chart.config().clone(),
            vec![image("img", card_channels(&ids))],
        )
        .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// Rule 10: a channel count past any fixed size draws every channel. 299
/// grey channels each add a 299th of white, and a last, red channel has a
/// value only in the third cell: the first cell (every grey channel at
/// full) is white, the second (at half) mid grey, the third red.
#[test]
fn three_hundred_channels_all_add() {
    const N: usize = 300;
    let mut r = renderer();
    let ids = upload(&mut r, "many", 3, 2, N, |c, _, k| match (c, k == N - 1) {
        (0, false) => 1.0,
        (1, false) => 0.5,
        (2, true) => 1.0,
        _ => NAN,
    });
    let chart = chart();
    let share = 1.0 / (N - 1) as f32;
    let channels: Vec<ImageChannel> = ids
        .iter()
        .enumerate()
        .map(|(k, columns)| {
            let color = if k == N - 1 {
                Color::new(1.0, 0.0, 0.0, 1.0)
            } else {
                Color::new(share, share, share, 1.0)
            };
            ImageChannel::new(matrix(columns), color, [0.0, 1.0])
        })
        .collect();
    let img = export(&mut r, &chart, &[image("many", channels)], 1.0);
    save("channel-image-300", &img);
    let at = |c: usize| data_to_px(&chart, center(c, 0).0, 1.0, 1.0);
    assert_colour_at(
        &img,
        at(0),
        Color::new(1.0, 1.0, 1.0, 1.0),
        "299 channels at full",
    );
    assert_colour_at(
        &img,
        at(1),
        Color::new(0.5, 0.5, 0.5, 1.0),
        "299 channels at half",
    );
    assert_colour_at(
        &img,
        at(2),
        Color::new(1.0, 0.0, 0.0, 1.0),
        "the 300th channel alone",
    );
}

/// A channel image draws in a subplot beside its parent, at 1x and 2x,
/// where the subplot's own lattice puts it.
#[test]
fn a_channel_image_draws_in_a_subplot() {
    let mut r = renderer();
    let ids = upload(&mut r, "img", COLS, ROWS, 3, value);
    let channels = card_channels(&ids);
    let mut subplot = chart().config().clone();
    subplot.chart_area = ChartArea(Rect {
        x: WIDTH,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    let mut parent = chart();
    parent
        .config_mut()
        .subplots
        .push(renderer::Subplot::new(subplot.clone(), &["img"]));
    let series = [image("img", channels.clone())];
    for scale in [1.0f32, 2.0] {
        let document = r
            .export_rgba(
                renderer::ExportSource::chart(&parent, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("channel-image-subplot-{scale}x"), &document);
        let displayed = Chart::new(subplot.scaled(scale));
        let (x, y) = center(2, 1);
        assert_colour_at(
            &document,
            data_to_px(&displayed, x, y, 1.0),
            expected(&channels, &[150.0, 2.5, 0.5]).unwrap(),
            &format!("{scale}x: a quarter of each channel in the subplot"),
        );
    }
}
