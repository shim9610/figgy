//! The dimmed selection look and the draw order (#1040) through the public
//! renderer API.
//!
//! `RowsLook::Dim` draws a series that highlights rows at an opacity and
//! its highlighted markers again on top in their own style;
//! `SeriesConfig::draw_order` draws a series' markers in the order of a row
//! set. Both read the host's row set in place, so each test compares the
//! chart with the one a host would build from copies: the copies are the
//! oracle, the row set is what is tested.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{RED, col, markers, renderer_bgra as renderer};

use renderer::config::{DataSelectionsConfig, RowsLook};
use renderer::data_config::{DataRenderType, PointColorMap, XySeries};
use renderer::{ColumnSource, Renderer, RowSetSource, SeriesConfig};

fn image(r: &mut Renderer, id: renderer::ChartId, scale: f32) -> renderer::RasterImage {
    r.export_rgba_blocking(
        renderer::ExportSource::Registered(id),
        renderer::ExportOptions::panel(scale),
    )
    .expect("export")
}

fn export(r: &mut Renderer, id: renderer::ChartId, scale: f32) -> Vec<u8> {
    image(r, id, scale).rgba
}

/// A chart over `0..n` on x and `0..7` on y.
fn fitted(n: usize) -> renderer::Config {
    let mut config = renderer::default::default_config();
    config.bottom_x.min = -1.0;
    config.bottom_x.max = n as f64;
    config.left_y.min = -1.0;
    config.left_y.max = 7.0;
    config
}

fn upload(r: &mut Renderer, x_id: &str, y_id: &str, x: Vec<f64>, y: Vec<f64>) {
    let (x, y) = (col(x), col(y));
    r.add_columns(&[
        (x_id, &x as &dyn ColumnSource),
        (y_id, &y as &dyn ColumnSource),
    ])
    .expect("upload");
}

fn dimmed(opacity: f32) -> renderer::Config {
    let mut config = fitted(12);
    config.picked_data =
        Some(DataSelectionsConfig::new().with_rows_look(RowsLook::Dim { opacity }));
    config
}

/// A dimmed series draws every marker at the look's opacity and its
/// highlighted rows again at full opacity, in their own style and without
/// a ring: the same pixels, at 1x and 2x, as a host drawing a translucent
/// copy of the series under an opaque copy of the highlighted rows.
#[test]
fn a_dimmed_series_draws_as_a_faded_copy_under_its_highlighted_rows() {
    let mut r = renderer();
    let n = 12;
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i % 7) as f64).collect();
    upload(&mut r, "x", "y", xs.clone(), ys.clone());
    let rows = vec![2u32, 9, 5];
    r.upsert_row_set("sel", &RowSetSource { rows: &rows })
        .unwrap();
    // The oracle's copies of the highlighted rows.
    upload(
        &mut r,
        "sel_x",
        "sel_y",
        rows.iter().map(|&i| xs[i as usize]).collect(),
        rows.iter().map(|&i| ys[i as usize]).collect(),
    );
    let mut faded = RED;
    faded.a = 0.25;
    let oracle = r
        .register_chart(
            fitted(n),
            vec![
                markers("rest", "x", "y", faded),
                markers("sel", "sel_x", "sel_y", RED),
            ],
        )
        .unwrap();
    let dim = r
        .register_chart(
            dimmed(0.25),
            vec![markers("a", "x", "y", RED).with_highlight_rows(Some("sel".into()))],
        )
        .unwrap();
    let plain = r
        .register_chart(fitted(n), vec![markers("a", "x", "y", RED)])
        .unwrap();
    for scale in [1.0, 2.0] {
        harness::save(
            &format!("rows_look_dim_{scale}x"),
            &image(&mut r, dim, scale),
        );
        let want = export(&mut r, oracle, scale);
        assert!(
            want != export(&mut r, plain, scale),
            "the oracle differs from the plain chart"
        );
        assert!(
            want == export(&mut r, dim, scale),
            "a dimmed series draws as its faded copy under its highlighted rows at {scale}x"
        );
    }
}

/// A moved series (#903) dims and redraws its highlighted markers at its
/// offset: the same pixels as moved copies.
#[test]
fn a_moved_dimmed_series_redraws_its_rows_at_its_offset() {
    let mut r = renderer();
    let n = 12;
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i % 7) as f64).collect();
    upload(&mut r, "x", "y", xs.clone(), ys.clone());
    let rows = vec![1u32, 8];
    r.upsert_row_set("sel", &RowSetSource { rows: &rows })
        .unwrap();
    upload(
        &mut r,
        "sel_x",
        "sel_y",
        rows.iter().map(|&i| xs[i as usize]).collect(),
        rows.iter().map(|&i| ys[i as usize]).collect(),
    );
    let offset = [7.0, -5.0];
    let mut faded = RED;
    faded.a = 0.5;
    let oracle = r
        .register_chart(
            fitted(n),
            vec![
                markers("rest", "x", "y", faded).with_pixel_offset(offset),
                markers("sel", "sel_x", "sel_y", RED).with_pixel_offset(offset),
            ],
        )
        .unwrap();
    let dim = r
        .register_chart(
            dimmed(0.5),
            vec![
                markers("a", "x", "y", RED)
                    .with_pixel_offset(offset)
                    .with_highlight_rows(Some("sel".into())),
            ],
        )
        .unwrap();
    for scale in [1.0, 2.0] {
        assert!(
            export(&mut r, oracle, scale) == export(&mut r, dim, scale),
            "a moved dimmed series at {scale}x"
        );
    }
}

/// An empty set dims nothing: the chart draws the same bytes as one
/// without a highlight, since the fade multiplies by exactly one.
#[test]
fn an_empty_set_dims_nothing() {
    let mut r = renderer();
    upload(
        &mut r,
        "x",
        "y",
        (0..12).map(|i| i as f64).collect(),
        (0..12).map(|i| (i % 7) as f64).collect(),
    );
    let empty: Vec<u32> = Vec::new();
    r.upsert_row_set("sel", &RowSetSource { rows: &empty })
        .unwrap();
    let dim = r
        .register_chart(
            dimmed(0.25),
            vec![markers("a", "x", "y", RED).with_highlight_rows(Some("sel".into()))],
        )
        .unwrap();
    let plain = r
        .register_chart(fitted(12), vec![markers("a", "x", "y", RED)])
        .unwrap();
    for scale in [1.0, 2.0] {
        assert!(export(&mut r, plain, scale) == export(&mut r, dim, scale));
    }
    // A row in the set dims the series.
    r.upsert_row_set("sel", &RowSetSource { rows: &vec![3u32] })
        .unwrap();
    assert!(export(&mut r, plain, 1.0) != export(&mut r, dim, 1.0));
}

/// Markers coloured by value (blue low, red high), all at one place.
fn stacked(id: &str, x: &str, y: &str, value: &str) -> SeriesConfig {
    let mut series = markers(id, x, y, RED);
    if let DataRenderType::Xy(XySeries {
        scatter: Some(scatter),
        ..
    }) = &mut series.render_type
    {
        scatter.point_color_map = Some(PointColorMap::new(value));
    }
    series
}

/// A draw order draws the series' markers in the row set's order: the same
/// pixels as the series drawn from copies of its columns sorted by that
/// order, for a permutation, a subset and a row listed twice.
#[test]
fn a_draw_order_draws_as_columns_copied_in_its_order() {
    let mut r = renderer();
    let n = 10;
    // Overlapping markers: every second row at the same place.
    let xs: Vec<f64> = (0..n).map(|i| (i / 2) as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i / 2 % 3) as f64).collect();
    let vs: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    upload(&mut r, "x", "y", xs.clone(), ys.clone());
    r.upsert_column("v", &col(vs.clone())).unwrap();
    let mut config = fitted(n);
    config.colorbar = Some(Default::default());
    let orders: [Vec<u32>; 4] = [
        (0..n as u32).rev().collect(),
        vec![1, 0, 3, 2, 5, 4, 7, 6, 9, 8],
        vec![4, 1, 8],
        vec![2, 3, 2],
    ];
    let unordered = r
        .register_chart(config.clone(), vec![stacked("a", "x", "y", "v")])
        .unwrap();
    for (case, order) in orders.into_iter().enumerate() {
        r.upsert_row_set("order", &RowSetSource { rows: &order })
            .unwrap();
        let pick = |values: &[f64]| {
            order
                .iter()
                .map(|&i| values[i as usize])
                .collect::<Vec<_>>()
        };
        for (id, values) in [("ox", &xs), ("oy", &ys), ("ov", &vs)] {
            r.upsert_column(id, &col(pick(values))).unwrap();
        }
        let oracle = r
            .register_chart(config.clone(), vec![stacked("a", "ox", "oy", "ov")])
            .unwrap();
        let ordered = r
            .register_chart(
                config.clone(),
                vec![stacked("a", "x", "y", "v").with_draw_order(Some("order".into()))],
            )
            .unwrap();
        for scale in [1.0, 2.0] {
            let want = export(&mut r, oracle, scale);
            if case == 0 {
                assert!(
                    want != export(&mut r, unordered, scale),
                    "the reversed order changes which marker is on top"
                );
            }
            harness::save(
                &format!("draw_order_{case}_{scale}x"),
                &image(&mut r, ordered, scale),
            );
            assert!(
                want == export(&mut r, ordered, scale),
                "{order:?} at {scale}x"
            );
        }
    }
}

/// A pick of a series with a draw order tests the rows the order draws and
/// gives a tie to the one drawn last (on top): a row the order leaves out,
/// or one past the series, is never picked, and an empty order picks
/// nothing. Rows 0 and 2 lie at the same place, row 1 elsewhere.
#[test]
fn a_draw_order_picks_the_rows_it_draws_the_last_on_top() {
    let mut r = renderer();
    upload(&mut r, "x", "y", vec![2.0, 8.0, 2.0], vec![3.0, 3.0, 3.0]);
    let config = fitted(12);
    let place = |x: f64, y: f64, scale: f32| {
        let da = config.data_area().expect("data area");
        let tx = (x - config.bottom_x.min) / (config.bottom_x.max - config.bottom_x.min);
        let ty = (y - config.left_y.min) / (config.left_y.max - config.left_y.min);
        (
            ((f64::from(da.x) + tx * f64::from(da.width)) * f64::from(scale)) as f32,
            ((f64::from(da.y + da.height) - ty * f64::from(da.height)) * f64::from(scale)) as f32,
        )
    };
    let cases: [(Option<Vec<u32>>, Option<usize>, Option<usize>); 7] = [
        // No order: the later row is on top.
        (None, Some(2), Some(1)),
        (Some(vec![0, 1, 2]), Some(2), Some(1)),
        (Some(vec![2, 1, 0]), Some(0), Some(1)),
        (Some(vec![2, 0, 0, 1]), Some(0), Some(1)),
        (Some(vec![1]), None, Some(1)),
        (Some(vec![0, 7]), Some(0), None),
        (Some(Vec::new()), None, None),
    ];
    for (order, at_shared, at_alone) in cases {
        let mut series = markers("a", "x", "y", RED);
        if let Some(order) = order.as_ref() {
            r.upsert_row_set("order", &RowSetSource { rows: order })
                .unwrap();
            series = series.with_draw_order(Some("order".into()));
        }
        for scale in [1.0, 2.0] {
            let series = std::slice::from_ref(&series);
            let hit = |r: &mut Renderer, at| {
                harness::pick_at(r, &config, series, at, scale).map(|(id, row)| {
                    assert_eq!(id, "a");
                    row
                })
            };
            assert_eq!(
                hit(&mut r, place(2.0, 3.0, scale)),
                at_shared,
                "{order:?} at the shared place, {scale}x"
            );
            assert_eq!(
                hit(&mut r, place(8.0, 3.0, scale)),
                at_alone,
                "{order:?} at row 1, {scale}x"
            );
        }
    }
}

/// The same past the direct scan, where the per-axis gates run first: each
/// position's gates read its row. 100 000 rows over 70 places, so every
/// place holds many rows.
#[test]
fn a_draw_order_picks_through_the_gates() {
    let mut r = renderer();
    let n = 100_000u32;
    let place_of = |i: u32| (f64::from(i % 10), f64::from(i / 10 % 7));
    upload(
        &mut r,
        "x",
        "y",
        (0..n).map(|i| place_of(i).0).collect(),
        (0..n).map(|i| place_of(i).1).collect(),
    );
    let config = fitted(12);
    let da = config.data_area().expect("data area");
    let at = |(x, y): (f64, f64)| {
        let tx = (x - config.bottom_x.min) / (config.bottom_x.max - config.bottom_x.min);
        let ty = (y - config.left_y.min) / (config.left_y.max - config.left_y.min);
        (
            (f64::from(da.x) + tx * f64::from(da.width)) as f32,
            (f64::from(da.y + da.height) - ty * f64::from(da.height)) as f32,
        )
    };
    let shared = at(place_of(0));
    let last_at_shared = (0..n)
        .filter(|&i| place_of(i) == place_of(0))
        .max()
        .unwrap();
    let plain = markers("a", "x", "y", RED);
    assert_eq!(
        harness::pick_at(&mut r, &config, std::slice::from_ref(&plain), shared, 1.0),
        Some(("a".into(), last_at_shared as usize))
    );
    let ordered = plain.clone().with_draw_order(Some("order".into()));
    let series = std::slice::from_ref(&ordered);
    // Reversed: row 0 is drawn last of its place.
    let reversed: Vec<u32> = (0..n).rev().collect();
    r.upsert_row_set("order", &RowSetSource { rows: &reversed })
        .unwrap();
    assert_eq!(
        harness::pick_at(&mut r, &config, series, shared, 1.0),
        Some(("a".into(), 0))
    );
    // Every row but those at row 0's place: nothing there picks.
    let elsewhere: Vec<u32> = (0..n).filter(|&i| place_of(i) != place_of(0)).collect();
    r.upsert_row_set("order", &RowSetSource { rows: &elsewhere })
        .unwrap();
    assert_eq!(harness::pick_at(&mut r, &config, series, shared, 1.0), None);
    let other = at(place_of(1));
    let last_at_other = *elsewhere
        .iter()
        .filter(|&&i| place_of(i) == place_of(1))
        .max()
        .unwrap();
    assert_eq!(
        harness::pick_at(&mut r, &config, series, other, 1.0),
        Some(("a".into(), last_at_other as usize))
    );
}

/// A vector export with data marks refuses a series it cannot write as
/// drawn: one with a draw order, and one a dimmed selection fades. The
/// default image export draws both (the tests above).
#[test]
fn vector_marks_refuse_a_draw_order_and_a_dimmed_selection() {
    use test_gpu::BlockOn;
    let mut r = renderer();
    upload(&mut r, "x", "y", vec![1.0, 2.0], vec![1.0, 2.0]);
    r.upsert_row_set(
        "rows",
        &RowSetSource {
            rows: &vec![1u32, 0],
        },
    )
    .unwrap();
    let ordered = markers("a", "x", "y", RED).with_draw_order(Some("rows".into()));
    let dimmed_series = markers("a", "x", "y", RED).with_highlight_rows(Some("rows".into()));
    for (config, series) in [(fitted(12), ordered), (dimmed(0.3), dimmed_series)] {
        let chart = renderer::Chart::new(config);
        let refused = r
            .export_svg(
                renderer::ExportSource::chart(&chart, std::slice::from_ref(&series)),
                renderer::ExportOptions::document(1.0)
                    .with_vector_data(renderer::VectorData::Marks),
            )
            .block_on();
        assert!(
            matches!(&refused, Err(renderer::FiggyError::VectorDataUnsupported { series_id, .. }) if series_id == "a"),
            "{refused:?}"
        );
    }
}

/// An overlay's and a subplot's series dim and draw in order as a base
/// series does: each is checked as the base layer's are, at 1x and 2x.
#[test]
fn overlays_and_subplots_dim_and_draw_in_order() {
    let mut r = renderer();
    let n = 10;
    let xs: Vec<f64> = (0..n).map(|i| (i / 2) as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i / 2 % 3) as f64).collect();
    let vs: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    upload(&mut r, "x", "y", xs.clone(), ys.clone());
    r.upsert_column("v", &col(vs.clone())).unwrap();
    // The overlay's markers lie above the base's.
    let raised: Vec<f64> = ys.iter().map(|y| y + 3.5).collect();
    r.upsert_column("yo", &col(raised.clone())).unwrap();
    let y_of = |id: &str| if id == "over" { "yo" } else { "y" };
    let mut base = fitted(n);
    base.colorbar = Some(Default::default());
    let mut overlay = renderer::OverlayLayer::default();
    overlay.y_axis.min = -1.0;
    overlay.y_axis.max = 7.0;
    overlay.y_axis.major_spacing = 2.0;
    overlay.y_axis.out_margin = 40.0;
    overlay.series = vec!["over".into()];
    base.overlays.push(overlay);
    let mut side = fitted(n);
    side.colorbar = Some(Default::default());
    side.chart_area.0.x += side.chart_area.0.width;
    base.subplots.push(renderer::Subplot::new(side, &["side"]));
    let chart = renderer::Chart::new(base.clone());
    let series = |order: bool| {
        ["base", "over", "side"]
            .into_iter()
            .map(|id| {
                let s = stacked(id, "x", y_of(id), "v");
                if order {
                    s.with_draw_order(Some("order".into()))
                } else {
                    s
                }
            })
            .collect::<Vec<_>>()
    };
    // The panel export draws the base layer only: these compare whole
    // documents. Every row lit over a body at opacity 0 draws as the plain
    // chart; a part of the rows draws less; a faded rest shows.
    let doc = |r: &mut Renderer, config: &renderer::Config, series: &[SeriesConfig], scale| {
        use test_gpu::BlockOn;
        r.export_rgba(
            renderer::ExportSource::chart(&renderer::Chart::new(config.clone()), series),
            renderer::ExportOptions::document(scale),
        )
        .block_on()
        .expect("export")
        .rgba
    };
    let dim_config = |opacity| {
        let mut config = base.clone();
        config.picked_data =
            Some(DataSelectionsConfig::new().with_rows_look(RowsLook::Dim { opacity }));
        config
    };
    for id in ["over", "side"] {
        let linked: Vec<SeriesConfig> = series(false)
            .into_iter()
            .map(|s| {
                if s.series_id == id {
                    s.with_highlight_rows(Some("lit".into()))
                } else {
                    s
                }
            })
            .collect();
        for scale in [1.0, 2.0] {
            let want = doc(&mut r, &base, &series(false), scale);
            r.upsert_row_set(
                "lit",
                &RowSetSource {
                    rows: &(0..n as u32).collect::<Vec<u32>>(),
                },
            )
            .unwrap();
            assert!(
                want == doc(&mut r, &dim_config(0.0), &linked, scale),
                "{id} {scale}x all"
            );
            r.upsert_row_set(
                "lit",
                &RowSetSource {
                    rows: &vec![1u32, 4],
                },
            )
            .unwrap();
            let part = doc(&mut r, &dim_config(0.0), &linked, scale);
            assert!(want != part, "{id} {scale}x part");
            let faded = doc(&mut r, &dim_config(0.4), &linked, scale);
            assert!(faded != part && faded != want, "{id} {scale}x faded");
        }
    }
    // The draw order: the oracle draws copies sorted by the order.
    let order: Vec<u32> = (0..n as u32).rev().collect();
    r.upsert_row_set("order", &RowSetSource { rows: &order })
        .unwrap();
    for (id, values) in [("ox", &xs), ("oy", &ys), ("oyo", &raised), ("ov", &vs)] {
        let sorted = order.iter().map(|&i| values[i as usize]).collect();
        r.upsert_column(id, &col(sorted)).unwrap();
    }
    let copies: Vec<SeriesConfig> = ["base", "over", "side"]
        .into_iter()
        .map(|id| stacked(id, "ox", if id == "over" { "oyo" } else { "oy" }, "ov"))
        .collect();
    for scale in [1.0, 2.0] {
        let shot = |r: &mut Renderer, series: &[SeriesConfig]| {
            use test_gpu::BlockOn;
            r.export_rgba(
                renderer::ExportSource::chart(&chart, series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .expect("export")
        };
        let want = shot(&mut r, &copies);
        let got = shot(&mut r, &series(true));
        harness::save(&format!("draw_order_layers_{scale}x"), &got);
        assert!(want.rgba == got.rgba, "{scale}x");
        assert!(want.rgba != shot(&mut r, &series(false)).rgba, "{scale}x");
    }
}
