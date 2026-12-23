//! `Renderer::read_column_words` (#497): the host's readback of selected
//! value words, the copy the browser wrapper's selection details and the
//! playground's value labels make. Only the requested words leave the GPU
//! pool, one per read and in order; a record field and a triangle index
//! column are named by `record_field_handle` and `triangle_indices_handle`;
//! a stale handle and an index past a column's end are refused before any
//! GPU work; the request length has no cap (rule 10).
#![cfg(feature = "helpers")]

#[path = "support/gpu.rs"]
mod test_gpu;

use renderer::{BOX_PLOT_RECORD, ColumnSource, FiggyError, RecordSource, Renderer, TriangleSource};

/// A scalar column's value from its stored `(hi, lo)` f32 pair.
fn value(word: [u8; 8]) -> f64 {
    let [h0, h1, h2, h3, l0, l1, l2, l3] = word;
    f64::from(f32::from_le_bytes([h0, h1, h2, h3]))
        + f64::from(f32::from_le_bytes([l0, l1, l2, l3]))
}

/// A triangle index column's entry: the first `u32` lane of its word.
fn index(word: [u8; 8]) -> u32 {
    let [i0, i1, i2, i3, ..] = word;
    u32::from_le_bytes([i0, i1, i2, i3])
}

fn renderer() -> Renderer {
    Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer")
}

#[test]
fn a_record_field_reads_its_values() {
    let mut r = renderer();
    let fields: [Vec<f64>; 5] = std::array::from_fn(|k| {
        (0..4)
            .map(|row| k as f64 * 10.0 + row as f64 + 0.25)
            .collect()
    });
    let names = ["median", "q1", "q3", "whisker_low", "whisker_high"];
    let named: [(&str, &dyn ColumnSource); 5] =
        std::array::from_fn(|k| (names[k], &fields[k] as &dyn ColumnSource));
    r.upsert_record(
        "box",
        &RecordSource {
            schema: BOX_PLOT_RECORD,
            fields: &named,
        },
    )
    .unwrap();

    let q3 = r.record_field_handle("box", "q3").expect("q3 is supplied");
    let median = r
        .record_field_handle("box", "median")
        .expect("median is supplied");
    let words = r
        .read_column_words_blocking(&[(q3, 3), (median, 0), (q3, 1)])
        .unwrap();
    let values: Vec<f64> = words.into_iter().map(value).collect();
    assert_eq!(values, [fields[2][3], fields[0][0], fields[2][1]]);

    // The async read answers the same.
    let words = test_gpu::block_on(r.read_column_words(&[(q3, 3), (median, 0)])).unwrap();
    assert_eq!(
        words.into_iter().map(value).collect::<Vec<_>>(),
        [fields[2][3], fields[0][0]]
    );

    // An optional field that was not supplied, a field the schema lacks and
    // an unknown record have no handle.
    assert!(r.record_field_handle("box", "mean").is_none());
    assert!(r.record_field_handle("box", "no_such_field").is_none());
    assert!(r.record_field_handle("no_such_record", "q3").is_none());
}

#[test]
fn a_triangle_index_column_reads_its_indices() {
    let mut r = renderer();
    let indices = vec![0.0, 1.0, 2.0, 2.0, 1.0, 3.0];
    r.upsert_triangles("mesh", &TriangleSource { indices: &indices })
        .unwrap();
    let handle = r
        .triangle_indices_handle("mesh")
        .expect("registered triangles");
    let reads: Vec<_> = (0..indices.len()).map(|i| (handle, i)).collect();
    let words = r.read_column_words_blocking(&reads).unwrap();
    assert_eq!(
        words.into_iter().map(index).collect::<Vec<_>>(),
        [0, 1, 2, 2, 1, 3]
    );
    assert!(r.triangle_indices_handle("no_such_mesh").is_none());
}

/// A single-lane (f32) column stores 4 bytes per value (#630); its words
/// read as the `(value, 0)` pair a shader decodes, and the last value of a
/// column ending at its region's last byte is read too.
#[test]
fn a_single_lane_column_reads_its_values_as_pairs() {
    let mut r = renderer();
    // 60 values and the 16-byte header fill one 256-byte region exactly.
    let values: Vec<f32> = (0..60).map(|i| i as f32 * 0.5 - 3.25).collect();
    let pairs: Vec<f64> = values.iter().map(|&v| f64::from(v) + 1e9).collect();
    r.upsert_column("f32", &values).unwrap();
    r.upsert_column("f64", &pairs).unwrap();
    let single = r.pool().handle_for("f32").unwrap();
    let pair = r.pool().handle_for("f64").unwrap();
    let reads = [(single, 0), (pair, 59), (single, 59), (single, 7)];
    let words = r.read_column_words_blocking(&reads).unwrap();
    assert_eq!(value(words[0]), f64::from(values[0]));
    assert_eq!(value(words[1]), pairs[59]);
    assert_eq!(value(words[2]), f64::from(values[59]));
    assert_eq!(value(words[3]), f64::from(values[7]));
    for k in [0, 2, 3] {
        assert_eq!(words[k][4..], [0; 4], "the second lane reads 0");
    }
    let past = r.read_column_words_blocking(&[(single, 60)]);
    assert!(
        matches!(
            past,
            Err(FiggyError::ColumnIndexOutOfRange { index: 60, len: 60 })
        ),
        "{past:?}"
    );
}

#[test]
fn a_stale_handle_and_an_index_past_the_end_are_refused() {
    let mut r = renderer();
    r.upsert_column("y", &vec![1.0, 2.0, 3.0]).unwrap();
    let handle = r.pool().handle_for("y").unwrap();

    let past = r.read_column_words_blocking(&[(handle, 0), (handle, 3)]);
    assert!(
        matches!(
            past,
            Err(FiggyError::ColumnIndexOutOfRange { index: 3, len: 3 })
        ),
        "{past:?}"
    );

    // A replacement moves the pool's generation: the old handle is stale.
    r.upsert_column("y", &vec![4.0, 5.0, 6.0, 7.0]).unwrap();
    assert_ne!(handle.generation(), r.pool().generation());
    let stale = r.read_column_words_blocking(&[(handle, 0)]);
    assert!(
        matches!(stale, Err(FiggyError::StaleHandle { .. })),
        "{stale:?}"
    );
    let stale = test_gpu::block_on(r.read_column_words(&[(handle, 0)]));
    assert!(
        matches!(stale, Err(FiggyError::StaleHandle { .. })),
        "{stale:?}"
    );

    // The current handle reads the new values, and an empty request reads
    // nothing.
    let current = r.pool().handle_for("y").unwrap();
    let words = r.read_column_words_blocking(&[(current, 3)]).unwrap();
    assert_eq!(value(words[0]), 7.0);
    assert!(r.read_column_words_blocking(&[]).unwrap().is_empty());
}

#[test]
fn one_call_reads_many_words() {
    // Past any size a fixed readback would hold: every value of a large
    // column, twice, in one request (rule 10).
    const N: usize = 300_000;
    let mut r = renderer();
    let column: Vec<f64> = (0..N).map(|i| i as f64 * 0.5 - 7.0).collect();
    r.upsert_column("big", &column).unwrap();
    let handle = r.pool().handle_for("big").unwrap();
    let reads: Vec<_> = (0..N).rev().chain(0..N).map(|i| (handle, i)).collect();
    let words = r.read_column_words_blocking(&reads).unwrap();
    assert_eq!(words.len(), 2 * N);
    for (word, &(_, i)) in words.iter().zip(&reads) {
        assert_eq!(value(*word), column[i], "value {i}");
    }
}

/// `begin_read_column_words` (#722) submits the read and lets the renderer
/// go: an edit between the begin and the resolve does not reach the words,
/// which are those `read_column_words` returns.
#[test]
fn a_begun_read_resolves_without_the_renderer() {
    let mut r = renderer();
    let values: Vec<f64> = (0..10).map(|i| i as f64 * 1.5 - 3.0).collect();
    let handle = r.upsert_column("x", &values).unwrap();
    let reads = [(handle, 9), (handle, 0), (handle, 4)];
    let expected = r.read_column_words_blocking(&reads).unwrap();
    let read = r.begin_read_column_words(&reads).unwrap();
    let other: Vec<f64> = vec![7.0; 3];
    r.upsert_column("y", &other).unwrap();
    let words = test_gpu::block_on(read.resolve()).unwrap();
    assert_eq!(words, expected);
    let read: Vec<f64> = words.into_iter().map(value).collect();
    assert_eq!(read, [values[9], values[0], values[4]]);
}
