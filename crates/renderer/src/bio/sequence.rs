//! Sequence charts (#672, #673): an SBS96 mutational spectrum and a
//! sequence logo.

use super::{BioChart, facts, titled};
use crate::config::{Category, CategoryGroup, CategoryGroups, TickVisibility};
use crate::data_config::{BarGroups, CategoryBarOverride, CategoryBarStyle, CategoryBarTarget};
use crate::text::{RichSegment, RichText};
use crate::{
    Anchor, Annotation, AnnotationKind, CategoryBarSeries, Color, ColumnId, DataRenderType,
    Material, Renderer, Result, SeriesConfig, ShapeStyle,
};

/// The six substitution classes (pyrimidine reference) and their
/// conventional colours.
const SBS_CLASSES: [(&str, [u8; 3]); 6] = [
    ("C>A", [3, 189, 239]),
    ("C>G", [1, 1, 1]),
    ("C>T", [228, 41, 38]),
    ("T>A", [203, 202, 202]),
    ("T>C", [162, 207, 99]),
    ("T>G", [236, 199, 196]),
];
const BASES: [char; 4] = ['A', 'C', 'G', 'T'];

fn flat_bars(color: Color) -> CategoryBarSeries {
    CategoryBarSeries::new(color).with_style(
        CategoryBarStyle::new()
            .with_material(Material::Flat)
            .with_corner_radius(0.0)
            .with_outline(false),
    )
}

/// A single base substitution spectrum (SBS96): the host's value for each
/// of the 96 trinucleotide contexts as one bar series, each bar in its
/// substitution class's colour, the contexts' bases stacked under the bars,
/// the class names under them and a band of the class colours over the
/// plot.
///
/// Context `i` is class `i / 16`, 5' base `(i / 4) % 4` and 3' base `i % 4`
/// (bases in A, C, G, T order), the order of the common SBS96 tables; the
/// host's `position` column holds `0..96` and `value` one value each.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Sbs96 {
    pub position: ColumnId,
    pub value: ColumnId,
}

impl Sbs96 {
    pub fn new(position: impl Into<ColumnId>, value: impl Into<ColumnId>) -> Self {
        Self {
            position: position.into(),
            value: value.into(),
        }
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        facts(r, &self.position)?;
        let top = facts(r, &self.value)?
            .range
            .map_or(1.0, |(_, hi)| hi)
            .max(f64::MIN_POSITIVE);
        let color = |k: usize| {
            let [r, g, b] = SBS_CLASSES[k].1;
            Color::from_rgb8(r, g, b)
        };
        // One bar series in the first class's colour; the other classes'
        // bars take theirs through per-bar overrides (configuration).
        let overrides = (16..96)
            .map(|i| {
                CategoryBarOverride::new(CategoryBarTarget::new(format!("c{i}"), "spectrum"))
                    .with_color(Some(color(i / 16)))
            })
            .collect();
        let series = vec![SeriesConfig::new(
            "spectrum",
            self.position.as_str(),
            self.value.as_str(),
            DataRenderType::CategoryBars(flat_bars(color(0)).with_overrides(Some(overrides))),
        )];
        let contexts: std::sync::Arc<[Category]> = (0..96)
            .map(|i| {
                let (k, a, b) = (i / 16, (i / 4) % 4, i % 4);
                let reference = if k < 3 { 'C' } else { 'T' };
                let mut category = Category::new(
                    format!("c{i}"),
                    format!("{}{reference}{}", BASES[a], BASES[b]),
                );
                let mut stacked = RichText::plain("", Color::BLACK, 10.0, "");
                for (n, base) in [BASES[a], reference, BASES[b]].into_iter().enumerate() {
                    if n > 0 {
                        stacked.segments.push(RichSegment::plain('\n'));
                    }
                    stacked.segments.push(RichSegment::plain(base));
                }
                category.rich_label = Some(stacked);
                category
            })
            .collect::<Vec<_>>()
            .into();
        let groups = CategoryGroups::new(
            (0..SBS_CLASSES.len())
                .map(|k| {
                    CategoryGroup::new(
                        RichText::plain(SBS_CLASSES[k].0, Color::BLACK, 15.0, ""),
                        format!("c{}", 16 * k),
                        format!("c{}", 16 * k + 15),
                    )
                })
                .collect(),
        );
        let y_max = top * 1.15;
        let mut chart = titled(
            width,
            height,
            "Single base substitution spectrum (SBS96)",
            "",
            "Share of substitutions (%)",
        );
        {
            let config = chart.config_mut();
            config.bottom_x.categories = Some(contexts);
            config.bottom_x.category_groups = Some(groups);
            config.bottom_x.tick = TickVisibility::None;
            config.bottom_x.label_style.font_size = 9.0;
            config.legend.visible = false;
            config.grid.show_major_x = false;
            config.grid.show_minor_x = false;
            config.grid.show_minor_y = false;
            config.left_y.minor_count = 0;
            config.set_bar_groups(Some(BarGroups::new().with_group_width(0.7)));
            // The class band along the top of the plot.
            config.annotations.items = (0..SBS_CLASSES.len())
                .map(|k| {
                    Annotation::new(AnnotationKind::Rect {
                        from: Anchor::Data {
                            x: 16.0 * k as f64 - 0.45,
                            y: y_max * 0.96,
                        },
                        to: Anchor::Data {
                            x: 16.0 * k as f64 + 15.45,
                            y: y_max,
                        },
                        style: ShapeStyle::new()
                            .with_fill(Some(color(k)))
                            .with_border(crate::AnnotationLineStyle::new().with_color(color(k))),
                    })
                })
                .collect();
        }
        chart.set_y_range(0.0, y_max);
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

/// One letter of a [`SequenceLogo`]: its height at each position, the
/// host's (a frequency times the position's information content).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LogoLetter {
    pub letter: char,
    pub color: Color,
    pub height: ColumnId,
}

impl LogoLetter {
    pub fn new(letter: char, color: Color, height: impl Into<ColumnId>) -> Self {
        Self {
            letter,
            color,
            height: height.into(),
        }
    }

    /// The four bases in their conventional colours, heights in the columns
    /// `{prefix}A`, `{prefix}C`, `{prefix}G` and `{prefix}T`.
    pub fn nucleotides(prefix: &str) -> Vec<Self> {
        [
            ('A', [16, 150, 72]),
            ('C', [37, 92, 153]),
            ('G', [247, 179, 43]),
            ('T', [214, 40, 57]),
        ]
        .into_iter()
        .map(|(letter, [r, g, b])| {
            Self::new(
                letter,
                Color::from_rgb8(r, g, b),
                format!("{prefix}{letter}"),
            )
        })
        .collect()
    }
}

/// A sequence logo: at each position the letters stacked by height, the
/// tallest on top, each letter drawn from the bundled face's outline. The
/// host's `position` column holds `0..n`; the axis numbers them from 1.
#[cfg(feature = "sequence")]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SequenceLogo {
    pub position: ColumnId,
    pub letters: Vec<LogoLetter>,
    /// The y axis' top, in bits (2 for nucleotides).
    #[cfg_attr(feature = "serde", serde(default))]
    pub max_bits: Option<f64>,
}

#[cfg(feature = "sequence")]
impl SequenceLogo {
    pub fn new(position: impl Into<ColumnId>, letters: Vec<LogoLetter>) -> Self {
        Self {
            position: position.into(),
            letters,
            max_bits: None,
        }
    }

    pub fn with_max_bits(mut self, bits: Option<f64>) -> Self {
        self.max_bits = bits;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let positions = facts(r, &self.position)?.len;
        super::check(r, self.letters.iter().map(|l| l.height.as_str()))?;
        let series: Vec<SeriesConfig> = self
            .letters
            .iter()
            .enumerate()
            .map(|(k, l)| {
                SeriesConfig::new(
                    format!("letter.{k}"),
                    self.position.as_str(),
                    l.height.as_str(),
                    DataRenderType::CategoryBars(flat_bars(l.color).with_letter(Some(l.letter))),
                )
            })
            .collect();
        let mut chart = titled(
            width,
            height,
            "Sequence logo",
            "Position",
            "Information (bits)",
        );
        let max = self
            .max_bits
            .unwrap_or(if self.letters.len() > 4 { 4.32 } else { 2.0 });
        {
            let config = chart.config_mut();
            config.bottom_x.categories = Some(
                (0..positions)
                    .map(|p| Category::new(format!("p{p}"), (p + 1).to_string()))
                    .collect::<Vec<_>>()
                    .into(),
            );
            config.bottom_x.tick = TickVisibility::None;
            config.left_y.minor_count = 0;
            config.grid.show_major_x = false;
            config.grid.show_major_y = false;
            config.grid.show_minor_x = false;
            config.grid.show_minor_y = false;
            config.legend.visible = false;
            config.set_bar_groups(Some(
                BarGroups::new()
                    .with_mode(crate::data_config::CategoryBarMode::Stacked)
                    .with_group_width(0.95)
                    .with_stack_order(crate::data_config::StackOrder::Ascending),
            ));
        }
        chart.set_y_range(0.0, max);
        super::finish(&mut chart);
        Ok((chart, series))
    }
}
