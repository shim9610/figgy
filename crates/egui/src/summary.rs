//! Candle summaries: when candles would draw narrower than a few pixels,
//! the widget (host side, rule 1) resamples the host's OHLC slices into
//! coarser periods and uploads only those.

use std::sync::Arc;

/// The narrowest body, in physical pixels, a candle draws before the
/// widget summarises.
pub(crate) const MIN_BODY_PX: f64 = 3.0;

/// The level that keeps a body at least [`MIN_BODY_PX`] wide: a period of
/// `2^level` slots. 0 draws the host's candles as they are.
pub(crate) fn level(slot: f64, share: f64, span: f64, width_px: f64) -> u32 {
    if !(slot > 0.0 && span > 0.0 && width_px > 0.0 && share > 0.0) {
        return 0;
    }
    let body = share * slot / span * width_px;
    if body >= MIN_BODY_PX {
        return 0;
    }
    (MIN_BODY_PX / body).log2().ceil().clamp(0.0, 62.0) as u32
}

/// The host's candles resampled into periods of `period` x units: each
/// summary candle has the period's first open, highest high, lowest low and
/// last close, and the host rows it covers.
#[derive(Debug, Default)]
pub(crate) struct Summary {
    pub(crate) level: u32,
    pub(crate) period: f64,
    pub(crate) x: Vec<f64>,
    pub(crate) open: Vec<f64>,
    pub(crate) high: Vec<f64>,
    pub(crate) low: Vec<f64>,
    pub(crate) close: Vec<f64>,
    /// The host rows `first..=last` of each summary candle.
    pub(crate) rows: Vec<[usize; 2]>,
}

/// The source rows and the level a cached summary was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SummaryKey {
    /// The item's identity: another item at the same index is other data.
    pub(crate) item: u64,
    pub(crate) revision: u64,
    pub(crate) len: usize,
    pub(crate) level: u32,
    /// The candles' slot spacing, as bits: another spacing groups other
    /// candles.
    pub(crate) slot: u64,
}

/// The host's OHLC slices, in x order.
pub(crate) struct Ohlc<'a> {
    pub(crate) x: &'a [f64],
    pub(crate) open: &'a [f64],
    pub(crate) high: &'a [f64],
    pub(crate) low: &'a [f64],
    pub(crate) close: &'a [f64],
}

impl Ohlc<'_> {
    pub(crate) fn len(&self) -> usize {
        [self.x, self.open, self.high, self.low, self.close]
            .iter()
            .map(|c| c.len())
            .min()
            .unwrap_or(0)
    }

    /// The x the candles cover, first to last plus one `slot`; `None`
    /// when it is not a finite positive span.
    pub(crate) fn x_span(&self, slot: f64) -> Option<f64> {
        let n = self.len();
        let first = *self.x.first()?;
        let last = *self.x.get(n.checked_sub(1)?)?;
        let span = last - first + slot;
        (span.is_finite() && span > 0.0).then_some(span)
    }

    /// The summary at `level` of candles `slot` apart. Periods are aligned
    /// to the first candle's x, so a pan never changes them.
    pub(crate) fn summarize(&self, slot: f64, level: u32) -> Arc<Summary> {
        let period = slot * 2f64.powi(level as i32);
        let mut summary = Summary {
            level,
            period,
            ..Summary::default()
        };
        let n = self.len();
        // A row without a finite x has no place in time: left out.
        let Some(&x0) = self.x.iter().find(|x| x.is_finite()) else {
            return Arc::new(summary);
        };
        let mut current: Option<i64> = None;
        for i in 0..n {
            if !self.x[i].is_finite() {
                continue;
            }
            let bin = ((self.x[i] - x0) / period).floor() as i64;
            if current != Some(bin) {
                current = Some(bin);
                // Centred over the slots the period covers.
                summary
                    .x
                    .push(x0 + bin as f64 * period + 0.5 * (period - slot));
                summary.open.push(self.open[i]);
                summary.high.push(self.high[i]);
                summary.low.push(self.low[i]);
                summary.close.push(self.close[i]);
                summary.rows.push([i, i]);
            } else if let (Some(high), Some(low), Some(close), Some(rows)) = (
                summary.high.last_mut(),
                summary.low.last_mut(),
                summary.close.last_mut(),
                summary.rows.last_mut(),
            ) {
                *high = high.max(self.high[i]);
                *low = low.min(self.low[i]);
                *close = self.close[i];
                rows[1] = i;
            }
        }
        Arc::new(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_candle_is_not_summarised() {
        // 100 candles over 1000 px at 70 %: 7 px bodies.
        assert_eq!(level(1.0, 0.7, 100.0, 1000.0), 0);
        // 10,000 over 1000 px: 0.07 px; 2^6 = 64 slots make 4.5 px.
        assert_eq!(level(1.0, 0.7, 10_000.0, 1000.0), 6);
    }

    #[test]
    fn a_summary_takes_the_first_open_the_extremes_and_the_last_close() {
        let x = [0.0, 1.0, 2.0, 3.0, 4.0];
        let open = [10.0, 11.0, 12.0, 13.0, 14.0];
        let high = [15.0, 19.0, 16.0, 30.0, 18.0];
        let low = [9.0, 8.0, 7.0, 12.0, 13.0];
        let close = [11.0, 12.0, 13.0, 14.0, 15.0];
        let ohlc = Ohlc {
            x: &x,
            open: &open,
            high: &high,
            low: &low,
            close: &close,
        };
        let summary = ohlc.summarize(1.0, 1);
        assert_eq!(summary.period, 2.0);
        assert_eq!(summary.open, vec![10.0, 12.0, 14.0]);
        assert_eq!(summary.high, vec![19.0, 30.0, 18.0]);
        assert_eq!(summary.low, vec![8.0, 7.0, 13.0]);
        assert_eq!(summary.close, vec![12.0, 14.0, 15.0]);
        assert_eq!(summary.rows, vec![[0, 1], [2, 3], [4, 4]]);
        assert_eq!(summary.x, vec![0.5, 2.5, 4.5]);
        // A gap in x leaves its period out.
        let gapped = [0.0, 1.0, 6.0, 7.0, 8.0];
        let ohlc = Ohlc { x: &gapped, ..ohlc };
        assert_eq!(ohlc.summarize(1.0, 1).rows, vec![[0, 1], [2, 3], [4, 4]]);
        assert_eq!(ohlc.summarize(1.0, 2).rows, vec![[0, 1], [2, 3], [4, 4]]);
        assert_eq!(ohlc.summarize(1.0, 3).rows, vec![[0, 3], [4, 4]]);
    }
}
