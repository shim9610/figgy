//! The data marks of a vector export (#752): the GPU emit of each panel's
//! marks, one fixed-size chunk at a time.
//!
//! A panel exported with [`VectorData::Marks`] is written as its frame
//! draws its data slot: for every data piece every series' area fill, then
//! every series' stems, error bars, line and markers, then for every piece
//! the picked highlights, each clipped to its piece. Each layer is handed to
//! the emit entry of its draw's module (`data_render/scatter_emit.wgsl`,
//! `line_emit.wgsl`, `errorbar_emit.wgsl`) with the bind groups its draw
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
use crate::vector_export::{CHUNK_RECORDS, HEADER_BYTES, MarksViewport, RECORD_BYTES, VectorOut};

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
/// `line_emit.wgsl`'s `LINE_EMIT_HAS_ARC`.
const LINE_EMIT_HAS_ARC: u32 = 1;
/// `errorbar_emit.wgsl`'s `ERRORBAR_EMIT_HAS_STYLE_INDEX`.
const ERRORBAR_EMIT_HAS_STYLE_INDEX: u32 = 1;
/// `@workgroup_size` of every emit entry.
const EMIT_WORKGROUP: u32 = 64;
/// The quads of one error bar (`vs_main`'s 36 vertices).
const ERRORBAR_QUADS: u32 = 6;
/// A series' body layers in draw order (`issue_series_data`): stems, error
/// bars, the line and the markers.
const BODY_LAYERS: usize = 4;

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
}

impl EmitEntry {
    /// How the chunk's records are written.
    fn chunk(self) -> crate::vector_export::ChunkKind {
        use crate::vector_export::ChunkKind;
        match self {
            Self::Markers => ChunkKind::Markers,
            Self::LinePieces | Self::Stems => ChunkKind::Strokes,
            Self::AreaPieces => ChunkKind::Fills,
            Self::ErrorBars => ChunkKind::Quads,
        }
    }
}

/// The emit modules a vector export needs: one per draw module whose layers
/// it writes.
#[derive(Clone, Copy, Default)]
pub(crate) struct EmitFamilies {
    markers: bool,
    lines: bool,
    errorbars: bool,
}

impl EmitFamilies {
    /// Every emit module.
    #[cfg(test)]
    pub(crate) const ALL: Self = Self {
        markers: true,
        lines: true,
        errorbars: true,
    };

    /// The modules the panels of `frame` draw with.
    pub(crate) fn of(frame: &ExportFrame) -> Self {
        let mut families = Self::default();
        for s in frame.items.iter().flat_map(|item| &item.series) {
            families.markers |= s.scatter.is_some() || !s.picked.is_empty();
            families.lines |= s.line.is_some() || s.area.is_some();
            families.errorbars |= s.errorbar.is_some() || s.stem.is_some();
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
    set: crate::shader_assembly::ShaderSet,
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
}

impl VectorEmit {
    fn pipeline(&self, entry: EmitEntry) -> Option<&wgpu::ComputePipeline> {
        match entry {
            EmitEntry::Markers => self.markers.as_ref(),
            EmitEntry::LinePieces => self.lines.as_ref().map(|p| &p[0]),
            EmitEntry::AreaPieces => self.lines.as_ref().map(|p| &p[1]),
            EmitEntry::ErrorBars => self.errorbars.as_ref().map(|p| &p[0]),
            EmitEntry::Stems => self.errorbars.as_ref().map(|p| &p[1]),
        }
    }
}

impl Renderer {
    /// Compile the emit modules of `families` for the renderer's shader set
    /// unless they are compiled.
    pub(in crate::renderer) fn ensure_vector_emit(&mut self, families: EmitFamilies) -> Result<()> {
        let set = self.shader_set();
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
        Ok(())
    }

    /// The layouts and neutral bindings every emit module of `set` is
    /// dispatched with.
    fn vector_emit_layouts(&self, set: crate::shader_assembly::ShaderSet) -> Result<VectorEmit> {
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
        let neutral_style_map = data_render::create_scatter_style_map(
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
    let shader = crate::gpu_compile::shader_module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        },
    );
    entries.map(|entry| {
        crate::gpu_compile::compute_pipeline(
            device,
            cache,
            &wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            },
        )
    })
}

/// One emit dispatch's inputs: a layer's bind groups and columns.
struct EmitSource<'a> {
    entry: EmitEntry,
    transform_bg: &'a wgpu::BindGroup,
    style_bg: &'a wgpu::BindGroup,
    style_map_bg: Option<&'a wgpu::BindGroup>,
    value_map: Option<&'a data_render::PointValueMapBuffers>,
    pool_buffer: &'a wgpu::Buffer,
    /// A dashed line's arc pairs.
    arc: Option<&'a wgpu::Buffer>,
    /// The columns the entry reads, by its lane base order.
    columns: [Option<ColumnHandle>; 8],
    flags: u32,
    /// The instances the layer draws: `first..first + count`.
    first: u32,
    count: u32,
    /// Records per instance.
    per: u32,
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
            columns: [Some(x), Some(y), style_index, color, size, None, None, None],
            flags,
            first: 0,
            count: 0,
            per: 1,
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
    /// The first instance of the next dispatch of the current layer.
    next: u32,
    /// Whether the writer has a clip open for the current piece.
    clipped: bool,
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
            clipped: false,
        }
    }

    /// Move to the next layer of the current piece.
    fn next_layer(&mut self) {
        self.next = 0;
        match self.stage {
            MarksStage::Picked => self.ring += 1,
            _ => self.layer += 1,
        }
    }

    /// Move to the next series of the current piece (the `Picked` stage).
    fn next_series(&mut self) {
        self.next = 0;
        self.ring = 0;
        self.series += 1;
    }

    /// Close the current piece's clip and move to the next piece.
    fn next_piece(&mut self, out: &mut dyn VectorOut) {
        if std::mem::take(&mut self.clipped) {
            out.pop_clip();
        }
        self.piece += 1;
        self.layer = 0;
        self.series = 0;
        self.ring = 0;
        self.next = 0;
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
    /// layers the emit writes: plain area fills, stems, error bars, lines,
    /// markers and their picked rings.
    fn check_marks_panel(frame: &ExportFrame, panel: usize) -> Result<()> {
        let item = frame
            .items
            .get(panel)
            .ok_or(FiggyError::internal("a marks panel is a prepared panel"))?;
        for s in &item.series {
            let other = s.area.as_ref().is_some_and(|l| l.closed)
                || s.field.is_some()
                || s.mesh.is_some()
                || s.mesh_contour.is_some()
                || s.surface.is_some()
                || s.floor.is_some()
                || s.selected_surface.is_some()
                || s.region.is_some()
                || s.bar.is_some()
                || s.violin.is_some()
                || s.category_bars.is_some()
                || s.box_points.is_some()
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
                || s.line_extra.is_some()
                || s.line_3d.is_some()
                || s.scatter_3d.is_some()
                || s.vector_3d.is_some()
                || s.molecule.is_some()
                || !s.picked_molecule.is_empty()
                || s.cartoon.is_some()
                || !s.picked_cartoon.is_empty()
                || !s.selected_bars.is_empty()
                || !s.selected_fields.is_empty()
                || s.scatter
                    .as_ref()
                    .is_some_and(|l| l.third.is_some() || l.view3d.is_some())
                || s.picked
                    .iter()
                    .any(|l| l.third.is_some() || l.view3d.is_some());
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
                    // Every series' fill, then every series' bodies in
                    // `issue_series_data`'s order.
                    let source = match cursor.layer.checked_sub(series_count) {
                        None => item.series[cursor.layer]
                            .area
                            .as_ref()
                            .map(|l| EmitSource::area(l, transform)),
                        Some(body) => {
                            let s = &item.series[body / BODY_LAYERS];
                            match body % BODY_LAYERS {
                                0 => s
                                    .stem
                                    .as_ref()
                                    .map(|l| EmitSource::errorbar(l, transform, true)),
                                1 => s
                                    .errorbar
                                    .as_ref()
                                    .map(|l| EmitSource::errorbar(l, transform, false)),
                                2 => s.line.as_ref().map(|l| EmitSource::line(l, transform)),
                                _ => s
                                    .scatter
                                    .as_ref()
                                    .map(|l| EmitSource::scatter(l, transform)),
                            }
                        }
                    };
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
                    match series.picked.get(cursor.ring) {
                        Some(layer) => EmitSource::ring(layer, transform),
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
            let first = source.first + cursor.next;
            let count = (source.count - cursor.next).min(CHUNK_RECORDS / per);
            if !std::mem::replace(&mut cursor.clipped, true) {
                out.push_clip(rect);
            }
            cursor.next += count;
            let readback = self.dispatch_marks(&source, first, count, buffers)?;
            return Ok(Some(MarksChunk {
                readback,
                kind: source.entry.chunk(),
                _owner: buffers.readback.clone(),
                records: count * per,
                viewport: item.view.panel_rect,
            }));
        }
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
        let per = source.per.max(1);
        let params = VectorEmitParamsGpu {
            bases,
            flags: source.flags,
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
        let value_map = source
            .value_map
            .unwrap_or(&self.neutral_point_value_map_buffers);
        let group3 = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy vector marks emit group 3"),
            layout: &emit.group3,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: value_map.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: value_map.stops.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: source.pool_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: buffers.output.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: params_buffer.as_entire_binding(),
                },
                // A dispatch without arc pairs binds the pool, unread.
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: source.arc.unwrap_or(source.pool_buffer).as_entire_binding(),
                },
            ],
        });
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
            pass.set_bind_group(
                2,
                source
                    .style_map_bg
                    .unwrap_or(&emit.neutral_style_map.bind_group),
                &[],
            );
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
}
