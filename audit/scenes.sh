#!/bin/bash
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json MESA_SHADER_CACHE_DISABLE=true
declare -A BIN=([v198]=/tmp/sc/target-v198/release/deps/value_label_measure-076d42393bb96e61 [i20]=/tmp/sc/target-i20/release/deps/value_label_measure-348f68dabd286e2f [p817]=/tmp/sc/target-p817/release/deps/value_label_measure-348f68dabd286e2f)
OUT=/tmp/sc/res/scenes.txt
CLASSIC="points-linear bars-labels candles hexbin box-plots radar-plain histogram-bins xy-linear"
BIO="track-genomic genes-genomic tree tiles cells ribbon-bands ribbon-chords"
PAGE_C=$(echo $CLASSIC | tr ' ' ',')
PAGE_B="$PAGE_C,$(echo $BIO | tr ' ' ',')"
for run in 1 2 3; do
  for t in v198 i20 p817; do
    cd /tmp/sc/$t/crates/renderer
    scenes="$CLASSIC"; [ $t != v198 ] && scenes="$CLASSIC $BIO"
    for s in $scenes; do
      echo "RUN $run $t $s" >> $OUT
      FIGGY_MEASURE_SCENE=$s timeout 300 ${BIN[$t]} --ignored --nocapture first_frame_and_first_pick 2>&1 | grep -E '^MEASURE [a-z-]+: |panicked' >> $OUT
    done
    echo "RUN $run $t page-classic" >> $OUT
    FIGGY_MEASURE_PAGE=$PAGE_C timeout 600 ${BIN[$t]} --ignored --nocapture page_of_charts 2>&1 | grep -E '^PAGE|panicked' >> $OUT
    if [ $t != v198 ]; then
      echo "RUN $run $t page-bio" >> $OUT
      FIGGY_MEASURE_PAGE=$PAGE_B timeout 600 ${BIN[$t]} --ignored --nocapture page_of_charts 2>&1 | grep -E '^PAGE|panicked' >> $OUT
    fi
  done
done
echo SCENES-DONE >> $OUT
