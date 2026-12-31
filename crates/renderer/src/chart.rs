//! User-facing `Chart` — wraps a `Config` with rescale / auto_fit helpers.
//!
//! `Config` is the SSoT for chart options (axes, labels, margins, colors).
//! Edit only the desired config fields for precise control. For example,
//! changing axis `min` / `max` directly preserves its tick and label settings.
//! Convenience helpers may derive related settings: `set_x_range` chooses
//! ticks and label formatting as well as bounds, and `with_title` can grow
//! the title band. Each helper documents the fields it adjusts.
//!
//! `Chart` adds one-line conveniences (`set_x_range`, `auto_fit_x`, …) plus
//! dirty-flag tracking: `data_dirty` (GPU transform only) and `raster_dirty`
//! (CPU axis raster) are set automatically based on the kind of `Config`
//! change, and cleared by the caller via `consume_*_dirty()`.

use crate::LayerRef;
use crate::color::Color;
use crate::config::{AxisOptions, AxisScale, Config, LegendEntryKind};
use crate::data_config::{
    BarOrientation, DataRenderType, HistogramSeries, SeriesConfig, VectorSeries,
};
use crate::data_render::ColumnPool;
use crate::error::{FiggyError, Result};
use crate::format::LabelFormat;
use crate::text::{RichText, rich_segments_from_label};
use crate::text_render::CpuTextMeasure;

/// Apply min/max and scale-appropriate tick settings to one axis, for the
/// tick plan of `scale` (the axis' own scale or, for a mirrored axis, its
/// partner's). The spacing is chosen for the range the axis prints: its
/// shown range with a unit (#273), where `major_spacing` is read.
pub(crate) fn apply_axis_range(
    axis: &mut crate::config::AxisOptions,
    min: f64,
    max: f64,
    scale: &AxisScale,
) {
    // A categorical axis keeps its category range here: the `auto_fit_*`
    // family leaves it as is. A view moves it through `apply_view_range`.
    if axis.categories.is_some() {
        return;
    }
    axis.min = min;
    axis.max = max;
    match scale {
        AxisScale::Logarithmic => {
            axis.minor_count = 8;
            axis.label_style.format = LabelFormat::Power;
            axis.label_style.significant_digits = 1;
        }
        // #209: the tick walk reads the range alone; `minor_count` is a
        // switch, and the labels are percentages with each tail's digits.
        AxisScale::Probability(_) => {
            axis.minor_count = 1;
            axis.label_style.format = LabelFormat::Percent;
            axis.label_style.significant_digits = 1;
        }
        // #357: a linear axis prints clean numbers (`0.8`, `-3`, `10`). The
        // fit replaces only the formats it cannot tell from a choice: the
        // serde default `Decimal` and `Power`, the logarithmic fit's own.
        // An automatic format keeps its options, and every other format is
        // the axis' explicit choice (#417: `Percent` on a wind rose's
        // radius), kept with its significant digits.
        AxisScale::Linear => {
            axis.minor_count = 4;
            match axis.label_style.format {
                LabelFormat::Decimal | LabelFormat::Power => {
                    axis.label_style.format =
                        LabelFormat::Auto(crate::format::AutoNumberFormat::DEFAULT);
                    axis.label_style.significant_digits = 3;
                }
                LabelFormat::Timestamp(_) | LabelFormat::Auto(_) => {
                    axis.label_style.significant_digits = 3;
                }
                LabelFormat::Scientific
                | LabelFormat::Degrees
                | LabelFormat::Radians
                | LabelFormat::Percent
                | LabelFormat::Plain(_) => {}
                _ => {}
            }
        }
        // #699: degrees of latitude, the linear axis' minors and an
        // automatic format; another format is the axis' explicit choice.
        AxisScale::WebMercator => {
            axis.minor_count = 4;
            if matches!(
                axis.label_style.format,
                LabelFormat::Decimal | LabelFormat::Power
            ) {
                axis.label_style.format =
                    LabelFormat::Auto(crate::format::AutoNumberFormat::DEFAULT);
                axis.label_style.significant_digits = 3;
            }
        }
        // #551: a variant this renderer does not know; covered by
        // `AxisScale::ALL`. The axis keeps its tick and
        // label settings.
        _ => {}
    }
    // After the label format, which decides whether the unit applies.
    let (shown_min, shown_max) = axis.shown_range();
    axis.major_spacing = crate::tick::axis_major_spacing(scale, shown_min, shown_max);
}

/// The most major ticks a colour bar keeps when its range is set for it
/// (a fit or a builder): a bar is a short scale beside the plot, read for a
/// handful of values, so it takes fewer majors than a plot axis.
const COLORBAR_MAX_MAJORS: f64 = 7.0;

/// Apply min/max to a colour bar's axis as [`apply_axis_range`] does, then
/// coarsen a linear bar's major spacing along the 1, 2, 5 × 10^k ladder
/// until at most [`COLORBAR_MAX_MAJORS`] majors fall in the range it prints.
pub(crate) fn apply_colorbar_range(
    axis: &mut crate::config::AxisOptions,
    min: f64,
    max: f64,
    scale: &AxisScale,
) {
    apply_axis_range(axis, min, max, scale);
    if axis.categories.is_some() || !matches!(scale, AxisScale::Linear) {
        return;
    }
    let (lo, hi) = axis.shown_range();
    let mut step = axis.major_spacing;
    // The plot-axis rule leaves at most about 11 majors, so two steps up
    // the ladder always suffice; the bound only guards odd input.
    for _ in 0..8 {
        if !(step.is_finite() && step > 0.0) {
            return;
        }
        let majors = (hi / step).floor() - (lo / step).ceil() + 1.0;
        if !majors.is_finite() || majors <= COLORBAR_MAX_MAJORS {
            break;
        }
        let decade = 10f64.powf(step.log10().floor());
        let mantissa = (step / decade).round();
        step = decade
            * if mantissa < 1.5 {
                2.0
            } else if mantissa < 3.5 {
                5.0
            } else {
                10.0
            };
    }
    axis.major_spacing = step;
}

/// How a range reaches one axis: [`apply_view_range`] or
/// [`apply_axis_range`].
type ApplyRange = fn(&mut AxisOptions, f64, f64, &AxisScale);

/// Apply a view's range to one axis (#205): a categorical axis takes it as
/// its [`AxisOptions::category_window`] (`None` again for the full range),
/// a numeric one as [`apply_axis_range`] does.
pub(crate) fn apply_view_range(axis: &mut AxisOptions, min: f64, max: f64, scale: &AxisScale) {
    if let Some(n) = axis.category_count() {
        let full = (-0.5, n as f64 - 0.5);
        axis.category_window = ((min, max) != full).then_some([min, max]);
        return;
    }
    apply_axis_range(axis, min, max, scale);
}

/// Fill `rt.segments` with the label `s`: plain text with its `$…$` spans
/// as TeX ([`rich_segments_from_label`]).
fn fill_label_segments(rt: &mut RichText, s: &str) {
    rt.segments = rich_segments_from_label(s);
}

pub(crate) use crate::layout::guarded_log_range;

/// Positive-preserving padding for a log-scale axis: pad by
/// `padding_ratio · span` in log space on each side, then back to linear.
pub(crate) fn log_padded(min: f64, max: f64, padding_ratio: f64) -> (f64, f64) {
    if !(min.is_finite() && max.is_finite()) || min <= 0.0 || max <= min {
        return (min, max);
    }
    let lmin = min.log10();
    let lmax = max.log10();
    let span = lmax - lmin;
    let pad = span * padding_ratio.max(0.0);
    (10f64.powf(lmin - pad), 10f64.powf(lmax + pad))
}

/// The in-domain ends of a probability axis' fit (#209): the extent's ends
/// that lie in `(0, 1)`. An end outside takes the mirror of the other
/// (`1 − p`), which is where plotting positions put it (`0.5/n` and
/// `1 − 0.5/n`); the lower end may come from `min_positive` when the
/// minimum is at or below zero. Both ends outside fit nothing. No new pool
/// statistic (#209 open decision 6).
fn probability_fit_ends(ext: &FitExtent) -> Option<(f64, f64)> {
    let inside = |p: f64| p > 0.0 && p < 1.0;
    let lower = if inside(ext.min) {
        Some(ext.min)
    } else {
        ext.min_positive.filter(|&p| inside(p))
    };
    let upper = inside(ext.max).then_some(ext.max);
    let (min, max) = match (lower, upper) {
        (Some(min), Some(max)) => (min, max),
        (Some(min), None) => (min, 1.0 - min),
        (None, Some(max)) => (1.0 - max, max),
        (None, None) => return None,
    };
    (min < max).then_some((min, max))
}

/// Padding for a probability axis (#209): `padding_ratio · span` in `F⁻¹`
/// units on each side, then back to probabilities, so the padded range
/// stays inside `(0, 1)`.
fn probability_padded(scale: &AxisScale, min: f64, max: f64, padding_ratio: f64) -> (f64, f64) {
    let (Some(lo), Some(hi)) = (scale.forward(min), scale.forward(max)) else {
        return (min, max);
    };
    let pad = (hi - lo) * padding_ratio.max(0.0);
    match (scale.inverse(lo - pad), scale.inverse(hi + pad)) {
        (Some(a), Some(b)) if a > 0.0 && b < 1.0 && a < b => (a, b),
        _ => (min, max),
    }
}

/// A Web Mercator fit (#699): the latitudes `min..max`, clamped to the
/// square world, padded by `padding_ratio` of their Mercator span and kept
/// inside it. A flat extent widens by one degree each side.
fn mercator_padded(min: f64, max: f64, padding_ratio: f64) -> (f64, f64) {
    let limit = AxisScale::MERCATOR_MAX_LATITUDE;
    let (min, max) = (min.clamp(-limit, limit), max.clamp(-limit, limit));
    let (min, max) = if max > min {
        (min, max)
    } else {
        ((min - 1.0).max(-limit), (max + 1.0).min(limit))
    };
    let scale = AxisScale::WebMercator;
    let (Some(lo), Some(hi)) = (scale.forward(min), scale.forward(max)) else {
        return (min, max);
    };
    let pad = (hi - lo) * padding_ratio.max(0.0);
    match (scale.inverse(lo - pad), scale.inverse(hi + pad)) {
        (Some(a), Some(b)) => (a.max(-limit), b.min(limit)),
        _ => (min, max),
    }
}

/// One axis' fit input: the union of everything that must stay visible.
/// `min_positive` carries the log-axis safe floor (smallest positive bound)
/// so log fitting works even when the extent dips to zero or below.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitExtent {
    pub min: f64,
    pub max: f64,
    pub min_positive: Option<f64>,
}

/// What a diagonal field (#663) draws, from the extents of its x and y
/// coordinates: cell `(i, j)` sits at `(x_i + y_j) / 2`, `y_j − x_i` high,
/// and nothing below the diagonal is drawn. Empty where the matrix lies
/// wholly below it.
pub(crate) fn diagonal_fit_extents(x: FitExtent, y: FitExtent) -> (FitExtent, FitExtent) {
    let top = y.max - x.min;
    if !(x.min <= x.max && y.min <= y.max) || !(top >= 0.0) {
        return (FitExtent::EMPTY, FitExtent::EMPTY);
    }
    let across = |min: f64, max: f64| FitExtent {
        min,
        max,
        min_positive: if min > 0.0 {
            Some(min)
        } else {
            (max > 0.0).then_some(max)
        },
    };
    (
        across(0.5 * (x.min + y.min), 0.5 * (x.max + y.max)),
        across((y.min - x.max).max(0.0), top),
    )
}

impl FitExtent {
    /// Neutral element for [`Self::union`] — folds away.
    pub const EMPTY: Self = Self {
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
        min_positive: None,
    };

    /// The extent of one value: a baseline a histogram or a stem series
    /// adds to its value axis (`min_positive` only when it is above zero).
    pub fn point(value: f64) -> Self {
        Self {
            min: value,
            max: value,
            min_positive: (value > 0.0).then_some(value),
        }
    }

    /// Widen to also cover `other`.
    pub fn union(&mut self, other: &FitExtent) {
        if other.min < self.min {
            self.min = other.min;
        }
        if other.max > self.max {
            self.max = other.max;
        }
        self.min_positive = match (self.min_positive, other.min_positive) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }

    /// A fit is only meaningful over a finite, non-degenerate span — the
    /// same gate the column-union fitters have always applied.
    fn is_fittable(&self) -> bool {
        self.min.is_finite() && self.max.is_finite() && self.max > self.min
    }

    /// The extent an axis fit takes: a finite extent with no span (one
    /// value, or values that are all equal) is widened around its value by
    /// a tenth of the value's magnitude on each side, or by 0.5 around
    /// zero, so the fit can place the value in view; the fit then pads the
    /// widened span as it pads any other. Every other extent is as it is.
    fn spanned(&self) -> Self {
        let value = self.min;
        if !(value.is_finite() && self.max == value) {
            return *self;
        }
        let half = if value == 0.0 { 0.5 } else { value.abs() * 0.1 };
        let (min, max) = (value - half, value + half);
        Self {
            min,
            max,
            min_positive: if min > 0.0 {
                Some(min)
            } else {
                self.min_positive
            },
        }
    }

    /// The extent of the same values drawn `by` further along the axis: `by`
    /// data units on a linear axis, `by` decades (a factor of `10^by`) on a
    /// logarithmic one. A display shift of a line offset member
    /// (`Config::line_offset_of`); the values themselves are not moved.
    fn shifted(&self, by: f64, scale: &AxisScale) -> Self {
        if by == 0.0 {
            return *self;
        }
        if let AxisScale::Probability(_) | AxisScale::WebMercator = scale {
            // Shifted in `F⁻¹` units, as `shift_axis` shifts the axis
            // (#209, and in Mercator units, #699); a value with no
            // position stays.
            let shift = |p: f64| {
                scale
                    .forward(p)
                    .and_then(|t| scale.inverse(t + by))
                    .unwrap_or(p)
            };
            return Self {
                min: shift(self.min),
                max: shift(self.max),
                min_positive: self.min_positive.map(shift),
            };
        }
        if matches!(scale, AxisScale::Logarithmic) {
            let factor = 10f64.powf(by);
            return Self {
                min: self.min * factor,
                max: self.max * factor,
                min_positive: self.min_positive.map(|value| value * factor),
            };
        }
        let min = self.min + by;
        Self {
            min,
            max: self.max + by,
            // A positive bound the shifted values keep: the shifted minimum,
            // else the shifted floor.
            min_positive: if min > 0.0 {
                Some(min)
            } else {
                self.min_positive
                    .map(|value| value + by)
                    .filter(|value| *value > 0.0)
            },
        }
    }
}

/// Which axes of one layer a scoped candidate fit moves
/// (`Renderer::fit_config_scoped`, #334). `z` is the z axis of a 3D chart
/// (its `right_y`); on a parallel chart the parallel axes are `y`. An axis
/// not selected keeps the range it was given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FitAxes {
    pub x: bool,
    pub y: bool,
    pub z: bool,
}

impl FitAxes {
    /// Every axis: x, y and z.
    pub const ALL: Self = Self {
        x: true,
        y: true,
        z: true,
    };
}

/// Which series a linked axis of a scoped candidate fit reads
/// (`Renderer::fit_config_scoped`, #334).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LinkedFitData {
    /// A linked axis fits every series drawn against its link group, as
    /// `Renderer::fit_config` fits it ([`Config::series_fit_roles`]).
    #[default]
    Group,
    /// Only the series drawn in the target's panel (the parent chart or one
    /// subplot cell, that cell's overlays included) are read; the link
    /// group still shares the resulting range.
    Target,
}

/// One axis of a layer, as a scoped fit names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FitAxis {
    X,
    Y,
    /// The z axis of a 3D chart: its cell's `right_y`.
    Z,
}

/// An axis a scoped fit holds: `axis` of layer `layer`
/// (`FitScope::keep`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FitAxisRef {
    pub layer: LayerRef,
    pub axis: FitAxis,
}

/// What a scoped candidate fit moves (`Renderer::fit_config_scoped`,
/// #334): the selected `axes` of `layer`, reading the series `linked`
/// chooses, except the axes `keep` holds. A kept axis holds every axis
/// linked to it, since a link group has one range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FitScope<'a> {
    pub layer: LayerRef,
    pub axes: FitAxes,
    pub linked: LinkedFitData,
    pub keep: &'a [FitAxisRef],
}

impl FitAxisRef {
    /// Axis `axis` of layer `layer`.
    pub fn new(layer: LayerRef, axis: FitAxis) -> Self {
        Self { layer, axis }
    }
}

impl<'a> FitScope<'a> {
    /// Every axis of `layer` ([`FitAxes::ALL`]), each linked axis reading
    /// its whole link group ([`LinkedFitData::Group`]), none kept (#498).
    pub fn new(layer: LayerRef) -> Self {
        Self {
            layer,
            axes: FitAxes::ALL,
            linked: LinkedFitData::Group,
            keep: &[],
        }
    }

    /// This scope fitting only `axes`.
    pub fn with_axes(self, axes: FitAxes) -> Self {
        Self { axes, ..self }
    }

    /// This scope reading `linked` for a linked axis.
    pub fn with_linked(self, linked: LinkedFitData) -> Self {
        Self { linked, ..self }
    }

    /// This scope holding the axes `keep` names.
    pub fn with_keep(self, keep: &'a [FitAxisRef]) -> Self {
        Self { keep, ..self }
    }
}

/// Validate the invariants required before a `Config` becomes renderer-owned.
///
/// Raster helpers remain defensive against invalid ad-hoc values, but the
/// renderer registry never publishes a zero target, a non-finite/reversed
/// range, or a non-positive logarithmic range.
pub(crate) fn validate_renderer_config(config: &Config) -> Result<()> {
    // Every rule lives in the model (#160); the renderer only maps the
    // failure to its error type.
    config.validate_chart().map_err(|error| match error.field {
        "chart_area" => FiggyError::InvalidChartArea {
            width: config.chart_area.0.width,
            height: config.chart_area.0.height,
        },
        field => FiggyError::InvalidConfig {
            field,
            kind: error.kind,
        },
    })
}

fn fitted_axis_range(
    axis: &AxisOptions,
    ext: &FitExtent,
    padding_ratio: f64,
) -> Option<(f64, f64)> {
    // A genomic axis (#645) fits to its drawn segments, whatever positions
    // the rows hold: a display choice made from the segment table.
    if let Some(genomic) = &axis.genomic {
        let (min, max) = genomic.full_range();
        return (min.is_finite() && max.is_finite() && max > min).then_some((min, max));
    }
    let spanned = ext.spanned();
    let ext = &spanned;
    if !ext.is_fittable() {
        return None;
    }
    let range = match &axis.scale {
        AxisScale::Logarithmic => {
            let safe = if ext.min > 0.0 {
                ext.min
            } else {
                ext.min_positive?
            };
            log_padded(safe, ext.max, padding_ratio)
        }
        AxisScale::Probability(_) => {
            let (min, max) = probability_fit_ends(ext)?;
            probability_padded(&axis.scale, min, max, padding_ratio)
        }
        AxisScale::Linear => Chart::padded(ext.min, ext.max, padding_ratio),
        AxisScale::WebMercator => mercator_padded(ext.min, ext.max, padding_ratio),
        // #551: a variant this renderer does not know; covered by
        // `AxisScale::ALL`. Not fitted.
        _ => return None,
    };
    (range.0.is_finite() && range.1.is_finite() && range.1 > range.0).then_some(range)
}

/// Fit one axis that has no partner, such as an overlay's y axis, to
/// `ext` with the auto-fit rules ([`fitted_axis_range`], [`apply_axis_range`]).
/// Used by the monotonic chart's fits (#620).
#[cfg(feature = "monotonic")]
pub(crate) fn apply_axis_fit(
    axis: &mut crate::config::AxisOptions,
    ext: &FitExtent,
    padding_ratio: f64,
) {
    if let Some((min, max)) = fitted_axis_range(axis, ext, padding_ratio) {
        let scale = axis.scale.clone();
        apply_axis_range(axis, min, max, &scale);
    }
}

/// Apply GPU-reduced x/y fit bounds directly to an owned `Config`.
///
/// This is allocation-free and infallible after extent validation, allowing
/// the renderer to preflight every checked revision before atomically
/// publishing the two axes.
pub(crate) fn apply_auto_fit_all(
    config: &mut Config,
    x_extent: &FitExtent,
    y_extent: &FitExtent,
    padding_ratio: f64,
) {
    // A ternary chart's axes span the whole triangle, not a data extent; a
    // parallel chart's are the categorical positions and the normalized band
    // (`Chart::auto_fit_parallel_axes` fits its axes).
    if config.ternary().is_some() || config.parallel().is_some() {
        return;
    }
    let mirror = partner_mirrors(config);
    if let Some((min, max)) = fitted_axis_range(&config.bottom_x, x_extent, padding_ratio) {
        apply_pair_range(
            [&mut config.bottom_x, &mut config.top_x],
            mirror,
            min,
            max,
            apply_axis_range,
        );
    }
    if let Some((min, max)) = fitted_axis_range(&config.left_y, y_extent, padding_ratio) {
        apply_pair_range(
            [&mut config.left_y, &mut config.right_y],
            mirror,
            min,
            max,
            apply_axis_range,
        );
    }
}

/// Write `min..max` to both axes of a pair, the main axis (`bottom_x` or
/// `left_y`) and its partner (`top_x` or `right_y`), and derive their tick
/// and label settings.
///
/// On a chart whose partner axis frames the main one ([`partner_mirrors`]),
/// the partner first takes the main axis's `scale`, so both edges show the
/// same ticks: a logarithmic `left_y` gives `right_y` decades too. A second
/// independent value axis on the right is an overlay layer
/// ([`Config::overlays`]), whose `y_axis` keeps its own scale. Each axis
/// then takes the tick settings of its own scale, so where the partner is a
/// separate axis (the z axis of a 3D chart, the c axis of a ternary one) it
/// keeps its scale and gets the ticks of it. A categorical axis keeps its
/// scale and range under a fit ([`apply_axis_range`]); a view moves its
/// window ([`apply_view_range`]). `apply` is the one of the two. A
/// categorical partner of a numeric main axis is a separate axis whose
/// range is not in the main axis's units, so it keeps its window under a
/// view too.
fn apply_pair_range(
    pair: [&mut AxisOptions; 2],
    mirror: bool,
    min: f64,
    max: f64,
    apply: ApplyRange,
) {
    let [main, partner] = pair;
    if mirror && main.categories.is_none() && partner.categories.is_none() {
        partner.scale = main.scale.clone();
    }
    let partner_follows = main.categories.is_some() || partner.categories.is_none();
    let main_scale = main.scale.clone();
    apply(main, min, max, &main_scale);
    if partner_follows {
        let scale = partner.scale.clone();
        apply(partner, min, max, &scale);
    }
}

/// Whether `config`'s `top_x` and `right_y` frame `bottom_x` and `left_y`
/// (every chart but a 3D and a ternary one, where `right_y` is the z or the
/// c axis), so the range helpers give them the main axis's scale
/// ([`apply_pair_range`]).
fn partner_mirrors(config: &Config) -> bool {
    config.view_3d().is_none() && config.ternary().is_none()
}

/// The value-axis extent of the category bars `layer` of `config` draws,
/// from the pool's statistics, with its bar direction.
///
/// The bars grow from zero, so zero is always in it. Grouped bars span the
/// union of their value columns' ranges. Percent stacks span `0..=100`: the
/// shader draws a category's shares from 0 to 100, and a percent group with
/// a negative value is refused when it is drawn. Stacked bars span
/// `[Σ min(0, min_i), Σ max(0, max_i)]` over the group's value columns,
/// `min_i` and `max_i` being each column's own statistics
/// (`ColumnSlot::min` and `ColumnSlot::max`): positive values stack up
/// from zero and negative ones down, so no category's stack reaches past
/// the sum of the series' extremes. That is an upper bound, exact when
/// every series has its extremes in one category and wider when they sit in
/// different categories (A = (100, 1) and B = (1, 100) bound 200 where the
/// stacks reach 101). This function has no device, so it reads no value
/// back; the renderer's fits measure the actual stacks on the GPU instead
/// (#466): `Renderer::fit_ranges`, `Renderer::fit_config` and its scoped
/// and Y-only forms on native, and `crate::ChartRef::begin_auto_fit_all` on every
/// target. A layer without category bars gives the empty extent.
///
pub fn category_bar_value_extent(
    pool: &(impl AsRef<ColumnPool> + ?Sized),
    config: &Config,
    layer: LayerRef,
    series: &[SeriesConfig],
) -> Result<(FitExtent, crate::data_config::CategoryBarDirection)> {
    let pool = pool.as_ref();
    category_bar_value_extent_measured(pool, config, layer, series, None)
}

/// Measures the stacks of the stacked category-bar group of a layer for a
/// fit (#466): given the config being fitted, the layer and the fitted
/// series, `[min, max]`, the smallest negative and the largest positive sum
/// over the group's categories (`Renderer`'s GPU reduction), or `None` to
/// fit the statistics bound of [`category_bar_value_extent`].
pub(crate) type StackMeasure<'a> =
    dyn Fn(&Config, LayerRef, &[SeriesConfig]) -> Result<Option<[f64; 2]>> + 'a;

/// The [`StackMeasure`] of a fit without a device: no stack is measured.
pub(crate) fn unmeasured_stacks(
    _: &Config,
    _: LayerRef,
    _: &[SeriesConfig],
) -> Result<Option<[f64; 2]>> {
    Ok(None)
}

/// Measures the error-bar ends of one series for a fit (#1039): given the
/// config being fitted and a series that draws error bars, `(x, y)`, the
/// extents its error bars reach along each axis (its values joined; the
/// `Renderer`'s GPU reduction, as the whole-chart fit measures them), or
/// `None` to fit their statistics bound ([`error_ends_bound`]).
pub(crate) type ErrorMeasure<'a> =
    dyn Fn(&Config, &SeriesConfig) -> Result<Option<(FitExtent, FitExtent)>> + 'a;

/// The [`ErrorMeasure`] of a fit without a device, or one that cannot wait
/// for a readback (a browser): no error end is measured, and the fit takes
/// their statistics bound.
pub(crate) fn unmeasured_errors(
    _: &Config,
    _: &SeriesConfig,
) -> Result<Option<(FitExtent, FitExtent)>> {
    Ok(None)
}

/// The value column, the lower and upper error columns and the direction of
/// a category or range bar series with error bars (#902): a fit reaches its
/// error ends along its value axis. `None` for any other series.
pub(crate) fn bar_error_fit_columns<'a>(
    config: &Config,
    item: &'a SeriesConfig,
) -> Option<(
    &'a str,
    &'a str,
    &'a str,
    crate::data_config::CategoryBarDirection,
)> {
    if !cfg!(feature = "bar") {
        return None;
    }
    let direction = config
        .bar_groups_of(config.layer_of_series(&item.series_id))
        .direction;
    let (value, errors) = match (
        item.render_type.category_bars(),
        item.render_type.range_bars(),
    ) {
        (Some(bars), _) => (
            item.category_bar_columns(direction).1,
            bars.errors.as_ref()?,
        ),
        (None, Some(bars)) => (item.y_column.as_str(), bars.errors.as_ref()?),
        (None, None) => return None,
    };
    let (lower, upper) = errors.columns();
    Some((value, lower, upper, direction))
}

/// The lower and upper error columns of an XY series' error bars along x
/// and along y, or `None` when it draws none (#1039).
#[allow(clippy::type_complexity)]
pub(crate) fn xy_error_fit_columns(
    item: &SeriesConfig,
) -> Option<(Option<(&str, &str)>, Option<(&str, &str)>)> {
    if !cfg!(feature = "errorbar") {
        return None;
    }
    let DataRenderType::Xy(xy) = &item.render_type else {
        return None;
    };
    let errors = xy.errors.as_ref()?;
    fn pair(error: Option<&crate::data_config::ErrorRef>) -> Option<(&str, &str)> {
        match error {
            Some(crate::data_config::ErrorRef::Symmetric { column }) => {
                Some((column.as_str(), column.as_str()))
            }
            Some(crate::data_config::ErrorRef::Asymmetric { lower, upper }) => {
                Some((lower.as_str(), upper.as_str()))
            }
            // #551: a variant this renderer does not know draws no error bar.
            _ => None,
        }
    }
    let (x, y) = (pair(errors.x.as_ref()), pair(errors.y.as_ref()));
    (x.is_some() || y.is_some()).then_some((x, y))
}

/// The statistics bound of a series' error-bar ends (#1039), from its
/// columns' cached statistics, nothing read back: along each error axis,
/// the value column's span widened by the largest absolute lower error
/// below and the largest absolute upper error above. The smallest positive
/// value stays the value column's. `(EMPTY, EMPTY)` for a series that
/// draws no error bars.
pub(crate) fn error_ends_bound(
    pool: &ColumnPool,
    config: &Config,
    item: &SeriesConfig,
) -> Result<(FitExtent, FitExtent)> {
    let reach = |id: &str| -> Result<f64> {
        let extent = Chart::slot_extent(pool, id)?;
        Ok(if extent.min <= extent.max {
            extent.min.abs().max(extent.max.abs())
        } else {
            0.0
        })
    };
    let widened = |value: &str, (lower, upper): (&str, &str)| -> Result<FitExtent> {
        let value = Chart::slot_extent(pool, value)?;
        let (below, above) = (reach(lower)?, reach(upper)?);
        if !(value.min <= value.max) {
            return Ok(FitExtent::EMPTY);
        }
        Ok(FitExtent {
            min: value.min - below,
            max: value.max + above,
            min_positive: value.min_positive,
        })
    };
    if let Some((value, lower, upper, direction)) = bar_error_fit_columns(config, item) {
        let own = widened(value, (lower, upper))?;
        return Ok(match direction {
            crate::data_config::CategoryBarDirection::Horizontal => (own, FitExtent::EMPTY),
            _ => (FitExtent::EMPTY, own),
        });
    }
    let Some((x, y)) = xy_error_fit_columns(item) else {
        return Ok((FitExtent::EMPTY, FitExtent::EMPTY));
    };
    let along = |column: &str, errors: Option<(&str, &str)>| match errors {
        Some(errors) => widened(column, errors),
        None => Ok(FitExtent::EMPTY),
    };
    Ok((along(&item.x_column, x)?, along(&item.y_column, y)?))
}

/// The error-bar ends of `item` for a fit (#1039): what `errors` measures,
/// or the statistics bound when it measures nothing. `(EMPTY, EMPTY)` for a
/// series that draws no error bars, which `errors` is not asked about.
fn fit_error_ends(
    pool: &ColumnPool,
    config: &Config,
    item: &SeriesConfig,
    errors: &ErrorMeasure<'_>,
) -> Result<(FitExtent, FitExtent)> {
    if bar_error_fit_columns(config, item).is_none() && xy_error_fit_columns(item).is_none() {
        return Ok((FitExtent::EMPTY, FitExtent::EMPTY));
    }
    match errors(config, item)? {
        Some(measured) => Ok(measured),
        None => error_ends_bound(pool, config, item),
    }
}

/// [`category_bar_value_extent`], with the actual stacks of a stacked
/// group when `measured` holds them (#466): the stacked value axis then
/// spans `[min, max]`, the smallest negative and the largest positive
/// per-category sum (positive values stacked up from zero and negative ones
/// down, missing cells skipped), so A = (100, 1) and B = (1, 100) fit
/// `0..=101`, before padding as before. The log-axis floor stays the
/// columns' smallest positive value, which no positive bar end is below.
/// Grouped bars and percent stacks ignore `measured`.
pub(crate) fn category_bar_value_extent_measured(
    pool: &ColumnPool,
    config: &Config,
    layer: LayerRef,
    series: &[SeriesConfig],
    measured: Option<[f64; 2]>,
) -> Result<(FitExtent, crate::data_config::CategoryBarDirection)> {
    use crate::data_config::CategoryBarMode;
    let groups = config.bar_groups_of(layer);
    let members = || {
        series.iter().filter(move |s| {
            s.render_type.category_bars().is_some() && config.layer_of_series(&s.series_id) == layer
        })
    };
    // The bars start from the baseline (#826), 0 without one: the range
    // takes it in.
    let base = groups.effective_baseline();
    let zero = FitExtent {
        min: base,
        max: base,
        min_positive: (base > 0.0).then_some(base),
    };
    let mut extent = FitExtent::EMPTY;
    if members().next().is_none() {
        return Ok((extent, groups.direction));
    }
    extent.union(&zero);
    match groups.mode {
        CategoryBarMode::Grouped | CategoryBarMode::Superimposed => {
            for item in members() {
                extent.union(&Chart::slot_extent(
                    pool,
                    item.category_bar_columns(groups.direction).1,
                )?);
            }
        }
        CategoryBarMode::Stacked => {
            // Each column adds its positive extreme up from zero and its
            // negative extreme down; its smallest positive value bounds the
            // lowest positive bar end from below, the log-axis floor.
            // With measured stacks, those are the ends instead.
            let mut stack = zero;
            for item in members() {
                let column =
                    Chart::slot_extent(pool, item.category_bar_columns(groups.direction).1)?;
                if measured.is_none() && column.min.is_finite() {
                    stack.min += column.min.min(0.0);
                }
                if measured.is_none() && column.max.is_finite() {
                    stack.max += column.max.max(0.0);
                }
                stack.min_positive = match (stack.min_positive, column.min_positive) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
            if let Some([min, max]) = measured {
                // The measured stacks run from 0: they start at the base.
                stack.min = base + min.min(0.0);
                stack.max = base + max.max(0.0);
            }
            extent.union(&stack);
        }
        CategoryBarMode::PercentStacked => extent.union(&FitExtent {
            min: 0.0,
            max: 100.0,
            min_positive: Some(100.0),
        }),
        // #551: a variant this renderer does not know; covered by
        // `CategoryBarMode::ALL`. Its bars add nothing to the
        // extent.
        _ => {}
    }
    Ok((extent, groups.direction))
}

/// The extents a range bar series `item` of `config` draws over, from the
/// pool's scalar statistics, with its direction: its value axis spans the
/// finite range of its start and end columns and, with whiskers, of its
/// low and high ones, zero not forced (a bar floats, and a price axis may
/// be logarithmic); its position axis, when it is numeric (the series has
/// a `slot_width`), spans its positions grown by half a slot on each side,
/// and is empty on a categorical axis, which no fit moves. Nothing per bar
/// is read back.
pub fn range_bar_extents(
    pool: &(impl AsRef<ColumnPool> + ?Sized),
    config: &Config,
    item: &SeriesConfig,
) -> Result<(
    FitExtent,
    FitExtent,
    crate::data_config::CategoryBarDirection,
)> {
    let pool = pool.as_ref();
    let groups = config.bar_groups_of(config.layer_of_series(&item.series_id));
    let mut value = FitExtent::EMPTY;
    let mut position = FitExtent::EMPTY;
    let Some(bars) = item.render_type.range_bars() else {
        return Ok((value, position, groups.direction));
    };
    value.union(&Chart::slot_extent(pool, &item.y_column)?);
    value.union(&Chart::slot_extent(pool, &bars.start)?);
    if let Some(w) = &bars.whiskers {
        value.union(&Chart::slot_extent(pool, &w.low)?);
        value.union(&Chart::slot_extent(pool, &w.high)?);
    }
    position.union(&slot_position_extent(
        pool,
        &item.x_column,
        bars.slot_width,
        bars.slot_decades,
    )?);
    Ok((value, position, groups.direction))
}

/// The extent a range bar or box series' slots span along a numeric
/// position axis (#900), from the positions column's scalar statistics:
/// its positions grown by half a `width` on each side on a linear axis,
/// or scaled by `10^(±decades/2)` on a logarithmic one (from its smallest
/// positive position). Empty on a categorical axis (neither set), which
/// no fit moves.
pub(crate) fn slot_position_extent(
    pool: &ColumnPool,
    positions: &str,
    width: Option<f64>,
    decades: Option<f64>,
) -> Result<FitExtent> {
    if width.is_none() && decades.is_none() {
        return Ok(FitExtent::EMPTY);
    }
    let stats = Chart::slot_extent(pool, positions)?;
    let (min, max) = match (width, decades) {
        (_, Some(decades)) => {
            let Some(low) = stats.min_positive else {
                return Ok(FitExtent::EMPTY);
            };
            let ratio = 10f64.powf(decades * 0.5);
            (low / ratio, stats.max * ratio)
        }
        (Some(width), None) => (stats.min - width * 0.5, stats.max + width * 0.5),
        (None, None) => return Ok(FitExtent::EMPTY),
    };
    if !(min.is_finite() && max.is_finite()) {
        return Ok(FitExtent::EMPTY);
    }
    Ok(FitExtent {
        min,
        max,
        min_positive: if min > 0.0 {
            Some(min)
        } else {
            (max > 0.0).then_some(max)
        },
    })
}

/// The x and y extents of a ribbon series (#649), from the pool's scalar
/// statistics: the along axis spans every end's bounds, the lane axis its
/// fixed lanes and lane columns. An arc's rise off its lane is a pixel
/// amount of the drawn curve, which no column statistic holds. A series
/// that is not a ribbon gives empty extents.
#[cfg(feature = "ribbon")]
pub(crate) fn ribbon_extents(
    pool: &(impl AsRef<ColumnPool> + ?Sized),
    config: &Config,
    item: &SeriesConfig,
) -> Result<(FitExtent, FitExtent)> {
    let pool = pool.as_ref();
    let mut along = FitExtent::EMPTY;
    let mut lane = FitExtent::EMPTY;
    let Some(ribbon) = item.render_type.ribbon() else {
        return Ok((along, lane));
    };
    // A flow (#678, #677): the node series spans the layout, from its
    // column's node totals; its links stay inside it.
    if let Some(flow) = &ribbon.flow {
        let Some((nodes, layout)) = ribbon.flow_node_part() else {
            return Ok((along, lane));
        };
        let Some(resident) = pool.flow(&flow.column) else {
            return Ok((along, lane));
        };
        let turn = crate::data_render::ribbon::polar_turn(config);
        let places =
            crate::data_render::ribbon::FlowPlaces::new(resident.stats(), nodes, layout, turn);
        let ((x0, x1), (y0, y1)) = places.extents();
        let extent = |min: f64, max: f64| FitExtent {
            min,
            max,
            min_positive: if min > 0.0 {
                Some(min)
            } else {
                (max > 0.0).then_some(max)
            },
        };
        return Ok((extent(x0, x1), extent(y0, y1)));
    }
    for end in ribbon.ends() {
        along.union(&Chart::slot_extent(pool, &end.start)?);
        if let Some(id) = &end.end {
            along.union(&Chart::slot_extent(pool, id)?);
        }
        match &end.lane {
            model::ribbon::RibbonLane::Fixed(value) if value.is_finite() => {
                lane.union(&FitExtent {
                    min: *value,
                    max: *value,
                    min_positive: (*value > 0.0).then_some(*value),
                })
            }
            model::ribbon::RibbonLane::Column(id) => lane.union(&Chart::slot_extent(pool, id)?),
            // A non-finite fixed lane, or a lane kind this renderer does
            // not know (refused by `validate`), adds nothing.
            _ => {}
        }
    }
    Ok(match ribbon.along {
        model::ribbon::RibbonAxis::Y => (lane, along),
        _ => (along, lane),
    })
}

/// The extents a tile matrix series `item` of `config` covers (#648), from
/// the pool's scalar statistics: on a numeric axis its cells, index `p`
/// spanning `p - 0.5..p + 0.5`, from the index column's range (in the dense
/// layout from its column and row counts); a categorical axis, which no
/// fit moves, gives the empty extent. Nothing per entry is read back.
#[cfg(feature = "tile_matrix")]
pub(crate) fn tile_matrix_extents(
    pool: &(impl AsRef<ColumnPool> + ?Sized),
    config: &Config,
    item: &SeriesConfig,
) -> Result<(FitExtent, FitExtent)> {
    let pool = pool.as_ref();
    let Some(tiles) = item.render_type.tile_matrix() else {
        return Ok((FitExtent::EMPTY, FitExtent::EMPTY));
    };
    let overlay = match config.layer_of_series(&item.series_id) {
        LayerRef::Overlay(index) | LayerRef::SubplotOverlay(_, index) => Some(index),
        _ => None,
    };
    let (x_axis, y_axis) = config.series_chart(&item.series_id).scaling_axes(overlay);
    let cells = |min: f64, max: f64| {
        if !(min.is_finite() && max.is_finite() && min <= max) {
            return FitExtent::EMPTY;
        }
        let (min, max) = (min - 0.5, max + 0.5);
        FitExtent {
            min,
            max,
            min_positive: if min > 0.0 {
                Some(min)
            } else {
                (max > 0.0).then_some(max)
            },
        }
    };
    let (x, y) = match tiles.dense_columns {
        Some(columns) => {
            let len = match tiles.extra_columns().next() {
                Some(id) => {
                    pool.slot(id)
                        .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })?
                        .len_values
                }
                None => 0,
            };
            let columns = u64::from(columns.max(1));
            let rows = (len as u64).div_ceil(columns);
            if len == 0 {
                (FitExtent::EMPTY, FitExtent::EMPTY)
            } else {
                (
                    cells(0.0, (columns - 1) as f64),
                    cells(0.0, (rows - 1) as f64),
                )
            }
        }
        None => {
            let x = Chart::slot_extent(pool, &item.x_column)?;
            let y = Chart::slot_extent(pool, &item.y_column)?;
            (cells(x.min, x.max), cells(y.min, y.max))
        }
    };
    Ok((
        if x_axis.categories.is_some() {
            FitExtent::EMPTY
        } else {
            x
        },
        if y_axis.categories.is_some() {
            FitExtent::EMPTY
        } else {
            y
        },
    ))
}

/// The value-axis extent of the box plots `layer` of `config` draws, from
/// the pool's scalar statistics, with their direction.
///
/// Each box plot series spans the finite range of its record's value fields
/// (every field but `sample_count`: the summary, the mean and the
/// confidence interval, as the former box plot fitted every supplied value)
/// and of its outlier column, hidden means and outliers included, so a style
/// toggle never moves the axis. The statistics are the ones the pool
/// measured when the record and the outliers were written; nothing per box
/// is read back. A layer without box plots gives the empty extent.
pub fn box_plot_value_extent(
    pool: &(impl AsRef<ColumnPool> + ?Sized),
    config: &Config,
    layer: LayerRef,
    series: &[SeriesConfig],
) -> Result<(FitExtent, crate::data_config::CategoryBarDirection)> {
    let pool = pool.as_ref();
    let groups = config.bar_groups_of(layer);
    let mut extent = FitExtent::EMPTY;
    let mut include = |min: f64, max: f64| {
        if min.is_finite() && max.is_finite() && min <= max {
            let min_positive = if min > 0.0 {
                Some(min)
            } else if max > 0.0 {
                Some(max)
            } else {
                None
            };
            extent.union(&FitExtent {
                min,
                max,
                min_positive,
            });
        }
    };
    for item in series.iter().filter(|s| {
        s.render_type.box_plot().is_some() && config.layer_of_series(&s.series_id) == layer
    }) {
        let (_, record_id) = item.box_plot_columns();
        // A violin without boxes names no record.
        if !record_id.is_empty() {
            let record = pool
                .record(record_id)
                .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: crate::RuleKind::BoxPlotRecordNotResident {
                        id: record_id.to_string(),
                    },
                })?;
            let stats = record.stats();
            for (k, (name, _)) in crate::data_render::BOX_PLOT_RECORD.iter().enumerate() {
                if *name != "sample_count" && stats.present[k] && stats.finite[k] > 0 {
                    include(stats.min[k], stats.max[k]);
                }
            }
        }
        let boxes = item
            .render_type
            .box_plot()
            .ok_or(FiggyError::internal("filtered to box plot series"))?;
        // The outliers and the violin curves: ragged columns of values.
        for id in boxes.ragged_columns() {
            let ragged = pool
                .ragged(id)
                .ok_or_else(|| FiggyError::InvalidSeriesConfig {
                    series_id: item.series_id.clone(),
                    kind: crate::RuleKind::BoxPlotRaggedNotResident { id: id.to_string() },
                })?;
            let stats = ragged.stats();
            if stats.finite > 0 {
                include(stats.min, stats.max);
            }
        }
        // The raw points' values.
        if let Some(points) = &boxes.points
            && let Some(slot) = pool.slot(&points.values)
        {
            include(slot.min, slot.max);
        }
    }
    Ok((extent, groups.direction))
}

/// The leaf-axis and depth-axis extents a tree series fits (#646): its
/// leaf slots `0..leaves` and its depths, the distance column's range (0
/// included, the root's side) or the edge counts `0..=max_depth` of a
/// cladogram. Display parameters from the columns' statistics (rule 1).
pub(crate) fn tree_fit_extents(
    pool: &(impl AsRef<ColumnPool> + ?Sized),
    series: &SeriesConfig,
    tree: &model::hierarchy::TreeSeries,
) -> Result<(FitExtent, FitExtent)> {
    let pool = pool.as_ref();
    let id = tree.tree_column(series);
    let stats = pool
        .tree_stats(id)
        .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })?;
    let span = |lo: f64, hi: f64| FitExtent {
        min: lo,
        max: hi,
        min_positive: [lo, hi].into_iter().filter(|v| *v > 0.0).reduce(f64::min),
    };
    let leaf = span(0.0, f64::from(stats.leaves.saturating_sub(1)));
    let depth = match (tree.depth, tree.distance_column(series)) {
        (model::hierarchy::TreeDepth::Distance, Some(column)) => {
            let mut depth = Chart::slot_extent(pool, column)?;
            depth.union(&FitExtent::point(0.0));
            depth
        }
        _ => span(0.0, f64::from(stats.max_depth)),
    };
    Ok((leaf, depth))
}

/// The x and y extents a Feynman series fits: the bounding box of its
/// vertices' positions, committed or laid out (#234). A display parameter
/// read from the SSOT. `None` for any other series and for a diagram
/// without vertices.
#[cfg_attr(not(feature = "feynman"), allow(unused_variables))]
pub(crate) fn feynman_fit_extents(item: &SeriesConfig) -> Result<Option<(FitExtent, FitExtent)>> {
    let Some(diagram) = item.render_type.feynman() else {
        return Ok(None);
    };
    let Some(box_) = crate::kind_call!("feynman", Option<[[f64; 2]; 2]>, diagram.extent())
        .map_err(|error| crate::renderer::feynman_error(&item.series_id, error))?
    else {
        return Ok(None);
    };
    let part = |lo: f64, hi: f64| FitExtent {
        min: lo,
        max: hi,
        min_positive: [lo, hi].into_iter().filter(|v| *v > 0.0).reduce(f64::min),
    };
    Ok(Some((
        part(box_[0][0], box_[1][0]),
        part(box_[0][1], box_[1][1]),
    )))
}

/// Whether the Feynman diagram `diagram` draws any label: a vertex's, a
/// propagator's or a momentum arrow's.
fn feynman_has_labels(diagram: &crate::FeynmanSeries) -> bool {
    diagram.vertices.iter().any(|vertex| vertex.label.is_some())
        || diagram
            .propagators
            .iter()
            .any(|line| line.label.is_some() || line.momentum.is_some())
}

/// The placements [`Chart::fit_feynman_labels`] refines its widening over
/// (#517): each places the labels in the widened layout again, where they
/// move by a fraction of the step before (a label's outward direction and
/// its leg clearance follow the diagram's aspect). A resolution bound, not
/// a data count.
const FEYNMAN_LABEL_FIT_STEPS: usize = 8;

/// The gap, logical pixels, the label fit keeps between a Feynman
/// diagram's labels and the plot's edges (#517), so a label's antialiased
/// glyphs are not cut where the plot clips.
const FEYNMAN_LABEL_FIT_MARGIN: f32 = 2.0;

/// A sink that keeps the union of the text blocks emitted into it and
/// nothing else: the bounds of a Feynman diagram's labels for the label
/// fit (#517). One rectangle; nothing is stored per part (rules 2 and 3).
#[derive(Default)]
struct TextBounds(Option<crate::layout::RectF>);

impl crate::sink::Sink for TextBounds {
    fn text(&mut self, _slot: crate::sink::Slot, text: &crate::sink::PlacedText<'_>) {
        let rect = text.rect();
        if !(rect.x.is_finite()
            && rect.y.is_finite()
            && rect.width.is_finite()
            && rect.height.is_finite())
        {
            return;
        }
        self.0 = Some(match self.0 {
            None => rect,
            Some(union) => {
                let x0 = union.x.min(rect.x);
                let y0 = union.y.min(rect.y);
                let x1 = (union.x + union.width).max(rect.x + rect.width);
                let y1 = (union.y + union.height).max(rect.y + rect.height);
                crate::layout::RectF {
                    x: x0,
                    y: y0,
                    width: x1 - x0,
                    height: y1 - y0,
                }
            }
        });
    }

    fn stroke(
        &mut self,
        _slot: crate::sink::Slot,
        _a: [f32; 2],
        _b: [f32; 2],
        _style: &crate::sink::StrokeStyle<'_>,
    ) {
    }

    fn rect(
        &mut self,
        _slot: crate::sink::Slot,
        _rect: crate::layout::RectF,
        _fill: Option<Color>,
        _border: Option<crate::sink::Border<'_>>,
    ) {
    }

    fn triangle(&mut self, _slot: crate::sink::Slot, _points: [[f32; 2]; 3], _color: Color) {}

    fn path(
        &mut self,
        _slot: crate::sink::Slot,
        _segments: &[crate::sink::PathSegment],
        _style: &crate::sink::StrokeStyle<'_>,
    ) {
    }

    fn polygon(
        &mut self,
        _slot: crate::sink::Slot,
        _points: &[[f32; 2]],
        _fill: Option<Color>,
        _border: Option<&crate::sink::StrokeStyle<'_>>,
    ) {
    }

    fn ramp(
        &mut self,
        _slot: crate::sink::Slot,
        _rect: crate::layout::RectF,
        _bar: &crate::config::ColorBarOptions,
    ) {
    }
}

/// The values along `axis` of `space` that a plot widened by `before`
/// pixels at its low-pixel edge and `after` at its high-pixel edge spans
/// (#517), as an extent; [`FitExtent::EMPTY`] when nothing overshoots or
/// the labels would need more than the plot. `before` and `after` are the
/// overshoots measured in the current layout: widening the range shrinks
/// the diagram by `length / (length + before + after)` while the labels
/// keep their size, so the step is scaled up by that factor and the next
/// placement refines it. `before` and `after` are zero or positive.
fn widened_extent(
    space: &crate::annotation::PixelSpace,
    axis: crate::annotation::AnnotationAxis,
    before: f32,
    after: f32,
) -> FitExtent {
    use crate::annotation::{AnnotationAxis, AnnotationSpace as _};
    if before <= 0.0 && after <= 0.0 {
        return FitExtent::EMPTY;
    }
    let plot = space.plot;
    let (start, length) = match axis {
        AnnotationAxis::X => (plot.x, plot.width),
        AnnotationAxis::Y => (plot.y, plot.height),
    };
    let room = length - before - after;
    if !(room > 0.0 && length > 0.0) {
        return FitExtent::EMPTY;
    }
    let grow = length / room;
    let (Some(a), Some(b)) = (
        space.px_to_value(axis, start - before * grow),
        space.px_to_value(axis, start + length + after * grow),
    ) else {
        return FitExtent::EMPTY;
    };
    let (lo, hi) = (a.min(b), a.max(b));
    if !(lo.is_finite() && hi.is_finite() && hi > lo) {
        return FitExtent::EMPTY;
    }
    FitExtent {
        min: lo,
        max: hi,
        min_positive: [lo, hi].into_iter().filter(|v| *v > 0.0).reduce(f64::min),
    }
}

/// The y extent an energy-level series fits (#203, #500): the energies of
/// the levels it draws (the records of its own or of its `source` among
/// `series`, in its view, in a column on its panel's categorical
/// `bottom_x`). A display parameter read from the SSOT, like
/// [`feynman_fit_extents`]. Ionization limits are lines across the plot,
/// as reference lines are, and do not widen the fit, so an inset over a
/// multiplet fits its components; the categorical x axis is not fitted.
/// `None` for any other series, and for one that draws no level.
pub(crate) fn energy_level_fit_extent(
    config: &Config,
    item: &SeriesConfig,
    series: &[SeriesConfig],
) -> Option<FitExtent> {
    let levels = item.render_type.energy_levels()?;
    let records = crate::renderer::energy_level_records(levels, series)?;
    let panel = match config.layer_of_series(&item.series_id) {
        LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => config
            .subplots
            .get(index)
            .map_or(config, |subplot| &subplot.config),
        _ => config,
    };
    let categories = panel.bottom_x.categories.as_deref().unwrap_or(&[]);
    let mut extent = FitExtent::EMPTY;
    for level in &records.levels {
        if level.energy.is_finite()
            && level.role.drawn_in(levels.show)
            && categories.iter().any(|c| c.id == level.column)
        {
            extent.union(&FitExtent::point(level.energy));
        }
    }
    (extent != FitExtent::EMPTY).then_some(extent)
}

/// A single figgy chart panel: a `Config`, the decoration selection its
/// raster highlights, and dirty-flag tracking.
pub struct Chart {
    config: Config,
    data_dirty: bool,
    raster_dirty: bool,
    /// The element the raster draws selected, by its element id
    /// (`Selectable::element_id`).
    selected: Option<String>,
    /// The snap guides of the decoration drag in progress (#440), drawn
    /// with the selection box only. Selection chrome, not the document: a
    /// scaled or exported chart has none.
    snap_guides: crate::layout::SnapGuides,
    /// Moves on every raster-affecting change: [`Renderer::prepare`] redraws
    /// a view drawn at another stamp (#265). Each value is an issued number
    /// from one process-wide counter ([`issue_raster_stamp`]), so two charts
    /// never share one and a view cannot mistake another chart for its own.
    /// `None` once the counter is exhausted: an edit cannot fail, so
    /// `prepare` reports `FiggyError::CounterExhausted` instead.
    ///
    /// [`Renderer::prepare`]: crate::Renderer::prepare
    raster_stamp: Option<u64>,
}

/// The next chart raster stamp: an issued number from one process-wide
/// counter, incremented with a check and never wrapped, so no stamp is
/// reused. `None` once exhausted. See "Identity and staleness checks" in
/// `ARCHITECTURE.md`.
fn issue_raster_stamp() -> Option<u64> {
    static NEXT_RASTER_STAMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT_RASTER_STAMP
        .try_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |current| current.checked_add(1),
        )
        .ok()
        .map(|previous| previous + 1)
}

impl Chart {
    /// New chart. Both dirty flags start true so the first frame draws.
    ///
    /// A config whose layout the chart keeps fitted
    /// ([`crate::LayoutState::Fitted`], #357: `Chart::sized`, the helpers'
    /// `config_for_series` and default parallel config, a document
    /// converted with its `text_sizes`) is fitted here, once, with the
    /// font its draw style renders ([`crate::layout::auto_layout`]): the
    /// chart is created with the layout it draws. A `Fixed` config is kept
    /// exactly as given, except that docked tracks (#647) are placed
    /// beside their parents as the renderer places a registered chart's
    /// ([`Config::place_docked_tracks`]): a track that would start past
    /// the document's top or left edge shifts every chart area by the
    /// overshoot, which a draw of the unplaced document cannot do. No draw
    /// or export fits the layout.
    pub fn new(mut config: Config) -> Self {
        config.place_docked_tracks();
        let mut chart = Self::stored(config);
        chart.refit_kept_layout();
        chart
    }

    /// A chart holding `config` exactly as given, whatever its
    /// [`crate::LayoutState`] (#357): the opt-out of the layout fit
    /// [`Self::new`] makes for a `Fitted` config, so the chart draws the
    /// SSOT it was handed. The renderer's own charts over a config it
    /// already stores or derives (a registered chart's config, an export's
    /// scaled copy, a streamed snapshot) are made this way. Edits through
    /// the chart's methods still keep a `Fitted` layout fitted.
    pub fn as_given(config: Config) -> Self {
        Self::stored(config)
    }

    /// [`Self::as_given`], the name the renderer's own code uses.
    pub(crate) fn stored(config: Config) -> Self {
        Self {
            config,
            data_dirty: true,
            raster_dirty: true,
            selected: None,
            snap_guides: crate::layout::SnapGuides::NONE,
            raster_stamp: issue_raster_stamp(),
        }
    }

    /// The raster changed: the dirty flag a host reads, and a new stamp for
    /// [`Renderer::prepare`](crate::Renderer::prepare).
    fn mark_raster(&mut self) {
        self.raster_dirty = true;
        self.raster_stamp = issue_raster_stamp();
    }

    /// The document was edited by a chart method: [`Self::mark_raster`],
    /// and a layout the chart keeps fitted is fitted to what it holds now
    /// ([`Self::refit_kept_layout`], #357).
    fn mark_edited(&mut self) {
        self.mark_raster();
        self.refit_kept_layout();
    }

    /// Fit the layout when the chart keeps it fitted
    /// ([`crate::LayoutState::Fitted`], #357): the fit
    /// [`Self::fit_layout`] makes, written into the config. A `Fixed`
    /// layout (a document drawn as saved, a layout the user moved or
    /// placed) is left as it is, so a refit never undoes a drag. The chart
    /// methods that edit the document call it as part of the edit; a host
    /// that edits through [`Self::config_mut`] calls [`Self::fit_layout`]
    /// itself.
    pub(crate) fn refit_kept_layout(&mut self) {
        if !self.config.layout_state.is_fitted() {
            return;
        }
        let measure = CpuTextMeasure::for_style(&self.config.draw_style);
        let fitted = crate::layout::auto_layout(&self.config, &measure);
        if fitted != self.config {
            self.config = fitted;
            self.data_dirty = true;
            self.mark_raster();
        }
    }

    /// The stamp of the chart's current raster content; `None` when the
    /// stamp counter is exhausted.
    pub(crate) fn raster_stamp(&self) -> Option<u64> {
        self.raster_stamp
    }

    /// The element the raster draws selected, by its element id.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// Select the element `element_id` names (`Selectable::element_id`:
    /// `"axis_bottom"`, `"legend"`, `"overlay_0:legend"`, ...), or none.
    /// The next [`Renderer::prepare`](crate::Renderer::prepare) draws its
    /// selection box, as [`Renderer::refresh_axis`](crate::Renderer::refresh_axis) with [`AxisRefresh::with_selected`](crate::AxisRefresh::with_selected)
    /// does. An id no element of the active layer has draws nothing.
    pub fn select(&mut self, element_id: Option<&str>) {
        if self.selected.as_deref() != element_id {
            self.selected = element_id.map(str::to_owned);
            // Guides belong to the drag of the element they were shown for.
            self.snap_guides = crate::layout::SnapGuides::NONE;
            self.mark_raster();
        }
    }

    /// The snap guides drawn with the selection box (#440).
    pub fn snap_guides(&self) -> crate::layout::SnapGuides {
        self.snap_guides
    }

    /// Show `guides`, the snap guides of the decoration drag in progress
    /// (a host's [`crate::layout::DragSnap::guides`]), with the selection
    /// box; [`crate::layout::SnapGuides::NONE`] removes them, as a host does
    /// on release. They are drawn in the chart's own frame and only with a
    /// selection, never by an export ([`Self::scaled`] has none).
    pub fn set_snap_guides(&mut self, guides: crate::layout::SnapGuides) {
        if self.snap_guides != guides {
            self.snap_guides = guides;
            self.mark_raster();
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// New chart with every pixel-based dimension multiplied by `scale`.
    /// Used for high-DPI export.
    pub fn scaled(&self, scale: f32) -> Self {
        Self::stored(self.config.scaled(scale))
    }

    /// General mutable access. Sets both dirty flags because the caller may
    /// touch anything. Prefer `with_axis_range_change` / `with_decoration_change`
    /// when the kind of change is known.
    /// Only the caller's assignments change the config: this accessor does
    /// not fit ranges, choose ticks or fit the title band.
    ///
    /// The layout is not fitted again here (#357): a host that edits what
    /// a [`crate::LayoutState::Fitted`] layout holds calls
    /// [`Self::fit_layout`] after its assignments, and assigns
    /// `layout_state = LayoutState::Fixed` to keep margins it sets itself.
    pub fn config_mut(&mut self) -> &mut Config {
        self.data_dirty = true;
        self.mark_raster();
        &mut self.config
    }

    /// Mutate where only axis range / scale changes. Raster is invalidated
    /// because tick labels need to be repositioned within the same chart_area.
    /// Change only `min` / `max` here to preserve tick spacing, minor count
    /// and label formatting. Unlike [`Self::set_x_range`] / [`Self::set_y_range`],
    /// this accessor performs no coupled config adjustments. Change both axes
    /// of a pair explicitly when they should share the new range. A layout
    /// the chart keeps fitted ([`crate::LayoutState::Fitted`]) is fitted to
    /// the new tick labels as part of the edit (#357).
    pub fn with_axis_range_change<F: FnOnce(&mut Config)>(&mut self, f: F) {
        f(&mut self.config);
        self.data_dirty = true;
        self.mark_edited();
    }

    /// Decoration-only change (titles, colors, margins, …): raster only.
    /// Only the fields written by the closure change, and the layout of a
    /// chart that keeps it fitted ([`crate::LayoutState::Fitted`], #357),
    /// which is fitted to the edit. In particular, assigning title segments
    /// here keeps a `Fixed` chart's `top_margin`; [`Self::with_title`] also
    /// fits that band. Assign `layout_state = LayoutState::Fixed` in the
    /// closure to keep margins set there. The caller still refreshes the
    /// view before preparing.
    pub fn with_decoration_change<F: FnOnce(&mut Config)>(&mut self, f: F) {
        f(&mut self.config);
        self.mark_edited();
    }

    // Dirty-flag interface.

    pub fn data_dirty(&self) -> bool {
        self.data_dirty
    }
    pub fn raster_dirty(&self) -> bool {
        self.raster_dirty
    }

    /// Clear `data_dirty` and return its previous value.
    pub fn consume_data_dirty(&mut self) -> bool {
        let was = self.data_dirty;
        self.data_dirty = false;
        was
    }
    pub fn consume_raster_dirty(&mut self) -> bool {
        let was = self.raster_dirty;
        self.raster_dirty = false;
        was
    }

    // Text builders (raster only). Each takes its text as a label, the way
    // matplotlib does: `$…$`, `\(…\)` and `$$…$$` spans are TeX, `\$` is a
    // dollar sign, and text whose TeX does not parse is shown as written
    // ([`crate::text::rich_segments_from_label`]).

    /// Set the chart title text as a label (plain text with `$…$` spans as
    /// TeX). For styled segments
    /// (bold, italic, …) edit `config_mut().chart_title.text` directly; a host
    /// that wants the same band fit then calls
    /// [`crate::layout::fit_chart_title_margin`] with
    /// [`CpuTextMeasure::for_style`].
    ///
    /// As a helper it also derives the coupled title band: when the new text
    /// is taller than `top_margin` (a multi-line title, `'\n'`), the band
    /// grows so the first line is not clipped at the top of the chart. A
    /// title that fits leaves the band unchanged.
    pub fn with_title(mut self, text: &str) -> Self {
        fill_label_segments(&mut self.config.chart_title.text, text);
        self.fit_chart_title_margin();
        self.mark_edited();
        self
    }

    /// Grow `chart_title.top_margin` when the title, measured with the font
    /// this chart's draw style renders, is taller than its band
    /// ([`crate::layout::fit_chart_title_margin`]). Returns whether the band
    /// changed, which marks the raster dirty.
    fn fit_chart_title_margin(&mut self) -> bool {
        let measure = CpuTextMeasure::for_style(&self.config.draw_style);
        let changed = crate::layout::fit_chart_title_margin(&mut self.config, &measure);
        if changed {
            self.mark_raster();
        }
        changed
    }

    /// Set the bottom X axis title text, a label with `$…$` spans as TeX.
    pub fn with_x_title(mut self, text: &str) -> Self {
        fill_label_segments(&mut self.config.bottom_x.title_option.text, text);
        self.mark_edited();
        self
    }

    /// Set the left Y axis title text, a label with `$…$` spans as TeX.
    pub fn with_y_title(mut self, text: &str) -> Self {
        fill_label_segments(&mut self.config.left_y.title_option.text, text);
        self.mark_edited();
        self
    }

    /// Append a legend entry to the legend's one-document content. The first
    /// call also makes the legend visible. The mark is built from `kind` as
    /// inline text segments carrying the series color as a per-segment
    /// override (`line_width` biases nothing today — the symbol glyph
    /// carries the look); entries are separated by explicit `'\n'` segments.
    /// For custom layouts (one-line legends, mid-text symbols) edit
    /// `config_mut().legend.content.segments` directly. `label` is a label
    /// with `$…$` spans as TeX.
    pub fn with_legend_entry(
        mut self,
        label: &str,
        color: Color,
        line_width: f32,
        kind: LegendEntryKind,
    ) -> Self {
        let _ = line_width;
        let symbol = crate::config::symbol_segments(&kind, color);
        crate::config::append_legend_entry_rich(
            &mut self.config.legend.content,
            symbol,
            rich_segments_from_label(label),
        );
        self.config.legend.visible = true;
        self.mark_edited();
        self
    }

    // Axis-range helpers.

    /// Set both X ranges (top + bottom) and derive their tick/label settings.
    ///
    /// This is a convenience helper for automatic setup. To keep the current
    /// ticks and formatting, write only `min` / `max` through
    /// [`Self::with_axis_range_change`] instead.
    ///
    /// `top_x` first takes `bottom_x`'s `scale` (on a 3D or ternary chart it
    /// keeps its own), then each axis branches on its scale:
    /// - **Linear**: `major_spacing` is
    ///   [`crate::tick::axis_major_spacing`] of the range: 0.2, 0.5 or 1 ×
    ///   10^k of the span, for 5 to 10 major intervals (span 72 → 10,
    ///   8 → 1, 0.7 → 0.1, 10 → 2). `minor_count = 4`, `format = Decimal`
    ///   (an existing timestamp format is retained), `sig_digits = 3`.
    /// - **Logarithmic**: `major_spacing` is the same function's decade step
    ///   (1 up to 6 decades, 2 up to 12, then `ceil(decades / 6)`),
    ///   `minor_count = 8` (2..9 within each decade), `format = Power` (10ⁿ
    ///   superscript), `sig_digits = 1`.
    ///
    /// An axis with a [`crate::config::AxisOptions::unit`] (#273) gets the
    /// spacing of its shown range, the units `major_spacing` is read in.
    pub fn set_x_range(&mut self, min: f64, max: f64) {
        self.x_range(min, max, apply_view_range);
    }

    /// The X pair's range through `apply`: [`apply_view_range`] for a view,
    /// which moves a categorical axis' window (#205), [`apply_axis_range`]
    /// for a fit, which leaves a categorical axis as it is.
    fn x_range(&mut self, min: f64, max: f64, apply: ApplyRange) {
        self.with_axis_range_change(|c| {
            let mirror = partner_mirrors(c);
            apply_pair_range([&mut c.bottom_x, &mut c.top_x], mirror, min, max, apply);
        });
    }

    /// Set both Y ranges (left + right) and derive their tick/label settings,
    /// the Y counterpart of [`Self::set_x_range`]. To preserve ticks and
    /// formatting, write only `min` / `max` through
    /// [`Self::with_axis_range_change`] instead.
    pub fn set_y_range(&mut self, min: f64, max: f64) {
        self.y_range(min, max, apply_view_range);
    }

    /// The Y pair's range through `apply` (see [`Self::x_range`]).
    fn y_range(&mut self, min: f64, max: f64, apply: ApplyRange) {
        self.with_axis_range_change(|c| {
            let mirror = partner_mirrors(c);
            apply_pair_range([&mut c.left_y, &mut c.right_y], mirror, min, max, apply);
        });
    }

    /// Set overlay layer `layer`'s Y range and derive its tick/label settings,
    /// the overlay counterpart of [`Self::set_y_range`]. Log/linear branching
    /// uses that axis' own scale. With the overlay's `link_y` on it follows
    /// the chart's Y axes, so this sets them ([`Self::set_y_range`]). A
    /// `layer` past the overlay list is a no-op.
    pub fn set_overlay_y_range(&mut self, layer: usize, min: f64, max: f64) {
        self.overlay_y_range(layer, min, max, apply_view_range);
    }

    /// Overlay layer `layer`'s Y range through `apply` (see
    /// [`Self::x_range`]).
    fn overlay_y_range(&mut self, layer: usize, min: f64, max: f64, apply: ApplyRange) {
        let Some(overlay) = self.config.overlays.get(layer) else {
            return;
        };
        if overlay.link_y {
            return self.y_range(min, max, apply);
        }
        let scale = overlay.y_axis.scale.clone();
        self.with_axis_range_change(|c| {
            if let Some(overlay) = c.overlays.get_mut(layer) {
                apply(&mut overlay.y_axis, min, max, &scale);
            }
        });
    }

    /// Set overlay layer `layer`'s own X range (`OverlayLayer::x_axis`) and
    /// derive its tick/label settings, the overlay counterpart of
    /// [`Self::set_x_range`]. With the overlay's `link_x` on it follows the
    /// chart's X axes, so this sets them ([`Self::set_x_range`]). A `layer`
    /// past the overlay list is a no-op.
    pub fn set_overlay_x_range(&mut self, layer: usize, min: f64, max: f64) {
        self.overlay_x_range(layer, min, max, apply_view_range);
    }

    /// Overlay layer `layer`'s X range through `apply` (see
    /// [`Self::x_range`]).
    fn overlay_x_range(&mut self, layer: usize, min: f64, max: f64, apply: ApplyRange) {
        let Some(overlay) = self.config.overlays.get(layer) else {
            return;
        };
        if overlay.link_x {
            return self.x_range(min, max, apply);
        }
        let scale = overlay.x_axis.scale.clone();
        self.with_axis_range_change(|c| {
            if let Some(overlay) = c.overlays.get_mut(layer) {
                apply(&mut overlay.x_axis, min, max, &scale);
            }
        });
    }

    /// Fit overlay layer `layer`'s Y axis to a prepared [`FitExtent`] — see
    /// [`Self::auto_fit_y_extent`]: its own, or with `link_y` on the chart's
    /// Y axes it follows. A `layer` past the overlay list is a no-op.
    pub fn auto_fit_overlay_y_extent(&mut self, layer: usize, ext: &FitExtent, padding_ratio: f64) {
        let Some((min, max)) = self.config.overlays.get(layer).and_then(|overlay| {
            let axis = overlay.own_y().unwrap_or(&self.config.left_y);
            fitted_axis_range(axis, ext, padding_ratio)
        }) else {
            return;
        };
        self.overlay_y_range(layer, min, max, apply_axis_range);
    }

    /// Fit overlay layer `layer`'s X axis to a prepared [`FitExtent`], the
    /// X counterpart of [`Self::auto_fit_overlay_y_extent`]: its own, or
    /// with `link_x` on the chart's X axes it follows. A `layer` past the
    /// overlay list is a no-op.
    pub fn auto_fit_overlay_x_extent(&mut self, layer: usize, ext: &FitExtent, padding_ratio: f64) {
        let Some((min, max)) = self.config.overlays.get(layer).and_then(|overlay| {
            let axis = overlay.own_x().unwrap_or(&self.config.bottom_x);
            fitted_axis_range(axis, ext, padding_ratio)
        }) else {
            return;
        };
        self.overlay_x_range(layer, min, max, apply_axis_range);
    }

    /// Auto-fit overlay layer `layer`'s X axis to the union range of the
    /// given columns' cached statistics — the X counterpart of
    /// [`Self::auto_fit_overlay_y_union`].
    pub fn auto_fit_overlay_x_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        layer: usize,
        x_ids: &[&str],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let mut ext = FitExtent::EMPTY;
        for id in x_ids {
            ext.union(&Self::slot_extent(pool, id)?);
        }
        self.auto_fit_overlay_x_extent(layer, &ext, padding_ratio);
        Ok(())
    }

    /// Auto-fit overlay layer `layer`'s Y axis to the union range of the
    /// given columns' cached statistics — the overlay counterpart of
    /// [`Self::auto_fit_y_union`].
    pub fn auto_fit_overlay_y_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        layer: usize,
        y_ids: &[&str],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let mut ext = FitExtent::EMPTY;
        for id in y_ids {
            ext.union(&Self::slot_extent(pool, id)?);
        }
        self.auto_fit_overlay_y_extent(layer, &ext, padding_ratio);
        Ok(())
    }

    /// Set subplot `index`'s X range (top + bottom) and derive its tick and
    /// label settings, the subplot counterpart of [`Self::set_x_range`]. A
    /// linked `bottom_x` writes the root of its link group, so every linked
    /// chart moves with it. An `index` past the subplot list is a no-op.
    pub fn set_subplot_x_range(&mut self, index: usize, min: f64, max: f64) {
        self.set_subplot_range(index, true, min, max, apply_view_range);
    }

    /// Set subplot `index`'s Y range (left + right); see
    /// [`Self::set_subplot_x_range`].
    pub fn set_subplot_y_range(&mut self, index: usize, min: f64, max: f64) {
        self.set_subplot_range(index, false, min, max, apply_view_range);
    }

    fn set_subplot_range(&mut self, index: usize, x: bool, min: f64, max: f64, apply: ApplyRange) {
        if index >= self.config.subplots.len() {
            return;
        }
        let root = self.config.subplot_link_root(index, x);
        self.with_axis_range_change(|config| {
            let pair = |chart: &mut Config| {
                let mirror = partner_mirrors(chart);
                let axes = if x {
                    [&mut chart.bottom_x, &mut chart.top_x]
                } else {
                    [&mut chart.left_y, &mut chart.right_y]
                };
                apply_pair_range(axes, mirror, min, max, apply);
            };
            match root {
                crate::CellRef::Parent => pair(config),
                crate::CellRef::Subplot(root) => pair(&mut config.subplots[root].config),
                // #551: a variant this renderer does not know; covered by
                // `CellRef::ALL`. No root range moves.
                _ => {}
            }
            if root != crate::CellRef::Subplot(index) {
                pair(&mut config.subplots[index].config);
            }
            config.sync_subplot_links(None);
        });
    }

    /// Fit subplot `index`'s X axis to a prepared [`FitExtent`] — see
    /// [`Self::auto_fit_x_extent`]. An `index` past the list is a no-op.
    pub fn auto_fit_subplot_x_extent(&mut self, index: usize, ext: &FitExtent, padding_ratio: f64) {
        let Some((min, max)) = self
            .config
            .subplot_config(index)
            .filter(|chart| chart.ternary().is_none() && chart.parallel().is_none())
            .and_then(|chart| fitted_axis_range(&chart.bottom_x, ext, padding_ratio))
        else {
            return;
        };
        self.set_subplot_range(index, true, min, max, apply_axis_range);
    }

    /// Fit subplot `index`'s Y axis to a prepared [`FitExtent`] — see
    /// [`Self::auto_fit_y_extent`].
    pub fn auto_fit_subplot_y_extent(&mut self, index: usize, ext: &FitExtent, padding_ratio: f64) {
        let Some((min, max)) = self
            .config
            .subplot_config(index)
            .filter(|chart| chart.ternary().is_none() && chart.parallel().is_none())
            .and_then(|chart| fitted_axis_range(&chart.left_y, ext, padding_ratio))
        else {
            return;
        };
        self.set_subplot_range(index, false, min, max, apply_axis_range);
    }

    /// Auto-fit subplot `index`'s X axis to the union range of the given
    /// columns' cached statistics — the subplot counterpart of
    /// [`Self::auto_fit_x_union`].
    pub fn auto_fit_subplot_x_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        index: usize,
        x_ids: &[&str],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let mut ext = FitExtent::EMPTY;
        for id in x_ids {
            ext.union(&Self::slot_extent(pool, id)?);
        }
        self.auto_fit_subplot_x_extent(index, &ext, padding_ratio);
        Ok(())
    }

    /// Auto-fit subplot `index`'s Y axis to the union range of the given
    /// columns' cached statistics.
    pub fn auto_fit_subplot_y_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        index: usize,
        y_ids: &[&str],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let mut ext = FitExtent::EMPTY;
        for id in y_ids {
            ext.union(&Self::slot_extent(pool, id)?);
        }
        self.auto_fit_subplot_y_extent(index, &ext, padding_ratio);
        Ok(())
    }

    /// Pad `[min, max]` by `padding_ratio · (max - min)` on each side
    /// (e.g. `0.05` adds 5% on each side).
    fn padded(min: f64, max: f64, padding_ratio: f64) -> (f64, f64) {
        if !(min.is_finite() && max.is_finite()) || max <= min {
            return (min, max);
        }
        let span = max - min;
        let pad = span * padding_ratio.max(0.0);
        (min - pad, max + pad)
    }

    /// One column's contribution to a fit: min/max plus the cached
    /// `min_positive` scalar (the log-axis safe floor when the raw min is
    /// ≤ 0 — log10 of it would be undefined and would wreck decade ticks).
    /// All scalars were computed at upload; no data rescan. This is the
    /// single-column metadata path used by `auto_fit_x` / `auto_fit_y`.
    /// The web `auto_fit_all` path instead reduces each series' exact
    /// drawable x/y domain directly from the GPU column pool.
    pub fn slot_extent(pool: &(impl AsRef<ColumnPool> + ?Sized), id: &str) -> Result<FitExtent> {
        let pool = pool.as_ref();
        let slot = pool
            .slot(id)
            .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })?;
        Ok(FitExtent {
            min: slot.min,
            max: slot.max,
            min_positive: slot.min_positive,
        })
    }

    /// The extent of ragged column `id`'s values (#650), from its values
    /// member column's statistics, as [`Self::slot_extent`] reads a
    /// column's.
    pub(crate) fn ragged_extent(
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        id: &str,
    ) -> Result<FitExtent> {
        let pool = pool.as_ref();
        let ragged = pool
            .ragged(id)
            .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })?;
        Self::slot_extent(pool, &ragged.slot().values)
    }

    /// The value extent of fish column `id` (#674): from 0 to the height of
    /// the band its roots share, the largest total of the roots over the
    /// times (`FishStats::extent`).
    pub(crate) fn fish_extent(
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        id: &str,
    ) -> Result<FitExtent> {
        let stats = pool
            .as_ref()
            .fish_stats(id)
            .ok_or_else(|| FiggyError::UnknownColumn { id: id.to_string() })?;
        Ok(FitExtent {
            min: 0.0,
            max: stats.extent,
            min_positive: (stats.extent > 0.0).then_some(stats.extent),
        })
    }

    /// Fit the X axis to a prepared [`FitExtent`] — the shared tail of every
    /// auto-fit path. Hosts with an already-prepared extent, including the
    /// web exact-series reducer, call this directly. An extent with no span
    /// (one value, or equal values) is widened around its value first: a
    /// tenth of its magnitude on each side, 0.5 around zero, then padded.
    /// No-op on an empty or non-finite extent and on a log axis with no
    /// positive bound to anchor to.
    /// A successful fit calls [`Self::set_x_range`], so it also chooses ticks
    /// and label formatting for both X axes. For range-only edits, write the
    /// chosen bounds through [`Self::with_axis_range_change`] instead.
    /// A ternary chart is left as it is: its axes span the triangle.
    pub fn auto_fit_x_extent(&mut self, ext: &FitExtent, padding_ratio: f64) {
        if self.config.ternary().is_some() || self.config.parallel().is_some() {
            return;
        }
        let Some((min, max)) = fitted_axis_range(&self.config.bottom_x, ext, padding_ratio) else {
            return;
        };
        self.x_range(min, max, apply_axis_range);
    }

    /// Fit the Y axis to a prepared [`FitExtent`] — see
    /// [`Self::auto_fit_x_extent`].
    pub fn auto_fit_y_extent(&mut self, ext: &FitExtent, padding_ratio: f64) {
        if self.config.ternary().is_some() || self.config.parallel().is_some() {
            return;
        }
        let Some((min, max)) = fitted_axis_range(&self.config.left_y, ext, padding_ratio) else {
            return;
        };
        self.y_range(min, max, apply_axis_range);
    }

    /// Fit the chart's z axis to a prepared extent. The colourbar owns the
    /// z scale, so a chart without one is left unchanged.
    /// A successful fit also chooses colourbar ticks and label formatting.
    /// To preserve them, directly edit only `colorbar.axis.min` / `max`.
    pub fn auto_fit_colorbar_extent(&mut self, ext: &FitExtent, padding_ratio: f64) {
        let Some(axis) = self.config.colorbar.as_ref().map(|bar| &bar.axis) else {
            return;
        };
        let Some((min, max)) = fitted_axis_range(axis, ext, padding_ratio) else {
            return;
        };
        let scale = axis.scale.clone();
        self.with_axis_range_change(|config| {
            if let Some(bar) = config.colorbar.as_mut() {
                apply_colorbar_range(&mut bar.axis, min, max, &scale);
            }
        });
    }

    /// Auto-fit the colourbar to the union of matrix value columns.
    pub fn auto_fit_colorbar_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        z_ids: &[&str],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let mut ext = FitExtent::EMPTY;
        for id in z_ids {
            ext.union(&Self::slot_extent(pool, id)?);
        }
        self.auto_fit_colorbar_extent(&ext, padding_ratio);
        Ok(())
    }

    /// Auto-fit the X axis range from the pool's column metadata for `x_id`.
    /// Uses multiplicative (positive-preserving) padding for log scale.
    pub fn auto_fit_x(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        x_id: &str,
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let ext = Self::slot_extent(pool, x_id)?;
        self.auto_fit_x_extent(&ext, padding_ratio);
        Ok(())
    }

    /// Auto-fit the Y axis range from the pool's column metadata for `y_id`.
    /// Uses multiplicative padding for log scale.
    pub fn auto_fit_y(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        y_id: &str,
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let ext = Self::slot_extent(pool, y_id)?;
        self.auto_fit_y_extent(&ext, padding_ratio);
        Ok(())
    }

    /// Auto-fit the X axis to the union range of multiple columns — used when
    /// several series share the same X axis.
    pub fn auto_fit_x_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        x_ids: &[&str],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let mut ext = FitExtent::EMPTY;
        for id in x_ids {
            ext.union(&Self::slot_extent(pool, id)?);
        }
        self.auto_fit_x_extent(&ext, padding_ratio);
        Ok(())
    }

    /// Auto-fit the Y axis to the union range of multiple columns — used when
    /// several series share the same Y axis.
    pub fn auto_fit_y_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        y_ids: &[&str],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        let mut ext = FitExtent::EMPTY;
        for id in y_ids {
            ext.union(&Self::slot_extent(pool, id)?);
        }
        self.auto_fit_y_extent(&ext, padding_ratio);
        Ok(())
    }

    /// Fit `layer`'s axes to prepared extents with proportional padding.
    ///
    /// `Base` (and `Annotations`, which draws on the base axes) and
    /// `Subplot(i)` fit that chart's X and Y axes. An overlay layer fits its
    /// own Y axis, or with `link_y` on the chart's Y axes it follows, and its
    /// own X axis while `link_x` is off; with `link_x` on it ignores `x`. A
    /// linked axis moves its whole link group, and subplots linked to a fitted parent axis follow it. Choose
    /// the series whose extents to union with [`Config::series_fit_roles`];
    /// [`Self::auto_fit_layer_union`] does both from cached column
    /// statistics.
    ///
    /// A ternary chart's axes span the whole triangle, not a data extent
    /// (`Config.ternary`): every fit leaves them as they are.
    pub fn auto_fit_layer_extent(
        &mut self,
        layer: LayerRef,
        x: &FitExtent,
        y: &FitExtent,
        padding_ratio: f64,
    ) {
        match layer {
            LayerRef::Base | LayerRef::Annotations => self.with_axis_range_change(|c| {
                apply_auto_fit_all(c, x, y, padding_ratio);
                c.sync_subplot_links(None);
            }),
            LayerRef::Overlay(index) => {
                let Some(overlay) = self.config.overlays.get(index) else {
                    return;
                };
                let (own_x, linked_y) = (!overlay.link_x, overlay.link_y);
                if own_x {
                    self.auto_fit_overlay_x_extent(index, x, padding_ratio);
                }
                self.auto_fit_overlay_y_extent(index, y, padding_ratio);
                // A followed Y axis is the parent's: subplots linked to it
                // follow, as on a base fit.
                if linked_y {
                    self.with_axis_range_change(|c| c.sync_subplot_links(None));
                }
            }
            LayerRef::Subplot(index) => {
                self.auto_fit_subplot_x_extent(index, x, padding_ratio);
                self.auto_fit_subplot_y_extent(index, y, padding_ratio);
            }
            LayerRef::SubplotOverlay(index, overlay) => {
                let Some(layer) = self
                    .config
                    .subplots
                    .get(index)
                    .and_then(|subplot| subplot.config.overlays.get(overlay))
                else {
                    return;
                };
                let (own_x, linked_y) = (!layer.link_x, layer.link_y);
                // A linked Y is the subplot's, fitted with its link group.
                if linked_y {
                    self.auto_fit_subplot_y_extent(index, y, padding_ratio);
                }
                let Some(subplot) = self.config.subplots.get(index) else {
                    return;
                };
                let mut inner = Chart::stored(subplot.config.clone());
                if own_x {
                    inner.auto_fit_overlay_x_extent(overlay, x, padding_ratio);
                }
                if !linked_y {
                    inner.auto_fit_overlay_y_extent(overlay, y, padding_ratio);
                }
                let Some(fitted) = inner.config.overlays.get(overlay) else {
                    return;
                };
                let (x_axis, y_axis) = (fitted.x_axis.clone(), fitted.y_axis.clone());
                self.with_axis_range_change(|c| {
                    let target = &mut c.subplots[index].config.overlays[overlay];
                    target.x_axis = x_axis;
                    target.y_axis = y_axis;
                });
            }
            // #551: a variant this renderer does not know; covered by
            // `LayerRef::ALL`. Nothing is fitted.
            _ => {}
        }
    }

    /// Fit `layer`'s axes to the cached column statistics of every series
    /// that takes part ([`Config::series_fit_roles`]): a linked axis fits the
    /// series of its whole link group, not only those of the chart `layer`
    /// names. Each series contributes its X and Y columns; a histogram's
    /// baseline joins its count axis. Error bars reach their statistics
    /// bound (#1039): the values' span widened by the largest lower error
    /// below and the largest upper error above (`Renderer::fit_ranges`
    /// measures the actual ends on native). Cell half-widths and arrow tips
    /// are not in the column statistics: for those, measure the series
    /// with `Renderer::begin_series_fit_extent` and fit with
    /// [`Self::auto_fit_layer_extent`].
    ///
    /// A line offset member (`Config::line_offsets`) contributes its extents
    /// as it is drawn, moved by its shift ([`Self::line_offset_fit_extents`]).
    /// A ternary chart is left as it is ([`Self::auto_fit_layer_extent`]).
    pub fn auto_fit_layer_union(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        layer: LayerRef,
        series: &[SeriesConfig],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        self.fit_layer_union_where(
            pool,
            layer,
            series,
            |_| true,
            FitAxes::ALL,
            padding_ratio,
            &unmeasured_stacks,
            &unmeasured_errors,
        )
    }

    /// [`Self::auto_fit_layer_union`] over the series `include` accepts,
    /// moving only the selected `axes`: an axis not selected is fitted
    /// with [`FitExtent::EMPTY`] (which leaves it as it is) and the z axis
    /// is fitted only with `axes.z`. On a parallel chart the parallel axes
    /// are `axes.y`. A series `include` refuses reads nothing. The scoped
    /// candidate fit (`Renderer::fit_config_scoped`, #334) and the whole
    /// layer fit (`include` accepting every series, every axis) share it.
    /// `stacks` measures a stacked category-bar group's actual stacks
    /// (#466); [`unmeasured_stacks`] fits their statistics bound. `errors`
    /// measures a series' error-bar ends (#1039); [`unmeasured_errors`] fits
    /// their statistics bound.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fit_layer_union_where(
        &mut self,
        pool: &ColumnPool,
        layer: LayerRef,
        series: &[SeriesConfig],
        include: impl Fn(&SeriesConfig) -> bool,
        axes: FitAxes,
        padding_ratio: f64,
        stacks: &StackMeasure<'_>,
        errors: &ErrorMeasure<'_>,
    ) -> Result<()> {
        // A parallel chart fits each of its axes to its columns (#141); the
        // categorical positions and the normalized band stay.
        if self.config.parallel().is_some()
            && matches!(layer, LayerRef::Base | LayerRef::Annotations)
        {
            if !axes.y {
                return Ok(());
            }
            return self.fit_parallel_axes_where(pool, series, &include, padding_ratio);
        }
        let mut x = FitExtent::EMPTY;
        let mut y = FitExtent::EMPTY;
        for cfg in series {
            if !include(cfg) {
                continue;
            }
            let (fit_x, fit_y) = self.config.series_fit_roles(layer, &cfg.series_id);
            let (fit_x, fit_y) = (fit_x && axes.x, fit_y && axes.y);
            // A DataLess series reads no column (#203, #234). A Feynman
            // diagram fits its vertices' positions; an energy-level series
            // fits its value axis to its drawn energies (#500).
            if cfg.is_dataless() {
                if let Some((own_x, own_y)) = feynman_fit_extents(cfg)? {
                    if fit_x {
                        x.union(&own_x);
                    }
                    if fit_y {
                        y.union(&own_y);
                    }
                }
                if fit_y && let Some(own_y) = energy_level_fit_extent(&self.config, cfg, series) {
                    y.union(&own_y);
                }
                continue;
            }
            // Range links read no column (#357, #405): their routes join
            // their bars, whose extents fit the axes. A route leaves those
            // extents only by fixed pixel amounts (its head, lead, tip gap
            // and stroke), which no column statistic holds.
            if cfg.render_type.range_links().is_some() {
                continue;
            }
            // Edges join their nodes (#669): their columns are node rows,
            // not coordinates, and the node series fits the axes.
            if cfg.render_type.edges().is_some() {
                continue;
            }
            // A category bar series fits its value axis to its group's bars;
            // its category positions sit on a categorical axis no fit moves.
            // The group's extent is one for all its members, read at the
            // first one, so a measured stack is dispatched once per group.
            if cfg!(feature = "bar") && cfg.render_type.category_bars().is_some() {
                // Each member's error bars reach past its bars (#1039).
                if fit_x || fit_y {
                    let (ends_x, ends_y) = fit_error_ends(pool, &self.config, cfg, errors)?;
                    if fit_x {
                        x.union(&ends_x);
                    }
                    if fit_y {
                        y.union(&ends_y);
                    }
                }
                let own = self.config.layer_of_series(&cfg.series_id);
                let leader = series.iter().find(|item| {
                    include(item)
                        && item.render_type.category_bars().is_some()
                        && self.config.layer_of_series(&item.series_id) == own
                });
                if !leader.is_some_and(|item| std::ptr::eq(item, cfg)) {
                    continue;
                }
                let measured = if self.config.bar_groups_of(own).mode
                    == crate::data_config::CategoryBarMode::Stacked
                    && (fit_x || fit_y)
                {
                    stacks(&self.config, own, series)?
                } else {
                    None
                };
                let (extent, direction) =
                    category_bar_value_extent_measured(pool, &self.config, own, series, measured)?;
                match direction {
                    crate::data_config::CategoryBarDirection::Vertical if fit_y => y.union(&extent),
                    crate::data_config::CategoryBarDirection::Horizontal if fit_x => {
                        x.union(&extent)
                    }
                    _ => {}
                }
                continue;
            }
            // A range bar series fits its value axis to its ends and
            // whiskers, and a numeric position axis to its slots.
            if cfg!(feature = "bar") && cfg.render_type.range_bars().is_some() {
                let (value, position, direction) = range_bar_extents(pool, &self.config, cfg)?;
                let (along_x, along_y) = match direction {
                    crate::data_config::CategoryBarDirection::Vertical => (position, value),
                    crate::data_config::CategoryBarDirection::Horizontal => (value, position),
                };
                // Its error bars reach past its ends (#1039).
                let (ends_x, ends_y) = if fit_x || fit_y {
                    fit_error_ends(pool, &self.config, cfg, errors)?
                } else {
                    (FitExtent::EMPTY, FitExtent::EMPTY)
                };
                if fit_x {
                    x.union(&along_x);
                    x.union(&ends_x);
                }
                if fit_y {
                    y.union(&along_y);
                    y.union(&ends_y);
                }
                continue;
            }
            // A ribbon fits its along axis to its ends' bounds and its lane
            // axis to its lanes (#649).
            #[cfg(feature = "ribbon")]
            if cfg.render_type.ribbon().is_some() {
                let (own_x, own_y) = ribbon_extents(pool, &self.config, cfg)?;
                if fit_x {
                    x.union(&own_x);
                }
                if fit_y {
                    y.union(&own_y);
                }
                continue;
            }
            // A tree fits its leaf axis to its leaf slots and its depth axis
            // to its depths (#646): the tree column's and the distance
            // column's statistics, read without a rescan.
            if let Some(tree) = cfg.render_type.tree() {
                let (leaf, depth) = tree_fit_extents(pool, cfg, tree)?;
                let (along_x, along_y) = match tree.depth_axis {
                    model::hierarchy::TreeAxis::Y => (leaf, depth),
                    _ => (depth, leaf),
                };
                if fit_x {
                    x.union(&along_x);
                }
                if fit_y {
                    y.union(&along_y);
                }
                continue;
            }
            // A tile matrix fits a numeric axis to its cells (#648).
            #[cfg(feature = "tile_matrix")]
            if cfg.render_type.tile_matrix().is_some() {
                let (own_x, own_y) = tile_matrix_extents(pool, &self.config, cfg)?;
                if fit_x {
                    x.union(&own_x);
                }
                if fit_y {
                    y.union(&own_y);
                }
                continue;
            }
            // A box plot series fits its value axis to its records' and
            // outliers' statistics, and a numeric position axis to its
            // slots (#900); a categorical one no fit moves.
            if let Some(boxes) = cfg.render_type.box_plot().filter(|_| cfg!(feature = "bar")) {
                let own = self.config.layer_of_series(&cfg.series_id);
                let (extent, direction) =
                    box_plot_value_extent(pool, &self.config, own, std::slice::from_ref(cfg))?;
                let position = slot_position_extent(
                    pool,
                    cfg.box_plot_columns().0,
                    boxes.slot_width,
                    boxes.slot_decades,
                )?;
                let (along_x, along_y) = match direction {
                    crate::data_config::CategoryBarDirection::Vertical => (position, extent),
                    crate::data_config::CategoryBarDirection::Horizontal => (extent, position),
                };
                if fit_x {
                    x.union(&along_x);
                }
                if fit_y {
                    y.union(&along_y);
                }
                continue;
            }
            // A fish series (#674) spans its time column and, from 0, its
            // fish column's shared band.
            if cfg.render_type.fish().is_some() {
                if fit_x {
                    x.union(&Self::slot_extent(pool, &cfg.x_column)?);
                }
                if fit_y {
                    y.union(&Self::fish_extent(pool, &cfg.y_column)?);
                }
                continue;
            }
            // A polygon series' x is a ragged column (#650): its values are
            // every vertex's x.
            if cfg.render_type.polygons().is_some() {
                if fit_x {
                    x.union(&Self::ragged_extent(pool, &cfg.x_column)?);
                }
                if fit_y {
                    y.union(&Self::slot_extent(pool, &cfg.y_column)?);
                }
                continue;
            }
            // A diagonal field (#663) fits the diamonds it draws, from both
            // coordinate columns.
            if crate::data_render::field_is_diagonal(&cfg.render_type) && (fit_x || fit_y) {
                let (own_x, own_y) = diagonal_fit_extents(
                    Self::slot_extent(pool, &cfg.x_column)?,
                    Self::slot_extent(pool, &cfg.y_column)?,
                );
                if fit_x {
                    x.union(&own_x);
                }
                if fit_y {
                    y.union(&own_y);
                }
                continue;
            }
            if fit_x || fit_y {
                let extent = |fit: bool, column: &str| {
                    if fit {
                        Self::slot_extent(pool, column)
                    } else {
                        Ok(FitExtent::EMPTY)
                    }
                };
                let (mut own_x, mut own_y) =
                    (extent(fit_x, &cfg.x_column)?, extent(fit_y, &cfg.y_column)?);
                // XY error bars reach past the points (#1039).
                let (ends_x, ends_y) = fit_error_ends(pool, &self.config, cfg, errors)?;
                if fit_x {
                    own_x.union(&ends_x);
                }
                if fit_y {
                    own_y.union(&ends_y);
                }
                // A stem's baseline joins its value axis (#206), before a
                // line offset member's shift.
                if let DataRenderType::Xy(crate::data_config::XySeries {
                    stem: Some(stem), ..
                }) = &cfg.render_type
                {
                    let baseline = FitExtent::point(stem.baseline);
                    match stem.direction {
                        crate::data_config::CategoryBarDirection::Vertical if fit_y => {
                            own_y.union(&baseline)
                        }
                        crate::data_config::CategoryBarDirection::Horizontal if fit_x => {
                            own_x.union(&baseline)
                        }
                        _ => {}
                    }
                }
                let (member_x, member_y) =
                    Self::line_offset_fit_extents(&self.config, &cfg.series_id, own_x, own_y);
                if fit_x {
                    x.union(&member_x);
                }
                if fit_y {
                    y.union(&member_y);
                }
            }
            if let DataRenderType::Histogram(HistogramSeries { bar, .. }) = &cfg.render_type
                && cfg!(feature = "bar")
            {
                let baseline = FitExtent {
                    min: bar.baseline,
                    max: bar.baseline,
                    min_positive: (bar.baseline > 0.0).then_some(bar.baseline),
                };
                match bar.orientation {
                    BarOrientation::Vertical if fit_y => y.union(&baseline),
                    BarOrientation::Horizontal if fit_x => x.union(&baseline),
                    _ => {}
                }
            }
        }
        if axes.x || axes.y {
            self.auto_fit_layer_extent(layer, &x, &y, padding_ratio);
            self.fit_feynman_labels(layer, series, &include, axes)?;
        }
        if axes.z {
            self.fit_view_3d_z_where(pool, layer, series, &include, padding_ratio)?;
        }
        Ok(())
    }

    /// Widen `layer`'s fitted axes until every label of its Feynman
    /// diagrams lies inside the plot, a margin from its edges (#517). A diagram fits its vertices'
    /// positions ([`feynman_fit_extents`]); its labels are sized in pixels
    /// and placed when the diagram is, so after that fit each diagram the
    /// layer fits (the series `include` accepts, on the axes `axes` selects
    /// and [`Config::series_fit_roles`] gives it) is placed in its fitted
    /// panel by the path its raster, pick and vector export draw with
    /// (`emit_feynman`: the same placement, label measure and #411 leg
    /// clearance), and the axis it moves is widened by how far its labels
    /// reach past the plot inset by [`FEYNMAN_LABEL_FIT_MARGIN`], converted
    /// to values through the panel's pixel space. A few placements refine
    /// it ([`FEYNMAN_LABEL_FIT_STEPS`]).
    /// Labels that already fit, and labels wider than the plot, leave the
    /// axes as the vertex fit left them. A display parameter chosen from
    /// the SSOT (rule 1); the fitted ranges are the SSOT every export
    /// reads, so PNG, SVG and PDF show the same fit.
    pub(crate) fn fit_feynman_labels(
        &mut self,
        layer: LayerRef,
        series: &[SeriesConfig],
        include: &dyn Fn(&SeriesConfig) -> bool,
        axes: FitAxes,
    ) -> Result<()> {
        let layer = match layer {
            LayerRef::Annotations => LayerRef::Base,
            layer => layer,
        };
        let roles = |config: &Config, cfg: &SeriesConfig| {
            let (x, y) = config.series_fit_roles(layer, &cfg.series_id);
            (x && axes.x, y && axes.y)
        };
        let labelled = |config: &Config, cfg: &SeriesConfig| {
            include(cfg) && cfg.render_type.feynman().is_some_and(feynman_has_labels) && {
                let (x, y) = roles(config, cfg);
                x || y
            }
        };
        if !series.iter().any(|cfg| labelled(&self.config, cfg)) {
            return Ok(());
        }
        for _ in 0..FEYNMAN_LABEL_FIT_STEPS {
            // A document without a data area at its size draws no diagram.
            let Ok(expansion) = self.config.expand() else {
                return Ok(());
            };
            let mut x = FitExtent::EMPTY;
            let mut y = FitExtent::EMPTY;
            for cfg in series.iter().filter(|cfg| labelled(&self.config, cfg)) {
                let Some(diagram) = cfg.render_type.feynman() else {
                    continue;
                };
                // Each diagram is placed in the panel it draws in: on a
                // linked axis that may be another layer's, whose range is
                // the fitted one in the same values.
                let Some(panel) = expansion.panel(self.config.layer_of_series(&cfg.series_id))
                else {
                    continue;
                };
                let panel = &panel.config;
                if panel.ternary().is_some() || panel.view_3d().is_some() {
                    continue;
                }
                let mut bounds = TextBounds::default();
                crate::renderer::emit_feynman(panel, cfg, diagram, 1.0, &mut bounds)?;
                let Some(labels) = bounds.0 else {
                    continue;
                };
                let space = crate::annotation::pixel_space_for_config(panel);
                let plot = space.plot;
                // How far the labels reach past the plot inset by the
                // margin, at each edge.
                let over = |reach: f32| (reach + FEYNMAN_LABEL_FIT_MARGIN).max(0.0);
                let (fit_x, fit_y) = roles(&self.config, cfg);
                if fit_x {
                    x.union(&widened_extent(
                        &space,
                        crate::annotation::AnnotationAxis::X,
                        over(plot.x - labels.x),
                        over(labels.x + labels.width - plot.x - plot.width),
                    ));
                }
                if fit_y {
                    y.union(&widened_extent(
                        &space,
                        crate::annotation::AnnotationAxis::Y,
                        over(plot.y - labels.y),
                        over(labels.y + labels.height - plot.y - plot.height),
                    ));
                }
            }
            if !(x.is_fittable() || y.is_fittable()) {
                return Ok(());
            }
            // Each widened extent holds the range it widens: fitted with no
            // padding, an axis only grows.
            self.auto_fit_layer_extent(layer, &x, &y, 0.0);
        }
        Ok(())
    }

    /// Fit the axes of every layer of the chart, the base chart, its
    /// overlays, each subplot and each subplot's overlays, with
    /// [`Self::auto_fit_layer_union`]: what `Renderer::fit_ranges` runs
    /// (#297). The fit is made on a copy of the configuration (SSOT
    /// configuration only, rule 2), so a refused fit leaves the chart as it
    /// was, and a fit that moves nothing leaves its dirty flags alone. A
    /// series `include` refuses reads nothing.
    pub(crate) fn auto_fit_every_layer(
        &mut self,
        pool: &ColumnPool,
        series: &[SeriesConfig],
        include: &dyn Fn(&SeriesConfig) -> bool,
        padding_ratio: f64,
        stacks: &StackMeasure<'_>,
        errors: &ErrorMeasure<'_>,
    ) -> Result<()> {
        let fitted = Self::fitted_every_layer(
            &self.config,
            pool,
            series,
            include,
            padding_ratio,
            stacks,
            errors,
        )?;
        if fitted != self.config {
            self.with_axis_range_change(|config| *config = fitted);
        }
        Ok(())
    }

    /// `config` with the axes of every layer fitted as
    /// [`Self::auto_fit_every_layer`] fits them, returned without touching
    /// any chart: the one fit path that `Renderer::fit_ranges` and the
    /// candidate fits `Renderer::fit_config` and
    /// `Renderer::fit_y_axes_config` (#312) share. The fit works on a copy
    /// of the configuration (SSOT configuration only, rule 2) and reads the
    /// columns' cached statistics only, and `stacks` for a stacked
    /// category-bar group (#466). A series `include` refuses reads nothing.
    pub(crate) fn fitted_every_layer(
        config: &Config,
        pool: &ColumnPool,
        series: &[SeriesConfig],
        include: &dyn Fn(&SeriesConfig) -> bool,
        padding_ratio: f64,
        stacks: &StackMeasure<'_>,
        errors: &ErrorMeasure<'_>,
    ) -> Result<Config> {
        let mut fitted = Chart::stored(config.clone());
        let mut fit = |layer| {
            fitted.fit_layer_union_where(
                pool,
                layer,
                series,
                include,
                FitAxes::ALL,
                padding_ratio,
                stacks,
                errors,
            )
        };
        fit(LayerRef::Base)?;
        for overlay in 0..config.overlays.len() {
            fit(LayerRef::Overlay(overlay))?;
        }
        for (index, subplot) in config.subplots.iter().enumerate() {
            fit(LayerRef::Subplot(index))?;
            for overlay in 0..subplot.config.overlays.len() {
                fit(LayerRef::SubplotOverlay(index, overlay))?;
            }
        }
        Ok(fitted.config)
    }

    /// `config` with the selected `axes` of `layer` fitted as
    /// [`Self::fit_layer_union_where`] fits them over the series `include`
    /// accepts, returned without touching any chart: the fit path of
    /// `Renderer::fit_config_scoped` (#334). The fit works on a copy of the
    /// configuration (SSOT configuration only, rule 2) and reads the
    /// columns' cached statistics only, and `stacks` for a stacked
    /// category-bar group (#466).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fitted_layer_where(
        config: &Config,
        pool: &ColumnPool,
        layer: LayerRef,
        series: &[SeriesConfig],
        include: impl Fn(&SeriesConfig) -> bool,
        axes: FitAxes,
        padding_ratio: f64,
        stacks: &StackMeasure<'_>,
        errors: &ErrorMeasure<'_>,
    ) -> Result<Config> {
        let mut fitted = Chart::stored(config.clone());
        fitted.fit_layer_union_where(
            pool,
            layer,
            series,
            include,
            axes,
            padding_ratio,
            stacks,
            errors,
        )?;
        Ok(fitted.config)
    }

    /// On a parallel chart (`Config.parallel`, #141), fit each parallel
    /// axis's range to the union of the cached statistics of the column
    /// every parallel series names for it, padded by `padding_ratio` (a
    /// logarithmic axis from the columns' smallest positive value): a
    /// display parameter from column statistics, nothing read back.
    /// An axis no series names, or whose columns' extent is degenerate, is
    /// left as it is; a flat chart is left as it is.
    pub fn auto_fit_parallel_axes(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        series: &[SeriesConfig],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        self.fit_parallel_axes_where(pool, series, |_| true, padding_ratio)
    }

    /// [`Self::auto_fit_parallel_axes`] over the series `include` accepts.
    fn fit_parallel_axes_where(
        &mut self,
        pool: &ColumnPool,
        series: &[SeriesConfig],
        include: impl Fn(&SeriesConfig) -> bool,
        padding_ratio: f64,
    ) -> Result<()> {
        let axes = match self.config.parallel() {
            Some(parallel) => parallel.axes.len(),
            None => return Ok(()),
        };
        for i in 0..axes {
            let mut ext = FitExtent::EMPTY;
            for cfg in series.iter().filter(|cfg| include(cfg)) {
                if let Some(column) = cfg.render_type.parallel().and_then(|p| p.columns.get(i)) {
                    ext.union(&Self::slot_extent(pool, column)?);
                }
            }
            let Some(axis) = self
                .config
                .parallel()
                .map(|parallel| parallel.axes[i].axis_options(&self.config.left_y))
            else {
                return Ok(());
            };
            let Some((min, max)) = fitted_axis_range(&axis, &ext, padding_ratio) else {
                continue;
            };
            self.with_axis_range_change(|c| {
                if let Some(axis) = c.parallel_mut().and_then(|p| p.axes.get_mut(i)) {
                    axis.min = min;
                    axis.max = max;
                }
            });
        }
        Ok(())
    }

    /// On a 3D chart (`Config.view_3d`), fit the z axis (`right_y`) to the
    /// union of the height columns' cached statistics of the layer's
    /// heatmaps and contours and of the `z_column` of its scatter and line
    /// series (#132). A display parameter from column statistics:
    /// nothing is read back. A flat chart is left as it is.
    pub fn auto_fit_view_3d_z(
        &mut self,
        pool: &(impl AsRef<ColumnPool> + ?Sized),
        layer: LayerRef,
        series: &[SeriesConfig],
        padding_ratio: f64,
    ) -> Result<()> {
        let pool = pool.as_ref();
        self.fit_view_3d_z_where(pool, layer, series, |_| true, padding_ratio)
    }

    /// [`Self::auto_fit_view_3d_z`] over the series `include` accepts.
    fn fit_view_3d_z_where(
        &mut self,
        pool: &ColumnPool,
        layer: LayerRef,
        series: &[SeriesConfig],
        include: impl Fn(&SeriesConfig) -> bool,
        padding_ratio: f64,
    ) -> Result<()> {
        let chart = match layer {
            LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                match self.config.subplots.get(index) {
                    Some(subplot) => &subplot.config,
                    None => return Ok(()),
                }
            }
            _ => &self.config,
        };
        if chart.view_3d().is_none() {
            return Ok(());
        }
        let mut z = FitExtent::EMPTY;
        for cfg in series.iter().filter(|cfg| include(cfg)) {
            let (fit_x, fit_y) = self.config.series_fit_roles(layer, &cfg.series_id);
            if !(fit_x || fit_y) {
                continue;
            }
            let matrix = match &cfg.render_type {
                DataRenderType::Field(crate::data_config::FieldSeries { matrix, .. }) => matrix,
                _ => {
                    if let Some(id) = cfg.z_column.as_deref() {
                        let anchors = Self::slot_extent(pool, id)?;
                        z.union(&anchors);
                        // A `Data`-scaled 3D arrow's tips are its anchor
                        // heights plus `factor · w` (#211, D7): the bound
                        // from the two columns' statistics holds every tip.
                        if let Some(tips) = Self::vector_tip_heights(pool, cfg, &anchors)? {
                            z.union(&tips);
                        }
                    }
                    continue;
                }
            };
            for id in &matrix.columns {
                z.union(&Self::slot_extent(pool, id)?);
            }
        }
        let Some((min, max)) = fitted_axis_range(&chart.right_y, &z, padding_ratio) else {
            return Ok(());
        };
        let scale = chart.right_y.scale.clone();
        self.with_axis_range_change(|c| {
            let chart = match layer {
                LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                    &mut c.subplots[index].config
                }
                _ => c,
            };
            apply_axis_range(&mut chart.right_y, min, max, &scale);
        });
        Ok(())
    }

    /// The heights a `Data`-scaled 3D point vector's tips can reach, from
    /// its anchor heights' extent and its `w` column's statistics:
    /// `[z_min + f·w_min, z_max + f·w_max]`, ordered for a negative factor,
    /// for a tail pivot; a middle or tip pivot shifts both ends (#712).
    /// A display parameter (rule 1): a superset of the tips, never the tips.
    /// `None` for any other series.
    fn vector_tip_heights(
        pool: &ColumnPool,
        cfg: &SeriesConfig,
        anchors: &FitExtent,
    ) -> Result<Option<FitExtent>> {
        use crate::data_config::{VectorComponents, VectorScale};
        let DataRenderType::Vector(VectorSeries {
            components: VectorComponents::Points { w: Some(w), .. },
            style,
            ..
        }) = &cfg.render_type
        else {
            return Ok(None);
        };
        let VectorScale::Data { factor } = style.scale else {
            return Ok(None);
        };
        let w = Self::slot_extent(pool, w)?;
        // The pivot shifts the arrow along `w` (#712): its tail and tip are
        // the anchor plus `tail · w` and `tip · w`, so the bound holds both.
        let (tail, tip) = crate::renderer::vector_arrow_factors(factor, style.pivot);
        let mut ends: Option<FitExtent> = None;
        for c in [tail, tip] {
            let (low, high) = if c >= 0.0 {
                (w.min, w.max)
            } else {
                (w.max, w.min)
            };
            let min = anchors.min + c * low;
            let max = anchors.max + c * high;
            if !(min.is_finite() && max.is_finite()) {
                return Ok(None);
            }
            let mut end = FitExtent::point(min);
            end.union(&FitExtent::point(max));
            match &mut ends {
                Some(ends) => ends.union(&end),
                None => ends = Some(end),
            }
        }
        Ok(ends)
    }

    /// The `x` and `y` extents of series `series_id` of `config` as they are
    /// drawn: moved by its line offset (`Config::line_offset_of`) on the axes
    /// that draw it, a factor of `10^shift` on a logarithmic axis. A series
    /// that is not a member keeps both. The fit of a layer unions these, so
    /// the base range covers every member where it is drawn.
    pub fn line_offset_fit_extents(
        config: &Config,
        series_id: &str,
        x: FitExtent,
        y: FitExtent,
    ) -> (FitExtent, FitExtent) {
        let Some([dx, dy]) = config.line_offset_of(series_id) else {
            return (x, y);
        };
        // The axes that draw the series: its chart's, or its overlay's own.
        let (chart, overlay) = match config.layer_of_series(series_id) {
            LayerRef::Subplot(index) => (&config.subplots[index].config, None),
            LayerRef::SubplotOverlay(index, overlay) => {
                (&config.subplots[index].config, Some(overlay))
            }
            LayerRef::Overlay(overlay) => (config, Some(overlay)),
            LayerRef::Base | LayerRef::Annotations => (config, None),
            // #551: a variant this renderer does not know; covered by
            // `LayerRef::ALL`. The offset is not applied.
            _ => return (x, y),
        };
        let (x_axis, y_axis) = chart.scaling_axes(overlay);
        (x.shifted(dx, &x_axis.scale), y.shifted(dy, &y_axis.scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A probability axis (#209) validates on a chart axis and a subplot:
    /// the renderer draws it (the refusal of the model PR is gone).
    #[test]
    fn probability_axes_validate_for_drawing() {
        let probability = AxisScale::Probability(crate::config::ProbabilityScale::Normal);
        let on = |axis: &mut AxisOptions| {
            axis.scale = probability.clone();
            axis.min = 0.01;
            axis.max = 0.99;
        };
        let base = crate::default::default_config();
        let mut left = base.clone();
        on(&mut left.left_y);
        let mut subplot = base.clone();
        let mut inner = base.clone();
        on(&mut inner.bottom_x);
        subplot
            .subplots
            .push(crate::Subplot::new(inner, &[]).with_text_scale(Default::default()));
        for config in [left, subplot] {
            validate_renderer_config(&config).expect("a probability axis draws");
        }
    }

    /// The fit of a probability axis keeps its ends inside (0, 1): an end
    /// at 0 or 1 takes the mirror of the other, the padding is in `F⁻¹`
    /// units, and an extent with no in-domain end fits nothing.
    #[test]
    fn a_probability_fit_stays_inside_the_unit_interval() {
        let mut axis = crate::default::default_config().left_y;
        axis.scale = AxisScale::Probability(crate::config::ProbabilityScale::Normal);
        let fit = |min: f64, max: f64, min_positive: Option<f64>| {
            fitted_axis_range(
                &axis,
                &FitExtent {
                    min,
                    max,
                    min_positive,
                },
                0.05,
            )
        };
        let (lo, hi) = fit(0.01, 0.99, Some(0.01)).expect("in domain");
        assert!(lo > 0.0 && lo < 0.01 && hi > 0.99 && hi < 1.0, "{lo} {hi}");
        assert!((lo - (1.0 - hi)).abs() < 1e-12, "symmetric: {lo} {hi}");
        let (lo, hi) = fit(0.0, 0.98, None).expect("mirrored lower end");
        assert!(lo > 0.0 && lo < 0.02 && hi < 1.0, "{lo} {hi}");
        let (lo, hi) = fit(0.0, 1.0, Some(0.005)).expect("min_positive lower end");
        assert!(
            lo > 0.0 && lo < 0.005 && hi > 0.995 && hi < 1.0,
            "{lo} {hi}"
        );
        assert_eq!(fit(-1.0, 2.0, None), None);
        assert_eq!(fit(0.0, 1.0, Some(1.5)), None);
    }

    use crate::default::default_config;

    fn dummy_config() -> Config {
        default_config()
    }

    #[test]
    fn chart_consume_clears_dirty() {
        let mut c = Chart::new(dummy_config());
        assert!(c.data_dirty());
        assert!(c.raster_dirty());
        assert!(c.consume_data_dirty());
        assert!(!c.data_dirty());
        assert!(c.consume_raster_dirty());
        assert!(!c.raster_dirty());
    }

    #[test]
    fn chart_set_x_range_marks_dirty() {
        let mut c = Chart::new(dummy_config());
        c.consume_data_dirty();
        c.consume_raster_dirty();

        c.set_x_range(0.0, 100.0);
        assert!(c.data_dirty());
        assert!(c.raster_dirty());
        assert_eq!(c.config().bottom_x.min, 0.0);
        assert_eq!(c.config().bottom_x.max, 100.0);
        assert_eq!(c.config().top_x.min, 0.0);
        assert_eq!(c.config().top_x.max, 100.0);
    }

    // #357: a range helper gives a linear axis the automatic label format
    // in place of the serde default and of the log fit's `Power`, and keeps
    // one the axis already has with its own options.
    #[test]
    fn range_helpers_give_linear_axes_the_automatic_label_format() {
        use crate::format::{AutoNumberFormat, ExponentNotation};
        let mut axis = dummy_config().bottom_x;
        for format in [LabelFormat::Decimal, LabelFormat::Power] {
            axis.label_style.format = format;
            axis.label_style.significant_digits = 1;
            apply_axis_range(&mut axis, 0.0, 1.0, &AxisScale::Linear);
            assert_eq!(
                axis.label_style.format,
                LabelFormat::Auto(AutoNumberFormat::DEFAULT)
            );
            assert_eq!(axis.label_style.significant_digits, 3);
        }
        let engineering = LabelFormat::Auto(
            AutoNumberFormat::DEFAULT.with_notation(ExponentNotation::Engineering),
        );
        axis.label_style.format = engineering.clone();
        apply_axis_range(&mut axis, 0.0, 2.0, &AxisScale::Linear);
        assert_eq!(axis.label_style.format, engineering);
        apply_axis_range(&mut axis, 1.0, 100.0, &AxisScale::Logarithmic);
        assert_eq!(axis.label_style.format, LabelFormat::Power);
    }

    // #417: an explicit non-automatic format on a linear axis survives a
    // range helper with its significant digits; the range and the spacing
    // still move.
    #[test]
    fn range_helpers_keep_an_explicit_linear_label_format() {
        use crate::format::PlainNumberFormat;
        for format in [
            LabelFormat::Percent,
            LabelFormat::Scientific,
            LabelFormat::Degrees,
            LabelFormat::Radians,
            LabelFormat::Plain(PlainNumberFormat::AUTO),
        ] {
            let mut axis = dummy_config().left_y;
            axis.label_style.format = format.clone();
            axis.label_style.significant_digits = 2;
            apply_axis_range(&mut axis, 0.0, 0.14, &AxisScale::Linear);
            assert_eq!(axis.label_style.format, format);
            assert_eq!(axis.label_style.significant_digits, 2);
            assert_eq!((axis.min, axis.max), (0.0, 0.14));
            assert_eq!(
                axis.major_spacing,
                crate::tick::axis_major_spacing(&AxisScale::Linear, 0.0, 0.14)
            );
        }
    }

    #[test]
    fn direct_range_edits_preserve_custom_ticks_and_other_config() {
        for scale in [AxisScale::Linear, AxisScale::Logarithmic] {
            let mut config = dummy_config();
            for axis in [&mut config.bottom_x, &mut config.top_x] {
                axis.scale = scale.clone();
                axis.min = 1.0;
                axis.max = 1000.0;
                axis.major_spacing = 3.0;
                axis.minor_count = 2;
                axis.label_style.format = LabelFormat::Scientific;
                axis.label_style.significant_digits = 6;
            }
            // The top axis is independently configured, even when sharing bounds.
            config.top_x.major_spacing = 2.0;
            let mut expected = config.clone();
            expected.bottom_x.min = 10.0;
            expected.bottom_x.max = 100.0;
            expected.top_x.min = 10.0;
            expected.top_x.max = 100.0;

            for general_access in [false, true] {
                let mut chart = Chart::new(config.clone());
                chart.consume_data_dirty();
                chart.consume_raster_dirty();
                let edit = |cfg: &mut Config| {
                    for axis in [&mut cfg.bottom_x, &mut cfg.top_x] {
                        axis.min = 10.0;
                        axis.max = 100.0;
                    }
                };
                if general_access {
                    edit(chart.config_mut());
                } else {
                    chart.with_axis_range_change(edit);
                }
                assert_eq!(chart.config(), &expected);
                assert!(chart.data_dirty());
                assert!(chart.raster_dirty());
            }
        }
    }

    #[test]
    fn linear_range_preserves_timestamp_label_format() {
        let mut c = Chart::new(dummy_config());
        c.config_mut().bottom_x.label_style.format =
            LabelFormat::Timestamp(crate::format::TimestampLabelFormat::default());
        c.config_mut().top_x.label_style.format =
            LabelFormat::Timestamp(crate::format::TimestampLabelFormat::default());

        c.set_x_range(0.0, 100.0);

        assert!(matches!(
            c.config().bottom_x.label_style.format,
            LabelFormat::Timestamp(_)
        ));
        assert!(matches!(
            c.config().top_x.label_style.format,
            LabelFormat::Timestamp(_)
        ));
    }

    #[test]
    fn chart_with_decoration_change_only_raster() {
        let mut c = Chart::new(dummy_config());
        c.consume_data_dirty();
        c.consume_raster_dirty();

        c.with_decoration_change(|cfg| {
            cfg.chart_title.top_margin = 50.0;
        });
        assert!(!c.data_dirty(), "decoration change must not set data_dirty");
        assert!(c.raster_dirty());
    }

    // Fitting the title band is a decoration change like any other margin
    // edit: it marks only the raster dirty, and only when the band moved.
    #[test]
    fn fit_chart_title_margin_marks_the_raster_dirty_only_when_it_grows() {
        let mut c = Chart::new(dummy_config());
        c.with_decoration_change(|cfg| {
            cfg.chart_title.text.segments = crate::text::rich_segments_from_text("one\ntwo\nthree");
        });
        c.consume_data_dirty();
        c.consume_raster_dirty();

        assert!(c.fit_chart_title_margin());
        assert!(c.config().chart_title.top_margin > 32.0);
        assert!(c.raster_dirty());
        assert!(!c.data_dirty());

        c.consume_raster_dirty();
        assert!(!c.fit_chart_title_margin(), "already fits");
        assert!(!c.raster_dirty());
    }

    #[test]
    fn chart_padded_helper() {
        let (lo, hi) = Chart::padded(0.0, 10.0, 0.1);
        assert!((lo - (-1.0)).abs() < 1e-9);
        assert!((hi - 11.0).abs() < 1e-9);

        // Invalid input passes through unchanged.
        let (a, b) = Chart::padded(5.0, 5.0, 0.1);
        assert_eq!(a, 5.0);
        assert_eq!(b, 5.0);
    }

    #[test]
    fn auto_fit_y_extent_linear_pads_both_sides() {
        let mut c = Chart::new(dummy_config());
        let ext = FitExtent {
            min: 0.0,
            max: 10.0,
            min_positive: Some(0.5),
        };
        c.auto_fit_y_extent(&ext, 0.1);
        assert!((c.config().left_y.min - (-1.0)).abs() < 1e-9);
        assert!((c.config().left_y.max - 11.0).abs() < 1e-9);
    }

    #[test]
    fn auto_fit_y_extent_log_falls_back_to_min_positive() {
        let mut c = Chart::new(dummy_config());
        c.config_mut().left_y.scale = AxisScale::Logarithmic;
        let ext = FitExtent {
            min: -5.0,
            max: 100.0,
            min_positive: Some(0.5),
        };
        c.auto_fit_y_extent(&ext, 0.0);
        assert!((c.config().left_y.min - 0.5).abs() < 1e-9);
        assert!((c.config().left_y.max - 100.0).abs() < 1e-9);

        // No positive bound at all: the fit must decline, not panic or set
        // an unusable range.
        let before = (c.config().left_y.min, c.config().left_y.max);
        let ext = FitExtent {
            min: -5.0,
            max: -1.0,
            min_positive: None,
        };
        c.auto_fit_y_extent(&ext, 0.0);
        assert_eq!((c.config().left_y.min, c.config().left_y.max), before);
    }

    /// Every pair helper gives the partner axis (`top_x`, `right_y`) the
    /// main axis's scale on a framed chart, and writes each axis's ticks
    /// from its scale: `set_x_range` / `set_y_range`, the auto-fit applied
    /// to an owned config and the subplot setters. A logarithmic `left_y`
    /// gives a linear `right_y` decades, and a linear one turns a
    /// logarithmic partner linear. On a 3D chart `right_y` is the z axis: it
    /// keeps its own scale and gets the ticks of it. Deriving a linear
    /// partner's ticks from a logarithmic main axis gave it one-unit majors
    /// with eight minors across 1..1000.
    #[test]
    fn pair_range_helpers_give_the_partner_the_main_axis_scale() {
        use crate::Subplot;
        let ticks = |axis: &AxisOptions| {
            (
                axis.major_spacing,
                axis.minor_count,
                axis.label_style.format.clone(),
            )
        };
        let expected = |scale: &AxisScale| match scale {
            AxisScale::Linear => (
                crate::tick::axis_major_spacing(&AxisScale::Linear, 1.0, 1000.0),
                4,
                // #357: the range helpers give a linear axis clean labels.
                LabelFormat::Auto(crate::format::AutoNumberFormat::DEFAULT),
            ),
            AxisScale::Logarithmic => (1.0, 8, LabelFormat::Power),
            AxisScale::Probability(_) => unreachable!("a linear and log sweep"),
            _ => unreachable!("a variant this test does not cover (#551)"),
        };
        for view_3d in [false, true] {
            for (main, partner) in [
                (AxisScale::Logarithmic, AxisScale::Linear),
                (AxisScale::Linear, AxisScale::Logarithmic),
            ] {
                let mut base = dummy_config();
                if view_3d {
                    base.set_view_3d(Some(crate::View3d::default()));
                }
                base.bottom_x.scale = main.clone();
                base.left_y.scale = main.clone();
                base.top_x.scale = partner.clone();
                base.right_y.scale = partner.clone();
                // A framed chart's partners mirror the main axes; a 3D
                // chart's top_x and right_y (its z axis) keep their scales.
                let drawn = if view_3d { &partner } else { &main };
                let check = |cfg: &Config, helper: &str| {
                    let case =
                        format!("{helper}, {main:?} main, {partner:?} partner, view_3d {view_3d}");
                    for (name, axis, scale) in [
                        ("bottom_x", &cfg.bottom_x, &main),
                        ("top_x", &cfg.top_x, drawn),
                        ("left_y", &cfg.left_y, &main),
                        ("right_y", &cfg.right_y, drawn),
                    ] {
                        assert_eq!(axis.scale, *scale, "{case}: {name} scale");
                        assert_eq!((axis.min, axis.max), (1.0, 1000.0), "{case}: {name} range");
                        assert_eq!(
                            ticks(axis),
                            expected(scale),
                            "{case}: {name} ticks by its scale"
                        );
                    }
                };

                let mut c = Chart::new(base.clone());
                c.set_x_range(1.0, 1000.0);
                c.set_y_range(1.0, 1000.0);
                check(c.config(), "set_x_range / set_y_range");

                let mut fitted = base.clone();
                let ext = FitExtent {
                    min: 1.0,
                    max: 1000.0,
                    min_positive: Some(1.0),
                };
                apply_auto_fit_all(&mut fitted, &ext, &ext, 0.0);
                check(&fitted, "apply_auto_fit_all");

                let mut parent = dummy_config();
                parent.subplots = vec![Subplot::new(base.clone(), &[])];
                let mut c = Chart::new(parent);
                c.set_subplot_x_range(0, 1.0, 1000.0);
                c.set_subplot_y_range(0, 1.0, 1000.0);
                check(
                    &c.config().subplots[0].config,
                    "set_subplot_x_range / set_subplot_y_range",
                );
            }
        }
    }

    /// A categorical partner keeps its linear scale and its category range
    /// when the main axis is logarithmic: only a numeric partner mirrors.
    #[test]
    fn a_categorical_partner_keeps_its_scale() {
        let mut cfg = dummy_config();
        cfg.left_y.scale = AxisScale::Logarithmic;
        cfg.right_y.categories = Some(vec![crate::config::Category::new("a", "A")].into());
        let before = cfg.right_y.clone();
        let mut c = Chart::new(cfg);
        c.set_y_range(1.0, 1000.0);
        assert_eq!(c.config().right_y, before);
    }

    /// A view moves the window of a categorical partner of a categorical
    /// main axis: both edges show the same categories (#205).
    #[test]
    fn a_view_moves_both_windows_of_a_categorical_pair() {
        let mut cfg = dummy_config();
        cfg.bottom_x.categories = categories(3);
        cfg.top_x.categories = categories(3);
        let mut c = Chart::new(cfg);
        c.set_x_range(0.5, 2.5);
        assert_eq!(c.config().bottom_x.category_window, Some([0.5, 2.5]));
        assert_eq!(c.config().top_x.category_window, Some([0.5, 2.5]));
    }

    #[test]
    fn auto_fit_extent_empty_is_noop() {
        let mut c = Chart::new(dummy_config());
        let before = (c.config().bottom_x.min, c.config().bottom_x.max);
        c.auto_fit_x_extent(&FitExtent::EMPTY, 0.1);
        c.auto_fit_x_extent(
            &FitExtent {
                min: f64::NAN,
                max: 3.0,
                min_positive: None,
            },
            0.1,
        );
        assert_eq!((c.config().bottom_x.min, c.config().bottom_x.max), before);
    }

    /// One value, or equal values, has no span: before 0.19.5 the fit left
    /// the axis where it was (0..1 on a new chart), with the data out of
    /// view. It is widened around the value, then padded.
    #[test]
    fn auto_fit_extent_of_one_value_is_widened_around_it() {
        let mut c = Chart::new(dummy_config());
        let one = |v: f64| FitExtent {
            min: v,
            max: v,
            min_positive: (v > 0.0).then_some(v),
        };
        c.auto_fit_x_extent(&one(3.0), 0.1);
        let (min, max) = (c.config().bottom_x.min, c.config().bottom_x.max);
        // 3 ± 0.3, padded by a tenth of that span on each side.
        assert!(
            (min - 2.64).abs() < 1e-12 && (max - 3.36).abs() < 1e-12,
            "{min}..{max}"
        );
        c.auto_fit_y_extent(&one(0.0), 0.0);
        assert_eq!((c.config().left_y.min, c.config().left_y.max), (-0.5, 0.5));
        c.auto_fit_y_extent(&one(-200.0), 0.0);
        assert_eq!(
            (c.config().left_y.min, c.config().left_y.max),
            (-220.0, -180.0)
        );
    }

    #[test]
    fn auto_fit_colorbar_extent_uses_the_colourbar_axis() {
        let mut config = dummy_config();
        config.colorbar = Some(crate::default::default_colorbar_options());
        let mut chart = Chart::new(config);
        chart.auto_fit_colorbar_extent(
            &FitExtent {
                min: 2.0,
                max: 8.0,
                min_positive: Some(2.0),
            },
            0.1,
        );
        let axis = &chart.config().colorbar.as_ref().unwrap().axis;
        assert!((axis.min - 1.4).abs() < 1e-9);
        assert!((axis.max - 8.6).abs() < 1e-9);
    }

    // A fitted colour bar keeps a handful of majors (blind test 0.20: a
    // bar fitted like a plot axis drew 11 to 16 crowded labels).
    #[test]
    fn a_fitted_colourbar_keeps_a_handful_of_majors() {
        for (lo, hi) in [
            (0.0, 1.0),
            (-3.2, 3.2),
            (2.0, 8.0),
            (0.0, 72.0),
            (-1.0, 1.0),
            (1.0e-6, 9.0e-6),
            (-250.0, 1300.0),
        ] {
            let mut config = dummy_config();
            config.colorbar = Some(crate::default::default_colorbar_options());
            let mut chart = Chart::new(config);
            chart.auto_fit_colorbar_extent(
                &FitExtent {
                    min: lo,
                    max: hi,
                    min_positive: None,
                },
                0.0,
            );
            let axis = &chart.config().colorbar.as_ref().unwrap().axis;
            let majors = crate::tick::major_ticks(axis).count();
            assert!(
                (3..=7).contains(&majors),
                "{lo}..{hi}: {majors} majors at spacing {}",
                axis.major_spacing
            );
        }
    }

    #[test]
    fn auto_fit_colorbar_extent_without_a_colourbar_is_a_noop() {
        let config = dummy_config();
        assert!(config.colorbar.is_none());
        let mut chart = Chart::new(config.clone());
        chart.auto_fit_colorbar_extent(
            &FitExtent {
                min: 2.0,
                max: 8.0,
                min_positive: Some(2.0),
            },
            0.1,
        );
        assert_eq!(chart.config(), &config);
    }

    // A malformed math segment tree is refused at the renderer boundary in
    // every text a `Config` draws outside the annotations (which their own
    // validation checks), with the field that holds it.
    #[test]
    fn validate_renderer_config_refuses_a_malformed_math_tree() {
        use crate::text::{MathKind, MathNode, MathSlot, RichSegment};
        let mut cfg = dummy_config();
        cfg.colorbar = Some(crate::default::default_colorbar_options());
        cfg.overlays
            .push(crate::OverlayLayer::new().with_legend(Some(cfg.legend.clone())));
        assert!(validate_renderer_config(&cfg).is_ok());
        // A slot child of a node that is not open.
        let broken = vec![
            RichSegment::plain('\u{200B}').with_math_node(Some(MathNode {
                id: 0,
                kind: MathKind::Math(crate::text::MathStyle::Text),
            })),
            RichSegment::plain('x').with_math_parent(Some(MathSlot { id: 3, slot: 0 })),
        ];
        type Pick = fn(&mut Config) -> &mut crate::text::RichText;
        let fields: [(&str, Pick); 9] = [
            ("chart_title", |c| &mut c.chart_title.text),
            ("legend", |c| &mut c.legend.content),
            ("top_x", |c| &mut c.top_x.title_option.text),
            ("bottom_x", |c| &mut c.bottom_x.title_option.text),
            ("left_y", |c| &mut c.left_y.title_option.text),
            ("right_y", |c| &mut c.right_y.title_option.text),
            ("colorbar.axis", |c| {
                &mut c.colorbar.as_mut().unwrap().axis.title_option.text
            }),
            ("overlays.y_axis", |c| {
                &mut c.overlays[0].y_axis.title_option.text
            }),
            ("overlays.legend", |c| {
                &mut c.overlays[0].legend.as_mut().unwrap().content
            }),
        ];
        for (field, pick) in fields {
            let mut c = cfg.clone();
            pick(&mut c).segments = broken.clone();
            match validate_renderer_config(&c) {
                Err(FiggyError::InvalidConfig {
                    field: f,
                    kind: reason,
                }) => {
                    assert_eq!(f, field);
                    assert!(
                        matches!(reason, crate::RuleKind::InvalidMath { error } if error.kind == crate::text::MathErrorKind::UnknownParent),
                        "{reason}"
                    );
                }
                other => panic!("{field}: {other:?}"),
            }
        }
        let mut c = cfg.clone();
        c.annotations.items.push(crate::annotation::Annotation::new(
            crate::annotation::AnnotationKind::Text {
                anchor: crate::annotation::Anchor::Ratio { x: 0.5, y: 0.5 },
                text: crate::text::RichText::plain("", Color::BLACK, 12.0, "")
                    .with_segments(broken),
                box_style: None,
                align: Default::default(),
                angle_degrees: None,
            },
        ));
        assert!(matches!(
            validate_renderer_config(&c),
            Err(FiggyError::InvalidConfig {
                field: "annotations",
                ..
            })
        ));
    }

    // Issue #6: every renderer edit entry point (`register_chart`,
    // `set_chart_config`, `set_chart_state`, `set_chart_view_state`) runs this
    // gate before touching state. A negative title margin is a coordinate and
    // passes; one that would carry the data area above the canvas origin, or a
    // non-finite one, is refused and the previous config stays published.
    #[test]
    fn validate_renderer_config_takes_title_margins_as_coordinates() {
        let mut cfg = dummy_config();
        cfg.colorbar = Some(crate::default::default_colorbar_options());
        assert_eq!(cfg.chart_area.0.y, 0);
        assert!(validate_renderer_config(&cfg).is_ok());

        let with_title = |margin: f32| {
            let mut c = cfg.clone();
            c.chart_title.top_margin = margin;
            c
        };
        assert!(validate_renderer_config(&with_title(-5.0)).is_ok());
        for margin in [-1e38, f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
            assert!(
                matches!(
                    validate_renderer_config(&with_title(margin)),
                    Err(FiggyError::InvalidConfig {
                        field: "layout",
                        ..
                    })
                ),
                "title margin {margin} must be refused at the renderer boundary"
            );
        }
    }

    fn categories(n: usize) -> Option<std::sync::Arc<[crate::config::Category]>> {
        Some(
            (0..n)
                .map(|i| crate::config::Category::new(format!("c{i}"), format!("C{i}")))
                .collect(),
        )
    }

    /// A categorical axis is held to its category rules on every axis the
    /// renderer reads, its `min` / `max` are not checked, and the axes that
    /// cannot be categorical yet say so.
    #[test]
    fn validate_renderer_config_holds_categorical_axes_to_their_rules() {
        let with = |edit: &dyn Fn(&mut Config)| {
            let mut cfg = dummy_config();
            edit(&mut cfg);
            validate_renderer_config(&cfg)
        };
        assert!(with(&|c| c.bottom_x.categories = categories(3)).is_ok());
        // No count limit on a categorical axis (CLAUDE.md rule 10, #107).
        assert!(with(&|c| c.bottom_x.categories = categories(5000)).is_ok());
        // An inverted categorical axis walks its categories from the far end.
        assert!(
            with(&|c| {
                c.left_y.categories = categories(3);
                c.left_y.inverted = true;
            })
            .is_ok()
        );
        // `min` / `max` are ignored on a categorical axis.
        assert!(
            with(&|c| {
                c.left_y.categories = categories(2);
                c.left_y.min = 5.0;
                c.left_y.max = f64::NAN;
            })
            .is_ok()
        );
        for (field, edit) in [
            (
                "top_x",
                (|c: &mut Config| c.top_x.categories = categories(0)) as fn(&mut Config),
            ),
            ("bottom_x", |c| {
                c.bottom_x.categories = categories(2);
                c.bottom_x.scale = AxisScale::Logarithmic;
            }),
            ("left_y", |c| {
                c.left_y.categories = categories(2);
                std::sync::Arc::make_mut(c.left_y.categories.as_mut().unwrap())[0].id =
                    String::new();
            }),
            ("right_y", |c| {
                c.right_y.categories = categories(2);
                std::sync::Arc::make_mut(c.right_y.categories.as_mut().unwrap())[1].id =
                    "c0".into();
            }),
        ] {
            assert!(
                matches!(with(&edit), Err(FiggyError::InvalidConfig { field: f, .. }) if f == field),
                "{field}"
            );
        }
        let bar = with(&|c| {
            let mut bar = crate::default::default_colorbar_options();
            bar.axis.categories = categories(2);
            c.colorbar = Some(bar);
        });
        assert!(matches!(
            bar,
            Err(FiggyError::InvalidConfig {
                field: "colorbar.axis",
                kind: crate::RuleKind::ColorbarCategorical
            })
        ));
        let overlay = with(&|c| {
            let mut layer = crate::OverlayLayer::default();
            layer.y_axis.categories = categories(0);
            c.overlays.push(layer);
        });
        assert!(matches!(
            overlay,
            Err(FiggyError::InvalidConfig {
                field: "overlays.y_axis",
                ..
            })
        ));
        let overlay = with(&|c| {
            let mut layer = crate::OverlayLayer::default();
            layer.y_axis.categories = categories(4);
            c.overlays.push(layer);
        });
        assert!(overlay.is_ok(), "{overlay:?}");
    }

    /// The fit helpers leave a categorical axis as it is; a view's range
    /// moves its category window (#205), and the full range clears it.
    #[test]
    fn a_categorical_axis_keeps_its_range_on_fits_and_takes_a_view_as_its_window() {
        let mut cfg = dummy_config();
        cfg.bottom_x.categories = categories(3);
        let before = cfg.bottom_x.clone();
        let mut chart = Chart::new(cfg);
        chart.auto_fit_x_extent(
            &FitExtent {
                min: 1.0,
                max: 2.0,
                min_positive: Some(1.0),
            },
            0.1,
        );
        assert_eq!(chart.config().bottom_x, before);
        // The numeric top axis of the pair still follows.
        assert_eq!(chart.config().top_x.min, 1.0 - 0.1);
        chart.set_x_range(0.5, 2.5);
        let axis = &chart.config().bottom_x;
        assert_eq!(axis.category_window, Some([0.5, 2.5]));
        assert_eq!(
            (axis.min, axis.max),
            (before.min, before.max),
            "min / max kept"
        );
        chart.set_x_range(-0.5, 2.5);
        assert_eq!(chart.config().bottom_x, before);
    }

    // The colourbar's z axis goes through the same renderer-side gate as the
    // four chart axes. A log colourbar starting at zero has no `t` for its
    // lowest colour, exactly as a log x axis starting at zero has no screen
    // position for its lowest point.
    #[test]
    fn validate_renderer_config_holds_the_colorbar_axis_to_the_axis_rules() {
        let with_bar = |edit: fn(&mut crate::config::ColorBarOptions)| {
            let mut cfg = dummy_config();
            let mut bar = crate::default::default_colorbar_options();
            edit(&mut bar);
            cfg.colorbar = Some(bar);
            cfg
        };

        assert!(validate_renderer_config(&with_bar(|_| {})).is_ok());

        let non_finite = validate_renderer_config(&with_bar(|bar| bar.axis.max = f64::NAN));
        assert!(matches!(
            non_finite,
            Err(FiggyError::InvalidConfig {
                field: "colorbar.axis",
                ..
            })
        ));

        let reversed = validate_renderer_config(&with_bar(|bar| {
            bar.axis.min = 10.0;
            bar.axis.max = 1.0;
        }));
        assert!(matches!(
            reversed,
            Err(FiggyError::InvalidConfig {
                field: "colorbar.axis",
                ..
            })
        ));

        let log_at_zero = validate_renderer_config(&with_bar(|bar| {
            bar.axis.scale = AxisScale::Logarithmic;
            bar.axis.min = 0.0;
            bar.axis.max = 100.0;
        }));
        assert!(matches!(
            log_at_zero,
            Err(FiggyError::InvalidConfig {
                field: "colorbar.axis",
                kind: crate::RuleKind::LogAxisBounds
            })
        ));

        // A positive log range is fine, and a hidden bar is still validated —
        // an invisible z scale that field series read from must still be sane.
        assert!(
            validate_renderer_config(&with_bar(|bar| {
                bar.visible = false;
                bar.axis.scale = AxisScale::Logarithmic;
                bar.axis.min = 1e-3;
                bar.axis.max = 1e3;
            }))
            .is_ok()
        );
    }

    /// LINK_ROOT_IN_RANGE (#152): a subplot range edit writes the root of
    /// the subplot's link chain, which is the parent or a listed subplot for
    /// any links (none, down to the parent, self, forward, cycles, targets
    /// past the list), with 0, 1 and 64 subplots and indices past the list.
    #[test]
    fn subplot_range_edits_follow_any_links_without_panicking() {
        use crate::{CellRef, Subplot};
        for n in [0usize, 1, 64] {
            let patterns: [&dyn Fn(usize) -> Option<CellRef>; 8] = [
                &|_| None,
                &|i| Some(i.checked_sub(1).map_or(CellRef::Parent, CellRef::Subplot)),
                &|i| Some(CellRef::Subplot(i)),
                &|i| Some(CellRef::Subplot(i + 1)),
                &|i| Some(CellRef::Subplot(if i ^ 1 < n { i ^ 1 } else { i })),
                &|i| Some(CellRef::Subplot((i + 1) % n.max(1))),
                &|_| Some(CellRef::Subplot(n)),
                &|_| Some(CellRef::Subplot(usize::MAX)),
            ];
            for (k, x) in patterns.iter().enumerate() {
                let y = patterns[(k + 3) % patterns.len()];
                let mut cfg = dummy_config();
                cfg.subplots = (0..n)
                    .map(|i| {
                        let mut subplot = Subplot::default();
                        subplot.link_x = x(i);
                        subplot.link_y = y(i);
                        subplot
                    })
                    .collect();
                let mut c = Chart::new(cfg);
                for index in 0..n + 2 {
                    c.set_subplot_x_range(index, -1.0 - index as f64, 2.0);
                    c.set_subplot_y_range(index, 0.5, 9.0 + index as f64);
                }
                c.set_subplot_x_range(usize::MAX, 0.0, 1.0);
                assert_eq!(c.config().subplots.len(), n);
                if n > 0 && k == 0 {
                    // Unlinked: each subplot keeps its own last edit.
                    assert_eq!(c.config().subplots[n - 1].config.bottom_x.min, -(n as f64));
                }
            }
        }
    }
}
