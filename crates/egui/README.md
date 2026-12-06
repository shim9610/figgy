# figgy-egui

figgy charts as [egui](https://github.com/emilk/egui) widgets, drawn by the
[figgy renderer](../renderer/README.md) inside egui-wgpu paint callbacks.

| Dark | Light |
|---|---|
| ![Live dashboard, dark](assets/egui-dashboard-dark.png) | ![Live dashboard, light](assets/egui-dashboard-light.png) |

*The `live_dashboard` example: three channels at 2 kHz sliding through a
monotonic plot, beside a bar chart, following egui's visuals.*

## What it covers

- **`MonotonicPlot`**: live telemetry, oscilloscope and sensor views
  through figgy's monotonic chart. Your samples stay in your memory: lend
  them as a `MonotonicSource` to `set_monotonic` (the whole data, the x
  range or autoscale), `append_monotonic` (new samples only; a sliding
  append scrolls the window), `show` (a resize of the egui rect reduces
  from them) and `export_png`. The plot keeps no copy; a frame costs the
  plot's width, not the sample count.
- **`Chart`**: line and scatter (`Xy`), category bar and heatmap (`Field`)
  series over columns you register with `FiggyContext::add_column`.
- **`PreparedChart`**: the escape hatch for any other chart (polar, 3D,
  radial, a streamed display): you prepare it in `PrepareChart::prepare`
  and the widget paints it.
- **`FiggyStyle`**: `FiggyStyle::from_visuals(&visuals)` (or
  `from_style(&style)`) maps egui's panel fill, text colour, strokes and
  text size into the chart's document; `FiggyStyle::named(ThemeFamily)`
  picks one of figgy's theme families.

`egui` and `egui-wgpu` 0.38 use wgpu 30, the same major as figgy. The crate
is native only; the browser product is the `figgy` crate.

## Quick start

```rust,no_run
use figgy_egui::{FiggyContext, FiggyOptions, FiggyStyle, MonotonicPlot};
use figgy_egui::renderer::{default, MonotonicGroupRef, MonotonicRange, SeriesConfig};
use figgy_egui::renderer::monotonic::{MonotonicAppend, MonotonicSlices};

struct App {
    figgy: FiggyContext,
    plot: MonotonicPlot,
    window: Vec<f32>, // your samples
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, figgy_egui::Error> {
        let render_state = cc.wgpu_render_state.as_ref().expect("the wgpu renderer");
        let figgy = FiggyContext::new(render_state, FiggyOptions::default())?;
        let series = vec![SeriesConfig::monotonic_line("ch0", "daq", 0).label("channel 0")];
        let plot = MonotonicPlot::new(&figgy, default::default_config(), series)?;
        let window: Vec<f32> = (0..10_000).map(|i| (i as f32 * 0.01).sin()).collect();
        plot.set_monotonic("daq", &MonotonicSlices::new(0.0, 1e-3, &[window.as_slice()]),
            MonotonicRange::Autoscale)?;
        Ok(Self { figgy, plot, window })
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // New samples: only they are lent to the append.
        let fresh: Vec<f32> = vec![0.0; 33];
        let _ = self.plot.append_monotonic("daq", &MonotonicSlices::new(0.0, 1e-3, &[fresh.as_slice()]),
            MonotonicAppend::sliding());
        self.window.drain(..fresh.len());
        self.window.extend_from_slice(&fresh);

        self.plot.set_style(FiggyStyle::from_style(&ui.ctx().global_style()));
        let start = 0.0; // the x of the window's first sample
        let source = MonotonicSlices::new(start, 1e-3, &[self.window.as_slice()]);
        let response = self.plot.show(ui, &[MonotonicGroupRef::new("daq", &source)]);
        if let Some(hovered) = &response.hovered {
            ui.label(format!("{hovered:?}"));
        }
        ui.ctx().request_repaint();
    }

    fn on_exit(&mut self) {
        let _ = self.figgy.shutdown();
    }
}
```

## Interactions

Each widget maps egui's pointer and keys to figgy's own interactions, as
the browser wrapper does:

| Input | What it does |
|---|---|
| Hover | A GPU data pick, polled each frame: `FiggyResponse::hovered` and a tooltip |
| Click on data | Selects the datum (`Config::picked_data`), highlighted by the renderer: `FiggyResponse::selected` |
| Click on the plot elsewhere | Selects the plot area, with its resize handles |
| Drag | Moves the title, legend, axes, tick labels, axis titles, the plot area, a bar's value label, or (on the active annotation layer) an annotation; snaps to guides, Alt turns snapping off |
| Drag a resize handle | Resizes the plot area or an annotation; a monotonic plot applies the resize with the sources on release |
| Arrow keys (focused) | `step_selection` |
| Escape (focused) | Clears the selection |

Positions are taken from `egui::Context::pixels_per_point`: the chart's
document is drawn in the display's physical pixels, and `ExportScale::X1`
exports it at the widget's size in points, `X2` at twice that.

## Frames

`FiggyContext::new` installs one renderer in egui-wgpu's
`CallbackResources`; no lock is added. Each widget's paint callback
prepares its chart inside its own frame guard and keeps its own
`PreparedFrame` token, since egui runs every prepare before any paint.
The raw pattern is described in
[USAGE.md, "egui integration pattern"](../renderer/USAGE.md#egui-integration-pattern-summary).

## Examples

```sh
cargo run -p figgy-egui --example live_dashboard
cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed
```

`live_dashboard -- --capture <dir>` renders the dashboard headlessly in
dark and light and writes the two images above.

## License

MIT OR Apache-2.0.
