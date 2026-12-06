#![cfg(target_arch = "wasm32")]
//! The lighting of a 3D panel (#564) through the WASM wrapper: each effect
//! turned on through the document, compiled on demand by the browser's
//! queue without holding the series back, the frame complete once the
//! lighting pass is drawn, the typed pick unchanged, the PNG export at 1x
//! and 2x and the document round trip.

use figgy::FiggyChart;
use renderer::view3d::{AmbientOcclusion, DepthCue, Outline3d};
use renderer::{CartoonSeries, CartoonStyle, Config, DataRenderType, SeriesConfig, View3d};
use wasm_bindgen_test::*;

mod support;
use support::canvas_480x320 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

/// Two coil chains crossing in front of each other, so silhouettes overlap
/// and pack: chain 0 along x, chain 1 along y above it.
fn trace() -> [[f64; 4]; 12] {
    let mut rows = [[0.0; 4]; 12];
    for (k, row) in rows.iter_mut().enumerate() {
        *row = if k < 6 {
            [-9.5 + 3.8 * k as f64, 0.0, 0.0, 0.0]
        } else {
            [0.0, -9.5 + 3.8 * (k - 6) as f64, 2.0, 1.0]
        };
    }
    rows
}

fn cartoon() -> SeriesConfig {
    SeriesConfig::cartoon("trace", "cx", "cy", "cz", "ss").with_render_type(
        DataRenderType::Cartoon(
            CartoonSeries::new("ss")
                .with_chain(Some("chain".into()))
                .with_style(Some(CartoonStyle::new().with_tube_radius(1.2))),
        ),
    )
}

fn at(config: &Config, p: [f64; 3]) -> (f32, f32) {
    let t = |v: f64, axis: &renderer::config::AxisOptions| (v - axis.min) / (axis.max - axis.min);
    let q = config
        .project_3d([
            t(p[0], &config.bottom_x),
            t(p[1], &config.left_y),
            t(p[2], &config.right_y),
        ])
        .unwrap();
    (q[0] as f32, q[1] as f32)
}

#[wasm_bindgen_test(async)]
async fn each_effect_draws_through_the_queue_and_keeps_picks() {
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    let rows = trace();
    for (k, id) in ["cx", "cy", "cz", "chain"].into_iter().enumerate() {
        let values: Vec<f64> = rows.iter().map(|r| r[k]).collect();
        chart.register_column_f64(id, &values).unwrap();
    }
    chart.register_column_f64("ss", &[0.0; 12]).unwrap();
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = -14.0;
        axis.max = 14.0;
    }
    config.legend.visible = false;
    config.picked_data = None;
    let base = View3d::default();
    let views = [
        ("off", base.clone()),
        ("cue", base.clone().with_depth_cue(Some(DepthCue::new()))),
        ("outline", base.clone().with_outline(Some(Outline3d::new()))),
        (
            "occlusion",
            base.clone()
                .with_ambient_occlusion(Some(AmbientOcclusion::new())),
        ),
        (
            "all",
            base.with_depth_cue(Some(DepthCue::new()))
                .with_outline(Some(Outline3d::new().with_width(1.5)))
                .with_ambient_occlusion(Some(AmbientOcclusion::new())),
        ),
    ];
    config.set_view_3d(Some(View3d::default()));
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![cartoon()]).unwrap())
        .unwrap();
    let mut off_png: Option<Vec<u8>> = None;
    let mut off_pick = None;
    for (name, view) in views {
        config.set_view_3d(Some(view.clone()));
        chart
            .set_config_json(&serde_json::to_string(&config).unwrap())
            .unwrap();
        // The first frame draws the series at once, with or without the
        // lighting pass; the frame is complete once the pass is drawn.
        chart.frame().unwrap();
        chart.first_frame_ready().await.unwrap();
        assert!(chart.frame_complete(), "{name}");
        let status = support::value(&chart.pipeline_status().unwrap());
        assert_eq!(status["screen"]["failed"], 0, "{name}: {status}");

        // The document round trip keeps the effect.
        let read: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
        assert_eq!(read.view_3d(), Some(&view), "{name}");

        // The typed pick answers the same residue as with the effects off.
        let (px, py) = at(&read, [rows[2][0] + 0.6, rows[2][1], rows[2][2]]);
        let picked = support::value(&chart.pick_data(px, py, 4.0).await.unwrap());
        assert_eq!(picked["kind"], "point", "{name}: {picked}");
        match &off_pick {
            None => off_pick = Some(picked),
            Some(off) => assert_eq!(&picked, off, "{name}: the pick moved"),
        }

        // The PNG export at 1x and 2x carries the effect.
        for scale in [1.0f32, 2.0] {
            let png = chart.export_png(scale).await.unwrap().to_vec();
            assert!(png.len() > 1000, "{name} {scale}x");
            if scale == 1.0 {
                match &off_png {
                    None => off_png = Some(png),
                    Some(off) => assert_ne!(&png, off, "{name}: the export is lit"),
                }
            }
        }
    }
}

/// The 3D publication preset (#564) through the wrapper: the chart is lit,
/// the cartoon takes a matte material, the document round trips, and a
/// flat chart reports that nothing was lit.
#[wasm_bindgen_test(async)]
async fn the_publication_preset_lights_the_chart() {
    let mut chart = FiggyChart::create(canvas()).await.unwrap();
    let rows = trace();
    for (k, id) in ["cx", "cy", "cz", "chain"].into_iter().enumerate() {
        let values: Vec<f64> = rows.iter().map(|r| r[k]).collect();
        chart.register_column_f64(id, &values).unwrap();
    }
    chart.register_column_f64("ss", &[0.0; 12]).unwrap();
    let mut config: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    assert!(!chart.apply_publication_3d().unwrap(), "a flat chart");
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = -14.0;
        axis.max = 14.0;
    }
    config.picked_data = None;
    config.set_view_3d(Some(View3d::default()));
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&vec![cartoon()]).unwrap())
        .unwrap();
    assert!(chart.apply_publication_3d().unwrap());
    chart.first_frame_ready().await.unwrap();
    assert!(chart.frame_complete());
    let read: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let view = read.view_3d().unwrap();
    assert_eq!(view.depth_cue, Some(DepthCue::new()));
    assert_eq!(view.outline, Some(Outline3d::new()));
    assert_eq!(view.ambient_occlusion, Some(AmbientOcclusion::new()));
    let series: Vec<SeriesConfig> =
        serde_json::from_str(&chart.get_series_json().unwrap()).unwrap();
    let DataRenderType::Cartoon(cartoon) = &series[0].render_type else {
        panic!("a cartoon")
    };
    let style = cartoon.style.as_ref().unwrap();
    assert_eq!(style.material, renderer::Material::Matte);
    assert_eq!(style.gloss, renderer::preset::PUBLICATION_3D_GLOSS);
    assert_eq!(style.tube_radius, 1.2, "the other style fields are kept");
    let png = chart.export_png(2.0).await.unwrap();
    assert!(png.length() > 1000);
}
