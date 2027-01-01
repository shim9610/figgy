<a id="config--seriesconfig--json-스키마-레퍼런스"></a>

# Config / SeriesConfig JSON 설정 명세

figgy의 브라우저용 제품인 [`crates/web`](README.md)이 사용하는 JSON 형식이다.
설정 타입 자체는 Rust 모델에 정의되며 `serde`로 직렬화할 수 있다.

이 문서는 이 저장소의 현재 소스가 읽고 쓰는 JSON 형식을 설명한다. `crates/web`은 같은 체크아웃의 렌더러를 경로 의존성으로 빌드한다. 소스의 패키지 버전은 `figgy` 0.17.0-beta.2, `figgy-renderer` 0.20.0-beta.2, `figgy-model` 0.14.0-beta.2이다(crates.io에 없는 베타). 아래에서 figgy-model 0.12.1 이하가 무시하거나 거부한다고 적은 키와 값은 0.13.0에서 추가한 것이다. Rust 호스트에서 같은 JSON을 읽고 쓰려면 렌더러의 `serde` 기능을 켠다. 아래는 crates.io 배포판을 쓰는 설정이며, 체크아웃의 소스로 빌드하려면 `version` 대신 `path`로 체크아웃의 `crates/renderer`를 가리킨다.

```toml
renderer = { package = "figgy-renderer", version = "0.19", features = ["serde"] }
```

figgy-model 0.12.1 이하가 쓴 문서는 그대로 읽히고, 저장했다가 다시 읽어도 같은 값이 된다. 같은 값을 두 곳에 저장하던 경우(#160, 예: 아래의 `picked_points`)는 새 형식으로 저장하며, 그 밖의 문서는 다시 직렬화해도 같은 바이트가 된다. 반대로 `polar`, `overlays`, `subplots`, `active_layer`, `annotations`, `point_color_map` / `point_size_map`, 선 스타일의 `fill` / `fill_color` / `interpolation`, `RichSegment.rule_band` 같은 키가 든 문서를 figgy-model 0.11.0 이하에서 읽으면 이 키는 오류 없이 무시되고, `"Vector"`나 `"Degrees"` 같은 열거형 값은 거부된다.

GPU 컬럼 풀에 올리지 않는 비상주(스트리밍) 컬럼 등록, 원본 구간 공급, `renderChart()` 실행·취소, 컬럼을 풀에 올릴 수 있는지(상주 가능 여부) 조회는 설정 필드가 아니라 별도 웹 API로 다룬다. 지원 범위와 호출 방법은 [WASM.md](../renderer/WASM.md#exact-streaming)의 「스트리밍 자동 실행과 원본 구간 공급」을 참고한다.

아래는 `FiggyChart.getConfig()` / `getSeries()`가 반환하고 `setConfig()` / `setSeries()`가 받는 문서의 전체 형식이다. 웹 API는 이 문서를 객체로 주고받으며(#499), 파일이나 저장소에 둘 때 쓰는 텍스트 형식은 `getConfigJson()` / `setConfigJson(text)`, `getSeriesJson()` / `setSeriesJson(text)`이다. 키 이름은 Rust 모델의 이름 그대로 snake_case다.

<a id="document-version"></a>

## 문서 버전(`version`)

설정 문서와 시리즈 하나하나는 맨 위에 `version`을 둔다(#499). 현재 버전은 `1`이다.

```json
{ "version": 1, "chart_area": { "x": 0, "y": 0, "width": 800, "height": 500 }, "top_x": { … }, … }
```

```json
[{ "version": 1, "series_id": "signal", "label": null, "x_column": "x", "y_column": "y", "render_type": { "Line": { "line": { … } } } }]
```

- **쓰기**: figgy가 설정이나 시리즈를 저장할 때마다(`getConfig`, `getConfigJson`, `getSeries`, `normalizeConfig`, Rust의 `serde_json::to_string`) `version`을 첫 키로 쓴다. 서브플롯 안의 설정(`subplots[i].config`)에는 쓰지 않는다. 버전은 문서 맨 위에만 있다.
- **읽기**: `version`이 없는 문서는 현재 버전으로 읽는다. 이 키가 생기기 전에 저장한 문서가 모두 그렇다. `1`부터 현재 버전까지의 값은 받고, 그보다 큰 버전이나 0, 숫자가 아닌 값은 `unsupported document version` 오류(`code` `"json"`)로 거부한다. 새 버전의 문서를 옛 문서로 잘못 읽지 않기 위해서다.
- **나머지 키**: 버전은 다른 키의 형식을 바꾸지 않는다. 이전 릴리스가 쓴 문서는 그대로 읽히고, 저장하면 맨 앞에 `version`이 붙은 같은 문서가 된다. 그 문서를 다시 저장하면 바이트까지 같다.

<a id="typescript-types"></a>

## TypeScript 타입

이 문서가 설명하는 형식은 [`figgy-types.d.ts`](figgy-types.d.ts)에 TypeScript 인터페이스로도 있다(`FiggyConfig`, `FiggySeriesConfig`, `FiggyAnnotation`, `FiggyRichText` 등). 이 선언은 손으로 쓰지만, 기본 설정, 모든 시리즈 종류의 설정과 시리즈, 이전 릴리스가 쓴 문서를 다시 저장한 결과 같은 실제 출력(`tests/types/samples.ts`)을 `tsc --strict`로 대조하는 테스트(`tests/typescript.test.mjs`)가 있다. 키가 빠지거나 이름이나 형식이 다르면 그 테스트가 실패한다.

<a id="serde-표현-규칙-json을-읽을-때-알아야-할-것"></a>

## serde의 JSON 표현 규칙

- **추가 필드가 없는 열거형**은 문자열로 표시한다. 예: `"scale": "Logarithmic"`, `"tick": "Both"`.
- **데이터를 담은 열거형 대부분**은 종류 이름을 바깥쪽 키로 쓴다(externally tagged). 예: `"render_type": { "Line": { "line": { … } } }`, `"err_x": { "Asymmetric": { "lower": "…", "upper": "…" } }`.
- **선택 참조는 내부 태그를 사용한다.** `PickedDataRef`는 `{ "kind": "histogram_bin", "series_id": "hist", "bin_index": 2 }`처럼 `kind`와 필드를 같은 객체에 둔다. `{ "HistogramBin": { ... } }` 형식이 아니다. `DrawStyle`은 같은 방식으로 `mode`를 태그로 쓴다.
- **값 하나를 감싼 타입(newtype)**은 내부 값을 그대로 직렬화한다. 예: `ChartArea(Rect)` → `"chart_area": { "x": …, "width": … }`.
- **`RichSegment.text`는 문자 하나**다. JSON에서는 `"V"` 같은 한 글자 문자열로 표시한다.
- **텍스트 구간별 색·크기는 선택 항목**이다. `RichSegment.color` / `font_size`는 별도로 지정했을 때만 키를 내보낸다. 없으면 `RichText.color` / `font_size`를 따른다. 범례 기호의 색도 구간의 `color`로 지정한다. 반면 `bold`, `italic`, `underline`, `superscript`, `subscript`, `greek`는 생략할 수 없다. 완전한 구간은 `{"text":"●","bold":false,"italic":false,"underline":false,"superscript":false,"subscript":false,"greek":false,"color":{...}}` 형태이며, 아래 기호 예시는 이 여섯 키를 줄여서 보인다.
- **`greek`와 `math`는 구간의 문자 집합**을 나타낸다. Rust 모델의 `RichSegment.char_set`(`Text` / `Greek` / `Math`)을 이 두 키로 직렬화한다. `Text`는 `"greek": false`, `Greek`는 `"greek": true`(라틴 문자를 Adobe Symbol 대응표의 그리스 문자로 그린다)이고, `Math`는 `"greek": false` 뒤에 `"math": true`를 붙인다. `math`는 `Math`일 때만 내보내며 생략하면 `false`로 읽는다. `"greek": true`와 `"math": true`를 함께 쓰면 오류다. `Math` 구간은 문자를 내장 수식 글꼴로 그린다. figgy-model 0.12.1 이하는 `math` 키를 무시하므로 그 구간을 `Text`로 읽는다.
- **`math_node`와 `math_parent`는 수식 트리**다(#45). 배치를 정하는 구간은 `"math_node": {"id": 1, "kind": {"Frac": "Auto"}}`처럼 id와 종류를, 노드 안의 구간은 `"math_parent": {"id": 1, "slot": 0}`처럼 부모와 슬롯을 가진다. 종류는 `{"Math": "Text"}`(`$$…$$`이면 `{"Math": "Display"}`), `"Sqrt"`, `"Scripts"`, `"Middle"`, `{"Frac": "Auto"}`, `{"Binom": "Display"}`, `{"BigOp": "Limits"}`, `{"OpName": "NoLimits"}`, `{"Delim": {"open": "(", "close": ")"}}`, `{"Sized": {"level": 2, "class": "Opening"}}`, `{"Accent": "Wide"}`, `{"Over": "Brace"}`, `{"Under": "Set"}` 형식이다. 두 키는 구간의 마지막에 오며 값이 있을 때만 내보낸다. 트리가 잘못되면 파싱이 실패하므로 `setConfig`는 상태를 바꾸기 전에 거부한다. `richTextFromTex(tex, { fontSize, font, color })`가 TeX에서 이 객체를 만든다.
- **`"\t"` 구간은 열 구분자**다. 각 열의 너비를 문서 전체에서 가장 넓은 셀에 맞추며 탭 자체는 그리지 않는다.
- **`RichText.align`은 여러 줄 텍스트의 줄 정렬**이다. `"Left"`(기본), `"Center"`, `"Right"` 중 하나이며 기본값이면 키를 내보내지 않는다. 블록 너비는 가장 넓은 줄이 정하므로 정렬해도 측정 크기와 선택 영역은 바뀌지 않는다.
- **`rule_band`는 채움이 있는 선의 범례 띠**다. `rule: true`인 구간에 `rule_band: Color`가 있으면 수평선 아래에 그 색의 띠를 같은 고정 너비 안에 그린다. 생략하면 선만 그린다. 자동 범례(`setSeries`, `applyColorCycle`)는 `fill`이 있는 선 시리즈의 기호에 채움색을 띠 색으로 넣는다.
- **`series_id`는 범례 기호가 나타내는 시리즈**다. 자동 범례의 기호 구간(`series_symbol_segments`)에 들어가며, 기호 갱신·라벨 변경·행 제거는 이 id로 범례 항목과 시리즈를 짝짓는다. 그래서 시리즈 순서를 바꾸거나 라벨이 없는 시리즈가 앞에 있어도 각 항목은 자기 시리즈의 기호를 유지한다. 값이 있을 때만 내보낸다. 이 키가 없는 이전 문서의 기호는 위치로 짝짓고, 기호를 한 번 갱신하면 id가 붙는다.
- **`field_em`은 기호 영역의 너비를 고정한다.** 다음 글자까지의 간격을 `field_em × 폰트 크기`로 잡고 글리프를 가운데 놓는다. `rule: true`이면 글리프 대신 그 영역을 채우는 수평선을 그린다. `rule_dash`는 선·공백 길이를 em 단위로 지정하므로 폰트 크기에 비례한다. `rule_thickness_em`은 선 두께를 em 단위로 지정하며, 생략하면 0.09em으로 그린다. 자동 범례는 시리즈 선 두께를 14px 기준으로 나눈 값(최소 0.09em)을 넣는다. 범례 기호는 모양에 관계없이 전체 너비가 2.0em이다. 선은 `{"text":"—","rule":true,"field_em":2.0,"color":{...}}`, 점은 `{"text":"●","field_em":2.0,...}`, 점선은 `{"text":"—","rule":true,"field_em":2.0,"rule_dash":[0.571,0.286],...}`로 표현한다. 선과 점의 조합은 선 0.65em + 글리프 0.7em + 선 0.65em으로 구성한다.
- **색은 0~1 범위의 RGBA 실수 값**이다. 예: `{ "r": 0.8, "g": 0.1, "b": 0.1, "a": 1.0 }`.
- **데이터 출처 키**인 `SeriesConfig.source_id`와 모든 `PickedDataRef`의 `source_id`는 `None`이면 생략한다.
- **0.20 시리즈 키 5개**도 기본값이면 생략한다. `x_segment_column` / `y_segment_column`은 [유전체 축](#genomic-axes-genomic)에서 행마다 구간(염색체) 번호를 담은 컬럼 id이고(#645), `highlight_rows`는 `upsertRowSet`으로 등록한 행 집합 id로 그 행들을 선택처럼 강조하며(#651), `draw_order`는 마커를 그릴 순서를 담은 행 집합 id이고(#1040, 나중 행이 위), `pixel_offset`은 xy 시리즈를 데이터 옆으로 옮겨 그리는 논리 픽셀 `[오른쪽 x, 아래 y]`이다(#903, `[0, 0]`이면 생략).
- **시리즈의 스타일 매핑 키 6개**도 `None`이면 생략한다. `DataScatterStyleConfig`의 `point_style_table` / `point_style_index_column` / `point_style_overrides`와 `DataErrorBarStyleConfig`의 `error_bar_style_table` / `error_bar_style_index_column` / `error_bar_style_overrides`가 해당한다.
- **마커 테두리 키 3개**(#821)인 `DataScatterStyleConfig`와 스타일 표·개별 설정 행의 `outline_color` / `outline_width` / `ground`도 `None`이면 생략한다. `outline_color`는 테두리 색(생략하면 점 색), `outline_width`는 선 두께(논리 픽셀, 생략하면 1.5, 출력·표시 배율을 곱한다), `ground`는 빈 도형 안쪽을 칠하는 색이다. 채운 도형은 `outline_color`나 `outline_width`가 있을 때만 테두리를 그린다. 두께는 유한한 0 이상이어야 한다(`MarkerOutlineWidth`).
- **연속 값 매핑 키 2개**인 `DataScatterStyleConfig.point_color_map` / `point_size_map`도 `None`이면 생략한다. `point_color_map`은 `{ "column": "<id>" }`이며 색은 `Config.colorbar`가 정하므로 `colorbar`가 있어야 한다. `point_size_map`은 `{ "column": "<id>", "domain_min": 0.0, "domain_max": 10.0, "min_px": 2.0, "max_px": 12.0, "scale": "Area" }`이다. `scale`은 `"Area"`(기본값) 또는 `"Radius"`이며, 입력에서는 생략할 수 있지만 출력에는 항상 들어 있다. 두 컬럼 모두 등록돼 있어야 하고 시리즈의 x/y 컬럼과 인덱스가 맞아야 한다. 자세한 내용은 [점 색·크기 매핑](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#점-색과-크기-매핑)을 참고한다.
- **벡터 시리즈**의 `render_type`은 `{ "Vector": { "components": ..., "style": ... } }`이다. `components`는 `{ "Points": { "u": "<id>", "v": "<id>", "w": "<id>" } }`(`w`는 3D 차트의 z 성분이며 없으면 생략) 또는 `{ "Grid": { "u": MatrixRef, "v": MatrixRef } }`이며, 격자 형식의 두 행렬은 `orientation`과 `grid_layout`이 같아야 한다. `style`(`VectorStyle`)의 필수 키는 `color`, `width_px`, `scale`, `head_length_px`, `head_width_px`다. `scale`은 `{ "Pixels": { "px_per_unit": 1.0 } }` 또는 `{ "Data": { "factor": 0.5 } }`다. `pivot`은 `"Tail"`(기본값)·`"Middle"`·`"Tip"` 중 하나이며, 입력에서는 생략할 수 있지만 출력에는 항상 들어 있다. `min_length_px`는 `0.0`이면, `color_map`은 `None`이면, `auto_scale`은 `false`이면 생략한다(#357: `true`이면 차트 등록이나 `autoFitAll` 같은 범위 맞춤이 `Pixels` 배율을 화살표 간격에 맞춰 한 번 다시 쓰고 `auto_scale`을 끈다. 그래서 다음 맞춤부터는 저장된 배율을 그대로 쓰고, 저장한 문서에는 이 키가 빠진다. `Data` 배율과 성분이 모두 0인 시리즈는 바꾸지 않는다). `color_map`은 점 형식에서 `{ "Column": "<id>" }`, 격자 형식에서 `{ "Grid": { "columns": [...], "orientation": "...", "grid_layout": "..." } }`이며 `Config.colorbar`가 있어야 한다. 전체 예는 [`Vector` render_type의 전체 형식](#vector-render_type의-전체-형식), 필드 의미는 [벡터장](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#벡터장)을 참고한다.
- **유선 시리즈**의 `render_type`은 `{ "Streamlines": { "line": DataLineStyleConfig } }`이다. `arrows`(`{ "spacing_px": 70.0, "head_length_px": 9.0, "head_width_px": 8.0 }`)와 `color_map`(`{ "column": "<id>" }`)은 `None`이면 생략한다. `line.interpolation`은 `"Linear"`, `line.fill`은 없어야 하고, `color_map`이 있으면 `Config.colorbar`가 있어야 한다. 전체 예는 [`Streamlines` render_type](#streamlines-render_type), 필드 의미는 [유선](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#유선)을 참고한다.
- **개별 데이터의 스타일 키 7개**도 `None`이면 생략한다. `DataScatterPointStyleConfig`의 `point_color` / `point_shape` / `point_size`와 `DataErrorBarPointStyleConfig`의 `error_bar_color` / `error_bar_width` / `error_bar_cap_size` / `cap_width`가 해당한다. 모두 비어 있으면 `{}`로 직렬화한다. 개별 덮어쓰기 항목의 `style`은 한 단계 풀어서 저장하므로 같은 생략 규칙을 따른다.
- `SeriesConfig.label`은 위 선택 키들과 달리 항상 존재하며 값으로 `null`을 가질 수 있다.
- **선 스타일의 선택 키 3개**인 `DataLineStyleConfig.fill` / `fill_color` / `interpolation`은 기본값이면 생략한다. `fill`은 `{ "ToBaseline": 0.0 }` 또는 `{ "ToSeries": "<series_id>" }`이고, `fill_color`는 `Color`(생략하면 `line_color`의 알파를 0.25배 한 색), `interpolation`은 `"Linear"`(기본)·`"StepPre"`·`"StepPost"`·`"StepMid"`다. `ToSeries`는 같은 차트에서 같은 `x_column`을 쓰는 다른 시리즈를 가리켜야 하며, 두 시리즈 모두 상주 컬럼이어야 한다. 자세한 의미는 [면 채움과 계단선](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#면-채움과-계단선)을 참고한다.
- **등고선의 선택 키 2개**인 `ContourConfig.per_level_color` / `labels`는 `None`이면 생략한다. `per_level_color`를 생략하면 모든 레벨을 `line.line_color`로 그린다. 목록이 레벨 수보다 짧으면 색이 없는 레벨도 `line.line_color`로 그리므로, 빈 목록 `[]`도 생략한 것과 같게 그려지지만 JSON에는 `[]`로 남는다.
- 텍스트 구간의 선택 키와 `Config`의 `draw_style` / `picked_data` / `colorbar`도 생략할 수 있다. `draw_style`은 기본 정밀 모드일 때, `picked_data` / `colorbar`는 `None`일 때 생략한다. `picked_data: {}`는 기본 선택 표시 설정으로 해석한다. 0.19 이전 문서의 `picked_points`는 읽을 때 `picked_data`의 `point` 참조로 옮기고, 저장할 때는 쓰지 않는다.
- **`Plain` 라벨 형식**은 `{ "Plain": {} }`처럼 쓰며, `decimals`는 `None`이면, `trim_zeros`는 `false`이면 생략한다. 값만으로 라벨을 정하므로 축 스케일·눈금 간격·`significant_digits`의 영향을 받지 않는다. `decimals`를 생략하면 0은 `0`으로, 절댓값이 1e6 이상이거나 0.001 미만인 값은 `1.23e6`처럼 지수 표기로, 나머지는 소수 여섯째 자리까지 적은 뒤 끝의 0과 소수점을 지운다. `decimals`를 주면 그 자릿수로 적고, `trim_zeros`가 `true`이면 소수 끝의 0과 소수점을 지운다. figgy-model 0.12.1 이하는 이 값을 거부한다. `thousands`(세 자리마다 넣는 한 글자), `decimal`(`.` 대신 쓰는 한 글자), `prefix`·`suffix`(16바이트 이하 글자, 음수는 `-$5`처럼 부호가 먼저), `duration`(`"Seconds"`·`"Minutes"`·`"Hours"`: 경과 시간 `h:mm:ss`/`m:ss`)은 설정했을 때만 쓴다(#820).
- **`Auto` 라벨 형식**(#357)은 `{ "Auto": {} }`처럼 쓰며, 기본값인 키(`uniform_decimals: true`, `notation: "Power"`, `exponent_low: -5`, `exponent_high: 6`)는 생략한다. 눈금 간격을 정확히 적는 가장 적은 소수 자리를 축의 모든 눈금에 쓰고(`0.0`, `0.2`, `1.0`), `uniform_decimals`가 `false`이면 눈금마다 끝의 0을 지운다(`0`, `0.2`, `1`). 큰 쪽 끝의 자릿수가 `exponent_low` 이하이거나 `exponent_high` 이상이면 `notation`(`"Power"`, `"Scientific"`, `"Engineering"`)에 따라 지수 표기로 적는다. `defaultConfig()`가 돌려주는 설정의 축과 `default_colorbar_options`의 컬러바가 이 형식을 쓰며, 문서에서 `format`을 생략할 수는 없으므로 저장된 문서의 형식은 바뀌지 않는다. figgy-model 0.12.1 이하는 이 값을 거부한다.
- **극좌표 키** `polar`는 `None`이면 생략한다. `{ "polar": { "zero_angle_degrees": 0.0, "clockwise": false, "angle_unit": "Degrees", "sector": null, "inner_radius_fraction": 0.0, "interpolation": "Chord", "radial_label_angle_degrees": 90.0 } }`가 전체 형태이며(`grid_shape`는 기본값 `"Circle"`이면 생략하고, `"Polygon"`이면 범주형 각도 축의 범주마다 고리를 현으로 잇는다. `hide_first_radius_label`은 기본값 `false`이면 생략하고, `true`이면 가장 안쪽 반지름 고리의 라벨을 그리지 않는다. `radial_label_angle_degrees`와 `radius_labels_skipped`(#417)는 `null`이면 생략하며, 범주 막대가 있으면 `fitRanges()`와 맞춤된 차트 등록이 막대에 가리지 않는 반직선과 건너뛸 가장 안쪽 라벨 수를 채운다. 저장된 값은 덮어쓰지 않는다) 모든 필드에 기본값이 있어 `{ "polar": {} }`만으로 극좌표를 켠다. `angle_unit`은 `"Degrees"` / `"Radians"`, `sector`는 `[start, end]` 또는 `null`, `interpolation`은 `"Chord"` 또는 `{ "Arc": { "pieces": 8 } }`다. 켜면 `bottom_x`가 각도 축, `left_y`가 반지름 축이고 산점도·선(채움 포함)·레이더·범주 막대(로즈) 시리즈와 히트맵·등고선(#208)을 그린다. 히트맵 셀은 (각도, 반지름)의 고리 부채꼴이며 `pickData`는 직교 차트처럼 `matrix_cell`(`x_index`는 각도 셀, `y_index`는 반지름 셀)과 `contour_level`을 돌려준다. `bottom_x.categories`가 있으면 각도 축은 범주형이며, `n`개 중 `i`번째 범주가 한 바퀴의 `i / n` 자리에 놓인다. 각도는 `x_column` 값을 `angle_unit` 단위의 각도로 보고 `zero_angle_degrees`에서부터 재므로 원은 항상 한 바퀴(360° 또는 2π)다. `bottom_x`의 `min` / `max`는 각도 매핑을 바꾸지 않고 그릴 각도 눈금·스포크·라벨만 정하며, 원의 일부만 그리려면 `sector`를 쓴다. 히스토그램·이미지·육각 격자·오차 막대·스템·벡터 시리즈, `Polygon` 격자 위의 필드, `overlays`, 스트리밍 소스는 오류로 거부한다. 필드 의미와 검증 규칙은 [설정 레퍼런스](../renderer/CONFIG.md#polaroptions-configpolar-1)에 있다.
- **평행 좌표 키** `parallel`([#141](https://github.com/shim9610/figgy/issues/141))은 `None`이면 생략한다. `{ "parallel": { "axes": [{ "min": 0.0, "max": 10.0 }, { "min": 1.0, "max": 1000.0, "scale": "Logarithmic" }] } }` 형태이며 축마다 `inverted`(기본 `false`), `scale`(기본 `"Linear"`), `label_offset`(기본 `[0, 0]`, 라벨을 끌어 옮긴 거리)은 기본값이면 생략한다. `parallel`에 직접 두는 `names_on_top`(기본 `false`)은 `true`이면 축 이름(`bottom_x`의 범주 라벨)을 그리기 영역 위에 두며 `bottom_x`의 축선·눈금·제목은 아래에 남는다. `label_backdrop`(기본 없음)은 `Color`이며, 모든 평행 축의 눈금 라벨 뒤에 이 색으로 칠한 상자를 그려 행 위에서도 라벨이 읽히게 한다(상자는 라벨 범위를 글꼴 크기의 0.15배씩 넓힌다). 둘 다 기본값이면 생략한다(#357). 켜면 `bottom_x`의 범주마다 그 범주 자리에 자기 범위의 세로 축을 세우고 `Parallel` 시리즈만 그린다. `bottom_x`는 축 수만큼의 범주를 가진 범주형이고 `left_y`는 선형 `0..1`이어야 하며 극좌표·삼각·3D·`overlays`·`line_offsets`와 함께 쓸 수 없다. 규칙은 [설정 레퍼런스](../renderer/CONFIG.md#paralleloptions-configparallel)에 있다.
- **선버스트**([#140](https://github.com/shim9610/figgy/issues/140)): 원형 차트 문서의 조각에 `"children": [slice, …]`를 두면 트리의 고리를 바깥쪽으로 그린다(비어 있으면 생략). 자식 값의 합은 부모 값 이하이며, 선택·호버·`stepSelection`의 `{ "group", "index" }`는 고리와 그 고리 안의 문서 순서 위치다. `split`, `tilt_degrees`·`depth`와 함께 쓸 수 없다. `"inner_label_fallback"`(#357)은 안쪽 고리의 내부 라벨이 읽을 수 있는 최소 크기(12px)에 들어가지 못할 때의 처리다. `"Hide"`(기본값, 생략)는 숨기고, `"Outside"`는 연결선과 함께 바깥 고리 너머로 꺼내 가장 바깥 고리의 바깥 라벨과 함께 쌓는다. 규칙은 [원형 차트 가이드](../renderer/RADIAL.md#선버스트중첩-고리)에 있다.
- **레이어 키 4개**인 `overlays`, `subplots`, `active_layer`, `annotations`도 기본값이면 생략한다. 원형 차트는 `FiggyBoundedChart`가 그리는 `radial` 문서로(범주형 막대·박스플롯·레이더 문서는 `FiggyChart`의 `setCategoricalDocument`·`setBoxplotDocument`·`setRadarDocument`로 연다), 컬럼 대신 문서 안에 값을 담는다. 원형 차트 문서에는 네 레이어 키 가운데 `active_layer`와 `annotations`만 있고 `overlays`와 `subplots`는 없다. `active_layer`와 `annotations`의 필드 의미·기본값·검증 규칙은 [설정 레퍼런스](../renderer/CONFIG.md#layerref--annotationlayer-1)에 있다.
- **활성 레이어 키** `active_layer`는 `"Base"`(기본), `{ "Overlay": 0 }`, `"Annotations"`, `{ "Subplot": 0 }`, `{ "SubplotOverlay": [0, 0] }` 중 하나다. 데이터와 장식의 그림은 바꾸지 않고 히트 맵 등록과 선택 표시, `autoFitAll`이 맞출 축에만 영향을 준다. 범위 밖의 `Overlay`·`Subplot` 인덱스와 서브플롯 인덱스가 범위 밖인 `SubplotOverlay`는 `"Base"`로, 서브플롯은 있지만 그 오버레이가 없는 `SubplotOverlay`는 해당 `{ "Subplot": i }`로 저장한다. `setActiveLayer(layer)` / `activeLayer()`가 이 키만 바꾸고 읽는다. `setActiveLayer`는 저장된 값을 객체로 돌려준다(저수준 `FiggyChart`와 `<figgy-chart>` 모두). `autoFitAll(pad)`는 활성 레이어의 축만 맞춘다. `"Base"`와 `"Annotations"`는 부모의 `bottom_x`·`left_y`를, `{ "Subplot": i }`는 서브플롯 `i`의 `bottom_x`·`left_y`를, `{ "Overlay": n }`과 `{ "SubplotOverlay": [i, n] }`은 그 오버레이 자기 축을 맞춘다. `y_axis`(오버레이의 `link_y`가 켜져 있으면 따르는 부모 Y 축)와, `link_x`가 꺼져 있으면 `x_axis`도 맞춘다. 각 축은 그 축에 그려지는 시리즈로 맞추므로 기본 설정의 오버레이 시리즈는 자기 차트의 X 축에는 들어가고 `left_y`에는 들어가지 않는다. 링크된 축(서브플롯과 오버레이의 `link_x`, `link_y`)은 X와 Y를 따로 따져 링크 묶음 전체의 시리즈로 맞추고 묶음 전체를 움직인다. 자세한 규칙은 [WASM 가이드의 범위 맞춤](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md#5-빌드-산출물cratesweb--pkg)을 참고한다. `"Annotations"`이면 포인터 처리(`FiggyChart`와 `FiggyBoundedChart`의 `hitTest`, `onPress`)가 주석 항목을 가장 먼저 검사해 `annotation_<n>`을 반환하고, 다른 값이면 클릭이 주석을 통과한다. 원형 차트에는 오버레이와 서브플롯이 없으므로 `Overlay`·`Subplot`·`SubplotOverlay` 값을 `"Base"`로 읽고 저장하며, 값이 바뀌면 `decorations.selected`를 지운다.
- **주석 레이어 키** `annotations`는 `{ "visible": true, "items": [...] }`이며 빈 `items`는 생략한다. 각 항목은 `{ "id": "mean", "visible": true, "kind": { "ReferenceLine": { "axis": "Y", "value": 0.5, "style": { "color": {...}, "width": 1.5, "style": "Dash" }, "label": <RichText | null> } } }` 형태이고(`ReferenceLine`의 `below: true`는 선을 데이터 아래에 그리며 라벨은 위에 남는다, #771; 기본값 `false`는 생략) `id`가 빈 문자열이거나 `visible`이 `true`면 그 키를 생략한다. `kind`는 `ReferenceLine` / `Span { axis, from, to, fill }` / `Text { anchor, text, box_style, align }` / `Arrow { from, to, style, text }`(`style`의 `head`·`tail`은 양 끝 모양 `"Filled"` / `"Open"` / `"Barbed"` / `"Round"` / `"Flat"` / `"None"`이며 기본값 `head: "Filled"`, `tail: "None"`은 생략한다, #830) / `Rect { from, to, style }` / `Ellipse { from, to, style }` / `Polygon { vertices, style }`(도형 주석, #138; `style`은 `ShapeStyle { fill, border, below, area, pattern }`로 기본값은 생략하며, `area`는 도형을 자를 영역으로 `"Plot"`(기본값, 플롯 영역) 또는 `"Panel"`(여백까지, #799)이다. `pattern`은 막대와 같은 채움 무늬 `{ kind, spacing, line_width, color }`(#790)로 도형 안쪽에만 그리며, 색이 없으면 채움색의 자동 대비색(채움이 없으면 진회색)을 쓴다, #830) / `Image { from, to, image, area, below }`(두 앵커 사이에 늘여 그리는 그림, #830; `image`는 PNG 파일을 base64 문자열로 담으며 문서에 함께 저장된다. `area`는 도형과 같이 `"Plot"`(기본값) 또는 `"Panel"`로 자를 영역을 정하고, `below: true`는 그림을 데이터 아래에 그린다(#925, 기본값은 생략). 끌기·크기 조절·선택은 `Rect`와 같다. PNG가 아니면 `AnnotationImage` 규칙으로 거부하고, `annotation-image` 기능 없이 빌드하면 `FeatureDisabled`다) / `Table { axis, side, offset, positions, lines, title, style }`(축을 따라 놓이는 글 표, #655, #676: 생존 곡선의 위험 대상자 수 표나 포레스트 플롯의 열; `lines`는 `{ label, cells }`이며 줄마다 `positions` 수만큼 칸을 가진다. `side`는 `X` 표면 `Bottom`/`Top`, `Y` 표면 `Left`/`Right`이고 플롯 가장자리에서 `offset` 논리 픽셀 떨어진다. 축 범위 밖 칸은 그리지 않으며, 맞춤 레이아웃은 표 자리를 비워 둔다. 끌기는 `offset`만 바꾼다. `style`은 `{ font, font_size, color, line_gap }`, 빈 `label`·`font`와 `null` `title`은 생략) 중 하나이며, 앵커는 `{ "Data": { "x": 1.0, "y": 2.0 } }` 또는 `{ "Ratio": { "x": 0.5, "y": 0.5 } }`다. 값이나 앵커를 배치할 수 없는 항목은 오류 없이 건너뛰고, 저수준 `FiggyChart.annotationWarnings()`(원형 차트는 `FiggyBoundedChart.annotationWarnings()`)가 `[{ "id": "mean", "index": 0, "reason": "OutOfRange" }]` 형식의 배열로 알린다(`id`는 id가 없는 항목이면 `null`). `reason`은 `NonFinite`(NaN·무한대), `NoValueAxis`(값 축이 없는 원형 차트나 극좌표 차트의 `Data` 앵커·축 값), `OutOfRange`(축 범위나 패널 밖, 로그축의 0 이하 값), `EmptyText`(빈 텍스트) 중 하나다. `Text`의 `align`(#258)은 글상자의 어느 점(`"TopLeft"`, `"Top"`, …, `"BottomRight"`)을 앵커에 맞출지 정하며, 기본값 `"TopLeft"`이면 생략한다. `Ratio` 앵커 `(1, 1)`과 `"BottomRight"`이면 플롯의 오른쪽 아래 모서리에 놓인다. `addCornerNote(text, corner)`는 `RichText` 객체 `text`를 가진 글상자를 `corner`(`FiggyNoteAlign`: `"TopLeft"`, `"Top"`, …, `"BottomRight"`)에 추가하고 그 id를 돌려준다. 메모는 자기 글(예: 차트 값의 단위)을 직접 가지는 평범한 `Text` 주석이다. `FiggyChart`의 `annotationWarnings()`와 주석 조회 메서드(`annotations()`, `hitAnnotation` 등)는 마지막으로 그린 프레임을 기준으로 하므로, `addAnnotation` / `setAnnotation` / `removeAnnotation`으로 바꾼 항목은 다음 `frame()`이 그린 뒤에 반영된다. `FiggyBoundedChart`는 편집 호출 안에서 바로 반영한다. 자세한 내용은 [주석 레이어 메서드](../renderer/WASM.md#annotation-layer)를 참고한다.
- **오버레이 키** `overlays`는 `OverlayLayer` 배열이며 비어 있으면 생략한다. 각 항목은 `{ "y_axis": AxisOptions, "link_x": false, "x_axis": AxisOptions, "link_y": true, "series": ["id", ...], "legend": Legend }` 형태로, `series`는 비어 있으면, `legend`는 `null`이면, `link_x`는 `true`(기본)이면, `link_y`는 `false`(기본)이면, `x_axis`는 기본 X 축 옵션이면 생략하고 `y_axis`는 항상 쓴다(빠지면 기본 Y 축 옵션으로 읽는다). 이 키들이 없는 예전 문서는 그대로 읽히고, 다시 저장해도 같은 JSON이 된다. 한 시리즈 id는 최대 한 오버레이에만 적을 수 있고, 적지 않은 시리즈는 기본 레이어에 속한다. 기본 설정에서는 오버레이의 `y_axis`가 그 오버레이 시리즈의 Y 범위·스케일·방향을 정하고, X 축은 부모와 함께 쓴다. `link_x`가 `false`이면 오버레이 자기 `x_axis`가 X를 정하고 위쪽에 그려지며, `link_y`가 `true`이면 부모의 `left_y`가 Y를 정하고 오버레이는 Y 축을 그리지 않는다. 연결한 쪽의 자기 축도 문서에 남으므로 연결을 끄면 다시 쓰인다. 데이터 영역은 부모와 함께 쓴다. 스트리밍 소스 시리즈는 오버레이에 넣을 수 없다. 주석은 부모 축 기준으로 기본 레이어에 한 번 그린다.
- **서브플롯 키** `subplots`는 같은 문서에 그리는 차트 배열이며 비어 있으면 생략한다. 각 항목은 `{ "config": Config, "series": ["id", ...], "link_x": "Parent", "link_y": { "Subplot": 0 }, "marker": { ... } }` 형태로, `config`는 자기 `chart_area`(부모와 같은 표면 좌표)와 축 4개, 제목, 범례, `overlays`를 가진 완전한 차트다(그 안의 `subplots`는 비어 있어야 하고 `annotations`는 기본값이어야 한다). `series`는 비어 있으면, `link_x` / `link_y` / `marker`는 `null`이면 생략한다. 링크가 없으면 축은 그 차트 자신의 것이고, 링크가 있으면 `bottom_x` / `left_y`의 범위·스케일·방향·눈금 간격이 대상(`"Parent"` 또는 더 앞 번호의 `{ "Subplot": j }`)을 따른다. 한 시리즈 id는 서브플롯 하나에만 적을 수 있고, 부모의 오버레이에 적은 id는 서브플롯에 적을 수 없다. 스트리밍 소스 시리즈는 서브플롯에 넣을 수 없다. 문서 출력과 캔버스는 모든 차트 영역의 합집합을 덮는다. `chart_area`는 문서 어디에나 둘 수 있다(#205). 다른 차트의 플롯 안에 두면 인셋이 되어 그 차트 위에 그려지고, 패널이 겹친 자리에서는 위에 그려진 패널이 포인터를 받는다. `marker`(#205)는 인셋이 확대하는 창을 부모에 표시한다. `{ "window": [[x0, x1], [y0, y1]], "line": { "color": { ... }, "width": 1.0, ... }, "connectors": true }` 형태이고 모든 키에 기본값이 있어 `{}`만으로 켠다. `window`를 생략하면 인셋의 축에서 유도하고, `line`은 주석 선 스타일, `connectors`는 창 모서리에서 인셋 플롯으로 가는 연결선을 그릴지다. figgy-model 0.12.1 이하는 `marker`를 무시한다. `anchor`(#392)는 인셋이 부모 플롯 안에 놓인 자리 `{ "parent": "Parent", "frame": [[left, right], [top, bottom]] }`이며, `frame`은 부모 데이터 영역에 대한 비율이고 `parent`는 `"Parent"` 또는 `{ "Subplot": j }`다. 키가 있으면 이 값이 배치를 정하고, 부모 플롯이 움직일 때마다 `chart_area`를 여기서 다시 정한다. 없으면(기본값, 생략) `chart_area`가 배치를 정한다. 부모 플롯을 처음 움직이는 호출이 `anchor`를 쓰므로, 이 키가 없는 인셋도 그때 키가 생긴다. 필드 의미는 [설정 레퍼런스](../renderer/CONFIG.md#subplot-configsubplots-1)에 있다. `text_scale`(#292)은 `"Auto"`(기본값, 생략) 또는 `"Fixed"`다. `"Auto"`이면 서브플롯의 글자(차트 제목, 축 제목, 눈금 라벨, 범례, 색상 막대 라벨과 제목, 범주 묶음 머리글, 값 라벨)를 저장된 크기에 배율을 곱해 그린다. 배율은 셀 너비 / 부모 차트 너비와 셀 높이 / 부모 차트 높이 가운데 작은 값의 세제곱근을 0.5~1로 제한한 값이며, 그릴 때마다 `chart_area`에서 계산하고 문서에는 쓰지 않는다. `"Fixed"`이면 저장된 크기 그대로 그린다. 이 키가 없는 문서는 `"Auto"`로 읽히고 다시 저장해도 키가 생기지 않는다. figgy-model 0.12.1 이하는 `text_scale`을 무시하고 저장된 크기로 그린다. `dock`(#647)은 서브플롯을 다른 패널의 플롯 한쪽 변에 붙은 주석 트랙으로 만든다. `{ "parent": "Parent", "side": "Left", "gap": 4.0, "thickness": 24.0 }` 형태이며 `parent`는 `"Parent"` 또는 더 앞 번호의 `{ "Subplot": j }`, `side`는 `"Left"` / `"Right"` / `"Top"` / `"Bottom"`(극좌표 부모와 극좌표 트랙이면 고리 `"Outer"` / `"Inner"`, #666), `gap`(기본값 0, 0이면 생략)과 `thickness`(8 이상)는 논리 픽셀이다. `Left`·`Right`이면 `link_y`, `Top`·`Bottom`·`Outer`·`Inner`이면 `link_x`가 같은 `parent`를 가리켜야 하고 `anchor`는 없어야 한다. 키가 있으면 트랙의 `chart_area`는 부모 플롯에서 다시 정하며, 같은 변의 트랙은 서브플롯 순서대로 바깥쪽으로 쌓인다. 없으면(기본값, 생략) 지금까지와 같다. 이 키가 없는 문서는 그대로 읽히고 다시 저장해도 키가 생기지 않는다.
- **오프셋 스펙트럼 키** `line_offsets`는 `None`이면 생략한다. `{ "line_offsets": { "series": ["T300", "T325"], "step_y": 0.5, "step_x": 6.0 } }`가 전체 형태이며 `step_x`는 `0.0`이면 생략한다(빠진 키는 기본값 `0.0`과 빈 목록으로 읽는다). `series`에 적은 순서가 쌓는 순서이고, `k`번째 시리즈는 y로 `k * step_y`, x로 `k * step_x`만큼 밀려 그려진다. 간격은 데이터 단위이며 로그 축에서는 데케이드 단위다. 선 종류(`Line`, `ScatterLine`, `LineScatterErrorbarX/Y/XY`) 시리즈만, id마다 한 번씩 개수 제한 없이 적을 수 있고, 기본 레이어나 오버레이의 시리즈여야 한다. 서브플롯은 자기 `config` 안에 따로 `line_offsets`를 둔다. 모르는 id, 다른 종류의 시리즈, 유한하지 않은 간격, 극좌표 차트, 구성원과 다른 시리즈를 잇는 `ToSeries` 채우기, 스트리밍 소스 시리즈는 `setConfig` / `setSeries`가 오류로 거부한다. 밀린 양은 그릴 때만 적용하므로 `pickPoint` / `pickData`, `selectionDetails`, `stepSelection`은 컬럼에 든 원래 값과 인덱스를 보고하고, `autoFitAll`은 밀린 위치까지 범위에 넣는다. 필드 의미는 [설정 레퍼런스](../renderer/CONFIG.md#lineoffsets-configline_offsets-1)에 있다.

다음 직렬화 예에서는 선택 키 20개를 생략했다. `series.source_id`, 선 스타일의 선택 키 3개(`fill` / `fill_color` / `interpolation`), 스타일 매핑 키 6개, 연속 값 매핑 키 2개(`point_color_map` / `point_size_map`), 개별 스타일 키 7개, `picked_point.source_id`가 해당한다.

<!-- schema-sync: name=option-omissions -->
```json
{
  "series": {
    "series_id": "no-source",
    "label": null,
    "x_column": "x",
    "y_column": "y",
    "render_type": {
      "Line": {
        "line": {
          "line_style": "Solid",
          "line_color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "line_width": 1.0
        }
      }
    }
  },
  "scatter_style": {
    "point_color": {
      "r": 0.0,
      "g": 0.0,
      "b": 0.0,
      "a": 1.0
    },
    "point_shape": "CircleFilled",
    "point_size": 4.0
  },
  "errorbar_style": {
    "error_bar_color": {
      "r": 0.0,
      "g": 0.0,
      "b": 0.0,
      "a": 1.0
    },
    "error_bar_width": 1.0,
    "error_bar_cap_size": 3.0,
    "cap_width": 1.0
  },
  "scatter_point_style": {},
  "errorbar_point_style": {},
  "picked_point": {
    "series_id": "no-source",
    "point_index": 7
  }
}
```

## enum 허용값

| enum | 값 |
|---|---|
| `scale` (AxisScale) | `"Linear"` `"Logarithmic"` `{ "Probability": "Normal" }` `{ "Probability": "Weibull" }` `{ "Probability": "Logistic" }` (#209, 범위는 `(0, 1)` 안의 확률) `"WebMercator"` (#699, 데카르트 차트의 y축만, 범위는 ±85.0511287798 안의 도 단위 위도) |
| `log_ticks` (LogTickPolicy) | `"Decades"` `"Adaptive"` |
| `log_base` (LogBase) | `"Ten"` (기본값, 생략) `"Two"` `"E"` (#820) |
| `breaks.style` (AxisBreakStyle) | `"Continuous"` `"Panels"` |
| `breaks.mark` (BreakMark) | `"None"` `{ "Slash": { "size": 6.0, "width": 1.0 } }` `{ "Slash": { "size": 6.0, "color": { ... }, "width": 1.0 } }` |
| `breaks.ranges[].interval_after` (number) | 자른 구간 위쪽 조각의 주 눈금 간격, 표시 단위, 선형 축 전용: 다른 축에서는 `BreakIntervalScale` 오류 (생략 = 축의 눈금 계획, #831) |
| `breaks.ranges[].minor_count_after` (number) | 자른 구간 위쪽 조각의 주 눈금 사이 보조 눈금 수, 0이면 없음. 로그 축에서는 0이면 끄고 그 밖의 값이면 자릿수 보조 눈금을 켬 (생략 = 축의 `minor_count`, #938) |
| `breaks.sizing` (PieceSizing) | `"by_value"` `"equal"` `{ "weights": [1.0, 9.0] }` (#205) |
| `tick` (TickVisibility) | `"None"` `"Outside"` `"Inside"` `"Both"` |
| `format` (LabelFormat) | `"Decimal"` `"Scientific"` `"Power"` `{ "Timestamp": { ... } }` `"Degrees"` `"Radians"` `"Percent"` `{ "Plain": {} }` `{ "Plain": { "decimals": 1, "trim_zeros": true } }` `{ "Auto": {} }` `{ "Auto": { "uniform_decimals": false, "notation": "Scientific", "exponent_low": -5, "exponent_high": 6 } }` |
| `unit` (TimestampUnit) | `"Seconds"` `"Milliseconds"` `"Microseconds"` `"Nanoseconds"` |
| `timezone` (TimestampZone) | `"Utc"` `{ "FixedOffsetMinutes": 540 }` |
| `label` (TimestampLabelMode) | `"Auto"` `{ "Pattern": "%Y-%m-%d %H:%M:%S.%f" }` (`%b`: `Jan`…`Dec`, #357) `{ "Relative": { "origin": 1772409600, "prefix": "Week " } }` `{ "Custom": { "origin": 1772409600, "labels": ["Kickoff", "Sprint 1"] } }` (#357; both need `step`; `origin` is a whole timestamp in `unit`; a period past `labels` draws no label) |
| `step` (CalendarStep, #357, 생략하면 없음) | `"Day"` `{ "Week": { "start": "Monday" } }` `"Month"` `"Quarter"` `"Year"` |
| `period_labels` (bool, #357, `false`이면 생략) | `true`: 라벨을 기간 가운데에 둔다(`step` 필요) |
| `fractional` (FractionalSecondDigits) | `"Auto"` `{ "Fixed": 3 }` |
| `tick_policy` (TimestampTickPolicy) | `"AutoCalendar"` `"NumericSpacing"` |
| `interpolation` (LineInterpolation) | `"Linear"` `"StepPre"` `"StepPost"` `"StepMid"` |
| `fill` (LineFill, 태그) | `"ToBaseline"` (`f64`) / `"ToSeries"` (`series_id` 문자열) |
| `line_style` (LineStylePreset) | `"Solid"` `"Dash"` `"Dot"` `"DashDot"` `"DashDotDot"` `"ShortDash"` `"ShortDot"` `"ShortDashDot"` `"LongDash"` `"LongDashDot"` `"LongDashDotDot"` |
| `corner` (LegendCorner) | `"TopLeft"` `"TopRight"` `"BottomLeft"` `"BottomRight"` |
| `point_shape` (ScatterShape) | `"Circle"` `"Square"` `"Triangle"` `"Diamond"` `"Cross"` `"CircleFilled"` `"SquareFilled"` `"TriangleFilled"` `"DiamondFilled"` `"TriangleDown"` `"TriangleLeft"` `"TriangleRight"` `"Plus"` `"Pentagon"` `"Hexagon"` `"Octagon"` `"Star"` `"TriangleDownFilled"` `"TriangleLeftFilled"` `"TriangleRightFilled"` `"PlusFilled"` `"CrossFilled"` `"PentagonFilled"` `"HexagonFilled"` `"OctagonFilled"` `"StarFilled"` `"Tick"` |
| `render_type` (DataRenderType, 태그) | `"Scatter"` `"Line"` `"ScatterLine"` `"ScatterErrorbarX"` `"ScatterErrorbarY"` `"ScatterErrorbarXY"` `"LineScatterErrorbarX"` `"LineScatterErrorbarY"` `"LineScatterErrorbarXY"` `"Histogram"` `"Heatmap"` `"Contour"` `"HeatmapContour"` `"Vector"` `"CategoryBars"` `"BoxPlot"` `"RangeBars"` `"RangeLinks"` `"Radar"` `"Ternary"` `"Streamlines"` `"RgbImage"` `"ChannelImage"` `"Parallel"` `"EnergyLevels"` `"TriMesh"` `"Feynman"` `"MonotonicLine"` `"Molecule"` `"Cartoon"` `"Tree"` `"TileMatrix"` `"Ribbon"` `"Polygons"` `"Fish"` `"Edges"` |
| `err_x` / `err_y` (ErrorRef, 태그) | `"Symmetric"` (`{column}`) / `"Asymmetric"` (`{lower, upper}`) |
| `side` (Side) | `"Top"` `"Bottom"` `"Left"` `"Right"` |
| `align` (BarAlign, 색상 막대) | `"Start"` `"Center"` `"End"` |
| `align` (TextAlign, RichText) | `"Left"` `"Center"` `"Right"` |
| `colormap` (ColorMap) | `"Viridis"` `"Magma"` `"Turbo"` `"GrayScale"` `"RdBu"` `{ "Custom": { "stops": [Color, …] } }` |
| `orientation` (BarOrientation) | `"Vertical"` `"Horizontal"` |
| `orientation` (MatrixOrientation) | `"ColumnsAreX"` `"ColumnsAreY"` |
| `grid_layout` (GridLayout) | `"Edges"` `"Centers"` `"Hexagonal"` |
| `projection` (FieldProjection, `Heatmap`) | `"Grid"` (기본, 생략) `"Diagonal"` |
| `mode` (FillMode) | `"Continuous"` `"Bands"` |
| `shading` (Shading) | `"Flat"` `"Interpolated"` |
| `mode` (DrawStyle, 내부 태그) | `"precise"` `"sketch"` `"milkyway"` `"constellation"` |
| `scale` (SizeScale, 점 크기 매핑) | `"Area"` `"Radius"` |
| `scale` (VectorScale, 태그) | `{ "Pixels": { "px_per_unit": … } }` `{ "Data": { "factor": … } }` |
| `pivot` (VectorPivot) | `"Tail"` `"Middle"` `"Tip"` |
| `angle_unit` (AngleUnit) | `"Degrees"` `"Radians"` |
| `interpolation` (PolarInterpolation, 극좌표) | `"Chord"` `{ "Arc": { "pieces": 8 } }` |
| `active_layer` (LayerRef) | `"Base"` `{ "Overlay": 0 }` `"Annotations"` `{ "Subplot": 0 }` `{ "SubplotOverlay": [0, 0] }` |
| `link_x` / `link_y` (CellRef) | `"Parent"` `{ "Subplot": 0 }` |
| `axis` (AnnotationAxis, 주석) | `"X"` `"Y"` |

<a id="timestamp-label-format"></a>

### 시간 라벨 형식

시간 표시는 별도 축 스케일이 아니라 `LabelFormat`으로 설정한다. 좌표는 숫자로 유지하며 달력 기준 눈금은 선형축에서만 사용한다.

시간 라벨의 기본 설정은 다음과 같다.

```text
{
  "Timestamp": {
    "unit": "Seconds",
    "timezone": "Utc",
    "label": "Auto",
    "fractional": "Auto",
    "tick_policy": "AutoCalendar"
  }
}
```

JavaScript 타임스탬프에는 `"unit": "Milliseconds"`를 사용한다. 한국 시간처럼 고정 시차를 적용하려면 `"timezone": { "FixedOffsetMinutes": 540 }`을 지정한다.
사용자 지정 형식은 `"label": { "Pattern": "%Y-%m-%d %H:%M:%S.%f" }`처럼 쓴다. `%Y`, `%m`, `%d`, `%H`, `%M`, `%S`, `%f`, `%%`를 지원한다.
`AutoCalendar`는 라벨 너비를 측정하고 겹치지 않도록 달력상의 눈금 간격을 늘린다. `Pattern` 라벨이면 패턴이 출력하는 가장 작은 필드(`%f` 초 미만, `%S` 초, `%M` 분, `%H` 시, `%d` 일, `%m`·`%b` 월, `%Y` 연)보다 촘촘한 간격을 고르지 않으므로 `%Y-%m`은 같은 월 라벨을 되풀이하지 않는다(#411). 그 간격으로 눈금 하나도 들지 않는 짧은 범위나 필드가 없는 패턴은 이전과 같이 고른다.

시간 관련 열거형 5개의 값 12가지는 다음과 같이 직렬화한다.

<!-- schema-sync: name=timestamp-variants -->
```json
{
  "unit": [
    "Seconds",
    "Milliseconds",
    "Microseconds",
    "Nanoseconds"
  ],
  "timezone": [
    "Utc",
    {
      "FixedOffsetMinutes": 540
    }
  ],
  "label": [
    "Auto",
    {
      "Pattern": "%Y-%m-%d %H:%M:%S.%f"
    }
  ],
  "fractional": [
    "Auto",
    {
      "Fixed": 3
    }
  ],
  "tick_policy": [
    "AutoCalendar",
    "NumericSpacing"
  ]
}
```

큰 Unix 시간 값은 `registerColumnF64(id, Float64Array)`로 등록하고 `updateRegisterColumnF64(id, Float64Array)`로 교체한다. GPU에 `(hi: f32, lo: f32)` 쌍으로 저장하므로 f32 하나로 표현할 수 없는 작은 시간 차이를 보존한다. 일반 좌표나 기준 시각을 뺀 상대 시간에는 `registerColumnF32` / `updateRegisterColumnF32`를 사용할 수 있다.
등록은 이미 있는 ID를 거부하고 교체는 없는 ID를 거부한다. 유효한 교체 요청은 항상 업로드한다. `setSeries`는 등록된 컬럼을 지정할 뿐 데이터를 업로드하지 않는다.

[시간축 데모](timestamp-demo.html)에서 Float64Array 업로드, 시간 라벨, 자동 달력 눈금과 차트 너비·출력 배율 변경을 확인할 수 있다.

<a id="편집-시-의미-결합-주의"></a>

## 설정을 함께 바꿔야 하는 경우와 편집 규칙

정확하게 편집하려면 `getConfig()` 결과에서 바꿀 필드만 고친 뒤 전체 설정을 `setConfig()`로 전달한다. `setConfig()`는 일부 필드가 아니라 전체 설정을 교체한다. 예를 들어 축의 `min` / `max`만 바꾸면 현재 눈금 간격, 보조 눈금 수, 라벨 형식은 바뀌지 않는다. 축은 서로 독립이므로 짝을 이루는 두 축은 같은 범위를 써야 할 때만 함께 고친다. `autoFitX`, `autoFitAll`, `setTitle` 같은 편의 함수는 눈금이나 제목 배치도 함께 조정할 수 있다. `autoFitAll`은 활성 레이어(`active_layer`)의 축만 맞춘다. 자세한 규칙은 [설정 직접 편집과 편의 함수](https://github.com/shim9610/figgy/blob/master/crates/renderer/API.md#direct-ssot-edits-and-convenience-helpers)와 [WASM 편집 흐름](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md)을 참고한다.

- `scale`을 바꾸면 `major_spacing`의 단위도 달라진다. `Linear`는 데이터 단위이고 `Logarithmic`은 10배 간격인 decade 단위다. 예를 들어 로그축에서 `1.0`은 값이 10배 커질 때마다 주 눈금을 놓으며, 범위가 10배 간격보다 좁으면 주 눈금이 없을 수도 있다. 확률 축(`{ "Probability": ... }`)은 범위로 눈금을 정하므로 `major_spacing`을 읽지 않는다.
- 로그축의 `min` / `max`에는 양수를 지정한다.
- 로그축의 주 눈금은 축의 `log_ticks`가 정한다(#42). 기본값 `"Decades"`는 JSON에 쓰지 않으며, `major_spacing` decade마다 주 눈금을 놓는다. `"Adaptive"`는 `major_spacing`을 무시하고 범위만 보고 주 눈금을 고른다. 범위가 6 decade보다 넓으면 n decade마다 놓고, 그보다 좁으면 10^k, 1·2·5 × 10^k, 1~9 × 10^k 가운데 범위 안에 주 눈금이 4개 이상 들어가는 첫 단계를 쓴다. 1~9 × 10^k로도 4개가 되지 않으면 1~9 × 10^k를 그대로 쓴다. 보조 눈금은 2~9 × 10^k 가운데 주 눈금이 아닌 값이다. 라벨이 서로 겹치면 1~9 → 1·2·5 → 10^k 순서로 라벨을 줄이되, 라벨이 2개 미만이 되는 단계로는 내려가지 않는다. 그래도 겹치면 남은 라벨을 2개, 5개, 10개마다 하나씩 남긴다. 선형축과 범주형 축은 이 값을 무시한다. 범위를 다시 맞추는 편의 함수(`auto_fit_*`)는 이 값을 바꾸지 않으므로, 확대·축소한 뒤에도 새 범위에 맞게 눈금을 다시 고른다. 연결된 서브플롯 축은 대상 축의 값을 따르고, 색상 막대 축은 `setColorbarAxis`로도 바꿀 수 있다. figgy-model 0.12.1 이하는 이 키를 무시한다.
- 축 `label_style`의 `clearance`(#272)는 눈금 라벨이 부딪힐 때 비켜 줄지 정한다. 기본값 `"Auto"`는 JSON에 쓰지 않으며, 라벨 상자가 그 축의 끊김 표시 사선이나 두 축이 만나는 모서리에서 건너편 축의 라벨과 가로·세로 모두 시각적 간격(기본 눈금 라벨 글꼴 18 px인 두 라벨 사이에서 합계 2 px. 각 상자가 자기 글꼴 크기에 비례한 절반씩을 맡으므로 `a` px 라벨과 `b` px 라벨 사이는 `(a + b) / 18` px이고, 화면·내보내기 배율에 맞춰 커진다)보다 가까워지면 그 라벨을 뺀다. 그래서 18 px에서 1 px 떨어진 상자는 빼고, 간격 이상 떨어져 따로 보이는 라벨은 그대로 둔다. 축에는 라벨을 두 개 이상 남긴다. 모서리에서는 한 축만 비켜 준다(y축은 x축에, x축은 범주형 y축에만, 3D 차트의 z축 `right_y`는 바닥 축 라벨에). 그 모서리에서는 비켜 주는 축의 설정만 따른다. `"Keep"`은 그 축의 라벨을 하나도 빼지 않는다. figgy-model 0.12.1 이하는 이 키를 무시한다.
- 축 `label_style`의 `angle_degrees`와 `title_option`의 `angle_degrees`(#819)는 눈금 라벨과 축 제목을 시계 방향으로 돌리는 각도(도)이며 `-90..=90`이다. `null`이면 생략하고, 라벨은 수평, 제목은 그 쪽의 기본 각도(x축 0, 왼쪽 -90, 오른쪽 90)를 쓴다. 돌린 눈금 라벨은 눈금에 가까운 끝을 축으로 돌고(x축 아래에서 `-45`는 왼쪽 아래에서 눈금으로 올라간다), 축 제목은 자기 중심을 축으로 돈다. 여백 맞춤·히트·선택·드래그는 돌린 상자를 쓰고, SVG·PDF는 회전 변환으로 쓴다. 직교 차트의 축에서만 그리며(색 막대는 눈금 라벨만), 극좌표·삼각·3D·평행 좌표 차트와 색 막대 제목의 각도는 `TextAngleChart`로 거부한다. 범위를 벗어난 값은 `TextAngle`로 거부한다. 텍스트 주석 `Text`의 `angle_degrees`는 상자와 글자를 기준점(`align`이 가리키는 점)을 축으로 돌린다.
- 축의 `unit`(#273)은 축이 값을 찍는 단위다. 예: `"unit": { "scale": 0.000152587890625, "offset": 0 }`(16비트 ADC 카운트를 볼트로), `"unit": { "scale": 1, "offset": -273.15 }`(켈빈을 섭씨로). 키가 없으면(기본값) 데이터 값을 찍으며 `getConfig`도 이 키를 쓰지 않는다. 라벨은 `scale * value + offset`을 찍고, 눈금은 표시 단위로 고르므로 라벨이 딱 떨어지는 수이며, 각 눈금은 `(shown - offset) / scale` 위치에 놓인다. `major_spacing`은 표시 단위로 읽는다. `min`·`max`, 데이터, `breaks`, `cross_at`, 주석, 피킹 결과는 데이터 단위 그대로다. `scale`은 유한하고 0이 아니어야 하며(음수이면 축을 따라 값이 줄어든다) `offset`은 유한해야 한다. 로그축은 `offset` 0과 양수 `scale`만 받고, 확률 축, `Timestamp` 라벨 축, 범주형 축은 이 키를 거부한다. 연결된 서브플롯 축은 눈금 간격과 함께 대상 축의 값을 따른다. figgy-model 0.12.1 이하는 이 키를 무시한다.
- 축의 `breaks`는 축에서 잘라낼 구간이다(#200). 키가 없으면(기본값) 축을 자르지 않으며, `getConfig`도 이 키를 쓰지 않는다. 예: `"breaks": { "ranges": [{ "from": 15, "to": 85 }], "style": "Panels", "gap_px": 16 }`. 빠진 키는 기본값(`"style": "Continuous"`, `"gap_px": 8`, 축선 색의 6 px 빗금, 조각 테두리 `"frame_each_panel": true`)을 쓴다. 빗금의 `color`를 생략하면 축선 색으로 그린다. `ranges`는 데이터 단위로 정렬되어 겹치지 않아야 하고 최대 3개이며, `gap_px`는 빈칸 폭을 논리 픽셀로 나타내며 0~200이다(#249). 그래서 가로 빈칸과 세로 빈칸이 같은 폭으로 그려지고, 두 축이 모두 잘리면 빈칸이 십자 모양으로 만난다. `bottom_x`, `left_y`, 오버레이의 `y_axis`에만 지정할 수 있고, `top_x`·`right_y`는 짝이 되는 축의 구간을 같은 비율 위치로 따라 그린다. 극좌표·삼각좌표·3D·평행 좌표 차트와 색상 막대 축, 스트리밍 소스는 이 키를 거부한다. 빈칸 안에는 데이터·강조·주석을 그리지 않고, 빈칸을 가리킨 피킹은 아무것도 반환하지 않는다. figgy-model 0.12.1 이하는 이 키를 무시한다. `sizing`(#205)은 조각들이 축 길이를 나누는 방식이다. `"by_value"`(기본값, 생략)는 폭에 비례, `"equal"`은 같은 길이, `{ "weights": [1, 9] }`는 조각마다 하나씩(잘라낸 구간 수보다 하나 많게) 준 양수 가중치에 비례한다. `"equal"`과 `"weights"`에서는 조각마다 배율과 눈금 간격이 따로이며, `"style": "Panels"`와 함께 쓰면 거부한다. 구간에 `interval_after`(#831)를 적으면 그 구간 위쪽(값이 큰 쪽) 조각이 이 간격으로 눈금을 찍는다. 어느 구간이든 이 키가 있으면 조각마다 눈금을 따로 정한다. 가장 낮은 조각은 축의 `major_spacing`을, 간격이 없는 다른 조각은 자기 범위에 맞는 간격을 쓴다. 찍을 수 없는 간격(유한하지 않거나 0 이하이거나 눈금이 너무 많음)도 같은 방식으로 대신한다.
- 범주의 `rich_label`(#203)은 일반 `label` 대신 그리는 서식 있는 텍스트다. 키가 없으면 `label`을 그린다. 예: `{ "id": "3P*", "label": "3P*", "rich_label": { "segments": [...], ... } }`(TeX 수식으로 만든 항 기호 등).
- 축의 `category_bands`(#357)는 범주형 `bottom_x`·`left_y`의 범주 하나 건너 하나(둘째 범주부터: 1, 3, 5, …)의 칸 뒤에 플롯을 가로지르는 띠를 그린다. 예: `"category_bands": { "fill": { "r": 0.97, "g": 0.97, "b": 0.98, "a": 1.0 }, "every": "Alternate" }`. 격자와 데이터 아래에 그리고, 범주 개수 상한은 없다. `fill`의 각 채널은 0~1이어야 한다(`category_bands_fill`). 수치 축과 `top_x`·`right_y`에서는 아무것도 그리지 않는다. 키가 없으면(기본값, 생략) 띠가 없다.
- 축의 `extra_ticks`(#772)는 지정한 값의 눈금 목록이다. 예: `"extra_ticks": [{ "value": -10, "text": <RichText> }, { "value": 7.3, "grid": false }]`. `text`가 없으면 축 형식으로 값을 쓰고, 빈 텍스트면 그 라벨을 숨긴다. `mark`·`grid`는 기본값 `true`이며 생략한다. 자동 눈금과 같은 값이면 그 눈금을 대신하고, 지정 눈금의 라벨은 항상 남는다. 선형·로그 축만 받으며 범주형·유전체·확률·웹 메르카토르·타임스탬프 축과 컬러바는 거부한다(`extra_ticks_axis`). 비어 있으면 생략한다.
- 축의 `genomic`(#645)은 유전체 좌표축이다. 형식과 의미는 [Genomic axes](#genomic-axes-genomic)에 있다. 키가 없으면 일반 축이다.
- 축의 `tick_place`·`label_place`(값 `"Edge"`, `"Line"`), `title_place`(`"Edge"`, `"End"`), `crossing_label`(`"Omit"`, `"Keep"`)(#797)은 `cross_at`이 옮긴 축선을 눈금, 라벨, 제목이 따라가게 한다. 예: `"bottom_x": { "cross_at": 0, "tick_place": "Line", "label_place": "Line", "title_place": "End" }`. `"Line"`이면 눈금이나 라벨이 옮긴 축선 바깥쪽에 서고, `"End"`이면 제목이 축선의 먼 끝에 회전 없이 선다. 다른 축의 옮긴 축선이 지나가는 라벨은 빠지며, `crossing_label: "Keep"`이면 그 축선 너머 낮은 쪽에 그린다(두 축 모두 `"Keep"`이면 x축 라벨 하나). 여백은 그대로라 데이터 영역은 움직이지 않는다. 기본값(`"Edge"`, `"Omit"`)은 생략하며 `getConfig`도 쓰지 않는다.
- 축의 `category_groups`(#203)는 범주형 `bottom_x`·`top_x`의 이웃한 범주 묶음에 다는 그룹 머리글이다. 예: `"category_groups": { "groups": [{ "label": { ... }, "first": "1S", "last": "1F*", "bracket": true }] }`. `first`·`last`는 그 축의 범주 id여야 하고, 묶음은 축 순서대로 겹치지 않아야 하며 개수 상한은 없다. `offset`(생략하면 `[0, 0]`)은 머리글을 드래그한 거리다. 수치 축과 y축은 이 키를 거부한다.
- 축의 `category_window`(#205)는 범주형 축이 보여 주는 칸의 범위 `[from, to]`다(범주 `i`의 칸은 `i - 0.5..i + 0.5`). 키가 없으면 모든 칸을 보여 주고, 그때 `getConfig`도 이 키를 쓰지 않는다. `set_x_range` / `set_y_range`와 뷰 상태는 범주형 축에서 `min` / `max` 대신 이 값을 쓰며, `auto_fit_*`은 범주형 축을 바꾸지 않는다. 수치 축에서는 무시한다. 라벨이 겹치는 범주형 축은 라벨을 숨기지 않고 여러 줄로 엇갈려 그린다(#205).
- 차트의 `plot_background`(#203)는 데이터 영역과 격자 아래를 채우는 색이다. 키가 없으면 투명하다. 부모 데이터 영역 안에 놓는 인셋 서브플롯에 지정해 부모의 격자와 데이터가 비치지 않게 한다.
- 차트의 `clip_markers`(#895)를 `false`로 두면 중심이 축 범위 안에 있는 마커를 데이터 영역 밖으로 나간 부분까지 통째로 그린다. 축 끝의 점이 반이나 4분의 1로 잘리지 않는다. 중심이 범위 밖인 마커는 그리지 않고, 선·채움·오차 막대·값 라벨은 계속 자른다. 끊긴 축에서는 조각마다 같은 규칙을 쓴다. 픽과 PNG·SVG·PDF 출력도 그림을 따른다. 키가 없거나 `true`이면 지금처럼 자르며 `getConfig`도 키를 쓰지 않는다. 직교 차트만 받고 다른 좌표계는 `WholeMarkersChart`, 스트리밍 시리즈는 `StreamedWholeMarkers`로 거부한다.
- 차트의 `background`(#265)는 차트 영역 전체를 다른 모든 것 아래에서 채우는 색이다. 키가 없으면 투명해서 페이지나 내보내기의 배경색(`clear`)이 비친다. 서브플롯은 자기 설정의 `background`로 자기 차트 영역을 채우고, 오버레이 레이어는 채우지 않는다. Milkyway 스타일에서는 우주 배경이 이 자리를 대신한다. 웹에서는 `setBackground(color)`(색 JSON 또는 `null`)로도 바꿀 수 있다.
- `out_margin`은 배치에 필요한 여백이다. 너무 줄이면 라벨이나 제목이 잘릴 수 있다. 독립 함수 `autoLayout(config)`는 라벨과 제목이 겹치지 않도록 `out_margin`, 축 제목의 `offset_y`, `label_style.format`을 고친 설정 객체를 반환한다(#44). 범위와 시리즈는 바꾸지 않으며, 결과는 `setConfig()`로 적용한다.
- `line_offset`은 데이터 영역을 유지한 채 축만 이동시킨다. 전체 배치에는 영향을 주지 않는다.
- `inverted`는 화면상의 축 방향을 뒤집는다. 눈금·격자·데이터·피킹은 같은 변환을 적용하며 `min` / `max`는 데이터 좌표 기준을 유지한다.
- `pickPoint`는 그려진 잉크로 판정한다([#381](https://github.com/shim9610/figgy/issues/381)). 커서에서 `max_distance_px` 캔버스 픽셀 안에 잉크가 있으면 적중이고, 가장 가까운 잉크 텍셀을 그린 맨 위 시리즈가 답을 정한다(거리가 같으면 활성 레이어, 그다음 나중에 그린 패널과 시리즈). 그 시리즈가 점 데이터 시리즈(선, 산점, 벡터, 삼각 영역, 박스플롯 점)면 커서에 가장 가까운 그 시리즈의 데이터를 돌려준다. 선을 누르든 점 기호를 누르든 같은 규칙이며, 선의 채움은 선의 일부다. 막대·구간·셀·박스 같은 몸체 시리즈가 잉크를 가졌으면 `pickPoint`는 점 적중이 없고(`pickData`가 그 typed 적중을 돌려준다), 사거리 안에 잉크가 없으면 빗나감이다. 스타일은 판정 거리에 쓰지 않으며, 사거리는 잉크까지의 거리이고 돌려주는 `distance_px`는 데이터까지의 거리다. 웹 래퍼의 반환형은 `Promise<{ source_id: string | null, series_id: string | null, point_index: number | null, distance_px: number | null, nearest } | null>`이다. `nearest`는 피킹할 수 있는 시리즈마다 커서에 가장 가까운 데이터 `{ layer, source_id, series_id, point_index, distance_px }`의 목록이다. 그려진 잉크가 `max_distance_px` 안에 없으면 점 필드는 `null`이고 `nearest`는 그대로 채운다(#381). 스트리밍 표시는 빗나가면 예전처럼 `null`이다. 저수준 `FiggyChart`는 같은 필드의 JSON 문자열 또는 (스트리밍 표시가 빗나가면) `undefined`를 Promise로 반환하고 래퍼가 이를 객체 또는 `null`로 바꾼다. 결과는 요청한 시점의 데이터를 가리키므로, 기다리는 동안 차트나 컬럼이 바뀌거나 렌더러가 해제돼도 다른 데이터를 가리키지 않는다. 좌표가 필요하면 `point_index`로 호스트의 원본 컬럼을 조회하거나, `pickData` 결과를 `setPickedData`로 `picked_data.refs`의 첫 항목에 넣은 뒤 `FiggyChart.selectionDetails()`로 읽는다.
- `pickData`는 점·선 외에 히스토그램 구간·히트맵 셀·등고선 레벨을 같은 GPU 요청으로 선택한다. 래퍼는 `kind`가 `"point" | "histogram_bin" | "matrix_cell" | "contour_level"`인 객체 또는 `null`을 반환한다. 구간은 `bin_index`, 셀은 X·Y축 기준 `x_index` / `y_index`, 등고선은 `level_index`와 선택 지점이 속한 표본 셀의 `x_index` / `y_index`를 제공한다. `HeatmapContour`에서 선과 셀이 겹치면 나중에 그리는 등고선이 우선하며 시리즈 간 동률은 그리기 순서로 정한다. 선택 결과는 화면에 그려진 위치와 일치한다. 결과에는 `source_id`(없으면 `null`)와 `distance_px`도 들어 있다.
- `chart_area`는 저장과 출력에 사용하는 문서 영역이다. 서브플롯이 있으면 문서 영역은 `chart_area`와 모든 서브플롯 `config.chart_area`의 합집합(Rust의 `Config::document_area()`)이며, `exportPng`는 이 영역을 그린다. 웹의 `resize(w, h)`는 캔버스만 바꾸며 문서 영역을 같은 가로세로 비율로 맞추고 남는 공간에 여백을 둔다. 브라우저 창 크기 변경은 `chart_area` 편집과 구분한다.
- `setSeries` / `applyColorCycle`은 자동 범례에서 인식할 수 있는 기호 부분만 갱신한다. `\t` 앞의 고정 너비 영역이 기호이며, 뒤의 사용자 텍스트는 보존한다. 항목은 기호의 `series_id`로 시리즈와 짝지으므로 순서나 라벨 없는 시리즈에 영향받지 않는다. 선 색뿐 아니라 `line_style`의 점선·도트 패턴과 `fill`의 채움색 띠(`rule_band`)도 반영한다.
- `setSeriesLabel(id, label)`은 해당 범례의 텍스트만 바꾼다. 빈 문자열이면 해당 행을 제거한다. `setConfig`로 직접 편집한 `legend.content`는 이후 시리즈 변경으로 전체를 다시 쓰지 않는다.
- 전체 범례를 `SeriesConfig.label`에서 다시 만들 때는 `resetLegendFromSeriesLabels()`를 호출한다. `SeriesConfig.label`에 저장한 일반 문자열 라벨은 리치 텍스트 라벨이 없는 시리즈에서만 대체값으로 사용한다.
- `size_legend`(#798)는 마커 크기 범례다. 예: `"size_legend": { "series_id": "bubbles", "title": <RichText>, "count": 3, "direction": "Vertical", "corner": "BottomRight" }`. 시리즈 `series_id`의 `point_size_map`이 값마다 주는 반지름으로 견본 마커를 그리며, 규칙은 시리즈에서 매번 읽으므로 범례에 따로 저장하지 않는다. `values`(숫자 배열)를 주면 그 값을 그대로 그리고, 없으면 규칙의 범위 안에서 둥근 값 `count`개(2~5, 기본 3)를 고른다. `color`가 없으면 시리즈의 점 색을 쓴다. `series_id` 말고는 모두 기본값으로 읽는다. 크기 범례가 없으면 키를 쓰지 않는다. `hitTest`는 `size_legend`(상자)와 `size_legend_title`(제목)을 돌려주고, `onPress`와 `onMove`로 선택해 끌 수 있으며, `decorationBounds`도 이 두 id를 받는다. 서브플롯의 `config`에도 자기 크기 범례를 둘 수 있으며, 그 id는 `subplot_<i>:size_legend`, `subplot_<i>:size_legend_title`이다. 크기 범례가 있는 차트의 스트리밍 시리즈는 거부한다(`StreamedSizeLegend`).

<a id="picked_data--typed-data-selection-overlay-config-선택-키"></a>

## Layout state (`layout_state`)

`layout_state` (#357) says who owns the layout: the axis bands
(`out_margin`), the axis title offsets across them, the chart title band and
the legend clearance that `layout::auto_layout` writes.

The layout is fitted when the chart is created and when an edit call
changes what it holds; `frame()` and the exports draw the stored config as
it is and never fit it.

| Value | Meaning |
|---|---|
| `"fixed"` (default, key absent) | Drawn exactly as stored; never fitted on its own. Every document written before the key reads as `"fixed"`. A drag or resize of a decoration or of the plot area sets it. |
| `"fitted"` | The chart keeps the layout fitted to what it holds: a new `FiggyChart` starts with it, and `setConfig` (or another edit call) that keeps `"fitted"` fits the layout as part of the edit. To keep margins set by hand, send `"fixed"` with them. |

The categorical, box plot and radar documents (`setCategoricalDocument`,
`setBoxplotDocument`, `setRadarDocument`) take an optional
`"text_sizes": { "title": 28, "axis_title": 22, "tick_label": 18, "legend": 14 }`
(each 8 to 64 px). Without it every text is drawn at the document's
`font_size` and the title at 1.5 × it, as before; with it the converted chart
draws those sizes in a `"fitted"` layout, fitted when the document is set,
unless the document has an explicit `decorations.data_area`.

## Drag snapping (`snap_to_guides`)

`snap_to_guides` (#440) says whether a decoration or annotation drag snaps
to guides. The key is absent by default, and the drag snaps; `false` turns
snapping off. It changes no drawn or exported pixel. The guides and the
Alt / Option modifier (`setSnapModifier`) are in the
[WASM guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md#5-빌드-산출물cratesweb--pkg).
figgy-model 0.12.1 and earlier ignore the key.

드래그 스냅 키 `snap_to_guides`(#440)는 장식이나 주석을 끌 때 가이드에 붙일지 정한다. 기본값은 키 생략이며 붙는다. `false`이면 붙지 않는다. 그림과 출력 픽셀은 바뀌지 않는다. figgy-model 0.12.1 이하는 이 키를 무시한다.

## 데이터 종류별 선택 표시(`picked_data`)

`Config.picked_data`는 `pickData` 결과의 식별자만 보관한다. `setPickedData(picked)`는 이 필드만 교체하고 `null`이면 표시를 지운다. 차트의 선택은 이 필드 하나뿐이다.

```json
{
  "picked_data": {
    "visible": true,
    "refs": [
      { "kind": "point", "series_id": "points", "point_index": 4 },
      { "kind": "histogram_bin", "series_id": "hist", "bin_index": 2 },
      { "kind": "matrix_cell", "series_id": "heat", "x_index": 3, "y_index": 1 },
      {
        "kind": "contour_level",
        "series_id": "contour",
        "level_index": 5,
        "x_index": 3,
        "y_index": 1
      }
    ],
    "highlight_color": { "r": 1.0, "g": 0.84313726, "b": 0.0, "a": 1.0 },
    "outline_width_px": 2.0,
    "point_radius_extra_px": 3.0,
    "contour_width_extra_px": 2.0
  }
}
```

각 참조에 `source_id`를 넣으면 같은 `series_id`를 가진 서로 다른 데이터 출처를 구분할 수 있다. 모든 강조는 `highlight_color`로 그린다. 점은 고리를 `outline_width_px` 두께와 `point_radius_extra_px`만큼 커진 반지름으로, 히스토그램 막대와 행렬 셀은 `outline_width_px` 두께의 외곽선으로, 등고선은 `contour_width_extra_px`만큼 굵어진 선으로 표시한다. 축이나 데이터를 갱신해도 선택 표시가 데이터 위치를 따라가며, 범위를 벗어난 인덱스는 그리지 않는다.

`{ "kind": "value_label", "series_id": "north", "category_index": 1 }`은 범주형 막대·박스플롯·레이더 시리즈의 값 라벨
하나(`labels.text[category_index]`)를 가리킨다. 선택한 라벨은 라벨 테두리를 2 px 넓힌 선택 상자로
표시하며, `stepSelection`은 라벨을 옮기지 않는다.

`{ "kind": "mesh_triangle", "series_id": "pressure", "triangle_index": 17 }`은 [`TriMesh` 시리즈](#trimesh-render_type)의 삼각형 하나(삼각형 인덱스 열의 17번째 삼각형)를 가리킨다. `pickData` 결과에는 커서에 가장 가까운 꼭짓점 `vertex_index`도 들어 있지만, 이 값은 마우스를 올렸을 때의 답일 뿐 선택에는 저장하지 않는다. `stepSelection`은 `dx`로 삼각형을, `dy`로 메시 시리즈를 옮긴다.

<a id="resident-selection-details"></a>

### 상주 선택 값 조회와 키보드 이동

저수준 `FiggyChart.selectionDetails()`는 `Promise<string>`을 반환한다. 이 JSON 문자열을 파싱하면 `Config.picked_data.refs`의 첫 참조가 가리키는 값을 확인할 수 있다. 선택이 없거나 지원하지 않는 참조 종류(`contour_level`)이면 JSON 문자열 `"null"`을 반환한다. 시리즈나 컬럼이 없거나 표본 인덱스가 범위를 벗어나면 Promise를 거부한다. 이 메서드는 선택한 값만 읽어 오며 컬럼 전체를 읽지 않는다.

히스토그램 구간을 선택했을 때 파싱한 결과는 다음과 같다.

```json
{
  "identity": { "kind": "histogram_bin", "source_id": "samples", "series_id": "hist", "bin_index": 2 },
  "series_id": "hist",
  "index": 2,
  "bin_start": 1.0,
  "bin_end": 1.5,
  "value": 0.25,
  "orientation": "Vertical"
}
```

`identity`에 `source_id`가 없으면 그 키를 생략한다. `value`는 저장된 막대 높이이며 개수·가중치·밀도·계단 그래프 값 중 무엇이든 될 수 있다. 가로 히스토그램은 `"Horizontal"`을 반환하고 Y 컬럼을 구간 경계로 사용한다. 점 결과에는 `index`, `x`, `y`가 있고, 시리즈에 `point_color_map`이 있으면 `color_value`, `point_size_map`이 있으면 `size_value`가 더해진다. 두 값은 점의 색과 반지름을 정한 원래 값이다. 크기 매핑이 있는 점에는 `mapped_radius_px`와 `size_hidden`도 들어 있다([#312](https://github.com/shim9610/figgy/issues/312)). `mapped_radius_px`는 `PointSizeMap::radius_px`가 그 값에 주는 마커 반지름으로, 단위는 `point_size`와 같은 논리 픽셀이고 출력 배율을 곱하기 전 값이다. 값이 유한하지 않으면 `null`이다. `size_hidden`은 값이 유한하지 않아 그리기에서 그 마커를 빼면 `true`다. 행렬 결과에는 `x_index`, `y_index`, `x`, `y`, `value`가 있으며 `Edges` 격자에서는 셀 중심 좌표를 보고한다. 벡터 시리즈는 `u`와 `v`를 보고한다. 점 벡터는 점 결과에 `u` / `v`를 더하고, 3D 차트에서는 `z`와 `w`도 더하며, 격자 벡터는 `u` 격자 기준의 행렬 결과에서 `value` 대신 `u` / `v`를 쓴다. 벡터에 `color_map`이 있으면 `color_value`도 들어 있다. 모든 결과에는 `kind` 태그와 필드를 한 객체에 둔 `identity`와 `series_id`가 있다.

`FiggyChart.stepSelection(dx, dy)`는 동기 메서드이며 선택이 바뀌었는지를 반환한다. 세로 히스토그램에서는 `dx`가 구간을, `dy`가 방향이 같은 히스토그램 시리즈를 옮기고, 가로 히스토그램에서는 두 역할이 바뀐다. 구간 인덱스는 선택한 시리즈의 경계·값 개수가 허용하는 범위를 넘지 않는다. 점에서는 `dx`가 원본 인덱스를, `dy`가 점이나 선을 그리는 시리즈를 바꾼다. 점 벡터(`Points` 형식의 `Vector`)의 화살표도 산점도의 점처럼 시리즈의 점을 따라 옮긴다. 행렬 셀(격자 벡터의 셀 포함)에서는 `dx`가 X 인덱스를, `dy`가 Y 인덱스를 바꾼다. 등고선 참조는 옮기지 않는다. `selectionDetails()`와 `stepSelection()`은 `<figgy-chart>` 래퍼에는 없는 저수준 WASM 메서드이므로, 호스트는 `selectionDetails()`가 끝날 때까지 [비동기 호출 중 객체 접근 제한](../renderer/WASM.md#39-async-메서드와-객체-잠금-필독)의 `busy` 토큰을 유지해야 한다.

<a id="draw_style--렌더-스타일-config-선택-키"></a>

## 렌더링 스타일(`draw_style`)

`Config.draw_style`은 `crates/model/src/config.rs`의 `DrawStyle` 열거형이다. `"mode"`와 해당 스타일의 옵션을 같은 객체 안에 저장한다(internally tagged). 키를 생략하면 기본 정밀 모드인 `precise`다. 기본값을 직렬화할 때도 키를 생략하지만 `{ "mode": "precise" }`를 직접 지정해도 된다.
`{ "mode": "sketch" }`는 손그림 스타일을 켠다. 스타일은 차트 전체에 적용하며 시리즈마다 다르게 지정할 수 없다. `sketch`와 `milkyway`는 선·산점도·오차 막대 시리즈만 그리고, 히스토그램·히트맵·등고선·벡터 시리즈는 오류 없이 건너뛴다.

스케치 옵션에는 모두 기본값이 있어 필요한 항목만 지정할 수 있다. `"draw_style": { "mode": "sketch" }`만 넣으면 모든 옵션에 기본값을 사용한다.

| 필드 (`mode: "sketch"`) | 타입 | 기본값 | 의미 |
|---|---|---|---|
| `amplitude_px` | f32 | `1.5` | 선에 수직인 방향으로 흔들리는 폭(px) |
| `wavelength_px` | f32 | `60.0` | 선을 따라 한 번 굽이치는 간격(px) |
| `seed` | u32 | `0` | 같은 설정·데이터에서 같은 패턴을 만드는 시드 |

전체 형태: `"draw_style": { "mode": "sketch", "amplitude_px": 1.5,
"wavelength_px": 60.0, "seed": 0 }`.

은하수 스타일도 `draw_style`로 선택한다. 모든 옵션에 기본값이 있으므로 `"draw_style": { "mode": "milkyway" }`만 지정해 사용할 수 있다.

| 필드 (`mode: "milkyway"`) | 타입 | 기본값 | 의미 |
|---|---|---|---|
| `star_density` | f32 | `14.0` | 경로 길이 100px당 별의 밀도 |
| `ribbon_width_px` | f32 | `14.0` | 시리즈 색으로 그리는 성운 띠의 너비 |
| `ribbon_intensity` | f32 | `0.30` | 성운 띠의 밝기 |
| `star_scale` | f32 | `1.0` | 별 크기 배율 |
| `star_brightness` | f32 | `1.0` | 별 밝기 배율 |
| `spread_px` | f32 | `2.5` | 별이 경로 주위로 퍼지는 정도 |
| `structure_scale` | f32 | `1.0` | 별 무리 등 구조의 크기 배율 |
| `faint_bias` | f32 | `3.0` | 어두운 별의 비중을 높이는 정도 |
| `glow` | f32 | `0.55` | 축·눈금·라벨·제목에 더하는 빛 번짐 강도(`0`이면 끔) |
| `nebula` | f32 | `1.0` | 배경 성운 강도 |
| `dust` | f32 | `1.0` | 배경 먼지 밀도 |
| `planet_rim` | f32 | `0.34` | 산점도 행성의 가장자리 빛 강도 |
| `seed` | u32 | `0` | 전역 시드 |

전체 형태: `"draw_style": { "mode": "milkyway", "star_density": 14.0,
"ribbon_width_px": 14.0, "ribbon_intensity": 0.30, "star_scale": 1.0,
"star_brightness": 1.0, "spread_px": 2.5, "structure_scale": 1.0,
"faint_bias": 3.0, "glow": 0.55, "nebula": 1.0, "dust": 1.0,
"planet_rim": 0.34, "seed": 0 }`.

별자리 스타일인 `constellation`은 `ScatterLine` 시리즈만 지원한다. 데이터 점 위치에 점 확산 함수(PSF)로 빛이 번진 별을 그리고 반투명 선으로 잇는다. 다른 종류의 시리즈는 오류 없이 그리지 않는다.

| 필드 (`mode: "constellation"`) | 타입 | 기본값 | 의미 |
|---|---|---|---|
| `star_opacity` | f32 | `1.0` | 별의 불투명도 |
| `line_opacity` | f32 | `0.45` | 연결선의 불투명도 |

전체 형태: `"draw_style": { "mode": "constellation", "star_opacity": 1.0,
"line_opacity": 0.45 }`.

## 기본값 기준 `getConfig()` 전체 형식

기본 `Config`에서는 선택 키가 모두 기본값이므로 `draw_style`, `picked_data`, `colorbar`, `polar`, `overlays`, `subplots`, `active_layer`, `annotations`, `line_offsets`가 JSON에 나타나지 않는다. 각 키를 생략하는 규칙과 쓰는 형식은 [serde의 JSON 표현 규칙](#serde-표현-규칙-json을-읽을-때-알아야-할-것)에 있다.

<!-- schema-sync: name=config -->
```json
{
  "chart_area": {
    "x": 0,
    "y": 0,
    "width": 1000,
    "height": 800
  },
  "top_x": {
    "scale": "Linear",
    "min": 0.0,
    "max": 1.0,
    "major_spacing": 0.2,
    "minor_count": 4,
    "inverted": false,
    "label_style": {
      "visible": true,
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 18.0,
      "label_visible": false,
      "label_font": "",
      "label_offset_x": 0.0,
      "label_offset_y": 0.0,
      "format": {
        "Auto": {}
      },
      "significant_digits": 3
    },
    "tick": "Inside",
    "title_option": {
      "text": {
        "segments": [],
        "color": {
          "r": 0.0,
          "g": 0.0,
          "b": 0.0,
          "a": 1.0
        },
        "font_size": 22.0,
        "font": ""
      },
      "visible": false,
      "offset_x": 0.0,
      "offset_y": 0.0
    },
    "out_margin": 8.0,
    "line_offset": 0.0,
    "line_visible": true,
    "line_color": {
      "r": 0.0,
      "g": 0.0,
      "b": 0.0,
      "a": 1.0
    },
    "line_width": 1.0,
    "line_style": "Solid",
    "major_tick_length": 5.0,
    "minor_tick_length": 3.0
  },
  "bottom_x": {
    "scale": "Linear",
    "min": 0.0,
    "max": 1.0,
    "major_spacing": 0.2,
    "minor_count": 4,
    "inverted": false,
    "label_style": {
      "visible": true,
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 18.0,
      "label_visible": true,
      "label_font": "",
      "label_offset_x": 0.0,
      "label_offset_y": 0.0,
      "format": {
        "Auto": {}
      },
      "significant_digits": 3
    },
    "tick": "Inside",
    "title_option": {
      "text": {
        "segments": [],
        "color": {
          "r": 0.0,
          "g": 0.0,
          "b": 0.0,
          "a": 1.0
        },
        "font_size": 22.0,
        "font": ""
      },
      "visible": true,
      "offset_x": 0.0,
      "offset_y": 0.0
    },
    "out_margin": 80.0,
    "line_offset": 0.0,
    "line_visible": true,
    "line_color": {
      "r": 0.0,
      "g": 0.0,
      "b": 0.0,
      "a": 1.0
    },
    "line_width": 1.0,
    "line_style": "Solid",
    "major_tick_length": 5.0,
    "minor_tick_length": 3.0
  },
  "left_y": {
    "scale": "Linear",
    "min": 0.0,
    "max": 1.0,
    "major_spacing": 0.2,
    "minor_count": 4,
    "inverted": false,
    "label_style": {
      "visible": true,
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 18.0,
      "label_visible": true,
      "label_font": "",
      "label_offset_x": 0.0,
      "label_offset_y": 0.0,
      "format": {
        "Auto": {}
      },
      "significant_digits": 3
    },
    "tick": "Inside",
    "title_option": {
      "text": {
        "segments": [],
        "color": {
          "r": 0.0,
          "g": 0.0,
          "b": 0.0,
          "a": 1.0
        },
        "font_size": 22.0,
        "font": ""
      },
      "visible": true,
      "offset_x": 0.0,
      "offset_y": 0.0
    },
    "out_margin": 110.0,
    "line_offset": 0.0,
    "line_visible": true,
    "line_color": {
      "r": 0.0,
      "g": 0.0,
      "b": 0.0,
      "a": 1.0
    },
    "line_width": 1.0,
    "line_style": "Solid",
    "major_tick_length": 5.0,
    "minor_tick_length": 3.0
  },
  "right_y": {
    "scale": "Linear",
    "min": 0.0,
    "max": 1.0,
    "major_spacing": 0.2,
    "minor_count": 4,
    "inverted": false,
    "label_style": {
      "visible": true,
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 18.0,
      "label_visible": false,
      "label_font": "",
      "label_offset_x": 0.0,
      "label_offset_y": 0.0,
      "format": {
        "Auto": {}
      },
      "significant_digits": 3
    },
    "tick": "Inside",
    "title_option": {
      "text": {
        "segments": [],
        "color": {
          "r": 0.0,
          "g": 0.0,
          "b": 0.0,
          "a": 1.0
        },
        "font_size": 22.0,
        "font": ""
      },
      "visible": false,
      "offset_x": 0.0,
      "offset_y": 0.0
    },
    "out_margin": 32.0,
    "line_offset": 0.0,
    "line_visible": true,
    "line_color": {
      "r": 0.0,
      "g": 0.0,
      "b": 0.0,
      "a": 1.0
    },
    "line_width": 1.0,
    "line_style": "Solid",
    "major_tick_length": 5.0,
    "minor_tick_length": 3.0
  },
  "chart_title": {
    "text": {
      "segments": [],
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 28.0,
      "font": ""
    },
    "visible": true,
    "offset_x": 0.0,
    "offset_y": 0.0,
    "top_margin": 32.0
  },
  "grid": {
    "show_major_x": true,
    "major_x_color": {
      "r": 0.78431374,
      "g": 0.78431374,
      "b": 0.78431374,
      "a": 1.0
    },
    "major_x_width": 1.0,
    "major_x_style": "Solid",
    "show_major_y": true,
    "major_y_color": {
      "r": 0.78431374,
      "g": 0.78431374,
      "b": 0.78431374,
      "a": 1.0
    },
    "major_y_width": 1.0,
    "major_y_style": "Solid",
    "show_minor_x": false,
    "minor_x_color": {
      "r": 0.9019608,
      "g": 0.9019608,
      "b": 0.9019608,
      "a": 1.0
    },
    "minor_x_width": 0.5,
    "minor_x_style": "Dot",
    "show_minor_y": false,
    "minor_y_color": {
      "r": 0.9019608,
      "g": 0.9019608,
      "b": 0.9019608,
      "a": 1.0
    },
    "minor_y_width": 0.5,
    "minor_y_style": "Dot"
  },
  "legend": {
    "visible": false,
    "content": {
      "segments": [],
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 14.0,
      "font": ""
    },
    "corner": "TopRight",
    "offset_x": 0.0,
    "offset_y": 0.0,
    "padding": 8.0,
    "bg_color": {
      "r": 1.0,
      "g": 1.0,
      "b": 1.0,
      "a": 0.85
    },
    "border_color": {
      "r": 0.6,
      "g": 0.6,
      "b": 0.6,
      "a": 1.0
    }
  }
}
```

<a id="colorbar--컬러바와-z-스케일-config-선택-키"></a>

## 색상 막대와 Z축 스케일(`colorbar`)

`Config.colorbar`는 색상 막대의 모양과 차트의 Z축 범위를 함께 정의한다. 기본 설정에는 없으며 `None`일 때 키를 생략한다. 따라서 Z축이 필요 없는 기존 문서도 그대로 읽을 수 있다.

`axis`는 차트의 네 축과 같은 `AxisOptions`다. 스케일·최소·최대·눈금 간격·라벨·제목의 의미가 차트 축과 같고, 로그축 눈금과 `Power` 라벨도 같은 방식으로 표시한다. 단, `Timestamp` 라벨 형식은 지원하지 않으며 지정하면 숫자로 표시한다.

| 필드 | 타입 | 기본값 | 의미 |
|---|---|---|---|
| `visible` | bool | `true` | `false`이면 색상 막대를 그리지 않고 여백도 두지 않는다. 색상 막대의 범위와 색상표를 쓰는 시리즈는 계속 그린다. |
| `side` | Side | `"Right"` | `Left`/`Right` = 수직 바, `Top`/`Bottom` = 수평 바. 이것만으로 방향을 정한다 |
| `thickness_px` | f32 | `18.0` | 색상 막대 두께 |
| `gap_px` | f32 | `8.0` | 데이터 영역과 색상 막대 사이의 간격(px) |
| `length_frac` | f32 | `0.75` | 데이터 영역에서 막대를 놓은 변의 길이에 대한 막대 길이 비율. `(0, 1]` |
| `align` | BarAlign | `"Center"` | 변을 따라 시작·가운데·끝 중 어디에 놓을지 지정 |
| `offset_x`, `offset_y` | f32 | `0.0` | 기준 위치에서의 이동량(px). 드래그 결과를 누적한다. 여백 계산에 반영하지 않으므로 데이터 영역은 그대로다. |
| `colormap` | ColorMap | `"Viridis"` | 값에 따라 연속적으로 색을 지정하는 색상표 |
| `nan_color` | Color | 완전 투명 | 색으로 변환할 수 없는 Z값(NaN, ±무한대, 로그 스케일의 0 이하 값)에 사용할 색 |
| `border_color` | Color | 회색(80,80,80) | 색상 막대 테두리 색 |
| `border_width` | f32 | `1.0` | 색상 막대 테두리 두께(px). `0`이면 테두리를 그리지 않는다 |
| `axis` | AxisOptions | 아래 | Z축 범위와 눈금·라벨 설정. 기본 범위 `0..1`은 임시값이므로 `min` / `max`를 데이터에 맞게 지정하거나 웹에서 `autoFitColorbar(pad)`를 호출한다 |

색상 막대는 다음 규칙을 따른다.

- `Heatmap` / `Contour` / `HeatmapContour`, `point_color_map`이 있는 산점도 계열 시리즈, `color_map`이 있는 `Vector`와 `Streamlines`에는 이 설정이 반드시 필요하다. Z축 범위와 색상표를 여기에서 읽으므로 없으면 시리즈를 거부한다.
- 차트당 Z축 스케일은 하나이며 색상 막대를 쓰는 모든 시리즈(행렬, 색상 매핑 산점도, 색상 매핑 벡터)가 같은 범위와 색상표를 공유한다. 웹의 `autoFitColorbar(pad)`는 이 시리즈들이 매핑하는 모든 컬럼(행렬 값 컬럼, `point_color_map` 컬럼, 점 벡터 `color_map`의 컬럼, 격자 벡터 `color_map`의 모든 컬럼) 통계의 합집합으로 Z축을 맞춘다.
- 색상 막대의 영역은 `gap_px + thickness_px + axis.out_margin + axis.major_tick_length`이며 그 방향의 여백에 더해진다. Rust 모델의 `Config::fit_to_data_area`는 이 영역을 그대로 두고 옆 축의 `out_margin`만 조절하므로 `thickness_px`, `gap_px`, 눈금 길이는 유지된다.
- 일반 축과 다른 기본값은 `line_visible: false`, `tick: "Outside"`, `title_option.visible: false`, `out_margin: 60.0`이다. 막대 테두리가 축선 역할을 하고 눈금은 라벨 공간에 놓이며, 기본 여백에는 제목 없이 눈금 라벨만 들어간다. `tick`은 `None` / `Outside` / `Inside` / `Both`로 눈금 방향을, `inverted`는 화면상의 값 증가 방향을 정한다. 눈금 모양은 축선의 `line_color` / `line_width` / `line_style`을 따른다.
- 색상 막대는 선택·이동·크기 조절을 지원한다. 히트테스트 ID는 `"colorbar"`다. 선택하면 데이터 영역과 마찬가지로 파란 상자와 조절점 8개를 표시한다. 이동량은 `offset_{x,y}`에 누적한다. 크기 조절은 막대 방향에 따라 짧은 쪽의 `thickness_px` 또는 긴 쪽의 `length_frac`을 바꾼다.
- 축·눈금 라벨·제목은 `"colorbar_axis"`, `"colorbar_tick_labels"`, `"colorbar_title"`로 각각 선택한다. 드래그하면 `axis.line_offset`, `axis.label_style.label_offset_{x,y}`, `axis.title_option.offset_{x,y}`가 바뀐다. 위치와 선택 영역은 실제 막대 사각형을 기준으로 계산하므로 길이·정렬·위치·크기 변경을 함께 반영한다.
- 웹에서는 `setColorbarAxis(axis)`로 전체 축 설정을 바꾸거나 `setColorbarTitle(text)`로 제목을 지정한다. 빈 제목은 숨긴다. 두 호출 모두 색상 막대가 없으면 실패한다.

<!-- schema-sync: name=colorbar -->
```json
{
  "visible": true,
  "side": "Right",
  "thickness_px": 18.0,
  "gap_px": 8.0,
  "length_frac": 0.75,
  "align": "Center",
  "offset_x": 0.0,
  "offset_y": 0.0,
  "colormap": "Viridis",
  "nan_color": {
    "r": 0.0,
    "g": 0.0,
    "b": 0.0,
    "a": 0.0
  },
  "border_color": {
    "r": 0.3137255,
    "g": 0.3137255,
    "b": 0.3137255,
    "a": 1.0
  },
  "border_width": 1.0,
  "axis": {
    "scale": "Linear",
    "min": 0.0,
    "max": 1.0,
    "major_spacing": 0.2,
    "minor_count": 4,
    "inverted": false,
    "label_style": {
      "visible": true,
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 18.0,
      "label_visible": true,
      "label_font": "",
      "label_offset_x": 0.0,
      "label_offset_y": 0.0,
      "format": {
        "Auto": {}
      },
      "significant_digits": 3
    },
    "tick": "Outside",
    "title_option": {
      "text": {
        "segments": [],
        "color": {
          "r": 0.0,
          "g": 0.0,
          "b": 0.0,
          "a": 1.0
        },
        "font_size": 22.0,
        "font": ""
      },
      "visible": false,
      "offset_x": 0.0,
      "offset_y": 0.0
    },
    "out_margin": 60.0,
    "line_offset": 0.0,
    "line_visible": false,
    "line_color": {
      "r": 0.0,
      "g": 0.0,
      "b": 0.0,
      "a": 1.0
    },
    "line_width": 1.0,
    "line_style": "Solid",
    "major_tick_length": 5.0,
    "minor_tick_length": 3.0
  }
}
```

<a id="면--막대-render_type--전체-형태"></a>

## 행렬·막대 render_type의 전체 형식

히스토그램과 행렬 기반 세 종류의 `render_type` 값 예시는 아래와 같다. JSON 최상위 키(`histogram`, `heatmap`, `contour`, `heatmap_contour`)는 예시를 구분하는 이름이며, 각 키의 값을 `SeriesConfig.render_type`에 넣는다. `Histogram`은 호스트가 준비한 `(edges, values)` 컬럼을 받고, 행렬은 `MatrixRef`로 격자를 지정한다. 이 네 종류는 정밀 모드에서만 그리며 다른 [렌더링 스타일](#draw_style--렌더-스타일-config-선택-키)에서는 오류 없이 건너뛴다.

- `Histogram`의 컬럼 역할은 `bar.orientation`으로 정한다. `"Vertical"`이면 `x_column`이 경계, `y_column`이 구간별 값(빈도·가중치·밀도 등)이며 `"Horizontal"`은 반대다. `edges = counts + 1` 같은 길이 관계로 추측하지 않는다.
- 기존 히스토그램을 가로로 바꿀 때는 `bar.orientation = "Horizontal"`과 함께 `x_column = counts`, `y_column = edges`로 연결한다. X축은 빈도, Y축은 구간 범위로 설정하고 축 제목도 바꾼다. 방향만 바꾸고 컬럼 연결을 유지하면 역할이 뒤바뀐다. Rust 예제와 갱신 순서는 [히스토그램 사용법](../renderer/HISTOGRAM.md)을 참고한다.
- `bar.width_ratio`는 구간 대비 막대 너비이며 `0..=1`로 제한한다. 키를 생략하면 `1.0`(구간 전체)이다. 막대를 가운데에 놓고 `gap_px`를 양쪽으로 나누어 추가 간격을 둔다. 1픽셀보다 넓은 막대는 최소 1픽셀이 남도록 간격을 제한한다.
- 구간 자체가 1픽셀보다 좁으면 픽셀 열마다 그 안에서 가장 큰 값을 0부터 채워 그린다. 가로 히스토그램은 픽셀 행을 기준으로 한다. 이때 간격과 양수인 너비 비율은 적용하지 않는다. 최댓값 구간의 외곽선 두께와 불투명도가 모두 양수이면 외곽선 색으로, 아니면 채움색으로 그린다. 동률이면 앞선 구간을 선택한다. `width_ratio: 0`인 구간은 제외한다.
- `border_width: 0`이면 외곽선을 숨긴다. 양수이면 지정한 두께와 `border_color`를 사용한다.
- `bar.bar_style_overrides`는 `index`로 구간을 골라 `fill_color`, `border_color`, `border_width`, `gap_px`, `width_ratio` 중 필요한 값만 바꾼다. 같은 인덱스가 여러 번 나오면 선언 순서대로 적용한다. 기준선과 방향은 시리즈 전체에 적용한다. 그리기·데이터 피킹·선택 테두리는 같은 최종 막대 경계를 사용한다.
- `MatrixRef.columns`는 격자를 구성하는 컬럼 ID 목록이며, 각 컬럼은 미리 등록해야 한다. 등록되지 않은 컬럼이 있으면 시리즈를 거부한다. 행렬 시리즈의 `x_column` / `y_column`은 격자 좌표 컬럼이다. `orientation: "ColumnsAreX"`이면 각 컬럼이 X 좌표 하나에 해당하고 그 위치의 Y 방향 값을 담으며, `"ColumnsAreY"`이면 각 컬럼이 Y 좌표 하나에 해당하고 X 방향 값을 담는다.
- `RgbImage`([#139](https://github.com/shim9610/figgy/issues/139))는 `red`·`green`·`blue` 세 `MatrixRef`를 같은 격자(시리즈의 좌표 컬럼, 같은 컬럼 수·`orientation`·`grid_layout`) 위의 채널로 읽어 셀마다 `range`(기본 `[0, 1]`, 바이트는 `[0, 255]`)를 0..1로 선형 매핑하고 잘라낸 색을 그린다. 색상 막대를 읽지 않으며 `shading`(기본 `"Flat"`, `"Interpolated"`는 채널별 쌍선형 보간)과 `opacity`(기본 `1`)를 가진다. 어느 채널이든 유한하지 않은 값이 있는 셀은 그리지 않고 피킹도 하지 않는다. 피킹한 셀의 `selectionDetails()`는 `red`·`green`·`blue`를 보고한다. 3D·극좌표 차트와 스트리밍 소스는 거부한다.
- `MatrixRef.grid_layout`은 좌표가 셀 경계(`"Edges"`, n+1개)인지 중심(`"Centers"`, n개)인지, 또는 평평한 윗변을 가진 육각형 격자의 중심(`"Hexagonal"`, n개, 홀수 열은 행 간격의 절반만큼 위로)인지 지정한다. 길이로 추측하지 않는다. `"Hexagonal"`은 좌표 컬럼이 등간격인 `Heatmap`(`Flat` 음영, 선형 축, 평면 차트)에서만 쓸 수 있으며([#134](https://github.com/shim9610/figgy/issues/134)), 선택 결과의 `y`는 홀수 열에서 올라간 중심을 보고한다.
- `ChannelImage`([#662](https://github.com/shim9610/figgy/issues/662))는 다채널 형광 이미지다. `channels`의 각 채널은 `matrix`(같은 격자 위의 회색조 `MatrixRef`), `color`, `window`(검정과 최대 색에 대응하는 두 값, 유한하고 낮은 쪽이 먼저), `gamma`(기본 `1`, 유한한 양수), `visible`(기본 `true`), `name`(기본 빈 문자열, 범례 이름)을 가진다. 셀마다 보이는 채널이 `color · clamp((v − lo) / (hi − lo), 0, 1)^gamma`를 더하고 합은 1에서 자른다. 유한하지 않은 값은 아무것도 더하지 않고, 보이는 채널 어느 것에도 값이 없는 셀은 그리지 않고 피킹도 하지 않는다. `shading`과 `opacity`는 `RgbImage`와 같다. 채널은 하나 이상이어야 하며 개수 제한은 없다. 색·창·감마·`visible`을 바꾸면 작은 채널 표만 다시 쓰고 행렬은 복사하지 않는다. 피킹한 셀의 `selectionDetails()`는 `x`·`y`와 숨긴 채널을 포함한 모든 채널의 값을 채널 순서대로 `channels` 배열에 보고한다. 채널별 범례 항목은 호스트가 채널 색 견본과 `name`으로 쓴다. 3D·극좌표 차트와 스트리밍 소스는 거부한다.
- `Heatmap`의 `projection: "Diagonal"`([#663](https://github.com/shim9610/figgy/issues/663))은 x·y 좌표가 같은 축의 위치인 행렬(Hi-C 접촉 지도)의 위쪽 삼각형을 45° 돌려 그린다. 셀 `(i, j)`는 중심이 `((x_i + y_j) / 2, y_j − x_i)`인 마름모이고, x축은 위치, y축은 거리다. 아래쪽 절반은 그리지 않는다. 피킹은 행렬 인덱스를 보고하고, `selectionDetails()`의 `x`·`y`는 화면 위치가 아니라 두 bin의 좌표 `x_i`·`y_j`다. 선형이고 끊기지 않은 축의 평면 직교 차트에서만 쓸 수 있고, 등고선·육각 격자·스트리밍 소스는 거부한다. 생략하면 `"Grid"`다.
- `FieldFillConfig`의 칸 꾸밈([#827](https://github.com/shim9610/figgy/issues/827)): `cell_border`(`{ color, width }`)는 모든 칸 경계에 선을, `cell_gaps`(`{ after_x, after_y, width, widths_x?, widths_y? }`)는 나열한 칸 번호 뒤에 빈 간격을(`widths_x`·`widths_y`를 주면 간격마다 자기 폭, [#922](https://github.com/shim9610/figgy/issues/922)), `outlined_cells`(`{ cells: [[x, y], ...], color, width }`)는 고른 칸 안쪽에 테두리를 그린다. 두께와 폭은 논리 픽셀 `0..=64`이고, 목록은 엄격히 증가하며 개수 제한이 없다. 간격은 양옆 칸에서 절반씩 가져오므로 칸 위치는 바뀌지 않고, 간격 위에서는 선택되는 칸이 없다. `Edges`·`Centers` 격자의 `Flat` 히트맵을 평면 직교 차트에 그릴 때만 쓰며, 스트리밍 소스는 거부한다.
- 선언과 데이터 크기가 다르면 오류 없이 공통으로 사용할 수 있는 범위까지만 그린다. 실제로 그린 개수와 잘림 여부는 `seriesDrawInfo(series_id)`가 반환하는 `drawn_count`, `cols`, `rows`, `truncated`로 확인한다. `cols` / `rows`는 행렬 시리즈와 격자 벡터에서만 값이 있고 다른 종류에서는 `null`이다.
<!-- contour-contract: scope=schema max-levels=1024 -->
- `ContourConfig.levels`에는 데이터 단위의 등고선 값을 명시한다. 레벨을 자동으로 고르려면 웹의 `setContourNiceLevels(series_id, target_count, use_colormap_colors)`를 호출한다. 색상 막대 Z축 범위 안에서 눈금 규칙으로 고른 값을 이 배열에 기록하고 레벨 수를 반환하며, `use_colormap_colors`가 `true`이면 `per_level_color`도 색상표의 색으로 채운다. `0..=1024`개를 허용하며 1025개 이상이면 `setSeries`가 실패한다. 이때 배열을 잘라 내지 않고 이전 설정과 시리즈를 그대로 둔다.
- `ContourLabelConfig.spacing_px`는 자동 배치의 목표 간격이다. 레벨 누락을 막기 위해 추가로 고르는 후보는 더 가까울 수 있다. 라벨을 숨겼거나 위치를 직접 지정했더라도 간격은 유한한 양수여야 한다.
- 자동·직접 배치는 모두 최대 1024개를 사용한다. 직접 지정한 `anchors`가 1024개를 넘으면 잘라 내지 않고 `setSeries`가 실패한다. 그 안에서는 잘못된 `level_index`를 제외하고 나머지를 입력 순서대로 사용한다. 남은 항목이 없으면 자동 배치하고, 하나라도 있으면 그 목록을 사용한다.
- 자동 배치 간격에는 출력 배율(예: PNG 2x 내보내기의 2)을 곱하며, 곱한 값도 유한한 양수여야 한다. 라벨 글자를 담는 텍스처(아틀라스)는 WebGPU 어댑터의 최대 텍스처 크기를 넘을 수 없다. 두 조건 중 하나를 어기면 렌더링이나 PNG 내보내기가 해당 시리즈의 오류를 반환한다. 앵커는 데이터 좌표 `(x, y)`와 접선 `(tx, ty)`로 저장하며 확대·이동 시 화면에 다시 투영한다.
- `ContourLabelConfig.color`는 선 색과 `per_level_color`에 영향을 받지 않는 라벨 글자색이다. 소수 표시는 등고선 간격(없으면 색상 막대 간격)과 `significant_digits`를 사용한다. 선은 실제 라벨 사각형 안에서 끊으며 `bg_padding_px`만큼 추가로 비운다. 배경색이 없어도 이 간격을 적용한다.

<!-- schema-sync: name=field-render-types -->
```json
{
  "histogram": {
    "Histogram": {
      "bar": {
        "fill_color": {
          "r": 0.27450982,
          "g": 0.50980395,
          "b": 0.7058824,
          "a": 1.0
        },
        "border_color": {
          "r": 0.0,
          "g": 0.0,
          "b": 0.0,
          "a": 1.0
        },
        "border_width": 1.0,
        "baseline": 0.0,
        "gap_px": 1.0,
        "width_ratio": 0.85,
        "orientation": "Vertical",
        "bar_style_overrides": [
          {
            "index": 1,
            "fill_color": {
              "r": 0.9019608,
              "g": 0.22352941,
              "b": 0.27450982,
              "a": 1.0
            },
            "border_color": {
              "r": 0.47058824,
              "g": 0.078431375,
              "b": 0.11764706,
              "a": 1.0
            },
            "border_width": 2.0,
            "width_ratio": 0.6
          }
        ]
      }
    }
  },
  "heatmap": {
    "Heatmap": {
      "matrix": {
        "columns": [
          "z0",
          "z1",
          "z2"
        ],
        "orientation": "ColumnsAreX",
        "grid_layout": "Edges"
      },
      "fill": {
        "mode": "Continuous",
        "shading": "Interpolated",
        "opacity": 1.0
      }
    }
  },
  "contour": {
    "Contour": {
      "matrix": {
        "columns": [
          "z0",
          "z1",
          "z2"
        ],
        "orientation": "ColumnsAreX",
        "grid_layout": "Edges"
      },
      "contour": {
        "levels": [
          1.0,
          2.0,
          5.0
        ],
        "line": {
          "line_style": "Solid",
          "line_color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "line_width": 1.0
        },
        "per_level_color": [
          {
            "r": 0.9019608,
            "g": 0.22352941,
            "b": 0.27450982,
            "a": 1.0
          },
          {
            "r": 0.11372549,
            "g": 0.20784314,
            "b": 0.34117648,
            "a": 1.0
          },
          {
            "r": 0.16470589,
            "g": 0.6156863,
            "b": 0.56078434,
            "a": 1.0
          }
        ],
        "labels": {
          "visible": true,
          "font_size": 12.0,
          "color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "format": "Decimal",
          "significant_digits": 3,
          "spacing_px": 140.0,
          "anchors": [
            {
              "level_index": 1,
              "x": 0.5,
              "y": 0.25,
              "tx": 1.0,
              "ty": 0.0
            }
          ],
          "bg_color": {
            "r": 1.0,
            "g": 1.0,
            "b": 1.0,
            "a": 1.0
          },
          "bg_padding_px": 2.0
        }
      }
    }
  },
  "heatmap_contour": {
    "HeatmapContour": {
      "matrix": {
        "columns": [
          "z0",
          "z1",
          "z2"
        ],
        "orientation": "ColumnsAreX",
        "grid_layout": "Edges"
      },
      "fill": {
        "mode": "Continuous",
        "shading": "Interpolated",
        "opacity": 1.0
      },
      "contour": {
        "levels": [
          1.0,
          2.0,
          5.0
        ],
        "line": {
          "line_style": "Solid",
          "line_color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "line_width": 1.0
        },
        "per_level_color": [
          {
            "r": 0.9019608,
            "g": 0.22352941,
            "b": 0.27450982,
            "a": 1.0
          },
          {
            "r": 0.11372549,
            "g": 0.20784314,
            "b": 0.34117648,
            "a": 1.0
          },
          {
            "r": 0.16470589,
            "g": 0.6156863,
            "b": 0.56078434,
            "a": 1.0
          }
        ],
        "labels": {
          "visible": true,
          "font_size": 12.0,
          "color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "format": "Decimal",
          "significant_digits": 3,
          "spacing_px": 140.0,
          "anchors": [
            {
              "level_index": 1,
              "x": 0.5,
              "y": 0.25,
              "tx": 1.0,
              "ty": 0.0
            }
          ],
          "bg_color": {
            "r": 1.0,
            "g": 1.0,
            "b": 1.0,
            "a": 1.0
          },
          "bg_padding_px": 2.0
        }
      }
    }
  }
}
```

<a id="categorybars-render_type"></a>

## `CategoryBars` render_type, `bar_groups`, `cross_at`

범주형 막대 시리즈는 위치 컬럼(`0, 1, …, n - 1`)과, 차트의 범주형 축(세로 막대는 `bottom_x`,
가로 막대는 `left_y`)의 범주마다 값 하나를 둔 값 컬럼을 읽는다. `Horizontal`이면 `x_column`이 값,
`y_column`이 위치다. 값이 `null`이나 NaN이면 그 막대가 없다. `style`과 `labels`는 항상 기록하고,
`overrides`는 `None`이면, `labels.text`와 `labels.offsets`는 비어 있으면 생략한다.

```json
{
  "series_id": "north",
  "x_column": "categorical.positions",
  "y_column": "categorical.values.north",
  "render_type": {
    "CategoryBars": {
      "color": { "r": 0.33, "g": 0.56, "b": 0.83, "a": 1.0 },
      "style": {
        "material": "Matte",
        "corner_radius": 5.0,
        "outline": false,
        "outline_width": 1.0,
        "outline_color": { "r": 0.15686275, "g": 0.21568628, "b": 0.29411766, "a": 1.0 },
        "texture_strength": 0.2,
        "texture_scale": 1.0,
        "gloss": 0.45,
        "emphasis_brightness": 0.08
      },
      "labels": { "placement": "Auto", "decimals": 1, "value_suffix": "", "text": ["12", "18"] },
      "label_format": "Value",
      "overrides": [
        { "target": { "category_id": "q2", "series_id": "north" },
          "color": { "r": 0.84, "g": 0.15, "b": 0.16, "a": 1.0 },
          "style": null, "labels": null, "label_format": null }
      ]
    }
  }
}
```

묶음 설정과 범주 축의 교차 위치는 `getConfig()`의 키이며, `None`이면 생략한다.

```json
{
  "bar_groups": { "mode": "Stacked", "direction": "Vertical", "group_width": 0.7, "bar_gap": 3.0 },
  "bottom_x": { "categories": [{ "id": "q1", "label": "Q1" }], "cross_at": 0.0 }
}
```

`mode`는 `"Grouped"`·`"Stacked"`·`"PercentStacked"`·`"Superimposed"`(#826, 모든 시리즈를 칸 전체 폭으로 기준값에서 겹쳐 그리며 뒤 시리즈가 앞에 온다), `direction`은 `"Vertical"`·`"Horizontal"`이다.
`group_width`는 0.1~0.95, `bar_gap`은 0~24 논리 픽셀이다. `baseline`(#826, 생략하면 0)은 막대가 시작하는 값이고 비율 쌓기와 극좌표 차트에서는 거부한다. `bar_gap_fraction`(#826, 생략 가능)은 막대 한 칸에 대한 간격 비율(0 이상 1 미만)이며 값이 있으면 `bar_gap` 대신 쓴다. `across_layers`(기본 `false`, 생략)를 `true`로 두면 오버레이 막대도 기본 레이어 막대와 같은 칸 배치를 함께 써서 왼쪽 축과 오른쪽 축의 막대가 나란히 선다. `stack_order`(기본 `"Series"`, 생략)를 `"Ascending"`으로 두면 쌓은 막대를 범주마다 크기 순서로 쌓는다(#671). 시리즈의 `letter`(문자 하나, 생략 가능)는 막대마다 그 글자를 막대 크기로 늘여 그린다(서열 로고). `cross_at`은 수직인 축(위·아래 축은 `left_y`,
왼쪽·오른쪽 축은 `bottom_x`)의 값이며 유한해야 한다. 가로 막대의 범주 축은 `inverted`로 뒤집어 첫 범주를
위에 둘 수 있다. 선택한 막대의 `selectionDetails()`에는 `category_id`, `category_label`, `value`,
`direction`, `mode`가 더해지고, `stepSelection(dx, dy)`는 범주 축 방향의 값으로 범주를, 다른 값으로
묶음 안의 시리즈를 옮긴다. `labels.text`는 막대 끝에 그리고, `labels.offsets`(범주마다 `[dx, dy]` 논리 픽셀)는
라벨을 끌어 옮긴 거리다. 두 키가 없는 문서도 그대로 읽고 쓴다.

<a id="boxplot-render_type"></a>

## `BoxPlot` render_type

박스플롯 시리즈는 위치 컬럼(`0, 1, …, n - 1`)을 `x_column`으로, 상자 통계 레코드(`registerRecord`)의 ID를
`y_column`으로, 범주마다 이상치 묶음 하나를 둔 ragged 컬럼(`registerRagged`)의 ID를 `outliers`로 읽는다.
방향이 바뀌어도 두 컬럼의 역할은 그대로다. 레코드의 필수 값이 NaN인 행은 상자가 없다. `style`과 `labels`는
항상 기록하고, `outliers`와 `overrides`는 `None`이면, `labels.text`와 `labels.offsets`는 비어 있으면 생략한다. 같은 레이어의
박스플롯 시리즈는 `bar_groups`(`mode`는 `"Grouped"`)로 나란히 놓이며 `bar_gap`이 상자 사이 간격이다.

```json
{
  "series_id": "response",
  "x_column": "boxplot.positions",
  "y_column": "boxplot.record.response",
  "render_type": {
    "BoxPlot": {
      "color": { "r": 0.25, "g": 0.56, "b": 0.82, "a": 1.0 },
      "style": {
        "material": "Matte",
        "corner_radius": 0.0,
        "outline": true,
        "outline_width": 1.2,
        "outline_color": { "r": 0.1254902, "g": 0.18039216, "b": 0.23529412, "a": 1.0 },
        "median_width": 1.2,
        "median_color": { "r": 0.1254902, "g": 0.18039216, "b": 0.23529412, "a": 1.0 },
        "whisker_width": 1.2,
        "whisker_color": { "r": 0.1254902, "g": 0.18039216, "b": 0.23529412, "a": 1.0 },
        "caps": true,
        "cap_ratio": 0.5,
        "notched": false,
        "notch_depth": 0.22,
        "show_mean": false,
        "mean_size": 7.0,
        "mean_color": { "r": 0.7058824, "g": 0.1764706, "b": 0.1764706, "a": 1.0 },
        "show_outliers": true,
        "outlier_size": 7.0,
        "outlier_color": { "r": 0.1254902, "g": 0.18039216, "b": 0.23529412, "a": 1.0 },
        "outlier_shape": "Circle",
        "outlier_filled": false,
        "texture_strength": 0.2,
        "texture_scale": 1.0,
        "gloss": 0.45,
        "emphasis_brightness": 0.08
      },
      "labels": { "placement": "Median", "decimals": 1, "value_suffix": "", "text": ["42.0", "55.0"] },
      "outliers": "boxplot.outliers.response",
      "overrides": [
        { "target": { "category_id": "low", "series_id": "response" },
          "color": { "r": 0.84, "g": 0.15, "b": 0.16, "a": 1.0 },
          "style": null, "labels": null }
      ]
    }
  }
}
```

`FiggyChart.setBoxplotDocument(document)`는 이전 형식인 `BoxPlotChart` 문서를 이 형식으로 읽는다. 선택한 상자의
`selectionDetails()`에는 `category_id`, `category_label`, `index`, `direction`과 레코드에서 읽은 통계
(`median`, `q1`, `q3`, `whisker_low`, `whisker_high`, `mean`, `sample_count`, `ci_low`, `ci_high`, 없는 값은
`null`)가 더해지고, `stepSelection(dx, dy)`는 범주와 묶음 안의 시리즈를 옮긴다(이상치는 건너뛴다).
`labels.text`는 상자 꼭대기 위에 그리고, `labels.offsets`(범주마다 `[dx, dy]` 논리 픽셀)는 라벨을 끌어 옮긴
거리다. 두 키가 없는 문서도 그대로 읽고 쓴다.

A box plot series can also name a violin and raw points; both keys are
omitted when unset. `violin.body` is `{"Symmetric": half}` or `{"Split":
{"low": half, "high": half}}` (either half may be omitted, not both);
each half names its ragged curve (`registerRagged`, one group per
category, ascending), its density column (one value per curve value) and
`density_scale`, the density drawn at half the full width of the series'
place in its category. `box_width` is the share of that width the box takes
(default 0.25, 0 hides it); a violin without
boxes leaves `y_column` empty. `points` names the raw points' category
position and value columns; the jitter is derived from each point's
index, so there is no jitter column.

```json
"violin": {
  "body": { "Split": { "high": {
    "curve": "kde.curve", "density": "kde.density", "density_scale": 0.042,
    "style": { "outline": true, "outline_width": 1.0,
               "outline_color": { "r": 0.16, "g": 0.2, "b": 0.25, "a": 1.0 } } } } },
  "box_width": 0.12
},
"points": {
  "positions": "sample.category", "values": "sample.value",
  "style": { "color": { "r": 0.16, "g": 0.31, "b": 0.47, "a": 1.0 }, "size": 4.0,
             "shape": "Circle", "filled": true, "jitter": 0.35, "offset": -0.5 }
}
```

A picked violin answers like its box (`category_id`, `category_label` and
the record's statistics, none without a record), with `"half": "Low"` or
`"High"` for a split violin's half; the selection reference
(`{"kind": "histogram_bin", …, "half": "Low"}`) outlines that half alone; a picked raw point's
`selectionDetails()` carries `index`, `position`, `value`, `direction`
and, when its position names a category, `category_id` and
`category_label`. `stepSelection(dx, dy)` walks the points and the box
plot series with points.

A box override can carry its own `violin` style (#796), omitted when
unset: `{ "fill": …, "outline": true, "outline_width": 3.0,
"outline_color": … }` styles that category's violin, both halves. Its
outline replaces the box style's outline on the violin, and its `fill`
(omitted: the override's `color`, then the half's own fill) wins over the
override's `color`. The box keeps the override's `style`.

<a id="rangebars-render_type"></a>

## `RangeBars` render_type

Range bar series read their positions from `x_column`, their end values from
`y_column` and their start values from `start`, whatever the direction; the
optional columns are named in `whiskers` (`low`, `high`), `color_by` (the
`Direction` total flag or the `State` index column) and `progress`. Every
column holds one value per row. `style` and `labels` are always written;
`whiskers`, `color_by` (`"Single"`), `progress`, `connector` and
`slot_width` are omitted when unset. The range bar series of a layer stand
side by side under `bar_groups` (`mode` `"Grouped"`).

```json
{
  "series_id": "price",
  "x_column": "time",
  "y_column": "close",
  "render_type": {
    "RangeBars": {
      "color": { "r": 0.35, "g": 0.43, "b": 0.51, "a": 1.0 },
      "style": { "material": "Flat", "corner_radius": 0.0, "outline": false,
                 "outline_width": 1.0, "outline_color": { "r": 0.16, "g": 0.22, "b": 0.29, "a": 1.0 },
                 "texture_strength": 0.2, "texture_scale": 1.0, "gloss": 0.45,
                 "emphasis_brightness": 0.08 },
      "start": "open",
      "whiskers": { "low": "low", "high": "high", "width": 1.5 },
      "color_by": { "Direction": {
        "up": { "r": 0.15, "g": 0.65, "b": 0.6, "a": 1.0 },
        "down": { "r": 0.94, "g": 0.33, "b": 0.31, "a": 1.0 } } },
      "slot_width": 86400.0,
      "labels": { "placement": "Auto", "decimals": 1, "value_suffix": "" }
    }
  }
}
```

A Gantt chart names `"color_by": { "State": { "column": "state", "styles":
[{ "color": … }] } }` and `"progress": { "column": "done", "remaining_opacity":
0.4 }`; a timeline coloured by row names `"color_by": { "ByRow": { "colors":
[{ "r": 0.12, "g": 0.47, "b": 0.71, "a": 1.0 }, …] } }` (row `i` takes
`colors[i % colors.len()]`; it names no column and its `selectionDetails()`
carries no colour role); a waterfall `"Direction"` with `"total": { "column": "is_total",
"color": … }` and `"connector": { "color": …, "width": 1.5 }`. The picked
bar's `selectionDetails()` carries `index`, `direction`, `position`, `end`,
`start` and, when the series has them, `low`, `high`, `total` or `state` and
`progress` (`null` for a NaN), with `category_id` and `category_label` on a
categorical axis. `labels.text` holds one
host string per row and `labels.offsets` their drag offsets. A timeline's
labels name `"placement": "InsideOrBeside"` (inside the bar when the label
fits, else beside its end) and `"contrast_ink": [{ "r": 0.12, "g": 0.16,
"b": 0.22, "a": 1.0 }, { "r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0 }]` (dark,
light; both opaque, omitted when unset): each label pixel takes the ink that
contrasts more with what lies under it, the bar's fill, its unfinished part
past the progress split or the plot background. Only range bar labels take
`contrast_ink` (a category bar series refuses it with `contrast_ink_series`).
A timeline's `left_y` names `"category_bands": { "fill": { … }, "every":
"Alternate" }`, a band behind every other row (see the axis keys).

`overrides` (#796, omitted when unset) restyles single bars by their row:
`[{ "row": 1, "color": …, "style": { "material": "Hatch", … } }]`. `color`
sets that bar's fill and needs `color_by` `"Single"` (a direction, state or
row colour reads as data, so another mode refuses it with
`range_bar_override_color`); `style` replaces the series' style whole for
that bar (material, so `"Hatch"` for print, corner radius, outline,
texture, gloss, emphasis). Later overrides of one row layer over earlier
ones, a row past the data draws nothing, and any number of them is
accepted. The bar's position, ends, pick and `selectionDetails()` stay as
they were.

A bar, range bar, box or radial style takes an optional `"pattern"`
(#790, omitted when unset): `{ "kind": "DiagonalCross", "spacing": 6.0,
"line_width": 1.5, "color": … }`, drawn over the fill and under the
outline. `kind` is one of `"Diagonal"`, `"AntiDiagonal"`, `"Horizontal"`,
`"Vertical"`, `"Cross"`, `"DiagonalCross"`, `"Dots"` (`"Diagonal"`
falls to the right on screen, `"AntiDiagonal"` rises); `spacing` (2 to 64,
default 8) and `line_width` (0.25 to the spacing, default 1.5) are logical
pixels; without `"color"` the lines darken the fill (lighten a fill darker
than luminance 0.2). A legend symbol segment of a patterned series carries
the same object as `"swatch_pattern"`. Picks, extents and labels do not
change. SVG and PDF exports with `vectorData: "marks"` write it as a
tiling pattern.

A violin style (`ViolinStyle`, also in a box override's `"violin"`) takes
the same optional `"pattern"`, and a line style takes `"fill_pattern"`,
drawn over the area fill under the line, to a baseline or between two
series (#901, both omitted when unset; a streamed series refuses
`fill_pattern`). Its legend entry draws the pattern over the fill band. A
box style takes `"median_line_style"`, a line style preset such as
`"Dash"` or `"DashDot"` for the median line (#901, omitted while
`"Solid"`); the dashes scale with the export and are written as a dashed
stroke in SVG and PDF.

A legend symbol segment of an outlined bar, range bar or box carries
`"swatch_outline": { "color": …, "width_em": 0.07 }` (#825, omitted when
unset): the outline drawn inside the swatch, its width in em of the
segment's font size (0.01 to 1). On a marker glyph (#921) the same key is a
ring outside the glyph's edge: the mark of a marker with an outline, or of
a histogram, polygon, fish, ribbon band or tile glyph with one. An open
marker's glyph carries `"swatch_ground": color` (#921, omitted when
unset), its inside drawn under it. `"swatch_width_em"` (#924, 0.1 to 8,
omitted when unset) draws a swatch as a rectangle that many em wide,
with its pattern and outline across it; a legend refresh keeps it. Any rich text (a legend, a title, an
annotation) takes `"line_height_em"` (0.8 to 4, omitted when unset), the
least baseline-to-baseline distance between its lines in font sizes;
without it the spacing is the one every text had before. A radial chart
takes `"legend"` (#825, omitted when unset), the same object as a chart's
legend with `"offset_x"` and `"offset_y"` at 0: it is drawn in its corner
of the canvas below the title, selected and dragged as `"legend"`, and its
offset is stored in `"decorations"`.

## `RangeLinks` render_type

Dependency links (#357) join the bars of the range bar series named in
`bars`, which must be in the same layer. The series is DataLess: its
`links` are SSOT and it names no column (`x_column` and `y_column` empty).
Each link runs from the bar of row `from` to the bar of row `to`: out of
the predecessor's edge at `exit_fraction` (a fraction `0..=1` of the
predecessor's drawn length, from its start), across to the
successor's row with one rounded corner, and into its start with an open
chevron. A row past the bars draws no link. The layout (`fitRanges()`,
`fitLayout()`, `autoFitAll()` and a new chart's first fit) writes an
`exit_fraction` into every link that has none, toward the predecessor's end,
`inset` short of it and pulled back only as far as the successor's start
needs room for the head; a written value is never rewritten by a layout,
and a link without one draws `inset` from the predecessor's start (#357).
The links draw under their bars whatever their place in the series list. A
chart made with `defaultConfigForSeries` from series holding a
`RangeLinks` series takes the timeline frame. `links` is
omitted when empty and `exit_fraction` when unset; every other field is
written. `width` is `0..=24`, `head` `0..=32` and `inset` `0..=64`, in
logical pixels, and each `exit_fraction` is in `0..=1` (`range_link_style`).
A polar chart and
a streamed source refuse links (`polar_range_links`, `streamed_range_links`).

```json
{
  "series_id": "links",
  "label": null,
  "x_column": "",
  "y_column": "",
  "render_type": {
    "RangeLinks": {
      "bars": "tasks",
      "color": { "r": 0.83, "g": 0.64, "b": 0.3, "a": 1.0 },
      "width": 1.5,
      "head": 6.0,
      "inset": 6.0,
      "links": [
        { "from": 0, "to": 2 },
        { "from": 2, "to": 3, "exit_fraction": 0.75 }
      ]
    }
  }
}
```

The picked link's `selectionDetails()` carries `index`, `from`, `to` and
`exit_fraction` (`null` when unset). A `pickData` hit on a range bar or a
range link carries `extent_px`, the bar's (or the link's predecessor's)
drawn length in canvas pixels. `pressRangeLink(series_id, index,
extent_px)` starts a drag of the link's exit: `onMove` moves the stored
fraction by the pointer's pixels divided by `extent_px`, between the
predecessor's start and end, snapping back to unset within 3 px of `inset`,
which the next layout chooses again; without `extent_px` the drag moves
nothing; `onRelease` ends it. `setLinkExitOffset(series_id, index,
fraction)` sets it directly, `0..=1`.

<a id="surface-render_type"></a>

## 3D surfaces (`view_3d` and a heatmap's `surface`)

`"view_3d"` on the config (omitted when off) draws a 3D box: `bottom_x` is
x, `left_y` y and `right_y` z. `"Heatmap"` and `"HeatmapContour"` series
draw as surfaces and `"Contour"` series on the floor, and so does a
[`"TriMesh"`](#trimesh-render_type) series over its triangles. `"surface"`
on a heatmap holds its look and is omitted when absent; on a flat chart it
is kept and unused. A `"Scatter"`, `"Line"` or `"ScatterLine"` series draws
its points or trajectory in the box when it names its height column in
`"z_column"` (omitted when absent; kept and unused on a flat chart):

```json
{
  "series_id": "trajectory",
  "label": null,
  "x_column": "tx",
  "y_column": "ty",
  "z_column": "tz",
  "render_type": { "ScatterLine": { "scatter": { "point_color": { "r": 0.9, "g": 0.2, "b": 0.1, "a": 1.0 },
                                                   "point_shape": "CircleFilled", "point_size": 3.5 },
                                      "line": { "line_style": "Solid",
                                                "line_color": { "r": 0.9, "g": 0.2, "b": 0.1, "a": 1.0 },
                                                "line_width": 1.5 } } }
}
```

```json
{
  "view_3d": { "azimuth_degrees": -60.0, "elevation_degrees": 30.0,
               "distance": 3.0, "projection": "Orthographic" }
}
```

```json
{
  "Heatmap": {
    "matrix": { "columns": ["z0", "z1"], "orientation": "ColumnsAreX", "grid_layout": "Centers" },
    "fill": { "mode": "Continuous", "shading": "Interpolated", "opacity": 1.0 },
    "surface": {
      "wireframe": { "color": { "r": 0.1, "g": 0.1, "b": 0.1, "a": 0.6 }, "width": 1.0 },
      "material": "Matte", "gloss": 0.45, "texture_strength": 0.2,
      "texture_scale": 1.0, "emphasis_brightness": 0.12
    }
  }
}
```

`box_aspect` (`[x, y, z]`) and the surface's `color_matrix` (a matrix of
the same shape) are omitted when absent.

The panel's lighting (#564) is three keys of `view_3d`, each omitted when
off. They apply to every 3D series of the panel and only change how it
looks: no value, position, coverage or pick moves. `depth_cue` fades far
parts towards `color` (absent: the chart's `plot_background`, else its
`background`, else white), from `start` (a fraction of the box's depth from
its near end, `0..=1`) to `strength` at its far end (`0..=1`); the ends are
the box's, not the data's. `outline` draws a line `width` logical pixels
wide (`0.25..=8`) along silhouettes and depth discontinuities.
`ambient_occlusion` darkens creases, pockets and packed parts, reaching
`radius` logical pixels (`1..=64`) at `strength` (`0..=1`). Omitted keys
inside each take the defaults shown:

```json
{
  "view_3d": { "azimuth_degrees": 30.0, "elevation_degrees": 16.0,
               "distance": 3.0, "projection": "Orthographic",
               "depth_cue": { "start": 0.45, "strength": 0.4 },
               "outline": { "width": 1.0, "color": { "r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0 } },
               "ambient_occlusion": { "radius": 24.0, "strength": 0.9 } }
}
```

In a browser the outline and the occlusion compile on demand: the panel
draws without them until their pipeline is ready, and the frame is
complete (`frameComplete()`) once it is. A picked sample's
`selectionDetails()` carries `x_index`, `y_index`, `x`, `y` and `value`,
plus `color_value` with a colour grid.

A `"Vector"` series in the `"Points"` form draws one arrow per row in the
box when it names its anchor height in `"z_column"` and its z component in
`"w"` (#211); each missing key is rejected on a 3D chart, and a `"Grid"`
vector is rejected there. On a flat chart both keys are kept and unused. A
picked arrow's `selectionDetails()` carries `index`, `x`, `y`, `z`, `u`,
`v` and `w`, plus `color_value` when colour mapped:

```json
{
  "series_id": "flow",
  "label": null,
  "x_column": "qx",
  "y_column": "qy",
  "z_column": "qz",
  "render_type": { "Vector": {
    "components": { "Points": { "u": "qu", "v": "qv", "w": "qw" } },
    "style": { "color": { "r": 0.1, "g": 0.1, "b": 0.1, "a": 1.0 }, "width_px": 1.6,
               "scale": { "Data": { "factor": 0.3 } }, "pivot": "Middle",
               "head_length_px": 7.0, "head_width_px": 6.0,
               "color_map": { "Column": "speed" } } } }
}
```

<a id="ternary-render_type"></a>

## `Ternary` render_type

A ternary series draws on a ternary chart (`"ternary": {}` on the config,
omitted when off). It reads its three components from `x_column` (the
bottom-left corner, on `bottom_x`), `y_column` (the top, on `left_y`) and
`c_column` (the bottom-right, on `right_y`), unnormalized. `scatter`,
`line` and `region` take the scatter style, the line style and
`{ "color": {..}, "opacity": 0.35 }`, and are omitted when unset; at least
one is set. The line is linear (`"interpolation": "Linear"`) with no
`fill`. With `region`, the samples are the vertices of closed polygons, a
NaN row separating them, filled under every series' markers and lines
(even-odd within a series: a polygon inside another is a hole). The three
axes have `min` 0 and the same `max` (1 or 100).

```json
{
  "series_id": "alloys",
  "x_column": "fe",
  "y_column": "ni",
  "render_type": {
    "Ternary": {
      "c_column": "cr",
      "scatter": { "point_color": { "r": 0.16, "g": 0.35, "b": 0.78, "a": 1.0 },
                   "point_shape": "CircleFilled", "point_size": 6.0 }
    }
  }
}
```

A picked point's `selectionDetails()` carries `index`, `x`, `y` and `c` (the
components as registered, not normalized), plus `color_value` or `size_value`
when mapped. A region fill picks as a point of the series: the lowest index
of a polygon edge the cursor's rightward ray crosses.

## `EnergyLevels` render_type

에너지 준위(그로트리안) 도표(#203)는 DataLess 시리즈다. 모든 값을 시리즈 JSON에 담고, `x_column`·`y_column`은 빈 문자열로 두며 등록하는 컬럼이 없다. 레코드 필드는 NIST ASD 내보내기 형식을 따른다.

```json
{
  "series_id": "he",
  "label": null,
  "x_column": "",
  "y_column": "",
  "render_type": { "EnergyLevels": {
    "levels": [
      { "id": "2s3S", "column": "3S", "configuration": "1s.2s", "term": "3S", "j": "1", "g": 3, "energy": 19.819614525 },
      { "id": "2p3P", "column": "3P*", "energy": 20.9640984, "role": "Centroid" },
      { "id": "2p3P2", "column": "3P*", "j": "2", "g": 5, "energy": 20.96408688908, "role": { "Component": { "multiplet": "2p3P" } } }
    ],
    "limits": [{ "id": "He II", "energy": 24.587389011 }],
    "transitions": [{ "id": "1083", "lower": "2s3S", "upper": "2p3P", "wavelength": 1083.03, "intensity": "1*" }],
    "style": { "wavelength_labels": {
      "format": { "decimals": 1 },
      "unit": "nm",
      "text": { "segments": [], "color": { "r": 0.6, "g": 0.35, "b": 0.0, "a": 1.0 }, "font_size": 11.0, "font": "" }
    } }
  } }
}
```

- `levels[].column`은 범주형 `bottom_x`의 범주 id다. 축에 없는 열의 준위는 그 패널에 그리지 않는다.
- `role`을 생략하면 `"Level"`이다. `"Centroid"`는 호스트가 계산한 다중선 중심값이고, `{ "Component": { "multiplet": ... } }`는 그 중심값에 속한 J 성분이다. `show`가 `"Main"`(기본값)이면 준위와 중심값을, `"Components"`이면 준위와 성분을 그린다.
- `transitions`는 호스트가 고른 선만 그린다. `lower`·`upper`는 같은 시리즈의 준위 id여야 한다.
- 전이의 파장은 `wavelength` 하나다(#258). 관측값(`obs_wl`)과 Ritz 값(`ritz_wl`) 중 어느 열을 쓸지는 호스트가 정하고, 불확도는 `wavelength_uncertainty`에 넣는다.
- `style.wavelength_labels`(#258)가 있으면 `wavelength`가 있고 호스트 `label`이 없는 전이마다 라벨을 그린다. `format`은 `PlainNumberFormat`(`decimals` 0..=17, `trim_zeros`)이고, `unit`(예: `"nm"`, `"Å"`, `"nm (air)"`)이 있으면 라벨 뒤에 ` {단위}`를 붙인다. `unit`을 생략하면 숫자만 쓰고 단위는 어디에도 그리지 않는다. 단위를 한 번만 보이려면 `unit`을 비우고 `addCornerNote`로 모서리 메모를 넣는다. 글꼴·크기·색은 `text`(RichText)에서 가져오며 `text`의 글자는 그리지 않는다. 호스트 `label`이 있으면 그 라벨이 우선한다. 이렇게 만든 라벨도 호스트 라벨과 똑같이 자동으로 배치하고, 피킹할 수 있으며, `label_offset`으로 끌어 옮긴다. `unit`은 붙이는 글자일 뿐 값을 변환하지 않는다.
- 전이 색(#357): 화살표 색은 전이의 `"color"`(호스트가 정한 색), 그다음 `style.transition.color_by_wavelength`, 그다음 `color_by_value`, 마지막으로 `style.transition.color` 순서로 정한다. `color_by_wavelength`는 `{ "unit": "Nm" | "Angstrom" | "Um", "ultraviolet": { ... }, "infrared": { ... } }`이다. nm로 바꾼 파장이 380–750 nm이면 그 스펙트럼 색을, 그보다 짧으면 `ultraviolet`, 길면 `infrared`를 쓴다. 변환은 색을 고를 때만 하고 `wavelength` 값은 바꾸지 않는다. `wavelength_labels`로 만든 라벨은 화살표가 스스로 색을 가질 때(전이의 `color`나 파장) 그 색을 그대로 쓴다. 그 색이 차트 바탕에 대해 4.5:1에 못 미치면 글자에 1 px 테두리(밝은 차트는 거의 검정, 어두운 차트는 거의 흰색)를 그려 색은 지키고 윤곽으로 대비를 낸다. 대비가 충분한 라벨은 테두리 없이 그린다. 테두리는 그릴 때마다 정하며 저장하지 않는다. 호스트 `label`은 자기 색을 지킨다.
- `style.transition.label_knockout`(#357)이 `true`이면 그려진 전이 라벨의 글자 잉크(글자마다 꼭 맞는 상자에 1.5 px 여백) 아래를 지나는 화살표 몸통을 끊는다(후광이 아니라 선의 틈). 라벨의 빈 모서리나 공백만 지나는 몸통은 끊지 않는다. 화살촉은 끊지 않는다. 피킹은 틈 양쪽 모두에서 화살표를 집고, 선택 강조와 PNG·SVG·PDF도 같은 틈을 그린다. 생략하면 `false`이고, `EnergyLevelSeries::default()`(`helpers`)의 그로트리안 모양은 `true`로 시작한다. 세 필드 모두 기본값이면 쓰지 않는다.
- `source`는 다른 에너지 준위 시리즈의 `series_id`다. 지정하면 그 시리즈의 레코드를 그리고, 자기 `levels`·`limits`·`transitions`는 비워 둔다(인셋).
- `bands`(#205)는 호스트가 띠로 보여 주는 준위 묶음이다. 예: `{ "id": "ryd", "column": "3S", "first": "8s3S", "last": "20s3S", "label": { ... } }`. `first`·`last`는 같은 열의 준위 id(순서 무관)이고, 띠 안의 준위는 가늘게 라벨 없이 그린다. `style.band`는 `{ "fill": { ... }, "inner_width": 0.8 }`이다.
- 생략한 `style`은 기본값을 쓴다. 기본값과 같은 `style`, `show: "Main"`, 빈 목록, 0인 오프셋은 `getSeries`가 쓰지 않는다.
- 어떤 목록에도 개수 상한이 없다. 스트리밍 디스플레이는 이 시리즈를 거부한다.
- 피킹은 준위를 `"histogram_bin"`, 전이를 `"point"`, 라벨을 `"part"`(`"level"`·`"transition"`·`"limit"`·`"band"`)가 붙은 `"value_label"`로 돌려준다. 띠의 채움을 집으면 그 첫 준위로 답한다(#205). `pressEnergyLabel(series_id, part, index)`로 라벨을 선택하고 드래그하면 그 행의 `label_offset`이 바뀐다.
- 선택한 라벨의 `selectionDetails()`는 `part`와 `category_index`가 가리키는 행을 읽어 `index`, `part`, 행의 `id`, `label`(리치 텍스트 또는 `null`), 일반 문자열 `text`(또는 `null`), 드래그 `offset`을 돌려준다(#318). 범주형 `labels.text`는 보지 않는다.

## `Feynman` render_type

파인만 도표(#234)는 DataLess 시리즈다. 위상(꼭짓점, 전파자, 입자)을 시리즈 JSON에 담고, `x_column`·`y_column`은 빈 문자열로 두며 등록하는 컬럼이 없다.

```json
{
  "series_id": "bhabha",
  "label": null,
  "x_column": "",
  "y_column": "",
  "render_type": { "Feynman": {
    "vertices": [
      { "id": "e-", "role": "Incoming", "label": <RichText> },
      { "id": "e+", "role": "Incoming" },
      { "id": "v1" },
      { "id": "v2", "at": [0.75, 0.5] },
      { "id": "f-", "role": "Outgoing" },
      { "id": "f+", "role": "Outgoing" }
    ],
    "propagators": [
      { "id": "a", "from": "e-", "to": "v1", "particle": "Fermion" },
      { "id": "b", "from": "v1", "to": "e+", "particle": "Fermion" },
      { "id": "g", "from": "v1", "to": "v2", "particle": "Photon", "bend": 20 },
      { "id": "c", "from": "v2", "to": "f-", "particle": "Fermion" },
      { "id": "d", "from": "f+", "to": "v2", "particle": "Fermion" }
    ]
  } }
}
```

- 라벨은 `RichText` JSON이다. `richTextFromTex("$e^-$", { fontSize: 14 })`로 TeX에서 만든다.
- `role`을 생략하면 `"Internal"`이다. `at`을 생략한 꼭짓점은 자동 배치가 놓는다. 래퍼는 시리즈를 등록할 때 배치를 확정하므로 `getSeries`는 모든 꼭짓점의 `at`을 돌려준다. 시리즈를 직접 고친 뒤에는 `placeFeynmanVertices(series_id)`로 다시 확정한다.
- `particle`은 `"Plain"`, `"Fermion"`, `"AntiFermion"`, `"Photon"`, `"ChargedBoson"`, `"Gluon"`, `"Scalar"`, `"ChargedScalar"`, `"Ghost"`, `"Majorana"`, `"Graviton"`, `"DoubleLine"` 중 하나다. `from`과 `to`가 같으면 고리를 그린다.
- 생략한 `style`과 `layout`은 기본값을 쓰고, 기본값과 같으면 `getSeries`가 쓰지 않는다.
- `style.label_scale`(`0.25..=4`, 기본값 `1.5`)은 라벨을 저장된 `RichText` 크기의 몇 배로 그릴지 정한다. 측정, 배치, 그리기, 피킹, 선택 상자, 라벨 드래그, SVG·PDF 내보내기가 모두 이 크기를 쓰고, 저장된 라벨 크기는 바뀌지 않는다. 기본값이면 `getSeries`가 쓰지 않는다.
- 어떤 목록에도 개수 상한이 없다. 스트리밍 디스플레이는 이 시리즈를 거부한다.
- `pickPoint`는 꼭짓점을 `"feynman_vertex"`, 전파자를 `"feynman_propagator"`, 라벨을 `"part"`(`"vertex"`·`"propagator"`·`"momentum"`)가 붙은 `"feynman_label"`로 돌려준다. 행은 `index`다. `pressFeynman(series_id, kind, index, part)`로 고르고 드래그하면 꼭짓점이 움직이고(첫 드래그가 배치를 확정한다), 전파자가 휜다. 라벨은 값 라벨처럼 끌어 옮긴다. 플롯 밖의 커서는 아무것도 고르지 않는다.
- `picked_data`의 선택 종류는 `{"kind": "feynman_vertex", "series_id", "vertex_index"}`, `{"kind": "feynman_propagator", "series_id", "propagator_index"}`, `{"kind": "feynman_label", "series_id", "part", "index"}`다.

<a id="parallel-render_type"></a>

## `Parallel` render_type

A parallel coordinates series ([#141](https://github.com/shim9610/figgy/issues/141))
draws on a parallel chart (`"parallel": { "axes": [..] }` on the config, one
axis per category of `bottom_x`). `columns` names one registered column per
axis in the axes' order, and `x_column` / `y_column` are its first two;
`line` is the rows' colour and width (solid, linear, no `fill`), and
`color_column` (omitted when absent) colours each row by that column's
value through `colorbar`. Row `r` is the polyline through each column's
value placed on its axis's range; a row with a non-finite value breaks at
that axis.

```json
{
  "series_id": "flowers",
  "x_column": "sepal_l",
  "y_column": "sepal_w",
  "render_type": {
    "Parallel": {
      "columns": ["sepal_l", "sepal_w", "petal_l", "petal_w"],
      "line": { "line_style": "Solid", "line_color": { "r": 0.12, "g": 0.47, "b": 0.71, "a": 1.0 }, "line_width": 1.2 },
      "color_column": "species"
    }
  }
}
```

A picked row's `selectionDetails()` carries `index` (the row), `x`, `y`
(the first two columns' values), `values` (one value per axis, in order)
and `color_value` when mapped; `stepSelection(dx, 0)` walks the rows.
Each axis's tick labels are the element `parallel_axis_labels_<i>`, dragged
into the axis's `label_offset`.
On the chart config, `parallel.names_on_top` (default `false`, omitted)
places the axis names (`bottom_x`'s category labels) above the plot while
`bottom_x`'s line, ticks and title stay at the bottom, and
`parallel.label_backdrop` (a `Color`, omitted when absent) fills a box behind
every parallel axis tick label, the label's extents grown by 0.15 of its font
size on each side (`LABEL_BACKDROP_PAD`), so a label stays readable over the
rows (#357):

```json
{ "parallel": { "axes": [{ "min": 0.0, "max": 8.0 }], "names_on_top": true,
  "label_backdrop": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 0.8 } } }
```

<a id="trimesh-render_type"></a>

## `TriMesh` render_type

A triangle mesh series ([#210](https://github.com/shim9610/figgy/issues/210))
draws a field over triangles the host gives. `x_column` / `y_column` are the
vertex coordinates (and `z_column` the vertex height on a 3D chart);
`triangles` names a triangle index column registered with
`registerTriangles(id, Uint32Array)`, three vertex rows per triangle;
`values` names the value column and whether its values sit at the
`"Vertices"` or the `"Faces"`. `fill`, `contour` and `surface` are the
heatmap's, each omitted when absent, and the colours come from `colorbar`.

```json
{
  "series_id": "pressure",
  "x_column": "node_x",
  "y_column": "node_y",
  "render_type": {
    "TriMesh": {
      "triangles": "elements",
      "values": { "column": "cp", "at": "Vertices" },
      "fill": { "mode": "Continuous", "shading": "Interpolated", "opacity": 1.0 },
      "contour": {
        "levels": [-1.0, -0.5, 0.0, 0.5],
        "line": { "line_style": "Solid", "line_color": { "r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0 }, "line_width": 1.0 }
      }
    }
  }
}
```

Vertex values are shaded `"Interpolated"` and face values `"Flat"`;
contour lines need vertex values and take no `labels`; `surface` takes no
`color_matrix`. Polar, ternary and parallel charts refuse the kind, and a
3D chart needs `z_column` and a continuous fill. A picked triangle is the
`"mesh_triangle"` selection ([above](#데이터-종류별-선택-표시picked_data)).

`pickData(x, y, d)` answers a triangle as
`{ "kind": "mesh_triangle", "source_id", "series_id", "triangle_index",
"vertex_index", "distance_px" }` (`vertex_index` is the vertex nearest the
cursor) and a stroke over it as a `"contour_level"` whose `x_index` is the
triangle. With a `"mesh_triangle"` selection, `selectionDetails()` reports
`index` (the triangle), `vertices` (its three vertex indices, read from the
triangle index column), `x` and `y` (their coordinates), `values` (their
values) or, for face values, `value` (the triangle's), and `at`
(`"Vertices"` or `"Faces"`).

On a 3D chart (`"view_3d"`) the mesh draws as a surface over its triangles:
the series names its vertex heights in `"z_column"` (rejected when absent),
`"surface"` holds the look (no `color_matrix`), and the contours draw on the
box floor. A pick answers the triangle the pixel shows, or a floor contour,
and the picked triangle's `selectionDetails()` also carries `z` (the three
vertex heights).

<a id="tree-render_type"></a>

## `Tree` render_type

A tree series ([#646](https://github.com/shim9610/figgy/issues/646)) draws
a rooted tree or a forest: a phylogram, a cladogram or a clustering
dendrogram. Register its topology with `registerTree(id, Uint32Array)`: one
row per node in pre-order (every node before its children), each the row of
its parent or `0xFFFFFFFF` for a root. The series names that tree column in
its leaf-axis slot (`y_column` when `depth_axis` is `"X"`, the default;
`x_column` when it is `"Y"`) and, in the depth-axis slot, an ordinary
column holding each node's distance from the root or, for a dendrogram,
its merge height. With `"depth": "Topology"` the depth is the node's edge
count from its root and the distance slot may be `""`.

The host computes the data (the topology, the distances, the leaf order);
the renderer only places it: the `r`-th leaf in row order sits at `r` on
the leaf axis, so a heatmap whose rows follow the same order lines up with
the leaves, and an internal node sits at the midpoint of its first and
last child. Nothing is reordered.

```json
{
  "series_id": "phylo",
  "x_column": "distance",
  "y_column": "nodes",
  "render_type": {
    "Tree": {
      "line": { "line_style": "Solid", "line_color": { "r": 0.1, "g": 0.1, "b": 0.1, "a": 1.0 }, "line_width": 1.5 },
      "shape": "Elbow",
      "align_tips": true,
      "nodes": { "on": "Internal", "radius_px": 3.0 },
      "collapsed": [4],
      "wedge_color": { "r": 0.2, "g": 0.4, "b": 0.8, "a": 0.4 }
    }
  }
}
```

| Field | Meaning |
|---|---|
| `line` | The edges' stroke: solid, linear, no fill. |
| `shape` | `"Elbow"` (default): along the leaf axis at the parent's depth, then along the depth axis. `"Slanted"`: straight from the parent. |
| `depth` | `"Distance"` (default): the distance column's value. `"Topology"`: the edge count from the root. |
| `depth_axis` | `"X"` (default): depth along `bottom_x`. `"Y"`: depth along `left_y` (a dendrogram on its leaves, or a circular tree on a polar chart). |
| `align_tips` | Extends each leaf to the deepest tip, in the same stroke. |
| `nodes` | Dots: `on` (`"All"`, `"Leaves"` or `"Internal"`), `radius_px` and an optional `color`. |
| `collapsed` | Rows of collapsed nodes, strictly ascending: each draws a wedge over its leaves out to its clade's deepest node in place of its clade. Positions do not move. A row past the tree is an error. |
| `wedge_color` | The wedges' fill; the line colour, faded, when absent. |
| `node_colors` | `{ "table": [Color, ...], "column": "id" }`: colours by node (#664). Row `v` of `column` (registered like any column) is node `v`'s index into `table`; its edge, its dot (unless `nodes.color` is set) and its collapsed wedge (unless `wedge_color` is set, faded) take that colour. A code past the table or not a whole number, and a node past the column, keep the series' colours. The host computes the codes (a clade's nodes share one). |
| `tip_leaders` | A line style (`DataLineStyleConfig`; linear, no fill; dashes allowed): leaders to the tip names (#664). Each leaf's extension to the deepest tip is drawn in this style instead of the edges' (with or without `align_tips`). The names are the leaf categories on the opposite axis, moved to the deepest tip with its `cross_at` (the host's value) and `"label_place": "Line"`. |

On a polar chart with `"depth_axis": "Y"` the leaves run round the angle
axis (give it one category per leaf) and the depth along the radius; the
elbows' leaf-axis legs are arcs. A pick answers the node whose edge or dot
is nearest as a `"point"` (`point_index` the row); the picked node's whole
subtree is redrawn in the selection's colour. `selectionDetails()` carries
`index` (the row) and `distance` (the distance column's value, `null` for
a cladogram without one); `stepSelection(dx, 0)` walks the rows in
pre-order. Streamed tree columns are refused, and the vector SVG export
refuses tree series.

## Genomic axes (`genomic`)

`AxisOptions.genomic` ([#645](https://github.com/shim9610/figgy/issues/645))
makes `bottom_x` or `left_y` of a rectangular chart, or the angle axis of a
polar one, a genomic coordinate axis: named segments (chromosomes, contigs)
laid end to end. Each series that draws on it names, next to its position
column, a segment column (`x_segment_column` or `y_segment_column`) holding
each row's segment index; the row is drawn at the segment's start plus its
position.

```json
{
  "bottom_x": {
    "genomic": {
      "segments": [
        { "name": "chr1", "length": 248956422.0 },
        { "name": "chr2", "length": 242193529.0 }
      ],
      "gap_fraction": 0.004
    }
  }
}
```

```json
{ "series_id": "snps", "x_column": "pos", "y_column": "logp", "x_segment_column": "chr", "render_type": { "Scatter": { "scatter": { … } } } }
```

| Field | Meaning |
|---|---|
| `segments` | Every segment the data may name, by index: `name` and `length` in base pairs (finite, positive). Any number. |
| `order` | The drawing order as segment indices, each at most once; a segment left out is hidden. Omitted: table order. |
| `gap_fraction` | The space after each drawn segment, a fraction of the drawn length in `0..1`. Omitted at 0. |
| `rows` | Stacked rows (#668), each `{ "segments": [indices] }` drawn at `y = r`; replaces `order`. Omitted: one row. |
| `row_scale` | `"Shared"` (default, omitted): a base pair is as wide in every row. `"Fill"`: each row stretched to the widest. |
| `compress` | A compressed display (#670): kept intervals at full scale, the spans between them narrowed (sashimi plots). Omitted: every base pair alike. |

The axis is linear and takes no categories, breaks or unit; streamed series
refuse it. Labels name each segment at its midpoint, and a range inside one
segment ticks positions in Mb, kb or bp. Picks and hover report the
segment and the position.

## `TileMatrix` render_type

A tile matrix ([#648](https://github.com/shim9610/figgy/issues/648)) draws
a glyph in cells of two categorical axes: oncoprints, clustered heatmaps,
dot plots, UpSet membership matrices and sequence alignments. `x_column` and
`y_column` hold each entry's category indices (or are `""` with
`dense_columns`), and `glyph_column` each entry's index into `glyphs`.

```json
{
  "series_id": "onco",
  "x_column": "onco.sample",
  "y_column": "onco.gene",
  "render_type": {
    "TileMatrix": {
      "glyphs": [
        { "name": "Amplification", "shape": "Rect", "bounds": [0.0, 0.0, 1.0, 1.0], "color": { "r": 0.78, "g": 0.12, "b": 0.12, "a": 1.0 } },
        { "name": "Missense", "shape": "Rect", "bounds": [0.0, 0.33, 1.0, 0.67], "color": { "r": 0.12, "g": 0.47, "b": 0.12, "a": 1.0 } },
        { "name": "A", "shape": { "Letter": "A" }, "bounds": [0.0, 0.0, 1.0, 1.0], "color": { "r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0 } }
      ],
      "glyph_column": "onco.glyph",
      "background": { "r": 0.87, "g": 0.87, "b": 0.87, "a": 1.0 },
      "cell_gap": [1.5, 3.0]
    }
  }
}
```

| Field | Meaning |
|---|---|
| `glyphs` | The glyph table, at least one: `name` (the legend's text), `shape` (`"Rect"`, `{ "Marker": ScatterShape }` or `{ "Letter": "A" }`), `bounds` (`[x0, y0, x1, y1]` inside the cell, `0..1`), `color` and an optional `outline` (`{ "color", "width" }`). |
| `glyph_column` | Each entry's glyph index (`u32`); omitted: glyph 0. An index past the table draws nothing. |
| `dense_columns` | A dense layout's column count: entries fill the grid row by row and `x_column` / `y_column` are `""`. |
| `color_map` | Colour each entry by a value column through `Config.colorbar`, as a heatmap. |
| `size_map` | `{ "column", "domain_min", "domain_max", "min_fraction", "max_fraction" }`: size each glyph box by a value column (dot plots). |
| `background` | A fill under every cell of the grid (the grey cells of an oncoprint). |
| `cell_gap` | The gap between cells, `[across x, across y]`, logical pixels `0..=64`. Omitted at `[0, 0]`. |
| `letter_min_px` | The smallest glyph box, in device pixels, at which a `Letter` glyph draws (default 8, omitted). |

Several entries may share a cell and draw in entry order. A pick reports the
entry's row; the cell's category order is the axes' `category_order`.

## `Ribbon` render_type

A ribbon series ([#649](https://github.com/shim9610/figgy/issues/649)) joins
two intervals per row with a band or an arc: synteny links, structural
variants, splice junctions. Each end names its start and optional end
columns, a lane (a fixed value or a column on the axis across) and, on a
genomic axis, a segment column.

```json
{
  "series_id": "links",
  "x_column": "",
  "y_column": "",
  "render_type": {
    "Ribbon": {
      "source": { "start": "s0", "end": "s1", "lane": { "Fixed": 0.0 } },
      "target": { "start": "t0", "end": "t1", "lane": { "Column": "lane" }, "segment": "seg" },
      "mode": "Band",
      "color": { "r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0 },
      "width": 1.5,
      "outline": { "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0 }, "width": 1.0 },
      "curvature": 0.5,
      "arc_side": "Negative",
      "weight": "w"
    }
  }
}
```

`mode` is `"Band"` (filled between the two intervals) or `"Stroke"` (an
arc of `width` logical pixels); `along` (`"X"` default, or `"Y"`) is the
axis the intervals lie on; `color_map` and `size_map` colour and size by a
column; `arc_side` (`"Positive"` or `"Negative"`) chooses the side of its
lane an arc bulges to (`"Positive"`, the default, bulges toward larger lane
values). With `flow` (`{ "column": "<flow id>", "part": … }`), the series
draws the nodes or the links of a flow column (`registerFlow`): the nodes'
part carries a `Sankey` or a `Chord` layout (#678, #677). The full field
list is `FiggyRibbonSeries` in `figgy-types.d.ts`.

## `Polygons` render_type

Filled polygons ([#650](https://github.com/shim9610/figgy/issues/650)):
`x_column` is a ragged column (`registerRagged`) holding every vertex's x,
one group per polygon, and `y_column` every vertex's y. A NaN vertex starts
another ring; rings fill by the even-odd rule, so holes work.

```json
{
  "series_id": "cells",
  "x_column": "cell.x",
  "y_column": "cell.y",
  "render_type": {
    "Polygons": {
      "color": { "r": 0.35, "g": 0.35, "b": 0.35, "a": 1.0 },
      "color_by": { "Value": { "column": "cell.score" } },
      "fill_opacity": 0.8,
      "outline": { "width_px": 0.5 }
    }
  }
}
```

`color_by` is `"Single"` (default, omitted: `color`), `{ "Value": {
"column" } }` (one value per polygon through `Config.colorbar`) or
`{ "Category": { "column", "categories": [{ "name", "color" }] } }` (one
code per polygon). `outline` is `{ "width_px", "color"?, "opacity"? }`; its
colour defaults to the fill's. A pick reports the polygon as `"polygon"`
with its `polygon_index`.

## `Fish` render_type

A fish or Muller plot ([#674](https://github.com/shim9610/figgy/issues/674)):
`x_column` holds the times and `y_column` is a fish column (`registerFish`:
one row per clone in pre-order, its parent and its fraction at each time).
The renderer lays the clones out; the fractions are the host's.

```json
{ "series_id": "clones", "x_column": "weeks", "y_column": "clones.fish", "render_type": { "Fish": { "color": { "r": 0.35, "g": 0.35, "b": 0.35, "a": 1.0 }, "layout": "Stacked" } } }
```

`layout` is `"Centered"` (default, omitted: a fish plot) or `"Stacked"`
(a Muller plot); `color_by`, `fill_opacity` and `outline` are the polygon
series' fields. Clones pick as `"polygon"` with the clone row as
`polygon_index`.

## `Edges` render_type

Network edges ([#669](https://github.com/shim9610/figgy/issues/669)):
`x_column` and `y_column` hold each edge's source and target rows (whole
numbers, `u32` or `f32` columns) of the scatter series `nodes` in the same
layer. Each edge reads its end points from the node columns and is cut at
their markers.

```json
{
  "series_id": "activates",
  "x_column": "act.source",
  "y_column": "act.target",
  "render_type": {
    "Edges": {
      "nodes": "proteins",
      "color": { "r": 0.12, "g": 0.12, "b": 0.12, "a": 1.0 },
      "width_px": 1.6,
      "head": "Arrow",
      "head_length_px": 9.0,
      "head_width_px": 8.0,
      "gap_px": 1.5
    }
  }
}
```

`head` is `"None"` (default), `"Arrow"` or `"Bar"`; `bend` curves an edge
(a fraction of its length); `gap_px` is the space left before a marker;
`color_map` and `width_map` colour and size edges by a column.

## `ChannelImage` render_type

A multichannel (fluorescence) image ([#662](https://github.com/shim9610/figgy/issues/662)):
one grayscale matrix per channel on one lattice, each mapped from its
`window` to black..`color`, raised to `gamma`, and added. No colour bar.

```json
{
  "series_id": "cells",
  "x_column": "hx",
  "y_column": "hy",
  "render_type": {
    "ChannelImage": {
      "channels": [
        { "name": "DAPI", "matrix": { "columns": ["m0", "m1"], "orientation": "ColumnsAreX", "grid_layout": "Edges" }, "color": { "r": 0.0, "g": 0.0, "b": 1.0, "a": 1.0 }, "window": [100.0, 3000.0], "gamma": 0.8 },
        { "matrix": { "columns": ["m0", "m1"], "orientation": "ColumnsAreX", "grid_layout": "Edges" }, "color": { "r": 0.0, "g": 1.0, "b": 0.0, "a": 1.0 }, "window": [80.0, 1500.0], "visible": false }
      ]
    }
  }
}
```

`gamma` is omitted at 1, `visible` at `true`; `shading` and `opacity` are
the field's. A window, gamma, colour or visibility edit uploads nothing.
The rendering is described in
[CONFIG.md](../renderer/CONFIG.md#channel-images-fluorescence).

<a id="monotonicline-render_type"></a>

## `Cartoon` render_type

A cartoon series ([#562](https://github.com/shim9610/figgy/issues/562))
draws the residue trace of proteins and nucleic acids on a 3D chart
(`view_3d`): a coil tube, helices as a ribbon or a cylinder, strands as flat
arrows and nucleic-acid backbones as a tube. `x_column`, `y_column` and
`z_column` hold one trace atom per residue (Cα, or P or C4′), in chain
order. `structure` names a column of secondary-structure codes the host
assigns: `0` coil, `1` helix, `2` strand, `3` nucleic; any other value draws
as coil. `chain` (optional) keeps the trace from joining residues of
different chains; `residue` and `value` are read by the `"Residue"` and
`"Value"` colours (the latter through `colorbar`).

```json
{
  "series_id": "protein",
  "label": null,
  "x_column": "ca_x",
  "y_column": "ca_y",
  "z_column": "ca_z",
  "render_type": { "Cartoon": {
    "structure": "ss",
    "chain": "chain",
    "style": { "helix": "Cylinder", "color": "Chain" }
  } }
}
```

- `style` (omitted: the default) has `helix` (`"Ribbon"` or `"Cylinder"`),
  `color` (`"Structure"`, `"Chain"`, `"Residue"`, `"Value"` or
  `{ "Uniform": <Color> }`), the lengths `tube_radius` (0.3),
  `ribbon_width` (1.6), `ribbon_thickness` (0.4), `arrow_width` (2.6),
  `cylinder_radius` (2.0) and `nucleic_radius` (0.8) in data units on
  `bottom_x`, and `material`, `gloss` and `emphasis_brightness` as a
  molecule's. A partial `style` fills the rest from the default.
- The box axes are linear. No count limit on residues or chains; a
  streamed column is refused.
- A residue picks as a `"point"` (`point_index` is its row), and
  `stepSelection` moves along the residues. Nucleic-acid bases and ligands
  are a `"Molecule"` series beside the cartoon.

## `MonotonicLine` render_type

A monotonic-x line series ([#271](https://github.com/shim9610/figgy/issues/271))
draws one channel of a group of evenly spaced samples,
`x = start + i × interval`, through its M4 envelope: per pixel column the
first, lowest, highest and last sample. `group` names the group whose
source the monotonic calls supply, `channel` (`0`-based) the channel of that
source the series draws, and `line` is the line style
(`DataLineStyleConfig`). The samples are never in the document and never
registered as columns: the host lends them to `setMonotonic` and
`appendMonotonic` (and to `resizeMonotonic`, `fitLayout` and the
`export_*_monotonic` calls) as typed arrays; see
[Monotonic-x lines](../renderer/WASM.md#monotonic-lines) in the WASM guide.
`x_column` / `y_column` are the two columns the renderer keeps the
drawn envelope in, `<series_id>.monotonic.x` and `<series_id>.monotonic.y`
by convention (`SeriesConfig::monotonic_line`): the renderer writes them,
a host cannot write or remove them, and no other series may read them.

```json
{
  "series_id": "ch0",
  "label": null,
  "x_column": "ch0.monotonic.x",
  "y_column": "ch0.monotonic.y",
  "render_type": {
    "MonotonicLine": {
      "group": "daq",
      "channel": 0,
      "line": {
        "line_style": "Solid",
        "line_color": { "r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0 },
        "line_width": 2.0
      }
    }
  }
}
```

The line is linear (`interpolation` omitted or `"Linear"`) and `group` is
not empty. Its `fill` is omitted (no fill) or a fill to a baseline,
`{ "ToBaseline": 0.0 }`, drawn from the envelope the line draws, with
`fill_color` as on an x-y line
([#532](https://github.com/shim9610/figgy/issues/532)); a fill to another
series (`ToSeries`) is refused (`monotonic_fill`). The chart's x axis must be linear, numeric and
unbroken on a rectangular 2D chart: a logarithmic, probability,
categorical or broken x axis, and polar, ternary, parallel and 3D charts,
are refused. Monotonic series live
only in a monotonic chart (`setMonotonicDocument(config, series)`); the
general chart's `setSeries` refuses them (`monotonic_general_chart`), and a
streamed display refuses them too. A monotonic chart takes no Feynman
series (`monotonic_feynman`).

`pickData(x, y, d)` answers a kept point of the envelope as a `"point"`
whose `point_index` is the logical sample index (sample `i` of the group);
`setPickedData` stores the same `{ "kind": "point", "series_id",
"point_index" }` ref. `selectionDetails()` reports `index`, `x` and `y`,
read from the envelope, and `stepSelection(dx, dy)` walks the kept points.
A sample the envelope does not keep has no highlight.

<a id="radar-render_type"></a>

## `Radar` render_type

레이더 시리즈는 극좌표 차트(`polar`)의 범주형 각도 축 위에서 위치 컬럼(`0, 1, …, n - 1`)을 `x_column`으로,
범주마다 값 하나를 담은 컬럼을 `y_column`으로 읽어 마지막 범주에서 첫 범주로 닫는 외곽선을 그린다. NaN 값에서는
외곽선과 채움이 끊긴다. `style`과 `labels`는 항상 기록한다. `style`의 `line_width_px`, `fill`, `marker`,
`marker_size_px`는 값이 없으면 `null`로 기록하고 기본값(선 굵기 2, 색의 25% 불투명 채움, `"Circle"` 표식,
표식 크기 7)을 쓴다. `fill_opacity`는 없으면 생략한다. `marker`는 `"None"`, `"Circle"`,
`"Square"`, `labels.placement`는 `"None"`, `"Values"`, `"Emphasized"`이며 `labels.text`와 `labels.offsets`는 비어 있으면 생략한다.
극좌표의 `interpolation`은 `"Chord"`여야 하고 레이어마다 둘 수 있는 레이더 시리즈 수에는 상한이 없다.

```json
{
  "series_id": "v1",
  "x_column": "radar.positions",
  "y_column": "radar.values.v1",
  "render_type": {
    "Radar": {
      "color": { "r": 0.25, "g": 0.56, "b": 0.82, "a": 1.0 },
      "style": {
        "line_width_px": 2.0,
        "fill": null,
        "marker": "Circle",
        "marker_size_px": null,
        "fill_opacity": 0.25
      },
      "labels": { "placement": "Values", "decimals": 1, "value_suffix": "", "text": ["6.0", "8.0", "4.0"] }
    }
  }
}
```

`FiggyChart.setRadarDocument(document)`는 이전 형식인 `RadarChart` 문서를 이 형식으로 읽는다. 선택한 꼭짓점의
`selectionDetails()`에는 `category_id`, `category_label`이 더해지고, `stepSelection(dx, dy)`는 시리즈의
꼭짓점과 레이더 시리즈 사이를 옮긴다. `labels.text`는 꼭짓점 바깥쪽 바큇살 방향에 그리고, `labels.offsets`(범주마다
`[dx, dy]` 논리 픽셀)는 라벨을 끌어 옮긴 거리다. 두 키가 없는 문서도 그대로 읽고 쓴다.

## `Vector` render_type의 전체 형식

점 벡터(`Points`)와 격자 벡터(`Grid`)의 `render_type` 값 예다. 최상위 키 `flow`와 `gradient`는 예시를 구분하는 이름이다. 두 형식 모두 시리즈의 `x_column` / `y_column`이 화살표의 기준점이다. `Points`의 `u` / `v`는 기준점 컬럼과 인덱스가 맞는 컬럼이고, `Grid`의 `u` / `v`는 히트맵 행렬과 같은 방식으로 좌표 컬럼 위에 선언한 격자다. `flow`에는 선택 키를 모두 적었다(`w`는 3D 차트에서만 읽으므로 뺐다). `gradient`는 `getSeries()`가 반환하는 형태로, `pivot`은 기본값 `"Tail"`이어도 기록하고 `0.0`인 `min_length_px`는 생략한다. 벡터는 정밀 모드에서만 그리며 스트리밍 소스는 오류로 거부한다. 키별 생략 규칙과 `color_map` 조건은 [serde의 JSON 표현 규칙](#serde-표현-규칙-json을-읽을-때-알아야-할-것), 필드 의미는 [벡터장](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#벡터장)을 참고한다.

```json
{
  "flow": {
    "Vector": {
      "components": { "Points": { "u": "u", "v": "v" } },
      "style": {
        "color": { "r": 0.1, "g": 0.15, "b": 0.25, "a": 1.0 },
        "width_px": 1.8,
        "scale": { "Pixels": { "px_per_unit": 12.0 } },
        "pivot": "Middle",
        "head_length_px": 7.0,
        "head_width_px": 6.0,
        "min_length_px": 2.0,
        "color_map": { "Column": "speed" }
      }
    }
  },
  "gradient": {
    "Vector": {
      "components": {
        "Grid": {
          "u": { "columns": ["gu0", "gu1", "gu2"], "orientation": "ColumnsAreX", "grid_layout": "Centers" },
          "v": { "columns": ["gv0", "gv1", "gv2"], "orientation": "ColumnsAreX", "grid_layout": "Centers" }
        }
      },
      "style": {
        "color": { "r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0 },
        "width_px": 1.6,
        "scale": { "Data": { "factor": 0.35 } },
        "pivot": "Tail",
        "head_length_px": 6.0,
        "head_width_px": 5.0,
        "color_map": { "Grid": { "columns": ["s0", "s1", "s2"], "orientation": "ColumnsAreX", "grid_layout": "Centers" } }
      }
    }
  }
}
```

## `Streamlines` render_type

호스트가 적분한 유선의 `render_type` 값 예다. 시리즈의 `x_column` / `y_column`에 모든 유선을 담고 유선 사이에 NaN 행을 둔다. `color_map`의 컬럼은 좌표 컬럼과 인덱스가 맞아야 한다. `arrows`와 `color_map`이 없는 문서는 두 키를 생략한 채 그대로 읽고 쓴다. 유선은 정밀 모드에서만 그리며, 극좌표 차트와 스트리밍 소스는 오류로 거부한다. 필드 의미는 [유선](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#유선)을 참고한다.

```json
{
  "Streamlines": {
    "line": {
      "line_style": "Solid",
      "line_color": { "r": 0.16, "g": 0.16, "b": 0.16, "a": 1.0 },
      "line_width": 1.4
    },
    "arrows": { "spacing_px": 70.0, "head_length_px": 9.0, "head_width_px": 8.0 },
    "color_map": { "column": "speed" }
  }
}
```

`stepSelection(dx, dy)`는 선 시리즈처럼 꼭짓점을 옮기며 NaN 구분 행도 꼭짓점으로 센다. 선이나 머리를 `pickPoint`로 누르면 그 선분의 가까운 끝점이 돌아온다.

## 스템 (`stem`)

마커를 그리는 xy 종류 여덟 가지(`Scatter`, `ScatterLine`, `ScatterErrorbar*`, `LineScatterErrorbar*`)는 선택 키 `stem`을 받는다(#206). 기준선에서 점마다 선을 하나씩 그리며, 스템 플롯이나 롤리팝 차트가 된다. `stem`이 없는 문서는 키를 생략한 채 그대로 읽고 쓴다. `direction`은 기본값 `"Vertical"`, `line_style`은 기본값 `"Solid"`이며 둘 다 기본값이면 생략한다. `"Line"`에는 키가 없다(스템은 마커와 함께 그린다). 극좌표, 3D 차트, 스트리밍 소스는 오류로 거부한다. 필드 의미는 [스템](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#스템)을 참고한다.

```json
{
  "Scatter": {
    "scatter": {
      "point_color": { "r": 0.1, "g": 0.3, "b": 0.8, "a": 1.0 },
      "point_shape": "CircleFilled",
      "point_size": 6.0
    },
    "stem": {
      "baseline": 0.0,
      "direction": "Horizontal",
      "color": { "r": 0.4, "g": 0.4, "b": 0.4, "a": 1.0 },
      "width": 1.5,
      "line_style": "Dash"
    }
  }
}
```

스템을 누르면 그 점을 고른다. `pickPoint`와 `pickData`는 점의 인덱스를 돌려주고, `stepSelection(dx, dy)`는 점 시리즈처럼 움직이며, `selectionDetails()`는 `x`와 `y`만 알려 준다.

<a id="get_series-전체-형태--최대-변형-예시"></a>

## 모든 오차 방향을 포함한 `getSeries()` 전체 형식

`LineScatterErrorbarXY`, 대칭·비대칭 `ErrorRef`, 라벨을 모두 포함한 시리즈 하나의 예다. 기본값이면 생략하는 `point_color_map`, `point_size_map`과 선 스타일의 `fill`, `fill_color`, `interpolation`은 이 예에 없다. 다른 시리즈 종류는 해당 종류에 필요한 필드만 사용한다.

<!-- schema-sync: name=series -->
```json
[
  {
    "series_id": "example",
    "source_id": "source-a",
    "label": {
      "segments": [
        {
          "text": "V",
          "bold": false,
          "italic": false,
          "underline": false,
          "superscript": false,
          "subscript": false,
          "greek": false
        },
        {
          "text": "0",
          "bold": false,
          "italic": false,
          "underline": false,
          "superscript": false,
          "subscript": true,
          "greek": false
        }
      ],
      "color": {
        "r": 0.0,
        "g": 0.0,
        "b": 0.0,
        "a": 1.0
      },
      "font_size": 14.0,
      "font": ""
    },
    "x_column": "x",
    "y_column": "y",
    "render_type": {
      "LineScatterErrorbarXY": {
        "scatter": {
          "point_color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "point_shape": "CircleFilled",
          "point_size": 4.0,
          "point_style_table": [
            {
              "point_color": {
                "r": 0.9019608,
                "g": 0.22352941,
                "b": 0.27450982,
                "a": 1.0
              },
              "point_shape": "CircleFilled",
              "point_size": 5.0
            },
            {
              "point_color": {
                "r": 0.11372549,
                "g": 0.20784314,
                "b": 0.34117648,
                "a": 1.0
              },
              "point_shape": "DiamondFilled"
            }
          ],
          "point_style_index_column": "style_index",
          "point_style_overrides": [
            {
              "index": 3,
              "point_shape": "StarFilled",
              "point_size": 7.0
            }
          ]
        },
        "line": {
          "line_style": "Solid",
          "line_color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "line_width": 2.0
        },
        "err_x": {
          "Asymmetric": {
            "lower": "ex_lo",
            "upper": "ex_hi"
          }
        },
        "err_y": {
          "Symmetric": {
            "column": "ey"
          }
        },
        "err_style": {
          "error_bar_color": {
            "r": 0.0,
            "g": 0.0,
            "b": 0.0,
            "a": 1.0
          },
          "error_bar_width": 1.0,
          "error_bar_cap_size": 3.0,
          "cap_width": 1.0,
          "error_bar_style_table": [
            {
              "error_bar_color": {
                "r": 0.8509804,
                "g": 0.14117648,
                "b": 0.14117648,
                "a": 1.0
              },
              "error_bar_width": 2.0
            },
            {
              "error_bar_cap_size": 6.0,
              "cap_width": 2.0
            }
          ],
          "error_bar_style_index_column": "err_style_index",
          "error_bar_style_overrides": [
            {
              "index": 2,
              "error_bar_color": {
                "r": 0.11372549,
                "g": 0.20784314,
                "b": 0.34117648,
                "a": 1.0
              },
              "cap_width": 3.0
            }
          ]
        }
      }
    }
  }
]
```

오차 막대와 산점도의 스타일 매핑은 독립적이다. `error_bar_style_index_column`은 `error_bar_style_table`의 행을 선택하며, `error_bar_style_overrides`는 원본 점 인덱스로 특정 값만 덮어쓴다. 정밀 모드에서 색·몸통 두께·끝선 절반 길이·끝선 두께에 적용하며 다른 렌더링 스타일은 이 매핑을 무시한다.
