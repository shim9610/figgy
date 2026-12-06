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
/// chart (M4); this enum only dispatches to the right handle.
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
    /// its x-to-pixel mapping (M4).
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

/// A host-prepared chart, stored behind its concrete type so
/// [`PreparedChart::with`](crate::PreparedChart::with) can lend it back.
pub(crate) trait ErasedPreparer: Send + Sync {
    fn prepare(
        &mut self,
        frame: &mut FrameGuard<'_>,
        panel_px: renderer::layout::Rect,
    ) -> renderer::Result<PreparedFrame>;
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

impl<T: crate::PrepareChart> ErasedPreparer for T {
    fn prepare(
        &mut self,
        frame: &mut FrameGuard<'_>,
        panel_px: renderer::layout::Rect,
    ) -> renderer::Result<PreparedFrame> {
        crate::PrepareChart::prepare(self, frame, panel_px)
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// What a widget draws.
pub(crate) enum SlotKind {
    Registered(Target),
    Prepared(Box<dyn ErasedPreparer>),
}

/// One widget's entry in the registry.
pub(crate) struct WidgetSlot {
    pub(crate) kind: SlotKind,
    /// The panel's view, created on the first prepare from the chart's
    /// document (a registered chart's raster is redrawn from the stored
    /// chart whenever it changed).
    pub(crate) view: Option<ChartView>,
    /// This widget's token from its last prepare. Per widget because egui
    /// runs every callback's `prepare` before any `paint`: one shared
    /// token would be overwritten by the other widgets' prepares.
    pub(crate) prepared: Option<PreparedFrame>,
    /// The widget's rect in the target's physical pixels.
    pub(crate) panel_px: renderer::layout::Rect,
    /// Pointer and selection state of a registered chart.
    pub(crate) pointer: Pointer,
    /// The style last applied, with the pixels per point it was applied at.
    pub(crate) applied_style: Option<(FiggyStyle, f32)>,
    /// The error of the last prepare, reported by the next `show`.
    pub(crate) prepare_error: Option<renderer::FiggyError>,
    /// The display's physical pixels per egui point at the last `show`.
    pub(crate) pixels_per_point: f32,
    /// The generation of each column a plot item uploaded, by the crate's
    /// internal column id: the host's revision and the length (the
    /// generation pattern). A changed generation re-uploads; nothing else
    /// does. The values themselves live only in the GPU pool.
    pub(crate) columns: HashMap<String, ColumnGeneration>,
    /// A fingerprint of the builders, items and hidden items the document
    /// was last written from.
    pub(crate) spec: Option<u64>,
    /// Moves whenever a column is re-uploaded or a monotonic group reduced.
    pub(crate) data_generation: u64,
    /// The data generation and spec the automatic bounds were fitted at.
    pub(crate) fitted: Option<(u64, u64)>,
    /// Each monotonic group's last revision, by group name.
    pub(crate) groups: HashMap<String, u64>,
}

/// What a column was last uploaded from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnGeneration {
    pub(crate) revision: u64,
    pub(crate) len: usize,
}

impl WidgetSlot {
    pub(crate) fn new(kind: SlotKind) -> Self {
        Self {
            kind,
            view: None,
            prepared: None,
            panel_px: renderer::layout::Rect {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
            pointer: Pointer::new(),
            applied_style: None,
            prepare_error: None,
            pixels_per_point: 1.0,
            columns: HashMap::new(),
            spec: None,
            data_generation: 0,
            fitted: None,
            groups: HashMap::new(),
        }
    }

    /// Removes the slot's chart and columns from the renderer.
    pub(crate) fn release(self, renderer: &mut Renderer) -> Result<(), Error> {
        match self.kind {
            SlotKind::Registered(Target::Chart(id)) => renderer.chart_mut(id)?.remove()?,
            SlotKind::Registered(Target::Monotonic(id)) => {
                renderer.monotonic_chart(id)?.remove()?
            }
            SlotKind::Prepared(_) => {}
        }
        for column in self.columns.keys() {
            renderer.remove_column(column)?;
        }
        Ok(())
    }

    pub(crate) fn target(&self) -> Option<Target> {
        match &self.kind {
            SlotKind::Registered(target) => Some(*target),
            SlotKind::Prepared(_) => None,
        }
    }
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
    /// A drag on the plot that pans the view.
    Pan,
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
    /// the groups' sources on release (M4).
    pub(crate) plot_resize: Option<Config>,
    /// The pending hover pick and where it was asked.
    pub(crate) hover_ticket: Option<GpuDataPickTicket>,
    pub(crate) hover_at: Option<[f32; 2]>,
    /// Set when the pointer moved since the pending pick was submitted.
    pub(crate) hover_stale: bool,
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
            hovered: None,
        }
    }
}
