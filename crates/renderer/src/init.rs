//! Timestamp-free renderer initialization diagnostics.
//!
//! Callers own the clock so the same events can be measured with a native
//! monotonic clock or the browser's `performance.now()`.

/// Schema version for [`InitEvent`].
pub const INIT_EVENT_SCHEMA_VERSION: u32 = 1;

/// Boundary emitted for an initialization stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InitPhase {
    Started,
    Finished,
}

/// A stable, timestamp-free initialization event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct InitEvent {
    pub schema_version: u32,
    pub scope: &'static str,
    pub stage: &'static str,
    pub phase: InitPhase,
}

impl InitEvent {
    pub const fn new(scope: &'static str, stage: &'static str, phase: InitPhase) -> Self {
        Self {
            schema_version: INIT_EVENT_SCHEMA_VERSION,
            scope,
            stage,
            phase,
        }
    }
}

/// Options of a call that only reports its stages (#498): the observer
/// that receives them. `$name::default()` reports to no one.
macro_rules! observed_options {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Default)]
        #[non_exhaustive]
        pub struct $name<'o> {
            /// Receives the timestamp-free stage boundaries.
            pub observer: Option<&'o mut dyn FnMut(InitEvent)>,
        }

        impl std::fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("observer", &self.observer.is_some())
                    .finish()
            }
        }

        impl<'o> $name<'o> {
            /// The default options: no observer.
            pub fn new() -> Self {
                Self::default()
            }

            /// These options reporting stages to `observer`.
            pub fn with_observer(self, observer: &'o mut dyn FnMut(InitEvent)) -> Self {
                Self {
                    observer: Some(observer),
                }
            }

            /// The observer, or one that ignores every event.
            pub(crate) fn observer_or<'a>(
                &'a mut self,
                noop: &'a mut dyn FnMut(InitEvent),
            ) -> &'a mut dyn FnMut(InitEvent) {
                match &mut self.observer {
                    Some(observer) => *observer,
                    None => noop,
                }
            }
        }
    };
}

observed_options!(
    /// What [`crate::Renderer::prewarm_all`] reports to (#498).
    PrewarmOptions
);
observed_options!(
    /// What [`crate::Renderer::enable_gpu_picking`] reports to (#498).
    PickingOptions
);

pub(crate) fn started(
    observer: &mut dyn FnMut(InitEvent),
    scope: &'static str,
    stage: &'static str,
) {
    observer(InitEvent::new(scope, stage, InitPhase::Started));
}

pub(crate) fn finished(
    observer: &mut dyn FnMut(InitEvent),
    scope: &'static str,
    stage: &'static str,
) {
    observer(InitEvent::new(scope, stage, InitPhase::Finished));
}

pub(crate) fn observe_value<T>(
    observer: &mut dyn FnMut(InitEvent),
    scope: &'static str,
    stage: &'static str,
    operation: impl FnOnce() -> T,
) -> T {
    started(observer, scope, stage);
    let value = operation();
    finished(observer, scope, stage);
    value
}

pub(crate) fn observe_result<T, E>(
    observer: &mut dyn FnMut(InitEvent),
    scope: &'static str,
    stage: &'static str,
    operation: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    started(observer, scope, stage);
    let value = operation()?;
    finished(observer, scope, stage);
    Ok(value)
}

/// Yield one animation frame on wasm so a host loading bar can paint.
/// Native init has no event loop to return to, so this is a no-op there.
pub(crate) async fn yield_init_frame() {
    #[cfg(target_arch = "wasm32")]
    {
        // No window (a worker) or no animation frame: there is no paint to
        // yield to, so the yield is skipped.
        let Some(window) = web_sys::window() else {
            return;
        };
        let mut scheduled = false;
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            scheduled = window.request_animation_frame(&resolve).is_ok();
        });
        if !scheduled {
            return;
        }
        if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
            // The executor above never rejects: the frame callback only
            // resolves, so there is no failure to report.
        }
    }
}

/// Wait for browser GPU work and retain a rejected completion Promise.
///
/// wgpu's callback-only completion API invokes its callback after either
/// outcome. Startup must observe the browser Promise directly so a lost device
/// cannot be published as a renderer whose first frame is ready.
#[cfg(target_arch = "wasm32")]
pub async fn wait_browser_submitted_work(queue: &wgpu::Queue) -> Result<(), String> {
    let queue = queue
        .as_webgpu()
        .ok_or_else(|| "wgpu queue is not backed by a browser GPUQueue".to_owned())?;
    wasm_bindgen_futures::JsFuture::from(queue.on_submitted_work_done())
        .await
        .map_err(|error| format!("WebGPU submitted work failed: {error:?}"))?;
    Ok(())
}

/// Compile compute entry points through WebGPU's Promise-based API before
/// wgpu publishes the production pipelines. The temporary browser pipelines
/// use the checked production descriptors, including explicit layouts.
/// Pipeline ownership remains with wgpu; auto-layout guesses are never used.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn prewarm_compute_entries_js(
    device: &wgpu::Device,
    scope: &'static str,
    source: &str,
    entries: &[(&'static str, &'static str)],
    observer: &mut dyn FnMut(InitEvent),
) -> Result<(), String> {
    crate::browser_compile::compute(device, scope, source, entries, observer).await
}

pub(crate) async fn observe_value_async<T>(
    observer: &mut dyn FnMut(InitEvent),
    scope: &'static str,
    stage: &'static str,
    operation: impl FnOnce() -> T,
) -> T {
    started(observer, scope, stage);
    let value = operation();
    finished(observer, scope, stage);
    yield_init_frame().await;
    value
}

pub(crate) async fn observe_result_async<T, E>(
    observer: &mut dyn FnMut(InitEvent),
    scope: &'static str,
    stage: &'static str,
    operation: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    started(observer, scope, stage);
    let value = operation()?;
    finished(observer, scope, stage);
    yield_init_frame().await;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_stage_has_a_complete_pair() {
        let mut events = Vec::new();
        let value = observe_value(&mut |event| events.push(event), "test", "value", || 42);

        assert_eq!(value, 42);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].phase, InitPhase::Started);
        assert_eq!(events[1].phase, InitPhase::Finished);
    }

    #[test]
    fn failed_stage_keeps_the_last_started_boundary() {
        let mut events = Vec::new();
        let result: Result<(), &'static str> =
            observe_result(&mut |event| events.push(event), "test", "result", || {
                Err("expected")
            });

        assert_eq!(result, Err("expected"));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].phase, InitPhase::Started);
    }

    #[test]
    fn panicking_stage_keeps_the_last_started_boundary() {
        let mut events = Vec::new();
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            observe_value(&mut |event| events.push(event), "test", "panic", || {
                panic!("expected")
            });
        }));

        assert!(panic.is_err());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].phase, InitPhase::Started);
    }

    #[test]
    fn async_observe_matches_sync_pairs_when_yield_is_noop() {
        let mut events = Vec::new();
        let value = crate::test_gpu::block_on(observe_value_async(
            &mut |event| events.push(event),
            "test",
            "async",
            || 7,
        ));
        assert_eq!(value, 7);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].phase, InitPhase::Started);
        assert_eq!(events[1].phase, InitPhase::Finished);
    }
}
