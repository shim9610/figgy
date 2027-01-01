use crate::color::Color;

pub mod math;
pub mod tex;

pub use math::{
    AccentKind, FracStyle, Limits, MAX_MATH_DEPTH, MathClass, MathCursor, MathError, MathErrorKind,
    MathKind, MathNode, MathSlot, MathStyle, OverUnder, math_alphanumeric, math_class,
};

/// A rich text value composed of styled segments.
///
/// Its segments may hold math layout nodes ([`math`]); a document whose
/// segment tree is malformed ([`RichText::validate_math`]) fails to parse.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "rich_text_serde::RichTextIn")
)]
#[non_exhaustive]
pub struct RichText {
    pub segments: Vec<RichSegment>,
    pub color: Color,
    pub font_size: f32,
    /// Font family name (e.g. "Noto Sans"). Resolved by the renderer's text
    /// stack: runtime-registered fonts → system fonts (native only) →
    /// bundled Liberation Sans. Empty string = bundled font. A character the
    /// resolved face cannot draw falls back per character to registered
    /// fonts, the bundled face, then (native only) installed system fonts.
    pub font: String,
    /// Where each line of a multi-line text sits inside the block. Additive
    /// schema: documents written before it existed parse as `Left` (the only
    /// layout they could have had), and `Left` is not serialized, so their
    /// JSON round-trips unchanged.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::text_align",
            skip_serializing_if = "TextAlign::is_left"
        )
    )]
    pub align: TextAlign,
    /// The least baseline-to-baseline distance between two lines, in font
    /// sizes (`0.8..=4`, #825): the space between the entries of a legend,
    /// or between the lines of any other multi-line text. A line whose ink
    /// reaches further still never overlaps its neighbour. `None` keeps the
    /// spacing every text had before the field existed (1.15, and an ink
    /// gap of 0.2 font sizes), so older documents draw unchanged.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub line_height_em: Option<f32>,
}

impl RichText {
    /// Text of `segments` in `color`, `font_size` and `font`, aligned left.
    pub fn new(
        segments: Vec<RichSegment>,
        color: Color,
        font_size: f32,
        font: impl Into<String>,
    ) -> Self {
        Self {
            line_height_em: None,
            segments,
            color,
            font_size,
            font: font.into(),
            align: TextAlign::Left,
        }
    }

    /// Sets [`Self::segments`], for chained construction.
    pub fn with_segments(mut self, segments: Vec<RichSegment>) -> Self {
        self.segments = segments;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::font_size`], for chained construction.
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// Sets [`Self::font`], for chained construction.
    pub fn with_font(mut self, font: String) -> Self {
        self.font = font;
        self
    }

    /// Sets [`Self::align`], for chained construction.
    pub fn with_align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }
}

/// Horizontal alignment of the lines of a [`RichText`] inside its block.
///
/// The block is as wide as its widest line, and placement code positions that
/// block; alignment only decides where each shorter line spends its slack
/// (the block width minus its own width): none of it before the line, half,
/// or all. The block's measured envelope is therefore the same for every
/// alignment, so selection and hit boxes need no change, and single-line text
/// (no slack) is unaffected. Tab-column cells move with their line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum TextAlign {
    /// Every line starts at the block's left edge — the layout all text had
    /// before alignment existed.
    Left,
    /// Each line is centred on the block.
    Center,
    /// Every line ends at the block's right edge.
    Right,
}

impl TextAlign {
    /// `true` for the default, `Left`. Used to keep it out of serialized JSON.
    #[cfg(feature = "serde")]
    fn is_left(&self) -> bool {
        *self == TextAlign::Left
    }

    /// Horizontal offset of a line `line_width` wide inside a block
    /// `block_width` wide. `Left` is exactly `0.0` whatever the widths, so
    /// left-aligned layout never depends on the slack arithmetic.
    pub fn line_offset(self, block_width: f32, line_width: f32) -> f32 {
        match self {
            TextAlign::Left => 0.0,
            TextAlign::Center => (block_width - line_width) * 0.5,
            TextAlign::Right => block_width - line_width,
        }
    }
}

/// The character set a [`RichSegment`]'s `text` is drawn from.
///
/// One value per segment, so meaningless combinations (Greek and math at
/// once) cannot be written. Serialized as the `greek` flag the documents
/// have always carried, plus a `math` flag written only for [`CharSet::Math`]
/// (see [`RichSegment`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum CharSet {
    /// The character as given, from the text font: the layout of every
    /// segment written with `"greek": false`.
    #[default]
    Text,
    /// Latin `a`–`z` / `A`–`Z` drawn as the Greek letter of the Adobe Symbol
    /// mapping ([`greek_char`]); other characters pass through. The layout of
    /// a segment written with `"greek": true`.
    Greek,
    /// A math character, given as itself (`∑`, `≤`, `∂`, `∇`, `x`, …), drawn
    /// from the math font ([`math`]): with `italic` and `bold` through the
    /// Mathematical Alphanumeric Symbols ([`math_alphanumeric`]), and inside
    /// a math node spaced by its Unicode math class ([`math_class`]). A
    /// consumer that ignores the set draws it as [`CharSet::Text`].
    Math,
}

impl CharSet {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads: the list the renderer's tests drive through each `match`
    /// that takes a wildcard arm outside this crate. Not a host API (#551).
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Text, Self::Greek, Self::Math];
}

/// [`CharSet::ALL`] lists every variant once, in declaration order. A new
/// variant fails to compile here until it is added to `ALL` and given the
/// next position, and `ARMS` counts the arms (#551).
#[cfg(test)]
#[test]
fn char_set_all_lists_every_variant() {
    const ARMS: usize = 3;
    let position = |value: &CharSet| match value {
        CharSet::Text => 0,
        CharSet::Greek => 1,
        CharSet::Math => 2,
    };
    let positions: Vec<usize> = CharSet::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl CharSet {
    /// The character drawn for `c` in this set: [`greek_char`] for
    /// [`CharSet::Greek`], `c` itself for [`CharSet::Text`] and
    /// [`CharSet::Math`].
    pub fn glyph_char(self, c: char) -> char {
        match self {
            CharSet::Greek => greek_char(c),
            CharSet::Text | CharSet::Math => c,
        }
    }
}

/// One styled character of a [`RichText`].
///
/// Serialized form: the fields in declaration order, with `char_set` written
/// as `"greek"` (`true` only for [`CharSet::Greek`]) followed by
/// `"math": true` only for [`CharSet::Math`], so documents written before
/// `CharSet` existed parse and re-serialize byte for byte. A document that
/// sets both `"greek": true` and `"math": true` is rejected.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(try_from = "segment_serde::RichSegmentIn")
)]
#[non_exhaustive]
pub struct RichSegment {
    /// The character. A Unicode superscript or subscript character (`⁻`,
    /// `²`, `₀`, …) is kept as written and draws as its base character at
    /// that script position ([`unicode_script_char`]), combined with the
    /// flags below.
    pub text: char,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub superscript: bool,
    pub subscript: bool,
    /// The character set `text` is drawn from. Replaces the former
    /// `greek: bool` (`true` is [`CharSet::Greek`], `false` is
    /// [`CharSet::Text`]).
    pub char_set: CharSet,
    /// Per-segment ink color. `None` inherits `RichText.color`.
    pub color: Option<Color>,
    /// Per-segment base font size. `None` inherits `RichText.font_size`;
    /// the sub/superscript ratio applies on top of the effective size.
    pub font_size: Option<f32>,
    /// Fixed advance in em (× effective font size). The glyph ink is drawn
    /// horizontally centered inside the field; the advance itself ignores
    /// glyph metrics entirely. This is what gives legend marks an exact,
    /// font-size-relative width no glyph combination could guarantee.
    pub field_em: Option<f32>,
    /// Render as a horizontal rule (drawn bar) spanning the full advance
    /// instead of a glyph — the line part of legend marks. `text` stays as
    /// a fallback character for consumers that ignore the flag.
    pub rule: bool,
    /// Optional dash pattern for a rule segment, in em units. Values are
    /// multiplied by the effective segment font size at draw time.
    pub rule_dash: Option<Vec<f32>>,
    /// Bar thickness of a rule segment in em (× effective font size).
    /// `None` draws [`RULE_THICKNESS_EM`], the thickness every rule had
    /// before the field existed, so older documents draw unchanged. Legend
    /// marks built from a series ([`crate::legend::series_symbol_segments`])
    /// store the series' stroke width here. Ignored on glyph segments.
    pub rule_thickness_em: Option<f32>,
    /// Optional band painted under a rule segment, from the rule down to the
    /// baseline: the legend mark of a filled line series. `None` draws the
    /// rule alone. Ignored on glyph segments.
    pub rule_band: Option<Color>,
    /// This segment governs a math layout: its group id and what it lays
    /// out ([`math`]). `None` for every segment of a text without math.
    pub math_node: Option<MathNode>,
    /// The math node and slot this segment belongs to: its direct parent.
    /// `None` outside math nodes.
    pub math_parent: Option<MathSlot>,
    /// The series a legend symbol segment stands for
    /// ([`crate::legend::series_symbol_segments`] sets it). Legend updates
    /// pair a symbol with its series by this id, not by position, so an
    /// entry keeps its own series' mark when series are reordered or one has
    /// no entry. `None` on every other segment, and on symbols written
    /// before the field existed.
    pub series_id: Option<String>,
    /// The fill pattern a legend swatch draws over its glyph's square
    /// (#790): a patterned bar's, box's, violin's or range bar's mark
    /// ([`crate::legend::series_symbol_segments`] sets it). On a rule it is
    /// drawn over the rule's band: a line's patterned fill (#901); a rule
    /// without a band ignores it. `None` on every other segment.
    pub swatch_pattern: Option<crate::FillPattern>,
    /// The outline a legend mark draws around its glyph (#825, #921): an
    /// outlined bar's, box's, polygon's or marker's mark
    /// ([`crate::legend::series_symbol_segments`] sets it). On the filled
    /// square, and on a swatch widened by [`Self::swatch_width_em`], it is
    /// drawn inside the box; on any other glyph it is a ring `width_em` wide
    /// outside the glyph's edge, drawn under the glyph. `None` on every
    /// other segment. Ignored on rules.
    pub swatch_outline: Option<SwatchOutline>,
    /// The inside of an open marker glyph (`○ □ △ ▽ ◁ ▷ ◊`), drawn under
    /// the glyph (#921): the mark of a marker with a
    /// [`ground`](crate::data_config::DataScatterStyleConfig::ground).
    /// Other glyphs and rules ignore it. `None` on every other segment.
    pub swatch_ground: Option<Color>,
    /// The width, in em of the segment's font size, of a swatch wider than
    /// its square (#924): the glyph is drawn as a rectangle this wide and
    /// as high as the glyph's ink, centred in its field, with the pattern
    /// and outline filling it; the segment advances by the larger of its
    /// field and this width. `0.1..=8`. `None` draws the glyph itself.
    /// Ignored on rules and on segments without a field.
    pub swatch_width_em: Option<f32>,
    /// The height, in em of the segment's font size, of a swatch drawn
    /// as a rectangle (#1054): the mark is this high, centred on the
    /// middle of the font's capital letters, with the pattern and outline
    /// filling it. With [`Self::swatch_width_em`] unset the mark is a
    /// square this high; the segment advances by the larger of its field
    /// and the mark's width, and its line reserves the mark's height.
    /// `0.1..=4`. `None` keeps the height of the glyph's ink. Ignored on
    /// rules and on segments without a field.
    pub swatch_height_em: Option<f32>,
}

/// The outline of a legend swatch (#825): its colour and its width in em
/// of the segment's font size, as a rule's thickness is
/// ([`RichSegment::rule_thickness_em`]), so the mark keeps its proportions
/// at every text size and export scale. Drawn inside the swatch's square.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SwatchOutline {
    pub color: Color,
    pub width_em: f32,
}

impl RichSegment {
    /// Sets [`Self::text`], for chained construction.
    pub fn with_text(mut self, text: char) -> Self {
        self.text = text;
        self
    }

    /// Sets [`Self::bold`], for chained construction.
    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    /// Sets [`Self::italic`], for chained construction.
    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    /// Sets [`Self::underline`], for chained construction.
    pub fn with_underline(mut self, underline: bool) -> Self {
        self.underline = underline;
        self
    }

    /// Sets [`Self::superscript`], for chained construction.
    pub fn with_superscript(mut self, superscript: bool) -> Self {
        self.superscript = superscript;
        self
    }

    /// Sets [`Self::subscript`], for chained construction.
    pub fn with_subscript(mut self, subscript: bool) -> Self {
        self.subscript = subscript;
        self
    }

    /// Sets [`Self::char_set`], for chained construction.
    pub fn with_char_set(mut self, char_set: CharSet) -> Self {
        self.char_set = char_set;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::font_size`], for chained construction.
    pub fn with_font_size(mut self, font_size: Option<f32>) -> Self {
        self.font_size = font_size;
        self
    }

    /// Sets [`Self::field_em`], for chained construction.
    pub fn with_field_em(mut self, field_em: Option<f32>) -> Self {
        self.field_em = field_em;
        self
    }

    /// Sets [`Self::rule`], for chained construction.
    pub fn with_rule(mut self, rule: bool) -> Self {
        self.rule = rule;
        self
    }

    /// Sets [`Self::rule_dash`], for chained construction.
    pub fn with_rule_dash(mut self, rule_dash: Option<Vec<f32>>) -> Self {
        self.rule_dash = rule_dash;
        self
    }

    /// Sets [`Self::math_node`], for chained construction.
    pub fn with_math_node(mut self, math_node: Option<MathNode>) -> Self {
        self.math_node = math_node;
        self
    }

    /// Sets [`Self::math_parent`], for chained construction.
    pub fn with_math_parent(mut self, math_parent: Option<MathSlot>) -> Self {
        self.math_parent = math_parent;
        self
    }

    /// Sets [`Self::series_id`], for chained construction.
    pub fn with_series_id(mut self, series_id: Option<String>) -> Self {
        self.series_id = series_id;
        self
    }
}

/// The wire form of [`RichSegment`]. `char_set` is two keys on the wire, so
/// the segment serializes through a borrowed view and deserializes through
/// an owned mirror that is moved, field by field, into the segment. A field
/// added to `RichSegment` is added to both, with its `skip_serializing_if`.
#[cfg(feature = "serde")]
mod segment_serde {
    use super::{CharSet, MathNode, MathSlot, RichSegment};
    use crate::color::Color;

    #[derive(serde::Serialize)]
    #[serde(rename = "RichSegment")]
    pub(super) struct RichSegmentOut<'a> {
        text: char,
        bold: bool,
        italic: bool,
        underline: bool,
        superscript: bool,
        subscript: bool,
        greek: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        math: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        color: Option<&'a Color>,
        #[serde(skip_serializing_if = "Option::is_none")]
        font_size: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        field_em: Option<f32>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        rule: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        rule_dash: Option<&'a [f32]>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rule_thickness_em: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rule_band: Option<&'a Color>,
        #[serde(skip_serializing_if = "Option::is_none")]
        math_node: Option<&'a MathNode>,
        #[serde(skip_serializing_if = "Option::is_none")]
        math_parent: Option<&'a MathSlot>,
        #[serde(skip_serializing_if = "Option::is_none")]
        series_id: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        swatch_pattern: Option<&'a crate::FillPattern>,
        #[serde(skip_serializing_if = "Option::is_none")]
        swatch_outline: Option<&'a super::SwatchOutline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        swatch_ground: Option<&'a Color>,
        #[serde(skip_serializing_if = "Option::is_none")]
        swatch_width_em: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        swatch_height_em: Option<f32>,
    }

    impl<'a> From<&'a RichSegment> for RichSegmentOut<'a> {
        fn from(seg: &'a RichSegment) -> Self {
            Self {
                text: seg.text,
                bold: seg.bold,
                italic: seg.italic,
                underline: seg.underline,
                superscript: seg.superscript,
                subscript: seg.subscript,
                greek: seg.char_set == CharSet::Greek,
                math: seg.char_set == CharSet::Math,
                color: seg.color.as_ref(),
                font_size: seg.font_size,
                field_em: seg.field_em,
                rule: seg.rule,
                rule_dash: seg.rule_dash.as_deref(),
                rule_thickness_em: seg.rule_thickness_em,
                rule_band: seg.rule_band.as_ref(),
                math_node: seg.math_node.as_ref(),
                math_parent: seg.math_parent.as_ref(),
                series_id: seg.series_id.as_deref(),
                swatch_pattern: seg.swatch_pattern.as_ref(),
                swatch_outline: seg.swatch_outline.as_ref(),
                swatch_ground: seg.swatch_ground.as_ref(),
                swatch_width_em: seg.swatch_width_em,
                swatch_height_em: seg.swatch_height_em,
            }
        }
    }

    #[derive(serde::Deserialize)]
    #[serde(rename = "RichSegment")]
    pub(super) struct RichSegmentIn {
        text: char,
        bold: bool,
        italic: bool,
        underline: bool,
        superscript: bool,
        subscript: bool,
        greek: bool,
        /// Additive: absent in every document written before `CharSet`.
        #[serde(default)]
        math: bool,
        #[serde(default)]
        color: Option<Color>,
        #[serde(default)]
        font_size: Option<f32>,
        #[serde(default)]
        field_em: Option<f32>,
        #[serde(default)]
        rule: bool,
        #[serde(default)]
        rule_dash: Option<Vec<f32>>,
        /// Additive: absent in every document written before legend rules
        /// took their series' stroke width.
        #[serde(default)]
        rule_thickness_em: Option<f32>,
        #[serde(default)]
        rule_band: Option<Color>,
        /// Additive: absent in every document written before math nodes.
        #[serde(default)]
        math_node: Option<MathNode>,
        #[serde(default)]
        math_parent: Option<MathSlot>,
        /// Additive: absent in every document written before legend symbols
        /// named their series.
        #[serde(default)]
        series_id: Option<String>,
        /// Additive: absent in every document written before patterned
        /// swatches (#790).
        #[serde(default)]
        swatch_pattern: Option<crate::FillPattern>,
        /// Additive: absent in every document written before outlined
        /// swatches (#825).
        #[serde(default)]
        swatch_outline: Option<super::SwatchOutline>,
        /// Additive: absent in every document written before marker grounds
        /// in legends (#921).
        #[serde(default)]
        swatch_ground: Option<Color>,
        /// Additive: absent in every document written before wide swatches
        /// (#924).
        #[serde(default)]
        swatch_width_em: Option<f32>,
        /// Additive: absent in every document written before swatch
        /// heights (#1054).
        #[serde(default)]
        swatch_height_em: Option<f32>,
    }

    /// The error for a segment that names two character sets.
    pub(super) const GREEK_AND_MATH: &str =
        "a RichSegment cannot set both \"greek\": true and \"math\": true";

    impl TryFrom<RichSegmentIn> for RichSegment {
        type Error = &'static str;

        fn try_from(wire: RichSegmentIn) -> Result<Self, Self::Error> {
            let char_set = match (wire.greek, wire.math) {
                (false, false) => CharSet::Text,
                (true, false) => CharSet::Greek,
                (false, true) => CharSet::Math,
                (true, true) => return Err(GREEK_AND_MATH),
            };
            Ok(RichSegment {
                text: wire.text,
                bold: wire.bold,
                italic: wire.italic,
                underline: wire.underline,
                superscript: wire.superscript,
                subscript: wire.subscript,
                char_set,
                color: wire.color,
                font_size: wire.font_size,
                field_em: wire.field_em,
                rule: wire.rule,
                rule_dash: wire.rule_dash,
                rule_thickness_em: wire.rule_thickness_em,
                rule_band: wire.rule_band,
                math_node: wire.math_node,
                math_parent: wire.math_parent,
                series_id: wire.series_id,
                swatch_pattern: wire.swatch_pattern,
                swatch_outline: wire.swatch_outline,
                swatch_ground: wire.swatch_ground,
                swatch_width_em: wire.swatch_width_em,
                swatch_height_em: wire.swatch_height_em,
            })
        }
    }
}

/// The deserializing mirror of [`RichText`]: the same fields, moved into the
/// text once its math segment tree validates, so a malformed tree fails at
/// parse as a segment naming two character sets does. A field added to
/// `RichText` is added here too.
#[cfg(feature = "serde")]
mod rich_text_serde {
    use super::{RichSegment, RichText, TextAlign};
    use crate::color::Color;

    #[derive(serde::Deserialize)]
    #[serde(rename = "RichText")]
    pub(super) struct RichTextIn {
        segments: Vec<RichSegment>,
        color: Color,
        font_size: f32,
        font: String,
        #[serde(default = "crate::defaults::text_align")]
        align: TextAlign,
        /// Additive: absent in every document written before #825.
        #[serde(default)]
        line_height_em: Option<f32>,
    }

    impl TryFrom<RichTextIn> for RichText {
        type Error = super::MathError;

        fn try_from(wire: RichTextIn) -> Result<Self, Self::Error> {
            let text = RichText {
                segments: wire.segments,
                color: wire.color,
                font_size: wire.font_size,
                font: wire.font,
                align: wire.align,
                line_height_em: wire.line_height_em,
            };
            text.validate_math()?;
            Ok(text)
        }
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for RichSegment {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(&segment_serde::RichSegmentOut::from(self), serializer)
    }
}

/// The bar thickness, in em, of a rule segment that stores none
/// ([`RichSegment::rule_thickness_em`]): every rule drawn before the field
/// existed.
pub const RULE_THICKNESS_EM: f32 = 0.09;

impl RichSegment {
    /// One plain character: all style flags off, no per-segment overrides —
    /// color and font size inherit from the parent `RichText`.
    pub fn plain(text: char) -> Self {
        Self {
            text,
            bold: false,
            italic: false,
            underline: false,
            superscript: false,
            subscript: false,
            char_set: CharSet::Text,
            color: None,
            font_size: None,
            field_em: None,
            rule: false,
            rule_dash: None,
            rule_thickness_em: None,
            rule_band: None,
            math_node: None,
            math_parent: None,
            series_id: None,
            swatch_pattern: None,
            swatch_outline: None,
            swatch_ground: None,
            swatch_width_em: None,
            swatch_height_em: None,
        }
    }

    /// A drawn horizontal rule filling a fixed `width_em × font_size`
    /// advance — the line stroke of legend marks. `'—'` remains as the
    /// fallback text form.
    pub fn rule(width_em: f32, color: Option<Color>) -> Self {
        Self {
            field_em: Some(width_em),
            rule: true,
            color,
            ..Self::plain('—')
        }
    }

    /// A drawn horizontal rule with an optional dash pattern. Dash entries are
    /// expressed in em units so the pattern follows the legend font size.
    pub fn dashed_rule(width_em: f32, color: Option<Color>, dash_em: Vec<f32>) -> Self {
        Self {
            rule_dash: (!dash_em.is_empty()).then_some(dash_em),
            ..Self::rule(width_em, color)
        }
    }

    /// The same rule drawn `thickness_em` thick (× effective font size);
    /// `None` draws [`RULE_THICKNESS_EM`].
    pub fn with_rule_thickness(self, thickness_em: Option<f32>) -> Self {
        Self {
            rule_thickness_em: thickness_em,
            ..self
        }
    }

    /// The same rule with a band under it in `band`: the mark of a line series
    /// that fills the area under or beside its line.
    pub fn with_rule_band(self, band: Option<Color>) -> Self {
        Self {
            rule_band: band,
            ..self
        }
    }

    /// Sets [`Self::swatch_pattern`], for chained construction (#790).
    pub fn with_swatch_pattern(self, pattern: Option<crate::FillPattern>) -> Self {
        Self {
            swatch_pattern: pattern,
            ..self
        }
    }

    /// Sets [`Self::swatch_outline`], for chained construction (#825).
    pub fn with_swatch_outline(self, outline: Option<SwatchOutline>) -> Self {
        Self {
            swatch_outline: outline,
            ..self
        }
    }

    /// Sets [`Self::swatch_ground`], for chained construction (#921).
    pub fn with_swatch_ground(self, ground: Option<Color>) -> Self {
        Self {
            swatch_ground: ground,
            ..self
        }
    }

    /// Sets [`Self::swatch_width_em`], for chained construction (#924).
    pub fn with_swatch_width(self, width_em: Option<f32>) -> Self {
        Self {
            swatch_width_em: width_em,
            ..self
        }
    }

    /// Sets [`Self::swatch_height_em`], for chained construction (#1054).
    pub fn with_swatch_height(self, height_em: Option<f32>) -> Self {
        Self {
            swatch_height_em: height_em,
            ..self
        }
    }

    /// A glyph centered inside a fixed `width_em × font_size` advance.
    pub fn fielded(text: char, width_em: f32, color: Option<Color>) -> Self {
        Self {
            field_em: Some(width_em),
            color,
            ..Self::plain(text)
        }
    }
}

impl RichText {
    /// The limits a rich text a document carries is held to: font size
    /// 6..160, an RGBA colour of finite components in 0..1, a font name of
    /// at most 160 characters without control characters, at most 512
    /// segments and eight lines, no control characters but line breaks and
    /// tabs, and finite per-segment styles (size 6..160, colour, `field_em`
    /// 0..32, at most 32 dash entries of 0.01..32, a rule thickness of
    /// 0.01..4 em, a swatch outline of 0.01..1 em; a line height of
    /// 0.8..4 font sizes; a space inside a math
    /// node may take a negative `field_em` down to −32, the negative thin
    /// space `\!`). Chart titles and annotation texts are validated with it,
    /// after [`RichText::validate_math`].
    pub fn within_limits(&self) -> bool {
        fn range(v: f32, lo: f32, hi: f32) -> bool {
            v.is_finite() && (lo..=hi).contains(&v)
        }
        fn color(c: Color) -> bool {
            [c.r, c.g, c.b, c.a].into_iter().all(|v| range(v, 0., 1.))
        }
        range(self.font_size, 6., 160.)
            && self.spacing_and_swatches_valid()
            && color(self.color)
            && self.font.chars().count() <= 160
            && !self.font.chars().any(char::is_control)
            && self.segments.len() <= 512
            && self.segments.iter().filter(|s| s.text == '\n').count() <= 7
            && !self.segments.iter().any(|s| {
                (s.text.is_control() && !matches!(s.text, '\n' | '\t'))
                    || s.font_size.is_some_and(|v| !range(v, 6., 160.))
                    || s.color.is_some_and(|v| !color(v))
                    || s.field_em.is_some_and(|v| !range(v, -32., 32.))
                    || s.rule_dash
                        .as_ref()
                        .is_some_and(|d| d.len() > 32 || d.iter().any(|v| !range(*v, 0.01, 32.)))
                    || s.rule_thickness_em.is_some_and(|v| !range(v, 0.01, 4.))
            })
            && self.negative_fields_are_math_spaces()
    }

    /// Whether the text's line height (`0.8..=4` font sizes) and its
    /// swatches' outlines (`0.01..=1` em, a colour of finite components in
    /// 0..1), grounds (such a colour, #921), widths (`0.1..=8` em, #924), heights (`0.1..=4` em, #1054)
    /// and patterns are in range (#825): the part of
    /// [`Self::within_limits`] a legend, which holds any number of entries,
    /// is also held to.
    pub fn spacing_and_swatches_valid(&self) -> bool {
        fn range(v: f32, lo: f32, hi: f32) -> bool {
            v.is_finite() && (lo..=hi).contains(&v)
        }
        fn color_valid(c: &Color) -> bool {
            [c.r, c.g, c.b, c.a].into_iter().all(|v| range(v, 0., 1.))
        }
        self.line_height_em.is_none_or(|v| range(v, 0.8, 4.))
            && self.segments.iter().all(|s| {
                s.swatch_pattern.is_none_or(|p| p.is_valid())
                    && s.swatch_outline
                        .is_none_or(|o| range(o.width_em, 0.01, 1.) && color_valid(&o.color))
                    && s.swatch_ground.is_none_or(|c| color_valid(&c))
                    && s.swatch_width_em.is_none_or(|w| range(w, 0.1, 8.))
                    && s.swatch_height_em.is_none_or(|h| range(h, 0.1, 4.))
            })
    }

    /// Every negative `field_em` is on a space inside a `Math` node.
    fn negative_fields_are_math_spaces(&self) -> bool {
        if !self
            .segments
            .iter()
            .any(|s| s.field_em.is_some_and(|v| v < 0.))
        {
            return true;
        }
        let mut cursor = MathCursor::new();
        self.segments.iter().enumerate().all(|(at, s)| {
            let step = cursor.step(at, s);
            s.field_em.is_none_or(|v| v >= 0.)
                || (s.text == ' ' && s.math_node.is_none() && step.is_ok_and(|p| p.in_math))
        })
    }

    pub fn plain(text: &str, color: Color, font_size: f32, font: impl Into<String>) -> Self {
        Self {
            line_height_em: None,
            segments: rich_segments_from_text(text),
            color,
            font_size,
            font: font.into(),
            align: TextAlign::Left,
        }
    }

    /// A label as the convenience wrappers take it (`Chart::with_title`,
    /// `SeriesConfig::label`, …): the segments of
    /// [`rich_segments_from_label`] in `color`, `font_size` and `font`.
    pub fn from_label(text: &str, color: Color, font_size: f32, font: impl Into<String>) -> Self {
        Self {
            line_height_em: None,
            segments: rich_segments_from_label(text),
            color,
            font_size,
            font: font.into(),
            align: TextAlign::Left,
        }
    }
}

/// Measured pixel extents of a laid-out `RichText`.
///
/// Mirrors the renderer's skia `TextMetrics` shape so geometry formulas can be
/// shared verbatim between drawing (renderer) and bounds policies (model).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextExtents {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
}

impl TextExtents {
    pub fn height(&self) -> f32 {
        self.ascent + self.descent
    }
}

/// Text measurement contract.
///
/// The model crate computes element bounds (selection boxes, hit areas) from
/// text extents but cannot measure glyphs itself — the renderer implements
/// this with its skia text stack and injects it; tests use fixed stubs.
pub trait MeasureText {
    fn measure_rich(&self, rt: &RichText) -> TextExtents;

    /// The tight ink box of every glyph and rule of `rt` laid out with its
    /// first baseline at `origin` (the block's left edge), handed to `each`
    /// in placement coordinates (#357): what a knockout cuts a stroke
    /// under. The default hands the block's measured rectangle; a renderer
    /// hands the boxes of the glyphs it draws.
    fn ink_boxes(
        &self,
        rt: &RichText,
        origin: (f32, f32),
        each: &mut dyn FnMut(crate::layout::RectF),
    ) {
        let e = self.measure_rich(rt);
        each(crate::layout::RectF {
            x: origin.0,
            y: origin.1 - e.ascent,
            width: e.width,
            height: e.ascent + e.descent,
        });
    }

    /// The extents of `text` drawn in plain characters in `family` at
    /// `size` (no bold, italic or script): what a tick label measures. The
    /// default measures it as a plain [`RichText`] through
    /// [`Self::measure_rich`]; a renderer whose plain-text path differs
    /// returns what it draws, so the chrome [`crate::chrome`] places is the
    /// chrome it paints.
    fn measure_plain(&self, text: &str, family: &str, size: f32) -> TextExtents {
        self.measure_rich(&RichText {
            line_height_em: None,
            segments: text.chars().map(RichSegment::plain).collect(),
            color: crate::color::Color::BLACK,
            font_size: size,
            font: family.to_string(),
            align: TextAlign::Left,
        })
    }

    /// The line ascent and descent of the font `family` at `size`: how far
    /// a line of it reaches above and below its baseline whatever its
    /// letters, as the font states it (`width` is 0). A chart title sits on
    /// a baseline placed from this, so titles of one font and size share a
    /// baseline whether or not their letters descend
    /// (`crate::layout::chart_title_placement`).
    ///
    /// The default measures a reference string that reaches an accented
    /// capital's top and a descender's bottom (`"ÅÉgj"`) through
    /// [`Self::measure_plain`], so an implementor without font tables still
    /// gives every title of a font one line; a renderer returns the metrics
    /// of the face it draws with.
    fn font_line(&self, family: &str, size: f32) -> TextExtents {
        let reference = self.measure_plain("ÅÉgj", family, size);
        TextExtents {
            width: 0.0,
            ascent: reference.ascent,
            descent: reference.descent,
        }
    }

    /// The timestamp tick plans already made with this measure, when it is
    /// the per-call cache of one [`crate::layout::auto_layout`] call
    /// ([`crate::chrome::TickPlanCache`], #465). Every other measure has
    /// none (the default), and each plan is made afresh.
    #[doc(hidden)]
    fn tick_plans(&self) -> Option<&crate::chrome::TickPlanCache<'_>> {
        None
    }
}

/// One plain `RichSegment` per char, mapping Unicode super/subscript chars to
/// styled segments. Public because the renderer's `Chart` text builders
/// (`with_title`, …) construct plain titles through this.
pub fn rich_segments_from_text(text: &str) -> Vec<RichSegment> {
    text.chars().map(rich_segment_from_char).collect()
}

/// The segments of a label given to a convenience wrapper as a string, the
/// one conversion every wrapper shares (#272): `Chart::with_title`,
/// `with_x_title`, `with_y_title`, `with_colorbar_title`,
/// `with_legend_entry`, `with_legend_swatch`, `SeriesConfig::label`,
/// `Annotation::text`, `AxisOptions::overlay_y`, `AxisOptions::overlay_x`,
/// `RadialChart::with_title`
/// and the WASM text setters.
///
/// As in matplotlib, `$…$`, `\(…\)` and `$$…$$` spans are TeX
/// ([`RichText::from_tex`]) and `\$` is a dollar sign. Text outside math
/// maps Unicode super- and subscripts as [`rich_segments_from_text`] does,
/// so a string without math gives the same segments. A string whose TeX
/// does not parse is shown as it is written, with each `\$` as `$`: a label
/// never fails. The SSOT types take no part in this; a host that builds a
/// [`RichText`] directly chooses [`RichText::plain`] or
/// [`RichText::from_tex`] itself.
pub fn rich_segments_from_label(text: &str) -> Vec<RichSegment> {
    tex::rich_segments_from_tex(text).unwrap_or_else(|_| {
        text.char_indices()
            .filter(|&(at, c)| !(c == '\\' && text[at + 1..].starts_with('$')))
            .map(|(_, c)| rich_segment_from_char(c))
            .collect()
    })
}

fn rich_segment_from_char(c: char) -> RichSegment {
    let (text, superscript, subscript) = match unicode_script_char(c) {
        Some((base, UnicodeScript::Superscript)) => (base, true, false),
        Some((base, UnicodeScript::Subscript)) => (base, false, true),
        None => (c, false, false),
    };
    RichSegment {
        superscript,
        subscript,
        ..RichSegment::plain(text)
    }
}

/// The script position a Unicode superscript or subscript character stands
/// for ([`unicode_script_char`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnicodeScript {
    Superscript,
    Subscript,
}

/// The base character and script position of a Unicode superscript or
/// subscript character (`'⁻'` is `'-'` raised, `'₂'` is `'2'` dropped);
/// `None` for every other character.
///
/// The one table of these characters: [`rich_segments_from_text`] and
/// [`rich_segments_from_label`] split a string with it, and the renderer
/// maps a segment's `text` with it at draw time, so a literal `"e⁻"`
/// segment draws as `e` plus a superscript `-` whatever faces are
/// installed. The stored segment keeps its character.
pub fn unicode_script_char(c: char) -> Option<(char, UnicodeScript)> {
    use UnicodeScript::{Subscript as Sub, Superscript as Sup};
    Some(match c {
        '⁰' => ('0', Sup),
        '¹' => ('1', Sup),
        '²' => ('2', Sup),
        '³' => ('3', Sup),
        '⁴' => ('4', Sup),
        '⁵' => ('5', Sup),
        '⁶' => ('6', Sup),
        '⁷' => ('7', Sup),
        '⁸' => ('8', Sup),
        '⁹' => ('9', Sup),
        '⁺' => ('+', Sup),
        '⁻' => ('-', Sup),
        '⁽' => ('(', Sup),
        '⁾' => (')', Sup),
        'ⁿ' => ('n', Sup),
        'ᵗ' => ('t', Sup),
        '₀' => ('0', Sub),
        '₁' => ('1', Sub),
        '₂' => ('2', Sub),
        '₃' => ('3', Sub),
        '₄' => ('4', Sub),
        '₅' => ('5', Sub),
        '₆' => ('6', Sub),
        '₇' => ('7', Sub),
        '₈' => ('8', Sub),
        '₉' => ('9', Sub),
        '₊' => ('+', Sub),
        '₋' => ('-', Sub),
        '₍' => ('(', Sub),
        '₎' => (')', Sub),
        _ => return None,
    })
}

/// Map Latin a-z/A-Z to the matching Greek letter following the Adobe Symbol
/// encoding. Other input (digits, whitespace, already-Greek, etc.) passes through unchanged.
pub fn greek_char(c: char) -> char {
    match c {
        'a' => 'α',
        'b' => 'β',
        'c' => 'χ',
        'd' => 'δ',
        'e' => 'ε',
        'f' => 'φ',
        'g' => 'γ',
        'h' => 'η',
        'i' => 'ι',
        'j' => 'ϕ',
        'k' => 'κ',
        'l' => 'λ',
        'm' => 'μ',
        'n' => 'ν',
        'o' => 'ο',
        'p' => 'π',
        'q' => 'θ',
        'r' => 'ρ',
        's' => 'σ',
        't' => 'τ',
        'u' => 'υ',
        'v' => 'ϖ',
        'w' => 'ω',
        'x' => 'ξ',
        'y' => 'ψ',
        'z' => 'ζ',
        'A' => 'Α',
        'B' => 'Β',
        'C' => 'Χ',
        'D' => 'Δ',
        'E' => 'Ε',
        'F' => 'Φ',
        'G' => 'Γ',
        'H' => 'Η',
        'I' => 'Ι',
        'J' => 'ϑ',
        'K' => 'Κ',
        'L' => 'Λ',
        'M' => 'Μ',
        'N' => 'Ν',
        'O' => 'Ο',
        'P' => 'Π',
        'Q' => 'Θ',
        'R' => 'Ρ',
        'S' => 'Σ',
        'T' => 'Τ',
        'U' => 'Υ',
        'V' => 'ς',
        'W' => 'Ω',
        'X' => 'Ξ',
        'Y' => 'Ψ',
        'Z' => 'Ζ',
        other => other,
    }
}

#[cfg(test)]
mod tests {

    /// #825: a line height and a swatch outline round-trip, are omitted
    /// when unset (older documents re-serialize unchanged), and are held to
    /// their ranges.
    #[cfg(feature = "serde")]
    #[test]
    fn line_height_and_swatch_outline_round_trip_and_hold_their_ranges() {
        let plain = RichText::plain("a\nb", Color::BLACK, 14.0, "");
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("line_height_em") && !json.contains("swatch_outline"));
        let mut styled = plain.clone();
        styled.line_height_em = Some(1.6);
        styled.segments[0] = styled.segments[0]
            .clone()
            .with_swatch_outline(Some(SwatchOutline {
                color: Color::BLACK,
                width_em: 0.1,
            }));
        let json = serde_json::to_string(&styled).unwrap();
        let back: RichText = serde_json::from_str(&json).unwrap();
        assert_eq!(back, styled);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert!(styled.within_limits() && styled.spacing_and_swatches_valid());
        for bad in [0.5, 5.0, f32::NAN] {
            let mut t = styled.clone();
            t.line_height_em = Some(bad);
            assert!(!t.spacing_and_swatches_valid() && !t.within_limits());
        }
        let mut wide = styled.clone();
        wide.segments[0].swatch_outline = Some(SwatchOutline {
            color: Color::BLACK,
            width_em: 2.0,
        });
        assert!(!wide.spacing_and_swatches_valid());
    }
    use super::*;

    #[test]
    fn lowercase_full_table() {
        let pairs: &[(char, char)] = &[
            ('a', 'α'),
            ('b', 'β'),
            ('c', 'χ'),
            ('d', 'δ'),
            ('e', 'ε'),
            ('f', 'φ'),
            ('g', 'γ'),
            ('h', 'η'),
            ('i', 'ι'),
            ('j', 'ϕ'),
            ('k', 'κ'),
            ('l', 'λ'),
            ('m', 'μ'),
            ('n', 'ν'),
            ('o', 'ο'),
            ('p', 'π'),
            ('q', 'θ'),
            ('r', 'ρ'),
            ('s', 'σ'),
            ('t', 'τ'),
            ('u', 'υ'),
            ('v', 'ϖ'),
            ('w', 'ω'),
            ('x', 'ξ'),
            ('y', 'ψ'),
            ('z', 'ζ'),
        ];
        for &(l, g) in pairs {
            assert_eq!(greek_char(l), g, "lower '{}' -> '{}'", l, g);
        }
    }

    #[test]
    fn uppercase_full_table() {
        let pairs: &[(char, char)] = &[
            ('A', 'Α'),
            ('B', 'Β'),
            ('C', 'Χ'),
            ('D', 'Δ'),
            ('E', 'Ε'),
            ('F', 'Φ'),
            ('G', 'Γ'),
            ('H', 'Η'),
            ('I', 'Ι'),
            ('J', 'ϑ'),
            ('K', 'Κ'),
            ('L', 'Λ'),
            ('M', 'Μ'),
            ('N', 'Ν'),
            ('O', 'Ο'),
            ('P', 'Π'),
            ('Q', 'Θ'),
            ('R', 'Ρ'),
            ('S', 'Σ'),
            ('T', 'Τ'),
            ('U', 'Υ'),
            ('V', 'ς'),
            ('W', 'Ω'),
            ('X', 'Ξ'),
            ('Y', 'Ψ'),
            ('Z', 'Ζ'),
        ];
        for &(l, g) in pairs {
            assert_eq!(greek_char(l), g, "upper '{}' -> '{}'", l, g);
        }
    }

    #[test]
    fn non_latin_passthrough() {
        for c in ['0', '9', ' ', '+', '=', '.', '-', '_', 'α', 'Ω', '漢'] {
            assert_eq!(greek_char(c), c);
        }
    }

    // The one table of Unicode scripts (#353): every superscript and
    // subscript character maps to its base character, the string
    // conversions split with it, and nothing else maps.
    #[test]
    fn unicode_script_table_covers_every_superscript_and_subscript() {
        let sup = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁽⁾ⁿᵗ";
        let sub = "₀₁₂₃₄₅₆₇₈₉₊₋₍₎";
        let base = "0123456789+-()";
        let sup_base = base.chars().chain(['n', 't']);
        for (c, b) in sup.chars().zip(sup_base) {
            assert_eq!(
                unicode_script_char(c),
                Some((b, UnicodeScript::Superscript))
            );
            let seg = &rich_segments_from_text(&c.to_string())[0];
            assert_eq!((seg.text, seg.superscript, seg.subscript), (b, true, false));
        }
        for (c, b) in sub.chars().zip(base.chars()) {
            assert_eq!(unicode_script_char(c), Some((b, UnicodeScript::Subscript)));
            let seg = &rich_segments_from_text(&c.to_string())[0];
            assert_eq!((seg.text, seg.superscript, seg.subscript), (b, false, true));
        }
        assert_eq!(sup.chars().count() + sub.chars().count(), 30);
        for c in ['-', '+', '2', 'n', 'e', 'μ', '\u{2212}', '\u{1D62}', ' '] {
            assert_eq!(unicode_script_char(c), None, "{c}");
        }
    }

    // A segment holding a literal script character is data: it keeps the
    // character through a save and a read (the renderer maps it only when
    // it draws).
    #[cfg(feature = "serde")]
    #[test]
    fn a_literal_script_character_round_trips_unchanged() {
        let seg = RichSegment::plain('⁻');
        let json = serde_json::to_string(&seg).unwrap();
        assert!(json.contains("\"text\":\"⁻\""), "{json}");
        let back: RichSegment = serde_json::from_str(&json).unwrap();
        assert_eq!(back, seg);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    // Per-segment overrides are additive schema: documents serialized before
    // they existed must still parse (→ None), and None must not serialize.
    #[cfg(feature = "serde")]
    #[test]
    fn segment_overrides_stay_backward_compatible_and_compact() {
        let old = r#"{"text":"a","bold":false,"italic":false,"underline":false,"superscript":false,"subscript":false,"greek":false}"#;
        let seg: RichSegment = serde_json::from_str(old).expect("pre-override document parses");
        assert_eq!(seg, RichSegment::plain('a'));

        let json = serde_json::to_string(&seg).unwrap();
        assert!(
            !json.contains("color"),
            "None color must be skipped: {json}"
        );
        assert!(
            !json.contains("font_size"),
            "None font_size must be skipped: {json}"
        );
    }

    #[test]
    fn char_set_draws_greek_only_for_greek() {
        assert_eq!(CharSet::default(), CharSet::Text);
        assert_eq!(CharSet::Text.glyph_char('a'), 'a');
        assert_eq!(CharSet::Greek.glyph_char('a'), 'α');
        assert_eq!(CharSet::Greek.glyph_char('1'), '1');
        for c in ['a', '∑', '≤', '∂', '∇'] {
            assert_eq!(CharSet::Math.glyph_char(c), c, "math draws {c} as given");
        }
        assert_eq!(RichSegment::plain('a').char_set, CharSet::Text);
    }

    // `CharSet` keeps the `greek` flag documents have always carried and adds
    // `math` only for `Math`: `Text` and `Greek` serialize exactly as the
    // former `greek: false` / `greek: true`, and a segment naming both sets
    // is an explicit error.
    #[cfg(feature = "serde")]
    #[test]
    fn char_set_serializes_as_the_greek_flag_plus_math_only_for_math() {
        const HEAD: &str = r#"{"text":"a","bold":false,"italic":false,"underline":false,"superscript":false,"subscript":false,"#;
        let cases = [
            (CharSet::Text, r#""greek":false}"#),
            (CharSet::Greek, r#""greek":true}"#),
            (CharSet::Math, r#""greek":false,"math":true}"#),
        ];
        for (char_set, tail) in cases {
            let seg = RichSegment {
                char_set,
                ..RichSegment::plain('a')
            };
            let json = serde_json::to_string(&seg).unwrap();
            assert_eq!(json, format!("{HEAD}{tail}"), "{char_set:?}");
            let back: RichSegment = serde_json::from_str(&json).unwrap();
            assert_eq!(back, seg, "{char_set:?} round-trips");
        }

        // `math` sits right after `greek`, before the optional overrides.
        let seg = RichSegment {
            char_set: CharSet::Math,
            color: Some(Color::BLACK),
            ..RichSegment::plain('∑')
        };
        let json = serde_json::to_string(&seg).unwrap();
        assert!(
            json.contains(r#""greek":false,"math":true,"color":"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<RichSegment>(&json).unwrap(), seg);

        // An explicit `"math": false` reads as `Text` and is not written back.
        let explicit = format!(r#"{HEAD}"greek":false,"math":false}}"#);
        let seg: RichSegment = serde_json::from_str(&explicit).unwrap();
        assert_eq!(seg.char_set, CharSet::Text);
        assert_eq!(
            serde_json::to_string(&seg).unwrap(),
            format!("{HEAD}\"greek\":false}}")
        );

        let both = format!(r#"{HEAD}"greek":true,"math":true}}"#);
        let err = serde_json::from_str::<RichSegment>(&both)
            .expect_err("greek and math at once is rejected")
            .to_string();
        assert!(err.contains("both"), "{err}");

        // `greek` stays required, as it always was.
        let missing = r#"{"text":"a","bold":false,"italic":false,"underline":false,"superscript":false,"subscript":false}"#;
        assert!(serde_json::from_str::<RichSegment>(missing).is_err());
    }

    // A document holding every optional segment field re-serializes byte for
    // byte through the wire structs.
    #[cfg(feature = "serde")]
    #[test]
    fn segment_with_every_field_round_trips_byte_for_byte() {
        let seg = RichSegment {
            bold: true,
            italic: true,
            underline: true,
            superscript: true,
            subscript: true,
            char_set: CharSet::Greek,
            color: Some(Color::new(0.25, 0.5, 0.75, 1.0)),
            font_size: Some(13.5),
            field_em: Some(2.0),
            rule: true,
            rule_dash: Some(vec![0.5, 0.25]),
            rule_thickness_em: Some(0.25),
            rule_band: Some(Color::BLACK),
            swatch_pattern: Some(
                crate::FillPattern::new(crate::FillPatternKind::Dots)
                    .with_color(Some(Color::new(0.0, 0.5, 0.0, 1.0))),
            ),
            ..RichSegment::plain('q')
        };
        let json = serde_json::to_string(&seg).unwrap();
        let back: RichSegment = serde_json::from_str(&json).unwrap();
        assert_eq!(back, seg);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    // `rule_thickness_em` is additive: a segment written before it parses
    // as `None` and re-serializes without the key; a stored thickness
    // round-trips and is held to 0.01..4 em.
    #[cfg(feature = "serde")]
    #[test]
    fn rule_thickness_is_additive_and_bounded() {
        let old = serde_json::to_string(&RichSegment::rule(2.0, None)).unwrap();
        assert!(!old.contains("rule_thickness_em"));
        let parsed: RichSegment = serde_json::from_str(&old).unwrap();
        assert_eq!(parsed.rule_thickness_em, None);
        assert_eq!(serde_json::to_string(&parsed).unwrap(), old);

        let thick = RichSegment::rule(2.0, None).with_rule_thickness(Some(0.25));
        let json = serde_json::to_string(&thick).unwrap();
        assert!(json.contains("\"rule_thickness_em\":0.25"));
        assert_eq!(serde_json::from_str::<RichSegment>(&json).unwrap(), thick);

        let text = |thickness| RichText {
            segments: vec![RichSegment::rule(2.0, None).with_rule_thickness(Some(thickness))],
            ..RichText::plain("", Color::BLACK, 14.0, "")
        };
        assert!(text(0.25).within_limits());
        assert!(!text(4.5).within_limits());
        assert!(!text(0.0).within_limits());
        assert!(!text(f32::NAN).within_limits());

        // A swatch pattern (#790) is held to the pattern's own rules.
        let swatch = |spacing| RichText {
            segments: vec![RichSegment::plain('■').with_swatch_pattern(Some(
                crate::FillPattern::new(crate::FillPatternKind::Cross).with_spacing(spacing),
            ))],
            ..RichText::plain("", Color::BLACK, 14.0, "")
        };
        assert!(swatch(8.0).within_limits());
        assert!(!swatch(1.0).within_limits());
    }

    // `align` is additive schema too: a document written before it existed
    // parses as `Left`, `Left` does not serialize (so existing JSON stays
    // byte-identical), and the other alignments round-trip by name.
    #[cfg(feature = "serde")]
    #[test]
    fn align_defaults_to_left_and_round_trips() {
        let old = r#"{"segments":[],"color":{"r":0.0,"g":0.0,"b":0.0,"a":1.0},"font_size":12.0,"font":""}"#;
        let rt: RichText = serde_json::from_str(old).expect("pre-align document parses");
        assert_eq!(rt.align, TextAlign::Left);
        assert_eq!(rt, RichText::plain("", Color::BLACK, 12.0, ""));
        assert_eq!(
            serde_json::to_string(&rt).unwrap(),
            old,
            "a left-aligned document must serialize exactly as before"
        );

        for align in [TextAlign::Center, TextAlign::Right] {
            let rt = RichText {
                align,
                ..RichText::plain("a\nbc", Color::BLACK, 12.0, "")
            };
            let json = serde_json::to_string(&rt).unwrap();
            assert!(json.contains(&format!(r#""align":"{align:?}""#)), "{json}");
            let back: RichText = serde_json::from_str(&json).unwrap();
            assert_eq!(back, rt);
        }
    }

    #[test]
    fn align_spends_none_half_or_all_of_the_slack() {
        assert_eq!(crate::defaults::text_align(), TextAlign::Left);
        assert_eq!(TextAlign::Left.line_offset(100.0, 40.0), 0.0);
        assert_eq!(TextAlign::Center.line_offset(100.0, 40.0), 30.0);
        assert_eq!(TextAlign::Right.line_offset(100.0, 40.0), 60.0);
        // The widest line has no slack and never moves.
        for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            assert_eq!(align.line_offset(100.0, 100.0), 0.0);
        }
        // Left never depends on the widths, even unusable ones.
        assert_eq!(TextAlign::Left.line_offset(f32::NAN, 1.0), 0.0);
    }

    /// The math nodes of `segments`, in order.
    fn math_kinds(segments: &[RichSegment]) -> impl Iterator<Item = MathKind> + '_ {
        segments.iter().filter_map(|s| s.math_node.map(|n| n.kind))
    }

    #[test]
    fn a_label_without_math_is_plain_text() {
        for text in ["", "Time (s)", "m² and H₂O", "C:\\path", "100 %", "a\nb"] {
            assert_eq!(
                rich_segments_from_label(text),
                rich_segments_from_text(text)
            );
        }
        let rt = RichText::from_label("Volt", Color::BLACK, 12.0, "serif");
        assert_eq!(rt, RichText::plain("Volt", Color::BLACK, 12.0, "serif"));
    }

    #[test]
    fn a_label_reads_dollar_spans_as_tex() {
        let tex = tex::rich_segments_from_tex("$x^2$").unwrap();
        assert_eq!(rich_segments_from_label("$x^2$"), tex);
        assert!(matches!(
            math_kinds(&tex).next(),
            Some(MathKind::Math(MathStyle::Text))
        ));
        // Text around a span stays plain text.
        let mixed = rich_segments_from_label("Time $t$ (s)");
        assert_eq!(mixed, tex::rich_segments_from_tex("Time $t$ (s)").unwrap());
        assert_eq!(&mixed[..5], &rich_segments_from_text("Time ")[..]);
        assert!(mixed.ends_with(&rich_segments_from_text(" (s)")));
        assert_eq!(math_kinds(&mixed).count(), 1);
        // `\(…\)` is a text-style span and `$$…$$` a display-style one.
        assert!(matches!(
            math_kinds(&rich_segments_from_label(r"\(\alpha\)")).next(),
            Some(MathKind::Math(MathStyle::Text))
        ));
        assert!(matches!(
            math_kinds(&rich_segments_from_label(r"$$\sum_i x_i$$")).next(),
            Some(MathKind::Math(MathStyle::Display))
        ));
    }

    #[test]
    fn an_escaped_dollar_is_a_dollar_sign() {
        assert_eq!(
            rich_segments_from_label(r"\$5"),
            rich_segments_from_text("$5")
        );
        assert_eq!(
            rich_segments_from_label(r"cost (\$) of $n$"),
            tex::rich_segments_from_tex(r"cost (\$) of $n$").unwrap()
        );
    }

    #[test]
    fn a_label_whose_tex_does_not_parse_is_shown_as_written() {
        assert_eq!(
            rich_segments_from_label(r"$\frac{$"),
            rich_segments_from_text(r"$\frac{$")
        );
        assert_eq!(
            rich_segments_from_label("$5"),
            rich_segments_from_text("$5")
        );
        // Its escapes still resolve.
        assert_eq!(
            rich_segments_from_label(r"\$5 or $\foo$"),
            rich_segments_from_text(r"$5 or $\foo$")
        );
        let rt = RichText::from_label(r"$\frac{$", Color::BLACK, 12.0, "");
        assert!(rt.within_limits());
        assert_eq!(math_kinds(&rt.segments).count(), 0);
    }
}
