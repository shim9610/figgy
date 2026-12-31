//! Exhaustive borrowed views of sealed document structs, for the
//! renderer's classifications that must name every field (the SSOT
//! invalidation tables, the GPU style packing). A struct marked
//! `#[non_exhaustive]` cannot be destructured exhaustively outside this
//! crate; its view can, so a new field still fails to compile until the
//! renderer classifies it. Not a host API (#496).
use crate::color::Color;
use crate::config::*;
use crate::data::ColumnId;
use crate::data_config::*;
use crate::layer::{AnnotationLayer, LayerRef, OverlayLayer, Subplot};
use crate::layout::ChartArea;
use crate::line::LineStylePreset;
use crate::material::Material;
use crate::text::RichText;

/// Every field of [`crate::config::Config`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct ConfigFields<'a> {
    pub chart_area: &'a ChartArea,
    pub top_x: &'a AxisOptions,
    pub bottom_x: &'a AxisOptions,
    pub left_y: &'a AxisOptions,
    pub right_y: &'a AxisOptions,
    pub chart_title: &'a ChartTitleOptions,
    pub grid: &'a GridOptions,
    pub legend: &'a Legend,
    pub picked_data: &'a Option<DataSelectionsConfig>,
    pub colorbar: &'a Option<ColorBarOptions>,
    pub size_legend: &'a Option<crate::size_legend::SizeLegend>,
    pub draw_style: &'a DrawStyle,
    pub coordinates: &'a crate::coordinates::Coordinates,
    pub overlays: &'a Vec<OverlayLayer>,
    pub subplots: &'a Vec<Subplot>,
    pub active_layer: &'a LayerRef,
    pub annotations: &'a AnnotationLayer,
    pub bar_groups: &'a Option<crate::data_config::BarGroups>,
    pub line_offsets: &'a Option<crate::data_config::LineOffsets>,
    pub plot_background: &'a Option<crate::color::Color>,
    pub clip_markers: &'a Option<bool>,
    pub background: &'a Option<crate::color::Color>,
    pub layout_state: &'a LayoutState,
    pub snap_to_guides: &'a Option<bool>,
}

/// Borrow every field of `value`.
pub fn config(value: &crate::config::Config) -> ConfigFields<'_> {
    let crate::config::Config {
        chart_area,
        top_x,
        bottom_x,
        left_y,
        right_y,
        chart_title,
        grid,
        legend,
        picked_data,
        colorbar,
        size_legend,
        draw_style,
        coordinates,
        overlays,
        subplots,
        active_layer,
        annotations,
        bar_groups,
        line_offsets,
        plot_background,
        clip_markers,
        background,
        layout_state,
        snap_to_guides,
        // Derived for resolved panels only (#647), never document state.
        docked_bands: _,
    } = value;
    ConfigFields {
        chart_area,
        top_x,
        bottom_x,
        left_y,
        right_y,
        chart_title,
        grid,
        legend,
        picked_data,
        colorbar,
        size_legend,
        draw_style,
        coordinates,
        overlays,
        subplots,
        active_layer,
        annotations,
        bar_groups,
        line_offsets,
        plot_background,
        clip_markers,
        background,
        layout_state,
        snap_to_guides,
    }
}

/// Every field of [`crate::config::Config`], mutably borrowed.
#[derive(Debug)]
pub struct ConfigFieldsMut<'a> {
    pub chart_area: &'a mut ChartArea,
    pub top_x: &'a mut AxisOptions,
    pub bottom_x: &'a mut AxisOptions,
    pub left_y: &'a mut AxisOptions,
    pub right_y: &'a mut AxisOptions,
    pub chart_title: &'a mut ChartTitleOptions,
    pub grid: &'a mut GridOptions,
    pub legend: &'a mut Legend,
    pub picked_data: &'a mut Option<DataSelectionsConfig>,
    pub colorbar: &'a mut Option<ColorBarOptions>,
    pub size_legend: &'a mut Option<crate::size_legend::SizeLegend>,
    pub draw_style: &'a mut DrawStyle,
    pub coordinates: &'a mut crate::coordinates::Coordinates,
    pub overlays: &'a mut Vec<OverlayLayer>,
    pub subplots: &'a mut Vec<Subplot>,
    pub active_layer: &'a mut LayerRef,
    pub annotations: &'a mut AnnotationLayer,
    pub bar_groups: &'a mut Option<crate::data_config::BarGroups>,
    pub line_offsets: &'a mut Option<crate::data_config::LineOffsets>,
    pub plot_background: &'a mut Option<crate::color::Color>,
    pub clip_markers: &'a mut Option<bool>,
    pub background: &'a mut Option<crate::color::Color>,
    pub layout_state: &'a mut LayoutState,
    pub snap_to_guides: &'a mut Option<bool>,
}

/// Mutably borrow every field of `value`.
pub fn config_mut(value: &mut crate::config::Config) -> ConfigFieldsMut<'_> {
    let crate::config::Config {
        chart_area,
        top_x,
        bottom_x,
        left_y,
        right_y,
        chart_title,
        grid,
        legend,
        picked_data,
        colorbar,
        size_legend,
        draw_style,
        coordinates,
        overlays,
        subplots,
        active_layer,
        annotations,
        bar_groups,
        line_offsets,
        plot_background,
        clip_markers,
        background,
        layout_state,
        snap_to_guides,
        // Derived for resolved panels only (#647), never document state.
        docked_bands: _,
    } = value;
    ConfigFieldsMut {
        chart_area,
        top_x,
        bottom_x,
        left_y,
        right_y,
        chart_title,
        grid,
        legend,
        picked_data,
        colorbar,
        size_legend,
        draw_style,
        coordinates,
        overlays,
        subplots,
        active_layer,
        annotations,
        bar_groups,
        line_offsets,
        plot_background,
        clip_markers,
        background,
        layout_state,
        snap_to_guides,
    }
}

/// Every field of [`crate::config::AxisOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct AxisOptionsFields<'a> {
    pub scale: &'a AxisScale,
    pub min: &'a f64,
    pub max: &'a f64,
    pub major_spacing: &'a f64,
    pub minor_count: &'a usize,
    pub inverted: &'a bool,
    pub label_style: &'a LabelStyle,
    pub tick: &'a TickVisibility,
    pub title_option: &'a AxisTitleOptions,
    pub out_margin: &'a f32,
    pub line_offset: &'a f32,
    pub line_visible: &'a bool,
    pub line_color: &'a Color,
    pub line_width: &'a f32,
    pub line_style: &'a LineStylePreset,
    pub major_tick_length: &'a f32,
    pub minor_tick_length: &'a f32,
    pub categories: &'a Option<std::sync::Arc<[Category]>>,
    pub category_window: &'a Option<[f64; 2]>,
    pub category_order: &'a Option<std::sync::Arc<[u32]>>,
    pub category_groups: &'a Option<CategoryGroups>,
    pub cross_at: &'a Option<f64>,
    pub log_ticks: &'a LogTickPolicy,
    pub log_base: &'a crate::config::LogBase,
    pub breaks: &'a Option<AxisBreaks>,
    pub unit: &'a Option<AxisUnit>,
    pub category_bands: &'a Option<CategoryBands>,
    pub genomic: &'a Option<crate::genomic::GenomicAxis>,
    pub extra_ticks: &'a Vec<crate::config::ExtraTick>,
    pub tick_place: &'a crate::config::AxisPlace,
    pub label_place: &'a crate::config::AxisPlace,
    pub title_place: &'a crate::config::AxisTitlePlace,
    pub crossing_label: &'a crate::config::CrossingLabel,
}

/// Borrow every field of `value`.
pub fn axis_options(value: &crate::config::AxisOptions) -> AxisOptionsFields<'_> {
    let crate::config::AxisOptions {
        scale,
        min,
        max,
        major_spacing,
        minor_count,
        inverted,
        label_style,
        tick,
        title_option,
        out_margin,
        line_offset,
        line_visible,
        line_color,
        line_width,
        line_style,
        major_tick_length,
        minor_tick_length,
        categories,
        category_window,
        category_order,
        category_groups,
        cross_at,
        log_ticks,
        log_base,
        breaks,
        unit,
        category_bands,
        genomic,
        extra_ticks,
        tick_place,
        label_place,
        title_place,
        crossing_label,
    } = value;
    AxisOptionsFields {
        scale,
        min,
        max,
        major_spacing,
        minor_count,
        inverted,
        label_style,
        tick,
        title_option,
        out_margin,
        line_offset,
        line_visible,
        line_color,
        line_width,
        line_style,
        major_tick_length,
        minor_tick_length,
        categories,
        category_window,
        category_order,
        category_groups,
        cross_at,
        log_ticks,
        log_base,
        breaks,
        unit,
        category_bands,
        genomic,
        extra_ticks,
        tick_place,
        label_place,
        title_place,
        crossing_label,
    }
}

/// Every field of [`crate::config::AxisOptions`], mutably borrowed.
#[derive(Debug)]
pub struct AxisOptionsFieldsMut<'a> {
    pub scale: &'a mut AxisScale,
    pub min: &'a mut f64,
    pub max: &'a mut f64,
    pub major_spacing: &'a mut f64,
    pub minor_count: &'a mut usize,
    pub inverted: &'a mut bool,
    pub label_style: &'a mut LabelStyle,
    pub tick: &'a mut TickVisibility,
    pub title_option: &'a mut AxisTitleOptions,
    pub out_margin: &'a mut f32,
    pub line_offset: &'a mut f32,
    pub line_visible: &'a mut bool,
    pub line_color: &'a mut Color,
    pub line_width: &'a mut f32,
    pub line_style: &'a mut LineStylePreset,
    pub major_tick_length: &'a mut f32,
    pub minor_tick_length: &'a mut f32,
    pub categories: &'a mut Option<std::sync::Arc<[Category]>>,
    pub category_window: &'a mut Option<[f64; 2]>,
    pub category_order: &'a mut Option<std::sync::Arc<[u32]>>,
    pub category_groups: &'a mut Option<CategoryGroups>,
    pub cross_at: &'a mut Option<f64>,
    pub log_ticks: &'a mut LogTickPolicy,
    pub log_base: &'a mut crate::config::LogBase,
    pub breaks: &'a mut Option<AxisBreaks>,
    pub unit: &'a mut Option<AxisUnit>,
    pub category_bands: &'a mut Option<CategoryBands>,
    pub genomic: &'a mut Option<crate::genomic::GenomicAxis>,
    pub extra_ticks: &'a mut Vec<crate::config::ExtraTick>,
    pub tick_place: &'a mut crate::config::AxisPlace,
    pub label_place: &'a mut crate::config::AxisPlace,
    pub title_place: &'a mut crate::config::AxisTitlePlace,
    pub crossing_label: &'a mut crate::config::CrossingLabel,
}

/// Mutably borrow every field of `value`.
pub fn axis_options_mut(value: &mut crate::config::AxisOptions) -> AxisOptionsFieldsMut<'_> {
    let crate::config::AxisOptions {
        scale,
        min,
        max,
        major_spacing,
        minor_count,
        inverted,
        label_style,
        tick,
        title_option,
        out_margin,
        line_offset,
        line_visible,
        line_color,
        line_width,
        line_style,
        major_tick_length,
        minor_tick_length,
        categories,
        category_window,
        category_order,
        category_groups,
        cross_at,
        log_ticks,
        log_base,
        breaks,
        unit,
        category_bands,
        genomic,
        extra_ticks,
        tick_place,
        label_place,
        title_place,
        crossing_label,
    } = value;
    AxisOptionsFieldsMut {
        scale,
        min,
        max,
        major_spacing,
        minor_count,
        inverted,
        label_style,
        tick,
        title_option,
        out_margin,
        line_offset,
        line_visible,
        line_color,
        line_width,
        line_style,
        major_tick_length,
        minor_tick_length,
        categories,
        category_window,
        category_order,
        category_groups,
        cross_at,
        log_ticks,
        log_base,
        breaks,
        unit,
        category_bands,
        genomic,
        extra_ticks,
        tick_place,
        label_place,
        title_place,
        crossing_label,
    }
}

/// Every field of [`crate::data_config::DataBarStyleConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DataBarStyleConfigFields<'a> {
    pub fill_color: &'a Color,
    pub border_color: &'a Color,
    pub border_width: &'a f32,
    pub baseline: &'a f64,
    pub gap_px: &'a f32,
    pub width_ratio: &'a f32,
    pub orientation: &'a BarOrientation,
    pub bar_style_overrides: &'a Option<Vec<DataBarStyleOverride>>,
}

/// Borrow every field of `value`.
pub fn data_bar_style_config(
    value: &crate::data_config::DataBarStyleConfig,
) -> DataBarStyleConfigFields<'_> {
    let crate::data_config::DataBarStyleConfig {
        fill_color,
        border_color,
        border_width,
        baseline,
        gap_px,
        width_ratio,
        orientation,
        bar_style_overrides,
    } = value;
    DataBarStyleConfigFields {
        fill_color,
        border_color,
        border_width,
        baseline,
        gap_px,
        width_ratio,
        orientation,
        bar_style_overrides,
    }
}

/// Every field of [`crate::data_config::DataBarStyleConfig`], mutably borrowed.
#[derive(Debug)]
pub struct DataBarStyleConfigFieldsMut<'a> {
    pub fill_color: &'a mut Color,
    pub border_color: &'a mut Color,
    pub border_width: &'a mut f32,
    pub baseline: &'a mut f64,
    pub gap_px: &'a mut f32,
    pub width_ratio: &'a mut f32,
    pub orientation: &'a mut BarOrientation,
    pub bar_style_overrides: &'a mut Option<Vec<DataBarStyleOverride>>,
}

/// Mutably borrow every field of `value`.
pub fn data_bar_style_config_mut(
    value: &mut crate::data_config::DataBarStyleConfig,
) -> DataBarStyleConfigFieldsMut<'_> {
    let crate::data_config::DataBarStyleConfig {
        fill_color,
        border_color,
        border_width,
        baseline,
        gap_px,
        width_ratio,
        orientation,
        bar_style_overrides,
    } = value;
    DataBarStyleConfigFieldsMut {
        fill_color,
        border_color,
        border_width,
        baseline,
        gap_px,
        width_ratio,
        orientation,
        bar_style_overrides,
    }
}

/// Every field of [`crate::data_config::DataBarBinStyleConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DataBarBinStyleConfigFields<'a> {
    pub fill_color: &'a Option<Color>,
    pub border_color: &'a Option<Color>,
    pub border_width: &'a Option<f32>,
    pub gap_px: &'a Option<f32>,
    pub width_ratio: &'a Option<f32>,
}

/// Borrow every field of `value`.
pub fn data_bar_bin_style_config(
    value: &crate::data_config::DataBarBinStyleConfig,
) -> DataBarBinStyleConfigFields<'_> {
    let crate::data_config::DataBarBinStyleConfig {
        fill_color,
        border_color,
        border_width,
        gap_px,
        width_ratio,
    } = value;
    DataBarBinStyleConfigFields {
        fill_color,
        border_color,
        border_width,
        gap_px,
        width_ratio,
    }
}

/// Every field of [`crate::data_config::DataBarBinStyleConfig`], mutably borrowed.
#[derive(Debug)]
pub struct DataBarBinStyleConfigFieldsMut<'a> {
    pub fill_color: &'a mut Option<Color>,
    pub border_color: &'a mut Option<Color>,
    pub border_width: &'a mut Option<f32>,
    pub gap_px: &'a mut Option<f32>,
    pub width_ratio: &'a mut Option<f32>,
}

/// Mutably borrow every field of `value`.
pub fn data_bar_bin_style_config_mut(
    value: &mut crate::data_config::DataBarBinStyleConfig,
) -> DataBarBinStyleConfigFieldsMut<'_> {
    let crate::data_config::DataBarBinStyleConfig {
        fill_color,
        border_color,
        border_width,
        gap_px,
        width_ratio,
    } = value;
    DataBarBinStyleConfigFieldsMut {
        fill_color,
        border_color,
        border_width,
        gap_px,
        width_ratio,
    }
}

/// Every field of [`crate::data_config::VectorStyle`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct VectorStyleFields<'a> {
    pub color: &'a Color,
    pub width_px: &'a f32,
    pub scale: &'a VectorScale,
    pub pivot: &'a VectorPivot,
    pub head_length_px: &'a f32,
    pub head_width_px: &'a f32,
    pub min_length_px: &'a f32,
    pub color_map: &'a Option<VectorColorMap>,
    pub auto_scale: &'a bool,
}

/// Borrow every field of `value`.
pub fn vector_style(value: &crate::data_config::VectorStyle) -> VectorStyleFields<'_> {
    let crate::data_config::VectorStyle {
        color,
        width_px,
        scale,
        pivot,
        head_length_px,
        head_width_px,
        min_length_px,
        color_map,
        auto_scale,
    } = value;
    VectorStyleFields {
        color,
        width_px,
        scale,
        pivot,
        head_length_px,
        head_width_px,
        min_length_px,
        color_map,
        auto_scale,
    }
}

/// Every field of [`crate::data_config::VectorStyle`], mutably borrowed.
#[derive(Debug)]
pub struct VectorStyleFieldsMut<'a> {
    pub color: &'a mut Color,
    pub width_px: &'a mut f32,
    pub scale: &'a mut VectorScale,
    pub pivot: &'a mut VectorPivot,
    pub head_length_px: &'a mut f32,
    pub head_width_px: &'a mut f32,
    pub min_length_px: &'a mut f32,
    pub color_map: &'a mut Option<VectorColorMap>,
    pub auto_scale: &'a mut bool,
}

/// Mutably borrow every field of `value`.
pub fn vector_style_mut(value: &mut crate::data_config::VectorStyle) -> VectorStyleFieldsMut<'_> {
    let crate::data_config::VectorStyle {
        color,
        width_px,
        scale,
        pivot,
        head_length_px,
        head_width_px,
        min_length_px,
        color_map,
        auto_scale,
    } = value;
    VectorStyleFieldsMut {
        color,
        width_px,
        scale,
        pivot,
        head_length_px,
        head_width_px,
        min_length_px,
        color_map,
        auto_scale,
    }
}

/// Every field of [`crate::data_config::DataErrorBarStyleConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DataErrorBarStyleConfigFields<'a> {
    pub error_bar_color: &'a Color,
    pub error_bar_width: &'a f32,
    pub error_bar_cap_size: &'a f32,
    pub cap_width: &'a f32,
    pub error_bar_style_table: &'a Option<Vec<DataErrorBarPointStyleConfig>>,
    pub error_bar_style_index_column: &'a Option<ColumnId>,
    pub error_bar_style_overrides: &'a Option<Vec<DataErrorBarPointStyleOverride>>,
}

/// Borrow every field of `value`.
pub fn data_error_bar_style_config(
    value: &crate::data_config::DataErrorBarStyleConfig,
) -> DataErrorBarStyleConfigFields<'_> {
    let crate::data_config::DataErrorBarStyleConfig {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
        error_bar_style_table,
        error_bar_style_index_column,
        error_bar_style_overrides,
    } = value;
    DataErrorBarStyleConfigFields {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
        error_bar_style_table,
        error_bar_style_index_column,
        error_bar_style_overrides,
    }
}

/// Every field of [`crate::data_config::DataErrorBarStyleConfig`], mutably borrowed.
#[derive(Debug)]
pub struct DataErrorBarStyleConfigFieldsMut<'a> {
    pub error_bar_color: &'a mut Color,
    pub error_bar_width: &'a mut f32,
    pub error_bar_cap_size: &'a mut f32,
    pub cap_width: &'a mut f32,
    pub error_bar_style_table: &'a mut Option<Vec<DataErrorBarPointStyleConfig>>,
    pub error_bar_style_index_column: &'a mut Option<ColumnId>,
    pub error_bar_style_overrides: &'a mut Option<Vec<DataErrorBarPointStyleOverride>>,
}

/// Mutably borrow every field of `value`.
pub fn data_error_bar_style_config_mut(
    value: &mut crate::data_config::DataErrorBarStyleConfig,
) -> DataErrorBarStyleConfigFieldsMut<'_> {
    let crate::data_config::DataErrorBarStyleConfig {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
        error_bar_style_table,
        error_bar_style_index_column,
        error_bar_style_overrides,
    } = value;
    DataErrorBarStyleConfigFieldsMut {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
        error_bar_style_table,
        error_bar_style_index_column,
        error_bar_style_overrides,
    }
}

/// Every field of [`crate::data_config::DataLineStyleConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DataLineStyleConfigFields<'a> {
    pub line_style: &'a LineStylePreset,
    pub line_color: &'a Color,
    pub line_width: &'a f32,
    pub fill: &'a Option<LineFill>,
    pub fill_color: &'a Option<Color>,
    pub fill_pattern: &'a Option<crate::FillPattern>,
    pub interpolation: &'a LineInterpolation,
}

/// Borrow every field of `value`.
pub fn data_line_style_config(
    value: &crate::data_config::DataLineStyleConfig,
) -> DataLineStyleConfigFields<'_> {
    let crate::data_config::DataLineStyleConfig {
        line_style,
        line_color,
        line_width,
        fill,
        fill_color,
        fill_pattern,
        interpolation,
    } = value;
    DataLineStyleConfigFields {
        line_style,
        line_color,
        line_width,
        fill,
        fill_color,
        fill_pattern,
        interpolation,
    }
}

/// Every field of [`crate::data_config::DataLineStyleConfig`], mutably borrowed.
#[derive(Debug)]
pub struct DataLineStyleConfigFieldsMut<'a> {
    pub line_style: &'a mut LineStylePreset,
    pub line_color: &'a mut Color,
    pub line_width: &'a mut f32,
    pub fill: &'a mut Option<LineFill>,
    pub fill_color: &'a mut Option<Color>,
    pub fill_pattern: &'a mut Option<crate::FillPattern>,
    pub interpolation: &'a mut LineInterpolation,
}

/// Mutably borrow every field of `value`.
pub fn data_line_style_config_mut(
    value: &mut crate::data_config::DataLineStyleConfig,
) -> DataLineStyleConfigFieldsMut<'_> {
    let crate::data_config::DataLineStyleConfig {
        line_style,
        line_color,
        line_width,
        fill,
        fill_color,
        fill_pattern,
        interpolation,
    } = value;
    DataLineStyleConfigFieldsMut {
        line_style,
        line_color,
        line_width,
        fill,
        fill_color,
        fill_pattern,
        interpolation,
    }
}

/// Every field of [`crate::data_config::DataScatterStyleConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DataScatterStyleConfigFields<'a> {
    pub point_color: &'a Color,
    pub point_shape: &'a ScatterShape,
    pub point_size: &'a f32,
    pub point_style_table: &'a Option<Vec<DataScatterPointStyleConfig>>,
    pub point_style_index_column: &'a Option<ColumnId>,
    pub point_style_overrides: &'a Option<Vec<DataScatterPointStyleOverride>>,
    pub point_color_map: &'a Option<PointColorMap>,
    pub point_size_map: &'a Option<PointSizeMap>,
    pub outline_color: &'a Option<Color>,
    pub outline_width: &'a Option<f32>,
    pub ground: &'a Option<Color>,
}

/// Borrow every field of `value`.
pub fn data_scatter_style_config(
    value: &crate::data_config::DataScatterStyleConfig,
) -> DataScatterStyleConfigFields<'_> {
    let crate::data_config::DataScatterStyleConfig {
        point_color,
        point_shape,
        point_size,
        point_style_table,
        point_style_index_column,
        point_style_overrides,
        point_color_map,
        point_size_map,
        outline_color,
        outline_width,
        ground,
    } = value;
    DataScatterStyleConfigFields {
        point_color,
        point_shape,
        point_size,
        point_style_table,
        point_style_index_column,
        point_style_overrides,
        point_color_map,
        point_size_map,
        outline_color,
        outline_width,
        ground,
    }
}

/// Every field of [`crate::data_config::DataScatterStyleConfig`], mutably borrowed.
#[derive(Debug)]
pub struct DataScatterStyleConfigFieldsMut<'a> {
    pub point_color: &'a mut Color,
    pub point_shape: &'a mut ScatterShape,
    pub point_size: &'a mut f32,
    pub point_style_table: &'a mut Option<Vec<DataScatterPointStyleConfig>>,
    pub point_style_index_column: &'a mut Option<ColumnId>,
    pub point_style_overrides: &'a mut Option<Vec<DataScatterPointStyleOverride>>,
    pub point_color_map: &'a mut Option<PointColorMap>,
    pub point_size_map: &'a mut Option<PointSizeMap>,
    pub outline_color: &'a mut Option<Color>,
    pub outline_width: &'a mut Option<f32>,
    pub ground: &'a mut Option<Color>,
}

/// Mutably borrow every field of `value`.
pub fn data_scatter_style_config_mut(
    value: &mut crate::data_config::DataScatterStyleConfig,
) -> DataScatterStyleConfigFieldsMut<'_> {
    let crate::data_config::DataScatterStyleConfig {
        point_color,
        point_shape,
        point_size,
        point_style_table,
        point_style_index_column,
        point_style_overrides,
        point_color_map,
        point_size_map,
        outline_color,
        outline_width,
        ground,
    } = value;
    DataScatterStyleConfigFieldsMut {
        point_color,
        point_shape,
        point_size,
        point_style_table,
        point_style_index_column,
        point_style_overrides,
        point_color_map,
        point_size_map,
        outline_color,
        outline_width,
        ground,
    }
}

/// Every field of [`crate::data_config::DataScatterPointStyleConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DataScatterPointStyleConfigFields<'a> {
    pub point_color: &'a Option<Color>,
    pub point_shape: &'a Option<ScatterShape>,
    pub point_size: &'a Option<f32>,
    pub outline_color: &'a Option<Color>,
    pub outline_width: &'a Option<f32>,
    pub ground: &'a Option<Color>,
}

/// Borrow every field of `value`.
pub fn data_scatter_point_style_config(
    value: &crate::data_config::DataScatterPointStyleConfig,
) -> DataScatterPointStyleConfigFields<'_> {
    let crate::data_config::DataScatterPointStyleConfig {
        point_color,
        point_shape,
        point_size,
        outline_color,
        outline_width,
        ground,
    } = value;
    DataScatterPointStyleConfigFields {
        point_color,
        point_shape,
        point_size,
        outline_color,
        outline_width,
        ground,
    }
}

/// Every field of [`crate::data_config::DataScatterPointStyleConfig`], mutably borrowed.
#[derive(Debug)]
pub struct DataScatterPointStyleConfigFieldsMut<'a> {
    pub point_color: &'a mut Option<Color>,
    pub point_shape: &'a mut Option<ScatterShape>,
    pub point_size: &'a mut Option<f32>,
    pub outline_color: &'a mut Option<Color>,
    pub outline_width: &'a mut Option<f32>,
    pub ground: &'a mut Option<Color>,
}

/// Mutably borrow every field of `value`.
pub fn data_scatter_point_style_config_mut(
    value: &mut crate::data_config::DataScatterPointStyleConfig,
) -> DataScatterPointStyleConfigFieldsMut<'_> {
    let crate::data_config::DataScatterPointStyleConfig {
        point_color,
        point_shape,
        point_size,
        outline_color,
        outline_width,
        ground,
    } = value;
    DataScatterPointStyleConfigFieldsMut {
        point_color,
        point_shape,
        point_size,
        outline_color,
        outline_width,
        ground,
    }
}

/// Every field of [`crate::data_config::DataErrorBarPointStyleConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DataErrorBarPointStyleConfigFields<'a> {
    pub error_bar_color: &'a Option<Color>,
    pub error_bar_width: &'a Option<f32>,
    pub error_bar_cap_size: &'a Option<f32>,
    pub cap_width: &'a Option<f32>,
}

/// Borrow every field of `value`.
pub fn data_error_bar_point_style_config(
    value: &crate::data_config::DataErrorBarPointStyleConfig,
) -> DataErrorBarPointStyleConfigFields<'_> {
    let crate::data_config::DataErrorBarPointStyleConfig {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
    } = value;
    DataErrorBarPointStyleConfigFields {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
    }
}

/// Every field of [`crate::data_config::DataErrorBarPointStyleConfig`], mutably borrowed.
#[derive(Debug)]
pub struct DataErrorBarPointStyleConfigFieldsMut<'a> {
    pub error_bar_color: &'a mut Option<Color>,
    pub error_bar_width: &'a mut Option<f32>,
    pub error_bar_cap_size: &'a mut Option<f32>,
    pub cap_width: &'a mut Option<f32>,
}

/// Mutably borrow every field of `value`.
pub fn data_error_bar_point_style_config_mut(
    value: &mut crate::data_config::DataErrorBarPointStyleConfig,
) -> DataErrorBarPointStyleConfigFieldsMut<'_> {
    let crate::data_config::DataErrorBarPointStyleConfig {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
    } = value;
    DataErrorBarPointStyleConfigFieldsMut {
        error_bar_color,
        error_bar_width,
        error_bar_cap_size,
        cap_width,
    }
}

/// Every field of [`crate::data_config::BoxPlotStyle`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct BoxPlotStyleFields<'a> {
    pub material: &'a Material,
    pub corner_radius: &'a f32,
    pub outline: &'a bool,
    pub outline_width: &'a f32,
    pub outline_color: &'a Color,
    pub median_width: &'a f32,
    pub median_color: &'a Color,
    pub median_line_style: &'a LineStylePreset,
    pub whisker_width: &'a f32,
    pub whisker_color: &'a Color,
    pub caps: &'a bool,
    pub cap_ratio: &'a f32,
    pub notched: &'a bool,
    pub notch_depth: &'a f32,
    pub show_mean: &'a bool,
    pub mean_size: &'a f32,
    pub mean_color: &'a Color,
    pub show_outliers: &'a bool,
    pub outlier_size: &'a f32,
    pub outlier_color: &'a Color,
    pub outlier_shape: &'a BoxOutlierShape,
    pub outlier_filled: &'a bool,
    pub texture_strength: &'a f32,
    pub texture_scale: &'a f32,
    pub gloss: &'a f32,
    pub emphasis_brightness: &'a f32,
    pub pattern: &'a Option<crate::FillPattern>,
}

/// Borrow every field of `value`.
pub fn box_plot_style(value: &crate::data_config::BoxPlotStyle) -> BoxPlotStyleFields<'_> {
    let crate::data_config::BoxPlotStyle {
        material,
        corner_radius,
        outline,
        outline_width,
        outline_color,
        median_width,
        median_color,
        median_line_style,
        whisker_width,
        whisker_color,
        caps,
        cap_ratio,
        notched,
        notch_depth,
        show_mean,
        mean_size,
        mean_color,
        show_outliers,
        outlier_size,
        outlier_color,
        outlier_shape,
        outlier_filled,
        texture_strength,
        texture_scale,
        gloss,
        emphasis_brightness,
        pattern,
    } = value;
    BoxPlotStyleFields {
        material,
        corner_radius,
        outline,
        outline_width,
        outline_color,
        median_width,
        median_color,
        median_line_style,
        whisker_width,
        whisker_color,
        caps,
        cap_ratio,
        notched,
        notch_depth,
        show_mean,
        mean_size,
        mean_color,
        show_outliers,
        outlier_size,
        outlier_color,
        outlier_shape,
        outlier_filled,
        texture_strength,
        texture_scale,
        gloss,
        emphasis_brightness,
        pattern,
    }
}

/// Every field of [`crate::data_config::BoxPlotStyle`], mutably borrowed.
#[derive(Debug)]
pub struct BoxPlotStyleFieldsMut<'a> {
    pub material: &'a mut Material,
    pub corner_radius: &'a mut f32,
    pub outline: &'a mut bool,
    pub outline_width: &'a mut f32,
    pub outline_color: &'a mut Color,
    pub median_width: &'a mut f32,
    pub median_color: &'a mut Color,
    pub median_line_style: &'a mut LineStylePreset,
    pub whisker_width: &'a mut f32,
    pub whisker_color: &'a mut Color,
    pub caps: &'a mut bool,
    pub cap_ratio: &'a mut f32,
    pub notched: &'a mut bool,
    pub notch_depth: &'a mut f32,
    pub show_mean: &'a mut bool,
    pub mean_size: &'a mut f32,
    pub mean_color: &'a mut Color,
    pub show_outliers: &'a mut bool,
    pub outlier_size: &'a mut f32,
    pub outlier_color: &'a mut Color,
    pub outlier_shape: &'a mut BoxOutlierShape,
    pub outlier_filled: &'a mut bool,
    pub texture_strength: &'a mut f32,
    pub texture_scale: &'a mut f32,
    pub gloss: &'a mut f32,
    pub emphasis_brightness: &'a mut f32,
    pub pattern: &'a mut Option<crate::FillPattern>,
}

/// Mutably borrow every field of `value`.
pub fn box_plot_style_mut(
    value: &mut crate::data_config::BoxPlotStyle,
) -> BoxPlotStyleFieldsMut<'_> {
    let crate::data_config::BoxPlotStyle {
        material,
        corner_radius,
        outline,
        outline_width,
        outline_color,
        median_width,
        median_color,
        median_line_style,
        whisker_width,
        whisker_color,
        caps,
        cap_ratio,
        notched,
        notch_depth,
        show_mean,
        mean_size,
        mean_color,
        show_outliers,
        outlier_size,
        outlier_color,
        outlier_shape,
        outlier_filled,
        texture_strength,
        texture_scale,
        gloss,
        emphasis_brightness,
        pattern,
    } = value;
    BoxPlotStyleFieldsMut {
        material,
        corner_radius,
        outline,
        outline_width,
        outline_color,
        median_width,
        median_color,
        median_line_style,
        whisker_width,
        whisker_color,
        caps,
        cap_ratio,
        notched,
        notch_depth,
        show_mean,
        mean_size,
        mean_color,
        show_outliers,
        outlier_size,
        outlier_color,
        outlier_shape,
        outlier_filled,
        texture_strength,
        texture_scale,
        gloss,
        emphasis_brightness,
        pattern,
    }
}

/// Every field of [`crate::data_config::SeriesConfig`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct SeriesConfigFields<'a> {
    pub series_id: &'a String,
    pub source_id: &'a Option<String>,
    pub label: &'a Option<RichText>,
    pub x_column: &'a ColumnId,
    pub y_column: &'a ColumnId,
    pub z_column: &'a Option<ColumnId>,
    pub x_segment_column: &'a Option<ColumnId>,
    pub y_segment_column: &'a Option<ColumnId>,
    pub highlight_rows: &'a Option<ColumnId>,
    pub draw_order: &'a Option<ColumnId>,
    pub pixel_offset: &'a [f32; 2],
    pub render_type: &'a DataRenderType,
}

/// Borrow every field of `value`.
pub fn series_config(value: &crate::data_config::SeriesConfig) -> SeriesConfigFields<'_> {
    let crate::data_config::SeriesConfig {
        series_id,
        source_id,
        label,
        x_column,
        y_column,
        z_column,
        x_segment_column,
        y_segment_column,
        highlight_rows,
        draw_order,
        pixel_offset,
        render_type,
    } = value;
    SeriesConfigFields {
        series_id,
        source_id,
        label,
        x_column,
        y_column,
        z_column,
        x_segment_column,
        y_segment_column,
        highlight_rows,
        draw_order,
        pixel_offset,
        render_type,
    }
}

/// Every field of [`crate::data_config::XySeries`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct XySeriesFields<'a> {
    pub scatter: &'a Option<DataScatterStyleConfig>,
    pub line: &'a Option<DataLineStyleConfig>,
    pub errors: &'a Option<ErrorBars>,
    pub stem: &'a Option<Stem>,
}

/// Borrow every field of `value`.
pub fn xy_series(value: &crate::data_config::XySeries) -> XySeriesFields<'_> {
    let crate::data_config::XySeries {
        scatter,
        line,
        errors,
        stem,
    } = value;
    XySeriesFields {
        scatter,
        line,
        errors,
        stem,
    }
}

/// Every field of [`crate::data_config::Stem`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct StemFields<'a> {
    pub baseline: &'a f64,
    pub direction: &'a CategoryBarDirection,
    pub color: &'a Color,
    pub width: &'a f32,
    pub line_style: &'a LineStylePreset,
}

/// Borrow every field of `value`.
pub fn stem(value: &crate::data_config::Stem) -> StemFields<'_> {
    let crate::data_config::Stem {
        baseline,
        direction,
        color,
        width,
        line_style,
    } = value;
    StemFields {
        baseline,
        direction,
        color,
        width,
        line_style,
    }
}

/// Every field of [`crate::decoration::DecorationLayout`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct DecorationLayoutFields<'a> {
    pub data_area: &'a Option<crate::layout::RectF>,
    pub offsets: &'a Vec<crate::decoration::DecorationOffset>,
    pub selected: &'a Option<crate::decoration::DecorationId>,
}

/// Borrow every field of `value`.
pub fn decoration_layout(
    value: &crate::decoration::DecorationLayout,
) -> DecorationLayoutFields<'_> {
    let crate::decoration::DecorationLayout {
        data_area,
        offsets,
        selected,
    } = value;
    DecorationLayoutFields {
        data_area,
        offsets,
        selected,
    }
}

/// Every field of [`crate::config::AxisBreaks`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct AxisBreaksFields<'a> {
    pub ranges: &'a Vec<AxisBreak>,
    pub style: &'a AxisBreakStyle,
    pub gap_px: &'a f32,
    pub mark: &'a BreakMark,
    pub frame_each_panel: &'a bool,
    pub sizing: &'a PieceSizing,
}

/// Borrow every field of `value`.
pub fn axis_breaks(value: &crate::config::AxisBreaks) -> AxisBreaksFields<'_> {
    let crate::config::AxisBreaks {
        ranges,
        style,
        gap_px,
        mark,
        frame_each_panel,
        sizing,
    } = value;
    AxisBreaksFields {
        ranges,
        style,
        gap_px,
        mark,
        frame_each_panel,
        sizing,
    }
}

/// Every field of [`crate::config::SketchOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct SketchOptionsFields<'a> {
    pub amplitude_px: &'a f32,
    pub wavelength_px: &'a f32,
    pub seed: &'a u32,
}

/// Borrow every field of `value`.
pub fn sketch_options(value: &crate::config::SketchOptions) -> SketchOptionsFields<'_> {
    let crate::config::SketchOptions {
        amplitude_px,
        wavelength_px,
        seed,
    } = value;
    SketchOptionsFields {
        amplitude_px,
        wavelength_px,
        seed,
    }
}

/// Every field of [`crate::config::MilkywayOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct MilkywayOptionsFields<'a> {
    pub star_density: &'a f32,
    pub ribbon_width_px: &'a f32,
    pub ribbon_intensity: &'a f32,
    pub star_scale: &'a f32,
    pub star_brightness: &'a f32,
    pub spread_px: &'a f32,
    pub structure_scale: &'a f32,
    pub faint_bias: &'a f32,
    pub glow: &'a f32,
    pub nebula: &'a f32,
    pub dust: &'a f32,
    pub planet_rim: &'a f32,
    pub seed: &'a u32,
}

/// Borrow every field of `value`.
pub fn milkyway_options(value: &crate::config::MilkywayOptions) -> MilkywayOptionsFields<'_> {
    let crate::config::MilkywayOptions {
        star_density,
        ribbon_width_px,
        ribbon_intensity,
        star_scale,
        star_brightness,
        spread_px,
        structure_scale,
        faint_bias,
        glow,
        nebula,
        dust,
        planet_rim,
        seed,
    } = value;
    MilkywayOptionsFields {
        star_density,
        ribbon_width_px,
        ribbon_intensity,
        star_scale,
        star_brightness,
        spread_px,
        structure_scale,
        faint_bias,
        glow,
        nebula,
        dust,
        planet_rim,
        seed,
    }
}

/// Every field of [`crate::config::ConstellationOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct ConstellationOptionsFields<'a> {
    pub star_opacity: &'a f32,
    pub line_opacity: &'a f32,
}

/// Borrow every field of `value`.
pub fn constellation_options(
    value: &crate::config::ConstellationOptions,
) -> ConstellationOptionsFields<'_> {
    let crate::config::ConstellationOptions {
        star_opacity,
        line_opacity,
    } = value;
    ConstellationOptionsFields {
        star_opacity,
        line_opacity,
    }
}

/// Every field of [`crate::config::LabelStyle`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct LabelStyleFields<'a> {
    pub visible: &'a bool,
    pub color: &'a Color,
    pub font_size: &'a f32,
    pub label_visible: &'a bool,
    pub label_font: &'a String,
    pub label_offset_x: &'a f32,
    pub label_offset_y: &'a f32,
    pub format: &'a crate::format::LabelFormat,
    pub significant_digits: &'a u8,
    pub clearance: &'a LabelClearanceMode,
    pub angle_degrees: &'a Option<f32>,
}

/// Borrow every field of `value`.
pub fn label_style(value: &crate::config::LabelStyle) -> LabelStyleFields<'_> {
    let crate::config::LabelStyle {
        visible,
        color,
        font_size,
        label_visible,
        label_font,
        label_offset_x,
        label_offset_y,
        format,
        significant_digits,
        clearance,
        angle_degrees,
    } = value;
    LabelStyleFields {
        visible,
        color,
        font_size,
        label_visible,
        label_font,
        label_offset_x,
        label_offset_y,
        format,
        significant_digits,
        clearance,
        angle_degrees,
    }
}

/// Every field of [`crate::config::AxisTitleOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct AxisTitleOptionsFields<'a> {
    pub text: &'a crate::text::RichText,
    pub visible: &'a bool,
    pub offset_x: &'a f32,
    pub offset_y: &'a f32,
    pub angle_degrees: &'a Option<f32>,
}

/// Borrow every field of `value`.
pub fn axis_title_options(value: &crate::config::AxisTitleOptions) -> AxisTitleOptionsFields<'_> {
    let crate::config::AxisTitleOptions {
        text,
        visible,
        offset_x,
        offset_y,
        angle_degrees,
    } = value;
    AxisTitleOptionsFields {
        text,
        visible,
        offset_x,
        offset_y,
        angle_degrees,
    }
}

/// Every field of [`crate::config::ChartTitleOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct ChartTitleOptionsFields<'a> {
    pub text: &'a crate::text::RichText,
    pub visible: &'a bool,
    pub offset_x: &'a f32,
    pub offset_y: &'a f32,
    pub top_margin: &'a f32,
}

/// Borrow every field of `value`.
pub fn chart_title_options(
    value: &crate::config::ChartTitleOptions,
) -> ChartTitleOptionsFields<'_> {
    let crate::config::ChartTitleOptions {
        text,
        visible,
        offset_x,
        offset_y,
        top_margin,
    } = value;
    ChartTitleOptionsFields {
        text,
        visible,
        offset_x,
        offset_y,
        top_margin,
    }
}

/// Every field of [`crate::config::GridOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct GridOptionsFields<'a> {
    pub show_major_x: &'a bool,
    pub major_x_color: &'a Color,
    pub major_x_width: &'a f32,
    pub major_x_style: &'a LineStylePreset,
    pub show_major_y: &'a bool,
    pub major_y_color: &'a Color,
    pub major_y_width: &'a f32,
    pub major_y_style: &'a LineStylePreset,
    pub show_minor_x: &'a bool,
    pub minor_x_color: &'a Color,
    pub minor_x_width: &'a f32,
    pub minor_x_style: &'a LineStylePreset,
    pub show_minor_y: &'a bool,
    pub minor_y_color: &'a Color,
    pub minor_y_width: &'a f32,
    pub minor_y_style: &'a LineStylePreset,
}

/// Borrow every field of `value`.
pub fn grid_options(value: &crate::config::GridOptions) -> GridOptionsFields<'_> {
    let crate::config::GridOptions {
        show_major_x,
        major_x_color,
        major_x_width,
        major_x_style,
        show_major_y,
        major_y_color,
        major_y_width,
        major_y_style,
        show_minor_x,
        minor_x_color,
        minor_x_width,
        minor_x_style,
        show_minor_y,
        minor_y_color,
        minor_y_width,
        minor_y_style,
    } = value;
    GridOptionsFields {
        show_major_x,
        major_x_color,
        major_x_width,
        major_x_style,
        show_major_y,
        major_y_color,
        major_y_width,
        major_y_style,
        show_minor_x,
        minor_x_color,
        minor_x_width,
        minor_x_style,
        show_minor_y,
        minor_y_color,
        minor_y_width,
        minor_y_style,
    }
}

/// Every field of [`crate::legend::Legend`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct LegendFields<'a> {
    pub visible: &'a bool,
    pub content: &'a crate::text::RichText,
    pub corner: &'a crate::legend::LegendCorner,
    pub offset_x: &'a f32,
    pub offset_y: &'a f32,
    pub padding: &'a f32,
    pub bg_color: &'a Color,
    pub border_color: &'a Color,
}

/// Borrow every field of `value`.
pub fn legend(value: &crate::legend::Legend) -> LegendFields<'_> {
    let crate::legend::Legend {
        visible,
        content,
        corner,
        offset_x,
        offset_y,
        padding,
        bg_color,
        border_color,
    } = value;
    LegendFields {
        visible,
        content,
        corner,
        offset_x,
        offset_y,
        padding,
        bg_color,
        border_color,
    }
}

/// Every field of [`crate::config::ColorBarOptions`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct ColorBarOptionsFields<'a> {
    pub visible: &'a bool,
    pub side: &'a crate::layout::Side,
    pub thickness_px: &'a f32,
    pub gap_px: &'a f32,
    pub length_frac: &'a f32,
    pub align: &'a BarAlign,
    pub offset_x: &'a f32,
    pub offset_y: &'a f32,
    pub colormap: &'a crate::colormap::ColorMap,
    pub nan_color: &'a Color,
    pub border_color: &'a Color,
    pub border_width: &'a f32,
    pub axis: &'a AxisOptions,
}

/// Borrow every field of `value`.
pub fn color_bar_options(value: &crate::config::ColorBarOptions) -> ColorBarOptionsFields<'_> {
    let crate::config::ColorBarOptions {
        visible,
        side,
        thickness_px,
        gap_px,
        length_frac,
        align,
        offset_x,
        offset_y,
        colormap,
        nan_color,
        border_color,
        border_width,
        axis,
    } = value;
    ColorBarOptionsFields {
        visible,
        side,
        thickness_px,
        gap_px,
        length_frac,
        align,
        offset_x,
        offset_y,
        colormap,
        nan_color,
        border_color,
        border_width,
        axis,
    }
}

/// Every field of [`crate::layer::OverlayLayer`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct OverlayLayerFields<'a> {
    pub y_axis: &'a crate::config::AxisOptions,
    pub link_x: &'a bool,
    pub x_axis: &'a crate::config::AxisOptions,
    pub link_y: &'a bool,
    pub series: &'a Vec<String>,
    pub legend: &'a Option<crate::legend::Legend>,
}

/// Borrow every field of `value`.
pub fn overlay_layer(value: &crate::layer::OverlayLayer) -> OverlayLayerFields<'_> {
    let crate::layer::OverlayLayer {
        y_axis,
        link_x,
        x_axis,
        link_y,
        series,
        legend,
    } = value;
    OverlayLayerFields {
        y_axis,
        link_x,
        x_axis,
        link_y,
        series,
        legend,
    }
}

/// Every field of [`crate::layer::Subplot`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct SubplotFields<'a> {
    pub config: &'a crate::config::Config,
    pub series: &'a Vec<String>,
    pub link_x: &'a Option<crate::layer::CellRef>,
    pub link_y: &'a Option<crate::layer::CellRef>,
    pub marker: &'a Option<crate::layer::InsetMarker>,
    pub text_scale: &'a crate::layer::SubplotTextScale,
    pub anchor: &'a Option<crate::layer::InsetAnchor>,
    pub dock: &'a Option<crate::layer::TrackDock>,
}

/// Borrow every field of `value`.
pub fn subplot(value: &crate::layer::Subplot) -> SubplotFields<'_> {
    let crate::layer::Subplot {
        config,
        series,
        link_x,
        link_y,
        marker,
        text_scale,
        anchor,
        dock,
    } = value;
    SubplotFields {
        config,
        series,
        link_x,
        link_y,
        marker,
        text_scale,
        anchor,
        dock,
    }
}

/// Every field of [`crate::radial::RadialChart`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct RadialChartFields<'a> {
    pub decorations: &'a crate::DecorationLayout,
    pub chart_title: &'a Option<crate::config::ChartTitleOptions>,
    pub active_layer: &'a crate::LayerRef,
    pub annotations: &'a crate::AnnotationLayer,
    pub slices: &'a Vec<crate::radial::RadialSlice>,
    pub kind: &'a crate::radial::RadialKind,
    pub start_angle_degrees: &'a f32,
    pub split: &'a Option<crate::radial::RadialSplit>,
    pub style: &'a crate::radial::RadialStyle,
    pub labels: &'a crate::radial::RadialLabels,
    pub label_format: &'a crate::radial::RadialLabelFormat,
    pub label_decimals: &'a usize,
    pub value_suffix: &'a String,
    pub interaction: &'a crate::radial::RadialInteraction,
    pub font_family: &'a String,
    pub font_size: &'a f32,
    pub label_color: &'a Color,
    pub background: &'a Color,
    pub inner_label_fallback: &'a crate::radial::InnerLabelFallback,
    pub legend: &'a Option<crate::legend::Legend>,
}

/// Borrow every field of `value`.
pub fn radial_chart(value: &crate::radial::RadialChart) -> RadialChartFields<'_> {
    let crate::radial::RadialChart {
        decorations,
        chart_title,
        active_layer,
        annotations,
        slices,
        kind,
        start_angle_degrees,
        split,
        style,
        labels,
        label_format,
        label_decimals,
        value_suffix,
        interaction,
        font_family,
        font_size,
        label_color,
        background,
        inner_label_fallback,
        legend,
    } = value;
    RadialChartFields {
        decorations,
        chart_title,
        active_layer,
        annotations,
        slices,
        kind,
        start_angle_degrees,
        split,
        style,
        labels,
        label_format,
        label_decimals,
        value_suffix,
        interaction,
        font_family,
        font_size,
        label_color,
        background,
        inner_label_fallback,
        legend,
    }
}

/// Every field of [`crate::layer::OverlayLayer`], mutably borrowed.
#[derive(Debug)]
pub struct OverlayLayerFieldsMut<'a> {
    pub y_axis: &'a mut crate::config::AxisOptions,
    pub link_x: &'a mut bool,
    pub x_axis: &'a mut crate::config::AxisOptions,
    pub link_y: &'a mut bool,
    pub series: &'a mut Vec<String>,
    pub legend: &'a mut Option<crate::legend::Legend>,
}

/// Mutably borrow every field of `value`.
pub fn overlay_layer_mut(value: &mut crate::layer::OverlayLayer) -> OverlayLayerFieldsMut<'_> {
    let crate::layer::OverlayLayer {
        y_axis,
        link_x,
        x_axis,
        link_y,
        series,
        legend,
    } = value;
    OverlayLayerFieldsMut {
        y_axis,
        link_x,
        x_axis,
        link_y,
        series,
        legend,
    }
}

/// Every field of [`crate::layer::Subplot`], mutably borrowed.
#[derive(Debug)]
pub struct SubplotFieldsMut<'a> {
    pub config: &'a mut crate::config::Config,
    pub series: &'a mut Vec<String>,
    pub link_x: &'a mut Option<crate::layer::CellRef>,
    pub link_y: &'a mut Option<crate::layer::CellRef>,
    pub marker: &'a mut Option<crate::layer::InsetMarker>,
    pub text_scale: &'a mut crate::layer::SubplotTextScale,
    pub anchor: &'a mut Option<crate::layer::InsetAnchor>,
    pub dock: &'a mut Option<crate::layer::TrackDock>,
}

/// Mutably borrow every field of `value`.
pub fn subplot_mut(value: &mut crate::layer::Subplot) -> SubplotFieldsMut<'_> {
    let crate::layer::Subplot {
        config,
        series,
        link_x,
        link_y,
        marker,
        text_scale,
        anchor,
        dock,
    } = value;
    SubplotFieldsMut {
        config,
        series,
        link_x,
        link_y,
        marker,
        text_scale,
        anchor,
        dock,
    }
}

/// Every field of [`crate::layer::AnnotationLayer`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct AnnotationLayerFields<'a> {
    pub visible: &'a bool,
    pub items: &'a Vec<crate::annotation::Annotation>,
}

/// Borrow every field of `value`.
pub fn annotation_layer(value: &crate::layer::AnnotationLayer) -> AnnotationLayerFields<'_> {
    let crate::layer::AnnotationLayer { visible, items } = value;
    AnnotationLayerFields { visible, items }
}

/// Every field of [`crate::text::RichText`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct RichTextFields<'a> {
    pub segments: &'a Vec<crate::text::RichSegment>,
    pub color: &'a Color,
    pub font_size: &'a f32,
    pub font: &'a String,
    pub align: &'a crate::text::TextAlign,
    pub line_height_em: &'a Option<f32>,
}

/// Borrow every field of `value`.
pub fn rich_text(value: &crate::text::RichText) -> RichTextFields<'_> {
    let crate::text::RichText {
        segments,
        color,
        font_size,
        font,
        align,
        line_height_em,
    } = value;
    RichTextFields {
        segments,
        color,
        font_size,
        font,
        align,
        line_height_em,
    }
}

/// Every field of [`crate::radial::RadialStyle`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct RadialStyleFields<'a> {
    pub material: &'a Material,
    pub tilt_degrees: &'a f32,
    pub depth: &'a f32,
    pub bevel: &'a f32,
    pub gap_degrees: &'a f32,
    pub roughness: &'a f32,
    pub texture_strength: &'a f32,
    pub texture_scale: &'a f32,
    pub light: &'a [f32; 3],
    pub shadow: &'a bool,
    pub inner_corner: &'a f32,
    pub outer_corner: &'a f32,
    pub outline: &'a crate::radial::RadialOutline,
    pub hover_lift: &'a f32,
    pub hover_brightness: &'a f32,
    pub gloss: &'a f32,
    pub texture_angle_degrees: &'a f32,
    pub pattern: &'a Option<crate::FillPattern>,
}

/// Borrow every field of `value`.
pub fn radial_style(value: &crate::radial::RadialStyle) -> RadialStyleFields<'_> {
    let crate::radial::RadialStyle {
        material,
        tilt_degrees,
        depth,
        bevel,
        gap_degrees,
        roughness,
        texture_strength,
        texture_scale,
        light,
        shadow,
        inner_corner,
        outer_corner,
        outline,
        hover_lift,
        hover_brightness,
        gloss,
        texture_angle_degrees,
        pattern,
    } = value;
    RadialStyleFields {
        material,
        tilt_degrees,
        depth,
        bevel,
        gap_degrees,
        roughness,
        texture_strength,
        texture_scale,
        light,
        shadow,
        inner_corner,
        outer_corner,
        outline,
        hover_lift,
        hover_brightness,
        gloss,
        texture_angle_degrees,
        pattern,
    }
}

/// Every field of [`crate::radial::RadialSlice`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct RadialSliceFields<'a> {
    pub label: &'a String,
    pub value: &'a f64,
    pub color: &'a Color,
    pub explode: &'a f32,
    pub style: &'a Option<crate::radial::RadialStyle>,
    pub labels: &'a Option<crate::radial::RadialLabels>,
    pub label_format: &'a Option<crate::radial::RadialLabelFormat>,
    pub label_color: &'a Option<Color>,
    pub text: &'a Option<String>,
    pub text_generated: &'a bool,
    pub children: &'a Vec<crate::radial::RadialSlice>,
    pub visible: &'a bool,
}

/// Borrow every field of `value`.
pub fn radial_slice(value: &crate::radial::RadialSlice) -> RadialSliceFields<'_> {
    let crate::radial::RadialSlice {
        label,
        value,
        color,
        explode,
        style,
        labels,
        label_format,
        label_color,
        text,
        text_generated,
        children,
        visible,
    } = value;
    RadialSliceFields {
        label,
        value,
        color,
        explode,
        style,
        labels,
        label_format,
        label_color,
        text,
        text_generated,
        children,
        visible,
    }
}

/// Every field of [`crate::radial::RadialOutline`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct RadialOutlineFields<'a> {
    pub rim: &'a bool,
    pub separators: &'a bool,
    pub emphasis: &'a bool,
    pub width: &'a f32,
    pub color: &'a Color,
}

/// Borrow every field of `value`.
pub fn radial_outline(value: &crate::radial::RadialOutline) -> RadialOutlineFields<'_> {
    let crate::radial::RadialOutline {
        rim,
        separators,
        emphasis,
        width,
        color,
    } = value;
    RadialOutlineFields {
        rim,
        separators,
        emphasis,
        width,
        color,
    }
}

/// Every field of [`crate::radial::RadialInteraction`], borrowed.
#[derive(Clone, Copy, Debug)]
pub struct RadialInteractionFields<'a> {
    pub hovered: &'a Option<crate::radial::RadialTarget>,
    pub selected: &'a Option<crate::radial::RadialTarget>,
    pub hover_progress: &'a f32,
}

/// Borrow every field of `value`.
pub fn radial_interaction(value: &crate::radial::RadialInteraction) -> RadialInteractionFields<'_> {
    let crate::radial::RadialInteraction {
        hovered,
        selected,
        hover_progress,
    } = value;
    RadialInteractionFields {
        hovered,
        selected,
        hover_progress,
    }
}
