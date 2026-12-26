//! An annotated MS/MS spectrum with a mirrored reference (#657).
//!
//! - `gallery-msms.png`: the fragment spectrum of the tryptic peptide
//!   LGEYGFQNALIVR as stems from zero, the peaks matched to b ions in blue
//!   and to y ions in red, the unmatched peaks in grey, each matched peak
//!   named (`b4`, `y7`). Below it, on the same m/z axis, a library
//!   spectrum of the same peptide hangs downward from zero for comparison:
//!   a subplot whose intensity axis is inverted, so both read upward in
//!   percent.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! fragment m/z from the residue masses, the intensities, which peak
//! matches which ion and the labels. The mirror is the subplot's inverted
//! axis (appearance): the reference intensities are registered as they
//! are, positive. The renderer draws stems (#206), text annotations and
//! a subplot, all existing parts. The spectra are synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example msms_spectrum -- [out-dir]
use renderer::config::LegendCorner;
use renderer::data_config::{DataRenderType, DataScatterStyleConfig, ScatterShape, Stem, XySeries};
use renderer::{
    Anchor, Annotation, CellRef, Chart, Color, ExportOptions, ExportSource, NoteAlign, Renderer,
    SeriesConfig, Subplot,
};
use std::path::PathBuf;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The peptide.
const PEPTIDE: &str = "LGEYGFQNALIVR";
/// A proton's and water's monoisotopic masses.
const PROTON: f64 = 1.007_276;
const WATER: f64 = 18.010_565;
/// The m/z window drawn.
const MZ: (f64, f64) = (100.0, 1500.0);

/// The monoisotopic residue mass of amino acid `aa`.
fn residue(aa: char) -> f64 {
    match aa {
        'G' => 57.021_46,
        'A' => 71.037_11,
        'S' => 87.032_03,
        'P' => 97.052_76,
        'V' => 99.068_41,
        'T' => 101.047_68,
        'L' | 'I' => 113.084_06,
        'N' => 114.042_93,
        'D' => 115.026_94,
        'Q' => 128.058_58,
        'K' => 128.094_96,
        'E' => 129.042_59,
        'F' => 147.068_41,
        'R' => 156.101_11,
        'Y' => 163.063_33,
        other => panic!("no mass for {other}"),
    }
}

/// The ion classes, in legend order, with their colours.
const CLASSES: [(&str, &str, [u8; 3]); 3] = [
    ("b", "b ions", [40, 90, 200]),
    ("y", "y ions", [205, 45, 45]),
    ("other", "Unmatched", [165, 165, 165]),
];

/// A small deterministic generator (xorshift64*), so every run draws the
/// same spectra.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / (1u64 << 53) as f64
    }
}

/// One peak: m/z, relative intensity in percent, class and, for a matched
/// peak, its ion's name.
struct Peak {
    mz: f64,
    intensity: f64,
    class: usize,
    name: Option<String>,
}

/// The singly charged b and y ions of the peptide inside the window:
/// (m/z, class, name).
fn fragments() -> Vec<(f64, usize, String)> {
    let masses: Vec<f64> = PEPTIDE.chars().map(residue).collect();
    let n = masses.len();
    let mut ions = Vec::new();
    for k in 1..n {
        let b: f64 = masses[..k].iter().sum::<f64>() + PROTON;
        let y: f64 = masses[n - k..].iter().sum::<f64>() + WATER + PROTON;
        ions.push((b, 0, format!("b{k}")));
        ions.push((y, 1, format!("y{k}")));
    }
    ions.retain(|ion| ion.0 >= MZ.0 && ion.0 <= MZ.1);
    ions
}

/// A spectrum: the fragments the instrument saw, with intensities that
/// favour y ions and the middle of the peptide, plus noise peaks; scaled
/// so the base peak reads 100 %. `seed` varies the draw, `keep` the share
/// of fragments seen.
fn spectrum(seed: u64, keep: f64, noise: usize) -> Vec<Peak> {
    let mut rng = Rng(seed);
    let mut peaks: Vec<Peak> = fragments()
        .into_iter()
        .filter_map(|(mz, class, name)| {
            if rng.unit() >= keep {
                return None;
            }
            let middle = 1.0 - ((mz - 800.0) / 700.0).powi(2);
            let weight = if class == 1 { 1.0 } else { 0.45 };
            Some(Peak {
                mz,
                intensity: weight * (0.25 + 0.75 * middle.max(0.0)) * (0.4 + 0.6 * rng.unit()),
                class,
                name: Some(name),
            })
        })
        .collect();
    for _ in 0..noise {
        peaks.push(Peak {
            mz: MZ.0 + (MZ.1 - MZ.0) * rng.unit(),
            intensity: 0.12 * rng.unit() * rng.unit(),
            class: 2,
            name: None,
        });
    }
    let base = peaks.iter().map(|p| p.intensity).fold(0.0, f64::max);
    for peak in &mut peaks {
        peak.intensity *= 100.0 / base;
    }
    peaks
}

/// Registers each class's m/z and intensity columns under `prefix`.
fn register(r: &mut Renderer, prefix: &str, peaks: &[Peak]) -> Result {
    for (k, _) in CLASSES.iter().enumerate() {
        let members = || peaks.iter().filter(|p| p.class == k);
        let mz: Vec<f64> = members().map(|p| p.mz).collect();
        let intensity: Vec<f64> = members().map(|p| p.intensity).collect();
        r.add_column(format!("{prefix}.mz.{k}"), &mz)?;
        r.add_column(format!("{prefix}.int.{k}"), &intensity)?;
    }
    Ok(())
}

/// The stem series of one spectrum, one per class: thin stems in the
/// class colour, no heads, the unmatched peaks drawn first, under the
/// others.
fn series(prefix: &str, legend: bool) -> Vec<SeriesConfig> {
    [2, 0, 1]
        .into_iter()
        .map(|k| {
            let (id, label, [r, g, b]) = CLASSES[k];
            let color = Color::from_rgb8(r, g, b);
            let width = if k == 2 { 1.0 } else { 1.8 };
            let series = SeriesConfig::new(
                format!("{prefix}.{id}"),
                format!("{prefix}.mz.{k}"),
                format!("{prefix}.int.{k}"),
                DataRenderType::Xy(
                    XySeries::scatter(
                        DataScatterStyleConfig::new()
                            .with_point_color(color)
                            .with_point_shape(ScatterShape::CircleFilled)
                            .with_point_size(0.0),
                    )
                    .with_stem(Some(Stem::new().with_color(color).with_width(width))),
                ),
            );
            if legend { series.label(label) } else { series }
        })
        .collect()
}

/// The matched peaks' names over their stems, the strongest first; a name
/// that would overlap one already placed moves up, as the host decides.
fn labels(peaks: &[Peak]) -> Vec<Annotation> {
    let mut named: Vec<&Peak> = peaks
        .iter()
        .filter(|p| p.name.is_some() && p.intensity >= 6.0)
        .collect();
    named.sort_by(|a, b| b.intensity.total_cmp(&a.intensity));
    let mut placed: Vec<(f64, f64)> = Vec::new();
    let mut out = Vec::new();
    for peak in named {
        let mut y = peak.intensity + 3.0;
        while placed
            .iter()
            .any(|&(x, other)| (x - peak.mz).abs() < 28.0 && (other - y).abs() < 5.0)
        {
            y += 5.0;
        }
        placed.push((peak.mz, y));
        let [r, g, b] = CLASSES[peak.class].2;
        out.push(
            Annotation::text(
                Anchor::Data { x: peak.mz, y },
                peak.name.as_deref().unwrap_or_default(),
                Color::from_rgb8(r, g, b),
                12.0,
            )
            .with_align(NoteAlign::Center),
        );
    }
    out
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let measured = spectrum(0x9E37_79B9_7F4A_7C15, 0.85, 60);
    let library = spectrum(0x2545_F491_4F6C_DD1D, 1.0, 12);
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    register(&mut r, "measured", &measured)?;
    register(&mut r, "library", &library)?;

    let mut chart = Chart::placed(0, 0, 1200, 430)
        .with_title(&format!("{PEPTIDE}, 2+"))
        .with_y_title("Measured (%)");
    chart.set_x_range(MZ.0, MZ.1);
    chart.set_y_range(0.0, 125.0);
    {
        let config = chart.config_mut();
        config.grid.show_major_x = false;
        config.grid.show_minor_x = false;
        config.left_y.major_spacing = 25.0;
        // The mirror below carries the m/z numbers.
        config.bottom_x.label_style.visible = false;
        config.annotations.items = labels(&measured);
    }
    let measured_series = series("measured", true);
    // The legend reads b, y, unmatched; the unmatched stems draw first.
    let mut chart = chart
        .with_legend_from(&measured_series[1..])
        .with_legend_from(&measured_series[..1]);
    chart.config_mut().legend.corner = LegendCorner::TopRight;

    // The library spectrum, hanging down from the shared zero line.
    let mut mirror = Chart::placed(0, 430, 1200, 330)
        .with_x_title("m/z")
        .with_y_title("Library (%)");
    {
        let config = mirror.config_mut();
        config.legend.visible = false;
        config.grid.show_major_x = false;
        config.grid.show_minor_x = false;
        config.left_y.inverted = true;
        config.left_y.major_spacing = 25.0;
    }
    mirror.set_x_range(MZ.0, MZ.1);
    mirror.set_y_range(0.0, 110.0);
    let library_series = series("library", false);
    let ids: Vec<String> = library_series.iter().map(|s| s.series_id.clone()).collect();
    let mut subplot = Subplot::new(
        mirror.config().clone(),
        &ids.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    subplot.link_x = Some(CellRef::Parent);
    chart.config_mut().subplots.push(subplot);
    chart.fit_layout();

    let mut all = measured_series;
    all.extend(library_series);
    let path = out.join("gallery-msms.png");
    r.save_blocking(
        ExportSource::chart(&chart, &all),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}
