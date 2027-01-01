# figgy

[![Rust packages](https://github.com/shim9610/figgy/actions/workflows/ci.yml/badge.svg)](https://github.com/shim9610/figgy/actions/workflows/ci.yml)

**wgpu로 그리는 Rust 차트 라이브러리입니다.** 과학 데이터 그래프와 다양한 스타일의 차트를
만들고, PNG로 출력하거나 직접 만든 애플리케이션에 넣어 편집할 수 있습니다.

**[웹에서 사용해 보기 → figgyplot.com](https://figgyplot.com/)**

[빠른 시작](#빠른-시작) · [문서](#문서) · [English](README.md)

이 문서는 한국어 안내 페이지입니다. 갤러리 이미지, 차트 종류 표, 예제 실행 명령 전체는
[영문 README](README.md)에 있습니다.

- [갤러리](README.md#gallery): 차트를 종류별 썸네일로 모았습니다. 썸네일을 누르면 큰 그림과 설명, 실행 명령이, 큰 그림을 누르면 그 그림을 그리는 예제 코드가 열립니다.
- [차트 종류](README.md#chart-types): 차트별 입력 데이터와 안내 문서.
- [예제 목록](crates/renderer/examples/README.md): 그림마다 그리는 함수와 다시 만드는 명령.

## 빠른 시작

**Rust 1.99 이상**과 정상 동작하는 GPU 드라이버가 필요합니다. 저장소의 툴체인은 1.99.0으로
고정했습니다.

crates.io의 최신 릴리스는 figgy-renderer 0.19.8(figgy-model 0.13.4)입니다. 이 문서와 안내 문서는
`master` 브랜치의 0.20.0-beta.2(figgy-model 0.14.0-beta.2)을 설명하며, 0.20은 아직 crates.io에
올라가지 않았습니다. 애플리케이션의 `Cargo.toml`에 다음 의존성을 추가합니다.

```toml
[dependencies]
renderer = { package = "figgy-renderer", version = "0.19" }
```

저장소의 기본 브랜치 `master`로 빌드하려면 `version` 대신
`git = "https://github.com/shim9610/figgy"`를, 로컬에 받은 저장소를 쓰려면 애플리케이션 기준 경로인
`path = "../figgy/crates/renderer"`를 지정합니다. 아래 0.20 생물학 차트는 0.20이 crates.io에
올라가기 전까지 이 방법으로만 쓸 수 있습니다.
0.18용 코드에서 바꿔야 할 부분은 [변경 이력](CHANGELOG.md)의 0.19 항목에 있습니다.

[영문 README의 빠른 시작](README.md#quick-start) 코드를 `src/main.rs`에 복사하고
`cargo run`을 실행하면 창을 열지 않고 `line.png`를 만듭니다.
`figgy-renderer`는 Cargo 패키지 이름이고 Rust 코드에서는 `renderer`로 가져옵니다.

예제의 흐름은 다음과 같습니다.

1. `Renderer::headless_blocking(renderer::HeadlessOptions::new())`으로 GPU 장치와 `Renderer`를 만듭니다.
2. `x`와 `y` 컬럼을 등록합니다.
3. 차트 제목과 선 스타일을 정하고 `fit_ranges`로 축 범위를 데이터에 맞춥니다.
   y축 제목의 `$…$`는 수식으로 그려집니다.
4. `save_blocking`으로 저장합니다. 파일 확장자(`.png`, `.svg`, `.pdf`)가 형식을 정합니다.

축 범위를 직접 정하는 같은 차트는 [최소 선 그래프 예제](crates/renderer/examples/line.rs)에 있습니다.

픽셀이나 PNG 바이트가 필요하면 `export_rgba_blocking`이나 `export_png_blocking`을 씁니다.
자기 창에 figgy를 넣는 애플리케이션은 `wgpu = "30"` 의존성을 추가하고 `RendererDevice`로 장치를 공유합니다.
실제 데이터를 쓰려면 예제의 벡터를 바꾸거나
[`ColumnSource`](crates/renderer/USAGE.md#columnsource--데이터-어댑터-트레이트)를 구현하면 됩니다.

저장소 루트에서 예제를 바로 실행할 수도 있습니다.

```bash
cargo run --locked -p figgy-renderer --example line
```

한글을 그리려면 시스템에 한글 글꼴이 있거나 `renderer::register_font_bytes`로
글꼴을 등록해야 합니다. 내장 글꼴(Liberation Sans, Dewdrop Pen)에는 한글이 없고,
WebAssembly에서는 시스템 글꼴을 찾지 않습니다.

내장 글꼴은 기본 기능(`font-sans`, `font-math`, `font-handwritten`)으로 들어가며 모두 합쳐 약 3 MB입니다.
직접 글꼴을 등록하는 프로그램은 `default-features = false`로 끄고 필요한 기능만 켤 수 있습니다.
어떤 글꼴로도 그릴 수 없는 텍스트는 빈 상자 대신 `FiggyError::NoFont` 오류가 됩니다.
대시보드용 글꼴 Figgy Dashboard Sans는 선택 기능 `font-dashboard`로 켜며 기본값은 꺼져 있습니다.
`dashboard`와 `dashboard-dark` 테마가 이 글꼴을 쓰고, 기능을 켜지 않으면 기본 글꼴로 대신 그립니다.

기존 프로그램과 GPU 장치를 공유할 때는 **wgpu 30**을 사용합니다.
렌더러는 GUI 프레임워크에 의존하지 않습니다. egui 예제는 자체 `Cargo.lock`을 가진 별도 크레이트
[`examples/egui`](examples/egui/README.md)에 있습니다.

## 0.20 생물학·유전체 차트

0.20은 생물학 차트를 위한 부품을 더했습니다. 유전체 좌표축(염색체를 이어 붙인 축), 계통수와
덴드로그램, 플롯 옆에 붙는 트랙, 타일 행렬(oncoprint, UpSet, 다중 서열 정렬), 리본과 호(Sankey,
chord, synteny), 다각형과 fish/Muller 그림, 네트워크, 형광 채널 이미지, Hi-C·PAE 행렬, 차트끼리
연결되는 올가미·박스 선택이 있습니다. `renderer::bio` 빌더(기능 `bio`)는 volcano, Manhattan,
Kaplan-Meier, PAE 같은 차트를 호출 한 번으로 만듭니다. 빌더는 통계를 계산하지 않고 호스트가 등록한
컬럼을 그대로 그립니다. 모두 기본 기능으로 켜져 있으며, 사용법은
[생물학 차트 안내](crates/renderer/BIO.md#한국어-사용법)에, 그림은
[과학 갤러리](crates/renderer/gallery/science.md)에 있습니다.

## egui 위젯

[egui_figure](crates/egui/README.md) 크레이트로 figgy 차트를 egui 위젯처럼 넣을 수 있습니다.
egui_plot처럼 매 프레임 `Plot::new(id).show(ui, |plot_ui| ...)`로 그립니다. 실시간 센서나
오실로스코프 화면은 `MonotonicPlot`으로, 선·산점·막대·히트맵은 `Plot`으로, 극좌표·레이더·파이 차트는 `PolarPlot`·`RadarChart`·`PieChart`로, 3D 곡면·선·점은 `Plot3D`로 그리며, 차트 색과 글꼴은 egui의 다크·라이트 테마를 따릅니다. 마우스 올림, 클릭 선택,
방향키 이동, 이동·확대·박스 확대, 범례로 항목 숨기기, 축 연결, 장식 요소 드래그와
PNG 내보내기를 지원합니다. 크레이트 이름은 아직 확정되지 않았습니다. 예제는
`cargo run -p egui_figure --example live_dashboard`로 실행합니다.

## 브라우저

Rust 렌더러는 `wasm32-unknown-unknown`으로도 컴파일되며 브라우저에서는 WebGPU를 사용합니다.
브라우저용 제품은 [`crates/web`](crates/web/README.md)(Cargo 패키지 `figgy`, `publish = false`)이며
이 저장소에서 빌드합니다. crates.io의 `figgy` 크레이트와 npm의 `figgy` 패키지는 이 프로젝트와
관계없습니다. [figgyplot.com Studio](https://figgyplot.com/)는 렌더러를 사용하는 별도 웹
애플리케이션입니다.

## 문서

상세 문서는 영어로 쓰며, 아래 문서에는 한국어 절이 함께 있습니다.

| 내용 | 문서 |
|---|---|
| 네이티브 초기화·데이터 연결·화면 통합·출력 | [상세 사용법](crates/renderer/USAGE.md) |
| 축·글자·범례·시리즈·색상표 | [설정 명세](crates/renderer/CONFIG.md) |
| 브라우저 문서 형식 | [JSON 스키마](crates/web/SCHEMA.md) |
| 선택·이동·영역 크기 조정 | [상호작용](crates/renderer/INTERACTION.md) |
| 생물학·유전체 차트와 `bio` 빌더 | [생물학 차트](crates/renderer/BIO.md#한국어-사용법) |
| 지도 차트(선택 기능 `map`) | [지도 형식](crates/model/MAP.md) |
| 차트별 안내 | [원형](crates/renderer/RADIAL.md#한국어-사용법) · [막대](crates/renderer/CATEGORICAL.md#한국어-사용법) · [박스플롯](crates/renderer/BOXPLOT.md#한국어-사용법) · [레이더](crates/renderer/RADAR.md#한국어-사용법) · [극좌표](crates/renderer/POLAR.md#한국어-사용법) · [히스토그램](crates/renderer/HISTOGRAM.md#한국어-사용법) |
| 소유권·프레임 유효성·API 호환성 | [API 계약](crates/renderer/API.md) |
| 메모리·캐시·스트리밍·셰이더 구조 | [기술 문서](crates/renderer/ARCHITECTURE.md) |
| 버전별 변경과 마이그레이션 | [변경 이력](CHANGELOG.md) |
| OS별 검증 결과와 제한 사항 | [CI 결과](ci/STATUS.md) |

Linux/Vulkan과 Windows/DX12에서 네이티브 렌더링·픽셀 검사를 수행합니다.
**macOS/Metal은 아직 실험적 지원입니다.** CI는 소프트웨어 또는 가상 GPU를 사용하며,
이 결과가 모든 실제 GPU 드라이버의 동작을 보장하지는 않습니다.

## 기여와 보안

버그 보고, 개발 검사, 풀 리퀘스트 절차는 [CONTRIBUTING.md](CONTRIBUTING.md)에 있습니다.
보안 취약점으로 의심되는 문제는 [SECURITY.md](SECURITY.md)에 따라 비공개로 알려 주세요.

## 라이선스

코드: [MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE).
내장 글꼴에는 각자의 고지가 적용됩니다.
[Liberation Sans](crates/renderer/fonts/LICENSE-LiberationSans.txt)(SIL OFL 1.1) · [Dewdrop Pen](crates/renderer/fonts/LICENSE-DewdropPen.txt)(MIT, 스케치 차트용 손글씨 글꼴) · [New Computer Modern Math](crates/renderer/fonts/LICENSE-NewCMMath.txt)(GUST Font License, 수식용 글꼴) · [Figgy Dashboard Sans](crates/renderer/fonts/LICENSE-FiggyDashboardSans.txt)(MIT, 선택 기능 `font-dashboard`).
