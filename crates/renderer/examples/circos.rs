//! A Circos plot (#666): the human genome wound round a circle, with
//! concentric data rings and links between chromosomes in the middle.
//!
//! - `gallery-circos.png`, from the outside in: the chromosome ideogram
//!   (cytobands as polar range bars), a copy-number ring (log2 ratio per
//!   1 Mb bin as points coloured by value), a heatmap ring (a class per
//!   5 Mb bin), a coverage ring (a filled line) and structural-variant links
//!   (ribbons between the two breakpoints' intervals; translocations red,
//!   others grey).
//!
//! The ideogram is the parent; every other ring is a polar subplot docked
//! inside it (`DockSide::Inner`), sharing the genome axis through `link_x`.
//! The document is `support/circos.rs`, shared with
//! `tests/circos_render.rs`. The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example circos -- [out-dir]
#[path = "support/circos.rs"]
mod circos;

use renderer::{Color, ExportOptions, ExportSource, Renderer};
use std::path::PathBuf;

fn main() -> circos::Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    circos::register(&mut r)?;
    let (chart, series) = circos::document();
    let path = out.join("gallery-circos.png");
    r.save_blocking(
        ExportSource::chart(&chart, &series),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}
