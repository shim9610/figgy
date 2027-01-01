//! The egui-wgpu paint callback of every widget.

use renderer::ViewOptions;

use crate::context::FiggyState;
use crate::slot::WidgetSlot;

/// One widget's paint callback for one frame.
pub(crate) struct FiggyPaint {
    pub(crate) key: egui::Id,
}

impl egui_wgpu::CallbackTrait for FiggyPaint {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(state) = callback_resources.get_mut::<FiggyState>() else {
            return Vec::new();
        };
        let FiggyState {
            renderer, widgets, ..
        } = state;
        let Some(slot) = widgets.get_mut(&self.key) else {
            return Vec::new();
        };
        let result = prepare_slot(renderer, slot);
        slot.prepare_error = result.err();
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        // Shared access is enough: `paint_prepared_to` takes `&self`.
        let Some(state) = callback_resources.get::<FiggyState>() else {
            return;
        };
        let Some((slot, prepared)) = state
            .widgets
            .get(&self.key)
            .and_then(|slot| Some((slot, slot.prepared.as_ref()?)))
        else {
            return;
        };
        let target = paint_target(&info).with_offset(slot.offset_px);
        // A stale token (an invalidating call between prepare and paint)
        // skips this frame; the next prepare issues a fresh one. The error
        // cannot reach the host from here, and the widget asks for the next
        // frame while it has no current token.
        let _skipped_when_stale = state
            .renderer
            .paint_prepared_to(render_pass, target, prepared);
    }
}

/// Where a paint callback draws: egui's target with the callback's clip
/// rectangle (a scroll area's, a window's), in physical pixels. The
/// renderer sets the pass's scissor itself and intersects it with this
/// clip ([#581](https://github.com/shim9610/figgy/issues/581)), so a widget egui clips is cut, not drawn over its
/// surroundings.
pub(crate) fn paint_target(info: &egui::PaintCallbackInfo) -> renderer::PaintTarget {
    let clip = info.clip_rect_in_pixels();
    renderer::PaintTarget::new((info.screen_size_px[0], info.screen_size_px[1])).with_clip_at(
        [clip.left_px, clip.top_px],
        (clip.width_px.max(0) as u32, clip.height_px.max(0) as u32),
    )
}

/// Prepares one widget's chart inside its own frame guard, which ends the
/// frame when it drops at the end of the callback: egui records no figgy
/// command until every callback has prepared, and it submits each frame
/// before the next one prepares, so nothing recorded refers to what the
/// guard retires (USAGE "Frames").
pub(crate) fn prepare_slot(
    renderer: &mut renderer::Renderer,
    slot: &mut WidgetSlot,
) -> Result<(), renderer::FiggyError> {
    slot.prepared = None;
    let target = slot.target;
    // The chart's own area: the widget's panel for a plot, the main
    // panel's part of it for a figure whose docked panels take the rest.
    // A chart drawn on a display (plot items over a map, whose document is
    // in points) is placed as the renderer draws it, at its scale.
    let (panel, scale) = shown(renderer, target)?;
    let view = match slot.view.as_mut() {
        Some(view) => view,
        None => {
            // The view is created once from the shown document; later
            // prepares redraw it from the stored chart when it changed.
            let chart = renderer::Chart::as_given(shown_config(renderer, target)?);
            slot.view.insert(renderer.create_chart_view(
                &chart,
                panel,
                ViewOptions::new().with_display_scale(scale),
            )?)
        }
    };
    // The annotation overlay carries the widget's annotation selection and
    // snap guides.
    let pointer = &slot.pointer;
    if view.annotation_selected() != pointer.selected_annotation
        || view.annotation_snap_guides() != pointer.annotation_guides
    {
        let chart = renderer::Chart::as_given(shown_config(renderer, target)?);
        renderer.refresh_annotations(
            view,
            &chart,
            panel,
            renderer::AnnotationRefresh::new()
                .with_selected(pointer.selected_annotation)
                .with_guides(pointer.annotation_guides),
        )?;
    }
    let mut frame = renderer.begin_frame();
    let prepared = target.prepare(&mut frame, view);
    drop(frame);
    slot.prepared = Some(prepared?);
    Ok(())
}

/// Where `target` is drawn and at what scale: a chart with a display
/// (`ChartMut::set_display`) where the renderer places it, any other at
/// its own area at scale 1.
fn shown(
    renderer: &renderer::Renderer,
    target: crate::slot::Target,
) -> Result<(renderer::layout::Rect, f32), renderer::FiggyError> {
    Ok(match target {
        crate::slot::Target::Chart(id) => {
            let (_, panel, scale) = renderer.chart(id)?.display_config();
            (panel, scale)
        }
        crate::slot::Target::Monotonic(_) => (target.config(renderer)?.chart_area.0, 1.0),
    })
}

/// The document `target` is drawn from (`shown`).
fn shown_config(
    renderer: &renderer::Renderer,
    target: crate::slot::Target,
) -> Result<renderer::Config, renderer::FiggyError> {
    Ok(match target {
        crate::slot::Target::Chart(id) => renderer.chart(id)?.display_config().0.into_owned(),
        crate::slot::Target::Monotonic(_) => target.config(renderer)?.clone(),
    })
}
