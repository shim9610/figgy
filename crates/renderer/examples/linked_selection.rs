//! Linked selection across two charts (#651): the rows picked in one chart
//! are highlighted in another chart that draws the same rows.
//! - `render` writes `gallery-linked-embedding.png` and
//!   `gallery-linked-qc.png`: 1800 cells of a single-cell experiment, drawn
//!   once in an embedding and once as quality metrics (total counts against
//!   the mitochondrial fraction). The cells picked in the embedding (here a
//!   group the host selects, as a lasso would) are read back with
//!   `ChartRef::selected_rows`, written to a row set with
//!   `Renderer::upsert_row_set`, and the quality chart's series highlights
//!   them through `highlight_rows`. The renderer only exports and imports
//!   the rows; the host wires the charts.
//!
//! cargo run --locked -p figgy-renderer --example linked_selection -- target/linked_selection
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
#[allow(dead_code)]
#[path = "support/styled.rs"]
mod styled;
use gallery::Result;
use renderer::theme::{ChartKind, ThemeFamily};
use renderer::{
    DataSelectionsConfig, ExportOptions, ExportSource, PickedDataRef, Renderer, RowSetSource,
    SeriesConfig,
};
use std::path::Path;
use styled::{background, export, save, scene_chart, themed};

/// A deterministic value in `0..1` for row `i` and stream `seed`.
fn unit(seed: u64, i: u64) -> f64 {
    let mut x = (seed << 32 ^ i).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// A standard normal value for row `i` and stream `seed` (Box-Muller).
fn normal(seed: u64, i: u64) -> f64 {
    let u = unit(seed, i).max(1e-12);
    let v = unit(seed + 1, i);
    (-2. * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
}

pub fn render(r: &mut Renderer, out: &Path) -> Result {
    let theme = ThemeFamily::CoolSlate.theme(ChartKind::Scatter);
    let bg = background(&theme);

    // Three cell populations. The third is a group of damaged cells: few
    // counts and a high mitochondrial fraction.
    let n = 1800u64;
    let centers = [(-4.0, 1.5), (3.5, 2.5), (0.5, -3.5)];
    let (mut ex, mut ey, mut counts, mut mito) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..n {
        let group = (i % 3) as usize;
        let (cx, cy) = centers[group];
        ex.push(cx + 1.1 * normal(1, i));
        ey.push(cy + 1.1 * normal(3, i));
        let (log_counts, fraction) = match group {
            2 => (3.1 + 0.25 * normal(5, i), 18. + 5. * normal(7, i)),
            _ => (3.8 + 0.25 * normal(5, i), 4. + 1.8 * normal(7, i)),
        };
        counts.push(10f64.powf(log_counts));
        mito.push(fraction.max(0.));
    }
    for (id, data) in [
        ("cell-ex", &ex),
        ("cell-ey", &ey),
        ("cell-counts", &counts),
        ("cell-mito", &mito),
    ] {
        r.add_column(id, data)?;
    }

    // The embedding, with the cells near the third population picked. A
    // host would take them from a click or a lasso; the picked selection
    // is the chart's `picked_data`.
    let mut embedding = scene_chart("Cell embedding / 1800 cells", "UMAP 1", "UMAP 2");
    embedding.set_x_range(-8., 8.);
    embedding.set_y_range(-7., 6.);
    embedding.config_mut().legend.visible = false;
    let (px, py) = centers[2];
    let picked = (0..ex.len())
        .filter(|&i| (ex[i] - px).hypot(ey[i] - py) < 1.6)
        .map(|point_index| PickedDataRef::Point {
            source_id: None,
            series_id: "cells".into(),
            point_index,
        })
        .collect();
    embedding.config_mut().picked_data = Some(DataSelectionsConfig::new().with_refs(picked));
    let mut cells = [SeriesConfig::scatter("cells", "cell-ex", "cell-ey")];
    themed(&mut embedding, &theme, &mut cells)?;
    embedding.fit_layout();
    let id = r.register_chart(embedding.config().clone(), cells.to_vec())?;
    let image = r.export_rgba_blocking(
        ExportSource::Registered(id),
        ExportOptions::panel(1.).with_clear(bg),
    )?;
    save(&image, bg, &out.join("gallery-linked-embedding.png"))?;

    // The link: the picked rows of the embedding become a row set, read in
    // place into the pool. Any chart whose series names the row set draws
    // those rows highlighted.
    let mut rows = Vec::new();
    rows.extend(r.chart(id)?.selected_rows("cells")?);
    r.upsert_row_set("linked", &RowSetSource { rows: &rows })?;

    // The quality metrics of the same cells, highlighting the linked rows.
    let mut qc = scene_chart(
        "Quality metrics / cells picked in the embedding",
        "Total counts",
        "Mitochondrial fraction (%)",
    );
    qc.set_x_range(0., 20000.);
    qc.set_y_range(0., 35.);
    qc.config_mut().legend.visible = false;
    let mut metrics = [SeriesConfig::scatter("metrics", "cell-counts", "cell-mito")
        .with_highlight_rows(Some("linked".into()))];
    themed(&mut qc, &theme, &mut metrics)?;
    let image = export(r, &mut qc, &metrics, bg)?;
    save(&image, bg, &out.join("gallery-linked-qc.png"))
}

fn main() -> Result {
    let out = gallery::output_directory("target/linked_selection")?;
    gallery::with_renderer(|r| render(r, &out))
}
