//! The data marks of a vector export (#752): the GPU emit of each panel's
//! marks, one fixed-size chunk at a time.
//!
//! A panel exported with [`VectorData::Marks`] is written as its frame
//! draws its data slot: for every data piece its series' bodies, then for
//! every piece the picked highlights, each clipped to its piece. Each layer
//! is handed to the marker emit (`data_render/scatter_emit.wgsl`) with the
//! bind groups its draw binds, so the emit places and styles every mark with
//! the draw's own functions, and writes up to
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

/// The emit's parameters (`VectorEmitParams` in `scatter_emit.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VectorEmitParamsGpu {
    x_base: u32,
    y_base: u32,
    style_index_base: u32,
    color_base: u32,
    size_base: u32,
    flags: u32,
    first: u32,
    count: u32,
}

const EMIT_HAS_STYLE_INDEX: u32 = 1;
const EMIT_HAS_COLOR: u32 = 2;
const EMIT_HAS_SIZE: u32 = 4;
const EMIT_RING: u32 = 8;
/// `@workgroup_size` of `vector_emit_markers`.
const EMIT_WORKGROUP: u32 = 64;

/// The marker emit's pipeline and the layouts and neutral bindings it is
/// dispatched with, compiled on the first export with data marks.
pub(in crate::renderer) struct VectorEmit {
    /// The shader set the emit was compiled for: the renderer's, so a
    /// chart with an axis break or a probability axis places its marks as
    /// its draw does.
    set: crate::shader_assembly::ShaderSet,
    pipeline: wgpu::ComputePipeline,
    /// Group 3: the value map (0, 1), the pool (2), the output (3) and the
    /// parameters (4).
    group3: wgpu::BindGroupLayout,
    /// The style map of a series without one: no slot, no override, no
    /// index, so `resolve_mapped_style` returns the series' style.
    neutral_style_map: data_render::ScatterStyleMap,
}

impl Renderer {
    /// Compile the marker emit of the renderer's shader set unless it is
    /// compiled.
    pub(in crate::renderer) fn ensure_vector_emit(&mut self) -> Result<()> {
        let set = self.shader_set();
        if self
            .vector_emit
            .as_ref()
            .is_some_and(|emit| emit.set == set)
        {
            return Ok(());
        }
        let device = &self.device;
        let shader = crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy vector marks emit shader"),
                source: wgpu::ShaderSource::Wgsl(
                    data_render::SCATTER_EMIT_SHADER_BY_SET
                        .of(set)
                        .source()
                        .into(),
                ),
            },
        );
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
        let pipeline = crate::gpu_compile::compute_pipeline(
            device,
            self.pipeline_cache.as_ref(),
            &wgpu::ComputePipelineDescriptor {
                label: Some("figgy vector marks emit pipeline"),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some("vector_emit_markers"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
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
        self.vector_emit = Some(VectorEmit {
            set,
            pipeline,
            group3,
            neutral_style_map,
        });
        Ok(())
    }
}

/// One emit dispatch's inputs: a layer's bind groups and columns.
struct EmitSource<'a> {
    transform_bg: &'a wgpu::BindGroup,
    style_bg: &'a wgpu::BindGroup,
    style_map_bg: Option<&'a wgpu::BindGroup>,
    value_map: Option<&'a data_render::PointValueMapBuffers>,
    pool_buffer: &'a wgpu::Buffer,
    x: ColumnHandle,
    y: ColumnHandle,
    style_index: Option<ColumnHandle>,
    color_value: Option<ColumnHandle>,
    size_value: Option<ColumnHandle>,
    /// The instances the layer draws: `first..first + count`.
    first: u32,
    count: u32,
    ring: bool,
}

/// Which pass of a panel's data slot the cursor is in: the bodies of every
/// piece, then the picked highlights of every piece.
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
            _ => self.series += 1,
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
        self.series = 0;
        self.ring = 0;
        self.next = 0;
    }
}

/// One chunk of marks, dispatched and copied, its map requested: read it
/// with [`Self::write`] once the map has completed.
pub(crate) struct MarksChunk {
    pub(crate) readback: GpuReadback,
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
        let (records, viewport) = (self.records, MarksViewport(self.viewport));
        self.readback
            .finish(|bytes| crate::vector_export::write_chunk(out, bytes, records, viewport))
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
    /// layers the emit writes: markers and their picked rings.
    fn check_marks_panel(frame: &ExportFrame, panel: usize) -> Result<()> {
        let item = frame
            .items
            .get(panel)
            .ok_or(FiggyError::internal("a marks panel is a prepared panel"))?;
        for s in &item.series {
            let other = s.area.is_some()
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
                || s.errorbar.is_some()
                || s.stem.is_some()
                || s.line.is_some()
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
        if cursor.stage == MarksStage::Bodies && cursor.piece == 0 && cursor.series == 0 {
            Self::check_marks_panel(frame, cursor.panel)?;
        }
        let item = frame
            .items
            .get(cursor.panel)
            .ok_or(FiggyError::internal("a marks panel is a prepared panel"))?;
        let pieces = item.data_pieces.rects();
        loop {
            match cursor.stage {
                MarksStage::Done => return Ok(None),
                _ if cursor.piece >= pieces.len() => {
                    cursor.stage = match cursor.stage {
                        MarksStage::Bodies => MarksStage::Picked,
                        _ => MarksStage::Done,
                    };
                    cursor.piece = 0;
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
            let Some(series) = item.series.get(cursor.series) else {
                cursor.next_piece(out);
                continue;
            };
            let transform = item.piece_transforms[cursor.piece]
                .as_ref()
                .map(|piece| &piece.bind_group);
            let source = match cursor.stage {
                MarksStage::Bodies => match series.scatter.as_ref() {
                    Some(layer) => Some(EmitSource {
                        transform_bg: transform.unwrap_or(&layer.transform_bg),
                        style_bg: &layer.style_bg,
                        style_map_bg: layer.style_map_bg.as_ref(),
                        value_map: layer.value_map.as_ref(),
                        pool_buffer: &layer.pool_buffer,
                        x: layer.x,
                        y: layer.y,
                        style_index: layer.style_index,
                        color_value: layer.color_value,
                        size_value: layer.size_value,
                        first: 0,
                        count: layer.x.len_values.min(layer.y.len_values) as u32,
                        ring: false,
                    }),
                    None => {
                        cursor.next_layer();
                        continue;
                    }
                },
                _ => match series.picked.get(cursor.ring) {
                    Some(layer) => Some(EmitSource {
                        transform_bg: transform.unwrap_or(&layer.transform_bg),
                        style_bg: &layer.style_bg,
                        style_map_bg: layer.style_map_bg.as_ref(),
                        value_map: layer.value_map.as_ref(),
                        pool_buffer: &layer.pool_buffer,
                        x: layer.x,
                        y: layer.y,
                        style_index: layer.style_index,
                        color_value: layer.color_value,
                        size_value: layer.size_value,
                        first: layer.instance,
                        count: 1,
                        ring: true,
                    }),
                    None => {
                        cursor.next_series();
                        continue;
                    }
                },
            };
            let Some(source) = source else { continue };
            if cursor.next >= source.count {
                cursor.next_layer();
                continue;
            }
            let first = source.first + cursor.next;
            let count = (source.count - cursor.next).min(CHUNK_RECORDS);
            if !std::mem::replace(&mut cursor.clipped, true) {
                out.push_clip(rect);
            }
            cursor.next += count;
            let readback = self.dispatch_marks(&source, first, count, buffers)?;
            return Ok(Some(MarksChunk {
                readback,
                _owner: buffers.readback.clone(),
                records: count,
                viewport: item.view.panel_rect,
            }));
        }
    }

    /// Emit `count` marks of `source` from instance `first` and copy them
    /// into the readback buffer, its map requested.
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
        let mut flags = if source.ring { EMIT_RING } else { 0 };
        let mut optional = |h: Option<ColumnHandle>, bit: u32| -> Result<u32> {
            match h {
                Some(h) => {
                    flags |= bit;
                    base(&h)
                }
                None => Ok(0),
            }
        };
        let style_index_base = optional(source.style_index, EMIT_HAS_STYLE_INDEX)?;
        let color_base = optional(source.color_value, EMIT_HAS_COLOR)?;
        let size_base = optional(source.size_value, EMIT_HAS_SIZE)?;
        let params = VectorEmitParamsGpu {
            x_base: base(&source.x)?,
            y_base: base(&source.y)?,
            style_index_base,
            color_base,
            size_base,
            flags,
            first,
            count,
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
        let pool_size = source.pool_buffer.size();
        if pool_size > limit {
            return Err(FiggyError::GpuResourceLimit {
                resource: "figgy vector marks pool binding",
                requested: pool_size,
                limit,
            });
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
            ],
        });
        let len = HEADER_BYTES + u64::from(count) * RECORD_BYTES;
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
            pass.set_pipeline(&emit.pipeline);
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
            pass.dispatch_workgroups(count.max(1).div_ceil(EMIT_WORKGROUP), 1, 1);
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
