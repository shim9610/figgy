//! [`MonotonicBuffer`]: a host-owned ring of evenly spaced samples that a
//! [`MonotonicGroup`](crate::MonotonicGroup) lends as its source.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use renderer::monotonic::{MonotonicElement, MonotonicRun, MonotonicSource};

/// A host's evenly spaced samples of a few channels, kept in one ring.
///
/// [`Self::push`] adds a chunk; past [`Self::retain`]'s cap the newest
/// samples overwrite the oldest in place, so the buffer never grows past the
/// cap, never shifts its samples and copies nothing but the chunk. Samples
/// are stored frame by frame (one sample of every channel side by side), so
/// a wrapped ring is lent as at most two contiguous runs.
///
/// It is a [`MonotonicSource`]: sample 0 is the oldest kept, at
/// [`Self::start`]. [`MonotonicGroup::from_buffer`](crate::MonotonicGroup::from_buffer)
/// lends it with its revision and the samples pushed since, so the plot
/// merges a push with an append and reduces again only when it must.
///
/// ```
/// # fn main() -> Result<(), egui_figure::Error> {
/// use egui_figure::MonotonicBuffer;
///
/// let mut buffer = MonotonicBuffer::<f32>::new(2, 0.0, 1e-3).retain(4);
/// buffer.push(&[&[1.0, 2.0, 3.0], &[10.0, 20.0, 30.0]])?;
/// buffer.push(&[&[4.0, 5.0], &[40.0, 50.0]])?;
/// // Five pushed, four kept: the first sample was dropped.
/// assert_eq!(buffer.len(), 4);
/// assert_eq!(buffer.start(), 1e-3);
/// // A chunk of one channel for this two-channel buffer is refused.
/// assert!(buffer.push(&[&[6.0]]).is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct MonotonicBuffer<T> {
    /// The buffer's issued number: a plot tells a buffer that replaced the
    /// one it reduced by it, even when their revisions match. `None` once
    /// the process-wide counter is exhausted (never in practice).
    issued: Option<u64>,
    /// Frames in ring order: frame `k` of the ring is
    /// `values[k * channels..(k + 1) * channels]`.
    values: Vec<T>,
    channels: usize,
    /// The column of each channel in a frame: `0..channels`.
    columns: Vec<usize>,
    /// The most frames kept; `None` keeps every frame.
    cap: Option<usize>,
    /// The ring index of the oldest kept frame.
    head: usize,
    /// The frames kept.
    len: usize,
    /// Every frame ever pushed.
    pushed: u64,
    start: f64,
    interval: f64,
    revision: u64,
    /// The frames the last push added, while they are all still kept.
    fresh: usize,
    /// `pushed` when the kept samples were last replaced (a chunk that
    /// overwrote every kept sample, or a new cap): samples pushed after it
    /// are an append of what a plot reduced at or after it.
    replaced_at: u64,
}

/// Issues a buffer's number (the "issued number" pattern of
/// `crates/renderer/ARCHITECTURE.md`): a process-wide counter with a
/// checked increment, so a number is never reused.
fn issue_buffer_number() -> Option<u64> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut next = NEXT.load(Ordering::Relaxed);
    loop {
        let after = next.checked_add(1)?;
        match NEXT.compare_exchange_weak(next, after, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(issued) => return Some(issued),
            Err(current) => next = current,
        }
    }
}

/// A clone is another buffer: its pushes diverge from the original's, so
/// it takes its own number.
impl<T: Clone> Clone for MonotonicBuffer<T> {
    fn clone(&self) -> Self {
        Self {
            issued: issue_buffer_number(),
            values: self.values.clone(),
            channels: self.channels,
            columns: self.columns.clone(),
            cap: self.cap,
            head: self.head,
            len: self.len,
            pushed: self.pushed,
            start: self.start,
            interval: self.interval,
            revision: self.revision,
            fresh: self.fresh,
            replaced_at: self.replaced_at,
        }
    }
}

impl<T: MonotonicElement> MonotonicBuffer<T> {
    /// An empty buffer of `channels` channels whose first sample will be at
    /// `start`, one sample every `interval`. It keeps every sample until
    /// [`Self::retain`] caps it.
    pub fn new(channels: usize, start: f64, interval: f64) -> Self {
        let channels = channels.max(1);
        Self {
            issued: issue_buffer_number(),
            values: Vec::new(),
            channels,
            columns: (0..channels).collect(),
            cap: None,
            head: 0,
            len: 0,
            pushed: 0,
            start,
            interval,
            revision: 0,
            fresh: 0,
            replaced_at: 0,
        }
    }

    /// Keeps at most `max_samples` samples per channel: a push past it
    /// drops the oldest. Called after pushes, it keeps the newest
    /// `max_samples` of the samples pushed so far (A8). The ring grows with
    /// the pushes up to the cap; nothing is reserved up front.
    pub fn retain(mut self, max_samples: usize) -> Self {
        let cap = max_samples.max(1);
        let keep = self.len.min(cap);
        let channels = self.channels;
        let mut kept = Vec::with_capacity(keep * channels);
        for (_, frames, at) in self.runs(self.len - keep..self.len) {
            kept.extend_from_slice(&self.values[at * channels..(at + frames) * channels]);
        }
        self.values = kept;
        self.cap = Some(cap);
        self.head = 0;
        self.len = keep;
        self.fresh = 0;
        self.revision += 2;
        self.replaced_at = self.pushed;
        self
    }

    /// Adds one chunk: `chunk[c]` holds the new samples of channel `c`, all
    /// of the same length (a longer one is cut to the shortest). Past the
    /// cap, the oldest samples are dropped by overwriting them.
    ///
    /// # Errors
    ///
    /// [`Error::ChannelCount`](crate::Error::ChannelCount) when the chunk
    /// holds another number of channels than the buffer: nothing is added.
    /// An empty chunk adds nothing and is not an error.
    pub fn push(&mut self, chunk: &[&[T]]) -> Result<(), crate::Error> {
        if chunk.len() != self.channels {
            return Err(crate::Error::ChannelCount {
                expected: self.channels,
                got: chunk.len(),
            });
        }
        let n = chunk.iter().map(|c| c.len()).min().unwrap_or(0);
        if n == 0 {
            return Ok(());
        }
        let channels = self.channels;
        // A chunk longer than the cap keeps only its newest frames.
        let skip = self.cap.map_or(0, |cap| n.saturating_sub(cap));
        // The ring grows with the pushes to exactly the cap, never past it.
        if let Some(cap) = self.cap {
            let grow = (n - skip).min(cap - self.len) * channels;
            self.values.reserve_exact(grow);
        }
        for i in skip..n {
            let frame = (0..channels).map(|c| chunk[c][i]);
            match self.cap {
                Some(cap) if self.len == cap => {
                    // Full: the new frame takes the oldest's place.
                    let at = self.head * channels;
                    for (slot, value) in self.values[at..at + channels].iter_mut().zip(frame) {
                        *slot = value;
                    }
                    self.head = (self.head + 1) % cap;
                }
                _ => {
                    self.values.extend(frame);
                    self.len += 1;
                }
            }
        }
        self.pushed += n as u64;
        // One push is one revision, merged by an append; a chunk that
        // replaced every kept sample is not an append of the last view.
        let appendable = n < self.len;
        self.fresh = if appendable { n } else { 0 };
        self.revision += if appendable { 1 } else { 2 };
        if !appendable {
            self.replaced_at = self.pushed;
        }
        Ok(())
    }

    /// The samples pushed since a plot reduced the buffer at `pushed`
    /// (its [`Self::pushed`] then), when they are an append of it: nothing
    /// replaced the kept samples since, and fewer are new than are kept.
    pub(crate) fn appended_since(&self, pushed: u64) -> Option<usize> {
        if pushed < self.replaced_at || pushed >= self.pushed {
            return None;
        }
        let new = usize::try_from(self.pushed - pushed).ok()?;
        (new < self.len).then_some(new)
    }

    /// The x of the oldest kept sample.
    pub fn start(&self) -> f64 {
        let dropped = self.pushed - self.len as u64;
        self.start + dropped as f64 * self.interval
    }

    /// The x of the newest sample, or [`Self::start`] when empty.
    pub fn newest(&self) -> f64 {
        self.start() + self.len.saturating_sub(1) as f64 * self.interval
    }

    /// Samples kept per channel.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether no sample is kept.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The cap set by [`Self::retain`].
    pub fn capacity(&self) -> Option<usize> {
        self.cap
    }

    /// Every sample ever pushed, per channel.
    pub fn pushed(&self) -> u64 {
        self.pushed
    }

    /// Moves on with every push: by one for a push the plot can merge, by
    /// two when the kept samples were replaced.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The buffer's issued number, for a plot to tell buffers apart.
    pub(crate) fn issued(&self) -> Option<u64> {
        self.issued
    }

    /// The samples the last push added, when the plot can merge them.
    pub fn fresh(&self) -> usize {
        self.fresh
    }

    /// The host memory the ring holds, in bytes.
    pub fn bytes(&self) -> usize {
        self.values.capacity() * std::mem::size_of::<T>()
    }

    /// The kept samples `range` as ring runs: `(first sample, frames, ring
    /// frame)`, at most two.
    fn runs(&self, range: Range<usize>) -> [(usize, usize, usize); 2] {
        let end = range.end.min(self.len);
        let start = range.start.min(end);
        let ring = self.cap.unwrap_or(self.len).max(1);
        let first = (self.head + start) % ring;
        let frames = end - start;
        // The run up to the end of the ring, then the rest from its start.
        let until_wrap = (ring - first).min(frames);
        [
            (start, until_wrap, first),
            (start + until_wrap, frames - until_wrap, 0),
        ]
    }
}

impl<T: MonotonicElement> MonotonicSource for MonotonicBuffer<T> {
    type Element = T;

    fn start(&self) -> f64 {
        MonotonicBuffer::start(self)
    }

    fn interval(&self) -> f64 {
        self.interval
    }

    fn len(&self) -> usize {
        self.len
    }

    fn channel_count(&self) -> usize {
        self.channels
    }

    fn lend(&self, range: Range<usize>, visit: &mut dyn FnMut(MonotonicRun<'_, T>)) {
        for (first, frames, at) in self.runs(range) {
            if frames > 0
                && let Some(run) = MonotonicRun::interleaved(
                    first,
                    frames,
                    &self.values,
                    self.channels,
                    &self.columns,
                    at,
                )
            {
                visit(run);
            }
        }
    }
}

/// The last samples a push added to a [`MonotonicBuffer`], lent as an
/// append: sample 0 is the first new one.
struct Tail<'a, T> {
    buffer: &'a MonotonicBuffer<T>,
    frames: usize,
}

impl<T: MonotonicElement> Tail<'_, T> {
    fn skipped(&self) -> usize {
        self.buffer.len - self.len()
    }
}

impl<T: MonotonicElement> MonotonicSource for Tail<'_, T> {
    type Element = T;

    fn start(&self) -> f64 {
        self.buffer.start() + self.skipped() as f64 * self.buffer.interval
    }

    fn interval(&self) -> f64 {
        self.buffer.interval
    }

    fn len(&self) -> usize {
        self.frames.min(self.buffer.len)
    }

    fn channel_count(&self) -> usize {
        self.buffer.channels
    }

    fn lend(&self, range: Range<usize>, visit: &mut dyn FnMut(MonotonicRun<'_, T>)) {
        let skipped = self.skipped();
        let end = range.end.min(self.len());
        let start = range.start.min(end);
        let buffer = self.buffer;
        for (first, frames, at) in buffer.runs(skipped + start..skipped + end) {
            if frames > 0
                && let Some(run) = MonotonicRun::interleaved(
                    first - skipped,
                    frames,
                    &buffer.values,
                    buffer.channels,
                    &buffer.columns,
                    at,
                )
            {
                visit(run);
            }
        }
    }
}

/// A buffer whose element type is erased, as a group holds it: it appends
/// the samples pushed since the plot last reduced it.
pub(crate) trait ErasedTail: Sync {
    /// The samples pushed since `pushed`, when they append (see
    /// [`MonotonicBuffer::appended_since`]).
    fn since(&self, pushed: u64) -> Option<usize>;

    /// Appends the samples pushed since `pushed` to the group's reduction.
    fn append_since(
        &self,
        chart: &mut renderer::MonotonicChart<'_>,
        group: &str,
        pushed: u64,
        options: renderer::monotonic::MonotonicAppend,
    ) -> renderer::Result<renderer::monotonic::MonotonicUpdate>;
}

impl<T: MonotonicElement + Sync> ErasedTail for MonotonicBuffer<T> {
    fn since(&self, pushed: u64) -> Option<usize> {
        self.appended_since(pushed)
    }

    fn append_since(
        &self,
        chart: &mut renderer::MonotonicChart<'_>,
        group: &str,
        pushed: u64,
        options: renderer::monotonic::MonotonicAppend,
    ) -> renderer::Result<renderer::monotonic::MonotonicUpdate> {
        let tail = Tail {
            buffer: self,
            frames: self.appended_since(pushed).unwrap_or(0),
        };
        chart.append_monotonic(group, &tail, options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Channel `c`'s kept samples in order, read through the ring.
    fn kept(buffer: &MonotonicBuffer<f32>, c: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for (_, frames, at) in buffer.runs(0..buffer.len) {
            for k in at..at + frames {
                out.push(buffer.values[k * buffer.channels + c]);
            }
        }
        out
    }

    /// The runs `lend` gives for `range`: `(first, frames)`.
    fn lent<S: MonotonicSource>(source: &S, range: Range<usize>) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        source.lend(range, &mut |run| out.push((run.first(), run.frames())));
        out
    }

    fn values(from: usize, n: usize) -> Vec<f32> {
        (from..from + n).map(|i| i as f32).collect()
    }

    #[test]
    fn a_push_adds_samples_and_moves_the_revision_by_one() {
        let mut buffer = MonotonicBuffer::<f32>::new(2, 10.0, 0.5);
        let r0 = buffer.revision();
        let (a, b) = (values(0, 3), values(100, 3));
        buffer.push(&[&a, &b]).expect("push");
        assert_eq!(buffer.len(), 3);
        assert_eq!(kept(&buffer, 0), a);
        assert_eq!(kept(&buffer, 1), b);
        assert_eq!(buffer.start(), 10.0);
        assert_eq!(buffer.newest(), 11.0);
        // The first push replaced everything (nothing was kept): not an
        // append.
        assert_eq!(buffer.revision(), r0 + 2);
        assert_eq!(buffer.fresh(), 0);
        let (a, b) = (values(3, 2), values(103, 2));
        buffer.push(&[&a, &b]).expect("push");
        assert_eq!(buffer.revision(), r0 + 3, "a push is one revision");
        assert_eq!(buffer.fresh(), 2, "and its samples are the fresh ones");
        assert_eq!(lent(&buffer, 0..5), vec![(0, 5)]);
    }

    #[test]
    fn a_push_past_the_cap_wraps_and_drops_the_oldest() {
        let mut buffer = MonotonicBuffer::<f32>::new(1, 0.0, 1.0).retain(5);
        buffer.push(&[&values(0, 4)]).expect("push");
        buffer.push(&[&values(4, 1)]).expect("push");
        // Full: the ring grew to the cap, and grows no further.
        let reserved = buffer.bytes();
        buffer.push(&[&values(5, 2)]).expect("push");
        assert_eq!(buffer.len(), 5);
        assert_eq!(kept(&buffer, 0), values(2, 5), "the oldest two dropped");
        assert_eq!(buffer.start(), 2.0);
        assert_eq!(buffer.newest(), 6.0);
        assert_eq!(buffer.pushed(), 7);
        assert_eq!(buffer.bytes(), reserved, "the ring never grows");
        // Wrapped: the kept samples are lent as two runs, numbered in order.
        assert_eq!(lent(&buffer, 0..5), vec![(0, 3), (3, 2)]);
        assert_eq!(lent(&buffer, 1..4), vec![(1, 2), (3, 1)]);
        assert_eq!(lent(&buffer, 3..9), vec![(3, 2)]);
        // A chunk longer than the cap keeps its newest samples and is no
        // append.
        let revision = buffer.revision();
        buffer.push(&[&values(7, 12)]).expect("push");
        assert_eq!(kept(&buffer, 0), values(14, 5));
        assert_eq!(buffer.revision(), revision + 2);
        assert_eq!(buffer.fresh(), 0);
    }

    #[test]
    fn the_fresh_samples_are_lent_from_zero_across_the_wrap() {
        let mut buffer = MonotonicBuffer::<f32>::new(1, 0.0, 1.0).retain(5);
        buffer.push(&[&values(0, 4)]).expect("push");
        buffer.push(&[&values(4, 3)]).expect("push");
        let tail = Tail {
            buffer: &buffer,
            frames: buffer.fresh(),
        };
        assert_eq!(MonotonicSource::len(&tail), 3);
        assert_eq!(MonotonicSource::start(&tail), 4.0);
        // The fresh samples 4, 5, 6 sit at ring frames 4, 0, 1.
        assert_eq!(lent(&tail, 0..3), vec![(0, 1), (1, 2)]);
    }
}
