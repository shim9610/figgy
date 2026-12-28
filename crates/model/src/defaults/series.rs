//! Series styles: lines, markers, bars, box plots, fields, vectors, ranges.

// Some sources are read only by `Default` (`crate::helpers`).
#![cfg_attr(not(feature = "helpers"), allow(dead_code))]

use crate::data_config::*;
use crate::line::*;
use crate::*;

/// The documented default of [`BarGroups`]: the value a document that
/// omits it takes.
pub(crate) fn bar_groups() -> BarGroups {
    BarGroups {
        mode: CategoryBarMode::Grouped,
        direction: CategoryBarDirection::Vertical,
        group_width: 0.7,
        bar_gap: 3.0,
        across_layers: false,
        stack_order: crate::data_config::StackOrder::Series,
        baseline: None,
        bar_gap_fraction: None,
    }
}

/// The documented default of [`BoxOutlierShape`]: the value a document that
/// omits it takes.
pub(crate) const fn box_outlier_shape() -> BoxOutlierShape {
    BoxOutlierShape::Circle
}

/// The documented default of [`BoxPlotLabels`]: the value a document that
/// omits it takes.
pub(crate) const fn box_plot_labels() -> BoxPlotLabels {
    BoxPlotLabels::None
}

/// The documented default of [`BoxPlotSeriesLabels`]: the value a document that
/// omits it takes.
pub(crate) fn box_plot_series_labels() -> BoxPlotSeriesLabels {
    BoxPlotSeriesLabels {
        placement: BoxPlotLabels::None,
        decimals: 1,
        value_suffix: String::new(),
        text: Vec::new(),
        offsets: Vec::new(),
    }
}

/// The documented default of [`BoxPlotStyle`]: the value a document that
/// omits it takes.
pub(crate) fn box_plot_style() -> BoxPlotStyle {
    let ink = Color::from_rgb8(32, 46, 60);
    BoxPlotStyle {
        material: Material::Matte,
        corner_radius: 0.0,
        outline: true,
        outline_width: 1.2,
        outline_color: ink,
        median_width: 1.2,
        median_color: ink,
        median_line_style: LineStylePreset::Solid,
        whisker_width: 1.2,
        whisker_color: ink,
        caps: true,
        cap_ratio: 0.5,
        notched: false,
        notch_depth: 0.22,
        show_mean: false,
        mean_size: 7.0,
        mean_color: Color::from_rgb8(180, 45, 45),
        show_outliers: true,
        outlier_size: 7.0,
        outlier_color: ink,
        outlier_shape: BoxOutlierShape::Circle,
        outlier_filled: false,
        texture_strength: 0.2,
        texture_scale: 1.0,
        gloss: 0.45,
        emphasis_brightness: 0.08,
        pattern: None,
    }
}

/// The documented default of [`BoxPointsStyle`]: the value a document that
/// omits it takes.
pub(crate) fn box_points_style() -> BoxPointsStyle {
    BoxPointsStyle {
        color: Color::from_rgb8(32, 46, 60),
        size: 4.0,
        shape: BoxOutlierShape::Circle,
        filled: true,
        jitter: 0.5,
        offset: 0.0,
    }
}

/// The documented default of [`CategoryBarDirection`]: the value a document that
/// omits it takes.
pub(crate) const fn category_bar_direction() -> CategoryBarDirection {
    CategoryBarDirection::Vertical
}

/// The documented default of [`CategoryBarLabelFormat`]: the value a document that
/// omits it takes.
pub(crate) const fn category_bar_label_format() -> CategoryBarLabelFormat {
    CategoryBarLabelFormat::Value
}

/// The documented default of [`CategoryBarLabels`]: the value a document that
/// omits it takes.
pub(crate) const fn category_bar_labels() -> CategoryBarLabels {
    CategoryBarLabels::Auto
}

/// The documented default of [`CategoryBarMode`]: the value a document that
/// omits it takes.
pub(crate) const fn category_bar_mode() -> CategoryBarMode {
    CategoryBarMode::Grouped
}

/// The documented default of [`CategoryBarSeriesLabels`]: the value a document that
/// omits it takes.
pub(crate) fn category_bar_series_labels() -> CategoryBarSeriesLabels {
    CategoryBarSeriesLabels {
        placement: CategoryBarLabels::Auto,
        decimals: 1,
        value_suffix: String::new(),
        text: Vec::new(),
        offsets: Vec::new(),
        contrast_ink: None,
    }
}

/// The documented default of a flow node series' labels (#678): no names,
/// drawn beside their node once there are.
pub(crate) fn flow_node_labels() -> CategoryBarSeriesLabels {
    CategoryBarSeriesLabels {
        placement: CategoryBarLabels::Outside,
        ..category_bar_series_labels()
    }
}

/// The documented default of [`CategoryBarStyle`]: the value a document that
/// omits it takes.
pub(crate) fn category_bar_style() -> CategoryBarStyle {
    CategoryBarStyle {
        material: Material::Flat,
        corner_radius: 5.0,
        outline: false,
        outline_width: 1.0,
        outline_color: Color::from_rgb8(40, 55, 75),
        texture_strength: 0.2,
        texture_scale: 1.0,
        gloss: 0.45,
        emphasis_brightness: 0.08,
        pattern: None,
    }
}

/// The documented default of [`DataBarBinStyleConfig`]: the value a document that
/// omits it takes.
pub(crate) fn data_bar_bin_style_config() -> DataBarBinStyleConfig {
    DataBarBinStyleConfig {
        fill_color: None,
        border_color: None,
        border_width: None,
        gap_px: None,
        width_ratio: None,
    }
}

/// The documented default of [`DataErrorBarPointStyleConfig`]: the value a document that
/// omits it takes.
pub(crate) fn data_error_bar_point_style_config() -> DataErrorBarPointStyleConfig {
    DataErrorBarPointStyleConfig {
        error_bar_color: None,
        error_bar_width: None,
        error_bar_cap_size: None,
        cap_width: None,
    }
}

/// The documented default of [`DataLineStyleConfig`]: the value a document that
/// omits it takes.
pub(crate) fn data_line_style_config() -> DataLineStyleConfig {
    DataLineStyleConfig {
        line_style: LineStylePreset::Solid,
        line_color: Color::BLACK,
        line_width: 1.0,
        fill: None,
        fill_color: None,
        fill_pattern: None,
        interpolation: crate::data_config::LineInterpolation::Linear,
    }
}

/// The documented default of [`DataScatterPointStyleConfig`]: the value a document that
/// omits it takes.
pub(crate) fn data_scatter_point_style_config() -> DataScatterPointStyleConfig {
    DataScatterPointStyleConfig {
        point_color: None,
        point_shape: None,
        point_size: None,
        outline_color: None,
        outline_width: None,
        ground: None,
    }
}

/// The documented default of [`LineFill`]: the value a document that
/// omits it takes.
pub(crate) fn line_fill() -> LineFill {
    LineFill::ToBaseline(0.0)
}

/// The documented default of [`LineInterpolation`]: the value a document that
/// omits it takes.
pub(crate) const fn line_interpolation() -> LineInterpolation {
    LineInterpolation::Linear
}

/// The documented default of [`LineOffsets`]: the value a document that
/// omits it takes.
pub(crate) fn line_offsets() -> LineOffsets {
    LineOffsets {
        series: Vec::new(),
        step_y: 0.0,
        step_x: 0.0,
    }
}

/// The documented default of [`RadarLabels`]: the value a document that
/// omits it takes.
pub(crate) const fn radar_labels() -> RadarLabels {
    RadarLabels::None
}

/// The documented default of [`RadarMarker`]: the value a document that
/// omits it takes.
pub(crate) const fn radar_marker() -> RadarMarker {
    RadarMarker::Circle
}

/// The documented default of [`RadarSeriesLabels`]: the value a document that
/// omits it takes.
pub(crate) fn radar_series_labels() -> RadarSeriesLabels {
    RadarSeriesLabels {
        placement: RadarLabels::None,
        decimals: 1,
        value_suffix: String::new(),
        text: Vec::new(),
        offsets: Vec::new(),
    }
}

/// The documented default of [`RadarSeriesStyle`]: the value a document that
/// omits it takes.
pub(crate) fn radar_series_style() -> RadarSeriesStyle {
    RadarSeriesStyle {
        line_width_px: None,
        fill: None,
        marker: None,
        marker_size_px: None,
        fill_opacity: None,
    }
}

/// The documented default of [`RangeColor`]: the value a document that
/// omits it takes.
pub(crate) const fn range_color() -> RangeColor {
    RangeColor::Single
}

/// The documented default of [`SizeScale`]: the value a document that
/// omits it takes.
pub(crate) const fn size_scale() -> SizeScale {
    SizeScale::Area
}

/// The documented default of [`StreamlineArrows`]: the value a document that
/// omits it takes.
pub(crate) fn streamline_arrows() -> StreamlineArrows {
    StreamlineArrows {
        spacing_px: 80.0,
        head_length_px: 8.0,
        head_width_px: 7.0,
    }
}

/// The documented default of [`VectorPivot`]: the value a document that
/// omits it takes.
pub(crate) const fn vector_pivot() -> VectorPivot {
    VectorPivot::Tail
}

/// The documented default of [`VectorScale`]: the value a document that
/// omits it takes.
pub(crate) fn vector_scale() -> VectorScale {
    VectorScale::Pixels { px_per_unit: 1.0 }
}

/// The documented default of [`ViolinStyle`]: the value a document that
/// omits it takes.
pub(crate) fn violin_style() -> ViolinStyle {
    ViolinStyle {
        fill: None,
        outline: true,
        outline_width: 1.2,
        outline_color: Color::from_rgb8(32, 46, 60),
        pattern: None,
    }
}

/// [`Violin::box_width`] where a document omits it, and
/// [`Violin::DEFAULT_BOX_WIDTH`]: the box takes a quarter of the slot.
pub(crate) const fn violin_box_width() -> f32 {
    0.25
}

/// The histogram bar width ratio where a document omits it.
#[cfg(feature = "serde")]
pub(crate) fn histogram_bar_width_ratio() -> f32 {
    1.0
}

/// [`ContourLabelConfig::color`] where a document omits it, and the host
/// default label colour (`crate::helpers`).
pub(crate) fn contour_label_color() -> Color {
    Color::BLACK
}

/// [`ContourLabelConfig::bg_color`] of the host default label
/// (`crate::helpers`, #357): a translucent white plate, so the black text
/// reads on the dark end of a map as well as the light. A document that
/// omits it still reads `None`.
pub(crate) fn contour_label_background() -> Option<Color> {
    Some(Color::new(1.0, 1.0, 1.0, 0.75))
}

/// An image series' value range where a document omits it.
pub(crate) fn image_range() -> [f64; 2] {
    [0.0, 1.0]
}

/// An image series' shading where a document omits it.
pub(crate) fn image_shading() -> Shading {
    Shading::Flat
}

/// A channel image's channel gamma where a document omits it (#662).
pub(crate) fn channel_gamma() -> f32 {
    1.0
}

/// An image series' opacity where a document omits it.
pub(crate) fn image_opacity() -> f32 {
    1.0
}

// Series styles a document always spells out (#265): no document omits
// them, so these values exist for hosts (`new` and `Default`). Strokes take
// the ink of the documented line default (black, 1 px); a bar fills with the
// first colour of the balanced palette. A theme recolours them.

/// Ink for the stroke-only host defaults below.
const HOST_INK: Color = Color::BLACK;

/// The host default of [`DataScatterStyleConfig`], for `DataScatterStyleConfig::new` and `Default`: a
/// document always spells it out.
pub(crate) fn data_scatter_style_config() -> DataScatterStyleConfig {
    DataScatterStyleConfig {
        point_color: HOST_INK,
        point_shape: crate::data_config::ScatterShape::CircleFilled,
        point_size: 6.0,
        point_style_table: None,
        point_style_index_column: None,
        point_style_overrides: None,
        point_color_map: None,
        point_size_map: None,
        outline_color: None,
        outline_width: None,
        ground: None,
    }
}

/// The host default of [`DataErrorBarStyleConfig`], for `DataErrorBarStyleConfig::new` and `Default`: a
/// document always spells it out.
pub(crate) fn data_error_bar_style_config() -> DataErrorBarStyleConfig {
    DataErrorBarStyleConfig {
        error_bar_color: HOST_INK,
        error_bar_width: 1.0,
        error_bar_cap_size: 6.0,
        cap_width: 1.0,
        error_bar_style_table: None,
        error_bar_style_index_column: None,
        error_bar_style_overrides: None,
    }
}

/// The host default of [`DataBarStyleConfig`], for `DataBarStyleConfig::new` and `Default`: a
/// document always spells it out.
pub(crate) fn data_bar_style_config() -> DataBarStyleConfig {
    DataBarStyleConfig {
        fill_color: crate::preset::ColorCycle::Balanced.color(0),
        border_color: HOST_INK,
        border_width: 1.0,
        baseline: 0.0,
        gap_px: 0.0,
        width_ratio: 1.0,
        orientation: crate::data_config::BarOrientation::Vertical,
        bar_style_overrides: None,
    }
}

/// The host default of [`VectorStyle`], for `VectorStyle::new` and `Default`: a
/// document always spells it out.
pub(crate) fn vector_style() -> VectorStyle {
    VectorStyle {
        color: HOST_INK,
        width_px: 1.5,
        scale: crate::defaults::vector_scale(),
        pivot: crate::defaults::vector_pivot(),
        head_length_px: 9.0,
        head_width_px: 8.0,
        min_length_px: 0.0,
        color_map: None,
        // A fit sizes the arrows to their spacing (#357): `|v|` pixels
        // draws a unit field as specks.
        auto_scale: true,
    }
}

/// The default of [`Stem`]: what [`Stem::new`] and, with `helpers`,
/// `Default` give. Stems of 1 px in black from the baseline 0, vertical
/// and solid.
pub(crate) fn stem() -> Stem {
    Stem {
        baseline: 0.0,
        direction: CategoryBarDirection::Vertical,
        color: HOST_INK,
        width: 1.0,
        line_style: LineStylePreset::Solid,
    }
}

/// The default of [`FieldFillConfig`]: what [`FieldFillConfig::new`] and,
/// with `helpers`, `Default` give. A continuous, flat, opaque fill.
pub(crate) fn field_fill_config() -> FieldFillConfig {
    FieldFillConfig {
        mode: FillMode::Continuous,
        shading: Shading::Flat,
        opacity: 1.0,
        cell_border: None,
        cell_gaps: None,
        outlined_cells: None,
    }
}

/// The default of [`ContourLabelConfig`]: what [`ContourLabelConfig::new`]
/// and, with `helpers`, `Default` give.
pub(crate) fn contour_label_config() -> ContourLabelConfig {
    ContourLabelConfig {
        visible: true,
        font_size: 12.0,
        color: contour_label_color(),
        format: crate::format::LabelFormat::Decimal,
        significant_digits: 2,
        spacing_px: 120.0,
        anchors: Vec::new(),
        bg_color: contour_label_background(),
        bg_padding_px: 2.0,
    }
}

/// The default of [`RangeConnector`]: what [`RangeConnector::new`] and,
/// with `helpers`, `Default` give. A black line 1 px wide.
pub(crate) fn range_connector() -> RangeConnector {
    RangeConnector {
        color: HOST_INK,
        width: 1.0,
    }
}
