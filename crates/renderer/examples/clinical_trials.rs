//! Swimmer and spider plots of an oncology trial (#675, #683).
//!
//! - `gallery-swimmer.png`: one horizontal bar per patient for the time on
//!   treatment, coloured by best response. Markers show the first response,
//!   progression, death, and an arrow for a patient still on treatment.
//! - `gallery-spider.png`: each patient's percent change in the sum of
//!   target lesion diameters at every scan, as lines coloured by best
//!   response, over the +20 % progression and −30 % response thresholds.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the times,
//! the responses, the event times and the percent changes. It also sorts
//! the patients. A swimmer bar takes its colour from the patient's response
//! class through a state column, and the legend names the classes with
//! swatches. The spider plot splits the patients by class, one series each,
//! so its legend names them: each patient's scans are registered once, in
//! its class's columns, one line per patient, broken by NaN between
//! patients. The data is synthetic:
//! 28 patients.
//!
//! cargo run --locked --release -p figgy-renderer --example clinical_trials -- [out-dir]
use renderer::config::{LegendCorner, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, DataLineStyleConfig, DataRenderType, DataScatterStyleConfig,
    RangeBarSeries, RangeColor, RangeStateStyle, ScatterShape, XySeries,
};
use renderer::line::LineStylePreset;
use renderer::{
    Annotation, AnnotationAxis, Category, Chart, Color, ExportOptions, ExportSource, Renderer,
    SeriesConfig,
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

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }
}

/// The best response classes and their colours.
const RESPONSES: [(&str, &str, [u8; 3]); 4] = [
    ("cr", "Complete response", [26, 133, 82]),
    ("pr", "Partial response", [66, 133, 196]),
    ("sd", "Stable disease", [230, 160, 40]),
    ("pd", "Progressive disease", [200, 55, 55]),
];

/// One patient of the trial.
struct Patient {
    name: String,
    /// Index into [`RESPONSES`].
    response: usize,
    /// Months on treatment.
    months: f64,
    /// Month of the first response, for a responder.
    first_response: Option<f64>,
    /// Month of progression, if the disease progressed.
    progression: Option<f64>,
    /// Month of death, if the patient died during follow-up.
    death: Option<f64>,
    /// Still on treatment at the data cut.
    ongoing: bool,
    /// (week, percent change from baseline) at each scan.
    scans: Vec<(f64, f64)>,
}

fn trial() -> Vec<Patient> {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut patients: Vec<Patient> = (0..28)
        .map(|i| {
            // 4 complete, 9 partial, 8 stable, 7 progressive.
            let response = [1, 2, 3, 1, 0, 2, 1, 3, 2, 1, 3, 0, 2, 1][i % 14];
            let (months, depth) = match response {
                0 => (rng.between(20.0, 34.0), rng.between(-100.0, -85.0)),
                1 => (rng.between(9.0, 30.0), rng.between(-70.0, -32.0)),
                2 => (rng.between(5.0, 18.0), rng.between(-24.0, 12.0)),
                _ => (rng.between(1.5, 7.0), rng.between(25.0, 70.0)),
            };
            let ongoing = response <= 1 && rng.unit() < 0.6;
            let progression = (!ongoing && response > 0).then_some(months);
            let death = (response == 3 && rng.unit() < 0.5).then(|| months + rng.between(0.5, 3.0));
            let first_response = (response <= 1).then(|| rng.between(1.4, 4.2));
            // A scan every six weeks while on treatment: the change moves
            // toward its depth, and a progressing patient's rises at the end.
            let weeks = months * 52.0 / 12.0;
            let mut scans = vec![(0.0, 0.0)];
            let mut week = 6.0;
            while week <= weeks {
                let t = (week / 18.0).min(1.0);
                let mut change = depth * (1.0 - (1.0 - t).powi(2)) + rng.between(-4.0, 4.0);
                if progression.is_some() && week + 6.0 > weeks {
                    change = change.max(0.0) + 25.0;
                }
                scans.push((week, change));
                week += 6.0;
            }
            Patient {
                name: format!("P{:02}", i + 1),
                response,
                months,
                first_response,
                progression,
                death,
                ongoing,
                scans,
            }
        })
        .collect();
    // Longest on treatment at the top.
    patients.sort_by(|a, b| a.months.total_cmp(&b.months));
    patients
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

/// Registers the bars (row, start, end, response class), the event markers
/// (month, row) and each class's spider lines (week, change).
fn register(r: &mut Renderer, patients: &[Patient]) -> Result {
    let row: Vec<f64> = (0..patients.len()).map(|row| row as f64).collect();
    let start = vec![0.0; patients.len()];
    let end: Vec<f64> = patients.iter().map(|p| p.months).collect();
    let response: Vec<f64> = patients.iter().map(|p| p.response as f64).collect();
    r.add_column("bar.row", &row)?;
    r.add_column("bar.start", &start)?;
    r.add_column("bar.end", &end)?;
    r.add_column("bar.response", &response)?;
    for (k, (id, ..)) in RESPONSES.iter().enumerate() {
        // One line per patient, broken by NaN between patients.
        let (mut week, mut change) = (Vec::new(), Vec::new());
        for p in patients.iter().filter(|p| p.response == k) {
            for &(w, c) in &p.scans {
                week.push(w);
                change.push(c);
            }
            week.push(f64::NAN);
            change.push(f64::NAN);
        }
        r.add_column(format!("spider.week.{id}"), &week)?;
        r.add_column(format!("spider.change.{id}"), &change)?;
    }
    for (id, _, _, _, when) in EVENTS {
        let (x, y): (Vec<f64>, Vec<f64>) = patients
            .iter()
            .enumerate()
            .filter_map(|(row, p)| when(p).map(|month| (month, row as f64)))
            .unzip();
        r.add_column(format!("event.x.{id}"), &x)?;
        r.add_column(format!("event.y.{id}"), &y)?;
    }
    Ok(())
}

/// The swimmer's event markers: id, legend label, shape, colour and the
/// month each patient shows it, if they do.
type Event = (
    &'static str,
    &'static str,
    ScatterShape,
    [u8; 3],
    fn(&Patient) -> Option<f64>,
);

const EVENTS: [Event; 4] = [
    (
        "response",
        "First response",
        ScatterShape::TriangleFilled,
        [30, 30, 30],
        |p| p.first_response,
    ),
    (
        "progression",
        "Progression",
        ScatterShape::DiamondFilled,
        [120, 20, 20],
        |p| p.progression,
    ),
    (
        "death",
        "Death",
        ScatterShape::CrossFilled,
        [30, 30, 30],
        |p| p.death,
    ),
    (
        "ongoing",
        "On treatment",
        ScatterShape::TriangleRightFilled,
        [90, 90, 90],
        // Just past the bar's end.
        |p| p.ongoing.then_some(p.months + 0.7),
    ),
];

/// The bars, one series coloured by each patient's response class, then
/// the event markers. The bars carry no label: the legend names the classes
/// with swatches.
fn swimmer_series() -> Vec<SeriesConfig> {
    let mut bars = RangeBarSeries::new(Color::BLACK, "bar.start");
    bars.color_by = RangeColor::State {
        column: "bar.response".into(),
        styles: RESPONSES
            .iter()
            .map(|&(.., color)| RangeStateStyle::new(rgb(color)))
            .collect(),
    };
    let mut series = vec![SeriesConfig::new(
        "bars",
        "bar.row",
        "bar.end",
        DataRenderType::RangeBars(bars),
    )];
    series.extend(EVENTS.iter().map(|(id, label, shape, color, _)| {
        SeriesConfig::new(
            format!("events.{id}"),
            format!("event.x.{id}"),
            format!("event.y.{id}"),
            DataRenderType::Xy(XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_color(rgb(*color))
                    .with_point_shape(shape.clone())
                    .with_point_size(10.0),
            )),
        )
        .label(*label)
    }));
    series
}

fn spider_series() -> Vec<SeriesConfig> {
    RESPONSES
        .iter()
        .map(|&(id, label, color)| {
            SeriesConfig::new(
                format!("spider.{id}"),
                format!("spider.week.{id}"),
                format!("spider.change.{id}"),
                DataRenderType::Xy(XySeries::new(
                    Some(
                        DataScatterStyleConfig::new()
                            .with_point_color(rgb(color))
                            .with_point_shape(ScatterShape::CircleFilled)
                            .with_point_size(5.0),
                    ),
                    Some(
                        DataLineStyleConfig::new()
                            .with_line_color(rgb(color))
                            .with_line_width(1.6),
                    ),
                )),
            )
            .label(label)
        })
        .collect()
}

fn swimmer(patients: &[Patient]) -> (Chart, Vec<SeriesConfig>) {
    let mut chart = Chart::sized(1000, 900)
        .with_title("Time on treatment")
        .with_x_title("Months since first dose")
        .with_y_title("Patient");
    let longest = patients.iter().map(|p| p.months + 1.5).fold(0.0, f64::max);
    chart.set_x_range(0.0, longest.ceil());
    {
        let config = chart.config_mut();
        // Row `k` of the bar and event columns is category `k`: the first
        // category is the bottom row.
        config.left_y.categories = Some(
            patients
                .iter()
                .map(|p| Category::new(p.name.as_str(), p.name.as_str()))
                .collect(),
        );
        config.left_y.tick = TickVisibility::None;
        config.grid.show_major_y = false;
        config.set_bar_groups(Some(
            BarGroups::new()
                .with_direction(CategoryBarDirection::Horizontal)
                .with_group_width(0.62)
                .with_bar_gap(0.0),
        ));
    }
    let series = swimmer_series();
    for &(_, label, color) in &RESPONSES {
        chart = chart.with_legend_swatch(label, rgb(color));
    }
    let mut chart = chart.with_legend_from(&series);
    chart.config_mut().legend.corner = LegendCorner::BottomRight;
    chart.fit_layout();
    (chart, series)
}

fn spider() -> (Chart, Vec<SeriesConfig>) {
    let mut chart = Chart::sized(1000, 760)
        .with_title("Change in target lesions")
        .with_x_title("Weeks since first dose")
        .with_y_title("Change from baseline (%)");
    chart.set_x_range(0.0, 150.0);
    chart.set_y_range(-100.0, 100.0);
    let dashed = |value: f64| {
        Annotation::reference_line(AnnotationAxis::Y, value, Color::from_rgb8(90, 90, 90), 1.0)
            .with_line_style(LineStylePreset::Dash)
    };
    chart.config_mut().annotations.items = vec![
        Annotation::reference_line(AnnotationAxis::Y, 0.0, Color::from_rgb8(60, 60, 60), 1.2),
        dashed(20.0),
        dashed(-30.0),
    ];
    let series = spider_series();
    let mut chart = chart.with_legend_from(&series);
    chart.config_mut().legend.corner = LegendCorner::TopRight;
    chart.fit_layout();
    (chart, series)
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
    let patients = trial();
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    register(&mut r, &patients)?;
    let (chart, series) = swimmer(&patients);
    save(&mut r, &chart, &series, &out.join("gallery-swimmer.png"))?;
    let (chart, series) = spider();
    save(&mut r, &chart, &series, &out.join("gallery-spider.png"))?;
    Ok(())
}
