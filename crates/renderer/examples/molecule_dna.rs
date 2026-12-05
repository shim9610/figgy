//! A molecule on a 3D chart (`DataRenderType::Molecule`, #560): the host
//! supplies the atom coordinates, the atomic numbers and the bonds; the
//! renderer draws the atoms as spheres and the bonds as cylinders, ray-cast
//! impostors shaded with the shared material.
//! - `dna` writes `gallery-molecule.png`: a synthetic B-DNA dodecamer
//!   shaped like PDB 1BNA (two strands of twelve nucleotides and six ions,
//!   486 atoms) as ball-and-stick in element colours, its bonds the pairs of
//!   atoms the host finds closer than 1.9 Å, as a file reader would.
//!
//! cargo run --locked -p figgy-renderer --example molecule_dna -- target/molecule
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
use gallery::Result;
use renderer::{
    DataRenderType, Material, MoleculeBonds, MoleculeSeries, MoleculeStyle, Renderer, SeriesConfig,
    View3d,
};
use std::path::Path;

/// One nucleotide's atoms in its own frame: (element, radius from the helix
/// axis in Å, angle offset in degrees, height offset in Å). The backbone
/// sits near 9 Å, the sugar near 7 Å and the base reaches in towards the
/// axis, as in B-DNA.
const NUCLEOTIDE: [(f64, f64, f64, f64); 20] = [
    (15.0, 8.9, 0.0, 0.0),
    (8.0, 9.9, -6.0, 0.6),
    (8.0, 9.6, 7.0, -0.6),
    (8.0, 8.6, -8.0, -1.0),
    (6.0, 8.3, -16.0, -1.5),
    (6.0, 7.6, -22.0, -1.0),
    (8.0, 7.0, -14.0, -0.6),
    (6.0, 6.6, -28.0, -0.4),
    (8.0, 6.8, -36.0, -1.4),
    (6.0, 5.8, -20.0, 0.2),
    (6.0, 5.6, -10.0, 0.4),
    (7.0, 4.6, -12.0, 0.3),
    (6.0, 3.6, -20.0, 0.3),
    (7.0, 2.8, -10.0, 0.3),
    (6.0, 3.2, 6.0, 0.3),
    (6.0, 4.3, 12.0, 0.3),
    (8.0, 2.4, -32.0, 0.3),
    (7.0, 1.8, 18.0, 0.3),
    (6.0, 4.8, -2.0, 0.3),
    (8.0, 5.3, 24.0, 0.3),
];

/// The atoms (x, y, z in Å and atomic number) of `copies` dodecamers, the
/// k-th shifted by 30 Å steps on a square lattice.
fn dna(copies: usize) -> (Vec<[f64; 3]>, Vec<f64>) {
    let per_copy = 24 * NUCLEOTIDE.len() + 6;
    let side = (copies as f64).sqrt().ceil() as usize;
    let mut atoms = Vec::with_capacity(copies * per_copy);
    let mut elements = Vec::with_capacity(copies * per_copy);
    for copy in 0..copies {
        let (ox, oy) = ((copy % side) as f64 * 30.0, (copy / side) as f64 * 30.0);
        for strand in 0..2 {
            for n in 0..12 {
                let step = n as f64;
                let twist = (36.0 * step + if strand == 1 { 180.0 } else { 0.0 }).to_radians();
                let rise = 3.38 * step;
                for &(element, r, angle, dz) in &NUCLEOTIDE {
                    let a = twist + angle.to_radians() * if strand == 1 { -1.0 } else { 1.0 };
                    atoms.push([ox + r * a.cos(), oy + r * a.sin(), rise + dz]);
                    elements.push(element);
                }
            }
        }
        // Six ions along the groove, as 1BNA's few non-water heteroatoms.
        for k in 0..6 {
            let a = (60.0 * k as f64).to_radians();
            atoms.push([ox + 11.0 * a.cos(), oy + 11.0 * a.sin(), 6.0 * k as f64]);
            elements.push(11.0);
        }
    }
    (atoms, elements)
}

/// The host's bonds: every pair of atoms of one copy closer than 1.9 Å.
fn bonds(atoms: &[[f64; 3]], per_copy: usize) -> (Vec<u32>, Vec<u32>) {
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for start in (0..atoms.len()).step_by(per_copy) {
        let end = (start + per_copy).min(atoms.len());
        for i in start..end {
            for j in i + 1..end {
                let d = (0..3)
                    .map(|k| (atoms[i][k] - atoms[j][k]).powi(2))
                    .sum::<f64>();
                if d < 1.9 * 1.9 {
                    from.push(i as u32);
                    to.push(j as u32);
                }
            }
        }
    }
    (from, to)
}

fn dna_scene(r: &mut Renderer, out: &Path) -> Result {
    let (atoms, elements) = dna(1);
    let (from, to) = bonds(&atoms, atoms.len());
    for (k, id) in ["dna-x", "dna-y", "dna-z"].into_iter().enumerate() {
        r.add_column(id, &atoms.iter().map(|a| a[k]).collect::<Vec<f64>>())?;
    }
    r.add_column("dna-el", &elements)?;
    r.add_column("dna-from", &from)?;
    r.add_column("dna-to", &to)?;

    let mut chart = gallery::chart(
        "B-DNA dodecamer, ball-and-stick",
        "x (Å)",
        "y (Å)",
        (1000, 900),
    );
    let config = chart.config_mut();
    config.legend.visible = false;
    // The helix stands 40 Å tall and 20 Å wide: the box keeps those
    // proportions, so the spans per box side are equal and the molecule
    // keeps its shape.
    let (half_width, height) = (12.5, 42.0);
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.min = -half_width;
        axis.max = half_width;
        axis.major_spacing = 10.0;
    }
    config.right_y.min = -2.0;
    config.right_y.max = height - 2.0;
    config.right_y.major_spacing = 10.0;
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
            .with_azimuth_degrees(-35.0)
            .with_elevation_degrees(12.0)
            .with_box_aspect(Some([1.0, 1.0, height / (2.0 * half_width)])),
    ));
    let series = vec![
        SeriesConfig::molecule("dna", "dna-x", "dna-y", "dna-z", "dna-el").with_render_type(
            DataRenderType::Molecule(
                MoleculeSeries::new("dna-el")
                    .with_bonds(Some(MoleculeBonds::new("dna-from", "dna-to")))
                    .with_style(Some(
                        MoleculeStyle::new()
                            .with_atom_scale(0.3)
                            .with_bond_radius(0.18)
                            .with_material(Material::Ceramic)
                            .with_gloss(0.6),
                    )),
            ),
        ),
    ];
    gallery::save(r, &mut chart, &series, &out.join("gallery-molecule.png"))
}

fn main() -> Result {
    let out = gallery::output_directory("target/molecule")?;
    gallery::with_renderer(|r| dna_scene(r, &out))
}
