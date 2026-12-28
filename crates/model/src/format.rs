use crate::config::{AxisOptions, AxisScale, Config, LabelStyle};

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum LabelFormat {
    /// Plain decimal: `1234.56`, `0.003`, `1000`, `10`.
    Decimal,
    /// ASCII scientific: `1.23e3`, `1e-1`.
    Scientific,
    /// Typographic superscript exponent (RichText): `10³`, `1.5×10⁻³`, `10⁻¹`.
    Power,
    /// Unix-epoch timestamp labels. Data values stay numeric; this only
    /// changes tick planning and label text on linear axes.
    Timestamp(TimestampLabelFormat),
    /// Decimal with a degree sign: `90°`, `22.5°`. For an angle axis in
    /// degrees.
    Degrees,
    /// Multiples of π: `π/2`, `π`, `3π/2`, `0.75π`. For an angle axis in
    /// radians.
    Radians,
    /// The value times 100 with a percent sign: `25%`, `0.1%`, `99.9%`
    /// (#209). On a probability axis the decimals follow each value's tail
    /// `min(p, 1 − p)`, so `0.1%`, `50%` and `99.99%` keep the digits that
    /// tell the tail apart; elsewhere they follow the spacing, as `Decimal`.
    Percent,
    /// A plain number that depends on the value alone, not on the axis
    /// scale, spacing or significant digits: `2.5`, `1000`, `1.23e6`, or a
    /// fixed number of decimals. See [`PlainNumberFormat`].
    Plain(PlainNumberFormat),
    /// Clean axis numbers chosen from the axis' tick step (#357): `0.8`, not
    /// `0.800`; `-3`, not `-3.00`; `10`, not `10.0`. Every tick of one axis
    /// gets the decimals its step needs and no more (`0.0`, `0.2`, `0.4`;
    /// `0.00`, `0.25`, `0.50`), and an axis whose range reaches very large
    /// or very small magnitudes switches to an exponent form (`2×10⁹`,
    /// `5×10⁻⁶`). See [`AutoNumberFormat`]. The format the helpers give a new
    /// chart's linear axes; a document never gets it by omission.
    Auto(AutoNumberFormat),
}

/// How [`LabelFormat::Auto`] writes the ticks of one axis (#357).
///
/// On a linear axis the decimals come from the major spacing alone: the
/// fewest decimals that write the step exactly (`0.2` → 1, `0.25` → 2,
/// `2000` → 0), at most two more than the step's first digit needs, so a
/// fitted step such as `1.312815` prints `1.31`. Ticks are multiples of the
/// step, so every tick of the axis is told apart. With
/// [`Self::uniform_decimals`] every tick keeps those decimals (`0.0`,
/// `0.5`, `1.0`, as matplotlib writes them); without it each tick drops its
/// own trailing zeros (`0`, `0.5`, `1`, as Plotly writes them).
///
/// The axis switches to an exponent form when the order of magnitude of its
/// largest end, `floor(log10(max(|min|, |max|)))`, is at most
/// [`Self::exponent_low`] or at least [`Self::exponent_high`]: the limits of
/// matplotlib's `ScalarFormatter` (`axes.formatter.limits`, -5 and 6 by
/// default). Each tick is then written with its own exponent
/// ([`ExponentNotation`], `2×10⁹` by default) and a mantissa with the
/// decimals the step needs at that exponent.
///
/// The ASCII form a string-only caller gets ([`AutoTickText::to_ascii`])
/// writes the power notation as scientific (`2e9`).
///
/// A logarithmic axis writes each tick at the label style's significant
/// digits, plain inside the same window and in the exponent form outside
/// it; a probability axis writes them as [`LabelFormat::Decimal`] does,
/// with the digits each tail needs (#209).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default = "crate::defaults::auto_number_format")
)]
#[non_exhaustive]
pub struct AutoNumberFormat {
    /// Every tick of the axis keeps the decimals the step needs (`0.0`,
    /// `0.5`, `1.0`); `false` trims each tick's trailing zeros (`0`, `0.5`,
    /// `1`). Default `true`; omitted from JSON when `true`.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "is_true"))]
    pub uniform_decimals: bool,
    /// How a tick is written once the axis switches to an exponent form.
    /// Default [`ExponentNotation::Power`] (`2×10⁹`); omitted from JSON then.
    #[cfg_attr(
        feature = "serde",
        serde(skip_serializing_if = "ExponentNotation::is_power")
    )]
    pub notation: ExponentNotation,
    /// The exponent form is used when the axis' order of magnitude is at
    /// most this. Default `-5`; omitted from JSON then.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "is_default_low"))]
    pub exponent_low: i8,
    /// The exponent form is used when the axis' order of magnitude is at
    /// least this. Default `6`; omitted from JSON then.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "is_default_high"))]
    pub exponent_high: i8,
}

impl AutoNumberFormat {
    /// The documented default, built without the `helpers` feature: the
    /// value `AutoNumberFormat::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::auto_number_format()
    }

    /// Sets [`Self::uniform_decimals`], for chained construction.
    pub fn with_uniform_decimals(mut self, uniform_decimals: bool) -> Self {
        self.uniform_decimals = uniform_decimals;
        self
    }

    /// Sets [`Self::notation`], for chained construction.
    pub fn with_notation(mut self, notation: ExponentNotation) -> Self {
        self.notation = notation;
        self
    }

    /// Sets [`Self::exponent_low`], for chained construction.
    pub fn with_exponent_low(mut self, exponent_low: i8) -> Self {
        self.exponent_low = exponent_low;
        self
    }

    /// Sets [`Self::exponent_high`], for chained construction.
    pub fn with_exponent_high(mut self, exponent_high: i8) -> Self {
        self.exponent_high = exponent_high;
        self
    }
}

/// The exponent form of [`AutoNumberFormat`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ExponentNotation {
    /// ASCII scientific with a normalized mantissa: `2e9`, `1.5e-6`.
    Scientific,
    /// ASCII with the exponent a multiple of three: `20e-6`, `1.5e9`.
    Engineering,
    /// Typographic superscript (RichText) with a normalized mantissa:
    /// `2×10⁹`, `10⁻⁶`. A caller that writes plain strings only (contour
    /// level labels) gets the scientific form.
    Power,
}

impl ExponentNotation {
    #[cfg(feature = "serde")]
    fn is_power(&self) -> bool {
        *self == Self::Power
    }
}

#[cfg(feature = "serde")]
fn is_true(value: &bool) -> bool {
    *value
}

#[cfg(feature = "serde")]
fn is_default_low(value: &i8) -> bool {
    *value == AutoNumberFormat::DEFAULT.exponent_low
}

#[cfg(feature = "serde")]
fn is_default_high(value: &i8) -> bool {
    *value == AutoNumberFormat::DEFAULT.exponent_high
}

/// One tick written by [`AutoNumberFormat`]: the number, or its mantissa
/// when `exponent` is set (`mantissa × 10^exponent`).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoTickText {
    /// The plain number, or the mantissa of the exponent form.
    pub mantissa: String,
    /// The power of ten of the exponent form; `None` for a plain number.
    pub exponent: Option<i32>,
}

impl AutoTickText {
    /// The text in ASCII: `0.8`, `2e9`, `1.5e-6`.
    pub fn to_ascii(&self) -> String {
        match self.exponent {
            None => self.mantissa.clone(),
            Some(exponent) => format!("{}e{exponent}", self.mantissa),
        }
    }
}

/// The largest decimal count [`AutoNumberFormat`] writes.
const AUTO_MAX_DECIMALS: usize = 15;

/// The fewest decimals that write `step` exactly, at most two more than its
/// first significant digit needs, and 0 for a step that is not finite and
/// positive.
fn step_decimals(step: f64) -> usize {
    if !(step.is_finite() && step > 0.0) {
        return 0;
    }
    let first = (-step.log10().floor()).clamp(0.0, AUTO_MAX_DECIMALS as f64) as usize;
    let last = (first + 2).min(AUTO_MAX_DECIMALS);
    (first..=last)
        .find(|&decimals| {
            let scaled = step * 10f64.powi(decimals as i32);
            (scaled - scaled.round()).abs() <= 1e-6 * scaled.max(1.0)
        })
        .unwrap_or(last)
}

/// `value` with `decimals` decimals, trailing zeros trimmed unless
/// `uniform`, and never a negative zero.
fn fixed_text(value: f64, decimals: usize, uniform: bool) -> String {
    let text = format!("{value:.decimals$}");
    let text = if uniform {
        text
    } else {
        trim_fraction_zeros(text)
    };
    match text.strip_prefix('-') {
        Some(rest) if rest.bytes().all(|b| b == b'0' || b == b'.') => rest.to_owned(),
        _ => text,
    }
}

impl AutoNumberFormat {
    /// The default: uniform decimals, typographic exponents (`2×10⁹`), and
    /// the limits -5 and 6.
    pub const DEFAULT: Self = Self {
        uniform_decimals: true,
        notation: ExponentNotation::Power,
        exponent_low: -5,
        exponent_high: 6,
    };

    /// Whether a magnitude of order `oom` is written in the exponent form.
    fn uses_exponent(&self, oom: i32) -> bool {
        oom <= i32::from(self.exponent_low) || oom >= i32::from(self.exponent_high)
    }

    /// The exponent a nonzero finite `value` is written with: its order of
    /// magnitude, rounded down to a multiple of three for engineering.
    fn exponent_of(&self, value: f64) -> i32 {
        let oom = value.abs().log10().floor() as i32;
        match self.notation {
            ExponentNotation::Engineering => oom.div_euclid(3) * 3,
            ExponentNotation::Scientific | ExponentNotation::Power => oom,
        }
    }

    /// `value` as a mantissa over `10^exponent`, with the decimals
    /// `decimals(exponent)` gives; a mantissa that rounds up to the next
    /// exponent moves there.
    fn exponent_text(&self, value: f64, decimals: impl Fn(i32) -> usize) -> AutoTickText {
        let mut exponent = self.exponent_of(value);
        let limit = match self.notation {
            ExponentNotation::Engineering => 1000.0,
            ExponentNotation::Scientific | ExponentNotation::Power => 10.0,
        };
        let step = if limit > 10.0 { 3 } else { 1 };
        let mut mantissa = value / 10f64.powi(exponent);
        let rounded: f64 = format!("{mantissa:.*}", decimals(exponent))
            .parse()
            .unwrap_or(mantissa);
        if rounded.abs() >= limit {
            exponent += step;
            mantissa = value / 10f64.powi(exponent);
        }
        AutoTickText {
            mantissa: fixed_text(mantissa, decimals(exponent), self.uniform_decimals),
            exponent: Some(exponent),
        }
    }

    /// A linear axis' tick `value`, for the axis' major spacing `step` and
    /// its (shown) range `min..max`.
    pub(crate) fn linear_tick(&self, value: f64, step: f64, min: f64, max: f64) -> AutoTickText {
        let plain = |text: String| AutoTickText {
            mantissa: text,
            exponent: None,
        };
        if !value.is_finite() {
            return plain(format!("{value}"));
        }
        // A tick walked to a residue of zero (`k · step` rounding) is zero.
        let value = if step.is_finite() && value.abs() < step * 1e-9 {
            0.0
        } else {
            value
        };
        let reach = min.abs().max(max.abs());
        let exponent_form =
            reach.is_finite() && reach > 0.0 && self.uses_exponent(reach.log10().floor() as i32);
        if !exponent_form {
            return plain(fixed_text(
                value,
                step_decimals(step),
                self.uniform_decimals,
            ));
        }
        if value == 0.0 {
            return plain("0".into());
        }
        self.exponent_text(value, |exponent| step_decimals(step / 10f64.powi(exponent)))
    }

    /// A logarithmic axis' tick `value`, rounded to `significant_digits`.
    pub(crate) fn log_tick(&self, value: f64, significant_digits: u8) -> AutoTickText {
        let sig = usize::from(significant_digits.clamp(1, 15));
        if !value.is_finite() || value == 0.0 {
            return AutoTickText {
                mantissa: if value == 0.0 {
                    "0".into()
                } else {
                    format!("{value}")
                },
                exponent: None,
            };
        }
        let rounded: f64 = format!("{:.*e}", sig - 1, value).parse().unwrap_or(value);
        let oom = rounded.abs().log10().floor() as i32;
        if !self.uses_exponent(oom) {
            let decimals = (sig as i32 - 1 - oom).clamp(0, AUTO_MAX_DECIMALS as i32) as usize;
            return AutoTickText {
                mantissa: fixed_text(rounded, decimals, false),
                exponent: None,
            };
        }
        let trimmed = Self {
            uniform_decimals: false,
            ..*self
        };
        // The mantissa keeps `sig` digits: fewer decimals the more digits
        // an engineering exponent moves before the point.
        trimmed.exponent_text(rounded, |exponent| {
            (sig as i32 - 1 - (oom - exponent)).clamp(0, AUTO_MAX_DECIMALS as i32) as usize
        })
    }
}

/// How [`LabelFormat::Plain`] writes a number.
///
/// The automatic form ([`Self::AUTO`], `decimals: None`) is the label form of
/// the legacy documents' value axes: `0` for zero, `{:.2e}` (`1.23e6`,
/// `-5.00e-4`, `inf`) when `|v| >= 1e6` or `|v| < 0.001`, and otherwise six
/// decimals with trailing zeros and then the point trimmed (`2.5`, `-0.125`,
/// `1000`). It never prints thousands separators, and the exponent switch
/// tests the value before rounding (`999999.9999996` prints `1000000`).
///
/// `decimals: Some(d)` prints exactly `d` decimals (`{:.d}`, no exponent, so
/// `-0.0` prints `-0` at 0 decimals) and, with `trim_zeros`, drops the
/// trailing fractional zeros and then a bare point. `trim_zeros` has no
/// effect on the automatic form, which always trims.
///
/// `Plain` ignores the axis scale, spacing and significant digits: the text
/// depends on the value alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default = "crate::defaults::plain_number_format")
)]
#[non_exhaustive]
pub struct PlainNumberFormat {
    /// Fixed decimal places, or `None` for the automatic form.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub decimals: Option<u8>,
    /// With fixed decimals, drop trailing fractional zeros and a bare point.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "std::ops::Not::not"))]
    pub trim_zeros: bool,
    /// The sign between groups of three integer digits, such as `,` (`1,234`)
    /// or a narrow space; `None` writes no separator (#820). Not applied to
    /// the exponent form.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub thousands: Option<char>,
    /// The decimal sign in place of `.`, such as `,` (`2,5`); `None` keeps
    /// `.` (#820).
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub decimal: Option<char>,
    /// Text written before the number, after a minus sign: `$` gives `-$5`
    /// (#820).
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub prefix: Option<NumberAffix>,
    /// Text written after the number, such as `%` or ` kg` (#820).
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub suffix: Option<NumberAffix>,
    /// Write the value as elapsed time in this unit (#820): `h:mm:ss` from
    /// an hour on, `m:ss` below it, with `decimals` decimals of the seconds
    /// (none when `None`). `90.0` in minutes writes `1:30:00`.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub duration: Option<DurationUnit>,
}

/// The unit of a value written as elapsed time ([`PlainNumberFormat::duration`],
/// #820).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum DurationUnit {
    Seconds,
    Minutes,
    Hours,
}

impl DurationUnit {
    fn seconds(self) -> f64 {
        match self {
            DurationUnit::Seconds => 1.0,
            DurationUnit::Minutes => 60.0,
            DurationUnit::Hours => 3600.0,
        }
    }
}

/// A short text before or after a number ([`PlainNumberFormat::prefix`] and
/// [`PlainNumberFormat::suffix`], #820): at most [`NumberAffix::MAX_BYTES`]
/// bytes of UTF-8 with no control character, held inline so the format
/// stays `Copy`. JSON writes it as a string.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct NumberAffix {
    bytes: [u8; NumberAffix::MAX_BYTES],
    len: u8,
}

impl NumberAffix {
    /// The most bytes an affix holds: room for a currency sign or a short
    /// unit such as ` mmHg`.
    pub const MAX_BYTES: usize = 16;

    /// `text` as an affix, `None` when it is longer than
    /// [`Self::MAX_BYTES`] bytes or holds a control character.
    pub fn new(text: &str) -> Option<Self> {
        if text.len() > Self::MAX_BYTES || text.chars().any(char::is_control) {
            return None;
        }
        let mut bytes = [0; Self::MAX_BYTES];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Some(Self {
            bytes,
            len: text.len() as u8,
        })
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        // Built from a `&str` cut at its own length: always UTF-8.
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or_default()
    }
}

impl std::fmt::Debug for NumberAffix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for NumberAffix {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for NumberAffix {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        NumberAffix::new(&text).ok_or_else(|| {
            serde::de::Error::custom(format_args!(
                "a number prefix or suffix holds at most {} bytes and no control character",
                NumberAffix::MAX_BYTES
            ))
        })
    }
}

impl PlainNumberFormat {
    /// The documented default, built without the `helpers` feature: the
    /// value `PlainNumberFormat::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::plain_number_format()
    }

    /// Sets [`Self::decimals`], for chained construction.
    pub fn with_decimals(mut self, decimals: Option<u8>) -> Self {
        self.decimals = decimals;
        self
    }

    /// Sets [`Self::trim_zeros`], for chained construction.
    pub fn with_trim_zeros(mut self, trim_zeros: bool) -> Self {
        self.trim_zeros = trim_zeros;
        self
    }

    /// Sets [`Self::thousands`], for chained construction.
    pub fn with_thousands(mut self, thousands: Option<char>) -> Self {
        self.thousands = thousands;
        self
    }

    /// Sets [`Self::decimal`], for chained construction.
    pub fn with_decimal(mut self, decimal: Option<char>) -> Self {
        self.decimal = decimal;
        self
    }

    /// Sets [`Self::prefix`], for chained construction.
    pub fn with_prefix(mut self, prefix: Option<NumberAffix>) -> Self {
        self.prefix = prefix;
        self
    }

    /// Sets [`Self::suffix`], for chained construction.
    pub fn with_suffix(mut self, suffix: Option<NumberAffix>) -> Self {
        self.suffix = suffix;
        self
    }

    /// Sets [`Self::duration`], for chained construction.
    pub fn with_duration(mut self, duration: Option<DurationUnit>) -> Self {
        self.duration = duration;
        self
    }
}

impl PlainNumberFormat {
    /// The automatic form; also the `Default`.
    pub const AUTO: Self = Self {
        decimals: None,
        trim_zeros: false,
        thousands: None,
        decimal: None,
        prefix: None,
        suffix: None,
        duration: None,
    };

    /// Exactly `decimals` decimals, saturated to the `u8` field: the label
    /// form of the value labels' `decimals`.
    pub(crate) fn fixed(decimals: usize, trim_zeros: bool) -> Self {
        Self {
            decimals: Some(u8::try_from(decimals).unwrap_or(u8::MAX)),
            trim_zeros,
            ..Self::AUTO
        }
    }

    /// `value` written in this form: the number (or the elapsed time),
    /// its digits grouped and its decimal sign replaced as set, between the
    /// prefix and the suffix, a minus sign first.
    pub fn format(&self, value: f64) -> String {
        let plain = self.thousands.is_none()
            && self.decimal.is_none()
            && self.prefix.is_none()
            && self.suffix.is_none()
            && self.duration.is_none();
        if plain {
            return self.number(value);
        }
        let body = match self.duration {
            Some(unit) if value.is_finite() => self.elapsed(value * unit.seconds()),
            _ => self.number(value),
        };
        let (minus, digits) = match body.strip_prefix('-') {
            Some(rest) => ("-", rest),
            None => ("", body.as_str()),
        };
        let mut out = String::with_capacity(body.len() + 8);
        out.push_str(minus);
        if let Some(prefix) = &self.prefix {
            out.push_str(prefix.as_str());
        }
        // An exponent form or a non-finite value keeps its digits as written.
        let numeric = digits.bytes().next().is_some_and(|b| b.is_ascii_digit())
            && !digits.contains(['e', 'E']);
        let (int, frac) = match digits.find('.') {
            Some(i) => (&digits[..i], Some(&digits[i + 1..])),
            None => (digits, None),
        };
        match self.thousands {
            Some(sep) if numeric && self.duration.is_none() => {
                for (i, c) in int.chars().enumerate() {
                    if i > 0 && (int.len() - i) % 3 == 0 {
                        out.push(sep);
                    }
                    out.push(c);
                }
            }
            _ => out.push_str(int),
        }
        if let Some(frac) = frac {
            out.push(self.decimal.unwrap_or('.'));
            out.push_str(frac);
        }
        if let Some(suffix) = &self.suffix {
            out.push_str(suffix.as_str());
        }
        out
    }

    /// `seconds` as `h:mm:ss` from an hour on and `m:ss` below it, the
    /// seconds with `decimals` decimals (none when `None`), rounded once so
    /// `59.96` s at no decimals reads `1:00`.
    fn elapsed(&self, seconds: f64) -> String {
        let decimals = usize::from(self.decimals.unwrap_or(0)).min(9);
        let scale = 10f64.powi(decimals as i32);
        let units = (seconds.abs() * scale).round();
        let minus = if seconds < 0.0 && units > 0.0 {
            "-"
        } else {
            ""
        };
        let whole = (units / scale).floor();
        let frac = units - whole * scale;
        let (h, m, sec) = (
            (whole / 3600.0).floor(),
            ((whole % 3600.0) / 60.0).floor(),
            whole % 60.0,
        );
        let mut text = if h > 0.0 {
            format!("{minus}{h}:{m:02}:{sec:02}")
        } else {
            format!("{minus}{m}:{sec:02}")
        };
        if decimals > 0 {
            text.push('.');
            text.push_str(&format!("{:0width$}", frac as u64, width = decimals));
        }
        text
    }

    /// The number in the automatic or the fixed form, with `.` and no
    /// separator.
    fn number(&self, value: f64) -> String {
        match self.decimals {
            None => {
                if value == 0.0 {
                    return "0".into();
                }
                if value.abs() >= 1e6 || value.abs() < 0.001 {
                    format!("{value:.2e}")
                } else {
                    trim_fraction_zeros(format!("{value:.6}"))
                }
            }
            Some(decimals) => {
                let text = format!("{:.*}", usize::from(decimals), value);
                if self.trim_zeros {
                    trim_fraction_zeros(text)
                } else {
                    text
                }
            }
        }
    }
}

/// `text` without the trailing zeros of its fraction and then a bare point;
/// unchanged when it has no point.
fn trim_fraction_zeros(text: String) -> String {
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TimestampUnit {
    Seconds,
    Milliseconds,
    Microseconds,
    Nanoseconds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TimestampZone {
    Utc,
    /// Fixed offset from UTC in minutes. Korea Standard Time is 540.
    FixedOffsetMinutes(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TimestampLabelMode {
    Auto,
    /// Minimal strftime-like pattern: %Y %m %d %H %M %S %f, %b (the month's
    /// English three-letter name, `Jan` to `Dec`, #357) and %%.
    Pattern(String),
    /// `"{prefix}{n}"` (#357): `n` counts whole periods of the format's
    /// [`TimestampLabelFormat::step`] from the period holding `origin` to
    /// the period starting at the tick, in the format's time zone; negative
    /// before it. "Day 0 … Day N", "Sprint 3". `origin` is a whole timestamp
    /// in the format's `unit`. Needs a `step`
    /// ([`crate::RuleKind::TimestampStepRequired`]); `prefix` is one line of
    /// at most 24 characters ([`crate::RuleKind::TimestampRelativePrefix`]).
    Relative {
        origin: i64,
        prefix: String,
    },
    /// The host's string for each period (#357): the period of index `n`
    /// (counted as [`Self::Relative`] counts it) reads `labels[n]`. A
    /// period with no string (`n < 0` or past the list) draws no label;
    /// its tick and gridline still draw, and unused strings are never
    /// reached. Any number of strings, each one line of at most
    /// `crate::data_config::MAX_CATEGORY_BAR_LABEL_CHARS` characters
    /// ([`crate::RuleKind::TimestampCustomLabel`]). Needs a `step`.
    Custom {
        origin: i64,
        labels: Vec<String>,
    },
}

/// A calendar unit of ticks (#357, [`TimestampLabelFormat::step`]): a tick
/// at every boundary of the unit, at local midnight in the format's time
/// zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CalendarStep {
    /// Every midnight.
    Day,
    /// Every midnight on `start`.
    Week { start: Weekday },
    /// The 1st of every month.
    Month,
    /// The 1st of January, April, July and October.
    Quarter,
    /// The 1st of January.
    Year,
}

/// A day of the week, for [`CalendarStep::Week`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// Monday 0 to Sunday 6.
    pub fn index(self) -> i64 {
        match self {
            Self::Monday => 0,
            Self::Tuesday => 1,
            Self::Wednesday => 2,
            Self::Thursday => 3,
            Self::Friday => 4,
            Self::Saturday => 5,
            Self::Sunday => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FractionalSecondDigits {
    Auto,
    Fixed(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TimestampTickPolicy {
    /// Calendar-aware ticks such as minutes, hours, days, months, and years.
    AutoCalendar,
    /// Reuse the numeric `major_spacing` / `minor_count` tick walkers.
    NumericSpacing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default = "crate::defaults::timestamp_label_format")
)]
#[non_exhaustive]
pub struct TimestampLabelFormat {
    pub unit: TimestampUnit,
    pub timezone: TimestampZone,
    pub label: TimestampLabelMode,
    pub fractional: FractionalSecondDigits,
    pub tick_policy: TimestampTickPolicy,
    /// The calendar unit of the ticks (#357): a tick at every boundary of
    /// it inside the range, whatever fits, `tick_policy` and
    /// `major_spacing` not read. `None` (the default, omitted from JSON)
    /// keeps the planner, which picks the finest step whose labels fit.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub step: Option<CalendarStep>,
    /// Centre each label on its period (#357), the part of it from its
    /// tick to the next boundary that lies in the range, rather than on
    /// its tick: a period header. The partial periods at both ends of the
    /// range get one too. Ticks and gridlines stay on the boundaries.
    /// Needs a `step`. `false` (the default) is omitted from JSON.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub period_labels: bool,
}

impl TimestampLabelFormat {
    /// The documented default, built without the `helpers` feature: the
    /// value `TimestampLabelFormat::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::timestamp_label_format()
    }

    /// Sets [`Self::unit`], for chained construction.
    pub fn with_unit(mut self, unit: TimestampUnit) -> Self {
        self.unit = unit;
        self
    }

    /// Sets [`Self::timezone`], for chained construction.
    pub fn with_timezone(mut self, timezone: TimestampZone) -> Self {
        self.timezone = timezone;
        self
    }

    /// Sets [`Self::label`], for chained construction.
    pub fn with_label(mut self, label: TimestampLabelMode) -> Self {
        self.label = label;
        self
    }

    /// Sets [`Self::fractional`], for chained construction.
    pub fn with_fractional(mut self, fractional: FractionalSecondDigits) -> Self {
        self.fractional = fractional;
        self
    }

    /// Sets [`Self::tick_policy`], for chained construction.
    pub fn with_tick_policy(mut self, tick_policy: TimestampTickPolicy) -> Self {
        self.tick_policy = tick_policy;
        self
    }

    /// Sets [`Self::step`], for chained construction.
    pub fn with_step(mut self, step: Option<CalendarStep>) -> Self {
        self.step = step;
        self
    }

    /// Sets [`Self::period_labels`], for chained construction.
    pub fn with_period_labels(mut self, period_labels: bool) -> Self {
        self.period_labels = period_labels;
        self
    }
}

impl TimestampLabelFormat {
    /// The rules of a timestamp format (#357): a `step` for relative or
    /// custom labels and for period labels, a one-line relative prefix of
    /// at most 24 characters, and one-line custom strings of at most
    /// `crate::data_config::MAX_CATEGORY_BAR_LABEL_CHARS` characters.
    pub fn validate(&self) -> Result<(), crate::ConfigError> {
        self.validate_rule()
            .map_err(|kind| crate::ConfigError::chart("label_style.format", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self) -> Result<(), crate::RuleKind> {
        let needs_step = self.period_labels
            || matches!(
                self.label,
                TimestampLabelMode::Relative { .. } | TimestampLabelMode::Custom { .. }
            );
        if needs_step && self.step.is_none() {
            return Err(crate::RuleKind::TimestampStepRequired);
        }
        let one_line = |text: &str, max: usize| {
            text.chars().count() <= max && !text.chars().any(char::is_control)
        };
        match &self.label {
            TimestampLabelMode::Relative { prefix, .. } if !one_line(prefix, 24) => {
                Err(crate::RuleKind::TimestampRelativePrefix)
            }
            TimestampLabelMode::Custom { labels, .. }
                if labels.iter().any(|text| {
                    !one_line(text, crate::data_config::MAX_CATEGORY_BAR_LABEL_CHARS)
                }) =>
            {
                Err(crate::RuleKind::TimestampCustomLabel)
            }
            _ => Ok(()),
        }
    }
}

fn auto_sig_linear(min: f64, max: f64, step: f64) -> u8 {
    let max_abs = f64::max(min.abs(), max.abs());
    if max_abs == 0.0 || step <= 0.0 {
        return 1;
    }
    let order_max = max_abs.log10().floor() as i32;
    let order_step = step.log10().floor() as i32;
    // step >= 1: integer-range ticks → total integer digits.
    // step <  1: fractional range → integer digits + fractional digits.
    let sig = if step >= 1.0 {
        order_max + 1
    } else {
        order_max - order_step + 1
    };
    sig.clamp(1, 15) as u8
}

fn auto_sig_log(_min: f64, _max: f64, _major_spacing: f64) -> u8 {
    2
}

impl LabelStyle {
    pub(crate) fn compute_auto_significant_digits(
        scale: AxisScale,
        min: f64,
        max: f64,
        major_spacing: f64,
    ) -> u8 {
        match scale {
            AxisScale::Linear => auto_sig_linear(min, max, major_spacing),
            AxisScale::Logarithmic => auto_sig_log(min, max, major_spacing),
            // The decimals follow each value's tail (#209); one digit of it.
            AxisScale::Probability(_) => 1,
            // Degrees of latitude, read like a linear axis (#699).
            AxisScale::WebMercator => auto_sig_linear(min, max, major_spacing),
        }
    }
}

impl AxisOptions {
    /// Set `label_style.significant_digits` for the range and spacing the
    /// labels print: the shown range with a [`AxisOptions::unit`] (#273).
    pub fn auto_significant_digits(&mut self) {
        let (min, max) = self.shown_range();
        let sig = LabelStyle::compute_auto_significant_digits(
            self.scale.clone(),
            min,
            max,
            self.major_spacing,
        );
        self.label_style.significant_digits = sig.max(1);
    }
}

impl Config {
    #[cfg(test)]
    pub(crate) fn auto_significant_digits_all(&mut self) {
        self.top_x.auto_significant_digits();
        self.bottom_x.auto_significant_digits();
        self.left_y.auto_significant_digits();
        self.right_y.auto_significant_digits();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The spec's examples, and an all-zero range, which falls back to one
    // digit. Every result is in 1..=15.
    #[test]
    fn sig_digits_spec_examples() {
        let cases: &[(f64, f64, f64, u8)] = &[
            (0.0, 1.0, 0.2, 2),
            (0.0, 1000.0, 200.0, 4),
            (0.0, 0.01, 0.002, 2),
            (-5.0, 5.0, 1.0, 1),
            (100.0, 110.0, 2.0, 3),
            (0.0, 0.0, 0.0, 1),
        ];
        for &(min, max, step, expected) in cases {
            let got =
                LabelStyle::compute_auto_significant_digits(AxisScale::Linear, min, max, step);
            assert!((1..=15).contains(&got), "sig out of bounds: {}", got);
            assert_eq!(got, expected, "min={}, max={}, step={}", min, max, step);
        }
    }

    #[test]
    fn log_sig_digits_default_2() {
        let s =
            LabelStyle::compute_auto_significant_digits(AxisScale::Logarithmic, 0.001, 1000.0, 1.0);
        assert_eq!(s, 2);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn timestamp_format_serde_roundtrip() {
        let fmt = LabelFormat::Timestamp(TimestampLabelFormat {
            unit: TimestampUnit::Milliseconds,
            timezone: TimestampZone::FixedOffsetMinutes(540),
            label: TimestampLabelMode::Pattern("%Y-%m-%d %H:%M:%S.%f".into()),
            fractional: FractionalSecondDigits::Fixed(3),
            tick_policy: TimestampTickPolicy::NumericSpacing,
            step: None,
            period_labels: false,
        });
        let json = serde_json::to_string(&fmt).unwrap();
        let got: LabelFormat = serde_json::from_str(&json).unwrap();
        assert_eq!(got, fmt);
    }

    #[test]
    fn plain_auto_writes_the_bounded_axis_form() {
        for (value, text) in [
            (0.0, "0"),
            (-0.0, "0"),
            (2.5, "2.5"),
            (-0.125, "-0.125"),
            (1000.0, "1000"),
            (0.001, "0.001"),
            (0.000_999_9, "1.00e-3"),
            (0.000_999_999_6, "1.00e-3"),
            (999_999.999_999_6, "1000000"),
            (1e6, "1.00e6"),
            (-5e-4, "-5.00e-4"),
            (1_234_567.0, "1.23e6"),
            (0.123_456_789, "0.123457"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
            (f64::NAN, "NaN"),
        ] {
            assert_eq!(PlainNumberFormat::AUTO.format(value), text, "{value:?}");
        }
        assert_eq!(
            crate::defaults::plain_number_format(),
            PlainNumberFormat::AUTO
        );
        // `trim_zeros` does not change the automatic form.
        let trimmed = PlainNumberFormat {
            trim_zeros: true,
            ..PlainNumberFormat::AUTO
        };
        assert_eq!(trimmed.format(2.5), "2.5");
        assert_eq!(trimmed.format(1e7), "1.00e7");
    }

    #[test]
    fn plain_fixed_decimals_trim_only_when_asked() {
        let fixed = |decimals, trim_zeros| PlainNumberFormat {
            decimals: Some(decimals),
            trim_zeros,
            ..PlainNumberFormat::AUTO
        };
        for (format, value, text) in [
            (fixed(2, false), 2.5, "2.50"),
            (fixed(2, true), 2.5, "2.5"),
            (fixed(2, true), 3.0, "3"),
            (fixed(0, false), 100.0, "100"),
            (fixed(0, true), 100.0, "100"),
            (fixed(1, false), -0.0, "-0.0"),
            (fixed(0, true), -0.0, "-0"),
            (fixed(1, true), -0.04, "-0"),
            (fixed(3, false), 1e7, "10000000.000"),
            (fixed(1, true), f64::NAN, "NaN"),
            (fixed(1, true), f64::INFINITY, "inf"),
        ] {
            assert_eq!(format.format(value), text, "{format:?} {value:?}");
        }
    }

    /// Thousands separator, decimal sign, prefix and suffix (#820): the
    /// minus sign comes first, the exponent form keeps its digits, and an
    /// affix too long or with a control character is refused.
    #[test]
    fn plain_format_groups_digits_and_adds_affixes() {
        let base = PlainNumberFormat::AUTO;
        let money = base
            .with_decimals(Some(2))
            .with_thousands(Some(','))
            .with_prefix(NumberAffix::new("$"));
        assert_eq!(money.format(1_234_567.891), "$1,234,567.89");
        assert_eq!(money.format(-1234.5), "-$1,234.50");
        assert_eq!(money.format(999.0), "$999.00");
        assert_eq!(money.format(0.0), "$0.00");
        let european = base
            .with_decimals(Some(1))
            .with_thousands(Some('.'))
            .with_decimal(Some(','))
            .with_suffix(NumberAffix::new(" %"));
        assert_eq!(european.format(12345.67), "12.345,7 %");
        let grouped = base.with_thousands(Some('\u{202f}'));
        assert_eq!(grouped.format(2.5e7), "2.50e7", "the exponent form");
        assert_eq!(grouped.format(123456.0), "123\u{202f}456");
        assert_eq!(grouped.format(f64::NAN), "NaN");
        assert!(NumberAffix::new("0123456789abcdefg").is_none());
        assert!(NumberAffix::new("a\nb").is_none());
        assert_eq!(NumberAffix::new(" mmHg").unwrap().as_str(), " mmHg");
    }

    /// Elapsed time (#820): `h:mm:ss` from an hour on, `m:ss` below it,
    /// decimals on the seconds, a negative duration with one minus sign.
    #[test]
    fn plain_format_writes_elapsed_time() {
        let minutes = PlainNumberFormat::AUTO.with_duration(Some(DurationUnit::Minutes));
        assert_eq!(minutes.format(90.0), "1:30:00");
        assert_eq!(minutes.format(5.5), "5:30");
        assert_eq!(minutes.format(-5.5), "-5:30");
        let seconds = PlainNumberFormat::AUTO.with_duration(Some(DurationUnit::Seconds));
        assert_eq!(seconds.format(59.96), "1:00");
        assert_eq!(seconds.format(3725.0), "1:02:05");
        assert_eq!(seconds.format(0.0), "0:00");
        assert_eq!(seconds.with_decimals(Some(2)).format(61.257), "1:01.26");
        let hours = PlainNumberFormat::AUTO
            .with_duration(Some(DurationUnit::Hours))
            .with_suffix(NumberAffix::new(" h"));
        assert_eq!(hours.format(1.5), "1:30:00 h");
        assert_eq!(hours.format(f64::INFINITY), "inf h");
    }

    #[cfg(feature = "serde")]
    #[test]
    fn plain_format_serde_writes_only_what_is_set() {
        let auto = LabelFormat::Plain(PlainNumberFormat::AUTO);
        assert_eq!(serde_json::to_string(&auto).unwrap(), r#"{"Plain":{}}"#);
        assert_eq!(
            serde_json::from_str::<LabelFormat>(r#"{"Plain":{}}"#).unwrap(),
            auto
        );
        let fixed = LabelFormat::Plain(PlainNumberFormat {
            decimals: Some(1),
            trim_zeros: true,
            ..PlainNumberFormat::AUTO
        });
        let json = serde_json::to_string(&fixed).unwrap();
        assert_eq!(json, r#"{"Plain":{"decimals":1,"trim_zeros":true}}"#);
        assert_eq!(serde_json::from_str::<LabelFormat>(&json).unwrap(), fixed);
        // The #820 options write only when set, and an affix as a string.
        let money = LabelFormat::Plain(
            PlainNumberFormat::AUTO
                .with_thousands(Some(','))
                .with_prefix(NumberAffix::new("$"))
                .with_duration(Some(DurationUnit::Minutes)),
        );
        let json = serde_json::to_string(&money).unwrap();
        assert_eq!(
            json,
            r#"{"Plain":{"thousands":",","prefix":"$","duration":"Minutes"}}"#
        );
        assert_eq!(serde_json::from_str::<LabelFormat>(&json).unwrap(), money);
        assert!(
            serde_json::from_str::<LabelFormat>(r#"{"Plain":{"suffix":"far too long a suffix"}}"#)
                .is_err()
        );
        assert_eq!(
            serde_json::from_str::<LabelFormat>(r#"{"Plain":{"decimals":2}}"#).unwrap(),
            LabelFormat::Plain(PlainNumberFormat {
                decimals: Some(2),
                ..PlainNumberFormat::AUTO
            })
        );
    }

    /// Every label of the linear ticks `k · step` for `k` in `ks`, over the
    /// range `min..max`, in `format`.
    fn auto_labels(
        format: AutoNumberFormat,
        step: f64,
        ks: std::ops::RangeInclusive<i32>,
    ) -> Vec<String> {
        let (lo, hi) = (f64::from(*ks.start()) * step, f64::from(*ks.end()) * step);
        ks.map(|k| {
            format
                .linear_tick(f64::from(k) * step, step, lo, hi)
                .to_ascii()
        })
        .collect()
    }

    // #357: the typical tick sets print the decimals their step needs and
    // no more, the same count on every tick of the axis.
    #[test]
    fn auto_linear_ticks_print_the_decimals_the_step_needs() {
        let auto = AutoNumberFormat::DEFAULT;
        assert_eq!(
            auto_labels(auto, 0.2, 0..=5),
            ["0.0", "0.2", "0.4", "0.6", "0.8", "1.0"]
        );
        assert_eq!(
            auto_labels(auto, 0.25, 0..=4),
            ["0.00", "0.25", "0.50", "0.75", "1.00"]
        );
        assert_eq!(
            auto_labels(auto, 1.0, -3..=3),
            ["-3", "-2", "-1", "0", "1", "2", "3"]
        );
        assert_eq!(
            auto_labels(auto, 2000.0, 0..=5),
            ["0", "2000", "4000", "6000", "8000", "10000"]
        );
        assert_eq!(
            auto_labels(auto, 2.0, 0..=5),
            ["0", "2", "4", "6", "8", "10"]
        );
        assert_eq!(
            auto_labels(auto, 0.5, -2..=2),
            ["-1.0", "-0.5", "0.0", "0.5", "1.0"]
        );
        assert_eq!(
            auto_labels(auto, 0.002, -1..=1),
            ["-0.002", "0.000", "0.002"]
        );
        // A step of 1e-4 still prints plain: the window is matplotlib's.
        assert_eq!(
            auto_labels(auto, 1e-4, 0..=2),
            ["0.0000", "0.0001", "0.0002"]
        );
    }

    #[test]
    fn auto_linear_trimmed_form_drops_each_ticks_trailing_zeros() {
        let trimmed = AutoNumberFormat {
            uniform_decimals: false,
            ..AutoNumberFormat::DEFAULT
        };
        assert_eq!(
            auto_labels(trimmed, 0.2, 0..=5),
            ["0", "0.2", "0.4", "0.6", "0.8", "1"]
        );
        assert_eq!(
            auto_labels(trimmed, 0.25, 0..=4),
            ["0", "0.25", "0.5", "0.75", "1"]
        );
    }

    // Walk residues (`3 · 0.1 = 0.30000000000000004`, a zero walked to
    // `-1e-17`) print as the round value, and never as `-0`.
    #[test]
    fn auto_linear_ticks_absorb_walk_residues() {
        let auto = AutoNumberFormat::DEFAULT;
        assert_eq!(auto.linear_tick(3.0 * 0.1, 0.1, 0.0, 1.0).to_ascii(), "0.3");
        assert_eq!(auto.linear_tick(-1e-17, 0.1, -1.0, 1.0).to_ascii(), "0.0");
        assert_eq!(auto.linear_tick(-0.0, 1.0, -1.0, 1.0).to_ascii(), "0");
        // A fitted step that writes no round number keeps two decimals past
        // its first digit.
        assert_eq!(
            auto.linear_tick(2.0 * 1.312815, 1.312815, 0.0, 5.0)
                .to_ascii(),
            "2.63"
        );
        assert_eq!(auto.linear_tick(f64::NAN, 1.0, 0.0, 5.0).to_ascii(), "NaN");
    }

    #[test]
    fn auto_linear_switches_to_an_exponent_outside_the_window() {
        let auto = AutoNumberFormat::DEFAULT;
        // 1e-6 steps: order of magnitude -5 at the range's end.
        assert_eq!(
            auto_labels(auto, 2e-6, 0..=5),
            ["0", "2e-6", "4e-6", "6e-6", "8e-6", "1.0e-5"]
        );
        assert_eq!(
            auto_labels(auto, 1e-6, -2..=2),
            ["-2e-6", "-1e-6", "0", "1e-6", "2e-6"]
        );
        // 1e9 values.
        assert_eq!(auto_labels(auto, 1e9, 0..=3), ["0", "1e9", "2e9", "3e9"]);
        assert_eq!(auto_labels(auto, 5e8, 2..=4), ["1.0e9", "1.5e9", "2.0e9"]);
        assert_eq!(
            auto_labels(auto, 5e8, -4..=-2),
            ["-2.0e9", "-1.5e9", "-1.0e9"]
        );
        // Order 5 stays plain; order 6 switches.
        assert_eq!(auto_labels(auto, 2e5, 0..=2), ["0", "200000", "400000"]);
        assert_eq!(auto_labels(auto, 5e5, 0..=2), ["0", "5e5", "1.0e6"]);
        let engineering = AutoNumberFormat {
            notation: ExponentNotation::Engineering,
            ..AutoNumberFormat::DEFAULT
        };
        assert_eq!(
            auto_labels(engineering, 2e-6, 0..=5),
            ["0", "2e-6", "4e-6", "6e-6", "8e-6", "10e-6"]
        );
        assert_eq!(auto_labels(engineering, 5e9, 0..=2), ["0", "5e9", "10e9"]);
        // Wider limits keep the plain form.
        let wide = AutoNumberFormat {
            exponent_low: -8,
            exponent_high: 12,
            ..AutoNumberFormat::DEFAULT
        };
        assert_eq!(
            auto_labels(wide, 1e9, 0..=2),
            ["0", "1000000000", "2000000000"]
        );
        assert_eq!(auto_labels(wide, 2e-6, 0..=1), ["0.000000", "0.000002"]);
    }

    // A mantissa that rounds to the next power moves to that exponent.
    #[test]
    fn auto_exponent_mantissa_rounds_into_the_next_power() {
        let auto = AutoNumberFormat::DEFAULT;
        assert_eq!(
            auto.linear_tick(9.999_999e8, 1e9, 0.0, 2e9).to_ascii(),
            "1e9"
        );
    }

    #[test]
    fn auto_log_ticks_use_significant_digits_and_the_window() {
        let auto = AutoNumberFormat::DEFAULT;
        let log = |value| auto.log_tick(value, 2).to_ascii();
        assert_eq!(log(1.0), "1");
        assert_eq!(log(0.01), "0.01");
        assert_eq!(log(1000.0), "1000");
        assert_eq!(log(2.5e-3), "0.0025");
        assert_eq!(log(1e-6), "1e-6");
        assert_eq!(log(1e9), "1e9");
        assert_eq!(log(2.5e9), "2.5e9");
        assert_eq!(log(0.0), "0");
        let engineering = AutoNumberFormat {
            notation: ExponentNotation::Engineering,
            ..AutoNumberFormat::DEFAULT
        };
        assert_eq!(engineering.log_tick(2.5e10, 2).to_ascii(), "25e9");
    }

    // The default typesets an exponent tick as `Power` does (`2×10⁹`,
    // `10⁹` for a mantissa of one); a plain tick stays plain text.
    #[test]
    fn auto_power_ticks_typeset_the_exponent() {
        let ls = crate::defaults::label_style_x();
        let typeset = |value: f64, step: f64, max: f64| {
            let text = AutoNumberFormat::DEFAULT.linear_tick(value, step, 0.0, max);
            let rich = crate::chrome::format_tick_auto_power(&text, &ls);
            let shown: String = rich
                .segments
                .iter()
                .filter(|s| s.text != '\u{200B}')
                .map(|s| s.text)
                .collect();
            (shown, rich.segments.iter().any(|s| s.math_parent.is_some()))
        };
        assert_eq!(typeset(2e9, 1e9, 3e9), ("2×109".into(), true));
        assert_eq!(typeset(1e9, 1e9, 3e9), ("109".into(), true));
        assert_eq!(typeset(1.5e9, 5e8, 3e9), ("1.5×109".into(), true));
        assert_eq!(typeset(8e-6, 2e-6, 1e-5), ("8×10-6".into(), true));
        assert_eq!(typeset(0.8, 0.2, 1.0), ("0.8".into(), false));
        // The power of `format_tick_power` for the same value is the same.
        let power = crate::chrome::format_tick_power(2e9, 1, &ls);
        let auto = crate::chrome::format_tick_auto_power(
            &AutoNumberFormat::DEFAULT.linear_tick(2e9, 1e9, 0.0, 3e9),
            &ls,
        );
        assert_eq!(power, auto);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn auto_format_serde_writes_only_what_differs_from_the_default() {
        let auto = LabelFormat::Auto(AutoNumberFormat::DEFAULT);
        assert_eq!(serde_json::to_string(&auto).unwrap(), r#"{"Auto":{}}"#);
        assert_eq!(
            serde_json::from_str::<LabelFormat>(r#"{"Auto":{}}"#).unwrap(),
            auto
        );
        let custom = LabelFormat::Auto(AutoNumberFormat {
            uniform_decimals: false,
            notation: ExponentNotation::Scientific,
            exponent_low: -3,
            exponent_high: 4,
        });
        let json = serde_json::to_string(&custom).unwrap();
        assert_eq!(
            json,
            r#"{"Auto":{"uniform_decimals":false,"notation":"Scientific","exponent_low":-3,"exponent_high":4}}"#
        );
        assert_eq!(serde_json::from_str::<LabelFormat>(&json).unwrap(), custom);
        // The documented default of a document stays `Decimal` (#357).
        assert_eq!(
            crate::defaults::config().bottom_x.label_style.format,
            LabelFormat::Decimal
        );
    }

    // auto_significant_digits mutates only the sig field, and
    // auto_significant_digits_all only the sig fields.
    #[test]
    fn auto_sig_changes_only_sig_fields() {
        let mut cfg = crate::defaults::config();
        let before = cfg.clone();
        cfg.top_x.auto_significant_digits();
        let mut expected = before.clone();
        expected.top_x.label_style.significant_digits = LabelStyle::compute_auto_significant_digits(
            AxisScale::Linear,
            expected.top_x.min,
            expected.top_x.max,
            expected.top_x.major_spacing,
        );
        assert_eq!(cfg, expected);

        let mut cfg = before.clone();
        cfg.auto_significant_digits_all();
        assert!(cfg.top_x.label_style.significant_digits >= 1);
        assert!(cfg.bottom_x.label_style.significant_digits >= 1);
        assert!(cfg.left_y.label_style.significant_digits >= 1);
        assert!(cfg.right_y.label_style.significant_digits >= 1);
        assert_eq!(cfg.chart_area, before.chart_area);
        assert_eq!(cfg.grid, before.grid);
        assert_eq!(cfg.chart_title, before.chart_title);
    }
}
