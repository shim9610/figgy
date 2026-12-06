# egui_figure

figgy charts in [egui](https://github.com/emilk/egui), used as egui_plot's
plots are, drawn by the [figgy renderer](../renderer/README.md) inside
egui-wgpu paint callbacks. The crate's name is provisional.

| Dark | Light |
|---|---|
| ![Live dashboard, dark](assets/egui-dashboard-dark.png) | ![Live dashboard, light](assets/egui-dashboard-light.png) |

*The `live_dashboard` example: three channels at 2 kHz sliding through a
`MonotonicPlot`, beside a bar `Plot`, following egui's visuals.*

## Usage

Install the renderer once, from eframe's wgpu render state:

```rust,ignore
let render_state = cc.wgpu_render_state.as_ref().expect("eframe's wgpu renderer");
egui_figure::FiggyContext::install(&cc.egui_ctx, render_state, Default::default())?;
```

Then build plots every frame, as with egui_plot:

```rust,ignore
use egui_figure::{BarChart, Legend, Line, Plot, Points};

let response = Plot::new("signal")
    .legend(Legend::default())
    .x_axis_label("t [s]")
    .show(ui, |plot_ui| {
        plot_ui.line(Line::new("signal", &xs[..], &ys[..]).width(2.0).revision(revision));
        plot_ui.points(Points::new("peaks", &px[..], &py[..]).radius(4.0));
    });
if let Some(hovered) = &response.hovered {
    ui.label(format!("{hovered:?}"));
}
```

- **Items**: `Line`, `Points`, `BarChart` and `Heatmap`, styled as in
  egui_plot (`color`, `width`, `style`, `radius`, `shape`, `fill`, …).
- **Data**: an item takes any `ColumnSource`: `&[f64]`, `&[f32]` or a type
  of yours. The plot uploads it to the GPU on first use and again only
  when the item's `revision` or length changes; the GPU pool holds the only
  copy. A streamed source is not a `ColumnSource`, so it cannot be given.
- **State**: bounds, selection and hidden items live in egui's memory
  under the plot's id; the chart and its columns live in the figgy
  context. The host keeps no handle.

### Live plots

`MonotonicPlot` draws large, evenly spaced signals (telemetry, oscilloscope
and sensor views) at display resolution, whatever the sample count. A
`MonotonicGroup` lends the host's `MonotonicSource` for the frame; the plot
keeps no samples. Move the group's revision on by one and give the new
samples with `appended`: only they are reduced, and the window slides.

```rust,ignore
use egui_figure::{MonotonicGroup, MonotonicLine, MonotonicPlot};
use egui_figure::renderer::monotonic::MonotonicSlices;

let channels = [window.as_slice()];
let source = MonotonicSlices::new(start, 1e-3, &channels);
let new = [fresh.as_slice()];
let appended = MonotonicSlices::new(0.0, 1e-3, &new);
MonotonicPlot::new("sensors").show(ui, |plot_ui| {
    plot_ui.group(
        MonotonicGroup::new("daq", &source)
            .revision(revision)
            .appended(&appended)
            .line(MonotonicLine::new("pressure")),
    );
});
```

## Interactions

| Input | What it does |
|---|---|
| Drag the plot | Pans (`allow_drag`; `allow_plot_area_edit` moves and resizes the plot area instead) |
| Scroll | Pans (`allow_scroll`) |
| Ctrl + scroll, pinch | Zooms around the pointer (`allow_zoom`) |
| Secondary-button drag | Zooms to the box (`allow_boxed_zoom`) |
| Double click | Returns to the automatic bounds (`allow_double_click_reset`) |
| Click a legend entry | Hides or shows its item |
| `link_axis`, `link_cursor` | Plots of one group share their bounds, or draw each other's cursor |
| Hover | A GPU pick: `PlotResponse::hovered`, and a tooltip with the datum or the pointer's coordinates |
| Click on data | Selects it, highlighted by the renderer: `PlotResponse::selected` |
| Arrow keys, Escape | Step the selection, clear it |
| Drag the title, legend, axes, labels | Moves them |

On a live plot, a pan or zoom of x reduces the visible samples from the
lent source at the new range.

## Styles, DPI and export

`.style(FiggyStyle::from_visuals(&visuals))` maps egui's panel fill, text
colour, strokes and text size into the chart; `FiggyStyle::named(..)` picks
one of figgy's theme families. The chart is drawn in the display's
physical pixels (`pixels_per_point`). `egui_figure::export_png(ctx,
response.id, ExportScale::X1)` exports a plot at its size in points, `X2`
at twice that; `MonotonicPlot::export_png` takes the groups' sources.

## Escape hatch

`PreparedChart::new(id).show(ui, || MyChart::new())` paints any chart a
`PrepareChart` implementation prepares itself (polar, 3D, radial, a
streamed display); the host owns its interactions.

## Examples

```sh
cargo run -p egui_figure --example live_dashboard
cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed
```

`live_dashboard -- --capture <dir>` renders the dashboard headlessly in
dark and light and writes the two images above.

## License

MIT OR Apache-2.0.
