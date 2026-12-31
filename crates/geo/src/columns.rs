//! An archive attribute lent to the renderer as a column (#1041): a map
//! layer style colours or sizes features by one value per layer-wide
//! feature id, and the archive's layer table already holds one value per
//! feature for each attribute. [`AttributeColumn`] writes those values
//! straight into the upload's staging through `ColumnSource`, with no
//! intermediate list: the column's only copy is the renderer's pool
//! (rule 2).

use renderer::{ColumnLanes, ColumnPairWriter, ColumnSource};

/// One attribute of one layer of an archive, by feature id, as a
/// `ColumnSource` for the renderer's `add_column`: value `i` is feature
/// `i`'s. A number attribute writes its values exactly (a `(hi, lo)` pair,
/// 8 bytes per feature in the pool); a category attribute writes each
/// feature's category index (0, 1, …, in the archive's category order,
/// 4 bytes per feature), the index a `PolygonColor::Category` table reads.
/// A feature without a value writes NaN: a style colours it with the
/// colour bar's `nan_color` (by value) or its own colour (by category), and
/// a size map draws no point for it.
///
/// Borrowed from its archive ([`crate::PmTilesSource::attribute_column`],
/// [`crate::PmTilesRanges::attribute_column`]) for the upload only; nothing
/// is kept.
#[derive(Clone, Copy, Debug)]
pub struct AttributeColumn<'a> {
    values: &'a [serde_json::Value],
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Number,
    /// Category indices below 2^24, exact in one f32 lane.
    Category,
    /// Category indices that need a pair to stay exact.
    WideCategory,
}

/// Categories up to this count index exactly in one f32 lane.
const SINGLE_LANE_INDICES: u64 = 1 << 24;

impl<'a> AttributeColumn<'a> {
    /// The column of attribute `attribute` (an entry of the layer table's
    /// `attributes` list), or `None` when it is not a number or category
    /// attribute with a list of values.
    pub(crate) fn of(attribute: &'a serde_json::Value) -> Option<Self> {
        let values = attribute["values"].as_array()?.as_slice();
        let kind = match attribute["type"].as_str()? {
            "number" => Kind::Number,
            "category" => {
                let categories = attribute["categories"].as_array()?.len() as u64;
                if categories <= SINGLE_LANE_INDICES {
                    Kind::Category
                } else {
                    Kind::WideCategory
                }
            }
            _ => return None,
        };
        Some(Self { values, kind })
    }

    /// Whether the column holds category indices rather than numbers.
    pub fn is_category(&self) -> bool {
        self.kind != Kind::Number
    }
}

impl ColumnSource for AttributeColumn<'_> {
    fn len(&self) -> usize {
        self.values.len()
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        for (index, value) in self.values.iter().enumerate() {
            match self.kind {
                Kind::Number => dst.write_value(index, value.as_f64().unwrap_or(f64::NAN)),
                Kind::Category => {
                    let index_value = value.as_u64().map_or(f32::NAN, |k| k as f32);
                    dst.write_pair(index, index_value, 0.0);
                }
                Kind::WideCategory => {
                    dst.write_value(index, value.as_u64().map_or(f64::NAN, |k| k as f64))
                }
            }
        }
    }

    fn lanes(&self) -> ColumnLanes {
        match self.kind {
            Kind::Category => ColumnLanes::Single,
            _ => ColumnLanes::Pair,
        }
    }
}
