//! A renderer without a window, in one call (#265).
//!
//! It makes the GPU instance, adapter and device itself, honouring
//! `WGPU_BACKEND` (and the other `wgpu` environment selections) as the
//! tests do. Its own target format, the one the host's draws through it
//! (`prepare`, `paint`) are built for, is `Rgba8Unorm`; the exports do not
//! use it: each renders into and reads back its own half-float target
//! (`Rgba16Float`) through a pipeline set made for that call. The instance
//! and adapter are not kept: the device holds what it needs for as long as
//! the renderer lives.

use crate::{FiggyError, Renderer, RendererDevice, Result};

/// What [`Renderer::headless`] asks the GPU for.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HeadlessOptions {
    /// The initial GPU column pool in bytes; it grows on demand, as
    /// [`Renderer::try_new`] documents.
    pub column_pool_bytes: u64,
    /// The adapter to prefer: [`PowerPreference::None`] takes the first the
    /// system offers.
    pub power_preference: PowerPreference,
}

/// Which adapter [`Renderer::headless`] prefers (#497).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PowerPreference {
    /// The first adapter the system offers.
    #[default]
    None,
    /// An adapter that saves power, such as an integrated GPU.
    LowPower,
    /// The fastest adapter, such as a discrete GPU.
    HighPerformance,
}

impl PowerPreference {
    /// The wgpu adapter preference.
    pub(crate) fn wgpu(self) -> wgpu::PowerPreference {
        match self {
            Self::None => wgpu::PowerPreference::None,
            Self::LowPower => wgpu::PowerPreference::LowPower,
            Self::HighPerformance => wgpu::PowerPreference::HighPerformance,
        }
    }
}

/// A 16 MiB column pool on whatever adapter the system offers first.
impl Default for HeadlessOptions {
    fn default() -> Self {
        Self {
            column_pool_bytes: 16 * 1024 * 1024,
            power_preference: PowerPreference::None,
        }
    }
}

impl HeadlessOptions {
    /// The default options: a 16 MiB column pool on whatever adapter the
    /// system offers first.
    pub fn new() -> Self {
        Self::default()
    }

    /// These options with an initial column pool of `column_pool_bytes`.
    pub fn with_column_pool_bytes(self, column_pool_bytes: u64) -> Self {
        Self {
            column_pool_bytes,
            ..self
        }
    }

    /// These options preferring `power_preference`.
    pub fn with_power_preference(self, power_preference: PowerPreference) -> Self {
        Self {
            power_preference,
            ..self
        }
    }
}

/// The target format of a headless renderer's own pipelines, for the
/// host's draws through it. Exports render into their own half-float
/// target instead (`EXPORT_FORMAT`).
const HEADLESS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

async fn headless_device(options: HeadlessOptions) -> Result<(wgpu::Device, wgpu::Queue)> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: options.power_preference.wgpu(),
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        })
        .await
        .map_err(|_| FiggyError::AdapterUnavailable)?;
    crate::gpu::request_device_async(&adapter)
        .await
        .map_err(|error| FiggyError::DeviceCreationFailed {
            reason: format!("{error}"),
        })
}

impl Renderer {
    /// A renderer with its own GPU device and no window, for exports and
    /// tests: the instance, adapter and device requests, the device's poll
    /// thread (native) and [`Renderer::try_new`] in one call. In the
    /// browser the pipelines compile through WebGPU's asynchronous compiler.
    pub async fn headless(options: HeadlessOptions) -> Result<Self> {
        let (device, queue) = headless_device(options).await?;
        let gpu = RendererDevice::requested(device, queue)?;
        let mut observer = |_| {};
        Self::try_new_with_sample_count_observed_async(
            gpu,
            HEADLESS_FORMAT,
            options.column_pool_bytes,
            1,
            false,
            &mut observer,
        )
        .await
    }

    /// [`Self::headless`] with [`HeadlessOptions::default`], without an
    /// executor (native): wgpu completes the adapter and device requests
    /// when they are made. Blocking and asynchronous calls both work on it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn headless_blocking() -> Result<Self> {
        Self::headless_blocking_with(HeadlessOptions::default())
    }

    /// [`Self::headless_blocking`] with the host's `options`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn headless_blocking_with(options: HeadlessOptions) -> Result<Self> {
        let (device, queue) = crate::gpu_readback::ready_now(headless_device(options)).ok_or(
            FiggyError::internal("a native wgpu adapter and device request completes at once"),
        )??;
        Self::try_new(
            RendererDevice::requested(device, queue)?,
            HEADLESS_FORMAT,
            options.column_pool_bytes,
        )
    }
}

impl crate::radial::RadialRenderer {
    /// A radial renderer with its own GPU device and no window, as
    /// [`Renderer::headless`] makes the cartesian one. A failed adapter or
    /// device request is [`RadialError::Gpu`](crate::radial::RadialError::Gpu).
    pub async fn headless(
        options: HeadlessOptions,
    ) -> std::result::Result<Self, crate::radial::RadialError> {
        let gpu = headless_device(options)
            .await
            .and_then(|(device, queue)| RendererDevice::requested(device, queue))
            .map_err(radial_gpu)?;
        Self::try_new(gpu, HEADLESS_FORMAT)
    }

    /// [`Self::headless`] with [`HeadlessOptions::default`], without an
    /// executor (native).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn headless_blocking() -> std::result::Result<Self, crate::radial::RadialError> {
        let gpu = crate::gpu_readback::ready_now(headless_device(HeadlessOptions::default()))
            .ok_or(FiggyError::internal(
                "a native wgpu adapter and device request completes at once",
            ))
            .and_then(|request| request)
            .and_then(|(device, queue)| RendererDevice::requested(device, queue))
            .map_err(radial_gpu)?;
        Self::try_new(gpu, HEADLESS_FORMAT)
    }
}

fn radial_gpu(error: FiggyError) -> crate::radial::RadialError {
    crate::radial::RadialError::Gpu(error.to_string())
}
