use super::*;
use crate::color::Color;
use crate::config::TickVisibility;
use crate::config::{DrawStyle, SketchOptions};
use crate::data_config::ContourLabelConfig;
use crate::data_render::{
    ContourLabelAtlasError, ContourLabelAtlasInput, contour_label_atlas_grid,
};
use crate::default::default_config;
use crate::format::LabelFormat;
use crate::layout::LABEL_GAP;
use crate::layout::{DataArea, RectF, axis_anchor, point_on_rect_side};
use crate::layout::{TitleBand, axis_title_placement, colorbar_rect, label_origin};
use crate::line::LineStylePreset;
use crate::render_warning::SpacingRejection;
use crate::sink::{Sink, Slot, StrokeStyle};
use crate::text::{RichSegment, RichText};
use crate::text_render::{measure_plain_text, measure_rich_text};
use crate::tick::{
    MAX_LOG_DECADE_STEP, MAX_LOG_DECADES, MAX_MAJOR_INTERVALS, MAX_MINOR_SUBDIVISIONS,
};

fn contour_label_fixture() -> (Config, ContourLabelConfig) {
    let config = default_config();
    let labels = ContourLabelConfig::new()
        .with_visible(true)
        .with_font_size(12.0)
        .with_color(Color::BLACK)
        .with_format(LabelFormat::Decimal)
        .with_significant_digits(3)
        .with_spacing_px(80.0)
        .with_anchors(Vec::new())
        .with_bg_color(Some(Color::WHITE))
        .with_bg_padding_px(0.0);
    (config, labels)
}

#[test]
fn a_thousand_and_twenty_four_labels_pack_into_a_2d_atlas() {
    let (config, labels) = contour_label_fixture();
    let texts = vec!["1".to_owned(); 1024];
    let input = ContourLabelAtlasInput::from_config(&config, &labels, texts.clone(), 1.0)
        .expect("visible non-empty labels have an atlas input");
    let atlas = bake_contour_label_atlas(&input, 4096)
        .expect("the device limit admits the grid")
        .expect("visible non-empty labels bake an atlas");

    assert_eq!(atlas.cells.len(), 1024);
    assert!(atlas.columns > 1, "1024 labels must not remain one column");
    assert!(atlas.rows > 1, "1024 labels must not remain one row");
    assert!(atlas.columns * atlas.rows >= 1024);
    assert!(atlas.width <= 4096 && atlas.height <= 4096);
    assert_eq!(atlas.width, atlas.columns * atlas.cell_stride_w);
    assert_eq!(atlas.height, atlas.rows * atlas.cell_stride_h);
    assert_eq!(atlas.gutter, 1);
    assert_eq!(
        atlas.rgba.len(),
        atlas.width as usize * atlas.height as usize * 4
    );
}

#[test]
fn every_label_cell_has_a_transparent_texel_gutter() {
    let (config, labels) = contour_label_fixture();
    let texts = vec!["A".to_owned(); 4];
    let input = ContourLabelAtlasInput::from_config(&config, &labels, texts.clone(), 1.0)
        .expect("visible non-empty labels have an atlas input");
    let atlas = bake_contour_label_atlas(&input, 128)
        .expect("the device limit admits the grid")
        .expect("visible non-empty labels bake an atlas");
    let alpha = |x: u32, y: u32| {
        let offset = ((y * atlas.width + x) * 4 + 3) as usize;
        atlas.rgba[offset]
    };

    for index in 0..texts.len() as u32 {
        let column = index % atlas.columns;
        let row = index / atlas.columns;
        let left = column * atlas.cell_stride_w;
        let top = row * atlas.cell_stride_h;
        assert_eq!(alpha(left, top), 0, "cell {index} top-left gutter");
        assert_eq!(
            alpha(left + atlas.cell_stride_w - 1, top + atlas.gutter),
            0,
            "cell {index} trailing gutter"
        );
        assert_eq!(
            alpha(left + atlas.gutter, top + atlas.gutter),
            255,
            "cell {index} opaque background begins inside its gutter"
        );
    }
}

#[test]
fn an_atlas_past_the_device_limit_is_an_explicit_error() {
    let error = contour_label_atlas_grid(5, 34, 18, 64).expect_err("capacity is only three");
    assert_eq!(
        error,
        ContourLabelAtlasError::DeviceLimit {
            level_count: 5,
            capacity: 3,
            cell_stride_w: 34,
            cell_stride_h: 18,
            max_dimension: 64,
        }
    );
    assert!(error.to_string().contains("capacity 3"));
}

#[test]
fn disabled_or_empty_labels_remain_a_no_op() {
    let (config, mut labels) = contour_label_fixture();
    labels.visible = false;
    assert!(
        ContourLabelAtlasInput::from_config(&config, &labels, vec!["1".into()], 1.0).is_none(),
        "disabled labels have no atlas input"
    );
    labels.visible = true;
    assert!(
        ContourLabelAtlasInput::from_config(&config, &labels, vec![], 1.0).is_none(),
        "empty labels have no atlas input"
    );
}

/// Majors anchor to absolute spacing multiples (nice values even when
/// the range ends are arbitrary), and minors cover the partial edge
/// intervals beyond the outermost majors.
#[test]
fn ticks_anchor_to_grid_and_minors_cover_edges() {
    let mut axis = default_config().bottom_x.clone();
    axis.min = 1200.0;
    axis.max = 1950.0;
    axis.major_spacing = 200.0;
    axis.minor_count = 3; // minors every 50

    let majors = major_tick_values(&axis);
    assert_eq!(majors, vec![1200.0, 1400.0, 1600.0, 1800.0]);

    let minors = minor_tick_values(&axis);
    for m in [1850.0, 1900.0, 1950.0] {
        assert!(
            minors.iter().any(|v| (v - m).abs() < 1e-6),
            "edge minor {m} missing: {minors:?}"
        );
    }
    assert!(
        minors.iter().all(|v| (v / 200.0).fract().abs() > 1e-9),
        "majors leaked into minors: {minors:?}"
    );

    // Arbitrary (uniform-margin) range ends: tick VALUES stay nice.
    axis.min = 0.137;
    axis.max = 2.63;
    axis.major_spacing = 0.5;
    let majors = major_tick_values(&axis);
    assert_eq!(majors, vec![0.5, 1.0, 1.5, 2.0, 2.5]);
}

/// Spacing and minor_count are host SSoT input — 0 (a live input
/// passing through mid-edit), a mis-typed magnitude, or a non-finite
/// range must neither blank the axis nor let a walker run away.
#[test]
fn tick_walkers_guard_hostile_spacing() {
    let mut axis = default_config().bottom_x.clone();
    axis.min = 0.0;
    axis.max = 10.0;
    axis.minor_count = 4;

    // Zero spacing falls back to the auto spacing, not a blank axis.
    axis.major_spacing = 0.0;
    let majors = major_tick_values(&axis);
    assert_eq!(majors, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);

    // A tiny positive spacing would walk ~10^10 steps — capped to auto.
    axis.major_spacing = 1e-9;
    let majors = major_tick_values(&axis);
    assert!(
        !majors.is_empty() && majors.len() <= 12,
        "tiny spacing must cap to auto, got {} ticks",
        majors.len()
    );

    // Dense but sane custom spacing is honored verbatim.
    axis.major_spacing = 0.05;
    assert_eq!(major_tick_values(&axis).len(), 201);

    // Hostile minor_count stays bounded (and must not overflow).
    axis.major_spacing = 1.0;
    axis.minor_count = usize::MAX - 1;
    let minors = minor_tick_values(&axis);
    assert!(
        !minors.is_empty() && minors.len() <= 1_100,
        "minor walk must stay bounded, got {}",
        minors.len()
    );

    // Non-finite range ends: nothing to walk — `inf as i64` saturation
    // must never reach the loop bounds.
    axis.minor_count = 4;
    axis.max = f64::INFINITY;
    assert!(major_tick_values(&axis).is_empty());
    assert!(minor_tick_values(&axis).is_empty());
    axis.min = f64::NAN;
    axis.max = 10.0;
    assert!(major_tick_values(&axis).is_empty());
    assert!(minor_tick_values(&axis).is_empty());
}

#[test]
fn linear_tick_walkers_bound_every_finite_extreme_range() {
    let minimum_subnormal = f64::from_bits(1);
    let below_max = f64::from_bits(f64::MAX.to_bits() - 1);
    let mut axis = default_config().bottom_x.clone();
    axis.scale = AxisScale::Linear;
    axis.minor_count = usize::MAX;

    for span in [minimum_subnormal, f64::MAX] {
        let spacing = crate::tick::axis_major_spacing(&AxisScale::Linear, 0.0, span);
        assert!(spacing.is_finite() && spacing > 0.0);
    }

    for (min, max, requested_spacing) in [
        (0.0, minimum_subnormal, 0.0),
        (-f64::MAX, f64::MAX, 0.0),
        (below_max, f64::MAX, minimum_subnormal),
        (-f64::MAX, -below_max, minimum_subnormal),
    ] {
        axis.min = min;
        axis.max = max;
        axis.major_spacing = requested_spacing;

        let spacing = effective_major_spacing(&axis);
        assert!(
            spacing.is_finite() && spacing > 0.0,
            "invalid spacing {spacing} for {min:?}..{max:?}"
        );

        let majors = major_tick_values(&axis);
        assert!(majors.len() <= MAX_MAJOR_INTERVALS + 1, "{majors:?}");
        assert!(majors.iter().all(|value| value.is_finite()), "{majors:?}");
        assert!(
            majors.windows(2).all(|pair| pair[0] < pair[1]),
            "{majors:?}"
        );

        let minors = minor_tick_values(&axis);
        assert!(
            minors.len() <= MAX_MAJOR_INTERVALS * MAX_MINOR_SUBDIVISIONS + 1,
            "{} minor ticks for {min:?}..{max:?}",
            minors.len()
        );
        assert!(minors.iter().all(|value| value.is_finite()));
        assert!(minors.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

#[test]
fn log_tick_walkers_guard_manual_ranges() {
    let close = |a: f64, b: f64| (a - b).abs() <= b.abs() * 1.0e-9 + 1.0e-30;
    let mut axis = default_config().bottom_x.clone();
    axis.scale = AxisScale::Logarithmic;
    axis.major_spacing = 1.0;
    axis.minor_count = 8;
    axis.min = 0.0;
    axis.max = 1000.0;

    let majors = major_tick_values(&axis);
    assert!(majors.iter().all(|v| v.is_finite() && *v > 0.0));
    assert!(close(majors[0], 1.0e-12), "{majors:?}");
    assert!(majors.iter().any(|v| close(*v, 1.0)), "{majors:?}");

    let minors = minor_tick_values(&axis);
    assert!(minors.iter().all(|v| v.is_finite() && *v > 0.0));
    assert!(minors.iter().any(|v| close(*v, 2.0e-12)), "{minors:?}");

    let da = DataArea(crate::layout::Rect {
        x: 10,
        y: 20,
        width: 100,
        height: 50,
    });
    let (x, _) = value_to_screen(1.0, &axis, Side::Bottom, &data_area_rect(&da));
    assert!(x.is_finite() && x > 10.0 && x < 110.0, "x={x}");

    axis.min = 1.0e-15;
    axis.max = 1.0e-12;
    let majors = major_tick_values(&axis);
    assert!(close(majors[0], 1.0e-15), "{majors:?}");
    assert!(close(*majors.last().unwrap(), 1.0e-12), "{majors:?}");

    axis.min = 10.0;
    axis.max = 1.0;
    let majors = major_tick_values(&axis);
    assert_eq!(majors.len(), 2, "{majors:?}");
    assert!(close(majors[0], 10.0), "{majors:?}");
    assert!(close(majors[1], 100.0), "{majors:?}");
}

#[test]
fn log_tick_walkers_bound_every_finite_extreme_range() {
    let mut axis = default_config().bottom_x.clone();
    axis.scale = AxisScale::Logarithmic;
    axis.minor_count = usize::MAX;

    for (min, max, requested_spacing) in [
        (f64::from_bits(1), f64::MAX, 1.0),
        (10.0, 100.0, f64::MAX),
        (f64::MAX, f64::MAX, f64::MAX),
        (f64::MAX, 1.0, f64::MAX),
        (0.0, f64::MAX, f64::NAN),
    ] {
        axis.min = min;
        axis.max = max;
        axis.major_spacing = requested_spacing;

        let (guarded_min, guarded_max) = crate::chart::guarded_log_range(min, max);
        assert!(guarded_min.is_finite() && guarded_min > 0.0);
        assert!(guarded_max.is_finite() && guarded_max > guarded_min);
        assert!(effective_log_decade_step(&axis) > 0);

        let majors = major_tick_values(&axis);
        assert!(majors.len() <= MAX_LOG_DECADES, "{majors:?}");
        assert!(
            majors.iter().all(|value| value.is_finite() && *value > 0.0),
            "{majors:?}"
        );
        assert!(
            majors.windows(2).all(|pair| pair[0] < pair[1]),
            "{majors:?}"
        );

        let minors = minor_tick_values(&axis);
        assert!(minors.len() <= MAX_LOG_DECADES * 8);
        assert!(minors.iter().all(|value| value.is_finite() && *value > 0.0));
        assert!(minors.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

/// The default config with a 0..10 bottom axis at `major_spacing`. Every
/// other tick setting draws as written.
fn spacing_config(major_spacing: f64) -> Config {
    let mut cfg = default_config();
    cfg.bottom_x.min = 0.0;
    cfg.bottom_x.max = 10.0;
    cfg.bottom_x.major_spacing = major_spacing;
    cfg
}

fn spacing_warning(requested: f64, used: f64, reason: SpacingRejection) -> RenderWarning {
    RenderWarning::MajorSpacingReplaced {
        axis: WarningAxis::BottomX,
        requested,
        used,
        reason,
    }
}

#[test]
fn a_replaced_major_spacing_warns_with_the_spacing_drawn() {
    let too_many = SpacingRejection::TooManyTicks {
        limit: MAX_MAJOR_INTERVALS,
    };
    for (requested, reason) in [
        (1e-9, too_many.clone()),
        // Positive, but the interval count overflows.
        (f64::from_bits(1), too_many),
        (0.0, SpacingRejection::NotPositive),
        (-2.0, SpacingRejection::NotPositive),
        (f64::INFINITY, SpacingRejection::NonFinite),
    ] {
        let cfg = spacing_config(requested);
        // The raster walks the automatic spacing for 0..10, which is 2.
        assert_eq!(
            major_tick_values(&cfg.bottom_x),
            [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]
        );
        assert_eq!(
            tick_warnings(&cfg),
            [spacing_warning(requested, 2.0, reason)],
            "{requested:?}"
        );
    }

    // NaN never compares equal, so match on the warning instead.
    let warnings = tick_warnings(&spacing_config(f64::NAN));
    assert!(
        matches!(
            warnings.as_slice(),
            [RenderWarning::MajorSpacingReplaced {
                axis: WarningAxis::BottomX,
                requested,
                used: 2.0,
                reason: SpacingRejection::NonFinite,
            }] if requested.is_nan()
        ),
        "{warnings:?}"
    );

    // A quarter of an ulp at 1.0: few enough intervals, but
    // `min + spacing == min`, so the walk could not advance.
    let mut cfg = spacing_config(f64::EPSILON / 4.0);
    cfg.bottom_x.min = 1.0;
    cfg.bottom_x.max = 1.0 + 4.0 * f64::EPSILON;
    let used = effective_major_spacing(&cfg.bottom_x);
    assert_ne!(used, cfg.bottom_x.major_spacing);
    let majors = major_tick_values(&cfg.bottom_x);
    assert!(
        majors.windows(2).all(|pair| pair[1] - pair[0] == used),
        "{majors:?}"
    );
    assert_eq!(
        tick_warnings(&cfg),
        [spacing_warning(
            f64::EPSILON / 4.0,
            used,
            SpacingRejection::BelowResolution
        )]
    );
}

#[test]
fn tick_settings_drawn_as_written_raise_no_warning() {
    assert!(tick_warnings(&default_config()).is_empty());

    // The densest spacing the walker honours, the largest minor count it
    // honours, whole log decades and a drawn colourbar.
    let mut cfg = spacing_config(0.01);
    cfg.bottom_x.minor_count = MAX_MINOR_SUBDIVISIONS - 1;
    cfg.left_y.scale = AxisScale::Logarithmic;
    cfg.left_y.min = 1.0;
    cfg.left_y.max = 1.0e6;
    cfg.left_y.major_spacing = 3.0;
    cfg.colorbar = Some(crate::default::default_colorbar_options());
    assert_eq!(
        major_tick_values(&cfg.bottom_x).len(),
        MAX_MAJOR_INTERVALS + 1
    );
    assert!(tick_warnings(&cfg).is_empty(), "{:?}", tick_warnings(&cfg));
}

#[test]
fn an_oversized_minor_count_warns_with_the_count_drawn() {
    let mut cfg = spacing_config(2.0);
    cfg.bottom_x.minor_count = 500;
    assert_eq!(
        tick_warnings(&cfg),
        [RenderWarning::MinorCountClamped {
            axis: WarningAxis::BottomX,
            requested: 500,
            used: 99,
        }]
    );
    // 99 minors in each of the five major intervals is what is drawn.
    assert_eq!(minor_tick_values(&cfg.bottom_x).len(), 5 * 99);

    cfg.bottom_x.minor_count = usize::MAX;
    assert_eq!(
        tick_warnings(&cfg),
        [RenderWarning::MinorCountClamped {
            axis: WarningAxis::BottomX,
            requested: usize::MAX,
            used: 99,
        }]
    );

    // A log axis draws 2a..9a whatever the count, by design, not by guard.
    cfg.bottom_x.scale = AxisScale::Logarithmic;
    cfg.bottom_x.min = 1.0;
    cfg.bottom_x.major_spacing = 1.0;
    assert!(tick_warnings(&cfg).is_empty());
}

#[test]
fn a_log_decade_step_that_is_not_whole_warns_with_the_step_drawn() {
    let mut cfg = default_config();
    cfg.left_y.scale = AxisScale::Logarithmic;
    cfg.left_y.min = 1.0;
    cfg.left_y.max = 1.0e6;
    let log_warning = |requested: f64, used: f64| RenderWarning::LogDecadeStepAdjusted {
        axis: WarningAxis::LeftY,
        requested,
        used,
    };

    cfg.left_y.major_spacing = 2.5;
    assert_eq!(tick_warnings(&cfg), [log_warning(2.5, 2.0)]);
    assert_eq!(major_tick_values(&cfg.left_y), [1.0, 1.0e2, 1.0e4, 1.0e6]);

    for requested in [0.5, 0.0, -3.0, f64::INFINITY] {
        cfg.left_y.major_spacing = requested;
        assert_eq!(tick_warnings(&cfg), [log_warning(requested, 1.0)]);
    }
    cfg.left_y.major_spacing = 1.0e12;
    assert_eq!(
        tick_warnings(&cfg),
        [log_warning(1.0e12, f64::from(i32::MAX))]
    );
    cfg.left_y.major_spacing = f64::NAN;
    assert!(matches!(
        tick_warnings(&cfg).as_slice(),
        [RenderWarning::LogDecadeStepAdjusted { used: 1.0, .. }]
    ));

    cfg.left_y.major_spacing = 2.0;
    assert!(tick_warnings(&cfg).is_empty());
}

/// The adaptive log ladder plans its majors from the range and ignores
/// `major_spacing`, like calendar ticks ignore it: no
/// `LogDecadeStepAdjusted` for any written step, on a chart axis or the
/// colourbar's, while the default policy still reports it (#42).
#[test]
fn an_adaptive_log_axis_raises_no_decade_step_warning() {
    let mut cfg = default_config();
    let mut bar = crate::default::default_colorbar_options();
    for axis in [&mut cfg.left_y, &mut bar.axis] {
        axis.scale = AxisScale::Logarithmic;
        axis.min = 1.0e4;
        axis.max = 8.0e4;
        axis.log_ticks = LogTickPolicy::Adaptive;
    }
    cfg.colorbar = Some(bar);
    for requested in [2.5, 0.5, 0.0, -3.0, f64::INFINITY, f64::NAN, 1.0e12, 1.0] {
        cfg.left_y.major_spacing = requested;
        cfg.colorbar.as_mut().unwrap().axis.major_spacing = requested;
        assert!(
            tick_warnings(&cfg).is_empty(),
            "{requested:?}: {:?}",
            tick_warnings(&cfg)
        );
        assert_eq!(
            major_tick_values(&cfg.left_y),
            [1e4, 2e4, 3e4, 4e4, 5e4, 6e4, 7e4, 8e4]
        );
    }
    cfg.left_y.major_spacing = 2.5;
    cfg.left_y.log_ticks = LogTickPolicy::Decades;
    assert_eq!(
        tick_warnings(&cfg),
        [RenderWarning::LogDecadeStepAdjusted {
            axis: WarningAxis::LeftY,
            requested: 2.5,
            used: 2.0,
        }]
    );
}

#[test]
fn calendar_ticks_walk_no_spacing_and_raise_no_warning() {
    use crate::format::{TimestampLabelFormat, TimestampTickPolicy};

    // One hour of Unix seconds with a stale spacing and minor count.
    let mut cfg = spacing_config(1e-9);
    cfg.bottom_x.max = 3_600.0;
    cfg.bottom_x.minor_count = 500;
    cfg.bottom_x.label_style.format = LabelFormat::Timestamp(TimestampLabelFormat::default());
    let da = cfg.data_area().unwrap();
    let fp = FontPolicy::for_style(&cfg.draw_style);
    assert!(
        timestamp_tick_plan(
            &cfg.bottom_x,
            Side::Bottom,
            &data_area_rect(&da),
            &CpuTextMeasure::with_policy(fp)
        )
        .is_some()
    );
    assert!(tick_warnings(&cfg).is_empty(), "{:?}", tick_warnings(&cfg));

    // The numeric policy walks both settings, so both are reported.
    cfg.bottom_x.label_style.format = LabelFormat::Timestamp(
        TimestampLabelFormat::new().with_tick_policy(TimestampTickPolicy::NumericSpacing),
    );
    let warned: Vec<_> = tick_warnings(&cfg)
        .iter()
        .filter_map(RenderWarning::axis)
        .collect();
    assert_eq!(warned, [WarningAxis::BottomX, WarningAxis::BottomX]);

    // Calendar ticks the planner cannot fit under its tick limit fall back
    // to the numeric walker, which is then reported like any other axis.
    cfg.bottom_x.label_style.format = LabelFormat::Timestamp(TimestampLabelFormat::default());
    cfg.bottom_x.min = -3.0e13;
    cfg.bottom_x.max = 3.0e13;
    cfg.bottom_x.minor_count = 4;
    cfg.bottom_x.major_spacing = 0.0;
    assert!(
        timestamp_tick_plan(
            &cfg.bottom_x,
            Side::Bottom,
            &data_area_rect(&da),
            &CpuTextMeasure::with_policy(fp)
        )
        .is_none()
    );
    let used = effective_major_spacing(&cfg.bottom_x);
    assert_eq!(
        tick_warnings(&cfg),
        [spacing_warning(0.0, used, SpacingRejection::NotPositive)]
    );
}

#[test]
fn every_axis_the_decoration_layer_walks_is_reported() {
    // emit_chart_chrome walks all four axes whatever their tick and label
    // visibility, so hidden ticks still report.
    let mut cfg = default_config();
    for axis in [
        &mut cfg.bottom_x,
        &mut cfg.top_x,
        &mut cfg.left_y,
        &mut cfg.right_y,
    ] {
        axis.major_spacing = 0.0;
        axis.tick = TickVisibility::None;
        axis.label_style.visible = false;
    }
    let warned: Vec<_> = tick_warnings(&cfg)
        .iter()
        .filter_map(RenderWarning::axis)
        .collect();
    assert_eq!(
        warned,
        [
            WarningAxis::BottomX,
            WarningAxis::TopX,
            WarningAxis::LeftY,
            WarningAxis::RightY
        ]
    );

    // The colourbar's axis is reported while the bar is drawn.
    let mut cfg = default_config();
    let mut bar = crate::default::default_colorbar_options();
    bar.axis.major_spacing = 1e-9;
    cfg.colorbar = Some(bar);
    let bar_axis = &cfg.colorbar.as_ref().unwrap().axis;
    assert_eq!(
        tick_warnings(&cfg),
        [RenderWarning::MajorSpacingReplaced {
            axis: WarningAxis::ColorBar,
            requested: 1e-9,
            used: effective_major_spacing(bar_axis),
            reason: SpacingRejection::TooManyTicks {
                limit: MAX_MAJOR_INTERVALS,
            },
        }]
    );
    cfg.colorbar.as_mut().unwrap().visible = false;
    assert!(tick_warnings(&cfg).is_empty());
}

#[test]
fn warnings_follow_the_raster_frame_of_an_offset_chart_area() {
    let drawn = |cfg: &Config| {
        try_raster_chart_layer_to_rgba_with_selection_at(cfg, AxisLayerKind::Decoration, &[], 1.0)
            .unwrap()
            .chunks_exact(4)
            .any(|px| px[3] != 0)
    };
    let mut cfg = spacing_config(0.0);
    cfg.chart_area = crate::layout::ChartArea(crate::layout::Rect {
        x: 40,
        y: 30,
        width: 320,
        height: 240,
    });
    assert!(drawn(&cfg));
    assert_eq!(
        tick_warnings(&cfg),
        [spacing_warning(0.0, 2.0, SpacingRejection::NotPositive)]
    );

    // A negative left margin keeps the data area on the surface at this
    // offset, but in the raster's own frame it would start left of the
    // origin: the raster draws no axes, and nothing is reported.
    cfg.left_y.out_margin -= cfg.margins().left + 20.0;
    assert_eq!(cfg.margins().left, -20.0);
    assert!(cfg.data_area().is_ok());
    assert!(!drawn(&cfg));
    assert!(tick_warnings(&cfg).is_empty());

    // No raster at all for an empty chart area, and no warnings.
    cfg.chart_area.0.width = 0;
    assert!(
        try_raster_chart_layer_to_rgba_with_selection_at(&cfg, AxisLayerKind::Decoration, &[], 1.0)
            .is_err()
    );
    assert!(tick_warnings(&cfg).is_empty());
}

#[test]
fn warning_messages_name_the_setting_and_both_values_on_one_line() {
    for (warning, parts) in [
        (
            spacing_warning(1e-9, 2.0, SpacingRejection::TooManyTicks { limit: 1000 }),
            ["bottom_x.major_spacing", "1e-9", "2.0"],
        ),
        (
            RenderWarning::MinorCountClamped {
                axis: WarningAxis::TopX,
                requested: 500,
                used: 99,
            },
            ["top_x.minor_count", "500", "99"],
        ),
        (
            RenderWarning::LogDecadeStepAdjusted {
                axis: WarningAxis::ColorBar,
                requested: 0.5,
                used: 1.0,
            },
            ["colorbar.axis.major_spacing", "0.5", "1-decade"],
        ),
        (
            // Whole but past the cap: the line states the full range.
            RenderWarning::LogDecadeStepAdjusted {
                axis: WarningAxis::LeftY,
                requested: 3.0e9,
                used: f64::from(MAX_LOG_DECADE_STEP),
            },
            ["left_y.major_spacing", "3000000000.0", "2147483647-decade"],
        ),
    ] {
        let message = warning.to_string();
        assert!(!message.contains('\n'), "{message}");
        for part in parts {
            assert!(message.contains(part), "{message:?} lacks {part:?}");
        }
    }
}

/// One axis, one decimal form: every tick label shares the spacing-derived
/// decimal count instead of per-value significant digits ("0 / 50.0 /
/// 100" mixing was the bug).
#[test]
fn tick_decimals_follow_spacing_uniformly() {
    assert_eq!(decimals_from_spacing(50.0), 0);
    assert_eq!(decimals_from_spacing(0.5), 1);
    assert_eq!(decimals_from_spacing(0.02), 2);
    assert_eq!(decimals_from_spacing(2.5), 0);
    assert_eq!(decimals_from_spacing(1.3128152), 0);
    assert_eq!(decimals_from_spacing(0.025), 2);

    let f = |v: f64, sp: f64| {
        format_tick_value(
            v,
            &LabelFormat::Decimal,
            3,
            &AxisScale::Linear,
            sp,
            0.0,
            150.0,
        )
    };
    assert_eq!(f(50.0, 50.0), "50");
    assert_eq!(f(100.0, 50.0), "100");
    assert_eq!(f(150.0, 50.0), "150");
    assert_eq!(f(-0.5, 0.5), "-0.5");
    assert_eq!(f(1.5, 0.5), "1.5");
}

#[test]
fn numeric_labels_do_not_collide_on_small_scaled_or_inverted_axes() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let da = DataArea(crate::layout::Rect {
        x: 60,
        y: 20,
        width: 220,
        height: 160,
    });
    for fp in [FontPolicy::Standard, FontPolicy::Handwritten] {
        for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
            for inverted in [false, true] {
                for (scale, format, min, max, spacing) in [
                    (AxisScale::Linear, LabelFormat::Decimal, -1e6, 1e6, 1e5),
                    (
                        AxisScale::Linear,
                        LabelFormat::Scientific,
                        -1e-6,
                        1e-6,
                        1e-7,
                    ),
                    (AxisScale::Linear, LabelFormat::Power, -1e6, 1e6, 1e5),
                    (AxisScale::Logarithmic, LabelFormat::Power, 1e-9, 1e9, 1.0),
                ] {
                    let mut axis = default_config().bottom_x;
                    axis.scale = scale;
                    axis.label_style.format = format;
                    axis.label_style.font_size = 24.0;
                    axis.min = min;
                    axis.max = max;
                    axis.major_spacing = spacing;
                    axis.inverted = inverted;
                    let original = axis.clone();
                    let majors = major_tick_values(&axis);
                    let labels = visible_numeric_labels(
                        &axis,
                        side.clone(),
                        &CpuTextMeasure::with_policy(fp),
                        &majors,
                        |value| value_to_screen(value, &axis, side.clone(), &data_area_rect(&da)),
                    );
                    assert!(
                        labels.len() >= 2 && labels.len() < majors.len(),
                        "crowded axes must retain useful, separated labels"
                    );
                    let mut intervals: Vec<_> = labels
                        .iter()
                        .map(|label| {
                            let b = label.bounds;
                            match side {
                                Side::Top | Side::Bottom => (b.x, b.x + b.width),
                                Side::Left | Side::Right => (b.y, b.y + b.height),
                            }
                        })
                        .collect();
                    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for pair in intervals.windows(2) {
                        assert!(
                            pair[1].0 - pair[0].1 >= 12.0 - 1e-4,
                            "numeric glyph bounds must leave half an em of space"
                        );
                    }
                    let distances: Vec<_> = labels
                        .windows(2)
                        .map(|pair| match side {
                            Side::Top | Side::Bottom => {
                                (pair[1].position.0 - pair[0].position.0).abs()
                            }
                            Side::Left | Side::Right => {
                                (pair[1].position.1 - pair[0].position.1).abs()
                            }
                        })
                        .collect();
                    assert!(
                        distances.iter().all(|d| (d - distances[0]).abs() < 0.01),
                        "label spacing must be regular, including logarithmic axes"
                    );
                    assert_eq!(
                        axis, original,
                        "display density must not rewrite requested ticks or font size"
                    );
                }
            }
        }
    }
}

#[test]
fn numeric_label_density_recovers_on_resize_zoom_and_font_changes() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut axis = default_config().bottom_x;
    axis.min = 0.0;
    axis.max = 1e6;
    axis.major_spacing = 1e5;
    axis.label_style.font_size = 24.0;
    let labels = |axis: &AxisOptions, width| {
        let da = DataArea(crate::layout::Rect {
            x: 60,
            y: 20,
            width,
            height: 160,
        });
        visible_numeric_labels(
            axis,
            Side::Bottom,
            &CpuTextMeasure::with_policy(FontPolicy::Standard),
            &major_tick_values(axis),
            |value| value_to_screen(value, axis, Side::Bottom, &data_area_rect(&da)),
        )
    };
    let crowded = labels(&axis, 220);
    let wide = labels(&axis, 2000);
    assert_eq!(
        wide.len(),
        major_tick_values(&axis).len(),
        "wide axes restore every label"
    );
    assert!(wide.len() > crowded.len());
    let mut smaller_font = axis.clone();
    smaller_font.label_style.font_size = 10.0;
    assert!(labels(&smaller_font, 220).len() > crowded.len());
    let mut zoomed = axis.clone();
    zoomed.max = 2e5;
    assert_eq!(
        labels(&zoomed, 400).len(),
        3,
        "zoom restores labels without requiring another fit"
    );
    let mut hidpi = axis.clone();
    hidpi.label_style.font_size *= 2.0;
    hidpi.major_tick_length *= 2.0;
    let scaled = labels(&hidpi, 440);
    assert_eq!(
        scaled.len(),
        crowded.len(),
        "HiDPI scales glyphs and gaps together"
    );
}

#[test]
fn decimal_significant_digits_control_uniform_precision() {
    let f = |digits| {
        format_tick_value(
            1.0,
            &LabelFormat::Decimal,
            digits,
            &AxisScale::Linear,
            1.0,
            0.0,
            10.0,
        )
    };
    assert_eq!(f(1), "1");
    assert_eq!(f(3), "1.0");
    assert_eq!(
        format_tick_value(
            0.5,
            &LabelFormat::Decimal,
            1,
            &AxisScale::Linear,
            0.5,
            0.0,
            1.0,
        ),
        "0.5",
        "spacing remains a floor so adjacent values cannot collapse"
    );
}

#[test]
fn arbitrary_fit_spacing_respects_requested_precision() {
    let format = |value, digits| {
        format_tick_value(
            value,
            &LabelFormat::Decimal,
            digits,
            &AxisScale::Linear,
            1.3128152,
            0.0,
            6.564076,
        )
    };
    assert_eq!(format(6.564076, 2), "6.6");
    assert_eq!(format(6.564076, 3), "6.56");
    assert_eq!(format(5.2512608, 3), "5.25");
    assert_eq!(format(6.564076, 7), "6.564076");
    for step in [0.025, 0.5, 1.3128152, 2.5] {
        let labels: Vec<_> = (0..6)
            .map(|i| {
                format_tick_value(
                    i as f64 * step,
                    &LabelFormat::Decimal,
                    1,
                    &AxisScale::Linear,
                    step,
                    0.0,
                    step * 5.0,
                )
            })
            .collect();
        assert!(
            labels.windows(2).all(|pair| pair[0] != pair[1]),
            "{step}: {labels:?}"
        );
    }
    let (config, mut labels) = contour_label_fixture();
    labels.significant_digits = 3;
    assert_eq!(
        contour_label_texts(&config, &labels, &[0.0, 1.3128152, 2.6256304]),
        ["0", "1.31", "2.63"]
    );
}

#[test]
fn logarithmic_labels_respect_precision_without_losing_tiny_values() {
    let format = |value, digits, style| {
        format_tick_value(
            value,
            &style,
            digits,
            &AxisScale::Logarithmic,
            1.0,
            1e-30,
            1e30,
        )
    };
    assert_eq!(format(3.162277660168, 2, LabelFormat::Decimal), "3.2");
    assert_eq!(format(3.162277660168, 4, LabelFormat::Decimal), "3.162");
    assert_eq!(
        format(3.162277660168, 4, LabelFormat::Scientific),
        "3.162e0"
    );
    for value in [1e-30, 0.01, 0.1, 1.0, 10.0, 1e30] {
        assert_eq!(format(value, 3, LabelFormat::Decimal), value.to_string());
    }
    assert_eq!(
        format(f64::MAX, 2, LabelFormat::Decimal)
            .parse::<f64>()
            .unwrap(),
        f64::MAX
    );
    let tiny = format(3.162277660168e-30, 2, LabelFormat::Decimal);
    assert_eq!(tiny.parse::<f64>().unwrap(), 3.2e-30);
}

/// `LabelFormat::Plain` reads the value alone: the same text on a linear and
/// a logarithmic axis, whatever the spacing, range and significant digits.
#[test]
fn plain_labels_ignore_scale_spacing_and_digits() {
    for plain in [
        crate::format::PlainNumberFormat::AUTO,
        crate::format::PlainNumberFormat::new()
            .with_decimals(Some(2))
            .with_trim_zeros(false),
        crate::format::PlainNumberFormat::new()
            .with_decimals(Some(2))
            .with_trim_zeros(true),
    ] {
        let format = LabelFormat::Plain(plain);
        for value in [0.0, 2.5, 1000.0, 1.5e7, 3e-4, -12.25] {
            let expected = plain.format(value);
            for (scale, spacing, min, max, digits) in [
                (AxisScale::Linear, 0.5, 0.0, 10.0, 3),
                (AxisScale::Linear, 1e-9, -1e9, 1e9, 15),
                (AxisScale::Logarithmic, 1.0, 1e-30, 1e30, 1),
            ] {
                assert_eq!(
                    format_tick_value(value, &format, digits, &scale, spacing, min, max),
                    expected,
                    "{plain:?} {value:?} on {scale:?}"
                );
            }
        }
    }
}

#[test]
fn fitted_numeric_labels_fit_default_title_and_colorbar_bands() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = default_config();
    config.left_y.title_option.text.segments = "Positive samples (log)"
        .chars()
        .map(RichSegment::plain)
        .collect();
    config.left_y.min = 0.0;
    config.left_y.max = 6.564076;
    config.left_y.major_spacing = 1.3128152;
    config.colorbar = Some(crate::default::default_colorbar_options());
    config.colorbar.as_mut().unwrap().axis.min = 0.0;
    config.colorbar.as_mut().unwrap().axis.max = 6.564076;
    config.colorbar.as_mut().unwrap().axis.major_spacing = 1.3128152;
    for scale in [1.0, 2.0] {
        let config = config.scaled(scale);
        let da = config.data_area().unwrap();
        let fp = FontPolicy::Standard;
        let axis = &config.left_y;
        let metrics = measure_rich_text(&axis.title_option.text, fp);
        let title = axis_title_placement(
            Side::Left,
            &config.chart_area,
            &da,
            TitleBand::new(
                axis.out_margin,
                config.chart_title.top_margin,
                config.colorbar_band(&Side::Left),
            ),
            (0.0, 0.0),
            metrics,
        )
        .rect(metrics);
        let labels = visible_numeric_labels(
            axis,
            Side::Left,
            &CpuTextMeasure::with_policy(fp),
            &major_tick_values(axis),
            |value| value_to_screen(value, axis, Side::Left, &data_area_rect(&da)),
        );
        let bounds = |label: &NumericTickLabel, axis: &AxisOptions, side| {
            let NumericTickText::Plain(text) = &label.text else {
                panic!("decimal label")
            };
            let ls = &axis.label_style;
            let metrics = measure_plain_text(text, &ls.label_font, ls.font_size, false, false, fp);
            crate::layout::label_rect(
                label_origin(
                    side,
                    label.position,
                    axis.major_tick_length,
                    (ls.label_offset_x, ls.label_offset_y),
                    metrics,
                    measure_plain_text(
                        crate::layout::TICK_ROW_REFERENCE,
                        &ls.label_font,
                        ls.font_size,
                        false,
                        false,
                        fp,
                    ),
                ),
                metrics,
            )
        };
        for label in &labels {
            let rect = bounds(label, axis, Side::Left);
            assert!(
                rect.x > title.x + title.width,
                "label/title overlap at scale {scale}: label {rect:?}, title {title:?}"
            );
        }
        let bar = config.colorbar.as_ref().unwrap();
        let strip = strip_rect(&config);
        let labels = visible_numeric_labels(
            &bar.axis,
            Side::Right,
            &CpuTextMeasure::with_policy(fp),
            &major_tick_values(&bar.axis),
            |value| {
                point_on_rect_side(
                    ((value - bar.axis.min) / (bar.axis.max - bar.axis.min)) as f32,
                    &Side::Right,
                    &strip,
                )
            },
        );
        for label in &labels {
            let rect = bounds(label, &bar.axis, Side::Right);
            assert!(
                rect.x + rect.width <= (config.chart_area.0.x + config.chart_area.0.width) as f32,
                "colorbar label clipped at scale {scale}: {rect:?}"
            );
        }
    }
}

#[test]
fn contour_decimal_format_uses_level_spacing_not_bottom_x() {
    let (mut config, mut labels) = contour_label_fixture();
    config.bottom_x.major_spacing = 2.0;
    config.colorbar = Some(crate::default::default_colorbar_options());
    labels.significant_digits = 1;
    let texts = contour_label_texts(&config, &labels, &[-1.0, -0.5, 0.0, 0.5, 1.0]);
    assert_eq!(texts, ["-1.0", "-0.5", "0", "0.5", "1.0"]);
}

/// `raster_chart_to_rgba` returns a buffer of the expected size and is
/// not entirely empty. Checking that anything was actually drawn would
/// require visual inspection, but a non-zero pixel proves the path ran.
#[test]
fn raster_produces_expected_size_and_nonzero() {
    let config = default_config();
    let w = config.chart_area.0.width as usize;
    let h = config.chart_area.0.height as usize;

    let rgba =
        try_raster_chart_layer_to_rgba_with_selection_at(&config, AxisLayerKind::All, &[], 1.0)
            .unwrap();
    assert_eq!(rgba.len(), w * h * 4, "buffer size must be w*h*4");

    // Background is transparent, so any axis/label pixel must lift alpha above 0.
    let any_opaque = rgba.chunks_exact(4).any(|px| px[3] > 0);
    assert!(
        any_opaque,
        "expected at least some non-transparent pixel (axes drawn)"
    );
}

/// Selection-blue (b dominant over r and g) — axis chrome is black/gray
/// (r == g == b), so a blue-dominant pixel can only come from the
/// selection overlay.
fn has_selection_blue(rgba: &[u8]) -> bool {
    rgba.chunks_exact(4)
        .any(|px| px[3] > 0 && px[2] > px[0].saturating_add(40) && px[2] > px[1].saturating_add(30))
}

#[test]
fn selection_overlay_rasters_blue_box() {
    use crate::select::{DataAreaElement, SelectionGeometry};
    use crate::text_render::CpuTextMeasure;

    let config = default_config();
    let sel = DataAreaElement
        .selection_box(&config, &CpuTextMeasure::for_style(&config.draw_style))
        .expect("data area selection box");

    let plain = try_raster_chart_layer_to_rgba_with_selection_at(
        &config,
        AxisLayerKind::Decoration,
        &[],
        1.0,
    )
    .unwrap();
    assert!(
        !has_selection_blue(&plain),
        "no blue-dominant pixels expected without a selection overlay"
    );

    let selected = try_raster_chart_layer_to_rgba_with_selection_at(
        &config,
        AxisLayerKind::Decoration,
        &[sel],
        1.0,
    )
    .unwrap();
    assert!(
        has_selection_blue(&selected),
        "selection overlay must contribute blue-dominant pixels"
    );
}

/// The grid layer sits below the data — selection must never draw there.
#[test]
fn selection_overlay_skips_grid_layer() {
    use crate::select::{DataAreaElement, SelectionGeometry};
    use crate::text_render::CpuTextMeasure;

    let config = default_config();
    let sel = DataAreaElement
        .selection_box(&config, &CpuTextMeasure::for_style(&config.draw_style))
        .unwrap();
    let grid =
        try_raster_chart_layer_to_rgba_with_selection_at(&config, AxisLayerKind::Grid, &[sel], 1.0)
            .unwrap();
    assert!(!has_selection_blue(&grid));
}

// Sketch (hand-drawn) mode — CPU deco layer only, no GPU adapter needed.

/// Sketch-mode test config: legend and minor grid switched on so the
/// sketched legend border and the dashed (Dot) minor grid lines are
/// exercised alongside axis lines, ticks, and major grid lines.
fn sketch_test_config(seed: u32) -> Config {
    let mut cfg = default_config();
    cfg.legend.visible = true;
    cfg.legend.content = RichText::plain("series A", Color::BLACK, 14.0, "");
    cfg.grid.show_minor_x = true;
    cfg.grid.show_minor_y = true;
    cfg.draw_style = DrawStyle::Sketch(SketchOptions::new().with_seed(seed));
    cfg
}

/// (a) Divergence: enabling sketch mode changes both deco rasters.
#[test]
fn sketch_mode_diverges_from_precise() {
    let sketched = sketch_test_config(0);
    let mut precise = sketched.clone();
    precise.draw_style = DrawStyle::Precise;
    for layer in [AxisLayerKind::Grid, AxisLayerKind::Decoration] {
        let a =
            try_raster_chart_layer_to_rgba_with_selection_at(&precise, layer, &[], 1.0).unwrap();
        let b =
            try_raster_chart_layer_to_rgba_with_selection_at(&sketched, layer, &[], 1.0).unwrap();
        assert_ne!(
            a, b,
            "{layer:?} raster must change when sketch mode is enabled"
        );
    }
}

/// (b) Determinism: identical sketch config twice → byte-identical raster.
#[test]
fn sketch_mode_is_deterministic() {
    let cfg = sketch_test_config(0);
    for layer in [AxisLayerKind::Grid, AxisLayerKind::Decoration] {
        let a = try_raster_chart_layer_to_rgba_with_selection_at(&cfg, layer, &[], 1.0).unwrap();
        let b = try_raster_chart_layer_to_rgba_with_selection_at(&cfg, layer, &[], 1.0).unwrap();
        assert_eq!(a, b, "{layer:?} sketch raster must be deterministic");
    }
}

/// (c) Seed separation: seed 0 vs seed 1 → different wobble pixels.
#[test]
fn sketch_seed_changes_raster() {
    for layer in [AxisLayerKind::Grid, AxisLayerKind::Decoration] {
        let a = try_raster_chart_layer_to_rgba_with_selection_at(
            &sketch_test_config(0),
            layer,
            &[],
            1.0,
        )
        .unwrap();
        let b = try_raster_chart_layer_to_rgba_with_selection_at(
            &sketch_test_config(1),
            layer,
            &[],
            1.0,
        )
        .unwrap();
        assert_ne!(a, b, "{layer:?} raster must depend on the sketch seed");
    }
}

/// The selection overlay never wobbles. The box is the data area's real
/// selection box, 2 px outside the data-area border. The axis chrome along
/// that border (lines, ticks, labels, grid) is switched off, so the box sits
/// over pixels that are fully transparent in both modes (the sketched legend
/// sits inside the top-right corner), and its rendered pixels — footprint
/// AND values — must be byte-identical whether sketch mode is on or off.
#[test]
fn selection_overlay_stays_precise_in_sketch_mode() {
    use crate::select::{DataAreaElement, SelectionGeometry};
    use crate::text_render::CpuTextMeasure;

    let mut sketched = sketch_test_config(0);
    for axis in [
        &mut sketched.top_x,
        &mut sketched.bottom_x,
        &mut sketched.left_y,
        &mut sketched.right_y,
    ] {
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.label_style.visible = false;
    }
    sketched.grid.show_major_x = false;
    sketched.grid.show_major_y = false;
    sketched.grid.show_minor_x = false;
    sketched.grid.show_minor_y = false;
    let mut precise = sketched.clone();
    precise.draw_style = DrawStyle::Precise;

    let sel = DataAreaElement
        .selection_box(&precise, &CpuTextMeasure::for_style(&precise.draw_style))
        .expect("the data area is selectable");
    assert_eq!(
        Some(sel.rect()),
        DataAreaElement
            .selection_box(&sketched, &CpuTextMeasure::for_style(&sketched.draw_style))
            .map(|b| b.rect()),
        "the data area box does not depend on the draw style"
    );

    let layer = AxisLayerKind::Decoration;
    let base_p =
        try_raster_chart_layer_to_rgba_with_selection_at(&precise, layer, &[], 1.0).unwrap();
    let with_p = try_raster_chart_layer_to_rgba_with_selection_at(
        &precise,
        layer,
        std::slice::from_ref(&sel),
        1.0,
    )
    .unwrap();
    let base_s =
        try_raster_chart_layer_to_rgba_with_selection_at(&sketched, layer, &[], 1.0).unwrap();
    let with_s =
        try_raster_chart_layer_to_rgba_with_selection_at(&sketched, layer, &[sel], 1.0).unwrap();

    // Bytes the selection overlay touched (with vs without selection).
    let footprint = |base: &[u8], with: &[u8]| -> Vec<usize> {
        base.iter()
            .zip(with)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect()
    };
    let fp_p = footprint(&base_p, &with_p);
    let fp_s = footprint(&base_s, &with_s);
    assert!(!fp_p.is_empty(), "selection overlay must draw something");
    assert_eq!(
        fp_p, fp_s,
        "selection footprint must not move in sketch mode"
    );
    for &i in &fp_p {
        assert_eq!(
            with_p[i], with_s[i],
            "selection ink must be byte-identical in sketch mode (byte {i})"
        );
    }
}

// ── Colourbar ──────────────────────────────────────────────────────────

const BAR_W: u32 = 480;
const BAR_H: u32 = 360;

/// A chart whose only chrome of interest is the colourbar. The chart area
/// starts at the origin because the raster entry shifts it there anyway, so
/// the rect computed here is the rect that was drawn.
fn colorbar_config(side: Side) -> Config {
    let mut cfg = default_config();
    cfg.chart_area = crate::layout::ChartArea(crate::layout::Rect {
        x: 0,
        y: 0,
        width: BAR_W,
        height: BAR_H,
    });
    cfg.chart_title.visible = false;
    let mut bar = crate::default::default_colorbar_options();
    bar.side = side;
    bar.length_frac = 1.0;
    // No border and no axis line: the strip's interior is then pure ramp,
    // so a sampled pixel is the ramp's answer and nothing else.
    bar.border_width = 0.0;
    bar.axis.min = 0.0;
    bar.axis.max = 100.0;
    bar.axis.major_spacing = 25.0;
    cfg.colorbar = Some(bar);
    cfg
}

/// `colorbar_config` on the given scale: the linear bar as is, or a log
/// bar over five decades. Bands are even in screen space on either scale,
/// so the strip's pixels must not depend on it.
fn colorbar_config_on(side: Side, scale: &AxisScale) -> Config {
    let mut cfg = colorbar_config(side);
    if *scale == AxisScale::Logarithmic {
        let axis = &mut cfg.colorbar.as_mut().expect("colourbar").axis;
        axis.scale = AxisScale::Logarithmic;
        axis.min = 1.0e-2;
        axis.max = 1.0e3;
        axis.major_spacing = 1.0;
    }
    cfg
}

const BAR_SCALES: [AxisScale; 2] = [AxisScale::Linear, AxisScale::Logarithmic];

fn strip_rect(cfg: &Config) -> RectF {
    let da = cfg.data_area().expect("data area");
    colorbar_rect(
        &cfg.chart_area,
        &da,
        cfg.chart_title.top_margin,
        cfg.colorbar.as_ref().expect("colourbar"),
    )
}

fn raster(cfg: &Config) -> Vec<u8> {
    try_raster_chart_layer_to_rgba_with_selection_at(cfg, AxisLayerKind::All, &[], 1.0)
        .expect("colourbar raster")
}

fn pixel_at(rgba: &[u8], x: f32, y: f32) -> [u8; 4] {
    let (px, py) = (x.floor() as u32, y.floor() as u32);
    assert!(px < BAR_W && py < BAR_H, "sample ({x}, {y}) is off-canvas");
    let i = ((py * BAR_W + px) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

fn magenta_pixels(rgba: &[u8], rect: RectF) -> usize {
    let x0 = rect.x.floor().max(0.0) as u32;
    let y0 = rect.y.floor().max(0.0) as u32;
    let x1 = (rect.x + rect.width).ceil().min(BAR_W as f32) as u32;
    let y1 = (rect.y + rect.height).ceil().min(BAR_H as f32) as u32;
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = pixel_at(rgba, x as f32, y as f32);
            if p[0] > 180 && p[1] < 100 && p[2] > 180 && p[3] > 180 {
                count += 1;
            }
        }
    }
    count
}

fn assert_close(found: [u8; 4], want: Color, tolerance: i32, what: &str) {
    let expected = [
        (want.r * 255.0).round() as i32,
        (want.g * 255.0).round() as i32,
        (want.b * 255.0).round() as i32,
        (want.a * 255.0).round() as i32,
    ];
    for channel in 0..4 {
        let delta = found[channel] as i32 - expected[channel];
        assert!(
            delta.abs() <= tolerance,
            "{what}: channel {channel} is {} , expected {} (+-{tolerance}); \
             found {found:?} want {expected:?}",
            found[channel],
            expected[channel]
        );
    }
}

/// The strip runs from the ramp's low end at `axis.min` to its high end at
/// `axis.max`, and the screen direction follows the side: a vertical bar has
/// min at the bottom, like a y axis.
///
/// Tolerance is 3/255: a band's colour is sampled at its centre, so the
/// outermost band is half a band short of t = 0 / t = 1.
#[test]
fn the_colorbar_strip_runs_from_min_to_max_along_its_side() {
    for side in [Side::Right, Side::Left] {
        let cfg = colorbar_config(side.clone());
        let bar = cfg.colorbar.clone().expect("colourbar");
        let rect = strip_rect(&cfg);
        let rgba = raster(&cfg);
        let mid_x = rect.x + rect.width * 0.5;

        assert_close(
            pixel_at(&rgba, mid_x, rect.y + 0.5),
            bar.colormap.sample(1.0),
            3,
            &format!("{side:?} top of a vertical bar is axis.max"),
        );
        assert_close(
            pixel_at(&rgba, mid_x, rect.y + rect.height - 0.5),
            bar.colormap.sample(0.0),
            3,
            &format!("{side:?} bottom of a vertical bar is axis.min"),
        );
    }

    for side in [Side::Top, Side::Bottom] {
        let cfg = colorbar_config(side.clone());
        let bar = cfg.colorbar.clone().expect("colourbar");
        let rect = strip_rect(&cfg);
        let rgba = raster(&cfg);
        let mid_y = rect.y + rect.height * 0.5;

        assert_close(
            pixel_at(&rgba, rect.x + 0.5, mid_y),
            bar.colormap.sample(0.0),
            3,
            &format!("{side:?} left of a horizontal bar is axis.min"),
        );
        assert_close(
            pixel_at(&rgba, rect.x + rect.width - 0.5, mid_y),
            bar.colormap.sample(1.0),
            3,
            &format!("{side:?} right of a horizontal bar is axis.max"),
        );
    }
}

/// The strip's interior pixels along its centre line, walked from the
/// `axis.min` end. Both outer end pixels are skipped: the strip's own ends
/// are anti-aliased against the background, as any edge is.
fn strip_centre_line(cfg: &Config) -> Vec<[u8; 4]> {
    let bar = cfg.colorbar.as_ref().expect("colourbar");
    let rect = strip_rect(cfg);
    let rgba = raster(cfg);
    let vertical = matches!(bar.side, Side::Left | Side::Right);
    let (lo, hi) = if vertical {
        (
            rect.y.ceil() as u32 + 1,
            (rect.y + rect.height).floor() as u32 - 1,
        )
    } else {
        (
            rect.x.ceil() as u32 + 1,
            (rect.x + rect.width).floor() as u32 - 1,
        )
    };
    let along: Vec<u32> = if vertical {
        (lo..hi).rev().collect()
    } else {
        (lo..hi).collect()
    };
    along
        .into_iter()
        .map(|pos| {
            if vertical {
                pixel_at(&rgba, rect.x + rect.width * 0.5, pos as f32 + 0.5)
            } else {
                pixel_at(&rgba, pos as f32 + 0.5, rect.y + rect.height * 0.5)
            }
        })
        .collect()
}

/// Every interior pixel of a strip carries exactly the band's own colour,
/// whatever the strip's sub-pixel phase. With band edges at fractional
/// positions, each shared edge pixel was two partial anti-aliased covers
/// whose composite stayed translucent, and the drifting phase of those
/// edges showed as plateaus with jumps at about a third and two thirds of
/// a grayscale bar. A fractional length and a fractional start (an offset
/// of half a pixel) both produce that phase.
#[test]
fn a_strip_at_any_sub_pixel_phase_is_opaque_and_monotonic() {
    for scale in &BAR_SCALES {
        for side in [Side::Right, Side::Top] {
            for (length_frac, half_pixel_offset) in
                [(0.75, false), (0.6137, false), (0.9, true), (1.0, true)]
            {
                let mut cfg = colorbar_config_on(side.clone(), scale);
                let bar = cfg.colorbar.as_mut().expect("colourbar");
                bar.length_frac = length_frac;
                bar.colormap = crate::colormap::ColorMap::GrayScale;
                if half_pixel_offset {
                    bar.offset_x = 0.5;
                    bar.offset_y = 0.5;
                }
                let mut previous = 0u8;
                for (i, p) in strip_centre_line(&cfg).into_iter().enumerate() {
                    let what = format!(
                        "{scale:?} {side:?} frac {length_frac} offset {half_pixel_offset} px {i}"
                    );
                    assert_eq!(p[3], 255, "{what}: translucent {p:?}");
                    assert!(
                        p[0] >= previous,
                        "{what}: gray falls {previous} -> {}",
                        p[0]
                    );
                    previous = p[0];
                }
            }
        }
    }
}

/// A translucent ramp keeps its own alpha in the strip, as the GPU field
/// keeps it in a cell: no pixel is painted by two bands, so none comes out
/// more opaque than the stop it samples, including at the first band.
#[test]
fn a_translucent_ramp_keeps_its_alpha_in_the_strip() {
    for scale in &BAR_SCALES {
        for side in [Side::Right, Side::Top] {
            let mut cfg = colorbar_config_on(side.clone(), scale);
            let bar = cfg.colorbar.as_mut().expect("colourbar");
            bar.length_frac = 0.75;
            bar.offset_x = 0.5;
            bar.offset_y = 0.5;
            bar.colormap = crate::colormap::ColorMap::Custom {
                stops: vec![
                    Color::new(0.0, 0.0, 0.0, 0.5),
                    Color::new(1.0, 1.0, 1.0, 0.5),
                ],
            };
            let mut previous = 0u8;
            for (i, p) in strip_centre_line(&cfg).into_iter().enumerate() {
                assert!(
                    (p[3] as i32 - 128).abs() <= 1,
                    "{scale:?} {side:?} px {i}: alpha {} is not the stop's 128",
                    p[3]
                );
                // Premultiplied at a constant alpha, the gray still rises.
                assert!(
                    p[0] >= previous,
                    "{scale:?} {side:?} px {i}: gray falls {previous} -> {}",
                    p[0]
                );
                previous = p[0];
            }
        }
    }
}

/// The strip's long side edges are covered once along their whole length:
/// at a fractional cross position the edge column's partial coverage is
/// the same for every band rather than heavier where bands overlap.
#[test]
fn a_strip_side_edge_has_one_coverage_along_its_length() {
    for scale in &BAR_SCALES {
        let mut cfg = colorbar_config_on(Side::Right, scale);
        let bar = cfg.colorbar.as_mut().expect("colourbar");
        bar.length_frac = 0.75;
        bar.offset_x = 0.5;
        bar.colormap = crate::colormap::ColorMap::GrayScale;
        let rect = strip_rect(&cfg);
        assert_ne!(
            rect.x.fract(),
            0.0,
            "{scale:?}: the probe needs a fractional side edge"
        );
        let rgba = raster(&cfg);
        let column = rect.x.floor();
        let rows = (rect.y.ceil() as u32 + 1)..((rect.y + rect.height).floor() as u32 - 1);
        let alphas: Vec<u8> = rows
            .map(|y| pixel_at(&rgba, column + 0.5, y as f32 + 0.5)[3])
            .collect();
        let (min, max) = (alphas.iter().min().unwrap(), alphas.iter().max().unwrap());
        assert!(
            max - min <= 1,
            "{scale:?}: side-edge coverage varies along the strip: {min}..{max}"
        );
    }
}

/// The §B.5 pin: the colour drawn where a value's tick lands is the colour
/// that value's z normalization asks for. The strip and the tick positions
/// come from two functions with deliberately different out-of-range
/// behaviour (`normalized_z` clamps and rejects, `axis_fraction` does
/// neither), and in range they must agree exactly — that agreement is what
/// the GPU field sampler will also be held to.
#[test]
fn colorbar_ticks_match_the_strip_ramp() {
    for (scale, min, max, probes) in [
        (
            AxisScale::Linear,
            0.0f64,
            100.0f64,
            vec![0.0, 12.5, 25.0, 50.0, 99.0, 100.0],
        ),
        (
            AxisScale::Logarithmic,
            1.0e-3,
            1.0e3,
            vec![1.0e-3, 1.0e-2, 1.0, 1.0e2, 1.0e3],
        ),
    ] {
        for inverted in [false, true] {
            let mut cfg = colorbar_config(Side::Right);
            {
                let bar = cfg.colorbar.as_mut().expect("colourbar");
                bar.axis.scale = scale.clone();
                bar.axis.min = min;
                bar.axis.max = max;
                bar.axis.inverted = inverted;
            }
            let bar = cfg.colorbar.as_ref().expect("colourbar");
            for z in &probes {
                let normalized = bar
                    .normalized_z(*z)
                    .unwrap_or_else(|| panic!("{z} is inside [{min}, {max}]"));
                let mut on_screen = crate::layout::axis_fraction(*z, &bar.axis, 100.0);
                if inverted {
                    on_screen = 1.0 - on_screen;
                }
                assert!(
                    (normalized - on_screen).abs() < 1e-6,
                    "{scale:?} inverted={inverted} z={z}: colour t {normalized} vs \
                     position t {on_screen}"
                );
            }
            // Out of range, the two part ways on purpose.
            assert_eq!(bar.normalized_z(f64::NAN), None);
            assert_eq!(bar.normalized_z(max * 10.0), Some(1.0));
        }
    }
}

/// `inverted` moves where a value is drawn. It does not reverse the ramp:
/// the same z keeps the same colour, at the other end of the bar.
#[test]
fn an_inverted_colorbar_axis_swaps_the_ends_and_not_the_ramp() {
    let mut cfg = colorbar_config(Side::Right);
    cfg.colorbar.as_mut().expect("colourbar").axis.inverted = true;
    let bar = cfg.colorbar.clone().expect("colourbar");
    let rect = strip_rect(&cfg);
    let rgba = raster(&cfg);
    let mid_x = rect.x + rect.width * 0.5;

    // Inverted: axis.max is now at the bottom, so t = 1 is the bottom.
    assert_close(
        pixel_at(&rgba, mid_x, rect.y + 0.5),
        bar.colormap.sample(0.0),
        3,
        "inverted top is axis.min's colour",
    );
    assert_close(
        pixel_at(&rgba, mid_x, rect.y + rect.height - 0.5),
        bar.colormap.sample(1.0),
        3,
        "inverted bottom is axis.max's colour",
    );
    // The colour a value has did not change — only where it sits.
    assert_eq!(bar.normalized_z(bar.axis.max), Some(1.0));
}

/// `visible: false` is byte-identical to having no colourbar at all: the
/// band was never reserved, so there is nothing drawn and nothing blank.
#[test]
fn a_hidden_colorbar_draws_exactly_nothing() {
    let mut hidden = colorbar_config(Side::Right);
    hidden.colorbar.as_mut().expect("colourbar").visible = false;
    let mut absent = hidden.clone();
    absent.colorbar = None;

    assert_eq!(raster(&hidden), raster(&absent));

    // And a visible one does change the picture — otherwise the comparison
    // above would pass for the wrong reason.
    let shown = colorbar_config(Side::Right);
    assert_ne!(raster(&shown), raster(&absent));
}

/// The colourbar's ticks and labels are the axis helpers, so a logarithmic
/// bar gets decade majors and 10ⁿ labels with no second implementation.
#[test]
fn a_logarithmic_colorbar_ticks_by_decade() {
    let mut cfg = colorbar_config(Side::Right);
    {
        let bar = cfg.colorbar.as_mut().expect("colourbar");
        bar.axis.scale = AxisScale::Logarithmic;
        bar.axis.min = 1.0e-2;
        bar.axis.max = 1.0e2;
        bar.axis.major_spacing = 1.0;
        bar.axis.label_style.format = LabelFormat::Power;
    }
    let bar = cfg.colorbar.as_ref().expect("colourbar");
    let majors = major_tick_values(&bar.axis);
    assert_eq!(majors, vec![1.0e-2, 1.0e-1, 1.0, 1.0e1, 1.0e2]);

    // The Power label is a RichText with a superscript exponent (the
    // superscript slot of a text-mode `Scripts` node), which is what
    // `format_tick_power` exists to produce.
    let label = format_tick_power(1.0e-2, 3, &bar.axis.label_style);
    assert!(
        label
            .segments
            .iter()
            .any(|seg| seg.math_parent.is_some_and(|p| p.slot == 1)),
        "a decade label must carry a superscript exponent: {label:?}"
    );

    // Ink lands in the label margin outside the strip.
    let rect = strip_rect(&cfg);
    let rgba = raster(&cfg);
    let label_band_x = rect.x + rect.width + bar.axis.major_tick_length + 2.0;
    let inked = (0..BAR_H).any(|y| {
        (0..(BAR_W - label_band_x as u32))
            .any(|dx| pixel_at(&rgba, label_band_x + dx as f32, y as f32)[3] != 0)
    });
    assert!(inked, "no tick label ink outside the strip");
}

#[test]
fn colorbar_ticks_honor_direction_and_configured_line_style() {
    let configured = |tick, style| {
        let mut cfg = colorbar_config(Side::Right);
        let bar = cfg.colorbar.as_mut().expect("colourbar");
        bar.axis.min = 0.0;
        bar.axis.max = 1.0;
        bar.axis.major_spacing = 0.5;
        bar.axis.minor_count = 0;
        bar.axis.tick = tick;
        bar.axis.major_tick_length = 12.0;
        bar.axis.line_width = 2.0;
        bar.axis.line_color = Color::from_rgb8(255, 0, 255);
        bar.axis.line_style = style;
        bar.axis.line_visible = false;
        bar.axis.label_style.visible = false;
        cfg
    };

    let outside = configured(TickVisibility::Outside, LineStylePreset::Solid);
    let outside_rect = strip_rect(&outside);
    let outside_rgba = raster(&outside);
    let middle_y = outside_rect.y + outside_rect.height * 0.5;
    let outside_probe = RectF {
        x: outside_rect.x + outside_rect.width + 1.0,
        y: middle_y - 2.0,
        width: 10.0,
        height: 4.0,
    };
    let inside_probe = RectF {
        x: outside_rect.x + outside_rect.width - 11.0,
        y: middle_y - 2.0,
        width: 10.0,
        height: 4.0,
    };
    assert!(magenta_pixels(&outside_rgba, outside_probe) > 0);
    assert_eq!(magenta_pixels(&outside_rgba, inside_probe), 0);

    let inside = configured(TickVisibility::Inside, LineStylePreset::Solid);
    let inside_rgba = raster(&inside);
    assert!(magenta_pixels(&inside_rgba, inside_probe) > 0);
    assert_eq!(magenta_pixels(&inside_rgba, outside_probe), 0);

    let dotted = configured(TickVisibility::Outside, LineStylePreset::ShortDot);
    let dotted_count = magenta_pixels(&raster(&dotted), outside_probe);
    let solid_count = magenta_pixels(&outside_rgba, outside_probe);
    assert!(
        dotted_count < solid_count,
        "tick dash style was ignored: dotted={dotted_count}, solid={solid_count}"
    );
}

#[test]
fn detached_colorbar_axis_paint_stays_inside_its_selection_bounds() {
    use crate::select::{ColorBarAxisElement, SelectionGeometry};
    use crate::text_render::CpuTextMeasure;

    let mut cfg = colorbar_config(Side::Right);
    {
        let bar = cfg.colorbar.as_mut().expect("colourbar");
        bar.axis.min = 0.0;
        bar.axis.max = 1.0;
        bar.axis.major_spacing = 0.5;
        bar.axis.minor_count = 0;
        bar.axis.tick = TickVisibility::Outside;
        bar.axis.major_tick_length = 12.0;
        bar.axis.line_width = 2.0;
        bar.axis.line_color = Color::from_rgb8(255, 0, 255);
        bar.axis.line_visible = false;
        bar.axis.label_style.visible = false;
        bar.axis.line_offset = -9.0;
    }
    let bounds = ColorBarAxisElement
        .bounds(&cfg, &CpuTextMeasure::for_style(&cfg.draw_style))
        .expect("axis selection bounds");
    assert!(
        magenta_pixels(&raster(&cfg), bounds) > 0,
        "detached tick paint and selection bounds diverged"
    );
}

/// A colourbar and a visible axis on the same side must not be drawn on top
/// of each other: the axis band hugs the data area and the bar is outside
/// it, so the axis' outermost ink stays clear of the strip.
#[test]
fn a_colorbar_does_not_cover_the_axis_labels_on_its_side() {
    let mut cfg = colorbar_config(Side::Right);
    cfg.right_y.label_style.visible = true;
    cfg.right_y.label_style.label_visible = true;
    cfg.right_y.out_margin = 90.0;
    let da = cfg.data_area().expect("data area");
    let rect = strip_rect(&cfg);

    let axis_reach = (da.x + da.width) as f32 + cfg.right_y.major_tick_length + LABEL_GAP;
    assert!(
        rect.x > axis_reach,
        "strip starts at {} but the axis' ticks reach {axis_reach}",
        rect.x
    );
    // The whole axis label band fits before the strip.
    assert!(
        rect.x >= (da.x + da.width) as f32 + cfg.right_y.out_margin,
        "strip at {} overlaps the {} px axis label margin",
        rect.x,
        cfg.right_y.out_margin
    );
}

/// A degenerate strip is skipped rather than drawn as a zero-area rect or a
/// division by zero in the band walk.
#[test]
fn a_degenerate_colorbar_is_skipped() {
    for (frac, thickness) in [(0.0, 18.0), (0.5, 0.0)] {
        let mut cfg = colorbar_config(Side::Right);
        {
            let bar = cfg.colorbar.as_mut().expect("colourbar");
            bar.length_frac = frac;
            bar.thickness_px = thickness;
        }
        // Draws without panicking, and paints no strip.
        let rgba = raster(&cfg);
        assert_eq!(rgba.len(), (BAR_W * BAR_H * 4) as usize);
    }
}

/// The offset moves what is painted, not just what is selectable: the strip
/// is drawn at `ColorBarElement`'s bounds, so a drag lands the highlight box
/// and the handles on the bar the user sees.
#[test]
fn a_colorbar_offset_moves_the_painted_strip() {
    use crate::select::{ColorBarElement, SelectionGeometry};
    use crate::text_render::CpuTextMeasure;

    let mut cfg = colorbar_config(Side::Right);
    let base = strip_rect(&cfg);
    {
        let bar = cfg.colorbar.as_mut().expect("colourbar");
        bar.offset_x = -40.0;
        bar.offset_y = 12.0;
    }
    let moved = strip_rect(&cfg);
    assert_eq!(moved.x, base.x - 40.0);
    assert_eq!(moved.y, base.y + 12.0);

    // Painted where the offset says, and nowhere else.
    let bar = cfg.colorbar.clone().expect("colourbar");
    let rgba = raster(&cfg);
    assert_close(
        pixel_at(&rgba, moved.x + moved.width * 0.5, moved.y + 0.5),
        bar.colormap.sample(1.0),
        3,
        "the strip's high end moved with the offset",
    );
    assert_eq!(
        pixel_at(&rgba, base.x + base.width * 0.5, base.y + base.height * 0.5)[3],
        0,
        "nothing is painted at the un-offset position"
    );

    // Interaction bounds are the same rect the paint used — no second
    // geometry to drift.
    assert_eq!(
        ColorBarElement.bounds(&cfg, &CpuTextMeasure::for_style(&cfg.draw_style)),
        Some(moved)
    );
}

/// A polar tick-label selection boxes every label where it is drawn and
/// leaves the ring alone, instead of one box around the whole chart.
#[test]
fn a_polar_tick_label_selection_boxes_each_label() {
    use crate::layout::{DrawnPart, Element};
    use crate::select::{AxisLabelElement, SELECTION_PADDING, SelectionGeometry, SelectionOutline};
    use crate::sink::Parts;
    use crate::text_render::CpuTextMeasure;

    let mut cfg = default_config();
    cfg.set_polar(Some(crate::PolarOptions::default()));
    let mut chart = crate::Chart::new(cfg);
    chart.set_x_range(0.0, 360.0);
    chart.set_y_range(0.0, 3.0);
    let cfg = chart.config().clone();
    let measure = CpuTextMeasure::for_style(&cfg.draw_style);
    let width = cfg.chart_area.0.width as usize;

    // Polar angle labels are the bottom labels, radius labels the left ones.
    for side in [Side::Bottom, Side::Left] {
        let mut labels = Vec::new();
        assert!(crate::chrome::emit_part_of(
            &cfg,
            &Element::AxisLabel(side.clone()),
            &measure,
            &mut Parts(&mut |part| if let DrawnPart::Text(r) = part {
                labels.push(r)
            }),
            1.0
        ));
        assert!(labels.len() >= 4, "{side:?}: {} labels", labels.len());

        // The real selection box: its rect is the whole-ring box a plain
        // outline would draw, its outline the labels themselves.
        let sel = AxisLabelElement { side: side.clone() }
            .selection_box(&cfg, &measure)
            .expect("polar tick labels are selectable");
        let ring = sel.rect();
        match sel.outline() {
            SelectionOutline::Parts(parts) => assert_eq!(
                parts.len(),
                labels.len(),
                "{side:?}: the outline holds every drawn label"
            ),
            other => panic!("{side:?}: polar tick labels outline their parts, got {other:?}"),
        }
        let layer = AxisLayerKind::Decoration;
        let base = try_raster_chart_layer_to_rgba_with_selection_at(&cfg, layer, &[], 1.0).unwrap();
        let with =
            try_raster_chart_layer_to_rgba_with_selection_at(&cfg, layer, &[sel], 1.0).unwrap();
        let touched = |x: f32, y: f32| {
            let i = (y.round() as usize * width + x.round() as usize) * 4;
            base[i..i + 4] != with[i..i + 4]
        };

        for label in &labels {
            let r = label.expanded(SELECTION_PADDING);
            assert!(
                r.width * r.height < ring.width * ring.height * 0.25,
                "{side:?}: a label box is not the ring: {r:?} in {ring:?}"
            );
            assert!(
                touched(r.x + r.width * 0.5, r.y),
                "{side:?}: the top edge of {r:?} is outlined"
            );
        }
        // No ring-sized box: its corners stay as the base raster drew them.
        for (x, y) in [
            (ring.x, ring.y),
            (ring.x + ring.width, ring.y + ring.height),
        ] {
            let off = labels
                .iter()
                .all(|l| !l.expanded(SELECTION_PADDING + 2.0).contains(x, y));
            if off {
                assert!(
                    !touched(x, y),
                    "{side:?}: ring corner ({x}, {y}) is outlined"
                );
            }
        }
    }
}

/// The plain texts a sink receives, with their drawn boxes.
#[derive(Default)]
struct TextLog(Vec<(String, RectF)>);

impl Sink for TextLog {
    fn text(&mut self, _slot: Slot, text: &crate::sink::PlacedText<'_>) {
        if let crate::sink::TextRef::Plain { text: plain, .. } = text.text {
            self.0.push((plain.to_owned(), text.rect()));
        }
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(&mut self, _: Slot, _: RectF, _: Option<Color>, _: Option<crate::sink::Border<'_>>) {}
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[crate::sink::PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(&mut self, _: Slot, _: &[[f32; 2]], _: Option<Color>, _: Option<&StrokeStyle<'_>>) {}
    fn ramp(&mut self, _: Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
}

fn category_axis(labels: &[&str]) -> AxisOptions {
    let mut axis = default_config().bottom_x;
    axis.categories = Some(
        labels
            .iter()
            .enumerate()
            .map(|(i, label)| crate::config::Category::new(format!("c{i}"), *label))
            .collect(),
    );
    axis
}

/// A categorical axis labels every category with its own label, centred on
/// its tick like a numeric label, in the axis' label style, on every side.
#[test]
fn category_labels_sit_on_their_ticks_in_category_order() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let da = DataArea(crate::layout::Rect {
        x: 80,
        y: 40,
        width: 700,
        height: 420,
    });
    for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
        let mut axis = category_axis(&names);
        // Ignored on a categorical axis.
        axis.label_style.format = LabelFormat::Scientific;
        let mut log = TextLog::default();
        emit_axis_tick_labels(
            &axis,
            side.clone(),
            &data_area_rect(&da),
            &CpuTextMeasure::with_policy(FontPolicy::Standard),
            &mut log,
        );
        let texts: Vec<&str> = log.0.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(texts, names, "{side:?}");
        for (i, (_, rect)) in log.0.iter().enumerate() {
            let tick = value_to_screen(i as f64, &axis, side.clone(), &data_area_rect(&da));
            let (centre, along) = match side {
                Side::Top | Side::Bottom => (rect.x + rect.width * 0.5, tick.0),
                Side::Left | Side::Right => (rect.y + rect.height * 0.5, tick.1),
            };
            assert!(
                (centre - along).abs() < 1.0,
                "{side:?} {i}: {centre} vs {along}"
            );
        }
        // The category positions are the slot centres.
        let first = value_to_screen(0.0, &axis, side.clone(), &data_area_rect(&da));
        let slot = match side {
            Side::Top | Side::Bottom => 700.0 / 7.0,
            Side::Left | Side::Right => 420.0 / 7.0,
        };
        match side {
            Side::Top | Side::Bottom => assert!((first.0 - (80.0 + slot * 0.5)).abs() < 1e-3),
            Side::Left | Side::Right => {
                assert!((first.1 - (40.0 + 420.0 - slot * 0.5)).abs() < 1e-3)
            }
        }
        // Hidden labels emit nothing.
        axis.label_style.label_visible = false;
        let mut hidden = TextLog::default();
        emit_axis_tick_labels(
            &axis,
            side.clone(),
            &data_area_rect(&da),
            &CpuTextMeasure::with_policy(FontPolicy::Standard),
            &mut hidden,
        );
        assert!(hidden.0.is_empty());
    }
}

/// Crowded category labels are never thinned (#205): every category is
/// named, staggered over the fewest rows that keep the labels of each row
/// clear of each other, a long label's row included. A wide axis keeps them on one row. An empty label keeps its slot
/// and draws nothing.
#[test]
fn crowded_category_labels_stagger_and_keep_every_name() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let names = [
        "North",
        "East",
        "South",
        "West and a much longer label than the others",
        "Up",
        "Down",
        "Centre",
    ];
    let narrow = RectF::from_rect(&crate::layout::Rect {
        x: 60,
        y: 20,
        width: 260,
        height: 160,
    });
    let wide = RectF::from_rect(&crate::layout::Rect {
        x: 60,
        y: 20,
        width: 4000,
        height: 160,
    });
    let axis = category_axis(&names);
    let gap = axis.label_style.font_size * 0.5;
    let mut log = TextLog::default();
    emit_axis_tick_labels(
        &axis,
        Side::Bottom,
        &narrow,
        &CpuTextMeasure::with_policy(FontPolicy::Standard),
        &mut log,
    );
    let kept: Vec<usize> = log
        .0
        .iter()
        .map(|(t, _)| names.iter().position(|n| n == t).unwrap())
        .collect();
    assert_eq!(kept, (0..names.len()).collect::<Vec<_>>(), "every name");
    let mut rows: Vec<f32> = log.0.iter().map(|(_, b)| b.y).collect();
    rows.sort_by(f32::total_cmp);
    rows.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    assert!(rows.len() > 1 && rows.len() < names.len(), "{rows:?}");
    for row in &rows {
        let on_row: Vec<&RectF> = log
            .0
            .iter()
            .filter(|(_, b)| (b.y - row).abs() < 0.5)
            .map(|(_, b)| b)
            .collect();
        for pair in on_row.windows(2) {
            assert!(
                pair[1].x >= pair[0].x + pair[0].width + gap - 1e-3,
                "{pair:?} on row {row}"
            );
        }
    }
    let mut all = TextLog::default();
    emit_axis_tick_labels(
        &axis,
        Side::Bottom,
        &wide,
        &CpuTextMeasure::with_policy(FontPolicy::Standard),
        &mut all,
    );
    assert_eq!(all.0.len(), names.len());

    let mut with_empty = category_axis(&["A", "", "C"]);
    let mut log = TextLog::default();
    emit_axis_tick_labels(
        &with_empty,
        Side::Bottom,
        &wide,
        &CpuTextMeasure::with_policy(FontPolicy::Standard),
        &mut log,
    );
    let texts: Vec<&str> = log.0.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(texts, ["A", "C"]);
    with_empty.categories = None;
    let mut numeric = TextLog::default();
    emit_axis_tick_labels(
        &with_empty,
        Side::Bottom,
        &wide,
        &CpuTextMeasure::with_policy(FontPolicy::Standard),
        &mut numeric,
    );
    assert!(numeric.0.iter().all(|(t, _)| t != "A"));
}

/// The categorical axis strokes: a major tick at every category, no minor
/// ticks, and grid lines at the category positions when that axis' major
/// grid is on (none for its minor grid).
#[test]
fn category_ticks_and_grid_lines_are_at_the_category_positions() {
    let mut cfg = default_config();
    cfg.bottom_x = category_axis(&["a", "b", "c", "d"]);
    cfg.bottom_x.minor_count = 4;
    cfg.bottom_x.tick = TickVisibility::Outside;
    let da = cfg.data_area().unwrap();
    let majors = major_tick_values_for_axis(
        &cfg.bottom_x,
        Side::Bottom,
        &data_area_rect(&da),
        &CpuTextMeasure::with_policy(FontPolicy::Standard),
    );
    assert_eq!(majors, vec![0.0, 1.0, 2.0, 3.0]);
    assert!(
        minor_tick_values_for_axis(
            &cfg.bottom_x,
            Side::Bottom,
            &data_area_rect(&da),
            &CpuTextMeasure::with_policy(FontPolicy::Standard)
        )
        .is_empty()
    );
    let expected: Vec<f32> = (0..4)
        .map(|i| {
            value_to_screen(
                f64::from(i),
                &cfg.bottom_x,
                Side::Bottom,
                &data_area_rect(&da),
            )
            .0
        })
        .collect();
    let mut ticks = Vec::new();
    each_axis_stroke(
        &cfg.bottom_x,
        Side::Bottom,
        &data_area_rect(&da),
        None,
        None,
        // A categorical axis has no timestamp plan.
        None,
        &majors,
        1.0,
        |stroke, a, _| {
            if let AxisStroke::Tick(_) = stroke {
                ticks.push(a.0);
            }
        },
    );
    assert_eq!(ticks, expected);

    struct GridLog(Vec<(String, f32)>);
    impl Sink for GridLog {
        fn text(&mut self, _: Slot, _: &crate::sink::PlacedText<'_>) {}
        fn stroke(&mut self, _: Slot, a: [f32; 2], _: [f32; 2], style: &StrokeStyle<'_>) {
            self.0.push((style.tag.to_owned(), a[0]));
        }
        fn rect(
            &mut self,
            _: Slot,
            _: RectF,
            _: Option<Color>,
            _: Option<crate::sink::Border<'_>>,
        ) {
        }
        fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
        fn path(&mut self, _: Slot, _: &[crate::sink::PathSegment], _: &StrokeStyle<'_>) {}
        fn polygon(
            &mut self,
            _: Slot,
            _: &[[f32; 2]],
            _: Option<Color>,
            _: Option<&StrokeStyle<'_>>,
        ) {
        }
        fn ramp(&mut self, _: Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
    }
    cfg.grid.show_major_x = true;
    cfg.grid.show_minor_x = true;
    let mut grid = GridLog(Vec::new());
    emit_grid(&cfg, &data_area_rect(&da), [None, None], &mut grid, 1.0);
    let major_x: Vec<f32> = grid
        .0
        .iter()
        .filter(|(tag, _)| tag.starts_with("grid_major_x_"))
        .map(|(_, x)| *x)
        .collect();
    assert_eq!(major_x, expected);
    assert!(
        !grid
            .0
            .iter()
            .any(|(tag, _)| tag.starts_with("grid_minor_x_"))
    );
}

/// The axis, tick and grid walks take the plot rectangle: on a plot that is
/// not integer-aligned the axis line keeps its half-pixel insets from the
/// rectangle's own edges, the ticks and labels sit at the fractions of its
/// span and the grid lines run between its edges; on the rectangle of an
/// integer data area every position is the integer walk's bit for bit.
#[test]
fn the_axis_walks_take_a_fractional_plot_rectangle() {
    let mut cfg = default_config();
    cfg.bottom_x = category_axis(&["a", "b", "c", "d"]);
    let plot = RectF {
        x: 80.25,
        y: 40.5,
        width: 600.5,
        height: 300.25,
    };
    let fp = FontPolicy::Standard;
    let majors = major_tick_values_for_axis(
        &cfg.bottom_x,
        Side::Bottom,
        &plot,
        &CpuTextMeasure::with_policy(fp),
    );
    let mut line = None;
    let mut ticks = Vec::new();
    each_axis_stroke(
        &cfg.bottom_x,
        Side::Bottom,
        &plot,
        None,
        None,
        None,
        &majors,
        1.0,
        |stroke, a, b| match stroke {
            AxisStroke::Line => line = Some((a, b)),
            AxisStroke::Tick(_) => ticks.push(a),
            AxisStroke::Break(..) | AxisStroke::Frame(..) => {
                panic!("the categorical axis has no breaks")
            }
        },
    );
    assert_eq!(line, Some(((80.75, 340.25), (680.25, 340.25))));
    for (i, tick) in ticks.iter().enumerate() {
        let x = plot.x + plot.width * (i as f32 + 0.5) / 4.0;
        assert!(
            (tick.0 - x).abs() < 1e-3 && tick.1 == plot.y + plot.height,
            "{i}: {tick:?}"
        );
    }
    let mut log = TextLog::default();
    emit_axis_tick_labels(
        &cfg.bottom_x,
        Side::Bottom,
        &plot,
        &CpuTextMeasure::with_policy(fp),
        &mut log,
    );
    assert_eq!(log.0.len(), 4);
    for ((_, rect), tick) in log.0.iter().zip(&ticks) {
        assert!((rect.x + rect.width * 0.5 - tick.0).abs() < 1e-3);
        assert!(rect.y > plot.y + plot.height);
    }

    let da = cfg.data_area().unwrap();
    let exact = data_area_rect(&da);
    for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
        let integer = (
            (da.x as f32 + 0.5, da.y as f32 + 0.5),
            (
                (da.x + da.width) as f32 - 0.5,
                (da.y + da.height) as f32 - 0.5,
            ),
        );
        let (a, b) = axis_anchor(side.clone(), &exact, None);
        let expected = match side {
            Side::Top => (integer.0, (integer.1.0, integer.0.1)),
            Side::Bottom => ((integer.0.0, integer.1.1), integer.1),
            Side::Left => (integer.0, (integer.0.0, integer.1.1)),
            Side::Right => ((integer.1.0, integer.0.1), integer.1),
        };
        assert_eq!((a, b), expected, "{side:?}");
    }
}

// Adaptive log labels (#42): the pixel stage of the plan. The majors come
// from the range (`tick::log_ladder`); which of them carry a label is the
// pruning's ladder demotion and stride.

/// A label's text: a Power label as `mantissa×10^exponent`.
fn adaptive_label_text(text: &NumericTickText) -> String {
    match text {
        NumericTickText::Plain(text) => text.clone(),
        NumericTickText::Power(rich) => {
            let mut out = String::new();
            let mut exponent = false;
            for segment in rich.segments.iter().filter(|s| s.math_node.is_none()) {
                if !exponent && segment.math_parent.is_some_and(|p| p.slot == 1) {
                    out.push('^');
                    exponent = true;
                }
                out.push(segment.text);
            }
            out
        }
    }
}

/// An adaptive log axis over `min..max` with the label style
/// `Chart::set_y_range` writes for a log axis (Power, one significant digit)
/// at 12 px, `format` in its place, drawn along `px` pixels, everything
/// scaled by `scale`.
fn adaptive_axis(min: f64, max: f64, format: LabelFormat, scale: f32) -> AxisOptions {
    let mut axis = default_config().bottom_x;
    axis.scale = AxisScale::Logarithmic;
    axis.min = min;
    axis.max = max;
    axis.minor_count = 8;
    axis.log_ticks = LogTickPolicy::Adaptive;
    axis.label_style.format = format;
    axis.label_style.significant_digits = 1;
    axis.label_style.font_size = 12.0 * scale;
    axis.major_tick_length *= scale;
    axis
}

fn adaptive_labels(
    axis: &AxisOptions,
    px: u32,
    side: Side,
    scale: u32,
    fp: FontPolicy,
) -> Vec<NumericTickLabel> {
    let (width, height) = match side {
        Side::Top | Side::Bottom => (px, 160),
        Side::Left | Side::Right => (220, px),
    };
    let da = DataArea(crate::layout::Rect {
        x: 60 * scale,
        y: 20 * scale,
        width: width * scale,
        height: height * scale,
    });
    visible_numeric_labels(
        axis,
        side.clone(),
        &CpuTextMeasure::with_policy(fp),
        &major_tick_values(axis),
        |value| value_to_screen(value, axis, side.clone(), &data_area_rect(&da)),
    )
}

const ADAPTIVE_RANGES: [(f64, f64); 9] = [
    (1e-9, 1e9),
    (0.5, 2000.0),
    (1.0, 1e3),
    (1.0, 1e6),
    (1.0, 100.0),
    (3e3, 8e5),
    (1e4, 8e4),
    (8e3, 1.2e4),
    (2.1e4, 2.9e4),
];

fn adaptive_formats() -> [(&'static str, LabelFormat); 4] {
    [
        ("Power", LabelFormat::Power),
        ("Sci", LabelFormat::Scientific),
        ("Dec", LabelFormat::Decimal),
        (
            "Plain",
            LabelFormat::Plain(crate::format::PlainNumberFormat::AUTO),
        ),
    ]
}

/// The labelled values and texts of every range of the plan's table ×
/// pixel length {120, 240, 480, 960} × side × the four numeric formats, at
/// 12 px. Top draws what Bottom draws and Right what Left draws, inverted
/// draws the same, and `scaled(2.0)` draws the same except for the
/// [`ADAPTIVE_2X_EXCEPTIONS`].
#[test]
fn adaptive_log_label_tables() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let fp = FontPolicy::Standard;
    let mut mismatches = Vec::new();
    let texts = |labels: &[NumericTickLabel]| {
        labels
            .iter()
            .map(|label| adaptive_label_text(&label.text))
            .collect::<Vec<_>>()
    };
    let mut table = String::new();
    for (min, max) in ADAPTIVE_RANGES {
        for px in [120, 240, 480, 960] {
            for (side, twin) in [(Side::Bottom, Side::Top), (Side::Left, Side::Right)] {
                table.push_str(&format!("{min:e}..{max:e} @{px} {side:?}"));
                for (name, format) in adaptive_formats() {
                    let axis = adaptive_axis(min, max, format.clone(), 1.0);
                    let labels = adaptive_labels(&axis, px, side.clone(), 1, fp);
                    let drawn = texts(&labels);
                    let label = format!("{min:e}..{max:e} @{px} {side:?} {name}");
                    assert_eq!(
                        texts(&adaptive_labels(&axis, px, twin.clone(), 1, fp)),
                        drawn,
                        "{label}: {twin:?}"
                    );
                    let scaled = adaptive_axis(min, max, format.clone(), 2.0);
                    let twice = texts(&adaptive_labels(&scaled, px, side.clone(), 2, fp));
                    if twice != drawn {
                        mismatches.push(label.clone());
                    }
                    let mut inverted = axis.clone();
                    inverted.inverted = true;
                    assert_eq!(
                        texts(&adaptive_labels(&inverted, px, side.clone(), 1, fp)),
                        drawn,
                        "{label}: inverted"
                    );
                    table.push_str(&format!(" | {name}: {}", drawn.join(" ")));
                }
                table.push('\n');
            }
        }
    }
    assert_eq!(table, ADAPTIVE_LABEL_TABLE, "\n{table}");
    assert_eq!(
        mismatches, ADAPTIVE_2X_EXCEPTIONS,
        "the cells that differ at 2x"
    );
}

const ADAPTIVE_LABEL_TABLE: &str = r#"1e-9..1e9 @120 Bottom | Power: 10^-9 10^-3 10^3 10^9 | Sci: 1e-9 1e-3 1e3 1e9 | Dec: 0.000000001 1000000 | Plain: 1.00e-9 1.00e6
1e-9..1e9 @120 Left | Power: 10^-9 10^-6 10^-3 10^0 10^3 10^6 10^9 | Sci: 1e-9 1e-6 1e-3 1e0 1e3 1e6 1e9 | Dec: 0.000000001 0.000001 0.001 1 1000 1000000 1000000000 | Plain: 1.00e-9 1.00e-6 0.001 1 1000 1.00e6 1.00e9
1e-9..1e9 @240 Bottom | Power: 10^-9 10^-6 10^-3 10^0 10^3 10^6 10^9 | Sci: 1e-9 1e-6 1e-3 1e0 1e3 1e6 1e9 | Dec: 0.000000001 0.001 1000 1000000000 | Plain: 1.00e-9 0.001 1000 1.00e9
1e-9..1e9 @240 Left | Power: 10^-9 10^-6 10^-3 10^0 10^3 10^6 10^9 | Sci: 1e-9 1e-6 1e-3 1e0 1e3 1e6 1e9 | Dec: 0.000000001 0.000001 0.001 1 1000 1000000 1000000000 | Plain: 1.00e-9 1.00e-6 0.001 1 1000 1.00e6 1.00e9
1e-9..1e9 @480 Bottom | Power: 10^-9 10^-6 10^-3 10^0 10^3 10^6 10^9 | Sci: 1e-9 1e-6 1e-3 1e0 1e3 1e6 1e9 | Dec: 0.000000001 0.000001 0.001 1 1000 1000000 1000000000 | Plain: 1.00e-9 1.00e-6 0.001 1 1000 1.00e6 1.00e9
1e-9..1e9 @480 Left | Power: 10^-9 10^-6 10^-3 10^0 10^3 10^6 10^9 | Sci: 1e-9 1e-6 1e-3 1e0 1e3 1e6 1e9 | Dec: 0.000000001 0.000001 0.001 1 1000 1000000 1000000000 | Plain: 1.00e-9 1.00e-6 0.001 1 1000 1.00e6 1.00e9
1e-9..1e9 @960 Bottom | Power: 10^-9 10^-6 10^-3 10^0 10^3 10^6 10^9 | Sci: 1e-9 1e-6 1e-3 1e0 1e3 1e6 1e9 | Dec: 0.000000001 0.000001 0.001 1 1000 1000000 1000000000 | Plain: 1.00e-9 1.00e-6 0.001 1 1000 1.00e6 1.00e9
1e-9..1e9 @960 Left | Power: 10^-9 10^-6 10^-3 10^0 10^3 10^6 10^9 | Sci: 1e-9 1e-6 1e-3 1e0 1e3 1e6 1e9 | Dec: 0.000000001 0.000001 0.001 1 1000 1000000 1000000000 | Plain: 1.00e-9 1.00e-6 0.001 1 1000 1.00e6 1.00e9
5e-1..2e3 @120 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
5e-1..2e3 @120 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
5e-1..2e3 @240 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
5e-1..2e3 @240 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
5e-1..2e3 @480 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
5e-1..2e3 @480 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
5e-1..2e3 @960 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
5e-1..2e3 @960 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @120 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @120 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @240 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @240 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @480 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @480 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @960 Bottom | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e3 @960 Left | Power: 10^0 10^1 10^2 10^3 | Sci: 1e0 1e1 1e2 1e3 | Dec: 1 10 100 1000 | Plain: 1 10 100 1000
1e0..1e6 @120 Bottom | Power: 10^0 10^2 10^4 10^6 | Sci: 1e0 1e2 1e4 1e6 | Dec: 1 100000 | Plain: 1 100000
1e0..1e6 @120 Left | Power: 10^0 10^1 10^2 10^3 10^4 10^5 10^6 | Sci: 1e0 1e1 1e2 1e3 1e4 1e5 1e6 | Dec: 1 10 100 1000 10000 100000 1000000 | Plain: 1 10 100 1000 10000 100000 1.00e6
1e0..1e6 @240 Bottom | Power: 10^0 10^1 10^2 10^3 10^4 10^5 10^6 | Sci: 1e0 1e1 1e2 1e3 1e4 1e5 1e6 | Dec: 1 100 10000 1000000 | Plain: 1 100 10000 1.00e6
1e0..1e6 @240 Left | Power: 10^0 10^1 10^2 10^3 10^4 10^5 10^6 | Sci: 1e0 1e1 1e2 1e3 1e4 1e5 1e6 | Dec: 1 10 100 1000 10000 100000 1000000 | Plain: 1 10 100 1000 10000 100000 1.00e6
1e0..1e6 @480 Bottom | Power: 10^0 10^1 10^2 10^3 10^4 10^5 10^6 | Sci: 1e0 1e1 1e2 1e3 1e4 1e5 1e6 | Dec: 1 10 100 1000 10000 100000 1000000 | Plain: 1 10 100 1000 10000 100000 1.00e6
1e0..1e6 @480 Left | Power: 10^0 10^1 10^2 10^3 10^4 10^5 10^6 | Sci: 1e0 1e1 1e2 1e3 1e4 1e5 1e6 | Dec: 1 10 100 1000 10000 100000 1000000 | Plain: 1 10 100 1000 10000 100000 1.00e6
1e0..1e6 @960 Bottom | Power: 10^0 10^1 10^2 10^3 10^4 10^5 10^6 | Sci: 1e0 1e1 1e2 1e3 1e4 1e5 1e6 | Dec: 1 10 100 1000 10000 100000 1000000 | Plain: 1 10 100 1000 10000 100000 1.00e6
1e0..1e6 @960 Left | Power: 10^0 10^1 10^2 10^3 10^4 10^5 10^6 | Sci: 1e0 1e1 1e2 1e3 1e4 1e5 1e6 | Dec: 1 10 100 1000 10000 100000 1000000 | Plain: 1 10 100 1000 10000 100000 1.00e6
1e0..1e2 @120 Bottom | Power: 10^0 10^1 10^2 | Sci: 1e0 1e1 1e2 | Dec: 1 10 100 | Plain: 1 10 100
1e0..1e2 @120 Left | Power: 10^0 2×10^0 5×10^0 10^1 2×10^1 5×10^1 10^2 | Sci: 1e0 2e0 5e0 1e1 2e1 5e1 1e2 | Dec: 1 2 5 10 20 50 100 | Plain: 1 2 5 10 20 50 100
1e0..1e2 @240 Bottom | Power: 10^0 2×10^0 5×10^0 10^1 2×10^1 5×10^1 10^2 | Sci: 1e0 2e0 5e0 1e1 2e1 5e1 1e2 | Dec: 1 2 5 10 20 50 100 | Plain: 1 2 5 10 20 50 100
1e0..1e2 @240 Left | Power: 10^0 2×10^0 5×10^0 10^1 2×10^1 5×10^1 10^2 | Sci: 1e0 2e0 5e0 1e1 2e1 5e1 1e2 | Dec: 1 2 5 10 20 50 100 | Plain: 1 2 5 10 20 50 100
1e0..1e2 @480 Bottom | Power: 10^0 2×10^0 5×10^0 10^1 2×10^1 5×10^1 10^2 | Sci: 1e0 2e0 5e0 1e1 2e1 5e1 1e2 | Dec: 1 2 5 10 20 50 100 | Plain: 1 2 5 10 20 50 100
1e0..1e2 @480 Left | Power: 10^0 2×10^0 5×10^0 10^1 2×10^1 5×10^1 10^2 | Sci: 1e0 2e0 5e0 1e1 2e1 5e1 1e2 | Dec: 1 2 5 10 20 50 100 | Plain: 1 2 5 10 20 50 100
1e0..1e2 @960 Bottom | Power: 10^0 2×10^0 5×10^0 10^1 2×10^1 5×10^1 10^2 | Sci: 1e0 2e0 5e0 1e1 2e1 5e1 1e2 | Dec: 1 2 5 10 20 50 100 | Plain: 1 2 5 10 20 50 100
1e0..1e2 @960 Left | Power: 10^0 2×10^0 5×10^0 10^1 2×10^1 5×10^1 10^2 | Sci: 1e0 2e0 5e0 1e1 2e1 5e1 1e2 | Dec: 1 2 5 10 20 50 100 | Plain: 1 2 5 10 20 50 100
3e3..8e5 @120 Bottom | Power: 10^4 10^5 | Sci: 1e4 1e5 | Dec: 10000 100000 | Plain: 10000 100000
3e3..8e5 @120 Left | Power: 10^4 10^5 | Sci: 5e3 1e4 2e4 5e4 1e5 2e5 5e5 | Dec: 5000 10000 20000 50000 100000 200000 500000 | Plain: 5000 10000 20000 50000 100000 200000 500000
3e3..8e5 @240 Bottom | Power: 10^4 10^5 | Sci: 5e3 1e4 2e4 5e4 1e5 2e5 5e5 | Dec: 10000 100000 | Plain: 10000 100000
3e3..8e5 @240 Left | Power: 5×10^3 10^4 2×10^4 5×10^4 10^5 2×10^5 5×10^5 | Sci: 5e3 1e4 2e4 5e4 1e5 2e5 5e5 | Dec: 5000 10000 20000 50000 100000 200000 500000 | Plain: 5000 10000 20000 50000 100000 200000 500000
3e3..8e5 @480 Bottom | Power: 5×10^3 10^4 2×10^4 5×10^4 10^5 2×10^5 5×10^5 | Sci: 5e3 1e4 2e4 5e4 1e5 2e5 5e5 | Dec: 5000 10000 20000 50000 100000 200000 500000 | Plain: 5000 10000 20000 50000 100000 200000 500000
3e3..8e5 @480 Left | Power: 5×10^3 10^4 2×10^4 5×10^4 10^5 2×10^5 5×10^5 | Sci: 5e3 1e4 2e4 5e4 1e5 2e5 5e5 | Dec: 5000 10000 20000 50000 100000 200000 500000 | Plain: 5000 10000 20000 50000 100000 200000 500000
3e3..8e5 @960 Bottom | Power: 5×10^3 10^4 2×10^4 5×10^4 10^5 2×10^5 5×10^5 | Sci: 5e3 1e4 2e4 5e4 1e5 2e5 5e5 | Dec: 5000 10000 20000 50000 100000 200000 500000 | Plain: 5000 10000 20000 50000 100000 200000 500000
3e3..8e5 @960 Left | Power: 5×10^3 10^4 2×10^4 5×10^4 10^5 2×10^5 5×10^5 | Sci: 5e3 1e4 2e4 5e4 1e5 2e5 5e5 | Dec: 5000 10000 20000 50000 100000 200000 500000 | Plain: 5000 10000 20000 50000 100000 200000 500000
1e4..8e4 @120 Bottom | Power: 10^4 2×10^4 5×10^4 | Sci: 1e4 2e4 5e4 | Dec: 10000 20000 50000 | Plain: 10000 20000 50000
1e4..8e4 @120 Left | Power: 10^4 2×10^4 5×10^4 | Sci: 1e4 2e4 5e4 | Dec: 10000 20000 50000 | Plain: 10000 20000 50000
1e4..8e4 @240 Bottom | Power: 10^4 2×10^4 5×10^4 | Sci: 1e4 2e4 5e4 | Dec: 10000 20000 50000 | Plain: 10000 20000 50000
1e4..8e4 @240 Left | Power: 10^4 2×10^4 5×10^4 | Sci: 1e4 2e4 3e4 4e4 5e4 6e4 7e4 8e4 | Dec: 10000 20000 30000 40000 50000 60000 70000 80000 | Plain: 10000 20000 30000 40000 50000 60000 70000 80000
1e4..8e4 @480 Bottom | Power: 10^4 2×10^4 5×10^4 | Sci: 1e4 2e4 3e4 4e4 5e4 6e4 7e4 8e4 | Dec: 10000 20000 50000 | Plain: 10000 20000 50000
1e4..8e4 @480 Left | Power: 10^4 2×10^4 3×10^4 4×10^4 5×10^4 6×10^4 7×10^4 8×10^4 | Sci: 1e4 2e4 3e4 4e4 5e4 6e4 7e4 8e4 | Dec: 10000 20000 30000 40000 50000 60000 70000 80000 | Plain: 10000 20000 30000 40000 50000 60000 70000 80000
1e4..8e4 @960 Bottom | Power: 10^4 2×10^4 3×10^4 4×10^4 5×10^4 6×10^4 7×10^4 8×10^4 | Sci: 1e4 2e4 3e4 4e4 5e4 6e4 7e4 8e4 | Dec: 10000 20000 30000 40000 50000 60000 70000 80000 | Plain: 10000 20000 30000 40000 50000 60000 70000 80000
1e4..8e4 @960 Left | Power: 10^4 2×10^4 3×10^4 4×10^4 5×10^4 6×10^4 7×10^4 8×10^4 | Sci: 1e4 2e4 3e4 4e4 5e4 6e4 7e4 8e4 | Dec: 10000 20000 30000 40000 50000 60000 70000 80000 | Plain: 10000 20000 30000 40000 50000 60000 70000 80000
8e3..1.2e4 @120 Bottom | Power: 8×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 10000 | Plain: 8000 10000
8e3..1.2e4 @120 Left | Power: 8×10^3 9×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 9000 10000 | Plain: 8000 9000 10000
8e3..1.2e4 @240 Bottom | Power: 8×10^3 9×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 9000 10000 | Plain: 8000 9000 10000
8e3..1.2e4 @240 Left | Power: 8×10^3 9×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 9000 10000 | Plain: 8000 9000 10000
8e3..1.2e4 @480 Bottom | Power: 8×10^3 9×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 9000 10000 | Plain: 8000 9000 10000
8e3..1.2e4 @480 Left | Power: 8×10^3 9×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 9000 10000 | Plain: 8000 9000 10000
8e3..1.2e4 @960 Bottom | Power: 8×10^3 9×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 9000 10000 | Plain: 8000 9000 10000
8e3..1.2e4 @960 Left | Power: 8×10^3 9×10^3 10^4 | Sci: 8e3 9e3 1e4 | Dec: 8000 9000 10000 | Plain: 8000 9000 10000
2.1e4..2.9e4 @120 Bottom | Power:  | Sci:  | Dec:  | Plain: 
2.1e4..2.9e4 @120 Left | Power:  | Sci:  | Dec:  | Plain: 
2.1e4..2.9e4 @240 Bottom | Power:  | Sci:  | Dec:  | Plain: 
2.1e4..2.9e4 @240 Left | Power:  | Sci:  | Dec:  | Plain: 
2.1e4..2.9e4 @480 Bottom | Power:  | Sci:  | Dec:  | Plain: 
2.1e4..2.9e4 @480 Left | Power:  | Sci:  | Dec:  | Plain: 
2.1e4..2.9e4 @960 Bottom | Power:  | Sci:  | Dec:  | Plain: 
2.1e4..2.9e4 @960 Left | Power:  | Sci:  | Dec:  | Plain: 
"#;

/// The cells whose labels differ at 2x: none. The layout measures unhinted
/// glyph metrics, which scale linearly (#357), so a 120 px axis keeps the
/// same labels at 1x and 2x. (Hinted metrics made the digit box of a plain
/// label 9 px tall at 12 px and 17 px at 24 px, so three cells of the
/// 3e3..8e5 range at 120 px once dropped labels at 1x only.)
const ADAPTIVE_2X_EXCEPTIONS: [&str; 0] = [];

/// Whatever the pixels, the labels kept are a ladder's labels or every n-th
/// of them, with half an em between neighbours, on every side, inverted and
/// with both font policies; the requested ticks and font are not
/// rewritten.
#[test]
fn adaptive_log_labels_keep_a_ladder_or_a_strided_decade_subset() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for fp in [FontPolicy::Standard, FontPolicy::Handwritten] {
        for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
            for inverted in [false, true] {
                for (min, max) in ADAPTIVE_RANGES {
                    for px in [60, 120, 160, 240, 480, 960] {
                        for (_, format) in adaptive_formats() {
                            let mut axis = adaptive_axis(min, max, format, 1.0);
                            axis.label_style.font_size = 18.0;
                            axis.inverted = inverted;
                            let original = axis.clone();
                            let majors = major_tick_values(&axis);
                            let labels = adaptive_labels(&axis, px, side.clone(), 1, fp);
                            let label = format!("{min:e}..{max:e} @{px} {side:?} {inverted}");
                            let kept: Vec<u64> =
                                labels.iter().map(|label| label.value.to_bits()).collect();
                            // A ladder's labels (the axis' own counts as
                            // "every label") or every n-th of them.
                            let mut ladders = vec![u16::MAX];
                            ladders.extend(crate::tick::log_label_ladders(&axis));
                            let matches = ladders.iter().any(|mask| {
                                let on: Vec<u64> = majors
                                    .iter()
                                    .filter(|v| {
                                        crate::tick::log_multiple(**v)
                                            .is_some_and(|m| mask & (1 << m) != 0)
                                    })
                                    .map(|v| v.to_bits())
                                    .collect();
                                [1, 2, 5, 10, 20, 50, 100].into_iter().any(|stride| {
                                    on.iter().copied().step_by(stride).collect::<Vec<_>>() == kept
                                })
                            });
                            assert!(matches, "{label}: {kept:?} of {majors:?}");
                            for pair in labels.windows(2) {
                                let (a, b) = (pair[0].bounds, pair[1].bounds);
                                let gap = axis.label_style.font_size * 0.5 - 1e-3;
                                let apart = |a0: f32, a1: f32, b0: f32, b1: f32| {
                                    b0 >= a1 + gap || a0 >= b1 + gap
                                };
                                assert!(
                                    apart(a.x, a.x + a.width, b.x, b.x + b.width)
                                        || apart(a.y, a.y + a.height, b.y, b.y + b.height),
                                    "{label}: {a:?} and {b:?} crowd"
                                );
                            }
                            assert_eq!(axis, original, "{label}");
                        }
                    }
                }
            }
        }
    }
}

/// The plan's example: on a 160 px axis at 12 px the 1..9 labels of
/// 1e4..8e4 collide (about 10 px apart) and are demoted to 1e4, 2e4, 5e4,
/// at 1x and at 2x; a longer axis, a smaller font or a zoom brings labels
/// back without another fit, and a decade ladder thins by stride.
#[test]
fn adaptive_log_label_density_recovers_on_resize_zoom_and_font_changes() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let fp = FontPolicy::Standard;
    let values = |axis: &AxisOptions, px, scale| {
        adaptive_labels(axis, px, Side::Left, scale, fp)
            .iter()
            .map(|label| label.value)
            .collect::<Vec<_>>()
    };
    let axis = adaptive_axis(1e4, 8e4, LabelFormat::Power, 1.0);
    assert_eq!(
        major_tick_values(&axis),
        [1e4, 2e4, 3e4, 4e4, 5e4, 6e4, 7e4, 8e4]
    );
    assert_eq!(values(&axis, 160, 1), [1e4, 2e4, 5e4]);
    let scaled = adaptive_axis(1e4, 8e4, LabelFormat::Power, 2.0);
    assert_eq!(values(&scaled, 160, 2), [1e4, 2e4, 5e4]);
    // Resize: every label comes back.
    assert_eq!(values(&axis, 960, 1), major_tick_values(&axis));
    // Font: a smaller font keeps more.
    let mut small = axis.clone();
    small.label_style.font_size = 4.0;
    assert!(values(&small, 160, 1).len() > 3);
    // Zoom out: the 1-2-5 ladder, then decades.
    let wide = adaptive_axis(3e3, 8e5, LabelFormat::Power, 1.0);
    assert_eq!(values(&wide, 960, 1), [5e3, 1e4, 2e4, 5e4, 1e5, 2e5, 5e5]);
    assert_eq!(values(&wide, 60, 1), [1e4, 1e5]);
    let decades = adaptive_axis(1e4, 1e8, LabelFormat::Power, 1.0);
    assert_eq!(values(&decades, 960, 1), [1e4, 1e5, 1e6, 1e7, 1e8]);
    // Under the default policy the same range keeps its one decade.
    let mut written = axis.clone();
    written.log_ticks = LogTickPolicy::Decades;
    assert_eq!(values(&written, 960, 1), [1e4]);
}

/// Extreme ranges plan a decade ladder (no demotion) or a bounded
/// multiple ladder, and their labels stay finite and apart.
#[test]
fn adaptive_log_labels_on_extreme_ranges() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for (min, max) in [
        (f64::from_bits(1), f64::MAX),
        (1e300, f64::MAX),
        (1e307, f64::MAX),
        (1e-320, 1e-300),
        (0.0, f64::NAN),
    ] {
        let axis = adaptive_axis(min, max, LabelFormat::Power, 1.0);
        let labels = adaptive_labels(&axis, 480, Side::Bottom, 1, FontPolicy::Standard);
        assert!(!labels.is_empty(), "{min:e}..{max:e}");
        for label in &labels {
            assert!(label.value.is_finite() && label.value > 0.0);
            assert!(label.position.0.is_finite() && label.position.1.is_finite());
        }
    }
}

/// The colourbar's labels go through the same pruning: an adaptive bar over
/// 1e4..8e4 labels a 1-2-5 or 1..9 subset of its majors, the same at 2x.
#[test]
fn an_adaptive_colorbar_labels_its_ladder() {
    let _fonts = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut config = default_config();
    let mut bar = crate::default::default_colorbar_options();
    bar.axis.scale = AxisScale::Logarithmic;
    bar.axis.min = 1e4;
    bar.axis.max = 8e4;
    bar.axis.log_ticks = LogTickPolicy::Adaptive;
    bar.axis.label_style.format = LabelFormat::Power;
    bar.axis.label_style.significant_digits = 1;
    config.colorbar = Some(bar);
    let drawn = |config: &Config| {
        let bar = config.colorbar.as_ref().unwrap();
        let strip = strip_rect(config);
        let fp = FontPolicy::for_style(&config.draw_style);
        let mut out = Vec::new();
        each_colorbar_tick_label(
            &bar.axis,
            bar.side.clone(),
            &strip,
            &CpuTextMeasure::with_policy(fp),
            &major_tick_values(&bar.axis),
            |text, _| {
                out.push(match text {
                    TickText::Plain(text) => text.to_string(),
                    TickText::Power(rich) => rich.segments.iter().map(|s| s.text).collect(),
                })
            },
        );
        out
    };
    let one = drawn(&config);
    assert!(one.len() >= 3, "{one:?}");
    assert!(one.iter().any(|text| text.starts_with('2')), "{one:?}");
    assert_eq!(drawn(&config.scaled(2.0)), one);
    let mut decades = config.clone();
    decades.colorbar.as_mut().unwrap().axis.log_ticks = LogTickPolicy::Decades;
    assert_eq!(drawn(&decades).len(), 1);
}

/// CANVAS_RGBA_LEN (#152): a canvas holds `width * height * 4` bytes for
/// any size (odd, one pixel wide or tall, wider than 2048), and the
/// passes that index those bytes by `(y * width + x) * 4` from the canvas
/// size (the space backdrop, the glow bloom over a fully opaque canvas so
/// no block is skipped, and the quarter-turn mask blit at every turn and
/// at offsets inside, at and past every edge) run without panicking and
/// leave the length as it was.
#[test]
fn canvas_passes_index_within_width_times_height_pixels() {
    use crate::raster::Canvas;
    assert!(Canvas::new(0, 4).is_none() && Canvas::new(4, 0).is_none());
    let mask = [255u8; 6];
    for (w, h) in [(1, 1), (1, 7), (3, 5), (4, 4), (5, 3), (2049, 3)] {
        let len = (w * h * 4) as usize;
        let mut canvas = Canvas::new(w, h).unwrap();
        assert_eq!(canvas.size(), (w, h));
        assert_eq!(canvas.pixels_mut().len(), len);
        draw_space_background(&mut canvas, 0, 2.0, 4.0);
        assert_eq!(canvas.pixels_mut().len(), len);
        canvas.pixels_mut().fill(255);
        apply_decoration_glow(&mut canvas, 2.0);
        assert_eq!(canvas.pixels_mut().len(), len);
        let (wi, hi) = (w as i32, h as i32);
        let offsets = |n: i32| [-n, -1, 0, n - 1, n, i32::MAX, i32::MIN];
        for turn in 0..4 {
            for ix in offsets(wi) {
                for iy in offsets(hi) {
                    canvas.blit_mask_orthogonal(ix, iy, 3, 2, &mask, &Color::WHITE, turn);
                    canvas.blit_mask_orthogonal(ix, iy, w, h, &[200; 4], &Color::BLACK, turn);
                }
            }
        }
        assert_eq!(canvas.size(), (w, h));
        assert_eq!(canvas.into_rgba().len(), len);
    }
}

/// LABEL_STRIDE_INDEX_LT_COUNT (#152): `label_stride` asks for the bounds
/// of label `index < count` only, for no, one, two and 10 000 labels, both
/// when every label overlaps the last (the stride grows past the count)
/// and when none does (stride 1). The numeric pruning that demotes a
/// crowded adaptive log axis through its ladders and strides over the kept
/// labels answers every label it keeps from its own list.
#[test]
fn label_stride_asks_for_labels_within_the_count_only() {
    use crate::decoration_render::{label_stride, prune_numeric_labels};
    let same = RectF {
        x: 0.0,
        y: 0.0,
        width: 40.0,
        height: 12.0,
    };
    for count in [0usize, 1, 2, 10_000] {
        let asked = std::cell::Cell::new(0usize);
        let crowded = label_stride(count, 12.0, |index| {
            assert!(index < count, "label {index} of {count}");
            asked.set(asked.get() + 1);
            same
        });
        assert!(crowded >= 1);
        assert!(count <= 1 || crowded >= count, "{count}: stride {crowded}");
        let apart = label_stride(count, 12.0, |index| {
            assert!(index < count, "label {index} of {count}");
            RectF {
                x: index as f32 * 100.0,
                ..same
            }
        });
        assert_eq!(apart, 1);
    }

    let mut axis = default_config().bottom_x;
    axis.scale = AxisScale::Logarithmic;
    axis.log_ticks = crate::config::LogTickPolicy::Adaptive;
    // Within one decade the axis labels every mantissa, so a crowded axis
    // is demoted through all three ladders.
    axis.min = 2.0;
    axis.max = 9.0;
    assert_eq!(crate::tick::log_label_ladders(&axis).len(), 3);
    let majors: Vec<f64> = (0..3)
        .flat_map(|k| (1..10).map(move |m| m as f64 * 10f64.powi(k)))
        .chain([1000.0])
        .collect();
    for spread in [0.0f32, 1.0, 40.0, 400.0] {
        let kept = prune_numeric_labels(
            &axis,
            &CpuTextMeasure::with_policy(FontPolicy::Standard),
            &majors,
            |value| (value.log10() as f32 * spread, 0.0),
            |(x, y), m| RectF {
                x,
                y,
                width: m.width,
                height: m.height(),
            },
        );
        assert!(!kept.is_empty() && kept.len() <= majors.len(), "{spread}");
        assert!(kept.iter().all(|label| majors.contains(&label.value)));
    }
    assert!(
        prune_numeric_labels(
            &axis,
            &CpuTextMeasure::with_policy(FontPolicy::Standard),
            &[],
            |_| (0.0, 0.0),
            |_, _| same
        )
        .is_empty()
    );
}

// ───── #589: the chrome of a crowded categorical axis ─────

/// A 1280 x 720 chart whose bottom axis has the `n` categories `0..n`,
/// with its grid lines and tick marks drawn.
fn crowded_categories(n: usize) -> Config {
    let mut config = default_config();
    config.chart_area.0.width = 1280;
    config.chart_area.0.height = 720;
    config.bottom_x.categories = Some(
        (0..n)
            .map(|i| crate::config::Category::new(format!("c{i}"), format!("{i}")))
            .collect(),
    );
    config.grid.show_major_x = true;
    config.bottom_x.tick = TickVisibility::Outside;
    config
}

/// Both layers of `config`.
fn chrome_layers(config: &Config) -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (config.chart_area.0.width, config.chart_area.0.height);
    let mut below = Canvas::new(w, h).unwrap();
    let mut above = Canvas::new(w, h).unwrap();
    draw_layers(Some(&mut below), Some(&mut above), config, &[], 1.0).unwrap();
    (below.into_rgba(), above.into_rgba())
}

/// #589: a plain label placed outside the canvas is not drawn, and the
/// raster is byte-identical to the one that draws it. A crowded axis
/// staggers its labels over hundreds of rows, of which a few are inside
/// the chart area.
#[test]
fn off_canvas_labels_are_skipped_without_changing_a_pixel() {
    use crate::decoration_render::{DRAW_OFF_CANVAS_TEXT, TEXTS_SKIPPED};
    use crate::text::MeasureText;
    let config = crowded_categories(10_000);
    DRAW_OFF_CANVAS_TEXT.with(|draw| draw.set(true));
    let drawn = chrome_layers(&config);
    DRAW_OFF_CANVAS_TEXT.with(|draw| draw.set(false));
    TEXTS_SKIPPED.with(|count| count.set(0));
    let skipped = chrome_layers(&config);
    let count = TEXTS_SKIPPED.with(std::cell::Cell::get);
    assert!(count > 9_000, "{count} labels skipped of 10 000");
    assert!(count < 10_000, "the rows inside the chart area are drawn");
    assert!(drawn.1 == skipped.1, "the decoration layer changed");
    assert!(drawn.0 == skipped.0);

    // A label that reaches into the canvas from outside is drawn.
    let mut canvas = Canvas::new(64, 64).unwrap();
    let mut edge = Canvas::new(64, 64).unwrap();
    for (canvas, x) in [(&mut canvas, 8.0), (&mut edge, -20.0)] {
        let mut sink = CanvasSink::new(
            None,
            Some(canvas),
            crate::sketch::DecoStroker::Precise,
            FontPolicy::Standard,
        );
        let extents =
            CpuTextMeasure::with_policy(FontPolicy::Standard).measure_plain("000000", "", 16.0);
        sink.text(
            Slot::Above,
            &crate::sink::PlacedText {
                text: crate::sink::TextRef::Plain {
                    text: "000000",
                    family: "",
                    size: 16.0,
                    color: Color::BLACK,
                },
                origin: (x, 32.0),
                extents,
                rotation: None,
                outline: None,
            },
        );
        sink.finish().unwrap();
    }
    assert!(canvas.into_rgba().chunks_exact(4).any(|px| px[3] > 0));
    assert!(edge.into_rgba().chunks_exact(4).any(|px| px[3] > 0));
}

/// Both layers of `config`, every stroke drawn on its own as before #589,
/// and the lines the precise stroker drew.
fn chrome_layers_counted(config: &Config, each: bool) -> ((Vec<u8>, Vec<u8>), usize) {
    use crate::decoration_render::{LINES_STROKED, STROKE_EACH};
    STROKE_EACH.with(|flag| flag.set(each));
    LINES_STROKED.with(|count| count.set(0));
    let layers = chrome_layers(config);
    STROKE_EACH.with(|flag| flag.set(false));
    (layers, LINES_STROKED.with(std::cell::Cell::get))
}

/// The mean and the 99th percentile, over every pixel, of the largest
/// channel difference between two RGBA rasters (0–255).
fn colour_difference(a: &[u8], b: &[u8]) -> (f64, u8) {
    let mut diffs: Vec<u8> = a
        .chunks_exact(4)
        .zip(b.chunks_exact(4))
        .map(|(p, q)| (0..4).map(|i| p[i].abs_diff(q[i])).max().unwrap_or(0))
        .collect();
    let mean = diffs.iter().map(|d| f64::from(*d)).sum::<f64>() / diffs.len() as f64;
    diffs.sort_unstable();
    (mean, diffs[diffs.len() * 99 / 100])
}

/// #589: grid lines and tick marks closer than a device pixel are drawn
/// as one line per group, so thousands of categories on about 1 200 px
/// stroke lines in proportion to the plot's pixels, not to the categories.
/// The image stays visually the same: a tolerance pins the mean and the
/// 99th percentile colour difference against every stroke drawn on its
/// own, for opaque solid grids and for a translucent dashed one. Measured
/// on this machine (mean, p99, of 255): 1 500 categories 0, 0 (strokes
/// 0.85 px apart are not merged); 3 000: 2.9, 13 and 3.3, 14; 10 000: 0.7,
/// 1 and 4.6, 12; 40 000: 0.4, 1 and 7.3, 16. Most of the translucent
/// difference is the stroked-apart raster's own drift: 31 overlapping lines
/// of alpha 0.15 composited in 8 bits come out lighter than the grid
/// colour, which the merged line keeps.
#[test]
fn crowded_category_strokes_draw_about_one_line_per_pixel() {
    for n in [1_500, 3_000, 10_000, 40_000] {
        for translucent in [false, true] {
            let mut config = crowded_categories(n);
            if translucent {
                config.grid.major_x_color = Color {
                    r: 0.2,
                    g: 0.4,
                    b: 0.8,
                    a: 0.15,
                };
                config.grid.major_x_style = crate::line::LineStylePreset::Dash;
            }
            let context = format!("{n} categories, translucent dashed {translucent}");
            let (each, each_lines) = chrome_layers_counted(&config, true);
            let (merged, merged_lines) = chrome_layers_counted(&config, false);
            // Every category draws a grid line and a tick mark when stroked
            // apart.
            assert!(
                each_lines >= 2 * n,
                "{context}: {each_lines} lines stroked apart"
            );
            let width = config.chart_area.0.width as usize;
            assert!(
                merged_lines < 4 * width,
                "{context}: {merged_lines} lines for a {width} px wide chart"
            );
            for (layer, a, b) in [
                ("grid", &each.0, &merged.0),
                ("decoration", &each.1, &merged.1),
            ] {
                let (mean, p99) = colour_difference(a, b);
                assert!(mean < 10.0, "{context}, {layer}: mean difference {mean}");
                assert!(
                    p99 <= 24,
                    "{context}, {layer}: 99th percentile difference {p99}"
                );
            }
        }
    }
}

/// #589: where neighbouring strokes are a pixel or more apart, each is its
/// own group and the raster is byte-identical to stroking them apart.
#[test]
fn strokes_a_pixel_apart_draw_the_same_bytes() {
    for n in [3, 12, 60, 400] {
        let config = crowded_categories(n);
        let (each, _) = chrome_layers_counted(&config, true);
        let (merged, _) = chrome_layers_counted(&config, false);
        assert!(each.0 == merged.0, "{n} categories: the grid changed");
        assert!(each.1 == merged.1, "{n} categories: the decoration changed");
    }
}

/// A dash pattern is in logical pixels at 1x: a sink whose config already
/// carries the export scale draws it as long as a sink that scales a
/// logical config, so an export at 2x is the 1x picture doubled for dotted
/// grid lines too (#829). Before the fix the carried sink drew the 1x
/// pattern in output pixels: dots half as far apart.
#[test]
fn dash_pattern_scales_with_carried_export_scale() {
    let draw = |scale: f32, carried: f32| {
        let mut canvas = Canvas::new(200, 8).unwrap();
        let mut sink = CanvasSink::placed(
            None,
            Some(&mut canvas),
            crate::sketch::DecoStroker::Precise,
            FontPolicy::Standard,
            [0.0, 0.0],
            scale,
        )
        .carrying(carried);
        // The carried config holds positions and widths already scaled:
        // the line lands on output row 4, 4 px wide, in both sinks.
        let y = 4.0 / scale;
        sink.stroke(
            Slot::Above,
            [0.0, y],
            [200.0 / scale, y],
            &StrokeStyle {
                width: 2.0 * carried,
                color: Color::BLACK,
                dash: LineStylePreset::Dot.pattern(),
                tag: "grid",
            },
        );
        sink.finish().unwrap();
        canvas
            .into_rgba()
            .chunks_exact(4)
            .skip(4 * 200)
            .take(200)
            .map(|px| px[3] > 127)
            .collect::<Vec<bool>>()
    };
    // A logical config at scale 2, and the same config scaled by 2 drawn
    // at scale 1 (an export's scaled config).
    let logical = draw(2.0, 1.0);
    let carried = draw(1.0, 2.0);
    let runs = |row: &[bool]| row.windows(2).filter(|w| w[0] && !w[1]).count();
    assert!(runs(&logical) > 10, "the dotted line draws dots");
    assert_eq!(
        runs(&logical),
        runs(&carried),
        "the carried sink draws the pattern at the export scale"
    );
}
