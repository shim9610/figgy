//! Linked selection (#651) through the public renderer API: the row set
//! column a series highlights (`Renderer::upsert_row_set`,
//! `SeriesConfig::highlight_rows`) and the rows a chart's selection exports
//! (`ChartRef::selected_rows`).
//!
//! The renderer never links charts itself: a host reads one chart's
//! selected rows, maps them as it needs and writes them into a row set the
//! other charts name.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{RED, col, markers, renderer_bgra as renderer};

use renderer::config::{DataSelectionsConfig, PickedDataRef};
use renderer::{ColumnSource, FiggyError, Renderer, RowSetSource, RuleKind, SeriesConfig};

fn points(r: &mut Renderer, n: usize) {
    let x = col((0..n).map(|i| i as f64).collect());
    let y = col((0..n).map(|i| (i % 7) as f64).collect());
    r.add_columns(&[
        ("x", &x as &dyn ColumnSource),
        ("y", &y as &dyn ColumnSource),
    ])
    .expect("upload");
}

fn rule(error: FiggyError) -> RuleKind {
    match error {
        FiggyError::InvalidSeriesConfig { kind, .. } => kind,
        other => panic!("expected a rule, got {other:?}"),
    }
}

/// A row set registers, replaces, empties and removes; its id is reserved
/// and its member is no host column.
#[test]
fn a_row_set_upserts_replaces_empties_and_removes() {
    let mut r = renderer();
    let rows = vec![3u32, 1, 1];
    r.upsert_row_set("sel", &RowSetSource { rows: &rows })
        .unwrap();
    let stats = r.pool().row_set("sel").unwrap().stats();
    assert_eq!((stats.rows, stats.min_row, stats.max_row), (3, 1, 3));
    assert!(r.pool().row_set("sel").unwrap().rows().is_some());
    assert_eq!(
        r.logical_column_ids().count(),
        0,
        "the member is no host column"
    );
    let plain = vec![1.0f32];
    assert!(
        r.upsert_column("sel", &plain).is_err(),
        "a row set's id is not a column id"
    );

    let wide = (0..1000u32).rev().collect::<Vec<_>>();
    r.upsert_row_set("sel", &RowSetSource { rows: &wide })
        .unwrap();
    let stats = r.pool().row_set("sel").unwrap().stats();
    assert_eq!((stats.rows, stats.min_row, stats.max_row), (1000, 0, 999));

    let empty: Vec<u32> = Vec::new();
    r.upsert_row_set("sel", &RowSetSource { rows: &empty })
        .unwrap();
    let set = r.pool().row_set("sel").unwrap();
    assert_eq!(set.stats().rows, 0);
    assert!(set.rows().is_none(), "an empty set holds no bytes");

    assert!(r.remove_row_set("sel").unwrap());
    assert!(!r.remove_row_set("sel").unwrap());
    assert!(r.pool().row_set("sel").is_none());
}

/// Rows past 2^24, where an f32 column loses integers, are kept exactly.
#[test]
fn rows_past_the_f32_integer_range_are_exact() {
    let mut r = renderer();
    let rows = vec![16_777_217u32, u32::MAX, 0];
    r.upsert_row_set("sel", &RowSetSource { rows: &rows })
        .unwrap();
    let stats = r.pool().row_set("sel").unwrap().stats();
    assert_eq!((stats.min_row, stats.max_row), (0, u32::MAX));
}

/// A row that is not an integer in `0..=u32::MAX` is refused with an
/// explicit rule, and nothing is registered.
#[test]
fn a_row_that_is_not_an_index_is_refused() {
    let mut r = renderer();
    for bad in [
        vec![1.5f64],
        vec![-1.0],
        vec![f64::NAN],
        vec![4_294_967_296.0],
    ] {
        let error = r
            .upsert_row_set("sel", &RowSetSource { rows: &bad })
            .unwrap_err();
        assert_eq!(
            rule(error),
            RuleKind::RowSetRange {
                max: u64::from(u32::MAX)
            },
            "{bad:?}"
        );
        assert!(r.pool().row_set("sel").is_none());
    }
}

fn point_ref(series_id: &str, point_index: usize) -> PickedDataRef {
    PickedDataRef::Point {
        source_id: None,
        series_id: series_id.into(),
        point_index,
    }
}

/// `selected_rows` yields the row of every selection that names the series,
/// in ref order, and skips the other series' refs.
#[test]
fn selected_rows_reports_the_series_rows_in_ref_order() {
    let mut r = renderer();
    points(&mut r, 10);
    let mut config = renderer::default::default_config();
    config.picked_data = Some(DataSelectionsConfig::new().with_refs(vec![
        point_ref("a", 5),
        point_ref("b", 7),
        point_ref("a", 2),
        point_ref("a", 5),
    ]));
    let id = r
        .register_chart(
            config,
            vec![markers("a", "x", "y", RED), markers("b", "x", "y", RED)],
        )
        .unwrap();
    let chart = r.chart(id).unwrap();
    assert_eq!(
        chart.selected_rows("a").unwrap().collect::<Vec<_>>(),
        [5, 2, 5]
    );
    assert_eq!(chart.selected_rows("b").unwrap().collect::<Vec<_>>(), [7]);
    assert_eq!(
        rule(chart.selected_rows("missing").err().unwrap()),
        RuleKind::SeriesNotInChart
    );
}

/// With no selection, no series has a selected row.
#[test]
fn no_selection_has_no_rows() {
    let mut r = renderer();
    points(&mut r, 4);
    let id = r
        .register_chart(
            renderer::default::default_config(),
            vec![markers("a", "x", "y", RED)],
        )
        .unwrap();
    assert_eq!(r.chart(id).unwrap().selected_rows("a").unwrap().count(), 0);
}

fn highlighted(series: SeriesConfig, row_set: &str) -> SeriesConfig {
    series.with_highlight_rows(Some(row_set.into()))
}

/// Writing a row set invalidates exactly the charts that highlight it, and
/// removing it leaves their series in place.
#[test]
fn a_row_set_write_invalidates_the_charts_that_name_it() {
    let mut r = renderer();
    points(&mut r, 10);
    let rows = vec![1u32, 2];
    r.upsert_row_set("sel", &RowSetSource { rows: &rows })
        .unwrap();
    let linked = r
        .register_chart(
            renderer::default::default_config(),
            vec![highlighted(markers("a", "x", "y", RED), "sel")],
        )
        .unwrap();
    let other = r
        .register_chart(
            renderer::default::default_config(),
            vec![markers("a", "x", "y", RED)],
        )
        .unwrap();
    let before = (
        r.chart(linked).unwrap().render_stamp(),
        r.chart(other).unwrap().render_stamp(),
    );
    let next = vec![4u32];
    r.upsert_row_set("sel", &RowSetSource { rows: &next })
        .unwrap();
    assert_ne!(r.chart(linked).unwrap().render_stamp(), before.0);
    assert_eq!(r.chart(other).unwrap().render_stamp(), before.1);

    let stamp = r.chart(linked).unwrap().render_stamp();
    assert!(r.remove_row_set("sel").unwrap());
    assert_ne!(r.chart(linked).unwrap().render_stamp(), stamp);
    assert_eq!(
        r.chart(linked).unwrap().series().len(),
        1,
        "the series stays"
    );
}

/// `highlight_rows` round-trips through JSON and is omitted when `None`.
#[cfg(feature = "serde")]
#[test]
fn highlight_rows_round_trips_and_is_omitted_when_unset() {
    let series = highlighted(markers("a", "x", "y", RED), "sel");
    let json = serde_json::to_string(&series).unwrap();
    assert!(json.contains("\"highlight_rows\":\"sel\""), "{json}");
    let back: SeriesConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, series);
    let plain = serde_json::to_string(&markers("a", "x", "y", RED)).unwrap();
    assert!(!plain.contains("highlight_rows"), "{plain}");
}

fn export(r: &mut Renderer, id: renderer::ChartId, scale: f32) -> Vec<u8> {
    r.export_rgba_blocking(
        renderer::ExportSource::Registered(id),
        renderer::ExportOptions::panel(scale),
    )
    .expect("export")
    .rgba
}

/// A chart that shows rows `0..n` of [`points`].
fn fitted(n: usize) -> renderer::Config {
    let mut config = renderer::default::default_config();
    config.bottom_x.min = -1.0;
    config.bottom_x.max = n as f64;
    config.left_y.min = -1.0;
    config.left_y.max = 7.0;
    config
}

fn line(id: &str) -> SeriesConfig {
    use renderer::data_config::{DataLineStyleConfig, DataRenderType, XySeries};
    SeriesConfig::new(
        id,
        "x",
        "y",
        DataRenderType::Xy(XySeries::line(DataLineStyleConfig::new())),
    )
}

/// A highlighted row is ringed exactly as a clicked one: a chart whose
/// series highlights rows draws the same pixels, at 1x and 2x, as the same
/// chart with those rows picked, for markers and for a line's anchors.
#[test]
fn highlighted_rows_draw_as_picked_rows() {
    let mut r = renderer();
    points(&mut r, 12);
    let rows = vec![2u32, 9, 5];
    r.upsert_row_set("sel", &RowSetSource { rows: &rows })
        .unwrap();
    // A mapped marker reads its size value per row.
    let size = col((0..12).map(|i| i as f64).collect());
    r.add_columns(&[("size", &size as &dyn ColumnSource)])
        .unwrap();
    let mapped = {
        use renderer::data_config::{DataRenderType, PointSizeMap, XySeries};
        let mut series = markers("a", "x", "y", RED);
        if let DataRenderType::Xy(XySeries {
            scatter: Some(scatter),
            ..
        }) = &mut series.render_type
        {
            scatter.point_size_map = Some(PointSizeMap::new("size", 0.0, 11.0, 2.0, 9.0));
        }
        series
    };
    for series in [markers("a", "x", "y", RED), line("a"), mapped] {
        let mut picked_config = fitted(12);
        picked_config.picked_data = Some(
            DataSelectionsConfig::new().with_refs(
                rows.iter()
                    .map(|&row| point_ref("a", row as usize))
                    .collect(),
            ),
        );
        let picked = r
            .register_chart(picked_config, vec![series.clone()])
            .unwrap();
        let linked = r
            .register_chart(fitted(12), vec![highlighted(series.clone(), "sel")])
            .unwrap();
        let plain = r.register_chart(fitted(12), vec![series]).unwrap();
        for scale in [1.0, 2.0] {
            let want = export(&mut r, picked, scale);
            assert!(
                want != export(&mut r, plain, scale),
                "the picked rings draw at {scale}x"
            );
            assert!(
                want == export(&mut r, linked, scale),
                "highlighted rows draw as picked rows at {scale}x"
            );
        }
    }
}

/// A row past the series draws nothing, an empty set draws nothing, and
/// a hidden selection layer hides the highlight too.
#[test]
fn rows_past_the_series_and_hidden_selections_draw_nothing() {
    let mut r = renderer();
    points(&mut r, 12);
    let rows = vec![12u32, 4_000_000_000];
    r.upsert_row_set("sel", &RowSetSource { rows: &rows })
        .unwrap();
    let plain = r
        .register_chart(fitted(12), vec![markers("a", "x", "y", RED)])
        .unwrap();
    let past = r
        .register_chart(
            fitted(12),
            vec![highlighted(markers("a", "x", "y", RED), "sel")],
        )
        .unwrap();
    let want = export(&mut r, plain, 1.0);
    assert!(want == export(&mut r, past, 1.0), "rows past the series");

    let inside = vec![3u32];
    r.upsert_row_set("sel", &RowSetSource { rows: &inside })
        .unwrap();
    assert!(want != export(&mut r, past, 1.0), "a row inside draws");
    let mut hidden = fitted(12);
    hidden.picked_data = Some(DataSelectionsConfig::new().with_visible(false));
    let hidden = r
        .register_chart(
            hidden,
            vec![highlighted(markers("a", "x", "y", RED), "sel")],
        )
        .unwrap();
    assert!(want == export(&mut r, hidden, 1.0), "a hidden selection");

    let empty: Vec<u32> = Vec::new();
    r.upsert_row_set("sel", &RowSetSource { rows: &empty })
        .unwrap();
    assert!(want == export(&mut r, past, 1.0), "an empty set");
}

/// A series that names a plain column, not a row set, is refused.
#[test]
fn highlight_rows_naming_a_plain_column_is_refused() {
    let mut r = renderer();
    points(&mut r, 12);
    let id = r
        .register_chart(
            fitted(12),
            vec![highlighted(markers("a", "x", "y", RED), "y")],
        )
        .unwrap();
    let error = r
        .export_rgba_blocking(
            renderer::ExportSource::Registered(id),
            renderer::ExportOptions::panel(1.0),
        )
        .err()
        .expect("a plain column is refused");
    assert!(
        matches!(rule(error), RuleKind::NotRowSet { column } if column == "y"),
        "a plain column is no row set"
    );
}

/// One draw rings every row of a large set, and only the rows in it: no
/// count is capped (rule 10).
#[test]
fn a_large_row_set_draws_every_row() {
    let mut r = renderer();
    let n = 200_000;
    points(&mut r, n);
    let blue = renderer::Color::from_rgb8(0, 0, 255);
    let count_blue = |image: &[u8]| {
        image
            .chunks_exact(4)
            .filter(|p| p[2] > 200 && p[0] < 60 && p[1] < 60)
            .count()
    };
    let mut drawn = [0; 2];
    for (slot, len) in drawn.iter_mut().zip([n / 2, n]) {
        // The last `len` rows, in reverse order.
        let rows = (0..n as u32).rev().take(len).collect::<Vec<_>>();
        r.upsert_row_set("sel", &RowSetSource { rows: &rows })
            .unwrap();
        let mut config = fitted(n);
        config.picked_data = Some(DataSelectionsConfig::new().with_highlight_color(blue));
        let id = r
            .register_chart(
                config,
                vec![highlighted(markers("a", "x", "y", RED), "sel")],
            )
            .unwrap();
        *slot = count_blue(&export(&mut r, id, 1.0));
    }
    assert!(
        drawn[0] > 0 && drawn[1] > drawn[0],
        "half the rows ring part of the plot, every row more of it: {drawn:?}"
    );
}

/// A picked point's ring and a row set's rings, on markers and on a line,
/// are as wide in logical pixels in a 2x export as at 1x.
#[test]
fn point_highlights_keep_their_width_at_2x() {
    let mut r = renderer();
    points(&mut r, 12);
    for (name, series) in [
        ("markers", markers("a", "x", "y", RED)),
        ("line", line("a")),
    ] {
        harness::check_highlight_scales(
            name,
            &mut r,
            &fitted(12),
            &series,
            &[],
            point_ref("a", 2),
            Some(&[2, 9]),
        );
    }
}
