//! Helpers the integration tests share (#341): renderers on the shared test
//! device, columns, colours, pixel probes, exports and artifact writers.
//! Each was copied byte for byte into several test files; it lives here
//! once. Where copies of one helper differed, each version keeps its own
//! name here, and a test file imports the one it used under its old name
//! (`use harness::renderer_rgba as renderer;`).
//!
//! A binary that includes this file also includes `support/gpu.rs` as
//! `test_gpu`, which holds the shared device.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use crate::test_gpu::{self, BlockOn as _};
use ::renderer::config::{AxisScale, Category};
use ::renderer::data_config::{
    CategoryBarDirection, CategoryBarStyle, DataScatterStyleConfig, ScatterShape, XySeries,
};
use ::renderer::layout::{Rect, RectF};
use ::renderer::{
    Chart, ChartId, Color, Config, CpuTextMeasure, DataRenderType, GpuPickRequest, Material,
    PickedData, RasterImage, RegisteredChartDrawItem, Renderer, RendererDevice, SeriesConfig,
};
use ::renderer::{RadialChartId, RadialChartMut};

// ── Showing a registered chart ──────────────────────────────────────────

/// Show registered chart `id` as a pick `request` sees it, and run one
/// on-screen prepare: a registered chart's pick hits only drawn ink, read
/// from the ink masks its on-screen prepare draws (#381). The chart is
/// letterboxed onto the request's display panel (the document fills it
/// when the panel is the document at `display_scale`), or drawn as stored
/// when the panel is the stored document at 1x.
pub fn show_for_pick(r: &mut Renderer, id: ChartId, request: &GpuPickRequest) {
    let panel = request.display_panel_px;
    let document = r.chart(id).unwrap().config().document_area();
    let stored = request.display_scale == 1.0
        && panel.x == document.x
        && panel.y == document.y
        && panel.width == document.width
        && panel.height == document.height;
    if !stored {
        assert_eq!((panel.x, panel.y), (0, 0), "a display panel at the origin");
        r.chart_mut(id)
            .unwrap()
            .set_display(Some((panel.width, panel.height)))
            .unwrap();
    }
    let (config, rect, scale) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &chart,
            rect,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    r.prepare_registered(&mut [RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])
    .unwrap();
}

/// [`show_for_pick`] for monotonic chart `id` (#271), drawn as stored.
pub fn show_monotonic_for_pick(r: &mut Renderer, id: ::renderer::MonotonicChartId) {
    let config = r.monotonic_chart_ref(id).unwrap().config().clone();
    let chart = Chart::new(config.clone());
    let mut view = r
        .create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())
        .unwrap();
    r.prepare_monotonic(&mut [::renderer::MonotonicChartDrawItem {
        chart: id,
        view: &mut view,
    }])
    .unwrap();
}

/// What the screen shows of registered chart `id` placed as `request`
/// places it: its on-screen prepare painted into a target of the display
/// panel's size, cleared to transparent, read back as straight RGBA. The
/// ink a pick reads is this draw's data layer (#381).
pub fn screen_rgba(r: &mut Renderer, id: ChartId, request: &GpuPickRequest) -> RasterImage {
    let panel = request.display_panel_px;
    let document = r.chart(id).unwrap().config().document_area();
    let stored = request.display_scale == 1.0 && panel == document;
    if !stored {
        r.chart_mut(id)
            .unwrap()
            .set_display(Some((panel.width, panel.height)))
            .unwrap();
    }
    let (config, rect, scale) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &chart,
            rect,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    let prepared = r
        .prepare_registered(&mut [RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .unwrap();
    capture_prepared(
        r,
        &prepared,
        (panel.x + panel.width, panel.y + panel.height),
    )
}

/// `prepared` painted into a `w × h` target cleared to transparent, read
/// back as straight RGBA: what the screen shows of an on-screen prepare.
pub fn capture_prepared(
    r: &mut Renderer,
    prepared: &renderer::PreparedFrame,
    (w, h): (u32, u32),
) -> RasterImage {
    let (device, queue) = test_gpu::shared_device();
    let format = r.surface_format();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screen capture"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    // A multisampled host (a window) draws into its multisampled target
    // and resolves it into the captured one.
    let samples = r.target_sample_count();
    let msaa = (samples > 1).then(|| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("screen capture samples"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("screen capture"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: msaa.as_ref().unwrap_or(&target),
                depth_slice: None,
                resolve_target: msaa.as_ref().map(|_| &target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        r.paint_prepared(&mut pass, (w, h), prepared).unwrap();
    }
    let bpr = (w * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screen capture readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bpr),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    r.end_gpu_frame();
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let bgra = matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    );
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = &mapped[(y * bpr) as usize..][..(w * 4) as usize];
        for px in row.chunks_exact(4) {
            let [r0, g, b, a] = [px[0], px[1], px[2], px[3]];
            let (red, blue) = if bgra { (b, r0) } else { (r0, b) };
            // Premultiplied to straight alpha.
            let un = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                }
            };
            rgba.extend_from_slice(&[un(red), un(g), un(blue), a]);
        }
    }
    drop(mapped);
    RasterImage {
        width: w,
        height: h,
        rgba,
    }
}

/// [`show_for_pick`] as a method, so a pick reads
/// `r.shown(id, &request).chart_mut(id)?.pick(request)` whether `r` is a
/// renderer or a borrow of one.
pub trait ShowForPick {
    fn shown(&mut self, id: ChartId, request: &GpuPickRequest) -> &mut Renderer;
}

impl ShowForPick for Renderer {
    fn shown(&mut self, id: ChartId, request: &GpuPickRequest) -> &mut Renderer {
        show_for_pick(self, id, request);
        self
    }
}

// ── Renderers ───────────────────────────────────────────────────────────

/// The shared test device in a bundle of its own per call, so each renderer
/// a test builds charges its own ledger and budget (#160).
pub fn gpu() -> RendererDevice {
    let (d, q) = test_gpu::shared_device();
    RendererDevice::new(d, q).expect("figgy poll thread")
}

/// A device of its own, created for this call.
pub fn fresh_gpu() -> RendererDevice {
    let (device, queue) = test_gpu::device();
    RendererDevice::new(device, queue).expect("figgy poll thread")
}

/// A renderer on the shared device, `Bgra8Unorm`, with a `budget`-byte pool.
pub fn renderer_with(budget: u64) -> Renderer {
    let (device, queue) = test_gpu::shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        budget,
    )
    .expect("renderer init")
}

/// [`renderer_with`] a 4 MiB pool, for the files whose renderer helper
/// returned an `Option`.
pub fn try_renderer() -> Option<Renderer> {
    Some(renderer_with(4 * 1024 * 1024))
}

/// [`renderer_with`] a 16 MiB pool.
pub fn renderer_16mib() -> Renderer {
    renderer_with(16 * 1024 * 1024)
}

/// [`renderer_with`] a 64 MiB pool.
pub fn renderer_bgra() -> Renderer {
    renderer_with(64 * 1024 * 1024)
}

/// A renderer on the shared device, `Rgba8Unorm`, with a 4 MiB pool.
pub fn renderer_rgba() -> Renderer {
    let (device, queue) = test_gpu::shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
}

pub fn headless_renderer() -> Renderer {
    Renderer::headless_blocking(renderer::HeadlessOptions::new()).expect("headless renderer")
}

/// A renderer on the shared device with one radial chart registered
/// (#512): the radial tests' renderer.
pub fn radial_renderer() -> RadialHost {
    RadialHost::new(gpu())
}

/// A [`Renderer`] and the radial chart a test draws through it (#512). It
/// derefs to the renderer; [`Self::radial`] is the chart's handle.
pub struct RadialHost {
    pub renderer: Renderer,
    pub id: RadialChartId,
}

impl RadialHost {
    /// The column pool a radial test's renderer starts with: radial charts
    /// use none, so the smallest one that keeps the renderer cheap.
    pub const POOL_BYTES: u64 = 64 * 1024;

    /// A renderer on `gpu` drawing into `Rgba8Unorm`, with one radial chart.
    pub fn new(gpu: RendererDevice) -> Self {
        Self::with_format(gpu, wgpu::TextureFormat::Rgba8Unorm).expect("radial renderer")
    }

    /// A renderer on `gpu` drawing into `format`, with one radial chart.
    pub fn with_format(
        gpu: RendererDevice,
        format: wgpu::TextureFormat,
    ) -> Result<Self, renderer::FiggyError> {
        Self::on(Renderer::try_new(gpu, format, Self::POOL_BYTES)?)
    }

    /// A headless renderer with one radial chart.
    pub fn headless() -> Self {
        Self::on(headless_renderer()).expect("radial chart")
    }

    /// `renderer` with one radial chart registered, on
    /// [`Self::placeholder`] until a test stores its own document.
    pub fn on(mut renderer: Renderer) -> Result<Self, renderer::FiggyError> {
        let id = renderer.register_radial_chart(Self::placeholder())?;
        Ok(Self { renderer, id })
    }

    /// The document a radial test's chart is registered with: one slice.
    pub fn placeholder() -> renderer::RadialChart {
        renderer::RadialChart::new()
            .with_labels(renderer::RadialLabels::None)
            .with_slices(vec![renderer::RadialSlice::new("placeholder", 1.0, RED)])
    }

    /// The radial chart's calls.
    pub fn radial(&mut self) -> RadialChartMut<'_> {
        self.renderer
            .radial_chart(self.id)
            .expect("the test's radial chart is registered")
    }

    /// The radial chart's calls, on `chart` stored as its document first
    /// ([`RadialChartMut::set_chart`], #512): a test that edits its own
    /// copy of the document stores each edit before it draws.
    pub fn radial_with(&mut self, chart: &renderer::RadialChart) -> RadialChartMut<'_> {
        let mut radial = self.radial();
        radial
            .set_chart(chart.clone())
            .expect("the test's radial document validates");
        radial
    }
}

impl std::ops::Deref for RadialHost {
    type Target = Renderer;
    fn deref(&self) -> &Renderer {
        &self.renderer
    }
}

impl std::ops::DerefMut for RadialHost {
    fn deref_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
    }
}

pub fn measure(cfg: &Config) -> CpuTextMeasure {
    CpuTextMeasure::for_style(&cfg.draw_style)
}

// ── Data ────────────────────────────────────────────────────────────────

pub fn col(data: Vec<f64>) -> Vec<f64> {
    data
}

pub fn upload(r: &mut Renderer, id: &str, data: Vec<f64>) {
    r.add_column(id, &data).unwrap();
}

pub fn categories(n: usize) -> Vec<Category> {
    (0..n)
        .map(|i| Category::new(format!("c{i}"), format!("Cat {i}")))
        .collect()
}

pub const DIRECTIONS: [CategoryBarDirection; 2] = [
    CategoryBarDirection::Vertical,
    CategoryBarDirection::Horizontal,
];

pub const SCALES: [f32; 2] = [1.0, 2.0];

pub fn flat_style() -> CategoryBarStyle {
    CategoryBarStyle::new()
        .with_material(Material::Flat)
        .with_corner_radius(0.0)
        .with_outline(false)
}

pub fn markers(id: &str, x: &str, y: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(color)
                .with_point_shape(ScatterShape::SquareFilled)
                .with_point_size(8.0)
                .with_point_style_table(None)
                .with_point_style_index_column(None)
                .with_point_style_overrides(None)
                .with_point_color_map(None)
                .with_point_size_map(None),
        )),
    )
}

pub fn picked(mut config: ::renderer::Config, series_id: &str, index: usize) -> ::renderer::Config {
    config.picked_data = Some(::renderer::DataSelectionsConfig::new().with_refs(vec![
        ::renderer::PickedDataRef::Point {
            source_id: None,
            series_id: series_id.into(),
            point_index: index,
        },
    ]));
    config
}

// ── Colours ─────────────────────────────────────────────────────────────
// The files wrote these either as `Color { .. }` literals or with
// `Color::from_rgb8`; both give the same value (`255 / 255.0 == 1.0`).

pub const RED: Color = Color::from_rgb8(255, 0, 0);
pub const GREEN: Color = Color::from_rgb8(0, 255, 0);
pub const BLUE: Color = Color::from_rgb8(0, 0, 255);
pub const CYAN: Color = Color::from_rgb8(0, 255, 255);
pub const MAGENTA: Color = Color::from_rgb8(255, 0, 255);
pub const ORANGE: Color = Color::from_rgb8(255, 128, 0);
pub const YELLOW: Color = Color::from_rgb8(255, 255, 0);
/// The `GREEN` of the energy-level and radar tests.
pub const MID_GREEN: Color = Color::from_rgb8(0, 200, 0);
/// The `GREEN` of the parallel-coordinates and pick agreement tests.
pub const DARK_GREEN: Color = Color {
    r: 0.0,
    g: 0.6,
    b: 0.0,
    a: 1.0,
};

pub fn to8(v: f32) -> i32 {
    (v.clamp(0.0, 1.0) * 255.0).round() as i32
}

// ── Pixel probes ────────────────────────────────────────────────────────

/// The pixel at `(x, y)` as a slice.
pub fn pixel(img: &RasterImage, x: u32, y: u32) -> &[u8] {
    let i = ((y * img.width + x) * 4) as usize;
    &img.rgba[i..i + 4]
}

/// The pixel at `(x, y)` as an array.
pub fn pixel_rgba(img: &RasterImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i],
        img.rgba[i + 1],
        img.rgba[i + 2],
        img.rgba[i + 3],
    ]
}

/// The pixel containing the point `(x, y)`, clamped into the image.
pub fn pixel_at(img: &RasterImage, (x, y): (f64, f64)) -> [u8; 4] {
    let x = (x.floor() as i64).clamp(0, i64::from(img.width) - 1) as u32;
    let y = (y.floor() as i64).clamp(0, i64::from(img.height) - 1) as u32;
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i],
        img.rgba[i + 1],
        img.rgba[i + 2],
        img.rgba[i + 3],
    ]
}

/// The polar tests' copy of [`pixel_at`], which spells the conversions with
/// `as`.
pub fn pixel_at_polar(img: &RasterImage, (x, y): (f64, f64)) -> [u8; 4] {
    let x = (x.floor() as i64).clamp(0, img.width as i64 - 1) as u32;
    let y = (y.floor() as i64).clamp(0, img.height as i64 - 1) as u32;
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i],
        img.rgba[i + 1],
        img.rgba[i + 2],
        img.rgba[i + 3],
    ]
}

/// The pixel nearest `(x, y)`, which must lie inside the image.
pub fn pixel_rounded(img: &RasterImage, x: f32, y: f32) -> [u8; 4] {
    let (x, y) = (x.round() as u32, y.round() as u32);
    assert!(
        x < img.width && y < img.height,
        "probe ({x}, {y}) outside the image"
    );
    let i = ((y * img.width + x) * 4) as usize;
    img.rgba[i..i + 4].try_into().unwrap()
}

pub fn count(img: &RasterImage, pred: fn(&[u8]) -> bool) -> usize {
    img.rgba.chunks_exact(4).filter(|p| pred(p)).count()
}

// Opaque pure colours: alpha and the named channels above 200, the rest
// below 60.

pub fn is_red(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && p[1] < 60 && p[2] < 60
}

pub fn is_green(p: &[u8]) -> bool {
    p[3] > 200 && p[1] > 200 && p[0] < 60 && p[2] < 60
}

pub fn is_blue(p: &[u8]) -> bool {
    p[3] > 200 && p[2] > 200 && p[0] < 60 && p[1] < 60
}

pub fn is_cyan(p: &[u8]) -> bool {
    p[3] > 200 && p[1] > 200 && p[2] > 200 && p[0] < 60
}

pub fn is_magenta(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && p[2] > 200 && p[1] < 60
}

pub fn is_orange(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && (90..170).contains(&p[1]) && p[2] < 60
}

pub fn is_yellow(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && p[1] > 200 && p[2] < 60
}

// The same predicates on an array pixel.

pub fn is_red_rgba(p: [u8; 4]) -> bool {
    p[3] > 200 && p[0] > 200 && p[1] < 60 && p[2] < 60
}

pub fn is_blue_rgba(p: [u8; 4]) -> bool {
    p[3] > 200 && p[2] > 200 && p[0] < 60 && p[1] < 60
}

pub fn is_magenta_rgba(p: [u8; 4]) -> bool {
    p[3] > 200 && p[0] > 200 && p[2] > 200 && p[1] < 60
}

pub fn is_empty_rgba(p: [u8; 4]) -> bool {
    p[3] < 16
}

// Thresholds 180 and 80, for antialiased marks.

pub fn is_red_soft(p: &[u8]) -> bool {
    p[3] > 180 && p[0] > 180 && p[1] < 80 && p[2] < 80
}

/// The default picked-highlight magenta.
pub fn is_selection(p: &[u8]) -> bool {
    p[3] > 180 && p[0] > 180 && p[2] > 180 && p[1] < 80
}

// Line ink: any visible coverage of a mostly pure colour.

pub fn is_red_ink(p: &[u8]) -> bool {
    p[3] > 16 && p[0] > 120 && p[1] < 90 && p[2] < 90
}

pub fn is_green_ink(p: &[u8]) -> bool {
    p[3] > 16 && p[1] > 120 && p[0] < 90 && p[2] < 90
}

pub fn is_blue_ink(p: &[u8]) -> bool {
    p[3] > 16 && p[2] > 120 && p[0] < 90 && p[1] < 90
}

pub fn is_empty_ink(p: &[u8]) -> bool {
    p[3] <= 16
}

/// Within 40 of `color` on each channel.
pub fn is(color: Color) -> impl Fn([u8; 4]) -> bool {
    let [r, g, b] = [color.r, color.g, color.b].map(|c| (c * 255.0).round() as i32);
    move |p| {
        (p[0] as i32 - r).abs() < 40 && (p[1] as i32 - g).abs() < 40 && (p[2] as i32 - b).abs() < 40
    }
}

/// The centroid of the pixels matching `pred` within `radius` of `(cx, cy)`.
pub fn centroid(
    img: &RasterImage,
    (cx, cy): (f32, f32),
    radius: f32,
    pred: impl Fn([u8; 4]) -> bool,
) -> Option<(f32, f32)> {
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    let lo = |c: f32| (c - radius).max(0.0) as u32;
    for y in lo(cy)..((cy + radius) as u32).min(img.height) {
        for x in lo(cx)..((cx + radius) as u32).min(img.width) {
            if pred(pixel_rgba(img, x, y)) {
                sx += x as f32 + 0.5;
                sy += y as f32 + 0.5;
                n += 1.0;
            }
        }
    }
    (n > 0.0).then(|| (sx / n, sy / n))
}

/// Whether any pixel within `radius` of `centre` satisfies `pred`.
pub fn any_within(
    img: &RasterImage,
    centre: (f64, f64),
    radius: f64,
    pred: fn([u8; 4]) -> bool,
) -> bool {
    let n = radius.ceil() as i64;
    (-n..=n).any(|dy| {
        (-n..=n).any(|dx| {
            pred(pixel_at_polar(
                img,
                (centre.0 + dx as f64, centre.1 + dy as f64),
            ))
        })
    })
}

pub fn ink(image: &RasterImage, r: RectF, scale: f32) -> usize {
    let x0 = (r.x * scale).floor().max(0.) as u32;
    let y0 = (r.y * scale).floor().max(0.) as u32;
    let x1 = ((r.x + r.width) * scale).ceil().min(image.width as f32) as u32;
    let y1 = ((r.y + r.height) * scale).ceil().min(image.height as f32) as u32;
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| ((y * image.width + x) * 4) as usize))
        .filter(|&i| image.rgba[i..i + 3].iter().any(|v| *v < 200))
        .count()
}

// ── Category slots ──────────────────────────────────────────────────────

/// An export-pixel region `(x0, y0, x1, y1)`.
pub type Region = (u32, u32, u32, u32);

/// Bounding box `(x0, y0, x1, y1)` (inclusive) of the pixels `pred` accepts
/// within `region` (export pixels, end exclusive).
pub fn bbox(img: &RasterImage, region: Region, pred: fn(&[u8]) -> bool) -> Option<Region> {
    let mut found: Option<Region> = None;
    for y in region.1..region.3.min(img.height) {
        for x in region.0..region.2.min(img.width) {
            if pred(pixel(img, x, y)) {
                let b = found.get_or_insert((x, y, x, y));
                *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
            }
        }
    }
    found
}

/// Export-pixel region of category `k`'s slot (the whole value extent).
pub fn slot(chart: &Chart, direction: CategoryBarDirection, k: usize, scale: f32) -> Region {
    let da = chart.config().data_area().expect("data area");
    let s = |v: f32| (v * scale).round() as u32;
    match direction {
        CategoryBarDirection::Vertical => {
            let w = da.width as f32 / 3.0;
            let x0 = da.x as f32 + w * k as f32;
            (
                s(x0),
                s(da.y as f32),
                s(x0 + w),
                s((da.y + da.height) as f32),
            )
        }
        CategoryBarDirection::Horizontal => {
            let h = da.height as f32 / 3.0;
            let y1 = (da.y + da.height) as f32 - h * k as f32;
            (
                s(da.x as f32),
                s(y1 - h),
                s((da.x + da.width) as f32),
                s(y1),
            )
        }
    }
}

pub fn across_span(b: Region, direction: CategoryBarDirection) -> (u32, u32) {
    match direction {
        CategoryBarDirection::Vertical => (b.0, b.2),
        CategoryBarDirection::Horizontal => (b.1, b.3),
    }
}

/// Value `v` as an export-pixel coordinate along the value axis.
pub fn value_px(chart: &Chart, direction: CategoryBarDirection, v: f64, scale: f32) -> f32 {
    let config = chart.config();
    let da = config.data_area().expect("data area");
    match direction {
        CategoryBarDirection::Vertical => {
            let t = (v - config.left_y.min) / (config.left_y.max - config.left_y.min);
            ((da.y + da.height) as f32 - t as f32 * da.height as f32) * scale
        }
        CategoryBarDirection::Horizontal => {
            let t = (v - config.bottom_x.min) / (config.bottom_x.max - config.bottom_x.min);
            (da.x as f32 + t as f32 * da.width as f32) * scale
        }
    }
}

// ── Data to pixels ──────────────────────────────────────────────────────

/// Data (x, y) → export pixel at `scale`, through the chart's data area and
/// axis ranges.
pub fn data_to_px(chart: &Chart, x: f64, y: f64, scale: f64) -> (f64, f64) {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let tx = (x - cfg.bottom_x.min) / (cfg.bottom_x.max - cfg.bottom_x.min);
    let ty = (y - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min);
    (
        (f64::from(da.x) + tx * f64::from(da.width)) * scale,
        (f64::from(da.y + da.height) - ty * f64::from(da.height)) * scale,
    )
}

/// Data y → panel pixel y (screen y grows downward), linear or logarithmic.
pub fn data_y_to_px(chart: &Chart, value: f64) -> f32 {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let t = match cfg.left_y.scale {
        AxisScale::Linear => (value - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min),
        AxisScale::Logarithmic => {
            (value.log10() - cfg.left_y.min.log10())
                / (cfg.left_y.max.log10() - cfg.left_y.min.log10())
        }
        AxisScale::Probability(_) => unreachable!("these charts are linear or logarithmic"),
        _ => unreachable!("a variant this test does not cover (#551)"),
    };
    (da.y + da.height) as f32 - t as f32 * da.height as f32
}

// ── Polar geometry ──────────────────────────────────────────────────────

/// The ring's centre, radius and inner radius in export pixels.
pub fn geometry(chart: &Chart, scale: f32) -> ((f64, f64), f64, f64) {
    let g = chart
        .config()
        .scaled(scale)
        .polar_geometry()
        .expect("geometry");
    (
        (f64::from(g.center[0]), f64::from(g.center[1])),
        f64::from(g.radius),
        f64::from(g.inner_radius),
    )
}

/// The export pixel at screen angle `a` and radius `r` from the centre.
pub fn at(centre: (f64, f64), a: f64, r: f64) -> (f64, f64) {
    (centre.0 + a.cos() * r, centre.1 - a.sin() * r)
}

// ── Export and picks ────────────────────────────────────────────────────

pub fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        ::renderer::ExportSource::chart(chart, series),
        ::renderer::ExportOptions::panel(scale),
    )
    .block_on()
    .unwrap()
}

/// [`export`] at 1x.
pub fn export_1x(renderer: &mut Renderer, chart: &Chart, series: &[SeriesConfig]) -> RasterImage {
    export(renderer, chart, series, 1.0)
}

/// What a data pick at `at` (image pixels) answers, as `(series_id, point
/// index)`.
pub fn pick_at(
    r: &mut Renderer,
    config: &::renderer::Config,
    series: &[SeriesConfig],
    at: (f32, f32),
    scale: f32,
) -> Option<(String, usize)> {
    let panel = config.chart_area.0;
    let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
    let request = GpuPickRequest::new(
        [at.0, at.1],
        Rect {
            x: 0,
            y: 0,
            width: ((panel.x + panel.width) as f32 * scale) as u32,
            height: ((panel.y + panel.height) as f32 * scale) as u32,
        },
        scale,
        6.0 * scale,
    );
    // A pick hits the ink its on-screen prepare drew (#381).
    show_for_pick(r, id, &request);
    let hit = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    match hit {
        Some(PickedData::Point {
            series_id,
            point_index,
            ..
        }) => Some((series_id, point_index)),
        Some(other) => panic!("unexpected pick {other:?}"),
        None => None,
    }
}

/// The matrix cell a pick answered.
pub fn cell(picked: Option<PickedData>) -> Option<(usize, usize)> {
    match picked {
        Some(PickedData::MatrixCell {
            x_index, y_index, ..
        }) => Some((x_index, y_index)),
        None => None,
        other => panic!("picked {other:?}"),
    }
}

// ── Artifacts ───────────────────────────────────────────────────────────

/// Writes the image when `FIGGY_INTERACTION_ARTIFACTS` names a directory.
pub fn save(name: &str, image: &RasterImage) {
    if let Ok(path) = std::env::var("FIGGY_INTERACTION_ARTIFACTS") {
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(
            std::path::Path::new(&path).join(format!("{name}.png")),
            ::renderer::encode_png(image).unwrap(),
        )
        .unwrap();
    }
}

/// The other copy of [`save`], which joins the path with `format!`.
pub fn save_png(name: &str, image: &RasterImage) {
    if let Ok(path) = std::env::var("FIGGY_INTERACTION_ARTIFACTS") {
        std::fs::create_dir_all(&path).unwrap();
        let png = ::renderer::encode_png(image).unwrap();
        std::fs::write(format!("{path}/{name}.png"), png).unwrap();
    }
}

/// Where the saved images land: `$FIGGY_PROBE_DIR` when set (`ci/verify.py`
/// points it at the CI image directory), otherwise Cargo's per-target scratch
/// directory under `target/`, so a plain test run never writes into the
/// source tree.
pub fn probe_dir() -> String {
    let dir = std::env::var("FIGGY_PROBE_DIR")
        .unwrap_or_else(|_| env!("CARGO_TARGET_TMPDIR").to_string());
    std::fs::create_dir_all(&dir).expect("create probe directory");
    dir
}

pub fn output_dir() -> PathBuf {
    let package_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let configured = std::env::var_os("FIGGY_LAYOUT_PROBE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/arch-after"));
    if configured.is_absolute() {
        configured
    } else {
        package_root.join(configured)
    }
}

// ── Refusals ────────────────────────────────────────────────────────────

/// The rule a configuration refusal names, whether the chart or a series
/// broke it.
pub fn rule_of(error: &::renderer::FiggyError) -> Option<&::renderer::RuleKind> {
    match error {
        ::renderer::FiggyError::InvalidConfig { kind, .. }
        | ::renderer::FiggyError::InvalidSeriesConfig { kind, .. } => Some(kind),
        _ => None,
    }
}

// ── Linked selection (#651) ─────────────────────────────────────────────

/// Assert that `series_id` of `series` on `chart` draws the rows `rows`
/// highlighted (`SeriesConfig::highlight_rows`, through a row set named
/// `"linked-rows"`) exactly as it draws them picked, at 1x and 2x, and
/// that the picked rows change the image. `refs` says which refs pick
/// them. The chart's own selection look is kept.
/// The refs that pick a series' rows in
/// [`assert_highlight_draws_as_picked`].
#[derive(Clone, Copy)]
pub enum RowRefs {
    /// `Point`: points, atoms, residues, parallel rows.
    Points,
    /// `HistogramBin`: bins, bars, boxes, range bars and links.
    Bins,
    /// `MatrixCell`, row `y * x_cells + x`.
    Cells { x_cells: usize },
    /// `MeshTriangle`.
    Triangles,
}

impl RowRefs {
    fn pick(self, series_id: &str, row: usize) -> ::renderer::config::PickedDataRef {
        use ::renderer::config::PickedDataRef;
        let series_id = series_id.to_string();
        match self {
            Self::Points => PickedDataRef::Point {
                source_id: None,
                series_id,
                point_index: row,
            },
            Self::Bins => PickedDataRef::HistogramBin {
                source_id: None,
                series_id,
                bin_index: row,
                half: None,
            },
            Self::Cells { x_cells } => PickedDataRef::MatrixCell {
                source_id: None,
                series_id,
                x_index: row % x_cells,
                y_index: row / x_cells,
            },
            Self::Triangles => PickedDataRef::MeshTriangle {
                source_id: None,
                series_id,
                triangle_index: row,
            },
        }
    }
}

pub fn assert_highlight_draws_as_picked(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    series_id: &str,
    rows: &[u32],
    refs: RowRefs,
) {
    use ::renderer::config::DataSelectionsConfig;
    r.upsert_row_set(
        "linked-rows",
        &::renderer::RowSetSource {
            rows: &rows.to_vec(),
        },
    )
    .expect("row set");
    let look = chart
        .config()
        .picked_data
        .clone()
        .unwrap_or_else(DataSelectionsConfig::new)
        .with_refs(Vec::new());
    let mut picked = Chart::new(chart.config().clone());
    picked.config_mut().picked_data = Some(
        look.clone().with_refs(
            rows.iter()
                .map(|&row| refs.pick(series_id, row as usize))
                .collect(),
        ),
    );
    let mut plain = Chart::new(chart.config().clone());
    plain.config_mut().picked_data = Some(look);
    let linked = series
        .iter()
        .map(|s| {
            if s.series_id == series_id {
                s.clone().with_highlight_rows(Some("linked-rows".into()))
            } else {
                s.clone()
            }
        })
        .collect::<Vec<_>>();
    for scale in [1.0f32, 2.0] {
        let export = |r: &mut Renderer, chart: &Chart, series: &[SeriesConfig]| {
            r.export_rgba(
                ::renderer::ExportSource::chart(chart, series),
                ::renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .expect("export")
            .rgba
        };
        let want = export(r, &picked, series);
        assert!(
            want != export(r, &plain, series),
            "{series_id} {scale}x: the picked rows draw"
        );
        let got = export(r, &plain, &linked);
        if want != got {
            let differ = want
                .chunks(4)
                .zip(got.chunks(4))
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .take(8)
                .map(|(i, (a, b))| format!("#{i}: {a:?} vs {b:?}"))
                .collect::<Vec<_>>();
            let count = want
                .chunks(4)
                .zip(got.chunks(4))
                .filter(|(a, b)| a != b)
                .count();
            panic!(
                "{series_id} {scale}x: the highlighted rows draw as picked rows; \
                 {count} pixels differ, first {differ:?}"
            );
        }
    }
    r.remove_row_set("linked-rows").expect("remove row set");
}

/// A dimmed series redraws its highlighted rows as its body draws them
/// (#1040): at opacity 0 its faded body writes nothing, so highlighting
/// every row of `all` draws the same bytes as the chart without a
/// selection, at 1x and 2x; highlighting `subset`, a strict part of them,
/// draws less, and at opacity 0.4 the rest shows faded.
pub fn assert_dim_redraws_rows(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    series_id: &str,
    all: &[u32],
    subset: &[u32],
) {
    use ::renderer::config::{DataSelectionsConfig, RowsLook};
    let mut plain = Chart::new(chart.config().clone());
    plain.config_mut().picked_data = None;
    let dimmed = |opacity: f32| {
        let mut dimmed = Chart::new(chart.config().clone());
        dimmed.config_mut().picked_data =
            Some(DataSelectionsConfig::new().with_rows_look(RowsLook::Dim { opacity }));
        dimmed
    };
    let linked = series
        .iter()
        .map(|s| {
            if s.series_id == series_id {
                s.clone().with_highlight_rows(Some("dim-rows".into()))
            } else {
                s.clone()
            }
        })
        .collect::<Vec<_>>();
    for scale in [1.0f32, 2.0] {
        let export = |r: &mut Renderer, chart: &Chart, series: &[SeriesConfig]| {
            r.export_rgba(
                ::renderer::ExportSource::chart(chart, series),
                ::renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .expect("export")
            .rgba
        };
        let want = export(r, &plain, series);
        r.upsert_row_set(
            "dim-rows",
            &::renderer::RowSetSource {
                rows: &all.to_vec(),
            },
        )
        .expect("row set");
        let got = export(r, &dimmed(0.0), &linked);
        let count = want
            .chunks(4)
            .zip(got.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            count == 0,
            "{series_id} {scale}x: every row highlighted over a body at opacity 0 \
             draws as the plain chart; {count} pixels differ"
        );
        r.upsert_row_set(
            "dim-rows",
            &::renderer::RowSetSource {
                rows: &subset.to_vec(),
            },
        )
        .expect("row set");
        let part = export(r, &dimmed(0.0), &linked);
        assert!(
            part != want,
            "{series_id} {scale}x: a part of the rows draws less"
        );
        let faded = export(r, &dimmed(0.4), &linked);
        assert!(
            faded != part && faded != want,
            "{series_id} {scale}x: the rest shows faded"
        );
        let size = r
            .export_rgba(
                ::renderer::ExportSource::chart(&dimmed(0.4), &linked),
                ::renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .expect("export");
        save(&format!("dim_{series_id}_{scale}x"), &size);
    }
    r.remove_row_set("dim-rows").expect("remove row set");
}

/// The ink a highlight adds: `on`'s largest channel difference from `off`
/// summed over the pixels, in whole pixels (255 per pixel). Coverage, not
/// a count of touched pixels, so an anti-aliased edge counts by how much it
/// covers and the sum scales with the area at every size.
pub fn changed_ink(on: &RasterImage, off: &RasterImage) -> f64 {
    assert_eq!((on.width, on.height), (off.width, off.height));
    on.rgba
        .chunks_exact(4)
        .zip(off.rgba.chunks_exact(4))
        .map(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap_or(0) as f64
                / 255.0
        })
        .sum()
}

/// A highlight's outline is as wide in logical pixels at every export
/// scale: at 2x it is twice as long and twice as wide, so it adds about
/// four times the ink ([`changed_ink`]) it adds at 1x. A width scaled
/// twice adds about eight times as much, a width not scaled about twice.
/// The anti-aliased feather is a fixed device pixel on each side, which
/// brings a thin ring (a marker's, 2 px) down to about three times.
pub fn assert_highlight_scales(name: &str, one: f64, two: f64) {
    assert!(one > 0.0, "{name}: no highlight ink at 1x");
    let ratio = two / one;
    assert!(
        (2.8..=5.2).contains(&ratio),
        "{name}: the highlight adds {one:.0} px of ink at 1x and {two:.0} at 2x ({ratio:.2}x, want about 4x)"
    );
}

/// Rule 6 for export scales: a series' picked highlight (`picked`) and its
/// row set highlight (rows `rows`), with and without a chart look, are as
/// wide in logical pixels at 2x as at 1x ([`assert_highlight_scales`]);
/// `rows: None` for a series that highlights no row set.
/// `picked_data` widths are scaled with the config; the default look is
/// scaled by the export. `others` are drawn after the series, unchanged
/// (an edge series' nodes).
pub fn check_highlight_scales(
    name: &str,
    r: &mut Renderer,
    config: &::renderer::Config,
    series: &SeriesConfig,
    others: &[SeriesConfig],
    picked: ::renderer::config::PickedDataRef,
    rows: Option<&[u32]>,
) {
    use ::renderer::config::DataSelectionsConfig;
    if let Some(rows) = rows {
        r.upsert_row_set(
            "highlight_scale_rows",
            &::renderer::RowSetSource { rows: &rows },
        )
        .expect("row set");
    }
    let linked = series
        .clone()
        .with_highlight_rows(Some("highlight_scale_rows".into()));
    let mut picked_cfg = config.clone();
    // A wide outline: the anti-aliased feather, a fixed device pixel on
    // each side, then adds little to the ratio.
    let look = DataSelectionsConfig::new().with_outline_width_px(6.0);
    picked_cfg.picked_data = Some(look.clone().with_refs(vec![picked]));
    let mut look_cfg = config.clone();
    look_cfg.picked_data = Some(look);
    let mut export = |cfg: &::renderer::Config, s: &SeriesConfig, scale: f32| {
        let all: Vec<SeriesConfig> = std::iter::once(s.clone())
            .chain(others.iter().cloned())
            .collect();
        r.export_rgba(
            ::renderer::ExportSource::chart(&::renderer::Chart::new(cfg.clone()), &all),
            ::renderer::ExportOptions::document(scale),
        )
        .block_on()
        .expect("export")
    };
    let cases = [
        ("picked", &picked_cfg, series),
        ("row set", config, &linked),
        ("row set with a look", &look_cfg, &linked),
    ];
    let mut wrong = Vec::new();
    for (case, cfg, s) in cases.into_iter().take(if rows.is_some() { 3 } else { 1 }) {
        let ink =
            |export: &mut dyn FnMut(&::renderer::Config, &SeriesConfig, f32) -> RasterImage,
             scale: f32| {
                let (on, off) = (export(cfg, s, scale), export(config, series, scale));
                changed_ink(&on, &off)
            };
        let (one, two) = (ink(&mut export, 1.0), ink(&mut export, 2.0));
        let outcome = std::panic::catch_unwind(|| {
            assert_highlight_scales(&format!("{name} {case}"), one, two)
        });
        if let Err(e) = outcome {
            wrong.push(
                e.downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| format!("{name} {case}")),
            );
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The document `chart` and `series` draw with each `(series, rows)` of
/// `sets` highlighted through a row set (#651) instead of picked: the
/// chart keeps its selection's look without refs, and the series named
/// highlight their rows (row set `linked-<series>`). With `chart`'s refs
/// the same rows in the same order, both documents draw alike.
pub fn linked_rows(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    sets: &[(&str, &[u32])],
) -> (Chart, Vec<SeriesConfig>) {
    use ::renderer::config::DataSelectionsConfig;
    for (id, rows) in sets {
        r.upsert_row_set(
            &format!("linked-{id}"),
            &::renderer::RowSetSource {
                rows: &rows.to_vec(),
            },
        )
        .expect("row set");
    }
    let mut linked = Chart::new(chart.config().clone());
    linked.config_mut().picked_data = Some(
        chart
            .config()
            .picked_data
            .clone()
            .unwrap_or_else(DataSelectionsConfig::new)
            .with_refs(Vec::new()),
    );
    let series = series
        .iter()
        .map(|s| {
            if sets.iter().any(|(id, _)| s.series_id == *id) {
                s.clone()
                    .with_highlight_rows(Some(format!("linked-{}", s.series_id).into()))
            } else {
                s.clone()
            }
        })
        .collect();
    (linked, series)
}
