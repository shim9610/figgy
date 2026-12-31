//! Which series draw which 3D and ternary pipelines, and those pipelines' kinds and builders.

use super::*;

/// Whether a series draws a surface on a 3D chart: a heatmap kind.
pub(in crate::renderer) fn draws_surface(rt: &crate::data_config::DataRenderType) -> bool {
    cfg!(feature = "field")
        && matches!(
            rt,
            crate::data_config::DataRenderType::Field(crate::data_config::FieldSeries {
                fill: Some(_),
                ..
            })
        )
}

/// Whether a series draws contours on a 3D chart's floor.
pub(in crate::renderer) fn draws_floor(rt: &crate::data_config::DataRenderType) -> bool {
    cfg!(feature = "field")
        && matches!(
            rt,
            crate::data_config::DataRenderType::Field(crate::data_config::FieldSeries {
                contour: Some(_),
                ..
            })
        )
}

/// Whether a series draws as a mesh surface on a 3D chart (#210): a
/// triangle mesh with a fill.
pub(in crate::renderer) fn draws_mesh_surface(rt: &crate::data_config::DataRenderType) -> bool {
    matches!(
        rt,
        crate::data_config::DataRenderType::TriMesh(crate::TriMeshSeries { fill: Some(_), .. })
    )
}

/// Whether a series draws contours on a 3D chart's floor through the mesh
/// floor entries (#210): a triangle mesh with contours.
pub(in crate::renderer) fn draws_mesh_floor(rt: &crate::data_config::DataRenderType) -> bool {
    matches!(
        rt,
        crate::data_config::DataRenderType::TriMesh(crate::TriMeshSeries {
            contour: Some(_),
            ..
        })
    )
}

/// The ternary pipelines (`TargetPipelines::ternary`).
pub(in crate::renderer) const TERNARY_PIPELINES: usize = 9;

/// One of a ternary chart's pipelines (`TargetPipelines::ternary`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::renderer) enum TernaryPipeline {
    Line = 0,
    Scatter = 1,
    ScatterMapped = 2,
    Ring = 3,
    RingMapped = 4,
    /// The stroke's coverage pass of a ternary line drawn as one shape
    /// (#1028): `vs_ternary` into the coverage target.
    LineCoverage = 5,
    /// The same into the coverage target's other channels (#1028): four
    /// lines share a coverage pass, one channel each.
    LineCoverageG = 6,
    LineCoverageB = 7,
    LineCoverageA = 8,
}

// `TargetPipelines::ternary` is indexed by `kind as usize`: the last
// discriminant is the last slot (#152).
const _: () = assert!(TernaryPipeline::LineCoverageA as usize + 1 == TERNARY_PIPELINES);

impl TernaryPipeline {
    pub(in crate::renderer) const ALL: [Self; TERNARY_PIPELINES] = [
        Self::Line,
        Self::Scatter,
        Self::ScatterMapped,
        Self::Ring,
        Self::RingMapped,
        Self::LineCoverage,
        Self::LineCoverageG,
        Self::LineCoverageB,
        Self::LineCoverageA,
    ];

    pub(super) fn stage(self) -> &'static str {
        match self {
            Self::LineCoverage
            | Self::LineCoverageG
            | Self::LineCoverageB
            | Self::LineCoverageA => "ternary line coverage",
            Self::Line => "ternary line",
            Self::Scatter => "ternary scatter",
            Self::ScatterMapped => "mapped ternary scatter",
            Self::Ring => "ternary picked point ring",
            Self::RingMapped => "mapped ternary picked point ring",
        }
    }

    /// The label of the pipeline [`create_ternary_pipeline`] builds, which
    /// the browser's background compile is keyed by (#299).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Line => "figgy line ternary pipeline",
            Self::Scatter => "figgy scatter ternary pipeline",
            Self::ScatterMapped => "figgy scatter ternary mapped pipeline",
            Self::Ring => "figgy picked point ternary ring pipeline",
            Self::RingMapped => "figgy picked point ternary mapped ring pipeline",
            Self::LineCoverage => "figgy line ternary coverage pipeline",
            Self::LineCoverageG => "figgy line ternary coverage g pipeline",
            Self::LineCoverageB => "figgy line ternary coverage b pipeline",
            Self::LineCoverageA => "figgy line ternary coverage a pipeline",
        }
    }
}

/// The ternary pipeline `kind` over the layouts `[transform, style, style
/// map, value map]` (the plain ones read the first two).
pub(super) fn create_ternary_pipeline(
    kind: TernaryPipeline,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shaders: &mut data_render::ShaderModules,
    [transform_bgl, style_bgl, style_map_bgl, value_map_bgl]: [&wgpu::BindGroupLayout; 4],
    surface_format: wgpu::TextureFormat,
    sample_count: u32,
    lanes: data_render::SlotLanes,
) -> wgpu::RenderPipeline {
    let label = kind.label();
    match kind {
        TernaryPipeline::Line => data_render::create_line_pipeline(
            device,
            cache,
            shaders.line(),
            &[Some(transform_bgl), Some(style_bgl)],
            data_render::LINE_MAPPED_SLOTS,
            surface_format,
            sample_count,
            ("vs_ternary", "fs_main", label),
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::PrimitiveTopology::TriangleStrip,
            None,
            lanes,
        ),
        TernaryPipeline::LineCoverage
        | TernaryPipeline::LineCoverageG
        | TernaryPipeline::LineCoverageB
        | TernaryPipeline::LineCoverageA => data_render::create_line_pipeline(
            device,
            cache,
            shaders.line(),
            &[Some(transform_bgl), Some(style_bgl)],
            data_render::LINE_MAPPED_SLOTS,
            data_render::LINE_COVERAGE_FORMAT,
            sample_count,
            (
                "vs_ternary",
                match kind {
                    TernaryPipeline::LineCoverageG => "fs_coverage_g",
                    TernaryPipeline::LineCoverageB => "fs_coverage_b",
                    TernaryPipeline::LineCoverageA => "fs_coverage_a",
                    _ => "fs_coverage_r",
                },
                label,
            ),
            data_render::LINE_COVERAGE_BLEND,
            wgpu::PrimitiveTopology::TriangleStrip,
            None,
            lanes,
        ),
        TernaryPipeline::Scatter | TernaryPipeline::Ring => {
            let (vs, fs) = if kind == TernaryPipeline::Scatter {
                ("vs_ternary", "fs_main")
            } else {
                ("vs_pick_ring_ternary", "fs_pick_ring")
            };
            data_render::create_scatter_pipeline(
                device,
                cache,
                shaders.scatter(),
                [transform_bgl, style_bgl],
                surface_format,
                sample_count,
                (vs, fs, label),
                None,
                true,
                None,
                lanes,
            )
        }
        TernaryPipeline::ScatterMapped | TernaryPipeline::RingMapped => {
            let (vs, fs) = if kind == TernaryPipeline::ScatterMapped {
                ("vs_ternary_mapped", "fs_mapped")
            } else {
                ("vs_pick_ring_ternary_mapped", "fs_pick_ring")
            };
            data_render::create_scatter_mapped_pipeline(
                device,
                cache,
                shaders.scatter(),
                [transform_bgl, style_bgl, style_map_bgl, value_map_bgl],
                surface_format,
                sample_count,
                (vs, fs, label),
                true,
                None,
                lanes,
            )
        }
    }
}

/// The genomic pipelines (`TargetPipelines::genomic`, #645): each kind
/// plain and, for a chart with a compressed axis (#670), compressed.
pub(in crate::renderer) const GENOMIC_PIPELINES: usize = 24;

/// The plain genomic kinds; the compressed ones follow in the same order.
const GENOMIC_BASE_KINDS: usize = GENOMIC_PIPELINES / 2;

/// One of the pipelines of a series on a genomic axis
/// (`TargetPipelines::genomic`, #645): the markers and the picked ring,
/// plain and mapped, the stroke and area fill on a genomic x or y, each
/// the plain pipeline with the segment columns' vertex slots and the start
/// table beside the transform in group 0, and range bars and their picked
/// bar on a genomic value axis (the segment column's lane base in their
/// params). The `Compressed` kinds are the same pipelines with
/// `GENOMIC_COMPRESSED` on (#670), created only for a chart with a
/// compressed axis: the code that places through kept records slowed every
/// genomic draw on lavapipe by about a tenth when compiled in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::renderer) enum GenomicPipeline {
    Scatter = 0,
    ScatterMapped = 1,
    Ring = 2,
    RingMapped = 3,
    LineX = 4,
    LineY = 5,
    AreaX = 6,
    AreaY = 7,
    RangeBar = 8,
    RangeBarSelection = 9,
    /// Range bars on a polar chart's genomic value axis (#666).
    RangeBarPolar = 10,
    RangeBarPolarSelection = 11,
    ScatterCompressed = 12,
    ScatterMappedCompressed = 13,
    RingCompressed = 14,
    RingMappedCompressed = 15,
    LineXCompressed = 16,
    LineYCompressed = 17,
    AreaXCompressed = 18,
    AreaYCompressed = 19,
    RangeBarCompressed = 20,
    RangeBarSelectionCompressed = 21,
    RangeBarPolarCompressed = 22,
    RangeBarPolarSelectionCompressed = 23,
}

// `TargetPipelines::genomic` is indexed by `kind as usize`: the last
// discriminant is the last slot (#152).
const _: () =
    assert!(GenomicPipeline::RangeBarPolarSelectionCompressed as usize + 1 == GENOMIC_PIPELINES);

impl GenomicPipeline {
    pub(in crate::renderer) const ALL: [Self; GENOMIC_PIPELINES] = [
        Self::Scatter,
        Self::ScatterMapped,
        Self::Ring,
        Self::RingMapped,
        Self::LineX,
        Self::LineY,
        Self::AreaX,
        Self::AreaY,
        Self::RangeBar,
        Self::RangeBarSelection,
        Self::RangeBarPolar,
        Self::RangeBarPolarSelection,
        Self::ScatterCompressed,
        Self::ScatterMappedCompressed,
        Self::RingCompressed,
        Self::RingMappedCompressed,
        Self::LineXCompressed,
        Self::LineYCompressed,
        Self::AreaXCompressed,
        Self::AreaYCompressed,
        Self::RangeBarCompressed,
        Self::RangeBarSelectionCompressed,
        Self::RangeBarPolarCompressed,
        Self::RangeBarPolarSelectionCompressed,
    ];

    /// The plain kind this one is, or is the compressed form of.
    pub(in crate::renderer) fn base(self) -> Self {
        Self::ALL[self as usize % GENOMIC_BASE_KINDS]
    }

    /// Whether the kind places through a compressed axis (#670).
    #[cfg_attr(not(feature = "genomic"), allow(dead_code))]
    pub(in crate::renderer) fn compressed(self) -> bool {
        self as usize >= GENOMIC_BASE_KINDS
    }

    /// This kind for a chart whose axis compresses or not
    /// (`genomic_compressed`, #670).
    pub(in crate::renderer) fn on(self, compressed: bool) -> Self {
        Self::ALL[self.base() as usize + if compressed { GENOMIC_BASE_KINDS } else { 0 }]
    }

    #[cfg_attr(not(feature = "genomic"), allow(dead_code))]
    pub(super) fn stage(self) -> &'static str {
        match self {
            Self::Scatter => "genomic scatter",
            Self::ScatterMapped => "mapped genomic scatter",
            Self::Ring => "genomic picked point ring",
            Self::RingMapped => "mapped genomic picked point ring",
            Self::LineX => "genomic x line",
            Self::LineY => "genomic y line",
            Self::AreaX => "genomic x line area fill",
            Self::AreaY => "genomic y line area fill",
            Self::RangeBar => "genomic range bars",
            Self::RangeBarSelection => "selected genomic range bar",
            Self::RangeBarPolar => "genomic polar range bars",
            Self::RangeBarPolarSelection => "selected genomic polar range bar",
            Self::ScatterCompressed => "compressed genomic scatter",
            Self::ScatterMappedCompressed => "compressed mapped genomic scatter",
            Self::RingCompressed => "compressed genomic picked point ring",
            Self::RingMappedCompressed => "compressed mapped genomic picked point ring",
            Self::LineXCompressed => "compressed genomic x line",
            Self::LineYCompressed => "compressed genomic y line",
            Self::AreaXCompressed => "compressed genomic x line area fill",
            Self::AreaYCompressed => "compressed genomic y line area fill",
            Self::RangeBarCompressed => "compressed genomic range bars",
            Self::RangeBarSelectionCompressed => "compressed selected genomic range bar",
            Self::RangeBarPolarCompressed => "compressed genomic polar range bars",
            Self::RangeBarPolarSelectionCompressed => "compressed selected genomic polar range bar",
        }
    }

    /// The label of the pipeline [`create_genomic_pipeline`] builds, which
    /// the browser's background compile is keyed by (#299).
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Scatter => "figgy scatter genomic pipeline",
            Self::ScatterMapped => "figgy scatter genomic mapped pipeline",
            Self::Ring => "figgy picked point genomic ring pipeline",
            Self::RingMapped => "figgy picked point genomic mapped ring pipeline",
            Self::LineX => "figgy line genomic x pipeline",
            Self::LineY => "figgy line genomic y pipeline",
            Self::AreaX => "figgy line area genomic x pipeline",
            Self::AreaY => "figgy line area genomic y pipeline",
            Self::RangeBar => "figgy range bar genomic pipeline",
            Self::RangeBarSelection => "figgy selected range bar genomic pipeline",
            Self::RangeBarPolar => "figgy polar range bar genomic pipeline",
            Self::RangeBarPolarSelection => "figgy selected polar range bar genomic pipeline",
            Self::ScatterCompressed => "figgy scatter compressed genomic pipeline",
            Self::ScatterMappedCompressed => "figgy scatter compressed genomic mapped pipeline",
            Self::RingCompressed => "figgy picked point compressed genomic ring pipeline",
            Self::RingMappedCompressed => {
                "figgy picked point compressed genomic mapped ring pipeline"
            }
            Self::LineXCompressed => "figgy line compressed genomic x pipeline",
            Self::LineYCompressed => "figgy line compressed genomic y pipeline",
            Self::AreaXCompressed => "figgy line area compressed genomic x pipeline",
            Self::AreaYCompressed => "figgy line area compressed genomic y pipeline",
            Self::RangeBarCompressed => "figgy range bar compressed genomic pipeline",
            Self::RangeBarSelectionCompressed => {
                "figgy selected range bar compressed genomic pipeline"
            }
            Self::RangeBarPolarCompressed => "figgy polar range bar compressed genomic pipeline",
            Self::RangeBarPolarSelectionCompressed => {
                "figgy selected polar range bar compressed genomic pipeline"
            }
        }
    }

    /// Whether the kind reads the mapped layouts and slots.
    #[cfg_attr(not(feature = "genomic"), allow(dead_code))]
    pub(in crate::renderer) fn mapped(self) -> bool {
        matches!(self.base(), Self::ScatterMapped | Self::RingMapped)
    }
}

/// The ribbon pipelines (`TargetPipelines::ribbon`, #649).
pub(in crate::renderer) const RIBBON_PIPELINES: usize = 8;

/// One of a ribbon series' pipelines (`TargetPipelines::ribbon`, #649):
/// its links and the picked link's highlight, from the ribbon module, and
/// the same two from the genomic ribbon module for a series whose
/// intervals run along a genomic axis (the start table beside the
/// transform in group 0), with `GENOMIC_COMPRESSED` on for a chart with a
/// compressed axis (#670). Each binds the category bar data layout as group
/// 3 and has no vertex buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::renderer) enum RibbonPipeline {
    Draw = 0,
    Selection = 1,
    GenomicDraw = 2,
    GenomicSelection = 3,
    /// A flow series' links or nodes (#678), from the flow ribbon module.
    FlowDraw = 4,
    FlowSelection = 5,
    /// The genomic kinds on a compressed axis (#670).
    GenomicCompressedDraw = 6,
    GenomicCompressedSelection = 7,
}

// `TargetPipelines::ribbon` is indexed by `kind as usize` (#152).
const _: () = assert!(RibbonPipeline::GenomicCompressedSelection as usize + 1 == RIBBON_PIPELINES);

impl RibbonPipeline {
    pub(in crate::renderer) const ALL: [Self; RIBBON_PIPELINES] = [
        Self::Draw,
        Self::Selection,
        Self::GenomicDraw,
        Self::GenomicSelection,
        Self::FlowDraw,
        Self::FlowSelection,
        Self::GenomicCompressedDraw,
        Self::GenomicCompressedSelection,
    ];

    /// The draw or highlight of `series` in a chart whose genomic axis
    /// compresses or not (#670): the flow kinds for a flow series (#678),
    /// the genomic kinds along a genomic axis, the plain ones else.
    #[cfg_attr(not(feature = "ribbon"), allow(dead_code))]
    pub(in crate::renderer) fn for_series(
        selection: bool,
        series: &crate::data_config::SeriesConfig,
        compressed: bool,
    ) -> Self {
        if super::precise_variants::ribbon_is_flow(series) {
            return if selection {
                Self::FlowSelection
            } else {
                Self::FlowDraw
            };
        }
        match Self::of(
            selection,
            super::precise_variants::ribbon_on_genomic_axis(series),
        ) {
            Self::GenomicDraw if compressed => Self::GenomicCompressedDraw,
            Self::GenomicSelection if compressed => Self::GenomicCompressedSelection,
            kind => kind,
        }
    }

    /// The draw or highlight of a series on a genomic axis or not.
    #[cfg_attr(not(feature = "ribbon"), allow(dead_code))]
    pub(in crate::renderer) fn of(selection: bool, genomic: bool) -> Self {
        match (selection, genomic) {
            (false, false) => Self::Draw,
            (true, false) => Self::Selection,
            (false, true) => Self::GenomicDraw,
            (true, true) => Self::GenomicSelection,
        }
    }

    /// The label of the pipeline [`create_ribbon_pipeline`] builds, which
    /// the browser's background compile is keyed by (#299).
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Draw => "figgy ribbon pipeline",
            Self::Selection => "figgy selected ribbon pipeline",
            Self::GenomicDraw => "figgy ribbon genomic pipeline",
            Self::GenomicSelection => "figgy selected ribbon genomic pipeline",
            Self::FlowDraw => "figgy ribbon flow pipeline",
            Self::FlowSelection => "figgy selected ribbon flow pipeline",
            Self::GenomicCompressedDraw => "figgy ribbon compressed genomic pipeline",
            Self::GenomicCompressedSelection => "figgy selected ribbon compressed genomic pipeline",
        }
    }

    #[cfg(feature = "ribbon")]
    fn genomic(self) -> bool {
        matches!(
            self,
            Self::GenomicDraw
                | Self::GenomicSelection
                | Self::GenomicCompressedDraw
                | Self::GenomicCompressedSelection
        )
    }
}

/// The ribbon pipeline `kind` over `[transform, style, style map, category
/// bar data]`, group 0 widened with the start table for a genomic kind.
#[cfg(feature = "ribbon")]
pub(super) fn create_ribbon_pipeline(
    kind: RibbonPipeline,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shaders: &mut data_render::ShaderModules,
    [
        transform_bgl,
        style_bgl,
        style_map_bgl,
        category_bar_data_bgl,
    ]: [&wgpu::BindGroupLayout; 4],
    surface_format: wgpu::TextureFormat,
    sample_count: u32,
) -> Option<wgpu::RenderPipeline> {
    let entries = match kind {
        RibbonPipeline::Draw
        | RibbonPipeline::GenomicDraw
        | RibbonPipeline::FlowDraw
        | RibbonPipeline::GenomicCompressedDraw => ("vs_ribbon", "fs_ribbon"),
        RibbonPipeline::Selection
        | RibbonPipeline::GenomicSelection
        | RibbonPipeline::FlowSelection
        | RibbonPipeline::GenomicCompressedSelection => {
            ("vs_ribbon_selection", "fs_ribbon_selection")
        }
    };
    if kind.genomic() {
        #[cfg(feature = "genomic")]
        {
            // The layout the panels' genomic bind groups were made with
            // (see `create_genomic_pipeline`).
            let genomic_bgl = data_render::create_genomic_transform_bind_group_layout(device);
            let compressed = matches!(
                kind,
                RibbonPipeline::GenomicCompressedDraw | RibbonPipeline::GenomicCompressedSelection
            );
            return Some(data_render::create_category_axis_pipeline_with(
                device,
                cache,
                shaders.ribbon_genomic(),
                [
                    &genomic_bgl,
                    style_bgl,
                    style_map_bgl,
                    category_bar_data_bgl,
                ],
                surface_format,
                sample_count,
                (entries.0, entries.1, kind.label()),
                if compressed {
                    data_render::GENOMIC_COMPRESSED_CONSTANTS
                } else {
                    &[]
                },
            ));
        }
        #[cfg(not(feature = "genomic"))]
        return None;
    }
    let module = if matches!(
        kind,
        RibbonPipeline::FlowDraw | RibbonPipeline::FlowSelection
    ) {
        shaders.ribbon_flow()
    } else {
        shaders.ribbon()
    };
    Some(data_render::create_category_axis_pipeline(
        device,
        cache,
        module,
        [
            transform_bgl,
            style_bgl,
            style_map_bgl,
            category_bar_data_bgl,
        ],
        surface_format,
        sample_count,
        (entries.0, entries.1, kind.label()),
    ))
}

/// The genomic pipeline `kind` over the layouts `[transform, style, style
/// map, value map, category bar data]` (the plain markers read the first
/// two, the range bars all but the value map), group 0 widened with the
/// start table.
#[cfg(feature = "genomic")]
#[allow(clippy::too_many_arguments)]
pub(super) fn create_genomic_pipeline(
    kind: GenomicPipeline,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shaders: &mut data_render::ShaderModules,
    [
        _,
        style_bgl,
        style_map_bgl,
        value_map_bgl,
        category_bar_data_bgl,
    ]: [&wgpu::BindGroupLayout; 5],
    surface_format: wgpu::TextureFormat,
    sample_count: u32,
    lanes: data_render::SlotLanes,
) -> wgpu::RenderPipeline {
    // Group 0 is the transform with the start table. wgpu keeps one layout
    // per set of entries (and WebGPU compares layouts by their entries), so
    // this layout is the one the panels' genomic bind groups were made with.
    let transform_bgl = data_render::create_genomic_transform_bind_group_layout(device);
    let bgls = [&transform_bgl, style_bgl, style_map_bgl, value_map_bgl];
    let label = kind.label();
    // A compressed axis' kind is its plain kind with the override on.
    let constants: &[(&str, f64)] = if kind.compressed() {
        data_render::GENOMIC_COMPRESSED_CONSTANTS
    } else {
        &[]
    };
    let kind = kind.base();
    let line = |vs: &'static str| (vs, "fs_line_genomic", label);
    let area = |vs: &'static str| (vs, "fs_area_genomic", label);
    let (vs, fs) = match kind {
        GenomicPipeline::Scatter | GenomicPipeline::ScatterCompressed => {
            ("vs_genomic", "fs_genomic")
        }
        GenomicPipeline::ScatterMapped | GenomicPipeline::ScatterMappedCompressed => {
            ("vs_genomic_mapped", "fs_genomic_mapped")
        }
        GenomicPipeline::Ring | GenomicPipeline::RingCompressed => {
            ("vs_pick_ring_genomic", "fs_pick_ring_genomic")
        }
        GenomicPipeline::RingMapped | GenomicPipeline::RingMappedCompressed => {
            ("vs_pick_ring_genomic_mapped", "fs_pick_ring_genomic")
        }
        GenomicPipeline::LineX
        | GenomicPipeline::LineY
        | GenomicPipeline::LineXCompressed
        | GenomicPipeline::LineYCompressed => {
            let vs = if kind == GenomicPipeline::LineX {
                "vs_line_genomic_x"
            } else {
                "vs_line_genomic_y"
            };
            // The precise stroke's slots with the segment column at 6/7,
            // as the ternary stroke reads its third component there.
            return data_render::create_line_pipeline_with(
                device,
                cache,
                shaders.line_genomic(),
                &[Some(&transform_bgl), Some(style_bgl)],
                data_render::LINE_MAPPED_SLOTS,
                surface_format,
                sample_count,
                line(vs),
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                lanes,
                constants,
            );
        }
        GenomicPipeline::RangeBar
        | GenomicPipeline::RangeBarSelection
        | GenomicPipeline::RangeBarPolar
        | GenomicPipeline::RangeBarPolarSelection
        | GenomicPipeline::RangeBarCompressed
        | GenomicPipeline::RangeBarSelectionCompressed
        | GenomicPipeline::RangeBarPolarCompressed
        | GenomicPipeline::RangeBarPolarSelectionCompressed => {
            let entries = match kind {
                GenomicPipeline::RangeBar => ("vs_range_bars", "fs_range_bars"),
                GenomicPipeline::RangeBarSelection => {
                    ("vs_range_bar_selection", "fs_range_bar_selection")
                }
                GenomicPipeline::RangeBarPolar => ("vs_range_bars_polar", "fs_range_bars_polar"),
                _ => (
                    "vs_range_bar_selection_polar",
                    "fs_range_bar_selection_polar",
                ),
            };
            // No vertex buffers: the plain range bar pipeline's layouts with
            // the genomic group 0. The polar kinds are in the genomic polar
            // module (#666).
            let module = if matches!(
                kind,
                GenomicPipeline::RangeBarPolar | GenomicPipeline::RangeBarPolarSelection
            ) {
                shaders.range_bar_polar_genomic()
            } else {
                shaders.range_bar_genomic()
            };
            return data_render::create_category_axis_pipeline_with(
                device,
                cache,
                module,
                [
                    &transform_bgl,
                    style_bgl,
                    style_map_bgl,
                    category_bar_data_bgl,
                ],
                surface_format,
                sample_count,
                (entries.0, entries.1, label),
                constants,
            );
        }
        GenomicPipeline::AreaX
        | GenomicPipeline::AreaY
        | GenomicPipeline::AreaXCompressed
        | GenomicPipeline::AreaYCompressed => {
            let vs = if kind == GenomicPipeline::AreaX {
                "vs_area_genomic_x"
            } else {
                "vs_area_genomic_y"
            };
            return data_render::create_line_area_genomic_pipeline(
                device,
                cache,
                shaders.line_genomic(),
                [&transform_bgl, style_bgl],
                surface_format,
                sample_count,
                area(vs),
                lanes,
                constants,
            );
        }
    };
    let groups = if kind.mapped() { 4 } else { 2 };
    data_render::create_scatter_genomic_pipeline(
        device,
        cache,
        shaders.scatter_genomic(),
        &bgls[..groups],
        kind.mapped(),
        surface_format,
        sample_count,
        (vs, fs, label),
        lanes,
        constants,
    )
}

/// The highlight ring pipelines (`TargetPipelines::highlight`, #651).
pub(in crate::renderer) const HIGHLIGHT_PIPELINES: usize = 28;

/// One highlight ring pipeline (#651): the rings of the rows a series
/// highlights (`SeriesConfig::highlight_rows`), one instance per row, each
/// reading its row's columns from the pool (`highlight_rows.wgsl`). One
/// kind per picked ring entry: plain, mapped, ternary, 3D and genomic; and
/// a histogram's bin outlines, plain and mapped (their picked entries read
/// edges and values as vertex slots, which step by instance and cannot
/// jump to a row); and a monotonic line's highlighted samples, each over
/// its pixel column's envelope span. Created by the first frame that draws
/// a highlight; never prewarmed. The set also holds the monotonic stroke
/// (#999), which reads the envelope through the same layout, created by
/// the first frame that draws a monotonic line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::renderer) enum HighlightPipeline {
    Ring = 0,
    RingMapped = 1,
    Ternary = 2,
    TernaryMapped = 3,
    View3d = 4,
    View3dMapped = 5,
    Genomic = 6,
    GenomicMapped = 7,
    Bar = 8,
    BarMapped = 9,
    Monotonic = 10,
    /// A monotonic line's stroke, one quad per pixel column (#999,
    /// `monotonic_stroke_entry.wgsl`): it reads the envelope from the pool
    /// through the highlight layout, as `Monotonic` does.
    MonotonicStroke = 11,
    /// The markers of a row set's rows in the series' own style (#1040,
    /// `vs_rows_marker*`): a dimmed series' highlighted rows at full
    /// opacity, one kind per marker entry, as the rings.
    Marker = 12,
    MarkerMapped = 13,
    MarkerTernary = 14,
    MarkerTernaryMapped = 15,
    Marker3d = 16,
    Marker3dMapped = 17,
    MarkerGenomic = 18,
    MarkerGenomicMapped = 19,
    /// A draw order's markers (#1040, `SeriesConfig::draw_order`): the
    /// series' own markers in the row set's order, faded with its bodies
    /// (`fs_rows_marker*_body`). No 3D kind: a 3D chart refuses a draw
    /// order.
    Order = 20,
    OrderMapped = 21,
    OrderTernary = 22,
    OrderTernaryMapped = 23,
    OrderGenomic = 24,
    OrderGenomicMapped = 25,
    /// A dimmed histogram's highlighted bins (#1040, `vs_bar_highlight_lit*`):
    /// the bins drawn as the body draws them, at full opacity. Apart from
    /// `Bar` so a histogram outline does not compile the body's bar.
    BarLit = 26,
    BarLitMapped = 27,
}

const _: () = assert!(HighlightPipeline::BarLitMapped as usize + 1 == HIGHLIGHT_PIPELINES);

impl HighlightPipeline {
    pub(in crate::renderer) const ALL: [Self; HIGHLIGHT_PIPELINES] = [
        Self::Ring,
        Self::RingMapped,
        Self::Ternary,
        Self::TernaryMapped,
        Self::View3d,
        Self::View3dMapped,
        Self::Genomic,
        Self::GenomicMapped,
        Self::Bar,
        Self::BarMapped,
        Self::Monotonic,
        Self::MonotonicStroke,
        Self::Marker,
        Self::MarkerMapped,
        Self::MarkerTernary,
        Self::MarkerTernaryMapped,
        Self::Marker3d,
        Self::Marker3dMapped,
        Self::MarkerGenomic,
        Self::MarkerGenomicMapped,
        Self::Order,
        Self::OrderMapped,
        Self::OrderTernary,
        Self::OrderTernaryMapped,
        Self::OrderGenomic,
        Self::OrderGenomicMapped,
        Self::BarLit,
        Self::BarLitMapped,
    ];

    /// The kind of a ring that is `mapped`, of a series that is ternary,
    /// 3D or genomic (at most one of them).
    pub(in crate::renderer) fn of(
        mapped: bool,
        ternary: bool,
        view3d: bool,
        genomic: bool,
    ) -> Self {
        match (ternary, view3d, genomic, mapped) {
            (true, _, _, false) => Self::Ternary,
            (true, _, _, true) => Self::TernaryMapped,
            (_, true, _, false) => Self::View3d,
            (_, true, _, true) => Self::View3dMapped,
            (_, _, true, false) => Self::Genomic,
            (_, _, true, true) => Self::GenomicMapped,
            (_, _, _, false) => Self::Ring,
            (_, _, _, true) => Self::RingMapped,
        }
    }

    /// The row-set marker kind (#1040) of the ring kind `ring`: the
    /// series' own marker at full opacity, or with `order` the draw
    /// order's faded body marker. `None` for a ring kind without a marker
    /// (a histogram's, a monotonic line's) and a 3D draw order.
    pub(in crate::renderer) fn marker(ring: Self, order: bool) -> Option<Self> {
        Some(match (ring, order) {
            (Self::Ring, false) => Self::Marker,
            (Self::RingMapped, false) => Self::MarkerMapped,
            (Self::Ternary, false) => Self::MarkerTernary,
            (Self::TernaryMapped, false) => Self::MarkerTernaryMapped,
            (Self::View3d, false) => Self::Marker3d,
            (Self::View3dMapped, false) => Self::Marker3dMapped,
            (Self::Genomic, false) => Self::MarkerGenomic,
            (Self::GenomicMapped, false) => Self::MarkerGenomicMapped,
            (Self::Ring, true) => Self::Order,
            (Self::RingMapped, true) => Self::OrderMapped,
            (Self::Ternary, true) => Self::OrderTernary,
            (Self::TernaryMapped, true) => Self::OrderTernaryMapped,
            (Self::Genomic, true) => Self::OrderGenomic,
            (Self::GenomicMapped, true) => Self::OrderGenomicMapped,
            _ => return None,
        })
    }

    /// The dimmed twin (#1040) of a histogram bin kind: its bins drawn as
    /// the body draws them. Any other kind is its own.
    pub(in crate::renderer) fn lit(self) -> Self {
        match self {
            Self::Bar => Self::BarLit,
            Self::BarMapped => Self::BarLitMapped,
            other => other,
        }
    }

    /// The label of the pipeline [`create_highlight_pipeline`] builds,
    /// which the browser's background compile is keyed by (#299).
    pub(in crate::renderer) fn label(self) -> &'static str {
        match self {
            Self::Ring => "figgy highlighted rows ring pipeline",
            Self::RingMapped => "figgy highlighted rows mapped ring pipeline",
            Self::Ternary => "figgy highlighted rows ternary ring pipeline",
            Self::TernaryMapped => "figgy highlighted rows ternary mapped ring pipeline",
            Self::View3d => "figgy highlighted rows 3D ring pipeline",
            Self::View3dMapped => "figgy highlighted rows 3D mapped ring pipeline",
            Self::Genomic => "figgy highlighted rows genomic ring pipeline",
            Self::GenomicMapped => "figgy highlighted rows genomic mapped ring pipeline",
            Self::Bar => "figgy highlighted rows histogram bin pipeline",
            Self::BarMapped => "figgy highlighted rows mapped histogram bin pipeline",
            Self::Monotonic => "figgy highlighted rows monotonic line pipeline",
            Self::MonotonicStroke => "figgy monotonic stroke pipeline",
            Self::Marker => "figgy highlighted rows marker pipeline",
            Self::MarkerMapped => "figgy highlighted rows mapped marker pipeline",
            Self::MarkerTernary => "figgy highlighted rows ternary marker pipeline",
            Self::MarkerTernaryMapped => "figgy highlighted rows ternary mapped marker pipeline",
            Self::Marker3d => "figgy highlighted rows 3D marker pipeline",
            Self::Marker3dMapped => "figgy highlighted rows 3D mapped marker pipeline",
            Self::MarkerGenomic => "figgy highlighted rows genomic marker pipeline",
            Self::MarkerGenomicMapped => "figgy highlighted rows genomic mapped marker pipeline",
            Self::Order => "figgy draw order marker pipeline",
            Self::OrderMapped => "figgy draw order mapped marker pipeline",
            Self::OrderTernary => "figgy draw order ternary marker pipeline",
            Self::OrderTernaryMapped => "figgy draw order ternary mapped marker pipeline",
            Self::OrderGenomic => "figgy draw order genomic marker pipeline",
            Self::OrderGenomicMapped => "figgy draw order genomic mapped marker pipeline",
            Self::BarLit => "figgy dimmed highlighted rows histogram bin pipeline",
            Self::BarLitMapped => "figgy dimmed highlighted rows mapped histogram bin pipeline",
        }
    }

    fn vertex_entry(self) -> &'static str {
        match self {
            Self::Ring => "vs_highlight_ring",
            Self::RingMapped => "vs_highlight_ring_mapped",
            Self::Ternary => "vs_highlight_ring_ternary",
            Self::TernaryMapped => "vs_highlight_ring_ternary_mapped",
            Self::View3d => "vs_highlight_ring_3d",
            Self::View3dMapped => "vs_highlight_ring_3d_mapped",
            Self::Genomic => "vs_highlight_ring_genomic",
            Self::GenomicMapped => "vs_highlight_ring_genomic_mapped",
            Self::Bar => "vs_bar_highlight",
            Self::BarMapped => "vs_bar_highlight_mapped",
            Self::BarLit => "vs_bar_highlight_lit",
            Self::BarLitMapped => "vs_bar_highlight_lit_mapped",
            Self::Monotonic => "vs_monotonic_highlight",
            Self::MonotonicStroke => "vs_monotonic_stroke",
            Self::Marker | Self::Order => "vs_rows_marker",
            Self::MarkerMapped | Self::OrderMapped => "vs_rows_marker_mapped",
            Self::MarkerTernary | Self::OrderTernary => "vs_rows_marker_ternary",
            Self::MarkerTernaryMapped | Self::OrderTernaryMapped => "vs_rows_marker_ternary_mapped",
            Self::Marker3d => "vs_rows_marker_3d",
            Self::Marker3dMapped => "vs_rows_marker_3d_mapped",
            Self::MarkerGenomic | Self::OrderGenomic => "vs_rows_marker_genomic",
            Self::MarkerGenomicMapped | Self::OrderGenomicMapped => "vs_rows_marker_genomic_mapped",
        }
    }

    fn fragment_entry(self) -> &'static str {
        match self {
            Self::Monotonic => "fs_monotonic_highlight",
            Self::MonotonicStroke => "fs_monotonic_stroke",
            Self::Marker | Self::MarkerTernary => "fs_rows_marker",
            Self::MarkerMapped | Self::MarkerTernaryMapped => "fs_rows_marker_mapped",
            Self::Marker3d => "fs_rows_marker_3d",
            Self::Marker3dMapped => "fs_rows_marker_3d_mapped",
            Self::MarkerGenomic => "fs_rows_marker_genomic",
            Self::MarkerGenomicMapped => "fs_rows_marker_genomic_mapped",
            Self::Order | Self::OrderTernary => "fs_rows_marker_body",
            Self::OrderMapped | Self::OrderTernaryMapped => "fs_rows_marker_mapped_body",
            Self::OrderGenomic => "fs_rows_marker_genomic_body",
            Self::OrderGenomicMapped => "fs_rows_marker_genomic_mapped_body",
            _ => "fs_highlight_ring",
        }
    }
}

/// The highlight pipeline `kind` (#651) over the layouts `[transform, style
/// map, value map, camera, camera with value map]`; group 1 is the
/// highlight layout in every kind. `None` for a genomic kind without the
/// `genomic` feature, which draws no genomic chart.
#[allow(clippy::too_many_arguments)]
pub(super) fn create_highlight_pipeline(
    kind: HighlightPipeline,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shaders: &mut data_render::ShaderModules,
    [
        transform_bgl,
        style_map_bgl,
        value_map_bgl,
        camera_bgl,
        camera_value_map_bgl,
    ]: [&wgpu::BindGroupLayout; 5],
    surface_format: wgpu::TextureFormat,
    sample_count: u32,
) -> Option<wgpu::RenderPipeline> {
    use HighlightPipeline as K;
    let highlight_bgl = data_render::create_highlight_bind_group_layout(device);
    let entries = (kind.vertex_entry(), kind.fragment_entry(), kind.label());
    let (groups, three_d): ([Option<&wgpu::BindGroupLayout>; 4], _) = match kind {
        K::Ring | K::Ternary | K::Marker | K::MarkerTernary | K::Order | K::OrderTernary => (
            [Some(transform_bgl), Some(&highlight_bgl), None, None],
            None,
        ),
        K::RingMapped
        | K::TernaryMapped
        | K::MarkerMapped
        | K::MarkerTernaryMapped
        | K::OrderMapped
        | K::OrderTernaryMapped => (
            [
                Some(transform_bgl),
                Some(&highlight_bgl),
                Some(style_map_bgl),
                Some(value_map_bgl),
            ],
            None,
        ),
        K::View3d | K::Marker3d => (
            [
                Some(transform_bgl),
                Some(&highlight_bgl),
                None,
                Some(camera_bgl),
            ],
            Some(data_render::View3dPass::Live),
        ),
        K::View3dMapped | K::Marker3dMapped => (
            [
                Some(transform_bgl),
                Some(&highlight_bgl),
                Some(style_map_bgl),
                Some(camera_value_map_bgl),
            ],
            Some(data_render::View3dPass::Live),
        ),
        K::Bar | K::BarMapped | K::BarLit | K::BarLitMapped => {
            #[cfg(feature = "bar")]
            {
                let mapped = matches!(kind, K::BarMapped | K::BarLitMapped);
                let groups = [
                    Some(transform_bgl),
                    Some(&highlight_bgl),
                    mapped.then_some(style_map_bgl),
                ];
                let count = if mapped { 3 } else { 2 };
                return Some(data_render::create_bar_highlight_pipeline(
                    device,
                    cache,
                    shaders.bar(),
                    &groups[..count],
                    surface_format,
                    sample_count,
                    (entries.0, entries.2),
                ));
            }
            #[cfg(not(feature = "bar"))]
            return None;
        }
        K::Monotonic | K::MonotonicStroke => {
            #[cfg(feature = "monotonic")]
            return Some(data_render::create_highlight_ring_pipeline(
                device,
                cache,
                shaders.monotonic_highlight(),
                &[Some(transform_bgl), Some(&highlight_bgl)],
                surface_format,
                sample_count,
                entries,
                None,
            ));
            #[cfg(not(feature = "monotonic"))]
            return None;
        }
        K::Genomic
        | K::GenomicMapped
        | K::MarkerGenomic
        | K::MarkerGenomicMapped
        | K::OrderGenomic
        | K::OrderGenomicMapped => {
            #[cfg(feature = "genomic")]
            {
                let genomic_bgl = data_render::create_genomic_transform_bind_group_layout(device);
                let mapped = matches!(
                    kind,
                    K::GenomicMapped | K::MarkerGenomicMapped | K::OrderGenomicMapped
                );
                let groups = [
                    Some(&genomic_bgl),
                    Some(&highlight_bgl),
                    mapped.then_some(style_map_bgl),
                    mapped.then_some(value_map_bgl),
                ];
                let count = if mapped { 4 } else { 2 };
                return Some(data_render::create_highlight_ring_pipeline(
                    device,
                    cache,
                    shaders.scatter_genomic_highlight(),
                    &groups[..count],
                    surface_format,
                    sample_count,
                    entries,
                    None,
                ));
            }
            #[cfg(not(feature = "genomic"))]
            return None;
        }
    };
    let count = groups
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |i| i + 1);
    Some(data_render::create_highlight_ring_pipeline(
        device,
        cache,
        shaders.scatter_highlight(),
        &groups[..count],
        surface_format,
        sample_count,
        entries,
        three_d,
    ))
}

/// The 3D point pipelines (`TargetPipelines::view3d`, #132).
pub(in crate::renderer) const VIEW3D_PIPELINES: usize = 10;

/// One of a 3D chart's scatter and line pipelines (`TargetPipelines::view3d`,
/// #132): the markers (`vs_3d`, `vs_3d_mapped`) and the stroke (`vs_3d`)
/// in the panel composite with the depth test, their 1×1 ID picks
/// (`vs_3d_pick`, `vs_3d_mapped_pick`, the line's `vs_3d_pick`) into the
/// integer pick target, and the picked ring in the live slot
/// (`vs_pick_ring_3d`, `vs_pick_ring_3d_mapped`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::renderer) enum View3dPipeline {
    Scatter = 0,
    ScatterMapped = 1,
    ScatterPick = 2,
    ScatterMappedPick = 3,
    Ring = 4,
    RingMapped = 5,
    Line = 6,
    LinePick = 7,
    /// The arrows of a 3D vector series (#211).
    Vector = 8,
    /// Their ID pick.
    VectorPick = 9,
}

// `TargetPipelines::view3d` is indexed by `kind as usize`: the last
// discriminant is the last slot (#152).
const _: () = assert!(View3dPipeline::VectorPick as usize + 1 == VIEW3D_PIPELINES);

impl View3dPipeline {
    pub(in crate::renderer) const ALL: [Self; VIEW3D_PIPELINES] = [
        Self::Scatter,
        Self::ScatterMapped,
        Self::ScatterPick,
        Self::ScatterMappedPick,
        Self::Ring,
        Self::RingMapped,
        Self::Line,
        Self::LinePick,
        Self::Vector,
        Self::VectorPick,
    ];

    /// Whether this build has the kind's module (#620): every kind needs
    /// `three_d`, the arrows `vector` too.
    pub(in crate::renderer) fn compiled(self) -> bool {
        cfg!(feature = "three_d")
            && (cfg!(feature = "vector") || !matches!(self, Self::Vector | Self::VectorPick))
    }

    pub(super) fn stage(self) -> &'static str {
        match self {
            Self::Scatter => "3D scatter",
            Self::ScatterMapped => "mapped 3D scatter",
            Self::ScatterPick => "3D scatter pick",
            Self::ScatterMappedPick => "mapped 3D scatter pick",
            Self::Ring => "3D picked point ring",
            Self::RingMapped => "mapped 3D picked point ring",
            Self::Line => "3D line",
            Self::LinePick => "3D line pick",
            Self::Vector => "3D vector",
            Self::VectorPick => "3D vector pick",
        }
    }

    /// The label of the pipeline this kind builds, which the browser's
    /// background compile is keyed by (#299).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Scatter => "figgy scatter 3D pipeline",
            Self::ScatterMapped => "figgy scatter 3D mapped pipeline",
            Self::ScatterPick => "figgy scatter 3D pick pipeline",
            Self::ScatterMappedPick => "figgy scatter 3D mapped pick pipeline",
            Self::Ring => "figgy picked point 3D ring pipeline",
            Self::RingMapped => "figgy picked point 3D mapped ring pipeline",
            Self::Line => "figgy line 3D pipeline",
            Self::LinePick => "figgy line 3D pick pipeline",
            Self::Vector => "figgy vector 3D pipeline",
            Self::VectorPick => "figgy vector 3D pick pipeline",
        }
    }

    fn pass(self) -> data_render::View3dPass {
        match self {
            Self::Scatter | Self::ScatterMapped | Self::Line | Self::Vector => {
                data_render::View3dPass::Draw
            }
            Self::ScatterPick | Self::ScatterMappedPick | Self::LinePick | Self::VectorPick => {
                data_render::View3dPass::Pick
            }
            Self::Ring | Self::RingMapped => data_render::View3dPass::Live,
        }
    }

    fn mapped(self) -> bool {
        matches!(
            self,
            Self::ScatterMapped | Self::ScatterMappedPick | Self::RingMapped
        )
    }
}

/// The 3D point pipeline `kind` over the layouts `[transform, style, style
/// map, camera, value map and camera, vector data]`: the precise entries
/// bind the camera group (the surface layout) as group 3, the mapped ones
/// the combined value map and camera group, the arrows (#211) their vector
/// data as group 2 and the camera as group 3. The pick kinds render one sample
/// into the ID target; the others `sample_count` into `surface_format`.
pub(super) fn create_view3d_pipeline(
    kind: View3dPipeline,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
    shaders: &mut data_render::ShaderModules,
    [
        transform_bgl,
        style_bgl,
        style_map_bgl,
        surface_bgl,
        view3d_value_map_bgl,
        vector_bgl,
    ]: [&wgpu::BindGroupLayout; 6],
    surface_format: wgpu::TextureFormat,
    sample_count: u32,
    lanes: data_render::SlotLanes,
) -> wgpu::RenderPipeline {
    let pass = kind.pass();
    let sample_count = if pass == data_render::View3dPass::Pick {
        1
    } else {
        sample_count
    };
    match kind {
        View3dPipeline::Vector | View3dPipeline::VectorPick => {
            data_render::vector::create_vector_view3d_pipeline(
                device,
                cache,
                shaders.vector(crate::data_render::vector::VectorInput::Points3d),
                transform_bgl,
                style_bgl,
                vector_bgl,
                surface_bgl,
                surface_format,
                sample_count,
                pass,
            )
        }
        View3dPipeline::Line | View3dPipeline::LinePick => {
            let (vs, fs) = match pass {
                data_render::View3dPass::Pick => ("vs_3d_pick", "fs_3d_pick"),
                // The depth-cued entry (#564).
                _ => ("vs_3d", "fs_3d"),
            };
            data_render::create_line_pipeline(
                device,
                cache,
                shaders.line(),
                &[
                    Some(transform_bgl),
                    Some(style_bgl),
                    None,
                    Some(surface_bgl),
                ],
                data_render::LINE_MAPPED_SLOTS,
                surface_format,
                sample_count,
                (vs, fs, kind.label()),
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                wgpu::PrimitiveTopology::TriangleStrip,
                Some(pass),
                lanes,
            )
        }
        _ if !kind.mapped() => {
            let (vs, fs) = match kind {
                View3dPipeline::ScatterPick => ("vs_3d_pick", "fs_3d_pick"),
                View3dPipeline::Ring => ("vs_pick_ring_3d", "fs_pick_ring"),
                // The depth-cued entry (#564).
                _ => ("vs_3d", "fs_3d"),
            };
            data_render::create_scatter_pipeline(
                device,
                cache,
                shaders.scatter(),
                [transform_bgl, style_bgl],
                surface_format,
                sample_count,
                (vs, fs, kind.label()),
                None,
                true,
                Some((surface_bgl, pass)),
                lanes,
            )
        }
        _ => {
            let (vs, fs) = match kind {
                View3dPipeline::ScatterMappedPick => ("vs_3d_mapped_pick", "fs_3d_mapped_pick"),
                View3dPipeline::RingMapped => ("vs_pick_ring_3d_mapped", "fs_pick_ring"),
                _ => ("vs_3d_mapped", "fs_3d_mapped"),
            };
            data_render::create_scatter_mapped_pipeline(
                device,
                cache,
                shaders.scatter(),
                [
                    transform_bgl,
                    style_bgl,
                    style_map_bgl,
                    view3d_value_map_bgl,
                ],
                surface_format,
                sample_count,
                (vs, fs, kind.label()),
                true,
                Some(pass),
                lanes,
            )
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: while set, the value label kinds are built from the single
    /// entry each label kind replaced (#626), the oracle the per-kind
    /// entries are compared with.
    pub(in crate::renderer) static VALUE_LABEL_ORACLE: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// The precise pipelines (`TargetPipelines::precise`, #341).
pub(in crate::renderer) const PRECISE_PIPELINES: usize = 69;

/// One of a target's precise (unstyled) pipelines (`TargetPipelines::precise`,
/// #341): the one table that frame preparation, the prewarm and the format
/// rebuild create them from ([`create_precise_pipeline`]), in the order the
/// prewarm creates them. The ternary and 3D entries, the triangle mesh
/// passes and the histogram envelope keep their own kinds and slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::renderer) enum PrecisePipeline {
    Line = 0,
    /// The colour-mapped stroke of a streamline series with a colour column.
    LineMapped = 1,
    /// The fill under a line series, in every draw style.
    Area = 2,
    /// The rows of a parallel coordinates series (#141).
    LineParallel = 3,
    /// The picked row's redraw.
    LineParallelSelection = 4,
    Scatter = 5,
    Errorbar = 6,
    /// The precise stem draw (#206).
    ErrorbarStem = 7,
    ScatterMapped = 8,
    PickRing = 9,
    PickRingMapped = 10,
    ErrorbarMapped = 11,
    Bar = 12,
    BarMapped = 13,
    BarSelection = 14,
    /// The selected bin's outline over the mapped bar layout.
    BarSelectionMapped = 15,
    CategoryBar = 16,
    CategoryBarSelection = 17,
    BoxPlot = 18,
    BoxPlotSelection = 19,
    RangeBar = 20,
    RangeBarSelection = 21,
    Violin = 22,
    ViolinSelection = 23,
    BoxPoints = 24,
    BoxPointSelection = 25,
    /// The value labels of category bar series, through their own entry
    /// (#626); [`Self::value_label`] picks a series' kinds.
    ValueLabelBars = 26,
    ValueLabelBarsSelection = 27,
    Field = 28,
    VectorPoints = 29,
    /// The streamline arrowheads, drawn indirect over the arc slots.
    VectorPath = 30,
    VectorGrid = 31,
    /// The field quad through `fs_contour`.
    Contour = 32,
    /// The contour pass with group 3 bound to the selected label anchors.
    ContourLabelled = 33,
    FieldSelection = 34,
    /// The selected contour level's highlight for a labelled contour.
    FieldSelectionLabelled = 35,
    /// The contour label draw, from the renderer's label engine.
    ContourLabel = 36,
    /// The dependency links of a range link series (#357).
    RangeLink = 37,
    /// The picked link's highlight.
    RangeLinkSelection = 38,
    /// The value labels of box plot series (#626).
    ValueLabelBoxes = 39,
    ValueLabelBoxesSelection = 40,
    /// The value labels of radar series (#626).
    ValueLabelRadar = 41,
    ValueLabelRadarSelection = 42,
    /// The value labels of range bar series (#626).
    ValueLabelRange = 43,
    ValueLabelRangeSelection = 44,
    /// The cells and glyphs of a tile matrix series (#648).
    TileMatrix = 45,
    /// The picked entry's highlight.
    TileMatrixSelection = 46,
    /// The edges of a tree series (#646), from the tree module.
    Tree = 47,
    /// The picked node's subtree redraw.
    TreeSelection = 48,
    /// A tree series' node markers.
    TreeDot = 49,
    /// A tree series' collapsed wedges.
    TreeWedge = 50,
    /// The edges of an edge series (#669), the vector module's edge form.
    VectorEdges = 51,
    /// The picked edge's redraw.
    VectorEdgesSelection = 52,
    /// The edges of a tree series coloured by node (#664).
    TreeColored = 53,
    /// A tree series' tip leaders (#664).
    TreeLeader = 54,
    /// The bars of a category bar series with a letter (#671), from the
    /// letter bar module.
    CategoryBarLetter = 55,
    /// Range bars on a polar chart as annular sectors (#666), in entries of
    /// their own so the rectangular range bar pipelines carry no polar code.
    RangeBarPolar = 56,
    /// The picked polar range bar's ring.
    RangeBarPolarSelection = 57,
    /// A heat map with a cell style (#827): the field quad through
    /// `fs_field_cell_style`, so a plain heat map compiles none of it.
    FieldCellStyle = 58,
    /// The node names of a flow node series (#678), from the bar module's
    /// value label entries over the series' ribbon group 3.
    ValueLabelFlow = 59,
    ValueLabelFlowSelection = 60,
    /// The error bars of a category bar series with error columns (#902),
    /// from the bar module's own entries, so a plain bar series compiles
    /// none of them.
    CategoryBarErrors = 61,
    /// The error bars of a range bar series with error columns (#902).
    RangeBarErrors = 62,
    /// The coverage pass of a line drawn as one shape (#1028): `vs_main`
    /// into the coverage target's first channel through `fs_coverage_r`.
    LineCoverage = 63,
    /// The composite of such a line's colour by its coverage.
    LineCoverageComposite = 64,
    /// [`Self::LineCoverage`] into the coverage target's other channels:
    /// four lines share a coverage pass, one channel each.
    LineCoverageG = 65,
    LineCoverageB = 66,
    LineCoverageA = 67,
    /// A dimmed heat map's highlighted cells (#1040,
    /// `fs_data_selection_lit`): each cell painted as the body paints it.
    /// Apart from `FieldSelection` so a cell outline does not compile the
    /// body's cell style; only a dimmed chart creates it.
    FieldSelectionLit = 68,
}

// `TargetPipelines::precise` is indexed by `kind as usize`: the last
// discriminant is the last slot (#152).
const _: () = assert!(PrecisePipeline::FieldSelectionLit as usize + 1 == PRECISE_PIPELINES);

impl PrecisePipeline {
    /// Every kind, in the order the prewarm creates them.
    pub(in crate::renderer) const ALL: [Self; PRECISE_PIPELINES] = [
        Self::Line,
        Self::LineMapped,
        Self::Area,
        Self::LineParallel,
        Self::LineParallelSelection,
        Self::Scatter,
        Self::Errorbar,
        Self::ErrorbarStem,
        Self::ScatterMapped,
        Self::PickRing,
        Self::PickRingMapped,
        Self::ErrorbarMapped,
        Self::Bar,
        Self::BarMapped,
        Self::BarSelection,
        Self::BarSelectionMapped,
        Self::CategoryBar,
        Self::CategoryBarSelection,
        Self::BoxPlot,
        Self::BoxPlotSelection,
        Self::RangeBar,
        Self::RangeBarSelection,
        Self::Violin,
        Self::ViolinSelection,
        Self::BoxPoints,
        Self::BoxPointSelection,
        Self::ValueLabelBars,
        Self::ValueLabelBarsSelection,
        Self::ValueLabelBoxes,
        Self::ValueLabelBoxesSelection,
        Self::ValueLabelRadar,
        Self::ValueLabelRadarSelection,
        Self::ValueLabelRange,
        Self::ValueLabelRangeSelection,
        Self::Field,
        Self::VectorPoints,
        Self::VectorPath,
        Self::VectorGrid,
        Self::Contour,
        Self::ContourLabelled,
        Self::FieldSelection,
        Self::FieldSelectionLabelled,
        Self::ContourLabel,
        Self::RangeLink,
        Self::RangeLinkSelection,
        Self::TileMatrix,
        Self::TileMatrixSelection,
        Self::Tree,
        Self::TreeSelection,
        Self::TreeDot,
        Self::TreeWedge,
        Self::VectorEdges,
        Self::VectorEdgesSelection,
        Self::TreeColored,
        Self::TreeLeader,
        Self::CategoryBarLetter,
        Self::RangeBarPolar,
        Self::RangeBarPolarSelection,
        Self::FieldCellStyle,
        Self::ValueLabelFlow,
        Self::ValueLabelFlowSelection,
        Self::CategoryBarErrors,
        Self::RangeBarErrors,
        Self::LineCoverage,
        Self::LineCoverageComposite,
        Self::LineCoverageG,
        Self::LineCoverageB,
        Self::LineCoverageA,
        Self::FieldSelectionLit,
    ];

    /// The prewarm's progress stage for this kind (#299).
    pub(super) fn stage(self) -> &'static str {
        match self {
            Self::Line => "precise line",
            Self::LineMapped => "colour-mapped line",
            Self::Area => "line area fill",
            Self::LineParallel => "parallel rows",
            Self::LineParallelSelection => "selected parallel row",
            Self::Scatter => "precise scatter",
            Self::Errorbar => "precise errorbar",
            Self::ErrorbarStem => "precise stem",
            Self::ScatterMapped => "mapped scatter",
            Self::PickRing => "picked point ring",
            Self::PickRingMapped => "mapped picked point ring",
            Self::ErrorbarMapped => "mapped errorbar",
            Self::Bar => "histogram bars",
            Self::BarMapped => "mapped histogram bars",
            Self::BarSelection => "selected histogram bin",
            Self::BarSelectionMapped => "mapped selected histogram bin",
            Self::CategoryBar => "category bars",
            Self::CategoryBarSelection => "selected category bar",
            Self::BoxPlot => "box plots",
            Self::BoxPlotSelection => "selected box",
            Self::RangeBar => "range bars",
            Self::RangeBarSelection => "selected range bar",
            Self::RangeBarPolar => "polar range bars",
            Self::RangeBarPolarSelection => "selected polar range bar",
            Self::Violin => "violins",
            Self::ViolinSelection => "selected violin",
            Self::BoxPoints => "box points",
            Self::BoxPointSelection => "selected box point",
            Self::ValueLabelBars => "bar value labels",
            Self::ValueLabelBarsSelection => "selected bar value label",
            Self::ValueLabelBoxes => "box plot value labels",
            Self::ValueLabelBoxesSelection => "selected box plot value label",
            Self::ValueLabelRadar => "radar value labels",
            Self::ValueLabelRadarSelection => "selected radar value label",
            Self::ValueLabelRange => "range bar value labels",
            Self::ValueLabelRangeSelection => "selected range bar value label",
            Self::Field => "heatmap field",
            Self::VectorPoints => "vector points",
            Self::VectorPath => "vector path",
            Self::VectorGrid => "vector grid",
            Self::Contour => "contour field",
            Self::ContourLabelled => "label-gapped contour field",
            Self::FieldSelection => "selected field data",
            Self::FieldSelectionLabelled => "selected labelled field data",
            Self::ContourLabel => "contour labels",
            Self::RangeLink => "range links",
            Self::RangeLinkSelection => "selected range link",
            Self::Tree => "tree edges",
            Self::TreeSelection => "selected tree clade",
            Self::TreeDot => "tree nodes",
            Self::TreeWedge => "collapsed tree wedges",
            Self::VectorEdges => "network edges",
            Self::VectorEdgesSelection => "selected network edge",
            Self::TreeColored => "tree edges by node colour",
            Self::TreeLeader => "tree tip leaders",
            Self::FieldCellStyle => "heat map cell style",
            Self::ValueLabelFlow => "flow node names",
            Self::ValueLabelFlowSelection => "selected flow node name",
            Self::TileMatrix => "tile matrix",
            Self::TileMatrixSelection => "selected tile matrix entry",
            Self::CategoryBarLetter => "letter bars",
            Self::CategoryBarErrors => "category bar error bars",
            Self::RangeBarErrors => "range bar error bars",
            Self::LineCoverage
            | Self::LineCoverageG
            | Self::LineCoverageB
            | Self::LineCoverageA => "line coverage",
            Self::LineCoverageComposite => "line coverage composite",
            Self::FieldSelectionLit => "dimmed selected field data",
        }
    }

    /// The label of the pipeline [`create_precise_pipeline`] builds, which
    /// the browser's background compile is keyed by (#299).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Line => "figgy line columnar pipeline",
            Self::LineMapped => "figgy line mapped pipeline",
            Self::Area => "figgy line area pipeline",
            Self::LineParallel => "figgy line parallel pipeline",
            Self::LineParallelSelection => "figgy selected parallel row pipeline",
            Self::Scatter => "figgy scatter columnar pipeline",
            Self::Errorbar => "figgy errorbar columnar pipeline",
            Self::ErrorbarStem => "figgy stem pipeline",
            Self::ScatterMapped => "figgy scatter mapped pipeline",
            Self::PickRing => "figgy picked point ring pipeline",
            Self::PickRingMapped => "figgy picked point mapped ring pipeline",
            Self::ErrorbarMapped => "figgy errorbar mapped pipeline",
            Self::Bar => "figgy bar columnar pipeline",
            Self::BarMapped => "figgy mapped bar columnar pipeline",
            Self::BarSelection => "figgy selected histogram bin pipeline",
            Self::BarSelectionMapped => "figgy selected mapped histogram bin pipeline",
            Self::CategoryBar => "figgy category bar columnar pipeline",
            Self::CategoryBarSelection => "figgy selected category bar columnar pipeline",
            Self::BoxPlot => "figgy box plot columnar pipeline",
            Self::BoxPlotSelection => "figgy selected box plot columnar pipeline",
            Self::RangeBar => "figgy range bar columnar pipeline",
            Self::RangeBarSelection => "figgy selected range bar columnar pipeline",
            Self::RangeBarPolar => "figgy polar range bar columnar pipeline",
            Self::RangeBarPolarSelection => "figgy selected polar range bar columnar pipeline",
            Self::Violin => "figgy violin columnar pipeline",
            Self::ViolinSelection => "figgy selected violin columnar pipeline",
            Self::BoxPoints => "figgy box points columnar pipeline",
            Self::BoxPointSelection => "figgy selected box point columnar pipeline",
            Self::ValueLabelBars => "figgy bar value label pipeline",
            Self::ValueLabelBarsSelection => "figgy bar value label selection pipeline",
            Self::ValueLabelBoxes => "figgy box plot value label pipeline",
            Self::ValueLabelBoxesSelection => "figgy box plot value label selection pipeline",
            Self::ValueLabelRadar => "figgy radar value label pipeline",
            Self::ValueLabelRadarSelection => "figgy radar value label selection pipeline",
            Self::ValueLabelRange => "figgy range bar value label pipeline",
            Self::ValueLabelRangeSelection => "figgy range bar value label selection pipeline",
            Self::Field => "figgy field columnar pipeline",
            Self::VectorPoints => "figgy vector points pipeline",
            Self::VectorPath => "figgy vector path pipeline",
            Self::VectorGrid => "figgy vector grid pipeline",
            Self::Contour => "figgy field contour pipeline",
            Self::ContourLabelled => "figgy labelled field contour pipeline",
            Self::FieldSelection => "figgy selected field data pipeline",
            Self::FieldSelectionLabelled => "figgy selected labelled field data pipeline",
            Self::ContourLabel => "figgy contour label pipeline",
            Self::RangeLink => "figgy range link columnar pipeline",
            Self::RangeLinkSelection => "figgy selected range link columnar pipeline",
            Self::Tree => "figgy tree edge pipeline",
            Self::TreeSelection => "figgy selected tree clade pipeline",
            Self::TreeDot => "figgy tree node pipeline",
            Self::TreeWedge => "figgy tree wedge pipeline",
            Self::VectorEdges => "figgy vector edges pipeline",
            Self::VectorEdgesSelection => "figgy vector edges selection pipeline",
            Self::TreeColored => "figgy tree coloured edge pipeline",
            Self::TreeLeader => "figgy tree tip leader pipeline",
            Self::FieldCellStyle => "figgy field cell style pipeline",
            Self::ValueLabelFlow => "figgy flow node name pipeline",
            Self::ValueLabelFlowSelection => "figgy flow node name selection pipeline",
            Self::TileMatrix => "figgy tile matrix pipeline",
            Self::TileMatrixSelection => "figgy selected tile matrix entry pipeline",
            Self::CategoryBarLetter => "figgy letter bar pipeline",
            Self::CategoryBarErrors => "figgy category bar error pipeline",
            Self::RangeBarErrors => "figgy range bar error pipeline",
            Self::LineCoverage => "figgy line coverage pipeline",
            Self::LineCoverageG => "figgy line coverage g pipeline",
            Self::LineCoverageB => "figgy line coverage b pipeline",
            Self::LineCoverageA => "figgy line coverage a pipeline",
            Self::LineCoverageComposite => "figgy line coverage composite pipeline",
            Self::FieldSelectionLit => "figgy dimmed selected field data pipeline",
        }
    }

    /// Whether this build can create the kind: without the `bar` feature
    /// (#620) no series draws a histogram, category bar, box plot, violin,
    /// range bar or range link, or their value labels, and without `field`
    /// no field, contour or contour label, and without `radial` no radar
    /// value label, without `vector` no vector arrow, without
    /// `errorbar` no error bar, and without `parallel` no parallel row, so
    /// their kinds are neither
    /// created, prewarmed nor waited for.
    pub(in crate::renderer) fn compiled(self) -> bool {
        (cfg!(feature = "bar")
            || !matches!(
                self,
                Self::Bar
                    | Self::BarMapped
                    | Self::BarSelection
                    | Self::BarSelectionMapped
                    | Self::CategoryBar
                    | Self::CategoryBarSelection
                    | Self::BoxPlot
                    | Self::BoxPlotSelection
                    | Self::RangeBar
                    | Self::RangeBarSelection
                    | Self::RangeBarPolar
                    | Self::RangeBarPolarSelection
                    | Self::RangeLink
                    | Self::RangeLinkSelection
                    | Self::Violin
                    | Self::ViolinSelection
                    | Self::BoxPoints
                    | Self::BoxPointSelection
                    | Self::ValueLabelBars
                    | Self::ValueLabelBarsSelection
                    | Self::ValueLabelBoxes
                    | Self::ValueLabelBoxesSelection
                    | Self::ValueLabelRange
                    | Self::ValueLabelRangeSelection
                    | Self::CategoryBarErrors
                    | Self::RangeBarErrors
            ))
            && (cfg!(feature = "field")
                || !matches!(
                    self,
                    Self::Field
                        | Self::FieldCellStyle
                        | Self::Contour
                        | Self::ContourLabelled
                        | Self::FieldSelection
                        | Self::FieldSelectionLit
                        | Self::FieldSelectionLabelled
                        | Self::ContourLabel
                ))
            && (cfg!(feature = "radial")
                || !matches!(self, Self::ValueLabelRadar | Self::ValueLabelRadarSelection))
            && (cfg!(feature = "vector")
                || !matches!(
                    self,
                    Self::VectorPoints | Self::VectorGrid | Self::VectorPath
                ))
            && (cfg!(feature = "errorbar")
                || !matches!(self, Self::Errorbar | Self::ErrorbarMapped))
            && (cfg!(feature = "parallel")
                || !matches!(self, Self::LineParallel | Self::LineParallelSelection))
            && (cfg!(feature = "hierarchy")
                || !matches!(
                    self,
                    Self::Tree | Self::TreeSelection | Self::TreeDot | Self::TreeWedge
                ))
            && (cfg!(feature = "tile_matrix")
                || !matches!(self, Self::TileMatrix | Self::TileMatrixSelection))
            && (cfg!(feature = "network")
                || !matches!(self, Self::VectorEdges | Self::VectorEdgesSelection))
            && (cfg!(all(feature = "bar", feature = "sequence"))
                || !matches!(self, Self::CategoryBarLetter))
            && (cfg!(feature = "ribbon")
                || !matches!(self, Self::ValueLabelFlow | Self::ValueLabelFlowSelection))
    }

    /// The lane mask of this kind's draw when every column it binds is
    /// single-lane (#630): the variant an all-f32 chart draws, which the
    /// prewarm compiles beside the pair pipeline so an f32 chart's first
    /// frame compiles no more than an f64 chart's. The masks are the
    /// layers' own (`line_lanes`, `scatter_lanes`, `bar_lanes`,
    /// `ColumnErrorBarDraw::lanes`) for all-single columns: a solid line
    /// sets its filler slots 4 and 5 with x. `None` for a kind that binds no
    /// pool column as a vertex buffer, and for the colour-mapped stroke,
    /// whose all-single mask depends on the stroke's arc. Mixed masks
    /// compile at first use.
    pub(in crate::renderer) fn all_single_lanes(self) -> Option<data_render::SlotLanes> {
        let slots = |count: usize, from: usize| {
            (from..from + count).fold(data_render::SlotLanes::PAIRS, |lanes, slot| {
                lanes.with(slot, true)
            })
        };
        match self {
            Self::Line
            | Self::Area
            | Self::LineCoverage
            | Self::LineCoverageG
            | Self::LineCoverageB
            | Self::LineCoverageA => Some(slots(6, 0)),
            Self::Scatter | Self::PickRing => Some(slots(2, 1)),
            Self::ScatterMapped | Self::PickRingMapped => Some(slots(5, 1)),
            Self::Errorbar | Self::ErrorbarStem => Some(slots(6, 0)),
            Self::ErrorbarMapped => Some(slots(7, 0)),
            Self::Bar | Self::BarMapped | Self::BarSelection | Self::BarSelectionMapped => {
                Some(slots(3, 0))
            }
            _ => None,
        }
    }

    /// The key [`PreparationFeature::includes_field`] groups this kind by.
    pub(in crate::renderer) fn field(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::LineMapped => "line_mapped",
            Self::Area => "area",
            Self::LineParallel => "line_parallel",
            Self::LineParallelSelection => "line_parallel_selection",
            Self::Scatter => "scatter",
            Self::Errorbar => "errorbar",
            Self::ErrorbarStem => "errorbar_stem",
            Self::ScatterMapped => "scatter_mapped",
            Self::PickRing => "pick_ring",
            Self::PickRingMapped => "pick_ring_mapped",
            Self::ErrorbarMapped => "errorbar_mapped",
            Self::Bar => "bar",
            Self::BarMapped => "bar_mapped",
            Self::BarSelection => "bar_selection",
            Self::BarSelectionMapped => "bar_selection_mapped",
            Self::CategoryBar | Self::CategoryBarSelection => "bar_category",
            Self::BoxPlot | Self::BoxPlotSelection => "bar_box_plot",
            Self::RangeBar | Self::RangeBarSelection => "bar_range",
            // Not a `bar` key: the bars preparation (the browser's queue
            // before a bar chart's first frame) leaves them out, and only
            // the full prewarm or a polar chart with range bars creates
            // them (#666).
            Self::RangeBarPolar | Self::RangeBarPolarSelection => "polar_range_bar",
            Self::Violin | Self::ViolinSelection => "bar_violin",
            Self::BoxPoints | Self::BoxPointSelection => "bar_box_points",
            Self::ValueLabelBars
            | Self::ValueLabelBarsSelection
            | Self::ValueLabelBoxes
            | Self::ValueLabelBoxesSelection
            | Self::ValueLabelRadar
            | Self::ValueLabelRadarSelection
            | Self::ValueLabelRange
            | Self::ValueLabelRangeSelection
            | Self::ValueLabelFlow
            | Self::ValueLabelFlowSelection => "bar_value_label",
            Self::Field => "field",
            Self::FieldCellStyle => "field_cell_style",
            Self::VectorPoints => "vector_points",
            Self::VectorPath => "vector_path",
            Self::VectorGrid => "vector_grid",
            Self::Contour => "contour",
            Self::ContourLabelled => "contour_labelled",
            Self::FieldSelection => "field_selection",
            Self::FieldSelectionLabelled => "field_selection_labelled",
            Self::ContourLabel => "contour_label",
            Self::RangeLink | Self::RangeLinkSelection => "bar_range_link",
            Self::Tree
            | Self::TreeSelection
            | Self::TreeDot
            | Self::TreeWedge
            | Self::TreeColored
            | Self::TreeLeader => "tree",
            Self::VectorEdges | Self::VectorEdgesSelection => "vector_edges",
            Self::TileMatrix | Self::TileMatrixSelection => "tile_matrix",
            Self::CategoryBarLetter => "bar_letter",
            // Not `bar` keys: the bars preparation leaves them out, and
            // only the full prewarm or a series with error bars creates
            // them (#902).
            Self::CategoryBarErrors => "category_bar_errors",
            Self::RangeBarErrors => "range_bar_errors",
            Self::LineCoverage
            | Self::LineCoverageG
            | Self::LineCoverageB
            | Self::LineCoverageA => "line_coverage",
            Self::LineCoverageComposite => "line_coverage_composite",
            Self::FieldSelectionLit => "field_selection_lit",
        }
    }

    /// The draw and selection box kinds of the value labels of label kind
    /// `kind` (`data_render::VALUE_LABEL_KIND_*`): each kind compiles only
    /// its own placement (#626). `None` for no label kind.
    pub(in crate::renderer) fn value_label(kind: u32) -> Option<(Self, Self)> {
        match kind {
            data_render::VALUE_LABEL_KIND_BARS => {
                Some((Self::ValueLabelBars, Self::ValueLabelBarsSelection))
            }
            data_render::VALUE_LABEL_KIND_BOXES => {
                Some((Self::ValueLabelBoxes, Self::ValueLabelBoxesSelection))
            }
            data_render::VALUE_LABEL_KIND_RADAR => {
                Some((Self::ValueLabelRadar, Self::ValueLabelRadarSelection))
            }
            data_render::VALUE_LABEL_KIND_RANGE => {
                Some((Self::ValueLabelRange, Self::ValueLabelRangeSelection))
            }
            data_render::VALUE_LABEL_KIND_FLOW => {
                Some((Self::ValueLabelFlow, Self::ValueLabelFlowSelection))
            }
            _ => None,
        }
    }

    /// The vertex and fragment entries of a value label kind (#626).
    fn value_label_entries(self) -> Option<(&'static str, &'static str)> {
        const DRAW: &str = "fs_value_label";
        const BOX: &str = "fs_value_label_selection";
        Some(match self {
            Self::ValueLabelBars => ("vs_value_label_bars", DRAW),
            Self::ValueLabelBoxes => ("vs_value_label_boxes", DRAW),
            Self::ValueLabelRadar => ("vs_value_label_radar", DRAW),
            Self::ValueLabelRange => ("vs_value_label_range", DRAW),
            Self::ValueLabelFlow => ("vs_value_label_flow", DRAW),
            Self::ValueLabelBarsSelection => ("vs_value_label_selection_bars", BOX),
            Self::ValueLabelBoxesSelection => ("vs_value_label_selection_boxes", BOX),
            Self::ValueLabelRadarSelection => ("vs_value_label_selection_radar", BOX),
            Self::ValueLabelRangeSelection => ("vs_value_label_selection_range", BOX),
            Self::ValueLabelFlowSelection => ("vs_value_label_selection_flow", BOX),
            _ => return None,
        })
    }

    /// Whether this kind is built over the renderer's contour label engine,
    /// and so is created only while the engine exists.
    pub(super) fn needs_label_engine(self) -> bool {
        matches!(
            self,
            Self::ContourLabelled | Self::FieldSelectionLabelled | Self::ContourLabel
        )
    }

    /// Whether a change of the target's format or sample count recreates
    /// this kind when it was live (`Renderer::ensure_target`); the others
    /// are compiled again by the next frame that needs them.
    pub(super) fn rebuilt_with_target(self) -> bool {
        matches!(
            self,
            Self::Line
                | Self::LineMapped
                | Self::Area
                | Self::LineParallel
                | Self::LineParallelSelection
                | Self::Scatter
                | Self::Errorbar
                | Self::ErrorbarStem
                | Self::ScatterMapped
                | Self::PickRing
                | Self::PickRingMapped
                | Self::ErrorbarMapped
                | Self::Bar
                | Self::BarMapped
        )
    }
}

/// The device, layouts and target format the precise pipelines build over
/// (#341): what [`create_precise_pipeline`], the ternary entries and the
/// triangle mesh passes read.
#[derive(Clone, Copy)]
pub(in crate::renderer) struct PreciseLayouts<'a> {
    pub(in crate::renderer) device: &'a wgpu::Device,
    /// The renderer's pipeline cache (#478).
    pub(in crate::renderer) cache: Option<&'a wgpu::PipelineCache>,
    pub(in crate::renderer) transform_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) style_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) per_point_style_map_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) point_value_map_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) data_selection_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) field_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) vector_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) category_bar_data_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) parallel_bgl: &'a wgpu::BindGroupLayout,
    pub(in crate::renderer) star_data_bgl: &'a wgpu::BindGroupLayout,
    /// The contour label engine, which the labelled kinds need.
    pub(in crate::renderer) label_pipelines: Option<&'a crate::gpu_contour::ContourLabelPipelines>,
    pub(in crate::renderer) surface_format: wgpu::TextureFormat,
}

impl PreciseLayouts<'_> {
    /// Whether [`create_precise_pipeline`] can build `kind` from these
    /// layouts: every kind but those that need a missing label engine.
    pub(super) fn can_create(&self, kind: PrecisePipeline) -> bool {
        kind.compiled() && (!kind.needs_label_engine() || self.label_pipelines.is_some())
    }

    /// The layouts [`create_highlight_pipeline`] takes, for the monotonic
    /// entries only (#999): they bind the transform and the highlight
    /// group, which the function makes itself, and read no other slot.
    #[cfg(feature = "monotonic")]
    pub(super) fn monotonic_highlight(&self) -> [&wgpu::BindGroupLayout; 5] {
        [
            self.transform_bgl,
            self.per_point_style_map_bgl,
            self.point_value_map_bgl,
            self.transform_bgl,
            self.transform_bgl,
        ]
    }

    /// The four layouts of a ternary entry ([`create_ternary_pipeline`]).
    pub(super) fn ternary(&self) -> [&wgpu::BindGroupLayout; 4] {
        [
            self.transform_bgl,
            self.style_bgl,
            self.per_point_style_map_bgl,
            self.point_value_map_bgl,
        ]
    }

    /// The five layouts of a genomic entry ([`create_genomic_pipeline`]).
    #[cfg(feature = "genomic")]
    pub(super) fn genomic(&self) -> [&wgpu::BindGroupLayout; 5] {
        [
            self.transform_bgl,
            self.style_bgl,
            self.per_point_style_map_bgl,
            self.point_value_map_bgl,
            self.category_bar_data_bgl,
        ]
    }

    /// The four layouts of a ribbon pipeline ([`create_ribbon_pipeline`]).
    #[cfg(feature = "ribbon")]
    pub(super) fn ribbon(&self) -> [&wgpu::BindGroupLayout; 4] {
        [
            self.transform_bgl,
            self.style_bgl,
            self.per_point_style_map_bgl,
            self.category_bar_data_bgl,
        ]
    }

    /// The three layouts of a triangle mesh pass: the selection binds the
    /// data selection uniform as group 1 in place of the style.
    pub(super) fn tri_mesh(
        &self,
        pass: data_render::tri_mesh::TriMeshPass,
    ) -> [&wgpu::BindGroupLayout; 3] {
        let group1 = if pass == data_render::tri_mesh::TriMeshPass::Selection {
            self.data_selection_bgl
        } else {
            self.style_bgl
        };
        [self.transform_bgl, group1, self.field_bgl]
    }
}

/// The precise pipeline `kind` over `layouts`, from `shaders` at
/// `sample_count` (#341); `None` only for a kind that needs the contour
/// label engine when `layouts` has none ([`PreciseLayouts::can_create`]).
pub(super) fn create_precise_pipeline(
    kind: PrecisePipeline,
    layouts: &PreciseLayouts<'_>,
    shaders: &mut data_render::ShaderModules,
    sample_count: u32,
    lanes: data_render::SlotLanes,
) -> Option<wgpu::RenderPipeline> {
    use PrecisePipeline as K;
    if !kind.compiled() {
        return None;
    }
    let PreciseLayouts {
        device,
        cache,
        transform_bgl,
        style_bgl,
        per_point_style_map_bgl,
        point_value_map_bgl,
        data_selection_bgl,
        field_bgl,
        vector_bgl,
        category_bar_data_bgl,
        parallel_bgl,
        star_data_bgl,
        label_pipelines,
        surface_format,
    } = *layouts;
    let label = kind.label();
    let premultiplied = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
    #[cfg(feature = "bar")]
    let category_axis = |module: &wgpu::ShaderModule, entries: (&str, &str)| {
        data_render::create_category_axis_pipeline(
            device,
            cache,
            module,
            [
                transform_bgl,
                style_bgl,
                per_point_style_map_bgl,
                category_bar_data_bgl,
            ],
            surface_format,
            sample_count,
            (entries.0, entries.1, label),
        )
    };
    let field = |module: &wgpu::ShaderModule,
                 group1: &wgpu::BindGroupLayout,
                 group3: Option<&wgpu::BindGroupLayout>,
                 (vertex_entry, fragment_entry): (&str, &str)| {
        data_render::create_field_render_pipeline(
            device,
            cache,
            module,
            [transform_bgl, group1, field_bgl],
            group3,
            surface_format,
            sample_count,
            vertex_entry,
            fragment_entry,
            label,
        )
    };
    #[cfg(feature = "bar")]
    let bar = |module: &wgpu::ShaderModule,
               group2: Option<&wgpu::BindGroupLayout>,
               vertex_entry: &str| {
        data_render::create_bar_pipeline(
            device,
            cache,
            module,
            transform_bgl,
            style_bgl,
            group2,
            surface_format,
            sample_count,
            (vertex_entry, label),
            lanes,
        )
    };
    let errorbar = |module: &wgpu::ShaderModule, entries: (&str, &str)| {
        data_render::create_errorbar_pipeline(
            device,
            cache,
            module,
            [transform_bgl, style_bgl],
            surface_format,
            sample_count,
            (entries.0, entries.1, label),
            premultiplied,
            lanes,
        )
    };
    Some(match kind {
        K::Line => data_render::create_line_pipeline(
            device,
            cache,
            shaders.line(),
            &[Some(transform_bgl), Some(style_bgl)],
            data_render::LINE_SLOTS,
            surface_format,
            sample_count,
            ("vs_main", "fs_main", label),
            premultiplied,
            wgpu::PrimitiveTopology::TriangleStrip,
            None,
            lanes,
        ),
        K::LineCoverage | K::LineCoverageG | K::LineCoverageB | K::LineCoverageA => {
            data_render::create_line_pipeline(
                device,
                cache,
                shaders.line(),
                &[Some(transform_bgl), Some(style_bgl)],
                data_render::LINE_SLOTS,
                data_render::LINE_COVERAGE_FORMAT,
                sample_count,
                (
                    "vs_main",
                    match kind {
                        K::LineCoverageG => "fs_coverage_g",
                        K::LineCoverageB => "fs_coverage_b",
                        K::LineCoverageA => "fs_coverage_a",
                        _ => "fs_coverage_r",
                    },
                    label,
                ),
                data_render::LINE_COVERAGE_BLEND,
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                lanes,
            )
        }
        K::LineCoverageComposite => data_render::create_line_coverage_composite_pipeline(
            device,
            cache,
            shaders.line(),
            [transform_bgl, style_bgl],
            surface_format,
            sample_count,
            label,
        ),
        K::LineMapped => data_render::create_line_pipeline(
            device,
            cache,
            shaders.line(),
            &[
                Some(transform_bgl),
                Some(style_bgl),
                Some(point_value_map_bgl),
                Some(point_value_map_bgl),
            ],
            data_render::LINE_MAPPED_SLOTS,
            surface_format,
            sample_count,
            ("vs_main_mapped", "fs_main_mapped", label),
            premultiplied,
            wgpu::PrimitiveTopology::TriangleStrip,
            None,
            lanes,
        ),
        K::Area => data_render::create_line_area_pipeline_with_sample_count(
            device,
            cache,
            shaders.line(),
            transform_bgl,
            style_bgl,
            surface_format,
            sample_count,
            lanes,
        ),
        K::LineParallel | K::LineParallelSelection => {
            let vs = if kind == K::LineParallel {
                "vs_parallel"
            } else {
                "vs_parallel_selected"
            };
            data_render::create_line_pipeline(
                device,
                cache,
                shaders.line(),
                &[
                    Some(transform_bgl),
                    Some(style_bgl),
                    None,
                    Some(parallel_bgl),
                ],
                0,
                surface_format,
                sample_count,
                // The picked row draws at full opacity over a dimmed
                // series (#1040).
                (
                    vs,
                    if kind == K::LineParallel {
                        "fs_parallel"
                    } else {
                        "fs_parallel_lit"
                    },
                    label,
                ),
                premultiplied,
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                lanes,
            )
        }
        #[cfg(feature = "hierarchy")]
        K::Tree | K::TreeSelection | K::TreeDot | K::TreeWedge | K::TreeColored | K::TreeLeader => {
            let (vs, fs, topology) = match kind {
                K::Tree => ("vs_tree", "fs_tree", wgpu::PrimitiveTopology::TriangleStrip),
                K::TreeLeader => (
                    "vs_tree_leader",
                    "fs_tree",
                    wgpu::PrimitiveTopology::TriangleStrip,
                ),
                K::TreeColored => (
                    "vs_tree_colored",
                    "fs_tree",
                    wgpu::PrimitiveTopology::TriangleStrip,
                ),
                K::TreeSelection => (
                    "vs_tree_selected",
                    "fs_tree_lit",
                    wgpu::PrimitiveTopology::TriangleStrip,
                ),
                K::TreeDot => (
                    "vs_tree_dot",
                    "fs_tree_dot",
                    wgpu::PrimitiveTopology::TriangleStrip,
                ),
                _ => (
                    "vs_tree_wedge",
                    "fs_tree_wedge",
                    wgpu::PrimitiveTopology::TriangleList,
                ),
            };
            // wgpu keeps one layout per set of entries (and WebGPU compares
            // layouts by their entries), so this layout is the one the
            // series' tree data groups are made with.
            let tree_bgl = data_render::create_tree_data_bind_group_layout(device);
            data_render::create_line_pipeline(
                device,
                cache,
                shaders.tree(),
                &[Some(transform_bgl), Some(style_bgl), None, Some(&tree_bgl)],
                0,
                surface_format,
                sample_count,
                (vs, fs, label),
                premultiplied,
                topology,
                None,
                lanes,
            )
        }
        #[cfg(not(feature = "hierarchy"))]
        K::Tree | K::TreeSelection | K::TreeDot | K::TreeWedge | K::TreeColored | K::TreeLeader => {
            return None;
        }
        K::Scatter | K::PickRing => {
            let entries = if kind == K::Scatter {
                ("vs_main", "fs_main")
            } else {
                ("vs_pick_ring", "fs_pick_ring")
            };
            data_render::create_scatter_pipeline(
                device,
                cache,
                shaders.scatter(),
                [transform_bgl, style_bgl],
                surface_format,
                sample_count,
                (entries.0, entries.1, label),
                None,
                false,
                None,
                lanes,
            )
        }
        K::ScatterMapped | K::PickRingMapped => {
            let (vs, fs) = if kind == K::ScatterMapped {
                ("vs_mapped", "fs_mapped")
            } else {
                ("vs_pick_ring_mapped", "fs_pick_ring")
            };
            data_render::create_scatter_mapped_pipeline(
                device,
                cache,
                shaders.scatter(),
                [
                    transform_bgl,
                    style_bgl,
                    per_point_style_map_bgl,
                    point_value_map_bgl,
                ],
                surface_format,
                sample_count,
                (vs, fs, label),
                false,
                None,
                lanes,
            )
        }
        K::Errorbar => errorbar(shaders.errorbar(), ("vs_main", "fs_main")),
        K::ErrorbarStem => errorbar(shaders.errorbar(), ("vs_stem", "fs_stem")),
        K::ErrorbarMapped => data_render::create_errorbar_mapped_pipeline(
            device,
            cache,
            shaders.errorbar(),
            transform_bgl,
            style_bgl,
            per_point_style_map_bgl,
            surface_format,
            sample_count,
            lanes,
        ),
        #[cfg(feature = "bar")]
        K::Bar => bar(shaders.bar(), None, "vs_envelope_bars"),
        #[cfg(feature = "bar")]
        K::BarMapped => bar(
            shaders.bar(),
            Some(per_point_style_map_bgl),
            "vs_envelope_mapped_bars",
        ),
        #[cfg(feature = "bar")]
        K::BarSelection => bar(shaders.bar(), None, "vs_bar_selection"),
        #[cfg(feature = "bar")]
        K::BarSelectionMapped => bar(
            shaders.bar(),
            Some(per_point_style_map_bgl),
            "vs_bar_selection_mapped",
        ),
        #[cfg(feature = "bar")]
        K::CategoryBar => category_axis(shaders.bar(), ("vs_category_bars", "fs_category_bars")),
        #[cfg(feature = "bar")]
        K::CategoryBarSelection => category_axis(
            shaders.bar(),
            ("vs_category_bar_selection", "fs_category_bar_selection"),
        ),
        #[cfg(feature = "bar")]
        K::BoxPlot => category_axis(shaders.bar(), ("vs_box_plot", "fs_box_plot")),
        #[cfg(feature = "bar")]
        K::BoxPlotSelection => category_axis(
            shaders.bar(),
            ("vs_box_plot_selection", "fs_box_plot_selection"),
        ),
        #[cfg(feature = "bar")]
        K::RangeBar => category_axis(shaders.bar(), ("vs_range_bars", "fs_range_bars")),
        #[cfg(feature = "bar")]
        K::CategoryBarErrors => {
            category_axis(shaders.bar(), ("vs_category_bar_errors", "fs_bar_errors"))
        }
        #[cfg(feature = "bar")]
        K::RangeBarErrors => category_axis(shaders.bar(), ("vs_range_bar_errors", "fs_bar_errors")),
        #[cfg(feature = "bar")]
        K::RangeBarSelection => category_axis(
            shaders.bar(),
            ("vs_range_bar_selection", "fs_range_bar_selection"),
        ),
        #[cfg(feature = "bar")]
        K::RangeBarPolar => category_axis(
            shaders.range_bar_polar(),
            ("vs_range_bars_polar", "fs_range_bars_polar"),
        ),
        #[cfg(feature = "bar")]
        K::RangeBarPolarSelection => category_axis(
            shaders.range_bar_polar(),
            (
                "vs_range_bar_selection_polar",
                "fs_range_bar_selection_polar",
            ),
        ),
        #[cfg(feature = "bar")]
        K::RangeLink => category_axis(shaders.bar(), ("vs_range_links", "fs_range_links")),
        #[cfg(feature = "bar")]
        K::RangeLinkSelection => category_axis(
            shaders.bar(),
            ("vs_range_link_selection", "fs_range_link_selection"),
        ),
        #[cfg(feature = "bar")]
        K::Violin => category_axis(shaders.bar(), ("vs_violin", "fs_violin")),
        #[cfg(feature = "bar")]
        K::ViolinSelection => category_axis(
            shaders.bar(),
            ("vs_violin_selection", "fs_violin_selection"),
        ),
        #[cfg(feature = "bar")]
        K::BoxPoints => category_axis(shaders.bar(), ("vs_box_points", "fs_box_points")),
        #[cfg(feature = "bar")]
        K::BoxPointSelection => category_axis(
            shaders.bar(),
            ("vs_box_point_selection", "fs_box_point_selection"),
        ),
        #[cfg(feature = "tile_matrix")]
        K::TileMatrix => category_axis(shaders.tile_matrix(), ("vs_tile_matrix", "fs_tile_matrix")),
        #[cfg(feature = "tile_matrix")]
        K::TileMatrixSelection => category_axis(
            shaders.tile_matrix(),
            ("vs_tile_matrix_selection", "fs_tile_matrix_selection"),
        ),
        // Without the `tile_matrix` feature no series draws these (#648).
        #[cfg(not(feature = "tile_matrix"))]
        K::TileMatrix | K::TileMatrixSelection => return None,
        #[cfg(all(feature = "bar", feature = "sequence"))]
        K::CategoryBarLetter => category_axis(
            shaders.bar_letter(),
            ("vs_category_bar_letter", "fs_category_bar_letter"),
        ),
        // Without the `bar` and `sequence` features no series draws it
        // (#671).
        #[cfg(not(all(feature = "bar", feature = "sequence")))]
        K::CategoryBarLetter => return None,
        // Without the `bar` feature no series draws these (#620).
        #[cfg(not(feature = "bar"))]
        K::Bar
        | K::BarMapped
        | K::BarSelection
        | K::BarSelectionMapped
        | K::CategoryBar
        | K::CategoryBarSelection
        | K::BoxPlot
        | K::BoxPlotSelection
        | K::RangeBar
        | K::RangeBarSelection
        | K::RangeBarPolar
        | K::RangeBarPolarSelection
        | K::RangeLink
        | K::RangeLinkSelection
        | K::Violin
        | K::ViolinSelection
        | K::BoxPoints
        | K::BoxPointSelection
        | K::CategoryBarErrors
        | K::RangeBarErrors => return None,
        K::ValueLabelBars
        | K::ValueLabelBarsSelection
        | K::ValueLabelBoxes
        | K::ValueLabelBoxesSelection
        | K::ValueLabelRadar
        | K::ValueLabelRadarSelection
        | K::ValueLabelRange
        | K::ValueLabelRangeSelection
        | K::ValueLabelFlow
        | K::ValueLabelFlowSelection => {
            // Group 1 is the series' value label group: an equal layout to
            // the renderer's own (wgpu compares layouts by their entries),
            // so its bind groups fit.
            let value_label_bgl = data_render::create_value_label_bind_group_layout(device);
            // Tests build the kinds from the entries they replaced (#626).
            #[cfg(test)]
            let oracle = VALUE_LABEL_ORACLE.with(std::cell::Cell::get).then(|| {
                crate::gpu_compile::shader_module(
                    device,
                    wgpu::ShaderModuleDescriptor {
                        label: Some("figgy value label oracle shader"),
                        source: wgpu::ShaderSource::Wgsl(
                            data_render::value_label_oracle::source(shaders.set).into(),
                        ),
                    },
                )
            });
            #[cfg(test)]
            let (module, (vs, fs)) = match &oracle {
                Some(module) => (
                    module,
                    data_render::value_label_oracle::render_entries(matches!(
                        kind,
                        K::ValueLabelBarsSelection
                            | K::ValueLabelBoxesSelection
                            | K::ValueLabelRadarSelection
                            | K::ValueLabelRangeSelection
                            | K::ValueLabelFlowSelection
                    )),
                ),
                None => (shaders.bar(), kind.value_label_entries()?),
            };
            #[cfg(not(test))]
            let (module, (vs, fs)) = (shaders.bar(), kind.value_label_entries()?);
            data_render::create_category_axis_pipeline(
                device,
                cache,
                module,
                [
                    transform_bgl,
                    &value_label_bgl,
                    per_point_style_map_bgl,
                    category_bar_data_bgl,
                ],
                surface_format,
                sample_count,
                (vs, fs, label),
            )
        }
        K::Field => field(shaders.field(), style_bgl, None, ("vs_main", "fs_main")),
        K::FieldCellStyle => field(
            shaders.field(),
            style_bgl,
            None,
            ("vs_main", "fs_field_cell_style"),
        ),
        K::Contour => field(shaders.field(), style_bgl, None, ("vs_main", "fs_contour")),
        K::ContourLabelled => field(
            shaders.field(),
            style_bgl,
            Some(label_pipelines?.label_gap_bgl()),
            ("vs_main", "fs_contour_labelled"),
        ),
        K::FieldSelection => field(
            shaders.field(),
            data_selection_bgl,
            None,
            ("vs_field_selection", "fs_data_selection"),
        ),
        K::FieldSelectionLit => field(
            shaders.field(),
            data_selection_bgl,
            None,
            ("vs_field_selection", "fs_data_selection_lit"),
        ),
        K::FieldSelectionLabelled => field(
            shaders.field(),
            data_selection_bgl,
            Some(label_pipelines?.label_gap_bgl()),
            ("vs_field_selection", "fs_data_selection_labelled"),
        ),
        K::VectorPoints | K::VectorPath | K::VectorGrid => {
            let input = match kind {
                K::VectorPoints => data_render::vector::VectorInput::Points,
                K::VectorPath => data_render::vector::VectorInput::Path,
                _ => data_render::vector::VectorInput::Grid,
            };
            data_render::vector::create_vector_pipeline_with_sample_count(
                device,
                cache,
                shaders.vector(input),
                transform_bgl,
                style_bgl,
                vector_bgl,
                star_data_bgl,
                surface_format,
                sample_count,
                input,
            )
        }
        #[cfg(feature = "network")]
        K::VectorEdges => data_render::vector::create_vector_pipeline_with_sample_count(
            device,
            cache,
            shaders.vector(data_render::vector::VectorInput::Edges),
            transform_bgl,
            style_bgl,
            vector_bgl,
            star_data_bgl,
            surface_format,
            sample_count,
            data_render::vector::VectorInput::Edges,
        ),
        #[cfg(feature = "network")]
        K::VectorEdgesSelection => data_render::vector::create_edge_selection_pipeline(
            device,
            cache,
            shaders.vector(data_render::vector::VectorInput::Edges),
            [transform_bgl, style_bgl, vector_bgl, star_data_bgl],
            surface_format,
            sample_count,
        ),
        #[cfg(not(feature = "network"))]
        K::VectorEdges | K::VectorEdgesSelection => return None,
        K::ContourLabel => label_pipelines?.render_pipeline_cached(
            device,
            cache,
            transform_bgl,
            surface_format,
            sample_count,
        ),
    })
}
