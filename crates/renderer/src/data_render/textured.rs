//! Textured layers: RGBA texture upload, the linear sampler and texture
//! bind groups, the shared shader modules, the fullscreen textured pipeline,
//! the unit quad and the AxisLayer handle a composited layer is drawn from.

use super::*;
use crate::shader_assembly::AssemblySet;

/// Upload an RGBA8 pixel array to a 2D texture, usable as `TEXTURE_BINDING`
/// and `COPY_DST`. No mipmaps, no MSAA.
///
/// Format is `Rgba8Unorm` (non-sRGB) on purpose: paired with a non-sRGB
/// surface, the GPU blends bytes directly so the result matches the raster's
/// gamma-incorrect blend path pixel-for-pixel. Switching either side to an
/// sRGB-aware format would break that parity (most visible at AA edges).
///
/// Returns an error if the texture exceeds the cached device 2D texture limit,
/// or if `rgba.len() != width * height * 4` (a panel sized differently from
/// the raster it is given, for example).
pub fn upload_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    max_texture_dimension_2d: u32,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> crate::Result<wgpu::Texture> {
    if width == 0 || height == 0 {
        return Err(crate::FiggyError::InvalidChartArea { width, height });
    }
    let max_dim = width.max(height);
    if max_dim > max_texture_dimension_2d {
        return Err(crate::FiggyError::GpuResourceLimit {
            resource: "rgba texture dimension",
            requested: max_dim as u64,
            limit: max_texture_dimension_2d as u64,
        });
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    if expected != Some(rgba.len()) {
        return Err(crate::FiggyError::InvalidConfig {
            field: "rgba texture",
            kind: crate::RuleKind::RgbaBufferLength,
        });
    }

    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };

    let texture_desc = wgpu::TextureDescriptor {
        label: Some("figgy rgba texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    };
    // gpu-alloc: caller
    let texture = crate::renderer::create_texture_checked(device, &texture_desc, "rgba texture")?;

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );

    Ok(texture)
}

/// Linear sampler for the overlay quad. `ClampToEdge` avoids edge fringing
/// when the quad's UVs touch 0/1.
pub fn create_linear_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("figgy linear sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        lod_min_clamp: 0.0,
        lod_max_clamp: 0.0,
        compare: None,
        anisotropy_clamp: 1,
        border_color: None,
    })
}

/// Bind-group layout: one 2D texture (binding 0) + one filtering sampler
/// (binding 1), both fragment-only.
pub fn create_texture_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy texture+sampler layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        },
    )
}

/// Build a bind group binding `view` + `sampler` into the layout above.
pub fn create_texture_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy texture bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

pub(crate) fn multisample_state(sample_count: u32) -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: sample_count,
        mask: !0,
        alpha_to_coverage_enabled: false,
    }
}

/// A colour target blended with `blend` into `format`, every channel
/// written: the target of every data draw.
pub(crate) fn blended_target(
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(blend),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

/// Which instance slots of a vertex-buffer pipeline bind a single-lane pool
/// column (#630): bit `s` set when slot `s` reads 4 bytes per value, a
/// `Float32` (or `Uint32`) attribute into the same `vec2` input, whose
/// missing second component WebGPU fills with 0. Clear bits bind `(hi, lo)`
/// pairs at 8 bytes, the layout every pipeline had before. The variant of a
/// pipeline kind for a set of bits is created by the first frame that draws
/// it; [`Self::PAIRS`] is the kind's existing pipeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SlotLanes(pub(crate) u8);

impl SlotLanes {
    /// Every slot binds pairs.
    pub(crate) const PAIRS: Self = Self(0);
    /// The distinct values of the mask: the size of a kind's variant table.
    pub(crate) const COUNT: usize = 1 << u8::BITS;

    /// Whether slot `slot` binds a single-lane column.
    pub(crate) const fn single(self, slot: usize) -> bool {
        slot < u8::BITS as usize && (self.0 >> slot) & 1 == 1
    }

    /// The mask with slot `slot` set to single-lane when `single`.
    pub(crate) const fn with(self, slot: usize, single: bool) -> Self {
        if single && slot < u8::BITS as usize {
            Self(self.0 | (1 << slot))
        } else {
            self
        }
    }

    /// The mask with slot `slot` set to the lanes of `column` (a column
    /// stored at one word per value).
    pub(crate) fn with_column(self, slot: usize, column: &super::ColumnHandle) -> Self {
        self.with(slot, column.lane_words() == 1)
    }

    /// The bytes per value of a pool slot: 4 for a single lane, 8 for a
    /// pair.
    pub(crate) const fn stride(self, slot: usize) -> wgpu::BufferAddress {
        if self.single(slot) {
            crate::data::COLUMN_SINGLE_LANE_BYTES as wgpu::BufferAddress
        } else {
            crate::data::COLUMN_VALUE_BYTES as wgpu::BufferAddress
        }
    }

    /// The table index of this mask.
    pub(crate) const fn index(self) -> usize {
        self.0 as usize
    }
}

/// The variants of one vertex-buffer pipeline kind for single-lane columns
/// (#630), by [`SlotLanes`]: each created by the first frame
/// that draws its mask, as the kinds themselves are (#341). The table is a
/// fixed array of every mask, allocated with the kind's first variant; a
/// kind no single-lane column reaches allocates nothing.
///
/// A frame's layers ask for their masks through [`Self::get`]; a mask that
/// is not there yet is recorded in `missed` and the frame's layers are built
/// again once `TargetPipelines::ensure_missed_lanes` has created it. The
/// layer builders are the one place that reads which column binds which
/// slot, so no second reading of a series can disagree with them.
pub(crate) struct LaneVariants {
    table: Option<Box<[Option<wgpu::RenderPipeline>; SlotLanes::COUNT]>>,
    /// The masks asked for and not found, one bit each.
    missed: [std::sync::atomic::AtomicU64; SlotLanes::COUNT / 64],
}

impl Default for LaneVariants {
    fn default() -> Self {
        Self {
            table: None,
            missed: std::array::from_fn(|_| std::sync::atomic::AtomicU64::new(0)),
        }
    }
}

impl LaneVariants {
    /// The variant for `lanes`, or `None` with the mask recorded as missed.
    /// `lanes` is never [`SlotLanes::PAIRS`]: the kind's own
    /// slot holds that.
    pub(crate) fn get(&self, lanes: SlotLanes) -> Option<&wgpu::RenderPipeline> {
        let found = self
            .table
            .as_ref()
            .and_then(|table| table[lanes.index()].as_ref());
        if found.is_none() {
            let index = lanes.index();
            self.missed[index / 64]
                .fetch_or(1 << (index % 64), std::sync::atomic::Ordering::Relaxed);
        }
        found
    }

    /// Whether the variant for `lanes` exists, without recording a miss.
    pub(crate) fn contains(&self, lanes: SlotLanes) -> bool {
        self.table
            .as_ref()
            .is_some_and(|table| table[lanes.index()].is_some())
    }

    /// Take the missed masks, clearing them.
    pub(crate) fn take_missed(&mut self) -> impl Iterator<Item = SlotLanes> + use<> {
        let words: [u64; SlotLanes::COUNT / 64] =
            std::array::from_fn(|i| std::mem::take(self.missed[i].get_mut()));
        (0..SlotLanes::COUNT)
            .filter(move |&index| (words[index / 64] >> (index % 64)) & 1 == 1)
            .map(|index| SlotLanes(index as u8))
    }

    /// Whether any mask was asked for and not found since the last take.
    pub(crate) fn has_missed(&self) -> bool {
        self.missed
            .iter()
            .any(|word| word.load(std::sync::atomic::Ordering::Relaxed) != 0)
    }

    /// Store the variant for `lanes`.
    pub(crate) fn insert(&mut self, lanes: SlotLanes, pipeline: wgpu::RenderPipeline) {
        let table = self
            .table
            .get_or_insert_with(|| Box::new([const { None }; SlotLanes::COUNT]));
        table[lanes.index()] = Some(pipeline);
    }

    /// The variants created, for the pipeline counts a measurement reports.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.table
            .as_ref()
            .map_or(0, |table| table.iter().flatten().count())
    }
}

/// `attrs` with each two-component format narrowed to its single-lane form
/// (`Float32x2` to `Float32`, `Uint32x2` to `Uint32`), the attributes a
/// [`SlotLanes`] single slot reads. One-component formats are unchanged.
pub(crate) const fn single_lane_attributes<const N: usize>(
    attrs: [[wgpu::VertexAttribute; 1]; N],
) -> [[wgpu::VertexAttribute; 1]; N] {
    let mut out = attrs;
    let mut i = 0;
    while i < N {
        out[i][0].format = match attrs[i][0].format {
            wgpu::VertexFormat::Float32x2 => wgpu::VertexFormat::Float32,
            wgpu::VertexFormat::Uint32x2 => wgpu::VertexFormat::Uint32,
            other => other,
        };
        i += 1;
    }
    out
}

/// The parts of a render pipeline's descriptor that differ between the data
/// pipelines (#341). Every other part is shared: one module for both stages
/// with the default compilation options, triangles of `topology` without a
/// strip index format, counter-clockwise and unculled, filled, one colour
/// target and no multiview. The pipeline cache is the renderer's (#478).
pub(crate) struct RenderPipelineSpec<'a> {
    pub(crate) label: &'a str,
    pub(crate) layout: &'a wgpu::PipelineLayout,
    pub(crate) shader: &'a wgpu::ShaderModule,
    /// The vertex and fragment entry points.
    pub(crate) entries: (&'a str, &'a str),
    pub(crate) buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub(crate) topology: wgpu::PrimitiveTopology,
    pub(crate) depth_stencil: Option<wgpu::DepthStencilState>,
    pub(crate) multisample: wgpu::MultisampleState,
    pub(crate) target: wgpu::ColorTargetState,
}

impl RenderPipelineSpec<'_> {
    /// The pipeline layout over `groups`, which a spec names.
    pub(crate) fn layout(
        device: &wgpu::Device,
        label: &str,
        groups: &[Option<&wgpu::BindGroupLayout>],
    ) -> wgpu::PipelineLayout {
        crate::gpu_compile::pipeline_layout(
            device,
            &wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            },
        )
    }

    /// Create the pipeline this spec describes, through `cache`.
    pub(crate) fn create(
        self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
    ) -> wgpu::RenderPipeline {
        self.create_with(device, cache, &[])
    }

    /// [`Self::create`] with the module's override `constants` set in both
    /// stages: a compressed genomic axis' pipelines (#670,
    /// `GENOMIC_COMPRESSED_CONSTANTS`).
    pub(crate) fn create_with(
        self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        constants: &[(&str, f64)],
    ) -> wgpu::RenderPipeline {
        let options = || wgpu::PipelineCompilationOptions {
            constants,
            ..Default::default()
        };
        crate::gpu_compile::render_pipeline(
            device,
            cache,
            &wgpu::RenderPipelineDescriptor {
                label: Some(self.label),
                layout: Some(self.layout),
                vertex: wgpu::VertexState {
                    module: self.shader,
                    entry_point: Some(self.entries.0),
                    compilation_options: options(),
                    buffers: self.buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: self.topology,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: self.depth_stencil,
                multisample: self.multisample,
                fragment: Some(wgpu::FragmentState {
                    module: self.shader,
                    entry_point: Some(self.entries.1),
                    compilation_options: options(),
                    targets: &[Some(self.target)],
                }),
                multiview_mask: None,
                cache: None,
            },
        )
    }
}

/// One compiled module per WGSL file. Precise, mapped, pick-ring, and styled
/// pipelines reuse these instead of re-running naga on the same source.
///
/// Each data module is compiled when a pipeline first reads it (#692), so a
/// renderer that only draws lines never parses the bar, field or vector
/// sources: its accessors take `&mut self` and compile a missing module
/// once; a prewarm, which creates every pipeline, compiles every one. The fullscreen module, which the axis
/// pipeline every renderer creates reads, is compiled with the set.
#[derive(Clone)]
pub(crate) struct ShaderModules {
    /// Which shader set every data module here was assembled as
    /// (#299): the set of the whole pipeline set built from them.
    pub set: AssemblySet,
    device: wgpu::Device,
    pub fullscreen: wgpu::ShaderModule,
    line: Option<wgpu::ShaderModule>,
    scatter: Option<wgpu::ShaderModule>,
    errorbar: Option<wgpu::ShaderModule>,
    bar: Option<wgpu::ShaderModule>,
    field: Option<wgpu::ShaderModule>,
    /// The assembled vector modules (`vector.rs`), one per input form, in
    /// [`vector::VectorInput`] order: points, grid, the streamline
    /// arrowheads' path and a 3D chart's arrows (#211).
    vectors: [Option<wgpu::ShaderModule>; 5],
    /// The genomic scatter module (#645), compiled by the first genomic
    /// chart's markers.
    #[cfg(feature = "genomic")]
    scatter_genomic: Option<wgpu::ShaderModule>,
    /// The highlight ring module (#651), compiled with the first series
    /// that highlights rows.
    scatter_highlight: Option<wgpu::ShaderModule>,
    /// Its genomic twin (#651, #645).
    #[cfg(feature = "genomic")]
    scatter_genomic_highlight: Option<wgpu::ShaderModule>,
    /// The monotonic highlight module (#651, #271).
    #[cfg(feature = "monotonic")]
    monotonic_highlight: Option<wgpu::ShaderModule>,
    /// The tile matrix module (#648), compiled by the first tile matrix.
    #[cfg(feature = "tile_matrix")]
    tile_matrix: Option<wgpu::ShaderModule>,
    /// The letter bar module (#671), compiled by the first letter bar.
    #[cfg(all(feature = "bar", feature = "sequence"))]
    bar_letter: Option<wgpu::ShaderModule>,
    /// The genomic line module (#645), compiled by the first genomic
    /// chart's line or fill.
    #[cfg(feature = "genomic")]
    line_genomic: Option<wgpu::ShaderModule>,
    /// The genomic range bar module (#645), compiled by the first genomic
    /// chart's range bars.
    #[cfg(feature = "genomic")]
    range_bar_genomic: Option<wgpu::ShaderModule>,
    /// The polar range bar module (#666), compiled by the first polar
    /// chart's range bars.
    range_bar_polar: Option<wgpu::ShaderModule>,
    /// The genomic polar range bar module (#666, #645).
    #[cfg(feature = "genomic")]
    range_bar_polar_genomic: Option<wgpu::ShaderModule>,
    /// The ribbon module (#649), compiled by the first ribbon drawn.
    #[cfg(feature = "ribbon")]
    ribbon: Option<wgpu::ShaderModule>,
    /// The genomic ribbon module (#649, #645), compiled by the first
    /// ribbon drawn along a genomic axis.
    #[cfg(all(feature = "ribbon", feature = "genomic"))]
    ribbon_genomic: Option<wgpu::ShaderModule>,
    #[cfg(feature = "ribbon")]
    ribbon_flow: Option<wgpu::ShaderModule>,
    /// The tree module (#646), compiled the first time a tree is drawn.
    #[cfg(feature = "hierarchy")]
    tree: Option<wgpu::ShaderModule>,
}

impl ShaderModules {
    pub(crate) fn new(device: &wgpu::Device, set: AssemblySet) -> Self {
        Self {
            set,
            device: device.clone(),
            fullscreen: Self::fullscreen(device),
            line: None,
            scatter: None,
            errorbar: None,
            bar: None,
            field: None,
            vectors: [None, None, None, None, None],
            #[cfg(feature = "genomic")]
            scatter_genomic: None,
            scatter_highlight: None,
            #[cfg(feature = "genomic")]
            scatter_genomic_highlight: None,
            #[cfg(feature = "monotonic")]
            monotonic_highlight: None,
            #[cfg(feature = "tile_matrix")]
            tile_matrix: None,
            #[cfg(all(feature = "bar", feature = "sequence"))]
            bar_letter: None,
            #[cfg(feature = "genomic")]
            line_genomic: None,
            #[cfg(feature = "genomic")]
            range_bar_genomic: None,
            range_bar_polar: None,
            #[cfg(feature = "genomic")]
            range_bar_polar_genomic: None,
            #[cfg(feature = "ribbon")]
            ribbon: None,
            #[cfg(all(feature = "ribbon", feature = "genomic"))]
            ribbon_genomic: None,
            #[cfg(feature = "ribbon")]
            ribbon_flow: None,
            #[cfg(feature = "hierarchy")]
            tree: None,
        }
    }

    /// Take every module `other` compiled that this set has not, both of
    /// the same shader set: an export's modules (#795), compiled for its
    /// own target's pipelines, serve the screen and the next export. A
    /// module does not depend on a target's format or sample count.
    pub(crate) fn adopt(&mut self, other: &Self) {
        if self.set != other.set {
            return;
        }
        let fill = |mine: &mut Option<wgpu::ShaderModule>, theirs: &Option<wgpu::ShaderModule>| {
            if mine.is_none() {
                mine.clone_from(theirs);
            }
        };
        fill(&mut self.line, &other.line);
        fill(&mut self.scatter, &other.scatter);
        fill(&mut self.errorbar, &other.errorbar);
        fill(&mut self.bar, &other.bar);
        fill(&mut self.field, &other.field);
        for (mine, theirs) in self.vectors.iter_mut().zip(&other.vectors) {
            fill(mine, theirs);
        }
        #[cfg(feature = "genomic")]
        {
            fill(&mut self.scatter_genomic, &other.scatter_genomic);
            fill(&mut self.line_genomic, &other.line_genomic);
            fill(&mut self.range_bar_genomic, &other.range_bar_genomic);
        }
        #[cfg(feature = "ribbon")]
        fill(&mut self.ribbon, &other.ribbon);
        #[cfg(all(feature = "ribbon", feature = "genomic"))]
        {
            fill(&mut self.ribbon_genomic, &other.ribbon_genomic);
            fill(&mut self.ribbon_flow, &other.ribbon_flow);
        }
    }

    pub(crate) fn line(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.line
            .get_or_insert_with(|| Self::compile_line(device, set))
    }

    pub(crate) fn scatter(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.scatter
            .get_or_insert_with(|| Self::compile_scatter(device, set))
    }

    /// The genomic scatter module (#645), compiled if missing.
    #[cfg(feature = "genomic")]
    pub(crate) fn scatter_genomic(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.scatter_genomic.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy scatter genomic shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::SCATTER_GENOMIC_SHADER_BY_SET.of(set).source().into(),
                    ),
                },
            )
        })
    }

    /// The highlight ring module (#651), compiled if missing.
    pub(crate) fn scatter_highlight(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.scatter_highlight.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy scatter highlight shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::SCATTER_HIGHLIGHT_SHADER_BY_SET
                            .of(set)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// The monotonic highlight module (#651, #271), compiled if missing.
    #[cfg(feature = "monotonic")]
    pub(crate) fn monotonic_highlight(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.monotonic_highlight.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy monotonic highlight shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::MONOTONIC_HIGHLIGHT_SHADER_BY_SET
                            .of(set)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// The genomic highlight ring module (#651, #645), compiled if missing.
    #[cfg(feature = "genomic")]
    pub(crate) fn scatter_genomic_highlight(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.scatter_genomic_highlight.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy scatter genomic highlight shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::SCATTER_GENOMIC_HIGHLIGHT_SHADER_BY_SET
                            .of(set)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// The tile matrix module (#648), compiled if missing.
    #[cfg(feature = "tile_matrix")]
    pub(crate) fn tile_matrix(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.tile_matrix
            .get_or_insert_with(|| super::tile_matrix::shader_module(device, set))
    }

    /// The letter bar module (#671), compiled if missing.
    #[cfg(all(feature = "bar", feature = "sequence"))]
    pub(crate) fn bar_letter(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.bar_letter.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy letter bar shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::BAR_LETTER_SHADER_BY_SET.of(set).source().into(),
                    ),
                },
            )
        })
    }

    /// The genomic line module (#645), compiled if missing.
    #[cfg(feature = "genomic")]
    pub(crate) fn line_genomic(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.line_genomic.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy line genomic shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::LINE_GENOMIC_SHADER_BY_SET.of(set).source().into(),
                    ),
                },
            )
        })
    }

    /// The genomic range bar module (#645), compiled if missing.
    #[cfg(feature = "genomic")]
    pub(crate) fn range_bar_genomic(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.range_bar_genomic.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy range bar genomic shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::RANGE_BAR_GENOMIC_SHADER_BY_SET
                            .of(set)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// The polar range bar module (#666), compiled if missing.
    #[cfg_attr(not(feature = "bar"), allow(dead_code))]
    pub(crate) fn range_bar_polar(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.range_bar_polar.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy range bar polar shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::RANGE_BAR_POLAR_SHADER_BY_SET.of(set).source().into(),
                    ),
                },
            )
        })
    }

    /// The genomic polar range bar module (#666, #645), compiled if
    /// missing.
    #[cfg(feature = "genomic")]
    pub(crate) fn range_bar_polar_genomic(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.range_bar_polar_genomic.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy range bar polar genomic shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::RANGE_BAR_POLAR_GENOMIC_SHADER_BY_SET
                            .of(set)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// The ribbon module (#649), compiled if missing.
    #[cfg(feature = "ribbon")]
    pub(crate) fn ribbon(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.ribbon.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy ribbon shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::ribbon::RIBBON_SHADER_BY_SET.of(set).source().into(),
                    ),
                },
            )
        })
    }

    /// The flow ribbon module (#678), compiled if missing.
    #[cfg(feature = "ribbon")]
    pub(crate) fn ribbon_flow(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.ribbon_flow.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy ribbon flow shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::ribbon::RIBBON_FLOW_SHADER_BY_SET
                            .of(set)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// The genomic ribbon module (#649, #645), compiled if missing.
    #[cfg(all(feature = "ribbon", feature = "genomic"))]
    pub(crate) fn ribbon_genomic(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.ribbon_genomic.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy ribbon genomic shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::ribbon::RIBBON_GENOMIC_SHADER_BY_SET
                            .of(set)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// The tree module (#646), compiled if missing.
    #[cfg(feature = "hierarchy")]
    pub(crate) fn tree(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.tree.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy tree shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        super::TREE_SHADER_BY_SET.of(set).source().into(),
                    ),
                },
            )
        })
    }

    pub(crate) fn errorbar(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.errorbar
            .get_or_insert_with(|| Self::compile_errorbar(device, set))
    }

    pub(crate) fn bar(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.bar
            .get_or_insert_with(|| Self::compile_bar(device, set))
    }

    /// Which data modules are compiled, in the order line, scatter,
    /// errorbar, bar, field and the four vector inputs.
    #[cfg(test)]
    pub(crate) fn compiled(&self) -> [bool; 9] {
        let mut out = [false; 9];
        for (slot, module) in out.iter_mut().zip(
            [
                &self.line,
                &self.scatter,
                &self.errorbar,
                &self.bar,
                &self.field,
            ]
            .into_iter()
            .chain(&self.vectors),
        ) {
            *slot = module.is_some();
        }
        out
    }

    /// The bar module for a caller with shared access only, the stacked
    /// category fit's one-off reduction: the compiled one, or one compiled
    /// for that caller alone.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn bar_shared(&self) -> std::borrow::Cow<'_, wgpu::ShaderModule> {
        match &self.bar {
            Some(module) => std::borrow::Cow::Borrowed(module),
            None => std::borrow::Cow::Owned(Self::compile_bar(&self.device, self.set)),
        }
    }

    pub(crate) fn field(&mut self) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        self.field
            .get_or_insert_with(|| Self::compile_field(device, set))
    }

    /// The assembled vector module for one input form.
    pub(crate) fn vector(&mut self, input: vector::VectorInput) -> &wgpu::ShaderModule {
        let (device, set) = (&self.device, self.set);
        let slot = match input {
            vector::VectorInput::Points => 0,
            vector::VectorInput::Grid => 1,
            vector::VectorInput::Path => 2,
            vector::VectorInput::Points3d => 3,
            #[cfg(feature = "network")]
            vector::VectorInput::Edges => 4,
        };
        self.vectors[slot].get_or_insert_with(|| vector::shader_module(device, input, set))
    }

    /// The modules a data pick splices (`gpu_data_pick`), compiled if
    /// missing.
    pub(crate) fn data_pick(&mut self) -> crate::gpu_data_pick::DataPickShaders<'_> {
        let (device, set) = (&self.device, self.set);
        let bar = &*self
            .bar
            .get_or_insert_with(|| Self::compile_bar(device, set));
        let field = &*self
            .field
            .get_or_insert_with(|| Self::compile_field(device, set));
        let vector_grid = &*self.vectors[1]
            .get_or_insert_with(|| vector::shader_module(device, vector::VectorInput::Grid, set));
        let line = &*self
            .line
            .get_or_insert_with(|| Self::compile_line(device, set));
        crate::gpu_data_pick::DataPickShaders {
            bar,
            field,
            vector_grid,
            line,
            set,
        }
    }

    pub(crate) fn fullscreen(device: &wgpu::Device) -> wgpu::ShaderModule {
        crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy fullscreen textured shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("fullscreen_textured.wgsl").into()),
            },
        )
    }
    fn compile_line(device: &wgpu::Device, set: AssemblySet) -> wgpu::ShaderModule {
        crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy line columnar shader"),
                source: wgpu::ShaderSource::Wgsl(super::LINE_SHADER_BY_SET.of(set).source().into()),
            },
        )
    }
    fn compile_scatter(device: &wgpu::Device, set: AssemblySet) -> wgpu::ShaderModule {
        crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy scatter columnar shader"),
                source: wgpu::ShaderSource::Wgsl(
                    super::SCATTER_SHADER_BY_SET.of(set).source().into(),
                ),
            },
        )
    }
    fn compile_errorbar(device: &wgpu::Device, set: AssemblySet) -> wgpu::ShaderModule {
        crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy errorbar columnar shader"),
                source: wgpu::ShaderSource::Wgsl(
                    super::ERRORBAR_SHADER_BY_SET.of(set).source().into(),
                ),
            },
        )
    }
    fn compile_bar(device: &wgpu::Device, set: AssemblySet) -> wgpu::ShaderModule {
        crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy bar columnar shader"),
                source: wgpu::ShaderSource::Wgsl(super::BAR_SHADER_BY_SET.of(set).source().into()),
            },
        )
    }
    fn compile_field(device: &wgpu::Device, set: AssemblySet) -> wgpu::ShaderModule {
        crate::gpu_compile::shader_module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("figgy field columnar shader"),
                source: wgpu::ShaderSource::Wgsl(
                    super::FIELD_SHADER_BY_SET.of(set).source().into(),
                ),
            },
        )
    }
}

/// The data modules' render pipelines a browser renderer of `set` compiles
/// in the background, by source, each with its `(stage, pipeline label)`
/// pairs in order (#299). The fullscreen pipeline every frame draws through
/// is not among them: a renderer creates it directly.
#[cfg(target_arch = "wasm32")]
pub(crate) fn browser_render_sources(
    set: AssemblySet,
) -> [crate::browser_compile::RenderSource<'static>; 7] {
    [
        (
            super::LINE_SHADER_BY_SET.of(set).source().into(),
            &[
                ("precise line", "figgy line columnar pipeline"),
                ("colour-mapped line", "figgy line mapped pipeline"),
                ("parallel rows", "figgy line parallel pipeline"),
                (
                    "selected parallel row",
                    "figgy selected parallel row pipeline",
                ),
                ("line area fill", "figgy line area pipeline"),
                ("hand-drawn line", "figgy line styled pipeline"),
                ("milkyway ribbon", "figgy milkyway ribbon pipeline"),
                ("milkyway stars", "figgy milkyway stars pipeline"),
                (
                    "constellation line",
                    "figgy point constellation line pipeline",
                ),
            ],
        ),
        (
            super::SCATTER_SHADER_BY_SET.of(set).source().into(),
            &[
                ("precise scatter", "figgy scatter columnar pipeline"),
                ("mapped scatter", "figgy scatter mapped pipeline"),
                ("picked point ring", "figgy picked point ring pipeline"),
                (
                    "mapped picked point ring",
                    "figgy picked point mapped ring pipeline",
                ),
                ("hand-drawn scatter", "figgy scatter styled pipeline"),
                ("milkyway planets", "figgy milkyway planets pipeline"),
                (
                    "constellation stars",
                    "figgy point constellation stars pipeline",
                ),
            ],
        ),
        (
            super::ERRORBAR_SHADER_BY_SET.of(set).source().into(),
            &[
                ("precise errorbar", "figgy errorbar columnar pipeline"),
                ("mapped errorbar", "figgy errorbar mapped pipeline"),
                ("hand-drawn errorbar", "figgy errorbar styled pipeline"),
                ("milkyway jets", "figgy milkyway jets pipeline"),
            ],
        ),
        // Without the `bar` feature no histogram pipeline exists, so the
        // module lists no stage and nothing is compiled from it (#620).
        (
            super::BAR_SHADER_BY_SET.of(set).source().into(),
            if cfg!(feature = "bar") {
                &[
                    ("histogram bars", "figgy bar columnar pipeline"),
                    (
                        "mapped histogram bars",
                        "figgy mapped bar columnar pipeline",
                    ),
                    ("histogram pixel envelope", "histogram envelope fill"),
                    (
                        "selected histogram bin",
                        "figgy selected histogram bin pipeline",
                    ),
                ]
            } else {
                &[]
            },
        ),
        (
            super::FIELD_SHADER_BY_SET.of(set).source().into(),
            // Without the `field` feature no field pipeline exists (#620).
            if cfg!(feature = "field") {
                &[
                    ("heatmap field", "figgy field columnar pipeline"),
                    ("contour field", "figgy field contour pipeline"),
                    (
                        "label-gapped contour field",
                        "figgy labelled field contour pipeline",
                    ),
                    ("selected field data", "figgy selected field data pipeline"),
                ]
            } else {
                &[]
            },
        ),
        (
            super::tri_mesh::TRI_MESH_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &[
                ("triangle mesh", "figgy triangle mesh field pipeline"),
                (
                    "triangle mesh contours",
                    "figgy triangle mesh contour pipeline",
                ),
            ],
        ),
        (
            crate::gpu_contour::CONTOUR_LABEL_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            if cfg!(feature = "field") {
                &[("contour labels", "figgy contour label pipeline")]
            } else {
                &[]
            },
        ),
    ]
}

/// The module, with its `(stage, pipeline label)` pairs, whose render
/// pipelines a browser renderer of `set` schedules only when a frame first
/// needs the pipeline `label` (#299): the vector, 3D surface and ternary
/// region modules, which a chart without such a series never compiles.
/// `None` for a label of the modules [`browser_render_sources`] schedules
/// at creation, or of none.
#[cfg(target_arch = "wasm32")]
pub(crate) fn browser_on_demand_source(
    set: AssemblySet,
    label: &str,
) -> Option<crate::browser_compile::RenderSource<'static>> {
    browser_on_demand_sources(set)
        .into_iter()
        .find(|(_, stages)| stages.iter().any(|(_, listed)| *listed == label))
}

/// The module whose compute pipelines include `label` and that a browser
/// renderer compiles on demand (#299): the arc prefix scan, the ternary
/// ring-start scan, the contour label anchors and the histogram envelope.
/// A frame's preparation creates them when a series first needs them.
#[cfg(target_arch = "wasm32")]
pub(crate) fn browser_on_demand_compute_source(
    set: AssemblySet,
    label: &str,
) -> Option<crate::browser_compile::RenderSource<'static>> {
    const ANCHORS: [(&str, &str); 4] = [
        (
            "contour label anchors",
            crate::gpu_contour::CONTOUR_ANCHOR_LABELS[0],
        ),
        (
            "contour label anchors",
            crate::gpu_contour::CONTOUR_ANCHOR_LABELS[1],
        ),
        (
            "contour label anchors",
            crate::gpu_contour::CONTOUR_ANCHOR_LABELS[2],
        ),
        (
            "contour label anchors",
            crate::gpu_contour::CONTOUR_ANCHOR_LABELS[3],
        ),
    ];
    let sources: [crate::browser_compile::RenderSource<'static>; 4] = [
        (
            super::line_arc::LINE_ARC_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &[
                ("arc prefix scan", super::line_arc::ARC_SCAN_LABEL),
                ("3D arc prefix scan", super::line_arc::ARC_SCAN_3D_LABEL),
            ],
        ),
        (
            super::ternary_region::TERNARY_REGION_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &[(
                "ternary ring-start scan",
                super::ternary_region::RING_SCAN_LABEL,
            )],
        ),
        (
            crate::gpu_contour::CONTOUR_ANCHOR_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            if cfg!(feature = "field") {
                &ANCHORS
            } else {
                &[]
            },
        ),
        (
            super::BAR_SHADER_BY_SET.of(set).source().into(),
            if cfg!(feature = "bar") {
                &[(
                    "histogram pixel envelope",
                    super::bar_envelope::ENVELOPE_SCAN_LABEL,
                )]
            } else {
                &[]
            },
        ),
    ];
    sources
        .into_iter()
        .find(|(_, stages)| stages.iter().any(|(_, listed)| *listed == label))
}

/// Every module whose render pipelines a browser renderer compiles in the
/// background (#299): the ones [`browser_render_sources`] schedules at
/// creation, then the ones compiled on demand. An export schedules from
/// these the pipelines it draws with, for its own target.
#[cfg(target_arch = "wasm32")]
pub(crate) fn browser_every_render_source(
    set: AssemblySet,
) -> [crate::browser_compile::RenderSource<'static>; 20] {
    let [a, b, c, d, e, f, g] = browser_render_sources(set);
    let [h, i, j, k, l, m, n, o, p, q, r, s, t] = browser_on_demand_sources(set);
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t]
}

/// The modules compiled on demand (#299): vector, 3D surface, ternary
/// region, molecule (#560), cartoon (#562) and the 3D lighting pass
/// (#564), whose two assemblies (a single-sample and a multisampled
/// target's) carry different labels, so a target schedules only its own,
/// the polygon module (#650) and the fish module (#674).
#[cfg(target_arch = "wasm32")]
fn browser_on_demand_sources(
    set: AssemblySet,
) -> [crate::browser_compile::RenderSource<'static>; 13] {
    use super::cartoon::CartoonPass;
    use super::molecule::MoleculePass;
    const CARTOON: [(&str, &str); 2] = [
        ("cartoon", "figgy cartoon pipeline"),
        ("picked cartoon", "figgy cartoon picked pipeline"),
    ];
    const MOLECULE: [(&str, &str); 2] = [
        ("molecule", "figgy molecule pipeline"),
        ("picked molecule", "figgy molecule picked pipeline"),
    ];
    const SURFACE: [(&str, &str); 5] = [
        ("3D surface", "figgy surface pipeline"),
        ("selected 3D surface", "figgy surface selection pipeline"),
        ("3D surface pick", "figgy surface pick pipeline"),
        ("3D floor contour", "figgy floor contour pipeline"),
        ("3D floor contour pick", "figgy floor contour pick pipeline"),
    ];
    const TRI_SURFACE: [(&str, &str); 3] = [
        ("3D triangle surface", "figgy triangle surface pipeline"),
        (
            "selected 3D triangle surface",
            "figgy triangle surface selection pipeline",
        ),
        (
            "3D triangle surface pick",
            "figgy triangle surface pick pipeline",
        ),
    ];
    let sources: [crate::browser_compile::RenderSource<'static>; 6] = [
        (
            super::vector::VECTOR_POINTS_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &[("vector points", "figgy vector points pipeline")],
        ),
        (
            super::vector::VECTOR_GRID_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &[("vector grid", "figgy vector grid pipeline")],
        ),
        (
            super::vector::VECTOR_PATH_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &[("vector path", "figgy vector path pipeline")],
        ),
        (
            super::vector::VECTOR_POINTS_3D_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &[
                ("3D vector", "figgy vector 3D pipeline"),
                ("3D vector pick", "figgy vector 3D pick pipeline"),
            ],
        ),
        (
            super::surface_mesh::SURFACE_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &SURFACE,
        ),
        (
            super::surface_mesh::TRI_SURFACE_SHADER_BY_SET
                .of(set)
                .source()
                .into(),
            &TRI_SURFACE,
        ),
    ];
    let region: crate::browser_compile::RenderSource<'static> = (
        super::ternary_region::TERNARY_REGION_SHADER_BY_SET
            .of(set)
            .source()
            .into(),
        &[
            (
                "ternary region stencil",
                "figgy ternary region stencil pipeline",
            ),
            (
                "ternary region cover",
                "figgy ternary region cover pipeline",
            ),
        ],
    );
    let [a, b, c, d, e, f] = sources;
    let molecule: crate::browser_compile::RenderSource<'static> =
        (MoleculePass::Draw.source(set).into(), &MOLECULE);
    let cartoon: crate::browser_compile::RenderSource<'static> =
        (CartoonPass::Draw.source(set).into(), &CARTOON);
    use super::lighting::{
        LIGHTING_MSAA_PIPELINE_LABEL, LIGHTING_PIPELINE_LABEL, LIGHTING_SHADER_MULTI,
        LIGHTING_SHADER_SINGLE,
    };
    const LIGHTING: [(&str, &str); 1] = [("3D lighting", LIGHTING_PIPELINE_LABEL)];
    const LIGHTING_MSAA: [(&str, &str); 1] = [("3D lighting", LIGHTING_MSAA_PIPELINE_LABEL)];
    let lighting: crate::browser_compile::RenderSource<'static> =
        (LIGHTING_SHADER_SINGLE.source().into(), &LIGHTING);
    let lighting_msaa: crate::browser_compile::RenderSource<'static> =
        (LIGHTING_SHADER_MULTI.source().into(), &LIGHTING_MSAA);
    use super::polygon::PolygonPass;
    const POLYGON: [(&str, &str); 4] = [
        ("polygon", PolygonPass::Fill.label()),
        ("selected polygon", PolygonPass::Selection.label()),
        ("indexed polygon", PolygonPass::Fill.variant_label(true)),
        (
            "selected indexed polygon",
            PolygonPass::Selection.variant_label(true),
        ),
    ];
    let polygon: crate::browser_compile::RenderSource<'static> = (
        super::polygon::POLYGON_SHADER_BY_SET
            .of(set)
            .source()
            .into(),
        if cfg!(feature = "polygon") {
            &POLYGON
        } else {
            &[]
        },
    );
    // The fish module (#674), with the `hierarchy` feature.
    const FISH: [(&str, &str); 2] = [
        ("fish", PolygonPass::FishFill.label()),
        ("selected fish", PolygonPass::FishSelection.label()),
    ];
    #[cfg(feature = "hierarchy")]
    let fish_source: String = super::polygon::FISH_SHADER_BY_SET.of(set).source();
    #[cfg(not(feature = "hierarchy"))]
    let fish_source = String::new();
    let fish: crate::browser_compile::RenderSource<'static> = (
        fish_source.into(),
        if cfg!(feature = "hierarchy") {
            &FISH
        } else {
            &[]
        },
    );
    [
        a,
        b,
        c,
        d,
        e,
        f,
        region,
        molecule,
        cartoon,
        lighting,
        lighting_msaa,
        polygon,
        fish,
    ]
}

/// Compile the render pipelines `feature` includes (all for `None`) through
/// the browser's asynchronous compiler. A renderer with a background queue
/// for this target (`queue`) waits for its compiles, issuing them ahead of
/// the rest, so nothing is compiled twice and no more than the queue's limit
/// is in flight (#299); any other issues them itself.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn prewarm_browser_render_feature(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
    feature: Option<crate::PreparationFeature>,
    set: AssemblySet,
    queue: Option<&crate::browser_compile::CompileQueue>,
    observer: &mut dyn FnMut(crate::InitEvent),
) -> Result<(), String> {
    if let Some(queue) = queue.filter(|queue| queue.serves(target_format, sample_count)) {
        return queue
            .wait_for(
                set,
                |label| feature.is_none_or(|feature| feature.includes_label(label)),
                observer,
            )
            .await;
    }
    let data = browser_render_sources(set);
    let fullscreen: crate::browser_compile::RenderSource<'static> = (
        include_str!("fullscreen_textured.wgsl").into(),
        &[("fullscreen textured", "figgy fullscreen textured pipeline")],
    );
    let [a, b, c, d, e, f, g] = data;
    let groups: [crate::browser_compile::RenderSource<'_>; 8] = [fullscreen, a, b, c, d, e, f, g];
    crate::browser_compile::render(
        device,
        &groups,
        target_format,
        sample_count,
        feature,
        observer,
    )
    .await
}

/// [`create_fullscreen_textured_pipeline_with_sample_count`] for a
/// single-sample target, with its own module: test support.
#[cfg(test)]
pub fn create_fullscreen_textured_pipeline(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    bind_group_layout: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = ShaderModules::fullscreen(device);
    create_fullscreen_textured_pipeline_with_sample_count(
        device,
        cache,
        &shader,
        bind_group_layout,
        target_format,
        1,
    )
}

/// Build the fullscreen textured-quad pipeline. The shader emits its own
/// vertices via `vertex_index`, so no vertex buffers are needed.
///
/// Blend is `PREMULTIPLIED_ALPHA_BLENDING` because the CPU raster works with
/// `AlphaType::Premul`; using plain `ALPHA_BLENDING` would multiply by alpha
/// twice and darken AA edges.
pub(crate) fn create_fullscreen_textured_pipeline_with_sample_count(
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shader: &wgpu::ShaderModule,
    bind_group_layout: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let layout = RenderPipelineSpec::layout(
        device,
        "figgy fullscreen textured pipeline layout",
        &[Some(bind_group_layout)],
    );
    RenderPipelineSpec {
        label: "figgy fullscreen textured pipeline",
        layout: &layout,
        shader,
        entries: ("vs_main", "fs_main"),
        buffers: &[],
        topology: wgpu::PrimitiveTopology::TriangleList,
        depth_stencil: None,
        multisample: multisample_state(sample_count),
        target: blended_target(
            target_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        ),
    }
    .create(device, cache)
}

pub fn create_unit_centered_quad_vertex_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    let vertices: [f32; 8] = [
        -1.0, -1.0, // LB
        1.0, -1.0, // RB
        -1.0, 1.0, // LT
        1.0, 1.0, // RT
    ];
    let bytes: &[u8] = unsafe {
        std::slice::from_raw_parts(
            vertices.as_ptr().cast::<u8>(),
            std::mem::size_of_val(&vertices),
        )
    };
    // gpu-alloc: caller
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("figgy unit-centered quad"),
        contents: bytes,
        usage: wgpu::BufferUsages::VERTEX,
    })
}

pub struct AxisLayer<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub bind_group: &'a wgpu::BindGroup,
}
