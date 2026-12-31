//! The pipelines of one render target and the style sets and passes they hold.

use super::*;

/// Pipelines compiled against one render-target format. Axis is created with
/// the target; ordinary renderer use creates the other variants lazily, while
/// explicit full prewarm materializes every optional field before interaction.
pub(in crate::renderer) struct TargetPipelines {
    pub(in crate::renderer) shaders: data_render::ShaderModules,
    pub(in crate::renderer) axis: wgpu::RenderPipeline,
    /// The precise (unstyled) pipelines, indexed by [`PrecisePipeline`]
    /// (#341): each created by the first frame that needs it
    /// ([`create_precise_pipeline`]), or by the prewarm.
    pub(in crate::renderer) precise: [Option<wgpu::RenderPipeline>; PRECISE_PIPELINES],
    /// Each precise kind's variants for single-lane columns (#630), by
    /// [`data_render::SlotLanes`]: `precise` holds the pair layout.
    pub(in crate::renderer) precise_lanes: [data_render::LaneVariants; PRECISE_PIPELINES],
    /// A ternary chart's entries (`Config.ternary`), indexed by
    /// [`TernaryPipeline`]: the stroke (`vs_ternary`), the markers
    /// (`vs_ternary`, `vs_ternary_mapped`) and the picked ring
    /// (`vs_pick_ring_ternary`, `vs_pick_ring_ternary_mapped`), each the
    /// plain pipeline with the third component's vertex slot.
    pub(in crate::renderer) ternary: [Option<wgpu::RenderPipeline>; TERNARY_PIPELINES],
    /// The ternary kinds' single-lane variants, as `precise_lanes`.
    pub(in crate::renderer) ternary_lanes: [data_render::LaneVariants; TERNARY_PIPELINES],
    /// The entries of a series on a genomic axis (#645), indexed by
    /// [`GenomicPipeline`]: the markers and picked rings, plain and mapped,
    /// each the plain pipeline with the segment columns' slots and the
    /// start table in group 0. Empty without the `genomic` feature.
    pub(in crate::renderer) genomic: [Option<wgpu::RenderPipeline>; GENOMIC_PIPELINES],
    /// The genomic kinds' single-lane variants, as `precise_lanes`.
    pub(in crate::renderer) genomic_lanes: [data_render::LaneVariants; GENOMIC_PIPELINES],
    /// The highlight ring entries (#651), indexed by [`HighlightPipeline`]:
    /// the rings of the rows a series highlights, one instanced draw per
    /// series. Created by the first frame that draws a highlight; never
    /// prewarmed.
    pub(in crate::renderer) highlight: [Option<wgpu::RenderPipeline>; HIGHLIGHT_PIPELINES],
    /// A ribbon series' pipelines (#649), indexed by [`RibbonPipeline`]:
    /// the links and the picked link, plain and genomic. Each is created
    /// by the first frame that draws it; never prewarmed. Empty without
    /// the `ribbon` feature.
    pub(in crate::renderer) ribbon: [Option<wgpu::RenderPipeline>; RIBBON_PIPELINES],
    /// A 3D chart's scatter and line entries (#132), indexed by
    /// [`View3dPipeline`]: the depth-tested draws, their ID picks and the
    /// picked rings, each the plain pipeline with the height's vertex slot
    /// and the camera group.
    pub(in crate::renderer) view3d: [Option<wgpu::RenderPipeline>; VIEW3D_PIPELINES],
    /// The 3D kinds' single-lane variants, as `precise_lanes`.
    pub(in crate::renderer) view3d_lanes: [data_render::LaneVariants; VIEW3D_PIPELINES],
    /// A 3D chart's surface module and pipelines, indexed by
    /// [`data_render::surface_mesh::SurfacePass`]: the depth-tested draw in
    /// the panel composite, the picked patch in the live slot and the ID
    /// pick. Compiled only when a 3D chart is drawn.
    pub(in crate::renderer) surface_shader: Option<wgpu::ShaderModule>,
    pub(in crate::renderer) surface:
        [Option<wgpu::RenderPipeline>; data_render::surface_mesh::SurfacePass::ALL.len()],
    /// A triangle mesh series' module and pipelines (#210), indexed by
    /// [`data_render::tri_mesh::TriMeshPass`]: the fill and the contour
    /// strokes over the field's group 2. Compiled only when a mesh is drawn.
    pub(in crate::renderer) tri_mesh_shader: Option<wgpu::ShaderModule>,
    pub(in crate::renderer) tri_mesh:
        [Option<wgpu::RenderPipeline>; data_render::tri_mesh::TriMeshPass::ALL.len()],
    /// A triangle mesh's surface pipelines on a 3D chart (#210), indexed by
    /// [`data_render::surface_mesh::SurfacePass`] as `surface` is: the
    /// surface passes from the mesh surface module
    /// (`TRI_SURFACE_SHADER`), the floor passes from the mesh module.
    /// Compiled only when a 3D chart draws a mesh.
    pub(in crate::renderer) tri_surface_shader: Option<wgpu::ShaderModule>,
    pub(in crate::renderer) tri_surface:
        [Option<wgpu::RenderPipeline>; data_render::surface_mesh::SurfacePass::ALL.len()],
    /// A molecule series' module (#560) and its two pipelines, indexed by
    /// [`data_render::molecule::MoleculePass`]: the atoms and bonds in the
    /// panel composite and the picked atom or bond in the live highlight
    /// slot. Compiled only when a 3D panel draws a molecule; never
    /// prewarmed.
    pub(in crate::renderer) molecule_shader: Option<wgpu::ShaderModule>,
    pub(in crate::renderer) molecule:
        [Option<wgpu::RenderPipeline>; data_render::molecule::MoleculePass::ALL.len()],
    /// A cartoon series' module (#562) and its two pipelines, indexed by
    /// [`data_render::cartoon::CartoonPass`]: the residues in the panel
    /// composite and the picked residue in the live highlight slot.
    /// Compiled only when a 3D panel draws a cartoon; never prewarmed.
    pub(in crate::renderer) cartoon_shader: Option<wgpu::ShaderModule>,
    pub(in crate::renderer) cartoon:
        [Option<wgpu::RenderPipeline>; data_render::cartoon::CartoonPass::ALL.len()],
    /// The cartoon grid's fixed index buffer, created with the module.
    pub(in crate::renderer) cartoon_indices: Option<wgpu::Buffer>,
    /// A 3D panel's lighting post pass (#564): outlines and ambient
    /// occlusion, its module, layout and one pipeline for this target.
    /// Compiled only when a 3D panel turns either on; never prewarmed.
    pub(in crate::renderer) lighting: Option<data_render::lighting::LightingPipeline>,
    /// The annotation layer's marks (#603) for this target: compiled by the
    /// first frame that draws an annotation on it; never prewarmed.
    pub(in crate::renderer) marks: Option<wgpu::RenderPipeline>,
    /// A ternary series' region fill: the module and its stencil and cover
    /// pipelines, indexed by
    /// [`data_render::ternary_region::TernaryRegionPass`], drawn into the
    /// panel composite's stencil attachment. Compiled only when a ternary
    /// chart with a region fill is drawn.
    pub(in crate::renderer) ternary_region_shader: Option<wgpu::ShaderModule>,
    pub(in crate::renderer) ternary_region:
        [Option<wgpu::RenderPipeline>; data_render::ternary_region::TernaryRegionPass::ALL.len()],
    /// The ring-start scan the region draw and pick read (#49), from the
    /// same module.
    pub(in crate::renderer) ternary_region_scan:
        Option<data_render::ternary_region::RingScanPipelines>,
    /// A polygon series' fill and picked highlight (#650): the module and
    /// its pipelines, indexed by [`data_render::polygon::PolygonPass`].
    /// Compiled only when a polygon series is drawn.
    pub(in crate::renderer) polygon_shader: Option<wgpu::ShaderModule>,
    /// A fish series' module (#674), compiled only when a fish series is
    /// drawn; its pipelines are the fish slots of `polygon`.
    pub(in crate::renderer) fish_shader: Option<wgpu::ShaderModule>,
    pub(in crate::renderer) polygon:
        [Option<wgpu::RenderPipeline>; data_render::polygon::PolygonPass::SLOTS],
    /// The polygon edge index build every indexed polygon draw records
    /// first, from the same module; compiled with the first indexed
    /// polygon pipeline.
    pub(in crate::renderer) polygon_index: Option<data_render::polygon::PolygonIndexPipelines>,
    /// The histogram envelope's fill and scan, created with the first
    /// precise or mapped histogram.
    pub(in crate::renderer) bar_envelope: Option<data_render::bar_envelope::Pipelines>,
    /// The stacked category-bar fit's reduction (#466), from the bar
    /// module: created by the first fit of a stacked group or by the full
    /// prewarm, never by a draw.
    pub(in crate::renderer) category_stack_fit: Option<data_render::CategoryStackFit>,
    /// The radial chart's pipelines for this target's format and sample
    /// count (#512, #572): created by the first radial chart that needs them
    /// ([`Renderer::ensure_radial_pipelines`]), never by the prewarm.
    #[cfg(feature = "radial")]
    pub(in crate::renderer) radial: Option<crate::radial::RadialPipelines>,
    /// The map chart's pipelines (#699), created by the first map chart
    /// ([`Renderer::ensure_map_pipelines`]), never by the prewarm.
    #[cfg(feature = "map")]
    pub(in crate::renderer) map: Option<crate::map::MapPipelines>,
    pub(in crate::renderer) sample_count: u32,
    pub(in crate::renderer) styled: HashMap<StyleKey, StyleSet>,
    /// The coverage pipelines of a line drawn as one shape (#1028) a layer
    /// asked for before they were created: bits 0-3 the plain strokes' by
    /// channel, bits 4-7 the ternary strokes' (any of them with the
    /// composite). They are created on the first frame that draws such a
    /// line, by
    /// [`Self::ensure_missed_lanes`], and its layers built again, as a
    /// missed lane variant is.
    pub(in crate::renderer) coverage_missed: std::sync::atomic::AtomicU8,
    /// Every line keeps its pieces' own blending, with no coverage pass
    /// (#1028): set by a vector export that writes its data as marks, which
    /// never draws its lines, so it creates no coverage pipeline or target;
    /// and by tests, so a cached display compares with the direct draw,
    /// which draws in the host's pass and so has no coverage pass, and a
    /// vector export with the PNG drawn the way it writes lines.
    pub(in crate::renderer) line_shapes_off: bool,
}

/// The coverage strokes of a line drawn as one shape (#1028), by channel of
/// the coverage target: four lines share one coverage pass.
const PRECISE_COVERAGE: [PrecisePipeline; 4] = [
    PrecisePipeline::LineCoverage,
    PrecisePipeline::LineCoverageG,
    PrecisePipeline::LineCoverageB,
    PrecisePipeline::LineCoverageA,
];
const TERNARY_COVERAGE: [TernaryPipeline; 4] = [
    TernaryPipeline::LineCoverage,
    TernaryPipeline::LineCoverageG,
    TernaryPipeline::LineCoverageB,
    TernaryPipeline::LineCoverageA,
];

/// A pipeline kind with its lane variants (#630): what a layer builder
/// resolves once it knows the columns its slots bind.
#[derive(Clone, Copy)]
pub(in crate::renderer) struct LaneRef<'p> {
    pub(in crate::renderer) pairs: &'p wgpu::RenderPipeline,
    pub(in crate::renderer) variants: &'p data_render::LaneVariants,
}

impl<'p> LaneRef<'p> {
    /// The pipeline for `lanes`: the pair pipeline, or its variant once
    /// created (`None`, and recorded as missed, before).
    pub(in crate::renderer) fn get(
        self,
        lanes: data_render::SlotLanes,
    ) -> Option<&'p wgpu::RenderPipeline> {
        if lanes == data_render::SlotLanes::PAIRS {
            Some(self.pairs)
        } else {
            self.variants.get(lanes)
        }
    }
}

/// `layer`, built over the pair pipeline of `pipeline`, with the variant
/// its slots' lanes need (#630); `None` when that variant is not created
/// yet: the miss is recorded and the caller builds the layers again after
/// `TargetPipelines::ensure_missed_lanes`.
pub(in crate::renderer) fn with_lanes<'p, L>(
    mut layer: L,
    pipeline: LaneRef<'p>,
    lanes: impl FnOnce(&L) -> data_render::SlotLanes,
    set: impl FnOnce(&mut L, &'p wgpu::RenderPipeline),
) -> Option<L> {
    let variant = pipeline.get(lanes(&layer))?;
    set(&mut layer, variant);
    Some(layer)
}

/// Whether `item` is a 3D panel that draws a molecule series (#560).
pub(in crate::renderer) fn draws_molecule(item: &PanelDraw<'_>) -> bool {
    item.chart_config.view_3d().is_some()
        && item
            .series
            .iter()
            .any(|series| series.config.render_type.molecule().is_some())
}

/// Whether polygon pass `pass` is drawn for `item` (#650): the fill
/// wherever the panel draws a polygon series (precise mode only), the
/// highlight only when the panel's visible selection names one of its
/// polygons or one of its polygon series highlights a row set (#651); the
/// fish passes the same for a fish series and its clones (#674).
pub(in crate::renderer) fn draws_polygon_pass(
    item: &PanelDraw<'_>,
    pass: data_render::polygon::PolygonPass,
) -> bool {
    let polygons = |series_id: Option<&str>| {
        item.series.iter().any(|series| {
            effective_series_primitives(&item.chart_config.draw_style, &series.config.render_type)
                .polygon
                && series.config.render_type.fish().is_some() == pass.is_fish()
                && series_id.is_none_or(|id| series.config.series_id == id)
        })
    };
    if !pass.is_selection() {
        return polygons(None);
    }
    let visible = item
        .chart_config
        .picked_data
        .as_ref()
        .is_none_or(|selection| selection.visible);
    // A row set's highlight (#651) draws through the same entry.
    let highlighted = visible
        && item.series.iter().any(|series| {
            series.config.highlight_rows.is_some()
                && polygons(Some(series.config.series_id.as_str()))
        });
    highlighted
        || item
            .chart_config
            .picked_data
            .as_ref()
            .filter(|selection| selection.visible)
            .is_some_and(|selection| {
                selection.refs.iter().any(|picked| {
                    matches!(picked, crate::config::PickedDataRef::Polygon { .. })
                        && polygons(Some(picked.series_id()))
                })
            })
}

/// Whether molecule pass `pass` is drawn for `item` (#560): the atoms and
/// bonds wherever a 3D panel draws a molecule, the picked pass only when
/// its visible selection names one of its molecules' atoms or bonds.
pub(in crate::renderer) fn draws_molecule_pass(
    item: &PanelDraw<'_>,
    pass: data_render::molecule::MoleculePass,
) -> bool {
    use data_render::molecule::MoleculePass;
    if !draws_molecule(item) {
        return false;
    }
    let picked = || {
        item.chart_config
            .picked_data
            .as_ref()
            .filter(|selection| selection.visible)
            .is_some_and(|selection| {
                selection.refs.iter().any(|picked| {
                    matches!(
                        picked,
                        crate::config::PickedDataRef::Point { .. }
                            | crate::config::PickedDataRef::MoleculeBond { .. }
                    ) && item.series.iter().any(|series| {
                        series.config.render_type.molecule().is_some()
                            && series.config.series_id == picked.series_id()
                    })
                })
            })
    };
    // A series that highlights rows draws them through the picked pass
    // (#651).
    let highlighted = || {
        item.chart_config
            .picked_data
            .as_ref()
            .is_none_or(|selection| selection.visible)
            && item.series.iter().any(|series| {
                series.config.render_type.molecule().is_some()
                    && series.config.highlight_rows.is_some()
            })
    };
    match pass {
        MoleculePass::Draw => true,
        MoleculePass::Picked => picked() || highlighted(),
    }
}

/// Whether `item` is a 3D panel that draws a cartoon series (#562).
pub(in crate::renderer) fn draws_cartoon(item: &PanelDraw<'_>) -> bool {
    item.chart_config.view_3d().is_some()
        && item
            .series
            .iter()
            .any(|series| series.config.render_type.cartoon().is_some())
}

/// Whether cartoon pass `pass` is drawn for `item` (#562): the residues
/// wherever a 3D panel draws a cartoon, the picked pass only when its
/// visible selection names a residue of one of its cartoons.
pub(in crate::renderer) fn draws_cartoon_pass(
    item: &PanelDraw<'_>,
    pass: data_render::cartoon::CartoonPass,
) -> bool {
    use data_render::cartoon::CartoonPass;
    if !draws_cartoon(item) {
        return false;
    }
    let picked = || {
        item.chart_config
            .picked_data
            .as_ref()
            .filter(|selection| selection.visible)
            .is_some_and(|selection| {
                selection.refs.iter().any(|picked| {
                    matches!(picked, crate::config::PickedDataRef::Point { .. })
                        && item.series.iter().any(|series| {
                            series.config.render_type.cartoon().is_some()
                                && series.config.series_id == picked.series_id()
                        })
                })
            })
    };
    // A series that highlights rows draws them through the picked pass
    // (#651).
    let highlighted = || {
        item.chart_config
            .picked_data
            .as_ref()
            .is_none_or(|selection| selection.visible)
            && item.series.iter().any(|series| {
                series.config.render_type.cartoon().is_some()
                    && series.config.highlight_rows.is_some()
            })
    };
    match pass {
        CartoonPass::Draw => true,
        CartoonPass::Picked => picked() || highlighted(),
    }
}

/// Whether `item` is a 3D panel with outlines or ambient occlusion on
/// (#564), drawing at least one series.
pub(in crate::renderer) fn draws_lighting(item: &PanelDraw<'_>) -> bool {
    !item.series.is_empty()
        && item
            .chart_config
            .view_3d()
            .is_some_and(|view| view.outline.is_some() || view.ambient_occlusion.is_some())
}

impl TargetPipelines {
    /// Compile the lighting post pass (#564) when a 3D panel among `items`
    /// turns outlines or ambient occlusion on.
    pub(in crate::renderer) fn ensure_lighting_pipeline(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
    ) {
        if items.iter().any(draws_lighting) {
            self.ensure_lighting(device, cache, surface_format);
        }
    }

    /// Compile the annotation marks pipeline (#603) when a view among
    /// `items` draws marks.
    pub(in crate::renderer) fn ensure_mark_pipeline(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bindings: &crate::annotation_marks::MarkBindings,
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
    ) {
        if items
            .iter()
            .any(|item| item.view.annotation_marks.draws_any())
        {
            self.ensure_marks(device, cache, bindings, surface_format);
        }
    }

    /// Compile the annotation marks pipeline (#603) for this target, once.
    pub(in crate::renderer) fn ensure_marks(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bindings: &crate::annotation_marks::MarkBindings,
        surface_format: wgpu::TextureFormat,
    ) {
        if self.marks.is_none() {
            self.marks = Some(crate::annotation_marks::create_mark_pipeline(
                device,
                cache,
                bindings,
                surface_format,
                self.sample_count,
            ));
        }
    }

    /// Compile the lighting post pass (#564) for this target, once.
    pub(in crate::renderer) fn ensure_lighting(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        surface_format: wgpu::TextureFormat,
    ) {
        if self.lighting.is_none() {
            self.lighting = Some(data_render::lighting::LightingPipeline::new(
                device,
                cache,
                surface_format,
                self.sample_count,
            ));
        }
    }

    /// The precise pipeline `kind`, when it has been created.
    pub(in crate::renderer) fn precise(
        &self,
        kind: PrecisePipeline,
    ) -> Option<&wgpu::RenderPipeline> {
        self.precise[kind as usize].as_ref()
    }

    /// The precise pipeline `kind` for the slot lanes `lanes` (#630): the
    /// kind's own pipeline for pairs, its variant otherwise (`None`, and
    /// recorded as missed, until a frame has created it).
    pub(in crate::renderer) fn precise_lanes(&self, kind: PrecisePipeline) -> Option<LaneRef<'_>> {
        self.precise(kind).map(|pairs| LaneRef {
            pairs,
            variants: &self.precise_lanes[kind as usize],
        })
    }

    /// The ternary pipeline `kind` with its lane variants (#630).
    pub(in crate::renderer) fn ternary_lanes(&self, kind: TernaryPipeline) -> Option<LaneRef<'_>> {
        self.ternary[kind as usize].as_ref().map(|pairs| LaneRef {
            pairs,
            variants: &self.ternary_lanes[kind as usize],
        })
    }

    /// The genomic pipeline `kind` with its lane variants (#645).
    pub(in crate::renderer) fn genomic_lanes(&self, kind: GenomicPipeline) -> Option<LaneRef<'_>> {
        self.genomic[kind as usize].as_ref().map(|pairs| LaneRef {
            pairs,
            variants: &self.genomic_lanes[kind as usize],
        })
    }

    /// The 3D pipeline `kind` with its lane variants (#630).
    pub(in crate::renderer) fn view3d_lanes(&self, kind: View3dPipeline) -> Option<LaneRef<'_>> {
        self.view3d[kind as usize].as_ref().map(|pairs| LaneRef {
            pairs,
            variants: &self.view3d_lanes[kind as usize],
        })
    }

    /// Whether a frame asked for a lane variant that is not created yet
    /// (#630): its layers are built again after
    /// [`Self::ensure_missed_lanes`].
    pub(in crate::renderer) fn has_missed_lanes(&self) -> bool {
        self.precise_lanes
            .iter()
            .any(data_render::LaneVariants::has_missed)
            || self
                .ternary_lanes
                .iter()
                .any(data_render::LaneVariants::has_missed)
            || self
                .view3d_lanes
                .iter()
                .any(data_render::LaneVariants::has_missed)
            || self
                .genomic_lanes
                .iter()
                .any(data_render::LaneVariants::has_missed)
            || self.styled.values().any(StyleSet::has_missed_lanes)
            || self
                .coverage_missed
                .load(std::sync::atomic::Ordering::Relaxed)
                != 0
    }

    /// The coverage strokes, one per channel of the coverage target (the
    /// ternary ones for a ternary stroke), and the composite of a line
    /// drawn as one shape (#1028), or `None` with the miss recorded when
    /// they are not created yet.
    pub(in crate::renderer) fn line_coverage(
        &self,
        ternary: bool,
    ) -> Option<([Option<LaneRef<'_>>; 4], &wgpu::RenderPipeline)> {
        if self.line_shapes_off {
            return None;
        }
        let strokes = [0, 1, 2, 3].map(|channel| self.coverage_stroke(ternary, channel));
        let found = strokes[0]
            .is_some()
            .then_some(strokes)
            .zip(self.precise(PrecisePipeline::LineCoverageComposite));
        if found.is_none() {
            self.want_line_coverage(1, ternary);
        }
        found
    }

    /// The coverage stroke of `channel` (#1028), when created.
    fn coverage_stroke(&self, ternary: bool, channel: usize) -> Option<LaneRef<'_>> {
        if ternary {
            self.ternary_lanes(TERNARY_COVERAGE[channel])
        } else {
            self.precise_lanes(PRECISE_COVERAGE[channel])
        }
    }

    /// Record that a panel draws `lines` lines as shapes (#1028): the
    /// coverage strokes of its first `min(lines, 4)` channels not created
    /// yet are missed, so a chart with one such line creates one stroke,
    /// and the composite. The miss bits are the plain channels (bits 0-3)
    /// and the ternary ones (bits 4-7).
    pub(in crate::renderer) fn want_line_coverage(&self, lines: usize, ternary: bool) {
        let mut bits = 0u8;
        // The composite comes with the first channel's stroke.
        for channel in 0..lines.min(4) {
            if self.coverage_stroke(ternary, channel).is_none() {
                bits |= 1 << (channel + if ternary { 4 } else { 0 });
            }
        }
        if bits != 0 {
            self.coverage_missed
                .fetch_or(bits, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The lane variants created, every kind and style set together.
    #[cfg(test)]
    pub(in crate::renderer) fn lane_variant_count(&self) -> usize {
        self.precise_lanes
            .iter()
            .map(data_render::LaneVariants::len)
            .sum::<usize>()
            + self
                .ternary_lanes
                .iter()
                .map(data_render::LaneVariants::len)
                .sum::<usize>()
            + self
                .view3d_lanes
                .iter()
                .map(data_render::LaneVariants::len)
                .sum::<usize>()
            + self
                .genomic_lanes
                .iter()
                .map(data_render::LaneVariants::len)
                .sum::<usize>()
            + self
                .styled
                .values()
                .map(StyleSet::lane_variant_count)
                .sum::<usize>()
    }

    /// Create every lane variant a frame missed (#630), as
    /// [`Self::ensure_precise`] creates a kind. Returns whether it created
    /// any.
    pub(in crate::renderer) fn ensure_missed_lanes(
        &mut self,
        layouts: &PreciseLayouts<'_>,
        view3d_bgls: [&wgpu::BindGroupLayout; 6],
    ) -> bool {
        let mut created = false;
        for kind in PrecisePipeline::ALL {
            let missed = self.precise_lanes[kind as usize].take_missed();
            for lanes in missed {
                if let Some(pipeline) = create_precise_pipeline(
                    kind,
                    layouts,
                    &mut self.shaders,
                    self.sample_count,
                    lanes,
                ) {
                    self.precise_lanes[kind as usize].insert(lanes, pipeline);
                    created = true;
                }
            }
        }
        for kind in TernaryPipeline::ALL {
            let missed = self.ternary_lanes[kind as usize].take_missed();
            for lanes in missed {
                let pipeline = create_ternary_pipeline(
                    kind,
                    layouts.device,
                    layouts.cache,
                    &mut self.shaders,
                    layouts.ternary(),
                    layouts.surface_format,
                    self.sample_count,
                    lanes,
                );
                self.ternary_lanes[kind as usize].insert(lanes, pipeline);
                created = true;
            }
        }
        #[cfg(feature = "genomic")]
        for kind in GenomicPipeline::ALL {
            let missed = self.genomic_lanes[kind as usize].take_missed();
            for lanes in missed {
                let pipeline = create_genomic_pipeline(
                    kind,
                    layouts.device,
                    layouts.cache,
                    &mut self.shaders,
                    layouts.genomic(),
                    layouts.surface_format,
                    self.sample_count,
                    lanes,
                );
                self.genomic_lanes[kind as usize].insert(lanes, pipeline);
                created = true;
            }
        }
        for kind in View3dPipeline::ALL {
            let missed = self.view3d_lanes[kind as usize].take_missed();
            for lanes in missed {
                let pipeline = create_view3d_pipeline(
                    kind,
                    layouts.device,
                    layouts.cache,
                    &mut self.shaders,
                    view3d_bgls,
                    layouts.surface_format,
                    self.sample_count,
                    lanes,
                );
                self.view3d_lanes[kind as usize].insert(lanes, pipeline);
                created = true;
            }
        }
        let coverage = std::mem::take(self.coverage_missed.get_mut());
        if coverage != 0 {
            // Only the channels a panel asked for (#1028).
            let wanted = PRECISE_COVERAGE
                .iter()
                .enumerate()
                .map(|(channel, &kind)| (kind, coverage & (1 << channel) != 0))
                .chain([(PrecisePipeline::LineCoverageComposite, true)]);
            for (kind, wanted) in wanted {
                if wanted && self.precise[kind as usize].is_none() {
                    self.ensure_precise(kind, layouts);
                    created |= self.precise[kind as usize].is_some();
                }
            }
            for (channel, kind) in TERNARY_COVERAGE.into_iter().enumerate() {
                if coverage & (1 << (channel + 4)) != 0 && self.ternary[kind as usize].is_none() {
                    self.ensure_ternary(kind, layouts);
                    created = true;
                }
            }
        }
        let sample_count = self.sample_count;
        for set in self.styled.values_mut() {
            // A style set creates every variant it missed.
            created |= set.has_missed_lanes();
            set.ensure_missed_lanes(&mut self.shaders, layouts, sample_count);
        }
        created
    }

    /// Create the lane variant `lanes` of the precise pipeline `kind` when
    /// it is missing (#630), as [`Self::ensure_missed_lanes`] creates one.
    pub(in crate::renderer) fn ensure_precise_lanes(
        &mut self,
        kind: PrecisePipeline,
        lanes: data_render::SlotLanes,
        layouts: &PreciseLayouts<'_>,
    ) {
        if self.precise_lanes[kind as usize].contains(lanes) {
            return;
        }
        if let Some(pipeline) =
            create_precise_pipeline(kind, layouts, &mut self.shaders, self.sample_count, lanes)
        {
            self.precise_lanes[kind as usize].insert(lanes, pipeline);
        }
    }

    /// Create the precise pipeline `kind` when it is missing and `layouts`
    /// can build it (#341).
    pub(in crate::renderer) fn ensure_precise(
        &mut self,
        kind: PrecisePipeline,
        layouts: &PreciseLayouts<'_>,
    ) {
        if self.precise[kind as usize].is_none() {
            self.precise[kind as usize] = create_precise_pipeline(
                kind,
                layouts,
                &mut self.shaders,
                self.sample_count,
                data_render::SlotLanes::PAIRS,
            );
        }
    }

    /// Create the histogram envelope's pipelines when they are missing.
    #[cfg(feature = "bar")]
    pub(in crate::renderer) fn ensure_bar_envelope(&mut self, layouts: &PreciseLayouts<'_>) {
        if self.bar_envelope.is_none() {
            self.bar_envelope = Some(data_render::bar_envelope::Pipelines::new(
                layouts.device,
                layouts.cache,
                self.shaders.bar(),
                layouts.transform_bgl,
                layouts.style_bgl,
                layouts.per_point_style_map_bgl,
                layouts.surface_format,
                self.sample_count,
            ));
        }
    }

    /// Create the stacked category-bar fit's reduction when it is missing
    /// (#466): the bar module's `reduce_category_stacks` entry.
    pub(in crate::renderer) fn ensure_category_stack_fit(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
    ) {
        if self.category_stack_fit.is_none() {
            self.category_stack_fit = Some(data_render::CategoryStackFit::new(
                device,
                cache,
                self.shaders.bar(),
            ));
        }
    }

    /// Create the ternary entry `kind` when it is missing.
    pub(in crate::renderer) fn ensure_ternary(
        &mut self,
        kind: TernaryPipeline,
        layouts: &PreciseLayouts<'_>,
    ) {
        if self.ternary[kind as usize].is_none() {
            self.ternary[kind as usize] = Some(create_ternary_pipeline(
                kind,
                layouts.device,
                layouts.cache,
                &mut self.shaders,
                layouts.ternary(),
                layouts.surface_format,
                self.sample_count,
                data_render::SlotLanes::PAIRS,
            ));
        }
    }

    /// Create the ribbon pipeline `kind` when it is missing (#649);
    /// nothing without the `ribbon` feature, which draws no ribbon.
    #[cfg_attr(not(feature = "ribbon"), allow(unused_variables))]
    pub(in crate::renderer) fn ensure_ribbon(
        &mut self,
        kind: RibbonPipeline,
        layouts: &PreciseLayouts<'_>,
    ) {
        #[cfg(feature = "ribbon")]
        if self.ribbon[kind as usize].is_none() {
            self.ribbon[kind as usize] = create_ribbon_pipeline(
                kind,
                layouts.device,
                layouts.cache,
                &mut self.shaders,
                layouts.ribbon(),
                layouts.surface_format,
                self.sample_count,
            );
        }
    }

    /// Create the genomic entry `kind` when it is missing (#645); nothing
    /// without the `genomic` feature, which draws no genomic chart.
    #[cfg_attr(not(feature = "genomic"), allow(unused_variables))]
    pub(in crate::renderer) fn ensure_genomic(
        &mut self,
        kind: GenomicPipeline,
        layouts: &PreciseLayouts<'_>,
    ) {
        #[cfg(feature = "genomic")]
        if self.genomic[kind as usize].is_none() {
            self.genomic[kind as usize] = Some(create_genomic_pipeline(
                kind,
                layouts.device,
                layouts.cache,
                &mut self.shaders,
                layouts.genomic(),
                layouts.surface_format,
                self.sample_count,
                data_render::SlotLanes::PAIRS,
            ));
        }
    }

    /// Create the highlight entry `kind` when it is missing (#651), over
    /// the layouts [`create_highlight_pipeline`] takes.
    pub(in crate::renderer) fn ensure_highlight(
        &mut self,
        kind: HighlightPipeline,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        layouts: [&wgpu::BindGroupLayout; 5],
        surface_format: wgpu::TextureFormat,
    ) {
        if self.highlight[kind as usize].is_none() {
            self.highlight[kind as usize] = create_highlight_pipeline(
                kind,
                device,
                cache,
                &mut self.shaders,
                layouts,
                surface_format,
                self.sample_count,
            );
        }
    }

    /// Prepare-phase ensure (`&mut`): compile and cache the pipeline set of
    /// every style that `items` draw with and the cache doesn't hold yet.
    /// Run before pass recording so the draw phase (`&self`) only looks up.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn ensure_styles_for_items(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        queue: &wgpu::Queue,
        transform_bgl: &wgpu::BindGroupLayout,
        style_bgl: &wgpu::BindGroupLayout,
        star_data_bgl: &wgpu::BindGroupLayout,
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
    ) {
        for item in items {
            let Some(v) = style_variant(&item.chart_config.draw_style) else {
                continue;
            };
            self.styled.entry(v.key).or_insert_with(|| {
                create_style_set(
                    v.key,
                    device,
                    cache,
                    queue,
                    &mut self.shaders,
                    transform_bgl,
                    style_bgl,
                    star_data_bgl,
                    surface_format,
                    self.sample_count,
                )
            });
        }
    }

    /// Compile the surface module and its three pipelines when a 3D chart
    /// among `items` draws a heatmap as a surface (`Config.view_3d`). The
    /// draw and the picked patch target this set's format and sample count;
    /// the ID pick its own one-sample `Rgba32Uint`.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn ensure_surface_pipelines(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        transform_bgl: &wgpu::BindGroupLayout,
        style_bgl: &wgpu::BindGroupLayout,
        field_bgl: &wgpu::BindGroupLayout,
        surface_bgl: &wgpu::BindGroupLayout,
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
    ) {
        let on_3d = |draws: fn(&crate::data_config::DataRenderType) -> bool| {
            items.iter().any(|item| {
                item.chart_config.view_3d().is_some()
                    && item
                        .series
                        .iter()
                        .any(|series| draws(&series.config.render_type))
            })
        };
        if on_3d(|rt| draws_surface(rt) || draws_floor(rt)) {
            for pass in data_render::surface_mesh::SurfacePass::ALL {
                self.ensure_surface_pass(
                    device,
                    cache,
                    [transform_bgl, style_bgl, field_bgl, surface_bgl],
                    surface_format,
                    pass,
                );
            }
        }
        // A triangle mesh on a 3D chart (#210): its surface and its floor
        // contours, from the mesh surface module and the mesh module.
        if on_3d(|rt| draws_mesh_surface(rt) || draws_mesh_floor(rt)) {
            for pass in data_render::surface_mesh::SurfacePass::ALL {
                self.ensure_tri_surface_pass(
                    device,
                    cache,
                    [transform_bgl, style_bgl, field_bgl, surface_bgl],
                    surface_format,
                    pass,
                );
            }
        }
    }

    /// Compile the molecule modules and the molecule pipelines (#560) a 3D
    /// panel among `items` draws: the atoms and bonds of a molecule series,
    /// and the picked atom or bond of its selection; `bgls` are the
    /// transform, style, molecule data and camera layouts.
    pub(in crate::renderer) fn ensure_molecule_pipelines(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bgls: [&wgpu::BindGroupLayout; 4],
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
    ) {
        for pass in data_render::molecule::MoleculePass::ALL {
            if items.iter().any(|item| draws_molecule_pass(item, pass)) {
                self.ensure_molecule_pass(device, cache, bgls, surface_format, pass);
            }
        }
    }

    /// Compile the molecule pipeline `pass` (#560), and its module first.
    pub(in crate::renderer) fn ensure_molecule_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bgls: [&wgpu::BindGroupLayout; 4],
        surface_format: wgpu::TextureFormat,
        pass: data_render::molecule::MoleculePass,
    ) {
        if self.molecule[pass as usize].is_some() {
            return;
        }
        let set = self.shaders.set;
        let shader = self.molecule_shader.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some(pass.module_label()),
                    source: wgpu::ShaderSource::Wgsl(pass.source(set).into()),
                },
            )
        });
        self.molecule[pass as usize] = Some(data_render::molecule::create_molecule_pipeline(
            device,
            cache,
            shader,
            bgls,
            surface_format,
            self.sample_count,
            pass,
        ));
    }

    /// Compile the cartoon module and the cartoon pipelines (#562) a 3D
    /// panel among `items` draws: the residues of a cartoon series, and the
    /// picked residue of its selection; `bgls` are the transform, style,
    /// molecule data and camera layouts.
    pub(in crate::renderer) fn ensure_cartoon_pipelines(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bgls: [&wgpu::BindGroupLayout; 4],
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
    ) {
        for pass in data_render::cartoon::CartoonPass::ALL {
            if items.iter().any(|item| draws_cartoon_pass(item, pass)) {
                self.ensure_cartoon_pass(device, cache, bgls, surface_format, pass);
            }
        }
    }

    /// Compile the cartoon pipeline `pass` (#562), and its module first.
    pub(in crate::renderer) fn ensure_cartoon_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bgls: [&wgpu::BindGroupLayout; 4],
        surface_format: wgpu::TextureFormat,
        pass: data_render::cartoon::CartoonPass,
    ) {
        if self.cartoon[pass as usize].is_some() {
            return;
        }
        if self.cartoon_indices.is_none() {
            self.cartoon_indices = data_render::cartoon::create_cartoon_index_buffer(device);
        }
        let set = self.shaders.set;
        let shader = self.cartoon_shader.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some(pass.module_label()),
                    source: wgpu::ShaderSource::Wgsl(pass.source(set).into()),
                },
            )
        });
        self.cartoon[pass as usize] = Some(data_render::cartoon::create_cartoon_pipeline(
            device,
            cache,
            shader,
            bgls,
            surface_format,
            self.sample_count,
            pass,
        ));
    }

    /// Compile the ternary region module and its two pipelines when a
    /// ternary chart among `items` draws a series with a region fill.
    pub(in crate::renderer) fn ensure_ternary_region_pipelines(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        transform_bgl: &wgpu::BindGroupLayout,
        region_bgl: &wgpu::BindGroupLayout,
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
    ) {
        let needed = items.iter().any(|item| {
            item.chart_config.ternary().is_some()
                && item
                    .series
                    .iter()
                    .any(|series| series.config.render_type.ternary_region().is_some())
        });
        if !needed {
            return;
        }
        for pass in data_render::ternary_region::TernaryRegionPass::ALL {
            self.ensure_ternary_region_pass(
                device,
                cache,
                transform_bgl,
                region_bgl,
                surface_format,
                pass,
            );
        }
        self.ensure_ternary_region_scan(device, cache);
    }

    /// The region module's shader, compiled once.
    pub(super) fn ternary_region_module(&mut self, device: &wgpu::Device) -> &wgpu::ShaderModule {
        let variant = self.shaders.set;
        self.ternary_region_shader.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy ternary region shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        data_render::ternary_region::TERNARY_REGION_SHADER_BY_SET
                            .of(variant)
                            .source()
                            .into(),
                    ),
                },
            )
        })
    }

    /// Compile the ring-start scan when it is missing.
    pub(in crate::renderer) fn ensure_ternary_region_scan(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
    ) {
        if self.ternary_region_scan.is_some() {
            return;
        }
        let scan = data_render::ternary_region::create_ring_scan_pipelines(
            device,
            cache,
            self.ternary_region_module(device),
        );
        self.ternary_region_scan = Some(scan);
    }

    /// Compile the ternary region module and the one pipeline `pass` when
    /// they are missing.
    pub(in crate::renderer) fn ensure_ternary_region_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        transform_bgl: &wgpu::BindGroupLayout,
        region_bgl: &wgpu::BindGroupLayout,
        surface_format: wgpu::TextureFormat,
        pass: data_render::ternary_region::TernaryRegionPass,
    ) {
        if self.ternary_region[pass as usize].is_some() {
            return;
        }
        let sample_count = self.sample_count;
        let shader = self.ternary_region_module(device);
        let pipeline = Some(data_render::ternary_region::create_ternary_region_pipeline(
            device,
            cache,
            shader,
            transform_bgl,
            region_bgl,
            surface_format,
            sample_count,
            pass,
        ));
        self.ternary_region[pass as usize] = pipeline;
    }

    /// Compile the polygon pipelines a draw of `items` needs (#650): the
    /// fill for every planar chart with a polygon series, the highlight
    /// when one of them has a picked polygon; each indexed where
    /// `indexed` says the series has a polygon that can hold a run.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn ensure_polygon_pipelines(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        transform_bgl: &wgpu::BindGroupLayout,
        selection_bgl: &wgpu::BindGroupLayout,
        polygon_bgl: &wgpu::BindGroupLayout,
        surface_format: wgpu::TextureFormat,
        items: &[PanelDraw<'_>],
        indexed: impl Fn(&SeriesConfig) -> bool,
    ) {
        for item in items {
            for series in item.series {
                let single = PanelDraw {
                    view: item.view,
                    chart_config: item.chart_config,
                    series: std::slice::from_ref(series),
                    bar_slots: BarSlotScope::Panel,
                };
                for pass in data_render::polygon::PolygonPass::ALL {
                    if draws_polygon_pass(&single, pass) {
                        self.ensure_polygon_pass(
                            device,
                            cache,
                            [transform_bgl, selection_bgl, polygon_bgl],
                            surface_format,
                            pass,
                            indexed(series.config),
                        );
                    }
                }
            }
        }
    }

    /// Compile the polygon module and the one pipeline `pass` when they are
    /// missing.
    pub(in crate::renderer) fn ensure_polygon_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        [transform_bgl, selection_bgl, polygon_bgl]: [&wgpu::BindGroupLayout; 3],
        surface_format: wgpu::TextureFormat,
        pass: data_render::polygon::PolygonPass,
        indexed: bool,
    ) {
        // A fish pass has one pipeline and builds no edge index (#674).
        let indexed = indexed && !pass.is_fish();
        if self.polygon[pass.slot(indexed)].is_some() {
            return;
        }
        let variant = self.shaders.set;
        let sample_count = self.sample_count;
        #[cfg(feature = "hierarchy")]
        let shader = if pass.is_fish() {
            self.fish_shader
                .get_or_insert_with(|| data_render::polygon::fish_shader_module(device, variant))
        } else {
            self.polygon_shader
                .get_or_insert_with(|| data_render::polygon::shader_module(device, variant))
        };
        // Without the `hierarchy` feature no series draws a fish pass.
        #[cfg(not(feature = "hierarchy"))]
        let shader = self
            .polygon_shader
            .get_or_insert_with(|| data_render::polygon::shader_module(device, variant));
        if indexed && self.polygon_index.is_none() {
            self.polygon_index = Some(data_render::polygon::create_polygon_index_pipelines(
                device,
                cache,
                shader,
                transform_bgl,
            ));
        }
        self.polygon[pass.slot(indexed)] = Some(data_render::polygon::create_polygon_pipeline(
            device,
            cache,
            shader,
            transform_bgl,
            selection_bgl,
            polygon_bgl,
            surface_format,
            sample_count,
            pass,
            indexed,
        ));
    }

    /// Compile the one 3D point pipeline `kind` when it is missing (#132);
    /// `bgls` are the transform, style, style map, surface, combined value
    /// map and vector data layouts.
    pub(in crate::renderer) fn ensure_view3d_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bgls: [&wgpu::BindGroupLayout; 6],
        surface_format: wgpu::TextureFormat,
        kind: View3dPipeline,
    ) {
        if self.view3d[kind as usize].is_some() {
            return;
        }
        self.view3d[kind as usize] = Some(create_view3d_pipeline(
            kind,
            device,
            cache,
            &mut self.shaders,
            bgls,
            surface_format,
            self.sample_count,
            data_render::SlotLanes::PAIRS,
        ));
    }

    /// Compile the surface module and the one pipeline `pass` when they are
    /// missing; `bgls` are the transform, style, field and surface layouts.
    pub(in crate::renderer) fn ensure_surface_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bgls: [&wgpu::BindGroupLayout; 4],
        surface_format: wgpu::TextureFormat,
        pass: data_render::surface_mesh::SurfacePass,
    ) {
        let [transform_bgl, style_bgl, field_bgl, surface_bgl] = bgls;
        if self.surface[pass as usize].is_some() {
            return;
        }
        if pass.on_floor() {
            self.surface[pass as usize] = Some(data_render::surface_mesh::create_surface_pipeline(
                device,
                cache,
                self.shaders.field(),
                transform_bgl,
                style_bgl,
                field_bgl,
                surface_bgl,
                surface_format,
                self.sample_count,
                pass,
                data_render::surface_mesh::SurfaceInput::Grid,
            ));
            return;
        }
        let variant = self.shaders.set;
        let shader = self.surface_shader.get_or_insert_with(|| {
            crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy surface shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        data_render::surface_mesh::SURFACE_SHADER_BY_SET
                            .of(variant)
                            .source()
                            .into(),
                    ),
                },
            )
        });
        let slot = &mut self.surface[pass as usize];
        if slot.is_none() {
            *slot = Some(data_render::surface_mesh::create_surface_pipeline(
                device,
                cache,
                shader,
                transform_bgl,
                style_bgl,
                field_bgl,
                surface_bgl,
                surface_format,
                self.sample_count,
                pass,
                data_render::surface_mesh::SurfaceInput::Grid,
            ));
        }
    }

    /// One of a triangle mesh's surface pipelines (#210): the surface passes
    /// from the mesh surface module, the floor passes from the mesh module
    /// (`vs_tri_floor`), as [`Self::ensure_surface_pass`] builds a grid's.
    pub(in crate::renderer) fn ensure_tri_surface_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        bgls: [&wgpu::BindGroupLayout; 4],
        surface_format: wgpu::TextureFormat,
        pass: data_render::surface_mesh::SurfacePass,
    ) {
        let [transform_bgl, style_bgl, field_bgl, surface_bgl] = bgls;
        if self.tri_surface[pass as usize].is_some() {
            return;
        }
        let variant = self.shaders.set;
        let shader: &wgpu::ShaderModule = if pass.on_floor() {
            self.tri_mesh_shader
                .get_or_insert_with(|| data_render::tri_mesh::shader_module(device, variant))
        } else {
            self.tri_surface_shader.get_or_insert_with(|| {
                crate::gpu_compile::shader_module(
                    device,
                    wgpu::ShaderModuleDescriptor {
                        label: Some("figgy triangle surface shader"),
                        source: wgpu::ShaderSource::Wgsl(
                            data_render::surface_mesh::TRI_SURFACE_SHADER_BY_SET
                                .of(variant)
                                .source()
                                .into(),
                        ),
                    },
                )
            })
        };
        self.tri_surface[pass as usize] = Some(data_render::surface_mesh::create_surface_pipeline(
            device,
            cache,
            shader,
            transform_bgl,
            style_bgl,
            field_bgl,
            surface_bgl,
            surface_format,
            self.sample_count,
            pass,
            data_render::surface_mesh::SurfaceInput::Mesh,
        ));
    }

    /// Compile the triangle mesh pipeline of `pass` (#210), and the mesh
    /// module first when no mesh has been drawn yet.
    pub(in crate::renderer) fn ensure_tri_mesh_pass(
        &mut self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        [transform_bgl, style_bgl, field_bgl]: [&wgpu::BindGroupLayout; 3],
        surface_format: wgpu::TextureFormat,
        pass: data_render::tri_mesh::TriMeshPass,
    ) {
        if self.tri_mesh[pass as usize].is_some() {
            return;
        }
        let variant = self.shaders.set;
        let shader = self
            .tri_mesh_shader
            .get_or_insert_with(|| data_render::tri_mesh::shader_module(device, variant));
        self.tri_mesh[pass as usize] = Some(data_render::tri_mesh::create_tri_mesh_pipeline(
            device,
            cache,
            shader,
            transform_bgl,
            style_bgl,
            field_bgl,
            surface_format,
            self.sample_count,
            pass,
        ));
    }

    /// Draw-phase lookup: the cached set for the item's style, `None` for
    /// precise mode. A cache miss (impossible once the prepare phase ran)
    /// also yields `None` — callers then fall back to the precise pipelines
    /// instead of panicking.
    pub(in crate::renderer) fn style_set(&self, style: &DrawStyle) -> Option<&StyleSet> {
        style_variant(style).and_then(|v| self.styled.get(&v.key))
    }
}
