//! The SVG and PDF exports and their recorded parts.

use super::*;
use crate::sketch::PathSegment;

impl RadialCache {
    /// The vector export of `chart` at logical `size` and `scale` into
    /// `out` (#48): the frame's sectors and background as one image, from a
    /// frame laid out without labels and built uncached; then the title, the
    /// labels with their leader lines and the split connectors from the
    /// layout's own label emit, and the annotation overlay, as vector
    /// content. Every inside label is drawn above every sector at its lifted
    /// place, and no selection box is drawn.
    pub(crate) async fn write_vector(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        clear: crate::color::Color,
        vector_data: crate::VectorData,
        out: &mut dyn crate::vector_export::VectorOut,
    ) -> crate::Result<()> {
        let frame = self.vector_frame(chart, size, scale, vector_data)?;
        if frame.gpu.is_none() {
            return self.write_vector_rest(chart, size, scale, &frame, None, clear, out);
        }
        let image = self
            .render_rgba(frame.size, clear, |pass| {
                self.draw_vector_frame(pass, &frame)
            })
            .await?;
        self.write_vector_rest(chart, size, scale, &frame, Some(image), clear, out)
    }

    /// [`Self::write_vector`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn write_vector_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        clear: crate::color::Color,
        vector_data: crate::VectorData,
        out: &mut dyn crate::vector_export::VectorOut,
    ) -> crate::Result<()> {
        let frame = self.vector_frame(chart, size, scale, vector_data)?;
        if frame.gpu.is_none() {
            return self.write_vector_rest(chart, size, scale, &frame, None, clear, out);
        }
        let image = self.render_rgba_blocking(frame.size, clear, |pass| {
            self.draw_vector_frame(pass, &frame)
        })?;
        self.write_vector_rest(chart, size, scale, &frame, Some(image), clear, out)
    }

    /// The vector export's frame: laid out without labels, bound to a
    /// zeroed label texture. With [`crate::VectorData::Marks`] the slices
    /// are written as paths and nothing is bound: a chart whose slices are
    /// not flat ([`marks_refusal`]) is refused.
    pub(super) fn vector_frame(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        vector_data: crate::VectorData,
    ) -> crate::Result<RadialVectorFrame> {
        // A lost device refuses here, before any buffer is created: wgpu's
        // `create_buffer_init` panics on a destroyed device (#469), as in
        // `prepare`.
        self.gpu.health().check()?;
        let (width, height) = self.frame_size(chart, size, scale)?;
        if vector_data == crate::VectorData::Marks {
            let l = layout::layout(chart, size, scale, layout::Labels::None)?;
            if let Some(reason) = marks_refusal(&l.sectors) {
                return Err(crate::FiggyError::VectorDataUnsupported {
                    series_id: String::new(),
                    reason,
                });
            }
            return Ok(RadialVectorFrame {
                size: (width, height),
                layout: l,
                gpu: None,
            });
        }
        let count = chart.node_count();
        self.admit(
            u64::from(width) * u64::from(height) * 4
                + 112
                + count as u64 * std::mem::size_of::<Sector>() as u64,
        )?;
        let l = layout::layout(chart, size, scale, layout::Labels::None)?;
        // A texture starts zeroed: the frame draws no label.
        // gpu-alloc: PanelTexture
        let labels = crate::renderer::create_texture_checked(
            self.gpu.device(),
            &wgpu::TextureDescriptor {
                label: Some("radial vector export without labels"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            "radial export label texture",
        )?;
        let labels = TrackedTexture::new(self.gpu.ledger(), GpuResourceKind::PanelTexture, labels);
        let whole = crate::layout::Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let globals = frame_globals(chart, &l, whole, self.pipelines.format);
        let (uniform, sectors, bind_group) = self.bind_frame(&globals, &l, &labels)?;
        Ok(RadialVectorFrame {
            size: (width, height),
            layout: l,
            gpu: Some(RadialVectorFrameGpu {
                bind_group,
                _labels: labels,
                _uniform: uniform,
                _sectors: sectors,
            }),
        })
    }

    pub(super) fn draw_vector_frame(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &RadialVectorFrame,
    ) {
        let Some(gpu) = &frame.gpu else {
            return;
        };
        let (width, height) = frame.size;
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, width, height);
        pass.set_pipeline(&self.pipelines.pipeline);
        pass.set_bind_group(0, &gpu.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// After the frame image: write it, then the title, labels, leader
    /// lines, split connectors and annotation overlay as vector content.
    pub(super) fn write_vector_rest(
        &self,
        chart: &RadialChart,
        size: (u32, u32),
        scale: f32,
        frame: &RadialVectorFrame,
        image: Option<RasterImage>,
        clear: crate::color::Color,
        out: &mut dyn crate::vector_export::VectorOut,
    ) -> crate::Result<()> {
        let (width, height) = frame.size;
        let l = &frame.layout;
        let failed = std::convert::identity::<crate::FiggyError>;
        match image {
            Some(image) => out.image([0, 0], &image).map_err(failed)?,
            // The slices as marks (#792): the clear colour and the
            // chart's background under them, as the frame image has.
            None => {
                crate::vector_export::write_background(out, frame.size, clear);
                crate::vector_export::write_background(out, frame.size, chart.background);
                write_sectors(out, &l.sectors);
            }
        }
        let canvas = crate::layout::Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        out.push_clip(canvas);
        let mut sink = crate::vector_export::VectorSink::new(
            out,
            crate::sketch::DecoStroker::Precise,
            crate::text_render::FontPolicy::Standard,
            [0.0, 0.0],
            scale,
            canvas,
        );
        let placed = layout::layout(chart, size, scale, layout::Labels::Into(&mut sink));
        if placed.is_ok() && chart.annotations.visible {
            // The overlay the frame's annotation layer draws
            // (`RadialAnnotationCache`): the radial space has no value axes,
            // so nothing goes below the slices.
            let request = crate::annotation::RasterRequest {
                layer: &chart.annotations,
                space: l.space,
                origin: [0.0, 0.0],
                size,
                scale,
                carried: 1.0,
                selected: None,
                // An export draws no selection and no snap guide (#440).
                guides: crate::layout::SnapGuides::NONE,
                policy: crate::text_render::FontPolicy::Standard,
                markers: None,
            };
            crate::annotation::emit_annotation_layer(
                &request,
                &mut crate::vector_export::SlotFilter {
                    slot: crate::sink::Slot::Above,
                    inner: &mut sink,
                },
                &mut |_| {},
            );
        }
        let error = sink.error.take();
        drop(sink);
        out.pop_clip();
        placed?;
        error.map_or(Ok(()), |e| Err(failed(e)))
    }
}

impl RadialCache {
    /// Export the chart as an SVG document at logical `size` and
    /// `options.scale`, with the same checks as [`Self::prepare`]: the slices
    /// and background (`options.clear`) as one image at `scale ×`
    /// resolution, the title, the labels with their leader lines, the split
    /// connectors and the annotation layer as vector content, glyphs as
    /// outlines. The SVG's `viewBox` is in physical pixels and its size the
    /// logical size in points (1 px = 0.75 pt). Every inside label is drawn
    /// above every slice, at its place in the PNG, and no selection box is
    /// drawn.
    pub(crate) async fn export_svg(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<String> {
        self.export_vector::<crate::vector_export::SvgOut>(chart, size, options)
            .await
    }

    /// [`Self::export_svg`] as a one-page PDF: the page is the logical size
    /// in points, the image a deflated RGB image with a soft mask.
    pub(crate) async fn export_pdf(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<Vec<u8>> {
        self.export_vector::<crate::vector_export::PdfOut>(chart, size, options)
            .await
    }

    /// [`Self::export_svg`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_svg_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<String> {
        self.export_vector_blocking::<crate::vector_export::SvgOut>(chart, size, options)
    }

    /// [`Self::export_pdf`], polling the device on this thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export_pdf_blocking(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<Vec<u8>> {
        self.export_vector_blocking::<crate::vector_export::PdfOut>(chart, size, options)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export_vector_blocking<F: crate::vector_export::VectorFile>(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<F::Output> {
        let physical = self.frame_size(chart, size, options.scale)?;
        let mut out = F::create(
            physical,
            crate::vector_export::Page::on_paper(size, options.paper)?,
            options.text,
        )?;
        self.write_vector_blocking(
            chart,
            size,
            options.scale,
            options.clear,
            options.vector_data,
            &mut out,
        )?;
        out.finish_file()
    }

    async fn export_vector<F: crate::vector_export::VectorFile>(
        &mut self,
        chart: &RadialChart,
        size: (u32, u32),
        options: crate::ExportOptions,
    ) -> crate::Result<F::Output> {
        let physical = self.frame_size(chart, size, options.scale)?;
        let mut out = F::create(
            physical,
            crate::vector_export::Page::on_paper(size, options.paper)?,
            options.text,
        )?;
        self.write_vector(
            chart,
            size,
            options.scale,
            options.clear,
            options.vector_data,
            &mut out,
        )
        .await?;
        out.finish_file()
    }
}

/// Every part [`crate::RadialChartMut::export_svg`] and
/// [`crate::RadialChartMut::export_pdf`] write for `chart` at logical `size`
/// and `scale`, in writing order, recorded through
/// [`crate::sink::Parts`] from the same label emit: the frame image, then
/// the title, labels, leader lines, split connectors and the annotation
/// overlay. Test support (`test-internals`).
#[cfg(feature = "test-internals")]
#[doc(hidden)]
pub fn written_vector_parts(
    chart: &RadialChart,
    size: (u32, u32),
    scale: f32,
    out: &mut dyn FnMut(crate::WrittenPart),
) -> crate::Result<()> {
    // `layout::layout` reads a validated chart, as every other caller's.
    chart
        .validate()
        .map_err(|error| RadialError::Invalid(error.into_kind()))?;
    let canvas = crate::layout::Rect {
        x: 0,
        y: 0,
        width: (size.0 as f64 * f64::from(scale)).round() as u32,
        height: (size.1 as f64 * f64::from(scale)).round() as u32,
    };
    out(crate::WrittenPart::Image(canvas));
    let mut twin = crate::vector_export::PartsTwin::new(
        out,
        crate::text_render::FontPolicy::Standard,
        [0.0, 0.0],
        scale,
        canvas,
    );
    let l = layout::layout(chart, size, scale, layout::Labels::Into(&mut twin))?;
    if chart.annotations.visible {
        let request = crate::annotation::RasterRequest {
            layer: &chart.annotations,
            space: l.space,
            origin: [0.0, 0.0],
            size,
            scale,
            carried: 1.0,
            selected: None,
            // An export draws no selection and no snap guide (#440).
            guides: crate::layout::SnapGuides::NONE,
            policy: crate::text_render::FontPolicy::Standard,
            markers: None,
        };
        crate::annotation::emit_annotation_layer(
            &request,
            &mut crate::vector_export::SlotFilter {
                slot: crate::sink::Slot::Above,
                inner: &mut twin,
            },
            &mut |_| {},
        );
    }
    Ok(())
}

/// Why a radial chart's slices cannot be written as vector marks (#792),
/// or `None` when each is flat: the Flat material, level, without depth,
/// shadow or rounded corners, which the frame draws as its footprint in
/// one colour with its outline bands (`flat_pixel`).
pub(super) fn marks_refusal(sectors: &[Sector]) -> Option<&'static str> {
    for s in sectors {
        if s.material.params[0] as u32 != crate::data_render::MATERIAL_FLAT {
            return Some("a radial chart's lit material");
        }
        if s.arc[2] != 0.0 {
            return Some("a tilted radial chart");
        }
        if s.arc[3] > 0.0 {
            return Some("a radial chart with depth");
        }
        if s.light[3] > 0.0 {
            return Some("a radial chart's shadow");
        }
        if s.arc[1] < std::f32::consts::TAU - 0.00001
            && (s.rounding[0] > 0.0 || s.rounding[1] > 0.0)
        {
            return Some("rounded slice corners");
        }
    }
    None
}

/// Write `sectors` as vector marks (#792): each slice's footprint (two arcs
/// and two edges, or a ring for a whole turn) in its colour, its fill
/// pattern over it, and its outline as bands of the ink colour over the
/// fill (the rims, then the separators between them), in the order the
/// frame shows them: a lifted slice above, the first of equals on top.
/// Every slice is flat ([`marks_refusal`]); positions are the frame's, in
/// physical pixels.
pub(super) fn write_sectors(out: &mut dyn crate::vector_export::VectorOut, sectors: &[Sector]) {
    use crate::vector_export::PathPaint;
    let mut order: Vec<usize> = (0..sectors.len()).collect();
    // Painter's order: the lowest lift first, and of equal lifts the last
    // sector first, so the frame's nearest (first) sector ends on top.
    order.sort_by(|&i, &j| {
        sectors[i].rounding[2]
            .total_cmp(&sectors[j].rounding[2])
            .then(j.cmp(&i))
    });
    for i in order {
        let s = &sectors[i];
        let wedge = SectorFrame::of(s);
        if !wedge.is_finite() {
            continue;
        }
        let emphasis = s.material.finish[3];
        let flat = crate::color::Color::new(
            (s.color[0] + emphasis).min(1.0),
            (s.color[1] + emphasis).min(1.0),
            (s.color[2] + emphasis).min(1.0),
            1.0,
        );
        let [rim, separators, emphasis_ink, width] = s.outline;
        let ink = |amount: f32| {
            let amount = amount.max(emphasis_ink);
            let a = s.outline_color[3] * amount;
            (amount > 0.0 && width > 0.0 && a > 0.0).then(|| {
                crate::color::Color::new(
                    s.outline_color[0],
                    s.outline_color[1],
                    s.outline_color[2],
                    a.min(1.0),
                )
            })
        };
        let (rim_ink, separator_ink) = (ink(rim), ink(separators).filter(|_| !wedge.whole));
        // The rim's band is the outline's width inside the outer edge and
        // the hole's edge; a separator's is half of it inside a radial edge.
        let band = width / wedge.radius;
        let outer = (1.0 - band).max(wedge.hole);
        let inner = if wedge.hole > 0.0 {
            (wedge.hole + band).min(outer)
        } else {
            0.0
        };
        // Under an opaque band the fill stops half a pixel inside the
        // band's inner edge, so each edge of the slice is drawn by one
        // path only: a fill antialiased under a band's antialiased edge
        // would show through it.
        let half_px = 0.5 / wedge.radius;
        let opaque = |ink: Option<crate::color::Color>| ink.is_some_and(|c| c.a >= 1.0);
        let fill_out = if opaque(rim_ink) {
            (outer + half_px).min(1.0)
        } else {
            1.0
        };
        let fill_in = if opaque(rim_ink) && wedge.hole > 0.0 {
            (inner - half_px).max(wedge.hole)
        } else {
            wedge.hole
        };
        let fill_offset = if opaque(separator_ink) {
            (band * 0.5 - half_px).max(0.0)
        } else {
            0.0
        };
        let body = |out: &mut dyn crate::vector_export::VectorOut, paint: PathPaint<'_>| {
            out.begin_path(paint);
            if fill_offset > 0.0 {
                wedge.inset(fill_out, fill_in, fill_offset, &mut |segment| {
                    out.segment(segment)
                });
            } else {
                wedge.band(fill_out, fill_in, &mut |segment| out.segment(segment));
            }
            out.end_path();
        };
        body(out, PathPaint::Fill(flat));
        if let Some(tile) = pattern_tile(s, flat) {
            body(out, PathPaint::Pattern(tile));
        }
        if let Some(color) = rim_ink {
            out.begin_path(PathPaint::Fill(color));
            wedge.band(1.0, outer, &mut |segment| out.segment(segment));
            if wedge.hole > 0.0 {
                wedge.band(inner, wedge.hole, &mut |segment| out.segment(segment));
            }
            out.end_path();
        }
        if let Some(color) = separator_ink {
            out.begin_path(PathPaint::Fill(color));
            wedge.band(outer, inner, &mut |segment| out.segment(segment));
            wedge.inset(outer, inner, band * 0.5, &mut |segment| {
                out.segment(segment)
            });
            out.end_path();
        }
    }
}

/// The fill pattern's tile over a slice of fill `flat` (#790), as
/// `fill_pattern_apply` colours it; `None` without a pattern.
fn pattern_tile(s: &Sector, flat: crate::color::Color) -> Option<crate::vector_export::FillTile> {
    let [kind, spacing, width, has_color] = s.pattern;
    let kind = kind.round();
    if !(kind >= 1.0) {
        return None;
    }
    let ink = if has_color > 0.5 {
        crate::vector_export::straight(s.pattern_color)
    } else {
        crate::data_render::fill_pattern_auto_ink(flat)
    };
    let k = s.effects[0].max(0.0001);
    let tile = crate::vector_export::FillTile {
        kind: kind as u32,
        spacing: spacing * k,
        width: width * k,
        origin: [0.0, 0.0],
        // The ink over the slice at the slice's alpha (#936).
        color: crate::color::Color {
            a: ink.a * flat.a.clamp(0.0, 1.0),
            ..ink
        },
    };
    tile.is_drawn().then_some(tile)
}

/// A sector's footprint in the frame: its centre (moved out by its
/// explode), radius and hole (a fraction of the radius), and its edges'
/// angles inside its angular gap.
struct SectorFrame {
    center: [f32; 2],
    radius: f32,
    hole: f32,
    a: f32,
    b: f32,
    /// A whole turn: a disc or a ring, without radial edges.
    whole: bool,
}

impl SectorFrame {
    fn of(s: &Sector) -> Self {
        let [x, y, radius, hole] = s.geometry;
        let [start, span, ..] = s.arc;
        let [explode, gap, ..] = s.detail;
        let mid = start + span * 0.5;
        let whole = span >= std::f32::consts::TAU - 0.00001;
        Self {
            center: [
                x + explode * radius * mid.cos(),
                y + explode * radius * mid.sin(),
            ],
            radius,
            hole: hole.max(0.0),
            a: if whole { 0.0 } else { start + gap * 0.5 },
            b: if whole {
                std::f32::consts::TAU
            } else {
                start + span - gap * 0.5
            },
            whole,
        }
    }

    fn is_finite(&self) -> bool {
        self.center.iter().all(|v| v.is_finite())
            && self.radius.is_finite()
            && self.radius > 0.0
            && self.hole.is_finite()
            && self.a.is_finite()
            && self.b.is_finite()
            && self.b > self.a
    }

    /// The point at angle `t` and `rho` radii from the centre.
    fn at(&self, t: f32, rho: f32) -> (f32, f32) {
        let r = rho * self.radius;
        (self.center[0] + r * t.cos(), self.center[1] + r * t.sin())
    }

    /// The point `rho` radii out along the bisector of the edges.
    fn on_bisector(&self, rho: f32) -> (f32, f32) {
        self.at((self.a + self.b) * 0.5, rho)
    }

    /// The part of the sector between `rho_out` and `rho_in` radii (`rho_in`
    /// zero for the apex): outer arc from the first edge to the second, the
    /// inner arc back. A whole turn is two circles, the inner one reversed,
    /// so the non-zero rule leaves the ring.
    fn band(&self, rho_out: f32, rho_in: f32, segment: &mut dyn FnMut(PathSegment)) {
        if rho_out <= rho_in {
            return;
        }
        if self.whole {
            self.arc(rho_out, self.a, self.b, true, segment);
            segment(PathSegment::Close);
            if rho_in > 0.0 {
                self.arc(rho_in, self.b, self.a, true, segment);
                segment(PathSegment::Close);
            }
            return;
        }
        self.arc(rho_out, self.a, self.b, true, segment);
        if rho_in > 0.0 {
            self.arc(rho_in, self.b, self.a, false, segment);
        } else {
            segment(PathSegment::Line(self.at(0.0, 0.0)));
        }
        segment(PathSegment::Close);
    }

    /// The part of [`Self::band`] farther than `offset` radii inside both
    /// radial edges, wound the other way, so that under the band it leaves
    /// the separators' bands: the edges moved in meet circle `rho` at
    /// `±atan(offset / √(rho² - offset²))` from their angles, and each other
    /// on the bisector, `offset / sin(half the span)` out. Nothing when the
    /// bands cover the whole part.
    fn inset(&self, rho_out: f32, rho_in: f32, offset: f32, segment: &mut dyn FnMut(PathSegment)) {
        let half = (self.b - self.a) * 0.5;
        let meet = offset / half.sin();
        let turn = |rho: f32| (offset / (rho * rho - offset * offset).max(0.0).sqrt()).atan();
        if !(offset > 0.0) || !(rho_out > offset) || !(meet < rho_out) || !meet.is_finite() {
            return;
        }
        let out_turn = turn(rho_out);
        if !(self.b - out_turn > self.a + out_turn) {
            return;
        }
        segment(PathSegment::Move(self.at(self.a + out_turn, rho_out)));
        if rho_in > offset && rho_in > meet {
            let in_turn = turn(rho_in);
            self.arc(rho_in, self.a + in_turn, self.b - in_turn, false, segment);
        } else {
            segment(PathSegment::Line(self.on_bisector(meet)));
        }
        segment(PathSegment::Line(self.at(self.b - out_turn, rho_out)));
        self.arc(
            rho_out,
            self.b - out_turn,
            self.a + out_turn,
            false,
            segment,
        );
        segment(PathSegment::Close);
    }

    /// An arc of circle `rho` from angle `from` to `to`, as cubics of at
    /// most a quarter turn each; `start` moves to its first point, else a
    /// line joins it.
    fn arc(&self, rho: f32, from: f32, to: f32, start: bool, segment: &mut dyn FnMut(PathSegment)) {
        let first = self.at(from, rho);
        segment(if start {
            PathSegment::Move(first)
        } else {
            PathSegment::Line(first)
        });
        let pieces = ((to - from).abs() / std::f32::consts::FRAC_PI_2)
            .ceil()
            .max(1.0);
        let step = (to - from) / pieces;
        // The control arm of a cubic arc of `step` radians.
        let k = 4.0 / 3.0 * (step / 4.0).tan() * rho * self.radius;
        let mut t = from;
        for _ in 0..pieces as u32 {
            let next = t + step;
            let (p0, p3) = (self.at(t, rho), self.at(next, rho));
            let c1 = (p0.0 - k * t.sin(), p0.1 + k * t.cos());
            let c2 = (p3.0 + k * next.sin(), p3.1 - k * next.cos());
            segment(PathSegment::Cubic(c1, c2, p3));
            t = next;
        }
    }
}
