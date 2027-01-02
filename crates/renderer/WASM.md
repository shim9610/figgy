<a id="webassembly-빌드와-웹-io-가이드"></a>

# WebAssembly 지원과 브라우저용 figgy

Rust 렌더러의 WASM/WebGPU 지원과 figgy의 브라우저용 제품인 `crates/web` 래퍼를 구분한다.
아래 `FiggyChart`, `<figgy-chart>`와 JavaScript 호출 방법은 이 래퍼의 계약이다.
Rust 라이브러리가 모든 차트를 JavaScript API로 제공한다는 뜻은 아니다.
`FiggyChart`와 `<figgy-chart>`는 직교 좌표 차트용이며, `Config.polar`를 켠 극좌표 차트도 그린다. 극좌표에서는 `x_column` 값을 `angle_unit` 단위의 각도로 보고 `zero_angle_degrees`에서부터 재므로, `bottom_x`의 `min` / `max`는 각도 매핑을 바꾸지 않고 그릴 각도 눈금·스포크·라벨만 정한다([극좌표 안내](POLAR.md) 참고). 범주형 막대 차트·박스플롯·레이더 차트도 `FiggyChart`가 그리며(`setCategoricalDocument`, `setBoxplotDocument`, `setRadarDocument`), 원형 차트는 같은 패키지의 저수준 클래스 `FiggyBoundedChart`로 제공하며, `<figgy-chart>`는 이 클래스를 감싸지 않는다([Radial chart host](#bounded-chart-host) 참고).
간단한 빌드·실행 방법은 [브라우저용 figgy 안내](https://github.com/shim9610/figgy/blob/master/crates/web/README.md)를 참고한다.

The [streaming contract](#streaming-contract) and the [radial chart host](#bounded-chart-host) sections of this guide are in English.

이 문서는 이 저장소의 현재 소스를 설명한다. 소스의 패키지 버전은 브라우저 패키지 `figgy` 0.17.0-beta.2, `figgy-renderer` 0.20.0-beta.2, `figgy-model` 0.14.0-beta.2이다(crates.io에 없는 베타). `figgy`는 crates.io에 배포하지 않으므로 이 저장소에서 빌드하며, 같은 체크아웃의 렌더러를 경로 의존성으로 쓴다. Rust 호스트는 아래처럼 crates.io의 렌더러를 의존성으로 지정한다. 웹 래퍼처럼 설정을 JSON으로 주고받으려면 `serde` 기능을 켠다.

```toml
renderer = { package = "figgy-renderer", version = "0.19", features = ["serde"] }
```

렌더러 없이 모델 타입만 쓰는 크레이트는 `model = { package = "figgy-model", version = "0.13" }`을 지정한다. 체크아웃의 소스로 빌드하려면 `version` 대신 `path`로 체크아웃의 `crates/renderer`를 가리킨다. 0.18.x용으로 작성한 Rust 코드는 [0.19.0 변경 기록](https://github.com/shim9610/figgy/blob/master/CHANGELOG.md#release-0190)의 항목별 마이그레이션에 따라, 0.17.0용 코드는 먼저 [0.17.0 마이그레이션 안내](https://github.com/shim9610/figgy/blob/master/CHANGELOG.md#migrating-from-0170)에 따라 고친다.

`model`과 `renderer`는 모두 `wasm32-unknown-unknown`으로 빌드할 수 있다. 이 문서는 네이티브와 웹의 차이, 브라우저 초기화, 데이터 입력, 이벤트 처리와 이미지 출력을 설명한다.

`rust-toolchain.toml`에 검증한 개발 환경인 **Rust 1.99.0**을 고정했다. Rust 패키지의 지원 하한도 1.99이며, 더 낮은 버전은 검증하지 않았다. wasm-pack은 **0.15.0**을 사용하며, 이 저장소를 빌드할 때는 커밋된 `Cargo.lock`을 따른다.

워크스페이스 루트에서 다음 명령으로 확인할 수 있다.

```bash
rustup target add wasm32-unknown-unknown
cargo check --locked -p figgy-model    --target wasm32-unknown-unknown
cargo check --locked -p figgy-renderer --target wasm32-unknown-unknown
```

<a id="1-왜-컴파일되는가--의존성-구성"></a>

## 1. WebAssembly를 지원하는 의존성 구성

| 레이어 | 구성 | wasm |
|---|---|---|
| `model` | 기본 의존성 없음; 선택적 `serde` (순수 Rust) | ✅ |
| CPU 래스터 (축/라벨/텍스트) | `tiny-skia` + `fontdb` + `swash` — 전부 순수 Rust | ✅ |
| GPU | `wgpu` 30 — 웹에서는 WebGPU 백엔드 | ✅ |

CPU 렌더링에는 순수 Rust로 구현된 tiny-skia·fontdb·swash를 사용한다.

Liberation Sans 네 가지 글꼴을 내장하므로 웹에서도 이 폰트의 문자를 그릴 수 있다. 시스템 폰트 검색은 네이티브에서만 지원한다. 웹에서 다른 폰트를 쓰려면 `registerFont(Uint8Array)`로 TTF/OTF/TTC 파일을 등록한다. 폰트는 등록된 폰트, 시스템 폰트, 내장 대체 폰트 순으로 찾는다. 찾은 폰트에 없는 글자는 글자마다 등록 폰트(등록한 순서), 같은 굵기·기울기의 내장 Liberation Sans, 설치된 시스템 폰트(글꼴 이름순, 네이티브 전용) 순으로 그 글자를 그릴 수 있는 폰트를 찾아 그린다. 등록 폰트와 내장 폰트에서 찾는 글자는 웹과 네이티브에서 결과가 같다. 어느 폰트에도 없는 글자만 처음 찾은 폰트의 `.notdef` 상자로 표시한다.

<a id="2-타겟-게이트--동기-api는-native-전용-async는-어디서나"></a>

## 2. 비동기 API와 네이티브 전용 동기 API

웹의 WASM 코드는 JavaScript 이벤트 루프와 같은 메인 스레드에서 실행되므로 동기 대기를 사용할 수 없다. 동기 편의 함수는 `#[cfg(not(target_arch = "wasm32"))]`로 네이티브에서만 빌드하고, 같은 작업을 하는 비동기 함수는 모든 플랫폼에서 제공한다. 별도 기능 플래그를 켤 필요 없이 빌드 대상에 따라 자동으로 선택된다.

| 동기 API(네이티브 전용) | 비동기 API(모든 플랫폼) | 내용 |
|---|---|---|
| `Renderer::for_window_blocking` | `Renderer::for_window` | surface·adapter·device 초기화 |
| `Renderer::prewarm_all_blocking` / `PipelinePreparation::compile_blocking` / `ensure_errorbar_extent_engine_blocking` | `prewarmAll` / `compile` / `ensure_errorbar_extent_engine` | 파이프라인 준비. 웹에서는 브라우저의 비동기 컴파일을 기다리고 단계마다 실행을 넘긴다. 네이티브에서는 중간에 기다리지 않는다 |
| `gpu::request_adapter_blocking` | `gpu::request_adapter` | 어댑터 요청 |
| `gpu::request_adapter_for_surface_blocking` | `gpu::request_adapter_for_surface` | surface와 맞는 어댑터 요청 |
| `gpu::request_device_blocking` / `request_device_with_blocking` | `gpu::request_device` | 장치와 큐 요청 |
| `Renderer::export_rgba_blocking` / `export_png_blocking` / `export_svg_blocking` / `export_pdf_blocking` | `Renderer::export_rgba` / `exportPng` / `exportSvg` / `exportPdf` | GPU→CPU readback. `ExportOptions`의 `scope`로 패널 하나 또는 모든 레이어를 합성한 문서를 고른다 |
| — | `Renderer::wait_idle`(동기, 모든 플랫폼) | 네이티브에서는 장치 작업이 끝날 때까지 대기하고, 웹에서는 아무 작업도 하지 않는다 |
| `Renderer::wait_submitted_work_blocking` | `Renderer::wait_submitted_work` / `WindowedRenderer::first_frame_ready` | 첫 `queue.submit()` 이후 GPU 작업 완료 대기 |
| 티켓의 `resolve_blocking` | 티켓의 `resolve` | 픽·extent·원형 차트 픽 결과 읽기. 기다리지 않고 확인하는 `try_resolve`는 모든 플랫폼에 있다 |

GPU 결과를 기다리는 방법은 세 가지이고 결과는 같다. 기다리는 방법만 다르다.

- 비동기(`resolve`, `exportPng` 등): 웹에서는 브라우저가 장치를 처리하고 `await`가 JavaScript 이벤트 루프에 실행을 넘긴다. 네이티브에서는 `RendererDevice::new`가 장치 묶음마다 띄운 poll 스레드가 장치를 처리하므로, future는 작업이 끝날 때까지 `Pending`을 돌려준다.
- 동기(`_blocking`, 네이티브 전용): 호출한 스레드에서 `device.poll(Wait)`로 기다린다.
- 확인(`try_resolve`): 기다리지 않고 결과가 있으면 돌려주고, 없으면 티켓을 돌려준다.

동기 함수만 쓰는 네이티브 호스트는 `RendererDevice::blocking`으로 poll 스레드 없는 장치 묶음을 만든다. 이 묶음에서 비동기 대기를 부르면 `FiggyError::AsyncWaitUnavailable`을 돌려준다.

웹 이미지 출력은 같은 wgpu 장치의 `GPUDevice.pushErrorScope` / `popErrorScope`로 메모리 부족과 내부 오류를 확인한다. 오류 범위는 `await` 없이 한 번에 열고 닫으므로, 출력 작업이 취소돼도 다음 호출에 열린 오류 범위가 남지 않고 호스트가 같은 장치에 설정한 오류 범위와 순서가 뒤섞이지 않는다. 실제 오류의 name·constructor·message는 `FiggyError::GpuResourceAllocationFailed`에 담아 돌려주며, 오류가 없다는 뜻의 `null`은 오류로 바꾸지 않는다. 네이티브 출력은 wgpu의 메모리 부족 검사를 사용한다.

**기존 장치에 연결하는 `Renderer::try_new`는 동기 대기를 하지 않는다.** 호스트가 장치와 큐를 만든 뒤 `RendererDevice`로 전달한다. 웹에서도 장치를 비동기로 생성한 다음 같은 방식으로 사용할 수 있다.

## 3. 웹 I/O 아키텍처

일반적인 웹 통합에는 `crates/web/figgy-chart.js`가 등록하는 `<figgy-chart>` 사용자 정의 요소를 사용한다. 이 웹 래퍼가 내부 캔버스 생성, WASM 초기화, `ready` Promise와 `figgy-ready` 이벤트, `requestAnimationFrame` 루프, 비동기 호출 직렬화, `ResizeObserver`, DPR에 따른 캔버스 픽셀 크기 조절, 포인터 좌표 변환과 `CustomEvent` 전달을 담당한다.

저수준 WASM 클래스인 `FiggyChart`는 이 래퍼가 사용하는 커널이다. 브라우저의 실행 흐름과 객체 수명을 직접 관리해야 할 때만 호출한다.

`ready`는 DOM에 연결할 때마다 새로 만드는 Promise다. 준비 전에 연결을 끊거나 `free()`를 호출하면 해당 Promise는 `AbortError`로 종료되고 다음 연결을 위한 Promise가 만들어진다. `free()`로 해제한 요소는 다시 연결하기 전까지 준비되지 않는다. 이미 비활성 상태인 요소에 `free()`를 반복 호출해도 연결 세대나 Promise는 바뀌지 않는다.

| API·상태 | 초기화와 수명 관리 |
|---|---|
| 저수준 `FiggyPage` | `FiggyPage.create`는 장치와 렌더러 하나를 만들고, `addChart`는 파이프라인 컴파일을 기다리지 않고 빈 차트의 첫 프레임을 낸다(#722). 렌더러는 모든 상주 렌더링용 WGSL 진입점을 컴파일 대기열에 넣고 같은 GPUDevice에서 `createRenderPipelineAsync`로 컴파일한다. 한 번에 진행하는 컴파일은 `navigator.hardwareConcurrency`개까지(알려 주지 않으면 4개)이고 화면에 필요한 파이프라인부터 보내며(#299), 브라우저는 차트가 화면에 나온 뒤에도 이 컴파일을 계속한다. 임시 JS 파이프라인은 해제한다. 선택적인 렌더링·스타일 자원과 경로 길이·범위 계산·피킹·등고선 컴퓨트 캐시는 처음 필요할 때 만든다. `prewarmAllWithProgress(callback)` / `prewarmAll()`로 이 캐시들을 미리 생성할 수 있다. 사전 준비 메서드와 피킹 준비 순서는 [3.1 캔버스와 장치 초기화](#31-그리기-표면--데스크톱과-같은-두-경로)를 참고한다. |
| 래퍼의 준비 완료 | `web.create / first frame / finished` 진행 알림과 `figgy-ready`를 보낸 뒤 백그라운드에서 피킹을 준비한다. 실패하면 복구 가능한 `figgy-error`로 알린다. 이미 완료된 `ready`와 렌더링 루프는 유지한다. |
| 래퍼의 작업 중 상태 | 연결 세대와 커널을 함께 확인하는 작업 토큰으로 초기화와 상태를 바꾸는 비동기 WASM 호출을 직렬화한다. 두 전체 사전 준비 메서드도 이 경로를 따른다. 작업 중에는 프레임과 입력이 WASM에 접근하지 않고, `getConfig` 같은 `<figgy-chart>`의 동기 메서드는 `"figgy chart is busy"` 오류를 던진다. 마지막 크기 변경과 포인터 해제만 보관했다가 작업 종료 후 적용한다. |
| 연결 종료·재연결 | 이전 연결 세대의 토큰을 무효화한다. 실행 중인 작업이 사용하는 커널은 작업이 끝난 뒤 해제한다. 이전 작업의 완료 처리는 새 세대의 토큰이나 커널을 변경하지 않는다. |

```
JS / 웹 프레임워크                      wasm (figgy)
┌──────────────────────┐             ┌─────────────────────────────┐
│ <figgy-chart>         │  canvas     │ Surface ← SurfaceTarget      │
│  (Custom Element)     │────────────▶│   ::Canvas(HtmlCanvasElement)│
│                       │             │                             │
│ Float64Array ─────────┼─ 복사 1회 ──▶ ColumnSource → GPU pool      │
│ pointer events ───────┼─ 메서드 ────▶ HitMap / drag_by / resize_by │
│ CustomEvent ◀─────────┼─ 콜백 ──────│ 선택 / 드래그 / 리사이즈 결과 │
│ Blob 다운로드 ◀───────┼─ async ─────│ exportPng(scale)            │
└──────────────────────┘             └─────────────────────────────┘
```

<a id="31-그리기-표면--데스크톱과-같은-두-경로"></a>

### 3.1 캔버스와 장치 초기화

- **웹 래퍼 사용(권장)**: `<figgy-chart>`를 배치하면 래퍼가 shadow DOM 안에 캔버스를 만들고 문서가 함께 쓰는 페이지(`FiggyPage.shared()`)에 그 캔버스를 차트로 더한다(`addChart`). 페이지 하나가 장치·렌더러 하나·컬럼 풀·모든 차트를 가진다([#722](https://github.com/shim9610/figgy/issues/722)). 이 문서에서 `FiggyChart`는 `page.chart(id)`가 돌려주는 차트 객체를, `FiggyBoundedChart`는 `page.radial(id)`가 돌려주는 원형 차트 객체를 가리킨다. 두 객체는 페이지와 차트 id만 들고 모든 호출을 페이지로 보내며, 데이터나 GPU 자원을 따로 갖지 않는다. `await element.ready` 또는 `figgy-ready` 이후 `registerColumnF32`, `updateRegisterColumnF32`, `setSeries`, `exportPng` 등의 메서드를 사용할 수 있다.
- **저수준 커널 직접 사용**: `wgpu::SurfaceTarget`은 `HtmlCanvasElement`와 `OffscreenCanvas`를 받는다. 캔버스를 전달하면 `for_window`가 surface·adapter·device를 구성한다. 이 경우 rAF 루프, DPR과 크기 변경, 포인터 좌표 변환, 비동기 호출 중 접근 제한은 호스트가 직접 관리해야 한다.
- **기존 렌더러에 통합**: eframe 웹 빌드처럼 호스트가 장치와 큐를 가지고 있다면 `RendererDevice`로 전달한다. `try_new`는 동기 함수로 사용할 수 있다.

저수준 커널 초기화는 JavaScript 이벤트 루프에서 비동기로 실행한다.

```rust
// wasm-bindgen 스케치 — 저장소의 `crates/web/src/web/page.rs`를 줄여 배선 형태만 보여준다.
#[wasm_bindgen]
pub struct FiggyPage {
    renderer: WindowedRenderer<'static>, // 페이지의 렌더러 하나와 그 컬럼 풀
    charts: Vec<PageChart>,              // id, 캔버스 surface, 차트 상태
}

#[wasm_bindgen]
impl FiggyPage {
    /// JS: `const page = await FiggyPage.create({ shaders: "full" });`
    pub async fn create(options: JsValue) -> Result<FiggyPage, JsValue> {
        // 그리지 않는 1x1 OffscreenCanvas로 렌더러를 만든다. 차트마다 자기 캔버스의
        // surface를 이 렌더러의 형식과 샘플 수로 따로 만든다.
        let anchor = web_sys::OffscreenCanvas::new(1, 1)?;
        let renderer = Renderer::for_window(
            wgpu::SurfaceTarget::OffscreenCanvas(anchor),
            (1, 1),
            WindowOptions::new().with_first_frame(FirstFrame::Immediately),
        ).await.map_err(js_err)?;
        Ok(FiggyPage { renderer, charts: Vec::new() })
    }

    /// JS: `page.addChart("a", canvas);` 차트 호출은 차트 id를 첫 인자로 받는다.
    pub fn add_chart(&mut self, id: String, canvas: HtmlCanvasElement) -> Result<(), JsValue> {
        // … CanvasSurface::new(&self.renderer, canvas, size), register_chart, 첫 프레임 …
    }
}
```

`for_window`는 기본값(`FirstFrame::AfterWarmup`)이면 어댑터·장치 생성 이후 모든 상주 렌더링 파이프라인의 비동기 컴파일이 끝날 때까지 기다리고, 그동안 브라우저에 실행을 넘긴다. `WindowOptions::with_first_frame(FirstFrame::Immediately)`를 주면 이 컴파일을 시작만 하고 바로 반환한다. `FiggyPage.create`는 후자를 사용한다. `InitEvent`와 WASM의 `requestAnimationFrame`을 사용하므로 초기화 중에도 로딩 표시가 갱신된다. `<figgy-chart>`는 `FiggyPage.create({ onProgress })`의 진행 상황을 `figgy-init-progress` 이벤트의 `{ scope, stage, phase }`로 전달한다. 이 콜백에서는 커널 메서드를 호출하지 않아야 한다. 객체가 아직 없거나 wasm-bindgen이 변경 가능한 참조를 사용 중일 수 있기 때문이다.

`page.addChart(id, canvas)`는 빈 차트의 첫 프레임을 제출하고, JS 페이지의 `firstFrameReady(id)`가 실제 `GPUQueue.onSubmittedWorkDone()` Promise를 기다린다. 큐 요청 거부나 장치 소멸은 생성·준비 오류로 전달하며 첫 프레임의 `finished` 이벤트를 보내지 않는다. 성공·실패 모두에서 호출될 수 있는 wgpu 완료 콜백만으로 준비 성공을 판단하지 않는다.

첫 프레임은 어떤 파이프라인 컴파일도 기다리지 않는다. 빈 차트는 fullscreen 파이프라인 하나로 그리며, 렌더러는 이 파이프라인을 직접 만든다. 선·점·오차 막대·막대·행렬, 모든 스타일·매핑, 선택 테두리·데이터 선택 표시·등고선 라벨의 렌더링 진입점은 렌더러의 컴파일 대기열에 넣고 `createRenderPipelineAsync`로 컴파일한다([#299](https://github.com/shim9610/figgy/issues/299)). 한 번에 진행하는 컴파일은 브라우저가 알려 주는 논리 코어 수(`navigator.hardwareConcurrency`)까지이며, 알려 주지 않으면 4개다. 화면에 필요한 파이프라인은 아직 보내지 않은 나머지보다 먼저 보내고, 나머지는 자리가 날 때마다 보낸다. 이미 보낸 컴파일은 취소하지 않는다. 브라우저는 이 컴파일을 프레임 제출과 따로 처리하므로 컴파일 중에도 프레임이 화면에 나온다. 임시 JS 파이프라인은 해제하며 같은 GPUDevice의 셰이더·드라이버 캐시만 준비한다. 화면 프레임은 파이프라인 컴파일이 끝나지 않은 시리즈를 빼고 그린다. 축·눈금·제목·범례와 준비된 시리즈는 그대로 그리며, 기다리던 컴파일이 끝나면 다음 프레임이 그 시리즈를 더 그린다. 프레임 준비가 돌리는 컴퓨트 패스(점선·유선 화살촉·스케치·은하수 선의 경로 길이 스캔, 삼각 영역의 링 시작 스캔, 등고선 라벨 앵커, 히스토그램 외곽선)도 시리즈가 처음 필요로 할 때 같은 대기열에서 `createComputePipelineAsync`로 컴파일하며, 시리즈는 렌더링 파이프라인처럼 이 컴파일을 기다린다. 이때 렌더러는 캐시에서 파이프라인을 바로 만든다. 차트의 `frame()`은 그런 컴파일이 끝났을 때 다시 그리므로 `<figgy-chart>`는 호스트 호출 없이 채워진다. `chart.frameComplete()`는 마지막 프레임이 모든 시리즈를 그렸는지 알려 주고, `firstFrameReady()`는 모든 시리즈를 그린 프레임까지 기다린다. `pipelineStatus()`는 지금 화면에 필요한 컴파일(`screen`)과 전체 컴파일(`all`)의 현황을 따로 돌려주고, `pipelineFailures()`는 실패한 컴파일을 이름·종류·메시지로 알려 준다. `seriesReady()`는 화면에 필요한 컴파일이, `pipelinesReady()`는 모든 컴파일이 끝나면 풀리고, 하나라도 실패하면 그 실패로 거부된다. 모든 컴파일은 성공, 거부, 장치 손실, 업그레이드로 인한 대체, 렌더러 해제로 인한 취소 중 하나로 반드시 끝나며, 기다리는 쪽은 프레임을 돌며 확인하지 않고 이 끝남에 맞춰 깨어난다. 이미지 출력은 늘 차트 전체를 그린다. 피킹은 마지막 화면 프레임이 그린 잉크를 읽으므로, 그 프레임이 컴파일 중이라 빼고 그린 시리즈는 잡히지 않는다. 모든 시리즈를 잡아야 하는 피킹은 먼저 `seriesReady()`(또는 `firstFrameReady()`)를 기다린다. 이미지 출력은 마지막 화면 프레임에 필요했던 파이프라인을 출력 형식(`Rgba16Float`)에 맞춰 두 번째 대기열에서 비동기로 컴파일하고 기다린 뒤 준비하며, `pickPoint` / `pickData`는 그 위치의 피킹에 필요한 피커 파이프라인·최근접 데이터 커널·유형별 데이터 피킹 커널을 `createComputePipelineAsync`로 먼저 컴파일한다. 화면 프레임이 그린 차트는 첫 피킹에 필요한 이 파이프라인들을 그리기 컴파일보다 앞에 미리 대기열에 넣으며(#363, #381), 피킹은 이미 넣은 컴파일을 다시 하지 않고 기다린다. 그래서 둘 다 페이지 스레드에서 컴파일하지 않고 브라우저 캐시에서 파이프라인을 만든다. 범위 맞춤은 따로 할 일이 없다. `fitRanges`는 컬럼 통계만 읽고, GPU 자동 맞춤은 이미 컴퓨트 파이프라인을 `createComputePipelineAsync`로 기다린다. 네이티브 동작은 바뀌지 않는다. 대기열이 없는 렌더러(`FirstFrame::AfterWarmup`으로 만든 `for_window`처럼 생성 중에 모든 컴파일을 기다리는 렌더러)는 파이프라인을 처음 그릴 때 만든다. 선택적 렌더링·스타일 캐시와 경로 길이·범위 계산·피킹·등고선 컴퓨트 캐시는 이 단계에서 만들지 않는다.

차트는 기본 셰이더 세트(`"basic"`)로 시작한다([#299](https://github.com/shim9610/figgy/issues/299)). 기본 세트는 선형·로그 축의 직교 차트를 그리며 전체 세트보다 컴파일이 빠르다. 전체 세트(`"full"`)에는 끊긴 축의 재배치, 확률 눈금, 극좌표 코드가 더 들어 있다. 셰이더 세트는 페이지에 속한다. 페이지의 어느 차트 설정에 끊긴 축, 확률 축, 극좌표 중 하나가 처음 들어오면 페이지가 스스로 전체 세트로 올라가며, 이때 `create`가 기본 세트에 했던 것처럼 전체 세트의 렌더링 파이프라인을 `createRenderPipelineAsync`로 한꺼번에 보낸다. 한번 올라가면 되돌아가지 않는다. 처음부터 전체 세트가 필요한 호스트는 페이지를 `FiggyPage.create({ shaders: "full" })`로 만들면 기본 세트를 컴파일했다가 버리지 않는다. 옵션은 `shaders`(`"basic"` 또는 `"full"`, 기본값 `"basic"`)와 `onProgress`(진행 콜백) 두 가지이고 모두 생략할 수 있다. 다른 `shaders` 값이나 모르는 옵션은 아무것도 만들기 전에 그 값을 알려 주는 `Error`로 거부한다. `chart.shaderSet()`은 현재 세트를 `"basic"` 또는 `"full"`로 돌려주고, `chart.requireShaderSet("full")`은 그런 차트가 오기 전에 미리 올린다(올리기만 하며 여러 번 불러도 같다). `<figgy-chart shaders="full">`은 연결할 때 이 속성을 읽어 같은 옵션으로 페이지를 만들거나 페이지를 전체 세트로 올린다. `element.shaders`로 현재 세트를 읽고, `element.shaders = "full"`로 속성을 바꾸면서 준비된 차트를 바로 올린다. 잘못된 속성값은 `ready`를 그 오류로 거부하고, 잘못된 값을 프로퍼티에 넣으면 `TypeError`가 난다.

`prewarmAllWithProgress(callback)`은 상주 렌더링에 필요한 자원을 실제 렌더러 캐시에 미리 생성하고 끝날 때까지 기다린다. 아직 설치하지 않은 그룹은 먼저 `createRenderPipelineAsync`로 컴파일하며, 이때 `renderer.prewarm.async` 범위의 진행 알림이 그룹별로 나온다. 정밀 모드의 선·점·오차 막대와 스타일 매핑, 점 선택 테두리, 막대·셀·등고선 선택 표시, 히스토그램·히트맵·등고선, 스케치·은하수·별자리, 등고선 라벨, 경로 길이 스캔, 시리즈 범위 계산과 GPU 피킹이 대상이다. 진행 상황은 `{ scope, stage, phase }`로 전달한다. `prewarmAll()`은 콜백 없이 같은 작업을 한다.

준비는 페이지를 빌리지 않는다(#722). wasm 페이지의 `_beginPrewarm`이 준비 작업(`PipelinePreparation`)을 시작하고, 단계 객체 `FiggyPrewarm`의 `wait()`가 페이지 없이 컴파일을 기다리며, `_continuePrewarm`이 설치하고 다음 그룹을 시작한다. JS 페이지가 이 단계를 돌리므로 그동안 다른 차트도 그리고 편집할 수 있다. 웹 래퍼의 두 메서드는 연결 세대를 확인하는 작업 직렬화 장치를 사용한다. 사전 준비가 끝나면 같은 출력 형식·샘플 수의 상주 경로는 파이프라인을 다시 만들지 않는다. 출력 형식이나 샘플 수가 바뀌면 새 파이프라인이 필요할 수 있다. 비상주 스트리밍의 행렬·타일 전용 파이프라인은 범위에 포함되지 않으며 스트리밍 준비 시 생성한다.

초기화 시간은 호스트에서 `performance.now()` 같은 단조 시계로 측정한다. 별도 WASM 함수나 커널 내부 타임스탬프는 필요하지 않다. `FiggyPage.create({ onProgress })`와 `addChart`의 시작·완료 시각과 진행 콜백 수신 시각을 기록하면 된다. 페이지 생성은 창·렌더러 준비 알림을, `addChart`는 차트마다 `web.create / chart resources`, `web.create / first frame` 순서로 started/finished 알림을 보낸다. 생성 단계에는 `renderer.prewarm.async` 알림이 없다. 파이프라인별 첫 제출을 비교하려면 표준 등록·설정·프레임 API로 선·점·오차 막대 작업을 각각 구성하고 같은 외부 시계로 측정한다.

피킹 사용 여부를 비교할 때는 비활성 조건에서 `prewarmGpuPicking()`을 호출하지 않는다. 활성 조건에서는 `web.create / first frame / finished` 콜백 이후 이 메서드를 직접 호출하고 소요 시간을 따로 기록한다.

페이지와 차트를 만들어도 피킹은 켜지 않는다. 첫 선택 전에 준비하려면 `await chart.prewarmGpuPicking()`을 호출한다. 이 메서드와 `pickPoint` / `pickData`는 피킹 준비 작업(`PreparationFeature::Picking`, `Renderer::begin_pick_preparation`)으로 피커를 켠 뒤 현재 차트의 피킹 캐시를 준비한다. `pickPoint` / `pickData`는 제출 전에 그 위치의 피킹에 필요한 최근접 데이터 커널과 유형별 데이터 피킹 커널도 같은 준비 작업으로 비동기 컴파일한다. 준비 작업은 렌더러를 빌리지 않으므로 기다리는 동안에도 페이지의 다른 차트를 그린다. 차트를 그린 프레임이 이미 대기열에 넣은 컴파일은 기다리기만 한다. 파이프라인·캐시·리비전은 렌더러가 관리하므로 반복 호출과 재시도도 저장된 활성화 오류를 포함한 같은 상태를 사용한다.

네이티브·임베드 호스트는 차트를 화면용으로 한 번 그린 뒤 `chart_mut(chart_id).pick(GpuPickRequest)`로 픽한다. 첫 픽이 피킹을 켜고(#498), 필요하면 `chart_mut(chart_id).prepare_picking()`으로 미리 준비한다. 그리기 전의 픽은 `FiggyError::NotPrepared`로 거부된다. `WindowedRenderer::pick_window_point`은 그리기와 같은 배치로 surface 픽셀을 판정한다(#469). `ChartMut::set_display`로 정한 표시(`ChartMut::hold_display`로 고정한 표시 포함)를 쓰고, 표시가 없으면 저장된 문서를 1배로 쓴다. surface 크기에 맞춘 배치는 쓰지 않으므로 커서 아래에 그린 잉크를 고른다. 호스트가 축 변환이나 데이터 영역 자르기 계산을 중복할 필요는 없다.

점·막대·셀·등고선을 구분하는 선택에는 `ChartMut::pick_data` / `WindowedRenderer::pick_window_data`을 사용한다. 결과에는 종류별 식별자와 `distance_px`가 들어가며, 판정은 그려진 모양과 일치한다. 결과를 `setPickedData({ refs: [hit] })`처럼 `refs`에 넣어 전달하면 축이나 데이터가 바뀌어도 선택 표시가 그려진 위치를 따라간다. 결과를 선택 전체로 넘기면(`setPickedData(hit)`) 오류다.

<a id="32-렌더-루프--requestanimationframe--renderer-stamp"></a>

### 3.2 렌더링 루프와 프레임 갱신 판단

`<figgy-chart>`는 `requestAnimationFrame` 콜백에서 데스크톱 예제와 같은 갱신 판단을 수행한다. 저수준 커널을 직접 사용한다면 이 루프도 호스트가 구현해야 한다. 다음은 실제 `frame()`의 상태 변화를 요약한 의사 코드다.

```rust
renderer.sync_external_invalidations()?; // process-global font registration
let stamp = renderer.chart(chart_id)?.render_stamp();
let renderer_dirty = stamp.needs_draw_since(last_presented_stamp.as_ref());
let raster_dirty = stamp.needs_raster_since(last_presented_stamp.as_ref());
let annotation_dirty = stamp.needs_annotation_raster_since(last_presented_stamp.as_ref())
    || annotation_selection_dirty;

match frame_decision(
    renderer_dirty,
    raster_dirty,
    view_dirty,
    redraw_pending,
    renderer.has_pending_maintenance(),
) {
    Clean => return Ok(()),
    MaintenanceOnly => {
        renderer.process_pending_maintenance()?; // surface acquire/draw 없음
        return Ok(());
    }
    Draw { refresh_raster } => {
        renderer.process_pending_maintenance()?;
        let stamp = renderer.chart(chart_id)?.render_stamp();
        // 축·주석 이미지는 draw_registered가 직접 다시 그린다. 저장된 차트, 선택 요소
        // (chart_mut(id)?.set_selection), 표시 위치가 바뀌었을 때만 그린다.
        if annotation_dirty && !refresh_raster {
            renderer.refresh_annotations(&mut view, &display_chart, rect, renderer::AnnotationRefresh::new().with_selected(selected_annotation))?;
        }
        renderer.draw_registered(
            clear,
            &mut [RegisteredChartDrawItem { chart_id, view: &mut view }],
        )?;

        // submit/present 성공 뒤에만 onscreen 상태를 전진시킨다.
        view_dirty = false;
        redraw_pending = false;
        annotation_selection_dirty = false;
        last_presented_stamp = Some(stamp);
    }
}
```

`WindowedRenderer::draw`는 `Renderer::prepare`와 `Renderer::paint_prepared`를 한 번에 실행한다. 준비 단계는 `&mut self`로 파이프라인 준비, 좌표 변환 유니폼 기록, 경로 길이 컴퓨트 실행을 수행한다. 기록 단계는 `&self`로 그리기 명령만 만든다. WASM 래퍼처럼 렌더러를 단독으로 관리하는 호스트는 이 통합 호출을 사용하고, 공유 참조만 받는 paint 콜백에서는 두 단계를 나눠 호출한다. 자세한 내용은 [USAGE.md의 egui 통합 패턴](USAGE.md#egui-통합-패턴-요약)을 참고한다.

변경이 없는 rAF에서도 다음 콜백 예약, DPR 비교와 WASM 상태 확인은 수행한다. GPU 컬럼 준비, surface 획득, 그리기·제출·화면 표시는 생략한다. 갱신이나 그리기가 실패하면 마지막 표시 기록과 호스트 플래그를 유지해 다음 rAF에서 다시 시도한다. 이 최적화는 이전 화면이 그대로 유효할 때만 적용하며 데이터 샘플링·LOD·데시메이션이나 시간에 따른 프레임 생략은 하지 않는다.

`interruptRender()`가 스트림 취소를 예약하면 다음 프레임도 예약된다. 프레임 시작의 `process_pending_maintenance()`는 취소를 먼저 처리하고, 그 뒤에 스트림 화면과 상주 차트 중 어느 경로로 그릴지 결정한다. 풀 재배치가 없어도 취소는 처리된다. 같은 커널에 다른 차트의 설정과 시리즈를 복원하면 복귀 첫 프레임부터 창 크기에 맞는 좌표와 잘라내기 영역을 사용하며, 저장된 축 범위는 유지한다. 객체 선택이나 축 조작으로 다시 그릴 필요가 없다.

컬럼 교체·제거·재배치는 한 번에 반영하며, 오류가 나면 기존 상태를 그대로 유지한다. Rust `Renderer::remove_column`은 해당 컬럼을 참조하는 시리즈만 함께 제거하고 범례 문서는 바꾸지 않는다. 범례 설정도 함께 바꿔야 한다면 `ChartMut::remove_column_with_config`로 한 번에 반영한다. 웹 `FiggyChart.removeColumn`은 자동 범례의 해당 행도 지운다([데이터 등록·제거와 메모리 관리](#등록해제-모델--메모리는-내부-자동-관리) 참고).

`FiggyChart.loadDemo()`도 데모 상태 전체를 한 번에 교체한다. 컬럼 4개, 설정과 시리즈 순서, 피킹 상태, 웹의 컬럼 리비전·스타일·라벨·색상 정보를 함께 바꾸며, 확정 전에 오류가 나면 모두 이전 상태를 유지한다. 이 작업에는 풀 용량과 같은 임시 GPU 버퍼 하나와 스테이징 버퍼 4개가 추가로 필요하다. 재배치 백업이 남아 있으면 원본 풀·백업·임시 풀이 잠시 공존한다.

<a id="33-데이터-입력--명시적-registerupdate와-f32-물리-lane"></a>

### 3.3 데이터 등록·교체와 GPU 저장 형식

소스는 값마다 f32 쌍 하나를 기록한다. f32 값은 `(value, 0)`으로, f64 값(`Float64Array`, Rust의 f64 `ColumnSource` / `HiLoColumnSource`)은 `(hi, lo)`로 나눠 기록한다. 셰이더는 f64 연산 대신 두 f32의 합으로 큰 절대값 안의 작은 차이를 보존한다. 풀에 저장하는 폭은 소스의 `lanes()`가 정한다(#630). `ColumnLanes::Single`(f32 소스, `Float32Array`, `[f32]`)인 상주 컬럼은 첫 번째 값만 값마다 4바이트로 저장하고 셰이더는 두 번째 값을 0으로 읽는다. `ColumnLanes::Pair`(기본값, f64 소스)는 값마다 8바이트다. 스트리밍과 구간 업로드는 항상 쌍으로 저장한다. 이 저장 형식은 네이티브와 WASM에서 같다. Rust 호스트는 `ColumnSource`를 구현해 자기 자료 구조의 값을 바로 올릴 수 있다.

```rust
use renderer::{ColumnPairWriter, ColumnSource};

struct Sample { time: f64, volts: f32 }
struct Volts<'a>(&'a [Sample]);

impl ColumnSource for Volts<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        for (i, sample) in self.0.iter().enumerate() {
            dst.write_pair(i, sample.volts, 0.0); // f32 값은 (value, 0)
        }
    }
    fn lanes(&self) -> renderer::ColumnLanes {
        renderer::ColumnLanes::Single // 풀에 값마다 4바이트
    }
}
```

렌더러는 업로드 호출 동안만 소스를 빌린다. 자동 맞춤에 쓰는 통계(최솟값·최댓값·최소 양수)는 기록한 값에서 계산한다. `write_value`로 기록한 f64 값은 그 값이 그대로, `write_pair`로 기록한 값은 `hi as f64 + lo as f64`가 통계에 들어가며, 유한한 값만 포함한다.

사용자 정의 `ColumnSource` / `HiLoColumnSource`는 값을 기록하는 `write_pairs`를 구현해야 한다. 구현이 빠지면 컴파일 오류가 난다. 소스는 통계를 넘기지 않으므로 통계가 데이터와 어긋날 수 없다.

업로드 경로마다 데이터가 거치는 곳은 다음과 같다. 남는 사본은 어느 경로에서나 GPU 컬럼 풀의 하나뿐이고, CPU는 통계(최솟값·최댓값·최소 양수)만 갖는다.

| 경로 | 원본에서 풀까지 | 일시적인 사본 | 남는 사본 |
|---|---|---|---|
| 네이티브 Rust | 소스 → 기록기의 블록(값 512개, 스택) → 매핑한 스테이징 버퍼 → 풀로 GPU 복사 | 512값 블록, 스테이징 버퍼 | 풀 |
| WASM 안의 Rust | 소스 → 기록기의 블록 → `Queue::write_buffer`(블록 단위) → 매핑하지 않은 스테이징 버퍼 → 풀로 GPU 복사 | 512값 블록, 브라우저가 `write_buffer`에 쓰는 내부 버퍼, 스테이징 버퍼 | 풀 |
| 웹 래퍼(`crates/web`) | JS 형식 배열을 제자리에서 값마다 읽음(#722, `borrowed_column.rs`) → 이후는 WASM 안의 Rust와 같음 | 위와 같음. 배열 전체를 WASM 메모리로 옮기지 않는다 | 풀 |

- WASM에서는 스테이징 버퍼를 매핑하지 않는다. wgpu의 WebGPU 백엔드는 매핑한 영역 전체를 WASM 힙으로 복사했다가 되돌려 쓰므로(`WebBufferMappedRange::temporary_mapping`), 매핑으로 올리면 컬럼 크기의 WASM 할당이 남는다. 대신 기록기의 블록을 `Queue::write_buffer`로 넘겨(`PairDst::Queued`) WASM 쪽에는 블록 하나만 남는다.
- 풀에 저장하는 크기는 `lanes()`가 정한다. `Float32Array`는 값마다 4바이트, `Float64Array`는 값마다 8바이트다.

입력 배열은 데이터 정밀도에 맞춰 고른다.

- **`Float32Array`**: 일반 좌표에 권장한다. GPU 풀에 값마다 4바이트로 저장한다(#630).
- **`Float64Array`**: 큰 절대 좌표에 사용한다. GPU 풀에 `(hi, lo)` 쌍으로 값마다 8바이트를 저장한다. 최소·최대 메타데이터뿐 아니라 GPU 좌표 계산도 hi/lo 쌍을 사용하므로 타임스탬프 같은 큰 값에서 f32 하나로 표현할 수 없는 작은 차이를 보존한다.

공개 API는 등록과 교체를 구분한다:

```js
chart.registerColumnF32("x", xs);          // 새 id만; 기존 id면 오류
chart.updateRegisterColumnF32("x", next); // 기존 id만; 없으면 오류

chart.registerColumnF64("time", times);          // Float64Array → hi/lo
chart.updateRegisterColumnF64("time", nextTimes);
```

행렬 데이터는 컬럼 수가 많을 수 있으므로 연속된 배열 하나로 묶어 등록할 수 있다.

```js
// z는 컬럼 ids.length개 × 컬럼당 값 valuesPerColumn개를 id 순서로 이어 붙인 배열이다.
const valuesPerColumn = 2000;
const ids = Array.from({ length: 400 }, (_, c) => `z${c}`);
chart.registerColumnsF32(ids, z, valuesPerColumn);   // 업로드 1회
// Float64Array라면 위 호출 대신 사용한다. f64는 hi/lo 쌍을 유지한다.
// chart.registerColumnsF64(ids, z64, valuesPerColumn);
```

`Float32Array` 배치는 풀에 값마다 4바이트를 쓴다. 위 배치는 값 80만 개, 약 3.2MB로 처음 만든 16MiB 웹 풀에 들어간다(`Float64Array`면 8바이트씩 약 6.4MB). 더 큰 배치는 자동 확장이 켜진 기본 상태에서 풀이 늘어나 그대로 들어간다. 풀 크기의 상한은 장치의 버퍼 크기 한도와 스토리지 바인딩 한도 중 작은 값이다. 렌더러는 어댑터가 지원하는 한도를 그대로 요청하므로 이 상한은 하드웨어의 한도다. 이를 넘으면 `device_limit` 오류가 난다. `setPoolAutoGrowth(false)`로 확장을 끄면 풀 공간이 부족할 때 `pool_space` 오류가 난다.

일괄 등록은 컬럼별 배열 목록 대신 연속된 배열 하나를 받는다. 직사각형 행렬의 메모리 배치를 그대로 사용하면 JS에서 컬럼마다 순회하고 WASM 경계를 반복해서 넘는 비용을 줄일 수 있다. JS·WASM 경계 복사는 앞서 설명한 규칙을 따른다.

- 새 ID만 등록할 수 있다. 배치 내 중복 ID, 이미 등록된 ID, `data.length !== ids.length × valuesPerColumn`이면 전체를 거부한다. 실패한 배치는 아무 ID도 등록하거나 업로드하지 않는다.
- 컬럼 길이가 서로 다른 데이터는 개별 `register_column_*` 호출로 등록한다.
- 리비전은 배치 단위가 아니라 컬럼마다 증가한다.
- `registerColumnsF64`도 `(hi, lo)` 정밀도를 유지하며 f32 하나로 축소하지 않는다.

박스 플롯용 레코드와 가변 길이 그룹(ragged) 컬럼은 각각 한 번의 배치 업로드로 등록한다.

```js
// 필드 이름을 키로, 같은 길이의 Float32Array/Float64Array를 값으로 갖는 객체. 행 하나가 박스 하나다.
chart.registerRecord("boxes", { median, q1, q3, whisker_low, whisker_high, mean });
// 그룹 g는 values[offsets[g]..offsets[g + 1]]이다. offsets는 0에서 시작하고 줄어들지 않으며 values.length로 끝난다.
chart.registerRagged("outliers", values, offsets);
```

- `registerRecord`의 필드는 `median`, `q1`, `q3`, `whisker_low`, `whisker_high`(필수)와 `mean`, `sample_count`, `ci_low`, `ci_high`(선택)이다. 없는 선택 필드는 NaN으로 읽고, 모든 필드가 NaN인 행은 빠진 박스다. 알 수 없는 필드, 빠진 필수 필드, 길이가 다른 필드는 오류다.
- `registerRagged`는 `Float64Array` 두 개를 `(hi, lo)` 쌍으로 업로드한다. offsets가 줄어들거나 0에서 시작하지 않거나 정수가 아니거나 values.length로 끝나지 않으면 업로드를 버리고 오류를 낸다.
- 두 함수 모두 같은 ID로 다시 호출하면 교체하며, 실패하면 기존 상태를 유지한다. 컬럼, 레코드, ragged 컬럼, 삼각형 인덱스 컬럼은 ID 공간 하나를 공유하므로 이미 컬럼인 ID는 거부한다. 레코드와 ragged 컬럼은 상주 데이터만 지원하며 스트리밍 ID는 거부한다.

삼각형 메시(#210)의 삼각형은 인덱스 컬럼 하나로 등록한다. 삼각형 `t`는 꼭짓점 `indices[3t]`, `indices[3t + 1]`, `indices[3t + 2]`이다.

```js
// Uint32Array. 길이는 3의 배수이고 0보다 커야 한다.
chart.registerTriangles("mesh", new Uint32Array([0, 1, 2, 2, 1, 3]));
chart.removeTriangles("mesh"); // 있었으면 true
```

- `registerTriangles`는 `u32::MAX`까지 모든 인덱스를 GPU에 정확히 올린다. 빈 배열이나 길이가 3의 배수가 아닌 배열은 오류이고 아무것도 등록하지 않는다. 같은 ID로 다시 호출하면 교체하며, 실패하면 기존 상태를 유지한다. 상주 데이터만 지원하며 스트리밍 ID는 거부한다.

트리와 덴드로그램(#646)의 구조는 트리 컬럼 하나로 등록한다. 노드마다 한 행이고 전위 순서(부모가 자식보다 먼저)로 놓으며, 각 값은 부모의 행 번호다. 루트는 `0xFFFFFFFF`로 적는다.

```js
// 루트(0), A(1)와 그 잎 2·3, B(4)와 그 잎 5·6
chart.registerTree("nodes", new Uint32Array([0xffffffff, 0, 1, 1, 0, 4, 4]));
chart.registerColumnF64("distance", new Float64Array([0, 1, 3, 2, 2, 4, 3]));
chart.removeTree("nodes"); // 있었으면 true
```

- `Tree` 시리즈는 잎 축 자리(`depth_axis`가 `"X"`면 `y_column`)에 트리 컬럼을, 깊이 축 자리에 루트로부터의 거리(덴드로그램이면 병합 높이) 컬럼을 가리킨다. 거리와 잎 순서는 호스트가 정하고, 렌더러는 `r`번째 잎을 잎 축의 `r`에, 내부 노드를 첫 자식과 마지막 자식의 가운데에 놓기만 한다. [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md#tree-render_type)를 참고한다.
- 전위 순서가 아니거나 첫 행이 루트가 아니거나 빈 배열이면 오류이고 아무것도 등록하지 않는다. 같은 ID로 다시 호출하면 교체하며, 실패하면 기존 상태를 유지한다. 상주 데이터만 지원하며 스트리밍 ID는 거부한다.
- `RangeBars` 시리즈는 `x_column`(위치), `y_column`(끝값), `start`와 선택 컬럼(`whiskers`의 `low`·`high`, `color_by`의 합계 표시 또는 상태 컬럼, `progress`)을 일반 컬럼으로 읽는다. 모든 컬럼은 위치 컬럼과 길이가 같아야 한다. [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md#rangebars-render_type)를 참고한다.
- `BoxPlot` 시리즈는 `y_column`으로 레코드를, `outliers`로 ragged 컬럼을, `x_column`으로 범주 위치 컬럼(`0..n-1`)을 가리킨다. [박스플롯 문서](#box-plot-documents)를 참고한다.
- 박스플롯의 `violin`은 반쪽마다 곡선 ragged 컬럼과 밀도 컬럼을, `points`는 원시 점의 범주 위치 컬럼과 값 컬럼을 가리킨다. 밀도는 호스트가 계산해 올리고, 점의 흔들림(jitter)은 렌더러가 정하므로 따로 컬럼을 올리지 않는다. 상자 없이 바이올린만 그리려면 `y_column`을 비운다.

빈 배열은 거부한다. 유효한 `update_register_*` 호출은 같은 값이라도 매번 교체 업로드를 수행하며, 실패하면 기존 상태를 유지한다. `setSeries`는 어떤 등록 컬럼을 그릴지만 바꾸고 컬럼을 업로드하지 않는다.

<a id="34-이벤트-입력--포인터를-모델-정책으로-그대로-전달"></a>

### 3.4 포인터 이벤트 전달

선택·드래그·크기 조절 정책은 `model`의 `Selectable` / `Draggable` / `Resizable` / `HitMap`에 정의돼 있으며 WASM에서도 같은 규칙을 따른다. 웹 래퍼가 포인터 좌표를 변환하므로 일반 호스트는 별도 처리가 필요 없다. 저수준 커널을 직접 사용할 때는 캔버스 이벤트의 위치를 픽셀 좌표로 바꿔 전달한다.

```js
const rect = canvas.getBoundingClientRect();
const sx = canvas.width / Math.max(1, rect.width);
const sy = canvas.height / Math.max(1, rect.height);
const x = (event.clientX - rect.left) * sx;
const y = (event.clientY - rect.top) * sy;
const selected = kernel.onPress(x, y); // Rust Result<bool, JsValue>: 오류는 throw
kernel.onMove(x - lastX, y - lastY);   // Rust Result<(), JsValue>
kernel.onRelease();                    // Rust Result<(), JsValue>: 오류는 throw
```

웹 래퍼는 이벤트마다 캔버스의 CSS 크기와 실제 픽셀 크기의 비율로 포인터 좌표를 계산한다. `FiggyChart`는 문서 영역 `Config::document_area()`의 가로세로 비율을 유지해 현재 surface에 맞추고 남는 공간에 여백을 둔다. 서브플롯 테두리를 끄는 동안에는 이 맞춤을 고정해(`ChartMut::hold_display`) 문서가 커져도 포인터 아래의 배율이 바뀌지 않게 하고, `onRelease()`가 고정을 풀어 다시 맞춘다. 문서 영역은 `chart_area`와 모든 서브플롯 `chart_area`의 합집합이며, 서브플롯이 없으면 `chart_area`와 같다. 히트 테스트와 주석 조작은 캔버스 픽셀에서 이 배치대로 판정하고, 요소 드래그의 시작점과 드래그·크기 조절의 이동량은 같은 배치와 배율을 거꾸로 적용해 문서 좌표로 환산한다. 브라우저 창 크기를 바꾸는 것은 미리보기 배율만 바꾸며 출력 문서나 폰트 크기는 바꾸지 않는다.

`onPress`의 반환값은 이번 누름이 무언가를 잡았는지를 나타낸다. 요소, 선택된 요소의 크기 조절점, 주석 항목이나 그 핸들을 누르면 `true`, 빈 곳을 누르면 `false`다. 현재 선택 상태는 `hasSelection()`으로 확인한다. 이 메서드는 요소나 주석이 선택돼 있으면 `true`다. 주석 층이 포인터를 받지 않을 때(`"Annotations"`가 아닌 레이어이거나 주석 층이 숨겨졌을 때) 빈 곳을 누르면 요소 선택은 지워지지만 `selectAnnotation`으로 고른 주석은 그대로 남으므로, `onPress`가 `false`를 돌려준 뒤에도 `hasSelection()`은 `true`일 수 있다. `<figgy-chart>`가 보내는 `figgy-select`의 `selected`는 `onPress`의 결과이고, `figgy-release`의 `selected`는 `hasSelection()`의 결과다.

<a id="35-이벤트-출력--customevent로-프레임워크-중립"></a>

### 3.5 CustomEvent로 결과 알림

선택 변경이나 드래그 종료는 웹 래퍼가 `CustomEvent`로 알린다. React·Vue·Svelte에서도 표준 이벤트 구독 방식을 사용하면 된다. 이벤트는 사용자 정의 요소에서 `bubbles: true`, `composed: true`로 발생한다.

```js
chartEl.addEventListener("figgy-select", (e) => {
  console.log(e.detail.selected);
});
chartEl.addEventListener("figgy-init-progress", (e) => {
  // { scope, stage, phase: "started" | "finished" } — ready 이전에도 발생
  console.log(e.detail.scope, e.detail.stage, e.detail.phase);
});
```

<a id="36-png-export--async-필수-uint8array-반환"></a>

### 3.6 PNG를 `Uint8Array`로 비동기 내보내기

```rust
pub async fn export_png(&mut self, scale: f32) -> Result<js_sys::Uint8Array, JsValue> {
    let export_chart = Chart::new(
        self.renderer
            .chart(self.chart_id).map(|chart| chart.config())
            .map_err(js_err)?
            .clone(),
    );
    let series = self
        .renderer
        .chart(self.chart_id).map(|chart| chart.series())
        .map_err(js_err)?
        .to_vec();
    let bytes = self.renderer
        .export_png(renderer::ExportSource::chart(&export_chart, &series), renderer::ExportOptions::document(scale).with_clear(self.clear_color))
        .await
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(js_sys::Uint8Array::from(bytes.as_slice()))
}
// JS: const png = await chart.exportPng(2.0);
// 필요할 때 host가 new Blob([png], { type: "image/png" })로 변환한다.
```

`exportPng`는 문서 출력이다. `overlays`가 있으면 기본 레이어와 오버레이 레이어를 캔버스와
같은 순서로 한 이미지에 합성한다. `subplots`가 있으면 이미지는 모든 차트 영역의 합집합 크기이고,
캔버스도 그 합집합을 표면에 맞춰 그린다. 둘 다 없으면 패널 하나만 출력한 결과(Rust의
`ExportScope::Panel`)와 바이트 단위로 같다.

<a id="raw-kernel-call-ownership"></a>

#### 저수준 커널 호출 소유권

`exportPng`는 Promise가 끝날 때까지 저수준 `FiggyChart`를 `&mut self`로 빌린 상태를 유지한다. wasm-bindgen은 겹친 호출을 대기열에 넣거나 직렬화하지 않는다. 그동안 같은 커널을 호출하면 동기 getter, `frame()`, 편집, 크기 변경, 피킹, `free()` 모두 `"recursive use of an object"` 예외를 던질 수 있다. 같은 객체에 대한 작업을 `Promise.all`로 묶지 않는다. 커널 인스턴스가 여러 개라면 인스턴스마다 작업 게이트를 따로 둔다.

저수준 커널을 직접 쓰는 호스트에서는 모든 접근 경로가 인스턴스별 게이트 하나를 확인해야 한다. 작업 중에는 렌더링과 포인터 호출을 멈추거나 건너뛰고, 앱의 작업 요청은 명시적으로 거부하거나 뒤로 미룬다. 게이트는 `await` 전체에 걸쳐 유지하고, 작업이 성공하든 거부되든 `finally`에서 해제한다. 작업이 빌리고 있는 커널은 해제하지 않는다. 이미 생성됐고 수명이 고정된 커널에서는 다음과 같이 최소한으로 구현할 수 있다.

```js
let busy = false;

async function withKernelOperation(operation) {
  if (busy) throw new Error("chart is busy");
  busy = true;
  try {
    return await operation(kernel);
  } finally {
    busy = false;
  }
}

function tick() {
  requestAnimationFrame(tick);
  if (!busy) kernel.frame();
}

const png = await withKernelOperation((chart) => chart.exportPng(2.0));
// getter·편집·포인터 처리·크기 변경·해제도 `busy`를 확인해야 한다.
```

`<figgy-chart>` 래퍼는 비동기 커널 작업을 위해 연결 세대를 확인하는 게이트를 이미 갖고 있다. 경쟁하는 앱 호출은 `code`가 `"busy"`인 `"figgy chart is busy"` 오류로 거부하며, 일반적인 호출 대기열이 아니다. 래퍼를 쓸 때는 래퍼에 있는 메서드를 저수준 커널로 우회해 호출하지 않는다. 래퍼에 없는 메서드는 [`element.kernel`](#figgy-chart-kernel)로 호출한다. 연결 해제와 재연결을 지원하는 호스트는 [3.9절](#39-async-메서드와-객체-잠금-필독)의 수명 규칙도 따라야 한다.

출력 함수는 모두 비동기다. 네이티브 Rust 호스트는 같은 future를 기다리거나 `_blocking` 함수를 쓴다.

#### SVG와 PDF 내보내기

`FiggyChart.exportSvg(scale)`는 SVG 문서를 `String`으로, `exportPdf(scale)`는 PDF를 `Uint8Array`로 비동기 반환한다. 둘 다 `exportPng`와 같은 문서를 차트의 배경색 위에 그린다. 장식 요소와 주석은 벡터로, 글자는 글리프 윤곽선으로 기록하고, 패널 묶음의 데이터는 PNG 출력과 같은 픽셀의 이미지로 넣는다. 에너지 준위 같은 DataLess 시리즈는 벡터로 기록한다(자세한 내용은 [USAGE.md](USAGE.md)의 SVG와 PDF 내보내기). 빌림 규칙과 작업 게이트는 `exportPng`와 같다.

```js
const svg = await chart.exportSvg(1.0);   // String
const pdf = await chart.exportPdf(1.0);   // Uint8Array
const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
```

`exportSvg(scale, { vectorData: "marks" })`나 `exportPdf(scale, { vectorData: "marks" })`를 주면 데이터도 이미지 대신 벡터 마크로 쓴다([#752](https://github.com/shim9610/figgy/issues/752), Rust의 `ExportOptions::with_vector_data(VectorData::Marks)`). 마크로 쓰는 시리즈와 거부하는 경우는 [USAGE.md](USAGE.md)의 SVG와 PDF 내보내기와 같다. 방사형 차트는 평면 조각을 경로로 쓴다(#792). 마크가 다루지 않는 시리즈, 평면이 아닌 방사형 차트, 지도 차트는 `vector_data_unsupported` 코드로 거부하고, `vectorData`가 `"image"`나 `"marks"`가 아니면 `invalid_argument`로 거부한다. 기본값 `"image"`는 이전과 같은 문서를 쓴다. `FiggyPage.exportSvg(chart, scale, options)`와 `exportPdf(chart, scale, options)`도 같은 옵션을 받는다.

```js
const svg = await chart.exportSvg(2.0, { vectorData: "marks" });
const pdf = await chart.exportPdf(2.0, { vectorData: "marks" });
```

`{ text: "text" }`을 주면 글자를 윤곽선 대신 글자로 써서, 뷰어에서 선택하고 검색하고 복사할 수 있다([#793](https://github.com/shim9610/figgy/issues/793), Rust의 `ExportOptions::with_text(VectorText::Text { embed_fonts })`). 글꼴은 그린 글리프만 남긴 부분 집합으로 넣는다. SVG에서 `embedFonts: false`를 주면 글꼴을 넣지 않고 패밀리 이름만 쓴다. PDF는 이 값과 상관없이 늘 넣는다. 라이선스가 넣기를 금지한 글꼴은 `font_embedding_restricted`로 거부하고, `text`가 `"outlines"`나 `"text"`가 아니면 `invalid_argument`로 거부한다. `vectorData`와 함께 줄 수 있다.

```js
const svg = await chart.exportSvg(2.0, { text: "text" });
const pdf = await chart.exportPdf(2.0, { vectorData: "marks", text: "text" });
```

`<figgy-chart>` 래퍼의 `exportSvg(scale, options)` / `exportPdf(scale, options)`도 `exportPng`처럼 `"export"` 작업 게이트를 거친다. 스트리밍으로 표시 중인 차트에서는 커널을 호출하기 전에 거부한다.

#### Layout fit when the chart is made and edited (#357)

A chart the kernel creates keeps its layout fitted (`layout_state:
"fitted"`): the kernel fits the axis bands, the title band and the legend
clearance (`layout::auto_layout`) when it creates the chart, and every edit
call that changes what the chart holds (`setConfig`, a title, a document,
a range fit) fits them again as part of the edit, so `getConfig()` always
says what is drawn. `frame()` and the exports draw the stored config as it
is: they never fit and never write. A drag or resize of a decoration or of
the plot area sets `"fixed"`, and no later edit refits it; a host that sets
its own margins sends `"fixed"` with them. A document whose JSON has no
`layout_state` reads as `"fixed"` and draws exactly as saved.

커널이 만든 차트는 레이아웃을 맞춘 상태(`layout_state: "fitted"`)를 유지한다. 커널은 차트를 만들 때
축 띠, 제목 띠, 범례 여유(`layout::auto_layout`)를 맞추고, 차트 내용을 바꾸는 편집 호출(`setConfig`,
제목, 문서, 범위 맞춤)마다 편집의 일부로 다시 맞춘다. 그래서 `getConfig()`는 늘 그려진 그대로를
돌려준다. `frame()`과 내보내기는 저장된 설정을 그대로 그리며 맞추지도 쓰지도 않는다. 장식 요소나
그리기 영역을 드래그하거나 크기를 바꾸면 `"fixed"`가 되고, 이후 편집은 다시 맞추지 않는다. 여백을
직접 정하는 호스트는 여백과 함께 `"fixed"`를 보낸다. JSON에 `layout_state`가 없는 문서는 `"fixed"`로
읽혀 저장한 그대로 그린다.

<a id="37-프리셋--fieldless-enum-그대로-노출"></a>

### 3.7 축·색상 프리셋

`model::AxisPreset`의 축 모양 7종(축선·눈금·눈금 라벨·격자를 모두 숨기는 `Hidden`과 에너지 준위 도표용 `Grotrian` 포함)과 `model::ColorCycle`의 색상 순서 10종(공개 팔레트에서 가져온 프리셋 `Balanced`(기본), `ColorblindSafe`, `Tableau10`, `Set2`, `Dark2`, `Plotly`, `HighContrast`와 figgy 자체 순서 `Classic`, `Vivid`, `Monochrome`, #357)은 추가 필드가 없는 열거형이다. 웹 API는 이를 변형 이름 문자열(`"OpenOutward"`, `"Balanced"` 등)로 받는다(#499). TypeScript 선언에서는 문자열 유니언이고, 다른 문자열은 `code`가 `"invalid_argument"`인 오류다. `"Grotrian"`(#205)은 에너지 준위 도표용이다. 아래·왼쪽 축에만 바깥 눈금과 라벨을 두고 격자를 모두 끄며, `left_y`에 연속(`Continuous`) 축 끊기가 있으면 가장 아래 조각에 1, 나머지 조각에 9의 가중치를 주어 바닥 상태 띠를 얇게 만든다. 끊기가 없거나 `Panels`이면 나누기는 그대로 둔다.

```js
chart.applyAxisPreset("OpenOutward");   // 4축과 오버레이 자기 축 일괄
chart.applyColorCycle("ColorblindSafe"); // 시리즈 재색칠 + 범례 동기
colorCycleCss("Vivid");  // → ["rgb(0 32 240 / 1)", …] 호스트 스와치용
```

<a id="38-ssot-io--configseries-전체를-json으로-라운드트립"></a>

### 3.8 설정과 시리즈를 JSON으로 읽고 쓰기

설정의 일부만 바꾸려면 렌더러가 단일 원본(SSOT)으로 보관하는 설정 문서를 직접 편집한다. 현재 설정을 `getConfig`로 읽고 바꿀 필드만 고친 뒤 전체 설정을 `setConfig`로 다시 넣는다. 다음 예는 두 X축의 범위만 바꾸고 눈금 간격·보조 눈금 수·라벨 형식 같은 나머지 설정은 그대로 둔다.

```js
const rangeConfig = chart.getConfig();
for (const axis of [rangeConfig.bottom_x, rangeConfig.top_x]) {
  axis.min = 20;
  axis.max = 80;
}
chart.setConfig(rangeConfig);
// 다음 프레임부터 새 범위로 그린다. 호스트 루프에서 프레임을 요청한다.
```

범위와 그에 맞는 눈금·라벨 설정을 함께 계산하려면 `fitRanges`, `autoFitX`, `autoFitY`, `autoFitAll`, `autoFitColorbar`를 사용한다. `fitRanges()`는 모든 레이어의 축을 컬럼 통계로 한 번에 맞춘다. `autoFitAll`은 활성 레이어의 축만 맞춘다(5절 `<figgy-chart>` 공개 API 표의 「범위 맞춤」 참고). `setTitle`은 필요하면 제목 영역도 넓힌다. 기존 여백을 그대로 두려면 `chart_title.text`를 직접 편집한다. `setXTitle`과 `setYTitle`은 축 제목 텍스트만 바꾼다. 네이티브에서 같은 작업은 [direct SSOT edits and convenience helpers](API.md#direct-ssot-edits-and-convenience-helpers)를 참고한다.

JSON의 숫자는 `f64`의 모든 비트를 그대로 왕복한다. 웹 패키지는 `serde_json`의 `float_roundtrip` 기능을 켜고 빌드하므로, 읽은 설정을 다시 쓰면 같은 값이 나온다(#314). JSON에는 NaN과 무한대가 없어서 유한하지 않은 `f64`는 `null`로 쓰인다. 일반 `f64` 필드(축의 `min` / `max`, 레이더 시리즈의 `values` 등)는 `null`을 읽지 못하고 JSON 오류로 거부한다. 따라서 NaN이 든 레이더 값은 JSON으로 옮길 수 없다. 범주형 막대의 `values`처럼 값이 없을 수 있는 필드(`Option<f64>`)는 `null`을 빈 값으로 읽고, 빈 값은 NaN으로 올라가 그 막대를 그리지 않는다.

차트 없이 설정 문서를 다루는 독립 함수도 있다(#314). `defaultConfig()`는 기본 설정 객체를, `validateConfig(config, series?)`는 `{ valid, errors }`를 돌려준다. 오류 항목은 `{ stage, path, field, series_id, series_index, code, message }`이고 `path`가 거부된 필드(`"left_y"`, `"series[2]"` 등)를 가리킨다. `normalizeConfig(config)`은 설정을 읽고 다시 써서 표준 형태로 만든다. `convertCategoricalDocument`, `convertBoxplotDocument`, `convertRadarDocument`는 레거시 문서를 `{ config, series, uploads, columns, notes }`로 바꾸며, `notes`는 문서에 있었지만 옮기지 못한 필드를 알려 준다. 자세한 내용은 [Model API for editors](#model-api)를 참고한다.

#### 라벨 속 수식

텍스트 설정 함수(`setTitle`, `setXTitle`, `setYTitle`, `setColorbarTitle`,
`setSeriesLabel`의 라벨, 이를 그대로 넘기는 `<figgy-chart>` 메서드)는 matplotlib이 라벨을 읽듯
텍스트를 읽는다(#272). `$…$`와 `\(…\)` 구간은 본문 스타일, `$$…$$` 구간은 디스플레이 스타일의
TeX이고, `\$`는 달러 기호다. TeX를 해석할 수 없는 텍스트는 쓴 그대로 보이며 오류를 던지지 않는다.
JavaScript 문자열 리터럴에서는 백슬래시를 두 번 쓴다. 네이티브 편의 함수도 같은 함수
(`text::rich_segments_from_label`)로 변환한다([USAGE.md](USAGE.md#라벨-속-수식)). `RichText` JSON 값
(`setConfig`, `addAnnotation`, `addCornerNote`, `richTextFromTex`의 결과)은 받은 그대로 쓴다.

```js
chart.setYTitle("$\\sin(2\\pi f t)$");
chart.setSeriesLabel("fit", "$\\hat y \\pm 1.96\\sigma$");
chart.setXTitle("Price (\\$)"); // 달러 기호
```

직접 넣은 설정도 일반 검증과 렌더링 안전 한도를 거친다. 눈금 설정을 그대로 두면 데이터 좌표에서의 의미는 유지되지만, 화면상 눈금 위치나 표시되는 라벨 수는 바뀔 수 있다. `setConfig`는 교체되는 설정에 묶인 대기 중인 자동 맞춤 작업도 취소한다. 다시 맞춰야 할 때만 새로 요청한다.

`Config`와 `Vec<SeriesConfig>`는 GPU 핸들이 없는 데이터 구조다. `model`의 `serde` 기능을 켜면 전체를 JSON으로 직렬화할 수 있다. 이 기능은 기본적으로 꺼져 있어 불필요한 의존성을 추가하지 않는다. 웹 래퍼의 `getConfig` / `setConfig` / `getSeries` / `setSeries`로 설정을 읽고 수정할 수 있다.

```js
// 먼저 auto-fit으로 범위를 정한 뒤, 설정을 읽어 원하는 필드를 고쳐 다시 넣는다.
const cfg = chart.getConfig();
cfg.left_y.scale = "Logarithmic";          // 스케일
cfg.left_y.major_spacing = 1.0;            //   └ 로그축이면 decade 단위로 함께 바꾼다
cfg.left_y.label_style.format = "Power";   // 라벨 포맷 (10ⁿ)
cfg.bottom_x.tick = "Both";                // 틱 모양
cfg.bottom_x.major_tick_length = 12.0;     // 틱 길이
cfg.bottom_x.label_style.color = { r: 0.8, g: 0.1, b: 0.1, a: 1.0 };  // 색
cfg.chart_title.text.font_size = 34;       // 글씨
chart.setConfig(cfg);     // → renderer revision 갱신 → 다음 frame()에 반영

const series = chart.getSeries();
series[0].render_type.Line.line.line_width = 4.0;
series[0].render_type.Line.line.line_color = { r: 1, g: 0, b: 1, a: 1 };
chart.setSeries(series);  // GPU 스타일 재빌드 포함
```

확률 축(#209)도 같은 방식으로 바꾼다. 범위는 퍼센트가 아니라 `(0, 1)` 안의 확률이고, 두 경계 모두 그 안에 있어야 한다. 눈금은 범위로 정하므로 `major_spacing`은 쓰지 않는다. 데이터는 호스트가 계산한 플로팅 위치(예: Hazen `(i − 0.5) / n`)를 Y 컬럼으로 넣는다.

```js
const cfg = chart.getConfig();
for (const axis of [cfg.left_y, cfg.right_y]) {
  axis.scale = { Probability: "Normal" };  // "Weibull", "Logistic"
  axis.min = 0.001;
  axis.max = 0.999;
  axis.label_style.format = "Percent";
  axis.minor_count = 1;
}
chart.setConfig(cfg);
// 선택 지점의 주석 앵커도 확률로 돌아온다: {"Data":{"x":…,"y":0.97}}
const anchor = chart.pointerToAnchor(x, y, "Data");
```

눈금 라벨이 모서리에서 건너편 축의 라벨이나 축 끊김 표시와 부딪힐 때의 처리(#272)도 라벨 형식처럼 축의 `label_style.clearance`로 정한다. 기본값 `"Auto"`(JSON에서 생략)는 두 상자가 가로와 세로 모두 시각적 간격보다 가까우면 그 라벨을 뺀다. 이 간격은 기본 눈금 라벨 글꼴 18 px인 두 라벨 사이에서 합계 2 px이고, 각 상자가 자기 글꼴 크기에 비례한 절반씩을 맡으므로 `a` px 라벨과 `b` px 라벨 사이는 `(a + b) / 18` px이며 화면·내보내기 배율에 맞춰 커진다. 그래서 18 px에서 1 px 떨어진 상자는 빼고, 간격 이상 떨어져 따로 보이는 라벨은 그대로 둔다. 모서리에서는 한 축만 비켜 주며(y축은 x축에, x축은 범주형 y축에만, 3D 차트의 z축 `right_y`는 바닥 축 라벨에) 그 축의 설정만 따른다. `"Keep"`은 그 축의 라벨을 하나도 빼지 않는다.

```js
const cfg = chart.getConfig();
cfg.left_y.label_style.clearance = "Keep";  // 모서리의 y 라벨도 남긴다
chart.setConfig(cfg);
```

축은 데이터를 그대로 둔 채 값을 다른 단위로 찍을 수 있다(#273). 축의 `unit`을 `{ "scale": s, "offset": o }`로 정하면 눈금 라벨이 `s * value + o`를 찍는다(키가 없으면 데이터 값). 라벨 설정처럼 `getConfig` / `setConfig`로 정하고, 색상 막대 축은 `setColorbarAxis`로도 정한다. 눈금은 표시 단위로 고르므로 라벨이 딱 떨어지는 수이고, `major_spacing`은 표시 단위로 읽는다. `auto_fit_*`는 표시 범위에 맞는 간격을 고른다. `min`, `max`, 피킹 결과는 데이터 단위 그대로다. `setConfig`는 0이거나 유한하지 않은 `scale`, 유한하지 않은 `offset`, `offset`이 있거나 `scale`이 음수인 로그축 단위, 확률 축·타임스탬프 라벨 축·범주형 축의 단위를 `code`(`axis_unit_scale`, `axis_unit_offset`, `axis_unit_log`, `axis_unit_probability`, `axis_unit_timestamp`, `axis_unit_categorical`)와 함께 거부한다.

```js
const cfg = chart.getConfig();
cfg.left_y.unit = { scale: 5 / 32768, offset: 0 };  // 16비트 ADC 카운트를 볼트로
cfg.bottom_x.unit = { scale: 1, offset: -273.15 };  // 켈빈을 섭씨로
chart.setConfig(cfg);
chart.autoFitY("adc", 0.05);                     // 표시 범위에 맞는 간격
```

`setSeries(series)`는 `Vector` 시리즈를 두 형식으로 받는다. `components.Points`는 기준점과 인덱스가 맞는 `u` / `v` 컬럼을, `components.Grid`는 좌표 컬럼 위의 행렬 두 개를 사용한다. 색상 매핑을 쓰는 벡터 시리즈에는 `colorbar`가 필요하다. 선택한 화살표나 셀의 `selectionDetails`는 `u`, `v`를 돌려주고, 색상 매핑을 쓰면 `color_value`도 돌려준다. 3D 차트의 점 벡터(`z_column`과 `w`를 지정, #211)는 `z`와 `w`도 돌려준다. 자세한 형식은 [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md)를 참고한다.

<!-- contour-contract: scope=wasm max-levels=1024 -->
`setSeries(series)`에서 `Contour`와 `HeatmapContour`의 `contour.levels`는 `0..=1024`개를 허용한다. 1025개 이상이면 JavaScript 예외를 반환하고 이전 설정·시리즈·GPU 스타일을 유지한다. 다음 프레임도 이전 상태로 그린다. 상한은 네이티브와 같으며 배열을 잘라 내지 않는다.
등고선 라벨도 자동·직접 지정 모두 1024개까지 지원한다. 직접 지정한 `anchors`가 1024개를 넘으면 잘라 내지 않고 JavaScript 예외를 반환한다. `spacing_px`는 라벨을 숨겼거나 앵커를 직접 지정했더라도 유한한 양수여야 한다. 자동 배치에서는 허용 범위로 제한한 프레임·출력 배율과 간격의 곱도 검사한다. 이 곱이 넘치거나 라벨 아틀라스가 어댑터의 텍스처 크기 한도를 넘으면 GPU 상태를 바꾸기 전에 실패해 이전 차트와 자원을 유지한다.

`setConfig`는 JSON을 검증한 뒤 `chart_mut(chart_id).set_config(config)`로 렌더러의 설정을 교체한다. 설정이 바뀌면 차트의 렌더 스탬프도 바뀌므로 다음 `frame()`이 데이터 화면과 축 이미지를 다시 그린다([3.2절](#32-렌더-루프--requestanimationframe--renderer-stamp) 참고).
축 스케일을 바꾸면 `major_spacing`의 단위도 바뀐다. 선형축에서는 데이터 단위이고 로그축에서는 10배 간격을 뜻하는 decade 단위다. 웹의 `autoFitX` / `autoFitY`와 Rust의 `Chart::set_x_range` 같은 범위 헬퍼는 이를 맞춰 주지만(웹 API에는 `set_x_range`가 없다) JSON을 직접 편집할 때는 함께 수정해야 한다. `AxisOptions.inverted`도 JSON 필드로 지정한다. 축·데이터·피킹이 같은 방향 반전을 적용한다.

전체 필드와 열거형 값, serde 표현 규칙, 함께 수정해야 하는 옵션은 [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md)를 참고한다. SCHEMA.md의 예시 JSON은 소스와 자동으로 대조하지 않으므로, 정확한 형식은 `getConfig()` / `getSeries()`의 실제 출력으로 확인한다.

편집기용 조회 호출(#312)은 렌더러가 직접 계산한 배치와 레이아웃을 돌려주며 문서·선택·실행 취소 상태·래스터를 바꾸지 않는다. `annotationPreview(item)`는 아직 문서에 넣지 않은 주석을 주석 레이어의 배치 코드로 놓아 본 모양과 좌표를 캔버스 픽셀과 문서 픽셀로 돌려준다. 원형 차트의 `FiggyBoundedChart.annotationPreview(item)`도 같은 계약과 JSON을 따르며(#334), 문서 좌표는 그 차트의 `annotations()`와 같은 문서 논리 픽셀이다. `convertAnnotationAnchor(item, "Data" | "Ratio")`는 그려지는 위치를 그대로 둔 채 앵커 종류를 바꾼다. `inspectDocumentLayout(config?)`는 문서 영역, 배율, 패널마다의 프레임·데이터 영역·레이어를 돌려주고, 설정 JSON을 넘기면 설치하지 않고 그 후보를 계산한다. 물리 픽셀 표면 크기(`surfaceWidth`, `surfaceHeight`)를 함께 넘기면 캔버스를 바꾸지 않고 그 크기로 `resize`했을 때의 레이아웃을 돌려주며, 차트 없이 쓰는 `inspectConfigLayout(config, surfaceWidth, surfaceHeight)`도 같은 JSON을 돌려준다(#334). `panelAt(x, y)`는 그 점에서 맨 위에 있는 패널을, `dataAreaRect()`는 활성 레이어의 정확한 데이터 영역을 돌려준다. `legendEntry(series_id)`는 자동 범례가 쓰는 한 줄(기호와 라벨)을 돌려주므로 범례 전체를 다시 쓰지 않고 한 줄만 붙일 수 있다. `renderWarnings()`는 마지막 프레임의 모든 경고(모든 패널의 눈금 설정과 건너뛴 주석)를 구조화된 JSON으로 돌려준다. 결과 형식과 오류 코드는 [8장의 Editor queries](#editor-queries-figgychart-312)를 참고한다.

<a id="39-async-메서드와-객체-잠금-필독"></a>

### 3.9 비동기 호출 중 객체 접근 제한

`&mut self`를 빌리는 비동기 메서드가 실행 중일 때 같은 객체에 다시 접근하면 `"recursive use of an object"` 예외가 발생할 수 있다. wasm-bindgen은 호출을 대기열에 넣지 않는다. `<figgy-chart>` 래퍼는 작업 중인 객체에 대한 추가 호출을 거부한다. 저수준 커널을 직접 사용한다면 다음 규칙을 지켜야 한다.

- rAF 루프는 WASM을 호출하기 전에 다음 `requestAnimationFrame(tick)`을 예약한다. 예외가 발생해도 루프가 끊어지지 않게 하기 위해서다.
- 생성·연결, 두 전체 사전 준비 메서드, `prewarmGpuPicking`, 출력(`exportPng`, 스트림 출력의 `_finishStreamExport` / `_cancelStreamOperationAndWait`), `firstFrameReady`, `ensureExtentEngine`, 상주 `autoFitAll`, `pickPoint` / `pickData`, `releaseUnusedGpuMemory`, `_cancelStreamingAndWait`가 실행되는 동안 연결 세대와 커널을 확인하는 `busy` 토큰을 유지한다. `selectionDetails()` 대리 메서드도 비동기 GPU 읽기가 끝날 때까지 같은 `busy` 토큰을 유지한다(#468). 그동안 `frame()`·포인터·크기 변경·대리 호출은 생략하거나 거부한다. 상주 `autoFitAll`은 완료 시 설정을 직접 바꾸므로 실행 중 `frame()`을 호출할 수 없다.
- 웹 래퍼의 스트리밍 `autoFitAll()`은 위 저수준 비동기 메서드를 호출하지 않는다. 렌더러에 범위 계산을 요청하고 스트리밍 작업의 `done`을 기다린다. 청크 공급과 커널 호출을 계속해야 하므로 일반 `busy` 토큰을 잡지 않으며, 작업 중 `busy`가 `false`일 수 있다. 스트리밍 실행기가 변경 요청을 최신 상태에 맞춰 반영한다.
- 작업 중 들어온 크기 변경과 포인터 해제는 마지막 것만 보관했다가, 작업이 끝나면 WASM에 적용한 뒤 토큰을 해제한다. 연결이 끊겨도 작업이 사용 중인 커널은 작업이 끝난 뒤 해제한다. 이전 연결 세대의 작업이 끝났다고 새 세대의 토큰을 해제하지 않는다.

JS 페이지의 `seriesReady()` / `pipelinesReady()` / `firstFrameReady()`는 페이지를 빌린 채 기다리지 않는다(#722). 컴파일을 기다리는 동안 `pipelineStatus()`를 읽거나 크기를 바꾸거나 차트를 빼려면 페이지의 `readiness()`가 돌려주는 `FiggyReadiness`로 기다려도 된다([#315](https://github.com/shim9610/figgy/issues/315)). 이 핸들은 페이지를 빌리지 않고 렌더러의 컴파일 대기열만 약하게 참조한다. `seriesReady()`와 `pipelinesReady()`는 차트의 같은 이름 메서드처럼 풀리거나 거부되지만 그리지는 않는다. `status()`는 `{ screen, all, disposed }` 객체를 돌려주며 기다리는 중에도 읽을 수 있다. 페이지를 `free()`하면 기다리던 호출과 그 뒤의 호출이 `"chart disposed"`로 시작하는 `Error`로 거부되고 `status().disposed`가 `true`가 된다. 자세한 내용은 [Readiness without borrowing the chart](#readiness-handle)에 있다.

웹 래퍼 사용 예제는 `crates/web/index.html`에 있다. 저수준 커널은 위 규칙을 직접 구현해야 하는 경우에 사용한다.

## 4. 제약과 주의사항

- **메인 스레드 사용**: 축·장식의 CPU 렌더링은 메인 스레드에서 실행한다. 이 래스터는 축·라벨·장식이나 캔버스 크기가 바뀐 프레임에서만 다시 실행하며, 비용은 캔버스 크기·글자 수·환경에 따라 달라진다. `addChart`와 `addRadialChart`는 `HtmlCanvasElement`만 받으므로 이 패키지는 Web Worker에서 실행할 수 없다. Worker에서 그리려면 `OffscreenCanvas`를 `wgpu::SurfaceTarget`으로 넘기는 래퍼를 Rust로 직접 작성한다. SharedArrayBuffer를 쓰는 WASM 스레드를 사용하려면 서버의 COOP/COEP 헤더로 교차 출처 격리를 설정해야 한다.
- **WebGPU 지원**: HTTPS나 루프백 주소에서 `navigator.gpu` 존재 여부와 어댑터·장치 요청 성공을 확인한다. 지원 여부는 브라우저 버전뿐 아니라 OS·GPU·드라이버·브라우저 정책에 따라 다르다. 이 렌더러는 컴퓨트·스토리지 버퍼와 WebGPU 초기화를 사용하므로 wgpu의 `webgl` 기능만 켜서 WebGL2로 대체할 수 없다. 일반 환경에서는 브라우저의 기본 GPU 선택을 따른다. 실제 GPU가 없는 Linux 검증 환경에서만 별도 실행 설정으로 SwiftShader Vulkan을 사용할 수 있다.
- **폰트**: 내장 Liberation Sans에는 한중일 문자가 없다. 한글을 표시하려면 `registerFont(Uint8Array)`로 TTF/OTF/TTC 파일을 등록한다. 반환된 글꼴 이름을 `font`에 지정하면 그 폰트로 그린다. 지정하지 않아도 선택한 폰트에 없는 한글은 글자마다 등록 폰트에서 찾아 그린다. fontdb는 WOFF2를 읽지 못한다. 스케치 모드는 내장 Dewdrop Pen v0.105(MIT)를 사용하며, 세그먼트의 굵게·기울임 조합마다 그 스타일의 글꼴(보통, 굵게, 기울임, 굵은 기울임)로 그린다. 이 폰트에 없는 한중일·키릴 문자 등은 글자마다 `font`의 폰트로 그리고, 그 폰트에도 없으면 등록 폰트와 Liberation Sans에서 찾는다. 따라서 등록한 한글 폰트는 스케치 모드에서도 사용할 수 있다. 어떤 글꼴로도 그릴 수 없는 텍스트는 빈 상자 대신 `code`가 `no_font`인 오류가 된다. 브라우저 래퍼는 기본 기능을 켜 두므로 내장 글꼴이 항상 들어 있어 이 오류가 나지 않는다.
- **동기 대기 금지**: WASM에서는 스레드를 막고 기다리면 교착 상태가 발생할 수 있다. `_blocking` 함수는 `#[cfg(not(target_arch = "wasm32"))]`로 네이티브에서만 빌드한다.

## 5. 빌드 산출물(`crates/web` → `pkg/`)

브라우저 패키지의 소스는 `crates/web`에 있으며 패키지명은 `figgy`다. 다음 명령으로 release 빌드를 만든다.

```bash
npx wasm-pack@0.15.0 build crates/web --release --target web --locked
```

현재 `wasm-opt`는 꺼져 있다. wasm-pack에 포함된 Binaryen이 최신 rustc 출력의 일부 기능에서 비정상 종료되기 때문이다(`crates/web/Cargo.toml` 참고). Rust의 release 최적화는 적용한다. 추가 용량 절감이 필요하면 호환되는 최신 Binaryen으로 검증한 뒤 다시 활성화할 수 있다.

생성 파일은 `crates/web/pkg/`에 저장하며 프론트엔드에 함께 배포한다.

| 파일 | 내용 |
|---|---|
| `figgy_bg.wasm` | WASM 본체. wgpu, Liberation Sans 4종, 스케치용 Dewdrop Pen 4종, 수식용 New Computer Modern Math 1종을 포함한다. 크기는 툴체인·기능·최적화에 따라 달라진다. |
| `figgy.js` | WASM과 JavaScript를 연결하는 ES 모듈 — `import init, { FiggyChart, … }` |
| `figgy.d.ts` | 자동 생성한 TypeScript 타입 정의. 저수준 WASM API 형식을 확인할 수 있다. |
| `package.json` | npm용 패키지 메타데이터 |

일반 웹 API는 `crates/web/figgy-chart.js`가 제공한다. `pkg/`에서 생성되는 파일이 아니므로 함께 배포해야 한다. 이 파일은 내부 캔버스, rAF, DPR·포인터 좌표 변환, 선택·드래그·크기 조절, ResizeObserver, 준비 이벤트와 비동기 호출 직렬화를 담당한다. 사용 예제는 `crates/web/index.html`, 전체 JSON 설정은 [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md)를 참고한다.

로컬에서는 HTTP 서버로 열어 확인한다.

```bash
cd crates/web && python3 -m http.server 8137   # wasm은 file://로 열 수 없다
```

`<figgy-chart>`의 공개 API는 다음과 같다.

| 분류 | 메서드와 동작 |
|---|---|
| 호출 규칙 | 요소와 저수준 `FiggyChart`는 모두 객체를 받고 객체를 돌려준다(#499). 설정·시리즈·주석·문서·옵션·레이어 인자는 JSON 문자열이 아닌 값으로 받으며 문자열을 주면 `code`가 `"invalid_argument"`인 오류를 던진다. JSON 문자열은 문서를 파일이나 저장소에 왕복할 때 쓰는 텍스트 형식(`getConfigJson` / `setConfigJson`, `getSeriesJson` / `setSeriesJson`, `FiggyBoundedChart.getDocumentJson` / `setDocumentJson`)에만 남았다. 모든 메서드와 멤버 이름은 camelCase다. 긴 위치 인자 목록 대신 옵션 객체를 받는다(`beginColumnUpload`, `configureStreaming`, `richTextFromTex`, `setMonotonic`, `appendMonotonic`, `setSubplotArea`, `setClearColor`). 주석은 id로 가리킨다. 타입은 `figgy-types.d.ts`와 `figgy-chart.d.ts`에 있다. 요소가 던지는 값도 모두 `code`가 붙은 `Error`다([오류 코드](#error-codes)). |
| 객체 수명 | `ready` Promise, `figgy-ready` / `figgy-init-progress` / `figgy-error` / `figgy-select` / `figgy-drag` / `figgy-release` / `figgy-resize` / `figgy-plot-resize` / `figgy-stream-progress` 이벤트, `free()`. 이벤트의 `detail`은 `figgy-ready`가 `{ chart, kernel }`, `figgy-select`가 `{ selected, x, y, originalEvent }`, `figgy-drag`가 `{ x, y, dx, dy }`, `figgy-release`가 `{ selected }`, `figgy-resize`가 `{ width, height, cssWidth, cssHeight, devicePixelRatio }`(단조 시리즈가 있는 차트는 `monotonic: true`가 붙고, 캔버스는 호스트가 `resizeMonotonic(sources)`를 부를 때까지 크기를 유지한다), `figgy-plot-resize`가 `{ plotArea, monotonic: true }`(단조 차트의 데이터 영역 크기 조정 몸짓이 제안한 플롯 사각형, 호스트가 `resizeMonotonic(sources, plotArea)`로 적용한다), `figgy-error`가 `{ error, operation?, recoverable? }`, `figgy-stream-progress`가 `{ executionId, revision, status, submittedPrimitives, totalPrimitives }`이다. 이미 완료된 스트림 화면을 다시 쓰는 `renderChart()`의 `figgy-stream-progress`에는 `status`, `submittedPrimitives`, `totalPrimitives`만 들어 있다. 첫 프레임과 준비 완료 알림 후 백그라운드 피킹 준비를 시작한다. 실패하면 `operation: "prewarm_gpu_picking"`, `recoverable: true`인 `figgy-error`를 보내며 준비 완료 상태는 유지한다. |
| 폰트 | `registerFont(Uint8Array)`는 TTF/OTF/TTC를 등록하고 글꼴 이름 배열을 반환한다. 반환된 이름을 `font`에 사용할 수 있다. 등록 폰트가 시스템 폰트보다 우선한다. 내용이 같은 파일을 다시 등록하면 새로 저장하지 않고 화면도 다시 그리지 않는다. 찾을 수 없는 글꼴은 내장 Liberation Sans로 대체한다. 브라우저에서는 설치된 시스템 폰트를 찾지 않으므로 한글을 표시하려면 한글 폰트를 등록해야 한다. 수식은 내장 수식 글꼴로 그리므로 등록이 필요 없고, `richTextFromTex(tex, { fontSize, font?, color? })`가 TeX에서 `RichText` 객체를 만든다(#499). |
| 자동 배치 | `pkg/figgy.js`의 독립 함수 `autoLayout(config)`은 `layout::auto_layout`(#44)을 적용한 설정 객체를 반환한다. 라벨·제목·범례·색상 막대가 겹치지 않도록 여백, 축 제목 오프셋, 라벨 형식을 정하며 차트는 바꾸지 않는다. `chart.setConfig(autoLayout(chart.getConfig()))`로 적용하고, 자동 맞춤이나 확대·축소 뒤에 다시 호출한다. |
| 스타일 옵션 | 독립 함수 `drawStyleModes()`는 모드 이름의 JSON 배열을, `drawStyleParamSpecs(mode)`는 `{key, min, max, default, integer}`의 JSON 배열을 반환한다. UI 슬라이더를 만들 때 이 값을 사용한다. 최소·최대는 권장 범위이며 설정은 바깥 값도 허용하고 렌더러가 안전상 필요한 제한만 적용한다. 기본값은 모델의 `Default`와 같다. |
| 컬럼 등록·교체·제거 | `registerColumnF32/F64(id, TypedArray)`는 새 ID를 등록한다. `registerColumnsF32/F64(ids, TypedArray, valuesPerColumn)`은 연속된 배열로 새 컬럼을 한 번에 등록하며 전체 성공 또는 전체 실패한다. `updateRegisterColumnF32/F64(id, TypedArray)`는 기존 ID를 매번 업로드해 교체한다. `removeColumn(id)`로 제거한다. `registerRecord(id, fields)`와 `registerRagged(id, values, offsets)`는 레코드와 ragged 컬럼을, `registerTriangles(id, Uint32Array)`는 삼각형 인덱스 컬럼을, `registerTree(id, Uint32Array)`는 트리 컬럼을 등록하거나 교체한다. `removeTriangles(id)`와 `removeTree(id)`는 각각을 제거한다. |
| 시리즈 | `setSeries(series)`로 시리즈 목록 전체를 정하고, `removeSeries(id)`로 하나를 제거한다. 선 시리즈 하나를 더하던 `add_line_series`는 없어졌다(#499): `getSeries()`의 배열에 시리즈를 넣어 `setSeries`로 돌려준다. |
| 범례 | `setSeriesLabel(id, label)`로 텍스트를 바꾼다. 줄바꿈, 유니코드 첨자와 `$…$` 수식(3.8절 「라벨 속 수식」)을 지원하며 빈 문자열이면 해당 행을 지운다. `setSeries` / `applyColorCycle`은 인식 가능한 자동 기호만 갱신하고 사용자 텍스트는 보존한다. 전체 재생성은 `resetLegendFromSeriesLabels()`를 호출한다. 직접 편집할 때는 `legend.content`의 줄바꿈·탭·고정 너비 기호·구간별 색을 사용한다. 기호의 `field_em`은 2.0em이며 선은 `rule:true`, 점선 패턴은 `rule_dash`로 지정한다. `content.font` / `font_size`와 구간별 설정은 그리기 시 적용한다. |
| 위치 판정 | `hitTest(x, y)`는 요소 ID 또는 `null`을 반환한다. 데이터 영역·축·눈금 라벨·제목·색상 막대와 그 세부 요소를 구분한다. 선택 상태 자체는 바꾸지 않는다. 위치는 렌더러의 레이아웃에서 계산하므로 호스트가 별도로 상자를 관리할 필요가 없다. 등록 요소는 활성 레이어를 따른다. 오버레이가 활성이면 그 오버레이의 `overlay_<n>:axis_right`, `overlay_<n>:tick_labels_right`, `overlay_<n>:axis_title_right`, `overlay_<n>:legend`가 답하고 기본 Y 축은 답하지 않는다. 오버레이의 `link_x`가 꺼져 있으면 위쪽 자기 X 축이 `overlay_<n>:axis_top`, `overlay_<n>:tick_labels_top`, `overlay_<n>:axis_title_top`으로 부모의 위쪽 축 대신 답하고, `link_y`가 켜져 있으면 오버레이 Y 축 대신 부모의 왼쪽 축(`axis_left` 등)이 답한다. 연결을 바꾸면 히트 맵을 다시 만들고 요소 선택을 지운다. `"Annotations"`가 활성이고 주석 층이 보이면 그려진 주석 항목이 공유 요소 위에서 `annotation_<n>`으로 답하고, 다른 레이어에서는 클릭이 주석을 통과한다. `decorationBounds(id)`(#499부터 `<figgy-chart>`도 전달한다)는 `annotation_<n>`도 받아 그 항목의 선택 상자를 돌려준다. 서브플롯(`{ "Subplot": i }`)이나 그 오버레이(`{ "SubplotOverlay": [i, j] }`)가 활성이면 그 서브플롯 차트의 요소가 `subplot_<i>:` 접두사를 붙인 id(`subplot_0:data_area`, `subplot_0:axis_left`, `subplot_0:overlay_0:axis_right` 등)로 답하고 부모 요소는 답하지 않는다. 드래그·리사이즈는 그 서브플롯의 `config`에 기록된다. `"Base"`가 활성이면 모든 서브플롯의 테두리(`subplot_<i>:frame`)와 그 서브플롯 자신의 장식 요소(`subplot_<i>:axis_left` 등, 플롯은 제외)도 부모 요소 위에 답한다(#205). 서브플롯의 플롯 안을 누르면 테두리가 답하고, 패널이 겹친 자리에서는 위에 그려진 패널이 포인터를 받는다(`Config::subplot_at`). `"Base"`에서는 마커 크기 범례(#798)가 차트 요소 위에서 `size_legend`(상자)와 `size_legend_title`(제목)로 답하고, 서브플롯 자신의 크기 범례는 그 서브플롯이 포인터를 받는 자리와 서브플롯 레이어에서 `subplot_<i>:size_legend`, `subplot_<i>:size_legend_title`로 답한다. `decorationBounds`도 이 id들을 받는다. |
| 레이어 | `setActiveLayer(layer)`는 `"Base"`, `{ "Overlay": n }`, `"Annotations"`, `{ "Subplot": i }`, `{ "SubplotOverlay": [i, j] }` 값으로 상호작용 대상 레이어를 정하고 히트 맵을 그 레이어로 다시 만든다. 레이어가 바뀌면 요소 선택과 주석 선택을 지운다(데이터 선택은 유지). 범위 밖 오버레이·서브플롯 인덱스와 서브플롯 인덱스가 범위 밖인 `SubplotOverlay`는 `"Base"`로, 서브플롯은 있지만 그 오버레이가 없는 `SubplotOverlay`는 해당 `{ "Subplot": i }`로 저장한다. `<figgy-chart>`의 `setActiveLayer`는 저장된 레이어를, `activeLayer()`는 현재 레이어를 파싱한 값(`"Base"`, `{ Overlay: 0 }` 등)으로 돌려준다. 저수준 `FiggyChart`의 두 메서드는 같은 값을 JSON 문자열로 돌려준다. 활성 레이어는 `autoFitAll`이 맞출 축도 정한다(「범위 맞춤」 참고). `autoFitOverlayY(layer, col, pad)`는 `autoFitY`와 같은 규칙으로 오버레이 `layer`의 Y 축을, `autoFitOverlayX(layer, col, pad)`는 `link_x`가 꺼진 오버레이의 자기 X 축을 맞추며(연결된 쪽은 따르는 부모 축을 맞춘다), 범위 밖 인덱스는 오류다. `autoFitSubplot(i, "x" | "y", [cols], pad)`(#499부터 `<figgy-chart>`도 전달한다)는 서브플롯 축을 맞추며, 링크된 축이면 링크 묶음 전체가 움직인다. 범위 밖 서브플롯 인덱스나 `"x"` / `"y"`가 아닌 축 이름은 오류다. 오버레이와 서브플롯 자체(`overlays`, `subplots` 배열)는 `getConfig` / `setConfig`로 편집한다. 링크된 축을 바꾸면 같은 호출 안에서 묶음 전체가 움직인다. 그려지는 픽셀은 활성 레이어에 의존하지 않는다. |
| 데이터 피킹 | `pickPoint(x, y, max_distance_px)`는 `Promise<{ source_id: string \| null, series_id: string \| null, point_index: number \| null, distance_px: number \| null, nearest } \| null>`을 반환한다. 커서에서 `max_distance_px` 안에 그려진 잉크가 있으면 맞은 것이고, 가장 가까운 잉크 텍셀을 그린 맨 위 시리즈가 점 데이터 시리즈면 그 시리즈에서 커서에 가장 가까운 데이터를 돌려준다. 막대·구간·셀 같은 몸체 시리즈가 그 잉크를 그렸으면 점 적중이 없고 `pickData`가 그 typed 적중을 돌려준다. `nearest`는 피킹할 수 있는 시리즈마다 커서에 가장 가까운 데이터(`{ layer, source_id, series_id, point_index, distance_px }`)다. 빗나가면 점 필드는 `null`이고 `nearest`는 그대로 채운다(#381). 스트리밍 표시는 예전처럼 빗나가면 `null`이다. 좌표는 반환된 인덱스로 원본 컬럼에서 조회한다. 값 라벨(범주형 막대·박스플롯·레이더)을 그리는 차트에서는 포인터 아래의 라벨이 점보다 먼저 답하며, 이때 `point_index`는 범주 행이고 `label_id`(`"series:<시리즈 ID>:label:<행>"`)가 붙는다. 라벨 적중, 그리고 에너지 준위·파인만 도표 같은 DataLess 요소 적중(`pickData`와 같은 `{ kind, ... }` 객체)은 `nearest` 없이 돌아온다. 스트리밍 표시의 결과에도 `nearest`가 없다. `pickData`는 같은 라벨을 `{ kind: "value_label", series_id, category_index, label_id, distance_px }`로 돌려준다. |
| 전체 사전 준비 | `prewarmAllWithProgress(callback)`은 상주 렌더링·스타일·경로 길이·범위·피킹·등고선용 캐시를 생성하고 `{ scope, stage, phase }`를 알린다. `prewarmAll()`은 콜백 없이 같은 작업을 한다. 둘 다 연결 세대를 확인하는 작업 직렬화 장치를 사용한다. |
| 피킹 준비 | `prewarmGpuPicking()`으로 미리 준비하거나 재시도할 수 있다. 저수준 API와 래퍼 모두 렌더러의 같은 파이프라인과 차트 캐시를 사용한다. |
| 범위 맞춤 | `fitRanges()`는 시리즈가 쓰는 모든 축(기본 차트, 오버레이, 서브플롯과 그 오버레이의 X·Y 축, 3D 차트의 z 축)을 등록된 컬럼의 통계로 한 번에 맞춘다(`Renderer::fit_ranges`, 여백 5%). 새 차트의 범위는 0..1 자리표시자이므로 첫 그림에는 이 호출을 쓴다. 동기 호출이며 활성 레이어와 무관하다. 시리즈가 없는 레이어는 그대로 두고, 스트리밍 소스와 단조 차트는 오류로 거부하며 거부하면 아무것도 바꾸지 않는다. 오차 막대도 넣는다([#1039](https://github.com/shim9610/figgy/issues/1039)). `fitRanges`는 결과를 기다릴 수 없으므로 통계 경계(값의 범위를 양쪽으로 가장 큰 오차만큼 넓힌 범위로, 그려진 끝보다 조금 넓을 수 있다)를 쓰고, 그려진 끝에 정확히 맞추려면 `autoFitAll`을 쓴다. `autoFitAll(pad)`는 활성 레이어의 축만 맞추며, 각 축은 그 축에 그려지는 시리즈(`Config::layer_of_series`)로 맞춘다. `"Base"`와 `"Annotations"`(주석은 기본 축에 그린다)는 부모의 `bottom_x`·`left_y`를, `{ "Subplot": i }`는 서브플롯 `i`의 `bottom_x`·`left_y`를, `{ "Overlay": n }`과 `{ "SubplotOverlay": [i, n] }`은 그 오버레이 자기 축을 맞춘다. Y 축(`link_y`가 켜져 있으면 따르는 부모 Y 축)과, `link_x`가 꺼져 있으면 X 축도 맞춘다. 기본 설정의 오버레이는 자기 차트의 X 축을 함께 쓰고 Y 축은 따로 가지므로, 오버레이 시리즈는 그 차트의 X 축 범위에는 들어가고 `left_y` 범위에는 들어가지 않는다. `link_x`를 끈 오버레이의 시리즈는 부모 X 축에서 빠지고, `link_y`를 켠 오버레이의 시리즈는 `left_y`에 들어간다. 링크된 축(서브플롯과 오버레이의 `link_x`, `link_y`)은 링크 묶음이 함께 쓰는 하나의 축이다. 그래서 묶음에 속한 모든 차트(루트가 부모이면 부모 포함)의 시리즈로 범위를 정하고, 어느 차트가 활성이든 묶음 전체가 그 범위로 움직인다. X 링크와 Y 링크는 따로 따진다. 예를 들어 서브플롯 1의 `link_y`만 서브플롯 0을 가리키면, 둘 중 어느 쪽을 맞춰도 Y 축은 두 서브플롯 시리즈를 합친 범위가 되고 X 축은 각자 자기 시리즈로 맞춘다. 링크되지 않은 축은 자기 차트의 시리즈로만 맞춘다. 모든 레이어를 맞추려면 레이어마다 `setActiveLayer`로 바꾼 뒤 `autoFitAll`을 호출하거나, 컬럼을 지정해 `autoFitOverlayY` / `autoFitOverlayX` / `autoFitSubplot`을 호출한다. 범위는 대상 시리즈의 원본 도형을 모두 포함하며 비율 여백을 더한다(0은 여백 없음, 0.05는 5%). 상주 선·점·오차 막대·행렬·벡터는 GPU로 범위를 계산하며 히스토그램은 경계·빈도 메타데이터와 기준선을 사용한다. 쌓은(`Stacked`) 범주형 막대 묶음의 값 축은 범주마다 실제로 쌓은 양수 합의 최댓값과 음수 합의 최솟값으로 맞춘다(#466). 이 두 값은 GPU에서 재고 비동기로 읽으며, 파이프라인은 처음 쌓은 묶음을 맞출 때 `createComputePipelineAsync`로 컴파일한다. 나란히 놓은 막대와 백분율 막대는 전처럼 맞춘다. 동기 호출인 `fitRanges`, `fitConfig`와 범주형 문서 읽기는 결과를 기다릴 수 없으므로 컬럼 통계로 정한 경계(시리즈마다 최댓값·최솟값의 합)를 쓴다. 예를 들어 A = (100, 1), B = (1, 100)이면 `autoFitAll`은 0~101, `fitRanges`는 0~200에 맞춘다. 상주 경로는 GPU 결과를 읽어 설정에 반영할 때까지 다른 커널 호출을 막는다. 스트리밍 문서에는 오버레이와 서브플롯이 없으므로 스트리밍 경로는 모든 시리즈로 기본 축을 맞춘다. 래퍼의 스트리밍 경로는 일반 busy 토큰 없이 축 반영과 렌더링 완료를 기다린다. 저수준 스트리밍 호출은 요청만 등록하므로 호스트가 작업을 계속 실행해야 한다. 범위 끝은 반올림하지 않는다. 눈금은 범위 안에서 읽기 좋은 값으로 배치한다. `autoFitColorbar(pad)`는 색상 막대가 매핑하는 모든 컬럼(행렬 값, 산점도 `point_color_map`, 점 벡터의 색상 컬럼과 격자 벡터 색상 격자의 모든 컬럼)의 통계로 색상 막대를 맞춘다. 색상 막대가 없는 차트는 바꾸지 않는다. `autoFitX(col, pad)`·`autoFitY(col, pad)`는 단일 컬럼 통계를 사용하며 오차 막대를 반영하지 않는다. `fitConfig(config, pad)`는 설치하지 않은 후보 설정을 받아, `fitRanges`와 같은 코드로 모든 레이어의 범위를 상주 컬럼 통계에 맞춘 설정 JSON을 돌려준다([#312](https://github.com/shim9610/figgy/issues/312)). 여백은 `pad`(유한한 0 이상의 값)를 쓰고, 설치된 차트는 바꾸지 않는다. `fitYAxesConfig(config, pad)`는 모든 X 축을 받은 그대로 돌려주고 Y 축만 맞춘다. 설정에는 수동 범위 표시가 없으므로 손으로 고정한 Y 범위는 호스트가 결과에 다시 넣는다. 등록되지 않은 시리즈를 이름으로 가리키는 레이어(`layer_series_unknown`), 잘못된 여백(`fit_padding`), 스트리밍 소스, 단조 차트는 오류로 거부한다. `fitPointSizeDomain(id)`는 그 시리즈의 크기 컬럼 범위로 `point_size_map`의 범위를, `fitVectorScale(id, target)`은 U/V 컬럼 범위로 가능한 가장 긴 벡터가 `target`이 되도록 벡터 배율을 정한다. 둘 다 컬럼을 읽어 오지 않고 풀의 통계만 쓰며, 그 시리즈의 스타일만 바꾼다. 범위가 비었거나 유한하지 않거나 한 값뿐이면 스타일을 그대로 두고 오류로 거부한다. 진단용 `loadDemo()`는 저수준 `FiggyChart`에만 있고 `debug-api` 기능으로 빌드할 때만 있다(#499). |
| 행렬·막대 정보 | `setContourNiceLevels(series_id, target_count, use_colormap_colors)`는 색상 막대 눈금 규칙으로 등고선 값을 만들고 시리즈 설정에 기록한 뒤 레벨 수를 반환한다. `seriesDrawInfo(series_id)`는 `{ drawn_count, cols, rows, truncated }`를 반환한다. 저수준 WASM과 래퍼 모두 객체를 반환한다(#499). |
| 피킹 기준 | 최종 장식 픽셀 대신 원본 점·선분을 기준으로 한다. 산점도는 지정한 기호 반지름을, 선은 인접 원본 점 사이의 직선을 사용한다. 점선의 공백, 사각 끝 모양, 스케치의 흔들림은 판정 경로에 영향을 주지 않는다. |
| 설정 읽기·쓰기 | `getConfig()` / `setConfig(config)`, `getSeries()` / `setSeries(series)`, 저장용 텍스트 형식 `getConfigJson()` / `setConfigJson(text)`, `getSeriesJson()` / `setSeriesJson(text)`(#499). `setColorbarAxis(axis)`는 색상 막대의 전체 `AxisOptions`를 교체한다. `setSubplotArea(i, { x, y, width, height })`는 서브플롯 `i`의 테두리를 문서 픽셀 좌표(`getConfig`의 `chart_area`와 같은 좌표)에 놓는다(#205). 부모 차트 안(인셋)이든 다른 패널 위든 바깥이든 어디든 둘 수 있고, 서브플롯의 플롯이 들어가지 않는 크기는 오류이며 문서는 바뀌지 않는다. `subplotArea(i)`는 그 테두리를 같은 `{ x, y, width, height }` 객체로 돌려주고, `setSubplotBackground(i, color)`는 서브플롯의 `plot_background`(색 JSON 또는 `null`)를 바꾸고, `setSubplotTextScale(i, mode)`는 서브플롯의 글자가 셀 크기를 따를지(`"Auto"`, 기본값) 저장된 크기 그대로 그릴지(`"Fixed"`)를 정하며(#292), `subplotTextScale(i)`는 그 모드(`"Auto"` 또는 `"Fixed"`)를 돌려주고, `subplotTextFactor(i)`는 지금 그 서브플롯의 글자에 곱하는 배율(0.5~1)을 돌려준다(#295). 배율은 `setSubplotArea`, 테두리 드래그, 부모 차트 크기 변경을 따라 바뀌고 저장된 글자 크기는 바뀌지 않는다. `insets()`는 지금 다른 패널의 플롯 안에 놓인 서브플롯의 인덱스를 그려지는 순서(아래부터)로 담은 배열을 돌려준다. `setSubplotDock(i, { parent, side, gap?, thickness })`는 서브플롯 `i`를 다른 패널의 플롯 한쪽 변에 붙은 주석 트랙으로 만들고 그 변에 맞는 축 연결(`Left`·`Right`는 `link_y`, `Top`·`Bottom`은 `link_x`)도 함께 켠다(#647). `parent`는 `"Parent"` 또는 `{ "Subplot": j }`(`j`는 `i`보다 작다), `side`는 `"Left"`, `"Right"`, `"Top"`, `"Bottom"`, 그리고 극좌표 부모 둘레의 고리인 `"Outer"`(바깥), `"Inner"`(안쪽 구멍)이며(#666, 고리는 `link_x`를 켜고 부모와 트랙이 모두 극좌표여야 한다), `gap`과 `thickness`는 논리 픽셀이다. `null`을 주면 트랙을 떼고 축 연결은 그대로 둔다. 규칙에 맞지 않는 값은 오류이며 문서는 바뀌지 않는다. `subplotDock(i)`는 그 값을 같은 객체나 `null`로 돌려준다. `setBackground(color)`는 차트 영역 전체를 채우는 `background`(색 JSON 또는 `null`, #265)를 바꾼다. `applyTheme(name)`은 테마 `name`을 문서 전체(차트와 오버레이, 모든 서브플롯, 그 위의 시리즈)에, `applyThemeTo(name, scope)`는 `scope`가 고른 차트에 적용한다(#265, #291, #295). 맞춘 레이아웃(`layout_state: "fitted"`)은 바뀐 글자 크기에 다시 맞추고, 고정된 레이아웃(`"fixed"`)은 다른 편집처럼 그대로 둔다(#469). 이름은 테마 계열(`gallery`, `cool-slate`, `midnight`, `warm-paper`, `dashboard`, `dashboard-dark`)이다. 차트와 범위 안의 서브플롯이 각자 자기 종류의 구성원을 받으므로 종류가 다른 서브플롯도 한 번에 꾸민다. `themeNames()`는 이 이름들을 문자열 배열로 돌려준다. 계열과 종류는 [테마](USAGE.md#테마)에 있고, 그 밖의 모양은 아래의 직접 만든 테마로 적용한다. `scope`는 `"all"`(기본 차트와 모든 서브플롯), `"base"`(기본 차트만), 인덱스 배열(그 서브플롯만, `[0, 2]`), `"base"`가 든 배열(기본 차트와 그 서브플롯, `["base", 0]`) 중 하나다(Rust의 `ThemeScope`). 축 범위, 텍스트, 주석, 레이어 구조, 선택은 그대로 둔다. 계열이 아닌 이름이나 잘못된 목록이면 아무것도 바꾸지 않고 `code`가 붙은 오류를 던진다(아래 오류 코드 참고). 모르는 이름의 오류에는 계열 이름이 적힌다. `theme(name)`은 계열 `name`에서 이 차트가 받는 구성원을, `subplotTheme(i, name)`은 서브플롯 `i`가 받는 구성원을 일반 객체(색은 `{r, g, b, a}`)로 돌려준다. 그 객체를 고쳐서 `applyCustomTheme(theme)`에 넘기면 차트와 서브플롯 가운데 테마의 종류인 것(과 아직 시리즈가 없는 것)에 적용하고 다른 종류는 그대로 두며, `applyCustomThemeTo(theme, scope)`는 `applyThemeTo`와 같은 `scope` 값으로 범위를 정하되 범위 안의 차트가 모두 테마의 종류여야 한다(#295). `[0]`은 기본 차트의 종류와 관계없이 서브플롯 0만 꾸민다. 직접 만든 테마는 그 그리기 스타일이 범위 안의 시리즈를 모두 그릴 수 있어야 한다. `FiggyBoundedChart.applyTheme(name)`은 원형 차트에 계열의 원형 구성원을 적용하고, `FiggyBoundedChart.themeNames()`는 계열 이름을 돌려준다. `FiggyChart`의 이 메서드들은 `<figgy-chart>`에도 있다. |
| 프리셋 | `applyAxisPreset(preset)`, `applyColorCycle(cycle)`, `colorCycleCss(cycle)`: 프리셋 이름 문자열(`"OpenOutward"`, `"Balanced"`)을 받는다(#499). `themeWithPalette(name, cycle)`은 `theme(name)`과 같은 구성원을 팔레트만 프리셋 `cycle`로 바꿔 돌려주고(`applyCustomTheme`에 넘긴다), `FiggyBoundedChart.applyThemeWithPalette(name, cycle)`은 원형 차트에 계열의 원형 구성원을 프리셋 팔레트로 적용한다(#357). 프리셋의 출처와 라이선스는 [Palette presets](USAGE.md#palette-presets)에 있다. |
| 포인터 입력 | 웹 래퍼가 포인터 이벤트를 처리한다. 직접 전달할 때는 `onPress(x, y)`, `onMove(dx, dy)`, `onRelease()`, `hasSelection()`을 사용한다. 이 경로는 활성 레이어를 따른다. `"Annotations"`가 활성이면 선택된 주석의 핸들이 먼저 답하고, 그다음 위치의 주석 항목을 선택해(요소 선택은 지움) `onMove`로 끌며, 주석이 없는 곳을 누르면 아래 공유 요소로 넘어가고 주석 선택을 지운다. `hasSelection()`은 요소나 주석이 선택돼 있으면 `true`다. 값 라벨은 CPU 히트 맵에 없으므로, 피킹이 돌려준 `label_id`로 `pressValueLabel(label_id)`를 호출해 선택하고 끌기를 시작한다. 이후 `onMove`가 그 시리즈의 `labels.offsets`를 바꾸고 `onRelease`가 끝낸다. 파인만 도표(#234)의 꼭짓점·전파자·라벨은 `pickPoint`가 `kind`(`"feynman_vertex"`·`"feynman_propagator"`·`"feynman_label"`)와 `index`, 라벨이면 `part`로 돌려준다. 이 값으로 `pressFeynman(series_id, kind, index, part)`를 호출하면 선택과 끌기가 시작되고, `onMove`가 꼭짓점을 옮기거나(첫 끌기가 배치를 확정한다) 전파자를 휜다. 라벨은 값 라벨 끌기와 같은 경로로 오프셋을 옮긴다. 래퍼는 시리즈를 등록할 때 도표의 자동 배치를 확정하며, 시리즈를 직접 고친 뒤에는 `placeFeynmanVertices(series_id)`로 다시 확정한다. `onMove`로 끄는 장식이나 주석은 6 캔버스 픽셀 안에서 차트와 플롯의 중심, 자기 축의 중심선, 다른 움직일 수 있는 요소의 가장자리와 중심에 붙고, 끄는 동안 가이드 선을 그린다(#440). `onRelease`와 `clearSelection`이 가이드를 지운다. 저수준 `FiggyChart`의 호스트는 Alt / Option을 누르는 동안 `setSnapModifier(held)`로 붙기를 끈다. `<figgy-chart>`는 포인터 이벤트의 `altKey`로 이를 직접 처리하며, 호스트가 `setSnapModifier(true)`를 부르면 `false`를 줄 때까지 키와 관계없이 누른 상태로 둔다(#499). 문서의 `snap_to_guides`가 `false`이면 붙지 않는다. 가이드는 문서에 저장하지 않고 출력에도 그리지 않는다. `onPress`의 반환값과 `hasSelection()`의 차이는 [3.4절](#34-이벤트-입력--포인터를-모델-정책으로-그대로-전달)을 참고한다. `"Base"`가 활성이면 서브플롯의 플롯이나 테두리를 눌러 끌면 서브플롯 전체가 정수 픽셀 단위로 움직이고, 선택된 테두리의 조절점은 크기를 바꾼다. 부모 차트 밖으로도 나갈 수 있다(#205). 끄는 동안 래퍼는 문서 배치를 고정하고(`ChartMut::hold_display`) `onRelease()`가 고정을 풀어 문서를 다시 캔버스에 맞춘다. 그래서 `onRelease()`는 `Result<(), JsValue>`를 돌려주며 실패하면 throw한다. |
| 선택 표시 | `setPickedData(picked)`는 `DataSelectionsConfig` 또는 `null`로 `Config.picked_data`만 교체한다(저수준 `FiggyChart`도 같은 객체를 받는다). 점·막대·셀·등고선·값 라벨 선택이 모두 여기에 들어간다. `null`은 표시를 지운다. 객체의 모든 필드를 생략할 수 있으므로, `DataSelectionsConfig`에 없는 필드(잘못 쓴 이름, 선택 전체로 넘긴 `pickData` 결과)는 버리지 않고 `code`가 `"json"`인 오류로 거부하며 선택은 그대로 둔다. `refs`의 항목은 자기 필드와 그 `pickData` 결과가 함께 싣는 필드(`distance_px`, 막대의 `extent_px`, 값 라벨의 `label_id`, 메시의 `vertex_index`)를 받으므로 결과를 그대로 넣을 수 있고, 값이 `null`인 필드는 생략한 것으로 읽는다. 문서(`setConfig`의 `Config.picked_data`)는 전과 같이 읽는다. |
| 배경 | `setClearColor({ r, g, b, a })`(#499, `setBackground`와 같은 색 객체)는 선형 RGBA를 성분별 0~1로 제한하고 다시 그리기를 요청한다. 유한하지 않은 성분(NaN, ±Infinity)은 0으로 읽는다. 화면 상태만 바꾸므로 Config JSON이나 축 이미지는 갱신하지 않는다. |
| 출력 | `exportPng(scale)`은 PNG의 `Uint8Array`를 비동기로 반환한다. 문서 출력이므로 오버레이 레이어와 서브플롯도 함께 그린다. |
| 제목 | `setTitle`, `setXTitle`, `setYTitle`, `setColorbarTitle`. `$…$` 구간은 수식이다(3.8절 「라벨 속 수식」). 색상 막대 제목에 빈 문자열을 주면 숨긴다. `setTitle`은 헬퍼이므로 제목이 제목 영역보다 높으면 `chart_title.top_margin`을 함께 늘린다. 영역에 들어가는 제목은 여백을 바꾸지 않는다. |

점별 스타일은 `setSeries(series)` / `getSeries()`로 설정하며 전용 WASM 메서드는 없다. 정밀 모드의 산점도는 `point_style_table` / `point_style_index_column` / `point_style_overrides`를, 오차 막대는 `error_bar_style_table` / `error_bar_style_index_column` / `error_bar_style_overrides`를 사용한다. 값 컬럼에 따른 점 색상·크기는 산점도의 `point_color_map` / `point_size_map`으로 지정하며, 색상 매핑에는 `colorbar`가 있어야 한다. 스케치·은하수·별자리 스타일은 이 매핑을 모두 무시한다.

<a id="figgy-chart-kernel"></a>

`element.kernel`로 저수준 WASM `FiggyChart`에 직접 접근할 수 있다. 이 getter는 작업 중이면 `code`가 `"busy"`인 오류를, 준비 전이면 `"not_ready"`인 오류를 던진다. 받은 객체로 하는 호출은 웹 래퍼의 작업 중 접근 제한과 수명 관리를 거치지 않는다. 예전에 이 경로로만 쓰던 [주석 레이어 메서드](#annotation-layer)(`annotations`, `addAnnotation`, `setAnnotation`, `removeAnnotation`, `dragAnnotation`, `hitAnnotation`, `annotationHandle`, `annotationVertex`, `addCornerNote`, `selectAnnotation`, `selectedAnnotation`, `setAnnotationsVisible`, `annotationWarnings`, `pointerToAnchor`), `setCategoricalDocument`·`setBoxplotDocument`·`setRadarDocument`, `registerRecord`·`registerRagged`·`registerTriangles`·`removeTriangles`·`registerTree`·`removeTree`, `decorationBounds`, `autoFitSubplot`, `zoomView`, `pressFeynman`·`pressRangeLink`·`pressEnergyLabel`·`setLinkExitOffset`, `setSnapModifier`는 #499부터 요소가 바쁨 게이트와 변경 경로를 거쳐 전달한다. `selectionDetails()`와 `stepSelection(dx, dy)`도 요소의 전달 메서드로 호출한다(#468). `selectionDetails()`는 작업 게이트를 잡으므로 읽기가 끝날 때까지 프레임과 포인터 편집이 기다린다. 이 경로로 비동기 호출을 하면 끝날 때까지 같은 요소의 다른 호출을 막는다. 연결이 끊기거나 `free()`를 호출하면 커널이 해제되므로 받은 객체를 보관하지 말고 호출할 때마다 `element.kernel`로 다시 얻는다.

<a id="exact-streaming"></a>

<a id="공개-후보-자동-실행과-원본-구간-공급"></a>

## 6. 스트리밍 자동 실행과 원본 구간 공급

아래 API는 figgy 0.10.0부터 제공한다. `renderChart()`가 작업 실행을 관리하므로 앱에서 `frame()`을 반복 호출할 필요가 없다. `renderChart()`가 실행하는 단계(자동 스트림 요청과 단계, 구간·선택·작업 호출, 청크 예산, GPU 완료 대기)는 `figgy-chart.js`와 커널 사이의 프로토콜이다. 이 메서드들의 JS 이름은 밑줄로 시작하며(`_requestAutoStreamingChart`, `_autoStreamChartStep` 등) 요소에서는 빠졌다(#499). 동작은 그대로다. 네이티브 Rust의 빌린 `ColumnSource` 방식과 청크 실행 API도 계속 사용할 수 있다.

![figgy의 상주 및 비상주 화면 렌더링 구조](https://raw.githubusercontent.com/shim9610/figgy/807327081b97d20964cc96ce543dfb93a27499be/crates/renderer/assets/streaming-architecture-kr.png)

그림은 컬럼 기반 렌더러의 상주 데이터 재사용, 청크 스트리밍과 CPU 래스터 갱신을 화면 갱신 루프 안에서 구분한다. 선택적인 GPU 캐시와 출력 시 원본 재공급은 아래 본문에서 설명한다. 브라우저에서는 다음과 같이 역할을 나눈다.

| 계층 | 관리하는 상태와 역할 |
|---|---|
| 호스트 원본 저장소 | 같은 리비전의 TypedArray나 `readRange` 공급자를 다시 그리기·조회가 끝날 때까지 유지한다. 파일 파싱과 Worker 입출력도 담당한다. |
| 웹 래퍼 | 필요한 구간을 요청·전달하고 rAF, GPU 완료 대기, 취소 신호, 진행 알림과 Promise를 관리한다. |
| 렌더러 | 설정·시리즈·소스 리비전·처리 위치·청크 통계를 관리한다. 연결된 컬럼 전체를 자동으로 상주 풀에 옮기지 않으며, 현재 화면에 필요한 원본 행을 패킹 캐시에 보관할 수 있는지 판단한다. |
| GPU 렌더링 | 명시적으로 등록한 상주 컬럼은 `ColumnPool`에서 읽는다. 스트리밍은 제한된 청크를 올려 화면 밖 렌더 타깃에 누적한다. 지원되는 차트에서는 예산이 허용할 때 현재 화면의 원본 행만 차트별 패킹 캐시에 유지한다. 데이터를 줄이는 LOD·데시메이션은 적용하지 않는다. |

완료된 패킹 캐시의 점·선 피킹은 GPU 행을 조회하며, 그 밖의 비상주 스트림은 즉시 피킹을 지원하지 않는다. 배율을 지정한 PNG는 원본을 다시 읽어 해당 해상도로 그린다. 따라서 화면 렌더링이 끝나도 크기·DPR 변경이나 이미지 출력에 사용할 원본 공급자를 유지해야 한다. 같은 리비전의 원본은 바꾸지 않으며, 수정하면 새 리비전으로 등록한다. 원본 도형을 빠짐없이 처리하더라도 GPU 백엔드나 렌더 패스에 따라 안티앨리어싱 픽셀값은 달라질 수 있다.

```js
await chart.ready;
// 값은 예시 정책이다. 실제 사용량과 admission 결과에 맞춰 정한다.
chart.configureStreaming({
  maxActiveCharts: 1,
  maxInFlightChunks: 2,            // 업로드 슬롯 수
  maxColumnsPerChunk: 8,
  maxChunkInputBytes: 2 * 1024 ** 2,
  maxInFlightGpuBytes: 16 * 1024 ** 2,
});
const columns = [
  { id: "x", revision: 1, length: rowCount, encoding: "f64" },
  { id: "y", revision: 1, length: rowCount, encoding: "f32" },
];
chart.registerStreamingColumnSources(
  columns.map(c => c.id), columns.map(c => c.revision),
  columns.map(c => c.length), columns.map(c => c.encoding),
);
chart.setSeries([{
  series_id: "signal", label: null, x_column: "x", y_column: "y",
  render_type: { Line: { line: {
    line_style: "Solid", line_color: { r: 0.12, g: 0.47, b: 0.71, a: 1 }, line_width: 1.5,
  } } },
}]);
chart.setSeriesLabel("signal", "Signal");
const job = chart.renderChart({
  columns,
  // 원본 저장소의 구간 읽기: 배열 길이는 반드시 length와 같아야 한다.
  readRange: ({ id, revision, offset, length, encoding }) =>
    sourceStore.readRange({ id, revision, offset, length, encoding }),
  maxPrimitivesPerChunk: 262144,
  maxFrameTimeMs: 8,
  stallTimeoutMs: 30000,
  onProgress: progress => updateProgress(progress),
});
// 새 차트이고 표시 범위를 모를 때만 요청한다. 두 호출 사이에 await를 넣지 않는다.
const fitted = chart.autoFitAll(0.05);
const [result] = await Promise.all([job.done, fitted]);
if (result.status !== "complete") {
  throw new Error(`stream ${result.status}`);
}
const png = await chart.exportPng(2);
// 화면을 버릴 때: await job.cancel();
```

### 원본 공급과 작업 실행

- `columns`에는 필요한 수만큼 컬럼을 지정할 수 있다. 전체 배열을 갖고 있다면 `{ id, revision, values: typedArray }`를 전달하고 `readRange`를 생략한다. 웹 래퍼는 배열 참조를 보관하고 필요한 구간만 읽어 올린다. Worker에서 만든 구간은 전송 가능한 버퍼로 넘길 수 있다. 파일 파싱·원본 저장·Worker 입출력은 호스트가 담당한다.
- 작업이 끝나도 원본 참조나 `readRange`를 유지한다. 크기·DPR 변경과 이미지 출력에 같은 리비전의 원본이 필요하기 때문이다. 같은 리비전의 값을 수정하거나 버퍼를 분리(detach)하지 않는다. 수정하면 새 리비전으로 등록한다. `job.cancel()`이나 컴포넌트 해제 시 해당 작업이 보관하던 참조를 놓는다.
- 설정·시리즈·소스 리비전·처리 위치는 렌더러가 관리한다. 웹 래퍼는 구간 요청과 완료 알림을 연결한다.
- `maxFrameTimeMs`는 실제 동기 제출 시간에 맞춰 청크 크기를 조절하기 위한 목표값이다. 브라우저 스케줄링·데이터 공급자·GPU 명령의 실행 시간을 강제로 제한하지는 않는다. 작업은 MessageChannel과 GPU 완료 알림으로 진행하고 화면 표시는 rAF에 맞춘다.
- `job.done`은 `{ status, submittedPrimitives, totalPrimitives }`로 이행된다. `status`는 `"complete"`, `"cancelled"`, `"superseded"` 중 하나이며, 실패하면 Promise가 거부된다. 완료된 패킹 캐시는 `job.done`이 아니라 `streamStatus().view_residency.state`의 `"resident"`로 확인한다. `job.cancel()`은 제출한 GPU 작업의 자원 회수까지 기다린다. 실행 중인 GPU 명령을 강제로 중단하지는 않는다. 이전 작업의 데이터 응답이 늦게 와도 새 작업에 반영하지 않는다.
- 일반 점·선의 원본 구간 업로드는 GPU 작업 버퍼와 제한된 수의 staging 슬롯을 재사용한다. 슬롯 수는 `configureStreaming`의 두 번째 인자(`maxInFlightChunks`)를 넘지 않으며, GPU 복사와 다시 매핑하는 작업이 끝나지 않았으면 `backpressure`로 기다린다. 호스트는 GPU 완료를 기다리고 브라우저 이벤트 루프에 실행 기회를 줘야 한다. 초기 fit으로 다시 그릴 때도 슬롯을 유지한다.
- 취소·교체로 더 쓰지 않는 버퍼와 텍스처는 앞서 제출한 GPU 작업이 끝나면 `destroy()`로 해제한다. 그래서 GPU 메모리 반환이 JavaScript GC를 기다리지 않는다. 사용 중인 버퍼는 해제하지 않는다.
- `streamStatus()`는 상태만 조회한다. 완료 후에도 누적 도형 수·리비전·작업 ID를 유지한다. 같은 입력을 다시 요청하면 원본을 다시 읽거나 그리지 않는다.

<a id="streaming-fit"></a>

### 첫 스트림의 범위 맞춤과 이후 조작

**스트리밍 자체는 자동 맞춤을 켜지 않는다.** 새 차트의 표시 범위를 모르면 호스트가 첫 청크 전에 한 번 요청한다. 렌더러는 원본 구간을 앞으로 읽으면서 누적 범위를 계산한다. 새 청크로 범위가 넓어지면 앞서 그린 데이터 이미지를 GPU에서 리스케일하고 새 청크를 이어 그린다. 축과 눈금은 새 범위로 따로 그리므로 이전 눈금이 이미지와 함께 늘어나거나 잔상으로 남지 않는다.

숫자 눈금 라벨은 현재 축 범위에서 실제 글자 크기와 화면 길이를 재어, 일정한 간격으로 표시한다. 화면을 넓히거나 확대하면 생략했던 숫자가 다시 나타난다. 글꼴 크기와 설정의 주 눈금·격자 간격은 유지하며, 지수 표기·반전 축·색상 막대에도 같은 규칙을 적용한다. PNG 배율에 맞춰 글자 사이 여백도 함께 커진다.

초기 fit의 중간 화면은 미리보기다. 리스케일 때문에 점 크기·선 두께·선명도가 잠시 달라질 수 있다. 전체 범위가 확정되면 원본을 한 번만 다시 읽어 정밀하게 그린다. 이 두 번째 읽기에서도 새 청크가 반영된 화면 구역부터 갱신하고, 나머지 구역은 첫 번째 읽기의 미리보기를 유지한다. 화면 전체를 지우거나 끝날 때까지 표시를 멈추지 않는다. 두 이미지를 덧그리지 않고 픽셀마다 하나를 선택하므로 반투명 중첩이나 AA가 이중으로 합성되지 않는다. 글씨·축·선택 표시는 별도로 한 번만 그린다.

아직 처리하지 않은 도형이 같은 픽셀에 겹치면 중간 모습은 잠시 달라질 수 있다. 완료 시에는 정밀 누적 결과만 사용하며, 최종 화면과 PNG는 리스케일된 이미지를 확대해서 만드는 결과물이 아니다. 부분 갱신에는 화면 크기·MSAA에 비례하는 임시 텍스처 두 장과 작은 구역 버퍼가 필요하다. 전체 GPU 예산에 여유가 없으면 미리보기를 유지하다가 완료 후 교체한다. 원본 데이터 크기나 청크 수에 따라 메모리가 계속 늘어나지는 않는다.

일반 점·선은 최초 순방향 처리와 마지막 정밀 렌더링으로 전체 구간을 두 번 읽는다. 청크 경계의 인접 값과 스타일별 GPU 계산에 필요한 읽기는 별도다. 뷰 패킹 캐시는 마지막 정밀 렌더링에서 만든다.

`submittedPrimitives`는 초기 순방향 처리의 진행량을 유지하며 마지막 정밀 렌더링 중에도 되감기지 않는다. 값이 `totalPrimitives`에 도달한 것만으로 완료로 판단하지 않는다. 최종 화면과 설정이 확정된 `complete` 또는 웹 래퍼의 `job.done`을 기다린다. 확정 설정에는 축 범위와 그 범위에 맞는 눈금 간격·표기 형식이 함께 반영된다.

| 상황 | 호출 방법 | 결과 |
|---|---|---|
| 범위를 모르는 새 차트 | 첫 청크 전에 자동 맞춤 요청 | 처리한 청크까지의 범위로 계속 맞추고, 완료 시 최종 범위 확정 |
| 저장한 차트 열기·수동 범위로 시작하기 | 설정을 복원하고 렌더링만 요청 | 저장되거나 지정된 범위 유지 |
| 확대·축소·이동 후 다시 그리기 | 범위를 바꾸고 렌더링만 요청 | 사용자가 정한 범위 유지 |
| 전체 데이터를 다시 보고 싶을 때 | `autoFitAll(padding)` 재호출 | 현재 연결된 전체 시리즈에 맞춤 |
| 과거에 저장한 범위로 정확히 돌아가기 | 저장해 둔 축 범위를 설정에 복원 | 당시 범위 복원 |

진행 중인 자동 맞춤 요청은 요청 당시의 설정과 시리즈에 속한다. `setConfig()`·`setSeries()`로 설정이나 시리즈를 복원하거나 작업을 취소하면 이전 요청을 해제한다. 같은 WASM 객체로 다른 차트를 표시해도 이전 차트의 맞춤 요청을 이어받지 않는다. 다시 맞춰야 한다면 설정과 시리즈를 모두 적용한 뒤 명시적으로 요청한다.

창 크기나 DPR이 바뀌면 실제 캔버스 픽셀 크기와 `resize(width, height)`를 함께 갱신한다. 장치의 `max_texture_dimension_2d`를 넘는 변은 거부하며 아무것도 바꾸지 않는다(음수 JavaScript 값은 아주 큰 `u32`로 들어온다). 표면 재구성이 실패해도 표시 배치는 이전 표면에 그대로 남는다. 저수준 스트리밍 호스트는 `_requestAutoStreamingChart()`를 다시 호출해 새 크기의 표시 타깃을 요청하고 완료까지 진행한다. 이때 `autoFitAll()`은 호출하지 않는다. 저장된 축 범위와 문서 크기는 유지하고, 글자·테두리·최종 데이터를 새 해상도로 그린다. 작은 캔버스를 CSS로 늘린 상태를 최종 화면으로 사용하지 않는다.

자동 맞춤은 현재 데이터로 범위를 계산하는 동작이다. 데이터와 여백이 같으면 처음 맞춘 범위로 돌아가지만, 데이터가 바뀌었다면 새 데이터에 맞춘다. `padding`은 유한한 0 이상의 수이며, `0`은 여백 없음, `0.05`는 5% 여백이다. 범위 계산과 통계 재사용은 렌더러가 담당한다.

현재 `Config`의 축 `min`·`max`는 숫자다. 기본값만 보고 새 차트인지, 사용자가 그 범위를 선택했는지 구분할 수 없으므로 생성·불러오기 흐름에서 자동 맞춤 여부를 정한다. 이 구분을 위해 `null`이나 생략한 범위를 전달하지 않는다.

**웹 래퍼(`<figgy-chart>`)**에서는 위 예제처럼 `renderChart()`로 원본 공급자를 연결한 직후, 같은 동기 호출 구간에서 `autoFitAll()`을 호출한다. `await job.done` 뒤에 요청하면 첫 렌더링이 기존 범위로 진행된다. 반대로 `readRange` 공급자를 연결하기 전에 맞춤을 요청하면 다시 공급할 원본이 없으므로 `autoFitAll()`이 반환한 Promise가 거부된다. 두 Promise를 함께 기다리고, 취소·대체된 작업의 결과를 현재 차트에 반영하지 않는다.

확대·이동이 끝난 뒤 전체 데이터를 다시 보려면 원본 공급자를 유지한 상태에서 다음과 같이 호출한다. 이 호출은 범위 반영과 렌더링 완료까지 기다린다.

```js
await chart.autoFitAll(0.05);
const fittedConfig = chart.getConfig();
// 속성 패널·저장 기능은 렌더러가 확정한 fittedConfig를 사용한다.
```

**저수준 WASM(`FiggyChart`)**은 실행 순서가 다르다. 컬럼과 시리즈를 등록한 뒤 `await chart.autoFitAll(padding)`으로 요청을 등록하고, `_requestAutoStreamingChart(maxPrimitivesPerChunk)`를 호출한다. 이후 호스트가 `_autoStreamChartStep(...)`과 `frame()`을 계속 실행한다. 밑줄로 시작하는 이 이름은 `figgy-chart.js`가 쓰는 내부 프로토콜이며 다음 릴리스에서 예고 없이 바뀔 수 있다(#499). 이 경로의 스트리밍 `autoFitAll()`은 요청 등록까지만 기다리므로 반환 직후의 설정을 최종 맞춤 결과로 저장하면 안 된다. GPU 완료를 기다리며 `complete`까지 진행한 뒤 `getConfig()`를 읽는다. `all_submitted`는 제출 완료이며 최종 화면 반영 완료와 다르다.

**네이티브 Rust의 자동 스트리밍**은 등록된 차트에 아래 순서로 요청한다. `renderer`, `chart_id`, `view`, `options`는 호스트가 준비한 기존 객체다.

```rust
renderer.request_stream_auto_fit(chart_id, 0.05)?;
renderer.request_auto_streaming_chart(chart_id, &view, options)?;
```

이후 호스트의 기존 실행 루프에서 `_autoStreamChartStep`으로 요청된 원본을 공급하고, `prepare_registered`와 그리기로 중간 결과를 표시한다. GPU 완료도 처리하며 `Complete`까지 진행한 뒤 `chart(chart_id).config()`로 확정된 범위를 읽는다. `_requestStreamAutoFit`은 자동 스트리밍용 요청이며, 명시적 청크 실행 API나 상주 렌더링의 범위를 바꾸는 호출은 아니다. 이후 사용자가 범위를 바꿔 다시 그릴 때는 이 요청을 반복하지 않는다.

첫 맞춤이 끝난 뒤에도 같은 리비전의 원본을 다시 공급할 수 있어야 한다. 범위가 넓어졌을 때의 재그리기, 자동 맞춤 재요청, PNG 출력에 필요하다. JavaScript에서 청크별 최솟값·최댓값을 별도로 계산하거나 렌더러의 확정 범위를 매 프레임 덮어쓰지 않는다.

### 화면 변경, 선택과 출력

- 데이터나 표시 범위가 바뀌면 다음 작업 단계에서 최신 상태로 교체한다. 제목 같은 장식만 바뀌면 데이터 처리 위치와 누적 이미지를 유지한다. 크기·DPR 변경 시에는 새 픽셀 해상도로 원본을 다시 그린다.
- `await autoFitAll()`은 통계로 계산한 축 범위의 반영과 렌더링 완료를 기다린다. 일반 비동기 호출의 `busy` 토큰을 잡지 않으므로 스트리밍 실행은 계속 진행된다. 통계는 최초 구간 업로드 때 수집하고 렌더러가 리비전별로 재사용한다.
- 첫 스트림과 자동 맞춤 버튼의 호출 순서는 [범위 맞춤 사용법](#streaming-fit)을 따른다. 일반 재그리기는 자동 맞춤을 켜지 않는다.
- 선택만 바뀌면 데이터 스트림을 다시 시작하지 않는다. 선택한 원본 구간만 요청하고 새 GPU 자원이 준비될 때까지 이전 표시를 유지한 뒤 한 번에 교체한다. 공급이 실패해도 이전 표시를 유지하고 `figgy-error`로 알린다. 취소되거나 다른 선택으로 대체된 요청의 지연 응답은 무시한다. 출력은 시작 당시의 선택을 사용하므로 이후 화면 선택과 섞이지 않는다.
- 완료된 패킹 캐시가 있으면 `pickPoint` / `pickData`가 GPU의 점·선에서 원본 행 인덱스를 반환한다. 원본을 다시 읽지 않는다. `nextViewPointIndex(sourceId, seriesId, current, forward)`는 캐시에 남아 있는 행 중 다음·이전 원본 인덱스를 동기적으로 반환하며, 대상이 없으면 `null`이다. 이 조회로 GPU 피킹이나 공급자 요청을 다시 실행하지 않는다.
- 패킹 캐시가 없거나 아직 준비 중인 비상주 스트림의 피킹은 즉시 `null`을 반환한다. 상주 차트의 피킹은 계속 지원한다. 이미 아는 인덱스의 선택 표시는 필요한 원본 구간만 읽어 처리한다.
- `exportPng`는 문서 크기와 출력 배율에 맞춰 원본을 다시 그린다. 화면 텍스처를 늘리지 않으며 화면 작업의 처리 위치나 누적 이미지는 바꾸지 않는다.
- `exportSvg` / `exportPdf`는 스트리밍으로 표시 중인 차트를 거부한다. 상주 차트에서만 사용할 수 있다.

### GPU 캐시와 메모리 한도

- `inspectColumnAdmission(metadata)`는 전체 컬럼을 명시적으로 등록할 때 필요한 인코딩 크기·한도·거부 이유를 조회한다. 공간을 예약하거나 모든 파생 자원의 할당을 보장하는 호출은 아니며 자동 스트리밍의 실행 기준도 아니다.
- `configureAutoResidency(memoryBudgetBytes, workingSetLimitBytes)`는 전체 GPU 예산과 차트별 GPU 캐시 한도를 바이트 단위로 정한다. 예산이 현재 렌더러 사용량보다 작으면 오류를 반환한다. 지원되는 정밀 모드의 점·실선·오차 막대 차트는 스트리밍 중 현재 화면에 필요한 원본 행만 GPU에 남긴다. 완성된 패킹 페이지는 GPU로 옮기고 CPU에는 현재 청크와 작성 중인 페이지만 둔다. 화면 밖 점을 잇지만 화면을 통과하는 선과 화면에 닿는 오차 막대의 원본 행도 포함한다. 상주 한도 0은 패킹 캐시를 끈다. 연결된 컬럼 전체를 자동으로 `ColumnPool`에 넣지는 않는다.
- 표시 범위를 좁히거나 창 크기·비율·DPR을 바꿔도, 새 화면의 필요 영역이 캐시에 있으면 패킹된 원본 행만으로 다시 그린다. 캐시에는 선 두께·점 크기·오차 막대 끝과 AA 영역에 더해 가장자리 8픽셀의 여유를 포함한다. 이 여유분도 패킹 한도에 포함된다. 새로 필요한 가장자리까지 캐시가 덮지 못하면 원본 구간을 다시 요청한다. 지원하지 않는 도형, 패킹 한도 초과, GPU 예산 부족, 할당 실패 시에는 원본을 빠짐없이 그리는 스트리밍 경로를 유지한다. `streamStatus().view_residency`의 `state`, `needed_bytes`, `refusal_reason`, `picking_available`로 상태를 확인한다. `needed_bytes`는 준비 중에는 지금까지 필요한 최소 바이트 수, 완료 후에는 실제 패킹 크기다. `job.cancel()`은 해당 작업과 표시 자원을 정리한다.
- 점선·히트맵·스케치·별자리와 지원되는 은하수 스트림에는 원본 순서와 인접 관계를 보존하는 별도 GPU 캐시를 사용한다. 참조 컬럼 전체의 hi/lo 인코딩 크기 합계가 차트별 상주 한도와 장치의 단일 버퍼 한도에 들어오고 전체 GPU 예산에도 여유가 있을 때만 만든다. CPU에는 원본 복사본이 남지 않는다. 크기·DPR·축 범위·그리드·히트맵 색상 매핑 변경은 캐시된 원본으로 다시 계산하므로 이미지 확대에 따른 흐림이나 이전 설정의 잔상이 생기지 않는다. 캐시에 없는 구간, 새 데이터 리비전, 예산 초과는 일반 스트리밍으로 처리한다. 큰 컬럼의 일부만 잘라 이 캐시에 넣지는 않는다. 원본 공급자는 출력과 캐시 미적중에 대비해 계속 보관해야 한다.
- 원본 구간 캐시는 데이터 재공급 비용을 줄이는 기능이다. `view_residency`는 패킹된 뷰와 즉시 피킹 가능 여부를 나타내므로 이 캐시만 있는 차트는 여전히 `streamed`로 표시한다. 상주 한도를 0으로 내리면 원본 구간 캐시도 해제한다. 네이티브 `_autoStreamChartRequestRanges()`는 캐시 적중 시 한 청크의 GPU 작업을 진행하고 `Backpressure`를 반환할 수 있다. 완료까지 계속 호출하고 `Ready`일 때만 원본을 공급한다. 조회만 필요하면 작업을 진행하지 않는 `streamStatus()`를 사용한다.
- 웹 컬럼 풀은 16MiB로 시작하고, 업로드 공간이 부족하면 자동으로 늘어난다. 기본값은 `true`이며 장치의 스토리지 바인딩 한도와 전체 GPU 예산을 넘지 않는다. `setPoolAutoGrowth(false)`로 끄면 현재 크기를 유지한다. 할당 오류는 JS `Error.code`의 `pool_space`, `budget_exceeded`, `device_limit`, `allocation_failed`로 구분한다. 가능한 경우 `requested_bytes`, `limit_bytes`, `largest_free_bytes`, `total_free_bytes`도 제공한다. JavaScript가 정수로 정확히 표현할 수 있는 범위 안에서는 숫자, 그 밖에서는 10진 문자열로 반환한다.
- 설정이나 시리즈가 규칙을 어겨 거부되면([#215](https://github.com/shim9610/figgy/issues/215)) JS `Error`를 던진다. `message`는 규칙을 설명하는 문장이고, `code`는 어긴 규칙의 이름(`RuleKind::code`의 변형 이름을 snake_case로 쓴 것, 예: `"contour_level_count"`, `"polar_image"`)이다. 문장을 해석하지 말고 `error.code`로 분기한다. JSON을 읽는 단계에서 검사하는 규칙(양수가 아닌 등고선 라벨 `spacing_px`, 둘 이상 지정한 좌표계, 해석할 수 없는 서식 텍스트 조각이나 수식)은 JSON 해석 오류이므로 `code`가 `"json"`인 `Error`로 던진다. 다른 모든 오류도 `code`가 붙은 `Error`다([오류 코드](#error-codes), #499).
- 테마와 서브플롯의 거부([#295](https://github.com/shim9610/figgy/issues/295))도 JS `Error`를 던지며 `code`로 구분한다. 문장을 해석하지 말고 `error.code`로 분기한다.
  - `theme_unknown_name`: 테마 계열의 이름이 아니다. `names`에 계열 이름이 담긴다.
  - `theme_wrong_kind`: `applyCustomThemeTo`의 범위 안에 직접 만든 테마와 종류가 다른 차트가 있다. 그 서브플롯을 범위에서 빼거나, 다른 종류를 건너뛰는 `applyCustomTheme`을 쓰거나, 계열을 쓴다. 범위는 어느 차트든 고를 수 있다. `[0]`은 서브플롯 0만 꾸미므로 기본 차트의 종류가 달라도 된다. 오류 문장이 쓸 범위를 알려 준다.
  - `theme_draw_style`: 직접 만든 테마의 그리기 스타일이 범위 안의 시리즈(`series_id`)를 그리지 못한다. Precise 스타일로 바꾸거나 계열을 쓴다.
  - `theme_invalid`: `applyCustomTheme`에 넘긴 객체가 테마가 아니다. `theme(name)`이나 `subplotTheme(i, name)`이 돌려준 객체를 고쳐서 넘긴다.
  - `subplot_index`: 차트에 없는 서브플롯 번호다. `index`와 서브플롯 수 `count`가 붙는다.
  - `subplot_scope`: 범위 인자가 `"all"`(기본 차트와 모든 서브플롯), `"base"`(기본 차트만), 인덱스 배열(그 서브플롯만, `[0, 2]`), `"base"`가 든 배열(기본 차트와 그 서브플롯, `["base",0]`) 중 어느 것도 아니다. `"none"`은 없어졌다(`"base"`를 쓴다). `accepted`에 받는 형식이 담긴다.
  - `subplot_text_mode`: `setSubplotTextScale`의 모드가 `"Auto"`나 `"Fixed"`가 아니다. `accepted`에 그 두 값이 담긴다.
  - `subplot_area`: `setSubplotArea`의 테두리가 너무 작아 서브플롯의 플롯이 들어가지 않는다(`index`가 붙는다). 더 큰 테두리를 준다.
  - `subplot_background`, `background`: `setSubplotBackground`나 `setBackground`의 색 JSON을 읽을 수 없다.
  - `applyTheme`, `applyThemeTo`, `theme`, `subplotTheme`, `applyCustomTheme`, `applyCustomThemeTo`, `setSubplotArea`, `subplotArea`, `setSubplotBackground`, `setBackground`, `setSubplotTextScale`, `subplotTextScale`, `subplotTextFactor`, `FiggyBoundedChart.applyTheme`이 이 코드를 쓴다.
- `export_background`([#313](https://github.com/shim9610/figgy/issues/313)): `FiggyBoundedChart.exportPngWithBackground`에 넘긴 배경이 `"document"`, `"transparent"`, 성분이 0~1인 색 JSON 중 어느 것도 아니다. 아무것도 그리지 않고 문서도 그대로 둔다.
- 그 밖의 `code` 전체와 추가 필드는 [오류 코드](#error-codes) 표에 있다. 요약하면 다음과 같다.
  - 인자: `json`(값이나 텍스트를 기대한 문서 값으로 읽을 수 없음. 문서가 아닌 인자 객체(테마, 바이오 차트 옵션, 주석, 서식 텍스트, `setColorbarAxis`의 축, 서브플롯 위치와 도킹, 색)는 그 타입의 최상위에 없는 필드도 거부하며, 메시지가 그 필드와 받는 필드를 적는다. 더 안쪽에서 잘못 쓴 필드는 전처럼 무시한다. 문서(`setConfig`, `setSeries`, 문서 텍스트와 변환)는 전처럼 모르는 필드를 무시한다), `invalid_argument`, `invalid_options`, `invalid_tex`(`richTextFromTex`의 텍스트), `invalid_chunk`(열 업로드 조각), `out_of_range`, `clear_color`(`setClearColor`의 색), `series`(`legendEntry`에 없는 시리즈, `series_id`), `data_area`(데이터 영역이 없는 차트의 `dataAreaRect`), `anchor_kind`(`convertAnnotationAnchor`에 준 앵커 종류가 `"Data"`나 `"Ratio"`가 아님, `accepted`), `anchor_unplaceable`(그려진 차트에서 위치가 없는 앵커의 `convertAnnotationAnchor`).
  - 레이아웃 조회(`inspectDocumentLayout`, `inspectConfigLayout`): `config_json`(설정이 아닌 후보), `layout`(배치할 수 없는 오버레이·서브플롯·선 오프셋 구성원), `invalid_size`(1 이상의 정수 픽셀이 아닌 표면 크기).
  - 열과 id: `unknown_column`, `column_not_resident`, `empty_column`(값이 없는 원본), `duplicate_id`(이미 쓰인 id: 등록된 열과 같은 레코드·래그드·삼각형 id, 풀에 이미 있는 열 id, 다른 항목이 쓰는 주석 id), `not_found`, `stale`, `wrong_kind`, `wrong_family`, `monotonic_chart`, `no_colorbar`.
  - 단조 차트: `monotonic`, `monotonic_source_required`, `unknown_monotonic_group`.
  - 메모리와 등록: `pool_space`, `budget_exceeded`, `device_limit`, `allocation_failed`(바이트 필드), `registration_failed`, `conversion_loss`(`notes`), `annotation_json`, `annotation_invalid`(`rule`), `transaction_failed`, `document_failed`, `upload_closed`(`stage`, `column`).
  - GPU·장치·글꼴: `pipeline_failed`(`label`, `kind`), `chart_disposed`, `gpu_wait`, `gpu_readback`, `gpu_pick`, `gpu_extent`, `gpu_validation`, `device_lost`, `adapter_unavailable`, `device_creation_failed`, `surface_creation_failed`, `surface_configuration_failed`, `surface_acquire_failed`, `unsupported_surface_format`, `invalid_font`, `no_font`(`role`이 `"sans"`, `"math"`, `"handwritten"` 중 하나), 그리고 `FiggyError` 변형마다 하나인 나머지 렌더러 코드(`invalid_chart_area`, `not_prepared`, `stale_handle` 등).
  - `<figgy-chart>`: `busy`, `not_ready`, `aborted`, `streamed_source`, `stream_active`, `stream_stalled`.
  - 대체 코드: `theme_error`, `radial_error`, `pool_error`, `renderer_error`, `readiness`는 이 래퍼가 아직 이름을 붙이지 않은 종류의 테마·원형 차트·열 풀·렌더러·준비 대기 오류다. `internal`은 figgy 버그다.
  - 코드는 마이너·패치 릴리스에서 늘어날 수 있다. `error.code`로 분기하는 호스트는 기본 분기를 둔다. 래퍼가 내주는 다른 문자열 합집합(`FiggyDataPick.kind`, `FiggyPipelineFailure.kind`, `FiggyTheme.kind`, `getSeries`가 돌려주는 `FiggyDataRenderType`, `shaderSet()`, 초기화 진행 이벤트의 `scope`와 `stage`)도 마찬가지다([출력 합집합](#output-unions)).
- `gpuMemoryStatus()`는 요청 할당량의 사용 중·회수 대기·합계(`live/retired/total`), 풀 용량·점유·최대 빈 공간·백업·반환 대기량, 자원별 사용량, 컬럼별 `resident` / `streamed` 상태를 반환한다. 실제 VRAM 잔량을 측정하지는 않는다. 은하수·별자리 스타일의 미리 생성한 텍스처는 일반 집계에서 제외되며 스트리밍 출력의 실행 가능 여부를 검사할 때만 크기를 따로 고려한다.
- `await releaseUnusedGpuMemory()`는 활성 스트림이 없을 때 남은 컬럼을 GPU 안에서 작은 풀로 옮기고 이전 버퍼의 작업 완료를 기다린다. 최소 16MiB는 유지한다. 축소용 버퍼도 잠시 필요하므로 예산·장치 한도·할당 오류가 발생할 수 있다. 실패하면 기존 컬럼과 바인딩을 유지한다.
- 호스트 정책의 예로 전체 예산 `4_000_000_000`바이트, 뷰별 패킹 한도 `500_000_000`바이트를 둘 수 있다. 현재 화면의 캐시가 한도를 넘으면 스트리밍을 유지한다. 컬럼 등록 시 공간·예산이 부족하면 불필요한 컬럼 제거, 정리 완료 대기, 한 번 재시도 순서로 처리한다. 계속 실패하거나 장치 한도·실제 할당 오류가 나면 스트리밍으로 전환한다. 이 수치는 예시이며 렌더러의 기본값이 아니다.

정밀 스타일의 스트림 누적 화면에는 데이터만 저장한다. 그리드는 표시할 때 아래에 합성하므로 표시 여부·색·두께·선 모양을 바꿔도 작업 ID와 데이터 처리 위치를 유지한다. 상주 캐시가 없는 스트림도 원본 재생 없이 그리드를 갱신한다. 배경에 의존하는 다른 스타일은 그리드를 바꾸면 데이터를 다시 그린다. 원본 구간 GPU 캐시가 있으면 호스트에 같은 청크를 다시 요청하지 않는다. 정밀 스타일의 분리 합성은 텍스처를 리샘플링하거나 AA를 다시 적용하는 과정이 아니다. 다만 UNORM 색상 합성과 MSAA 반올림 때문에 배경 위에 직접 그리는 상주 경로와 색상 채널이 비트 단위로 같다는 보장은 없다. 회귀 장면에서는 채널 차이를 8비트 값 기준 최대 2로 제한하며, 반투명 점·막대 채움·테두리가 겹치는 장면은 최대 3으로 검사한다.

### 지원 범위

- 비상주 히트맵은 그리기·선택 표시·출력을 지원하지만 즉시 피킹은 지원하지 않는다. 이미 아는 셀을 표시할 때는 경계 계산에 필요한 인접 축 값만 읽는다. 자동 범위 맞춤은 GPU 격자 계산으로 범위를 구하고 결과를 리비전별로 저장한다.
- `streamingCapabilities()`는 현재 설정과 시리즈의 지원 여부·이유를 반환한다. `operations_require_completed_revision`은 조회·출력 전에 작업 완료가 필요한지를 나타낸다. 지원하지 않는 조합은 무시하거나 다른 스타일로 바꾸지 않는다. 등고선과 은하수의 스트리밍 선·별 연결은 지원하지 않는다. 극좌표 차트, 히스토그램, 영역 채우기·계단선, 벡터 시리즈, 점 색상·크기 매핑, 오버레이 레이어와 서브플롯도 상주 컬럼이 필요하므로 스트리밍 원본을 연결하면 오류를 반환한다. 히스토그램은 호스트가 나눈 구간마다 한 행이라 언제나 상주 컬럼으로 충분하다(#284). 정밀·스케치·별자리의 점선은 기존 경로 길이 스캔의 연산 순서를 유지하므로 청크가 바뀌어도 점선 간격이 처음부터 다시 시작되지 않는다.

저수준 `pickPoint`는 JSON 문자열(빗나가도 점 필드가 `null`이고 `nearest`가 채워진 문자열) 또는 스트리밍 표시가 빗나갔을 때 `undefined`로, 웹 래퍼의 `pickPoint`는 객체 또는 `null`로 이행하며, 오류는 Promise 거부로 전달한다. 요청의 대상(`source_id` / `series_id`)은 제출 시점에 정해지며, 대기 중에 차트나 풀이 바뀌거나 렌더러가 해제돼도 바뀌지 않는다.

<a id="streaming-contract"></a>

<a id="exact-streaming-en"></a>

## Streaming contract (English)

Streaming is an experimental feature. A streamed line is drawn segment by segment, so where its pieces overlap a dense line looks thicker and a translucent line darker than the same data uploaded as columns, which is drawn as one shape (#1028).

The API below has been available since figgy 0.10.0. `renderChart()` runs the job, so the application does not call `frame()` repeatedly. The steps `renderChart()` drives (the automatic stream request and step, the range, selection and operation calls, chunk budgets and GPU completion waits) are the protocol between `figgy-chart.js` and the kernel: their JS names start with an underscore (`_requestAutoStreamingChart`, `_autoStreamChartStep`, ...), and the element no longer exposes them (#499). Their behaviour is unchanged. Native Rust hosts can still use borrowed `ColumnSource` inputs and the chunk execution API.

![figgy resident and nonresident display rendering architecture](https://raw.githubusercontent.com/shim9610/figgy/807327081b97d20964cc96ce543dfb93a27499be/crates/renderer/assets/streaming-architecture-en.png)

Inside the screen update loop, the figure separates resident data reuse, chunked streaming and CPU raster updates for the column-based renderer. The optional GPU cache and the source replay for export are described below. In the browser the roles are divided as follows.

| Layer | State it owns and its role |
|---|---|
| Host source store | Keeps the TypedArray or `readRange` provider of the same revision until redraws and queries are finished. It also handles file parsing and Worker I/O. |
| Web wrapper | Requests and forwards the needed ranges, and manages rAF, GPU completion waits, cancellation signals, progress notifications and Promises. |
| Renderer | Owns the configuration, series, source revisions, processing position and chunk statistics. It does not move connected columns into the resident pool automatically; it decides whether the original rows the current view needs can be kept in the packed cache. |
| GPU rendering | Explicitly registered resident columns are read from `ColumnPool`. Streaming uploads bounded chunks and accumulates them in an offscreen render target. For supported charts, when the budget allows, only the current view's original rows stay in a chart-local packed cache. No LOD or decimation reduces the data. |

Point and line picking on a completed packed cache looks up GPU rows; other nonresident streams have no immediate picking. A PNG at a given scale rereads the original data and draws it at that resolution. Keep the source provider after on-screen rendering finishes, because size and DPR changes and image export use it. Do not change the data of a revision; register changed data as a new revision. Even when every original primitive is processed, antialiased pixel values can differ between GPU backends and render passes.

```js
await chart.ready;
// The values are an example policy. Choose them from actual usage and admission results.
chart.configureStreaming({
  maxActiveCharts: 1,
  maxInFlightChunks: 2,            // number of upload slots
  maxColumnsPerChunk: 8,
  maxChunkInputBytes: 2 * 1024 ** 2,
  maxInFlightGpuBytes: 16 * 1024 ** 2,
});
const columns = [
  { id: "x", revision: 1, length: rowCount, encoding: "f64" },
  { id: "y", revision: 1, length: rowCount, encoding: "f32" },
];
chart.registerStreamingColumnSources(
  columns.map(c => c.id), columns.map(c => c.revision),
  columns.map(c => c.length), columns.map(c => c.encoding),
);
chart.setSeries([{
  series_id: "signal", label: null, x_column: "x", y_column: "y",
  render_type: { Line: { line: {
    line_style: "Solid", line_color: { r: 0.12, g: 0.47, b: 0.71, a: 1 }, line_width: 1.5,
  } } },
}]);
chart.setSeriesLabel("signal", "Signal");
const job = chart.renderChart({
  columns,
  // Range read from the source store: the array length must equal length.
  readRange: ({ id, revision, offset, length, encoding }) =>
    sourceStore.readRange({ id, revision, offset, length, encoding }),
  maxPrimitivesPerChunk: 262144,
  maxFrameTimeMs: 8,
  stallTimeoutMs: 30000,
  onProgress: progress => updateProgress(progress),
});
// Request only for a new chart whose display range is unknown. Do not put an await between the two calls.
const fitted = chart.autoFitAll(0.05);
const [result] = await Promise.all([job.done, fitted]);
if (result.status !== "complete") {
  throw new Error(`stream ${result.status}`);
}
const png = await chart.exportPng(2);
// To discard the display: await job.cancel();
```

### Supplying sources and running jobs

- `columns` can list as many columns as needed. When the whole array is in memory, pass `{ id, revision, values: typedArray }` and omit `readRange`. The web wrapper keeps the array reference and uploads only the ranges it needs. Ranges produced in a Worker can be passed as transferable buffers. The host owns file parsing, source storage and Worker I/O.
- Keep the source references or `readRange` after the job finishes: size and DPR changes and image export need the source of the same revision. Do not modify the values of a revision or detach its buffers; register changed data as a new revision. `job.cancel()` or disposing of the component releases the references the job held.
- The renderer owns the configuration, series, source revisions and processing position. The web wrapper connects range requests with completion notifications.
- `maxFrameTimeMs` is a target for sizing chunks from the measured synchronous submission time. It does not enforce a time limit on browser scheduling, the data provider or GPU command execution. Work advances through MessageChannel tasks and GPU completion notifications; on-screen updates follow rAF.
- `job.done` fulfils with `{ status, submittedPrimitives, totalPrimitives }`. `status` is `"complete"`, `"cancelled"` or `"superseded"`; on failure the Promise rejects. A completed packed cache is reported as `"resident"` in `streamStatus().view_residency.state`, not by `job.done`. `job.cancel()` waits until the resources of the submitted GPU work are reclaimed. It does not force running GPU commands to stop. A late data response for an earlier job is never applied to a newer one.
- Original-range uploads for ordinary points and lines reuse the GPU work buffer and a bounded number of staging slots. The slot count never exceeds the second argument of `configureStreaming` (`maxInFlightChunks`); while GPU copies and remapping are unfinished, the next upload waits and the step reports `backpressure`. The host must wait for GPU completion and give the browser event loop a chance to run. The slots are also kept when the initial fit redraws.
- Buffers and textures that cancellation or replacement leaves unused are released with `destroy()` once the GPU work submitted before has completed, so returning GPU memory does not wait for JavaScript garbage collection. Buffers still in use are not destroyed.
- `streamStatus()` only reads state. After completion it keeps the accumulated primitive count, revision and job ID. Requesting the same input again neither rereads nor redraws the source.

<a id="streaming-fit-en"></a>

### Fitting the first stream and later interaction

**Streaming does not enable auto-fit by itself.** When the display range of a new chart is unknown, the host requests one fit before the first chunk. The renderer computes the accumulated range while reading the original ranges forward. When a new chunk widens the range, the data image drawn so far is rescaled on the GPU and the new chunk is drawn after it. Axes and ticks are drawn separately for the new range, so old ticks are not stretched with the image or left behind as ghosts.

Numeric tick labels are placed at an even interval chosen from the measured text size and the on-screen axis length in the current axis range. Widening the canvas or zooming in brings back numbers that were omitted. The font size and the configured major tick and grid spacing are kept, and the same rule applies to exponent notation, inverted axes and colour bars. The gaps between labels grow with the PNG scale.

The intermediate display of the initial fit is a preview. Rescaling can briefly change point size, line width and sharpness. Once the full range is known, the source is reread **once** and drawn exactly. During this second pass, screen regions reached by new chunks are updated first and the remaining regions keep the first-pass preview. The display is never cleared and never paused until the end. Each pixel takes one of the two images instead of drawing one over the other, so translucent overlaps and AA are never composited twice. Text, axes and selection highlights are drawn separately, once.

Where unprocessed primitives overlap the same pixel, the intermediate appearance can briefly differ. On completion only the exact accumulation is used; the final display and the PNG are not made by enlarging the rescaled image. Partial updates need two temporary textures proportional to the screen size and MSAA, plus a small region buffer. When the overall GPU budget has no room for them, the preview stays until completion and is then replaced. Memory does not keep growing with the source size or the number of chunks.

Ordinary points and lines read the full range twice: in the first forward pass and in the final exact rendering. Reads of neighbouring values at chunk boundaries and reads for style-specific GPU computation come on top of these two passes. The packed view cache is built during the final exact rendering.

`submittedPrimitives` keeps the progress of the initial forward pass and does not rewind during the final exact rendering. Reaching `totalPrimitives` alone does not mean completion. Wait for `complete`, where the final display and configuration are committed, or for the web wrapper's `job.done`. The committed configuration includes the axis range together with the tick spacing and number format that fit it.

| Situation | How to call | Result |
|---|---|---|
| New chart with an unknown range | Request auto-fit before the first chunk | Keeps fitting to the range of the chunks processed so far, and commits the final range on completion |
| Opening a saved chart or starting from a manual range | Restore the configuration and request rendering only | Keeps the saved or specified range |
| Redrawing after zooming in or out or panning | Change the range and request rendering only | Keeps the range the user chose |
| Showing all data again | Call `autoFitAll(padding)` again | Fits all currently connected series |
| Returning exactly to a range saved earlier | Restore the saved axis range into the configuration | Restores that range |

A pending auto-fit request belongs to the configuration and series current when it was made. Restoring the configuration or the series with `setConfig()` or `setSeries()`, or cancelling the job, releases the earlier request. Showing another chart with the same WASM object does not inherit the previous chart's fit request. To fit again, apply both the configuration and the series, then request the fit explicitly.

When the window size or DPR changes, update the actual canvas pixel size and call `resize(width, height)` together. A side past the device's `max_texture_dimension_2d` is refused and changes nothing (a negative JavaScript number arrives as a huge `u32`); a surface reconfiguration that fails leaves the display placed on the previous surface. A raw streaming host calls `_requestAutoStreamingChart()` again to request a display target of the new size and runs it to completion. Do not call `autoFitAll()` at this point. The saved axis range and document size are kept, and text, borders and the final data are drawn at the new resolution. A small canvas stretched with CSS is never used as the final display.

Auto-fit computes the range from the current data. With the same data and padding it returns to the range fitted first; if the data changed, it fits the new data. `padding` is a finite number of at least 0: `0` means no padding and `0.05` means 5% padding. The renderer computes the range and reuses the statistics.

Axis `min` and `max` in the current `Config` are numbers. The default values cannot tell a new chart from a range the user chose, so the create or load flow decides whether to auto-fit. Do not pass a `null` or omitted range to express this.

In the **web wrapper (`<figgy-chart>`)**, call `autoFitAll()` right after connecting the source provider with `renderChart()`, in the same synchronous section, as in the example above. Requesting it after `await job.done` makes the first rendering run with the existing range. Requesting the fit before a `readRange` provider is connected leaves no source to replay, so the Promise returned by `autoFitAll()` rejects. Await both Promises together, and do not apply the results of cancelled or superseded jobs to the current chart.

To show all data again after zooming or panning, keep the source provider and call the following. The call waits until the range is applied and rendering completes.

```js
await chart.autoFitAll(0.05);
const fittedConfig = chart.getConfig();
// Property panels and save features use fittedConfig, as committed by the renderer.
```

**Raw WASM (`FiggyChart`)** uses a different call order. After registering the columns and series, register the request with `await chart.autoFitAll(padding)` and call `_requestAutoStreamingChart(maxPrimitivesPerChunk)`. The host then keeps running `_autoStreamChartStep(...)` and `frame()`. The underscore names are the internal protocol `figgy-chart.js` drives and may change in a later release without notice (#499). On this path the streaming `autoFitAll()` waits only until the request is registered, so the configuration read right after it returns must not be saved as the final fit. Wait for GPU completion, run to `complete`, and then read `getConfig()`. `all_submitted` means that submission is complete, which is not the same as the final display being applied.

For **native Rust automatic streaming**, the host makes the following requests on a registered chart, in this order. `renderer`, `chart_id`, `view` and `options` are existing objects the host prepared.

```rust
renderer.request_stream_auto_fit(chart_id, 0.05)?;
renderer.request_auto_streaming_chart(chart_id, &view, options)?;
```

The host's existing run loop then supplies the requested source through `_autoStreamChartStep` and shows intermediate results with `prepare_registered` and drawing. It also processes GPU completion, runs to `Complete`, and then reads the committed range with `chart(chart_id).config()`. `_requestStreamAutoFit` is a request for automatic streaming; it does not change the range of the explicit chunk execution API or of resident rendering. Do not repeat this request when the user later changes the range and redraws.

After the first fit, the source of the same revision must remain available: redrawing after the range widens, a new auto-fit request and PNG export need it. Do not compute per-chunk minima and maxima separately in JavaScript, and do not overwrite the renderer's committed range every frame.

### View changes, selection and export

- When the data or the display range changes, the next job step replaces the work with the latest state. When only decorations such as the title change, the data processing position and the accumulation image are kept. On size or DPR changes the source is redrawn at the new pixel resolution.
- `await autoFitAll()` waits until the axis range computed from statistics is applied and rendering completes. It does not take the `busy` token of ordinary async calls, so streaming keeps running. Statistics are collected during the first range upload and reused per revision by the renderer.
- For the call order of the first stream and of an auto-fit button, see [fitting the first stream](#streaming-fit-en). Ordinary redraws do not enable auto-fit.
- A selection-only change does not restart the data stream. Only the selected original ranges are requested; the previous highlight stays until the new GPU resources are ready and is then replaced at once. If supplying the ranges fails, the previous highlight stays and a `figgy-error` event reports the failure. Late responses to cancelled or superseded requests are ignored. Export uses the selection current when it started, so later on-screen selections do not mix into it.
- With a completed packed cache, `pickPoint` / `pickData` return original row indices from the points and lines on the GPU, without rereading the source. `nextViewPointIndex(sourceId, seriesId, current, forward)` synchronously returns the next or previous original index among the rows in the cache, or `null` when there is none. This lookup runs no GPU picking and no provider request.
- On nonresident streams without a packed cache, or while it is still being prepared, picking returns `null` immediately. Picking on resident charts remains supported. Highlighting an index that is already known reads only the needed original ranges.
- `exportPng` redraws the source at the document size and the export scale. It does not stretch the screen texture and does not change the processing position or the accumulation image of the on-screen job.
- `exportSvg` / `exportPdf` reject a chart shown from a stream; they export resident charts only.

### GPU caches and memory limits

- `inspectColumnAdmission(metadata)` reports the encoded size, the limits and the refusal reason for registering whole columns explicitly. It does not reserve space or guarantee the allocation of every derived resource, and it is not the criterion for running automatic streaming.
- `configureAutoResidency(memoryBudgetBytes, workingSetLimitBytes)` sets the total GPU budget and the per-chart GPU cache limit in bytes. It returns an error when the budget is smaller than the renderer's current usage. For supported precise-mode point, solid-line and error-bar charts, only the original rows the current view needs stay on the GPU during streaming. Completed packed pages move to the GPU; the CPU keeps only the current chunk and the page being written. The original rows of lines that join off-screen points but cross the view, and of error bars that reach the view, are included. A residency limit of 0 disables the packed cache. Connected columns are never put into `ColumnPool` automatically.
- When the display range narrows or the window size, aspect ratio or DPR changes, the view is redrawn from the packed original rows alone if the cache covers the area the new view needs. The cache covers line width, point size, error-bar caps and the AA footprint, plus an 8-pixel margin at the edges; this extra data counts toward the same packing limit. When the cache does not reach a newly needed edge, the original ranges are requested again. Unsupported primitives, an exceeded packing limit, a short GPU budget and allocation failures keep the streaming path that draws every original primitive. Check the status with `state`, `needed_bytes`, `refusal_reason` and `picking_available` of `streamStatus().view_residency`. `needed_bytes` is the minimum number of bytes needed so far while the cache is being prepared, and the actual packed size after completion. `job.cancel()` releases the job and its display resources.
- Dashed lines, heatmaps, sketch, constellation and supported Milkyway streams use a separate GPU cache that preserves source order and adjacency. It is built only when the total hi/lo encoded size of all referenced columns fits the per-chart residency limit and the device's single-buffer limit, and the total GPU budget has room for it. No CPU copy of the source remains. After a size, DPR, axis-range, grid or heatmap colour-map change, the view is recomputed from the cached source, so it is never a blurred enlargement of an earlier image and keeps no trace of the previous settings. Ranges outside the cache, a new data revision and an exceeded budget use ordinary streaming. A large column is never cut so that part of it fits this cache. Keep the source provider for export and cache misses.
- The source-range cache reduces the cost of supplying data again. `view_residency` reports the packed view and whether immediate picking is available, so a chart with only this cache still shows `streamed`. Lowering the residency limit to 0 also releases the source-range cache. On a cache hit, native `_autoStreamChartRequestRanges()` can advance the GPU work of one chunk and return `Backpressure`. Keep calling it until completion, and supply source data only on `Ready`. For a read-only query, use `streamStatus()`, which advances no work.
- The web column pool starts at 16 MiB and grows when upload space runs out. The default is `true`, and growth never exceeds the device's storage-binding limit or the total GPU budget. `setPoolAutoGrowth(false)` keeps the current capacity. Allocation errors are told apart by the JS `Error.code` values `pool_space`, `budget_exceeded`, `device_limit` and `allocation_failed`. Where available, `requested_bytes`, `limit_bytes`, `largest_free_bytes` and `total_free_bytes` are also provided, as numbers within the range of integers JavaScript represents exactly and as decimal strings beyond it.
- A configuration or series that breaks a rule ([#215](https://github.com/shim9610/figgy/issues/215)) throws a JS `Error` whose `message` is the rule's sentence and whose `code` names the rule (the `RuleKind::code` variant name in snake case, for example `"contour_level_count"` or `"polar_image"`). Branch on `error.code` rather than parsing the text. A rule checked while the JSON is parsed (a contour label `spacing_px` that is not positive, more than one coordinate system, a rich-text segment or math that does not parse) is a JSON parse error and throws an `Error` with `code` `"json"`. Every other error is an `Error` with a `code` too ([error codes](#error-codes), #499).
- A theme or subplot refusal ([#295](https://github.com/shim9610/figgy/issues/295)) throws a JS `Error` told apart by its `code`; branch on `error.code` rather than parsing the text.
  - `theme_unknown_name`: the name is not a theme family. `names` lists the family names.
  - `theme_wrong_kind`: a chart in the scope of `applyCustomThemeTo` is of another kind than the custom theme. Leave that subplot out of the scope, use `applyCustomTheme`, which skips the other kinds, or use a family. A scope can name any chart: `[0]` themes subplot 0 alone, whatever the base chart's kind. The message names a scope that works.
  - `theme_draw_style`: a custom theme's draw style cannot draw the series `series_id` in scope. Switch it to the Precise style, or use a family.
  - `theme_invalid`: the object given to `applyCustomTheme` is not a theme. Edit an object `theme(name)` or `subplotTheme(i, name)` handed out.
  - `subplot_index`: the chart has no subplot of that index. `index` and the subplot `count` ride along.
  - `subplot_scope`: the scope argument is not `"all"` (the base chart and every subplot), `"base"` (the base chart alone), an array of indices (those subplots alone, `[0, 2]`) or an array holding `"base"` (the base chart and those subplots, `["base",0]`); `"none"` is gone (use `"base"`). `accepted` lists the forms.
  - `subplot_text_mode`: the mode given to `setSubplotTextScale` is not `"Auto"` or `"Fixed"`; `accepted` lists them.
  - `subplot_area`: the frame given to `setSubplotArea` is too small for the subplot's plot (`index` rides along). Give it a larger frame.
  - `subplot_background`, `background`: the colour JSON given to `setSubplotBackground` or `setBackground` does not parse.
  - `applyTheme`, `applyThemeTo`, `theme`, `subplotTheme`, `applyCustomTheme`, `applyCustomThemeTo`, `setSubplotArea`, `subplotArea`, `setSubplotBackground`, `setBackground`, `setSubplotTextScale`, `subplotTextScale`, `subplotTextFactor` and `FiggyBoundedChart.applyTheme` throw these codes.
- `export_background` ([#313](https://github.com/shim9610/figgy/issues/313)): the background given to `FiggyBoundedChart.exportPngWithBackground` is not `"document"`, `"transparent"` or a colour object `{ r, g, b, a }` whose components are 0 to 1. Nothing is drawn and the document is unchanged.
- Themes ([#295](https://github.com/shim9610/figgy/issues/295)): `FiggyChart.applyTheme(name)` applies a theme family (`gallery`, `cool-slate`, `midnight`, `warm-paper`, `dashboard`, `dashboard-dark`) to the whole document: the chart, its overlays and every subplot. `applyThemeTo(name, scope)` applies it to the charts `scope` names, like Rust's `Chart::apply_theme_to` with a `ThemeScope`: `"all"`, `"base"` (the base chart alone), an array of indices (those subplots alone, `[0, 2]`) or an array holding `"base"` (the base chart and those subplots, `["base", 0]`). Each chart takes the family's member for its kind, so a dashboard of mixed kinds takes one call. A fitted layout (`layout_state: "fitted"`) is fitted to the new text sizes; a `"fixed"` one is kept, as every other edit keeps it ([#469](https://github.com/shim9610/figgy/issues/469)). `themeNames()` returns the six family names as an array of strings. Any other look is a custom theme: `theme(name)` returns the family member the chart takes as a plain object (`Theme`'s fields, colours as `{r, g, b, a}`), and `subplotTheme(i, name)` the member subplot `i` takes. Change any field and pass it to `applyCustomTheme(theme)`, which themes the chart and every subplot of the theme's kind (or without series yet) and leaves the others, or to `applyCustomThemeTo(theme, scope)` with the scopes `applyThemeTo` takes, where every chart in scope must be of the theme's kind: `[0]` themes an inset alone, whatever the base chart's kind. `<figgy-chart>` has the same methods.
- Palette presets ([#357](https://github.com/shim9610/figgy/issues/357)): `ColorCycle` adds `Tableau10`, `Set2`, `Dark2`, `Plotly` and `HighContrast` to `Classic`, `Vivid`, `Balanced`, `ColorblindSafe` and `Monochrome`; [Palette presets](USAGE.md#palette-presets) lists each source and licence. `themeWithPalette(name, cycle)` returns `theme(name)` with its palette replaced by the preset, to pass to `applyCustomTheme`, and `FiggyBoundedChart.applyThemeWithPalette(name, cycle)` applies a family's radial member with the preset's colours. A new chart's cycle is `"Balanced"` (it was `"Classic"`, which starts in black); `applyColorCycle(cycle)` colours series `i` with the cycle's colour `i` and writes it into the series, so stored documents keep their colours. A preset is passed by name (`"Tableau10"`, #499).
- Range fit ([#297](https://github.com/shim9610/figgy/issues/297)): `FiggyChart.fitRanges()` fits every axis the chart's series use (the base chart, its overlays, each subplot and its overlays; x, y and a 3D chart's z) from the registered columns' statistics with 5% padding, as Rust's `Renderer::fit_ranges` does. A new chart starts at a `0..1` placeholder range, so this is the call for a first plot. It is synchronous and ignores the active layer; a layer without series keeps its ranges. A streamed source and a monotonic chart are refused, and a refusal changes nothing. Error bars are included ([#1039](https://github.com/shim9610/figgy/issues/1039)): `fitRanges` cannot wait for a readback, so it fits their statistics bound (the values' span widened by the largest error on each side, which can be a little wider than the drawn ends), and `await autoFitAll(padding)` measures the drawn ends. A stacked category-bar group is one such case (#466): `autoFitAll` fits its value axis to the largest positive and the smallest negative stack of any category, measured on the GPU and read back asynchronously, while `fitRanges`, `fitConfig` and the categorical document reader cannot wait for a readback and keep the bound of the columns' statistics (the sum of each series' extremes). For A = (100, 1) and B = (1, 100), `autoFitAll` fits 0–101 and `fitRanges` 0–200. Grouped and percent bars fit the same way in both. `<figgy-chart>` has the same method.
- Editor fits ([#312](https://github.com/shim9610/figgy/issues/312)): `FiggyChart.fitConfig(config, padding)` returns a candidate `Config` (an object in, an object out) with every layer's ranges fitted from the resident columns' statistics by the same code as `fitRanges` (Rust `Renderer::fit_config`), with `padding` (finite, at least 0) in place of the fixed 5%. The installed chart, its view and its columns are untouched. `fitYAxesConfig(config, padding)` returns every X axis (`bottom_x`, `top_x`, each overlay's `x_axis`, in each subplot too) exactly as given and fits the Y axes, a 3D chart's z axis and parallel axes; the config has no manual-range flag, so a host that holds a Y range by hand puts it back in the result. Both refuse, with an exception and nothing changed, JSON that is not a `Config`, a bad padding (`fit_padding`), a candidate whose overlays or subplots name a series the chart has not registered (`layer_series_unknown`), invalid overlays, subplots or line offsets, a streamed source and a monotonic chart. `fitPointSizeDomain(series_id)` sets that series' `point_size_map` domain to its size column's extent (`PointSizeMap::fit_domain`), and `fitVectorScale(series_id, target)` sets a vector series' scale so the longest vector its U/V columns' extents allow draws `target` long (logical pixels for `Pixels`, data units for `Data`; `VectorStyle::fit_scale`, grids from the union of their columns, a point field drawn in 3D with `fit_scale_3d`). They read the pool's cached statistics, never the columns, change only that series' domain or scale, and refuse an empty, non-finite or degenerate extent (`point_size_fit_extent`, `vector_fit_extent`), a series without a size map (`point_size_fit_no_map`) or that is not a vector field (`vector_fit_not_vector`), a bad target (`vector_fit_target`) and a streamed column, leaving the style unchanged. `<figgy-chart>` has the same four methods.
- Scoped editor fits ([#334](https://github.com/shim9610/figgy/issues/334)): `FiggyChart.fitConfigScoped(config, scope, padding)` is `fitConfig` for one layer's chosen axes (Rust `Renderer::fit_config_scoped`). `scope_json` is `{ "layer": <layer>, "axes": ["x", "y", "z"], "linked": "group" | "target", "keep": [{ "layer": <layer>, "axis": "x" | "y" | "z" }] }`, a layer written as for `setActiveLayer` (`"Base"`, `{"Overlay":0}`, `{"Subplot":1}`, `{"SubplotOverlay":[1,0]}`). Only the selected axes of that layer move, with their link groups (`"z"` is a 3D chart's z axis, `right_y`; on a parallel chart the parallel axes are `"y"`); every other axis comes back as given. `"linked": "group"` (the default) reads every series drawn against a linked axis' group; `"target"` reads only the series drawn in the target's panel (the parent chart or one subplot, its overlays included), and the group still shares the range. A `keep` axis, and every axis linked to it, holds its range. Statistics only: error bars take their statistics bound, as in `fitRanges`; heatmap cell half-widths and arrow tips are not included (`autoFitAll` measures drawn extents). An unknown field, axis name or `linked` value throws; a scope or kept layer the candidate does not have throws `fit_scope_layer`; the other refusals are `fitConfig`'s, and the installed chart is untouched. `<figgy-chart>` has the same method.
- `gpuMemoryStatus()` returns the live, retired and total requested allocations (`live/retired/total`); the pool capacity, occupancy, largest free region, backup and bytes pending release; the usage per resource; and each column's `resident` / `streamed` state. It does not measure the actual remaining VRAM. The precomputed textures of the Milkyway and constellation styles are excluded from the general totals; their size is considered separately only when checking whether a streaming export can run.
- `await releaseUnusedGpuMemory()`, when no stream is active, moves the remaining columns into a smaller pool on the GPU and waits for the work on the previous buffer to complete. At least 16 MiB is kept. The compaction also needs a temporary buffer, so budget, device-limit and allocation errors can occur. On failure the existing columns and bindings are kept.
- As an example of a host policy, the total budget can be `4_000_000_000` bytes with a per-view packing limit of `500_000_000` bytes. When the current view's cache exceeds the limit, streaming stays in use. When space or budget runs short while registering columns, remove unneeded columns, wait for cleanup to complete, and retry once. If it still fails, or a device-limit or actual allocation error occurs, switch to streaming. These numbers are an example, not renderer defaults.

The stream accumulation of precise styles stores data only. The grid is composited underneath at display time, so changing its visibility, colour, width or line style keeps the job ID and the data processing position. Streams without a resident cache also update the grid without replaying the source. Other styles that depend on the background redraw the data when the grid changes. With a source-range GPU cache, the host is not asked for the same chunks again. The separate compositing of precise styles does not resample a texture or apply AA again. UNORM colour compositing and MSAA rounding mean, however, that the colour channels are not guaranteed to be bit-identical to the resident path, which draws directly onto the background. Regression scenes limit the channel difference to at most 2 in 8-bit values, and scenes where translucent points, bar fills and outlines overlap are checked against at most 3.

### Support scope

- Nonresident heatmaps support drawing, selection highlights and export, but not immediate picking. Highlighting a known cell reads only the neighbouring axis values needed to compute its bounds. Auto-fit computes the range with the GPU lattice computation and stores the result per revision.
- `streamingCapabilities()` returns whether the current configuration and series are supported, with the reason. `operations_require_completed_revision` tells whether queries and export need a completed job. Unsupported combinations are never ignored or switched to another style. Streaming does not support contours or Milkyway lines and their star chains. Polar charts, histograms, area fills and step lines, vector series, point colour and size maps, and overlay layers and subplots also need resident columns, so connecting a streamed source to them returns an error. A histogram holds one row per bin the host computed, so resident columns always suffice (#284). Dashed lines in the precise, sketch and constellation styles keep the operation order of the existing path-length scan, so the dash pattern does not restart when chunks change.

Raw `pickPoint` fulfils with an object (on a miss its point fields are `null` and its `nearest` list is still filled) or, when a streamed display misses, `undefined`, and the web wrapper's `pickPoint` with an object or `null`; errors arrive as Promise rejections. A request's target (`source_id` / `series_id`) is fixed when it is submitted: it does not change if the chart or the pool changes, or the renderer is released, while the request is pending.

<a id="등록해제-모델--메모리는-내부-자동-관리"></a>

## 7. 데이터 등록·제거와 메모리 관리

차트는 캔버스마다 인스턴스 하나를 두고 ID로 데이터를 등록·교체·제거한다. 풀의 할당, 재배치와 자원 해제는 렌더러가 처리한다.

- 컬럼 등록·일괄 등록·교체 규칙은 [3.3 데이터 등록·교체와 GPU 저장 형식](#33-데이터-입력--명시적-registerupdate와-f32-물리-lane)을 따른다.
- 업로드할 때 자동 범위 맞춤용 최소·최대·최소 양수 값을 저장한다.
- `removeColumn(id)`는 해당 컬럼을 참조하는 시리즈도 제거한다. 자동 범례에서는 대응하는 행을 지운다. `setConfig`로 직접 편집한 범례는 사용자 텍스트를 보존하고 남은 시리즈의 인식 가능한 기호만 갱신한다.
- 제거·교체로 생긴 빈 공간은 다음 `frame()` 시작에 렌더러가 모아 정리한다. 연속 교체 중 할당 공간이 부족하면 컬럼을 한 번 재배치한 뒤 다시 시도한다.
- 새 차트의 색상 순서는 `"Balanced"`다(#357, 이전에는 검은색으로 시작하는 `"Classic"`). `applyColorCycle(cycle)`은 시리즈 `i`에 순서의 색 `i`를 값으로 저장하므로 저장된 문서의 색은 바뀌지 않는다. 선 시리즈 하나를 더하던 `add_line_series`는 없어졌고(#499), 시리즈는 `setSeries`로 정한다.
- `beginColumnUpload({ id, length, encoding, sourceRevision?, maxChunkBytes })`(#499)는 컬럼 하나를 여러 조각으로 나눠 올리는 트랜잭션을 연다. 돌려받은 핸들의 `push(offset, typedArray)`로 조각을 순서대로 쓰고 `commit(chart)`로 한 번에 설치하며 `cancel()`로 취소한다. 겹치거나 빈틈이 있거나 형식이 다른 조각은 거부되고, 낡은 리비전과 다른 차트에서의 커밋도 거부된다([edit safety](#edit-safety)).
- `setCategoricalDocument`·`setBoxplotDocument`·`setRadarDocument`는 렌더러 트랜잭션 하나로 차트를 바꾼다. 새 문서의 컬럼·레코드·ragged 컬럼을 문서에 적힌 ID 그대로 올리고 축을 맞춘 다음, 이전 문서에서 다시 쓰지 않는 컬럼의 제거와 설정·시리즈 교체를 한 번에 커밋한다. 그래서 컬럼 ID는 어느 문서를 열어도 문서에 적힌 ID다. 모노토닉 문서를 보여 주는 차트라면 새 문서가 그 뒤의 일반 차트를 바꾸고, 커밋할 때 모노토닉 차트를 끝낸다. 실패하면 모노토닉 문서가 그대로 남는다. 실패하면 `stage`(`validate`·`upload`·`fit`·`commit`)가 담긴 오류를 던지고 차트는 그대로다.
- 이 트랜잭션은 후보 풀을 통째로 만든다. 가장 많이 쓸 때 GPU에는 지금 풀 슬랩, 새 문서의 스테이징 버퍼, 풀 용량만 한 후보 슬랩(모자라면 두 배나 필요한 만큼 키운 슬랩)이 함께 있다. 이전 문서의 컬럼은 후보 슬랩에 들어가지 않는다. 메모리 예산이 이 양을 감당하지 못하면 `upload` 단계에서 `code` `"budget_exceeded"`로 거부한다.
- `clearSelection()`은 장식·주석 선택과 진행 중인 끌기·크기 조절을 끝낸다. 데이터 강조(`picked_data`)와 설정·시리즈·컬럼은 그대로 둔다. `inspectStreamingCapabilities(config_json, series_json)`는 후보 문서가 스트리밍될 수 있는지 차트를 바꾸지 않고 검사한다.
- `free()`로 인스턴스를 해제하면 풀 버퍼·파이프라인·텍스처·surface의 참조를 정리한다. GC의 FinalizationRegistry도 정리를 지원하지만 실행 시점이 정해져 있지 않으므로 SPA에서 컴포넌트를 제거할 때는 `free()`를 직접 호출한다.

<a id="categorical-documents"></a>

### Categorical bar documents

`FiggyChart.setCategoricalDocument(document)` opens a categorical bar
document (`CategoricalChart` JSON, which `FiggyBoundedChart` no longer opens) in
the Cartesian wrapper. The
document is validated and read by `Config::from_categorical`: its
categories become the categorical axis of the bar direction, each of its
series a `CategoryBars` series, and its values two kinds of registered
columns, `categorical.positions` and `categorical.values.<series id>`, the
value columns registered as one batch. The value axis is fitted and rounded to nice ticks; the
chart keeps its chart area. Opening another document replaces the series
and the columns of the previous one atomically, alternating the column ids
([edit safety](#edit-safety)); every other column stays. From there
on the chart is edited through the Cartesian API (`getConfig` /
`setConfig`, `getSeries` / `setSeries`, the column registry), and bars
are picked with `pickData` like histogram bins. The bars' value labels
(`labels.text`, written by the reader) are drawn at the bar ends; a label
is picked by `pickData` (`kind: "value_label"`) and `pickPoint`, both with
its `label_id`, and dragged with `pressValueLabel(label_id)`, `onMove`
and `onRelease`, which write the series' `labels.offsets`.

```js
chart.setCategoricalDocument(categoricalDoc);
await chart.firstFrameReady();
```

<a id="box-plot-documents"></a>

### Box plot documents

`FiggyChart.setBoxplotDocument(document)` opens a box plot document
(`BoxPlotChart` JSON, which `FiggyBoundedChart` no longer opens) in the
Cartesian wrapper. The document is
validated and read by `Config::from_boxplot`: its categories become the
categorical axis of the box direction, each of its series a `BoxPlot`
series, and its summaries three kinds of registered sources: the
positions column `boxplot.positions`, one record of box statistics per
series (`boxplot.record.<series id>`, as `registerRecord` registers one)
and, for a series with outliers, one ragged outlier column
(`boxplot.outliers.<series id>`, as `registerRagged`). Without a document
`value_range` the value axis is fitted to the records' and outliers'
statistics and rounded to nice ticks; the chart keeps its chart area.
Opening another document replaces the series, columns and records of the
previous one atomically ([edit safety](#edit-safety)); every other column
stays. From there on the chart is edited
through the Cartesian API. Every part of a box (body, whiskers, caps,
median, mean, outliers) is picked with `pickData` as the box's
`HistogramBin`; `selectionDetails()` reports the selected box's
`category_id`, `category_label`, `index`, `direction` and its statistics
(`median`, `q1`, `q3`, `whisker_low`, `whisker_high`, `mean`,
`sample_count`, `ci_low`, `ci_high`; a missing one is `null`), read back
from the record. `stepSelection(dx, dy)` walks the categories and the
series of the box group (boxes, not outliers). The value labels the
document configures are written into `labels.text` and drawn past the top
of each box; they pick and drag as the bars' do.

```js
chart.setBoxplotDocument(boxPlotDoc);
await chart.firstFrameReady();
```

<a id="radar-documents"></a>

### Radar documents

`FiggyChart.setRadarDocument(document)` opens a radar document (`RadarChart`
JSON, which `FiggyBoundedChart` no longer opens) in the Cartesian wrapper as
a polar chart. The document is
validated and read by `Config::from_radar`: its categories become the
categorical angle axis (category `i` of `n` at `i / n` of the turn from the
document's start angle, in its direction), each of its series a `Radar`
series, and its values two kinds of registered columns, `radar.positions`
and `radar.values.<series id>`. The document's grid shape becomes
`PolarOptions.grid_shape`. Without
a document `value_range` the radius axis is fitted to the value columns'
statistics, from zero when no value is negative, and rounded to nice
ticks; a document `ring_spacing` is kept either way. The chart keeps its
chart area. Opening another document replaces the series, columns and
config of the previous one atomically ([edit safety](#edit-safety)); every
other column stays. From there on the
chart is edited through the Cartesian API. A vertex is picked with
`pickData` as a point of its series (the outline, its closing segment and
the fill pick the series too), `selectionDetails()` adds the vertex's
`category_id` and `category_label`, and `stepSelection(dx, dy)` steps the
vertices of the series and across the radar series. The value labels the
document configures are written into `labels.text` and drawn outside each
vertex along its spoke; they pick and drag as the bars' do.

```js
chart.setRadarDocument(radarDoc);
await chart.firstFrameReady();
```

<a id="model-api"></a>

### Model API for editors

An editor that builds or converts documents before any chart exists uses
free functions of `pkg/figgy.js` (#314). They take and return objects (#499)
and need no canvas, no chart and no GPU.

| Function | Returns |
|---|---|
| `defaultConfig()` | The default config (`default::default_config`), the document a new chart starts from. Its `chart_area` is a placeholder the host sets. |
| `validateConfig(config, series?)` | `{ valid, errors }`: the config held to `Config::validate_chart` and, when given, the series list to `Config::validate_series`. It does not throw for a refused document. An error is `{ stage, path, field, series_id, series_index, code, message }`: `stage` is `"parse"`, `"chart"` or `"series"`; `path` is the config field (`ConfigError::field`, such as `"bottom_x"` or `"colorbar.axis"`), `series[<index>]` for a series rule, or `"config"` / `"series"` for a value that does not read as one, which adds `line` and `column`; `code` is the rule's `RuleKind::code`, the `code` of the `Error`s `setConfig` throws (`"json"` for a parse error). The rules stop at the first refusal, so `errors` holds at most one. What needs the column pool (registered columns, lengths, GPU limits) is checked by `setConfig` / `setSeries` only. |
| `normalizeConfig(config)` | The config read and written back: an omitted optional field takes its documented default, a field at its default is written as the renderer writes it, and the document carries its `version`. A config that breaks a rule is returned as it is; a value that is not a config throws its message (`code` `"json"`). |
| `convertCategoricalDocument(document, options?)`, `convertBoxplotDocument(document, options?)`, `convertRadarDocument(document, options?)` | The legacy document converted as `setCategoricalDocument`, `setBoxplotDocument` and `setRadarDocument` convert it (`Config::from_*_with_report_in`), without opening it: `{ config, series, uploads, columns, notes }`. `options` is an optional object `{ "chart_area"?: [x, y, width, height] }` in whole logical pixels, as the chart's `chart_area` (#334): the config is placed on that chart area and an explicit `decorations.data_area` is fitted to it, so the result is exactly the report `set*Document` returns on a chart of that chart area. Without it the 1000 x 800 placeholder chart area is used. Options that are not such an object or name another field throw an `Error` with `code` `"invalid_options"`. A document that does not parse throws its message; one that breaks its own rules throws an `Error` with the rule's `code`. |

The converted shape:

- `uploads`: one descriptor per upload, without its values: `{ column,
  role: "positions" | "values", len }`; a box plot's record is
  `{ column, role: "box_record", rows, fields }` (one row per category in
  the fields of `BOX_PLOT_RECORD`) and its outliers
  `{ column, role: "box_outliers", len, groups }`. The values stay in the
  document; an editor that opens the result registers them itself or opens
  the document with `set*Document`.
- `columns`: `{ series_id, role, column }` per upload, in upload order;
  `series_id` is `null` for the shared positions.
- `notes`: `{ path, kind, reason }` for every field the document set that
  the chart does not carry as set. `path` is the field's JSON path
  (`decorations.offsets[2]`, `style.emphasis_brightness`); `kind` is
  `"dropped"` (no counterpart) or `"changed"` (carried as another value, such
  as an overlay `active_layer` that falls back to the base layer). A field
  counts as set when it is present or differs from the documented default.
  The notes cover `hovered`, `background`, a `decorations.data_area` the
  converted layout cannot hold (#334; one it holds is the config's data
  area on the 1000 x 800 placeholder chart area, and `set*Document`
  fits it to the chart's own), `decorations.selected`, a legacy `title` hidden by `chart_title`, the
  `active_layer`, a selection the chart cannot hold, each decoration offset
  without a counterpart (a spoke label's, for one) or whose value label
  offset is refused, overrides naming no series and, for a radar document,
  `style.emphasis_brightness`.

```js
const { config, series, notes } = convertRadarDocument(radarDoc);
for (const note of notes) console.warn(`${note.path}: ${note.reason}`);
const { valid, errors } = validateConfig(config, series);
```

**Review, then apply (#334).** One conversion serves both. A preview
converted with the live chart's chart area reports the config, series and
notes the setter installs, and `set*Document(document, options?)` returns
that report, `{ config, series, uploads, columns, notes }`, built
from the same conversion it installs (before, it returned `undefined`).
The returned `config` is the converted one; the installed config also has
its value axis fitted from the columns, which `getConfig()` reads. The
setter's `options` is an optional object
`{ "refuse"?: ["path", ...] | "any" }`: when a note's path is a listed path
or lies under one (`"decorations"` covers `decorations.data_area`,
`"decorations.offsets"` covers `decorations.offsets[2]`), or with `"any"`
when there is any note, the setter throws an `Error` with `stage`
`"validate"`, `code` `"conversion_loss"` and the refused notes as `notes`
(`{ path, kind, reason }` each) before anything is installed: the config,
series, columns, selections and image stay as they were. Other option
fields, or a `refuse` that is neither `"any"` nor an array of non-empty
strings, throw `code` `"invalid_options"` at `"validate"`.

```js
const area = chart.getConfig().chart_area;
const preview = convertRadarDocument(radarDoc, {
  chart_area: [area.x, area.y, area.width, area.height],
});
// The user reviews preview.notes and accepts the losses shown ...
const accepted = new Set(preview.notes.map((n) => n.path));
try {
  const report = chart.setRadarDocument(radarDoc, {
    refuse: ["decorations.data_area"].filter((p) => !accepted.has(p)),
  });
} catch (e) {
  if (e.code === "conversion_loss") console.warn(e.notes);
}
```

**Numbers.** Every finite `f64` survives a JSON round trip bit for bit: the
web package builds `serde_json` with `float_roundtrip`. JSON has no NaN or
infinity, so a non-finite `f64` is written as `null`, which a plain `f64`
field (an axis `min` / `max`, a radar series' `values`) refuses to read: a
radar value that is NaN cannot travel through JSON. An optional value
(`Option<f64>`, such as a categorical series' `values`) reads `null` as
missing, which uploads as NaN and draws no bar.

<a id="edit-safety"></a>

### Edit safety: clearing selections, atomic documents, chunked uploads

These calls ([#311](https://github.com/shim9610/figgy/issues/311)) let a
host edit a chart without leaving it half changed.

**`chart.clearSelection()`** ends the decoration selection, the
annotation selection, a value-label or Feynman drag, an element drag or
handle resize, a pending plot-area resize proposal and a held subplot
display placement, and redraws. The active layer, config, series and
columns stay, and so does the data highlight (`picked_data`, including a
value label's typed selection); `setPickedData(null)` clears that.

**Document replace.** `setCategoricalDocument`, `setBoxplotDocument`
and `setRadarDocument` replace the chart in one renderer transaction
(`ChartMut::begin_replace_sources`). They prepare the candidate
config, series and uploads, check them, then upload every column, box plot
record and ragged outlier column under its documented id
(`categorical.positions`, `boxplot.record.<series id>`, `radar.values.<series
id>`, ...), fit the axes from the candidate columns, and commit the columns,
the removal of the previous document's columns and the config and series in
one step. The previous document's columns are the `categorical.`,
`boxplot.` and `radar.` ids the replaced series read, of any family, that
the new document does not upload again; an id it uploads again is replaced
in place. The ids are the documented ones for every document opened. A
failure rejects with an `Error` whose `stage` is `"validate"` (parse,
validation, styles, a documented id that holds another kind of source than
the document uploads under it, a streamed column, options it refuses
(`code` `"invalid_options"`) or a loss its `refuse` option refuses (`code`
`"conversion_loss"`, #334)), `"upload"` (with the `code` and byte fields of
`registerColumnF32`; `"budget_exceeded"` when the memory budget cannot
hold the transaction's peak), `"fit"` or `"commit"`, and whose message names
the stage and the cause; the chart's config, series, selections, picks,
columns and image are then as they were. On a chart that shows a monotonic
document, the document replaces the general chart behind it and the
monotonic chart ends with the commit, as `clearMonotonicDocument` ends
it; a failure leaves the monotonic document shown. The shader set the
document needs (the full set for a radar's polar coordinates) is admitted
before the transaction (`Renderer::require_shaders_for`).

Memory: the transaction builds a complete candidate column pool. At the
peak the GPU holds the live pool slab, the new document's staging (half its
size for single-lane columns, plus their transient expansion buffer) and a
candidate slab of the pool's capacity, or a grown one (twice the capacity,
or what the surviving columns and the new document need) when they do not
fit it. The previous document's columns take no room in the candidate. The
peak is therefore about twice the pool slab plus the new document's
staging; after the commit the former slab stays as the pool's backup when
the capacity did not change, and is released otherwise.

**Chunked column upload.**
`chart.beginColumnUpload(id, length, encoding, source_revision,
max_chunk_bytes)` begins a transaction for one resident column of `length`
values: `encoding` is `"f32"` (chunks are `Float32Array`s) or `"f64"`
(`Float64Array`s, uploaded as `(hi, lo)` pairs). `source_revision` is the
revision of the column the upload replaces, as `chart.columnRevision(id)`
reports it, or `null` for an id that is not registered. The returned
`ColumnUploadHandle` owns one mapped GPU staging buffer of the column's size
(8 bytes per value), counted against the memory budget while it is open.

| Handle call | Contract |
| --- | --- |
| `push(offset, typedArray)` | Writes one chunk of at most `max_chunk_bytes` bytes at value `offset`, which must be `written()`. The array is read in place into the mapped staging range. An overlapping, gapped, past-the-end or mistyped chunk throws with `code` `"invalid_chunk"` and changes nothing; the upload stays open. |
| `commit(chart)` | Installs the column on the chart that began the upload as one atomic insert or replacement. Throws `"invalid_chunk"` when a value was not written, `"stale"` when the column changed since `beginColumnUpload` or `chart` is another chart, and the registration codes (`"budget_exceeded"`, `"pool_space"`, `"device_limit"`, `"allocation_failed"`, with byte fields) when the GPU cannot hold it. Closes the handle either way. |
| `cancel()` | Releases the staging buffer; nothing was registered. |
| `free()` | Releases the wasm object now (and a staging buffer it still holds) instead of at garbage collection. The `<figgy-chart>` wrapper forwards it ([#468](https://github.com/shim9610/figgy/issues/468)). |
| `written()`, `length()`, `isOpen()` | The next offset, the column length, whether the handle is open. |

A closed handle throws `"upload_closed"`. `beginColumnUpload` itself
throws `"stale"` for a wrong `source_revision`, and the registration codes
when the budget or the device cannot hold the staging buffer. A streamed or
reserved id is refused. One column per handle; a column transaction (below)
installs several together. The `<figgy-chart>` wrapper's handle passes the
element's own chart, so there `commit()` takes no chart.

```js
const up = chart.beginColumnUpload({
  id: "y", length: n, encoding: "f64",
  sourceRevision: chart.columnRevision("y") ?? null, maxChunkBytes: 1 << 20,
});
for (let at = 0; at < n; at += 65536) up.push(at, values.subarray(at, at + 65536));
up.commit(chart);
```

**Column transaction** (#334).
`chart.beginColumnsTransaction(max_chunk_bytes)` returns a
`ColumnTransaction`: several columns uploaded in chunks and, optionally, the
chart's next Config and Series, installed by one commit together or not at
all. Each staged column owns its own mapped GPU staging buffer, as a
`ColumnUploadHandle` does; nothing is registered before the commit, and the
number of staged columns is not limited.

| Transaction call | Contract |
| --- | --- |
| `stage(chart, id, length, encoding, source_revision)` | Begins one column's upload on the chart that began the transaction, with the arguments and codes of `beginColumnUpload` (`"stale"`, `"budget_exceeded"`, `"device_limit"`, ...). An id already staged throws `"registration_failed"`; a streamed or reserved id is refused. |
| `push(id, offset, typedArray)` | Writes one chunk of column `id`, with the checks of `ColumnUploadHandle.push` (`"invalid_chunk"`); an id that is not staged is `"invalid_chunk"` too. A refused chunk changes nothing; the transaction stays open. |
| `setState(config, series?)` | Stages the next config and, when given, the next series (objects, #499), which may read the staged columns. Without `series` the chart keeps its series. The commit installs them as `setConfig` followed by `setSeries` would, legend included. JSON that does not parse throws here. |
| `commit(chart)` | Installs every staged column, the state and the picker in one renderer transaction (`Renderer::commit_column_uploads`). Every column's revision is checked: one that changed since it was staged throws `"stale"` naming it, an incomplete column `"invalid_chunk"`, a budget or device that cannot hold the commit the registration codes. A state, or without one the chart's own Config and Series, that does not hold against the staged columns throws at `stage` `"state"` with the code the setters give. A monotonic chart takes no state (`"monotonic_chart"`). Closes the transaction either way. |
| `cancel()` | Releases every staging buffer; nothing was registered. |
| `free()` | Releases the wasm object now (and the staging buffers it still holds) instead of at garbage collection. The `<figgy-chart>` wrapper forwards it. |
| `isOpen()`, `written(id)`, `length(id)`, `stagedCount()`, `hasState()` | Whether it is open, a staged column's next offset and length (`undefined` for an id not staged), how many columns are staged, whether a state is staged. |

Every error is an `Error` with `stage` (`"stage"`, `"push"`, `"state"` or
`"commit"`), `column` (the id it concerns, or `null`) and the refusal's
`code`; a memory refusal keeps its `requested_bytes` and `limit_bytes`. A refusal at
any step leaves the columns' values and revisions, the Config and Series,
the selection and the drawn pixels as they were. After a commit, a cancel or
a commit that failed, every call but `cancel` throws `"upload_closed"`. Peak
memory at the commit: the live pool slab, every staged column's staging and
a candidate slab of the pool's capacity, as for a document replace.
`<figgy-chart>` passes its own chart, so there `stage(id, length, encoding,
source_revision)` and `commit()` take no chart.

```js
const tx = chart.beginColumnsTransaction(1 << 20);
tx.stage(chart, { id: "x", length: n, encoding: "f64", sourceRevision: chart.columnRevision("x") ?? null });
tx.stage(chart, { id: "y", length: n, encoding: "f64", sourceRevision: chart.columnRevision("y") ?? null });
for (let at = 0; at < n; at += 65536) {
  tx.push("x", at, xs.subarray(at, at + 65536));
  tx.push("y", at, ys.subarray(at, at + 65536));
}
tx.setState(config, series);
tx.commit(chart);
```

**`chart.inspectStreamingCapabilities(config, series)`**
returns `{ "supported": bool, "reason": string | null }` for a candidate
document with the rules `streamingCapabilities()` applies to the current
chart (`Renderer::inspect_streaming_candidate`). It reads only its two
arguments and changes nothing; a value that does not read throws.

<a id="monotonic-lines"></a>

### Monotonic-x lines

A `MonotonicLine` series (#271) is one channel of a group of evenly spaced
samples, `x = start + i × interval`, drawn through its M4 envelope (the
first, last, lowest and highest sample of each pixel column). The
samples stay in the host's typed arrays and are lent to each call; only the
samples a call reads (the visible ones and one on each side, or the new
ones) are copied into wasm memory, a bounded chunk at a time, and nothing is
kept after the call.

Monotonic series live only in a monotonic chart, as in the renderer: the
kernel's general chart refuses them (`setSeries` fails with
`monotonic_general_chart`). `setMonotonicDocument(config, series)` shows a
monotonic chart instead (the kernel holds its handle;
`clearMonotonicDocument()` shows the general chart again). Its setters
(`setConfig`, `setSeries`, `setTitle`, `applyTheme`, the legend, axis,
annotation and selection calls, decoration drags) edit its document through
the monotonic chart's editor, which refuses a document that would move the
x-to-pixel mapping (`monotonic_mapping_edit`); `autoFitAll`, `loadDemo` and
every streamed call (`_beginStreaming`, `_streamStep`, the automatic,
selection and operation range calls, chunk budgets, and the streamed column
registrations) refuse a monotonic chart explicitly
([#468](https://github.com/shim9610/figgy/issues/468)). The document keeps
the general chart's `chart_area`: the kernel's surface owns it, and only
`resizeMonotonic` changes it. `setSeries` takes monotonic series before
their group's first `setMonotonic` (they draw nothing until it).
`removeColumn` edits the monotonic chart's document (its legend loses the
rows of the series that read the column) and keeps the hidden general
chart's own document. A monotonic chart takes no Feynman series:
`setMonotonicDocument` and `setSeries` refuse one with `code`
`monotonic_feynman`, so a diagram, its drags and `placeFeynmanVertices`
stay on the general chart.

| `FiggyChart` / `<figgy-chart>` | Takes |
| --- | --- |
| `setMonotonicDocument(config, series)`, `clearMonotonicDocument()` | Shows a monotonic chart (a document and series as `setConfig` and `setSeries` take them), or the general one again. |
| `setMonotonic(source, range)` | The full call with the group's whole source (#499: `{ group, start, interval, data, stride?, columns? }`, the entry `resizeMonotonic` takes), its samples at `start + i × interval`: `data` is an `Array` of typed arrays, one per channel, or one interleaved typed array with `stride` values per frame and the frame `columns` its channels read (an array or typed array of indices; every column by default; any other value is refused). A transfer chunk that cannot be allocated refuses the call; nothing is reduced from part of the data. `Float64Array`, `Float32Array`, `Int32Array`, `Int16Array`, `Uint16Array` or `Uint8Array`. `range` sets the x range, the only call that does: `[xMin, xMax]`, `"autoscale"` to fit the x range to the samples' span and each y axis the group draws on to the values every monotonic series on that axis keeps, this group's and any other's (the general auto-fit refuses a chart with monotonic series), or `{ trailing: span }` for the last `span` x units, after which every append slides the window until a full call with another range (#587). |
| `appendMonotonic(samples, options?)` | Only the new samples (`{ group, data, stride?, columns? }`), in either layout; they continue the full call's grid, so they carry no `start` or `interval`. With `options.sliding` the window keeps its length and the x range moves by their span. |
| `setMonotonicGroups(sources, range)`, `appendMonotonicGroups(samples, options?)` | The same two calls for several groups on one x axis (#618): an array of the entries `setMonotonic` and `appendMonotonic` take, each group once. A slide moves every group by the largest span of new samples; a group with nothing new is given with empty `data`. They return one update per entry, in order, and a refusal changes no group. |
| `resizeMonotonic(sources, plotArea?)` (element), `resizeMonotonic(width, height, sources, plotArea)` (kernel) | The resize of a monotonic chart: the canvas to its measured size (the element) or to `width` × `height` device pixels, and the plot to `plotArea` (`{ x, y, width, height }` in document pixels, as `figgy-plot-resize` proposes it; omitted keeps the margins), each group whose series move to other device pixels reduced again from `sources`, `[{ group, start, interval, data, stride?, columns? }]`. Atomic: a refusal changes nothing. |
| `takePlotResizeRequest()` (kernel) | The plot rect the last plot-area resize gesture proposed, as `{ x, y, width, height }`, once; the element emits it as `figgy-plot-resize`. |
| `fitLayout(sources)` | Fits the layout to the labels and titles and applies it; it can move the plot's edges, so it takes the groups' sources as `resizeMonotonic` does. A chart without monotonic series takes no argument: `fitLayout()`. |
| `monotonicGroups()` | The chart's monotonic group names, the groups the calls above take sources for. |
| `needsSource()` | `[{ series_id, group, change }]`: the series whose group was never supplied, which draw nothing until `setMonotonic`. |
| `exportPngMonotonic(scale, sources)`, `exportSvgMonotonic`, `exportPdfMonotonic` | An export at another scale than the screen's, with each group's source, as `resizeMonotonic` takes them. |

`setMonotonic` and `appendMonotonic` return
`{ len, truncated, dropped, x_range, pixel_offset }`. Only the four calls that take the source move the x-to-pixel
mapping (`setMonotonic`, `appendMonotonic`, `resizeMonotonic`,
`fitLayout`). A setter that would move it (`setConfig` with another x range,
chart area or layout) is refused by the editor and changes nothing; the plain
`resize` is the resize with no sources, refused with
`MonotonicSourceRequired` when a group would move. The element therefore
does not resize a monotonic chart by itself: when its box or the device
pixel ratio changes, the canvas keeps its size and `figgy-resize` carries
`monotonic: true`; the host answers with `resizeMonotonic(sources)`. A
change while the element is busy (an export, say) dispatches nothing and
leaves the canvas as it is; one `figgy-resize` with `monotonic: true` follows
when the operation settles. Both report `cssWidth` / `cssHeight` as the
element measured them. A
plot-area resize gesture applies nothing while it drags: on release the
element emits `figgy-plot-resize` with `{ plotArea, monotonic: true }`, and
the host applies it with `resizeMonotonic(sources, plotArea)`. Wheel and
drag zoom are off for monotonic charts (the element has no x zoom or pan;
`zoomView` is the 3D camera's), a frame drag that would move the mapping
leaves the chart as it is and does not hold the display, and `applyTheme`
(a family; a monotonic chart takes its `line` member) keeps the layout (`fitLayout(sources)` fits it). Every other setting works with no source:
the legend, axis titles, ticks, tick labels, titles, colours, the line's
width and style, annotations, the selection and decoration drags. A line
width is a style edit: strokes wider than about 120 device pixels may miss
ink at the plot's edges. Frames and picks never need the source.
`pickData` reports the logical sample index of a kept point,
`selectionDetails()` its `x` and `y` from the envelope, and
`stepSelection(dx, dy)` walks the kept points.

```js
const series = [0, 1].map((c) => ({
  series_id: `ch${c}`, x_column: `ch${c}.monotonic.x`, y_column: `ch${c}.monotonic.y`,
  render_type: { MonotonicLine: { group: "daq", channel: c, line: lineStyle } },
}));
chart.setMonotonicDocument(config, series);                     // a monotonic chart
const source = { group: "daq", start: 0, interval: 1e-3, data: [ch0, ch1] };
chart.setMonotonic(source, "autoscale");                        // per channel, fitted
chart.appendMonotonic({ group: "daq", data: frames, stride: 3, columns: [1, 2] },
  { sliding: true });                                           // interleaved Int16Array
chart.setMonotonic(source, [0, 2]);                             // a zoom is a full call
const sources = [{ group: "daq", start: 0, interval: 1e-3, data: [ch0, ch1] }];
chart.addEventListener("figgy-resize", (event) => {
  if (event.detail.monotonic) chart.resizeMonotonic(sources);
});
chart.addEventListener("figgy-plot-resize", (event) => {
  chart.resizeMonotonic(sources, event.detail.plotArea);
});
chart.fitLayout(sources);
const png = await chart.exportPngMonotonic(2, sources);
```

<a id="bounded-chart-host"></a>

## 8. Radial chart host

`page.addRadialChart(id, canvas, family, document, width, height)` (#722)
adds a `radial` document, the DataLess radial chart, to the page; `family`
is `"radial"`, and `FiggyPage.radialFamilies()` returns `["radial"]`.
`page.radial(id)` returns the chart's object, called `FiggyBoundedChart` in
this guide: it holds only the page and the id and sends every call to the
page. The `"categorical"`, `"boxplot"` and `"radar"` families are rejected
with an error naming the `FiggyChart` method that opens those documents
(`setCategoricalDocument`, `setBoxplotDocument`, `setRadarDocument`; see
[Radar documents](#radar-documents) and the sections above it). It
uses the same native renderer, decoration hit map, slice picking,
and drag/resize policies. The host owns pointer events, animation scheduling,
and synchronization.
`width` and `height` are the document's logical size: at least 1 by 1.
Below 160 in either dimension the layout's margins shrink with the canvas
(#904), and labels that have no room fail with `RadialLabelsNoRoom` rather
than being cut.
The chart is drawn
at the scale that fits this size into the canvas's pixel size (the smaller of
the two ratios, clamped to 0.5 to 4). After the canvas size changes, pass its
new pixel size to `resize(width, height)`.
Adding the chart first prepares the radial pipelines on the page's renderer
(`PreparationFeature::Radial`, once per page) and then registers the
document. It does not submit the first visible frame: call
`await view.firstFrameReady()` before reporting Ready. That method submits a
frame and awaits the actual GPU completion Promise; rejection/device loss is
returned to the host. `frame()` alone only submits work.

### On the page with Cartesian charts

A radial chart is one more chart on the page (#722, replacing the
`createOn` pairing of #313): its own surface on its own canvas, drawn by the
page's one `Renderer` on the page's device and queue.

- **Lifetime.** `page.removeChart(id)` frees the radial chart's own GPU
  resources and leaves the other charts drawing. The device lives while the
  page does; `page.free()` destroys it, which figgy requested, once the work
  submitted on it completes (#322).
- **Async calls and removal.** An async call (`exportPng`, `pick`, `hover`,
  `hitTest`, `onPress`, `firstFrameReady`) never holds the page across its
  wait: the page starts a step, the step waits, and the page finishes it.
  Removing the chart meanwhile makes the waiting call reject with `code`
  `"unknown_chart"`; other charts keep drawing and editing.
- **Queue completion.** Every chart submits to the one queue in call order,
  so a wait on one (`firstFrameReady`, an export's readback) completes after
  the work submitted before it, the other charts' included.
- **Device loss.** One loss record: a lost device fails the next frame,
  export or pick of every chart with the loss.
- **Budget.** One ledger and one budget for the page;
  `page.gpuMemoryStatus()` counts the radial charts' allocations.
- **Document.** The page's renderer owns the document: `getDocument` reads
  it from the renderer, and every edit (`setDocument`, a drag, a selection)
  replaces it there, validated first; the wrapper keeps no copy. The
  renderer owns the open frame, so no chart's frame boundary retires what
  another chart's frame still uses.

### Documents and labels

`setDocument(document, width, height)` (an object; `setDocumentJson(text, width, height)` takes the saved JSON text `getDocumentJson()` writes) validates and prepares the new
document before replacing the whole document, and keeps the previous one on
failure. A `radial` document's slices draw their `text`, and a slice's
`text_generated` (#313) says whether that text is the automatic label:
`create` and `setDocument` fill a missing text and write every generated one
again from the document's values, label format, decimals and suffix (as
`RadialChart::regenerate_labels` does), and keep a text the host wrote. So a
host that reads `getDocument()`, changes a value or the format and sends the
document back gets the new percentages on every generated label of the ring
(its siblings, a sunburst node's children, a split's detail children), and its
own texts stay. To write your own text, set `text` and remove
`text_generated` (or set it `false`); to have a slice's automatic label back,
remove its `text`. `regenerateLabels(rewriteUserText)` rewrites the
generated labels of the current document, and with `true` every label, the
host's included (`RadialChart::format_labels`). The percentages and the
rounding are the model's. A document saved before `text_generated` existed
reads every stored text as the host's. Omitted fields are not kept: they take their defaults or fail to
parse, so read `getDocument()`, change the fields you need and send the
complete document back.

The interactive editing and export methods are below. They share
`FiggyChart`'s vocabulary, units and result conventions (#499): pointer
positions and deltas are physical canvas pixels (the canvas's
`width`/`height` space), rectangles come back in physical canvas pixels, and
a refusal throws an `Error` with a `code`.

- `decorations()` returns the measured decorations
  `[{ id, rect, handles }]`, with `rect` and each handle as
  `[x, y, width, height]`.
- `hitTest(x, y)` resolves to the id of the topmost decoration under the
  point, or `undefined`, as `FiggyChart.hitTest` answers. A point over data
  inside an unselected data area resolves to `undefined`, so the click can go
  to `pick`. It is asynchronous because a radial chart answers "data here"
  with its GPU pick.
- `onPress(x, y)`, `onMove(dx, dy)` and `onRelease()` are the pointer
  gesture of `FiggyChart` (#465, #499). `onPress` resolves to whether
  something is selected: a resize handle of the selected decoration or
  annotation wins, then the decoration (or, on the annotation layer, the
  annotation) `hitTest` finds is selected; a press on nothing clears the
  decoration selection. `onMove` drags or resizes what was pressed, and
  `onRelease` ends the gesture. During it, a title or slice label and a text
  box or arrow snap within 6 px to the canvas and plot centres and to the
  edges and centres of the other decorations, and `frame` draws the guides.
  Handle drags do not snap. `setSnapModifier(held)` turns snapping off while
  the host holds Alt / Option (`view.setSnapModifier(event.altKey)`), and
  `clearSelection()` removes the guides. Exports never draw them.
- `selectDecoration(id | null)` selects the decoration with that id, or none,
  and clears the data selection; an unknown id throws.
- `resizeHandle(id, x, y)` returns the compass name of that decoration's
  resize handle under the point, such as `"SE"`, or `undefined`.
- `dragDecoration(id, dx, dy, handle)` moves the decoration, or resizes it
  when `handle` is a compass name such as `"SE"` (`null` for a move), and
  returns whether it moved. Outside a gesture it moves by the delta and does
  not snap.
- `resetDecorationPosition(id)` (#313) puts the decoration back where the
  layout places it: its stored offset is removed (and for `"data_area"` the
  explicit plot area), as `DecorationLayout::reset` does, rather than dragged
  back. It returns whether the document changed; an unknown id, and an
  `"annotation_<n>"` id (an annotation has no offset; drag it with
  `dragAnnotation`), throw.
- `pick(x, y, toggle)` selects the mark under the point, clears the decoration
  selection and resolves to the data selection (`{ group, index }`, or `null`
  for none). With `toggle` true, picking the selected mark again clears it.
- `hover(x, y, dt)` resolves to whether another frame is needed; `dt` is the
  time since the previous call in seconds, capped at 0.1. Pass `null` for both
  coordinates when the pointer leaves.
- `pick`, `hover`, `hitTest` and `onPress` return Promises: a radial chart
  picks its slices on the GPU and reads the answer back. Await each before
  the next call on the object.
- `stepSelection(dx, dy)` takes `FiggyChart`'s two steps: `dx`, or `dy` when
  `dx` is 0, gives the direction through the slices (positive forward), and
  it returns whether the selection moved. `hasSelection()` says whether a
  decoration, an annotation or a slice is selected.
- `applyTheme(name)` (`RadialChart::apply_theme`) applies a theme family's radial member
  (`gallery`, `cool-slate`, `midnight`, `warm-paper`, `dashboard`, `dashboard-dark`), and `themeNames()`
  returns those names as an array (see [Themes](USAGE.md#themes)). The theme writes the
  background, the label look, the material, the view, the slice shape and
  outline and the slice colours; values, labels, the slice structure and the
  kind stay, and a sunburst keeps its flat view. An unknown name changes
  nothing and throws an `Error` with `code` `"theme_unknown_name"` and the family `names`.
- `getDocument()`, `clearSelection()`, `resize(width, height)`, `frame()`,
  async `exportPng(scale)` (scale 0.5 to 4), and async `exportSvg(scale)`
  (a `String`) and `exportPdf(scale)` (a `Uint8Array`) complete the set. The
  SVG and PDF hold the slices and background as one image and the title,
  labels, leader lines and annotations as vector content, with every inside
  label above every slice and no selection box.
- async `exportPngWithBackground(scale, background)` (#313) is
  `exportPng` over another background: `"document"` (the document's own, as
  `exportPng` draws it), `"transparent"` (no background: the slices, the
  shadows they cast, the labels and the annotations over transparent pixels)
  or a colour object `{ r, g, b, a }` with components 0 to 1. It is
  an option of the export (`RadialChartMut::export_png_with_background`): the
  document, the selection and the image on screen are not changed. Any other
  value throws an `Error` with `code` `"export_background"` before anything is
  drawn.

Canvas resize does not change export size. Keep the object alive until all
async calls finish; `free()` releases its GPU resources.

```js
import { FiggyPage } from "./figgy-chart.js";
const page = await FiggyPage.create();
// radialDoc is a validated RadialChart value, e.g. serialized by its model.
await page.addRadialChart("pie", canvas, "radial", radialDoc, 960, 600);
const view = page.radial("pie");
// Categorical, box plot and radar documents open in a Cartesian chart
// (setCategoricalDocument, setBoxplotDocument, setRadarDocument).
await view.firstFrameReady(); // only now report Ready and enable interactions
const point = [320, 240]; // physical canvas pixels, as FiggyChart takes them
const selected = await view.pick(...point, true); // click toggles selection
if (await view.onPress(...point)) view.onMove(12, 6); // a pointer drag
view.onRelease();
view.selectDecoration("chart_title");
view.dragDecoration("chart_title", 12, 6, null); // changes only this decoration's offset
view.frame();
const png = await view.exportPng(1);
const cutout = await view.exportPngWithBackground(2, "transparent");
view.resetDecorationPosition("chart_title"); // the title back in its place

// A Cartesian chart on the same page: one device, one renderer, one budget.
await page.addChart("trend", otherCanvas);
page.removeChart("pie"); // the Cartesian chart keeps drawing
page.free();
```

<a id="bounded-family-migration"></a>

### Migrating the bounded families to `FiggyChart`

`FiggyPage.radialFamilies()` returns `["radial"]`
([#315](https://github.com/shim9610/figgy/issues/315), #722):
`addRadialChart` opens only radial documents. The categorical bar chart, the box plot and the radar chart
moved to `FiggyChart` setters, which read the same document JSON into the
Cartesian (or polar) chart. Each document's values become registered
columns, so the chart is then edited, picked and exported like any other
`FiggyChart`, with the full interaction set (hover, picking,
`stepSelection`, decoration drag, annotations, exports) and its coordinates
in physical canvas pixels. The canvas's pixel size is the chart area; there
is no `width` / `height` argument.

Categorical bar chart:

```js
// Before (0.19)
const view = await FiggyBoundedChart.create(canvas, "categorical", categoricalDoc, 960, 600);
// After
await page.addChart("categorical", canvas);
const chart = page.chart("categorical");
chart.setCategoricalDocument(categoricalDoc);
await chart.firstFrameReady();
```

Box plot:

```js
// Before (0.19)
const view = await FiggyBoundedChart.create(canvas, "boxplot", boxPlotDoc, 960, 600);
// After
await page.addChart("boxplot", canvas);
const chart = page.chart("boxplot");
chart.setBoxplotDocument(boxPlotDoc);
await chart.firstFrameReady();
```

Radar chart (a polar chart, so create the page on the full shader set to
skip the basic one):

```js
// Before (0.19)
const view = await FiggyBoundedChart.create(canvas, "radar", radarDoc, 960, 600);
// After
const page = await FiggyPage.create({ shaders: "full" });
await page.addChart("radar", canvas);
const chart = page.chart("radar");
chart.setRadarDocument(radarDoc);
await chart.firstFrameReady();
```

Passing `"categorical"`, `"boxplot"` or `"radar"` to `addRadialChart`
rejects with an error that names the setter. A host that picks the call from
the family can ask the page class:

```js
const radial = FiggyPage.radialFamilies().includes(family);
```

What changes for code that used the bounded view: `getDocument()` becomes
`getConfig()` / `getSeries()` (the document is read once, not kept);
`pick(x, y, toggle)` becomes `pickData(x, y, maxDistancePx)` and
`selectionDetails()`; `hit_decoration` / `selectDecoration` / `drag`
become `hitTest` / `onPress` / `onMove` / `onRelease`; and the
`stepSelection(backwards)` boolean becomes `stepSelection(dx, dy)`.
The sections [Categorical bar documents](#categorical-documents),
[Box plot documents](#box-plot-documents) and
[Radar documents](#radar-documents) describe each reader.

### Annotation layer

Both classes expose the annotation layer with the same method set, and
every method that addresses one item takes its id (#499):
`annotations()` (the drawn items: `index`, `id`, `element`, `kind`,
selection `rect` and `handles` in physical canvas pixels, `selected`),
`annotationIds()`, `hitAnnotation(x, y)` (the topmost item's id or
`undefined`), `selectAnnotation(id | null)` and `selectedAnnotation()` (an
id or `undefined`), `annotationHandle(id, x, y)` (the live handle's compass
name, e.g. `"W"`), `annotationVertex(id, x, y)` (a polygon's vertex handle
under the point, `"v3"`, or `undefined`), `dragAnnotation(id, dx, dy, handle
| null)` (returns `false` for a rejected move; `handle` is a compass name or a
vertex name), `addAnnotation(item)` (returns the new item's id),
`addCornerNote(text, corner)` (#258: a `Text` item owning the `RichText`
`text`, placed at the plot's `corner`, a `NoteAlign` name such as
`"BottomRight"`; returns its id), `setAnnotation(id, item)`,
`removeAnnotation(id)`, `setAnnotationsVisible(bool)`,
`pointerToAnchor(x, y, "Data" | "Ratio")` (the `Anchor` at a point, or `null`
when the point has no such position, for example a `Data` anchor on a chart
without value axes) and `annotationWarnings()` (`[{id, index, reason}]` for items
the raster skipped). Items are `Annotation` objects, the shape of the config
document (see the
[JSON schema](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md)).
Coordinates are physical canvas pixels on both classes. On
`FiggyBoundedChart` the selection is `decorations.selected`; on `FiggyChart`
it is host state like the decoration selection, and selecting an annotation
clears the decoration selection and vice versa.

On `FiggyChart` the methods that read drawn items (`annotations`,
`hitAnnotation`, `annotationHandle`, `dragAnnotation`,
`pointerToAnchor`, `annotationWarnings` and
`decorationBounds("annotation_<n>")`) use the annotation map of the last
drawn frame. After `addAnnotation`, `setAnnotation`, `removeAnnotation` or
a drag they report the new state once the next `frame()` has drawn it: until
then a new item is not listed, `hitAnnotation` does not find it and
`dragAnnotation` on its index throws. `<figgy-chart>` draws on its
animation-frame loop, so read them after the next animation frame.
`FiggyBoundedChart` prepares the frame and its annotation map inside each
editing call, so its methods report the new state as soon as the call returns.

<a id="annotation-ids"></a>

#### Annotation ids

The item's `id` (`Annotation.id`, the host's label) is kept by every edit,
by reordering and by serialization, so it names the item across edits that
shift its place in the list ([#315](https://github.com/shim9610/figgy/issues/315),
[#499](https://github.com/shim9610/figgy/issues/499)):

- `addAnnotation(item)` and `addCornerNote` give an item without an id the
  first free `"annotation-<n>"` and return the id; an id another item has
  throws `code` `"duplicate_id"`.
- `setAnnotation(id, item)` keeps `id` when `item` has none and refuses an
  id another item has.
- An unknown id throws `code` `"not_found"`, an empty one
  `"invalid_argument"`. A document may still hold an item without an id, or
  two items sharing one (`setConfig` keeps what it is given): `annotationIds()`
  and `hitAnnotation` report `""` or the shared id, and the id calls refuse
  it (`"duplicate_id"`) instead of guessing. Give such items ids through
  `setConfig`.
- The ids `hitTest` reports for drawn items, `"annotation_<n>"`, are the
  item's place `n` in the list in the drawn frame (the `element` field of
  `annotations()`), stable strings for a hit route; address the item itself
  by its `id`.

```js
// peakItem and noteItem are Annotation values (the config's shape).
const peak = chart.addAnnotation({ ...peakItem, id: "peak" }); // "peak"
const note = chart.addAnnotation(noteItem);                   // "annotation-1"
chart.selectAnnotation(note);       // selectedAnnotation() === "annotation-1"
chart.removeAnnotation(peak);       // the note keeps its id
chart.dragAnnotation(note, 10, 0, null);
```

The radial chart has no value axes: a `Span`, a reference line and a
`Data` anchor are skipped and listed by `annotationWarnings()`, and the frame
paints its opaque background over a white clear with the annotations above
it. `FiggyBoundedChart.annotationPreview(item)` places an item that is not
added yet as the layer would draw it, without changing the document or the
selection ([#334](https://github.com/shim9610/figgy/issues/334); see the
[Editor queries](#editor-queries-figgychart-312)).

The pointer methods follow the active layer. `FiggyBoundedChart` has
`setActiveLayer(layer)` / `activeLayer()` (`"Base"` or `"Annotations"`; an
`{ "Overlay": n }`, `{ "Subplot": i }` or `{ "SubplotOverlay": [i, j] }` is
stored as `"Base"`, and the stored layer is returned). While
`"Annotations"` is active and the layer is shown, `hitTest` and `onPress`
answer drawn items as `"annotation_<n>"` above every decoration, and
`selectDecoration`, `resizeHandle` and `dragDecoration` accept that id;
on `"Base"` the items are not part of the route and clicks pass through them.
`pick` and `hover` keep addressing slices on
every layer. A
layer change clears `decorations.selected` (an annotation included) and keeps
the data selection. On `FiggyChart`
the same route drives `hitTest`, `onPress` / `onMove` and
`decorationBounds`, as listed in the method table above. The annotation
methods keep working on every layer.

<a id="readiness-handle"></a>

### Readiness without borrowing the chart

`chart.seriesReady()`, `chart.pipelinesReady()` and
`chart.firstFrameReady()` borrow the chart until they settle (see 3.9), so
a host cannot read `pipelineStatus()`, resize or free the chart while it
awaits them. `chart.readiness()` returns a `FiggyReadiness` that does not
borrow the chart ([#315](https://github.com/shim9610/figgy/issues/315)). It
holds the renderer's background compile queue weakly and keeps nothing
alive:

- `seriesReady()` resolves once every compile the chart's last frame needed
  has ended, and `pipelinesReady()` once every compile scheduled so far has
  ended. Both return a `Promise` that owns its own copy of the handle and
  rejects like the chart's methods (an `Error` with `label`, `kind` and
  `message`) when one of those compiles failed. Neither draws: after
  `seriesReady()` the host's next `frame()` draws the series (the chart's
  `seriesReady()` draws, but borrows the chart).
- `status()` returns a plain object, `{ screen: { total, ready, compiling,
  failed }, all: { … }, disposed }`, the counts as in `pipelineStatus()`.
  It has no `frameComplete`: only a frame decides that, so read it on the
  chart. It is readable at any time, also while a wait is pending.
- Once the chart is freed (`chart.free()`), a pending wait and every later
  one reject with an `Error` whose message starts with `"chart disposed"`,
  and `status()` reports `disposed: true` with zero counts. The same happens
  if the renderer stops compiling in the background (it does so only when it
  cannot schedule the full shader set's compiles), since the handle then has
  nothing left to watch.
- A chart that compiles nothing in the background has nothing to wait for:
  the waits resolve at once and `disposed` stays `false`.
- Freeing the handle (`readiness.free()`) ends nothing on the chart. The
  chart's own `seriesReady()`, `pipelinesReady()` and `firstFrameReady()`
  work as before.

```js
const readiness = chart.readiness();
const ready = readiness.seriesReady(); // the chart stays usable meanwhile
const { screen } = readiness.status();
progress.value = screen.total ? screen.ready / screen.total : 1;
chart.resize(canvas.width, canvas.height);
try {
  await ready;
  chart.frame();
} catch (error) {
  if (!String(error.message).startsWith("chart disposed")) throw error;
}
```

<a id="error-codes"></a>

## 9. Map charts

A page draws map charts (#699) from PMTiles archives of FGM tiles
(`figgy-geo`'s importer writes them; see
[`crates/model/MAP.md`](https://github.com/shim9610/figgy/blob/master/crates/model/MAP.md)). Map charts are the web package's
`map` feature, off by default so a page that draws no maps carries none of
their code (about 372 KB of wasm). Build with it on:

```sh
wasm-pack build crates/web --target web -- --features map
```

Without it, every map call on the JS page is refused with
`feature_disabled`.

```js
const page = await FiggyPage.create();
await page.addMapArchive("world", { url: "/tiles/world.pmtiles" });
await page.addMapChart("m", canvas, "world", document, 800, 500);
const map = page.map("m");
map.pan(dx, dy);
await map.frame();
const feature = await map.pick(x, y); // { layer, feature, layerName, attributes }
const png = await map.exportPng(2);
```

- **Archives belong to the page.** `addMapArchive(id, source, options)`
  reads an archive over byte ranges: `source` is `{ url }` (HTTP range
  requests; a server that answers the whole file is sliced) or
  `{ fetchRange(offset, length) }`, the host's own reader, which resolves
  to a `Uint8Array`. `addMapArchive` fetches only the first 16 KiB (the
  header and root directory). The metadata, the layer table with every
  feature's attributes (megabytes on a large archive, and nothing a frame
  draws), is fetched once the first chart on the archive has its first
  view, so on a slow connection the view's tiles do not wait behind it.
  `hover` and `pick` wait for it before they report a feature; a call to
  `selection()` or `stepSelection()` made before it is in asks for it and
  reports the feature without its layer name and attributes (`layerName`
  `null`, `attributes` empty) and does not wrap at a layer's last feature.
  The selection call made last wins, whichever finishes first: a `pick`
  selects only if, since it was begun, no later `pick` was begun and no
  selection call (`selectDecoration`, `selectAnnotation`, every press,
  `clearSelection`, `stepSelection`, `setDocument`, whether or
  not it changed anything) or other document change but a camera move
  came, and only on the chart it was begun on (not a new chart under the
  same id). Otherwise it changes nothing and resolves to the selection as
  it stands.
  A failed metadata fetch rejects the `hover` or `pick` that waits for it
  (`map_fetch`), and the next one fetches it again. With `{ url }`, tile
  and leaf directory ranges are fetched with `cache: "no-store"`: Chrome
  lets one request at a time fill a URL's cache entry, so the ranges of one
  view would otherwise come one round trip after another. They come in
  parallel, at the cost of the browser's HTTP cache for tiles on a later
  visit; the head and the metadata stay cacheable. Every chart added on
  that archive id
  (`addMapChart(id, canvas, archive, document, width, height)`) shares the
  archive's reader and its tiles on the GPU. `removeMapArchive(id)` is
  refused with `in_use` while a chart reads it.
- **Each range is fetched once, and copied once.** A frame lists the tiles
  it shows that the archive does not hold; the JS page fetches exactly
  those ranges (a leaf directory first when a tile is behind one, each
  distinct range once), hands them in and draws again until none is
  pending. Frames asked for while a chart's ranges are on their way draw
  at once and join that chart's load, which goes round again for their
  view, and the charts on one archive share a range in flight, so a pan
  or several charts on one view do not fetch a range twice. When a range
  fails, the ones that came are handed in and the frame rejects with the
  failure (`map_fetch` for `{ url }`); the next frame fetches what is still
  pending. A fetched tile's bytes are copied once from the JS buffer into
  the wasm heap and once from there into the page's GPU tile arena.
  Without `{ keepTiles: true }` the wasm copy is released as soon as a
  frame has made the tile resident: the arena's copy is then the only one,
  and every chart on the archive draws from it. A tile evicted from the
  arena is fetched again when a frame needs it, and its ancestor draws
  meanwhile. With `keepTiles` the archive keeps every payload until it is
  removed, and an evicted tile is copied back without a fetch.
  `mapArchiveHeldBytes(id)` reports the bytes the archive holds.
- **The chart object.** `page.map(id)` returns the chart's object: its
  calls without the id. `frame()` draws, fetching what the view needs;
  `hover(x, y)` and `pick(x, y, toggle)` resolve to the feature under a
  canvas point (`hover` changes nothing), with its layer name and its
  attributes from the archive's layer table. `camera()`, `setCamera(lon,
  lat, zoom)`, `pan(dx, dy)` and `zoomAt(x, y, factor)` move the view;
  `selection()`, `stepSelection(dx, dy)`, `clearSelection()` and
  `hasSelection()` read and walk the selection; `decorations()`,
  `hitTest`, `selectDecoration`, `dragDecoration`,
  `resetDecorationPosition` and `resizeHandle` edit the title, legend,
  scale bar and data area; `onPress`, `onMove`, `onRelease` and
  `setSnapModifier` drive a pointer gesture (a press on the map pans it,
  on a decoration drags it; within 8 pixels of the data area's edges,
  inside it, a press selects the data area, which then drags and resizes
  like a chart's plot area); the annotation calls (`annotations`,
  `addAnnotation`, `dragAnnotation`, ...) are those of the radial chart.
  `getDocument`, `setDocument(document, width, height)` and their `Json`
  forms read and replace the map document (`MapConfig`), atomically.
  `exportPng(scale)` fetches what the view needs, then exports. `free()`
  removes the chart. On the wasm page these calls are named `map…` and
  take the chart id first (`page.mapCamera(id)`); `page.exportPng(id,
  scale)` exports a map chart, and `exportSvg` or `exportPdf` is refused
  with `unsupported_export`.
- **Labels.** A layer's `label` (`FiggyMapLabelStyle`: `font_family`,
  `font_size`, `color`, `halo`, `halo_width`, `hide_unplaced_points`,
  `offsets`) draws the names the importer wrote into the archive's label
  sections, placed on the GPU without overlap ([`MAP.md`](https://github.com/shim9610/figgy/blob/master/crates/model/MAP.md#labels)).
  The browser has no system fonts: a page that labels in a script the
  default face lacks (Hangul, for example) registers a face with
  `registerFont(bytes)` and names its family in `font_family`. Register it
  before the first frame. A face registered later bakes the names again
  from the tiles, so a released tile in view is fetched once more (one
  range per labelled tile; `map_labels_browser` checks it); with
  `keepTiles` nothing is fetched. A pick on a label's text or marker
  answers its feature, and the selected feature's label draws its halo in
  the highlight colour. On the text, `hover` and `pick` also answer
  `label: true` (`false` elsewhere); `dragLabel(layer, feature, dx, dy)`
  then moves that label by a canvas delta and returns `false` when no
  style of the layer draws labels. A press with `onPress` still pans the
  map: a host that drags labels hovers on press and calls `dragLabel` on
  move while the answer had `label: true`. The offsets are in the
  document (`offsets` of the layer's `label`).
- **Measured** in Chromium with SwiftShader (`map_browser`, a 480 × 360
  canvas, median of three runs): the first map chart on a page takes
  959 ms to its first finished frame, most of it the map pipelines'
  compile; a second and a third chart on the same archive take about 30 ms
  each and fetch nothing (1017 ms for all three). The `map` feature adds
  372 KB of wasm code to the default release build (10 234 667 → 10 606 312
  bytes of code section).
- **Interaction**, measured by `map_timing` (Chromium with SwiftShader, an
  800 × 500 canvas, an 18 MB archive of 1 152 polygons of 768 vertices and
  600 lines, median of three runs; from the input call to the GPU's
  finished frame). The wrapper's CPU part (input, prepare, encode, fetch
  bookkeeping) is about 2–3 ms a canvas a frame; the rest is SwiftShader's
  rasterization, which a hardware GPU does in a fraction of it.

  | Gesture | 1 canvas: median / worst | 3 canvases: median / worst | CPU part, median |
  |---|---|---|---|
  | Drag-pan, warm tiles | 53 / 74 ms | 96 / 109 ms | 2.2 / 5.0 ms |
  | Drag-pan, new tiles | 51 / 212 ms | 137 / 334 ms | 2.4 / 5.9 ms |
  | Wheel zoom, levels 2–6 and back, warm | 39 / 136 ms | 116 / 277 ms | 1.9 / 4.9 ms |
  | Wheel zoom, new tiles (16 fetched) | 65 / 236 ms | 112 / 318 ms | 2.5 / 5.4 ms |
  | Hover (pick only, no redraw) | 3.2 / 68 ms (first) | 3.2 / 68 ms (first) | |
  | Click selection (pick and redraw) | 41 / 90 ms | 38 / 86 ms | |
  | Title drag | 33 / 55 ms | 32 / 55 ms | 2.1 / 2.0 ms |

  A pick in flight does not hold the page: another chart's frame takes the
  same time with one waiting (52 against 53 ms, median). Twenty hovers
  begun at once all resolve within 26 ms, against 3.4 ms for one. A view
  whose tiles were evicted and released fetches them again: three tiles
  took 4 ms of CPU and drew in 134 ms against 22 ms warm, since the page
  draws a frame for each fetch round (the ancestor first). Network latency
  is not in these numbers: the test reads the archive from memory.

### Linking a map and a chart

A Cartesian chart on the page can show the same place as a map chart
(#699 phase 4; `Renderer::link_map`, described in
[`MAP.md`](https://github.com/shim9610/figgy/blob/master/crates/model/MAP.md#linking-a-map-and-a-chart)):
its x axis is longitude in degrees and its y axis `"WebMercator"`.

```js
await page.addMapChart("m", mapCanvas, "world", mapDocument, 480, 360);
page.addChart("c", chartCanvas); // a 480 x 360 document, transparent background
const link = page.linkMap("m", "c", { owner: "map", layer: "Base", aspect: true });
page.map("m").pan(dx, dy);      // the chart's ranges follow at once
await page.map("m").frame();
page.frame("c");                // draw the chart over the map, in the same place
const png = await page.map("m").exportPngLinked(2);
page.unlinkMap(link);
```

- `linkMap(map, chart, options)` links the map and one plot of the chart:
  `layer` is `"Base"` (the default), `{ Overlay: n }` or `{ Subplot: i }`,
  as for `setActiveLayer`. `owner` (`"map"`, the default, or `"chart"`)
  sets the view now and whenever both sides were edited; otherwise the
  side edited last leads, and the other follows within the same call
  (`pan`, `setCamera`, a decoration drag, `setConfig`, ...). With `aspect`
  (the default) map pixels stay square; with `aspect: false` a
  chart-owned link stretches the map to the chart's ranges.
- The map must have the chart's document size (its `addMapChart` width
  and height), so both canvases show the same region: stack the chart's
  canvas over the map's and draw both after an edit of either.
- `exportPngLinked(scale)` exports the map with every linked chart drawn
  over it, each chart at the same scale on a transparent background.
- A link is page state, not part of either document. Removing either
  chart ends it; `unlinkMap` of an ended link, a second link of the same
  plot, a map of another size and a plot whose axes cannot follow a map
  are refused with `map_link`.
- **Measured** by `map_timing` (Chromium with SwiftShader, 800 × 500, one
  run): a drag-pan tick of the map alone takes 36 ms; with 100,000 scatter
  points linked over it, the tick that pans the map and draws the
  following chart takes 1.47 s, against 3.85 s for a tick that shifts
  the same chart's range and draws it with no map. The link adds about
  1.5 ms of CPU to the tick (7.5 ms against 2.8 ms for the map and the
  chart's own share); the rest is SwiftShader rasterizing 100,000
  markers.

### Error codes

Every value `FiggyPage`, the chart objects `page.chart(id)` (`FiggyChart`)
and `page.radial(id)` (`FiggyBoundedChart`) return, the column upload
handles, the free functions and `<figgy-chart>` throw or reject with is an `Error`
with a stable snake_case `code` ([#499](https://github.com/shim9610/figgy/issues/499)).
Branch on `error.code`; the `message` is for people and may change. Extra
fields on an `Error` are snake_case as well.

| `code` | Meaning | Extra fields |
|---|---|---|
| a rule's name in snake case (`axis_bounds_order`, `series_id_empty`, `fit_padding`, `monotonic_general_chart`, ...) | A config, series or request broke that rule: the `RuleKind::code` variant name (`AxisBoundsOrder`) in snake case. `validateConfig` reports the same codes. | `stage` and `column` on a staged call |
| `json` | A value that does not read as the expected document value, or text that does not parse as JSON. | |
| `config_json`, `layout`, `invalid_size` | A layout query (`inspectDocumentLayout`, `inspectConfigLayout`) refused a candidate that is not a config, one whose overlays, subplots or line offset members cannot be laid out, or a surface size that is not a whole number of pixels from 1. | |
| `invalid_argument` | A malformed argument: a non-finite drag, an unknown handle, corner or anchor kind, mismatched lengths, an unknown draw style mode, JSON text passed where an object belongs. | |
| `invalid_options` | An options object a call refuses (`FiggyPage.create`, a document call's loss policy, a conversion's options). | |
| `invalid_tex` | `richTextFromTex` text that does not parse. | |
| `invalid_chunk` | A column upload chunk of the wrong type, size or offset, or a commit with values not written. | |
| `out_of_range` | An index past the platform's size, or a `<figgy-chart>` source range past its source. | |
| `not_found` | An unknown annotation, decoration, series, subplot or overlay. | |
| `series` | `legendEntry` for a series the chart does not have. | `series_id` |
| `subplot_index` | A subplot index past the chart's subplots. | `index`, `count` |
| `subplot_scope` | A theme scope of none of the accepted forms. | `accepted` |
| `subplot_text_mode` | A subplot text mode other than `"Auto"` or `"Fixed"`. | `accepted` |
| `subplot_area` | A subplot frame too small to hold its plot. | `index` |
| `data_area` | `dataAreaRect` on a chart without a data area. | |
| `anchor_kind` | `convertAnnotationAnchor` for an anchor kind other than `"Data"` or `"Ratio"`. | `accepted` |
| `anchor_unplaceable` | `convertAnnotationAnchor` for an anchor with no position on the chart as drawn. | |
| `background`, `subplot_background`, `clear_color`, `export_background` | A colour argument that is not `{ r, g, b, a }` (or `null` where the call takes it), or a radial export background that is not `"document"`, `"transparent"` or such a colour. | |
| `unknown_column`, `column_not_resident`, `empty_column` | A column that is not registered, not resident, or a source with no values. | |
| `duplicate_id` | An id already taken: a record, ragged or triangle id that is a registered column, a column id the pool already holds, an annotation id that another item has, or a chart id the page already holds (#722). | |
| `unknown_chart` | No chart with that id on the page, including a chart removed while a call on it waited (#722). | |
| `invalid_step` | A step continued out of order, twice, or on another page (#722). | |
| `page_busy` | The JS page refuses a call while a streaming wait (`cancelStreamingAndWait`, a stream operation cancel, `finishStreamExport`, a streamed chart's pick) holds the page (#722). | |
| `stale` | A selection or source whose target is gone or no longer matches. | |
| `wrong_kind`, `wrong_family`, `monotonic_chart`, `no_colorbar` | The call does not apply to this series, chart family or chart (`wrong_kind` also: a chart call on a radial chart's id, or the reverse). | |
| `monotonic`, `monotonic_source_required`, `unknown_monotonic_group` | A monotonic call refused by the envelope core (an invalid grid or mapping, an append that does not continue the full call), a call that moves the x-to-pixel mapping without the sources, or a group no series names. | |
| `pool_space`, `budget_exceeded`, `device_limit`, `allocation_failed` | A memory refusal. | `requested_bytes`, `limit_bytes`, `largest_free_bytes`, `total_free_bytes` where they apply |
| `registration_failed` | Any other column registration refusal. | |
| `conversion_loss` | A document conversion would drop or change a refused path. | `notes` |
| `annotation_json`, `annotation_invalid` | An annotation that does not parse, or breaks its rule. | `rule` (the rule's code) |
| `theme_unknown_name`, `theme_wrong_kind`, `theme_draw_style`, `theme_invalid` | A theme refusal. | `names`, `series_id` |
| `transaction_failed`, `document_failed`, `upload_closed` | A staged call failed at `stage` (the cause's own code is kept when it has one), or the handle is closed. | `stage`, `column` |
| `pipeline_failed` | A pipeline compile failed. | `label`, `kind` |
| `chart_disposed` | The chart was freed while a readiness wait ran. | |
| `gpu_wait`, `gpu_readback`, `gpu_pick`, `gpu_extent`, `gpu_validation`, `device_lost`, `adapter_unavailable`, `device_creation_failed`, `surface_creation_failed`, `surface_configuration_failed`, `surface_acquire_failed`, `unsupported_surface_format` | A GPU or device failure. | |
| `busy`, `not_ready` | `<figgy-chart>` is running an operation, or is not ready yet. | |
| `aborted` | A `<figgy-chart>` operation was cancelled or superseded; `name` is `"AbortError"`. | |
| `streamed_source`, `stream_active`, `stream_stalled` | A call that does not support a streamed chart, needs the stream finished first, or a stream that stalled. | |
| `invalid_font`, `no_font` | Font bytes with no usable face, or text no face can draw (#525; the wrapper bundles its fonts, so `no_font` appears only in a build without them). | `role` on `no_font`: `"sans"`, `"math"` or `"handwritten"` |
| `invalid_chart_area`, `not_prepared`, `unknown_chart`, `counter_exhausted`, `stale_handle`, `stale_state_token`, `stale_prepared_frame`, `column_index_out_of_range`, `invalid_stream_source`, `invalid_column_upload`, `reserved_column_id`, `unknown_export_format`, `write_failed`, `raster_wrap_failed`, `poll_thread_start_failed`, `async_wait_unavailable` | The other renderer errors, one code per `FiggyError` variant. | |
| `theme_error`, `radial_error`, `pool_error`, `renderer_error`, `readiness` | A theme, radial, column pool, renderer or readiness-wait error of a kind this wrapper does not name yet. | |
| `unknown_archive` | No map archive with that id on the page (#699). | |
| `in_use` | `removeMapArchive` on an archive a map chart on the page reads. | |
| `map_archive` | A map archive's bytes did not parse: the head, the metadata, a leaf directory or a tile. | |
| `map_fetch` | The JS page's range fetch of a `{ url }` archive failed. | |
| `feature_disabled` | A map call on a wasm build without the `map` feature, which is off by default. | |
| `map_link` | `linkMap` refused: the map is not the chart's document size, the plot's axes cannot follow a map, the plot already follows one, or the view cannot be shown; or `unlinkMap` of a link that has ended. | |
| `unsupported_export` | An SVG or PDF export of a map chart, which exports PNG only. | |
| `internal` | An internal invariant did not hold: a figgy bug. | |

A code is never a Rust variant name in its original case. The table may gain
codes in minor and patch releases (a new refusal, a new renderer error), so a
host that branches on `error.code` keeps a default branch.

<a id="output-unions"></a>

#### Output unions may grow

The string unions the wrapper hands out describe what the current release
produces, and they may gain members in minor and patch releases: the error
`code` above, `FiggyDataPick.kind`, `FiggyPipelineFailure.kind`,
`FiggyTheme.kind` (and `theme(name).kind`), `FiggyDataRenderType` as
`getSeries` returns it, `shaderSet()`, and the `scope` and `stage` of an
init progress event. A host that switches on one keeps a default branch,
for example `default: return renderUnknown(pick)`, rather than an exhaustive
`never` check. Input unions (an argument a call takes) only widen in a way
that keeps every old value valid.

<a id="typescript-return-types"></a>

### Types, names and option objects

The web API's shape (#499):

- **Objects in and out.** Every method of `FiggyPage`, `FiggyChart`,
  `FiggyBoundedChart` and `<figgy-chart>` takes and returns objects: a config, a series list, an
  annotation, a layer, a colour, a theme, a pick, a report. A string where an
  object belongs throws `code` `"invalid_argument"`. JSON text stays only in
  the document text forms a host uses to store a document:
  `getConfigJson()` / `setConfigJson(text)`, `getSeriesJson()` /
  `setSeriesJson(text)` and `FiggyBoundedChart.getDocumentJson()` /
  `setDocumentJson(text, width, height)`. The streaming protocol between
  `figgy-chart.js` and the kernel (the underscore-prefixed methods and the
  streaming status reports) is unchanged and still moves JSON text
  (`FiggyJson`).
- **Types.** `crates/web/figgy-types.d.ts` declares every document and result
  type (`FiggyConfig`, `FiggySeriesConfig`, `FiggyAnnotation`,
  `FiggyDataPick`, `FiggyPanelHit`, `FiggyRenderWarning`, ...); the generated
  `pkg/figgy.d.ts` embeds it, and each method's parameters and results are
  typed with its names. `crates/web/figgy-chart.d.ts` declares the element.
  The declarations are held to real outputs by a test
  (`crates/web/tests/typescript.test.mjs`).
- **Names.** Every export and every element member is camelCase
  (`getConfig`, `exportPng`, `pickData`, `registerColumnF64`); the streaming
  internals keep a leading underscore (`_streamStep`). Document and result
  fields keep the model's snake_case (`chart_area`, `series_id`), and option
  objects are camelCase (`{ fontSize }`, `{ maxChunkBytes }`).
- **Option objects.** `beginColumnUpload({ id, length, encoding,
  sourceRevision?, maxChunkBytes })`, `ColumnTransaction.stage(chart, { id,
  length, encoding, sourceRevision? })`, `configureStreaming({
  maxActiveCharts, maxInFlightChunks, maxColumnsPerChunk, maxChunkInputBytes,
  maxInFlightGpuBytes })`, `richTextFromTex(tex, { fontSize, font?, color?
  })`, `setMonotonic(source, range)`, `appendMonotonic(samples, { sliding?
  })`, `setSubplotArea(index, { x, y, width, height })`, `setSubplotDock(index,
  { parent, side, gap?, thickness })` (#647; `null` undocks) and
  `setClearColor({ r, g, b, a })`.
- **Presets** are names: `applyAxisPreset("OpenOutward")`,
  `applyColorCycle("Tableau10")`, `colorCycleCss("Balanced")`.
- **Versioned documents.** A config and each series carry a top-level
  `version` (1) when written; a document without one reads as the current
  version, and a newer one is refused ([SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md)).

Units: pointer positions and deltas are physical canvas pixels (the canvas's
`width` / `height` space, not CSS pixels) on both `FiggyChart` and
`FiggyBoundedChart`, and so are the rectangles they report, except where a
method says document logical pixels (`getConfig` lengths, `subplotArea`,
`takePlotResizeRequest`, `panelAt`'s `document`). Each method's
documentation repeats its units.

### Math in labels

The text setters (`setTitle`, `setXTitle`, `setYTitle`,
`setColorbarTitle`, the labels of
`setSeriesLabel`, and the `<figgy-chart>` methods that forward to them)
read their text the way matplotlib reads a label (#272): `$…$` and `\(…\)`
spans are TeX in text style, `$$…$$` spans in display style, and `\$` is a
dollar sign. Text whose TeX does not parse is shown as written; the setter
does not throw for it. In a JavaScript string literal the backslash is
written twice. The native wrappers convert through the same function,
`text::rich_segments_from_label` ([USAGE.md](USAGE.md#math-in-labels)). A
`RichText` JSON value (`setConfig`, `addAnnotation`, `addCornerNote`, or
what `richTextFromTex` returns) is taken as it is.

```js
chart.setYTitle("$\\sin(2\\pi f t)$");
chart.setSeriesLabel("fit", "$\\hat y \\pm 1.96\\sigma$");
chart.setXTitle("Price (\\$)"); // a dollar sign
```

### Tick labels at corners and break marks

Where two axes meet, and beside an axis' break mark, a tick label whose box
comes within a small visual gap of the other axis' corner label or a
slash is dropped (#272). The
choice is each axis' `label_style.clearance`, set through `getConfig` /
`setConfig` as its label format is: `"Auto"` (the default, absent from the
JSON) drops the label where the two boxes come closer than the visual gap
both across and along the screen (2 px in total between two labels in the
default 18 px tick label font, each box's half read as that share of its own
font, so `(a + b) / 18` px between an `a` px and a `b` px label and it
scales with the display or export), so boxes 1 px apart at 18 px count;
labels the gap apart or more stay. `"Keep"` drops none for that axis. At a corner one axis
yields (a y axis to the x axis, an x axis only to a categorical y axis, a
3D chart's z axis `right_y` to the floor's labels), and only its setting
decides there.

```js
const cfg = chart.getConfig();
cfg.left_y.label_style.clearance = "Keep"; // keep the corner y label too
chart.setConfig(cfg);
```

### Axis units

An axis can print its values in another unit while the data stays raw
(#273). An axis' `unit`, `{ "scale": s, "offset": o }` (absent by default),
makes its tick labels read `s * value + o`. It is set through `getConfig` /
`setConfig` as the label settings are, and on the colourbar axis through
`setColorbarAxis` too. The ticks are planned in the shown units, so the
labels are round numbers, and `major_spacing` is read in shown units; the
`auto_fit_*` methods choose it for the shown range. `min`, `max` and the
picks stay in data units. `setConfig` refuses a `scale` that is zero or
not finite, an `offset` that is not finite, a log axis' unit with an offset
or a negative scale, and a unit on a probability, timestamp or categorical
axis, each with its `code` (`axis_unit_scale`, `axis_unit_offset`,
`axis_unit_log`, `axis_unit_probability`, `axis_unit_timestamp`,
`axis_unit_categorical`).

```js
const cfg = chart.getConfig();
cfg.left_y.unit = { scale: 5 / 32768, offset: 0 };  // 16-bit ADC counts as volts
cfg.bottom_x.unit = { scale: 1, offset: -273.15 };  // kelvin as degrees Celsius
chart.setConfig(cfg);
chart.autoFitY("adc", 0.05);                     // a spacing for the shown range
```

### Cartesian selection helpers (`FiggyChart`)

`FiggyChart.decorationBounds(id)` returns measured bounds (`rect`)
and resize handles (`handles`) in physical canvas pixels. For an element whose
selection outlines its drawn parts (polar angle and radius tick labels, the
polar ray, annotations), it also returns `outline`: a list of polygons, one per
drawn part, each a list of `[x, y]` corners in physical canvas pixels. They are
exactly the shapes the canvas strokes around the selection: a text block or
rectangle as its box padded by 2 logical px, a stroke as the thin oriented box
around it, and an arrow head as its triangle grown outward. For a polar
category label (`category_label_<i>`, #309) it also returns `ring`:
`{ center: [x, y], radius }`, the dashed circle the selection draws where the
angle labels start; a press on it while the label is selected drags every
angle label along its spoke. `stepSelection(dx, dy)` navigates
resident point, histogram or matrix selections using source indices. For a point, `dx` moves the source index and `dy` switches
between the series that draw points or lines; a selected point-vector arrow
steps along its series' points like a scatter point. Histogram bin navigation
follows the category direction: `dx` for vertical bars and `dy` for horizontal
bars; the other delta switches between series of the same orientation. A
category bar steps along its categories by the category axis' delta (`dx`
for vertical bars, `dy` for horizontal ones) and across the series of its
bar group by the other. A
matrix cell, a grid-vector cell included, steps by `dx` along X and `dy` along
Y. Indices clamp to the selected series. The rule is the model's
`Config::step_selection(series, dx, dy, column_len)`, which native hosts call
with their own column lengths.
`await chart.selectionDetails()` returns an object (or `null`) with selected resident
GPU values (or `"null"` for no supported selection). Histogram fields are
`identity`, `series_id`, `index`, `bin_start`, `bin_end`, `value`, and
`orientation`; a category bar reports `identity`, `series_id`, `index`,
`category_id`, `category_label`, `value`, `direction` and `mode`; `identity`
uses a flat `kind` tag. Points and matrix cells are
also supported; a colour- or size-mapped point adds `color_value` / `size_value`,
and a size-mapped point also adds `mapped_radius_px`, the marker radius
`PointSizeMap::radius_px` gives that value in logical pixels (the unit of
`point_size`, before the export scale; `null` for a non-finite value), and
`size_hidden`, `true` when the value is not finite and the draw skips the
marker ([#312](https://github.com/shim9610/figgy/issues/312)),
and a vector selection adds `u` / `v` (plus `color_value` with a colour map).
A point of a ternary series adds `c`, its third component as uploaded.
A tile matrix entry ([#648](https://github.com/shim9610/figgy/issues/648))
reports `index`, its cell as `column` and `row` (its index columns' values,
or its place in the dense layout), `column_category_id` /
`column_category_label` and `row_category_id` / `row_category_label` on a
categorical axis, `glyph` and `glyph_name`, and `color_value` / `size_value`
when the series maps them; `stepSelection(dx, dy)` steps its entries in
entry order by `dx`.
A sample of a 3D surface coloured by a second grid adds `color_value`, and
a point of a series with a `z_column` (a 3D chart's) adds `z`.
`zoomView(factor)` zooms a 3D chart's camera (`Config.view_3d`): the eye
distance is divided by `factor` and clamped; it returns whether the view
changed, and a flat chart never does. A data-area drag orbits the camera.
`<figgy-chart>` forwards `selectionDetails()` and `stepSelection(dx, dy)`
([#468](https://github.com/shim9610/figgy/issues/468)). Its
`selectionDetails()` holds the element's operation gate while the readbacks
are pending, so frames and pointer edits wait for it (a raw call through
`element.kernel` would race the element's frame loop). Since #499 it also
forwards `zoomView` and the annotation methods through its busy gate, and
takes and returns objects (`element.annotations()` is the parsed list,
`element.addAnnotation(item)` takes the item object).
See the [selection JSON contract](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md#resident-selection-details).
Hold the host's async gate during selected-value reads as well as exports.

### Linked selection across charts ([#651](https://github.com/shim9610/figgy/issues/651))

The renderer exports and imports row sets; the page wires the charts. A
series highlights the rows of a row set column when its
`highlight_rows` names it: a `Uint32Array` of rows, in any order,
duplicates allowed, registered with `upsertRowSet(id, rows)` and removed with
`removeRowSet(id)`. Row sets, like columns, belong to the page: every
chart of the page sees the same row set. The array is read in place into the
upload; nothing is copied into wasm memory. A highlighted row draws as the
picked selection of that row draws, in `picked_data`'s colour and widths,
under the picked selection itself. `selectedRows(seriesId)` returns the
rows a series has selected (`picked_data` refs naming the series, in
order) as a new `Uint32Array`.

A row is a point's, an atom's, a parallel row's, a tile matrix entry's or
a tree node's index; a bar's, a box's, a bin's or a category's index; a
ribbon's link; a network edge; a polygon; a triangle; a matrix cell's `y * x_cells + x`; a
monotonic line's logical sample index. Energy levels
and Feynman diagrams refuse `highlight_rows`, and a streamed series refuses
it with an explicit error.

```js
// Chart "a" and chart "b" draw the same rows; a press in "a" highlights
// the same rows in "b" (whose series sets highlight_rows: "linked").
a.addEventListener("figgy-release", () => {
  b.upsertRowSet("linked", a.selectedRows("cells"));
});
```

### Lasso and box selection ([#684](https://github.com/shim9610/figgy/issues/684))

`selectRegion(seriesId, points, options)` on `FiggyChart` and the
`<figgy-chart>` element (and `page.selectRegion(chart, series, points,
options)`) selects the rows of one series inside a region of the canvas, in
canvas pixels: a lasso of any vertex count as `[x0, y0, x1, y1, ...]`, or a
box as its two corners. Each row is tested on the GPU exactly where the draw
puts it, and the answer is a `Uint32Array` of rows in ascending order.
`options.mode` (`"replace"` default, `"add"`, `"subtract"`, `"intersect"`)
joins the result with `options.base` (an earlier result), and
`options.rowSet` names a row set that receives the result, so a series
whose `highlight_rows` names it draws it at once. Flat xy series on
rectangular, polar and genomic axes; other families and streamed series are
refused. The cost grows with rows times vertices and is not capped.

```js
const rows = await chart.selectRegion("cells", lassoPath, { mode: "add", base: previous, rowSet: "linked" });
```

### Flow and fish columns

Besides `registerRagged`, `registerTriangles` and `registerTree`, a page
registers the column kinds of the 0.20 biology series:

- `registerFlow(id, from, to, weight)` (`Uint32Array`, `Uint32Array`,
  `Float64Array`, one link per row) and `removeFlow(id)`: the flow column a
  `Ribbon` series with `flow` draws as a Sankey or chord diagram (#677,
  #678).
- `registerFish(id, rows, times)` and `removeFish(id)`: a fish column, one
  clone per row in pre-order as `[parent, fraction at each time]`
  (`times + 1` values, the parent `0xFFFFFFFF` for a root), drawn by a
  `Fish` series (#674).

The renderer reads the arrays once while it lays the column out. The series
forms are in [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md#ribbon-render_type).

### Biology charts in one call ([#946](https://github.com/shim9610/figgy/issues/946))

With the web `bio` Cargo feature (off by default, `wasm-pack build --
--features bio`), the page has one call per `renderer::bio` builder:
`page.setVolcano(id, { fold, log_p, class })`, `setManhattan`,
`setKaplanMeier`, `setOncoprint`, `setCircos`, `setPhylogeny` and the
others, also on `page.chart(id)` and `<figgy-chart>`. Each takes the
builder's fields as an object naming page columns, installs the chart's
config and series in one step, and computes no data; a failure leaves the
chart as it was. Without the feature the calls are refused with
`feature_disabled`. The list of calls and their option types
(`FiggyBio*` in `figgy-types.d.ts`) is in the
[web README](https://github.com/shim9610/figgy/blob/master/crates/web/README.md).

<a id="editor-queries-figgychart-312"></a>

### Editor queries (`FiggyChart`, [#312](https://github.com/shim9610/figgy/issues/312))

These calls answer an editor from the renderer's own placement and layout
code. None of them changes the document, the selection, the undo state or
the raster. Coordinates are physical canvas pixels, and each result also gives
document pixels (the coordinates of `getConfig`).

- `annotationPreview(item)` places an `Annotation` that is not in the
  document yet, with the annotation layer's own placement. It returns
  `{ kind, visible, drawn, canvas, document }`. `canvas` and `document` are
  `{ shape, points | rect, bounds }`. `shape` is one of `"line"` (a reference
  line's two ends), `"span"`, `"text"` (`rect`), `"arrow"` (`from`, `to`)
  and `"polygon"` (a shape clipped to the plot). `bounds` covers everything
  the raster paints for the item, labels included. Once the item is added and
  drawn, its `annotations()` `rect` is `bounds` padded by 2 logical px. An item
  the raster would skip has `drawn: false` and the `reason` that
  `annotationWarnings` gives. A hidden item is placed as it is drawn once
  shown. An item that does not read as an `Annotation` is refused with code `annotation_json`, and an
  invalid item with `annotation_invalid`.
  `FiggyBoundedChart.annotationPreview(item)` has the same contract and
  JSON on the radial chart ([#334](https://github.com/shim9610/figgy/issues/334)).
  There `document` is in document logical pixels, the units of its
  `annotations()`, so its `rect` is `bounds` padded by 2 px, and `canvas`
  is that shape times the display scale. A reference line, a span or a
  `Data` anchor has no position on a radial chart and reports `NoValueAxis`.
- `convertAnnotationAnchor(item, "Data" | "Ratio")` returns the item with
  every anchor converted at its drawn position: a text box's anchor, an
  arrow's or a box shape's two ends, and a polygon's vertices. Reference
  lines and spans have no anchor and come back unchanged. An anchor with no
  position is refused with code `anchor_unplaceable`, and another kind name
  with `anchor_kind`. Pass the result to `addAnnotation` or
  `setAnnotation`.
- `inspectDocumentLayout(config?)` returns `{ scale, surface,
  document_area, active_layer, panels }`. Each rect is a `{ document, canvas }`
  pair of `[x, y, w, h]`. `panels` lists every panel in the order the
  renderer draws them (base, overlays, line offset members, then each
  subplot's panels), each as `{ index, layer, subplot, member, frame,
  data_area }`. Without an argument, it reads the installed document as
  shown. With a `Config` JSON, it reads that candidate as `setConfig` would
  place it on this canvas, without installing it. A candidate whose panels
  cannot be laid out is refused with code `layout`. Optional
  `surface_width` and `surface_height` (#334), in physical pixels, lay the
  document or the candidate out as a canvas of that surface would show it,
  the layout the chart reports after `resize(width, height)`, without
  resizing the canvas or its surface. Give both or neither; one alone, or a
  dimension that is not a whole number of pixels from 1, is refused with
  code `invalid_size`.
- The free function `inspectConfigLayout(config, surfaceWidth,
  surfaceHeight)` (#334) returns the same object for a candidate without a
  chart: it creates no renderer, GPU device or surface, and its result
  equals what a chart whose surface has that size reports for the
  candidate. A canvas places its document by its surface size alone, so
  the result's `scale` is that fit. Dimensions are refused as above
  (`invalid_size`), and the candidate with `config_json` or `layout`.
- `panelAt(x, y)` returns the panel on top at a point, as `{ layer, panel,
  subplot, active, in_data_area, document }`, or `null` off every frame.
  Subplot frames win over the parent chart, and the one drawn on top wins:
  insets in paint order, then subplots of their own, the later over the
  earlier. This is the rule a base-layer press uses. When the active layer
  is an overlay of the chart found, the overlay is reported. While the
  annotation layer is active and shown, it is reported on the parent frame
  outside every subplot.
- `dataAreaRect()` returns the active layer's exact data area as `{ layer,
  panel, document, canvas }`. This is the rectangle the data is drawn in, not
  the padded box `decorationBounds("data_area")` selects. A chart without a
  data area is refused with code `data_area`.
- `legendEntry(series_id)` returns one legend row as the auto legend writes
  it, as a JSON array of `RichSegment`. The row holds the series' symbol (its
  style and the colourbar map, naming the series), a space, `"\t"` and its
  label. Append it to `legend.content.segments` after a `"\n"` and the rest of
  a host-written legend keeps its text. An unknown series is refused with code
  `series`.
- `renderWarnings()` returns every warning of the last drawn frame, on any
  axis of any panel, for skipped annotations and for legend symbols that do
  not draw the series they name, as `[{ kind, ..., message }]`.
  `MajorSpacingReplaced` and `LogDecadeStepAdjusted` carry `axis`,
  `requested` and `used`; a replaced spacing also has `reason`, and `limit`
  for `TooManyTicks`. `MinorCountClamped` carries the same three fields, and
  `AnnotationSkipped` carries `index` and `reason`. `LegendSymbolMismatch`
  ([#483](https://github.com/shim9610/figgy/issues/483)) carries `legend`
  (the legend's `Config` path, such as `"overlays[0].legend"`), `entry`,
  `series_id` and `reason` (`UnknownSeries`, `ColorDiffers` or
  `MarkDiffers`); the legend is drawn as written. `axis` is the `Config`
  field path, such as `"subplots[1].config.left_y"`, and a non-finite number
  is `null`. `annotationWarnings()` is the annotation part of this list.
