// ── Linear view depth (#564) ────────────────────────────────────────────────
//
// A 3D panel's depth buffer holds `Config::view_matrix`'s depth: linear in
// the view for an orthographic camera, `k·(1 − near / w)` for a perspective
// one. `view_depth` turns it back into a value linear in the view, so a
// fade or a depth step reads the same at every distance. `inv_k` is
// `1 / k` (`surface_mesh.rs::depth_linearization`), 0 for an orthographic
// camera. Shared by the depth cue (`depth_cue.wgsl`) and the lighting post
// pass (`lighting/lighting_post.wgsl`).
fn view_depth(z: f32, inv_k: f32) -> f32 {
    if (inv_k == 0.0) {
        return z;
    }
    return 1.0 / max(1.0 - z * inv_k, 1e-6);
}
