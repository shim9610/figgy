// ── Depth cue (#564) ────────────────────────────────────────────────────────
//
// A 3D panel's far fragments fade towards a colour: `View3d::depth_cue`,
// packed into the camera (`project_3d.wgsl`, `cue` and `cue_color`). The
// near and far ends are the box's own corners through the camera, so the
// fade follows the box, never the data. Appearance only: the colour the
// host or the colour map gives is mixed after it is lit, and nothing it
// draws moves. Spliced after `project_3d.wgsl` and `view_depth.wgsl` in
// every module that draws a 3D series into the panel composite; the
// picked highlight's entries do not call it, so a highlight keeps its
// full contrast. Off (strength 0) costs one uniform branch.

/// `color` (premultiplied) at window depth `z` (`@builtin(position).z`),
/// faded towards the cue colour by its depth in the box.
fn depth_cue(color: vec4<f32>, z: f32) -> vec4<f32> {
    let cue = view3d.cue;
    if (cue.w <= 0.0) {
        return color;
    }
    let d = view_depth(z, view3d.cue_color.w);
    let t = clamp((d - cue.x) / max(cue.y - cue.x, 1e-6), 0.0, 1.0);
    let f = cue.w * smoothstep(cue.z, 1.0, t);
    return vec4<f32>(mix(color.rgb, view3d.cue_color.rgb * color.a, f), color.a);
}
