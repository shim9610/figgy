//! `Renderer::remove_columns` (#794): many columns removed in one
//! transaction, with the cascade `remove_column` has for one.
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;

use std::time::Instant;

use harness::{data_to_px, markers, renderer_with, show_for_pick};
use renderer::layout::Rect;
use renderer::{Chart, Color, Config, GpuPickRequest, PickedData, Renderer, SeriesConfig};

fn config() -> Config {
    let mut config = renderer::default::default_config();
    config.bottom_x.min = -1.0;
    config.bottom_x.max = 4.0;
    config.left_y.min = -1.0;
    config.left_y.max = 4.0;
    config
}

fn export_registered(r: &mut Renderer, id: renderer::ChartId, scale: f32) -> renderer::RasterImage {
    let chart = Chart::new(r.chart(id).unwrap().config().clone());
    let series = r.chart(id).unwrap().series().to_vec();
    harness::export(r, &chart, &series, scale)
}

/// Three groups on two charts. `remove_columns(&["g1", "g3"])` leaves the
/// pool, both charts and their images (1x and 2x) as two `remove_column`
/// calls do.
#[test]
fn remove_columns_equals_removing_one_at_a_time() {
    let colors = [
        Color::new(1.0, 0.0, 0.0, 1.0),
        Color::new(0.0, 0.6, 0.0, 1.0),
        Color::new(0.0, 0.0, 1.0, 1.0),
    ];
    let build = || {
        let mut r = renderer_with(4 * 1024 * 1024);
        r.add_column("x", &vec![0.0, 1.0, 2.0, 3.0]).unwrap();
        for (g, offset) in [("g1", 0.0), ("g2", 1.0), ("g3", 2.0)] {
            r.add_column(g, &vec![offset, offset + 0.5, offset, offset + 0.5])
                .unwrap();
        }
        let a = r
            .register_chart(
                config(),
                vec![
                    markers("s1", "x", "g1", colors[0]),
                    markers("s2", "x", "g2", colors[1]),
                ],
            )
            .unwrap();
        let b = r
            .register_chart(config(), vec![markers("s3", "x", "g3", colors[2])])
            .unwrap();
        (r, a, b)
    };
    let (mut batch, a1, b1) = build();
    let (mut single, a2, b2) = build();
    assert_eq!(batch.remove_columns(&["g1", "g3"]).unwrap(), 2);
    assert!(single.remove_column("g1").unwrap());
    assert!(single.remove_column("g3").unwrap());

    let ids = |r: &Renderer| {
        let mut ids: Vec<String> = r.logical_column_ids().map(str::to_owned).collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(&batch), ["g2", "x"]);
    assert_eq!(ids(&batch), ids(&single));
    for (x, y) in [(a1, a2), (b1, b2)] {
        assert_eq!(
            batch.chart(x).unwrap().series(),
            single.chart(y).unwrap().series()
        );
    }
    assert_eq!(batch.chart(a1).unwrap().series().len(), 1);
    assert!(batch.chart(b1).unwrap().series().is_empty());
    for scale in [1.0, 2.0] {
        for (x, y) in [(a1, a2), (b1, b2)] {
            let left = export_registered(&mut batch, x, scale);
            let right = export_registered(&mut single, y, scale);
            assert_eq!(left.width, right.width);
            assert!(left.rgba == right.rgba, "{scale}x images differ");
        }
    }
    // The pool is one generation step ahead of where it was, not two.
    let (mut fresh, _, _) = build();
    let before = fresh.pool().generation();
    fresh.remove_columns(&["g1", "g3"]).unwrap();
    assert_eq!(fresh.pool().generation(), before.wrapping_add(1));
}

/// A chart with 2,048 groups (#794): one call removes every group column
/// and series; the time against one call per column is logged.
#[test]
fn remove_columns_removes_2048_groups_in_one_call() {
    const GROUPS: usize = 2048;
    let names: Vec<String> = (0..GROUPS).map(|g| format!("group.{g}")).collect();
    let build = || {
        let mut r = renderer_with(64 * 1024 * 1024);
        r.add_column("x", &vec![0.0, 1.0]).unwrap();
        let mut series = Vec::with_capacity(GROUPS);
        for (g, name) in names.iter().enumerate() {
            r.add_column(name, &vec![g as f64, g as f64 + 1.0]).unwrap();
            series.push(markers(name, "x", name, Color::new(0.2, 0.3, 0.4, 1.0)));
        }
        let id = r.register_chart(config(), series).unwrap();
        (r, id)
    };
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();

    let (mut r, id) = build();
    let start = Instant::now();
    assert_eq!(r.remove_columns(&refs).unwrap(), GROUPS);
    let batch = start.elapsed();
    assert!(r.chart(id).unwrap().series().is_empty());
    let ids: Vec<&str> = r.logical_column_ids().collect();
    assert_eq!(ids, ["x"]);
    // The chart still draws.
    let _ = export_registered(&mut r, id, 1.0);

    let (mut r, id) = build();
    let start = Instant::now();
    for name in &refs {
        assert!(r.remove_column(name).unwrap());
    }
    let single = start.elapsed();
    assert!(r.chart(id).unwrap().series().is_empty());
    eprintln!("remove {GROUPS} columns: one call {batch:?}, one call each {single:?}");
}

/// A chart whose picker is active (it answered a pick) loses one of two
/// series: the next pick answers from the series that stays.
#[test]
fn remove_columns_keeps_the_active_picker_current() {
    let mut r = renderer_with(4 * 1024 * 1024);
    r.add_column("x", &vec![0.0, 3.0]).unwrap();
    r.add_column("low", &vec![0.0, 0.0]).unwrap();
    r.add_column("high", &vec![3.0, 3.0]).unwrap();
    let config = config();
    let id = r
        .register_chart(
            config.clone(),
            vec![
                markers("low", "x", "low", Color::new(1.0, 0.0, 0.0, 1.0)),
                markers("high", "x", "high", Color::new(0.0, 0.0, 1.0, 1.0)),
            ],
        )
        .unwrap();
    let panel = config.chart_area.0;
    let chart = Chart::new(config.clone());
    let pick = |r: &mut Renderer, at: (f64, f64)| {
        let request = GpuPickRequest::new(
            [at.0 as f32, at.1 as f32],
            Rect {
                x: 0,
                y: 0,
                width: (panel.x + panel.width) as u32,
                height: (panel.y + panel.height) as u32,
            },
            1.0,
            6.0,
        );
        show_for_pick(r, id, &request);
        test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap()
    };
    let low = data_to_px(&chart, 0.0, 0.0, 1.0);
    let high = data_to_px(&chart, 3.0, 3.0, 1.0);
    assert!(
        matches!(pick(&mut r, low), Some(PickedData::Point { ref series_id, .. }) if series_id == "low")
    );
    assert_eq!(r.remove_columns(&["low"]).unwrap(), 1);
    assert_eq!(pick(&mut r, low), None);
    assert!(
        matches!(pick(&mut r, high), Some(PickedData::Point { ref series_id, .. }) if series_id == "high")
    );
    let _: &[SeriesConfig] = r.chart(id).unwrap().series();
}
