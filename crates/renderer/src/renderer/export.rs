//! PNG and RGBA export of charts and documents: scale limits, the export
//! render path and the per-panel draw storage it uses.

use super::*;
use crate::gpu_readback::{GpuReadback, ReadbackError};
pub use crate::vector_export::VECTOR_MARKS_CHUNK_BYTES;

/// Lower bound for export scale. 1.0 is screen-equivalent (96 DPI baseline,
/// `scale = dpi / 96`); 0.25 corresponds to ~24 DPI (thumbnails).
pub const MIN_EXPORT_SCALE: f32 = 0.25;

/// Convert DPI to a `scale` value relative to the 96 DPI baseline.
pub fn dpi_to_scale(dpi: f32) -> f32 {
    clamp_export_scale(dpi / 96.0)
}

/// Raise `scale` to at least [`MIN_EXPORT_SCALE`] (NaN and values at or
/// below zero become it). There is no upper bound: the scaled target must fit
/// the device's texture limit (`max_texture_dimension_2d`), and an export
/// past it fails with [`FiggyError::GpuResourceLimit`] before anything is
/// allocated.
pub fn clamp_export_scale(scale: f32) -> f32 {
    if scale.is_nan() || scale <= 0.0 {
        return MIN_EXPORT_SCALE;
    }
    scale.max(MIN_EXPORT_SCALE)
}

/// In-memory RGBA8 image (straight alpha).
pub struct RasterImage {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, row-major, channel order R, G, B, A.
    pub rgba: Vec<u8>,
}

/// Encode `img` as PNG bytes in memory. Saving to disk is the caller's job.
///
/// The bytes grow fallibly: an output the host cannot allocate is
/// [`FiggyError::StateAllocationFailed`], not an abort.
pub fn encode_png(img: &RasterImage) -> Result<Vec<u8>> {
    let mut buf = FallibleBytes(Vec::new());
    {
        let mut enc = png::Encoder::new(&mut buf, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| png_error("png header", e))?;
        writer
            .write_image_data(&img.rgba)
            .map_err(|e| png_error("png write", e))?;
    }
    Ok(buf.0)
}

/// PNG output bytes whose growth is fallible: a failed reservation is an
/// out-of-memory I/O error, which the encoder returns.
struct FallibleBytes(Vec<u8>);

impl std::io::Write for FallibleBytes {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0
            .try_reserve(data.len())
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::OutOfMemory, error))?;
        self.0.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn png_error(stage: &str, error: png::EncodingError) -> FiggyError {
    match error {
        png::EncodingError::IoError(io) if io.kind() == std::io::ErrorKind::OutOfMemory => {
            FiggyError::StateAllocationFailed {
                resource: "png export bytes",
                reason: io.to_string(),
            }
        }
        other => FiggyError::RasterWrapFailed {
            reason: format!("{stage}: {other}"),
        },
    }
}

/// Run an export inside native out-of-memory, validation and internal error
/// scopes, popped once it is done. An error the export returned itself is
/// reported first; otherwise any captured GPU error fails the export, since
/// an image rendered through a failed resource is not one to save. `gpu`
/// turns a captured error into the caller's error type. Every export uses
/// it, the radial chart's included (#160).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn native_export_scoped<T, E>(
    device: &wgpu::Device,
    work: impl std::future::Future<Output = std::result::Result<T, E>>,
    gpu: impl FnOnce(FiggyError) -> E,
) -> std::result::Result<T, E> {
    // wgpu 30's scope guards pop themselves on drop, so a cancelled export
    // cannot leave a scope on the device's stack for the next caller.
    let out_of_memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let rendered = work.await;
    // Popped in reverse push order, every one, before any is inspected.
    let internal = internal.pop().await;
    let validation = validation.pop().await;
    let out_of_memory = out_of_memory.pop().await;
    settle_export_scopes(rendered, [out_of_memory, validation, internal], gpu)
}

/// [`native_export_scoped`] for a blocking export: the same scopes around
/// `work`, popped at once.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native_export_scoped_blocking<T, E>(
    device: &wgpu::Device,
    work: impl FnOnce() -> std::result::Result<T, E>,
    gpu: impl FnOnce(FiggyError) -> E,
) -> std::result::Result<T, E> {
    let out_of_memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let rendered = work();
    // Popped in reverse push order, every one, before any is inspected.
    let internal = pop_scope_now(internal);
    let validation = pop_scope_now(validation);
    let out_of_memory = pop_scope_now(out_of_memory);
    let popped = match (out_of_memory, validation, internal) {
        (Ok(out_of_memory), Ok(validation), Ok(internal)) => [out_of_memory, validation, internal],
        (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => {
            drop(rendered);
            return Err(gpu(error));
        }
    };
    settle_export_scopes(rendered, popped, gpu)
}

/// An export's result after its scopes are popped: an error the export
/// returned itself first, then the first captured GPU error in
/// out-of-memory, validation, internal order.
#[cfg(not(target_arch = "wasm32"))]
fn settle_export_scopes<T, E>(
    rendered: std::result::Result<T, E>,
    popped: [Option<wgpu::Error>; 3],
    gpu: impl FnOnce(FiggyError) -> E,
) -> std::result::Result<T, E> {
    let rendered = rendered?;
    let [out_of_memory, validation, internal] = popped;
    match out_of_memory.or(validation).or(internal) {
        Some(error) => Err(gpu(gpu_error("figgy export", error))),
        None => Ok(rendered),
    }
}

/// Pop a native error scope without waiting (see
/// [`crate::gpu_readback::ready_now`]): a pop that is not ready is reported
/// as an internal error, never waited for.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pop_scope_now(scope: wgpu::ErrorScopeGuard) -> Result<Option<wgpu::Error>> {
    crate::gpu_readback::ready_now(scope.pop()).ok_or(FiggyError::internal(
        "a native wgpu error scope pops at once",
    ))
}

/// What an export renders: one panel or the whole layered document.
///
/// The panel export of a layered document draws its base panel only (with
/// the group data area); for a document without overlays or subplots the two
/// produce byte-identical images. Vector exports (SVG, PDF) render the whole
/// document. A radial chart has one panel, so both scopes are the same there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ExportScope {
    Panel,
    Document,
}

/// How an export renders: its [`ExportScope`], its `scale` and its
/// background.
///
/// - `scale` multiplies the logical size; fonts, line widths and margins
///   scale with it. It is raised to at least [`MIN_EXPORT_SCALE`]; past the
///   device's texture limit the export fails with
///   [`FiggyError::GpuResourceLimit`].
/// - `clear` is the background, fully transparent by default. A vector
///   export draws it as a rectangle under everything.
/// - `vector_data` is how an SVG or PDF export writes the data layer
///   ([`VectorData`]); the raster exports do not read it.
/// - `text` is how an SVG or PDF export writes text ([`VectorText`]); the
///   raster exports do not read it.
/// - `paper` is the size an SVG or PDF page has on paper ([`PaperSize`],
///   #904); `None`, the default, is the logical size at 1 px = 0.75 pt.
///   The raster exports do not read it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ExportOptions {
    pub scope: ExportScope,
    pub scale: f32,
    pub clear: crate::color::Color,
    pub vector_data: VectorData,
    pub text: VectorText,
    pub paper: Option<PaperSize>,
}

/// The size of an SVG or PDF export on paper (#904), in points (1/72 in).
///
/// A PDF's `MediaBox` is this size; an SVG's `width` and `height` are, in
/// `pt`, and its `viewBox` stays the export's physical pixels. The chart
/// is scaled uniformly to fit the paper and centred on it: a paper of
/// another aspect than the chart leaves the rest of the page empty, and
/// the chart is never stretched or cut (an SVG viewer places a `viewBox`
/// the same way, `preserveAspectRatio="xMidYMid meet"`). A width or height
/// that is not finite or not above zero fails the export with
/// [`FiggyError::InvalidPaperSize`] before anything is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaperSize {
    width: f32,
    height: Option<f32>,
}

impl PaperSize {
    /// Points in a millimetre: 72 / 25.4.
    const POINTS_PER_MM: f32 = 72.0 / 25.4;

    /// `width` by `height` points.
    pub fn points(width: f32, height: f32) -> Self {
        Self {
            width,
            height: Some(height),
        }
    }

    /// `width` by `height` millimetres.
    pub fn millimetres(width: f32, height: f32) -> Self {
        Self::points(width * Self::POINTS_PER_MM, height * Self::POINTS_PER_MM)
    }

    /// `width` points wide, as tall as the chart's aspect makes it: a
    /// journal's column width.
    pub fn width_points(width: f32) -> Self {
        Self {
            width,
            height: None,
        }
    }

    /// `width` millimetres wide, as tall as the chart's aspect makes it.
    pub fn width_millimetres(width: f32) -> Self {
        Self::width_points(width * Self::POINTS_PER_MM)
    }

    /// The width in points.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// The height in points, or `None` when it follows the chart's aspect.
    pub fn height(&self) -> Option<f32> {
        self.height
    }
}

/// How a vector export writes text (#793).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum VectorText {
    /// Each glyph as its outline path: the bytes every earlier release
    /// wrote. The file needs no font, and its text cannot be selected.
    #[default]
    Outlines,
    /// Each glyph of a text label as text in the face it is drawn with, at
    /// the pen the layout computed, so a reader selects, searches and
    /// copies it; needs the `vector-text` feature. A PDF embeds each face
    /// as a subset of the glyphs it draws with a `ToUnicode` map, whatever
    /// `embed_fonts` says (a reader has no other way to find the face). An
    /// SVG writes `<text>` runs with an `x` and a `y` per character, the
    /// faces embedded as web fonts with `embed_fonts` and named by family
    /// without it. Embedding a face whose licence forbids it fails the
    /// export with
    /// [`FiggyError::FontEmbeddingRestricted`](crate::FiggyError::FontEmbeddingRestricted).
    /// Glyphs a formula's math layout assembles (stretched delimiters,
    /// radicals) stay outlines.
    Text { embed_fonts: bool },
}

/// How a vector export writes the data the GPU draws (#752).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum VectorData {
    /// Each panel group's data as an embedded image of the pixels the PNG
    /// export draws: every chart, the bytes every earlier release wrote.
    #[default]
    Image,
    /// The data marks as vector content, placed and styled on the GPU by
    /// the draw's own shader code and read back in chunks of
    /// [`VECTOR_MARKS_CHUNK_BYTES`], in the SVG and the PDF export alike
    /// (the PDF since #752's phase 6); the series that can be
    /// written this way are listed in `USAGE.md`, and a document with any
    /// other series fails with [`FiggyError::VectorDataUnsupported`]
    /// instead of falling back to an image. A radial chart's export fails
    /// the same way (#792): its slices are an image.
    Marks,
}

impl ExportOptions {
    /// The transparent background every export starts from.
    const TRANSPARENT: crate::color::Color = crate::color::Color::new(0.0, 0.0, 0.0, 0.0);

    /// One panel at `scale`, on a transparent background.
    pub fn panel(scale: f32) -> Self {
        Self {
            scope: ExportScope::Panel,
            scale,
            clear: Self::TRANSPARENT,
            vector_data: VectorData::Image,
            text: VectorText::Outlines,
            paper: None,
        }
    }

    /// The whole document at `scale`, on a transparent background.
    pub fn document(scale: f32) -> Self {
        Self {
            scope: ExportScope::Document,
            scale,
            clear: Self::TRANSPARENT,
            vector_data: VectorData::Image,
            text: VectorText::Outlines,
            paper: None,
        }
    }

    /// These options over a background of `clear`.
    pub fn with_clear(self, clear: crate::color::Color) -> Self {
        Self { clear, ..self }
    }

    /// These options with another scope.
    pub fn with_scope(self, scope: ExportScope) -> Self {
        Self { scope, ..self }
    }

    /// These options at another scale.
    pub fn with_scale(self, scale: f32) -> Self {
        Self { scale, ..self }
    }

    /// These options writing the data layer of a vector export as
    /// `vector_data` (#752).
    pub fn with_vector_data(self, vector_data: VectorData) -> Self {
        Self {
            vector_data,
            ..self
        }
    }

    /// These options with text written as `text` says (#793).
    pub fn with_text(self, text: VectorText) -> Self {
        Self { text, ..self }
    }

    /// These options with an SVG or PDF page of `paper`'s size (#904).
    pub fn with_paper(self, paper: PaperSize) -> Self {
        Self {
            paper: Some(paper),
            ..self
        }
    }
}

/// The chart an export renders: a chart the caller holds, or one registered
/// with the renderer.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum ExportSource<'a> {
    /// A chart and its series as the caller holds them.
    Chart {
        chart: &'a Chart,
        series: &'a [SeriesConfig],
    },
    /// A chart registered with [`Renderer::register_chart`]: its stored
    /// config and series, as they are serialized (not its display placement).
    Registered(ChartId),
    /// A monotonic chart (#271), with the sources of its groups: an export
    /// whose x-to-pixel mapping differs from the one the groups' envelopes
    /// were built for (a 2x export, or a 1x export of a chart displayed at
    /// another scale) reduces each group from its source at the export's
    /// mapping, into envelopes that live for the export only. A series
    /// whose envelope already matches is drawn from it (an export at the
    /// screen's mapping takes `&[]`). Without its group's source here, such
    /// a series fails the export with [`FiggyError::MonotonicSourceRequired`].
    /// With the `monotonic` feature (#620).
    #[cfg(feature = "monotonic")]
    Monotonic {
        chart: crate::renderer::MonotonicChartId,
        monotonic: &'a [crate::renderer::MonotonicGroupRef<'a>],
    },
}

impl<'a> ExportSource<'a> {
    /// [`Self::Chart`].
    pub fn chart(chart: &'a Chart, series: &'a [SeriesConfig]) -> Self {
        Self::Chart { chart, series }
    }
}

/// `config` scaled by the (clamped) export `scale` and placed at the origin
/// of the export target, as [`Renderer::prepare_export_frame`] draws it: the
/// whole document, or the parent's area alone for a panel export.
/// The size in physical pixels of the target an export of `config` at
/// `scale` (already clamped) renders into: the whole document, or the
/// parent's chart area for a panel export.
fn export_target_size(config: &Config, scale: f32, scope: ExportScope) -> (u32, u32) {
    let orig = match scope {
        ExportScope::Document => config.document_area(),
        ExportScope::Panel => config.chart_area.0,
    };
    let w = ((orig.width as f32) * scale).round().max(1.0) as u32;
    let h = ((orig.height as f32) * scale).round().max(1.0) as u32;
    (w, h)
}

/// [`export_target_size`] at the export's requested `scale`, clamped as the
/// export clamps it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn export_size(config: &Config, scale: f32, scope: ExportScope) -> (u32, u32) {
    export_target_size(config, clamp_export_scale(scale), scope)
}

/// The descriptor of an export's one-sample target, which the readback
/// copies from: what the export creates, and what a browser export fits
/// before it draws (#862).
fn export_target_descriptor(width: u32, height: u32) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("figgy export target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: EXPORT_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    }
}

/// `error`, the failure to create an export target of `width x height`
/// pixels at `samples` samples, with that size in its reason, so a host can
/// propose a lower resolution (#862). Other errors are returned as they
/// are.
fn with_export_target_size(error: FiggyError, width: u32, height: u32, samples: u32) -> FiggyError {
    match error {
        FiggyError::GpuResourceAllocationFailed { resource, reason } => {
            FiggyError::GpuResourceAllocationFailed {
                resource,
                reason: export_target_reason(width, height, samples, &reason),
            }
        }
        other => other,
    }
}

/// The reason of a refused export target: its size, its sample count and
/// its bytes, then what the device said.
fn export_target_reason(width: u32, height: u32, samples: u32, reason: &str) -> String {
    let bytes = u64::from(width) * u64::from(height) * 4 * u64::from(samples);
    format!(
        "an export target of {width} x {height} pixels at {samples} sample(s), {} MB: {reason}",
        bytes.div_ceil(1_000_000)
    )
}

/// The sample count a browser export found its target can hold at one
/// size, or why even one sample did not fit (#862). A browser learns that
/// a texture could not be created only when the error scope around it
/// resolves, later than the call; the export therefore fits its targets in
/// its readiness step ([`ExportReadiness`]), where it can wait, and draws
/// with what this records.
#[cfg(target_arch = "wasm32")]
pub(crate) struct ExportFit {
    size: (u32, u32),
    samples: std::result::Result<u32, String>,
}

/// The renderer's record of the last export size fitted, shared with the
/// readiness step that writes it. Browser only: one thread, no lock.
#[cfg(target_arch = "wasm32")]
pub(crate) type ExportFitSlot = std::rc::Rc<std::cell::Cell<Option<ExportFit>>>;

/// The fit of one export size, run by [`ExportReadiness::ready`]: create the
/// one-sample target, then the multisampled one beside it, each through
/// awaited error scopes; destroy both and record the sample count that fit.
#[cfg(target_arch = "wasm32")]
struct ExportFitProbe {
    device: wgpu::Device,
    size: (u32, u32),
    /// The sample count the export prefers.
    samples: u32,
    slot: ExportFitSlot,
}

#[cfg(target_arch = "wasm32")]
impl ExportFitProbe {
    async fn run(self) {
        let (width, height) = self.size;
        let device = &self.device;
        let single = export_target_descriptor(width, height);
        let created = gpu_checked_awaited(device, "figgy export target", || {
            device.create_texture(&single)
        })
        .await;
        let samples = match created {
            Err(error) => Err(match error {
                FiggyError::GpuResourceAllocationFailed { reason, .. }
                | FiggyError::GpuValidation { reason, .. } => reason,
                other => other.to_string(),
            }),
            Ok(target) => {
                let samples = if self.samples > 1 {
                    let desc = msaa_target_descriptor(
                        "figgy export msaa target",
                        width,
                        height,
                        EXPORT_FORMAT,
                        self.samples,
                    );
                    match gpu_checked_awaited(device, "figgy export msaa target", || {
                        device.create_texture(&desc)
                    })
                    .await
                    {
                        Ok(msaa) => {
                            msaa.destroy();
                            self.samples
                        }
                        // The multisampled target does not fit beside the
                        // target: the export draws with one sample, as the
                        // native export falls back at once.
                        Err(_) => 1,
                    }
                } else {
                    1
                };
                target.destroy();
                Ok(samples)
            }
        };
        self.slot.set(Some(ExportFit {
            size: self.size,
            samples,
        }));
    }
}

/// Fails with [`FiggyError::GpuResourceLimit`] when the export target of
/// `config` at `scale` (already clamped) is past the device's texture limit.
/// Every export checks it before it allocates anything: a monotonic
/// export before it reduces or uploads its transient envelopes (#469).
fn validate_export_extent(
    caps: RendererDeviceCaps,
    config: &Config,
    scale: f32,
    scope: ExportScope,
) -> Result<()> {
    let (w, h) = export_target_size(config, scale, scope);
    validate_texture_extent(caps, "figgy export target dimension", w, h)
}

pub(super) fn export_placed_config(config: &Config, scale: f32, scope: ExportScope) -> Config {
    let (width, height) = export_target_size(config, scale, scope);
    let target = Rect {
        x: 0,
        y: 0,
        width,
        height,
    };
    match scope {
        ExportScope::Document => place_document(config, scale, target),
        ExportScope::Panel => {
            let mut panel = config.scaled(scale);
            let parent = panel.chart_area.0;
            panel.translate_areas(-i64::from(parent.x), -i64::from(parent.y));
            panel.chart_area = crate::layout::ChartArea(target);
            panel
        }
    }
}

/// Keeps, of `panels` (one per panel `document` draws as, in
/// [`Config::panel_layers`] order), the ones a panel export draws: the base
/// panel and the panels of the line offset members it scales, which are
/// its own series drawn shifted. Overlay and subplot panels, and the
/// members an overlay scales, are left out. Before, only the first panel
/// was kept, so a panel export of a chart with line offsets drew none of
/// its members (#681).
fn retain_base_panels<T>(panels: &mut Vec<T>, document: &Config) {
    let layers = document.panel_layers();
    let mut index = 0;
    panels.retain(|_| {
        let keep = index == 0 || layers.get(index) == Some(&crate::LayerRef::Base);
        index += 1;
        keep
    });
}

/// Owned storage for the internal panels of a prepare or export call: the
/// expanded configs and each panel's slice of the series, so the per-panel
/// `PanelDraw`s can borrow from one place. Expansion copies configuration
/// only; the series entries are the caller's references.
///
/// Only layered items are materialized here; a single-layer item is drawn
/// through the caller's own references, so a frame without overlays
/// allocates nothing for expansion.
pub(super) struct PanelDrawStorage<'a> {
    pub(super) configs: Vec<Config>,
    pub(super) series: Vec<Vec<Series<'a>>>,
    pub(super) views: Vec<&'a ChartView>,
    /// Panels per layered source item, in source order.
    pub(super) counts: Vec<usize>,
}

impl<'a> PanelDrawStorage<'a> {
    pub(super) fn expand(items: &[PanelDraw<'a>]) -> Result<Self> {
        let mut configs = Vec::new();
        let mut series = Vec::new();
        let mut views = Vec::new();
        let mut counts = Vec::new();
        for item in items {
            if !is_layered(item.chart_config) {
                continue;
            }
            let panels = expand_for_render(item.chart_config)?;
            let panel_views = layer_views(item.view, panels.len())?;
            let mut partition: Vec<Vec<Series<'a>>> = vec![Vec::new(); panels.len()];
            for entry in item.series {
                let index =
                    series_panel_index(item.chart_config, panels.len(), &entry.config.series_id);
                partition[index].push(*entry);
            }
            counts.push(panels.len());
            configs.extend(panels);
            series.extend(partition);
            views.extend(panel_views);
        }
        Ok(Self {
            configs,
            series,
            views,
            counts,
        })
    }

    /// The per-panel draw items of `source` (the items `expand` was given),
    /// in source order: a single-layer item as it is, a layered item as its
    /// expanded panels.
    pub(super) fn items<'s>(&'s self, source: &'s [PanelDraw<'a>]) -> Result<Vec<PanelDraw<'s>>> {
        let mut out = Vec::with_capacity(source.len() + self.configs.len());
        let mut counts = self.counts.iter();
        let mut next = 0;
        for item in source {
            if !is_layered(item.chart_config) {
                out.push(PanelDraw {
                    view: item.view,
                    chart_config: item.chart_config,
                    series: item.series,
                    bar_slots: item.bar_slots,
                });
                continue;
            }
            let count = *counts
                .next()
                .ok_or(FiggyError::internal("one count per layered item"))?;
            for index in next..next + count {
                out.push(PanelDraw {
                    view: self.views[index],
                    chart_config: &self.configs[index],
                    series: &self.series[index],
                    // The panels' bars count across the chart's layers
                    // (#770) from the item's whole series list.
                    bar_slots: BarSlotScope::Drawn(item.chart_config, item.series),
                });
            }
            next += count;
        }
        Ok(out)
    }
}

impl PanelDrawStorage<'_> {
    /// Panels per source item, in source order (1 for a single-layer item).
    pub(super) fn group_sizes(&self, source: &[PanelDraw<'_>]) -> Result<Vec<usize>> {
        let mut counts = self.counts.iter();
        source
            .iter()
            .map(|item| {
                if !is_layered(item.chart_config) {
                    Ok(1)
                } else {
                    counts
                        .next()
                        .copied()
                        .ok_or(FiggyError::internal("one count per layered item"))
                }
            })
            .collect()
    }
}

/// What [`Renderer::prepare_export_frame`] builds for one export: its panels'
/// prepared draws and the target they render into, with every resource
/// those draws read kept alive until the export ends.
pub(crate) struct ExportFrame {
    /// The target size in physical pixels.
    pub(crate) size: (u32, u32),
    /// The exported area's size in logical pixels.
    pub(crate) logical: (u32, u32),
    /// The export's scale, clamped: physical pixels per logical pixel.
    pub(crate) scale: f32,
    /// The scaled document, placed at the target's origin.
    pub(crate) chart: Chart,
    /// The expanded panels of a layered document; empty for a single-layer
    /// one, whose only panel is `chart`'s config.
    panel_configs: Vec<Config>,
    /// One prepared draw per panel, in panel order.
    pub(super) items: Vec<PreparedItem>,
    target: std::sync::Arc<TrackedTexture>,
    msaa: Option<MsaaTarget>,
    _view: ChartView,
    _styles: Vec<ChartStyle>,
    #[cfg(target_arch = "wasm32")]
    browser_scopes: Option<BrowserErrorScopes>,
}

impl ExportFrame {
    /// Every panel's config in the scaled document's frame, in panel order:
    /// the order of [`Self::paint_export`]'s panel indices.
    pub(crate) fn panels(&self) -> &[Config] {
        if self.panel_configs.is_empty() {
            std::slice::from_ref(self.chart.config())
        } else {
            &self.panel_configs
        }
    }

    /// The rects panel `index`'s data slot is drawn in (its data area, or
    /// one rect per piece of a broken axis), as the frame scissors them.
    pub(crate) fn data_pieces(&self, index: usize) -> &[Rect] {
        self.items
            .get(index)
            .map_or(&[], |item| item.data_pieces.rects())
    }
}

impl Renderer {
    /// Test support (#1028): draw every line through its pieces' own
    /// blending, as before lines were drawn as one shape, on screen and in
    /// PNG exports. The SVG and PDF exports write a line's pieces as separate
    /// paths, so a test compares a translucent line's vector picture with the
    /// PNG drawn this way.
    #[cfg(any(test, feature = "test-internals"))]
    #[doc(hidden)]
    pub fn draw_lines_as_pieces_for_test(&mut self, pieces: bool) {
        self.pipelines.line_shapes_off = pieces;
    }

    /// Render `source` offscreen and read it back as straight-alpha RGBA8
    /// (#160): the panel or the document by `options.scope`, at
    /// `options.scale × ` its logical size, over `options.clear`.
    ///
    /// A series with a streamed source is rejected. On native the bundle's
    /// poll thread completes the readback (see [`RendererDevice::new`]);
    /// `Self::export_rgba_blocking` waits on the caller's thread instead. `&mut self` for the prepare phase
    /// (arc prefixes); the export's styled pipelines live in a per-call set.
    /// Encoding is the caller's: [`encode_png`] or [`Self::export_png`].
    pub async fn export_rgba(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<RasterImage> {
        match source {
            ExportSource::Chart { chart, series } => {
                self.export_rgba_with_clear_scoped(
                    chart,
                    series,
                    options.scale,
                    options.clear,
                    options.scope,
                )
                .await
            }
            ExportSource::Registered(id) => {
                let (chart, series) = self.registered_export_state(id)?;
                self.export_rgba_with_clear_scoped(
                    &chart,
                    &series,
                    options.scale,
                    options.clear,
                    options.scope,
                )
                .await
            }
            #[cfg(feature = "monotonic")]
            ExportSource::Monotonic { chart, monotonic } => {
                let (chart, series, transient) =
                    self.registered_export_with(chart.0, monotonic, options.scale, options.scope)?;
                let result = self
                    .export_rgba_with_clear_scoped(
                        &chart,
                        &series,
                        options.scale,
                        options.clear,
                        options.scope,
                    )
                    .await;
                self.end_monotonic_export(&transient);
                result
            }
        }
    }

    /// Compile and keep what an export of `source` with `options` draws
    /// with, without drawing it (#795): the export target's pipelines (and
    /// in a browser the background compiles the export waits for), so the
    /// export that follows, for example after a host's export dialog,
    /// compiles nothing. It builds the export's views, styles and target as
    /// the export does and drops them; the pipelines stay with the renderer
    /// until [`Self::release_export_pipelines`] or a change of shader set.
    /// A streamed series is rejected as by the export.
    pub async fn prepare_export(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<()> {
        loop {
            match self.begin_prepare_export(source, options)? {
                Some(readiness) => readiness.ready().await,
                None => return Ok(()),
            }
        }
    }

    /// [`Self::prepare_export`] in steps (#722): `None` once the export's
    /// pipelines are prepared, or, in a browser, the compiles it still
    /// waits for: await [`ExportReadiness::ready`] and call again. Never
    /// waits on native.
    pub fn begin_prepare_export(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<Option<ExportReadiness>> {
        match source {
            ExportSource::Chart { chart, series } => {
                self.begin_prepare_export_of(chart, series, options)
            }
            ExportSource::Registered(id) => {
                let (chart, series) = self.registered_export_state(id)?;
                self.begin_prepare_export_of(&chart, &series, options)
            }
            #[cfg(feature = "monotonic")]
            ExportSource::Monotonic { chart, monotonic } => {
                #[cfg(target_arch = "wasm32")]
                if let Some(readiness) =
                    self.export_readiness(chart.0, options.scale, options.scope)?
                {
                    return Ok(Some(readiness));
                }
                let (chart, series, transient) =
                    self.registered_export_with(chart.0, monotonic, options.scale, options.scope)?;
                let result = self.begin_prepare_export_of(&chart, &series, options);
                self.end_monotonic_export(&transient);
                result
            }
        }
    }

    /// Drop the export target's pipelines the renderer keeps between
    /// exports (#795). The next export compiles them again; nothing else
    /// changes.
    pub fn release_export_pipelines(&mut self) {
        self.export_pipelines = None;
    }

    fn begin_prepare_export_of(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        options: ExportOptions,
    ) -> Result<Option<ExportReadiness>> {
        self.export_begin(series)?;
        #[cfg(target_arch = "wasm32")]
        {
            self.admit_shaders(config_shader_set(chart.config()));
            let size = export_size(chart.config(), options.scale, options.scope);
            if let Some(readiness) = self.schedule_export_compiles(size) {
                return Ok(Some(readiness));
            }
        }
        // Options asking for marks are a vector export's, which draws no
        // line coverage (#1028).
        let prepare = |renderer: &mut Self| {
            renderer
                .prepare_export_frame_with(
                    chart,
                    series,
                    options.scale,
                    options.scope,
                    options.vector_data == VectorData::Marks,
                )
                .map(drop)
        };
        #[cfg(target_arch = "wasm32")]
        let prepared = prepare(self);
        #[cfg(not(target_arch = "wasm32"))]
        let prepared = {
            let device = self.device.clone();
            native_export_scoped_blocking(&device, || prepare(self), std::convert::identity)
        };
        self.export_end(prepared).map(|()| None)
    }

    /// [`Self::export_rgba`] in two halves (#722): draw and submit the
    /// export now, and return a ticket that reads it back without
    /// borrowing the renderer, so a host that shares one renderer between
    /// several charts keeps drawing the others while the image is read.
    ///
    /// In a browser the export first waits for its background compiles:
    /// while any is still compiling this returns
    /// [`ExportStep::NotReady`]; await it and call again. The image the
    /// ticket resolves to is the one `export_rgba` returns.
    pub fn begin_export_rgba(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<ExportStep> {
        match source {
            ExportSource::Chart { chart, series } => {
                self.begin_export_rgba_scoped(chart, series, options)
            }
            ExportSource::Registered(id) => {
                let (chart, series) = self.registered_export_state(id)?;
                self.begin_export_rgba_scoped(&chart, &series, options)
            }
            #[cfg(feature = "monotonic")]
            ExportSource::Monotonic { chart, monotonic } => {
                // Wait for the compiles before the transient envelopes are
                // built, so a step that is not ready leaves nothing behind.
                #[cfg(target_arch = "wasm32")]
                if let Some(readiness) =
                    self.export_readiness(chart.0, options.scale, options.scope)?
                {
                    return Ok(ExportStep::NotReady(readiness));
                }
                let (chart, series, transient) =
                    self.registered_export_with(chart.0, monotonic, options.scale, options.scope)?;
                // Submitted work reads the envelopes in queue order, so
                // they may go as soon as the export is submitted.
                let result = self.begin_export_rgba_scoped(&chart, &series, options);
                self.end_monotonic_export(&transient);
                result
            }
        }
    }

    /// The compiles a registered chart's export waits for, if any.
    #[cfg(target_arch = "wasm32")]
    fn export_readiness(
        &mut self,
        id: ChartId,
        scale: f32,
        scope: ExportScope,
    ) -> Result<Option<ExportReadiness>> {
        let config = &self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?
            .config;
        let needed = config_shader_set(config);
        let size = export_size(config, scale, scope);
        self.admit_shaders(needed);
        Ok(self.schedule_export_compiles(size))
    }

    fn begin_export_rgba_scoped(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        options: ExportOptions,
    ) -> Result<ExportStep> {
        self.export_begin(series)?;
        #[cfg(target_arch = "wasm32")]
        {
            self.admit_shaders(config_shader_set(chart.config()));
            let size = export_size(chart.config(), options.scale, options.scope);
            if let Some(readiness) = self.schedule_export_compiles(size) {
                return Ok(ExportStep::NotReady(readiness));
            }
        }
        // The ticket keeps the target: dropping its tracked owner destroys
        // the texture the readback copies from.
        let draw =
            |renderer: &mut Self| -> Result<(ExportReadback, std::sync::Arc<TrackedTexture>)> {
                let mut frame =
                    renderer.prepare_export_frame(chart, series, options.scale, options.scope)?;
                let panels = 0..frame.items.len();
                let readback =
                    renderer.paint_export_draw(&mut frame, panels, true, options.clear, &|_| {
                        super::composite::DataSteps::ALL
                    })?;
                Ok((readback, frame.target))
            };
        #[cfg(target_arch = "wasm32")]
        let drawn = draw(self).map(|(mut readback, target)| {
            // Popped before returning to JS, so the scopes do not stay on
            // the device's stack while another chart draws.
            let pending = readback
                .draw_scopes
                .take()
                .map(BrowserErrorScopes::request_all);
            (readback, target, pending)
        });
        #[cfg(not(target_arch = "wasm32"))]
        let drawn = {
            let device = self.device.clone();
            native_export_scoped_blocking(&device, || draw(self), std::convert::identity)
        };
        // The draw is submitted: what it retired goes once the queue is
        // past it, as at the end of `export_rgba`.
        self.retire_outside_frame();
        #[cfg(target_arch = "wasm32")]
        let (readback, target, draw) = drawn?;
        #[cfg(not(target_arch = "wasm32"))]
        let (readback, target) = drawn?;
        Ok(ExportStep::Submitted(self.export_ticket(
            readback,
            target,
            #[cfg(target_arch = "wasm32")]
            draw,
        )))
    }

    /// [`Self::export_svg`] in steps (#722): each data image is drawn and
    /// submitted by one step, read back through its [`ExportTicket`]
    /// without borrowing the renderer, and handed to
    /// [`Self::continue_vector_export`], which writes it and takes the next
    /// step. The document is the one `export_svg` writes.
    ///
    /// The export reads the columns as they were when it began: a column
    /// upload or a pool relocation between two steps fails the next step
    /// with [`FiggyError::StaleStateToken`], and the host begins again.
    pub fn begin_export_svg(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<VectorExportStep> {
        self.begin_vector_export(false, source, options)
    }

    /// [`Self::begin_export_svg`] for [`Self::export_pdf`]'s document.
    pub fn begin_export_pdf(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<VectorExportStep> {
        self.begin_vector_export(true, source, options)
    }

    /// Write the image the last step of `export` submitted, then take the
    /// next step (#722). `image` is what that step's ticket resolved to.
    pub fn continue_vector_export(
        &mut self,
        export: VectorExport,
        image: RasterImage,
    ) -> Result<VectorExportStep> {
        let mut job = match export.0 {
            VectorJob::Chart(job) => job,
            #[cfg(feature = "radial")]
            VectorJob::Radial(_) => {
                return Err(FiggyError::StaleStateToken {
                    reason: "a radial chart's vector export continues on its radial chart".into(),
                });
            }
        };
        let written = if job.stamp != self.vector_export_stamp() {
            Err(FiggyError::StaleStateToken {
                reason: "columns were uploaded or moved during a vector export".into(),
            })
        } else {
            match job.pending.take() {
                Some(area) => {
                    crate::vector_export::DocumentWriter::write_image(job.out.out(), area, image)
                }
                None => Err(FiggyError::StaleStateToken {
                    reason: "the vector export step submitted no image".into(),
                }),
            }
        };
        match written {
            Ok(()) => self.vector_export_step(job),
            Err(error) => {
                self.end_monotonic_export(&job.transient);
                Err(error)
            }
        }
    }

    /// Write the chunk of data marks the last step of `export` submitted,
    /// then take the next step (#752). `marks` is what that step's ticket
    /// resolved to.
    pub fn continue_vector_export_marks(
        &mut self,
        export: VectorExport,
        marks: VectorMarks,
    ) -> Result<VectorExportStep> {
        let mut job = match export.0 {
            VectorJob::Chart(job) => job,
            #[cfg(feature = "radial")]
            VectorJob::Radial(_) => {
                return Err(FiggyError::StaleStateToken {
                    reason: "a radial chart's vector export writes no data marks".into(),
                });
            }
        };
        let written = if job.stamp != self.vector_export_stamp() {
            Err(FiggyError::StaleStateToken {
                reason: "columns were uploaded or moved during a vector export".into(),
            })
        } else if !std::mem::take(&mut job.marks_pending) {
            Err(FiggyError::StaleStateToken {
                reason: "the vector export step submitted no data marks".into(),
            })
        } else {
            marks.0.write(job.out.out())
        };
        match written {
            Ok(()) => self.vector_export_step(job),
            Err(error) => {
                self.end_monotonic_export(&job.transient);
                Err(error)
            }
        }
    }

    /// Abandon a stepped vector export and release what it holds (a
    /// monotonic chart's transient envelopes).
    pub fn cancel_vector_export(&mut self, export: VectorExport) {
        match export.0 {
            VectorJob::Chart(job) => self.end_monotonic_export(&job.transient),
            // A radial export holds nothing in the renderer.
            #[cfg(feature = "radial")]
            VectorJob::Radial(_) => {}
        }
    }

    fn begin_vector_export(
        &mut self,
        pdf: bool,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<VectorExportStep> {
        check_vector_scope(options)?;
        // Wait for the compiles before anything is built, so a step that is
        // not ready leaves nothing behind.
        #[cfg(target_arch = "wasm32")]
        {
            let readiness = match &source {
                ExportSource::Chart { chart, .. } => {
                    self.admit_shaders(config_shader_set(chart.config()));
                    self.schedule_export_compiles(export_size(
                        chart.config(),
                        options.scale,
                        ExportScope::Document,
                    ))
                }
                ExportSource::Registered(id) => {
                    self.export_readiness(*id, options.scale, ExportScope::Document)?
                }
                #[cfg(feature = "monotonic")]
                ExportSource::Monotonic { chart, .. } => {
                    self.export_readiness(chart.0, options.scale, ExportScope::Document)?
                }
            };
            if let Some(readiness) = readiness {
                return Ok(VectorExportStep::NotReady(readiness));
            }
        }
        // Configuration only is copied (rule 2): the steps prepare through
        // `&mut self`, so the job cannot borrow the registry.
        let (chart, series, transient) = match source {
            ExportSource::Chart { chart, series } => (
                Chart::stored(chart.config().clone()),
                series.to_vec(),
                Vec::new(),
            ),
            ExportSource::Registered(id) => {
                let (chart, series) = self.registered_export_state(id)?;
                (chart, series, Vec::new())
            }
            #[cfg(feature = "monotonic")]
            ExportSource::Monotonic { chart, monotonic } => self.registered_export_with(
                chart.0,
                monotonic,
                options.scale,
                ExportScope::Document,
            )?,
        };
        let prepare = |renderer: &mut Self| {
            renderer.export_begin(&series)?;
            let frame = renderer.prepare_export_frame_with(
                &chart,
                &series,
                options.scale,
                ExportScope::Document,
                options.vector_data == VectorData::Marks,
            )?;
            let marks = check_vector_data(&frame, &series, options)?;
            let buffers = match marks {
                true => {
                    renderer.ensure_vector_emit(super::vector_marks::EmitFamilies::of(&frame))?;
                    Some(renderer.marks_buffers()?)
                }
                false => None,
            };
            let out = crate::vector_export::VectorFileOut::create(
                pdf,
                &frame,
                options.clear,
                options.text,
                options.paper,
            )?;
            Ok((frame, out, buffers))
        };
        #[cfg(target_arch = "wasm32")]
        let begun = prepare(self);
        #[cfg(not(target_arch = "wasm32"))]
        let begun = {
            let device = self.device.clone();
            native_export_scoped_blocking(&device, || prepare(self), std::convert::identity)
        };
        let (frame, out, marks_buffers) = match begun {
            Ok(begun) => begun,
            Err(error) => {
                self.end_monotonic_export(&transient);
                return Err(error);
            }
        };
        let job = Box::new(VectorExportJob {
            frame,
            writer: crate::vector_export::DocumentWriter::new().with_marks(marks_buffers.is_some()),
            out,
            series,
            pending: None,
            marks: None,
            marks_buffers,
            marks_pending: false,
            stamp: self.vector_export_stamp(),
            transient,
        });
        self.vector_export_step(job)
    }

    /// What a vector export's frame was prepared against: the pool's
    /// uploads and layout, and the target pipelines. Generations, never
    /// identities ("Identity and staleness checks").
    fn vector_export_stamp(&self) -> [u64; 3] {
        [
            self.pool.allocation_epoch_counter(),
            self.pool.layout_generation(),
            self.target_pipeline_generation,
        ]
    }

    /// Write passes up to the next data image and submit it, or finish the
    /// file once every pass is written.
    fn vector_export_step(&mut self, mut job: Box<VectorExportJob>) -> Result<VectorExportStep> {
        let drawn = self.vector_export_draw(&mut job);
        // The draw is submitted: what it retired goes once the queue is
        // past it, as at the end of an export.
        self.retire_outside_frame();
        match drawn {
            Ok(Some(VectorTicket::Image(ticket))) => Ok(VectorExportStep::Image(
                VectorExport(VectorJob::Chart(job)),
                ticket,
            )),
            Ok(Some(VectorTicket::Marks(ticket))) => Ok(VectorExportStep::Marks(
                VectorExport(VectorJob::Chart(job)),
                ticket,
            )),
            Ok(None) => {
                self.end_monotonic_export(&job.transient);
                self.check_device_and_pool()?;
                let job = *job;
                Ok(VectorExportStep::Done(job.out.finish()?))
            }
            Err(error) => {
                self.end_monotonic_export(&job.transient);
                Err(error)
            }
        }
    }

    fn vector_export_draw(&self, job: &mut VectorExportJob) -> Result<Option<VectorTicket>> {
        let VectorExportJob {
            frame,
            writer,
            out,
            series,
            pending,
            marks,
            marks_buffers,
            marks_pending,
            ..
        } = job;
        let data = loop {
            if let Some(cursor) = marks.as_mut() {
                let buffers = marks_buffers
                    .as_ref()
                    .ok_or(FiggyError::internal("a marks export holds its buffers"))?;
                match self.next_marks_chunk(frame, cursor, buffers, out.out())? {
                    Some(chunk) => {
                        *marks_pending = true;
                        return Ok(Some(VectorTicket::Marks(VectorMarksTicket {
                            chunk,
                            health: self.health.clone(),
                        })));
                    }
                    None => *marks = None,
                }
            }
            match writer.next_data(frame, series, out.out())? {
                None => return Ok(None),
                Some(crate::vector_export::DataPart::Image(data)) => break data,
                Some(crate::vector_export::DataPart::Marks(panel)) => {
                    *marks = Some(super::vector_marks::MarksCursor::new(panel));
                }
            }
        };
        let mut draw = |renderer: &Self| {
            renderer.paint_export_draw(
                frame,
                data.range.clone(),
                false,
                crate::vector_export::DATA_IMAGE_CLEAR,
                &|index| data.steps(index),
            )
        };
        #[cfg(target_arch = "wasm32")]
        let ticket = {
            let mut readback = draw(self)?;
            let scopes = readback
                .draw_scopes
                .take()
                .map(BrowserErrorScopes::request_all);
            self.export_ticket(readback, std::sync::Arc::clone(&frame.target), scopes)
        };
        #[cfg(not(target_arch = "wasm32"))]
        let ticket = {
            let readback =
                native_export_scoped_blocking(&self.device, || draw(self), std::convert::identity)?;
            self.export_ticket(readback, std::sync::Arc::clone(&frame.target))
        };
        *pending = Some(data.area);
        Ok(Some(VectorTicket::Image(ticket)))
    }

    /// The ticket that reads `readback` back without the renderer.
    fn export_ticket(
        &self,
        readback: ExportReadback,
        target: std::sync::Arc<TrackedTexture>,
        #[cfg(target_arch = "wasm32")] draw: Option<super::device::BrowserPendingErrorScopes>,
    ) -> ExportTicket {
        ExportTicket {
            read: TicketRead::Chart {
                readback,
                _target: target,
                device: self.device.clone(),
                queue: self.queue.clone(),
            },
            health: self.health.clone(),
            #[cfg(target_arch = "wasm32")]
            draw,
        }
    }

    /// [`Self::export_rgba`], encoded as PNG bytes in memory. Saving them is
    /// the caller's.
    pub async fn export_png(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<Vec<u8>> {
        let image = self.export_rgba(source, options).await?;
        encode_png(&image)
    }

    /// `source`'s whole document as an SVG document at `options.scale ×`
    /// resolution (#48). The decorations are vector content from the
    /// placement the PNG export draws with: axes, ticks, tick labels, grid,
    /// titles, legend, colourbar, polar chrome and the annotation layer,
    /// glyphs written as outlines. The data layer is drawn by the GPU, so
    /// each panel group's data (fills, bodies, picked highlights, value
    /// labels) is embedded as a PNG image of its data area, the same pixels
    /// as the PNG export; the colourbar ramp and the Milkyway backdrop are
    /// images too, and the Milkyway glow is omitted. The `viewBox` is in
    /// physical pixels and the size the logical size in points
    /// (1 px = 0.75 pt). `options.clear` is a rectangle under everything.
    ///
    /// A vector export renders the whole document: `ExportScope::Panel` is
    /// refused with [`FiggyError::InvalidConfig`]. A series with a streamed
    /// source is rejected, as for the PNG export.
    pub async fn export_svg(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<String> {
        self.export_vector::<crate::vector_export::SvgOut>(source, options)
            .await
    }

    /// [`Self::export_svg`] as a one-page PDF: the page is the logical size
    /// in points, each image a deflated RGB image with a soft mask. Glyphs
    /// are outlines, so the text is not searchable.
    pub async fn export_pdf(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<Vec<u8>> {
        self.export_vector::<crate::vector_export::PdfOut>(source, options)
            .await
    }

    /// [`Self::export_rgba`], polling the device on this thread until the
    /// readback completes. Works on a bundle built with
    /// `RendererDevice::blocking` as with [`RendererDevice::new`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_rgba_blocking(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<RasterImage> {
        let (chart, series);
        #[cfg_attr(not(feature = "monotonic"), allow(unused_mut))]
        let mut transient = Vec::new();
        let (chart, series) = match source {
            ExportSource::Chart { chart, series } => (chart, series),
            ExportSource::Registered(id) => {
                (chart, series) = self.registered_export_state(id)?;
                (&chart, series.as_slice())
            }
            #[cfg(feature = "monotonic")]
            ExportSource::Monotonic {
                chart: id,
                monotonic,
            } => {
                (chart, series, transient) =
                    self.registered_export_with(id.0, monotonic, options.scale, options.scope)?;
                (&chart, series.as_slice())
            }
        };
        if let Err(error) = self.export_begin(series) {
            self.end_monotonic_export(&transient);
            return Err(error);
        }
        let device = self.device.clone();
        let result = native_export_scoped_blocking(
            &device,
            || {
                let mut frame =
                    self.prepare_export_frame(chart, series, options.scale, options.scope)?;
                let panels = 0..frame.items.len();
                self.paint_export_blocking(&mut frame, panels, true, options.clear, &|_| {
                    super::composite::DataSteps::ALL
                })
            },
            std::convert::identity,
        );
        let result = self.export_end(result);
        self.end_monotonic_export(&transient);
        result
    }

    /// [`Self::export_png`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_png_blocking(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<Vec<u8>> {
        let image = self.export_rgba_blocking(source, options)?;
        encode_png(&image)
    }

    /// [`Self::export_svg`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_svg_blocking(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<String> {
        self.export_vector_blocking::<crate::vector_export::SvgOut>(source, options)
    }

    /// [`Self::export_pdf`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_pdf_blocking(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<Vec<u8>> {
        self.export_vector_blocking::<crate::vector_export::PdfOut>(source, options)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export_vector_blocking<F: crate::vector_export::VectorFile>(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<F::Output> {
        check_vector_scope(options)?;
        let (chart, series);
        #[cfg_attr(not(feature = "monotonic"), allow(unused_mut))]
        let mut transient = Vec::new();
        let (chart, series) = match source {
            ExportSource::Chart { chart, series } => (chart, series),
            ExportSource::Registered(id) => {
                (chart, series) = self.registered_export_state(id)?;
                (&chart, series.as_slice())
            }
            #[cfg(feature = "monotonic")]
            ExportSource::Monotonic {
                chart: id,
                monotonic,
            } => {
                (chart, series, transient) = self.registered_export_with(
                    id.0,
                    monotonic,
                    options.scale,
                    ExportScope::Document,
                )?;
                (&chart, series.as_slice())
            }
        };
        if let Err(error) = self.export_begin(series) {
            self.end_monotonic_export(&transient);
            return Err(error);
        }
        let device = self.device.clone();
        let result = native_export_scoped_blocking(
            &device,
            || {
                let mut frame = self.prepare_export_frame_with(
                    chart,
                    series,
                    options.scale,
                    ExportScope::Document,
                    options.vector_data == VectorData::Marks,
                )?;
                let marks = check_vector_data(&frame, series, options)?;
                if marks {
                    self.ensure_vector_emit(super::vector_marks::EmitFamilies::of(&frame))?;
                }
                crate::vector_export::document_file_blocking::<F>(
                    self,
                    &mut frame,
                    series,
                    options.clear,
                    marks,
                    options.text,
                    options.paper,
                )
            },
            std::convert::identity,
        );
        let result = self.export_end(result);
        self.end_monotonic_export(&transient);
        result
    }

    /// The checks every export makes before it renders.
    fn export_begin(&mut self, series: &[SeriesConfig]) -> Result<()> {
        self.check_device_and_pool()?;
        for item in series {
            self.require_resident_series(item)?;
        }
        Ok(())
    }

    /// Every export submission and readback has completed and the export's
    /// transient owners are dropped: end the frame, and fail the export on a
    /// GPU error that reached the uncaptured-error handler meanwhile (a
    /// browser scope resolves asynchronously).
    fn export_end<T>(&mut self, result: Result<T>) -> Result<T> {
        self.retire_outside_frame();
        let value = result?;
        self.check_device_and_pool()?;
        Ok(value)
    }

    async fn export_vector<F: crate::vector_export::VectorFile>(
        &mut self,
        source: ExportSource<'_>,
        options: ExportOptions,
    ) -> Result<F::Output> {
        check_vector_scope(options)?;
        match source {
            ExportSource::Chart { chart, series } => {
                self.export_vector_scoped::<F>(chart, series, options).await
            }
            ExportSource::Registered(id) => {
                let (chart, series) = self.registered_export_state(id)?;
                self.export_vector_scoped::<F>(&chart, &series, options)
                    .await
            }
            #[cfg(feature = "monotonic")]
            ExportSource::Monotonic { chart, monotonic } => {
                let (chart, series, transient) = self.registered_export_with(
                    chart.0,
                    monotonic,
                    options.scale,
                    ExportScope::Document,
                )?;
                let result = self
                    .export_vector_scoped::<F>(&chart, &series, options)
                    .await;
                self.end_monotonic_export(&transient);
                result
            }
        }
    }

    /// A registered chart's stored config, as a [`Chart`], and its series,
    /// for an export. Configuration only is copied (rule 2): the export
    /// prepares through `&mut self`, so it cannot borrow the registry.
    /// [`Self::registered_export_state`] with the transient monotonic
    /// envelopes `monotonic` builds at the export's own mapping (#271), and
    /// the transient columns to remove once the export is done.
    #[cfg(feature = "monotonic")]
    fn registered_export_with(
        &mut self,
        id: ChartId,
        monotonic: &[crate::renderer::MonotonicGroupRef<'_>],
        scale: f32,
        scope: ExportScope,
    ) -> Result<(Chart, Vec<SeriesConfig>, Vec<ColumnId>)> {
        let (chart, mut series) = self.registered_export_state(id)?;
        let scale = clamp_export_scale(scale);
        // The size check comes before the transient envelopes are reduced
        // and uploaded, as for any other export.
        validate_export_extent(self.caps, chart.config(), scale, scope)?;
        let placed = export_placed_config(chart.config(), scale, scope);
        let transient = self.begin_monotonic_export(id, &placed, &mut series, monotonic)?;
        Ok((chart, series, transient))
    }

    fn registered_export_state(&mut self, id: ChartId) -> Result<(Chart, Vec<SeriesConfig>)> {
        // A chart linked to a map exports the view the link gives it.
        self.sync_chart_map_links(id)?;
        let state = self
            .chart_states
            .get(&id)
            .ok_or(FiggyError::UnknownChart { id })?;
        Ok((Chart::stored(state.config.clone()), state.series.clone()))
    }

    /// The vector export in format `F`, with the PNG export's checks, device
    /// error scopes and end-of-frame report
    /// ([`Self::export_rgba_with_clear_scoped`]).
    async fn export_vector_scoped<F: crate::vector_export::VectorFile>(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        options: ExportOptions,
    ) -> Result<F::Output> {
        self.export_begin(series)?;
        #[cfg(target_arch = "wasm32")]
        let result = self.export_vector_inner::<F>(chart, series, options).await;

        #[cfg(not(target_arch = "wasm32"))]
        let result = {
            let device = self.device.clone();
            native_export_scoped(
                &device,
                self.export_vector_inner::<F>(chart, series, options),
                std::convert::identity,
            )
            .await
        };
        self.export_end(result)
    }

    async fn export_vector_inner<F: crate::vector_export::VectorFile>(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        options: ExportOptions,
    ) -> Result<F::Output> {
        // As the raster export: wait for the compiles and the target's fit
        // (#862) before the synchronous prepare.
        #[cfg(target_arch = "wasm32")]
        {
            self.admit_shaders(config_shader_set(chart.config()));
            self.compile_for_export(export_size(
                chart.config(),
                options.scale,
                ExportScope::Document,
            ))
            .await;
        }
        let mut frame = self.prepare_export_frame_with(
            chart,
            series,
            options.scale,
            ExportScope::Document,
            options.vector_data == VectorData::Marks,
        )?;
        let marks = check_vector_data(&frame, series, options)?;
        if marks {
            // After the prepare, which picks the shader set the emit uses.
            self.ensure_vector_emit(super::vector_marks::EmitFamilies::of(&frame))?;
        }
        crate::vector_export::document_file::<F>(
            self,
            &mut frame,
            series,
            options.clear,
            marks,
            options.text,
            options.paper,
        )
        .await
    }

    pub(super) async fn export_rgba_with_clear_scoped(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        scale: f32,
        clear: crate::color::Color,
        scope: ExportScope,
    ) -> Result<RasterImage> {
        self.export_begin(series)?;
        #[cfg(target_arch = "wasm32")]
        let result = self
            .export_rgba_with_clear_inner(chart, series, scale, clear, scope)
            .await;

        #[cfg(not(target_arch = "wasm32"))]
        let result = {
            let device = self.device.clone();
            native_export_scoped(
                &device,
                self.export_rgba_with_clear_inner(chart, series, scale, clear, scope),
                std::convert::identity,
            )
            .await
        };
        self.export_end(result)
    }

    pub(super) async fn export_rgba_with_clear_inner(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        scale: f32,
        clear: crate::color::Color,
        scope: ExportScope,
    ) -> Result<RasterImage> {
        // In a browser, compile what this export draws with in the
        // background first and wait for it (#299): `prepare_export_frame`, which
        // must stay synchronous, then finds the browser's cache instead of
        // compiling on the main thread. A chart that needs the full shader
        // set moves the renderer first, so the background compiles are of
        // the set `prepare_export_frame` draws with.
        #[cfg(target_arch = "wasm32")]
        {
            self.admit_shaders(config_shader_set(chart.config()));
            self.compile_for_export(export_size(chart.config(), scale, scope))
                .await;
        }
        let mut frame = self.prepare_export_frame(chart, series, scale, scope)?;
        let panels = 0..frame.items.len();
        self.paint_export(&mut frame, panels, true, clear, &|_| {
            super::composite::DataSteps::ALL
        })
        .await
    }

    /// The first half of an export: validate the series, scale and place
    /// the document at the origin of a `scale ×` target, build its views,
    /// styles and pipelines, and resolve every panel's prepared draw. Runs
    /// once per export; [`Self::paint_export`] renders from what it returns.
    /// Synchronous, so the browser error scopes it pushes are still open
    /// when the first paint pops them.
    pub(crate) fn prepare_export_frame(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        scale: f32,
        scope: ExportScope,
    ) -> Result<ExportFrame> {
        self.prepare_export_frame_with(chart, series, scale, scope, false)
    }

    /// [`Self::prepare_export_frame`] for a vector export: with
    /// `data_as_marks` (the export asked for [`VectorData::Marks`], so it
    /// writes every series as marks or fails), its lines are resolved
    /// without the coverage pass, which only a drawn image needs (#1028).
    fn prepare_export_frame_with(
        &mut self,
        chart: &Chart,
        series: &[SeriesConfig],
        scale: f32,
        scope: ExportScope,
        data_as_marks: bool,
    ) -> Result<ExportFrame> {
        #[cfg(target_arch = "wasm32")]
        let browser_scopes = BrowserErrorScopes::push(&self.device, "figgy export target")?;

        // An export draws through its own pipeline set, of the renderer's
        // shader set, and the renderer's label and scan pipelines
        // (#299).
        self.admit_shaders(config_shader_set(chart.config()));
        // The category order tables the chart draws on (#647).
        self.ensure_category_orders(chart.config())?;
        // The rules an export of a held chart has always checked, read from
        // the model (#160). The full series rules run per panel where the
        // chart is registered; a document's subplots and line offsets are
        // the expansion's.
        for config in series {
            validate_contour_level_count(config.series_id.as_str(), &config.render_type)?;
            validate_line_fill(&self.pool, series.iter(), config)?;
            model::internal::validate::series_on_polar(chart.config(), config).map_err(
                |reason| FiggyError::InvalidSeriesConfig {
                    series_id: config.series_id.clone(),
                    kind: reason,
                },
            )?;
        }
        model::internal::validate::radar(chart.config(), series).map_err(|reason| {
            FiggyError::InvalidSeriesConfig {
                series_id: series
                    .iter()
                    .find(|s| s.render_type.radar().is_some())
                    .map_or_else(String::new, |s| s.series_id.clone()),
                kind: reason,
            }
        })?;
        model::internal::validate::view3d_series(chart.config(), series).map_err(|reason| {
            FiggyError::InvalidSeriesConfig {
                series_id: series
                    .first()
                    .map_or_else(String::new, |s| s.series_id.clone()),
                kind: reason,
            }
        })?;
        let scale = clamp_export_scale(scale);
        // A document export covers every area; a panel export the parent's.
        let orig = match scope {
            ExportScope::Document => chart.config().document_area(),
            ExportScope::Panel => chart.config().chart_area.0,
        };
        let (w, h) = export_target_size(chart.config(), scale, scope);
        validate_export_extent(self.caps, chart.config(), scale, scope)?;
        let export_format = EXPORT_FORMAT;
        let mut export_sample_count = preferred_msaa_sample_count(self.caps, export_format);
        validate_target_sample_count(self.caps, export_format, export_sample_count)?;
        // In a browser, what the export's readiness step found the targets
        // of this size can hold (#862); an export that did not wait for it
        // falls back as on native, where the error is known at once.
        #[cfg(target_arch = "wasm32")]
        match self.export_fit((w, h)) {
            Some(Ok(samples)) => export_sample_count = samples,
            Some(Err(reason)) => {
                return Err(FiggyError::GpuResourceAllocationFailed {
                    resource: "figgy export target",
                    reason: export_target_reason(w, h, 1, &reason),
                });
            }
            None => {}
        }
        let export_features = export_format.guaranteed_format_features(self.caps.features);
        if !export_features
            .allowed_usages
            .contains(wgpu::TextureUsages::COPY_SRC)
        {
            return Err(FiggyError::UnsupportedSurfaceFormat {
                format: export_format,
                reason: "figgy export target is not guaranteed to support COPY_SRC".into(),
            });
        }

        // 1) Scaled config placed at the origin of a (0,0,w,h) target → temp
        // chart. Without subplots the chart area is the whole target. A panel
        // export places the parent's area at the origin.
        // A parent that only holds subplots is drawn as its bare frame
        // document (#1062): the raster, the vector chrome and the panels
        // all read this one scaled document.
        let scaled_config = export_placed_config(chart.config(), scale, scope);
        let scaled_config = if chart
            .config()
            .draws_bare_frame(series.iter().map(|cfg| cfg.series_id.as_str()))
        {
            scaled_config.into_bare_frame()
        } else {
            scaled_config
        };
        let panel_rect = scaled_config.chart_area.0;
        let scaled_chart = Chart::stored(scaled_config);

        // 2) Temp ChartView with scaled axis textures, at the export scale.
        let view = self.create_chart_view_scaled(&scaled_chart, series, panel_rect, scale)?;

        // 3) Series styles — line_width also scales (extracted from render_type).
        let scaled_styles: Vec<ChartStyle> = series
            .iter()
            .map(|cfg| self.create_style_for_series_scaled_inner(cfg, scale))
            .collect::<Result<_>>()?;
        let series_objs: Vec<Series<'_>> = series
            .iter()
            .zip(scaled_styles.iter())
            .map(|(cfg, st)| Series {
                config: cfg,
                style: st,
            })
            .collect();
        let document = [PanelDraw {
            view: &view,
            chart_config: scaled_chart.config(),
            series: &series_objs,
            bar_slots: BarSlotScope::Panel,
        }];
        // One expansion path with `prepare`: the layered document becomes one
        // item per panel. A panel export keeps the base panel and the line
        // offset members it scales.
        let storage = PanelDrawStorage::expand(&document)?;
        let mut items = storage.items(&document)?;
        if scope == ExportScope::Panel {
            retain_base_panels(&mut items, scaled_chart.config());
        }
        let items = items.as_slice();
        // A monotonic series is drawn only from an envelope built for the
        // export's own mapping (#271).
        self.monotonic.check_panels(items)?;
        // One Vec of per-panel products, filled phase by phase as in `prepare`.
        let mut panels = Vec::with_capacity(items.len());
        for item in items {
            let mut per_series = Vec::with_capacity(item.series.len());
            for series in item.series {
                let contour_enabled = effective_series_primitives(
                    &item.chart_config.draw_style,
                    &series.config.render_type,
                )
                .contour;
                per_series.push(preflight_contour_label_spacing(
                    series.config.series_id.as_str(),
                    &series.config.render_type,
                    contour_enabled,
                    scale,
                )?);
            }
            panels.push(PreparedPanelProducts::with_contour_spacings(per_series));
        }

        // 3.5) Per-item prepare phase (transform uniform write + arc-prefix
        // dispatch) — submitted before the render pass below, so queue order
        // sequences them.
        // 4) Offscreen target.
        let target_desc = export_target_descriptor(w, h);
        // Charged for the length of the export, so a concurrent pool growth
        // sees the export's bytes in its budget rather than after the fact.
        let target_tex = TrackedTexture::new(
            &self.gpu_ledger,
            GpuResourceKind::ExportTarget,
            create_texture_checked(&self.device, &target_desc, "figgy export target")
                .map_err(|error| with_export_target_size(error, w, h, 1))?,
        );
        let msaa_export_target = match create_msaa_target(
            &self.device,
            &self.gpu_ledger,
            self.caps,
            "figgy export msaa target",
            w,
            h,
            export_format,
            export_sample_count,
        ) {
            Ok(target) => target,
            Err(_) if export_sample_count > 1 => {
                export_sample_count = 1;
                None
            }
            Err(e) => return Err(e),
        };
        // The set against the export format that the last export kept, of
        // the renderer's shader set and this sample count, or a new one over
        // the renderer's own shader modules, so a module the screen compiled
        // is not compiled again (#795). The same prepare-phase ensure as
        // `paint` adds what this export draws with, so styled variants
        // compile only when an export first draws with them.
        let set = self.pipelines.shaders.set;
        let mut export_target_pipelines = match self.export_pipelines.take() {
            Some(kept) if kept.shaders.set == set && kept.sample_count == export_sample_count => {
                kept
            }
            _ => target_pipelines_with_shaders(
                &self.device,
                self.pipeline_cache.as_ref(),
                &self.texture_bgl,
                self.pipelines.shaders.clone(),
                export_format,
                export_sample_count,
                &mut |_| {},
            ),
        };
        // A vector export that writes its data as marks never draws its
        // lines: no coverage pass for them (#1028).
        export_target_pipelines.line_shapes_off = data_as_marks || self.pipelines.line_shapes_off;
        self.ensure_contour_label_pipelines(items);
        export_target_pipelines.ensure_surface_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            &self.style_bgl,
            &self.field_bgl,
            &self.surface_bgl,
            export_format,
            items,
        );
        export_target_pipelines.ensure_molecule_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            [
                &self.transform_bgl,
                &self.style_bgl,
                &self.molecule_bgl,
                &self.surface_bgl,
            ],
            export_format,
            items,
        );
        export_target_pipelines.ensure_cartoon_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            [
                &self.transform_bgl,
                &self.style_bgl,
                &self.molecule_bgl,
                &self.surface_bgl,
            ],
            export_format,
            items,
        );
        // The lighting pass of a 3D panel (#564): an export waits for it,
        // so the image always carries the effect.
        export_target_pipelines.ensure_lighting_pipeline(
            &self.device,
            self.pipeline_cache.as_ref(),
            export_format,
            items,
        );
        export_target_pipelines.ensure_ternary_region_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            &self.region_bgl,
            export_format,
            items,
        );
        // The polygon edge index build is a compute pipeline: the target's
        // format does not enter it, so the export reuses the renderer's.
        if export_target_pipelines.polygon_index.is_none() {
            export_target_pipelines
                .polygon_index
                .clone_from(&self.pipelines.polygon_index);
        }
        export_target_pipelines.ensure_polygon_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            &self.data_selection_bgl,
            &self.polygon_bgl,
            export_format,
            items,
            |cfg| super::prepare::polygon_indexed(&self.pool, cfg),
        );
        export_target_pipelines.ensure_styles_for_items(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.queue,
            &self.transform_bgl,
            &self.style_bgl,
            &self.star_data_bgl,
            export_format,
            items,
        );
        // Export renders immediately rather than handing out a token, so the
        // receipts have nothing to be held for.
        let _ = self.ensure_field_scratches(items)?;
        self.ensure_value_map_scratches(items, Some(scale))?;
        let _ = self.ensure_vector_scratches(items, Some(scale))?;
        let _ = self.ensure_molecule_scratches(items)?;
        let _ = self.ensure_cartoon_scratches(items)?;
        let _ = self.ensure_contour_scratches(items, scale, &mut panels)?;
        // Compiled once the contour scratches know which labelled series
        // fall back to the plain contour pass, as in `prepare` (#465).
        export_target_pipelines.ensure_precise_variants_for_items(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            &self.style_bgl,
            &self.per_point_style_map_bgl,
            &self.point_value_map_bgl,
            [&self.surface_bgl, &self.view3d_value_map_bgl],
            &self.data_selection_bgl,
            &self.field_bgl,
            &self.vector_bgl,
            &self.star_data_bgl,
            &self.category_bar_data_bgl,
            &self.parallel_bgl,
            self.contour_label_pipelines.as_ref(),
            export_format,
            items,
            Some(&panels),
        );
        export_target_pipelines.ensure_mark_pipeline(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.mark_bindings,
            export_format,
            items,
        );
        let _ = self.ensure_mesh_scratches(items, scale)?;
        self.prepare_arc_items(items, &mut panels)?;
        // A layer asked for a lane variant (#630) not created yet: create
        // it and build the layers once more. A layer built only beside
        // another (an area fill beside its line) asks on the next build, so
        // build until no layer misses; each round creates a variant, so the
        // rounds end.
        let mut built = self.resolve_prepared_items(items, &panels, &export_target_pipelines)?;
        while export_target_pipelines.has_missed_lanes()
            && export_target_pipelines.ensure_missed_lanes_for_items(
                &self.device,
                self.pipeline_cache.as_ref(),
                &self.transform_bgl,
                &self.style_bgl,
                &self.per_point_style_map_bgl,
                &self.point_value_map_bgl,
                [&self.surface_bgl, &self.view3d_value_map_bgl],
                &self.data_selection_bgl,
                &self.field_bgl,
                &self.vector_bgl,
                &self.star_data_bgl,
                &self.category_bar_data_bgl,
                &self.parallel_bgl,
                self.contour_label_pipelines.as_ref(),
                export_format,
            )
        {
            built = self.resolve_prepared_items(items, &panels, &export_target_pipelines)?;
        }
        let (mut prepared_items, _) = built;
        // The modules this export compiled serve the screen and the next
        // export (#795).
        self.pipelines
            .shaders
            .adopt(&export_target_pipelines.shaders);
        if self.pipelines.polygon_index.is_none() {
            self.pipelines
                .polygon_index
                .clone_from(&export_target_pipelines.polygon_index);
        }
        self.attach_export_composites(
            items,
            &mut prepared_items,
            export_format,
            export_sample_count,
            export_target_pipelines.lighting.as_ref(),
        );
        // The prepared draws hold their own pipeline handles: the set is
        // kept for the next export (#795).
        self.export_pipelines = Some(export_target_pipelines);
        let PanelDrawStorage {
            configs: mut panel_configs,
            ..
        } = storage;
        // A panel export draws the base panel and its line offset members:
        // its panels are the items kept above, so no pass indexes `items`
        // past the end (#152).
        if scope == ExportScope::Panel {
            retain_base_panels(&mut panel_configs, scaled_chart.config());
        }
        Ok(ExportFrame {
            size: (w, h),
            logical: (orig.width, orig.height),
            scale,
            chart: scaled_chart,
            panel_configs,
            items: prepared_items,
            target: std::sync::Arc::new(target_tex),
            msaa: msaa_export_target,
            _view: view,
            _styles: scaled_styles,
            #[cfg(target_arch = "wasm32")]
            browser_scopes: Some(browser_scopes),
        })
    }

    /// Give every 3D panel of an export its composite: the panel-sized
    /// colour and depth-stencil targets in the export's format and sample
    /// count, the surfaces drawn into them with the depth test, blitted in
    /// the data slot as the screen blits its resident composite. Transient:
    /// charged for the export and dropped with it. A flat panel with a
    /// line drawn as one shape (#1028) takes the same path, without the
    /// depth-stencil attachment unless it needs one, so its coverage passes
    /// run between its draws as on the screen. Other flat panels draw
    /// directly, as before.
    fn attach_export_composites(
        &self,
        inputs: &[PanelDraw<'_>],
        prepared: &mut [PreparedItem],
        format: wgpu::TextureFormat,
        sample_count: u32,
        lighting_pipeline: Option<&data_render::lighting::LightingPipeline>,
    ) {
        let max = self.caps.max_texture_dimension_2d;
        let mut encoder: Option<wgpu::CommandEncoder> = None;
        for (input, item) in inputs.iter().zip(prepared.iter_mut()) {
            let panel = item.view.panel_rect;
            let (w, h) = (panel.width, panel.height);
            let needs_attachment = input.chart_config.view_3d().is_some()
                || super::prepare::panel_stencil(input.chart_config, input.series);
            // A flat panel with a line drawn as one shape (#1028) draws its
            // composite too, as the screen's resident display does, with
            // no depth-stencil attachment unless it needs one.
            let shapes = item.series.iter().any(|series| {
                series
                    .line
                    .as_ref()
                    .is_some_and(|line| line.coverage.is_some())
            });
            if !(needs_attachment || shapes)
                || item.series.is_empty()
                || w == 0
                || h == 0
                || w > max
                || h > max
            {
                continue;
            }
            let (Some(data_x), Some(data_y)) = (
                item.data_area.x.checked_sub(panel.x),
                item.data_area.y.checked_sub(panel.y),
            ) else {
                continue;
            };
            if data_x >= w || data_y >= h {
                continue;
            }
            let target = |samples: u32, usage: wgpu::TextureUsages| {
                TrackedTexture::new(
                    &self.gpu_ledger,
                    GpuResourceKind::ExportTarget,
                    self.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("figgy export panel composite"),
                        size: wgpu::Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: samples,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage,
                        view_formats: &[],
                    }),
                )
            };
            let texture = target(
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            );
            let msaa = (sample_count > 1)
                .then(|| target(sample_count, wgpu::TextureUsages::RENDER_ATTACHMENT));
            // A 3D panel's lighting pass (#564), at the export's scale.
            let lighting = lighting_pipeline.zip(
                super::prepare::panel_camera(input.chart_config, panel).and_then(|camera| {
                    data_render::lighting::lighting_params(
                        input.chart_config,
                        input.view.display_scale,
                        &camera,
                    )
                }),
            );
            let depth = needs_attachment.then(|| {
                super::prepare::create_composite_depth(
                    &self.device,
                    &self.gpu_ledger,
                    (w, h),
                    sample_count,
                    lighting.is_some(),
                )
            });
            let view = texture.create_view(&Default::default());
            let msaa_view = msaa
                .as_ref()
                .map(|texture| texture.create_view(&Default::default()));
            let depth_view = depth
                .as_ref()
                .map(|depth| depth.create_view(&Default::default()));
            let series_list: Vec<_> = item.series.iter().map(PreparedSeries::layers).collect();
            let own = item.own_piece_layers();
            let encoder = encoder.get_or_insert_with(|| {
                self.device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("figgy export panel composite"),
                    })
            });
            super::prepare::draw_panel_composite(
                encoder,
                super::prepare::PanelCompositeTargets {
                    color: msaa_view.as_ref().unwrap_or(&view),
                    resolve: msaa_view.as_ref().map(|_| &view),
                    depth: depth_view.as_ref(),
                    depth_carried: None,
                    post: lighting.is_some(),
                    clip: None,
                    pass: None,
                    coverage: Some(super::prepare::LineCoverageTargets {
                        device: &self.device,
                        ledger: &self.gpu_ledger,
                        sample_count,
                    }),
                },
                (w, h),
                &item
                    .data_pieces
                    .relative_to(panel.x, panel.y)
                    .unwrap_or_else(|| {
                        super::composite::DataPieces::whole(Rect {
                            x: data_x,
                            y: data_y,
                            width: item.data_area.width,
                            height: item.data_area.height,
                        })
                    }),
                super::composite::PieceSeries::of(&series_list, &own),
                super::prepare::CompositeSteps::All,
                super::prepare::StrokeSplit::of(
                    &self.caps,
                    &self.device,
                    &self.queue,
                    msaa_view.is_some(),
                ),
            );
            if let (Some((pipeline, params)), Some(depth)) = (&lighting, &depth) {
                pipeline.record(
                    &self.device,
                    &self.gpu_ledger,
                    encoder,
                    msaa_view.as_ref().unwrap_or(&view),
                    msaa_view.as_ref().map(|_| &view),
                    depth,
                    params,
                    super::prepare::lighting_scissor(
                        Rect {
                            x: data_x,
                            y: data_y,
                            width: item.data_area.width,
                            height: item.data_area.height,
                        },
                        (w, h),
                    ),
                );
            }
            let bind_group = data_render::create_texture_bind_group(
                &self.device,
                &self.texture_bgl,
                &view,
                &self.sampler,
            );
            item.resident_display = Some(super::frame::ResidentDisplayPacket {
                view: 0,
                serial: 0,
                bind_group,
                _charge: texture.shared_charge(),
            });
            // The multisampled and depth targets are done once the encoder
            // is submitted; the resolved one lives as long as the packet.
            drop((msaa, depth));
        }
        if let Some(encoder) = encoder {
            self.queue.submit([encoder.finish()]);
        }
    }

    /// The second half of an export: render `panels` of `frame` (a range of
    /// its panel indices, all of them for a full export) into its target,
    /// cleared to `clear`, and read the target back as straight-alpha RGBA.
    /// With `chrome` false only the data slot of each panel is drawn: the
    /// fills, bodies, picked highlights and value labels, without the grid,
    /// decoration and annotation textures. `steps` picks the steps of each
    /// panel's data slot, by its index in `panels`. The PNG export paints
    /// every panel with the chrome and every step; the vector export paints
    /// each panel group's data, its GPU steps around the CPU steps of the
    /// DataLess series it writes as vector parts (#234).
    pub(crate) async fn paint_export(
        &self,
        frame: &mut ExportFrame,
        panels: std::ops::Range<usize>,
        chrome: bool,
        clear: crate::color::Color,
        steps: &dyn Fn(usize) -> super::composite::DataSteps,
    ) -> Result<RasterImage> {
        let mut job = self.paint_export_draw(frame, panels, chrome, clear, steps)?;
        #[cfg(target_arch = "wasm32")]
        if let Some(scopes) = job.draw_scopes.take() {
            scopes.request_all().finish().await?;
        }
        while let Some(mut chunk) = job.next_chunk(&self.device, &self.queue, &self.health)? {
            #[cfg(target_arch = "wasm32")]
            if let Some(scopes) = chunk.scopes.take() {
                scopes.request_all().finish().await?;
            }
            // On native the bundle's poll thread completes the map; in the
            // browser the device polls itself.
            chunk.readback.wait().await.map_err(export_readback_error)?;
            job.consume(chunk)?;
        }
        Ok(job.into_image())
    }

    /// [`Self::paint_export`], polling the device on this thread for each
    /// chunk's map.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn paint_export_blocking(
        &self,
        frame: &mut ExportFrame,
        panels: std::ops::Range<usize>,
        chrome: bool,
        clear: crate::color::Color,
        steps: &dyn Fn(usize) -> super::composite::DataSteps,
    ) -> Result<RasterImage> {
        let mut job = self.paint_export_draw(frame, panels, chrome, clear, steps)?;
        while let Some(mut chunk) = job.next_chunk(&self.device, &self.queue, &self.health)? {
            chunk
                .readback
                .wait_blocking()
                .map_err(export_readback_error)?;
            job.consume(chunk)?;
        }
        Ok(job.into_image())
    }

    /// The draw half of [`Self::paint_export`]: render the panels into the
    /// target and allocate the readback, returning the job that reads the
    /// target back chunk by chunk. Everything but the waits is here or in
    /// [`ExportReadback`], so the waiting drivers share it.
    fn paint_export_draw(
        &self,
        frame: &mut ExportFrame,
        panels: std::ops::Range<usize>,
        chrome: bool,
        clear: crate::color::Color,
        steps: &dyn Fn(usize) -> super::composite::DataSteps,
    ) -> Result<ExportReadback> {
        #[cfg(target_arch = "wasm32")]
        let browser_scopes = match frame.browser_scopes.take() {
            Some(scopes) => scopes,
            None => BrowserErrorScopes::push(&self.device, "figgy export target")?,
        };
        let (w, h) = frame.size;
        let target_tex = &frame.target;
        let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let (render_view, resolve_target, store) = match frame.msaa.as_ref() {
            Some(msaa) => (&msaa.view, Some(&target_view), wgpu::StoreOp::Discard),
            None => (&target_view, None, wgpu::StoreOp::Store),
        };
        let prepared_items = &frame.items[panels];

        // 5) Readback buffer. Allocate at most the hardware limit and read rows
        // sequentially if the full image would exceed it.
        let unpadded_bpr_u64 = u64::from(w) * EXPORT_TEXEL_BYTES;
        let align = u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let padded_bpr_u64 = unpadded_bpr_u64.div_ceil(align) * align;
        if padded_bpr_u64 > u64::from(u32::MAX) {
            return Err(FiggyError::GpuResourceLimit {
                resource: "figgy export bytes_per_row",
                requested: padded_bpr_u64,
                limit: u64::from(u32::MAX),
            });
        }
        let unpadded_bpr = unpadded_bpr_u64 as u32;
        let padded_bpr = padded_bpr_u64 as u32;
        let max_rows = (self.caps.max_buffer_size / padded_bpr_u64).min(u64::from(h));
        if max_rows == 0 {
            return Err(FiggyError::GpuResourceLimit {
                resource: "figgy export readback row",
                requested: padded_bpr_u64,
                limit: self.caps.max_buffer_size,
            });
        }
        let mut rows_per_chunk = max_rows.min(u64::from(u32::MAX)) as u32;
        let readback = loop {
            let size = padded_bpr_u64 * u64::from(rows_per_chunk);
            validate_buffer_size(self.caps, "figgy export readback buffer", size)?;
            let desc = wgpu::BufferDescriptor {
                label: Some("figgy export readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            };
            match create_buffer_checked(&self.device, &desc, "figgy export readback buffer") {
                Ok(buffer) => {
                    break TrackedBuffer::new(&self.gpu_ledger, GpuResourceKind::Readback, buffer);
                }
                Err(e) if rows_per_chunk > 1 => {
                    rows_per_chunk = (rows_per_chunk / 2).max(1);
                    let _ = e;
                }
                Err(e) => return Err(e),
            }
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("figgy export encoder"),
            });
        let clear_color = wgpu::Color {
            r: clear.r as f64,
            g: clear.g as f64,
            b: clear.b as f64,
            a: clear.a as f64,
        };

        // An Apple GPU splits the export pass when the flat panels' line
        // strokes hold more segments than the budget (#978), as the resident
        // display splits its composite: the same draw sequence cut into
        // windows of `budget` stroke segments, each window its own pass and
        // command buffer, the multisampled target stored between them and
        // resolved only by the last. Every other GPU, and an export under
        // the budget, paints in one pass as before.
        let split = super::prepare::StrokeSplit::of(
            &self.caps,
            &self.device,
            &self.queue,
            frame.msaa.is_some(),
        )
        .and_then(|split| {
            let total = export_line_segments(prepared_items, (w, h).into(), steps);
            (total > split.budget).then_some((split, total))
        });

        // 6) Render pass — configured clear + a single paint.
        match split {
            None => {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("figgy export pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: render_view,
                        depth_slice: None,
                        resolve_target,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(clear_color),
                            store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                self.paint_prepared_items(
                    &mut pass,
                    (w, h).into(),
                    prepared_items,
                    chrome,
                    steps,
                    &mut data_render::DrawCursor::all(),
                )?;
            }
            Some((split, total)) => {
                // The count only decides where the windows fall: the last
                // window is open-ended, so every draw lands in one pass
                // whatever the walk passes.
                let passes = total.div_ceil(split.budget);
                for k in 0..passes {
                    let last = k + 1 == passes;
                    let mut cursor = data_render::DrawCursor::window(
                        k * split.budget,
                        if last {
                            u64::MAX
                        } else {
                            (k + 1) * split.budget
                        },
                    );
                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("figgy export pass split"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: render_view,
                                depth_slice: None,
                                resolve_target: if last { resolve_target } else { None },
                                ops: wgpu::Operations {
                                    load: if k == 0 {
                                        wgpu::LoadOp::Clear(clear_color)
                                    } else {
                                        wgpu::LoadOp::Load
                                    },
                                    store: if last { store } else { wgpu::StoreOp::Store },
                                },
                            })],
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        self.paint_prepared_items(
                            &mut pass,
                            (w, h).into(),
                            prepared_items,
                            chrome,
                            steps,
                            &mut cursor,
                        )?;
                    }
                    #[cfg(test)]
                    EXPORT_SPLIT_PASSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if !last {
                        let full = std::mem::replace(
                            &mut encoder,
                            self.device
                                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                    label: Some("figgy export encoder split"),
                                }),
                        );
                        self.queue.submit(std::iter::once(full.finish()));
                    }
                }
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));

        // 7) Texture → readback buffer in row chunks.
        let rgba_len = u64::from(w)
            .checked_mul(u64::from(h))
            .and_then(|px| px.checked_mul(4))
            .and_then(|bytes| usize::try_from(bytes).ok())
            .ok_or(FiggyError::GpuResourceLimit {
                resource: "figgy export rgba output",
                requested: u64::from(w).saturating_mul(u64::from(h)).saturating_mul(4),
                limit: usize::MAX as u64,
            })?;
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(rgba_len)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "figgy export rgba output",
                reason: error.to_string(),
            })?;
        rgba.resize(rgba_len, 0);
        Ok(ExportReadback {
            target: wgpu::Texture::clone(target_tex),
            readback,
            size: (w, h),
            unpadded_bpr,
            padded_bpr,
            rows_per_chunk,
            rgba,
            y0: 0,
            #[cfg(target_arch = "wasm32")]
            draw_scopes: Some(browser_scopes),
        })
    }
}

/// The read half of an export: the target, copied into the readback buffer
/// and read back one chunk of rows at a time, written into the straight-
/// alpha RGBA image. The waits between a chunk's copy and its read are the
/// driver's ([`Renderer::paint_export`] or its `_blocking` twin); every
/// other step is here, once.
pub(crate) struct ExportReadback {
    target: wgpu::Texture,
    readback: TrackedBuffer,
    size: (u32, u32),
    unpadded_bpr: u32,
    padded_bpr: u32,
    rows_per_chunk: u32,
    rgba: Vec<u8>,
    /// The first row not yet read back.
    y0: u32,
    /// The draw's browser error scopes, finished before the first chunk.
    #[cfg(target_arch = "wasm32")]
    draw_scopes: Option<BrowserErrorScopes>,
}

/// One chunk's copy, submitted, with its map requested.
pub(crate) struct ExportChunk {
    readback: GpuReadback,
    rows: u32,
    /// The copy's browser error scopes, finished before the chunk's wait.
    #[cfg(target_arch = "wasm32")]
    scopes: Option<BrowserErrorScopes>,
}

impl ExportReadback {
    /// Copy the next chunk of rows into the readback buffer and request its
    /// map; `None` once every row has been read.
    fn next_chunk(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        health: &DeviceHealth,
    ) -> Result<Option<ExportChunk>> {
        let (w, h) = self.size;
        if self.y0 >= h {
            return Ok(None);
        }
        #[cfg(target_arch = "wasm32")]
        let scopes = BrowserErrorScopes::push(device, "figgy export readback")?;

        let rows = self.rows_per_chunk.min(h - self.y0);
        let chunk_size = u64::from(self.padded_bpr) * u64::from(rows);
        let mut copy_encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("figgy export copy encoder"),
        });
        copy_encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: self.y0,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bpr),
                    rows_per_image: Some(rows),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(std::iter::once(copy_encoder.finish()));
        let readback = GpuReadback::map(device, health, &self.readback, Some(chunk_size));
        Ok(Some(ExportChunk {
            readback,
            rows,
            #[cfg(target_arch = "wasm32")]
            scopes: Some(scopes),
        }))
    }

    /// After the chunk's wait: write its rows into the image, un-
    /// premultiplied, and move to the next chunk.
    fn consume(&mut self, mut chunk: ExportChunk) -> Result<()> {
        let w = self.size.0 as usize;
        let (y0, rows) = (self.y0, chunk.rows);
        let (unpadded_bpr, padded_bpr) = (self.unpadded_bpr, self.padded_bpr);
        let rgba = &mut self.rgba;
        chunk
            .readback
            .finish(|mapped| {
                for local_y in 0..rows {
                    let src_off = (local_y * padded_bpr) as usize;
                    let dst_off = (y0 + local_y) as usize * w * 4;
                    let row = &mapped[src_off..src_off + unpadded_bpr as usize];
                    let (texels, _) = row.as_chunks::<{ EXPORT_TEXEL_BYTES as usize }>();
                    let (pixels, _) = rgba[dst_off..dst_off + w * 4].as_chunks_mut::<4>();
                    for (pixel, texel) in pixels.iter_mut().zip(texels) {
                        *pixel = straight_rgba8(texel);
                    }
                }
            })
            .map_err(export_readback_error)?;
        self.y0 += rows;
        Ok(())
    }

    fn into_image(self) -> RasterImage {
        RasterImage {
            width: self.size.0,
            height: self.size.1,
            rgba: self.rgba,
        }
    }
}

/// Whether a vector export of `frame` writes its data as marks (#752):
/// with [`VectorData::Marks`], once every series of the document can be
/// written as marks, else [`FiggyError::VectorDataUnsupported`].
fn check_vector_data(
    frame: &ExportFrame,
    series: &[SeriesConfig],
    options: ExportOptions,
) -> Result<bool> {
    if options.vector_data != VectorData::Marks {
        return Ok(false);
    }
    let (document, panels) = (frame.chart.config(), frame.panels());
    for cfg in series {
        let panel = super::series_panel_index(document, panels.len(), &cfg.series_id);
        let config = panels
            .get(panel)
            .ok_or(FiggyError::internal("every series draws on a panel"))?;
        crate::vector_export::check_marks_series(config, cfg)?;
    }
    Ok(true)
}

/// A vector export renders the whole document.
fn check_vector_scope(options: ExportOptions) -> Result<()> {
    if options.scope != ExportScope::Document {
        return Err(FiggyError::InvalidConfig {
            field: "ExportOptions.scope",
            kind: crate::RuleKind::VectorExportWholeDocument,
        });
    }
    Ok(())
}

/// A readback failure as an export has always reported it.
fn export_readback_error(error: ReadbackError) -> FiggyError {
    let reason = match error {
        ReadbackError::Poll(error) | ReadbackError::Health(error) => return error,
        ReadbackError::Canceled(error) => format!("map_async sender dropped: {error}"),
        ReadbackError::Map(error) => format!("map_async: {error:?}"),
        ReadbackError::Range(error) => format!("get_mapped_range: {error:?}"),
    };
    FiggyError::GpuResourceAllocationFailed {
        resource: "figgy export readback mapping",
        reason,
    }
}

/// The compute pipelines an export waits for on the screen's queue: they do
/// not depend on the target.
#[cfg(target_arch = "wasm32")]
fn export_compute_label(set: crate::shader_assembly::AssemblySet) -> impl Fn(&str) -> bool {
    move |label: &str| data_render::browser_on_demand_compute_source(set, label).is_some()
}

/// What [`Renderer::begin_export_rgba`] did (#722).
#[must_use = "a submitted export is read by resolving its ticket"]
pub enum ExportStep {
    /// Pipelines the export draws with are still compiling in the
    /// browser's background compiler: await [`ExportReadiness::ready`],
    /// then call `begin_export_rgba` again. Never returned on native.
    NotReady(ExportReadiness),
    /// The export is drawn and submitted; its ticket reads it back.
    Submitted(ExportTicket),
}

/// What a step of a vector export did (#722).
#[must_use = "a submitted image is read by resolving its ticket"]
pub enum VectorExportStep {
    /// Pipelines the export draws with are still compiling in the
    /// browser's background compiler: await [`ExportReadiness::ready`],
    /// then begin again. Only the first step returns it, never on native.
    NotReady(ExportReadiness),
    /// One data image is drawn and submitted: resolve the ticket and hand
    /// the image to [`Renderer::continue_vector_export`].
    Image(VectorExport, ExportTicket),
    /// One chunk of data marks is emitted and submitted (#752, with
    /// [`VectorData::Marks`]): resolve the ticket and hand the marks to
    /// [`Renderer::continue_vector_export_marks`].
    Marks(VectorExport, VectorMarksTicket),
    /// The finished document.
    Done(VectorDocument),
}

/// A vector export between two steps (#722): the prepared export frame,
/// the document written so far and the configuration it was prepared from.
/// It holds no borrow of the renderer.
#[must_use = "continue or cancel the vector export"]
pub struct VectorExport(pub(crate) VectorJob);

/// What a vector export step submitted.
enum VectorTicket {
    Image(ExportTicket),
    Marks(VectorMarksTicket),
}

/// A chart's or a radial chart's vector export between two steps.
pub(crate) enum VectorJob {
    Chart(Box<VectorExportJob>),
    #[cfg(feature = "radial")]
    Radial(Box<crate::radial::RadialVectorJob>),
}

pub(crate) struct VectorExportJob {
    frame: ExportFrame,
    writer: crate::vector_export::DocumentWriter,
    out: crate::vector_export::VectorFileOut,
    series: Vec<SeriesConfig>,
    /// Where the image the last step submitted goes.
    pending: Option<Rect>,
    /// The panel whose marks are being written, and the chunk buffers of
    /// an export with data marks (#752).
    marks: Option<super::vector_marks::MarksCursor>,
    marks_buffers: Option<super::vector_marks::MarksBuffers>,
    /// The last step submitted a chunk of marks.
    marks_pending: bool,
    stamp: [u64; 3],
    /// A monotonic chart's transient envelope columns.
    transient: Vec<ColumnId>,
}

/// A finished vector export: what [`Renderer::export_svg`] or
/// [`Renderer::export_pdf`] return, by format.
#[derive(Debug)]
pub enum VectorDocument {
    Svg(String),
    Pdf(Vec<u8>),
}

/// The background compiles an export waits for before it draws (#722).
/// Holds the compile queues, not the renderer: the renderer may draw other
/// charts, take edits or be dropped while this is awaited.
#[must_use = "await `ready` before beginning the export again"]
pub struct ExportReadiness {
    #[cfg(target_arch = "wasm32")]
    compiles: Option<ExportCompiles>,
    /// The fit of the export's target, when its size has none yet (#862).
    #[cfg(target_arch = "wasm32")]
    fit: Option<ExportFitProbe>,
}

/// The compile queues an export waits for.
#[cfg(target_arch = "wasm32")]
struct ExportCompiles {
    export: crate::browser_compile::CompileQueue,
    screen: crate::browser_compile::CompileQueue,
    set: crate::shader_assembly::AssemblySet,
}

impl ExportReadiness {
    /// Resolves once every compile the export waits for has ended, ready or
    /// not, and, in a browser, once the export's target has been fitted
    /// (#862). Every compile and fit ends, so this always resolves.
    pub async fn ready(self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(fit) = self.fit {
            fit.run().await;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(compiles) = self.compiles {
            use crate::compile_schedule::Scope;
            if compiles
                .export
                .wait_scope(compiles.set, Scope::Screen)
                .await
                .is_err()
            {
                // A compile that failed is created by the export, which
                // reports the error through the usual path.
            }
            if compiles
                .screen
                .wait_for(
                    compiles.set,
                    export_compute_label(compiles.set),
                    &mut |_| {},
                )
                .await
                .is_err()
            {
                // As above: the export creates it and reports the error.
            }
        }
    }
}

/// A submitted chunk of a vector export's data marks (#752): its readback
/// and a handle onto the device, so it is read back without borrowing the
/// renderer. Dropping it abandons the readback.
#[must_use = "resolve the ticket to read the marks back"]
pub struct VectorMarksTicket {
    chunk: super::vector_marks::MarksChunk,
    health: DeviceHealth,
}

/// A chunk of data marks read back (#752), mapped until
/// [`Renderer::continue_vector_export_marks`] writes it into the document.
#[must_use = "hand the marks to continue_vector_export_marks"]
pub struct VectorMarks(super::vector_marks::MarksChunk);

impl VectorMarksTicket {
    /// Wait for the chunk's map. On native the bundle's poll thread
    /// completes it, as for [`ExportTicket::resolve`].
    pub async fn resolve(mut self) -> Result<VectorMarks> {
        self.chunk
            .readback
            .wait()
            .await
            .map_err(super::vector_marks::marks_readback_error)?;
        self.health.check()?;
        Ok(VectorMarks(self.chunk))
    }
}

/// A submitted raster export (#722): the export's target and readback, and
/// handles onto the device, so it reads the image back without borrowing
/// the renderer. Dropping it abandons the readback.
#[must_use = "resolve the ticket to read the image back"]
pub struct ExportTicket {
    read: TicketRead,
    health: DeviceHealth,
    /// The draw's browser error scopes, popped when the draw was submitted.
    #[cfg(target_arch = "wasm32")]
    draw: Option<super::device::BrowserPendingErrorScopes>,
}

/// What an [`ExportTicket`] reads back.
enum TicketRead {
    /// A chart's export target, read in chunks of rows.
    Chart {
        readback: ExportReadback,
        /// The target's tracked owner, held until the readback is done.
        _target: std::sync::Arc<TrackedTexture>,
        device: wgpu::Device,
        queue: wgpu::Queue,
    },
    /// A radial chart's export, copied and mapped at submission.
    #[cfg(feature = "radial")]
    Radial(crate::radial::RadialTicket),
    /// A map chart's export, copied and mapped at submission.
    #[cfg(feature = "map")]
    Map(crate::map::MapTicket),
    /// A map's export and the exports of the charts linked to it (#699
    /// phase 4), each drawn over the one before, in link order, when read.
    #[cfg(feature = "map")]
    Linked {
        map: Box<ExportTicket>,
        charts: Vec<ExportTicket>,
    },
}

impl ExportTicket {
    #[cfg(feature = "map")]
    pub(crate) fn map(
        ticket: crate::map::MapTicket,
        health: DeviceHealth,
        #[cfg(target_arch = "wasm32")] draw: Option<super::device::BrowserPendingErrorScopes>,
    ) -> Self {
        Self {
            read: TicketRead::Map(ticket),
            health,
            #[cfg(target_arch = "wasm32")]
            draw,
        }
    }

    /// The map's export `map` with the linked charts' `charts` over it
    /// (#699 phase 4).
    #[cfg(feature = "map")]
    pub(crate) fn linked(map: ExportTicket, charts: Vec<ExportTicket>) -> Self {
        let health = map.health.clone();
        Self {
            read: TicketRead::Linked {
                map: Box::new(map),
                charts,
            },
            health,
            #[cfg(target_arch = "wasm32")]
            draw: None,
        }
    }

    #[cfg(feature = "radial")]
    pub(crate) fn radial(
        ticket: crate::radial::RadialTicket,
        health: DeviceHealth,
        #[cfg(target_arch = "wasm32")] draw: Option<super::device::BrowserPendingErrorScopes>,
    ) -> Self {
        Self {
            read: TicketRead::Radial(ticket),
            health,
            #[cfg(target_arch = "wasm32")]
            draw,
        }
    }

    /// Read the export back as straight-alpha RGBA8: the image the
    /// awaited export of the same chart returns ([`Renderer::export_rgba`],
    /// or the radial chart's). On native the bundle's poll thread completes
    /// each map, as for the awaited export.
    #[cfg_attr(not(target_arch = "wasm32"), allow(unused_mut))]
    pub async fn resolve(mut self) -> Result<RasterImage> {
        #[cfg(target_arch = "wasm32")]
        if let Some(draw) = self.draw.take() {
            draw.finish().await?;
        }
        let image = match self.read {
            TicketRead::Chart {
                mut readback,
                device,
                queue,
                ..
            } => {
                while let Some(mut chunk) = readback.next_chunk(&device, &queue, &self.health)? {
                    #[cfg(target_arch = "wasm32")]
                    if let Some(scopes) = chunk.scopes.take() {
                        scopes.request_all().finish().await?;
                    }
                    chunk.readback.wait().await.map_err(export_readback_error)?;
                    readback.consume(chunk)?;
                }
                readback.into_image()
            }
            #[cfg(feature = "radial")]
            TicketRead::Radial(ticket) => ticket.resolve().await?,
            #[cfg(feature = "map")]
            TicketRead::Map(ticket) => ticket.resolve().await?,
            #[cfg(feature = "map")]
            TicketRead::Linked { map, charts } => {
                let mut image = Box::pin(map.resolve()).await?;
                for chart in charts {
                    composite_over(&mut image, &Box::pin(chart.resolve()).await?);
                }
                image
            }
        };
        self.health.check()?;
        Ok(image)
    }

    /// [`Self::resolve`], polling the device on this thread for each map.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn resolve_blocking(self) -> Result<RasterImage> {
        let image = match self.read {
            TicketRead::Chart {
                mut readback,
                device,
                queue,
                ..
            } => {
                while let Some(mut chunk) = readback.next_chunk(&device, &queue, &self.health)? {
                    chunk
                        .readback
                        .wait_blocking()
                        .map_err(export_readback_error)?;
                    readback.consume(chunk)?;
                }
                readback.into_image()
            }
            #[cfg(feature = "radial")]
            TicketRead::Radial(ticket) => ticket.resolve_blocking()?,
            #[cfg(feature = "map")]
            TicketRead::Map(ticket) => ticket.resolve_blocking()?,
            #[cfg(feature = "map")]
            TicketRead::Linked { map, charts } => {
                let mut image = map.resolve_blocking()?;
                for chart in charts {
                    composite_over(&mut image, &chart.resolve_blocking()?);
                }
                image
            }
        };
        self.health.check()?;
        Ok(image)
    }
}

/// `top` drawn over `image` at its origin, both straight-alpha RGBA8 in
/// their encoding, as a GPU blend into the export target composes them;
/// the part of `top` past `image`'s edges is cut (rule 11). A linked map
/// export's charts over its map (#699 phase 4).
#[cfg(feature = "map")]
fn composite_over(image: &mut RasterImage, top: &RasterImage) {
    let width = image.width.min(top.width) as usize;
    let rows = image.height.min(top.height) as usize;
    for y in 0..rows {
        let under = &mut image.rgba[y * image.width as usize * 4..][..width * 4];
        let over = &top.rgba[y * top.width as usize * 4..][..width * 4];
        for (d, s) in under.chunks_exact_mut(4).zip(over.chunks_exact(4)) {
            let sa = f32::from(s[3]) / 255.0;
            if sa <= 0.0 {
                continue;
            }
            let da = f32::from(d[3]) / 255.0;
            let a = sa + da * (1.0 - sa);
            for c in 0..3 {
                let v = (f32::from(s[c]) * sa + f32::from(d[c]) * da * (1.0 - sa)) / a;
                d[c] = v.round().clamp(0.0, 255.0) as u8;
            }
            d[3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// The export target, resident and streamed alike: premultiplied half
/// floats. Every primitive blends into it at half precision, and the image
/// is quantized to 8 bits once, at readback ([`straight_rgba8`]). With an 8-bit target each blend rounded to 8 bits against
/// whatever lay under it, and 8-bit premultiplied blending is not
/// associative: the PNG export (grid, then each data primitive, then the
/// decoration) and a vector file (the data alone on a transparent image,
/// placed over the grid) drifted apart wherever many antialiased strokes
/// stack, by about half a level per stacked partial-alpha fragment. In half
/// floats the two orders agree within the final quantization.
pub(crate) const EXPORT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Bytes of one [`EXPORT_FORMAT`] texel.
pub(crate) const EXPORT_TEXEL_BYTES: u64 = 8;

/// An IEEE 754 half as an `f32`.
fn half_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let mantissa = f32::from(bits & 0x3ff);
    match exponent {
        0 => sign * mantissa * (2.0f32).powi(-24),
        31 => {
            if mantissa == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => sign * (1.0 + mantissa / 1024.0) * (2.0f32).powi(exponent - 15),
    }
}

/// One premultiplied half-float texel as straight-alpha RGBA8: divided by
/// its exact alpha, then rounded once. A texel without alpha keeps its
/// colour as the 8-bit target kept it.
pub(crate) fn straight_rgba8(texel: &[u8; EXPORT_TEXEL_BYTES as usize]) -> [u8; 4] {
    let half = |k: usize| half_to_f32(u16::from_le_bytes([texel[2 * k], texel[2 * k + 1]]));
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    let a = half(3).clamp(0.0, 1.0);
    let alpha = byte(a);
    let color = |k: usize| {
        let premultiplied = half(k).max(0.0);
        if alpha == 0 {
            byte(premultiplied)
        } else {
            byte(premultiplied / a)
        }
    };
    [color(0), color(1), color(2), alpha]
}

#[cfg(target_arch = "wasm32")]
impl Renderer {
    /// Compile, through the browser's asynchronous compiler, the render
    /// pipelines the last screen frame needed, for the export target, and
    /// wait until each has ended (#299). An export draws the chart on
    /// screen with the same series and pipelines, only into its own format
    /// (`EXPORT_FORMAT`) and sample count. It uses the renderer's export
    /// queue (made here, and made again when the target changes), issues
    /// these first and wakes on their endings, so it always ends. A
    /// renderer without background compiles does nothing here. A pipeline
    /// the screen did not draw, a compile that fails or a queue that cannot
    /// be made leaves the export to create the pipeline, as before.
    pub(super) async fn compile_for_export(&mut self, size: (u32, u32)) {
        // The first step may only fit the target (#862); the next one
        // schedules the compiles at the sample count it found.
        while let Some(readiness) = self.schedule_export_compiles(size) {
            readiness.ready().await;
        }
    }

    /// What the last fit found for an export target of `size`, if the last
    /// size fitted is this one (#862).
    #[cfg(target_arch = "wasm32")]
    fn export_fit(&self, size: (u32, u32)) -> Option<std::result::Result<u32, String>> {
        let fit = self.export_fit.take();
        let found = fit
            .as_ref()
            .filter(|fit| fit.size == size)
            .map(|fit| fit.samples.clone());
        self.export_fit.set(fit);
        found
    }

    /// The synchronous half of [`Self::compile_for_export`] (#722): issue
    /// the export's compiles and hand back what to wait for, or `None` when
    /// none of them is still waiting or compiling (a compile that failed is
    /// created by the export, as before).
    ///
    /// An export target of `size` that has not been fitted yet is fitted
    /// first (#862): the readiness then holds only that fit, and the next
    /// call schedules the compiles for the sample count it found.
    pub(super) fn schedule_export_compiles(&mut self, size: (u32, u32)) -> Option<ExportReadiness> {
        use crate::compile_schedule::{LabelReadiness, Scope};
        let format = EXPORT_FORMAT;
        let samples = match self.export_fit(size) {
            Some(Ok(samples)) => samples,
            // Even one sample did not fit: the export reports it.
            Some(Err(_)) => return None,
            None => {
                return Some(ExportReadiness {
                    compiles: None,
                    fit: Some(ExportFitProbe {
                        device: self.device.clone(),
                        size,
                        samples: preferred_msaa_sample_count(self.caps, format),
                        slot: std::rc::Rc::clone(&self.export_fit),
                    }),
                });
            }
        };
        let screen = self.compile_queue.clone()?;
        let queue = match &self.export_compile_queue {
            Some(queue) if queue.serves(format, samples) => queue.clone(),
            _ => match crate::browser_compile::CompileQueue::new(&self.device, format, samples) {
                Ok(queue) => {
                    self.export_compile_queue = Some(queue.clone());
                    queue
                }
                // No queue: the export creates its pipelines as before.
                Err(_) => return None,
            },
        };
        let set = self.pipelines.shaders.set;
        let sources = data_render::browser_every_render_source(set);
        queue.begin_frame();
        screen.for_each_wanted(set, |label| {
            if queue.readiness(set, label) == LabelReadiness::Untracked
                && queue
                    .schedule_filtered(set, &sources, |listed| listed == label)
                    .is_err()
            {
                // Not schedulable: the export creates the pipeline, which
                // reports any error through the usual path.
            }
            queue.mark_wanted(set, label);
            queue.prioritize(set, label);
        });
        let pending = queue.scope_pending(set, Scope::Screen)
            || screen.pending_where(set, export_compute_label(set));
        pending.then_some(ExportReadiness {
            compiles: Some(ExportCompiles {
                export: queue,
                screen,
                set,
            }),
            fit: None,
        })
    }
}

/// The split export passes drawn so far in this process (#978): a test
/// reads that an export it forces to split did split.
#[cfg(test)]
pub(crate) static EXPORT_SPLIT_PASSES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// The line stroke segments an export's paint passes through its draw
/// cursor (#978): every series of each flat panel it draws directly, once
/// per piece of its data area on the target. It decides only how many
/// windows a split export has; a count that differs from the walk moves
/// window edges, never a draw out of the image.
fn export_line_segments(
    items: &[super::frame::PreparedItem],
    target: data_render::PaintTarget,
    steps: &dyn Fn(usize) -> super::composite::DataSteps,
) -> u64 {
    items
        .iter()
        .enumerate()
        .filter(|(index, item)| {
            item.stream_display.is_none() && item.resident_display.is_none() && steps(*index).gpu
        })
        .map(|(_, item)| {
            let per_piece: u64 = item
                .series
                .iter()
                .map(|s| data_render::series_line_segments(std::slice::from_ref(&s.layers())))
                .sum();
            let pieces = item
                .data_pieces
                .rects()
                .iter()
                .filter(|piece| target.clamp(**piece).is_some())
                .count() as u64;
            per_piece.saturating_mul(pieces)
        })
        .sum()
}
