# figgy-geo

Imports standard geo files into figgy map tiles
([#699](https://github.com/shim9610/figgy/issues/699)).

It reads GeoJSON, Shapefile, FlatGeobuf, Mapbox Vector Tiles (alone or as
a PMTiles archive of them) and GeoParquet (feature `geoparquet`, off by
default), projects them to Web Mercator and cuts them into
a tile pyramid. Each tile is an FGM payload: GPU-ready sections of tile-local
`u16` vertices, pre-tessellated triangles, polyline runs and points, which
the figgy renderer copies to the GPU unchanged. The archive is a standard
PMTiles v3 file whose metadata carries the layer table and each feature's
attributes. The format is specified in
[MAP.md](https://github.com/shim9610/figgy/blob/master/crates/model/MAP.md).

```rust,no_run
# fn main() -> Result<(), figgy_geo::GeoError> {
use figgy_geo::{ImportOptions, Importer};

let mut importer = Importer::new(ImportOptions::default());
importer.add_geojson("countries", std::fs::File::open("countries.geojson")?)?;
importer.add_shapefile("roads", std::path::Path::new("roads.shp"))?;
let stats = importer.write_pmtiles(std::fs::File::create("world.pmtiles")?)?;
println!("{} tiles, levels {}..={}", stats.tiles, stats.min_zoom, stats.max_zoom);
# Ok(())
# }
```

From the command line:

```sh
cargo run --release -p figgy-geo --example import -- -o world.pmtiles \
    countries=countries.geojson roads=roads.shp
```

All geometry work happens here, once: projection, simplification per level,
thinning, clipping, triangulation and quantization. The deepest level keeps
every vertex up to the quantization grid (3.7 cm at level 14).

## Benchmarks

Against MapLibre on Natural Earth and an OSM city extract: [BENCHMARKS.md](https://github.com/shim9610/figgy/blob/master/crates/geo/BENCHMARKS.md).

## Features

Each reader is a Cargo feature: `geojson`, `shapefile`, `flatgeobuf` and
`mvt` are on by default; `geoparquet` is off, since it brings the Arrow and
Parquet crates (Zstandard pages decode on native targets only). Inputs must be in WGS 84 longitude and latitude or in
Web Mercator; other coordinate systems are refused by name.

## License

MIT or Apache-2.0, at your option.
