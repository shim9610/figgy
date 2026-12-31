//! 3D charts: `Config.view_3d` and the surface look of a heatmap.
//!
//! With `view_3d: Some(..)` the chart draws a box in its data area, seen
//! through a camera kept in the SSOT. A `Heatmap` series draws as a surface:
//! its grid's x and y on `bottom_x` and `left_y`, the cell value as the
//! height on `right_y`, coloured through the colourbar. A `Contour` series
//! draws its isolines on the box floor, and a `HeatmapContour` both. The
//! data type is the heatmap's: switching a heatmap between 2D and 3D is one
//! configuration change. [`SurfaceStyle`], an optional field of the heatmap
//! series, holds the surface's look; absent, every option takes its default.
//!
//! The renderer projects, depth-tests, maps colour and, for a lit material,
//! derives shading normals from the neighbouring heights on every draw:
//! appearance only, never stored. Hover and selection
//! report the grid sample and its values read back from the pool.
//!
//! [`Config::view_matrix`] is the one camera matrix: the GPU uniform, every
//! 3D decoration, the hit tests and the drags read it.

use crate::config::{AxisOptions, AxisScale, Config};
use crate::data_config::{
    DataRenderType, FillMode, GridLayout, LineInterpolation, MatrixOrientation, MatrixRef,
    SeriesConfig, VectorSeries,
};
use crate::material::Material;
use crate::{Color, ColumnId};

/// Degrees of camera turn per pixel of a data-area drag on a 3D chart.
pub(crate) const ORBIT_DEGREES_PER_PX: f64 = 0.5;

/// The eye distance the box is fitted at, in half-diagonals of the box:
/// [`View3d::distance`] above it shrinks the box. A distance below it
/// never enlarges the box past the fit, so the box axes' ticks, labels
/// and titles stay inside the chart area; in perspective it still
/// foreshortens more.
pub(crate) const REFERENCE_DISTANCE: f64 = 3.0;

/// The allowed eye distances, in half-diagonals of the box.
pub(crate) const DISTANCE_RANGE: std::ops::RangeInclusive<f64> = 1.2..=100.0;

/// The allowed relative box lengths.
pub(crate) const BOX_ASPECT_RANGE: std::ops::RangeInclusive<f64> = 0.05..=20.0;

/// The box's relative x : y : z lengths when [`View3d::box_aspect`] is
/// `None`.
pub(crate) const DEFAULT_BOX_ASPECT: [f64; 3] = [1.0, 1.0, 0.75];

/// How the box is projected onto the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Projection3d {
    /// Parallel projection: a distance change scales the view.
    Orthographic,
    /// A pinhole at [`View3d::distance`]: nearer parts are larger, and a
    /// shorter distance foreshortens more. The box is fitted to the data
    /// area at `REFERENCE_DISTANCE`, or at the distance itself when it is
    /// shorter, so the distance alone sets the perspective.
    Perspective,
}

/// The camera of a 3D chart (`Config.view_3d`). The box's axes are x
/// (`bottom_x`), y (`left_y`) and z (`right_y`, up).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default = "crate::defaults::view3d"))]
#[non_exhaustive]
pub struct View3d {
    /// The camera's turn around the z axis, in degrees from the +x axis
    /// towards +y. Any finite value; it is read modulo 360.
    pub azimuth_degrees: f64,
    /// The camera's height above the floor plane, in degrees, `-90..=90`.
    pub elevation_degrees: f64,
    /// The eye distance in half-diagonals of the box,
    /// `DISTANCE_RANGE`; `REFERENCE_DISTANCE` (the default) fits the
    /// box in the data area. A larger distance shrinks the box; a smaller
    /// one keeps the fitted size (an orthographic view looks as at the
    /// reference distance, a perspective one foreshortens more), so the
    /// box axes never leave the chart area.
    pub distance: f64,
    pub projection: Projection3d,
    /// The relative x : y : z box lengths, each in `BOX_ASPECT_RANGE`.
    /// `None` (the default, omitted from JSON) is `DEFAULT_BOX_ASPECT`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub box_aspect: Option<[f64; 3]>,
    /// Far parts of the box fade towards a colour (#564). `None` (the
    /// default, omitted from JSON) draws no fade.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub depth_cue: Option<DepthCue>,
    /// A line along silhouettes and depth discontinuities (#564). `None`
    /// (the default, omitted from JSON) draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub outline: Option<Outline3d>,
    /// Soft darkening of creases, pockets and packed parts, from the
    /// panel's depth (#564). `None` (the default, omitted from JSON)
    /// draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub ambient_occlusion: Option<AmbientOcclusion>,
}

impl View3d {
    /// The documented default, built without the `helpers` feature: the
    /// value `View3d::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::view3d()
    }

    /// Sets [`Self::azimuth_degrees`], for chained construction.
    pub fn with_azimuth_degrees(mut self, azimuth_degrees: f64) -> Self {
        self.azimuth_degrees = azimuth_degrees;
        self
    }

    /// Sets [`Self::elevation_degrees`], for chained construction.
    pub fn with_elevation_degrees(mut self, elevation_degrees: f64) -> Self {
        self.elevation_degrees = elevation_degrees;
        self
    }

    /// Sets [`Self::distance`], for chained construction.
    pub fn with_distance(mut self, distance: f64) -> Self {
        self.distance = distance;
        self
    }

    /// Sets [`Self::projection`], for chained construction.
    pub fn with_projection(mut self, projection: Projection3d) -> Self {
        self.projection = projection;
        self
    }

    /// Sets [`Self::box_aspect`], for chained construction.
    pub fn with_box_aspect(mut self, box_aspect: Option<[f64; 3]>) -> Self {
        self.box_aspect = box_aspect;
        self
    }

    /// Sets [`Self::depth_cue`], for chained construction.
    pub fn with_depth_cue(mut self, depth_cue: Option<DepthCue>) -> Self {
        self.depth_cue = depth_cue;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: Option<Outline3d>) -> Self {
        self.outline = outline;
        self
    }

    /// Sets [`Self::ambient_occlusion`], for chained construction.
    pub fn with_ambient_occlusion(mut self, ambient_occlusion: Option<AmbientOcclusion>) -> Self {
        self.ambient_occlusion = ambient_occlusion;
        self
    }
}

/// The depth cue of a 3D panel (#564): fragments fade towards a colour
/// with their depth in the box. The near and far ends are the box's own,
/// seen through the camera, so the fade does not depend on the data.
/// Appearance only: the series' colours stay the host's.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::depth_cue")
)]
#[non_exhaustive]
pub struct DepthCue {
    /// Where the fade begins, as a fraction of the box's depth from its
    /// near end, `0..=1`.
    pub start: f32,
    /// How far a fragment at the box's far end is faded, `0..=1`.
    pub strength: f32,
    /// The colour faded towards. `None` (the default, omitted from JSON)
    /// takes the chart's `plot_background`, else its `background`, else
    /// white.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<Color>,
}

impl DepthCue {
    /// The documented default, built without the `helpers` feature: the
    /// value `DepthCue::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::depth_cue()
    }

    /// Sets [`Self::start`], for chained construction.
    pub fn with_start(mut self, start: f32) -> Self {
        self.start = start;
        self
    }

    /// Sets [`Self::strength`], for chained construction.
    pub fn with_strength(mut self, strength: f32) -> Self {
        self.strength = strength;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }
}

/// The outline of a 3D panel (#564): a line along silhouettes and depth
/// discontinuities, so overlapping parts separate.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::outline_3d")
)]
#[non_exhaustive]
pub struct Outline3d {
    /// Logical pixels, `0.25..=8`: an export at 2x draws it twice as many
    /// output pixels wide.
    pub width: f32,
    pub color: Color,
}

impl Outline3d {
    /// The documented default, built without the `helpers` feature: the
    /// value `Outline3d::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::outline_3d()
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

/// The ambient occlusion of a 3D panel (#564): screen-space, from the
/// panel's depth. Creases, pockets and places where parts pack together
/// darken softly.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::ambient_occlusion")
)]
#[non_exhaustive]
pub struct AmbientOcclusion {
    /// How far an occluder reaches, in logical pixels, `1..=64`.
    pub radius: f32,
    /// How dark a fully occluded fragment gets, `0..=1`.
    pub strength: f32,
}

impl AmbientOcclusion {
    /// The documented default, built without the `helpers` feature: the
    /// value `AmbientOcclusion::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::ambient_occlusion()
    }

    /// Sets [`Self::radius`], for chained construction.
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Sets [`Self::strength`], for chained construction.
    pub fn with_strength(mut self, strength: f32) -> Self {
        self.strength = strength;
        self
    }
}

/// The allowed outline widths, in logical pixels.
pub(crate) const OUTLINE_WIDTH_RANGE: std::ops::RangeInclusive<f32> = 0.25..=8.0;

/// The allowed ambient occlusion radii, in logical pixels.
pub(crate) const OCCLUSION_RADIUS_RANGE: std::ops::RangeInclusive<f32> = 1.0..=64.0;

/// The grid lines a surface draws over its fill, along the grid's rows and
/// columns only.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct SurfaceWireframe {
    pub color: Color,
    /// Logical pixels, constant on screen.
    pub width: f32,
}

impl SurfaceWireframe {
    /// The documented default, built without the `helpers` feature: the
    /// value `SurfaceWireframe::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::surface_wireframe()
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

/// The look of a heatmap drawn as a surface on a 3D chart. The fill's
/// shading and opacity are the heatmap's own `fill`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default = "crate::defaults::surface_style")
)]
#[non_exhaustive]
pub struct SurfaceStyle {
    /// A second grid of the same shape to colour the surface by; `None`
    /// (the default, omitted from JSON) colours by the height.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub color_matrix: Option<MatrixRef>,
    /// `None` (the default, omitted from JSON) draws no wireframe.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub wireframe: Option<SurfaceWireframe>,
    /// `Flat` (the default) is unlit.
    pub material: Material,
    pub gloss: f32,
    pub texture_strength: f32,
    pub texture_scale: f32,
    /// The brightness the picked sample's patch gains.
    pub emphasis_brightness: f32,
}

impl SurfaceStyle {
    /// The documented default, built without the `helpers` feature: the
    /// value `SurfaceStyle::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::surface_style()
    }

    /// Sets [`Self::color_matrix`], for chained construction.
    pub fn with_color_matrix(mut self, color_matrix: Option<MatrixRef>) -> Self {
        self.color_matrix = color_matrix;
        self
    }

    /// Sets [`Self::wireframe`], for chained construction.
    pub fn with_wireframe(mut self, wireframe: Option<SurfaceWireframe>) -> Self {
        self.wireframe = wireframe;
        self
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::texture_strength`], for chained construction.
    pub fn with_texture_strength(mut self, texture_strength: f32) -> Self {
        self.texture_strength = texture_strength;
        self
    }

    /// Sets [`Self::texture_scale`], for chained construction.
    pub fn with_texture_scale(mut self, texture_scale: f32) -> Self {
        self.texture_scale = texture_scale;
        self
    }

    /// Sets [`Self::emphasis_brightness`], for chained construction.
    pub fn with_emphasis_brightness(mut self, emphasis_brightness: f32) -> Self {
        self.emphasis_brightness = emphasis_brightness;
        self
    }
}

impl SurfaceStyle {
    /// The look a surface draws with: `style`, or the documented default
    /// when a series sets none (#266). Borrowed when given.
    pub fn resolved(style: Option<&Self>) -> std::borrow::Cow<'_, Self> {
        match style {
            Some(style) => std::borrow::Cow::Borrowed(style),
            None => std::borrow::Cow::Owned(crate::defaults::surface_style()),
        }
    }
}

/// The camera of a 3D chart as one projective map from box coordinates
/// `t` (each axis' fraction, `0..=1`) to the chart's pixel space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewMatrix {
    /// Row-major: `[x·w, y·w, depth·w, w] = m · [tx, ty, tz, 1]`, `x` and
    /// `y` in chart pixels (y down), `depth` in `0..=1` (0 nearest).
    pub m: [[f64; 4]; 4],
}

impl ViewMatrix {
    /// The pixel position and depth of box point `t`, or `None` behind the
    /// eye.
    pub fn project(&self, t: [f64; 3]) -> Option<[f64; 3]> {
        let row = |r: &[f64; 4]| r[0] * t[0] + r[1] * t[1] + r[2] * t[2] + r[3];
        let w = row(&self.m[3]);
        (w > 1e-9).then(|| {
            [
                row(&self.m[0]) / w,
                row(&self.m[1]) / w,
                row(&self.m[2]) / w,
            ]
        })
    }

    /// The matrix as `f32` columns, the layout of a WGSL `mat4x4<f32>`.
    pub fn columns_f32(&self) -> [[f32; 4]; 4] {
        let mut c = [[0.0f32; 4]; 4];
        for (j, col) in c.iter_mut().enumerate() {
            for (i, v) in col.iter_mut().enumerate() {
                *v = self.m[i][j] as f32;
            }
        }
        c
    }
}

impl View3d {
    /// The box's relative lengths, normalized so the half-diagonal is 1.
    pub fn half_extents(&self) -> [f64; 3] {
        let a = self.box_aspect.unwrap_or(DEFAULT_BOX_ASPECT);
        let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-12);
        [a[0] / len, a[1] / len, a[2] / len]
    }

    /// The unit vector from the box centre towards the eye.
    pub fn eye_direction(&self) -> [f64; 3] {
        let (a, e) = (
            self.azimuth_degrees.to_radians(),
            self.elevation_degrees.to_radians(),
        );
        [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()]
    }

    /// The screen's right and up directions in box space.
    fn screen_axes(&self) -> ([f64; 3], [f64; 3]) {
        let a = self.azimuth_degrees.to_radians();
        let d = self.eye_direction();
        let r = [-a.sin(), a.cos(), 0.0];
        // u = r × (−d)
        let u = [
            -(r[1] * d[2] - r[2] * d[1]),
            -(r[2] * d[0] - r[0] * d[2]),
            -(r[0] * d[1] - r[1] * d[0]),
        ];
        (r, u)
    }

    /// The camera map from box coordinates `t` to unscaled screen
    /// coordinates (x right, y up) and depth, with the eye at `distance`:
    /// rows of `[sx·w, sy·w, depth·w, w]`.
    fn camera(&self, distance: f64) -> [[f64; 4]; 4] {
        let h = self.half_extents();
        let d = self.eye_direction();
        let (r, u) = self.screen_axes();
        // p = (2t − 1)·h, so a linear form v·p is Σ 2·v_i·h_i·t_i − v_i·h_i.
        let affine = |v: [f64; 3], scale: f64, offset: f64| -> [f64; 4] {
            [
                2.0 * v[0] * h[0] * scale,
                2.0 * v[1] * h[1] * scale,
                2.0 * v[2] * h[2] * scale,
                -(v[0] * h[0] + v[1] * h[1] + v[2] * h[2]) * scale + offset,
            ]
        };
        match self.projection {
            // w = distance / 3: a parallel view scaled by 3 / distance.
            Projection3d::Orthographic => {
                let w = distance / REFERENCE_DISTANCE;
                let depth = affine(d, -0.5 * w, 0.5 * w);
                [
                    affine(r, 1.0, 0.0),
                    affine(u, 1.0, 0.0),
                    depth,
                    [0.0, 0.0, 0.0, w],
                ]
            }
            // w = (distance − d·p) / 3, the depth along the view; the box
            // lies between near = distance − 1 and far = distance + 1, and
            // depth = far / (far − near) · (1 − near / w).
            Projection3d::Perspective => {
                let w = affine(d, -1.0 / REFERENCE_DISTANCE, distance / REFERENCE_DISTANCE);
                let (near, far) = (
                    (distance - 1.0) / REFERENCE_DISTANCE,
                    (distance + 1.0) / REFERENCE_DISTANCE,
                );
                let k = far / (far - near);
                let depth = [w[0] * k, w[1] * k, w[2] * k, (w[3] - near) * k];
                [affine(r, 1.0, 0.0), affine(u, 1.0, 0.0), depth, w]
            }
        }
    }

    /// The eight corners of the box in box coordinates.
    pub fn corners() -> [[f64; 3]; 8] {
        let mut out = [[0.0; 3]; 8];
        for (i, c) in out.iter_mut().enumerate() {
            *c = [(i & 1) as f64, ((i >> 1) & 1) as f64, ((i >> 2) & 1) as f64];
        }
        out
    }

    /// Validate the camera's values.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("view_3d", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        if !self.azimuth_degrees.is_finite() {
            return Err(crate::RuleKind::View3dAzimuthNotFinite);
        }
        if !(self.elevation_degrees.is_finite() && (-90.0..=90.0).contains(&self.elevation_degrees))
        {
            return Err(crate::RuleKind::View3dElevationOutOfRange);
        }
        if !(self.distance.is_finite() && DISTANCE_RANGE.contains(&self.distance)) {
            return Err(crate::RuleKind::View3dDistanceOutOfRange);
        }
        if let Some(a) = self.box_aspect
            && a.iter()
                .any(|v| !(v.is_finite() && BOX_ASPECT_RANGE.contains(v)))
        {
            return Err(crate::RuleKind::View3dBoxAspectOutOfRange);
        }
        let unit = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        if let Some(cue) = &self.depth_cue
            && !(unit(cue.start) && unit(cue.strength))
        {
            return Err(crate::RuleKind::View3dDepthCueOutOfRange);
        }
        if let Some(outline) = &self.outline
            && !(outline.width.is_finite() && OUTLINE_WIDTH_RANGE.contains(&outline.width))
        {
            return Err(crate::RuleKind::View3dOutlineWidthOutOfRange);
        }
        if let Some(occlusion) = &self.ambient_occlusion
            && !(occlusion.radius.is_finite()
                && OCCLUSION_RADIUS_RANGE.contains(&occlusion.radius)
                && unit(occlusion.strength))
        {
            return Err(crate::RuleKind::View3dAmbientOcclusionOutOfRange);
        }
        Ok(())
    }
}

/// The band outside the box for an axis' ticks, labels and title, in
/// pixels; every term scales with `Config::scaled`.
fn axis_band(axis: &AxisOptions) -> f32 {
    let labels = &axis.label_style;
    let font = labels.font_size.max(0.0);
    let tick = axis.major_tick_length.max(0.0);
    let text = if labels.visible && labels.label_visible {
        font * 1.4 + font / 3.0
    } else {
        font / 9.0
    };
    let title = &axis.title_option;
    let title = if title.visible && !title.text.segments.is_empty() {
        title.text.font_size.max(0.0) * 1.4
    } else {
        0.0
    };
    tick + text + title
}

/// The edge of the box an axis is drawn on: its two box points, their pixel
/// positions (moved out by the axis' `line_offset`), and the unit screen
/// direction away from the box, along which the ticks, labels and title
/// sit.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxEdge {
    /// Box points of the axis' 0 and 1 ends.
    pub t0: [f64; 3],
    pub t1: [f64; 3],
    /// Their pixel positions, `line_offset` applied.
    pub a: [f32; 2],
    pub b: [f32; 2],
    /// Unit screen direction away from the projected box centre,
    /// perpendicular to the edge.
    pub normal: [f32; 2],
}

impl BoxEdge {
    /// The pixel point at axis fraction `f`, moved `offset` pixels along
    /// the normal.
    pub fn point(&self, f: f32, offset: f32) -> [f32; 2] {
        [
            self.a[0] + (self.b[0] - self.a[0]) * f + self.normal[0] * offset,
            self.a[1] + (self.b[1] - self.a[1]) * f + self.normal[1] * offset,
        ]
    }

    /// The unit screen direction of the edge, from its 0 to its 1 end.
    pub fn direction(&self) -> [f32; 2] {
        let (dx, dy) = (self.b[0] - self.a[0], self.b[1] - self.a[1]);
        let len = dx.hypot(dy).max(f32::EPSILON);
        [dx / len, dy / len]
    }
}

/// The labels' clearance band outside an edge, without the title: the
/// tick and a line of labels.
fn label_band(axis: &AxisOptions) -> f32 {
    let labels = &axis.label_style;
    let font = labels.font_size.max(0.0);
    let tick = axis.major_tick_length.max(0.0);
    let text = if labels.visible && labels.label_visible {
        font * 1.4 + font / 3.0
    } else {
        font / 9.0
    };
    tick + text
}

/// The axis of box direction `k`: 0 x `bottom_x`, 1 y `left_y`, 2 z
/// `right_y`. The same slots a ternary chart reads its components on.
pub use crate::ternary::ternary_axis as box_axis;

impl Config {
    /// The camera matrix of this 3D chart, when it is one and has a data
    /// area: box coordinates to chart pixels and depth. The box is fitted
    /// at `REFERENCE_DISTANCE` so its eight corners sit inside the data
    /// area less a band for the axes' ticks, labels and titles, centred; a
    /// longer camera distance then zooms out. A shorter one is fitted at
    /// that distance itself: it never enlarges the box into the band,
    /// which would push the axes' labels and titles off the chart.
    pub fn view_matrix(&self) -> Option<ViewMatrix> {
        let view = self.view_3d()?;
        let area = self.data_area().ok()?.0;
        let band = f64::from(self.box_axes_band());
        let fit = view.camera(view.distance.min(REFERENCE_DISTANCE));
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for t in View3d::corners() {
            let row = |r: &[f64; 4]| r[0] * t[0] + r[1] * t[1] + r[2] * t[2] + r[3];
            let w = row(&fit[3]);
            let (sx, sy) = (row(&fit[0]) / w, row(&fit[1]) / w);
            x0 = x0.min(sx);
            x1 = x1.max(sx);
            y0 = y0.min(sy);
            y1 = y1.max(sy);
        }
        let width = (f64::from(area.width) - 2.0 * band).max(1.0);
        let height = (f64::from(area.height) - 2.0 * band).max(1.0);
        let s = (width / (x1 - x0).max(1e-9)).min(height / (y1 - y0).max(1e-9));
        let (bx, by) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let cx = f64::from(area.x) + f64::from(area.width) * 0.5;
        let cy = f64::from(area.y) + f64::from(area.height) * 0.5;
        // px = cx + s·(sx − bx), py = cy − s·(sy − by), each times w.
        let c = view.camera(view.distance);
        let combine = |a: &[f64; 4], ka: f64, kw: f64| -> [f64; 4] {
            [
                a[0] * ka + c[3][0] * kw,
                a[1] * ka + c[3][1] * kw,
                a[2] * ka + c[3][2] * kw,
                a[3] * ka + c[3][3] * kw,
            ]
        };
        Some(ViewMatrix {
            m: [
                combine(&c[0], s, cx - s * bx),
                combine(&c[1], -s, cy + s * by),
                c[2],
                c[3],
            ],
        })
    }

    /// The band the camera's fit keeps outside a 3D chart's box for the
    /// axes' ticks, labels and titles: the widest of the three axes' bands,
    /// in pixels ([`Self::view_matrix`]).
    pub(crate) fn box_axes_band(&self) -> f32 {
        (0..3)
            .map(|k| axis_band(box_axis(self, k)))
            .fold(0.0f32, f32::max)
    }

    /// The box edge axis `k` (0 x, 1 y, 2 z) is drawn on for the current
    /// camera: x and y on the floor edges nearest the eye, z on the
    /// vertical edge left-most on screen.
    pub fn box_axis_edge(&self, k: usize) -> Option<BoxEdge> {
        let view = self.view_3d()?;
        let m = self.view_matrix()?;
        let d = view.eye_direction();
        let front = |i: usize| if d[i] >= 0.0 { 1.0 } else { 0.0 };
        let (t0, t1) = match k {
            0 => ([0.0, front(1), 0.0], [1.0, front(1), 0.0]),
            1 => ([front(0), 0.0, 0.0], [front(0), 1.0, 0.0]),
            _ => {
                let corner = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]
                    .into_iter()
                    .filter_map(|c: [f64; 2]| Some((m.project([c[0], c[1], 0.0])?[0], c)))
                    .fold(None, |best: Option<(f64, [f64; 2])>, cand| match best {
                        Some(b) if b.0 <= cand.0 => Some(b),
                        _ => Some(cand),
                    })?
                    .1;
                ([corner[0], corner[1], 0.0], [corner[0], corner[1], 1.0])
            }
        };
        let pa = m.project(t0)?;
        let pb = m.project(t1)?;
        let centre = m.project([0.5, 0.5, 0.5])?;
        let (dx, dy) = ((pb[0] - pa[0]) as f32, (pb[1] - pa[1]) as f32);
        let len = dx.hypot(dy).max(f32::EPSILON);
        let mut normal = [dy / len, -dx / len];
        let mid = [
            ((pa[0] + pb[0]) * 0.5) as f32,
            ((pa[1] + pb[1]) * 0.5) as f32,
        ];
        let away = [mid[0] - centre[0] as f32, mid[1] - centre[1] as f32];
        if away[0] * normal[0] + away[1] * normal[1] < 0.0 {
            normal = [-normal[0], -normal[1]];
        }
        let offset = box_axis(self, k).line_offset;
        let shift = |p: [f64; 3]| {
            [
                p[0] as f32 + normal[0] * offset,
                p[1] as f32 + normal[1] * offset,
            ]
        };
        Some(BoxEdge {
            t0,
            t1,
            a: shift(pa),
            b: shift(pb),
            normal,
        })
    }

    /// Where the title of box axis `k` sits: centred past its edge's tick
    /// and label band along the edge's normal, parallel to the edge and
    /// reading left to right, moved by the title offsets in screen space.
    /// `label_reach` is how far the drawn tick labels reach along the normal
    /// (the widest label's extent along it, as the chrome measures it); the
    /// band is at least that, so a wide label on a near-vertical edge does
    /// not run into the title.
    pub fn box_title_placement(
        &self,
        k: usize,
        offset: (f32, f32),
        extents: crate::text::TextExtents,
        label_reach: Option<f32>,
    ) -> Option<crate::layout::TitlePlacement> {
        let edge = self.box_axis_edge(k)?;
        let band = label_band(box_axis(self, k)).max(label_reach.unwrap_or(0.0));
        let reach = band + extents.height() * 0.5;
        let mid = edge.point(0.5, reach);
        let center = (mid[0] + offset.0, mid[1] + offset.1);
        let mut dir = edge.direction();
        if dir[0] < 0.0 || (dir[0] == 0.0 && dir[1] > 0.0) {
            dir = [-dir[0], -dir[1]];
        }
        Some(crate::layout::TitlePlacement {
            origin: (
                center.0 - extents.width * 0.5,
                center.1 + (extents.ascent - extents.descent) * 0.5,
            ),
            rotation_center: center,
            rotation_degrees: dir[1].atan2(dir[0]).to_degrees(),
        })
    }

    /// The box's three back panes for the current camera, the faces whose
    /// outward normal points away from the eye: for each direction `k`,
    /// the coordinate (0 or 1) of the pane across it. The grid is drawn on
    /// them.
    pub fn box_back_panes(&self) -> Option<[f64; 3]> {
        let d = self.view_3d()?.eye_direction();
        Some([0, 1, 2].map(|i| if d[i] >= 0.0 { 0.0 } else { 1.0 }))
    }

    /// The pixel position and depth of box point `t` on this 3D chart
    /// ([`Self::view_matrix`]).
    pub fn project_3d(&self, t: [f64; 3]) -> Option<[f64; 3]> {
        self.view_matrix()?.project(t)
    }

    /// Orbit the camera of a 3D chart by a screen drag: the azimuth turns
    /// with `dx` and the elevation with `dy`, clamped to the poles.
    /// Returns whether anything changed.
    pub fn orbit_view(&mut self, dx: f32, dy: f32) -> bool {
        let Some(view) = self.view_3d_mut() else {
            return false;
        };
        let before = (view.azimuth_degrees, view.elevation_degrees);
        view.azimuth_degrees -= f64::from(dx) * ORBIT_DEGREES_PER_PX;
        view.elevation_degrees =
            (view.elevation_degrees + f64::from(dy) * ORBIT_DEGREES_PER_PX).clamp(-90.0, 90.0);
        (view.azimuth_degrees, view.elevation_degrees) != before
    }

    /// Zoom the camera of a 3D chart: the eye distance is divided by
    /// `factor` and clamped to `DISTANCE_RANGE`. Returns whether it
    /// changed. Zooming out shrinks the box; zooming in below
    /// `REFERENCE_DISTANCE` keeps it at its fitted size (a perspective
    /// view foreshortens more), so the box axes stay on the chart.
    pub fn zoom_view(&mut self, factor: f64) -> bool {
        let Some(view) = self.view_3d_mut() else {
            return false;
        };
        if !(factor.is_finite() && factor > 0.0) {
            return false;
        }
        let before = view.distance;
        view.distance =
            (view.distance / factor).clamp(*DISTANCE_RANGE.start(), *DISTANCE_RANGE.end());
        view.distance != before
    }

    /// Validate `view_3d` against the axes it reads; `None` always passes.
    pub fn validate_view_3d(&self) -> Result<(), crate::ConfigError> {
        self.validate_view_3d_rule()
            .map_err(|kind| crate::ConfigError::chart("view_3d", kind))
    }

    /// The rule behind [`Self::validate_view_3d`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_view_3d_rule(&self) -> Result<(), crate::RuleKind> {
        let Some(view) = self.view_3d() else {
            return Ok(());
        };
        view.validate_rule()?;
        for k in 0..3 {
            let axis = box_axis(self, k);
            if axis.categories.is_some() {
                return Err(crate::RuleKind::View3dCategoricalAxis);
            }
            if !matches!(axis.scale, AxisScale::Linear | AxisScale::Logarithmic) {
                return Err(crate::RuleKind::View3dAxisScale);
            }
        }
        if !self.overlays.is_empty() {
            return Err(crate::RuleKind::View3dOverlay);
        }
        if self
            .line_offsets
            .as_ref()
            .is_some_and(|offsets| !offsets.series.is_empty())
        {
            return Err(crate::RuleKind::View3dLineOffsets);
        }
        if !self.draw_style.is_precise() {
            return Err(crate::RuleKind::View3dDrawStyle);
        }
        Ok(())
    }

    /// The height column that bounds `series`' draw, if any: its
    /// `z_column` when it is a scatter, line, point vector or triangle mesh
    /// series drawn on a 3D panel (#132, #211, #210). The panel is the one
    /// that owns the series: this chart, or the subplot that draws it. On a
    /// flat panel the column is kept and unused, so it bounds nothing. The
    /// draw, `step_selection` and the renderer's draw info read the same
    /// answer (#207).
    pub fn drawn_z_column<'a>(&self, series: &'a SeriesConfig) -> Option<&'a str> {
        use crate::layer::LayerRef;
        let panel = match self.layer_of_series(&series.series_id) {
            LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                &self.subplots.get(index)?.config
            }
            _ => self,
        };
        panel.view_3d()?;
        match &series.render_type {
            DataRenderType::Xy(_)
            | DataRenderType::Vector(VectorSeries {
                components: crate::data_config::VectorComponents::Points { .. },
                ..
            })
            | DataRenderType::TriMesh(_)
            | DataRenderType::Molecule(_)
            | DataRenderType::Cartoon(_) => series.z_column.as_deref().filter(|z| !z.is_empty()),
            _ => None,
        }
    }

    /// The rules the series of a chart are held to with a 3D view: a 3D
    /// chart draws heatmaps (as surfaces), contours (on the floor), heatmaps
    /// with contours, and scatter, line and scatter-line series that name a
    /// `z_column` (#132); a surface's colour grid matches its height grid,
    /// its style is in range, its fill is continuous, a floor contour has no
    /// labels, and a 3D line is linear without an area fill. A heatmap's
    /// `surface` style and a series' `z_column` on a flat chart are kept
    /// and unused, so a chart switches between 2D and 3D by its view alone.
    /// Each series is held to the view of the panel that draws it
    /// ([`Config::series_chart`], #522).
    pub(crate) fn validate_view3d_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for item in series {
            // Each series against the panel that draws it (#522): a series a
            // flat subplot owns is not held to a 3D base panel's rules, and
            // one a 3D subplot owns is.
            let view_3d = self.series_chart(&item.series_id).view_3d();
            let (surface, matrix, fill, contour) = match &item.render_type {
                DataRenderType::Xy(crate::data_config::XySeries { stem: Some(_), .. })
                    if view_3d.is_some() =>
                {
                    return Err(crate::RuleKind::View3dStem);
                }
                DataRenderType::Xy(crate::data_config::XySeries { errors: None, .. })
                    if view_3d.is_some() =>
                {
                    if item.z_column.as_deref().is_none_or(str::is_empty) {
                        return Err(crate::RuleKind::View3dPointsWithoutZColumn);
                    }
                    let line = match &item.render_type {
                        DataRenderType::Xy(crate::data_config::XySeries {
                            line: Some(line),
                            errors: None,
                            ..
                        }) => Some(line),
                        _ => None,
                    };
                    if let Some(line) = line {
                        if line.interpolation != LineInterpolation::Linear {
                            return Err(crate::RuleKind::View3dStepLine);
                        }
                        if line.fill.is_some() {
                            return Err(crate::RuleKind::View3dLineFill);
                        }
                    }
                    continue;
                }
                // A 3D vector field (#211): one arrow per row from
                // `(x, y, z_column)` along `(u, v, w)`.
                DataRenderType::Vector(VectorSeries { components, .. }) if view_3d.is_some() => {
                    match components {
                        crate::data_config::VectorComponents::Grid { .. } => {
                            return Err(crate::RuleKind::View3dGridVector);
                        }
                        crate::data_config::VectorComponents::Points { w, .. } => {
                            if item.z_column.as_deref().is_none_or(str::is_empty) {
                                return Err(crate::RuleKind::View3dVectorWithoutZColumn);
                            }
                            if w.as_deref().is_none_or(str::is_empty) {
                                return Err(crate::RuleKind::View3dVectorWithoutW);
                            }
                        }
                    }
                    continue;
                }
                DataRenderType::RgbImage(_) | DataRenderType::ChannelImage(_)
                    if view_3d.is_some() =>
                {
                    return Err(crate::RuleKind::View3dImage);
                }
                DataRenderType::Parallel(_) if view_3d.is_some() => {
                    return Err(crate::RuleKind::View3dParallel);
                }
                // A trisurf (#210): its own rules are
                // `Config::validate_tri_mesh_series`.
                DataRenderType::TriMesh(_) => continue,
                // A molecule (#560): its own rules are
                // `Config::validate_molecule_series`.
                DataRenderType::Molecule(_) => continue,
                // A cartoon (#562): its own rules are
                // `Config::validate_cartoon_series`.
                DataRenderType::Cartoon(_) => continue,
                DataRenderType::Field(crate::data_config::FieldSeries {
                    matrix,
                    fill: Some(fill),
                    contour: None,
                    surface,
                    projection: _,
                }) => (surface, matrix, Some(fill), None),
                DataRenderType::Field(crate::data_config::FieldSeries {
                    matrix,
                    fill: Some(fill),
                    contour: Some(contour),
                    surface,
                    projection: _,
                }) => (surface, matrix, Some(fill), Some(contour)),
                DataRenderType::Field(crate::data_config::FieldSeries {
                    matrix,
                    fill: None,
                    contour: Some(contour),
                    ..
                }) => (&None, matrix, None, Some(contour)),
                _ if view_3d.is_some() => {
                    return Err(crate::RuleKind::View3dSeriesKind);
                }
                _ => continue,
            };
            if let Some(style) = surface {
                validate_surface_style(style, matrix)?;
            }
            if view_3d.is_none() {
                continue;
            }
            if matrix.grid_layout == GridLayout::Hexagonal {
                return Err(crate::RuleKind::View3dHexagonalGrid);
            }
            if fill.is_some_and(|f| f.mode == FillMode::Bands) {
                return Err(crate::RuleKind::View3dBandedSurface);
            }
            if contour.is_some_and(|c| c.labels.is_some()) {
                return Err(crate::RuleKind::View3dContourLabels);
            }
        }
        Ok(())
    }
}

fn finite_in(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}

/// A surface style in range, its colour grid the shape of its height grid.
fn validate_surface_style(style: &SurfaceStyle, matrix: &MatrixRef) -> Result<(), crate::RuleKind> {
    if let Some(color) = &style.color_matrix {
        let same_shape = color.columns.len() == matrix.columns.len()
            && same_orientation(&color.orientation, &matrix.orientation)
            && same_layout(&color.grid_layout, &matrix.grid_layout);
        if !same_shape {
            return Err(crate::RuleKind::SurfaceColorMatrixShape);
        }
        if color.columns.iter().any(|c: &ColumnId| c.is_empty()) {
            return Err(crate::RuleKind::SurfaceColorMatrixColumns);
        }
    }
    validate_surface_look(style)
}

/// A surface style's wireframe, gloss, texture and emphasis in range: the
/// rules a field's and a triangle mesh's surface share.
pub(crate) fn validate_surface_look(style: &SurfaceStyle) -> Result<(), crate::RuleKind> {
    if let Some(wire) = &style.wireframe
        && (!finite_in(wire.width, 0.0, 24.0)
            || ![wire.color.r, wire.color.g, wire.color.b, wire.color.a]
                .into_iter()
                .all(|v| finite_in(v, 0.0, 1.0)))
    {
        return Err(crate::RuleKind::SurfaceWireframeStyle);
    }
    if !finite_in(style.gloss, 0.0, 1.0)
        || !finite_in(style.texture_strength, 0.0, 1.0)
        || !(style.texture_scale.is_finite() && style.texture_scale > 0.0)
        || !finite_in(style.emphasis_brightness, 0.0, 1.0)
    {
        return Err(crate::RuleKind::SurfaceMaterialStyle);
    }
    Ok(())
}

fn same_orientation(a: &MatrixOrientation, b: &MatrixOrientation) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

fn same_layout(a: &GridLayout, b: &GridLayout) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_config::{
        ContourConfig, ContourLabelConfig, DataScatterStyleConfig, FieldFillConfig, Shading,
    };
    use crate::{ScatterShape, layout::Element, layout::NudgeResult};

    fn chart() -> Config {
        let mut config = crate::defaults::config();
        config.set_view_3d(Some(crate::defaults::view3d()));
        config
    }

    fn matrix(n: usize) -> MatrixRef {
        MatrixRef {
            columns: (0..n).map(|i| format!("z{i}")).collect(),
            orientation: MatrixOrientation::ColumnsAreX,
            grid_layout: GridLayout::Centers,
        }
    }

    fn heatmap(surface: Option<SurfaceStyle>) -> SeriesConfig {
        SeriesConfig {
            series_id: "s".into(),
            source_id: None,
            label: None,
            x_column: "x".into(),
            y_column: "y".into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type: DataRenderType::Field(crate::data_config::FieldSeries {
                matrix: matrix(3),
                fill: Some(FieldFillConfig {
                    mode: FillMode::Continuous,
                    shading: Shading::Interpolated,
                    opacity: 1.0,
                    cell_border: None,
                    cell_gaps: None,
                    outlined_cells: None,
                }),
                contour: None,
                surface,
                projection: crate::data_config::FieldProjection::Grid,
            }),
        }
    }

    #[test]
    fn the_box_fits_the_data_area_and_the_nearest_corner_is_nearest() {
        for projection in [Projection3d::Orthographic, Projection3d::Perspective] {
            let mut config = chart();
            config.view_3d_mut().unwrap().projection = projection;
            let area = config.data_area().unwrap().0;
            let view = config.view_3d().cloned().unwrap();
            let d = view.eye_direction();
            let h = view.half_extents();
            let mut nearest = (f64::MIN, 0.0);
            let mut farthest = (f64::MAX, 0.0);
            for t in View3d::corners() {
                let p = config.project_3d(t).unwrap();
                assert!(
                    p[0] >= f64::from(area.x) - 0.5
                        && p[0] <= f64::from(area.x + area.width) + 0.5
                        && p[1] >= f64::from(area.y) - 0.5
                        && p[1] <= f64::from(area.y + area.height) + 0.5,
                    "{projection:?}: {t:?} at {p:?} outside {area:?}"
                );
                assert!(
                    (0.0..=1.0).contains(&p[2]),
                    "{projection:?}: depth {}",
                    p[2]
                );
                let toward: f64 = (0..3).map(|i| d[i] * (2.0 * t[i] - 1.0) * h[i]).sum();
                if toward > nearest.0 {
                    nearest = (toward, p[2]);
                }
                if toward < farthest.0 {
                    farthest = (toward, p[2]);
                }
            }
            assert!(
                nearest.1 < farthest.1,
                "{projection:?}: depth grows away from the eye"
            );
        }
    }

    #[test]
    fn the_matrix_columns_match_the_projection() {
        let config = chart();
        let m = config.view_matrix().unwrap();
        let c = m.columns_f32();
        let t = [0.25, 0.5, 0.75];
        let v = [t[0], t[1], t[2], 1.0];
        let mut out = [0.0f64; 4];
        for (i, o) in out.iter_mut().enumerate() {
            *o = (0..4).map(|j| f64::from(c[j][i]) * v[j]).sum();
        }
        let p = m.project(t).unwrap();
        assert!((out[0] / out[3] - p[0]).abs() < 1e-3 && (out[1] / out[3] - p[1]).abs() < 1e-3);
    }

    #[test]
    fn zoom_and_orbit_move_the_camera_and_clamp() {
        let mut config = chart();
        let before = config.project_3d([1.0, 1.0, 1.0]).unwrap();
        let centre = config.project_3d([0.5, 0.5, 0.5]).unwrap();
        let reach = |p: [f64; 3]| (p[0] - centre[0]).hypot(p[1] - centre[1]);
        // Zooming out shrinks the box.
        let mut out = config.clone();
        assert!(out.zoom_view(0.5));
        let shrunk = out.project_3d([1.0, 1.0, 1.0]).unwrap();
        assert!(reach(shrunk) < reach(before) * 0.75, "zooming out shrinks");
        // Zooming in below the reference distance keeps the fitted size,
        // so the box axes stay on the chart.
        assert!(config.zoom_view(2.0));
        let after = config.project_3d([1.0, 1.0, 1.0]).unwrap();
        assert!(
            (reach(after) - reach(before)).abs() < 1e-6,
            "zooming in keeps the fit: {} vs {}",
            reach(after),
            reach(before)
        );
        assert!(config.zoom_view(1000.0));
        assert_eq!(config.view_3d().unwrap().distance, 1.2);
        assert!(!config.zoom_view(1000.0), "clamped: nothing changes");
        assert!(!config.zoom_view(0.0));

        let measure = crate::select::tests::FixedMeasure;
        let mut orbit = chart();
        assert_eq!(
            orbit.nudge(Element::DataArea, &measure, 10.0, 0.0),
            NudgeResult::Moved
        );
        let view = orbit.view_3d().unwrap();
        assert_eq!(view.azimuth_degrees, -65.0);
        assert!(orbit.orbit_view(0.0, 1000.0));
        assert_eq!(orbit.view_3d().unwrap().elevation_degrees, 90.0);
        assert!(!orbit.orbit_view(0.0, 10.0), "clamped at the pole");
        // The view stays well defined at the pole.
        assert!(orbit.project_3d([1.0, 0.0, 0.0]).is_some());
        // A flat chart's data area still moves.
        let mut flat = crate::defaults::config();
        assert!(!flat.orbit_view(1.0, 1.0));
        assert!(!flat.zoom_view(2.0));
    }

    #[test]
    fn validation_names_each_rejection() {
        assert_eq!(chart().validate_view_3d_rule(), Ok(()));
        let reject = |edit: &dyn Fn(&mut Config)| {
            let mut config = chart();
            edit(&mut config);
            config.validate_view_3d_rule().unwrap_err()
        };
        assert!(matches!(
            reject(&|c| c.view_3d_mut().unwrap().elevation_degrees = 91.0),
            crate::RuleKind::View3dElevationOutOfRange
        ));
        assert!(matches!(
            reject(&|c| c.view_3d_mut().unwrap().azimuth_degrees = f64::NAN),
            crate::RuleKind::View3dAzimuthNotFinite
        ));
        assert!(matches!(
            reject(&|c| c.view_3d_mut().unwrap().distance = 1.0),
            crate::RuleKind::View3dDistanceOutOfRange
        ));
        assert!(matches!(
            reject(&|c| c.view_3d_mut().unwrap().box_aspect = Some([1.0, 0.0, 1.0])),
            crate::RuleKind::View3dBoxAspectOutOfRange
        ));
        assert!(
            reject(&|c| c.overlays.push(crate::defaults::overlay_layer()))
                .to_string()
                .contains("overlay")
        );
        assert!(
            reject(&|c| c.draw_style =
                crate::config::DrawStyle::Sketch(crate::defaults::sketch_options()))
            .to_string()
            .contains("Precise")
        );
        assert!(
            reject(&|c| c.bottom_x.categories =
                Some(vec![crate::config::Category::new("a", "A")].into()))
            .to_string()
            .contains("categorical")
        );
        let mut log = chart();
        log.right_y.scale = AxisScale::Logarithmic;
        log.right_y.min = 1.0;
        assert_eq!(
            log.validate_view_3d_rule(),
            Ok(()),
            "a logarithmic axis is drawn"
        );
    }

    /// A series' height column is visited with its other columns, and it
    /// bounds the draw only on the 3D panel that owns the series: this
    /// chart or the subplot that draws it (#207).
    #[test]
    fn a_height_column_is_visited_and_bounds_only_a_3d_panel() {
        let point = |id: &str, z: Option<&str>| SeriesConfig {
            series_id: id.into(),
            z_column: z.map(Into::into),
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: None,
                line: Some(crate::defaults::data_line_style_config()),
                errors: None,
                stem: None,
            }),
            ..heatmap(None)
        };
        let mut visited = Vec::new();
        point("p", Some("z")).visit_columns(&mut |id| visited.push(id.to_string()));
        assert!(visited.iter().any(|id| id == "z"), "{visited:?}");
        let mut visited = Vec::new();
        point("p", None).visit_columns(&mut |id| visited.push(id.to_string()));
        assert!(!visited.iter().any(|id| id == "z"), "{visited:?}");

        let three_d = chart();
        let mut flat = chart();
        flat.set_view_3d(None);
        assert_eq!(three_d.drawn_z_column(&point("p", Some("z"))), Some("z"));
        assert_eq!(flat.drawn_z_column(&point("p", Some("z"))), None);
        assert_eq!(three_d.drawn_z_column(&point("p", None)), None);
        assert_eq!(three_d.drawn_z_column(&point("p", Some(""))), None);
        // A heatmap's surface reads its matrix, never `z_column`.
        let mut field = heatmap(None);
        field.z_column = Some("z".into());
        assert_eq!(three_d.drawn_z_column(&field), None);

        // A flat parent with a 3D subplot: the subplot's series is bounded,
        // the parent's is not.
        let mut document = flat.clone();
        document.subplots = vec![crate::layer::Subplot {
            config: three_d.clone(),
            series: vec!["inner".into()],
            ..crate::defaults::subplot()
        }];
        assert_eq!(
            document.drawn_z_column(&point("inner", Some("z"))),
            Some("z")
        );
        assert_eq!(document.drawn_z_column(&point("outer", Some("z"))), None);
    }

    /// #522: each series is held to the view of the panel that draws it. A
    /// stem in a flat subplot is accepted next to a 3D base panel, and a stem
    /// in a 3D subplot is refused next to a flat base, through both the 3D
    /// rule and `validate_series`.
    #[test]
    fn a_series_is_validated_against_the_panel_that_draws_it() {
        let stem = SeriesConfig {
            series_id: "volume".into(),
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(DataScatterStyleConfig {
                    outline_color: None,
                    outline_width: None,
                    ground: None,
                    point_color: Color::BLACK,
                    point_shape: ScatterShape::CircleFilled,
                    point_size: 3.0,
                    point_style_table: None,
                    point_style_index_column: None,
                    point_style_overrides: None,
                    point_color_map: None,
                    point_size_map: None,
                }),
                line: None,
                errors: None,
                stem: Some(crate::data_config::Stem {
                    baseline: 0.0,
                    direction: crate::CategoryBarDirection::Vertical,
                    color: Color::BLACK,
                    width: 1.0,
                    line_style: crate::line::LineStylePreset::Solid,
                }),
            }),
            ..heatmap(None)
        };
        let mut flat = crate::defaults::config();
        flat.set_view_3d(None);
        let three_d = chart();
        let compose = |base: &Config, subplot: &Config| {
            let mut document = base.clone();
            document.subplots = vec![crate::layer::Subplot {
                config: subplot.clone(),
                series: vec![stem.series_id.clone()],
                ..crate::defaults::subplot()
            }];
            document
        };

        let flat_subplot = compose(&three_d, &flat);
        assert_eq!(
            flat_subplot.layer_of_series("volume"),
            crate::LayerRef::Subplot(0)
        );
        assert_eq!(
            flat_subplot.validate_view3d_series(std::slice::from_ref(&stem)),
            Ok(())
        );
        assert_eq!(
            flat_subplot.validate_series(std::slice::from_ref(&stem)),
            Ok(())
        );

        let three_d_subplot = compose(&flat, &three_d);
        assert_eq!(
            three_d_subplot.validate_view3d_series(std::slice::from_ref(&stem)),
            Err(crate::RuleKind::View3dStem)
        );
        assert_eq!(
            three_d_subplot
                .validate_series(std::slice::from_ref(&stem))
                .map_err(|error| error.kind),
            Err(crate::RuleKind::View3dStem)
        );
        // A stem the 3D base draws itself is still refused.
        assert_eq!(
            three_d.validate_view3d_series(std::slice::from_ref(&stem)),
            Err(crate::RuleKind::View3dStem)
        );
    }

    fn vector_style() -> crate::data_config::VectorStyle {
        crate::data_config::VectorStyle {
            color: Color::BLACK,
            width_px: 1.5,
            scale: crate::defaults::vector_scale(),
            pivot: crate::data_config::VectorPivot::Tail,
            head_length_px: 8.0,
            head_width_px: 6.0,
            min_length_px: 0.0,
            color_map: None,
            auto_scale: false,
        }
    }

    fn vector_3d(z: Option<&str>, w: Option<&str>) -> SeriesConfig {
        SeriesConfig {
            z_column: z.map(Into::into),
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            render_type: DataRenderType::Vector(VectorSeries {
                components: crate::data_config::VectorComponents::Points {
                    u: "u".into(),
                    v: "v".into(),
                    w: w.map(Into::into),
                },
                style: vector_style(),
            }),
            ..heatmap(None)
        }
    }

    /// A 3D vector field (#211): a point vector names its anchor height and
    /// its z component; a grid vector stays flat; on a flat chart both
    /// columns are kept and unused.
    #[test]
    fn a_3d_vector_names_its_height_and_its_z_component() {
        let config = chart();
        assert_eq!(
            config.validate_view3d_series(&[vector_3d(Some("z"), Some("w"))]),
            Ok(())
        );
        assert_eq!(
            config.validate_view3d_series(&[vector_3d(None, Some("w"))]),
            Err(crate::RuleKind::View3dVectorWithoutZColumn)
        );
        assert_eq!(
            config.validate_view3d_series(&[vector_3d(Some("z"), None)]),
            Err(crate::RuleKind::View3dVectorWithoutW)
        );
        assert_eq!(
            config.validate_view3d_series(&[vector_3d(Some("z"), Some(""))]),
            Err(crate::RuleKind::View3dVectorWithoutW)
        );
        let grid = SeriesConfig {
            render_type: DataRenderType::Vector(VectorSeries {
                components: crate::data_config::VectorComponents::Grid {
                    u: matrix(2),
                    v: matrix(2),
                },
                style: vector_style(),
            }),
            ..heatmap(None)
        };
        assert_eq!(
            config.validate_view3d_series(&[grid]),
            Err(crate::RuleKind::View3dGridVector)
        );
        let flat = crate::defaults::config();
        assert_eq!(
            flat.validate_view3d_series(&[vector_3d(None, None)]),
            Ok(())
        );
        assert_eq!(
            flat.validate_view3d_series(&[vector_3d(Some("z"), Some("w"))]),
            Ok(())
        );
        // The drawn height is the 3D chart's only.
        let arrows = vector_3d(Some("z"), Some("w"));
        assert_eq!(config.drawn_z_column(&arrows), Some("z"));
        assert_eq!(flat.drawn_z_column(&arrows), None);
    }

    /// The step count of a 3D vector is the shortest of its columns, `w`
    /// and the height included; a flat chart ignores both.
    #[test]
    fn a_3d_vector_steps_over_its_shortest_column() {
        let arrows = vector_3d(Some("z"), Some("w"));
        let len = |id: &str| {
            Some(match id {
                "w" => 4usize,
                "z" => 6,
                _ => 10,
            })
        };
        for (config, last) in [(chart(), 3usize), (crate::defaults::config(), 9)] {
            let mut config = config;
            config.picked_data = Some(crate::config::DataSelectionsConfig {
                refs: vec![crate::config::PickedDataRef::Point {
                    source_id: None,
                    series_id: "s".into(),
                    point_index: 0,
                }],
                ..crate::defaults::data_selections_config()
            });
            assert_eq!(
                config.step_selection(std::slice::from_ref(&arrows), 100, 0, len),
                Ok(true)
            );
            assert!(matches!(
                config.picked_data.as_ref().unwrap().refs[0],
                crate::config::PickedDataRef::Point { point_index, .. } if point_index == last
            ));
        }
    }

    #[test]
    fn series_rules_are_checked() {
        let config = chart();
        assert_eq!(config.validate_view3d_series(&[heatmap(None)]), Ok(()));
        let err = |s: SeriesConfig| config.validate_view3d_series(&[s]).unwrap_err();
        let scatter = SeriesConfig {
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(DataScatterStyleConfig {
                    outline_color: None,
                    outline_width: None,
                    ground: None,
                    point_color: Color::BLACK,
                    point_shape: ScatterShape::CircleFilled,
                    point_size: 3.0,
                    point_style_table: None,
                    point_style_index_column: None,
                    point_style_overrides: None,
                    point_color_map: None,
                    point_size_map: None,
                }),
                line: None,
                errors: None,
                stem: None,
            }),
            ..heatmap(None)
        };
        assert!(err(scatter.clone()).to_string().contains("z_column"));
        // With a height column the scatter draws in 3D (#132); a line too,
        // when linear and without a fill; an error bar series never.
        let mut scatter_3d = scatter.clone();
        scatter_3d.z_column = Some("z".into());
        assert_eq!(config.validate_view3d_series(&[scatter_3d.clone()]), Ok(()));
        let line = |line: crate::data_config::DataLineStyleConfig| SeriesConfig {
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: None,
                line: Some(line),
                errors: None,
                stem: None,
            }),
            ..scatter_3d.clone()
        };
        let plain = crate::defaults::data_line_style_config();
        assert_eq!(
            config.validate_view3d_series(&[line(plain.clone())]),
            Ok(())
        );
        let stepped = crate::data_config::DataLineStyleConfig {
            interpolation: LineInterpolation::StepPost,
            ..plain.clone()
        };
        assert!(err(line(stepped)).to_string().contains("linear"));
        let filled = crate::data_config::DataLineStyleConfig {
            fill: Some(crate::data_config::LineFill::ToBaseline(0.0)),
            ..plain
        };
        assert!(err(line(filled)).to_string().contains("area fill"));
        let bars = SeriesConfig {
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(match &scatter.render_type {
                    DataRenderType::Xy(crate::data_config::XySeries {
                        scatter: Some(scatter),
                        line: None,
                        errors: None,
                        ..
                    }) => scatter.clone(),
                    _ => unreachable!(),
                }),
                line: None,
                errors: Some(crate::data_config::ErrorBars {
                    x: None,
                    y: Some(crate::data_config::ErrorRef::Symmetric { column: "e".into() }),
                    style: crate::data_config::DataErrorBarStyleConfig {
                        error_bar_color: Color::BLACK,
                        error_bar_width: 1.0,
                        error_bar_cap_size: 3.0,
                        cap_width: 1.0,
                        error_bar_style_table: None,
                        error_bar_style_index_column: None,
                        error_bar_style_overrides: None,
                    },
                }),
                stem: None,
            }),
            ..scatter_3d.clone()
        };
        assert!(matches!(err(bars), crate::RuleKind::View3dSeriesKind));
        // A flat chart draws the scatter and keeps a heatmap's surface style
        // and a series' z column.
        let flat = crate::defaults::config();
        assert_eq!(
            flat.validate_view3d_series(&[
                scatter,
                scatter_3d,
                heatmap(Some(crate::defaults::surface_style()))
            ]),
            Ok(())
        );
        let mut banded = heatmap(None);
        if let DataRenderType::Field(crate::data_config::FieldSeries {
            matrix: _,
            fill: Some(fill),
            contour: None,
            surface: _,
            projection: _,
        }) = &mut banded.render_type
        {
            fill.mode = FillMode::Bands;
        }
        assert!(matches!(err(banded), crate::RuleKind::View3dBandedSurface));
        let wrong = SurfaceStyle {
            color_matrix: Some(matrix(2)),
            ..crate::defaults::surface_style()
        };
        assert!(
            err(heatmap(Some(wrong)))
                .to_string()
                .contains("color_matrix")
        );
        let bright = SurfaceStyle {
            gloss: 2.0,
            ..crate::defaults::surface_style()
        };
        assert!(matches!(
            err(heatmap(Some(bright))),
            crate::RuleKind::SurfaceMaterialStyle
        ));
        let contour = ContourConfig {
            levels: vec![1.0],
            line: crate::data_config::DataLineStyleConfig {
                line_style: crate::line::LineStylePreset::Solid,
                line_color: Color::BLACK,
                line_width: 1.0,
                fill: None,
                fill_color: None,
                fill_pattern: None,
                interpolation: crate::data_config::LineInterpolation::Linear,
            },
            per_level_color: None,
            labels: Some(ContourLabelConfig {
                visible: true,
                font_size: 11.0,
                color: Color::BLACK,
                format: crate::format::LabelFormat::Decimal,
                significant_digits: 3,
                spacing_px: 120.0,
                anchors: Vec::new(),
                bg_color: None,
                bg_padding_px: 0.0,
            }),
        };
        let labelled = SeriesConfig {
            render_type: DataRenderType::Field(crate::data_config::FieldSeries {
                matrix: matrix(3),
                fill: None,
                contour: Some(contour),
                surface: None,
                projection: crate::data_config::FieldProjection::Grid,
            }),
            ..heatmap(None)
        };
        assert!(err(labelled).to_string().contains("no labels"));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serialization_round_trips_and_omits_unset_keys() {
        let config = chart();
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"view_3d\":{"), "{json}");
        assert!(!json.contains("box_aspect"), "{json}");
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.view_3d(), config.view_3d());
        let flat = crate::defaults::config();
        assert!(!serde_json::to_string(&flat).unwrap().contains("view_3d"));
        let plain = heatmap(None);
        let json = serde_json::to_string(&plain).unwrap();
        assert!(
            !json.contains("surface"),
            "an older heatmap stays as it was: {json}"
        );
        let styled = heatmap(Some(SurfaceStyle {
            wireframe: Some(SurfaceWireframe {
                color: Color::BLACK,
                width: 1.0,
            }),
            ..crate::defaults::surface_style()
        }));
        let json = serde_json::to_string(&styled).unwrap();
        assert!(
            json.contains("\"wireframe\"") && !json.contains("color_matrix"),
            "{json}"
        );
        let back: SeriesConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, styled);
        let partial: View3d = serde_json::from_str("{\"elevation_degrees\": 10.0}").unwrap();
        assert_eq!(partial.azimuth_degrees, -60.0);
    }

    /// The lighting of a 3D panel (#564): off by default and omitted from
    /// JSON; each effect round trips, takes its defaults for omitted keys,
    /// and is held to its range.
    #[cfg(feature = "serde")]
    #[test]
    fn lighting_round_trips_defaults_and_ranges() {
        let json = serde_json::to_string(&View3d::new()).unwrap();
        for key in ["depth_cue", "outline", "ambient_occlusion"] {
            assert!(!json.contains(key), "{json}");
        }
        let lit = View3d::new()
            .with_depth_cue(Some(
                DepthCue::new()
                    .with_start(0.1)
                    .with_strength(0.4)
                    .with_color(Some(Color::rgb(0.9, 0.9, 1.0))),
            ))
            .with_outline(Some(Outline3d::new().with_width(1.5)))
            .with_ambient_occlusion(Some(AmbientOcclusion::new().with_radius(20.0)));
        let json = serde_json::to_string(&lit).unwrap();
        let back: View3d = serde_json::from_str(&json).unwrap();
        assert_eq!(back, lit);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        let partial: View3d = serde_json::from_str(
            "{\"depth_cue\": {}, \"outline\": {\"width\": 2.0}, \"ambient_occlusion\": {}}",
        )
        .unwrap();
        assert_eq!(partial.depth_cue, Some(DepthCue::new()));
        assert_eq!(partial.outline, Some(Outline3d::new().with_width(2.0)));
        assert_eq!(partial.ambient_occlusion, Some(AmbientOcclusion::new()));
        assert!(
            !serde_json::to_string(&DepthCue::new())
                .unwrap()
                .contains("color")
        );
        assert_eq!(lit.validate_rule(), Ok(()));
        for (view, rule) in [
            (
                View3d::new().with_depth_cue(Some(DepthCue::new().with_start(-0.1))),
                crate::RuleKind::View3dDepthCueOutOfRange,
            ),
            (
                View3d::new().with_depth_cue(Some(DepthCue::new().with_strength(f32::INFINITY))),
                crate::RuleKind::View3dDepthCueOutOfRange,
            ),
            (
                View3d::new().with_outline(Some(Outline3d::new().with_width(0.2))),
                crate::RuleKind::View3dOutlineWidthOutOfRange,
            ),
            (
                View3d::new()
                    .with_ambient_occlusion(Some(AmbientOcclusion::new().with_radius(65.0))),
                crate::RuleKind::View3dAmbientOcclusionOutOfRange,
            ),
            (
                View3d::new()
                    .with_ambient_occlusion(Some(AmbientOcclusion::new().with_strength(1.1))),
                crate::RuleKind::View3dAmbientOcclusionOutOfRange,
            ),
        ] {
            assert_eq!(view.validate_rule(), Err(rule), "{view:?}");
        }
    }
}

/// Without the `three_d` feature a 3D chart is refused by name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "three_d")))]
#[test]
fn a_3d_chart_is_refused_without_the_feature() {
    let mut config = crate::defaults::config();
    config.set_view_3d(Some(View3d::new()));
    let error = config.validate_chart().unwrap_err();
    assert_eq!(error.field, "view_3d");
    assert_eq!(
        error.kind,
        crate::RuleKind::FeatureDisabled {
            feature: "three_d".into()
        }
    );
}
