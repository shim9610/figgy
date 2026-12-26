//! A predicted aligned error (PAE) matrix linked to the structure it scores
//! (#667), built from existing parts: a heatmap, a cartoon and linked
//! selection (#651).
//! - `render` writes `gallery-pae-matrix.png` and `gallery-pae-structure.png`.
//!   The host holds a structure prediction of the U1A protein (chain A of
//!   PDB entry 1URN, Oubridge et al., Nature 372, 1994; wwPDB data, CC0
//!   1.0): its Cα trace and secondary structure, a confidence per residue
//!   (pLDDT, 0–100) and the PAE matrix, the expected error in Å at residue
//!   `j` when the prediction is aligned on residue `i`. The values here are
//!   illustrative, computed by the host from the trace (a prediction file
//!   would supply them); the renderer only colours and draws them.
//! - The matrix is a heatmap of residue `i` (x) against residue `j` (y).
//!   The host picks the block where the first helix is aligned and the
//!   second scored, as a box selection would, reads the picked cells back
//!   with `ChartRef::selected_rows` (cell `j × n + i`), turns them into the
//!   residues they name and writes those into a row set. The cartoon,
//!   coloured by pLDDT in the AlphaFold bands, highlights them through
//!   `highlight_rows`.
//!
//! cargo run --locked -p figgy-renderer --example alphafold_pae -- target/alphafold_pae
#[path = "../tests/support/cartoon_scene.rs"]
mod cartoon_scene;
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
use cartoon_scene::{COIL, HELIX};
use gallery::Result;
use renderer::data_config::MatrixRef;
use renderer::{
    CartoonColor, CartoonSeries, CartoonStyle, Color, ColorMap, DataRenderType,
    DataSelectionsConfig, Material, PickedDataRef, Renderer, RowSetSource, SeriesConfig, View3d,
    view3d::{AmbientOcclusion, DepthCue, Outline3d},
};
use std::path::Path;

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// The AlphaFold pLDDT bands over 0–100 as evenly spaced stops, 5 units
/// apart: below 50 orange, 50–70 yellow, 70–90 light blue, above 90 dark
/// blue.
fn plddt_bands() -> ColorMap {
    let stops = (0..21)
        .map(|k| match k * 5 {
            v if v < 50 => rgb(255, 125, 69),
            v if v < 70 => rgb(255, 219, 19),
            v if v < 90 => rgb(101, 203, 243),
            _ => rgb(0, 83, 214),
        })
        .collect();
    ColorMap::Custom { stops }
}

/// The colourbar of `chart` over `min..max`.
fn colorbar(chart: &mut renderer::Chart, map: ColorMap, max: f64, spacing: f64) {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = map;
    bar.axis.min = 0.0;
    bar.axis.max = max;
    bar.axis.major_spacing = spacing;
    chart.config_mut().colorbar = Some(bar);
}

/// The runs of rows whose code is `code`, as `start..end`.
fn runs(structure: &[f64], code: f64) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &s) in structure.iter().chain([&f64::NAN]).enumerate() {
        match (s == code, start) {
            (true, None) => start = Some(i),
            (false, Some(from)) => {
                out.push(from..i);
                start = None;
            }
            _ => {}
        }
    }
    out
}

pub fn render(r: &mut Renderer, out: &Path) -> Result {
    // The protein: chain A of the complex, its first chain.
    let (trace, _) = cartoon_scene::complex();
    let n = trace
        .chain
        .iter()
        .take_while(|&&c| c == trace.chain[0])
        .count();
    let point = |i: usize| trace.point(i);
    let structure = &trace.structure[..n];

    // Illustrative confidence: high in helices and strands, lower in coil,
    // lowest at the termini.
    let plddt: Vec<f64> = (0..n)
        .map(|i| {
            let end = i.min(n - 1 - i) as f64;
            let base = if structure[i] == COIL { 78.0 } else { 93.0 };
            (base - 40.0 * (-end / 3.0).exp()).clamp(30.0, 98.0)
        })
        .collect();
    // Illustrative PAE: grows with the distance between the residues and
    // with the scored residue's uncertainty, so the packed core is one
    // confident block and the termini are uncertain against everything.
    let pae = |i: usize, j: usize| -> f64 {
        let [a, b] = [point(i), point(j)];
        let d = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        (0.5 + 0.22 * d + 0.12 * (100.0 - plddt[i]) + 0.12 * (100.0 - plddt[j])).min(31.75)
    };

    let residues: Vec<f64> = (1..=n).map(|i| i as f64).collect();
    r.add_column("res", &residues)?;
    let mut columns = Vec::new();
    for i in 0..n {
        let id = format!("pae-{i}");
        let values: Vec<f64> = (0..n).map(|j| pae(i, j)).collect();
        r.add_column(id.clone(), &values)?;
        columns.push(id);
    }
    for (id, values) in [
        ("ca-x", &trace.x[..n]),
        ("ca-y", &trace.y[..n]),
        ("ca-z", &trace.z[..n]),
        ("ss", structure),
        ("plddt", &plddt[..]),
    ] {
        r.add_column(id, &values)?;
    }

    // The matrix, with the block where the first helix is aligned (x) and
    // the second scored (y) picked, as a box selection would pick it.
    let helices = runs(structure, HELIX);
    let (aligned, scored) = (helices[0].clone(), helices[1].clone());
    let picked = scored
        .clone()
        .flat_map(|y_index| {
            aligned
                .clone()
                .map(move |x_index| PickedDataRef::MatrixCell {
                    source_id: None,
                    series_id: "pae".into(),
                    x_index,
                    y_index,
                })
        })
        .collect();
    let mut matrix = gallery::chart(
        "Predicted aligned error",
        "Aligned residue",
        "Scored residue",
        (760, 680),
    );
    matrix.set_x_range(0.5, n as f64 + 0.5);
    matrix.set_y_range(0.5, n as f64 + 0.5);
    let config = matrix.config_mut();
    config.legend.visible = false;
    config.picked_data = Some(DataSelectionsConfig::new().with_refs(picked));
    // Expected position error in Å, dark green (confident) to white.
    colorbar(
        &mut matrix,
        ColorMap::Custom {
            stops: vec![
                rgb(0, 68, 27),
                rgb(65, 171, 93),
                rgb(199, 233, 192),
                Color::WHITE,
            ],
        },
        30.0,
        5.0,
    );
    let mut matrix = matrix.with_colorbar_title("Expected error (Å)");
    let pae_series = [SeriesConfig::heatmap(
        "pae",
        "res",
        "res",
        MatrixRef::columns_are_x(columns),
    )];
    matrix.fit_layout();
    let id = r.register_chart(matrix.config().clone(), pae_series.to_vec())?;
    gallery::save(
        r,
        &mut matrix,
        &pae_series,
        &out.join("gallery-pae-matrix.png"),
    )?;

    // The link: each picked cell names two residues, the aligned one
    // (`row % n`) and the scored one (`row / n`). The host turns the cells
    // into residues and writes them into a row set.
    let mut named = vec![false; n];
    for row in r.chart(id)?.selected_rows("pae")? {
        let row = row as usize;
        named[row % n] = true;
        named[row / n] = true;
    }
    let rows: Vec<u32> = (0..n as u32).filter(|&i| named[i as usize]).collect();
    r.upsert_row_set("pae-residues", &RowSetSource { rows: &rows })?;

    // The structure coloured by pLDDT, highlighting the linked residues.
    let mut chart = gallery::chart("U1A, coloured by pLDDT", "x (Å)", "y (Å)", (760, 680));
    let mut protein = trace.clone();
    for column in [
        &mut protein.x,
        &mut protein.y,
        &mut protein.z,
        &mut protein.structure,
        &mut protein.chain,
    ] {
        column.truncate(n);
    }
    let extent = cartoon_scene::extent(&protein);
    let config = chart.config_mut();
    config.legend.visible = false;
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
            .with_azimuth_degrees(30.0)
            .with_elevation_degrees(16.0)
            .with_box_aspect(Some(spans.map(|s| s / largest)))
            .with_depth_cue(Some(DepthCue::new()))
            .with_outline(Some(Outline3d::new()))
            .with_ambient_occlusion(Some(AmbientOcclusion::new())),
    ));
    colorbar(&mut chart, plddt_bands(), 100.0, 10.0);
    let mut chart = chart.with_colorbar_title("pLDDT");
    let series = [SeriesConfig::cartoon("u1a", "ca-x", "ca-y", "ca-z", "ss")
        .with_render_type(DataRenderType::Cartoon(
            CartoonSeries::new("ss")
                .with_value(Some("plddt".into()))
                .with_style(Some(
                    CartoonStyle::new()
                        .with_color(CartoonColor::Value)
                        .with_material(Material::Matte)
                        .with_gloss(0.15)
                        // The linked residues stand out of the
                        // confidence colours.
                        .with_emphasis_brightness(0.45),
                )),
        ))
        .with_highlight_rows(Some("pae-residues".into()))];
    gallery::save(
        r,
        &mut chart,
        &series,
        &out.join("gallery-pae-structure.png"),
    )
}

fn main() -> Result {
    let out = gallery::output_directory("target/alphafold_pae")?;
    gallery::with_renderer(|r| render(r, &out))
}
