//! Pixel-centre shading for a panel drawn in four 1-sample passes (#978).
//!
//! On an Apple GPU a flat panel's composite is drawn as four 1-sample
//! passes, each with its viewport moved by minus one of the standard 4x
//! sample offsets, and averaged: each pass holds what one sample of a 4x
//! MSAA target holds, without the 4x blending cost of the tile memory.
//! MSAA shades a fragment once, at the pixel centre; a moved pass would
//! read its varyings at the sample instead. So every fragment entry of a
//! module compiled for such a device is wrapped: the wrapper takes the move
//! back out of each interpolated varying, `v - dpdx(v) * o.x - dpdy(v) *
//! o.y`, exact for the varyings of a flat chart, which are affine in screen
//! space, and calls the original entry with the corrected inputs. The
//! fragment position is the pixel centre in every pass, where MSAA shades
//! too; only its whole-pixel margin is taken out (below). Flat and centroid
//! varyings are left as they are.
//!
//! A pass cannot move its viewport left of or above its target, nor past
//! its right or bottom edge: Safari rejects such a viewport and drops the
//! pass (WebGPU's validation allows it, wgpu too). So each pass draws into
//! a texture `PASS_MARGIN` (2) pixels larger on every side, with its viewport
//! at `PASS_MARGIN - offset`, inside the texture; the scissors move by the
//! margin, the average reads past it, and the wrapper subtracts it from
//! the fragment position, so a shader that reads its pixel sees the
//! panel's pixel, as in the 4x pass. The margin is even, so the 2x2
//! derivative quads fall on the same panel pixels as in the 4x pass.
//!
//! The pass is read from the fragment depth: a moved pass sets its
//! viewport's depth range to one value, `PASS_DEPTH[k]`, so every fragment
//! of the pass has that depth and none of its neighbours differ. Any other
//! draw (the 4x path, a 3D panel, the host's pass) sees no exact match with
//! a constant depth, and its varyings pass through unchanged (a `select`,
//! so not even an infinite derivative reaches them).
//!
//! Only modules made for a device that draws this way are wrapped
//! (`gpu_compile::shader_module`, and the browser prewarm's twin); every
//! other device compiles every module exactly as before.

/// The standard 4x sample positions as offsets from the pixel centre, in
/// pixels (the same on Metal, Vulkan and D3D).
pub(crate) const SAMPLE_OFFSETS: [[f32; 2]; 4] = [
    [-0.125, -0.375],
    [0.375, -0.125],
    [-0.375, 0.125],
    [0.125, 0.375],
];

/// The viewport depth (minimum and maximum) of pass `k`, which the
/// wrapper reads back as the pass. Exact in f32, and none of the depths a
/// flat draw writes (0, 0.5 or 1), so no other draw is mistaken for a pass.
pub(crate) const PASS_DEPTH: [f32; 4] = [0.3125, 0.4375, 0.5625, 0.6875];

/// The whole pixels a pass's texture extends past its panel on each side,
/// so the moved viewport stays inside it (module doc). Even, so the 2x2
/// quads the derivatives are taken over cover the same panel pixels as in
/// the 4x pass: with an odd margin a dash's varying, which wraps at each
/// dash period, was differenced across the wrap in other quads, and dash
/// ends moved by up to 19 levels. The WGSL helper `figgy_centre_position`
/// and `four_pass.wgsl` subtract the same 2.
pub(crate) const PASS_MARGIN: u32 = 2;

/// The helpers every wrapped module gets once.
const HELPERS: &str = r"
// Pixel-centre shading of a moved 1-sample pass (#978, data_render/centre.rs).
fn figgy_centre_offset(pos: vec4<f32>) -> vec2<f32> {
    // Both derivatives first: `&&` short-circuits, and a derivative in the
    // branch it opens is not in uniform control flow (Tint and WebKit
    // refuse the module; naga accepts it).
    let dzx = dpdxFine(pos.z);
    let dzy = dpdyFine(pos.z);
    let flat_depth = dzx == 0.0 && dzy == 0.0;
    var o = vec2<f32>(0.0, 0.0);
    if (flat_depth && pos.z == 0.3125) {
        o = vec2<f32>(-0.125, -0.375);
    } else if (flat_depth && pos.z == 0.4375) {
        o = vec2<f32>(0.375, -0.125);
    } else if (flat_depth && pos.z == 0.5625) {
        o = vec2<f32>(-0.375, 0.125);
    } else if (flat_depth && pos.z == 0.6875) {
        o = vec2<f32>(0.125, 0.375);
    }
    return o;
}
fn figgy_centre_position(p: vec4<f32>, o: vec2<f32>) -> vec4<f32> {
    return select(p - vec4<f32>(2.0, 2.0, 0.0, 0.0), p, o.x == 0.0 && o.y == 0.0);
}
fn figgy_centre_f32(v: f32, o: vec2<f32>) -> f32 {
    let c = v - dpdxFine(v) * o.x - dpdyFine(v) * o.y;
    return select(c, v, o.x == 0.0 && o.y == 0.0);
}
fn figgy_centre_vec2(v: vec2<f32>, o: vec2<f32>) -> vec2<f32> {
    let c = v - dpdxFine(v) * o.x - dpdyFine(v) * o.y;
    return select(c, v, o.x == 0.0 && o.y == 0.0);
}
fn figgy_centre_vec3(v: vec3<f32>, o: vec2<f32>) -> vec3<f32> {
    let c = v - dpdxFine(v) * o.x - dpdyFine(v) * o.y;
    return select(c, v, o.x == 0.0 && o.y == 0.0);
}
fn figgy_centre_vec4(v: vec4<f32>, o: vec2<f32>) -> vec4<f32> {
    let c = v - dpdxFine(v) * o.x - dpdyFine(v) * o.y;
    return select(c, v, o.x == 0.0 && o.y == 0.0);
}
";

/// One member of a fragment input struct.
struct Member<'s> {
    name: &'s str,
    /// The `figgy_centre_*` helper that corrects it, `None` when it is not
    /// an interpolated float varying.
    helper: Option<&'static str>,
    position: bool,
}

/// `source` with every `//` comment blanked byte for byte, so offsets in
/// it are offsets in `source` (it is only parsed, never compiled).
fn uncommented(source: &str) -> String {
    let mut bytes = source.as_bytes().to_vec();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                bytes[i] = b' ';
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    // Only ASCII bytes were written, over whole comments, so the text is
    // still UTF-8.
    String::from_utf8(bytes).unwrap_or_default()
}

fn helper_for(ty: &str) -> Option<&'static str> {
    match ty.replace(' ', "").as_str() {
        "f32" => Some("figgy_centre_f32"),
        "vec2<f32>" | "vec2f" => Some("figgy_centre_vec2"),
        "vec3<f32>" | "vec3f" => Some("figgy_centre_vec3"),
        "vec4<f32>" | "vec4f" => Some("figgy_centre_vec4"),
        _ => None,
    }
}

/// The members of `struct name { ... }` in `text`, `None` when the module
/// declares no such struct.
fn struct_members<'s>(text: &'s str, name: &str) -> Option<Vec<Member<'s>>> {
    let mut search = 0;
    let body = loop {
        let at = search + text[search..].find("struct ")?;
        let rest = &text[at + 7..];
        let ident_end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
        let before_ok = at == 0
            || !text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if before_ok && &rest[..ident_end] == name {
            let open = rest.find('{')?;
            let close = rest[open..].find('}')?;
            break &rest[open + 1..open + close];
        }
        search = at + 7;
    };
    let mut members = Vec::new();
    // Split at the commas between members, not those inside an attribute
    // (`@interpolate(perspective, centroid)`) or a type (`array<f32, 4>`).
    let mut depth = 0i32;
    let pieces = body.split(|c: char| {
        match c {
            '(' | '<' => depth += 1,
            ')' | '>' => depth -= 1,
            _ => {}
        }
        c == ',' && depth == 0
    });
    for raw in pieces {
        let member = raw.trim();
        if member.is_empty() {
            continue;
        }
        let colon = member.rfind(':')?;
        let ty = member[colon + 1..].trim();
        let head = member[..colon].trim();
        let name = head.rsplit(char::is_whitespace).next()?;
        let attributes = &head[..head.len() - name.len()];
        let position = attributes.contains("@builtin(position)");
        let location = attributes.contains("@location");
        let fixed = attributes.contains("flat")
            || attributes.contains("centroid")
            || attributes.contains("sample");
        members.push(Member {
            name,
            helper: if location && !fixed {
                helper_for(ty)
            } else {
                None
            },
            position,
        });
    }
    Some(members)
}

/// `source` with every fragment entry whose input is one struct wrapped
/// as the module doc says, or `source` unchanged when no entry is.
pub(crate) fn centred(source: &str) -> String {
    let text = uncommented(source);
    // Each wrapped entry: its name, return type, input type, the members
    // to correct and the position member if any.
    let mut out = String::with_capacity(source.len() + 4096);
    let mut wrappers = String::new();
    let mut copied = 0;
    let mut search = 0;
    while let Some(found) = text[search..].find("@fragment") {
        let at = search + found;
        search = at + "@fragment".len();
        let rest = &text[search..];
        let Some(fn_at) = rest.find("fn ") else { break };
        if !rest[..fn_at].trim().is_empty() {
            continue;
        }
        let after_fn = &rest[fn_at + 3..];
        let Some(open) = after_fn.find('(') else {
            continue;
        };
        let name = after_fn[..open].trim();
        let Some(close) = after_fn[open..].find(')') else {
            continue;
        };
        let params = after_fn[open + 1..open + close].trim();
        let Some(brace) = after_fn[open + close..].find('{') else {
            continue;
        };
        let ret = after_fn[open + close + 1..open + close + brace].trim();
        // One struct parameter, `ident: Type`, with no attribute.
        if params.contains(',') || params.contains('@') || !params.contains(':') {
            continue;
        }
        let Some((_, ty)) = params.split_once(':') else {
            continue;
        };
        let ty = ty.trim();
        let Some(members) = struct_members(&text, ty) else {
            continue;
        };
        if !members.iter().any(|m| m.helper.is_some() || m.position) {
            continue;
        }
        let Some(ret_type) = ret.strip_prefix("->").map(str::trim) else {
            continue;
        };
        // The original entry becomes a plain function: no stage
        // attribute, no IO attribute on its result.
        let mut plain_ret = ret_type;
        while let Some(attr) = plain_ret.strip_prefix('@') {
            let Some(end) = attr.find(')') else { break };
            plain_ret = attr[end + 1..].trim_start();
        }
        let Some(name_offset) = after_fn[..open].find(name) else {
            continue;
        };
        let name_at = search + fn_at + 3 + name_offset;
        let ret_at = search + fn_at + 3 + open + close + 1;
        let body_at = search + fn_at + 3 + open + close + brace;
        // Copy up to `@fragment`, drop it, rename, rewrite the result type.
        out.push_str(&source[copied..at]);
        out.push_str(&source[at + "@fragment".len()..name_at]);
        out.push_str(name);
        out.push_str("_figgy_centred");
        out.push_str(&source[name_at + name.len()..ret_at]);
        out.push_str(" -> ");
        out.push_str(plain_ret);
        out.push(' ');
        copied = body_at;
        let position = members.iter().find(|m| m.position).map(|m| m.name);
        wrappers.push_str("\n@fragment\nfn ");
        wrappers.push_str(name);
        wrappers.push_str("(figgy_in: ");
        wrappers.push_str(ty);
        if position.is_none() {
            wrappers.push_str(", @builtin(position) figgy_pos: vec4<f32>");
        }
        wrappers.push_str(") -> ");
        wrappers.push_str(ret_type);
        wrappers.push_str(" {\n    let figgy_o = figgy_centre_offset(");
        match position {
            Some(member) => {
                wrappers.push_str("figgy_in.");
                wrappers.push_str(member);
            }
            None => wrappers.push_str("figgy_pos"),
        }
        wrappers.push_str(");\n    var figgy_c = figgy_in;\n");
        if let Some(member) = position {
            wrappers.push_str("    figgy_c.");
            wrappers.push_str(member);
            wrappers.push_str(" = figgy_centre_position(figgy_in.");
            wrappers.push_str(member);
            wrappers.push_str(", figgy_o);\n");
        }
        for member in &members {
            if let Some(helper) = member.helper {
                wrappers.push_str("    figgy_c.");
                wrappers.push_str(member.name);
                wrappers.push_str(" = ");
                wrappers.push_str(helper);
                wrappers.push_str("(figgy_in.");
                wrappers.push_str(member.name);
                wrappers.push_str(", figgy_o);\n");
            }
        }
        wrappers.push_str("    return ");
        wrappers.push_str(name);
        wrappers.push_str("_figgy_centred(figgy_c);\n}\n");
    }
    if wrappers.is_empty() {
        return source.to_owned();
    }
    out.push_str(&source[copied..]);
    out.push_str(HELPERS);
    out.push_str(&wrappers);
    out
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// Every assembled module still parses and validates once wrapped, and
    /// every flat-chart fragment entry with an interpolated varying is
    /// wrapped: its name is a wrapper's, and its original body survives
    /// as `<name>_figgy_centred`.
    #[test]
    fn every_wrapped_module_validates_and_keeps_its_entries() {
        use wgpu::naga::{
            ShaderStage,
            valid::{Capabilities, ValidationFlags, Validator},
        };
        let mut wrapped = 0;
        // Every assembled module, and the stand-alone modules a panel's
        // passes draw with (the textured layers of an image series).
        let sources = crate::shader_assembly::every_assembly()
            .into_iter()
            .map(|(name, assembled)| (name, assembled.source().to_string()))
            .chain([(
                "fullscreen_textured",
                include_str!("fullscreen_textured.wgsl").to_owned(),
            )]);
        for (name, source) in sources {
            let before = wgpu::naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let centred = centred(&source);
            let after = wgpu::naga::front::wgsl::parse_str(&centred)
                .unwrap_or_else(|e| panic!("{name} wrapped: {}", e.emit_to_string(&centred)));
            Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&after)
                .unwrap_or_else(|e| panic!("{name} wrapped: {e:?}"));
            let entries = |module: &wgpu::naga::Module| {
                let mut list: Vec<(String, ShaderStage)> = module
                    .entry_points
                    .iter()
                    .map(|e| (e.name.clone(), e.stage))
                    .collect();
                list.sort_by(|a, b| a.0.cmp(&b.0));
                list
            };
            assert_eq!(
                entries(&before),
                entries(&after),
                "{name}: the entry points"
            );
            for entry in before
                .entry_points
                .iter()
                .filter(|e| e.stage == ShaderStage::Fragment)
            {
                let inner = format!("{}_figgy_centred", entry.name);
                let has_inner = after
                    .functions
                    .iter()
                    .any(|(_, f)| f.name.as_deref() == Some(&inner));
                // What the entry reads that a moved pass changes: an
                // interpolated float varying, or the fragment position.
                let moved = |binding: &Option<wgpu::naga::Binding>, ty| {
                    let float = matches!(
                        before.types[ty].inner,
                        wgpu::naga::TypeInner::Scalar(wgpu::naga::Scalar {
                            kind: wgpu::naga::ScalarKind::Float,
                            ..
                        }) | wgpu::naga::TypeInner::Vector {
                            scalar: wgpu::naga::Scalar {
                                kind: wgpu::naga::ScalarKind::Float,
                                ..
                            },
                            ..
                        }
                    );
                    match binding {
                        Some(wgpu::naga::Binding::BuiltIn(wgpu::naga::BuiltIn::Position {
                            ..
                        })) => true,
                        Some(wgpu::naga::Binding::Location {
                            interpolation:
                                Some(
                                    wgpu::naga::Interpolation::Perspective
                                    | wgpu::naga::Interpolation::Linear,
                                )
                                | None,
                            sampling: None | Some(wgpu::naga::Sampling::Center),
                            ..
                        }) => float,
                        _ => false,
                    }
                };
                let reads_moved = entry.function.arguments.iter().any(|arg| {
                    moved(&arg.binding, arg.ty)
                        || match &before.types[arg.ty].inner {
                            wgpu::naga::TypeInner::Struct { members, .. } => {
                                members.iter().any(|m| moved(&m.binding, m.ty))
                            }
                            _ => false,
                        }
                });
                if reads_moved {
                    // Every such entry is wrapped, whatever its parameters
                    // look like: one left out would shade at the sample, or
                    // a whole pixel off, in a moved pass.
                    // Never drawn in a moved pass: the 3D lighting pass
                    // follows a 3D panel, which keeps the 4x target, and a
                    // radial chart paints through its own pipelines.
                    // A line's coverage composite (#1028) reads the
                    // coverage target at its own pixel, the one its
                    // coverage pass wrote in the same moved pass.
                    let never_moved = name.starts_with("lighting")
                        || name == "radial"
                        || entry.name.starts_with("fs_coverage_composite");
                    assert!(
                        has_inner || never_moved,
                        "{name}: fragment entry {} is not wrapped",
                        entry.name
                    );
                    wrapped += usize::from(has_inner);
                }
            }
        }
        assert!(wrapped > 50, "only {wrapped} entries wrapped");
    }

    /// The wrapper's position helper subtracts `PASS_MARGIN`.
    #[test]
    fn the_position_helper_takes_out_the_margin() {
        let m = PASS_MARGIN;
        assert!(HELPERS.contains(&format!("p - vec4<f32>({m}.0, {m}.0, 0.0, 0.0)")));
    }

    #[test]
    fn a_module_without_fragment_entries_is_unchanged() {
        let source = "@compute @workgroup_size(1) fn main() {}\n";
        assert_eq!(centred(source), source);
    }
}
