//! A protein–RNA cartoon on a 3D chart (`DataRenderType::Cartoon`, #562),
//! with the RNA's bases as licorice from a molecule series beside it.
//! - `complex` writes `gallery-cartoon.png`: a synthetic model, not the
//!   deposited coordinates of any PDB entry, sized like the U1A–RNA
//!   complex 1URN. The host builds it from ideal elements
//!   (`tests/support/cartoon_scene.rs`): a 91-residue protein whose
//!   three-stranded antiparallel β-sheet (3.3 Å per residue, pleated
//!   ±0.9 Å) packs against two α-helices behind it (3.6 residues per turn,
//!   1.5 Å rise, 2.3 Å radius), joined by coil, and a 21-nucleotide RNA strand on
//!   an A-form helix (8.7 Å phosphorus radius, 2.8 Å rise, 32.7° twist)
//!   whose bases are small rings of atoms reaching in towards its axis. The
//!   host assigns every residue's secondary structure and chain; the
//!   renderer draws the trace's coil as a tube, the helices as ribbons, the
//!   strands as arrows and the RNA backbone as a tube, and the bases with
//!   the host's bonds as licorice.
//!
//! cargo run --locked -p figgy-renderer --example cartoon_complex -- target/cartoon
#[path = "../tests/support/cartoon_scene.rs"]
mod cartoon_scene;
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
use gallery::Result;
use renderer::{
    CartoonSeries, CartoonStyle, DataRenderType, Material, MoleculeBonds, MoleculeRepresentation,
    MoleculeSeries, MoleculeStyle, Renderer, SeriesConfig, View3d,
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
        ("base-x", &bases.x),
        ("base-y", &bases.y),
        ("base-z", &bases.z),
        ("base-el", &bases.element),
    ] {
        r.add_column(id, values)?;
    }
    r.add_column("base-from", &bases.from)?;
    r.add_column("base-to", &bases.to)?;

    let mut chart = gallery::chart(
        "Protein–RNA complex, cartoon",
        "x (Å)",
        "y (Å)",
        (1000, 900),
    );
    let config = chart.config_mut();
    config.legend.visible = false;
    // One span on every axis and a cubic box, so the model keeps its shape.
    let extent = cartoon_scene::extent(&trace);
    let span = extent.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max) + 6.0;
    for (k, axis) in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ]
    .into_iter()
    .enumerate()
    {
        let mid = 0.5 * (extent[k].0 + extent[k].1);
        axis.min = (mid - 0.5 * span).floor();
        axis.max = axis.min + span.ceil();
        axis.major_spacing = 20.0;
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
    config.set_view_3d(Some(
        View3d::new()
            .with_azimuth_degrees(-62.0)
            .with_elevation_degrees(34.0)
            .with_box_aspect(Some([1.0, 1.0, 1.0])),
    ));
    let series = vec![
        SeriesConfig::cartoon("protein-rna", "ca-x", "ca-y", "ca-z", "ss").with_render_type(
            DataRenderType::Cartoon(
                CartoonSeries::new("ss")
                    .with_chain(Some("chain".into()))
                    .with_style(Some(
                        CartoonStyle::new()
                            .with_material(Material::Ceramic)
                            .with_gloss(0.6),
                    )),
            ),
        ),
        SeriesConfig::molecule("bases", "base-x", "base-y", "base-z", "base-el").with_render_type(
            DataRenderType::Molecule(
                MoleculeSeries::new("base-el")
                    .with_bonds(Some(MoleculeBonds::new("base-from", "base-to")))
                    .with_style(Some(
                        MoleculeStyle::new()
                            .with_representation(MoleculeRepresentation::Licorice)
                            .with_bond_radius(0.22),
                    )),
            ),
        ),
    ];
    gallery::save(r, &mut chart, &series, &out.join("gallery-cartoon.png"))
}

fn main() -> Result {
    let out = gallery::output_directory("target/cartoon")?;
    gallery::with_renderer(|r| complex_scene(r, &out))
}
