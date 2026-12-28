//! The chart #793's text tests export: a Hangul title in a registered
//! TrueType face and an x axis title in a CFF face. Every character is in
//! a registered or bundled face, so no system font draws any of them.
#![allow(dead_code)]

use test_gpu::BlockOn as _;

use super::test_gpu;
use renderer::config::ChartTitleOptions;
use renderer::text::RichText;
use renderer::{Chart, Color, Config, ExportOptions, ExportSource, Renderer, VectorText};

const POOL_BYTES: u64 = 16 * 1024 * 1024;

pub fn renderer(gpu: &renderer::RendererDevice) -> Renderer {
    Renderer::try_new(gpu.clone(), wgpu::TextureFormat::Rgba8Unorm, POOL_BYTES).expect("renderer")
}

/// Hangul the registered subset draws (한, 국); `é` and `Ω` come from the
/// registered CFF face, the first registered face that has them.
pub const TITLE: &str = "Résumé 한국 Ω";
pub const X_TITLE: &str = "Time (s)";

/// A chart whose title is drawn with a TrueType face that has Hangul and
/// whose x axis title with a CFF face.
pub fn chart(title_font: &str) -> Chart {
    titled(title_font, TITLE)
}

/// [`chart`] with the title `title`.
pub fn titled(title_font: &str, title_text: &str) -> Chart {
    let korean =
        renderer::register_font_bytes(include_bytes!("../fonts/NotoSansKR-Subset.ttf").to_vec())
            .unwrap();
    let pen = renderer::register_font_bytes(
        include_bytes!("../../fonts/DewdropPen-Regular.otf").to_vec(),
    )
    .unwrap();
    let mut config = Config::default();
    let family = if title_font.is_empty() {
        korean[0].as_str()
    } else {
        title_font
    };
    let mut title = ChartTitleOptions::new();
    title.text = RichText::plain(title_text, Color::BLACK, 20.0, family);
    title.visible = true;
    config.chart_title = title;
    config.bottom_x.title_option.text =
        RichText::plain(X_TITLE, Color::BLACK, 14.0, pen[0].as_str());
    config.bottom_x.title_option.visible = true;
    Chart::new(config)
}

pub fn pdf(r: &mut Renderer, chart: &Chart, options: ExportOptions) -> renderer::Result<Vec<u8>> {
    r.export_pdf(ExportSource::chart(chart, &[]), options)
        .block_on()
}

pub fn text(scale: f32) -> ExportOptions {
    ExportOptions::document(scale).with_text(VectorText::Text { embed_fonts: true })
}
