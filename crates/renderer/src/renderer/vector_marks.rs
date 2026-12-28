//! The data marks of a vector export (#752): the GPU emit of each panel's
//! marks, one fixed-size chunk at a time.
//!
//! A panel exported with [`VectorData::Marks`] is written as its frame
//! draws its data slot: for every data piece every series' area fill, then
//! every series' histogram bins and envelope, category or range bars,
//! stems, error bars, line and markers, then for every piece the picked
//! highlights (selected bars, then pick rings), each clipped to its piece.
//! Each layer is handed to the emit entry of its draw's module
//! (`data_render/scatter_emit.wgsl`, `line_emit.wgsl`, `errorbar_emit.wgsl`,
//! `bar_emit.wgsl`) with the bind groups its draw
//! binds, so the emit places and styles every mark with the draw's own
//! functions, and writes up to
//! [`crate::vector_export::CHUNK_RECORDS`] records into one output buffer of
//! [`crate::vector_export::VECTOR_MARKS_CHUNK_BYTES`]. The buffer is copied
//! into one `MAP_READ` buffer of the same size, read once by
//! [`crate::vector_export::write_chunk`] and unmapped before the next
//! dispatch: the export holds those two buffers, whatever the data's size,
//! and keeps no mark after its chunk is written (rule 2).
//!
//! The emit reads the pool through one storage binding of the whole pool
//! buffer, as the GPU pick does, so a pool past the device's storage binding
//! limit cannot be exported with marks ([`FiggyError::GpuResourceLimit`]).

use super::*;
use crate::gpu_readback::GpuReadback;
use crate::vector_export::{
    CHUNK_RECORDS, HEADER_BYTES, HighlightPart, MarksViewport, RECORD_BYTES, VectorOut,
};

/// An emit dispatch's parameters (`VectorEmitParams` in
/// `common/vector_emit.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VectorEmitParamsGpu {
    /// Lane bases, in the entry's order.
    bases: [u32; 8],
    flags: u32,
    first: u32,
    count: u32,
    /// Records per instance.
    per: u32,
}

/// `scatter_emit.wgsl`'s flags.
const EMIT_HAS_STYLE_INDEX: u32 = 1;
const EMIT_HAS_COLOR: u32 = 2;
const EMIT_HAS_SIZE: u32 = 4;
const EMIT_RING: u32 = 8;
/// `common/vector_emit.wgsl`'s highlighted row set flag and its two lane
/// base slots (#651).
const EMIT_ROWS: u32 = 16;
const EMIT_ROWS_DRAWN: usize = 6;
const EMIT_ROWS_BASE: usize = 7;
/// `line_emit.wgsl`'s `LINE_EMIT_HAS_ARC`.
const LINE_EMIT_HAS_ARC: u32 = 1;
/// `errorbar_emit.wgsl`'s `ERRORBAR_EMIT_HAS_STYLE_INDEX`.
const ERRORBAR_EMIT_HAS_STYLE_INDEX: u32 = 1;
/// `@workgroup_size` of every emit entry.
const EMIT_WORKGROUP: u32 = 64;
/// The quads of one error bar (`vs_main`'s 36 vertices).
const ERRORBAR_QUADS: u32 = 6;
/// The quads of one histogram bin (`BAR_VERTICES_PER_INSTANCE`).
const BAR_QUADS: u32 = 5;
/// The outline quads of a selected bin (`BAR_SELECTION_VERTICES`).
const BAR_SELECTION_QUADS: u32 = 4;
/// The records of one rounded bar body (`bar_emit_body`) and its shape
/// record (`bar_emit_shape`: its fill pattern, #790).
const BODY_RECORDS: u32 = 3;
/// The records of one picked bar's highlight (`bar_emit_highlight`).
const HIGHLIGHT_RECORDS: u32 = 3;
/// The records of one range bar: whisker, body, connector and the body's
/// shape record.
const RANGE_RECORDS: u32 = 5;
/// The records of one box beyond its draw's quads: its body's second and
/// notch records (`vector_emit_box_plots`).
const BOX_EXTRA_RECORDS: u32 = 2;
/// The records of one picked box: the highlight's and its notch.
const BOX_HIGHLIGHT_RECORDS: u32 = HIGHLIGHT_RECORDS + 1;
/// The records of one violin segment (`bar_emit_violin`).
const VIOLIN_RECORDS: u32 = 2;
/// A series' body layers in draw order (`issue_series_data`): histogram
/// bins, their envelope, a box plot's violins, category or range bars or
/// boxes, the bars' error bars (#902), a box plot's raw points, stems,
/// error bars, the line and the markers, after a heat map's cells, which
/// every other layer covers (#792).
const BODY_LAYERS: usize = 11;
/// The quads of one bar error bar (`BAR_ERROR_VERTICES`, #902).
const BAR_ERROR_QUADS: u32 = 3;

/// Which emit entry a dispatch runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EmitEntry {
    /// `vector_emit_markers`: markers and picked rings.
    Markers,
    /// `vector_emit_line_pieces`: a line's stroke pieces.
    LinePieces,
    /// `vector_emit_area_pieces`: a line's fill pieces.
    AreaPieces,
    /// `vector_emit_errorbars`: the quads of error bars.
    ErrorBars,
    /// `vector_emit_stems`: stems.
    Stems,
    /// `vector_emit_bars`: a histogram's bins.
    Bars,
    /// `vector_emit_bar_envelope`: a histogram's subpixel bins, one quad
    /// per pixel column.
    BarEnvelope,
    /// `vector_emit_bar_selection`: a selected bin's outline.
    BarSelection,
    /// `vector_emit_category_bars`: a category bar series' bars.
    CategoryBars,
    /// `vector_emit_category_bar_selection`: a picked category bar.
    CategoryBarSelection,
    /// `vector_emit_range_bars`: a range bar series' bars.
    RangeBars,
    /// `vector_emit_range_bar_selection`: a picked range bar.
    RangeBarSelection,
    /// `vector_emit_box_plots`: a box plot's boxes.
    BoxPlots,
    /// `vector_emit_box_plot_selection`: a picked box.
    BoxPlotSelection,
    /// `vector_emit_violins`: a box plot's violins.
    Violins,
    /// `vector_emit_violin_selection`: a picked violin.
    ViolinSelection,
    /// `vector_emit_box_points`: a box plot's raw points.
    BoxPoints,
    /// `vector_emit_box_point_selection`: a picked raw point.
    BoxPointSelection,
    /// `vector_emit_field_cells`: a flat heat map's cells (#792).
    FieldCells,
    /// `vector_emit_field_selection`: a picked heat map cell's outline,
    /// four quads.
    FieldSelection,
    /// `vector_emit_bar_errors`: the error bars of a category or range bar
    /// series (#902).
    BarErrors,
}

impl EmitEntry {
    /// Whether the entry writes a picked bar whose emphasis brightens what
    /// lies under it (`EmphasisStep`).
    fn emphasized(self) -> bool {
        matches!(
            self,
            Self::CategoryBarSelection
                | Self::RangeBarSelection
                | Self::BoxPlotSelection
                | Self::ViolinSelection
        )
    }

    /// How the chunk's records are written, `per` records an instance, and
    /// a picked bar's `part`.
    fn chunk(self, per: u32, part: HighlightPart) -> crate::vector_export::ChunkKind {
        use crate::vector_export::ChunkKind;
        match self {
            Self::Markers | Self::BoxPoints => ChunkKind::Markers,
            Self::LinePieces | Self::Stems => ChunkKind::Strokes,
            Self::AreaPieces => ChunkKind::Fills,
            Self::ErrorBars
            | Self::Bars
            | Self::BarEnvelope
            | Self::BarSelection
            | Self::FieldSelection
            | Self::BarErrors => ChunkKind::Quads,
            Self::CategoryBars => ChunkKind::BarBodies,
            Self::CategoryBarSelection | Self::RangeBarSelection => ChunkKind::BarHighlights(part),
            Self::RangeBars => ChunkKind::RangeBars,
            Self::BoxPlots => ChunkKind::BoxPlots { per, skip: 0 },
            Self::BoxPlotSelection => ChunkKind::BoxHighlights(part),
            Self::Violins => ChunkKind::Violins,
            Self::ViolinSelection => ChunkKind::ViolinHighlights(part),
            Self::BoxPointSelection => ChunkKind::PointRings,
            Self::FieldCells => ChunkKind::Cells,
        }
    }

    /// The entry of a category group layer of `kind` and its records per
    /// instance beyond a box's quads, or `None` for a kind the bar emit
    /// does not write.
    fn of_category(kind: data_render::BarLayerKind) -> Option<Self> {
        use data_render::BarLayerKind;
        Some(match kind {
            BarLayerKind::CategoryBars => Self::CategoryBars,
            BarLayerKind::RangeBars => Self::RangeBars,
            BarLayerKind::BoxPlot => Self::BoxPlots,
            BarLayerKind::Violins => Self::Violins,
            BarLayerKind::BoxPoints => Self::BoxPoints,
            // A tile matrix has no emit entry (#648): `check_marks_panel`
            // refuses its panel.
            BarLayerKind::Histogram
            | BarLayerKind::RangeLinks
            | BarLayerKind::TileMatrix
            | BarLayerKind::Ribbons => {
                return None;
            }
        })
    }

    /// The entry of a picked bar's highlight of `kind`, or `None` for a
    /// highlight the bar emit does not write.
    fn of_selection(kind: data_render::BarLayerKind) -> Option<Self> {
        use data_render::BarLayerKind;
        Some(match kind {
            BarLayerKind::Histogram => Self::BarSelection,
            BarLayerKind::BoxPoints => Self::BoxPointSelection,
            BarLayerKind::CategoryBars => Self::CategoryBarSelection,
            BarLayerKind::RangeBars => Self::RangeBarSelection,
            BarLayerKind::BoxPlot => Self::BoxPlotSelection,
            BarLayerKind::Violins => Self::ViolinSelection,
            BarLayerKind::RangeLinks | BarLayerKind::TileMatrix | BarLayerKind::Ribbons => {
                return None;
            }
        })
    }

    /// The bar emit's entries, in `VectorEmit::bars`' order, or `None` for
    /// the entries of the other modules.
    fn bar_index(self) -> Option<usize> {
        Some(match self {
            Self::Bars => 0,
            Self::BarEnvelope => 1,
            Self::BarSelection => 2,
            Self::CategoryBars => 3,
            Self::CategoryBarSelection => 4,
            Self::RangeBars => 5,
            Self::RangeBarSelection => 6,
            Self::BoxPlots => 7,
            Self::BoxPlotSelection => 8,
            Self::Violins => 9,
            Self::ViolinSelection => 10,
            Self::BoxPoints => 11,
            Self::BoxPointSelection => 12,
            Self::BarErrors => 13,
            _ => return None,
        })
    }
}

/// The bar emit's entry points, by [`EmitEntry::bar_index`].
const BAR_EMIT_ENTRIES: [&str; 14] = [
    "vector_emit_bars",
    "vector_emit_bar_envelope",
    "vector_emit_bar_selection",
    "vector_emit_category_bars",
    "vector_emit_category_bar_selection",
    "vector_emit_range_bars",
    "vector_emit_range_bar_selection",
    "vector_emit_box_plots",
    "vector_emit_box_plot_selection",
    "vector_emit_violins",
    "vector_emit_violin_selection",
    "vector_emit_box_points",
    "vector_emit_box_point_selection",
    "vector_emit_bar_errors",
];

/// The emit modules a vector export needs: one per draw module whose layers
/// it writes, and of the bar emit only the entries its layers use (#795).
#[derive(Clone, Copy, Default)]
pub(crate) struct EmitFamilies {
    markers: bool,
    lines: bool,
    errorbars: bool,
    /// The field emit (#792).
    fields: bool,
    /// The bar emit's entries, bit [`EmitEntry::bar_index`].
    bars: u16,
}

impl EmitFamilies {
    /// Every emit module.
    #[cfg(test)]
    pub(crate) const ALL: Self = Self {
        markers: true,
        lines: true,
        errorbars: true,
        fields: true,
        bars: (1 << BAR_EMIT_ENTRIES.len()) - 1,
    };

    /// The modules the panels of `frame` draw with.
    pub(crate) fn of(frame: &ExportFrame) -> Self {
        let mut families = Self::default();
        let mut bar = |entry: Option<EmitEntry>| {
            if let Some(index) = entry.and_then(EmitEntry::bar_index) {
                families.bars |= 1 << index;
            }
        };
        for s in frame.items.iter().flat_map(|item| &item.series) {
            if let Some(layer) = &s.bar {
                bar(Some(EmitEntry::Bars));
                if layer.envelope.is_some() {
                    bar(Some(EmitEntry::BarEnvelope));
                }
            }
            for layer in [&s.violin, &s.category_bars, &s.box_points]
                .into_iter()
                .flatten()
            {
                bar(EmitEntry::of_category(layer.kind));
                if layer.errors.is_some() {
                    bar(Some(EmitEntry::BarErrors));
                }
            }
            for layer in &s.selected_bars {
                bar(EmitEntry::of_selection(layer.kind));
            }
        }
        for s in frame.items.iter().flat_map(|item| &item.series) {
            families.markers |= s.scatter.is_some() || !s.picked.is_empty();
            families.lines |= s.line.is_some() || s.area.is_some();
            families.errorbars |= s.errorbar.is_some() || s.stem.is_some();
            families.fields |= s.field.is_some();
        }
        families
    }
}

/// The emit pipelines and the layouts and neutral bindings they are
/// dispatched with, each module compiled on the first export that writes
/// its layers.
pub(in crate::renderer) struct VectorEmit {
    /// The shader set the emit was compiled for: the renderer's, so a
    /// chart with an axis break or a probability axis places its marks as
    /// its draw does.
    set: crate::shader_assembly::AssemblySet,
    layout: wgpu::PipelineLayout,
    /// Group 3: the value map (0, 1), the pool (2), the output (3), the
    /// parameters (4) and a line's arc pairs (5).
    group3: wgpu::BindGroupLayout,
    /// The style map of a layer without one: no slot, no override, no
    /// index, so the style map resolves to the layer's style.
    neutral_style_map: data_render::ScatterStyleMap,
    /// `vector_emit_markers`.
    markers: Option<wgpu::ComputePipeline>,
    /// `vector_emit_line_pieces` and `vector_emit_area_pieces`.
    lines: Option<[wgpu::ComputePipeline; 2]>,
    /// `vector_emit_errorbars` and `vector_emit_stems`.
    errorbars: Option<[wgpu::ComputePipeline; 2]>,
    /// The field emit's layout: the field draw's groups 0 to 2 (its own
    /// group 2) and the emit's group 3 (#792).
    field_layout: wgpu::PipelineLayout,
    /// The field emit's group 3: `group3`'s bindings and a picked cell's
    /// selection (12).
    field_group3: wgpu::BindGroupLayout,
    /// `vector_emit_field_cells` and `vector_emit_field_selection`.
    fields: Option<[wgpu::ComputePipeline; 2]>,
    /// The bar emit's layout: the draw's groups 0 to 2 (a bar style map at
    /// 2) and its own group 3, `bar_group3`: the envelope's pool, params and
    /// winners (0, 1, 2; 2 the pool for the bins), the output (3), the
    /// parameters (4), a category group's pool, params and lane table
    /// (8, 9, 10) and a highlight's own style, its ring (12).
    bar_layout: wgpu::PipelineLayout,
    bar_group3: wgpu::BindGroupLayout,
    /// The bar style map of a histogram without one.
    neutral_bar_style_map: data_render::BarStyleMap,
    /// The bar emit's module, made on the first export with a bar layer.
    bar_module: Option<wgpu::ShaderModule>,
    /// [`BAR_EMIT_ENTRIES`], each compiled on the first export that writes
    /// its layers (#795).
    bars: [Option<wgpu::ComputePipeline>; BAR_EMIT_ENTRIES.len()],
}

impl VectorEmit {
    fn pipeline(&self, entry: EmitEntry) -> Option<&wgpu::ComputePipeline> {
        match entry {
            EmitEntry::Markers => self.markers.as_ref(),
            EmitEntry::LinePieces => self.lines.as_ref().map(|p| &p[0]),
            EmitEntry::AreaPieces => self.lines.as_ref().map(|p| &p[1]),
            EmitEntry::ErrorBars => self.errorbars.as_ref().map(|p| &p[0]),
            EmitEntry::Stems => self.errorbars.as_ref().map(|p| &p[1]),
            EmitEntry::FieldCells => self.fields.as_ref().map(|p| &p[0]),
            EmitEntry::FieldSelection => self.fields.as_ref().map(|p| &p[1]),
            bar => {
                let index = bar.bar_index()?;
                self.bars[index].as_ref()
            }
        }
    }
}

impl Renderer {
    /// Compile the emit modules of `families` for the renderer's shader set
    /// unless they are compiled.
    pub(in crate::renderer) fn ensure_vector_emit(&mut self, families: EmitFamilies) -> Result<()> {
        let set = self.pipelines.shaders.set;
        if self.vector_emit.as_ref().is_none_or(|emit| emit.set != set) {
            self.vector_emit = Some(self.vector_emit_layouts(set)?);
        }
        let device = &self.device;
        let cache = self.pipeline_cache.as_ref();
        let Some(emit) = self.vector_emit.as_mut() else {
            return Err(FiggyError::internal("the emit layouts were just made"));
        };
        if families.markers && emit.markers.is_none() {
            let [markers] = emit_pipelines(
                device,
                cache,
                &emit.layout,
                "figgy vector marks marker emit shader",
                data_render::SCATTER_EMIT_SHADER_BY_SET.of(set).source(),
                ["vector_emit_markers"],
            );
            emit.markers = Some(markers);
        }
        if families.lines && emit.lines.is_none() {
            emit.lines = Some(emit_pipelines(
                device,
                cache,
                &emit.layout,
                "figgy vector marks line emit shader",
                data_render::LINE_EMIT_SHADER_BY_SET.of(set).source(),
                ["vector_emit_line_pieces", "vector_emit_area_pieces"],
            ));
        }
        if families.errorbars && emit.errorbars.is_none() {
            emit.errorbars = Some(emit_pipelines(
                device,
                cache,
                &emit.layout,
                "figgy vector marks error bar emit shader",
                data_render::ERRORBAR_EMIT_SHADER_BY_SET.of(set).source(),
                ["vector_emit_errorbars", "vector_emit_stems"],
            ));
        }
        if families.fields && emit.fields.is_none() {
            emit.fields = Some(emit_pipelines(
                device,
                cache,
                &emit.field_layout,
                "figgy vector marks field emit shader",
                data_render::FIELD_EMIT_SHADER_BY_SET.of(set).source(),
                ["vector_emit_field_cells", "vector_emit_field_selection"],
            ));
        }
        for (index, entry) in BAR_EMIT_ENTRIES.into_iter().enumerate() {
            if families.bars & (1 << index) == 0 || emit.bars[index].is_some() {
                continue;
            }
            let module = emit.bar_module.get_or_insert_with(|| {
                emit_module(
                    device,
                    "figgy vector marks bar emit shader",
                    data_render::BAR_EMIT_SHADER_BY_SET.of(set).source(),
                )
            });
            emit.bars[index] = Some(emit_pipeline(
                device,
                cache,
                &emit.bar_layout,
                module,
                entry,
            ));
        }
        Ok(())
    }

    /// The layouts and neutral bindings every emit module of `set` is
    /// dispatched with.
    fn vector_emit_layouts(&self, set: crate::shader_assembly::AssemblySet) -> Result<VectorEmit> {
        let device = &self.device;
        let uniform = crate::gpu_compile::uniform_entry;
        let storage = crate::gpu_compile::storage_entry;
        let group3 = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("figgy vector marks emit group 3"),
                entries: &[
                    uniform(0),
                    storage(1, true),
                    storage(2, true),
                    storage(3, false),
                    uniform(4),
                    storage(5, true),
                ],
            },
        );
        let layout = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("figgy vector marks emit layout"),
                bind_group_layouts: &[
                    Some(&self.transform_bgl),
                    Some(&self.style_bgl),
                    Some(&self.per_point_style_map_bgl),
                    Some(&group3),
                ],
                immediate_size: 0,
            },
        );
        let field_group3 = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("figgy vector marks field emit group 3"),
                entries: &[
                    uniform(0),
                    storage(1, true),
                    storage(2, true),
                    storage(3, false),
                    uniform(4),
                    storage(5, true),
                    uniform(12),
                ],
            },
        );
        let field_layout = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("figgy vector marks field emit layout"),
                bind_group_layouts: &[
                    Some(&self.transform_bgl),
                    Some(&self.style_bgl),
                    Some(&self.field_bgl),
                    Some(&field_group3),
                ],
                immediate_size: 0,
            },
        );
        let bar_group3 = crate::gpu_compile::bind_group_layout(
            device,
            &wgpu::BindGroupLayoutDescriptor {
                label: Some("figgy vector marks bar emit group 3"),
                entries: &[
                    storage(0, true),
                    uniform(1),
                    storage(2, true),
                    storage(3, false),
                    uniform(4),
                    storage(8, true),
                    uniform(9),
                    storage(10, true),
                    uniform(12),
                ],
            },
        );
        let bar_layout = crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some("figgy vector marks bar emit layout"),
                bind_group_layouts: &[
                    Some(&self.transform_bgl),
                    Some(&self.style_bgl),
                    Some(&self.per_point_style_map_bgl),
                    Some(&bar_group3),
                ],
                immediate_size: 0,
            },
        );
        let neutral_bar_style_map = data_render::create_bar_style_map_with_slots(
            device,
            &self.per_point_style_map_bgl,
            &[],
            &[],
        )?;
        let neutral_style_map = data_render::create_scatter_style_map::<
            data_render::ScatterStyleSlotGpu,
            data_render::ScatterStyleOverrideGpu,
        >(
            device,
            &self.per_point_style_map_bgl,
            &[],
            &[],
            data_render::ScatterStyleMapMeta {
                style_count: 0,
                override_count: 0,
                has_index: 0,
                _pad: 0,
            },
        )?;
        Ok(VectorEmit {
            set,
            layout,
            group3,
            neutral_style_map,
            markers: None,
            lines: None,
            errorbars: None,
            field_layout,
            field_group3,
            fields: None,
            bar_layout,
            bar_group3,
            neutral_bar_style_map,
            bar_module: None,
            bars: Default::default(),
        })
    }
}

/// Compile `source` and the pipelines of its emit `entries`.
fn emit_pipelines<const N: usize>(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    layout: &wgpu::PipelineLayout,
    label: &'static str,
    source: String,
    entries: [&'static str; N],
) -> [wgpu::ComputePipeline; N] {
    let shader = emit_module(device, label, source);
    entries.map(|entry| emit_pipeline(device, cache, layout, &shader, entry))
}

/// An emit module from `source`.
fn emit_module(device: &wgpu::Device, label: &'static str, source: String) -> wgpu::ShaderModule {
    crate::gpu_compile::shader_module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        },
    )
}

/// The compute pipeline of `module`'s emit `entry`.
fn emit_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    entry: &'static str,
) -> wgpu::ComputePipeline {
    crate::gpu_compile::compute_pipeline(
        device,
        cache,
        &wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: Some(layout),
            module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        },
    )
}

/// The next dispatch of a layer from instance `next`: whole instances, as
/// many as a chunk holds, or, where one instance has more records than a
/// chunk holds (a box with more outliers than that, `vector_emit_box_plots`
/// reads the first record as its flags), one chunk of that instance's
/// records from record `skip` (rule 10: nothing is capped, an instance is
/// written in as many chunks as it takes).
struct Window {
    /// The instances dispatched.
    count: u32,
    /// The records per dispatched instance, and the first one's record
    /// within its instance.
    per: u32,
    skip: u32,
    /// Where the next dispatch starts.
    next: u32,
    skip_after: u32,
}

impl Window {
    fn of(source: &EmitSource<'_>, next: u32, skip: u32) -> Result<Self> {
        let per = source.per.max(1);
        if per <= CHUNK_RECORDS {
            let count = (source.count - next).min(CHUNK_RECORDS / per);
            return Ok(Self {
                count,
                per,
                skip: 0,
                next: next + count,
                skip_after: 0,
            });
        }
        if source.entry != EmitEntry::BoxPlots {
            return Err(FiggyError::internal(
                "only a box's records are written in parts of an instance",
            ));
        }
        let n = (per - skip).min(CHUNK_RECORDS);
        let done = skip + n >= per;
        Ok(Self {
            count: 1,
            per: n,
            skip,
            next: if done { next + 1 } else { next },
            skip_after: if done { 0 } else { skip + n },
        })
    }

    /// The window's chunk of `source` from instance `first`, written as
    /// `part` says.
    fn chunk(
        &self,
        renderer: &Renderer,
        source: &EmitSource<'_>,
        first: u32,
        part: HighlightPart,
        buffers: &MarksBuffers,
        viewport: Rect,
    ) -> Result<Option<MarksChunk>> {
        let mut dispatched = *source;
        let kind = if self.per == source.per.max(1) {
            source.entry.chunk(self.per, part)
        } else {
            dispatched.per = self.per;
            dispatched.flags = self.skip;
            crate::vector_export::ChunkKind::BoxPlots {
                per: self.per,
                skip: self.skip,
            }
        };
        renderer.marks_chunk(&dispatched, first, self.count, kind, buffers, viewport)
    }
}

/// One emit dispatch's inputs: a layer's bind groups and columns.
#[derive(Clone, Copy)]
struct EmitSource<'a> {
    entry: EmitEntry,
    transform_bg: &'a wgpu::BindGroup,
    style_bg: &'a wgpu::BindGroup,
    style_map_bg: Option<&'a wgpu::BindGroup>,
    value_map: Option<&'a data_render::PointValueMapBuffers>,
    pool_buffer: &'a wgpu::Buffer,
    /// A dashed line's arc pairs.
    arc: Option<&'a wgpu::Buffer>,
    /// A bar emit's group 3 buffers.
    bar: Option<BarBuffers<'a>>,
    /// A picked heat map cell's selection, which the field emit's group 3
    /// binds (12).
    cell: Option<data_render::DataSelectionGpu>,
    /// A highlighted row set's lane base and the rows the draw has
    /// (`EMIT_ROWS`, #651): instance `i` writes row `rows[i]`.
    rows: Option<(u32, u32)>,
    /// The columns the entry reads, by its lane base order.
    columns: [Option<ColumnHandle>; 8],
    flags: u32,
    /// The instances the layer draws: `first..first + count`.
    first: u32,
    count: u32,
    /// Records per instance.
    per: u32,
}

/// What a bar emit binds in its group 3 beside the pool, the output and
/// the parameters: a histogram envelope's params and winners, or a
/// category group's params and lane table.
#[derive(Clone, Copy, Default)]
struct BarBuffers<'a> {
    envelope: Option<(&'a wgpu::Buffer, &'a wgpu::Buffer)>,
    category: Option<(&'a wgpu::Buffer, &'a wgpu::Buffer)>,
    /// A highlight's own style buffer, which holds its ring.
    ring: Option<&'a wgpu::Buffer>,
}

/// The segments of a polyline of `points` points.
fn segments(points: usize) -> u32 {
    points.saturating_sub(1).min(u32::MAX as usize) as u32
}

/// The step pieces of a strip of `verts_per_instance` vertices per
/// segment: `strip_vertex_count` gives `6 * pieces - 2`.
fn strip_pieces(verts_per_instance: u32) -> u32 {
    (verts_per_instance + 2) / 6
}

impl<'a> EmitSource<'a> {
    /// A flat heat map's cells (#792): one record each, read by the field's
    /// own group 2 (bound where a style map is). `check_marks_panel` refuses
    /// a grid whose cells a `u32` cannot index.
    fn field(layer: &'a PreparedFieldLayer, transform: Option<&'a wgpu::BindGroup>) -> Self {
        let cells = if layer.drawable { layer.cells } else { 0 };
        Self {
            entry: EmitEntry::FieldCells,
            transform_bg: transform.unwrap_or(&layer.transform_bg),
            style_bg: &layer.style_bg,
            style_map_bg: Some(&layer.field_bg),
            value_map: None,
            pool_buffer: &layer.pool_buffer,
            arc: None,
            bar: None,
            cell: None,
            rows: None,
            columns: [None; 8],
            flags: 0,
            first: 0,
            count: u32::try_from(cells).unwrap_or(0),
            per: 1,
        }
    }

    /// A picked heat map cell's outline: the field's own bindings and the
    /// selection its highlight draw binds; `None` for a highlight the
    /// field emit does not write (a vector cell, a contour, a mesh).
    fn field_selection(
        field: &'a PreparedFieldLayer,
        layer: &'a PreparedFieldSelectionLayer,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> Option<Self> {
        let cell = layer.emit_cell?;
        let mut source = Self::field(field, transform);
        source.entry = EmitEntry::FieldSelection;
        source.cell = Some(cell);
        // One picked cell, or each cell of a highlighted row set (#651).
        source.first = layer.instances.start;
        source.count = if layer.drawable {
            layer.instances.end.saturating_sub(layer.instances.start)
        } else {
            0
        };
        source.per = 4;
        Some(source)
    }

    fn area(layer: &'a PreparedAreaLayer, transform: Option<&'a wgpu::BindGroup>) -> Self {
        let points = layer
            .x
            .len_values
            .min(layer.y.len_values)
            .min(layer.base.len_values);
        Self {
            entry: EmitEntry::AreaPieces,
            transform_bg: transform.unwrap_or(&layer.transform_bg),
            style_bg: &layer.style_bg,
            style_map_bg: None,
            value_map: None,
            pool_buffer: &layer.pool_buffer,
            arc: None,
            bar: None,
            cell: None,
            rows: None,
            columns: [
                Some(layer.x),
                Some(layer.y),
                Some(layer.base),
                None,
                None,
                None,
                None,
                None,
            ],
            flags: 0,
            first: 0,
            count: segments(points),
            per: strip_pieces(layer.verts_per_instance),
        }
    }

    fn line(layer: &'a PreparedLineLayer, transform: Option<&'a wgpu::BindGroup>) -> Self {
        let arc = layer.arc.as_ref().map(|(buffer, _)| buffer);
        Self {
            entry: EmitEntry::LinePieces,
            transform_bg: transform.unwrap_or(&layer.transform_bg),
            style_bg: &layer.style_bg,
            style_map_bg: None,
            value_map: None,
            pool_buffer: &layer.pool_buffer,
            arc,
            bar: None,
            cell: None,
            rows: None,
            columns: [
                Some(layer.x),
                Some(layer.y),
                None,
                None,
                None,
                None,
                None,
                None,
            ],
            flags: if arc.is_some() { LINE_EMIT_HAS_ARC } else { 0 },
            first: 0,
            count: segments(layer.x.len_values.min(layer.y.len_values)),
            per: strip_pieces(layer.verts_per_instance),
        }
    }

    /// An error bar layer, or a stem layer with `stems`.
    fn errorbar(
        layer: &'a PreparedErrorBarLayer,
        transform: Option<&'a wgpu::BindGroup>,
        stems: bool,
    ) -> Self {
        // `draw_errorbar_layer`'s count: a stem binds filler columns as
        // long as its own.
        let count = [
            layer.x.len_values,
            layer.y.len_values,
            layer.err_y_lo.len_values,
            layer.err_y_hi.len_values,
            layer.err_x_lo.len_values,
            layer.err_x_hi.len_values,
        ]
        .into_iter()
        .min()
        .unwrap_or(0)
        .min(u32::MAX as usize) as u32;
        let style_index = layer.style_index.filter(|_| !stems);
        Self {
            entry: if stems {
                EmitEntry::Stems
            } else {
                EmitEntry::ErrorBars
            },
            transform_bg: transform.unwrap_or(&layer.transform_bg),
            style_bg: &layer.style_bg,
            style_map_bg: layer.style_map_bg.as_ref().filter(|_| !stems),
            value_map: None,
            pool_buffer: &layer.pool_buffer,
            arc: None,
            bar: None,
            cell: None,
            rows: None,
            columns: [
                Some(layer.x),
                Some(layer.y),
                Some(layer.err_y_lo),
                Some(layer.err_y_hi),
                Some(layer.err_x_lo),
                Some(layer.err_x_hi),
                style_index,
                None,
            ],
            flags: if style_index.is_some() {
                ERRORBAR_EMIT_HAS_STYLE_INDEX
            } else {
                0
            },
            first: 0,
            count,
            per: if stems { 1 } else { ERRORBAR_QUADS },
        }
    }

    fn scatter(layer: &'a PreparedScatterLayer, transform: Option<&'a wgpu::BindGroup>) -> Self {
        let mut source = Self::markers(
            transform.unwrap_or(&layer.transform_bg),
            &layer.style_bg,
            layer.style_map_bg.as_ref(),
            layer.value_map.as_ref(),
            &layer.pool_buffer,
            [layer.x, layer.y],
            [layer.style_index, layer.color_value, layer.size_value],
        );
        source.count = layer
            .x
            .len_values
            .min(layer.y.len_values)
            .min(u32::MAX as usize) as u32;
        source
    }

    fn ring(layer: &'a PreparedPickRingLayer, transform: Option<&'a wgpu::BindGroup>) -> Self {
        let mut source = Self::markers(
            transform.unwrap_or(&layer.transform_bg),
            &layer.style_bg,
            layer.style_map_bg.as_ref(),
            layer.value_map.as_ref(),
            &layer.pool_buffer,
            [layer.x, layer.y],
            [layer.style_index, layer.color_value, layer.size_value],
        );
        source.flags |= EMIT_RING;
        source.first = layer.instance;
        source.count = 1;
        // A highlight's rings: one per row of its set, in the ring's style.
        if let (Some(count), Some(rows)) = (layer.highlight, layer.emit_rows.as_ref()) {
            source.style_bg = &rows.style_bg;
            source.first = 0;
            source.count = count;
            source.rows = Some((rows.rows, rows.drawn));
        }
        source
    }

    /// The marker emit of a layer's bind groups, its coordinates and its
    /// optional style index, colour and size values.
    fn markers(
        transform_bg: &'a wgpu::BindGroup,
        style_bg: &'a wgpu::BindGroup,
        style_map_bg: Option<&'a wgpu::BindGroup>,
        value_map: Option<&'a data_render::PointValueMapBuffers>,
        pool_buffer: &'a wgpu::Buffer,
        [x, y]: [ColumnHandle; 2],
        optional: [Option<ColumnHandle>; 3],
    ) -> Self {
        let mut flags = 0;
        for (column, bit) in
            optional
                .iter()
                .zip([EMIT_HAS_STYLE_INDEX, EMIT_HAS_COLOR, EMIT_HAS_SIZE])
        {
            if column.is_some() {
                flags |= bit;
            }
        }
        let [style_index, color, size] = optional;
        Self {
            entry: EmitEntry::Markers,
            transform_bg,
            style_bg,
            style_map_bg,
            value_map,
            pool_buffer,
            arc: None,
            bar: None,
            cell: None,
            rows: None,
            columns: [Some(x), Some(y), style_index, color, size, None, None, None],
            flags,
            first: 0,
            count: 0,
            per: 1,
        }
    }
}

impl<'a> EmitSource<'a> {
    /// A histogram's bins.
    fn histogram(layer: &'a PreparedBarLayer, transform: Option<&'a wgpu::BindGroup>) -> Self {
        Self {
            entry: EmitEntry::Bars,
            transform_bg: transform.unwrap_or(&layer.transform_bg),
            style_bg: &layer.style_bg,
            style_map_bg: layer.style_map_bg.as_ref(),
            value_map: None,
            pool_buffer: &layer.pool_buffer,
            arc: None,
            bar: Some(BarBuffers::default()),
            cell: None,
            rows: None,
            columns: [
                Some(layer.edges),
                Some(layer.values),
                None,
                None,
                None,
                None,
                None,
                None,
            ],
            flags: 0,
            first: 0,
            count: data_render::bar_instance_count(layer.edges.len_values, layer.values.len_values),
            per: BAR_QUADS,
        }
    }

    /// A histogram's envelope: its subpixel bins, one quad per pixel column.
    fn envelope(
        layer: &'a PreparedBarLayer,
        envelope: &'a data_render::bar_envelope::Snapshot,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> Self {
        let mut source = Self::histogram(layer, transform);
        source.entry = EmitEntry::BarEnvelope;
        source.style_map_bg = Some(envelope.style_map());
        source.bar = Some(BarBuffers {
            envelope: Some(envelope.buffers()),
            category: None,
            ring: None,
        });
        source.columns = [None; 8];
        // `Snapshot::draw`'s instances: none for an empty histogram.
        source.count = if source.count == 0 {
            0
        } else {
            envelope.pixels()
        };
        source.per = 1;
        source
    }

    /// A category group layer's bars, boxes, violins or raw points.
    fn category(
        layer: &'a PreparedCategoryBarLayer,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> Option<Self> {
        let entry = EmitEntry::of_category(layer.kind)?;
        let per = match entry {
            EmitEntry::CategoryBars => BODY_RECORDS,
            EmitEntry::RangeBars => RANGE_RECORDS,
            // The draw's quads of a box, its outliers' included.
            EmitEntry::BoxPlots => {
                layer.vertices / data_render::BOX_PLOT_QUAD_VERTICES + BOX_EXTRA_RECORDS
            }
            EmitEntry::Violins => VIOLIN_RECORDS,
            _ => 1,
        };
        Some(Self::category_data(
            entry,
            &layer.data,
            transform.unwrap_or(&layer.transform_bg),
            &layer.style_bg,
            0,
            layer.count,
            per,
        ))
    }

    /// A category or range bar layer's error bars (#902): three quads a
    /// bar, as the draw's `BAR_ERROR_VERTICES`; `None` without them.
    fn bar_errors(
        layer: &'a PreparedCategoryBarLayer,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> Option<Self> {
        layer.errors.as_ref()?;
        let mut source = Self::category_data(
            EmitEntry::BarErrors,
            &layer.data,
            transform.unwrap_or(&layer.transform_bg),
            &layer.style_bg,
            0,
            layer.count,
            BAR_ERROR_QUADS,
        );
        // `BAR_ERROR_EMIT_RANGE`: a range bar's error bar stands at its end.
        source.flags = u32::from(layer.kind == data_render::BarLayerKind::RangeBars);
        Some(source)
    }

    /// An emit of a category group's `data`, instances `first..first +
    /// count`.
    fn category_data(
        entry: EmitEntry,
        data: &'a data_render::CategoryBarData,
        transform_bg: &'a wgpu::BindGroup,
        style_bg: &'a wgpu::BindGroup,
        first: u32,
        count: u32,
        per: u32,
    ) -> Self {
        Self {
            entry,
            transform_bg,
            style_bg,
            style_map_bg: Some(&data.style_map),
            value_map: None,
            pool_buffer: &data.pool,
            arc: None,
            bar: Some(BarBuffers {
                envelope: None,
                category: Some((&data.params, &data.lanes)),
                ring: None,
            }),
            cell: None,
            rows: None,
            columns: [None; 8],
            flags: 0,
            first,
            count,
            per,
        }
    }

    /// A selected bar's highlight, or `None` for a highlight the bar emit
    /// does not write.
    fn bar_selection(
        layer: &'a PreparedBarSelectionLayer,
        transform: Option<&'a wgpu::BindGroup>,
    ) -> Option<Self> {
        let transform_bg = transform.unwrap_or(&layer.transform_bg);
        let entry = match layer.kind {
            data_render::BarLayerKind::Histogram => {
                // A highlight's outlines: one per row of its set, in the
                // outline's style as a plain style group (#651).
                let highlight = layer.emit_rows.as_ref();
                return Some(Self {
                    entry: EmitEntry::BarSelection,
                    transform_bg,
                    style_bg: highlight.map_or(&layer.style_bg, |rows| &rows.style_bg),
                    style_map_bg: layer.style_map_bg.as_ref(),
                    value_map: None,
                    pool_buffer: &layer.pool_buffer,
                    arc: None,
                    bar: Some(BarBuffers::default()),
                    cell: None,
                    rows: highlight.map(|rows| (rows.rows, rows.drawn)),
                    columns: [
                        Some(layer.edges),
                        Some(layer.values),
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                    ],
                    flags: 0,
                    first: layer.instance,
                    count: if highlight.is_some() {
                        layer.instances
                    } else {
                        1
                    },
                    per: BAR_SELECTION_QUADS,
                });
            }
            data_render::BarLayerKind::BoxPoints => {
                // The point's ring, in the highlight's own style.
                let data = layer.category.as_ref()?;
                return Some(Self::category_data(
                    EmitEntry::BoxPointSelection,
                    data,
                    transform_bg,
                    &layer.style_bg,
                    layer.instance,
                    layer.instances,
                    1,
                ));
            }
            data_render::BarLayerKind::CategoryBars => {
                (EmitEntry::CategoryBarSelection, HIGHLIGHT_RECORDS)
            }
            data_render::BarLayerKind::RangeBars => {
                (EmitEntry::RangeBarSelection, HIGHLIGHT_RECORDS)
            }
            data_render::BarLayerKind::BoxPlot => {
                (EmitEntry::BoxPlotSelection, BOX_HIGHLIGHT_RECORDS)
            }
            data_render::BarLayerKind::Violins => (EmitEntry::ViolinSelection, VIOLIN_RECORDS),
            data_render::BarLayerKind::RangeLinks
            | data_render::BarLayerKind::TileMatrix
            | data_render::BarLayerKind::Ribbons => {
                return None;
            }
        };
        let (entry, per) = entry;
        // The body style, resolved as the body draws, and the highlight's
        // ring (and a violin's category and half) from its own style
        // buffer.
        let data = layer.category.as_ref()?;
        let styles = layer.emit_styles.as_ref()?;
        let mut source = Self::category_data(
            entry,
            data,
            transform_bg,
            &styles.body,
            layer.instance,
            layer.instances,
            per,
        );
        if let Some(bar) = source.bar.as_mut() {
            bar.ring = Some(&styles.ring);
        }
        Some(source)
    }
}

/// The group 0 series `series` is written with in piece `piece`, which the
/// panel draws at `panel` (`None`: at its own transform, which the series'
/// layers hold): the series' own moved piece transform when it is drawn
/// beside its data (#903), as the raster's `own_piece_layers` draws it.
fn piece_group0<'a>(
    series: &'a PreparedSeries,
    piece: usize,
    panel: Option<&'a wgpu::BindGroup>,
) -> Option<&'a wgpu::BindGroup> {
    series
        .piece_binding(
            piece,
            panel.map(|plain| super::frame::PieceBinding {
                plain,
                genomic: None,
            }),
        )
        .map(|binding| binding.plain)
}

/// Picked highlight `ring` of series `series` of a panel piece: its
/// selected bars, its selected heat map cells, then its pick rings, in the
/// order the draw issues them; `None` past the series' last.
fn picked_source<'a>(
    series: &'a PreparedSeries,
    ring: usize,
    piece: usize,
    transform: Option<&'a wgpu::BindGroup>,
) -> Result<Option<EmitSource<'a>>> {
    let transform = piece_group0(series, piece, transform);
    let bars = series.selected_bars.len();
    let fields = series.selected_fields.len();
    Ok(match ring.checked_sub(bars) {
        None => Some(
            EmitSource::bar_selection(&series.selected_bars[ring], transform).ok_or(
                FiggyError::internal("a marks panel's bar highlights are ones the emit writes"),
            )?,
        ),
        Some(cell) if cell < fields => Some(
            series
                .field
                .as_ref()
                .and_then(|field| {
                    EmitSource::field_selection(field, &series.selected_fields[cell], transform)
                })
                .ok_or(FiggyError::internal(
                    "a marks panel's cell highlights are ones the emit writes",
                ))?,
        ),
        Some(ring) => series
            .picked
            .get(ring - fields)
            .map(|layer| EmitSource::ring(layer, transform)),
    })
}

/// Body layer `layer` of a panel piece whose series are `series`: the area
/// fill of series `layer` below the series count, then [`BODY_LAYERS`] per
/// series; `None` where the series has no such layer.
fn body_source<'a>(
    series: &'a [PreparedSeries],
    layer: usize,
    piece: usize,
    transform: Option<&'a wgpu::BindGroup>,
) -> Option<EmitSource<'a>> {
    // Every series' fill, then every series' bodies in
    // `issue_series_data`'s order.
    match layer.checked_sub(series.len()) {
        None => series[layer]
            .area
            .as_ref()
            .map(|l| EmitSource::area(l, piece_group0(&series[layer], piece, transform))),
        Some(body) => {
            let s = &series[body / BODY_LAYERS];
            let transform = piece_group0(s, piece, transform);
            match body % BODY_LAYERS {
                0 => s.field.as_ref().map(|l| EmitSource::field(l, transform)),
                1 => s.bar.as_ref().map(|l| EmitSource::histogram(l, transform)),
                2 => s.bar.as_ref().and_then(|l| {
                    l.envelope
                        .as_ref()
                        .map(|e| EmitSource::envelope(l, e, transform))
                }),
                3 => s
                    .violin
                    .as_ref()
                    .and_then(|l| EmitSource::category(l, transform)),
                4 => s
                    .category_bars
                    .as_ref()
                    .and_then(|l| EmitSource::category(l, transform)),
                5 => s
                    .category_bars
                    .as_ref()
                    .and_then(|l| EmitSource::bar_errors(l, transform)),
                6 => s
                    .box_points
                    .as_ref()
                    .and_then(|l| EmitSource::category(l, transform)),
                7 => s
                    .stem
                    .as_ref()
                    .map(|l| EmitSource::errorbar(l, transform, true)),
                8 => s
                    .errorbar
                    .as_ref()
                    .map(|l| EmitSource::errorbar(l, transform, false)),
                9 => s.line.as_ref().map(|l| EmitSource::line(l, transform)),
                _ => s
                    .scatter
                    .as_ref()
                    .map(|l| EmitSource::scatter(l, transform)),
            }
        }
    }
}

/// Which pass of a panel's data slot the cursor is in: the fills and bodies
/// of every piece, then the picked highlights of every piece.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MarksStage {
    Bodies,
    Picked,
    Done,
}

/// Where a picked bar's highlight is (#752). The draw adds the bar's
/// emphasis to everything under its inside, so the export writes the
/// highlight's region first (a clip and the emphasis, `HighlightPart::
/// Region`), then the piece's body layers and the highlights written
/// before it again inside it, brightened (`HighlightPart::Over`), and last
/// the ring (`HighlightPart::Ring`), which closes the region.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EmphasisStep {
    /// The highlight's region next.
    Region,
    /// The piece's body layer `layer` again, from instance `next`, in the
    /// writer's emphasis pass `pass` (`VectorOut::emphasis_passes`).
    Under {
        layer: usize,
        next: u32,
        skip: u32,
        pass: usize,
    },
    /// The highlight's ring next.
    Ring,
}

/// The buffers one export's marks are emitted and read through: the
/// output the emit writes and its `MAP_READ` copy, each
/// [`crate::vector_export::VECTOR_MARKS_CHUNK_BYTES`].
pub(crate) struct MarksBuffers {
    output: TrackedBuffer,
    readback: TrackedBuffer,
}

/// A panel's marks being written (#752): where the next dispatch starts.
pub(crate) struct MarksCursor {
    panel: usize,
    stage: MarksStage,
    piece: usize,
    /// The layer of the current piece in the `Bodies` stage: the area fill
    /// of series `layer` below the series count, then [`BODY_LAYERS`] per
    /// series.
    layer: usize,
    /// The series of the current piece in the `Picked` stage.
    series: usize,
    /// The picked highlight of `series` in the `Picked` stage.
    ring: usize,
    /// The first instance of the next dispatch of the current layer, and
    /// the first record of it when an instance has more records than a
    /// chunk holds (`Window`).
    next: u32,
    skip: u32,
    /// The clip the writer has open for the current piece: the piece, or
    /// the panel while markers drawn whole past the plot edge are written
    /// (#895).
    clipped: Option<crate::layout::Rect>,
    /// Where the current picked bar's highlight is, and the instances its
    /// region was written for, which its ring is written for too.
    emphasis: EmphasisStep,
    span: (u32, u32),
}

impl MarksCursor {
    /// The cursor at the start of panel `panel`'s marks.
    pub(crate) fn new(panel: usize) -> Self {
        Self {
            panel,
            stage: MarksStage::Bodies,
            piece: 0,
            layer: 0,
            series: 0,
            ring: 0,
            next: 0,
            skip: 0,
            clipped: None,
            emphasis: EmphasisStep::Region,
            span: (0, 0),
        }
    }

    /// Move to the next layer of the current piece.
    fn next_layer(&mut self) {
        self.next = 0;
        self.skip = 0;
        match self.stage {
            MarksStage::Picked => self.ring += 1,
            _ => self.layer += 1,
        }
    }

    /// The `earlier`th highlight of the current piece written before the
    /// current one, as `(series, highlight)`; `None` past the last.
    fn earlier_highlight(
        &self,
        series: &[PreparedSeries],
        earlier: usize,
    ) -> Option<(usize, usize)> {
        let mut left = earlier;
        for (s, item) in series.iter().enumerate().take(self.series + 1) {
            let count = if s == self.series {
                self.ring
            } else {
                item.selected_bars.len() + item.selected_fields.len() + item.picked.len()
            };
            if left < count {
                return Some((s, left));
            }
            left -= count;
        }
        None
    }

    /// Move to the next series of the current piece (the `Picked` stage).
    fn next_series(&mut self) {
        self.next = 0;
        self.skip = 0;
        self.ring = 0;
        self.series += 1;
    }

    /// Close the current piece's clip and move to the next piece.
    fn next_piece(&mut self, out: &mut dyn VectorOut) {
        if self.clipped.take().is_some() {
            out.pop_clip();
        }
        self.piece += 1;
        self.layer = 0;
        self.series = 0;
        self.ring = 0;
        self.next = 0;
        self.skip = 0;
    }
}

/// One chunk of marks, dispatched and copied, its map requested: read it
/// with [`Self::write`] once the map has completed.
pub(crate) struct MarksChunk {
    pub(crate) readback: GpuReadback,
    kind: crate::vector_export::ChunkKind,
    /// The readback buffer's tracked owner, held until the readback is
    /// done (as an export ticket holds its target): cancelling or dropping
    /// the export would otherwise retire and destroy the buffer while it
    /// is mapped.
    _owner: TrackedBuffer,
    records: u32,
    viewport: Rect,
}

impl MarksChunk {
    /// After the chunk's wait: write its marks into `out` and unmap it.
    pub(crate) fn write(mut self, out: &mut dyn VectorOut) -> Result<()> {
        let (kind, records, viewport) = (self.kind, self.records, MarksViewport(self.viewport));
        self.readback
            .finish(|bytes| crate::vector_export::write_chunk(out, bytes, kind, records, viewport))
            .map_err(marks_readback_error)
    }
}

/// A chunk's readback failure as a [`FiggyError`].
pub(crate) fn marks_readback_error(error: crate::gpu_readback::ReadbackError) -> FiggyError {
    use crate::gpu_readback::ReadbackError;
    let reason = match error {
        ReadbackError::Poll(error) | ReadbackError::Health(error) => return error,
        ReadbackError::Canceled(error) => format!("map_async sender dropped: {error}"),
        ReadbackError::Map(error) => format!("map_async: {error:?}"),
        ReadbackError::Range(error) => format!("get_mapped_range: {error:?}"),
    };
    FiggyError::GpuResourceAllocationFailed {
        resource: "figgy vector marks readback mapping",
        reason,
    }
}

impl Renderer {
    /// The output and readback buffers of an export with data marks.
    pub(crate) fn marks_buffers(&self) -> Result<MarksBuffers> {
        let size = crate::vector_export::VECTOR_MARKS_CHUNK_BYTES;
        validate_buffer_size(self.caps, "figgy vector marks chunk", size)?;
        let output = create_buffer_checked(
            &self.device,
            &wgpu::BufferDescriptor {
                label: Some("figgy vector marks output"),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            },
            "figgy vector marks output",
        )?;
        let readback = create_buffer_checked(
            &self.device,
            &wgpu::BufferDescriptor {
                label: Some("figgy vector marks readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            },
            "figgy vector marks readback",
        )?;
        Ok(MarksBuffers {
            output: TrackedBuffer::new(&self.gpu_ledger, GpuResourceKind::Readback, output),
            readback: TrackedBuffer::new(&self.gpu_ledger, GpuResourceKind::Readback, readback),
        })
    }

    /// Check that panel `panel` of `frame` draws nothing on the GPU but the
    /// layers the emit writes: plain area fills, histogram bins, category and
    /// range bars, box plots with their violins and raw points, stems, error
    /// bars, lines, markers, the selected bars and the picked rings.
    fn check_marks_panel(frame: &ExportFrame, panel: usize) -> Result<()> {
        // The category group kinds the bar emit writes.
        let bar_kind = |kind| {
            matches!(
                kind,
                data_render::BarLayerKind::CategoryBars
                    | data_render::BarLayerKind::RangeBars
                    | data_render::BarLayerKind::BoxPlot
            )
        };
        let item = frame
            .items
            .get(panel)
            .ok_or(FiggyError::internal("a marks panel is a prepared panel"))?;
        for s in &item.series {
            // A heat map's cells are written one record each, indexed by a
            // `u32` (#792); a grid past that is past every device's pool.
            if let Some(field) = &s.field
                && field.cells > u64::from(u32::MAX)
            {
                return Err(FiggyError::GpuResourceLimit {
                    resource: "figgy vector marks field cells",
                    requested: field.cells,
                    limit: u64::from(u32::MAX),
                });
            }
            let other = s.area.as_ref().is_some_and(|l| l.closed)
                || s.mesh.is_some()
                || s.mesh_contour.is_some()
                || s.surface.is_some()
                || s.floor.is_some()
                || s.selected_surface.is_some()
                || s.highlighted_surface.is_some()
                || s.region.is_some()
                || s.category_bars.as_ref().is_some_and(|l| !bar_kind(l.kind))
                || s.contour.is_some()
                || s.vector.is_some()
                || s.line.as_ref().is_some_and(|l| {
                    l.closed
                        || l.texture_bg.is_some()
                        || l.value_map.is_some()
                        || l.third.is_some()
                        || l.view3d.is_some()
                })
                || s.parallel.is_some()
                || s.tree.is_some()
                || s.line_extra.is_some()
                || s.line_3d.is_some()
                || s.scatter_3d.is_some()
                || s.vector_3d.is_some()
                || s.molecule.is_some()
                || !s.picked_molecule.is_empty()
                || s.cartoon.is_some()
                || !s.picked_cartoon.is_empty()
                || s.selected_bars.iter().any(|l| {
                    matches!(
                        l.kind,
                        data_render::BarLayerKind::RangeLinks | data_render::BarLayerKind::Ribbons
                    )
                })
                || (!s.selected_fields.is_empty() && s.field.is_none())
                || s.selected_fields.iter().any(|l| l.emit_cell.is_none())
                || s.scatter
                    .as_ref()
                    .is_some_and(|l| l.third.is_some() || l.view3d.is_some())
                || s.picked.iter().any(|l| {
                    l.third.is_some()
                        || l.view3d.is_some()
                        || (l.highlight.is_some() && l.emit_rows.is_none())
                });
            if other {
                return Err(FiggyError::internal(
                    "a panel exported with data marks draws a layer the emit does not write",
                ));
            }
        }
        Ok(())
    }

    /// Dispatch the next chunk of panel `cursor.panel`'s marks, writing the
    /// clips of its pieces into `out` as the cursor enters and leaves them;
    /// `None` once every mark of the panel is written.
    pub(crate) fn next_marks_chunk(
        &self,
        frame: &ExportFrame,
        cursor: &mut MarksCursor,
        buffers: &MarksBuffers,
        out: &mut dyn VectorOut,
    ) -> Result<Option<MarksChunk>> {
        if cursor.stage == MarksStage::Bodies && cursor.piece == 0 && cursor.layer == 0 {
            Self::check_marks_panel(frame, cursor.panel)?;
        }
        let item = frame
            .items
            .get(cursor.panel)
            .ok_or(FiggyError::internal("a marks panel is a prepared panel"))?;
        let pieces = item.data_pieces.rects();
        let series_count = item.series.len();
        loop {
            match cursor.stage {
                MarksStage::Done => return Ok(None),
                _ if cursor.piece >= pieces.len() => {
                    cursor.stage = match cursor.stage {
                        MarksStage::Bodies => MarksStage::Picked,
                        _ => MarksStage::Done,
                    };
                    cursor.piece = 0;
                    cursor.layer = 0;
                    cursor.series = 0;
                    cursor.ring = 0;
                    cursor.next = 0;
                    continue;
                }
                _ => {}
            }
            let Some(rect) =
                crate::data_render::clamp_rect_to_target(pieces[cursor.piece], frame.size)
            else {
                cursor.next_piece(out);
                continue;
            };
            let transform = item.piece_transforms[cursor.piece]
                .as_ref()
                .map(|piece| &piece.bind_group);
            let source = match cursor.stage {
                MarksStage::Bodies => {
                    if cursor.layer >= series_count * (1 + BODY_LAYERS) {
                        cursor.next_piece(out);
                        continue;
                    }
                    let source = body_source(&item.series, cursor.layer, cursor.piece, transform);
                    match source {
                        Some(source) => source,
                        None => {
                            cursor.next_layer();
                            continue;
                        }
                    }
                }
                _ => {
                    let Some(series) = item.series.get(cursor.series) else {
                        cursor.next_piece(out);
                        continue;
                    };
                    match picked_source(series, cursor.ring, cursor.piece, transform)? {
                        Some(source) => source,
                        None => {
                            cursor.next_series();
                            continue;
                        }
                    }
                }
            };
            if cursor.next >= source.count {
                cursor.next_layer();
                continue;
            }
            let per = source.per.max(1);
            // Markers drawn whole past the plot edge (#895) are clipped to
            // the panel within the target, as the draw scissors them; their
            // transform's marker window hides the ones centred outside the
            // piece. Every other mark keeps the piece's clip.
            let whole = item.data_pieces.whole_markers() && source.entry == EmitEntry::Markers;
            let clip = if whole {
                crate::data_render::clamp_rect_to_target(item.view.panel_rect, frame.size)
                    .unwrap_or(rect)
            } else {
                rect
            };
            if cursor.clipped != Some(clip) {
                if cursor.clipped.is_some() {
                    out.pop_clip();
                }
                out.push_clip(clip);
                cursor.clipped = Some(clip);
            }
            let viewport = item.view.panel_rect;
            let ring = HighlightPart::Ring;
            if cursor.stage == MarksStage::Picked && source.entry.emphasized() {
                // A picked bar: its region, the body layers under it again,
                // then its ring.
                match cursor.emphasis {
                    EmphasisStep::Region => {
                        let first = source.first + cursor.next;
                        let count = (source.count - cursor.next).min(CHUNK_RECORDS / per);
                        cursor.span = (first, count);
                        cursor.emphasis = EmphasisStep::Under {
                            layer: 0,
                            next: 0,
                            skip: 0,
                            pass: 0,
                        };
                        let kind = source.entry.chunk(per, HighlightPart::Region);
                        return self.marks_chunk(&source, first, count, kind, buffers, viewport);
                    }
                    EmphasisStep::Under {
                        layer,
                        next,
                        skip,
                        pass,
                    } => {
                        let bodies = series_count * (1 + BODY_LAYERS);
                        // The body layers, then the highlights written
                        // before this one, each again.
                        let under = match layer.checked_sub(bodies) {
                            None => {
                                out.emphasis_since(usize::MAX);
                                body_source(&item.series, layer, cursor.piece, transform)
                            }
                            Some(earlier) => {
                                match cursor.earlier_highlight(&item.series, earlier) {
                                    Some((s, r)) => {
                                        // Brightened by the regions written
                                        // after it only, one per chunk of
                                        // each later highlight.
                                        let mut later = 0;
                                        for e in earlier + 1.. {
                                            let Some((s, r)) =
                                                cursor.earlier_highlight(&item.series, e)
                                            else {
                                                break;
                                            };
                                            let source = picked_source(
                                                &item.series[s],
                                                r,
                                                cursor.piece,
                                                transform,
                                            )?;
                                            // One region per chunk of it.
                                            later += source
                                                .filter(|x| x.entry.emphasized())
                                                .map_or(0, |x| {
                                                    let per = x.per.max(1);
                                                    x.count.div_ceil(CHUNK_RECORDS / per) as usize
                                                });
                                        }
                                        // And the chunks of this highlight
                                        // already written.
                                        later += (cursor.next / (CHUNK_RECORDS / per)) as usize;
                                        out.emphasis_since(later);
                                        picked_source(&item.series[s], r, cursor.piece, transform)?
                                    }
                                    None => {
                                        // Every layer again in the next pass, if any.
                                        cursor.emphasis = if pass + 1 < out.emphasis_passes() {
                                            out.emphasis_pass(pass + 1);
                                            EmphasisStep::Under {
                                                layer: 0,
                                                next: 0,
                                                skip: 0,
                                                pass: pass + 1,
                                            }
                                        } else {
                                            EmphasisStep::Ring
                                        };
                                        continue;
                                    }
                                }
                            }
                        };
                        let Some(under) = under.filter(|under| next < under.count) else {
                            cursor.emphasis = EmphasisStep::Under {
                                layer: layer + 1,
                                next: 0,
                                skip: 0,
                                pass,
                            };
                            continue;
                        };
                        let window = Window::of(&under, next, skip)?;
                        cursor.emphasis = EmphasisStep::Under {
                            layer,
                            next: window.next,
                            skip: window.skip_after,
                            pass,
                        };
                        let first = under.first + next;
                        return window.chunk(
                            self,
                            &under,
                            first,
                            HighlightPart::Over,
                            buffers,
                            viewport,
                        );
                    }
                    EmphasisStep::Ring => {
                        let (first, count) = cursor.span;
                        cursor.emphasis = EmphasisStep::Region;
                        cursor.next += count;
                        let kind = source.entry.chunk(per, ring);
                        return self.marks_chunk(&source, first, count, kind, buffers, viewport);
                    }
                }
            }
            let first = source.first + cursor.next;
            let window = Window::of(&source, cursor.next, cursor.skip)?;
            cursor.next = window.next;
            cursor.skip = window.skip_after;
            return window.chunk(self, &source, first, ring, buffers, viewport);
        }
    }

    /// The chunk of `count` instances of `source` from instance `first`,
    /// dispatched and copied, written as `kind` in `viewport`.
    fn marks_chunk(
        &self,
        source: &EmitSource<'_>,
        first: u32,
        count: u32,
        kind: crate::vector_export::ChunkKind,
        buffers: &MarksBuffers,
        viewport: Rect,
    ) -> Result<Option<MarksChunk>> {
        let readback = self.dispatch_marks(source, first, count, buffers)?;
        Ok(Some(MarksChunk {
            readback,
            kind,
            _owner: buffers.readback.clone(),
            records: count * source.per.max(1),
            viewport,
        }))
    }

    /// Emit the records of `count` instances of `source` from instance
    /// `first` and copy them into the readback buffer, its map requested.
    fn dispatch_marks(
        &self,
        source: &EmitSource<'_>,
        first: u32,
        count: u32,
        buffers: &MarksBuffers,
    ) -> Result<GpuReadback> {
        let emit = self
            .vector_emit
            .as_ref()
            .ok_or(FiggyError::internal("the marks export compiled the emit"))?;
        let pipeline = emit.pipeline(source.entry).ok_or(FiggyError::internal(
            "the marks export compiled the layer's emit",
        ))?;
        // The value columns of a resident series start at their column's
        // first value, which the emit reads by lane base.
        let base = |h: &ColumnHandle| -> Result<u32> {
            if h.first() != 0 {
                return Err(FiggyError::internal(
                    "a resident column starts at its first value",
                ));
            }
            u32::try_from(h.column_offset() / 4).map_err(|_| FiggyError::GpuResourceLimit {
                resource: "figgy vector marks pool word",
                requested: h.column_offset() / 4,
                limit: u64::from(u32::MAX),
            })
        };
        let mut bases = [0u32; 8];
        for (slot, column) in bases.iter_mut().zip(&source.columns) {
            if let Some(column) = column {
                *slot = base(column)?;
            }
        }
        let mut flags = source.flags;
        if let Some((rows, drawn)) = source.rows {
            bases[EMIT_ROWS_BASE] = rows;
            bases[EMIT_ROWS_DRAWN] = drawn;
            flags |= EMIT_ROWS;
        }
        let per = source.per.max(1);
        let params = VectorEmitParamsGpu {
            bases,
            flags,
            first,
            count,
            per,
        };
        use wgpu::util::DeviceExt;
        // gpu-alloc: transient, dropped with the dispatch's bind group
        let params_buffer = gpu_checked(&self.device, "vector marks params", || {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("figgy vector marks params"),
                    contents: bytemuck::bytes_of(&params),
                    usage: wgpu::BufferUsages::UNIFORM,
                })
        })?;
        let limit = self.device.limits().max_storage_buffer_binding_size;
        for (resource, buffer) in [
            ("figgy vector marks pool binding", Some(source.pool_buffer)),
            ("figgy vector marks arc binding", source.arc),
        ] {
            let size = buffer.map_or(0, wgpu::Buffer::size);
            if size > limit {
                return Err(FiggyError::GpuResourceLimit {
                    resource,
                    requested: size,
                    limit,
                });
            }
        }
        let group3 = match source.bar {
            Some(bar) => self.bar_group3(
                emit,
                source.pool_buffer,
                bar,
                &buffers.output,
                &params_buffer,
            ),
            None => self.emit_group3(emit, source, &buffers.output, &params_buffer)?,
        };
        let neutral_map = if source.bar.is_some() {
            &emit.neutral_bar_style_map.bind_group
        } else {
            &emit.neutral_style_map.bind_group
        };
        let records = count * per;
        let len = HEADER_BYTES + u64::from(records) * RECORD_BYTES;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("figgy vector marks encoder"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("figgy vector marks emit"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, source.transform_bg, &[]);
            pass.set_bind_group(1, source.style_bg, &[]);
            pass.set_bind_group(2, source.style_map_bg.unwrap_or(neutral_map), &[]);
            pass.set_bind_group(3, &group3, &[]);
            pass.dispatch_workgroups(records.max(1).div_ceil(EMIT_WORKGROUP), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&buffers.output, 0, &buffers.readback, 0, len);
        self.queue.submit(std::iter::once(encoder.finish()));
        Ok(GpuReadback::map(
            &self.device,
            &self.health,
            &buffers.readback,
            Some(len),
        ))
    }

    /// The group 3 of a scatter, line, error-bar or field emit: the value
    /// map (0, 1), the pool (2), the output (3), the parameters (4), a
    /// line's arc pairs (5) and, for the field emit, a picked cell's
    /// selection (12).
    fn emit_group3(
        &self,
        emit: &VectorEmit,
        source: &EmitSource<'_>,
        output: &wgpu::Buffer,
        params: &wgpu::Buffer,
    ) -> Result<wgpu::BindGroup> {
        let value_map = source
            .value_map
            .unwrap_or(&self.neutral_point_value_map_buffers);
        let field = matches!(
            source.entry,
            EmitEntry::FieldCells | EmitEntry::FieldSelection
        );
        // gpu-alloc: transient, dropped with the dispatch's bind group
        let cell = match source.cell {
            Some(cell) => Some(gpu_checked(
                &self.device,
                "vector marks cell selection",
                || {
                    use wgpu::util::DeviceExt;
                    self.device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("figgy vector marks cell selection"),
                            contents: bytemuck::bytes_of(&cell),
                            usage: wgpu::BufferUsages::UNIFORM,
                        })
                },
            )?),
            None => None,
        };
        fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }
        }
        // A dispatch without arc pairs binds the pool, unread; a field
        // dispatch without a cell binds the parameters, unread (both are
        // three vec4).
        let entries = [
            entry(0, &value_map.params),
            entry(1, &value_map.stops),
            entry(2, source.pool_buffer),
            entry(3, output),
            entry(4, params),
            entry(5, source.arc.unwrap_or(source.pool_buffer)),
            entry(12, cell.as_ref().unwrap_or(params)),
        ];
        let (layout, entries, label) = if field {
            (
                &emit.field_group3,
                &entries[..],
                "figgy vector marks field emit group 3",
            )
        } else {
            (
                &emit.group3,
                &entries[..6],
                "figgy vector marks emit group 3",
            )
        };
        Ok(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries,
        }))
    }

    /// The group 3 of a bar emit: the pool (0, 2 and 8), the output (3) and
    /// the parameters (4), with an envelope's params and winners (1, 2) or a
    /// category group's params and lane table (9, 10). What a dispatch does
    /// not read binds the pool or the parameters, unread.
    fn bar_group3(
        &self,
        emit: &VectorEmit,
        pool: &wgpu::Buffer,
        bar: BarBuffers<'_>,
        output: &wgpu::Buffer,
        params: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        let (envelope_params, winners) = bar.envelope.unwrap_or((params, pool));
        let (category_params, lanes) = bar.category.unwrap_or((params, pool));
        let ring = bar.ring.unwrap_or(params);
        fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }
        }
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy vector marks bar emit group 3"),
            layout: &emit.bar_group3,
            entries: &[
                entry(0, pool),
                entry(1, envelope_params),
                entry(2, winners),
                entry(3, output),
                entry(4, params),
                entry(8, pool),
                entry(9, category_params),
                entry(10, lanes),
                entry(12, ring),
            ],
        })
    }
}
