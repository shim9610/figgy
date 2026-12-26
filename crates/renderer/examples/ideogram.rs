//! Chromosome ideograms and a karyotype (#679): the 24 human chromosomes
//! with their cytogenetic bands from the bundled UCSC hg38 band table,
//! rounded ends, the constriction at each centromere, and a copy-number
//! track beside each chromosome.
//!
//! - `gallery-karyotype.png`: chromosomes 1 to 22, X and Y on a categorical
//!   x axis, position down an inverted y axis in Mb. Three `Polygons`
//!   series: the bands, filled by stain class through a category table; the
//!   chromosome outlines, outline only; and copy-number segments beside the
//!   chromosomes, gains right and losses left, by category too.
//!
//! The host computes every value read as data and the shapes (CLAUDE.md
//! rule 1): the band intervals and stain classes come from the table, and
//! the host turns each band into a polygon, rounding the chromosome's ends
//! and narrowing the bands next to the centromere. The renderer maps the
//! stain codes to colours and draws. The copy-number calls are synthetic.
//!
//! Band data: `examples/data/ucsc/hg38_cytoBandIdeo.tsv`, the UCSC Genome
//! Browser's `cytoBandIdeo` table for GRCh38 (hg38), main chromosomes only,
//! <https://hgdownload.soe.ucsc.edu/goldenPath/hg38/database/cytoBandIdeo.txt.gz>.
//!
//! cargo run --locked --release -p figgy-renderer --example ideogram -- [out-dir]
use renderer::config::Category;
use renderer::{
    Chart, Color, DataRenderType, ExportOptions, ExportSource, PolygonCategory, PolygonColor,
    PolygonOutline, PolygonSeries, RaggedSource, Renderer, SeriesConfig,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const BANDS: &str = include_str!("data/ucsc/hg38_cytoBandIdeo.tsv");

/// The chromosomes in karyotype order.
const CHROMOSOMES: [&str; 24] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17",
    "18", "19", "20", "21", "22", "X", "Y",
];

/// The stain classes and their conventional colours.
const STAINS: [(&str, [u8; 3]); 8] = [
    ("gneg", [255, 255, 255]),
    ("gpos25", [200, 200, 200]),
    ("gpos50", [150, 150, 150]),
    ("gpos75", [100, 100, 100]),
    ("gpos100", [20, 20, 20]),
    ("acen", [200, 60, 60]),
    ("gvar", [170, 200, 230]),
    ("stalk", [120, 150, 200]),
];

/// Half a chromosome's width, in category slots.
const HALF: f64 = 0.18;

/// One band: chromosome slot, start and end in Mb, name and stain code.
struct Band {
    slot: usize,
    start: f64,
    end: f64,
    stain: usize,
}

fn bands() -> Result<Vec<Band>> {
    let mut out = Vec::new();
    for line in BANDS.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [chrom, start, end, _name, stain] = fields[..] else {
            return Err(format!("bad band line: {line}").into());
        };
        let slot = CHROMOSOMES
            .iter()
            .position(|c| chrom.strip_prefix("chr") == Some(c))
            .ok_or_else(|| format!("unknown chromosome {chrom}"))?;
        let stain = STAINS
            .iter()
            .position(|s| s.0 == stain)
            .ok_or_else(|| format!("unknown stain {stain}"))?;
        out.push(Band {
            slot,
            start: start.parse::<f64>()? / 1e6,
            end: end.parse::<f64>()? / 1e6,
            stain,
        });
    }
    Ok(out)
}

/// A chromosome's shape: its length, centromere and the stalks of an
/// acrocentric short arm, all in Mb.
struct Shape {
    length: f64,
    centromere: Option<(f64, f64, f64)>,
    stalks: Vec<(f64, f64)>,
    /// The cap's height in Mb: a round end in pixels on this chart.
    cap: f64,
}

impl Shape {
    fn of(bands: &[Band], slot: usize, cap: f64) -> Self {
        let own = || bands.iter().filter(move |b| b.slot == slot);
        let length = own().map(|b| b.end).fold(0.0, f64::max);
        let acen: Vec<&Band> = own().filter(|b| STAINS[b.stain].0 == "acen").collect();
        let centromere = (acen.len() == 2).then(|| (acen[0].start, acen[0].end, acen[1].end));
        let stalks = own()
            .filter(|b| STAINS[b.stain].0 == "stalk")
            .map(|b| (b.start, b.end))
            .collect();
        Shape {
            length,
            centromere,
            stalks,
            cap,
        }
    }

    /// The half width at `y` Mb, in slots.
    fn half_width(&self, y: f64) -> f64 {
        let mut w = HALF;
        if self.stalks.iter().any(|&(a, b)| y > a && y < b) {
            w *= 0.45;
        }
        if let Some((a, mid, b)) = self.centromere {
            if y > a && y < b {
                let t = if y < mid {
                    (mid - y) / (mid - a)
                } else {
                    (y - mid) / (b - mid)
                };
                w *= 0.3 + 0.7 * t;
            }
        }
        // Round ends: an ellipse that is a circle in pixels.
        let d = y.min(self.length - y).max(0.0);
        if d < self.cap {
            let u = 1.0 - d / self.cap;
            w *= (1.0 - u * u).max(0.0).sqrt();
        }
        w
    }

    /// The sample positions of `start..end`: both ends, the cap and
    /// centromere breaks inside, and every Mb step through a cap.
    fn samples(&self, start: f64, end: f64) -> Vec<f64> {
        let mut ys = vec![start, end];
        let steps = 12;
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            ys.push(self.cap * (1.0 - (t * std::f64::consts::FRAC_PI_2).cos()));
            ys.push(self.length - self.cap * (1.0 - (t * std::f64::consts::FRAC_PI_2).cos()));
        }
        if let Some((a, mid, b)) = self.centromere {
            ys.extend([a, mid, b]);
        }
        for &(a, b) in &self.stalks {
            ys.extend([a, b]);
        }
        ys.retain(|&y| y >= start && y <= end);
        ys.sort_by(f64::total_cmp);
        ys.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        ys
    }

    /// The polygon over `start..end` at slot `x`: down the left edge, back
    /// up the right one. A step at a stalk's or the centromere's edge
    /// samples both widths.
    fn outline(&self, x: f64, start: f64, end: f64, vx: &mut Vec<f32>, vy: &mut Vec<f32>) {
        let ys = self.samples(start, end);
        let eps = 1e-6;
        let at = |y: f64| {
            let lo = self.half_width((y + eps).min(end));
            let hi = self.half_width((y - eps).max(start));
            (hi, lo)
        };
        for &y in &ys {
            let (above, below) = at(y);
            for w in [above, below] {
                vx.push((x - w) as f32);
                vy.push(y as f32);
            }
        }
        for &y in ys.iter().rev() {
            let (above, below) = at(y);
            for w in [below, above] {
                vx.push((x + w) as f32);
                vy.push(y as f32);
            }
        }
    }
}

/// The host's copy-number calls: chromosome slot, start and end in Mb, and
/// 0 for a gain or 1 for a loss.
fn copy_number() -> Vec<(usize, f64, f64, u32)> {
    vec![
        (0, 145.0, 248.0, 0),
        (2, 0.0, 90.0, 1),
        (6, 50.0, 56.0, 0),
        (7, 120.0, 145.0, 0),
        (8, 0.0, 43.0, 1),
        (12, 30.0, 60.0, 1),
        (16, 35.0, 42.0, 0),
        (16, 60.0, 83.0, 0),
        (17, 25.0, 80.0, 1),
        (19, 0.0, 64.0, 0),
        (21, 15.0, 30.0, 1),
    ]
}

/// The chart: chromosome names along x, Mb down y.
fn chart() -> Chart {
    let mut chart = Chart::sized(1200, 720)
        .with_title("Human karyotype, GRCh38 bands, with copy-number calls")
        .with_x_title("Chromosome")
        .with_y_title("Position (Mb)");
    chart.set_y_range(0.0, 255.0);
    let config = chart.config_mut();
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.bottom_x.categories = Some(
        CHROMOSOMES
            .iter()
            .map(|c| Category::new(*c, *c))
            .collect::<Vec<_>>()
            .into(),
    );
    config.left_y.inverted = true;
    config.left_y.major_spacing = 50.0;
    chart.fit_layout();
    chart
}

/// Mb per slot at equal pixel lengths, from the laid-out data area.
fn mb_per_slot(chart: &Chart) -> f64 {
    let area = chart.config().data_area().map(|a| a.0).expect("data area");
    let mb_per_px = 255.0 / f64::from(area.height);
    let px_per_slot = f64::from(area.width) / CHROMOSOMES.len() as f64;
    mb_per_px * px_per_slot
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

/// Registers one polygon per band, one outline per chromosome and one
/// polygon per copy-number call, each with a code column.
fn register(r: &mut Renderer, chart: &Chart) -> Result {
    let bands = bands()?;
    let cap = HALF * mb_per_slot(chart);
    let shapes: Vec<Shape> = (0..CHROMOSOMES.len())
        .map(|slot| Shape::of(&bands, slot, cap))
        .collect();
    let (mut vx, mut vy, mut offsets, mut codes) = (Vec::new(), Vec::new(), vec![0u32], Vec::new());
    for band in &bands {
        shapes[band.slot].outline(band.slot as f64, band.start, band.end, &mut vx, &mut vy);
        offsets.push(vx.len() as u32);
        codes.push(band.stain as f32);
    }
    r.upsert_ragged(
        "band.x",
        &RaggedSource {
            values: &vx,
            offsets: &offsets,
        },
    )?;
    r.add_column("band.y", &vy)?;
    r.add_column("band.stain", &codes)?;

    let (mut vx, mut vy, mut offsets) = (Vec::new(), Vec::new(), vec![0u32]);
    for (slot, shape) in shapes.iter().enumerate() {
        shape.outline(slot as f64, 0.0, shape.length, &mut vx, &mut vy);
        offsets.push(vx.len() as u32);
    }
    r.upsert_ragged(
        "chrom.x",
        &RaggedSource {
            values: &vx,
            offsets: &offsets,
        },
    )?;
    r.add_column("chrom.y", &vy)?;

    let (mut vx, mut vy, mut offsets, mut codes) = (Vec::new(), Vec::new(), vec![0u32], Vec::new());
    for (slot, start, end, kind) in copy_number() {
        let (a, b) = if kind == 0 {
            (slot as f64 + HALF + 0.04, slot as f64 + HALF + 0.12)
        } else {
            (slot as f64 - HALF - 0.12, slot as f64 - HALF - 0.04)
        };
        for (x, y) in [(a, start), (b, start), (b, end), (a, end)] {
            vx.push(x as f32);
            vy.push(y as f32);
        }
        offsets.push(vx.len() as u32);
        codes.push(kind as f32);
    }
    r.upsert_ragged(
        "cnv.x",
        &RaggedSource {
            values: &vx,
            offsets: &offsets,
        },
    )?;
    r.add_column("cnv.y", &vy)?;
    r.add_column("cnv.kind", &codes)?;
    Ok(())
}

fn series() -> Vec<SeriesConfig> {
    let stains: Arc<[PolygonCategory]> = STAINS
        .iter()
        .map(|&(name, c)| PolygonCategory::new(name, rgb(c)))
        .collect();
    let cnv: Arc<[PolygonCategory]> = [
        PolygonCategory::new("gain", Color::from_rgb8(215, 48, 39)),
        PolygonCategory::new("loss", Color::from_rgb8(69, 117, 180)),
    ]
    .into_iter()
    .collect();
    let ink = Color::from_rgb8(40, 40, 40);
    vec![
        SeriesConfig::new(
            "bands",
            "band.x",
            "band.y",
            DataRenderType::Polygons(PolygonSeries::new(ink).with_color_by(
                PolygonColor::Category {
                    column: "band.stain".into(),
                    categories: stains,
                },
            )),
        ),
        SeriesConfig::new(
            "chromosomes",
            "chrom.x",
            "chrom.y",
            DataRenderType::Polygons(
                PolygonSeries::new(ink)
                    .with_fill_opacity(0.0)
                    .with_outline(Some(PolygonOutline::new(1.0))),
            ),
        ),
        SeriesConfig::new(
            "copy number",
            "cnv.x",
            "cnv.y",
            DataRenderType::Polygons(PolygonSeries::new(ink).with_color_by(
                PolygonColor::Category {
                    column: "cnv.kind".into(),
                    categories: cnv,
                },
            )),
        ),
    ]
}

fn save(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], path: &Path) -> Result {
    let options = ExportOptions::panel(1.0).with_clear(Color::WHITE);
    r.save_blocking(ExportSource::chart(chart, series), options, path)?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    let chart = chart();
    register(&mut r, &chart)?;
    save(
        &mut r,
        &chart,
        &series(),
        &out.join("gallery-karyotype.png"),
    )
}
