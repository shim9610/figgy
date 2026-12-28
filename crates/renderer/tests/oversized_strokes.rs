//! A finite stroke width that validation accepts never panics the CPU
//! decoration pass (#713): grid lines and axis lines of any finite width,
//! up to `f32::MAX`, build a view.

#![cfg(not(target_arch = "wasm32"))]

#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::shared_device;

use renderer::{Chart, Config, Renderer, RendererDevice, ViewOptions, default};

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
}

fn view_of(r: &Renderer, config: Config) {
    config.validate().expect("a finite width validates");
    let chart = Chart::as_given(config);
    r.create_chart_view(&chart, chart.config().chart_area.0, ViewOptions::new())
        .expect("view");
}

#[test]
fn every_finite_grid_and_axis_width_builds_a_view() {
    let r = renderer();
    let edits: [fn(&mut Config, f32); 6] = [
        |c, w| c.grid.major_x_width = w,
        |c, w| c.grid.major_y_width = w,
        |c, w| c.grid.minor_x_width = w,
        |c, w| c.grid.minor_y_width = w,
        |c, w| c.bottom_x.line_width = w,
        |c, w| c.left_y.line_width = w,
    ];
    for width in [8192.0, 1.0e20, 1.0e38, f32::MAX] {
        for edit in edits {
            let mut config = default::default_config();
            config.chart_area.0.width = 320;
            config.chart_area.0.height = 240;
            config.grid.show_major_x = true;
            config.grid.show_major_y = true;
            config.grid.show_minor_x = true;
            config.grid.show_minor_y = true;
            edit(&mut config, width);
            view_of(&r, config);
        }
    }
}
