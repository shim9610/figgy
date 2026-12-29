//! Preparing frames and the annotation layer, with the frame cache keys.

use super::*;

impl RadialCache {
    /// The annotation layer of `chart` for the frame [`Self::prepare`]
    /// returns for the same arguments: its texture and its hit map, cached
    /// like the frame. Draw it over the frame (the frame, then
    /// `draw_overlay`). The radial chart has no value axes, so it draws no
    /// span: every item is drawn above the slices.
    pub(crate) fn prepare_annotations(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
    ) -> crate::Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        self.prepare_annotations_with_guides(chart, size, scale, crate::layout::SnapGuides::NONE)
    }
    /// [`Self::prepare_annotations`] with `guides`, the snap guides of the
    /// annotation drag in progress (a host's
    /// [`crate::layout::DragSnap::guides`], #440), drawn with the selected
    /// annotation's selection box; nothing without a selected annotation.
    /// Exports never draw them: they prepare without guides.
    pub(crate) fn prepare_annotations_with_guides(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        guides: crate::layout::SnapGuides,
    ) -> crate::Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let frame = self.prepare(chart, size, scale)?;
        self.prepare_annotations_guided(&frame, chart, scale, guides, true)
    }
    /// The annotation layer over `frame`, covering its window (#615),
    /// cached like the layer of [`Self::prepare_annotations_with_guides`].
    pub(crate) fn prepare_frame_annotations(
        &mut self,
        frame: &RadialFrame,
        chart: &RadialChart,
        guides: crate::layout::SnapGuides,
    ) -> crate::Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        self.prepare_annotations_guided(frame, chart, frame.scale, guides, true)
    }
    /// The annotation layer of a raster export's `frame`
    /// ([`Self::export_frame`]): the cached layer when it matches, otherwise
    /// one built for the export alone, so the layer drawn on screen stays
    /// cached (#469).
    pub(super) fn export_annotations(
        &mut self,
        frame: &RadialFrame,
        chart: &RadialChart,
        scale: f32,
    ) -> crate::Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        self.prepare_annotations_guided(frame, chart, scale, crate::layout::SnapGuides::NONE, false)
    }
    fn prepare_annotations_guided(
        &mut self,
        frame: &RadialFrame,
        chart: &RadialChart,
        scale: f32,
        guides: crate::layout::SnapGuides,
        keep: bool,
    ) -> crate::Result<Arc<crate::annotation::BoundedAnnotationFrame>> {
        let selected = crate::annotation::selected_index(chart.decorations.selected.as_ref());
        let guides = selected.map_or(crate::layout::SnapGuides::NONE, |_| guides);
        let space = frame.annotation_space();
        // The layer covers the frame's window, as its labels do (#615).
        let window = frame.window;
        // The admission `Self::admit` makes, for the bytes new marks
        // allocate: asked once they are placed, before any is allocated.
        let ledger = Arc::clone(self.gpu.ledger());
        self.annotation_layer.prepare(
            &self.gpu,
            self.gpu.ledger(),
            &chart.annotations,
            space,
            frame.size,
            window,
            scale,
            selected,
            guides,
            keep,
            self.offscreen.as_ref(),
            &mut |bytes| {
                let needed = ledger.total_bytes().saturating_add(bytes);
                let limit = ledger.budget_limit();
                if needed > limit {
                    return Err(RadialError::Budget { needed, limit }.into());
                }
                Ok(())
            },
        )
    }
}

impl RadialCache {
    /// `size` is logical pixels. `scale` (at least 0.5) increases actual geometry AND
    /// glyph resolution without changing the layout. Invalid edits do not evict
    /// the last valid snapshot. All chart/model fields participate in reuse.
    /// Each logical dimension must be at least 1 (#904); physical output must
    /// fit the device texture limit. Model edits need no manual cache invalidation.
    pub(crate) fn prepare(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
    ) -> crate::Result<Arc<RadialFrame>> {
        self.prepare_with_guides(chart, size, scale, crate::layout::SnapGuides::NONE)
    }
    /// [`Self::prepare`] with `guides`, the snap guides of the decoration
    /// drag in progress (a host's [`crate::layout::DragSnap::guides`], #440),
    /// drawn with the selected decoration's selection box in the chart's
    /// logical frame; nothing without a selected decoration.
    /// [`crate::layout::SnapGuides::NONE`] draws as [`Self::prepare`]. The
    /// guides are chrome: they are not part of the chart, and exports never
    /// draw them (they prepare without guides).
    pub(crate) fn prepare_with_guides(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        guides: crate::layout::SnapGuides,
    ) -> crate::Result<Arc<RadialFrame>> {
        let guides = frame_selection(&chart.decorations.selected)
            .map_or(crate::layout::SnapGuides::NONE, |_| guides);
        self.build_frame(chart, size, scale, None, guides, true)
    }

    /// [`Self::prepare_with_guides`] for the part `visible` of the chart, a
    /// rectangle in its physical pixels (#615): the frame is laid out for
    /// the whole chart (its picks, hit map and decorations answer for all
    /// of it), but its label raster covers only `visible` and a draw paints
    /// only that part. Only `visible` has to fit the device's texture
    /// limit.
    pub(crate) fn prepare_visible(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        visible: crate::layout::Rect,
        guides: crate::layout::SnapGuides,
    ) -> crate::Result<Arc<RadialFrame>> {
        let guides = frame_selection(&chart.decorations.selected)
            .map_or(crate::layout::SnapGuides::NONE, |_| guides);
        self.build_frame(chart, size, scale, Some(visible), guides, true)
    }

    /// A raster export's frame (#469): the cached frame when it matches,
    /// otherwise one built for the export alone. Neither the frame cache
    /// nor the label raster cache is replaced, so the frame drawn on screen
    /// stays cached, as the vector export's uncached frame leaves it.
    pub(super) fn export_frame(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
    ) -> crate::Result<Arc<RadialFrame>> {
        self.build_frame(
            chart,
            size,
            scale,
            None,
            crate::layout::SnapGuides::NONE,
            false,
        )
    }

    /// [`Self::prepare_with_guides`] once `guides` apply, for the window
    /// `visible` of the chart or, for `None`, the whole chart, which then
    /// has to fit the texture limit as before; `keep` false leaves both
    /// caches as they are.
    fn build_frame(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        visible: Option<crate::layout::Rect>,
        guides: crate::layout::SnapGuides,
        keep: bool,
    ) -> crate::Result<Arc<RadialFrame>> {
        // A lost device refuses here, before any buffer is created: wgpu's
        // `create_buffer_init` panics on a destroyed device.
        self.gpu.health().check()?;
        let physical = match visible {
            None => self.frame_size(chart, size, scale)?,
            Some(_) => self.chart_size(chart, size, scale)?,
        };
        let window = self.window(physical, visible)?;
        let window = match visible {
            Some(_) => self.lift_reach(chart, physical, window),
            None => window,
        };
        let (width, height) = (window.width, window.height);
        let fonts = crate::text_render::font_generation();
        if let Some((_, _, _, _, frame)) = self
            .cached
            .as_ref()
            .filter(|((c, g), s, k, generation, _)| {
                c.matches(chart)
                    && *g == guides
                    && *s == (size, window)
                    && *k == scale
                    && *generation == fonts
            })
            // A frame drawn directly before the renderer began to draw
            // offscreen is drawn again (#987).
            .filter(|(.., frame)| !keep || self.offscreen.is_none() || frame.offscreen.is_some())
        {
            return Ok(Arc::clone(frame));
        }
        let count = chart.node_count();
        let key = annotation_key(chart);
        let reused = self
            .annotations_cached
            .as_ref()
            .filter(|((c, g), s, k, f, _)| {
                c == &key && *g == guides && *s == (size, window) && *k == scale && *f == fonts
            })
            .map(|(_, _, _, _, t)| Arc::clone(t));
        self.admit(
            if reused.is_some() {
                0
            } else {
                u64::from(width) * u64::from(height) * 4
            } + 112
                + count as u64 * std::mem::size_of::<Sector>() as u64
                + if keep && self.offscreen.is_some() {
                    crate::renderer::DrawnOffscreen::bytes((width, height))
                } else {
                    0
                },
        )?;
        let labels = if reused.is_none() {
            layout::Labels::Window(guides, window)
        } else {
            layout::Labels::None
        };
        let l = layout::layout(chart, size, scale, labels)?;
        let device = self.gpu.device();
        let annotations = if let Some(texture) = reused {
            texture
        } else {
            // gpu-alloc: PanelTexture
            let annotations = crate::renderer::create_texture_checked(
                device,
                &wgpu::TextureDescriptor {
                    label: Some("radial labels at output resolution"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                "radial label texture",
            )?;
            let annotations = TrackedTexture::new(
                self.gpu.ledger(),
                GpuResourceKind::PanelTexture,
                annotations,
            );
            self.gpu.queue().write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &annotations,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &l.annotations,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            Arc::new(annotations)
        };
        let globals = frame_globals(chart, &l, window, self.pipelines.format);
        let (uniform, sectors, bind_group) = self.bind_frame(&globals, &l, &annotations)?;
        let mut frame = RadialFrame {
            decorations: l.decorations,
            gpu: self.gpu.clone(),
            size: physical,
            window,
            pipeline: self.pipelines.pipeline.clone(),
            target: self.pipelines.target.clone(),
            bind_group,
            pick_pipeline: self.pipelines.pick_pipeline.clone(),
            pick_layout: self.pipelines.pick_layout.clone(),
            _uniform: uniform,
            globals,
            sectors,
            _annotations: Arc::clone(&annotations),
            #[cfg(feature = "test-internals")]
            geometry: l.sectors,
            targets: l.targets,
            scale,
            space: l.space,
            offscreen: None,
        };
        // On a browser that refuses viewports past the attachment, the
        // window is drawn once here, as the export draws it, and a draw
        // pastes the part on the host's target (#987). An export's own
        // frame draws directly into its target.
        if let Some(blit) = self.offscreen.as_ref().filter(|_| keep) {
            let drawn = frame.draw_offscreen(blit)?;
            frame.offscreen = Some(drawn);
        }
        let frame = Arc::new(frame);
        if !keep {
            return Ok(frame);
        }
        self.annotations_cached = Some(((key, guides), (size, window), scale, fonts, annotations));
        self.cached = Some((
            (FrameKey::of(chart), guides),
            (size, window),
            scale,
            fonts,
            Arc::clone(&frame),
        ));
        Ok(frame)
    }
}

// Only properties read by annotation/layout generation survive. Appearance and
// ordinary data selection do not invalidate the rasterized label texture.
// Edited/selected inside labels are rasterized at their current lifted position.
pub(super) fn raster_moves_inside_labels(chart: &RadialChart) -> bool {
    let has_inside = (0..chart.group_count())
        .flat_map(|group| {
            (0..chart.group_len(group)).map(move |index| RadialTarget { group, index })
        })
        .any(|t| {
            chart.slice(t).is_some_and(|s| {
                s.value > 0.0 && s.visible && layout::placement(chart, t, s) == RadialLabels::Inside
            })
        });
    has_inside
        && (matches!(
            chart.decorations.selected,
            Some(model::DecorationId::RadialLabel(_))
        ) || chart
            .decorations
            .offsets
            .iter()
            .any(|o| matches!(o.element, model::DecorationId::RadialLabel(_))))
}

/// What a radial frame's pixels, sectors and hit map are built from: the
/// chart's fields that reach them, named one by one (#66). [`Self::of`] and
/// [`Self::matches`] destructure `RadialChart` without a rest pattern, so a
/// new chart field does not compile until it is classified there: taken
/// into the key, or named as not reaching the frame, with the reason. The
/// per-field mutation test (`frame_key_tests`) holds each classification.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FrameKey {
    data_area: Option<crate::layout::RectF>,
    offsets: Vec<model::DecorationOffset>,
    /// The decoration selection the frame highlights: an annotation's is
    /// drawn on the annotation overlay instead.
    selected: Option<model::DecorationId>,
    chart_title: Option<model::config::ChartTitleOptions>,
    slices: Vec<RadialSlice>,
    kind: RadialKind,
    start_angle_degrees: f32,
    split: Option<RadialSplit>,
    style: RadialStyle,
    labels: RadialLabels,
    interaction: RadialInteraction,
    font_family: String,
    font_size: f32,
    label_color: crate::Color,
    background: crate::Color,
    inner_label_fallback: model::radial::InnerLabelFallback,
    /// The legend box and its text, drawn into the label raster (#825).
    legend: Option<model::legend::Legend>,
}
/// A decoration selection as the frame sees it.
fn frame_selection(selected: &Option<model::DecorationId>) -> Option<&model::DecorationId> {
    selected
        .as_ref()
        .filter(|s| crate::annotation::selected_index(Some(s)).is_none())
}
impl FrameKey {
    fn of(chart: &RadialChart) -> Self {
        let model::internal::fields::RadialChartFields {
            decorations,
            chart_title,
            // Routes pointer interaction only; no pixel depends on it.
            active_layer: _,
            // Drawn by its own pass (`RadialAnnotationCache`).
            annotations: _,
            slices,
            kind,
            start_angle_degrees,
            split,
            style,
            labels,
            // The frame draws each slice's `text`; these only write it, at
            // edit time (`RadialChart::format_labels`).
            label_format: _,
            label_decimals: _,
            value_suffix: _,
            interaction,
            font_family,
            font_size,
            label_color,
            background,
            inner_label_fallback,
            legend,
        } = model::internal::fields::radial_chart(chart);
        let model::internal::fields::DecorationLayoutFields {
            data_area,
            offsets,
            selected,
        } = model::internal::fields::decoration_layout(decorations);
        Self {
            data_area: *data_area,
            offsets: offsets.clone(),
            selected: frame_selection(selected).cloned(),
            chart_title: chart_title.clone(),
            slices: slices.clone(),
            kind: *kind,
            start_angle_degrees: *start_angle_degrees,
            split: split.clone(),
            style: style.clone(),
            labels: *labels,
            interaction: interaction.clone(),
            font_family: font_family.clone(),
            font_size: *font_size,
            label_color: *label_color,
            background: *background,
            inner_label_fallback: *inner_label_fallback,
            legend: legend.clone(),
        }
    }
    /// `*self == Self::of(chart)` without building the key: the per-frame
    /// cache check.
    fn matches(&self, chart: &RadialChart) -> bool {
        let model::internal::fields::RadialChartFields {
            decorations,
            chart_title,
            active_layer: _,
            annotations: _,
            slices,
            kind,
            start_angle_degrees,
            split,
            style,
            labels,
            label_format: _,
            label_decimals: _,
            value_suffix: _,
            interaction,
            font_family,
            font_size,
            label_color,
            background,
            inner_label_fallback,
            legend,
        } = model::internal::fields::radial_chart(chart);
        let model::internal::fields::DecorationLayoutFields {
            data_area,
            offsets,
            selected,
        } = model::internal::fields::decoration_layout(decorations);
        self.data_area == *data_area
            && self.offsets == *offsets
            && self.selected.as_ref() == frame_selection(selected)
            && self.chart_title == *chart_title
            && self.slices == *slices
            && self.kind == *kind
            && self.start_angle_degrees == *start_angle_degrees
            && self.split == *split
            && self.style == *style
            && self.labels == *labels
            && self.interaction == *interaction
            && self.font_family == *font_family
            && self.font_size == *font_size
            && self.label_color == *label_color
            && self.background == *background
            && self.inner_label_fallback == *inner_label_fallback
            && self.legend == *legend
    }
}
/// The key of a frame's label raster: its [`FrameKey`] with what only the
/// GPU draws put to fixed values, so appearance edits and ordinary hover
/// reuse the raster.
fn annotation_key(chart: &RadialChart) -> FrameKey {
    let mut c = FrameKey::of(chart);
    c.style = c.style.label_raster_key();
    c.interaction = c
        .interaction
        .label_raster_key(raster_moves_inside_labels(chart));
    c.background = crate::Color::WHITE;
    for slice in c
        .slices
        .iter_mut()
        .chain(c.split.iter_mut().flat_map(|s| s.children.iter_mut()))
    {
        slice.style = slice
            .style
            .as_ref()
            .map(RadialStyle::label_raster_key)
            .filter(|s| s != &c.style);
        if slice.labels.unwrap_or(c.labels) != RadialLabels::Inside || slice.label_color.is_some() {
            slice.color = crate::Color::WHITE;
        }
    }
    c
}

#[cfg(test)]
mod frame_key_tests {
    use super::*;
    use model::{DecorationId, DecorationOffset, LayerRef};
    fn base() -> RadialChart {
        let mut chart = RadialChart::new().with_slices(vec![
            RadialSlice::new("a", 1., crate::Color::WHITE),
            RadialSlice::new("b", 2., crate::Color::BLACK),
        ]);
        chart.format_labels();
        chart
    }
    /// Every field of `RadialChart`, mutated once: the frame key moves
    /// exactly for the fields it names, and `matches` agrees with `of`.
    #[test]
    fn every_chart_field_is_in_the_frame_key_or_named_out_of_it() {
        // Exhaustive, like `FrameKey::of`: a new field must get a row here.
        let model::internal::fields::RadialChartFields {
            decorations: _,
            chart_title: _,
            active_layer: _,
            annotations: _,
            slices: _,
            kind: _,
            start_angle_degrees: _,
            split: _,
            style: _,
            labels: _,
            label_format: _,
            label_decimals: _,
            value_suffix: _,
            interaction: _,
            font_family: _,
            font_size: _,
            label_color: _,
            background: _,
            inner_label_fallback: _,
            legend: _,
        } = model::internal::fields::radial_chart(&base());
        type Edit = fn(&mut RadialChart);
        let reaching: &[(&str, Edit)] = &[
            ("decorations.data_area", |c| {
                c.decorations.data_area = Some(crate::layout::RectF {
                    x: 30.,
                    y: 80.,
                    width: 200.,
                    height: 150.,
                })
            }),
            ("decorations.offsets", |c| {
                c.decorations.offsets.push(DecorationOffset {
                    element: DecorationId::ChartTitle,
                    offset: [1., 2.],
                })
            }),
            ("decorations.selected", |c| {
                c.decorations.selected = Some(DecorationId::ChartTitle)
            }),
            ("chart_title", |c| c.set_title_text("T")),
            ("slices", |c| c.slices[0].explode = 0.1),
            ("slices.text", |c| c.slices[0].text = Some("x".into())),
            ("kind", |c| c.kind = RadialKind::Donut { inner_radius: 0.5 }),
            ("start_angle_degrees", |c| c.start_angle_degrees = 0.),
            ("split", |c| {
                c.split = Some(RadialSplit::new(
                    1,
                    vec![RadialSlice::new("c", 2., crate::Color::WHITE)],
                    RadialKind::Pie,
                ))
            }),
            ("style", |c| c.style.depth = 0.2),
            ("labels", |c| c.labels = RadialLabels::Inside),
            ("interaction", |c| {
                c.interaction.selected = Some(RadialTarget::main(0))
            }),
            ("font_family", |c| c.font_family = "Dewdrop Pen".into()),
            ("font_size", |c| c.font_size = 20.),
            ("label_color", |c| c.label_color = crate::Color::BLACK),
            ("legend", |c| {
                let content = model::legend::radial_legend_content(c);
                c.legend = Some(
                    model::legend::Legend::new()
                        .with_visible(true)
                        .with_content(content),
                )
            }),
            ("background", |c| c.background = crate::Color::BLACK),
            ("inner_label_fallback", |c| {
                c.inner_label_fallback = model::radial::InnerLabelFallback::Outside
            }),
        ];
        let outside: &[(&str, Edit)] = &[
            ("active_layer", |c| c.active_layer = LayerRef::Annotations),
            ("annotations", |c| c.annotations.visible = false),
            ("decorations.selected (an annotation)", |c| {
                c.decorations.selected = Some(DecorationId::Annotation(0))
            }),
            ("label_format", |c| {
                c.label_format = RadialLabelFormat::Value
            }),
            ("label_decimals", |c| c.label_decimals = 3),
            ("value_suffix", |c| c.value_suffix = " kg".into()),
        ];
        // A slice is keyed whole, as the one field `slices`: its name and
        // its own label format ride with it although the frame reads them
        // only through the `text` `format_labels` writes.
        let key = FrameKey::of(&base());
        for (name, edit) in reaching {
            let mut c = base();
            edit(&mut c);
            assert_ne!(FrameKey::of(&c), key, "{name} must reach the frame key");
            assert!(!key.matches(&c), "{name}: matches disagrees with of");
            assert!(FrameKey::of(&c).matches(&c), "{name}");
        }
        for (name, edit) in outside {
            let mut c = base();
            edit(&mut c);
            assert_eq!(FrameKey::of(&c), key, "{name} must not reach the frame key");
            assert!(key.matches(&c), "{name}: matches disagrees with of");
        }
    }
    #[test]
    fn the_label_raster_key_ignores_what_only_the_gpu_draws() {
        let key = annotation_key(&base());
        for edit in [
            |c: &mut RadialChart| c.style.material = crate::Material::Wood,
            |c: &mut RadialChart| c.background = crate::Color::BLACK,
            |c: &mut RadialChart| {
                c.interaction.hovered = Some(RadialTarget::main(0));
                c.interaction.hover_progress = 0.5;
            },
            |c: &mut RadialChart| c.active_layer = LayerRef::Annotations,
        ] {
            let mut c = base();
            edit(&mut c);
            assert_eq!(annotation_key(&c), key);
        }
        let mut c = base();
        c.slices[0].text = Some("x".into());
        assert_ne!(annotation_key(&c), key);
    }
}

#[cfg(test)]
mod layer_cache_key_tests {
    use super::*;
    #[test]
    fn frame_and_annotation_keys_ignore_layer_fields_only() {
        let base =
            RadialChart::new().with_slices(vec![RadialSlice::new("a", 1., crate::Color::WHITE)]);
        let mut layered = base.clone();
        layered.active_layer = model::LayerRef::Annotations;
        layered.annotations.visible = false;
        assert_eq!(FrameKey::of(&base), FrameKey::of(&layered));
        assert!(FrameKey::of(&base).matches(&layered));
        assert_eq!(annotation_key(&base), annotation_key(&layered));
        let mut edited = base.clone();
        edited.set_title_text("x");
        assert_ne!(FrameKey::of(&base), FrameKey::of(&edited));
        assert!(!FrameKey::of(&base).matches(&edited));
        assert_ne!(annotation_key(&base), annotation_key(&edited));
    }
}
