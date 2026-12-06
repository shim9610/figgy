//! The figgy state installed in egui-wgpu's `CallbackResources`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use renderer::{ColumnHandle, ColumnSource, Renderer, RendererDevice};

use crate::Error;
use crate::slot::WidgetSlot;

/// How [`FiggyContext::new`] builds the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct FiggyOptions {
    /// The initial size of the GPU column pool, in bytes. The pool grows
    /// past it as columns are registered; this is a starting size, not a
    /// limit.
    pub column_pool_bytes: u64,
}

impl FiggyOptions {
    /// The options with another initial column pool size.
    pub fn with_column_pool_bytes(self, column_pool_bytes: u64) -> Self {
        Self { column_pool_bytes }
    }
}

impl Default for FiggyOptions {
    fn default() -> Self {
        Self {
            column_pool_bytes: 16 * 1024 * 1024,
        }
    }
}

/// The key of one widget in the registry: an issued number (a process-wide
/// counter with a checked increment, never reused), so a handle of a removed
/// widget or of another context never names a live slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WidgetKey(u64);

static NEXT_WIDGET_KEY: AtomicU64 = AtomicU64::new(1);

impl WidgetKey {
    pub(crate) fn issue() -> Result<Self, Error> {
        NEXT_WIDGET_KEY
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |key| {
                key.checked_add(1)
            })
            .map(Self)
            .map_err(|_| Error::CounterExhausted)
    }
}

/// Everything figgy keeps in egui-wgpu's `CallbackResources`: the renderer
/// and the widget registry. Stored as a plain value: a paint callback's
/// `prepare` gets `&mut` access and its `paint` `&` access, and the split
/// frame API needs no more, so the crate adds no lock (rule 4).
pub(crate) struct FiggyState {
    pub(crate) renderer: Renderer,
    /// The widget registry, the one container the plan names: each widget's
    /// view, prepared token and pointer state.
    pub(crate) widgets: HashMap<WidgetKey, WidgetSlot>,
}

/// A handle on the figgy renderer installed in an egui-wgpu render state.
///
/// [`FiggyContext::new`] installs the renderer once, from eframe's
/// `wgpu_render_state()` (or any [`egui_wgpu::RenderState`]); calling it
/// again on the same render state returns a handle on the installed one. The
/// handle is cheap to clone, and every widget keeps one.
///
/// The renderer lives in the render state's `CallbackResources`. Host code
/// reaches it through egui-wgpu's own guard on its renderer, as the paint
/// callbacks do; do not call these methods from inside an egui-wgpu paint
/// callback.
#[derive(Clone)]
pub struct FiggyContext {
    render_state: egui_wgpu::RenderState,
}

impl std::fmt::Debug for FiggyContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FiggyContext")
            .field("target_format", &self.render_state.target_format)
            .finish_non_exhaustive()
    }
}

impl FiggyContext {
    /// Installs the figgy renderer in `render_state`'s `CallbackResources`,
    /// built on its device, queue and target format, or returns a handle on
    /// the one already installed there.
    pub fn new(
        render_state: &egui_wgpu::RenderState,
        options: FiggyOptions,
    ) -> Result<Self, Error> {
        Self::install(render_state, options, || {
            // `wgpu::Device` and `wgpu::Queue` are reference-counted handles:
            // the clones share the render state's device and queue.
            RendererDevice::new(render_state.device.clone(), render_state.queue.clone())
        })
    }

    /// [`Self::new`] over a device bundle the host built on the render
    /// state's device and queue, such as one that loads a saved pipeline
    /// cache (`RendererDevice::with_pipeline_cache`). Save the cache on exit
    /// from `with_renderer(|r| r.renderer_device().pipeline_cache_data())`.
    pub fn with_device(
        render_state: &egui_wgpu::RenderState,
        gpu: RendererDevice,
        options: FiggyOptions,
    ) -> Result<Self, Error> {
        Self::install(render_state, options, || Ok(gpu))
    }

    fn install(
        render_state: &egui_wgpu::RenderState,
        options: FiggyOptions,
        gpu: impl FnOnce() -> renderer::Result<RendererDevice>,
    ) -> Result<Self, Error> {
        let mut egui_renderer = render_state.renderer.write();
        if egui_renderer
            .callback_resources
            .get::<FiggyState>()
            .is_none()
        {
            let gpu = gpu()?;
            let renderer =
                Renderer::try_new(gpu, render_state.target_format, options.column_pool_bytes)?;
            egui_renderer.callback_resources.insert(FiggyState {
                renderer,
                widgets: HashMap::new(),
            });
        }
        drop(egui_renderer);
        Ok(Self {
            render_state: render_state.clone(),
        })
    }

    /// The render state this context is installed in.
    pub fn render_state(&self) -> &egui_wgpu::RenderState {
        &self.render_state
    }

    /// Runs `f` with the renderer: register or replace columns, read a
    /// chart, export, or any other renderer call. Refused with
    /// [`Error::NotInstalled`] after [`Self::shutdown`].
    pub fn with_renderer<R>(&self, f: impl FnOnce(&mut Renderer) -> R) -> Result<R, Error> {
        self.with_state(|state| f(&mut state.renderer))
    }

    /// Registers column `id` from `source`, the one way per-point data
    /// enters a [`Chart`](crate::Chart) (rule 5). The column's only copy is
    /// the renderer's GPU pool.
    pub fn add_column(&self, id: &str, source: &dyn ColumnSource) -> Result<ColumnHandle, Error> {
        self.with_state(|state| state.renderer.add_column(id, source))?
            .map_err(Error::from)
    }

    /// Waits for the GPU and removes the renderer and every widget from the
    /// render state. Call it from `eframe::App::on_exit`. Widgets of this
    /// context refuse their calls with [`Error::NotInstalled`] afterwards.
    pub fn shutdown(&self) -> Result<(), Error> {
        let removed = self
            .render_state
            .renderer
            .write()
            .callback_resources
            .remove::<FiggyState>();
        match removed {
            Some(state) => state.renderer.wait_idle().map_err(Error::from),
            None => Ok(()),
        }
    }

    /// Runs `f` with the installed state.
    pub(crate) fn with_state<R>(&self, f: impl FnOnce(&mut FiggyState) -> R) -> Result<R, Error> {
        let mut egui_renderer = self.render_state.renderer.write();
        let state = egui_renderer
            .callback_resources
            .get_mut::<FiggyState>()
            .ok_or(Error::NotInstalled)?;
        Ok(f(state))
    }

    /// Runs `f` with the renderer and the slot of widget `key`.
    pub(crate) fn with_slot<R>(
        &self,
        key: WidgetKey,
        f: impl FnOnce(&mut Renderer, &mut WidgetSlot) -> R,
    ) -> Result<R, Error> {
        self.with_state(|state| {
            let slot = state.widgets.get_mut(&key).ok_or(Error::UnknownWidget)?;
            Ok(f(&mut state.renderer, slot))
        })?
    }
}
