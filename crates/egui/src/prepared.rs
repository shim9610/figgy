//! [`PreparedChart`]: the escape hatch that paints any chart the host
//! prepares itself.

use std::hash::Hash;

use renderer::layout::Rect;
use renderer::{FrameGuard, PreparedFrame, Renderer};

use crate::paint::FiggyPaint;
use crate::response::PlotResponse;
use crate::shell::panel_px;
use crate::slot::{SlotKind, WidgetSlot};
use crate::{Error, FiggyContext};

/// A chart the host prepares itself, for [`PreparedChart`].
///
/// `prepare` runs inside the plot's paint callback, in a frame guard the
/// widget opens and closes around it: prepare the chart into `panel_px`
/// (the widget's rect in the target's physical pixels) and return the
/// token. The widget records it in its paint.
pub trait PrepareChart: Send + Sync + 'static {
    /// Prepares this frame's draw of the chart at `panel_px`.
    fn prepare(
        &mut self,
        frame: &mut FrameGuard<'_>,
        panel_px: Rect,
    ) -> renderer::Result<PreparedFrame>;
}

/// The escape hatch: paints any chart the host prepares itself through
/// [`PrepareChart`], such as a polar, ternary or 3D chart, a radial chart
/// or a streamed display. The host owns that chart and its interactions.
#[derive(Clone, Copy, Debug)]
pub struct PreparedChart {
    id: egui::Id,
}

impl PreparedChart {
    /// A prepared chart with the id `id_salt`.
    pub fn new(id_salt: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id: egui::Id::unique(id_salt),
        }
    }

    /// Draws the chart in the space `ui` has left; `init` makes the preparer
    /// the first time the chart is shown. The response's pointer
    /// coordinates are the egui response's (points); multiply by
    /// `pixels_per_point` for the chart's physical pixels.
    pub fn show<T: PrepareChart>(
        self,
        ui: &mut egui::Ui,
        init: impl FnOnce() -> T,
    ) -> PlotResponse<()> {
        let pixels_per_point = ui.ctx().pixels_per_point();
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let panel = panel_px(rect, pixels_per_point);
        let error = match FiggyContext::get(ui.ctx()) {
            None => Some(Error::NotInstalled),
            Some(figgy) => figgy
                .with_state(|state| {
                    let slot = state
                        .widgets
                        .entry(self.id)
                        .or_insert_with(|| WidgetSlot::new(SlotKind::Prepared(Box::new(init()))));
                    slot.panel_px = panel;
                    slot.pixels_per_point = pixels_per_point;
                    slot.prepare_error.take().map(Error::Figgy)
                })
                .unwrap_or_else(Some),
        };
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            FiggyPaint { key: self.id },
        ));
        PlotResponse {
            inner: (),
            response,
            id: self.id,
            plot_rect: None,
            bounds: None,
            pointer: None,
            hovered: None,
            selected: None,
            error,
        }
    }

    /// Runs `f` with the preparer of the chart `id` and the renderer.
    pub fn with<T: PrepareChart, R>(
        ctx: &egui::Context,
        id: egui::Id,
        f: impl FnOnce(&mut T, &mut Renderer) -> R,
    ) -> Result<R, Error> {
        let figgy = FiggyContext::get(ctx).ok_or(Error::NotInstalled)?;
        figgy.with_state(|state| {
            let crate::context::FiggyState { renderer, widgets } = state;
            match widgets.get_mut(&id).map(|slot| &mut slot.kind) {
                Some(SlotKind::Prepared(preparer)) => preparer
                    .as_any_mut()
                    .downcast_mut::<T>()
                    .map(|preparer| f(preparer, renderer))
                    .ok_or(Error::UnknownWidget),
                _ => Err(Error::UnknownWidget),
            }
        })?
    }
}
