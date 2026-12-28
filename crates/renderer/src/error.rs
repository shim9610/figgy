//! Single error enum for all fallible figgy operations.
//!
//! Every failure reaches the caller as a value: product code has no panic
//! path (#152). An internal invariant that does not hold is a figgy bug and
//! returns [`FiggyError::Internal`]. Every `Renderer`, `WindowedRenderer`
//! and `MonotonicChart` call returns it (#497). The errors of the parts it
//! is built from are its sources, and `From` conversions let `?` propagate
//! them: [`AllocError`] from the column pool, `GpuPickError` from the
//! picker, `GpuExtentError` from the fit reductions and `RadialError` from
//! the radial chart's refusals (`FiggyError::Radial`).

use crate::data_render::AllocError;

/// The role of the face a text draws with, which
/// [`FiggyError::NoFont`] names (#525).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontRole {
    /// The standard text face: Liberation Sans when bundled (`font-sans`).
    Sans,
    /// The math face of formulas: New Computer Modern Math when bundled
    /// (`font-math`), or a registered face with an OpenType MATH table.
    Math,
    /// The text of a sketch chart, whose handwritten face is Dewdrop Pen
    /// when bundled (`font-handwritten`) and the standard chain otherwise.
    Handwritten,
}

impl std::fmt::Display for FontRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Sans => "sans",
            Self::Math => "math",
            Self::Handwritten => "handwritten",
        })
    }
}

/// Public error type returned across the figgy API.
#[derive(Debug)]
#[non_exhaustive]
pub enum FiggyError {
    /// Column pool allocation / management error.
    Pool(AllocError),

    /// Renderer-owned exact GPU picking failed.
    GpuPick(crate::gpu_pick::GpuPickError),

    /// A GPU extent reduction (a fit's column extents) failed.
    GpuExtent(crate::gpu_extent::GpuExtentError),

    /// A radial chart call failed.
    Radial(crate::radial::RadialError),

    /// A map chart call failed (#699).
    #[cfg(feature = "map")]
    Map(crate::map::MapError),

    /// A background pipeline compile that a readiness wait covers
    /// (`Renderer::series_ready`, `Renderer::pipelines_ready`) ended other
    /// than compiled.
    PipelineFailed(crate::renderer::PipelineFailure),

    /// A save's file name has an extension that names no export format
    /// (`Renderer::save_blocking`): use a `.png`, `.svg` or `.pdf` name, or
    /// name the format with `Renderer::save_as_blocking`.
    UnknownExportFormat {
        path: std::path::PathBuf,
    },

    /// Writing an exported file failed.
    WriteFailed {
        path: std::path::PathBuf,
        source: std::io::Error,
    },

    /// `Config.chart_area` has zero size (cannot raster).
    InvalidChartArea {
        width: u32,
        height: u32,
    },

    /// A renderer-owned chart config violates a render invariant.
    InvalidConfig {
        field: &'static str,
        /// Which rule failed; its `Display` is the sentence (#215).
        kind: crate::RuleKind,
    },

    /// CPU raster target allocation failed — typically a zero/oversized area.
    RasterWrapFailed {
        reason: String,
    },

    /// No compatible wgpu adapter found.
    AdapterUnavailable,

    /// wgpu device creation failed (unsupported limits/features).
    DeviceCreationFailed {
        reason: String,
    },

    /// wgpu surface creation failed (window handle incompatibility).
    SurfaceCreationFailed {
        reason: String,
    },

    /// wgpu surface configuration failed (unsupported/empty capabilities).
    SurfaceConfigurationFailed {
        reason: String,
    },

    /// Acquiring the next surface texture failed. `kind` says what the host
    /// does next (#469); `reason` is wgpu's status, for logs.
    SurfaceAcquireFailed {
        kind: SurfaceAcquireKind,
        reason: String,
    },

    /// The render target format cannot be used by figgy's blended pipelines.
    UnsupportedSurfaceFormat {
        format: wgpu::TextureFormat,
        reason: String,
    },

    /// A requested GPU resource exceeds the current device's limits.
    GpuResourceLimit {
        resource: &'static str,
        requested: u64,
        limit: u64,
    },

    /// A GPU resource allocation failed after passing static device limits.
    GpuResourceAllocationFailed {
        resource: &'static str,
        reason: String,
    },

    /// Referenced column id is not registered.
    UnknownColumn {
        id: String,
    },

    /// Registered host source has no resident GPU allocation yet.
    ColumnNotResident {
        id: String,
    },

    InvalidStreamSource {
        id: String,
        reason: &'static str,
    },

    /// A range of a chunked column upload (`Renderer::begin_column_upload`,
    /// #311) was refused, or the upload was committed before every value was
    /// written. A refused range changes nothing.
    InvalidColumnUpload {
        id: String,
        reason: &'static str,
    },

    /// The column id belongs to renderer maintenance and is not host-mutable.
    ReservedColumnId {
        id: String,
    },

    /// Renderer-owned chart id is not live in this renderer.
    UnknownChart {
        id: crate::renderer::ChartId,
    },

    /// A pick that reads the drawn ink came before the chart's first
    /// on-screen prepare (#498): the ink masks it reads are those of a
    /// chart that has been shown by [`crate::Renderer::prepare_registered`]
    /// (or a windowed draw), so the host prepares or draws the chart once,
    /// then picks. The pick itself draws the masks (#569).
    NotPrepared {
        id: crate::renderer::ChartId,
    },

    /// A checked identity/revision issuer has no successor.
    CounterExhausted {
        counter: &'static str,
    },

    /// An invocation token no longer identifies current renderer state.
    StaleStateToken {
        reason: String,
    },

    /// A renderer-state candidate could not reserve CPU memory before commit.
    StateAllocationFailed {
        resource: &'static str,
        reason: String,
    },

    /// A series declaration is internally inconsistent for the requested
    /// render path.
    InvalidSeriesConfig {
        series_id: String,
        /// Which rule failed; its `Display` is the sentence (#215).
        kind: crate::RuleKind,
    },

    /// A read of value `index` of a column of `len` values
    /// (`Renderer::read_column_words`, #497).
    ColumnIndexOutOfRange {
        index: usize,
        len: usize,
    },

    /// Handle generation no longer matches after an invalidating pool mutation.
    StaleHandle {
        generation: u32,
        current: u32,
    },

    /// A `PreparedFrame` no longer matches its captured renderer resources —
    /// for example it belongs to another renderer, the target pipeline or pool
    /// layout changed, a captured column allocation was replaced, or a
    /// captured `ChartView` was rewritten after `Renderer::prepare`.
    /// Recovery: build the current items and call `prepare` again.
    StalePreparedFrame {
        reason: String,
    },

    /// An internal invariant did not hold. This is a figgy bug; it is
    /// reported instead of panicking so the host keeps running (#152).
    Internal {
        invariant: &'static str,
    },

    /// The GPU reported a validation or internal error for figgy's work.
    GpuValidation {
        resource: &'static str,
        reason: String,
    },

    /// Font bytes handed to [`register_font_bytes`](crate::text_render::register_font_bytes)
    /// hold no face the text stack can use.
    InvalidFont {
        reason: &'static str,
    },

    /// No face can draw text of `role` (#525): the bundled face of that
    /// role is compiled out (the `font-sans`, `font-math` or
    /// `font-handwritten` Cargo feature is off), no font was registered with
    /// [`register_font_bytes`](crate::text_render::register_font_bytes), and
    /// on native no system font resolves. A math formula needs a face with
    /// an OpenType MATH table. The call that would draw the text returns it
    /// instead of drawing `.notdef` boxes; measurement lays the text out
    /// empty. A sketch chart without the handwritten face draws with the
    /// standard chain, which is not this error.
    NoFont {
        role: FontRole,
    },

    /// The wgpu device was lost. Every later GPU call on this renderer
    /// returns this error; the host recreates the device and the renderer.
    DeviceLost {
        reason: String,
    },

    /// The OS could not start the native poll thread of a
    /// [`RendererDevice`](crate::RendererDevice), which completes
    /// asynchronous GPU waits. `RendererDevice::blocking`
    /// builds a bundle without one.
    PollThreadStartFailed {
        reason: String,
    },

    /// A monotonic chart's resize or layout fit (#271), or an export at
    /// another scale, would move the x-to-pixel mapping of a monotonic
    /// series without its group's source: `change` says how (the plot width
    /// in device pixels, for one). The renderer keeps no copy of the
    /// samples, so the call that moves it takes the source
    /// (`MonotonicChart::resize`, `MonotonicChart::fit_layout`,
    /// `ExportSource::Monotonic`). The refused call changes nothing. A frame
    /// or a pick never fails with it.
    MonotonicSourceRequired {
        series_id: String,
        change: crate::monotonic::MappingChange,
    },

    /// A vector export with data marks (`VectorData::Marks`, #752) of a
    /// document whose series `series_id` cannot be written as vector marks:
    /// `reason` names what it draws. `series_id` is empty for a radial
    /// chart, which has no series (#792). Nothing is written; the host
    /// exports that document with `VectorData::Image`.
    VectorDataUnsupported {
        series_id: String,
        reason: &'static str,
    },

    /// A vector export that embeds its text's faces (`VectorText::Text`,
    /// #793; a PDF always does) uses a face whose OS/2 `fsType` forbids
    /// embedding it (a
    /// restricted licence, or bitmap embedding only): `family` names it.
    /// Nothing is written; the host exports with `VectorText::Outlines` or
    /// draws the text with another face.
    FontEmbeddingRestricted {
        family: String,
    },

    /// An SVG or PDF export whose paper size (`ExportOptions::paper`,
    /// #904) has a width or height that is not finite or not above zero,
    /// in points. Nothing is written.
    InvalidPaperSize {
        width: f32,
        height: Option<f32>,
    },

    /// A vector export with text written as text (`VectorText::Text`,
    /// #793) in a build without the `vector-text` feature: `reason` says
    /// so. Nothing is written.
    VectorTextUnsupported {
        reason: &'static str,
    },

    /// A monotonic call (#271) on group `group` was refused by the
    /// envelope core: an invalid grid or mapping, an x axis that is not
    /// linear and unbroken, an append before a full call or with another
    /// channel count, or a slide over samples that were not kept.
    Monotonic {
        group: String,
        error: crate::monotonic::MonotonicError,
    },

    /// No series of the chart names monotonic group `group` (#271).
    UnknownMonotonicGroup {
        group: String,
    },

    /// An asynchronous GPU wait on a bundle built with
    /// `RendererDevice::blocking`: it has
    /// no poll thread to complete the wait. Use the `_blocking` call, or
    /// build the bundle with [`RendererDevice::new`](crate::RendererDevice::new).
    AsyncWaitUnavailable,
}

impl std::fmt::Display for FiggyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pool(e) => write!(f, "column pool: {e}"),
            Self::GpuPick(e) => write!(f, "GPU pick: {e}"),
            Self::GpuExtent(e) => write!(f, "GPU extent: {e}"),
            Self::Radial(e) => write!(f, "radial chart: {e}"),
            #[cfg(feature = "map")]
            Self::Map(e) => write!(f, "map chart: {e}"),
            Self::PipelineFailed(failure) => write!(f, "pipeline compile failed: {failure}"),
            Self::UnknownExportFormat { path } => write!(
                f,
                "no export format for the file name {path:?}: use a .png, .svg or .pdf name, or \
                 name the format with save_as_blocking"
            ),
            Self::WriteFailed { path, source } => write!(f, "writing {path:?} failed: {source}"),
            Self::InvalidChartArea { width, height } => {
                write!(f, "invalid chart area: {width}x{height}")
            }
            Self::InvalidConfig { field, kind } => {
                write!(f, "invalid chart config field {field}: {kind}")
            }
            Self::RasterWrapFailed { reason } => write!(f, "raster wrap failed: {reason}"),
            Self::AdapterUnavailable => write!(
                f,
                "no compatible wgpu adapter: install or update a GPU driver, or choose a \
                 backend with the WGPU_BACKEND environment variable (a software adapter \
                 such as lavapipe or WARP is enough)"
            ),
            Self::DeviceCreationFailed { reason } => {
                write!(f, "wgpu device creation failed: {reason}")
            }
            Self::SurfaceCreationFailed { reason } => {
                write!(f, "wgpu surface creation failed: {reason}")
            }
            Self::SurfaceConfigurationFailed { reason } => {
                write!(f, "wgpu surface configuration failed: {reason}")
            }
            Self::SurfaceAcquireFailed { kind, reason } => {
                write!(f, "wgpu surface acquire failed ({kind:?}): {reason}")
            }
            Self::UnsupportedSurfaceFormat { format, reason } => {
                write!(f, "unsupported surface format {format:?}: {reason}")
            }
            Self::GpuResourceLimit {
                resource,
                requested,
                limit,
            } => write!(
                f,
                "{resource} exceeds GPU limit: requested {requested}, limit {limit}"
            ),
            Self::GpuResourceAllocationFailed { resource, reason } => {
                write!(f, "{resource} GPU allocation failed: {reason}")
            }
            Self::UnknownColumn { id } => write!(
                f,
                "unknown column id: {id}; register it with add_column before a series, \
                 a fit or a query names it"
            ),
            Self::ColumnNotResident { id } => {
                write!(f, "column is registered but not GPU resident: {id}")
            }
            Self::InvalidStreamSource { id, reason } => {
                write!(f, "invalid streamed source {id}: {reason}")
            }
            Self::InvalidColumnUpload { id, reason } => {
                write!(f, "column upload {id}: {reason}")
            }
            Self::ReservedColumnId { id } => {
                write!(f, "column id is reserved for renderer maintenance: {id}")
            }
            Self::UnknownChart { id } => write!(f, "unknown chart id: {id:?}"),
            Self::NotPrepared { id } => write!(
                f,
                "chart {id:?} has not been prepared on screen yet: prepare or draw it before picking"
            ),
            Self::CounterExhausted { counter } => {
                write!(f, "renderer counter exhausted: {counter}")
            }
            Self::StaleStateToken { reason } => write!(f, "stale renderer state token: {reason}"),
            Self::StateAllocationFailed { resource, reason } => {
                write!(f, "{resource} allocation failed: {reason}")
            }
            Self::InvalidSeriesConfig { series_id, kind } => {
                write!(f, "invalid series config for {series_id}: {kind}")
            }
            Self::StaleHandle {
                generation,
                current,
            } => write!(
                f,
                "stale column handle (handle generation {generation}, pool generation {current})"
            ),
            Self::ColumnIndexOutOfRange { index, len } => {
                write!(f, "value index {index} is outside a column of {len} values")
            }
            Self::StalePreparedFrame { reason } => {
                write!(f, "stale prepared frame: {reason}")
            }
            Self::InvalidFont { reason } => write!(f, "invalid font: {reason}"),
            Self::NoFont { role } => write!(
                f,
                "no font can draw {role} text: enable the bundled font feature or register a font"
            ),
            Self::Internal { invariant } => {
                write!(f, "internal invariant failed (figgy bug): {invariant}")
            }
            Self::GpuValidation { resource, reason } => {
                write!(f, "{resource}: GPU error: {reason}")
            }
            Self::DeviceLost { reason } => write!(f, "wgpu device lost: {reason}"),
            Self::PollThreadStartFailed { reason } => {
                write!(f, "could not start the GPU poll thread: {reason}")
            }
            Self::MonotonicSourceRequired { series_id, change } => write!(
                f,
                "monotonic series {series_id}: the call would move its x mapping ({change:?}); \
                 the call takes the group's source"
            ),
            Self::VectorDataUnsupported { series_id, reason } if series_id.is_empty() => {
                write!(f, "{reason} cannot be exported as vector marks")
            }
            Self::VectorDataUnsupported { series_id, reason } => write!(
                f,
                "series {series_id} cannot be exported as vector marks: {reason}"
            ),
            Self::FontEmbeddingRestricted { family } => write!(
                f,
                "the font {family:?} may not be embedded (its OS/2 fsType restricts it): \
                 export its text as outlines"
            ),
            Self::InvalidPaperSize { width, height } => write!(
                f,
                "paper size {width} x {height:?} pt: each side must be finite and above zero"
            ),
            Self::VectorTextUnsupported { reason } => {
                write!(f, "text cannot be written as text: {reason}")
            }
            Self::Monotonic { group, error } => write!(f, "monotonic group {group}: {error}"),
            Self::UnknownMonotonicGroup { group } => {
                write!(f, "no series of the chart names monotonic group {group}")
            }
            Self::AsyncWaitUnavailable => write!(
                f,
                "asynchronous GPU wait on a blocking-only device bundle (no poll thread)"
            ),
        }
    }
}

impl std::error::Error for FiggyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Pool(e) => Some(e),
            Self::GpuPick(e) => Some(e),
            Self::GpuExtent(e) => Some(e),
            Self::Radial(e) => Some(e),
            #[cfg(feature = "map")]
            Self::Map(e) => Some(e),
            Self::PipelineFailed(failure) => Some(failure),
            Self::WriteFailed { source, .. } => Some(source),
            Self::Monotonic { error, .. } => Some(error),
            _ => None,
        }
    }
}

impl From<AllocError> for FiggyError {
    fn from(e: AllocError) -> Self {
        Self::Pool(e)
    }
}

impl From<crate::gpu_extent::GpuExtentError> for FiggyError {
    fn from(error: crate::gpu_extent::GpuExtentError) -> Self {
        Self::GpuExtent(error)
    }
}

impl From<crate::radial::RadialError> for FiggyError {
    fn from(error: crate::radial::RadialError) -> Self {
        Self::Radial(error)
    }
}

#[cfg(feature = "map")]
impl From<crate::map::MapError> for FiggyError {
    fn from(error: crate::map::MapError) -> Self {
        Self::Map(error)
    }
}

impl From<crate::renderer::PipelineFailure> for FiggyError {
    fn from(failure: crate::renderer::PipelineFailure) -> Self {
        Self::PipelineFailed(failure)
    }
}

/// What a host does after [`FiggyError::SurfaceAcquireFailed`] (#469).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SurfaceAcquireKind {
    /// No frame this time (a timeout, an occluded window, or a validation
    /// error wgpu has already reported): skip the frame and draw the next
    /// one as usual.
    Skip,
    /// The surface still did not match its configuration after the draw
    /// reconfigured it once at its current size: call
    /// `WindowedRenderer::resize` with the window's current size, then
    /// draw again.
    Reconfigure,
    /// The surface is lost and must be created again: call
    /// `WindowedRenderer::replace_surface` with the window and its current
    /// size (#474), which keeps the device, the columns and the charts. If
    /// that fails the renderer is unchanged; the host then drops it and
    /// builds a new one for the window (`Renderer::for_window` or
    /// `Renderer::for_window_blocking`). A device that is lost as well
    /// reports [`FiggyError::DeviceLost`] instead.
    Lost,
}

impl From<crate::gpu_pick::GpuPickError> for FiggyError {
    fn from(error: crate::gpu_pick::GpuPickError) -> Self {
        match error {
            // One variant for a lost device on every call (#469).
            crate::gpu_pick::GpuPickError::DeviceLost { reason } => Self::DeviceLost { reason },
            other => Self::GpuPick(other),
        }
    }
}

impl FiggyError {
    /// The error for an internal invariant that did not hold.
    pub(crate) const fn internal(invariant: &'static str) -> Self {
        Self::Internal { invariant }
    }
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, FiggyError>;
