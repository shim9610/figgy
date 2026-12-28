//! The order, pace and outcome of a browser renderer's asynchronous
//! pipeline compiles (#299). The browser side that issues the compiles is
//! `browser_compile::CompileQueue`.
//!
//! A browser compiles the render pipelines of a renderer's shader set in
//! the background. Issuing them all at once made a pipeline the screen
//! needs wait behind every one issued before it, since the browser works
//! in issue order. This schedule keeps at most [`CompileSchedule::limit`]
//! compiles in flight ([`compile_limit`]), issues what the screen asks for
//! ([`CompileSchedule::prioritize`]) before what it does not, and records
//! how each compile ended, so a frame draws a series only once its
//! pipelines are ready and a later synchronous creation finds them in the
//! browser's cache. An issued compile is never cancelled.
//!
//! Every scheduled compile ends in exactly one [`CompileOutcome`]. A waiter
//! is handed the indices it waits for and reads each outcome, so a wait
//! always ends: the browser settles every `createRenderPipelineAsync`
//! promise (it resolves on success and on device loss, and rejects with a
//! `GPUPipelineError` otherwise), device loss ends every compile not
//! settled yet, an upgrade supersedes the compiles it no longer issues, and
//! dropping the queue cancels the rest.
//!
//! It holds no GPU object and runs on every target, so its rules are tested
//! without a browser.

use std::collections::VecDeque;

use crate::shader_assembly::AssemblySet;

/// How long after the start of the last screen frame the background
/// compiles stay held (#299): a compile no frame asked for is issued only
/// once the page has drawn nothing for this long and the GPU has finished
/// the work submitted so far, so the browser's GPU process does not compile
/// the rest of the shader set between the frames of a pan or zoom, nor
/// while a long frame is still on the GPU. What a frame needs is issued at
/// once, as before.
pub(crate) const BACKGROUND_IDLE_MS: f64 = 250.0;

/// Compiles in flight when the platform does not report its core count.
pub(crate) const FALLBACK_COMPILE_LIMIT: usize = 4;

/// How many compiles a renderer keeps in flight (#299): the number of
/// logical cores the platform reports (`navigator.hardwareConcurrency` in a
/// browser), or [`FALLBACK_COMPILE_LIMIT`] when it reports none, zero or a
/// value that is not a positive whole number.
pub(crate) fn compile_limit(hardware_concurrency: Option<f64>) -> usize {
    match hardware_concurrency {
        Some(cores) if cores.is_finite() && cores >= 1.0 => cores as usize,
        _ => FALLBACK_COMPILE_LIMIT,
    }
}

/// Why the browser rejected a compile: the `reason` of the
/// `GPUPipelineError` it rejected with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RejectReason {
    /// `"validation"`: the descriptor or shader is invalid for the device.
    Validation,
    /// `"internal"`: the implementation failed, for example out of memory.
    Internal,
    /// The rejection was not a `GPUPipelineError` (a call that threw).
    Other,
}

impl RejectReason {
    /// The reason a `GPUPipelineError` carries, by its `reason` string.
    pub(crate) fn from_pipeline_error(reason: Option<&str>) -> Self {
        match reason {
            Some("validation") => Self::Validation,
            Some("internal") => Self::Internal,
            _ => Self::Other,
        }
    }
}

/// How one scheduled compile ended. Each compile ends in exactly one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CompileOutcome {
    /// The browser resolved the compile: a synchronous creation of the same
    /// pipeline is a cache hit.
    Ready,
    /// The browser rejected the compile. A draw that needs the pipeline
    /// creates it, which reports the error through the usual path.
    Rejected {
        reason: RejectReason,
        message: String,
    },
    /// The device was lost before the compile settled. The renderer's
    /// device-loss handling owns what follows.
    DeviceLost,
    /// Not issued: the renderer moved to the other shader set first, and
    /// the compile at index `by` of that set replaces it.
    Superseded { by: usize },
    /// Not issued: the renderer moved to the other shader set first, and
    /// that set has no compile with this label.
    Retired,
    /// The queue was dropped (its renderer is gone) before the compile
    /// settled.
    Cancelled,
}

/// Where one pipeline's compile is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CompileState {
    /// Not issued yet.
    Waiting,
    /// Issued, not settled.
    Compiling,
    /// Ended, for good.
    Settled(CompileOutcome),
}

/// What a frame may do with the pipelines that carry one label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelReadiness {
    /// No compile of this label is scheduled: the draw creates it as it
    /// always did.
    Untracked,
    /// Every compile of the label is ready: draw.
    Ready,
    /// At least one is still waiting or compiling: leave the series out.
    Pending,
    /// Every compile has ended and at least one did not end ready
    /// (rejected, device lost, retired or cancelled): draw, so the
    /// synchronous creation reports the error through the usual path. A
    /// frame never waits on it.
    Ended,
}

/// One scheduled compile: one pipeline descriptor of one shader set.
#[derive(Debug)]
pub(crate) struct ScheduledCompile {
    pub(crate) set: AssemblySet,
    /// The pipeline label (`figgy line columnar pipeline`).
    pub(crate) label: String,
    /// The progress stage it reports under (`precise line`).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) stage: &'static str,
    pub(crate) state: CompileState,
    /// The last frame that needed this pipeline ([`CompileSchedule::begin_frame`]).
    wanted: u64,
    /// A pick pipeline compiled ahead of a chart's first pick (#363,
    /// [`CompileSchedule::push_pick`]): not a draw's, so the screen's
    /// counts, waits and failures leave it out; its pick waits for it by
    /// its label.
    pub(crate) pick: bool,
    /// Something waits for it: a frame, a pick or a prewarm moved it
    /// ahead ([`CompileSchedule::prioritize`],
    /// [`CompileSchedule::push_pick`]). Only the others are held while
    /// frames are drawn ([`CompileSchedule::hold_background`]).
    urgent: bool,
}

/// Counts of compiles, by how they stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) total: usize,
    pub(crate) ready: usize,
    /// Waiting or in flight.
    pub(crate) compiling: usize,
    /// Ended other than ready (rejected, device lost, cancelled).
    pub(crate) failed: usize,
}

/// Which compiles a count or a wait covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// The ones the last frame needed.
    Screen,
    /// Every one of the set.
    All,
}

/// What a waiter learns about one compile it waits for, following a
/// superseded compile to the one that replaced it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WaitStep {
    /// Still waiting or compiling (the index is the compile, after
    /// following any supersession).
    Pending(usize),
    /// Ended with this outcome (never [`CompileOutcome::Superseded`]).
    Ended(CompileOutcome),
}

/// The compiles of one renderer, in the order they are to be issued.
#[derive(Debug)]
pub(crate) struct CompileSchedule {
    limit: usize,
    in_flight: usize,
    /// The most compiles ever in flight at once.
    peak: usize,
    /// Every compile ever scheduled, by index. The order of issue is
    /// `waiting`'s.
    compiles: Vec<ScheduledCompile>,
    /// Indices into `compiles` not issued yet, next first.
    waiting: VecDeque<usize>,
    /// Compiles that have ended so far, for a frame that waits on one.
    settled: u64,
    /// Whether the device was lost: nothing is issued after it.
    lost: bool,
    /// The current frame, for [`ScheduledCompile::wanted`]; 0 before any.
    frame: u64,
    /// Until when, in the clock [`Self::hold_background`] was given, a
    /// compile nothing waits for is not issued; `None` once released.
    held_until: Option<f64>,
}

impl CompileSchedule {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            in_flight: 0,
            peak: 0,
            compiles: Vec::new(),
            waiting: VecDeque::new(),
            settled: 0,
            lost: false,
            frame: 0,
            held_until: None,
        }
    }

    /// A screen frame starts: the pipelines it needs are marked with
    /// [`Self::mark_wanted`], and only those count as the screen's.
    pub(crate) fn begin_frame(&mut self) {
        self.frame += 1;
    }

    /// A screen frame was drawn at `now_ms`: hold the compiles nothing
    /// waits for until [`BACKGROUND_IDLE_MS`] after it. Urgent ones are
    /// issued as before.
    pub(crate) fn hold_background(&mut self, now_ms: f64) {
        self.held_until = Some(now_ms + BACKGROUND_IDLE_MS);
    }

    /// At `now_ms`: `None` when nothing is held, or how many milliseconds
    /// of the hold are left, 0 once it has passed. A passed hold stays until
    /// [`Self::release_background`]: the queue releases it only once the GPU
    /// has finished the frames' work, so a frame longer than the hold does
    /// not let the compiles in behind it.
    pub(crate) fn background_held_for(&self, now_ms: f64) -> Option<f64> {
        self.held_until.map(|until| (until - now_ms).max(0.0))
    }

    /// Issue the held background compiles again.
    pub(crate) fn release_background(&mut self) {
        self.held_until = None;
    }

    /// Whether the next waiting compile is held: nothing waits for it and
    /// a frame was drawn less than [`BACKGROUND_IDLE_MS`] ago.
    pub(crate) fn next_is_held(&self) -> bool {
        self.held_until.is_some()
            && self
                .waiting
                .front()
                .is_some_and(|&index| !self.compiles[index].urgent)
    }

    /// The current frame needs the pipelines of `set` labelled `label`.
    pub(crate) fn mark_wanted(&mut self, set: AssemblySet, label: &str) {
        let frame = self.frame;
        for compile in &mut self.compiles {
            if compile.set == set && compile.label == label {
                compile.wanted = frame;
            }
        }
    }

    /// The label of each compile of `set` the last frame needed, once per
    /// compile. Only the browser's export reads it.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn for_each_wanted(&self, set: AssemblySet, mut each: impl FnMut(&str)) {
        for compile in &self.compiles {
            if self.in_scope(compile, set, Scope::Screen) {
                each(&compile.label);
            }
        }
    }

    /// Whether compile `index` is in `scope` for `set`: of the set, and for
    /// [`Scope::Screen`] needed by the last frame.
    fn in_scope(&self, compile: &ScheduledCompile, set: AssemblySet, scope: Scope) -> bool {
        compile.set == set
            && !compile.pick
            && match scope {
                Scope::All => true,
                Scope::Screen => self.frame > 0 && compile.wanted == self.frame,
            }
    }

    /// Where the compiles of `set` in `scope` stand: `Ok(true)` while one is
    /// waiting or compiling, `Ok(false)` once all have ended ready, or the
    /// first that ended otherwise (with its index), superseded and retired
    /// compiles aside.
    pub(crate) fn scope_state(
        &self,
        set: AssemblySet,
        scope: Scope,
    ) -> Result<bool, (usize, CompileOutcome)> {
        let mut pending = false;
        for (index, compile) in self.compiles.iter().enumerate() {
            if !self.in_scope(compile, set, scope) {
                continue;
            }
            match &compile.state {
                CompileState::Waiting | CompileState::Compiling => pending = true,
                CompileState::Settled(
                    CompileOutcome::Ready
                    | CompileOutcome::Superseded { .. }
                    | CompileOutcome::Retired,
                ) => {}
                CompileState::Settled(outcome) => return Err((index, outcome.clone())),
            }
        }
        Ok(pending)
    }

    /// Each compile of `set` that ended other than ready, superseded or
    /// retired, in schedule order.
    pub(crate) fn for_each_failure(
        &self,
        set: AssemblySet,
        mut each: impl FnMut(&ScheduledCompile, &CompileOutcome),
    ) {
        for compile in self
            .compiles
            .iter()
            .filter(|compile| compile.set == set && !compile.pick)
        {
            if let CompileState::Settled(outcome) = &compile.state
                && !matches!(
                    outcome,
                    CompileOutcome::Ready
                        | CompileOutcome::Superseded { .. }
                        | CompileOutcome::Retired
                )
            {
                each(compile, outcome);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn limit(&self) -> usize {
        self.limit
    }

    #[cfg(test)]
    pub(crate) fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// The most compiles that were ever in flight at once.
    #[cfg(test)]
    pub(crate) fn peak_in_flight(&self) -> usize {
        self.peak
    }

    /// Compiles that have ended so far. It only grows.
    pub(crate) fn settled(&self) -> u64 {
        self.settled
    }

    /// Whether any compile is waiting or in flight.
    pub(crate) fn busy(&self) -> bool {
        self.in_flight > 0 || !self.waiting.is_empty()
    }

    pub(crate) fn compile(&self, index: usize) -> &ScheduledCompile {
        &self.compiles[index]
    }

    /// The shader set the queue serves now, `None` before anything is
    /// scheduled: the set of the newest compile. A renderer schedules only
    /// for its current set and never goes back (an upgrade schedules the
    /// full set before superseding the basic one), so the newest compile
    /// names it. A readiness handle (#315) reads it instead of the
    /// renderer's own set, which it cannot borrow.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn current_set(&self) -> Option<AssemblySet> {
        self.compiles.last().map(|compile| compile.set)
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn len(&self) -> usize {
        self.compiles.len()
    }

    /// Schedule one compile after every waiting one; its index. After the
    /// device was lost it ends at once as [`CompileOutcome::DeviceLost`].
    pub(crate) fn push(&mut self, set: AssemblySet, label: String, stage: &'static str) -> usize {
        self.push_compile(set, label, stage, false)
    }

    /// Schedule a pick pipeline (#363, #381) ahead of every waiting
    /// compile, the way [`Self::prioritize`] moves one; its index. Labelled
    /// by its pipeline label, so [`Self::readiness`] and [`Self::wait_index`] find
    /// it; the screen's counts, waits and failures leave it out.
    pub(crate) fn push_pick(&mut self, set: AssemblySet, label: String) -> usize {
        let index = self.push_compile(set, label, "picking", true);
        if let Some(position) = self.waiting.iter().position(|&waiting| waiting == index) {
            self.waiting.remove(position);
            self.waiting.push_front(index);
        }
        self.compiles[index].urgent = true;
        index
    }

    /// The last compile of `set` labelled `label`, for a waiter.
    pub(crate) fn wait_index(&self, set: AssemblySet, label: &str) -> Option<usize> {
        self.compiles
            .iter()
            .rposition(|compile| compile.set == set && compile.label == label)
    }

    fn push_compile(
        &mut self,
        set: AssemblySet,
        label: String,
        stage: &'static str,
        pick: bool,
    ) -> usize {
        let index = self.compiles.len();
        let state = if self.lost {
            self.settled += 1;
            CompileState::Settled(CompileOutcome::DeviceLost)
        } else {
            self.waiting.push_back(index);
            CompileState::Waiting
        };
        self.compiles.push(ScheduledCompile {
            set,
            label,
            stage,
            state,
            wanted: 0,
            pick,
            urgent: false,
        });
        index
    }

    /// The next compile to issue, marked compiling, while fewer than the
    /// limit are in flight; `None` when the limit is reached, nothing
    /// waits, or the next is a background compile held by a recent frame
    /// ([`Self::next_is_held`]).
    pub(crate) fn issue_next(&mut self) -> Option<usize> {
        if self.in_flight >= self.limit || self.next_is_held() {
            return None;
        }
        let index = self.waiting.pop_front()?;
        self.compiles[index].state = CompileState::Compiling;
        self.in_flight += 1;
        self.peak = self.peak.max(self.in_flight);
        Some(index)
    }

    /// Record how issued compile `index` ended. A compile that already
    /// ended (device loss got there first) keeps its outcome.
    pub(crate) fn settle(&mut self, index: usize, outcome: CompileOutcome) {
        let compile = &mut self.compiles[index];
        if compile.state != CompileState::Compiling {
            return;
        }
        compile.state = CompileState::Settled(outcome);
        self.in_flight -= 1;
        self.settled += 1;
    }

    /// End every compile not ended yet with `outcome`, and issue nothing
    /// more.
    fn end_all(&mut self, outcome: &CompileOutcome) {
        for compile in &mut self.compiles {
            if matches!(
                compile.state,
                CompileState::Waiting | CompileState::Compiling
            ) {
                compile.state = CompileState::Settled(outcome.clone());
                self.settled += 1;
            }
        }
        self.waiting.clear();
        self.in_flight = 0;
    }

    /// The device was lost: every compile not ended yet ends as
    /// [`CompileOutcome::DeviceLost`], and any scheduled later does too.
    pub(crate) fn device_lost(&mut self) {
        self.lost = true;
        self.end_all(&CompileOutcome::DeviceLost);
    }

    /// The queue is going away: every compile not ended yet ends as
    /// [`CompileOutcome::Cancelled`].
    pub(crate) fn cancel_all(&mut self) {
        self.end_all(&CompileOutcome::Cancelled);
    }

    /// Move every waiting compile of `set` labelled `label` ahead of all
    /// other waiting ones; an issued one is left as it is. Returns whether
    /// one moved.
    pub(crate) fn prioritize(&mut self, set: AssemblySet, label: &str) -> bool {
        let mut moved = 0;
        let mut i = 0;
        while i < self.waiting.len() {
            let index = self.waiting[i];
            let compile = &self.compiles[index];
            if compile.set == set && compile.label == label && i >= moved {
                self.waiting.remove(i);
                self.waiting.insert(moved, index);
                self.compiles[index].urgent = true;
                moved += 1;
            }
            i += 1;
        }
        moved > 0
    }

    /// The renderer moved from `from` to `to`, whose compiles are already
    /// scheduled: every compile of `from` not issued yet ends as superseded
    /// by the compile of `to` with its label, or as retired when `to` has
    /// none. Issued ones run to the end.
    pub(crate) fn supersede(&mut self, from: AssemblySet, to: AssemblySet) {
        let compiles = &mut self.compiles;
        let mut ended = 0;
        self.waiting.retain(|&index| {
            if compiles[index].set != from {
                return true;
            }
            let label = &compiles[index].label;
            let outcome = match compiles
                .iter()
                .position(|other| other.set == to && other.label == *label)
            {
                Some(by) => CompileOutcome::Superseded { by },
                None => CompileOutcome::Retired,
            };
            compiles[index].state = CompileState::Settled(outcome);
            ended += 1;
            false
        });
        self.settled += ended;
    }

    /// Where a waiter stands with compile `index`, following a superseded
    /// compile to the one that replaced it.
    pub(crate) fn wait_step(&self, mut index: usize) -> WaitStep {
        // A supersession points at a compile scheduled later, so the chain
        // only moves forward and ends.
        loop {
            match &self.compiles[index].state {
                CompileState::Waiting | CompileState::Compiling => return WaitStep::Pending(index),
                CompileState::Settled(CompileOutcome::Superseded { by }) if *by > index => {
                    index = *by;
                }
                CompileState::Settled(CompileOutcome::Superseded { .. }) => {
                    return WaitStep::Ended(CompileOutcome::Retired);
                }
                CompileState::Settled(outcome) => return WaitStep::Ended(outcome.clone()),
            }
        }
    }

    /// The compiles of `set` in `scope`, a waiting compile counted as
    /// compiling and every other ending but a supersession or retirement
    /// counted as failed.
    pub(crate) fn counts(&self, set: AssemblySet, scope: Scope) -> Counts {
        let mut counts = Counts::default();
        for compile in &self.compiles {
            if !self.in_scope(compile, set, scope) {
                continue;
            }
            match &compile.state {
                CompileState::Settled(CompileOutcome::Ready) => counts.ready += 1,
                CompileState::Settled(
                    CompileOutcome::Superseded { .. } | CompileOutcome::Retired,
                ) => continue,
                CompileState::Settled(_) => counts.failed += 1,
                CompileState::Waiting | CompileState::Compiling => counts.compiling += 1,
            }
            counts.total += 1;
        }
        counts
    }

    /// What a frame may do with the pipelines of `set` labelled `label`.
    pub(crate) fn readiness(&self, set: AssemblySet, label: &str) -> LabelReadiness {
        let mut tracked = false;
        let mut all_ready = true;
        for compile in &self.compiles {
            if compile.set != set || compile.label != label {
                continue;
            }
            tracked = true;
            match &compile.state {
                CompileState::Waiting | CompileState::Compiling => {
                    return LabelReadiness::Pending;
                }
                CompileState::Settled(CompileOutcome::Ready) => {}
                CompileState::Settled(_) => all_ready = false,
            }
        }
        match (tracked, all_ready) {
            (false, _) => LabelReadiness::Untracked,
            (true, true) => LabelReadiness::Ready,
            (true, false) => LabelReadiness::Ended,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "figgy line columnar pipeline";
    const FIELD: &str = "figgy field columnar pipeline";

    fn schedule(limit: usize, labels: &[&str]) -> CompileSchedule {
        let mut schedule = CompileSchedule::new(limit);
        for label in labels {
            schedule.push(AssemblySet::Basic, (*label).to_owned(), "stage");
        }
        schedule
    }

    fn rejected(reason: RejectReason) -> CompileOutcome {
        CompileOutcome::Rejected {
            reason,
            message: "rejected".to_owned(),
        }
    }

    /// #363: a pick pipeline scheduled ahead of a chart's first pick
    /// is issued before every waiting draw compile, is left out of the
    /// screen's counts, waits and failures, and its pick finds it by label
    /// and waits for it to end.
    #[test]
    fn a_pick_compile_goes_first_and_stays_out_of_the_screen_counts() {
        const PICK: &str = "figgy GPU pick nearest-datum pipeline";
        let mut schedule = schedule(1, &[LINE, FIELD]);
        let first = schedule.issue_next().unwrap();
        assert_eq!(schedule.compile(first).label, LINE);
        assert_eq!(
            schedule.readiness(AssemblySet::Basic, PICK),
            LabelReadiness::Untracked
        );
        assert_eq!(schedule.wait_index(AssemblySet::Basic, PICK), None);
        let pick = schedule.push_pick(AssemblySet::Basic, PICK.to_owned());
        assert_eq!(schedule.wait_index(AssemblySet::Basic, PICK), Some(pick));
        assert_eq!(schedule.wait_index(AssemblySet::Full, PICK), None);
        assert_eq!(
            schedule.readiness(AssemblySet::Basic, PICK),
            LabelReadiness::Pending
        );
        let all = schedule.counts(AssemblySet::Basic, Scope::All);
        assert_eq!((all.total, all.compiling), (2, 2), "{all:?}");
        // The issued draw compile keeps its slot; the pick is next.
        assert_eq!(schedule.issue_next(), None);
        schedule.settle(first, CompileOutcome::Ready);
        assert_eq!(schedule.issue_next(), Some(pick));
        assert_eq!(schedule.wait_step(pick), WaitStep::Pending(pick));
        schedule.settle(pick, rejected(RejectReason::Internal));
        assert_eq!(
            schedule.wait_step(pick),
            WaitStep::Ended(rejected(RejectReason::Internal))
        );
        assert_eq!(
            schedule.readiness(AssemblySet::Basic, PICK),
            LabelReadiness::Ended
        );
        // Its failure is not the screen's: the frame's waits and failures
        // see the draw compiles only.
        assert_eq!(
            schedule.scope_state(AssemblySet::Basic, Scope::All),
            Ok(true)
        );
        let mut failures = 0;
        schedule.for_each_failure(AssemblySet::Basic, |_, _| failures += 1);
        assert_eq!(failures, 0);
        let field = schedule.issue_next().unwrap();
        assert_eq!(schedule.compile(field).label, FIELD);
        schedule.settle(field, CompileOutcome::Ready);
        assert_eq!(
            schedule.scope_state(AssemblySet::Basic, Scope::All),
            Ok(false)
        );
        let all = schedule.counts(AssemblySet::Basic, Scope::All);
        assert_eq!((all.total, all.ready, all.failed), (2, 2, 0), "{all:?}");
        // A second compile of the label is the one a waiter follows.
        let again = schedule.push_pick(AssemblySet::Basic, PICK.to_owned());
        assert_eq!(schedule.wait_index(AssemblySet::Basic, PICK), Some(again));
    }

    /// The core count when it is reported, the fallback when it is not.
    #[test]
    fn the_limit_is_the_core_count_or_the_fallback() {
        assert_eq!(compile_limit(Some(8.0)), 8);
        assert_eq!(compile_limit(Some(1.0)), 1);
        assert_eq!(compile_limit(Some(12.9)), 12);
        for missing in [
            None,
            Some(0.0),
            Some(-2.0),
            Some(0.5),
            Some(f64::NAN),
            Some(f64::INFINITY),
        ] {
            assert_eq!(
                compile_limit(missing),
                FALLBACK_COMPILE_LIMIT,
                "{missing:?}"
            );
        }
        assert_eq!(CompileSchedule::new(0).limit(), 1);
    }

    /// A `GPUPipelineError` reason maps to its kind; anything else is other.
    #[test]
    fn a_rejection_is_classified_by_its_pipeline_error_reason() {
        assert_eq!(
            RejectReason::from_pipeline_error(Some("validation")),
            RejectReason::Validation
        );
        assert_eq!(
            RejectReason::from_pipeline_error(Some("internal")),
            RejectReason::Internal
        );
        for other in [None, Some(""), Some("Validation"), Some("oom")] {
            assert_eq!(
                RejectReason::from_pipeline_error(other),
                RejectReason::Other
            );
        }
    }

    /// Never more than the limit in flight, however the compiles settle,
    /// and every compile ends.
    #[test]
    fn the_in_flight_count_never_exceeds_the_limit() {
        let labels: Vec<String> = (0..40).map(|i| format!("pipeline {i}")).collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        for limit in [1, 3, 4, 16] {
            let mut s = schedule(limit, &refs);
            let mut flying = Vec::new();
            let mut step = 0usize;
            loop {
                while let Some(index) = s.issue_next() {
                    flying.push(index);
                }
                assert!(s.in_flight() <= limit);
                assert_eq!(s.in_flight(), flying.len());
                if flying.is_empty() {
                    break;
                }
                // Settle an arbitrary one, sometimes as a rejection.
                let index = flying.remove(step % flying.len());
                let outcome = match step % 7 {
                    0 => rejected(RejectReason::Validation),
                    3 => rejected(RejectReason::Internal),
                    _ => CompileOutcome::Ready,
                };
                s.settle(index, outcome);
                step += 1;
            }
            assert!(!s.busy());
            assert_eq!(s.peak_in_flight(), limit.min(labels.len()));
            assert_eq!(s.settled(), labels.len() as u64);
            let Counts {
                total,
                ready,
                compiling,
                failed,
            } = s.counts(AssemblySet::Basic, Scope::All);
            assert_eq!((total, compiling), (labels.len(), 0));
            assert_eq!(ready + failed, total);
            assert!(failed > 0);
        }
    }

    /// A pipeline a screen asks for while others compile is issued before
    /// every background one still waiting; issued ones are not touched.
    #[test]
    fn a_requested_pipeline_is_issued_before_the_background_ones() {
        let mut s = schedule(2, &["a", "b", LINE, "c", "d", FIELD, "e"]);
        assert_eq!(s.issue_next(), Some(0));
        assert_eq!(s.issue_next(), Some(1));
        assert_eq!(s.issue_next(), None);
        assert!(s.prioritize(AssemblySet::Basic, FIELD));
        assert!(!s.prioritize(AssemblySet::Full, FIELD));
        // A label already issued does not move.
        assert!(!s.prioritize(AssemblySet::Basic, "a"));
        s.settle(0, CompileOutcome::Ready);
        assert_eq!(s.issue_next(), Some(5), "the field is next");
        s.settle(1, CompileOutcome::Ready);
        assert_eq!(s.issue_next(), Some(2));
        assert_eq!(
            s.readiness(AssemblySet::Basic, FIELD),
            LabelReadiness::Pending
        );
        s.settle(5, CompileOutcome::Ready);
        assert_eq!(
            s.readiness(AssemblySet::Basic, FIELD),
            LabelReadiness::Ready
        );
        assert_eq!(
            s.readiness(AssemblySet::Basic, "nothing"),
            LabelReadiness::Untracked
        );
        assert_eq!(
            s.readiness(AssemblySet::Full, FIELD),
            LabelReadiness::Untracked
        );
    }

    /// A label is ready only when every compile carrying it is; one that
    /// ended otherwise makes it ended, which a frame draws and never waits
    /// on.
    #[test]
    fn a_label_waits_until_all_its_compiles_ended() {
        let mut s = schedule(4, &[LINE, LINE]);
        let (a, b) = (s.issue_next().unwrap(), s.issue_next().unwrap());
        s.settle(a, CompileOutcome::Ready);
        assert_eq!(
            s.readiness(AssemblySet::Basic, LINE),
            LabelReadiness::Pending
        );
        s.settle(b, rejected(RejectReason::Internal));
        assert_eq!(s.readiness(AssemblySet::Basic, LINE), LabelReadiness::Ended);
        assert_eq!(
            s.wait_step(b),
            WaitStep::Ended(rejected(RejectReason::Internal))
        );
        // A second settle of the same compile changes nothing.
        s.settle(b, CompileOutcome::Ready);
        assert_eq!(s.settled(), 2);
        assert_eq!(s.in_flight(), 0);
    }

    /// Moving to the full set supersedes the basic compiles not issued yet
    /// with their full twins, retires one without a twin, and keeps the
    /// issued one running; a waiter follows the supersession.
    #[test]
    fn an_upgrade_supersedes_the_waiting_basic_compiles() {
        let mut s = schedule(1, &["a", "b", "c"]);
        assert_eq!(s.current_set(), Some(AssemblySet::Basic));
        let first = s.issue_next().unwrap();
        let full_a = s.push(AssemblySet::Full, "a".to_owned(), "stage");
        let full_b = s.push(AssemblySet::Full, "b".to_owned(), "stage");
        s.supersede(AssemblySet::Basic, AssemblySet::Full);
        // The queue serves the set it moved to (#315).
        assert_eq!(s.current_set(), Some(AssemblySet::Full));
        assert_eq!(
            s.compile(1).state,
            CompileState::Settled(CompileOutcome::Superseded { by: full_b })
        );
        assert_eq!(
            s.compile(2).state,
            CompileState::Settled(CompileOutcome::Retired)
        );
        assert_eq!(s.wait_step(1), WaitStep::Pending(full_b));
        s.settle(first, CompileOutcome::Ready);
        assert_eq!(s.issue_next(), Some(full_a));
        s.settle(full_a, CompileOutcome::Ready);
        assert_eq!(s.issue_next(), Some(full_b));
        assert_eq!(s.issue_next(), None);
        s.settle(full_b, CompileOutcome::Ready);
        assert_eq!(s.wait_step(1), WaitStep::Ended(CompileOutcome::Ready));
        assert_eq!(s.wait_step(2), WaitStep::Ended(CompileOutcome::Retired));
        assert_eq!(s.readiness(AssemblySet::Basic, "a"), LabelReadiness::Ready);
        assert_eq!(
            s.counts(AssemblySet::Basic, Scope::All),
            Counts {
                total: 1,
                ready: 1,
                compiling: 0,
                failed: 0
            }
        );
        assert_eq!(
            s.counts(AssemblySet::Full, Scope::All),
            Counts {
                total: 2,
                ready: 2,
                compiling: 0,
                failed: 0
            }
        );
        assert!(!s.busy());
    }

    /// Device loss ends every compile not ended yet, issued or waiting, and
    /// any scheduled after it; a late browser settle changes nothing.
    #[test]
    fn device_loss_ends_every_open_compile() {
        let mut s = schedule(1, &["a", "b"]);
        let a = s.issue_next().unwrap();
        s.device_lost();
        assert!(!s.busy());
        for index in [a, 1] {
            assert_eq!(
                s.wait_step(index),
                WaitStep::Ended(CompileOutcome::DeviceLost)
            );
        }
        s.settle(a, CompileOutcome::Ready);
        assert_eq!(s.wait_step(a), WaitStep::Ended(CompileOutcome::DeviceLost));
        let late = s.push(AssemblySet::Full, "a".to_owned(), "stage");
        assert_eq!(
            s.wait_step(late),
            WaitStep::Ended(CompileOutcome::DeviceLost)
        );
        assert_eq!(s.issue_next(), None);
        assert_eq!(s.readiness(AssemblySet::Basic, "a"), LabelReadiness::Ended);
    }

    /// Cancelling ends every compile not ended yet and keeps the ones that
    /// ended.
    #[test]
    fn cancelling_ends_the_open_compiles_only() {
        let mut s = schedule(2, &["a", "b", "c"]);
        let a = s.issue_next().unwrap();
        let b = s.issue_next().unwrap();
        s.settle(a, CompileOutcome::Ready);
        s.cancel_all();
        assert!(!s.busy());
        assert_eq!(s.wait_step(a), WaitStep::Ended(CompileOutcome::Ready));
        for index in [b, 2] {
            assert_eq!(
                s.wait_step(index),
                WaitStep::Ended(CompileOutcome::Cancelled)
            );
        }
        assert_eq!(s.settled(), 3);
    }

    /// #299: after a screen frame, a compile nothing waits for is held for
    /// [`BACKGROUND_IDLE_MS`], while one a frame, a pick or a prewarm moved
    /// ahead is issued at once; the hold is released by idle time, and a
    /// later frame holds again.
    #[test]
    fn background_compiles_wait_for_the_page_to_be_idle() {
        const PICK: &str = "figgy GPU pick nearest-datum pipeline";
        let mut s = schedule(8, &[LINE, FIELD, "a", "b"]);
        // Before any frame nothing is held: the start-up compiles go out.
        assert_eq!(s.background_held_for(0.0), None);
        assert!(!s.next_is_held());
        assert_eq!(s.issue_next(), Some(0));
        s.begin_frame();
        s.hold_background(1_000.0);
        assert_eq!(s.background_held_for(1_100.0), Some(150.0));
        assert!(s.next_is_held());
        assert_eq!(s.issue_next(), None, "the field compile is held");
        // A frame that needs the field moves it ahead: it goes out at once.
        assert!(s.prioritize(AssemblySet::Basic, FIELD));
        assert_eq!(s.issue_next(), Some(1));
        assert_eq!(s.issue_next(), None, "\"a\" is still held");
        // A pick is urgent too.
        let pick = s.push_pick(AssemblySet::Basic, PICK.to_owned());
        assert_eq!(s.issue_next(), Some(pick));
        assert_eq!(s.issue_next(), None);
        // The hold has passed but stays until the queue, having seen the
        // GPU idle, releases it; then the rest goes out.
        assert_eq!(s.background_held_for(1_300.0), Some(0.0));
        assert_eq!(s.issue_next(), None);
        s.release_background();
        assert!(!s.next_is_held());
        assert_eq!(s.issue_next(), Some(2));
        // A new frame holds the rest again.
        s.hold_background(2_000.0);
        assert_eq!(s.issue_next(), None);
        s.release_background();
        assert_eq!(s.issue_next(), Some(3));
        assert!(!s.busy() || s.in_flight() == 5);
    }

    /// The screen's compiles are the ones the last frame marked: they are
    /// counted and waited on apart from the rest, and a new frame starts a
    /// new screen.
    #[test]
    fn the_screen_is_what_the_last_frame_needed() {
        let mut s = schedule(4, &[LINE, FIELD, "other"]);
        assert_eq!(s.scope_state(AssemblySet::Basic, Scope::Screen), Ok(false));
        s.begin_frame();
        s.mark_wanted(AssemblySet::Basic, FIELD);
        let screen = s.counts(AssemblySet::Basic, Scope::Screen);
        assert_eq!((screen.total, screen.compiling), (1, 1));
        assert_eq!(s.counts(AssemblySet::Basic, Scope::All).total, 3);
        assert_eq!(s.scope_state(AssemblySet::Basic, Scope::Screen), Ok(true));
        let (line, field) = (s.issue_next().unwrap(), s.issue_next().unwrap());
        s.settle(field, CompileOutcome::Ready);
        assert_eq!(s.scope_state(AssemblySet::Basic, Scope::Screen), Ok(false));
        assert_eq!(s.scope_state(AssemblySet::Basic, Scope::All), Ok(true));
        s.settle(line, rejected(RejectReason::Validation));
        assert_eq!(
            s.scope_state(AssemblySet::Basic, Scope::All),
            Err((line, rejected(RejectReason::Validation)))
        );
        // The next frame needs the line, whose compile failed.
        s.begin_frame();
        s.mark_wanted(AssemblySet::Basic, LINE);
        assert_eq!(
            s.scope_state(AssemblySet::Basic, Scope::Screen),
            Err((line, rejected(RejectReason::Validation)))
        );
        let mut failures = Vec::new();
        s.for_each_failure(AssemblySet::Basic, |compile, outcome| {
            failures.push((compile.label.clone(), outcome.clone()));
        });
        assert_eq!(
            failures,
            vec![(LINE.to_owned(), rejected(RejectReason::Validation))]
        );
    }
}
