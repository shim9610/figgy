//! Every stroke of a vector export scales with the export (#860, #861):
//! the SVG of a document at 384 dpi (scale 4) holds the same strokes as at
//! half that scale, each `stroke-width` and every `stroke-dasharray` entry
//! twice as long. The pair is above 1x because the writer raises a width
//! under one output pixel to one (a hairline): at 2x every stroke of half a
//! logical pixel or more is drawn at its width, so a stroke one pixel wide
//! there is a width the emitter left at one pixel (#860), which no scene
//! draws on purpose. 4x, not 600 dpi (6.25x): the export of a 1000 x 800
//! scene at 6.25x does not fit in WARP's memory (dx12 CI).
//!
//! The vector writer and the raster share one placement pass per part (the
//! model's emitters), so a pixel constant an emitter forgot to scale shows
//! here; the decoration oracle's I5 compares the rasters at 1x and 2x ink
//! by ink.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/playground_scenes.rs"]
mod scenes;
#[path = "support/gpu.rs"]
mod test_gpu;

use renderer::line::LineStylePreset;
use renderer::text::RichText;
use renderer::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, ArrowStyle, BoxStyle, Chart, Color,
    ExportOptions, Renderer, ShapeStyle,
};
use scenes::SceneKind;
use test_gpu::BlockOn as _;

/// 384 dpi over the 96 dpi of a logical pixel.
const PRINT: f32 = 4.0;
/// The scale `PRINT` is compared with: 192 dpi.
const HALF: f32 = PRINT / 2.0;

/// The Cartesian scenes whose chrome and annotations hold every kind of
/// stroke the model emits: a legend, dashed reference lines and shapes,
/// category group brackets, the polar, ternary, parallel and 3D chrome,
/// a colourbar, broken axes, subplots, DataLess series and a size legend.
const KINDS: [SceneKind; 14] = [
    SceneKind::Lines,
    SceneKind::Scatter,
    SceneKind::Annotations,
    SceneKind::Categorical,
    SceneKind::BoxPlot,
    SceneKind::Polar,
    SceneKind::Ternary,
    SceneKind::Parallel,
    SceneKind::Quiver3d,
    SceneKind::Surface,
    SceneKind::BrokenAxes,
    SceneKind::Subplots,
    SceneKind::EnergyLevels,
    SceneKind::Feynman,
];

/// One stroked element of an SVG: its width and dash pattern.
#[derive(Debug)]
struct Stroke {
    width: f32,
    dash: Vec<f32>,
    tag: String,
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let rest = &tag[at..];
    Some(&rest[..rest.find('"')?])
}

fn numbers(text: &str) -> Vec<f32> {
    text.split([' ', ','])
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().expect("a number"))
        .collect()
}

/// The stroked elements of `svg`, in document order.
fn strokes(svg: &str) -> Vec<Stroke> {
    svg.split('<')
        .filter_map(|tag| {
            let width = attribute(tag, "stroke-width")?.parse().ok()?;
            let dash = attribute(tag, "stroke-dasharray").map_or_else(Vec::new, numbers);
            let tag = tag.split_whitespace().next().unwrap_or("").to_string();
            Some(Stroke { width, dash, tag })
        })
        .collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.02 + 2e-3 * b.abs()
}

/// `half` and `print` are the same strokes, `print` twice as wide and as
/// long; every difference is listed.
fn assert_scaled(name: &str, half: &str, print: &str) {
    let (half, print) = (strokes(half), strokes(print));
    assert!(!half.is_empty(), "{name}: no stroke");
    assert_eq!(
        half.len(),
        print.len(),
        "{name}: {} strokes at {HALF}x, {} at {PRINT}x",
        half.len(),
        print.len()
    );
    let mut wrong = Vec::new();
    for (i, (a, b)) in half.iter().zip(&print).enumerate() {
        // One pixel at `HALF` is half a logical pixel: a pixel constant the
        // emitter did not scale, or a hairline no scene draws.
        let width = a.width > 1.0 + 1e-3 && close(b.width, a.width * 2.0);
        let dash = a.dash.len() == b.dash.len()
            && a.dash.iter().zip(&b.dash).all(|(x, y)| close(*y, x * 2.0));
        if !(width && dash) {
            wrong.push(format!(
                "#{i} <{}> {a:?} at {HALF}x, {b:?} at {PRINT}x",
                a.tag
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{name}: {} of {} strokes do not scale:\n{}",
        wrong.len(),
        half.len(),
        wrong.join("\n")
    );
}

fn export(r: &mut Renderer, scene: &scenes::CartesianScene, chart: &Chart, scale: f32) -> String {
    scenes::export_scene(r, chart, &scene.series, &scene.monotonic, |r, source| {
        r.export_svg(source, ExportOptions::document(scale))
            .block_on()
    })
    .expect("SVG export")
}

#[test]
fn every_stroke_of_a_print_export_scales() {
    let mut r = harness::headless_renderer();
    for kind in KINDS {
        let scene = scenes::build(&mut r, kind, 1_000).expect("scene");
        let chart = Chart::new(scene.config.clone());
        let half = export(&mut r, &scene, &chart, HALF);
        let print = export(&mut r, &scene, &chart, PRINT);
        if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
            std::fs::write(format!("{dir}/{}_{HALF}.svg", kind.label()), &half).unwrap();
            std::fs::write(format!("{dir}/{}_{PRINT}.svg", kind.label()), &print).unwrap();
        }
        assert_scaled(kind.label(), &half, &print);
    }
}

/// Every annotation stroke the layer draws, dashed: reference lines, an
/// arrow and its heads, a text box frame and the three shapes' borders.
#[test]
fn every_annotation_dash_of_a_print_export_scales() {
    let mut r = harness::headless_renderer();
    let scene = scenes::build(&mut r, SceneKind::Lines, 1_000).expect("scene");
    let red = Color::from_rgb8(200, 40, 40);
    let line = |preset| {
        AnnotationLineStyle::new()
            .with_color(red)
            .with_width(1.3)
            .with_style(preset)
    };
    let shape = |preset| {
        ShapeStyle::new()
            .with_border(line(preset))
            .with_below(false)
    };
    let mut config = scene.config.clone();
    config.annotations.items = vec![
        Annotation::new(AnnotationKind::ReferenceLine {
            axis: renderer::AnnotationAxis::X,
            value: (config.bottom_x.min + config.bottom_x.max) * 0.5,
            style: line(LineStylePreset::Dash),
            label: Some(RichText::plain("mid", red, 12.0, "")),
            below: false,
        }),
        Annotation::new(AnnotationKind::Arrow {
            from: Anchor::Ratio { x: 0.2, y: 0.2 },
            to: Anchor::Ratio { x: 0.4, y: 0.4 },
            style: ArrowStyle::new().with_line(line(LineStylePreset::DashDot)),
            text: Some(RichText::plain("arrow", red, 12.0, "")),
        }),
        Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Ratio { x: 0.6, y: 0.2 },
            text: RichText::plain("boxed", Color::BLACK, 12.0, ""),
            box_style: Some(BoxStyle::default()),
            align: Default::default(),
            angle_degrees: None,
        }),
        Annotation::new(AnnotationKind::Rect {
            from: Anchor::Ratio { x: 0.1, y: 0.6 },
            to: Anchor::Ratio { x: 0.3, y: 0.8 },
            style: shape(LineStylePreset::Dash),
        }),
        Annotation::new(AnnotationKind::Ellipse {
            from: Anchor::Ratio { x: 0.4, y: 0.6 },
            to: Anchor::Ratio { x: 0.6, y: 0.8 },
            style: shape(LineStylePreset::Dot),
        }),
        Annotation::new(AnnotationKind::Polygon {
            vertices: vec![
                Anchor::Ratio { x: 0.7, y: 0.6 },
                Anchor::Ratio { x: 0.9, y: 0.6 },
                Anchor::Ratio { x: 0.8, y: 0.8 },
            ],
            style: shape(LineStylePreset::DashDot),
        }),
    ];
    let chart = Chart::new(config);
    let half = export(&mut r, &scene, &chart, HALF);
    let print = export(&mut r, &scene, &chart, PRINT);
    let dashed = strokes(&half).iter().filter(|s| !s.dash.is_empty()).count();
    assert!(dashed >= 5, "{dashed} dashed strokes");
    assert_scaled("annotations", &half, &print);
}
