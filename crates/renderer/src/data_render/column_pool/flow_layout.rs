//! The flow column's layout record (#678, #677): one pass over the host's
//! links, in row order, that sums each node's inflow and outflow and writes
//! each link's place inside its nodes straight into the record member's
//! staging.
//!
//! The host's [`FlowSource`] columns are write-only [`ColumnSource`]s, so
//! the record member's own source ([`FlowLayoutSource`]) reads them through
//! observe-only writers (`ColumnPairWriter::observe_only`), one block of
//! [`FLOW_BLOCK_LINKS`] rows at a time: a source that writes ranges
//! (`ColumnSource::write_pair_range`) writes each block once, any other
//! source is streamed whole once per block and only the block's rows are
//! kept. The pass keeps no link on the CPU past its block: the block
//! buffers are a fixed size and dropped when the upload returns, and the
//! running totals are sized by the node count, which the host's node series
//! lists in its SSOT too (CLAUDE.md rules 2 and 3, the layout decided on
//! #678).
//!
//! Links stack inside a node in row order: link `i`'s offset in its source
//! node's outflow is the weight of the earlier links out of that node, its
//! offset in its target node's inflow the weight of the earlier links into
//! that node.
//!
//! The record, [`FLOW_RECORD_PAIRS`] `(hi, lo)` pairs per link, as
//! `SHADER_COMMON.md` §5.36 and `common/ribbon_ends_flow.wgsl` read it:
//!
//! | pair | first word | second word |
//! |---|---|---|
//! | 0 | source node (u32 bits) | target node (u32 bits) |
//! | 1 | weight hi | weight lo |
//! | 2 | offset in the source's outflow, hi | lo |
//! | 3 | offset in the target's inflow, hi | lo |

use std::cell::Cell;
use std::sync::Arc;

use super::{ColumnPairWriter, ColumnSource, FlowSource, FlowStats};

/// `(hi, lo)` pairs per link in the layout record.
pub(crate) const FLOW_RECORD_PAIRS: usize = 4;

/// Rows the pass reads from each source at a time: a batching parameter of
/// the upload, not a limit; every link is laid out.
const FLOW_BLOCK_LINKS: usize = 65_536;

/// Why a flow column's links were refused, found while they were laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlowLayoutError {
    /// A node that is not an integer in `0..u32::MAX`.
    NodeIndex { row: usize },
    /// A weight that is negative or not finite.
    Weight { row: usize },
    /// A source wrote an index past its length.
    Written,
    /// The node totals or the block buffers could not be allocated.
    Allocation,
}

/// The source of a flow column's record member: it lays the links out
/// from the host's sources as it writes. `len()` is the record's pair
/// count, [`FLOW_RECORD_PAIRS`] per link.
pub(crate) struct FlowLayoutSource<'a> {
    pub flow: &'a FlowSource<'a>,
    /// What the pass found: its statistics, or why it refused the links.
    pub outcome: Cell<Option<Result<FlowStats, FlowLayoutError>>>,
    // `FlowStats` holds an `Arc`, so the cell is taken, never copied.
}

impl<'a> FlowLayoutSource<'a> {
    pub(crate) fn new(flow: &'a FlowSource<'a>) -> Self {
        Self {
            flow,
            outcome: Cell::new(None),
        }
    }
}

/// Read rows `start..start + block.len()` of `source` into `block` (NaN
/// for a row the source did not write). `Err` when it wrote past its
/// length.
fn read_block(
    source: &dyn ColumnSource,
    start: usize,
    block: &mut [f64],
) -> Result<(), FlowLayoutError> {
    block.fill(f64::NAN);
    let len = block.len();
    let out_of_range = Cell::new(false);
    {
        let mut keep = |row: usize, hi: f32, lo: f32| {
            if row < len {
                block[row] = f64::from(hi) + f64::from(lo);
            }
        };
        let mut writer = ColumnPairWriter::observe_only(len, &out_of_range, &mut keep);
        let ranged = source.write_pair_range(start as u64, &mut writer).is_ok();
        drop(writer);
        if ranged {
            return if out_of_range.get() {
                Err(FlowLayoutError::Written)
            } else {
                Ok(())
            };
        }
    }
    // No range writes: stream the whole source, keeping the block's rows.
    out_of_range.set(false);
    let total = source.len();
    let mut keep = |row: usize, hi: f32, lo: f32| {
        if let Some(slot) = row.checked_sub(start).and_then(|k| block.get_mut(k)) {
            *slot = f64::from(hi) + f64::from(lo);
        }
    };
    let mut writer = ColumnPairWriter::observe_only(total, &out_of_range, &mut keep);
    source.write_pairs(&mut writer);
    drop(writer);
    if out_of_range.get() {
        return Err(FlowLayoutError::Written);
    }
    Ok(())
}

/// A node index from a written value, or `None`.
fn node_index(value: f64) -> Option<u32> {
    (value.is_finite() && value >= 0.0 && value < f64::from(u32::MAX) && value.fract() == 0.0)
        .then_some(value as u32)
}

/// Grow `totals` (two per node: inflow, outflow) to hold node `node`.
fn reach(totals: &mut Vec<f64>, node: u32) -> Result<(), FlowLayoutError> {
    let needed = (node as usize + 1) * 2;
    if totals.len() < needed {
        totals
            .try_reserve(needed - totals.len())
            .map_err(|_| FlowLayoutError::Allocation)?;
        totals.resize(needed, 0.0);
    }
    Ok(())
}

impl FlowLayoutSource<'_> {
    fn lay_out(&self, dst: &mut ColumnPairWriter<'_>) -> Result<FlowStats, FlowLayoutError> {
        let links = self.flow.from.len();
        let block_len = FLOW_BLOCK_LINKS.min(links);
        let mut blocks: [Vec<f64>; 3] = Default::default();
        for block in &mut blocks {
            block
                .try_reserve_exact(block_len)
                .map_err(|_| FlowLayoutError::Allocation)?;
            block.resize(block_len, f64::NAN);
        }
        // Inflow and outflow per node, the running sums of the rows so far.
        let mut totals: Vec<f64> = Vec::new();
        let sources: [&dyn ColumnSource; 3] = [self.flow.from, self.flow.to, self.flow.weight];
        let word = f32::from_bits;
        let split = crate::data::split_f64_to_f32_pair;
        let mut start = 0;
        while start < links {
            let n = block_len.min(links - start);
            for (source, block) in sources.iter().zip(blocks.iter_mut()) {
                read_block(*source, start, &mut block[..n])?;
            }
            for k in 0..n {
                let row = start + k;
                let (from, to) = match (node_index(blocks[0][k]), node_index(blocks[1][k])) {
                    (Some(from), Some(to)) => (from, to),
                    _ => return Err(FlowLayoutError::NodeIndex { row }),
                };
                let weight = blocks[2][k];
                if !(weight.is_finite() && weight >= 0.0) {
                    return Err(FlowLayoutError::Weight { row });
                }
                reach(&mut totals, from.max(to))?;
                let out_offset = totals[from as usize * 2 + 1];
                totals[from as usize * 2 + 1] += weight;
                let in_offset = totals[to as usize * 2];
                totals[to as usize * 2] += weight;
                let base = row * FLOW_RECORD_PAIRS;
                dst.write_pair(base, word(from), word(to));
                let (hi, lo) = split(weight);
                dst.write_pair(base + 1, hi, lo);
                let (hi, lo) = split(out_offset);
                dst.write_pair(base + 2, hi, lo);
                let (hi, lo) = split(in_offset);
                dst.write_pair(base + 3, hi, lo);
            }
            start += n;
        }
        let nodes = (totals.len() / 2) as u32;
        let mut shared: Vec<f64> = Vec::new();
        shared
            .try_reserve_exact(totals.len())
            .map_err(|_| FlowLayoutError::Allocation)?;
        shared.extend_from_slice(&totals);
        Ok(FlowStats {
            links: links as u32,
            nodes,
            totals: Arc::from(shared),
        })
    }
}

impl ColumnSource for FlowLayoutSource<'_> {
    fn len(&self) -> usize {
        self.flow.from.len().saturating_mul(FLOW_RECORD_PAIRS)
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        let outcome = self.lay_out(dst);
        self.outcome.set(Some(outcome));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lay out `rows` (from, to, weight) and return the stats and the
    /// record's pairs, read back through an observe-only writer.
    fn lay_out(rows: &[(f64, f64, f64)]) -> Result<(FlowStats, Vec<(f32, f32)>), FlowLayoutError> {
        let from: Vec<f64> = rows.iter().map(|r| r.0).collect();
        let to: Vec<f64> = rows.iter().map(|r| r.1).collect();
        let weight: Vec<f64> = rows.iter().map(|r| r.2).collect();
        let flow = FlowSource {
            from: &from,
            to: &to,
            weight: &weight,
        };
        let source = FlowLayoutSource::new(&flow);
        let mut pairs = vec![(f32::NAN, f32::NAN); source.len()];
        let out_of_range = Cell::new(false);
        let mut keep = |i: usize, hi: f32, lo: f32| pairs[i] = (hi, lo);
        let mut writer = ColumnPairWriter::observe_only(source.len(), &out_of_range, &mut keep);
        source.write_pairs(&mut writer);
        drop(writer);
        let stats = source.outcome.take().expect("an outcome")?;
        Ok((stats, pairs))
    }

    #[test]
    fn links_stack_in_row_order_inside_their_nodes() {
        // 0 -> 2 (3), 1 -> 2 (2), 0 -> 3 (4), 0 -> 2 (1).
        let rows = [
            (0.0, 2.0, 3.0),
            (1.0, 2.0, 2.0),
            (0.0, 3.0, 4.0),
            (0.0, 2.0, 1.0),
        ];
        let (stats, pairs) = lay_out(&rows).unwrap();
        assert_eq!((stats.links, stats.nodes), (4, 4));
        // (inflow, outflow) per node.
        assert_eq!(&stats.totals[..], &[0.0, 8.0, 0.0, 2.0, 6.0, 0.0, 4.0, 0.0]);
        let value = |p: (f32, f32)| f64::from(p.0) + f64::from(p.1);
        let expect = [(0.0, 0.0), (0.0, 3.0), (3.0, 0.0), (7.0, 5.0)];
        for (row, (out_offset, in_offset)) in expect.into_iter().enumerate() {
            let base = row * FLOW_RECORD_PAIRS;
            assert_eq!(pairs[base].0.to_bits(), rows[row].0 as u32, "from {row}");
            assert_eq!(pairs[base].1.to_bits(), rows[row].1 as u32, "to {row}");
            assert_eq!(value(pairs[base + 1]), rows[row].2, "weight {row}");
            assert_eq!(value(pairs[base + 2]), out_offset, "out offset {row}");
            assert_eq!(value(pairs[base + 3]), in_offset, "in offset {row}");
        }
    }

    #[test]
    fn bad_nodes_and_weights_are_refused_by_row() {
        assert_eq!(
            lay_out(&[(0.0, 1.0, 1.0), (0.5, 1.0, 1.0)]).err(),
            Some(FlowLayoutError::NodeIndex { row: 1 })
        );
        assert_eq!(
            lay_out(&[(0.0, f64::NAN, 1.0)]).err(),
            Some(FlowLayoutError::NodeIndex { row: 0 })
        );
        assert_eq!(
            lay_out(&[(0.0, 1.0, 1.0), (0.0, 1.0, -1.0)]).err(),
            Some(FlowLayoutError::Weight { row: 1 })
        );
        assert_eq!(
            lay_out(&[(0.0, 1.0, f64::INFINITY)]).err(),
            Some(FlowLayoutError::Weight { row: 0 })
        );
    }

    /// More links than one block: the blocks join from, to and weight row
    /// by row, and the offsets carry across blocks.
    #[test]
    fn links_past_one_block_carry_their_offsets_across_blocks() {
        let n = FLOW_BLOCK_LINKS * 2 + 17;
        let rows: Vec<(f64, f64, f64)> = (0..n)
            .map(|i| ((i % 3) as f64, (3 + i % 5) as f64, 1.0 + (i % 2) as f64))
            .collect();
        let (stats, pairs) = lay_out(&rows).unwrap();
        assert_eq!((stats.links as usize, stats.nodes), (n, 8));
        let value = |p: (f32, f32)| f64::from(p.0) + f64::from(p.1);
        let mut out = [0.0f64; 8];
        let mut inn = [0.0f64; 8];
        for (row, &(from, to, weight)) in rows.iter().enumerate() {
            let base = row * FLOW_RECORD_PAIRS;
            assert_eq!(value(pairs[base + 2]), out[from as usize], "out {row}");
            assert_eq!(value(pairs[base + 3]), inn[to as usize], "in {row}");
            out[from as usize] += weight;
            inn[to as usize] += weight;
        }
    }
}
