//! The source file figgy writes and the pack this tool writes
//! (`crates/renderer/DXIL_PACK.md`).

/// The source file's magic and the layout this tool reads.
const SOURCES_MAGIC: &[u8; 8] = b"FGDXSRC\0";
const SOURCES_FORMAT: u32 = 2;
/// The pack's magic and layout.
pub(crate) const PACK_MAGIC: &[u8; 8] = b"FGDXPAK\0";
pub(crate) const PACK_FORMAT: u32 = 2;
/// The shader model figgy's source files are written for, as DXC spells
/// it in a profile (`vs_6_0`).
pub(crate) const SHADER_MODEL_DXC: &str = "6_0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Vertex = 0,
    Fragment = 1,
    Compute = 2,
}

impl Kind {
    pub(crate) fn profile(self) -> &'static str {
        match self {
            Kind::Vertex => "vs",
            Kind::Fragment => "ps",
            Kind::Compute => "cs",
        }
    }
}

/// What a source file says it was made for; copied into the pack.
#[derive(Debug, PartialEq)]
pub(crate) struct Header {
    pub figgy: String,
    pub wgpu_hal: String,
    pub mapping: u32,
    pub model: String,
}

pub(crate) struct SourceStage {
    pub key: [u8; 16],
    /// The hash of the stage's WGSL module, which the renderer reads to
    /// tell whether a module has any entry in the pack.
    pub wgsl: [u8; 16],
    pub kind: Kind,
    pub entry: String,
    pub hlsl: String,
}

pub(crate) struct Sources {
    pub header: Header,
    pub stages: Vec<SourceStage>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len());
        let end = end.ok_or("the source file is truncated")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let bytes =
            <[u8; 4]>::try_from(self.take(4)?).map_err(|_| "the source file is truncated")?;
        Ok(u32::from_le_bytes(bytes))
    }
    fn str(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        String::from_utf8(self.take(len)?.to_vec()).map_err(|_| "the source file is damaged".into())
    }
}

pub(crate) fn read_sources(bytes: &[u8]) -> Result<Sources, String> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8).ok() != Some(&SOURCES_MAGIC[..]) {
        return Err("not a figgy DX12 shader source file (figgy_renderer::dxil_sources)".into());
    }
    let format = r.u32()?;
    if format != SOURCES_FORMAT {
        return Err(format!(
            "source file format {format}; this figgy-dxil reads {SOURCES_FORMAT}"
        ));
    }
    let header = Header {
        figgy: r.str()?,
        wgpu_hal: r.str()?,
        mapping: r.u32()?,
        model: r.str()?,
    };
    if header.model != SHADER_MODEL_DXC {
        return Err(format!(
            "shader model {}; this figgy-dxil compiles {SHADER_MODEL_DXC}",
            header.model
        ));
    }
    let count = r.u32()?;
    // A record takes at least 41 bytes (key, hash, kind, two lengths): a damaged
    // count cannot reserve more than the file can hold.
    let mut stages = Vec::with_capacity((count as usize).min((bytes.len() - r.at) / 41));
    for _ in 0..count {
        let key = <[u8; 16]>::try_from(r.take(16)?).map_err(|_| "the source file is truncated")?;
        let wgsl = <[u8; 16]>::try_from(r.take(16)?).map_err(|_| "the source file is truncated")?;
        let kind = match r.take(1)?.first() {
            Some(0) => Kind::Vertex,
            Some(1) => Kind::Fragment,
            Some(2) => Kind::Compute,
            other => return Err(format!("unknown stage kind {other:?}")),
        };
        let entry = r.str()?;
        let hlsl = r.str()?;
        stages.push(SourceStage {
            key,
            wgsl,
            kind,
            entry,
            hlsl,
        });
    }
    if r.at != bytes.len() {
        return Err("the source file has trailing bytes".into());
    }
    Ok(Sources { header, stages })
}

/// FNV-1a 64 over a blob: the pack's damage check for each entry.
pub(crate) fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// Bytes of one index entry: key, WGSL hash, kind, three bytes of padding,
/// offset, length, checksum.
pub(crate) const ENTRY_BYTES: usize = 16 + 16 + 4 + 4 + 4 + 8;

/// One compiled stage: key, WGSL hash, kind, DXIL.
pub(crate) type Blob = ([u8; 16], [u8; 16], Kind, Vec<u8>);

/// Write the pack: the header (with the DXC version), the index sorted by
/// key, then the blobs, each starting at a multiple of four bytes.
pub(crate) fn write_pack(header: &Header, dxc: &str, mut blobs: Vec<Blob>) -> Vec<u8> {
    blobs.sort_by_key(|a| a.0);
    blobs.dedup_by(|a, b| a.0 == b.0);
    let mut out = Vec::new();
    out.extend_from_slice(PACK_MAGIC);
    out.extend_from_slice(&PACK_FORMAT.to_le_bytes());
    put_str(&mut out, &header.figgy);
    put_str(&mut out, &header.wgpu_hal);
    out.extend_from_slice(&header.mapping.to_le_bytes());
    put_str(&mut out, &header.model);
    put_str(&mut out, dxc);
    out.extend_from_slice(&(blobs.len() as u32).to_le_bytes());
    let index_at = out.len();
    let mut offset = (index_at + blobs.len() * ENTRY_BYTES).next_multiple_of(4);
    for (key, wgsl, kind, blob) in &blobs {
        out.extend_from_slice(key);
        out.extend_from_slice(wgsl);
        out.extend_from_slice(&[*kind as u8, 0, 0, 0]);
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        out.extend_from_slice(&checksum(blob).to_le_bytes());
        offset = (offset + blob.len()).next_multiple_of(4);
    }
    for (_, _, _, blob) in &blobs {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend_from_slice(blob);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(stages: &[([u8; 16], u8, &str, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(SOURCES_MAGIC);
        out.extend_from_slice(&SOURCES_FORMAT.to_le_bytes());
        put_str(&mut out, "0.20.0");
        put_str(&mut out, "30.0.1");
        out.extend_from_slice(&1u32.to_le_bytes());
        put_str(&mut out, "6_0");
        out.extend_from_slice(&(stages.len() as u32).to_le_bytes());
        for (key, kind, entry, hlsl) in stages {
            out.extend_from_slice(key);
            out.extend_from_slice(&[3; 16]);
            out.push(*kind);
            put_str(&mut out, entry);
            put_str(&mut out, hlsl);
        }
        out
    }

    #[test]
    fn reads_a_source_file() {
        let file = sources(&[([1; 16], 2, "main", "[numthreads(1,1,1)] void main() {}")]);
        let read = read_sources(&file).unwrap();
        assert_eq!(read.header.figgy, "0.20.0");
        assert_eq!(read.header.mapping, 1);
        assert_eq!(read.stages.len(), 1);
        assert_eq!(read.stages[0].kind, Kind::Compute);
        assert_eq!(read.stages[0].entry, "main");
    }

    #[test]
    fn refuses_damaged_or_foreign_files() {
        let file = sources(&[([1; 16], 0, "vs", "x")]);
        assert!(read_sources(&file[..file.len() - 1]).is_err());
        let mut extra = file.clone();
        extra.push(0);
        assert!(read_sources(&extra).is_err());
        assert!(read_sources(b"FGDXPAK\0").is_err());
        let mut kind = file.clone();
        kind[8 + 4 + 10 + 10 + 4 + 7 + 4 + 32] = 9;
        assert!(read_sources(&kind).is_err());
        // A damaged count fails as truncated, without reserving 4 G records.
        let empty = sources(&[]);
        let mut count = empty.clone();
        let at = count.len() - 4;
        count[at..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(read_sources(&count).is_err());
    }

    /// The index is sorted by key, offsets are aligned and point at the
    /// blobs, and each checksum matches its blob.
    #[test]
    fn writes_a_sorted_aligned_pack() {
        let header = Header {
            figgy: "0.20.0".into(),
            wgpu_hal: "30.0.1".into(),
            mapping: 1,
            model: "6_0".into(),
        };
        let pack = write_pack(
            &header,
            "dxcompiler.dll: 1.10",
            vec![
                ([2; 16], [5; 16], Kind::Fragment, vec![7; 5]),
                ([1; 16], [6; 16], Kind::Vertex, vec![9; 3]),
            ],
        );
        assert_eq!(&pack[..8], PACK_MAGIC);
        // Read the index back.
        let header_len = 8 + 4 + (4 + 6) + (4 + 6) + 4 + (4 + 3) + (4 + 20);
        assert_eq!(
            u32::from_le_bytes(pack[header_len..header_len + 4].try_into().unwrap()),
            2
        );
        let index = header_len + 4;
        let entry = |i: usize| &pack[index + i * ENTRY_BYTES..index + (i + 1) * ENTRY_BYTES];
        assert_eq!(entry(0)[..16], [1; 16]);
        assert_eq!(entry(0)[16..32], [6; 16]);
        assert_eq!(entry(1)[..16], [2; 16]);
        for (i, expected) in [(0, vec![9u8; 3]), (1, vec![7u8; 5])] {
            let e = entry(i);
            let offset = u32::from_le_bytes(e[36..40].try_into().unwrap()) as usize;
            let len = u32::from_le_bytes(e[40..44].try_into().unwrap()) as usize;
            let sum = u64::from_le_bytes(e[44..52].try_into().unwrap());
            assert_eq!(offset % 4, 0);
            assert_eq!(&pack[offset..offset + len], &expected[..]);
            assert_eq!(sum, checksum(&expected));
        }
    }
}
