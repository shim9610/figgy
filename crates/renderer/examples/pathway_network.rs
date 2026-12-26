//! Pathway and interaction networks (#669) from existing parts: nodes are a
//! scatter series, edges a line series broken by NaN rows, and the
//! direction of a regulation a short arrow at each edge's midpoint.
//!
//! - `gallery-pathway.png`: the EGFR signalling pathway, about thirty
//!   proteins. Each protein's colour is its log2 fold change in a
//!   treatment through the colourbar; its size is its number of partners.
//!   Activations draw as dark edges with a dark arrow, inhibitions as red
//!   edges with a red arrow, and bindings without a direction as grey
//!   edges.
//! - `gallery-interactome.png`: a synthetic interactome of 19,700
//!   proteins and 283,000 interactions, the size of STRING 12.5's human
//!   network at high confidence (score 700 or more), every interaction
//!   drawn.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the node
//! layout (a hand-drawn pathway diagram, and communities on a ring for the
//! interactome), the
//! fold changes, the partner counts and the edge rows. An edge is three
//! rows of the edge columns: its two end points and a NaN row that breaks
//! the line, so the end point positions are stored once in the node
//! columns and again in the edge columns. That copy is the host's; an edge
//! series that reads the node columns by index would avoid it (the design
//! note on #669).
//!
//! cargo run --locked --release -p figgy-renderer --example pathway_network -- [out-dir] [interactions]
//!
//! With an interaction count, the interactome draws that many instead;
//! 5,413,027 is STRING 12.5's whole human network.
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
use gallery::Result;
use renderer::data_config::{ScatterShape, VectorPivot, VectorScale};
use renderer::{Anchor, Annotation, Chart, Color, ColorMap, NoteAlign, Renderer, SeriesConfig};
use std::path::Path;
use std::time::Instant;

/// How one protein acts on another.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// The source activates the target.
    Activates,
    /// The source inhibits the target.
    Inhibits,
    /// The two bind; no direction.
    Binds,
}

/// The proteins of the pathway: name, the host's position in a
/// hand-drawn pathway diagram, and the host's log2 fold change.
const PROTEINS: [(&str, f64, f64, f64); 30] = [
    ("EGF", 0.0, 6.0, 0.4),
    ("EGFR", 1.5, 6.0, 1.8),
    ("ERBB2", 1.5, 7.5, 1.1),
    ("GRB2", 3.0, 6.0, 0.3),
    ("SHC1", 3.0, 7.5, 0.6),
    ("SOS1", 4.5, 6.5, 0.2),
    ("KRAS", 6.0, 6.5, 0.9),
    ("NF1", 4.5, 8.0, -0.8),
    ("BRAF", 7.5, 7.5, 1.4),
    ("RAF1", 7.5, 5.7, 0.7),
    ("MAP2K1", 9.0, 7.5, 1.2),
    ("MAP2K2", 9.0, 5.7, 0.5),
    ("MAPK1", 10.5, 7.5, 1.6),
    ("MAPK3", 10.5, 5.7, 1.3),
    ("DUSP6", 9.0, 4.3, -1.9),
    ("ELK1", 12.0, 6.6, 0.8),
    ("FOS", 13.5, 6.6, 2.3),
    ("JUN", 12.0, 8.4, 1.5),
    ("MYC", 13.5, 8.4, 2.0),
    ("GAB1", 4.5, 4.4, 0.4),
    ("PIK3CA", 6.0, 3.3, 0.9),
    ("PIK3R1", 6.0, 1.8, 0.1),
    ("PTEN", 4.5, 1.8, -1.6),
    ("PDPK1", 7.5, 3.3, 0.3),
    ("AKT1", 9.0, 3.3, 1.0),
    ("MTOR", 13.5, 2.4, 0.6),
    ("TSC2", 10.5, 2.4, -1.1),
    ("RHEB", 12.0, 2.4, 0.2),
    ("RPS6KB1", 13.5, 0.9, 0.9),
    ("CBL", 1.5, 4.5, -0.5),
];

/// The interactions, by protein index.
const EDGES: [(usize, usize, Kind); 38] = {
    use Kind::*;
    [
        (0, 1, Activates),
        (1, 2, Binds),
        (1, 3, Binds),
        (1, 4, Activates),
        (4, 3, Binds),
        (3, 5, Binds),
        (5, 6, Activates),
        (7, 6, Inhibits),
        (6, 8, Activates),
        (6, 9, Activates),
        (8, 9, Binds),
        (8, 10, Activates),
        (8, 11, Activates),
        (9, 10, Activates),
        (9, 11, Activates),
        (10, 12, Activates),
        (10, 13, Activates),
        (11, 12, Activates),
        (11, 13, Activates),
        (14, 12, Inhibits),
        (14, 13, Inhibits),
        (12, 15, Activates),
        (13, 15, Activates),
        (15, 16, Activates),
        (12, 17, Activates),
        (12, 18, Activates),
        (3, 19, Binds),
        (19, 20, Activates),
        (20, 21, Binds),
        (6, 20, Activates),
        (22, 20, Inhibits),
        (20, 23, Activates),
        (23, 24, Activates),
        (24, 26, Inhibits),
        (26, 27, Inhibits),
        (27, 25, Activates),
        (25, 28, Activates),
        (29, 1, Inhibits),
    ]
};

/// A small deterministic generator (xorshift64*), so every run draws the
/// same network.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        (bits as f64 + 1.0) / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Edge rows of one kind: each edge's two end points and a NaN row.
fn edge_rows(pos: &[(f64, f64)], kind: Kind) -> (Vec<f64>, Vec<f64>) {
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for &(a, b, k) in &EDGES {
        if k == kind {
            x.extend([pos[a].0, pos[b].0, f64::NAN]);
            y.extend([pos[a].1, pos[b].1, f64::NAN]);
        }
    }
    (x, y)
}

/// The direction arrows of one kind: an anchor at each edge's midpoint and
/// the unit direction from source to target.
fn arrow_rows(pos: &[(f64, f64)], kind: Kind) -> [Vec<f64>; 4] {
    let mut rows: [Vec<f64>; 4] = Default::default();
    for &(a, b, k) in &EDGES {
        if k == kind {
            let (dx, dy) = (pos[b].0 - pos[a].0, pos[b].1 - pos[a].1);
            let len = dx.hypot(dy);
            rows[0].push(0.5 * (pos[a].0 + pos[b].0));
            rows[1].push(0.5 * (pos[a].1 + pos[b].1));
            rows[2].push(dx / len);
            rows[3].push(dy / len);
        }
    }
    rows
}

fn edges(id: &str, color: Color, width: f32) -> SeriesConfig {
    SeriesConfig::line(id, format!("{id}.x"), format!("{id}.y"))
        .color(color)
        .width(width)
        .label(id)
}

fn arrows(id: &str, color: Color) -> SeriesConfig {
    SeriesConfig::vectors(
        id,
        format!("{id}.x"),
        format!("{id}.y"),
        format!("{id}.u"),
        format!("{id}.v"),
    )
    .color(color)
    .pivot(VectorPivot::Middle)
    .style_vectors(|style| {
        style.scale = VectorScale::Pixels { px_per_unit: 11.0 };
        style.auto_scale = false;
        style.width_px = 1.6;
        style.head_length_px = 9.0;
        style.head_width_px = 8.0;
        style.min_length_px = 0.0;
    })
}

fn pathway(r: &mut Renderer, out: &Path) -> Result {
    let pos: Vec<(f64, f64)> = PROTEINS.iter().map(|p| (p.1, p.2)).collect();
    let mut degree = vec![0.0f64; PROTEINS.len()];
    for &(a, b, _) in &EDGES {
        degree[a] += 1.0;
        degree[b] += 1.0;
    }
    let xs: Vec<f64> = pos.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = pos.iter().map(|p| p.1).collect();
    let fold: Vec<f64> = PROTEINS.iter().map(|p| p.3).collect();
    r.add_column("node.x", &xs)?;
    r.add_column("node.y", &ys)?;
    r.add_column("node.fold", &fold)?;
    r.add_column("node.degree", &degree)?;
    let ink = Color::from_rgb8(40, 40, 48);
    let red = Color::from_rgb8(200, 40, 40);
    let grey = Color::from_rgb8(150, 150, 158);
    let mut series = Vec::new();
    for (id, kind, color, width) in [
        ("binds", Kind::Binds, grey, 1.4),
        ("activates", Kind::Activates, ink, 1.6),
        ("inhibits", Kind::Inhibits, red, 1.6),
    ] {
        let (x, y) = edge_rows(&pos, kind);
        r.add_column(format!("{id}.x"), &x)?;
        r.add_column(format!("{id}.y"), &y)?;
        series.push(edges(id, color, width));
    }
    for (id, kind, color) in [
        ("activates.dir", Kind::Activates, ink),
        ("inhibits.dir", Kind::Inhibits, red),
    ] {
        let [x, y, u, v] = arrow_rows(&pos, kind);
        r.add_column(format!("{id}.x"), &x)?;
        r.add_column(format!("{id}.y"), &y)?;
        r.add_column(format!("{id}.u"), &u)?;
        r.add_column(format!("{id}.v"), &v)?;
        series.push(arrows(id, color));
    }
    series.push(
        SeriesConfig::scatter("proteins", "node.x", "node.y")
            .marker(ScatterShape::CircleFilled, 9.0)
            .color_by("node.fold")
            .size_by("node.degree", [1.0, 7.0], [8.0, 17.0])
            .label("proteins"),
    );
    let mut chart = gallery::titled("EGFR signalling after EGF stimulation", "", "", (1300, 760));
    chart.set_x_range(-0.7, 14.2);
    chart.set_y_range(0.2, 9.1);
    hide_axes(&mut chart);
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![
            Color::from_rgb8(33, 102, 172),
            Color::from_rgb8(247, 247, 247),
            Color::from_rgb8(178, 24, 43),
        ],
    };
    bar.axis.min = -2.5;
    bar.axis.max = 2.5;
    bar.axis.major_spacing = 1.0;
    chart.config_mut().colorbar = Some(bar);
    let mut chart = chart.with_colorbar_title("log2 fold change");
    // Each protein's name just above its marker.
    let label_ink = Color::from_rgb8(25, 25, 30);
    chart.config_mut().annotations.items = PROTEINS
        .iter()
        .zip(&pos)
        .map(|((name, ..), p)| {
            Annotation::text(
                Anchor::Data {
                    x: p.0,
                    y: p.1 + 0.42,
                },
                *name,
                label_ink,
                12.0,
            )
            .with_align(NoteAlign::Center)
        })
        .collect();
    gallery::save(r, &mut chart, &series, &out.join("gallery-pathway.png"))
}

fn hide_axes(chart: &mut Chart) {
    let config = chart.config_mut();
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.top_x,
        &mut config.right_y,
    ] {
        axis.label_style.visible = false;
        axis.tick = renderer::config::TickVisibility::None;
        axis.line_visible = false;
    }
}

/// A synthetic interactome: `n` proteins in communities around a ring, and
/// `m` interactions, most inside a community, with hubs drawn more often.
fn interactome(r: &mut Renderer, out: &Path, n: usize, m: usize) -> Result {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let communities = 48;
    let mut xs = Vec::with_capacity(n);
    let mut ys = Vec::with_capacity(n);
    let mut community = Vec::with_capacity(n);
    for i in 0..n {
        let c = i % communities;
        let angle = std::f64::consts::TAU * c as f64 / communities as f64;
        let ring = if c % 2 == 0 { 0.62 } else { 0.86 };
        let spread = 0.05 + 0.02 * ((c * 7) % 5) as f64;
        xs.push(ring * angle.cos() + spread * rng.normal());
        ys.push(ring * angle.sin() + spread * rng.normal());
        community.push(c as f64);
    }
    // A protein's chance to take part falls off with its index in its
    // community, so a few hubs hold many interactions.
    let pick = |rng: &mut Rng, c: usize| {
        let members = n / communities;
        let k = ((members as f64) * rng.unit().powi(3)) as usize;
        (k * communities + c).min(n - 1)
    };
    let mut ex = Vec::with_capacity(3 * m);
    let mut ey = Vec::with_capacity(3 * m);
    for _ in 0..m {
        let c = (rng.unit() * communities as f64) as usize % communities;
        let d = if rng.unit() < 0.96 {
            c
        } else {
            (rng.unit() * communities as f64) as usize % communities
        };
        let (a, b) = (pick(&mut rng, c), pick(&mut rng, d));
        ex.extend([xs[a] as f32, xs[b] as f32, f32::NAN]);
        ey.extend([ys[a] as f32, ys[b] as f32, f32::NAN]);
    }
    let t = Instant::now();
    r.add_column("ppi.x", &xs)?;
    r.add_column("ppi.y", &ys)?;
    r.add_column("ppi.community", &community)?;
    r.add_column("ppi.edge.x", &ex)?;
    r.add_column("ppi.edge.y", &ey)?;
    let registered = t.elapsed().as_secs_f64() * 1e3;
    let series = [
        SeriesConfig::line("interactions", "ppi.edge.x", "ppi.edge.y")
            .color(Color::from_rgba8(60, 70, 90, 8))
            .width(0.6),
        SeriesConfig::scatter("proteins", "ppi.x", "ppi.y")
            .marker(ScatterShape::CircleFilled, 1.6)
            .color_by("ppi.community"),
    ];
    let mut chart = gallery::titled(
        &format!("{} proteins, {} interactions", grouped(n), grouped(m)),
        "",
        "",
        (1000, 1000),
    );
    chart.set_x_range(-1.15, 1.15);
    chart.set_y_range(-1.15, 1.15);
    hide_axes(&mut chart);
    chart.config_mut().legend.visible = false;
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Turbo;
    bar.axis.min = 0.0;
    bar.axis.max = (communities - 1) as f64;
    bar.visible = false;
    chart.config_mut().colorbar = Some(bar);
    let t = Instant::now();
    gallery::save(r, &mut chart, &series, &out.join("gallery-interactome.png"))?;
    println!(
        "interactome: register {registered:.1} ms, first export {:.1} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    Ok(())
}

/// `n` with thousands grouped.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(d);
    }
    out
}

fn main() -> Result {
    let out = gallery::output_directory("target/pathway-network")?;
    gallery::with_renderer(|r| {
        pathway(r, &out)?;
        let edges = std::env::args().nth(2).map_or(Ok(283_000), |m| m.parse())?;
        interactome(r, &out, 19_700, edges)
    })
}
