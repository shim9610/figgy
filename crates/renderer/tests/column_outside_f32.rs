//! A column value outside f32's range is refused (#609). The pool holds
//! each value as an f32 `(hi, lo)` pair, so a finite f64 past about 3.4e38
//! would read as infinite and one below about 1.4e-45 as zero: the chart
//! would draw and pick something other than the host's data. Every
//! resident upload path refuses such a value with an error that names the
//! column, the index and the value, and changes nothing; f32's own edges,
//! NaN and the infinities upload as before.
#![cfg(feature = "helpers")]

use renderer::{
    BOX_PLOT_RECORD, ColumnSource, FiggyError, RaggedSource, RecordSource, Renderer,
    StreamColumnSource, StreamEncoding,
};

fn renderer() -> Renderer {
    Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer")
}

/// `values` of length `n` with `value` at `at`: past one writer block (512
/// values), so the block write finds it in a later block.
fn with(n: usize, at: usize, value: f64) -> Vec<f64> {
    let mut values: Vec<f64> = (0..n).map(|i| i as f64 * 0.5).collect();
    values[at] = value;
    values
}

/// The error names the column, the index and the value, and is a pool
/// error, as the other refusals of a source's writes are.
fn assert_refused(error: FiggyError, column: &str, index: usize, value: &str) {
    let text = error.to_string();
    assert!(matches!(error, FiggyError::Pool(_)), "{text}");
    assert!(text.contains(&format!("{column:?}")), "{text}");
    assert!(text.contains(&format!("at index {index} ")), "{text}");
    assert!(text.contains(&format!("value {value} ")), "{text}");
    assert!(text.contains("f32"), "{text}");
}

#[test]
fn values_outside_f32_are_refused_at_registration() {
    let mut renderer = renderer();
    for (value, shown, reads) in [
        (1e300, "1e300", "infinite"),
        (-1e300, "-1e300", "infinite"),
        (1e-300, "1e-300", "zero"),
        (-1e-300, "-1e-300", "zero"),
        (f64::MAX, "1.7976931348623157e308", "infinite"),
    ] {
        let values = with(1300, 1027, value);
        let error = renderer.add_column("y", &values).unwrap_err();
        assert!(error.to_string().contains(reads), "{error}");
        assert_refused(error, "y", 1027, shown);
        let error = renderer.add_hilo_column("y", &values).unwrap_err();
        assert_refused(error, "y", 1027, shown);
        let optional: Vec<Option<f64>> = values.iter().map(|&v| Some(v)).collect();
        let error = renderer.add_column("y", &optional).unwrap_err();
        assert_refused(error, "y", 1027, shown);
        assert!(renderer.pool().slot("y").is_none(), "nothing registered");
    }
}

#[test]
fn a_refused_upsert_keeps_the_column_it_would_replace() {
    let mut renderer = renderer();
    let old = with(40, 0, 2.0);
    renderer.upsert_column("y", &old).unwrap();
    let revision = renderer.column_revision("y");
    let (min, max) = {
        let slot = renderer.pool().slot("y").unwrap();
        (slot.min, slot.max)
    };
    let error = renderer
        .upsert_column("y", &with(40, 7, 1e300))
        .unwrap_err();
    assert_refused(error, "y", 7, "1e300");
    let error = renderer
        .upsert_hilo_column("y", &with(40, 9, -1e-300))
        .unwrap_err();
    assert_refused(error, "y", 9, "-1e-300");
    assert_eq!(renderer.column_revision("y"), revision);
    let slot = renderer.pool().slot("y").unwrap();
    assert_eq!((slot.len_values, slot.min, slot.max), (40, min, max));
}

#[test]
fn a_batch_with_a_value_outside_f32_registers_nothing() {
    let mut renderer = renderer();
    let x = with(600, 0, 0.0);
    let y = with(600, 599, 1e39);
    let error = renderer
        .add_columns(&[("x", &x as &dyn ColumnSource), ("y", &y)])
        .unwrap_err();
    assert_refused(error, "y", 599, "1e39");
    assert!(renderer.pool().slot("x").is_none());
    assert!(renderer.pool().slot("y").is_none());

    // A record field and a ragged column's values take the batch's
    // staging write, member by member.
    let fields: [Vec<f64>; 5] = std::array::from_fn(|k| with(3, 1, k as f64));
    let mut bad = fields.clone();
    bad[2][1] = 1e300;
    let names = ["median", "q1", "q3", "whisker_low", "whisker_high"];
    let named: [(&str, &dyn ColumnSource); 5] =
        std::array::from_fn(|k| (names[k], &bad[k] as &dyn ColumnSource));
    let error = renderer
        .upsert_record(
            "box",
            &RecordSource {
                schema: BOX_PLOT_RECORD,
                fields: &named,
            },
        )
        .unwrap_err();
    let text = error.to_string();
    assert!(
        text.contains("at index 1 ") && text.contains("1e300"),
        "{text}"
    );
    let (values, offsets) = (vec![1.0, 1e-300, 3.0], vec![0.0, 1.0, 3.0]);
    let error = renderer
        .upsert_ragged(
            "rag",
            &RaggedSource {
                values: &values,
                offsets: &offsets,
            },
        )
        .unwrap_err();
    let text = error.to_string();
    assert!(
        text.contains("at index 1 ") && text.contains("1e-300"),
        "{text}"
    );
}

#[test]
fn a_chunk_with_a_value_outside_f32_is_refused_and_the_upload_continues() {
    let mut renderer = renderer();
    let mut upload = renderer
        .begin_column_upload("y", 6, StreamEncoding::HiLoF32, None)
        .unwrap();
    let first = [1.0, 2.0, 3.0];
    upload
        .write_range(0, StreamColumnSource::HiLo(&first.as_slice()))
        .unwrap();
    let bad = [4.0, 1e300, 6.0];
    let error = upload
        .write_range(3, StreamColumnSource::HiLo(&bad.as_slice()))
        .unwrap_err();
    let text = error.to_string();
    assert!(
        matches!(&error, FiggyError::InvalidColumnUpload { id, .. } if id == "y"),
        "{text}"
    );
    assert!(text.contains("f32"), "{text}");
    // The refused chunk is not kept: the same range is written again.
    assert_eq!(upload.written(), 3);
    let good = [4.0, 5.0, 6.0];
    upload
        .write_range(3, StreamColumnSource::HiLo(&good.as_slice()))
        .unwrap();
    renderer.commit_column_upload(upload).unwrap();
    let slot = renderer.pool().slot("y").unwrap();
    assert_eq!((slot.min, slot.max), (1.0, 6.0));
}

/// f32's own edges, zeros, NaN and the infinities upload as before: NaN
/// and the infinities are gaps.
#[test]
fn values_inside_f32_and_gaps_still_upload() {
    let mut renderer = renderer();
    let smallest = f32::from_bits(1) as f64;
    let values = vec![
        f32::MAX as f64,
        -(f32::MAX as f64),
        f32::MIN_POSITIVE as f64,
        smallest,
        0.0,
        -0.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    renderer.add_column("y", &values).unwrap();
    renderer.add_hilo_column("h", &values).unwrap();
    for id in ["y", "h"] {
        let slot = renderer.pool().slot(id).unwrap();
        assert_eq!((slot.min, slot.max), (-(f32::MAX as f64), f32::MAX as f64));
        assert_eq!(slot.min_positive, Some(smallest));
    }
}
