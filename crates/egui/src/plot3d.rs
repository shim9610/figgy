//! [`Plot3D`]: surfaces, lines and points in a 3D box, drawn by figgy as a
//! registered `View3d` chart through the same pipeline as
//! [`Plot`](crate::Plot).
//!
//! A drag on the plot orbits the camera (`Config::orbit_view`), a scroll, a
//! pinch or Ctrl + scroll moves it farther and back (`Config::zoom_view`),
//! and a double click restores the builder's camera and the fitted ranges.
//! The box is fitted to the plot at the default distance and never drawn
//! larger, so its axes' labels stay on the plot: a zoom in stops at that
//! first fit.
//! Annotations sit at fractions of the plot area, the anchors 3D draws.

use std::hash::{Hash, Hasher};

use renderer::data_config::{MatrixOrientation, MatrixRef};
use renderer::view3d::Projection3d;
use renderer::{ColorMap, ColumnSource, Config, SeriesConfig, View3d};

use crate::annotations::{Arrows, Mark, Note, Text};
use crate::items::{Column, Item, MarkerShape, PlotColumn, Role, color, hash_colormap, lend};
use crate::options::{Options, plot_builders};
use crate::plot::General;
use crate::response::PlotResponse;
use crate::shell;

/// The camera distances the renderer takes, in half-diagonals of the box
/// (the model's `DISTANCE_RANGE`).
const DISTANCE: (f64, f64) = (1.2, 100.0);

/// The camera and box a 3D plot writes into its document.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct View3dSpec {
    azimuth: f64,
    elevation: f64,
    distance: f64,
    projection: Projection3d,
    box_aspect: Option<[f64; 3]>,
    pub(crate) publication: bool,
    pub(crate) z_label: Option<String>,
    /// The host's tick spacing on x, y and z.
    spacing: [Option<f64>; 3],
}

impl View3dSpec {
    fn new() -> Self {
        Self {
            azimuth: -60.0,
            elevation: 30.0,
            distance: 3.0,
            projection: Projection3d::Orthographic,
            box_aspect: None,
            publication: false,
            z_label: None,
            spacing: [None; 3],
        }
    }

    /// The builder's camera.
    pub(crate) fn camera(&self) -> [f64; 3] {
        [self.azimuth, self.elevation, self.distance]
    }

    /// The document's view, with the camera `camera` (the user's, while
    /// they orbit) and the builder's projection and box.
    pub(crate) fn view(&self, camera: [f64; 3]) -> View3d {
        View3d::new()
            .with_azimuth_degrees(camera[0])
            .with_elevation_degrees(camera[1])
            .with_distance(camera[2])
            .with_projection(self.projection)
            .with_box_aspect(self.box_aspect)
    }

    /// Writes the view into `config`, keeping the camera it shows, and the
    /// z axis' label.
    pub(crate) fn write(&self, config: &mut Config) {
        let camera = config
            .view_3d()
            .map(|view| [view.azimuth_degrees, view.elevation_degrees, view.distance])
            .unwrap_or_else(|| self.camera());
        config.set_view_3d(Some(self.view(camera)));
        self.write_spacing(config);
        config.right_y.title_option.visible = self.z_label.is_some();
        if let Some(label) = &self.z_label {
            let current = &config.right_y.title_option.text;
            config.right_y.title_option.text = renderer::text::RichText::plain(
                label,
                current.color,
                current.font_size,
                current.font.clone(),
            );
        }
    }

    /// Writes the host's tick spacing into the box axes; the fit picks the
    /// others.
    pub(crate) fn write_spacing(&self, config: &mut Config) -> bool {
        let mut changed = false;
        for (k, spacing) in self.spacing.iter().enumerate() {
            let Some(spacing) = spacing else {
                continue;
            };
            let axis = match k {
                0 => &mut config.bottom_x,
                1 => &mut config.left_y,
                _ => &mut config.right_y,
            };
            if axis.major_spacing != *spacing {
                axis.major_spacing = *spacing;
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn hash(&self, hasher: &mut impl Hasher) {
        std::mem::discriminant(&self.projection).hash(hasher);
        self.spacing.map(|s| s.map(f64::to_bits)).hash(hasher);
        self.box_aspect.map(|a| a.map(f64::to_bits)).hash(hasher);
        self.publication.hash(hasher);
        self.z_label.hash(hasher);
    }
}

/// A plot in a 3D box: surfaces, lines and points over x, y and z, used as
/// [`Plot`](crate::Plot) is.
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui, x: &[f64], y: &[f64], z: &[f64]) {
/// use egui_figure::{Plot3D, Points3D};
///
/// Plot3D::new("cloud").show(ui, |plot| {
///     plot.points(Points3D::new("samples", x, y, z).color_by_z(true));
/// });
/// # }
/// ```
///
/// A drag orbits, a scroll or pinch zooms the camera out and back in (never
/// larger than the first fit, which keeps the axes' labels on the plot), a
/// double click resets it; hover, click selection, the arrow keys, the legend and the
/// decoration drags (the title, the legend, the colour bar, the box axes,
/// their tick labels and titles and, with `allow_plot_area_edit`, the plot
/// area) work as on [`Plot`](crate::Plot).
///
/// The box's axis labels and the colour bar take their room first, so a
/// short plot draws a small box. Give it about 300 × 300 points. Hovering
/// empty space shows no x/y readout: a point on the screen is no single
/// data coordinate in 3D.
#[derive(Clone, Debug)]
pub struct Plot3D {
    id: crate::options::WidgetId,
    pub(crate) options: Options,
    view: View3dSpec,
}

plot_builders!(Plot3D);

impl Plot3D {
    /// A 3D plot with the id `id_source` (unique within the
    /// parent `Ui`'s id scope: in a loop, use `ui.push_id` or `.id`).
    pub fn new(id_source: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: crate::options::WidgetId::new(id_source),
            options: Options::default(),
            view: View3dSpec::new(),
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

    /// The camera's turn around z, in degrees from +x toward +y (default
    /// -60). A value that is not finite is ignored.
    pub fn azimuth(mut self, degrees: f64) -> Self {
        if degrees.is_finite() {
            self.view.azimuth = degrees;
        }
        self
    }

    /// The camera's height above the floor, in degrees, held to
    /// `-90..=90` as the orbit holds it (default 30). A value that
    /// is not finite is ignored.
    pub fn elevation(mut self, degrees: f64) -> Self {
        if degrees.is_finite() {
            self.view.elevation = degrees.clamp(-90.0, 90.0);
        }
        self
    }

    /// The camera's distance in half-diagonals of the box, held to
    /// `1.2..=100` as a zoom holds it (default 3). A value that is
    /// not finite is ignored. The box is fitted to the plot at 3 and not
    /// drawn larger nearer than that: a nearer orthographic camera looks
    /// the same, and a nearer perspective one only steepens the
    /// perspective.
    pub fn distance(mut self, distance: f64) -> Self {
        if distance.is_finite() {
            self.view.distance = distance.clamp(DISTANCE.0, DISTANCE.1);
        }
        self
    }

    /// An orthographic (default) or perspective projection.
    pub fn projection(mut self, projection: Projection3d) -> Self {
        self.view.projection = projection;
        self
    }

    /// The box's proportions along x, y and z (default `[1, 1, 0.75]`),
    /// each held to `0.05..=20`. A value that is not finite keeps
    /// the default's.
    pub fn box_aspect(mut self, aspect: [f64; 3]) -> Self {
        const DEFAULT: [f64; 3] = [1.0, 1.0, 0.75];
        let mut held = DEFAULT;
        for (axis, value) in aspect.into_iter().enumerate() {
            if value.is_finite() {
                held[axis] = value.clamp(0.05, 20.0);
            }
        }
        self.view.box_aspect = Some(held);
        self
    }

    /// The publication look (#564): far parts fade, silhouettes are
    /// outlined, creases darken and surfaces are matte. Appearance only.
    pub fn publication(mut self, on: bool) -> Self {
        self.view.publication = on;
        self
    }

    /// The z axis' label.
    pub fn z_axis_label(mut self, label: impl Into<String>) -> Self {
        self.view.z_label = Some(label.into());
        self
    }

    /// The step between the x axis' ticks, in data units (default: the
    /// fit's). Labels that would crowd a short axis on screen are thinned
    /// either way ([#576](https://github.com/shim9610/figgy/issues/576)).
    pub fn x_tick_spacing(mut self, step: f64) -> Self {
        self.view.spacing[0] = (step.is_finite() && step > 0.0).then_some(step);
        self
    }

    /// The step between the y axis' ticks ([`Self::x_tick_spacing`]).
    pub fn y_tick_spacing(mut self, step: f64) -> Self {
        self.view.spacing[1] = (step.is_finite() && step > 0.0).then_some(step);
        self
    }

    /// The step between the z axis' ticks ([`Self::x_tick_spacing`]).
    pub fn z_tick_spacing(mut self, step: f64) -> Self {
        self.view.spacing[2] = (step.is_finite() && step > 0.0).then_some(step);
        self
    }

    /// Shows the plot with the items `build` adds.
    pub fn show<'a, R>(
        self,
        ui: &mut egui::Ui,
        build: impl FnOnce(&mut Plot3DUi<'a>) -> R,
    ) -> PlotResponse<R> {
        let mut plot = Plot3DUi {
            items: Vec::new(),
            marks: Vec::new(),
        };
        let inner = build(&mut plot);
        let mut options = self.options;
        options.three_d = true;
        let mut kind = General::new(plot.items, plot.marks, None).with_view_3d(self.view);
        shell::show(ui, self.id.resolve(ui), &options, &mut kind, inner)
    }
}

/// The items of one frame of a [`Plot3D`].
pub struct Plot3DUi<'a> {
    items: Vec<Item<'a>>,
    marks: Vec<Mark<'a>>,
}

impl<'a> Plot3DUi<'a> {
    /// Adds a surface.
    pub fn surface(&mut self, surface: Surface<'a>) {
        self.items.push(Item::Surface(surface));
    }

    /// Adds a line through 3D points.
    pub fn line(&mut self, line: Line3D<'a>) {
        self.items.push(Item::Line3D(line));
    }

    /// Adds 3D markers.
    pub fn points(&mut self, points: Points3D<'a>) {
        self.items.push(Item::Points3D(points));
    }

    /// Adds text at a fraction of the plot area.
    #[allow(dead_code)] // Annotations return with #603's renderer path.
    pub(crate) fn text(&mut self, text: Text) {
        self.marks.push(Mark::Text(text));
    }

    /// Adds a boxed note at a fraction of the plot area.
    #[allow(dead_code)] // Annotations return with #603's renderer path.
    pub(crate) fn note(&mut self, note: Note) {
        self.marks.push(Mark::Note(note));
    }

    /// Adds arrows between fractions of the plot area.
    #[allow(dead_code)] // Annotations return with #603's renderer path.
    pub(crate) fn arrows(&mut self, arrows: Arrows<'a>) {
        self.marks.push(Mark::Arrows(arrows));
    }
}

/// A surface over a grid: the height at `(x[i], y[j])` is `columns[i][j]`,
/// one host column per x position, coloured by height through a colour
/// map. The plot fits x, y and z with a 5 % margin on each, so the
/// surface's peak stays off the box's lid.
pub struct Surface<'a> {
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    x: Column<'a>,
    y: Column<'a>,
    columns: Vec<Column<'a>>,
    pub(crate) colormap: Option<ColorMap>,
    levels: Option<Vec<f64>>,
    wireframe: bool,
    pub(crate) revision: u64,
}

impl Surface<'_> {
    /// The grid points along x and y: a cell selection's bounds.
    pub(crate) fn grid(&self) -> [usize; 2] {
        [self.columns.len(), self.y.len()]
    }
}

impl<'a> Surface<'a> {
    /// A surface named `name` over the grid `x` by `y`, with one host
    /// column of heights per x position.
    pub fn new<X, Y, C>(
        name: impl Into<String>,
        x: X,
        y: Y,
        columns: impl IntoIterator<Item = C>,
    ) -> Self
    where
        X: Into<PlotColumn<'a>>,
        Y: Into<PlotColumn<'a>>,
        C: Into<PlotColumn<'a>>,
    {
        Self {
            name: name.into(),
            id: None,
            x: lend(x),
            y: lend(y),
            columns: columns.into_iter().map(|column| lend(column)).collect(),
            colormap: None,
            levels: None,
            wireframe: false,
            revision: 0,
        }
    }

    /// The colour map of the heights (default: the colour bar's).
    pub fn colormap(mut self, colormap: ColorMap) -> Self {
        self.colormap = Some(colormap);
        self
    }

    /// Isolines on the box's floor at the host's `levels`.
    pub fn contours(mut self, levels: impl IntoIterator<Item = f64>) -> Self {
        self.levels = Some(levels.into_iter().collect());
        self
    }

    /// Draws the grid's lines over the surface.
    pub fn wireframe(mut self, on: bool) -> Self {
        self.wireframe = on;
        self
    }

    /// The data's revision ([`Line::revision`](crate::Line::revision)).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`](crate::IdSource) says.
    pub fn id(mut self, id: impl Into<crate::items::IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }

    pub(crate) fn visit(&self, column: &mut dyn FnMut(Role, &dyn ColumnSource)) {
        column(Role::X, self.x.as_ref());
        column(Role::Y, self.y.as_ref());
        for (index, matrix) in self.columns.iter().enumerate() {
            column(Role::Matrix(index), matrix.as_ref());
        }
    }

    pub(crate) fn hash_style(&self, hasher: &mut impl Hasher) {
        self.columns.len().hash(hasher);
        hash_colormap(self.colormap.as_ref(), hasher);
        self.levels.as_ref().map(Vec::len).hash(hasher);
        for level in self.levels.iter().flatten() {
            level.to_bits().hash(hasher);
        }
        self.wireframe.hash(hasher);
    }

    pub(crate) fn series(&self, series_id: String, id: &dyn Fn(Role) -> String) -> SeriesConfig {
        let matrix = MatrixRef::new(
            (0..self.columns.len())
                .map(|index| id(Role::Matrix(index)))
                .collect(),
            MatrixOrientation::ColumnsAreX,
        );
        let mut series = match &self.levels {
            Some(levels) => {
                SeriesConfig::contours(series_id, id(Role::X), id(Role::Y), matrix, levels.clone())
                    .filled()
            }
            None => SeriesConfig::heatmap(series_id, id(Role::X), id(Role::Y), matrix),
        }
        .label(&self.name);
        if self.wireframe
            && let renderer::data_config::DataRenderType::Field(field) = &mut series.render_type
        {
            let surface = field
                .surface
                .take()
                .unwrap_or_else(renderer::SurfaceStyle::new);
            field.surface =
                Some(surface.with_wireframe(Some(renderer::view3d::SurfaceWireframe::new())));
        }
        series
    }
}

/// A line through the points `(x[i], y[i], z[i])`.
pub struct Line3D<'a> {
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    x: Column<'a>,
    y: Column<'a>,
    z: Column<'a>,
    color: Option<egui::Color32>,
    width: f32,
    pub(crate) revision: u64,
}

impl<'a> Line3D<'a> {
    /// The host's `.color`, if any.
    pub(crate) fn explicit_color(&self) -> Option<egui::Color32> {
        self.color
    }

    /// A line named `name` through the host's `x`, `y` and `z` columns.
    pub fn new<X, Y, Z>(name: impl Into<String>, x: X, y: Y, z: Z) -> Self
    where
        X: Into<PlotColumn<'a>>,
        Y: Into<PlotColumn<'a>>,
        Z: Into<PlotColumn<'a>>,
    {
        Self {
            name: name.into(),
            id: None,
            x: lend(x),
            y: lend(y),
            z: lend(z),
            color: None,
            width: 1.5,
            revision: 0,
        }
    }

    /// The line's colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The line's width in points.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// The data's revision ([`Line::revision`](crate::Line::revision)).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`](crate::IdSource) says.
    pub fn id(mut self, id: impl Into<crate::items::IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }

    pub(crate) fn visit(&self, column: &mut dyn FnMut(Role, &dyn ColumnSource)) {
        column(Role::X, self.x.as_ref());
        column(Role::Y, self.y.as_ref());
        column(Role::Z, self.z.as_ref());
    }

    pub(crate) fn hash_style(&self, hasher: &mut impl Hasher) {
        self.color.hash(hasher);
        self.width.to_bits().hash(hasher);
    }

    pub(crate) fn series(
        &self,
        series_id: String,
        id: &dyn Fn(Role) -> String,
        paint: renderer::Color,
        pixels_per_point: f32,
    ) -> SeriesConfig {
        SeriesConfig::line(series_id, id(Role::X), id(Role::Y))
            .z(id(Role::Z))
            .label(&self.name)
            .color(self.color.map_or(paint, color))
            .width(self.width * pixels_per_point)
    }
}

/// Markers at the points `(x[i], y[i], z[i])`.
pub struct Points3D<'a> {
    pub(crate) name: String,
    pub(crate) id: Option<egui::Id>,
    x: Column<'a>,
    y: Column<'a>,
    z: Column<'a>,
    color: Option<egui::Color32>,
    radius: f32,
    shape: MarkerShape,
    by_z: bool,
    pub(crate) colormap: Option<ColorMap>,
    pub(crate) revision: u64,
}

impl<'a> Points3D<'a> {
    /// The host's `.color`, if any.
    pub(crate) fn explicit_color(&self) -> Option<egui::Color32> {
        self.color
    }

    /// Markers named `name` at the host's `x`, `y` and `z` columns.
    pub fn new<X, Y, Z>(name: impl Into<String>, x: X, y: Y, z: Z) -> Self
    where
        X: Into<PlotColumn<'a>>,
        Y: Into<PlotColumn<'a>>,
        Z: Into<PlotColumn<'a>>,
    {
        Self {
            name: name.into(),
            id: None,
            x: lend(x),
            y: lend(y),
            z: lend(z),
            color: None,
            radius: 3.0,
            shape: MarkerShape::default(),
            by_z: false,
            colormap: None,
            revision: 0,
        }
    }

    /// The markers' colour (default: the next palette colour).
    pub fn color(mut self, color: impl Into<egui::Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The markers' radius in points.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// The markers' shape.
    pub fn shape(mut self, shape: MarkerShape) -> Self {
        self.shape = shape;
        self
    }

    /// Colours each marker by its height through the colour bar.
    pub fn color_by_z(mut self, on: bool) -> Self {
        self.by_z = on;
        self
    }

    /// The colour map of the heights when the markers are coloured by
    /// height (default: the style's).
    pub fn colormap(mut self, colormap: ColorMap) -> Self {
        self.colormap = Some(colormap);
        self
    }

    /// The data's revision ([`Line::revision`](crate::Line::revision)).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// The item's identity in the plot, as egui_plot's `Line::id`: its
    /// columns, candle summary and selection follow it wherever the item
    /// is in the list and whatever its name. Without one, an item is told
    /// apart by its kind, its name and its order among same-named items of
    /// its kind, and a renamed item is a new one that uploads its data
    /// again. Set an id for a label carrying a live value (`"signal (60
    /// fps)"`), and when the host reorders same-named items.
    ///
    /// An `egui::Id` is used as given; a string or an integer is hashed
    /// once (`.id("sig1")`), as [`IdSource`](crate::IdSource) says.
    pub fn id(mut self, id: impl Into<crate::items::IdSource>) -> Self {
        self.id = Some(id.into().0);
        self
    }

    /// Whether the markers take their colour from their height.
    pub(crate) fn colors_by_z(&self) -> bool {
        self.by_z
    }

    pub(crate) fn visit(&self, column: &mut dyn FnMut(Role, &dyn ColumnSource)) {
        column(Role::X, self.x.as_ref());
        column(Role::Y, self.y.as_ref());
        column(Role::Z, self.z.as_ref());
    }

    pub(crate) fn hash_style(&self, hasher: &mut impl Hasher) {
        self.color.hash(hasher);
        self.radius.to_bits().hash(hasher);
        self.shape.hash(hasher);
        self.by_z.hash(hasher);
        hash_colormap(self.colormap.as_ref(), hasher);
    }

    pub(crate) fn series(
        &self,
        series_id: String,
        id: &dyn Fn(Role) -> String,
        paint: renderer::Color,
        pixels_per_point: f32,
    ) -> SeriesConfig {
        let mut series = SeriesConfig::scatter(series_id, id(Role::X), id(Role::Y))
            .z(id(Role::Z))
            .label(&self.name)
            .color(self.color.map_or(paint, color))
            .marker(self.shape.shape(true), 2.0 * self.radius * pixels_per_point);
        if self.by_z {
            series = series.color_by(id(Role::Z));
        }
        series
    }
}

/// Moves a 3D plot's colour bar next to its box. The renderer fits the
/// box by its projected size and centres it in the data area, so on a wide
/// plot the box leaves a wide empty band before the bar. The bar moves left
/// until it sits its own gap past the box's right-most ink (the box, its
/// axes, tick labels and axis titles) at the camera shown, so it follows
/// an orbit; it never moves right of its place in the layout. The bar's
/// offset does not reflow the layout. Once the user drags the bar, it stays
/// where they put it. Placement only. A workaround until the
/// renderer anchors a 3D chart's colour bar to the box ([#578](https://github.com/shim9610/figgy/issues/578)).
pub(crate) fn fit_box_inset(
    renderer: &mut renderer::Renderer,
    id: renderer::ChartId,
    slot: &mut crate::slot::WidgetSlot,
    force: bool,
) -> Result<(), crate::Error> {
    let config = renderer.chart(id)?.config();
    let camera = config
        .view_3d()
        .map(|view| [view.azimuth_degrees, view.elevation_degrees, view.distance]);
    let Some(offset) = config.colorbar.as_ref().map(|bar| bar.offset_x) else {
        return Ok(());
    };
    // The user dragged the bar: it stays where they put it.
    if slot
        .bar_offset
        .is_some_and(|left| (left - offset).abs() > 1e-3)
    {
        return Ok(());
    }
    if !force && camera == slot.box_camera {
        return Ok(());
    }
    slot.box_camera = camera;
    let inset = box_inset(config, slot.box_inset).unwrap_or(0.0);
    if (inset - slot.box_inset).abs() < 0.5 {
        slot.bar_offset = Some(offset);
        return Ok(());
    }
    let mut config = config.clone();
    let moved = offset - (inset - slot.box_inset);
    if let Some(bar) = config.colorbar.as_mut() {
        bar.offset_x = moved;
    }
    renderer.chart_mut(id)?.set_config(config)?;
    slot.box_inset = inset;
    slot.bar_offset = Some(moved);
    Ok(())
}

/// How far left of its place in the layout the colour bar of `config`
/// (now moved left by `moved`) sits its gap past the box's right-most ink.
fn box_inset(config: &Config, moved: f32) -> Option<f32> {
    use renderer::SelectionGeometry;
    let hitmap = renderer::HitMap::for_active_layer(config);
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let right = |name: &str| {
        hitmap
            .find(name)
            .and_then(|hit| hitmap.get(hit))
            .and_then(|element| element.bounds(config, &measure))
            .filter(|bounds| bounds.width > 0.0)
            .map(|bounds| bounds.x + bounds.width)
    };
    let bar = hitmap
        .find("colorbar")
        .and_then(|hit| hitmap.get(hit))
        .and_then(|element| element.bounds(config, &measure))?;
    let matrix = config.view_matrix()?;
    let mut ink = f32::MIN;
    for corner in View3d::corners() {
        ink = ink.max(matrix.project(corner)?[0] as f32);
    }
    // The box axes' elements: x on the bottom slot, y on the left, z on
    // the right.
    for name in [
        "axis_bottom",
        "axis_left",
        "axis_right",
        "tick_labels_bottom",
        "tick_labels_left",
        "tick_labels_right",
        "axis_title_bottom",
        "axis_title_left",
        "axis_title_right",
    ] {
        if let Some(edge) = right(name) {
            ink = ink.max(edge);
        }
    }
    let gap = config.colorbar.as_ref()?.gap_px.max(0.0);
    let rest = bar.x + moved;
    Some((rest - ink - gap).max(0.0))
}
