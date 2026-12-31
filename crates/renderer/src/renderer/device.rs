//! The GPU device behind a renderer: adapter and device creation, device
//! capabilities, the render target and its MSAA resolve, the per-target
//! pipelines, pipeline prewarming, GPU completion servicing and the browser
//! error scopes used on WebGPU.

use super::*;

#[cfg(target_arch = "wasm32")]
mod browser;
mod create;
mod health;
mod init;
mod pipeline_kinds;
mod precise_variants;
mod prewarm;
mod renderer_prewarm;
pub(in crate::renderer) use renderer_prewarm::{
    MeshLayouts, PrewarmMeshStage, prewarm_mesh_stage_into,
};
mod target;
mod target_pipelines;

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::*;
pub(super) use create::*;
pub(crate) use health::*;
pub(super) use pipeline_kinds::*;
#[cfg(feature = "bar")]
pub(super) use precise_variants::bar_highlight_kind;
#[cfg(target_arch = "wasm32")]
pub(super) use precise_variants::series_pipeline_labels;
// Read by the bar layers and the ribbon paths (#649), all behind `bar`.
#[cfg(feature = "ribbon")]
pub(super) use precise_variants::ribbon_is_flow;
#[cfg(feature = "bar")]
pub(super) use precise_variants::ribbon_on_genomic_axis;
pub(super) use precise_variants::series_on_genomic_axis;
pub(super) use precise_variants::{line_drawn_as_shape, monotonic_column_stroke};
pub(super) use prewarm::*;
pub use target::FrameGuard;
pub(super) use target::*;
pub(super) use target_pipelines::*;

/// A wgpu device/queue pair used by figgy.
///
/// wgpu does not expose a public parent-device id on `Queue`, so figgy cannot
/// prove at runtime that arbitrary handles came from the same logical device.
/// Passing them as one value keeps the pair together throughout the renderer
/// API and avoids accepting loose device/queue arguments at every call site.
#[derive(Clone)]
pub struct RendererDevice {
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    /// Device-lost and uncaptured-error record, registered once here and
    /// shared by every renderer built from this bundle (#152).
    pub(super) health: DeviceHealth,
    /// The GPU byte ledger and memory budget, created once here and shared
    /// by every renderer built from this bundle (#160).
    pub(super) ledger: Arc<GpuLedger>,
    /// The shader set a renderer built from this bundle starts on
    /// ([`Self::with_shader_set`], #299).
    pub(super) shader_set: crate::shader_assembly::AssemblySet,
    /// The pipeline cache every renderer built from this bundle creates its
    /// pipelines through (#478): empty when the bundle is made on a device
    /// with `Features::PIPELINE_CACHE`, a host's saved one after
    /// [`Self::with_pipeline_cache`], none without the feature or after
    /// [`Self::without_pipeline_cache`]. A cloneable handle, shared, not a
    /// copy.
    pub(super) pipeline_cache: Option<wgpu::PipelineCache>,
    /// The DX12 shader pack loaded on the device ([`Self::with_dxil_pack`],
    /// #975), held while the bundle or a renderer built from it lives.
    pub(super) dxil_pack: DxilPackHold,
}

/// A hold on a loaded DX12 shader pack (#975); nothing without the
/// `dxil-pack` feature.
#[cfg(all(feature = "dxil-pack", not(target_arch = "wasm32")))]
pub(crate) type DxilPackHold = Option<Arc<crate::dxil_pack::runtime::PackHold>>;
#[cfg(not(all(feature = "dxil-pack", not(target_arch = "wasm32"))))]
pub(crate) type DxilPackHold = ();

impl RendererDevice {
    /// Bundle a wgpu device and queue that came from the same `request_device`
    /// result or host render state, for blocking and asynchronous calls.
    ///
    /// Registers the device's device-lost callback and uncaptured-error
    /// handler, so figgy reports a lost device and every GPU error as a
    /// [`FiggyError`] instead of wgpu's default panic. wgpu keeps one of each
    /// per device: build one bundle per device and clone it.
    ///
    /// On native this also starts the bundle's poll thread, which completes
    /// asynchronous GPU waits (readbacks, exports, `wait_submitted_work`):
    /// wgpu completes a wait only inside a device poll, and nothing else
    /// polls a native device. The thread parks while no wait is pending and
    /// exits once every clone of the bundle and every pending wait is gone.
    /// Fails with [`FiggyError::PollThreadStartFailed`] when the OS cannot
    /// start it. A host that only makes blocking calls builds the bundle with
    /// `Self::blocking` instead, which starts no thread. In the browser the
    /// device polls itself and no thread is started.
    ///
    /// The device stays the host's: figgy never destroys it, also not when
    /// the last renderer built from it is dropped.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self> {
        Self::polled(device, queue, DeviceOrigin::SuppliedByHost)
    }

    /// Request a device and queue from `adapter` with figgy's device
    /// descriptor ([`crate::gpu::request_device`]) and bundle them as
    /// [`Self::new`] does, with the poll thread on native.
    ///
    /// figgy owns this device. In the browser, when the last holder of the
    /// bundle is dropped (the last renderer, clone or pending ticket built
    /// from it), figgy destroys the device after the work submitted on it,
    /// so the page never relies on garbage collection to end it (#322). A
    /// host that keeps the raw `wgpu::Device` or `wgpu::Queue` from
    /// [`Self::device`] past that point keeps a clone of this bundle as well.
    /// Native drops never destroy a device. Fails with
    /// [`FiggyError::DeviceCreationFailed`] when the request fails.
    pub async fn request(adapter: &wgpu::Adapter) -> Result<Self> {
        let (device, queue) =
            data_render::request_device_async(adapter)
                .await
                .map_err(|error| FiggyError::DeviceCreationFailed {
                    reason: format!("{error}"),
                })?;
        Self::requested(device, queue)
    }

    /// Bundle a device and queue figgy requested itself: [`Self::new`],
    /// with the record saying figgy owns the device (#322).
    pub(crate) fn requested(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self> {
        Self::polled(device, queue, DeviceOrigin::RequestedByFiggy)
    }

    fn polled(device: wgpu::Device, queue: wgpu::Queue, origin: DeviceOrigin) -> Result<Self> {
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut bundle = Self::without_poller(device, queue, origin);
        #[cfg(not(target_arch = "wasm32"))]
        bundle.health.start_poller(&bundle.device)?;
        Ok(bundle)
    }

    /// Bundle a device and queue for blocking calls only, without a poll
    /// thread: every `_blocking` call polls the device on the caller's
    /// thread. An asynchronous GPU wait on this bundle fails with
    /// [`FiggyError::AsyncWaitUnavailable`] instead of never completing.
    /// Registers the same callbacks as [`Self::new`], and the device stays
    /// the host's.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn blocking(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self::without_poller(device, queue, DeviceOrigin::SuppliedByHost)
    }

    /// Have every renderer built from this bundle start on `set` (#299).
    ///
    /// A renderer starts on [`ShaderSet::Basic`](crate::ShaderSet::Basic)
    /// and moves to the full set when it is first handed a chart that needs
    /// it, or when the host asks ([`Renderer::require_shader_set`]). A host
    /// that knows its charts use an axis break, a probability or Web
    /// Mercator axis or polar coordinates passes `ShaderSet::Full` here, so
    /// the renderer never creates or compiles a module of the basic set.
    pub fn with_shader_set(mut self, set: crate::ShaderSet) -> Self {
        self.shader_set = set.into();
        self
    }

    /// Create every pipeline of the renderers built from this bundle through
    /// a pipeline cache loaded from `data` (#478): the bytes an earlier run's
    /// [`Self::pipeline_cache_data`] returned on the same adapter and driver
    /// ([`Self::pipeline_cache_key`] names them), or `None` for an empty
    /// cache. Data wgpu cannot use (another adapter, another driver or wgpu
    /// version, truncated or not a cache) is discarded and the cache starts
    /// empty; the pipelines are the same either way, only their creation is
    /// faster with a matching cache.
    ///
    /// Without `Features::PIPELINE_CACHE` on the device this returns the
    /// bundle unchanged, with no cache. figgy's own device requests
    /// (`gpu::request_device`, [`Self::request`] and the window
    /// constructors) ask for the feature whenever the adapter has it; a host
    /// device needs it in its own descriptor. wgpu implements it on Vulkan
    /// only, so DX12, Metal and the browser keep their drivers' and
    /// browser's own caches. Call it before building a renderer from the
    /// bundle: a renderer keeps the cache it was built with. Streaming
    /// pipelines do not use the cache.
    pub fn with_pipeline_cache(mut self, data: Option<&[u8]>) -> Self {
        self.pipeline_cache = create_pipeline_cache(&self.device, data);
        self
    }

    /// Create the pipelines with no pipeline cache, as before #478. A bundle
    /// on a device with `Features::PIPELINE_CACHE` starts with an empty one.
    pub fn without_pipeline_cache(mut self) -> Self {
        self.pipeline_cache = None;
        self
    }

    /// Create the shader stages that `pack` holds from its DXIL instead of
    /// compiling them, on DX12 (#975, `crates/renderer/DXIL_PACK.md`).
    ///
    /// `pack` is what `figgy-dxil build` wrote from a
    /// [`dxil_sources`](crate::dxil_sources) recording made with this figgy
    /// release; it is read in place, never copied (embed it with
    /// `include_bytes!`, or read the file once and leak it). Every stage the
    /// pack does not hold, and any it holds that D3D12 refuses, compiles from
    /// WGSL as without a pack, so the pictures and picks are the same either
    /// way; only pipeline creation is faster.
    ///
    /// The call changes nothing, apart from one `log::warn!` that says why,
    /// on a backend other than DX12, on a device without
    /// `Features::PASSTHROUGH_SHADERS` (experimental in wgpu: figgy's own
    /// device requests ask for it on a DX12 adapter with this feature; a host
    /// device needs it and `ExperimentalFeatures::enabled()` in its own
    /// descriptor), and for a pack made for another figgy or wgpu-hal
    /// release. Call it before building a renderer from the bundle: objects
    /// created before the call compile from WGSL.
    #[cfg(all(feature = "dxil-pack", not(target_arch = "wasm32")))]
    pub fn with_dxil_pack(mut self, pack: &'static [u8]) -> Self {
        self.dxil_pack = crate::dxil_pack::runtime::load(&self.device, pack);
        self
    }

    /// The pipeline cache's contents, for a host to save and hand back to
    /// [`Self::with_pipeline_cache`] in a later run, under
    /// [`Self::pipeline_cache_key`]. `None` without a cache or when the
    /// backend reports nothing. The cache grows as pipelines are created, so
    /// save it once the charts have drawn (after a first frame, on exit).
    /// Write it to a temporary file and rename it over the old one, so a
    /// crash never leaves half a cache.
    pub fn pipeline_cache_data(&self) -> Option<Vec<u8>> {
        self.pipeline_cache.as_ref()?.get_data()
    }

    /// The name to save an adapter's pipeline cache under, so a host keeps
    /// one per adapter and driver (`wgpu::util::pipeline_cache_key`). `None`
    /// where the backend has no pipeline cache.
    pub fn pipeline_cache_key(adapter_info: &wgpu::AdapterInfo) -> Option<String> {
        wgpu::util::pipeline_cache_key(adapter_info)
    }

    /// The bundle's pipeline cache, for the renderers built from it.
    pub(crate) fn pipeline_cache(&self) -> Option<&wgpu::PipelineCache> {
        self.pipeline_cache.as_ref()
    }

    /// Whether the bundle creates its renderers' pipelines through a
    /// pipeline cache.
    #[cfg(test)]
    pub(crate) fn has_pipeline_cache(&self) -> bool {
        self.pipeline_cache.is_some()
    }

    fn without_poller(device: wgpu::Device, queue: wgpu::Queue, origin: DeviceOrigin) -> Self {
        let health = DeviceHealth::watch(&device, origin);
        let pipeline_cache = create_pipeline_cache(&device, None);
        Self {
            device,
            queue,
            health,
            // host-alloc: W1-a
            ledger: Arc::new(GpuLedger::new()),
            shader_set: crate::shader_assembly::AssemblySet::Basic,
            pipeline_cache,
            dxil_pack: Default::default(),
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    /// The device's health record, shared by every user of this bundle.
    /// Read by the native polls; the browser's device polls itself.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn health(&self) -> &DeviceHealth {
        &self.health
    }

    /// The bundle's GPU byte ledger and memory budget, shared by every
    /// renderer built from this bundle. A standalone [`crate::ColumnPool`]
    /// charges it through `GpuAllocCtx::new`.
    pub fn ledger(&self) -> &Arc<GpuLedger> {
        &self.ledger
    }
}

/// A pipeline cache on `device` from `data`, or none without
/// `Features::PIPELINE_CACHE` (#478).
fn create_pipeline_cache(
    device: &wgpu::Device,
    data: Option<&[u8]>,
) -> Option<wgpu::PipelineCache> {
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return None;
    }
    // SAFETY: wgpu requires `data` to be what `PipelineCache::get_data`
    // returned for a compatible adapter. The only bytes figgy passes are a
    // host's from `RendererDevice::pipeline_cache_data`, documented as such,
    // and `fallback: true` has wgpu check the data's header against this
    // adapter and its driver and start an empty cache on a mismatch.
    let cache = unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
            label: Some("figgy pipeline cache"),
            data,
            fallback: true,
        })
    };
    Some(cache)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RendererDeviceCaps {
    pub(super) features: wgpu::Features,
    pub(super) max_texture_dimension_2d: u32,
    pub(super) max_buffer_size: u64,
    /// The arc-length scan and star pass bind the WHOLE pool as a single
    /// storage-buffer binding, so the pool can never exceed this. A request
    /// above it is clamped at construction (see [`effective_pool_capacity`])
    /// rather than deferred into a wgpu validation panic on the first
    /// dashed/sketch/milkyway line.
    pub(super) max_storage_buffer_binding_size: u64,
    /// Per-dimension dispatch ceiling for the arc-length compute scan.
    pub(super) max_compute_workgroups_per_dimension: u32,
    /// The arc scan needs 256-wide workgroups; downlevel (GL-class)
    /// adapters report smaller/zero compute limits.
    pub(super) max_compute_invocations_per_workgroup: u32,
    /// Apple GPUs only (#978): the most line stroke segments one panel
    /// composite pass issues, as `(multisampled, single sample)`. A tile
    /// based Apple GPU whose pass overflows its tiled vertex buffer renders
    /// it in partial renders, each storing and reloading the attachments,
    /// and a whole-view stroke of tens of millions of segments held the GPU
    /// past macOS' 40 s WindowServer watchdog. Past the budget the pass is
    /// split into several passes and command buffers over the same draw
    /// order, drawing the same image (`DrawCursor`). `None` on every other
    /// GPU, which draws exactly as before. The budget is not a cap: every
    /// segment is drawn.
    pub(super) stroke_split: Option<(u64, u64)>,
    /// Apple GPUs only (#978): a flat panel's resident composite is drawn
    /// as four 1-sample passes at the 4x sample offsets and averaged, in
    /// place of one 4x MSAA pass, whose blending in tile memory costs an
    /// M4 about four times as much. Each pass holds what one sample of the
    /// 4x target holds (`data_render::centre`). False on every other GPU,
    /// which draws exactly as before.
    pub(super) four_pass: bool,
    /// Draw every prepared chart offscreen and blit it (#987), as on a
    /// browser that refuses viewports past the attachment. Set only by
    /// tests (`FIGGY_TEST_OFFSCREEN_PAINT=on`, `test-internals`); a browser
    /// is told apart by [`browser_refuses_outer_viewports`].
    pub(super) offscreen_paint: bool,
}

/// The renderer's own tests only (`test-internals`, #987):
/// `FIGGY_TEST_OFFSCREEN_PAINT=on` draws every chart offscreen and blits
/// it, as a browser that refuses viewports past the attachment does. In a
/// browser the first device starts the probe of that rule.
fn offscreen_paint_override(device: &wgpu::Device) -> bool {
    #[cfg(target_arch = "wasm32")]
    probe_outer_viewports(device);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = device;
    #[cfg(all(feature = "test-internals", not(target_arch = "wasm32")))]
    if std::env::var("FIGGY_TEST_OFFSCREEN_PAINT").is_ok_and(|v| v.eq_ignore_ascii_case("on")) {
        return true;
    }
    false
}

/// What the browser answered to a viewport past the attachment (#987):
/// 0 not asked, 1 asking, 2 refused, 3 drawn. One answer per page: the
/// rule is the browser's, not the adapter's.
#[cfg(target_arch = "wasm32")]
static OUTER_VIEWPORTS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Ask the browser once whether it draws a viewport that reaches past its
/// attachment, as the WebGPU specification allows (Chromium) or refuses
/// it (Safari 27): encode a pass on a 1x1 texture with a viewport one
/// pixel to its left inside a validation error scope, and never submit
/// it. The answer arrives asynchronously; until then the renderer draws
/// offscreen, which every browser draws.
#[cfg(target_arch = "wasm32")]
fn probe_outer_viewports(device: &wgpu::Device) {
    use std::sync::atomic::Ordering;
    if OUTER_VIEWPORTS
        .compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("figgy viewport probe"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("figgy viewport probe"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("figgy viewport probe"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            ..Default::default()
        });
        pass.set_viewport(-1.0, 0.0, 1.0, 1.0, 0.0, 1.0);
    }
    drop(encoder.finish());
    let answer = scope.pop();
    wasm_bindgen_futures::spawn_local(async move {
        let refused = answer.await.is_some();
        OUTER_VIEWPORTS.store(if refused { 2 } else { 3 }, Ordering::Relaxed);
        drop(texture);
    });
}

/// Whether the browser refuses viewports past the attachment (#987), or
/// has not answered yet. Never natively: wgpu follows the specification.
pub(super) fn browser_refuses_outer_viewports() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        OUTER_VIEWPORTS.load(std::sync::atomic::Ordering::Relaxed) != 3
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// The browser's answer to the probe (#987): `Some(true)` refused,
/// `Some(false)` drawn, `None` not yet, or natively.
#[cfg(feature = "test-internals")]
pub(super) fn outer_viewport_answer() -> Option<bool> {
    #[cfg(target_arch = "wasm32")]
    {
        match OUTER_VIEWPORTS.load(std::sync::atomic::Ordering::Relaxed) {
            2 => Some(true),
            3 => Some(false),
            _ => None,
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// The Apple split budgets (#978), in line stroke segments per pass: at
/// 4x MSAA a 100k segment pass took 9-17 ms on an M4, and a single sample
/// pass costs about a fifth of that.
const APPLE_STROKE_SPLIT: (u64, u64) = (100_000, 500_000);

/// Whether the device is an Apple GPU (#978). Natively: the Metal backend
/// with memoryless storage, which only the Apple GPU families have (an
/// Intel or AMD Mac reports none). In a browser: the WebGPU adapter's
/// vendor is `apple`, or, where the browser leaves the vendor empty or the
/// backend is WebGL, the user agent names a Mac, iPhone or iPad.
pub(crate) fn is_apple_gpu(device: &wgpu::Device) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let info = device.adapter_info();
        info.backend == wgpu::Backend::Metal && info.transient_saves_memory == Some(true)
    }
    #[cfg(target_arch = "wasm32")]
    {
        browser_is_apple(device)
    }
}

/// The renderer's own measurements only (`test-internals`, #978):
/// `FIGGY_TEST_STROKE_SPLIT=off` draws every pass whole on any GPU, and
/// `FIGGY_TEST_STROKE_SPLIT=<segments>` splits at that budget on any GPU,
/// for both sample counts. Unset, or without the feature, the device
/// decides.
#[cfg(all(feature = "test-internals", not(target_arch = "wasm32")))]
fn stroke_split_override() -> Option<Option<(u64, u64)>> {
    let value = std::env::var("FIGGY_TEST_STROKE_SPLIT").ok()?;
    if value.eq_ignore_ascii_case("off") {
        return Some(None);
    }
    let budget = value.trim().parse::<u64>().ok()?.max(1);
    Some(Some((budget, budget)))
}

#[cfg(not(all(feature = "test-internals", not(target_arch = "wasm32"))))]
fn stroke_split_override() -> Option<Option<(u64, u64)>> {
    None
}

/// Whether `device` draws its flat panels in four 1-sample passes (#978):
/// an Apple GPU, unless the renderer's own measurements say otherwise
/// (`test-internals`: `FIGGY_TEST_FOUR_PASS=on` on any GPU, `off` never).
/// The shader modules of such a device are compiled with the pixel-centre
/// wrapper (`data_render::centre`), every other device's exactly as
/// before.
pub(crate) fn draws_four_passes(device: &wgpu::Device) -> bool {
    #[cfg(test)]
    if is_four_pass_test_device(device) {
        return true;
    }
    four_pass_override().unwrap_or_else(|| is_apple_gpu(device))
}

/// The WGSL `device` compiles in place of `wgsl` (#978): the pixel-centre
/// wrapped module on a device that draws four 1-sample passes, `None`
/// (the source as it is) on every other device.
pub(crate) fn four_pass_wgsl(device: &wgpu::Device, wgsl: &str) -> Option<String> {
    draws_four_passes(device).then(|| crate::data_render::centre::centred(wgsl))
}

/// The one device the library's own tests draw four passes on (#978), on
/// any GPU, beside the shared device that draws as the GPU does; set once.
#[cfg(test)]
pub(crate) static FOUR_PASS_TEST_DEVICE: std::sync::OnceLock<(wgpu::Device, wgpu::Queue)> =
    std::sync::OnceLock::new();

/// The vertex buffer stride limit the four-pass test device is opened with,
/// one below the default, so it is told from the tests' other devices: wgpu
/// compares devices by id, and devices of different instances share ids.
#[cfg(test)]
const FOUR_PASS_TEST_STRIDE: u32 = 2047;

/// The four-pass test device, opened on first use.
#[cfg(test)]
pub(crate) fn four_pass_test_device() -> (wgpu::Device, wgpu::Queue) {
    FOUR_PASS_TEST_DEVICE
        .get_or_init(|| {
            let instance = crate::test_gpu::instance();
            let adapter = crate::test_gpu::adapter(&instance);
            crate::test_gpu::request_device(
                &adapter,
                &wgpu::DeviceDescriptor {
                    label: Some("figgy four pass test device"),
                    required_limits: wgpu::Limits {
                        max_vertex_buffer_array_stride: FOUR_PASS_TEST_STRIDE,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
        })
        .clone()
}

#[cfg(test)]
fn is_four_pass_test_device(device: &wgpu::Device) -> bool {
    device.limits().max_vertex_buffer_array_stride == FOUR_PASS_TEST_STRIDE
        && FOUR_PASS_TEST_DEVICE.get().map(|(four, _)| four) == Some(device)
}

#[cfg(all(feature = "test-internals", not(target_arch = "wasm32")))]
fn four_pass_override() -> Option<bool> {
    match std::env::var("FIGGY_TEST_FOUR_PASS").ok()?.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

#[cfg(not(all(feature = "test-internals", not(target_arch = "wasm32"))))]
fn four_pass_override() -> Option<bool> {
    None
}

#[cfg(target_arch = "wasm32")]
fn browser_is_apple(device: &wgpu::Device) -> bool {
    browser_device_is_apple(device.as_webgpu().map(|gpu| {
        let gpu: &wasm_bindgen::JsValue = gpu.as_ref();
        gpu
    }))
}

/// [`is_apple_gpu`] for a browser's `GPUDevice` (`None` on WebGL).
#[cfg(target_arch = "wasm32")]
pub(crate) fn browser_device_is_apple(device: Option<&wasm_bindgen::JsValue>) -> bool {
    use js_sys::Reflect;
    use wasm_bindgen::JsValue;
    let text = |object: &JsValue, key: &str| {
        Reflect::get(object, &JsValue::from_str(key))
            .ok()
            .and_then(|value| value.as_string())
            .unwrap_or_default()
    };
    let vendor = device
        .and_then(|gpu| Reflect::get(gpu, &JsValue::from_str("adapterInfo")).ok())
        .filter(|info| info.is_object())
        .map(|info| text(&info, "vendor"))
        .unwrap_or_default();
    if !vendor.is_empty() {
        return vendor.eq_ignore_ascii_case("apple");
    }
    let agent = Reflect::get(&js_sys::global(), &JsValue::from_str("navigator"))
        .ok()
        .filter(|navigator| navigator.is_object())
        .map(|navigator| text(&navigator, "userAgent"))
        .unwrap_or_default();
    ["Macintosh", "iPhone", "iPad"]
        .iter()
        .any(|name| agent.contains(name))
}

impl RendererDeviceCaps {
    /// The stroke segments one panel composite pass issues before it is
    /// split (#978), for a multisampled or a single sample target. `None`
    /// draws in one pass, as on every non-Apple GPU.
    pub(super) fn stroke_split_budget(&self, multisampled: bool) -> Option<u64> {
        self.stroke_split
            .map(|(msaa, single)| if multisampled { msaa } else { single })
    }

    pub(super) fn from_device(device: &wgpu::Device) -> Self {
        let limits = device.limits();
        Self {
            features: device.features(),
            max_texture_dimension_2d: limits.max_texture_dimension_2d,
            max_buffer_size: limits.max_buffer_size,
            max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
            max_compute_workgroups_per_dimension: limits.max_compute_workgroups_per_dimension,
            max_compute_invocations_per_workgroup: limits.max_compute_invocations_per_workgroup,
            stroke_split: stroke_split_override()
                .unwrap_or_else(|| is_apple_gpu(device).then_some(APPLE_STROKE_SPLIT)),
            four_pass: draws_four_passes(device),
            offscreen_paint: offscreen_paint_override(device),
        }
    }
}

/// The largest pool the renderer can actually bind, given the device.
///
/// The arc-scan compute and the Milkyway star pass bind the entire pool
/// buffer as one storage binding, so the pool is capped by BOTH
/// `max_storage_buffer_binding_size` and `max_buffer_size`. `try_new` clamps
/// the caller's requested capacity to this instead of letting an oversized
/// pool become a runtime validation panic — a caller that needs a bigger
/// pool must request higher device limits when creating the device (wgpu's
/// defaults are only 128 MiB / 256 MiB). Callers can read the granted size
/// back via `renderer.pool().capacity()`.
///
/// This clamp is a convenience for the caller, not the enforcement point. The
/// pool applies the same combined ceiling at every buffer it creates, reading
/// the device's limits there rather than trusting a number captured once —
/// see `column_pool::buffer_ceiling`.
pub(super) fn effective_pool_capacity(requested: u64, caps: RendererDeviceCaps) -> u64 {
    requested
        .min(caps.max_storage_buffer_binding_size)
        .min(caps.max_buffer_size)
}

/// The next renderer identity: an issued number from one process-wide counter,
/// incremented with a check and never wrapped, so no two renderers share one.
/// `ChartId` and `RenderRevision` carry it. See "Identity and staleness
/// checks" in `ARCHITECTURE.md`.
pub(super) fn issue_renderer_identity() -> Result<u64> {
    static NEXT_RENDERER_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT_RENDERER_ID
        .try_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |current| current.checked_add(1),
        )
        .map(|previous| previous + 1)
        .map_err(|_| FiggyError::CounterExhausted {
            counter: "renderer identity",
        })
}

pub(super) fn validate_target_format(
    caps: RendererDeviceCaps,
    format: wgpu::TextureFormat,
) -> Result<()> {
    if !caps.features.contains(format.required_features()) {
        return Err(FiggyError::UnsupportedSurfaceFormat {
            format,
            reason: "format requires device features that were not enabled".into(),
        });
    }
    let features = format.guaranteed_format_features(caps.features);
    if !features
        .allowed_usages
        .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
    {
        return Err(FiggyError::UnsupportedSurfaceFormat {
            format,
            reason: "format is not guaranteed to support RENDER_ATTACHMENT".into(),
        });
    }
    if !features
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::BLENDABLE)
    {
        return Err(FiggyError::UnsupportedSurfaceFormat {
            format,
            reason: "figgy pipelines require alpha blending into the target".into(),
        });
    }
    Ok(())
}

pub(super) fn validate_target_sample_count(
    caps: RendererDeviceCaps,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<()> {
    validate_target_format(caps, format)?;
    if sample_count == 1 {
        return Ok(());
    }
    let features = format.guaranteed_format_features(caps.features);
    if !features.flags.sample_count_supported(sample_count) {
        return Err(FiggyError::UnsupportedSurfaceFormat {
            format,
            reason: format!("format does not support {sample_count}x MSAA"),
        });
    }
    if !features
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
    {
        return Err(FiggyError::UnsupportedSurfaceFormat {
            format,
            reason: "format does not support MSAA resolve targets".into(),
        });
    }
    Ok(())
}

/// The sample count the render pipelines draw at for a host whose pass has
/// `host` samples (#986): the host's own count when its pass is
/// multisampled, and for a 1-sample pass the device's preferred count for
/// `format`, at which its charts are drawn offscreen and resolved before
/// one blit at the host's count (#987's path). A device or format that
/// cannot multisample gives 1, and the charts are drawn directly as before.
pub(super) fn pipeline_sample_count(
    caps: RendererDeviceCaps,
    format: wgpu::TextureFormat,
    host: u32,
) -> u32 {
    if host > 1 {
        host
    } else {
        preferred_msaa_sample_count(caps, format)
    }
}

pub(super) fn preferred_msaa_sample_count(
    caps: RendererDeviceCaps,
    format: wgpu::TextureFormat,
) -> u32 {
    let features = format.guaranteed_format_features(caps.features);
    let can_resolve = features
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
    if can_resolve && features.flags.sample_count_supported(4) {
        4
    } else if can_resolve && features.flags.sample_count_supported(2) {
        2
    } else {
        1
    }
}
