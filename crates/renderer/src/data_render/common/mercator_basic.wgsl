// The basic twin of `mercator.wgsl` (#299, #699): the signatures its
// callers use with no Mercator arithmetic, spliced by the basic and the
// full set (`shader_assembly::AssemblySet`). The placement is inlined at
// every call site of an axis position, so a set that holds it pays for it
// in every pipeline; a chart with a Web Mercator axis is never drawn or
// picked through this fragment, and every call below sits behind a test of
// the axis' scale code, which is never 4 on the charts drawn here.

// Unreached without code 4 (a Web Mercator axis needs the Mercator set).
fn merc_data_t(v: vec2<f32>, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32) -> f32 {
    return 0.0;
}

// Unreached without code 4.
fn merc_inverse(t: f32, min_hi: f32, max_hi: f32, min_lo: f32, max_lo: f32) -> vec2<f32> {
    return vec2<f32>(min_hi, min_lo);
}
