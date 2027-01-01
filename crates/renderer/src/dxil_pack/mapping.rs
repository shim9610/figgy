//! HLSL for a recorded stage, generated as wgpu-hal 30.0.1's DX12 backend
//! generates it (#975).
//!
//! [`options`] is a copy of the register assignment in wgpu-hal's
//! `Device::create_pipeline_layout` (`src/dx12/device.rs`), and [`hlsl`] of
//! its `load_shader`. wgpu-hal keeps both private, and a precompiled shader
//! must use exactly the registers the root signature expects, so the copy is
//! pinned: the `dxil-pack` feature depends on `wgpu-hal = "=30.0.1"` and
//! `naga = "=30.0.1"`, and the Windows CI job compares this HLSL, byte for
//! byte, with the HLSL wgpu-hal logs for every captured stage. Raise
//! [`super::format::MAPPING_REVISION`] whenever this file changes what it
//! writes.

use super::{Layout, Stage, StageKind};
use naga::back::hlsl;
use std::num::NonZeroU32;

/// The shader model packs are compiled for: every DX12 device with DXIL
/// support runs it.
pub(crate) const SHADER_MODEL: hlsl::ShaderModel = hlsl::ShaderModel::V6_0;

/// A WGSL source parsed and validated as wgpu-core does, or `None` when
/// naga refuses it (such a module never reaches a pipeline).
pub(super) fn parse(source: &str) -> Option<(naga::Module, naga::valid::ModuleInfo)> {
    let module = naga::front::wgsl::parse_str(source).ok()?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .ok()?;
    Some((module, info))
}

/// What a range type of wgpu-hal's `conv::map_binding_type` is.
#[derive(Clone, Copy, PartialEq)]
enum Range {
    Cbv,
    Srv,
    Uav,
    Sampler,
}

fn range(ty: &wgpu::BindingType) -> Option<Range> {
    use wgpu::BindingType as Bt;
    Some(match *ty {
        Bt::Sampler(_) => Range::Sampler,
        Bt::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            ..
        } => Range::Cbv,
        Bt::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            ..
        }
        | Bt::Texture { .. }
        | Bt::AccelerationStructure { .. } => Range::Srv,
        Bt::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            ..
        }
        | Bt::StorageTexture { .. } => Range::Uav,
        // External textures take four bindings; figgy uses none, and a
        // stage that did is not packed.
        _ => return None,
    })
}

/// The naga HLSL options wgpu-hal builds for `layout`, or `None` for a
/// binding type the copy does not cover.
pub(super) fn options(
    layout: &Layout,
    zero_initialize_workgroup_memory: bool,
) -> Option<hlsl::Options> {
    let mut binding_map = hlsl::BindingMap::default();
    let mut sampler_buffer_binding_map = hlsl::SamplerIndexBufferBindingMap::default();
    let mut dynamic_storage_buffer_offsets_targets =
        hlsl::DynamicStorageBufferOffsetsTargets::default();
    let mut bind_cbv = hlsl::BindTarget::default();
    let mut bind_srv = hlsl::BindTarget::default();
    let mut bind_uav = hlsl::BindTarget::default();
    let mut immediates_target = None;

    if layout.immediate_size != 0 {
        immediates_target = Some(bind_cbv);
        bind_cbv.register += 1;
        bind_cbv.space += 1;
    }

    for (index, group) in layout.groups.iter().enumerate() {
        let Some(entries) = group else {
            continue;
        };
        let group_index = index as u32;
        let at = |binding| naga::ResourceBinding {
            group: group_index,
            binding,
        };
        let mut dynamic_storage_buffers = 0;

        // SRV/CBV/UAV descriptor table.
        for entry in entries {
            let count = entry.count.map_or(1, NonZeroU32::get);
            let has_dynamic_offset = match entry.ty {
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    ..
                } => continue,
                wgpu::BindingType::Buffer {
                    has_dynamic_offset, ..
                } => has_dynamic_offset,
                _ => false,
            };
            let bt = match range(&entry.ty)? {
                Range::Cbv => &mut bind_cbv,
                Range::Srv => &mut bind_srv,
                Range::Uav => &mut bind_uav,
                Range::Sampler => continue,
            };
            let dynamic_storage_buffer_offsets_index = if has_dynamic_offset {
                dynamic_storage_buffers += 1;
                Some(dynamic_storage_buffers - 1)
            } else {
                None
            };
            binding_map.insert(
                at(entry.binding),
                hlsl::BindTarget {
                    binding_array_size: entry.count.map(NonZeroU32::get),
                    dynamic_storage_buffer_offsets_index,
                    ..*bt
                },
            );
            bt.register += count;
        }

        // Samplers: an index into the bind group's sampler index buffer.
        let mut sampler_index = 0;
        for entry in entries {
            if let wgpu::BindingType::Sampler(_) = entry.ty {
                binding_map.insert(
                    at(entry.binding),
                    hlsl::BindTarget {
                        space: 255,
                        register: sampler_index,
                        binding_array_size: None,
                        dynamic_storage_buffer_offsets_index: None,
                        restrict_indexing: false,
                    },
                );
                sampler_index += 1;
            }
        }
        if sampler_index != 0 {
            sampler_buffer_binding_map
                .insert(hlsl::SamplerIndexBufferKey { group: group_index }, bind_srv);
            bind_srv.register += 1;
        }

        // Root descriptors for dynamic uniform buffers.
        for entry in entries {
            if let wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                ..
            } = entry.ty
            {
                binding_map.insert(
                    at(entry.binding),
                    hlsl::BindTarget {
                        binding_array_size: entry.count.map(NonZeroU32::get),
                        restrict_indexing: true,
                        ..bind_cbv
                    },
                );
                bind_cbv.register += entry.count.map_or(1, NonZeroU32::get);
            }
        }

        // Root constants for the offsets of dynamic storage buffers.
        if dynamic_storage_buffers > 0 {
            dynamic_storage_buffer_offsets_targets.insert(
                group_index,
                hlsl::OffsetsBindTarget {
                    space: bind_cbv.space,
                    register: bind_cbv.register,
                    size: dynamic_storage_buffers,
                },
            );
            bind_cbv.register += 1;
        }
    }

    let sampler = |register| hlsl::BindTarget {
        space: 0,
        register,
        binding_array_size: None,
        dynamic_storage_buffer_offsets_index: None,
        restrict_indexing: false,
    };
    // wgpu-core sets FIRST_VERTEX_INSTANCE and NUM_WORK_GROUPS on every
    // DX12 pipeline layout, so the special constants always follow.
    let special_constants_binding = Some(bind_cbv);

    Some(hlsl::Options {
        shader_model: SHADER_MODEL,
        binding_map,
        fake_missing_bindings: false,
        special_constants_binding,
        immediates_target,
        dynamic_storage_buffer_offsets_targets,
        zero_initialize_workgroup_memory,
        // A module created with checks (`create_shader_module`), as every
        // figgy module is.
        restrict_indexing: true,
        sampler_heap_target: hlsl::SamplerHeapBindTargets {
            standard_samplers: sampler(0),
            comparison_samplers: sampler(2048),
        },
        sampler_buffer_binding_map,
        external_texture_binding_map: Default::default(),
        force_loop_bounding: true,
        // Only task shaders read it; figgy has none.
        task_dispatch_limits: None,
        mesh_shader_primitive_indices_clamp: true,
        ray_query_initialization_tracking: true,
    })
}

/// A stage's HLSL and the entry point name naga gave it.
pub(super) struct Hlsl {
    pub source: String,
    pub entry_point: String,
}

/// The HLSL wgpu-hal writes for `stage`, or `None` when naga refuses it.
pub(super) fn hlsl(
    module: &naga::Module,
    info: &naga::valid::ModuleInfo,
    stage: &Stage,
    fragment: Option<(&naga::Module, &str)>,
) -> Option<Hlsl> {
    let naga_stage = match stage.kind {
        StageKind::Vertex => naga::ShaderStage::Vertex,
        StageKind::Fragment => naga::ShaderStage::Fragment,
        StageKind::Compute => naga::ShaderStage::Compute,
    };
    let options = options(&stage.layout, stage.zero_initialize_workgroup_memory)?;
    let fragment = match fragment {
        Some((module, entry)) => Some(hlsl::FragmentEntryPoint::new(module, entry)?),
        None => None,
    };
    let mut constants = naga::back::PipelineConstants::default();
    for (name, value) in &stage.constants {
        constants.insert(name.clone(), *value);
    }
    let (module, info) = naga::back::pipeline_constants::process_overrides(
        module,
        info,
        Some((naga_stage, &stage.entry)),
        &constants,
    )
    .ok()?;
    let pipeline_options = hlsl::PipelineOptions {
        entry_point: Some((naga_stage, stage.entry.clone())),
    };
    let mut source = String::new();
    let mut reflection = hlsl::Writer::new(&mut source, &options, &pipeline_options)
        .write(&module, &info, fragment.as_ref())
        .ok()?;
    let entry_point = reflection.entry_point_names.pop()?.ok()?;
    Some(Hlsl {
        source,
        entry_point,
    })
}
