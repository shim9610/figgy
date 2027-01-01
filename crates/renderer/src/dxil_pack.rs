//! DX12 shader packs (#975): the developer side.
//!
//! [`dxil_sources`] records the shader stages figgy creates while a closure
//! runs and returns them as HLSL, generated exactly as wgpu-hal's DX12
//! backend generates it for the same pipeline (`mapping`). The `figgy-dxil`
//! command compiles that file into a pack of DXIL for an app to ship.
//! `crates/renderer/DXIL_PACK.md` describes both files.
//!
//! Recording follows the shader capture test's pattern: the hooks in
//! `gpu_compile` feed a session that lives in a thread-local slot while the
//! closure runs, so nothing is shared between threads and nothing runs in an
//! app that never calls [`dxil_sources`].

use std::cell::RefCell;
use std::collections::HashMap;

mod format;
mod mapping;
pub(crate) mod runtime;

#[cfg(test)]
use format::SOURCES_MAGIC;
pub(crate) use format::StageKind;

/// One bind group layout as the recorder saw it: its entries, or `None`
/// for an empty slot of a pipeline layout.
type Group = Option<Vec<wgpu::BindGroupLayoutEntry>>;

/// A pipeline layout's groups and immediates size.
#[derive(Clone)]
struct Layout {
    groups: Vec<Group>,
    immediate_size: u32,
}

impl Layout {
    /// The layout's key part, as the renderer computes it from its tables.
    fn hash(&self) -> [u8; 16] {
        let groups: Vec<Option<[u8; 16]>> = self
            .groups
            .iter()
            .map(|g| g.as_deref().map(format::group_hash))
            .collect();
        format::layout_hash(&groups, self.immediate_size)
    }
}

/// One pipeline stage, before HLSL is generated.
struct Stage {
    kind: StageKind,
    /// Index into [`Session::sources`].
    source: usize,
    entry: String,
    constants: Vec<(String, f64)>,
    zero_initialize_workgroup_memory: bool,
    /// A vertex stage's fragment partner (source, entry point): wgpu-hal
    /// drops vertex outputs the fragment stage does not read.
    fragment: Option<(usize, String)>,
    layout: Layout,
}

/// The recording session: what was created on this thread since
/// [`dxil_sources`] began. The WGSL is copied here (shader text, not user
/// data) and dropped when the session ends.
#[derive(Default)]
struct Session {
    sources: Vec<String>,
    modules: HashMap<wgpu::ShaderModule, usize>,
    groups: HashMap<wgpu::BindGroupLayout, Vec<wgpu::BindGroupLayoutEntry>>,
    layouts: HashMap<wgpu::PipelineLayout, Layout>,
    stages: Vec<Stage>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Session>> = const { RefCell::new(None) };
    /// The stages the last [`dxil_sources`] on this thread could not write
    /// (naga refused them), for the tests.
    #[cfg(test)]
    static SKIPPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn record(f: impl FnOnce(&mut Session)) {
    ACTIVE.with(|slot| {
        if let Some(session) = slot.borrow_mut().as_mut() {
            f(session);
        }
    });
}

/// Run `f` and return the shader stages figgy created on this thread inside
/// it, as a DX12 shader source file for `figgy-dxil build` (#975).
///
/// Call it from a development program or a test, not from a shipped app:
/// build a renderer inside `f`, prepare the groups the app uses
/// (`begin_preparation(..)` and `compile_blocking`) and draw or export the
/// charts it ships. Only what is created on the calling thread is recorded;
/// pipelines a host compiles on another thread inside `f` are not. The HLSL
/// comes from figgy's own descriptors, laid out as wgpu-hal's DX12 backend
/// lays them out, so any backend can record; record on DX12 (WARP will do)
/// for a complete pack, because there figgy zeroes the workgroup memory of
/// some pick shaders itself and those stages differ from other backends'.
/// Stages that share a key are written once. A nested call records into
/// its own session.
///
/// The file names the figgy and wgpu-hal versions it was made for; a pack
/// built from it is only used by a renderer of the same versions.
pub fn dxil_sources(f: impl FnOnce()) -> Vec<u8> {
    let outer = ACTIVE.with(|slot| slot.borrow_mut().replace(Session::default()));
    // Puts the outer session back, also when `f` unwinds.
    struct Restore(Option<Option<Session>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(outer) = self.0.take() {
                ACTIVE.with(|slot| *slot.borrow_mut() = outer);
            }
        }
    }
    let restore = Restore(Some(outer));
    f();
    let session = ACTIVE
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_default();
    drop(restore);
    session.write()
}

pub(crate) fn shader(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    desc: &wgpu::ShaderModuleDescriptor<'_>,
) {
    runtime::shader(device, module, desc);
    let wgpu::ShaderSource::Wgsl(code) = &desc.source else {
        return;
    };
    record(|s| {
        let index = match s.sources.iter().position(|c| c.as_str() == code.as_ref()) {
            Some(index) => index,
            None => {
                s.sources.push(code.to_string());
                s.sources.len() - 1
            }
        };
        s.modules.insert(module.clone(), index);
    });
}

pub(crate) fn bindings(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    desc: &wgpu::BindGroupLayoutDescriptor<'_>,
) {
    runtime::bindings(device, layout, desc);
    record(|s| {
        s.groups.insert(layout.clone(), desc.entries.to_vec());
    });
}

pub(crate) fn layout(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    desc: &wgpu::PipelineLayoutDescriptor<'_>,
) {
    runtime::layout(device, layout, desc);
    record(|s| {
        // A group layout created before the session began is unknown, not
        // empty: leave the whole pipeline layout out so its stages are not
        // written with the wrong registers.
        let groups = desc
            .bind_group_layouts
            .iter()
            .map(|g| match g {
                None => Some(None),
                Some(g) => s.groups.get(g).cloned().map(Some),
            })
            .collect::<Option<Vec<Group>>>();
        let Some(groups) = groups else {
            return;
        };
        s.layouts.insert(
            layout.clone(),
            Layout {
                groups,
                immediate_size: desc.immediate_size,
            },
        );
    });
}

impl Session {
    fn stage(
        &mut self,
        kind: StageKind,
        layout: &Layout,
        module: &wgpu::ShaderModule,
        entry: Option<&str>,
        options: &wgpu::PipelineCompilationOptions<'_>,
        fragment: Option<(usize, String)>,
    ) {
        // A module that escaped the session (created before it began), a
        // non-WGSL module or an implicit entry point is not recorded: the
        // pack simply has no entry for it.
        let (Some(&source), Some(entry)) = (self.modules.get(module), entry) else {
            return;
        };
        self.stages.push(Stage {
            kind,
            source,
            entry: entry.to_owned(),
            constants: options
                .constants
                .iter()
                .map(|(k, v)| ((*k).to_owned(), *v))
                .collect(),
            zero_initialize_workgroup_memory: options.zero_initialize_workgroup_memory,
            fragment,
            layout: layout.clone(),
        });
    }

    /// The layout a pipeline uses. Implicit layouts are not recorded:
    /// every figgy pipeline names its layout.
    fn layout_of(&self, layout: Option<&wgpu::PipelineLayout>) -> Option<Layout> {
        self.layouts.get(layout?).cloned()
    }
}

pub(crate) fn compute(desc: &wgpu::ComputePipelineDescriptor<'_>) {
    record(|s| {
        let Some(layout) = s.layout_of(desc.layout) else {
            return;
        };
        s.stage(
            StageKind::Compute,
            &layout,
            desc.module,
            desc.entry_point,
            &desc.compilation_options,
            None,
        );
    });
}

pub(crate) fn render(desc: &wgpu::RenderPipelineDescriptor<'_>) {
    record(|s| {
        let Some(layout) = s.layout_of(desc.layout) else {
            return;
        };
        let fragment = desc
            .fragment
            .as_ref()
            .and_then(|f| Some((*s.modules.get(f.module)?, f.entry_point?.to_owned())));
        s.stage(
            StageKind::Vertex,
            &layout,
            desc.vertex.module,
            desc.vertex.entry_point,
            &desc.vertex.compilation_options,
            fragment,
        );
        if let Some(f) = &desc.fragment {
            s.stage(
                StageKind::Fragment,
                &layout,
                f.module,
                f.entry_point,
                &f.compilation_options,
                None,
            );
        }
    });
}

impl Session {
    /// Generate the HLSL of every recorded stage and write the source file.
    fn write(self) -> Vec<u8> {
        let mut parsed: HashMap<usize, Option<(naga::Module, naga::valid::ModuleInfo)>> =
            HashMap::new();
        let mut file = format::SourcesWriter::new();
        #[cfg(test)]
        SKIPPED.with(|s| s.borrow_mut().clear());
        for stage in &self.stages {
            for index in std::iter::once(stage.source).chain(stage.fragment.as_ref().map(|f| f.0)) {
                parsed
                    .entry(index)
                    .or_insert_with(|| mapping::parse(&self.sources[index]));
            }
            let skip = |_why: &str| {
                #[cfg(test)]
                SKIPPED.with(|s| s.borrow_mut().push(format!("{} ({_why})", stage.entry)));
            };
            let Some((module, info)) = parsed[&stage.source].as_ref() else {
                skip("parse");
                continue;
            };
            let fragment = stage.fragment.as_ref().and_then(|(index, entry)| {
                parsed[index].as_ref().map(|(m, _)| (m, entry.as_str()))
            });
            let Some(hlsl) = mapping::hlsl(module, info, stage, fragment) else {
                skip("hlsl");
                continue;
            };
            let constants: Vec<(&str, f64)> = stage
                .constants
                .iter()
                .map(|(name, value)| (name.as_str(), *value))
                .collect();
            let wgsl = format::wgsl_hash(&self.sources[stage.source]);
            let key = format::stage_key(&format::StageId {
                wgsl,
                entry: &stage.entry,
                kind: stage.kind,
                constants: &constants,
                zero_initialize_workgroup_memory: stage.zero_initialize_workgroup_memory,
                fragment: stage
                    .fragment
                    .as_ref()
                    .map(|(i, e)| (format::wgsl_hash(&self.sources[*i]), e.as_str())),
                layout: stage.layout.hash(),
            });
            file.push(key, wgsl, stage.kind, &hlsl.entry_point, &hlsl.source);
        }
        file.finish()
    }
}

#[cfg(test)]
mod tests;
