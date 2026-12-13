//! The device limits that bound a context's data, and a helper to raise
//! them for an eframe app.

/// `limits` with the two limits that bound a figgy context's data raised to
/// what `adapter` supports: `max_storage_buffer_binding_size` and
/// `max_buffer_size`.
///
/// figgy keeps every column of a context in one GPU buffer bound as one
/// storage binding, so the data a context holds is bounded by these two
/// ([`FiggyContext::capacity`](crate::FiggyContext::capacity)). eframe
/// asks wgpu for its default limits, 128 MiB: 16.7M values in all. Pass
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
/// device, and how much it holds: values of any item's columns, 8 bytes
/// each on the GPU.
///
/// A `MonotonicPlot` holds only its envelope (four values per pixel
/// column and channel), not its source's samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Capacity {
    /// The values the context's column pool can hold on this device: the
    /// smaller of `max_storage_buffer_binding_size` and `max_buffer_size`,
    /// over the bytes per value. An upload past it is refused
    /// ([`Error::UploadRefused`](crate::Error::UploadRefused)).
    pub values: u64,
    /// The values the plots' columns hold now.
    pub values_in_use: u64,
}

impl Capacity {
    /// The capacity of a device with `limits`, holding `used_bytes`.
    pub(crate) fn of(limits: &wgpu::Limits, used_bytes: u64) -> Self {
        let value = renderer::COLUMN_VALUE_BYTES as u64;
        let binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        Self {
            values: binding / value,
            values_in_use: used_bytes / value,
        }
    }
}
