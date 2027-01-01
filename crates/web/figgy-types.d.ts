// TypeScript types of figgy's web API (#499): the documents the kernel
// (`FiggyPage`, its chart objects `FiggyChart` from `page.chart(id)` and
// `FiggyBoundedChart` from `page.radial(id)`, #722) and `<figgy-chart>` take
// and return,
// and the results of their queries. The generated `pkg/figgy.d.ts` embeds
// this file; `figgy-chart.d.ts` imports it.
//
// Hand-written and kept in step with the serde types of `figgy-model` and
// the results of the web wrapper: `src/typescript_samples.rs` writes real
// outputs (the default config, the released documents, the series of every
// family) to `tests/types/samples.ts`, and `tests/typescript.test.mjs`
// type-checks them against these declarations with `tsc --strict`.
//
// Document JSON keeps the field names of the Rust model (snake_case), as
// `SCHEMA.md` documents them. Option objects a method takes (`{ fontSize }`,
// `{ maxChunkBytes }`) are camelCase JavaScript.
//
// Units: `FiggyChart` and `FiggyBoundedChart` take pointer positions and
// deltas in physical canvas pixels (the canvas's `width`/`height` space,
// not CSS pixels), and report rectangles in physical canvas pixels unless
// a field says document (logical) pixels.

/**
 * JSON text of the streaming protocol between `figgy-chart.js` and the
 * kernel: a `string`, which the element parses. Every other method takes
 * and returns objects.
 */
export type FiggyJson = string;

/** `[x, y, width, height]`. */
export type FiggyRectTuple = [number, number, number, number];

/** A rectangle in document pixels and in physical canvas pixels. */
export interface FiggyRectPair {
    document: FiggyRectTuple;
    canvas: FiggyRectTuple;
}

// ---- results of queries -------------------------------------------------

/** Background pipeline compiles of one scope (#299). */
export interface FiggyPipelineCounts {
    total: number;
    ready: number;
    /** Waiting or compiling. */
    compiling: number;
    failed: number;
}

/** `FiggyChart.pipelineStatus()`. */
export interface FiggyPipelineStatus {
    /** What the last frame needed. */
    screen: FiggyPipelineCounts;
    /** Every compile scheduled so far. */
    all: FiggyPipelineCounts;
    /** Whether the last frame drew every series. */
    frame_complete: boolean;
}

/** `FiggyReadiness.status()` (#315). */
export interface FiggyReadinessStatus {
    screen: FiggyPipelineCounts;
    all: FiggyPipelineCounts;
    /** The chart was freed; the counts are zero then. */
    disposed: boolean;
}

/** One failed background compile, from `FiggyChart.pipelineFailures()`. */
export interface FiggyPipelineFailure {
    label: string;
    kind: "validation" | "internal" | "rejected" | "device_lost" | "cancelled";
    message: string;
}

/** `validateConfig`: the first refusal, if any; it never throws for one. */
export interface FiggyValidationReport {
    valid: boolean;
    errors: FiggyValidationError[];
}

export interface FiggyValidationError {
    stage: "parse" | "chart" | "series";
    /** `"bottom_x"`, `"colorbar.axis"`, `"series[2]"`, or `"config"` / `"series"` for a value that does not read. */
    path: string;
    field: string | null;
    series_id: string | null;
    series_index: number | null;
    /** The rule's snake_case code, `"json"` for a parse error. */
    code: string;
    message: string;
    /** For a parse error. */
    line?: number;
    column?: number;
}

/** A column a legacy document conversion uploads, without its values. */
export type FiggyUploadDescriptor =
    | { column: string; role: "positions" | "values"; len: number }
    | { column: string; role: "box_record"; rows: number; fields: string[] }
    | { column: string; role: "box_outliers"; len: number; groups: number };

/** `convertCategoricalDocument` and its siblings. */
export interface FiggyConvertedDocument {
    config: FiggyConfig;
    series: FiggySeriesConfig[];
    uploads: FiggyUploadDescriptor[];
    columns: FiggyConvertedColumn[];
    notes: FiggyConversionNote[];
}

/** What `setCategoricalDocument` and its siblings return. */
export interface FiggyConversionReport {
    config: FiggyConfig;
    series: FiggySeriesConfig[];
    columns: FiggyConvertedColumn[];
    notes: FiggyConversionNote[];
    [key: string]: unknown;
}

/** The point fields of a pick. */
export interface FiggyPointFields {
    source_id: string | null;
    series_id: string;
    point_index: number;
    distance_px: number;
}

/** Every pickable series' datum nearest to the cursor (#381). */
export interface FiggyNearestDatum extends FiggyPointFields {
    layer: FiggyLayerRef;
}

/**
 * `pickPoint`: the hit's point fields (all `null` on a miss) and
 * `nearest`; a value label hit names its `label_id`; a streamed display
 * answers the point fields alone.
 */
export interface FiggyPointPick {
    source_id: string | null;
    series_id: string | null;
    point_index: number | null;
    distance_px: number | null;
    nearest?: FiggyNearestDatum[];
    label_id?: string;
}

/** `pickData`: the typed hit, tagged by `kind`. */
export type FiggyDataPick =
    | ({ kind: "point" } & FiggyPointFields)
    | {
          kind: "histogram_bin";
          source_id: string | null;
          series_id: string;
          bin_index: number;
          distance_px: number;
          half?: FiggyViolinHalf;
          extent_px?: number;
      }
    | { kind: "matrix_cell"; source_id: string | null; series_id: string; x_index: number; y_index: number; distance_px: number }
    | { kind: "contour_level"; source_id: string | null; series_id: string; level_index: number; x_index: number; y_index: number; distance_px: number }
    | { kind: "value_label"; source_id: string | null; series_id: string; category_index: number; label_id: string; distance_px: number; part?: unknown }
    | { kind: "mesh_triangle"; source_id: string | null; series_id: string; triangle_index: number; vertex_index: number; distance_px: number }
    | { kind: "molecule_bond"; source_id: string | null; series_id: string; bond_index: number; distance_px: number }
    | { kind: "polygon"; source_id: string | null; series_id: string; polygon_index: number; distance_px: number }
    | { kind: "edge"; source_id: string | null; series_id: string; edge_index: number; distance_px: number }
    | { kind: "feynman_vertex" | "feynman_propagator"; source_id: string | null; series_id: string; index: number; distance_px: number }
    | { kind: "feynman_label"; source_id: string | null; series_id: string; part: unknown; index: number; distance_px: number };

/** `selectionDetails`: the selection's identity and the fields its family reads back. */
export interface FiggySelectionDetails {
    identity: FiggyPickedDataRef;
    series_id: string;
    [key: string]: unknown;
}

/** `panelAt`: the panel on top at a canvas point. */
export interface FiggyPanelHit {
    layer: FiggyLayerRef;
    panel: number;
    subplot: number | null;
    active: boolean;
    in_data_area: boolean;
    /** The point in document pixels. */
    document: [number, number];
}

/** One panel of `inspectDocumentLayout`. */
export interface FiggyLayoutPanel {
    index: number;
    layer: FiggyLayerRef;
    subplot: number | null;
    member: string | null;
    frame: FiggyRectPair | null;
    data_area: FiggyRectPair | null;
}

/** `inspectDocumentLayout` and `inspectConfigLayout`. */
export interface FiggyDocumentLayout {
    /** Canvas pixels per document pixel. */
    scale: number;
    surface: [number, number];
    document_area: FiggyRectPair;
    active_layer: FiggyLayerRef;
    panels: FiggyLayoutPanel[];
}

/** `dataAreaRect`: the active layer's exact data area. */
export interface FiggyDataAreaRect extends FiggyRectPair {
    layer: FiggyLayerRef;
    panel: number;
}

/** One warning of the last drawn frame (`renderWarnings`), tagged by `kind`. */
export interface FiggyRenderWarning {
    kind:
        | "MajorSpacingReplaced"
        | "MinorCountClamped"
        | "LogDecadeStepAdjusted"
        | "AnnotationSkipped"
        | "LegendSymbolMismatch"
        | "HexagonalCoordinatesNotUniform"
        | "Other";
    message: string;
    axis?: string;
    requested?: number | null;
    used?: number | null;
    reason?: string;
    limit?: number;
    index?: number;
    legend?: string;
    entry?: number;
    series_id?: string;
    role?: string;
    column?: string;
}

/** An annotation the current frame skipped. */
export interface FiggyAnnotationWarning {
    /** The skipped item's id, as the annotation calls take it. */
    id: string | null;
    /** Its position in `config.annotations.items`. */
    index: number;
    reason: "NonFinite" | "NoValueAxis" | "OutOfRange" | "EmptyText" | string;
}

/** One drawn annotation (`annotations()`), rects in physical canvas pixels. */
export interface FiggyDrawnAnnotation {
    /** Its place in the document's annotation list. */
    index: number;
    /** The id the annotation methods take (`""` for an item without one). */
    id: string;
    /** The `hitTest` id of the drawn item: `"annotation_<index>"`. */
    element: string;
    kind: "ReferenceLine" | "Span" | "Text" | "Arrow" | "Rect" | "Ellipse" | "Polygon" | "Table" | "Annotation";
    rect: FiggyRectTuple;
    handles: FiggyRectTuple[];
    selected: boolean;
}

/** A placed annotation shape in one unit system. */
export type FiggyAnnotationShape = (
    | { shape: "line" | "arrow" | "polygon"; points: [number, number][] }
    | { shape: "span" | "text" | "table"; rect: FiggyRectTuple }
) & { bounds: FiggyRectTuple };

/** `annotationPreview`. */
export type FiggyAnnotationPreview =
    | { kind: string; visible: boolean; drawn: true; canvas: FiggyAnnotationShape; document: FiggyAnnotationShape | null }
    | { kind: string; visible: boolean; drawn: false; reason: string };

/** `decorationBounds`, in physical canvas pixels. */
export interface FiggyDecorationBounds {
    rect: FiggyRectTuple;
    handles: FiggyRectTuple[];
    outline?: [number, number][];
    ring?: { center: [number, number]; radius: number };
}

/** One decoration of `FiggyBoundedChart.decorations()`. */
export interface FiggyDecorationBox {
    /** The id `hitTest` reports and `selectDecoration` takes. */
    id: string;
    rect: FiggyRectTuple;
    handles: FiggyRectTuple[];
}

/** `seriesDrawInfo`: counts, not pixels. */
export interface FiggySeriesDrawInfo {
    drawn_count: number;
    cols: number;
    rows: number;
    truncated: boolean;
}

/** `gpuMemoryStatus` and `releaseUnusedGpuMemory`, in bytes. */
export interface FiggyGpuMemoryStatus {
    total_bytes: number;
    live_bytes: number;
    retired_bytes: number;
    memory_budget_bytes: number;
    pool: {
        capacity_bytes: number;
        used_bytes: number;
        free_bytes: number;
        largest_free_bytes: number;
        backup_bytes: number;
        retired_bytes: number;
        auto_growth: boolean;
    };
    resources: { kind: string; live_bytes: number; retired_bytes: number }[];
    sources: {
        id: string;
        length: number;
        /** A decimal string: revisions can pass 2^53. */
        revision: string | null;
        residency: "resident" | "streamed";
        encoded_bytes: number | null;
    }[];
}

/** One parameter of a draw style mode (`drawStyleParamSpecs`). */
export interface FiggyDrawStyleParamSpec {
    key: string;
    min: number;
    max: number;
    default: number;
    integer: boolean;
}

/** What a monotonic full or append call did (#271). */
export interface FiggyMonotonicUpdate {
    len: number;
    truncated: boolean;
    dropped: number;
    x_range: [number, number];
    pixel_offset: number;
}

/** A monotonic series that waits for its group's source. */
export interface FiggyMonotonicNeed {
    series_id: string;
    group: string;
    change: string;
}

// ---- arguments ----------------------------------------------------------

/** `richTextFromTex`'s options. */
export interface FiggyTexOptions {
    /** Logical pixels. */
    fontSize: number;
    /** `""` (the default) is the renderer's font. */
    font?: string;
    /** Default opaque black. */
    color?: FiggyColor;
}

/** The loss policy of `setCategoricalDocument` and its siblings (#334). */
export interface FiggyDocumentOptions {
    /** Refuse the conversion when it drops or changes these paths, or any. */
    refuse?: string[] | "any";
}

/** `convertCategoricalDocument`'s options: the chart area to convert on. */
export interface FiggyConvertOptions {
    chart_area?: FiggyRectTuple;
}

/** `fitConfigScoped`'s scope (#334). */
export interface FiggyFitScope {
    layer: FiggyLayerRef;
    axes: ("x" | "y" | "z")[];
    linked?: "group" | "target";
    keep?: { layer: FiggyLayerRef; axis: "x" | "y" | "z" }[];
}

/** The charts a theme call themes: all, the base chart, subplots, or the base chart and subplots. */
export type FiggyThemeScope = "all" | "base" | (number | "base")[];

/** `beginColumnUpload`'s column. */
export interface FiggyColumnUpload {
    id: string;
    length: number;
    encoding: "f32" | "f64";
    /** `columnRevision(id)`, or `null` / absent for an id that is not registered. */
    sourceRevision?: number | null;
    maxChunkBytes: number;
}

/** A `ColumnTransaction.stage` column. */
export type FiggyColumnStage = Omit<FiggyColumnUpload, "maxChunkBytes">;

/** Typed arrays a monotonic source reads. */
export type FiggyMonotonicArray =
    | Float64Array
    | Float32Array
    | Int32Array
    | Int16Array
    | Uint16Array
    | Uint8Array;

/** One monotonic group's source (#271): samples at `start + i * interval`. */
export interface FiggyMonotonicSource {
    group: string;
    start: number;
    interval: number;
    /** One typed array per channel, or one interleaved array with `stride`. */
    data: FiggyMonotonicArray[] | FiggyMonotonicArray;
    stride?: number;
    columns?: ArrayLike<number>;
}

/** The new samples of `appendMonotonic`: they continue the full call's grid. */
export type FiggyMonotonicSamples = Omit<FiggyMonotonicSource, "start" | "interval">;

/** `appendMonotonic`'s options. */
export interface FiggyAppendOptions {
    sliding?: boolean;
}

/** `setMonotonic`'s range: the x range, or a fit to the samples. */
/**
 * A monotonic full call's x range: `[min, max]`, `"autoscale"`, or
 * `{ trailing: span }`, the last `span` x units, after which every append
 * slides the window until a full call with another range (#587).
 */
export type FiggyMonotonicRange = [number, number] | "autoscale" | { trailing: number };

/** `configureStreaming`'s limits; byte limits are safe integers. */
export interface FiggyStreamingLimits {
    maxActiveCharts: number;
    maxInFlightChunks: number;
    maxColumnsPerChunk: number;
    maxChunkInputBytes: number;
    maxInFlightGpuBytes: number;
}

/**
 * One init stage reported by the `onProgress` of `FiggyPage.create`,
 * `prewarmAllWithProgress` and the element's
 * `figgy-init-progress` event. An output: `scope` and `stage` name the
 * renderer's stages and gain values as it changes, so a host keeps a
 * default branch when it switches on them.
 */
export interface FiggyInitProgressEvent {
    scope: string;
    stage: string;
    phase: "started" | "finished";
}

/**
 * The `onProgress` of `FiggyPage.create` and the callback of
 * `prewarmAllWithProgress`. It must not call the page; an exception it throws rejects the call that reported the stage.
 */
export type FiggyInitProgressCallback = (event: FiggyInitProgressEvent) => void;

/** `FiggyPage.create`: both optional; any other key is refused. */
export interface FiggyCreateOptions {
    shaders?: "basic" | "full";
    onProgress?: FiggyInitProgressCallback;
}

/** A radial document (`FiggyBoundedChart`). */
export type FiggyRadialDocument = FiggyRadialChart;

/** A map chart's camera: centre longitude and latitude in degrees, zoom from 0. */
export interface FiggyMapCamera {
    lon: number;
    lat: number;
    zoom: number;
}

/** How one layer of a map archive is drawn: each geometry kind draws when its colour is set. */
export interface FiggyMapLayerStyle {
    layer: number;
    visible?: boolean;
    fill?: FiggyColor;
    line?: FiggyColor;
    line_width?: number;
    point?: FiggyColor;
    point_radius?: number;
    name?: string;
    label?: FiggyMapLabelStyle;
    /**
     * Fill colour by a value column (#1041): one value per layer-wide
     * feature id, added with `addColumn`. `Value` reads the document's
     * `colorbar`; `Category` paints value `i` in category `i`'s colour.
     */
    fill_by?: FiggyPolygonColor;
    /** Line colour by a value column, as `fill_by`. */
    line_by?: FiggyPolygonColor;
    /** Point colour by a value column, as `fill_by`. */
    point_by?: FiggyPolygonColor;
    /** Point radius by a value column, one value per feature id; a feature without one draws no point. */
    point_size_map?: FiggyPointSizeMap | null;
}

/**
 * How a map layer's labels are drawn (#699): the names, anchors and
 * priorities come from the archive's label sections. A family the page has
 * not registered (`registerFont`) draws in the default face.
 */
export interface FiggyMapLabelStyle {
    font_family: string;
    /** Logical pixels. */
    font_size: number;
    color: FiggyColor;
    /** The outline around each glyph; absent draws none. */
    halo?: FiggyColor;
    /** The outline's width in logical pixels, 0 to 8 (default 1.5). */
    halo_width?: number;
    /** A point whose label is not placed is not drawn either (default `true`). */
    hide_unplaced_points?: boolean;
    /** Dragged labels: logical pixels from their anchors, sorted by feature, one per feature. */
    offsets?: { feature: number; dx: number; dy: number }[];
}

/** One feature of a map archive: its layer index and layer-wide feature id. */
export interface FiggyMapFeatureId {
    layer: number;
    feature: number;
}

/** A map document (`MapConfig`, #699). */
export interface FiggyMapDocument {
    camera: FiggyMapCamera;
    background: FiggyColor;
    layers: FiggyMapLayerStyle[];
    selected?: FiggyMapFeatureId;
    highlight?: { color: FiggyColor; width: number };
    decorations?: FiggyDecorationLayout;
    chart_title?: FiggyBoundedTitleOptions | null;
    legend?: { font_family: string; font_size: number; text_color: FiggyColor; background: FiggyColor };
    scale_bar?: { font_family: string; font_size: number; color: FiggyColor };
    annotations?: FiggyAnnotationLayer;
    active_layer?: FiggyLayerRef;
    /** The colour bar: the map's one z scale for layers coloured by value, drawn inside the map (#1041). */
    colorbar?: FiggyColorBarOptions | null;
    /** The size legend for a layer whose points are sized by a column (#1041). */
    size_legend?: FiggySizeLegend | null;
}

/** How `linkMap` joins a map and a chart (#699). */
export interface FiggyMapLinkOptions {
    /** The side that sets the view first and when both moved: `"map"` (default) or `"chart"`. */
    owner?: "map" | "chart";
    /** The chart's plot: `"Base"` (default), `{ Overlay: n }` or `{ Subplot: i }`. */
    layer?: FiggyLayerRef;
    /** Keep map pixels square (default `true`); `false` stretches the map to the chart. */
    aspect?: boolean;
}

/** A picked or selected map feature, with what the archive's metadata says of it. */
export interface FiggyMapFeature extends FiggyMapFeatureId {
    layerName: string | null;
    attributes: Record<string, number | string | null>;
    /** From `hover` and `pick`: `true` when the point is on the feature's label text, which `dragLabel(layer, feature, dx, dy)` moves. */
    label?: boolean;
}

/** Where a map archive's bytes come from: an HTTP URL read with `Range` requests, or the host's own fetch. */
export type FiggyMapArchiveSource =
    | { url: string }
    | { fetchRange(offset: number, length: number): Promise<ArrayBuffer | Uint8Array> };

// ---- documents (the figgy-model serde types) ----------------------------

/** A chart document (`getConfig`). */
export interface FiggyConfig {
    /** The document version (#499): written on every save, optional on read. */
    version?: number;
    chart_area: FiggyChartArea;
    top_x: FiggyAxisOptions;
    bottom_x: FiggyAxisOptions;
    left_y: FiggyAxisOptions;
    right_y: FiggyAxisOptions;
    chart_title: FiggyChartTitleOptions;
    grid: FiggyGridOptions;
    legend: FiggyLegend;
    colorbar?: FiggyColorBarOptions | null;
    /** The marker size legend (#798); omitted when there is none. */
    size_legend?: FiggySizeLegend | null;
    draw_style?: FiggyDrawStyle;
    overlays?: FiggyOverlayLayer[];
    subplots?: FiggySubplot[];
    active_layer?: FiggyLayerRef;
    annotations?: FiggyAnnotationLayer;
    bar_groups?: FiggyBarGroups | null;
    line_offsets?: FiggyLineOffsets | null;
    plot_background?: FiggyColor | null;
    /** `false` draws a marker whose centre is inside the axis ranges whole past the data area's edge (#895); omitted (clipped) by default. */
    clip_markers?: boolean | null;
    background?: FiggyColor | null;
    layout_state?: FiggyLayoutState;
    snap_to_guides?: boolean | null;
    /** The chart's selection and its highlight. */
    picked_data?: FiggyDataSelectionsConfig | null;
    /** The coordinate system: at most one of these keys (rectangular without any). */
    polar?: FiggyPolarOptions;
    ternary?: FiggyTernaryOptions;
    view_3d?: FiggyView3d;
    parallel?: FiggyParallelOptions;
}

/** One series (`getSeries()[i]`). */
export interface FiggySeriesConfig {
    /** The document version (#499): written on every save, optional on read. */
    version?: number;
    series_id: string;
    source_id?: string | null;
    label?: FiggyRichText | null;
    x_column: string;
    y_column: string;
    z_column?: string | null;
    /** The segment column of a genomic x axis (#645): each row's segment index. Required on a genomic x axis, refused on any other. */
    x_segment_column?: string | null;
    /** The segment column of a genomic y axis (#645), as `x_segment_column` is for x. */
    y_segment_column?: string | null;
    /** A row set column (`registerRowSet`, #651) whose rows this series draws in the chart's selection look. */
    highlight_rows?: string | null;
    /** A row set column (`registerRowSet`, #1040) whose rows the markers draw, in its order: later rows lie on top. Markers-only xy or ternary series in the Precise style. */
    draw_order?: string | null;
    /** Draw the series this many logical pixels beside its data, [x right, y down] (#903). Xy series on a rectangular panel only; omitted at [0, 0]. */
    pixel_offset?: [number, number];
    render_type: FiggyDataRenderType;
}

export interface FiggyAnnotation {
    id?: string;
    visible?: boolean;
    kind: FiggyAnnotationKind;
}

export interface FiggyRichText {
    segments: FiggyRichSegment[];
    color: FiggyColor;
    font_size: number;
    font: string;
    align?: FiggyTextAlign;
    /** Least baseline-to-baseline distance between lines, in font sizes (0.8..4, #825). */
    line_height_em?: number | null;
}

export type FiggyLayerRef =
    | "Base"
    | { Overlay: number }
    | "Annotations"
    | { Subplot: number }
    | { SubplotOverlay: [number, number] };

export interface FiggyDataSelectionsConfig {
    visible: boolean;
    refs: FiggyPickedDataRef[];
    highlight_color: FiggyColor;
    outline_width_px: number;
    point_radius_extra_px: number;
    contour_width_extra_px: number;
    /** How a series draws the rows its `highlight_rows` names (#1040): ringed (the default, omitted), or drawn again in their own style over the rest of the series faded to `opacity` in [0, 1]. */
    rows_look?: FiggyRowsLook;
}

export type FiggyRowsLook =
    | { kind: "ring" }
    | { kind: "dim"; opacity: number };

export interface FiggyRadialChart {
    decorations?: FiggyDecorationLayout;
    chart_title?: FiggyBoundedTitleOptions | null;
    active_layer?: FiggyLayerRef;
    annotations?: FiggyAnnotationLayer;
    slices: FiggyRadialSlice[];
    kind: FiggyRadialKind;
    start_angle_degrees: number;
    split?: FiggyRadialSplit | null;
    style: FiggyRadialStyle;
    labels: FiggyRadialLabels;
    label_format?: FiggyRadialLabelFormat;
    label_decimals?: number;
    value_suffix?: string;
    interaction?: FiggyRadialInteraction;
    font_family: string;
    font_size: number;
    label_color: FiggyColor;
    background: FiggyColor;
    inner_label_fallback?: FiggyInnerLabelFallback;
    /** The chart's legend (#825); its offsets stay 0, its position is in `decorations`. */
    legend?: FiggyLegend | null;
}

export interface FiggyRadialTarget {
    group: number;
    index: number;
}

/** `radialLayout`: where a radial chart is drawn (#832), in physical canvas pixels. */
export interface FiggyRadialLayout {
    center: [number, number];
    inner_radius: number;
    outer_radius: number;
    /** Each drawn slice label, its leader line included. */
    labels: { group: number; index: number; rect: FiggyRectTuple }[];
}

export interface FiggyTheme {
    kind: FiggyChartKind;
    chrome: FiggyChromeTheme;
    series: FiggySeriesTheme;
}

export interface FiggyCategoricalChart {
    decorations?: FiggyDecorationLayout;
    title: string;
    chart_title?: FiggyBoundedTitleOptions | null;
    active_layer?: FiggyLayerRef;
    annotations?: FiggyAnnotationLayer;
    categories: FiggyCategory[];
    series: FiggyBarSeries[];
    mode: FiggyCategoryBarMode;
    direction: FiggyCategoryBarDirection;
    style: FiggyCategoryBarStyle;
    overrides: FiggyCategoryBarOverride[];
    hovered?: FiggyCategoryBarTarget | null;
    selected?: FiggyCategoryBarTarget | null;
    labels: FiggyCategoryBarLabels;
    label_format: FiggyCategoryBarLabelFormat;
    label_decimals: number;
    value_suffix: string;
    value_title: string;
    category_title: string;
    grid: boolean;
    legend: boolean;
    group_width: number;
    bar_gap: number;
    font_family: string;
    font_size: number;
    text_sizes?: FiggyDocumentTextSizes | null;
    text_color: FiggyColor;
    background: FiggyColor;
}

export interface FiggyBoxPlotChart {
    decorations?: FiggyDecorationLayout;
    title: string;
    chart_title?: FiggyBoundedTitleOptions | null;
    active_layer?: FiggyLayerRef;
    annotations?: FiggyAnnotationLayer;
    categories: FiggyCategory[];
    series: FiggyBoxPlotSeries[];
    direction: FiggyBoxPlotDirection;
    style: FiggyBoxPlotStyle;
    overrides: FiggyBoxPlotOverride[];
    hovered?: FiggyBoxPlotTarget | null;
    selected?: FiggyBoxPlotTarget | null;
    labels: FiggyBoxPlotLabels;
    label_decimals: number;
    value_suffix: string;
    value_title: string;
    category_title: string;
    value_range?: [number, number] | null;
    grid: boolean;
    legend: boolean;
    group_width: number;
    box_gap: number;
    font_family: string;
    font_size: number;
    text_sizes?: FiggyDocumentTextSizes | null;
    text_color: FiggyColor;
    background: FiggyColor;
}

export interface FiggyRadarChart {
    decorations?: FiggyDecorationLayout;
    title: string;
    chart_title?: FiggyBoundedTitleOptions | null;
    active_layer?: FiggyLayerRef;
    annotations?: FiggyAnnotationLayer;
    categories: FiggyCategory[];
    series: FiggyRadarSeries[];
    style: FiggyRadarStyle;
    hovered?: FiggyRadarTarget | null;
    selected?: FiggyRadarTarget | null;
    labels: FiggyRadarLabels;
    label_decimals: number;
    value_suffix: string;
    value_range?: [number, number] | null;
    ring_spacing?: number | null;
    grid: boolean;
    legend: boolean;
    font_family: string;
    font_size: number;
    text_sizes?: FiggyDocumentTextSizes | null;
    text_color: FiggyColor;
    background: FiggyColor;
}

export interface FiggyConversionNote {
    path: string;
    kind: FiggyConversionNoteKind;
    reason: string;
}

export interface FiggyConvertedColumn {
    series_id?: string | null;
    role: FiggyConvertedColumnRole;
    column: string;
}

export interface FiggyAxisOptions {
    scale: FiggyAxisScale;
    min: number;
    max: number;
    major_spacing: number;
    minor_count: number;
    inverted: boolean;
    label_style: FiggyLabelStyle;
    tick: FiggyTickVisibility;
    title_option: FiggyAxisTitleOptions;
    out_margin: number;
    line_offset: number;
    line_visible: boolean;
    line_color: FiggyColor;
    line_width: number;
    line_style: FiggyLineStylePreset;
    major_tick_length: number;
    minor_tick_length: number;
    categories?: FiggyCategory[] | null;
    category_window?: [number, number] | null;
    category_groups?: FiggyCategoryGroups | null;
    cross_at?: number | null;
    log_ticks?: FiggyLogTickPolicy;
    /** The base of a logarithmic axis' ticks and power labels (#820). */
    log_base?: FiggyLogBase;
    breaks?: FiggyAxisBreaks | null;
    unit?: FiggyAxisUnit | null;
    category_bands?: FiggyCategoryBands | null;
    /** Ticks at chosen values (#772); omitted when empty. */
    extra_ticks?: FiggyExtraTick[];
    /** Where the ticks stand when `cross_at` moves the line (#797); omitted at "Edge". */
    tick_place?: "Edge" | "Line";
    /** Where the tick labels stand when `cross_at` moves the line (#797); omitted at "Edge". */
    label_place?: "Edge" | "Line";
    /** Where the title stands when `cross_at` moves the line (#797); omitted at "Edge". */
    title_place?: "Edge" | "End";
    /** The label at the other axis' moved line, with `label_place: "Line"` (#797); omitted at "Omit". */
    crossing_label?: "Omit" | "Keep";
    /** A genomic coordinate axis (#645): named segments laid end to end. Series on it name a segment column (`x_segment_column` / `y_segment_column`). */
    genomic?: FiggyGenomicAxis | null;
}

/** A genomic coordinate axis (#645): every segment the data may name, by index, and how they are drawn. */
export interface FiggyGenomicAxis {
    /** Name and length in base pairs (finite, positive) of every segment. */
    segments: { name: string; length: number }[];
    /** The drawing order as segment indices, each at most once; a segment left out is hidden. Omitted: table order. */
    order?: number[] | null;
    /** The space after each drawn segment, a fraction of the drawn length in 0..1. Omitted at 0. */
    gap_fraction?: number;
    /** Stacked rows (#668), drawn at y = r; replaces `order`. */
    rows?: { name: string; segments: number[] }[] | null;
    /** A compressed display (#670): kept intervals at full scale, the spans between them narrowed. */
    compress?: { keep: { segment: number; start: number; end: number }[]; squeezed_fraction: number } | null;
    /** "Shared" (default, omitted): a base pair is as wide in every row. "Fill": each row stretched to the widest. */
    row_scale?: "Shared" | "Fill";
}

export interface FiggyColor {
    r: number;
    g: number;
    b: number;
    a: number;
}

export interface FiggyRect {
    x: number;
    y: number;
    width: number;
    height: number;
}

export interface FiggyBoundedTitleOptions {
    visible: boolean;
    text: FiggyRichText;
}

export interface FiggyAnnotationLayer {
    visible: boolean;
    items?: FiggyAnnotation[];
}

export interface FiggyBarGroups {
    mode: FiggyCategoryBarMode;
    direction: FiggyCategoryBarDirection;
    group_width: number;
    bar_gap: number;
    /** Overlays count their bars into the base layer's slots (#770). Omitted while `false`. */
    across_layers?: boolean;
    /** The order of a stack's bars in each category (#671): `"Ascending"` stacks them by size, smallest first. Omitted while `"Series"`. */
    stack_order?: "Series" | "Ascending";
    /** The value bars start from (#826); 0 when omitted. */
    baseline?: number;
    /** The gap as a share of a bar's slot, 0..1 (#826); replaces `bar_gap`. */
    bar_gap_fraction?: number;
}

export type FiggyChartArea = FiggyRect;

export interface FiggyChartTitleOptions {
    text: FiggyRichText;
    visible: boolean;
    offset_x: number;
    offset_y: number;
    top_margin: number;
}

export interface FiggyColorBarOptions {
    visible: boolean;
    side: FiggySide;
    thickness_px: number;
    gap_px: number;
    length_frac: number;
    align: FiggyBarAlign;
    offset_x: number;
    offset_y: number;
    colormap: FiggyColorMap;
    nan_color: FiggyColor;
    border_color: FiggyColor;
    border_width: number;
    axis: FiggyAxisOptions;
}

export type FiggyDrawStyle =
    | { mode: "precise" }
    | { mode: "sketch" } & FiggySketchOptions
    | { mode: "milkyway" } & FiggyMilkywayOptions
    | { mode: "constellation" } & FiggyConstellationOptions;

export interface FiggyGridOptions {
    show_major_x: boolean;
    major_x_color: FiggyColor;
    major_x_width: number;
    major_x_style: FiggyLineStylePreset;
    show_major_y: boolean;
    major_y_color: FiggyColor;
    major_y_width: number;
    major_y_style: FiggyLineStylePreset;
    show_minor_x: boolean;
    minor_x_color: FiggyColor;
    minor_x_width: number;
    minor_x_style: FiggyLineStylePreset;
    show_minor_y: boolean;
    minor_y_color: FiggyColor;
    minor_y_width: number;
    minor_y_style: FiggyLineStylePreset;
}

export type FiggyLayoutState =
    | "fixed"
    | "fitted";

export interface FiggyLegend {
    visible: boolean;
    content: FiggyRichText;
    corner: FiggyLegendCorner;
    offset_x: number;
    offset_y: number;
    padding: number;
    bg_color: FiggyColor;
    border_color: FiggyColor;
}

/**
 * The marker size legend (#798): sample markers drawn with the radius series
 * `series_id`'s `point_size_map` gives their values. Hit test ids
 * `size_legend` and `size_legend_title`.
 */
export interface FiggySizeLegend {
    series_id: string;
    visible?: boolean;
    title?: FiggyRichText;
    /** The values drawn; omitted: `count` round values inside the map's domain. */
    values?: number[] | null;
    /** 2 to 5 (default 3). */
    count?: number;
    direction?: "Vertical" | "Horizontal";
    corner?: FiggyLegendCorner;
    offset_x?: number;
    offset_y?: number;
    title_offset_x?: number;
    title_offset_y?: number;
    padding?: number;
    bg_color?: FiggyColor;
    border_color?: FiggyColor;
    /** Omitted: the series' point colour. */
    color?: FiggyColor | null;
    label_style?: FiggyLabelStyle;
}

export interface FiggyLineOffsets {
    series: string[];
    step_y: number;
    step_x?: number;
}

export interface FiggyOverlayLayer {
    y_axis: FiggyAxisOptions;
    link_x?: boolean;
    x_axis?: FiggyAxisOptions;
    link_y?: boolean;
    series?: string[];
    legend?: FiggyLegend | null;
}

export interface FiggySubplot {
    config: FiggyConfig;
    series?: string[];
    link_x?: FiggyCellRef | null;
    link_y?: FiggyCellRef | null;
    marker?: FiggyInsetMarker | null;
    text_scale?: FiggySubplotTextScale;
    anchor?: FiggyInsetAnchor | null;
    /** A track docked to a side of another panel's plot (#647). */
    dock?: FiggyTrackDock | null;
}

/** Where a docked track sits (#647): `gap` and `thickness` in logical pixels. `"Outer"` and `"Inner"` dock a ring round a polar parent's ring or inside its hole (#666). */
export interface FiggyTrackDock {
    parent: FiggyCellRef;
    side: "Left" | "Right" | "Top" | "Bottom" | "Outer" | "Inner";
    gap?: number;
    thickness: number;
}

export type FiggyDataRenderType =
    | { Scatter: { scatter: FiggyDataScatterStyleConfig; stem?: FiggyStem | null; } }
    | { Line: { line: FiggyDataLineStyleConfig; } }
    | { ScatterLine: { scatter: FiggyDataScatterStyleConfig; line: FiggyDataLineStyleConfig; stem?: FiggyStem | null; } }
    | { ScatterErrorbarX: { scatter: FiggyDataScatterStyleConfig; err_x: FiggyErrorRef; err_style: FiggyDataErrorBarStyleConfig; stem?: FiggyStem | null; } }
    | { ScatterErrorbarY: { scatter: FiggyDataScatterStyleConfig; err_y: FiggyErrorRef; err_style: FiggyDataErrorBarStyleConfig; stem?: FiggyStem | null; } }
    | { ScatterErrorbarXY: { scatter: FiggyDataScatterStyleConfig; err_x: FiggyErrorRef; err_y: FiggyErrorRef; err_style: FiggyDataErrorBarStyleConfig; stem?: FiggyStem | null; } }
    | { LineScatterErrorbarX: { scatter: FiggyDataScatterStyleConfig; line: FiggyDataLineStyleConfig; err_x: FiggyErrorRef; err_style: FiggyDataErrorBarStyleConfig; stem?: FiggyStem | null; } }
    | { LineScatterErrorbarY: { scatter: FiggyDataScatterStyleConfig; line: FiggyDataLineStyleConfig; err_y: FiggyErrorRef; err_style: FiggyDataErrorBarStyleConfig; stem?: FiggyStem | null; } }
    | { LineScatterErrorbarXY: { scatter: FiggyDataScatterStyleConfig; line: FiggyDataLineStyleConfig; err_x: FiggyErrorRef; err_y: FiggyErrorRef; err_style: FiggyDataErrorBarStyleConfig; stem?: FiggyStem | null; } }
    | { Histogram: FiggyHistogramSeries }
    | { Heatmap: { matrix: FiggyMatrixRef; fill: FiggyFieldFillConfig; surface?: FiggySurfaceStyle | null; projection?: FiggyFieldProjection; } }
    | { RgbImage: FiggyRgbImageSeries }
    | { ChannelImage: FiggyChannelImageSeries }
    | { Contour: { matrix: FiggyMatrixRef; contour: FiggyContourConfig; } }
    | { HeatmapContour: { matrix: FiggyMatrixRef; fill: FiggyFieldFillConfig; contour: FiggyContourConfig; surface?: FiggySurfaceStyle | null; } }
    | { Vector: FiggyVectorSeries }
    | { CategoryBars: FiggyCategoryBarSeries }
    | { BoxPlot: FiggyBoxSeries }
    | { RangeBars: FiggyRangeBarSeries }
    | { RangeLinks: FiggyRangeLinkSeries }
    | { Ribbon: FiggyRibbonSeries }
    | { Tree: FiggyTreeSeries }
    | { TileMatrix: FiggyTileMatrixSeries }
    | { Radar: FiggyRadarPolygonSeries }
    | { Ternary: FiggyTernarySeries }
    | { Streamlines: FiggyStreamlineSeries }
    | { Parallel: FiggyParallelSeries }
    | { EnergyLevels: FiggyEnergyLevelSeries }
    | { TriMesh: FiggyTriMeshSeries }
    | { Feynman: FiggyFeynmanSeries }
    | { MonotonicLine: FiggyMonotonicLineSeries }
    | { Molecule: FiggyMoleculeSeries }
    | { Cartoon: FiggyCartoonSeries }
    | { Polygons: FiggyPolygonSeries }
    | { Fish: FiggyFishSeries }
    | { Edges: FiggyEdgeSeries };

export type FiggyAnnotationKind =
    | { ReferenceLine: { axis: FiggyAnnotationAxis; value: number; style: FiggyAnnotationLineStyle; label?: FiggyRichText | null; below?: boolean; } }
    | { Span: { axis: FiggyAnnotationAxis; from: number; to: number; fill: FiggyColor; } }
    | { Text: { anchor: FiggyAnchor; text: FiggyRichText; box_style?: FiggyBoxStyle | null; align?: FiggyNoteAlign; angle_degrees?: number | null; } }
    | { Arrow: { from: FiggyAnchor; to: FiggyAnchor; style: FiggyArrowStyle; text?: FiggyRichText | null; } }
    | { Rect: { from: FiggyAnchor; to: FiggyAnchor; style?: FiggyShapeStyle; } }
    | { Ellipse: { from: FiggyAnchor; to: FiggyAnchor; style?: FiggyShapeStyle; } }
    | { Polygon: { vertices: FiggyAnchor[]; style?: FiggyShapeStyle; } }
    /** A picture between two anchors (#830): `image` is a PNG file as a base64 string; `area` clips it as a shape's (default `"Plot"`), `below` draws it under the data (#925). */
    | { Image: { from: FiggyAnchor; to: FiggyAnchor; image: string; area?: FiggyShapeArea; below?: boolean; } }
    | { Table: FiggyTableAnnotation };

/** A table of text cells beside the plot whose cells follow one axis (#655, #676). */
export interface FiggyTableAnnotation {
    axis: FiggyAnnotationAxis;
    /** `"Bottom"` or `"Top"` for an `X` table, `"Left"` or `"Right"` for a `Y` table. */
    side: "Bottom" | "Top" | "Left" | "Right";
    /** Logical pixels between the plot edge and the table, 0..4096. */
    offset: number;
    /** The axis values the cells sit at. */
    positions: number[];
    /** Rows (`X`) or columns (`Y`): one cell per position each. */
    lines: { label?: string; cells: string[] }[];
    title?: FiggyRichText;
    style: { font?: string; font_size: number; color: FiggyColor; line_gap: number };
}

export interface FiggyRichSegment {
    text: string;
    bold: boolean;
    italic: boolean;
    underline: boolean;
    superscript: boolean;
    subscript: boolean;
    greek: boolean;
    math?: boolean;
    color?: FiggyColor | null;
    font_size?: number | null;
    field_em?: number | null;
    rule?: boolean;
    rule_dash?: number[] | null;
    rule_thickness_em?: number | null;
    rule_band?: FiggyColor | null;
    math_node?: FiggyMathNode | null;
    math_parent?: FiggyMathSlot | null;
    series_id?: string | null;
    swatch_pattern?: FiggyFillPattern | null;
    /** Outline of a legend mark, its width in em of the segment's font size (#825): inside the square of a swatch, a ring around any other glyph (#921). */
    swatch_outline?: FiggySwatchOutline | null;
    /** The inside of an open marker glyph, drawn under it (#921). */
    swatch_ground?: FiggyColor | null;
    /** A swatch drawn this many em wide instead of square, 0.1 to 8 (#924). */
    swatch_width_em?: number | null;
    /** A swatch drawn this many em high, centred on the capitals, 0.1 to 4 (#1054). */
    swatch_height_em?: number | null;
}

export interface FiggySwatchOutline {
    color: FiggyColor;
    width_em: number;
}

export type FiggyTextAlign =
    | "Left"
    | "Center"
    | "Right";

export type FiggyPickedDataRef =
    | { kind: "point" } & { source_id?: string | null; series_id: string; point_index: number; }
    | { kind: "histogram_bin" } & { source_id?: string | null; series_id: string; bin_index: number; half?: FiggyViolinSide | null; }
    | { kind: "matrix_cell" } & { source_id?: string | null; series_id: string; x_index: number; y_index: number; }
    | { kind: "contour_level" } & { source_id?: string | null; series_id: string; level_index: number; x_index: number; y_index: number; }
    | { kind: "value_label" } & { source_id?: string | null; series_id: string; category_index: number; part?: FiggyLabelPart | null; }
    | { kind: "mesh_triangle" } & { source_id?: string | null; series_id: string; triangle_index: number; }
    | { kind: "molecule_bond" } & { source_id?: string | null; series_id: string; bond_index: number; }
    | { kind: "polygon" } & { source_id?: string | null; series_id: string; polygon_index: number; }
    | { kind: "edge" } & { source_id?: string | null; series_id: string; edge_index: number; }
    | { kind: "feynman_vertex" } & { source_id?: string | null; series_id: string; vertex_index: number; }
    | { kind: "feynman_propagator" } & { source_id?: string | null; series_id: string; propagator_index: number; }
    | { kind: "feynman_label" } & { source_id?: string | null; series_id: string; part: FiggyFeynmanLabelPart; index: number; };

export interface FiggyDecorationLayout {
    data_area?: FiggyRectF | null;
    offsets: FiggyDecorationOffset[];
    selected?: FiggyDecorationId | null;
}

export type FiggyInnerLabelFallback =
    | "Hide"
    | "Outside";

export interface FiggyRadialInteraction {
    hovered?: FiggyRadialTarget | null;
    selected?: FiggyRadialTarget | null;
    hover_progress: number;
}

export type FiggyRadialKind =
    | "Pie"
    | { Donut: { inner_radius: number; } };

export type FiggyRadialLabelFormat =
    | "Name"
    | "Value"
    | "Percent"
    | "NamePercent"
    | "NameValue"
    | "ValuePercent"
    | "NameValuePercent";

export type FiggyRadialLabels =
    | "None"
    | "Inside"
    | "Outside";

export interface FiggyRadialSlice {
    label: string;
    value: number;
    color: FiggyColor;
    explode: number;
    style?: FiggyRadialStyle | null;
    labels?: FiggyRadialLabels | null;
    label_format?: FiggyRadialLabelFormat | null;
    label_color?: FiggyColor | null;
    text?: string | null;
    text_generated?: boolean;
    children?: FiggyRadialSlice[];
    /** `false` hides the slice and keeps its place empty (#832); omitted while `true`. */
    visible?: boolean;
}

export interface FiggyRadialSplit {
    slice_index: number;
    children: FiggyRadialSlice[];
    kind: FiggyRadialKind;
}

export interface FiggyRadialStyle {
    material: FiggyMaterial;
    tilt_degrees: number;
    depth: number;
    bevel: number;
    gap_degrees: number;
    roughness: number;
    texture_strength: number;
    texture_scale: number;
    light: [number, number, number];
    shadow: boolean;
    inner_corner: number;
    outer_corner: number;
    outline: FiggyRadialOutline;
    hover_lift: number;
    hover_brightness: number;
    gloss: number;
    texture_angle_degrees: number;
    pattern?: FiggyFillPattern | null;
}

export type FiggyChartKind =
    | "line"
    | "scatter"
    | "error-bars"
    | "histogram"
    | "category-bars"
    | "distribution"
    | "range-bars"
    | "stem"
    | "field"
    | "vector-field"
    | "surface-3d"
    | "tri-mesh"
    | "polar"
    | "radar"
    | "parallel"
    | "ternary"
    | "probability"
    | "energy-levels"
    | "feynman";

export interface FiggyChromeTheme {
    background?: FiggyColor | null;
    plot_background?: FiggyColor | null;
    draw_style: FiggyDrawStyle;
    axis_preset: FiggyAxisPreset;
    ticks: boolean;
    ink: FiggyColor;
    frame_ink: FiggyColor;
    label_ink: FiggyColor;
    legend_ink?: FiggyColor | null;
    axis_width: number;
    major_tick_length: number;
    minor_tick_length: number;
    /** The family of every chrome text; empty is the default face. */
    font: string;
    /** One family per text role (#527), replacing `font` for the roles it names. */
    typeface?: FiggyTypeface | null;
    title_size: number;
    axis_title_size: number;
    tick_label_size: number;
    legend_size: number;
    grid: FiggyGridTheme;
    legend_fill: FiggyColor;
    legend_border: FiggyColor;
    legend_padding: number;
    colorbar: FiggyColorBarTheme;
    highlight: FiggyHighlightTheme;
}

/**
 * The font families a theme gives each role of its chrome texts (#527), as
 * `FiggyRichText.font` names them; an omitted or empty role is the default
 * face, and a family the renderer cannot resolve falls back like any
 * unknown family.
 */
export interface FiggyTypeface {
    /** The chart title and every subplot's title. */
    title?: string;
    /** The headings inside a chart: an energy-level chart's term columns and group headers. */
    heading?: string;
    /** Axis titles, the colourbar's title and the legend entries. */
    text?: string;
    /** Axis and colourbar tick labels. */
    tick_labels?: string;
}

export interface FiggySeriesTheme {
    palette: FiggyColor[];
    lines: FiggyLineTheme;
    bars: FiggyBarTheme;
    boxes: FiggyBoxTheme;
    fields: FiggyFieldTheme;
    vectors: FiggyVectorTheme;
    radar: FiggyRadarTheme;
    range_bars: FiggyRangeBarTheme;
    ternary: FiggyTernaryTheme;
    parallel: FiggyParallelTheme;
    surfaces: FiggySurfaceTheme;
    energy_levels: FiggyEnergyLevelTheme;
    feynman: FiggyFeynmanTheme;
}

export interface FiggyBarSeries {
    id: string;
    label: string;
    values: (number | null)[];
    color: FiggyColor;
    style?: FiggyCategoryBarStyle | null;
}

export interface FiggyCategory {
    id: string;
    label: string;
    rich_label?: FiggyRichText | null;
    label_offset?: [number, number];
}

export type FiggyCategoryBarDirection =
    | "Vertical"
    | "Horizontal";

export type FiggyCategoryBarLabelFormat =
    | "Value"
    | "Percent"
    | "ValuePercent"
    | "CategoryValue";

export type FiggyCategoryBarLabels =
    | "None"
    | "Inside"
    | "Outside"
    | "Auto"
    | "InsideOrBeside";

export type FiggyCategoryBarMode =
    | "Grouped"
    | "Stacked"
    | "PercentStacked"
    | "Superimposed";

export interface FiggyCategoryBarOverride {
    target: FiggyCategoryBarTarget;
    color?: FiggyColor | null;
    style?: FiggyCategoryBarStyle | null;
    labels?: FiggyCategoryBarLabels | null;
    label_format?: FiggyCategoryBarLabelFormat | null;
}

export interface FiggyCategoryBarStyle {
    material: FiggyMaterial;
    corner_radius: number;
    outline: boolean;
    outline_width: number;
    outline_color: FiggyColor;
    texture_strength: number;
    texture_scale: number;
    gloss: number;
    emphasis_brightness: number;
    pattern?: FiggyFillPattern | null;
}

export interface FiggyCategoryBarTarget {
    category_id: string;
    series_id: string;
}

export interface FiggyDocumentTextSizes {
    title: number;
    axis_title: number;
    tick_label: number;
    legend: number;
}

export type FiggyBoxPlotDirection =
    | "Vertical"
    | "Horizontal";

export type FiggyBoxPlotLabels =
    | "None"
    | "Median"
    | "MedianAndCount";

export interface FiggyBoxPlotOverride {
    target: FiggyBoxPlotTarget;
    color?: FiggyColor | null;
    style?: FiggyBoxPlotStyle | null;
    labels?: FiggyBoxPlotLabels | null;
    /** This category's violin, both halves (#796): outline and fill. */
    violin?: FiggyViolinStyle | null;
    /** On a numeric position axis, the box's row; `target.category_id` is then empty (#900). */
    row?: number | null;
}

export interface FiggyBoxPlotSeries {
    id: string;
    label: string;
    values: (FiggyBoxSummary | null)[];
    color: FiggyColor;
    style?: FiggyBoxPlotStyle | null;
}

export interface FiggyBoxPlotStyle {
    material: FiggyMaterial;
    corner_radius: number;
    outline: boolean;
    outline_width: number;
    outline_color: FiggyColor;
    median_width: number;
    median_color: FiggyColor;
    /** The median line's dash pattern (#901); omitted while `"Solid"`. */
    median_line_style?: FiggyLineStylePreset;
    whisker_width: number;
    whisker_color: FiggyColor;
    caps: boolean;
    cap_ratio: number;
    notched: boolean;
    notch_depth: number;
    show_mean: boolean;
    mean_size: number;
    mean_color: FiggyColor;
    show_outliers: boolean;
    outlier_size: number;
    outlier_color: FiggyColor;
    outlier_shape: FiggyBoxOutlierShape;
    outlier_filled: boolean;
    texture_strength: number;
    texture_scale: number;
    gloss: number;
    emphasis_brightness: number;
    pattern?: FiggyFillPattern | null;
}

export interface FiggyBoxPlotTarget {
    category_id: string;
    series_id: string;
}

export type FiggyRadarLabels =
    | "None"
    | "Values"
    | "Emphasized";

export interface FiggyRadarSeries {
    id: string;
    label: string;
    values: number[];
    color: FiggyColor;
    style?: FiggyRadarSeriesStyle | null;
}

export interface FiggyRadarStyle {
    start_angle_degrees: number;
    clockwise: boolean;
    grid_shape: FiggyRadarGridShape;
    spoke_color: FiggyColor;
    ring_color: FiggyColor;
    line_width_px: number;
    fill_opacity: number;
    marker: FiggyRadarMarker;
    marker_size_px: number;
    emphasis_brightness: number;
}

export interface FiggyRadarTarget {
    series_id: string;
    category_id?: string | null;
}

export type FiggyConversionNoteKind =
    | "dropped"
    | "changed";

export type FiggyConvertedColumnRole =
    | "positions"
    | "values"
    | "box_record"
    | "box_outliers";

export interface FiggyAxisBreaks {
    ranges: FiggyAxisBreak[];
    style: FiggyAxisBreakStyle;
    gap_px: number;
    mark: FiggyBreakMark;
    frame_each_panel: boolean;
    sizing?: FiggyPieceSizing;
}

export type FiggyAxisScale =
    | "Linear"
    | "Logarithmic"
    | "WebMercator"
    | { Probability: FiggyProbabilityScale };

export interface FiggyAxisTitleOptions {
    text: FiggyRichText;
    visible: boolean;
    offset_x: number;
    offset_y: number;
    /** Clockwise degrees, -90..=90 (#819); omitted keeps the side's angle. */
    angle_degrees?: number | null;
}

export interface FiggyAxisUnit {
    scale: number;
    offset: number;
}

export interface FiggyCategoryBands {
    fill: FiggyColor;
    every: FiggyCategoryBandEvery;
}

export interface FiggyCategoryGroups {
    groups: FiggyCategoryGroup[];
    offset?: [number, number];
}

export interface FiggyLabelStyle {
    visible: boolean;
    color: FiggyColor;
    font_size: number;
    label_visible: boolean;
    label_font: string;
    label_offset_x: number;
    label_offset_y: number;
    format: FiggyLabelFormat;
    significant_digits: number;
    clearance?: FiggyLabelClearanceMode;
    /** Clockwise degrees, -90..=90 (#819); omitted keeps the labels level. */
    angle_degrees?: number | null;
}

export type FiggyLineStylePreset =
    | "Solid"
    | "Dash"
    | "Dot"
    | "DashDot"
    | "DashDotDot"
    | "ShortDash"
    | "ShortDot"
    | "ShortDashDot"
    | "LongDash"
    | "LongDashDot"
    | "LongDashDotDot";

export type FiggyLogTickPolicy =
    | "Decades"
    | "Adaptive";

export type FiggyTickVisibility =
    | "None"
    | "Outside"
    | "Inside"
    | "Both";

export type FiggyBarAlign =
    | "Start"
    | "Center"
    | "End";

export type FiggyColorMap =
    | "Viridis"
    | "Magma"
    | "Turbo"
    | "GrayScale"
    | "RdBu"
    | { Custom: { stops: FiggyColor[]; } };

export type FiggySide =
    | "Top"
    | "Bottom"
    | "Left"
    | "Right";

export interface FiggyParallelOptions {
    axes: FiggyParallelAxis[];
    names_on_top?: boolean;
    label_backdrop?: FiggyColor | null;
}

export interface FiggyPolarOptions {
    zero_angle_degrees: number;
    clockwise: boolean;
    angle_unit: FiggyAngleUnit;
    sector?: [number, number] | null;
    inner_radius_fraction: number;
    interpolation: FiggyPolarInterpolation;
    radial_label_angle_degrees?: number | null;
    grid_shape?: FiggyGridShape | null;
    hide_first_radius_label?: boolean;
    radius_labels_skipped?: number | null;
}

export interface FiggyTernaryOptions {

}

export interface FiggyView3d {
    azimuth_degrees: number;
    elevation_degrees: number;
    distance: number;
    projection: FiggyProjection3d;
    box_aspect?: [number, number, number] | null;
    depth_cue?: FiggyDepthCue | null;
    outline?: FiggyOutline3d | null;
    ambient_occlusion?: FiggyAmbientOcclusion | null;
}

/**
 * The depth cue of a 3D panel (#564): far parts fade towards `color` (the
 * plot's background when absent). The near and far ends are the box's.
 * `start` and `strength` are in `0..=1`.
 */
export interface FiggyDepthCue {
    start?: number;
    strength?: number;
    color?: FiggyColor | null;
}

/**
 * The outline of a 3D panel (#564): a line along silhouettes and depth
 * discontinuities, `width` logical pixels in `0.25..=8`.
 */
export interface FiggyOutline3d {
    width?: number;
    color?: FiggyColor;
}

/**
 * The ambient occlusion of a 3D panel (#564), from its depth: `radius`
 * logical pixels in `1..=64`, `strength` in `0..=1`.
 */
export interface FiggyAmbientOcclusion {
    radius?: number;
    strength?: number;
}

export interface FiggyConstellationOptions {
    star_opacity: number;
    line_opacity: number;
}

export interface FiggyMilkywayOptions {
    star_density: number;
    ribbon_width_px: number;
    ribbon_intensity: number;
    star_scale: number;
    star_brightness: number;
    spread_px: number;
    structure_scale: number;
    faint_bias: number;
    glow: number;
    nebula: number;
    dust: number;
    planet_rim: number;
    seed: number;
}

export interface FiggySketchOptions {
    amplitude_px: number;
    wavelength_px: number;
    seed: number;
}

export type FiggyLegendCorner =
    | "TopLeft"
    | "TopRight"
    | "BottomLeft"
    | "BottomRight";

export type FiggyCellRef =
    | "Parent"
    | { Subplot: number };

export interface FiggyInsetAnchor {
    parent: FiggyCellRef;
    frame: [[number, number], [number, number]];
}

export interface FiggyInsetMarker {
    window?: [[number, number], [number, number]] | null;
    line: FiggyAnnotationLineStyle;
    connectors: boolean;
}

export type FiggySubplotTextScale =
    | "Auto"
    | "Fixed";

export interface FiggyBoxSeries {
    color: FiggyColor;
    style?: FiggyBoxPlotStyle;
    labels?: FiggyBoxPlotSeriesLabels;
    outliers?: string | null;
    overrides?: FiggyBoxPlotOverride[] | null;
    violin?: FiggyViolin | null;
    points?: FiggyBoxPoints | null;
    /** The slot of one box on a linear numeric position axis, in data units (#900). */
    slot_width?: number | null;
    /** The slot of one box on a logarithmic position axis, in decades (#900). */
    slot_decades?: number | null;
}

export interface FiggyCategoryBarSeries {
    color: FiggyColor;
    style?: FiggyCategoryBarStyle;
    labels?: FiggyCategoryBarSeriesLabels;
    label_format?: FiggyCategoryBarLabelFormat;
    overrides?: FiggyCategoryBarOverride[] | null;
    /** A letter each bar draws, stretched to the bar (#671, a sequence logo). Omitted while unset. */
    letter?: string | null;
    /** Error bars at the middle of each bar's value end (#902). Omitted while unset. */
    errors?: FiggyBarErrors | null;
}

/** Error columns and their look on category or range bars (#902). */
export interface FiggyBarErrors {
    values: FiggyErrorRef;
    style: FiggyDataErrorBarStyleConfig;
}

export interface FiggyContourConfig {
    levels: number[];
    line: FiggyDataLineStyleConfig;
    per_level_color?: FiggyColor[] | null;
    labels?: FiggyContourLabelConfig | null;
}

export interface FiggyDataErrorBarStyleConfig {
    error_bar_color: FiggyColor;
    error_bar_width: number;
    error_bar_cap_size: number;
    cap_width: number;
    error_bar_style_table?: FiggyDataErrorBarPointStyleConfig[] | null;
    error_bar_style_index_column?: string | null;
    error_bar_style_overrides?: FiggyDataErrorBarPointStyleOverride[] | null;
}

export interface FiggyDataLineStyleConfig {
    line_style: FiggyLineStylePreset;
    line_color: FiggyColor;
    line_width: number;
    fill?: FiggyLineFill | null;
    fill_color?: FiggyColor | null;
    /** A pattern drawn over the fill under the line (#901); omitted while unset. */
    fill_pattern?: FiggyFillPattern | null;
    interpolation?: FiggyLineInterpolation;
}

export interface FiggyDataScatterStyleConfig {
    point_color: FiggyColor;
    point_shape: FiggyScatterShape;
    point_size: number;
    point_style_table?: FiggyDataScatterPointStyleConfig[] | null;
    point_style_index_column?: string | null;
    point_style_overrides?: FiggyDataScatterPointStyleOverride[] | null;
    point_color_map?: FiggyPointColorMap | null;
    point_size_map?: FiggyPointSizeMap | null;
    /** The outline's colour (#821); the point colour when omitted. A
     * filled shape is outlined only when this or `outline_width` is set. */
    outline_color?: FiggyColor | null;
    /** The stroke width in logical px (#821, #822); 1.5 when omitted,
     * scaled by the display and export scale like `point_size`. */
    outline_width?: number | null;
    /** The inside of an open closed shape, under its stroke (#821). */
    ground?: FiggyColor | null;
}

export interface FiggyEnergyLevelSeries {
    levels?: FiggyEnergyLevel[];
    limits?: FiggyIonizationLimit[];
    transitions?: FiggyTransition[];
    bands?: FiggyLevelBand[];
    style?: FiggyEnergyLevelStyle;
    show?: FiggyLevelView;
    source?: string | null;
}

export type FiggyErrorRef =
    | { Symmetric: { column: string; } }
    | { Asymmetric: { lower: string; upper: string; } };

export interface FiggyFeynmanSeries {
    vertices?: FiggyFeynmanVertex[];
    propagators?: FiggyPropagator[];
    style?: FiggyFeynmanStyle;
    layout?: FiggyFeynmanLayout;
}

export interface FiggyFieldFillConfig {
    mode: FiggyFillMode;
    shading: FiggyShading;
    opacity: number;
    /** A line along every cell edge (#827). */
    cell_border?: FiggyCellBorder | null;
    /** Clear bands after chosen cells along x and y (#827). */
    cell_gaps?: FiggyCellGaps | null;
    /** Outlines inside chosen `[x, y]` cells (#827). */
    outlined_cells?: FiggyCellOutlines | null;
}

export interface FiggyCellBorder {
    color: FiggyColor;
    width: number;
}

export interface FiggyCellGaps {
    after_x?: number[];
    after_y?: number[];
    width: number;
    /** One width per entry of `after_x` (#922); without it, `width`. */
    widths_x?: number[] | null;
    /** One width per entry of `after_y` (#922); without it, `width`. */
    widths_y?: number[] | null;
}

export interface FiggyCellOutlines {
    cells: [number, number][];
    color: FiggyColor;
    width: number;
}

export interface FiggyHistogramSeries {
    bar: FiggyDataBarStyleConfig;
}

export interface FiggyMatrixRef {
    columns: string[];
    orientation: FiggyMatrixOrientation;
    grid_layout: FiggyGridLayout;
}

export interface FiggyMonotonicLineSeries {
    group: string;
    channel: number;
    line: FiggyDataLineStyleConfig;
    /** Set while the group follows its newest samples (#587). */
    follow?: { span: number } | null;
    /**
     * Fits the y range to the samples in view after every call that moves
     * the x mapping (zoom, pan, append, resize, layout fit). Every series of
     * a group fits alike.
     */
    fit_y?: boolean;
}

export interface FiggyParallelSeries {
    columns: string[];
    line: FiggyDataLineStyleConfig;
    color_column?: string | null;
}

export interface FiggyRadarPolygonSeries {
    color: FiggyColor;
    style?: FiggyRadarSeriesStyle;
    labels?: FiggyRadarSeriesLabels;
}

export interface FiggyRangeBarSeries {
    color: FiggyColor;
    style?: FiggyCategoryBarStyle;
    start: string;
    whiskers?: FiggyRangeWhiskers | null;
    color_by?: FiggyRangeColor;
    progress?: FiggyRangeProgress | null;
    connector?: FiggyRangeConnector | null;
    slot_width?: number | null;
    /** The slot of one row on a logarithmic position axis, in decades (#900). */
    slot_decades?: number | null;
    labels?: FiggyCategoryBarSeriesLabels;
    /** Per-bar overrides by row (#796); later ones layer over earlier ones. */
    overrides?: FiggyRangeBarOverride[] | null;
    /** Error bars at the middle of each bar's end (#902). Omitted while unset. */
    errors?: FiggyBarErrors | null;
}

/** One range bar's own look (#796). `color` needs `color_by` `Single`. */
export interface FiggyRangeBarOverride {
    row: number;
    color?: FiggyColor | null;
    style?: FiggyCategoryBarStyle | null;
}

export interface FiggyRangeLinkSeries {
    bars: string;
    color: FiggyColor;
    width: number;
    head: number;
    inset: number;
    links?: FiggyRangeLink[];
}

/** Ribbons or arcs between two intervals per row (#649). */
export interface FiggyRibbonSeries {
    source: FiggyRibbonEnd;
    target: FiggyRibbonEnd;
    along?: FiggyRibbonAxis;
    mode: FiggyRibbonMode;
    color: FiggyColor;
    width?: number;
    line_style?: FiggyLineStylePreset;
    outline?: FiggyRibbonOutline | null;
    curvature?: number | null;
    arc_side?: FiggyArcSide;
    weight?: string | null;
    color_map?: FiggyPointColorMap | null;
    size_map?: FiggyPointSizeMap | null;
}

/** One end of a ribbon: an interval's column ids and its lane. */
export interface FiggyRibbonEnd {
    start: string;
    end?: string | null;
    segment?: string | null;
    lane: FiggyRibbonLane;
}

export type FiggyRibbonLane = { Fixed: number } | { Column: string };

export type FiggyRibbonAxis = "X" | "Y";

export type FiggyRibbonMode = "Band" | "Stroke";

export type FiggyArcSide = "Positive" | "Negative";

export interface FiggyRibbonOutline {
    color: FiggyColor;
    width: number;
}

/** One grayscale matrix per channel, each in its colour and added (#662). */
export interface FiggyChannelImageSeries {
    channels: FiggyImageChannel[];
    shading?: FiggyShading;
    opacity?: number;
}

/**
 * A tree or dendrogram (#646). The tree column (`registerTree`) is in the
 * leaf-axis slot (`y_column` when `depth_axis` is "X", the default), the
 * distance column in the depth-axis slot (may be "" with "Topology").
 */
export interface FiggyTreeSeries {
    /** The edges' stroke: solid, linear, no fill. */
    line: FiggyDataLineStyleConfig;
    /** "Elbow" (default, omitted) or "Slanted". */
    shape?: "Elbow" | "Slanted";
    /** "Distance" (default, omitted): the distance column. "Topology": the edge count from the root. */
    depth?: "Distance" | "Topology";
    /** The axis the depth runs along; "X" (default, omitted). */
    depth_axis?: "X" | "Y";
    /** Extend each leaf to the deepest tip; omitted when false. */
    align_tips?: boolean;
    /** Dots on the nodes. */
    nodes?: { on: "All" | "Leaves" | "Internal"; radius_px: number; color?: FiggyColor | null } | null;
    /** Rows of collapsed nodes, strictly ascending. */
    collapsed?: number[] | null;
    /** The collapsed wedges' fill; the line colour, faded, when absent. */
    wedge_color?: FiggyColor | null;
    /** Colours by node (#664): row v of `column` indexes `table`. */
    node_colors?: { table: FiggyColor[]; column: string } | null;
    /** Leaders to the tip names (#664), in this line style. */
    tip_leaders?: FiggyDataLineStyleConfig | null;
}

/** A glyph of a tile matrix: what an entry draws inside its cell. */
export interface FiggyTileGlyph {
    /** The legend's text. */
    name: string;
    shape: "Rect" | { Marker: FiggyScatterShape } | { Letter: string };
    /** [x0, y0, x1, y1] inside the cell, 0..1. */
    bounds: [number, number, number, number];
    color: FiggyColor;
    outline?: { color: FiggyColor; width: number } | null;
}

/**
 * A tile matrix (#648): oncoprints, clustered heatmaps, dot plots, UpSet
 * matrices and alignments. `x_column` and `y_column` hold each entry's
 * category indices, or are "" with `dense_columns`.
 */
export interface FiggyTileMatrixSeries {
    /** The glyph table, at least one. */
    glyphs: FiggyTileGlyph[];
    /** Each entry's glyph index (u32); omitted: glyph 0. */
    glyph_column?: string | null;
    /** A dense layout's column count: entries fill the grid row by row. */
    dense_columns?: number | null;
    /** Colour each entry by a value column through `Config.colorbar`. */
    color_map?: FiggyPointColorMap | null;
    /** Size each glyph box by a value column (dot plots). */
    size_map?: { column: string; domain_min: number; domain_max: number; min_fraction: number; max_fraction: number; scale?: FiggySizeScale } | null;
    /** A fill under every cell of the grid. */
    background?: FiggyColor | null;
    /** The gap between cells, [across x, across y], logical pixels 0..=64; omitted at [0, 0]. */
    cell_gap?: [number, number];
    /** The smallest glyph box, in device pixels, at which a `Letter` glyph draws; omitted at 8. */
    letter_min_px?: number;
}

/** A channel of a `ChannelImage`: `window` maps to black..`color`, raised to `gamma`. */
export interface FiggyImageChannel {
    name?: string;
    matrix: FiggyMatrixRef;
    color: FiggyColor;
    window: [number, number];
    gamma?: number;
    visible?: boolean;
}

export interface FiggyRgbImageSeries {
    red: FiggyMatrixRef;
    green: FiggyMatrixRef;
    blue: FiggyMatrixRef;
    range?: [number, number];
    shading?: FiggyShading;
    opacity?: number;
}

export interface FiggyStem {
    baseline: number;
    direction?: FiggyCategoryBarDirection;
    color: FiggyColor;
    width: number;
    line_style?: FiggyLineStylePreset;
}

export interface FiggyStreamlineSeries {
    line: FiggyDataLineStyleConfig;
    arrows?: FiggyStreamlineArrows | null;
    color_map?: FiggyPointColorMap | null;
}

export interface FiggySurfaceStyle {
    color_matrix?: FiggyMatrixRef | null;
    wireframe?: FiggySurfaceWireframe | null;
    material: FiggyMaterial;
    gloss: number;
    texture_strength: number;
    texture_scale: number;
    emphasis_brightness: number;
}

export interface FiggyTernarySeries {
    c_column: string;
    scatter?: FiggyDataScatterStyleConfig | null;
    line?: FiggyDataLineStyleConfig | null;
    region?: FiggyTernaryRegionStyle | null;
}

export interface FiggyTriMeshSeries {
    triangles: string;
    values: FiggyMeshValues;
    fill?: FiggyFieldFillConfig | null;
    contour?: FiggyContourConfig | null;
    surface?: FiggySurfaceStyle | null;
}

/**
 * Filled polygons (#650): the series' `x_column` is a ragged column
 * (`registerRagged`) whose values are every vertex's x, one group per
 * polygon; `y_column` holds every vertex's y. A NaN vertex starts another
 * ring; rings fill by the even-odd rule.
 */
export interface FiggyPolygonSeries {
    color: FiggyColor;
    color_by?: FiggyPolygonColor;
    fill_opacity?: number;
    outline?: FiggyPolygonOutline | null;
}

export type FiggyPolygonColor =
    | "Single"
    | { Value: { column: string; } }
    | { Category: { column: string; categories: FiggyPolygonCategory[]; } };

export interface FiggyPolygonCategory {
    name: string;
    color: FiggyColor;
}

export interface FiggyPolygonOutline {
    width_px: number;
    color?: FiggyColor | null;
    opacity?: number;
}

/**
 * A fish or Muller plot (#674): the series' `x_column` holds the times and
 * `y_column` is a fish column (`registerFish`). Its clones pick and select
 * as `polygon` with the clone row as `polygon_index`.
 */
export interface FiggyFishSeries {
    color: FiggyColor;
    color_by?: FiggyPolygonColor;
    fill_opacity?: number;
    outline?: FiggyPolygonOutline | null;
    layout?: "Centered" | "Stacked";
}

/**
 * Network edges (#669): the series' `x_column` and `y_column` hold each
 * edge's source and target node rows (whole numbers, `u32` or `f32`
 * columns) of the scatter series `nodes` in the same layer. Each edge is
 * cut at its nodes' markers.
 */
export interface FiggyEdgeSeries {
    nodes: string;
    color: FiggyColor;
    width_px: number;
    head?: "None" | "Arrow" | "Bar";
    head_length_px?: number;
    head_width_px?: number;
    bend?: number;
    gap_px?: number;
    color_map?: FiggyPointColorMap | null;
    width_map?: FiggyPointSizeMap | null;
}

/** A molecule on a 3D chart (#560): atoms from the series' x, y and z columns. */
export interface FiggyMoleculeSeries {
    elements: string;
    radius?: string | null;
    chain?: string | null;
    residue?: string | null;
    value?: string | null;
    bonds?: FiggyMoleculeBonds | null;
    style?: FiggyMoleculeStyle | null;
}

export interface FiggyMoleculeBonds {
    from: string;
    to: string;
    order?: string | null;
}

export type FiggyMoleculeRepresentation =
    | "BallAndStick"
    | "Spacefill"
    | "Licorice";

export type FiggyMoleculeColor =
    | "Element"
    | "Chain"
    | "Residue"
    | "Value"
    | { Uniform: FiggyColor };

export interface FiggyMoleculeStyle {
    representation?: FiggyMoleculeRepresentation;
    color?: FiggyMoleculeColor;
    atom_scale?: number;
    bond_radius?: number;
    material?: FiggyMaterial;
    gloss?: number;
    emphasis_brightness?: number;
}

/**
 * A cartoon on a 3D chart (#562): the residue trace from the series' x, y
 * and z columns, one row per residue; `structure` holds each residue's
 * secondary-structure code (0 coil, 1 helix, 2 strand, 3 nucleic). A
 * residue picks as a `point`.
 */
export interface FiggyCartoonSeries {
    structure: string;
    chain?: string | null;
    residue?: string | null;
    value?: string | null;
    style?: FiggyCartoonStyle | null;
}

export type FiggyCartoonHelix =
    | "Ribbon"
    | "Cylinder";

export type FiggyCartoonColor =
    | "Structure"
    | "Chain"
    | "Residue"
    | "Value"
    | { Uniform: FiggyColor };

export interface FiggyCartoonStyle {
    helix?: FiggyCartoonHelix;
    color?: FiggyCartoonColor;
    tube_radius?: number;
    ribbon_width?: number;
    ribbon_thickness?: number;
    arrow_width?: number;
    cylinder_radius?: number;
    nucleic_radius?: number;
    material?: FiggyMaterial;
    gloss?: number;
    emphasis_brightness?: number;
}

export interface FiggyVectorSeries {
    components: FiggyVectorComponents;
    style: FiggyVectorStyle;
}

export type FiggyAnchor =
    | { Data: { x: number; y: number; } }
    | { Ratio: { x: number; y: number; } };

export type FiggyAnnotationAxis =
    | "X"
    | "Y";

export interface FiggyAnnotationLineStyle {
    color: FiggyColor;
    width: number;
    style: FiggyLineStylePreset;
}

export interface FiggyArrowStyle {
    line: FiggyAnnotationLineStyle;
    head_length: number;
    head_width: number;
    /** The end at `to` (#830); `"Filled"` when omitted. */
    head?: FiggyArrowHead;
    /** The end at `from` (#830); `"None"` when omitted. */
    tail?: FiggyArrowHead;
}

/** An arrow end (#830). */
export type FiggyArrowHead = "Filled" | "Open" | "Barbed" | "Round" | "Flat" | "None";

export interface FiggyBoxStyle {
    fill: FiggyColor;
    border_color: FiggyColor;
    border_width: number;
    padding: number;
}

export type FiggyNoteAlign =
    | "TopLeft"
    | "Top"
    | "TopRight"
    | "Left"
    | "Center"
    | "Right"
    | "BottomLeft"
    | "Bottom"
    | "BottomRight";

export interface FiggyShapeStyle {
    fill?: FiggyColor | null;
    border: FiggyAnnotationLineStyle;
    below: boolean;
    /** The area the shape is clipped to (#799); omitted while "Plot". */
    area?: FiggyShapeArea;
    /** A line or dot pattern drawn inside the shape (#830); omitted while unset. */
    pattern?: FiggyFillPattern | null;
}

export type FiggyShapeArea = "Plot" | "Panel";

export interface FiggyMathNode {
    id: number;
    kind: FiggyMathKind;
}

export interface FiggyMathSlot {
    id: number;
    slot: number;
}

export type FiggyFeynmanLabelPart =
    | "vertex"
    | "propagator"
    | "momentum";

export type FiggyLabelPart =
    | "level"
    | "transition"
    | "limit"
    | "band";

export type FiggyViolinSide =
    | "Both"
    | "Low"
    | "High";

export type FiggyDecorationId =
    | "DataArea"
    | { DataAreaEdge: FiggySide }
    | "ChartTitle"
    | { Axis: FiggySide }
    | { AxisLabel: FiggySide }
    | { AxisTitle: FiggySide }
    | "Legend"
    | { RadialLabel: FiggyRadialTarget }
    | { DataLabel: { category_id: string; series_id: string; } }
    | { SpokeLabel: { category_id: string; } }
    | { Overlay: { layer: number; inner: FiggyDecorationId; } }
    | { Annotation: number };

export interface FiggyDecorationOffset {
    element: FiggyDecorationId;
    offset: [number, number];
}

export interface FiggyRectF {
    x: number;
    y: number;
    width: number;
    height: number;
}

export type FiggyFillPatternKind =
    | "Diagonal"
    | "AntiDiagonal"
    | "Horizontal"
    | "Vertical"
    | "Cross"
    | "DiagonalCross"
    | "Dots";

/** A fill pattern over a bar's, box's or slice's fill (#790): spacing and
 * line width in logical pixels, `color` absent for the automatic contrast. */
export interface FiggyFillPattern {
    kind: FiggyFillPatternKind;
    spacing?: number;
    line_width?: number;
    color?: FiggyColor | null;
}

export type FiggyMaterial =
    | "Flat"
    | "Matte"
    | "Ceramic"
    | "BrushedMetal"
    | "Paper"
    | "Wood"
    | "SatinMetal"
    | "Toon"
    | "Enamel"
    | "Hatch"
    | "Pearl";

export interface FiggyRadialOutline {
    rim: boolean;
    separators: boolean;
    emphasis: boolean;
    width: number;
    color: FiggyColor;
}

export type FiggyAxisPreset =
    | "BoxedInward"
    | "BoxedOutward"
    | "OpenOutward"
    | "OpenInward"
    | "Minimal"
    | "Hidden"
    | "Grotrian";

export interface FiggyColorBarTheme {
    border: FiggyColor;
    border_width: number;
    thickness: number;
    length: number;
    gap: number;
    ticks: FiggyTickVisibility;
    label_size: number;
    title_size: number;
}

export interface FiggyGridTheme {
    major_x: FiggyGridLine;
    major_y: FiggyGridLine;
    minor_x: FiggyGridLine;
    minor_y: FiggyGridLine;
}

export interface FiggyHighlightTheme {
    color: FiggyColor;
    outline_width_px: number;
    point_radius_extra_px: number;
    contour_width_extra_px: number;
}

export interface FiggyBarTheme {
    border_color: FiggyColor;
    border_width: number;
    gap: number;
    material: FiggyMaterial;
    corner_radius: number;
    texture_strength: number;
    gloss: number;
    outline: boolean;
    outline_width: number;
    outline_color: FiggyColor;
    color_by_category: boolean;
}

export interface FiggyBoxTheme {
    material: FiggyMaterial;
    gloss: number;
    ink: FiggyColor;
    outline: boolean;
    outline_width: number;
    median_width: number;
    whisker_width: number;
    caps: boolean;
    violin_outline: boolean;
    mean_color: FiggyColor;
    outlier_color: FiggyColor;
    point_size: number;
    point_opacity?: number | null;
    color_by_category: boolean;
}

export interface FiggyEnergyLevelTheme {
    axis_preset: FiggyAxisPreset;
    level_width: number;
    limit_color: FiggyColor;
    limit_width: number;
    transition_color: FiggyColor;
    transition_width: number;
    head_length?: number | null;
    head_width?: number | null;
    band_fill: FiggyColor;
    level_labels?: FiggyTextLook | null;
    transition_labels?: FiggyTextLook | null;
    limit_labels?: FiggyTextLook | null;
    band_labels?: FiggyTextLook | null;
    group_headers?: FiggyTextLook | null;
    column_labels?: FiggyTextLook | null;
    continuum_fill?: FiggyColor | null;
}

export interface FiggyFeynmanTheme {
    axis_preset: FiggyAxisPreset;
    width: number;
    wave: FiggyWiggle;
    coil: FiggyWiggle;
    head_length: number;
    head_width: number;
    dot_radius: number;
    label_scale: number;
    photon?: FiggyColor | null;
    gluon?: FiggyColor | null;
    boson?: FiggyColor | null;
    scalar?: FiggyColor | null;
    vertex_labels?: FiggyTextLook | null;
    line_labels?: FiggyTextLook | null;
}

export interface FiggyFieldTheme {
    colormap: FiggyColorMap;
    nan_color: FiggyColor;
    fill_opacity?: number | null;
    contour_color?: FiggyColor | null;
    contour_width: number;
    contour_shade?: number | null;
    contour_label_color: FiggyColor;
    contour_label_size: number;
    contour_label_padding: number;
    contour_label_background?: FiggyColor | null;
    unfilled_contour_color?: FiggyColor | null;
    unfilled_contour_label_color?: FiggyColor | null;
}

export interface FiggyLineTheme {
    line_width: number;
    fill_opacity?: number | null;
    marker_size: number;
    marker_opacity?: number | null;
    stem_width: number;
    stem_opacity?: number | null;
    error_bar_width: number;
    error_cap_width: number;
    error_cap_size: number;
}

export interface FiggyParallelTheme {
    name_size: number;
    label_backdrop?: FiggyColor | null;
    line_opacity?: number | null;
}

export interface FiggyRadarTheme {
    line_width_px?: number | null;
    marker_size_px?: number | null;
    fill_opacity?: number | null;
}

export interface FiggyRangeBarTheme {
    up?: FiggyColor | null;
    down?: FiggyColor | null;
    total?: FiggyColor | null;
    states: FiggyColor[];
    whisker_width: number;
    connector_color: FiggyColor;
    connector_width: number;
    remaining_opacity?: number | null;
}

export interface FiggySurfaceTheme {
    material: FiggyMaterial;
    gloss: number;
    wireframe: boolean;
    wireframe_color: FiggyColor;
    wireframe_width: number;
}

export interface FiggyTernaryTheme {
    regions: FiggyColor[];
    region_opacity: number;
    region_outline?: [FiggyColor, number] | null;
}

export interface FiggyVectorTheme {
    width_px: number;
    head_length_px: number;
    head_width_px: number;
}

export interface FiggyBoxSummary {
    q1: number;
    median: number;
    q3: number;
    whisker_low: number;
    whisker_high: number;
    mean?: number | null;
    sample_count?: number | null;
    median_ci?: [number, number] | null;
    outliers?: number[];
}

export type FiggyBoxOutlierShape =
    | "Circle"
    | "Square";

export interface FiggyRadarSeriesStyle {
    line_width_px?: number | null;
    fill?: FiggyColor | null;
    marker?: FiggyRadarMarker | null;
    marker_size_px?: number | null;
    fill_opacity?: number | null;
}

export type FiggyRadarGridShape =
    | "Polygon"
    | "Circle";

export type FiggyRadarMarker =
    | "None"
    | "Circle"
    | "Square";

export interface FiggyAxisBreak {
    from: number;
    to: number;
    /** Major tick interval of the piece above this cut, in shown units (#831); linear axes only, refused elsewhere (`BreakIntervalScale`). */
    interval_after?: number;
    /** Minor ticks per major interval of the piece above this cut, 0 for none; on a log axis 0 turns the piece's minors off and any other count on (#938). */
    minor_count_after?: number;
}

export type FiggyAxisBreakStyle =
    | "Continuous"
    | "Panels";

export type FiggyBreakMark =
    | "None"
    | { Slash: { size: number; color?: FiggyColor | null; width: number; } };

export type FiggyPieceSizing =
    | "by_value"
    | "equal"
    | { weights: number[] };

export type FiggyProbabilityScale =
    | "Normal"
    | "Weibull"
    | "Logistic";

export type FiggyCategoryBandEvery =
    | "Alternate";

export interface FiggyCategoryGroup {
    label: FiggyRichText;
    first: string;
    last: string;
    bracket?: boolean;
}

export type FiggyLabelClearanceMode =
    | "Auto"
    | "Keep";

export type FiggyLabelFormat =
    | "Decimal"
    | "Scientific"
    | "Power"
    | { Timestamp: FiggyTimestampLabelFormat }
    | "Degrees"
    | "Radians"
    | "Percent"
    | { Plain: FiggyPlainNumberFormat }
    | { Auto: FiggyAutoNumberFormat };

export interface FiggyParallelAxis {
    min: number;
    max: number;
    inverted?: boolean;
    scale?: FiggyAxisScale;
    label_offset?: [number, number];
}

export type FiggyAngleUnit =
    | "Degrees"
    | "Radians";

export type FiggyGridShape =
    | "Circle"
    | "Polygon";

export type FiggyPolarInterpolation =
    | "Chord"
    | { Arc: { pieces: number; } };

export type FiggyProjection3d =
    | "Orthographic"
    | "Perspective";

export interface FiggyBoxPlotSeriesLabels {
    placement: FiggyBoxPlotLabels;
    decimals: number;
    value_suffix: string;
    text?: string[];
    offsets?: [number, number][];
}

export interface FiggyBoxPoints {
    positions: string;
    values: string;
    style?: FiggyBoxPointsStyle;
}

export interface FiggyViolin {
    body: FiggyViolinBody;
    box_width?: number;
}

export interface FiggyCategoryBarSeriesLabels {
    placement: FiggyCategoryBarLabels;
    decimals: number;
    value_suffix: string;
    text?: string[];
    offsets?: [number, number][];
    contrast_ink?: [FiggyColor, FiggyColor] | null;
}

export interface FiggyContourLabelConfig {
    visible: boolean;
    font_size: number;
    color?: FiggyColor;
    format: FiggyLabelFormat;
    significant_digits: number;
    spacing_px: number;
    anchors: FiggyContourLabelAnchor[];
    bg_color?: FiggyColor | null;
    bg_padding_px?: number;
}

export interface FiggyDataErrorBarPointStyleConfig {
    error_bar_color?: FiggyColor | null;
    error_bar_width?: number | null;
    error_bar_cap_size?: number | null;
    cap_width?: number | null;
}

export type FiggyDataErrorBarPointStyleOverride = {
    index: number;
} & FiggyDataErrorBarPointStyleConfig;

export type FiggyLineFill =
    | { ToBaseline: number }
    | { ToSeries: string };

export type FiggyLineInterpolation =
    | "Linear"
    | "StepPre"
    | "StepPost"
    | "StepMid";

export interface FiggyDataScatterPointStyleConfig {
    point_color?: FiggyColor | null;
    point_shape?: FiggyScatterShape | null;
    point_size?: number | null;
    outline_color?: FiggyColor | null;
    outline_width?: number | null;
    ground?: FiggyColor | null;
}

export type FiggyDataScatterPointStyleOverride = {
    index: number;
} & FiggyDataScatterPointStyleConfig;

export interface FiggyPointColorMap {
    column: string;
}

export interface FiggyPointSizeMap {
    column: string;
    domain_min: number;
    domain_max: number;
    min_px: number;
    max_px: number;
    scale?: FiggySizeScale;
}

export type FiggyScatterShape =
    | "Circle"
    | "Square"
    | "Triangle"
    | "Diamond"
    | "Cross"
    | "CircleFilled"
    | "SquareFilled"
    | "TriangleFilled"
    | "DiamondFilled"
    | "TriangleDown"
    | "TriangleLeft"
    | "TriangleRight"
    | "Plus"
    | "Pentagon"
    | "Hexagon"
    | "Octagon"
    | "Star"
    | "TriangleDownFilled"
    | "TriangleLeftFilled"
    | "TriangleRightFilled"
    | "PlusFilled"
    | "CrossFilled"
    | "PentagonFilled"
    | "HexagonFilled"
    | "OctagonFilled"
    | "StarFilled"
    | "Tick";

export interface FiggyEnergyLevel {
    id: string;
    column: string;
    configuration?: string;
    term?: string;
    j?: string;
    g?: number | null;
    prefix?: string;
    energy: number;
    suffix?: string;
    uncertainty?: number | null;
    reference?: string;
    role?: FiggyLevelRole;
    label?: FiggyRichText | null;
    label_offset?: [number, number];
}

export interface FiggyEnergyLevelStyle {
    level?: FiggyLevelStrokeStyle;
    limit?: FiggyAnnotationLineStyle;
    transition?: FiggyTransitionArrowStyle;
    label_side?: FiggyLevelLabelSide;
    picked_width_scale?: number;
    band?: FiggyLevelBandStyle;
    wavelength_labels?: FiggyWavelengthLabels | null;
}

export interface FiggyIonizationLimit {
    id: string;
    energy: number;
    label?: FiggyRichText | null;
    label_offset?: [number, number];
    uncertainty?: number | null;
    reference?: string;
}

export interface FiggyLevelBand {
    id: string;
    column: string;
    first: string;
    last: string;
    label?: FiggyRichText | null;
    label_offset?: [number, number];
}

export type FiggyLevelView =
    | "Main"
    | "Components";

export interface FiggyTransition {
    id: string;
    lower: string;
    upper: string;
    label?: FiggyRichText | null;
    label_offset?: [number, number];
    value?: number | null;
    x_offset?: number;
    color?: FiggyColor | null;
    /** Shaft width override in logical pixels, finite and positive; omitted inherits `style.transition.width`. */
    width_px?: number | null;
    wavelength?: number | null;
    wavelength_uncertainty?: number | null;
    intensity?: string;
    aki?: number | null;
    accuracy?: string;
    line_type?: string;
    tp_reference?: string;
    line_reference?: string;
}

export interface FiggyFeynmanLayout {
    direction?: FiggyTimeDirection;
}

export interface FiggyFeynmanStyle {
    color: FiggyColor;
    width: number;
    wave: FiggyWiggle;
    coil: FiggyWiggle;
    head_length: number;
    head_width: number;
    dot_radius: number;
    loop_radius: number;
    fan_step: number;
    picked: FiggyFeynmanPicked;
    label_scale?: number;
}

export interface FiggyFeynmanVertex {
    id: string;
    role?: FiggyVertexRole;
    at?: [number, number] | null;
    marker?: FiggyVertexMarker | null;
    label?: FiggyRichText | null;
    label_offset?: [number, number];
}

export interface FiggyPropagator {
    id: string;
    from: string;
    to: string;
    particle: FiggyParticleLine;
    bend?: number | null;
    label?: FiggyRichText | null;
    label_offset?: [number, number];
    momentum?: FiggyMomentumArrow | null;
    color?: FiggyColor | null;
    width_px?: number | null;
}

export type FiggyFillMode =
    | "Continuous"
    | "Bands";

export type FiggyShading =
    | "Flat"
    | "Interpolated";

export interface FiggyDataBarStyleConfig {
    fill_color: FiggyColor;
    border_color: FiggyColor;
    border_width: number;
    baseline: number;
    gap_px: number;
    width_ratio?: number;
    orientation: FiggyBarOrientation;
    bar_style_overrides?: FiggyDataBarStyleOverride[] | null;
}

export type FiggyGridLayout =
    | "Edges"
    | "Centers"
    | "Hexagonal";

/** Where a heatmap's cells are drawn (#663): `"Diagonal"` turns the upper triangle 45°. */
export type FiggyFieldProjection =
    | "Grid"
    | "Diagonal";

export type FiggyMatrixOrientation =
    | "ColumnsAreX"
    | "ColumnsAreY";

export interface FiggyRadarSeriesLabels {
    placement: FiggyRadarLabels;
    decimals: number;
    value_suffix: string;
    text?: string[];
    offsets?: [number, number][];
}

export type FiggyRangeColor =
    | "Single"
    | { Direction: { up: FiggyColor; down: FiggyColor; total?: FiggyRangeTotal | null; } }
    | { State: { column: string; styles: FiggyRangeStateStyle[]; } }
    | { ByRow: { colors: FiggyColor[]; } };

export interface FiggyRangeConnector {
    color: FiggyColor;
    width: number;
}

export interface FiggyRangeProgress {
    column: string;
    remaining_opacity: number;
}

export interface FiggyRangeWhiskers {
    low: string;
    high: string;
    width: number;
    color?: FiggyColor | null;
}

export interface FiggyRangeLink {
    from: number;
    to: number;
    exit_fraction?: number | null;
}

export interface FiggyStreamlineArrows {
    spacing_px: number;
    head_length_px: number;
    head_width_px: number;
}

export interface FiggySurfaceWireframe {
    color: FiggyColor;
    width: number;
}

export interface FiggyTernaryRegionStyle {
    color: FiggyColor;
    opacity: number;
}

export interface FiggyMeshValues {
    column: string;
    at: FiggyMeshValueLocation;
}

export type FiggyVectorComponents =
    | { Points: { u: string; v: string; w?: string | null; } }
    | { Grid: { u: FiggyMatrixRef; v: FiggyMatrixRef; } };

export interface FiggyVectorStyle {
    color: FiggyColor;
    width_px: number;
    scale: FiggyVectorScale;
    pivot?: FiggyVectorPivot;
    head_length_px: number;
    head_width_px: number;
    min_length_px?: number;
    color_map?: FiggyVectorColorMap | null;
    auto_scale?: boolean;
}

export type FiggyMathKind =
    | { Math: FiggyMathStyle }
    | { Frac: FiggyFracStyle }
    | { Binom: FiggyFracStyle }
    | "Sqrt"
    | "Scripts"
    | { BigOp: FiggyLimits }
    | { OpName: FiggyLimits }
    | { Delim: { open: string; close: string; } }
    | "Middle"
    | { Sized: { level: number; class: FiggyMathClass; } }
    | { Accent: FiggyAccentKind }
    | { Over: FiggyOverUnder }
    | { Under: FiggyOverUnder };

export interface FiggyGridLine {
    show: boolean;
    color: FiggyColor;
    width: number;
    style: FiggyLineStylePreset;
}

export interface FiggyTextLook {
    color: FiggyColor;
    size: number;
}

export interface FiggyWiggle {
    amplitude: number;
    wavelength: number;
}

export interface FiggyAutoNumberFormat {
    uniform_decimals?: boolean;
    notation?: FiggyExponentNotation;
    exponent_low?: number;
    exponent_high?: number;
}

export interface FiggyPlainNumberFormat {
    decimals?: number | null;
    trim_zeros?: boolean;
    /** One character between groups of three digits, such as "," (#820). */
    thousands?: string | null;
    /** One character in place of ".", such as "," (#820). */
    decimal?: string | null;
    /** Text before the number, at most 16 bytes (#820). */
    prefix?: string | null;
    /** Text after the number, at most 16 bytes (#820). */
    suffix?: string | null;
    /** Write the value as elapsed time in this unit (#820). */
    duration?: FiggyDurationUnit | null;
}

export type FiggyDurationUnit = "Seconds" | "Minutes" | "Hours";

export type FiggyLogBase = "Ten" | "Two" | "E";

export interface FiggyTimestampLabelFormat {
    unit: FiggyTimestampUnit;
    timezone: FiggyTimestampZone;
    label: FiggyTimestampLabelMode;
    fractional: FiggyFractionalSecondDigits;
    tick_policy: FiggyTimestampTickPolicy;
    step?: FiggyCalendarStep | null;
    period_labels?: boolean;
}

export interface FiggyBoxPointsStyle {
    color: FiggyColor;
    size: number;
    shape: FiggyBoxOutlierShape;
    filled: boolean;
    jitter: number;
    offset: number;
}

export type FiggyViolinBody =
    | { Symmetric: FiggyViolinHalf }
    | { Split: { low?: FiggyViolinHalf | null; high?: FiggyViolinHalf | null; } };

export interface FiggyContourLabelAnchor {
    level_index: number;
    x: number;
    y: number;
    tx: number;
    ty: number;
}

export type FiggySizeScale =
    | "Area"
    | "Radius";

export type FiggyLevelRole =
    | "Level"
    | "Centroid"
    | { Component: { multiplet: string; } };

export interface FiggyLevelBandStyle {
    fill: FiggyColor;
    inner_width: number;
}

export type FiggyLevelLabelSide =
    | "Right"
    | "Left"
    | "Above";

export interface FiggyLevelStrokeStyle {
    color: FiggyColor;
    width: number;
    slot_fraction: number;
}

export interface FiggyTransitionArrowStyle {
    color: FiggyColor;
    width: number;
    head_length: number;
    head_width: number;
    direction: FiggyTransitionDirection;
    color_by_value?: boolean;
    label_knockout?: boolean;
    color_by_wavelength?: FiggySpectralColors | null;
}

export interface FiggyWavelengthLabels {
    format?: FiggyPlainNumberFormat;
    unit?: string | null;
    text: FiggyRichText;
}

export type FiggyTimeDirection =
    | "LeftToRight"
    | "BottomToTop";

export interface FiggyFeynmanPicked {
    color: FiggyColor;
    width_extra_px: number;
}

export type FiggyVertexMarker =
    | "Hidden"
    | "Dot"
    | { Blob: { radius_px: number; fill?: FiggyColor | null; } }
    | "Cross"
    | "CircledCross";

export type FiggyVertexRole =
    | "Internal"
    | "Incoming"
    | "Outgoing";

export interface FiggyMomentumArrow {
    label: FiggyRichText;
    side?: FiggyMomentumSide;
    reversed?: boolean;
    label_offset?: [number, number];
}

export type FiggyParticleLine =
    | "Plain"
    | "Fermion"
    | "AntiFermion"
    | "Photon"
    | "ChargedBoson"
    | "Gluon"
    | "Scalar"
    | "ChargedScalar"
    | "Ghost"
    | "Majorana"
    | "Graviton"
    | "DoubleLine";

export type FiggyBarOrientation =
    | "Vertical"
    | "Horizontal";

export type FiggyDataBarStyleOverride = {
    index: number;
} & FiggyDataBarBinStyleConfig;

export interface FiggyRangeStateStyle {
    color: FiggyColor;
}

export interface FiggyRangeTotal {
    column: string;
    color: FiggyColor;
}

export type FiggyMeshValueLocation =
    | "Vertices"
    | "Faces";

export type FiggyVectorColorMap =
    | { Column: string }
    | { Grid: FiggyMatrixRef };

export type FiggyVectorPivot =
    | "Tail"
    | "Middle"
    | "Tip";

export type FiggyVectorScale =
    | { Data: { factor: number; } }
    | { Pixels: { px_per_unit: number; } };

export type FiggyAccentKind =
    | "Fixed"
    | "Wide";

export type FiggyFracStyle =
    | "Auto"
    | "Display"
    | "Text";

export type FiggyLimits =
    | "Auto"
    | "Limits"
    | "NoLimits";

export type FiggyMathClass =
    | "Normal"
    | "Alphabetic"
    | "Binary"
    | "Closing"
    | "Diacritic"
    | "Fence"
    | "GlyphPart"
    | "Large"
    | "Opening"
    | "Punctuation"
    | "Relation"
    | "Space"
    | "Unary"
    | "Vary"
    | "Special";

export type FiggyMathStyle =
    | "Text"
    | "Display";

export type FiggyOverUnder =
    | "Line"
    | "Brace"
    | "Arrow"
    | "Set";

export type FiggyExponentNotation =
    | "Scientific"
    | "Engineering"
    | "Power";

export type FiggyCalendarStep =
    | "Day"
    | { Week: { start: FiggyWeekday; } }
    | "Month"
    | "Quarter"
    | "Year";

export type FiggyFractionalSecondDigits =
    | "Auto"
    | { Fixed: number };

export type FiggyTimestampLabelMode =
    | "Auto"
    | { Pattern: string }
    | { Relative: { origin: number; prefix: string; } }
    | { Custom: { origin: number; labels: string[]; } };

export type FiggyTimestampTickPolicy =
    | "AutoCalendar"
    | "NumericSpacing";

export type FiggyTimestampUnit =
    | "Seconds"
    | "Milliseconds"
    | "Microseconds"
    | "Nanoseconds";

export type FiggyTimestampZone =
    | "Utc"
    | { FixedOffsetMinutes: number };

export interface FiggyViolinHalf {
    curve: string;
    density: string;
    density_scale: number;
    style?: FiggyViolinStyle;
}

export interface FiggySpectralColors {
    unit: FiggyWavelengthUnit;
    ultraviolet: FiggyColor;
    infrared: FiggyColor;
}

export type FiggyTransitionDirection =
    | "Emission"
    | "Absorption"
    | "None";

export type FiggyMomentumSide =
    | "Left"
    | "Right";

export interface FiggyDataBarBinStyleConfig {
    fill_color?: FiggyColor | null;
    border_color?: FiggyColor | null;
    border_width?: number | null;
    gap_px?: number | null;
    width_ratio?: number | null;
}

export type FiggyWeekday =
    | "Monday"
    | "Tuesday"
    | "Wednesday"
    | "Thursday"
    | "Friday"
    | "Saturday"
    | "Sunday";

export interface FiggyViolinStyle {
    fill?: FiggyColor | null;
    outline: boolean;
    outline_width: number;
    outline_color: FiggyColor;
    /** A pattern drawn over the violin's fill (#901); omitted while unset. */
    pattern?: FiggyFillPattern | null;
}

export type FiggyWavelengthUnit =
    | "Nm"
    | "Angstrom"
    | "Um";

/** A tick at a chosen value of an axis (#772). `text` absent prints the value; an empty text draws no label. `mark` and `grid` default to `true`. */
export interface FiggyExtraTick {
    value: number;
    text?: FiggyRichText | null;
    mark?: boolean;
    grid?: boolean;
}

// ---- Bio chart builders (#946): the options of `setVolcano`, `setManhattan`, ...
// Columns are named by their registered ids; the builders compute no data.

/** A class of a colour code column: its name in the legend and its colour. */
export interface FiggyBioClass {
    label: string;
    color: FiggyColor;
}

/** A point to name on the plot, at its data coordinates. */
export interface FiggyBioNamedPoint {
    name: string;
    x: number;
    y: number;
}

/** Fields left out take the builder's defaults (thresholds 1 and 0.05, Up/Down/Not significant); `null` turns a threshold off. */
export interface FiggyBioVolcano {
    fold?: string;
    log_p?: string;
    class?: string | null;
    classes?: FiggyBioClass[];
    fold_threshold?: number | null;
    p_threshold?: number | null;
    names?: FiggyBioNamedPoint[];
}

export interface FiggyBioMaPlot {
    mean?: string;
    fold?: string;
    class?: string | null;
    classes?: FiggyBioClass[];
    fold_threshold?: number | null;
    names?: FiggyBioNamedPoint[];
}

export interface FiggyBioManhattan {
    /** The segment (chromosome) index per variant, a `u32` column. */
    segment: string;
    position: string;
    log_p: string;
    genome: { segments: { name: string; length: number }[]; order?: number[] | null; gap_fraction?: number };
    colors?: FiggyColor[];
    /** p of the genome-wide line, drawn at its -log10. */
    genome_wide?: number | null;
    suggestive?: number | null;
}

export interface FiggyBioQqPlot {
    expected: string;
    observed: string;
}

export interface FiggyBioPaeMatrix {
    residue: string;
    matrix: FiggyMatrixRef;
    max_error?: number;
}

export interface FiggyBioPlddtStructure {
    x: string;
    y: string;
    z: string;
    structure: string;
    plddt: string;
    highlight?: string | null;
}

export interface FiggyBioKaplanMeierArm {
    label: string;
    color: FiggyColor;
    time: string;
    survival: string;
    /** The censoring marks' (time, survival) columns. */
    censored?: [string, string] | null;
    at_risk?: string[];
}

export interface FiggyBioKaplanMeier {
    arms: FiggyBioKaplanMeierArm[];
    at_risk_times?: number[];
}

export interface FiggyBioForestRow {
    row: number;
    estimate: number;
    low: number;
    high: number;
}

export interface FiggyBioForestPlot {
    names: string[];
    row: string;
    estimate: string;
    low: string;
    high: string;
    pooled?: FiggyBioForestRow | null;
    columns?: { label?: string; cells: string[] }[];
    log_scale?: boolean;
    null_value?: number | null;
}

export interface FiggyBioSwimmerEvent {
    label: string;
    shape: FiggyScatterShape;
    color: FiggyColor;
    time: string;
    row: string;
}

export interface FiggyBioSwimmerPlot {
    names: string[];
    row: string;
    start: string;
    end: string;
    response?: string | null;
    responses?: FiggyBioClass[];
    events?: FiggyBioSwimmerEvent[];
}

export interface FiggyBioSpiderGroup {
    label: string;
    color: FiggyColor;
    time: string;
    change: string;
}

export interface FiggyBioSpiderPlot {
    groups: FiggyBioSpiderGroup[];
    thresholds?: number[];
}

export type FiggyBioEmbeddingColor =
    | { Plain: FiggyColor }
    | { Clusters: { column: string; classes: FiggyBioClass[] } }
    | { Value: { column: string; map: FiggyColorMap; min: number; max: number; title: string } };

export interface FiggyBioEmbedding {
    x: string;
    y: string;
    color: FiggyBioEmbeddingColor;
    names?: FiggyBioNamedPoint[];
    point_size?: number | null;
}

export interface FiggyBioRidge {
    label: string;
    color: FiggyColor;
    x: string;
    density: string;
}

export interface FiggyBioRidgelinePlot {
    ridges: FiggyBioRidge[];
    overlap?: number;
}

export interface FiggyBioScoreGroup {
    label: string;
    color: FiggyColor;
    x: string;
    y: string;
}

export interface FiggyBioBiplot {
    groups: FiggyBioScoreGroup[];
    /** The loadings' (x, y) columns, drawn as arrows from the origin. */
    loadings?: [string, string] | null;
    loading_names?: FiggyBioNamedPoint[];
    /** The variance explained by the two components, in percent. */
    explained?: [number, number] | null;
}

export interface FiggyBioStemClass {
    label: string;
    color: FiggyColor;
    x: string;
    y: string;
}

export interface FiggyBioDomainTrack {
    lane: string;
    start: string;
    end: string;
    names: string[];
    colors: FiggyColor[];
}

export interface FiggyBioMutationLollipop {
    classes: FiggyBioStemClass[];
    length: number;
    domains?: FiggyBioDomainTrack | null;
    names?: FiggyBioNamedPoint[];
}

export interface FiggyBioMirrorSpectrum {
    measured: FiggyBioStemClass[];
    library?: FiggyBioStemClass[];
    names?: FiggyBioNamedPoint[];
}

export interface FiggyBioSbs96 {
    position: string;
    value: string;
}

export interface FiggyBioLogoLetter {
    letter: string;
    color: FiggyColor;
    height: string;
}

export interface FiggyBioSequenceLogo {
    position: string;
    letters: FiggyBioLogoLetter[];
    max_bits?: number | null;
}

// ---- Bio tile matrix builders (#946, batch 2): `setOncoprint`, `setUpSet`, `setDotPlot`, `setClusteredHeatmap`, `setMsa`.

/** A tile glyph's shape in its box: the box, a marker inscribed in it, or a letter. */
export type FiggyBioTileShape = "Rect" | { Marker: FiggyScatterShape } | { Letter: string };

/** One glyph of a tile matrix: what an entry of its code draws in its cell, and its legend name. */
export interface FiggyBioTileGlyph {
    name: string;
    shape: FiggyBioTileShape;
    /** The glyph's box in its cell as fractions [x0, y0, x1, y1], y upwards. */
    bounds: [number, number, number, number];
    color: FiggyColor;
    outline?: { color: FiggyColor; width: number } | null;
}

/** Bars beside a matrix: each bar's category index and value, both the host's. */
export interface FiggyBioMarginBars {
    position?: string;
    value?: string;
    title?: string;
}

/** Fields left out take the builder's defaults (the five alteration glyphs, index order). Orders are slot lists: slot 0 is the left column and the bottom row. */
export interface FiggyBioOncoprint {
    sample?: string;
    gene?: string;
    alteration?: string;
    samples?: string[];
    genes?: string[];
    sample_order?: number[] | null;
    gene_order?: number[] | null;
    alterations?: FiggyBioTileGlyph[];
    sample_bars?: FiggyBioMarginBars | null;
    gene_bars?: FiggyBioMarginBars | null;
    sample_labels?: boolean;
    title?: string;
}

export interface FiggyBioUpSet {
    position?: string;
    size?: string;
    column?: string;
    set?: string;
    member?: string;
    sets?: string[];
    /** The connectors' x and y columns, NaN between segments. */
    connectors?: [string, string] | null;
    set_sizes?: FiggyBioMarginBars | null;
    title?: string;
}

/** The dots of a dot plot's size key, registered by the host. */
export interface FiggyBioSizeKey {
    column?: string;
    row?: string;
    fraction?: string;
    labels?: string[];
}

export interface FiggyBioDotPlot {
    gene?: string;
    group?: string;
    fraction?: string;
    mean?: string;
    genes?: string[];
    groups?: string[];
    key?: FiggyBioSizeKey | null;
    title?: string;
}

/** A host's clustering: a tree column, each node's merge height, and the leaf order (slot 0 first). */
export interface FiggyBioClustering {
    tree?: string;
    height?: string;
    leaves?: number[];
}

/** A strip of one cell per sample, coloured by the host's class code. */
export interface FiggyBioSampleStrip {
    sample?: string;
    row?: string;
    class?: string;
    classes?: FiggyBioClass[];
    /** The strip's name, drawn beside it; empty or absent for none. */
    name?: string;
}

/** `values` is row-major: entry row * columns.length + column. */
export interface FiggyBioClusteredHeatmap {
    values?: string;
    rows?: string[];
    columns?: string[];
    row_tree?: FiggyBioClustering | null;
    column_tree?: FiggyBioClustering | null;
    strips?: FiggyBioSampleStrip[];
    value_title?: string;
    title?: string;
}

/** A residue of an alignment's alphabet. */
export interface FiggyBioResidue {
    letter: string;
    color: FiggyColor;
}

/** `residues` is row-major (entry row * positions + column); a code past the alphabet is a gap. The 20 amino acids by default. */
export interface FiggyBioMsa {
    residues?: string;
    names?: string[];
    alphabet?: FiggyBioResidue[];
    /** Each position's index (from 0) and its conservation score. */
    conservation?: [string, string] | null;
    title?: string;
}

/** A genomic axis: its segments (chromosomes), optional draw order, gap, stacked rows and compression. */
export interface FiggyBioGenomicAxis {
    segments: { name: string; length: number }[];
    order?: number[] | null;
    gap_fraction?: number;
    rows?: { name: string; segments: number[] }[] | null;
    compress?: { keep: { segment: number; start: number; end: number }[]; squeezed_fraction: number } | null;
    row_scale?: "Shared" | "Fill";
}

/** Columns of x, y and the segment code of each row. */
export interface FiggyBioGenomicXy {
    x: string;
    y: string;
    segment: string;
}

export interface FiggyBioGeneModels {
    lane: string;
    start: string;
    end: string;
    segment: string;
    introns?: FiggyBioGenomicXy | null;
    forward?: FiggyBioGenomicXy | null;
    reverse?: FiggyBioGenomicXy | null;
    color?: FiggyColor;
}

export interface FiggyBioJunctions {
    donor: string;
    acceptor: string;
    count: string;
    /** Each arc's baseline, such as the coverage at its ends. */
    base: string;
    segment: string;
}

export interface FiggyBioCoverageTrack {
    label?: string;
    color?: FiggyColor;
    position: string;
    depth: string;
    segment: string;
    junctions?: FiggyBioJunctions | null;
}

/** The window is `start..end` inside `segment`; with junctions and `genes_below`, a sashimi plot. */
export interface FiggyBioGenomeTracks {
    genome: FiggyBioGenomicAxis;
    segment: number;
    start: number;
    end: number;
    genes?: FiggyBioGeneModels | null;
    coverage?: FiggyBioCoverageTrack[];
    genes_below?: boolean;
    title?: string;
}

/** Polygons (x a ragged column, y a column) filled by a class code. */
export interface FiggyBioClassPolygons {
    x: string;
    y: string;
    class: string;
    classes: FiggyBioClass[];
}

export interface FiggyBioKaryotype {
    chromosomes: string[];
    bands: FiggyBioClassPolygons;
    /** Outline polygons: [x (ragged), y]. */
    outlines?: [string, string] | null;
    calls?: FiggyBioClassPolygons | null;
    position_title?: string;
    title?: string;
}

/** Intervals on a genomic axis, a lane each, optionally by class. */
export interface FiggyBioIntervals {
    start: string;
    end: string;
    segment: string;
    lane: string;
    class?: string | null;
    classes?: FiggyBioClass[];
}

export interface FiggyBioLinkEnd {
    start: string;
    end: string;
    segment: string;
    lane?: string | null;
}

export interface FiggyBioLinks {
    source: FiggyBioLinkEnd;
    target: FiggyBioLinkEnd;
    class?: string | null;
    classes?: FiggyBioClass[];
    color?: FiggyColor;
}

export interface FiggyBioLinearSynteny {
    genome: FiggyBioGenomicAxis;
    chromosomes: FiggyBioIntervals;
    links: FiggyBioLinks;
    title?: string;
}

export interface FiggyBioGenomeDotPlot {
    x_genome: FiggyBioGenomicAxis;
    y_genome: FiggyBioGenomicAxis;
    x: string;
    y: string;
    x_segment: string;
    y_segment: string;
    color?: FiggyColor;
    x_title?: string;
    y_title?: string;
    title?: string;
}

export type FiggyBioRingKind =
    | { Intervals: FiggyBioIntervals }
    | { Points: { position: string; value: string; segment: string; color: FiggyColor; stops?: FiggyColor[] | null } }
    | { Line: { position: string; value: string; segment: string; color: FiggyColor } };

export interface FiggyBioCircosRing {
    kind: FiggyBioRingKind;
    range?: [number, number] | null;
    thickness?: number;
    gap?: number;
}

export interface FiggyBioCircos {
    genome: FiggyBioGenomicAxis;
    ideogram: FiggyBioIntervals;
    rings?: FiggyBioCircosRing[];
    links?: FiggyBioLinks | null;
    title?: string;
}

/** `distance` turns the map 45 degrees, the distance between bins up to it along y. */
export interface FiggyBioHicMap {
    position: string;
    matrix: FiggyMatrixRef;
    contacts?: [number, number] | null;
    distance?: number | null;
    position_title?: string;
    title?: string;
}

/** Channels add in their own colour over black; pixel centres are `x` and `y`. */
export interface FiggyBioFluorescenceImage {
    x: string;
    y: string;
    channels: FiggyImageChannel[];
    interpolated?: boolean;
    unit?: string;
    title?: string;
}

export interface FiggyBioRgbImage {
    x: string;
    y: string;
    red: FiggyMatrixRef;
    green: FiggyMatrixRef;
    blue: FiggyMatrixRef;
}

/** Points coloured by a class code. */
export interface FiggyBioClassPoints {
    x: string;
    y: string;
    class: string;
    classes: FiggyBioClass[];
}

/** `window` is `[[x0, x1], [y0, y1]]`, a zoom into the section. */
export interface FiggyBioSpatialOmics {
    image?: FiggyBioRgbImage | null;
    cells?: FiggyBioClassPolygons | null;
    cell_fill?: number | null;
    transcripts?: FiggyBioClassPoints | null;
    window?: [[number, number], [number, number]] | null;
    unit?: string;
    title?: string;
}

/** An arrowhead on a curve, from one data point towards another. */
export interface FiggyBioArrowhead {
    from: [number, number];
    to: [number, number];
}

/** `curves` are [x, y] columns, NaN rows between curves. */
export interface FiggyBioTrajectory {
    x: string;
    y: string;
    time: string;
    curves?: [string, string] | null;
    arrows?: FiggyBioArrowhead[];
    nodes?: FiggyBioNamedPoint[];
    x_title?: string;
    y_title?: string;
    title?: string;
}

/** A gene's smoothed trend, and its cells when `time` and `expression` are given. */
export interface FiggyBioGeneTrend {
    label: string;
    color: FiggyColor;
    time?: string | null;
    expression?: string | null;
    trend_time: string;
    trend: string;
}

export interface FiggyBioPseudotimeTrends {
    genes: FiggyBioGeneTrend[];
    branches?: FiggyBioNamedPoint[];
    y_title?: string;
    title?: string;
}

/** Bars beside the tips: each bar's tip slot and its value. */
export interface FiggyBioTipBars {
    slot: string;
    value: string;
    title?: string;
}

/** `tree` is a registered tree; tip names are drawn where each gets 5 px. */
export interface FiggyBioPhylogeny {
    tree: string;
    depth: string;
    tips: string[];
    node_class?: string | null;
    tip_class?: string | null;
    classes?: FiggyBioClass[];
    bars?: FiggyBioTipBars | null;
    collapsed?: number[];
    dates?: boolean;
    circular?: boolean;
    depth_title?: string;
    title?: string;
}

/** Edges of one kind: source and target rows of the nodes. */
export interface FiggyBioEdgeGroup {
    label: string;
    source: string;
    target: string;
    head?: "None" | "Arrow" | "Bar";
    color?: FiggyColor;
    width?: number;
}

/** Nodes at the host's layout, coloured by `color` (such as a log2 fold change) on a symmetric scale. */
export interface FiggyBioPathwayNetwork {
    x: string;
    y: string;
    color?: string | null;
    color_title?: string;
    size?: string | null;
    edges?: FiggyBioEdgeGroup[];
    names?: FiggyBioNamedPoint[];
    title?: string;
}
