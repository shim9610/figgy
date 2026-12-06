//! figgy charts in an eframe app through the `egui_figure` crate: three
//! plots (sine / RC / cross-section), used as egui_plot's plots are, with
//! pan, zoom and box zoom, a legend that hides items, hover and click
//! picks, arrow-key stepping, a dark / light switch and PNG export.
//!
//! Flow:
//!
//! 1. `FiggyContext::install_with_device` installs the renderer in eframe's
//!    `wgpu_render_state`, on a device bundle that loads the pipeline cache
//!    an earlier run saved (#478). The handle is kept in egui's memory.
//! 2. Each frame, `Plot::new(id).show(ui, |plot_ui| plot_ui.line(..))` lends
//!    the host's columns: the plot uploads them to the GPU on first use and
//!    again only when an item's `revision` moves. Its paint callback
//!    prepares inside its own frame guard and keeps its own
//!    `PreparedFrame` token.
//! 3. On exit the pipeline cache is saved and the context shut down.
//!
//! The raw pattern this crate wraps (`egui_wgpu::CallbackTrait`, the frame
//! guard and the per-panel token) is in USAGE.md, "egui integration
//! pattern".
//!
//! Run with:
//! `cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed`

use eframe::egui_wgpu;
use eframe::wgpu;

use egui_figure::{ExportScale, FiggyContext, FiggyOptions, FiggyStyle, Legend, Line, LineStyle, Plot};
use renderer::{RendererDevice, demo};

const N: usize = 1024;

/// The host's data: the plots borrow it every frame.
struct Data {
    sine: (Vec<f64>, Vec<f64>),
    rc: (Vec<f64>, Vec<f64>, Vec<f64>),
    cross_section: (Vec<f64>, Vec<f64>),
}

impl Data {
    fn new() -> Self {
        let (ts, charge) = demo::rc_data(N);
        let (_, discharge) = demo::rc_discharge_data(N);
        Self {
            sine: demo::sine_data(N),
            rc: (ts, charge, discharge),
            cross_section: demo::cross_section_data(N),
        }
    }
}

struct DemoApp {
    data: Data,
    dark: bool,
    status: String,
    pipeline_cache_file: Option<std::path::PathBuf>,
    plots: [Option<egui::Id>; 3],
    figgy: FiggyContext,
    ctx: egui::Context,
}

impl DemoApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, String> {
        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .ok_or("eframe's wgpu renderer is required")?;
        // Load the pipeline cache an earlier run saved for this adapter.
        let pipeline_cache_file = pipeline_cache_file(&render_state.adapter.get_info());
        let saved = pipeline_cache_file
            .as_ref()
            .and_then(|path| std::fs::read(path).ok());
        let gpu = RendererDevice::new(render_state.device.clone(), render_state.queue.clone())
            .map_err(|e| e.to_string())?
            .with_pipeline_cache(saved.as_deref());
        let figgy =
            FiggyContext::install_with_device(&cc.egui_ctx, render_state, gpu, FiggyOptions::default())
                .map_err(|e| e.to_string())?;
        Ok(Self {
            data: Data::new(),
            dark: true,
            status: String::new(),
            pipeline_cache_file,
            plots: [None; 3],
            figgy,
            ctx: cc.egui_ctx.clone(),
        })
    }
}

impl eframe::App for DemoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ui.ctx().set_visuals(visuals);
        // The plots follow egui's visuals: a switch restyles them.
        let style = FiggyStyle::from_style(&ui.ctx().global_style());
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("egui_figure: sine / RC / cross-section");
                ui.checkbox(&mut self.dark, "Dark");
                for (label, scale) in [("Save PNG 1x", ExportScale::X1), ("Save PNG 2x", ExportScale::X2)] {
                    if ui.button(label).clicked() {
                        self.status = save_pngs(ui.ctx(), &self.plots, scale);
                    }
                }
                ui.label(&self.status);
            });
        });
        let data = &self.data;
        let mut status = None;
        let mut plots = [None; 3];
        egui::CentralPanel::default().show(ui, |ui| {
            ui.columns(3, |columns| {
                let (xs, ys) = &data.sine;
                let sine = Plot::new("sine")
                    .title("Sine (1 px line, no grid)")
                    .x_axis_label("x [rad]")
                    .show_grid(false)
                    .legend(Legend::default())
                    .style(style.clone())
                    .show(&mut columns[0], |plot_ui| {
                        plot_ui.line(Line::new("sin(x)", xs.as_slice(), ys.as_slice()).width(1.0));
                    });
                let (ts, charge, discharge) = &data.rc;
                let rc = Plot::new("rc")
                    .title("RC charge / discharge")
                    .x_axis_label("t [s]")
                    .y_axis_label("V [V]")
                    .legend(Legend::default())
                    .link_cursor("time", [true, false])
                    .style(style.clone())
                    .show(&mut columns[1], |plot_ui| {
                        plot_ui.line(Line::new("Charging", ts.as_slice(), charge.as_slice()).width(2.0));
                        plot_ui.line(
                            Line::new("Discharging", ts.as_slice(), discharge.as_slice())
                                .width(2.0)
                                .style(LineStyle::Dashed),
                        );
                    });
                let (es, sigmas) = &data.cross_section;
                let cross = Plot::new("cross-section")
                    .title("Cross-section σ(E)")
                    .x_axis_label("E [keV]")
                    .y_axis_label("σ [barn]")
                    .legend(Legend::default())
                    .style(style)
                    .show(&mut columns[2], |plot_ui| {
                        plot_ui.line(Line::new("σ(E)", es.as_slice(), sigmas.as_slice()).width(3.5));
                    });
                for (k, response) in [sine, rc, cross].into_iter().enumerate() {
                    plots[k] = Some(response.id);
                    if let Some(error) = &response.error {
                        status = Some(error.to_string());
                    } else if let Some(selected) = &response.selected {
                        status = Some(format!("selected {selected:?}"));
                    }
                }
            });
        });
        self.plots = plots;
        if let Some(status) = status {
            self.status = status;
        }
    }

    fn on_exit(&mut self) {
        if let Some(path) = self.pipeline_cache_file.take()
            && let Ok(gpu) = self.figgy.with_renderer(|r| r.renderer_device())
        {
            save_pipeline_cache(&gpu, &path);
        }
        if let Err(error) = self.figgy.shutdown(&self.ctx) {
            eprintln!("figgy shutdown: {error}");
        }
    }
}

fn save_pngs(ctx: &egui::Context, plots: &[Option<egui::Id>; 3], scale: ExportScale) -> String {
    let dir = std::env::temp_dir();
    let mut saved = Vec::new();
    for (i, id) in plots.iter().enumerate() {
        let Some(id) = id else { continue };
        let path = dir.join(format!("egui_figure_panel_{i}_{scale:?}.png"));
        match egui_figure::export_png(ctx, *id, scale).map(|png| std::fs::write(&path, png)) {
            Ok(Ok(())) => saved.push(path.display().to_string()),
            Ok(Err(e)) => return format!("panel {i}: {e}"),
            Err(e) => return format!("panel {i}: {e}"),
        }
    }
    format!("saved {}", saved.join(", "))
}

/// The file this example keeps `info`'s pipeline cache in, or `None` where
/// the backend has no pipeline cache (wgpu: Vulkan only).
fn pipeline_cache_file(info: &wgpu::AdapterInfo) -> Option<std::path::PathBuf> {
    let key = RendererDevice::pipeline_cache_key(info)?;
    Some(std::env::temp_dir().join("figgy-egui-example").join(key))
}

/// Save `gpu`'s pipeline cache to `path`: written beside it and renamed over
/// it, so an interrupted save never leaves half a cache.
fn save_pipeline_cache(gpu: &RendererDevice, path: &std::path::Path) {
    let Some(data) = gpu.pipeline_cache_data() else {
        return;
    };
    let temp = path.with_extension("tmp");
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&temp, &data))
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(error) = saved {
        eprintln!("pipeline cache not saved to {}: {error}", path.display());
    }
}

fn main() -> eframe::Result<()> {
    // eframe's own device descriptor, plus `Features::PIPELINE_CACHE` where
    // the adapter has it, so the renderer can cache its pipelines (#478).
    let setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    let base = std::sync::Arc::clone(&setup.device_descriptor);
    let setup = egui_wgpu::WgpuSetupCreateNew {
        device_descriptor: std::sync::Arc::new(move |adapter| {
            let mut descriptor = base(adapter);
            descriptor.required_features |= adapter.features() & wgpu::Features::PIPELINE_CACHE;
            descriptor
        }),
        ..setup
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1800.0, 500.0])
            .with_title("figgy demo (egui)"),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(setup),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "figgy egui demo",
        options,
        Box::new(|cc| {
            let app = DemoApp::new(cc).map_err(|error| -> Box<dyn std::error::Error + Send + Sync> {
                error.into()
            })?;
            Ok(Box::new(app))
        }),
    )
}
