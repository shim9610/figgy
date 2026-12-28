//! Genomic coordinate axes (#645): an axis made of named segments
//! (chromosomes, contigs, scaffolds) laid end to end, each with its own
//! length in base pairs.
//!
//! The host gives the segment table as configuration
//! ([`AxisOptions::genomic`](crate::config::AxisOptions::genomic)) and, per
//! series, a segment column next to each position column
//! ([`SeriesConfig::x_segment_column`](crate::data_config::SeriesConfig::x_segment_column)):
//! the form genomics data already has (VCF `CHROM`/`POS`, BED, GWAS
//! `CHR`/`BP`), so the host builds no derived array.
//!
//! The renderer places row `i` at the drawn genome coordinate
//! `G = start(segment[i]) + position[i]`, where [`GenomicAxis::starts`]
//! walks the segments in drawing order with one gap after each. This is
//! projection (CLAUDE.md rule 1): it decides where given data is drawn,
//! and changes no value. The axis' `min` and `max` are values of `G`; a
//! linear axis is linear in `G`, and a polar chart's angle axis winds `G`
//! once round the circle, the closing gap included.
//!
//! No table of starts is kept on the CPU: every reader walks the
//! configuration ([`GenomicAxis::starts`]), an `O(segments)` pass, at
//! layout or hover time and never per frame. The renderer writes the
//! starts once into GPU memory on a genomic edit (rule 2).

use std::sync::Arc;

/// One segment of a genomic axis: a chromosome, contig or scaffold.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct GenomicSegment {
    /// The name the axis labels the segment with, such as `chr1`.
    pub name: String,
    /// The segment's length in base pairs: finite and positive.
    pub length: f64,
}

impl GenomicSegment {
    /// The segment `name`, `length` base pairs long.
    pub fn new(name: impl Into<String>, length: f64) -> Self {
        Self {
            name: name.into(),
            length,
        }
    }
}

/// The segment table of a genomic axis ([`crate::config::AxisOptions::genomic`]).
///
/// A segment column names segments by their index in [`Self::segments`].
/// The table is shared storage, like a categorical axis' list (#442):
/// linked charts and stacked tracks share one allocation, and the renderer
/// tells an unchanged table by its allocation (`Arc::ptr_eq`). It holds any
/// number of segments (rule 10): a draft assembly's 100 000 contigs are one
/// `Arc` of 100 000 entries.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct GenomicAxis {
    /// Every segment the data may name, by index.
    pub segments: Arc<[GenomicSegment]>,
    /// The drawing order as indices into [`Self::segments`], each at most
    /// once. A segment left out is hidden: rows on it are not drawn, and a
    /// line breaks there. `None` (omitted from JSON) draws every segment in
    /// table order. Reordering or hiding a segment re-uploads no column.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub order: Option<Arc<[u32]>>,
    /// The space after each drawn segment, as a fraction of the drawn
    /// segments' total length shared equally among them, in `0..1`. A
    /// fraction, not pixels, so a linear and a circular axis read alike and
    /// the 2x export is the 1x layout doubled. Default 0.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "is_zero_fraction")
    )]
    pub gap_fraction: f64,
    /// Stacked rows (#668): each row draws its own segments, in its own
    /// order, from the axis' start, one row above the next. A row's
    /// segments are indices into [`Self::segments`], each in at most one
    /// row; a segment in no row is hidden. The rows replace
    /// [`Self::order`], which must then be `None`, and share one gap (the
    /// gap fraction of every row's segments together) and, unless
    /// [`Self::row_scale`] fills them, one scale, so a base pair is as
    /// wide in every row. Row `r` is drawn at the
    /// value `r` of the y axis: its axis runs at `y = r` with its
    /// segments' names or positions, and a row is named by the y axis'
    /// label there. Only `bottom_x` of a rectangular chart takes rows.
    /// `None` (omitted from JSON) draws one row, as before.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub rows: Option<Arc<[GenomicRow]>>,
    /// A compressed display (#670): the kept intervals are drawn at full
    /// scale and every span of their segment between them (and before the
    /// first, after the last) narrowed to one small width, as a sashimi
    /// plot draws a gene with its introns squeezed. A segment with no kept
    /// interval is drawn at full scale. Projection only (rule 1): data
    /// keeps its base pairs, which picks, hover and tick labels report.
    /// `None` (omitted from JSON) draws every base pair alike.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub compress: Option<GenomicCompression>,
    /// How the rows of a stacked axis share the width (#668):
    /// [`GenomicRowScale::Shared`] (the default, omitted from JSON) draws a
    /// base pair as wide in every row, [`GenomicRowScale::Fill`] stretches
    /// each row to the widest row's extent. No effect without
    /// [`Self::rows`]; a filled stacked axis takes no compression.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "GenomicRowScale::is_shared")
    )]
    pub row_scale: GenomicRowScale,
    /// The stretch of a row axis ([`Self::row_axis`]) of a filled stacked
    /// axis: every drawn length and gap times this. `None` elsewhere.
    #[cfg_attr(feature = "serde", serde(skip))]
    stretch: Option<f64>,
}

/// How the rows of a stacked genomic axis share its width
/// ([`GenomicAxis::row_scale`], #668).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum GenomicRowScale {
    /// One scale for every row, each left aligned: a base pair is as wide
    /// in every row, so a short genome draws short.
    #[default]
    Shared,
    /// Each row stretched to the widest row's extent, gaps included, so
    /// every genome spans the axis. A row's base pairs are then wider than
    /// another's; picks, hover and tick labels still report base pairs.
    Fill,
}

impl GenomicRowScale {
    #[cfg(feature = "serde")]
    fn is_shared(&self) -> bool {
        *self == Self::Shared
    }
}

/// One interval a compressed genomic axis keeps at full scale
/// ([`GenomicCompression::keep`], #670), such as an exon.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct GenomicInterval {
    /// The segment, an index into [`GenomicAxis::segments`].
    pub segment: u32,
    /// The interval's first base pair in its segment.
    pub start: f64,
    /// Its end, past `start` and at most the segment's length.
    pub end: f64,
}

impl GenomicInterval {
    /// `start..end` of segment `segment`.
    pub fn new(segment: u32, start: f64, end: f64) -> Self {
        Self {
            segment,
            start,
            end,
        }
    }
}

/// The compression of a genomic axis ([`GenomicAxis::compress`], #670).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct GenomicCompression {
    /// The intervals drawn at full scale, sorted by segment and then by
    /// start, none overlapping another. Shared storage, as the segment
    /// table; any number of them (rule 10).
    pub keep: Arc<[GenomicInterval]>,
    /// The width every squeezed span is drawn at, as a fraction of the
    /// kept intervals' total length, in `0..1`; a span shorter than that
    /// keeps its own length.
    pub squeezed_fraction: f64,
}

impl GenomicCompression {
    /// Keeps `keep` at full scale, squeezing the rest to 2% of their
    /// length each.
    pub fn new(keep: impl Into<Arc<[GenomicInterval]>>) -> Self {
        Self {
            keep: keep.into(),
            squeezed_fraction: 0.02,
        }
    }

    /// Sets [`Self::squeezed_fraction`], for chained construction.
    pub fn with_squeezed_fraction(mut self, squeezed_fraction: f64) -> Self {
        self.squeezed_fraction = squeezed_fraction;
        self
    }

    /// The drawn width of a squeezed span: the fraction of the kept
    /// intervals' total length.
    pub fn squeezed_width(&self) -> f64 {
        self.squeezed_fraction * self.keep.iter().map(|k| k.end - k.start).sum::<f64>()
    }

    /// The kept intervals of segment `segment`, a run of [`Self::keep`]
    /// found by binary search.
    pub fn of_segment(&self, segment: u32) -> &[GenomicInterval] {
        let from = self.keep.partition_point(|k| k.segment < segment);
        let to = self.keep.partition_point(|k| k.segment <= segment);
        &self.keep[from..to]
    }
}

/// A squeezed span `length` long, drawn `width` wide at most.
fn squeezed(length: f64, width: f64) -> f64 {
    length.min(width).max(0.0)
}

/// The drawn length of a segment `length` long whose kept intervals are
/// `kept` ([`GenomicCompression::of_segment`], not empty), each squeezed
/// span at most `width`.
fn compressed_length(kept: &[GenomicInterval], length: f64, width: f64) -> f64 {
    let mut at = 0.0f64;
    let mut drawn = 0.0f64;
    for k in kept {
        drawn += squeezed(k.start - at, width) + (k.end - k.start);
        at = k.end;
    }
    drawn + squeezed(length - at, width)
}

/// Where `position` of a segment `length` long is drawn in it, given its
/// kept intervals `kept` (not empty): kept base pairs one to one, each
/// squeezed span linearly into its width.
fn compress_in(kept: &[GenomicInterval], length: f64, width: f64, position: f64) -> f64 {
    let mut at = 0.0f64;
    let mut drawn = 0.0f64;
    for k in kept {
        let gap = k.start - at;
        let w = squeezed(gap, width);
        if position < k.start {
            return drawn
                + if gap > 0.0 {
                    (position - at) * w / gap
                } else {
                    0.0
                };
        }
        drawn += w;
        if position <= k.end {
            return drawn + (position - k.start);
        }
        drawn += k.end - k.start;
        at = k.end;
    }
    let gap = length - at;
    let w = squeezed(gap, width);
    drawn
        + if gap > 0.0 {
            (position - at) * w / gap
        } else {
            position - at
        }
}

/// The inverse of [`compress_in`]: the position drawn at `drawn` in the
/// segment.
fn expand_in(kept: &[GenomicInterval], length: f64, width: f64, drawn: f64) -> f64 {
    let mut at = 0.0f64;
    let mut placed = 0.0f64;
    for k in kept {
        let gap = k.start - at;
        let w = squeezed(gap, width);
        if drawn < placed + w {
            return at
                + if w > 0.0 {
                    (drawn - placed) * gap / w
                } else {
                    0.0
                };
        }
        placed += w;
        if drawn <= placed + (k.end - k.start) {
            return k.start + (drawn - placed);
        }
        placed += k.end - k.start;
        at = k.end;
    }
    let gap = length - at;
    let w = squeezed(gap, width);
    at + if w > 0.0 {
        (drawn - placed) * gap / w
    } else {
        drawn - placed
    }
}

/// One row of a stacked genomic axis ([`GenomicAxis::rows`], #668): a
/// genome or an assembly, its name and the segments it draws, in order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct GenomicRow {
    /// The row's name, which the y axis labels it with, such as a genome.
    pub name: String,
    /// The segments the row draws, as indices into
    /// [`GenomicAxis::segments`], in drawing order.
    pub segments: Arc<[u32]>,
}

impl GenomicRow {
    /// The row `name`, drawing `segments` in that order.
    pub fn new(name: impl Into<String>, segments: impl Into<Arc<[u32]>>) -> Self {
        Self {
            name: name.into(),
            segments: segments.into(),
        }
    }
}

#[cfg(feature = "serde")]
fn is_zero_fraction(value: &f64) -> bool {
    *value == 0.0
}

/// One drawn segment of a [`GenomicAxis`], in drawing order
/// ([`GenomicAxis::starts`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnSegment {
    /// The segment's index in [`GenomicAxis::segments`].
    pub index: u32,
    /// Where the segment starts, as a value of the drawn genome coordinate.
    pub start: f64,
    /// The segment's drawn length: its length in base pairs, or its
    /// compressed length on a compressed axis (#670).
    pub length: f64,
}

impl DrawnSegment {
    /// Where the segment ends, as a value of the drawn genome coordinate.
    pub fn end(&self) -> f64 {
        self.start + self.length
    }
}

/// The scalars of a genomic axis' drawn layout ([`GenomicAxis::layout`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GenomicLayout {
    /// How many segments are drawn.
    pub count: usize,
    /// The drawn segments' total length in base pairs.
    pub total: f64,
    /// The gap after each drawn segment, in base pairs.
    pub gap: f64,
}

impl GenomicLayout {
    /// The drawn genome coordinate's whole extent, every gap included: one
    /// full turn of a circular axis.
    pub fn extent(&self) -> f64 {
        self.total + self.gap * self.count as f64
    }
}

/// Why a [`GenomicAxis`] is refused ([`GenomicAxis::validate`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenomicAxisError {
    /// The table holds no segment, or the order draws none.
    Empty,
    /// A segment's length is not finite and positive.
    SegmentLength,
    /// The order names an index past the table, or one index twice.
    Order,
    /// The gap fraction is not in `0..1`.
    GapFraction,
    /// A kept interval out of order, overlapping another, past its
    /// segment or empty, no kept interval, or a squeezed fraction not in
    /// `0..1`.
    Compress,
    /// Rows with an order too, an empty row, a row that names an index
    /// past the table or a segment another row names, or filled rows
    /// ([`GenomicRowScale::Fill`]) on a compressed axis.
    Rows,
}

impl GenomicAxis {
    /// The axis over `segments`, every one drawn in table order with no
    /// gap.
    pub fn new(segments: impl Into<Arc<[GenomicSegment]>>) -> Self {
        Self {
            segments: segments.into(),
            order: None,
            gap_fraction: 0.0,
            rows: None,
            compress: None,
            row_scale: GenomicRowScale::Shared,
            stretch: None,
        }
    }

    /// Sets [`Self::order`], for chained construction.
    pub fn with_order(mut self, order: Option<Arc<[u32]>>) -> Self {
        self.order = order;
        self
    }

    /// Sets [`Self::gap_fraction`], for chained construction.
    pub fn with_gap_fraction(mut self, gap_fraction: f64) -> Self {
        self.gap_fraction = gap_fraction;
        self
    }

    /// Sets [`Self::row_scale`], for chained construction.
    pub fn with_row_scale(mut self, row_scale: GenomicRowScale) -> Self {
        self.row_scale = row_scale;
        self
    }

    /// Sets [`Self::compress`], for chained construction.
    pub fn with_compress(mut self, compress: Option<GenomicCompression>) -> Self {
        self.compress = compress;
        self
    }

    /// Where `position` of segment `index` is drawn from the segment's
    /// start: `position` itself unless the segment is compressed (#670)
    /// or its row stretched ([`GenomicRowScale::Fill`], #668).
    pub fn compress_position(&self, index: u32, position: f64) -> f64 {
        let drawn = match self.compressed(index) {
            Some((kept, width)) => compress_in(kept, self.raw_length(index), width, position),
            None => position,
        };
        drawn * self.stretch_of(index)
    }

    /// The position of segment `index` drawn at `drawn` from its start:
    /// the inverse of [`Self::compress_position`].
    pub fn expand_position(&self, index: u32, drawn: f64) -> f64 {
        let drawn = drawn / self.stretch_of(index);
        match self.compressed(index) {
            Some((kept, width)) => expand_in(kept, self.raw_length(index), width, drawn),
            None => drawn,
        }
    }

    /// The middle of every squeezed span of a compressed axis (#670), as
    /// a drawn genome coordinate, in drawing order: where the axis line
    /// draws its break marks. A span that holds no base pair (a kept
    /// interval at a segment's end, or two that meet) has none. Walks the
    /// configuration; nothing is stored.
    pub fn each_squeezed_span(&self, mut each: impl FnMut(f64)) {
        if self.compress.is_none() {
            return;
        }
        for drawn in self.starts() {
            let Some((kept, _)) = self.compressed(drawn.index) else {
                continue;
            };
            let length = self.raw_length(drawn.index);
            let mut at = 0.0f64;
            let ends = kept
                .iter()
                .map(|k| (k.start, k.end))
                .chain(std::iter::once((length, length)));
            for (start, end) in ends {
                if start > at {
                    let mid = 0.5 * (at + start);
                    each(drawn.start + self.compress_position(drawn.index, mid));
                }
                at = end;
            }
        }
    }

    /// Whether the rows of a stacked axis are stretched to one width
    /// ([`GenomicRowScale::Fill`] with [`Self::rows`], #668): the renderer
    /// then places their positions through per segment scales.
    pub fn fills_rows(&self) -> bool {
        self.rows.is_some() && self.row_scale == GenomicRowScale::Fill
    }

    /// The extent of a stacked axis' widest row, its gaps included.
    fn widest_row(&self, gap: f64) -> f64 {
        self.rows.as_deref().map_or(0.0, |rows| {
            rows.iter()
                .map(|row| self.row_extent(row, gap))
                .fold(0.0f64, f64::max)
        })
    }

    /// The extent of `row`, one gap after each of its segments.
    fn row_extent(&self, row: &GenomicRow, gap: f64) -> f64 {
        row.segments
            .iter()
            .map(|&index| self.length_of(index) + gap)
            .sum()
    }

    /// The stretch of `row` on a filled stacked axis, 1 otherwise: its
    /// segments and the gaps between them stretched so that its last
    /// segment ends where the widest row's does.
    fn row_stretch(&self, row: &GenomicRow, gap: f64, widest: f64) -> f64 {
        let drawn = self.row_extent(row, gap) - gap;
        if self.fills_rows() && drawn > 0.0 {
            (widest - gap) / drawn
        } else {
            1.0
        }
    }

    /// The stretch segment `index` is drawn with: its row's on a filled
    /// stacked axis (one pass over the rows), the row axis' own, else 1.
    fn stretch_of(&self, index: u32) -> f64 {
        if let Some(stretch) = self.stretch {
            return stretch;
        }
        if !self.fills_rows() {
            return 1.0;
        }
        let gap = self.layout().gap;
        let widest = self.widest_row(gap);
        self.rows
            .as_deref()
            .and_then(|rows| rows.iter().find(|row| row.segments.contains(&index)))
            .map_or(1.0, |row| self.row_stretch(row, gap, widest))
    }

    /// The stretch of each segment by index on a filled stacked axis
    /// (#668), written through `emit(index, stretch)` in index order for
    /// every drawn segment whose row is stretched; nothing otherwise.
    /// `stretches` is scratch the caller lends, one entry per segment.
    pub fn each_row_stretch(&self, stretches: &mut [f64], mut emit: impl FnMut(u32, f64)) {
        if !self.fills_rows() || stretches.len() != self.segments.len() {
            return;
        }
        stretches.fill(1.0);
        let gap = self.layout().gap;
        let widest = self.widest_row(gap);
        for row in self.rows.as_deref().unwrap_or_default() {
            let stretch = self.row_stretch(row, gap, widest);
            for &index in row.segments.iter() {
                if let Some(slot) = stretches.get_mut(index as usize) {
                    *slot = stretch;
                }
            }
        }
        for (index, &stretch) in stretches.iter().enumerate() {
            if stretch != 1.0 {
                emit(index as u32, stretch);
            }
        }
    }

    /// Whether `position` of segment `index` is drawn at full scale: in a
    /// kept interval, or anywhere in a segment that is not compressed.
    pub fn is_kept(&self, index: u32, position: f64) -> bool {
        match self.compressed(index) {
            Some((kept, _)) => {
                let at = kept.partition_point(|k| k.end < position);
                kept.get(at).is_some_and(|k| k.start <= position)
            }
            None => true,
        }
    }

    /// Segment `index`'s length in base pairs, compressed or not.
    pub fn segment_length(&self, index: u32) -> f64 {
        self.raw_length(index)
    }

    /// Segment `index`'s kept intervals and the squeezed width, when it
    /// is compressed.
    fn compressed(&self, index: u32) -> Option<(&[GenomicInterval], f64)> {
        let compress = self.compress.as_ref()?;
        let kept = compress.of_segment(index);
        (!kept.is_empty()).then(|| (kept, compress.squeezed_width()))
    }

    /// Sets [`Self::rows`], for chained construction.
    pub fn with_rows(mut self, rows: Option<Arc<[GenomicRow]>>) -> Self {
        self.rows = rows;
        self
    }

    /// Row `row` of a stacked axis as an axis of its own: the same table,
    /// drawing the row's segments in its order with the stacked axis' gap.
    /// `None` past the rows or without rows. The row's ticks, labels and
    /// hover read this axis; nothing is copied but the `Arc`s.
    pub fn row_axis(&self, row: usize) -> Option<GenomicAxis> {
        let drawn = self.rows.as_ref()?.get(row)?;
        let gap = self.layout().gap;
        let (count, total) = drawn
            .segments
            .iter()
            .fold((0usize, 0.0f64), |(count, total), &index| {
                (count + 1, total + self.length_of(index))
            });
        // The row's own fraction that gives the shared gap.
        let gap_fraction = if total > 0.0 {
            gap * count as f64 / total
        } else {
            0.0
        };
        let stretch = self.row_stretch(drawn, gap, self.widest_row(gap));
        Some(GenomicAxis {
            segments: self.segments.clone(),
            order: Some(drawn.segments.clone()),
            gap_fraction,
            rows: None,
            compress: self.compress.clone(),
            row_scale: GenomicRowScale::Shared,
            stretch: (stretch != 1.0).then_some(stretch),
        })
    }

    /// The row count of a stacked axis, 1 without rows.
    pub fn row_count(&self) -> usize {
        self.rows.as_ref().map_or(1, |rows| rows.len())
    }

    /// Checks the table: at least one drawn segment, every length finite
    /// and positive, an order that names each index of the table at most
    /// once, and a gap fraction in `0..1`. `O(segments)`; the order check
    /// keeps one bit per segment while it runs.
    pub fn validate(&self) -> Result<(), GenomicAxisError> {
        if self
            .segments
            .iter()
            .any(|s| !(s.length.is_finite() && s.length > 0.0))
        {
            return Err(GenomicAxisError::SegmentLength);
        }
        if !(self.gap_fraction.is_finite() && (0.0..1.0).contains(&self.gap_fraction)) {
            return Err(GenomicAxisError::GapFraction);
        }
        if let Some(order) = &self.order {
            // One bit per segment, freed when the check returns.
            let mut seen = vec![0u64; self.segments.len().div_ceil(64)];
            for &index in order.iter() {
                let i = index as usize;
                if i >= self.segments.len() {
                    return Err(GenomicAxisError::Order);
                }
                let (word, bit) = (i / 64, 1u64 << (i % 64));
                if seen[word] & bit != 0 {
                    return Err(GenomicAxisError::Order);
                }
                seen[word] |= bit;
            }
        }
        if let Some(compress) = &self.compress {
            let fraction = compress.squeezed_fraction;
            if compress.keep.is_empty()
                || !(fraction.is_finite() && fraction > 0.0 && fraction < 1.0)
            {
                return Err(GenomicAxisError::Compress);
            }
            let mut previous: Option<&GenomicInterval> = None;
            for k in compress.keep.iter() {
                let Some(segment) = self.segments.get(k.segment as usize) else {
                    return Err(GenomicAxisError::Compress);
                };
                let ordered = previous.is_none_or(|p| {
                    p.segment < k.segment || (p.segment == k.segment && p.end <= k.start)
                });
                if !(k.start.is_finite()
                    && k.end.is_finite()
                    && k.start >= 0.0
                    && k.start < k.end
                    && k.end <= segment.length
                    && ordered)
                {
                    return Err(GenomicAxisError::Compress);
                }
                previous = Some(k);
            }
        }
        if let Some(rows) = &self.rows {
            if self.order.is_some()
                || rows.is_empty()
                || (self.row_scale == GenomicRowScale::Fill && self.compress.is_some())
            {
                return Err(GenomicAxisError::Rows);
            }
            // One bit per segment, freed when the check returns.
            let mut seen = vec![0u64; self.segments.len().div_ceil(64)];
            for row in rows.iter() {
                if row.segments.is_empty() {
                    return Err(GenomicAxisError::Rows);
                }
                for &index in row.segments.iter() {
                    let i = index as usize;
                    if i >= self.segments.len() {
                        return Err(GenomicAxisError::Rows);
                    }
                    let (word, bit) = (i / 64, 1u64 << (i % 64));
                    if seen[word] & bit != 0 {
                        return Err(GenomicAxisError::Rows);
                    }
                    seen[word] |= bit;
                }
            }
        }
        if self.drawn_count() == 0 {
            return Err(GenomicAxisError::Empty);
        }
        Ok(())
    }

    /// How many segments are drawn.
    pub fn drawn_count(&self) -> usize {
        if let Some(rows) = &self.rows {
            return rows.iter().map(|row| row.segments.len()).sum();
        }
        match &self.order {
            Some(order) => order.len(),
            None => self.segments.len(),
        }
    }

    /// The indices of the drawn segments, in drawing order: row by row on
    /// a stacked axis.
    fn drawn_indices(&self) -> impl Iterator<Item = u32> + '_ {
        let all =
            (self.order.is_none() && self.rows.is_none()).then(|| 0..self.segments.len() as u32);
        let ordered = self
            .order
            .as_deref()
            .filter(|_| self.rows.is_none())
            .map(|order| order.iter().copied());
        let rows = self
            .rows
            .as_deref()
            .map(|rows| rows.iter().flat_map(|row| row.segments.iter().copied()));
        all.into_iter()
            .flatten()
            .chain(ordered.into_iter().flatten())
            .chain(rows.into_iter().flatten())
    }

    /// The drawn layout's scalars: the drawn count, their total length and
    /// the gap after each. One pass over the drawn segments.
    pub fn layout(&self) -> GenomicLayout {
        let mut count = 0usize;
        let mut total = 0.0f64;
        for index in self.drawn_indices() {
            count += 1;
            total += self.length_of(index);
        }
        let gap = if count == 0 {
            0.0
        } else {
            self.gap_fraction * total / count as f64
        };
        GenomicLayout { count, total, gap }
    }

    /// Segment `index`'s drawn length: its compressed length on a
    /// compressed axis (#670), else its length.
    fn length_of(&self, index: u32) -> f64 {
        let length = self.raw_length(index);
        match self.compressed(index) {
            Some((kept, width)) => compressed_length(kept, length, width),
            None => length,
        }
    }

    fn raw_length(&self, index: u32) -> f64 {
        self.segments
            .get(index as usize)
            .map_or(0.0, |segment| segment.length)
    }

    /// Every drawn segment with its start, in drawing order: the first
    /// starts at 0 and each later one a gap after the end of the one before
    /// it. Walks the configuration; nothing is stored.
    ///
    /// On a stacked axis ([`Self::rows`]) each row starts again at 0: a
    /// segment's start is its place in its own row.
    pub fn starts(&self) -> impl Iterator<Item = DrawnSegment> + '_ {
        let gap = self.layout().gap;
        // A filled stacked axis stretches each row to the widest (#668);
        // a row axis of one by its own stretch.
        let widest = if self.fills_rows() {
            self.widest_row(gap)
        } else {
            0.0
        };
        let mut next = 0.0f64;
        // The next row and the first index after the current one, on a
        // stacked axis.
        let mut rows = self.rows.as_deref().into_iter().flatten();
        let first = rows.next();
        let mut stretch = match first {
            Some(row) => self.row_stretch(row, gap, widest),
            None => self.stretch.unwrap_or(1.0),
        };
        let mut row_end = first.map_or(usize::MAX, |row| row.segments.len());
        let mut at = 0usize;
        self.drawn_indices().map(move |index| {
            if at == row_end {
                next = 0.0;
                let row = rows.next();
                stretch = row.map_or(1.0, |row| self.row_stretch(row, gap, widest));
                row_end = row_end.saturating_add(row.map_or(usize::MAX, |row| row.segments.len()));
            }
            at += 1;
            let length = self.length_of(index) * stretch;
            let start = next;
            next = start + length + gap * stretch;
            DrawnSegment {
                index,
                start,
                length,
            }
        })
    }

    /// The range a linear axis shows by default: every drawn segment, with
    /// half a gap of margin at each end.
    ///
    /// A stacked axis spans its widest row.
    pub fn full_range(&self) -> (f64, f64) {
        let layout = self.layout();
        let half = layout.gap * 0.5;
        let extent = match &self.rows {
            Some(rows) => rows
                .iter()
                .map(|row| {
                    row.segments
                        .iter()
                        .map(|&index| self.length_of(index) + layout.gap)
                        .sum::<f64>()
                })
                .fold(0.0f64, f64::max),
            // A row axis of a filled stacked axis: its stretched row and
            // one gap after it.
            None => (layout.extent() - layout.gap) * self.stretch.unwrap_or(1.0) + layout.gap,
        };
        (-half, extent - half)
    }

    /// The drawn genome coordinate of `position` base pairs into segment
    /// `segment` (an index into [`Self::segments`]): where an annotation
    /// or a range at `chr7:1,000,000` goes. `None` for a hidden segment,
    /// an index past the table or a non-finite position. A position outside
    /// `0..=length` is placed on the segment's line all the same, as the
    /// renderer places such a row.
    pub fn locate(&self, segment: u32, position: f64) -> Option<f64> {
        if !position.is_finite() {
            return None;
        }
        self.starts()
            .find(|drawn| drawn.index == segment)
            .map(|drawn| drawn.start + self.compress_position(segment, position))
    }

    /// The segment and the position in it at drawn genome coordinate `g`:
    /// the inverse of [`Self::locate`] over the drawn segments, as a hover
    /// reads `chr:position`. `None` inside a gap, before the first segment
    /// or after the last. On a stacked axis the coordinate of one row's
    /// segment: [`Self::row_axis`] resolves in the row under the pointer.
    pub fn resolve(&self, g: f64) -> Option<(u32, f64)> {
        if !g.is_finite() {
            return None;
        }
        if let Some(first) = self.row_axis(0) {
            return first.resolve(g);
        }
        self.starts()
            .take_while(|drawn| drawn.start <= g)
            .find(|drawn| g <= drawn.end())
            .map(|drawn| {
                (
                    drawn.index,
                    self.expand_position(drawn.index, g - drawn.start),
                )
            })
    }
}

/// The boundaries of a genomic axis' drawn segments, in drawing order
/// ([`GenomicAxis::boundaries`]): each segment's start, then its end where
/// a gap follows it or it is the last, so segments that meet share one
/// boundary. Holds the axis' shared storage, not a copy.
#[derive(Debug, Clone)]
pub struct GenomicBoundaries {
    axis: GenomicAxis,
    at: usize,
    next_start: f64,
    gap: f64,
    end: Option<f64>,
}

impl Iterator for GenomicBoundaries {
    type Item = f64;

    fn next(&mut self) -> Option<f64> {
        if let Some(end) = self.end.take() {
            return Some(end);
        }
        let index = match &self.axis.order {
            Some(order) => *order.get(self.at)?,
            None => u32::try_from(self.at)
                .ok()
                .filter(|&index| (index as usize) < self.axis.segments.len())?,
        };
        self.at += 1;
        let start = self.next_start;
        let end = start + self.axis.length_of(index) * self.axis.stretch.unwrap_or(1.0);
        self.next_start = end + self.gap;
        if self.gap > 0.0 || self.at == self.axis.drawn_count() {
            self.end = Some(end);
        }
        Some(start)
    }
}

impl GenomicAxis {
    /// The boundaries of the drawn segments, in drawing order: where a
    /// genomic axis ticks and its grid lines run.
    ///
    /// A stacked axis ([`Self::rows`]) answers for its first row: the grid
    /// of a stacked axis follows row 0, and each row draws its own ticks
    /// from [`Self::row_axis`].
    pub fn boundaries(&self) -> GenomicBoundaries {
        if let Some(first) = self.row_axis(0) {
            return first.boundaries();
        }
        GenomicBoundaries {
            axis: self.clone(),
            at: 0,
            next_start: 0.0,
            gap: self.layout().gap * self.stretch.unwrap_or(1.0),
            end: None,
        }
    }

    /// The one drawn segment the range `min..max` overlaps, when it
    /// overlaps exactly one (the gaps beside it count for nothing): a view
    /// inside one chromosome, where a genomic axis ticks positions in that
    /// segment instead of segment boundaries (#665). `None` for a range
    /// that is not finite and increasing in either order, that overlaps
    /// two or more segments, or only gaps.
    #[cfg_attr(not(feature = "genomic"), allow(dead_code))]
    pub(crate) fn segment_in_view(&self, min: f64, max: f64) -> Option<DrawnSegment> {
        if let Some(first) = self.row_axis(0) {
            return first.segment_in_view(min, max);
        }
        let (low, high) = (min.min(max), min.max(max));
        if !(low.is_finite() && high.is_finite() && low < high) {
            return None;
        }
        let mut overlapping = self
            .starts()
            .take_while(|drawn| drawn.start < high)
            .filter(|drawn| drawn.end() > low);
        let first = overlapping.next()?;
        overlapping.next().is_none().then_some(first)
    }

    /// The name and the midpoint of each drawn segment, in drawing order:
    /// where a genomic axis labels its segments. Every row's segments on
    /// a stacked axis, each at its place in its row.
    pub fn labels(&self) -> impl Iterator<Item = (&str, f64)> + '_ {
        self.starts().filter_map(|drawn| {
            let segment = self.segments.get(drawn.index as usize)?;
            Some((segment.name.as_str(), drawn.start + drawn.length * 0.5))
        })
    }
}

/// `position` base pairs written for a tick walk of `step` base pairs
/// (#665): in Mb from a 10 kb step, in kb from a 100 bp step, in bp below
/// that, with the decimals the step needs and the whole part grouped by
/// thousands (`55.15 Mb`, `1,250 kb`, `12,345,678 bp`).
#[cfg_attr(not(feature = "genomic"), allow(dead_code))]
pub(crate) fn position_text(position: f64, step: f64) -> String {
    let (unit, suffix) = if step >= 1.0e4 {
        (1.0e6, "Mb")
    } else if step >= 100.0 {
        (1.0e3, "kb")
    } else {
        (1.0, "bp")
    };
    let scaled = step / unit;
    // A 1, 2 or 5 × 10^k step below 1 needs k decimals.
    let decimals = if scaled.is_finite() && scaled > 0.0 && scaled < 1.0 {
        (-scaled.log10() - 1e-9).ceil().clamp(0.0, 9.0) as usize
    } else {
        0
    };
    let written = format!("{:.*}", decimals, position / unit);
    let (whole, fraction) = match written.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (written.as_str(), None),
    };
    let (sign, digits) = match whole.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", whole),
    };
    let mut text = String::with_capacity(written.len() + digits.len() / 3 + 4);
    text.push_str(sign);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    if let Some(fraction) = fraction {
        text.push('.');
        text.push_str(fraction);
    }
    text.push(' ');
    text.push_str(suffix);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis() -> GenomicAxis {
        GenomicAxis::new(vec![
            GenomicSegment::new("chr1", 100.0),
            GenomicSegment::new("chr2", 50.0),
            GenomicSegment::new("chr3", 50.0),
        ])
    }

    #[test]
    fn starts_follow_the_order_with_one_gap_after_each() {
        let axis = axis().with_gap_fraction(0.3);
        // Total 200, gap 0.3 * 200 / 3 = 20.
        let starts: Vec<_> = axis.starts().map(|d| (d.index, d.start)).collect();
        assert_eq!(starts, [(0, 0.0), (1, 120.0), (2, 190.0)]);
        assert_eq!(axis.layout().extent(), 260.0);
        assert_eq!(axis.full_range(), (-10.0, 250.0));

        let reordered = axis.clone().with_order(Some(vec![2, 0].into()));
        // Total 150, gap 0.3 * 150 / 2 = 22.5.
        let starts: Vec<_> = reordered.starts().map(|d| (d.index, d.start)).collect();
        assert_eq!(starts, [(2, 0.0), (0, 72.5)]);
    }

    #[test]
    fn locate_and_resolve_are_inverses_on_drawn_segments() {
        let axis = axis()
            .with_gap_fraction(0.3)
            .with_order(Some(vec![2, 0].into()));
        assert_eq!(axis.locate(0, 10.0), Some(82.5));
        assert_eq!(axis.resolve(82.5), Some((0, 10.0)));
        assert_eq!(axis.locate(2, 50.0), Some(50.0));
        assert_eq!(axis.resolve(50.0), Some((2, 50.0)));
        // Hidden, past the table, in a gap, past the end.
        assert_eq!(axis.locate(1, 0.0), None);
        assert_eq!(axis.locate(9, 0.0), None);
        assert_eq!(axis.resolve(60.0), None);
        assert_eq!(axis.resolve(200.0), None);
        assert_eq!(axis.resolve(-1.0), None);
    }

    #[test]
    fn one_base_pair_resolves_at_the_end_of_a_human_genome() {
        // 3.1e9 bp: f64 keeps every base pair.
        let axis = GenomicAxis::new(vec![
            GenomicSegment::new("a", 3.0e9),
            GenomicSegment::new("b", 248_956_422.0),
        ]);
        let g = axis.locate(1, 248_956_421.0).unwrap();
        assert_eq!(axis.resolve(g), Some((1, 248_956_421.0)));
        assert_ne!(axis.locate(1, 248_956_420.0), Some(g));
    }

    #[test]
    fn validate_refuses_bad_tables() {
        assert_eq!(axis().validate(), Ok(()));
        let empty = GenomicAxis::new(Vec::<GenomicSegment>::new());
        assert_eq!(empty.validate(), Err(GenomicAxisError::Empty));
        let hidden_all = axis().with_order(Some(Vec::<u32>::new().into()));
        assert_eq!(hidden_all.validate(), Err(GenomicAxisError::Empty));
        let twice = axis().with_order(Some(vec![1, 1].into()));
        assert_eq!(twice.validate(), Err(GenomicAxisError::Order));
        let past = axis().with_order(Some(vec![3].into()));
        assert_eq!(past.validate(), Err(GenomicAxisError::Order));
        let zero = GenomicAxis::new(vec![GenomicSegment::new("x", 0.0)]);
        assert_eq!(zero.validate(), Err(GenomicAxisError::SegmentLength));
        for gap in [-0.1, 1.0, f64::NAN] {
            assert_eq!(
                axis().with_gap_fraction(gap).validate(),
                Err(GenomicAxisError::GapFraction)
            );
        }
    }

    #[test]
    fn a_hundred_thousand_contigs_lay_out() {
        // Rule 10: no count limit on segments.
        let segments: Vec<_> = (0..100_000)
            .map(|i| GenomicSegment::new(format!("ctg{i}"), 1_000.0 + i as f64))
            .collect();
        let axis = GenomicAxis::new(segments).with_gap_fraction(0.01);
        assert_eq!(axis.validate(), Ok(()));
        assert_eq!(axis.starts().count(), 100_000);
        let g = axis.locate(99_999, 5.0).unwrap();
        assert_eq!(axis.resolve(g), Some((99_999, 5.0)));
    }

    #[test]
    fn boundaries_share_a_tick_where_segments_meet() {
        let joined: Vec<f64> = axis().boundaries().collect();
        assert_eq!(joined, [0.0, 100.0, 150.0, 200.0]);
        let gapped = axis().with_gap_fraction(0.3);
        let gap = gapped.layout().gap;
        let ticks: Vec<f64> = gapped.boundaries().collect();
        assert_eq!(
            ticks,
            [
                0.0,
                100.0,
                100.0 + gap,
                150.0 + gap,
                150.0 + 2.0 * gap,
                200.0 + 2.0 * gap
            ]
        );
        let ordered = axis().with_order(Some(vec![2, 0].into()));
        assert_eq!(ordered.boundaries().collect::<Vec<_>>(), [0.0, 50.0, 150.0]);
        let names: Vec<(&str, f64)> = ordered.labels().collect();
        assert_eq!(names, [("chr3", 25.0), ("chr1", 100.0)]);
    }

    #[test]
    fn a_view_inside_one_segment_names_it() {
        // chr1 0..100, gap 10, chr2 110..160, gap 10, chr3 170..220.
        let axis = axis().with_gap_fraction(0.15);
        let one = |min, max| axis.segment_in_view(min, max).map(|d| d.index);
        assert_eq!(one(20.0, 80.0), Some(0));
        assert_eq!(one(80.0, 20.0), Some(0), "either order");
        // The gaps beside a segment count for nothing.
        assert_eq!(one(-5.0, 105.0), Some(0));
        assert_eq!(one(105.0, 165.0), Some(1));
        assert_eq!(one(90.0, 120.0), None, "two segments");
        assert_eq!(one(-5.0, 225.0), None, "the whole axis");
        assert_eq!(one(101.0, 109.0), None, "only a gap");
        assert_eq!(one(20.0, 20.0), None, "an empty range");
        assert_eq!(one(f64::NAN, 20.0), None);
        // A table with one drawn segment shows positions over its full range.
        let alone = axis.clone().with_order(Some(vec![2].into()));
        let (min, max) = alone.full_range();
        assert_eq!(alone.segment_in_view(min, max).map(|d| d.index), Some(2));
    }

    #[test]
    fn rows_start_again_and_share_one_gap() {
        // Rows [chr1, chr3] and [chr2]: total 200 over 3 segments, gap
        // 0.3 * 200 / 3 = 20 in every row.
        let rows: Arc<[GenomicRow]> = vec![
            GenomicRow::new("A", vec![0, 2]),
            GenomicRow::new("B", vec![1]),
        ]
        .into();
        let axis = axis().with_gap_fraction(0.3).with_rows(Some(rows));
        assert_eq!(axis.validate(), Ok(()));
        let starts: Vec<_> = axis.starts().map(|d| (d.index, d.start)).collect();
        assert_eq!(starts, [(0, 0.0), (2, 120.0), (1, 0.0)]);
        assert_eq!(axis.locate(1, 5.0), Some(5.0));
        assert_eq!(axis.locate(2, 5.0), Some(125.0));
        // The widest row: 100 + 20 + 50 + 20, half a gap off each end.
        assert_eq!(axis.full_range(), (-10.0, 180.0));
        let b = axis.row_axis(1).unwrap();
        assert_eq!(b.layout().gap, 20.0);
        assert_eq!(b.labels().collect::<Vec<_>>(), [("chr2", 25.0)]);
        let a = axis.row_axis(0).unwrap();
        assert_eq!(
            a.boundaries().collect::<Vec<_>>(),
            [0.0, 100.0, 120.0, 170.0]
        );
        assert!(axis.row_axis(2).is_none());
        assert_eq!(axis.row_count(), 2);
    }

    /// chr2 (50 bp) keeps 10..20 and 30..35; the squeezed width is 2% of
    /// the 15 kept bp, 0.3.
    fn compressed() -> GenomicAxis {
        axis().with_compress(Some(GenomicCompression::new(vec![
            GenomicInterval::new(1, 10.0, 20.0),
            GenomicInterval::new(1, 30.0, 35.0),
        ])))
    }

    #[test]
    fn compression_keeps_intervals_and_squeezes_the_rest() {
        let axis = compressed();
        assert_eq!(axis.validate(), Ok(()));
        let w = 0.3;
        // chr2's drawn length: 3 squeezed spans and 15 kept bp.
        let lengths: Vec<f64> = axis.starts().map(|d| d.length).collect();
        assert!((lengths[1] - (15.0 + 3.0 * w)).abs() < 1e-12, "{lengths:?}");
        // chr1 and chr3 are not compressed.
        assert_eq!(lengths[0], 100.0);
        assert_eq!(lengths[2], 50.0);
        let start = axis.locate(1, 0.0).unwrap();
        assert_eq!(start, 100.0);
        let at = |p: f64| axis.locate(1, p).unwrap() - start;
        assert!((at(10.0) - w).abs() < 1e-12);
        assert!((at(15.0) - (w + 5.0)).abs() < 1e-12, "kept at full scale");
        assert!((at(25.0) - (w + 10.0 + w / 2.0)).abs() < 1e-12, "squeezed");
        assert!((at(50.0) - (15.0 + 3.0 * w)).abs() < 1e-12);
        // 0 is also chr1's end, which meets it.
        for p in [0.5, 5.0, 10.0, 12.5, 20.0, 27.0, 33.0, 42.0, 50.0] {
            let g = axis.locate(1, p).unwrap();
            let (segment, back) = axis.resolve(g).unwrap();
            assert_eq!(segment, 1);
            assert!((back - p).abs() < 1e-9, "{p} -> {g} -> {back}");
        }
        assert!(axis.is_kept(1, 12.0));
        assert!(!axis.is_kept(1, 25.0));
        assert!(axis.is_kept(0, 25.0), "chr1 is not compressed");
    }

    /// #670: a break mark in the middle of each squeezed span of chr2,
    /// none in an uncompressed segment.
    #[test]
    fn squeezed_spans_are_marked_in_their_middle() {
        let squeezed = compressed();
        let start = squeezed.locate(1, 0.0).unwrap();
        let mut mids = Vec::new();
        squeezed.each_squeezed_span(|g| mids.push(g - start));
        let w = 0.3;
        let want = [w / 2.0, w + 10.0 + w / 2.0, 2.0 * w + 15.0 + w / 2.0];
        assert_eq!(mids.len(), want.len(), "{mids:?}");
        for (got, want) in mids.iter().zip(want) {
            assert!((got - want).abs() < 1e-12, "{mids:?}");
        }
        let mut none = 0;
        axis().each_squeezed_span(|_| none += 1);
        assert_eq!(none, 0);
    }

    /// #668: filled rows stretch each row to the widest, the row axes
    /// agree with the stacked axis, and a shared axis is unchanged.
    #[test]
    fn filled_rows_end_together() {
        let rows: Arc<[GenomicRow]> = vec![
            GenomicRow::new("long", vec![0u32]),
            GenomicRow::new("short", vec![2u32]),
        ]
        .into();
        let shared = axis().with_rows(Some(rows));
        let filled = shared.clone().with_row_scale(GenomicRowScale::Fill);
        assert_eq!(filled.validate(), Ok(()));
        assert!(filled.fills_rows() && !shared.fills_rows());
        let end = |a: &GenomicAxis, seg: u32| a.locate(seg, a.segment_length(seg)).unwrap();
        assert!((end(&filled, 2) - end(&filled, 0)).abs() < 1e-9);
        assert!(end(&shared, 2) < end(&shared, 0));
        assert_eq!(filled.full_range(), shared.full_range());
        let row = filled.row_axis(1).unwrap();
        assert_eq!(row.locate(2, 25.0), filled.locate(2, 25.0));
        let (segment, back) = row.resolve(filled.locate(2, 25.0).unwrap()).unwrap();
        assert_eq!(segment, 2);
        assert!((back - 25.0).abs() < 1e-9);
        let mut stretches = vec![0.0; 3];
        let mut seen = Vec::new();
        filled.each_row_stretch(&mut stretches, |s, f| seen.push((s, f)));
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, 2);
        assert!((seen[0].1 - 2.0).abs() < 1e-12, "{seen:?}");
    }

    #[test]
    fn validate_refuses_bad_compression() {
        let with = |keep: Vec<GenomicInterval>, fraction: f64| {
            axis()
                .with_compress(Some(
                    GenomicCompression::new(keep).with_squeezed_fraction(fraction),
                ))
                .validate()
        };
        let one = || vec![GenomicInterval::new(1, 10.0, 20.0)];
        assert_eq!(with(one(), 0.02), Ok(()));
        for fraction in [0.0, 1.0, f64::NAN] {
            assert_eq!(with(one(), fraction), Err(GenomicAxisError::Compress));
        }
        assert_eq!(with(vec![], 0.02), Err(GenomicAxisError::Compress));
        for bad in [
            vec![GenomicInterval::new(1, 20.0, 10.0)],
            vec![GenomicInterval::new(1, 10.0, 60.0)],
            vec![GenomicInterval::new(9, 0.0, 1.0)],
            vec![
                GenomicInterval::new(1, 10.0, 20.0),
                GenomicInterval::new(1, 15.0, 25.0),
            ],
            vec![
                GenomicInterval::new(2, 10.0, 20.0),
                GenomicInterval::new(1, 10.0, 20.0),
            ],
        ] {
            assert_eq!(with(bad, 0.02), Err(GenomicAxisError::Compress));
        }
    }

    #[test]
    fn validate_refuses_bad_rows() {
        let rows = |rows: Vec<GenomicRow>| axis().with_rows(Some(rows.into()));
        assert_eq!(
            rows(vec![
                GenomicRow::new("A", vec![0]),
                GenomicRow::new("B", vec![0])
            ])
            .validate(),
            Err(GenomicAxisError::Rows),
            "one segment in two rows"
        );
        assert_eq!(
            rows(vec![GenomicRow::new("A", vec![3])]).validate(),
            Err(GenomicAxisError::Rows)
        );
        assert_eq!(
            rows(vec![GenomicRow::new("A", Vec::<u32>::new())]).validate(),
            Err(GenomicAxisError::Rows)
        );
        assert_eq!(rows(vec![]).validate(), Err(GenomicAxisError::Rows));
        assert_eq!(
            rows(vec![GenomicRow::new("A", vec![0])])
                .with_order(Some(vec![0].into()))
                .validate(),
            Err(GenomicAxisError::Rows)
        );
    }

    #[test]
    fn positions_are_written_in_the_unit_of_the_step() {
        assert_eq!(position_text(55_150_000.0, 50_000.0), "55.15 Mb");
        assert_eq!(position_text(55_000_000.0, 200_000.0), "55.0 Mb");
        assert_eq!(position_text(150_000_000.0, 50_000_000.0), "150 Mb");
        assert_eq!(position_text(1_250_000.0, 5_000.0), "1,250 kb");
        assert_eq!(position_text(55_100_500.0, 500.0), "55,100.5 kb");
        assert_eq!(position_text(12_345_670.0, 10.0), "12,345,670 bp");
        assert_eq!(position_text(0.0, 2.0), "0 bp");
        assert_eq!(position_text(999.0, 1.0), "999 bp");
    }
}
