//! The DX12 shader source file (#975); `crates/renderer/DXIL_PACK.md`
//! describes it and the pack `figgy-dxil build` makes from it.

/// The source file's first eight bytes.
pub(crate) const SOURCES_MAGIC: &[u8; 8] = b"FGDXSRC\0";
/// The source file's layout; raised when it changes.
pub(crate) const SOURCES_FORMAT: u32 = 2;
/// The copy of wgpu-hal's register assignment (`mapping`); raised whenever
/// the HLSL it writes changes, so packs made before are not used.
pub(crate) const MAPPING_REVISION: u32 = 1;
/// The wgpu-hal release the mapping was copied from. The `dxil-pack`
/// feature pins it (`wgpu-hal = "=30.0.1"`).
pub(crate) const WGPU_HAL_VERSION: &str = "30.0.1";

/// A pipeline stage's kind, as stored in the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageKind {
    Vertex = 0,
    Fragment = 1,
    Compute = 2,
}

/// FNV-1a over the canonical bytes of a stage, run from two offset bases:
/// a 128-bit content key. Not a security digest; the pack's per-blob
/// checksum and D3D12's own DXIL hash check the bytes themselves.
struct Key([u64; 2]);

impl Key {
    const PRIME: u64 = 0x100000001b3;
    fn new() -> Self {
        Self([0xcbf29ce484222325, 0x84222325cbf29ce4])
    }
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            for h in &mut self.0 {
                *h = (*h ^ u64::from(b)).wrapping_mul(Self::PRIME);
            }
        }
    }
    /// A field: its length, then its bytes, so no two field lists share
    /// one byte string.
    fn field(&mut self, bytes: &[u8]) {
        self.bytes(&(bytes.len() as u64).to_le_bytes());
        self.bytes(bytes);
    }
    fn finish(self) -> [u8; 16] {
        let mut out = [0; 16];
        out[..8].copy_from_slice(&self.0[0].to_le_bytes());
        out[8..].copy_from_slice(&self.0[1].to_le_bytes());
        out
    }
}

/// A 128-bit hash of a module's WGSL.
pub(crate) fn wgsl_hash(source: &str) -> [u8; 16] {
    let mut key = Key::new();
    key.field(source.as_bytes());
    key.finish()
}

/// A 128-bit hash of a bind group layout's entries, in their order.
pub(crate) fn group_hash(entries: &[wgpu::BindGroupLayoutEntry]) -> [u8; 16] {
    let mut key = Key::new();
    key.field(&(entries.len() as u64).to_le_bytes());
    for entry in entries {
        // wgpu's entry types are pinned with the feature, so their `Debug`
        // form is a stable description of each entry.
        key.field(format!("{entry:?}").as_bytes());
    }
    key.finish()
}

/// A 128-bit hash of a pipeline layout: its groups' hashes (`None` for an
/// empty slot) and its immediates size.
pub(crate) fn layout_hash(groups: &[Option<[u8; 16]>], immediate_size: u32) -> [u8; 16] {
    let mut key = Key::new();
    key.field(&immediate_size.to_le_bytes());
    key.field(&(groups.len() as u64).to_le_bytes());
    for group in groups {
        match group {
            Some(hash) => {
                key.field(&[1]);
                key.field(hash);
            }
            None => key.field(&[0]),
        }
    }
    key.finish()
}

/// What a stage is stored under, as the recorder and the renderer both see
/// it at pipeline creation.
pub(crate) struct StageId<'a> {
    pub(crate) wgsl: [u8; 16],
    pub(crate) entry: &'a str,
    pub(crate) kind: StageKind,
    pub(crate) constants: &'a [(&'a str, f64)],
    pub(crate) zero_initialize_workgroup_memory: bool,
    /// A vertex stage's fragment partner: its WGSL hash and entry point.
    pub(crate) fragment: Option<([u8; 16], &'a str)>,
    pub(crate) layout: [u8; 16],
}

/// The key a stage is stored under: the mapping revision, its WGSL, entry
/// point, kind, pipeline constants (sorted by name), workgroup zeroing, the
/// fragment stage paired with a vertex stage, and its layout. The register
/// mapping depends on nothing else.
pub(crate) fn stage_key(id: &StageId<'_>) -> [u8; 16] {
    let mut key = Key::new();
    key.field(&MAPPING_REVISION.to_le_bytes());
    key.field(&id.wgsl);
    key.field(id.entry.as_bytes());
    key.field(&[id.kind as u8, u8::from(id.zero_initialize_workgroup_memory)]);
    // In name order without a sorted copy: a pipeline has a handful of
    // constants at most, so picking the next one each time is cheap.
    key.field(&(id.constants.len() as u64).to_le_bytes());
    let mut last: Option<(&str, usize)> = None;
    for _ in 0..id.constants.len() {
        let next = id
            .constants
            .iter()
            .enumerate()
            .map(|(i, &(name, _))| (name, i))
            .filter(|&at| last.is_none_or(|last| at > last))
            .min();
        let Some((name, i)) = next else { break };
        key.field(name.as_bytes());
        key.field(&id.constants[i].1.to_bits().to_le_bytes());
        last = Some((name, i));
    }
    match id.fragment {
        Some((wgsl, entry)) => {
            key.field(&[1]);
            key.field(&wgsl);
            key.field(entry.as_bytes());
        }
        None => key.field(&[0]),
    }
    key.field(&id.layout);
    key.finish()
}

/// Writes the source file: the header, then one record per distinct key.
pub(crate) struct SourcesWriter {
    out: Vec<u8>,
    /// Where the record count sits.
    count_at: usize,
    keys: std::collections::HashSet<[u8; 16]>,
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

impl SourcesWriter {
    pub(crate) fn new() -> Self {
        let mut out = Vec::new();
        out.extend_from_slice(SOURCES_MAGIC);
        out.extend_from_slice(&SOURCES_FORMAT.to_le_bytes());
        put_str(&mut out, env!("CARGO_PKG_VERSION"));
        put_str(&mut out, WGPU_HAL_VERSION);
        out.extend_from_slice(&MAPPING_REVISION.to_le_bytes());
        let model = super::mapping::SHADER_MODEL;
        put_str(&mut out, model.to_str());
        // The record count, filled in by `finish`.
        let count_at = out.len();
        out.extend_from_slice(&0u32.to_le_bytes());
        Self {
            out,
            count_at,
            keys: Default::default(),
        }
    }

    /// Add a stage unless one with the same key is already written.
    pub(crate) fn push(
        &mut self,
        key: [u8; 16],
        wgsl: [u8; 16],
        kind: StageKind,
        entry: &str,
        hlsl: &str,
    ) {
        if !self.keys.insert(key) {
            return;
        }
        self.out.extend_from_slice(&key);
        self.out.extend_from_slice(&wgsl);
        self.out.push(kind as u8);
        put_str(&mut self.out, entry);
        put_str(&mut self.out, hlsl);
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        let at = self.count_at;
        self.out[at..at + 4].copy_from_slice(&(self.keys.len() as u32).to_le_bytes());
        self.out
    }
}
