//! The state of a chart the page adds (#722).

use super::*;

/// A new chart's state on `renderer` at surface size `(w, h)`: its
/// registered chart, shown scaled to the surface, and its view (#722).
pub(in crate::web) fn new_chart_state(
    renderer: &mut WindowedRenderer<'static>,
    (w, h): (u32, u32),
) -> Result<ChartState, JsValue> {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    });
    // A new chart keeps its layout fitted to what it holds (#357): the
    // registration fits it, and every edit call fits it again, until the
    // user moves part of it. `frame()` and the exports never fit.
    config.layout_state = renderer::LayoutState::Fitted;
    let chart_id = renderer
        .register_chart(config.clone(), Vec::new())
        .map_err(js_err)?;
    // The canvas shows the document scaled to its surface (#160).
    renderer
        .chart_mut(chart_id)
        .and_then(|mut chart| chart.set_display(Some((w, h))))
        .map_err(js_err)?;
    let chart = Chart::new(config);
    let view = renderer
        .create_chart_view(
            &chart,
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
            renderer::ViewOptions::new(),
        )
        .map_err(js_err)?;

    Ok(ChartState {
        chart_id,
        view,
        surface_size: (w, h),
        legend_auto_managed: true,
        color_seq: 0,
        hitmap: HitMap::standard_chart(),
        hitmap_layer: (renderer::LayerRef::Base, 0, None, 0, None),
        hitmap_categories: Vec::new(),
        dragging: false,
        drag_pointer: [0.0; 2],
        drag_snap: renderer::layout::DragSnap::off(),
        snap_modifier: false,
        annotation_guides: renderer::layout::SnapGuides::NONE,
        resizing: None,
        // A new series takes the default palette's next colour (#357).
        cycle: renderer::ColorCycle::DEFAULT,
        clear_color: Color::WHITE,
        view_dirty: false,
        redraw_pending: true,
        last_presented_stamp: None,
        selected_annotation: None,
        annotation_selection_dirty: false,
        annotation_pointer: false,
        value_label_pointer: false,
        link_exit_limit: None,
        display_held: false,
        feynman_pointer: None,
        plot_resize: None,
        plot_resize_request: None,
        monotonic: None,
    })
}

/// Remove what a chart's state holds in `renderer`: its registered chart
/// and, when it shows one, its monotonic chart (#722).
pub(in crate::web) fn remove_chart_state(
    renderer: &mut WindowedRenderer<'static>,
    state: ChartState,
) -> Result<(), JsValue> {
    #[cfg(feature = "monotonic")]
    if let Some(id) = state.monotonic {
        renderer
            .monotonic_chart(id)
            .and_then(|chart| chart.remove())
            .map_err(js_err)?;
    }
    renderer
        .chart_mut(state.chart_id)
        .and_then(|chart| chart.remove())
        .map_err(js_err)
}
