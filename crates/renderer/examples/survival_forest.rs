//! A Kaplan-Meier survival plot with its number-at-risk table, and a forest
//! plot with its estimate columns (#655, #676).
//!
//! - `gallery-kaplan-meier.png`: the survival of two trial arms as step
//!   lines, a cross at every censored patient, and the number of patients
//!   still at risk every six months in a table under the time axis.
//! - `gallery-forest.png`: each study's hazard ratio as a square with its
//!   95 % confidence interval, the pooled estimate as a diamond (a polygon
//!   annotation), a line at
//!   no effect on a logarithmic axis, and the ratios and weights in
//!   columns right of the plot.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! survival estimates, the numbers at risk, the hazard ratios, their
//! intervals and the weights, and it writes every table cell as text. The
//! tables are `AnnotationKind::Table` items: their cells follow the x axis
//! (the at-risk table) or the y rows (the forest columns), so they stay
//! under their months or beside their studies when the chart is resized,
//! and a cell whose month is zoomed out of view is not drawn. The data is
//! synthetic: 240 patients, 9 studies.
//!
//! cargo run --locked --release -p figgy-renderer --example survival_forest -- [out-dir]
use renderer::config::{AxisScale, ExtraTick, LegendCorner, TickVisibility};
use renderer::data_config::{LineInterpolation, ScatterShape};
use renderer::{
    Anchor, Annotation, AnnotationAxis, AnnotationKind, Category, Chart, Color, DockSide,
    ExportOptions, ExportSource, Renderer, SeriesConfig, ShapeStyle, TableAnnotation, TableLine,
    TableStyle,
};
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A small deterministic generator (xorshift64*), so every run draws the
/// same trial.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        (bits as f64 + 1.0) / (1u64 << 53) as f64
    }
}

/// The two arms: id, legend label, colour and monthly hazard.
const ARMS: [(&str, &str, [u8; 3], f64); 2] = [
    ("treatment", "Treatment", [36, 110, 190], 0.028),
    ("control", "Control", [205, 80, 50], 0.052),
];

/// The months the at-risk table counts at.
const AT_RISK: [f64; 7] = [0.0, 6.0, 12.0, 18.0, 24.0, 30.0, 36.0];

const FOLLOW_UP: f64 = 36.0;

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

/// One arm's Kaplan-Meier estimate: the step curve's corners, the censored
/// patients' (month, survival) and the number at risk at each month of
/// [`AT_RISK`].
struct Arm {
    month: Vec<f64>,
    survival: Vec<f64>,
    censored: (Vec<f64>, Vec<f64>),
    at_risk: Vec<usize>,
}

fn arm(rng: &mut Rng, hazard: f64, patients: usize) -> Arm {
    // (month, died) per patient: an exponential event time, censored by a
    // uniform entry over the first 18 months or the end of follow-up.
    let mut times: Vec<(f64, bool)> = (0..patients)
        .map(|_| {
            let event = -rng.unit().ln() / hazard;
            let limit = FOLLOW_UP - 18.0 * rng.unit();
            let dropout = -rng.unit().ln() / 0.01;
            let censor = limit.min(dropout);
            if event <= censor {
                (event, true)
            } else {
                (censor, false)
            }
        })
        .collect();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut at = patients;
    let mut s = 1.0;
    let (mut month, mut survival) = (vec![0.0], vec![1.0]);
    let mut censored = (Vec::new(), Vec::new());
    for &(t, died) in &times {
        if died {
            s *= 1.0 - 1.0 / at as f64;
            month.push(t);
            survival.push(s);
        } else {
            censored.0.push(t);
            censored.1.push(s);
        }
        at -= 1;
    }
    month.push(FOLLOW_UP);
    survival.push(s);
    let at_risk = AT_RISK
        .iter()
        .map(|&m| times.iter().filter(|(t, _)| *t >= m).count())
        .collect();
    Arm {
        month,
        survival,
        censored,
        at_risk,
    }
}

fn kaplan_meier(r: &mut Renderer) -> Result<(Chart, Vec<SeriesConfig>)> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut series = Vec::new();
    let mut lines = Vec::new();
    for &(id, label, color, hazard) in &ARMS {
        let a = arm(&mut rng, hazard, 120);
        r.add_column(format!("{id}.month"), &a.month)?;
        r.add_column(format!("{id}.survival"), &a.survival)?;
        r.add_column(format!("{id}.censor.month"), &a.censored.0)?;
        r.add_column(format!("{id}.censor.survival"), &a.censored.1)?;
        series.push(
            SeriesConfig::line(id, format!("{id}.month"), format!("{id}.survival"))
                .label(label)
                .color(rgb(color))
                .width(2.5)
                .interpolation(LineInterpolation::StepPost),
        );
        series.push(
            SeriesConfig::scatter(
                format!("{id}.censored"),
                format!("{id}.censor.month"),
                format!("{id}.censor.survival"),
            )
            .color(rgb(color))
            .marker(ScatterShape::Plus, 9.0),
        );
        lines.push(TableLine::new(
            label,
            a.at_risk.iter().map(|n| n.to_string()).collect(),
        ));
    }
    let mut chart = Chart::sized(1000, 720)
        .with_title("Overall survival")
        .with_x_title("Months since randomisation")
        .with_y_title("Survival probability");
    chart.set_x_range(0.0, FOLLOW_UP);
    chart.set_y_range(0.0, 1.05);
    let table = TableAnnotation::new(
        AnnotationAxis::X,
        DockSide::Bottom,
        // Past the tick labels and the axis title.
        76.0,
        AT_RISK.to_vec(),
        lines,
    )
    .with_title(Some(renderer::text::RichText::plain(
        "Number at risk",
        Color::from_rgb8(30, 30, 30),
        15.0,
        "",
    )))
    .with_style(TableStyle::new().with_font_size(15.0).with_line_gap(8.0));
    chart.config_mut().annotations.items = vec![Annotation::new(AnnotationKind::Table(table))];
    // The legend names the arms; the censor marks share their colour.
    let named: Vec<SeriesConfig> = series
        .iter()
        .filter(|s| !s.series_id.ends_with("censored"))
        .cloned()
        .collect();
    let mut chart = chart.with_legend_from(&named);
    chart.config_mut().legend.corner = LegendCorner::TopRight;
    chart.fit_layout();
    Ok((chart, series))
}

/// One study of the meta-analysis: name, hazard ratio, 95 % interval and
/// weight (%).
const STUDIES: [(&str, f64, f64, f64, f64); 9] = [
    ("ALPHA 2011", 0.82, 0.61, 1.10, 9.8),
    ("BRISK 2013", 0.64, 0.45, 0.91, 8.1),
    ("CEDAR 2014", 0.91, 0.72, 1.15, 14.2),
    ("DELTA-2 2016", 0.58, 0.36, 0.93, 5.4),
    ("EMBER 2017", 0.77, 0.60, 0.99, 13.0),
    ("FJORD 2019", 1.05, 0.74, 1.49, 7.6),
    ("GALE 2020", 0.69, 0.52, 0.92, 11.9),
    ("HALO 2022", 0.73, 0.57, 0.94, 14.6),
    ("IONA 2024", 0.85, 0.66, 1.09, 15.4),
];

/// The pooled estimate (computed by the host): hazard ratio and interval.
const POOLED: (f64, f64, f64) = (0.78, 0.71, 0.86);

fn forest(r: &mut Renderer) -> Result<(Chart, Vec<SeriesConfig>)> {
    let n = STUDIES.len();
    // Row 0 is the pooled estimate at the bottom; the studies above it in
    // their listed order, the first at the top.
    let row = |k: usize| (n - k) as f64;
    let estimate: Vec<f64> = STUDIES.iter().map(|s| s.1).collect();
    let rows: Vec<f64> = (0..n).map(row).collect();
    // Each interval as one segment, broken by NaN between studies.
    let mut ci_x = Vec::new();
    let mut ci_y = Vec::new();
    for (k, s) in STUDIES.iter().enumerate() {
        ci_x.extend([s.2, s.3, f64::NAN]);
        ci_y.extend([row(k), row(k), f64::NAN]);
    }
    r.add_column("forest.estimate", &estimate)?;
    r.add_column("forest.row", &rows)?;
    r.add_column("forest.ci.x", &ci_x)?;
    r.add_column("forest.ci.y", &ci_y)?;
    let ink = Color::from_rgb8(40, 52, 70);
    let blue = Color::from_rgb8(36, 110, 190);
    let series = vec![
        SeriesConfig::line("intervals", "forest.ci.x", "forest.ci.y")
            .color(ink)
            .width(1.8),
        SeriesConfig::scatter("estimates", "forest.estimate", "forest.row")
            .color(blue)
            .marker(ScatterShape::SquareFilled, 11.0),
    ];
    // The pooled estimate as a diamond spanning its interval on row 0.
    let corner = |x: f64, y: f64| Anchor::Data { x, y };
    let diamond = Annotation::new(AnnotationKind::Polygon {
        vertices: vec![
            corner(POOLED.1, 0.0),
            corner(POOLED.0, 0.32),
            corner(POOLED.2, 0.0),
            corner(POOLED.0, -0.32),
        ],
        style: ShapeStyle::new().with_fill(Some(Color::from_rgb8(200, 60, 45))),
    });
    let mut chart = Chart::sized(1100, 640)
        .with_title("Hazard ratio for death, treatment vs control")
        .with_x_title("Hazard ratio (log scale)")
        .with_y_title("");
    {
        let config = chart.config_mut();
        config.bottom_x.scale = AxisScale::Logarithmic;
        config.grid.show_major_y = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        // Row k of the columns is category k: the pooled row at the bottom.
        let mut names: Vec<Category> = vec![Category::new("pooled", "Pooled (random effects)")];
        names.extend(STUDIES.iter().rev().map(|s| Category::new(s.0, s.0)));
        config.left_y.categories = Some(names.into());
        config.left_y.tick = TickVisibility::None;
    }
    chart.set_x_range(0.3, 2.0);
    // Labelled ticks at the ratios a reader looks for; the one at 1
    // replaces the axis' own decade label.
    let ink_text =
        |t: &str| renderer::text::RichText::plain(t, Color::from_rgb8(30, 30, 30), 16.0, "");
    chart.config_mut().bottom_x.extra_ticks = [0.3, 0.5, 0.75, 1.0, 1.5, 2.0]
        .iter()
        .map(|&v| ExtraTick::new(v).with_text(Some(ink_text(&format!("{v}")))))
        .collect();
    // The estimate columns: one cell per row, the pooled row included.
    let mut positions = vec![0.0];
    positions.extend((0..n).map(row));
    let mut ratio = vec![format!("{:.2} ({:.2}-{:.2})", POOLED.0, POOLED.1, POOLED.2)];
    ratio.extend(
        STUDIES
            .iter()
            .map(|s| format!("{:.2} ({:.2}-{:.2})", s.1, s.2, s.3)),
    );
    let mut weight = vec!["100.0".to_string()];
    weight.extend(STUDIES.iter().map(|s| format!("{:.1}", s.4)));
    let columns = TableAnnotation::new(
        AnnotationAxis::Y,
        DockSide::Right,
        24.0,
        positions,
        vec![
            TableLine::new("HR (95% CI)", ratio),
            TableLine::new("Weight (%)", weight),
        ],
    )
    .with_style(TableStyle::new().with_font_size(15.0).with_line_gap(28.0));
    chart.config_mut().annotations.items = vec![
        Annotation::reference_line(AnnotationAxis::X, 1.0, Color::from_rgb8(90, 90, 90), 1.2),
        diamond,
        Annotation::new(AnnotationKind::Table(columns)),
    ];
    chart.config_mut().legend.visible = false;
    chart.fit_layout();
    Ok((chart, series))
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
    let (chart, series) = kaplan_meier(&mut r)?;
    save(
        &mut r,
        &chart,
        &series,
        &out.join("gallery-kaplan-meier.png"),
    )?;
    let (chart, series) = forest(&mut r)?;
    save(&mut r, &chart, &series, &out.join("gallery-forest.png"))?;
    Ok(())
}
