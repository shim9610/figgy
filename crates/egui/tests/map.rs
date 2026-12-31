//! The map widget (#971 part 3): tiles lent through a `MapSource` each
//! frame, the camera owned by the widget, picks, the arrow keys, the
//! typesetting, pending tiles and the export.
#![cfg(all(not(target_arch = "wasm32"), feature = "map"))]

use std::collections::{HashMap, HashSet};

use egui_figure::renderer::{
    Color, MapCamera, MapConfig, MapLayerStyle, MapSource, TileId, TileReply,
};
use egui_figure::{
    DataIndex, ExportScale, FiggyContext, FiggyOptions, Legend, MapPlot, PlotResponse, Points, Text,
};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
use model::map::fgm::{self, SectionData, SectionKind};

const RED: Color = Color::new(1.0, 0.0, 0.0, 1.0);
const BLUE: Color = Color::new(0.0, 0.0, 1.0, 1.0);

/// An in-memory archive; the ids in `pending` answer `Pending`.
#[derive(Default)]
struct Archive {
    tiles: HashMap<TileId, Vec<u8>>,
    pending: HashSet<TileId>,
    max_level: u8,
}

impl MapSource for Archive {
    fn max_level(&self) -> u8 {
        self.max_level
    }
    fn tile(&self, id: TileId) -> TileReply<'_> {
        if self.pending.contains(&id) {
            return TileReply::Pending;
        }
        self.tiles
            .get(&id)
            .map_or(TileReply::Empty, |bytes| TileReply::Ready(bytes))
    }
    fn feature_count(&self, _layer: u32) -> Option<u64> {
        Some(2)
    }
}

fn v(x: f64, y: f64) -> u32 {
    fgm::pack_vertex(
        fgm::quantize(x, fgm::DEFAULT_BUFFER),
        fgm::quantize(y, fgm::DEFAULT_BUFFER),
    )
}

/// Tile 0/0/0: two fill squares (features 0 and 1 of layer 0) and a line
/// (layer 1) along the top.
fn world() -> Archive {
    let square = |[x0, y0, x1, y1]: [f64; 4]| [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    let mut vertices = square([0.3, 0.3, 0.5, 0.7]).to_vec();
    vertices.extend(square([0.55, 0.3, 0.7, 0.7]));
    let indices = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    let starts = [0, 4, 8];
    let line = [v(0.1, 0.1), v(0.9, 0.1)];
    let sections = [
        SectionData {
            layer: 0,
            kind: SectionKind::Fill,
            vertices: &vertices,
            indices: &indices,
            item_starts: &starts,
            item_features: &[0, 1],
            edge_flags: &[],
            labels: &[],
            strings: &[],
        },
        SectionData {
            layer: 1,
            kind: SectionKind::Line,
            vertices: &line,
            indices: &[],
            item_starts: &[0, 2],
            item_features: &[0],
            edge_flags: &[],
            labels: &[],
            strings: &[],
        },
    ];
    let mut tile = Vec::new();
    fgm::write_tile(&sections, fgm::DEFAULT_BUFFER, &mut tile).expect("tile");
    let mut archive = Archive::default();
    archive.tiles.insert(TileId { z: 0, x: 0, y: 0 }, tile);
    archive
}

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

/// What the test app shows and what the widget reported.
struct App {
    archive: Archive,
    revision: u64,
    title: Option<&'static str>,
    bad_style: bool,
    note: bool,
    edit: bool,
    twice: bool,
    /// Plot items over the map: points at these longitudes and latitudes.
    points: Option<(Vec<f64>, Vec<f64>)>,
    legend: bool,
    /// The items' document edit is refused.
    bad_plot: bool,
    id: Option<egui::Id>,
    plot: Option<egui::Rect>,
    pointer: Option<[f64; 2]>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    annotation: Option<String>,
    view_changed: bool,
    errors: Vec<String>,
}

fn app(archive: Archive) -> App {
    App {
        archive,
        revision: 0,
        title: None,
        bad_style: false,
        note: false,
        edit: false,
        twice: false,
        points: None,
        legend: false,
        bad_plot: false,
        id: None,
        plot: None,
        pointer: None,
        hovered: None,
        selected: None,
        annotation: None,
        view_changed: false,
        errors: Vec::new(),
    }
}

fn record<R>(a: &mut App, response: &PlotResponse<R>) {
    a.id = Some(response.id);
    a.plot = response.plot_rect;
    a.pointer = response.pointer;
    a.hovered = response.hovered_data.clone();
    a.selected = response.selected_data.clone();
    a.annotation = response.selected_annotation.clone();
    a.view_changed |= response.interaction.view_changed;
    if let Some(error) = &response.error {
        a.errors.push(error.to_string());
    }
}

fn styles(doc: &mut MapConfig, title: Option<&str>, bad: bool) {
    doc.layers = vec![
        MapLayerStyle::new(0).with_fill(RED),
        MapLayerStyle::new(1).with_line(BLUE, if bad { -1.0 } else { 6.0 }),
    ];
    doc.highlight.color = Color::new(0.0, 0.8, 0.0, 1.0);
    if let Some(title) = title {
        *doc = doc.clone().with_title(title);
    }
}

fn show(ui: &mut egui::Ui, a: &mut App) {
    let revision = a.revision;
    let (title, bad, note) = (a.title, a.bad_style, a.note);
    let draw = |ui: &mut egui::Ui, a: &App| {
        let mut plot = MapPlot::new("world").edit_decorations(a.edit);
        if a.legend {
            plot = plot.plot_legend(Legend::default());
        }
        plot.show(ui, &a.archive, |map| {
            map.configure(revision, move |doc| styles(doc, title, bad));
            if note {
                map.text(Text::new("place", [-20.0, 0.0], "Here"));
            }
            let bad_plot = a.bad_plot;
            if let Some((lon, lat)) = &a.points {
                map.plot(|plot| {
                    if bad_plot {
                        plot.configure(1, |config| config.bottom_x.max = f64::NAN);
                    }
                    plot.points(
                        Points::new("cities", lon.as_slice(), lat.as_slice())
                            .color(egui::Color32::from_rgb(255, 0, 255))
                            .radius(6.0),
                    );
                });
            }
        })
    };
    let response = draw(ui, a);
    record(a, &response);
    if a.twice {
        // egui's own clash marker paints a glyph the test fonts lack.
        ui.ctx()
            .options_mut(|options| options.warn_on_id_clash = false);
        let again = draw(ui, a);
        record(a, &again);
    }
}

fn harness<'a>(rs: &egui_wgpu::RenderState, ppp: f32, state: App) -> Harness<'a, App> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(egui::vec2(520.0, 520.0))
        .with_pixels_per_point(ppp)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(rs.clone()))
        .build_ui_state(
            move |ui, state| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("context");
                }
                show(ui, state);
            },
            state,
        )
}

fn no_errors(a: &App) {
    assert!(a.errors.is_empty(), "{:?}", a.errors);
}

fn red(p: &image::Rgba<u8>) -> bool {
    p[0] > 200 && p[1] < 80 && p[2] < 80
}

fn context(h: &Harness<'_, App>) -> FiggyContext {
    FiggyContext::get(&h.ctx).expect("context")
}

fn camera(h: &Harness<'_, App>) -> MapCamera {
    let id = h.state().id.expect("id");
    context(h).map_camera(id).expect("state").expect("a map")
}

/// The map's area centre and the world's pixel scale at zoom 0 (512 px).
fn centre(h: &Harness<'_, App>) -> egui::Pos2 {
    h.state().plot.expect("plot rect").center()
}

/// A point at tile-local (x, y) of the world, at the default camera.
fn at(h: &Harness<'_, App>, x: f32, y: f32) -> egui::Pos2 {
    let c = centre(h);
    egui::pos2(c.x + (x - 0.5) * 512.0, c.y + (y - 0.5) * 512.0)
}

fn drag(h: &mut Harness<'_, App>, from: egui::Pos2, by: egui::Vec2) {
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    for k in 1..=4 {
        h.event(egui::Event::PointerMoved(from + by * (k as f32 / 4.0)));
        h.step();
    }
    h.event(egui::Event::PointerButton {
        pos: from + by,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, App>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(3);
}

fn key(h: &mut Harness<'_, App>, key: egui::Key) {
    h.key_press(key);
    h.run_steps(2);
}

#[test]
fn the_map_draws_its_tiles_and_exports_at_1x_and_2x() {
    let rs = render_state();
    let mut h = harness(&rs, 1.0, app(world()));
    h.run_steps(3);
    no_errors(h.state());
    let image = h.render().expect("render");
    if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
        image.save(format!("{dir}/map.png")).expect("save");
    }
    let square = at(&h, 0.4, 0.5);
    assert!(red(image.get_pixel(square.x as u32, square.y as u32)));
    let gap = at(&h, 0.525, 0.5);
    assert!(!red(image.get_pixel(gap.x as u32, gap.y as u32)));
    let id = h.state().id.expect("id");
    let one = MapPlot::export_png(&h.ctx, id, ExportScale::X1, &h.state().archive)
        .expect("a map")
        .expect("png");
    let two = MapPlot::export_png(&h.ctx, id, ExportScale::X2, &h.state().archive)
        .expect("a map")
        .expect("png");
    let (one, two) = (
        image::load_from_memory(&one).expect("png").to_rgba8(),
        image::load_from_memory(&two).expect("png").to_rgba8(),
    );
    assert_eq!(
        (two.width(), two.height()),
        (one.width() * 2, one.height() * 2)
    );
    let ink = |i: &image::RgbaImage| i.pixels().filter(|p| red(p)).count();
    assert!(ink(&one) > 10_000, "{}", ink(&one));
    let ratio = ink(&two) as f64 / ink(&one) as f64;
    assert!((3.6..4.4).contains(&ratio), "{ratio}");
    // The pointer reads as longitude and latitude.
    h.hover_at(centre(&h));
    h.run_steps(2);
    let [lon, lat] = h.state().pointer.expect("pointer");
    assert!(lon.abs() < 1.0 && lat.abs() < 1.0, "{lon} {lat}");
}

#[test]
fn hover_click_and_the_arrow_keys_pick_features() {
    let rs = render_state();
    let mut h = harness(&rs, 1.0, app(world()));
    h.run_steps(3);
    let first = DataIndex::MapFeature {
        layer: 0,
        feature: 0,
    };
    let second = DataIndex::MapFeature {
        layer: 0,
        feature: 1,
    };
    h.hover_at(at(&h, 0.4, 0.5));
    h.run_steps(3);
    assert_eq!(h.state().hovered, Some(first.clone()));
    let before = h.render().expect("render");
    let p = at(&h, 0.4, 0.5);
    click(&mut h, p);
    no_errors(h.state());
    assert_eq!(h.state().selected, Some(first.clone()));
    // The selected feature draws in the highlight.
    h.hover_at(egui::pos2(2.0, 2.0));
    h.run_steps(2);
    let after = h.render().expect("render");
    let changed = before
        .pixels()
        .zip(after.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 100, "{changed}");
    key(&mut h, egui::Key::ArrowRight);
    assert_eq!(h.state().selected, Some(second));
    key(&mut h, egui::Key::ArrowRight);
    assert_eq!(h.state().selected, Some(first), "wraps at the count");
    key(&mut h, egui::Key::Escape);
    assert_eq!(h.state().selected, None);
    // A click on empty map clears too.
    let p = at(&h, 0.4, 0.5);
    click(&mut h, p);
    let p = at(&h, 0.525, 0.85);
    click(&mut h, p);
    assert_eq!(h.state().selected, None);
    no_errors(h.state());
}

#[test]
fn a_drag_pans_the_wheel_zooms_about_the_pointer_and_a_double_click_resets() {
    let rs = render_state();
    let mut h = harness(&rs, 1.0, app(world()));
    h.run_steps(3);
    let start = camera(&h);
    let c = centre(&h);
    drag(&mut h, c, egui::vec2(128.0, 0.0));
    let panned = camera(&h);
    // A quarter of the 512-pixel world: 90° of longitude, westward.
    assert!((panned.lon - (start.lon - 90.0)).abs() < 1.0, "{panned:?}");
    assert!(h.state().view_changed);
    // The wheel about a point keeps that point's place.
    let point = centre(&h) + egui::vec2(60.0, -30.0);
    h.hover_at(point);
    h.run_steps(2);
    let before = h.state().pointer.expect("pointer");
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 200.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    let zoomed = camera(&h);
    assert!(zoomed.zoom > start.zoom + 0.5, "{zoomed:?}");
    h.hover_at(point + egui::vec2(0.0, 1.0));
    h.hover_at(point);
    h.run_steps(2);
    let after = h.state().pointer.expect("pointer");
    assert!(
        (before[0] - after[0]).abs() < 0.5 && (before[1] - after[1]).abs() < 0.5,
        "{before:?} -> {after:?}"
    );
    // A double click returns to the default camera.
    let pos = centre(&h);
    h.hover_at(pos);
    h.step();
    for _ in 0..2 {
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.step();
    }
    h.run_steps(2);
    assert_eq!(camera(&h), start);
    // The host moves the camera.
    let id = h.state().id.expect("id");
    let there = MapCamera::new(30.0, 10.0, 2.0);
    assert!(context(&h).set_map_camera(id, there).expect("state"));
    h.run_steps(2);
    assert_eq!(camera(&h), there);
    no_errors(h.state());
}

#[test]
fn pending_tiles_are_lent_to_the_host_until_they_arrive() {
    let rs = render_state();
    let mut archive = world();
    let tile = TileId { z: 0, x: 0, y: 0 };
    archive.pending.insert(tile);
    let mut h = harness(&rs, 1.0, app(archive));
    h.run_steps(3);
    no_errors(h.state());
    let id = h.state().id.expect("id");
    let pending = context(&h)
        .map_pending(id, |ids| ids.to_vec())
        .expect("state")
        .expect("a map");
    assert_eq!(pending, vec![tile]);
    let image = h.render().expect("render");
    let square = at(&h, 0.4, 0.5);
    assert!(!red(image.get_pixel(square.x as u32, square.y as u32)));
    // The tile arrives: the next frames draw it.
    h.state_mut().archive.pending.clear();
    h.run_steps(3);
    let image = h.render().expect("render");
    assert!(red(image.get_pixel(square.x as u32, square.y as u32)));
    let pending = context(&h)
        .map_pending(id, |ids| ids.len())
        .expect("state")
        .expect("a map");
    assert_eq!(pending, 0);
}

#[test]
fn the_typesetting_and_the_annotations_move_while_editing() {
    let rs = render_state();
    let mut state = app(world());
    state.title = Some("A small world");
    state.note = true;
    state.edit = true;
    let mut h = harness(&rs, 1.0, state);
    h.run_steps(3);
    no_errors(h.state());
    let before = h.render().expect("render");
    if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
        before.save(format!("{dir}/map_edit.png")).expect("save");
    }
    let rect = h.state().plot.expect("plot rect");
    // The title sits above the map's area; a drag moves it.
    let title = egui::pos2(rect.center().x, rect.top() - 8.0);
    let start = camera(&h);
    drag(&mut h, title, egui::vec2(0.0, 30.0));
    assert_eq!(camera(&h), start, "a title drag pans nothing");
    h.hover_at(egui::pos2(2.0, 2.0));
    h.run_steps(2);
    let after = h.render().expect("render");
    if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
        after
            .save(format!("{dir}/map_title_dragged.png"))
            .expect("save");
    }
    let rows = |image: &image::RgbaImage, y0: u32, y1: u32| {
        (y0..y1)
            .flat_map(|y| (0..image.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| image.get_pixel(x, y) != before.get_pixel(x, y))
            .count()
    };
    assert!(
        rows(&after, 0, rect.top() as u32 + 60) > 50,
        "the title moved"
    );
    // The host's note is at its longitude and latitude; a click selects
    // it, a drag moves it.
    let note = at(&h, 0.5 - 20.0 / 360.0, 0.5);
    click(&mut h, note);
    assert_eq!(h.state().annotation.as_deref(), Some("place"));
    // Away from the area's edges, a press on the map still pans.
    let p = at(&h, 0.525, 0.85);
    drag(&mut h, p, egui::vec2(40.0, 0.0));
    assert_ne!(camera(&h), start);
    no_errors(h.state());
}

#[test]
fn errors_a_duplicate_id_and_forget() {
    let rs = render_state();
    let mut h = harness(&rs, 1.0, app(world()));
    h.run_steps(3);
    no_errors(h.state());
    // A style the renderer refuses is the widget's error.
    h.state_mut().bad_style = true;
    h.state_mut().revision = 1;
    h.run_steps(2);
    assert!(!h.state().errors.is_empty());
    h.state_mut().bad_style = false;
    h.state_mut().revision = 2;
    h.state_mut().errors.clear();
    h.run_steps(2);
    no_errors(h.state());
    // The same id twice in one frame.
    h.state_mut().twice = true;
    h.run_steps(2);
    assert!(
        h.state().errors.iter().any(|e| e.contains("id")),
        "{:?}",
        h.state().errors
    );
    h.state_mut().twice = false;
    h.state_mut().errors.clear();
    h.run_steps(2);
    // Forget releases the chart; shown again it starts afresh.
    let id = h.state().id.expect("id");
    let figgy = context(&h);
    figgy.forget(&h.ctx, id).expect("forget");
    assert_eq!(figgy.map_camera(id).expect("state"), None);
    h.run_steps(2);
    no_errors(h.state());
    assert!(figgy.map_camera(id).expect("state").is_some());
}

#[test]
fn the_map_draws_at_2x_and_in_a_small_widget() {
    let rs = render_state();
    let mut h = harness(&rs, 2.0, app(world()));
    h.run_steps(3);
    no_errors(h.state());
    let image = h.render().expect("render");
    let square = at(&h, 0.4, 0.5);
    assert!(red(
        image.get_pixel((square.x * 2.0) as u32, (square.y * 2.0) as u32)
    ));
    let rs = render_state();
    let installed = rs.clone();
    let mut small = Harness::builder()
        .with_size(egui::vec2(120.0, 90.0))
        .renderer(WgpuTestRenderer::from_render_state(rs.clone()))
        .build_ui_state(
            move |ui, state: &mut App| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("context");
                }
                show(ui, state);
            },
            app(world()),
        );
    small.run_steps(3);
    no_errors(small.state());
}

fn magenta(p: &image::Rgba<u8>) -> bool {
    p[0] > 200 && p[1] < 80 && p[2] > 200
}

/// Two cities: one over the first red square (tile x 0.4167), one over
/// empty map (tile x 0.8333), both on the equator.
fn cities() -> Option<(Vec<f64>, Vec<f64>)> {
    Some((vec![-30.0, 120.0], vec![0.0, 0.0]))
}

/// The magenta ink's centre near `around`, in image pixels.
fn ink_centre(image: &image::RgbaImage, around: egui::Pos2, scale: f32) -> Option<egui::Pos2> {
    let (cx, cy) = ((around.x * scale) as i64, (around.y * scale) as i64);
    let reach = (14.0 * scale) as i64;
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for y in (cy - reach).max(0)..(cy + reach).min(i64::from(image.height())) {
        for x in (cx - reach).max(0)..(cx + reach).min(i64::from(image.width())) {
            if magenta(image.get_pixel(x as u32, y as u32)) {
                sx += x as f32 + 0.5;
                sy += y as f32 + 0.5;
                n += 1.0;
            }
        }
    }
    (n > 0.0).then(|| egui::pos2(sx / n / scale, sy / n / scale))
}

#[test]
fn plot_items_draw_over_the_map_follow_its_view_and_export() {
    for ppp in [1.0, 2.0] {
        let rs = render_state();
        let mut state = app(world());
        state.points = cities();
        let mut h = harness(&rs, ppp, state);
        h.run_steps(3);
        no_errors(h.state());
        let image = h.render().expect("render");
        if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
            image
                .save(format!("{dir}/map_plot_{ppp}x.png"))
                .expect("save");
        }
        let first = at(&h, 1.0 / 2.4 + 0.0, 0.5);
        let second = at(&h, 120.0 / 360.0 + 0.5, 0.5);
        for city in [first, second] {
            let found = ink_centre(&image, city, ppp).expect("the city draws");
            assert!(found.distance(city) < 1.0, "{ppp}x: {found:?} vs {city:?}");
        }
        // A pan moves the points with the map.
        let from = at(&h, 0.2, 0.8);
        drag(&mut h, from, egui::vec2(100.0, 0.0));
        no_errors(h.state());
        let moved = h.render().expect("render");
        let there = first + egui::vec2(100.0, 0.0);
        let found = ink_centre(&moved, there, ppp).expect("the city moved");
        assert!(
            found.distance(there) < 1.0,
            "{ppp}x: {found:?} vs {there:?}"
        );
        assert!(ink_centre(&moved, first, ppp).is_none() || first.distance(there) < 28.0);
    }
    // The export holds the points over the map, at 1x and 2x.
    let rs = render_state();
    let mut state = app(world());
    state.points = cities();
    let mut h = harness(&rs, 1.0, state);
    h.run_steps(3);
    let id = h.state().id.expect("id");
    let png = |scale| {
        let bytes = MapPlot::export_png(&h.ctx, id, scale, &h.state().archive)
            .expect("a map")
            .expect("png");
        image::load_from_memory(&bytes).expect("png").to_rgba8()
    };
    let (one, two) = (png(ExportScale::X1), png(ExportScale::X2));
    if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
        one.save(format!("{dir}/map_plot_export.png"))
            .expect("save");
    }
    let ink = |i: &image::RgbaImage| i.pixels().filter(|p| magenta(p)).count();
    assert!(ink(&one) > 150, "{}", ink(&one));
    let ratio = ink(&two) as f64 / ink(&one) as f64;
    assert!((3.4..4.6).contains(&ratio), "{ratio}");
    assert!(one.pixels().filter(|p| red(p)).count() > 10_000);
}

#[test]
fn plot_items_are_picked_before_the_map_and_hold_one_selection() {
    let rs = render_state();
    let mut state = app(world());
    state.points = cities();
    let mut h = harness(&rs, 1.0, state);
    h.run_steps(3);
    let city = at(&h, 1.0 / 2.4, 0.5);
    let point = |index| DataIndex::Point {
        series_id: "item0".to_owned(),
        index,
    };
    let square = DataIndex::MapFeature {
        layer: 0,
        feature: 0,
    };
    // The hover finds the city over the square, the square beside it.
    h.hover_at(city);
    h.run_steps(4);
    assert_eq!(h.state().hovered, Some(point(0)));
    h.hover_at(at(&h, 0.35, 0.62));
    h.run_steps(4);
    assert_eq!(h.state().hovered, Some(square.clone()));
    // A click selects the city; the arrow keys step through the cities.
    click(&mut h, city);
    assert_eq!(h.state().selected, Some(point(0)));
    key(&mut h, egui::Key::ArrowRight);
    assert_eq!(h.state().selected, Some(point(1)));
    // A click on the map selects the feature and ends the city's.
    let beside = at(&h, 0.35, 0.62);
    click(&mut h, beside);
    assert_eq!(h.state().selected, Some(square));
    // A drag that starts on a city pans the map and selects nothing.
    let empty = at(&h, 0.95, 0.95);
    click(&mut h, empty);
    assert_eq!(h.state().selected, None);
    let before = camera(&h);
    drag(&mut h, city, egui::vec2(-80.0, 0.0));
    assert!(camera(&h).lon > before.lon + 10.0, "{:?}", camera(&h));
    assert_eq!(h.state().selected, None);
    no_errors(h.state());
}

#[test]
fn the_plot_legend_moves_while_editing_and_the_items_go_with_the_frame() {
    let rs = render_state();
    let mut state = app(world());
    state.points = cities();
    state.legend = true;
    state.edit = true;
    let mut h = harness(&rs, 1.0, state);
    h.run_steps(3);
    no_errors(h.state());
    let image = h.render().expect("render");
    // The legend's swatch is the only magenta near the top right corner.
    let rect = h.state().plot.expect("plot rect");
    let swatch = |image: &image::RgbaImage| {
        let mut found = None;
        for y in rect.top() as u32..(rect.top() + 80.0) as u32 {
            for x in (rect.right() - 200.0) as u32..rect.right() as u32 {
                if magenta(image.get_pixel(x, y)) {
                    found.get_or_insert(egui::pos2(x as f32, y as f32));
                }
            }
        }
        found
    };
    let before = swatch(&image).expect("the legend draws its swatch");
    let camera_before = camera(&h);
    drag(
        &mut h,
        before + egui::vec2(20.0, 0.0),
        egui::vec2(-60.0, 40.0),
    );
    no_errors(h.state());
    assert_eq!(camera(&h), camera_before, "the legend's drag is not a pan");
    let after = h.render().expect("render");
    if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
        image
            .save(format!("{dir}/map_plot_legend.png"))
            .expect("save");
        after
            .save(format!("{dir}/map_plot_legend_moved.png"))
            .expect("save");
    }
    let moved = swatch(&after);
    assert_ne!(moved, Some(before), "the legend moved");
    // A frame without the items removes them; the map stays.
    h.state_mut().points = None;
    h.run_steps(3);
    no_errors(h.state());
    let image = h.render().expect("render");
    assert_eq!(image.pixels().filter(|p| magenta(p)).count(), 0);
    assert!(image.pixels().filter(|p| red(p)).count() > 10_000);
}

#[test]
fn refused_plot_items_are_not_drawn_and_return_once_fixed() {
    let rs = render_state();
    let mut state = app(world());
    state.points = cities();
    state.bad_plot = true;
    let mut h = harness(&rs, 1.0, state);
    h.run_steps(3);
    assert!(!h.state().errors.is_empty(), "the refusal is reported");
    let image = h.render().expect("render");
    assert_eq!(image.pixels().filter(|p| magenta(p)).count(), 0);
    assert!(
        image.pixels().filter(|p| red(p)).count() > 10_000,
        "the map draws"
    );
    h.state_mut().bad_plot = false;
    h.state_mut().errors.clear();
    h.run_steps(3);
    no_errors(h.state());
    let image = h.render().expect("render");
    let city = at(&h, 1.0 / 2.4, 0.5);
    assert!(
        ink_centre(&image, city, 1.0).is_some(),
        "the items draw again"
    );
}
