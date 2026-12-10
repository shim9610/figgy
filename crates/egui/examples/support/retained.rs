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

/// What the samples show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pattern {
    /// A slow swing, a faster tone and noise, in seconds.
    #[default]
    Signal,
    /// A verification pattern over the logical sample index `i` (x is `i`):
    /// see [`ruler`].
    Ruler,
}

/// The ruler's value at logical sample index `i`: a staircase `i mod 100`
/// (a straight 45° staircase at sample level, any missing, repeated or
/// shifted sample a visible break; zoomed out it fills `0..=99` exactly),
/// and at every multiple of `10^k` for `k` in 3..=8 a spike of
/// `100 + 20 k` (the largest such `k`), so each decade shows as spikes of
/// known height and spacing, on the tick that names its index.
pub fn ruler(i: u64) -> f32 {
    let mut decade = 0;
    let mut step = 1_000_u64;
    for k in 3..=8 {
        if i.is_multiple_of(step) {
            decade = k;
        }
        step *= 10;
    }
    if decade > 0 {
        (100 + 20 * decade) as f32
    } else {
        (i % 100) as f32
    }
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
    /// What the samples show.
    pub pattern: Pattern,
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
            pattern: Pattern::Signal,
            scratch: std::array::from_fn(|_| Vec::new()),
            table: std::array::from_fn(|i| {
                (i as f64 / TABLE as f64 * std::f64::consts::TAU).sin() as f32
            }),
        }
    }

    /// The samples as `pattern`. The ruler's x is the logical sample index
    /// (an interval of 1); the signal's is seconds at `rate`. Call before
    /// the first step.
    pub fn with_pattern(mut self, pattern: Pattern) -> Self {
        if pattern == Pattern::Ruler {
            self.buffer = MonotonicBuffer::new(N, 0.0, 1.0).retain(self.target);
        }
        self.pattern = pattern;
        self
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
        let pattern = self.pattern;
        // One thread per channel generates the chunk; the push writes it
        // into the ring.
        std::thread::scope(|scope| {
            for (c, scratch) in self.scratch.iter_mut().enumerate() {
                scope.spawn(move || {
                    scratch.clear();
                    match pattern {
                        Pattern::Signal => {
                            let seed = fmix32(c as u32 ^ 0x9E37_79B9);
                            scratch.extend((from..from + n).map(|i| sample(table, c, seed, i)));
                        }
                        Pattern::Ruler => {
                            scratch.extend((from..from + n).map(|i| ruler(i as u64)));
                        }
                    }
                });
            }
        });
        let chunk: [&[f32]; N] = std::array::from_fn(|c| self.scratch[c].as_slice());
        self.buffer
            .push(&chunk)
            .expect("a chunk holds every channel of the buffer");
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

/// murmur3's 32-bit finaliser: every input bit reaches every output bit,
/// so neighbouring indices give unrelated values (no sawtooth when zoomed
/// in to single samples).
fn fmix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h
}

/// Sample `i` of channel `c`: a slow swing, a faster tone and noise.
fn sample(table: &[f32; TABLE], c: usize, seed: u32, i: usize) -> f32 {
    let at = |period: usize| table[(i.wrapping_mul(TABLE) / period) % TABLE];
    // Seeded by the index and the channel (`seed`, the channel's hash).
    let h = fmix32(i as u32 ^ seed);
    let noise = (h >> 8) as f32 / 16_777_216.0 - 0.5;
    let offset = c as f32 * 2.5;
    offset
        + at(40_000_000 + c * 7_000_000)
        + 0.3 * at(400_000 + c * 90_000)
        + 0.15 * at(3_000)
        + 0.2 * noise
}
