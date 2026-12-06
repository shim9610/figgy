//! The egui-wgpu paint callback of every widget.

use renderer::ViewOptions;

use crate::context::{FiggyState, WidgetKey};
use crate::slot::{SlotKind, WidgetSlot};

/// One widget's paint callback for one frame.
pub(crate) struct FiggyPaint {
    pub(crate) key: WidgetKey,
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
        let FiggyState { renderer, widgets } = state;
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
        // Shared access is enough: `paint_prepared` takes `&self`.
        let Some(state) = callback_resources.get::<FiggyState>() else {
            return;
        };
        let Some(prepared) = state
            .widgets
            .get(&self.key)
            .and_then(|slot| slot.prepared.as_ref())
        else {
            return;
        };
        let target = (info.screen_size_px[0], info.screen_size_px[1]);
        // A stale token (an invalidating call between prepare and paint)
        // skips this frame; the next prepare issues a fresh one. The error
        // cannot reach the host from here, and the widget asks for the next
        // frame while it has no current token.
        let _skipped_when_stale = state.renderer.paint_prepared(render_pass, target, prepared);
    }
}

/// Prepares one widget's chart inside its own frame guard, which ends the
/// frame when it drops at the end of the callback: egui records no figgy
/// command until every callback has prepared, and it submits each frame
/// before the next one prepares, so nothing recorded refers to what the
/// guard retires (USAGE "Frames").
fn prepare_slot(
    renderer: &mut renderer::Renderer,
    slot: &mut WidgetSlot,
) -> Result<(), renderer::FiggyError> {
    slot.prepared = None;
    let panel = slot.panel_px;
    match &mut slot.kind {
        SlotKind::Registered(target) => {
            let target = *target;
            let view = match slot.view.as_mut() {
                Some(view) => view,
                None => {
                    // The view is created once from the stored document;
                    // later prepares redraw it from the stored chart when it
                    // changed.
                    let chart = renderer::Chart::as_given(target.config(renderer)?.clone());
                    slot.view.insert(renderer.create_chart_view(
                        &chart,
                        panel,
                        ViewOptions::new(),
                    )?)
                }
            };
            // The annotation overlay carries the widget's annotation
            // selection and snap guides.
            let pointer = &slot.pointer;
            if view.annotation_selected() != pointer.selected_annotation
                || view.annotation_snap_guides() != pointer.annotation_guides
            {
                let chart = renderer::Chart::as_given(target.config(renderer)?.clone());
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
        }
        SlotKind::Prepared(preparer) => {
            let mut frame = renderer.begin_frame();
            let prepared = preparer.prepare(&mut frame, panel);
            drop(frame);
            slot.prepared = Some(prepared?);
        }
    }
    Ok(())
}
