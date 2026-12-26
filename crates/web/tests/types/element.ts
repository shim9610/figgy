// The element's declarations used as a host uses them (#499), with the
// real outputs of `samples.ts` as arguments: `tsc --strict` must accept
// every call and refuse the forms the API removed.
import type { FiggyChartElement, FiggyPage } from "../../figgy-chart";
import type {
  FiggyConfig,
  FiggyCreateOptions,
  FiggyDataPick,
  FiggyInitProgressCallback,
  FiggyMonotonicUpdate,
  FiggySeriesConfig,
  FiggyTrackDock,
} from "../../figgy-types";
import {
  annotation_0,
  default_config,
  released_model_0_11_0_series_line,
  rich_text_from_tex,
  series_line,
} from "./samples";

declare const chart: FiggyChartElement;

export async function host(): Promise<void> {
  const element: FiggyChartElement | null = document.querySelector("figgy-chart");
  await element?.ready;
  chart.setConfig(default_config);
  const config: FiggyConfig = chart.getConfig();
  config.chart_title.text = rich_text_from_tex;
  chart.setConfig(config);
  const series: FiggySeriesConfig[] = [series_line, ...released_model_0_11_0_series_line];
  chart.setSeries(series);
  chart.setConfigJson(chart.getConfigJson());
  chart.setSeriesJson(chart.getSeriesJson());

  const id: string = chart.addAnnotation(annotation_0);
  chart.setAnnotation(id, annotation_0);
  chart.dragAnnotation(id, 4, 2);
  chart.selectAnnotation(id);
  chart.removeAnnotation(id);
  chart.removeAnnotation(chart.addCornerNote(rich_text_from_tex, "Bottom"));
  chart.setAnnotation(id, chart.convertAnnotationAnchor(annotation_0, "Data"));
  chart.addEventListener("figgy-init-progress", (event) => {
    if (event.detail.phase === "finished") console.info(event.detail.scope, event.detail.stage);
  });

  chart.setClearColor({ r: 1, g: 1, b: 1, a: 1 });
  chart.setBackground(null);
  chart.setSubplotArea(0, { x: 10, y: 10, width: 200, height: 120 });
  chart.setSubplotDock(0, { parent: "Parent", side: "Left", gap: 4, thickness: 24 });
  chart.setSubplotDock(1, { parent: { Subplot: 0 }, side: "Top", thickness: 12 });
  chart.setSubplotDock(0, null);
  const dock: FiggyTrackDock | null = chart.subplotDock(0);
  void dock;
  chart.applyAxisPreset("OpenOutward");
  chart.applyColorCycle("Tableau10");
  const lit: boolean = chart.applyPublication3d();
  void lit;
  chart.applyThemeTo("midnight", ["base", 0]);
  chart.configureStreaming({
    maxActiveCharts: 1,
    maxInFlightChunks: 2,
    maxColumnsPerChunk: 4,
    maxChunkInputBytes: 1 << 20,
    maxInFlightGpuBytes: 1 << 24,
  });
  const upload = chart.beginColumnUpload({ id: "x", length: 4, encoding: "f64", maxChunkBytes: 1024 });
  upload.push(0, new Float64Array(4));
  upload.commit();
  const source = { group: "daq", start: 0, interval: 1e-3, data: [new Float64Array(4)] };
  const update = chart.setMonotonic(source, "autoscale");
  chart.appendMonotonic({ group: "daq", data: [new Float64Array(2)] }, { sliding: true });
  const both: FiggyMonotonicUpdate[] = chart.setMonotonicGroups(
    [
      { group: "fast", start: 0, interval: 1e-3, data: [new Float64Array(4)] },
      { group: "slow", start: 0, interval: 0.1, data: [new Float32Array(2)] },
    ],
    "autoscale",
  );
  const bothRange: readonly [number, number] = both[0].x_range;
  void bothRange;
  chart.appendMonotonicGroups(
    [{ group: "fast", data: [new Float64Array(2)] }, { group: "slow", data: [new Float32Array(0)] }],
    { sliding: true },
  );
  const range: [number, number] = update.x_range;

  const hit: FiggyDataPick | null = await chart.pickData(10, 10, 6);
  if (hit?.kind === "histogram_bin") chart.pressRangeLink(hit.series_id, hit.bin_index, hit.extent_px);
  const point = await chart.pickPoint(10, 10, 8);
  if (point?.label_id) chart.pressValueLabel(point.label_id);
  chart.onPress(1, 2);
  chart.onMove(3, 4);
  chart.onRelease();
  for (const warning of chart.renderWarnings()) console.warn(warning.message, range);
  chart.addEventListener("figgy-plot-resize", (event) => chart.resizeMonotonic([source], event.detail.plotArea));

  // @ts-expect-error JSON text is not a config: the text form is setConfigJson.
  chart.setConfig("{}");
  // @ts-expect-error The line series shortcut is gone: setSeries takes any series.
  chart.addLineSeries("a", "x", "y", 2, "");
  // @ts-expect-error Annotations are addressed by id, not by index.
  chart.setAnnotation(0, annotation_0);
  // @ts-expect-error The clear colour is one colour object.
  chart.setClearColor(1, 1, 1, 1);
  // @ts-expect-error The subplot area is one rect object.
  chart.setSubplotArea(0, 10, 10, 200, 120);
  // @ts-expect-error A dock side is one of the four side names.
  chart.setSubplotDock(0, { parent: "Parent", side: "Up", thickness: 24 });
  // @ts-expect-error A preset is a name, not a number.
  chart.applyAxisPreset(0);
  const onProgress: FiggyInitProgressCallback = (event) => console.info(event.scope, event.stage, event.phase);
  const created: FiggyCreateOptions = { shaders: "full", onProgress };
  // @ts-expect-error The create options are camelCase: `onProgress`.
  const snake: FiggyCreateOptions = { shaders: "full", on_progress: onProgress };
  console.info(created, snake);
  // @ts-expect-error A corner note takes a note alignment name.
  chart.addCornerNote(rich_text_from_tex, "Middle");
  // @ts-expect-error An anchor kind is "Data" or "Ratio".
  chart.convertAnnotationAnchor(annotation_0, "Pixel");
}

declare const page: FiggyPage;
declare const canvas: HTMLCanvasElement;

// The page (#722): charts by id on one renderer, the long calls awaited.
export async function usePage(): Promise<void> {
  page.addChart("a", canvas);
  await page.firstFrameReady("a");
  const png: Uint8Array = await page.exportPng("a", 2);
  const pick = await page.pickPoint("a", 10, 20, 8);
  console.info(png.length, pick);
  const chart = page.chart("a");
  console.info(chart.id);
  // @ts-expect-error A page call takes the chart id first.
  await page.exportPng(2);
  page.removeChart("a");
}
