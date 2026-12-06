//! A molecule on a 3D chart (`DataRenderType::Molecule`, #560): the host
//! supplies the atom coordinates, the atomic numbers and the bonds; the
//! renderer draws the atoms as spheres and the bonds as cylinders, ray-cast
//! impostors shaded with the shared material.
//! - `dna` writes `gallery-molecule.png`, lit for print (#564): a
//!   synthetic B-DNA model, not the
//!   deposited coordinates of any PDB entry. It has the twelve base pairs of
//!   the Dickerson dodecamer sequence (CGCGAATTCGCG, 486 atoms without
//!   hydrogens), built from the standard base geometry of the base-pair
//!   reference frame (Olson et al., J. Mol. Biol. 313, 2001) and one
//!   sugar-phosphate template fitted to standard bond lengths, placed on an
//!   ideal helix of 36° twist and 3.38 Å rise. The O3' of each nucleotide
//!   lies within bond distance of the next P, so each strand is one chain.
//!   It is drawn as ball-and-stick in element colours, its bonds the pairs
//!   of atoms the host finds closer than 1.9 Å, as a file reader would.
//!
//! cargo run --locked -p figgy-renderer --example molecule_dna -- target/molecule
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
use gallery::Result;
use renderer::{
    DataRenderType, Material, MoleculeBonds, MoleculeSeries, MoleculeStyle, Renderer, SeriesConfig,
    View3d,
    view3d::{AmbientOcclusion, DepthCue, Outline3d},
};
use std::path::Path;

/// The helix: twist (degrees) and rise (Å) per base pair.
const TWIST: f64 = 36.0;
const RISE: f64 = 3.38;

/// The sugar-phosphate atoms of a strand I nucleotide in its base-pair
/// frame (x towards the major groove, y towards strand I, z along the helix
/// axis), as (atomic number, [x, y, z] in Å): P, OP1, OP2, O5', C5', C4',
/// O4', C3', O3', C2'. C1' is the base's first atom.
const BACKBONE: [(f64, [f64; 3]); 10] = [
    (15.0, [-2.916, 8.462, -4.223]), // P
    (8.0, [-2.763, 9.913, -4.501]),  // OP1
    (8.0, [-3.469, 7.621, -5.309]),  // OP2
    (8.0, [-3.850, 8.302, -2.939]),  // O5'
    (6.0, [-4.177, 6.923, -2.750]),  // C5'
    (6.0, [-3.913, 6.525, -1.318]),  // C4'
    (8.0, [-2.515, 6.164, -1.160]),  // O4'
    (6.0, [-4.669, 5.230, -1.008]),  // C3'
    (8.0, [-5.880, 5.519, -0.318]),  // O3'
    (6.0, [-3.729, 4.466, -0.088]),  // C2'
];

/// The base atoms in the same frame, as (atomic number, x, y in Å), the base
/// plane at z = 0; the first is C1'.
const ADENINE: [(f64, f64, f64); 11] = [
    (6.0, -2.479, 5.346), // C1'
    (7.0, -1.291, 4.498), // N9
    (6.0, 0.024, 4.897),  // C8
    (7.0, 0.877, 3.902),  // N7
    (6.0, 0.071, 2.771),  // C5
    (6.0, 0.369, 1.398),  // C6
    (7.0, 1.611, 0.909),  // N6
    (7.0, -0.668, 0.532), // N1
    (6.0, -1.912, 1.023), // C2
    (7.0, -2.320, 2.290), // N3
    (6.0, -1.267, 3.124), // C4
];
const GUANINE: [(f64, f64, f64); 12] = [
    (6.0, -2.477, 5.399), // C1'
    (7.0, -1.289, 4.551), // N9
    (6.0, 0.023, 4.962),  // C8
    (7.0, 0.870, 3.969),  // N7
    (6.0, 0.071, 2.833),  // C5
    (6.0, 0.424, 1.460),  // C6
    (8.0, 1.554, 0.955),  // O6
    (7.0, -0.700, 0.641), // N1
    (6.0, -1.999, 1.087), // C2
    (7.0, -2.949, 0.139), // N2
    (7.0, -2.342, 2.364), // N3
    (6.0, -1.265, 3.177), // C4
];
const THYMINE: [(f64, f64, f64); 10] = [
    (6.0, -2.481, 5.354), // C1'
    (7.0, -1.284, 4.500), // N1
    (6.0, -1.462, 3.135), // C2
    (8.0, -2.562, 2.608), // O2
    (7.0, -0.298, 2.407), // N3
    (6.0, 0.994, 2.897),  // C4
    (8.0, 1.944, 2.119),  // O4
    (6.0, 1.106, 4.338),  // C5
    (6.0, 2.466, 4.961),  // C7
    (6.0, -0.024, 5.057), // C6
];
const CYTOSINE: [(f64, f64, f64); 9] = [
    (6.0, -2.477, 5.402), // C1'
    (7.0, -1.285, 4.542), // N1
    (6.0, -1.472, 3.158), // C2
    (8.0, -2.628, 2.709), // O2
    (7.0, -0.391, 2.344), // N3
    (6.0, 0.837, 2.868),  // C4
    (7.0, 1.875, 2.027),  // N4
    (6.0, 1.056, 4.275),  // C5
    (6.0, -0.023, 5.068), // C6
];

const SEQUENCE: &[u8; 12] = b"CGCGAATTCGCG";

fn base(letter: u8) -> &'static [(f64, f64, f64)] {
    match letter {
        b'A' => &ADENINE,
        b'G' => &GUANINE,
        b'T' => &THYMINE,
        _ => &CYTOSINE,
    }
}

fn complement(letter: u8) -> u8 {
    match letter {
        b'A' => b'T',
        b'T' => b'A',
        b'G' => b'C',
        _ => b'G',
    }
}

/// The atoms (x, y, z in Å) and atomic numbers of both strands. Base pair
/// `level` is turned by `level` twists and raised by `level` rises; strand II
/// is strand I's nucleotide turned 180° about the pair's x axis (the dyad),
/// so it runs the other way. A 5' end has no phosphate.
fn dna() -> (Vec<[f64; 3]>, Vec<f64>) {
    let mut atoms = Vec::new();
    let mut elements = Vec::new();
    for strand in 0..2 {
        for (level, &letter) in SEQUENCE.iter().enumerate() {
            let (letter, five_prime) = if strand == 0 {
                (letter, level == 0)
            } else {
                (complement(letter), level == SEQUENCE.len() - 1)
            };
            let (sin, cos) = (TWIST * level as f64).to_radians().sin_cos();
            let mut place = |element: f64, [x, y, z]: [f64; 3]| {
                let (y, z) = if strand == 0 { (y, z) } else { (-y, -z) };
                atoms.push([
                    cos * x - sin * y,
                    sin * x + cos * y,
                    z + RISE * level as f64,
                ]);
                elements.push(element);
            };
            let skip = if five_prime { 3 } else { 0 };
            for &(element, p) in &BACKBONE[skip..] {
                place(element, p);
            }
            for &(element, x, y) in base(letter) {
                place(element, [x, y, 0.0]);
            }
        }
    }
    (atoms, elements)
}

/// The host's bonds: every pair of atoms closer than 1.9 Å.
fn bonds(atoms: &[[f64; 3]]) -> (Vec<u32>, Vec<u32>) {
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for i in 0..atoms.len() {
        for j in i + 1..atoms.len() {
            let d = (0..3)
                .map(|k| (atoms[i][k] - atoms[j][k]).powi(2))
                .sum::<f64>();
            if d < 1.9 * 1.9 {
                from.push(i as u32);
                to.push(j as u32);
            }
        }
    }
    (from, to)
}

fn dna_scene(r: &mut Renderer, out: &Path) -> Result {
    let (atoms, elements) = dna();
    let (from, to) = bonds(&atoms);
    for (k, id) in ["dna-x", "dna-y", "dna-z"].into_iter().enumerate() {
        r.add_column(id, &atoms.iter().map(|a| a[k]).collect::<Vec<f64>>())?;
    }
    r.add_column("dna-el", &elements)?;
    r.add_column("dna-from", &from)?;
    r.add_column("dna-to", &to)?;

    let mut chart = gallery::chart("B-DNA, ball-and-stick", "x (Å)", "y (Å)", (1000, 900));
    let config = chart.config_mut();
    config.legend.visible = false;
    // The helix stands 43 Å tall and 21 Å wide: the box keeps those
    // proportions, so the spans per box side are equal and the molecule
    // keeps its shape.
    let (half_width, height) = (12.5, 46.0);
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.min = -half_width;
        axis.max = half_width;
        axis.major_spacing = 10.0;
    }
    config.right_y.min = -4.0;
    config.right_y.max = height - 4.0;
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
            .with_box_aspect(Some([1.0, 1.0, height / (2.0 * half_width)]))
            // The publication look (#564): far parts fade, silhouettes and
            // overlaps are outlined, and packed parts darken.
            .with_depth_cue(Some(DepthCue::new()))
            // A thin grey line: ball-and-stick atoms stand apart on the
            // background, so every atom has a silhouette.
            .with_outline(Some(
                Outline3d::new()
                    .with_width(0.5)
                    .with_color(renderer::Color::rgb(0.35, 0.35, 0.38)),
            ))
            .with_ambient_occlusion(Some(AmbientOcclusion::new())),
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
                            .with_material(Material::Matte)
                            .with_gloss(0.15),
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
