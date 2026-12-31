//! Series preparation for a frame: PrepareContext, the per-kind scratch
//! caches it fills (field, value map, vector, contour and arc prefix) and
//! their signatures. #46 splits this per data kind into data_render/.

mod arc;
mod cartoon;
mod contour;
pub(in crate::renderer) mod energy_levels;
mod field;
mod layers;
mod molecule;
mod stream;
pub(in crate::renderer) mod value_label;
mod value_map;
mod vector;
use super::*;
pub(in crate::renderer) use arc::*;
pub(in crate::renderer) use cartoon::*;
pub(in crate::renderer) use contour::*;
pub(in crate::renderer) use energy_levels::*;
pub(in crate::renderer) use field::*;
#[cfg(feature = "bar")]
pub(in crate::renderer) use layers::genomic_group0;
pub(in crate::renderer) use layers::{
    genomic_segments, polygon_indexed, polygon_params, series_group0,
};
pub(in crate::renderer) use molecule::*;
pub(in crate::renderer) use value_label::*;
pub(in crate::renderer) use value_map::*;
pub(in crate::renderer) use vector::*;

/// A count or pool offset a shader addresses as a 32-bit lane index.
pub(in crate::renderer) fn lane_u32(value: u64, resource: &'static str) -> Result<u32> {
    u32::try_from(value).map_err(|_| FiggyError::GpuResourceLimit {
        resource,
        requested: value,
        limit: u64::from(u32::MAX),
    })
}

/// Clear a per-series scratch cache that is about to exceed its bound.
///
/// Same rule as `arc_cache`: a host cycling through thousands of series ids must
/// not grow a cache without limit, and dropping the lot is simpler than a
/// recency policy nothing has asked for.
pub(super) fn evict_if_full<V>(cache: &mut HashMap<String, V>, series_id: &str, limit: usize) {
    let known = cache.contains_key(series_id);
    if cache.len() > limit || (!known && cache.len() >= limit) {
        cache.clear();
    }
}

impl PrepareContext<'_> {
    /// Run `body` as one frame's batch (`in_frame` set, restored after).
    pub(super) fn frame_batch<T>(
        &mut self,
        body: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let outer = std::mem::replace(&mut self.in_frame, true);
        let result = body(self);
        self.in_frame = outer;
        result
    }
}

/// Bound a per-series scratch cache before a frame resolves `items`: when
/// it is full, keep only the entries the frame's series use. Inside the
/// frame nothing is evicted, so a frame of more series than `limit` keeps
/// every scratch its layers read (rule 10: the bound evicts, it never caps
/// what one frame draws); the cache then holds the frame's series and no
/// more.
pub(super) fn retain_frame_series<V>(
    cache: &mut HashMap<String, V>,
    items: &[PanelDraw<'_>],
    limit: usize,
) {
    if cache.len() < limit {
        return;
    }
    cache.retain(|id, _| {
        items
            .iter()
            .any(|item| item.series.iter().any(|s| s.config.series_id == *id))
    });
}

// Disjoint GPU borrows let registered preparation read the registry in place.
// This context never owns chart Config or SeriesConfig values.
pub(super) struct PrepareContext<'a> {
    /// True while one frame's batch (`ensure_*_scratches`) resolves its
    /// items: a scratch cache was bounded before the batch began
    /// (`retain_frame_series`) and evicts nothing while it runs, so every
    /// scratch the frame's layers read is still there (rule 10). A lone
    /// preparation (a pick) evicts as before.
    pub(super) in_frame: bool,
    pub(super) device: &'a wgpu::Device,
    /// The renderer's pipeline cache (#478).
    pub(super) pipeline_cache: &'a Option<wgpu::PipelineCache>,
    pub(super) queue: &'a wgpu::Queue,
    pub(super) caps: &'a RendererDeviceCaps,
    pub(super) pool: &'a ColumnPool,
    /// The monotonic envelopes (#271): a monotonic series is drawn only
    /// from an envelope built for its panel's mapping, and its selection
    /// rows map through it.
    pub(super) monotonic: &'a monotonic::MonotonicState,
    pub(super) gpu_ledger: &'a Arc<GpuLedger>,
    pub(super) style_bgl: &'a wgpu::BindGroupLayout,
    pub(super) field_bgl: &'a wgpu::BindGroupLayout,
    pub(super) surface_bgl: &'a wgpu::BindGroupLayout,
    pub(super) region_bgl: &'a wgpu::BindGroupLayout,
    /// Group 2 of the polygon entries (`create_polygon_bind_group_layout`).
    pub(super) polygon_bgl: &'a wgpu::BindGroupLayout,
    /// The polygon edge index build's group 2
    /// (`create_polygon_index_bind_group_layout`).
    pub(super) polygon_index_bgl: &'a wgpu::BindGroupLayout,
    pub(super) vector_bgl: &'a wgpu::BindGroupLayout,
    pub(super) molecule_bgl: &'a wgpu::BindGroupLayout,
    pub(super) category_bar_data_bgl: &'a wgpu::BindGroupLayout,
    /// Group 3 of the parallel entries (`create_parallel_data_bind_group_layout`).
    pub(super) parallel_bgl: &'a wgpu::BindGroupLayout,
    /// Group 1 of the value label pipelines (`create_value_label_bind_group_layout`).
    pub(super) value_label_bgl: &'a wgpu::BindGroupLayout,
    pub(super) field_cell_tables: &'a data_render::FieldCellTables,
    pub(super) transform_bgl: &'a wgpu::BindGroupLayout,
    pub(super) per_point_style_map_bgl: &'a wgpu::BindGroupLayout,
    pub(super) point_value_map_bgl: &'a wgpu::BindGroupLayout,
    pub(super) neutral_point_value_map_bg: &'a wgpu::BindGroup,
    pub(super) neutral_point_value_map_buffers: &'a data_render::PointValueMapBuffers,
    pub(super) view3d_value_map_bgl: &'a wgpu::BindGroupLayout,
    pub(super) data_selection_bgl: &'a wgpu::BindGroupLayout,
    pub(super) star_data_bgl: &'a wgpu::BindGroupLayout,
    pub(super) sampler: &'a wgpu::Sampler,
    pub(super) quad_vb: &'a TrackedBuffer,
    pub(super) pipelines: &'a mut TargetPipelines,
    pub(super) field_cache: &'a mut HashMap<String, FieldScratch>,
    pub(super) value_map_cache: &'a mut HashMap<String, ValueMapScratch>,
    pub(super) vector_cache: &'a mut HashMap<String, VectorScratch>,
    pub(super) molecule_cache: &'a mut HashMap<String, MoleculeScratch>,
    pub(super) cartoon_cache: &'a mut HashMap<String, CartoonScratch>,
    pub(super) contour_cache: &'a mut HashMap<String, ScratchEntry>,
    pub(super) arc_cache: &'a mut HashMap<String, Vec<ArcResultEntry>>,
    pub(super) texture_bgl: &'a wgpu::BindGroupLayout,
    /// The annotation marks' layout (#603).
    pub(super) mark_bindings: &'a crate::annotation_marks::MarkBindings,
    pub(super) target_sample_count: u32,
    pub(super) resident_displays: &'a mut Vec<ResidentDisplay>,
    pub(super) resident_display_serial: &'a mut u64,
    pub(super) ink_masks: &'a mut Vec<InkMask>,
    pub(super) ink_mask_pipeline: &'a mut Option<InkMaskPipeline>,
    /// The four 1-sample passes' pipelines (#978), created by the first
    /// panel drawn that way; always `None` on a device that does not.
    pub(super) four_pass: &'a mut Option<super::frame::FourPass>,
    /// The hexagonal lattice check's pipeline (#692), created by the first
    /// hexagonal grid prepared.
    pub(super) hex_lattice_pipeline: &'a mut Option<data_render::hex_lattice::HexLatticePipeline>,
    pub(super) health: &'a DeviceHealth,
    /// The registered chart each item of a pick's ink preparation draws,
    /// in item order (#381, #569): its panels' stale ink masks are drawn,
    /// and no resident display is. Empty for every other preparation (the
    /// screen's, a host-owned chart's, an export's).
    pub(super) ink_charts: &'a [ChartId],
    /// The canvas texels the pick of an ink preparation reads (#692,
    /// [`crate::gpu_pick::InkRead::bounds`]): each mask is drawn only in a
    /// box around them. `None` draws whole masks.
    pub(super) ink_window: Option<[i64; 4]>,
    /// Counts the panels whose ink mask a preparation drew. Test support.
    #[cfg(any(test, feature = "test-internals"))]
    pub(super) ink_mask_draws: &'a mut u64,
    /// The registered chart each item of an on-screen prepare draws and
    /// the revisions its value labels are keyed by, in item order (#443).
    /// Empty for a host-held chart's and an export's preparation, whose
    /// atlases are keyed by their strings.
    pub(super) label_sources: &'a [value_label::ValueLabelSource],
    pub(super) contour_label_pipelines: &'a mut Option<crate::gpu_contour::ContourLabelPipelines>,
    pub(super) arc_pipelines: &'a mut Option<data_render::line_arc::ArcScanPipelines>,
    pub(super) surface_format: wgpu::TextureFormat,
    /// Whether a 3D panel's lighting post pass (#564) may be compiled and
    /// drawn in this preparation: always natively; in a browser once the
    /// compile queue has compiled it, so the frame draws without the effect
    /// until then and never waits for it.
    pub(super) lighting_ready: bool,
    pub(super) renderer_identity: u64,
    pub(super) target_pipeline_generation: u64,
    #[cfg(test)]
    pub(super) arc_chunk_override: Option<u32>,
}

impl PrepareContext<'_> {
    pub(super) fn prepare(&mut self, items: &[PanelDraw<'_>]) -> Result<PreparedFrame> {
        let source = items;
        // One expansion path: a layered document becomes one item per panel
        // here, so everything below sees single-layer panels only.
        // A frame without layered items is drawn from the caller's slice as
        // it is, so it pays no allocation for expansion.
        let layered = items.iter().any(|item| is_layered(item.chart_config));
        let storage = if layered {
            Some(PanelDrawStorage::expand(items)?)
        } else {
            None
        };
        let group_sizes = storage
            .as_ref()
            .map(|storage| storage.group_sizes(items))
            .transpose()?
            // No layered item: no groups to lift annotations across.
            .unwrap_or_default();
        let expanded = storage
            .as_ref()
            .map(|storage| storage.items(items))
            .transpose()?;
        let items: &[PanelDraw<'_>] = match &expanded {
            Some(expanded) => expanded.as_slice(),
            None => items,
        };
        // A monotonic series is drawn only from an envelope built for its
        // panel's x-to-pixel mapping (#271).
        self.monotonic.check_panels(items)?;
        // One Vec of per-panel products for the whole frame; each phase below
        // fills its part in place.
        let products =
            |error: std::collections::TryReserveError| FiggyError::StateAllocationFailed {
                resource: "prepared panel products",
                reason: error.to_string(),
            };
        let mut panels = Vec::new();
        panels.try_reserve_exact(items.len()).map_err(products)?;
        for item in items {
            let mut per_series = Vec::new();
            per_series
                .try_reserve_exact(item.series.len())
                .map_err(products)?;
            for series in item.series {
                validate_contour_level_count(
                    series.config.series_id.as_str(),
                    &series.config.render_type,
                )?;
                // The host-owned path checks polar axes too, as registration
                // and export do (#160).
                model::internal::validate::series_on_polar(item.chart_config, series.config)
                    .map_err(|reason| FiggyError::InvalidSeriesConfig {
                        series_id: series.config.series_id.clone(),
                        kind: reason,
                    })?;
                validate_line_fill(
                    self.pool,
                    item.series.iter().map(|series| series.config),
                    series.config,
                )?;
                let contour_enabled = effective_series_primitives(
                    &item.chart_config.draw_style,
                    &series.config.render_type,
                )
                .contour;
                per_series.push(preflight_contour_label_spacing(
                    series.config.series_id.as_str(),
                    &series.config.render_type,
                    contour_enabled,
                    1.0,
                )?);
            }
            panels.push(PreparedPanelProducts::with_contour_spacings(per_series));
        }
        // The label draw's module and group-1 layout live on the renderer, and
        // the target pipeline is compiled from them — so they have to exist
        // before the one place allowed to compile new pipelines runs.
        self.ensure_contour_label_pipelines(items);
        self.pipelines.ensure_surface_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            &self.style_bgl,
            &self.field_bgl,
            self.surface_bgl,
            self.surface_format,
            items,
        );
        self.pipelines.ensure_molecule_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            [
                &self.transform_bgl,
                &self.style_bgl,
                self.molecule_bgl,
                self.surface_bgl,
            ],
            self.surface_format,
            items,
        );
        self.pipelines.ensure_cartoon_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            [
                &self.transform_bgl,
                &self.style_bgl,
                self.molecule_bgl,
                self.surface_bgl,
            ],
            self.surface_format,
            items,
        );
        if self.lighting_ready {
            self.pipelines.ensure_lighting_pipeline(
                &self.device,
                self.pipeline_cache.as_ref(),
                self.surface_format,
                items,
            );
        }
        self.pipelines.ensure_mark_pipeline(
            self.device,
            self.pipeline_cache.as_ref(),
            self.mark_bindings,
            self.surface_format,
            items,
        );
        self.pipelines.ensure_ternary_region_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            self.region_bgl,
            self.surface_format,
            items,
        );
        self.pipelines.ensure_polygon_pipelines(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            self.data_selection_bgl,
            self.polygon_bgl,
            self.surface_format,
            items,
            |cfg| polygon_indexed(&self.pool, cfg),
        );
        self.pipelines.ensure_styles_for_items(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.queue,
            &self.transform_bgl,
            &self.style_bgl,
            &self.star_data_bgl,
            self.surface_format,
            items,
        );
        let mut grid_sources = self.ensure_field_scratches(items)?;
        self.ensure_value_map_scratches(items, None)?;
        grid_sources.append(&mut self.ensure_vector_scratches(items, None)?);
        grid_sources.append(&mut self.ensure_molecule_scratches(items)?);
        grid_sources.append(&mut self.ensure_cartoon_scratches(items)?);
        let labels = value_label::ValueLabelSources {
            items: self.label_sources,
            group_sizes: &group_sizes,
        };
        let mut contour_sources = self.ensure_contour_scratches(items, 1.0, &mut panels, labels)?;
        // The one site that compiles target pipelines (design B.6) runs once
        // the contour scratches know which labelled series have no label
        // snapshot, so the plain contour pass compiles only for them (#465).
        // Nothing before this point reads a target pipeline.
        self.pipelines.ensure_precise_variants_for_items(
            &self.device,
            self.pipeline_cache.as_ref(),
            &self.transform_bgl,
            &self.style_bgl,
            &self.per_point_style_map_bgl,
            self.point_value_map_bgl,
            [self.surface_bgl, self.view3d_value_map_bgl],
            &self.data_selection_bgl,
            &self.field_bgl,
            self.vector_bgl,
            self.star_data_bgl,
            self.category_bar_data_bgl,
            self.parallel_bgl,
            self.contour_label_pipelines.as_ref(),
            self.surface_format,
            items,
            Some(&panels),
        );
        grid_sources.append(&mut contour_sources);
        grid_sources.append(&mut self.ensure_mesh_scratches(items, 1.0)?);
        self.prepare_arc_items(items, &mut panels)?;
        // A layer asked for a lane variant (#630) not created yet: create
        // it and build the layers once more. A layer built only beside
        // another (an area fill beside its line) asks on the next build, so
        // build until no layer misses; each round creates a variant, so the
        // rounds end.
        let mut built = self.resolve_prepared_items(items, &panels, &self.pipelines)?;
        while self.pipelines.has_missed_lanes()
            && self.pipelines.ensure_missed_lanes_for_items(
                &self.device,
                self.pipeline_cache.as_ref(),
                &self.transform_bgl,
                &self.style_bgl,
                &self.per_point_style_map_bgl,
                self.point_value_map_bgl,
                [self.surface_bgl, self.view3d_value_map_bgl],
                &self.data_selection_bgl,
                &self.field_bgl,
                self.vector_bgl,
                self.star_data_bgl,
                self.category_bar_data_bgl,
                self.parallel_bgl,
                self.contour_label_pipelines.as_ref(),
                self.surface_format,
            )
        {
            built = self.resolve_prepared_items(items, &panels, &self.pipelines)?;
        }
        let (mut prepared, column_sources) = built;
        // The one-sample layers of the panels drawn in four passes on this
        // device (#978), by item; empty, with no allocation, elsewhere.
        let singles = self.four_pass_items(items, &panels, &prepared)?;
        if self.ink_charts.is_empty() {
            self.attach_resident_displays(items, &mut prepared, &singles);
        } else {
            // A pick's ink preparation (#569) is never painted: it draws
            // the masks and no composite.
            self.attach_ink_masks(source, &group_sizes, items, &prepared, &singles);
        }
        Ok(PreparedFrame {
            renderer_identity: self.renderer_identity,
            items: prepared,
            column_sources,
            pool_layout_generation: self.pool.layout_generation(),
            target_pipeline_generation: self.target_pipeline_generation,
            grid_sources,
            registered_charts: Vec::new(),
            offscreen: None,
        })
    }

    /// Give every qualifying resident panel its cached composite, drawing it
    /// again only where its [`ResidentDisplayKey`] changed. `inputs` and
    /// `prepared` are the same panels in the same order. All composites drawn
    /// here go out in one submission, ordered before the host's pass.
    pub(super) fn attach_resident_displays(
        &mut self,
        inputs: &[PanelDraw<'_>],
        prepared: &mut [PreparedItem],
        singles: &[Option<PreparedItem>],
    ) {
        self.resident_displays
            .retain(|display| display.view.strong_count() > 0);
        let max = self.caps.max_texture_dimension_2d;
        let mut encoder: Option<wgpu::CommandEncoder> = None;
        for (index, (input, item)) in inputs.iter().zip(prepared.iter_mut()).enumerate() {
            if !input.chart_config.draw_style.is_precise() {
                continue;
            }
            let Some((probe, pieces)) = self.panel_probe(input, item, max) else {
                continue;
            };
            let (w, h) = probe.size;
            let view_id = Arc::as_ptr(&item.view.content_revision) as usize;
            let four_pass = self.four_pass_panel(&probe);
            let slot = self
                .resident_displays
                .iter()
                .position(|display| display.view.as_ptr() as usize == view_id);
            let current = self.current_display(slot, &probe, four_pass);
            // A panel drawn in four passes draws them with its one-sample
            // layers, built for it because its display was not current.
            let single = singles.get(index).and_then(Option::as_ref);
            if four_pass && current.is_none() && single.is_none() {
                continue;
            }
            let index = match current {
                Some(i) => i,
                None => {
                    let Some(serial) = self.resident_display_serial.checked_add(1) else {
                        continue;
                    };
                    *self.resident_display_serial = serial;
                    let key = ResidentDisplayKey::from_probe(
                        &probe,
                        slot.map(|i| &mut self.resident_displays[i].key),
                    );
                    let reusable = slot.filter(|&i| {
                        let display = &self.resident_displays[i];
                        display.texture.width() == w
                            && display.texture.height() == h
                            && display.format == self.surface_format
                            && display.sample_count == self.target_sample_count
                            && display.four_pass == four_pass
                            && display.depth.is_some() == probe.needs_depth_stencil()
                            && display.depth_sampled == probe.lighting.is_some()
                    });
                    let i = match reusable {
                        Some(i) => {
                            let display = &mut self.resident_displays[i];
                            display.key = key;
                            display.serial = serial;
                            i
                        }
                        None => {
                            let depth = key.camera.is_some() || key.stencil;
                            let sampled = key.lighting.is_some();
                            let display = self.create_resident_display(
                                Arc::downgrade(&item.view.content_revision),
                                key,
                                serial,
                                w,
                                h,
                                (depth, sampled),
                                four_pass,
                            );
                            match slot {
                                Some(i) => {
                                    self.resident_displays[i] = display;
                                    i
                                }
                                None => {
                                    self.resident_displays.push(display);
                                    self.resident_displays.len() - 1
                                }
                            }
                        }
                    };
                    let display = &self.resident_displays[i];
                    let target = display.texture.create_view(&Default::default());
                    let msaa = display
                        .msaa
                        .as_ref()
                        .map(|texture| texture.create_view(&Default::default()));
                    let encoder = encoder.get_or_insert_with(|| {
                        self.device
                            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: Some("resident panel composite"),
                            })
                    });
                    let depth = display
                        .depth
                        .as_ref()
                        .map(|texture| texture.create_view(&Default::default()));
                    if let (Some(single), Some(four), Some(passes)) =
                        (single, self.four_pass.as_ref(), display.msaa.as_ref())
                    {
                        // Four one-sample passes, averaged into the display.
                        let series_list: Vec<_> =
                            single.series.iter().map(PreparedSeries::layers).collect();
                        let own = single.own_piece_layers();
                        draw_panel_four_passes(
                            encoder,
                            FourPassTargets {
                                device: self.device,
                                ledger: self.gpu_ledger,
                                average: four.average(),
                                passes,
                                target: &target,
                                clip: None,
                            },
                            (w, h),
                            &pieces,
                            super::composite::PieceSeries::of(&series_list, &own),
                            CompositeSteps::All,
                            StrokeSplit::of(self.caps, self.device, self.queue, false),
                        );
                        i
                    } else {
                        let series_list: Vec<_> =
                            item.series.iter().map(PreparedSeries::layers).collect();
                        let own = item.own_piece_layers();
                        // A 3D panel with outlines or ambient occlusion (#564):
                        // its lighting pass follows the series and resolves.
                        let lighting = display
                            .key
                            .lighting
                            .as_ref()
                            .zip(self.pipelines.lighting.as_ref())
                            .zip(display.depth.as_ref());
                        draw_panel_composite(
                            encoder,
                            PanelCompositeTargets {
                                color: msaa.as_ref().unwrap_or(&target),
                                resolve: msaa.as_ref().map(|_| &target),
                                depth: depth.as_ref(),
                                depth_carried: None,
                                post: lighting.is_some(),
                                clip: None,
                                pass: None,
                                coverage: Some(LineCoverageTargets {
                                    device: self.device,
                                    ledger: self.gpu_ledger,
                                    sample_count: if msaa.is_some() {
                                        self.target_sample_count
                                    } else {
                                        1
                                    },
                                }),
                            },
                            (w, h),
                            &pieces,
                            super::composite::PieceSeries::of(&series_list, &own),
                            CompositeSteps::All,
                            StrokeSplit::of(self.caps, self.device, self.queue, msaa.is_some()),
                        );
                        if let Some(((params, pipeline), depth)) = lighting {
                            pipeline.record(
                                self.device,
                                self.gpu_ledger,
                                encoder,
                                msaa.as_ref().unwrap_or(&target),
                                msaa.as_ref().map(|_| &target),
                                depth,
                                params,
                                lighting_scissor(display.key.data_area, (w, h)),
                            );
                        }
                        i
                    }
                }
            };
            let display = &self.resident_displays[index];
            item.resident_display = Some(ResidentDisplayPacket {
                view: view_id,
                serial: display.serial,
                bind_group: display.bind_group.clone(),
                _charge: display.texture.shared_charge(),
            });
        }
        if let Some(encoder) = encoder {
            self.queue.submit([encoder.finish()]);
        }
    }

    /// Draw the ink mask of every panel of each registered chart in
    /// `source` ([`Self::ink_charts`]) whose data layer changed since its
    /// mask was drawn (#381), for the pick that is about to read it
    /// (#569): each series of the panel on its own into a
    /// transient transparent target, as the resident display draws it, and
    /// after each the resolve pass that writes its slot where it inked, so
    /// the topmost owner is left. `inputs` and `prepared` are
    /// the expanded panels, `group_sizes` how many each source item drew as
    /// (empty when none is layered). A panel that draws no data layer has
    /// no mask. All masks drawn here go out in one submission.
    pub(super) fn attach_ink_masks(
        &mut self,
        source: &[PanelDraw<'_>],
        group_sizes: &[usize],
        inputs: &[PanelDraw<'_>],
        prepared: &[PreparedItem],
        singles: &[Option<PreparedItem>],
    ) {
        if self.ink_charts.len() != source.len() || inputs.len() != prepared.len() {
            return;
        }
        let max = self.caps.max_texture_dimension_2d;
        let mut encoder: Option<wgpu::CommandEncoder> = None;
        // Series passes recorded into the current command buffer.
        let mut batched = 0usize;
        let mut first = 0;
        for (index, chart) in self.ink_charts.iter().enumerate() {
            let count = group_sizes.get(index).copied().unwrap_or(1);
            let panels = first..first + count;
            first += count;
            // Panels the chart no longer draws as lose their masks.
            self.ink_masks
                .retain(|mask| mask.chart != *chart || mask.panel < count);
            for (panel, position) in panels.enumerate() {
                let (input, item) = (&inputs[position], &prepared[position]);
                let slot = self
                    .ink_masks
                    .iter()
                    .position(|mask| mask.chart == *chart && mask.panel == panel);
                let Some((probe, pieces)) = self.panel_probe(input, item, max) else {
                    if let Some(slot) = slot {
                        self.ink_masks.swap_remove(slot);
                    }
                    continue;
                };
                let panel_rect = item.view.panel_rect;
                // The texels of this panel the pick reads (#692).
                let window = ink_window(
                    self.ink_window,
                    [i64::from(panel_rect.x), i64::from(panel_rect.y)],
                    probe.size,
                );
                let current = slot.filter(|&slot| self.ink_masks[slot].key.matches(&probe));
                if let Some(slot) = current {
                    let mask = &mut self.ink_masks[slot];
                    mask.panel_rect = panel_rect;
                    let held = window.as_ref().is_none_or(|window| {
                        mask.drawn
                            .as_ref()
                            .is_some_and(|drawn| ink_box_holds(drawn, window))
                    });
                    if held {
                        continue;
                    }
                }
                // The box this preparation draws; a panel the pick does not
                // read takes the new key and draws nothing.
                let clip = window.map(|window| ink_box(window, probe.size));
                #[cfg(any(test, feature = "test-internals"))]
                if clip.is_some() {
                    *self.ink_mask_draws = self.ink_mask_draws.saturating_add(1);
                }
                let (w, h) = probe.size;
                let key = ResidentDisplayKey::from_probe(
                    &probe,
                    slot.map(|slot| &mut self.ink_masks[slot].key),
                );
                let reusable = slot.filter(|&slot| {
                    let texture = &self.ink_masks[slot].texture;
                    texture.width() == w && texture.height() == h
                });
                // The series each slot names, in drawing order (#357: a
                // range link series draws under its bars).
                let owners: Arc<[crate::gpu_pick::InkSeries]> =
                    crate::data_config::series_draw_order(input.series.len(), |i| {
                        input.series[i].config
                    })
                    .map(|i| &input.series[i])
                    .map(|series| crate::gpu_pick::InkSeries {
                        source_id: series.config.source_id.clone(),
                        series_id: series.config.series_id.clone(),
                    })
                    .collect();
                let mask = match reusable {
                    Some(slot) => {
                        let mask = &mut self.ink_masks[slot];
                        mask.key = key;
                        mask.panel_rect = panel_rect;
                        mask.owners = owners;
                        mask.drawn = clip;
                        slot
                    }
                    None => {
                        let mask = InkMask {
                            chart: *chart,
                            panel,
                            key,
                            panel_rect,
                            owners,
                            texture: self.panel_texture(
                                "panel ink mask",
                                (w, h),
                                1,
                                INK_MASK_FORMAT,
                                wgpu::TextureUsages::RENDER_ATTACHMENT
                                    | wgpu::TextureUsages::COPY_SRC,
                            ),
                            drawn: clip,
                        };
                        match slot {
                            Some(slot) => {
                                self.ink_masks[slot] = mask;
                                slot
                            }
                            None => {
                                self.ink_masks.push(mask);
                                self.ink_masks.len() - 1
                            }
                        }
                    }
                };
                let Some(clip) = clip else {
                    continue;
                };
                // The data layer, drawn as the resident display draws it,
                // into targets that live until the submission completes.
                let layer = self.panel_texture(
                    "panel ink layer",
                    (w, h),
                    1,
                    self.surface_format,
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                );
                // A panel the screen draws in four passes (#978) inks as
                // they draw it, with its one-sample layers.
                let single = singles.get(position).and_then(Option::as_ref).filter(|_| {
                    input.chart_config.draw_style.is_precise() && self.four_pass_panel(&probe)
                });
                let passes = single.map(|_| {
                    super::frame::passes_texture(
                        self.device,
                        self.gpu_ledger,
                        (w, h),
                        self.surface_format,
                    )
                });
                let msaa = (self.target_sample_count > 1 && single.is_none()).then(|| {
                    self.panel_texture(
                        "panel ink layer",
                        (w, h),
                        self.target_sample_count,
                        self.surface_format,
                        wgpu::TextureUsages::RENDER_ATTACHMENT,
                    )
                });
                let depth = probe.needs_depth_stencil().then(|| {
                    create_composite_depth(
                        self.device,
                        self.gpu_ledger,
                        (w, h),
                        self.target_sample_count,
                        false,
                    )
                });
                let layer_view = layer.create_view(&Default::default());
                let msaa_view = msaa
                    .as_ref()
                    .map(|texture| texture.create_view(&Default::default()));
                let depth_view = depth
                    .as_ref()
                    .map(|texture| texture.create_view(&Default::default()));
                let encoder = encoder.get_or_insert_with(|| {
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("panel ink masks"),
                        })
                });
                let drawn = single.unwrap_or(item);
                let series_list: Vec<_> = drawn.series.iter().map(PreparedSeries::layers).collect();
                let own = drawn.own_piece_layers();
                let all = super::composite::PieceSeries::of(&series_list, &own);
                let pipeline = self.ink_mask_pipeline.get_or_insert_with(|| {
                    InkMaskPipeline::new(self.device, self.pipeline_cache.as_ref())
                });
                let source = pipeline.source(self.device, &layer_view);
                let mask_view = self.ink_masks[mask]
                    .texture
                    .create_view(&Default::default());
                // A panel without series is cleared to no ink.
                if series_list.is_empty() {
                    pipeline.record(encoder, &source, &mask_view, 0, true, clip);
                }
                // Each series alone, in the frame's order: every series'
                // fills, then every series' bodies. Its slot overwrites what
                // was recorded before wherever it inks, so a marker over a
                // later series' fill stays the owner. A 3D panel keeps its
                // depth from pass to pass. A series with no fill skips the
                // fill step.
                let mut first = true;
                for steps in [CompositeSteps::Fills, CompositeSteps::Bodies] {
                    for (index, slot) in (0..series_list.len()).zip(1u32..) {
                        let layers = &series_list[index];
                        if steps == CompositeSteps::Fills
                            && layers.area.is_none()
                            && layers.region.is_none()
                        {
                            continue;
                        }
                        match (&passes, self.four_pass.as_ref()) {
                            (Some(passes), Some(four)) => draw_panel_four_passes(
                                encoder,
                                FourPassTargets {
                                    device: self.device,
                                    ledger: self.gpu_ledger,
                                    average: four.average(),
                                    passes,
                                    target: &layer_view,
                                    clip: Some(clip),
                                },
                                (w, h),
                                &pieces,
                                all.series(index),
                                steps,
                                StrokeSplit::of(self.caps, self.device, self.queue, false),
                            ),
                            _ => draw_panel_composite(
                                encoder,
                                PanelCompositeTargets {
                                    color: msaa_view.as_ref().unwrap_or(&layer_view),
                                    resolve: msaa_view.as_ref().map(|_| &layer_view),
                                    depth: depth_view.as_ref(),
                                    depth_carried: Some(!first),
                                    post: false,
                                    clip: Some(clip),
                                    pass: None,
                                    coverage: Some(LineCoverageTargets {
                                        device: self.device,
                                        ledger: self.gpu_ledger,
                                        sample_count: if msaa_view.is_some() {
                                            self.target_sample_count
                                        } else {
                                            1
                                        },
                                    }),
                                },
                                (w, h),
                                &pieces,
                                all.series(index),
                                steps,
                                StrokeSplit::of(
                                    self.caps,
                                    self.device,
                                    self.queue,
                                    msaa_view.is_some(),
                                ),
                            ),
                        }
                        pipeline.record(encoder, &source, &mask_view, slot, first, clip);
                        first = false;
                        // The passes go out in batches, so no command buffer
                        // grows with the series count: a long one can trip
                        // a driver's per-command-buffer time limit (Metal's
                        // watchdog lost the device at 5,000 series in one).
                        // The batch size is not a cap; every series is
                        // recorded.
                        batched += 1;
                        if batched == INK_MASK_PASSES_PER_SUBMIT {
                            let full = std::mem::replace(
                                encoder,
                                self.device.create_command_encoder(
                                    &wgpu::CommandEncoderDescriptor {
                                        label: Some("panel ink masks"),
                                    },
                                ),
                            );
                            self.queue.submit([full.finish()]);
                            batched = 0;
                        }
                    }
                }
            }
        }
        if let Some(encoder) = encoder {
            self.queue.submit([encoder.finish()]);
        }
    }

    /// A panel-sized texture charged to the device ledger: a multisampled
    /// target when `sample_count` is above 1, a panel texture otherwise.
    fn panel_texture(
        &self,
        label: &'static str,
        (w, h): (u32, u32),
        sample_count: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> TrackedTexture {
        TrackedTexture::new(
            self.gpu_ledger,
            if sample_count > 1 {
                GpuResourceKind::MsaaTarget
            } else {
                GpuResourceKind::PanelTexture
            },
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            }),
        )
    }
}

// The panel probe borrows the pool for as long as the panel's inputs.
impl<'c> PrepareContext<'c> {
    /// The data layer of `item` (drawn from `input`) as a
    /// [`ResidentDisplayProbe`], with its data pieces relative to the
    /// panel: `None` for a streamed display, a panel without series, or a
    /// panel past `max` or whose data area falls outside it. Both panel
    /// caches of the data layer (the resident display and the ink mask)
    /// are keyed by it.
    pub(super) fn panel_probe<'p>(
        &self,
        input: &PanelDraw<'p>,
        item: &PreparedItem,
        max: u32,
    ) -> Option<(ResidentDisplayProbe<'p>, super::composite::DataPieces)>
    where
        'c: 'p,
    {
        if item.stream_display.is_some() || item.series.is_empty() {
            return None;
        }
        let panel = item.view.panel_rect;
        let (w, h) = (panel.width, panel.height);
        let data_x = item.data_area.x.checked_sub(panel.x)?;
        let data_y = item.data_area.y.checked_sub(panel.y)?;
        if w == 0 || h == 0 || w > max || h > max || data_x >= w || data_y >= h {
            return None;
        }
        let data_area = Rect {
            x: data_x,
            y: data_y,
            width: item.data_area.width,
            height: item.data_area.height,
        };
        let pieces = item.data_pieces.relative_to(panel.x, panel.y)?;
        let camera = panel_camera(input.chart_config, item.view.panel_rect);
        // The lighting pass (#564), once its pipeline exists for the target.
        let lighting = camera
            .as_ref()
            .filter(|_| self.pipelines.lighting.is_some())
            .and_then(|camera| {
                data_render::lighting::lighting_params(
                    input.chart_config,
                    input.view.display_scale,
                    camera,
                )
            });
        let probe = ResidentDisplayProbe {
            size: (w, h),
            data_area,
            transform: data_render::scatter_transform_from_config(input.chart_config),
            chart_config: input.chart_config,
            series: input.series,
            pool: self.pool,
            font_generation: crate::text_render::font_generation(),
            columns: self.panel_columns(item.column_fingerprint, input.series),
            pool_layout_generation: self.pool.layout_generation(),
            target_pipeline_generation: self.target_pipeline_generation,
            camera,
            stencil: panel_stencil(input.chart_config, input.series),
            lighting,
        };
        Some((probe, pieces))
    }
}

impl PrepareContext<'_> {
    /// `looked_up` plus the grid columns of the panel's field, contour and
    /// vector series, from the receipts their scratches were built against.
    pub(super) fn panel_columns(&self, looked_up: u64, series: &[Series<'_>]) -> u64 {
        let receipt = |sources: &GridSources| {
            column_fingerprint(
                sources
                    .ids
                    .iter()
                    .zip(&sources.epochs)
                    .map(|(id, epoch)| (id.as_str(), *epoch)),
            )
        };
        series.iter().fold(looked_up, |sum, series| {
            let id = series.config.series_id.as_str();
            [
                self.field_cache.get(id).map(|scratch| &*scratch.sources),
                self.vector_cache.get(id).map(|scratch| &*scratch.sources),
                self.contour_cache
                    .get(id)
                    .and_then(ScratchEntry::contour)
                    .map(|entry| &*entry.sources),
            ]
            .into_iter()
            .flatten()
            .fold(sum, |sum, sources| sum.wrapping_add(receipt(sources)))
        })
    }

    /// A panel-sized composite target in the surface format and sample
    /// count, bound for the blit like a raster layer, with a depth-stencil
    /// attachment when `depth.0` (a 3D panel, or a ternary panel with a
    /// region fill), which the lighting pass reads when `depth.1` (#564).
    pub(super) fn create_resident_display(
        &self,
        view: std::sync::Weak<std::sync::atomic::AtomicU64>,
        key: ResidentDisplayKey,
        serial: u64,
        w: u32,
        h: u32,
        (depth, sampled): (bool, bool),
        four_pass: bool,
    ) -> ResidentDisplay {
        let target = |sample_count: u32, usage: wgpu::TextureUsages| {
            TrackedTexture::new(
                self.gpu_ledger,
                if sample_count > 1 {
                    GpuResourceKind::MsaaTarget
                } else {
                    GpuResourceKind::PanelTexture
                },
                self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("resident panel composite"),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.surface_format,
                    usage,
                    view_formats: &[],
                }),
            )
        };
        let texture = target(
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        // A panel drawn in four passes (#978) holds their layers where the
        // 4x target would be.
        let msaa = if four_pass {
            Some(super::frame::passes_texture(
                self.device,
                self.gpu_ledger,
                (w, h),
                self.surface_format,
            ))
        } else {
            (self.target_sample_count > 1).then(|| {
                target(
                    self.target_sample_count,
                    wgpu::TextureUsages::RENDER_ATTACHMENT,
                )
            })
        };
        let depth = depth.then(|| {
            create_composite_depth(
                self.device,
                self.gpu_ledger,
                (w, h),
                self.target_sample_count,
                sampled,
            )
        });
        let bind_group = data_render::create_texture_bind_group(
            self.device,
            self.texture_bgl,
            &texture.create_view(&Default::default()),
            self.sampler,
        );
        ResidentDisplay {
            depth_sampled: sampled && depth.is_some(),
            depth,
            view,
            key,
            serial,
            format: self.surface_format,
            sample_count: self.target_sample_count,
            four_pass,
            texture,
            msaa,
            bind_group,
        }
    }

    /// Whether this device draws the panel `probe` describes in four
    /// 1-sample passes (#978): a device that draws that way (an Apple GPU),
    /// a multisampled target, and a flat panel with neither a depth-stencil
    /// attachment (a 3D panel, a ternary region fill) nor a lighting pass,
    /// which keep the 4x target.
    pub(super) fn four_pass_panel(&self, probe: &ResidentDisplayProbe<'_>) -> bool {
        self.caps.four_pass
            && self.target_sample_count > 1
            && !probe.needs_depth_stencil()
            && probe.lighting.is_none()
    }

    /// The resident display at `slot` when it is current for `probe`: its
    /// key matches, and it was drawn the way (`four_pass`) the panel is.
    fn current_display(
        &self,
        slot: Option<usize>,
        probe: &ResidentDisplayProbe<'_>,
        four_pass: bool,
    ) -> Option<usize> {
        slot.filter(|&i| {
            let display = &self.resident_displays[i];
            display.key.matches(probe) && display.four_pass == four_pass
        })
    }

    /// The one-sample layers of every panel this preparation draws in four
    /// passes (#978), by item, `None` for the rest; empty when none is.
    /// A screen preparation builds them only for the panels whose resident
    /// display is not current, an ink preparation for every such panel of
    /// its charts. They are built with the one-sample pipelines of
    /// [`super::frame::FourPass`], created here on first need, over the
    /// renderer's own shader modules, so only what those panels draw with
    /// is compiled. Their bind groups and transform uniforms are a second
    /// set beside the frame's; no column is read or copied.
    fn four_pass_items(
        &mut self,
        items: &[PanelDraw<'_>],
        panels: &[PreparedPanelProducts],
        prepared: &[PreparedItem],
    ) -> Result<Vec<Option<PreparedItem>>> {
        if !self.caps.four_pass || self.target_sample_count == 1 {
            return Ok(Vec::new());
        }
        let max = self.caps.max_texture_dimension_2d;
        let ink = !self.ink_charts.is_empty();
        let select: Vec<bool> = items
            .iter()
            .zip(prepared)
            .map(|(input, item)| {
                if !input.chart_config.draw_style.is_precise() {
                    return false;
                }
                let Some((probe, _)) = self.panel_probe(input, item, max) else {
                    return false;
                };
                if !self.four_pass_panel(&probe) {
                    return false;
                }
                if ink {
                    return true;
                }
                let view_id = Arc::as_ptr(&item.view.content_revision) as usize;
                let slot = self
                    .resident_displays
                    .iter()
                    .position(|display| display.view.as_ptr() as usize == view_id);
                self.current_display(slot, &probe, true).is_none()
            })
            .collect();
        if !select.contains(&true) {
            return Ok(Vec::new());
        }
        let chosen: Vec<PanelDraw<'_>> = items
            .iter()
            .zip(&select)
            .filter(|(_, chosen)| **chosen)
            .map(|(item, _)| *item)
            .collect();
        let set = self.pipelines.shaders.set;
        let mut four = match self.four_pass.take() {
            Some(kept)
                if kept.pipelines.shaders.set == set && kept.format == self.surface_format =>
            {
                kept
            }
            _ => super::frame::FourPass::new(
                self.device,
                self.pipeline_cache.as_ref(),
                target_pipelines_with_shaders(
                    self.device,
                    self.pipeline_cache.as_ref(),
                    self.texture_bgl,
                    self.pipelines.shaders.clone(),
                    self.surface_format,
                    1,
                    &mut |_| {},
                ),
                self.surface_format,
            ),
        };
        // A module does not depend on the sample count: each set takes the
        // modules the other has compiled (#795's pattern), so no family is
        // compiled twice.
        four.pipelines.shaders.adopt(&self.pipelines.shaders);
        #[cfg(test)]
        {
            four.pipelines.line_shapes_off = self.pipelines.line_shapes_off;
        }
        let built = self.four_pass_layers(&mut four.pipelines, items, &chosen, panels, &select);
        // The modules the passes compiled serve the screen too.
        self.pipelines.shaders.adopt(&four.pipelines.shaders);
        *self.four_pass = Some(four);
        let mut built = built?.into_iter();
        Ok(select
            .iter()
            .map(|&chosen| if chosen { built.next() } else { None })
            .collect())
    }

    /// The layers of the `select`ed `items` (`chosen` are those items) with
    /// `pipelines`, after creating what they draw with, as the frame's own
    /// prepare does for its set.
    fn four_pass_layers(
        &self,
        pipelines: &mut TargetPipelines,
        items: &[PanelDraw<'_>],
        chosen: &[PanelDraw<'_>],
        panels: &[PreparedPanelProducts],
        select: &[bool],
    ) -> Result<Vec<PreparedItem>> {
        // The polygon edge index build is a compute pipeline: the target
        // does not enter it.
        if pipelines.polygon_index.is_none() {
            pipelines
                .polygon_index
                .clone_from(&self.pipelines.polygon_index);
        }
        pipelines.ensure_polygon_pipelines(
            self.device,
            self.pipeline_cache.as_ref(),
            self.transform_bgl,
            self.data_selection_bgl,
            self.polygon_bgl,
            self.surface_format,
            chosen,
            |cfg| polygon_indexed(self.pool, cfg),
        );
        pipelines.ensure_styles_for_items(
            self.device,
            self.pipeline_cache.as_ref(),
            self.queue,
            self.transform_bgl,
            self.style_bgl,
            self.star_data_bgl,
            self.surface_format,
            chosen,
        );
        pipelines.ensure_precise_variants_for_items(
            self.device,
            self.pipeline_cache.as_ref(),
            self.transform_bgl,
            self.style_bgl,
            self.per_point_style_map_bgl,
            self.point_value_map_bgl,
            [self.surface_bgl, self.view3d_value_map_bgl],
            self.data_selection_bgl,
            self.field_bgl,
            self.vector_bgl,
            self.star_data_bgl,
            self.category_bar_data_bgl,
            self.parallel_bgl,
            self.contour_label_pipelines.as_ref(),
            self.surface_format,
            chosen,
            None,
        );
        let mut built =
            self.resolve_prepared_items_where(items, panels, pipelines, Some(select))?;
        while pipelines.has_missed_lanes()
            && pipelines.ensure_missed_lanes_for_items(
                self.device,
                self.pipeline_cache.as_ref(),
                self.transform_bgl,
                self.style_bgl,
                self.per_point_style_map_bgl,
                self.point_value_map_bgl,
                [self.surface_bgl, self.view3d_value_map_bgl],
                self.data_selection_bgl,
                self.field_bgl,
                self.vector_bgl,
                self.star_data_bgl,
                self.category_bar_data_bgl,
                self.parallel_bgl,
                self.contour_label_pipelines.as_ref(),
                self.surface_format,
            )
        {
            built = self.resolve_prepared_items_where(items, panels, pipelines, Some(select))?;
        }
        Ok(built.0)
    }

    pub(super) fn resolve_prepared_items(
        &self,
        items: &[PanelDraw<'_>],
        panels: &[PreparedPanelProducts],
        pipelines: &TargetPipelines,
    ) -> Result<(Vec<PreparedItem>, HashMap<ColumnId, u64>)> {
        self.resolve_prepared_items_where(items, panels, pipelines, None)
    }

    /// [`Self::resolve_prepared_items`] for the items `select` marks only
    /// (all when `None`), in item order: the four passes' layers (#978).
    pub(super) fn resolve_prepared_items_where(
        &self,
        items: &[PanelDraw<'_>],
        panels: &[PreparedPanelProducts],
        pipelines: &TargetPipelines,
        select: Option<&[bool]>,
    ) -> Result<(Vec<PreparedItem>, HashMap<ColumnId, u64>)> {
        if items.len() != panels.len() {
            return Err(FiggyError::internal("one prepared panel per draw item"));
        }
        let mut prepared = Vec::with_capacity(items.len());
        let mut column_sources = HashMap::new();

        for (index, (item, panel)) in items.iter().zip(panels).enumerate() {
            if select.is_some_and(|select| !select.get(index).copied().unwrap_or(false)) {
                continue;
            }
            // A chart with an axis break, a probability or Web Mercator
            // axis or polar coordinates is drawn with a set that holds them
            // only (#299). Every entry admits its charts first
            // (`Renderer::admit_shaders`), so this fails only for an entry
            // that did not, instead of drawing the chart without them.
            if pipelines.shaders.set < config_shader_set(item.chart_config) {
                return Err(FiggyError::internal(
                    "a chart with an axis break, a probability or Web Mercator axis or polar coordinates is drawn with a shader set that holds them",
                ));
            }
            let (prepared_arc, prepared_contour) = (&panel.arc, &panel.contour);
            let styled = pipelines.style_set(&item.chart_config.draw_style);
            let products = PreparedSeriesProducts {
                arcs: &prepared_arc.series,
                contours: &prepared_contour.series,
            };
            let data_pieces = super::composite::DataPieces::of(
                item.chart_config,
                item.chart_config
                    .data_area()
                    .map(|area| area.0)
                    .unwrap_or(item.view.panel_rect),
            );
            // The transforms of the series drawn beside their data (#903),
            // one entry per series of `item.series` (`None` for a series at
            // its data); empty, with no allocation, when none is.
            let series_transforms =
                self.series_transforms(item.chart_config, item.view, &data_pieces, item.series);
            let (layers, sources) = self.build_series_layers(
                item.view,
                item.chart_config,
                item.series,
                item.bar_slots,
                pipelines,
                products,
                styled,
                &series_transforms,
            )?;
            // The lines this panel draws as shapes (#1028), once per piece
            // of a broken axis: ask for a coverage stroke per channel the
            // panel can fill, so a chart with one such line creates one.
            for ternary in [false, true] {
                let lines = layers
                    .iter()
                    .filter_map(|s| s.line.as_ref()?.coverage.as_ref())
                    .filter(|c| c.ternary == ternary)
                    .take(data_render::LINE_COVERAGE_CHANNELS)
                    .count();
                if lines > 0 {
                    pipelines.want_line_coverage(
                        lines.saturating_mul(data_pieces.rects().len().max(1)),
                        ternary,
                    );
                }
            }

            let column_fingerprint =
                column_fingerprint(sources.iter().map(|(id, epoch)| (id.as_str(), *epoch)));
            for (id, allocation_epoch) in sources {
                column_sources.entry(id).or_insert(allocation_epoch);
            }

            let piece_transforms =
                self.piece_transforms(item.chart_config, item.view, &data_pieces);
            prepared.push(PreparedItem {
                view: PreparedView::capture(
                    item.view,
                    prepared_arc.view_revision,
                    item.chart_config.annotations.visible,
                    pipelines.marks.as_ref(),
                ),
                data_area: item
                    .chart_config
                    .data_area()
                    .map(|area| area.0)
                    .unwrap_or(item.view.panel_rect),
                data_pieces,
                piece_transforms,
                axis_pipeline: pipelines.axis.clone(),
                // In drawing order (#357): a range link series listed
                // after its bars draws under them. The ink mask's owners
                // and the pick's paint order follow the same order.
                series: {
                    let mut layers = layers;
                    if layers.len() != item.series.len()
                        || prepared_arc.series.len() < item.series.len()
                    {
                        return Err(FiggyError::internal("one prepared layer set per series"));
                    }
                    crate::data_config::series_draw_order(item.series.len(), |i| {
                        item.series[i].config
                    })
                    .map(|i| {
                        let mut prepared = PreparedSeries::from_layers(
                            std::mem::replace(&mut layers[i], data_render::SeriesLayers::empty()),
                            prepared_arc.series[i]
                                .arc
                                .as_ref()
                                .map(|arc| Arc::clone(&arc.charge)),
                            Some(Arc::clone(&item.series[i].style._charge)),
                        );
                        prepared.shift = series_transforms.get(i).cloned().flatten();
                        prepared
                    })
                    .collect()
                },
                stream_display: None,
                resident_display: None,
                column_fingerprint,
            });
        }
        Ok((prepared, column_sources))
    }

    /// The transform of each shifted piece of a `Panels` axis (#200): the
    /// panel's transform with its offset moved by the piece's shift, in the
    /// same panel `t` the offset is in.
    fn piece_transforms(
        &self,
        config: &crate::config::Config,
        #[cfg_attr(not(feature = "genomic"), allow(unused_variables))] view: &ChartView,
        pieces: &super::composite::DataPieces,
    ) -> [Option<super::frame::PieceTransform>; super::composite::MAX_DATA_PIECES] {
        let mut out = super::frame::no_piece_transforms();
        // A broken axis with whole markers (#895) gives every piece its own
        // transform too ([`Self::shifted_piece_maps`]).
        if !pieces.shifted() && !(pieces.whole_markers() && pieces.rects().len() > 1) {
            return out;
        }
        let base = data_render::scatter_transform_from_config(config);
        for (slot, transform) in out.iter_mut().zip(Self::shifted_piece_maps(base, pieces)) {
            *slot = transform.map(|transform| self.transform_binding(view, &transform));
        }
        out
    }

    /// The transform of each piece of `pieces` that a `Panels` axis shifts
    /// (#200), from the panel's `base`: its offset moved by the piece's
    /// shift, in the same panel `t` the offset is in. `None` for a piece
    /// drawn at `base`.
    fn shifted_piece_maps(
        base: data_render::ScatterTransform,
        pieces: &super::composite::DataPieces,
    ) -> [Option<data_render::ScatterTransform>; super::composite::MAX_DATA_PIECES] {
        let mut out = [None; super::composite::MAX_DATA_PIECES];
        // Markers drawn whole past the plot edge (#895) on a broken axis:
        // every piece draws at a transform of its own whose marker window
        // is its band, so each marker is drawn by the one piece it lies in.
        let windows = pieces.whole_markers() && pieces.rects().len() > 1;
        if !pieces.shifted() && !windows {
            return out;
        }
        for ((slot, shift), band) in out.iter_mut().zip(pieces.shifts()).zip(pieces.bands()) {
            if shift[0] == 0.0 && shift[1] == 0.0 && !windows {
                continue;
            }
            let mut transform = base;
            if windows {
                // The band is where the piece lies on screen, so the
                // unshifted map places it; the shift below only moves the
                // piece's samples into it.
                transform.marker_window = base.marker_window_of(*band);
            }
            for axis in 0..2 {
                transform.data_to_panel_offset[axis] +=
                    (shift[axis] * f64::from(base.data_to_panel_scale[axis])) as f32;
            }
            *slot = Some(transform);
        }
        out
    }

    /// `transform`'s uniform and the group 0 bind groups over it: the plain
    /// one and, on a panel with a genomic axis, the genomic one beside the
    /// panel's start table (#645).
    #[cfg_attr(not(feature = "genomic"), allow(unused_variables))]
    fn transform_binding(
        &self,
        view: &ChartView,
        transform: &data_render::ScatterTransform,
    ) -> super::frame::PieceTransform {
        let buffer = TrackedBuffer::new(
            self.gpu_ledger,
            GpuResourceKind::Uniform,
            data_render::create_scatter_transform_uniform_buffer(self.device, transform),
        );
        let bind_group = data_render::create_scatter_transform_bind_group(
            self.device,
            self.transform_bgl,
            &buffer,
        );
        #[cfg(feature = "genomic")]
        let genomic_bind_group = view.genomic.as_ref().map(|genomic| {
            data_render::create_genomic_transform_bind_group(
                self.device,
                &data_render::create_genomic_transform_bind_group_layout(self.device),
                &buffer,
                genomic.buffer(),
            )
        });
        #[cfg(not(feature = "genomic"))]
        let genomic_bind_group = None;
        super::frame::PieceTransform {
            _buffer: buffer,
            bind_group,
            genomic_bind_group,
        }
    }

    /// The transforms of each series of `series` drawn beside its data
    /// (#903, `SeriesConfig::pixel_offset`) or dimmed by the selection look
    /// (#1040, `RowsLook::Dim`): the panel's transform, and each shifted
    /// `Panels` piece's, moved by the offset times the view's display or
    /// export scale and carrying the series' fade. `None` for a series at
    /// its data and full opacity; an empty list, with no allocation, when
    /// every series is, so such a panel costs nothing more. Validation
    /// admits an offset only on an xy series of a rectangular panel.
    fn series_transforms(
        &self,
        config: &crate::config::Config,
        view: &ChartView,
        pieces: &super::composite::DataPieces,
        series: &[Series<'_>],
    ) -> Vec<Option<Arc<super::frame::SeriesTransform>>> {
        let dim = |s: &Series<'_>| {
            super::selection_prepare::series_dim_opacity(self.pool, config, s.config)
        };
        if !series
            .iter()
            .any(|s| s.config.has_pixel_offset() || dim(s).is_some())
        {
            return Vec::new();
        }
        let base = data_render::scatter_transform_from_config(config);
        let piece_maps = Self::shifted_piece_maps(base, pieces);
        series
            .iter()
            .map(|s| {
                let opacity = dim(s);
                if !s.config.has_pixel_offset() && opacity.is_none() {
                    return None;
                }
                let offset = s.config.pixel_offset.map(|v| v * view.display_scale);
                let own = |transform: data_render::ScatterTransform| {
                    let moved = transform.moved_by_px(offset);
                    match opacity {
                        Some(opacity) => moved.faded(opacity),
                        None => moved,
                    }
                };
                // A moved, dimmed series' highlighted rows draw again at
                // its offset without the fade.
                let lit = (opacity.is_some() && s.config.has_pixel_offset()).then(|| {
                    let moved = |t: data_render::ScatterTransform| t.moved_by_px(offset);
                    Box::new(super::frame::SeriesTransform {
                        base: self.transform_binding(view, &moved(base)),
                        pieces: piece_maps.map(|piece| {
                            piece.map(|piece| self.transform_binding(view, &moved(piece)))
                        }),
                        lit: None,
                    })
                });
                Some(Arc::new(super::frame::SeriesTransform {
                    base: self.transform_binding(view, &own(base)),
                    pieces: piece_maps
                        .map(|piece| piece.map(|piece| self.transform_binding(view, &own(piece)))),
                    lit,
                }))
            })
            .collect()
    }

    /// The value-map buffers a mapped scatter series on a 3D chart binds
    /// beside the camera (#132): the series' own when it has a value map,
    /// else the renderer's neutral ones; `None` for a plain series.
    pub(super) fn scatter_value_map_buffers(
        &self,
        cfg: &SeriesConfig,
        mapped: bool,
    ) -> Option<&data_render::PointValueMapBuffers> {
        if !mapped {
            return None;
        }
        let scatter = extract_scatter(&cfg.render_type)?;
        if scatter.point_color_map.is_none() && scatter.point_size_map.is_none() {
            return Some(self.neutral_point_value_map_buffers);
        }
        self.value_map_cache
            .get(cfg.series_id.as_str())
            .map(|scratch| &scratch.buffers)
    }

    /// The value columns and group-3 bind group a mapped scatter draw binds.
    ///
    /// `None` everywhere when the series draws through the plain pipeline. With
    /// a style map but no value map the renderer's neutral group is bound; with
    /// a value map the columns are looked up and length-checked the way the
    /// style-index column is, and the bind group is the one
    /// `ensure_value_map_scratch` resolved.
    #[allow(clippy::type_complexity)]
    pub(super) fn scatter_value_map_columns<'a>(
        &'a self,
        cfg: &SeriesConfig,
        mapped: bool,
        count: usize,
        lookup: &mut impl FnMut(&str) -> Result<ColumnHandle>,
    ) -> Result<(
        Option<ColumnHandle>,
        Option<ColumnHandle>,
        Option<&'a wgpu::BindGroup>,
    )> {
        if !mapped {
            return Ok((None, None, None));
        }
        let scatter = extract_scatter(&cfg.render_type)
            .ok_or(FiggyError::internal("a mapped series has points"))?;
        if scatter.point_color_map.is_none() && scatter.point_size_map.is_none() {
            return Ok((None, None, Some(self.neutral_point_value_map_bg)));
        }
        let mut value_column = |column: &ColumnId, what: &str| -> Result<ColumnHandle> {
            let handle = lookup(column)?;
            if handle.len_values < count {
                return Err(FiggyError::InvalidSeriesConfig {
                    series_id: cfg.series_id.clone(),
                    kind: crate::RuleKind::PointMapColumnShort {
                        what: what.to_string(),
                        column: column.to_string(),
                        len: handle.len_values as u64,
                        need: count as u64,
                    },
                });
            }
            Ok(handle)
        };
        let color_value = scatter
            .point_color_map
            .as_ref()
            .map(|map| value_column(&map.column, "point colour map"))
            .transpose()?;
        let size_value = scatter
            .point_size_map
            .as_ref()
            .map(|map| value_column(&map.column, "point size map"))
            .transpose()?;
        let scratch = self
            .value_map_cache
            .get(cfg.series_id.as_str())
            .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                series_id: cfg.series_id.clone(),
                kind: crate::RuleKind::StreamedPointValueMap,
            })?;
        Ok((color_value, size_value, Some(&scratch.bind_group)))
    }
}

/// A 3D panel's camera uniform for a composite target the size of `panel`,
/// or `None` for a flat panel: the resident key compares it, and the
/// composite's surfaces draw with it.
pub(super) fn panel_camera(
    config: &Config,
    panel: Rect,
) -> Option<data_render::surface_mesh::View3dGpu> {
    let target = (
        (f64::from(panel.x), f64::from(panel.y)),
        (f64::from(panel.width), f64::from(panel.height)),
    );
    data_render::surface_mesh::view3d_gpu(config, target, target)
}

/// Whether a panel's composite needs the stencil attachment: a ternary
/// chart with a region fill among its series.
pub(super) fn panel_stencil(config: &Config, series: &[Series<'_>]) -> bool {
    config.ternary().is_some()
        && series
            .iter()
            .any(|series| series.config.render_type.ternary_region().is_some())
}

/// The depth-stencil attachment of a 3D panel's composite, charged with
/// the composite; the lighting pass (#564) reads it when `sampled`.
pub(super) fn create_composite_depth(
    device: &wgpu::Device,
    ledger: &Arc<crate::gpu_memory::GpuLedger>,
    (w, h): (u32, u32),
    sample_count: u32,
    sampled: bool,
) -> TrackedTexture {
    TrackedTexture::new(
        ledger,
        if sample_count > 1 {
            GpuResourceKind::MsaaTarget
        } else {
            GpuResourceKind::PanelTexture
        },
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("panel composite depth-stencil"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: data_render::surface_mesh::DEPTH_STENCIL_FORMAT,
            usage: if sampled {
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
            } else {
                wgpu::TextureUsages::RENDER_ATTACHMENT
            },
            view_formats: &[],
        }),
    )
}

/// How many series passes of the ink masks (#381) one command buffer holds
/// before it is submitted and the next one begins: a batching parameter of
/// the recording, so a mask's work does not grow one command buffer with
/// the series count. Every series is recorded whatever the count (rule 10).
const INK_MASK_PASSES_PER_SUBMIT: usize = 64;

/// Which steps of a panel's data a composite pass draws: every step, or
/// one of the two the frame draws in order, the fills (with the ternary
/// region fills under them) and then the bodies (with a 3D panel's
/// surfaces). The ink mask records each step series by series, so a
/// marker over a later series' fill stays the owner (#381).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CompositeSteps {
    All,
    Fills,
    Bodies,
}

/// The attachments of a panel composite pass.
pub(super) struct PanelCompositeTargets<'t> {
    pub(super) color: &'t wgpu::TextureView,
    pub(super) resolve: Option<&'t wgpu::TextureView>,
    /// A 3D panel's depth-stencil attachment.
    pub(super) depth: Option<&'t wgpu::TextureView>,
    /// The ink mask's series passes (#381): `Some(carried)` keeps a 3D
    /// panel's depth for the next series, and `carried` loads it from the
    /// series before instead of clearing it. `None` (the resident display
    /// and the export) clears it and discards it after the pass. A flat
    /// panel's stencil is always cleared and discarded.
    pub(super) depth_carried: Option<bool>,
    /// A 3D panel's lighting pass follows (#564): the colour target is
    /// stored unresolved and the depth stored, both for that pass, which
    /// resolves. False draws exactly as before.
    pub(super) post: bool,
    /// The ink mask's box (#692): the pass draws only inside it, in panel
    /// pixels, so the fragments the pick never reads are not shaded. `None`
    /// (the resident display and the export) draws the whole data area.
    pub(super) clip: Option<Rect>,
    /// One of a flat panel's four 1-sample passes (#978): `Some(k)` draws
    /// pass `k` ([`super::frame::pass_viewport`]). `None` draws the panel
    /// as before.
    pub(super) pass: Option<usize>,
    /// Where the panel's lines drawn as one shape (#1028) gather their
    /// coverage. `None` draws their pieces as every other stroke's.
    pub(super) coverage: Option<LineCoverageTargets<'t>>,
}

/// What a panel composite needs to draw its lines as one shape (#1028):
/// the device that creates the coverage target, for the composite's
/// duration, at the colour target's `sample_count`, charged to `ledger`.
#[derive(Clone, Copy)]
pub(super) struct LineCoverageTargets<'t> {
    pub(super) device: &'t wgpu::Device,
    pub(super) ledger: &'t Arc<crate::gpu_memory::GpuLedger>,
    pub(super) sample_count: u32,
}

impl LineCoverageTargets<'_> {
    /// The coverage target of a `(w, h)` colour target: four channels (one
    /// per shape line of a coverage pass) at
    /// [`data_render::LINE_COVERAGE_FORMAT`], read back by the composite,
    /// with its view and the composite's bind group. Transient, like the
    /// ink mask's layer: dropped once the composite is recorded, held by the
    /// commands until they run.
    fn create(&self, (w, h): (u32, u32)) -> (TrackedTexture, wgpu::TextureView, wgpu::BindGroup) {
        let texture = TrackedTexture::new(
            self.ledger,
            if self.sample_count > 1 {
                GpuResourceKind::MsaaTarget
            } else {
                GpuResourceKind::PanelTexture
            },
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("figgy line coverage"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: self.sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: data_render::LINE_COVERAGE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }),
        );
        let view = texture.create_view(&Default::default());
        let bind_group =
            data_render::create_line_coverage_bind_group(self.device, &view, self.sample_count > 1);
        (texture, view, bind_group)
    }
}

/// How a panel composite splits its bodies pass on an Apple GPU (#978):
/// past `budget` line stroke segments the pass becomes several passes over
/// the same draw order, each but the last stored and submitted in its own
/// command buffer, so no single command buffer holds the GPU for long. See
/// [`super::device::RendererDeviceCaps::stroke_split`].
#[derive(Clone, Copy)]
pub(super) struct StrokeSplit<'a> {
    pub(super) device: &'a wgpu::Device,
    pub(super) queue: &'a wgpu::Queue,
    pub(super) budget: u64,
}

impl<'a> StrokeSplit<'a> {
    /// The split for a target, `None` where the device does not split.
    pub(super) fn of(
        caps: &RendererDeviceCaps,
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        multisampled: bool,
    ) -> Option<Self> {
        caps.stroke_split_budget(multisampled).map(|budget| Self {
            device,
            queue,
            budget: budget.max(1),
        })
    }
}

/// The renderer's own measurements only (`test-internals`, #978): with
/// `FIGGY_TEST_STROKE_SPLIT_TRACE=1`, print when each split submit but the
/// last finishes on the GPU, in ms since the process first split. The
/// last pass goes out with the caller's own submit.
#[cfg(all(feature = "test-internals", not(target_arch = "wasm32")))]
fn trace_split_submit(queue: &wgpu::Queue, pass: u64, passes: u64) {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    if std::env::var_os("FIGGY_TEST_STROKE_SPLIT_TRACE").is_none() {
        return;
    }
    let start = *START.get_or_init(std::time::Instant::now);
    let submitted = start.elapsed().as_secs_f64() * 1e3;
    queue.on_submitted_work_done(move || {
        let done = start.elapsed().as_secs_f64() * 1e3;
        eprintln!(
            "stroke split: pass {pass}/{passes} submitted {submitted:.1} ms, done {done:.1} ms"
        );
    });
}

/// The lighting pass's scissor (#564): the panel's data area, relative to
/// the panel and clamped to its `(w, h)` composite, as `[x, y, w, h]`.
pub(super) fn lighting_scissor(area: Rect, (w, h): (u32, u32)) -> [u32; 4] {
    let x = area.x.min(w);
    let y = area.y.min(h);
    [x, y, area.width.min(w - x), area.height.min(h - y)]
}

/// Where a panel's four 1-sample passes (#978) draw and what averages them.
pub(super) struct FourPassTargets<'t> {
    pub(super) device: &'t wgpu::Device,
    /// Charged for the passes' line coverage target (#1028).
    pub(super) ledger: &'t Arc<crate::gpu_memory::GpuLedger>,
    pub(super) average: &'t super::frame::FourPassAverage,
    /// The passes' layers ([`super::frame::passes_texture`]).
    pub(super) passes: &'t wgpu::Texture,
    /// The one-sample texture the average is written to.
    pub(super) target: &'t wgpu::TextureView,
    /// The ink mask's box, as in [`PanelCompositeTargets::clip`].
    pub(super) clip: Option<Rect>,
}

/// Draw a flat panel's composite as four 1-sample passes, each into its
/// layer of `targets.passes` with its viewport moved to its sample, and
/// average them into `targets.target` as a 4x resolve averages the samples
/// (#978). Each pass splits at the one-sample budget on its own.
pub(super) fn draw_panel_four_passes(
    encoder: &mut wgpu::CommandEncoder,
    targets: FourPassTargets<'_>,
    (w, h): (u32, u32),
    data: &super::composite::DataPieces,
    series: super::composite::PieceSeries<'_, '_>,
    steps: CompositeSteps,
    split: Option<StrokeSplit<'_>>,
) {
    for k in 0..super::frame::PASSES {
        let layer = super::frame::layer_view(targets.passes, k);
        draw_panel_composite(
            encoder,
            PanelCompositeTargets {
                color: &layer,
                resolve: None,
                depth: None,
                depth_carried: None,
                post: false,
                clip: targets.clip,
                pass: Some(k as usize),
                coverage: Some(LineCoverageTargets {
                    device: targets.device,
                    ledger: targets.ledger,
                    sample_count: 1,
                }),
            },
            (w, h),
            data,
            series,
            steps,
            split,
        );
    }
    targets.average.record(
        targets.device,
        encoder,
        targets.passes,
        targets.target,
        targets.clip.unwrap_or(Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        }),
    );
}

/// Draw one panel's bodies into its composite: cleared, scissored to the
/// data area. A 3D panel draws its surfaces with the depth test; a flat one
/// its series bodies, after the ternary region fills when its attachment
/// carries the stencil. Shared by the resident display and the export.
pub(super) fn draw_panel_composite(
    encoder: &mut wgpu::CommandEncoder,
    targets: PanelCompositeTargets<'_>,
    (w, h): (u32, u32),
    data: &super::composite::DataPieces,
    series: super::composite::PieceSeries<'_, '_>,
    steps: CompositeSteps,
    split: Option<StrokeSplit<'_>>,
) {
    let fills = steps != CompositeSteps::Bodies;
    let bodies = steps != CompositeSteps::Fills;
    let issue_bodies = |pass: &mut wgpu::RenderPass<'_>,
                        list: &[data_render::SeriesLayers<'_>],
                        markers: Option<data_render::MarkerScissor>,
                        cursor: &mut data_render::DrawCursor<'_>| match steps
    {
        CompositeSteps::All => data_render::issue_series_bodies_in(pass, list, markers, cursor),
        CompositeSteps::Fills => data_render::issue_series_fills_in(pass, list, cursor),
        CompositeSteps::Bodies => {
            data_render::issue_series_bodies_without_fills_in(pass, list, markers, cursor)
        }
    };
    let three_d = series
        .piece(0)
        .iter()
        .any(data_render::SeriesLayers::draws_3d);
    // A flat panel with the stencil attachment (a ternary chart with a
    // region fill) draws in two passes: the region fills into the stencil,
    // then its bodies with the 2D pipelines, which carry no depth-stencil
    // state and so cannot join a pass that has the attachment. The colour
    // target is kept between the two and resolved by the second.
    let two_passes = targets.depth.is_some() && !three_d;
    // Each piece of the data area in turn (#200): the whole area on an
    // unbroken chart.
    // An ink mask's box cuts every piece (#692); a piece outside it is
    // not drawn.
    let clip = targets.clip.unwrap_or(Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    });
    let cut = |piece: &Rect| {
        let x0 = piece.x.max(clip.x);
        let y0 = piece.y.max(clip.y);
        let x1 = piece
            .x
            .saturating_add(piece.width)
            .min(clip.x.saturating_add(clip.width))
            .min(w);
        let y1 = piece
            .y
            .saturating_add(piece.height)
            .min(clip.y.saturating_add(clip.height))
            .min(h);
        (x0 < x1 && y0 < y1).then(|| Rect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        })
    };
    // Markers drawn whole past the plot edge (#895): under the whole
    // composite, within the ink mask's box, each piece's transform hiding
    // the markers centred outside it.
    let whole = Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    };
    // A moved pass (#978) draws into a texture with a margin round the
    // panel: its viewport and every scissor sit `margin` pixels in.
    let moved = targets.pass;
    let margin = if moved.is_some() {
        data_render::centre::PASS_MARGIN
    } else {
        0
    };
    let markers = |piece: &Rect| {
        let wide = cut(&whole).filter(|_| data.whole_markers())?;
        Some(data_render::MarkerScissor {
            piece: [
                piece.x + margin,
                piece.y + margin,
                piece.width,
                piece.height,
            ],
            markers: [wide.x + margin, wide.y + margin, wide.width, wide.height],
        })
    };
    let scissor = |pass: &mut wgpu::RenderPass<'_>, piece: &Rect| {
        match moved {
            Some(k) => super::frame::pass_viewport(pass, (w, h), k),
            None => pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0),
        }
        pass.set_scissor_rect(
            piece.x + margin,
            piece.y + margin,
            piece.width,
            piece.height,
        );
    };
    // Each piece with the series layers it is drawn with.
    let pieces = || {
        data.rects()
            .iter()
            .enumerate()
            .filter_map(|(k, piece)| Some((cut(piece)?, series.piece(k))))
    };
    // A lighting pass that follows resolves the target itself (#564).
    let resolve = targets.resolve.filter(|_| !targets.post);
    let final_store = if resolve.is_some() {
        wgpu::StoreOp::Discard
    } else {
        wgpu::StoreOp::Store
    };
    // The panel's lines drawn as one shape (#1028), in draw order, each
    // with its piece: a flat panel's bodies with a coverage target.
    let mut shapes = Vec::new();
    if let Some(coverage) = targets.coverage.filter(|_| bodies && !three_d) {
        for (piece, list) in pieces() {
            data_render::for_each_shape_line([(0, list)], |_, line| {
                shapes.push((piece, line));
            });
        }
        if !shapes.is_empty() {
            // The coverage target matches the colour target: the panel, or
            // a moved pass's layer with its margin.
            let size = if moved.is_some() {
                super::frame::passes_extent((w, h))
            } else {
                (w, h)
            };
            let (_texture, coverage_view, coverage_bg) = coverage.create(size);
            if two_passes {
                // The region fills, into the stencil, as below.
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("panel composite"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: targets.color,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: targets.depth.map(|view| {
                        wgpu::RenderPassDepthStencilAttachment {
                            view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(0),
                                store: wgpu::StoreOp::Discard,
                            }),
                        }
                    }),
                    ..Default::default()
                });
                if fills {
                    for (piece, series_list) in pieces() {
                        scissor(&mut pass, &piece);
                        data_render::issue_series_regions(&mut pass, series_list);
                    }
                }
            }
            // Submit what is recorded and go on in a new command buffer, as
            // a split pass does (#978).
            let submit = |encoder: &mut wgpu::CommandEncoder, split: &StrokeSplit<'_>| {
                let full = std::mem::replace(
                    encoder,
                    split
                        .device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("panel composite split"),
                        }),
                );
                split.queue.submit([full.finish()]);
            };
            let budget = split.filter(|_| bodies).map(|split| split.budget);
            // Four lines per coverage pass, or as many as every shape line
            // of the panel has strokes for (a chart that had fewer such
            // lines created fewer); the image is the same either way.
            let channels = shapes
                .iter()
                .filter_map(|(_, line)| line.coverage.as_ref())
                .map(data_render::LineCoverage::channels)
                .min()
                .unwrap_or(1)
                .clamp(1, data_render::LINE_COVERAGE_CHANNELS);
            let windows = shapes.len().div_ceil(channels);
            fn begin_coverage<'e>(
                encoder: &'e mut wgpu::CommandEncoder,
                view: &wgpu::TextureView,
                load: wgpu::LoadOp<wgpu::Color>,
            ) -> wgpu::RenderPass<'e> {
                encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("panel line coverage"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
            }
            let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            for window in 0..windows {
                // The coverage pass of this window's group: up to four
                // shape lines, each into its channel of the cleared target,
                // each sample keeping its largest coverage. The composites
                // of the group before are drawn, so the target is free.
                // (`for_each_shape_line` gives only lines with coverage.)
                let group = || {
                    shapes
                        .iter()
                        .enumerate()
                        .skip(window * channels)
                        .take(channels)
                        .filter_map(|(i, &(piece, line))| {
                            Some((i % channels, piece, line, line.coverage.as_ref()?))
                        })
                };
                match budget {
                    // One pass for the group.
                    None => {
                        let mut pass = begin_coverage(encoder, &coverage_view, clear);
                        for (channel, piece, line, stroke) in group() {
                            scissor(&mut pass, &piece);
                            let n = data_render::line_segment_count(line);
                            data_render::draw_line_coverage_range(
                                &mut pass,
                                line,
                                stroke,
                                channel,
                                0..n,
                            );
                        }
                    }
                    // Split at the budget like the panel (#978): a pass
                    // and a submit per part of each line.
                    Some(chunk) => {
                        let chunk = chunk.max(1);
                        let mut first = true;
                        for (channel, piece, line, stroke) in group() {
                            let n = u64::from(data_render::line_segment_count(line));
                            for part in 0..n.div_ceil(chunk).max(1) {
                                if !first && let Some(split) = split.as_ref() {
                                    submit(encoder, split);
                                }
                                let mut pass = begin_coverage(
                                    encoder,
                                    &coverage_view,
                                    if first { clear } else { wgpu::LoadOp::Load },
                                );
                                first = false;
                                scissor(&mut pass, &piece);
                                let lo = part.saturating_mul(chunk);
                                let hi = lo.saturating_add(chunk).min(n);
                                data_render::draw_line_coverage_range(
                                    &mut pass,
                                    line,
                                    stroke,
                                    channel,
                                    lo as u32..hi as u32,
                                );
                            }
                        }
                    }
                }
                // The window's draws, split at the budget as below.
                let total = data_render::shape_window_segments(
                    pieces().map(|(_, list)| list),
                    window as u32,
                    channels as u32,
                );
                let passes = match budget {
                    Some(budget) if total > budget => total.div_ceil(budget),
                    _ => 1,
                };
                for k in 0..passes {
                    let last_here = k + 1 == passes;
                    let last = last_here && window + 1 == windows;
                    let mut cursor = if passes == 1 {
                        data_render::DrawCursor::all()
                    } else {
                        let budget = budget.unwrap_or(u64::MAX);
                        data_render::DrawCursor::window(
                            k * budget,
                            if last_here {
                                u64::MAX
                            } else {
                                (k + 1) * budget
                            },
                        )
                    }
                    .in_shape_window(
                        window as u32,
                        channels as u32,
                        &coverage_bg,
                    );
                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("panel composite shapes"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: targets.color,
                                depth_slice: None,
                                resolve_target: if last { resolve } else { None },
                                ops: wgpu::Operations {
                                    load: if window == 0 && k == 0 && !two_passes {
                                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                                    } else {
                                        wgpu::LoadOp::Load
                                    },
                                    store: if last {
                                        final_store
                                    } else {
                                        wgpu::StoreOp::Store
                                    },
                                },
                            })],
                            ..Default::default()
                        });
                        for (piece, series_list) in pieces() {
                            scissor(&mut pass, &piece);
                            issue_bodies(&mut pass, series_list, markers(&piece), &mut cursor);
                        }
                    }
                    if !last_here && let Some(split) = split.as_ref() {
                        submit(encoder, split);
                    }
                }
            }
            return;
        }
    }
    // An Apple GPU splits a flat panel's bodies pass when its line strokes
    // hold more segments than the budget (#978); a 3D panel, and every
    // panel on any other GPU, draws in one pass as before.
    let split = split.filter(|_| !three_d && bodies).and_then(|split| {
        let total: u64 = pieces()
            .map(|(_, list)| data_render::series_line_segments(list))
            .sum();
        (total > split.budget).then_some((split, total))
    });
    if split.is_none() || two_passes {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("panel composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: targets.color,
                depth_slice: None,
                resolve_target: if two_passes { None } else { resolve },
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: if two_passes {
                        wgpu::StoreOp::Store
                    } else {
                        final_store
                    },
                },
            })],
            depth_stencil_attachment: targets.depth.map(|view| {
                // A 3D panel's ink mask draws one series per pass and keeps
                // the depth between them (#381).
                let carried = targets.depth_carried.filter(|_| three_d);
                wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations {
                        load: if carried == Some(true) {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(1.0)
                        },
                        store: if carried.is_some() || targets.post {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }
            }),
            ..Default::default()
        });
        // The ternary region fills first, into the stencil, under every
        // fill and body; a 3D panel then draws its surfaces, a flat one
        // its bodies (in the second pass when the stencil is attached).
        for (piece, series_list) in pieces() {
            scissor(&mut pass, &piece);
            if targets.depth.is_some() && fills {
                data_render::issue_series_regions(&mut pass, series_list);
            }
            if three_d {
                if bodies {
                    data_render::issue_series_surfaces(&mut pass, series_list);
                }
            } else if !two_passes {
                issue_bodies(
                    &mut pass,
                    series_list,
                    markers(&piece),
                    &mut data_render::DrawCursor::all(),
                );
            }
        }
    }
    if let Some((split, total)) = split {
        // The same draw order as one pass, cut into windows of `budget`
        // stroke segments: the multisampled target is stored between the
        // passes and resolved only by the last, so the image is the one an
        // unsplit pass draws.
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
                    label: Some("panel composite split"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: targets.color,
                        depth_slice: None,
                        resolve_target: if last { resolve } else { None },
                        ops: wgpu::Operations {
                            // After the stencil pass the target holds the
                            // region fills.
                            load: if k == 0 && !two_passes {
                                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: if last {
                                final_store
                            } else {
                                wgpu::StoreOp::Store
                            },
                        },
                    })],
                    ..Default::default()
                });
                for (piece, series_list) in pieces() {
                    scissor(&mut pass, &piece);
                    issue_bodies(&mut pass, series_list, markers(&piece), &mut cursor);
                }
            }
            if !last {
                let full = std::mem::replace(
                    encoder,
                    split
                        .device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("panel composite split"),
                        }),
                );
                split.queue.submit([full.finish()]);
                #[cfg(all(feature = "test-internals", not(target_arch = "wasm32")))]
                trace_split_submit(split.queue, k + 1, passes);
            }
        }
        return;
    }
    if two_passes {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("panel composite bodies"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: targets.color,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: final_store,
                },
            })],
            ..Default::default()
        });
        for (piece, series_list) in pieces() {
            scissor(&mut pass, &piece);
            issue_bodies(
                &mut pass,
                series_list,
                markers(&piece),
                &mut data_render::DrawCursor::all(),
            );
        }
    }
}
