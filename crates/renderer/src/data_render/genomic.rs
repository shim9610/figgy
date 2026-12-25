//! Genomic coordinate axes on the GPU (#645): the start table beside the
//! transform and the layout of a genomic pipeline's group 0.
//!
//! The table is the one copy of the drawn segment starts (CLAUDE.md
//! rule 2): written straight into mapped memory from the configuration
//! ([`model::genomic::GenomicAxis::starts`]) when a panel's genomic axes
//! change, read by the genomic entries (`common/genomic.wgsl`, whose header
//! comment is the layout), and never kept on the CPU.

use crate::config::Config;

/// Header pairs before the x axis' starts: `[x count, y base]` and
/// `[y count, NaN]`, the NaN a row past the table reads (a browser refuses
/// a NaN constant in WGSL).
const HEADER_PAIRS: u64 = 2;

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

/// The byte size of the start table of `axes`: the header and one pair per
/// segment of each table. `None` past the address space.
pub fn starts_table_bytes(axes: [Option<&model::genomic::GenomicAxis>; 2]) -> Option<u64> {
    let pairs = axes
        .iter()
        .map(|axis| axis.map_or(0, |axis| axis.segments.len() as u64))
        .try_fold(HEADER_PAIRS, u64::checked_add)?;
    pairs.checked_mul(PAIR_BYTES)
}

/// Write the start table of `axes` into `dst`, the mapped table of
/// [`starts_table_bytes`] bytes, as `common/genomic.wgsl` reads it: the
/// header, then each table by segment index, a hidden segment as NaN.
/// `false` when `dst` is not that size or a count does not fit a `u32`.
pub fn write_starts(axes: [Option<&model::genomic::GenomicAxis>; 2], dst: &mut [u8]) -> bool {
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
        dst[at..at + 4].copy_from_slice(&words[0].to_le_bytes());
        dst[at + 4..at + 8].copy_from_slice(&words[1].to_le_bytes());
    };
    let nan = f32::NAN.to_bits();
    put(0, [x_count, y_base]);
    put(1, [y_count, nan]);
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
        assert_eq!(bytes, (2 + 3) * 8);
        let mut table = vec![0u8; bytes as usize];
        assert!(write_starts(axes, &mut table));
        let word = |i: usize| u32::from_le_bytes(table[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!([word(0), word(1), word(2)], [3, 5, 0]);
        assert!(f32::from_bits(word(3)).is_nan());
        // a starts after c (30 long, no gap); b is hidden; c starts at 0.
        assert_eq!(f32::from_bits(word(4)), 30.0);
        assert!(f32::from_bits(word(6)).is_nan());
        assert_eq!(f32::from_bits(word(8)), 0.0);
        assert!(!write_starts(axes, &mut table[..8]));
    }
}
