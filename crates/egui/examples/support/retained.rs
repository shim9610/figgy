//! The live demos' host side: a [`MonotonicBuffer`] of `N` channels that
//! fills up to a target in chunks, then takes live samples at a rate while
//! its ring drops the oldest. The plot is lent the whole buffer; it keeps
//! only its envelope (M3), so the samples live here once.
//!
//! Included by the live examples with `#[path]`; not an example itself.

#![allow(dead_code)]

use egui_figure::{FiggyContext, MonotonicBuffer, MonotonicGroup};

/// What the last [`Retained::step`] added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing new.
    Idle,
    /// A chunk of the fill-up.
    Fill,
    /// Live samples at the end.
    Live,
}

/// A sine table: the signal is a few lookups and a hash per sample, so a
/// chunk of ten million fills in tens of milliseconds.
const TABLE: usize = 1 << 12;

pub struct Retained<const N: usize> {
    pub buffer: MonotonicBuffer<f32>,
    /// The samples kept per channel once filled.
    pub target: usize,
    /// The samples added per frame while filling.
    pub chunk: usize,
    /// Live samples per second once filled.
    pub rate: f64,
    owed: f64,
    /// The last step's kind.
    pub last: Step,
    /// Generation scratch, one per channel, reused every step.
    scratch: [Vec<f32>; N],
    table: [f32; TABLE],
}

impl<const N: usize> Retained<N> {
    /// An empty buffer that fills to `target` samples per channel in chunks
    /// of `chunk`, then takes `rate` samples per second. x is in seconds at
    /// `rate`.
    pub fn new(target: usize, chunk: usize, rate: f64) -> Self {
        let target = target.max(1);
        let rate = rate.max(1.0);
        Self {
            buffer: MonotonicBuffer::new(N, 0.0, 1.0 / rate).retain(target),
            target,
            chunk: chunk.max(1),
            rate,
            owed: 0.0,
            last: Step::Idle,
            scratch: std::array::from_fn(|_| Vec::new()),
            table: std::array::from_fn(|i| {
                (i as f64 / TABLE as f64 * std::f64::consts::TAU).sin() as f32
            }),
        }
    }

    /// Whether the history is still filling up to the target.
    pub fn filling(&self) -> bool {
        self.buffer.len() < self.target
    }

    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Channel `c`'s samples of the last step.
    pub fn last_chunk(&self, c: usize) -> &[f32] {
        &self.scratch[c]
    }

    /// The host memory the buffer and the scratch hold, in bytes.
    pub fn host_bytes(&self) -> usize {
        self.buffer.bytes() + self.scratch.iter().map(|s| s.capacity() * 4).sum::<usize>()
    }

    fn push(&mut self, n: usize) {
        let from = self.buffer.pushed() as usize;
        let table = &self.table;
        // One thread per channel generates the chunk; the push writes it
        // into the ring.
        std::thread::scope(|scope| {
            for (c, scratch) in self.scratch.iter_mut().enumerate() {
                scope.spawn(move || {
                    scratch.clear();
                    scratch.extend((from..from + n).map(|i| sample(table, c, i)));
                });
            }
        });
        let chunk: [&[f32]; N] = std::array::from_fn(|c| self.scratch[c].as_slice());
        self.buffer.push(&chunk);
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

    /// The plot's group. Live samples are merged as appends
    /// (`from_buffer`). A fill chunk is lent without its append, so the
    /// plot reduces the history again and its x range grows to show all of
    /// it (an append keeps the scale, M4).
    pub fn group(&self, name: &str) -> MonotonicGroup<'_> {
        if self.last == Step::Fill {
            MonotonicGroup::new(name, &self.buffer).revision(self.buffer.revision())
        } else {
            MonotonicGroup::from_buffer(name, &self.buffer)
        }
    }

    /// The status line: kept / target, the fill or live rate, the frame
    /// time, host RAM and the GPU pool.
    pub fn status(&self, ctx: &egui::Context, frame_ms: f64, shown: f64) -> String {
        let gpu = FiggyContext::get(ctx)
            .and_then(|figgy| figgy.gpu_memory_bytes().ok())
            .unwrap_or(0);
        let per_second = 1000.0 / frame_ms.max(1e-3);
        let phase = if self.filling() {
            format!(
                "filling {:.1}M per frame ({:.0}M/s)",
                self.chunk as f64 / 1e6,
                self.chunk as f64 * per_second / 1e6
            )
        } else {
            format!("live {:.0} samples/s", self.rate)
        };
        format!(
            "{:.1}M / {:.1}M samples × {N} ({:.0} s kept, {:.1} s shown), {phase}, {frame_ms:.1} ms/frame, host {:.0} MiB, GPU pool {:.1} MiB",
            self.len() as f64 / 1e6,
            self.target as f64 / 1e6,
            self.len() as f64 / self.rate,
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
