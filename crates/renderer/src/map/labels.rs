//! Map labels (#699 phase 5): the label atlas and the bake.
//!
//! A label's text is read from its tile's string table, in the payload the
//! host lends to `prepare`, and drawn once with the ordinary text stack
//! (`draw_plain_text`, per-character font fallback included) into one cell
//! of an `R8Unorm` atlas as a signed distance field: the cell serves every
//! font size, halo width, display scale and export scale, so a label is
//! baked once while it stays in the atlas. The text itself is never kept:
//! the CPU keeps the cell table only (key, cell), sized by the labels baked.
//!
//! Each resident tile with label sections holds, after its payload in the
//! tile arena, one `u32` per label: the label's cell, or [`NO_CELL`] until
//! it is baked. The tile records the atlas generation it was baked against;
//! when the atlas is full at the device's limit it starts over under a new
//! generation, and the tiles in view are baked again (the generation
//! pattern of `ARCHITECTURE.md`).

use std::collections::HashMap;
use std::sync::Arc;

use crate::RendererDevice;
use crate::gpu_memory::{GpuResourceKind, TrackedBuffer, TrackedTexture};
use crate::renderer::ChartId;

use super::MapError;

/// The font size a label is baked at, in atlas texels.
pub(crate) const BAKE_PX: f32 = 24.0;
/// How far the distance field reaches on each side of an edge, in atlas
/// texels; also each cell's padding. A halo up to this many texels (at
/// `BAKE_PX`) draws from the field.
pub(crate) const SPREAD_PX: f32 = 4.0;
/// A label without a cell yet.
pub(crate) const NO_CELL: u32 = u32::MAX;
/// The atlas's width, in texels; its height grows.
const ATLAS_WIDTH: u32 = 2048;
/// The atlas's first height.
const INITIAL_HEIGHT: u32 = 256;

/// One cell (`MapLabelCell` in `map_label.wgsl`): its texels in the atlas,
/// the text's extent and its baseline inside the cell, in texels.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct CellGpu {
    /// x0, y0, x1, y1 in texels.
    pub(crate) rect: [f32; 4],
    /// The text's advance width and its ink height (ascent plus descent).
    pub(crate) text: [f32; 2],
    /// The baseline, from the cell's top.
    pub(crate) baseline: f32,
    /// The ascent above the baseline.
    pub(crate) ascent: f32,
}

const _: () = assert!(std::mem::size_of::<CellGpu>() == 32);

/// The atlas of one renderer, shared by its map charts.
pub(crate) struct LabelAtlas {
    gpu: RendererDevice,
    texture: Arc<TrackedTexture>,
    view: Arc<wgpu::TextureView>,
    height: u32,
    cells: Arc<TrackedBuffer>,
    cell_capacity: u32,
    cell_count: u32,
    /// Shelves: the current row's top, height and next free x.
    row: [u32; 3],
    /// Cells by (archive, layer, feature, family).
    table: HashMap<(ChartId, u32, u32, u32), u32>,
    /// The font families baked so far, by index.
    families: Vec<String>,
    generation: u64,
    /// The font generation (`text_render::font_generation`) its cells were
    /// baked under: a font registered later starts a new generation.
    fonts: u64,
    /// The label pipelines, created by the first frame that places labels:
    /// the plain set, then the value set (#1041), each kept, since the
    /// renderer's map charts share this atlas and may differ.
    pipelines: [Option<super::create::LabelPipelines>; 2],
}

impl std::fmt::Debug for LabelAtlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LabelAtlas")
            .field("height", &self.height)
            .field("cells", &self.cell_count)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

/// A baked cell's distance field, before it is placed.
pub(crate) struct Field {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) texels: Vec<u8>,
    pub(crate) text: [f32; 2],
    pub(crate) baseline: f32,
    pub(crate) ascent: f32,
}

impl LabelAtlas {
    pub(crate) fn new(gpu: RendererDevice) -> crate::Result<Self> {
        let texture = Self::create_texture(&gpu, INITIAL_HEIGHT)?;
        let view = Arc::new(texture.create_view(&Default::default()));
        let cells = Self::create_cells(&gpu, 256)?;
        Ok(Self {
            gpu,
            texture: Arc::new(texture),
            view,
            height: INITIAL_HEIGHT,
            cells: Arc::new(cells),
            cell_capacity: 256,
            cell_count: 0,
            row: [0, 0, 0],
            table: HashMap::new(),
            families: Vec::new(),
            generation: 0,
            fonts: crate::text_render::font_generation(),
            pipelines: [None, None],
        })
    }

    /// Start a new generation when fonts were registered since the cells
    /// were baked, so a face that draws more of a text is used.
    pub(crate) fn sync_fonts(&mut self) -> crate::Result<()> {
        let fonts = crate::text_render::font_generation();
        if fonts != self.fonts {
            self.reset()?;
            self.fonts = fonts;
        }
        Ok(())
    }

    /// The generation tiles' slots are baked against.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    fn max_height(gpu: &RendererDevice) -> u32 {
        gpu.device()
            .limits()
            .max_texture_dimension_2d
            .max(ATLAS_WIDTH)
    }

    fn create_texture(gpu: &RendererDevice, height: u32) -> crate::Result<TrackedTexture> {
        let ledger = gpu.ledger();
        let bytes = u64::from(ATLAS_WIDTH) * u64::from(height);
        let needed = ledger.total_bytes().saturating_add(bytes);
        let limit = ledger.budget_limit();
        if needed > limit {
            return Err(MapError::Budget { needed, limit }.into());
        }
        let device = gpu.device();
        // gpu-alloc: MapLabels
        let texture = crate::renderer::create_texture_checked(
            &device,
            &wgpu::TextureDescriptor {
                label: Some("map label atlas"),
                size: wgpu::Extent3d {
                    width: ATLAS_WIDTH,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            },
            "map label atlas",
        )?;
        Ok(TrackedTexture::new(
            ledger,
            GpuResourceKind::MapLabels,
            texture,
        ))
    }

    fn create_cells(gpu: &RendererDevice, capacity: u32) -> crate::Result<TrackedBuffer> {
        let device = gpu.device();
        let size = u64::from(capacity) * std::mem::size_of::<CellGpu>() as u64;
        // gpu-alloc: MapLabels
        let buffer = crate::renderer::gpu_checked(&device, "map label cells", || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("map label cells"),
                size,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        })?;
        Ok(TrackedBuffer::new(
            gpu.ledger(),
            GpuResourceKind::MapLabels,
            buffer,
        ))
    }

    fn family(&mut self, family: &str) -> u32 {
        match self.families.iter().position(|f| f == family) {
            Some(i) => i as u32,
            None => {
                self.families.push(family.to_owned());
                (self.families.len() - 1) as u32
            }
        }
    }

    /// The cell of feature `feature` of `layer` in `archive` drawn in
    /// `family`, baking `text` into it first when it has none. `None` when
    /// the atlas is full at the device's limit: the caller starts a new
    /// generation ([`Self::reset`]) and bakes again.
    pub(crate) fn cell(
        &mut self,
        archive: ChartId,
        layer: u32,
        feature: u32,
        family: &str,
        text: &str,
    ) -> crate::Result<Option<u32>> {
        let fam = self.family(family);
        if let Some(&cell) = self.table.get(&(archive, layer, feature, fam)) {
            return Ok(Some(cell));
        }
        let Some(field) = bake(text, family) else {
            // Nothing a face can draw: the label has no cell and is skipped.
            self.table.insert((archive, layer, feature, fam), NO_CELL);
            return Ok(Some(NO_CELL));
        };
        let Some([x, y]) = self.allocate(field.width, field.height)? else {
            return Ok(None);
        };
        let cell = self.cell_count;
        if cell == self.cell_capacity {
            self.grow_cells()?;
        }
        self.cell_count += 1;
        let queue = self.gpu.queue();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &field.texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(field.width),
                rows_per_image: Some(field.height),
            },
            wgpu::Extent3d {
                width: field.width,
                height: field.height,
                depth_or_array_layers: 1,
            },
        );
        let gpu = CellGpu {
            rect: [
                x as f32,
                y as f32,
                (x + field.width) as f32,
                (y + field.height) as f32,
            ],
            text: field.text,
            baseline: field.baseline,
            ascent: field.ascent,
        };
        queue.write_buffer(
            &self.cells,
            u64::from(cell) * std::mem::size_of::<CellGpu>() as u64,
            bytemuck::bytes_of(&gpu),
        );
        self.table.insert((archive, layer, feature, fam), cell);
        Ok(Some(cell))
    }

    /// A free rectangle of `w x h` texels: the current shelf, a new one, or
    /// after growing the atlas. `None` at the device's limit.
    fn allocate(&mut self, w: u32, h: u32) -> crate::Result<Option<[u32; 2]>> {
        let [top, row_h, x] = self.row;
        if x + w <= ATLAS_WIDTH && h <= row_h {
            self.row[2] = x + w;
            return Ok(Some([x, top]));
        }
        let next = top + row_h;
        if next + h > self.height {
            let max = Self::max_height(&self.gpu);
            if next + h > max {
                return Ok(None);
            }
            let mut height = self.height;
            while height < next + h {
                height = (height * 2).min(max);
            }
            self.grow_texture(height)?;
        }
        self.row = [next, h, w];
        Ok(Some([0, next]))
    }

    fn grow_texture(&mut self, height: u32) -> crate::Result<()> {
        let texture = Self::create_texture(&self.gpu, height)?;
        let mut encoder =
            self.gpu
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("map label atlas growth"),
                });
        encoder.copy_texture_to_texture(
            self.texture.as_image_copy(),
            texture.as_image_copy(),
            wgpu::Extent3d {
                width: ATLAS_WIDTH,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        // Writes queued for the old texture land before the copy.
        self.gpu.queue().submit([encoder.finish()]);
        self.view = Arc::new(texture.create_view(&Default::default()));
        self.texture = Arc::new(texture);
        self.height = height;
        Ok(())
    }

    fn grow_cells(&mut self) -> crate::Result<()> {
        let capacity = self.cell_capacity.saturating_mul(2);
        let cells = Self::create_cells(&self.gpu, capacity)?;
        let mut encoder =
            self.gpu
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("map label cells growth"),
                });
        encoder.copy_buffer_to_buffer(
            &self.cells,
            0,
            &cells,
            0,
            u64::from(self.cell_capacity) * std::mem::size_of::<CellGpu>() as u64,
        );
        self.gpu.queue().submit([encoder.finish()]);
        self.cells = Arc::new(cells);
        self.cell_capacity = capacity;
        Ok(())
    }

    /// Start over under a new generation: every cell is forgotten, and
    /// tiles baked against the old generation are baked again when drawn.
    /// Frames that bound the old texture and cells keep them.
    pub(crate) fn reset(&mut self) -> crate::Result<()> {
        self.generation =
            self.generation
                .checked_add(1)
                .ok_or(crate::FiggyError::CounterExhausted {
                    counter: "map label atlas generation",
                })?;
        let texture = Self::create_texture(&self.gpu, self.height)?;
        self.view = Arc::new(texture.create_view(&Default::default()));
        self.texture = Arc::new(texture);
        self.cells = Arc::new(Self::create_cells(&self.gpu, self.cell_capacity)?);
        self.cell_count = 0;
        self.row = [0, 0, 0];
        self.table.clear();
        Ok(())
    }
}

/// The size of a candidate (`MapLabelCandidate` in
/// `map_label_types.wgsl`).
pub(crate) const CANDIDATE_BYTES: u64 = 64;
/// The collision grid's cell edge, logical pixels.
const GRID_PX: f32 = 4.0;
/// The gap between a point marker and its text, logical pixels.
const MARKER_GAP_PX: f32 = 3.0;

/// The label passes' globals (`MapLabelGlobals`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LabelGlobalsGpu {
    pub(crate) area: [f32; 4],
    pub(crate) constants: [f32; 4],
    pub(crate) counts: [u32; 4],
    pub(crate) grid: [u32; 4],
}

/// One label style (`MapLabelStyle` in `map_label_types.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LabelStyleGpu {
    fill: [f32; 4],
    halo: [f32; 4],
    sizes: [f32; 4],
    info: [u32; 4],
}

const _: () = assert!(
    std::mem::size_of::<LabelGlobalsGpu>() == 64 && std::mem::size_of::<LabelStyleGpu>() == 64
);

/// A frame's labels: the kept ones and what draws them. The kept list
/// starts with the indirect draw's arguments.
pub(crate) struct LabelDraw {
    pub(crate) pipelines: super::create::LabelPipelines,
    pub(crate) bind_group: wgpu::BindGroup,
    pub(crate) placed: TrackedBuffer,
    /// The data area, frame-local physical pixels: the labels' scissor.
    pub(crate) area: crate::layout::Rect,
    _globals: TrackedBuffer,
    _styles: TrackedBuffer,
    _candidates: TrackedBuffer,
    _keys: TrackedBuffer,
    _grid: TrackedBuffer,
    _steps: TrackedBuffer,
    _texture: Arc<TrackedTexture>,
    _cells: Arc<TrackedBuffer>,
}

impl LabelDraw {
    /// Record the kept labels with `pipeline`; group 0 is bound.
    pub(crate) fn record(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &self.bind_group, &[]);
        pass.draw_indirect(&self.placed, 0);
    }
}

/// What a frame's label passes read besides the atlas: the map's bound
/// buffers and the label records' place among the draw records.
pub(crate) struct LabelInput<'a> {
    pub(crate) config: &'a super::MapConfig,
    pub(crate) scale: f32,
    pub(crate) srgb: bool,
    /// The data area, frame-local physical pixels.
    pub(crate) area: crate::layout::Rect,
    pub(crate) first_record: u32,
    pub(crate) records: u32,
    pub(crate) candidates: u32,
    pub(crate) map_globals: &'a wgpu::Buffer,
    pub(crate) arena: &'a wgpu::Buffer,
    pub(crate) draws: &'a wgpu::Buffer,
}

/// A buffer of `size` bytes written by `fill` while mapped at creation, so
/// no CPU copy of its contents is built first.
fn mapped(
    gpu: &RendererDevice,
    label: &'static str,
    size: u64,
    usage: wgpu::BufferUsages,
    fill: impl FnOnce(&mut wgpu::BufferViewMut),
) -> crate::Result<TrackedBuffer> {
    let device = gpu.device();
    let size = size.max(16).div_ceil(4) * 4;
    // gpu-alloc: MapLabels
    let buffer = crate::renderer::gpu_checked(&device, label, || {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: true,
        })
    })?;
    {
        // Written straight into mapped GPU memory (rule 3).
        let mut range = buffer
            .get_mapped_range_mut(..)
            .map_err(|error| MapError::Gpu(format!("{label}: {error:?}")))?;
        fill(&mut range);
    }
    buffer.unmap();
    Ok(TrackedBuffer::new(
        gpu.ledger(),
        GpuResourceKind::MapLabels,
        buffer,
    ))
}

/// A buffer of `size` bytes the label passes write.
fn scratch(
    gpu: &RendererDevice,
    label: &'static str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> crate::Result<TrackedBuffer> {
    let device = gpu.device();
    // gpu-alloc: MapLabels
    let buffer = crate::renderer::gpu_checked(&device, label, || {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size.max(16).div_ceil(4) * 4,
            usage,
            mapped_at_creation: false,
        })
    })?;
    Ok(TrackedBuffer::new(
        gpu.ledger(),
        GpuResourceKind::MapLabels,
        buffer,
    ))
}

/// The label styles in document order (four `vec4` each; zero for a style
/// without labels), then each style's dragged offsets sorted by feature,
/// sizes in physical pixels.
fn write_styles(config: &super::MapConfig, scale: f32, srgb: bool, out: &mut wgpu::BufferViewMut) {
    let n = config.layers.len();
    let mut next = (4 * n) as u32;
    for (i, style) in config.layers.iter().enumerate() {
        let Some(label) = &style.label else {
            continue;
        };
        // A point sized by a column (#1041) places its label past the size
        // map's largest radius, so no marker reaches its text; the marker
        // itself draws at its own mapped radius.
        let radius = style
            .point_size_map
            .as_ref()
            .map_or(style.point_radius, |map| map.min_px.max(map.max_px));
        let marker = if style.draws_point() && radius > 0.0 {
            radius * scale
        } else {
            0.0
        };
        let count = label.offsets.len() as u32;
        let gpu = LabelStyleGpu {
            fill: super::prepare::color(label.color, srgb),
            halo: label
                .halo
                .map_or([0.0; 4], |c| super::prepare::color(c, srgb)),
            sizes: [
                label.font_size * scale,
                if label.halo.is_some() {
                    label.halo_width * scale
                } else {
                    0.0
                },
                marker,
                MARKER_GAP_PX * scale,
            ],
            info: [
                u32::from(label.hide_unplaced_points && marker > 0.0),
                next,
                count,
                // The style drawn last (on top) places first.
                (n - 1 - i) as u32,
            ],
        };
        let at = i * 64;
        out.slice(at..at + 64)
            .copy_from_slice(bytemuck::bytes_of(&gpu));
        // The offsets, sorted by feature (`MapConfig::validate`).
        let base = next as usize * 16;
        for (j, o) in label.offsets.iter().enumerate() {
            let entry = [f32::from_bits(o.feature), o.dx * scale, o.dy * scale, 0.0];
            out.slice(base + j * 16..base + j * 16 + 16)
                .copy_from_slice(bytemuck::cast_slice(&entry));
        }
        next += count;
    }
}

impl LabelAtlas {
    /// Gather, sort and place the frame's label candidates on the GPU and
    /// return what draws the kept ones. The CPU knows only the counts.
    pub(crate) fn place(
        &mut self,
        map: &super::MapPipelines,
        input: LabelInput<'_>,
    ) -> crate::Result<LabelDraw> {
        let slot = &mut self.pipelines[usize::from(map.values)];
        let stale = slot
            .as_ref()
            .is_none_or(|p| p.format != map.format || p.sample_count != map.sample_count);
        if stale {
            *slot = Some(super::create::LabelPipelines::create(
                &self.gpu.device(),
                self.gpu.pipeline_cache(),
                map,
            ));
        }
        let pipelines = slot
            .clone()
            .ok_or(crate::FiggyError::internal("map label pipelines"))?;
        let pipelines = &pipelines;
        let gpu = &self.gpu;
        let n = input.candidates;
        let sorted = n.checked_next_power_of_two().ok_or(MapError::Gpu(
            "too many map label candidates for one sort".into(),
        ))?;
        let area = input.area;
        let edge = GRID_PX * input.scale;
        let cols = ((area.width as f32 / edge).ceil() as u32).max(1);
        let rows = ((area.height as f32 / edge).ceil() as u32).max(1);
        let row_words = cols.div_ceil(32);
        let globals = LabelGlobalsGpu {
            area: [
                area.x as f32,
                area.y as f32,
                (area.x + area.width) as f32,
                (area.y + area.height) as f32,
            ],
            constants: [edge, BAKE_PX, super::prepare::TILE_PX as f32, SPREAD_PX],
            counts: [input.first_record, input.records, n, sorted],
            grid: [cols, rows, row_words, 0],
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let globals_buffer = mapped(
            gpu,
            "map label globals",
            64,
            wgpu::BufferUsages::UNIFORM,
            |out| {
                out.slice(0..64)
                    .copy_from_slice(bytemuck::bytes_of(&globals))
            },
        )?;
        let offsets: u64 = input
            .config
            .layers
            .iter()
            .filter_map(|s| s.label.as_ref())
            .map(|l| l.offsets.len() as u64)
            .sum();
        let styles = mapped(
            gpu,
            "map label styles",
            (input.config.layers.len() as u64 * 4 + offsets) * 16,
            storage,
            |out| write_styles(input.config, input.scale, input.srgb, out),
        )?;
        let candidates = scratch(
            gpu,
            "map label candidates",
            u64::from(n) * CANDIDATE_BYTES,
            storage,
        )?;
        let keys = scratch(gpu, "map label keys", u64::from(sorted) * 16, storage)?;
        let grid = scratch(
            gpu,
            "map label grid",
            u64::from(rows) * u64::from(row_words) * 4,
            storage | wgpu::BufferUsages::COPY_DST,
        )?;
        let placed = scratch(
            gpu,
            "map labels kept",
            16 + u64::from(n) * CANDIDATE_BYTES,
            storage | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC,
        )?;
        // The bitonic steps, one per sort dispatch, each at an aligned
        // dynamic offset.
        let device = gpu.device();
        let stride = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(16);
        let log = sorted.trailing_zeros();
        let step_count = u64::from(log) * u64::from(log + 1) / 2;
        let steps = mapped(
            gpu,
            "map label sort steps",
            step_count.max(1) * stride,
            wgpu::BufferUsages::UNIFORM,
            |out| {
                let mut at = 0usize;
                let mut k = 2u32;
                while k <= sorted && k >= 2 {
                    let mut j = k / 2;
                    while j > 0 {
                        out.slice(at..at + 16)
                            .copy_from_slice(bytemuck::cast_slice(&[k, j, 0u32, 0]));
                        at += stride as usize;
                        j /= 2;
                    }
                    k = match k.checked_mul(2) {
                        Some(k) => k,
                        None => break,
                    };
                }
            },
        )?;
        fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }
        }
        let place_map = crate::renderer::gpu_checked(&device, "map label bind group", || {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("map label placement map"),
                layout: &pipelines.place_map,
                entries: &[
                    entry(0, input.map_globals),
                    entry(1, input.arena),
                    entry(2, input.draws),
                ],
            })
        })?;
        let place = crate::renderer::gpu_checked(&device, "map label bind group", || {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("map label placement"),
                layout: &pipelines.place,
                entries: &[
                    entry(0, &globals_buffer),
                    entry(1, &self.cells),
                    entry(2, &styles),
                    entry(3, &candidates),
                    entry(4, &keys),
                    entry(5, &grid),
                    entry(6, &placed),
                ],
            })
        })?;
        let step = crate::renderer::gpu_checked(&device, "map label bind group", || {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("map label sort step"),
                layout: &pipelines.step,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &steps,
                        offset: 0,
                        size: wgpu::BufferSize::new(16),
                    }),
                }],
            })
        })?;
        let draw = crate::renderer::gpu_checked(&device, "map label bind group", || {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("map label draw"),
                layout: &pipelines.draw,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&pipelines.sampler),
                    },
                    entry(2, &self.cells),
                    entry(3, &styles),
                    entry(4, &placed),
                    entry(5, &globals_buffer),
                ],
            })
        })?;
        // Workgroups of 64, laid out in rows so no count meets the
        // per-dimension dispatch limit.
        let groups = sorted.div_ceil(64);
        let max = device.limits().max_compute_workgroups_per_dimension.max(1);
        let (gx, gy) = (groups.min(max), groups.div_ceil(groups.min(max)));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("map label placement"),
        });
        encoder.clear_buffer(&grid, 0, None);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("map label placement"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &place_map, &[]);
            pass.set_bind_group(1, &place, &[]);
            pass.set_bind_group(2, &step, &[0]);
            pass.set_pipeline(&pipelines.gather);
            pass.dispatch_workgroups(gx, gy, 1);
            pass.set_pipeline(&pipelines.sort);
            for i in 0..step_count {
                let offset = u32::try_from(i * stride)
                    .map_err(|_| MapError::Gpu("map label sort steps past 4 GiB".into()))?;
                pass.set_bind_group(2, &step, &[offset]);
                pass.dispatch_workgroups(gx, gy, 1);
            }
            pass.set_pipeline(&pipelines.keep);
            pass.dispatch_workgroups(1, 1, 1);
        }
        gpu.queue().submit([encoder.finish()]);
        Ok(LabelDraw {
            pipelines: pipelines.clone(),
            bind_group: draw,
            placed,
            area,
            _globals: globals_buffer,
            _styles: styles,
            _candidates: candidates,
            _keys: keys,
            _grid: grid,
            _steps: steps,
            _texture: Arc::clone(&self.texture),
            _cells: Arc::clone(&self.cells),
        })
    }
}

/// Bakes the labels of tile `id` of `archive` (`payload`, parsed as
/// `view`) into the atlas and writes its slots: one cell per label of its
/// label sections, in section order, the layer's family from `families`
/// (archive layer, font family; a layer without one gets no cells).
/// `false` when the atlas is full: the caller starts a new generation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bake_tile(
    arena: &mut super::MapArena,
    archive: ChartId,
    id: super::TileId,
    payload: &[u8],
    view: &model::map::TileView<'_>,
    families: &[(u32, &str)],
    stamp: (u64, u64),
    cells: &mut Vec<u32>,
) -> crate::Result<bool> {
    cells.clear();
    for i in 0..view.section_count() {
        let Some(section) = view.section(i) else {
            continue;
        };
        if section.kind != model::map::SectionKind::Label {
            continue;
        }
        let family = families
            .iter()
            .find(|(layer, _)| *layer == section.layer)
            .map(|(_, f)| *f);
        for k in 0..section.item_count {
            let text = family.and_then(|f| {
                let params = view.label(&section, k)?;
                let at = section.item_features as usize + 4 * k as usize;
                let feature = u32::from_le_bytes(payload.get(at..at + 4)?.try_into().ok()?);
                Some((f, feature, view.string(&section, params.text)?))
            });
            let cell = match text {
                None => NO_CELL,
                Some((family, feature, text)) => {
                    match arena
                        .labels
                        .cell(archive, section.layer, feature, family, text)?
                    {
                        Some(cell) => cell,
                        None => return Ok(false),
                    }
                }
            };
            cells.push(cell);
        }
    }
    if !cells.is_empty() {
        arena.write_slots(archive, id, cells, stamp)?;
    }
    Ok(true)
}

/// `text` in `family` as a signed distance field: each texel holds
/// `0.5 + d / (2 * SPREAD_PX)` clamped, `d` the distance in texels to the
/// glyphs' edge (positive inside). `None` when nothing draws.
pub(crate) fn bake(text: &str, family: &str) -> Option<Field> {
    use crate::text_render::{FontPolicy, draw_plain_text, measure_plain_text};
    let policy = FontPolicy::Standard;
    let m = measure_plain_text(text, family, BAKE_PX, false, false, policy);
    if !(m.width > 0.0 && m.height() > 0.0) {
        return None;
    }
    let pad = SPREAD_PX.ceil() as u32 + 1;
    // A text wider than the atlas (about 150 characters at the bake size)
    // is cut at its width.
    let width = (m.width.ceil() as u32 + 2 * pad).min(ATLAS_WIDTH);
    let height = m.height().ceil() as u32 + 2 * pad;
    let mut canvas = crate::raster::Canvas::new(width, height)?;
    let baseline = pad as f32 + m.ascent;
    draw_plain_text(
        &mut canvas,
        text,
        (pad as f32, baseline),
        crate::Color::WHITE,
        family,
        BAKE_PX,
        false,
        false,
        policy,
    )
    .ok()?;
    let rgba = canvas.pixels_mut();
    let n = (width * height) as usize;
    let coverage: Vec<f32> = (0..n).map(|i| f32::from(rgba[i * 4 + 3]) / 255.0).collect();
    let texels = distance_field(&coverage, width as usize, height as usize, SPREAD_PX);
    Some(Field {
        width,
        height,
        texels,
        text: [m.width, m.height()],
        baseline,
        ascent: m.ascent,
    })
}

/// The signed distance field of a coverage raster: the squared distance
/// transform (Felzenszwalb and Huttenlocher) of the inside and of the
/// outside, with each edge texel's coverage moving its edge by up to half a
/// texel.
pub(crate) fn distance_field(coverage: &[f32], w: usize, h: usize, spread: f32) -> Vec<u8> {
    const INF: f64 = 1e20;
    let mut outside = vec![0.0f64; w * h];
    let mut inside = vec![0.0f64; w * h];
    for (i, &a) in coverage.iter().enumerate() {
        // `outside` is the squared distance to the nearest inked texel,
        // `inside` to the nearest blank one.
        outside[i] = if a >= 0.5 { 0.0 } else { INF };
        inside[i] = if a < 0.5 { 0.0 } else { INF };
    }
    edt(&mut outside, w, h);
    edt(&mut inside, w, h);
    coverage
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            // Texel centres sit half a texel from an edge between texels;
            // an edge texel's coverage moves its edge inside it.
            let d = if a >= 0.5 {
                inside[i].sqrt() as f32 - 0.5 + (a - 1.0)
            } else {
                0.5 - outside[i].sqrt() as f32 + a
            };
            let v = 0.5 + d / (2.0 * spread);
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        })
        .collect()
}

/// The 2D squared Euclidean distance transform in place: columns, then
/// rows.
fn edt(grid: &mut [f64], w: usize, h: usize) {
    let n = w.max(h);
    let mut f = vec![0.0f64; n];
    let mut d = vec![0.0f64; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    for x in 0..w {
        for y in 0..h {
            f[y] = grid[y * w + x];
        }
        edt_1d(&f[..h], &mut d[..h], &mut v, &mut z);
        for y in 0..h {
            grid[y * w + x] = d[y];
        }
    }
    for y in 0..h {
        f[..w].copy_from_slice(&grid[y * w..y * w + w]);
        edt_1d(&f[..w], &mut d[..w], &mut v, &mut z);
        grid[y * w..y * w + w].copy_from_slice(&d[..w]);
    }
}

/// The lower envelope of the parabolas `(q - p)^2 + f[p]`.
fn edt_1d(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        let qf = q as f64;
        let mut s;
        loop {
            let p = v[k] as f64;
            s = ((f[q] + qf * qf) - (f[v[k]] + p * p)) / (2.0 * qf - 2.0 * p);
            // z[0] is -inf, so this stops at the first parabola.
            if s <= z[k] {
                k -= 1;
            } else {
                break;
            }
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        let qf = q as f64;
        while z[k + 1] < qf {
            k += 1;
        }
        let p = v[k] as f64;
        *out = (qf - p) * (qf - p) + f[v[k]];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_field_of_a_square() {
        // An 8x8 inked square in a 24x24 raster.
        let (w, h) = (24, 24);
        let mut cov = vec![0.0f32; w * h];
        for y in 8..16 {
            for x in 8..16 {
                cov[y * w + x] = 1.0;
            }
        }
        let f = distance_field(&cov, w, h, 4.0);
        let at = |x: usize, y: usize| f32::from(f[y * w + x]) / 255.0;
        // The centre texel is 3.5 texels inside the edge. Far outside: 0.
        assert!(
            (at(12, 12) - (0.5 + 3.5 / 8.0)).abs() < 0.01,
            "{}",
            at(12, 12)
        );
        assert!(at(0, 0) < 0.05);
        // The edge sits at 0.5 between texels 7 and 8.
        assert!(at(8, 12) > 0.5 && at(7, 12) < 0.5);
        // Two texels out: 0.5 - 2.5 / 8.
        assert!(
            (at(5, 12) - (0.5 - 2.5 / 8.0)).abs() < 0.01,
            "{}",
            at(5, 12)
        );
    }

    #[test]
    fn bakes_hangul_and_latin() {
        for text in ["Seoul", "서울"] {
            let Some(field) = bake(text, "sans-serif") else {
                // No face draws Hangul on this machine: nothing to check.
                assert_ne!(text, "Seoul", "the bundled face draws Latin");
                continue;
            };
            assert_eq!(field.texels.len(), (field.width * field.height) as usize);
            // Strokes at the bake size are one to three texels wide, so
            // their middles sit up to about a texel inside the edge (0.5).
            assert!(field.texels.iter().any(|&t| t > 128), "{text}: ink");
            assert!(field.texels.iter().any(|&t| t < 30), "{text}: background");
            assert!(field.text[0] > 10.0);
        }
    }
}
