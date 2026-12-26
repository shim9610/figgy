//! The device limits that bound a context's data, and a helper to raise
//! them for an eframe app.

/// `limits` with the two limits that bound a figgy context's data raised to
/// what `adapter` supports: `max_storage_buffer_binding_size` and
/// `max_buffer_size`.
///
/// figgy keeps every column of a context in one GPU buffer bound as one
/// storage binding, so the data a context holds is bounded by these two
/// ([`FiggyContext::capacity`](crate::FiggyContext::capacity)). eframe
/// asks wgpu for its default limits, 128 MiB: 33.5M `f32` values or
/// 16.7M `f64` values in all. Pass
/// this to the device eframe creates, through
/// `WgpuSetupCreateNew::device_descriptor`; egui_figure creates no device
/// of its own.
///
/// ```no_run
/// # fn options() -> eframe::NativeOptions {
/// let mut options = eframe::NativeOptions {
///     renderer: eframe::Renderer::Wgpu,
///     ..Default::default()
/// };
/// if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
///     let base = setup.device_descriptor.clone();
///     setup.device_descriptor = std::sync::Arc::new(move |adapter| {
///         let mut descriptor = base(adapter);
///         descriptor.required_limits =
///             egui_figure::raise_data_limits(descriptor.required_limits, adapter);
///         descriptor
///     });
/// }
/// # options }
/// ```
///
/// Only these two limits move; every other limit stays as `limits` has it.
/// A limit `limits` already sets higher than the adapter's is lowered to
/// the adapter's, which the device would refuse anyway.
pub fn raise_data_limits(mut limits: wgpu::Limits, adapter: &wgpu::Adapter) -> wgpu::Limits {
    let supported = adapter.limits();
    limits.max_storage_buffer_binding_size = supported.max_storage_buffer_binding_size;
    limits.max_buffer_size = supported.max_buffer_size;
    limits
}

/// How much data a [`FiggyContext`](crate::FiggyContext) can hold on its
/// device, and how much it holds, counted in `f32` values.
///
/// The GPU stores a column at the width of its values: 4 bytes for an
/// `f32` value and 8 for an `f64` one, so an `f64` value takes two of
/// these. Each column also takes a 16-byte header (four of these).
///
/// A `MonotonicPlot` holds only its envelope (four values per pixel
/// column and channel), not its source's samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Capacity {
    /// The `f32` values the context's column pool can hold on this device:
    /// the smaller of `max_storage_buffer_binding_size` and
    /// `max_buffer_size`, over 4 bytes. An upload past it is refused
    /// ([`Error::UploadRefused`](crate::Error::UploadRefused)).
    pub values: u64,
    /// The pool's bytes the plots' columns hold now, over 4 bytes: an
    /// `f64` value counts twice and a column's header four times.
    pub values_in_use: u64,
}

impl Capacity {
    /// The capacity of a device with `limits`, holding `used_bytes`.
    pub(crate) fn of(limits: &wgpu::Limits, used_bytes: u64) -> Self {
        // The narrowest stored value, an `f32` lane (#630).
        let value = std::mem::size_of::<f32>() as u64;
        let binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        Self {
            values: binding / value,
            values_in_use: used_bytes / value,
        }
    }
}
