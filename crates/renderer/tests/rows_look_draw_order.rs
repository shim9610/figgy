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
