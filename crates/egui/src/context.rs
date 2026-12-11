//! The figgy state installed in egui-wgpu's `CallbackResources`, and the
//! handle on it kept in egui's memory.

use std::collections::HashMap;

use renderer::{Renderer, RendererDevice};

use crate::Error;
use crate::slot::WidgetSlot;

/// How [`FiggyContext::install`] builds the renderer.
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

/// Everything figgy keeps in egui-wgpu's `CallbackResources`: the renderer
/// and the plot registry. Stored as a plain value: a paint callback's
/// `prepare` gets `&mut` access and its `paint` `&` access, and the split
/// frame API needs no more, so the crate adds no lock (rule 4).
pub(crate) struct FiggyState {
    pub(crate) renderer: Renderer,
    /// The plot registry, the one container the plan names: each plot's
    /// chart, view, prepared token and pointer state, by the plot's egui
    /// [`egui::Id`].
    pub(crate) widgets: HashMap<egui::Id, WidgetSlot>,
    /// The pie charts, by id: each its radial chart and last frame.
    pub(crate) pies: HashMap<egui::Id, crate::pie::PieSlot>,
    /// Moves whenever plots' GPU memory is freed (a forget, an eviction):
    /// a refused upload is tried again after it moved.
    pub(crate) freed: u64,
    /// The plots and pies evicted to make room (A1), by id, with the data
    /// selection they had: shown again, each uploads from the host's data,
    /// takes its selection back and reports `reloaded`.
    pub(crate) evicted: HashMap<egui::Id, Kept>,
    /// The plots and pies evicted so far (test support).
    pub(crate) evictions: u64,
    /// Each viewport's latest egui frame a widget was shown in. egui can
    /// run two passes in a frame (a discarded one), and each viewport
    /// counts its own frames: a widget's recency is its frame in its own
    /// viewport (A1).
    pub(crate) frames: HashMap<egui::ViewportId, u64>,
    /// The column uploads each plot asked of the renderer, refused ones
    /// included: test support (`test-internals`).
    #[cfg(feature = "test-internals")]
    pub(crate) upload_attempts: HashMap<egui::Id, u64>,
}

/// Where and when a widget was last shown: its viewport and that
/// viewport's egui frame number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShownAt {
    pub(crate) viewport: egui::ViewportId,
    pub(crate) frame: u64,
}

impl ShownAt {
    /// The frame `ctx` is building, in its viewport.
    pub(crate) fn now(ctx: &egui::Context) -> Self {
        Self {
            viewport: ctx.viewport_id(),
            frame: ctx.cumulative_frame_nr(),
        }
    }
}

/// What an evicted widget keeps of its renderer-side state: its data
/// selection.
pub(crate) enum Kept {
    Plot(Option<renderer::DataSelectionsConfig>),
    Pie(Option<renderer::RadialTarget>),
}

impl FiggyState {
    /// Notes that a widget is shown `at`: its viewport's latest frame.
    pub(crate) fn note_shown(&mut self, at: ShownAt) {
        let latest = self.frames.entry(at.viewport).or_insert(at.frame);
        *latest = (*latest).max(at.frame);
    }

    /// How many frames of its viewport have begun since a widget was shown
    /// `at`: 0 shown in the latest frame, 1 in the one before.
    fn frames_since(&self, at: ShownAt) -> u64 {
        self.frames
            .get(&at.viewport)
            .map_or(0, |latest| latest.saturating_sub(at.frame))
    }

    /// Evicts the widget, other than `except`, shown least recently and
    /// not kept alive (A1), `false` when there is none. Only a widget shown
    /// neither in its viewport's latest frame nor in the one before
    /// qualifies: one shown last frame may yet be shown later in this one,
    /// after the plot asking for room (N1).
    pub(crate) fn evict_one(&mut self, except: egui::Id) -> Result<bool, Error> {
        let plot = self
            .widgets
            .iter()
            .filter(|(id, slot)| {
                **id != except && self.frames_since(slot.shown) >= 2 && !slot.keep_alive
            })
            .max_by_key(|(_, slot)| self.frames_since(slot.shown))
            .map(|(id, slot)| (*id, self.frames_since(slot.shown)));
        let pie = self
            .pies
            .iter()
            .filter(|(id, pie)| {
                **id != except && self.frames_since(pie.shown) >= 2 && !pie.keep_alive
            })
            .max_by_key(|(_, pie)| self.frames_since(pie.shown))
            .map(|(id, pie)| (*id, self.frames_since(pie.shown)));
        let evict_pie = match (plot, pie) {
            (Some((_, plot)), Some((_, pie))) => pie > plot,
            (None, Some(_)) => true,
            (_, None) => false,
        };
        let evicted = if evict_pie {
            let Some((id, _)) = pie else { return Ok(false) };
            self.evict(id, false)?
        } else {
            let Some((id, _)) = plot else {
                return Ok(false);
            };
            self.evict(id, false)?
        };
        Ok(evicted)
    }

    /// Releases the widget `id`'s chart and columns, keeping its selection
    /// for its next show.
    fn evict(&mut self, id: egui::Id, _all: bool) -> Result<bool, Error> {
        let kept = if let Some(slot) = self.widgets.remove(&id) {
            let selection = slot
                .target
                .config(&self.renderer)
                .ok()
                .and_then(|config| config.picked_data.clone());
            slot.release(&mut self.renderer)?;
            Kept::Plot(selection)
        } else if let Some(pie) = self.pies.remove(&id) {
            let selection = pie.selected(&mut self.renderer);
            pie.release(&mut self.renderer)?;
            Kept::Pie(selection)
        } else {
            return Ok(false);
        };
        self.evicted.insert(id, kept);
        self.freed += 1;
        self.evictions += 1;
        Ok(true)
    }
}

/// What a plot has asked of the renderer since it was first shown: counts
/// for the crate's tests and benchmark (`test-internals`), not part of the
/// API.
///
/// A data change that stays inside the bounds shown uploads its columns
/// and draws the series again, and moves none of these. A fit moves `fits`;
/// a change of the axes, title, legend or style draws the grid and the
/// decoration again and moves their counts.
#[cfg(feature = "test-internals")]
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PlotStats {
    /// The fits the plot asked the renderer for (see
    /// [`AutoFit`](crate::AutoFit)).
    pub fits: u64,
    /// How many times the grid layer was drawn.
    pub grid_rasters: u64,
    /// How many times the decoration layer (axes, labels, title, legend)
    /// was drawn.
    pub decoration_rasters: u64,
    /// A live plot's full calls, each a reduction of the source's visible
    /// range.
    pub full_reductions: u64,
    /// The picks the plot asked the renderer for: hover and press.
    pub picks: u64,
}

/// The figgy renderer installed in an egui-wgpu render state.
///
/// Install it once, from eframe's `wgpu_render_state()` (or any
/// [`egui_wgpu::RenderState`]), with [`FiggyContext::install`]: the handle is
/// kept in the egui context's memory, and every plot finds it there, so the
/// host keeps no handle.
///
/// ```no_run
/// # fn setup(cc: &eframe::CreationContext<'_>) -> Result<(), egui_figure::Error> {
/// let render_state = cc.wgpu_render_state.as_ref().expect("eframe's wgpu renderer");
/// egui_figure::FiggyContext::install(&cc.egui_ctx, render_state, Default::default())?;
/// # Ok(()) }
/// ```
///
/// The renderer lives in the render state's `CallbackResources`; host code
/// reaches it through egui-wgpu's own guard on its renderer, as the paint
/// callbacks do. Do not call these methods from inside an egui-wgpu paint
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

/// Where the handle is kept in egui's memory.
fn memory_id() -> egui::Id {
    egui::Id::unique("egui_figure::FiggyContext")
}

impl FiggyContext {
    /// Installs the figgy renderer in `render_state`'s `CallbackResources`,
    /// built on its device, queue and target format (or finds the one
    /// already installed there), and keeps the handle in `ctx`'s memory for
    /// the plots.
    pub fn install(
        ctx: &egui::Context,
        render_state: &egui_wgpu::RenderState,
        options: FiggyOptions,
    ) -> Result<Self, Error> {
        let figgy = Self::create(render_state, options, || {
            // `wgpu::Device` and `wgpu::Queue` are reference-counted handles:
            // the clones share the render state's device and queue.
            RendererDevice::new(render_state.device.clone(), render_state.queue.clone())
        })?;
        figgy.keep_in(ctx);
        Ok(figgy)
    }

    /// [`Self::install`] with a pipeline cache an earlier run saved from
    /// [`Self::pipeline_cache_data`] on the same adapter, so the plots'
    /// pipelines compile faster. `None`, or data the driver does not
    /// accept, starts an empty cache.
    pub fn install_with_pipeline_cache(
        ctx: &egui::Context,
        render_state: &egui_wgpu::RenderState,
        saved: Option<&[u8]>,
        options: FiggyOptions,
    ) -> Result<Self, Error> {
        let figgy = Self::create(render_state, options, || {
            Ok(
                RendererDevice::new(render_state.device.clone(), render_state.queue.clone())?
                    .with_pipeline_cache(saved),
            )
        })?;
        figgy.keep_in(ctx);
        Ok(figgy)
    }

    /// The context installed in `ctx`, if any.
    pub fn get(ctx: &egui::Context) -> Option<Self> {
        ctx.data(|data| data.get_temp::<Self>(memory_id()))
    }

    fn keep_in(&self, ctx: &egui::Context) {
        ctx.data_mut(|data| data.insert_temp(memory_id(), self.clone()));
    }

    fn create(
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
                pies: HashMap::new(),
                freed: 0,
                evicted: HashMap::new(),
                evictions: 0,
                frames: HashMap::new(),
                #[cfg(feature = "test-internals")]
                upload_attempts: HashMap::new(),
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

    /// The pipeline cache's data to save for the next run's
    /// [`Self::install_with_pipeline_cache`], where the adapter keeps one.
    pub fn pipeline_cache_data(&self) -> Result<Option<Vec<u8>>, Error> {
        self.with_state(|state| state.renderer.renderer_device().pipeline_cache_data())
    }

    /// How many values the context's columns can hold on this device, and
    /// how many they hold now ([`Capacity`](crate::Capacity)). Raise the
    /// device's limits with [`raise_data_limits`](crate::raise_data_limits).
    pub fn capacity(&self) -> Result<crate::Capacity, Error> {
        let limits = self.render_state.device.limits();
        self.with_state(|state| crate::Capacity::of(&limits, state.renderer.pool().used_bytes()))
    }

    /// Frees the charts and columns of every plot and pie not shown in the
    /// latest frame (`keep_alive` ones included) and returns how many it
    /// freed (A1). Call it after the frame's plots were shown. Each keeps
    /// its egui-side state and uploads again from the host's data when
    /// shown, reporting [`PlotResponse::reloaded`](crate::PlotResponse::reloaded).
    pub fn clear_unused(&self) -> Result<usize, Error> {
        self.with_state(|state| {
            let mut freed = 0;
            loop {
                let next = state
                    .widgets
                    .iter()
                    .find(|(_, slot)| state.frames_since(slot.shown) >= 1)
                    .map(|(id, _)| *id)
                    .or_else(|| {
                        state
                            .pies
                            .iter()
                            .find(|(_, pie)| state.frames_since(pie.shown) >= 1)
                            .map(|(id, _)| *id)
                    });
                let Some(id) = next else {
                    break;
                };
                state.evict(id, true)?;
                freed += 1;
            }
            Ok(freed)
        })?
    }

    /// How many plots and pies were evicted to make room so far: test
    /// support, not part of the API.
    #[cfg(feature = "test-internals")]
    #[doc(hidden)]
    pub fn evictions(&self) -> Result<u64, Error> {
        self.with_state(|state| state.evictions)
    }

    /// The bytes of GPU memory the plots' charts, views and columns hold.
    pub fn gpu_memory_bytes(&self) -> Result<u64, Error> {
        self.with_state(|state| state.renderer.gpu_memory_usage().live_bytes())
    }

    /// What the plot `id` has asked of the renderer so far; `None` for an
    /// id no plot was shown with, or before its first frame was prepared.
    /// A pie chart reports its picks only.
    #[cfg(feature = "test-internals")]
    #[doc(hidden)]
    pub fn plot_stats(&self, id: egui::Id) -> Result<Option<PlotStats>, Error> {
        self.with_state(|state| {
            if let Some(pie) = state.pies.get(&id) {
                return Some(PlotStats {
                    fits: 0,
                    grid_rasters: 0,
                    decoration_rasters: 0,
                    full_reductions: 0,
                    picks: pie.picks,
                });
            }
            let slot = state.widgets.get(&id)?;
            let stamps = slot.view.as_ref()?.layer_stamps();
            Some(PlotStats {
                fits: slot.fits,
                grid_rasters: stamps.grid,
                decoration_rasters: stamps.decoration,
                full_reductions: slot.full_reductions,
                picks: slot.picks,
            })
        })
    }

    /// The column uploads the plot `id` asked of the renderer so far,
    /// refused ones included. Test support, not part of the API.
    #[cfg(feature = "test-internals")]
    #[doc(hidden)]
    pub fn upload_attempts(&self, id: egui::Id) -> Result<u64, Error> {
        self.with_state(|state| state.upload_attempts.get(&id).copied().unwrap_or(0))
    }

    /// Removes the plot `id`'s chart, its columns and its registry entry,
    /// and what `ctx`'s memory keeps for it (its bounds, hidden items,
    /// tool, selection and refused upload). A plot shown again is created
    /// afresh, and a plot whose upload was refused tries again (B13).
    pub fn forget(&self, ctx: &egui::Context, id: egui::Id) -> Result<(), Error> {
        crate::shell::forget_memory(ctx, id);
        self.with_state(|state| {
            // Both entries go even when releasing one fails.
            let pie = state
                .pies
                .remove(&id)
                .map(|pie| pie.release(&mut state.renderer));
            let slot = state
                .widgets
                .remove(&id)
                .map(|slot| slot.release(&mut state.renderer));
            state.freed += 1;
            state.evicted.remove(&id);
            pie.unwrap_or(Ok(())).and(slot.unwrap_or(Ok(())))
        })?
    }

    /// Waits for the GPU and removes the renderer and every plot from the
    /// render state, and the handle from `ctx`'s memory. Call it from
    /// `eframe::App::on_exit`.
    pub fn shutdown(&self, ctx: &egui::Context) -> Result<(), Error> {
        ctx.data_mut(|data| data.remove::<Self>(memory_id()));
        let mut egui_renderer = self.render_state.renderer.write();
        let removed = egui_renderer.callback_resources.remove::<FiggyState>();
        drop(egui_renderer);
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
}
