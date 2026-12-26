//! The monotonic names the general paths reach, in a build without the
//! `monotonic` feature (#620). The model refuses a monotonic series at
//! validation in such a build, so no chart holds one: each item behaves as
//! for a chart without monotonic series, and none holds state.

use super::super::*;

/// How a change places the chart's document on its display; the general
/// calls pass it on, and nothing reads it without the feature.
#[derive(Clone, Copy, Debug)]
pub(in crate::renderer) enum Placement {
    Current,
    Surface(#[allow(dead_code)] Option<(u32, u32)>),
    Hold(#[allow(dead_code)] bool),
}

/// The sources a call lends: none without the feature.
pub(in crate::renderer) type Lender<'c> = dyn FnMut() + 'c;

/// A call that lends no source.
pub(in crate::renderer) fn lend_none() {}

/// The rows of a pick's monotonic series: never built without the feature.
pub(crate) struct MonotonicPickRows {
    pub(crate) series_id: String,
    never: std::convert::Infallible,
}

impl MonotonicPickRows {
    pub(crate) fn logical(&self, _row: usize) -> Option<usize> {
        match self.never {}
    }
}

/// The envelopes of every monotonic group: none without the feature.
pub(in crate::renderer) struct MonotonicState;

impl MonotonicState {
    pub(in crate::renderer) fn new() -> Self {
        Self
    }

    pub(in crate::renderer) fn owns_column(&self, _id: &str) -> bool {
        false
    }

    pub(in crate::renderer) fn refuse_envelope_readers(&self, _: &[SeriesConfig]) -> Result<()> {
        Ok(())
    }

    pub(in crate::renderer) fn check_panels(&self, _: &[PanelDraw<'_>]) -> Result<()> {
        Ok(())
    }

    pub(in crate::renderer) fn highlight_scalars(
        &self,
        _: &SeriesConfig,
    ) -> Option<super::MonotonicHighlightScalars> {
        None
    }

    pub(in crate::renderer) fn rows_of_visuals(
        &self,
        _: &SeriesConfig,
        visuals: &mut Vec<selection_prepare::PointSelectionVisual>,
    ) {
        visuals.clear();
    }

    pub(in crate::renderer) fn pick_rows(
        &self,
        _: &[SeriesConfig],
    ) -> Result<Vec<MonotonicPickRows>> {
        Ok(Vec::new())
    }

    pub(in crate::renderer) fn truncated(&self, _: &SeriesConfig) -> bool {
        false
    }
}

impl Renderer {
    /// No chart holds a monotonic series, so nothing is reconciled.
    pub(in crate::renderer) fn reconcile_monotonic(
        &mut self,
        _: ChartId,
        _: Option<&Config>,
        _: Option<&[SeriesConfig]>,
        _: Placement,
        _: &mut Lender<'_>,
    ) -> Result<bool> {
        Ok(false)
    }

    pub(in crate::renderer) fn forget_monotonic_chart(&mut self, _: ChartId) {}

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(in crate::renderer) fn end_monotonic_export(&mut self, _: &[ColumnId]) {}
}
