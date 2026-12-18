//! Imports geo files into a PMTiles archive of FGM tiles.
//!
//! ```text
//! cargo run --release -p figgy-geo --example import -- \
//!     [--max-zoom N] [--min-zoom N] -o out.pmtiles layer=file.geojson [layer=file.shp ...]
//! ```
//!
//! The reader is chosen by extension: `.geojson`/`.json`, `.shp`, `.fgb`,
//! `.pmtiles` (of Mapbox Vector Tiles; its MVT layer names are kept).

use std::path::Path;
use std::time::Instant;

use figgy_geo::{ImportOptions, Importer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut opts = ImportOptions::default();
    let mut out = None;
    let mut inputs = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--max-zoom" => opts.max_zoom = Some(args.next().ok_or("--max-zoom N")?.parse()?),
            "--min-zoom" => opts.min_zoom = args.next().ok_or("--min-zoom N")?.parse()?,
            "-o" => out = Some(args.next().ok_or("-o FILE")?),
            _ => inputs.push(a),
        }
    }
    let out = out.ok_or("missing -o FILE")?;
    let start = Instant::now();
    let mut importer = Importer::new(opts);
    for input in &inputs {
        let (layer, file) = input.split_once('=').ok_or("inputs are layer=file")?;
        let path = Path::new(file);
        match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
            "geojson" | "json" => {
                importer.add_geojson(layer, std::io::BufReader::new(std::fs::File::open(path)?))?
            }
            "shp" => importer.add_shapefile(layer, path)?,
            "fgb" => importer
                .add_flatgeobuf(layer, std::io::BufReader::new(std::fs::File::open(path)?))?,
            "pmtiles" => importer.add_mvt_pmtiles(path)?,
            other => return Err(format!("unknown input type .{other}").into()),
        }
    }
    let read = start.elapsed();
    let stats = importer.write_pmtiles(std::io::BufWriter::new(std::fs::File::create(&out)?))?;
    let size = std::fs::metadata(&out)?.len();
    println!(
        "read {:.2?}, tiled and wrote {:.2?}; levels {}..={}, {} tiles, {} vertices, {} triangles, payloads {} B, archive {} B",
        read,
        start.elapsed() - read,
        stats.min_zoom,
        stats.max_zoom,
        stats.tiles,
        stats.vertices,
        stats.triangles,
        stats.bytes,
        size
    );
    Ok(())
}
