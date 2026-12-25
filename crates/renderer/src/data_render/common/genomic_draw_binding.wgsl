// The start table of a genomic draw pipeline (#645, SHADER_COMMON.md
// §5.31): beside the transform at group 0 binding 1, in the genomic
// pipelines' group 0 layout only (`data_render::genomic`). The table's
// layout and readers are in `genomic.wgsl`.

@group(0) @binding(1) var<storage, read> genomic_starts: array<vec2<f32>>;
