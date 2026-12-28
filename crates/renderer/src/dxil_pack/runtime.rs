//! DX12 shader packs (#975): the app side.
//!
//! [`load`] puts a pack on a device. While it is there, the creation hooks
//! in `gpu_compile` keep three tables for that device (shader module to
//! WGSL hash, bind group layout to entry hash, pipeline layout to layout
//! hash), so pipeline creation can compute a stage's key from the objects
//! it is handed, and a stage the pack holds is created from its DXIL
//! (`create_shader_module_passthrough`). The tables hold hashes and handle
//! clones only, never WGSL or shader data; they are copy-on-write behind
//! `arc-swap` (no locks, rule 4) and go with the device's entry when the
//! last `RendererDevice` or `Renderer` holding the pack is dropped.
//!
//! Anything the pack cannot answer for compiles from WGSL as before: a
//! module, group or layout created before the pack was loaded, a stage the
//! pack does not hold, a damaged entry, a stage D3D12 refuses.

use std::collections::HashMap;
use std::sync::Arc;

use arc_swap::{ArcSwap, ArcSwapOption};

use super::format::{self, StageId, StageKind};

/// The pack's first eight bytes and its layout (`figgy-dxil`'s
/// `format.rs` writes them).
const PACK_MAGIC: &[u8; 8] = b"FGDXPAK\0";
const PACK_FORMAT: u32 = 2;
/// Bytes of one index entry: key, WGSL hash, kind and three bytes of
/// padding, offset, length, checksum.
const ENTRY_BYTES: usize = 16 + 16 + 4 + 4 + 4 + 8;

/// A pack, read in place: the bytes stay the app's.
pub(crate) struct Pack {
    bytes: &'static [u8],
    index_at: usize,
    count: usize,
}

/// One index entry of a [`Pack`].
struct Entry {
    key: [u8; 16],
    wgsl: [u8; 16],
    kind: u8,
    offset: usize,
    len: usize,
    checksum: u64,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len())?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Some(out)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn str(&mut self) -> Option<&'a str> {
        let len = self.u32()? as usize;
        std::str::from_utf8(self.take(len)?).ok()
    }
}

impl Pack {
    /// Read the header and check the pack was made for this renderer.
    pub(crate) fn parse(bytes: &'static [u8]) -> Result<Self, String> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(8) != Some(&PACK_MAGIC[..]) {
            return Err("not a figgy DX12 shader pack (figgy-dxil build)".into());
        }
        let truncated = || "the pack is truncated".to_owned();
        let pack_format = r.u32().ok_or_else(truncated)?;
        if pack_format != PACK_FORMAT {
            return Err(format!(
                "pack format {pack_format}; this renderer reads {PACK_FORMAT}"
            ));
        }
        let figgy = r.str().ok_or_else(truncated)?;
        let hal = r.str().ok_or_else(truncated)?;
        let mapping = r.u32().ok_or_else(truncated)?;
        let model = r.str().ok_or_else(truncated)?;
        let _dxc = r.str().ok_or_else(truncated)?;
        let expected = (
            env!("CARGO_PKG_VERSION"),
            format::WGPU_HAL_VERSION,
            format::MAPPING_REVISION,
            super::mapping::SHADER_MODEL.to_str(),
        );
        if (figgy, hal, mapping, model) != expected {
            return Err(format!(
                "made for figgy {figgy}, wgpu-hal {hal}, mapping {mapping}, shader model \
                 {model}; this renderer is figgy {}, wgpu-hal {}, mapping {}, shader model {}",
                expected.0, expected.1, expected.2, expected.3
            ));
        }
        let count = r.u32().ok_or_else(truncated)? as usize;
        let index_at = r.at;
        let index_len = count.checked_mul(ENTRY_BYTES).ok_or_else(truncated)?;
        r.take(index_len).ok_or_else(truncated)?;
        Ok(Self {
            bytes,
            index_at,
            count,
        })
    }

    fn entry(&self, i: usize) -> Option<Entry> {
        let at = self.index_at + i * ENTRY_BYTES;
        let e = self.bytes.get(at..at + ENTRY_BYTES)?;
        let u32_at = |o: usize| Some(u32::from_le_bytes(e.get(o..o + 4)?.try_into().ok()?));
        Some(Entry {
            key: e.get(..16)?.try_into().ok()?,
            wgsl: e.get(16..32)?.try_into().ok()?,
            kind: *e.get(32)?,
            offset: u32_at(36)? as usize,
            len: u32_at(40)? as usize,
            checksum: u64::from_le_bytes(e.get(44..52)?.try_into().ok()?),
        })
    }

    /// Whether any entry was made from the module with this WGSL hash.
    pub(crate) fn has_wgsl(&self, wgsl: &[u8; 16]) -> bool {
        (0..self.count).any(|i| self.entry(i).is_some_and(|e| &e.wgsl == wgsl))
    }

    /// The DXIL stored under `key` for a stage of `kind`, or `None` when
    /// the pack has none or the entry is damaged.
    pub(crate) fn find(&self, key: &[u8; 16], kind: StageKind) -> Option<&'static [u8]> {
        // The index is sorted by key: a binary search over the entries in
        // place.
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let mid = low + (high - low) / 2;
            let entry = self.entry(mid)?;
            match entry.key.cmp(key) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => {
                    let blob = self
                        .bytes
                        .get(entry.offset..entry.offset.checked_add(entry.len)?);
                    let blob = blob.filter(|b| checksum(b) == entry.checksum);
                    if blob.is_none() || entry.kind != kind as u8 {
                        log::warn!("figgy: a damaged DX12 shader pack entry is skipped");
                        return None;
                    }
                    return blob;
                }
            }
        }
        None
    }
}

/// FNV-1a 64, the pack's damage check for each entry.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

type Table<K> = ArcSwap<HashMap<K, [u8; 16]>>;

/// A pack loaded on a device, with that device's tables.
struct Loaded {
    device: wgpu::Device,
    pack: Pack,
    modules: Table<wgpu::ShaderModule>,
    groups: Table<wgpu::BindGroupLayout>,
    layouts: Table<wgpu::PipelineLayout>,
}

/// Every device a pack is loaded on, normally one.
static LOADED: ArcSwapOption<Vec<Arc<Loaded>>> = ArcSwapOption::const_empty();

/// Holds a pack on its device: the entry and its tables go when the last
/// holder (a `RendererDevice` or a `Renderer` built from it) is dropped.
pub struct PackHold(Arc<Loaded>);

impl Drop for PackHold {
    fn drop(&mut self) {
        LOADED.rcu(|list| {
            let list = list.as_deref().map(Vec::as_slice).unwrap_or_default();
            let kept: Vec<Arc<Loaded>> = list
                .iter()
                .filter(|l| !Arc::ptr_eq(l, &self.0))
                .cloned()
                .collect();
            (!kept.is_empty()).then(|| Arc::new(kept))
        });
    }
}

/// Put `pack` on `device`, or say in the log why it is not used and return
/// `None`: not a DX12 device, no `Features::PASSTHROUGH_SHADERS`, or a pack
/// made for another figgy, wgpu-hal or mapping.
pub(crate) fn load(device: &wgpu::Device, pack: &'static [u8]) -> Option<Arc<PackHold>> {
    if device.adapter_info().backend != wgpu::Backend::Dx12 {
        return None;
    }
    if !device
        .features()
        .contains(wgpu::Features::PASSTHROUGH_SHADERS)
    {
        log::warn!(
            "figgy: the DX12 shader pack is not used: the device lacks \
             Features::PASSTHROUGH_SHADERS"
        );
        return None;
    }
    match Pack::parse(pack) {
        Ok(pack) => Some(install(device, pack)),
        Err(why) => {
            log::warn!("figgy: the DX12 shader pack is not used: {why}");
            None
        }
    }
}

/// Put a checked pack on `device`.
fn install(device: &wgpu::Device, pack: Pack) -> Arc<PackHold> {
    let loaded = Arc::new(Loaded {
        device: device.clone(),
        pack,
        modules: Default::default(),
        groups: Default::default(),
        layouts: Default::default(),
    });
    LOADED.rcu(|list| {
        let mut list = list.as_deref().cloned().unwrap_or_default();
        list.push(loaded.clone());
        Some(Arc::new(list))
    });
    Arc::new(PackHold(loaded))
}

/// [`load`] on any backend, for the key tests: on a device that cannot
/// take DXIL every stage the pack holds is refused and compiles from WGSL.
#[cfg(test)]
pub(crate) fn load_on_any_backend(device: &wgpu::Device, pack: &'static [u8]) -> Arc<PackHold> {
    install(device, Pack::parse(pack).expect("a valid pack"))
}

/// The pack loaded on `device`, if any.
fn loaded(device: &wgpu::Device) -> Option<Arc<Loaded>> {
    let list = LOADED.load();
    list.as_deref()?
        .iter()
        .find(|l| &l.device == device)
        .cloned()
}

/// How many objects a table keeps before it starts again empty. A table
/// entry keeps its object alive, so a host that builds and drops renderers
/// on one bundle would otherwise keep every dropped renderer's modules and
/// layouts. Starting again is always safe: an object whose entry is gone
/// compiles its later pipelines from WGSL. One renderer creates a few
/// hundred of each; every figgy pipeline in both shader sets and both
/// sample counts (four renderers) creates 239 modules, 467 groups and 841
/// layouts.
const TABLE_RESTART: usize = 4096;

fn insert<K: std::hash::Hash + Eq + Clone>(table: &Table<K>, key: &K, hash: [u8; 16]) {
    table.rcu(|map| {
        let mut map = if map.len() >= TABLE_RESTART {
            HashMap::new()
        } else {
            HashMap::clone(map)
        };
        map.insert(key.clone(), hash);
        map
    });
}

fn get<K: std::hash::Hash + Eq>(table: &Table<K>, key: &K) -> Option<[u8; 16]> {
    table.load().get(key).copied()
}

pub(crate) fn shader(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    desc: &wgpu::ShaderModuleDescriptor<'_>,
) {
    let wgpu::ShaderSource::Wgsl(code) = &desc.source else {
        return;
    };
    let Some(loaded) = loaded(device) else {
        return;
    };
    // Only modules the pack has stages of are kept.
    let wgsl = format::wgsl_hash(code);
    if loaded.pack.has_wgsl(&wgsl) {
        insert(&loaded.modules, module, wgsl);
    }
}

pub(crate) fn bindings(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    desc: &wgpu::BindGroupLayoutDescriptor<'_>,
) {
    if let Some(loaded) = loaded(device) {
        insert(&loaded.groups, layout, format::group_hash(desc.entries));
    }
}

pub(crate) fn layout(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    desc: &wgpu::PipelineLayoutDescriptor<'_>,
) {
    let Some(loaded) = loaded(device) else {
        return;
    };
    // A group created before the pack was loaded is unknown, not empty:
    // the layout is left out and its stages compile from WGSL.
    let groups = desc
        .bind_group_layouts
        .iter()
        .map(|g| match g {
            None => Some(None),
            Some(g) => get(&loaded.groups, *g).map(Some),
        })
        .collect::<Option<Vec<_>>>();
    if let Some(groups) = groups {
        let hash = format::layout_hash(&groups, desc.immediate_size);
        insert(&loaded.layouts, layout, hash);
    }
}

/// A passthrough module of `blob` with the one entry point `entry`.
fn passthrough(
    device: &wgpu::Device,
    label: Option<&str>,
    entry: &str,
    blob: &[u8],
) -> wgpu::ShaderModule {
    let entry_points = [wgpu::PassthroughShaderEntryPoint {
        name: entry.into(),
        workgroup_size: (0, 0, 0),
    }];
    // SAFETY: the blob is DXC's output for the HLSL wgpu-hal itself writes
    // for this stage and layout (the key covers both, and the Windows CI
    // job checks the HLSL byte for byte); a stage D3D12 still refuses
    // fails pipeline creation, which falls back to WGSL.
    unsafe {
        device.create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough {
            label,
            entry_points: entry_points[..].into(),
            dxil: Some(blob.into()),
            ..Default::default()
        })
    }
}

/// The DXIL of one stage, when the pack holds it.
struct Found<'a> {
    loaded: &'a Loaded,
    layout: [u8; 16],
}

impl Found<'_> {
    fn new<'a>(loaded: &'a Loaded, layout: Option<&wgpu::PipelineLayout>) -> Option<Found<'a>> {
        Some(Found {
            loaded,
            layout: get(&loaded.layouts, layout?)?,
        })
    }

    fn stage(
        &self,
        kind: StageKind,
        module: &wgpu::ShaderModule,
        entry: Option<&str>,
        options: &wgpu::PipelineCompilationOptions<'_>,
        fragment: Option<([u8; 16], &str)>,
    ) -> Option<&'static [u8]> {
        let key = format::stage_key(&StageId {
            wgsl: get(&self.loaded.modules, module)?,
            entry: entry?,
            kind,
            constants: options.constants,
            zero_initialize_workgroup_memory: options.zero_initialize_workgroup_memory,
            fragment,
            layout: self.layout,
        });
        let blob = self.loaded.pack.find(&key, kind);
        count(if blob.is_some() { FOUND } else { MISSING });
        blob
    }
}

/// `desc` created from the pack, or `None` to compile it from WGSL.
pub(crate) fn compute(
    device: &wgpu::Device,
    desc: &wgpu::ComputePipelineDescriptor<'_>,
) -> Option<wgpu::ComputePipeline> {
    let loaded = loaded(device)?;
    let found = Found::new(&loaded, desc.layout)?;
    let entry = desc.entry_point?;
    let blob = found.stage(
        StageKind::Compute,
        desc.module,
        Some(entry),
        &desc.compilation_options,
        None,
    )?;
    // The module is made inside the error scopes too: a device that cannot
    // take it reports there and the stage compiles from WGSL.
    refused_unless(crate::gpu_compile::try_on_compile_stack(device, || {
        let module = passthrough(device, desc.label, entry, blob);
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            module: &module,
            compilation_options: Default::default(),
            ..desc.clone()
        })
    }))
}

/// `desc` with its stages that the pack holds created from it, or `None`
/// when it holds neither stage or D3D12 refused the pipeline.
pub(crate) fn render(
    device: &wgpu::Device,
    desc: &wgpu::RenderPipelineDescriptor<'_>,
) -> Option<wgpu::RenderPipeline> {
    let loaded = loaded(device)?;
    let found = Found::new(&loaded, desc.layout)?;
    // A vertex stage is keyed with its fragment partner; without a known
    // partner it compiles from WGSL.
    let partner = match &desc.fragment {
        None => Some(None),
        Some(f) => get(&loaded.modules, f.module).zip(f.entry_point).map(Some),
    };
    let vertex = partner.and_then(|partner| {
        found.stage(
            StageKind::Vertex,
            desc.vertex.module,
            desc.vertex.entry_point,
            &desc.vertex.compilation_options,
            partner,
        )
    });
    let fragment = desc.fragment.as_ref().and_then(|f| {
        found.stage(
            StageKind::Fragment,
            f.module,
            f.entry_point,
            &f.compilation_options,
            None,
        )
    });
    let vertex = vertex.zip(desc.vertex.entry_point);
    let fragment = fragment.zip(desc.fragment.as_ref().and_then(|f| f.entry_point));
    if vertex.is_none() && fragment.is_none() {
        return None;
    }
    refused_unless(crate::gpu_compile::try_on_compile_stack(device, || {
        let vertex_module =
            vertex.map(|(blob, entry)| passthrough(device, desc.label, entry, blob));
        let fragment_module =
            fragment.map(|(blob, entry)| passthrough(device, desc.label, entry, blob));
        let mut desc = desc.clone();
        if let Some(module) = &vertex_module {
            desc.vertex.module = module;
            desc.vertex.compilation_options = Default::default();
        }
        if let (Some(module), Some(f)) = (&fragment_module, desc.fragment.as_mut()) {
            f.module = module;
            f.compilation_options = Default::default();
        }
        device.create_render_pipeline(&desc)
    }))
}

/// Counts of what the pack answered, for the tests (atomics, no locks).
static STATS: [std::sync::atomic::AtomicUsize; 3] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; 3];
const FOUND: usize = 0;
const MISSING: usize = 1;
const REFUSED: usize = 2;

fn count(which: usize) {
    STATS[which].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// A pipeline created from the pack, or `None` counted as refused.
fn refused_unless<T>(pipeline: Option<T>) -> Option<T> {
    if pipeline.is_none() {
        count(REFUSED);
    }
    pipeline
}

/// Stages created from a pack, stages a loaded pack had no entry for, and
/// pipelines D3D12 refused from a pack's DXIL, in this process so far.
#[cfg(any(test, feature = "test-internals"))]
pub fn stats() -> (usize, usize, usize) {
    let read = |i: usize| STATS[i].load(std::sync::atomic::Ordering::Relaxed);
    (read(FOUND), read(MISSING), read(REFUSED))
}

/// The sizes of the module, group and layout tables of the pack loaded on
/// `device`, for the tests.
#[cfg(any(test, feature = "test-internals"))]
pub fn table_sizes(device: &wgpu::Device) -> Option<(usize, usize, usize)> {
    let loaded = loaded(device)?;
    Some((
        loaded.modules.load().len(),
        loaded.groups.load().len(),
        loaded.layouts.load().len(),
    ))
}

#[cfg(test)]
mod table_tests {
    use super::*;

    /// A full table starts again empty, so dropped objects are let go.
    #[test]
    fn a_full_table_starts_again() {
        let table: Table<usize> = Default::default();
        for i in 0..TABLE_RESTART {
            insert(&table, &i, [0; 16]);
        }
        assert_eq!(table.load().len(), TABLE_RESTART);
        insert(&table, &TABLE_RESTART, [1; 16]);
        assert_eq!(table.load().len(), 1);
        assert_eq!(get(&table, &TABLE_RESTART), Some([1; 16]));
        assert_eq!(get(&table, &0), None);
    }
}
