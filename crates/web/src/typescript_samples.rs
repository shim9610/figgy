//! Real outputs the TypeScript declarations are held to (#499).
//!
//! `figgy-types.d.ts` is written by hand. This test renders values the
//! wrapper and the model write — the default config, the config of every
//! series family, the series of every builder, every released document
//! read and saved again, themes, rich text, validation reports, document
//! conversions, picks, layouts and render warnings — as typed constants in
//! `tests/types/samples.ts`, and fails when the file differs from what the
//! current source writes. `tests/typescript.test.mjs` type-checks that file
//! (and `figgy-chart.d.ts`) with `tsc --strict`, so a field the
//! declarations miss, misname or mistype fails there. Run with
//! `FIGGY_BLESS_TYPES=1` to rewrite the samples after a change.

use renderer::{Config, SeriesConfig};
use serde_json::{Value, json};

const RELEASED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../renderer/tests/fixtures/released"
);
const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/types/samples.ts");

/// A value as `T` read it and saved it: what a host gets back.
fn saved<T: serde::Serialize + serde::de::DeserializeOwned>(value: Value) -> Value {
    let read: T = serde_json::from_value(value).expect("the sample reads");
    serde_json::to_value(read).expect("the sample saves")
}

fn text(value: &str) -> Value {
    serde_json::from_str(value).expect("JSON")
}

/// One series of every builder (#357 families), with a label.
fn every_series() -> Vec<SeriesConfig> {
    use renderer::data_config::{GridLayout, MatrixOrientation, MatrixRef};
    use renderer::{Color, ImageChannel};
    let matrix = || {
        MatrixRef::new(
            vec!["m0".into(), "m1".into()],
            MatrixOrientation::ColumnsAreX,
        )
        .with_grid_layout(GridLayout::Edges)
    };
    vec![
        SeriesConfig::line("line", "x", "y").label("Line $x^2$"),
        SeriesConfig::scatter("scatter", "x", "y").y_errors("e"),
        SeriesConfig::scatter_line("scatter_line", "x", "y").x_errors("e"),
        SeriesConfig::stem("stem", "x", "y"),
        SeriesConfig::histogram("histogram", "edges", "counts"),
        SeriesConfig::heatmap("heatmap", "hx", "hy", matrix()),
        SeriesConfig::contours("contours", "hx", "hy", matrix(), vec![0.5, 1.0]),
        SeriesConfig::hexbin("hexbin", "hx", "hy", matrix()),
        SeriesConfig::rgb_image("image", "hx", "hy", matrix(), matrix(), matrix()),
        SeriesConfig::channel_image(
            "channels",
            "hx",
            "hy",
            vec![
                ImageChannel::new(matrix(), Color::from_rgb8(0, 0, 255), [100.0, 3000.0])
                    .with_name("DAPI")
                    .with_gamma(0.8),
                ImageChannel::new(matrix(), Color::from_rgb8(0, 255, 0), [80.0, 1500.0])
                    .with_visible(false),
            ],
        ),
        SeriesConfig::vectors("vectors", "x", "y", "u", "v"),
        SeriesConfig::streamlines("streamlines", "x", "y"),
        SeriesConfig::category_bars("bars", "positions", "values"),
        SeriesConfig::box_plot("boxes", "positions", "records"),
        SeriesConfig::range_bars("ranges", "positions", "start", "end"),
        SeriesConfig::timeline_bars("timeline", "positions", "start", "end").with_progress("p"),
        SeriesConfig::range_links("links", "timeline", [(0, 1)]),
        SeriesConfig::of_kind(
            "ribbon",
            "",
            "",
            renderer::DataRenderType::Ribbon(
                renderer::RibbonSeries::new(
                    renderer::RibbonEnd::new(
                        "s0",
                        Some("s1".into()),
                        renderer::RibbonLane::Fixed(0.0),
                    ),
                    renderer::RibbonEnd::new(
                        "t0",
                        Some("t1".into()),
                        renderer::RibbonLane::Column("lane".into()),
                    )
                    .with_segment(Some("seg".into())),
                    renderer::RibbonMode::Band,
                    renderer::Color::BLACK,
                )
                .with_outline(Some(renderer::RibbonOutline::new(
                    renderer::Color::WHITE,
                    1.0,
                )))
                .with_curvature(Some(0.5))
                .with_arc_side(renderer::ArcSide::Negative)
                .with_weight(Some("w".into())),
            ),
        ),
        SeriesConfig::of_kind(
            "edges",
            "from",
            "to",
            renderer::DataRenderType::Edges(
                renderer::EdgeSeries::new("scatter", renderer::Color::BLACK, 1.5)
                    .with_head(renderer::EdgeHead::Arrow)
                    .with_bend(0.25)
                    .with_color_map(Some(renderer::data_config::PointColorMap::new("score")))
                    .with_width_map(Some(renderer::data_config::PointSizeMap::new(
                        "weight", 0.0, 1.0, 0.5, 4.0,
                    ))),
            ),
        ),
        SeriesConfig::radar("radar", "categories", "values"),
        SeriesConfig::ternary("ternary", "a", "b", "c"),
        SeriesConfig::parallel("parallel", ["p0", "p1", "p2"]),
        SeriesConfig::monotonic_line("monotonic", "daq", 0),
        SeriesConfig::molecule("molecule", "ax", "ay", "az", "el").with_render_type(
            renderer::DataRenderType::Molecule(
                renderer::MoleculeSeries::new("el")
                    .with_radius(Some("r".into()))
                    .with_chain(Some("chain".into()))
                    .with_bonds(Some(
                        renderer::MoleculeBonds::new("from", "to").with_order(Some("order".into())),
                    ))
                    .with_style(Some(
                        renderer::MoleculeStyle::new()
                            .with_representation(renderer::MoleculeRepresentation::Licorice)
                            .with_color(renderer::MoleculeColor::Chain),
                    )),
            ),
        ),
        SeriesConfig::cartoon("cartoon", "cx", "cy", "cz", "ss").with_render_type(
            renderer::DataRenderType::Cartoon(
                renderer::CartoonSeries::new("ss")
                    .with_chain(Some("chain".into()))
                    .with_style(Some(
                        renderer::CartoonStyle::new()
                            .with_helix(renderer::CartoonHelix::Cylinder)
                            .with_color(renderer::CartoonColor::Chain),
                    )),
            ),
        ),
    ]
}

/// Series given as documents: the families whose builders take records.
fn document_series() -> Vec<Value> {
    let label = |text: &str| {
        serde_json::to_value(renderer::text::RichText::plain(
            text,
            renderer::Color::BLACK,
            14.0,
            "",
        ))
        .unwrap()
    };
    vec![
        json!({
            "series_id": "levels",
            "label": null,
            "x_column": "",
            "y_column": "",
            "render_type": {"EnergyLevels": {
                "levels": [
                    {"id": "a", "column": "S", "energy": 0, "label": label("ground")},
                    {"id": "b", "column": "P", "energy": 3, "label_offset": [4.0, -2.0]}
                ],
                "transitions": [{"id": "t", "lower": "a", "upper": "b", "label": label("589 nm"), "width_px": 2.5}],
                "limits": [{"id": "ion", "energy": 5, "label": label("limit")}],
                "bands": [{"id": "pb", "column": "P", "first": "b", "last": "b"}]
            }}
        }),
        // A tree with every option (#646, #664).
        json!({
            "series_id": "tree",
            "x_column": "distance",
            "y_column": "nodes",
            "render_type": {"Tree": {
                "line": {"line_style": "Solid", "line_color": {"r": 0.1, "g": 0.1, "b": 0.1, "a": 1.0}, "line_width": 1.5},
                "shape": "Slanted",
                "depth": "Topology",
                "depth_axis": "Y",
                "align_tips": true,
                "nodes": {"on": "Internal", "radius_px": 3.0, "color": {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0}},
                "collapsed": [4],
                "wedge_color": {"r": 0.2, "g": 0.4, "b": 0.8, "a": 0.4},
                "node_colors": {"table": [{"r": 1.0, "g": 0.0, "b": 0.0, "a": 1.0}], "column": "clade"},
                "tip_leaders": {"line_style": "Dash", "line_color": {"r": 0.5, "g": 0.5, "b": 0.5, "a": 1.0}, "line_width": 0.5}
            }}
        }),
        // A tile matrix with every glyph shape (#648).
        json!({
            "series_id": "tiles",
            "x_column": "sample",
            "y_column": "gene",
            "render_type": {"TileMatrix": {
                "glyphs": [
                    {"name": "Amplification", "shape": "Rect", "bounds": [0.0, 0.0, 1.0, 1.0], "color": {"r": 0.78, "g": 0.12, "b": 0.12, "a": 1.0},
                     "outline": {"color": {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0}, "width": 1.0}},
                    {"name": "Dot", "shape": {"Marker": "Circle"}, "bounds": [0.25, 0.25, 0.75, 0.75], "color": {"r": 0.1, "g": 0.4, "b": 0.1, "a": 1.0}},
                    {"name": "A", "shape": {"Letter": "A"}, "bounds": [0.0, 0.0, 1.0, 1.0], "color": {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0}}
                ],
                "glyph_column": "glyph",
                "color_map": {"column": "score"},
                "size_map": {"column": "frac", "domain_min": 0.0, "domain_max": 1.0, "min_fraction": 0.2, "max_fraction": 1.0},
                "background": {"r": 0.87, "g": 0.87, "b": 0.87, "a": 1.0},
                "cell_gap": [1.5, 3.0],
                "letter_min_px": 6.0
            }}
        }),
        // A scatter on a genomic x axis with linked-selection rows (#645, #651).
        json!({
            "series_id": "genomic_snps",
            "x_column": "pos",
            "y_column": "logp",
            "x_segment_column": "chr",
            "highlight_rows": "picked",
            "render_type": {"Scatter": {"scatter": {"point_color": {"r": 0.1, "g": 0.1, "b": 0.1, "a": 1.0}, "point_shape": "Circle", "point_size": 4.0}}}
        }),
        // Markers drawn in a row set's order (#1040).
        json!({
            "series_id": "ordered_points",
            "x_column": "x",
            "y_column": "y",
            "draw_order": "by_value",
            "render_type": {"Scatter": {"scatter": {"point_color": {"r": 0.1, "g": 0.1, "b": 0.1, "a": 1.0}, "point_shape": "Circle", "point_size": 4.0}}}
        }),
    ]
}

/// An annotation of every kind.
fn annotations() -> Vec<Value> {
    let text = serde_json::to_value(renderer::text::RichText::plain(
        "note",
        renderer::Color::BLACK,
        12.0,
        "",
    ))
    .unwrap();
    let mut config = renderer::default::default_config();
    config.annotations.add_corner_note(
        serde_json::from_value(text.clone()).unwrap(),
        renderer::NoteAlign::TopLeft,
    );
    let mut items: Vec<Value> = config
        .annotations
        .items
        .iter()
        .map(|item| serde_json::to_value(item).unwrap())
        .collect();
    let ratio = |x: f64, y: f64| json!({"Ratio": {"x": x, "y": y}});
    for kind in [
        json!({"Arrow": {"from": ratio(0.1, 0.1), "to": ratio(0.5, 0.5), "style": {}, "text": text}}),
        json!({"Rect": {"from": ratio(0.1, 0.1), "to": ratio(0.5, 0.5), "style": {}}}),
        json!({"Ellipse": {"from": ratio(0.1, 0.1), "to": ratio(0.5, 0.5), "style": {}}}),
        json!({"Polygon": {"vertices": [ratio(0.1, 0.1), ratio(0.5, 0.1), ratio(0.3, 0.4)], "style": {}}}),
    ] {
        items.push(json!({"id": "a", "kind": kind}));
    }
    items
        .into_iter()
        .filter_map(|item| {
            serde_json::from_value::<renderer::Annotation>(item)
                .ok()
                .map(|item| serde_json::to_value(item).unwrap())
        })
        .collect()
}

/// Every sample: a name, its TypeScript type and the value.
fn samples() -> Vec<(String, &'static str, Value)> {
    fn to_value(v: &impl serde::Serialize) -> Value {
        serde_json::to_value(v).expect("sample json")
    }
    let mut out: Vec<(String, &'static str, Value)> = Vec::new();
    let mut push = |name: String, ty: &'static str, value: Value| out.push((name, ty, value));

    push(
        "default_config".into(),
        "FiggyConfig",
        text(&crate::default_config_json().unwrap()),
    );
    // A 3D chart with every lighting effect (#564).
    {
        use renderer::view3d::{AmbientOcclusion, DepthCue, Outline3d};
        let mut lit = renderer::default::default_config();
        lit.set_view_3d(Some(
            renderer::View3d::new()
                .with_depth_cue(Some(
                    DepthCue::new().with_color(Some(renderer::Color::rgb(0.95, 0.95, 1.0))),
                ))
                .with_outline(Some(Outline3d::new()))
                .with_ambient_occlusion(Some(AmbientOcclusion::new())),
        ));
        push(
            "config_3d_lighting".into(),
            "FiggyConfig",
            serde_json::to_value(&lit).unwrap(),
        );
    }
    // A genomic x axis with every option (#645, #668, #670).
    {
        let mut genomic = text(&crate::default_config_json().unwrap());
        genomic["bottom_x"]["genomic"] = json!({
            "segments": [{"name": "chr1", "length": 248956422.0}, {"name": "chr2", "length": 242193529.0}],
            "order": [1, 0],
            "gap_fraction": 0.004,
            "rows": [{"name": "A", "segments": [0]}, {"name": "B", "segments": [1]}],
            "compress": {"keep": [{"segment": 0, "start": 1000.0, "end": 5000.0}], "squeezed_fraction": 0.1},
            "row_scale": "Fill"
        });
        push(
            "config_genomic_axis".into(),
            "FiggyConfig",
            saved::<Config>(genomic),
        );
    }
    // A dimmed selection look (#1040).
    {
        let mut dim = renderer::default::default_config();
        dim.picked_data = Some(
            renderer::config::DataSelectionsConfig::new()
                .with_rows_look(renderer::config::RowsLook::Dim { opacity: 0.25 }),
        );
        push(
            "config_rows_look_dim".into(),
            "FiggyConfig",
            serde_json::to_value(&dim).unwrap(),
        );
    }
    let mut series = every_series();
    // Fill patterns (#790): a patterned bar series, a box series with a
    // coloured pattern, and a legend whose swatch draws the pattern.
    {
        use renderer::{DataRenderType, FillPattern, FillPatternKind};
        let mut bars = SeriesConfig::category_bars("patterned_bars", "positions", "values");
        let mut boxes = SeriesConfig::box_plot("patterned_boxes", "positions", "records");
        if let DataRenderType::CategoryBars(b) = &mut bars.render_type {
            b.style.pattern = Some(FillPattern::new(FillPatternKind::DiagonalCross));
        }
        if let DataRenderType::BoxPlot(b) = &mut boxes.render_type {
            b.style.pattern = Some(
                FillPattern::new(FillPatternKind::Dots)
                    .with_spacing(6.0)
                    .with_color(Some(renderer::Color::BLACK)),
            );
        }
        let mut legend = renderer::default::default_config();
        legend.legend.content.segments.clear();
        renderer::config::append_legend_entry(
            &mut legend.legend.content,
            renderer::config::series_symbol_segments(&bars, None),
            "patterned",
        );
        push(
            "config_patterned_legend".into(),
            "FiggyConfig",
            serde_json::to_value(&legend).unwrap(),
        );
        series.push(bars);
        series.push(boxes);
    }
    for (index, item) in document_series().into_iter().enumerate() {
        series.push(serde_json::from_value(item).unwrap_or_else(|e| panic!("series {index}: {e}")));
    }
    for item in &series {
        let id = item.series_id.clone();
        push(
            format!("series_{id}"),
            "FiggySeriesConfig",
            serde_json::to_value(item).unwrap(),
        );
        let one = serde_json::to_string(std::slice::from_ref(item)).unwrap();
        push(
            format!("config_for_{id}"),
            "FiggyConfig",
            text(&crate::default_config_for_series_json(&one).unwrap()),
        );
    }

    let mut files: Vec<_> = std::fs::read_dir(RELEASED)
        .expect("the released fixtures")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".json"))
        .collect();
    files.sort();
    for file in &files {
        let value = text(&std::fs::read_to_string(format!("{RELEASED}/{file}")).unwrap());
        let name = file.trim_end_matches(".json").replace(['-', '.'], "_");
        let (ty, saved) = if file.contains("-config-") {
            ("FiggyConfig", saved::<Config>(value))
        } else if file.contains("-series-") {
            ("FiggySeriesConfig[]", saved::<Vec<SeriesConfig>>(value))
        } else if file.contains("-draw-styles") {
            (
                "FiggyDrawStyle[]",
                saved::<Vec<renderer::config::DrawStyle>>(value),
            )
        } else if file.contains("-radial-") {
            ("FiggyRadialDocument", saved::<renderer::RadialChart>(value))
        } else {
            let converted = match file {
                f if f.contains("-categorical-") => crate::convert_document_json::<
                    renderer::CategoricalChart,
                >(&value.to_string(), None),
                f if f.contains("-boxplot-") => {
                    crate::convert_document_json::<renderer::BoxPlotChart>(&value.to_string(), None)
                }
                f if f.contains("-radar-") => {
                    crate::convert_document_json::<renderer::RadarChart>(&value.to_string(), None)
                }
                other => panic!("no sample type for the fixture {other}"),
            };
            // A default document holds no data and does not convert.
            let Ok(converted) = converted else {
                continue;
            };
            ("FiggyConvertedDocument", text(&converted))
        };
        push(format!("released_{name}"), ty, saved);
    }

    let config = renderer::default::default_config();
    for family in renderer::theme::ThemeFamily::NAMES {
        let theme = renderer::theme::Theme::for_chart(
            family,
            &config,
            &series[..1],
            renderer::LayerRef::Base,
        )
        .unwrap();
        push(
            format!("theme_{}", family.replace('-', "_")),
            "FiggyTheme",
            serde_json::to_value(&theme).unwrap(),
        );
    }

    push(
        "rich_text_from_tex".into(),
        "FiggyRichText",
        text(
            &crate::rich_text_json_from_tex(
                "$E = mc^2$ and \\alpha",
                16.0,
                "",
                [0.0, 0.0, 0.0, 1.0],
            )
            .unwrap(),
        ),
    );
    for (index, item) in annotations().into_iter().enumerate() {
        push(format!("annotation_{index}"), "FiggyAnnotation", item);
    }

    let config_text = crate::default_config_json().unwrap();
    let mut bad = config.clone();
    bad.bottom_x.min = 5.0;
    bad.bottom_x.max = 5.0;
    let bad = serde_json::to_string(&bad).unwrap();
    let series_text = serde_json::to_string(&series).unwrap();
    for (name, config, series) in [
        ("valid", config_text.as_str(), Some(series_text.as_str())),
        ("refused", bad.as_str(), None),
        ("unparsed", "{", None),
    ] {
        push(
            format!("validation_{name}"),
            "FiggyValidationReport",
            text(&crate::validate_config_json(config, series).unwrap()),
        );
    }

    push(
        "layout".into(),
        "FiggyDocumentLayout",
        crate::fitted_layout_json(&config, (800, 500)),
    );
    let picked_point = renderer::PickedPoint::new(None, "line".into(), 3, 1.5);
    push(
        "pick_point".into(),
        "FiggyPointPick",
        text(&crate::picked_point_json_string(&picked_point).unwrap()),
    );
    push(
        "pick_point_miss".into(),
        "FiggyPointPick",
        text(&crate::picked_point_with_nearest_json_string(None, &[]).unwrap()),
    );
    push(
        "pick_label".into(),
        "FiggyPointPick",
        text(&crate::picked_label_json_string(Some("s"), "bars", 2, 0.0).unwrap()),
    );
    let picks = [
        renderer::PickedData::Point {
            source_id: None,
            series_id: "line".into(),
            point_index: 3,
            distance_px: 1.5,
        },
        renderer::PickedData::HistogramBin {
            source_id: Some("s".into()),
            series_id: "histogram".into(),
            bin_index: 1,
            half: None,
            extent_px: Some(40.0),
            distance_px: 0.0,
        },
        renderer::PickedData::MatrixCell {
            source_id: None,
            series_id: "heatmap".into(),
            x_index: 1,
            y_index: 2,
            distance_px: 0.0,
        },
        renderer::PickedData::ContourLevel {
            source_id: None,
            series_id: "contours".into(),
            level_index: 0,
            x_index: 1,
            y_index: 2,
            distance_px: 0.5,
        },
        renderer::PickedData::MeshTriangle {
            source_id: None,
            series_id: "mesh".into(),
            triangle_index: 4,
            vertex_index: 1,
            distance_px: 0.0,
        },
        renderer::PickedData::MoleculeBond {
            source_id: None,
            series_id: "molecule".into(),
            bond_index: 2,
            distance_px: 0.0,
        },
        renderer::PickedData::Polygon {
            source_id: None,
            series_id: "cells".into(),
            polygon_index: 3,
            distance_px: 0.0,
        },
        renderer::PickedData::Edge {
            source_id: None,
            series_id: "links".into(),
            edge_index: 7,
            distance_px: 0.5,
        },
    ];
    for (index, picked) in picks.iter().enumerate() {
        push(
            format!("pick_data_{index}"),
            "FiggyDataPick",
            text(&crate::picked_data_json_string(picked).unwrap()),
        );
    }
    // The options of each bio chart call, as the builders write them (#946).
    {
        use renderer::bio;
        let c = renderer::Color::from_rgb8;
        let name = || vec![bio::NamedPoint::new("TP53", 2.5, 12.0)];
        let classes = || {
            vec![
                bio::Class::new("A", c(200, 60, 45)),
                bio::Class::new("B", c(36, 110, 190)),
            ]
        };
        let stems = || {
            vec![bio::StemClass::new(
                "Missense",
                c(40, 140, 90),
                "pos",
                "count",
            )]
        };
        let mut bio_sample =
            |name: &str, ty: &'static str, v: Value| push(format!("bio_{name}"), ty, v);
        bio_sample(
            "volcano",
            "FiggyBioVolcano",
            to_value(
                &bio::Volcano::new("fold", "logp")
                    .with_class("class")
                    .with_names(name()),
            ),
        );
        bio_sample(
            "ma",
            "FiggyBioMaPlot",
            to_value(&bio::MaPlot::new("mean", "fold").with_names(name())),
        );
        bio_sample(
            "manhattan",
            "FiggyBioManhattan",
            to_value(&bio::Manhattan::new(
                "chrom",
                "pos",
                "logp",
                renderer::genomic::GenomicAxis::new(vec![renderer::genomic::GenomicSegment::new(
                    "chr1", 2.5e8,
                )]),
            )),
        );
        bio_sample(
            "qq",
            "FiggyBioQqPlot",
            to_value(&bio::QqPlot::new("expected", "observed")),
        );
        bio_sample(
            "pae",
            "FiggyBioPaeMatrix",
            to_value(&bio::PaeMatrix::new(
                "residue",
                renderer::data_config::MatrixRef::columns_are_x(["pae0", "pae1"]),
            )),
        );
        bio_sample(
            "plddt",
            "FiggyBioPlddtStructure",
            to_value(
                &bio::PlddtStructure::new("x", "y", "z", "ss", "plddt")
                    .with_highlight(Some("site".into())),
            ),
        );
        bio_sample(
            "kaplan_meier",
            "FiggyBioKaplanMeier",
            to_value(
                &bio::KaplanMeier::new(vec![
                    bio::KaplanMeierArm::new("Treatment", c(36, 110, 190), "t", "s")
                        .with_censored("ct", "cs")
                        .with_at_risk(vec!["120".into(), "80".into()]),
                ])
                .with_at_risk_times(vec![0.0, 12.0]),
            ),
        );
        bio_sample(
            "forest",
            "FiggyBioForestPlot",
            to_value(
                &bio::ForestPlot::new(
                    vec!["Pooled".into(), "Study 1".into()],
                    "row",
                    "est",
                    "low",
                    "high",
                )
                .ratios()
                .with_pooled(Some(bio::ForestRow {
                    row: 0.0,
                    estimate: 0.8,
                    low: 0.7,
                    high: 0.9,
                }))
                .with_columns(vec![renderer::TableLine::new(
                    "HR",
                    vec!["0.80".into(), "0.75".into()],
                )]),
            ),
        );
        bio_sample(
            "swimmer",
            "FiggyBioSwimmerPlot",
            to_value(
                &bio::SwimmerPlot::new(vec!["P01".into()], "row", "start", "end")
                    .with_response("response", classes())
                    .with_events(vec![bio::SwimmerEvent::new(
                        "Response",
                        renderer::ScatterShape::TriangleFilled,
                        c(20, 20, 20),
                        "event_t",
                        "event_row",
                    )]),
            ),
        );
        bio_sample(
            "spider",
            "FiggyBioSpiderPlot",
            to_value(&bio::SpiderPlot::new(vec![bio::SpiderGroup::new(
                "Responders",
                c(36, 110, 190),
                "t",
                "change",
            )])),
        );
        bio_sample(
            "embedding_clusters",
            "FiggyBioEmbedding",
            to_value(
                &bio::Embedding::new("umap1", "umap2")
                    .with_clusters("cluster", classes())
                    .with_names(name()),
            ),
        );
        bio_sample(
            "embedding_value",
            "FiggyBioEmbedding",
            to_value(&bio::Embedding::new("umap1", "umap2").with_value(
                "gene",
                renderer::ColorMap::Viridis,
                0.0,
                4.0,
                "Expression",
            )),
        );
        bio_sample(
            "ridgeline",
            "FiggyBioRidgelinePlot",
            to_value(&bio::RidgelinePlot::new(vec![bio::Ridge::new(
                "Type 0",
                c(36, 110, 190),
                "x",
                "density0",
            )])),
        );
        bio_sample(
            "biplot",
            "FiggyBioBiplot",
            to_value(
                &bio::Biplot::new(vec![bio::ScoreGroup::new(
                    "Control",
                    c(120, 120, 120),
                    "pc1",
                    "pc2",
                )])
                .with_loadings("lx", "ly", name())
                .with_explained(41.8, 23.6),
            ),
        );
        bio_sample(
            "lollipop",
            "FiggyBioMutationLollipop",
            to_value(
                &bio::MutationLollipop::new(stems(), 600.0)
                    .with_domains(Some(bio::DomainTrack::new(
                        "lane",
                        "start",
                        "end",
                        vec!["Kinase".into()],
                        vec![c(86, 132, 196)],
                    )))
                    .with_names(name()),
            ),
        );
        bio_sample(
            "mirror",
            "FiggyBioMirrorSpectrum",
            to_value(&bio::MirrorSpectrum::new(stems()).with_library(stems())),
        );
        bio_sample(
            "sbs96",
            "FiggyBioSbs96",
            to_value(&bio::Sbs96::new("context", "share")),
        );
        bio_sample(
            "logo",
            "FiggyBioSequenceLogo",
            to_value(
                &bio::SequenceLogo::new("position", bio::LogoLetter::nucleotides("bits"))
                    .with_max_bits(Some(2.0)),
            ),
        );
        bio_sample(
            "oncoprint",
            "FiggyBioOncoprint",
            to_value(
                &bio::Oncoprint::new(
                    "sample",
                    "gene",
                    "alteration",
                    vec!["S1".into(), "S2".into()],
                    vec!["TP53".into()],
                )
                .with_orders(Some(vec![1, 0]), None)
                .with_bars(
                    Some(bio::MarginBars::new("sample.index", "sample.count")),
                    Some(bio::MarginBars::new("gene.index", "gene.percent").with_title("%")),
                ),
            ),
        );
        bio_sample(
            "upset",
            "FiggyBioUpSet",
            to_value(
                &bio::UpSet::new(
                    "position",
                    "size",
                    "column",
                    "set",
                    "member",
                    vec!["A".into(), "B".into()],
                )
                .with_connectors("link.x", "link.y")
                .with_set_sizes(Some(bio::MarginBars::new("set.row", "set.size"))),
            ),
        );
        bio_sample(
            "dotplot",
            "FiggyBioDotPlot",
            to_value(
                &bio::DotPlot::new(
                    "gene",
                    "group",
                    "fraction",
                    "mean",
                    vec!["CD3E".into()],
                    vec!["T".into()],
                )
                .with_key(Some(bio::SizeKey {
                    column: "key.column".into(),
                    row: "key.row".into(),
                    fraction: "key.fraction".into(),
                    labels: vec!["50%".into()],
                })),
            ),
        );
        bio_sample(
            "heatmap",
            "FiggyBioClusteredHeatmap",
            to_value(
                &bio::ClusteredHeatmap::new("z", vec!["G1".into()], vec!["S1".into()])
                    .with_trees(
                        Some(bio::Clustering {
                            tree: "gene.tree".into(),
                            height: "gene.height".into(),
                            leaves: vec![0],
                        }),
                        None,
                    )
                    .with_strips(vec![bio::SampleStrip {
                        sample: "strip.sample".into(),
                        row: "strip.row".into(),
                        class: "strip.class".into(),
                        classes: classes(),
                        name: "Tissue".into(),
                    }]),
            ),
        );
        bio_sample(
            "msa",
            "FiggyBioMsa",
            to_value(
                &bio::Msa::new("residues", vec!["seq1".into()])
                    .with_conservation("position", "score"),
            ),
        );
        let genome = || {
            renderer::genomic::GenomicAxis::new(vec![
                renderer::genomic::GenomicSegment::new("chr1", 2.0e6),
                renderer::genomic::GenomicSegment::new("chr2", 1.0e6),
            ])
        };
        bio_sample(
            "genome_tracks",
            "FiggyBioGenomeTracks",
            to_value(
                &bio::GenomeTracks::new(genome(), 0, 1.0e5, 3.0e5)
                    .with_genes(Some(
                        bio::GeneModels::new("lane", "start", "end", "seg").with_introns(Some(
                            bio::GenomicXy::new("intron.x", "intron.y", "intron.seg"),
                        )),
                    ))
                    .with_coverage(vec![
                        bio::CoverageTrack::new(
                            "Control",
                            renderer::Color::BLACK,
                            "cov.x",
                            "cov.depth",
                            "cov.seg",
                        )
                        .with_junctions(Some(bio::Junctions {
                            donor: "jx.donor".into(),
                            acceptor: "jx.acceptor".into(),
                            count: "jx.count".into(),
                            base: "jx.base".into(),
                            segment: "jx.seg".into(),
                        })),
                    ])
                    .with_genes_below(true),
            ),
        );
        bio_sample(
            "karyotype",
            "FiggyBioKaryotype",
            to_value(
                &bio::Karyotype::new(
                    vec!["1".into()],
                    bio::ClassPolygons::new(
                        "band.x",
                        "band.y",
                        "band.stain",
                        bio::cytoband_stains(),
                    ),
                )
                .with_outlines(Some(("chrom.x".into(), "chrom.y".into()))),
            ),
        );
        let links = || {
            bio::Links::new(
                bio::LinkEnd::new("a0", "a1", "aseg").with_lane(Some("alane".into())),
                bio::LinkEnd::new("b0", "b1", "bseg"),
            )
            .with_classes(Some("class".into()), classes())
        };
        let intervals = || {
            bio::Intervals::new("chr.start", "chr.end", "chr.seg", "chr.lane")
                .with_classes(Some("chr.class".into()), classes())
        };
        bio_sample(
            "linear_synteny",
            "FiggyBioLinearSynteny",
            to_value(&bio::LinearSynteny::new(genome(), intervals(), links())),
        );
        bio_sample(
            "genome_dot_plot",
            "FiggyBioGenomeDotPlot",
            to_value(&bio::GenomeDotPlot::new(
                genome(),
                genome(),
                "x",
                "y",
                "xs",
                "ys",
            )),
        );
        bio_sample(
            "circos",
            "FiggyBioCircos",
            to_value(
                &bio::Circos::new(genome(), intervals())
                    .with_rings(vec![
                        bio::CircosRing::new(bio::RingKind::Points {
                            position: "bin.x".into(),
                            value: "bin.v".into(),
                            segment: "bin.seg".into(),
                            color: renderer::Color::BLACK,
                            stops: None,
                        })
                        .with_range(Some((-1.0, 1.0))),
                        bio::CircosRing::new(bio::RingKind::Intervals(intervals())),
                    ])
                    .with_links(Some(links())),
            ),
        );
        bio_sample(
            "hic_map",
            "FiggyBioHicMap",
            to_value(
                &bio::HicMap::new(
                    "position",
                    renderer::data_config::MatrixRef::columns_are_x(vec!["c0".to_string()]),
                )
                .with_distance(Some(1.0)),
            ),
        );
        let channel = |column: &str, color| {
            renderer::data_config::ImageChannel::new(
                renderer::data_config::MatrixRef::columns_are_x(vec![column.to_string()]),
                color,
                [0.0, 4000.0],
            )
        };
        bio_sample(
            "fluorescence_image",
            "FiggyBioFluorescenceImage",
            to_value(
                &bio::FluorescenceImage::new(
                    "px",
                    "py",
                    vec![
                        channel("dapi", c(40, 90, 255)),
                        channel("gfp", c(40, 220, 60)),
                    ],
                )
                .with_title("Cells"),
            ),
        );
        bio_sample(
            "spatial_omics",
            "FiggyBioSpatialOmics",
            to_value(
                &bio::SpatialOmics::new()
                    .with_cells(
                        Some(bio::ClassPolygons::new(
                            "cell.x",
                            "cell.y",
                            "cell.class",
                            classes(),
                        )),
                        Some(0.4),
                    )
                    .with_transcripts(Some(bio::ClassPoints {
                        x: "tx.x".into(),
                        y: "tx.y".into(),
                        class: "tx.gene".into(),
                        classes: classes(),
                    }))
                    .with_window(Some(((0.0, 100.0), (0.0, 80.0)))),
            ),
        );
        bio_sample(
            "trajectory",
            "FiggyBioTrajectory",
            to_value(
                &bio::Trajectory::new("ux", "uy", "time")
                    .with_curves(
                        Some(("path.x".into(), "path.y".into())),
                        vec![bio::Arrowhead {
                            from: (0.0, 0.0),
                            to: (1.0, 1.0),
                        }],
                    )
                    .with_nodes(name()),
            ),
        );
        bio_sample(
            "pseudotime_trends",
            "FiggyBioPseudotimeTrends",
            to_value(
                &bio::PseudotimeTrends::new(vec![
                    bio::GeneTrend::new("SOX2", c(200, 60, 45), "grid", "sox2.fit")
                        .with_cells("time", "sox2"),
                ])
                .with_branches(name()),
            ),
        );
        bio_sample(
            "phylogeny",
            "FiggyBioPhylogeny",
            to_value(
                &bio::Phylogeny::new("tree", "depth", vec!["a".into(), "b".into()])
                    .with_classes(
                        Some("node.class".into()),
                        Some("tip.class".into()),
                        classes(),
                    )
                    .with_bars(Some(bio::TipBars {
                        slot: "tip.slot".into(),
                        value: "tip.count".into(),
                        title: "Mutations".into(),
                    }))
                    .with_circular(true),
            ),
        );
        bio_sample(
            "pathway_network",
            "FiggyBioPathwayNetwork",
            to_value(
                &bio::PathwayNetwork::new(
                    "node.x",
                    "node.y",
                    vec![bio::EdgeGroup::new(
                        "activates",
                        "edge.from",
                        "edge.to",
                        renderer::EdgeHead::Arrow,
                    )],
                )
                .with_color(Some("node.lfc".into()), "log2 fold change")
                .with_names(name()),
            ),
        );
    }
    out
}

/// `samples` as the TypeScript module `tests/types/samples.ts`.
fn render(samples: &[(String, &'static str, Value)]) -> String {
    let mut types: Vec<&str> = samples
        .iter()
        .map(|(_, ty, _)| ty.trim_end_matches("[]"))
        .collect();
    types.sort_unstable();
    types.dedup();
    let mut text = String::from(
        "// Written by `typescript_samples` in `src/typescript_samples.rs` (#499):\n\
         // real outputs of the wrapper and the model, type-checked against\n\
         // `figgy-types.d.ts` by `tests/typescript.test.mjs`. Do not edit; run\n\
         // `FIGGY_BLESS_TYPES=1 cargo test -p figgy --lib typescript_samples`.\n\n",
    );
    text.push_str(&format!(
        "import type {{ {} }} from \"../../figgy-types\";\n",
        types.join(", ")
    ));
    for (name, ty, value) in samples {
        text.push_str(&format!(
            "\nexport const {name}: {ty} = {};\n",
            serde_json::to_string(value).unwrap()
        ));
    }
    text
}

#[test]
fn typescript_samples() {
    let text = render(&samples());
    if std::env::var_os("FIGGY_BLESS_TYPES").is_some() {
        std::fs::write(SAMPLES, &text).expect("write the samples");
        return;
    }
    let committed = std::fs::read_to_string(SAMPLES).unwrap_or_default();
    assert!(
        committed == text,
        "tests/types/samples.ts is not what the source writes: run \
         `FIGGY_BLESS_TYPES=1 cargo test -p figgy --lib typescript_samples` and \
         type-check it (`node --test crates/web/tests/typescript.test.mjs`)"
    );
}

/// Every argument sample a setter reads strictly (`from_js_strict`)
/// reads with no unknown field: what a host gets from the wrapper and the
/// builders goes back in as it is, and each type is a plain struct whose
/// field names the strict check reads.
#[test]
fn argument_samples_read_strictly() {
    fn read<T: serde::de::DeserializeOwned>(name: &str, text: &str) {
        if let Err(error) = crate::read_strict::<T>(text, name) {
            panic!("{error}");
        }
        assert!(
            crate::struct_fields::<T>().is_some(),
            "{name}: not a plain struct"
        );
    }
    let mut checked = 0;
    for (name, ty, value) in samples() {
        let text = value.to_string();
        match ty {
            "FiggyTheme" => read::<renderer::theme::Theme>(&name, &text),
            "FiggyRichText" => read::<renderer::text::RichText>(&name, &text),
            "FiggyAnnotation" => read::<renderer::Annotation>(&name, &text),
            "FiggyBioBiplot" => read::<renderer::bio::Biplot>(&name, &text),
            "FiggyBioCircos" => read::<renderer::bio::Circos>(&name, &text),
            "FiggyBioClusteredHeatmap" => read::<renderer::bio::ClusteredHeatmap>(&name, &text),
            "FiggyBioDotPlot" => read::<renderer::bio::DotPlot>(&name, &text),
            "FiggyBioEmbedding" => read::<renderer::bio::Embedding>(&name, &text),
            "FiggyBioFluorescenceImage" => read::<renderer::bio::FluorescenceImage>(&name, &text),
            "FiggyBioForestPlot" => read::<renderer::bio::ForestPlot>(&name, &text),
            "FiggyBioGenomeDotPlot" => read::<renderer::bio::GenomeDotPlot>(&name, &text),
            "FiggyBioGenomeTracks" => read::<renderer::bio::GenomeTracks>(&name, &text),
            "FiggyBioHicMap" => read::<renderer::bio::HicMap>(&name, &text),
            "FiggyBioKaplanMeier" => read::<renderer::bio::KaplanMeier>(&name, &text),
            "FiggyBioKaryotype" => read::<renderer::bio::Karyotype>(&name, &text),
            "FiggyBioLinearSynteny" => read::<renderer::bio::LinearSynteny>(&name, &text),
            "FiggyBioMaPlot" => read::<renderer::bio::MaPlot>(&name, &text),
            "FiggyBioManhattan" => read::<renderer::bio::Manhattan>(&name, &text),
            "FiggyBioMirrorSpectrum" => read::<renderer::bio::MirrorSpectrum>(&name, &text),
            "FiggyBioMsa" => read::<renderer::bio::Msa>(&name, &text),
            "FiggyBioMutationLollipop" => read::<renderer::bio::MutationLollipop>(&name, &text),
            "FiggyBioOncoprint" => read::<renderer::bio::Oncoprint>(&name, &text),
            "FiggyBioPaeMatrix" => read::<renderer::bio::PaeMatrix>(&name, &text),
            "FiggyBioPathwayNetwork" => read::<renderer::bio::PathwayNetwork>(&name, &text),
            "FiggyBioPhylogeny" => read::<renderer::bio::Phylogeny>(&name, &text),
            "FiggyBioPlddtStructure" => read::<renderer::bio::PlddtStructure>(&name, &text),
            "FiggyBioPseudotimeTrends" => read::<renderer::bio::PseudotimeTrends>(&name, &text),
            "FiggyBioQqPlot" => read::<renderer::bio::QqPlot>(&name, &text),
            "FiggyBioRidgelinePlot" => read::<renderer::bio::RidgelinePlot>(&name, &text),
            "FiggyBioSbs96" => read::<renderer::bio::Sbs96>(&name, &text),
            "FiggyBioSequenceLogo" => read::<renderer::bio::SequenceLogo>(&name, &text),
            "FiggyBioSpatialOmics" => read::<renderer::bio::SpatialOmics>(&name, &text),
            "FiggyBioSpiderPlot" => read::<renderer::bio::SpiderPlot>(&name, &text),
            "FiggyBioSwimmerPlot" => read::<renderer::bio::SwimmerPlot>(&name, &text),
            "FiggyBioTrajectory" => read::<renderer::bio::Trajectory>(&name, &text),
            "FiggyBioUpSet" => read::<renderer::bio::UpSet>(&name, &text),
            "FiggyBioVolcano" => read::<renderer::bio::Volcano>(&name, &text),
            _ => continue,
        }
        checked += 1;
    }
    assert!(checked >= 34 + 3, "only {checked} argument samples");
}
