//! The hexagonal lattice check (#134, #692): whether a hexagonal grid's
//! coordinate columns are uniform, checked on the GPU when the grid is
//! prepared instead of in every column upload.
//!
//! One dispatch of `hex_lattice_check.wgsl` reads the two coordinate
//! columns in the pool through the first four words of the field's params
//! uniform (their lane bases and lengths), gathers the verdict and the
//! first two values of each column into a small result buffer, and a copy
//! writes the verdict into the params' `image[1]`, which the hexagonal
//! fill, pick and outline read before the grid draws: a non-uniform lattice
//! paints and picks nothing. The result is also read back without
//! blocking, so the prepare reports a non-uniform lattice as
//! [`crate::RenderWarning::HexagonalCoordinatesNotUniform`] once the map
//! completes. The check runs when the field's group is built, which its
//! signature decides; the coordinate columns' allocation epochs are part of
//! that signature, so a replaced column is checked again and a steady frame
//! checks nothing.

use crate::gpu_readback::GpuReadback;

/// The workgroup width of `hex_lattice_check.wgsl`.
const WG: u64 = 64;

/// The label of the check's compute pipeline.
pub(crate) const HEX_LATTICE_LABEL: &str = "figgy hex lattice check pipeline";

/// The check's module (`hex_lattice_check.wgsl`).
pub(crate) const HEX_LATTICE_SHADER: crate::shader_assembly::Assembled = crate::shader_assembly::assembled!(
    "data_render/common/column_lanes.wgsl",
    "data_render/common/hex_lattice_check.wgsl",
);

/// The result's words: the verdict and the `(hi, lo)` lanes of x[0], x[1],
/// y[0] and y[1].
const RESULT_WORDS: u64 = 9;
const RESULT_BYTES: u64 = RESULT_WORDS * 4;

/// The byte offset of `FieldParamsGpu::image[1]`, which receives the verdict.
const VERDICT_OFFSET: u64 = std::mem::offset_of!(super::FieldParamsGpu, image) as u64 + 4;

/// The byte size of the params prefix the check binds: the coordinate
/// columns' lane bases and lengths.
const LATTICE_BYTES: u64 = 16;

// The check binds the params' first four words as its `Lattice`.
const _: () = assert!(std::mem::offset_of!(super::FieldParamsGpu, x_base) == 0);
const _: () = assert!(std::mem::offset_of!(super::FieldParamsGpu, y_base) == 4);
const _: () = assert!(std::mem::offset_of!(super::FieldParamsGpu, x_len) == 8);
const _: () = assert!(std::mem::offset_of!(super::FieldParamsGpu, y_len) == 12);

/// The check's pipeline, created by the first hexagonal grid a renderer
/// prepares and kept for the next ones.
pub(crate) struct HexLatticePipeline {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl HexLatticePipeline {
    pub(crate) fn new(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
    ) -> crate::Result<Self> {
        crate::renderer::gpu_checked(device, "hex lattice check pipeline", || {
            let module = crate::gpu_compile::shader_module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("figgy hex lattice check shader"),
                    source: wgpu::ShaderSource::Wgsl(HEX_LATTICE_SHADER.source().into()),
                },
            );
            let pipeline = crate::gpu_compile::compute_pipeline(
                device,
                cache,
                &wgpu::ComputePipelineDescriptor {
                    label: Some(HEX_LATTICE_LABEL),
                    layout: None,
                    module: &module,
                    entry_point: Some("check_lattice"),
                    compilation_options: Default::default(),
                    cache: None,
                },
            );
            let layout = pipeline.get_bind_group_layout(0);
            Self { layout, pipeline }
        })
    }

    /// Check the lattice of the field whose params are `params` (`x_len`
    /// and `y_len` as written there) and submit the pass: the verdict lands
    /// in the params' `image[1]` before any later submission reads them, and
    /// the returned check reads the result back without blocking.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn check(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        health: &crate::renderer::DeviceHealth,
        ledger: &std::sync::Arc<crate::gpu_memory::GpuLedger>,
        pool: &wgpu::Buffer,
        params: &wgpu::Buffer,
        (x_len, y_len): (u32, u32),
    ) -> crate::Result<HexLatticeCheck> {
        let tally = crate::gpu_memory::ChargeTally::new();
        let result = crate::gpu_memory::charged_buffer(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some("figgy hex lattice result"),
                size: RESULT_BYTES,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
        )?;
        let readback = crate::gpu_memory::charged_buffer(
            &tally,
            device,
            &wgpu::BufferDescriptor {
                label: Some("figgy hex lattice readback"),
                size: RESULT_BYTES,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
        )?;
        let charge = crate::gpu_memory::shared_charge(
            tally,
            ledger,
            crate::gpu_memory::GpuResourceKind::FieldTable,
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figgy hex lattice check bg"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: pool.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: params,
                        offset: 0,
                        size: std::num::NonZeroU64::new(LATTICE_BYTES),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: result.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("figgy hex lattice check"),
        });
        encoder.clear_buffer(&result, 0, None);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("figgy hex lattice check"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            let (grid_x, grid_y) = grid(
                u64::from(x_len) + u64::from(y_len),
                device.limits().max_compute_workgroups_per_dimension,
            );
            pass.dispatch_workgroups(grid_x, grid_y, 1);
        }
        encoder.copy_buffer_to_buffer(&result, 0, params, VERDICT_OFFSET, 4);
        encoder.copy_buffer_to_buffer(&result, 0, &readback, 0, RESULT_BYTES);
        queue.submit([encoder.finish()]);
        let readback = GpuReadback::map(device, health, &readback, None);
        Ok(HexLatticeCheck {
            readback: Some(readback),
            verdict: None,
            _charge: charge,
        })
    }
}

/// A 2D grid of 64-wide workgroups for `count` invocations, at least one
/// workgroup and within `max_dim` on each side; the shader strides over
/// whatever the grid does not cover, so no count is refused.
fn grid(count: u64, max_dim: u32) -> (u32, u32) {
    let max_dim = u64::from(max_dim.max(1));
    let groups = count.div_ceil(WG).max(1);
    let x = groups.min(max_dim);
    let y = groups.div_ceil(x).min(max_dim);
    (x as u32, y as u32)
}

/// What the check found: whether each coordinate column is uniform, and
/// its step `v[1] − v[0]` in f64 (0 where the column has fewer than two
/// values).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HexLatticeVerdict {
    pub(crate) x_uniform: bool,
    pub(crate) y_uniform: bool,
    pub(crate) x_step: f64,
    pub(crate) y_step: f64,
}

impl HexLatticeVerdict {
    fn decode(bytes: &[u8]) -> Self {
        let word =
            |k: usize| u32::from_le_bytes(bytes[k * 4..k * 4 + 4].try_into().unwrap_or([0; 4]));
        let value =
            |k: usize| f64::from(f32::from_bits(word(k))) + f64::from(f32::from_bits(word(k + 1)));
        let bad = word(0);
        Self {
            x_uniform: bad & 1 == 0,
            y_uniform: bad & 2 == 0,
            x_step: value(3) - value(1),
            y_step: value(7) - value(5),
        }
    }
}

/// One grid's check: its readback until the map completes, then the
/// verdict.
pub(crate) struct HexLatticeCheck {
    readback: Option<GpuReadback>,
    verdict: Option<HexLatticeVerdict>,
    _charge: crate::gpu_memory::SharedCharge,
}

impl HexLatticeCheck {
    /// The verdict once the result has been read back; `None` while the map
    /// is pending or when it failed (a lost device reports itself
    /// elsewhere).
    pub(crate) fn verdict(&mut self) -> Option<HexLatticeVerdict> {
        if self.verdict.is_none()
            && let Some(readback) = self.readback.as_mut()
        {
            match readback.poll_ready() {
                Ok(true) => {
                    self.verdict = readback.finish(HexLatticeVerdict::decode).ok();
                    self.readback = None;
                }
                Ok(false) => {}
                Err(_) => self.readback = None,
            }
        }
        self.verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_covers_any_count_within_the_device_limit() {
        assert_eq!(grid(0, 65_535), (1, 1));
        assert_eq!(grid(64, 65_535), (1, 1));
        assert_eq!(grid(65, 65_535), (2, 1));
        assert_eq!(grid(64 * 70_000, 65_535), (65_535, 2));
        // Past the grid, the invocations stride; the grid stays in bounds.
        assert_eq!(grid(u64::MAX / 2, 8), (8, 8));
    }

    #[test]
    fn the_verdict_decodes_the_bits_and_the_steps() {
        let mut bytes = vec![0u8; RESULT_BYTES as usize];
        let put = |bytes: &mut [u8], k: usize, v: u32| {
            bytes[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        };
        put(&mut bytes, 0, 2);
        let (x0, x1, y0, y1) = (1.0e6f64, 1.0e6 + 0.25, -3.0f64, -4.5f64);
        for (k, v) in [(1, x0), (3, x1), (5, y0), (7, y1)] {
            let (hi, lo) = crate::data::split_f64_to_f32_pair(v);
            put(&mut bytes, k, hi.to_bits());
            put(&mut bytes, k + 1, lo.to_bits());
        }
        let verdict = HexLatticeVerdict::decode(&bytes);
        assert!(verdict.x_uniform);
        assert!(!verdict.y_uniform);
        assert_eq!(verdict.x_step, 0.25);
        assert_eq!(verdict.y_step, -1.5);
    }
}
