//! The radial chart: pie, donut and the detail ring of a split.
//!
//! This is the DataLess chart class (see the crate's "Chart classes"): the
//! chart is defined by its SSOT alone, with no `ColumnSource`, no column pool
//! and no streaming. A slice is a configured entity, and its value is one of
//! its attributes like its name, colour and explode. The renderer consumes a
//! complete validated snapshot.
use crate::format::PlainNumberFormat;
use crate::{Color, Material};

pub const MAX_RADIAL_SLICES: usize = 64;
/// The rings of a sunburst ([`RadialSlice::children`], #140): a tree deeper
/// than this is rejected. Approved on #140 as the DataLess chart's limit.
pub const MAX_SUNBURST_DEPTH: usize = 8;
/// The lines of a slice's drawn label text.
const MAX_LABEL_LINES: usize = 2;
/// The characters of one line of a slice's drawn label text: room for the
/// longest line [`RadialChart::format_labels`] writes (a 309-digit value with
/// six decimals, a 24-character suffix and a percentage).
const MAX_LABEL_LINE_CHARS: usize = 400;

/// One category. Construct with [`RadialSlice::new`]; optional fields inherit
/// chart settings. Zero-valued slices keep their index but have no visible surface.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RadialSlice {
    pub label: String,
    pub value: f64,
    pub color: Color,
    /// Offset along the slice bisector, as a fraction of the outer radius.
    pub explode: f32,
    /// None inherits the chart style. Some replaces the entire style, including
    /// camera tilt and depth; later chart-style edits do not propagate here.
    #[cfg_attr(feature = "serde", serde(default))]
    pub style: Option<RadialStyle>,
    /// None inherits placement; Some(RadialLabels::None) hides this label.
    #[cfg_attr(feature = "serde", serde(default))]
    pub labels: Option<RadialLabels>,
    /// None inherits the chart's label content format.
    #[cfg_attr(feature = "serde", serde(default))]
    pub label_format: Option<RadialLabelFormat>,
    /// Explicit color overrides automatic inside-label contrast selection.
    #[cfg_attr(feature = "serde", serde(default))]
    pub label_color: Option<Color>,
    /// The drawn label text: at most two lines joined by `'\n'`. The
    /// renderer draws this string and never formats a value.
    /// [`RadialChart::format_labels`] writes it from the label format, the
    /// decimals, the suffix and the circle's total when the host edits the
    /// slices; a host may also set its own text. A document without it is
    /// filled by [`RadialChart::normalize_labels`]. A shown label of a
    /// slice with a value needs it: `None` there is rejected when a frame
    /// is prepared.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub text: Option<String>,
    /// Whether [`Self::text`] is the automatic label (#313): `true` when
    /// [`RadialChart::normalize_labels`], [`RadialChart::format_labels`] or
    /// [`RadialChart::regenerate_labels`] wrote it, `false` for a text the
    /// host wrote. [`RadialChart::regenerate_labels`] rewrites a generated
    /// text after a value, name, format, decimals or suffix change and keeps
    /// a host's text. A host that writes its own text clears it
    /// ([`Self::set_text`] does both). Omitted on the wire while `false`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub text_generated: bool,
    /// The slice's children (#140): a chart whose slices have children is a
    /// sunburst, the tree's rings drawn outward from the centre, each child
    /// the sector of the next ring over its share of its parent's angular
    /// span, in order. The children's values are in the parent's units and
    /// sum to at most the parent's value; the remainder of the span stays
    /// empty on the child ring. Empty for a plain slice (omitted on the wire).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub children: Vec<RadialSlice>,
    /// Whether the slice is drawn (#832). A hidden slice keeps its value
    /// and so its angle, and the other slices keep theirs: its place stays
    /// empty. It draws no surface, label or leader line, is not picked,
    /// and [`RadialChart::step_selection`] passes over it. On a sunburst
    /// it hides its own sector only; its children draw as before. `true`
    /// by default and omitted on the wire while `true`.
    #[cfg_attr(
        feature = "serde",
        serde(default = "visible_default", skip_serializing_if = "is_visible")
    )]
    pub visible: bool,
}

#[cfg(feature = "serde")]
fn visible_default() -> bool {
    true
}

#[cfg(feature = "serde")]
fn is_visible(visible: &bool) -> bool {
    *visible
}

impl RadialSlice {
    /// Sets [`Self::label`], for chained construction.
    pub fn with_label(mut self, label: String) -> Self {
        self.label = label;
        self
    }

    /// Sets [`Self::value`], for chained construction.
    pub fn with_value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::explode`], for chained construction.
    pub fn with_explode(mut self, explode: f32) -> Self {
        self.explode = explode;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: Option<RadialStyle>) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: Option<RadialLabels>) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::label_format`], for chained construction.
    pub fn with_label_format(mut self, label_format: Option<RadialLabelFormat>) -> Self {
        self.label_format = label_format;
        self
    }

    /// Sets [`Self::label_color`], for chained construction.
    pub fn with_label_color(mut self, label_color: Option<Color>) -> Self {
        self.label_color = label_color;
        self
    }

    /// Sets [`Self::text`], for chained construction.
    pub fn with_text(mut self, text: Option<String>) -> Self {
        self.text = text;
        self
    }

    /// Sets [`Self::text_generated`], for chained construction.
    pub fn with_text_generated(mut self, text_generated: bool) -> Self {
        self.text_generated = text_generated;
        self
    }

    /// Sets [`Self::children`], for chained construction.
    pub fn with_children(mut self, children: Vec<RadialSlice>) -> Self {
        self.children = children;
        self
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

impl RadialSlice {
    pub fn new(label: impl Into<String>, value: f64, color: Color) -> Self {
        Self {
            label: label.into(),
            value,
            color,
            explode: 0.0,
            style: None,
            labels: None,
            label_format: None,
            label_color: None,
            text: None,
            text_generated: false,
            children: Vec::new(),
            visible: true,
        }
    }
    /// Set the slice's drawn text as the host's own (#313): `Some` is kept
    /// by [`RadialChart::regenerate_labels`] and [`RadialChart::normalize_labels`]
    /// (only [`RadialChart::format_labels`] replaces it); `None` leaves the
    /// slice without text, so the next of those calls writes its automatic
    /// label.
    pub fn set_text(&mut self, text: Option<String>) {
        self.text = text;
        self.text_generated = false;
    }

    /// Whether the slice draws a sector (#832): it is visible and has a
    /// value. Only such a slice is drawn, picked, labelled or stepped to.
    pub(crate) fn is_drawn(&self) -> bool {
        self.visible && self.value != 0.0
    }
}

/// The depth of a slice tree: 0 for no slices, 1 for slices without children.
fn tree_depth(slices: &[RadialSlice]) -> usize {
    slices
        .iter()
        .map(|s| 1 + tree_depth(&s.children))
        .max()
        .unwrap_or(0)
}

/// Visits the nodes of ring `ring` of a slice tree in document order (the
/// children of each node of the ring above, parent by parent), until `f`
/// answers `false`. Returns whether the walk ran to the end.
fn walk_ring<'a>(
    slices: &'a [RadialSlice],
    ring: usize,
    f: &mut dyn FnMut(&'a RadialSlice) -> bool,
) -> bool {
    if ring == 0 {
        return slices.iter().all(|s| f(s));
    }
    slices.iter().all(|s| walk_ring(&s.children, ring - 1, f))
}

/// [`walk_ring`], mutably.
fn walk_ring_mut<'a>(
    slices: &'a mut [RadialSlice],
    ring: usize,
    f: &mut dyn FnMut(&'a mut RadialSlice) -> bool,
) -> bool {
    if ring == 0 {
        return slices.iter_mut().all(|s| f(s));
    }
    slices
        .iter_mut()
        .all(|s| walk_ring_mut(&mut s.children, ring - 1, f))
}

/// The span of the `left`-th node of ring `ring` under `slices`, whose
/// parent spans `(a, b)` of the turn with value `parent`: each node's share
/// of its parent's value, laid in order from `a`. Counts `left` down past
/// the ring's earlier nodes.
fn span_walk(
    slices: &[RadialSlice],
    ring: usize,
    (a, b): (f64, f64),
    parent: f64,
    left: &mut usize,
) -> Option<(f64, f64)> {
    let mut before = 0.0;
    for s in slices {
        let share = |v: f64| {
            if parent > 0.0 {
                a + (b - a) * v / parent
            } else {
                a
            }
        };
        let span = (share(before), share(before + s.value));
        before += s.value;
        if ring == 0 {
            if *left == 0 {
                return Some(span);
            }
            *left -= 1;
        } else if let Some(found) = span_walk(&s.children, ring - 1, span, s.value, left) {
            return Some(found);
        }
    }
    None
}

/// Which drawn texts [`RadialChart::write_labels`] writes.
#[derive(Clone, Copy)]
enum Rewrite {
    /// Every text ([`RadialChart::format_labels`]).
    All,
    /// Missing and generated texts ([`RadialChart::regenerate_labels`]).
    Generated,
    /// Missing texts only ([`RadialChart::normalize_labels`]).
    Missing,
}

/// Visits every node of a slice tree, parents before their children, until
/// `f` answers `false`. Returns whether the walk ran to the end.
fn walk_tree<'a>(slices: &'a [RadialSlice], f: &mut dyn FnMut(&'a RadialSlice) -> bool) -> bool {
    slices.iter().all(|s| f(s) && walk_tree(&s.children, f))
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RadialKind {
    Pie,
    Donut { inner_radius: f32 },
}
impl RadialKind {
    pub fn inner_radius(self) -> f32 {
        match self {
            Self::Pie => 0.0,
            Self::Donut { inner_radius } => inner_radius,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RadialLabels {
    None,
    Inside,
    Outside,
}

impl RadialLabels {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::None, Self::Inside, Self::Outside];
}

/// [`RadialLabels::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn radial_labels_all_lists_every_variant() {
    const ARMS: usize = 3;
    let position = |value: &RadialLabels| match value {
        RadialLabels::None => 0,
        RadialLabels::Inside => 1,
        RadialLabels::Outside => 2,
    };
    let positions: Vec<usize> = RadialLabels::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

/// Label content is independent of placement and can be overridden per slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RadialLabelFormat {
    Name,
    Value,
    Percent,
    NamePercent,
    NameValue,
    ValuePercent,
    NameValuePercent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RadialOutline {
    pub rim: bool,
    pub separators: bool,
    pub emphasis: bool,
    /// Logical pixels, independent of DPR/export scale.
    pub width: f32,
    pub color: Color,
}

impl RadialOutline {
    /// The documented default, built without the `helpers` feature: the
    /// value `RadialOutline::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::radial_outline()
    }

    /// Sets [`Self::rim`], for chained construction.
    pub fn with_rim(mut self, rim: bool) -> Self {
        self.rim = rim;
        self
    }

    /// Sets [`Self::separators`], for chained construction.
    pub fn with_separators(mut self, separators: bool) -> Self {
        self.separators = separators;
        self
    }

    /// Sets [`Self::emphasis`], for chained construction.
    pub fn with_emphasis(mut self, emphasis: bool) -> Self {
        self.emphasis = emphasis;
        self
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

/// Index in the original array (including zero-valued slices). group 1 is
/// detail. On a sunburst ([`RadialSlice::children`]) `group` is the ring
/// (0 the centre) and `index` the node's position among that ring's nodes
/// in document order, zero-valued nodes included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RadialTarget {
    pub group: usize,
    pub index: usize,
}
impl RadialTarget {
    pub fn main(index: usize) -> Self {
        Self { group: 0, index }
    }
    pub fn detail(index: usize) -> Self {
        Self { group: 1, index }
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RadialInteraction {
    /// Current animation target; the host advances it with [`Self::animate_hover`].
    pub hovered: Option<RadialTarget>,
    /// Persistent selection, independent of the pointer. None clears selection.
    pub selected: Option<RadialTarget>,
    /// Linear progress in 0..1. Rendering applies smoothstep via [`Self::amount`].
    pub hover_progress: f32,
}

impl RadialInteraction {
    /// The documented default, built without the `helpers` feature: the
    /// value `RadialInteraction::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::radial_interaction()
    }

    /// Sets [`Self::hovered`], for chained construction.
    pub fn with_hovered(mut self, hovered: Option<RadialTarget>) -> Self {
        self.hovered = hovered;
        self
    }

    /// Sets [`Self::selected`], for chained construction.
    pub fn with_selected(mut self, selected: Option<RadialTarget>) -> Self {
        self.selected = selected;
        self
    }

    /// Sets [`Self::hover_progress`], for chained construction.
    pub fn with_hover_progress(mut self, hover_progress: f32) -> Self {
        self.hover_progress = hover_progress;
        self
    }
}

impl RadialInteraction {
    /// Host supplies elapsed seconds; no wall clock, browser, or permanent animation loop.
    /// Exit completes before a different slice enters. Returns whether state changed.
    /// A zero duration switches immediately. Negative/nonfinite time inputs are ignored.
    /// The host must keep requesting frames until the transition settles.
    pub fn animate_hover(&mut self, target: Option<RadialTarget>, dt: f32, duration: f32) -> bool {
        if !dt.is_finite() || dt < 0.0 || !duration.is_finite() || duration < 0.0 {
            return false;
        }
        let old = self.clone();
        if duration == 0.0 {
            self.hovered = target;
            self.hover_progress = if target.is_some() { 1.0 } else { 0.0 };
        } else {
            let mut step = dt / duration;
            if self.hovered != target {
                let used = step.min(self.hover_progress);
                self.hover_progress -= used;
                step -= used;
                if self.hover_progress <= 0.0 {
                    self.hovered = target;
                }
            }
            if self.hovered == target && target.is_some() {
                self.hover_progress = (self.hover_progress + step).min(1.0);
            }
        }
        *self != old
    }
    pub fn amount(&self, target: RadialTarget) -> f32 {
        if self.selected == Some(target) {
            1.0
        } else if self.hovered == Some(target) {
            let t = self.hover_progress;
            t * t * (3.0 - 2.0 * t)
        } else {
            0.0
        }
    }
}

/// Complete style, not a sparse override. Length ratios use the outer radius.
/// Defaults are flat/top-down; setting a material does not enable extrusion.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default = "crate::defaults::radial_style"))]
#[non_exhaustive]
pub struct RadialStyle {
    pub material: Material,
    /// Orthographic camera tilt, 0..65 degrees. Zero is an undistorted top view.
    pub tilt_degrees: f32,
    /// Extrusion height / radius, 0..0.4. Does not change slice proportions.
    pub depth: f32,
    /// Geometric extrusion bevel / outer radius, clamped to half the depth.
    pub bevel: f32,
    /// Visual angular separation, 0..8 degrees, capped at 20% of each slice.
    pub gap_degrees: f32,
    /// Highlight spread, 0.05..1; material-dependent.
    pub roughness: f32,
    /// Procedural pattern intensity, 0..1. Zero disables the pattern.
    pub texture_strength: f32,
    /// Pattern frequency multiplier, 0.1..8. Larger values give finer grain;
    /// independent of export resolution.
    pub texture_scale: f32,
    pub light: [f32; 3],
    pub shadow: bool,
    /// Plan-view corner radii / outer radius; individually clamped for narrow slices.
    pub inner_corner: f32,
    pub outer_corner: f32,
    pub outline: RadialOutline,
    /// Vertical translation / outer radius at full hover or selection. Zero disables lift.
    pub hover_lift: f32,
    /// Added brightness at full hover/selection, 0..0.5.
    pub hover_brightness: f32,
    /// Highlight intensity, 0..1; material-dependent.
    pub gloss: f32,
    /// Finite pattern rotation in degrees, reduced modulo 360 by the renderer.
    pub texture_angle_degrees: f32,
    /// A line or dot pattern over the fill and material (#790).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pattern: Option<crate::FillPattern>,
}

impl RadialStyle {
    /// The host default style, built without the `helpers` feature: the
    /// value `RadialStyle::default()` gives where that feature is on
    /// ([`Self::sunburst`]).
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self::sunburst()
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::tilt_degrees`], for chained construction.
    pub fn with_tilt_degrees(mut self, tilt_degrees: f32) -> Self {
        self.tilt_degrees = tilt_degrees;
        self
    }

    /// Sets [`Self::depth`], for chained construction.
    pub fn with_depth(mut self, depth: f32) -> Self {
        self.depth = depth;
        self
    }

    /// Sets [`Self::bevel`], for chained construction.
    pub fn with_bevel(mut self, bevel: f32) -> Self {
        self.bevel = bevel;
        self
    }

    /// Sets [`Self::gap_degrees`], for chained construction.
    pub fn with_gap_degrees(mut self, gap_degrees: f32) -> Self {
        self.gap_degrees = gap_degrees;
        self
    }

    /// Sets [`Self::roughness`], for chained construction.
    pub fn with_roughness(mut self, roughness: f32) -> Self {
        self.roughness = roughness;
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

    /// Sets [`Self::light`], for chained construction.
    pub fn with_light(mut self, light: [f32; 3]) -> Self {
        self.light = light;
        self
    }

    /// Sets [`Self::shadow`], for chained construction.
    pub fn with_shadow(mut self, shadow: bool) -> Self {
        self.shadow = shadow;
        self
    }

    /// Sets [`Self::inner_corner`], for chained construction.
    pub fn with_inner_corner(mut self, inner_corner: f32) -> Self {
        self.inner_corner = inner_corner;
        self
    }

    /// Sets [`Self::outer_corner`], for chained construction.
    pub fn with_outer_corner(mut self, outer_corner: f32) -> Self {
        self.outer_corner = outer_corner;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: RadialOutline) -> Self {
        self.outline = outline;
        self
    }

    /// Sets [`Self::hover_lift`], for chained construction.
    pub fn with_hover_lift(mut self, hover_lift: f32) -> Self {
        self.hover_lift = hover_lift;
        self
    }

    /// Sets [`Self::hover_brightness`], for chained construction.
    pub fn with_hover_brightness(mut self, hover_brightness: f32) -> Self {
        self.hover_brightness = hover_brightness;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::texture_angle_degrees`], for chained construction.
    pub fn with_texture_angle_degrees(mut self, texture_angle_degrees: f32) -> Self {
        self.texture_angle_degrees = texture_angle_degrees;
        self
    }

    /// Sets [`Self::pattern`], for chained construction.
    pub fn with_pattern(mut self, pattern: Option<crate::FillPattern>) -> Self {
        self.pattern = pattern;
        self
    }
}

impl RadialStyle {
    /// Oblique 3D view used by the native editor. Explicit preset so existing
    /// flat charts and serialized styles do not silently change appearance.
    pub fn three_dimensional() -> Self {
        // Every field is named: the preset sets the 3D view and keeps the
        // flat default for the rest.
        let Self {
            material: _,
            tilt_degrees: _,
            depth: _,
            bevel: _,
            gap_degrees: _,
            roughness,
            texture_strength,
            texture_scale,
            light,
            shadow: _,
            inner_corner: _,
            outer_corner: _,
            outline,
            hover_lift,
            hover_brightness,
            gloss,
            texture_angle_degrees,
            pattern,
        } = crate::defaults::radial_style();
        Self {
            material: Material::Ceramic,
            tilt_degrees: 55.0,
            depth: 0.16,
            bevel: 0.025,
            gap_degrees: 1.4,
            roughness,
            texture_strength,
            texture_scale,
            light,
            shadow: true,
            inner_corner: 0.045,
            outer_corner: 0.045,
            outline,
            hover_lift,
            hover_brightness,
            gloss,
            texture_angle_degrees,
            pattern,
        }
    }

    /// The flat sunburst look of web sunburst charts (#357): a top view
    /// without depth, gap or rounded corners, every node outlined along its
    /// rim and its two radial edges in a 1 px white line, so the segments
    /// of one branch colour and its rings stay apart. Hosts on another
    /// background set `outline.color` to it. It is the host default
    /// (`RadialStyle::default()`, `RadialChart::default()` with the
    /// `helpers` feature); the serde default a document reads when it
    /// omits the style keeps no outline, so stored documents draw as
    /// before.
    pub fn sunburst() -> Self {
        // Every field is named (#46): the preset sets the flat outlined
        // look and keeps the documented default for the rest.
        let Self {
            material: _,
            tilt_degrees: _,
            depth: _,
            bevel,
            gap_degrees: _,
            roughness,
            texture_strength,
            texture_scale,
            light,
            shadow: _,
            inner_corner: _,
            outer_corner: _,
            outline,
            hover_lift,
            hover_brightness,
            gloss,
            texture_angle_degrees,
            pattern,
        } = crate::defaults::radial_style();
        let RadialOutline {
            rim: _,
            separators: _,
            emphasis,
            width: _,
            color: _,
        } = outline;
        Self {
            material: Material::Flat,
            tilt_degrees: 0.0,
            depth: 0.0,
            bevel,
            gap_degrees: 0.0,
            roughness,
            texture_strength,
            texture_scale,
            light,
            shadow: false,
            inner_corner: 0.0,
            outer_corner: 0.0,
            outline: RadialOutline {
                rim: true,
                separators: true,
                emphasis,
                width: 1.0,
                color: Color::WHITE,
            },
            hover_lift,
            hover_brightness,
            gloss,
            texture_angle_degrees,
            pattern,
        }
    }
}

impl RadialStyle {
    /// This style as the key of the label raster (#266): the fields the
    /// raster draws with (tilt, depth, shadow, hover lift) kept, every
    /// surface field the GPU alone draws set to its documented default, so
    /// two styles that differ only in GPU appearance key the same raster.
    pub fn label_raster_key(&self) -> Self {
        let RadialStyle {
            tilt_degrees,
            depth,
            shadow,
            hover_lift,
            // Surface appearance: GPU work, never on the label raster.
            material: _,
            bevel: _,
            gap_degrees: _,
            roughness: _,
            texture_strength: _,
            texture_scale: _,
            light: _,
            inner_corner: _,
            outer_corner: _,
            outline: _,
            hover_brightness: _,
            gloss: _,
            texture_angle_degrees: _,
            pattern: _,
        } = self;
        let RadialStyle {
            tilt_degrees: _,
            depth: _,
            shadow: _,
            hover_lift: _,
            material,
            bevel,
            gap_degrees,
            roughness,
            texture_strength,
            texture_scale,
            light,
            inner_corner,
            outer_corner,
            outline,
            hover_brightness,
            gloss,
            texture_angle_degrees,
            pattern,
        } = crate::defaults::radial_style();
        Self {
            material,
            tilt_degrees: *tilt_degrees,
            depth: *depth,
            bevel,
            gap_degrees,
            roughness,
            texture_strength,
            texture_scale,
            light,
            shadow: *shadow,
            inner_corner,
            outer_corner,
            outline,
            hover_lift: *hover_lift,
            hover_brightness,
            gloss,
            texture_angle_degrees,
            pattern,
        }
    }
}

impl RadialInteraction {
    /// This interaction as the key of the label raster (#266): itself when
    /// the raster draws labels that move with it, the documented default
    /// otherwise, so hover settings that move nothing on the raster key the
    /// same raster.
    pub fn label_raster_key(&self, labels_move: bool) -> Self {
        if labels_move {
            self.clone()
        } else {
            crate::defaults::radial_interaction()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct RadialSplit {
    pub slice_index: usize,
    /// Same units as the parent. Their sum must equal the parent's value.
    /// Labels on the detail chart show percentages of this subtotal.
    pub children: Vec<RadialSlice>,
    pub kind: RadialKind,
}

impl RadialSplit {
    /// Slice `slice_index` split into `children`, whose values sum to its
    /// value, drawn as `kind`.
    pub fn new(slice_index: usize, children: Vec<RadialSlice>, kind: RadialKind) -> Self {
        Self {
            slice_index,
            children,
            kind,
        }
    }

    /// Sets [`Self::slice_index`], for chained construction.
    pub fn with_slice_index(mut self, slice_index: usize) -> Self {
        self.slice_index = slice_index;
        self
    }

    /// Sets [`Self::children`], for chained construction.
    pub fn with_children(mut self, children: Vec<RadialSlice>) -> Self {
        self.children = children;
        self
    }

    /// Sets [`Self::kind`], for chained construction.
    pub fn with_kind(mut self, kind: RadialKind) -> Self {
        self.kind = kind;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(from = "radial_wire::RadialChartWire"))]
#[non_exhaustive]
pub struct RadialChart {
    /// Editable decoration positions and selection, in logical pixels.
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::decoration_layout")
    )]
    pub decorations: crate::DecorationLayout,
    /// The chart's title, the shared rich chart title; `None` draws none.
    /// Its position remains in `decorations`: the offsets and `top_margin`
    /// must be 0, and the wire form is the `{"visible", "text"}` object of a
    /// [`BoundedTitleOptions`](crate::BoundedTitleOptions).
    /// [`Self::set_title_text`] sets a plain title.
    ///
    /// A document written before 0.19 also carries `title`, a plain string
    /// drawn in the chart's font when `chart_title` is absent. It is read
    /// into this field in the document's `font_family`, `font_size` and
    /// `label_color`, as it was drawn; only `chart_title` is written (#160).
    #[cfg_attr(
        feature = "serde",
        serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "crate::bounded_title::bounded_title_wire"
        )
    )]
    pub chart_title: Option<crate::config::ChartTitleOptions>,
    /// The layer that receives pointer interaction. The radial chart has no
    /// overlays, so only `Base` and `Annotations` are meaningful here.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::layer_ref",
            skip_serializing_if = "crate::LayerRef::is_base"
        )
    )]
    pub active_layer: crate::LayerRef,
    /// The dedicated annotation layer, shared with every chart family.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::annotation_layer",
            skip_serializing_if = "crate::AnnotationLayer::is_default"
        )
    )]
    pub annotations: crate::AnnotationLayer,
    pub slices: Vec<RadialSlice>,
    pub kind: RadialKind,
    /// Clockwise from the right; -90 starts at the top.
    pub start_angle_degrees: f32,
    pub split: Option<RadialSplit>,
    pub style: RadialStyle,
    pub labels: RadialLabels,
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::radial_label_format")
    )]
    pub label_format: RadialLabelFormat,
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::radial_label_decimals")
    )]
    pub label_decimals: usize,
    #[cfg_attr(feature = "serde", serde(default))]
    pub value_suffix: String,
    #[cfg_attr(
        feature = "serde",
        serde(default = "crate::defaults::radial_interaction")
    )]
    pub interaction: RadialInteraction,
    pub font_family: String,
    pub font_size: f32,
    pub label_color: Color,
    pub background: Color,
    /// What a sunburst does with an inside label on an inner ring that
    /// cannot be drawn at the readable minimum (#357). Outermost-ring, pie
    /// and donut labels always move outside with a leader; this governs
    /// only the inner rings, whose leaders would cross the outer rings.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "InnerLabelFallback::is_hide")
    )]
    pub inner_label_fallback: InnerLabelFallback,
    /// The chart's legend (#825): the shared [`crate::legend::Legend`] box,
    /// drawn in its corner of the canvas. `None` draws none.
    /// [`crate::legend::radial_legend_content`] writes one entry per slice
    /// of the main ring, in the slice's colour, fill pattern and outline.
    /// Its position remains in `decorations` (`DecorationId::Legend`), as the
    /// title's does: the legend's own offsets must be 0.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub legend: Option<crate::legend::Legend>,
}

impl RadialChart {
    /// The documented default, built without the `helpers` feature: the
    /// value `RadialChart::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::host_radial_chart()
    }

    /// Sets [`Self::decorations`], for chained construction.
    pub fn with_decorations(mut self, decorations: crate::DecorationLayout) -> Self {
        self.decorations = decorations;
        self
    }

    /// Sets [`Self::chart_title`], for chained construction.
    pub fn with_chart_title(
        mut self,
        chart_title: Option<crate::config::ChartTitleOptions>,
    ) -> Self {
        self.chart_title = chart_title;
        self
    }

    /// Sets [`Self::legend`], for chained construction.
    pub fn with_legend(mut self, legend: Option<crate::legend::Legend>) -> Self {
        self.legend = legend;
        self
    }

    /// Sets [`Self::active_layer`], for chained construction.
    pub fn with_active_layer(mut self, active_layer: crate::LayerRef) -> Self {
        self.active_layer = active_layer;
        self
    }

    /// Sets [`Self::annotations`], for chained construction.
    pub fn with_annotations(mut self, annotations: crate::AnnotationLayer) -> Self {
        self.annotations = annotations;
        self
    }

    /// Sets [`Self::slices`], for chained construction.
    pub fn with_slices(mut self, slices: Vec<RadialSlice>) -> Self {
        self.slices = slices;
        self
    }

    /// Sets [`Self::kind`], for chained construction.
    pub fn with_kind(mut self, kind: RadialKind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets [`Self::start_angle_degrees`], for chained construction.
    pub fn with_start_angle_degrees(mut self, start_angle_degrees: f32) -> Self {
        self.start_angle_degrees = start_angle_degrees;
        self
    }

    /// Sets [`Self::split`], for chained construction.
    pub fn with_split(mut self, split: Option<RadialSplit>) -> Self {
        self.split = split;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: RadialStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets [`Self::labels`], for chained construction.
    pub fn with_labels(mut self, labels: RadialLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Sets [`Self::label_format`], for chained construction.
    pub fn with_label_format(mut self, label_format: RadialLabelFormat) -> Self {
        self.label_format = label_format;
        self
    }

    /// Sets [`Self::label_decimals`], for chained construction.
    pub fn with_label_decimals(mut self, label_decimals: usize) -> Self {
        self.label_decimals = label_decimals;
        self
    }

    /// Sets [`Self::value_suffix`], for chained construction.
    pub fn with_value_suffix(mut self, value_suffix: String) -> Self {
        self.value_suffix = value_suffix;
        self
    }

    /// Sets [`Self::interaction`], for chained construction.
    pub fn with_interaction(mut self, interaction: RadialInteraction) -> Self {
        self.interaction = interaction;
        self
    }

    /// Sets [`Self::font_family`], for chained construction.
    pub fn with_font_family(mut self, font_family: String) -> Self {
        self.font_family = font_family;
        self
    }

    /// Sets [`Self::font_size`], for chained construction.
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// Sets [`Self::label_color`], for chained construction.
    pub fn with_label_color(mut self, label_color: Color) -> Self {
        self.label_color = label_color;
        self
    }

    /// Sets [`Self::background`], for chained construction.
    pub fn with_background(mut self, background: Color) -> Self {
        self.background = background;
        self
    }

    /// Sets [`Self::inner_label_fallback`], for chained construction.
    pub fn with_inner_label_fallback(mut self, inner_label_fallback: InnerLabelFallback) -> Self {
        self.inner_label_fallback = inner_label_fallback;
        self
    }
}

/// What a sunburst does with an inside label on an inner ring too small to
/// read (#357, [`RadialChart::inner_label_fallback`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum InnerLabelFallback {
    /// Not drawn and not hit (the default).
    #[default]
    Hide,
    /// Drawn outside the circle with the outermost ring's outside labels,
    /// its leader running from the node's own rim across the outer rings
    /// to the elbow beside the circle. It is an outside label in every
    /// respect: hover, selection, its outline, drag and export.
    Outside,
}

impl InnerLabelFallback {
    /// Whether this is the default, [`Self::Hide`].
    pub fn is_hide(&self) -> bool {
        *self == Self::Hide
    }
}

/// The document form a [`RadialChart`] is read from: its own fields, and
/// the plain `title` documents wrote before 0.19 (#160).
#[cfg(feature = "serde")]
mod radial_wire {
    use super::*;

    /// Every field of [`RadialChart`] with the same keys and defaults, and
    /// the legacy `title`.
    #[derive(serde::Deserialize)]
    pub(super) struct RadialChartWire {
        #[serde(default = "crate::defaults::decoration_layout")]
        decorations: crate::DecorationLayout,
        /// The plain title of a document written before 0.19.
        #[serde(default)]
        title: String,
        #[serde(default, with = "crate::bounded_title::bounded_title_wire")]
        chart_title: Option<crate::config::ChartTitleOptions>,
        #[serde(default = "crate::defaults::layer_ref")]
        active_layer: crate::LayerRef,
        #[serde(default = "crate::defaults::annotation_layer")]
        annotations: crate::AnnotationLayer,
        slices: Vec<RadialSlice>,
        kind: RadialKind,
        start_angle_degrees: f32,
        split: Option<RadialSplit>,
        style: RadialStyle,
        labels: RadialLabels,
        #[serde(default = "crate::defaults::radial_label_format")]
        label_format: RadialLabelFormat,
        #[serde(default = "crate::defaults::radial_label_decimals")]
        label_decimals: usize,
        #[serde(default)]
        value_suffix: String,
        #[serde(default = "crate::defaults::radial_interaction")]
        interaction: RadialInteraction,
        font_family: String,
        font_size: f32,
        label_color: Color,
        background: Color,
        #[serde(default)]
        inner_label_fallback: InnerLabelFallback,
        /// Additive: absent in every document written before #825.
        #[serde(default)]
        legend: Option<crate::legend::Legend>,
    }

    impl From<RadialChartWire> for RadialChart {
        fn from(wire: RadialChartWire) -> Self {
            let RadialChartWire {
                decorations,
                title,
                chart_title,
                active_layer,
                annotations,
                slices,
                kind,
                start_angle_degrees,
                split,
                style,
                labels,
                label_format,
                label_decimals,
                value_suffix,
                interaction,
                font_family,
                font_size,
                label_color,
                background,
                inner_label_fallback,
                legend,
            } = wire;
            let mut chart = RadialChart {
                decorations,
                chart_title,
                active_layer,
                annotations,
                slices,
                kind,
                start_angle_degrees,
                split,
                style,
                labels,
                label_format,
                label_decimals,
                value_suffix,
                interaction,
                font_family,
                font_size,
                label_color,
                background,
                inner_label_fallback,
                legend,
            };
            // The legacy title was drawn only without a rich one, in the
            // chart's font as the document set it.
            if chart.chart_title.is_none() {
                chart.set_title_text(&title);
            }
            chart
        }
    }
}

fn range(x: f32, lo: f32, hi: f32) -> bool {
    x.is_finite() && x >= lo && x <= hi
}
fn color(c: Color) -> bool {
    [c.r, c.g, c.b, c.a].into_iter().all(|v| range(v, 0.0, 1.0))
}
fn kind(k: RadialKind) -> bool {
    match k {
        RadialKind::Pie => true,
        RadialKind::Donut { inner_radius } => range(inner_radius, 0.1, 0.85),
    }
}
fn total(slices: &[RadialSlice]) -> Result<f64, crate::RuleKind> {
    if slices.is_empty() || slices.len() > MAX_RADIAL_SLICES {
        return Err(crate::RuleKind::RadialSliceCount);
    }
    let mut sum = 0.0;
    for s in slices {
        if !s.value.is_finite() || s.value < 0.0 {
            return Err(crate::RuleKind::RadialSliceValue);
        }
        if !color(s.color) || s.color.a != 1.0 {
            return Err(crate::RuleKind::RadialSliceColor);
        }
        if let Some(style) = &s.style {
            validate_style(style)?;
        }
        if s.label_color.is_some_and(|c| !color(c)) {
            return Err(crate::RuleKind::RadialSliceLabelColor);
        }
        if !range(s.explode, 0.0, 0.35) {
            return Err(crate::RuleKind::RadialSliceExplode);
        }
        if s.label.chars().count() > 80 || s.label.contains(['\n', '\r']) {
            return Err(crate::RuleKind::RadialSliceLabel);
        }
        if let Some(text) = &s.text
            && (text.split('\n').count() > MAX_LABEL_LINES
                || text.split('\n').any(|line| {
                    line.chars().count() > MAX_LABEL_LINE_CHARS || line.contains(char::is_control)
                }))
        {
            return Err(crate::RuleKind::RadialSliceLabelText);
        }
        sum += s.value;
    }
    if !sum.is_finite() || sum <= 0.0 {
        return Err(crate::RuleKind::RadialSliceTotal);
    }
    Ok(sum)
}
fn validate_style(s: &RadialStyle) -> Result<(), crate::RuleKind> {
    // No material check: a sector has a curved, lit surface and draws every
    // `Material`, unlike the flat bodies of bars and boxes.
    if !range(s.tilt_degrees, 0.0, 65.0)
        || !range(s.depth, 0.0, 0.4)
        || !range(s.bevel, 0.0, 0.1)
        || !range(s.gap_degrees, 0.0, 8.0)
        || !range(s.roughness, 0.05, 1.0)
        || !range(s.texture_strength, 0.0, 1.0)
        || !range(s.texture_scale, 0.1, 8.0)
        || !s.light.into_iter().all(|v| range(v, -100.0, 100.0))
        || !range(s.inner_corner, 0.0, 0.25)
        || !range(s.outer_corner, 0.0, 0.25)
        || !range(s.hover_lift, 0.0, 0.25)
        || !range(s.hover_brightness, 0.0, 0.5)
        || !range(s.gloss, 0.0, 1.0)
        || !s.texture_angle_degrees.is_finite()
        || !s.pattern.as_ref().is_none_or(crate::FillPattern::is_valid)
        || !range(s.outline.width, 0.0, 8.0)
        || !color(s.outline.color)
        || s.light.iter().map(|x| x * x).sum::<f32>() < 0.0001
    {
        return Err(crate::RuleKind::RadialStyle);
    }
    Ok(())
}
impl RadialChart {
    /// The layer that receives pointer interaction. The radial chart has no
    /// overlays or subplots, so an `Overlay`, `Subplot` or `SubplotOverlay`
    /// value reads as `Base`.
    pub fn active_layer(&self) -> crate::LayerRef {
        self.active_layer.bounded()
    }
    /// Set the interaction target layer and return the stored value
    /// (`Overlay`, `Subplot` and `SubplotOverlay` are stored as `Base`). A
    /// change clears `decorations.selected`, which names an element of the
    /// previous layer's pointer route; the data selection is kept.
    pub fn set_active_layer(&mut self, layer: crate::LayerRef) -> crate::LayerRef {
        crate::layer::set_bounded_active_layer(&mut self.active_layer, &mut self.decorations, layer)
    }
    /// The title as it is drawn: [`Self::chart_title`], or an empty title in
    /// the chart's font without one.
    pub fn resolved_title(&self) -> crate::config::ChartTitleOptions {
        self.chart_title
            .clone()
            .unwrap_or_else(|| self.plain_title(""))
    }

    /// Make the title `text` in plain characters, in the chart's font at
    /// 1.5 × `font_size` and in `label_color` as they are now; an existing
    /// title keeps its visibility. A later edit of the chart's font leaves
    /// the title as it is: call this again to follow it. An empty `text`
    /// removes the title.
    pub fn set_title_text(&mut self, text: &str) {
        if text.is_empty() {
            self.chart_title = None;
            return;
        }
        let mut plain = self.plain_title(text);
        if let Some(title) = &self.chart_title {
            plain.visible = title.visible;
        }
        self.chart_title = Some(plain);
    }

    /// A plain title in the chart's font, the way a title without its own
    /// style is drawn.
    fn plain_title(&self, text: &str) -> crate::config::ChartTitleOptions {
        crate::config::ChartTitleOptions::from_legacy_plain(
            text,
            &self.font_family,
            self.font_size,
            self.label_color,
        )
    }

    /// Whether the chart is a sunburst (#140): a slice has children, so the
    /// tree's rings are drawn outward from the centre.
    pub fn is_sunburst(&self) -> bool {
        self.slices.iter().any(|s| !s.children.is_empty())
    }
    /// The rings of the chart: the tree's depth on a sunburst (1 for a plain
    /// chart without children), else the main circle and the detail circle
    /// of a split.
    pub fn group_count(&self) -> usize {
        if self.is_sunburst() {
            tree_depth(&self.slices)
        } else {
            1 + usize::from(self.split.is_some())
        }
    }
    /// The nodes of group `group`: a ring's nodes on a sunburst, the slices
    /// or the detail children otherwise; 0 for a group the chart has not.
    pub fn group_len(&self, group: usize) -> usize {
        if self.is_sunburst() {
            let mut n = 0;
            walk_ring(&self.slices, group, &mut |_| {
                n += 1;
                true
            });
            n
        } else {
            match group {
                0 => self.slices.len(),
                1 => self.split.as_ref().map_or(0, |s| s.children.len()),
                _ => 0,
            }
        }
    }
    /// Every node the chart draws or lists: the slices and the detail
    /// children, or every ring's nodes of a sunburst.
    pub fn node_count(&self) -> usize {
        (0..self.group_count()).map(|g| self.group_len(g)).sum()
    }
    /// The angular span of `target` as fractions of the turn from the start
    /// angle, `[a, b)`: a slice's share of its circle's total, or a sunburst
    /// node's share of its parent's value within the parent's span (the
    /// children laid in order; a parent's remainder past its last child is
    /// empty). `None` for a target the chart has not.
    pub fn node_span(&self, target: RadialTarget) -> Option<(f64, f64)> {
        if self.is_sunburst() {
            let total = self.slices.iter().map(|s| s.value).sum::<f64>();
            let mut left = target.index;
            return span_walk(&self.slices, target.group, (0.0, 1.0), total, &mut left);
        }
        let slices = match target.group {
            0 => self.slices.as_slice(),
            1 => self.split.as_ref()?.children.as_slice(),
            _ => return None,
        };
        let slice = slices.get(target.index)?;
        let total = slices.iter().map(|s| s.value).sum::<f64>();
        let before = slices[..target.index].iter().map(|s| s.value).sum::<f64>();
        Some((before / total, (before + slice.value) / total))
    }
    /// Resolve an original array index; invalid groups/indices return None.
    /// On a sunburst the target is a ring and a position on it.
    pub fn slice(&self, target: RadialTarget) -> Option<&RadialSlice> {
        if self.is_sunburst() {
            let mut left = target.index;
            let mut found = None;
            walk_ring(&self.slices, target.group, &mut |s| {
                if left == 0 {
                    found = Some(s);
                    return false;
                }
                left -= 1;
                true
            });
            return found;
        }
        match target.group {
            0 => self.slices.get(target.index),
            1 => self.split.as_ref()?.children.get(target.index),
            _ => None,
        }
    }
    /// Edit the source model, then prepare a new renderer frame to display it.
    pub fn slice_mut(&mut self, target: RadialTarget) -> Option<&mut RadialSlice> {
        if self.is_sunburst() {
            let mut left = target.index;
            let mut found = None;
            walk_ring_mut(&mut self.slices, target.group, &mut |s| {
                if left == 0 {
                    found = Some(s);
                    return false;
                }
                left -= 1;
                true
            });
            return found;
        }
        match target.group {
            0 => self.slices.get_mut(target.index),
            1 => self.split.as_mut()?.children.get_mut(target.index),
            _ => None,
        }
    }
    /// Two label lines at most. Values use the original units; detail percentages
    /// use the detail subtotal. Formatting never changes numeric data.
    /// Call on a validated chart and pass the positive finite sum for this circle.
    /// The edit-time helper [`Self::format_labels`] writes its lines into
    /// [`RadialSlice::text`]; the renderer never calls it.
    pub fn label_lines(&self, slice: &RadialSlice, total: f64) -> Vec<String> {
        let plain = PlainNumberFormat::fixed(self.label_decimals, true);
        let value = format!("{}{}", plain.format(slice.value), self.value_suffix);
        let pct = format!("{}%", plain.format(slice.value / total * 100.0));
        match slice.label_format.unwrap_or(self.label_format) {
            RadialLabelFormat::Name => vec![slice.label.clone()],
            RadialLabelFormat::Value => vec![value],
            RadialLabelFormat::Percent => vec![pct],
            RadialLabelFormat::NamePercent => vec![slice.label.clone(), pct],
            RadialLabelFormat::NameValue => vec![slice.label.clone(), value],
            RadialLabelFormat::ValuePercent => vec![format!("{value} ({pct})")],
            RadialLabelFormat::NameValuePercent => {
                vec![slice.label.clone(), format!("{value} ({pct})")]
            }
        }
    }

    /// Write every slice's and every detail child's drawn [`RadialSlice::text`]
    /// from its label format, [`Self::label_decimals`], [`Self::value_suffix`]
    /// and its circle's total (a sunburst node's parent value: its
    /// percentage is its share of its parent), replacing what was there. Call it after
    /// editing values, names, formats, the decimals or the suffix; the
    /// renderer draws the stored strings and formats nothing. A slice whose
    /// text the host wrote itself is overwritten too: set it again after
    /// this call. Every text it writes is marked generated
    /// ([`RadialSlice::text_generated`]). [`Self::regenerate_labels`] is the
    /// form that keeps the host's texts.
    pub fn format_labels(&mut self) {
        self.write_labels(Rewrite::All);
    }

    /// Fill the drawn text of every slice and detail child that has none, as
    /// [`Self::format_labels`] writes it, and keep the texts that are set:
    /// the step that makes a document written before `text` existed draw
    /// the labels it drew then. Run it once when a document is loaded. A
    /// text it writes is marked generated ([`RadialSlice::text_generated`]).
    pub fn normalize_labels(&mut self) {
        self.write_labels(Rewrite::Missing);
    }

    /// Rewrite every generated label and fill every missing one, as
    /// [`Self::format_labels`] writes them, and keep each text the host
    /// wrote (#313): the step after a value, name, label format, decimals or
    /// suffix edit. A value edit changes its circle's total, so every
    /// generated percentage of that ring (its siblings, a sunburst node's
    /// children, the detail children of a split) is rewritten with it; the
    /// percentages and the rounding are [`Self::label_lines`]'. A text the
    /// host wrote ([`RadialSlice::text_generated`] `false`) is kept as it is;
    /// [`Self::format_labels`] is the explicit rewrite of those too.
    pub fn regenerate_labels(&mut self) {
        self.write_labels(Rewrite::Generated);
    }

    fn write_labels(&mut self, rewrite: Rewrite) {
        let mut slices = std::mem::take(&mut self.slices);
        let total = slices.iter().map(|s| s.value).sum::<f64>();
        self.write_group(&mut slices, total, rewrite);
        self.slices = slices;
        if let Some(mut split) = self.split.take() {
            let total = split.children.iter().map(|s| s.value).sum::<f64>();
            self.write_group(&mut split.children, total, rewrite);
            self.split = Some(split);
        }
    }

    /// The texts of one circle or sibling group: percentages are of `total`
    /// (the circle's total, or a sunburst parent's value for its children).
    fn write_group(&self, slices: &mut [RadialSlice], total: f64, rewrite: Rewrite) {
        for slice in slices {
            let write = match rewrite {
                Rewrite::All => true,
                Rewrite::Generated => slice.text.is_none() || slice.text_generated,
                Rewrite::Missing => slice.text.is_none(),
            };
            if write {
                slice.text = Some(self.label_lines(slice, total).join("\n"));
                slice.text_generated = true;
            }
            if !slice.children.is_empty() {
                let parent = slice.value;
                self.write_group(&mut slice.children, parent, rewrite);
            }
        }
    }

    /// Whether a frame can draw every shown label: each slice, detail child
    /// and sunburst node with a value whose label is shown has its drawn text.
    pub fn labels_have_text(&self) -> bool {
        let has = |s: &RadialSlice| {
            !s.is_drawn()
                || s.labels.unwrap_or(self.labels) == RadialLabels::None
                || s.text.is_some()
        };
        walk_tree(&self.slices, &mut |s| has(s))
            && self.split.iter().flat_map(|s| s.children.iter()).all(has)
    }

    /// Move the persistent selection to the next (or, `backwards`, the
    /// previous) drawn slice, visible and with a value: the main circle's slices in order, then
    /// the detail circle's children while a split is set (on a sunburst the
    /// centre ring's nodes, then each ring outward), wrapping at either
    /// end. From no selection, or one on a slice without a value, it starts
    /// at the first (or the last). Nothing changes when no slice has a value.
    pub fn step_selection(&mut self, backwards: bool) {
        let n = self.steppable().count();
        if n == 0 {
            return;
        }
        let i = self
            .interaction
            .selected
            .and_then(|s| self.steppable().position(|t| t == s));
        let i = match i {
            Some(i) if backwards => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
            None if backwards => n - 1,
            None => 0,
        };
        let next = self.steppable().nth(i);
        self.interaction.selected = next;
    }
    /// The targets [`Self::step_selection`] visits, in its order: group by
    /// group, the drawn nodes (visible, with a value) in document order.
    fn steppable(&self) -> impl Iterator<Item = RadialTarget> + '_ {
        (0..self.group_count())
            .flat_map(move |group| {
                (0..self.group_len(group)).map(move |index| RadialTarget { group, index })
            })
            .filter(move |t| self.slice(*t).is_some_and(RadialSlice::is_drawn))
    }

    /// Zero values are retained in the model, but have no geometry or label.
    /// This checks model constraints; the renderer additionally checks output size,
    /// device limits, label layout and GPU budget when preparing a frame.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("radial_chart", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        self.decorations.validate_rule()?;
        self.annotations.validate_rule()?;
        let title = self.resolved_title();
        title
            .text
            .validate_math()
            .map_err(|error| crate::RuleKind::InvalidMath { error })?;
        if !title.text.within_limits() {
            return Err(crate::RuleKind::RadialTitle);
        }
        if [title.offset_x, title.offset_y, title.top_margin] != [0.0; 3] {
            return Err(crate::RuleKind::RadialTitleOffsets);
        }
        if let Some(legend) = &self.legend {
            legend
                .content
                .validate_math()
                .map_err(|error| crate::RuleKind::InvalidMath { error })?;
            if !legend.content.spacing_and_swatches_valid() {
                return Err(crate::RuleKind::TextLineSpacing);
            }
            if [legend.offset_x, legend.offset_y] != [0.0; 2]
                || !(legend.padding.is_finite() && legend.padding >= 0.0)
            {
                return Err(crate::RuleKind::RadialLegend);
            }
        }
        total(&self.slices)?;
        if !kind(self.kind) || !self.start_angle_degrees.is_finite() {
            return Err(crate::RuleKind::RadialShape);
        }
        if !range(self.font_size, 8.0, 64.0) || !color(self.label_color) || !color(self.background)
        {
            return Err(crate::RuleKind::RadialTextOrBackground);
        }
        validate_style(&self.style)?;
        if self.label_decimals > 6
            || self.value_suffix.chars().count() > 24
            || self.value_suffix.contains(['\n', '\r'])
            || !range(self.interaction.hover_progress, 0.0, 1.0)
        {
            return Err(crate::RuleKind::RadialLabelFormatOrInteraction);
        }
        for target in [self.interaction.hovered, self.interaction.selected]
            .into_iter()
            .flatten()
        {
            let slice = self
                .slice(target)
                .ok_or(crate::RuleKind::RadialInteractionTarget)?;
            if slice.value == 0.0 {
                return Err(crate::RuleKind::RadialEmphasizedZeroSlice);
            }
        }
        if let Some(split) = &self.split {
            if self.is_sunburst() {
                return Err(crate::RuleKind::SunburstDetail);
            }
            let parent = self
                .slices
                .get(split.slice_index)
                .ok_or(crate::RuleKind::RadialSplitIndex)?;
            let sum = total(&split.children)?;
            if parent.value <= 0.0 || (sum - parent.value).abs() > parent.value.abs() * 1e-9 {
                return Err(crate::RuleKind::RadialDetailSum);
            }
            if !kind(split.kind) {
                return Err(crate::RuleKind::RadialDetailShape);
            }
        }
        if self.is_sunburst() {
            self.validate_sunburst()?;
        }
        Ok(())
    }

    /// The rules of a sunburst (#140): at most [`MAX_SUNBURST_DEPTH`] rings
    /// of at most [`MAX_RADIAL_SLICES`] nodes each; every node's children
    /// valid as slices (one sibling group as one circle: finite values,
    /// opaque colours, a positive sum) and summing to at most the node's
    /// value (1e-9 relative); and a flat chart, since the rings share one
    /// centre on screen only without a tilt or a depth.
    fn validate_sunburst(&self) -> Result<(), crate::RuleKind> {
        let depth = tree_depth(&self.slices);
        if depth > MAX_SUNBURST_DEPTH {
            return Err(crate::RuleKind::SunburstRingCount);
        }
        for ring in 1..depth {
            if self.group_len(ring) > MAX_RADIAL_SLICES {
                return Err(crate::RuleKind::SunburstNodeCount);
            }
        }
        let flat = |style: &RadialStyle| style.tilt_degrees == 0.0 && style.depth == 0.0;
        let mut result = Ok(());
        walk_tree(&self.slices, &mut |s| {
            if !s.style.as_ref().is_none_or(flat) {
                result = Err(crate::RuleKind::SunburstTilt);
                return false;
            }
            if s.children.is_empty() {
                return true;
            }
            let sum = match total(&s.children) {
                Ok(sum) => sum,
                Err(e) => {
                    result = Err(e);
                    return false;
                }
            };
            if sum > s.value * (1.0 + 1e-9) {
                result = Err(crate::RuleKind::SunburstChildrenSum);
                return false;
            }
            true
        });
        result?;
        if !flat(&self.style) {
            return Err(crate::RuleKind::SunburstTilt);
        }
        Ok(())
    }
}

/// A radial chart is the state its decorations' hit map edits
/// (`HitMap<RadialChart>`): a decoration moves in [`RadialChart::decorations`]
/// by the containment rule of [`DecorationLayout`](crate::DecorationLayout). The element the
/// renderer hands in carries the decoration's drawn bounds before its offset,
/// measured on the chart it moves, so `measure` is not read.
impl crate::drag::DragConfig for RadialChart {
    type Element = crate::DecorationElement;
    fn nudge(
        &mut self,
        element: crate::DecorationElement,
        measure: &dyn crate::text::MeasureText,
        dx: f32,
        dy: f32,
    ) -> crate::layout::NudgeResult {
        self.decorations.nudge(element, measure, dx, dy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart() -> RadialChart {
        RadialChart {
            slices: vec![
                RadialSlice::new("A", 87.0, Color::WHITE),
                RadialSlice::new("Other", 13.0, Color::WHITE),
            ],
            ..crate::defaults::radial_chart()
        }
    }
    /// The sunburst preset (#357) is flat, so a sunburst takes it, and
    /// outlines every node's rim and edges in white.
    #[test]
    fn the_sunburst_style_is_flat_and_outlined() {
        let style = RadialStyle::sunburst();
        assert_eq!((style.tilt_degrees, style.depth), (0.0, 0.0));
        assert_eq!(style.material, Material::Flat);
        assert!(style.outline.rim && style.outline.separators);
        assert!(!style.outline.emphasis);
        assert_eq!(
            (style.outline.width, style.outline.color),
            (1.0, Color::WHITE)
        );
        let mut c = chart();
        c.slices[0].children = vec![RadialSlice::new("a", 50.0, Color::BLACK)];
        c.style = style;
        c.format_labels();
        assert_eq!(c.validate_rule(), Ok(()));
        // The documented (serde) default keeps its look.
        assert!(!crate::defaults::radial_style().outline.rim);
    }

    /// The host default (#357) draws white separators between segments
    /// and rings; a document that omits the style or its outline reads the
    /// serde default without them, so stored documents draw as before.
    #[cfg(feature = "helpers")]
    #[test]
    fn the_host_default_separates_segments_and_rings() {
        assert_eq!(RadialStyle::default(), RadialStyle::sunburst());
        // The outline building block keeps the documented values: an
        // outline a host switches on is drawn in the documented ink.
        assert_eq!(RadialOutline::default(), crate::defaults::radial_outline());
        let chart = RadialChart::default();
        assert_eq!(chart.style, RadialStyle::sunburst());
        assert_eq!(
            RadialChart {
                style: crate::defaults::radial_style(),
                ..chart
            },
            crate::defaults::radial_chart()
        );
    }

    /// The inner-ring fallback (#357) is omitted while `Hide` (the value a
    /// document without it reads) and round-trips as `Outside`.
    #[cfg(feature = "serde")]
    #[test]
    fn the_inner_label_fallback_round_trips_and_is_omitted_while_hidden() {
        let mut chart = crate::defaults::radial_chart();
        let json = serde_json::to_value(&chart).unwrap();
        assert!(json.get("inner_label_fallback").is_none());
        let back: RadialChart = serde_json::from_value(json).unwrap();
        assert_eq!(back.inner_label_fallback, InnerLabelFallback::Hide);
        chart.inner_label_fallback = InnerLabelFallback::Outside;
        let json = serde_json::to_string(&chart).unwrap();
        assert!(json.contains(r#""inner_label_fallback":"Outside""#));
        let back: RadialChart = serde_json::from_str(&json).unwrap();
        assert_eq!(back, chart);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    /// A hidden slice (#832) round-trips; a visible one, and a document
    /// written before the field, omit it and read visible.
    #[cfg(feature = "serde")]
    #[test]
    fn a_hidden_slice_round_trips_and_visible_is_omitted() {
        let mut chart = crate::defaults::radial_chart().with_slices(vec![
            RadialSlice::new("A", 1.0, Color::WHITE),
            RadialSlice::new("B", 2.0, Color::WHITE),
        ]);
        let json = serde_json::to_value(&chart).unwrap();
        assert!(json["slices"][0].get("visible").is_none());
        let back: RadialChart = serde_json::from_value(json).unwrap();
        assert!(back.slices.iter().all(|s| s.visible));
        chart.slices[1].visible = false;
        let json = serde_json::to_string(&chart).unwrap();
        assert_eq!(json.matches(r#""visible":false"#).count(), 1);
        let back: RadialChart = serde_json::from_str(&json).unwrap();
        assert_eq!(back, chart);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_document_without_an_outline_reads_no_outline() {
        let json = serde_json::json!({"material": "Flat"});
        let style: RadialStyle = serde_json::from_value(json).unwrap();
        assert_eq!(style.outline, crate::defaults::radial_outline());
        assert!(!style.outline.rim && !style.outline.separators);
    }

    #[test]
    fn radial_step_selection_walks_every_slice_with_a_value_and_wraps() {
        let mut c = RadialChart {
            slices: vec![
                RadialSlice::new("A", 1.0, Color::WHITE),
                RadialSlice::new("Z", 0.0, Color::WHITE),
                RadialSlice::new("B", 2.0, Color::WHITE),
                RadialSlice::new("C", 3.0, Color::WHITE),
            ],
            ..crate::defaults::radial_chart()
        };
        let (m, d) = (RadialTarget::main, RadialTarget::detail);
        let walk = |c: &mut RadialChart, backwards: bool, steps: usize| {
            c.interaction.selected = None;
            (0..steps)
                .map(|_| {
                    c.step_selection(backwards);
                    c.interaction.selected.unwrap()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(walk(&mut c, false, 4), [m(0), m(2), m(3), m(0)]);
        assert_eq!(walk(&mut c, true, 4), [m(3), m(2), m(0), m(3)]);
        c.split = Some(RadialSplit {
            slice_index: 2,
            kind: RadialKind::Pie,
            children: vec![
                RadialSlice::new("D", 1.0, Color::WHITE),
                RadialSlice::new("Y", 0.0, Color::WHITE),
                RadialSlice::new("E", 1.0, Color::WHITE),
            ],
        });
        assert_eq!(walk(&mut c, false, 6), [m(0), m(2), m(3), d(0), d(2), m(0)]);
        assert_eq!(walk(&mut c, true, 6), [d(2), d(0), m(3), m(2), m(0), d(2)]);
        // A selection on a slice without a value steps as no selection.
        c.interaction.selected = Some(m(1));
        c.step_selection(false);
        assert_eq!(c.interaction.selected, Some(m(0)));
        c.interaction.selected = Some(d(1));
        c.step_selection(true);
        assert_eq!(c.interaction.selected, Some(d(2)));
        // Nothing to step to: the selection stays as it is.
        for s in c.slices.iter_mut() {
            s.value = 0.0;
        }
        c.split = None;
        c.interaction.selected = Some(m(2));
        c.step_selection(false);
        assert_eq!(c.interaction.selected, Some(m(2)));
    }
    /// A hidden slice (#832) is passed over like one without a value, and
    /// needs no label text; a chart whose slices are all hidden still
    /// validates (their angles stand) and has nothing to step to.
    #[test]
    fn hidden_slices_are_not_stepped_to_and_need_no_text() {
        let m = RadialTarget::main;
        let mut c = RadialChart::new().with_slices(vec![
            RadialSlice::new("A", 1.0, Color::WHITE),
            RadialSlice::new("B", 1.0, Color::WHITE).with_visible(false),
            RadialSlice::new("C", 1.0, Color::WHITE),
        ]);
        c.format_labels();
        let mut seen = Vec::new();
        for _ in 0..3 {
            c.step_selection(false);
            seen.push(c.interaction.selected.unwrap());
        }
        assert_eq!(seen, [m(0), m(2), m(0)]);
        c.slices[1].text = None;
        assert!(c.labels_have_text());
        c.slices[0].text = None;
        assert!(!c.labels_have_text());
        c.format_labels();
        c.slices.iter_mut().for_each(|s| s.visible = false);
        assert!(c.validate_rule().is_ok());
        c.interaction.selected = Some(m(0));
        c.step_selection(false);
        assert_eq!(c.interaction.selected, Some(m(0)));
    }
    #[test]
    fn radial_rejects_invalid_values_and_materials() {
        for value in [f64::NAN, f64::INFINITY, -1.0] {
            let mut c = chart();
            c.slices[0].value = value;
            assert!(c.validate_rule().is_err());
        }
        let mut c = chart();
        c.slices.iter_mut().for_each(|s| s.value = 0.0);
        assert!(c.validate_rule().is_err());
        let mut c = chart();
        c.style.light = [0.0; 3];
        assert!(c.validate_rule().is_err());
        let mut c = chart();
        c.kind = RadialKind::Donut { inner_radius: 1.0 };
        assert!(c.validate_rule().is_err());
        let mut c = chart();
        c.slices[0].value = 0.0;
        assert!(c.validate_rule().is_ok());
    }
    #[test]
    fn sectors_accept_every_material() {
        for material in [
            Material::Flat,
            Material::Matte,
            Material::Ceramic,
            Material::BrushedMetal,
            Material::Paper,
            Material::Wood,
            Material::SatinMetal,
            Material::Toon,
            Material::Enamel,
            Material::Hatch,
            Material::Pearl,
        ] {
            let mut c = chart();
            c.style.material = material;
            assert_eq!(c.validate_rule(), Ok(()), "{material:?}");
            let mut c = chart();
            c.slices[0].style = Some(RadialStyle {
                material,
                ..crate::defaults::radial_style()
            });
            assert_eq!(c.validate_rule(), Ok(()), "{material:?}");
        }
    }
    #[test]
    fn radial_detail_conserves_parent_total() {
        let mut c = chart();
        c.split = Some(RadialSplit {
            slice_index: 1,
            kind: RadialKind::Pie,
            children: vec![
                RadialSlice::new("D", 2.08, Color::WHITE),
                RadialSlice::new("E", 1.82, Color::WHITE),
                RadialSlice::new("F", 9.1, Color::WHITE),
            ],
        });
        assert!(c.validate_rule().is_ok());
        c.split.as_mut().unwrap().children[0].value = 16.0;
        assert!(c.validate_rule().is_err());
    }
    #[cfg(feature = "serde")]
    #[test]
    fn radial_serialization_round_trip() {
        let c = chart();
        assert_eq!(
            c,
            serde_json::from_str::<RadialChart>(&serde_json::to_string(&c).unwrap()).unwrap()
        );
    }

    /// A three-ring budget: two departments, their teams, one team's
    /// projects; one zero-valued node and one parent with a remainder.
    fn sunburst() -> RadialChart {
        let node = |label: &str, value: f64, children: Vec<RadialSlice>| RadialSlice {
            children,
            ..RadialSlice::new(label, value, Color::WHITE)
        };
        RadialChart {
            slices: vec![
                node(
                    "Ops",
                    60.0,
                    vec![
                        node(
                            "Fleet",
                            40.0,
                            vec![node("Fuel", 25.0, vec![]), node("Tyres", 15.0, vec![])],
                        ),
                        node("Depot", 0.0, vec![]),
                        node("Crew", 10.0, vec![]),
                    ],
                ),
                node("R&D", 40.0, vec![node("Lab", 40.0, vec![])]),
            ],
            ..crate::defaults::radial_chart()
        }
    }

    #[test]
    fn regenerate_labels_follows_a_sunburst_parent_value() {
        let mut chart = sunburst();
        chart.label_format = RadialLabelFormat::Percent;
        chart.label_decimals = 1;
        chart.normalize_labels();
        let fleet = RadialTarget { group: 1, index: 0 };
        let fuel = RadialTarget { group: 2, index: 0 };
        assert_eq!(chart.slice(fuel).unwrap().text.as_deref(), Some("62.5%"));
        chart
            .slice_mut(fleet)
            .unwrap()
            .set_text(Some("Fleet!".into()));
        // A child's value changes its siblings' shares of their parent.
        chart
            .slice_mut(RadialTarget { group: 2, index: 1 })
            .unwrap()
            .value = 5.0;
        chart.slice_mut(fleet).unwrap().value = 30.0;
        chart.regenerate_labels();
        assert_eq!(chart.slice(fuel).unwrap().text.as_deref(), Some("83.3%"));
        assert_eq!(chart.slice(fleet).unwrap().text.as_deref(), Some("Fleet!"));
    }

    /// A sunburst's targets are rings and positions in document order; the
    /// selection steps the centre ring, then each ring outward, skipping
    /// nodes without a value; the ring walk resolves and edits every node.
    #[test]
    fn a_sunburst_resolves_its_rings_and_steps_them_outward() {
        let mut c = sunburst();
        assert!(c.is_sunburst());
        assert_eq!(c.group_count(), 3);
        assert_eq!([c.group_len(0), c.group_len(1), c.group_len(2)], [2, 4, 2]);
        assert_eq!(c.group_len(3), 0);
        let t = |group, index| RadialTarget { group, index };
        fn label(c: &RadialChart, group: usize, index: usize) -> Option<&str> {
            c.slice(RadialTarget { group, index })
                .map(|s| s.label.as_str())
        }
        assert_eq!(label(&c, 0, 1), Some("R&D"));
        assert_eq!(label(&c, 1, 0), Some("Fleet"));
        assert_eq!(label(&c, 1, 1), Some("Depot"));
        assert_eq!(label(&c, 1, 3), Some("Lab"));
        assert_eq!(label(&c, 2, 1), Some("Tyres"));
        assert_eq!(label(&c, 2, 2), None);
        assert_eq!(label(&c, 3, 0), None);
        // Spans: Ops is the first 60 % of the turn; Fleet the first two
        // thirds of Ops; Tyres the last 15/40 of Fleet; Crew after the
        // empty Depot; the span past Crew (60 - 40 - 10 = 10) stays empty.
        let span = |group, index| c.node_span(t(group, index)).unwrap();
        let close =
            |(a, b): (f64, f64), (x, y): (f64, f64)| (a - x).abs() < 1e-12 && (b - y).abs() < 1e-12;
        assert!(close(span(0, 0), (0.0, 0.6)));
        assert!(close(span(0, 1), (0.6, 1.0)));
        assert!(close(span(1, 0), (0.0, 0.4)));
        assert!(close(span(1, 1), (0.4, 0.4)), "{:?}", span(1, 1));
        assert!(close(span(1, 2), (0.4, 0.5)));
        assert!(close(span(1, 3), (0.6, 1.0)));
        assert!(close(span(2, 0), (0.0, 0.25)));
        assert!(close(span(2, 1), (0.25, 0.4)));
        assert_eq!(c.node_span(t(2, 2)), None);
        assert_eq!(c.node_count(), 8);
        let plain_span = chart().node_span(t(0, 1)).unwrap();
        assert!(close(plain_span, (0.87, 1.0)));
        c.slice_mut(t(2, 0)).unwrap().value = 20.0;
        assert_eq!(c.slices[0].children[0].children[0].value, 20.0);
        let walk = |c: &mut RadialChart, backwards: bool, steps: usize| {
            c.interaction.selected = None;
            (0..steps)
                .map(|_| {
                    c.step_selection(backwards);
                    c.interaction.selected.unwrap()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            walk(&mut c, false, 8),
            [
                t(0, 0),
                t(0, 1),
                t(1, 0),
                t(1, 2),
                t(1, 3),
                t(2, 0),
                t(2, 1),
                t(0, 0)
            ]
        );
        assert_eq!(walk(&mut c, true, 3), [t(2, 1), t(2, 0), t(1, 3)]);
        // A plain chart's groups are unchanged.
        let plain = chart();
        assert!(!plain.is_sunburst());
        assert_eq!((plain.group_count(), plain.group_len(0)), (1, 2));
    }

    /// The rules name each rejection: a detail circle, a tilt or depth on
    /// the chart or a node, children past their parent, a bad child, a
    /// ninth ring and a 65-node ring; the well-formed tree validates and
    /// its interaction targets resolve.
    #[test]
    fn a_sunburst_names_each_rejection() {
        let c = sunburst();
        assert_eq!(c.validate_rule(), Ok(()));
        let mut selected = sunburst();
        selected.interaction.selected = Some(RadialTarget { group: 2, index: 1 });
        selected.interaction.hovered = Some(RadialTarget { group: 1, index: 3 });
        assert_eq!(selected.validate_rule(), Ok(()));
        selected.interaction.selected = Some(RadialTarget { group: 1, index: 1 });
        assert_eq!(
            selected.validate_rule(),
            Err(crate::RuleKind::RadialEmphasizedZeroSlice)
        );
        selected.interaction.selected = Some(RadialTarget { group: 3, index: 0 });
        assert_eq!(
            selected.validate_rule(),
            Err(crate::RuleKind::RadialInteractionTarget)
        );
        let mut split = sunburst();
        split.split = Some(RadialSplit {
            slice_index: 1,
            kind: RadialKind::Pie,
            children: vec![RadialSlice::new("Lab", 40.0, Color::WHITE)],
        });
        assert_eq!(split.validate_rule(), Err(crate::RuleKind::SunburstDetail));
        let mut tilted = sunburst();
        tilted.style = RadialStyle::three_dimensional();
        assert_eq!(tilted.validate_rule(), Err(crate::RuleKind::SunburstTilt));
        let mut node_tilted = sunburst();
        node_tilted.slices[1].children[0].style = Some(RadialStyle::three_dimensional());
        assert_eq!(
            node_tilted.validate_rule(),
            Err(crate::RuleKind::SunburstTilt)
        );
        let mut over = sunburst();
        over.slices[0].children[2].value = 25.0;
        assert_eq!(
            over.validate_rule(),
            Err(crate::RuleKind::SunburstChildrenSum)
        );
        let mut bad_child = sunburst();
        bad_child.slices[0].children[0].children[1].value = -1.0;
        assert_eq!(
            bad_child.validate_rule(),
            Err(crate::RuleKind::RadialSliceValue)
        );
        let mut deep = sunburst();
        {
            let mut node = &mut deep.slices[1].children[0];
            for _ in 0..MAX_SUNBURST_DEPTH - 1 {
                node.children = vec![RadialSlice::new("deeper", node.value, Color::WHITE)];
                node = &mut node.children[0];
            }
        }
        assert_eq!(
            deep.validate_rule(),
            Err(crate::RuleKind::SunburstRingCount)
        );
        let mut wide = sunburst();
        wide.slices[1].children[0].children = (0..65)
            .map(|i| RadialSlice::new(format!("p{i}"), 0.5, Color::WHITE))
            .collect();
        assert_eq!(
            wide.validate_rule(),
            Err(crate::RuleKind::SunburstNodeCount),
            "a sibling group past 64 is a ring past 64"
        );
        let mut wide_ring = sunburst();
        wide_ring.slices[0].children = (0..33)
            .map(|i| RadialSlice::new(format!("a{i}"), 1.0, Color::WHITE))
            .collect();
        wide_ring.slices[1].children = (0..32)
            .map(|i| RadialSlice::new(format!("b{i}"), 1.0, Color::WHITE))
            .collect();
        assert_eq!(
            wide_ring.validate_rule(),
            Err(crate::RuleKind::SunburstNodeCount)
        );
    }

    /// A node's percentage is its share of its parent; the texts reach every
    /// ring, and a missing one is caught.
    #[test]
    fn sunburst_labels_are_shares_of_the_parent() {
        let mut c = sunburst();
        c.label_format = RadialLabelFormat::Percent;
        c.label_decimals = 0;
        assert!(!c.labels_have_text());
        c.format_labels();
        assert!(c.labels_have_text());
        assert_eq!(c.slices[0].text.as_deref(), Some("60%"));
        assert_eq!(c.slices[0].children[0].text.as_deref(), Some("67%"));
        assert_eq!(
            c.slices[0].children[0].children[1].text.as_deref(),
            Some("38%")
        );
        assert_eq!(c.slices[1].children[0].text.as_deref(), Some("100%"));
        c.slices[0].children[0].children[1].text = None;
        assert!(!c.labels_have_text());
        c.normalize_labels();
        assert_eq!(
            c.slices[0].children[0].children[1].text.as_deref(),
            Some("38%")
        );
    }

    /// `children` is omitted when empty and round trips when not; a document
    /// without the key parses as a plain chart.
    #[cfg(feature = "serde")]
    #[test]
    fn sunburst_children_round_trip_and_are_omitted_when_empty() {
        let plain = chart();
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("children"), "{json}");
        let c = sunburst();
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(json["slices"][0]["children"][0]["label"], "Fleet");
        assert!(json["slices"][1]["children"][0].get("children").is_none());
        assert_eq!(serde_json::from_value::<RadialChart>(json).unwrap(), c);
    }
}

#[cfg(test)]
mod editing_contract {
    use super::*;
    #[test]
    fn formats_selection_and_hover_are_model_owned() {
        let mut chart = RadialChart {
            slices: vec![
                RadialSlice::new("A", 20.0, Color::WHITE),
                RadialSlice::new("B", 80.0, Color::WHITE),
            ],
            ..crate::defaults::radial_chart()
        };
        let a = RadialTarget::main(0);
        chart.label_decimals = 0;
        assert_eq!(
            chart.label_lines(chart.slice(a).unwrap(), 100.0),
            ["A", "20%"]
        );
        chart.slice_mut(a).unwrap().label_format = Some(RadialLabelFormat::NameValuePercent);
        chart.value_suffix = " kg".into();
        assert_eq!(
            chart.label_lines(chart.slice(a).unwrap(), 100.0),
            ["A", "20 kg (20%)"]
        );
        chart.interaction.animate_hover(Some(a), 0.05, 0.2);
        assert_eq!(chart.interaction.hover_progress, 0.25);
        assert!(chart.interaction.amount(a) > 0.0);
        chart.interaction.animate_hover(None, 1.0, 0.2);
        assert_eq!(chart.interaction, crate::defaults::radial_interaction());
        chart.interaction.selected = Some(a);
        assert_eq!(chart.interaction.amount(a), 1.0);
        chart.slice_mut(a).unwrap().color = Color::from_rgb8(20, 120, 240);
        assert_eq!(chart.slices[1].color, Color::WHITE);
        assert!(chart.validate_rule().is_ok());
        chart.interaction.selected = Some(RadialTarget::detail(0));
        assert!(chart.validate_rule().is_err());
    }
    #[test]
    fn invalid_overrides_are_rejected_before_rendering() {
        let mut chart = RadialChart {
            slices: vec![RadialSlice::new("A", 1.0, Color::WHITE)],
            ..crate::defaults::radial_chart()
        };
        chart.slices[0].style = Some(RadialStyle {
            outer_corner: f32::NAN,
            ..crate::defaults::radial_style()
        });
        assert!(chart.validate_rule().is_err());
        chart.slices[0].style = None;
        chart.label_decimals = 7;
        assert!(chart.validate_rule().is_err());
    }
    fn split_chart() -> RadialChart {
        RadialChart {
            slices: vec![
                RadialSlice::new("A", 20.0, Color::WHITE),
                RadialSlice::new("B", 80.0, Color::WHITE),
            ],
            split: Some(RadialSplit {
                slice_index: 1,
                kind: RadialKind::Pie,
                children: vec![
                    RadialSlice::new("B1", 60.0, Color::WHITE),
                    RadialSlice::new("B2", 20.0, Color::WHITE),
                ],
            }),
            label_format: RadialLabelFormat::NameValuePercent,
            label_decimals: 0,
            value_suffix: " kg".into(),
            ..crate::defaults::radial_chart()
        }
    }
    fn texts(chart: &RadialChart) -> Vec<Option<&str>> {
        chart
            .slices
            .iter()
            .chain(chart.split.iter().flat_map(|s| s.children.iter()))
            .map(|s| s.text.as_deref())
            .collect()
    }
    fn texts_generated(chart: &RadialChart) -> Vec<bool> {
        chart
            .slices
            .iter()
            .chain(chart.split.iter().flat_map(|s| s.children.iter()))
            .map(|s| s.text_generated)
            .collect()
    }
    #[test]
    fn format_labels_writes_the_drawn_strings_at_edit_time() {
        let mut chart = split_chart();
        assert!(!chart.labels_have_text());
        chart.format_labels();
        assert!(chart.labels_have_text());
        // Detail percentages are of the detail subtotal.
        assert_eq!(
            texts(&chart),
            [
                Some("A\n20 kg (20%)"),
                Some("B\n80 kg (80%)"),
                Some("B1\n60 kg (75%)"),
                Some("B2\n20 kg (25%)"),
            ]
        );
        // Each text is today's lines joined, for every format.
        for format in [
            RadialLabelFormat::Name,
            RadialLabelFormat::Value,
            RadialLabelFormat::Percent,
            RadialLabelFormat::NamePercent,
            RadialLabelFormat::NameValue,
            RadialLabelFormat::ValuePercent,
            RadialLabelFormat::NameValuePercent,
        ] {
            chart.slices[0].label_format = Some(format);
            chart.format_labels();
            let lines = chart.label_lines(&chart.slices[0], 100.0);
            assert_eq!(chart.slices[0].text, Some(lines.join("\n")), "{format:?}");
            assert!(lines.len() <= 2);
        }
        // An edit is reflected only once the host writes the labels again.
        chart.slices[0].value = 30.0;
        chart.split.as_mut().unwrap().children[0].value = 50.0;
        chart.split.as_mut().unwrap().children[1].value = 20.0;
        chart.slices[1].value = 70.0;
        chart.slices[0].label_format = None;
        assert_eq!(chart.slices[0].text.as_deref(), Some("A\n20 kg (20%)"));
        chart.format_labels();
        assert_eq!(chart.slices[0].text.as_deref(), Some("A\n30 kg (30%)"));
        assert_eq!(
            chart.split.as_ref().unwrap().children[0].text.as_deref(),
            Some("B1\n50 kg (71%)")
        );
    }
    #[test]
    fn normalize_labels_fills_only_missing_texts() {
        let mut chart = split_chart();
        chart.slices[0].text = Some("Custom".into());
        chart.normalize_labels();
        assert_eq!(chart.slices[0].text.as_deref(), Some("Custom"));
        assert_eq!(chart.slices[1].text.as_deref(), Some("B\n80 kg (80%)"));
        // A hidden label or an empty slice needs no text.
        let mut hidden = split_chart();
        hidden.labels = RadialLabels::None;
        assert!(hidden.labels_have_text());
        let mut empty = split_chart();
        empty.split = None;
        empty.slices[0].value = 0.0;
        empty.slices[1].text = Some(String::new());
        assert!(empty.labels_have_text());
        // `format_labels` replaces a host's own text as well.
        chart.format_labels();
        assert_eq!(chart.slices[0].text.as_deref(), Some("A\n20 kg (20%)"));
    }
    #[test]
    fn regenerate_labels_rewrites_generated_texts_and_keeps_the_hosts() {
        let mut chart = split_chart();
        chart.normalize_labels();
        assert!(texts_generated(&chart).iter().all(|g| *g));
        // A host's own text, on the main circle and on the detail circle.
        chart.slices[0].set_text(Some("Mine".into()));
        chart.split.as_mut().unwrap().children[1].set_text(Some("Hers".into()));
        assert!(!chart.slices[0].text_generated);
        // A value edit changes the total: every generated percentage of
        // the ring is rewritten, the host's texts stay.
        chart.slices[1].value = 180.0;
        chart.regenerate_labels();
        assert_eq!(
            texts(&chart),
            [
                Some("Mine"),
                Some("B\n180 kg (90%)"),
                Some("B1\n60 kg (75%)"),
                Some("Hers"),
            ]
        );
        // A detail value changes the detail subtotal only.
        chart.split.as_mut().unwrap().children[0].value = 20.0;
        chart.regenerate_labels();
        assert_eq!(
            texts(&chart)[2],
            Some("B1\n20 kg (50%)"),
            "the detail children's percentages are of their subtotal"
        );
        // The format, the decimals and the suffix (trailing zeros are trimmed).
        chart.label_format = RadialLabelFormat::ValuePercent;
        chart.label_decimals = 1;
        chart.value_suffix = " t".into();
        chart.regenerate_labels();
        assert_eq!(
            texts(&chart),
            [
                Some("Mine"),
                Some("180 t (90%)"),
                Some("20 t (50%)"),
                Some("Hers"),
            ]
        );
        // A slice whose text was cleared gets its automatic label again.
        chart.slices[0].set_text(None);
        chart.regenerate_labels();
        assert_eq!(texts(&chart)[0], Some("20 t (10%)"));
        assert!(chart.slices[0].text_generated);
        // `normalize_labels` keeps a stale generated text; only
        // `regenerate_labels` rewrites it.
        chart.slices[1].value = 20.0;
        chart.normalize_labels();
        assert_eq!(texts(&chart)[1], Some("180 t (90%)"));
        chart.regenerate_labels();
        assert_eq!(texts(&chart)[1], Some("20 t (50%)"));
        // The explicit rewrite replaces the host's text and marks it.
        chart.format_labels();
        assert_eq!(texts(&chart)[3], Some("20 t (50%)"));
        assert!(texts_generated(&chart).iter().all(|g| *g));
    }
    #[cfg(feature = "serde")]
    #[test]
    fn the_generated_marker_is_additive_and_survives_a_save() {
        let mut chart = split_chart();
        chart.normalize_labels();
        chart.slices[0].set_text(Some("Mine".into()));
        let json = serde_json::to_value(&chart).unwrap();
        assert!(json["slices"][0].get("text_generated").is_none());
        assert_eq!(json["slices"][1]["text_generated"], true);
        let mut reopened: RadialChart = serde_json::from_value(json).unwrap();
        assert_eq!(reopened, chart);
        reopened.slices[1].value = 180.0;
        reopened.regenerate_labels();
        assert_eq!(
            texts(&reopened)[..2],
            [Some("Mine"), Some("B\n180 kg (90%)")]
        );
        // A document written before the marker reads every text as the
        // host's and re-serializes without the marker.
        let mut old = serde_json::to_value(&chart).unwrap();
        old["slices"][1]
            .as_object_mut()
            .unwrap()
            .remove("text_generated");
        let loaded: RadialChart = serde_json::from_value(old.clone()).unwrap();
        assert!(!loaded.slices[1].text_generated);
        let split = old["split"]["children"].as_array_mut().unwrap();
        for child in split {
            child.as_object_mut().unwrap().remove("text_generated");
        }
        let loaded: RadialChart = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(serde_json::to_value(&loaded).unwrap(), old);
    }
    #[test]
    fn label_text_keeps_two_lines_and_rejects_control_characters() {
        let mut chart = split_chart();
        chart.format_labels();
        assert!(chart.validate_rule().is_ok());
        for bad in [
            "a\nb\nc".to_string(),
            "a\rb".to_string(),
            "a\tb".to_string(),
            "x".repeat(401),
        ] {
            let mut c = chart.clone();
            c.slices[0].text = Some(bad.clone());
            assert!(c.validate_rule().is_err(), "{bad:?}");
            let mut c = chart.clone();
            c.split.as_mut().unwrap().children[1].text = Some(bad.clone());
            assert!(c.validate_rule().is_err(), "{bad:?}");
        }
        chart.slices[0].text = Some(format!("{}\n{}", "x".repeat(400), "y"));
        assert!(chart.validate_rule().is_ok());
        // The longest line the formatter writes fits.
        let mut largest = RadialChart {
            slices: vec![RadialSlice::new("A", f64::MAX, Color::WHITE)],
            label_format: RadialLabelFormat::ValuePercent,
            label_decimals: 6,
            value_suffix: "x".repeat(24),
            ..crate::defaults::radial_chart()
        };
        largest.format_labels();
        assert_eq!(largest.validate_rule(), Ok(()));
    }
    #[cfg(feature = "serde")]
    #[test]
    fn a_document_without_text_normalizes_to_the_strings_it_drew() {
        let mut chart = split_chart();
        let old = serde_json::to_value(&chart).unwrap();
        assert!(
            old["slices"][0].get("text").is_none(),
            "skipped when absent"
        );
        let mut loaded: RadialChart = serde_json::from_value(old).unwrap();
        assert_eq!(loaded, chart);
        loaded.normalize_labels();
        // The strings `label_lines` produced at draw time before `text`:
        // main slices of the total 100, detail children of their 80.
        let slices = chart
            .slices
            .iter()
            .chain(chart.split.as_ref().unwrap().children.iter());
        for ((slice, total), text) in slices.zip([100.0, 100.0, 80.0, 80.0]).zip(texts(&loaded)) {
            let drawn = chart.label_lines(slice, total).join("\n");
            assert_eq!(text, Some(drawn.as_str()));
        }
        chart.format_labels();
        assert_eq!(loaded, chart);
        let json = serde_json::to_string(&chart).unwrap();
        assert!(json.contains("\"text\":\"A\\n20 kg (20%)\""), "{json}");
        assert_eq!(serde_json::from_str::<RadialChart>(&json).unwrap(), chart);
    }
    #[test]
    fn the_title_is_the_shared_chart_title_positioned_by_decorations() {
        let mut chart = split_chart();
        assert_eq!(chart.chart_title, None);
        chart.set_title_text("Plain");
        let plain = chart.resolved_title();
        assert_eq!(
            plain,
            crate::config::ChartTitleOptions::from_legacy_plain(
                "Plain",
                &chart.font_family,
                chart.font_size,
                chart.label_color
            )
        );
        assert_eq!(plain.text.font_size, chart.font_size * 1.5);
        assert_eq!(chart.validate_rule(), Ok(()));
        assert_eq!(chart.chart_title, Some(plain.clone()));
        // A new text keeps the title's visibility; an empty one removes it.
        chart.chart_title.as_mut().unwrap().visible = false;
        chart.set_title_text("Other");
        let other = chart.chart_title.clone().unwrap();
        assert!(!other.visible);
        assert_eq!(other.text.segments.len(), 5);
        assert_eq!(other.text.font_size, plain.text.font_size);
        let mut cleared = chart.clone();
        cleared.set_title_text("");
        assert_eq!(cleared.chart_title, None);
        chart.chart_title = Some(plain);
        for edit in [
            |t: &mut crate::config::ChartTitleOptions| t.offset_x = 4.0,
            |t: &mut crate::config::ChartTitleOptions| t.offset_y = -1.0,
            |t: &mut crate::config::ChartTitleOptions| t.top_margin = 30.0,
        ] {
            let mut moved = chart.clone();
            edit(moved.chart_title.as_mut().unwrap());
            assert!(
                moved.validate_rule().is_err(),
                "the position lives in decorations"
            );
        }
        let mut big = chart.clone();
        big.chart_title.as_mut().unwrap().text.font_size = 161.0;
        assert!(big.validate_rule().is_err());
    }
    #[cfg(feature = "serde")]
    #[test]
    fn the_title_keeps_the_bounded_wire_form() {
        let mut chart = split_chart();
        chart.set_title_text("T");
        let json = serde_json::to_value(&chart).unwrap();
        let title = json["chart_title"].as_object().unwrap();
        assert_eq!(title.len(), 2, "no offsets or band are written");
        // In the bounded title's order.
        let text = serde_json::to_string(&chart).unwrap();
        assert!(
            text.contains("\"chart_title\":{\"visible\":true,\"text\":{"),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<RadialChart>(&text).unwrap(), chart);
        // Offsets and a band in a document are not the chart's: they read as 0.
        let mut placed = json.clone();
        placed["chart_title"]["offset_x"] = 9.0.into();
        placed["chart_title"]["top_margin"] = 40.0.into();
        let read: RadialChart = serde_json::from_value(placed).unwrap();
        assert_eq!(read.chart_title, chart.chart_title);
        let mut none = json;
        none["chart_title"] = serde_json::Value::Null;
        assert_eq!(
            serde_json::from_value::<RadialChart>(none)
                .unwrap()
                .chart_title,
            None
        );
    }
    #[cfg(feature = "serde")]
    #[test]
    fn editing_options_roundtrip_and_old_snapshots_default() {
        let mut chart = RadialChart {
            slices: vec![RadialSlice::new("A", 1.0, Color::WHITE)],
            ..crate::defaults::radial_chart()
        };
        chart.style.outer_corner = 0.05;
        chart.style.material = Material::SatinMetal;
        chart.slices[0].label_format = Some(RadialLabelFormat::Value);
        chart.interaction.selected = Some(RadialTarget::main(0));
        let json = serde_json::to_value(&chart).unwrap();
        assert_eq!(
            serde_json::from_value::<RadialChart>(json.clone()).unwrap(),
            chart
        );
        let mut old = json;
        for key in [
            "label_format",
            "label_decimals",
            "value_suffix",
            "interaction",
        ] {
            old.as_object_mut().unwrap().remove(key);
        }
        for key in ["style", "labels", "label_format", "label_color"] {
            old["slices"][0].as_object_mut().unwrap().remove(key);
        }
        old["style"].as_object_mut().unwrap().remove("outer_corner");
        let restored: RadialChart = serde_json::from_value(old).unwrap();
        assert_eq!(restored.style.outer_corner, 0.0);
        assert_eq!(restored.label_format, RadialLabelFormat::NamePercent);
        assert_eq!(restored.label_decimals, 1);
    }
}
