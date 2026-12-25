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
    /// The segment's length in base pairs.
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
}

impl GenomicAxis {
    /// The axis over `segments`, every one drawn in table order with no
    /// gap.
    pub fn new(segments: impl Into<Arc<[GenomicSegment]>>) -> Self {
        Self {
            segments: segments.into(),
            order: None,
            gap_fraction: 0.0,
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
        if self.drawn_count() == 0 {
            return Err(GenomicAxisError::Empty);
        }
        Ok(())
    }

    /// How many segments are drawn.
    pub fn drawn_count(&self) -> usize {
        match &self.order {
            Some(order) => order.len(),
            None => self.segments.len(),
        }
    }

    /// The indices of the drawn segments, in drawing order.
    fn drawn_indices(&self) -> impl Iterator<Item = u32> + '_ {
        let all = self.order.is_none().then(|| 0..self.segments.len() as u32);
        let ordered = self.order.as_deref().map(|order| order.iter().copied());
        all.into_iter()
            .flatten()
            .chain(ordered.into_iter().flatten())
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

    fn length_of(&self, index: u32) -> f64 {
        self.segments
            .get(index as usize)
            .map_or(0.0, |segment| segment.length)
    }

    /// Every drawn segment with its start, in drawing order: the first
    /// starts at 0 and each later one a gap after the end of the one before
    /// it. Walks the configuration; nothing is stored.
    pub fn starts(&self) -> impl Iterator<Item = DrawnSegment> + '_ {
        let gap = self.layout().gap;
        let mut next = 0.0f64;
        self.drawn_indices().map(move |index| {
            let length = self.length_of(index);
            let start = next;
            next = start + length + gap;
            DrawnSegment {
                index,
                start,
                length,
            }
        })
    }

    /// The range a linear axis shows by default: every drawn segment, with
    /// half a gap of margin at each end.
    pub fn full_range(&self) -> (f64, f64) {
        let layout = self.layout();
        let half = layout.gap * 0.5;
        (-half, layout.extent() - half)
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
            .map(|drawn| drawn.start + position)
    }

    /// The segment and the position in it at drawn genome coordinate `g`:
    /// the inverse of [`Self::locate`] over the drawn segments, as a hover
    /// reads `chr:position`. `None` inside a gap, before the first segment
    /// or after the last.
    pub fn resolve(&self, g: f64) -> Option<(u32, f64)> {
        if !g.is_finite() {
            return None;
        }
        self.starts()
            .take_while(|drawn| drawn.start <= g)
            .find(|drawn| g <= drawn.end())
            .map(|drawn| (drawn.index, g - drawn.start))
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
        let end = start + self.axis.length_of(index);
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
    pub fn boundaries(&self) -> GenomicBoundaries {
        GenomicBoundaries {
            axis: self.clone(),
            at: 0,
            next_start: 0.0,
            gap: self.layout().gap,
            end: None,
        }
    }

    /// The name and the midpoint of each drawn segment, in drawing order:
    /// where a genomic axis labels its segments.
    pub fn labels(&self) -> impl Iterator<Item = (&str, f64)> + '_ {
        self.starts().filter_map(|drawn| {
            let segment = self.segments.get(drawn.index as usize)?;
            Some((segment.name.as_str(), drawn.start + drawn.length * 0.5))
        })
    }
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
}
