//! One widget's entry in the registry: what it draws, its view and token,
//! and its pointer state.

use std::collections::HashMap;

use renderer::layout::{DragSnap, SnapGuides};
use renderer::{
    ChartId, ChartView, Config, FrameGuard, GpuDataPickTicket, GpuPickRequest, HitId, HitMap,
    LayerRef, MonotonicChartDrawItem, MonotonicChartId, PickedData, PreparedFrame,
    RegisteredChartDrawItem, Renderer, ResizeHandle, SeriesConfig,
};

use crate::Error;
use crate::style::FiggyStyle;

/// The chart a registered widget draws: a general chart or a monotonic
/// one. The two id types keep the general calls away from a monotonic
/// chart; this enum only dispatches to the right handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Chart(ChartId),
    Monotonic(MonotonicChartId),
}

impl Target {
    pub(crate) fn config(self, renderer: &Renderer) -> renderer::Result<&Config> {
        match self {
            Self::Chart(id) => renderer.chart(id).map(|chart| chart.config()),
            Self::Monotonic(id) => renderer.monotonic_chart_ref(id).map(|chart| chart.config()),
        }
    }

    pub(crate) fn series(self, renderer: &Renderer) -> renderer::Result<&[SeriesConfig]> {
        match self {
            Self::Chart(id) => renderer.chart(id).map(|chart| chart.series()),
            Self::Monotonic(id) => renderer.monotonic_chart_ref(id).map(|chart| chart.series()),
        }
    }

    pub(crate) fn selection(self, renderer: &Renderer) -> renderer::Result<Option<HitId>> {
        match self {
            Self::Chart(id) => renderer.chart(id).map(|chart| chart.selection()),
            Self::Monotonic(id) => renderer
                .monotonic_chart_ref(id)
                .map(|chart| chart.selection()),
        }
    }

    pub(crate) fn set_selection(
        self,
        renderer: &mut Renderer,
        selected: Option<HitId>,
    ) -> renderer::Result<()> {
        match self {
            Self::Chart(id) => renderer.chart_mut(id)?.set_selection(selected),
            Self::Monotonic(id) => renderer.monotonic_chart(id)?.set_selection(selected),
        }
    }

    pub(crate) fn size_legend_selection(
        self,
        renderer: &Renderer,
    ) -> renderer::Result<Option<renderer::size_legend::SizeLegendRef>> {
        match self {
            Self::Chart(id) => renderer
                .chart(id)
                .map(|chart| chart.size_legend_selection()),
            Self::Monotonic(id) => renderer
                .monotonic_chart_ref(id)
                .map(|chart| chart.size_legend_selection()),
        }
    }

    pub(crate) fn set_size_legend_selection(
        self,
        renderer: &mut Renderer,
        part: Option<renderer::size_legend::SizeLegendRef>,
    ) -> renderer::Result<()> {
        match self {
            Self::Chart(id) => renderer.chart_mut(id)?.set_size_legend_selection(part),
            Self::Monotonic(id) => renderer
                .monotonic_chart(id)?
                .set_size_legend_selection(part),
        }
    }

    pub(crate) fn set_snap_guides(
        self,
        renderer: &mut Renderer,
        guides: SnapGuides,
    ) -> renderer::Result<()> {
        match self {
            Self::Chart(id) => renderer.chart_mut(id)?.set_snap_guides(guides),
            Self::Monotonic(id) => renderer.monotonic_chart(id)?.set_snap_guides(guides),
        }
    }

    pub(crate) fn step_selection(
        self,
        renderer: &mut Renderer,
        dx: i32,
        dy: i32,
    ) -> renderer::Result<bool> {
        match self {
            Self::Chart(id) => renderer.chart_mut(id)?.step_selection(dx, dy),
            Self::Monotonic(id) => renderer.monotonic_chart(id)?.step_selection(dx, dy),
        }
    }

    pub(crate) fn pick_data(
        self,
        renderer: &mut Renderer,
        request: GpuPickRequest,
    ) -> renderer::Result<GpuDataPickTicket> {
        match self {
            Self::Chart(id) => renderer.chart_mut(id)?.pick_data(request),
            Self::Monotonic(id) => renderer.monotonic_chart(id)?.pick_data(request),
        }
    }

    /// Writes `config` as the chart's document: the general call, or a
    /// monotonic chart's editor, which refuses a document that would move
    /// its x-to-pixel mapping.
    pub(crate) fn write_config(self, renderer: &mut Renderer, config: Config) -> Result<(), Error> {
        match self {
            Self::Chart(id) => renderer.chart_mut(id)?.set_config(config)?,
            Self::Monotonic(id) => renderer
                .monotonic_chart(id)?
                .edit_config(|editor| editor.assign(config))?
                .map_err(|kind| renderer::FiggyError::InvalidConfig {
                    field: "config",
                    kind,
                })?,
        }
        Ok(())
    }

    /// Writes `series` as the chart's series.
    pub(crate) fn write_series(
        self,
        renderer: &mut Renderer,
        series: Vec<SeriesConfig>,
    ) -> renderer::Result<()> {
        match self {
            Self::Chart(id) => renderer.chart_mut(id)?.set_series(series),
            Self::Monotonic(id) => renderer.monotonic_chart(id)?.set_series(series),
        }
    }

    /// Prepares the chart into `view` inside the open frame.
    pub(crate) fn prepare(
        self,
        frame: &mut FrameGuard<'_>,
        view: &mut ChartView,
    ) -> renderer::Result<PreparedFrame> {
        match self {
            Self::Chart(chart_id) => {
                frame.prepare_registered(&mut [RegisteredChartDrawItem { chart_id, view }])
            }
            Self::Monotonic(chart) => {
                frame.prepare_monotonic(&mut [MonotonicChartDrawItem { chart, view }])
            }
        }
    }
}

/// One widget's entry in the registry.
pub(crate) struct WidgetSlot {
    pub(crate) target: Target,
    /// The panel's view, created on the first prepare from the chart's
    /// document (a registered chart's raster is redrawn from the stored
    /// chart whenever it changed).
    pub(crate) view: Option<ChartView>,
    /// This widget's token from its last prepare. Per widget because egui
    /// runs every callback's `prepare` before any `paint`: one shared
    /// token would be overwritten by the other widgets' prepares.
    pub(crate) prepared: Option<PreparedFrame>,
    /// The offset the paint moves the chart by: the widget's true corner
    /// less the prepared one, negative when the widget starts left of or
    /// above the target.
    pub(crate) offset_px: [i32; 2],
    /// Pointer and selection state of a registered chart.
    pub(crate) pointer: Pointer,
    /// The style last applied, with the pixels per point it was applied at.
    pub(crate) applied_style: Option<(FiggyStyle, f32)>,
    /// The visuals' ink last written into a plot without a host style.
    pub(crate) applied_ink: Option<crate::style::VisualsStyle>,
    /// The pixels per point the default chrome of a plot without a host
    /// style was sized for (`shell::default_config`); `None` before the
    /// first sync, which takes the creating frame's.
    pub(crate) default_scale: Option<f32>,
    /// The outer margins of the plot's fitted layout at the last size that
    /// held them unshrunk (`shell::place`).
    pub(crate) natural_margins: Option<[f32; 4]>,
    /// The fill the plot is drawn on: the `Ui`'s panel fill when it was
    /// last shown. An export starts from it, so the PNG is what the screen
    /// shows (a transparent chart background shows this fill).
    pub(crate) backdrop: egui::Color32,
    /// The error of the last prepare, reported by the next `show`.
    pub(crate) prepare_error: Option<renderer::FiggyError>,
    /// The display's physical pixels per egui point at the last `show`.
    pub(crate) pixels_per_point: f32,
    /// The generation of each column a plot item uploaded, by the crate's
    /// internal column id: the host's revision and the length (the
    /// generation pattern). A changed generation re-uploads; nothing else
    /// does. The values themselves live only in the GPU pool.
    pub(crate) columns: HashMap<String, ColumnGeneration>,
    /// The candle summaries drawn, by series id, with what they were made
    /// from: re-made only when the data or the zoom level changes.
    pub(crate) summaries: HashMap<
        String,
        (
            crate::summary::SummaryKey,
            std::sync::Arc<crate::summary::Summary>,
        ),
    >,
    /// A fingerprint of the builders, items and hidden items the document
    /// was last written from.
    pub(crate) spec: Option<u64>,
    /// A fingerprint of what the automatic bounds depend on besides the
    /// data: the series set (items or lines, their emptiness and the
    /// hidden ones) and the axes' kind. A title or a label is not part of
    /// it, so a change to one asks no fit.
    pub(crate) shape: Option<u64>,
    /// A polar plot's radius label ray its builders asked for when the
    /// document was last written (`PolarSpec::host_ray`).
    pub(crate) host_ray: Option<f64>,
    /// Moves whenever a column is re-uploaded or a monotonic group reduced.
    pub(crate) data_generation: u64,
    /// The data generation and spec the automatic bounds were last checked
    /// at (fitted, or found to need no fit).
    pub(crate) fitted: Option<(u64, u64)>,
    /// The fits the plot asked the renderer for and committed.
    pub(crate) fits: u64,
    /// A live plot's full calls: each reduces the source's visible range
    /// again, so a frame of appends should make none.
    pub(crate) full_reductions: u64,
    /// The picks the plot asked the renderer for (hover and press).
    pub(crate) picks: u64,
    /// The rows a lasso or box selected, by series id (#684): the mask
    /// the renderer read back, one bit per row, the only copy. Each
    /// non-empty one is also uploaded as the row set the series
    /// highlights (`region_row_set`).
    pub(crate) regions: HashMap<String, renderer::RowSelection>,
    /// The region selection changed this frame: reported once.
    pub(crate) region_changed: bool,
    /// The viewport and frame the plot was last shown in.
    pub(crate) shown: crate::context::ShownAt,
    /// `.keep_alive(true)`: never evicted to make room.
    pub(crate) keep_alive: bool,
    /// The egui pass whose input the plot last applied: a frame run again
    /// after an eviction must not have applied any.
    pub(crate) input_pass: u64,
    /// The items' column keys on the last frame, by index: a selection or
    /// hover on an index another item took ends.
    pub(crate) item_keys: Vec<u64>,
    /// The items' identities on the last frame, by index (`item_keys` in
    /// `plot.rs`), and each identity's column key: a renamed item keeps
    /// its columns (N2).
    pub(crate) identities: Vec<u64>,
    pub(crate) aliases: HashMap<u64, u64>,
    /// How many items without an id each kind-and-name group held last
    /// frame: a group that changed was told apart by an order that
    /// shifted (N3).
    pub(crate) group_counts: HashMap<u64, u32>,
    /// What decided the width of a live plot's tick labels when its layout
    /// was last checked against them (`monotonic::label_key`): the check
    /// lays the document out on the CPU, so it runs only when this moves.
    pub(crate) label_key: Option<[u64; 6]>,
    /// The data's extents at the last fit, as the plot's kind reads them
    /// from the pool's column statistics: scalars only.
    pub(crate) fit_extents: Option<crate::shell::DataExtents>,
    /// A column changed its length, or a record was uploaded, since the
    /// last fit: the statistics cannot say the bounds still hold.
    pub(crate) reshaped: bool,
    /// Each monotonic group's last reduced data, by group name: the lent
    /// buffer's issued number (`None` for a host's source) and the
    /// revision.
    pub(crate) groups: HashMap<String, (Option<u64>, u64, u64)>,
    /// A fingerprint of the annotations the layer was last written from.
    pub(crate) annotations: Option<u64>,
    /// A 3D plot's builder camera last written (the user orbits from it).
    pub(crate) camera: Option<[f64; 3]>,
    /// A figure's annotations its builder wrote: the host's follow them.
    pub(crate) figure_notes: usize,
    /// The fingerprint of a figure's builder input last built.
    pub(crate) figure_content: Option<u64>,
}

/// What a column was last uploaded from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnGeneration {
    pub(crate) revision: u64,
    pub(crate) len: usize,
    /// What the id names in the pool: a column, a record or a ragged
    /// column.
    pub(crate) kind: Stored,
}

impl ColumnGeneration {
    /// A record of named columns (a box plot's summaries), not a column.
    pub(crate) fn record(self) -> bool {
        self.kind == Stored::Record
    }
}

/// What an upload id names in the pool, so it is removed by the call that
/// stored it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Stored {
    Column,
    /// A record of named columns (a box plot's summaries).
    Record,
    /// A ragged column (a violin's curve): groups of values with offsets.
    Ragged,
    /// A tree column (a builder's hierarchy): a parent per node.
    Tree,
}

impl Stored {
    /// Removes `id` from the pool with the call that matches its kind.
    pub(crate) fn remove(
        self,
        renderer: &mut renderer::Renderer,
        id: &str,
    ) -> renderer::Result<bool> {
        match self {
            Self::Column => renderer.remove_column(id),
            Self::Record => renderer.remove_record(id),
            Self::Ragged => renderer.remove_ragged(id),
            Self::Tree => renderer.remove_tree(id),
        }
    }
}

impl WidgetSlot {
    pub(crate) fn new(target: Target) -> Self {
        Self {
            target,
            view: None,
            prepared: None,
            offset_px: [0, 0],
            pointer: Pointer::new(),
            fits: 0,
            full_reductions: 0,
            picks: 0,
            regions: HashMap::new(),
            region_changed: false,
            shown: crate::context::ShownAt {
                viewport: egui::ViewportId::ROOT,
                frame: 0,
                tick: 0,
                pass: u64::MAX,
            },
            keep_alive: false,
            input_pass: 0,
            item_keys: Vec::new(),
            identities: Vec::new(),
            aliases: HashMap::new(),
            group_counts: HashMap::new(),
            label_key: None,
            fit_extents: None,
            reshaped: false,
            applied_style: None,
            applied_ink: None,
            default_scale: None,
            natural_margins: None,
            backdrop: egui::Color32::TRANSPARENT,
            prepare_error: None,
            pixels_per_point: 1.0,
            columns: HashMap::new(),
            summaries: HashMap::new(),
            spec: None,
            shape: None,
            host_ray: None,
            data_generation: 0,
            fitted: None,
            groups: HashMap::new(),
            annotations: None,
            figure_notes: 0,
            figure_content: None,
            camera: None,
        }
    }

    /// Moves the slot to a chart registered in place of its own: the view,
    /// the token and the pointer state (hit map, pick tickets, gesture)
    /// were the old chart's and start afresh; the annotation selection is
    /// kept. The caller removes the old chart.
    pub(crate) fn retarget(&mut self, target: Target) {
        let selected_annotation = self.pointer.selected_annotation;
        self.target = target;
        self.view = None;
        self.prepared = None;
        self.pointer = Pointer::new();
        self.pointer.selected_annotation = selected_annotation;
    }

    /// Removes the slot's chart and columns from the renderer.
    pub(crate) fn release(self, renderer: &mut Renderer) -> Result<(), Error> {
        // Everything goes, even after a failure; the first error is
        // reported.
        let mut first: Result<(), Error> = match self.target {
            Target::Chart(id) => renderer
                .chart_mut(id)
                .and_then(|chart| chart.remove())
                .map_err(Error::from),
            Target::Monotonic(id) => renderer
                .monotonic_chart(id)
                .and_then(|chart| chart.remove())
                .map_err(Error::from),
        };
        for series in self.regions.keys() {
            let removed = renderer.remove_row_set(&region_row_set(self.target, series));
            if first.is_ok() {
                first = removed.map(drop).map_err(Error::from);
            }
        }
        for (column, generation) in &self.columns {
            let removed = generation.kind.remove(renderer, column);
            if first.is_ok() {
                first = removed.map(drop).map_err(Error::from);
            }
        }
        first
    }
}

/// The row set column a lasso or box selection of `series` uploads, which
/// the series highlights (`SeriesConfig::highlight_rows`): named by the
/// chart, so it never meets a host column or another plot's set.
pub(crate) fn region_row_set(target: Target, series: &str) -> String {
    let chart = match target {
        Target::Chart(id) => format!("{id:?}"),
        Target::Monotonic(id) => format!("{id:?}"),
    };
    format!("egui_figure/region/{chart}/{series}")
}

/// The gesture a press started.
#[derive(Debug)]
pub(crate) enum Gesture {
    /// No gesture.
    Idle,
    /// An annotation item, or one of its handles, of the active annotation
    /// layer.
    Annotation {
        index: usize,
        handle: Option<ResizeHandle>,
    },
    /// A chart element, or one of its resize handles. `at` is the pointer
    /// in document pixels.
    Element {
        id: HitId,
        handle: Option<ResizeHandle>,
        at: [f32; 2],
    },
    /// A bar's (or box's, range bar's, radar vertex's) value label.
    ValueLabel,
    /// A part of the size legend (#798), which reads its series.
    SizeLegend(renderer::size_legend::SizeLegendRef),
    /// A drag on the plot that pans the view; `from` is the press, which
    /// picks the panel that pans (a figure's docked panel or the parent).
    Pan { from: [f32; 2] },
    /// A press on the plot: a drag moves the plot area (`data_area`), a
    /// click selects `picked` (or the plot area on a miss).
    Plot {
        data_area: Option<HitId>,
        picked: Option<PickedData>,
        at: [f32; 2],
    },
}

/// The hit map's registration key (as the web wrapper's `sync_hitmap`):
/// the active layer, the overlay and subplot counts, the active subplot's
/// overlay count, the active overlay's links, and a fingerprint of the
/// polar category label counts. A changed key rebuilds the map.
pub(crate) type HitmapKey = (
    LayerRef,
    usize,
    Option<usize>,
    usize,
    Option<(bool, bool)>,
    u64,
);

/// Pointer and selection state of one registered widget.
pub(crate) struct Pointer {
    /// A primary press started on this widget and is still held.
    pub(crate) pressed: bool,
    pub(crate) hitmap: HitMap,
    pub(crate) hitmap_key: Option<HitmapKey>,
    pub(crate) gesture: Gesture,
    pub(crate) drag_snap: DragSnap,
    pub(crate) snap_modifier: bool,
    pub(crate) selected_annotation: Option<usize>,
    pub(crate) annotation_guides: SnapGuides,
    /// A plot-area resize a monotonic plot's drag proposes; applied with
    /// the groups' sources on release.
    pub(crate) plot_resize: Option<Config>,
    /// The pending hover pick and where it was asked.
    pub(crate) hover_ticket: Option<GpuDataPickTicket>,
    pub(crate) hover_at: Option<[f32; 2]>,
    /// Set when the pointer moved since the pending pick was submitted,
    /// or the view did (`hover_view`).
    pub(crate) hover_stale: bool,
    /// The bounds the last hover pick was asked at: a zoom or pan under a
    /// still pointer puts other data under it.
    pub(crate) hover_view: Option<crate::PlotBounds>,
    /// The last resolved hover pick.
    pub(crate) hovered: Option<PickedData>,
}

impl Pointer {
    pub(crate) fn new() -> Self {
        Self {
            pressed: false,
            hitmap: HitMap::standard_chart(),
            hitmap_key: None,
            gesture: Gesture::Idle,
            drag_snap: DragSnap::off(),
            snap_modifier: false,
            selected_annotation: None,
            annotation_guides: SnapGuides::NONE,
            plot_resize: None,
            hover_ticket: None,
            hover_at: None,
            hover_stale: false,
            hover_view: None,
            hovered: None,
        }
    }
}
