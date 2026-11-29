//! figgy + winit: draw a chart in a window and pick what is under a click.
//!
//! The whole loop a native host runs (#498):
//!
//! 1. `Renderer::for_window_blocking(window, size, WindowOptions::new())`
//!    builds the renderer on the window's surface.
//! 2. The columns are uploaded with `add_column`, and the chart is
//!    registered with `register_chart`: the renderer holds its config and
//!    series, reached through `chart(id)` (reads) and `chart_mut(id)`
//!    (edits, picks).
//! 3. `chart_mut(id).set_display(Some(size))` fits the document to the
//!    window, and every frame draws it with `draw_registered`.
//! 4. A left click picks at the cursor's window pixel with
//!    `pick_window_data`: the point of the line or the bar under the
//!    cursor, matched to the drawn shape. Picking enables itself on the
//!    first pick; a pick before the first draw would be refused with
//!    `FiggyError::NotPrepared`.
//! 5. The hit is highlighted by writing it into the document's
//!    `picked_data` with `chart_mut(id).set_config(..)`, and printed.
//!
//! Controls: left click picks, ESC quits.

use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use renderer::color::Color;
use renderer::config::DataSelectionsConfig;
use renderer::{
    Chart, ChartId, ChartView, FiggyError, PickedData, RegisteredChartDrawItem, Renderer,
    SeriesConfig, ViewOptions, WindowOptions, WindowedRenderer,
};

/// How far from the drawn ink a click still picks, in window pixels.
const PICK_REACH_PX: f32 = 6.0;

/// The window's renderer, its chart and the view the chart draws into.
struct Scene {
    renderer: WindowedRenderer<'static>,
    chart: ChartId,
    view: ChartView,
}

#[derive(Default)]
struct App {
    window: Option<Arc<Window>>,
    scene: Option<Scene>,
    cursor: Option<[f32; 2]>,
}

impl Scene {
    fn new(window: Arc<Window>) -> renderer::Result<Self> {
        let size = window.inner_size();
        let mut renderer =
            Renderer::for_window_blocking(window, (size.width, size.height), WindowOptions::new())?;
        // Twelve months of rainfall as bars and a running mean as a line.
        let months: Vec<f64> = (0..=12).map(f64::from).collect();
        let rain = vec![
            78.0, 64.0, 70.0, 52.0, 48.0, 36.0, 30.0, 34.0, 46.0, 66.0, 80.0, 86.0,
        ];
        let centres: Vec<f64> = (0..12).map(|m| f64::from(m) + 0.5).collect();
        let mean: Vec<f64> = (0..12usize)
            .map(|m| {
                let window = &rain[m.saturating_sub(1)..(m + 2).min(12)];
                window.iter().sum::<f64>() / window.len() as f64
            })
            .collect();
        renderer.add_column("months", &months)?;
        renderer.add_column("rain", &rain)?;
        renderer.add_column("centres", &centres)?;
        renderer.add_column("mean", &mean)?;
        let series = vec![
            SeriesConfig::histogram("rain", "months", "rain")
                .label("rainfall")
                .color(Color::from_rgb8(120, 170, 220)),
            SeriesConfig::line("mean", "centres", "mean")
                .label("3-month mean")
                .color(Color::from_rgb8(200, 60, 40))
                .width(2.5),
        ];
        let chart = Chart::sized(800, 500)
            .with_title("Click a bar or a point of the line")
            .with_x_title("month")
            .with_y_title("rain (mm)")
            .with_legend_from(&series);
        // The renderer fits the axes to the columns and the layout to the
        // labels when it first holds the chart.
        let id = renderer.register_chart(chart.config().clone(), series)?;
        renderer
            .chart_mut(id)?
            .set_display(Some((size.width, size.height)))?;
        let view = display_view(&renderer, id)?;
        Ok(Self {
            renderer,
            chart: id,
            view,
        })
    }

    fn draw(&mut self) -> renderer::Result<()> {
        self.renderer.draw_registered(
            Color::WHITE,
            &mut [RegisteredChartDrawItem {
                chart_id: self.chart,
                view: &mut self.view,
            }],
        )
    }

    fn resize(&mut self, width: u32, height: u32) -> renderer::Result<()> {
        self.renderer.resize(width, height)?;
        self.renderer
            .chart_mut(self.chart)?
            .set_display(Some((width.max(1), height.max(1))))?;
        // The placed document moved: a view for its new rect.
        self.view = display_view(&self.renderer, self.chart)?;
        Ok(())
    }

    /// Picks at window pixel `at` and highlights what it hit (nothing when
    /// the click missed every series).
    fn pick(&mut self, at: [f32; 2]) -> renderer::Result<()> {
        let hit = self
            .renderer
            .pick_window_data(self.chart, at, PICK_REACH_PX)?
            .resolve_full_blocking()?;
        match &hit.picked {
            Some(PickedData::Point {
                series_id,
                point_index,
                ..
            }) => println!("[pick] {series_id}: month {}", point_index + 1),
            Some(PickedData::HistogramBin {
                series_id,
                bin_index,
                ..
            }) => println!("[pick] {series_id}: bar of month {}", bin_index + 1),
            Some(other) => println!("[pick] {other:?}"),
            None => println!("[pick] nothing within {PICK_REACH_PX} px"),
        }
        // The selection is part of the document: the next draw shows it.
        let mut config = self.renderer.chart(self.chart)?.config().clone();
        config.picked_data = hit.picked.as_ref().map(|picked| {
            let mut selections = DataSelectionsConfig::empty();
            selections.refs = vec![picked.to_ref()];
            selections
        });
        self.renderer.chart_mut(self.chart)?.set_config(config)
    }
}

/// A view for chart `id` as the window draws it: its placed document, the
/// rect it lands on and the display scale.
fn display_view(renderer: &Renderer, id: ChartId) -> renderer::Result<ChartView> {
    let (config, panel, scale) = renderer.chart(id)?.display_config();
    renderer.create_chart_view(
        &Chart::new(config.into_owned()),
        panel,
        ViewOptions::new().with_display_scale(scale),
    )
}

impl App {
    fn report(&self, what: &str, result: renderer::Result<()>) {
        match result {
            Ok(()) => {}
            // A busy or hidden window: the next frame tries again.
            Err(FiggyError::SurfaceAcquireFailed { .. }) => {}
            Err(error) => eprintln!("[{what}] {error}"),
        }
    }

    fn redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("figgy — draw and pick")
            .with_inner_size(LogicalSize::new(800.0, 500.0));
        let window = Arc::new(event_loop.create_window(attributes).expect("window"));
        match Scene::new(Arc::clone(&window)) {
            Ok(scene) => self.scene = Some(scene),
            Err(error) => {
                eprintln!("[init] {error}");
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
        self.redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested
            | WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                self.scene = None;
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(scene) = self.scene.as_mut() {
                    let result = scene.resize(size.width, size.height);
                    self.report("resize", result);
                }
                self.redraw();
            }
            // Window pixels: the space the window picks place the chart in.
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some([position.x as f32, position.y as f32]);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if let (Some(scene), Some(at)) = (self.scene.as_mut(), self.cursor) {
                    let result = scene.pick(at);
                    self.report("pick", result);
                }
                self.redraw();
            }
            WindowEvent::RedrawRequested => {
                if let Some(scene) = self.scene.as_mut() {
                    let result = scene.draw();
                    self.report("draw", result);
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop
        .run_app(&mut App::default())
        .expect("event loop run");
}
