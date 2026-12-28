// What the molecule (#560) and cartoon (#562) modules share: the colour
// of an integer id, the outline of a highlight, the clip position of a box
// point on the composite or the live target, and a culled vertex. Spliced
// before each module's input fragment.

/// A colour per integer id, spread around the hue circle by the golden
/// angle so neighbouring ids differ.
fn molecule_id_color(v: vec2<f32>) -> vec3<f32> {
    if !(sample_finite(v.x) & sample_finite(v.y) & sample_finite(v.x + v.y)) {
        return vec3<f32>(0.6);
    }
    let h = fract(round(v.x + v.y) * 0.6180339887 + 0.07);
    let k = clamp(abs(fract(vec3<f32>(h) + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
    return 0.9 * mix(vec3<f32>(1.0), k, 0.6);
}

/// Clip position of box point `p` on the composite (`live` false) or the
/// live highlight target.
fn molecule_clip(p: vec3<f32>, live: bool) -> vec4<f32> {
    let t = p / (2.0 * view3d.half_extents.xyz) + vec3<f32>(0.5);
    if live {
        return project_box_live(t);
    }
    return project_box(t);
}

/// The outline colour of a highlight over a colour: dark over a light
/// one, light over a dark one.
fn molecule_outline(c: vec3<f32>) -> vec3<f32> {
    let luminance = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return select(vec3<f32>(1.0), vec3<f32>(0.0), luminance > 0.5);
}

/// A vertex that draws nothing: outside every clip volume.
fn molecule_culled() -> vec4<f32> {
    return vec4<f32>(0.0, 0.0, 2.0, 1.0);
}
