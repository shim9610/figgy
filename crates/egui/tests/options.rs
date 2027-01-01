//! The 0.1.0 options: hover and selection switches, errors drawn in the
//! plot, a refused upload that is not retried, the device limits helper,
//! the capacity query and the polar angle labels.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{
    AngleLabels, BarChart, DataIndex, Error, FiggyContext, FiggyOptions, Line, PieChart, Plot,
    PolarPlot, RadarChart, RadarPolygon, Slice,
};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

const RED: egui::Color32 = egui::Color32::from_rgb(230, 40, 40);

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

/// A render state whose device holds at most `bytes` in one storage
/// binding and one buffer.
fn small_render_state(bytes: u64) -> egui_wgpu::RenderState {
    let mut setup = default_wgpu_setup();
    if let egui_wgpu::WgpuSetup::CreateNew(create) = &mut setup {
        let base = create.device_descriptor.clone();
        create.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = base(adapter);
            descriptor.required_limits.max_storage_buffer_binding_size = bytes;
            descriptor.required_limits.max_buffer_size = bytes;
            descriptor
        });
    }
    create_render_state(setup, egui_wgpu::RendererOptions::PREDICTABLE)
}

fn harness<'a, S: 'a>(
    render_state: &egui_wgpu::RenderState,
    options: FiggyOptions,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = render_state.clone();
    Harness::builder()
        .with_size(egui::vec2(480.0, 320.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(render_state.clone()))
        .build_ui_state(
            move |ui, state| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, options).expect("figgy context");
                }
                app(ui, state);
            },
            state,
        )
}

fn click<S>(harness: &mut Harness<'_, S>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(3);
}

fn near(pixel: image::Rgba<u8>, color: egui::Color32) -> bool {
    let [r, g, b, _] = pixel.0;
    r.abs_diff(color.r()) < 30 && g.abs_diff(color.g()) < 30 && b.abs_diff(color.b()) < 30
}

fn count_near(image: &image::RgbaImage, color: egui::Color32) -> usize {
    image.pixels().filter(|p| near(**p, color)).count()
}

fn shots(name: &str, image: &image::RgbaImage) {
    if let Ok(dir) = std::env::var("FIGGY_OPTIONS_SHOTS") {
        let _ = image.save(format!("{dir}/{name}.png"));
    }
}

// ---- hover and select ----

#[derive(Default)]
struct Switches {
    hover: bool,
    select: bool,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    rect: Option<egui::Rect>,
    id: Option<egui::Id>,
    errors: Vec<String>,
}

fn show_bars(ui: &mut egui::Ui, s: &mut Switches) {
    let values = [3.0, 5.0, 2.0, 4.0];
    let response = Plot::new("switches")
        .allow_drag(false)
        .hover(s.hover)
        .select(s.select)
        .show(ui, |plot| {
            plot.bar_chart(BarChart::new("bars", &values[..]).color(RED));
        });
    s.hovered = response.hovered_data.clone();
    s.selected = response.selected_data.clone();
    s.rect = Some(response.response.rect);
    s.id = Some(response.id);
    if let Some(error) = &response.error {
        s.errors.push(error.to_string());
    }
}

fn picks<S>(harness: &Harness<'_, S>, id: egui::Id) -> u64 {
    FiggyContext::get(&harness.ctx)
        .expect("context")
        .plot_stats(id)
        .expect("stats")
        .expect("shown")
        .picks
}

/// The middle of the second bar, found by its colour.
fn second_bar<S>(harness: &mut Harness<'_, S>, rect: egui::Rect) -> egui::Pos2 {
    let image = harness.render().expect("render");
    let row = (rect.max.y - 60.0) as u32;
    let mut runs = Vec::new();
    let mut start = None;
    for x in 0..image.width() {
        let on = near(*image.get_pixel(x, row), RED);
        match (on, start) {
            (true, None) => start = Some(x),
            (false, Some(from)) => {
                runs.push((from, x));
                start = None;
            }
            _ => {}
        }
    }
    assert_eq!(runs.len(), 4, "four bars: {runs:?}");
    egui::pos2((runs[1].0 + runs[1].1) as f32 / 2.0, row as f32)
}

#[test]
fn hover_and_select_off_ask_no_pick() {
    let render_state = render_state();
    let mut h = harness(
        &render_state,
        FiggyOptions::default(),
        show_bars,
        Switches::default(),
    );
    h.run_steps(3);
    let id = h.state().id.expect("id");
    let rect = h.state().rect.expect("rect");
    let at = second_bar(&mut h, rect);

    // Both off: hover, a click and the keys ask nothing.
    h.hover_at(at);
    h.run_steps(4);
    click(&mut h, at);
    h.key_press(egui::Key::ArrowRight);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(picks(&h, id), 0, "no pick with hover and select off");
    assert_eq!(h.state().hovered, None);
    assert_eq!(h.state().selected, None);

    // Hover on: the pointer picks, a click still selects nothing.
    h.state_mut().hover = true;
    h.hover_at(at + egui::vec2(1.0, 0.0));
    h.run_steps(4);
    assert!(picks(&h, id) > 0, "the hover picks");
    assert!(
        matches!(h.state().hovered, Some(DataIndex::Bin { index: 1, .. })),
        "{:?}",
        h.state().hovered
    );
    click(&mut h, at);
    assert_eq!(
        h.state().selected,
        None,
        "select off: a click selects nothing"
    );

    // Select on, hover off: a click picks and selects; the keys step.
    h.state_mut().hover = false;
    h.state_mut().select = true;
    h.run_steps(2);
    assert_eq!(h.state().hovered, None, "hover off: nothing hovered");
    let before = picks(&h, id);
    click(&mut h, at);
    assert!(picks(&h, id) > before, "the click picks");
    assert!(
        matches!(h.state().selected, Some(DataIndex::Bin { index: 1, .. })),
        "{:?}",
        h.state().selected
    );
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert!(
        matches!(h.state().selected, Some(DataIndex::Bin { index: 2, .. })),
        "{:?}",
        h.state().selected
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[derive(Default)]
struct PieSwitches {
    on: bool,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    rect: Option<egui::Rect>,
    id: Option<egui::Id>,
}

#[test]
fn a_pie_with_hover_and_select_off_asks_no_pick() {
    let render_state = render_state();
    let mut h = harness(
        &render_state,
        FiggyOptions::default(),
        |ui, s: &mut PieSwitches| {
            let response = PieChart::new("pie")
                .width(300.0)
                .height(300.0)
                .hover(s.on)
                .select(s.on)
                .show(ui, |pie| {
                    pie.slice(Slice::new("a", 1.0));
                    pie.slice(Slice::new("b", 1.0));
                });
            s.hovered = response.hovered_data.clone();
            s.selected = response.selected_data.clone();
            s.rect = Some(response.response.rect);
            s.id = Some(response.id);
        },
        PieSwitches::default(),
    );
    h.run_steps(3);
    let id = h.state().id.expect("id");
    let rect = h.state().rect.expect("rect");
    // Inside the pie, right of the centre.
    let at = rect.center() + egui::vec2(40.0, 10.0);
    h.hover_at(at);
    h.run_steps(4);
    click(&mut h, at);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(picks(&h, id), 0);
    assert_eq!(h.state().hovered, None);
    assert_eq!(h.state().selected, None);
    h.state_mut().on = true;
    h.hover_at(at + egui::vec2(1.0, 0.0));
    h.run_steps(4);
    click(&mut h, at);
    assert!(picks(&h, id) > 0);
    assert!(h.state().hovered.is_some(), "the hover picks a slice");
    assert!(h.state().selected.is_some(), "a click selects a slice");
}

// ---- errors in the plot, refused uploads, capacity ----

struct Big {
    xs: Vec<f64>,
    ys: Vec<f64>,
    revision: u64,
    show_errors: bool,
    error: Option<String>,
    refused: bool,
    id: Option<egui::Id>,
    rect: Option<egui::Rect>,
}

fn show_big(ui: &mut egui::Ui, b: &mut Big) {
    let response = Plot::new("big")
        .show_errors(b.show_errors)
        .show(ui, |plot| {
            plot.line(
                Line::new("big", b.xs.as_slice(), b.ys.as_slice())
                    .color(RED)
                    .revision(b.revision),
            );
        });
    b.error = response.error.as_ref().map(ToString::to_string);
    b.refused = matches!(response.error, Some(Error::UploadRefused { .. }));
    b.id = Some(response.id);
    b.rect = Some(response.response.rect);
}

fn ramp(n: usize) -> (Vec<f64>, Vec<f64>) {
    let xs = (0..n).map(|i| i as f64).collect();
    let ys = (0..n).map(|i| (i as f64 * 0.01).sin()).collect();
    (xs, ys)
}

#[test]
fn a_refused_upload_is_drawn_in_the_plot_and_attempted_once_per_revision() {
    // A device holding 4 MiB in one binding: 524,288 values.
    const BYTES: u64 = 4 << 20;
    let render_state = small_render_state(BYTES);
    let (xs, ys) = ramp(400_000);
    let mut h = harness(
        &render_state,
        FiggyOptions::default().with_column_pool_bytes(1 << 20),
        show_big,
        Big {
            xs,
            ys,
            revision: 0,
            show_errors: true,
            error: None,
            refused: false,
            id: None,
            rect: None,
        },
    );
    h.run_steps(2);
    let figgy = FiggyContext::get(&h.ctx).expect("context");
    let capacity = figgy.capacity().expect("capacity");
    assert_eq!(
        capacity.values,
        BYTES / 4,
        "the device's binding over 4 bytes, an f32 value"
    );
    let id = h.state().id.expect("id");
    assert!(h.state().refused, "refused: {:?}", h.state().error);
    let first = figgy.upload_attempts(id).expect("attempts");
    assert!(first >= 1, "the upload was tried");
    h.run_steps(20);
    assert_eq!(
        figgy.upload_attempts(id).expect("attempts"),
        first,
        "the same data is not tried again"
    );
    assert!(h.state().refused, "the refusal is still reported");

    // The message is drawn in the plot, in egui's error colour, and the
    // chart is not.
    let warn = h.ctx.global_style().visuals.error_fg_color;
    let image = h.render().expect("render");
    shots("refused", &image);
    let shown = count_near(&image, warn);
    assert!(shown > 100, "the error is drawn: {shown} pixels");
    assert_eq!(count_near(&image, RED), 0, "no chart is painted");

    // Turned off, the plot draws no text; the error is still reported.
    h.state_mut().show_errors = false;
    h.run_steps(2);
    let image = h.render().expect("render");
    assert!(
        count_near(&image, warn) < 10,
        "no error text when turned off"
    );
    assert!(h.state().refused);
    assert_eq!(figgy.upload_attempts(id).expect("attempts"), first);

    // A new revision is tried again.
    h.state_mut().revision = 1;
    h.run_steps(2);
    let second = figgy.upload_attempts(id).expect("attempts");
    assert!(
        second > first,
        "a new revision retries: {second} after {first}"
    );
    h.run_steps(10);
    assert_eq!(figgy.upload_attempts(id).expect("attempts"), second);

    // Data that fits draws.
    let (xs, ys) = ramp(1000);
    h.state_mut().xs = xs;
    h.state_mut().ys = ys;
    h.state_mut().revision = 2;
    h.state_mut().show_errors = true;
    h.run_steps(4);
    assert_eq!(h.state().error, None);
    let image = h.render().expect("render");
    shots("fits", &image);
    assert!(count_near(&image, RED) > 200, "the line draws");
    let capacity = figgy.capacity().expect("capacity");
    assert!(
        capacity.values_in_use >= 2000 && capacity.values_in_use < capacity.values,
        "{capacity:?}"
    );
}

#[test]
fn a_plot_without_a_context_draws_its_error() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(480.0, 320.0))
        .renderer(WgpuTestRenderer::from_render_state(render_state()))
        .build_ui_state(
            |ui, on: &mut bool| {
                let xs = [0.0, 1.0];
                let response = Plot::new("bare").show_errors(*on).show(ui, |plot| {
                    plot.line(Line::new("l", &xs[..], &xs[..]));
                });
                assert!(matches!(response.error, Some(Error::NotInstalled)));
            },
            true,
        );
    h.run_steps(2);
    let warn = h.ctx.global_style().visuals.error_fg_color;
    let image = h.render().expect("render");
    assert!(count_near(&image, warn) > 100, "the error is drawn");
    *h.state_mut() = false;
    h.run_steps(2);
    let image = h.render().expect("render");
    assert!(count_near(&image, warn) < 10, "turned off");
}

#[test]
fn raise_data_limits_takes_the_adapters_two_data_limits() {
    let render_state = render_state();
    let adapter = &render_state.adapter;
    let base = wgpu::Limits::default();
    let raised = egui_figure::raise_data_limits(base.clone(), adapter);
    let supported = adapter.limits();
    assert_eq!(
        raised.max_storage_buffer_binding_size,
        supported.max_storage_buffer_binding_size
    );
    assert_eq!(raised.max_buffer_size, supported.max_buffer_size);
    let mut rest = raised.clone();
    rest.max_storage_buffer_binding_size = base.max_storage_buffer_binding_size;
    rest.max_buffer_size = base.max_buffer_size;
    assert_eq!(rest, base, "no other limit moves");
}

// ---- angle labels ----

/// The label ink: the tick labels draw in the style's text colour, black
/// here, which nothing else on the plot uses.
fn label_ink(image: &image::RgbaImage) -> usize {
    image
        .pixels()
        .filter(|p| p.0[0] < 12 && p.0[1] < 12 && p.0[2] < 12 && p.0[3] > 200)
        .count()
}

struct Angles {
    labels: AngleLabels,
    radar: bool,
    hovered: Option<DataIndex>,
    errors: Vec<String>,
}

fn show_angles(ui: &mut egui::Ui, a: &mut Angles) {
    // Black labels, whatever egui's mode: the tests count their black ink,
    // and a plot without a style takes its text colour from the `Ui`.
    ui.visuals_mut().override_text_color = Some(egui::Color32::BLACK);
    let theta: Vec<f64> = (0..=360).map(f64::from).collect();
    let r: Vec<f64> = theta
        .iter()
        .map(|t| 1.0 + 0.2 * (t.to_radians() * 3.0).cos())
        .collect();
    let values = [3.0, 4.0, 2.0, 5.0, 3.5, 4.5, 2.5, 3.0];
    let response = if a.radar {
        RadarChart::new("radar")
            .categories([
                "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
            ])
            .range(0.0..=6.0)
            .angle_labels(a.labels)
            .width(440.0)
            .height(300.0)
            .show(ui, |radar| {
                radar.polygon(RadarPolygon::new("p", &values[..]).color(RED));
            })
    } else {
        PolarPlot::new("polar")
            .angle_labels(a.labels)
            .width(440.0)
            .height(300.0)
            .show(ui, |plot| {
                plot.line(Line::new("r", theta.as_slice(), r.as_slice()).color(RED));
            })
    };
    a.hovered = response.hovered_data.clone();
    if let Some(error) = &response.error {
        a.errors.push(error.to_string());
    }
}

fn ink_with(radar: bool, labels: AngleLabels) -> usize {
    let render_state = render_state();
    let mut h = harness(
        &render_state,
        FiggyOptions::default(),
        show_angles,
        Angles {
            labels,
            radar,
            hovered: None,
            errors: Vec::new(),
        },
    );
    h.run_steps(3);
    let image = h.render().expect("render");
    shots(&format!("angles-{radar}-{labels:?}"), &image);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    label_ink(&image)
}

#[test]
fn a_polar_plot_hides_or_thins_its_angle_labels() {
    let all = ink_with(false, AngleLabels::Auto);
    let hidden = ink_with(false, AngleLabels::Hidden);
    let every = ink_with(false, AngleLabels::Every(2));
    assert!(all > 300, "the labels draw: {all}");
    // The radius labels draw in every case: what the angle labels add is
    // the ink over the hidden case.
    assert!(hidden < all, "hidden: {hidden} of {all}");
    let (labels, kept) = (all - hidden, every.saturating_sub(hidden));
    assert!(
        kept * 10 > labels * 3 && kept * 10 < labels * 7,
        "every 2nd keeps about half: {kept} of {labels}"
    );
}

#[test]
fn a_radar_chart_hides_or_thins_its_category_labels() {
    let all = ink_with(true, AngleLabels::Auto);
    let hidden = ink_with(true, AngleLabels::Hidden);
    let every = ink_with(true, AngleLabels::Every(2));
    assert!(all > 200, "the labels draw: {all}");
    // The radius labels draw in every case: what the angle labels add is
    // the ink over the hidden case.
    assert!(hidden < all, "hidden: {hidden} of {all}");
    let (labels, kept) = (all - hidden, every.saturating_sub(hidden));
    assert!(
        kept * 10 > labels * 3 && kept * 10 < labels * 7,
        "every 2nd keeps about half: {kept} of {labels}"
    );
}

// ---- hover pick during a wheel zoom ----

#[derive(Default)]
struct Zooming {
    hovered: Option<DataIndex>,
    plot_rect: Option<egui::Rect>,
    bounds: Option<egui_figure::PlotBounds>,
    id: Option<egui::Id>,
}

fn show_dense_line(ui: &mut egui::Ui, s: &mut Zooming) {
    let x: Vec<f64> = (0..2_000).map(f64::from).collect();
    // A diagonal: the plot's centre lies on it before and after a zoom
    // about that centre.
    let y = x.clone();
    let response = Plot::new("zooming").show(ui, |plot| {
        plot.line(Line::new("wave", &x[..], &y[..]).color(RED));
    });
    s.hovered = response.hovered_data.clone();
    s.plot_rect = response.plot_rect;
    s.bounds = response.bounds;
    s.id = Some(response.id);
}

/// A Ctrl + wheel zoom under a still pointer asks no hover pick while the
/// wheel turns: each notch moves the view again, so a pick per notch reads
/// data the next notch has already moved. One pick follows once the view
/// holds still. (Each notch used to ask one: 0.7-2 s a notch for a
/// 2M-point line on lavapipe, where a submit waits for the pick's work.)
#[test]
fn wheel_zoom_picks_once_the_view_holds_still() {
    let render_state = render_state();
    let mut h = harness(
        &render_state,
        FiggyOptions::default(),
        show_dense_line,
        Zooming::default(),
    );
    h.run_steps(3);
    let id = h.state().id.expect("id");
    let rect = h.state().plot_rect.expect("plot rect");
    h.hover_at(rect.center());
    h.run_steps(4);
    assert!(h.state().hovered.is_some(), "the still pointer picks");
    let before = picks(&h, id);
    let bounds = h.state().bounds.clone().expect("bounds");

    for _ in 0..10 {
        h.event_modifiers(
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 12.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::CTRL,
            },
            egui::Modifiers::CTRL,
        );
        h.step();
    }
    let zoomed = h.state().bounds.clone().expect("bounds");
    assert!(
        zoomed.max[0] - zoomed.min[0] < 0.9 * (bounds.max[0] - bounds.min[0]),
        "the wheel zoomed in: {bounds:?} -> {zoomed:?}"
    );
    // The first notch's frame may still submit the pick the view change
    // before it left stale; none after it.
    assert!(
        picks(&h, id) <= before + 1,
        "no hover pick per notch: {} picks over 10 notches",
        picks(&h, id) - before
    );
    let during = picks(&h, id);

    // The wheel stops: egui spends the last turn over a fraction of a
    // second of frames, then one pick reads the view it left.
    h.run_steps(60);
    assert_eq!(
        picks(&h, id),
        during + 1,
        "one pick once the view holds still"
    );
    assert!(
        h.state().hovered.is_some(),
        "the pick after the zoom hits the line"
    );
}
