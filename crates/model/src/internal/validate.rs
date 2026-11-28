//! The series rules the renderer checks on its own paths (export, fits,
//! prepared frames) without the whole of [`crate::Config::validate_series`].
//! The host API is `validate_series`; these are its parts (#496).

use crate::RuleKind;
use crate::config::Config;
use crate::data_config::SeriesConfig;

/// `series` against the polar chart's axes, when `config` is polar.
pub fn series_on_polar(config: &Config, series: &SeriesConfig) -> Result<(), RuleKind> {
    config.validate_series_on_polar(series)
}

/// The radar series of `series` against `config`.
pub fn radar(config: &Config, series: &[SeriesConfig]) -> Result<(), RuleKind> {
    config.validate_radar(series)
}

/// `series` against the 3D view of `config`.
pub fn view3d_series(config: &Config, series: &[SeriesConfig]) -> Result<(), RuleKind> {
    config.validate_view3d_series(series)
}

/// The line offset members of `config` against `series`.
pub fn line_offsets(config: &Config, series: &[SeriesConfig]) -> Result<(), RuleKind> {
    config.validate_line_offsets(series)
}
