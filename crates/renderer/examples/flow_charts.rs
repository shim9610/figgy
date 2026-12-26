//! Flow charts (#678, #677): a flow column laid out by the renderer, its
//! nodes drawn by one ribbon series and its links by another.
//!
//! - `gallery-sankey.png`: haematopoietic differentiation as a Sankey
//!   diagram: cells counted at three time points, each band the cells that
//!   moved from one state to the next, coloured by where they came from.
//! - `gallery-chord.png`: ligand-receptor interactions between eight cell
//!   types as a chord diagram: each band the interactions from a sender's
//!   ligands to a receiver's receptors.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! counts per link. The renderer sums them per node once, at upload, and
//! lays the nodes and links out (the layout the maintainer assigned to it
//! in #678). The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example flow_charts -- [out-dir]
use renderer::config::TickVisibility;
use renderer::data_config::DataRenderType;
use renderer::{
    Chart, ChordLayout, Color, ExportOptions, ExportSource, FlowColor, FlowLayout, FlowNode,
    FlowPart, FlowSource, PolarOptions, Renderer, RibbonSeries, SankeyLayout, SeriesConfig,
};
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

/// The cell states, their time point (the Sankey stage) and colour.
const STATES: [(&str, u32, (u8, u8, u8)); 11] = [
    ("HSC", 0, (68, 1, 84)),
    ("MPP", 0, (59, 82, 139)),
    ("CMP", 1, (33, 145, 140)),
    ("CLP", 1, (94, 201, 98)),
    ("MEP", 1, (253, 231, 37)),
    ("Erythroid", 2, (214, 39, 40)),
    ("Megakaryocyte", 2, (255, 127, 14)),
    ("Granulocyte", 2, (148, 103, 189)),
    ("Monocyte", 2, (140, 86, 75)),
    ("B cell", 2, (31, 119, 180)),
    ("T cell", 2, (23, 190, 207)),
];

/// Cells moving from one state to the next: (from, to, cells).
const TRANSITIONS: [(u32, u32, f64); 14] = [
    (0, 2, 3_100.0),
    (0, 3, 1_200.0),
    (0, 4, 1_700.0),
    (1, 2, 2_600.0),
    (1, 3, 2_300.0),
    (1, 4, 900.0),
    (2, 7, 3_200.0),
    (2, 8, 2_500.0),
    (3, 9, 2_100.0),
    (3, 10, 1_400.0),
    (4, 5, 1_900.0),
    (4, 6, 700.0),
    (2, 6, 400.0),
    (3, 8, 300.0),
];

/// The cell types of the chord diagram and their colour.
const CELL_TYPES: [(&str, (u8, u8, u8)); 8] = [
    ("Fibroblast", (31, 119, 180)),
    ("Endothelial", (255, 127, 14)),
    ("Macrophage", (44, 160, 44)),
    ("T cell", (214, 39, 40)),
    ("B cell", (148, 103, 189)),
    ("NK cell", (140, 86, 75)),
    ("Epithelial", (227, 119, 194)),
    ("Dendritic", (23, 190, 207)),
];

fn save(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], path: &Path) -> Result {
    r.save_blocking(
        ExportSource::chart(chart, series),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        path,
    )?;
    println!("{}", path.display());
    Ok(())
}

fn upload(r: &mut Renderer, id: &str, links: &[(u32, u32, f64)]) -> Result {
    let from: Vec<u32> = links.iter().map(|l| l.0).collect();
    let to: Vec<u32> = links.iter().map(|l| l.1).collect();
    let weight: Vec<f64> = links.iter().map(|l| l.2).collect();
    r.upsert_flow(
        id,
        &FlowSource {
            from: &from,
            to: &to,
            weight: &weight,
        },
    )?;
    Ok(())
}

/// The links series of flow `column`, coloured like its sources at
/// `alpha`, under its node series `nodes`.
fn links(column: &str, nodes: &str, alpha: u8) -> SeriesConfig {
    let mut ribbon = RibbonSeries::flow_links(column, nodes, Color::from_rgba8(0, 0, 0, alpha));
    if let Some(flow) = ribbon.flow.as_mut()
        && let FlowPart::Links { color, .. } = &mut flow.part
    {
        *color = FlowColor::Source;
    }
    SeriesConfig::of_kind("links", "", "", DataRenderType::Ribbon(ribbon))
}

fn hide_axes(config: &mut renderer::Config) {
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_minor_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_y = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.top_x,
        &mut config.right_y,
    ] {
        axis.label_style.visible = false;
        axis.tick = TickVisibility::None;
        axis.line_visible = false;
        axis.title_option.visible = false;
    }
}

fn sankey(r: &mut Renderer, out: &Path) -> Result {
    upload(r, "fates", &TRANSITIONS)?;
    let nodes: Vec<FlowNode> = STATES
        .iter()
        .map(|&(_, stage, color)| FlowNode::new(rgb(color)).with_stage(stage))
        .collect();
    let mut layout = SankeyLayout::new();
    layout.node_width = 0.08;
    layout.gap_fraction = 0.04;
    let names = STATES.iter().map(|s| s.0.to_string()).collect();
    let node_series = SeriesConfig::of_kind(
        "states",
        "",
        "",
        DataRenderType::Ribbon(
            RibbonSeries::flow_nodes("fates", nodes, FlowLayout::Sankey(layout))
                .with_flow_names(names),
        ),
    );
    let series = [links("fates", "states", 110), node_series];
    let mut chart = Chart::placed(0, 0, 1000, 620)
        .with_title("Haematopoietic differentiation: day 0, day 3, day 7");
    hide_axes(chart.config_mut());
    // The stages span 0 .. 2.08; room on the right for the last names.
    chart.set_x_range(-0.02, 2.45);
    chart.set_y_range(0.0, 15_000.0);
    chart.fit_layout();
    save(r, &chart, &series, &out.join("gallery-sankey.png"))
}

fn chord(r: &mut Renderer, out: &Path) -> Result {
    // Interactions from a sender's ligands to a receiver's receptors: a
    // fixed pattern, heavier from the stromal and myeloid cells.
    let mut interactions = Vec::new();
    for from in 0..CELL_TYPES.len() as u32 {
        for to in 0..CELL_TYPES.len() as u32 {
            let weight = f64::from((from * 7 + to * 3) % 11 + 1)
                * if from < 3 { 3.0 } else { 1.0 }
                * if from == to { 0.5 } else { 1.0 };
            interactions.push((from, to, weight));
        }
    }
    upload(r, "talk", &interactions)?;
    let nodes: Vec<FlowNode> = CELL_TYPES
        .iter()
        .map(|&(_, color)| FlowNode::new(rgb(color)))
        .collect();
    let mut layout = ChordLayout::new();
    layout.gap_fraction = 0.08;
    layout.inner = 84.0;
    layout.outer = 92.0;
    let names = CELL_TYPES.iter().map(|c| c.0.to_string()).collect();
    let node_series = SeriesConfig::of_kind(
        "cell types",
        "",
        "",
        DataRenderType::Ribbon(
            RibbonSeries::flow_nodes("talk", nodes, FlowLayout::Chord(layout))
                .with_flow_names(names),
        ),
    );
    let series = [links("talk", "cell types", 120), node_series];
    let mut chart =
        Chart::placed(0, 0, 860, 860).with_title("Ligand-receptor interactions between cell types");
    {
        let config = chart.config_mut();
        let mut polar = PolarOptions::default();
        polar.zero_angle_degrees = 90.0;
        polar.clockwise = true;
        config.set_polar(Some(polar));
        hide_axes(config);
    }
    chart.set_x_range(0.0, 360.0);
    chart.set_y_range(0.0, 112.0);
    chart.fit_layout();
    save(r, &chart, &series, &out.join("gallery-chord.png"))
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    sankey(&mut r, &out)?;
    chord(&mut r, &out)?;
    Ok(())
}
