//! The chart and column registry: registered chart state and its revisions,
//! chart and view-state edits, column registration, upsert, invalidation and
//! removal plans, the demo loader and the web-derived snapshot.

use super::*;

mod chart_state;
mod charts;
mod column_checks;
mod columns;
mod pool;
mod sources;
mod state;
mod upsert;
mod validate;
mod view_state;

#[cfg(feature = "monotonic")]
pub(super) use charts::refuse_feynman_series;
pub(super) use charts::{SelectionRowSpace, kept_layout, matrix_x_cells, refuse_monotonic_series};
pub(super) use column_checks::*;
pub use pool::{ColumnWordsRead, PoolRelease};
pub(super) use state::*;
pub use upsert::*;
pub(super) use validate::*;
pub use view_state::*;
