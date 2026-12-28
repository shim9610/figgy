//! [`PolarPlot`] and [`RadarChart`]: polar axes, drawn by figgy as
//! registered polar charts through the same pipeline as [`Plot`](crate::Plot).
//!
//! The angle is x and the radius is y. The angle axis only picks which
//! angle ticks and spokes draw (the data always maps one turn from the zero
//! angle), so navigation acts on the radius: a scroll, a pinch or Ctrl +
//! scroll zooms it and a double click resets it. Annotations sit at
//! fractions of the plot area (`[0, 0]` its top-left corner), the anchors
//! the renderer draws on polar axes.

use std::hash::{Hash, Hasher};

use renderer::{AngleUnit, GridShape, PolarOptions};

use crate::annotations::{Arrows, Mark, Note, Text};
use crate::items::{BarChart, Heatmap, Item, Line, Points, RadarPolygon};
use crate::options::{Options, plot_builders};
use crate::plot::General;
use crate::response::PlotResponse;
use crate::shell;

/// The polar options a polar plot or radar chart writes into its
/// document.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PolarSpec {
    zero: f64,
    clockwise: bool,
    unit: AngleUnit,
    sector: Option<[f64; 2]>,
    inner: f32,
    grid: Option<GridShape>,
    /// A radar chart's categories: the angle axis' names.
    pub(crate) categories: Option<Vec<String>>,
    /// A radar chart's fixed radius range.
    pub(crate) radius: Option<[f64; 2]>,
    /// The host's screen angle for the radius labels' ray.
    ray: Option<f64>,
    /// How many of the innermost radius labels are left out.
    skipped: Option<u32>,
    /// Which angle labels draw.
    pub(crate) angle_labels: AngleLabels,
}

/// Which labels a polar plot's or radar chart's angle axis draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AngleLabels {
    /// Every label that fits around the ring: where the labels would
    /// overlap, the renderer keeps every 2nd, 5th, 10th, ... of them, as on
    /// a crowded straight axis. The default.
    #[default]
    Auto,
    /// No angle labels. The spokes and the grid still draw.
    Hidden,
    /// Every `k`-th label, starting with the first (`0` and `1` keep all;
    /// the thinning of [`AngleLabels::Auto`] still applies to the rest).
    /// On a numeric angle axis the spokes are the labelled angles, so they
    /// follow: `Every(2)` draws a spoke and a label every 60°. On a radar
    /// chart or a rose every category keeps its spoke and the others'
    /// labels are left blank; readouts and picks still name them.
    Every(u32),
}

impl PolarSpec {
    fn polar() -> Self {
        Self {
            zero: 0.0,
            clockwise: false,
            unit: AngleUnit::Degrees,
            sector: None,
            inner: 0.0,
            grid: None,
            categories: None,
            radius: None,
            ray: None,
            skipped: None,
            angle_labels: AngleLabels::Auto,
        }
    }

    fn radar(categories: Vec<String>) -> Self {
        Self {
            zero: 90.0,
            clockwise: true,
            grid: Some(GridShape::Polygon),
            categories: Some(categories),
            ..Self::polar()
        }
    }

    /// The document's polar options, keeping what the user dragged in
    /// `current` (the radius label ray's angle).
    /// The radius label ray the builders ask for: the host's, or half a
    /// spoke past the top, off the 90° spoke's label (a radar's first
    /// category) and between two spokes.
    pub(crate) fn host_ray(&self) -> f64 {
        self.ray.unwrap_or(90.0 + self.spoke_degrees() / 2.0)
    }

    /// The document's polar options over `current`'s. The radius label
    /// ray: the builders' when they ask for another than they did when the
    /// document was last written (`written`, B8: the host's
    /// `radius_label_angle` or a radar's category count changed); else the
    /// document's own, where the user may have dragged it.
    pub(crate) fn options(
        &self,
        current: Option<&PolarOptions>,
        written: Option<f64>,
    ) -> PolarOptions {
        let mut options = PolarOptions::new()
            .with_zero_angle_degrees(self.zero)
            .with_clockwise(self.clockwise)
            .with_angle_unit(self.unit)
            .with_sector(self.sector)
            .with_inner_radius_fraction(self.inner)
            .with_grid_shape(self.grid)
            // The centre's label sits on the data drawn there.
            .with_hide_first_radius_label(true);
        let host = self.host_ray();
        let kept = current
            .and_then(|current| current.radial_label_angle_degrees)
            .filter(|_| written.is_some_and(|written| written.to_bits() == host.to_bits()));
        options.radial_label_angle_degrees = Some(kept.unwrap_or(host));
        options.radius_labels_skipped = self.skipped;
        options
    }

    /// The screen angle between neighbouring spokes: a twelfth of the turn,
    /// or one category of a radar chart.
    fn spoke_degrees(&self) -> f64 {
        match &self.categories {
            Some(names) if !names.is_empty() => 360.0 / names.len() as f64,
            _ => 30.0,
        }
    }

    /// The angle values of one full turn.
    pub(crate) fn turn(&self) -> f64 {
        match self.unit {
            AngleUnit::Radians => std::f64::consts::TAU,
            _ => 360.0,
        }
    }

    /// The angle range the angle axis shows: the sector, or one turn.
    pub(crate) fn angle_range(&self) -> [f64; 2] {
        self.sector.unwrap_or([0.0, self.turn()])
    }

    pub(crate) fn hash(&self, hasher: &mut impl Hasher) {
        self.zero.to_bits().hash(hasher);
        self.clockwise.hash(hasher);
        matches!(self.unit, AngleUnit::Radians).hash(hasher);
        self.sector.map(|s| s.map(f64::to_bits)).hash(hasher);
        self.inner.to_bits().hash(hasher);
        self.grid
            .map(|grid| matches!(grid, GridShape::Polygon))
            .hash(hasher);
        self.categories.hash(hasher);
        self.radius.map(|r| r.map(f64::to_bits)).hash(hasher);
        self.ray.map(f64::to_bits).hash(hasher);
        self.skipped.hash(hasher);
        self.angle_labels.hash(hasher);
    }
}

/// A plot on polar axes: lines, points, roses (bars on a categorical
/// angle axis) and annular heatmaps, used as [`Plot`](crate::Plot) is.
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui, theta: &[f64], r: &[f64]) {
/// use egui_figure::{Line, PolarPlot};
///
/// PolarPlot::new("antenna")
///     .zero_angle(90.0)
///     .clockwise(true)
///     .show(ui, |plot_ui| {
///         plot_ui.line(Line::new("gain", theta, r).fill(0.0));
///     });
/// # }
/// ```
///
/// A scroll, a pinch or Ctrl + scroll zooms the radius and a double click
/// resets it; hover, click selection, the arrow keys, the legend and the
/// decoration drags (the title, the legend, the radius label ray, the tick
/// labels, a rose's category labels and, with `allow_plot_area_edit`, the
/// plot area) work as on [`Plot`](crate::Plot).
///
/// The angle labels, the title and the legend take their room first and
/// the circle gets what is left, so a short plot draws a small circle.
/// Give it about 300 × 300 points.
/// A zoom moves the radius only; the angle axis keeps its ticks.
#[derive(Clone, Debug)]
pub struct PolarPlot {
    id: crate::options::WidgetId,
    pub(crate) options: Options,
    polar: PolarSpec,
}

plot_builders!(PolarPlot);

impl PolarPlot {
    /// A polar plot with the id `id_source` (unique within the
    /// parent `Ui`'s id scope: in a loop, use `ui.push_id` or `.id`).
    pub fn new(id_source: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: crate::options::WidgetId::new(id_source),
            options: Options::default(),
            polar: PolarSpec::polar(),
        }
    }

    /// Sets the widget's id, used as given. Without it, the id is the
    /// id source given to `new` in the parent `Ui`'s id scope, read back from
    /// [`PlotResponse::id`](crate::PlotResponse::id). Set it to know the id
    /// before `show`: for [`export_png`](crate::export_png)
    /// or [`FiggyContext::forget`](crate::FiggyContext::forget).
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = self.id.with(id);
        self
    }

    /// Where angle 0 points, in degrees counterclockwise from the right
    /// (default 0; 90 points up).
    pub fn zero_angle(mut self, degrees: f64) -> Self {
        self.polar.zero = degrees;
        self
    }

    /// Angles grow clockwise (default: counterclockwise).
    pub fn clockwise(mut self, clockwise: bool) -> Self {
        self.polar.clockwise = clockwise;
        self
    }

    /// The unit of the angle column (default: degrees).
    pub fn angle_unit(mut self, unit: AngleUnit) -> Self {
        self.polar.unit = unit;
        self
    }

    /// Shows only the angles in `range` (at most one turn).
    pub fn sector(mut self, range: std::ops::RangeInclusive<f64>) -> Self {
        self.polar.sector = Some([*range.start(), *range.end()]);
        self
    }

    /// A hole at the centre, as a share of the radius (`0..=0.9`).
    pub fn inner_radius(mut self, share: f32) -> Self {
        self.polar.inner = share;
        self
    }

    /// Circular grid rings (default), or polygons over a rose's categories.
    pub fn grid_shape(mut self, shape: GridShape) -> Self {
        self.polar.grid = Some(shape);
        self
    }

    /// The screen direction of the radius labels' ray, in degrees
    /// counterclockwise from the right (default: half a spoke past the
    /// top). The user can turn it by dragging the labels.
    pub fn radius_label_angle(mut self, degrees: f64) -> Self {
        self.polar.ray = Some(degrees);
        self
    }

    /// Leaves out the `count` innermost radius labels, where they would sit
    /// on the data near the centre (their rings still draw).
    pub fn skip_inner_radius_labels(mut self, count: u32) -> Self {
        self.polar.skipped = Some(count);
        self
    }

    /// Which angle labels draw (default [`AngleLabels::Auto`]): all that
    /// fit, none, or every k-th.
    pub fn angle_labels(mut self, labels: AngleLabels) -> Self {
        self.polar.angle_labels = labels;
        self
    }

    /// Shows the plot with the items `build` adds.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        build: impl FnOnce(&mut PolarPlotUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let mut plot_ui = PolarPlotUi {
            items: Vec::new(),
            marks: Vec::new(),
            edit: None,
        };
        let inner = build(&mut plot_ui);
        let mut options = self.options;
        options.polar = true;
        let mut kind =
            General::new(plot_ui.items, plot_ui.marks, Some(self.polar)).with_edit(plot_ui.edit);
        shell::show(ui, self.id.resolve(ui), &options, &mut kind, inner)
    }
}

/// The items of one frame of a [`PolarPlot`]: the kinds the renderer draws
/// on polar axes.
pub struct PolarPlotUi<'a> {
    items: Vec<Item<'a>>,
    marks: Vec<Mark<'a>>,
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, renderer::Config>>,
}

crate::options::ui_configure!(PolarPlotUi, renderer::Config, "document");

impl<'a> PolarPlotUi<'a> {
    /// Adds a line: x is the angle, y the radius.
    pub fn line(&mut self, line: Line<'a>) {
        self.items.push(Item::Line(line));
    }

    /// Adds markers: x is the angle, y the radius.
    pub fn points(&mut self, points: Points<'a>) {
        self.items.push(Item::Points(points));
    }

    /// Adds a rose: one bar per category around the turn.
    pub fn bar_chart(&mut self, bars: BarChart<'a>) {
        self.items.push(Item::Bars(bars));
    }

    /// Adds a heatmap of annular cells: x is the angle, y the radius.
    pub fn heatmap(&mut self, heatmap: Heatmap<'a>) {
        self.items.push(Item::Heatmap(heatmap));
    }

    /// Adds text at a fraction of the plot area.
    pub fn text(&mut self, text: Text) {
        self.marks.push(Mark::Text(text));
    }

    /// Adds a boxed note at a fraction of the plot area.
    pub fn note(&mut self, note: Note) {
        self.marks.push(Mark::Note(note));
    }

    /// Adds arrows between fractions of the plot area.
    pub fn arrows(&mut self, arrows: Arrows<'a>) {
        self.marks.push(Mark::Arrows(arrows));
    }
}

/// A radar (spider) chart: one polygon per series over named categories
/// around the turn, all on one radius.
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui, a: &[f64]) {
/// use egui_figure::{RadarChart, RadarPolygon};
///
/// RadarChart::new("skills")
///     .categories(["Speed", "Power", "Range", "Cost", "Comfort"])
///     .show(ui, |radar| {
///         radar.polygon(RadarPolygon::new("Model A", a).fill(true));
///     });
/// # }
/// ```
///
/// A hover or click reports the category row of a vertex, outline or fill
/// ([`DataIndex::Point`](crate::DataIndex::Point)); the arrow keys step
/// along the categories and across the polygons. The radius zooms as on a
/// [`PolarPlot`], value labels drag, and the decorations (the title, the
/// legend, the radius label ray and each category label) drag.
///
/// Like a [`PolarPlot`], the chart gives its category labels, title and
/// legend their room first: give it about 300 × 300 points.
#[derive(Clone, Debug)]
pub struct RadarChart {
    id: crate::options::WidgetId,
    pub(crate) options: Options,
    polar: PolarSpec,
}

plot_builders!(RadarChart);

impl RadarChart {
    /// A radar chart with the id `id_source` (unique within the
    /// parent `Ui`'s id scope: in a loop, use `ui.push_id` or `.id`).
    pub fn new(id_source: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: crate::options::WidgetId::new(id_source),
            options: Options::default(),
            polar: PolarSpec::radar(Vec::new()),
        }
    }

    /// Sets the widget's id, used as given. Without it, the id is the
    /// id source given to `new` in the parent `Ui`'s id scope, read back from
    /// [`PlotResponse::id`](crate::PlotResponse::id). Set it to know the id
    /// before `show`: for [`export_png`](crate::export_png)
    /// or [`FiggyContext::forget`](crate::FiggyContext::forget).
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = self.id.with(id);
        self
    }

    /// The category names around the turn, one per polygon value.
    pub fn categories<S: AsRef<str>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.polar.categories = Some(
            names
                .into_iter()
                .map(|name| name.as_ref().to_owned())
                .collect(),
        );
        self
    }

    /// A fixed radius range (default: fitted to the data, from 0).
    pub fn range(mut self, range: std::ops::RangeInclusive<f64>) -> Self {
        self.polar.radius = Some([*range.start(), *range.end()]);
        self
    }

    /// Where the first category points, in degrees counterclockwise from
    /// the right (default 90: up).
    pub fn zero_angle(mut self, degrees: f64) -> Self {
        self.polar.zero = degrees;
        self
    }

    /// The categories run clockwise (default) or counterclockwise.
    pub fn clockwise(mut self, clockwise: bool) -> Self {
        self.polar.clockwise = clockwise;
        self
    }

    /// Polygon grid rings (default) or circles.
    pub fn grid_shape(mut self, shape: GridShape) -> Self {
        self.polar.grid = Some(shape);
        self
    }

    /// The screen direction of the radius labels' ray, in degrees
    /// counterclockwise from the right (default: half a spoke past the
    /// top). The user can turn it by dragging the labels.
    pub fn radius_label_angle(mut self, degrees: f64) -> Self {
        self.polar.ray = Some(degrees);
        self
    }

    /// Leaves out the `count` innermost radius labels, where they would sit
    /// on the data near the centre (their rings still draw).
    pub fn skip_inner_radius_labels(mut self, count: u32) -> Self {
        self.polar.skipped = Some(count);
        self
    }

    /// Which angle labels draw (default [`AngleLabels::Auto`]): all that
    /// fit, none, or every k-th.
    pub fn angle_labels(mut self, labels: AngleLabels) -> Self {
        self.polar.angle_labels = labels;
        self
    }

    /// Shows the chart with the polygons `build` adds.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        build: impl FnOnce(&mut RadarUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let mut radar = RadarUi {
            items: Vec::new(),
            marks: Vec::new(),
            edit: None,
        };
        let inner = build(&mut radar);
        let mut options = self.options;
        options.polar = true;
        let mut kind =
            General::new(radar.items, radar.marks, Some(self.polar)).with_edit(radar.edit);
        shell::show(ui, self.id.resolve(ui), &options, &mut kind, inner)
    }
}

/// The polygons and annotations of one frame of a [`RadarChart`].
pub struct RadarUi<'a> {
    items: Vec<Item<'a>>,
    marks: Vec<Mark<'a>>,
    /// The host's edit of the document (`configure`).
    edit: Option<crate::options::Edit<'a, renderer::Config>>,
}

crate::options::ui_configure!(RadarUi, renderer::Config, "document");

impl<'a> RadarUi<'a> {
    /// Adds a polygon.
    pub fn polygon(&mut self, polygon: RadarPolygon<'a>) {
        self.items.push(Item::Radar(polygon));
    }

    /// Adds text at a fraction of the plot area.
    pub fn text(&mut self, text: Text) {
        self.marks.push(Mark::Text(text));
    }

    /// Adds a boxed note at a fraction of the plot area.
    pub fn note(&mut self, note: Note) {
        self.marks.push(Mark::Note(note));
    }

    /// Adds arrows between fractions of the plot area.
    pub fn arrows(&mut self, arrows: Arrows<'a>) {
        self.marks.push(Mark::Arrows(arrows));
    }
}
