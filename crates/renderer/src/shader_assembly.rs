//! Assembly of WGSL modules from fragment files.
//!
//! WGSL has no `import`. A block of WGSL that several shaders need lives in
//! one fragment file under `src/data_render/common/` (or, for the layered
//! vector and pick shaders, next to them), and every module that needs it is
//! declared with `assembled!`: the fragments' texts in order, each an
//! `include_str!` of its file, next to the list of fragment names. The
//! binary holds each fragment's text once, however many modules splice it
//! (#620); `Assembled::source` joins the parts with one newline when a
//! module is created, which happens once per shader module, lazily. There is
//! no other templating; the fragment list is the module's identity.
//!
//! `MODULES` names every assembled module with its source and fragments, so
//! a test can parse and validate each one without a GPU, compare the
//! fragments two modules splice, and the integration tests can read the
//! source a pipeline compiles.
//!
//! A module that places data is assembled twice, by `assembled_by_set!`
//! (#299): basic, without the code only some charts need, and full
//! (`AssemblySet`). `MODULES_BY_SET` names those.

/// The files' contents joined with one newline, a `&'static str` built by
/// `concat!`: the form every module took before #620, kept for the tests
/// that compare with it. Each argument is a path relative to the renderer's
/// `src/` directory.
#[cfg(test)]
macro_rules! wgsl_module {
    ($first:literal $(, $rest:literal)* $(,)?) => {
        concat!(
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $first))
            $(, "\n", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $rest)))*
        )
    };
}
#[cfg(test)]
pub(crate) use wgsl_module;

/// One assembled module: the WGSL source a pipeline compiles and the fragment
/// files it is spliced from, in order, relative to the renderer's `src/`.
#[derive(Clone, Copy, Debug)]
pub struct Assembled {
    /// The fragment files, in assembly order. Read by the renderer's
    /// tests, which check each module's fragment list.
    #[cfg_attr(not(any(test, feature = "test-internals")), allow(dead_code))]
    pub fragments: &'static [&'static str],
    /// Each fragment's text, in the same order: a reference to the one
    /// `static` that holds that file's text ([`fragment_ref`]), found at
    /// compile time: a file missing from the table fails the build. A
    /// fragment no compiled module splices is left out of the binary by the
    /// linker, so a build without a feature carries none of its WGSL.
    pub texts: &'static [&'static &'static str],
}

/// Whether this build has every series kind's modules (#620). The WGSL
/// contract tests of those modules (fragments, entries, constants, struct
/// layouts) read their text, so they check it only when all are compiled
/// in, as with the default features.
#[cfg(test)]
pub(crate) const EVERY_MODULE_COMPILED: bool = cfg!(all(
    feature = "bar",
    feature = "field",
    feature = "three_d",
    feature = "molecule",
    feature = "vector",
    feature = "polygon",
    feature = "ternary"
));

impl Assembled {
    /// A module of a feature this build leaves out (#620): no fragment and
    /// an empty source, so none of its WGSL is in the binary. A module
    /// constant takes this form with `if cfg!(feature = ...)`; a build
    /// without the feature never creates a pipeline from it, which
    /// `tests/minimal_features.rs` checks for the paths every chart takes.
    pub const COMPILED_OUT: Self = Self {
        fragments: &[],
        texts: &[],
    };

    /// The WGSL source a pipeline compiles: the fragments' texts joined
    /// with one newline, as `concat!` joined them before #620.
    pub fn source(&self) -> String {
        let mut source = String::new();
        for (i, text) in self.texts.iter().enumerate() {
            if i > 0 {
                source.push('\n');
            }
            source.push_str(text);
        }
        source
    }

    /// Whether `text` is this module's [`Self::source`], compared fragment
    /// by fragment without joining.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn is_source(&self, text: &str) -> bool {
        let mut rest = text;
        for (i, fragment) in self.texts.iter().enumerate() {
            if i > 0 {
                match rest.strip_prefix('\n') {
                    Some(after) => rest = after,
                    None => return false,
                }
            }
            match rest.strip_prefix(**fragment) {
                Some(after) => rest = after,
                None => return false,
            }
        }
        rest.is_empty()
    }
}

/// The fragment table from a list of fragment files: their paths
/// (`FRAGMENT_PATHS`) and [`fragment_ref`], which holds each file's text
/// in a `static` of its own, read once with `include_str!`.
macro_rules! fragment_table {
    ($($path:literal),+ $(,)?) => {
        /// The fragment files, in table order, for [`fragment_index`].
        const FRAGMENT_PATHS: [&str; FRAGMENT_COUNT] = [$($path),+];

        /// The `static` that holds the text of the fragment file `path`,
        /// or an empty text for a path the table does not list (which
        /// `assembled!` refuses at compile time). Evaluated at compile
        /// time only: a module refers to each of its fragments' statics,
        /// so the binary holds each text once, however many modules
        /// splice it, and only when a module that splices it is linked
        /// in (#620).
        pub const fn fragment_ref(path: &str) -> &'static &'static str {
            $(
                if str_eq(path, $path) {
                    static TEXT: &str =
                        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $path));
                    return &TEXT;
                }
            )+
            &""
        }
    };
}

/// How many fragment files the table lists.
pub const FRAGMENT_COUNT: usize = 164;

// Every fragment file a module can splice. Each text is a `static` of its
// own ([`fragment_ref`]), so the binary holds it once, however many modules
// splice it and however many codegen units name them, and only when some
// linked module splices it (#620). A test checks that every listed file is
// spliced by some module.
fragment_table!(
    "annotation_marks.wgsl",
    "contour_anchor.wgsl",
    "contour_label.wgsl",
    "data_render/bar_columnar.wgsl",
    "data_render/bar_emit.wgsl",
    "data_render/bar_entry.wgsl",
    "data_render/bar_letter_entry.wgsl",
    "data_render/cartoon/cartoon_entry.wgsl",
    "data_render/cartoon/cartoon_input.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/arc_walk.wgsl",
    "data_render/common/area_coverage.wgsl",
    "data_render/common/area_piece.wgsl",
    "data_render/common/arrow.wgsl",
    "data_render/common/axis_cuts.wgsl",
    "data_render/common/axis_cuts_basic.wgsl",
    "data_render/common/axis_scale.wgsl",
    "data_render/common/axis_scale_basic.wgsl",
    "data_render/common/bar_errors.wgsl",
    "data_render/common/bar_errors_entry.wgsl",
    "data_render/common/bounded_shading.wgsl",
    "data_render/common/box_plot.wgsl",
    "data_render/common/box_plot_entry.wgsl",
    "data_render/common/category_bars.wgsl",
    "data_render/common/category_bars_entry.wgsl",
    "data_render/common/category_jitter.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/contour_label_box.wgsl",
    "data_render/common/dash_pattern.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/depth_cue.wgsl",
    "data_render/common/errorbar_segment.wgsl",
    "data_render/common/field_grid.wgsl",
    "data_render/common/field_paint.wgsl",
    "data_render/common/field_polar.wgsl",
    "data_render/common/field_polar_basic.wgsl",
    "data_render/common/fill_pattern.wgsl",
    "data_render/common/genomic.wgsl",
    "data_render/common/genomic_draw_binding.wgsl",
    "data_render/common/grid_pair.wgsl",
    "data_render/common/highlight_rows.wgsl",
    "data_render/common/hex_lattice_check.wgsl",
    "data_render/common/label_quad.wgsl",
    "data_render/common/line_step.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/map_label_types.wgsl",
    "data_render/common/map_tile.wgsl",
    "data_render/common/map_values.wgsl",
    "data_render/common/map_values_off.wgsl",
    "data_render/common/marker.wgsl",
    "data_render/common/marker_emit.wgsl",
    "data_render/common/material.wgsl",
    "data_render/common/mercator.wgsl",
    "data_render/common/mercator_basic.wgsl",
    "data_render/common/path_arrow.wgsl",
    "data_render/common/polar.wgsl",
    "data_render/common/polar_basic.wgsl",
    "data_render/common/polygon_params.wgsl",
    "data_render/common/polygon_pick.wgsl",
    "data_render/common/probability.wgsl",
    "data_render/common/probability_basic.wgsl",
    "data_render/common/project_3d.wgsl",
    "data_render/common/projection.wgsl",
    "data_render/common/radial_sector.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/range_bars.wgsl",
    "data_render/common/range_bars_entry.wgsl",
    "data_render/common/range_bars_polar.wgsl",
    "data_render/common/range_bars_polar_entry.wgsl",
    "data_render/common/range_links.wgsl",
    "data_render/common/range_place.wgsl",
    "data_render/common/range_place_genomic.wgsl",
    "data_render/common/ribbon.wgsl",
    "data_render/common/ribbon_entry.wgsl",
    "data_render/common/ribbon_place.wgsl",
    "data_render/common/ribbon_place_genomic.wgsl",
    "data_render/common/ribbon_place_flow.wgsl",
    "data_render/common/sample_validity.wgsl",
    "data_render/common/selection_rows.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/solid_clip.wgsl",
    "data_render/common/style.wgsl",
    "data_render/common/transform.wgsl",
    "data_render/common/value_label.wgsl",
    "data_render/common/vector_emit.wgsl",
    "data_render/common/view_depth.wgsl",
    "data_render/common/violin.wgsl",
    "data_render/common/violin_entry.wgsl",
    "data_render/errorbar_columnar.wgsl",
    "data_render/errorbar_emit.wgsl",
    "data_render/errorbar_entry.wgsl",
    "data_render/field_columnar.wgsl",
    "data_render/fish.wgsl",
    "data_render/field_entry.wgsl",
    "data_render/field_emit.wgsl",
    "data_render/lighting/lighting_depth_multi.wgsl",
    "data_render/lighting/lighting_depth_single.wgsl",
    "data_render/lighting/lighting_post.wgsl",
    "data_render/line_arc.wgsl",
    "data_render/line_arc_genomic.wgsl",
    "data_render/line_columnar.wgsl",
    "data_render/line_emit.wgsl",
    "data_render/line_entry.wgsl",
    "data_render/line_genomic_entry.wgsl",
    "data_render/molecule/molecule_element.wgsl",
    "data_render/molecule/molecule_entry.wgsl",
    "data_render/molecule/molecule_input.wgsl",
    "data_render/molecule/molecule_shared.wgsl",
    "data_render/monotonic_highlight_entry.wgsl",
    "data_render/monotonic_stroke_entry.wgsl",
    "data_render/parallel_columnar.wgsl",
    "data_render/polygon.wgsl",
    "data_render/scatter_columnar.wgsl",
    "data_render/scatter_emit.wgsl",
    "data_render/scatter_entry.wgsl",
    "data_render/scatter_genomic_entry.wgsl",
    "data_render/scatter_genomic_highlight_entry.wgsl",
    "data_render/scatter_highlight_entry.wgsl",
    "data_render/scatter_highlight_input.wgsl",
    "data_render/surface_mesh/surface_entry.wgsl",
    "data_render/surface_mesh/surface_input_grid.wgsl",
    "data_render/surface_mesh/surface_input_mesh.wgsl",
    "data_render/surface_mesh/surface_params.wgsl",
    "data_render/ternary_region.wgsl",
    "data_render/tree_columnar.wgsl",
    "data_render/tile_matrix/tile_entry.wgsl",
    "data_render/tile_matrix/tile_input.wgsl",
    "data_render/tri_mesh/mesh_entry.wgsl",
    "data_render/tri_mesh/mesh_floor.wgsl",
    "data_render/tri_mesh/mesh_input.wgsl",
    "data_render/vector/edge_entry.wgsl",
    "data_render/vector/project_box3d.wgsl",
    "data_render/vector/project_cartesian2d.wgsl",
    "data_render/vector/vector_entry.wgsl",
    "data_render/vector/vector_entry_3d.wgsl",
    "data_render/vector/vector_input_common.wgsl",
    "data_render/vector/vector_input_edges.wgsl",
    "data_render/vector/vector_input_grid.wgsl",
    "data_render/vector/vector_input_path.wgsl",
    "data_render/vector/vector_input_points.wgsl",
    "gpu_errorbar.wgsl",
    "gpu_pick/area.wgsl",
    "gpu_pick/category_place.wgsl",
    "gpu_pick/core.wgsl",
    "gpu_pick/errorbar.wgsl",
    "gpu_pick/exact_entry.wgsl",
    "gpu_pick/gate_entries.wgsl",
    "gpu_pick/line.wgsl",
    "gpu_pick/marker.wgsl",
    "gpu_pick/nearest_entry.wgsl",
    "gpu_pick/nearest_project_2d.wgsl",
    "gpu_pick/nearest_project_3d.wgsl",
    "gpu_pick/nearest_project_bond_3d.wgsl",
    "gpu_pick/nearest_project_genomic.wgsl",
    "gpu_pick/no_line.wgsl",
    "gpu_pick/no_scatter.wgsl",
    "gpu_pick/region_entry.wgsl",
    "gpu_pick/vector.wgsl",
    "map.wgsl",
    "map_label.wgsl",
    "map_label_place.wgsl",
    "radial.wgsl",
    "radial_pick.wgsl",
);

/// The index of the fragment file `path` in the table, or the table's
/// length when it is not listed. Evaluated at compile time by `assembled!`,
/// which fails the build for a path that is not listed.
pub const fn fragment_index(path: &str) -> usize {
    let mut i = 0;
    while i < FRAGMENT_COUNT {
        if str_eq(FRAGMENT_PATHS[i], path) {
            return i;
        }
        i += 1;
    }
    FRAGMENT_COUNT
}

/// `a == b`, usable in a constant.
const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// An [`Assembled`] module from one literal list of fragment files: the
/// source is the listed fragments joined ([`Assembled::source`]), so the
/// source and the names it is built from cannot disagree.
macro_rules! assembled {
    ($($fragment:literal),+ $(,)?) => {
        $crate::shader_assembly::Assembled {
            fragments: &[$($fragment),+],
            texts: &[$({
                const _: () = assert!(
                    $crate::shader_assembly::fragment_index($fragment)
                        < $crate::shader_assembly::FRAGMENT_COUNT,
                    "a WGSL fragment of this module is not in the fragment table"
                );
                const TEXT: &'static &'static str =
                    $crate::shader_assembly::fragment_ref($fragment);
                TEXT
            }),+],
        }
    };
}
pub(crate) use assembled;

/// Which shader set a renderer compiles its data modules from (#299).
///
/// Three features cost every data pipeline most of its compile time in a
/// browser and are used by few charts: the cut remap of a broken axis
/// (#200), a probability scale (#209) and polar coordinates. A renderer
/// compiles its data modules without them, [`Self::Basic`], until it is
/// first handed a chart that uses one, and with every feature,
/// [`Self::Full`], from then on; such a chart is never drawn or picked
/// through a basic module. Inside the full set the Web Mercator placement
/// (#699) is compiled only once a chart has a Web Mercator axis
/// (`AssemblySet`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShaderSet {
    /// The basic twins: no chart with an axis break, a probability axis,
    /// a Web Mercator axis or polar coordinates has been seen.
    #[default]
    Basic,
    /// Every feature.
    Full,
}

/// Which of its three assemblies a data module is compiled from (#299):
/// the renderer's side of [`ShaderSet`].
///
/// Every module that places data is assembled three times from one
/// fragment list (`assembled_by_set!`): [`Self::Mercator`] with every
/// fragment that holds a feature's code, [`Self::Full`] with all of them
/// but the Web Mercator placement (`mercator.wgsl`, #699), whose basic
/// twin it splices instead, and [`Self::Basic`] with the basic twins of
/// all of them (`SET_FRAGMENTS`), which have the same signatures and none
/// of the code. The Web Mercator placement is inlined at every call site
/// of an axis position, so it costs each pipeline of the set that holds
/// it, whether or not a chart has such an axis; a renderer moves to
/// [`Self::Mercator`] only for a chart that has one.
///
/// A renderer compiles the basic modules until it is first handed a chart
/// with an axis break, a probability axis, a Web Mercator axis or polar
/// coordinates, then the full or the Mercator modules
/// (`Renderer::admit_shaders`), and never goes back: the sets are ordered,
/// each holding everything the one before it does. A chart is never drawn
/// or picked through a set below the one it needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssemblySet {
    /// The basic twins.
    #[default]
    Basic,
    /// Every feature but the Web Mercator placement.
    Full,
    /// Every feature.
    Mercator,
}

impl AssemblySet {
    /// The public name of this set: [`ShaderSet::Full`] for both sets that
    /// hold the full features.
    pub fn public(self) -> ShaderSet {
        match self {
            AssemblySet::Basic => ShaderSet::Basic,
            AssemblySet::Full | AssemblySet::Mercator => ShaderSet::Full,
        }
    }
}

impl From<ShaderSet> for AssemblySet {
    /// A host that asks for [`ShaderSet::Full`] asks for every feature, so
    /// a chart with a Web Mercator axis never makes its renderer compile
    /// again.
    fn from(set: ShaderSet) -> Self {
        match set {
            ShaderSet::Basic => AssemblySet::Basic,
            ShaderSet::Full => AssemblySet::Mercator,
        }
    }
}

/// The fragments the two sets differ in, as `(basic, full)` pairs: the
/// full fragment holds a feature's code and its basic twin the same
/// signatures without it. The first four go where a module's list says
/// `variant`, in this order; the last where it says `field_polar`, in the
/// modules that splice `field_grid.wgsl`.
#[cfg(any(test, feature = "test-internals"))]
pub const SET_FRAGMENTS: &[(&str, &str)] = &[
    // The cut remap of a broken axis (#200).
    (
        "data_render/common/axis_cuts_basic.wgsl",
        "data_render/common/axis_cuts.wgsl",
    ),
    // A probability scale (#209).
    (
        "data_render/common/probability_basic.wgsl",
        "data_render/common/probability.wgsl",
    ),
    // The Web Mercator placement (#699), in the Mercator set alone: the
    // full set splices its basic twin too (`AssemblySet::Full`).
    (
        "data_render/common/mercator_basic.wgsl",
        "data_render/common/mercator.wgsl",
    ),
    // Where a value sits on its axis: linear and logarithmic in both, and
    // the two above in the full one.
    (
        "data_render/common/axis_scale_basic.wgsl",
        "data_render/common/axis_scale.wgsl",
    ),
    // Polar coordinates (`Config.polar`).
    (
        "data_render/common/polar_basic.wgsl",
        "data_render/common/polar.wgsl",
    ),
    // The polar half of the field grid's cell lookup (#208).
    (
        "data_render/common/field_polar_basic.wgsl",
        "data_render/common/field_polar.wgsl",
    ),
];

/// One module assembled three times from the same fragment list, apart
/// from the fragments of [`SET_FRAGMENTS`] ([`AssemblySet`]).
#[derive(Clone, Copy, Debug)]
pub struct AssembledBySet {
    /// With the basic twins.
    pub basic: Assembled,
    /// With the full fragments, but the Web Mercator placement's basic
    /// twin.
    pub full: Assembled,
    /// With every full fragment.
    pub mercator: Assembled,
}

impl AssembledBySet {
    /// [`Assembled::COMPILED_OUT`] in each set.
    pub const COMPILED_OUT: Self = Self {
        basic: Assembled::COMPILED_OUT,
        full: Assembled::COMPILED_OUT,
        mercator: Assembled::COMPILED_OUT,
    };

    /// The assembly for `set`.
    pub const fn of(&self, set: AssemblySet) -> Assembled {
        match set {
            AssemblySet::Basic => self.basic,
            AssemblySet::Full => self.full,
            AssemblySet::Mercator => self.mercator,
        }
    }
}

/// An [`AssembledBySet`] from one literal list of fragment files, with
/// the word `set` where the axis and polar fragments go and the word
/// `field_polar` after `field_grid.wgsl`: [`assembled!`] over the list with
/// the basic fragments of [`SET_FRAGMENTS`] there, again with the full
/// ones but the Web Mercator placement's basic twin, and again with every
/// full one, so the three modules cannot differ in anything else.
macro_rules! assembled_by_set {
    ($($list:tt)+) => {
        $crate::shader_assembly::assembled_by_set_step!([] [] [] $($list)+)
    };
}
pub(crate) use assembled_by_set;

/// [`assembled_by_set!`], one list entry at a time: the basic, the full
/// and the Mercator list so far, then the entries left.
macro_rules! assembled_by_set_step {
    ([$($basic:literal,)*] [$($full:literal,)*] [$($merc:literal,)*]) => {
        $crate::shader_assembly::AssembledBySet {
            basic: $crate::shader_assembly::assembled!($($basic),*),
            full: $crate::shader_assembly::assembled!($($full),*),
            mercator: $crate::shader_assembly::assembled!($($merc),*),
        }
    };
    ([$($basic:literal,)*] [$($full:literal,)*] [$($merc:literal,)*] set $(, $($rest:tt)*)?) => {
        $crate::shader_assembly::assembled_by_set_step!(
            [
                $($basic,)*
                "data_render/common/axis_cuts_basic.wgsl",
                "data_render/common/probability_basic.wgsl",
                "data_render/common/mercator_basic.wgsl",
                "data_render/common/axis_scale_basic.wgsl",
                "data_render/common/polar_basic.wgsl",
            ]
            [
                $($full,)*
                "data_render/common/axis_cuts.wgsl",
                "data_render/common/probability.wgsl",
                "data_render/common/mercator_basic.wgsl",
                "data_render/common/axis_scale.wgsl",
                "data_render/common/polar.wgsl",
            ]
            [
                $($merc,)*
                "data_render/common/axis_cuts.wgsl",
                "data_render/common/probability.wgsl",
                "data_render/common/mercator.wgsl",
                "data_render/common/axis_scale.wgsl",
                "data_render/common/polar.wgsl",
            ]
            $($($rest)*)?
        )
    };
    ([$($basic:literal,)*] [$($full:literal,)*] [$($merc:literal,)*] field_polar $(, $($rest:tt)*)?) => {
        $crate::shader_assembly::assembled_by_set_step!(
            [$($basic,)* "data_render/common/field_polar_basic.wgsl",]
            [$($full,)* "data_render/common/field_polar.wgsl",]
            [$($merc,)* "data_render/common/field_polar.wgsl",]
            $($($rest)*)?
        )
    };
    ([$($basic:literal,)*] [$($full:literal,)*] [$($merc:literal,)*] $fragment:literal $(, $($rest:tt)*)?) => {
        $crate::shader_assembly::assembled_by_set_step!(
            [$($basic,)* $fragment,]
            [$($full,)* $fragment,]
            [$($merc,)* $fragment,]
            $($($rest)*)?
        )
    };
}
pub(crate) use assembled_by_set_step;

/// Every assembled module, by name: the source each pipeline compiles and
/// its fragments.
#[cfg(any(test, feature = "test-internals"))]
pub const MODULES: &[(&str, Assembled)] = &[
    ("scatter", crate::data_render::SCATTER_SHADER),
    #[cfg(feature = "genomic")]
    (
        "scatter_genomic",
        crate::data_render::SCATTER_GENOMIC_SHADER_BY_SET.mercator,
    ),
    (
        "scatter_emit",
        crate::data_render::SCATTER_EMIT_SHADER_BY_SET.mercator,
    ),
    (
        "scatter_highlight",
        crate::data_render::SCATTER_HIGHLIGHT_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "genomic")]
    (
        "scatter_genomic_highlight",
        crate::data_render::SCATTER_GENOMIC_HIGHLIGHT_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "monotonic")]
    (
        "monotonic_highlight",
        crate::data_render::MONOTONIC_HIGHLIGHT_SHADER_BY_SET.mercator,
    ),
    ("line", crate::data_render::LINE_SHADER),
    #[cfg(feature = "genomic")]
    (
        "line_genomic",
        crate::data_render::LINE_GENOMIC_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "hierarchy")]
    ("tree", crate::data_render::TREE_SHADER_BY_SET.mercator),
    (
        "line_emit",
        crate::data_render::LINE_EMIT_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "genomic")]
    (
        "bar_range_genomic",
        crate::data_render::RANGE_BAR_GENOMIC_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "bar")]
    (
        "bar_range_polar",
        crate::data_render::RANGE_BAR_POLAR_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "genomic")]
    (
        "bar_range_polar_genomic",
        crate::data_render::RANGE_BAR_POLAR_GENOMIC_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "ribbon")]
    (
        "ribbon",
        crate::data_render::ribbon::RIBBON_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "ribbon")]
    (
        "ribbon_flow",
        crate::data_render::ribbon::RIBBON_FLOW_SHADER_BY_SET.mercator,
    ),
    #[cfg(all(feature = "ribbon", feature = "genomic"))]
    (
        "ribbon_genomic",
        crate::data_render::ribbon::RIBBON_GENOMIC_SHADER_BY_SET.mercator,
    ),
    ("errorbar", crate::data_render::ERRORBAR_SHADER),
    (
        "errorbar_emit",
        crate::data_render::ERRORBAR_EMIT_SHADER_BY_SET.mercator,
    ),
    #[cfg(any(feature = "bar", feature = "radial"))]
    ("bar", crate::data_render::BAR_SHADER),
    #[cfg(feature = "bar")]
    (
        "bar_emit",
        crate::data_render::BAR_EMIT_SHADER_BY_SET.mercator,
    ),
    #[cfg(all(feature = "bar", feature = "sequence"))]
    ("bar_letter", crate::data_render::BAR_LETTER_SHADER),
    #[cfg(feature = "field")]
    ("field", crate::data_render::FIELD_SHADER),
    #[cfg(feature = "field")]
    (
        "field_emit",
        crate::data_render::FIELD_EMIT_SHADER_BY_SET.mercator,
    ),
    ("tri_mesh", crate::data_render::tri_mesh::TRI_MESH_SHADER),
    #[cfg(feature = "polygon")]
    ("polygon", crate::data_render::polygon::POLYGON_SHADER),
    #[cfg(feature = "hierarchy")]
    (
        "fish",
        crate::data_render::polygon::FISH_SHADER_BY_SET.mercator,
    ),
    #[cfg(feature = "tile_matrix")]
    (
        "tile_matrix",
        crate::data_render::tile_matrix::TILE_MATRIX_SHADER,
    ),
    #[cfg(feature = "three_d")]
    ("surface", crate::data_render::surface_mesh::SURFACE_SHADER),
    #[cfg(feature = "three_d")]
    (
        "tri_surface",
        crate::data_render::surface_mesh::TRI_SURFACE_SHADER,
    ),
    #[cfg(feature = "molecule")]
    ("molecule", crate::data_render::molecule::MOLECULE_SHADER),
    #[cfg(feature = "molecule")]
    ("cartoon", crate::data_render::cartoon::CARTOON_SHADER),
    #[cfg(feature = "three_d")]
    (
        "lighting",
        crate::data_render::lighting::LIGHTING_SHADER_SINGLE,
    ),
    #[cfg(feature = "three_d")]
    (
        "lighting_msaa",
        crate::data_render::lighting::LIGHTING_SHADER_MULTI,
    ),
    ("line_arc", crate::data_render::line_arc::LINE_ARC_SHADER),
    #[cfg(feature = "field")]
    ("contour_anchor", crate::gpu_contour::CONTOUR_ANCHOR_SHADER),
    #[cfg(feature = "field")]
    ("contour_label", crate::gpu_contour::CONTOUR_LABEL_SHADER),
    ("errorbar_fit", crate::gpu_extent::ERRORBAR_FIT_SHADER),
    (
        "hex_lattice",
        crate::data_render::hex_lattice::HEX_LATTICE_SHADER,
    ),
    ("map", crate::map::MAP_SHADER),
    ("map_label", crate::map::MAP_LABEL_SHADER),
    ("map_values", crate::map::MAP_VALUES_SHADER),
    ("map_label_values", crate::map::MAP_LABEL_VALUES_SHADER),
    ("map_label_place", crate::map::MAP_LABEL_PLACE_SHADER),
    (
        "annotation_marks",
        crate::annotation_marks::ANNOTATION_MARKS_SHADER,
    ),
    ("radial", crate::radial::RADIAL_SHADER),
    ("radial_pick", crate::radial::RADIAL_PICK_SHADER),
    #[cfg(feature = "vector")]
    (
        "vector_points",
        crate::data_render::vector::VECTOR_POINTS_SHADER,
    ),
    #[cfg(feature = "vector")]
    (
        "vector_grid",
        crate::data_render::vector::VECTOR_GRID_SHADER,
    ),
    #[cfg(feature = "vector")]
    (
        "vector_path",
        crate::data_render::vector::VECTOR_PATH_SHADER,
    ),
    #[cfg(feature = "network")]
    (
        "vector_edges",
        crate::data_render::vector::VECTOR_EDGES_SHADER,
    ),
    ("pick_gate", crate::gpu_pick::PickShader::Gate.assembled()),
    (
        "pick_marker",
        crate::gpu_pick::PickShader::Marker.assembled(),
    ),
    (
        "pick_marker_line",
        crate::gpu_pick::PickShader::MarkerLine.assembled(),
    ),
    ("pick_line", crate::gpu_pick::PickShader::Line.assembled()),
    (
        "pick_vector",
        crate::gpu_pick::PickShader::Vector.assembled(),
    ),
    (
        "pick_nearest",
        crate::gpu_pick::NEAREST_PICK_MODULE.1.mercator,
    ),
    (
        "pick_nearest_3d",
        crate::gpu_pick::NEAREST_PICK_3D_MODULE.1.mercator,
    ),
    (
        "pick_nearest_bond_3d",
        crate::gpu_pick::NEAREST_PICK_BOND_3D_MODULE.1.mercator,
    ),
    #[cfg(feature = "genomic")]
    (
        "pick_nearest_genomic",
        crate::gpu_pick::NEAREST_PICK_GENOMIC_MODULE.1.mercator,
    ),
    #[cfg(feature = "region_select")]
    (
        "pick_select_region",
        crate::gpu_pick::REGION_SELECT_MODULE.1.mercator,
    ),
    #[cfg(all(feature = "region_select", feature = "genomic"))]
    (
        "pick_select_region_genomic",
        crate::gpu_pick::REGION_SELECT_GENOMIC_MODULE.1.mercator,
    ),
];

/// Every module assembled by variant ([`AssembledBySet`], #299), by
/// name: the modules that splice `projection.wgsl`. [`MODULES`] lists the
/// full assembly of each under the same name where it has one.
#[cfg(any(test, feature = "test-internals", target_arch = "wasm32"))]
pub const MODULES_BY_SET: &[(&str, AssembledBySet)] = &[
    ("scatter", crate::data_render::SCATTER_SHADER_BY_SET),
    #[cfg(feature = "genomic")]
    (
        "scatter_genomic",
        crate::data_render::SCATTER_GENOMIC_SHADER_BY_SET,
    ),
    (
        "scatter_emit",
        crate::data_render::SCATTER_EMIT_SHADER_BY_SET,
    ),
    (
        "scatter_highlight",
        crate::data_render::SCATTER_HIGHLIGHT_SHADER_BY_SET,
    ),
    #[cfg(feature = "genomic")]
    (
        "scatter_genomic_highlight",
        crate::data_render::SCATTER_GENOMIC_HIGHLIGHT_SHADER_BY_SET,
    ),
    #[cfg(feature = "monotonic")]
    (
        "monotonic_highlight",
        crate::data_render::MONOTONIC_HIGHLIGHT_SHADER_BY_SET,
    ),
    #[cfg(feature = "hierarchy")]
    ("tree", crate::data_render::TREE_SHADER_BY_SET),
    ("line", crate::data_render::LINE_SHADER_BY_SET),
    #[cfg(feature = "genomic")]
    (
        "line_genomic",
        crate::data_render::LINE_GENOMIC_SHADER_BY_SET,
    ),
    ("line_emit", crate::data_render::LINE_EMIT_SHADER_BY_SET),
    #[cfg(feature = "genomic")]
    (
        "bar_range_genomic",
        crate::data_render::RANGE_BAR_GENOMIC_SHADER_BY_SET,
    ),
    #[cfg(feature = "bar")]
    (
        "bar_range_polar",
        crate::data_render::RANGE_BAR_POLAR_SHADER_BY_SET,
    ),
    #[cfg(feature = "genomic")]
    (
        "bar_range_polar_genomic",
        crate::data_render::RANGE_BAR_POLAR_GENOMIC_SHADER_BY_SET,
    ),
    #[cfg(feature = "ribbon")]
    ("ribbon", crate::data_render::ribbon::RIBBON_SHADER_BY_SET),
    #[cfg(feature = "ribbon")]
    (
        "ribbon_flow",
        crate::data_render::ribbon::RIBBON_FLOW_SHADER_BY_SET,
    ),
    #[cfg(all(feature = "ribbon", feature = "genomic"))]
    (
        "ribbon_genomic",
        crate::data_render::ribbon::RIBBON_GENOMIC_SHADER_BY_SET,
    ),
    ("errorbar", crate::data_render::ERRORBAR_SHADER_BY_SET),
    (
        "errorbar_emit",
        crate::data_render::ERRORBAR_EMIT_SHADER_BY_SET,
    ),
    #[cfg(any(feature = "bar", feature = "radial"))]
    ("bar", crate::data_render::BAR_SHADER_BY_SET),
    #[cfg(feature = "bar")]
    ("bar_emit", crate::data_render::BAR_EMIT_SHADER_BY_SET),
    #[cfg(all(feature = "bar", feature = "sequence"))]
    ("bar_letter", crate::data_render::BAR_LETTER_SHADER_BY_SET),
    #[cfg(feature = "field")]
    ("field", crate::data_render::FIELD_SHADER_BY_SET),
    #[cfg(feature = "field")]
    ("field_emit", crate::data_render::FIELD_EMIT_SHADER_BY_SET),
    (
        "tri_mesh",
        crate::data_render::tri_mesh::TRI_MESH_SHADER_BY_SET,
    ),
    #[cfg(feature = "tile_matrix")]
    (
        "tile_matrix",
        crate::data_render::tile_matrix::TILE_MATRIX_SHADER_BY_SET,
    ),
    #[cfg(feature = "three_d")]
    (
        "surface",
        crate::data_render::surface_mesh::SURFACE_SHADER_BY_SET,
    ),
    #[cfg(feature = "three_d")]
    (
        "tri_surface",
        crate::data_render::surface_mesh::TRI_SURFACE_SHADER_BY_SET,
    ),
    #[cfg(feature = "ternary")]
    (
        "ternary_region",
        crate::data_render::ternary_region::TERNARY_REGION_SHADER_BY_SET,
    ),
    #[cfg(feature = "polygon")]
    (
        "polygon",
        crate::data_render::polygon::POLYGON_SHADER_BY_SET,
    ),
    #[cfg(feature = "hierarchy")]
    ("fish", crate::data_render::polygon::FISH_SHADER_BY_SET),
    #[cfg(feature = "molecule")]
    (
        "molecule",
        crate::data_render::molecule::MOLECULE_SHADER_BY_SET,
    ),
    #[cfg(feature = "molecule")]
    (
        "cartoon",
        crate::data_render::cartoon::CARTOON_SHADER_BY_SET,
    ),
    (
        "line_arc",
        crate::data_render::line_arc::LINE_ARC_SHADER_BY_SET,
    ),
    #[cfg(feature = "field")]
    (
        "contour_anchor",
        crate::gpu_contour::CONTOUR_ANCHOR_SHADER_BY_SET,
    ),
    #[cfg(feature = "field")]
    (
        "contour_label",
        crate::gpu_contour::CONTOUR_LABEL_SHADER_BY_SET,
    ),
    #[cfg(feature = "vector")]
    (
        "vector_points",
        crate::data_render::vector::VECTOR_POINTS_SHADER_BY_SET,
    ),
    #[cfg(feature = "vector")]
    (
        "vector_grid",
        crate::data_render::vector::VECTOR_GRID_SHADER_BY_SET,
    ),
    #[cfg(feature = "vector")]
    (
        "vector_path",
        crate::data_render::vector::VECTOR_PATH_SHADER_BY_SET,
    ),
    #[cfg(all(feature = "vector", feature = "three_d"))]
    (
        "vector_points_3d",
        crate::data_render::vector::VECTOR_POINTS_3D_SHADER_BY_SET,
    ),
    #[cfg(feature = "network")]
    (
        "vector_edges",
        crate::data_render::vector::VECTOR_EDGES_SHADER_BY_SET,
    ),
    ("pick_gate", crate::gpu_pick::PickShader::Gate.by_set()),
    ("pick_marker", crate::gpu_pick::PickShader::Marker.by_set()),
    (
        "pick_marker_line",
        crate::gpu_pick::PickShader::MarkerLine.by_set(),
    ),
    ("pick_line", crate::gpu_pick::PickShader::Line.by_set()),
    ("pick_vector", crate::gpu_pick::PickShader::Vector.by_set()),
    ("pick_nearest", crate::gpu_pick::NEAREST_PICK_MODULE.1),
    ("pick_nearest_3d", crate::gpu_pick::NEAREST_PICK_3D_MODULE.1),
    (
        "pick_nearest_bond_3d",
        crate::gpu_pick::NEAREST_PICK_BOND_3D_MODULE.1,
    ),
    #[cfg(feature = "genomic")]
    (
        "pick_nearest_genomic",
        crate::gpu_pick::NEAREST_PICK_GENOMIC_MODULE.1,
    ),
    #[cfg(feature = "region_select")]
    (
        "pick_select_region",
        crate::gpu_pick::REGION_SELECT_MODULE.1,
    ),
    #[cfg(all(feature = "region_select", feature = "genomic"))]
    (
        "pick_select_region_genomic",
        crate::gpu_pick::REGION_SELECT_GENOMIC_MODULE.1,
    ),
];

/// The source of the module called `name` in [`MODULES_BY_SET`] assembled
/// for `set`, or `None` when no module there has that name.
#[cfg(any(test, feature = "test-internals"))]
pub fn module_by_set(name: &str, set: AssemblySet) -> Option<String> {
    MODULES_BY_SET
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, by_set)| by_set.of(set).source())
}

/// The basic assembly's source for a full or Mercator assembly's `source`,
/// and `source` itself for any other: the three compile to pipelines with
/// the same
/// descriptors, so the browser prewarm contract
/// (`shader_pipeline_contract.json`) stores each pipeline once, under the
/// basic source.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn contract_source(source: &str) -> std::borrow::Cow<'_, str> {
    MODULES_BY_SET
        .iter()
        .find(|(_, by_set)| by_set.full.is_source(source) || by_set.mercator.is_source(source))
        .map_or(std::borrow::Cow::Borrowed(source), |(_, by_set)| {
            std::borrow::Cow::Owned(by_set.basic.source())
        })
}

/// The source of the assembled module called `name` in [`MODULES`], or
/// `None` when no module has that name.
#[cfg(any(test, feature = "test-internals"))]
pub fn module(name: &str) -> Option<String> {
    MODULES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, assembled)| assembled.source())
}

/// Every assembly a pipeline can compile: [`MODULES`] and the three
/// assemblies of [`MODULES_BY_SET`] (#299), each under a name that says
/// which it is. Test support: the shader checks walk it, so a new module
/// is checked without being listed again; the browser check of the
/// four-pass wrapper (#978) walks it too (`test-internals`).
#[cfg(any(all(test, not(target_arch = "wasm32")), feature = "test-internals"))]
pub(crate) fn every_assembly() -> Vec<(&'static str, Assembled)> {
    let mut all: Vec<(&'static str, Assembled)> = MODULES.to_vec();
    for (name, by_set) in MODULES_BY_SET {
        all.push((
            Box::leak(format!("{name} (basic)").into_boxed_str()),
            by_set.basic,
        ));
        all.push((
            Box::leak(format!("{name} (full)").into_boxed_str()),
            by_set.full,
        ));
        all.push((
            Box::leak(format!("{name} (mercator)").into_boxed_str()),
            by_set.mercator,
        ));
    }
    all
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) mod tests {
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};

    use super::every_assembly;

    const FIELD_GRID: &str = "data_render/common/field_grid.wgsl";
    const PROJECTION: &str = "data_render/common/projection.wgsl";

    /// The basic and the Mercator assembly of a module differ in the
    /// fragments of [`super::SET_FRAGMENTS`] alone (#299): the five of
    /// `set`, in the table's order, and the field grid's where the module
    /// splices `field_grid.wgsl`. The full assembly is the Mercator one with
    /// the Web Mercator placement's basic twin. Every module that splices
    /// `projection.wgsl` is assembled by variant, and [`super::MODULES`]
    /// names the Mercator assembly.
    #[test]
    fn modules_by_set_differ_in_the_variant_fragments_alone() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        use super::{AssemblySet, SET_FRAGMENTS};
        const MERCATOR: (&str, &str) = (
            "data_render/common/mercator_basic.wgsl",
            "data_render/common/mercator.wgsl",
        );
        assert!(SET_FRAGMENTS.contains(&MERCATOR));
        let listed = |fragment: &str| {
            SET_FRAGMENTS
                .iter()
                .any(|(basic, full)| *basic == fragment || *full == fragment)
        };
        for (name, by_set) in super::MODULES_BY_SET {
            let (basic, full, mercator) = (
                by_set.basic.fragments,
                by_set.full.fragments,
                by_set.mercator.fragments,
            );
            assert_eq!(basic.len(), mercator.len(), "{name}");
            assert_eq!(full.len(), mercator.len(), "{name}");
            let mut pairs = Vec::new();
            for (a, b) in basic.iter().zip(mercator) {
                if a == b {
                    assert!(!listed(a), "{name}: {a}");
                    continue;
                }
                pairs.push((*a, *b));
            }
            let field = basic.contains(&FIELD_GRID);
            let expected = if field {
                SET_FRAGMENTS
            } else {
                &SET_FRAGMENTS[..SET_FRAGMENTS.len() - 1]
            };
            assert_eq!(pairs, expected, "{name}");
            let differ: Vec<_> = full
                .iter()
                .zip(mercator)
                .filter(|(a, b)| a != b)
                .map(|(a, b)| (*a, *b))
                .collect();
            assert_eq!(differ, [MERCATOR], "{name}");
            assert!(basic.contains(&PROJECTION), "{name}");
            for set in [AssemblySet::Basic, AssemblySet::Full, AssemblySet::Mercator] {
                let expected = match set {
                    AssemblySet::Basic => by_set.basic,
                    AssemblySet::Full => by_set.full,
                    AssemblySet::Mercator => by_set.mercator,
                };
                assert_eq!(by_set.of(set).source(), expected.source(), "{name}");
                assert_eq!(
                    super::contract_source(&expected.source()),
                    by_set.basic.source(),
                    "{name}"
                );
            }
            assert_ne!(by_set.basic.source(), by_set.full.source(), "{name}");
            assert_ne!(by_set.full.source(), by_set.mercator.source(), "{name}");
            assert_eq!(
                super::module_by_set(name, AssemblySet::Basic),
                Some(by_set.basic.source())
            );
            // The plain name is the Mercator assembly: the full contract.
            if let Some(plain) = super::module(name) {
                assert_eq!(plain, by_set.mercator.source(), "{name}");
            }
        }
        // No module outside the table splices a variant fragment, the
        // projection that calls them or the field grid.
        for (name, assembled) in super::MODULES {
            let by_set = super::MODULES_BY_SET.iter().any(|(n, _)| n == name);
            for fragment in assembled.fragments {
                let basic = SET_FRAGMENTS.iter().any(|(basic, _)| basic == fragment);
                assert!(!basic, "{name}: {fragment}");
                if listed(fragment) || *fragment == PROJECTION || *fragment == FIELD_GRID {
                    assert!(by_set, "{name}: {fragment}");
                }
            }
        }
    }

    /// The functions a fragment file declares, in order.
    fn declared_functions(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|line| line.starts_with("fn "))
            .map(|line| line[3..].split('(').next().unwrap().trim())
            .collect()
    }

    /// Every `.wgsl` file under `path`.
    fn wgsl_files(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                wgsl_files(&path, files);
            } else if path.extension().is_some_and(|e| e == "wgsl") {
                files.push(path);
            }
        }
    }

    /// A basic fragment declares what its full twin's callers use, with the
    /// same signatures, and nothing else (#299); a type both declare has the
    /// same members unless only its own fragment reads them (`AxisCuts`).
    /// No other fragment calls a function only a full fragment has, so no
    /// caller can come to depend on one set.
    #[test]
    fn a_basic_fragment_has_its_full_twins_signatures() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        use wgpu::naga::{Module, TypeInner};
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let read = |fragment: &str| std::fs::read_to_string(src.join(fragment)).unwrap();
        // The field module splices every pair.
        let field = crate::data_render::FIELD_SHADER_BY_SET;
        let basic_module = parse("field (basic)", &field.basic.source());
        let full_module = parse("field (mercator)", &field.mercator.source());
        // A type as text: a struct by its name, anything else by its shape.
        fn type_text(module: &Module, handle: wgpu::naga::Handle<wgpu::naga::Type>) -> String {
            let ty = &module.types[handle];
            match &ty.inner {
                TypeInner::Struct { .. } => ty.name.clone().unwrap(),
                TypeInner::Array { base, size, .. } => {
                    format!("array<{}, {size:?}>", type_text(module, *base))
                }
                other => format!("{other:?}"),
            }
        }
        let signature = |module: &Module, name: &str| -> Option<(Vec<String>, Option<String>)> {
            let (_, function) = module
                .functions
                .iter()
                .find(|(_, f)| f.name.as_deref() == Some(name))?;
            Some((
                function
                    .arguments
                    .iter()
                    .map(|argument| type_text(module, argument.ty))
                    .collect(),
                function
                    .result
                    .as_ref()
                    .map(|result| type_text(module, result.ty)),
            ))
        };
        let members = |module: &Module, name: &str| -> Option<Vec<(String, String)>> {
            let (_, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some(name))?;
            let TypeInner::Struct { members, .. } = &ty.inner else {
                return None;
            };
            Some(
                members
                    .iter()
                    .map(|member| (member.name.clone().unwrap(), type_text(module, member.ty)))
                    .collect(),
            )
        };
        let mut files = Vec::new();
        wgsl_files(&src, &mut files);
        let is_full = |file: &std::path::Path| {
            super::SET_FRAGMENTS
                .iter()
                .any(|(_, full)| file.ends_with(full))
        };
        let mut shared_total = 0;
        for (basic, full) in super::SET_FRAGMENTS {
            let (basic_text, full_text) = (read(basic), read(full));
            let shared = declared_functions(&basic_text);
            let full_names = declared_functions(&full_text);
            assert!(!shared.is_empty(), "{basic}");
            for name in &shared {
                assert!(full_names.contains(name), "{full} lacks {name}");
                let found = signature(&basic_module, name);
                assert!(found.is_some(), "{basic}: {name}");
                assert_eq!(found, signature(&full_module, name), "{name}");
            }
            shared_total += shared.len();
            // A function only the full fragment has is called by full
            // fragments alone.
            for private in full_names.iter().filter(|name| !shared.contains(name)) {
                let call = format!("{private}(");
                for file in files.iter().filter(|file| !is_full(file)) {
                    let text = std::fs::read_to_string(file).unwrap();
                    let called = text.match_indices(&call).any(|(at, _)| {
                        !text[..at]
                            .chars()
                            .next_back()
                            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                    });
                    assert!(!called, "{} calls `{private}` of {full}", file.display());
                }
            }
            // A struct both declare.
            for line in basic_text
                .lines()
                .filter(|line| line.starts_with("struct "))
            {
                let name = line["struct ".len()..].split([' ', '{']).next().unwrap();
                assert!(full_text.contains(&format!("struct {name} ")), "{name}");
                if name != "AxisCuts" {
                    let found = members(&basic_module, name);
                    assert!(found.is_some(), "{name}");
                    assert_eq!(found, members(&full_module, name), "{name}");
                }
            }
        }
        // The count the docs give (SHADER_COMMON.md §4).
        assert_eq!(shared_total, 5 + 6 + 2 + 4 + 3);
        // No other fragment reads a member of `AxisCuts` or builds one.
        let cut_fragments = super::SET_FRAGMENTS[0];
        for file in &files {
            if file.ends_with(cut_fragments.0) || file.ends_with(cut_fragments.1) {
                continue;
            }
            let text = std::fs::read_to_string(file).unwrap();
            for private in ["count_scale", ".k0", ".k1", ".k2", "AxisCuts("] {
                assert!(
                    !text.contains(private),
                    "{} uses `{private}` of axis_cuts.wgsl",
                    file.display()
                );
            }
        }
    }

    /// A draw function that hands the whole `transform` uniform to a call
    /// does so once (#299): each read of the whole uniform compiles as its
    /// own copy of the struct, so a function with several such calls reads
    /// it into a local first (`transform.wgsl`). Reading a member is not a
    /// read of the whole.
    #[test]
    fn a_draw_function_reads_the_whole_transform_once() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        wgsl_files(&src, &mut files);
        // The pick modules read `pick_query_params.transform`.
        files.retain(|file| !file.starts_with(src.join("gpu_pick")));
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut checked = 0;
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let code: String = text
                .lines()
                .map(|line| line.split("//").next().unwrap())
                .collect::<Vec<_>>()
                .join("\n");
            // Each function: from its `fn` to the next one.
            for function in code.split("\nfn ").skip(1) {
                let whole = function
                    .match_indices("transform")
                    .filter(|(at, word)| {
                        let before = function[..*at].chars().next_back();
                        let after = function[at + word.len()..].trim_start().chars().next();
                        !before.is_some_and(|c| is_name(c) || c == '.')
                            && !after.is_some_and(|c| is_name(c) || matches!(c, '.' | '[' | ':'))
                    })
                    .count();
                let name = function.split('(').next().unwrap();
                assert!(
                    whole <= 1,
                    "{}: `{name}` reads the whole transform {whole} times",
                    file.display()
                );
                checked += whole;
            }
        }
        assert!(checked > 40, "{checked}");
    }

    /// Every assembled module parses and validates as WGSL, with no GPU: a
    /// fragment that breaks a module fails here, not on the first draw.
    #[test]
    fn every_assembled_module_parses_and_validates() {
        for (name, assembled) in &every_assembly() {
            let source = assembled.source();
            let module = wgpu::naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(&source)));
            Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(&source)));
        }
    }

    /// The constants of `source` that a browser's WGSL compiler refuses
    /// although naga accepts them: a constant expression that evaluates to
    /// NaN or an infinity (`bitcast<f32>(0x7fc00000u)`) and a float literal
    /// past `f32::MAX` (`3.4028235e38`). WGSL makes both a shader-creation
    /// error, so Chrome fails every pipeline of the module.
    fn browser_rejected_constants(source: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (number, line) in source.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            let mut rest = code;
            while let Some(at) = rest.find("bitcast<f32>(") {
                rest = &rest[at + "bitcast<f32>(".len()..];
                let argument = rest.split(')').next().unwrap_or("").trim();
                let bits = argument
                    .strip_prefix("0x")
                    .and_then(|hex| hex.strip_suffix('u'))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok());
                if bits.is_some_and(|bits| bits & 0x7f80_0000 == 0x7f80_0000) {
                    found.push(format!("line {}: {}", number + 1, line.trim()));
                }
            }
            let bytes = code.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let starts = bytes[i].is_ascii_digit()
                    && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'));
                if !starts {
                    i += 1;
                    continue;
                }
                let begin = i;
                if code[i..].starts_with("0x") || code[i..].starts_with("0X") {
                    i += 2;
                    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.')
                    {
                        i += 1;
                    }
                    continue;
                }
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let literal = &code[begin..i];
                if literal
                    .parse::<f64>()
                    .is_ok_and(|v| v > f64::from(f32::MAX))
                {
                    found.push(format!("line {}: {}", number + 1, line.trim()));
                }
            }
        }
        found
    }

    #[test]
    fn no_assembled_module_holds_a_constant_a_browser_refuses() {
        let mut found = Vec::new();
        for (name, assembled) in &every_assembly() {
            for hit in browser_rejected_constants(&assembled.source()) {
                found.push(format!("{name} {hit}"));
            }
        }
        assert!(found.is_empty(), "{found:#?}");
        // The scan finds both forms.
        assert_eq!(
            browser_rejected_constants(
                "let a = bitcast<f32>(0x7fc00000u);\nlet b = abs(v) <= 3.4028235e38;\n\
                 let c = bitcast<f32>(0x3f800000u); // bitcast<f32>(0x7f800000u)\nlet d = 3.4e38;"
            )
            .len(),
            2
        );
    }

    /// The names of the functions `name` calls, directly or not.
    fn reached(module: &wgpu::naga::Module, name: &str) -> Vec<String> {
        use wgpu::naga::{Block, Statement};
        fn calls(block: &Block, out: &mut Vec<wgpu::naga::Handle<wgpu::naga::Function>>) {
            for statement in block.iter() {
                match statement {
                    Statement::Call { function, .. } => out.push(*function),
                    Statement::Block(inner) => calls(inner, out),
                    Statement::If { accept, reject, .. } => {
                        calls(accept, out);
                        calls(reject, out);
                    }
                    Statement::Loop {
                        body, continuing, ..
                    } => {
                        calls(body, out);
                        calls(continuing, out);
                    }
                    Statement::Switch { cases, .. } => {
                        for case in cases {
                            calls(&case.body, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let body = module
            .functions
            .iter()
            .find(|(_, f)| f.name.as_deref() == Some(name))
            .map(|(_, f)| &f.body)
            .or_else(|| {
                module
                    .entry_points
                    .iter()
                    .find(|entry| entry.name == name)
                    .map(|entry| &entry.function.body)
            })
            .unwrap_or_else(|| panic!("{name}"));
        let mut pending = Vec::new();
        calls(body, &mut pending);
        let mut seen = Vec::new();
        while let Some(handle) = pending.pop() {
            if seen.contains(&handle) {
                continue;
            }
            seen.push(handle);
            calls(&module.functions[handle].body, &mut pending);
        }
        seen.into_iter()
            .filter_map(|handle| module.functions[handle].name.clone())
            .collect()
    }

    /// The basic set's contour entries compile none of the polar contour
    /// distance's foot-point walk (#453): their `contour_foot_advance` calls
    /// nothing, where the full set's searches the cell
    /// (`field_polar.wgsl`). Both reach it from every contour entry.
    #[test]
    fn the_basic_contour_entries_compile_no_polar_walk() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let field = crate::data_render::FIELD_SHADER_BY_SET;
        let basic = parse("field (basic)", &field.basic.source());
        let full = parse("field (full)", &field.full.source());
        for entry in [
            "fs_contour",
            "fs_contour_labelled",
            "fs_floor_contour",
            "pick_field_contour",
        ] {
            for module in [&basic, &full] {
                assert!(
                    reached(module, entry)
                        .iter()
                        .any(|f| f == "contour_foot_advance"),
                    "{entry}"
                );
            }
        }
        assert_eq!(
            reached(&basic, "contour_foot_advance"),
            Vec::<String>::new()
        );
        let walk = reached(&full, "contour_foot_advance");
        for searched in ["field_lookup", "locate_step", "contour_sample_cells"] {
            assert!(walk.iter().any(|f| f == searched), "{searched}");
        }
        assert!(!field.basic.source().contains("CONTOUR_POLAR_FOOT_STEPS"));
    }

    /// The field shaders place each boundary through one call site of the
    /// axis transform and search the sample lattice through one call site
    /// of each search function (#465). A compiler that inlines every call
    /// (Chromium's SwiftShader, lavapipe) compiles each call site again, and
    /// the full set's transform carries the probability scales and axis
    /// breaks.
    #[test]
    fn the_field_entries_inline_one_axis_transform_per_boundary() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let field = crate::data_render::FIELD_SHADER_BY_SET;
        for (set, source) in [
            ("basic", field.basic.source()),
            ("full", field.full.source()),
        ] {
            let module = parse(set, &source);
            for (caller, callee) in [
                ("axis_t", "axis_pair_to_t"),
                ("boundary_t", "axis_t"),
                ("locate_sample_cells", "locate_begin"),
                ("locate_sample_cells", "locate_step"),
                ("locate_sample_cells", "locate_end"),
                ("contour_sample", "locate_sample_cells"),
                ("field_pick_contour", "locate_sample_cells"),
                ("fs_floor_contour_pick", "locate_sample_cells"),
            ] {
                assert_eq!(
                    call_sites(&module, caller, callee),
                    1,
                    "{set}: {caller} → {callee}"
                );
            }
            for caller in [
                "contour_sample",
                "field_pick_contour",
                "fs_floor_contour_pick",
            ] {
                assert_eq!(call_sites(&module, caller, "locate"), 0, "{set}: {caller}");
            }
        }
        // The full set's contour entries, in inlined copies of the
        // transform. Before #465: 56, 60, 56 and 84.
        let full = parse("field (full)", &field.full.source());
        for (entry, copies) in [
            ("fs_contour", 12),
            ("fs_contour_labelled", 16),
            ("fs_floor_contour", 12),
            ("pick_field_contour", 16),
        ] {
            assert_eq!(
                inlined_copies(&full, entry, "axis_pair_to_t"),
                copies,
                "{entry}"
            );
        }
        // The contour pick's cell sample reads its four corners directly,
        // not through `GridColumnRef`s: with them Chromium's SwiftShader
        // compiled the full set's contour pick in 86 s instead of 9 s.
        for entry in ["pick_field_contour", "fs_contour", "fs_floor_contour"] {
            assert_eq!(inlined_copies(&full, entry, "grid_column_in"), 0, "{entry}");
        }
    }

    /// Each value label entry reaches only its own label kind's placement
    /// (#626): the vertex, selection box and pick entry of one kind inline
    /// the projection only as often as that kind places through it, and no
    /// other kind's placement. Before #626 the single entries branched on
    /// the kind at run time and inlined `data_to_ndc` 12 times
    /// (`vs_value_label`) and 9 times (`vs_value_label_selection`,
    /// `pick_value_labels`) in the full set,
    /// with the range bar's under-label read in every vertex entry.
    #[test]
    fn each_value_label_entry_inlines_only_its_own_kind() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        let bar = crate::data_render::BAR_SHADER_BY_SET;
        let kinds = [
            ("bars", "value_label_bar"),
            ("boxes", "value_label_box_plot"),
            ("radar", "value_label_radar"),
            ("range", "value_label_range_bar"),
            ("flow", "value_label_flow"),
        ];
        for (set, source) in [("basic", bar.basic.source()), ("full", bar.full.source())] {
            let module = parse(set, &source);
            for (kind, _) in kinds {
                for entry in [
                    format!("vs_value_label_{kind}"),
                    format!("vs_value_label_selection_{kind}"),
                    format!("pick_value_labels_{kind}"),
                ] {
                    for (other, placement) in kinds {
                        assert_eq!(
                            inlined_copies(&module, &entry, placement),
                            usize::from(other == kind),
                            "{set}: {entry} → {placement}"
                        );
                    }
                    let under = usize::from(entry == "vs_value_label_range");
                    assert_eq!(
                        inlined_copies(&module, &entry, "value_label_under"),
                        under,
                        "{set}: {entry} → value_label_under"
                    );
                }
            }
        }
        // The full set's projection, in inlined copies per entry, against
        // the single entries they replaced (the oracle of the draw and pick
        // equality tests).
        let full = parse("bar (full)", &bar.full.source());
        for (kind, draw, selection, pick) in [
            ("bars", 1, 1, 1),
            ("boxes", 4, 4, 4),
            ("radar", 2, 2, 2),
            ("range", 5, 2, 2),
            ("flow", 1, 1, 1),
        ] {
            for (entry, copies) in [
                (format!("vs_value_label_{kind}"), draw),
                (format!("vs_value_label_selection_{kind}"), selection),
                (format!("pick_value_labels_{kind}"), pick),
            ] {
                assert_eq!(
                    inlined_copies(&full, &entry, "data_to_ndc"),
                    copies,
                    "{entry}"
                );
            }
        }
        let replaced = crate::data_render::value_label_oracle::source(super::AssemblySet::Full);
        let replaced = parse("bar (full) with the replaced entries", &replaced);
        for (entry, copies) in [
            ("oracle_vs_value_label", 12),
            ("oracle_vs_value_label_selection", 9),
            ("oracle_pick_value_labels", 9),
        ] {
            assert_eq!(
                inlined_copies(&replaced, entry, "data_to_ndc"),
                copies,
                "{entry}"
            );
        }
    }

    /// Every store in `source` that writes a vector component or a matrix
    /// column through a run-time index, as `v[i] = x` (#974), each as
    /// "function: type". FXC, wgpu's default DX12 compiler, cannot address
    /// such a store: inside a loop it fails with X3511 (forced to unroll),
    /// elsewhere with X3500 (not an l-value). DXC, naga's other backends
    /// and every browser accept it, so no GPU test sees it; this scan of
    /// naga's IR does. Write the whole vector instead (`select` on the
    /// index), as the checklist of SHADER_COMMON.md describes.
    pub(crate) fn fxc_unaddressable_stores(name: &str, source: &str) -> Vec<String> {
        use wgpu::naga::{Expression, Statement, TypeInner};
        let module = parse(name, source);
        let info = Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
        fn stores(block: &wgpu::naga::Block, out: &mut Vec<wgpu::naga::Handle<Expression>>) {
            for statement in block.iter() {
                match statement {
                    Statement::Store { pointer, .. } => out.push(*pointer),
                    Statement::Block(inner) => stores(inner, out),
                    Statement::If { accept, reject, .. } => {
                        stores(accept, out);
                        stores(reject, out);
                    }
                    Statement::Loop {
                        body, continuing, ..
                    } => {
                        stores(body, out);
                        stores(continuing, out);
                    }
                    Statement::Switch { cases, .. } => {
                        for case in cases {
                            stores(&case.body, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let functions = module
            .functions
            .iter()
            .map(|(handle, f)| (f, &info[handle]))
            .chain(
                module
                    .entry_points
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (&e.function, info.get_entry_point(i))),
            );
        let mut found = Vec::new();
        for (function, types) in functions {
            let mut pointers = Vec::new();
            stores(&function.body, &mut pointers);
            for pointer in pointers {
                // Walk the pointer's access chain to its root.
                let mut at = pointer;
                loop {
                    let base = match function.expressions[at] {
                        Expression::Access { base, .. } => {
                            let target = types[base].ty.inner_with(&module.types);
                            let indexed = match *target {
                                TypeInner::Pointer { base: pointee, .. } => {
                                    &module.types[pointee].inner
                                }
                                ref other => other,
                            };
                            if matches!(
                                indexed,
                                TypeInner::Vector { .. }
                                    | TypeInner::Matrix { .. }
                                    | TypeInner::ValuePointer { size: Some(_), .. }
                            ) {
                                found.push(format!(
                                    "{}: {:?}",
                                    function.name.as_deref().unwrap_or("?"),
                                    indexed
                                ));
                            }
                            base
                        }
                        Expression::AccessIndex { base, .. } => base,
                        _ => break,
                    };
                    at = base;
                }
            }
        }
        found
    }

    /// No assembled module writes a vector component or a matrix column
    /// through a run-time index, which FXC cannot compile (#974).
    #[test]
    fn no_assembly_stores_through_a_run_time_vector_index() {
        let mut found = Vec::new();
        for (name, assembled) in &every_assembly() {
            for store in fxc_unaddressable_stores(name, &assembled.source()) {
                found.push(format!("{name}: {store}"));
            }
        }
        assert!(found.is_empty(), "{found:#?}");
    }

    /// A function's or entry point's body, by name.
    fn body_of<'m>(module: &'m wgpu::naga::Module, name: &str) -> &'m wgpu::naga::Block {
        module
            .functions
            .iter()
            .find(|(_, f)| f.name.as_deref() == Some(name))
            .map(|(_, f)| &f.body)
            .or_else(|| {
                module
                    .entry_points
                    .iter()
                    .find(|entry| entry.name == name)
                    .map(|entry| &entry.function.body)
            })
            .unwrap_or_else(|| panic!("{name}"))
    }

    /// The call statements of a block, nested blocks included, in order.
    fn direct_calls(
        block: &wgpu::naga::Block,
        out: &mut Vec<wgpu::naga::Handle<wgpu::naga::Function>>,
    ) {
        use wgpu::naga::Statement;
        for statement in block.iter() {
            match statement {
                Statement::Call { function, .. } => out.push(*function),
                Statement::Block(inner) => direct_calls(inner, out),
                Statement::If { accept, reject, .. } => {
                    direct_calls(accept, out);
                    direct_calls(reject, out);
                }
                Statement::Loop {
                    body, continuing, ..
                } => {
                    direct_calls(body, out);
                    direct_calls(continuing, out);
                }
                Statement::Switch { cases, .. } => {
                    for case in cases {
                        direct_calls(&case.body, out);
                    }
                }
                _ => {}
            }
        }
    }

    /// How many call statements in `caller`'s own body call `callee`.
    fn call_sites(module: &wgpu::naga::Module, caller: &str, callee: &str) -> usize {
        let mut calls = Vec::new();
        direct_calls(body_of(module, caller), &mut calls);
        calls
            .into_iter()
            .filter(|h| module.functions[*h].name.as_deref() == Some(callee))
            .count()
    }

    /// How many copies of `callee` inlining every call into `entry` makes:
    /// each call site counts once per copy of the function that holds it.
    fn inlined_copies(module: &wgpu::naga::Module, entry: &str, callee: &str) -> usize {
        let mut pending = Vec::new();
        direct_calls(body_of(module, entry), &mut pending);
        let mut copies = 0;
        while let Some(handle) = pending.pop() {
            let function = &module.functions[handle];
            if function.name.as_deref() == Some(callee) {
                copies += 1;
            }
            direct_calls(&function.body, &mut pending);
        }
        copies
    }

    fn parse(name: &str, source: &str) -> wgpu::naga::Module {
        wgpu::naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)))
    }

    /// Every `u32` and `f32` constant a WGSL module declares that a Rust
    /// constant also defines has the Rust value, in every module that
    /// declares it; an `f32` matches bit for bit. The pairs are (WGSL name,
    /// Rust value); a WGSL name that no module declares fails too, so a
    /// renamed constant cannot drop out of the check.
    #[test]
    fn wgsl_constants_equal_their_rust_constants() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        use crate::data_config::LineInterpolation as Step;
        use crate::data_render::vector;
        use crate::gpu_pick::types as pick;
        use crate::line_step::{self, AREA_FILL_TO_SERIES, LINE_ARC_SHIFT, LINE_STEP_SHIFT};
        use crate::{data_render as dr, gpu_data_pick as data_pick, gpu_extent as fit};
        let rust: &[(&str, u32)] = &[
            ("FIELD_COLUMNS_ARE_Y", dr::FIELD_FLAG_COLUMNS_ARE_Y),
            ("FIELD_CENTERS", dr::FIELD_FLAG_CENTERS),
            ("FIELD_INTERPOLATED", dr::FIELD_FLAG_INTERPOLATED),
            ("FIELD_BANDS", dr::FIELD_FLAG_BANDS),
            ("FIELD_LOG_Z", dr::FIELD_FLAG_LOG_Z),
            ("FIELD_HEXAGONAL", dr::FIELD_FLAG_HEXAGONAL),
            ("FIELD_RGB", dr::FIELD_FLAG_RGB),
            ("FIELD_MESH", dr::FIELD_FLAG_MESH),
            ("FIELD_FACE_VALUES", dr::FIELD_FLAG_FACE_VALUES),
            ("FIELD_DIAGONAL", dr::FIELD_FLAG_DIAGONAL),
            ("FIELD_CELL_STYLE", dr::FIELD_FLAG_CELL_STYLE),
            ("MESH_VALUES", dr::tri_mesh::MESH_TABLE_VALUES as u32),
            ("MESH_INDICES", dr::tri_mesh::MESH_TABLE_INDICES as u32),
            ("VECTOR_FLAG_GRID", vector::VECTOR_FLAG_GRID),
            (
                "VECTOR_FLAG_COLUMNS_ARE_Y",
                vector::VECTOR_FLAG_COLUMNS_ARE_Y,
            ),
            ("VECTOR_FLAG_CENTERS", vector::VECTOR_FLAG_CENTERS),
            ("VECTOR_FLAG_SCALE_PIXELS", vector::VECTOR_FLAG_SCALE_PIXELS),
            ("VECTOR_FLAG_LOG_Z", vector::VECTOR_FLAG_LOG_Z),
            ("VECTOR_FLAG_COLOR_MAP", vector::VECTOR_FLAG_COLOR_MAP),
            ("ARROW_PIVOT_TAIL", vector::VECTOR_PIVOT_TAIL),
            ("ARROW_PIVOT_MIDDLE", vector::VECTOR_PIVOT_MIDDLE),
            ("ARROW_PIVOT_TIP", vector::VECTOR_PIVOT_TIP),
            ("ARROW_VERTICES", vector::ARROW_VERTICES),
            ("VALUE_MAP_COLOR", dr::VALUE_MAP_COLOR),
            ("VALUE_MAP_SIZE", dr::VALUE_MAP_SIZE),
            ("VALUE_MAP_LOG_Z", dr::VALUE_MAP_LOG_Z),
            ("VALUE_MAP_SIZE_AREA", dr::VALUE_MAP_SIZE_AREA),
            ("PICK_FLAG_SCATTER", pick::FLAG_SCATTER),
            ("PICK_FLAG_LINE", pick::FLAG_LINE),
            ("PICK_FLAG_STYLE_MAP", pick::FLAG_STYLE_MAP),
            ("PICK_FLAG_STYLE_INDEX", pick::FLAG_STYLE_INDEX),
            ("PICK_FLAG_SIZE_MAP", pick::FLAG_SIZE_MAP),
            ("PICK_FLAG_SIZE_AREA", pick::FLAG_SIZE_AREA),
            ("PICK_FLAG_VECTOR", pick::FLAG_VECTOR),
            ("PICK_FLAG_REGION", pick::FLAG_REGION),
            ("ARC_FLAG_3D", crate::data_render::line_arc::ARC_FLAG_3D),
            ("PICK_VECTOR_SCALE_PIXELS", pick::VECTOR_SCALE_PIXELS),
            ("PICK_MARKER_PRECISE", pick::PICK_MARKER_PRECISE),
            ("PICK_MARKER_SKETCH", pick::PICK_MARKER_SKETCH),
            ("PICK_MARKER_PLANET", pick::PICK_MARKER_PLANET),
            ("PICK_MARKER_STAR", pick::PICK_MARKER_STAR),
            // The ring measures the marker under the same draw-style modes.
            ("RING_MARKER_PRECISE", pick::PICK_MARKER_PRECISE),
            ("RING_MARKER_SKETCH", pick::PICK_MARKER_SKETCH),
            ("RING_MARKER_PLANET", pick::PICK_MARKER_PLANET),
            ("RING_MARKER_STAR", pick::PICK_MARKER_STAR),
            ("PICK_LINE_PRECISE", pick::PICK_LINE_PRECISE),
            ("PICK_LINE_SKETCH", pick::PICK_LINE_SKETCH),
            ("PICK_LINE_RIBBON", pick::PICK_LINE_RIBBON),
            (
                "PICK_VARIANT_STYLED_MARKER",
                crate::gpu_pick::exact_variant::STYLED_MARKER,
            ),
            (
                "PICK_VARIANT_ERRORBAR",
                crate::gpu_pick::exact_variant::ERRORBAR,
            ),
            ("PICK_VARIANT_AREA", crate::gpu_pick::exact_variant::AREA),
            ("PICK_VARIANT_DASH", crate::gpu_pick::exact_variant::DASH),
            (
                "PICK_VARIANT_STYLED_LINE",
                crate::gpu_pick::exact_variant::STYLED_LINE,
            ),
            ("PICK_VARIANT_POLAR", crate::gpu_pick::exact_variant::POLAR),
            (
                "PICK_VARIANT_PATH_ARROWS",
                crate::gpu_pick::exact_variant::PATH_ARROWS,
            ),
            (
                "PICK_VARIANT_CATEGORY_JITTER",
                crate::gpu_pick::exact_variant::CATEGORY_JITTER,
            ),
            (
                "PICK_VARIANT_TERNARY",
                crate::gpu_pick::exact_variant::TERNARY,
            ),
            ("STYLE_MASK_COLOR", dr::STYLE_MASK_COLOR),
            ("STYLE_MASK_RADIUS", dr::STYLE_MASK_RADIUS),
            ("STYLE_MASK_SHAPE", dr::STYLE_MASK_SHAPE),
            ("PICK_STYLE_MASK_RADIUS", dr::STYLE_MASK_RADIUS),
            ("PICK_STYLE_MASK_SHAPE", dr::STYLE_MASK_SHAPE),
            ("STYLE_MASK_OUTLINE_COLOR", dr::STYLE_MASK_OUTLINE_COLOR),
            ("STYLE_MASK_OUTLINE_WIDTH", dr::STYLE_MASK_OUTLINE_WIDTH),
            ("STYLE_MASK_GROUND", dr::STYLE_MASK_GROUND),
            (
                "PICK_STYLE_MASK_OUTLINE_COLOR",
                dr::STYLE_MASK_OUTLINE_COLOR,
            ),
            (
                "PICK_STYLE_MASK_OUTLINE_WIDTH",
                dr::STYLE_MASK_OUTLINE_WIDTH,
            ),
            ("MARKER_OUTLINED", dr::MARKER_OUTLINED),
            ("MARKER_OUTLINE_COLOR", dr::MARKER_OUTLINE_COLOR),
            ("RING_OUTLINED", dr::RING_OUTLINED),
            ("MATERIAL_FLAT", dr::MATERIAL_FLAT),
            ("MATERIAL_MATTE", dr::MATERIAL_MATTE),
            ("MATERIAL_CERAMIC", dr::MATERIAL_CERAMIC),
            ("MATERIAL_BRUSHED_METAL", dr::MATERIAL_BRUSHED_METAL),
            ("MATERIAL_PAPER", dr::MATERIAL_PAPER),
            ("MATERIAL_WOOD", dr::MATERIAL_WOOD),
            ("MATERIAL_SATIN_METAL", dr::MATERIAL_SATIN_METAL),
            ("MATERIAL_TOON", dr::MATERIAL_TOON),
            ("MATERIAL_ENAMEL", dr::MATERIAL_ENAMEL),
            ("MATERIAL_HATCH", dr::MATERIAL_HATCH),
            ("MATERIAL_PEARL", dr::MATERIAL_PEARL),
            ("BAR_STYLE_MASK_MATERIAL", dr::BAR_STYLE_MASK_MATERIAL),
            ("BAR_STYLE_MASK_PATTERN", dr::BAR_STYLE_MASK_PATTERN),
            ("CATEGORY_BAR_MODE_GROUPED", dr::CATEGORY_BAR_MODE_GROUPED),
            ("CATEGORY_BAR_MODE_STACKED", dr::CATEGORY_BAR_MODE_STACKED),
            ("CATEGORY_BAR_MODE_PERCENT", dr::CATEGORY_BAR_MODE_PERCENT),
            (
                "CATEGORY_BAR_MODE_SUPERIMPOSED",
                dr::CATEGORY_BAR_MODE_SUPERIMPOSED,
            ),
            ("CATEGORY_FLAG_GAP_FRACTION", dr::CATEGORY_FLAG_GAP_FRACTION),
            ("CATEGORY_FLAG_LOG_SLOT", dr::CATEGORY_FLAG_LOG_SLOT),
            ("CATEGORY_BAR_VERTICES", dr::CATEGORY_BAR_VERTICES),
            ("BAR_STYLE_MASK_FILL", dr::BAR_STYLE_MASK_FILL),
            (
                "BAR_STYLE_MASK_BORDER_COLOR",
                dr::BAR_STYLE_MASK_BORDER_COLOR,
            ),
            (
                "BAR_STYLE_MASK_BORDER_WIDTH",
                dr::BAR_STYLE_MASK_BORDER_WIDTH,
            ),
            ("BAR_STYLE_MASK_GAP", dr::BAR_STYLE_MASK_GAP),
            ("BAR_STYLE_MASK_WIDTH_RATIO", dr::BAR_STYLE_MASK_WIDTH_RATIO),
            ("BOX_PLOT_BASE_VERTICES", dr::BOX_PLOT_BASE_VERTICES),
            ("BOX_PLOT_QUAD_VERTICES", dr::BOX_PLOT_QUAD_VERTICES),
            ("BOX_PLOT_PARTS", dr::BOX_PLOT_PARTS),
            ("BOX_PART_BODY", dr::BOX_PART_BODY),
            ("BOX_LANE_OUTLIER_VALUES", dr::BOX_LANE_OUTLIER_VALUES),
            ("BOX_LANE_OUTLIER_OFFSETS", dr::BOX_LANE_OUTLIER_OFFSETS),
            ("BOX_LANE_OUTLIER_GROUPS", dr::BOX_LANE_OUTLIER_GROUPS),
            ("BOX_LANE_MAX_GROUP", dr::BOX_LANE_MAX_GROUP),
            ("BOX_LANE_ABSENT", dr::BOX_LANE_ABSENT),
            ("BOX_LANE_BOX_WIDTH", dr::BOX_LANE_BOX_WIDTH),
            ("BOX_LANE_VIOLIN_CURVES", dr::BOX_LANE_VIOLIN_CURVES),
            ("VIOLIN_VERTICES", dr::VIOLIN_VERTICES),
            ("VIOLIN_LANE_HALVES", dr::VIOLIN_LANE_HALVES as u32),
            (
                "VIOLIN_LANE_FIRST_SEGMENTS",
                dr::VIOLIN_LANE_FIRST_SEGMENTS as u32,
            ),
            ("VIOLIN_HALF_BASE", dr::VIOLIN_HALF_BASE as u32),
            ("VIOLIN_HALF_LANES", dr::VIOLIN_HALF_LANES as u32),
            ("VIOLIN_SIDE_BOTH", dr::VIOLIN_SIDE_BOTH),
            ("VIOLIN_SIDE_LOW", dr::VIOLIN_SIDE_LOW),
            ("VIOLIN_SIDE_HIGH", dr::VIOLIN_SIDE_HIGH),
            ("RANGE_BAR_VERTICES", dr::RANGE_BAR_VERTICES),
            ("RANGE_LANE_END", dr::RANGE_LANE_END),
            ("RANGE_LANE_START", dr::RANGE_LANE_START),
            ("RANGE_LANE_LOW", dr::RANGE_LANE_LOW),
            ("RANGE_LANE_HIGH", dr::RANGE_LANE_HIGH),
            ("RANGE_LANE_COLOR", dr::RANGE_LANE_COLOR),
            ("RANGE_LANE_PROGRESS", dr::RANGE_LANE_PROGRESS),
            ("RANGE_LANE_COLOR_MODE", dr::RANGE_LANE_COLOR_MODE),
            ("RANGE_LANE_STATES", dr::RANGE_LANE_STATES),
            ("BAR_ERROR_VERTICES", dr::BAR_ERROR_VERTICES),
            ("BAR_ERROR_RECORD", dr::BAR_ERROR_RECORD as u32),
            ("RANGE_COLOR_SINGLE", dr::RANGE_COLOR_SINGLE),
            ("RANGE_COLOR_DIRECTION", dr::RANGE_COLOR_DIRECTION),
            ("RANGE_COLOR_STATE", dr::RANGE_COLOR_STATE),
            ("RANGE_COLOR_ROW", dr::RANGE_COLOR_ROW),
            ("RANGE_SLOT_WHISKER", dr::RANGE_SLOT_WHISKER),
            ("RANGE_SLOT_CONNECTOR", dr::RANGE_SLOT_CONNECTOR),
            ("RANGE_SLOT_UP", dr::RANGE_SLOT_UP),
            ("RANGE_SLOT_DOWN", dr::RANGE_SLOT_DOWN),
            ("RANGE_SLOT_TOTAL", dr::RANGE_SLOT_TOTAL),
            ("RANGE_SLOT_PROGRESS", dr::RANGE_SLOT_PROGRESS),
            ("RANGE_SLOT_STATES", dr::RANGE_SLOT_STATES),
            ("ERRORBAR_HAS_Y", dr::ERRORBAR_HAS_Y),
            ("ERRORBAR_HAS_X", dr::ERRORBAR_HAS_X),
            ("LINE_STEP_SHIFT", LINE_STEP_SHIFT),
            ("LINE_ARC_SHIFT", LINE_ARC_SHIFT),
            ("AREA_FILL_TO_SERIES", AREA_FILL_TO_SERIES),
            ("LINE_STEP_LINEAR", line_step::step_mode(Step::Linear)),
            ("LINE_STEP_PRE", line_step::step_mode(Step::StepPre)),
            ("LINE_STEP_POST", line_step::step_mode(Step::StepPost)),
            ("LINE_STEP_MID", line_step::step_mode(Step::StepMid)),
            ("DATA_PICK_FLAG_FILL", data_pick::DATA_PICK_FLAG_FILL),
            ("DATA_PICK_FLAG_CONTOUR", data_pick::DATA_PICK_FLAG_CONTOUR),
            ("DATA_PICK_FLAG_PAINTED", data_pick::DATA_PICK_FLAG_PAINTED),
            (
                "DATA_PICK_KIND_HISTOGRAM_BIN",
                data_pick::DATA_PICK_KIND_HISTOGRAM_BIN,
            ),
            (
                "DATA_PICK_KIND_MATRIX_CELL",
                data_pick::DATA_PICK_KIND_MATRIX_CELL,
            ),
            (
                "DATA_PICK_KIND_CONTOUR_LEVEL",
                data_pick::DATA_PICK_KIND_CONTOUR_LEVEL,
            ),
            (
                "DATA_PICK_KIND_VALUE_LABEL",
                data_pick::DATA_PICK_KIND_VALUE_LABEL,
            ),
            (
                "DATA_PICK_KIND_MESH_TRIANGLE",
                data_pick::DATA_PICK_KIND_MESH_TRIANGLE,
            ),
            ("VALUE_LABEL_KIND_BARS", dr::VALUE_LABEL_KIND_BARS),
            ("VALUE_LABEL_KIND_BOXES", dr::VALUE_LABEL_KIND_BOXES),
            ("VALUE_LABEL_KIND_RADAR", dr::VALUE_LABEL_KIND_RADAR),
            ("VALUE_LABEL_KIND_RANGE", dr::VALUE_LABEL_KIND_RANGE),
            ("VALUE_LABEL_KIND_FLOW", dr::VALUE_LABEL_KIND_FLOW),
            (
                "VALUE_LABEL_FLOW_LANE_NODES",
                dr::VALUE_LABEL_FLOW_LANE_NODES,
            ),
            (
                "VALUE_LABEL_FLOW_LANE_NODE_COUNT",
                dr::VALUE_LABEL_FLOW_LANE_NODE_COUNT,
            ),
            (
                "VALUE_LABEL_FLOW_LANE_FLAGS",
                dr::VALUE_LABEL_FLOW_LANE_FLAGS,
            ),
            (
                "VALUE_LABEL_FLOW_NODE_WORDS",
                dr::VALUE_LABEL_FLOW_NODE_WORDS,
            ),
            ("VALUE_LABEL_FLOW_ALONG_Y", dr::VALUE_LABEL_FLOW_ALONG_Y),
            ("VALUE_LABEL_FLOW_POLAR", dr::VALUE_LABEL_FLOW_POLAR),
            ("VALUE_LABEL_OUTSIDE", dr::VALUE_LABEL_OUTSIDE),
            ("VALUE_LABEL_INSIDE", dr::VALUE_LABEL_INSIDE),
            ("VALUE_LABEL_AUTO", dr::VALUE_LABEL_AUTO),
            ("VALUE_LABEL_VERTICES", dr::VALUE_LABEL_VERTICES),
            ("MODE_FIELD_EDGES_CELLS", fit::FIELD_EDGES_CELLS_MODE),
            ("MODE_FIELD_EDGES_SAMPLES", fit::FIELD_EDGES_SAMPLES_MODE),
            ("MODE_FIELD_CENTERS_CELLS", fit::FIELD_CENTERS_CELLS_MODE),
            (
                "MODE_FIELD_CENTERS_SAMPLES",
                fit::FIELD_CENTERS_SAMPLES_MODE,
            ),
        ];
        let rust_f32: &[(&str, f32)] = &[
            ("QUAD_MARGIN_PX", dr::MARKER_QUAD_MARGIN_PX),
            ("STROKE_HALF_PX", dr::MARKER_STROKE_HALF_PX),
            ("PLANET_QUAD_EXTENT", crate::gpu_pick::PLANET_QUAD_EXTENT),
            ("CATEGORY_BAR_ROUGHNESS", dr::FLAT_BODY_ROUGHNESS),
        ];
        // The ribbon's lane table and flags (#649): the stops follow the
        // fixed lanes.
        #[cfg(feature = "ribbon")]
        let ribbon_rust: &[(&str, u32)] = {
            use crate::data_render::ribbon;
            &[
                ("RIBBON_LANE_SOURCE", ribbon::RIBBON_LANE_SOURCE as u32),
                ("RIBBON_LANE_TARGET", ribbon::RIBBON_LANE_TARGET as u32),
                ("RIBBON_END_START", ribbon::RIBBON_END_START as u32),
                ("RIBBON_END_END", ribbon::RIBBON_END_END as u32),
                ("RIBBON_END_SEGMENT", ribbon::RIBBON_END_SEGMENT as u32),
                ("RIBBON_END_LANE", ribbon::RIBBON_END_LANE as u32),
                ("RIBBON_LANE_COLOR", ribbon::RIBBON_LANE_COLOR as u32),
                ("RIBBON_LANE_SIZE", ribbon::RIBBON_LANE_SIZE as u32),
                ("RIBBON_LANE_FLAGS", ribbon::RIBBON_LANE_FLAGS as u32),
                ("RIBBON_LANE_PIECES", ribbon::RIBBON_LANE_PIECES as u32),
                (
                    "RIBBON_LANE_CURVATURE",
                    ribbon::RIBBON_LANE_CURVATURE as u32,
                ),
                ("RIBBON_LANE_FIXED", ribbon::RIBBON_LANE_FIXED as u32),
                ("RIBBON_LANE_WIDTH", ribbon::RIBBON_LANE_WIDTH as u32),
                (
                    "RIBBON_LANE_OUTLINE_WIDTH",
                    ribbon::RIBBON_LANE_OUTLINE_WIDTH as u32,
                ),
                (
                    "RIBBON_LANE_OUTLINE_COLOR",
                    ribbon::RIBBON_LANE_OUTLINE_COLOR as u32,
                ),
                ("RIBBON_LANE_Z_MIN", ribbon::RIBBON_LANE_Z_MIN as u32),
                ("RIBBON_LANE_Z_MAX", ribbon::RIBBON_LANE_Z_MAX as u32),
                (
                    "RIBBON_LANE_NAN_COLOR",
                    ribbon::RIBBON_LANE_NAN_COLOR as u32,
                ),
                ("RIBBON_LANE_SIZE_MIN", ribbon::RIBBON_LANE_SIZE_MIN as u32),
                ("RIBBON_LANE_SIZE_MAX", ribbon::RIBBON_LANE_SIZE_MAX as u32),
                ("RIBBON_LANE_SIZE_PX", ribbon::RIBBON_LANE_SIZE_PX as u32),
                (
                    "RIBBON_LANE_STOP_COUNT",
                    ribbon::RIBBON_LANE_STOP_COUNT as u32,
                ),
                ("RIBBON_LANE_STOPS", ribbon::RIBBON_LANES as u32),
                ("RIBBON_FLAG_STROKE", ribbon::RIBBON_FLAG_STROKE),
                ("RIBBON_FLAG_ALONG_Y", ribbon::RIBBON_FLAG_ALONG_Y),
                ("RIBBON_FLAG_ARC_NEGATIVE", ribbon::RIBBON_FLAG_ARC_NEGATIVE),
                ("RIBBON_FLAG_COLOR_MAP", ribbon::RIBBON_FLAG_COLOR_MAP),
                ("RIBBON_FLAG_SIZE_MAP", ribbon::RIBBON_FLAG_SIZE_MAP),
                ("RIBBON_FLAG_OUTLINE", ribbon::RIBBON_FLAG_OUTLINE),
                ("RIBBON_FLAG_SIZE_AREA", ribbon::RIBBON_FLAG_SIZE_AREA),
                ("RIBBON_FLAG_LOG_Z", ribbon::RIBBON_FLAG_LOG_Z),
                ("RIBBON_FLAG_POLAR", ribbon::RIBBON_FLAG_POLAR),
                ("RIBBON_LANE_ABSENT", ribbon::RIBBON_LANE_ABSENT),
                ("RIBBON_CAP_DIVISOR", ribbon::RIBBON_CAP_DIVISOR),
                (
                    "RIBBON_LANE_FLOW_RECORD",
                    ribbon::RIBBON_LANE_FLOW_RECORD as u32,
                ),
                (
                    "RIBBON_LANE_FLOW_NODES",
                    ribbon::RIBBON_LANE_FLOW_NODES as u32,
                ),
                (
                    "RIBBON_LANE_FLOW_NODE_COUNT",
                    ribbon::RIBBON_LANE_FLOW_NODE_COUNT as u32,
                ),
                (
                    "RIBBON_LANE_FLOW_COLOR",
                    ribbon::RIBBON_LANE_FLOW_COLOR as u32,
                ),
                (
                    "RIBBON_LANE_FLOW_SCALE",
                    ribbon::RIBBON_LANE_FLOW_SCALE as u32,
                ),
                (
                    "RIBBON_FLOW_NODE_WORDS",
                    ribbon::RIBBON_FLOW_NODE_WORDS as u32,
                ),
                (
                    "RIBBON_FLOW_RECORD_PAIRS",
                    crate::data_render::column_pool::FLOW_RECORD_PAIRS as u32,
                ),
                ("RIBBON_FLOW_COLOR_SOURCE", ribbon::RIBBON_FLOW_COLOR_SOURCE),
                ("RIBBON_FLOW_COLOR_TARGET", ribbon::RIBBON_FLOW_COLOR_TARGET),
                ("RIBBON_FLAG_FLOW_NODES", ribbon::RIBBON_FLAG_FLOW_NODES),
            ]
        };
        #[cfg(not(feature = "ribbon"))]
        let ribbon_rust: &[(&str, u32)] = &[];
        let mut declared: Vec<(&str, String, u32)> = Vec::new();
        let mut declared_f32: Vec<(&str, String, f32)> = Vec::new();
        for (module_name, assembled) in &every_assembly() {
            let module = parse(module_name, &assembled.source());
            for (_, constant) in module.constants.iter() {
                let Some(name) = &constant.name else {
                    continue;
                };
                match module.global_expressions[constant.init] {
                    wgpu::naga::Expression::Literal(wgpu::naga::Literal::U32(value)) => {
                        declared.push((module_name, name.clone(), value));
                    }
                    wgpu::naga::Expression::Literal(wgpu::naga::Literal::F32(value)) => {
                        declared_f32.push((module_name, name.clone(), value));
                    }
                    _ => {}
                }
            }
        }
        for (name, value) in rust.iter().chain(ribbon_rust) {
            let found: Vec<_> = declared.iter().filter(|(_, n, _)| n == name).collect();
            assert!(!found.is_empty(), "no assembled module declares `{name}`");
            for (module, _, wgsl) in found {
                assert_eq!(
                    wgsl, value,
                    "{module}: `{name}` differs from its Rust constant"
                );
            }
        }
        for (name, value) in rust_f32 {
            let found: Vec<_> = declared_f32.iter().filter(|(_, n, _)| n == name).collect();
            assert!(!found.is_empty(), "no assembled module declares `{name}`");
            for (module, _, wgsl) in found {
                assert_eq!(
                    wgsl.to_bits(),
                    value.to_bits(),
                    "{module}: `{name}` is {wgsl}, its Rust constant {value}"
                );
            }
        }
    }

    /// One WGSL struct and the Rust struct that mirrors it: the members as
    /// (WGSL name, Rust byte offset) and the Rust size.
    struct Mirror {
        module: &'static str,
        wgsl: &'static str,
        size: usize,
        members: Vec<(&'static str, usize)>,
    }

    /// `mirror!("module", "WgslStruct", RustType { same_name, ... }; "wgsl_name" = rust_field + extra, ...)`.
    macro_rules! mirror {
        ($module:literal, $wgsl:literal, $ty:ty { $($field:ident),* $(,)? } $(; $($name:literal = $mapped:ident + $add:literal),* $(,)?)?) => {
            Mirror {
                module: $module,
                wgsl: $wgsl,
                size: std::mem::size_of::<$ty>(),
                members: vec![
                    $((stringify!($field), std::mem::offset_of!($ty, $field)),)*
                    $($(($name, std::mem::offset_of!($ty, $mapped) + $add),)*)?
                ],
            }
        };
    }

    /// A tile matrix reads the bar style map's slots as glyphs (#648): its
    /// `TileGlyphSlot` keeps the slot's stride, so a slot that grows
    /// (#790) grows the glyph too.
    #[cfg(feature = "tile_matrix")]
    #[test]
    fn tile_glyph_slots_keep_the_bar_slot_stride() {
        let source = super::module("tile_matrix").unwrap();
        let module = parse("tile_matrix", &source);
        let span = module
            .types
            .iter()
            .find_map(|(_, ty)| match &ty.inner {
                wgpu::naga::TypeInner::Struct { span, .. }
                    if ty.name.as_deref() == Some("TileGlyphSlot") =>
                {
                    Some(*span as usize)
                }
                _ => None,
            })
            .expect("TileGlyphSlot");
        assert_eq!(
            span,
            std::mem::size_of::<crate::data_render::BarStyleSlotGpu>()
        );
    }

    /// Every uniform and storage struct the Rust side mirrors has, in the
    /// WGSL module that declares it, the same member names at the same byte
    /// offsets (as naga lays the struct out) and the same size as the
    /// `#[repr(C)]` Rust struct.
    #[test]
    fn mirrored_struct_layouts_match_their_rust_twins() {
        // Reads modules that a build without every series kind leaves
        // out (#620).
        if !crate::shader_assembly::EVERY_MODULE_COMPILED {
            return;
        }
        use crate::data_render::vector::VectorParamsGpu;
        use crate::data_render::{
            BarStyleOverrideGpu, BarStyleSlotGpu, CategoryBarParamsGpu, ValueLabelParamsGpu,
        };
        use crate::data_render::{
            ContourLookupMetadataGpu, DataSelectionGpu, FieldParamsGpu, GridColumnGpu, MaterialGpu,
            PointValueMapParamsGpu, PrimitiveStyle, ScatterStyleMapMeta, ScatterStyleOverrideGpu,
            ScatterStyleSlotGpu, ScatterTransform,
        };
        use crate::data_render::{ErrorBarStyleOverrideGpu, ErrorBarStyleSlotGpu};
        use crate::gpu_contour::{AnchorParamsGpu, LabelAnchorGpu, LabelParamsGpu};
        use crate::gpu_data_pick::{DataPickCandidateGpu, DataPickQueryGpu};
        use crate::gpu_pick::types::{PickCandidateGpu, PickQueryParamsGpu};
        use crate::radial::{RadialPickQueryGpu, RadialPickResultGpu, Sector};
        let transform = |module, wgsl| {
            mirror!(
                "",
                "",
                ScatterTransform {
                    data_min,
                    data_max,
                    data_min_lo,
                    data_max_lo,
                    scale_log,
                    pixel_to_ndc,
                    data_to_panel_scale,
                    data_to_panel_offset,
                    style_params,
                    polar_angle,
                    polar_extent,
                    ternary_lt,
                    ternary_r,
                    breaks,
                    break_info,
                    scale_prob,
                    marker_window,
                    fade,
                }
            )
            .with(module, wgsl)
        };
        let slot = |module, wgsl| {
            mirror!("", "", ScatterStyleSlotGpu { color_premul, outline_premul, ground_premul };
                "params" = meta + 0)
            .with(module, wgsl)
        };
        let over = |module, wgsl| {
            mirror!("", "", ScatterStyleOverrideGpu {
                point_index, color_premul, outline_premul, ground_premul
            };
                "_pad0" = _pad + 0, "_pad1" = _pad + 4, "_pad2" = _pad + 8, "params" = meta + 0)
            .with(module, wgsl)
        };
        let bar_slot = |module, wgsl| {
            mirror!("", "", ErrorBarStyleSlotGpu { color_premul }; "params" = meta + 0)
                .with(module, wgsl)
        };
        let bar_over = |module, wgsl| {
            mirror!("", "", ErrorBarStyleOverrideGpu { point_index, color_premul };
                "_pad0" = _pad + 0, "_pad1" = _pad + 4, "_pad2" = _pad + 8, "params" = meta + 0)
            .with(module, wgsl)
        };
        let material =
            |module| mirror!("", "", MaterialGpu { params, finish }).with(module, "Material");
        // The draw and the pick read the same sector layout.
        let sector = |module| {
            mirror!(
                "",
                "",
                Sector {
                    geometry,
                    arc,
                    color,
                    material,
                    detail,
                    rounding,
                    outline,
                    outline_color,
                    effects,
                    light,
                    pattern,
                    pattern_color,
                }
            )
            .with(module, "Sector")
        };
        let meta = |module, wgsl| {
            mirror!(
                "",
                "",
                ScatterStyleMapMeta {
                    style_count,
                    override_count,
                    has_index,
                    _pad
                }
            )
            .with(module, wgsl)
        };
        let mirrors = [
            transform("scatter", "Transform"),
            transform("pick_marker_line", "Transform"),
            mirror!(
                "scatter",
                "Style",
                PrimitiveStyle {
                    color_premul,
                    line_width_px,
                    point_radius_px,
                    cap_half_px,
                    cap_width_px,
                    shape_id,
                    dash_len,
                    series_salt,
                    primitive_flags,
                    dash,
                }
            ),
            mirror!("field", "GridColumn", GridColumnGpu { base, len }),
            mirror!("vector_grid", "GridColumn", GridColumnGpu { base, len }),
            mirror!(
                "field",
                "FieldParams",
                FieldParamsGpu {
                    x_base,
                    y_base,
                    x_len,
                    y_len,
                    cols,
                    rows,
                    level_count,
                    stop_count,
                    flags,
                    opacity,
                    line_width_px,
                    level_color_count,
                    z_min,
                    z_max,
                    image,
                    cell,
                    cell_px,
                    border_color,
                    outline_color,
                }
            ),
            mirror!(
                "field",
                "ContourLookupMetadata",
                ContourLookupMetadataGpu {
                    finite_count,
                    negative_infinity_count,
                }
            ),
            mirror!(
                "scatter",
                "PointValueMapParams",
                PointValueMapParamsGpu {
                    z_min,
                    z_max,
                    size_domain_min,
                    size_domain_max,
                    size_px,
                    flags,
                    stop_count,
                    nan_color_premul,
                }
            ),
            mirror!(
                "line",
                "PointValueMapParams",
                PointValueMapParamsGpu {
                    z_min,
                    z_max,
                    size_domain_min,
                    size_domain_max,
                    size_px,
                    flags,
                    stop_count,
                    nan_color_premul,
                }
            ),
            mirror!(
                "vector_grid",
                "VectorParams",
                VectorParamsGpu {
                    x_base,
                    y_base,
                    x_len,
                    y_len,
                    u_base,
                    u_len,
                    v_base,
                    v_len,
                    c_base,
                    c_len,
                    cols,
                    rows,
                    flags,
                    count,
                    stop_count,
                    pivot,
                    scale,
                    width_px,
                    head_length_px,
                    head_width_px,
                    min_length_px,
                    aa_px,
                    spacing_px,
                    pad1,
                    height_base,
                    height_len,
                    w_base,
                    w_len,
                    z_min,
                    z_max,
                    nan_color_premul,
                }
            ),
            material("bar"),
            material("radial"),
            material("radial_pick"),
            sector("radial"),
            sector("radial_pick"),
            mirror!(
                "radial_pick",
                "RadialPickQuery",
                RadialPickQueryGpu { pixel, count, rest }
            ),
            mirror!(
                "radial_pick",
                "RadialPickResult",
                RadialPickResultGpu {
                    index,
                    hit,
                    t,
                    reserved
                }
            ),
            slot("scatter", "ScatterStyleSlot"),
            over("scatter", "ScatterStyleOverride"),
            meta("scatter", "ScatterStyleMapMeta"),
            bar_slot("errorbar", "ErrorBarStyleSlot"),
            bar_over("errorbar", "ErrorBarStyleOverride"),
            meta("errorbar", "ErrorBarStyleMapMeta"),
            slot("pick_marker", "PickScatterStyleSlot"),
            over("pick_marker", "PickScatterStyleOverride"),
            // The error-bar rows share the marker rows' buffers and bytes.
            bar_slot("pick_marker", "ErrorBarStyleSlot"),
            bar_slot("pick_marker_line", "ErrorBarStyleSlot"),
            mirror!(
                "bar",
                "BarStyleSlot",
                BarStyleSlotGpu {
                    fill_color_premul,
                    border_color_premul,
                    params,
                    material,
                    finish,
                    pattern,
                    pattern_color,
                }
            ),
            mirror!("bar", "BarStyleOverride", BarStyleOverrideGpu {
                bin_index, fill_color_premul, border_color_premul, params, material, finish,
                pattern, pattern_color,
            }; "_pad0" = _pad + 0, "_pad1" = _pad + 4, "_pad2" = _pad + 8),
            meta("bar", "BarStyleMapMeta"),
            mirror!(
                "bar",
                "CategoryBarParams",
                CategoryBarParamsGpu {
                    positions,
                    count,
                    member,
                    members,
                    mode,
                    horizontal,
                    gap_px,
                    group_width,
                    corner_radius_px,
                    emphasis,
                    scale,
                    seed,
                    slot_half,
                    wedge,
                    slot,
                    slots,
                    genomic_segment,
                    category_order,
                    stack_order,
                    pattern,
                    pattern_color,
                    gap_fraction,
                    flags,
                    baseline,
                }
            ),
            transform("bar", "Transform"),
            mirror!(
                "bar",
                "DataSelection",
                DataSelectionGpu {
                    color_premul,
                    metrics,
                    indices
                }
            ),
            mirror!(
                "field",
                "DataSelection",
                DataSelectionGpu {
                    color_premul,
                    metrics,
                    indices
                }
            ),
            mirror!(
                "field",
                "DataPickQuery",
                DataPickQueryGpu {
                    cursor_ndc_t,
                    limits,
                    data,
                    bases,
                    baseline,
                }
            ),
            mirror!(
                "field",
                "DataPickCandidate",
                DataPickCandidateGpu {
                    valid,
                    paint_order,
                    kind,
                    index0,
                    index1,
                    index2,
                    distance_px,
                    primitive_order,
                }
            ),
            mirror!(
                "pick_marker_line",
                "PickQueryParams",
                PickQueryParamsGpu {
                    transform,
                    cursor_chart,
                    chart_limits,
                    scatter_line,
                    data,
                    style,
                    series,
                    stream,
                    line,
                    size_map,
                    size_domain,
                    size_px,
                    line_px,
                    line_dash,
                    styled,
                    vector,
                    vector_px,
                    vector_min,
                    errorbar,
                    errorbar_lanes,
                    errorbar_rows,
                    errorbar_px,
                    area,
                    area_baseline,
                    category,
                    category_slot,
                    stem,
                    stem_dash,
                    stem_info,
                    order,
                }
            ),
            mirror!(
                "pick_gate",
                "PickCandidate",
                PickCandidateGpu {
                    valid,
                    series_order,
                    point_index,
                    primitive_kind,
                    primitive_index,
                    distance_sq,
                    distance_px,
                    _pad,
                }
            ),
            // `projection_steps` is the reserved lane the Rust side calls `_pad0`.
            mirror!("contour_anchor", "AnchorParams", AnchorParamsGpu {
                lattice_x, lattice_y, level_count, kept_capacity, area_x, area_y, area_w, area_h,
                clip_x, clip_y, clip_w, clip_h, spacing_px, label_h_px, label_vertices,
            }; "projection_steps" = _pad0 + 0),
            mirror!(
                "contour_anchor",
                "LabelAnchor",
                LabelAnchorGpu {
                    x,
                    y,
                    dir,
                    level,
                    width_px
                }
            ),
            mirror!(
                "bar",
                "ValueLabelParams",
                ValueLabelParamsGpu {
                    atlas,
                    shape,
                    metrics,
                    selection_color,
                    selection,
                    radar,
                    ring,
                    ink_dark,
                    ink_light,
                    ink_back,
                    ink_base,
                }
            ),
            mirror!(
                "bar",
                "LabelParams",
                LabelParamsGpu {
                    atlas_w,
                    atlas_h,
                    cell_stride_w,
                    cell_stride_h,
                    columns,
                    rows,
                    gutter,
                    level_count,
                }
            ),
            mirror!(
                "contour_label",
                "LabelParams",
                LabelParamsGpu {
                    atlas_w,
                    atlas_h,
                    cell_stride_w,
                    cell_stride_h,
                    columns,
                    rows,
                    gutter,
                    level_count,
                }
            ),
        ];
        for mirror in mirrors {
            let source = super::module(mirror.module).unwrap();
            let module = parse(mirror.module, &source);
            let (members, span) = module
                .types
                .iter()
                .find_map(|(_, ty)| match &ty.inner {
                    wgpu::naga::TypeInner::Struct { members, span }
                        if ty.name.as_deref() == Some(mirror.wgsl) =>
                    {
                        Some((members.clone(), *span))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{}: no struct `{}`", mirror.module, mirror.wgsl));
            let mut wgsl: Vec<(String, usize)> = members
                .iter()
                .map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize))
                .collect();
            let mut rust: Vec<(String, usize)> = mirror
                .members
                .iter()
                .map(|(name, offset)| (name.to_string(), *offset))
                .collect();
            wgsl.sort_by_key(|(_, offset)| *offset);
            rust.sort_by_key(|(_, offset)| *offset);
            assert_eq!(wgsl, rust, "{}: `{}` members", mirror.module, mirror.wgsl);
            assert_eq!(
                span as usize, mirror.size,
                "{}: `{}` size",
                mirror.module, mirror.wgsl
            );
        }
    }

    impl Mirror {
        fn with(self, module: &'static str, wgsl: &'static str) -> Self {
            Mirror {
                module,
                wgsl,
                size: self.size,
                members: self.members,
            }
        }
    }

    /// Every module's source is its fragment files concatenated in the
    /// listed order, one newline between two, each file verbatim.
    #[test]
    fn every_module_is_its_fragments_concatenated() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for (name, assembled) in &every_assembly() {
            let parts: Vec<String> = assembled
                .fragments
                .iter()
                .map(|fragment| std::fs::read_to_string(src.join(fragment)).unwrap())
                .collect();
            assert_eq!(assembled.source(), parts.join("\n"), "{name}");
        }
    }

    /// Every fragment a module splices is the text of the file it names,
    /// stored once: two modules that splice one file refer to the same
    /// `static` ([`super::fragment_ref`]). Every file the table lists is
    /// spliced by some module (#620).
    #[test]
    fn every_fragment_is_in_the_table() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let all = every_assembly();
        for (name, assembled) in &all {
            assert_eq!(assembled.fragments.len(), assembled.texts.len(), "{name}");
            for (fragment, &text) in assembled.fragments.iter().zip(assembled.texts) {
                assert_eq!(
                    *text,
                    std::fs::read_to_string(src.join(fragment)).unwrap(),
                    "{name}"
                );
                assert!(
                    std::ptr::eq(text, super::fragment_ref(fragment)),
                    "{name}: {fragment} is not the table's one copy"
                );
            }
        }
        for path in &super::FRAGMENT_PATHS {
            assert!(
                all.iter()
                    .any(|(_, assembled)| assembled.fragments.contains(path)),
                "{path} is listed but no module splices it"
            );
        }
    }

    /// Every name in [`super::MODULES`] is listed once.
    #[test]
    fn assembled_module_names_are_unique() {
        for (i, (name, _)) in super::MODULES.iter().enumerate() {
            assert!(
                super::MODULES[..i].iter().all(|(other, _)| other != name),
                "{name} is listed twice"
            );
        }
    }
}
