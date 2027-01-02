//! Subplots through the registry: per-panel raster caches, linked axes moved
//! in one registry call, the document union in display, pick and export,
//! the annotation route, warnings and streaming rejection. The pixel oracle
//! is always a fresh renderer given the final state.
use super::*;
use crate::layout::{ChartArea, Rect};
use crate::test_gpu::BlockOn as _;
use crate::text::RichText;
use crate::{CellRef, HitMap, LayerRef, OverlayLayer, Subplot, SubplotAxis, WarningAxis};

const UPPER: Rect = Rect {
    x: 0,
    y: 0,
    width: 320,
    height: 120,
};

fn column(data: Vec<f32>) -> Vec<f32> {
    data
}

fn renderer() -> Renderer {
    let (device, queue) = data_render::shared_device().unwrap();
    let mut r = Renderer::try_new_with_sample_count(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4096,
        1,
    )
    .unwrap();
    for (id, values) in [
        ("x", column(vec![0.1, 0.3, 0.5, 0.7, 0.9])),
        ("a", column(vec![0.2, 0.6, 0.3, 0.8, 0.4])),
        ("b", column(vec![10.0, 30.0, 20.0, 50.0, 40.0])),
        ("c", column(vec![-1.0, 0.0, 1.0, 0.5, -0.5])),
    ] {
        r.add_column(id, &values).unwrap();
    }
    r
}

/// A compact chart: small bands so a 120 px high area keeps a data area.
fn chart(area: Rect, y: (f64, f64)) -> Config {
    let mut c = crate::default::default_config();
    c.chart_area = ChartArea(area);
    c.chart_title.visible = true;
    c.chart_title.text = RichText::plain("Chart", Color::BLACK, 10.0, "");
    c.chart_title.top_margin = 14.0;
    for a in [&mut c.bottom_x, &mut c.left_y, &mut c.top_x, &mut c.right_y] {
        a.min = 0.0;
        a.max = 1.0;
        a.major_spacing = 0.25;
        a.minor_count = 1;
        a.out_margin = 18.0;
        a.label_style.font_size = 9.0;
        a.title_option.visible = false;
    }
    c.left_y.min = y.0;
    c.left_y.max = y.1;
    c.left_y.major_spacing = (y.1 - y.0) / 4.0;
    c
}

/// The parent (`s0`) in the upper half; subplot 0 in the lower left draws
/// `s1` on its own axes and `s2` on an overlay; subplot 1 in the lower right
/// draws nothing of its own but links X to the parent and Y to subplot 0.
fn document() -> Config {
    let mut c = chart(UPPER, (0.0, 1.0));
    let mut first = chart(
        Rect {
            x: 0,
            y: 120,
            width: 160,
            height: 120,
        },
        (0.0, 60.0),
    );
    first.bottom_x.min = -0.5;
    let mut overlay = OverlayLayer::default();
    overlay.y_axis.min = -1.5;
    overlay.y_axis.max = 1.5;
    overlay.y_axis.major_spacing = 0.75;
    overlay.y_axis.out_margin = 18.0;
    overlay.y_axis.label_style.font_size = 9.0;
    overlay.y_axis.title_option.visible = false;
    overlay.series = vec!["s2".into()];
    first.overlays.push(overlay);
    let second = chart(
        Rect {
            x: 160,
            y: 120,
            width: 160,
            height: 120,
        },
        (0.0, 1.0),
    );
    c.subplots = vec![
        Subplot::new(first, &["s1"]).with_text_scale(Default::default()),
        Subplot::new(second, &[])
            .with_series(Vec::new())
            .with_link_x(CellRef::Parent)
            .with_link_y(CellRef::Subplot(0))
            .with_text_scale(Default::default()),
    ];
    c.sync_subplot_links(None);
    c
}

fn series() -> Vec<SeriesConfig> {
    vec![
        declaration("s0", "x", "a"),
        declaration("s1", "x", "b"),
        declaration("s2", "x", "c"),
    ]
}

fn frame_with_view(r: &mut Renderer, id: ChartId, view: &mut ChartView) -> Vec<u8> {
    let prepared = r
        .prepare_registered(&mut [RegisteredChartDrawItem { chart_id: id, view }])
        .unwrap();
    paint_frame_pixels(r, &prepared, 1)
}

fn fresh_frame(config: &Config) -> Vec<u8> {
    fresh_frame_with(config, series())
}

fn fresh_frame_with(config: &Config, series: Vec<SeriesConfig>) -> Vec<u8> {
    let mut r = renderer();
    let id = r.register_chart(config.clone(), series).unwrap();
    let mut view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            config.chart_area.0,
            crate::ViewOptions::new(),
        )
        .unwrap();
    frame_with_view(&mut r, id, &mut view)
}

/// Refresh every panel of `id`, selecting the element `selected` names on
/// the layer it names (`None` clears the selection). The selection is
/// resolved on that layer's hit map, so the layer is set on the chart handed
/// to the refresh; the raster ignores the active layer. Returns the box the
/// renderer drew.
fn refresh(
    r: &mut Renderer,
    id: ChartId,
    view: &mut ChartView,
    selected: Option<(LayerRef, &str)>,
) -> Option<crate::layout::RectF> {
    let mut config = r.chart_config(id).unwrap().clone();
    let panel = config.chart_area.0;
    let element = selected.map(|(layer, element)| {
        config.set_active_layer(layer);
        element
    });
    let chart = Chart::new(config);
    let drawn = element.map(|element| {
        r.selection_box(&chart, element)
            .unwrap_or_else(|| panic!("{element} has no selection box"))
            .rect()
    });
    r.refresh_axis(
        view,
        &chart,
        panel,
        crate::AxisRefresh::new().with_selected(element),
    )
    .unwrap();
    drawn
}

/// The `(x, y)` pixels at which `a` and `b` (320 wide) differ.
fn differing(a: &[u8], b: &[u8]) -> Vec<(usize, usize)> {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .enumerate()
        .filter(|(_, (p, q))| p != q)
        .map(|(i, _)| (i % 320, i / 320))
        .collect()
}

// Each subplot draws as a chart of its own, in its own area, with its own
// panels and raster caches: an edit of one chart re-rasters that chart's
// panels only, a linked range edit re-rasters exactly the charts of its link
// group, and every cached frame is byte-identical to a fresh render. A
// selection box re-rasters only the topmost panel of the chart it sits in.
#[test]
fn a_subplot_edit_refreshes_only_its_panels_and_matches_a_fresh_render() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut failures = Vec::new();
    let mut check = |ok: bool, msg: String| {
        if !ok {
            failures.push(msg);
        }
    };
    let config = document();
    let mut r = renderer();
    let id = r.register_chart(config.clone(), series()).unwrap();
    let mut view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            UPPER,
            crate::ViewOptions::new(),
        )
        .unwrap();
    check(
        view.layer_raster_generations() == vec![1, 1, 1, 1],
        format!("initial generations {:?}", view.layer_raster_generations()),
    );
    let first = frame_with_view(&mut r, id, &mut view);
    check(
        first == fresh_frame(&config),
        "first frame differs from a fresh render".into(),
    );
    // Subplot 0's data is drawn in its own area only.
    let pixels = differing(
        &first,
        &fresh_frame_with(&config, vec![declaration("s0", "x", "a")]),
    );
    check(
        !pixels.is_empty() && pixels.iter().all(|&(x, y)| x < 160 && y >= 120),
        "subplot 0 data outside its area".into(),
    );

    let cases: [(&str, fn(&mut Config), [u64; 4]); 6] = [
        (
            "subplot 0 overlay axis colour",
            |c| c.subplots[0].config.overlays[0].y_axis.line_color = Color::new(0.9, 0.1, 0.1, 1.0),
            [1, 1, 2, 1],
        ),
        (
            "subplot 0 title",
            |c| {
                c.subplots[0].config.chart_title.text =
                    RichText::plain("Left", Color::BLACK, 10.0, "")
            },
            [1, 2, 2, 1],
        ),
        (
            "parent title",
            |c| c.chart_title.text = RichText::plain("Top", Color::BLACK, 10.0, ""),
            [2, 2, 2, 1],
        ),
        // Subplot 1 links its X to the parent: both move, nothing else.
        (
            "parent X range",
            |c| {
                c.bottom_x.min = 0.2;
                c.bottom_x.max = 0.8;
            },
            [3, 2, 2, 2],
        ),
        // Written on the member, carried to the root (subplot 0's Y) in the
        // same registry call.
        (
            "linked Y range from the member",
            |c| c.subplots[1].config.left_y.max = 90.0,
            [3, 3, 2, 3],
        ),
        (
            "subplot 0 area width",
            |c| c.subplots[0].config.chart_area.0.width = 150,
            [3, 4, 3, 3],
        ),
    ];
    let mut previous = first;
    for (name, apply, expected) in cases {
        let mut next = r.chart_config(id).unwrap().clone();
        apply(&mut next);
        let before = r.chart_render_stamp(id).unwrap();
        r.set_chart_config(id, next).unwrap();
        let after = r.chart_render_stamp(id).unwrap();
        check(
            after.needs_raster_since(Some(&before)),
            format!("{name}: an edit must refresh the raster"),
        );
        refresh(&mut r, id, &mut view, None);
        check(
            view.layer_raster_generations() == expected,
            format!(
                "{name}: generations {:?}, expected {expected:?}",
                view.layer_raster_generations()
            ),
        );
        let stored = r.chart_config(id).unwrap().clone();
        let actual = frame_with_view(&mut r, id, &mut view);
        check(
            actual == fresh_frame(&stored),
            format!("{name}: cached view + refreshed panels differ from a fresh render"),
        );
        check(
            actual != previous,
            format!("{name}: the edit changed no pixel"),
        );
        previous = actual;
    }
    let stored = r.chart_config(id).unwrap().clone();
    check(
        stored.subplots[0].config.left_y.max == 90.0
            && stored.subplots[1].config.left_y.max == 90.0,
        "the member edit did not move the link group".into(),
    );

    // Subplot 1's data area sits in the lower right panel.
    let drawn = refresh(
        &mut r,
        id,
        &mut view,
        Some((LayerRef::Subplot(1), "subplot_1:data_area")),
    )
    .expect("a selection was drawn");
    check(
        drawn.x >= 160.0 && drawn.y >= 120.0,
        format!("subplot 1's data area box {drawn:?} is not in its panel"),
    );
    check(
        view.layer_raster_generations() == vec![3, 4, 3, 4],
        format!("subplot 1 selection: {:?}", view.layer_raster_generations()),
    );
    let boxed = frame_with_view(&mut r, id, &mut view);
    check(
        differing(&boxed, &previous)
            .iter()
            .all(|&(x, y)| x >= 160 && y >= 120),
        "the selection box was drawn outside subplot 1".into(),
    );
    // The parent's data area sits in the upper panel.
    let drawn = refresh(&mut r, id, &mut view, Some((LayerRef::Base, "data_area")))
        .expect("a selection was drawn");
    check(
        drawn.y + drawn.height <= 120.0,
        format!("the parent's data area box {drawn:?} is not in its panel"),
    );
    check(
        view.layer_raster_generations() == vec![4, 4, 3, 5],
        format!("parent selection: {:?}", view.layer_raster_generations()),
    );
    refresh(&mut r, id, &mut view, None);
    check(
        frame_with_view(&mut r, id, &mut view) == previous,
        "clearing the selection did not restore the frame".into(),
    );
    drop(_fonts);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// One `set_chart_view_state` call moves a link group with everything else:
// the view state reads a linked axis as its target's range and writing it
// moves the root. A view state with the wrong subplot shape is rejected.
#[test]
fn a_linked_view_state_edit_moves_the_group_in_one_call() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut r = renderer();
    let id = r.register_chart(document(), series()).unwrap();
    let mut view = r
        .create_chart_view(&Chart::new(document()), UPPER, crate::ViewOptions::new())
        .unwrap();
    let mut state = r.chart_view_state(id).unwrap();
    assert_eq!(state.subplots.len(), 2);
    assert_eq!(state.subplots[1].bottom_x, state.bottom_x);
    assert_eq!(state.subplots[1].left_y, state.subplots[0].left_y);
    assert_eq!(state.subplots[0].overlay_y.len(), 1);
    state.subplots[1].bottom_x.min = 0.3;
    state.subplots[0].left_y.max = 80.0;
    r.set_chart_view_state(id, state.clone()).unwrap();
    let edited = r.chart_config(id).unwrap().clone();
    refresh(&mut r, id, &mut view, None);
    let after = frame_with_view(&mut r, id, &mut view);
    let fresh = fresh_frame(&edited);

    let mut short = r.chart_view_state(id).unwrap();
    short.subplots.pop();
    let rejected = r.set_chart_view_state(id, short);
    drop(fonts);

    assert_eq!(
        edited.bottom_x.min, 0.3,
        "the member's X edit moved the parent"
    );
    assert_eq!(edited.subplots[1].config.bottom_x.min, 0.3);
    assert_eq!(edited.subplots[1].config.left_y.max, 80.0);
    assert_eq!(
        after, fresh,
        "the linked edit lands on every chart in one frame"
    );
    assert!(matches!(
        rejected,
        Err(FiggyError::InvalidConfig {
            field: "subplots",
            ..
        })
    ));
}

// An annotation placed in the parent's area draws there only, and its
// items answer the pointer route there only while `Annotations` is active;
// with a subplot active the route reaches the subplot's own elements.
#[test]
fn annotations_stay_in_the_parent_of_a_subplot_document() {
    use crate::annotation::{Anchor, Annotation, AnnotationKind};
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = document();
    let plain = fresh_frame(&config);
    config.annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio { x: 0.4, y: 0.3 },
        text: RichText::plain("note", Color::BLACK, 10.0, ""),
        box_style: Some(Default::default()),
        align: Default::default(),
        angle_degrees: None,
    })];
    let annotated = fresh_frame(&config);
    let pixels = differing(&plain, &annotated);
    assert!(!pixels.is_empty(), "the annotation drew nothing");
    assert!(
        pixels.iter().all(|&(_, y)| y < 120),
        "annotation drawn outside the parent's area"
    );

    let r = renderer();
    let view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            UPPER,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    let note = map.bounds(map.find(0).unwrap()).unwrap();
    let note = [note.x + note.width / 2.0, note.y + note.height / 2.0];
    let lower = config.subplot_config(0).unwrap().data_area().unwrap().0;
    let inside = [
        lower.x as f32 + lower.width as f32 / 2.0,
        lower.y as f32 + lower.height as f32 / 2.0,
    ];
    let name = |hits: &HitMap, hit: Option<crate::LayerHit>| match hit {
        Some(crate::LayerHit::Annotation { index, .. }) => format!("annotation_{index}"),
        Some(crate::LayerHit::Element(id)) => hits.get(id).unwrap().element_id(),
        Some(crate::LayerHit::SizeLegend(part)) => part.element_id().into(),
        None => "none".into(),
    };
    config.set_active_layer(LayerRef::Annotations);
    let hits = HitMap::for_active_layer(&config);
    let route = |p| name(&hits, view.hit_test_active_layer(&config, &[], &hits, p));
    assert_eq!(route(note), "annotation_0");
    assert_eq!(route(inside), "none");
    config.set_active_layer(LayerRef::Subplot(0));
    let hits = HitMap::for_active_layer(&config);
    let route = |p| name(&hits, view.hit_test_active_layer(&config, &[], &hits, p));
    assert_ne!(route(note), "annotation_0");
    assert_eq!(route(inside), "subplot_0:data_area");
}

// #414: the annotation layer is the document's top layer. An item over a
// subplot (here an inset in the parent's plot, the subplot an item placed in
// the parent's area can reach) draws over it on the display and in the
// export at 1x and 2x, the pointer reaches it there while `Annotations` is
// active, and selecting (`refresh_annotations`) and dragging it work there.
#[test]
fn an_annotation_over_a_subplot_draws_and_selects_over_it() {
    use crate::annotation::{Anchor, Annotation, AnnotationKind};
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = document();
    let plot = config.data_area().unwrap().0;
    // Subplot 2: an opaque inset over the right half of the parent's plot.
    let mut inset = chart(
        Rect {
            x: plot.x + plot.width / 2,
            y: plot.y + 2,
            width: plot.width / 2 - 2,
            height: plot.height - 4,
        },
        (0.0, 1.0),
    );
    inset.chart_title.visible = false;
    for a in [
        &mut inset.bottom_x,
        &mut inset.left_y,
        &mut inset.top_x,
        &mut inset.right_y,
    ] {
        a.out_margin = 4.0;
        a.label_style.label_visible = false;
    }
    inset.plot_background = Some(Color::WHITE);
    let inset_area = inset.chart_area.0;
    config.subplots.push(
        Subplot::new(inset, &[])
            .with_series(Vec::new())
            .with_text_scale(Default::default()),
    );
    let plain = fresh_frame(&config);
    let mut r = renderer();
    let chart = Chart::new(config.clone());
    let export = |r: &mut Renderer, chart: &Chart, scale: f32| {
        r.export_rgba(
            crate::ExportSource::chart(chart, &series()),
            crate::ExportOptions::document(scale),
        )
        .block_on()
        .unwrap()
    };
    let plain_exports = [export(&mut r, &chart, 1.0), export(&mut r, &chart, 2.0)];
    // A boxed note at the inset's centre.
    let ratio = |v: u32, from: u32, length: u32| (v as f32 - from as f32) / length as f32;
    config.annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio {
            x: ratio(inset_area.x + inset_area.width / 2, plot.x, plot.width),
            y: ratio(inset_area.y + inset_area.height / 2, plot.y, plot.height),
        },
        text: RichText::plain("note", Color::BLACK, 10.0, ""),
        box_style: Some(Default::default()),
        align: Default::default(),
        angle_degrees: None,
    })];
    let view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            UPPER,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    let note = map.bounds(map.find(0).unwrap()).unwrap();
    let within = |x: f32, y: f32, area: Rect| {
        x >= area.x as f32
            && y >= area.y as f32
            && x < (area.x + area.width) as f32
            && y < (area.y + area.height) as f32
    };
    assert!(
        within(note.x, note.y, inset_area)
            && within(
                note.x + note.width - 1.0,
                note.y + note.height - 1.0,
                inset_area
            ),
        "the note {note:?} is not over the inset {inset_area:?}"
    );
    let centre = [note.x + note.width / 2.0, note.y + note.height / 2.0];
    // Display: the note's pixels change the inset's area only.
    let annotated = fresh_frame(&config);
    let pixels = differing(&plain, &annotated);
    assert!(!pixels.is_empty(), "the annotation drew nothing");
    assert!(
        pixels
            .iter()
            .all(|&(x, y)| within(x as f32, y as f32, inset_area)),
        "the note drew outside the inset"
    );
    assert!(
        pixels.iter().any(|&(x, y)| {
            let (x, y) = (x as f32, y as f32);
            x >= note.x && x < note.x + note.width && y >= note.y && y < note.y + note.height
        }),
        "the note is covered by the inset"
    );
    // Export at 1x and 2x: the same, in the export's pixels.
    let chart = Chart::new(config.clone());
    for (k, scale) in [1.0f32, 2.0].into_iter().enumerate() {
        let image = export(&mut r, &chart, scale);
        let plain = &plain_exports[k];
        assert_eq!((image.width, image.height), (plain.width, plain.height));
        let at = |x: f32, y: f32| {
            let (x, y) = ((x * scale) as u32, (y * scale) as u32);
            let i = ((y * image.width + x) * 4) as usize;
            (image.rgba[i..i + 4].to_vec(), plain.rgba[i..i + 4].to_vec())
        };
        let changed = (0..(note.height as u32))
            .flat_map(|dy| (0..(note.width as u32)).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| {
                let (a, b) = at(note.x + dx as f32, note.y + dy as f32);
                a != b
            })
            .count();
        assert!(changed > 0, "{scale}x: the note is covered by the inset");
    }
    // The pointer reaches the note over the inset on the annotation layer;
    // on the inset's layer it reaches the inset.
    let name = |hits: &HitMap, hit: Option<crate::LayerHit>| match hit {
        Some(crate::LayerHit::Annotation { index, .. }) => format!("annotation_{index}"),
        Some(crate::LayerHit::Element(id)) => hits.get(id).unwrap().element_id(),
        Some(crate::LayerHit::SizeLegend(part)) => part.element_id().into(),
        None => "none".into(),
    };
    config.set_active_layer(LayerRef::Annotations);
    let hits = HitMap::for_active_layer(&config);
    assert_eq!(
        name(
            &hits,
            view.hit_test_active_layer(&config, &[], &hits, centre)
        ),
        "annotation_0"
    );
    config.set_active_layer(LayerRef::Subplot(2));
    let hits = HitMap::for_active_layer(&config);
    assert_ne!(
        name(
            &hits,
            view.hit_test_active_layer(&config, &[], &hits, centre)
        ),
        "annotation_0"
    );
    // Selecting it redraws the overlay with its box, over the inset.
    config.set_active_layer(LayerRef::Annotations);
    let id = r.register_chart(config.clone(), series()).unwrap();
    let mut view = view;
    let unselected = frame_with_view(&mut r, id, &mut view);
    let before = view.layer_stamps().annotations;
    r.refresh_annotations(
        &mut view,
        &Chart::new(config.clone()),
        UPPER,
        crate::AnnotationRefresh::new().with_selected(Some(0)),
    )
    .unwrap();
    assert_eq!(view.layer_stamps().annotations, before + 1);
    assert_eq!(view.annotation_selected(), Some(0));
    let selected = frame_with_view(&mut r, id, &mut view);
    let boxed = differing(&unselected, &selected);
    assert!(
        boxed
            .iter()
            .any(|&(x, y)| within(x as f32, y as f32, inset_area)),
        "the selection box is not drawn over the inset"
    );
    // Dragging it over the inset moves it there, where the pointer finds it.
    let map = view.annotation_map();
    let hit = map.find(0).unwrap();
    map.drag_by(&mut config.annotations, hit, -12.0, 4.0)
        .expect("a draggable note");
    r.refresh_annotations(
        &mut view,
        &Chart::new(config.clone()),
        UPPER,
        crate::AnnotationRefresh::new().with_selected(Some(0)),
    )
    .unwrap();
    let moved = view
        .annotation_map()
        .bounds(view.annotation_map().find(0).unwrap())
        .unwrap();
    assert!((moved.x - (note.x - 12.0)).abs() < 0.5, "{moved:?}");
    assert!((moved.y - (note.y + 4.0)).abs() < 0.5, "{moved:?}");
    let hits = HitMap::for_active_layer(&config);
    let moved_centre = [moved.x + moved.width / 2.0, moved.y + moved.height / 2.0];
    assert_eq!(
        name(
            &hits,
            view.hit_test_active_layer(&config, &[], &hits, moved_centre)
        ),
        "annotation_0"
    );
}

// #418: text boxes and arrows may sit anywhere in the document area, so
// over a sibling subplot beside the parent's chart area. A note over the
// lower-right subplot draws there on the display, in the export at 1x and
// 2x and in SVG; the pointer reaches it there on the annotation layer (the
// subplot's layer reaches the subplot); selecting it boxes it there; it
// drags across panels and resizes (an arrow's endpoint) over the subplot,
// and a drag beyond the document area is refused. Anchors keep resolving
// against the parent's plot, and the document round-trips through JSON.
#[test]
fn an_annotation_over_a_sibling_subplot_places_draws_and_drags_there() {
    use crate::annotation::{Anchor, Annotation, AnnotationKind};
    use crate::layout::NudgeResult;
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = document();
    let plot = config.data_area().unwrap().0;
    let parent = config.chart_area.0;
    let lower_left = config.subplots[0].config.chart_area.0;
    let lower_right = config.subplots[1].config.chart_area.0;
    let document_area = config.document_area();
    assert!(
        lower_right.y >= parent.y + parent.height,
        "a sibling beside the parent"
    );
    let plain = fresh_frame(&config);
    let mut r = renderer();
    let export = |r: &mut Renderer, chart: &Chart, scale: f32| {
        r.export_rgba(
            crate::ExportSource::chart(chart, &series()),
            crate::ExportOptions::document(scale),
        )
        .block_on()
        .unwrap()
    };
    let svg = |r: &mut Renderer, chart: &Chart| {
        r.export_svg_blocking(
            crate::ExportSource::chart(chart, &series()),
            crate::ExportOptions::document(1.0),
        )
        .unwrap()
    };
    let plain_chart = Chart::new(config.clone());
    let plain_exports = [
        export(&mut r, &plain_chart, 1.0),
        export(&mut r, &plain_chart, 2.0),
    ];
    let plain_svg = svg(&mut r, &plain_chart);
    // A boxed note at the lower-right subplot's centre, by a ratio anchor
    // of the parent's plot (below its bottom edge: `y > 1`), and an arrow
    // from the parent's plot into that subplot.
    let ratio = |v: u32, from: u32, length: u32| (v as f32 - from as f32) / length as f32;
    let centre_anchor = Anchor::Ratio {
        x: ratio(lower_right.x + lower_right.width / 2, plot.x, plot.width),
        y: ratio(lower_right.y + lower_right.height / 2, plot.y, plot.height),
    };
    let Anchor::Ratio { y: below, .. } = centre_anchor else {
        unreachable!()
    };
    assert!(below > 1.0, "the anchor lies below the parent's plot");
    config.annotations.items = vec![
        Annotation::new(AnnotationKind::Text {
            anchor: centre_anchor,
            text: RichText::plain("note", Color::BLACK, 10.0, ""),
            box_style: Some(Default::default()),
            align: model::annotation::NoteAlign::Center,
            angle_degrees: None,
        }),
        Annotation::new(AnnotationKind::Arrow {
            from: Anchor::Ratio { x: 0.9, y: 0.5 },
            to: Anchor::Ratio {
                x: ratio(
                    lower_right.x + lower_right.width * 3 / 4,
                    plot.x,
                    plot.width,
                ),
                y: ratio(lower_right.y + lower_right.height / 4, plot.y, plot.height),
            },
            style: Default::default(),
            text: None,
        }),
    ];
    let view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            UPPER,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    assert!(map.warnings().is_empty(), "{:?}", map.warnings());
    let note = map
        .bounds(map.find(0).expect("the note over the sibling is drawn"))
        .unwrap();
    assert!(map.find(1).is_some(), "the arrow into the sibling is drawn");
    let within = |x: f32, y: f32, area: Rect| {
        x >= area.x as f32
            && y >= area.y as f32
            && x < (area.x + area.width) as f32
            && y < (area.y + area.height) as f32
    };
    let inside_note = |x: f32, y: f32| {
        x >= note.x && x < note.x + note.width && y >= note.y && y < note.y + note.height
    };
    assert!(
        within(note.x, note.y, lower_right)
            && within(
                note.x + note.width - 1.0,
                note.y + note.height - 1.0,
                lower_right
            ),
        "the note {note:?} is not over the sibling {lower_right:?}"
    );
    let centre = [note.x + note.width / 2.0, note.y + note.height / 2.0];
    // Display: the note draws over the sibling, above its decoration.
    let annotated = fresh_frame(&config);
    let pixels = differing(&plain, &annotated);
    assert!(
        pixels.iter().any(|&(x, y)| inside_note(x as f32, y as f32)),
        "the note is not drawn over the sibling"
    );
    assert!(
        pixels
            .iter()
            .all(|&(x, y)| within(x as f32, y as f32, document_area)),
        "the layer drew outside the document"
    );
    // Export at 1x and 2x: the same, in the export's pixels.
    let chart = Chart::new(config.clone());
    for (k, scale) in [1.0f32, 2.0].into_iter().enumerate() {
        let image = export(&mut r, &chart, scale);
        let plain = &plain_exports[k];
        assert_eq!((image.width, image.height), (plain.width, plain.height));
        let at = |x: f32, y: f32| {
            let (x, y) = ((x * scale) as u32, (y * scale) as u32);
            let i = ((y * image.width + x) * 4) as usize;
            (image.rgba[i..i + 4].to_vec(), plain.rgba[i..i + 4].to_vec())
        };
        let changed = (0..(note.height as u32))
            .flat_map(|dy| (0..(note.width as u32)).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| {
                let (a, b) = at(note.x + dx as f32, note.y + dy as f32);
                a != b
            })
            .count();
        assert!(
            changed > 0,
            "{scale}x: the note is not exported over the sibling"
        );
    }
    // SVG: the overlay pass writes the note's box over the sibling.
    let annotated_svg = svg(&mut r, &chart);
    assert_ne!(annotated_svg, plain_svg, "the SVG lost the annotations");
    let mut parts = Vec::new();
    crate::vector_export::emit_pass(
        &config,
        &[],
        &[],
        &crate::vector_export::Pass::Overlay,
        &mut crate::sink::Parts(&mut |part| {
            if let crate::sink::DrawnPart::Rect(rect) = part {
                parts.push(rect);
            }
        }),
        1.0,
    );
    assert!(
        parts.iter().any(|rect| (rect.x - note.x).abs() < 0.5
            && (rect.y - note.y).abs() < 0.5
            && (rect.width - note.width).abs() < 0.5),
        "the vector overlay has no note box at {note:?}: {parts:?}"
    );
    // The pointer reaches the note over the sibling on the annotation
    // layer; on the sibling's layer it reaches the sibling, not the note.
    let name = |hits: &HitMap, hit: Option<crate::LayerHit>| match hit {
        Some(crate::LayerHit::Annotation { index, .. }) => format!("annotation_{index}"),
        Some(crate::LayerHit::Element(id)) => hits.get(id).unwrap().element_id(),
        Some(crate::LayerHit::SizeLegend(part)) => part.element_id().into(),
        None => "none".into(),
    };
    config.set_active_layer(LayerRef::Annotations);
    let hits = HitMap::for_active_layer(&config);
    assert_eq!(
        name(
            &hits,
            view.hit_test_active_layer(&config, &[], &hits, centre)
        ),
        "annotation_0"
    );
    config.set_active_layer(LayerRef::Subplot(1));
    let hits = HitMap::for_active_layer(&config);
    let on_sibling = name(
        &hits,
        view.hit_test_active_layer(&config, &[], &hits, centre),
    );
    assert!(on_sibling.starts_with("subplot_1:"), "{on_sibling}");
    // Selecting it boxes it over the sibling (`refresh_annotations`).
    config.set_active_layer(LayerRef::Annotations);
    let id = r.register_chart(config.clone(), series()).unwrap();
    let mut view = view;
    let unselected = frame_with_view(&mut r, id, &mut view);
    let before = view.layer_stamps().annotations;
    r.refresh_annotations(
        &mut view,
        &Chart::new(config.clone()),
        UPPER,
        crate::AnnotationRefresh::new().with_selected(Some(0)),
    )
    .unwrap();
    assert_eq!(view.layer_stamps().annotations, before + 1);
    assert_eq!(view.annotation_selected(), Some(0));
    let selected = frame_with_view(&mut r, id, &mut view);
    assert!(
        differing(&unselected, &selected)
            .iter()
            .any(|&(x, y)| within(x as f32, y as f32, lower_right)),
        "the selection box is not drawn over the sibling"
    );
    // Dragging it across panels: from the lower-right subplot over the
    // lower-left one, then up into the parent's area.
    let refreshed = |r: &mut Renderer, view: &mut ChartView, config: &Config| {
        r.refresh_annotations(
            view,
            &Chart::new(config.clone()),
            UPPER,
            crate::AnnotationRefresh::new().with_selected(Some(0)),
        )
        .unwrap();
        let map = view.annotation_map();
        map.bounds(map.find(0).unwrap()).unwrap()
    };
    let map = view.annotation_map();
    assert_eq!(
        map.drag_by(&mut config.annotations, map.find(0).unwrap(), -160.0, 0.0),
        Some(NudgeResult::Moved)
    );
    let moved = refreshed(&mut r, &mut view, &config);
    assert!((moved.x - (note.x - 160.0)).abs() < 0.5, "{moved:?}");
    assert!(within(moved.x, moved.y, lower_left), "{moved:?}");
    let map = view.annotation_map();
    assert_eq!(
        map.drag_by(&mut config.annotations, map.find(0).unwrap(), 0.0, -120.0),
        Some(NudgeResult::Moved)
    );
    let moved = refreshed(&mut r, &mut view, &config);
    assert!((moved.y - (note.y - 120.0)).abs() < 0.5, "{moved:?}");
    assert!(within(moved.x, moved.y, parent), "{moved:?}");
    let hits = HitMap::for_active_layer(&config);
    let moved_centre = [moved.x + moved.width / 2.0, moved.y + moved.height / 2.0];
    assert_eq!(
        name(
            &hits,
            view.hit_test_active_layer(&config, &[], &hits, moved_centre)
        ),
        "annotation_0"
    );
    // Back over the sibling; then past the document's bottom edge, which
    // is refused and leaves the item unchanged.
    let map = view.annotation_map();
    assert_eq!(
        map.drag_by(&mut config.annotations, map.find(0).unwrap(), 160.0, 120.0),
        Some(NudgeResult::Moved)
    );
    let back = refreshed(&mut r, &mut view, &config);
    assert!((back.x - note.x).abs() < 0.5 && (back.y - note.y).abs() < 0.5);
    let unchanged = config.annotations.clone();
    let map = view.annotation_map();
    assert!(matches!(
        map.drag_by(
            &mut config.annotations,
            map.find(0).unwrap(),
            0.0,
            document_area.height as f32
        ),
        Some(NudgeResult::Rejected(_))
    ));
    assert_eq!(config.annotations, unchanged);
    // Resize: the arrow's head handle moves within the sibling.
    let map = view.annotation_map();
    let arrow = map.find(1).unwrap();
    let crate::annotation::AnnotationKind::Arrow { to, .. } = &config.annotations.items[1].kind
    else {
        unreachable!()
    };
    let head = crate::annotation::AnnotationSpace::anchor_to_px(map.space(), to).unwrap();
    assert!(within(head[0], head[1], lower_right), "{head:?}");
    let handle = map
        .hit_resize_handle(arrow, head)
        .expect("the arrow head's handle over the sibling");
    assert_eq!(
        map.resize_by(&mut config.annotations, arrow, handle, -10.0, 20.0),
        Some(NudgeResult::Moved)
    );
    let crate::annotation::AnnotationKind::Arrow { to, .. } = &config.annotations.items[1].kind
    else {
        unreachable!()
    };
    let head_moved = crate::annotation::AnnotationSpace::anchor_to_px(map.space(), to).unwrap();
    assert!(
        (head_moved[0] - (head[0] - 10.0)).abs() < 0.5
            && (head_moved[1] - (head[1] + 20.0)).abs() < 0.5,
        "{head_moved:?}"
    );
    assert!(within(head_moved[0], head_moved[1], lower_right));
    // The document round-trips through JSON and places the note in the
    // same spot.
    #[cfg(feature = "serde")]
    {
        let json = serde_json::to_string(&config).unwrap();
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);
        assert_eq!(serde_json::to_string(&parsed).unwrap(), json);
        let reread = r
            .create_chart_view(&Chart::new(parsed), UPPER, crate::ViewOptions::new())
            .unwrap();
        let map = reread.annotation_map();
        assert_eq!(map.bounds(map.find(0).unwrap()), Some(back));
    }
}

// The document export covers the union of every chart area; the panel
// export keeps the parent's. Both scale with the export.
#[test]
fn a_subplot_document_exports_every_chart() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut r = renderer();
    let chart = Chart::new(document());
    let document_image = r
        .export_rgba(
            crate::ExportSource::chart(&chart, &series()),
            crate::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    let panel = r
        .export_rgba(
            crate::ExportSource::chart(&chart, &series()),
            crate::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let large = r
        .export_rgba(
            crate::ExportSource::chart(&chart, &series()),
            crate::ExportOptions::document(2.0),
        )
        .block_on()
        .unwrap();
    let mut side = document();
    side.subplots[1].config.chart_area.0 = Rect {
        x: 320,
        y: 0,
        width: 200,
        height: 120,
    };
    let wide = r
        .export_rgba(
            crate::ExportSource::chart(&Chart::new(side), &series()),
            crate::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    drop(fonts);

    assert_eq!((document_image.width, document_image.height), (320, 240));
    assert_eq!((panel.width, panel.height), (320, 120));
    assert_eq!((large.width, large.height), (640, 480));
    assert_eq!((wide.width, wide.height), (520, 240));
    assert_eq!(&document_image.rgba[..320 * 120 * 4], &panel.rgba[..]);
    assert!(
        document_image.rgba[320 * 120 * 4..]
            .chunks_exact(4)
            .any(|p| p[3] != 0)
    );
    let right = (0..120)
        .flat_map(|y| (330..520).map(move |x| (y * 520 + x) * 4 + 3))
        .filter(|&i| wide.rgba[i] != 0)
        .count();
    assert!(right > 0, "no ink right of the parent");
}

// A display fits the whole document and moves every chart with the parent;
// a pick of the active subplot finds its series in its own area.
#[test]
fn a_subplot_document_is_displayed_and_picked_as_one_document() {
    let config = document();
    let (display, panel, scale) = display_config_for_surface(&config, (640, 480));
    assert_eq!(scale, 2.0);
    assert_eq!(panel, display.chart_area.0);
    assert_eq!(
        display.chart_area.0,
        Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 240,
        }
    );
    assert_eq!(
        display.subplots[1].config.chart_area.0,
        Rect {
            x: 320,
            y: 240,
            width: 320,
            height: 240,
        }
    );
    let (display, panel, _) = display_config_for_surface(&config, (800, 480));
    assert_eq!(panel.x, 80);
    assert_eq!(display.subplots[0].config.chart_area.0.x, 80);
    let plain = chart(UPPER, (0.0, 1.0));
    let (display, panel, _) = display_config_for_surface(&plain, (800, 480));
    assert_eq!(display.chart_area.0, panel);
    assert_eq!(panel, fit_display_panel((320, 120), (800, 480)).1);

    let mut r = renderer();
    let mut config = document();
    config.set_active_layer(LayerRef::Subplot(0));
    let id = r.register_chart(config.clone(), series()).unwrap();
    r.enable_gpu_picking_now().unwrap();
    let (display, _, scale) = display_config_for_surface(&config, (320, 240));
    let area = display.subplot_config(0).unwrap().data_area().unwrap().0;
    // Point 3 of `s1`: x = 0.7 of -0.5..1, y = 50 of 0..60.
    let px = area.x as f32 + (0.7 + 0.5) / 1.5 * area.width as f32;
    let py = (area.y + area.height) as f32 - 50.0 / 60.0 * area.height as f32;
    let request = GpuPickRequest {
        canvas_position_px: [px, py],
        display_panel_px: fit_display_panel((320, 240), (320, 240)).1,
        display_scale: scale,
        max_distance_px: 6.0,
    };
    let ticket = r
        .shown_for_pick(id, &request)
        .pick_chart(id, request)
        .unwrap();
    let picked = crate::test_gpu::block_on(ticket.resolve())
        .unwrap()
        .unwrap();
    assert_eq!(picked.series_id, "s1");
    assert_eq!(picked.point_index, 3);
}

// A subplot's warnings reach the view tagged with the subplot; the API keeps
// layers in range; a streamed series cannot be drawn by a subplot and the
// stream passes reject a document with subplots.
#[test]
fn subplot_warnings_layers_and_streaming_rules() {
    let mut config = document();
    config.subplots[0].config.top_x.major_spacing = 0.0;
    config.subplots[0].config.overlays[0].y_axis.major_spacing = f64::NAN;
    let mut r = renderer();
    let view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            UPPER,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let axes: Vec<WarningAxis> = view
        .render_warnings()
        .iter()
        .filter_map(|w| w.axis())
        .collect();
    assert_eq!(
        axes,
        vec![
            WarningAxis::Subplot {
                index: 0,
                axis: SubplotAxis::TopX
            },
            WarningAxis::Subplot {
                index: 0,
                axis: SubplotAxis::OverlayY(0)
            },
        ]
    );
    assert_eq!(
        view.render_warnings()[1].to_string().split(' ').next(),
        Some("subplots[0].config.overlays[0].y_axis.major_spacing")
    );

    let id = r.register_chart(document(), series()).unwrap();
    assert_eq!(
        r.set_active_layer(id, LayerRef::SubplotOverlay(0, 0))
            .unwrap(),
        LayerRef::SubplotOverlay(0, 0)
    );
    assert_eq!(
        r.set_active_layer(id, LayerRef::SubplotOverlay(1, 0))
            .unwrap(),
        LayerRef::Subplot(1)
    );
    assert_eq!(
        r.set_active_layer(id, LayerRef::Subplot(2)).unwrap(),
        LayerRef::Base
    );
    let mut fewer = document();
    fewer = fewer.with_active_layer(LayerRef::Subplot(1));
    fewer.subplots.pop();
    r.set_chart_config(id, fewer).unwrap();
    assert_eq!(r.chart_config(id).unwrap().active_layer(), LayerRef::Base);
    let mut invalid = document();
    invalid.subplots[0].link_x = Some(CellRef::Subplot(1));
    assert!(matches!(
        r.set_chart_config(id, invalid),
        Err(FiggyError::InvalidConfig {
            field: "subplots",
            ..
        })
    ));

    r.register_streamed_columns(vec![source("sx", 1), source("sy", 1)])
        .unwrap();
    let mut streamed = document();
    streamed.subplots[0].series = vec!["streamed".into()];
    let declarations = vec![declaration("streamed", "sx", "sy")];
    assert!(matches!(
        r.register_chart(streamed.clone(), declarations.clone()),
        Err(FiggyError::InvalidSeriesConfig { series_id, .. }) if series_id == "streamed"
    ));
    streamed.subplots[0].series.clear();
    let layered = r.register_chart(streamed, declarations).unwrap();
    assert!(matches!(
        r.inspect_streaming_capability(layered),
        Err(FiggyError::InvalidConfig {
            field: "subplots",
            ..
        })
    ));
}

#[test]
fn a_base_auto_fit_moves_the_subplots_linked_to_the_parent() {
    let mut r = renderer();
    let id = r.register_chart(document(), series()).unwrap();
    let token = r.begin_fit_commit(id).unwrap();
    let x = crate::chart::FitExtent {
        min: 2.0,
        max: 4.0,
        min_positive: Some(2.0),
    };
    let y = crate::chart::FitExtent {
        min: -3.0,
        max: 3.0,
        min_positive: Some(3.0),
    };
    r.commit_auto_fit_all_if_current(&token, crate::AutoFitCommit::new(&x, &y).with_padding(0.0))
        .unwrap();
    let config = r.chart_config(id).unwrap();
    assert_eq!((config.bottom_x.min, config.bottom_x.max), (2.0, 4.0));
    // Subplot 1 links X to the parent; subplot 0 keeps its own X axis.
    let linked = &config.subplots[1].config.bottom_x;
    assert_eq!((linked.min, linked.max), (2.0, 4.0));
    assert_eq!(config.subplots[0].config.bottom_x.min, -0.5);
}

// A linked axis is one axis shared by its link group: fitting it from one
// chart's series alone would hand every other member a range that cuts its
// data. `auto_fit_layer_union` fits the whole group, overlays aside on Y.
#[test]
fn a_layer_fit_covers_its_whole_link_group() {
    let mut r = renderer();
    r.add_column("xw", &column(vec![2.0, 3.0, 4.0, 5.0, 6.0]))
        .unwrap();
    // Subplot 1 (X linked to the parent, Y to subplot 0) draws `s3` far right
    // of the parent's X data.
    let mut config = document();
    config.subplots[1].series = vec!["s3".into()];
    let mut all = series();
    all.push(declaration("s3", "xw", "a"));
    let pool = r.pool();
    let padding = 0.0;

    // The subplot's own series alone: the parent's X data falls off the left.
    let mut alone = Chart::new(config.clone());
    alone
        .auto_fit_subplot_x_union(pool, 1, &["xw"], padding)
        .unwrap();
    assert!(alone.config().bottom_x.min > 0.9);

    let mut group = Chart::new(config.clone());
    group
        .auto_fit_layer_union(pool, LayerRef::Subplot(1), &all, padding)
        .unwrap();
    let c = group.config();
    // X: the parent's `x` and the subplot's `xw`; the parent follows the link.
    assert!(
        c.bottom_x.min < 0.11 && c.bottom_x.max >= 6.0,
        "{:?}",
        c.bottom_x
    );
    let linked = &c.subplots[1].config.bottom_x;
    assert_eq!((linked.min, linked.max), (c.bottom_x.min, c.bottom_x.max));
    // Y: subplot 0's `b` (its Y link root) and the subplot's own `a`, not
    // subplot 0's overlay series `c`.
    let y = &c.subplots[1].config.left_y;
    assert!(y.min < 0.21 && y.max >= 50.0 && y.min > -1.0, "{y:?}");
    assert_eq!(c.subplots[0].config.left_y.max, y.max);
    // Subplot 0 keeps its own X axis.
    assert_eq!(c.subplots[0].config.bottom_x.min, -0.5);

    // The base layer fits the same X group, and its Y from `s0` alone.
    let mut base = Chart::new(config.clone());
    base.auto_fit_layer_union(pool, LayerRef::Base, &all, padding)
        .unwrap();
    let c = base.config();
    assert!(c.bottom_x.min < 0.11 && c.bottom_x.max >= 6.0);
    assert_eq!(c.subplots[1].config.bottom_x.max, c.bottom_x.max);
    assert!(c.left_y.min < 0.21 && c.left_y.max > 0.79 && c.left_y.max < 10.0);

    // An overlay layer fits only its own Y axis, from its own series.
    let mut overlay = Chart::new(config);
    overlay
        .auto_fit_layer_union(pool, LayerRef::SubplotOverlay(0, 0), &all, padding)
        .unwrap();
    let c = overlay.config();
    let axis = &c.subplots[0].config.overlays[0].y_axis;
    assert!(
        axis.min <= -1.0 && axis.max >= 1.0 && axis.max < 10.0,
        "{axis:?}"
    );
    assert_eq!(c.bottom_x, document().bottom_x);
}

// A picked point is highlighted by the panel that draws its series: the
// parent's, a parent overlay's, a subplot's or a subplot overlay's, and
// nowhere else.
#[test]
fn picks_are_highlighted_in_the_panel_of_their_series() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut r = renderer();
    let mut on_overlay = document();
    let mut overlay = OverlayLayer::default();
    overlay.y_axis.min = 0.0;
    overlay.y_axis.max = 1.0;
    overlay.y_axis.out_margin = 18.0;
    overlay.y_axis.label_style.font_size = 9.0;
    overlay.y_axis.title_option.visible = false;
    overlay.series = vec!["s0".into()];
    on_overlay.overlays.push(overlay);
    let lower_left = Rect {
        x: 0,
        y: 120,
        width: 160,
        height: 120,
    };
    for (plain, series_id, panel) in [
        (document(), "s0", UPPER),
        (on_overlay, "s0", UPPER),
        (document(), "s1", lower_left),
        (document(), "s2", lower_left),
    ] {
        let base = r
            .export_rgba(
                crate::ExportSource::chart(&Chart::new(plain.clone()), &series()),
                crate::ExportOptions::document(1.0),
            )
            .block_on()
            .unwrap();
        let mut picked = plain.clone();
        picked.picked_data = Some(crate::config::DataSelectionsConfig::new().with_refs(vec![
            PickedDataRef::Point {
                source_id: None,
                series_id: series_id.into(),
                point_index: 3,
            },
        ]));
        let image = r
            .export_rgba(
                crate::ExportSource::chart(&Chart::new(picked), &series()),
                crate::ExportOptions::document(1.0),
            )
            .block_on()
            .unwrap();
        let mut inside = 0;
        for (i, (a, b)) in base.rgba.chunks(4).zip(image.rgba.chunks(4)).enumerate() {
            if a == b {
                continue;
            }
            let (x, y) = ((i as u32) % base.width, (i as u32) / base.width);
            assert!(
                x >= panel.x
                    && x < panel.x + panel.width
                    && y >= panel.y
                    && y < panel.y + panel.height,
                "{series_id}: highlight at ({x}, {y}) outside its panel {panel:?}"
            );
            inside += 1;
        }
        assert!(inside > 20, "{series_id}: {inside} highlighted pixels");
    }
}

// A subplot's line offsets are its own (#50): its members draw in its own
// area, shifted on its own axes, exactly where a host-shifted copy of the
// data draws, while the parent's group stays in the parent's area; the view
// holds a panel view per member, and a pick in the subplot finds the member
// where it is drawn.
#[test]
fn subplot_members_draw_shifted_in_their_own_area() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut r = renderer();
    r.add_column("b20", &column(vec![30.0, 50.0, 40.0, 70.0, 60.0]))
        .unwrap();
    r.add_column("a3", &column(vec![0.5, 0.9, 0.6, 1.1, 0.7]))
        .unwrap();
    let group = |ids: &[&str], step_y: f64| {
        crate::data_config::LineOffsets::new()
            .with_series(ids.iter().map(|id| (*id).into()).collect())
            .with_step_y(step_y)
            .with_step_x(0.0)
    };
    let host = |shifted: bool| {
        let mut list = series();
        list.push(declaration("s3", "x", if shifted { "a3" } else { "a" }));
        list.push(declaration("t1", "x", if shifted { "b20" } else { "b" }));
        list
    };
    let mut plain = document();
    plain.subplots[0].series.push("t1".into());
    let mut offset = plain.clone();
    offset.line_offsets = Some(group(&["s0", "s3"], 0.3));
    offset.subplots[0].config.line_offsets = Some(group(&["s1", "t1"], 20.0));
    let drawn = r
        .export_rgba(
            crate::ExportSource::chart(&Chart::new(offset.clone()), &host(false)),
            crate::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    let expected = r
        .export_rgba(
            crate::ExportSource::chart(&Chart::new(plain.clone()), &host(true)),
            crate::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    drop(fonts);
    let (largest, count) = drawn
        .rgba
        .chunks_exact(4)
        .zip(expected.rgba.chunks_exact(4))
        .map(|(p, q)| p.iter().zip(q).map(|(a, b)| a.abs_diff(*b)).max().unwrap())
        .fold((0u8, 0usize), |(largest, count), d| {
            (largest.max(d), count + usize::from(d > 0))
        });
    // The shift is added in the shader for the group and on the host for
    // the copy, so the two lines sit within an f32 rounding of each other
    // and their anti-aliased edges differ by a few code values: up to 2 on
    // lavapipe, 3 on WARP and Metal (#63), on a handful of pixels.
    assert!(
        largest <= 4 && count <= 16,
        "{count} pixels differ by up to {largest}"
    );
    assert_ne!(
        drawn.rgba,
        r.export_rgba(
            crate::ExportSource::chart(&Chart::new(plain), &host(false)),
            crate::ExportOptions::document(1.0)
        )
        .block_on()
        .unwrap()
        .rgba
    );
    let view = r
        .create_chart_view(
            &Chart::new(offset.clone()),
            UPPER,
            crate::ViewOptions::new(),
        )
        .unwrap();
    // Base, its two members, then subplot 0 with its overlay and two
    // members, then subplot 1.
    assert_eq!(view.overlay_count(), 7);
    let mut active = offset;
    active.set_active_layer(LayerRef::Subplot(0));
    r.enable_gpu_picking_now().unwrap();
    let id = r.register_chart(active.clone(), host(false)).unwrap();
    // A registered chart's pick hits only drawn ink (#381): show it once,
    // as stored, so its on-screen prepare draws the ink masks.
    let (shown, rect, scale) = r.chart_display_config(id).unwrap();
    let mut shown_view = r
        .create_chart_view(
            &Chart::new(shown.into_owned()),
            rect,
            crate::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    r.prepare_registered(&mut [RegisteredChartDrawItem {
        chart_id: id,
        view: &mut shown_view,
    }])
    .unwrap();
    let panel = active.subplot_config(0).unwrap();
    let da = panel.data_area().unwrap().0;
    // Point 0 of `t1` (x 0.1 on the -0.5..1 axis, y 10) is drawn at 30 on
    // the subplot's 0..60 axis.
    let at = [
        da.x as f32 + (0.1 + 0.5) / 1.5 * da.width as f32,
        (da.y + da.height) as f32 - 30.0 / 60.0 * da.height as f32,
    ];
    let request = GpuPickRequest {
        canvas_position_px: at,
        display_panel_px: active.document_area(),
        display_scale: 1.0,
        max_distance_px: 3.0,
    };
    let hit = crate::test_gpu::block_on(r.pick_chart(id, request).unwrap().resolve())
        .unwrap()
        .expect("the shifted subplot member picks");
    assert_eq!((hit.series_id.as_str(), hit.point_index), ("t1", 0));
}

/// A 320 x 240 chart with `overlays` overlays (`o{k}`) and a line offset
/// group of `members` base series (`m{k}`), for PANELS_MATCH_LAYERS.
fn shaped(overlays: usize, members: usize) -> Config {
    let mut c = chart(
        Rect {
            x: 0,
            y: 0,
            width: 320,
            height: 240,
        },
        (0.0, 1.0),
    );
    c.overlays = (0..overlays)
        .map(|k| {
            let mut overlay = OverlayLayer::default();
            overlay.y_axis.min = 0.0;
            overlay.y_axis.max = 1.0;
            overlay.y_axis.major_spacing = 0.5;
            overlay.y_axis.out_margin = 18.0;
            overlay.y_axis.label_style.font_size = 9.0;
            overlay.y_axis.title_option.visible = false;
            overlay.series = vec![format!("o{k}")];
            overlay
        })
        .collect();
    if members > 0 {
        c.line_offsets = Some(
            crate::data_config::LineOffsets::new()
                .with_series((0..members).map(|k| format!("m{k}")).collect())
                .with_step_y(0.002)
                .with_step_x(0.0),
        );
    }
    c
}

/// PANELS_MATCH_LAYERS (#152): `expand_for_render` gives at least one and
/// at most `panel_layers().len()` panels (exactly that many unless the
/// layout fell back to the base panel), `panel_places` one place per panel
/// and `route_selection_boxes` one list per place, so every reader of those
/// lists by panel index stays in range. Single-layer charts, overlays, line
/// offset groups of 0, 1 and 200 members, subplots with overlays and
/// members, a squeezed chart area and a nested subplot; then a registered
/// chart grows and shrinks its overlays (0, 3, 1) and members (0, 200, 0)
/// through `set_chart_config`, and after every edit the refreshed view
/// holds one overlay view per extra panel, draws and exports.
#[test]
fn rendered_panels_match_the_panel_layers_through_every_edit() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut r = renderer();
    let probe = Chart::new(shaped(0, 0));
    let boxes: Vec<_> = r.selection_box(&probe, "data_area").into_iter().collect();
    assert_eq!(boxes.len(), 1);

    let mut members_in_subplot = document();
    members_in_subplot.subplots[0].series.push("t1".into());
    members_in_subplot.subplots[0].config.line_offsets = Some(
        crate::data_config::LineOffsets::new()
            .with_series(vec!["s1".into(), "t1".into()])
            .with_step_y(5.0)
            .with_step_x(0.0),
    );
    let mut squeezed = shaped(3, 5);
    squeezed.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 30,
        height: 20,
    });
    let documents = [
        shaped(0, 0),
        shaped(1, 0),
        shaped(3, 0),
        shaped(0, 1),
        shaped(3, 1),
        shaped(0, 200),
        shaped(3, 200),
        document(),
        members_in_subplot,
        squeezed,
    ];
    let mut fallbacks = 0;
    for c in &documents {
        let layers = c.panel_layers();
        assert_eq!(layers.first(), Some(&LayerRef::Base));
        let panels = expand_for_render(c).unwrap();
        assert!(!panels.is_empty() && panels.len() <= layers.len());
        if panels.len() != layers.len() {
            assert_eq!(panels.len(), 1, "a partial expansion");
            fallbacks += 1;
        }
        assert_eq!(render_panel_count(c).unwrap(), panels.len());
        let rect = c.chart_area.0;
        let places = panel_places(c, &panels, rect);
        assert_eq!(places.len(), panels.len());
        let routed = route_selection_boxes(&places, &boxes);
        assert_eq!(routed.len(), places.len());
        assert_eq!(routed.iter().map(Vec::len).sum::<usize>(), boxes.len());
        // Placed far from the box, every place misses it: the topmost
        // takes it.
        let far = Rect {
            x: rect.x + 100_000,
            y: rect.y + 100_000,
            ..rect
        };
        let routed = route_selection_boxes(&panel_places(c, &panels, far), &boxes);
        assert_eq!(routed.len(), panels.len());
        assert_eq!(routed.last().map(Vec::len), Some(boxes.len()));
        for layer in &layers {
            assert!(panel_index(c, panels.len(), *layer) < panels.len());
        }
        for id in ["s0", "s1", "s2", "t1", "o0", "o2", "m0", "m199", "nowhere"] {
            assert!(series_panel_index(c, panels.len(), id) < panels.len());
        }
    }
    assert_eq!(fallbacks, 1, "only the squeezed chart falls back");
    let mut nested = document();
    nested.subplots[0].config.subplots = document().subplots;
    assert!(expand_for_render(&nested).is_err());

    // The registry: one declaration per series any step names.
    let mut declarations = vec![declaration("s0", "x", "a")];
    declarations.extend((0..3).map(|k| declaration(&format!("o{k}"), "x", "b")));
    declarations.extend((0..200).map(|k| declaration(&format!("m{k}"), "x", "c")));
    let first = shaped(0, 0);
    let id = r
        .register_chart(first.clone(), declarations.clone())
        .unwrap();
    let mut view = r
        .create_chart_view(
            &Chart::new(first.clone()),
            first.chart_area.0,
            crate::ViewOptions::new(),
        )
        .unwrap();
    for (overlays, members) in [(0, 0), (3, 0), (1, 0), (1, 200), (3, 200), (1, 0), (0, 0)] {
        let config = shaped(overlays, members);
        r.set_chart_config(id, config.clone()).unwrap();
        let chart = Chart::new(r.chart_config(id).unwrap().clone());
        r.refresh_axis(
            &mut view,
            &chart,
            config.chart_area.0,
            crate::AxisRefresh::new().with_selected(Some("legend")),
        )
        .unwrap();
        let panels = expand_for_render(chart.config()).unwrap();
        assert_eq!(panels.len(), 1 + overlays + members);
        assert_eq!(view.overlay_count(), panels.len() - 1);
        let pixels = frame_with_view(&mut r, id, &mut view);
        assert!(pixels.chunks_exact(4).any(|p| p[3] != 0));
        let png = r
            .export_png(
                crate::ExportSource::chart(&chart, &declarations),
                crate::ExportOptions::document(1.0),
            )
            .block_on()
            .unwrap();
        assert!(!png.is_empty());
    }
    drop(fonts);
}

/// `document()` with subplot 2, an inset too small for a data area in the
/// parent's plot, and a note in the parent's plot on the annotation layer.
fn tiny_inset_document() -> (Config, Rect) {
    use crate::annotation::{Anchor, Annotation, AnnotationKind};
    let mut config = document();
    let plot = config.data_area().unwrap().0;
    let mut inset = chart(
        Rect {
            x: plot.x + plot.width - 40,
            y: plot.y + 4,
            width: 30,
            height: 24,
        },
        (0.0, 1.0),
    );
    inset.chart_title.visible = false;
    inset.background = Some(Color {
        r: 0.2,
        g: 0.4,
        b: 0.9,
        a: 1.0,
    });
    let inset_area = inset.chart_area.0;
    config.subplots.push(Subplot::new(inset, &[]));
    config.annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio { x: 0.25, y: 0.5 },
        text: RichText::plain("note", Color::BLACK, 10.0, ""),
        box_style: Some(Default::default()),
        align: Default::default(),
        angle_degrees: None,
    })];
    (config, inset_area)
}

/// `config` drawn on the display without registering it (a chart the
/// registry refuses, such as one whose inset has no data area, still draws
/// through `prepare`, like an export of it).
fn unregistered_frame(config: &Config) -> Vec<u8> {
    let mut r = renderer();
    let declarations = series();
    let styles: Vec<_> = declarations
        .iter()
        .map(|declaration| {
            r.create_style_for_series(declaration, crate::StyleOptions::new())
                .unwrap()
        })
        .collect();
    let drawn: Vec<_> = declarations
        .iter()
        .zip(&styles)
        .map(|(config, style)| Series { config, style })
        .collect();
    let chart = Chart::new(config.clone());
    let mut view = r
        .create_chart_view(&chart, config.chart_area.0, crate::ViewOptions::new())
        .unwrap();
    let prepared = r
        .prepare(&mut [ChartDrawItem {
            view: &mut view,
            chart: &chart,
            series: &drawn,
        }])
        .unwrap();
    paint_frame_pixels(&r, &prepared, 1)
}

/// Whether the 320 x 240 document image `rgba`, drawn at `scale`, differs
/// from `other` inside `area` (logical pixels).
fn differs_in(rgba: &[u8], other: &[u8], area: Rect, scale: u32) -> bool {
    let width = 320 * scale;
    (area.y * scale..(area.y + area.height) * scale).any(|y| {
        (area.x * scale..(area.x + area.width) * scale).any(|x| {
            let i = ((y * width + x) * 4) as usize;
            rgba[i..i + 4] != other[i..i + 4]
        })
    })
}

// #419: a layered document whose inset is too small for a data area draws
// every panel. The inset draws its frame and decorations without data, as a
// single-layer chart that small does; the root, the other subplots and the
// annotation overlay are drawn as they are without the inset: on the
// display, in the PNG export at 1x and 2x and in the vector parts.
#[test]
fn a_layered_document_with_a_tiny_inset_draws_every_panel() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (config, inset_area) = tiny_inset_document();
    assert!(config.subplot_config(2).unwrap().data_area().is_err());
    let panels = expand_for_render(&config).unwrap();
    assert_eq!(panels.len(), config.panel_layers().len());
    assert_eq!(panels.last().unwrap().chart_area.0, inset_area);
    let mut without_inset = config.clone();
    without_inset.subplots.truncate(2);
    let mut without_note = config.clone();
    without_note.annotations.items.clear();
    let note = Rect {
        x: 20,
        y: 20,
        width: 120,
        height: 80,
    };
    // Every pixel outside the inset is the document's without it; the inset
    // draws inside its area; the note draws.
    let outside_inset = |image: &[u8], plain: &[u8], scale: u32, context: &str| {
        let width = 320 * scale;
        for (i, (p, q)) in image.chunks_exact(4).zip(plain.chunks_exact(4)).enumerate() {
            let (x, y) = (i as u32 % width / scale, i as u32 / width / scale);
            let inside = x >= inset_area.x
                && y >= inset_area.y
                && x < inset_area.x + inset_area.width
                && y < inset_area.y + inset_area.height;
            assert!(
                inside || p == q,
                "{context}: ({x}, {y}) differs outside the inset"
            );
        }
        assert!(
            differs_in(image, plain, inset_area, scale),
            "{context}: the inset drew nothing"
        );
    };
    // The registry refuses the document with a typed error, as it refuses a
    // single-layer chart without a data area; drawing and exporting it
    // draw every panel.
    let mut r = renderer();
    assert!(matches!(
        r.register_chart(config.clone(), series()),
        Err(FiggyError::InvalidConfig {
            field: "layout",
            kind: crate::RuleKind::LayoutDataAreaEmpty,
        })
    ));
    let display = unregistered_frame(&config);
    let plain = unregistered_frame(&without_inset);
    assert_eq!(plain, fresh_frame(&without_inset));
    outside_inset(&display, &plain, 1, "display");
    let mut root_only = config.clone();
    root_only.subplots.clear();
    assert!(
        display != unregistered_frame(&root_only),
        "display: only the root panel drew"
    );
    assert!(
        differs_in(&display, &unregistered_frame(&without_note), note, 1),
        "display: the note is missing"
    );

    let export = |r: &mut Renderer, config: &Config, scale: f32| {
        r.export_rgba(
            crate::ExportSource::chart(&Chart::new(config.clone()), &series()),
            crate::ExportOptions::document(scale),
        )
        .block_on()
        .unwrap()
        .rgba
    };
    for scale in [1u32, 2] {
        let image = export(&mut r, &config, scale as f32);
        let plain = export(&mut r, &without_inset, scale as f32);
        outside_inset(&image, &plain, scale, &format!("{scale}x export"));
        assert!(
            image[(320 * 120 * scale * scale * 4) as usize..]
                .chunks_exact(4)
                .any(|p| p[3] != 0),
            "{scale}x export: the lower subplots are missing"
        );
        assert!(
            image != export(&mut r, &root_only, scale as f32),
            "{scale}x export: only the root panel drew"
        );
        assert!(
            differs_in(
                &image,
                &export(&mut r, &without_note, scale as f32),
                note,
                scale
            ),
            "{scale}x export: the note is missing"
        );
        // The SVG and the PDF: the files of the whole document, written
        // from the parts below.
        let options = crate::ExportOptions::document(scale as f32);
        let svg = |r: &mut Renderer, config: &Config| {
            r.export_svg(
                crate::ExportSource::chart(&Chart::new(config.clone()), &series()),
                options,
            )
            .block_on()
            .unwrap()
        };
        let pdf = |r: &mut Renderer, config: &Config| {
            r.export_pdf(
                crate::ExportSource::chart(&Chart::new(config.clone()), &series()),
                options,
            )
            .block_on()
            .unwrap()
        };
        let text = svg(&mut r, &config);
        assert!(
            text.contains(&format!("viewBox=\"0 0 {} {}\"", 320 * scale, 240 * scale)),
            "{scale}x SVG: not the document's size"
        );
        assert_ne!(text, svg(&mut r, &root_only), "{scale}x SVG");
        assert_ne!(text, svg(&mut r, &without_inset), "{scale}x SVG");
        assert_ne!(text, svg(&mut r, &without_note), "{scale}x SVG");
        let document = pdf(&mut r, &config);
        assert!(document.starts_with(b"%PDF-"));
        assert_ne!(document, pdf(&mut r, &root_only), "{scale}x PDF");
        assert_ne!(document, pdf(&mut r, &without_inset), "{scale}x PDF");
        assert_ne!(document, pdf(&mut r, &without_note), "{scale}x PDF");
        // The vector parts: text in the lower subplots' areas. The parts
        // walk is test-internals test support; the GPU failure checks build
        // the lib tests without it.
        #[cfg(feature = "test-internals")]
        {
            let mut origins = Vec::new();
            crate::written_document_parts(
                &Chart::new(config.clone()),
                &series(),
                scale as f32,
                &mut |part| {
                    if let crate::WrittenPart::Text { origin, .. } = part {
                        origins.push(origin);
                    }
                },
            )
            .unwrap();
            for index in 0..2 {
                let area = config.subplots[index].config.chart_area.0;
                let s = scale as f32;
                assert!(
                    origins.iter().any(|[x, y]| {
                        *x >= area.x as f32 * s
                            && *y >= area.y as f32 * s
                            && *x < (area.x + area.width) as f32 * s
                            && *y < (area.y + area.height) as f32 * s
                    }),
                    "{scale}x vector: no text in subplot {index}"
                );
            }
        }
    }
    drop(fonts);
}

/// `tiny_inset_document()` with an overlay layer on the inset (#419): its
/// own Y axis on the right and a legend.
fn tiny_layered_inset_document() -> (Config, Rect) {
    let (mut config, inset_area) = tiny_inset_document();
    let mut overlay = OverlayLayer::default();
    overlay.y_axis.min = 0.0;
    overlay.y_axis.max = 1.0;
    overlay.y_axis.major_spacing = 0.5;
    overlay.y_axis.out_margin = 18.0;
    overlay.y_axis.label_style.font_size = 9.0;
    overlay.y_axis.title_option.visible = false;
    config.subplots[2].config.overlays.push(overlay);
    (config, inset_area)
}

// #419: an inset too small for a data area that has an overlay layer of
// its own draws both of its panels, unaligned, like the single-panel inset:
// the export frame holds one panel per entry of `panel_layers`, the
// overlay's panel adds no ink without a plot (as the base's axes draw none),
// and the root, the other subplots and the note draw as without the inset,
// on the display and in the PNG export at 1x and 2x.
#[test]
fn a_tiny_inset_with_an_overlay_draws_every_panel() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (config, inset_area) = tiny_layered_inset_document();
    let (single, _) = tiny_inset_document();
    let layers = config.panel_layers();
    assert_eq!(
        layers[layers.len() - 2..],
        [LayerRef::Subplot(2), LayerRef::SubplotOverlay(2, 0)]
    );
    let panels = expand_for_render(&config).unwrap();
    assert_eq!(panels.len(), layers.len());
    for panel in &panels[layers.len() - 2..] {
        assert_eq!(panel.chart_area.0, inset_area);
    }
    let mut without_inset = config.clone();
    without_inset.subplots.truncate(2);
    let mut root_only = config.clone();
    root_only.subplots.clear();
    let outside_inset_equal = |image: &[u8], plain: &[u8], scale: u32, context: &str| {
        let width = 320 * scale;
        for (i, (p, q)) in image.chunks_exact(4).zip(plain.chunks_exact(4)).enumerate() {
            let (x, y) = (i as u32 % width / scale, i as u32 / width / scale);
            let inside = x >= inset_area.x
                && y >= inset_area.y
                && x < inset_area.x + inset_area.width
                && y < inset_area.y + inset_area.height;
            assert!(
                inside || p == q,
                "{context}: ({x}, {y}) differs outside the inset"
            );
        }
        assert!(
            differs_in(image, plain, inset_area, scale),
            "{context}: the inset drew nothing"
        );
    };
    let display = unregistered_frame(&config);
    outside_inset_equal(&display, &unregistered_frame(&without_inset), 1, "display");
    assert_eq!(display, unregistered_frame(&single), "display");
    assert!(
        display != unregistered_frame(&root_only),
        "display: root only"
    );
    let mut r = renderer();
    let chart = Chart::new(config.clone());
    for scale in [1u32, 2] {
        let frame = r
            .prepare_export_frame(&chart, &series(), scale as f32, ExportScope::Document)
            .unwrap();
        assert_eq!(frame.panels().len(), layers.len(), "{scale}x panels");
        drop(frame);
        let export = |r: &mut Renderer, config: &Config| {
            r.export_rgba(
                crate::ExportSource::chart(&Chart::new(config.clone()), &series()),
                crate::ExportOptions::document(scale as f32),
            )
            .block_on()
            .unwrap()
            .rgba
        };
        let image = export(&mut r, &config);
        let context = format!("{scale}x export");
        outside_inset_equal(&image, &export(&mut r, &without_inset), scale, &context);
        assert!(image == export(&mut r, &single), "{context}");
        assert!(image != export(&mut r, &root_only), "{context}: root only");
    }
    drop(fonts);
}

// #419: an inset too small for a data area that holds an inset of its own
// (#392) is refused by name on the display and in every export, never drawn
// as the root panel alone; the same nested inset in a host with a data area
// draws.
#[test]
fn a_tiny_inset_holding_an_inset_is_refused_by_name() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut config, _) = tiny_inset_document();
    let mut child = chart(
        Rect {
            x: 0,
            y: 0,
            width: 8,
            height: 8,
        },
        (0.0, 1.0),
    );
    child.chart_title.visible = false;
    let mut nested = Subplot::new(child, &[]);
    nested.anchor = Some(crate::InsetAnchor::new(
        CellRef::Subplot(2),
        [[0.5, 0.9], [0.1, 0.5]],
    ));
    config.subplots.push(nested);
    let refused = |result: Result<()>| {
        assert!(
            matches!(
                result,
                Err(FiggyError::InvalidConfig {
                    field: "subplots",
                    kind: crate::RuleKind::InsetHostWithoutDataArea {
                        subplot: 2,
                        inset: 3
                    },
                })
            ),
            "{result:?}"
        );
    };
    refused(expand_for_render(&config).map(|_| ()));
    let mut r = renderer();
    let chart = Chart::new(config.clone());
    let declarations = series();
    for scale in [1.0f32, 2.0] {
        let source = crate::ExportSource::chart(&chart, &declarations);
        let options = crate::ExportOptions::document(scale);
        refused(r.export_rgba(source, options).block_on().map(|_| ()));
        refused(r.export_svg(source, options).block_on().map(|_| ()));
        refused(r.export_pdf(source, options).block_on().map(|_| ()));
    }
    let styles: Vec<_> = declarations
        .iter()
        .map(|declaration| {
            r.create_style_for_series(declaration, crate::StyleOptions::new())
                .unwrap()
        })
        .collect();
    let drawn: Vec<_> = declarations
        .iter()
        .zip(&styles)
        .map(|(config, style)| Series { config, style })
        .collect();
    let view = r.create_chart_view(&chart, config.chart_area.0, crate::ViewOptions::new());
    if let Ok(mut view) = view {
        refused(
            r.prepare(&mut [ChartDrawItem {
                view: &mut view,
                chart: &chart,
                series: &drawn,
            }])
            .map(|_| ()),
        );
    } else {
        refused(view.map(|_| ()));
    }
    // A host with a data area keeps its nested inset.
    let mut roomy = config.clone();
    roomy.subplots[2].config.chart_area.0.width = 120;
    roomy.subplots[2].config.chart_area.0.height = 90;
    roomy.subplots[2].config.chart_area.0.x = 150;
    assert!(roomy.subplot_config(2).unwrap().data_area().is_ok());
    let panels = expand_for_render(&roomy).unwrap();
    assert_eq!(panels.len(), roomy.panel_layers().len());
    drop(fonts);
}

/// A two-panel figure (#1062): the parent covers the 320 x 240 document and
/// draws no series; two subplots with gaps between them and around them
/// draw `s1` and `s2`. The parent's Y range keeps `s0` (`x`, `a`) off its
/// plot, so declaring `s0` draws no data, only the parent as written.
fn figure() -> Config {
    let mut c = chart(
        Rect {
            x: 0,
            y: 0,
            width: 320,
            height: 240,
        },
        (100.0, 200.0),
    );
    c.grid.show_major_x = true;
    c.grid.show_major_y = true;
    c.plot_background = Some(Color::from_rgb8(240, 240, 255));
    let panel = |x| {
        chart(
            Rect {
                x,
                y: 30,
                width: 140,
                height: 180,
            },
            (0.0, 60.0),
        )
    };
    let mut right = panel(170);
    right.left_y.min = -1.0;
    right.left_y.max = 1.0;
    c.subplots = vec![
        Subplot::new(panel(10), &["s1"]),
        Subplot::new(right, &["s2"]),
    ];
    // A note in the parent's layer, anchored to its plot: it stays put.
    c.annotations.items = vec![crate::annotation::Annotation::new(
        crate::annotation::AnnotationKind::Text {
            anchor: crate::annotation::Anchor::Ratio { x: 0.5, y: 0.02 },
            text: RichText::plain("figure", Color::BLACK, 10.0, ""),
            box_style: Some(Default::default()),
            align: Default::default(),
            angle_degrees: None,
        },
    )];
    c
}

fn figure_series() -> Vec<SeriesConfig> {
    vec![declaration("s1", "x", "b"), declaration("s2", "x", "c")]
}

/// The figure's series and `s0`, which draws in the parent.
fn figure_series_with_parent() -> Vec<SeriesConfig> {
    let mut series = figure_series();
    series.push(declaration("s0", "x", "a"));
    series
}

/// `figure` with the parent's chrome hidden by hand, as hosts did before
/// #1062: every axis line, tick, label and title, the grid and the plot
/// background. The margins stay: they are bands, not visibility.
fn hand_hidden(config: &Config) -> Config {
    let mut c = config.clone();
    for axis in [&mut c.top_x, &mut c.bottom_x, &mut c.left_y, &mut c.right_y] {
        axis.line_visible = false;
        axis.tick = crate::config::TickVisibility::None;
        axis.label_style.visible = false;
        axis.title_option.visible = false;
    }
    c.grid.show_major_x = false;
    c.grid.show_major_y = false;
    c.grid.show_minor_x = false;
    c.grid.show_minor_y = false;
    c.plot_background = None;
    c
}

/// A frame of `config` and `declarations` drawn through `prepare` with a
/// held chart, on `view` when given (a fresh view otherwise).
fn held_frame(
    r: &mut Renderer,
    config: &Config,
    declarations: &[SeriesConfig],
    view: Option<&mut ChartView>,
) -> Vec<u8> {
    let styles: Vec<_> = declarations
        .iter()
        .map(|declaration| {
            r.create_style_for_series(declaration, crate::StyleOptions::new())
                .unwrap()
        })
        .collect();
    let drawn: Vec<_> = declarations
        .iter()
        .zip(&styles)
        .map(|(config, style)| Series { config, style })
        .collect();
    let chart = Chart::new(config.clone());
    let mut fresh;
    let view = match view {
        Some(view) => view,
        None => {
            fresh = r
                .create_chart_view(&chart, config.chart_area.0, crate::ViewOptions::new())
                .unwrap();
            &mut fresh
        }
    };
    let prepared = r
        .prepare(&mut [ChartDrawItem {
            view,
            chart: &chart,
            series: &drawn,
        }])
        .unwrap();
    paint_frame_pixels(r, &prepared, 1)
}

// #1062: a parent that only holds subplots draws none of its own axes,
// grid or plot background: on a registered chart's display, through a held
// chart's `prepare`, and in the PNG (1x, 2x), SVG and PDF exports, exactly
// as the same document with them hidden by hand. Declaring a series that
// draws in the parent brings them back. The document itself is unchanged.
#[test]
fn a_parent_that_only_holds_subplots_draws_as_a_bare_frame() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let figure = figure();
    let hidden = hand_hidden(&figure);
    assert!(figure.draws_bare_frame(figure_series().iter().map(|s| s.series_id.as_str())));
    assert!(
        !figure.draws_bare_frame(
            figure_series_with_parent()
                .iter()
                .map(|s| s.series_id.as_str())
        )
    );

    let bare = fresh_frame_with(&figure, figure_series());
    let by_hand = fresh_frame_with(&hidden, figure_series());
    let written = fresh_frame_with(&figure, figure_series_with_parent());
    assert!(
        bare == by_hand,
        "bare frame differs from the hand-hidden one"
    );
    // The parent's bottom tick labels lie in the gap below the panels.
    let below = Rect {
        x: 0,
        y: 212,
        width: 320,
        height: 28,
    };
    assert!(
        differs_in(&written, &bare, below, 1),
        "parent chrome not drawn"
    );
    // The panels themselves are the same: only the parent's chrome, in the
    // gaps and under the panels' transparent margins, changes.
    let plot = Rect {
        x: 40,
        y: 60,
        width: 100,
        height: 100,
    };
    let mut r = renderer();
    let held_bare = held_frame(&mut r, &figure, &figure_series(), None);
    let held_written = held_frame(&mut r, &figure, &figure_series_with_parent(), None);
    assert!(held_bare == bare, "held prepare draws the parent");
    assert!(held_written == written);
    assert!(!differs_in(&written, &bare, plot, 1) || differs_in(&written, &bare, below, 1));

    for scale in [1.0, 2.0] {
        let export = |r: &mut Renderer, config: &Config, series: &[SeriesConfig]| {
            r.export_rgba(
                crate::ExportSource::chart(&Chart::new(config.clone()), series),
                crate::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
            .rgba
        };
        let bare = export(&mut r, &figure, &figure_series());
        assert!(
            bare == export(&mut r, &hidden, &figure_series()),
            "PNG @{scale}x"
        );
        let written = export(&mut r, &figure, &figure_series_with_parent());
        assert!(
            differs_in(&written, &bare, below, scale as u32),
            "PNG @{scale}x"
        );
    }
    let svg = |r: &mut Renderer, config: &Config, series: &[SeriesConfig]| {
        r.export_svg_blocking(
            crate::ExportSource::chart(&Chart::new(config.clone()), series),
            crate::ExportOptions::document(1.0),
        )
        .unwrap()
    };
    let bare_svg = svg(&mut r, &figure, &figure_series());
    assert_eq!(bare_svg, svg(&mut r, &hidden, &figure_series()));
    assert_ne!(bare_svg, svg(&mut r, &figure, &figure_series_with_parent()));
    let pdf = |r: &mut Renderer, config: &Config, series: &[SeriesConfig]| {
        r.export_pdf_blocking(
            crate::ExportSource::chart(&Chart::new(config.clone()), series),
            crate::ExportOptions::document(1.0),
        )
        .unwrap()
    };
    assert_eq!(
        pdf(&mut r, &figure, &figure_series()),
        pdf(&mut r, &hidden, &figure_series())
    );
    drop(fonts);
}

// #1062: whether the parent is bare follows the series. A registered chart
// whose series start or stop drawing in the parent redraws its chrome, and
// so does a held view given other series, each frame byte-identical to a
// fresh render. The stored document never changes.
#[test]
fn a_bare_parent_follows_its_series() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let figure = figure();
    let bare = fresh_frame_with(&figure, figure_series());
    let written = fresh_frame_with(&figure, figure_series_with_parent());
    assert!(bare != written);

    let mut r = renderer();
    let id = r.register_chart(figure.clone(), figure_series()).unwrap();
    let mut view = r
        .create_chart_view(
            &Chart::new(figure.clone()),
            figure.chart_area.0,
            crate::ViewOptions::new(),
        )
        .unwrap();
    assert!(frame_with_view(&mut r, id, &mut view) == bare);
    r.set_chart_series(id, figure_series_with_parent()).unwrap();
    assert!(frame_with_view(&mut r, id, &mut view) == written);
    r.set_chart_series(id, figure_series()).unwrap();
    assert!(frame_with_view(&mut r, id, &mut view) == bare);
    assert_eq!(r.chart_config(id).unwrap(), &figure);

    let chart = Chart::new(figure.clone());
    let mut held = r
        .create_chart_view(&chart, figure.chart_area.0, crate::ViewOptions::new())
        .unwrap();
    assert!(held_frame(&mut r, &figure, &figure_series(), Some(&mut held)) == bare);
    assert!(
        held_frame(
            &mut r,
            &figure,
            &figure_series_with_parent(),
            Some(&mut held)
        ) == written
    );
    assert!(held_frame(&mut r, &figure, &figure_series(), Some(&mut held)) == bare);
    drop(fonts);
}

// #1062: a bare parent is hit as it is drawn. No point of the document hits
// its axes, tick labels, axis titles or data area (so its plot is neither
// selected nor dragged), while its title and the subplots' frames and
// elements still are. With a series drawing in the parent they are hit
// again. The parent's data area and margins do not move.
#[test]
fn a_bare_parent_is_hit_as_it_is_drawn() {
    let fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let figure = figure();
    let r = renderer();
    let view = r
        .create_chart_view(
            &Chart::new(figure.clone()),
            figure.chart_area.0,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let map = HitMap::for_active_layer(&figure);
    let hits = |series: &[SeriesConfig]| {
        let mut names = std::collections::BTreeSet::new();
        for y in (0..240).step_by(3) {
            for x in (0..320).step_by(3) {
                if let Some(crate::annotation::LayerHit::Element(id)) =
                    view.hit_test_active_layer(&figure, series, &map, [x as f32, y as f32])
                {
                    names.insert(map.get(id).unwrap().element_id());
                }
            }
        }
        names
    };
    let bare = hits(&figure_series());
    let written = hits(&figure_series_with_parent());
    drop(fonts);
    let parent_plot = |name: &String| {
        name == "data_area" || name.starts_with("axis_") || name.starts_with("axis_label")
    };
    assert!(
        written.iter().any(parent_plot),
        "the parent as written has no hit chrome: {written:?}"
    );
    assert!(
        !bare.iter().any(parent_plot),
        "a bare parent's chrome is hit: {bare:?}"
    );
    assert!(bare.contains("chart_title"), "{bare:?}");
    for subplot in ["subplot_0:frame", "subplot_1:frame"] {
        assert!(bare.contains(subplot), "{subplot} not hit: {bare:?}");
    }
    let drawn = figure.clone().into_bare_frame();
    assert_eq!(drawn.data_area().unwrap(), figure.data_area().unwrap());
    assert_eq!(drawn.margins(), figure.margins());
}
