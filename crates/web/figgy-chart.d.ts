// TypeScript declaration of the `<figgy-chart>` custom element
// (`figgy-chart.js`, #499). The element takes and returns objects: every
// document, series list, annotation and option argument is a plain value,
// and every result is one. Only the document text forms (`getConfigJson`,
// `setConfigJson`, `getSeriesJson`, `setSeriesJson`) take and return JSON
// text. Pointer positions and deltas are physical canvas pixels.
//
// The data types are those of `figgy-types.d.ts`. `FiggyPage` (#722) owns
// the device, the one renderer and the columns of every chart on a page;
// `element.kernel` is the element's chart object on the shared page
// (`page.chart(id)`), whose methods are the page calls without the id.

import type {
  FiggyAnchor,
  FiggyAnnotation,
  FiggyAnnotationPreview,
  FiggyAnnotationWarning,
  FiggyAppendOptions,
  FiggyAxisOptions,
  FiggyBioBiplot,
  FiggyBioClusteredHeatmap,
  FiggyBioDotPlot,
  FiggyBioEmbedding,
  FiggyBioForestPlot,
  FiggyBioKaplanMeier,
  FiggyBioMaPlot,
  FiggyBioManhattan,
  FiggyBioMirrorSpectrum,
  FiggyBioMsa,
  FiggyBioGenomeTracks,
  FiggyBioKaryotype,
  FiggyBioLinearSynteny,
  FiggyBioGenomeDotPlot,
  FiggyBioCircos,
  FiggyBioHicMap,
  FiggyBioFluorescenceImage,
  FiggyBioSpatialOmics,
  FiggyBioTrajectory,
  FiggyBioPseudotimeTrends,
  FiggyBioPhylogeny,
  FiggyBioPathwayNetwork,
  FiggyBioMutationLollipop,
  FiggyBioOncoprint,
  FiggyBioPaeMatrix,
  FiggyBioPlddtStructure,
  FiggyBioQqPlot,
  FiggyBioRidgelinePlot,
  FiggyBioSbs96,
  FiggyBioSequenceLogo,
  FiggyBioSpiderPlot,
  FiggyBioSwimmerPlot,
  FiggyBioUpSet,
  FiggyBioVolcano,
  FiggyColor,
  FiggyColumnStage,
  FiggyColumnUpload,
  FiggyConfig,
  FiggyConversionReport,
  FiggyCreateOptions,
  FiggyDataAreaRect,
  FiggyDataPick,
  FiggyDataSelectionsConfig,
  FiggyDecorationBounds,
  FiggyDocumentLayout,
  FiggyDocumentOptions,
  FiggyDrawStyleParamSpec,
  FiggyDrawnAnnotation,
  FiggyFitScope,
  FiggyGpuMemoryStatus,
  FiggyInitProgressCallback,
  FiggyInitProgressEvent,
  FiggyLayerRef,
  FiggyMonotonicNeed,
  FiggyMonotonicRange,
  FiggyMonotonicSamples,
  FiggyMonotonicSource,
  FiggyMonotonicUpdate,
  FiggyNoteAlign,
  FiggyPanelHit,
  FiggyPipelineFailure,
  FiggyPipelineStatus,
  FiggyPointPick,
  FiggyRadialDocument,
  FiggyMapArchiveSource,
  FiggyMapDocument,
  FiggyMapLinkOptions,
  FiggyRect,
  FiggyTrackDock,
  FiggyRenderWarning,
  FiggyRichSegment,
  FiggyRichText,
  FiggySelectionDetails,
  FiggySeriesConfig,
  FiggySeriesDrawInfo,
  FiggyStreamingLimits,
  FiggyTheme,
  FiggyThemeScope,
} from "./figgy-types.js";

/** A map link (`linkMap`), an opaque handle of the wasm page. */
/** Options of an SVG or PDF export (#752). */
export interface FiggyExportVectorOptions {
  /**
   * `"image"` (the default) embeds each panel's data as an image of the
   * pixels the PNG export draws; `"marks"` writes the data marks as vector
   * content, placed and styled by the draw's own shader code. A series the
   * marks do not cover rejects with `vector_data_unsupported`.
   */
  vectorData?: "image" | "marks";
  /**
   * `"outlines"` (the default) writes each glyph as a path; `"text"`
   * writes the labels as text a reader can select, search and copy
   * (#793), in the faces they are drawn with. A face whose licence forbids
   * embedding rejects with `font_embedding_restricted`.
   */
  text?: "outlines" | "text";
  /**
   * With `text: "text"`: embed each face as a subset of the glyphs drawn
   * (the default) or, `false`, name its family only (SVG; a PDF always
   * embeds its faces).
   */
  embedFonts?: boolean;
  /**
   * The page's size on paper (#904): a PDF's `MediaBox`, an SVG's `width`
   * and `height` (its `viewBox` stays the pixels). Without it the page is
   * the logical size at 1 px = 0.75 pt. The chart is scaled uniformly to
   * fit and centred, never stretched or cut. A side that is not finite or
   * not above zero rejects with `invalid_paper_size`.
   */
  paper?: FiggyPaperSize;
}

/** A size on paper of an SVG or PDF export (#904). */
export interface FiggyPaperSize {
  width: number;
  /** Left out: as tall as the chart's aspect makes it. */
  height?: number;
  /** `"pt"` (the default, 1/72 in) or `"mm"`. */
  unit?: "pt" | "mm";
}

export interface FiggyMapLink {
  free(): void;
}

/** A palette preset (`applyColorCycle`, `themeWithPalette`). */
export type FiggyColorCycle =
  | "Classic"
  | "Vivid"
  | "Balanced"
  | "ColorblindSafe"
  | "Monochrome"
  | "Tableau10"
  | "Set2"
  | "Dark2"
  | "Plotly"
  | "HighContrast";

/** An axis frame preset (`applyAxisPreset`). */
export type FiggyAxisPreset =
  | "BoxedInward"
  | "BoxedOutward"
  | "OpenOutward"
  | "OpenInward"
  | "Minimal"
  | "Hidden"
  | "Grotrian";

/** A chunked column upload (`beginColumnUpload`). */
export interface FiggyColumnUploadHandle {
  push(offset: number, chunk: Float32Array | Float64Array): void;
  commit(): void;
  cancel(): void;
  written(): number;
  length(): number;
  isOpen(): boolean;
  free(): void;
}

/** Several columns and the next document in one commit (`beginColumnsTransaction`). */
export interface FiggyColumnTransaction {
  stage(column: FiggyColumnStage): void;
  push(id: string, offset: number, chunk: Float32Array | Float64Array): void;
  setState(config: FiggyConfig, series?: FiggySeriesConfig[]): void;
  commit(): void;
  cancel(): void;
  isOpen(): boolean;
  written(id: string): number;
  length(id: string): number;
  stagedCount(): number;
  hasState(): boolean;
  free(): void;
}

/** A streamed render (`renderChart`). */
export interface FiggyRenderJob {
  readonly status: string;
  readonly executionId: number;
  readonly submittedPrimitives: number;
  readonly totalPrimitives: number;
  readonly revision: string | null;
  readonly autoFitPending: boolean;
  readonly done: Promise<{ status: string; submittedPrimitives?: number; totalPrimitives?: number }>;
  cancel(): Promise<unknown>;
}

/** The events the element dispatches; `detail` carries the payload. */
export interface FiggyChartEventMap extends HTMLElementEventMap {
  "figgy-ready": CustomEvent<Record<string, unknown>>;
  "figgy-error": CustomEvent<{ error: unknown; stage?: string } & Record<string, unknown>>;
  "figgy-init-progress": CustomEvent<FiggyInitProgressEvent>;
  "figgy-resize": CustomEvent<{ width: number; height: number; monotonic?: boolean } & Record<string, unknown>>;
  "figgy-plot-resize": CustomEvent<{ plotArea: FiggyRect; monotonic: true }>;
  "figgy-select": CustomEvent<Record<string, unknown>>;
  "figgy-drag": CustomEvent<Record<string, unknown>>;
  "figgy-release": CustomEvent<{ selected: boolean }>;
  "figgy-stream-progress": CustomEvent<Record<string, unknown>>;
}

/** `<figgy-chart>`: the browser chart element. */
export declare class FiggyChartElement extends HTMLElement {
  /** Resolves once the chart drew its first frame. */
  readonly ready: Promise<void>;
  readonly canvas: HTMLCanvasElement;
  /** The element's chart on the shared page (`page.chart(id)`), for hosts that own its browser duties. */
  readonly kernel: FiggyPageChart | null;
  /** An operation holds the chart; calls that mutate it throw `code` `"busy"`. */
  readonly busy: boolean;
  shaders: "basic" | "full";

  addEventListener<K extends keyof FiggyChartEventMap>(
    type: K,
    listener: (this: FiggyChartElement, event: FiggyChartEventMap[K]) => unknown,
    options?: boolean | AddEventListenerOptions,
  ): void;
  addEventListener(
    type: string,
    listener: EventListenerOrEventListenerObject,
    options?: boolean | AddEventListenerOptions,
  ): void;

  // Lifecycle, frames and exports.
  resize(): void;
  frame(): void;
  free(): void;
  exportPng(scale?: number): Promise<Uint8Array>;
  exportSvg(scale?: number, options?: FiggyExportVectorOptions): Promise<string>;
  exportPdf(scale?: number, options?: FiggyExportVectorOptions): Promise<Uint8Array>;
  exportPngMonotonic(scale: number, sources: FiggyMonotonicSource[]): Promise<Uint8Array>;
  exportSvgMonotonic(scale: number, sources: FiggyMonotonicSource[]): Promise<string>;
  exportPdfMonotonic(scale: number, sources: FiggyMonotonicSource[]): Promise<Uint8Array>;
  /** Compiles and keeps what an export at `scale` draws with, without drawing (#795). */
  prepareExport(scale?: number): Promise<void>;
  /** Drops the export pipelines kept between exports (#795). */
  releaseExportPipelines(): void;
  firstFrameReady(): Promise<void>;
  seriesReady(): Promise<void>;
  pipelinesReady(): Promise<void>;
  pipelineStatus(): FiggyPipelineStatus | null;
  pipelineFailures(): FiggyPipelineFailure[];
  ensureExtentEngine(): Promise<void>;
  prewarmGpuPicking(): Promise<void>;
  prewarmAllWithProgress(onEvent: FiggyInitProgressCallback): Promise<void>;
  prewarmAll(): Promise<void>;
  readiness(): import("./pkg/figgy.js").FiggyReadiness;
  registerFont(bytes: Uint8Array): void;
  gpuMemoryStatus(): FiggyGpuMemoryStatus;
  releaseUnusedGpuMemory(): Promise<FiggyGpuMemoryStatus>;
  setPoolAutoGrowth(enabled: boolean): void;

  // Streaming (#311): sources stay with the host.
  configureStreaming(limits: FiggyStreamingLimits): void;
  configureAutoResidency(memoryBudgetBytes: number, workingSetLimitBytes: number): void;
  registerStreamingColumns(ids: string[], revisions: ArrayLike<number>, sources: unknown[]): void;
  replaceStreamingColumns(ids: string[], revisions: ArrayLike<number>, sources: unknown[]): void;
  demoteAutoResidentColumns(ids: string[], revisions: ArrayLike<number>, sources: unknown[]): void;
  registerStreamingColumnSources(ids: string[], revisions: ArrayLike<number>, lengths: ArrayLike<number>, encodings: string[]): void;
  replaceStreamingColumnSources(ids: string[], revisions: ArrayLike<number>, lengths: ArrayLike<number>, encodings: string[]): void;
  renderChart(options?: Record<string, unknown>): FiggyRenderJob;
  renderStreamingChart(options?: Record<string, unknown>): FiggyRenderJob;
  streamStatus(): Record<string, unknown>;
  inspectColumnAdmission(metadata: { length: number }[]): Record<string, unknown>;
  inspectStreamingCapabilities(config: FiggyConfig, series: FiggySeriesConfig[]): { supported: boolean; reason?: string } & Record<string, unknown>;
  streamingCapabilities(): Record<string, unknown>;
  interruptRender(): unknown;
  streamingUsage(): unknown;

  // Columns.
  registerColumnF32(id: string, data: Float32Array): void;
  registerColumnF64(id: string, data: Float64Array): void;
  registerColumnsF32(ids: string[], data: Float32Array, valuesPerColumn: number): void;
  registerColumnsF64(ids: string[], data: Float64Array, valuesPerColumn: number): void;
  updateRegisterColumnF32(id: string, data: Float32Array): void;
  updateRegisterColumnF64(id: string, data: Float64Array): void;
  removeColumn(id: string): void;
  /** Remove several columns in one step (#794); returns how many were registered. */
  removeColumns(ids: string[]): number;
  upsertRowSet(id: string, rows: Uint32Array): void;
  removeRowSet(id: string): boolean;
  selectedRows(seriesId: string): Uint32Array;
  selectRegion(seriesId: string, points: Float32Array | number[], options?: FiggyRegionOptions): Promise<Uint32Array>;
  columnRevision(id: string): number | undefined;
  beginColumnUpload(column: FiggyColumnUpload): FiggyColumnUploadHandle;
  beginColumnsTransaction(maxChunkBytes: number): FiggyColumnTransaction;
  registerRecord(id: string, fields: Record<string, ArrayLike<number>>): void;
  registerRagged(id: string, values: Float64Array, offsets: Float64Array): void;
  registerTriangles(id: string, indices: Uint32Array): void;
  removeTriangles(id: string): boolean;
  registerTree(id: string, parents: Uint32Array): void;
  removeTree(id: string): boolean;
  /** A Sankey or chord diagram's links (#678, #677): `from`, `to` and `weight` per link. */
  registerFlow(id: string, from: Uint32Array, to: Uint32Array, weight: Float64Array): void;
  removeFlow(id: string): boolean;
  /** Fish column (#674): per clone `[parent, fraction at each time]`, `times + 1` values. */
  registerFish(id: string, rows: Float64Array, times: number): void;
  removeFish(id: string): boolean;

  // The document.
  getConfig(): FiggyConfig;
  setConfig(config: FiggyConfig): void;
  getSeries(): FiggySeriesConfig[];
  setSeries(series: FiggySeriesConfig[]): void;
  getConfigJson(): string;
  setConfigJson(text: string): void;
  getSeriesJson(): string;
  setSeriesJson(text: string): void;
  setSeriesLabel(seriesId: string, label: string): boolean;
  removeSeries(seriesId: string): void;
  resetLegendFromSeriesLabels(): void;
  setTitle(text: string): void;
  setXTitle(text: string): void;
  setYTitle(text: string): void;
  setColorbarTitle(text: string): void;
  setColorbarAxis(axis: FiggyAxisOptions): void;
  setBackground(color: FiggyColor | null): void;
  setClearColor(color: FiggyColor): void;
  applyAxisPreset(preset: FiggyAxisPreset): void;
  applyColorCycle(cycle: FiggyColorCycle): void;
  /**
   * The publication look of a 3D chart (#564): the depth cue, outlines and
   * ambient occlusion at their defaults on the chart and each 3D subplot,
   * and a matte material at gloss 0.15 on every surface, molecule and
   * cartoon series. True when a 3D view was lit.
   */
  applyPublication3d(): boolean;
  applyTheme(name: string): void;
  applyThemeTo(name: string, scope?: FiggyThemeScope): void;
  applyCustomTheme(theme: FiggyTheme): void;
  applyCustomThemeTo(theme: FiggyTheme, scope?: FiggyThemeScope): void;
  themeNames(): string[];
  theme(name: string): FiggyTheme;
  subplotTheme(index: number, name: string): FiggyTheme;
  themeWithPalette(name: string, cycle: FiggyColorCycle): FiggyTheme;
  setSubplotArea(index: number, area: FiggyRect): void;
  subplotArea(index: number): FiggyRect;
  setSubplotDock(index: number, dock: FiggyTrackDock | null): void;
  subplotDock(index: number): FiggyTrackDock | null;
  setSubplotBackground(index: number, color: FiggyColor | null): void;
  setSubplotTextScale(index: number, mode: "Auto" | "Fixed"): void;
  subplotTextScale(index: number): "Auto" | "Fixed";
  subplotTextFactor(index: number): number;
  insets(): number[];
  setCategoricalDocument(document: object, options?: FiggyDocumentOptions): FiggyConversionReport;
  setBoxplotDocument(document: object, options?: FiggyDocumentOptions): FiggyConversionReport;
  setRadarDocument(document: object, options?: FiggyDocumentOptions): FiggyConversionReport;
  // Bio charts (#946); `feature_disabled` without the `bio` build feature.
  setVolcano(options: FiggyBioVolcano): void;
  setMaPlot(options: FiggyBioMaPlot): void;
  setManhattan(options: FiggyBioManhattan): void;
  setQqPlot(options: FiggyBioQqPlot): void;
  setPaeMatrix(options: FiggyBioPaeMatrix): void;
  setPlddtStructure(options: FiggyBioPlddtStructure): void;
  setKaplanMeier(options: FiggyBioKaplanMeier): void;
  setForestPlot(options: FiggyBioForestPlot): void;
  setSwimmerPlot(options: FiggyBioSwimmerPlot): void;
  setSpiderPlot(options: FiggyBioSpiderPlot): void;
  setEmbedding(options: FiggyBioEmbedding): void;
  setRidgelinePlot(options: FiggyBioRidgelinePlot): void;
  setBiplot(options: FiggyBioBiplot): void;
  setMutationLollipop(options: FiggyBioMutationLollipop): void;
  setMirrorSpectrum(options: FiggyBioMirrorSpectrum): void;
  setSbs96(options: FiggyBioSbs96): void;
  setSequenceLogo(options: FiggyBioSequenceLogo): void;
  setOncoprint(options: FiggyBioOncoprint): void;
  setUpSet(options: FiggyBioUpSet): void;
  setDotPlot(options: FiggyBioDotPlot): void;
  setClusteredHeatmap(options: FiggyBioClusteredHeatmap): void;
  setMsa(options: FiggyBioMsa): void;
  setGenomeTracks(options: FiggyBioGenomeTracks): void;
  setKaryotype(options: FiggyBioKaryotype): void;
  setLinearSynteny(options: FiggyBioLinearSynteny): void;
  setGenomeDotPlot(options: FiggyBioGenomeDotPlot): void;
  setCircos(options: FiggyBioCircos): void;
  setHicMap(options: FiggyBioHicMap): void;
  setFluorescenceImage(options: FiggyBioFluorescenceImage): void;
  setSpatialOmics(options: FiggyBioSpatialOmics): void;
  setTrajectory(options: FiggyBioTrajectory): void;
  setPseudotimeTrends(options: FiggyBioPseudotimeTrends): void;
  setPhylogeny(options: FiggyBioPhylogeny): void;
  setPathwayNetwork(options: FiggyBioPathwayNetwork): void;

  // Fits.
  autoFitX(column: string, padding: number): void;
  autoFitY(column: string, padding: number): void;
  autoFitOverlayY(layer: number, column: string, padding: number): void;
  autoFitOverlayX(layer: number, column: string, padding: number): void;
  autoFitColorbar(padding: number): void;
  autoFitAll(padding: number): Promise<void>;
  autoFitSubplot(index: number, axis: "x" | "y", columns: string[], padding: number): void;
  fitRanges(): void;
  fitConfig(config: FiggyConfig, padding: number): FiggyConfig;
  fitYAxesConfig(config: FiggyConfig, padding: number): FiggyConfig;
  fitConfigScoped(config: FiggyConfig, scope: FiggyFitScope, padding: number): FiggyConfig;
  fitPointSizeDomain(seriesId: string): void;
  fitVectorScale(seriesId: string, target: number): void;
  fitLayout(sources?: FiggyMonotonicSource[]): void;
  setContourNiceLevels(seriesId: string, targetCount: number, useColormapColors: boolean): number;
  seriesDrawInfo(seriesId: string): FiggySeriesDrawInfo;
  zoomView(factor: number): boolean;

  // Monotonic-x line series (#271).
  setMonotonicDocument(config: FiggyConfig, series: FiggySeriesConfig[]): void;
  clearMonotonicDocument(): void;
  setMonotonic(source: FiggyMonotonicSource, range: FiggyMonotonicRange): FiggyMonotonicUpdate;
  appendMonotonic(samples: FiggyMonotonicSamples, options?: FiggyAppendOptions): FiggyMonotonicUpdate;
  setMonotonicGroups(sources: FiggyMonotonicSource[], range: FiggyMonotonicRange): FiggyMonotonicUpdate[];
  appendMonotonicGroups(samples: FiggyMonotonicSamples[], options?: FiggyAppendOptions): FiggyMonotonicUpdate[];
  resizeMonotonic(sources: FiggyMonotonicSource[], plotArea?: FiggyRect): void;
  needsSource(): FiggyMonotonicNeed[];
  monotonicGroups(): string[];

  // Interaction, picks and selection.
  setActiveLayer(layer: FiggyLayerRef): FiggyLayerRef;
  activeLayer(): FiggyLayerRef;
  hitTest(x: number, y: number): string | null;
  onPress(x: number, y: number): boolean;
  onMove(dx: number, dy: number): void;
  onRelease(): void;
  hasSelection(): boolean;
  clearSelection(): void;
  stepSelection(dx: number, dy: number): boolean;
  setSnapModifier(held: boolean): void;
  pickPoint(x: number, y: number, maxDistancePx: number): Promise<FiggyPointPick | null>;
  pickData(x: number, y: number, maxDistancePx: number): Promise<FiggyDataPick | null>;
  /** The rows of `series` drawn inside a box (two points) or lasso (#684). */
  selectRegion(series: string, points: Float32Array | number[], options?: FiggyRegionOptions): Promise<Uint32Array>;
  nextViewPointIndex(sourceId: string | null, seriesId: string, current: number, forward: boolean): number | null;
  setPickedData(picked: FiggyDataSelectionsConfig | null): void;
  selectionDetails(): Promise<FiggySelectionDetails | null>;
  pressValueLabel(labelId: string): boolean;
  placeFeynmanVertices(seriesId: string): boolean;
  pressFeynman(seriesId: string, kind: string, index: number, part?: string): boolean;
  pressRangeLink(seriesId: string, index: number, extentPx?: number): boolean;
  setLinkExitOffset(seriesId: string, index: number, offset: number | null): boolean;
  pressEnergyLabel(seriesId: string, part: string, index: number): boolean;

  // Editor queries (#312).
  annotationPreview(item: FiggyAnnotation): FiggyAnnotationPreview;
  convertAnnotationAnchor(item: FiggyAnnotation, anchorKind: "Data" | "Ratio"): FiggyAnnotation;
  inspectDocumentLayout(config?: FiggyConfig, surfaceWidth?: number, surfaceHeight?: number): FiggyDocumentLayout;
  panelAt(x: number, y: number): FiggyPanelHit | null;
  dataAreaRect(): FiggyDataAreaRect;
  legendEntry(seriesId: string): FiggyRichSegment[];
  renderWarnings(): FiggyRenderWarning[];
  decorationBounds(target: string): FiggyDecorationBounds;

  // The annotation layer, by id (#499).
  annotations(): FiggyDrawnAnnotation[];
  annotationIds(): string[];
  addAnnotation(item: FiggyAnnotation): string;
  addCornerNote(text: FiggyRichText, corner: FiggyNoteAlign): string;
  setAnnotation(id: string, item: FiggyAnnotation): void;
  removeAnnotation(id: string): void;
  dragAnnotation(id: string, dx: number, dy: number, handle?: string): boolean;
  hitAnnotation(x: number, y: number): string | null;
  annotationHandle(id: string, x: number, y: number): string | null;
  annotationVertex(id: string, x: number, y: number): string | null;
  selectAnnotation(id: string | null): void;
  selectedAnnotation(): string | null;
  setAnnotationsVisible(visible: boolean): void;
  annotationWarnings(): FiggyAnnotationWarning[];
  pointerToAnchor(x: number, y: number, kind: "Data" | "Ratio"): FiggyAnchor | null;
}

/**
 * A chart on a page (`page.chart(id)`, `page.radial(id)`): it holds only
 * the page and the id. Each method is the page call of the same name
 * (`radial…` for a radial chart) with the id given; the method set is
 * documented in `crates/web/README.md` and `WASM.md`.
 */
export interface FiggyPageChart {
  readonly id: string;
  /** Removes the chart from the page. */
  free(): void;
  [method: string]: unknown;
}

/**
 * One page: the device, the one renderer, the column pool and every chart
 * on it, addressed by id (#722). A call this class does not declare goes
 * to the wasm page (`RawFiggyPage`) unchanged.
 */
export declare class FiggyPage {
  /** The wasm page. */
  readonly raw: import("./pkg/figgy.js").FiggyPage;
  /** A streaming wait holds the page; other calls throw `code` `"page_busy"`. */
  readonly busy: boolean;
  static create(options?: FiggyCreateOptions): Promise<FiggyPage>;
  /** The page the document's `<figgy-chart>` elements share. */
  static shared(options?: FiggyCreateOptions): Promise<FiggyPage>;
  /** The families `addRadialChart` opens: `["radial"]`. */
  static radialFamilies(): string[];
  /** Adds a chart drawn into `canvas`; the id must be new on the page. */
  addChart(id: string, canvas: HTMLCanvasElement): void;
  /** Adds a radial chart; `width` and `height` are the document's logical size. */
  addRadialChart(id: string, canvas: HTMLCanvasElement, family: string,
    document: FiggyRadialDocument, width: number, height: number): Promise<void>;
  removeChart(id: string): void;
  chart(id: string): FiggyPageChart;
  radial(id: string): FiggyPageChart;
  /**
   * Adds a map archive read over byte ranges (#699), fetching its header
   * and root directory. Its metadata (feature attributes) is fetched after
   * the first chart on it has its first view; `hover` and `pick` wait for
   * it. By default a tile's bytes are dropped once a chart has copied it to
   * the GPU; with `keepTiles` the page keeps them until the archive is
   * removed.
   */
  addMapArchive(id: string, source: FiggyMapArchiveSource,
    options?: { keepTiles?: boolean }): Promise<void>;
  /** Removes a map archive; throws `code` `"in_use"` while a map chart reads it. */
  removeMapArchive(id: string): boolean;
  /**
   * Adds a map chart reading `archive`; resolves once its view's tiles are
   * drawn, then fetches the archive's metadata if it has not come yet.
   */
  addMapChart(id: string, canvas: HTMLCanvasElement, archive: string,
    document: FiggyMapDocument, width: number, height: number): Promise<void>;
  /**
   * A map chart: `map…` page calls under their short names, plus `frame()`,
   * which fetches what the view needs, and `exportPngLinked(scale)`, the map
   * with its linked charts drawn over it.
   */
  map(id: string): FiggyPageChart;
  /**
   * Links map chart `map` and chart `chart` so they show one place (#699).
   * The map must have the chart's document size. Throws `code` `"map_link"`
   * when the chart's layer cannot follow a map.
   */
  linkMap(map: string, chart: string, options?: FiggyMapLinkOptions): FiggyMapLink;
  /** Ends a link `linkMap` returned; throws `"map_link"` once it has ended. */
  unlinkMap(link: FiggyMapLink): void;
  firstFrameReady(chart: string): Promise<void>;
  seriesReady(chart: string): Promise<void>;
  exportPng(chart: string, scale: number): Promise<Uint8Array>;
  exportSvg(chart: string, scale: number, options?: FiggyExportVectorOptions): Promise<string>;
  exportPdf(chart: string, scale: number, options?: FiggyExportVectorOptions): Promise<Uint8Array>;
  /**
   * Compiles and keeps what chart `chart`'s export at `scale` draws with,
   * without drawing it (#795), so the next export compiles nothing.
   */
  prepareExport(chart: string, scale: number): Promise<void>;
  /** Drops the export pipelines the renderer keeps between exports (#795). */
  releaseExportPipelines(): void;
  pickPoint(chart: string, x: number, y: number, maxDistancePx: number): Promise<FiggyPointPick | null>;
  pickData(chart: string, x: number, y: number, maxDistancePx: number): Promise<FiggyDataPick | null>;
  /**
   * The rows of series `series` of chart `chart` drawn inside a region
   * (#684): `points` in canvas pixels as x, y pairs, two points a box's
   * corners, three or more a lasso (even-odd rule). Answers the selected
   * rows, ascending.
   */
  selectRegion(chart: string, series: string, points: Float32Array | number[], options?: FiggyRegionOptions): Promise<Uint32Array>;
  selectionDetails(chart: string): Promise<FiggySelectionDetails | null>;
  autoFitAll(chart: string, padding: number): Promise<void>;
  prewarmGpuPicking(chart: string): Promise<void>;
  prewarmAll(chart: string | null): Promise<void>;
  prewarmAllWithProgress(chart: string | null,
    onEvent: FiggyInitProgressCallback): Promise<void>;
  releaseUnusedGpuMemory(): Promise<FiggyGpuMemoryStatus>;
  /** Frees every chart and the device. */
  free(): void;
  [method: string]: unknown;
}

/** The wasm page class, re-exported. */
export { FiggyPage as RawFiggyPage } from "./pkg/figgy.js";
export declare function colorCycleCss(cycle: FiggyColorCycle): string[];
export declare function drawStyleModes(): string[];
export declare function drawStyleParamSpecs(mode: string): FiggyDrawStyleParamSpec[];

declare global {
  interface HTMLElementTagNameMap {
    "figgy-chart": FiggyChartElement;
  }
}

/** How `selectRegion` joins and stores its result (#684). */
export interface FiggyRegionOptions {
  /** How the found rows join `base`; "replace" by default. */
  mode?: "replace" | "add" | "subtract" | "intersect";
  /** The rows selected before, such as an earlier result. */
  base?: Uint32Array;
  /** A row set id that receives the result (`upsertRowSet`). */
  rowSet?: string;
}
