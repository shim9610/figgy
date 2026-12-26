//! Radial slices as vector data marks (#792).
//!
//! - A flat chart (the Flat material, level, without depth, shadow or
//!   rounded corners) is written as paths: each slice's footprint in its
//!   colour, its fill pattern and its outline bands, and the file's picture
//!   is the PNG export's at 1x and 2x, in SVG and PDF: a pie with a gap, an
//!   exploded and a selected slice, a donut with a pattern, a whole ring and
//!   a sunburst's rings.
//! - The stepped export writes the same document at once, with no image to
//!   wait for.
//! - A chart that is not flat is refused with the documented error, never
//!   rasterized.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_raster.rs"]
mod pdf_raster;
#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/svg_raster.rs"]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, gpu};

use renderer::{
    Color, ExportOptions, FiggyError, FillPattern, FillPatternKind, Material, RadialChart,
    RadialInteraction, RadialKind, RadialLabels, RadialOutline, RadialSlice, RadialStyle,
    RadialTarget, VectorData, VectorDocument, VectorExportStep,
};

const SIZE: (u32, u32) = (320, 260);

fn marks(scale: f32) -> ExportOptions {
    ExportOptions::document(scale).with_vector_data(VectorData::Marks)
}

fn host() -> harness::RadialHost {
    harness::RadialHost::with_format(gpu(), wgpu::TextureFormat::Rgba8Unorm).unwrap()
}

fn slices() -> Vec<RadialSlice> {
    vec![
        RadialSlice::new("A", 30.0, Color::new(0.85, 0.2, 0.2, 1.0)),
        RadialSlice::new("B", 45.0, Color::new(0.2, 0.35, 0.85, 1.0)),
        RadialSlice::new("C", 15.0, Color::new(0.2, 0.7, 0.3, 1.0)),
        RadialSlice::new("D", 60.0, Color::new(0.95, 0.75, 0.1, 1.0)),
    ]
}

/// The flat look: the sunburst preset, white outlines along every edge.
fn flat() -> RadialStyle {
    RadialStyle::sunburst()
}

fn chart(style: RadialStyle) -> RadialChart {
    RadialChart::new()
        .with_labels(RadialLabels::None)
        .with_slices(slices())
        .with_style(style)
}

fn assert_written_as_drawn(r: &mut harness::RadialHost, chart: &RadialChart, name: &str) {
    for scale in SCALES {
        let mut radial = r.radial_with(chart);
        let text = radial
            .export_svg(SIZE, marks(scale))
            .block_on()
            .expect("SVG export");
        let pdf = radial
            .export_pdf_blocking(SIZE, marks(scale))
            .expect("PDF export");
        let drawn = radial
            .export_rgba(SIZE, ExportOptions::document(scale))
            .block_on()
            .expect("PNG export");
        if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
            std::fs::write(format!("{dir}/{name}_{scale}.svg"), &text).unwrap();
            std::fs::write(format!("{dir}/{name}_{scale}.pdf"), &pdf).unwrap();
            std::fs::write(
                format!("{dir}/{name}_{scale}.png"),
                renderer::encode_png(&drawn).unwrap(),
            )
            .unwrap();
        }
        assert_eq!(
            text.matches("<image").count(),
            0,
            "{name} at {scale}x: a marks export embeds no image"
        );
        // The stepped export writes the same document, with no image.
        match radial
            .begin_export_svg(SIZE, marks(scale))
            .expect("stepped SVG")
        {
            VectorExportStep::Done(VectorDocument::Svg(stepped)) => assert_eq!(
                stepped, text,
                "{name} at {scale}x: the stepped export writes the same SVG"
            ),
            _ => panic!("{name}: a marks export finishes at once, as SVG"),
        }
        let reach = scale.ceil() as u32 + 1;
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            reach,
            8,
            &format!("{name} at {scale}x"),
        );
        let file = pdf_structure::read(&pdf);
        assert!(
            file.images.is_empty(),
            "{name} at {scale}x: the PDF embeds no image"
        );
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::rasterize(&file, (drawn.width, drawn.height)),
            reach,
            8,
            &format!("{name} at {scale}x, PDF"),
        );
    }
}

#[test]
fn flat_slices_are_written_as_the_png_draws_them() {
    let mut r = host();
    // A pie with a gap, an exploded slice and a selected one (its
    // emphasis brightens it and inks its edges).
    let mut pie = chart(flat().with_gap_degrees(2.0));
    pie.slices[2] = pie.slices[2].clone().with_explode(0.08);
    assert_written_as_drawn(&mut r, &pie, "radial_pie");
    let picked = pie
        .clone()
        .with_interaction(RadialInteraction::default().with_selected(Some(RadialTarget::main(1))));
    assert_written_as_drawn(&mut r, &picked, "radial_pie_picked");

    // A donut without outlines on a dark background, one slice past half
    // a turn, with a dotted pattern and a diagonal one in its own colour.
    let style = flat()
        .with_outline(
            RadialOutline::default()
                .with_rim(false)
                .with_separators(false),
        )
        .with_pattern(Some(
            FillPattern::new(FillPatternKind::Diagonal).with_spacing(7.0),
        ));
    let mut donut = chart(style)
        .with_kind(RadialKind::Donut { inner_radius: 0.5 })
        .with_background(Color::new(0.1, 0.1, 0.12, 1.0));
    donut.slices[3] = donut.slices[3].clone().with_value(400.0);
    donut.slices[0] = donut.slices[0].clone().with_style(Some(
        flat().with_pattern(Some(
            FillPattern::new(FillPatternKind::Dots)
                .with_spacing(6.0)
                .with_line_width(2.5)
                .with_color(Some(Color::new(1.0, 1.0, 1.0, 0.8))),
        )),
    ));
    assert_written_as_drawn(&mut r, &donut, "radial_donut");

    // A whole ring: one slice, outlined along both rims. The file's band is
    // one width all round; the frame's narrows towards 1/√2 of it on
    // diagonals (`flat_pixel` inks a pixel whose neighbour that far along x
    // or y leaves the slice), under a pixel at this width.
    let ring = RadialChart::new()
        .with_labels(RadialLabels::None)
        .with_kind(RadialKind::Donut { inner_radius: 0.4 })
        .with_slices(vec![RadialSlice::new(
            "all",
            1.0,
            Color::new(0.3, 0.5, 0.7, 1.0),
        )])
        .with_style(
            flat().with_outline(
                RadialOutline::default()
                    .with_rim(true)
                    .with_width(2.0)
                    .with_color(Color::new(0.1, 0.1, 0.1, 1.0)),
            ),
        );
    assert_written_as_drawn(&mut r, &ring, "radial_ring");

    // A sunburst: two rings of children under the main slices.
    let mut sunburst = chart(flat());
    for (k, slice) in sunburst.slices.iter_mut().enumerate() {
        let base = slice.color;
        *slice = slice.clone().with_children(
            (0..k + 1)
                .map(|c| {
                    let shade = 0.15 * c as f32;
                    RadialSlice::new(
                        format!("{k}.{c}"),
                        1.0 + c as f64,
                        Color::new(
                            (base.r + shade).min(1.0),
                            (base.g + shade).min(1.0),
                            (base.b + shade).min(1.0),
                            1.0,
                        ),
                    )
                })
                .collect(),
        );
    }
    assert_written_as_drawn(&mut r, &sunburst, "radial_sunburst");
}

/// A chart whose slices are not flat is refused with the documented error
/// (its series id empty: a radial chart has no series), whole and in steps,
/// in SVG and PDF; its image export is unchanged.
#[test]
fn slices_that_are_not_flat_are_refused() {
    let mut r = host();
    let refused = |e: &FiggyError| matches!(e, FiggyError::VectorDataUnsupported { series_id, .. } if series_id.is_empty());
    for (style, name) in [
        (flat().with_material(Material::Ceramic), "lit material"),
        (flat().with_tilt_degrees(30.0), "tilt"),
        (flat().with_depth(0.1), "depth"),
        (flat().with_shadow(true), "shadow"),
        (flat().with_outer_corner(0.05), "rounded corners"),
    ] {
        let c = chart(style);
        let mut radial = r.radial_with(&c);
        let svg = radial.export_svg(SIZE, marks(1.0)).block_on();
        assert!(
            svg.as_ref().is_err_and(refused),
            "{name}, SVG: {:?}",
            svg.err()
        );
        let pdf = radial.export_pdf(SIZE, marks(1.0)).block_on();
        assert!(
            pdf.as_ref().is_err_and(refused),
            "{name}, PDF: {:?}",
            pdf.err()
        );
        let stepped = radial.begin_export_pdf(SIZE, marks(1.0));
        assert!(stepped.as_ref().is_err_and(refused), "{name}, stepped");
        radial
            .export_svg(SIZE, ExportOptions::document(1.0))
            .block_on()
            .expect("the image export");
    }
}
