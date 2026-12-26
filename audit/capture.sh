#!/bin/bash
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json MESA_SHADER_CACHE_DISABLE=true
declare -A BIN=([v198]=/tmp/sc/target-v198/release/deps/renderer-e7ba4fcbc6a76e6d [i20]=/tmp/sc/target-i20/release/deps/renderer-6f619299b2488c7d [p817]=/tmp/sc/target-p817/release/deps/renderer-6f619299b2488c7d)
mkdir -p /tmp/sc/res
for t in v198 i20 p817; do
  cd /tmp/sc/$t/crates/renderer
  FIGGY_SHADER_COMPILE_REPORT=/tmp/sc/res/capture-$t.json /usr/bin/time -v ${BIN[$t]} shader_compile_tests::all_shader_compilation_times_and_entry_coverage --test-threads=1 > /tmp/sc/res/capture-$t.log 2>&1
done
echo CAPTURE-DONE > /tmp/sc/res/capture.done
