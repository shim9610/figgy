//! A multichannel fluorescence image (#662) drawn with the channel image
//! series: one grayscale matrix per dye, each shown in its own colour
//! through its own contrast window and added, as a microscope viewer does.
//!
//! - `gallery-fluorescence.png`: a 384 by 384 pixel field of cultured cells
//!   (0.25 µm pixels): nuclei in blue (a DNA stain), membranes in green and
//!   single-molecule probe spots in magenta. A fourth, far-red channel is
//!   registered but hidden (`visible: false`): it keeps its matrix and its
//!   settings and adds nothing. The legend lists the drawn channels with a
//!   swatch of their colours.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! photon counts of each channel, as a camera would record them. The
//! renderer only maps them through each channel's window and gamma and adds
//! the colours. Each matrix column is one image column
//! (`MatrixRef::columns_are_x`), so the GPU column pool holds the only copy;
//! a window, gamma, colour or visibility edit rewrites a 32-byte channel
//! entry and uploads nothing else. The data is synthetic: cells on a
//! jittered lattice, with background and shot-like noise.
//!
//! cargo run --locked -p figgy-renderer --example fluorescence_channels -- [out-dir]
use std::path::PathBuf;

use renderer::config::{LegendEntryKind, append_legend_entry, symbol_segments};
use renderer::data_config::{MatrixRef, Shading};
use renderer::{Chart, Color, ExportOptions, ExportSource, ImageChannel, Renderer, SeriesConfig};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The image's size in pixels and its pixel size in µm.
const SIZE: usize = 384;
const PIXEL: f64 = 0.25;

/// A deterministic hash in 0..1, the host's stand-in for random draws.
fn noise(i: usize, j: usize, k: usize) -> f64 {
    let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (k as u64).wrapping_add(0xD1B5);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    x ^= x >> 33;
    x as f64 / u64::MAX as f64
}

/// One cell: its centre in pixels, the cell's and the nucleus' radii, its
/// elongation and angle, and whether it carries probe spots.
struct Cell {
    x: f64,
    y: f64,
    radius: f64,
    nucleus: f64,
    stretch: f64,
    angle: f64,
    spots: bool,
}

/// Cells on a jittered 5 by 5 lattice.
fn cells() -> Vec<Cell> {
    let pitch = SIZE as f64 / 5.0;
    let mut out = Vec::new();
    for gy in 0..5 {
        for gx in 0..5 {
            let k = gy * 5 + gx;
            out.push(Cell {
                x: (gx as f64 + 0.5 + 0.5 * (noise(k, 1, 0) - 0.5)) * pitch,
                y: (gy as f64 + 0.5 + 0.5 * (noise(k, 2, 0) - 0.5)) * pitch,
                radius: pitch * (0.36 + 0.08 * noise(k, 3, 0)),
                nucleus: pitch * (0.15 + 0.05 * noise(k, 4, 0)),
                stretch: 1.0 + 0.35 * noise(k, 5, 0),
                angle: std::f64::consts::PI * noise(k, 6, 0),
                spots: noise(k, 7, 0) > 0.35,
            });
        }
    }
    out
}

/// The pixel's distance from the cell's centre in units of `radius`, in the
/// cell's own stretched frame.
fn reach(cell: &Cell, x: f64, y: f64, radius: f64) -> f64 {
    let (dx, dy) = (x - cell.x, y - cell.y);
    let (s, c) = cell.angle.sin_cos();
    let u = (dx * c + dy * s) / cell.stretch;
    let v = -dx * s + dy * c;
    (u * u + v * v).sqrt() / radius
}

/// The four channels' photon counts at pixel `(i, j)`: DNA, membrane,
/// probe and the hidden far-red stain.
fn counts(cells: &[Cell], i: usize, j: usize) -> [f64; 4] {
    let (x, y) = (i as f64 + 0.5, j as f64 + 0.5);
    let mut dna: f64 = 0.0;
    let mut membrane: f64 = 0.0;
    let mut probe: f64 = 0.0;
    let mut far_red: f64 = 0.0;
    for (k, cell) in cells.iter().enumerate() {
        let n = reach(cell, x, y, cell.nucleus);
        if n < 1.0 {
            // Brighter rims, darker nucleoli.
            dna = dna.max(1800.0 + 900.0 * n * n - 600.0 * (-(n * 6.0).powi(2)).exp());
        }
        let m = reach(cell, x, y, cell.radius);
        membrane = membrane.max(1100.0 * (-((m - 1.0) * 16.0).powi(2)).exp());
        far_red = far_red.max(if m < 1.0 { 400.0 * (1.0 - m) } else { 0.0 });
        if cell.spots {
            for s in 0..6 {
                let a = std::f64::consts::TAU * noise(k, 10 + s, 0);
                let r = cell.radius * (0.3 + 0.55 * noise(k, 20 + s, 0));
                let (sx, sy) = (cell.x + r * a.cos(), cell.y + r * a.sin());
                let d2 = (x - sx).powi(2) + (y - sy).powi(2);
                probe = probe.max(3200.0 * (-d2 / 2.5).exp());
            }
        }
    }
    let shot = |k: usize, level: f64| level + (level + 60.0).sqrt() * 2.0 * (noise(i, j, k) - 0.5);
    [
        shot(0, 110.0 + dna),
        shot(1, 70.0 + membrane),
        shot(2, 90.0 + probe),
        shot(3, 50.0 + far_red),
    ]
}

/// The pixel centres in µm, and one column per image column and channel.
fn register(r: &mut Renderer) -> Result<[MatrixRef; 4]> {
    let centres: Vec<f64> = (0..SIZE).map(|k| (k as f64 + 0.5) * PIXEL).collect();
    r.add_column("fl-x", &centres)?;
    r.add_column("fl-y", &centres)?;
    let cells = cells();
    let mut ids: [Vec<String>; 4] = Default::default();
    let mut columns: [Vec<f64>; 4] = Default::default();
    for i in 0..SIZE {
        for column in &mut columns {
            column.clear();
        }
        for j in 0..SIZE {
            for (column, value) in columns.iter_mut().zip(counts(&cells, i, j)) {
                column.push(value);
            }
        }
        for (k, column) in columns.iter().enumerate() {
            let id = format!("fl-{k}-{i}");
            r.add_column(id.clone(), column)?;
            ids[k].push(id);
        }
    }
    Ok(ids.map(MatrixRef::columns_are_x))
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    let [dna, membrane, probe, far_red] = register(&mut r)?;
    let channels = vec![
        ImageChannel::new(dna, Color::from_rgb8(40, 90, 255), [150.0, 2800.0]).with_name("DNA"),
        ImageChannel::new(membrane, Color::from_rgb8(40, 230, 60), [90.0, 1300.0])
            .with_name("Membrane")
            .with_gamma(0.8),
        ImageChannel::new(probe, Color::from_rgb8(255, 40, 220), [200.0, 2400.0])
            .with_name("Probe"),
        ImageChannel::new(far_red, Color::from_rgb8(255, 60, 40), [60.0, 450.0])
            .with_name("Far red")
            .with_visible(false),
    ];

    let extent = SIZE as f64 * PIXEL;
    let mut chart = Chart::sized(820, 760)
        .with_title("Cultured cells, three of four channels")
        .with_x_title("x (µm)")
        .with_y_title("y (µm)")
        .without_grid();
    chart.set_x_range(0.0, extent);
    chart.set_y_range(0.0, extent);
    let config = chart.config_mut();
    config.left_y.inverted = true;
    config.bottom_x.major_spacing = 20.0;
    config.left_y.major_spacing = 20.0;
    config.plot_background = Some(Color::BLACK);
    config.colorbar = None;
    // One legend entry per drawn channel: a swatch of its colour and its
    // name. The image itself draws no legend mark.
    config.legend.visible = true;
    config.legend.content.segments.clear();
    for channel in channels.iter().filter(|c| c.visible) {
        append_legend_entry(
            &mut config.legend.content,
            symbol_segments(&LegendEntryKind::Scatter, channel.color),
            &channel.name,
        );
    }
    chart.fit_layout();

    // Interpolated shading blends each channel between pixel centres, as
    // a viewer zoomed past one screen pixel per image pixel does.
    let series = [
        SeriesConfig::channel_image("cells", "fl-x", "fl-y", channels)
            .shading(Shading::Interpolated),
    ];
    let path = out.join("gallery-fluorescence.png");
    r.save_blocking(
        ExportSource::chart(&chart, &series),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}
