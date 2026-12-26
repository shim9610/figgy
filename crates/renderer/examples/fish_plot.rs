//! A tumour's clonal evolution as a fish plot and a Muller plot (#674).
//!
//! - `gallery-fish.png`: eight clones of a tumour over 100 weeks, each
//!   drawn inside the clone it arose from and centred in it, so every
//!   subclone grows out of its parent's band. Therapy starts at week 60:
//!   the sensitive clones shrink and a resistant subclone that was barely
//!   present takes over.
//! - `gallery-muller.png`: the same clones stacked from the bottom of their
//!   parents (the Muller layout), with the clones named where they are
//!   widest.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): each
//! clone's cancer cell fraction at each time, its descendants included.
//! The renderer lays the bands out from that tree once, when the fish
//! column is registered (`upsert_fish`), and smooths each band's edges
//! between the times. The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example fish_plot -- [out-dir]
use renderer::{
    Anchor, Annotation, AnnotationAxis, Chart, Color, DataRenderType, ExportOptions, ExportSource,
    FishLayout, FishSeries, FishSource, NoteAlign, PolygonCategory, PolygonColor, PolygonOutline,
    Renderer, SeriesConfig, TREE_ROOT,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// How many sampled times the study has, from week 0 to week 100.
const TIMES: usize = 51;
/// The week therapy starts.
const THERAPY: f64 = 60.0;

/// One clone, in pre-order: its parent's row (`None` for the founder), the
/// week it arises, its growth rate per week before and after therapy, its
/// name and colour.
struct Clone {
    parent: Option<usize>,
    arises: f64,
    growth: (f64, f64),
    name: &'static str,
    rgb: [u8; 3],
}

#[rustfmt::skip]
const CLONES: [Clone; 8] = [
    Clone { parent: None,    arises: 0.0,  growth: (-0.02, -0.08), name: "Founder", rgb: [190, 190, 190] },
    Clone { parent: Some(0), arises: 6.0,  growth: (0.12, -0.06),  name: "A",       rgb: [ 68, 119, 170] },
    Clone { parent: Some(1), arises: 20.0, growth: (0.11, -0.08),  name: "A1",      rgb: [102, 204, 238] },
    Clone { parent: Some(2), arises: 40.0, growth: (0.05,  0.16),  name: "A1a (resistant)", rgb: [238, 102, 119] },
    Clone { parent: Some(1), arises: 28.0, growth: (0.10, -0.09),  name: "A2",      rgb: [ 34, 136,  51] },
    Clone { parent: Some(0), arises: 12.0, growth: (0.10, -0.05),  name: "B",       rgb: [204, 187,  68] },
    Clone { parent: Some(5), arises: 32.0, growth: (0.12, -0.10),  name: "B1",      rgb: [170,  51, 119] },
    Clone { parent: Some(0), arises: 50.0, growth: (0.08,  0.04),  name: "C",       rgb: [ 51,  34, 136] },
];

fn week(t: usize) -> f64 {
    100.0 * t as f64 / (TIMES - 1) as f64
}

/// A clone's own cells (its descendants left out) at `week`: none before it
/// arises, then a small seed growing exponentially at its rate, which
/// switches at therapy. The founder starts as the whole tumour.
fn own(clone: &Clone, week: f64) -> f64 {
    if week < clone.arises {
        return 0.0;
    }
    let before = (week.min(THERAPY) - clone.arises).max(0.0);
    let after = (week - THERAPY.max(clone.arises)).max(0.0);
    let seed = if clone.parent.is_none() { 1.0 } else { 0.01 };
    seed * (clone.growth.0 * before + clone.growth.1 * after).exp()
}

/// The fish column's rows: per clone, its parent's row and its cancer cell
/// fraction at each time, its descendants included. Each time's own cells
/// are scaled so the whole tumour is 1, then summed up the tree, so the
/// children of a clone never hold more than it does.
fn rows() -> Vec<f64> {
    let mut fractions = vec![[0.0; TIMES]; CLONES.len()];
    for t in 0..TIMES {
        let total: f64 = CLONES.iter().map(|c| own(c, week(t))).sum();
        for (c, clone) in CLONES.iter().enumerate() {
            fractions[c][t] = own(clone, week(t)) / total;
        }
    }
    // Pre-order: a clone's descendants follow it, so a backward pass adds
    // each finished clone into its parent.
    for c in (0..CLONES.len()).rev() {
        if let Some(p) = CLONES[c].parent {
            for t in 0..TIMES {
                fractions[p][t] += fractions[c][t];
            }
        }
    }
    let mut rows = Vec::with_capacity(CLONES.len() * (TIMES + 1));
    for (clone, fraction) in CLONES.iter().zip(&fractions) {
        rows.push(clone.parent.map_or(TREE_ROOT as f64, |p| p as f64));
        rows.extend_from_slice(fraction);
    }
    rows
}

fn register(r: &mut Renderer, rows: &[f64]) -> Result {
    r.upsert_fish(
        "clones",
        &FishSource {
            rows: &rows,
            times: TIMES,
        },
    )?;
    let weeks: Vec<f64> = (0..TIMES).map(week).collect();
    r.upsert_column("week", &weeks.as_slice())?;
    let index: Vec<f64> = (0..CLONES.len()).map(|c| c as f64).collect();
    r.upsert_column("clone", &index.as_slice())?;
    Ok(())
}

fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

fn series(layout: FishLayout) -> SeriesConfig {
    let categories: Arc<[PolygonCategory]> = CLONES
        .iter()
        .map(|c| PolygonCategory::new(c.name, rgb(c.rgb)))
        .collect();
    SeriesConfig::new(
        "evolution",
        "week",
        "clones",
        DataRenderType::Fish(
            FishSeries::new(Color::from_rgb8(190, 190, 190))
                .with_color_by(PolygonColor::Category {
                    column: "clone".into(),
                    categories,
                })
                .with_outline(Some(
                    PolygonOutline::new(0.8).with_color(Some(Color::WHITE)),
                ))
                .with_layout(layout),
        ),
    )
}

/// The clone's name at the week and height the host chose for it.
fn name(week: f64, y: f64, text: &str, color: Color) -> Annotation {
    Annotation::text(Anchor::Data { x: week, y }, text, color, 14.0).with_align(NoteAlign::Left)
}

/// The therapy line, named at height `y`.
fn therapy(y: f64) -> Vec<Annotation> {
    vec![
        Annotation::reference_line(
            AnnotationAxis::X,
            THERAPY,
            Color::from_rgb8(40, 40, 40),
            1.4,
        )
        .with_line_style(renderer::line::LineStylePreset::Dash),
        Annotation::text(
            Anchor::Data {
                x: THERAPY + 1.0,
                y,
            },
            "Therapy starts",
            Color::from_rgb8(40, 40, 40),
            13.0,
        )
        .with_align(NoteAlign::Left),
    ]
}

fn chart(title: &str, y: (f64, f64), notes: Vec<Annotation>) -> Chart {
    let mut chart = Chart::sized(1100, 620)
        .with_title(title)
        .with_x_title("Weeks since diagnosis")
        .with_y_title("Cancer cell fraction");
    chart.set_x_range(0.0, 100.0);
    chart.set_y_range(y.0, y.1);
    let config = chart.config_mut();
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.legend.visible = false;
    config.annotations.items = notes;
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
    register(&mut r, &rows())?;

    // The fish layout centres the tumour on 0.5, the middle of its band.
    let dark = Color::from_rgb8(25, 25, 25);
    let mut notes = therapy(0.02);
    notes.extend([
        name(2.0, 0.5, "Founder", dark),
        name(22.0, 0.57, "B", dark),
        name(40.0, 0.5, "A", Color::WHITE),
        name(86.0, 0.5, "A1a (resistant)", Color::WHITE),
    ]);
    let fish = chart("Clonal evolution (fish plot)", (0.0, 1.0), notes);
    save(
        &mut r,
        &fish,
        &[series(FishLayout::Centered)],
        &out.join("gallery-fish.png"),
    )?;

    let mut notes = therapy(0.96);
    notes.extend([
        name(2.0, 0.5, "Founder", dark),
        name(50.0, 0.05, "A1", dark),
        name(50.0, 0.5, "A", Color::WHITE),
        name(52.0, 0.89, "B", dark),
        name(86.0, 0.3, "A1a (resistant)", Color::WHITE),
    ]);
    let muller = chart("Clonal evolution (Muller plot)", (0.0, 1.0), notes);
    save(
        &mut r,
        &muller,
        &[series(FishLayout::Stacked)],
        &out.join("gallery-muller.png"),
    )
}
