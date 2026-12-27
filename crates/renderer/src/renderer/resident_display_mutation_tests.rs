//! Tier 2 of #46: leaf mutations against [`ResidentDisplayKey`]. The key
//! names everything the cached series bodies are drawn from; a leaf whose
//! edit changes the bodies while the key still matches leaves the panel
//! showing bodies drawn for the previous state.
//!
//! For every leaf of the chart's `Config` and of each `SeriesConfig`, the
//! edit goes through `set_chart_state`, the view is refreshed as a host
//! would, and the panel is prepared. When the prepare draws the bodies
//! again, the key changed and the property holds. When it does not, the
//! frame is painted with the kept bodies, the cache is emptied, and the
//! same state is prepared and painted again with bodies drawn from it: the
//! two frames differ only in the bodies, so any difference is a key gap.
use super::*;
use crate::data_config::{
    BarOrientation, BoxSeries, CategoryBarSeries, ContourConfig, ContourLabelConfig,
    DataBarStyleConfig, DataErrorBarStyleConfig, DataLineStyleConfig, ErrorRef, FieldFillConfig,
    FillMode, LineFill, MatrixOrientation, MatrixRef, PointColorMap, PointSizeMap,
    RadarPolygonSeries, Shading, SizeScale, VectorColorMap, VectorComponents, VectorPivot,
    VectorScale, VectorStyle,
};
use crate::renderer::config_mutation::{Outcome, Tally, run};

const SIZE: (u32, u32) = (160, 120);
const RECT: Rect = Rect {
    x: 0,
    y: 0,
    width: SIZE.0,
    height: SIZE.1,
};
const GRID: usize = 6;

/// Valid replacements for string leaves: series ids, column ids of the same
/// length as the ones they replace, and a bundled font family other than
/// the default. The first is also the value a synthesized string takes.
const STRINGS: &[&str] = &[
    "line",
    "x",
    "a",
    "b",
    "u",
    "v",
    "m",
    "z1",
    "Dewdrop Pen",
    "rec_b",
];

fn add_columns(r: &mut Renderer) {
    let n = POINTS;
    let ramp = |scale: f32, offset: f32| {
        column(
            (0..n)
                .map(|i| offset + scale * i as f32 / (n - 1) as f32)
                .collect(),
        )
    };
    r.add_column("e", &ramp(0.04, 0.01)).unwrap();
    r.add_column("u", &wave(0.4, 0.08)).unwrap();
    r.add_column("v", &wave(1.9, 0.08)).unwrap();
    r.add_column("m", &ramp(1.0, 0.0)).unwrap();
    let axis = |len: usize| {
        column(
            (0..len)
                .map(|i| 0.05 + 0.9 * i as f32 / (len - 1) as f32)
                .collect(),
        )
    };
    r.add_column("gx", &axis(GRID)).unwrap();
    r.add_column("gy", &axis(GRID - 1)).unwrap();
    for i in 0..GRID {
        let values = (0..GRID - 1)
            .map(|j| ((i as f32 * 0.7 + j as f32 * 0.4).sin() * 0.5 + 0.5).clamp(0.0, 1.0))
            .collect();
        r.add_column(&format!("z{i}"), &column(values)).unwrap();
    }
    r.add_column("he", &axis(9)).unwrap();
    r.add_column(
        "hc",
        &column(vec![0.1, 0.3, 0.5, 0.2, 0.6, 0.4, 0.25, 0.15]),
    )
    .unwrap();
    // Category bars: the positions, then the two value columns as one batch.
    r.add_column("cpos", &column(vec![0.0, 1.0, 2.0])).unwrap();
    r.add_columns(&[
        (
            "cva",
            &column(vec![0.6, -0.4, 0.9]) as &dyn crate::ColumnSource,
        ),
        (
            "cvb",
            &column(vec![0.5, -0.3, 0.2]) as &dyn crate::ColumnSource,
        ),
    ])
    .unwrap();
    // Box plots: two records of three boxes and one outlier column.
    let field = |values: [f32; 3]| column(values.to_vec());
    for (id, shift) in [("rec_a", 0.0), ("rec_b", 0.1)] {
        let columns = [
            field([0.5 + shift, 0.6, 0.45]),
            field([0.3 + shift, 0.4, 0.3]),
            field([0.7 + shift, 0.8, 0.6]),
            field([0.1, 0.2, 0.1]),
            field([0.9, 1.0, 0.8]),
            field([0.55, 0.65, 0.5]),
            field([0.45, 0.55, 0.4]),
            field([0.55, 0.65, 0.5]),
        ];
        let names = [
            "median",
            "q1",
            "q3",
            "whisker_low",
            "whisker_high",
            "mean",
            "ci_low",
            "ci_high",
        ];
        let fields: [(&str, &dyn crate::ColumnSource); 8] =
            std::array::from_fn(|k| (names[k], &columns[k] as &dyn crate::ColumnSource));
        r.upsert_record(
            id,
            &crate::RecordSource {
                schema: crate::BOX_PLOT_RECORD,
                fields: &fields,
            },
        )
        .unwrap();
    }
    // Radar polygons: the category indices and two value columns.
    r.add_column("rcat", &column(vec![0.0, 1.0, 2.0, 3.0]))
        .unwrap();
    r.add_column("rva", &column(vec![0.9, 0.5, 0.7, 0.4]))
        .unwrap();
    r.add_column("rvb", &column(vec![0.3, 0.6, 0.2, 0.5]))
        .unwrap();
    // A triangle mesh (#210): four vertices, two triangles, a value each.
    r.add_column("tmx", &column(vec![0.1, 0.9, 0.9, 0.1]))
        .unwrap();
    r.add_column("tmy", &column(vec![0.1, 0.1, 0.9, 0.9]))
        .unwrap();
    r.add_column("tmv", &column(vec![0.1, 0.5, 0.9, 0.4]))
        .unwrap();
    r.upsert_triangles(
        "tmt",
        &crate::TriangleSource {
            indices: &vec![0u32, 1, 2, 0, 2, 3],
        },
    )
    .unwrap();
    r.upsert_ragged(
        "out_a",
        &crate::RaggedSource {
            values: &column(vec![0.05, 1.1, 1.2]),
            offsets: &column(vec![0.0, 1.0, 1.0, 3.0]),
        },
    )
    .unwrap();
}

fn chart_config() -> Config {
    let mut c = base_config();
    c.chart_area = ChartArea(RECT);
    c.chart_title.text = text("Bodies");
    c.chart_title.top_margin = 14.0;
    c.legend.content = text("all");
    for a in [&mut c.bottom_x, &mut c.left_y, &mut c.top_x, &mut c.right_y] {
        // Positive, so a logarithmic scale is a valid edit.
        a.min = 0.01;
        a.out_margin = 18.0;
        a.major_spacing = 0.5;
        a.label_style.font_size = 8.0;
    }
    let mut bar = crate::default::default_colorbar_options();
    bar.axis.min = 0.01;
    bar.axis.max = 1.0;
    bar.axis.major_spacing = 0.5;
    bar.thickness_px = 8.0;
    bar.axis.out_margin = 14.0;
    c.colorbar = Some(bar);
    c
}

/// The panel with the vector series moved to an overlay layer with its own
/// Y range: two panels, each with its own cached bodies.
fn overlay_config() -> Config {
    let mut c = chart_config();
    c.overlays.push(overlay(0.05, 1.5, "vec"));
    c.overlays[0].y_axis.out_margin = 18.0;
    c
}

/// The panel with the filled line and the error-bar line stacked as offset
/// spectra (`Config::line_offsets`): each member is a panel of its own with
/// its own cached bodies, drawn at its shift.
fn offset_config() -> Config {
    let mut c = chart_config();
    c.line_offsets = Some(
        crate::data_config::LineOffsets::new()
            .with_series(vec!["err".into(), "line".into()])
            .with_step_y(0.1)
            .with_step_x(0.05),
    );
    c
}

/// The panel in the upper half of a taller surface and a subplot in the
/// lower half drawing the histogram on its own axes.
fn subplot_config() -> (Config, (u32, u32)) {
    let mut c = chart_config();
    let mut chart = c.clone();
    chart.colorbar = None;
    chart.chart_area = ChartArea(Rect {
        x: 0,
        y: SIZE.1,
        width: SIZE.0,
        height: SIZE.1,
    });
    chart.chart_title.text = text("Below");
    chart.legend.visible = false;
    c.subplots
        .push(crate::Subplot::new(chart, &["hist"]).with_text_scale(Default::default()));
    (c, (SIZE.0, SIZE.1 * 2))
}

/// The panel with a categorical bottom axis whose line crosses the value
/// axis at zero, and stacked category bars over it.
fn category_config() -> Config {
    let mut c = chart_config();
    c.colorbar = None;
    c.bottom_x.categories = Some(
        vec![
            crate::config::Category::new("a", "A"),
            crate::config::Category::new("b", "B"),
            crate::config::Category::new("c", "C"),
        ]
        .into(),
    );
    c.bottom_x.cross_at = Some(0.0);
    c.left_y.min = -1.0;
    c.left_y.max = 2.0;
    c.set_bar_groups(Some(
        crate::data_config::BarGroups::new()
            .with_mode(crate::data_config::CategoryBarMode::Stacked)
            .with_direction(crate::data_config::CategoryBarDirection::Vertical)
            .with_group_width(0.8)
            .with_bar_gap(2.0),
    ));
    c
}

/// Two category bar series of one group: a Matte series with an outline
/// and rounded corners, and a flat one with a restyled, recoloured bar.
fn category_series() -> Vec<SeriesConfig> {
    use crate::data_config::{CategoryBarOverride, CategoryBarStyle, CategoryBarTarget};
    let bars = |id: &str, values: &str, color: Color, style: CategoryBarStyle| {
        declared(
            id,
            "cpos",
            values,
            DataRenderType::CategoryBars(
                CategoryBarSeries::new(color)
                    .with_style(style)
                    .with_labels(Default::default())
                    .with_label_format(Default::default()),
            ),
        )
    };
    let mut first = bars(
        "bars",
        "cva",
        Color::new(0.2, 0.4, 0.8, 1.0),
        CategoryBarStyle::new()
            .with_material(crate::Material::Matte)
            .with_corner_radius(4.0)
            .with_outline(true)
            .with_outline_width(1.5)
            .with_texture_strength(0.6),
    );
    let mut second = bars(
        "more",
        "cvb",
        Color::new(0.9, 0.5, 0.1, 1.0),
        CategoryBarStyle::default(),
    );
    let DataRenderType::CategoryBars(CategoryBarSeries { overrides, .. }) = &mut second.render_type
    else {
        unreachable!()
    };
    *overrides = Some(vec![
        CategoryBarOverride::new(CategoryBarTarget::new("c", "more"))
            .with_color(Some(Color::new(0.1, 0.7, 0.3, 1.0)))
            .with_style(Some(
                CategoryBarStyle::new()
                    .with_corner_radius(6.0)
                    .with_outline(true),
            )),
    ]);
    let DataRenderType::CategoryBars(CategoryBarSeries { labels, .. }) = &mut first.render_type
    else {
        unreachable!()
    };
    labels.text = vec!["0.6".into(), "-0.4".into(), "0.9".into()];
    vec![first, second]
}

/// The category panel with grouped boxes over it.
fn box_config() -> Config {
    let mut c = category_config();
    c.bottom_x.cross_at = None;
    c.left_y.min = -0.2;
    c.left_y.max = 1.4;
    c.set_bar_groups(Some(
        crate::data_config::BarGroups::new()
            .with_mode(crate::data_config::CategoryBarMode::Grouped)
            .with_direction(crate::data_config::CategoryBarDirection::Vertical)
            .with_group_width(0.8)
            .with_bar_gap(2.0),
    ));
    c
}

/// Two box plot series of one group: a notched Matte series with a mean,
/// outliers and an outline, and a flat one with a restyled, recoloured box.
fn box_series() -> Vec<SeriesConfig> {
    use crate::data_config::{BoxPlotOverride, BoxPlotStyle, BoxPlotTarget};
    let boxes = |id: &str, record: &str, color: Color, style: BoxPlotStyle| {
        declared(
            id,
            "cpos",
            record,
            DataRenderType::BoxPlot(
                BoxSeries::new(color)
                    .with_style(style)
                    .with_labels(Default::default()),
            ),
        )
    };
    let mut first = boxes(
        "boxes",
        "rec_a",
        Color::new(0.2, 0.4, 0.8, 1.0),
        BoxPlotStyle::new()
            .with_material(crate::Material::Matte)
            .with_notched(true)
            .with_show_mean(true)
            .with_corner_radius(2.0)
            .with_texture_strength(0.6),
    );
    let DataRenderType::BoxPlot(BoxSeries {
        outliers, labels, ..
    }) = &mut first.render_type
    else {
        unreachable!()
    };
    *outliers = Some("out_a".into());
    labels.text = vec!["0.5".into(), "0.6".into(), "0.45".into()];
    let mut second = boxes(
        "more",
        "rec_b",
        Color::new(0.9, 0.5, 0.1, 1.0),
        BoxPlotStyle::new().with_material(crate::Material::Flat),
    );
    let DataRenderType::BoxPlot(BoxSeries { overrides, .. }) = &mut second.render_type else {
        unreachable!()
    };
    *overrides = Some(vec![
        BoxPlotOverride::new(BoxPlotTarget::new("c", "more"))
            .with_color(Some(Color::new(0.1, 0.7, 0.3, 1.0)))
            .with_style(Some(
                BoxPlotStyle::new()
                    .with_corner_radius(3.0)
                    .with_show_outliers(false),
            )),
    ]);
    vec![first, second]
}

/// A polar panel whose angle axis holds four categories, with a polygon
/// grid, and two radar series over it.
fn radar_config() -> Config {
    let mut c = chart_config();
    c.colorbar = None;
    c.bottom_x.categories = Some(
        vec![
            crate::config::Category::new("a", "A"),
            crate::config::Category::new("b", "B"),
            crate::config::Category::new("c", "C"),
            crate::config::Category::new("d", "D"),
        ]
        .into(),
    );
    c.left_y.min = 0.0;
    c.left_y.max = 1.0;
    c.set_polar(Some(
        crate::PolarOptions::new()
            .with_zero_angle_degrees(90.0)
            .with_clockwise(true)
            .with_grid_shape(Some(crate::GridShape::Polygon)),
    ));
    c
}

/// A filled radar series with square markers and an outline-only one.
fn radar_series() -> Vec<SeriesConfig> {
    use crate::data_config::{RadarLabels, RadarMarker, RadarSeriesLabels, RadarSeriesStyle};
    let first = declared(
        "radar",
        "rcat",
        "rva",
        DataRenderType::Radar(
            RadarPolygonSeries::new(Color::new(0.8, 0.2, 0.1, 1.0))
                .with_style(
                    RadarSeriesStyle::new()
                        .with_line_width_px(Some(2.0))
                        .with_fill(None)
                        .with_marker(Some(RadarMarker::Square))
                        .with_marker_size_px(Some(6.0))
                        .with_fill_opacity(Some(0.4)),
                )
                .with_labels(
                    RadarSeriesLabels::new()
                        .with_placement(RadarLabels::Values)
                        .with_decimals(1)
                        .with_value_suffix(String::new())
                        .with_text(vec!["0.9".into(), "0.5".into(), "0.7".into(), "0.4".into()])
                        .with_offsets(vec![[1.0, -2.0]; 4]),
                ),
        ),
    );
    let second = declared(
        "more",
        "rcat",
        "rvb",
        DataRenderType::Radar(
            RadarPolygonSeries::new(Color::new(0.1, 0.3, 0.9, 1.0))
                .with_style(
                    RadarSeriesStyle::new()
                        .with_fill(Some(Color::new(0.0, 0.0, 0.0, 0.0)))
                        .with_marker(Some(RadarMarker::Circle)),
                )
                .with_labels(RadarSeriesLabels::default()),
        ),
    );
    vec![first, second]
}

/// A triangle mesh with a fill and contours (#210).
fn tri_mesh_series() -> Vec<SeriesConfig> {
    vec![declared(
        "mesh",
        "tmx",
        "tmy",
        DataRenderType::TriMesh(
            crate::TriMeshSeries::new(
                "tmt",
                crate::MeshValues::new("tmv", crate::MeshValueLocation::Vertices),
            )
            .with_fill(Some(
                crate::data_config::FieldFillConfig::new()
                    .with_mode(crate::data_config::FillMode::Continuous)
                    .with_shading(crate::data_config::Shading::Interpolated)
                    .with_opacity(0.9),
            ))
            .with_contour(Some(ContourConfig::new(
                vec![0.3, 0.6],
                line_style(Color::BLACK),
            ))),
        ),
    )]
}

/// A line under a Feynman diagram (#234): every leaf of the diagram (its
/// topology, positions, one unplaced vertex the layout places, labels, a
/// momentum arrow, its style and layout) is walked; the line keeps the
/// panel's bodies cached.
fn feynman_series() -> Vec<SeriesConfig> {
    use crate::{
        FeynmanSeries, FeynmanVertex, MomentumArrow, MomentumSide, ParticleLine, Propagator,
        VertexRole,
    };
    let text = |s: &str| crate::text::RichText::plain(s, Color::BLACK, 10.0, "");
    let vertex = |id: &str, role, at: Option<[f64; 2]>| {
        let mut v = FeynmanVertex::new(id, role);
        v.at = at;
        v
    };
    let mut diagram = FeynmanSeries::new()
        .with_vertices(vec![
            vertex("in", VertexRole::Incoming, Some([0.1, 0.5])),
            vertex("v1", VertexRole::Internal, None),
            vertex("v2", VertexRole::Internal, Some([0.7, 0.4])),
            vertex("out", VertexRole::Outgoing, Some([0.95, 0.5])),
        ])
        .with_propagators(vec![
            Propagator::new("p", "in", "v1", ParticleLine::Fermion),
            Propagator::new("g", "v1", "v2", ParticleLine::Photon),
            Propagator::new("q", "v2", "out", ParticleLine::Gluon),
        ]);
    diagram.vertices[1].label = Some(text("v"));
    diagram.propagators[1].label = Some(text("γ"));
    diagram.propagators[1].momentum = Some(
        MomentumArrow::new(text("k"))
            .with_side(MomentumSide::Right)
            .with_label_offset([1.0, 1.0]),
    );
    let mut feynman = declared("d", "", "", DataRenderType::Feynman(diagram));
    feynman.x_column = String::new();
    feynman.y_column = String::new();
    let mut list: Vec<SeriesConfig> = chart_series()
        .into_iter()
        .filter(|s| s.series_id == "line")
        .collect();
    list.push(feynman);
    list
}

/// A polar panel holding the panel's heatmap and its contours (#208).
fn polar_field_config() -> Config {
    let mut c = chart_config();
    c.set_polar(Some(
        crate::PolarOptions::new()
            .with_zero_angle_degrees(90.0)
            .with_clockwise(true)
            .with_inner_radius_fraction(0.1),
    ));
    c
}

/// The panel's heatmap and contour series alone.
fn polar_field_series() -> Vec<SeriesConfig> {
    chart_series()
        .into_iter()
        .filter(|s| s.series_id == "field")
        .collect()
}

fn line_style(color: Color) -> DataLineStyleConfig {
    DataLineStyleConfig::new()
        .with_line_style(LineStylePreset::Dash)
        .with_line_color(color)
        .with_line_width(2.0)
        .with_fill(None)
        .with_fill_color(None)
        .with_interpolation(crate::data_config::LineInterpolation::Linear)
}

fn scatter_style() -> DataScatterStyleConfig {
    DataScatterStyleConfig::new()
        .with_point_color(Color::new(0.1, 0.3, 0.9, 0.8))
        .with_point_shape(crate::ScatterShape::Circle)
        .with_point_size(5.0)
        .with_point_style_table(None)
        .with_point_style_index_column(None)
        .with_point_style_overrides(None)
        .with_point_color_map(None)
        .with_point_size_map(None)
}

fn matrix() -> MatrixRef {
    MatrixRef::new(
        (0..GRID).map(|i| format!("z{i}")).collect(),
        MatrixOrientation::ColumnsAreX,
    )
}

fn declared(id: &str, x: &str, y: &str, render_type: DataRenderType) -> SeriesConfig {
    SeriesConfig::new(id, x, y, render_type)
}

/// One panel drawing every resident body kind: a filled dashed line, an
/// error-bar series with mapped point colour and size, a histogram, a
/// labelled filled contour and a colour-mapped, data-scaled point vector.
fn chart_series() -> Vec<SeriesConfig> {
    let mut line = line_style(Color::new(0.8, 0.2, 0.1, 1.0));
    line.fill = Some(LineFill::ToBaseline(0.2));
    line.fill_color = Some(Color::new(0.8, 0.2, 0.1, 0.3));
    let mut scatter = scatter_style();
    scatter.point_color_map = Some(PointColorMap::new("m"));
    scatter.point_size_map =
        Some(PointSizeMap::new("m", 0.0, 1.0, 2.0, 7.0).with_scale(SizeScale::Area));
    let contour = ContourConfig::new(vec![0.3, 0.6], line_style(Color::BLACK)).with_labels(Some(
        ContourLabelConfig::new()
            .with_visible(true)
            .with_font_size(9.0)
            .with_color(Color::BLACK)
            .with_format(crate::format::LabelFormat::Decimal)
            .with_significant_digits(2)
            .with_spacing_px(40.0)
            .with_anchors(Vec::new())
            .with_bg_color(Some(Color::new(1.0, 1.0, 0.8, 1.0)))
            .with_bg_padding_px(1.0),
    ));
    vec![
        declared(
            "line",
            "x",
            "a",
            DataRenderType::Xy(crate::data_config::XySeries::line(line)),
        ),
        declared(
            "err",
            "x",
            "c",
            DataRenderType::Xy(
                crate::data_config::XySeries::new(
                    Some(scatter),
                    Some(line_style(Color::new(0.1, 0.6, 0.2, 1.0))),
                )
                .with_errors(Some(crate::data_config::ErrorBars::new(
                    Some(ErrorRef::Symmetric { column: "e".into() }),
                    Some(ErrorRef::Asymmetric {
                        lower: "e".into(),
                        upper: "m".into(),
                    }),
                    DataErrorBarStyleConfig::new()
                        .with_error_bar_color(Color::new(0.3, 0.3, 0.3, 1.0))
                        .with_error_bar_width(1.0)
                        .with_error_bar_cap_size(3.0)
                        .with_cap_width(1.0)
                        .with_error_bar_style_table(None)
                        .with_error_bar_style_index_column(None)
                        .with_error_bar_style_overrides(None),
                ))),
            ),
        ),
        declared(
            "hist",
            "he",
            "hc",
            DataRenderType::Histogram(
                HistogramSeries::new().with_bar(
                    DataBarStyleConfig::new()
                        .with_fill_color(Color::new(0.5, 0.5, 0.9, 0.4))
                        .with_border_color(Color::BLACK)
                        .with_border_width(1.0)
                        .with_baseline(0.0)
                        .with_gap_px(1.0)
                        .with_width_ratio(0.8)
                        .with_orientation(BarOrientation::Vertical)
                        .with_bar_style_overrides(None),
                ),
            ),
        ),
        declared(
            "field",
            "gx",
            "gy",
            DataRenderType::Field(
                crate::data_config::FieldSeries::new(matrix())
                    .with_fill(Some(
                        FieldFillConfig::new()
                            .with_mode(FillMode::Continuous)
                            .with_shading(Shading::Flat)
                            .with_opacity(0.5),
                    ))
                    .with_contour(Some(contour)),
            ),
        ),
        declared(
            "vec",
            "x",
            "b",
            DataRenderType::Vector(
                VectorSeries::new(VectorComponents::Points {
                    u: "u".into(),
                    v: "v".into(),
                    w: None,
                })
                .with_style(
                    VectorStyle::new()
                        .with_color(Color::new(0.6, 0.1, 0.6, 1.0))
                        .with_width_px(1.5)
                        .with_scale(VectorScale::Data { factor: 1.0 })
                        .with_pivot(VectorPivot::Tail)
                        .with_head_length_px(4.0)
                        .with_head_width_px(4.0)
                        .with_min_length_px(0.0)
                        .with_color_map(Some(VectorColorMap::Column("m".into())))
                        .with_auto_scale(false),
                ),
            ),
        ),
    ]
}

/// Make the bundled handwritten face resolvable by family name, so a
/// `label_font` edit to "Dewdrop Pen" draws different glyphs on every host.
/// Other tests register the same bytes; registration is idempotent.
fn register_dewdrop_pen() {
    crate::text_render::register_font_bytes(
        include_bytes!("../../fonts/DewdropPen-Regular.otf").to_vec(),
    )
    .unwrap();
}

/// A renderer holding the chart, one view and the panel's bodies drawn.
struct Panel {
    r: Renderer,
    id: ChartId,
    view: ChartView,
    /// The view's panel rectangle (the parent chart's area).
    rect: Rect,
    /// The painted target, holding every panel of the document.
    size: (u32, u32),
}

impl Panel {
    fn new(config: &Config, series: &[SeriesConfig], size: (u32, u32)) -> Self {
        let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
        add_columns(&mut r);
        let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
        let rect = config.chart_area.0;
        let view = r
            .create_chart_view(&Chart::new(config.clone()), rect, crate::ViewOptions::new())
            .unwrap();
        let mut panel = Self {
            r,
            id,
            view,
            rect,
            size,
        };
        panel.prepare();
        assert!(
            panel.serials().iter().all(Option::is_some),
            "every baseline panel caches its bodies"
        );
        panel
    }

    /// The draw serial of each panel's cached bodies, base panel first.
    fn serials(&self) -> Vec<Option<u64>> {
        std::iter::once(&self.view)
            .chain(&self.view.overlay_views)
            .map(|view| self.r.resident_display_serial(view))
            .collect()
    }

    fn refresh(&mut self) {
        let config = self.r.chart_config(self.id).unwrap().clone();
        self.r
            .refresh_axis(
                &mut self.view,
                &Chart::new(config),
                self.rect,
                crate::AxisRefresh::new(),
            )
            .unwrap();
    }

    fn prepare(&mut self) -> PreparedFrame {
        prepare(&mut self.r, self.id, &mut self.view)
    }

    fn try_prepare(&mut self) -> Option<PreparedFrame> {
        self.r
            .prepare_registered(&mut [RegisteredChartDrawItem {
                chart_id: self.id,
                view: &mut self.view,
            }])
            .ok()
    }

    fn paint(&self, frame: &PreparedFrame) -> Vec<u8> {
        try_paint(&self.r, frame, 1, self.size).unwrap()
    }

    /// Apply `config` and `series`, report whether the kept bodies still
    /// match bodies drawn from the new state, and restore the baseline.
    fn check(
        &mut self,
        config: Config,
        series: Vec<SeriesConfig>,
        baseline: (&Config, &[SeriesConfig]),
    ) -> Outcome {
        if self.r.set_chart_state(self.id, config, series).is_err() {
            return Outcome::Rejected;
        }
        let outcome = self.compare();
        self.restore(baseline.0, baseline.1);
        outcome
    }

    fn compare(&mut self) -> Outcome {
        let drawn = self.serials();
        // A refresh or prepare that fails is the renderer rejecting the
        // edited state (validation that runs at draw time).
        let config = self.r.chart_config(self.id).unwrap().clone();
        if self
            .r
            .refresh_axis(
                &mut self.view,
                &Chart::new(config),
                self.rect,
                crate::AxisRefresh::new(),
            )
            .is_err()
        {
            return Outcome::Rejected;
        }
        let Some(kept) = self.try_prepare() else {
            return Outcome::Rejected;
        };
        let now = self.serials();
        let kept_panels: Vec<usize> = (0..drawn.len().min(now.len()))
            .filter(|&i| now[i].is_some() && now[i] == drawn[i])
            .collect();
        if drawn.len() == now.len() && kept_panels.is_empty() {
            // Every panel's key changed and its bodies were drawn again.
            return Outcome::Held;
        }
        let cached = kept
            .items
            .iter()
            .any(|item| item.resident_display.is_some());
        let stale = self.paint(&kept);
        drop(kept);
        self.r.resident_displays.clear();
        let fresh = self.prepare();
        let redrawn = self.paint(&fresh);
        if stale == redrawn {
            Outcome::Held
        } else {
            Outcome::Gap(format!(
                "the key of panel(s) {kept_panels:?} matched (bodies kept, cache {}), and \
                 the kept bodies differ from bodies drawn for the edited state in {} bytes",
                if cached { "in use" } else { "absent" },
                stale.iter().zip(&redrawn).filter(|(a, b)| a != b).count()
            ))
        }
    }

    fn restore(&mut self, config: &Config, series: &[SeriesConfig]) {
        self.r
            .set_chart_state(self.id, config.clone(), series.to_vec())
            .unwrap();
        self.refresh();
        // Whatever the edit left in the cache, the next edit starts from
        // bodies drawn for the baseline.
        self.r.resident_displays.clear();
        self.prepare();
    }
}

fn run_suite(name: &str, config: Config, series: Vec<SeriesConfig>, size: (u32, u32)) -> Tally {
    let mut panel = Panel::new(&config, &series, size);
    let mut tally = run(&format!("{name} config: "), &config, STRINGS, |_, next| {
        panel.check(next, series.clone(), (&config, &series))
    });
    eprintln!("{}", tally.summary(&format!("resident/{name} config")));
    for index in 0..series.len() {
        // A fresh renderer per series: one renderer that has built every
        // family's pipelines for the leaves before (each render type
        // variant builds its own) lost WARP's device when the heat map
        // series built its cell style pipeline. Every leaf still runs.
        panel = Panel::new(&config, &series, size);
        let part = run(
            &format!("{name} series[{index}] ({}): ", series[index].series_id),
            &series[index],
            STRINGS,
            |_, next| {
                let mut list = series.clone();
                list[index] = next;
                panel.check(config.clone(), list, (&config, &series))
            },
        );
        eprintln!(
            "{}",
            part.summary(&format!("resident/{name} series[{index}]"))
        );
        tally.absorb(part);
    }
    tally
}

#[test]
fn every_leaf_that_changes_the_resident_bodies_changes_the_key() {
    let _fonts = font_lock();
    register_dewdrop_pen();
    let mut tally = run_suite("panel", chart_config(), chart_series(), SIZE);
    tally.absorb(run_suite("overlay", overlay_config(), chart_series(), SIZE));
    tally.absorb(run_suite("offsets", offset_config(), chart_series(), SIZE));
    let (config, size) = subplot_config();
    tally.absorb(run_suite("subplot", config, chart_series(), size));
    tally.absorb(run_suite(
        "category",
        category_config(),
        category_series(),
        SIZE,
    ));
    tally.absorb(run_suite("box", box_config(), box_series(), SIZE));
    tally.absorb(run_suite("radar", radar_config(), radar_series(), SIZE));
    tally.absorb(run_suite(
        "tri_mesh",
        chart_config(),
        tri_mesh_series(),
        SIZE,
    ));
    tally.absorb(run_suite("feynman", chart_config(), feynman_series(), SIZE));
    tally.absorb(run_suite(
        "polar_field",
        polar_field_config(),
        polar_field_series(),
        SIZE,
    ));
    eprintln!("{}", tally.summary("resident (all)"));
    eprintln!("skipped:\n{}", tally.skipped.join("\n"));
    // Release the font lock before the verdict, so a confirmed gap fails
    // this test alone instead of poisoning the lock for every later test.
    drop(_fonts);
    assert!(
        tally.gaps.is_empty(),
        "{} leaves change the cached series bodies without changing ResidentDisplayKey:\n{}",
        tally.gaps.len(),
        tally.gaps.join("\n")
    );
}

/// #442: the key holds the category lists as shared storage. A document
/// edit that keeps the list (the same `Arc`) and one that brings an equal
/// copy keep the cached bodies and paint the same frame byte for byte, at
/// display scale 1 and 2; a list whose ids change draws the bodies again.
#[test]
fn a_shared_or_copied_category_list_keeps_the_bodies_and_the_frame() {
    let _fonts = font_lock();
    for scale in [1u32, 2] {
        let surface = (SIZE.0 * scale, SIZE.1 * scale);
        let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
        add_columns(&mut r);
        let id = r
            .register_chart(category_config(), category_series())
            .unwrap();
        r.set_chart_display(id, Some(surface)).unwrap();
        let (placed, rect, display_scale) = r.chart_display_config(id).unwrap();
        let placed = placed.into_owned();
        let mut view = r
            .create_chart_view(
                &Chart::new(placed),
                rect,
                crate::ViewOptions::new().with_display_scale(display_scale),
            )
            .unwrap();
        let frame = prepare(&mut r, id, &mut view);
        let first = try_paint(&r, &frame, 1, surface).unwrap();
        drop(frame);
        let drawn = r.resident_display_serial(&view);
        assert!(drawn.is_some(), "{scale}x: the bodies are cached");
        let stored = r.chart_config(id).unwrap().clone();
        let shared = stored.bottom_x.categories.clone().unwrap();
        let copied: std::sync::Arc<[crate::config::Category]> = shared.to_vec().into();
        assert!(!std::sync::Arc::ptr_eq(&shared, &copied));
        for (name, categories) in [("shared", shared.clone()), ("copied", copied)] {
            let mut config = stored.clone();
            config.bottom_x.categories = Some(categories);
            r.set_chart_config(id, config).unwrap();
            let frame = prepare(&mut r, id, &mut view);
            assert_eq!(
                r.resident_display_serial(&view),
                drawn,
                "{scale}x {name}: the bodies were drawn again"
            );
            assert!(
                try_paint(&r, &frame, 1, surface).unwrap() == first,
                "{scale}x {name}: the frame changed"
            );
        }
        // The override names category "c" by id: moving it to the first
        // slot moves the restyled bar there.
        let mut config = stored.clone();
        let mut moved = shared.to_vec();
        moved.swap(0, 2);
        config.bottom_x.categories = Some(moved.into());
        r.set_chart_config(id, config).unwrap();
        let frame = prepare(&mut r, id, &mut view);
        assert_ne!(
            r.resident_display_serial(&view),
            drawn,
            "{scale}x: a changed list draws the bodies again"
        );
        assert!(try_paint(&r, &frame, 1, surface).unwrap() != first);
    }
}

// The fit-token mutations reuse this panel's columns and series.
#[path = "fit_mutation_tests.rs"]
mod fit;
