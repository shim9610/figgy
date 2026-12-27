//! Render first, edit exactly one SSOT property, then inspect the FIRST updated
//! frame and the work needed to produce it. The pixel oracle is a fresh renderer
//! with the final state, never an invalidation predicate from the implementation.
use super::*;
use crate::annotation::{Anchor, Annotation, AnnotationAxis, AnnotationKind};
use crate::config::{AxisScale, DrawStyle, LogTickPolicy, TickVisibility};
use crate::gpu_memory::GpuResourceKind;
use crate::layout::Side;
use crate::text::RichText;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Work {
    Prefix,
    Packed,
    Replay,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pixels {
    /// The first updated frame must differ from the frame before the edit.
    Changed,
    /// The first updated frame must be byte-identical to the frame before.
    Unchanged,
    /// Either; the edit's visible effect depends on the host's font set.
    Any,
}
/// One single-property edit and the work it is allowed to cause. `work` is the
/// data-side classification (and the `view` revision: everything but `Prefix`
/// changes the data transform or area); `raster` is whether the CPU axis
/// chrome must be rasterized again (the `raster` revision); `annotation` is
/// whether the annotation layer's own rasters must be redone (the
/// `annotation` revision, `annotations.items` only); `differs` is whether the
/// config changed at all (the `desired` and `config` revisions).
struct Edit {
    name: &'static str,
    apply: fn(&mut Config),
    work: Work,
    differs: bool,
    raster: bool,
    annotation: bool,
    pixels: Pixels,
    /// Whether the nonresident stream pass accepts the edited chart at all.
    /// A rejected combination is a contract of its own and is not a
    /// first-frame case there.
    streams: bool,
}

fn edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    macro_rules! edit {
        ($path:ident $(.$field:ident)*, $value:expr, $work:ident) => {
            cases.push(Edit { name: stringify!($path $(.$field)*),
                apply: |c| c.$path $(.$field)* = $value,
                work: Work::$work, differs: true, raster: true, annotation: false,
                pixels: Pixels::Changed, streams: true });
        };
    }
    // The plot fill (#203) is the grid raster's first part.
    edit!(
        plot_background,
        Some(crate::Color::from_rgb8(240, 244, 250)),
        Prefix
    );
    // The chart fill (#265) is the grid raster's first part too.
    edit!(
        background,
        Some(crate::Color::from_rgb8(250, 246, 236)),
        Prefix
    );
    // Markers drawn whole past the plot edge (#895): the data transforms'
    // marker windows and the data pass's scissors; no chrome raster. The
    // baseline's markers may not reach the edge, so the pixels may stay.
    // The stream pass refuses it (rule 8).
    cases.push(Edit {
        name: "clip_markers",
        apply: |c| c.clip_markers = Some(false),
        work: Work::Packed,
        differs: true,
        raster: false,
        annotation: false,
        pixels: Pixels::Any,
        streams: false,
    });
    cases.push(Edit {
        name: "identical config",
        apply: |_| {},
        work: Work::Prefix,
        differs: false,
        raster: false,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: true,
    });
    // Layer foundation: each field is an edit of its own layer only. Pixels,
    // the axis raster, data work and the data job must stay exactly as they were.
    cases.push(Edit {
        name: "active_layer",
        apply: |c| {
            c.set_active_layer(crate::LayerRef::Annotations);
        },
        work: Work::Prefix,
        differs: true,
        raster: false,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: true,
    });
    cases.push(Edit {
        name: "annotations.visible",
        apply: |c| c.annotations.visible = false,
        work: Work::Prefix,
        differs: true,
        raster: false,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: true,
    });
    // The family lookup order is registered, installed, then bundled, so
    // naming the bundled face explicitly may or may not pick a different
    // installed copy on a given host; the raster still has to be redone.
    cases.push(Edit {
        name: "bottom_x.label_style.label_font",
        apply: |c| c.bottom_x.label_style.label_font = "Liberation Sans".into(),
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Any,
        streams: true,
    });
    edit!(bottom_x.label_style.significant_digits, 5, Prefix);
    edit!(
        bottom_x.label_style.format,
        crate::format::LabelFormat::Auto(
            crate::format::AutoNumberFormat::DEFAULT.with_uniform_decimals(false)
        ),
        Prefix
    );
    edit!(
        bottom_x.label_style.format,
        crate::format::LabelFormat::Plain(
            crate::format::PlainNumberFormat::new()
                .with_decimals(Some(1))
                .with_trim_zeros(true)
        ),
        Prefix
    );
    macro_rules! grid {
        ($show:ident, $color:ident, $width:ident, $style:ident) => {
            edit!(grid.$show, false, Prefix);
            edit!(grid.$color, Color::new(0.0, 0.8, 0.1, 1.0), Prefix);
            edit!(grid.$width, 3.0, Prefix);
            edit!(grid.$style, LineStylePreset::Dash, Prefix);
        };
    }
    grid!(show_major_x, major_x_color, major_x_width, major_x_style);
    grid!(show_major_y, major_y_color, major_y_width, major_y_style);
    grid!(show_minor_x, minor_x_color, minor_x_width, minor_x_style);
    grid!(show_minor_y, minor_y_color, minor_y_width, minor_y_style);
    macro_rules! axis {
        ($axis:ident) => {
            edit!($axis.major_spacing, 0.3, Prefix);
            edit!($axis.minor_count, 3, Prefix);
            edit!($axis.line_visible, false, Prefix);
            edit!($axis.line_color, Color::new(0.1, 0.8, 0.2, 1.0), Prefix);
            edit!($axis.line_width, 3.0, Prefix);
            edit!($axis.line_style, LineStylePreset::Dash, Prefix);
            edit!($axis.line_offset, 4.0, Prefix);
            edit!($axis.tick, TickVisibility::None, Prefix);
            edit!($axis.minor_tick_length, 6.0, Prefix);
            edit!($axis.label_style.label_visible, false, Prefix);
            edit!(
                $axis.label_style.color,
                Color::new(0.0, 0.5, 0.9, 1.0),
                Prefix
            );
            edit!($axis.label_style.font_size, 12.0, Prefix);
            edit!($axis.label_style.label_offset_x, 4.0, Prefix);
            edit!($axis.label_style.label_offset_y, 4.0, Prefix);
            edit!($axis.label_style.visible, false, Prefix);
            edit!(
                $axis.label_style.format,
                crate::format::LabelFormat::Scientific,
                Prefix
            );
            edit!($axis.title_option.visible, false, Prefix);
            edit!(
                $axis.title_option.text,
                RichText::plain("New", Color::BLACK, 10.0, ""),
                Prefix
            );
            edit!(
                $axis.title_option.text.color,
                Color::new(0.8, 0.0, 0.8, 1.0),
                Prefix
            );
            edit!($axis.title_option.text.font_size, 12.0, Prefix);
            edit!($axis.title_option.offset_x, 4.0, Prefix);
            edit!($axis.title_option.offset_y, 4.0, Prefix);
            edit!($axis.out_margin, 42.0, Packed);
            edit!($axis.major_tick_length, 8.0, Packed);
            // Only the axis line moves; the data area does not.
            edit!($axis.cross_at, Some(0.5), Prefix);
            // The unit (#273) changes what the axis prints and where its
            // ticks fall, not the data: the axis raster is redone.
            edit!(
                $axis.unit,
                Some(crate::config::AxisUnit::new(2.0, 1.0)),
                Prefix
            );
            // A linear axis ignores the log tick policy: the axis raster is
            // redone (its config changed) and draws the same pixels. The
            // log axes of `log_tick_edits` draw new ones.
            cases.push(Edit {
                name: concat!(stringify!($axis), ".log_ticks"),
                apply: |c| c.$axis.log_ticks = LogTickPolicy::Adaptive,
                work: Work::Prefix,
                differs: true,
                raster: true,
                annotation: false,
                pixels: Pixels::Unchanged,
                streams: true,
            });
            // The tick label clearance (#272) is a label style edit: the
            // axis raster is redone. No label of the baseline overlaps a
            // label across or a break mark, so `Keep` draws the same
            // pixels; `label_clearance_edits` drops one.
            cases.push(Edit {
                name: concat!(stringify!($axis), ".label_style.clearance"),
                apply: |c| c.$axis.label_style.clearance = crate::config::LabelClearanceMode::Keep,
                work: Work::Prefix,
                differs: true,
                raster: true,
                annotation: false,
                pixels: Pixels::Unchanged,
                streams: true,
            });
        };
    }
    axis!(bottom_x);
    axis!(left_y);
    axis!(top_x);
    axis!(right_y);
    // A categorical axis on the plain baseline: chrome on the top and right
    // axes, the data range on the bottom and left ones. The stream pass
    // rejects categorical axes, so these are resident only.
    for (name, apply, work) in [
        (
            "top_x.categories (None -> Some)",
            (|c: &mut Config| c.top_x.categories = three_categories()) as fn(&mut Config),
            Work::Prefix,
        ),
        (
            "right_y.categories (None -> Some)",
            |c| c.right_y.categories = three_categories(),
            Work::Prefix,
        ),
        (
            "bottom_x.categories (None -> Some)",
            |c| c.bottom_x.categories = three_categories(),
            Work::Replay,
        ),
        (
            "left_y.categories (None -> Some)",
            |c| c.left_y.categories = three_categories(),
            Work::Replay,
        ),
    ] {
        cases.push(Edit {
            name,
            apply,
            work,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: false,
        });
    }
    // A cut through the drawn line (#200); see `break_edits` for the rest.
    // The stream pass rejects broken axes, so these are resident only.
    for (name, apply) in [
        (
            "bottom_x.breaks (None -> Some)",
            (|c: &mut Config| c.bottom_x.breaks = Some(cut(0.4, 0.55))) as fn(&mut Config),
        ),
        ("left_y.breaks (None -> Some)", |c| {
            c.left_y.breaks = Some(cut(0.45, 0.6))
        }),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Packed,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: false,
        });
    }
    edit!(bottom_x.inverted, true, Replay);
    edit!(left_y.inverted, true, Replay);
    edit!(top_x.inverted, true, Prefix);
    edit!(right_y.inverted, true, Prefix);
    edit!(top_x.min, 0.2, Prefix);
    edit!(top_x.max, 2.0, Prefix);
    edit!(top_x.scale, AxisScale::Logarithmic, Prefix);
    edit!(right_y.min, 0.2, Prefix);
    edit!(right_y.max, 2.0, Prefix);
    edit!(right_y.scale, AxisScale::Logarithmic, Prefix);
    edit!(bottom_x.min, 0.2, Packed);
    edit!(bottom_x.max, 0.8, Packed);
    edit!(left_y.min, 0.2, Packed);
    edit!(left_y.max, 0.8, Packed);
    edit!(bottom_x.max, 2.0, Replay);
    edit!(left_y.max, 2.0, Replay);
    edit!(bottom_x.scale, AxisScale::Logarithmic, Replay);
    edit!(left_y.scale, AxisScale::Logarithmic, Replay);
    edit!(chart_title.visible, false, Prefix);
    edit!(
        chart_title.text,
        RichText::plain("Changed title", Color::BLACK, 12.0, ""),
        Prefix
    );
    edit!(
        chart_title.text.color,
        Color::new(0.1, 0.6, 0.9, 1.0),
        Prefix
    );
    edit!(chart_title.text.font_size, 16.0, Prefix);
    // The math tree of the title (#45): each field of the math nodes is part
    // of the raster key. The baseline title holds `x^2_i` and `\frac{a}{b}`.
    fn math(c: &mut Config, f: fn(&mut crate::text::RichSegment)) {
        c.chart_title.text.segments.iter_mut().for_each(f);
        assert_eq!(c.chart_title.text.validate_math(), Ok(()));
    }
    cases.push(Edit {
        name: "chart_title.text math_node.kind",
        apply: |c| {
            math(c, |s| {
                if let Some(n) = &mut s.math_node
                    && matches!(n.kind, crate::text::MathKind::Frac(_))
                {
                    n.kind = crate::text::MathKind::Binom(crate::text::FracStyle::Auto);
                }
            })
        },
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: true,
    });
    cases.push(Edit {
        name: "chart_title.text math_parent.slot",
        apply: |c| {
            // The superscript becomes a second subscript.
            math(c, |s| {
                if s.text == '2'
                    && let Some(p) = &mut s.math_parent
                {
                    p.slot = 2;
                }
            })
        },
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: true,
    });
    cases.push(Edit {
        name: "chart_title.text math slot child text",
        apply: |c| {
            math(c, |s| {
                if s.text == 'b' && s.math_parent.is_some() {
                    s.text = 'c';
                }
            })
        },
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: true,
    });
    cases.push(Edit {
        // A valid renumbering is a different document with the same layout.
        name: "chart_title.text math ids renumbered",
        apply: |c| {
            math(c, |s| {
                if let Some(n) = &mut s.math_node {
                    n.id += 10;
                }
                if let Some(p) = &mut s.math_parent {
                    p.id += 10;
                }
            })
        },
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: true,
    });
    edit!(chart_title.offset_x, 8.0, Prefix);
    edit!(chart_title.offset_y, 4.0, Prefix);
    edit!(chart_title.top_margin, 30.0, Packed);
    edit!(legend.visible, false, Prefix);
    edit!(legend.offset_x, 8.0, Prefix);
    edit!(legend.offset_y, 8.0, Prefix);
    edit!(legend.padding, 14.0, Prefix);
    edit!(legend.bg_color, Color::new(0.5, 0.8, 0.5, 1.0), Prefix);
    edit!(legend.border_color, Color::new(0.9, 0.1, 0.8, 1.0), Prefix);
    edit!(
        legend.content,
        RichText::plain("Changed legend", Color::BLACK, 10.0, ""),
        Prefix
    );
    edit!(legend.content.color, Color::new(0.9, 0.1, 0.8, 1.0), Prefix);
    edit!(
        legend.corner,
        crate::legend::LegendCorner::BottomRight,
        Prefix
    );
    // ChartArea is a tuple struct, so use explicit single-field edits.
    for (name, apply) in [
        (
            "chart_area.x",
            (|c: &mut Config| c.chart_area.0.x = 8) as fn(&mut Config),
        ),
        ("chart_area.y", |c| c.chart_area.0.y = 8),
        ("chart_area.width", |c| c.chart_area.0.width = 300),
        ("chart_area.height", |c| c.chart_area.0.height = 220),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Packed,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: true,
        });
    }
    edit!(draw_style, DrawStyle::Sketch(Default::default()), Replay);
    // The stream pass rejects Milkyway line series outright (arc-driven star
    // chains, `validate_stream_series`), and draws no primitive at all for a
    // Line series in the constellation style (`constellation_supports`), so
    // neither style has a stream first frame to compare: resident-only cases.
    cases.push(Edit {
        name: "draw_style (Milkyway)",
        apply: |c| c.draw_style = DrawStyle::Milkyway(Default::default()),
        work: Work::Replay,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    });
    // The polar coordinate system moves every sample and redraws the grid
    // as rings and spokes; the stream pass rejects polar charts, so there is
    // no stream first frame to compare.
    cases.push(Edit {
        name: "polar (None -> Some)",
        apply: |c| c.set_polar(Some(crate::PolarOptions::default())),
        work: Work::Replay,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    });
    cases.push(Edit {
        name: "draw_style (Constellation)",
        apply: |c| c.draw_style = DrawStyle::Constellation(Default::default()),
        work: Work::Replay,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    });
    // How category bars share a slot: the baseline has no category bar
    // series, so the bodies, the chrome and the data area all stay.
    cases.push(Edit {
        name: "bar_groups (None -> Some)",
        apply: |c| c.set_bar_groups(Some(crate::data_config::BarGroups::default())),
        work: Work::Prefix,
        differs: true,
        raster: false,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: true,
    });
    // A line offset group moves its members into panels of their own: a
    // relayout like adding an overlay, so the view and the raster follow.
    // The one member is the stack's first, unshifted, so the frame is the
    // same picture; the stream pass rejects line offsets (rule 8).
    cases.push(Edit {
        name: "line_offsets (None -> Some)",
        apply: |c| {
            c.line_offsets = Some(
                crate::data_config::LineOffsets::new()
                    .with_series(vec!["s".into()])
                    .with_step_y(0.5)
                    .with_step_x(0.25),
            )
        },
        work: Work::Packed,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: false,
    });
    // Adding a colourbar reserves its band, so the data area moves.
    cases.push(Edit {
        name: "colorbar (None -> Some)",
        apply: |c| c.colorbar = Some(crate::default::default_colorbar_options()),
        work: Work::Packed,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: true,
    });
    // A size legend (#798) is decoration: the raster is redone and the data
    // stays. The baseline names a series without a size map, so the legend
    // draws nothing; tests/size_legend_render.rs draws one. Streamed
    // charts refuse it (rule 8).
    cases.push(Edit {
        name: "size_legend (None -> Some)",
        apply: |c| c.size_legend = Some(crate::size_legend::SizeLegend::new("a")),
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: false,
    });
    cases
}

/// Three categories, for the categorical axis edits.
fn three_categories() -> Option<std::sync::Arc<[crate::config::Category]>> {
    Some(
        vec![
            crate::config::Category::new("a", "Alpha"),
            crate::config::Category::new("b", "Beta"),
            crate::config::Category::new("c", "Gamma"),
        ]
        .into(),
    )
}

/// The baseline with categorical top and bottom axes (three categories
/// each). The stream pass rejects categorical axes, so every case here is
/// resident only.
fn baseline_with_categories() -> Config {
    let mut c = baseline();
    c.top_x.categories = three_categories();
    c.bottom_x.categories = three_categories();
    c
}

/// Every field of `AxisOptions::categories`, one edit each. A label is tick
/// text (raster only); an id is drawn nowhere, but it is part of the axis the
/// raster key compares, so the raster is redone with unchanged pixels; the
/// category count is the bottom axis' data range, so it moves the data.
fn category_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    macro_rules! category {
        ($name:literal, $apply:expr, $work:ident, $pixels:ident) => {
            cases.push(Edit {
                name: $name,
                apply: $apply,
                work: Work::$work,
                differs: true,
                raster: true,
                annotation: false,
                pixels: Pixels::$pixels,
                streams: false,
            });
        };
    }
    category!(
        "top_x.categories[1].label",
        |c| std::sync::Arc::make_mut(c.top_x.categories.as_mut().unwrap())[1].label =
            "Changed".into(),
        Prefix,
        Changed
    );
    category!(
        "top_x.categories[1].id",
        |c| std::sync::Arc::make_mut(c.top_x.categories.as_mut().unwrap())[1].id = "changed".into(),
        Prefix,
        Unchanged
    );
    category!(
        "top_x.categories (one more)",
        |c| {
            let categories = c.top_x.categories.as_mut().unwrap();
            *categories = categories
                .iter()
                .cloned()
                .chain([crate::config::Category::new("d", "Delta")])
                .collect();
        },
        Prefix,
        Changed
    );
    category!(
        "top_x.categories (Some -> None)",
        |c| c.top_x.categories = None,
        Prefix,
        Changed
    );
    // The window (#205) is the range of a categorical axis: the bottom one
    // maps data like `bottom_x.min`, the top one draws chrome only.
    category!(
        "bottom_x.category_window",
        |c| c.bottom_x.category_window = Some([0.5, 2.5]),
        Packed,
        Changed
    );
    category!(
        "top_x.category_window",
        |c| c.top_x.category_window = Some([0.5, 2.5]),
        Prefix,
        Changed
    );
    // Row striping (#357): chrome under the grid, drawn on a categorical
    // bottom or left axis only, so a top axis' bands redo the raster with
    // unchanged pixels.
    category!(
        "bottom_x.category_bands",
        |c| {
            c.bottom_x.category_bands = Some(
                crate::config::CategoryBands::new(crate::Color::from_rgb8(200, 210, 230))
                    .with_every(crate::config::CategoryBandEvery::Alternate),
            )
        },
        Prefix,
        Changed
    );
    category!(
        "top_x.category_bands",
        |c| {
            c.top_x.category_bands = Some(
                crate::config::CategoryBands::new(crate::Color::from_rgb8(200, 210, 230))
                    .with_every(crate::config::CategoryBandEvery::Alternate),
            )
        },
        Prefix,
        Unchanged
    );
    category!(
        "bottom_x.categories[1].label",
        |c| std::sync::Arc::make_mut(c.bottom_x.categories.as_mut().unwrap())[1].label =
            "Changed".into(),
        Prefix,
        Changed
    );
    category!(
        "bottom_x.categories[1].id",
        |c| std::sync::Arc::make_mut(c.bottom_x.categories.as_mut().unwrap())[1].id =
            "changed".into(),
        Prefix,
        Unchanged
    );
    category!(
        "bottom_x.categories (one more)",
        |c| {
            let categories = c.bottom_x.categories.as_mut().unwrap();
            *categories = categories
                .iter()
                .cloned()
                .chain([crate::config::Category::new("d", "Delta")])
                .collect();
        },
        Replay,
        Changed
    );
    category!(
        "bottom_x.categories (Some -> None)",
        |c| c.bottom_x.categories = None,
        Replay,
        Changed
    );
    // A rich tick label and the group headers (#203) are tick chrome.
    category!(
        "bottom_x.categories[1].rich_label (None -> Some)",
        |c| std::sync::Arc::make_mut(c.bottom_x.categories.as_mut().unwrap())[1].rich_label = Some(
            crate::text::RichText::plain("B₂", crate::Color::BLACK, 12.0, "")
        ),
        Prefix,
        Changed
    );
    // A category's own label offset (#309) is tick chrome: it refreshes the
    // raster, and a straight axis does not draw it (the polar walk does,
    // `tests/polar_category_labels.rs`).
    category!(
        "bottom_x.categories[1].label_offset",
        |c| std::sync::Arc::make_mut(c.bottom_x.categories.as_mut().unwrap())[1].label_offset =
            [6.0, -2.0],
        Prefix,
        Unchanged
    );
    category!(
        "bottom_x.category_groups (None -> Some)",
        |c| c.bottom_x.category_groups = Some(crate::config::CategoryGroups::new(vec![
            crate::config::CategoryGroup::new(
                crate::text::RichText::plain("Group", crate::Color::BLACK, 12.0, ""),
                "a",
                "b"
            )
            .with_bracket(true)
        ])),
        Prefix,
        Changed
    );
    // `min` / `max` are ignored on a categorical axis: a written range is
    // configuration only.
    category!(
        "bottom_x.max (categorical)",
        |c| c.bottom_x.max = 2.0,
        Prefix,
        Unchanged
    );
    cases
}

/// Colourbar edits run against a baseline that already has one. The band
/// (`gap_px + thickness_px + axis.out_margin + axis.major_tick_length` on its
/// side, when visible) is part of the data area, so those fields are geometry
/// edits; everything else on the bar is axis chrome.
fn colorbar_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    macro_rules! bar {
        ($($field:ident).+, $value:expr, $work:ident, $pixels:ident) => {
            cases.push(Edit {
                name: concat!("colorbar.", stringify!($($field).+)),
                apply: |c| c.colorbar.as_mut().unwrap().$($field).+ = $value,
                work: Work::$work,
                differs: true,
                raster: true,
                annotation: false,
                pixels: Pixels::$pixels,
                streams: true,
            });
        };
    }
    cases.push(Edit {
        name: "colorbar (Some -> None)",
        apply: |c| c.colorbar = None,
        work: Work::Packed,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: true,
    });
    bar!(visible, false, Packed, Changed);
    bar!(side, Side::Left, Packed, Changed);
    bar!(thickness_px, 30.0, Packed, Changed);
    bar!(gap_px, 10.0, Packed, Changed);
    bar!(axis.out_margin, 42.0, Packed, Changed);
    bar!(axis.major_tick_length, 8.0, Packed, Changed);
    bar!(length_frac, 0.5, Prefix, Changed);
    bar!(align, crate::config::BarAlign::Start, Prefix, Changed);
    bar!(offset_x, 4.0, Prefix, Changed);
    bar!(offset_y, 4.0, Prefix, Changed);
    bar!(colormap, crate::ColorMap::Magma, Prefix, Changed);
    // Only field cells wear `nan_color`; an XY chart's strip never shows it.
    bar!(nan_color, Color::new(1.0, 0.0, 1.0, 1.0), Prefix, Unchanged);
    bar!(
        border_color,
        Color::new(0.9, 0.1, 0.1, 1.0),
        Prefix,
        Changed
    );
    bar!(border_width, 3.0, Prefix, Changed);
    bar!(axis.min, 0.2, Prefix, Changed);
    bar!(axis.max, 2.0, Prefix, Changed);
    bar!(axis.scale, AxisScale::Logarithmic, Prefix, Changed);
    bar!(axis.inverted, true, Prefix, Changed);
    bar!(axis.major_spacing, 0.3, Prefix, Changed);
    bar!(axis.minor_count, 1, Prefix, Any);
    bar!(axis.tick, TickVisibility::None, Prefix, Any);
    bar!(axis.minor_tick_length, 6.0, Prefix, Any);
    bar!(axis.line_visible, true, Prefix, Changed);
    bar!(axis.line_color, Color::new(0.1, 0.8, 0.2, 1.0), Prefix, Any);
    bar!(axis.line_width, 3.0, Prefix, Any);
    bar!(axis.line_style, LineStylePreset::Dash, Prefix, Any);
    bar!(axis.line_offset, 4.0, Prefix, Any);
    bar!(axis.label_style.label_visible, false, Prefix, Changed);
    bar!(axis.label_style.visible, false, Prefix, Changed);
    bar!(
        axis.label_style.color,
        Color::new(0.0, 0.5, 0.9, 1.0),
        Prefix,
        Changed
    );
    bar!(axis.label_style.font_size, 12.0, Prefix, Changed);
    bar!(
        axis.label_style.label_font,
        "Liberation Sans".into(),
        Prefix,
        Any
    );
    bar!(axis.label_style.label_offset_x, 4.0, Prefix, Changed);
    bar!(axis.label_style.label_offset_y, 4.0, Prefix, Changed);
    bar!(
        axis.label_style.format,
        crate::format::LabelFormat::Scientific,
        Prefix,
        Changed
    );
    bar!(axis.label_style.significant_digits, 5, Prefix, Changed);
    bar!(axis.title_option.visible, true, Prefix, Changed);
    // The baseline already titles the bar "Z" (hidden), so edit to a new string.
    bar!(
        axis.title_option.text,
        RichText::plain("Zed", Color::BLACK, 10.0, ""),
        Prefix,
        Any
    );
    bar!(axis.title_option.offset_x, 4.0, Prefix, Any);
    bar!(axis.title_option.offset_y, 4.0, Prefix, Any);
    // The baseline bar is linear, which ignores the log tick policy.
    bar!(axis.log_ticks, LogTickPolicy::Adaptive, Prefix, Unchanged);
    // The colour ramp stays on the data; the labels print the unit (#273).
    bar!(
        axis.unit,
        Some(crate::config::AxisUnit::new(2.0, 1.0)),
        Prefix,
        Changed
    );
    cases
}

/// The colourbar baseline with logarithmic top, right and colourbar axes
/// over 0.1..1, whose decade ladder labels 0.1 and 1 only: the adaptive
/// policy draws the 1-2-5 ladder there, a chrome edit of each axis (#42).
fn baseline_with_log_axes() -> Config {
    let mut c = baseline_with_colorbar();
    let bar = c.colorbar.as_mut().unwrap();
    for axis in [&mut c.top_x, &mut c.right_y, &mut bar.axis] {
        axis.scale = AxisScale::Logarithmic;
        axis.major_spacing = 1.0;
        axis.minor_count = 8;
    }
    c
}

/// A break cutting `from..to` out of an axis, `Continuous` with the default
/// gap and mark (#200).
fn cut(from: f64, to: f64) -> crate::config::AxisBreaks {
    crate::config::AxisBreaks::new().with_ranges(vec![crate::config::AxisBreak::new(from, to)])
}

/// The baseline with `bottom_x` cut `Continuous` and `left_y` cut `Panels`,
/// both through the drawn line.
fn baseline_with_breaks() -> Config {
    let mut c = baseline();
    c.bottom_x.breaks = Some(cut(0.4, 0.55));
    c.left_y.breaks = Some(cut(0.45, 0.6).with_style(crate::config::AxisBreakStyle::Panels));
    c
}

/// Break edits (#200): the cut ranges, style and gap move the data's
/// pixels and the piece layout, so they are data-area edits; the mark and
/// the piece frames are chrome. None of these documents stream: the stream
/// pass rejects broken axes as a contract of its own.
fn break_edits() -> Vec<Edit> {
    use crate::config::{AxisBreak, AxisBreakStyle, BreakMark};
    let mut cases = Vec::new();
    let mut push = |name, apply, work, pixels| {
        cases.push(Edit {
            name,
            apply,
            work,
            differs: true,
            raster: true,
            annotation: false,
            pixels,
            streams: false,
        });
    };
    push(
        "bottom_x.breaks (Some -> None)",
        (|c: &mut Config| c.bottom_x.breaks = None) as fn(&mut Config),
        Work::Packed,
        Pixels::Changed,
    );
    push(
        "left_y.breaks (Some -> None)",
        |c| c.left_y.breaks = None,
        Work::Packed,
        Pixels::Changed,
    );
    push(
        "bottom_x.breaks.ranges (one -> two)",
        |c| {
            if let Some(b) = c.bottom_x.breaks.as_mut() {
                b.ranges.push(AxisBreak::new(0.7, 0.8));
            }
        },
        Work::Packed,
        Pixels::Changed,
    );
    push(
        "bottom_x.breaks.style (Continuous -> Panels)",
        |c| {
            if let Some(b) = c.bottom_x.breaks.as_mut() {
                b.style = AxisBreakStyle::Panels;
            }
        },
        Work::Packed,
        Pixels::Changed,
    );
    push(
        "left_y.breaks.style (Panels -> Continuous)",
        |c| {
            if let Some(b) = c.left_y.breaks.as_mut() {
                b.style = AxisBreakStyle::Continuous;
            }
        },
        Work::Packed,
        Pixels::Changed,
    );
    push(
        "left_y.breaks.gap_px",
        |c| {
            if let Some(b) = c.left_y.breaks.as_mut() {
                b.gap_px = 30.0;
            }
        },
        Work::Packed,
        Pixels::Changed,
    );
    push(
        "bottom_x.breaks.mark (Slash -> None)",
        |c| {
            if let Some(b) = c.bottom_x.breaks.as_mut() {
                b.mark = BreakMark::None;
            }
        },
        Work::Prefix,
        Pixels::Changed,
    );
    // The piece frames are chrome in either style.
    push(
        "bottom_x.breaks.frame_each_panel (Continuous)",
        |c| {
            if let Some(b) = c.bottom_x.breaks.as_mut() {
                b.frame_each_panel = false;
            }
        },
        Work::Prefix,
        Pixels::Changed,
    );
    push(
        "left_y.breaks.frame_each_panel (Panels)",
        |c| {
            if let Some(b) = c.left_y.breaks.as_mut() {
                b.frame_each_panel = false;
            }
        },
        Work::Prefix,
        Pixels::Changed,
    );
    cases
}

/// The baseline with a corner where the labels meet (#272): `0.00` on
/// both axes at the bottom-left corner, in fonts large enough that the
/// lowest y label overlaps the first x label, which `Auto` then drops.
fn baseline_with_crowded_corner() -> Config {
    let mut c = baseline();
    for (a, font) in [(&mut c.bottom_x, 24.0), (&mut c.left_y, 40.0)] {
        a.min = 0.0;
        a.label_style.font_size = font;
        a.label_style.format = crate::format::LabelFormat::Plain(
            crate::format::PlainNumberFormat::new()
                .with_decimals(Some(2))
                .with_trim_zeros(false),
        );
    }
    // The corner drops a label as drawn, and `Keep` draws it.
    let left = |c: &Config| {
        let mut n = 0;
        crate::select::emit_element(
            c,
            &crate::layout::Element::AxisLabel(Side::Left),
            &crate::CpuTextMeasure::for_style(&c.draw_style),
            &mut crate::sink::Parts(&mut |_| n += 1),
        );
        n
    };
    let mut keep = c.clone();
    keep.left_y.label_style.clearance = crate::config::LabelClearanceMode::Keep;
    assert_eq!(left(&c) + 1, left(&keep), "the corner y label yields");
    c
}

/// Tick label clearance edits (#272) on a corner where the labels overlap:
/// a `Keep` y axis draws the corner label `Auto` dropped; the x axis does
/// not yield there, so its `Keep` draws the same pixels. Either way the
/// axis raster is redone and the data is untouched.
fn label_clearance_edits() -> Vec<Edit> {
    use crate::config::LabelClearanceMode::Keep;
    let mut cases = Vec::new();
    for (name, apply, pixels) in [
        (
            "left_y.label_style.clearance (crowded corner)",
            (|c: &mut Config| c.left_y.label_style.clearance = Keep) as fn(&mut Config),
            Pixels::Changed,
        ),
        (
            "bottom_x.label_style.clearance (crowded corner)",
            |c| c.bottom_x.label_style.clearance = Keep,
            Pixels::Unchanged,
        ),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Prefix,
            differs: true,
            raster: true,
            annotation: false,
            pixels,
            streams: true,
        });
    }
    cases
}

/// Turned tick labels and axis titles (#819): an axis chrome edit, the
/// labels and the title drawn again in the raster.
fn text_angle_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    for (name, apply) in [
        (
            "bottom_x.label_style.angle_degrees",
            (|c: &mut Config| c.bottom_x.label_style.angle_degrees = Some(-45.0))
                as fn(&mut Config),
        ),
        ("left_y.title_option.angle_degrees", |c| {
            c.left_y.title_option.angle_degrees = Some(0.0)
        }),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Prefix,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: true,
        });
    }
    cases
}

/// A unit on a logarithmic axis (#273): its decades are re-planned on the
/// shown value, an axis chrome edit like the tick policy.
fn log_unit_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    for (name, apply) in [
        (
            "top_x.unit (log axis)",
            (|c: &mut Config| c.top_x.unit = Some(crate::config::AxisUnit::new(1e3, 0.0)))
                as fn(&mut Config),
        ),
        ("right_y.unit (log axis)", |c| {
            c.right_y.unit = Some(crate::config::AxisUnit::new(1e3, 0.0))
        }),
        ("colorbar.axis.unit (log axis)", |c| {
            c.colorbar.as_mut().unwrap().axis.unit = Some(crate::config::AxisUnit::new(1e3, 0.0))
        }),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Prefix,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: true,
        });
    }
    cases
}

fn log_tick_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    for (name, apply) in [
        (
            "top_x.log_ticks (log axis)",
            (|c: &mut Config| c.top_x.log_ticks = LogTickPolicy::Adaptive) as fn(&mut Config),
        ),
        ("right_y.log_ticks (log axis)", |c| {
            c.right_y.log_ticks = LogTickPolicy::Adaptive
        }),
        ("colorbar.axis.log_ticks (log axis)", |c| {
            c.colorbar.as_mut().unwrap().axis.log_ticks = LogTickPolicy::Adaptive
        }),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Prefix,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            // Axis chrome only: the stream pass accepts the policy.
            streams: true,
        });
    }
    // #820: powers of 2 tick and label the log axis anew. The stream pass
    // refuses a base other than 10 (rule 8), so it is no stream case.
    cases.push(Edit {
        name: "top_x.log_base (log axis)",
        apply: |c| c.top_x.log_base = crate::config::LogBase::Two,
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    });
    cases
}

/// Chosen ticks (#772): axis chrome only, redrawn from the prefix. The
/// stream pass refuses them (rule 8), so they are no stream case.
fn extra_tick_edits() -> Vec<Edit> {
    fn mid(axis: &crate::config::AxisOptions) -> f64 {
        (axis.min + axis.max) * 0.5 + (axis.max - axis.min) * 0.013
    }
    let mut cases = Vec::new();
    for (name, apply) in [
        (
            "bottom_x.extra_ticks",
            (|c: &mut Config| {
                let v = mid(&c.bottom_x);
                c.bottom_x.extra_ticks = vec![crate::config::ExtraTick::new(v).with_text(Some(
                    crate::text::RichText::plain("LOD", crate::Color::BLACK, 14.0, ""),
                ))];
            }) as fn(&mut Config),
        ),
        ("left_y.extra_ticks", |c| {
            let v = mid(&c.left_y);
            c.left_y.extra_ticks = vec![crate::config::ExtraTick::new(v).with_grid(false)];
        }),
        ("top_x.extra_ticks", |c| {
            let v = mid(&c.top_x);
            c.top_x.extra_ticks = vec![crate::config::ExtraTick::new(v)];
        }),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Prefix,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: false,
        });
    }
    cases
}

/// `baseline` with the bottom and left lines moved into the plot by
/// `cross_at` (#797), so the places of their ticks, labels and titles can
/// move with them.
fn baseline_with_crossed_axes() -> Config {
    let mut c = baseline();
    let mid = |a: &crate::config::AxisOptions| (a.min + a.max) * 0.5;
    c.bottom_x.cross_at = Some(mid(&c.left_y));
    c.left_y.cross_at = Some(mid(&c.bottom_x));
    c
}

/// Where a moved line's ticks, labels and title stand (#797): chrome only,
/// the data area stays where the margins put it.
fn cross_place_edits() -> Vec<Edit> {
    use crate::config::{AxisPlace, AxisTitlePlace, CrossingLabel};
    let mut cases = Vec::new();
    for (name, apply, pixels) in [
        (
            "bottom_x.tick_place",
            (|c: &mut Config| c.bottom_x.tick_place = AxisPlace::Line) as fn(&mut Config),
            Pixels::Changed,
        ),
        (
            "left_y.label_place",
            |c| c.left_y.label_place = AxisPlace::Line,
            Pixels::Changed,
        ),
        (
            "bottom_x.title_place",
            |c| c.bottom_x.title_place = AxisTitlePlace::End,
            Pixels::Changed,
        ),
        // Labels at the edge have no crossing label to keep: the raster is
        // redone (the axis changed) and draws the same pixels.
        (
            "left_y.crossing_label",
            |c| c.left_y.crossing_label = CrossingLabel::Keep,
            Pixels::Unchanged,
        ),
    ] {
        cases.push(Edit {
            name,
            apply,
            work: Work::Prefix,
            differs: true,
            raster: true,
            annotation: false,
            pixels,
            streams: false,
        });
    }
    cases
}

/// `c` with every axis bounded inside `(0, 1)`, so any of them can take a
/// probability scale (#209): `max` 1.0 is outside the domain.
fn in_unit_interval(mut c: Config) -> Config {
    fn bound(axis: &mut crate::config::AxisOptions) {
        axis.min = 0.1;
        axis.max = 0.9;
        axis.major_spacing = 0.2;
    }
    for axis in [&mut c.bottom_x, &mut c.left_y, &mut c.top_x, &mut c.right_y] {
        bound(axis);
    }
    for overlay in &mut c.overlays {
        bound(&mut overlay.y_axis);
    }
    for subplot in &mut c.subplots {
        let s = &mut subplot.config;
        for axis in [&mut s.bottom_x, &mut s.left_y, &mut s.top_x, &mut s.right_y] {
            bound(axis);
        }
    }
    c
}

/// Probability scale edits (#209), each scale on each of the four axes, the
/// overlay axis and a subplot axis, and the Web Mercator scale (#699) on the
/// y axes. A scale moves every sample on its axis
/// as the logarithmic edit does, so the base axes replay, the partner axes
/// redraw chrome only, and the overlay and subplot pack. The stream pass
/// refuses a probability base axis, so these are resident only.
fn probability_edits() -> Vec<Edit> {
    use crate::config::ProbabilityScale::{Logistic, Normal, Weibull};
    let mut cases = Vec::new();
    let mut push = |name, apply, work| {
        cases.push(Edit {
            name,
            apply,
            work,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: false,
        });
    };
    macro_rules! scale {
        ($($field:ident).+, $kind:ident, $work:ident) => {
            push(
                concat!(stringify!($($field).+), ".scale (Probability ", stringify!($kind), ")"),
                (|c: &mut Config| c.$($field).+.scale = AxisScale::Probability($kind))
                    as fn(&mut Config),
                Work::$work,
            )
        };
    }
    scale!(bottom_x, Normal, Replay);
    scale!(bottom_x, Weibull, Replay);
    scale!(bottom_x, Logistic, Replay);
    scale!(left_y, Normal, Replay);
    scale!(left_y, Weibull, Replay);
    scale!(left_y, Logistic, Replay);
    scale!(top_x, Normal, Prefix);
    scale!(top_x, Weibull, Prefix);
    scale!(top_x, Logistic, Prefix);
    scale!(right_y, Normal, Prefix);
    scale!(right_y, Weibull, Prefix);
    scale!(right_y, Logistic, Prefix);
    // Web Mercator (#699): a y axis only, so `left_y` replays and `right_y`
    // redraws chrome, as a probability scale does.
    push(
        "left_y.scale (WebMercator)",
        |c: &mut Config| c.left_y.scale = AxisScale::WebMercator,
        Work::Replay,
    );
    // Over the baseline's 0.1..0.9 degrees the Mercator ticks sit within a
    // small part of a pixel of the linear ones, so `right_y` redraws its
    // chrome to the same pixels.
    cases.push(Edit {
        name: "right_y.scale (WebMercator)",
        apply: |c: &mut Config| c.right_y.scale = AxisScale::WebMercator,
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: false,
    });
    cases
}

/// A probability edit of an overlay or subplot axis: packed, as the
/// logarithmic one is.
fn packed_probability_edit(name: &'static str, apply: fn(&mut Config)) -> Edit {
    Edit {
        name,
        apply,
        work: Work::Packed,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    }
}

fn probability_overlay_edits() -> Vec<Edit> {
    use crate::config::ProbabilityScale::{Logistic, Normal, Weibull};
    vec![
        packed_probability_edit("overlays[0].y_axis.scale (Probability Normal)", |c| {
            c.overlays[0].y_axis.scale = AxisScale::Probability(Normal)
        }),
        packed_probability_edit("overlays[0].y_axis.scale (Probability Weibull)", |c| {
            c.overlays[0].y_axis.scale = AxisScale::Probability(Weibull)
        }),
        packed_probability_edit("overlays[0].y_axis.scale (Probability Logistic)", |c| {
            c.overlays[0].y_axis.scale = AxisScale::Probability(Logistic)
        }),
        packed_probability_edit("overlays[0].y_axis.scale (WebMercator)", |c| {
            c.overlays[0].y_axis.scale = AxisScale::WebMercator
        }),
    ]
}

fn probability_subplot_edits() -> Vec<Edit> {
    use crate::config::ProbabilityScale::{Logistic, Normal, Weibull};
    vec![
        packed_probability_edit(
            "subplots[0].config.left_y.scale (Probability Normal)",
            |c| c.subplots[0].config.left_y.scale = AxisScale::Probability(Normal),
        ),
        packed_probability_edit(
            "subplots[0].config.left_y.scale (Probability Weibull)",
            |c| c.subplots[0].config.left_y.scale = AxisScale::Probability(Weibull),
        ),
        packed_probability_edit(
            "subplots[0].config.left_y.scale (Probability Logistic)",
            |c| c.subplots[0].config.left_y.scale = AxisScale::Probability(Logistic),
        ),
        packed_probability_edit("subplots[0].config.left_y.scale (WebMercator)", |c| {
            c.subplots[0].config.left_y.scale = AxisScale::WebMercator
        }),
    ]
}

/// Overlay edits run against a baseline whose one series is scaled by an
/// overlay layer. The overlay's Y range, scale, direction and series list are
/// geometry of its own panel; its band (`out_margin + major_tick_length`)
/// widens the shared right margin, so those are data-area edits; the rest is
/// chrome of the overlay panel. None of these documents stream: the stream
/// pass rejects overlays as a contract of its own.
fn overlay_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    macro_rules! overlay {
        ($($field:ident).+, $value:expr, $work:ident, $pixels:ident) => {
            cases.push(Edit {
                name: concat!("overlays[0].", stringify!($($field).+)),
                apply: |c| c.overlays[0].$($field).+ = $value,
                work: Work::$work,
                differs: true,
                raster: true,
                annotation: false,
                pixels: Pixels::$pixels,
                streams: false,
            });
        };
    }
    cases.push(Edit {
        name: "overlays (one -> none)",
        apply: |c| c.overlays.clear(),
        work: Work::Packed,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    });
    cases.push(Edit {
        name: "overlays (one -> two)",
        apply: |c| {
            let mut overlay = crate::OverlayLayer::default();
            overlay.y_axis.out_margin = 60.0;
            overlay.y_axis.line_offset = 40.0;
            c.overlays.push(overlay);
        },
        work: Work::Packed,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    });
    cases.push(Edit {
        name: "active_layer (overlay)",
        apply: |c| {
            c.set_active_layer(crate::LayerRef::Overlay(0));
        },
        work: Work::Prefix,
        differs: true,
        raster: false,
        annotation: false,
        pixels: Pixels::Unchanged,
        streams: false,
    });
    overlay!(series, Vec::new(), Packed, Changed);
    overlay!(y_axis.min, -2.0, Packed, Changed);
    overlay!(y_axis.max, 4.0, Packed, Changed);
    overlay!(y_axis.scale, AxisScale::Logarithmic, Packed, Changed);
    overlay!(y_axis.inverted, true, Packed, Changed);
    overlay!(y_axis.out_margin, 70.0, Packed, Changed);
    overlay!(y_axis.major_tick_length, 12.0, Packed, Changed);
    overlay!(y_axis.major_spacing, 0.25, Prefix, Changed);
    overlay!(y_axis.minor_count, 3, Prefix, Changed);
    overlay!(y_axis.tick, TickVisibility::None, Prefix, Changed);
    overlay!(y_axis.minor_tick_length, 6.0, Prefix, Changed);
    overlay!(y_axis.line_visible, false, Prefix, Changed);
    overlay!(
        y_axis.line_color,
        Color::new(0.1, 0.8, 0.2, 1.0),
        Prefix,
        Changed
    );
    overlay!(y_axis.line_width, 3.0, Prefix, Changed);
    // The overlay axis line sits on the parent's own right axis line, which
    // the SSOT keeps drawing underneath: a dash pattern shows that solid line
    // through its gaps, so the composite may come out identical.
    overlay!(y_axis.line_style, LineStylePreset::Dash, Prefix, Any);
    overlay!(y_axis.line_offset, 6.0, Prefix, Changed);
    overlay!(y_axis.label_style.label_visible, false, Prefix, Changed);
    overlay!(y_axis.label_style.visible, false, Prefix, Changed);
    overlay!(
        y_axis.label_style.color,
        Color::new(0.0, 0.5, 0.9, 1.0),
        Prefix,
        Changed
    );
    overlay!(y_axis.label_style.font_size, 13.0, Prefix, Changed);
    overlay!(
        y_axis.label_style.label_font,
        "Liberation Sans".into(),
        Prefix,
        Any
    );
    overlay!(y_axis.label_style.label_offset_x, 4.0, Prefix, Changed);
    overlay!(y_axis.label_style.label_offset_y, 4.0, Prefix, Changed);
    overlay!(
        y_axis.label_style.format,
        crate::format::LabelFormat::Scientific,
        Prefix,
        Changed
    );
    overlay!(y_axis.label_style.significant_digits, 5, Prefix, Changed);
    overlay!(y_axis.title_option.visible, false, Prefix, Changed);
    overlay!(
        y_axis.title_option.text,
        RichText::plain("Pressure", Color::BLACK, 10.0, ""),
        Prefix,
        Changed
    );
    overlay!(y_axis.title_option.offset_x, 4.0, Prefix, Changed);
    overlay!(y_axis.title_option.offset_y, 4.0, Prefix, Changed);
    // The baseline overlay axis is linear, which ignores the policy.
    overlay!(y_axis.log_ticks, LogTickPolicy::Adaptive, Prefix, Unchanged);
    overlay!(
        y_axis.unit,
        Some(crate::config::AxisUnit::new(2.0, 1.0)),
        Prefix,
        Changed
    );
    overlay!(y_axis.breaks, Some(cut(0.6, 1.2)), Packed, Changed);
    // The links choose the axes the overlay panel scales by and draws, so
    // each is geometry of its own panel.
    overlay!(link_x, false, Packed, Changed);
    overlay!(link_y, true, Packed, Changed);
    cases.push(Edit {
        name: "overlays[0].legend (None -> Some)",
        apply: |c| {
            let mut legend = crate::default::default_legend();
            legend.visible = true;
            legend.content = RichText::plain("Overlay", Color::BLACK, 10.0, "");
            c.overlays[0].legend = Some(legend);
        },
        work: Work::Prefix,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    });
    cases
}

/// Edits of an overlay's own X axis run against [`baseline_with_overlay`]
/// with `link_x` off, so the overlay draws its X axis on the top side and
/// scales by it: its range, scale and direction are geometry of its panel,
/// its band widens the shared top margin, and the rest is chrome of the
/// overlay panel, as for its Y axis (`overlay_edits`).
fn overlay_x_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    macro_rules! overlay {
        ($($field:ident).+, $value:expr, $work:ident, $pixels:ident) => {
            cases.push(Edit {
                name: concat!("overlays[0].", stringify!($($field).+), " (own x)"),
                apply: |c| c.overlays[0].$($field).+ = $value,
                work: Work::$work,
                differs: true,
                raster: true,
                annotation: false,
                pixels: Pixels::$pixels,
                streams: false,
            });
        };
    }
    overlay!(link_x, true, Packed, Changed);
    overlay!(x_axis.min, 0.2, Packed, Changed);
    overlay!(x_axis.max, 1.4, Packed, Changed);
    overlay!(x_axis.inverted, true, Packed, Changed);
    overlay!(x_axis.out_margin, 70.0, Packed, Changed);
    overlay!(x_axis.major_tick_length, 12.0, Packed, Changed);
    overlay!(x_axis.breaks, Some(cut(0.6, 0.9)), Packed, Changed);
    overlay!(x_axis.major_spacing, 0.25, Prefix, Changed);
    overlay!(x_axis.line_width, 3.0, Prefix, Changed);
    overlay!(x_axis.label_style.font_size, 13.0, Prefix, Changed);
    overlay!(x_axis.label_style.label_offset_y, 4.0, Prefix, Changed);
    overlay!(
        x_axis.title_option.text,
        RichText::plain("Top", Color::BLACK, 10.0, ""),
        Prefix,
        Changed
    );
    overlay!(x_axis.title_option.offset_y, 4.0, Prefix, Changed);
    cases
}

/// Subplot edits run against a baseline whose one series is drawn by a
/// subplot in the lower half of the surface, with its own axes. The
/// subplot's ranges, area, series list and links are geometry of its own
/// panel; its chrome is not. None of these documents stream: the stream
/// pass rejects subplots as a contract of its own.
fn subplot_edits() -> Vec<Edit> {
    let mut cases = Vec::new();
    macro_rules! subplot {
        ($name:expr, $apply:expr, $work:ident, $raster:expr, $pixels:ident) => {
            cases.push(Edit {
                name: $name,
                apply: $apply,
                work: Work::$work,
                differs: true,
                raster: $raster,
                annotation: false,
                pixels: Pixels::$pixels,
                streams: false,
            });
        };
    }
    subplot!(
        "subplots (one -> none)",
        |c| c.subplots.clear(),
        Packed,
        true,
        Changed
    );
    subplot!(
        "active_layer (subplot)",
        |c| {
            c.set_active_layer(crate::LayerRef::Subplot(0));
        },
        Prefix,
        false,
        Unchanged
    );
    subplot!(
        "subplots[0].series",
        |c| c.subplots[0].series.clear(),
        Packed,
        true,
        Changed
    );
    subplot!(
        "subplots[0].link_y (None -> Parent)",
        |c| c.subplots[0].link_y = Some(crate::CellRef::Parent),
        Packed,
        true,
        Changed
    );
    subplot!(
        "subplots[0].config.chart_area.height",
        |c| c.subplots[0].config.chart_area.0.height = 110,
        Packed,
        true,
        Changed
    );
    subplot!(
        "subplots[0].config.left_y.max",
        |c| c.subplots[0].config.left_y.max = 3.0,
        Packed,
        true,
        Changed
    );
    subplot!(
        "subplots[0].config.bottom_x.min",
        |c| c.subplots[0].config.bottom_x.min = -0.5,
        Packed,
        true,
        Changed
    );
    subplot!(
        "subplots[0].config.left_y.out_margin",
        |c| c.subplots[0].config.left_y.out_margin = 40.0,
        Packed,
        true,
        Changed
    );
    subplot!(
        "subplots[0].config.left_y.line_color",
        |c| c.subplots[0].config.left_y.line_color = Color::new(0.1, 0.8, 0.2, 1.0),
        Prefix,
        true,
        Changed
    );
    subplot!(
        "subplots[0].config.grid.show_major_x",
        |c| c.subplots[0].config.grid.show_major_x = false,
        Prefix,
        true,
        Changed
    );
    subplot!(
        "subplots[0].config.chart_title.text",
        |c| {
            c.subplots[0].config.chart_title.text = RichText::plain("Lower", Color::BLACK, 10.0, "")
        },
        Prefix,
        true,
        Changed
    );
    cases
}

fn baseline() -> Config {
    let mut c = crate::default::default_config();
    c.chart_area = crate::layout::ChartArea(Rect {
        x: 0,
        y: 0,
        width: 320,
        height: 240,
    });
    c.chart_title.text =
        RichText::from_tex(r"SSOT $x^2_i + \frac{a}{b}$", Color::BLACK, 12.0, "").unwrap();
    c.chart_title.top_margin = 20.0;
    c.legend.visible = true;
    c.legend.content = RichText::plain("Curve", Color::BLACK, 10.0, "");
    for a in [&mut c.bottom_x, &mut c.left_y, &mut c.top_x, &mut c.right_y] {
        a.min = 0.1;
        a.max = 1.0;
        a.major_spacing = 0.2;
        a.minor_count = 1;
        a.out_margin = 30.0;
        a.title_option.visible = true;
        a.title_option.text = RichText::plain("Axis", Color::BLACK, 10.0, "");
        a.label_style.label_visible = true;
        a.label_style.font_size = 10.0;
        // The digits and format edits below read against `Decimal`, whose
        // labels follow the significant digits; the helpers' default is
        // `Auto` (#357), which an edit case of its own covers.
        a.label_style.format = crate::format::LabelFormat::Decimal;
    }
    c.grid.show_major_x = true;
    c.grid.show_major_y = true;
    c.grid.show_minor_x = true;
    c.grid.show_minor_y = true;
    c
}

/// The baseline in the upper half of the surface and a subplot in the lower
/// half drawing its one series, with its own axes, title and grid.
fn baseline_with_subplot() -> Config {
    let mut c = baseline();
    c.chart_area.0.height = 120;
    c.chart_title.top_margin = 14.0;
    for a in [&mut c.bottom_x, &mut c.left_y, &mut c.top_x, &mut c.right_y] {
        a.out_margin = 18.0;
        a.title_option.visible = false;
    }
    let mut chart = c.clone();
    chart.chart_area = crate::layout::ChartArea(Rect {
        x: 0,
        y: 120,
        width: 320,
        height: 120,
    });
    chart.chart_title.text = RichText::plain("Below", Color::BLACK, 10.0, "");
    chart.legend.visible = false;
    chart.left_y.min = 0.0;
    chart.left_y.max = 2.0;
    chart.left_y.major_spacing = 0.5;
    c.subplots
        .push(crate::Subplot::new(chart, &["s"]).with_text_scale(Default::default()));
    c
}

/// Docking the subplot (#647) moves its frame beside the parent's plot and
/// the parent's decorations on that side past it: geometry for both.
fn dock_edits() -> Vec<Edit> {
    // A build without tracks refuses a dock (FeatureDisabled).
    if cfg!(not(feature = "tracks")) {
        return Vec::new();
    }
    vec![Edit {
        name: "subplots[0].dock (None -> Left of Parent)",
        apply: |c| {
            c.subplots[0].link_y = Some(crate::CellRef::Parent);
            c.subplots[0].dock = Some(crate::TrackDock::new(
                crate::CellRef::Parent,
                crate::DockSide::Left,
                30.0,
            ));
        },
        work: Work::Packed,
        differs: true,
        raster: true,
        annotation: false,
        pixels: Pixels::Changed,
        streams: false,
    }]
}

/// [`baseline_with_subplot`] with the subplot docked left of the parent's
/// plot (#647).
fn baseline_with_track() -> Config {
    let mut c = baseline_with_subplot();
    c.subplots[0].link_y = Some(crate::CellRef::Parent);
    c.subplots[0].dock = Some(crate::TrackDock::new(
        crate::CellRef::Parent,
        crate::DockSide::Left,
        30.0,
    ));
    // Stored as a registered chart holds it: linked and placed, so an edit
    // of the dock is not read as an edit of the linked range.
    c.sync_subplot_links(None);
    c
}

/// A docked track's gap and thickness (#647) move its frame and the
/// parent's decorations on its side, a derived shift that the parent's
/// stored config never holds; undocking keeps the frame and puts the
/// parent's decorations back.
fn track_edits() -> Vec<Edit> {
    if cfg!(not(feature = "tracks")) {
        return Vec::new();
    }
    fn case(name: &'static str, apply: fn(&mut Config)) -> Edit {
        Edit {
            name,
            apply,
            work: Work::Packed,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: false,
        }
    }
    vec![
        case("subplots[0].dock.thickness", |c| {
            if let Some(dock) = c.subplots[0].dock.as_mut() {
                dock.thickness = 50.0;
            }
        }),
        case("subplots[0].dock.gap", |c| {
            if let Some(dock) = c.subplots[0].dock.as_mut() {
                dock.gap = 8.0;
            }
        }),
        case("subplots[0].dock.side (Left -> Right)", |c| {
            if let Some(dock) = c.subplots[0].dock.as_mut() {
                dock.side = crate::DockSide::Right;
            }
        }),
        // Undocked, the track keeps the frame it was placed in, so no data
        // moves: only the parent's decorations come back to its plot.
        Edit {
            work: Work::Prefix,
            ..case("subplots[0].dock (Left -> None)", |c| {
                c.subplots[0].dock = None
            })
        },
    ]
}

/// [`baseline_with_subplot`] with the subplot's cell half as wide as the
/// parent chart, so its text is drawn below its stored sizes (#292).
fn baseline_with_small_subplot() -> Config {
    let mut c = baseline_with_subplot();
    c.subplots[0].config.chart_area.0.width = 160;
    assert!(c.subplot_text_factor(0) < 0.8);
    c
}

/// A subplot's text scale (#292) is chrome computed from the chart areas:
/// the mode re-rasterizes the subplot's text only, and a resize of the cell
/// or of the parent chart, which is geometry already, carries the new
/// factor with it.
fn subplot_text_scale_edits() -> Vec<Edit> {
    fn case(name: &'static str, apply: fn(&mut Config), work: Work) -> Edit {
        Edit {
            name,
            apply,
            work,
            differs: true,
            raster: true,
            annotation: false,
            pixels: Pixels::Changed,
            streams: false,
        }
    }
    vec![
        case(
            "subplots[0].text_scale (Auto -> Fixed)",
            |c| c.subplots[0].text_scale = crate::SubplotTextScale::Fixed,
            Work::Prefix,
        ),
        case(
            "subplots[0].config.chart_area.width (text scale follows)",
            |c| c.subplots[0].config.chart_area.0.width = 300,
            Work::Packed,
        ),
        case(
            "chart_area.height (a subplot's text scale follows)",
            |c| c.chart_area.0.height = 100,
            Work::Packed,
        ),
    ]
}

/// Annotation edits run against a baseline that already has one item of each
/// kind, so a `visible` toggle has pixels to hide. Items are the only field
/// of the layer that re-rasterizes it, and they never touch the axis raster,
/// the data transform or the data job; `visible` only skips the composite.
fn annotation_edits() -> Vec<Edit> {
    fn case(name: &'static str, apply: fn(&mut Config), annotation: bool, pixels: Pixels) -> Edit {
        Edit {
            name,
            apply,
            work: Work::Prefix,
            differs: true,
            raster: false,
            annotation,
            pixels,
            streams: true,
        }
    }
    vec![
        case(
            "annotations.visible (with items)",
            |c| c.annotations.visible = false,
            false,
            Pixels::Changed,
        ),
        case(
            "annotations.items[span].to",
            |c| match &mut c.annotations.items[0].kind {
                AnnotationKind::Span { to, .. } => *to = 1.2,
                _ => unreachable!(),
            },
            true,
            Pixels::Changed,
        ),
        case(
            "annotations.items[line].value",
            |c| match &mut c.annotations.items[1].kind {
                AnnotationKind::ReferenceLine { value, .. } => *value = 0.3,
                _ => unreachable!(),
            },
            true,
            Pixels::Changed,
        ),
        case(
            "annotations.items[text].anchor",
            |c| match &mut c.annotations.items[2].kind {
                AnnotationKind::Text { anchor, .. } => *anchor = Anchor::Ratio { x: 0.6, y: 0.6 },
                _ => unreachable!(),
            },
            true,
            Pixels::Changed,
        ),
        case(
            "annotations.items[text].angle_degrees",
            |c| match &mut c.annotations.items[2].kind {
                AnnotationKind::Text { angle_degrees, .. } => *angle_degrees = Some(-30.0),
                _ => unreachable!(),
            },
            true,
            Pixels::Changed,
        ),
        case(
            "annotations.items[arrow].to",
            |c| match &mut c.annotations.items[3].kind {
                AnnotationKind::Arrow { to, .. } => *to = Anchor::Data { x: 1.0, y: 0.7 },
                _ => unreachable!(),
            },
            true,
            Pixels::Changed,
        ),
        case(
            "annotations.items[line].visible",
            |c| c.annotations.items[1].visible = false,
            true,
            Pixels::Changed,
        ),
        case(
            "annotations.items (push)",
            |c| {
                c.annotations
                    .items
                    .push(Annotation::new(AnnotationKind::Span {
                        axis: AnnotationAxis::Y,
                        from: 0.25,
                        to: 0.35,
                        fill: Color::new(0.1, 0.6, 0.2, 0.4),
                    }))
            },
            true,
            Pixels::Changed,
        ),
        case(
            "annotations.items (clear)",
            |c| c.annotations.items.clear(),
            true,
            Pixels::Changed,
        ),
        // An item that cannot be placed is a warning, not a pixel: the
        // raster is redone (the items changed) and nothing is drawn for it.
        case(
            "annotations.items (push non-finite line)",
            |c| {
                c.annotations
                    .items
                    .push(Annotation::new(AnnotationKind::ReferenceLine {
                        axis: AnnotationAxis::X,
                        value: f64::NAN,
                        style: Default::default(),
                        label: None,
                        below: false,
                    }))
            },
            true,
            Pixels::Unchanged,
        ),
    ]
}

/// The baseline plus one annotation of each kind inside the drawn ranges.
fn baseline_with_annotations() -> Config {
    let mut c = baseline();
    let text = RichText::plain("note", Color::BLACK, 11.0, "");
    c.annotations.items = vec![
        Annotation::new(AnnotationKind::Span {
            axis: AnnotationAxis::X,
            from: 0.4,
            to: 0.8,
            fill: Color::new(0.9, 0.3, 0.1, 0.35),
        }),
        Annotation::new(AnnotationKind::ReferenceLine {
            axis: AnnotationAxis::Y,
            value: 0.5,
            style: Default::default(),
            label: Some(text.clone()),
            below: false,
        }),
        Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Ratio { x: 0.1, y: 0.1 },
            text: text.clone(),
            box_style: Some(Default::default()),
            align: Default::default(),
            angle_degrees: None,
        }),
        Annotation::new(AnnotationKind::Arrow {
            from: Anchor::Data { x: 0.2, y: 0.3 },
            to: Anchor::Data { x: 1.2, y: 0.6 },
            style: Default::default(),
            text: Some(text),
        }),
    ];
    c
}

/// The baseline plus a visible colourbar whose z axis is valid in every scale.
fn baseline_with_colorbar() -> Config {
    let mut c = baseline();
    let mut bar = crate::default::default_colorbar_options();
    bar.axis.min = 0.1;
    bar.axis.max = 1.0;
    bar.axis.major_spacing = 0.2;
    bar.axis.title_option.text = RichText::plain("Z", Color::BLACK, 10.0, "");
    // As the axes' (see `baseline`): the digits edit reads against
    // `Decimal`.
    bar.axis.label_style.format = crate::format::LabelFormat::Decimal;
    c.colorbar = Some(bar);
    c
}

/// The baseline with its series moved to one overlay layer: a right-hand Y
/// axis with its own positive range (so a log edit is valid), a band wider
/// than the parent's right axis, and a titled axis.
fn baseline_with_overlay() -> Config {
    let mut c = baseline();
    let mut overlay = crate::OverlayLayer::default();
    overlay.y_axis.min = 0.1;
    overlay.y_axis.max = 2.0;
    overlay.y_axis.major_spacing = 0.5;
    overlay.y_axis.minor_count = 1;
    overlay.y_axis.out_margin = 45.0;
    overlay.y_axis.label_style.font_size = 10.0;
    overlay.y_axis.title_option.visible = true;
    overlay.y_axis.title_option.text = RichText::plain("Right", Color::BLACK, 10.0, "");
    overlay.series = vec!["s".into()];
    c.overlays.push(overlay);
    c
}

fn baseline_with_overlay_x() -> Config {
    let mut c = baseline_with_overlay();
    let overlay = &mut c.overlays[0];
    overlay.link_x = false;
    overlay.x_axis.min = 0.0;
    overlay.x_axis.max = 1.6;
    overlay.x_axis.major_spacing = 0.4;
    overlay.x_axis.out_margin = 35.0;
    overlay.x_axis.label_style.font_size = 10.0;
    overlay.x_axis.title_option.visible = true;
    overlay.x_axis.title_option.text = RichText::plain("Own x", Color::BLACK, 10.0, "");
    c
}

fn values() -> (Vec<f32>, Vec<f32>) {
    (
        vec![0.05, 0.18, 0.3, 0.45, 0.6, 0.75, 0.9, 1.5],
        vec![0.2, 0.7, 0.3, 0.8, 0.4, 0.7, 0.2, 0.6],
    )
}

fn fixture(config: &Config, resident: bool, cache: bool) -> (Renderer, ChartId) {
    fixture_samples(config, resident, cache, 1)
}

fn fixture_samples(
    config: &Config,
    resident: bool,
    cache: bool,
    samples: u32,
) -> (Renderer, ChartId) {
    let (device, queue) = data_render::shared_device().unwrap();
    let mut r = Renderer::try_new_with_sample_count(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4096,
        samples,
    )
    .unwrap();
    let (x, y) = values();
    if resident {
        r.add_column("x", &x).unwrap();
        r.add_column("a", &y).unwrap();
    } else {
        r.register_streamed_columns(vec![source("x", 1), source("a", 1)])
            .unwrap();
        r.configure_streaming_runtime(limits(2)).unwrap();
        let _ = r.set_memory_budget(Some(128 * 1024 * 1024));
        let _ = r.set_auto_resident_working_set_limit(Some(if cache { 1024 * 1024 } else { 0 }));
    }
    let id = r
        .register_chart(config.clone(), vec![declaration("s", "x", "a")])
        .unwrap();
    (r, id)
}

fn options() -> crate::StreamingChartOptions {
    crate::StreamingChartOptions {
        size: (320, 240),
        clear_color: Color::WHITE,
        max_primitives_per_chunk: 3,
    }
}

// A complete renderer frame, including its first display composition. Count
// actual source submissions, rather than status totals (which are logical rows).
fn frame(r: &mut Renderer, id: ChartId, resident: bool) -> (Vec<u8>, usize) {
    let (x, y) = values();
    frame_values(r, id, resident, &x, &y, 1)
}

fn frame_values(
    r: &mut Renderer,
    id: ChartId,
    resident: bool,
    x: &Vec<f32>,
    y: &Vec<f32>,
    revision: u64,
) -> (Vec<u8>, usize) {
    let c = r.chart_config(id).unwrap().clone();
    let mut view = r
        .create_chart_view(
            &Chart::new(c.clone()),
            c.chart_area.0,
            crate::ViewOptions::new(),
        )
        .unwrap();
    if resident {
        let prepared = r
            .prepare_registered(&mut [RegisteredChartDrawItem {
                chart_id: id,
                view: &mut view,
            }])
            .unwrap();
        return (paint_frame_pixels(r, &prepared, 1), 0);
    }
    r.request_auto_streaming_chart(id, &view, options())
        .unwrap();
    let bindings = [
        crate::StreamSourceBinding {
            id: "x",
            revision,
            source: crate::StreamColumnSource::Scalar(x),
        },
        crate::StreamSourceBinding {
            id: "a",
            revision,
            source: crate::StreamColumnSource::Scalar(y),
        },
    ];
    let mut submissions = 0;
    for _ in 0..128 {
        let data_requested = matches!(
            r.auto_stream_chart_request_ranges(id).unwrap(),
            crate::AutoStreamingRangeRequest::Ready { .. }
        );
        submissions += usize::from(data_requested);
        match r.auto_stream_chart_step(id, &bindings).unwrap() {
            crate::AutoStreamingProgress::Submitted { .. } => {}
            crate::AutoStreamingProgress::Backpressure { .. } => wait_stream_slots(r, 0),
            crate::AutoStreamingProgress::AllSubmitted { .. }
            | crate::AutoStreamingProgress::Complete { .. } => break,
        }
    }
    // Selection is a separate asynchronous suffix; prepare exactly once after
    // its inputs arrive, without a second draw to repair stale cached pixels.
    for _ in 0..128 {
        match r.request_stream_selection_ranges(id).unwrap() {
            crate::StreamingSelectionRequest::Complete { .. } => break,
            crate::StreamingSelectionRequest::Failed { .. } => panic!("selection failed"),
            crate::StreamingSelectionRequest::Backpressure { .. } => wait_stream_slots(r, 0),
            crate::StreamingSelectionRequest::Ready { .. } => {
                r.auto_stream_chart_step(id, &bindings).unwrap();
            }
        }
    }
    assert!(matches!(
        r.request_stream_selection_ranges(id).unwrap(),
        crate::StreamingSelectionRequest::Complete { .. }
    ));
    wait_stream_slots(r, 0);
    r.prepare_registered(&mut [RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])
    .unwrap();
    assert!(matches!(
        r.auto_stream_chart_request_ranges(id).unwrap(),
        crate::AutoStreamingRangeRequest::Complete { .. }
    ));
    let job = r.active_stream_job(id).unwrap();
    let target = wgpu::Texture::clone(r.chart_stream_display(job).unwrap());
    (read_draw_target(r, &target), submissions)
}

fn matrix(resident: bool, cache: bool) {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut failures = Vec::new();
    let suites = [
        (baseline(), edits()),
        (baseline_with_colorbar(), colorbar_edits()),
        (baseline_with_overlay(), overlay_edits()),
        (baseline_with_overlay_x(), overlay_x_edits()),
        (baseline_with_subplot(), subplot_edits()),
        (baseline_with_small_subplot(), subplot_text_scale_edits()),
        (baseline_with_subplot(), dock_edits()),
        (baseline_with_track(), track_edits()),
        (baseline_with_annotations(), annotation_edits()),
        (baseline_with_categories(), category_edits()),
        (baseline_with_log_axes(), log_tick_edits()),
        (baseline(), extra_tick_edits()),
        (baseline_with_crossed_axes(), cross_place_edits()),
        (baseline_with_log_axes(), log_unit_edits()),
        (baseline_with_crowded_corner(), label_clearance_edits()),
        (baseline(), text_angle_edits()),
        (baseline_with_breaks(), break_edits()),
        (in_unit_interval(baseline()), probability_edits()),
        (
            in_unit_interval(baseline_with_overlay()),
            probability_overlay_edits(),
        ),
        (
            in_unit_interval(baseline_with_subplot()),
            probability_subplot_edits(),
        ),
    ];
    eprintln!(
        "SSOT: {} single-property cases, resident={resident}, cache={cache}",
        suites.iter().map(|(_, cases)| cases.len()).sum::<usize>()
    );
    for (c, edit) in suites
        .into_iter()
        .flat_map(|(c, cases)| cases.into_iter().map(move |edit| (c.clone(), edit)))
    {
        if !resident && !edit.streams {
            continue;
        }
        let (mut r, id) = fixture(&c, resident, cache);
        let (before, _) = frame(&mut r, id, resident);
        let job = r.active_stream_job(id);
        let prefix = job.map(|j| r.chart_stream_prefix_for_test(j).unwrap());
        let prefix_pixels = prefix.as_ref().map(|t| read_draw_target(&r, t));
        let memory = r.gpu_memory_usage();
        let style_buffer = resident.then(|| {
            r.chart_states[&id].prepared_styles.as_ref().unwrap().styles[0]
                .line_bg
                .clone()
        });
        let mut next = c.clone();
        (edit.apply)(&mut next);
        assert_eq!(
            next != c,
            edit.differs,
            "{} must edit one property",
            edit.name
        );
        let revisions = r.chart_states[&id].revisions;
        r.set_chart_config(id, next.clone()).unwrap();
        let updated = r.chart_states[&id].revisions;
        let (actual, reads) = frame(&mut r, id, resident);
        let (mut fresh, fresh_id) = fixture(&next, resident, false);
        let (expected, _) = frame(&mut fresh, fresh_id, resident);
        let label = format!("{} resident={resident} cache={cache}", edit.name);
        let mut check = |ok: bool, msg: &str| {
            if !ok {
                failures.push(format!("{label}: {msg}"));
            }
        };
        // The registry's revisions must follow the classification exactly:
        // no refresh that the edit does not need, none missing that it does.
        check(
            (updated.desired != revisions.desired) == edit.differs,
            "desired revision does not follow whether the config changed",
        );
        check(
            (updated.config != revisions.config) == edit.differs,
            "config revision does not follow whether the config changed",
        );
        check(
            (updated.raster != revisions.raster) == edit.raster,
            "raster revision does not follow the chrome classification",
        );
        check(
            (updated.view != revisions.view) == (edit.work != Work::Prefix),
            "view revision does not follow the geometry classification",
        );
        check(
            updated.selection == revisions.selection,
            "a non-selection edit changed the selection revision",
        );
        check(
            (updated.annotation != revisions.annotation) == edit.annotation,
            "annotation revision does not follow the annotation item classification",
        );
        check(
            actual == expected,
            "first updated frame differs from fresh final-state render",
        );
        match edit.pixels {
            Pixels::Changed => check(actual != before, "edit did not change visible pixels"),
            Pixels::Unchanged => check(actual == before, "edit changed visible pixels"),
            Pixels::Any => {}
        }
        if let Some(style_buffer) = style_buffer {
            check(
                r.chart_states[&id].prepared_styles.as_ref().unwrap().styles[0].line_bg
                    == style_buffer,
                "config edit rebuilt unchanged resident series style buffer",
            );
        }
        if resident || edit.work == Work::Prefix || (cache && edit.work == Work::Packed) {
            check(reads == 0, "unnecessary source replay");
            for kind in [
                GpuResourceKind::ColumnPool,
                GpuResourceKind::StreamingUpload,
                GpuResourceKind::ViewResident,
            ] {
                check(
                    r.gpu_memory_usage().creations_of(kind) == memory.creations_of(kind),
                    &format!("unnecessary {kind:?} allocation"),
                );
            }
        } else {
            check(reads > 0, "required source replay was skipped");
        }
        if !resident {
            let after_job = r.active_stream_job(id).unwrap();
            if edit.work == Work::Prefix {
                check(Some(after_job) == job, "decoration restarted data job");
                let after_prefix = r.chart_stream_prefix_for_test(after_job).unwrap();
                check(
                    prefix.as_ref() == Some(&after_prefix),
                    "decoration replaced data texture",
                );
                check(
                    prefix_pixels.as_ref() == Some(&read_draw_target(&r, &after_prefix)),
                    "decoration rewrote data pixels",
                );
            } else {
                check(
                    Some(after_job) != job,
                    "geometry/style edit retained old data job",
                );
            }
        }
        // Repainting the SAME already-updated state must be stable, with no
        // further source upload or job churn (including after a real replay).
        let settled_job = r.active_stream_job(id);
        let (again, reads) = frame(&mut r, id, resident);
        check(
            again == actual,
            "second frame changed after first-frame publication",
        );
        check(reads == 0, "settled frame replayed source");
        check(
            r.active_stream_job(id) == settled_job,
            "settled frame restarted job",
        );
    }
    drop(_fonts);
    assert!(
        failures.is_empty(),
        "{} SSOT failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// Every `Config` field must be classified by the matrix above or by the
// selection test below. Destructuring without `..` makes a new field a
// compile error until it is, which is also what keeps `raster_config_equal`
// and `stream_config_equal` honest: the registry's revisions are tested
// against this same catalogue.
#[test]
fn config_fields_are_classified() {
    let with_colorbar = baseline_with_colorbar();
    let model::internal::fields::ConfigFields {
        chart_area: _,  // chart_area.x/y/width/height: Packed
        top_x,          // axis!(top_x) + top_x range/scale/inverted: Prefix
        bottom_x: _,    // axis!(bottom_x) + range/scale/inverted: Packed/Replay
        left_y: _,      // axis!(left_y) + range/scale/inverted: Packed/Replay
        right_y: _,     // axis!(right_y) + range/scale/inverted: Prefix
        chart_title,    // chart_title.*: Prefix, top_margin: Packed
        grid,           // grid!(...): Prefix
        legend: _,      // legend.*: Prefix (Legend fields listed inline)
        picked_data: _, // ssot_selection_edits_replace_only_the_overlay
        colorbar,       // colorbar_edits(): band fields Packed, the rest Prefix
        size_legend: _, // "size_legend (None -> Some)" + size_legend_series_edit_redraws
        draw_style: _,  // Sketch / Milkyway / Constellation: Replay
        // the coordinate system: geometry (Packed/Replay) and raster; a 3D
        // camera and parallel axes are covered by tests/surface_render.rs and
        // tests/parallel_render.rs, since the baseline series are neither kind
        coordinates: _,
        overlays,           // overlay_edits(): range/series/band Packed, the rest Prefix
        subplots,           // subplot_edits(): geometry/series/links Packed, chrome Prefix
        active_layer: _,    // layer only: no raster, no pixels
        annotations: _,     // annotation_edits(): annotation revision only
        bar_groups: _,      // "bar_groups (None -> Some)" + resident display mutations
        line_offsets: _,    // "line_offsets (None -> Some)" + resident display mutations
        plot_background: _, // edit!(plot_background): Prefix, raster
        clip_markers: _,    // "clip_markers": Packed, no raster
        background: _,      // edit!(background): Prefix, raster
        layout_state: _,    // layout_state_* tests: no raster, no pixels
        snap_to_guides: _,  // interaction option (#440): no raster, no pixels
    } = model::internal::fields::config(&with_colorbar);
    let model::internal::fields::AxisOptionsFields {
        scale: _,
        min: _,
        max: _,
        major_spacing: _,
        minor_count: _,
        inverted: _,
        label_style,
        tick: _,
        title_option,
        out_margin: _,
        line_offset: _,
        line_visible: _,
        line_color: _,
        line_width: _,
        line_style: _,
        major_tick_length: _,
        minor_tick_length: _,
        categories: _, // categories (None -> Some) + category_edits(): Prefix / Replay
        category_groups: _, // category_edits(): Prefix
        category_window: _, // category_edits(): bottom Packed, top Prefix
        cross_at: _,   // axis!(...).cross_at: Prefix
        log_ticks: _,  // axis!(...).log_ticks + log_tick_edits(): Prefix
        log_base: _,   // log_tick_edits(): Prefix
        breaks: _, // breaks (None -> Some) + break_edits(): ranges/style/gap Packed, mark/frames Prefix
        unit: _,   // axis!(...).unit + bar!/overlay! + log_unit_edits(): Prefix
        category_bands: _, // category_edits(): bottom Changed, top Unchanged
        genomic: _, // genomic_axis_edits(): segments/order/gap rewrite the start table, no upload
        extra_ticks: _, // extra_tick_edits(): Prefix
        tick_place: _, // cross_place_edits(): Prefix
        label_place: _, // cross_place_edits(): Prefix
        title_place: _, // cross_place_edits(): Prefix
        crossing_label: _, // cross_place_edits(): Prefix, same pixels at the edge
        category_order: _, // ssot_category_order_edits_*: one shared pool table, no column upload
    } = model::internal::fields::axis_options(top_x);
    let model::internal::fields::LabelStyleFields {
        visible: _,
        color: _,
        font_size: _,
        label_visible: _,
        label_font: _,
        label_offset_x: _,
        label_offset_y: _,
        format: _,
        significant_digits: _,
        clearance: _, // axis!(...).label_style.clearance + label_clearance_edits(): Prefix
        angle_degrees: _, // text_angle_edits(): Prefix
    } = model::internal::fields::label_style(label_style);
    let model::internal::fields::AxisTitleOptionsFields {
        text: _,
        visible: _,
        offset_x: _,
        offset_y: _,
        angle_degrees: _, // text_angle_edits(): Prefix
    } = model::internal::fields::axis_title_options(title_option);
    let model::internal::fields::ChartTitleOptionsFields {
        text: _,
        visible: _,
        offset_x: _,
        offset_y: _,
        top_margin: _,
    } = model::internal::fields::chart_title_options(chart_title);
    let model::internal::fields::GridOptionsFields {
        show_major_x: _,
        major_x_color: _,
        major_x_width: _,
        major_x_style: _,
        show_major_y: _,
        major_y_color: _,
        major_y_width: _,
        major_y_style: _,
        show_minor_x: _,
        minor_x_color: _,
        minor_x_width: _,
        minor_x_style: _,
        show_minor_y: _,
        minor_y_color: _,
        minor_y_width: _,
        minor_y_style: _,
    } = model::internal::fields::grid_options(grid);
    let model::internal::fields::LegendFields {
        visible: _,
        content: _,
        corner: _,
        offset_x: _,
        offset_y: _,
        padding: _,
        bg_color: _,
        border_color: _,
    } = model::internal::fields::legend(&baseline().legend);
    let model::internal::fields::ColorBarOptionsFields {
        visible: _,
        side: _,
        thickness_px: _,
        gap_px: _,
        length_frac: _,
        align: _,
        offset_x: _,
        offset_y: _,
        colormap: _,
        nan_color: _,
        border_color: _,
        border_width: _,
        axis: _,
    } = model::internal::fields::color_bar_options(
        colorbar
            .as_ref()
            .expect("the colourbar baseline has a colourbar"),
    );
    // The annotation layer: `visible` skips the composite only (no raster,
    // no annotation raster); `items` redo the annotation rasters only
    // (`annotation_edits`, the annotation revision), never the axis raster.
    let model::internal::fields::AnnotationLayerFields {
        visible: _,
        items: _,
    } = model::internal::fields::annotation_layer(&crate::AnnotationLayer::default());
    let model::internal::fields::OverlayLayerFields {
        y_axis: _, // every AxisOptions field, as overlay!(y_axis.*)
        link_x: _, // overlays[0].link_x, both ways (overlay_x_edits)
        x_axis: _, // overlay_x_edits(): x_axis.* as y_axis.* (own x)
        link_y: _, // overlays[0].link_y
        series: _, // overlays[0].series
        legend: _, // overlays[0].legend (None -> Some)
    } = model::internal::fields::overlay_layer(&overlays.first().cloned().unwrap_or_default());
    let _ = baseline_with_overlay();
    // A subplot's chart is a `Config` classified by the same catalogue (its
    // geometry and its chrome, `subplot_edits`); its series list and links
    // decide what it draws and against which range.
    let model::internal::fields::SubplotFields {
        config: _, // subplots[0].config.* (geometry Packed, chrome Prefix)
        series: _, // subplots[0].series
        link_x: _, // same rule as link_y
        link_y: _, // subplots[0].link_y (None -> Parent)
        marker: _,
        text_scale: _, // subplot_text_scale_edits(): chrome Prefix
        // Owns the inset's placement (#392); drawn only through the frame it
        // derives, subplots[0].config.chart_area (geometry Packed).
        anchor: _,
        // Owns a track's placement (#647): dock_edits() and track_edits(),
        // geometry Packed for the track and the parent's decorations.
        dock: _,
    } = model::internal::fields::subplot(&subplots.first().cloned().unwrap_or_default());
    let _ = baseline_with_subplot();
}

#[test]
fn ssot_edits_refresh_resident_first_frame() {
    matrix(true, false);
}

#[test]
fn histogram_orientation_round_trip_refreshes_first_frame_without_reupload() {
    use crate::data_config::{BarOrientation, DataBarStyleConfig};
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = baseline();
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 1.0;
    config.left_y.min = 0.0;
    config.left_y.max = 1.0;
    config.legend.visible = false;
    let mut series = declaration("hist", "x", "a");
    series.render_type = DataRenderType::Histogram(
        HistogramSeries::new().with_bar(
            DataBarStyleConfig::new()
                .with_fill_color(Color::new(0.1, 0.5, 0.8, 1.0))
                .with_border_color(Color::BLACK)
                .with_border_width(1.0)
                .with_baseline(0.0)
                .with_gap_px(2.0)
                .with_width_ratio(0.75)
                .with_orientation(BarOrientation::Vertical)
                .with_bar_style_overrides(None),
        ),
    );
    let (mut r, id) = fixture(&config, true, false);
    r.set_chart_series(id, vec![series.clone()]).unwrap();
    let (vertical, _) = frame(&mut r, id, true);
    let generation = r.pool.generation();
    let used_bytes = r.pool.used_bytes();
    let original_buffers = r.chart_states[&id].prepared_styles.as_ref().unwrap().styles[0]
        .bar_bg
        .clone();

    for horizontal in [true, false] {
        if horizontal {
            std::mem::swap(&mut series.x_column, &mut series.y_column);
        } else {
            series.x_column = "x".into();
            series.y_column = "a".into();
        }
        let DataRenderType::Histogram(HistogramSeries { bar, .. }) = &mut series.render_type else {
            unreachable!()
        };
        bar.orientation = if horizontal {
            BarOrientation::Horizontal
        } else {
            BarOrientation::Vertical
        };
        r.set_chart_state(id, config.clone(), vec![series.clone()])
            .unwrap();
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = fixture(&config, true, false);
        fresh
            .set_chart_series(fresh_id, vec![series.clone()])
            .unwrap();
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        assert_eq!(
            actual, expected,
            "first frame after orientation change must match fresh rendering"
        );
        assert_eq!(actual != vertical, horizontal);
        assert_eq!(
            r.pool.generation(),
            generation,
            "orientation must reuse column allocations"
        );
        assert_eq!(r.pool.used_bytes(), used_bytes);
        let styles = r.chart_states[&id].prepared_styles.as_ref().unwrap().styles[0]
            .bar_bg
            .clone();
        if horizontal {
            assert_ne!(
                styles, original_buffers,
                "orientation needs refreshed bar state"
            );
        }
        // Reapplying the same SSOT state must not rebuild that state again.
        r.set_chart_state(id, config.clone(), vec![series.clone()])
            .unwrap();
        assert_eq!(frame(&mut r, id, true).0, expected);
        assert_eq!(
            r.chart_states[&id].prepared_styles.as_ref().unwrap().styles[0].bar_bg,
            styles
        );
    }
    // Repeating a changed declaration before its first prepare must not mark
    // the previous, now-stale styles as valid for the new declaration.
    let DataRenderType::Histogram(HistogramSeries { bar, .. }) = &mut series.render_type else {
        unreachable!()
    };
    bar.fill_color = Color::new(0.8, 0.2, 0.1, 1.0);
    r.set_chart_series(id, vec![series.clone()]).unwrap();
    r.set_chart_series(id, vec![series.clone()]).unwrap();
    let (recolored, _) = frame(&mut r, id, true);
    let (mut fresh, fresh_id) = fixture(&config, true, false);
    fresh
        .set_chart_series(fresh_id, vec![series.clone()])
        .unwrap();
    assert_eq!(recolored, frame(&mut fresh, fresh_id, true).0);
    assert_ne!(recolored, vertical);
    let styles = r.chart_states[&id].prepared_styles.as_ref().unwrap().styles[0]
        .bar_bg
        .clone();
    config.grid.show_major_x = false;
    r.set_chart_state(id, config.clone(), vec![series.clone()])
        .unwrap();
    fresh
        .set_chart_state(fresh_id, config, vec![series])
        .unwrap();
    assert_eq!(
        frame(&mut r, id, true).0,
        frame(&mut fresh, fresh_id, true).0
    );
    assert_eq!(
        r.chart_states[&id].prepared_styles.as_ref().unwrap().styles[0].bar_bg,
        styles,
        "a full-state grid edit must reuse unchanged bar styles"
    );
}
/// One series family's SSOT edits (#341): the chart and series it starts
/// from, the columns it draws, and the series and chart edits applied in
/// order to one renderer.
struct EditFamily {
    family: &'static str,
    config: Config,
    series: SeriesConfig,
    /// Adds the family's columns beside the fixture's `x` and `a`.
    columns: fn(&mut Renderer),
    series_edits: Vec<(&'static str, fn(&mut SeriesConfig))>,
    config_edits: Vec<(&'static str, fn(&mut Config))>,
    /// A series edit moves the data revision and never the view revision.
    data_revision: bool,
    /// A series edit never moves the selection revision.
    selection_revision: bool,
    /// An identical re-declaration keeps the data revision and the frame.
    stable: bool,
    /// Checks after the last edit, given the first and the last frame.
    after: fn(&str, &mut Renderer, ChartId, &Config, &[u8], &[u8]),
}

fn no_columns(_: &mut Renderer) {}

fn nothing_after(_: &str, _: &mut Renderer, _: ChartId, _: &Config, _: &[u8], _: &[u8]) {}

/// The fixture with `family`'s columns, drawing `series` on `config`.
fn edit_fixture(
    family: &EditFamily,
    config: &Config,
    series: &SeriesConfig,
) -> (Renderer, ChartId) {
    let (mut r, id) = fixture(config, true, false);
    (family.columns)(&mut r);
    r.set_chart_series(id, vec![series.clone()]).unwrap();
    (r, id)
}

/// The line of an XY line series.
fn edited_line(s: &mut SeriesConfig) -> &mut crate::data_config::DataLineStyleConfig {
    let DataRenderType::Xy(crate::data_config::XySeries {
        scatter: None,
        line: Some(line),
        errors: None,
        ..
    }) = &mut s.render_type
    else {
        unreachable!()
    };
    line
}

fn edited_stem(s: &mut SeriesConfig) -> &mut Option<crate::data_config::Stem> {
    let DataRenderType::Xy(xy) = &mut s.render_type else {
        unreachable!()
    };
    &mut xy.stem
}

fn edited_mesh(s: &mut SeriesConfig) -> &mut crate::TriMeshSeries {
    match &mut s.render_type {
        DataRenderType::TriMesh(mesh) => mesh,
        _ => unreachable!(),
    }
}

fn edited_streamlines(s: &mut SeriesConfig) -> &mut StreamlineSeries {
    match &mut s.render_type {
        DataRenderType::Streamlines(streamlines) => streamlines,
        _ => unreachable!(),
    }
}

fn edited_diagram(s: &mut SeriesConfig) -> &mut crate::FeynmanSeries {
    s.render_type.feynman_mut().unwrap()
}

/// The colourbar edits every colour-mapped family takes.
fn family_colormap_edits() -> [(&'static str, fn(&mut Config)); 2] {
    [
        ("colormap", |c| {
            c.colorbar.as_mut().unwrap().colormap = crate::ColorMap::Custom {
                stops: vec![
                    Color::new(0.0, 0.0, 1.0, 1.0),
                    Color::new(1.0, 1.0, 0.0, 1.0),
                ],
            };
        }),
        ("colorbar range", |c| {
            c.colorbar.as_mut().unwrap().axis.max = 2.0
        }),
    ]
}

/// Line fill and step interpolation are series declarations: each edit
/// moves only the data revision (never the view or selection), and an
/// identical re-declaration changes nothing. Back to the original
/// declaration, the line draws as the fixture's plain line.
fn line_fill_and_step_family() -> EditFamily {
    use crate::data_config::{LineFill, LineInterpolation};
    let mut config = baseline();
    config.legend.visible = false;
    EditFamily {
        family: "line fill and step",
        config,
        series: declaration("s", "x", "a"),
        columns: no_columns,
        series_edits: vec![
            ("fill to baseline", |s| {
                edited_line(s).fill = Some(LineFill::ToBaseline(0.0));
            }),
            ("fill colour", |s| {
                edited_line(s).fill_color = Some(Color::new(0.1, 0.6, 0.2, 0.5));
            }),
            ("step post with fill", |s| {
                edited_line(s).interpolation = LineInterpolation::StepPost;
            }),
            ("step mid without fill", |s| {
                let line = edited_line(s);
                line.fill = None;
                line.interpolation = LineInterpolation::StepMid;
            }),
            ("back to linear", |s| {
                edited_line(s).interpolation = LineInterpolation::Linear;
            }),
        ],
        config_edits: Vec::new(),
        data_revision: true,
        selection_revision: true,
        stable: true,
        after: |family, r, id, config, _, last| {
            // Back to the original declaration: the plain line, pixel for
            // pixel.
            assert_eq!(last, frame(r, id, true).0, "{family}");
            let mut plain = declaration("s", "x", "a");
            edited_line(&mut plain).interpolation = LineInterpolation::Linear;
            r.set_chart_series(id, vec![plain]).unwrap();
            let (mut fresh, fresh_id) = fixture(config, true, false);
            assert_eq!(
                frame(r, id, true).0,
                frame(&mut fresh, fresh_id, true).0,
                "{family}"
            );
        },
    }
}

/// A stem edit (#206) is a series declaration change (add stems, baseline,
/// width, dash, direction, colour, remove); removing the stems restores
/// the plain markers, pixel for pixel.
fn stem_family() -> EditFamily {
    use crate::data_config::{CategoryBarDirection, ScatterShape, Stem};
    let mut config = baseline();
    config.legend.visible = false;
    let mut series = declaration("s", "x", "a");
    series.render_type = DataRenderType::Xy(crate::data_config::XySeries::scatter(
        DataScatterStyleConfig::new()
            .with_point_color(Color::new(0.1, 0.3, 0.8, 1.0))
            .with_point_shape(ScatterShape::CircleFilled)
            .with_point_size(5.0)
            .with_point_style_table(None)
            .with_point_style_index_column(None)
            .with_point_style_overrides(None)
            .with_point_color_map(None)
            .with_point_size_map(None),
    ));
    EditFamily {
        family: "stem",
        config,
        series,
        columns: no_columns,
        series_edits: vec![
            ("add stems", |s| {
                *edited_stem(s) = Some(
                    Stem::new()
                        .with_baseline(0.0)
                        .with_direction(CategoryBarDirection::Vertical)
                        .with_color(Color::new(0.8, 0.1, 0.1, 1.0))
                        .with_width(2.0)
                        .with_line_style(crate::line::LineStylePreset::Solid),
                );
            }),
            ("baseline", |s| {
                edited_stem(s).as_mut().unwrap().baseline = 0.4
            }),
            ("width", |s| edited_stem(s).as_mut().unwrap().width = 4.0),
            ("dash", |s| {
                edited_stem(s).as_mut().unwrap().line_style = crate::line::LineStylePreset::Dash;
            }),
            ("horizontal", |s| {
                edited_stem(s).as_mut().unwrap().direction = CategoryBarDirection::Horizontal;
            }),
            ("colour", |s| {
                edited_stem(s).as_mut().unwrap().color = Color::new(0.1, 0.7, 0.2, 1.0);
            }),
            ("remove", |s| *edited_stem(s) = None),
        ],
        config_edits: Vec::new(),
        data_revision: true,
        selection_revision: false,
        stable: false,
        after: |family, _, _, _, plain, last| {
            assert_eq!(
                last, plain,
                "{family}: removing the stems restores the markers"
            );
        },
    }
}

/// A polar heatmap (#208) follows its chart's polar options and colourbar:
/// zero angle, direction, unit, sector, hole, ray angle, the colour map and
/// its range.
fn polar_heatmap_family() -> EditFamily {
    use crate::data_config::{
        ContourConfig, DataLineStyleConfig, FieldFillConfig, FieldSeries, FillMode, GridLayout,
        MatrixOrientation, MatrixRef, Shading,
    };
    let mut config = baseline_with_colorbar();
    config.legend.visible = false;
    config.left_y.min = 0.0;
    config.left_y.max = 3.0;
    config.set_polar(Some(crate::PolarOptions::default()));
    let mut series = declaration("field", "gx", "gy");
    series.render_type = DataRenderType::Field(
        FieldSeries::new(
            MatrixRef::new(
                vec!["z0".into(), "z1".into(), "z2".into(), "z3".into()],
                MatrixOrientation::ColumnsAreX,
            )
            .with_grid_layout(GridLayout::Edges),
        )
        .with_fill(Some(
            FieldFillConfig::new()
                .with_mode(FillMode::Continuous)
                .with_shading(Shading::Flat)
                .with_opacity(1.0),
        ))
        .with_contour(Some(ContourConfig::new(
            vec![0.5],
            DataLineStyleConfig::default(),
        ))),
    );
    let mut config_edits: Vec<(&'static str, fn(&mut Config))> = vec![
        ("zero_angle_degrees", |c| {
            c.polar_mut().unwrap().zero_angle_degrees = 90.0;
        }),
        ("clockwise", |c| c.polar_mut().unwrap().clockwise = true),
        ("angle_unit", |c| {
            c.polar_mut().unwrap().angle_unit = crate::AngleUnit::Radians;
        }),
        ("angle_unit back", |c| {
            c.polar_mut().unwrap().angle_unit = crate::AngleUnit::Degrees;
        }),
        ("sector", |c| {
            c.polar_mut().unwrap().sector = Some([0.0, 200.0])
        }),
        ("inner_radius_fraction", |c| {
            c.polar_mut().unwrap().inner_radius_fraction = 0.3;
        }),
        ("radial_label_angle_degrees", |c| {
            c.polar_mut().unwrap().radial_label_angle_degrees = Some(45.0);
        }),
        // #417: the layout's skip count.
        ("radius_labels_skipped", |c| {
            c.polar_mut().unwrap().radius_labels_skipped = Some(1);
        }),
    ];
    config_edits.extend(family_colormap_edits());
    EditFamily {
        family: "polar heatmap",
        config,
        series,
        columns: |r| {
            let column = |v: Vec<f64>| v;
            r.add_column("gx", &column(vec![0.0, 90.0, 180.0, 270.0, 360.0]))
                .unwrap();
            r.add_column("gy", &column(vec![0.0, 1.0, 2.0, 3.0]))
                .unwrap();
            for i in 0..4 {
                let base = f64::from(i) * 0.2;
                r.add_column(
                    &format!("z{i}"),
                    &column(vec![0.1 + base, 0.4 + base, 0.2 + base]),
                )
                .unwrap();
            }
        },
        series_edits: Vec::new(),
        config_edits,
        data_revision: false,
        selection_revision: false,
        stable: false,
        after: nothing_after,
    }
}

/// A triangle mesh (#210): fill, contour and value edits of the series,
/// then colourbar and range edits of the chart; the mesh's group 2 is
/// rebuilt from its signature, the pool untouched.
fn tri_mesh_family() -> EditFamily {
    use crate::data_config::{
        ContourConfig, DataLineStyleConfig, FieldFillConfig, FillMode, Shading,
    };
    use crate::{MeshValueLocation, MeshValues, TriMeshSeries};
    let mut config = baseline_with_colorbar();
    config.legend.visible = false;
    let mut series = declaration("mesh", "mx", "my");
    series.render_type = DataRenderType::TriMesh(
        TriMeshSeries::new("tris", MeshValues::new("mv", MeshValueLocation::Vertices)).with_fill(
            Some(
                FieldFillConfig::new()
                    .with_mode(FillMode::Continuous)
                    .with_shading(Shading::Interpolated)
                    .with_opacity(1.0),
            ),
        ),
    );
    let mut config_edits: Vec<(&'static str, fn(&mut Config))> = family_colormap_edits().to_vec();
    config_edits.push(("x range", |c| c.bottom_x.max = 2.0));
    EditFamily {
        family: "triangle mesh",
        config,
        series,
        columns: |r| {
            let column = |v: Vec<f64>| v;
            r.add_column("mx", &column(vec![0.15, 0.95, 0.95, 0.15, 0.55]))
                .unwrap();
            r.add_column("my", &column(vec![0.15, 0.15, 0.95, 0.95, 0.55]))
                .unwrap();
            r.add_column("mv", &column(vec![0.1, 0.4, 0.9, 0.3, 0.6]))
                .unwrap();
            r.add_column("faces", &column(vec![0.2, 0.4, 0.6, 0.8]))
                .unwrap();
            r.upsert_triangles(
                "tris",
                &crate::TriangleSource {
                    indices: &vec![0u32, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4],
                },
            )
            .unwrap();
        },
        series_edits: vec![
            ("opacity", |s| {
                edited_mesh(s).fill.as_mut().unwrap().opacity = 0.5
            }),
            ("contours", |s| {
                edited_mesh(s).contour = Some(ContourConfig::new(
                    vec![0.25, 0.5, 0.75],
                    DataLineStyleConfig::new().with_line_width(2.0),
                ))
            }),
            ("contour width", |s| {
                edited_mesh(s).contour.as_mut().unwrap().line.line_width = 4.0
            }),
            ("bands", |s| {
                edited_mesh(s).fill.as_mut().unwrap().mode = FillMode::Bands
            }),
            ("contours only", |s| edited_mesh(s).fill = None),
            ("face values", |s| {
                let m = edited_mesh(s);
                m.contour = None;
                m.fill = Some(
                    FieldFillConfig::new()
                        .with_mode(FillMode::Continuous)
                        .with_shading(Shading::Flat)
                        .with_opacity(1.0),
                );
                m.values = MeshValues::new("faces", MeshValueLocation::Faces);
            }),
        ],
        config_edits,
        data_revision: false,
        selection_revision: false,
        stable: false,
        after: nothing_after,
    }
}

/// A streamline series' `arrows` and `color_map`: each edit is a data
/// declaration change, and an identical re-declaration keeps the frame.
fn streamline_family() -> EditFamily {
    use crate::data_config::{DataLineStyleConfig, PointColorMap, StreamlineArrows};
    let mut config = baseline_with_colorbar();
    config.legend.visible = false;
    let mut series = declaration("s", "x", "a");
    series.render_type = DataRenderType::Streamlines(StreamlineSeries::new(
        DataLineStyleConfig::new().with_line_width(1.5),
    ));
    EditFamily {
        family: "streamlines",
        config,
        series,
        columns: no_columns,
        series_edits: vec![
            ("arrows", |s| {
                edited_streamlines(s).arrows = Some(
                    StreamlineArrows::new()
                        .with_spacing_px(40.0)
                        .with_head_length_px(9.0)
                        .with_head_width_px(8.0),
                );
            }),
            ("arrow spacing", |s| {
                if let Some(arrows) = &mut edited_streamlines(s).arrows {
                    arrows.spacing_px = 25.0;
                }
            }),
            ("head width", |s| {
                if let Some(arrows) = &mut edited_streamlines(s).arrows {
                    arrows.head_width_px = 12.0;
                }
            }),
            ("colour map", |s| {
                edited_streamlines(s).color_map = Some(PointColorMap::new("a"));
            }),
            ("no arrows", |s| edited_streamlines(s).arrows = None),
            ("no colour map", |s| edited_streamlines(s).color_map = None),
        ],
        config_edits: Vec::new(),
        data_revision: true,
        selection_revision: false,
        stable: true,
        after: nothing_after,
    }
}

/// A Feynman diagram (#234): topology, position, label, bend and style
/// edits of the series, and axis, area and selection edits of the chart;
/// the canvas re-rasters through its signature.
fn feynman_family() -> EditFamily {
    use crate::{FeynmanSeries, FeynmanVertex, ParticleLine, Propagator, VertexRole};
    let mut config = baseline();
    config.legend.visible = false;
    let vertex = |id: &str, role, at: [f64; 2]| {
        let mut v = FeynmanVertex::new(id, role);
        v.at = Some(at);
        v
    };
    let mut series = declaration("d", "", "");
    series.x_column = String::new();
    series.y_column = String::new();
    series.render_type = DataRenderType::Feynman(
        FeynmanSeries::new()
            .with_vertices(vec![
                vertex("in", VertexRole::Incoming, [0.15, 0.6]),
                vertex("a", VertexRole::Internal, [0.4, 0.55]),
                vertex("b", VertexRole::Internal, [0.7, 0.55]),
                vertex("out", VertexRole::Outgoing, [0.95, 0.6]),
            ])
            .with_propagators(vec![
                Propagator::new("p", "in", "a", ParticleLine::Fermion),
                Propagator::new("g", "a", "b", ParticleLine::Photon),
                Propagator::new("q", "b", "out", ParticleLine::Fermion),
            ]),
    );
    EditFamily {
        family: "Feynman diagram",
        config,
        series,
        columns: no_columns,
        series_edits: vec![
            ("a gluon joins", |s| {
                edited_diagram(s).propagators.push(Propagator::new(
                    "glue",
                    "a",
                    "b",
                    ParticleLine::Gluon,
                ))
            }),
            ("a vertex moves", |s| {
                edited_diagram(s).vertices[1].at = Some([0.35, 0.3])
            }),
            ("a label", |s| {
                edited_diagram(s).propagators[1].label =
                    Some(RichText::plain("γ", Color::BLACK, 14.0, ""))
            }),
            ("a label moves", |s| {
                edited_diagram(s).propagators[1].label_offset = [6.0, -4.0]
            }),
            ("a bend", |s| {
                edited_diagram(s).propagators[0].bend = Some(60.0)
            }),
            ("the line colour", |s| {
                edited_diagram(s).style.color = Color::from_rgb8(200, 30, 30)
            }),
            ("the line width", |s| edited_diagram(s).style.width = 3.0),
        ],
        config_edits: vec![
            ("x range", |c| c.bottom_x.max = 1.4),
            ("y range", |c| c.left_y.min = -0.2),
            ("a picked vertex", |c| {
                c.picked_data = Some(crate::config::DataSelectionsConfig::new().with_refs(vec![
                    crate::config::PickedDataRef::FeynmanVertex {
                        source_id: None,
                        series_id: "d".into(),
                        vertex_index: 1,
                    },
                ]))
            }),
            ("a picked label", |c| {
                c.picked_data = Some(crate::config::DataSelectionsConfig::new().with_refs(vec![
                    crate::config::PickedDataRef::FeynmanLabel {
                        source_id: None,
                        series_id: "d".into(),
                        part: crate::FeynmanLabelPart::Propagator,
                        index: 1,
                    },
                ]))
            }),
            ("a narrower plot", |c| c.left_y.out_margin = 60.0),
        ],
        data_revision: false,
        selection_revision: false,
        stable: false,
        after: nothing_after,
    }
}

/// Every family's series edits, then its chart edits, on one renderer
/// (#341). Each first frame after an edit equals a fresh renderer's with
/// the final state, differs from the frame before (the edit is visible),
/// and re-uploads nothing: the pool keeps its generation and its bytes. A
/// failure names the family and the edit.
#[test]
fn series_family_edits_refresh_first_frame_without_reupload() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for family in [
        line_fill_and_step_family(),
        stem_family(),
        polar_heatmap_family(),
        tri_mesh_family(),
        streamline_family(),
        feynman_family(),
    ] {
        let f = family.family;
        let mut config = family.config.clone();
        let mut series = family.series.clone();
        let (mut r, id) = edit_fixture(&family, &config, &series);
        let (first, _) = frame(&mut r, id, true);
        let mut previous = first.clone();
        let generation = r.pool.generation();
        let used_bytes = r.pool.used_bytes();
        for (name, apply) in &family.series_edits {
            apply(&mut series);
            let revisions = r.chart_states[&id].revisions;
            r.set_chart_series(id, vec![series.clone()]).unwrap();
            let updated = r.chart_states[&id].revisions;
            if family.data_revision {
                assert_ne!(
                    updated.data, revisions.data,
                    "{f}: {name}: a render_type edit is a data declaration change"
                );
                assert_eq!(updated.view, revisions.view, "{f}: {name}: no view replay");
            }
            if family.selection_revision {
                assert_eq!(updated.selection, revisions.selection, "{f}: {name}");
            }
            let (actual, _) = frame(&mut r, id, true);
            let (mut fresh, fresh_id) = edit_fixture(&family, &config, &series);
            let (expected, _) = frame(&mut fresh, fresh_id, true);
            assert_eq!(
                actual, expected,
                "{f}: {name}: first frame must match a fresh renderer"
            );
            assert_ne!(actual, previous, "{f}: {name}: the edit must be visible");
            previous = actual;
            assert_eq!(r.pool.generation(), generation, "{f}: {name}: no re-upload");
            assert_eq!(r.pool.used_bytes(), used_bytes, "{f}: {name}");
            if family.stable {
                // An identical re-declaration leaves the data revision and
                // the frame.
                let revisions = r.chart_states[&id].revisions;
                r.set_chart_series(id, vec![series.clone()]).unwrap();
                assert_eq!(
                    r.chart_states[&id].revisions.data, revisions.data,
                    "{f}: {name}"
                );
                assert_eq!(frame(&mut r, id, true).0, expected, "{f}: {name}: stable");
            }
        }
        for (name, apply) in &family.config_edits {
            apply(&mut config);
            r.set_chart_config(id, config.clone()).unwrap();
            let (actual, _) = frame(&mut r, id, true);
            let (mut fresh, fresh_id) = edit_fixture(&family, &config, &series);
            let (expected, _) = frame(&mut fresh, fresh_id, true);
            assert_eq!(
                actual, expected,
                "{f}: {name}: first frame must match a fresh renderer"
            );
            assert_ne!(actual, previous, "{f}: {name}: the edit must be visible");
            previous = actual;
            assert_eq!(r.pool.generation(), generation, "{f}: {name}: no re-upload");
            assert_eq!(r.pool.used_bytes(), used_bytes, "{f}: {name}");
        }
        (family.after)(f, &mut r, id, &config, &first, &previous);
    }
}

/// SSOT invalidation of a 3D point vector (#211). Each series edit (`w`,
/// `z_column`, the scale, the pivot, the widths, the head, `min_length_px`
/// and the colour map) is a data declaration change with no view replay
/// whose first frame matches a fresh renderer's, is visible, re-uploads
/// nothing and is stable when declared again. Each camera, `right_y` and
/// `picked_data` edit is a config change whose first frame matches a fresh
/// renderer's, is visible and keeps the series' scratch: its sources are
/// the same allocation, so group 2 was not rebuilt.
#[test]
fn vector_3d_edits_refresh_first_frame_without_reupload() {
    use crate::data_config::{
        VectorColorMap, VectorComponents, VectorPivot, VectorScale, VectorStyle,
    };
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = baseline_with_colorbar();
    config.legend.visible = false;
    config.set_view_3d(Some(crate::View3d::default()));
    let mut series = declaration("s", "x", "a");
    series.z_column = Some("zc".into());
    series.render_type = DataRenderType::Vector(
        VectorSeries::new(VectorComponents::Points {
            u: "u".into(),
            v: "v".into(),
            w: Some("w".into()),
        })
        .with_style(
            VectorStyle::new()
                .with_color(Color::new(0.8, 0.1, 0.1, 1.0))
                .with_width_px(2.0)
                .with_scale(VectorScale::Data { factor: 0.15 })
                .with_pivot(VectorPivot::Tail)
                .with_head_length_px(8.0)
                .with_head_width_px(7.0)
                .with_min_length_px(0.0)
                .with_color_map(None)
                .with_auto_scale(false),
        ),
    );
    let add_columns = |r: &mut Renderer| {
        let column = |v: [f32; 8]| v.to_vec();
        for (id, data) in [
            ("zc", [0.3, 0.5, 0.7, 0.4, 0.6, 0.3, 0.5, 0.4]),
            ("zc2", [0.6, 0.3, 0.4, 0.7, 0.3, 0.5, 0.6, 0.7]),
            ("u", [1.0, -0.5, 0.2, 0.8, -1.0, 0.3, 0.5, 0.1]),
            ("v", [0.2, 1.0, -0.8, 0.1, 0.4, -0.2, 0.6, 0.3]),
            ("w", [0.5, -0.3, 0.9, -1.0, 0.2, 0.7, -0.4, 0.1]),
            ("w2", [-0.6, 0.8, -0.2, 0.4, -0.9, 0.1, 0.5, -0.3]),
        ] {
            r.add_column(id, &column(data)).unwrap();
        }
    };
    // The fixture registers a flat line series, which a 3D chart refuses:
    // register flat, declare the arrows, then turn the chart 3D.
    let fixture_with_arrows = |c: &Config, s: &SeriesConfig| {
        let mut flat = c.clone();
        flat.set_view_3d(None);
        let (mut r, id) = fixture(&flat, true, false);
        add_columns(&mut r);
        r.set_chart_series(id, vec![s.clone()]).unwrap();
        r.set_chart_config(id, c.clone()).unwrap();
        (r, id)
    };
    let (mut r, id) = fixture_with_arrows(&config, &series);
    let (mut previous, _) = frame(&mut r, id, true);
    let generation = r.pool.generation();
    let used_bytes = r.pool.used_bytes();

    type SeriesEdit = fn(&mut SeriesConfig);
    fn style(series: &mut SeriesConfig) -> &mut VectorStyle {
        match &mut series.render_type {
            DataRenderType::Vector(VectorSeries { style, .. }) => style,
            _ => unreachable!(),
        }
    }
    let series_edits: [(&str, SeriesEdit); 10] = [
        ("w", |s| {
            if let DataRenderType::Vector(VectorSeries {
                components: VectorComponents::Points { w, .. },
                ..
            }) = &mut s.render_type
            {
                *w = Some("w2".into());
            }
        }),
        ("z_column", |s| s.z_column = Some("zc2".into())),
        ("data factor", |s| {
            style(s).scale = VectorScale::Data { factor: 0.25 }
        }),
        ("pixels", |s| {
            style(s).scale = VectorScale::Pixels { px_per_unit: 40.0 }
        }),
        ("pivot", |s| style(s).pivot = VectorPivot::Middle),
        ("width", |s| style(s).width_px = 4.0),
        ("head length", |s| style(s).head_length_px = 14.0),
        ("head width", |s| style(s).head_width_px = 12.0),
        ("min length", |s| style(s).min_length_px = 30.0),
        ("colour map", |s| {
            style(s).color_map = Some(VectorColorMap::Column("zc".into()))
        }),
    ];
    for (name, apply) in series_edits {
        apply(&mut series);
        let revisions = r.chart_states[&id].revisions;
        r.set_chart_series(id, vec![series.clone()]).unwrap();
        let updated = r.chart_states[&id].revisions;
        assert_ne!(
            updated.data, revisions.data,
            "{name}: a render_type edit is a data declaration change"
        );
        assert_eq!(updated.view, revisions.view, "{name}: no view replay");
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = fixture_with_arrows(&config, &series);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        assert_eq!(
            actual, expected,
            "{name}: first frame must match a fresh renderer"
        );
        assert_ne!(actual, previous, "{name}: the edit must be visible");
        previous = actual;
        assert_eq!(r.pool.generation(), generation, "{name}: no re-upload");
        assert_eq!(r.pool.used_bytes(), used_bytes, "{name}");
        let revisions = r.chart_states[&id].revisions;
        r.set_chart_series(id, vec![series.clone()]).unwrap();
        assert_eq!(r.chart_states[&id].revisions.data, revisions.data, "{name}");
        assert_eq!(frame(&mut r, id, true).0, expected, "{name}: stable");
    }

    let config_edits: [(&str, fn(&mut Config)); 7] = [
        ("orbit_view", |c| {
            c.orbit_view(40.0, 15.0);
        }),
        // A zoom below the reference distance keeps an orthographic box at
        // its fitted size, so it moves nothing; only rounding could change
        // a pixel, and Metal and DX12 draw the same image: perspective
        // first, as for the cartoon.
        ("projection", |c| {
            c.view_3d_mut().unwrap().projection = crate::view3d::Projection3d::Perspective;
        }),
        ("zoom_view", |c| {
            c.zoom_view(1.4);
        }),
        ("box_aspect", |c| {
            c.view_3d_mut().unwrap().box_aspect = Some([1.0, 0.7, 0.5]);
        }),
        ("right_y range", |c| {
            c.right_y.min = 0.0;
            c.right_y.max = 1.5;
        }),
        ("right_y scale", |c| {
            c.right_y.min = 0.1;
            c.right_y.scale = AxisScale::Logarithmic;
        }),
        ("picked_data", |c| {
            c.picked_data = Some(crate::DataSelectionsConfig::new().with_refs(vec![
                crate::PickedDataRef::Point {
                    source_id: None,
                    series_id: "s".into(),
                    point_index: 2,
                },
            ]));
        }),
    ];
    for (name, apply) in config_edits {
        let sources = Arc::clone(&r.vector_cache["s"].sources);
        apply(&mut config);
        r.set_chart_config(id, config.clone()).unwrap();
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = fixture_with_arrows(&config, &series);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        assert_eq!(
            actual, expected,
            "{name}: first frame must match a fresh renderer"
        );
        assert_ne!(actual, previous, "{name}: the edit must be visible");
        previous = actual;
        assert!(
            Arc::ptr_eq(&sources, &r.vector_cache["s"].sources),
            "{name}: the vector scratch is reused"
        );
        assert_eq!(r.pool.generation(), generation, "{name}: no re-upload");
        assert_eq!(r.pool.used_bytes(), used_bytes, "{name}");
    }
}

/// A molecule on a 3D chart (#560): each style, column and bond edit is a
/// data declaration change with no view replay whose first frame matches a
/// fresh renderer's, is visible and re-uploads nothing; each camera and
/// `picked_data` edit (an atom, then a bond) is a config change whose first
/// frame matches a fresh renderer's, is visible and keeps the series'
/// scratch.
#[test]
fn molecule_edits_refresh_first_frame_without_reupload() {
    use crate::{
        MoleculeBonds, MoleculeColor, MoleculeRepresentation, MoleculeSeries, MoleculeStyle,
    };
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = baseline_with_colorbar();
    config.legend.visible = false;
    config.set_view_3d(Some(crate::View3d::default()));
    let mut series = declaration("s", "mx", "my");
    series.z_column = Some("mz".into());
    series.render_type = DataRenderType::Molecule(
        MoleculeSeries::new("el")
            .with_radius(Some("mr".into()))
            .with_value(Some("mv".into()))
            .with_bonds(Some(MoleculeBonds::new("b0", "b1")))
            .with_style(Some(MoleculeStyle::new().with_bond_radius(0.015))),
    );
    let add_columns = |r: &mut Renderer| {
        for (id, data) in [
            ("mx", vec![0.3, 0.4, 0.5, 0.6, 0.7, 0.45, 0.55]),
            ("my", vec![0.5, 0.6, 0.5, 0.6, 0.5, 0.35, 0.35]),
            ("mz", vec![0.5, 0.55, 0.5, 0.45, 0.5, 0.6, 0.4]),
            ("mz2", vec![0.4, 0.45, 0.6, 0.55, 0.4, 0.5, 0.5]),
            ("el", vec![6.0, 6.0, 8.0, 6.0, 7.0, 1.0, 1.0]),
            ("el2", vec![8.0, 7.0, 6.0, 16.0, 6.0, 1.0, 1.0]),
            ("mr", vec![0.04; 7]),
            ("mv", vec![0.1, 0.3, 0.5, 0.7, 0.9, 0.2, 0.8]),
            ("b0", vec![0.0, 1.0, 2.0, 3.0, 1.0, 3.0]),
            ("b1", vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
            ("b1x", vec![1.0, 2.0, 3.0, 4.0, 6.0, 5.0]),
        ] {
            r.add_column(id, &data).unwrap();
        }
    };
    // The fixture registers a flat line series, which a 3D chart refuses:
    // register flat, declare the molecule, then turn the chart 3D.
    let fixture_with_molecule = |c: &Config, s: &SeriesConfig| {
        let mut flat = c.clone();
        flat.set_view_3d(None);
        let (mut r, id) = fixture(&flat, true, false);
        add_columns(&mut r);
        r.set_chart_series(id, vec![]).unwrap();
        r.set_chart_config(id, c.clone()).unwrap();
        r.set_chart_series(id, vec![s.clone()]).unwrap();
        (r, id)
    };
    let (mut r, id) = fixture_with_molecule(&config, &series);
    let (mut previous, _) = frame(&mut r, id, true);
    let generation = r.pool.generation();
    let used_bytes = r.pool.used_bytes();

    type SeriesEdit = fn(&mut SeriesConfig);
    fn molecule(series: &mut SeriesConfig) -> &mut MoleculeSeries {
        match &mut series.render_type {
            DataRenderType::Molecule(molecule) => molecule,
            _ => unreachable!(),
        }
    }
    fn style(series: &mut SeriesConfig) -> &mut MoleculeStyle {
        molecule(series).style.as_mut().unwrap()
    }
    let series_edits: [(&str, SeriesEdit); 11] = [
        ("representation", |s| {
            style(s).representation = MoleculeRepresentation::Licorice
        }),
        ("bond radius", |s| style(s).bond_radius = 0.03),
        ("ball and stick", |s| {
            style(s).representation = MoleculeRepresentation::BallAndStick
        }),
        ("atom scale", |s| style(s).atom_scale = 0.6),
        ("uniform colour", |s| {
            style(s).color = MoleculeColor::Uniform(Color::new(0.1, 0.6, 0.2, 1.0))
        }),
        ("value colour", |s| style(s).color = MoleculeColor::Value),
        ("material", |s| style(s).material = crate::Material::Flat),
        ("elements", |s| {
            style(s).color = MoleculeColor::Element;
            molecule(s).elements = "el2".into();
        }),
        ("z_column", |s| s.z_column = Some("mz2".into())),
        ("bond column", |s| {
            molecule(s).bonds = Some(MoleculeBonds::new("b0", "b1x"))
        }),
        ("no bonds", |s| molecule(s).bonds = None),
    ];
    for (name, apply) in series_edits {
        apply(&mut series);
        let revisions = r.chart_states[&id].revisions;
        r.set_chart_series(id, vec![series.clone()]).unwrap();
        let updated = r.chart_states[&id].revisions;
        assert_ne!(
            updated.data, revisions.data,
            "{name}: a render_type edit is a data declaration change"
        );
        assert_eq!(updated.view, revisions.view, "{name}: no view replay");
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = fixture_with_molecule(&config, &series);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        assert_eq!(
            actual, expected,
            "{name}: first frame must match a fresh renderer"
        );
        assert_ne!(actual, previous, "{name}: the edit must be visible");
        previous = actual;
        assert_eq!(r.pool.generation(), generation, "{name}: no re-upload");
        assert_eq!(r.pool.used_bytes(), used_bytes, "{name}");
        let revisions = r.chart_states[&id].revisions;
        r.set_chart_series(id, vec![series.clone()]).unwrap();
        assert_eq!(r.chart_states[&id].revisions.data, revisions.data, "{name}");
        assert_eq!(frame(&mut r, id, true).0, expected, "{name}: stable");
    }
    // Bonds back for the bond selection below.
    molecule(&mut series).bonds = Some(MoleculeBonds::new("b0", "b1"));
    r.set_chart_series(id, vec![series.clone()]).unwrap();
    previous = frame(&mut r, id, true).0;

    let config_edits: [(&str, fn(&mut Config)); 11] = [
        ("orbit_view", |c| {
            c.orbit_view(40.0, 15.0);
        }),
        // A zoom below the reference distance keeps an orthographic box at
        // its fitted size, so it moves nothing; only rounding could change
        // a pixel, and Metal and DX12 draw the same image: perspective
        // first, as for the cartoon.
        ("projection", |c| {
            c.view_3d_mut().unwrap().projection = crate::view3d::Projection3d::Perspective;
        }),
        ("zoom_view", |c| {
            c.zoom_view(1.4);
        }),
        // The lighting of the panel (#564): each effect on, a parameter
        // edit, and off again, redraw the cached composite.
        ("depth_cue", |c| {
            c.view_3d_mut().unwrap().depth_cue = Some(
                crate::view3d::DepthCue::new()
                    .with_start(0.0)
                    .with_strength(0.9),
            );
        }),
        ("depth_cue colour", |c| {
            c.view_3d_mut().unwrap().depth_cue = Some(
                crate::view3d::DepthCue::new()
                    .with_start(0.0)
                    .with_strength(0.9)
                    .with_color(Some(crate::Color::rgb(0.0, 0.0, 0.0))),
            );
        }),
        ("outline", |c| {
            c.view_3d_mut().unwrap().outline = Some(crate::view3d::Outline3d::new());
        }),
        ("outline width", |c| {
            c.view_3d_mut().unwrap().outline =
                Some(crate::view3d::Outline3d::new().with_width(3.0));
        }),
        ("ambient_occlusion", |c| {
            c.view_3d_mut().unwrap().ambient_occlusion = Some(
                crate::view3d::AmbientOcclusion::new()
                    .with_radius(30.0)
                    .with_strength(1.0),
            );
        }),
        ("lighting off", |c| {
            let view = c.view_3d_mut().unwrap();
            view.depth_cue = None;
            view.outline = None;
            view.ambient_occlusion = None;
        }),
        ("picked atom", |c| {
            c.picked_data = Some(crate::DataSelectionsConfig::new().with_refs(vec![
                crate::PickedDataRef::Point {
                    source_id: None,
                    series_id: "s".into(),
                    point_index: 2,
                },
            ]));
        }),
        ("picked bond", |c| {
            c.picked_data = Some(crate::DataSelectionsConfig::new().with_refs(vec![
                crate::PickedDataRef::MoleculeBond {
                    source_id: None,
                    series_id: "s".into(),
                    bond_index: 4,
                },
            ]));
        }),
    ];
    for (name, apply) in config_edits {
        let sources = Arc::clone(&r.molecule_cache["s"].sources);
        apply(&mut config);
        r.set_chart_config(id, config.clone()).unwrap();
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = fixture_with_molecule(&config, &series);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        assert_eq!(
            actual, expected,
            "{name}: first frame must match a fresh renderer"
        );
        // The fixture's atoms stand apart, with no crease or pocket to
        // occlude: its occlusion edit draws the same pixels, and
        // `lighting_render.rs` shows it on a packed scene.
        if name != "ambient_occlusion" {
            assert_ne!(actual, previous, "{name}: the edit must be visible");
        }
        previous = actual;
        if !matches!(name, "orbit_view" | "zoom_view" | "projection") {
            assert!(
                Arc::ptr_eq(&sources, &r.molecule_cache["s"].sources),
                "{name}: the molecule scratch is reused"
            );
        }
        assert_eq!(r.pool.generation(), generation, "{name}: no re-upload");
        assert_eq!(r.pool.used_bytes(), used_bytes, "{name}");
    }
}

/// A cartoon on a 3D chart (#562): each style and column edit is a data
/// declaration change with no view replay whose first frame matches a
/// fresh renderer's, is visible and re-uploads nothing; each camera and
/// `picked_data` edit is a config change whose first frame matches a fresh
/// renderer's, is visible and keeps the series' scratch.
#[test]
fn cartoon_edits_refresh_first_frame_without_reupload() {
    use crate::{CartoonColor, CartoonHelix, CartoonSeries, CartoonStyle};
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = baseline_with_colorbar();
    config.legend.visible = false;
    config.set_view_3d(Some(crate::View3d::default()));
    let mut series = declaration("s", "cx", "cy");
    series.z_column = Some("cz".into());
    let small = CartoonStyle::new()
        .with_tube_radius(0.008)
        .with_ribbon_width(0.04)
        .with_ribbon_thickness(0.01)
        .with_arrow_width(0.065)
        .with_cylinder_radius(0.04)
        .with_nucleic_radius(0.02);
    series.render_type = DataRenderType::Cartoon(
        CartoonSeries::new("ss")
            .with_chain(Some("ch".into()))
            .with_value(Some("cv".into()))
            .with_style(Some(small)),
    );
    let add_columns = |r: &mut Renderer| {
        // A helix of six residues and a strand of four, one chain.
        let n = 12;
        let mut x = Vec::new();
        let mut y = Vec::new();
        let mut z = Vec::new();
        for k in 0..n {
            if k < 6 {
                let a = (100.0 * k as f64).to_radians();
                x.push(0.25 + 0.04 * k as f64);
                y.push(0.4 + 0.06 * a.cos());
                z.push(0.5 + 0.06 * a.sin());
            } else {
                x.push(0.75 - 0.08 * (k - 6) as f64);
                y.push(0.65);
                z.push(0.45 + if k % 2 == 0 { 0.02 } else { -0.02 });
            }
        }
        let z2: Vec<f64> = z.iter().map(|v| v + 0.1).collect();
        let ss = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 2.0, 2.0, 2.0, 2.0, 0.0];
        let ss2 = [0.0; 12];
        let ch = [0.0; 12];
        let ch2 = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        let cv: Vec<f64> = (0..n).map(|k| k as f64 / n as f64).collect();
        for (id, data) in [
            ("cx", x),
            ("cy", y),
            ("cz", z),
            ("cz2", z2),
            ("ss", ss.to_vec()),
            ("ss2", ss2.to_vec()),
            ("ch", ch.to_vec()),
            ("ch2", ch2.to_vec()),
            ("cv", cv),
        ] {
            r.add_column(id, &data).unwrap();
        }
    };
    let fixture_with_cartoon = |c: &Config, s: &SeriesConfig| {
        let mut flat = c.clone();
        flat.set_view_3d(None);
        let (mut r, id) = fixture(&flat, true, false);
        add_columns(&mut r);
        r.set_chart_series(id, vec![]).unwrap();
        r.set_chart_config(id, c.clone()).unwrap();
        r.set_chart_series(id, vec![s.clone()]).unwrap();
        (r, id)
    };
    let (mut r, id) = fixture_with_cartoon(&config, &series);
    let (mut previous, _) = frame(&mut r, id, true);
    let generation = r.pool.generation();
    let used_bytes = r.pool.used_bytes();

    type SeriesEdit = fn(&mut SeriesConfig);
    fn cartoon(series: &mut SeriesConfig) -> &mut CartoonSeries {
        match &mut series.render_type {
            DataRenderType::Cartoon(cartoon) => cartoon,
            _ => unreachable!(),
        }
    }
    fn style(series: &mut SeriesConfig) -> &mut CartoonStyle {
        cartoon(series).style.as_mut().unwrap()
    }
    let series_edits: [(&str, SeriesEdit); 10] = [
        ("helix cylinder", |s| {
            style(s).helix = CartoonHelix::Cylinder
        }),
        ("tube radius", |s| style(s).tube_radius = 0.016),
        ("ribbon width", |s| {
            style(s).helix = CartoonHelix::Ribbon;
            style(s).ribbon_width = 0.06;
        }),
        ("arrow width", |s| style(s).arrow_width = 0.1),
        ("uniform colour", |s| {
            style(s).color = CartoonColor::Uniform(Color::new(0.1, 0.6, 0.2, 1.0))
        }),
        ("value colour", |s| style(s).color = CartoonColor::Value),
        ("material", |s| style(s).material = crate::Material::Flat),
        ("structure column", |s| {
            style(s).color = CartoonColor::Structure;
            cartoon(s).structure = "ss2".into();
        }),
        ("chain column", |s| cartoon(s).chain = Some("ch2".into())),
        ("z_column", |s| s.z_column = Some("cz2".into())),
    ];
    for (name, apply) in series_edits {
        apply(&mut series);
        let revisions = r.chart_states[&id].revisions;
        r.set_chart_series(id, vec![series.clone()]).unwrap();
        let updated = r.chart_states[&id].revisions;
        assert_ne!(
            updated.data, revisions.data,
            "{name}: a render_type edit is a data declaration change"
        );
        assert_eq!(updated.view, revisions.view, "{name}: no view replay");
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = fixture_with_cartoon(&config, &series);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        assert_eq!(
            actual, expected,
            "{name}: first frame must match a fresh renderer"
        );
        assert_ne!(actual, previous, "{name}: the edit must be visible");
        previous = actual;
        assert_eq!(r.pool.generation(), generation, "{name}: no re-upload");
        assert_eq!(r.pool.used_bytes(), used_bytes, "{name}");
        let revisions = r.chart_states[&id].revisions;
        r.set_chart_series(id, vec![series.clone()]).unwrap();
        assert_eq!(r.chart_states[&id].revisions.data, revisions.data, "{name}");
        assert_eq!(frame(&mut r, id, true).0, expected, "{name}: stable");
    }

    let config_edits: [(&str, fn(&mut Config)); 4] = [
        ("orbit_view", |c| {
            c.orbit_view(40.0, 15.0);
        }),
        // A zoom moves an orthographic cartoon nowhere (its triangles have
        // no pixel-sized antialiasing width): perspective first.
        ("projection", |c| {
            c.view_3d_mut().unwrap().projection = crate::view3d::Projection3d::Perspective;
        }),
        ("zoom_view", |c| {
            c.zoom_view(1.4);
        }),
        ("picked residue", |c| {
            c.picked_data = Some(crate::DataSelectionsConfig::new().with_refs(vec![
                crate::PickedDataRef::Point {
                    source_id: None,
                    series_id: "s".into(),
                    point_index: 2,
                },
            ]));
        }),
    ];
    for (name, apply) in config_edits {
        let sources = Arc::clone(&r.cartoon_cache["s"].sources);
        apply(&mut config);
        r.set_chart_config(id, config.clone()).unwrap();
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = fixture_with_cartoon(&config, &series);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        assert_eq!(
            actual, expected,
            "{name}: first frame must match a fresh renderer"
        );
        assert_ne!(actual, previous, "{name}: the edit must be visible");
        previous = actual;
        if !matches!(name, "orbit_view" | "zoom_view" | "projection") {
            assert!(
                Arc::ptr_eq(&sources, &r.cartoon_cache["s"].sources),
                "{name}: the cartoon scratch is reused"
            );
        }
        assert_eq!(r.pool.generation(), generation, "{name}: no re-upload");
        assert_eq!(r.pool.used_bytes(), used_bytes, "{name}");
    }
}

#[test]
fn ssot_edits_refresh_stream_first_frame_without_excess_work() {
    matrix(false, false);
}
#[test]
fn ssot_edits_reuse_packed_rows_only_when_valid() {
    matrix(false, true);
}

/// Every selection edit reaches the first frame through the selection
/// suffix alone, on the resident path and the stream path with and without
/// the packed cache. One renderer per path takes every case: each starts
/// from the baseline selection, redrawn and equal to the first baseline
/// frame, and is compared with a fresh-render oracle: a chart registered
/// with the final state on one shared oracle renderer per data path, whose
/// first frame has no invalidation history.
#[test]
fn ssot_selection_edits_replace_only_the_overlay() {
    use crate::config::{DataSelectionsConfig, PickedDataRef};
    let font = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let cases: &[(&str, fn(&mut DataSelectionsConfig))] = &[
        ("visible", |s| s.visible = false),
        ("highlight_color", |s| {
            s.highlight_color = Color::new(0.0, 0.0, 1.0, 1.0)
        }),
        ("outline_width_px", |s| s.outline_width_px = 5.0),
        ("point_radius_extra_px", |s| s.point_radius_extra_px = 8.0),
        ("point_index", |s| {
            if let PickedDataRef::Point { point_index, .. } = &mut s.refs[0] {
                *point_index = 5;
            }
        }),
        ("refs.clear", |s| s.refs.clear()),
    ];
    let mut base = baseline();
    base.picked_data = Some(
        DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
            source_id: None,
            series_id: "s".into(),
            point_index: 2,
        }]),
    );
    let edited = |name: &str, edit: fn(&mut DataSelectionsConfig)| {
        let mut c = base.clone();
        edit(c.picked_data.as_mut().unwrap());
        assert_ne!(c, base, "{name} must edit the selection");
        c
    };
    let series = || {
        let mut series = declaration("s", "x", "a");
        let line = super::super::extract_line(&series.render_type)
            .unwrap()
            .into_owned();
        series.render_type = DataRenderType::Xy(crate::data_config::XySeries::new(
            Some(
                DataScatterStyleConfig::new()
                    .with_point_color(Color::BLACK)
                    .with_point_size(4.0)
                    .with_point_shape(ScatterShape::CircleFilled)
                    .with_point_style_index_column(None)
                    .with_point_style_table(None)
                    .with_point_style_overrides(None)
                    .with_point_color_map(None)
                    .with_point_size_map(None),
            ),
            Some(line),
        ));
        series
    };
    let setup = |c: &Config, resident: bool, cache: bool| {
        let (mut r, id) = fixture(c, resident, cache);
        r.set_chart_series(id, vec![series()]).unwrap();
        (r, id)
    };
    // The oracle frames of every final state, per data path.
    let oracle = |resident: bool| -> Vec<Vec<u8>> {
        let (mut fresh, unused) = fixture(&base, resident, false);
        fresh.remove_chart(unused).unwrap();
        cases
            .iter()
            .map(|&(name, edit)| {
                let id = fresh
                    .register_chart(edited(name, edit), vec![series()])
                    .unwrap();
                let (expected, _) = frame(&mut fresh, id, resident);
                fresh.remove_chart(id).unwrap();
                expected
            })
            .collect()
    };
    let resident_oracle = oracle(true);
    let stream_oracle = oracle(false);
    for (resident, cache) in [(true, false), (false, false), (false, true)] {
        let expected_frames = if resident {
            &resident_oracle
        } else {
            &stream_oracle
        };
        let (mut r, id) = setup(&base, resident, cache);
        let (baseline_frame, _) = frame(&mut r, id, resident);
        for (&(name, edit), expected) in cases.iter().zip(expected_frames) {
            if r.chart_config(id).unwrap() != &base {
                r.set_chart_config(id, base.clone()).unwrap();
            }
            let (before, _) = frame(&mut r, id, resident);
            assert_eq!(
                before, baseline_frame,
                "{name}: the baseline selection did not redraw, resident={resident} cache={cache}"
            );
            let job = r.active_stream_job(id);
            let prefix = job.map(|j| r.chart_stream_prefix_for_test(j).unwrap());
            let data_pixels = prefix.as_ref().map(|t| read_draw_target(&r, t));
            let c = edited(name, edit);
            let revisions = r.chart_states[&id].revisions;
            r.set_chart_config(id, c).unwrap();
            let updated = r.chart_states[&id].revisions;
            assert_ne!(updated.desired, revisions.desired, "{name}: no draw");
            assert_ne!(
                updated.selection, revisions.selection,
                "{name}: no selection"
            );
            assert_eq!(
                updated.raster, revisions.raster,
                "{name}: selection re-rasterized"
            );
            assert_eq!(
                updated.view, revisions.view,
                "{name}: selection changed the view"
            );
            let (actual, reads) = frame(&mut r, id, resident);
            assert_eq!(
                &actual, expected,
                "{name}: stale selection, resident={resident} cache={cache}"
            );
            assert_ne!(actual, before, "{name}: selection oracle unchanged");
            assert_eq!(reads, 0, "{name}: selection replayed data");
            assert_eq!(
                r.active_stream_job(id),
                job,
                "{name}: selection restarted data job"
            );
            if let Some(job) = job {
                let after = r.chart_stream_prefix_for_test(job).unwrap();
                assert_eq!(
                    prefix.as_ref(),
                    Some(&after),
                    "{name}: selection replaced data texture"
                );
                assert_eq!(
                    data_pixels.as_ref(),
                    Some(&read_draw_target(&r, &after)),
                    "{name}: selection rewrote data"
                );
            }
        }
    }
    drop(font);
}

#[test]
fn ssot_cached_fit_restores_secondary_axes_without_replaying_data() {
    let _font = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut r, id) = fixture(&baseline(), false, false);
    frame(&mut r, id, false);
    r.request_stream_auto_fit(id, 0.0).unwrap();
    frame(&mut r, id, false);
    let fitted = r.chart_config(id).unwrap().clone();
    let job = r.active_stream_job(id);
    let mut edited = fitted.clone();
    edited.top_x.min = 0.4;
    r.set_chart_config(id, edited).unwrap();
    frame(&mut r, id, false);
    r.request_stream_auto_fit(id, 0.0).unwrap();
    assert_eq!(r.chart_config(id).unwrap().top_x.min, fitted.top_x.min);
    assert_eq!(
        r.chart_config(id).unwrap().bottom_x.min,
        fitted.bottom_x.min
    );
    let (_, reads) = frame(&mut r, id, false);
    assert_eq!(reads, 0);
    assert_eq!(r.active_stream_job(id), job);
}

#[path = "source_cache_invalidation_tests.rs"]
mod source_cache_invalidation;

#[cfg(feature = "serde")]
#[path = "ssot_mutation_tests.rs"]
mod mutation;

/// A monotonic series (#271). Its line's colour, width (a thin one and a
/// wide one: the columns kept beyond the plot's edges are fixed) and dash
/// are style: each edit draws from the envelope the last full call built,
/// without the source and without writing its columns again, and the first
/// frame equals a fresh renderer's. The x range moves the x-to-pixel
/// mapping: the chart's document editor refuses it and changes nothing,
/// and the full call sets it. The channel names other samples of the same group's
/// data, so it needs no source; a group without data draws nothing until
/// its full call. The y range is not mapping. No frame ever fails for a
/// missing source.
#[cfg(feature = "monotonic")]
#[test]
fn monotonic_edits_refresh_first_frame_or_go_through_the_full_call() {
    use crate::monotonic::{MappingChange, MonotonicSlices};
    use crate::renderer::{MonotonicChartId, MonotonicRange};
    // A monotonic chart beside the fixture's columns (#271).
    let monotonic = |config: &Config| {
        let (mut r, _) = fixture(config, true, false);
        let id = r
            .register_monotonic_chart(config.clone(), Vec::new())
            .unwrap()
            .0;
        (r, id)
    };
    let edit = |r: &mut Renderer, id: ChartId, config: Config| {
        r.monotonic_chart(MonotonicChartId(id))
            .unwrap()
            .edit_config(|editor| editor.assign(config))
            .unwrap()
    };
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = baseline();
    config.legend.visible = false;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 19_999.0;
    // The spacing a full call plans for this range (a full call re-plans
    // the ticks), so only the edits below change the frame.
    config.bottom_x.major_spacing =
        crate::tick::axis_major_spacing(&crate::config::AxisScale::Linear, 0.0, 19_999.0);
    let a: Vec<f64> = (0..20_000)
        .map(|i| 0.5 + 0.4 * (i as f64 * 1e-3).sin())
        .collect();
    let b: Vec<f64> = a.iter().map(|v| 1.1 - v).collect();
    let channels = [a.as_slice(), b.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    // The full call, at the x range the chart's document has.
    let supply = |r: &mut Renderer, id: ChartId, group: &str| {
        let (min, max) = r.chart_config(id).unwrap().bottom_x.data_range();
        r.set_monotonic(id, group, &source, MonotonicRange::X { min, max })
            .unwrap();
    };
    let fresh_frame = |config: &Config, series: &SeriesConfig, group: &str| {
        let (mut fresh, fresh_id) = monotonic(config);
        fresh
            .set_chart_series_unreported(fresh_id, vec![series.clone()])
            .unwrap();
        supply(&mut fresh, fresh_id, group);
        frame(&mut fresh, fresh_id, true).0
    };
    let (mut r, id) = monotonic(&config);
    let mut series = SeriesConfig::monotonic_line("s", "g", 0);
    r.set_chart_series_unreported(id, vec![series.clone()])
        .unwrap();
    // No data yet: the series draws nothing, and the frame draws.
    assert_eq!(
        r.needs_source(id).unwrap()[0].change,
        MappingChange::NotBuilt
    );
    let empty = frame(&mut r, id, true).0;
    supply(&mut r, id, "g");
    let mut previous = frame(&mut r, id, true).0;
    assert_ne!(previous, empty, "the full call draws the series");
    let epoch = r.pool.allocation_epoch("s.monotonic.x");

    // Style: drawn from the envelope as it is.
    let styles: [(&str, fn(&mut crate::data_config::DataLineStyleConfig)); 4] = [
        ("colour", |line| {
            line.line_color = Color::new(0.8, 0.1, 0.1, 1.0)
        }),
        ("width", |line| line.line_width = 3.0),
        ("wide width", |line| line.line_width = 40.0),
        ("dash", |line| {
            line.line_style = crate::line::LineStylePreset::Dash;
        }),
    ];
    for (name, apply) in styles {
        let DataRenderType::MonotonicLine(monotonic) = &mut series.render_type else {
            unreachable!()
        };
        apply(&mut monotonic.line);
        r.set_chart_series_unreported(id, vec![series.clone()])
            .unwrap();
        assert!(r.needs_source(id).unwrap().is_empty(), "{name}");
        let actual = frame(&mut r, id, true).0;
        assert_eq!(actual, fresh_frame(&config, &series, "g"), "{name}");
        assert_ne!(actual, previous, "{name}: the edit must be visible");
        assert_eq!(
            r.pool.allocation_epoch("s.monotonic.x"),
            epoch,
            "{name}: no column written"
        );
        previous = actual;
    }

    // The channel reads the group's other samples: no source. A group
    // without data draws nothing until its full call.
    let DataRenderType::MonotonicLine(monotonic) = &mut series.render_type else {
        unreachable!()
    };
    monotonic.channel = 1;
    r.set_chart_series_unreported(id, vec![series.clone()])
        .unwrap();
    let actual = frame(&mut r, id, true).0;
    assert_eq!(actual, fresh_frame(&config, &series, "g"), "channel");
    assert_ne!(actual, previous, "channel: the edit must be visible");
    let DataRenderType::MonotonicLine(monotonic) = &mut series.render_type else {
        unreachable!()
    };
    monotonic.group = "h".into();
    r.set_chart_series_unreported(id, vec![series.clone()])
        .unwrap();
    assert_eq!(r.needs_source(id).unwrap().len(), 1, "group");
    assert_eq!(frame(&mut r, id, true).0, empty, "a group without data");
    supply(&mut r, id, "h");
    assert_eq!(
        frame(&mut r, id, true).0,
        fresh_frame(&config, &series, "h"),
        "group"
    );

    // The config: the x range is mapping, the y range is not.
    let mut edited = r.chart_config(id).unwrap().clone();
    edited.left_y.max = 1.4;
    edit(&mut r, id, edited.clone()).unwrap();
    assert!(r.needs_source(id).unwrap().is_empty(), "y range");
    let ranged = frame(&mut r, id, true).0;
    assert_eq!(ranged, fresh_frame(&edited, &series, "h"), "y range");
    edited.bottom_x.max = 9_999.0;
    assert_eq!(
        edit(&mut r, id, edited.clone()),
        Err(crate::RuleKind::MonotonicMappingEdit),
        "the editor refuses an x range"
    );
    assert_eq!(
        frame(&mut r, id, true).0,
        ranged,
        "a refused range draws as before"
    );
    r.set_monotonic(
        id,
        "h",
        &source,
        MonotonicRange::X {
            min: 0.0,
            max: 9_999.0,
        },
    )
    .unwrap();
    let x = &r.chart_config(id).unwrap().bottom_x;
    assert_eq!(
        (x.min, x.max),
        (0.0, 9_999.0),
        "the full call sets the range"
    );
    let edited = r.chart_config(id).unwrap().clone();
    assert_eq!(
        frame(&mut r, id, true).0,
        fresh_frame(&edited, &series, "h"),
        "x range"
    );
}

/// A resident scatter series on a genomic `bottom_x` (#645): segment
/// lengths 1.0, 0.5 and 0.8, the axis over the full drawn range.
#[cfg(feature = "genomic")]
fn baseline_with_genomic() -> Config {
    use crate::genomic::{GenomicAxis, GenomicSegment};
    let mut c = baseline();
    let genomic = GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 1.0),
        GenomicSegment::new("chr2", 0.5),
        GenomicSegment::new("chr3", 0.8),
    ]);
    let (min, max) = genomic.full_range();
    c.bottom_x.min = min;
    c.bottom_x.max = max;
    c.bottom_x.genomic = Some(genomic);
    c
}

#[cfg(feature = "genomic")]
fn genomic_fixture(config: &Config) -> (Renderer, ChartId) {
    use crate::data_config::{DataScatterStyleConfig, ScatterShape, XySeries};
    let (device, queue) = data_render::shared_device().unwrap();
    let mut r = Renderer::try_new_with_sample_count(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4096,
        1,
    )
    .unwrap();
    let segments: Vec<u32> = vec![0, 0, 1, 1, 2, 2, 2, 0];
    let positions: Vec<f32> = vec![0.1, 0.6, 0.1, 0.4, 0.05, 0.3, 0.7, 0.9];
    let (_, y) = values();
    r.add_column("seg", &segments).unwrap();
    r.add_column("x", &positions).unwrap();
    r.add_column("a", &y).unwrap();
    let series = SeriesConfig::new(
        "s",
        "x",
        "a",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::new(1.0, 0.0, 0.0, 1.0))
                .with_point_shape(ScatterShape::SquareFilled)
                .with_point_size(6.0),
        )),
    )
    .with_x_segment_column(Some("seg".into()));
    let id = r.register_chart(config.clone(), vec![series]).unwrap();
    (r, id)
}

/// Every field of `GenomicAxis`, one edit each (#645). The segment lengths,
/// the order (a reorder, a hidden segment) and the gap move the data: the
/// start table is written again, and no column is uploaded or allocated. A
/// segment name is tick text only.
#[cfg(feature = "genomic")]
#[test]
fn ssot_genomic_axis_edits_rewrite_the_start_table_without_upload() {
    use std::sync::Arc;
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    fn genomic(c: &mut Config) -> &mut crate::genomic::GenomicAxis {
        c.bottom_x.genomic.as_mut().unwrap()
    }
    let cases: [(&str, fn(&mut Config), bool); 9] = [
        (
            "genomic.compress (#670)",
            |c| {
                genomic(c).compress = Some(crate::genomic::GenomicCompression::new(vec![
                    crate::genomic::GenomicInterval::new(0, 0.2, 0.5),
                    crate::genomic::GenomicInterval::new(2, 0.1, 0.4),
                ]))
            },
            true,
        ),
        (
            "genomic.rows (stacked, #668)",
            |c| {
                genomic(c).rows = Some(Arc::from([
                    crate::genomic::GenomicRow::new("a", vec![0u32, 1]),
                    crate::genomic::GenomicRow::new("b", vec![2u32]),
                ]))
            },
            true,
        ),
        (
            "genomic.rows (other split)",
            |c| {
                genomic(c).rows = Some(Arc::from([
                    crate::genomic::GenomicRow::new("a", vec![1u32]),
                    crate::genomic::GenomicRow::new("b", vec![2u32, 0]),
                ]))
            },
            true,
        ),
        (
            "genomic.rows (hide chr2 in one row)",
            |c| {
                genomic(c).rows = Some(Arc::from([crate::genomic::GenomicRow::new(
                    "a",
                    vec![0u32, 2],
                )]))
            },
            true,
        ),
        (
            "genomic.order (reverse)",
            |c| genomic(c).order = Some(Arc::from([2u32, 1, 0])),
            true,
        ),
        (
            "genomic.order (hide chr2)",
            |c| genomic(c).order = Some(Arc::from([0u32, 2])),
            true,
        ),
        (
            "genomic.gap_fraction",
            |c| genomic(c).gap_fraction = 0.1,
            true,
        ),
        (
            "genomic.segments[1].length",
            |c| Arc::make_mut(&mut genomic(c).segments)[1].length = 0.9,
            true,
        ),
        (
            "genomic.segments[0].name",
            |c| Arc::make_mut(&mut genomic(c).segments)[0].name = "chrX".into(),
            false,
        ),
    ];
    let c = baseline_with_genomic();
    let mut failures = Vec::new();
    for (name, apply, moves_data) in cases {
        let (mut r, id) = genomic_fixture(&c);
        let (before, _) = frame(&mut r, id, true);
        let memory = r.gpu_memory_usage();
        let revisions = r.chart_states[&id].revisions;
        let mut next = c.clone();
        apply(&mut next);
        assert_ne!(next, c, "{name} must edit the config");
        r.set_chart_config(id, next.clone()).unwrap();
        let updated = r.chart_states[&id].revisions;
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = genomic_fixture(&next);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        let mut check = |ok: bool, msg: &str| {
            if !ok {
                failures.push(format!("{name}: {msg}"));
            }
        };
        check(
            actual == expected,
            "first updated frame differs from a fresh render",
        );
        check(actual != before, "edit did not change visible pixels");
        check(
            (updated.view != revisions.view) == moves_data,
            "view revision does not follow whether the data moved",
        );
        check(
            updated.raster != revisions.raster,
            "axis chrome was not redrawn",
        );
        check(
            updated.series == revisions.series && updated.data == revisions.data,
            "an axis edit changed the series or data revision",
        );
        check(
            r.gpu_memory_usage()
                .creations_of(GpuResourceKind::ColumnPool)
                == memory.creations_of(GpuResourceKind::ColumnPool),
            "an axis edit allocated column memory",
        );
        let (again, _) = frame(&mut r, id, true);
        check(again == actual, "second frame changed after the first");
    }
    drop(_fonts);
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// A genomic chart without a compressed axis creates only the plain
/// genomic pipelines: the compressed ones (#670), which place through the
/// kept records, are created by the first frame of a chart with one, and
/// the frame then draws through them.
#[cfg(feature = "genomic")]
#[test]
fn compressed_genomic_pipelines_are_created_only_for_a_compressed_axis() {
    use crate::renderer::device::GenomicPipeline;
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let c = baseline_with_genomic();
    let (mut r, id) = genomic_fixture(&c);
    let _ = frame(&mut r, id, true);
    let created =
        |r: &Renderer, kind: GenomicPipeline| r.pipelines.genomic[kind as usize].is_some();
    assert!(created(&r, GenomicPipeline::Scatter));
    for kind in GenomicPipeline::ALL
        .into_iter()
        .filter(|kind| kind.compressed())
    {
        assert!(!created(&r, kind), "{kind:?} without a compressed axis");
    }
    let mut next = c.clone();
    next.bottom_x.genomic.as_mut().unwrap().compress =
        Some(crate::genomic::GenomicCompression::new(vec![
            crate::genomic::GenomicInterval::new(0, 0.2, 0.5),
        ]));
    r.set_chart_config(id, next).unwrap();
    let _ = frame(&mut r, id, true);
    assert!(created(&r, GenomicPipeline::ScatterCompressed));
    drop(_fonts);
}

#[cfg(feature = "tile_matrix")]
fn tile_matrix_fixture(config: &Config) -> (Renderer, ChartId) {
    use crate::data_config::{TileGlyph, TileMatrixSeries};
    let (device, queue) = data_render::shared_device().unwrap();
    let mut r = Renderer::try_new_with_sample_count(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4096,
        1,
    )
    .unwrap();
    r.add_column("col", &vec![0u32, 1, 2, 2]).unwrap();
    r.add_column("row", &vec![0u32, 1, 0, 1]).unwrap();
    r.add_column("glyph", &vec![0u32, 1, 1, 0]).unwrap();
    let series = SeriesConfig::new(
        "tiles",
        "col",
        "row",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![
                TileGlyph::new("a", Color::new(1.0, 0.0, 0.0, 1.0)),
                TileGlyph::new("b", Color::new(0.0, 0.0, 1.0, 1.0)),
            ])
            .with_glyph_column(Some("glyph".into()))
            .with_background(Some(Color::new(0.5, 0.5, 0.5, 1.0))),
        ),
    );
    let id = r.register_chart(config.clone(), vec![series]).unwrap();
    (r, id)
}

/// `AxisOptions::category_order` on either axis of a tile matrix (#648):
/// a reorder moves cells, so the view revision bumps, the new order's one
/// shared inverse table is written into the pool (#647) and no column is
/// uploaded again; the first frame after the edit equals a fresh render.
#[cfg(feature = "tile_matrix")]
#[test]
fn ssot_category_order_edits_write_one_shared_table_without_column_upload() {
    use crate::config::Category;
    use std::sync::Arc;
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut c = baseline();
    c.bottom_x.categories = Some(
        ["s0", "s1", "s2"]
            .iter()
            .map(|n| Category::new(*n, *n))
            .collect::<Vec<_>>()
            .into(),
    );
    c.left_y.categories = Some(
        ["g0", "g1"]
            .iter()
            .map(|n| Category::new(*n, *n))
            .collect::<Vec<_>>()
            .into(),
    );
    let cases: [(&str, fn(&mut Config)); 3] = [
        ("bottom_x.category_order", |c| {
            c.bottom_x.category_order = Some(Arc::from([2u32, 0, 1]))
        }),
        ("left_y.category_order", |c| {
            c.left_y.category_order = Some(Arc::from([1u32, 0]))
        }),
        ("bottom_x.category_order (back to identity)", |c| {
            c.bottom_x.category_order = Some(Arc::from([0u32, 1, 2]))
        }),
    ];
    let mut failures = Vec::new();
    for (name, apply) in cases {
        let (mut r, id) = tile_matrix_fixture(&c);
        let (before, _) = frame(&mut r, id, true);
        let epochs = ["col", "row", "glyph"].map(|column| r.pool.allocation_epoch(column));
        let revisions = r.chart_states[&id].revisions;
        let mut next = c.clone();
        apply(&mut next);
        assert_ne!(next, c, "{name} must edit the config");
        r.set_chart_config(id, next.clone()).unwrap();
        let updated = r.chart_states[&id].revisions;
        let (actual, _) = frame(&mut r, id, true);
        let (mut fresh, fresh_id) = tile_matrix_fixture(&next);
        let (expected, _) = frame(&mut fresh, fresh_id, true);
        let identity = name.contains("identity");
        let mut check = |ok: bool, msg: &str| {
            if !ok {
                failures.push(format!("{name}: {msg}"));
            }
        };
        check(
            actual == expected,
            "first updated frame differs from a fresh render",
        );
        check(
            (actual != before) != identity,
            "a reorder must change pixels, the identity order must not",
        );
        check(
            updated.view != revisions.view,
            "the view revision did not bump",
        );
        check(
            updated.series == revisions.series && updated.data == revisions.data,
            "an axis edit changed the series or data revision",
        );
        check(
            ["col", "row", "glyph"].map(|column| r.pool.allocation_epoch(column)) == epochs,
            "an axis edit uploaded a column again",
        );
        check(
            r.pool.order_table_count() == 1,
            "the pool does not hold exactly the new order's table",
        );
        let (again, _) = frame(&mut r, id, true);
        check(again == actual, "second frame changed after the first");
    }
    drop(_fonts);
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
