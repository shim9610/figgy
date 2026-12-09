//! The ruler pattern of the live demos (`monotonic_bench --demo --pattern
//! ruler`) drawn by a `MonotonicPlot` and checked column by column against
//! the envelope its formula gives: zoomed out (many samples per pixel
//! column), at about one sample per column, and zoomed in to single
//! samples, across a fill chunk's edge, a live append's edge and the
//! ring's wrap point. A dropped, repeated, shifted or merged sample, or an
//! envelope that is not exact, moves ink out of the expected rows.

#[path = "../examples/support/retained.rs"]
#[allow(dead_code)]
mod retained;

use egui_figure::{FiggyContext, FiggyOptions, MonotonicLine, MonotonicPlot};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
use retained::{Pattern, Retained, ruler};

const INK: egui::Color32 = egui::Color32::from_rgb(230, 40, 40);
/// The kept samples: the ring wraps at every multiple.
const TARGET: usize = 200_000;
/// The fill's chunk: its edges fall between the staircase's steps.
const CHUNK: usize = 30_000;
/// Live samples per second; one frame of 1/60 s takes 16 666 or 16 667.
const RATE: f64 = 1_000_000.0;
const Y: [f64; 2] = [-10.0, 280.0];

struct Page {
    stream: Retained<1>,
    /// The view: a fresh plot per view, at these x bounds.
    view: usize,
    x: [f64; 2],
    plot_rect: Option<egui::Rect>,
    bounds: Option<[f64; 4]>,
    error: Option<String>,
}

fn page() -> Harness<'static, Page> {
    let render_state = create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let installed = render_state.clone();
    Harness::builder()
        .with_size(egui::vec2(900.0, 400.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, page: &mut Page| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                let response = MonotonicPlot::new(("ruler", page.view))
                    .default_x_bounds(page.x[0], page.x[1])
                    .default_y_bounds(Y[0], Y[1])
                    .follow(false)
                    .show(ui, |plot| {
                        plot.group(
                            page.stream
                                .group("ruler")
                                .line(MonotonicLine::new("ruler").color(INK).width(1.0)),
                        );
                    });
                page.plot_rect = response.plot_rect;
                page.bounds = response
                    .bounds
                    .map(|b| [b.min[0], b.max[0], b.min[1], b.max[1]]);
                page.error = response.error.map(|e| e.to_string());
            },
            Page {
                stream: Retained::<1>::new(TARGET, CHUNK, RATE).with_pattern(Pattern::Ruler),
                view: 0,
                x: [0.0, 1.0],
                plot_rect: None,
                bounds: None,
                error: None,
            },
        )
}

/// The polyline's lowest and highest value over `x0..=x1`: the samples
/// inside and the line where it crosses the two edges.
fn envelope(x0: f64, x1: f64) -> [f64; 2] {
    let at = |x: f64| {
        let i = x.floor();
        let (a, b) = (f64::from(ruler(i as u64)), f64::from(ruler(i as u64 + 1)));
        a + (b - a) * (x - i)
    };
    let (mut lo, mut hi) = (at(x0).min(at(x1)), at(x0).max(at(x1)));
    let first = x0.ceil() as u64;
    let last = x1.floor() as u64;
    // Zoomed out, a column spans many steps: it holds 0 and 99 when it
    // spans a whole step, and every spike inside it.
    if last >= first + 100 {
        lo = lo.min(0.0);
        hi = hi.max(99.0);
        let mut step = 1_000_u64;
        while step <= last {
            let mut k = first.div_ceil(step) * step;
            while k <= last {
                hi = hi.max(f64::from(ruler(k)));
                k += step;
            }
            step *= 10;
        }
    } else {
        for i in first..=last {
            let v = f64::from(ruler(i));
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    [lo, hi]
}

/// The columns whose ink leaves what the formula allows, as text, after
/// checking every pixel column of the plot area. Ink must reach the
/// column's own envelope and stay inside the envelope of the column and
/// its neighbours (the stroke's width and antialiasing), within `tol` px.
fn check(harness: &mut Harness<'_, Page>, name: &str) -> Vec<String> {
    let image = harness.render().expect("render");
    let dir = std::env::var("FIGGY_RULER_SHOTS").ok();
    if let Some(dir) = &dir {
        image.save(format!("{dir}/{name}.png")).expect("save");
    }
    let page = harness.state();
    assert!(page.error.is_none(), "{name}: {:?}", page.error);
    let rect = page.plot_rect.expect("plot rect");
    let [x0, x1, y0, y1] = page.bounds.expect("bounds");
    assert_eq!([y0, y1], Y, "{name}: the y range is the one set");
    let (left, top) = (rect.left().round() as u32, rect.top().round() as u32);
    let (width, height) = (rect.width().round() as u32, rect.height().round() as u32);
    let dx = (x1 - x0) / f64::from(width);
    let row_of = |y: f64| f64::from(top) + (y1 - y) / (y1 - y0) * f64::from(height);
    let tol = 2.5;
    let mut bad = Vec::new();
    for c in 1..width - 1 {
        let xa = x0 + f64::from(c) * dx;
        let xb = xa + dx;
        let ink: Vec<u32> = (top..top + height)
            .filter(|&row| {
                // The stroke's colour, antialiased edges included: red
                // well above green and blue (the grid and the background
                // are grey).
                let p = image.get_pixel(left + c, row).0;
                i32::from(p[0]) - i32::from(p[1].max(p[2])) > 24
            })
            .collect();
        let own = envelope(xa.max(x0), xb.min(x1));
        let wide = envelope((xa - dx).max(x0), (xb + dx).min(x1));
        let (Some(&ink_top), Some(&ink_bottom)) = (ink.first(), ink.last()) else {
            bad.push(format!(
                "column {c} (x {xa:.2}..{xb:.2}): no ink, expected {own:?}"
            ));
            continue;
        };
        let (ink_top, ink_bottom) = (f64::from(ink_top), f64::from(ink_bottom) + 1.0);
        let reaches = ink_top <= row_of(own[1]) + tol && ink_bottom >= row_of(own[0]) - tol;
        let inside = ink_top >= row_of(wide[1]) - tol && ink_bottom <= row_of(wide[0]) + tol;
        if !(reaches && inside) {
            bad.push(format!(
                "column {c} (x {xa:.2}..{xb:.2}): ink rows {ink_top}..{ink_bottom}, expected {:.1}..{:.1} (own {own:?}, wide {wide:?})",
                row_of(own[1]),
                row_of(own[0])
            ));
        }
    }
    eprintln!(
        "{name}: x {x0:.1}..{x1:.1}, {:.3} samples per column, {} of {} columns off",
        dx,
        bad.len(),
        width - 2
    );
    bad
}

/// A fresh plot at `x`, after `frames` frames of the stream.
fn view(harness: &mut Harness<'_, Page>, x: [f64; 2]) {
    let page = harness.state_mut();
    page.view += 1;
    page.x = x;
    harness.run_steps(3);
}

#[test]
fn the_ruler_draws_exactly_at_every_zoom_across_chunks_and_the_wrap() {
    let mut harness = page();
    let mut failures = Vec::new();
    // The fill, chunk by chunk.
    while harness.state().stream.filling() {
        harness.state_mut().stream.step(1.0 / 60.0);
        harness.step();
    }
    // Across a fill chunk's edge (90 000 is also a spike of 10^4): about
    // one sample per column, then single samples.
    view(&mut harness, [89_600.0, 90_400.0]);
    failures.extend(check(&mut harness, "fill-edge-1spp"));
    view(&mut harness, [89_970.0, 90_030.0]);
    failures.extend(check(&mut harness, "fill-edge-zoomed-in"));
    // Live appends until the ring has wrapped twice; each frame's append
    // ends at a known index.
    let mut ends = Vec::new();
    while (harness.state().stream.buffer.pushed() as usize) < 2 * TARGET + 120_000 {
        harness.state_mut().stream.step(1.0 / 60.0);
        harness.step();
        ends.push(harness.state().stream.buffer.pushed() as f64);
    }
    let pushed = harness.state().stream.buffer.pushed() as f64;
    let oldest = pushed - TARGET as f64;
    // Zoomed out over everything kept.
    view(&mut harness, [oldest, pushed - 1.0]);
    failures.extend(check(&mut harness, "all-kept"));
    // The ring's wrap point (a multiple of the capacity, and a spike).
    let wrap = (oldest / TARGET as f64).ceil() * TARGET as f64;
    view(&mut harness, [wrap - 400.0, wrap + 400.0]);
    failures.extend(check(&mut harness, "wrap-1spp"));
    view(&mut harness, [wrap - 30.0, wrap + 30.0]);
    failures.extend(check(&mut harness, "wrap-zoomed-in"));
    view(&mut harness, [wrap - 20_000.0, wrap + 20_000.0]);
    failures.extend(check(&mut harness, "wrap-zoomed-out"));
    // A live append's edge, away from the round numbers.
    let edge = *ends
        .iter()
        .rev()
        .find(|&&end| end < pushed - 1000.0 && end % 100.0 != 0.0)
        .expect("an append edge");
    view(&mut harness, [edge - 25.0, edge + 25.0]);
    failures.extend(check(&mut harness, "append-edge-zoomed-in"));
    // Live appends merged while the view stays: the same check.
    for _ in 0..5 {
        harness.state_mut().stream.step(1.0 / 60.0);
        harness.step();
    }
    harness.run_steps(2);
    failures.extend(check(&mut harness, "append-edge-after-appends"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
