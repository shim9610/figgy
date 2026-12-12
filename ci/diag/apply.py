"""TEMPORARY: instrument a renderer tree for the WARP value label diagnosis."""
import pathlib, sys
root = pathlib.Path(sys.argv[1])
here = pathlib.Path(__file__).parent
p = root / "crates/renderer/src/gpu_compile.rs"
s = p.read_text()
for kind, call in [("compute", "device.create_compute_pipeline(desc)"), ("render", "device.create_render_pipeline(desc)")]:
    old = f'    #[cfg(not(target_arch = "wasm32"))]\n    let result = on_compile_stack(device, || {call});\n'
    assert old in s, kind
    s = s.replace(old, f'    #[cfg(not(target_arch = "wasm32"))]\n    let diag_started = std::time::Instant::now();\n{old}    #[cfg(not(target_arch = "wasm32"))]\n    eprintln!("DIAG pipeline {kind} {{:?}}: {{:.0}} ms", desc.label, diag_started.elapsed().as_secs_f64() * 1e3);\n')
p.write_text(s)
t = root / "crates/renderer/tests/value_labels_render.rs"
t.write_text(t.read_text() + (here / "value_label_timing.rs").read_text())
print("instrumented", root)
