//! A protein–RNA cartoon on a 3D chart (`DataRenderType::Cartoon`, #562),
//! with the RNA's nucleotides as licorice from a molecule series beside it.
//! - `complex` writes `gallery-cartoon.png` at 2x, lit for print (#564):
//!   the U1A–RNA complex of
//!   PDB entry 1URN (Oubridge et al., Nature 372, 1994; wwPDB data, CC0
//!   1.0), embedded as host data in `support/pdb_1urn.rs`. The host reads
//!   chain A's Cα trace and the secondary structure of the entry's HELIX
//!   and SHEET records, chain P's backbone trace (its P atoms) and its
//!   nucleotides' atoms, and finds the bonds between atoms closer than
//!   1.9 Å, as a file reader would. The renderer draws the protein's coil
//!   as a tube, its α-helices as ribbons and its β-strands as arrows, the
//!   RNA backbone as a tube, and the nucleotides as licorice.
//!
//! cargo run --locked -p figgy-renderer --example cartoon_complex -- target/cartoon
#[path = "../tests/support/cartoon_scene.rs"]
mod cartoon_scene;
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
use gallery::Result;
use renderer::{
    CartoonColor, CartoonSeries, CartoonStyle, DataRenderType, Material, MoleculeBonds,
    MoleculeRepresentation, MoleculeSeries, MoleculeStyle, Renderer, SeriesConfig, View3d,
    view3d::{AmbientOcclusion, DepthCue, Outline3d},
};
use std::path::Path;

fn complex_scene(r: &mut Renderer, out: &Path) -> Result {
    let (trace, bases) = cartoon_scene::complex();
    for (id, values) in [
        ("ca-x", &trace.x),
        ("ca-y", &trace.y),
        ("ca-z", &trace.z),
        ("ss", &trace.structure),
        ("chain", &trace.chain),
        ("nt-x", &bases.x),
        ("nt-y", &bases.y),
        ("nt-z", &bases.z),
        ("nt-el", &bases.element),
    ] {
        r.add_column(id, values)?;
    }
    r.add_column("nt-from", &bases.from)?;
    r.add_column("nt-to", &bases.to)?;

    let mut chart = gallery::chart("U1A–RNA complex (PDB 1URN)", "x (Å)", "y (Å)", (900, 1000));
    let config = chart.config_mut();
    config.legend.visible = false;
    // Each axis spans the structure with a small margin and the box takes
    // the spans' proportions, so the model keeps its shape and fills the
    // panel.
    let extent = cartoon_scene::extent(&trace);
    let mut spans = [0.0; 3];
    for (k, axis) in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ]
    .into_iter()
    .enumerate()
    {
        let (lo, hi) = extent[k];
        axis.min = (lo - 3.0).floor();
        axis.max = (hi + 3.0).ceil();
        axis.major_spacing = 10.0;
        spans[k] = axis.max - axis.min;
    }
    // The z axis takes the x axis' title and label look.
    config.right_y.title_option = config.bottom_x.title_option.clone();
    config.right_y.label_style = config.bottom_x.label_style.clone();
    config.right_y.title_option.text = renderer::text::RichText::plain(
        "z (Å)",
        config.bottom_x.title_option.text.color,
        config.bottom_x.title_option.text.font_size,
        "",
    );
    let largest = spans.iter().copied().fold(0.0, f64::max);
    config.set_view_3d(Some(
        View3d::new()
            .with_azimuth_degrees(AZIMUTH)
            .with_elevation_degrees(ELEVATION)
            .with_box_aspect(Some(spans.map(|s| s / largest)))
            // The publication look (#564): far parts fade, silhouettes and
            // overlaps are outlined, and packed parts darken.
            .with_depth_cue(Some(DepthCue::new()))
            .with_outline(Some(Outline3d::new()))
            .with_ambient_occlusion(Some(AmbientOcclusion::new())),
    ));
    let series = vec![
        SeriesConfig::cartoon("u1a", "ca-x", "ca-y", "ca-z", "ss").with_render_type(
            DataRenderType::Cartoon(
                CartoonSeries::new("ss")
                    .with_chain(Some("chain".into()))
                    .with_style(Some(
                        CartoonStyle::new()
                            .with_color(CartoonColor::Structure)
                            .with_material(Material::Ceramic)
                            .with_gloss(0.6),
                    )),
            ),
        ),
        SeriesConfig::molecule("nucleotides", "nt-x", "nt-y", "nt-z", "nt-el").with_render_type(
            DataRenderType::Molecule(
                MoleculeSeries::new("nt-el")
                    .with_bonds(Some(MoleculeBonds::new("nt-from", "nt-to")))
                    .with_style(Some(
                        MoleculeStyle::new()
                            .with_representation(MoleculeRepresentation::Licorice)
                            .with_bond_radius(0.25),
                    )),
            ),
        ),
    ];
    gallery::save_at(
        r,
        &mut chart,
        &series,
        &out.join("gallery-cartoon.png"),
        2.0,
    )
}

/// The camera: the β-sheet's face and the RNA loop on it.
const AZIMUTH: f64 = 30.0;
const ELEVATION: f64 = 16.0;

fn main() -> Result {
    let out = gallery::output_directory("target/cartoon")?;
    gallery::with_renderer(|r| complex_scene(r, &out))
}
