//! Arc prefix preparation for dashed and stylized lines: the prefix cache,
//! its keys and the ensure_arc_prefix path.

use super::*;

/// A dashed series' GPU arc-length prefix: the buffer (bound as the line
/// pipeline's vertex slots 4/5) and its used byte length.
pub(in crate::renderer) type ArcPrefix = (wgpu::Buffer, u64);

pub(in crate::renderer) const ARC_PREFIX_CACHE_LIMIT: usize = 256;

pub(in crate::renderer) const ARC_RESULT_CACHE_LIMIT_PER_SERIES: usize = 8;

/// The arc slot pitch of a streamline series' arrowheads in render pixels:
/// their spacing at `display_scale`, or `None` without arrowheads. The draw
/// and the pick scan the arc with it, so they share the cache entry.
pub(in crate::renderer) fn streamline_arrow_pitch(
    render_type: &DataRenderType,
    display_scale: f32,
) -> Option<f32> {
    let arrows = render_type.streamlines()?.arrows?;
    Some((arrows.spacing_px * display_scale).max(1e-3))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::renderer) struct ArcResultKey {
    pub(in crate::renderer) n: u32,
    pub(in crate::renderer) x_base: u32,
    pub(in crate::renderer) y_base: u32,
    pub(in crate::renderer) pool_layout_generation: u64,
    pub(in crate::renderer) x_allocation_epoch: u64,
    pub(in crate::renderer) y_allocation_epoch: u64,
    /// The arc scan reads the first 64 bytes of `ScatterTransform`, its
    /// polar words (`polar_angle`, `polar_extent`), its ternary words
    /// (`ternary_lt`, `ternary_r`) and its break words (`breaks`,
    /// `break_info`, #200); the style parameters are left out, so a style
    /// change does not retraverse the data.
    pub(in crate::renderer) geometry_transform_bits: [u32; 16],
    pub(in crate::renderer) polar_transform_bits: [u32; 8],
    pub(in crate::renderer) ternary_transform_bits: [u32; 8],
    /// The broken axes' cut table and info (#200): a cut moves every
    /// sample past it, so the arc lengths change with it.
    pub(in crate::renderer) break_transform_bits: [u32; 28],
    /// The probability codes (#209): an axis' scale moves every sample.
    pub(in crate::renderer) probability_transform_bits: [u32; 4],
    /// A ternary line's third component or a 3D line's height: its element
    /// base and allocation epoch (the chord lengths are measured through it).
    pub(in crate::renderer) c: Option<(u32, u64)>,
    /// A genomic line's axis and the issued stamp of the start table it was
    /// measured through (#645): an order, hide, gap or length edit
    /// rewrites the table and moves every sample.
    pub(in crate::renderer) genomic: Option<(u32, u64)>,
    /// A 3D line's camera (#132): the projected chords change with it.
    pub(in crate::renderer) view3d_bits:
        Option<[u32; std::mem::size_of::<data_render::surface_mesh::View3dGpu>() / 4]>,
    pub(in crate::renderer) star_pitch_bits: Option<u32>,
    /// Step interpolation mode: a stepped path has a different arc length.
    pub(in crate::renderer) step_mode: u32,
}

/// The third column a line's arc is measured with (#132): a ternary
/// series' third component, or a 3D series' height with the panel's camera.
#[derive(Clone, Copy)]
pub(in crate::renderer) enum ArcThird<'a> {
    Ternary(&'a str),
    Height(&'a str, &'a data_render::surface_mesh::View3dGpu),
    /// A genomic line's segment column, its axis (0 = x, 1 = y) and the
    /// panel's start table: its stamp and buffer (#645).
    #[cfg_attr(not(feature = "genomic"), allow(dead_code))]
    /// Its last field: whether an axis of the table compresses (#670).
    Genomic(&'a str, u32, u64, &'a wgpu::Buffer, bool),
}

impl<'a> ArcThird<'a> {
    fn column(self) -> &'a str {
        match self {
            ArcThird::Ternary(id) | ArcThird::Height(id, _) | ArcThird::Genomic(id, ..) => id,
        }
    }

    fn camera(self) -> Option<&'a data_render::surface_mesh::View3dGpu> {
        match self {
            ArcThird::Height(_, camera) => Some(camera),
            ArcThird::Ternary(_) | ArcThird::Genomic(..) => None,
        }
    }

    fn genomic(self) -> Option<data_render::line_arc::ArcGenomic<'a>> {
        match self {
            ArcThird::Genomic(_, axis, _, starts, compressed) => {
                Some(data_render::line_arc::ArcGenomic {
                    starts,
                    axis,
                    compressed,
                })
            }
            ArcThird::Ternary(_) | ArcThird::Height(..) => None,
        }
    }
}

pub(in crate::renderer) struct ArcResultEntry {
    pub(in crate::renderer) key: ArcResultKey,
    pub(in crate::renderer) scratch: data_render::line_arc::ArcScratch,
}

/// Whether a draw of `series` under `style` scans its arc prefix: a dashed
/// line, a streamline's arrowheads or a style that walks the arc (sketch,
/// milkyway) on a drawn line. Also returns whether the series draws a line
/// and the arrowheads' slot pitch: streamline arrowheads sit on arc slots,
/// so the scan runs with their spacing in render pixels as the slot pitch,
/// and its indirect kernel counts the slots.
pub(in crate::renderer) fn series_arc_need(
    style: &crate::config::DrawStyle,
    series: &Series<'_>,
) -> (bool, bool, Option<f32>) {
    let cfg = series.config;
    let line = effective_series_primitives(style, &cfg.render_type).line;
    let dashed = line
        && extract_line(&cfg.render_type)
            .is_some_and(|l| !matches!(l.line_style, LineStylePreset::Solid));
    let arrow_pitch = line
        .then(|| streamline_arrow_pitch(&cfg.render_type, series.style.display_scale))
        .flatten();
    let wanted = dashed
        || arrow_pitch.is_some()
        || (style_variant(style).is_some_and(|v| v.needs_arc_prefix) && line);
    (wanted, line, arrow_pitch)
}

/// A genomic line's arc input (#645): its segment column, its axis and the
/// panel's start table. `None` for a line on no genomic axis, and without
/// the `genomic` feature.
#[cfg_attr(not(feature = "genomic"), allow(unused_variables))]
fn genomic_arc_third<'a>(cfg: &'a SeriesConfig, item: &'a PanelDraw<'_>) -> Option<ArcThird<'a>> {
    #[cfg(feature = "genomic")]
    {
        let starts = item
            .view
            .genomic
            .as_ref()
            .filter(|starts| starts.matches(item.chart_config))?;
        let (column, axis) = match (&cfg.x_segment_column, &cfg.y_segment_column) {
            (Some(x), None) => (x.as_str(), 0),
            (None, Some(y)) => (y.as_str(), 1),
            _ => return None,
        };
        Some(ArcThird::Genomic(
            column,
            axis,
            starts.stamp(),
            starts.buffer(),
            data_render::genomic_compressed(item.chart_config),
        ))
    }
    #[cfg(not(feature = "genomic"))]
    None
}

impl PrepareContext<'_> {
    pub(in crate::renderer) fn prepare_arc_items(
        &mut self,
        items: &[PanelDraw<'_>],
        panels: &mut [PreparedPanelProducts],
    ) -> Result<()> {
        if items.len() != panels.len() {
            return Err(FiggyError::internal("one prepared panel per draw item"));
        }
        for (item, products) in items.iter().zip(panels.iter_mut()) {
            let t = data_render::scatter_transform_from_config(item.chart_config);
            // Same snapshot for both GPU consumers of the transform: the
            // uniform the vertex shaders read and the arc dispatch below.
            // Written here (not via `update_transform`) so they cannot
            // desync within a frame.
            item.view.advance_stream_revision()?;
            let view_revision = item.view.advance_content_revision()?;
            data_render::update_scatter_transform(&self.queue, &item.view.transform_buffer, &t);
            // Milkyway lines also get the arc-driven star pass: the
            // candidate-slot pitch the indirect kernel sizes the dispatch
            // with (the star VS derives the same value from the transform).
            let star_pitch = match &item.chart_config.draw_style {
                crate::config::DrawStyle::Milkyway(c) => Some(
                    (data_render::line_arc::STAR_SLOT_PITCH_FACTOR * c.structure_scale).max(1e-3),
                ),
                _ => None,
            };
            // A 3D chart's camera for its panel (#132): the lines' chords
            // are measured as projected.
            let panel = item.view.panel_rect;
            let target = (
                (f64::from(panel.x), f64::from(panel.y)),
                (f64::from(panel.width), f64::from(panel.height)),
            );
            let camera = data_render::surface_mesh::view3d_gpu(item.chart_config, target, target);
            let mut per_series = Vec::with_capacity(item.series.len());
            for series in item.series {
                let cfg = series.config;
                let (arc_wanted, line, arrow_pitch) =
                    series_arc_need(&item.chart_config.draw_style, series);
                let arc = if arc_wanted {
                    self.ensure_arc_prefix(
                        &cfg.series_id,
                        &cfg.x_column,
                        &cfg.y_column,
                        match (&cfg.render_type, cfg.z_column.as_deref(), camera.as_ref()) {
                            (
                                crate::data_config::DataRenderType::Ternary(
                                    crate::data_config::TernarySeries { c_column, .. },
                                ),
                                _,
                                _,
                            ) => Some(ArcThird::Ternary(c_column.as_str())),
                            (_, Some(z), Some(camera)) => Some(ArcThird::Height(z, camera)),
                            // A genomic line is measured on its genomic
                            // axis (#645).
                            _ => genomic_arc_third(cfg, item),
                        },
                        &t,
                        if line {
                            arrow_pitch.or(star_pitch)
                        } else {
                            None
                        },
                        extract_line(&cfg.render_type)
                            .map_or(LineInterpolation::Linear, |l| l.interpolation),
                    )?
                } else {
                    None
                };
                per_series.push(PreparedArcSeries { arc });
            }
            products.arc = PreparedArcItem {
                view_revision,
                series: per_series,
            };
        }
        Ok(())
    }

    /// The `(x_base, y_base, n)` source layout for an arc scan over these
    /// columns right now — `None` when a column is missing or shorter than
    /// two points; an error when the scan cannot address the columns.
    pub(in crate::renderer) fn arc_source_layout(
        &self,
        x_id: &str,
        y_id: &str,
    ) -> Result<Option<(u32, u32, u32)>> {
        let (Some(x), Some(y)) = (self.pool.slot(x_id), self.pool.slot(y_id)) else {
            return Ok(None);
        };
        let (x_offset, x_len) = (x.values_offset(), x.len_values);
        let (y_offset, y_len) = (y.values_offset(), y.len_values);
        let n = x_len.min(y_len);
        if n < 2 {
            return Ok(None);
        }
        let n = lane_u32(n as u64, "line arc scan rows")?;
        // Pool offsets are 256-aligned bytes → exact f32 element indices.
        // Arc WGSL views the pool as f32 lanes; each logical value occupies
        // two lanes `(hi, lo)`, so `point_px(i)` applies the `i * 2` stride.
        let x_base = lane_u32(x_offset / 4, "line arc x column lane")?;
        let y_base = lane_u32(y_offset / 4, "line arc y column lane")?;
        Ok(Some((x_base, y_base, n)))
    }

    /// A transform that holds axis cuts, a probability or Web Mercator scale
    /// or polar coordinates is read by a set that holds them only (#299).
    /// Every entry admits its charts before it reaches a scan
    /// (`Renderer::admit_shaders`); one that did not fails here instead of
    /// measuring the path without them.
    pub(in crate::renderer) fn require_full_shaders(
        &self,
        transform: &data_render::ScatterTransform,
    ) -> Result<()> {
        if self.pipelines.shaders.set < transform.shader_set_needed() {
            return Err(FiggyError::internal(
                "a transform with axis cuts, a probability or Web Mercator scale or polar coordinates is read with a shader set that holds them",
            ));
        }
        Ok(())
    }

    /// Ensure the GPU arc-length prefix for one dashed line series and return
    /// the token-side snapshot: the prefix buffer slice, the owned star-pass
    /// handles (when the scratch has one), and the source-column layout the
    /// scan ran over. The whole computation runs on the GPU
    /// (`line_arc.wgsl` compute scan over the pool columns) — the data never
    /// returns to the CPU, keeping the pool's no-CPU-copy contract intact.
    /// Series longer than one chunk's dispatch capacity scan as sequential
    /// chunks linked by a carry buffer, so any pool-resident `n` is fine.
    ///
    /// A distinct scan input is dispatched once into new immutable buffers.
    /// An exact key hit reuses that result without traversing the columns. An
    /// old result is never rewritten: after `paint_prepared` records a buffer,
    /// the host may drop its [`PreparedFrame`] before submitting the command
    /// buffer, and the late submission must still see the recorded generation.
    ///
    /// `star_pitch`: `Some` adds the arc-driven star pass to the scratch
    /// (indirect args + VS bind group) and runs its kernel after the scan.
    /// Prepare passes `Some` only for Milkyway lines; `DrawStyle::Constellation`
    /// has no arc-prefix star pass.
    pub(in crate::renderer) fn ensure_arc_prefix(
        &mut self,
        series_id: &str,
        x_id: &str,
        y_id: &str,
        third: Option<ArcThird<'_>>,
        t: &data_render::ScatterTransform,
        star_pitch: Option<f32>,
        interpolation: LineInterpolation,
    ) -> Result<Option<PreparedArc>> {
        self.require_full_shaders(t)?;
        // The mode word: the step mode and, on a polar chart, the arc pieces
        // the transform carries.
        let step_mode = crate::line_step::mode_word_for(interpolation, t);
        // A column that is not resident, or a line too short to scan, has no
        // arc prefix.
        let Some((x_base, y_base, mut n)) = self.arc_source_layout(x_id, y_id)? else {
            return Ok(None);
        };
        // A ternary line's third component or a 3D line's height bounds the
        // polyline too.
        let c = match third.map(|third| third.column()) {
            Some(id) => {
                let (Some(slot), Some(epoch)) =
                    (self.pool.slot(id), self.pool.allocation_epoch(id))
                else {
                    return Ok(None);
                };
                n = n.min(lane_u32(slot.len_values as u64, "line arc third rows")?);
                if n < 2 {
                    return Ok(None);
                }
                Some((
                    lane_u32(slot.values_offset() / 4, "line arc third column lane")?,
                    epoch,
                ))
            }
            None => None,
        };
        let layout_generation = self.pool.layout_generation();
        let (Some(x_allocation_epoch), Some(y_allocation_epoch)) = (
            self.pool.allocation_epoch(x_id),
            self.pool.allocation_epoch(y_id),
        ) else {
            return Ok(None);
        };
        let transform_bits: [u32; std::mem::size_of::<data_render::ScatterTransform>() / 4] =
            bytemuck::cast(*t);
        let mut geometry_transform_bits = [0u32; 16];
        geometry_transform_bits.copy_from_slice(&transform_bits[..16]);
        let mut polar_transform_bits = [0u32; 8];
        polar_transform_bits.copy_from_slice(&transform_bits[28..36]);
        let mut ternary_transform_bits = [0u32; 8];
        ternary_transform_bits.copy_from_slice(&transform_bits[36..44]);
        let mut break_transform_bits = [0u32; 28];
        break_transform_bits.copy_from_slice(&transform_bits[44..72]);
        let mut probability_transform_bits = [0u32; 4];
        probability_transform_bits.copy_from_slice(&transform_bits[72..76]);
        let key = ArcResultKey {
            n,
            x_base,
            y_base,
            pool_layout_generation: layout_generation,
            x_allocation_epoch,
            y_allocation_epoch,
            geometry_transform_bits,
            polar_transform_bits,
            ternary_transform_bits,
            break_transform_bits,
            probability_transform_bits,
            c,
            genomic: match third {
                Some(ArcThird::Genomic(_, axis, stamp, ..)) => Some((axis, stamp)),
                _ => None,
            },
            view3d_bits: third
                .and_then(|third| third.camera())
                .map(|camera| bytemuck::cast(*camera)),
            star_pitch_bits: star_pitch.map(f32::to_bits),
            step_mode,
        };

        // Runaway-churn backstop: ids of long-removed series would otherwise
        // pin GPU memory forever. Exact-key results are immutable; new-key
        // inserts evict only through this bounded cache policy.
        let has_cached_series = self.arc_cache.contains_key(series_id);
        if self.arc_cache.len() > ARC_PREFIX_CACHE_LIMIT
            || (!has_cached_series && self.arc_cache.len() >= ARC_PREFIX_CACHE_LIMIT)
        {
            self.arc_cache.clear();
        }
        let results = self.arc_cache.entry(series_id.to_string()).or_default();
        if let Some(hit) = results.iter().find(|entry| entry.key == key) {
            let star = hit.scratch.star.as_ref().map(|star| PreparedStar {
                indirect: star.indirect.clone(),
                vs_bg: star.vs_bg.clone(),
            });
            return Ok(Some(PreparedArc {
                prefix: (
                    hit.scratch.arc.clone(),
                    u64::from(n) * data_render::line_arc::ARC_PAIR_BYTES,
                ),
                star,
                charge: hit.scratch.charge(),
            }));
        }

        #[cfg(test)]
        let chunk_override = self.arc_chunk_override;
        #[cfg(not(test))]
        let chunk_override = None;
        let set = self.pipelines.shaders.set;
        let camera = third.and_then(|third| third.camera());
        let arc_pipelines = self.arc_pipelines.get_or_insert_with(|| {
            data_render::line_arc::create_arc_scan_pipelines_2d_by_set(
                &self.device,
                self.pipeline_cache.as_ref(),
                set,
                &mut |_| {},
            )
        });
        // Only a 3D chart's line measures through the camera (#453).
        if camera.is_some() {
            arc_pipelines.ensure_seg_init_3d(
                &self.device,
                self.pipeline_cache.as_ref(),
                &mut |_| {},
            );
        }
        // Only a genomic line measures through the start table (#645).
        #[cfg(feature = "genomic")]
        if let Some(genomic) = third.and_then(|third| third.genomic()) {
            arc_pipelines.ensure_seg_init_genomic(
                &self.device,
                self.pipeline_cache.as_ref(),
                &mut |_| {},
                genomic.compressed,
            );
        }
        let arc_pipelines: &data_render::line_arc::ArcScanPipelines = arc_pipelines;
        let scratch = data_render::line_arc::ArcScratch::build(
            &self.device,
            &self.gpu_ledger,
            arc_pipelines,
            self.pool.buffer(),
            n,
            x_base,
            y_base,
            self.caps.max_compute_workgroups_per_dimension,
            chunk_override,
            star_pitch.is_some().then_some(&self.star_data_bgl),
            step_mode,
            c.map_or(0, |(base, _)| base),
            camera,
            third.and_then(|third| third.genomic()),
        )?
        .ok_or(FiggyError::internal(
            "the arc scan has a dispatch grid (try_new rejects zero-limit adapters)",
        ))?;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("figgy line arc encoder"),
            });
        scratch.dispatch(&self.queue, &mut encoder, arc_pipelines, t, star_pitch);
        self.queue.submit(std::iter::once(encoder.finish()));

        // Snapshot after submission. The cache never mutates this scratch;
        // dropping a prepared token therefore cannot make a future prepare
        // overwrite a host command buffer that already recorded these handles.
        let star = scratch.star.as_ref().map(|s| PreparedStar {
            indirect: s.indirect.clone(),
            vs_bg: s.vs_bg.clone(),
        });
        let prepared = PreparedArc {
            prefix: (
                scratch.arc.clone(),
                u64::from(n) * data_render::line_arc::ARC_PAIR_BYTES,
            ),
            star,
            charge: scratch.charge(),
        };
        if results.len() >= ARC_RESULT_CACHE_LIMIT_PER_SERIES {
            results.remove(0);
        }
        results.push(ArcResultEntry { key, scratch });
        Ok(Some(prepared))
    }
}

impl Renderer {
    /// Ensure the GPU arc-length prefix for one dashed line series and return
    /// the token-side snapshot: the prefix buffer slice, the owned star-pass
    /// handles (when the scratch has one), and the source-column layout the
    /// scan ran over. The whole computation runs on the GPU
    /// (`line_arc.wgsl` compute scan over the pool columns) — the data never
    /// returns to the CPU, keeping the pool's no-CPU-copy contract intact.
    /// Series longer than one chunk's dispatch capacity scan as sequential
    /// chunks linked by a carry buffer, so any pool-resident `n` is fine.
    ///
    /// A distinct scan input is dispatched once into new immutable buffers.
    /// An exact key hit reuses that result without traversing the columns. An
    /// old result is never rewritten: after `paint_prepared` records a buffer,
    /// the host may drop its [`PreparedFrame`] before submitting the command
    /// buffer, and the late submission must still see the recorded generation.
    ///
    /// `star_pitch`: `Some` adds the arc-driven star pass to the scratch
    /// (indirect args + VS bind group) and runs its kernel after the scan.
    /// Prepare passes `Some` only for Milkyway lines; `DrawStyle::Constellation`
    /// has no arc-prefix star pass.
    #[cfg(test)]
    pub(in crate::renderer) fn ensure_arc_prefix(
        &mut self,
        series_id: &str,
        x_id: &str,
        y_id: &str,
        t: &data_render::ScatterTransform,
        star_pitch: Option<f32>,
        interpolation: LineInterpolation,
    ) -> Option<Result<PreparedArc>> {
        // As the frame, export and pick entries do for their charts (#299).
        self.admit_shaders(t.shader_set_needed());
        self.preparation_parts()
            .1
            .ensure_arc_prefix(series_id, x_id, y_id, None, t, star_pitch, interpolation)
            .transpose()
    }
}
