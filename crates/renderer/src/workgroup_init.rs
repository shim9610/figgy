//! Windows DX12 workgroup initialization workaround.
//!
//! Naga's aggregate array zero becomes hundreds of static DXIL stores. WARP
//! spends seconds analyzing that block on first dispatch. These specific
//! shaders instead zero one element per invocation and synchronize before any
//! computation. Other shaders and backends retain wgpu's automatic zeroing.

pub(super) const EXPLICIT_ZERO: &str = "FIGGY_EXPLICIT_WORKGROUP_ZERO";

/// Every compute entry compiled with [`compilation_options`]: the shader
/// benchmark refuses explicit zeroing for any other entry, and
/// `every_workgroup_entry_initializes_before_computation` fails for a
/// workgroup-memory entry missing from it, so a new one is listed here on
/// every backend, not only where DX12 takes the explicit path.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) const EXPLICIT_ZERO_ENTRIES: &[&str] = &[
    "reduce_values",
    "reduce_states",
    "pick_exact_candidates",
    "pick_reduce_candidates",
    "pick_nearest_points",
    "pick_select_region",
    "pick_histogram_bin",
    "pick_category_bar",
    "pick_box_plot",
    "pick_range_bar",
    "pick_range_bar_polar",
    "pick_category_bar_errors",
    "pick_range_bar_errors",
    "pick_range_links",
    "pick_ribbon",
    "pick_violin",
    "pick_value_labels_bars",
    "pick_value_labels_boxes",
    "pick_value_labels_radar",
    "pick_value_labels_range",
    "pick_value_labels_flow",
    "pick_parallel",
    "pick_tri_mesh",
    "pick_reduce_data",
    "pick_reduce_parallel",
    "pick_reduce_tri_mesh",
    "pick_polygon",
    "pick_polygon_indexed",
    "pick_reduce_polygon",
    "pick_fish",
    "pick_reduce_fish",
    "pick_tree",
    "pick_reduce_tree",
    "pick_tile_matrix",
    "pick_reduce_tile_matrix",
    "pick_vector_edge",
    "pick_reduce_vector_edge",
    "scan_block",
    "ring_scan_block",
];

fn explicit_options() -> wgpu::PipelineCompilationOptions<'static> {
    wgpu::PipelineCompilationOptions {
        constants: &[(EXPLICIT_ZERO, 1.0)],
        zero_initialize_workgroup_memory: false,
    }
}

/// Only use with entries that call `figgy_zero_workgroup` before computation.
pub(crate) fn compilation_options(
    device: &wgpu::Device,
) -> wgpu::PipelineCompilationOptions<'static> {
    if cfg!(target_os = "windows") && device.adapter_info().backend == wgpu::Backend::Dx12 {
        explicit_options()
    } else {
        wgpu::PipelineCompilationOptions::default()
    }
}

/// [`compilation_options`] with `GENOMIC_COMPRESSED` on when `compressed`:
/// a pick kernel or dash scan on a compressed genomic axis (#670,
/// `common/genomic.wgsl`).
#[cfg_attr(not(feature = "genomic"), allow(dead_code))]
pub(crate) fn genomic_compilation_options(
    device: &wgpu::Device,
    compressed: bool,
) -> wgpu::PipelineCompilationOptions<'static> {
    const COMPRESSED: &[(&str, f64)] = &[("GENOMIC_COMPRESSED", 1.0)];
    const COMPRESSED_EXPLICIT: &[(&str, f64)] =
        &[("GENOMIC_COMPRESSED", 1.0), (EXPLICIT_ZERO, 1.0)];
    let options = compilation_options(device);
    if !compressed {
        return options;
    }
    wgpu::PipelineCompilationOptions {
        constants: if options.constants.is_empty() {
            COMPRESSED
        } else {
            COMPRESSED_EXPLICIT
        },
        ..options
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    struct Case {
        source: crate::shader_assembly::Assembled,
        array: &'static str,
        width: u32,
        poison: &'static str,
        bits: &'static str,
    }

    const CASES: &[Case] = &[
        Case {
            source: crate::gpu_extent::ERRORBAR_FIT_SHADER,
            array: "shared_states",
            width: 64,
            poison: "SeriesState(AxisState(vec2<f32>(1.0), vec2<f32>(2.0), vec2<f32>(3.0)), AxisState(vec2<f32>(4.0), vec2<f32>(5.0), vec2<f32>(6.0)))",
            bits: "bitcast<u32>(v.x.minimum.x) | bitcast<u32>(v.x.minimum.y) | bitcast<u32>(v.x.maximum.x) | bitcast<u32>(v.x.maximum.y) | bitcast<u32>(v.x.minimum_positive.x) | bitcast<u32>(v.x.minimum_positive.y) | bitcast<u32>(v.y.minimum.x) | bitcast<u32>(v.y.minimum.y) | bitcast<u32>(v.y.maximum.x) | bitcast<u32>(v.y.maximum.y) | bitcast<u32>(v.y.minimum_positive.x) | bitcast<u32>(v.y.minimum_positive.y)",
        },
        Case {
            source: crate::gpu_pick::PickShader::MarkerLine.assembled(),
            array: "pick_shared_candidates",
            width: 64,
            poison: "PickCandidate(1u, 2u, 3u, 4u, 5u, 6.0, 7.0, 8u)",
            bits: "v.valid | v.series_order | v.point_index | v.primitive_kind | v.primitive_index | bitcast<u32>(v.distance_sq) | bitcast<u32>(v.distance_px) | v._pad",
        },
        Case {
            source: crate::data_render::BAR_SHADER,
            array: "data_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        Case {
            source: crate::data_render::line_arc::LINE_ARC_SHADER,
            array: "scan_shared",
            width: 256,
            poison: "vec2<u32>(23u, 24u)",
            bits: "v.x | v.y",
        },
        // The parallel coordinates pick (#141), in the line module.
        Case {
            source: crate::data_render::LINE_SHADER,
            array: "parallel_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        // The triangle mesh pick (#210), in the mesh module.
        Case {
            source: crate::data_render::tri_mesh::TRI_MESH_SHADER,
            array: "mesh_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        // The polygon pick (#650), in the polygon module.
        Case {
            source: crate::data_render::polygon::POLYGON_SHADER,
            array: "polygon_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        // The fish pick (#674), in the fish module.
        #[cfg(feature = "hierarchy")]
        Case {
            source: crate::data_render::polygon::FISH_SHADER_BY_SET.mercator,
            array: "polygon_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        // The tree pick (#646), in the tree module.
        #[cfg(feature = "hierarchy")]
        Case {
            source: crate::data_render::TREE_SHADER_BY_SET.mercator,
            array: "tree_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        // The edge pick (#669), in the vector edges module.
        #[cfg(feature = "network")]
        Case {
            source: crate::data_render::vector::VECTOR_EDGES_SHADER,
            array: "edge_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        // The tile matrix pick (#648), in the tile matrix module.
        #[cfg(feature = "tile_matrix")]
        Case {
            source: crate::data_render::tile_matrix::TILE_MATRIX_SHADER,
            array: "tile_pick_shared",
            width: 64,
            poison: "DataPickCandidate(1u, 2u, 3u, 4u, 5u, 6u, 7.0, 8u)",
            bits: "v.valid | v.paint_order | v.kind | v.index0 | v.index1 | v.index2 | bitcast<u32>(v.distance_px) | v.primitive_order",
        },
        // The ternary ring-start scan (#49).
        Case {
            source: crate::data_render::ternary_region::TERNARY_REGION_SHADER,
            array: "ring_shared",
            width: 256,
            poison: "23u",
            bits: "v",
        },
    ];

    /// Compute entries that use workgroup memory and are compiled with
    /// wgpu's own zeroing (`PipelineCompilationOptions::default()`), on
    /// every backend. Every other workgroup entry is in
    /// [`EXPLICIT_ZERO_ENTRIES`].
    const DEFAULT_ZERO_ENTRIES: &[&str] = &[];

    /// Every compute entry of every assembled module
    /// ([`crate::shader_assembly::every_assembly`]) that touches workgroup
    /// memory is classified: an explicit-zero entry calls
    /// `figgy_zero_workgroup` before any other effect, and an entry left to
    /// wgpu's zeroing is listed as such. The walk finds a new module or
    /// entry by itself, so a pick kernel added without its zeroing fails on
    /// every backend, not only where DX12 takes the explicit path. Every
    /// listed entry exists, so the lists cannot go stale.
    #[test]
    fn every_workgroup_entry_initializes_before_computation() {
        use wgpu::naga::{
            AddressSpace, Statement,
            valid::{Capabilities, ValidationFlags, Validator},
        };
        let mut seen: Vec<String> = Vec::new();
        for (name, assembled) in crate::shader_assembly::every_assembly() {
            let module = wgpu::naga::front::wgsl::parse_str(&assembled.source())
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let info = Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let init = module
                .functions
                .iter()
                .find(|(_, f)| f.name.as_deref() == Some("figgy_zero_workgroup"))
                .map(|(handle, _)| handle);
            for (i, entry) in module.entry_points.iter().enumerate() {
                if !module.global_variables.iter().any(|(h, v)| {
                    v.space == AddressSpace::WorkGroup && !info.get_entry_point(i)[h].is_empty()
                }) {
                    continue;
                }
                seen.push(entry.name.clone());
                if DEFAULT_ZERO_ENTRIES.contains(&entry.name.as_str()) {
                    continue;
                }
                assert!(
                    EXPLICIT_ZERO_ENTRIES.contains(&entry.name.as_str()),
                    "{name}: {} uses workgroup memory but is in neither \
                     EXPLICIT_ZERO_ENTRIES nor DEFAULT_ZERO_ENTRIES",
                    entry.name
                );
                let init = init.unwrap_or_else(|| {
                    panic!("{name}: {} has no figgy_zero_workgroup", entry.name)
                });
                // Argument expressions can precede the call; no memory effect,
                // branch, return or other function may precede initialization.
                let first_effect = entry
                    .function
                    .body
                    .iter()
                    .find(|s| !matches!(s, Statement::Emit(_)));
                assert!(
                    matches!(first_effect, Some(Statement::Call { function, .. }) if *function == init),
                    "{name}: {} starts before initialization",
                    entry.name
                );
            }
        }
        // A build without a series kind assembles none of its modules, so
        // the lists are checked against the build with every kind (the
        // default).
        let every_kind = cfg!(all(
            feature = "bar",
            feature = "field",
            feature = "radial",
            feature = "three_d",
            feature = "molecule",
            feature = "vector",
            feature = "errorbar",
            feature = "parallel",
            feature = "ternary",
            feature = "streaming",
            feature = "genomic",
            feature = "hierarchy",
            feature = "tile_matrix",
            feature = "tracks",
            feature = "polygon",
            feature = "ribbon",
            feature = "network",
            feature = "sequence",
        ));
        for listed in EXPLICIT_ZERO_ENTRIES
            .iter()
            .chain(DEFAULT_ZERO_ENTRIES)
            .filter(|_| every_kind)
        {
            assert!(
                seen.iter().any(|name| name == listed),
                "{listed} is listed but no assembled module declares it with workgroup memory"
            );
        }
    }

    #[test]
    fn explicit_workgroup_zero_clears_every_field_and_synchronizes() {
        let (device, queue) = crate::data_render::shared_device().expect("required adapter");
        let selected = compilation_options(&device);
        assert_eq!(
            !selected.zero_initialize_workgroup_memory,
            cfg!(target_os = "windows") && device.adapter_info().backend == wgpu::Backend::Dx12
        );
        for case in CASES {
            // A module of a feature this build leaves out (#620).
            if case.source.fragments.is_empty() {
                continue;
            }
            let source = format!(
                r#"{}
@group(0) @binding(15) var<storage, read_write> figgy_zero_result: array<u32>;
@compute @workgroup_size({width})
fn figgy_zero_oracle(@builtin(local_invocation_index) lane: u32,
                     @builtin(workgroup_id) group: vec3<u32>) {{
    {array}[lane] = {poison};
    workgroupBarrier();
    figgy_zero_workgroup(lane);
    let v = {array}[(lane + 17u) % {width}u];
    figgy_zero_result[group.x * {width}u + lane] = {bits};
}}
"#,
                case.source.source(),
                width = case.width,
                array = case.array,
                poison = case.poison,
                bits = case.bits
            );
            let started = Instant::now();
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("explicit workgroup zero oracle"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("explicit workgroup zero oracle"),
                layout: None,
                module: &shader,
                entry_point: Some("figgy_zero_oracle"),
                compilation_options: explicit_options(),
                cache: None,
            });
            let size = u64::from(case.width) * 4 * 4;
            let output = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let readback = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 15,
                    resource: output.as_entire_binding(),
                }],
            });
            for repetition in 0..4 {
                queue.write_buffer(&output, 0, &vec![0xa5; size as usize]);
                let mut encoder = device.create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, &bind, &[]);
                    pass.dispatch_workgroups(4, 1, 1);
                }
                encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
                queue.submit([encoder.finish()]);
                let (tx, rx) = std::sync::mpsc::channel();
                readback
                    .slice(..)
                    .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
                device
                    .poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(Duration::from_secs(10)),
                    })
                    .unwrap();
                rx.recv().unwrap().unwrap();
                if repetition == 0 {
                    let elapsed = started.elapsed();
                    eprintln!(
                        "explicit zero {}: creation + first completion {elapsed:?}",
                        case.array
                    );
                    if device.adapter_info().backend == wgpu::Backend::Dx12 {
                        assert!(
                            elapsed < Duration::from_secs(5),
                            "{} first-use initialization stalled: {elapsed:?}",
                            case.array
                        );
                    }
                }
                {
                    let bytes = readback.slice(..).get_mapped_range().unwrap();
                    let words: &[u32] = bytemuck::cast_slice(&bytes);
                    assert!(
                        words.iter().all(|&v| v == 0),
                        "{} repetition={repetition}: zeroing or visibility failed",
                        case.array
                    );
                }
                readback.unmap();
            }
        }
    }
}
