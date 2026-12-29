//! Every assembled module, as every device compiles it and as an Apple GPU
//! compiles it with the four-pass wrapper (#978), compiles in the browser's
//! own WGSL compiler (Tint in Chromium). The wrapped modules are made only
//! for Apple GPUs, so no other browser run compiles them, and naga, which
//! the native tests compile with, accepts a derivative outside uniform
//! control flow that Tint and WebKit refuse: PR 985's first wrapper had
//! one, and every chart drew nothing in Safari and Chromium on a Mac.
#![cfg(target_arch = "wasm32")]

use wasm_bindgen::prelude::*;
use wasm_bindgen_test::*;
wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen(inline_js = r#"
export async function compile_errors(names, sources) {
  const adapter = await navigator.gpu.requestAdapter();
  if (!adapter) throw Error('Required WebGPU adapter unavailable');
  const device = await adapter.requestDevice({requiredLimits: {
    maxStorageBuffersPerShaderStage: adapter.limits.maxStorageBuffersPerShaderStage,
  }});
  const failures = [];
  for (let i = 0; i < sources.length; i++) {
    const module = device.createShaderModule({label: names[i], code: sources[i]});
    const info = await module.getCompilationInfo();
    const errors = info.messages.filter((m) => m.type === 'error');
    if (errors.length) {
      failures.push(`${names[i]}: ` + errors.map((m) => `${m.lineNum}:${m.linePos} ${m.message}`).join(' | '));
    }
  }
  device.destroy();
  return failures.join('\n');
}
"#)]
extern "C" {
    async fn compile_errors(names: Vec<String>, sources: Vec<String>) -> JsValue;
}

#[wasm_bindgen_test(async)]
async fn every_module_and_its_four_pass_wrap_compile_in_the_browser() {
    let modules = renderer::data_render::browser_check_modules();
    assert!(modules.len() > 40, "only {} modules", modules.len());
    let (names, sources): (Vec<String>, Vec<String>) = modules.into_iter().unzip();
    let failures = compile_errors(names, sources)
        .await
        .as_string()
        .unwrap_or_default();
    assert!(
        failures.is_empty(),
        "modules the browser refuses:\n{failures}"
    );
}
