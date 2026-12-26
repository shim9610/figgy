//! A Hi-C contact map (#663) drawn with the field series, in the two views
//! genome browsers use, from one matrix of a 2 Mb region at 10 kb
//! resolution.
//!
//! - `gallery-hic.png`: the square, symmetric view: 200 by 200 bins of
//!   contact frequency over chr8:126–128 Mb, through a logarithmic colour bar
//!   from white to red. Topologically associating domains show as squares
//!   along the diagonal, and two loops as points off it.
//! - `gallery-hic-triangle.png`: the same matrix turned 45°
//!   (`FieldProjection::Diagonal`): the diagonal lies along the genomic
//!   axis and the height is the distance between the two bins, so domains
//!   are triangles and loops their apexes. The distance axis stops at 1 Mb,
//!   as browsers crop it; cells above it are cut by the plot.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! contact counts, already normalized, at the resolution it picked. The
//! renderer only colours the cells. Each matrix column is one bin of the
//! region (`MatrixRef::columns_are_x`), so the map uses the GPU column pool
//! as its only copy. The data is synthetic: a distance decay, three domains
//! and two loops, with a little noise.
//! The turned view uploads nothing more: the renderer maps each pixel back
//! to its cell.
//!
//! cargo run --locked -p figgy-renderer --example hic_contact_map -- [out-dir]
use std::path::{Path, PathBuf};

use renderer::config::AxisScale;
use renderer::data_config::{FieldProjection, MatrixRef};
use renderer::format::{LabelFormat, PlainNumberFormat};
use renderer::{
    Chart, Color, ColorBarOptions, ColorMap, DataRenderType, ExportOptions, ExportSource, Renderer,
    SeriesConfig, default,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The region's first base, its bin size and its bin count.
const START: f64 = 126.0e6;
const BIN: f64 = 10.0e3;
const BINS: usize = 200;

/// A deterministic hash in 0..1, the host's stand-in for random draws.
fn noise(i: usize, j: usize) -> f64 {
    let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (j as u64).wrapping_add(0xD1B5);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    x ^= x >> 33;
    x as f64 / u64::MAX as f64
}

/// The contact frequency of bins `i` and `j`: a power-law decay with
/// distance, raised inside three domains, with two loops; symmetric.
fn contact(i: usize, j: usize) -> f64 {
    let (a, b) = (i.min(j), i.max(j));
    let distance = (b - a) as f64 + 1.0;
    let mut value = 400.0 * distance.powf(-1.1);
    // Domains: bins 10..70, 70..135, 135..190.
    for (from, to) in [(10, 70), (70, 135), (135, 190)] {
        if a >= from && b < to {
            value *= 2.6;
        }
    }
    // Loops at the corners of the first and third domains.
    for (li, lj) in [(12, 67), (138, 187)] {
        let d2 = (a as f64 - li as f64).powi(2) + (b as f64 - lj as f64).powi(2);
        value += 60.0 * (-d2 / 2.0).exp();
    }
    value * (0.8 + 0.4 * noise(a, b))
}

/// The bin centres in Mb, and one column of contacts per bin.
fn register(r: &mut Renderer) -> Result<MatrixRef> {
    let centres: Vec<f64> = (0..BINS)
        .map(|k| (START + (k as f64 + 0.5) * BIN) / 1.0e6)
        .collect();
    r.add_column("hic-x", &centres)?;
    r.add_column("hic-y", &centres)?;
    let mut columns = Vec::with_capacity(BINS);
    for i in 0..BINS {
        let id = format!("hic-{i}");
        let values: Vec<f64> = (0..BINS).map(|j| contact(i, j)).collect();
        r.add_column(id.clone(), &values)?;
        columns.push(id);
    }
    Ok(MatrixRef::columns_are_x(columns))
}

/// The white-to-red logarithmic contact scale both views share.
fn colorbar() -> ColorBarOptions {
    let mut bar = default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![
            Color::WHITE,
            Color::from_rgb8(252, 187, 161),
            Color::from_rgb8(239, 59, 44),
            Color::from_rgb8(103, 0, 13),
        ],
    };
    bar.axis.scale = AxisScale::Logarithmic;
    bar.axis.min = 1.0;
    bar.axis.max = 1000.0;
    bar.axis.major_spacing = 1.0;
    bar.axis.label_style.format = LabelFormat::Plain(PlainNumberFormat::AUTO);
    bar
}

fn region() -> (f64, f64) {
    (START / 1.0e6, (START + BINS as f64 * BIN) / 1.0e6)
}

fn chart() -> Chart {
    let (low, high) = region();
    let mut chart = Chart::sized(900, 820)
        .with_title("Hi-C contacts, chr8:126–128 Mb, 10 kb bins")
        .with_x_title("Position (Mb)")
        .with_y_title("Position (Mb)")
        .without_grid();
    chart.set_x_range(low, high);
    // Rows run down from the top, as in every contact map viewer.
    chart.set_y_range(low, high);
    let config = chart.config_mut();
    config.left_y.inverted = true;
    config.bottom_x.major_spacing = 0.5;
    config.left_y.major_spacing = 0.5;
    config.legend.visible = false;
    config.colorbar = Some(colorbar());
    let mut chart = chart.with_colorbar_title("Contacts");
    chart.fit_layout();
    chart
}

/// The turned view: position along x, the distance between the two bins up
/// to 1 Mb along y.
fn triangle_chart() -> Chart {
    let (low, high) = region();
    let mut chart = Chart::sized(900, 460)
        .with_title("Hi-C contacts, chr8:126–128 Mb, turned 45°")
        .with_x_title("Position (Mb)")
        .with_y_title("Distance (Mb)")
        .without_grid();
    chart.set_x_range(low, high);
    chart.set_y_range(0.0, 1.0);
    let config = chart.config_mut();
    config.bottom_x.major_spacing = 0.25;
    config.left_y.major_spacing = 0.25;
    config.legend.visible = false;
    config.colorbar = Some(colorbar());
    let mut chart = chart.with_colorbar_title("Contacts");
    chart.fit_layout();
    chart
}

fn save(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], path: &Path) -> Result {
    r.save_blocking(
        ExportSource::chart(chart, series),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        path,
    )?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    let matrix = register(&mut r)?;
    let mut series = [SeriesConfig::heatmap("contacts", "hic-x", "hic-y", matrix)];
    save(&mut r, &chart(), &series, &out.join("gallery-hic.png"))?;
    if let DataRenderType::Field(field) = &mut series[0].render_type {
        field.projection = FieldProjection::Diagonal;
    }
    save(
        &mut r,
        &triangle_chart(),
        &series,
        &out.join("gallery-hic-triangle.png"),
    )
}
