// ───── Fill patterns (#790, SHADER_COMMON.md §5.37) ─────
//
// A `FillPattern` over a shaded fill: lines or dots at a spacing and width
// in logical pixels, drawn with an analytic one-pixel coverage ramp, so
// the pattern is antialiased without a texture and looks the same at every
// export scale. Appearance only: no coverage, extent or pick changes.
//
// `pattern`: x = kind (0 none, then `FillPatternKind` order from 1),
// y = spacing and z = line width in logical pixels, w = 1 when
// `pattern_color` holds a colour (premultiplied), 0 for the automatic
// contrast (darken the fill, or lighten one darker than luminance 0.2).

const FILL_PATTERN_DIAGONAL: u32 = 1u;
const FILL_PATTERN_ANTI_DIAGONAL: u32 = 2u;
const FILL_PATTERN_HORIZONTAL: u32 = 3u;
const FILL_PATTERN_VERTICAL: u32 = 4u;
const FILL_PATTERN_CROSS: u32 = 5u;
const FILL_PATTERN_DIAGONAL_CROSS: u32 = 6u;
const FILL_PATTERN_DOTS: u32 = 7u;
// The automatic colour's strength and its dark-fill threshold, as
// `Material::Hatch`'s (`MATERIAL_HATCH_DARK`).
const FILL_PATTERN_AUTO_AMOUNT: f32 = 0.45;
const FILL_PATTERN_DARK: f32 = 0.2;

/// Coverage of lines across `t` (pixels along the lines' normal), one line
/// every `spacing` pixels, `width` pixels wide.
fn fill_pattern_lines(t: f32, spacing: f32, width: f32) -> f32 {
    let d = abs(fract(t / spacing + 0.5) - 0.5) * spacing;
    return clamp(width * 0.5 - d + 0.5, 0.0, 1.0);
}

/// The pattern's coverage at `p`, in render pixels; `spacing` and `width`
/// already in render pixels. Every kind is at most two line families or
/// the dots, chosen by selects rather than a switch, so a fill without a
/// pattern (or a software rasterizer running every case under a mask)
/// evaluates two line families and the dots once.
fn fill_pattern_coverage(p: vec2<f32>, kind: u32, spacing: f32, width: f32) -> f32 {
    let s = max(spacing, 1.0);
    let h = 0.70710678;
    // The first family's normal: `Diagonal` along x - y, `AntiDiagonal`
    // and `DiagonalCross`'s first along x + y, `Horizontal` along y, then
    // `Vertical` and `Cross`'s first along x.
    var n1 = vec2<f32>(1.0, 0.0);
    n1 = select(n1, vec2<f32>(h, -h), kind == FILL_PATTERN_DIAGONAL);
    n1 = select(n1, vec2<f32>(h, h), kind == FILL_PATTERN_ANTI_DIAGONAL || kind == FILL_PATTERN_DIAGONAL_CROSS);
    n1 = select(n1, vec2<f32>(0.0, 1.0), kind == FILL_PATTERN_HORIZONTAL);
    // The second family of the crosses.
    let n2 = select(vec2<f32>(0.0, 1.0), vec2<f32>(h, -h), kind == FILL_PATTERN_DIAGONAL_CROSS);
    let two = kind == FILL_PATTERN_CROSS || kind == FILL_PATTERN_DIAGONAL_CROSS;
    let a = fill_pattern_lines(dot(p, n1), s, width);
    let b = select(0.0, fill_pattern_lines(dot(p, n2), s, width), two);
    let q = (fract(p / s + 0.5) - 0.5) * s;
    let dots = clamp(width * 0.5 - length(q) + 0.5, 0.0, 1.0);
    let lines = select(0.0, max(a, b), kind >= FILL_PATTERN_DIAGONAL && kind <= FILL_PATTERN_DIAGONAL_CROSS);
    return select(lines, dots, kind == FILL_PATTERN_DOTS);
}

/// `base` (straight colour, opaque) with the pattern mixed into it at `p`
/// (render pixels), `scale` render pixels per logical pixel: the opaque
/// path, kept exactly as before #936 so an opaque fill (and every radial
/// slice) draws the same pixels on every backend.
fn fill_pattern_mix(base: vec3<f32>, p: vec2<f32>, scale: f32, pattern: vec4<f32>, color: vec4<f32>) -> vec3<f32> {
    let kind = u32(pattern.x + 0.5);
    if (kind == 0u) {
        return base;
    }
    let k = max(scale, 0.0001);
    let cover = fill_pattern_coverage(p, kind, pattern.y * k, pattern.z * k);
    if (pattern.w > 0.5) {
        let a = color.a;
        let straight = color.rgb / max(a, 1e-6);
        return mix(base, straight, cover * a);
    }
    let amount = cover * FILL_PATTERN_AUTO_AMOUNT;
    let dark = dot(base, vec3(0.2126, 0.7152, 0.0722)) < FILL_PATTERN_DARK;
    return select(base * (1.0 - amount), base + (vec3(1.0) - base) * amount, dark);
}

/// A fill of `base` (straight colour) at `alpha` with the pattern drawn
/// over it at `p` (render pixels), `scale` render pixels per logical
/// pixel: straight colour and alpha. The ink takes the fill's alpha and
/// lies over the fill (#936), as the SVG and PDF tiles lay it, so a
/// translucent fill shows its pattern alike in every output. An opaque
/// fill, or one without a pattern, takes `fill_pattern_mix` unchanged.
fn fill_pattern_apply(base: vec3<f32>, alpha: f32, p: vec2<f32>, scale: f32, pattern: vec4<f32>, color: vec4<f32>) -> vec4<f32> {
    let kind = u32(pattern.x + 0.5);
    if (kind == 0u || alpha >= 1.0) {
        return vec4<f32>(fill_pattern_mix(base, p, scale, pattern, color), alpha);
    }
    let k = max(scale, 0.0001);
    let cover = fill_pattern_coverage(p, kind, pattern.y * k, pattern.z * k);
    // The ink and its own alpha: the pattern's colour, or the automatic
    // contrast of the fill at full strength.
    let dark = dot(base, vec3(0.2126, 0.7152, 0.0722)) < FILL_PATTERN_DARK;
    let contrast = select(
        base * (1.0 - FILL_PATTERN_AUTO_AMOUNT),
        base + (vec3(1.0) - base) * FILL_PATTERN_AUTO_AMOUNT,
        dark,
    );
    let coloured = pattern.w > 0.5;
    let ink = select(contrast, color.rgb / max(color.a, 1e-6), coloured);
    let e = cover * select(1.0, color.a, coloured) * alpha;
    let a = e + alpha * (1.0 - e);
    return vec4<f32>((ink * e + base * (alpha * (1.0 - e))) / max(a, 1e-6), a);
}
