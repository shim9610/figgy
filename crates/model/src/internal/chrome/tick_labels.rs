//! Tick labels: which labels an axis or the colourbar shows, where each is
//! placed, and how it is drawn.

use super::*;

// Tick labels.

pub enum NumericTickText {
    Plain(String),
    Power(RichText),
}

pub struct NumericTickLabel {
    /// The major tick value the label shows.
    pub value: f64,
    pub position: (f32, f32),
    /// The box the label is drawn in, which decides whether it collides
    /// with its neighbours.
    pub bounds: RectF,
    pub text: NumericTickText,
}

impl NumericTickText {
    pub fn as_tick_text(&self) -> TickText<'_> {
        match self {
            NumericTickText::Plain(text) => TickText::Plain(text),
            NumericTickText::Power(text) => TickText::Power(text),
        }
    }
}

/// Keep numeric labels readable at the current scale without changing the
/// document's requested ticks/grid or shrinking the font. The same placement
/// and glyph metrics are used for measuring and drawing, including exponents.
pub fn visible_numeric_labels(
    axis: &AxisOptions,
    side: Side,
    measure: &dyn MeasureText,
    majors: &[f64],
    position: impl Fn(f64) -> (f32, f32),
) -> Vec<NumericTickLabel> {
    let ls = &axis.label_style;
    prune_numeric_labels(axis, measure, majors, position, |position, metrics| {
        let origin = label_origin(
            side.clone(),
            position,
            axis.major_tick_length,
            (ls.label_offset_x, ls.label_offset_y),
            metrics,
            tick_row_extents(axis, measure),
        );
        let rest = label_rect(origin, metrics);
        match turned_angle(ls) {
            Some(angle) => turned_label_footprint(&side, rest, angle),
            None => rest,
        }
    })
}

/// The box that stands for a tick label turned by `angle` degrees when its
/// neighbours are thinned (#819): the level box `rest`, as wide along the
/// axis as two parallel turned labels need to stand apart. Turned labels
/// meet when their offset along the axis is shorter than the label's
/// length or its height read along the axis, whichever is shorter; the
/// box is centred where the level label is and keeps its depth across the
/// axis.
pub(crate) fn turned_label_footprint(side: &Side, rest: RectF, angle: f32) -> RectF {
    let (sin, cos) = angle.to_radians().sin_cos();
    let (sin, cos) = (sin.abs(), cos.abs());
    let along = |length: f32, height: f32, len_cos: f32, len_sin: f32| {
        let by_length = if len_cos > 1e-6 {
            length / len_cos
        } else {
            f32::INFINITY
        };
        let by_height = if len_sin > 1e-6 {
            height / len_sin
        } else {
            f32::INFINITY
        };
        by_length.min(by_height)
    };
    match side {
        Side::Bottom | Side::Top => {
            let width = along(rest.width, rest.height, cos, sin);
            RectF {
                x: rest.x + (rest.width - width) * 0.5,
                width,
                ..rest
            }
        }
        Side::Left | Side::Right => {
            let height = along(rest.width, rest.height, sin, cos);
            RectF {
                y: rest.y + (rest.height - height) * 0.5,
                height,
                ..rest
            }
        }
    }
}

/// The angle a label style turns its tick labels by (#819): `None` when
/// they stay level.
pub(crate) fn turned_angle(ls: &LabelStyle) -> Option<f32> {
    ls.angle_degrees.filter(|a| *a != 0.0 && a.is_finite())
}

/// The screen box of a tick label turned by `angle` degrees from its level
/// placement `(origin, extents)` on `side` ([`turned_tick_label`]).
pub(crate) fn turned_tick_rect(
    side: &Side,
    (origin, extents): ((f32, f32), crate::text::TextExtents),
    angle: f32,
) -> RectF {
    match turned_tick_label(side, (origin, extents), Some(angle)) {
        Some((turned, (degrees, at))) => crate::layout::TitlePlacement {
            origin: turned,
            rotation_center: at,
            rotation_degrees: degrees,
        }
        .rect(extents),
        None => label_rect(origin, extents),
    }
}

/// Where a tick label turned by `angle` degrees (clockwise on screen,
/// #819) is drawn, from its level placement on `side`: its new baseline
/// origin and the point it turns about. The label turns about its end
/// nearest the tick (its middle height), and that point is moved so the
/// turned block reaches no closer to the axis than the level label did:
/// below an x axis a label turned up (`angle < 0`) ends at its tick and
/// one turned down starts there; a y axis' labels keep their end at the
/// tick. A y axis' label turned a quarter turn runs along its axis and
/// turns about its middle instead, so it stands centred on its tick
/// (#893). `None` for a level label.
pub(crate) fn turned_tick_label(
    side: &Side,
    (origin, extents): ((f32, f32), crate::text::TextExtents),
    angle: Option<f32>,
) -> Option<((f32, f32), (f32, (f32, f32)))> {
    let angle = angle.filter(|a| *a != 0.0 && a.is_finite())?;
    let (sin, cos) = angle.to_radians().sin_cos();
    let w = extents.width;
    let half = (extents.ascent + extents.descent) * 0.5;
    // The block's middle height, below the baseline on screen.
    let mid = (extents.descent - extents.ascent) * 0.5;
    let centre_x = origin.0 + w * 0.5;
    // The turn point and which end of the block it is (its start or end).
    let (at, end) = match side {
        Side::Bottom => (
            (centre_x, origin.1 - extents.ascent + half * cos.abs()),
            angle < 0.0,
        ),
        Side::Top => (
            (centre_x, origin.1 + extents.descent - half * cos.abs()),
            angle > 0.0,
        ),
        Side::Left => ((origin.0 + w - half * sin.abs(), origin.1 + mid), true),
        Side::Right => ((origin.0 + half * sin.abs(), origin.1 + mid), false),
    };
    // Parallel to a y axis (#893): centred on the tick. The turn point
    // above is then the block's centre, its far edge where the level
    // label's was.
    let along_axis = matches!(side, Side::Left | Side::Right) && cos.abs() < 1e-6;
    let local_x = if along_axis {
        w * 0.5
    } else if end {
        w
    } else {
        0.0
    };
    Some(((at.0 - local_x, at.1 - mid), (angle, at)))
}

/// [`visible_numeric_labels`] with each label's drawn box given by
/// `bounds(position, metrics)`: when two kept neighbours' boxes come closer
/// than half an em both across and along the screen, the labels are thinned
/// to every 2nd, 5th, 10th... label. A Cartesian axis' labels line up, so
/// this compares them along the axis; a polar ray's labels step along the
/// ray at any angle.
///
/// On an adaptive log axis ([`crate::tick::log_label_ladders`]) crowded
/// labels are first demoted to the next sparser ladder, {1..9} → {1, 2, 5}
/// → {1} × 10^k, as long as that keeps at least two labels; the stride then
/// thins the ladder that is left, every n-th decade on the decade ladder.
pub fn prune_numeric_labels(
    axis: &AxisOptions,
    measure: &dyn MeasureText,
    majors: &[f64],
    position: impl Fn(f64) -> (f32, f32),
    bounds: impl Fn((f32, f32), TextExtents) -> RectF,
) -> Vec<NumericTickLabel> {
    let ls = &axis.label_style;
    // The chosen ticks' labels (#772) are placed apart from the walk: they
    // are always kept, and the walked labels make way for them below.
    let mut extras: Vec<NumericTickLabel> = Vec::new();
    if !axis.extra_ticks.is_empty() {
        for &value in majors {
            let Some(tick) = super::extra_tick_at(axis, value) else {
                continue;
            };
            if tick.hides_label() {
                continue;
            }
            let (text, metrics) = match &tick.text {
                Some(text) => (
                    NumericTickText::Power(text.clone()),
                    measure.measure_rich(text),
                ),
                None => super::polar::tick_text(axis, value, measure),
            };
            let position = position(value);
            let bounds = bounds(position, metrics);
            if [bounds.x, bounds.y, bounds.width, bounds.height]
                .into_iter()
                .all(f32::is_finite)
            {
                extras.push(NumericTickLabel {
                    value,
                    position,
                    bounds,
                    text,
                });
            }
        }
    }
    let labels: Vec<_> = majors
        .iter()
        .filter(|&&value| super::extra_tick_at(axis, value).is_none())
        .filter_map(|&value| {
            // The one numeric label text (shown units with a unit, #273).
            let (text, metrics) = super::polar::tick_text(axis, value, measure);
            let position = position(value);
            let bounds = bounds(position, metrics);
            [bounds.x, bounds.y, bounds.width, bounds.height]
                .into_iter()
                .all(f32::is_finite)
                .then_some(NumericTickLabel {
                    value,
                    position,
                    bounds,
                    text,
                })
        })
        .collect();
    // The ladder the labels are demoted to; `None` keeps every label. The
    // ladder is the printed value's (#273).
    let on_ladder = |label: &NumericTickLabel, mask: u16| {
        crate::tick::ladder_multiple(
            crate::tick::shown_tick_value(axis, label.value),
            &axis.scale,
        )
        .is_some_and(|multiple| mask & (1 << multiple) != 0)
    };
    let kept = |ladder: Option<u16>, label: &NumericTickLabel| {
        ladder.is_none_or(|mask| on_ladder(label, mask))
    };
    let kept_bounds = |ladder: Option<u16>, index: usize| {
        labels
            .iter()
            .filter(|label| kept(ladder, *label))
            .nth(index)
            .map_or(labels[index].bounds, |label| label.bounds)
    };
    let mut ladder = None;
    for &mask in crate::tick::log_label_ladders(axis) {
        let count = labels
            .iter()
            .filter(|label| on_ladder(*label, mask))
            .count();
        if count < 2 {
            break;
        }
        ladder = Some(mask);
        if label_stride(count, ls.font_size, |index| kept_bounds(ladder, index)) == 1 {
            break;
        }
    }
    let stride = match ladder {
        None => label_stride(labels.len(), ls.font_size, |index| labels[index].bounds),
        Some(_) => label_stride(
            labels.iter().filter(|label| kept(ladder, *label)).count(),
            ls.font_size,
            |index| kept_bounds(ladder, index),
        ),
    };
    // On a broken linear axis (#200) the stride counts on the unbroken
    // walk, so each piece keeps the round multiples it would keep without
    // the cut, not a cadence carried over from the piece before.
    // Pieces with scales of their own (#205) walk grids of their own: the
    // stride counts the labels as drawn.
    let grid = (ladder.is_none()
        && axis.scale == crate::config::AxisScale::Linear
        && axis.categories.is_none()
        && crate::layout::BreakMap::cuts(axis).is_broken()
        && crate::tick::piece_ticks(axis).is_none())
    .then(|| {
        crate::tick::major_ticks(axis)
            .next()
            .map(|first| (first, effective_major_spacing(axis)))
    })
    .flatten()
    .filter(|&(_, spacing)| spacing.is_finite() && spacing > 0.0);
    // Steps of the shown grid the ticks were walked on (#273); a negative
    // unit walks it downward.
    let sign = axis
        .effective_unit()
        .map_or(1.0, |unit| unit.scale.signum());
    let grid_index = |index: usize, value: f64| {
        grid.and_then(|(first, spacing)| {
            let shown = |v: f64| crate::tick::shown_tick_value(axis, v);
            let k = sign * (shown(value) - shown(first)) / spacing;
            ((k - k.round()).abs() < 1e-6 && k >= -0.5).then(|| k.round() as usize)
        })
        .unwrap_or(index)
    };
    // On the unbroken walk the stride is tested on the labels it keeps,
    // which the cut leaves out of the list (#769): grid neighbours must
    // stand apart, and a pair that meets only across a cut keeps the
    // stride and loses the label after the cut instead, so one label
    // beside the gap goes rather than every other label of the axis.
    let stride = match grid {
        None => stride,
        Some(_) => grid_label_stride(
            labels.len(),
            ls.font_size,
            |index| grid_index(index, labels[index].value),
            |index| labels[index].bounds,
        ),
    };
    let gap = ls.font_size * 0.5;
    let on_stride =
        |index: usize, label: &NumericTickLabel| grid_index(index, label.value) % stride == 0;
    let mut walked: Vec<NumericTickLabel> = match grid {
        None => labels
            .into_iter()
            .filter(|label| kept(ladder, label))
            .enumerate()
            .filter_map(|(index, label)| on_stride(index, &label).then_some(label))
            .collect(),
        // The grid is only set without a ladder, so every label is kept
        // and `labels`' indices are the walk's.
        Some(_) => broken_walk(labels, gap, on_stride, |value| cut_piece(axis, value)),
    };
    if extras.is_empty() {
        return walked;
    }
    // A walked label that comes within the visual gap of a chosen tick's
    // label is left out; the chosen ones all stay, in value order with
    // the rest.
    let font = |label: &NumericTickLabel| match &label.text {
        NumericTickText::Power(text) => text.font_size,
        NumericTickText::Plain(_) => ls.font_size,
    };
    walked.retain(|label| {
        !extras
            .iter()
            .any(|extra| boxes_touch((&label.bounds, font(label)), (&extra.bounds, font(extra))))
    });
    walked.append(&mut extras);
    walked.sort_by(|a, b| a.value.total_cmp(&b.value));
    walked
}

/// The piece of a broken linear axis `value` lies in: how many of the
/// axis' cuts lie below it, at most [`crate::config::MAX_AXIS_BREAKS`].
fn cut_piece(axis: &AxisOptions, value: f64) -> usize {
    axis.breaks.as_ref().map_or(0, |breaks| {
        breaks
            .ranges
            .iter()
            .filter(|cut| value >= cut.from.max(cut.to))
            .count()
            .min(crate::config::MAX_AXIS_BREAKS)
    })
}

/// The labels a broken axis keeps on its unbroken walk (#769, #791):
/// those on the stride (`on_stride(index, label)`), and in a piece with
/// none on the stride its middle label, so that every piece is numbered.
/// Two kept neighbours that do not stand `gap` clear lose the label of the
/// piece (`piece(value)`) with more kept labels, the later one on a tie,
/// until every two neighbours stand clear.
fn broken_walk(
    labels: Vec<NumericTickLabel>,
    gap: f32,
    on_stride: impl Fn(usize, &NumericTickLabel) -> bool,
    piece: impl Fn(f64) -> usize,
) -> Vec<NumericTickLabel> {
    const PIECES: usize = crate::config::MAX_AXIS_BREAKS + 1;
    // Each piece's first and last label and whether one is on the stride.
    let mut first = [usize::MAX; PIECES];
    let mut last = [0usize; PIECES];
    let mut stride = [false; PIECES];
    for (index, label) in labels.iter().enumerate() {
        let p = piece(label.value);
        first[p] = first[p].min(index);
        last[p] = index;
        stride[p] |= on_stride(index, label);
    }
    let mut kept: Vec<NumericTickLabel> = labels
        .into_iter()
        .enumerate()
        .filter_map(|(index, label)| {
            let p = piece(label.value);
            let middle = !stride[p] && index == (first[p] + last[p]) / 2;
            (on_stride(index, &label) || middle).then_some(label)
        })
        .collect();
    let mut index = 1;
    while index < kept.len() {
        let (a, b) = (&kept[index - 1], &kept[index]);
        if boxes_clear(a.bounds, b.bounds, gap) {
            index += 1;
            continue;
        }
        let (pa, pb) = (piece(a.value), piece(b.value));
        let count = |p: usize| kept.iter().filter(|label| piece(label.value) == p).count();
        if pa != pb && count(pa) > count(pb) {
            kept.remove(index - 1);
            index = (index - 1).max(1);
        } else {
            kept.remove(index);
        }
    }
    kept
}

/// Whether boxes `a` and `b` stand `gap` clear of each other, either
/// across or along the screen.
fn boxes_clear(a: RectF, b: RectF, gap: f32) -> bool {
    let apart = |a: (f32, f32), b: (f32, f32)| b.0 >= a.1 + gap || a.0 >= b.1 + gap;
    apart((a.x, a.x + a.width), (b.x, b.x + b.width))
        || apart((a.y, a.y + a.height), (b.y, b.y + b.height))
}

/// The stride after `stride` in the 1, 2, 5, 10, 20, 50... progression:
/// regular multiples avoid alternating crowded and sparse labels.
fn next_stride(stride: usize) -> usize {
    let decade = 10usize.pow(stride.ilog10());
    match stride / decade {
        1 => 2 * decade,
        2 => 5 * decade,
        _ => 10 * decade,
    }
}

/// [`label_stride`] on a broken axis's unbroken walk (#769): of `count`
/// labels, the ones whose step on the walk (`step(index)`, ascending) is a
/// multiple of the stride are kept, and every two kept labels that are
/// neighbours on the walk, with every step between them drawn, keep half
/// an em of `font_size` clear. Two kept labels with a cut between them
/// are not tested: the caller drops the later one when they meet. A
/// stride that would keep no label is never chosen.
fn grid_label_stride(
    count: usize,
    font_size: f32,
    step: impl Fn(usize) -> usize,
    bounds: impl Fn(usize) -> RectF,
) -> usize {
    let gap = font_size * 0.5;
    let mut stride = 1;
    loop {
        // (index, step, box) of the previous kept label.
        let mut previous: Option<(usize, usize, RectF)> = None;
        let mut kept = 0usize;
        let fits = (0..count)
            .filter(|&index| step(index) % stride == 0)
            .all(|index| {
                kept += 1;
                let (k, b) = (step(index), bounds(index));
                // Neighbours on the walk with every step between them
                // drawn: no cut lies between.
                let fits = previous.is_none_or(|(i, j, a)| {
                    k.checked_sub(j) != Some(stride)
                        || index - i != stride
                        || boxes_clear(a, b, gap)
                });
                previous = Some((index, k, b));
                fits
            });
        if fits || kept <= 1 {
            return stride;
        }
        // A cut can take the walk's first step, so a coarser stride may
        // keep no label at all: stay at this one, whose meeting pairs the
        // caller thins, rather than leave the axis bare.
        let next = next_stride(stride);
        if !(0..count).any(|index| step(index) % next == 0) {
            return stride;
        }
        stride = next;
    }
}

/// The stride an axis keeps every `stride`-th of its `count` labels by:
/// the first of 1, 2, 5, 10, 20, 50... at which every kept label's box
/// (`bounds(index)`) stays half an em of `font_size` clear of the previous
/// kept one, either across or along the screen.
pub fn label_stride(count: usize, font_size: f32, bounds: impl Fn(usize) -> RectF) -> usize {
    // Half an em also scales with HiDPI/PNG export, unlike a fixed pixel gap.
    let gap = font_size * 0.5;
    let mut stride = 1;
    loop {
        let mut previous: Option<RectF> = None;
        let apart = |a: (f32, f32), b: (f32, f32)| b.0 >= a.1 + gap || a.0 >= b.1 + gap;
        let fits = (0..count).step_by(stride).all(|index| {
            let b = bounds(index);
            let fits = previous.is_none_or(|a| {
                apart((a.x, a.x + a.width), (b.x, b.x + b.width))
                    || apart((a.y, a.y + a.height), (b.y, b.y + b.height))
            });
            previous = Some(b);
            fits
        });
        if fits {
            return stride;
        }
        stride = next_stride(stride);
    }
}

/// How many rows `count` labels are staggered over (#205), and whether the
/// rows start again after an empty label: the fewest rows at which each
/// named label's box (`bounds(index)`) stays half an em of `font_size`
/// clear of the previous named label on its row, either across or along
/// the screen. Every row is checked, not only the first, so a long label
/// never overlaps a neighbour on its own row.
///
/// Rows are dealt by [`stagger_row`]. First they start again after every
/// empty label, so the same names of two groups stand on the same rows
/// (#898). When no row count fits that way, as when every second name is
/// empty and each run holds one name (#937), the rows are dealt over the
/// named labels alone, which fits at the latest with one label per row.
pub(crate) fn stagger_rows(
    count: usize,
    font_size: f32,
    named: impl Fn(usize) -> bool,
    bounds: impl Fn(usize) -> RectF,
) -> (usize, bool) {
    let gap = font_size * 0.5;
    let apart = |a: (f32, f32), b: (f32, f32)| b.0 >= a.1 + gap || a.0 >= b.1 + gap;
    let clear = |a: RectF, b: RectF| {
        apart((a.x, a.x + a.width), (b.x, b.x + b.width))
            || apart((a.y, a.y + a.height), (b.y, b.y + b.height))
    };
    // The last named label of each row, reused for every row count tried.
    let mut last: Vec<Option<usize>> = Vec::new();
    let mut fits = |rows: usize, restart: bool| {
        last.clear();
        last.resize(rows, None);
        let mut run = 0;
        (0..count).all(|index| {
            let Some(row) = stagger_row(&mut run, named(index), rows, restart) else {
                return true;
            };
            let fits = last[row].is_none_or(|before| clear(bounds(before), bounds(index)));
            last[row] = Some(index);
            fits
        })
    };
    let most = count.max(1);
    if let Some(rows) = (1..most).find(|&rows| fits(rows, true)) {
        return (rows, true);
    }
    (
        (1..most).find(|&rows| fits(rows, false)).unwrap_or(most),
        false,
    )
}

/// The row of the next label over `rows` staggered rows, `run` counting
/// the named labels dealt so far: an empty label (`named` false) has no
/// row. With `restart` it starts the count again (#898), so every run of
/// names (a group between blank categories) begins on the first row and
/// the same names of two groups stand on the same rows; without it the
/// rows go round the named labels alone (#937).
pub(crate) fn stagger_row(
    run: &mut usize,
    named: bool,
    rows: usize,
    restart: bool,
) -> Option<usize> {
    if !named {
        if restart {
            *run = 0;
        }
        return None;
    }
    let row = *run % rows.max(1);
    *run += 1;
    Some(row)
}

/// Every tick label of a categorical axis with its tick position, in draw
/// order: `categories[i].label` at category `i`, measured and placed like a
/// plain numeric label in the axis' label style. Every category is named
/// (#205): when neighbours crowd, the labels are staggered over the fewest
/// rows that keep each row clear (`stagger_rows`), each row
/// one label's extent (plus a quarter em) further from the axis, so the
/// labels of one row stay clear of each other. Only the categories centred
/// in the axis' [`AxisOptions::category_window`] are named. An empty label keeps its
/// slot and draws nothing. Each named label is measured once per call
/// (#450): its box goes into a scratch list the row count, the row step
/// and the walk read, dropped when the call returns.
pub fn each_category_tick_label(
    axis: &AxisOptions,
    categories: &[crate::config::Category],
    side: Side,
    measure: &dyn MeasureText,
    position: impl Fn(f64) -> (f32, f32),
    mut each: impl FnMut(TickText<'_>, (f32, f32)),
) {
    each_measured_category_tick_label(axis, categories, side, measure, position, |text, at, _| {
        each(text, at)
    });
}

/// [`each_category_tick_label`] with the extents each label was measured
/// with (#589): its own, and the tick row's ([`tick_row_extents`]), which
/// its origin is placed from. A walk that places or boxes the labels reads
/// them instead of measuring every label again.
pub(crate) fn each_measured_category_tick_label(
    axis: &AxisOptions,
    categories: &[crate::config::Category],
    side: Side,
    measure: &dyn MeasureText,
    position: impl Fn(f64) -> (f32, f32),
    each: impl FnMut(TickText<'_>, (f32, f32), MeasuredTick),
) {
    // Only the categories centred in the axis' window are named (#205).
    let (from, to) = axis.data_range();
    let first = (from.ceil().max(0.0) as usize).min(categories.len());
    let end = ((to.floor() + 1.0).max(0.0) as usize).min(categories.len());
    // A category's rich label (#203) is drawn, and measured, in place of
    // its plain one.
    // Slot `s` names the category the axis' order draws there (#648).
    let labels = || {
        (first..end)
            .filter_map(|slot| {
                categories
                    .get(axis.category_in_slot(slot))
                    .map(|c| (c, slot))
            })
            .map(|(category, index)| {
                let text = match &category.rich_label {
                    Some(rich) => TickText::Power(rich),
                    None => TickText::Plain(category.label.as_str()),
                };
                (text, index as f64)
            })
    };
    each_measured_staggered_label(axis, side, measure, position, labels, each);
}

/// Every segment name of a genomic axis (#645) with its position, at the
/// segment's midpoint, in drawing order, measured, placed and staggered as
/// [`each_measured_category_tick_label`] names categories: every drawn
/// segment whose midpoint lies in the axis' range is named.
#[cfg(feature = "genomic")]
pub(crate) fn each_measured_genomic_tick_label(
    axis: &AxisOptions,
    genomic: &crate::genomic::GenomicAxis,
    side: Side,
    measure: &dyn MeasureText,
    position: impl Fn(f64) -> (f32, f32),
    each: impl FnMut(TickText<'_>, (f32, f32), MeasuredTick),
) {
    let (from, to) = axis.data_range();
    let (low, high) = (from.min(to), from.max(to));
    let labels = || {
        genomic
            .labels()
            .filter(move |&(_, middle)| (low..=high).contains(&middle))
            .map(|(name, middle)| (TickText::Plain(name), middle))
    };
    each_measured_staggered_label(axis, side, measure, position, labels, each);
}

/// The labels `labels` hands out (each time it is called, the same labels
/// in the same order), measured and placed at their values like plain
/// numeric labels in the axis' label style, and staggered over the fewest
/// rows that keep each row clear (`stagger_rows`), each row one label's
/// extent (plus a quarter em) further from the axis. An empty label keeps
/// its slot and draws nothing. Each label is measured once per call
/// (#450): its box goes into a scratch list the row count, the row step
/// and the walk read, dropped when the call returns.
fn each_measured_staggered_label<'t, I>(
    axis: &AxisOptions,
    side: Side,
    measure: &dyn MeasureText,
    position: impl Fn(f64) -> (f32, f32),
    labels: impl Fn() -> I,
    mut each: impl FnMut(TickText<'_>, (f32, f32), MeasuredTick),
) where
    I: Iterator<Item = (TickText<'t>, f64)>,
{
    let ls = &axis.label_style;
    if !(ls.visible && ls.label_visible) {
        return;
    }
    let row = tick_row_extents(axis, measure);
    let placed = |(text, value): (TickText<'_>, f64)| {
        let position = position(value);
        let metrics = match &text {
            TickText::Plain(plain) => measure.measure_plain(plain, &ls.label_font, ls.font_size),
            TickText::Power(rich) => measure.measure_rich(rich),
        };
        let origin = label_origin(
            side.clone(),
            position,
            axis.major_tick_length,
            (ls.label_offset_x, ls.label_offset_y),
            metrics,
            row,
        );
        let empty = match &text {
            TickText::Plain(plain) => plain.is_empty(),
            TickText::Power(rich) => rich.segments.is_empty(),
        };
        let rest = label_rect(origin, metrics);
        // A turned label (#892) is staggered by the room turned
        // neighbours need, and a row steps by the turned block's depth.
        let (rows_box, depth) = match turned_angle(ls) {
            Some(angle) => {
                let drawn = turned_tick_rect(&side, (origin, metrics), angle);
                let depth = if matches!(side, Side::Top | Side::Bottom) {
                    drawn.height
                } else {
                    drawn.width
                };
                (turned_label_footprint(&side, rest, angle), depth)
            }
            None => (
                rest,
                if matches!(side, Side::Top | Side::Bottom) {
                    rest.height
                } else {
                    rest.width
                },
            ),
        };
        (empty, position, rows_box, depth, metrics)
    };
    // Each named label's box, measured once (#450): the row search
    // compares a label with the one `rows` on for every candidate row
    // count, which measured both again each time.
    let boxes: Vec<(bool, (f32, f32), RectF, f32, crate::text::TextExtents)> =
        labels().map(placed).collect();
    if boxes.is_empty() {
        return;
    }
    let (rows, restart) = stagger_rows(boxes.len(), ls.font_size, |k| !boxes[k].0, |k| boxes[k].2);
    // One row's step away from the axis: the largest extent across it.
    let step = if rows > 1 {
        boxes
            .iter()
            .map(|&(_, _, _, depth, _)| depth)
            .filter(|v| v.is_finite())
            .fold(0.0f32, f32::max)
            + ls.font_size * 0.25
    } else {
        0.0
    };
    let mut run = 0;
    for ((text, _), &(empty, position, bounds, _, extents)) in labels().zip(&boxes) {
        let finite = [bounds.x, bounds.y, bounds.width, bounds.height]
            .into_iter()
            .all(f32::is_finite);
        let slot = stagger_row(&mut run, !empty, rows, restart);
        if let (Some(slot), true) = (slot, finite) {
            let away = slot as f32 * step;
            let position = match side {
                Side::Bottom => (position.0, position.1 + away),
                Side::Top => (position.0, position.1 - away),
                Side::Left => (position.0 - away, position.1),
                Side::Right => (position.0 + away, position.1),
            };
            each(text, position, MeasuredTick { extents, row });
        }
    }
}

/// The extents one tick label was measured with: its own, and the tick
/// row's ([`tick_row_extents`]).
#[derive(Clone, Copy)]
pub(crate) struct MeasuredTick {
    pub extents: crate::text::TextExtents,
    pub row: crate::text::TextExtents,
}

impl MeasuredTick {
    /// Where the label at `tick_pos` is drawn, as [`tick_label_placement`]
    /// finds it from the same extents.
    pub(crate) fn placement(
        &self,
        tick_pos: (f32, f32),
        side: Side,
        axis: &AxisOptions,
    ) -> ((f32, f32), crate::text::TextExtents) {
        let ls: &LabelStyle = &axis.label_style;
        let origin = label_origin(
            side,
            tick_pos,
            axis.major_tick_length,
            (ls.label_offset_x, ls.label_offset_y),
            self.extents,
            self.row,
        );
        (origin, self.extents)
    }
}

#[derive(Debug, Clone)]
pub struct PlainTickLabel {
    pub value: f64,
    pub text: String,
}

/// The timestamp labels of `axis` on `side` that do not overlap: its
/// timestamp plan's labels (`plan`, the axis' [`timestamp_tick_plan`] in
/// this pass, #444), or without one each of `majors` formatted.
pub(crate) fn visible_timestamp_labels(
    axis: &AxisOptions,
    side: Side,
    plot: &RectF,
    measure: &dyn MeasureText,
    majors: &[f64],
    plan: Option<&crate::chrome::time::TimestampTickPlan>,
) -> Vec<PlainTickLabel> {
    let Some(cfg) = crate::chrome::time::timestamp_format(axis) else {
        return Vec::new();
    };
    let labels: Vec<PlainTickLabel> = if let Some(plan) = plan {
        // Each label at the value it is drawn at (a period's centre with
        // `period_labels`, #357); a period with no string draws nothing.
        plan.labels
            .iter()
            .filter(|tick| !tick.label.is_empty())
            .map(|tick| PlainTickLabel {
                value: tick.value,
                text: tick.label.clone(),
            })
            .collect()
    } else {
        majors
            .iter()
            .filter_map(|v| {
                crate::chrome::time::format_timestamp_numeric_tick(
                    *v,
                    cfg,
                    axis.min,
                    axis.max,
                    effective_major_spacing(axis),
                )
                .map(|text| PlainTickLabel { value: *v, text })
            })
            .collect()
    };

    prune_overlapping_plain_labels(axis, side, plot, measure, labels)
}

pub(crate) fn prune_overlapping_plain_labels(
    axis: &AxisOptions,
    side: Side,
    plot: &RectF,
    measure: &dyn MeasureText,
    labels: Vec<PlainTickLabel>,
) -> Vec<PlainTickLabel> {
    let mut intervals: Vec<(f32, f32, PlainTickLabel)> = labels
        .into_iter()
        .map(|label| {
            let pos = value_to_screen(label.value, axis, side.clone(), plot);
            let (start, end) =
                plain_tick_label_interval(&label.text, pos, side.clone(), axis, measure);
            (start, end, label)
        })
        .filter(|(start, end, _)| start.is_finite() && end.is_finite())
        .collect();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut out = Vec::new();
    let mut last_end = f32::NEG_INFINITY;
    for (start, end, label) in intervals {
        if start >= last_end + LABEL_COLLISION_GAP {
            last_end = end;
            out.push(label);
        }
    }
    out
}

pub(crate) fn plain_tick_label_interval(
    text: &str,
    tick_pos: (f32, f32),
    side: Side,
    axis: &AxisOptions,
    measure: &dyn MeasureText,
) -> (f32, f32) {
    let ls: &LabelStyle = &axis.label_style;
    let m = measure.measure_plain(text, &ls.label_font, ls.font_size);
    let (origin_x, origin_y) = label_origin(
        side.clone(),
        tick_pos,
        axis.major_tick_length,
        (ls.label_offset_x, ls.label_offset_y),
        m,
        tick_row_extents(axis, measure),
    );
    // A turned label (#819) takes the room turned neighbours need.
    let rest = label_rect((origin_x, origin_y), m);
    let span = match turned_angle(ls) {
        Some(angle) => turned_label_footprint(&side, rest, angle),
        None => rest,
    };
    match side {
        Side::Top | Side::Bottom => (span.x, span.x + span.width),
        Side::Left | Side::Right => (span.y, span.y + span.height),
    }
}

/// How far `axis`' tick labels reach above and below their shared
/// baseline (#357): the extents of [`crate::layout::TICK_ROW_REFERENCE`] in
/// the label face.
pub(crate) fn tick_row_extents(
    axis: &AxisOptions,
    measure: &dyn MeasureText,
) -> crate::text::TextExtents {
    let ls = &axis.label_style;
    measure.measure_plain(
        crate::layout::TICK_ROW_REFERENCE,
        &ls.label_font,
        ls.font_size,
    )
}

pub(crate) fn plain_seg(c: char) -> RichSegment {
    RichSegment::plain(c)
}

/// The text of one drawn tick label: plain, or a Power-format `RichText`
/// with its exponent.
pub enum TickText<'a> {
    Plain(&'a str),
    Power(&'a RichText),
}

/// Where a tick label at `tick_pos` is drawn: its baseline origin and its
/// glyph extents. The emits place the label there, so a label's pixels and
/// its selection and hit geometry come from one origin.
pub fn tick_label_placement(
    text: &TickText<'_>,
    tick_pos: (f32, f32),
    side: Side,
    axis: &AxisOptions,
    measure: &dyn MeasureText,
) -> ((f32, f32), crate::text::TextExtents) {
    let ls: &LabelStyle = &axis.label_style;
    let m = match text {
        TickText::Plain(text) => measure.measure_plain(text, &ls.label_font, ls.font_size),
        TickText::Power(rt) => measure.measure_rich(rt),
    };
    let origin = label_origin(
        side,
        tick_pos,
        axis.major_tick_length,
        (ls.label_offset_x, ls.label_offset_y),
        m,
        tick_row_extents(axis, measure),
    );
    (origin, m)
}

/// Place one tick label at its tick, moved by `offset` (the detached-axis
/// translation), above the data.
pub(crate) fn place_tick_text(
    text: &TickText<'_>,
    tick_pos: (f32, f32),
    side: Side,
    axis: &AxisOptions,
    measure: &dyn MeasureText,
    offset: (f32, f32),
    sink: &mut dyn Sink,
) {
    let placement = tick_label_placement(text, tick_pos, side.clone(), axis, measure);
    place_tick_text_at(text, placement, &side, axis, offset, sink);
}

/// [`place_tick_text`] of a label whose placement (its origin and extents,
/// [`tick_label_placement`]) the caller already has. A label style with an
/// angle turns the label at its tick ([`turned_tick_label`]).
pub(crate) fn place_tick_text_at(
    text: &TickText<'_>,
    (origin, extents): ((f32, f32), crate::text::TextExtents),
    side: &Side,
    axis: &AxisOptions,
    offset: (f32, f32),
    sink: &mut dyn Sink,
) {
    let ls: &LabelStyle = &axis.label_style;
    let (origin, rotation) = match turned_tick_label(side, (origin, extents), ls.angle_degrees) {
        Some((turned, (angle, at))) => (turned, Some((angle, (at.0 + offset.0, at.1 + offset.1)))),
        None => (origin, None),
    };
    let placed = PlacedText {
        text: match text {
            TickText::Plain(text) => TextRef::Plain {
                text,
                family: &ls.label_font,
                size: ls.font_size,
                color: ls.color,
            },
            TickText::Power(rt) => TextRef::Rich(rt),
        },
        origin: (origin.0 + offset.0, origin.1 + offset.1),
        extents,
        rotation,
        outline: None,
    };
    sink.text(Slot::Above, &placed);
}

/// The colourbar's tick labels along the strip `rect`
/// (`Element::ColorBarLabel`), moved by the bar axis' detached translation.
pub(crate) fn emit_colorbar_tick_labels(
    axis: &AxisOptions,
    side: Side,
    rect: &RectF,
    measure: &dyn MeasureText,
    sink: &mut dyn Sink,
) {
    let majors = major_tick_values(axis);
    let offset = axis_offset(side.clone(), axis.line_offset);
    each_colorbar_tick_label(axis, side.clone(), rect, measure, &majors, |text, pos| {
        place_tick_text(&text, pos, side.clone(), axis, measure, offset, sink);
    });
}

/// How far past the strip's outer edge on `side` the colourbar's tick
/// labels reach, in pixels: the outer edge of the farthest label, before the
/// detached-axis translation (the title is placed before it too). Zero when
/// no label is drawn. The title keeps clear of this reach (#259).
pub(crate) fn colorbar_labels_reach(
    axis: &AxisOptions,
    side: Side,
    rect: &RectF,
    measure: &dyn MeasureText,
) -> f32 {
    let majors = major_tick_values(axis);
    let mut reach = 0.0_f32;
    each_colorbar_tick_label(axis, side.clone(), rect, measure, &majors, |text, pos| {
        let (origin, m) = tick_label_placement(&text, pos, side.clone(), axis, measure);
        // A turned label (#819) reaches as far as its turned block does.
        let drawn = match turned_angle(&axis.label_style) {
            Some(angle) => turned_tick_rect(&side, (origin, m), angle),
            None => label_rect(origin, m),
        };
        let past = match side {
            Side::Right => drawn.x + drawn.width - (rect.x + rect.width),
            Side::Left => rect.x - drawn.x,
            Side::Bottom => drawn.y + drawn.height - (rect.y + rect.height),
            Side::Top => rect.y - drawn.y,
        };
        if past.is_finite() {
            reach = reach.max(past);
        }
    });
    reach
}

/// Every tick label the axis on `side` draws, with its tick position and
/// its placement ([`tick_label_placement`]: its origin and extents), in
/// draw order, before the detached-axis translation. `majors` and `plan`
/// are the axis' major ticks and timestamp plan in this pass (#444). A
/// categorical axis hands out the extents its walk measured (#589); every
/// other label is measured here, once.
pub(crate) fn each_placed_axis_tick_label(
    axis: &AxisOptions,
    side: Side,
    plot: &RectF,
    measure: &dyn MeasureText,
    majors: &[f64],
    plan: Option<&crate::chrome::time::TimestampTickPlan>,
    mut each: impl FnMut(TickText<'_>, (f32, f32), ((f32, f32), crate::text::TextExtents)),
) {
    let ls = &axis.label_style;
    if !(ls.visible && ls.label_visible) {
        return;
    }
    if let Some(categories) = &axis.categories {
        each_measured_category_tick_label(
            axis,
            categories,
            side.clone(),
            measure,
            |value| value_to_screen(value, axis, side.clone(), plot),
            |text, at, measured| each(text, at, measured.placement(at, side.clone(), axis)),
        );
        return;
    }
    // A genomic axis names its segments at their midpoints (#645); inside
    // one segment its positions are labelled as numbers are (#665).
    #[cfg(feature = "genomic")]
    if let Some(genomic) = &axis.genomic
        && crate::tick::genomic_position_grid(axis).is_none()
    {
        each_measured_genomic_tick_label(
            axis,
            genomic,
            side.clone(),
            measure,
            |value| value_to_screen(value, axis, side.clone(), plot),
            |text, at, measured| each(text, at, measured.placement(at, side.clone(), axis)),
        );
        return;
    }
    let mut each = |text: TickText<'_>, at: (f32, f32)| {
        let placement = tick_label_placement(&text, at, side.clone(), axis, measure);
        each(text, at, placement);
    };
    if let LabelFormat::Timestamp(_) = &ls.format
        && axis.genomic.is_none()
    {
        for label in visible_timestamp_labels(axis, side.clone(), plot, measure, majors, plan) {
            let pos = value_to_screen(label.value, axis, side.clone(), plot);
            each(TickText::Plain(&label.text), pos);
        }
    } else {
        for label in visible_numeric_labels(axis, side.clone(), measure, majors, |value| {
            value_to_screen(value, axis, side.clone(), plot)
        }) {
            each(label.text.as_tick_text(), label.position);
        }
    }
}

/// Every tick label the colourbar draws along the strip `rect`, with its
/// tick position, in draw order. Timestamps are not offered: a z value is a
/// magnitude, and the timestamp planner needs an axis pixel length and
/// collision pruning that belong to a time axis. `LabelFormat::Timestamp` on a
/// colourbar therefore formats through the numeric path rather than being
/// silently dropped.
pub fn each_colorbar_tick_label(
    axis: &AxisOptions,
    side: Side,
    rect: &RectF,
    measure: &dyn MeasureText,
    majors: &[f64],
    mut each: impl FnMut(TickText<'_>, (f32, f32)),
) {
    let ls = &axis.label_style;
    if !(ls.visible && ls.label_visible) {
        return;
    }
    for label in visible_numeric_labels(axis, side.clone(), measure, majors, |value| {
        point_on_rect_side(axis_fraction(value, axis, &side, rect), &side, rect)
    }) {
        each(label.text.as_tick_text(), label.position);
    }
}

/// The gap between the tick label band and a category group's bracket, and
/// between the bracket and its header, as a share of the tick label font
/// size, so a scaled config (an export at 2x) places them scaled.
const GROUP_GAP: f32 = 0.5;
/// How far a group bracket's ends turn toward the axis, and how far a
/// bracket stops short of its run's edges, as shares of the font size.
const GROUP_BRACKET_END: f32 = 0.33;
const GROUP_BRACKET_INSET: f32 = 0.15;

/// Place the category group headers of the categorical axis on `side`
/// (`Top` or `Bottom`) under `plot` (#203): past the tick label band, a
/// bracket along each run when it asks for one and the header centred on
/// the run, moved by the groups' offset. Nothing for an axis without groups
/// or without labels drawn.
pub(crate) fn emit_category_groups(
    axis: &AxisOptions,
    side: Side,
    plot: &RectF,
    measure: &dyn MeasureText,
    sink: &mut dyn crate::sink::Sink,
) {
    use crate::sink::{PlacedText, Slot, StrokeStyle, TextRef};
    let (Some(categories), Some(groups)) = (&axis.categories, &axis.category_groups) else {
        return;
    };
    let ls = &axis.label_style;
    if !(ls.visible && ls.label_visible) || !matches!(side, Side::Top | Side::Bottom) {
        return;
    }
    // The tick label band's far edge: the tallest drawn label past the
    // ticks.
    let mut band = 0.0f32;
    each_category_tick_label(
        axis,
        categories,
        side.clone(),
        measure,
        |value| value_to_screen(value, axis, side.clone(), plot),
        |text, position| {
            let metrics = match &text {
                TickText::Plain(plain) => {
                    measure.measure_plain(plain, &ls.label_font, ls.font_size)
                }
                TickText::Power(rich) => measure.measure_rich(rich),
            };
            // A staggered label (#205) lies its row's step further out.
            let edge = if side == Side::Bottom {
                plot.y + plot.height
            } else {
                plot.y
            };
            band = band.max(metrics.height() + (position.1 - edge).abs());
        },
    );
    let below = side == Side::Bottom;
    let edge = if below { plot.y + plot.height } else { plot.y };
    let gap = GROUP_GAP * ls.font_size;
    let inset = GROUP_BRACKET_INSET * ls.font_size;
    let reach = axis.major_tick_length.max(0.0) + band + gap;
    let [ox, oy] = groups.offset;
    let bracket_y = if below { edge + reach } else { edge - reach } + oy;
    let end = GROUP_BRACKET_END * ls.font_size;
    let toward = if below { -end } else { end };
    let index = |id: &str| categories.iter().position(|c| c.id == id);
    for group in &groups.groups {
        let (Some(first), Some(last)) = (index(&group.first), index(&group.last)) else {
            continue;
        };
        let x = |v: f64| value_to_screen(v, axis, side.clone(), plot).0;
        // The run's slots inside the axis' window (#205): a run outside it
        // draws nothing, one across its edge is cut there.
        let (from, to) = axis.data_range();
        let (lo, hi) = ((first as f64 - 0.5).max(from), (last as f64 + 0.5).min(to));
        if lo >= hi {
            continue;
        }
        let (a, b) = (x(lo), x(hi));
        let (x0, x1) = (a.min(b) + inset + ox, a.max(b) - inset + ox);
        if !(x0.is_finite() && x1.is_finite() && bracket_y.is_finite()) {
            continue;
        }
        if group.bracket {
            // In the header's colour: the bracket is part of the header.
            let style = StrokeStyle {
                width: axis.line_width.max(1.0),
                color: group.label.color,
                dash: &[],
                tag: "category_group",
            };
            sink.stroke(Slot::Above, [x0, bracket_y], [x1, bracket_y], &style);
            sink.stroke(
                Slot::Above,
                [x0, bracket_y],
                [x0, bracket_y + toward],
                &style,
            );
            sink.stroke(
                Slot::Above,
                [x1, bracket_y],
                [x1, bracket_y + toward],
                &style,
            );
        }
        let extents = measure.measure_rich(&group.label);
        let baseline = if below {
            bracket_y + gap + extents.ascent
        } else {
            bracket_y - gap - extents.descent
        };
        sink.text(
            Slot::Above,
            &PlacedText {
                text: TextRef::Rich(&group.label),
                origin: ((x0 + x1) / 2.0 - extents.width / 2.0, baseline),
                extents,
                rotation: None,
                outline: None,
            },
        );
    }
}

#[cfg(test)]
mod category_stagger_tests {
    use super::*;
    use crate::text::{MeasureText, TextExtents};

    struct Wide;
    impl MeasureText for Wide {
        fn measure_plain(&self, text: &str, _font: &str, size: f32) -> TextExtents {
            TextExtents {
                width: text.chars().count() as f32 * size * 0.6,
                ascent: size * 0.8,
                descent: size * 0.2,
            }
        }
        fn measure_rich(&self, _text: &crate::text::RichText) -> TextExtents {
            TextExtents {
                width: 10.0,
                ascent: 8.0,
                descent: 2.0,
            }
        }
    }

    /// [`Wide`], counting the measures of category labels (`Category …`).
    struct Counting(std::cell::Cell<usize>);
    impl MeasureText for Counting {
        fn measure_plain(&self, text: &str, font: &str, size: f32) -> TextExtents {
            if text.starts_with("Category") {
                self.0.set(self.0.get() + 1);
            }
            Wide.measure_plain(text, font, size)
        }
        fn measure_rich(&self, text: &crate::text::RichText) -> TextExtents {
            Wide.measure_rich(text)
        }
    }

    struct Nothing;
    impl crate::sink::Sink for Nothing {
        fn text(&mut self, _: crate::sink::Slot, _: &crate::sink::PlacedText<'_>) {}
        fn stroke(
            &mut self,
            _: crate::sink::Slot,
            _: [f32; 2],
            _: [f32; 2],
            _: &crate::sink::StrokeStyle<'_>,
        ) {
        }
        fn rect(
            &mut self,
            _: crate::sink::Slot,
            _: RectF,
            _: Option<crate::color::Color>,
            _: Option<crate::sink::Border<'_>>,
        ) {
        }
        fn triangle(&mut self, _: crate::sink::Slot, _: [[f32; 2]; 3], _: crate::color::Color) {}
        fn path(
            &mut self,
            _: crate::sink::Slot,
            _: &[crate::sink::PathSegment],
            _: &crate::sink::StrokeStyle<'_>,
        ) {
        }
        fn polygon(
            &mut self,
            _: crate::sink::Slot,
            _: &[[f32; 2]],
            _: Option<crate::color::Color>,
            _: Option<&crate::sink::StrokeStyle<'_>>,
        ) {
        }
        fn ramp(&mut self, _: crate::sink::Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
    }

    /// #450, #589: placing a crowded categorical axis measures each label
    /// once, at 5 000 and 50 000 categories: the staggered rows are
    /// searched on boxes measured once, and the placement reads the same
    /// extents. Its own labels (the bottom axis) and the corner a numeric
    /// left axis yields to (which walks the bottom labels again) are each
    /// one placement.
    #[test]
    fn a_crowded_axis_measures_each_label_a_constant_number_of_times() {
        let plot = RectF {
            x: 60.0,
            y: 20.0,
            width: 1200.0,
            height: 600.0,
        };
        for n in [5_000usize, 50_000] {
            let config = crate::defaults::config();
            let mut bottom = config.bottom_x.clone();
            bottom.categories = Some(
                (0..n)
                    .map(|i| crate::config::Category::new(format!("c{i}"), format!("Category {i}")))
                    .collect(),
            );
            let left = config.left_y.clone();
            let measure = Counting(std::cell::Cell::new(0));
            crate::chrome::line::emit_axis_tick_labels_clear_of(
                &bottom,
                Side::Bottom,
                &plot,
                &crate::chrome::line::LabelClearance::LONE,
                None,
                &measure,
                &mut Nothing,
            );
            let own = measure.0.replace(0);
            let corner = crate::chrome::line::CornerAxis {
                axis: &bottom,
                side: &Side::Bottom,
                cross: None,
                plan: None,
            };
            crate::chrome::line::emit_axis_tick_labels_clear_of(
                &left,
                Side::Left,
                &plot,
                &crate::chrome::line::LabelClearance {
                    cross: None,
                    scale: 1.0,
                    corners: [Some(corner), None],
                },
                None,
                &measure,
                &mut Nothing,
            );
            let across = measure.0.get();
            // One measure per label (#589): the row search, the placement
            // and the resting box read the extents measured once. Before,
            // each walk measured every label twice.
            assert_eq!(own, n, "{n} categories: measures of the labels");
            assert_eq!(across, n, "{n} categories: measures across");
        }
    }

    // #205: a category window names only the categories centred in it,
    // places them by the window, and clips a group header to it.
    /// Slot `s` of an ordered axis names `categories[order[s]]` (#648).
    #[test]
    fn an_ordered_axis_names_the_category_in_each_slot() {
        let mut axis = crate::defaults::config().bottom_x;
        axis.categories = Some(
            (0..3)
                .map(|i| crate::config::Category::new(format!("c{i}"), format!("C{i}")))
                .collect(),
        );
        axis.category_order = Some(vec![2, 0, 1].into());
        let plot = RectF {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
        };
        let categories = axis.categories.clone().unwrap();
        let mut names = Vec::new();
        each_category_tick_label(
            &axis,
            &categories,
            Side::Bottom,
            &Wide,
            |v| value_to_screen(v, &axis, Side::Bottom, &plot),
            |text, position| {
                if let TickText::Plain(text) = text {
                    names.push((text.to_owned(), position.0.round()));
                }
            },
        );
        assert_eq!(
            names,
            [
                ("C2".to_owned(), 50.0),
                ("C0".to_owned(), 150.0),
                ("C1".to_owned(), 250.0)
            ]
        );
    }

    #[test]
    fn a_category_window_names_only_its_slots() {
        let mut axis = crate::defaults::config().bottom_x;
        axis.categories = Some(
            (0..8)
                .map(|i| crate::config::Category::new(format!("c{i}"), format!("{i}")))
                .collect(),
        );
        axis.category_window = Some([1.5, 4.5]);
        assert_eq!(axis.data_range(), (1.5, 4.5));
        let plot = RectF {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
        };
        let categories = axis.categories.clone().unwrap();
        let mut xs = Vec::new();
        each_category_tick_label(
            &axis,
            &categories,
            Side::Bottom,
            &Wide,
            |v| value_to_screen(v, &axis, Side::Bottom, &plot),
            |_, position| xs.push(position.0.round()),
        );
        assert_eq!(xs, [50.0, 150.0, 250.0], "categories 2, 3 and 4");
        // A window past every category names none.
        axis.category_window = Some([8.5, 9.5]);
        let mut n = 0;
        each_category_tick_label(
            &axis,
            &categories,
            Side::Bottom,
            &Wide,
            |v| value_to_screen(v, &axis, Side::Bottom, &plot),
            |_, _| n += 1,
        );
        assert_eq!(n, 0);
        // Validation: finite bounds, from < to.
        let mut config = crate::defaults::config();
        config.bottom_x = axis.clone();
        config.bottom_x.category_window = Some([2.0, 2.0]);
        assert!(config.validate_chart().is_err());
        config.bottom_x.category_window = Some([0.5, f64::NAN]);
        assert!(config.validate_chart().is_err());
        config.bottom_x.category_window = Some([0.5, 2.5]);
        assert_eq!(config.validate_chart(), Ok(()));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_category_window_serializes_only_when_set() {
        let mut axis = crate::defaults::config().bottom_x;
        let json = serde_json::to_string(&axis).unwrap();
        assert!(!json.contains("category_window"));
        axis.category_window = Some([0.5, 2.5]);
        let json = serde_json::to_string(&axis).unwrap();
        assert!(json.contains("\"category_window\":[0.5,2.5]"), "{json}");
        let back: crate::config::AxisOptions = serde_json::from_str(&json).unwrap();
        assert_eq!(back.category_window, Some([0.5, 2.5]));
    }

    // #205: forty long names on a 400 px axis are all drawn, staggered
    // over rows, and no two of one row overlap.
    #[test]
    fn crowded_categories_stagger_and_keep_every_name() {
        let mut axis = crate::defaults::config().bottom_x;
        axis.categories = Some(
            (0..40)
                .map(|i| crate::config::Category::new(format!("c{i}"), format!("name {i:02}")))
                .collect(),
        );
        let plot = RectF {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 300.0,
        };
        let categories = axis.categories.clone().unwrap();
        let mut drawn: Vec<(usize, (f32, f32))> = Vec::new();
        let mut n = 0;
        each_category_tick_label(
            &axis,
            &categories,
            Side::Bottom,
            &Wide,
            |v| value_to_screen(v, &axis, Side::Bottom, &plot),
            |_, position| {
                drawn.push((n, position));
                n += 1;
            },
        );
        assert_eq!(drawn.len(), 40, "every category is named");
        let rows: Vec<f32> = {
            let mut ys: Vec<f32> = drawn.iter().map(|(_, p)| p.1).collect();
            ys.sort_by(f32::total_cmp);
            ys.dedup();
            ys
        };
        assert!(rows.len() > 1, "crowded labels take more than one row");
        let width = Wide
            .measure_plain("name 00", "", axis.label_style.font_size)
            .width;
        for row in rows {
            let xs: Vec<f32> = drawn
                .iter()
                .filter(|(_, p)| p.1 == row)
                .map(|(_, p)| p.0)
                .collect();
            for pair in xs.windows(2) {
                assert!(pair[1] - pair[0] >= width, "{pair:?} overlap on row {row}");
            }
        }
    }
}
