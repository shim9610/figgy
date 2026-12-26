//! Text, number and date formats, colour maps, materials and line styles.

// Some sources are read only by `Default` (`crate::helpers`).
#![cfg_attr(not(feature = "helpers"), allow(dead_code))]

use crate::colormap::*;
use crate::format::*;
use crate::line::*;
use crate::material::*;
use crate::text::math::*;
use crate::text::*;

/// The documented default of [`ColorMap`]: the value a document that
/// omits it takes.
pub(crate) const fn color_map() -> ColorMap {
    ColorMap::Viridis
}

/// The documented default of [`FractionalSecondDigits`]: the value a document that
/// omits it takes.
pub(crate) const fn fractional_second_digits() -> FractionalSecondDigits {
    FractionalSecondDigits::Auto
}

/// The documented default of [`LineStylePreset`]: the value a document that
/// omits it takes.
pub(crate) const fn line_style_preset() -> LineStylePreset {
    LineStylePreset::Solid
}

/// The documented default of [`Material`]: the value a document that
/// omits it takes.
pub(crate) const fn material() -> Material {
    Material::Flat
}

/// The documented default of [`FillPattern`]: the value a document that
/// omits a field of it takes (#790).
pub(crate) const fn fill_pattern() -> FillPattern {
    FillPattern {
        kind: FillPatternKind::Diagonal,
        spacing: 8.0,
        line_width: 1.5,
        color: None,
    }
}

/// The documented default of [`MathStyle`]: the value a document that
/// omits it takes.
pub(crate) const fn math_style() -> MathStyle {
    MathStyle::Text
}

/// The documented default of [`PlainNumberFormat`]: the value a document that
/// omits it takes.
pub(crate) fn plain_number_format() -> PlainNumberFormat {
    PlainNumberFormat {
        decimals: None,
        trim_zeros: false,
        thousands: None,
        decimal: None,
        prefix: None,
        suffix: None,
        duration: None,
    }
}

/// The documented default of [`AutoNumberFormat`]: the value a document
/// that omits its fields takes (#357).
pub(crate) fn auto_number_format() -> AutoNumberFormat {
    AutoNumberFormat::DEFAULT
}

/// The documented default of [`TextAlign`]: the value a document that
/// omits it takes.
pub(crate) const fn text_align() -> TextAlign {
    TextAlign::Left
}

/// The documented default of [`TimestampLabelFormat`]: the value a document that
/// omits it takes.
pub(crate) fn timestamp_label_format() -> TimestampLabelFormat {
    TimestampLabelFormat {
        unit: timestamp_unit(),
        timezone: timestamp_zone(),
        label: timestamp_label_mode(),
        fractional: fractional_second_digits(),
        tick_policy: timestamp_tick_policy(),
        step: None,
        period_labels: false,
    }
}

/// The documented default of [`TimestampLabelMode`]: the value a document that
/// omits it takes.
pub(crate) const fn timestamp_label_mode() -> TimestampLabelMode {
    TimestampLabelMode::Auto
}

/// The documented default of [`TimestampTickPolicy`]: the value a document that
/// omits it takes.
pub(crate) const fn timestamp_tick_policy() -> TimestampTickPolicy {
    TimestampTickPolicy::AutoCalendar
}

/// The documented default of [`TimestampUnit`]: the value a document that
/// omits it takes.
pub(crate) const fn timestamp_unit() -> TimestampUnit {
    TimestampUnit::Seconds
}

/// The documented default of [`TimestampZone`]: the value a document that
/// omits it takes.
pub(crate) const fn timestamp_zone() -> TimestampZone {
    TimestampZone::Utc
}
