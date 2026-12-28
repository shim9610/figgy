//! Numeric tick formatting: decimals, the decimal, scientific, radian and
//! timestamp forms, and the power form with its superscript exponent.

use super::*;
use crate::format::{AutoNumberFormat, AutoTickText};
use crate::text::{MathKind, MathNode, MathSlot};

/// Minimum shared decimal count that keeps adjacent ticks distinguishable.
/// Only the step's magnitude matters: an auto-fit step such as 1.312815 must
/// not force six decimals when the label style requests three significant
/// digits. A decimal rounding quantum no larger than the step prevents two
/// adjacent ticks from collapsing to the same label.
pub fn decimals_from_spacing(spacing: f64) -> usize {
    if !spacing.is_finite() || spacing <= 0.0 {
        return 0;
    }
    (-spacing.log10().floor()).clamp(0.0, 15.0) as usize
}

/// Decimal places needed to make `significant_digits` observable without
/// mixing a different precision at every tick. The largest magnitude in the
/// label set chooses one shared decimal count; spacing may raise it further so
/// adjacent values can never collapse to the same string.
pub(crate) fn decimals_from_significant_digits(
    sig_digits: u8,
    range_min: f64,
    range_max: f64,
) -> usize {
    let sig = sig_digits.clamp(1, 15) as i32;
    let max_abs = range_min.abs().max(range_max.abs());
    if !max_abs.is_finite() || max_abs == 0.0 {
        return sig.saturating_sub(1) as usize;
    }
    let order = max_abs.log10().floor() as i32;
    (sig - 1 - order).clamp(0, 15) as usize
}

pub fn format_tick_value(
    value: f64,
    format: &LabelFormat,
    sig_digits: u8,
    scale: &AxisScale,
    major_spacing: f64,
    range_min: f64,
    range_max: f64,
) -> String {
    // The plain form depends on the value alone, on either scale.
    if let LabelFormat::Plain(plain) = format {
        return plain.format(value);
    }
    let sig = sig_digits.clamp(1, 15) as usize;
    if let AxisScale::Probability(_) = scale {
        return format_probability_tick(value, format, sig);
    }
    if let LabelFormat::Auto(auto) = format {
        return format_tick_auto(
            value,
            auto,
            sig_digits,
            scale,
            major_spacing,
            range_min,
            range_max,
        )
        .to_ascii();
    }
    if matches!(scale, AxisScale::Logarithmic) {
        if value == 0.0 {
            return "0".into();
        }
        return match format {
            // Logarithmic ticks span orders of magnitude. Round each value to
            // the requested precision, then omit padding on exact decades.
            // Scientific rounding also preserves tiny positive values that a
            // fixed decimal-place cap would turn into zero.
            LabelFormat::Decimal | LabelFormat::Power => format!("{:.*e}", sig - 1, value)
                .parse::<f64>()
                .ok()
                .filter(|rounded| rounded.is_finite())
                .unwrap_or(value)
                .to_string(),
            LabelFormat::Scientific => format!("{:.*e}", sig - 1, value),
            LabelFormat::Timestamp(_) => format!("{}", value),
            LabelFormat::Degrees => format!("{}°", value),
            LabelFormat::Radians => format_radians(value, sig),
            LabelFormat::Percent => {
                let percent = value * 100.0;
                let rounded = format!("{:.*e}", sig - 1, percent)
                    .parse::<f64>()
                    .ok()
                    .filter(|rounded| rounded.is_finite())
                    .unwrap_or(percent);
                format!("{rounded}%")
            }
            // Returned above; the arms keep the match exhaustive.
            LabelFormat::Plain(plain) => plain.format(value),
            LabelFormat::Auto(auto) => auto.log_tick(value, sig_digits).to_ascii(),
        };
    }

    match format {
        LabelFormat::Scientific => format!("{:.*e}", sig.saturating_sub(1), value),
        LabelFormat::Timestamp(cfg) => crate::chrome::time::format_timestamp_numeric_tick(
            value,
            cfg,
            value - major_spacing,
            value + major_spacing,
            major_spacing,
        )
        .unwrap_or_else(|| format!("{}", value)),
        // Power uses the RichText path; if we end up here, treat as Decimal.
        // One uniform form for the whole axis/level set. `significant_digits`
        // controls requested precision while spacing is the correctness floor:
        // a 0.5 level interval must never format both neighbours as integers.
        LabelFormat::Decimal | LabelFormat::Power | LabelFormat::Degrees => {
            let text = if value == 0.0 {
                "0".to_string()
            } else {
                let decimals = decimals_from_spacing(major_spacing).max(
                    decimals_from_significant_digits(sig_digits, range_min, range_max),
                );
                format!("{:.*}", decimals, value)
            };
            if matches!(format, LabelFormat::Degrees) {
                format!("{text}°")
            } else {
                text
            }
        }
        LabelFormat::Radians => format_radians(value, sig),
        LabelFormat::Percent => {
            let decimals = decimals_from_spacing(major_spacing * 100.0).max(
                decimals_from_significant_digits(sig_digits, range_min * 100.0, range_max * 100.0),
            );
            format!("{:.*}%", decimals, value * 100.0)
        }
        // Returned above; the arms keep the match exhaustive.
        LabelFormat::Plain(plain) => plain.format(value),
        LabelFormat::Auto(auto) => auto
            .linear_tick(value, major_spacing, range_min, range_max)
            .to_ascii(),
    }
}

/// A tick written in [`LabelFormat::Auto`] (#357): on a linear axis with the
/// decimals the step needs, on a logarithmic one at `sig_digits`, and on a
/// probability axis as [`LabelFormat::Decimal`] writes it, with the digits
/// each tail needs.
pub(crate) fn format_tick_auto(
    value: f64,
    auto: &AutoNumberFormat,
    sig_digits: u8,
    scale: &AxisScale,
    major_spacing: f64,
    range_min: f64,
    range_max: f64,
) -> AutoTickText {
    match scale {
        // Degrees of latitude print as a linear axis' values (#699).
        AxisScale::Linear | AxisScale::WebMercator => {
            auto.linear_tick(value, major_spacing, range_min, range_max)
        }
        AxisScale::Logarithmic => auto.log_tick(value, sig_digits),
        AxisScale::Probability(_) => AutoTickText {
            mantissa: format_probability_tick(
                value,
                &LabelFormat::Decimal,
                usize::from(sig_digits.clamp(1, 15)),
            ),
            exponent: None,
        },
    }
}

/// The decimals that tell a probability tick's tail apart (#209): enough to
/// show the first digit of `min(p, 1 − p)` scaled by `10^shift` (0 for a
/// probability, 2 for a percent), plus `sig − 1` more.
fn probability_decimals(value: f64, shift: f64, sig: usize) -> usize {
    let tail = value.min(1.0 - value);
    if !(tail.is_finite() && tail > 0.0) {
        return sig - 1;
    }
    // The slack keeps an exact decade (0.001) from reading one digit long.
    let first = (-tail.log10() - shift - 1e-9).ceil().max(0.0);
    (first as usize + sig - 1).min(15)
}

/// A probability axis tick (#209): `Decimal` writes `0.001`, `0.5`,
/// `0.999`; `Percent` writes `0.1%`, `50%`, `99.9%`. The decimals follow each
/// value's tail, so `99.99%` and `0.01%` keep their digits.
fn format_probability_tick(value: f64, format: &LabelFormat, sig: usize) -> String {
    match format {
        LabelFormat::Percent => format!(
            "{:.*}%",
            probability_decimals(value, 2.0, sig),
            value * 100.0
        ),
        LabelFormat::Scientific => format!("{:.*e}", sig - 1, value),
        LabelFormat::Timestamp(_) => format!("{}", value),
        LabelFormat::Radians => format_radians(value, sig),
        LabelFormat::Plain(plain) => plain.format(value),
        LabelFormat::Decimal | LabelFormat::Power | LabelFormat::Degrees | LabelFormat::Auto(_) => {
            let text = format!("{:.*}", probability_decimals(value, 0.0, sig), value);
            if matches!(format, LabelFormat::Degrees) {
                format!("{text}°")
            } else {
                text
            }
        }
    }
}

/// `value` as a multiple of π: `0`, `π`, `-π`, `π/2`, `3π/2`, `0.4π`. Halves
/// and quarters use the fraction form; other multiples a decimal factor
/// rounded to `sig` significant digits.
pub(crate) fn format_radians(value: f64, sig: usize) -> String {
    let factor = value / std::f64::consts::PI;
    if factor == 0.0 {
        return "0".into();
    }
    let quarters = factor * 4.0;
    if (quarters - quarters.round()).abs() < 1e-9 {
        let quarters = quarters.round() as i64;
        let sign = if quarters < 0 { "-" } else { "" };
        let quarters = quarters.abs();
        let (numerator, denominator) = if quarters % 4 == 0 {
            (quarters / 4, 1)
        } else if quarters % 2 == 0 {
            (quarters / 2, 2)
        } else {
            (quarters, 4)
        };
        let numerator = if numerator == 1 {
            String::new()
        } else {
            numerator.to_string()
        };
        return if denominator == 1 {
            format!("{sign}{numerator}π")
        } else {
            format!("{sign}{numerator}π/{denominator}")
        };
    }
    let rounded = format!("{:.*e}", sig.saturating_sub(1), factor)
        .parse::<f64>()
        .unwrap_or(factor);
    format!("{rounded}π")
}

// Power format (RichText with superscript exponent).

pub(crate) fn trim_trailing_fraction_zeros(s: &str) -> String {
    if !s.contains('.') {
        return s.to_string();
    }
    let trimmed = s.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_string()
}

/// Decompose `value` into mantissa × 10^exp and produce a RichText with the
/// exponent as superscript. If the mantissa is very close to 1, only "10^exp"
/// is shown (the conventional log major-tick form).
///
/// The power is a text-mode math `Scripts` node (D3 of #45): base "10" in
/// slot 0, the exponent in slot 1. Without a `Math` ancestor the node lays
/// out through `text_render::script_placement` exactly as the former
/// `superscript` segments did, so the pixels, bounds and parts are the same;
/// nothing here restates the script size or shift.
pub fn format_tick_power(value: f64, sig_digits: u8, ls: &LabelStyle) -> RichText {
    if value == 0.0 {
        return power_label(vec![plain_seg('0')], ls);
    }

    let abs = value.abs();
    let exp = abs.log10().floor() as i32;
    let mantissa = value / 10f64.powi(exp);
    let mantissa_close_to_one = (mantissa.abs() - 1.0).abs() < 1e-9;

    let lead = if mantissa_close_to_one {
        if mantissa < 0.0 { "-" } else { "" }.to_owned()
    } else {
        let sig = sig_digits.max(1) as usize;
        let raw = format!("{:.*}", sig.saturating_sub(1), mantissa);
        trim_trailing_fraction_zeros(&raw)
    };
    power_label(power_segments(&lead, exp), ls)
}

/// A [`LabelFormat::Auto`] tick in its typographic exponent form (#357):
/// `2×10⁹`, `1.5×10⁻⁶`, and `10⁹` for a mantissa that prints `1`. A plain
/// number keeps its text.
pub(crate) fn format_tick_auto_power(text: &AutoTickText, ls: &LabelStyle) -> RichText {
    let Some(exponent) = text.exponent else {
        return power_label(text.mantissa.chars().map(plain_seg).collect(), ls);
    };
    let lead = match text.mantissa.as_str() {
        "1" => "",
        "-1" => "-",
        mantissa => mantissa,
    };
    power_label(power_segments(lead, exponent), ls)
}

/// `segments` in the label style's colour, size and font.
fn power_label(segments: Vec<RichSegment>, ls: &LabelStyle) -> RichText {
    RichText {
        line_height_em: None,
        segments,
        color: ls.color,
        font_size: ls.font_size,
        font: ls.label_font.clone(),
        align: TextAlign::Left,
    }
}

/// A tick of a logarithmic axis of base 2 or e in the power form (#820):
/// `2³`, `2⁻¹`, `e²`, `e⁰` for a whole power of the base as the walker
/// writes it; `None` for any other value, which keeps its plain text.
pub(crate) fn format_tick_base_power(
    value: f64,
    base: crate::config::LogBase,
    ls: &LabelStyle,
) -> Option<RichText> {
    if !(value.is_finite() && value > 0.0) {
        return None;
    }
    let b = base.value();
    let exponent = (value.ln() / b.ln()).round();
    let exact = b.powf(exponent);
    if (exact - value).abs() > exact * 1e-9 {
        return None;
    }
    let base_text = match base {
        crate::config::LogBase::Two => "2",
        crate::config::LogBase::E => "e",
        _ => "10",
    };
    Some(power_label(
        base_power_segments("", base_text, exponent as i32),
        ls,
    ))
}

/// `lead × 10^exp`: `lead` and a `×` before the power, only a sign when
/// `lead` is `-`, and the bare power when `lead` is empty.
fn power_segments(lead: &str, exp: i32) -> Vec<RichSegment> {
    base_power_segments(lead, "10", exp)
}

/// `lead × base^exp`, as [`power_segments`] writes `10^exp`.
fn base_power_segments(lead: &str, base: &str, exp: i32) -> Vec<RichSegment> {
    let mut segs: Vec<RichSegment> = lead.chars().map(plain_seg).collect();
    if !(lead.is_empty() || lead == "-") {
        segs.push(plain_seg('×'));
    }

    // The power: a `Scripts` node over "10" (slot 0) and the exponent
    // (slot 1).
    segs.push(RichSegment {
        math_node: Some(MathNode {
            id: 0,
            kind: MathKind::Scripts,
        }),
        ..plain_seg('\u{200B}')
    });
    let slot = |slot: u8, c: char| RichSegment {
        math_parent: Some(MathSlot { id: 0, slot }),
        ..plain_seg(c)
    };
    for c in base.chars() {
        segs.push(slot(0, c));
    }
    let exp_str = format!("{}", exp);
    for c in exp_str.chars() {
        segs.push(slot(1, c));
    }
    segs
}
