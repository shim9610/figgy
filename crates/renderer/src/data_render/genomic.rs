//! Genomic coordinate axes on the GPU (#645): the start table beside the
//! transform and the layout of a genomic pipeline's group 0.
//!
//! The table is the one copy of the drawn segment starts (CLAUDE.md
//! rule 2): written straight into mapped memory from the configuration
//! ([`model::genomic::GenomicAxis::starts`]) when a panel's genomic axes
//! change, read by the genomic entries (`common/genomic.wgsl`, whose header
//! comment is the layout), and never kept on the CPU.

use crate::config::Config;

/// Header pairs before the x axis' starts: `[x count, 1.0]`,
/// `[y count, NaN]` and `[x kept records, y kept records]`. The NaN is
/// what a row past the table reads (a browser refuses a NaN constant in
/// WGSL); the 1.0 keeps the shader's two-sum from being folded away
/// (`genomic_pair_add`). The y starts follow the x ones, then the x axis'
/// kept records of a compressed axis (#670), then the y axis'.
const HEADER_PAIRS: u64 = 3;

/// Pairs per kept record of a compressed axis (#670): `(segment as u32
/// bits, scale of the squeezed span after it)`, its start, its end and
/// where its end is drawn from its segment's start, each a `(hi, lo)`
/// pair.
const RECORD_PAIRS: u64 = 4;

/// The kept records of `axis` (#670), in table order: per compressed
/// segment a zero-length record at 0 (the span before its first kept
/// interval), then one per kept interval. Each is `(segment, scale,
/// start, end, drawn)`: the scale is the squeezed span after it, drawn
/// width over length.
///
/// A filled stacked axis (#668, which takes no compression) has instead
/// one zero-length record at 0 per segment of a stretched row, its scale
/// the row's stretch, so the whole segment is drawn through it.
fn each_kept_record(
    axis: &model::genomic::GenomicAxis,
    mut emit: impl FnMut(u32, f32, f64, f64, f64),
) {
    if axis.fills_rows() {
        // One stretch per segment while the records are walked, freed
        // when the walk returns: sized by the segment table.
        let mut stretches = vec![1.0f64; axis.segments.len()];
        axis.each_row_stretch(&mut stretches, |segment, stretch| {
            emit(segment, stretch as f32, 0.0, 0.0, 0.0);
        });
        return;
    }
    let Some(compress) = &axis.compress else {
        return;
    };
    let width = compress.squeezed_width();
    let span = |length: f64| {
        let drawn = length.min(width).max(0.0);
        (
            drawn,
            if length > 0.0 {
                (drawn / length) as f32
            } else {
                0.0
            },
        )
    };
    let mut rest: &[model::genomic::GenomicInterval] = &compress.keep;
    while let Some(first) = rest.first() {
        let segment = first.segment;
        let run = rest.partition_point(|k| k.segment == segment);
        let (kept, after) = rest.split_at(run);
        rest = after;
        let length = axis.segment_length(segment);
        let (lead, scale) = span(first.start);
        emit(segment, scale, 0.0, 0.0, 0.0);
        let mut drawn = lead;
        for (j, k) in kept.iter().enumerate() {
            let next = kept.get(j + 1).map_or(length, |next| next.start);
            let (width, scale) = span(next - k.end);
            emit(segment, scale, k.start, k.end, drawn);
            drawn += (k.end - k.start) + width;
        }
    }
}

/// The kept record count of `axis`: its intervals and one per compressed
/// segment.
fn kept_records(axis: &model::genomic::GenomicAxis) -> u64 {
    let mut count = 0u64;
    each_kept_record(axis, |_, _, _, _, _| count += 1);
    count
}

/// Bytes per `(hi, lo)` pair of the table.
const PAIR_BYTES: u64 = 8;

/// The group 0 layout of a genomic pipeline: the transform uniform at
/// binding 0, as every data pipeline has it, and the start table at
/// binding 1.
pub fn create_genomic_transform_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let stages = wgpu::ShaderStages::VERTEX_FRAGMENT.union(wgpu::ShaderStages::COMPUTE);
    crate::gpu_compile::bind_group_layout(
        device,
        &wgpu::BindGroupLayoutDescriptor {
            label: Some("figgy genomic transform bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: stages,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: stages,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        },
    )
}

/// The transform uniform and the start table bound into the layout above.
pub fn create_genomic_transform_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    transform: &wgpu::Buffer,
    starts: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figgy genomic transform bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: transform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: starts.as_entire_binding(),
            },
        ],
    })
}

/// The segment tables a panel's data is placed on: its `bottom_x` and
/// `left_y` genomic axes, either absent. `None` when neither is genomic.
pub fn genomic_axes(config: &Config) -> Option<[Option<&model::genomic::GenomicAxis>; 2]> {
    let axes = [
        config.bottom_x.genomic.as_ref(),
        config.left_y.genomic.as_ref(),
    ];
    (axes[0].is_some() || axes[1].is_some()).then_some(axes)
}

/// Whether a genomic axis of `config` compresses (#670) or fills its rows
/// (#668, placed through the same records): its genomic
/// pipelines are then the compressed ones, created with
/// [`GENOMIC_COMPRESSED_CONSTANTS`]. A chart without one never creates them.
pub(crate) fn genomic_compressed(config: &Config) -> bool {
    genomic_axes(config).is_some_and(|axes| {
        axes.iter()
            .flatten()
            .any(|axis| axis.compress.is_some() || axis.fills_rows())
    })
}

/// The override constants of a compressed axis' genomic pipelines (#670):
/// `common/genomic.wgsl` places positions through the kept records only
/// with `GENOMIC_COMPRESSED` on.
pub(crate) const GENOMIC_COMPRESSED_CONSTANTS: &[(&str, f64)] = &[("GENOMIC_COMPRESSED", 1.0)];

/// The byte size of the start table of `axes`: the header and one pair per
/// segment of each table. `None` past the address space.
pub fn starts_table_bytes(axes: [Option<&model::genomic::GenomicAxis>; 2]) -> Option<u64> {
    let pairs = axes
        .iter()
        .map(|axis| {
            axis.map_or(Some(0), |axis| {
                (axis.segments.len() as u64)
                    .checked_add(kept_records(axis).checked_mul(RECORD_PAIRS)?)
            })
        })
        .try_fold(HEADER_PAIRS, |sum, pairs| sum.checked_add(pairs?))?;
    pairs.checked_mul(PAIR_BYTES)
}

/// Write the start table of `axes` into `dst`, the mapped table of
/// [`starts_table_bytes`] bytes, as `common/genomic.wgsl` reads it: the
/// header, then each table by segment index, a hidden segment as NaN.
/// `false` when `dst` is not that size or a count does not fit a `u32`.
pub fn write_starts(
    axes: [Option<&model::genomic::GenomicAxis>; 2],
    dst: &mut wgpu::WriteOnly<'_, [u8]>,
) -> bool {
    if starts_table_bytes(axes) != Some(dst.len() as u64) {
        return false;
    }
    let count = |axis: Option<&model::genomic::GenomicAxis>| {
        u32::try_from(axis.map_or(0, |axis| axis.segments.len())).ok()
    };
    let (Some(x_count), Some(y_count)) = (count(axes[0]), count(axes[1])) else {
        return false;
    };
    let Some(y_base) = (HEADER_PAIRS as u32).checked_add(x_count) else {
        return false;
    };
    let mut put = |pair: usize, words: [u32; 2]| {
        let at = pair * PAIR_BYTES as usize;
        let mut bytes = [0u8; PAIR_BYTES as usize];
        bytes[..4].copy_from_slice(&words[0].to_le_bytes());
        bytes[4..].copy_from_slice(&words[1].to_le_bytes());
        dst.slice(at..at + PAIR_BYTES as usize)
            .copy_from_slice(&bytes);
    };
    let records = |axis: Option<&model::genomic::GenomicAxis>| {
        u32::try_from(axis.map_or(0, kept_records)).ok()
    };
    let (Some(x_records), Some(y_records)) = (records(axes[0]), records(axes[1])) else {
        return false;
    };
    let nan = f32::NAN.to_bits();
    put(0, [x_count, 1.0f32.to_bits()]);
    put(1, [y_count, nan]);
    put(2, [x_records, y_records]);
    // The kept records follow both axes' starts (#670).
    let mut record = y_base as usize + y_count as usize;
    for axis in axes.into_iter().flatten() {
        each_kept_record(axis, |segment, scale, start, end, drawn| {
            let pair = |v: f64| {
                let (hi, lo) = crate::data::split_f64_to_f32_pair(v);
                [hi.to_bits(), lo.to_bits()]
            };
            put(record, [segment, scale.to_bits()]);
            put(record + 1, pair(start));
            put(record + 2, pair(end));
            put(record + 3, pair(drawn + (end - start)));
            record += RECORD_PAIRS as usize;
        });
    }
    for (axis, base) in [(axes[0], HEADER_PAIRS as usize), (axes[1], y_base as usize)] {
        let Some(axis) = axis else {
            continue;
        };
        for index in 0..axis.segments.len() {
            put(base + index, [nan, nan]);
        }
        for drawn in axis.starts() {
            let (hi, lo) = crate::data::split_f64_to_f32_pair(drawn.start);
            put(base + drawn.index as usize, [hi.to_bits(), lo.to_bits()]);
        }
    }
    true
}

/// A panel's start table and its group 0 (#645): the table buffer, the
/// bind group with the panel's transform beside it, and the axes it was
/// written from.
///
/// `source` holds the configuration's own segment, order and gap values
/// (the `Arc`s are shared, not copied): a later configuration whose tables
/// are the same allocations with the same gap is the table already written
/// ("shared storage" in "Identity and staleness checks",
/// `ARCHITECTURE.md`). Any other edit writes the table again.
pub struct GenomicStarts {
    buffer: crate::gpu_memory::TrackedBuffer,
    pub(crate) bind_group: wgpu::BindGroup,
    source: [Option<model::genomic::GenomicAxis>; 2],
    /// The issued number of the table's last write ("Identity and
    /// staleness checks", `ARCHITECTURE.md`): a dashed genomic line's arc
    /// scan was measured through the table with this stamp, so its cached
    /// result outlives no rewrite.
    stamp: u64,
}

/// A process-wide issued number for a start table write: never reused,
/// `CounterExhausted` instead of wrapping.
fn issue_starts_stamp() -> crate::Result<u64> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.try_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |current| current.checked_add(1),
    )
    .map(|previous| previous + 1)
    .map_err(|_| crate::FiggyError::CounterExhausted {
        counter: "genomic start table stamp",
    })
}

/// Whether two axes are the same tables: shared segment, order and row
/// storage and the same gap fraction.
fn same_axis(
    a: Option<&model::genomic::GenomicAxis>,
    b: Option<&model::genomic::GenomicAxis>,
) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            std::sync::Arc::ptr_eq(&a.segments, &b.segments)
                && match (&a.order, &b.order) {
                    (None, None) => true,
                    (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                    _ => false,
                }
                && a.gap_fraction.to_bits() == b.gap_fraction.to_bits()
                // Stacked rows (#668): each row starts again at 0.
                && match (&a.rows, &b.rows) {
                    (None, None) => true,
                    (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                    _ => false,
                }
                // Filled rows (#668) stretch each row's segments.
                && a.row_scale == b.row_scale
                // A compressed display (#670): the kept intervals' shared
                // storage and the squeezed fraction.
                && match (&a.compress, &b.compress) {
                    (None, None) => true,
                    (Some(a), Some(b)) => {
                        std::sync::Arc::ptr_eq(&a.keep, &b.keep)
                            && a.squeezed_fraction.to_bits() == b.squeezed_fraction.to_bits()
                    }
                    _ => false,
                }
        }
        _ => false,
    }
}

/// A start table of `axes`, written directly into the buffer's mapped
/// memory and charged to `ledger`.
pub fn create_starts_table(
    device: &wgpu::Device,
    ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
    axes: [Option<&model::genomic::GenomicAxis>; 2],
) -> crate::Result<crate::gpu_memory::TrackedBuffer> {
    let bytes = starts_table_bytes(axes).ok_or(crate::FiggyError::internal(
        "a genomic start table past the address space",
    ))?;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("figgy genomic starts"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: true,
    });
    let written = match buffer.slice(..).get_mapped_range_mut() {
        Ok(mut mapped) => write_starts(axes, &mut mapped.slice(..)),
        Err(_) => false,
    };
    buffer.unmap();
    if !written {
        return Err(crate::FiggyError::internal(
            "the genomic start table layout",
        ));
    }
    Ok(crate::gpu_memory::TrackedBuffer::new(
        ledger,
        crate::gpu_memory::GpuResourceKind::Uniform,
        buffer,
    ))
}

impl GenomicStarts {
    /// Bring `slot` to `config`'s genomic axes: drop it when the panel has
    /// none, keep it when the axes are the tables it holds, write the
    /// table in place when only the values changed at the same size, and
    /// create a mapped buffer written directly otherwise. `transform` is
    /// the panel's transform uniform, bound beside the table.
    pub fn refresh(
        slot: &mut Option<Self>,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
        transform: &wgpu::Buffer,
        config: &Config,
    ) -> crate::Result<()> {
        let Some(axes) = genomic_axes(config) else {
            *slot = None;
            return Ok(());
        };
        if let Some(held) = slot.as_ref()
            && same_axis(held.source[0].as_ref(), axes[0])
            && same_axis(held.source[1].as_ref(), axes[1])
        {
            return Ok(());
        }
        let bytes = starts_table_bytes(axes).ok_or(crate::FiggyError::internal(
            "a genomic start table past the address space",
        ))?;
        let source = [axes[0].cloned(), axes[1].cloned()];
        if let Some(held) = slot.as_mut()
            && held.buffer.size() == bytes
            && let Some(size) = wgpu::BufferSize::new(bytes)
            && let Some(mut view) = queue.write_buffer_with(&held.buffer, 0, size)
        {
            if !write_starts(axes, &mut view.slice(..)) {
                return Err(crate::FiggyError::internal(
                    "the genomic start table layout",
                ));
            }
            held.source = source;
            held.stamp = issue_starts_stamp()?;
            return Ok(());
        }
        let buffer = create_starts_table(device, ledger, axes)?;
        let layout = create_genomic_transform_bind_group_layout(device);
        let bind_group = create_genomic_transform_bind_group(device, &layout, transform, &buffer);
        *slot = Some(Self {
            buffer,
            bind_group,
            source,
            stamp: issue_starts_stamp()?,
        });
        Ok(())
    }

    /// The table buffer, bound beside a `Panels` piece's transform.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// The issued number of the table's last write.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// Whether this table was written from `config`'s genomic axes.
    pub fn matches(&self, config: &Config) -> bool {
        genomic_axes(config).is_some_and(|axes| {
            same_axis(self.source[0].as_ref(), axes[0])
                && same_axis(self.source[1].as_ref(), axes[1])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::genomic::{GenomicAxis, GenomicSegment};

    #[test]
    fn the_table_holds_the_header_and_each_start_by_index() {
        let x = GenomicAxis::new(vec![
            GenomicSegment::new("a", 10.0),
            GenomicSegment::new("b", 20.0),
            GenomicSegment::new("c", 30.0),
        ])
        .with_order(Some(vec![2, 0].into()));
        let axes = [Some(&x), None];
        let bytes = starts_table_bytes(axes).unwrap();
        assert_eq!(bytes, (3 + 3) * 8);
        let mut table = vec![0u8; bytes as usize];
        assert!(write_starts(
            axes,
            &mut wgpu::WriteOnly::from_mut(&mut table[..])
        ));
        let word = |i: usize| u32::from_le_bytes(table[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!([word(0), word(1), word(2)], [3, 1.0f32.to_bits(), 0]);
        assert!(f32::from_bits(word(3)).is_nan());
        assert_eq!([word(4), word(5)], [0, 0], "no kept records");
        // a starts after c (30 long, no gap); b is hidden; c starts at 0.
        assert_eq!(f32::from_bits(word(6)), 30.0);
        assert!(f32::from_bits(word(8)).is_nan());
        assert_eq!(f32::from_bits(word(10)), 0.0);
        assert!(!write_starts(
            axes,
            &mut wgpu::WriteOnly::from_mut(&mut table[..8])
        ));
    }
}
