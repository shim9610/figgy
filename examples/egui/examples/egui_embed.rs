//! figgy charts in an eframe app through the `figgy-egui` crate: three
//! panels (sine / RC / cross-section) as `figgy_egui::Chart` widgets, with
//! pointer input, arrow-key stepping, a dark / light switch and PNG export.
//!
//! Flow:
//!
//! 1. `FiggyContext::with_device` installs the renderer in eframe's
//!    `wgpu_render_state`, on a device bundle that loads the pipeline cache
//!    an earlier run saved (#478).
//! 2. Columns enter through `FiggyContext::add_column` (`ColumnSource`), and
//!    each panel is a `Chart` over them: the widget holds the chart's id,
//!    never data.
//! 3. Each frame, `chart.show(ui)` places the chart on its egui rect, maps
//!    the pointer and keys to figgy's interactions (hover, click selection,
//!    `step_selection`, decoration and plot-area drag and resize, the
//!    annotation layer) and adds the widget's paint callback, which prepares
//!    inside its own frame guard and keeps its own `PreparedFrame` token.
//! 4. On exit the pipeline cache is saved and the context shut down.
//!
//! The raw pattern this crate wraps (`egui_wgpu::CallbackTrait`, the frame
//! guard and the per-panel token) is in USAGE.md, "egui integration
//! pattern".
//!
//! Run with:
//! `cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed`

use eframe::egui_wgpu;
use eframe::wgpu;

use figgy_egui::{Chart, ExportScale, FiggyContext, FiggyOptions, FiggyStyle};
use renderer::color::Color;
use renderer::config::{AxisScale, Config};
use renderer::line::LineStylePreset;
use renderer::{LayoutState, RendererDevice, SeriesConfig, default, demo};

const N: usize = 1024;

/// A new chart's document: its axis ranges and layout are fitted when the
/// widget registers it.
fn fitted(title: &str, x_title: &str, y_title: &str) -> Config {
    let mut config = default::default_config();
    config.layout_state = LayoutState::Fitted;
    let text = |text: &str, size| renderer::text::RichText::plain(text, Color::BLACK, size, "sans-serif");
    config.chart_title.text = text(title, 16.0);
    config.bottom_x.title_option.text = text(x_title, 13.0);
    config.left_y.title_option.text = text(y_title, 13.0);
    config
}

fn sine_chart(figgy: &FiggyContext) -> Result<Chart, figgy_egui::Error> {
    let (xs, ys) = demo::sine_data(N);
    figgy.add_column("sine_x", &xs)?;
    figgy.add_column("sine_y", &ys)?;
    let mut config = fitted("Sine (1 px line, no grid)", "x [rad]", "y");
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    let series = vec![
        SeriesConfig::line("sin", "sine_x", "sine_y")
            .label("sin(x)")
            .color(Color::from_rgb8(100, 180, 255))
            .width(1.0),
    ];
    Chart::new(figgy, config, series)
}

fn rc_chart(figgy: &FiggyContext) -> Result<Chart, figgy_egui::Error> {
    let (ts, charge) = demo::rc_data(N);
    let (_, discharge) = demo::rc_discharge_data(N);
    figgy.add_column("rc_t", &ts)?;
    figgy.add_column("rc_charge", &charge)?;
    figgy.add_column("rc_discharge", &discharge)?;
    let config = fitted("RC charge / discharge (2 px, major grid)", "t [s]", "V [V]");
    let series = vec![
        SeriesConfig::line("charge", "rc_t", "rc_charge")
            .label("Charging")
            .color(Color::from_rgb8(255, 140, 100))
            .width(2.0),
        SeriesConfig::line("discharge", "rc_t", "rc_discharge")
            .label("Discharging")
            .color(Color::from_rgb8(120, 200, 255))
            .width(2.0),
    ];
    Chart::new(figgy, config, series)
}

fn cross_section_chart(figgy: &FiggyContext) -> Result<Chart, figgy_egui::Error> {
    let (es, sigmas) = demo::cross_section_data(N);
    figgy.add_column("xs_e", &es)?;
    figgy.add_column("xs_sigma", &sigmas)?;
    let mut config = fitted("Cross-section σ(E): log + minor grid", "E [keV]", "σ [barn]");
    config.left_y.scale = AxisScale::Logarithmic;
    config.right_y.scale = AxisScale::Logarithmic;
    config.grid.show_minor_x = true;
    config.grid.show_minor_y = true;
    config.grid.minor_x_style = LineStylePreset::Dot;
    config.grid.minor_y_style = LineStylePreset::Dot;
    let series = vec![
        SeriesConfig::line("sigma", "xs_e", "xs_sigma")
            .label("σ(E)")
            .color(Color::from_rgb8(120, 220, 140))
            .width(3.5),
    ];
    Chart::new(figgy, config, series)
}

struct Panels {
    figgy: FiggyContext,
    charts: Vec<Chart>,
    pipeline_cache_file: Option<std::path::PathBuf>,
}

impl Panels {
    fn new(render_state: &egui_wgpu::RenderState) -> Result<Self, String> {
        // Load the pipeline cache an earlier run saved for this adapter.
        let pipeline_cache_file = pipeline_cache_file(&render_state.adapter.get_info());
        let saved = pipeline_cache_file
            .as_ref()
            .and_then(|path| std::fs::read(path).ok());
        let gpu = RendererDevice::new(render_state.device.clone(), render_state.queue.clone())
            .map_err(|e| e.to_string())?
            .with_pipeline_cache(saved.as_deref());
        let figgy = FiggyContext::with_device(render_state, gpu, FiggyOptions::default())
            .map_err(|e| e.to_string())?;
        let charts = [sine_chart, rc_chart, cross_section_chart]
            .into_iter()
            .map(|build| build(&figgy))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            figgy,
            charts,
            pipeline_cache_file,
        })
    }

    fn shutdown(&mut self) {
        if let Some(path) = self.pipeline_cache_file.take()
            && let Ok(gpu) = self.figgy.with_renderer(|r| r.renderer_device())
        {
            save_pipeline_cache(&gpu, &path);
        }
        if let Err(error) = self.figgy.shutdown() {
            eprintln!("figgy shutdown: {error}");
        }
    }
}

struct DemoApp {
    panels: Option<Result<Panels, String>>,
    dark: bool,
    status: String,
}

impl eframe::App for DemoApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ui.ctx().set_visuals(visuals.clone());
        let panels = self.panels.get_or_insert_with(|| match frame.wgpu_render_state() {
            Some(render_state) => Panels::new(render_state),
            None => Err("eframe's wgpu renderer is required".to_owned()),
        });
        let panels = match panels {
            Ok(panels) => panels,
            Err(error) => {
                ui.label(error.as_str());
                return;
            }
        };
        // The charts follow egui's visuals: a switch restyles them.
        let style = FiggyStyle::from_style(&ui.ctx().global_style());
        for chart in &mut panels.charts {
            chart.set_style(style.clone());
        }
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("figgy-egui: sine / RC / cross-section");
                ui.checkbox(&mut self.dark, "Dark");
                for (label, scale) in [("Save PNG 1x", ExportScale::X1), ("Save PNG 2x", ExportScale::X2)] {
                    if ui.button(label).clicked() {
                        self.status = save_pngs(&panels.charts, scale);
                    }
                }
                ui.label(&self.status);
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.columns(3, |columns| {
                for (column, chart) in columns.iter_mut().zip(&mut panels.charts) {
                    let response = chart.show(column);
                    if let Some(error) = &response.error {
                        self.status = error.to_string();
                    } else if let Some(selected) = &response.selected {
                        self.status = format!("selected {selected:?}");
                    }
                }
            });
        });
    }

    fn on_exit(&mut self) {
        if let Some(Ok(panels)) = &mut self.panels {
            panels.shutdown();
        }
    }
}

fn save_pngs(charts: &[Chart], scale: ExportScale) -> String {
    let dir = std::env::temp_dir();
    let mut saved = Vec::new();
    for (i, chart) in charts.iter().enumerate() {
        let path = dir.join(format!("figgy_egui_panel_{i}_{scale:?}.png"));
        match chart.export_png(scale).map(|png| std::fs::write(&path, png)) {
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
        Box::new(|_cc| {
            Ok(Box::new(DemoApp {
                panels: None,
                dark: true,
                status: String::new(),
            }))
        }),
    )
}
