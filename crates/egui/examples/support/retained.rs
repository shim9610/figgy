//! The live demos' host side: a retention buffer of `N` channels that fills
//! up to a target in chunks, then takes live samples at a rate, dropping the
//! oldest. The whole retained range is lent to the plot as its source; the
//! plot keeps only its envelope (M3), so the samples live here once.
//!
//! Included by the live examples with `#[path]`; not an example itself.

#![allow(dead_code)]

use egui_figure::{FiggyContext, MonotonicSlices};

/// What the last [`Retained::step`] added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing new.
    Idle,
    /// A chunk of the fill-up. The plot reduces the history again, so that
    /// its x range can grow to show all of it (an append keeps the scale,
    /// M4).
    Fill,
    /// Live samples at the end, merged by an append.
    Live,
}

/// A sine table: the signal is a few lookups and a hash per sample, so a
/// chunk of ten million fills in tens of milliseconds.
const TABLE: usize = 1 << 12;

/// The retention buffer. Each channel's samples are `data[c][first..]`; new
/// samples go on the end, the oldest are dropped by moving `first`, and the
/// dropped head is compacted away only when it reaches `headroom`, so a
/// frame copies nothing but its new samples.
pub struct Retained<const N: usize> {
    data: [Vec<f32>; N],
    first: usize,
    /// Samples produced so far per channel.
    produced: usize,
    /// The samples kept per channel once filled.
    pub target: usize,
    /// The samples added per frame while filling.
    pub chunk: usize,
    /// Live samples per second once filled.
    pub rate: f64,
    headroom: usize,
    owed: f64,
    fresh: usize,
    /// Moves on by one with every step that added samples.
    pub revision: u64,
    /// The last step's kind.
    pub last: Step,
    /// Seconds between samples.
    pub interval: f64,
    table: [f32; TABLE],
}

impl<const N: usize> Retained<N> {
    /// An empty buffer that fills to `target` samples per channel in chunks
    /// of `chunk`, then takes `rate` samples per second. x is in seconds at
    /// `rate`.
    pub fn new(target: usize, chunk: usize, rate: f64) -> Self {
        let target = target.max(1);
        let rate = rate.max(1.0);
        // Ten seconds of live samples, or a chunk, before a compaction.
        let headroom = chunk.max((rate * 10.0) as usize).max(1);
        Self {
            data: std::array::from_fn(|_| Vec::with_capacity(target + headroom)),
            first: 0,
            produced: 0,
            target,
            chunk: chunk.max(1),
            rate,
            headroom,
            owed: 0.0,
            fresh: 0,
            revision: 0,
            last: Step::Idle,
            interval: 1.0 / rate,
            table: std::array::from_fn(|i| {
                (i as f64 / TABLE as f64 * std::f64::consts::TAU).sin() as f32
            }),
        }
    }

    /// Whether the history is still filling up to the target.
    pub fn filling(&self) -> bool {
        self.len() < self.target
    }

    /// The samples kept per channel.
    pub fn len(&self) -> usize {
        self.data[0].len() - self.first
    }

    /// Channel `c`'s kept samples.
    pub fn kept(&self, c: usize) -> &[f32] {
        &self.data[c][self.first..]
    }

    /// Channel `c`'s samples added by the last step.
    pub fn fresh(&self, c: usize) -> &[f32] {
        let data = &self.data[c];
        &data[data.len() - self.fresh.min(self.len())..]
    }

    /// The x of the oldest kept sample.
    pub fn start(&self) -> f64 {
        (self.produced - self.len()) as f64 * self.interval
    }

    /// The x of the newest sample.
    pub fn newest(&self) -> f64 {
        self.produced.saturating_sub(1) as f64 * self.interval
    }

    /// The host memory the buffer holds, in bytes.
    pub fn host_bytes(&self) -> usize {
        self.data.iter().map(|c| c.capacity() * 4).sum()
    }

    fn push(&mut self, n: usize) {
        let from = self.produced;
        let table = &self.table;
        // One thread per channel, each writing straight onto its channel.
        std::thread::scope(|scope| {
            for (c, data) in self.data.iter_mut().enumerate() {
                scope.spawn(move || data.extend((from..from + n).map(|i| sample(table, c, i))));
            }
        });
        self.produced += n;
        self.fresh = n;
        let over = self.len().saturating_sub(self.target);
        self.first += over;
        if self.first >= self.headroom {
            for data in &mut self.data {
                data.drain(..self.first);
            }
            self.first = 0;
        }
        self.revision += 1;
    }

    /// One frame of `dt` seconds: a chunk while filling, else the live
    /// samples due.
    pub fn step(&mut self, dt: f64) -> Step {
        self.last = if self.filling() {
            self.push(self.chunk.min(self.target - self.len()));
            Step::Fill
        } else {
            self.owed += self.rate * dt.clamp(0.0, 0.1);
            let n = self.owed.floor() as usize;
            self.owed -= n as f64;
            if n > 0 {
                self.push(n);
                Step::Live
            } else {
                Step::Idle
            }
        };
        self.last
    }

    /// The source over every kept sample, and the appended samples of a
    /// live step (`None` while filling: the plot reduces it all again).
    pub fn sources<'a>(
        &self,
        kept: &'a [&'a [f32]; N],
        fresh: &'a [&'a [f32]; N],
    ) -> (MonotonicSlices<'a, f32>, Option<MonotonicSlices<'a, f32>>) {
        let source = MonotonicSlices::new(self.start(), self.interval, kept);
        let appended =
            (self.last == Step::Live).then(|| MonotonicSlices::new(0.0, self.interval, fresh));
        (source, appended)
    }

    /// The status line: kept / target, the fill rate or the live rate, the
    /// frame time, host RAM and the GPU pool.
    pub fn status(&self, ctx: &egui::Context, frame_ms: f64, shown: f64) -> String {
        let gpu = FiggyContext::get(ctx)
            .and_then(|figgy| figgy.gpu_memory_bytes().ok())
            .unwrap_or(0);
        let phase = if self.filling() {
            format!("filling {:.1}M per frame", self.chunk as f64 / 1e6)
        } else {
            format!("live {:.0} samples/s", self.rate)
        };
        format!(
            "{:.1}M / {:.1}M samples × {N} ({:.0} s kept, {:.1} s shown), {phase}, {frame_ms:.1} ms/frame, host {:.0} MiB, GPU pool {:.1} MiB",
            self.len() as f64 / 1e6,
            self.target as f64 / 1e6,
            self.len() as f64 * self.interval,
            shown,
            self.host_bytes() as f64 / 1048576.0,
            gpu as f64 / 1048576.0,
        )
    }
}

/// Sample `i` of channel `c`: a slow swing, a faster tone and noise.
fn sample(table: &[f32; TABLE], c: usize, i: usize) -> f32 {
    let at = |period: usize| table[(i.wrapping_mul(TABLE) / period) % TABLE];
    let mut h = (i as u32 ^ (c as u32).wrapping_mul(0x9E37_79B1)).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    let noise = (h >> 8) as f32 / 16_777_216.0 - 0.5;
    let offset = c as f32 * 2.5;
    offset
        + at(40_000_000 + c * 7_000_000)
        + 0.3 * at(400_000 + c * 90_000)
        + 0.15 * at(3_000)
        + 0.2 * noise
}
