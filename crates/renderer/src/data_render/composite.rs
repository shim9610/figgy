//! The data slot of a panel: the series layer set and the order its
//! primitives are issued in (every fill, then every body, then every picked
//! highlight, then every value label, in SSOT series order). Where the slot sits between the chrome
//! below and above the data is the compositor's (`renderer::composite`).

use super::*;

/// One series' data primitives. A panel can hold multiple of these.
pub struct SeriesLayers<'a> {
    /// A line's area fill. Not drawn by `issue_series_data`: every series'
    /// fill is issued first by `issue_series_fill`, in series order, before
    /// any series body — see `issue_series_bodies_in`.
    pub area: Option<ColumnAreaLayer<'a>>,
    /// The field covers the whole grid, so it goes under everything else —
    /// see `issue_series_data` for the full order.
    pub field: Option<ColumnFieldLayer<'a>>,
    /// A triangle mesh's fill (#210), the backdrop a field is: issued
    /// right after `field`.
    pub mesh: Option<super::tri_mesh::ColumnTriMeshLayer<'a>>,
    /// A triangle mesh's contour strokes, issued where `contour` is.
    pub mesh_contour: Option<super::tri_mesh::ColumnTriMeshLayer<'a>>,
    /// A heatmap or a triangle mesh (#210) on a 3D chart, drawn as a
    /// surface into the panel composite with the depth test
    /// (`issue_series_surfaces`), never by `issue_series_data`.
    pub surface: Option<super::surface_mesh::ColumnSurfaceLayer<'a>>,
    /// A contour on a 3D chart's floor (a heatmap's `vs_floor`, one
    /// instance; a mesh's `vs_tri_floor`, every triangle), drawn before
    /// every surface without writing depth.
    pub floor: Option<super::surface_mesh::ColumnSurfaceLayer<'a>>,
    /// The picked sample's patch of the surface, or a mesh's picked
    /// triangle, in the live highlight slot.
    pub selected_surface: Option<super::surface_mesh::ColumnSurfaceLayer<'a>>,
    /// The patches of the rows a row set highlights (#651), under the
    /// picked one.
    pub highlighted_surface: Option<super::surface_mesh::ColumnSurfaceLayer<'a>>,
    /// A ternary series' region fill, drawn into the panel composite's
    /// stencil attachment before every series' fill and body
    /// (`issue_series_regions`), never by `issue_series_data`.
    pub region: Option<super::ternary_region::ColumnTernaryRegionLayer<'a>>,
    /// A polygon series' polygons (#650): filled areas, issued after the
    /// field and mesh backdrops and before the bars.
    pub polygon: Option<super::polygon::ColumnPolygonLayer<'a>>,
    /// Bars are area primitives, so they are issued before the stroked ones.
    pub bar: Option<ColumnBarLayer<'a>>,
    /// A box plot series' violins, under its boxes.
    pub violin: Option<ColumnCategoryBarLayer<'a>>,
    /// The bars of a category bar series or the boxes of a box plot
    /// series, issued where histogram bars are.
    pub category_bars: Option<ColumnCategoryBarLayer<'a>>,
    /// A box plot series' raw points, over its boxes.
    pub box_points: Option<ColumnCategoryBarLayer<'a>>,
    /// Contour lines go over the field they describe and under the markers.
    pub contour: Option<ColumnContourLayer<'a>>,
    /// Arrows go over the field and contours they annotate, under the series'
    /// own stroked marks.
    pub vector: Option<vector::ColumnVectorLayer<'a>>,
    pub errorbar: Option<ColumnErrorBarDraw<'a>>,
    /// A stem series' stems (#206): the error-bar module's second draw,
    /// one quad per point, drawn first of the series' marker parts.
    pub stem: Option<ColumnErrorBarDraw<'a>>,
    pub line: Option<ColumnLineLayer<'a>>,
    /// The rows of a parallel coordinates series (#141), drawn where a line
    /// is; its picked row is redrawn with the picked highlights.
    pub parallel: Option<ColumnParallelLayer<'a>>,
    /// A tree series' wedges, edges and markers (#646), drawn where a line
    /// is; its picked subtree is redrawn with the picked highlights.
    pub tree: Option<ColumnTreeLayer<'a>>,
    /// Constellation star pass over the same polyline as `line` — drawn
    /// right after it, before `scatter`. `None` everywhere else.
    pub line_extra: Option<ColumnStarLayer<'a>>,
    pub scatter: Option<ColumnScatterLayer<'a>>,
    /// A line series on a 3D chart (#132), drawn into the panel composite
    /// with the depth test after the surfaces (`issue_series_surfaces`),
    /// never by `issue_series_data`.
    pub line_3d: Option<ColumnLineLayer<'a>>,
    /// A scatter series on a 3D chart (#132), drawn as `line_3d` is, after
    /// every series' 3D line.
    pub scatter_3d: Option<ColumnScatterLayer<'a>>,
    /// A point vector series on a 3D chart (#211), drawn as `line_3d` is,
    /// before every series' 3D line.
    pub vector_3d: Option<vector::ColumnVectorLayer<'a>>,
    /// A molecule series on a 3D chart (#560): its atoms and bonds, drawn
    /// as `line_3d` is, after every series' 3D markers.
    pub molecule: Option<super::molecule::ColumnMoleculeLayer>,
    /// The picked atoms and bonds of a molecule series, in the live
    /// highlight slot.
    pub picked_molecule: Vec<super::molecule::ColumnMoleculePickedLayer>,
    /// A cartoon series on a 3D chart (#562): its residues, drawn as
    /// `molecule` is.
    pub cartoon: Option<super::cartoon::ColumnCartoonLayer>,
    /// The picked residues of a cartoon series, in the live highlight slot.
    pub picked_cartoon: Vec<super::cartoon::ColumnCartoonLayer>,
    pub selected_bars: Vec<ColumnBarSelectionLayer<'a>>,
    pub selected_fields: Vec<ColumnFieldSelectionLayer<'a>>,
    pub picked: Vec<ColumnPickRingLayer<'a>>,
    /// The value labels of a category bar, box plot or radar series and its
    /// selected label's box: issued after every series' picked highlights
    /// (`issue_series_value_labels`), so a label sits over all the data of
    /// its panel and under the decoration.
    pub value_labels: Option<ColumnValueLabelLayer<'a>>,
    /// An energy-level series' CPU raster (#203), blitted after every
    /// series' picked highlights and before the value labels.
    pub energy_levels: Option<super::AxisLayer<'a>>,
}

impl SeriesLayers<'_> {
    /// A series that draws no GPU layer: every field empty. The layers of a
    /// DataLess energy-level series start from it (#203).
    pub fn empty() -> Self {
        Self {
            area: None,
            field: None,
            mesh: None,
            mesh_contour: None,
            surface: None,
            floor: None,
            selected_surface: None,
            highlighted_surface: None,
            region: None,
            polygon: None,
            bar: None,
            violin: None,
            category_bars: None,
            box_points: None,
            contour: None,
            vector: None,
            errorbar: None,
            stem: None,
            line: None,
            parallel: None,
            tree: None,
            line_extra: None,
            scatter: None,
            line_3d: None,
            scatter_3d: None,
            vector_3d: None,
            molecule: None,
            picked_molecule: Vec::new(),
            cartoon: None,
            picked_cartoon: Vec::new(),
            selected_bars: Vec::new(),
            selected_fields: Vec::new(),
            picked: Vec::new(),
            value_labels: None,
            energy_levels: None,
        }
    }

    /// Whether the series draws through a 3D panel's composite with the
    /// depth test (`issue_series_surfaces`): its surface, floor contour, 3D
    /// arrows, lines or markers, molecule or cartoon, which no direct draw
    /// issues.
    pub(crate) fn draws_3d(&self) -> bool {
        self.surface.is_some()
            || self.floor.is_some()
            || self.line_3d.is_some()
            || self.scatter_3d.is_some()
            || self.vector_3d.is_some()
            || self.molecule.is_some()
            || self.cartoon.is_some()
    }
}

/// Where a paint call draws (#581): the pixel size of the pass's colour
/// attachment and, optionally, a clip the host's own region imposes and a
/// signed offset that moves the chart.
///
/// A paint call sets the pass's scissor itself, and a pass has one scissor,
/// so a scissor the host set before the call is lost. A host that draws
/// inside a clipped region (a scroll area of its UI) passes that region as
/// the **clip**: every scissor of the call is intersected with it, the
/// viewports stay as they are, so the pixels inside the clip are those of
/// the unclipped draw and nothing outside it is touched. A clip that misses
/// the target or the chart records nothing.
///
/// A chart area and a radial area are unsigned, so a chart whose corner
/// lies left of or above the target (a widget scrolled out through the top
/// of a window) cannot name its place. The host prepares it at an unsigned
/// place and passes the difference as the **offset**: the paint moves
/// every viewport and scissor by it, so the chart keeps its place and size
/// and is cut by the target, as it is on the right and bottom. Picks and
/// hit maps keep the prepared coordinates: map a pointer at target pixel
/// `p` to `p - offset`.
///
/// ```
/// use renderer::PaintTarget;
/// use renderer::layout::Rect;
///
/// // A chart prepared at (0, 40) and drawn 25 px left of the target,
/// // inside a host region 300 px tall.
/// let target = PaintTarget::new((800, 600))
///     .with_offset([-25, 0])
///     .with_clip(Rect {
///         x: 0,
///         y: 100,
///         width: 800,
///         height: 300,
///     });
/// assert_eq!(target.size(), (800, 600));
/// assert_eq!(target.offset(), [-25, 0]);
/// assert_eq!(PaintTarget::new((800, 600)).clip(), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintTarget {
    size: (u32, u32),
    clip: Option<Rect>,
    offset: [i32; 2],
}

impl PaintTarget {
    /// A target of `size` physical pixels, with no clip and no offset.
    pub fn new(size: (u32, u32)) -> Self {
        Self {
            size,
            clip: None,
            offset: [0, 0],
        }
    }

    /// The target clipped to `clip`, a rectangle in physical target pixels;
    /// the part of it outside the target is ignored.
    pub fn with_clip(self, clip: Rect) -> Self {
        Self {
            clip: Some(clip),
            ..self
        }
    }

    /// The target clipped to the rectangle of `size` at `corner`, in
    /// physical target pixels, where the corner may lie left of or above the
    /// target: the part of the rectangle on the target is the clip, as
    /// [`Self::with_clip`] takes it. A host whose clip is signed (a region
    /// scrolled partly off its window) passes it as it is.
    ///
    /// ```
    /// use renderer::PaintTarget;
    /// use renderer::layout::Rect;
    ///
    /// // A clip 300 px wide that starts 40 px left of the target.
    /// let target = PaintTarget::new((800, 600)).with_clip_at([-40, 100], (300, 200));
    /// assert_eq!(
    ///     target.clip(),
    ///     Some(Rect {
    ///         x: 0,
    ///         y: 100,
    ///         width: 260,
    ///         height: 200,
    ///     })
    /// );
    /// ```
    pub fn with_clip_at(self, corner: [i32; 2], size: (u32, u32)) -> Self {
        let edge = |from: i32, length: u32| {
            let lo = i64::from(from).max(0);
            let hi = (i64::from(from) + i64::from(length)).max(lo);
            (lo as u32, (hi - lo).min(i64::from(u32::MAX)) as u32)
        };
        let (x, width) = edge(corner[0], size.0);
        let (y, height) = edge(corner[1], size.1);
        self.with_clip(Rect {
            x,
            y,
            width,
            height,
        })
    }

    /// The target with everything the paint places moved by `offset`
    /// physical pixels, which may be negative or positive. [`Self::place`]
    /// computes it for a chart whose corner is signed.
    ///
    /// A host may also keep a chart prepared at one place and express its
    /// whole position as the offset: moving it (scrolling) then changes
    /// only the paint, and nothing is laid out or rastered again.
    pub fn with_offset(self, offset: [i32; 2]) -> Self {
        Self { offset, ..self }
    }

    /// Where to prepare a chart of `size` whose corner is at `corner` in
    /// physical target pixels, and the target that paints it there.
    ///
    /// A chart area and a radial area are unsigned, and a corner may lie
    /// left of or above the target. The returned rectangle is the chart's
    /// true size at the corner with its negative coordinates replaced by 0:
    /// prepare the chart there (the chart area of a Cartesian chart, the
    /// `area` of a radial frame). The returned target carries the
    /// difference as its offset, so the paint puts the chart back at
    /// `corner` and the target cuts it. The size is never changed: a chart
    /// partly off the target is cut, not squeezed.
    ///
    /// ```
    /// use renderer::PaintTarget;
    /// use renderer::layout::Rect;
    ///
    /// // A 400 x 300 chart whose corner is 25 px left of the target.
    /// let (area, target) = PaintTarget::new((800, 600)).place([-25, 40], (400, 300));
    /// assert_eq!(
    ///     area,
    ///     Rect {
    ///         x: 0,
    ///         y: 40,
    ///         width: 400,
    ///         height: 300,
    ///     }
    /// );
    /// assert_eq!(target.offset(), [-25, 0]);
    /// // A corner on the target needs no offset.
    /// let (area, target) = PaintTarget::new((800, 600)).place([10, 20], (400, 300));
    /// assert_eq!((area.x, area.y), (10, 20));
    /// assert_eq!(target.offset(), [0, 0]);
    /// ```
    pub fn place(self, corner: [i32; 2], size: (u32, u32)) -> (Rect, Self) {
        let area = Rect {
            x: corner[0].max(0) as u32,
            y: corner[1].max(0) as u32,
            width: size.0,
            height: size.1,
        };
        (area, self.with_offset([corner[0].min(0), corner[1].min(0)]))
    }

    /// The pixel size of the colour attachment.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The host's clip, if any.
    pub fn clip(&self) -> Option<Rect> {
        self.clip
    }

    /// The offset the paint moves the chart by.
    pub fn offset(&self) -> [i32; 2] {
        self.offset
    }

    /// The corner of `r` moved by the offset: where its viewport starts,
    /// which may lie left of or above the target.
    pub(crate) fn origin(&self, r: Rect) -> [i64; 2] {
        [
            i64::from(r.x) + i64::from(self.offset[0]),
            i64::from(r.y) + i64::from(self.offset[1]),
        ]
    }

    /// Set `pass`'s viewport to `r` moved by the offset. It may reach past
    /// the target on any side: what is drawn into it keeps its pixel grid
    /// where the target cuts it (#573).
    pub(crate) fn set_viewport(&self, pass: &mut wgpu::RenderPass<'_>, r: Rect) {
        let [x, y] = self.origin(r);
        pass.set_viewport(
            x as f32,
            y as f32,
            r.width as f32,
            r.height as f32,
            0.0,
            1.0,
        );
    }

    /// `r` moved by the offset and cut by the target and the clip: the
    /// scissor of a draw into `r`. `None` when nothing of it is left, so
    /// callers skip the draw.
    pub(crate) fn clamp(&self, r: Rect) -> Option<Rect> {
        let [x, y] = self.origin(r);
        let (mut x0, mut y0) = (x.max(0), y.max(0));
        let mut x1 = (x + i64::from(r.width)).min(i64::from(self.size.0));
        let mut y1 = (y + i64::from(r.height)).min(i64::from(self.size.1));
        if let Some(clip) = self.clip {
            x0 = x0.max(i64::from(clip.x));
            y0 = y0.max(i64::from(clip.y));
            x1 = x1.min(i64::from(clip.x) + i64::from(clip.width));
            y1 = y1.min(i64::from(clip.y) + i64::from(clip.height));
        }
        (x1 > x0 && y1 > y0).then(|| Rect {
            x: x0 as u32,
            y: y0 as u32,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
        })
    }
}

impl From<(u32, u32)> for PaintTarget {
    fn from(size: (u32, u32)) -> Self {
        Self::new(size)
    }
}

/// Clamp a rect into `(0..target.0, 0..target.1)`. Returns `None` if the
/// clamped width or height is zero so callers can skip the draw entirely.
pub(crate) fn clamp_rect_to_target(r: Rect, target: (u32, u32)) -> Option<Rect> {
    let (tw, th) = target;
    let x0 = r.x.min(tw);
    let y0 = r.y.min(th);
    let x1 = r.x.saturating_add(r.width).min(tw);
    let y1 = r.y.saturating_add(r.height).min(th);
    let w = x1.saturating_sub(x0);
    let h = y1.saturating_sub(y0);
    if w == 0 || h == 0 {
        None
    } else {
        Some(Rect {
            x: x0,
            y: y0,
            width: w,
            height: h,
        })
    }
}

/// Which part of a panel composite's draw sequence one pass issues (#978).
///
/// A panel's draws run in one fixed order: every fill, then every body,
/// piece by piece. On an Apple GPU a pass whose line strokes hold more
/// segments than a budget is split into several passes over that same
/// order, each issuing only the stroke segments inside its window of line
/// segment positions, and every other draw in the window where its position
/// falls. Every draw, and every segment, is issued exactly once and in the
/// same order, so the image does not depend on the window size. `all`
/// issues everything, as an unsplit pass does.
///
/// A panel composite that draws lines as one shape (#1028) gathers the
/// coverage of [`LINE_COVERAGE_CHANNELS`] such lines in one coverage pass,
/// one channel each, and cuts the sequence where a group starts:
/// [`ShapeWindow`] `k` holds the draws from the first line of group `k`
/// (the composite of shape line `4k`) to the first line of group `k + 1`,
/// window 0 also everything before. The coverage pass of group `k` runs
/// before window `k`, once the composites of group `k - 1` are drawn. A
/// composite only reads the target, so every draw keeps its place in the
/// sequence. Within a window the stroke segments are counted and split as
/// above, counting only that window's strokes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawCursor<'c> {
    /// Line segment positions `[start, end)` this pass issues.
    start: u64,
    end: u64,
    /// Line segment positions passed so far in the sequence.
    at: u64,
    /// The shape-line window this pass issues, `None` when the pass draws
    /// shape lines' pieces as every other stroke's (no coverage target).
    shapes: Option<ShapeWindow<'c>>,
}

/// Which part of a panel composite's draw sequence, cut at its shape lines
/// (#1028), a pass issues: see [`DrawCursor`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapeWindow<'c> {
    /// The window this pass issues.
    window: u32,
    /// The shape lines one coverage pass gathers, 1 to 4.
    channels: u32,
    /// Shape lines passed so far in the sequence.
    passed: u32,
    /// The coverage target, as the composite's group 2.
    coverage: &'c wgpu::BindGroup,
}

impl<'c> DrawCursor<'c> {
    /// Issue everything: the unsplit pass.
    pub(crate) const fn all() -> Self {
        Self {
            start: 0,
            end: u64::MAX,
            at: 0,
            shapes: None,
        }
    }

    /// Issue the window `[start, end)` of line segment positions.
    pub(crate) const fn window(start: u64, end: u64) -> Self {
        Self {
            start,
            end,
            at: 0,
            shapes: None,
        }
    }

    /// The same window of segment positions within shape window `window`
    /// (#1028) of groups of `channels` shape lines, each shape line
    /// composited from `coverage`.
    pub(crate) const fn in_shape_window(
        self,
        window: u32,
        channels: u32,
        coverage: &'c wgpu::BindGroup,
    ) -> Self {
        Self {
            shapes: Some(ShapeWindow {
                window,
                channels,
                passed: 0,
                coverage,
            }),
            ..self
        }
    }

    /// Whether the pass is in its shape window (always, without shapes).
    fn in_window(&self) -> bool {
        self.shapes
            .is_none_or(|s| shape_window_of(s.passed, s.channels) == s.window)
    }

    /// Whether a draw that is not a line stroke, at the current position,
    /// belongs to this pass.
    pub(crate) fn here(&self) -> bool {
        self.in_window() && self.start <= self.at && self.at < self.end
    }

    /// Pass `n` stroke segments; the part of them inside the window, as
    /// instance indices of that stroke. Outside its shape window a stroke's
    /// segments are not counted: each window counts its own.
    fn segments(&mut self, n: u64) -> Option<std::ops::Range<u32>> {
        if !self.in_window() {
            return None;
        }
        let first = self.at;
        self.at = first.saturating_add(n);
        let lo = first.max(self.start);
        let hi = self.at.min(self.end);
        (lo < hi).then(|| (lo - first) as u32..(hi - first) as u32)
    }

    /// Pass a shape line's stroke (#1028), where its composite is drawn
    /// (a group's first line starts its window). The coverage target and
    /// the line's channel when this pass issues its composite; `None` when
    /// it does not, or when the pass draws no shapes (the caller then draws
    /// its pieces).
    fn shape(&mut self) -> Option<Option<(&'c wgpu::BindGroup, u32)>> {
        let shapes = self.shapes.as_mut()?;
        let channel = shapes.passed % shapes.channels.max(1);
        shapes.passed += 1;
        let coverage = shapes.coverage;
        Some(self.here().then_some((coverage, channel)))
    }
}

/// The shape window (#1028) the draws after `passed` shape lines belong to,
/// in groups of `channels`: the group of the last of them, window 0 before
/// the first.
fn shape_window_of(passed: u32, channels: u32) -> u32 {
    passed.saturating_sub(1) / channels.clamp(1, LINE_COVERAGE_CHANNELS as u32)
}

/// The shape lines (#1028) of a panel composite's series lists, in draw
/// order: each piece's list in turn, its series in order. `each` is called
/// with the piece's index and the line.
pub(crate) fn for_each_shape_line<'l, 'a>(
    lists: impl IntoIterator<Item = (usize, &'l [SeriesLayers<'a>])>,
    mut each: impl FnMut(usize, &'l ColumnLineLayer<'a>),
) where
    'a: 'l,
{
    for (piece, list) in lists {
        for line in list.iter().filter_map(|s| s.line.as_ref()) {
            if line.coverage.is_some() {
                each(piece, line);
            }
        }
    }
}

/// The stroke segments shape window `window` (#1028) of the series lists
/// issues: the strokes of lines not drawn as shapes from the first line of
/// group `window` to the first of the next, counted as
/// [`series_line_segments`] counts them.
pub(crate) fn shape_window_segments<'l, 'a: 'l>(
    lists: impl IntoIterator<Item = &'l [SeriesLayers<'a>]>,
    window: u32,
    channels: u32,
) -> u64 {
    let mut passed = 0u32;
    let mut total = 0u64;
    for list in lists {
        for line in list.iter().filter_map(|s| s.line.as_ref()) {
            if line.coverage.is_some() {
                passed += 1;
            } else if shape_window_of(passed, channels) == window {
                total += u64::from(super::line::line_segment_count(line));
            }
        }
    }
    total
}

/// The stroke segments a series' line layer draws in a panel composite:
/// what [`DrawCursor`] counts.
pub(crate) fn series_line_segments(series_list: &[SeriesLayers<'_>]) -> u64 {
    series_list
        .iter()
        .filter_map(|s| s.line.as_ref())
        .map(|l| u64::from(super::line::line_segment_count(l)))
        .sum()
}

/// Issue one series' area fill. Called for every series before any series
/// body (`issue_series_bodies_in`): the data pass is "every fill → every
/// body → every picked highlight", in SSOT series order with no sorting, so
/// a fill composites over earlier fills and under every line.
pub(crate) fn issue_series_fill(pass: &mut wgpu::RenderPass<'_>, series: &SeriesLayers<'_>) {
    let Some(a) = series.area.as_ref() else {
        return;
    };
    let count = a
        .segment
        .map_or(usize::MAX, |segment| segment.len_values)
        .min(a.x.len_values)
        .min(a.y.len_values)
        .min(a.base.len_values) as u32;
    if count < 2 {
        return;
    }
    pass.set_pipeline(a.pipeline);
    pass.set_bind_group(0, a.transform_bg, &[]);
    pass.set_bind_group(1, a.style_bg, &[]);
    let x_full = a.x.byte_range();
    let y_full = a.y.byte_range();
    let base_full = a.base.byte_range();
    // One value along, in each column's own lanes (#630).
    pass.set_vertex_buffer(0, a.pool_buffer.slice(x_full.clone()));
    pass.set_vertex_buffer(1, a.pool_buffer.slice(y_full.clone()));
    pass.set_vertex_buffer(
        2,
        a.pool_buffer
            .slice((x_full.start + a.x.value_bytes())..x_full.end),
    );
    pass.set_vertex_buffer(
        3,
        a.pool_buffer
            .slice((y_full.start + a.y.value_bytes())..y_full.end),
    );
    // The second y column, one logical value apart like x/y, so instance i
    // sees base[i] and base[i + 1].
    pass.set_vertex_buffer(4, a.pool_buffer.slice(base_full.clone()));
    pass.set_vertex_buffer(
        5,
        a.pool_buffer
            .slice((base_full.start + a.base.value_bytes())..base_full.end),
    );
    // A genomic fill's segment column, one value apart the same way (#645).
    if let Some(segment) = &a.segment {
        let full = segment.byte_range();
        pass.set_vertex_buffer(6, a.pool_buffer.slice(full.clone()));
        pass.set_vertex_buffer(
            7,
            a.pool_buffer
                .slice((full.start + segment.value_bytes())..full.end),
        );
    }
    pass.draw(0..a.verts_per_instance, 0..(count - 1));
    if a.closed {
        super::line::draw_area_closing(pass, a, count);
    }
}

/// Issue draw calls for one series' data primitives. The caller must have
/// already set the viewport (panel) and scissor (data_area).
pub(crate) fn issue_series_data(pass: &mut wgpu::RenderPass<'_>, series: &SeriesLayers<'_>) {
    issue_series_data_with(pass, series, None);
}

/// [`issue_series_data`] with the markers under their own scissor
/// (`markers`, #895); every other mark keeps the piece's.
pub(crate) fn issue_series_data_with(
    pass: &mut wgpu::RenderPass<'_>,
    series: &SeriesLayers<'_>,
    markers: Option<MarkerScissor>,
) {
    issue_series_data_in(pass, series, markers, &mut DrawCursor::all());
}

/// [`issue_series_data_with`] for the part of the draw sequence `cursor`
/// issues (#978): the draws under the line stroke, the stroke's segments in
/// the window, then the draws over it.
fn issue_series_data_in(
    pass: &mut wgpu::RenderPass<'_>,
    series: &SeriesLayers<'_>,
    markers: Option<MarkerScissor>,
    cursor: &mut DrawCursor<'_>,
) {
    if cursor.here() {
        issue_series_under_line(pass, series);
    }
    if let Some(l) = series.line.as_ref() {
        // A line drawn as one shape (#1028) in a pass with a coverage
        // target: its pieces went into the target between the windows, so
        // here only its composite is drawn, first in its window.
        match l
            .coverage
            .as_ref()
            .map(|coverage| (coverage, cursor.shape()))
        {
            Some((coverage, Some(composite))) => {
                if let Some((target, channel)) = composite {
                    super::line::draw_line_coverage_composite(pass, l, coverage, target, channel);
                }
            }
            _ => {
                let n = super::line::line_segment_count(l);
                if let Some(range) = cursor.segments(u64::from(n)) {
                    super::line::draw_line_layer_range(pass, l, range);
                }
            }
        }
    }
    if cursor.here() {
        issue_series_over_line(pass, series, markers);
    }
}

/// The draws of one series under its line stroke, from the backdrop up to
/// the error bars.
fn issue_series_under_line(pass: &mut wgpu::RenderPass<'_>, series: &SeriesLayers<'_>) {
    // The field is the backdrop: it paints every cell of the grid, so bars,
    // contour lines and markers all have to land on top of it.
    if let Some(f) = series.field.as_ref().filter(|f| f.drawable) {
        pass.set_pipeline(f.pipeline);
        pass.set_bind_group(0, f.transform_bg, &[]);
        pass.set_bind_group(1, &f.style_bg, &[]);
        pass.set_bind_group(2, &f.field_bg, &[]);
        pass.draw(0..FIELD_VERTICES, 0..1);
    }
    // A triangle mesh's fill is a field over triangles: a backdrop too.
    if let Some(m) = series.mesh.as_ref() {
        super::tri_mesh::issue_tri_mesh_layer(pass, m);
    }

    // Polygons (#650): filled areas over the backdrops, in polygon order.
    if let Some(p) = series.polygon.as_ref() {
        super::polygon::issue_polygon_layer(pass, p);
    }

    // Bars next: they are filled areas, and the stroked primitives below must
    // land on top of them rather than under.
    if let Some(b) = series.bar.as_ref() {
        let count = bar_instance_count(b.edges.len_values, b.values.len_values);
        if count > 0 {
            pass.set_pipeline(b.pipeline);
            pass.set_bind_group(0, b.transform_bg, &[]);
            pass.set_bind_group(1, b.style_bg, &[]);
            if let Some(map) = b.style_map_bg {
                pass.set_bind_group(2, map, &[]);
            }
            let edges = b.edges.byte_range();
            // The same column one logical value along — instance i then sees
            // `edges[i]` and `edges[i + 1]`.
            let edges_next = (edges.start + b.edges.value_bytes())..edges.end;
            pass.set_vertex_buffer(0, b.pool_buffer.slice(edges.clone()));
            pass.set_vertex_buffer(1, b.pool_buffer.slice(edges_next));
            pass.set_vertex_buffer(2, b.pool_buffer.slice(b.values.byte_range()));
            pass.draw(0..BAR_VERTICES_PER_INSTANCE, 0..count);
            if let Some(envelope) = &b.envelope {
                envelope.draw(pass, b.transform_bg, b.style_bg);
            }
        }
    }

    // Category bars and box plots: area primitives like histogram bars, one
    // instance per bar or box built from group 3; no vertex buffers. A box
    // plot's violins go under its boxes and its raw points over them.
    for c in [&series.violin, &series.category_bars, &series.box_points]
        .into_iter()
        .flatten()
        .filter(|c| c.count > 0)
    {
        pass.set_pipeline(c.pipeline);
        pass.set_bind_group(0, c.transform_bg, &[]);
        pass.set_bind_group(1, c.style_bg, &[]);
        pass.set_bind_group(2, &c.data.style_map, &[]);
        pass.set_bind_group(3, &c.data.bind_group, &[]);
        pass.draw(0..c.vertices, 0..c.count);
        // A bar series' error bars over its bars (#902), from the same
        // groups.
        if let Some(errors) = c.errors {
            pass.set_pipeline(errors);
            pass.draw(0..BAR_ERROR_VERTICES, 0..c.count);
        }
        // A dimmed series' highlighted rows again, unfaded (#1040).
        if let Some(lit) = c.lit.as_ref().filter(|lit| lit.instances > 0) {
            pass.set_pipeline(c.pipeline);
            pass.set_bind_group(0, lit.transform_bg, &[]);
            pass.set_bind_group(1, &lit.style_bg, &[]);
            pass.draw(0..c.vertices, 0..lit.instances);
            if let Some(errors) = c.errors {
                pass.set_pipeline(errors);
                pass.draw(0..BAR_ERROR_VERTICES, 0..lit.instances);
            }
        }
    }

    // Contour lines: over the field they describe, under everything stroked for
    // the data itself. One draw of the same quad the fill uses — `fs_contour`
    // finds every level in one fragment pass, so the cost is the data area's
    // pixels rather than the grid's cells.
    if let Some(c) = series.contour.as_ref().filter(|c| c.drawable) {
        pass.set_pipeline(c.pipeline);
        pass.set_bind_group(0, c.transform_bg, &[]);
        pass.set_bind_group(1, &c.style_bg, &[]);
        pass.set_bind_group(2, &c.field_bg, &[]);
        if let Some(label) = c.label.as_ref() {
            pass.set_bind_group(3, label.snapshot.label_gap_bind_group(), &[]);
        }
        pass.draw(0..FIELD_VERTICES, 0..1);
        // Labels over the lines they name, still inside the data pass — so the
        // `data_area` scissor trims them and the decoration layer (axes, legend,
        // colourbar) composites on top, which is the order a legend box covering
        // a label needs.
        if let Some(l) = c.label.as_ref() {
            pass.set_pipeline(l.pipeline);
            pass.set_bind_group(0, c.transform_bg, &[]);
            pass.set_bind_group(1, l.snapshot.bind_group(), &[]);
            pass.set_vertex_buffer(0, l.snapshot.anchors().slice(..));
            pass.draw_indirect(l.snapshot.indirect(), 0);
        }
    }
    // A triangle mesh's contours: the same triangles through
    // `fs_tri_contour`, over its fill.
    if let Some(m) = series.mesh_contour.as_ref() {
        super::tri_mesh::issue_tri_mesh_layer(pass, m);
    }

    // Arrows: over the field and contours, under errorbars, lines and markers.
    // No vertex buffers; `vs_main` reads sample `instance_index` from group 2.
    // Streamline arrowheads draw indirect: one instance per arc slot, the
    // count the arc scan wrote on the GPU, group 3 the slots' arc data.
    if let Some(v) = series.vector.as_ref() {
        draw_vector_layer(pass, v);
    }

    // Stems first (#206): under the error bars, the line and the markers.
    if let Some(stem) = series.stem.as_ref() {
        // 6 vertices = one quad (see `vs_stem`).
        draw_errorbar_layer(pass, stem, 6);
    }
    if let Some(eb) = series.errorbar.as_ref() {
        // 36 vertices = 6 quads × 2 triangles (see errorbar_columnar.wgsl).
        draw_errorbar_layer(pass, eb, 36);
    }
}

/// The draws of one series over its line stroke: parallel coordinates,
/// trees, stars and markers.
fn issue_series_over_line(
    pass: &mut wgpu::RenderPass<'_>,
    series: &SeriesLayers<'_>,
    markers: Option<MarkerScissor>,
) {
    if let Some(p) = series.parallel.as_ref() {
        draw_parallel_layer(pass, p);
    }
    if let Some(t) = series.tree.as_ref() {
        draw_tree_layer(pass, t);
    }
    if let Some(s) = series.line_extra.as_ref() {
        // Constellation star pass: indirect draw — the instance count was
        // computed on the GPU from the polyline's total arc (line_arc.wgsl
        // star_indirect), so the CPU never sees, nor caps, the star count.
        pass.set_pipeline(s.pipeline);
        pass.set_bind_group(0, s.transform_bg, &[]);
        pass.set_bind_group(1, s.style_bg, &[]);
        pass.set_bind_group(2, s.texture_bg, &[]);
        pass.set_bind_group(3, s.star_bg, &[]);
        pass.draw_indirect(s.indirect, 0);
    }

    if let Some(s) = series.scatter.as_ref() {
        MarkerScissor::around(markers, pass, |pass| draw_scatter_layer(pass, s));
    }
}

/// Issue one scatter layer: the markers of a flat, ternary or 3D series
/// (the 3D one into a pass with the depth attachment, its camera as
/// group 3).
pub(crate) fn draw_scatter_layer(pass: &mut wgpu::RenderPass<'_>, s: &ColumnScatterLayer<'_>) {
    // A draw order (#1040): one instance per entry of the order, every
    // column read from the pool through group 1.
    if let Some((rows_bg, rows)) = &s.order {
        if *rows == 0 {
            return;
        }
        pass.set_pipeline(s.pipeline);
        pass.set_bind_group(0, s.transform_bg, &[]);
        pass.set_bind_group(1, rows_bg, &[]);
        if let Some(map) = s.style_map_bg {
            pass.set_bind_group(2, map, &[]);
            if let Some(value_map) = s.value_map_bg {
                pass.set_bind_group(3, value_map, &[]);
            }
        }
        pass.set_vertex_buffer(0, s.quad_vb.slice(..));
        pass.draw(0..4, 0..*rows);
        return;
    }
    let count =
        s.x.len_values
            .min(s.y.len_values)
            .min(s.third.map_or(usize::MAX, |c| c.len_values))
            .min(segment_rows(s.segments)) as u32;
    if count == 0 {
        return;
    }
    pass.set_pipeline(s.pipeline);
    pass.set_bind_group(0, s.transform_bg, &[]);
    pass.set_bind_group(1, s.style_bg, &[]);
    if let Some(map) = s.style_map_bg {
        pass.set_bind_group(2, map, &[]);
        // A 3D series binds its value map and camera as one group.
        if s.view3d.is_none() {
            // A mapped scatter layer always carries its value map group;
            // a layer without one would fail draw validation, which the
            // device health reports.
            if let Some(value_map) = s.value_map_bg {
                pass.set_bind_group(3, value_map, &[]);
            }
        }
    } else if let Some(tex) = s.texture_bg {
        pass.set_bind_group(2, tex, &[]);
    }
    if let Some(view3d) = &s.view3d {
        pass.set_bind_group(3, &view3d.bind_group, &[]);
    }
    pass.set_vertex_buffer(0, s.quad_vb.slice(..));
    pass.set_vertex_buffer(1, s.pool_buffer.slice(s.x.byte_range()));
    pass.set_vertex_buffer(2, s.pool_buffer.slice(s.y.byte_range()));
    // A ternary series' third component or a 3D series' height, after the
    // slots its pipeline shares with the plain one.
    if let Some(c) = s.third {
        let slot = if s.style_map_bg.is_some() { 6 } else { 3 };
        pass.set_vertex_buffer(slot, s.pool_buffer.slice(c.byte_range()));
    }
    if s.style_map_bg.is_some() {
        let style_index = s.style_index.as_ref().unwrap_or(&s.x);
        pass.set_vertex_buffer(3, s.pool_buffer.slice(style_index.byte_range()));
        let color_value = s.color_value.as_ref().unwrap_or(&s.x);
        pass.set_vertex_buffer(4, s.pool_buffer.slice(color_value.byte_range()));
        let size_value = s.size_value.as_ref().unwrap_or(&s.x);
        pass.set_vertex_buffer(5, s.pool_buffer.slice(size_value.byte_range()));
    }
    set_segment_slots(pass, s.pool_buffer, s.style_map_bg.is_some(), s.segments);
    pass.draw(0..4, 0..count);
}

/// The rows a genomic series' segment columns hold (#645): no bound
/// without them.
pub(crate) fn segment_rows(segments: Option<[ColumnHandle; 2]>) -> usize {
    segments.map_or(usize::MAX, |[x, y]| x.len_values.min(y.len_values))
}

/// Bind a genomic series' segment columns at slots 3 and 4, or 6 and 7
/// on a mapped pipeline (#645).
pub(crate) fn set_segment_slots(
    pass: &mut wgpu::RenderPass<'_>,
    pool: &wgpu::Buffer,
    mapped: bool,
    segments: Option<[ColumnHandle; 2]>,
) {
    if let Some([x, y]) = segments {
        let first = if mapped { 6 } else { 3 };
        pass.set_vertex_buffer(first, pool.slice(x.byte_range()));
        pass.set_vertex_buffer(first + 1, pool.slice(y.byte_range()));
    }
}

/// Issue one series' picked highlights: the selected bars and fields and the
/// pick rings, after every body. The caller must have already set the
/// viewport (panel) and scissor (data_area).
pub(crate) fn issue_series_picked(pass: &mut wgpu::RenderPass<'_>, series: &SeriesLayers<'_>) {
    issue_series_picked_with(pass, series, None);
}

/// [`issue_series_picked`] with the picked rings under the markers' own
/// scissor (`markers`, #895).
pub(crate) fn issue_series_picked_with(
    pass: &mut wgpu::RenderPass<'_>,
    series: &SeriesLayers<'_>,
    markers: Option<MarkerScissor>,
) {
    // The picked surface sample's patch (or a mesh's picked triangle, #210),
    // over whatever is in front of it (#49 D4): the live slot has no depth.
    if let Some(patch) = &series.highlighted_surface {
        super::surface_mesh::issue_surface_layer(pass, patch);
    }
    if let Some(patch) = &series.selected_surface {
        super::surface_mesh::issue_surface_layer(pass, patch);
    }
    // A molecule's picked atoms and bonds (#560), over what is in front of
    // them, as the surface patch.
    for picked in &series.picked_molecule {
        super::molecule::issue_molecule_picked(pass, picked);
    }
    // A cartoon's picked residues (#562), likewise.
    for picked in &series.picked_cartoon {
        super::cartoon::issue_cartoon_layer(pass, picked);
    }
    for selection in &series.selected_bars {
        pass.set_pipeline(selection.pipeline);
        pass.set_bind_group(0, selection.transform_bg, &[]);
        pass.set_bind_group(1, &selection.style_bg, &[]);
        if let Some(map) = selection.style_map_bg {
            pass.set_bind_group(2, map, &[]);
        }
        if let Some(category) = &selection.category {
            pass.set_bind_group(2, &category.style_map, &[]);
            pass.set_bind_group(3, &category.bind_group, &[]);
            pass.draw(
                0..selection.vertices,
                selection.instance..selection.instance.saturating_add(selection.instances),
            );
            continue;
        }
        let edges = selection.edges.byte_range();
        let edges_next = (edges.start + selection.edges.value_bytes())..edges.end;
        pass.set_vertex_buffer(0, selection.pool_buffer.slice(edges.clone()));
        pass.set_vertex_buffer(1, selection.pool_buffer.slice(edges_next));
        pass.set_vertex_buffer(
            2,
            selection.pool_buffer.slice(selection.values.byte_range()),
        );
        // One bin picked, or every bin a row set highlights (#651).
        pass.draw(
            0..selection.vertices,
            selection.instance..selection.instance.saturating_add(selection.instances),
        );
    }

    // The picked row of a parallel coordinates series, over every row.
    if let Some(p) = series.parallel.as_ref() {
        draw_parallel_selection(pass, p);
    }
    if let Some(t) = series.tree.as_ref() {
        draw_tree_selection(pass, t);
    }

    for selection in series.selected_fields.iter().filter(|layer| layer.drawable) {
        pass.set_pipeline(selection.pipeline);
        pass.set_bind_group(0, selection.transform_bg, &[]);
        pass.set_bind_group(1, &selection.selection_bg, &[]);
        pass.set_bind_group(2, &selection.field_bg, &[]);
        // A labelled contour's highlight pipeline reads the label gaps the
        // contour draw leaves; the plain one ignores the extra group.
        if let Some(label) = series.contour.as_ref().and_then(|c| c.label.as_ref()) {
            pass.set_bind_group(3, label.snapshot.label_gap_bind_group(), &[]);
        }
        pass.draw(0..selection.vertices, selection.instances.clone());
    }

    if let Some(m) = markers
        && !series.picked.is_empty()
    {
        MarkerScissor::set(pass, m.markers);
    }
    for p in &series.picked {
        pass.set_pipeline(p.pipeline);
        pass.set_bind_group(0, p.transform_bg, &[]);
        pass.set_bind_group(1, &p.style_bg, &[]);
        if let Some(map) = p.style_map_bg {
            pass.set_bind_group(2, map, &[]);
            if p.view3d.is_none() {
                // As for the mapped scatter draw above.
                if let Some(value_map) = p.value_map_bg {
                    pass.set_bind_group(3, value_map, &[]);
                }
            }
        }
        // A 3D series' ring: the camera (with its value map when mapped).
        if let Some(view3d) = &p.view3d {
            pass.set_bind_group(3, &view3d.bind_group, &[]);
        }
        pass.set_vertex_buffer(0, p.quad_vb.slice(..));
        // The rings of the rows a series highlights (#651): one instance per
        // row, every column read from the pool through group 1.
        if let Some(rows) = p.highlight {
            pass.draw(0..4, 0..rows);
            continue;
        }
        pass.set_vertex_buffer(1, p.pool_buffer.slice(p.x.byte_range()));
        pass.set_vertex_buffer(2, p.pool_buffer.slice(p.y.byte_range()));
        if let Some(c) = p.third {
            let slot = if p.style_map_bg.is_some() { 6 } else { 3 };
            pass.set_vertex_buffer(slot, p.pool_buffer.slice(c.byte_range()));
        }
        if p.style_map_bg.is_some() {
            let style_index = p.style_index.as_ref().unwrap_or(&p.x);
            pass.set_vertex_buffer(3, p.pool_buffer.slice(style_index.byte_range()));
            let color_value = p.color_value.as_ref().unwrap_or(&p.x);
            pass.set_vertex_buffer(4, p.pool_buffer.slice(color_value.byte_range()));
            let size_value = p.size_value.as_ref().unwrap_or(&p.x);
            pass.set_vertex_buffer(5, p.pool_buffer.slice(size_value.byte_range()));
        }
        set_segment_slots(pass, p.pool_buffer, p.style_map_bg.is_some(), p.segments);
        pass.draw(0..4, p.instance..p.instance + 1);
    }
    if let Some(m) = markers
        && !series.picked.is_empty()
    {
        MarkerScissor::set(pass, m.piece);
    }
}

/// Issue one series' value labels and its selected label's box. Called for
/// every series after every picked highlight; the caller has set the
/// viewport (panel) and scissor (data_area).
pub(crate) fn issue_series_value_labels(
    pass: &mut wgpu::RenderPass<'_>,
    series: &SeriesLayers<'_>,
) {
    if let Some(layer) = series.value_labels.as_ref() {
        issue_value_labels(pass, layer);
    }
}

/// Every series' fill, then every body, each loop in SSOT series order: the
/// part of a panel a resident composite caches. The fill loop comes first by
/// construction so another series' fill can never cover this series' line.
/// The caller has set the viewport (panel) and the scissor (data area).
/// Issue every series' surface: the 3D draw, into a pass with the panel
/// composite's depth-stencil attachment.
/// Every series' ternary region fill, in series order, into a pass with
/// the stencil attachment: under every fill and body, as the line fills
/// are under every body.
pub(crate) fn issue_series_regions(
    pass: &mut wgpu::RenderPass<'_>,
    series_list: &[SeriesLayers<'_>],
) {
    for s in series_list {
        if let Some(region) = &s.region {
            super::ternary_region::issue_ternary_region_layer(pass, region);
        }
    }
}

/// One vector series' arrows: direct, one instance per arrow, or indirect
/// for the streamline arrowheads (group 3 their arc slot data); a 3D
/// series' arrows (#211) bind the camera as group 3.
fn draw_vector_layer(pass: &mut wgpu::RenderPass<'_>, v: &vector::ColumnVectorLayer<'_>) {
    match v.indirect {
        Some((args, slots)) => {
            pass.set_pipeline(v.pipeline);
            pass.set_bind_group(0, v.transform_bg, &[]);
            pass.set_bind_group(1, &v.style_bg, &[]);
            pass.set_bind_group(2, &v.vector_bg, &[]);
            pass.set_bind_group(3, slots, &[]);
            pass.draw_indirect(args, 0);
        }
        None if v.count > 0 => {
            pass.set_pipeline(v.pipeline);
            pass.set_bind_group(0, v.transform_bg, &[]);
            pass.set_bind_group(1, &v.style_bg, &[]);
            pass.set_bind_group(2, &v.vector_bg, &[]);
            if let Some(camera) = &v.view3d {
                pass.set_bind_group(3, &camera.bind_group, &[]);
            }
            pass.draw(0..vector::ARROW_VERTICES, 0..v.count);
            // The highlighted edges (#651), then the picked edge over the
            // edges (#669).
            for (pipeline, style_bg, instances) in v.highlighted.iter().chain(&v.selected) {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, style_bg, &[]);
                pass.draw(0..vector::ARROW_VERTICES, instances.clone());
            }
        }
        None => {}
    }
}

pub(crate) fn issue_series_surfaces(
    pass: &mut wgpu::RenderPass<'_>,
    series_list: &[SeriesLayers<'_>],
) {
    // The floor contours first, without writing depth: the surfaces blend
    // over them, so an opaque surface covers the floor under it and a
    // translucent one (`fill.opacity` below 1) shows it through.
    for s in series_list {
        if let Some(floor) = &s.floor {
            super::surface_mesh::issue_surface_layer(pass, floor);
        }
    }
    for s in series_list {
        if let Some(surface) = &s.surface {
            super::surface_mesh::issue_surface_layer(pass, surface);
        }
    }
    // The 3D arrows (#211), lines and markers (#132), depth tested against
    // the surfaces and each other: every series' arrows, then lines, then
    // markers, as the flat bodies order them (arrows under lines).
    for s in series_list {
        if let Some(vector) = &s.vector_3d {
            draw_vector_layer(pass, vector);
        }
    }
    for s in series_list {
        if let Some(line) = &s.line_3d {
            draw_line_layer(pass, line);
        }
    }
    for s in series_list {
        if let Some(scatter) = &s.scatter_3d {
            draw_scatter_layer(pass, scatter);
        }
    }
    // The molecules (#560): their impostors write the depth of each hit,
    // so the order among the 3D series decides no pixel.
    for s in series_list {
        if let Some(molecule) = &s.molecule {
            super::molecule::issue_molecule_layer(pass, molecule);
        }
    }
    // The cartoons (#562): triangles through the depth test.
    for s in series_list {
        if let Some(cartoon) = &s.cartoon {
            super::cartoon::issue_cartoon_layer(pass, cartoon);
        }
    }
}

/// The scissors a piece's data draws switch between when its panel draws
/// markers whole past the plot edge (#895): `piece` for every mark but the
/// markers and their picked rings, `markers` (the panel, within the
/// target and the host's clip) for those. Each is `[x, y, width, height]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MarkerScissor {
    pub(crate) piece: [u32; 4],
    pub(crate) markers: [u32; 4],
}

impl MarkerScissor {
    fn set(pass: &mut wgpu::RenderPass<'_>, [x, y, w, h]: [u32; 4]) {
        pass.set_scissor_rect(x, y, w, h);
    }

    /// Draw `draw` under the markers' scissor, then go back to the piece's.
    fn around(
        scissor: Option<Self>,
        pass: &mut wgpu::RenderPass<'_>,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        match scissor {
            Some(s) => {
                Self::set(pass, s.markers);
                draw(pass);
                Self::set(pass, s.piece);
            }
            None => draw(pass),
        }
    }
}

/// Every series' fill, then every series' body, the markers under their
/// own scissor when `markers` gives one (#895), in the part of the draw
/// sequence `cursor` issues (#978).
pub(crate) fn issue_series_bodies_in(
    pass: &mut wgpu::RenderPass<'_>,
    series_list: &[SeriesLayers<'_>],
    markers: Option<MarkerScissor>,
    cursor: &mut DrawCursor<'_>,
) {
    issue_series_fills_in(pass, series_list, cursor);
    issue_series_bodies_without_fills_in(pass, series_list, markers, cursor);
}

/// The first step of [`issue_series_bodies_in`]: every series' fill, under
/// every series' body, in the part of the draw sequence `cursor` issues
/// (#978). A fill is not split: it goes in the pass where its position
/// falls.
pub(crate) fn issue_series_fills_in(
    pass: &mut wgpu::RenderPass<'_>,
    series_list: &[SeriesLayers<'_>],
    cursor: &mut DrawCursor<'_>,
) {
    if cursor.here() {
        for s in series_list {
            issue_series_fill(pass, s);
        }
    }
}

/// The second step of [`issue_series_bodies_in`]: every series' body over the
/// fills, the markers under their own scissor when `markers` gives one
/// (#895), in the part of the draw sequence `cursor` issues (#978).
pub(crate) fn issue_series_bodies_without_fills_in(
    pass: &mut wgpu::RenderPass<'_>,
    series_list: &[SeriesLayers<'_>],
    markers: Option<MarkerScissor>,
    cursor: &mut DrawCursor<'_>,
) {
    for s in series_list {
        issue_series_data_in(pass, s, markers, cursor);
    }
}

/// Issue one error-bar module draw over its anchor and error columns: an
/// error bar (36 vertices, six quads) or a stem (6 vertices, one quad).
fn draw_errorbar_layer(
    pass: &mut wgpu::RenderPass<'_>,
    eb: &ColumnErrorBarDraw<'_>,
    vertices: u32,
) {
    let count = [
        eb.x.len_values,
        eb.y.len_values,
        eb.err_y_lo.len_values,
        eb.err_y_hi.len_values,
        eb.err_x_lo.len_values,
        eb.err_x_hi.len_values,
    ]
    .into_iter()
    .min()
    .unwrap_or(0) as u32;
    if count > 0 {
        pass.set_pipeline(eb.pipeline);
        pass.set_bind_group(0, eb.transform_bg, &[]);
        pass.set_bind_group(1, eb.style_bg, &[]);
        if let Some(map) = eb.style_map_bg {
            pass.set_bind_group(2, map, &[]);
        }
        pass.set_vertex_buffer(0, eb.pool_buffer.slice(eb.x.byte_range()));
        pass.set_vertex_buffer(1, eb.pool_buffer.slice(eb.y.byte_range()));
        pass.set_vertex_buffer(2, eb.pool_buffer.slice(eb.err_y_lo.byte_range()));
        pass.set_vertex_buffer(3, eb.pool_buffer.slice(eb.err_y_hi.byte_range()));
        pass.set_vertex_buffer(4, eb.pool_buffer.slice(eb.err_x_lo.byte_range()));
        pass.set_vertex_buffer(5, eb.pool_buffer.slice(eb.err_x_hi.byte_range()));
        if eb.style_map_bg.is_some() {
            let style_index = eb.style_index.as_ref().unwrap_or(&eb.x);
            pass.set_vertex_buffer(6, eb.pool_buffer.slice(style_index.byte_range()));
        }
        pass.draw(0..vertices, 0..count);
    }
}
