//! GPU data rendering via wgpu.
//!
//! wgpu owns the window surface; the CPU raster stack (tiny-skia + swash)
//! rasterises axes / titles / labels and uploads them as a texture. A single
//! render pass draws data primitives followed by the chrome texture overlay,
//! then presents.

use crate::color::Color;
use crate::config::Config;
use crate::data_config::ScatterShape;
use crate::layout::Rect;

use wgpu::util::DeviceExt;

mod surface;
pub use surface::*;
pub(crate) mod centre;

/// The modules the renderer's browser test compiles in the browser's own
/// WGSL compiler (#978), by name: every assembly and the stand-alone
/// modules a frame draws with, each as every device compiles it, and as an
/// Apple GPU compiles it, with the four-pass wrapper (`<name> (Apple)`).
/// Naga, which the native tests compile with, accepts what Tint and WebKit
/// refuse (a derivative or an implicit-LOD sample outside uniform control
/// flow), and no browser on a non-Apple machine compiles the wrapped
/// modules otherwise. Test support (`test-internals`).
#[cfg(feature = "test-internals")]
pub fn browser_check_modules() -> Vec<(String, String)> {
    let plain: Vec<(String, String)> = crate::shader_assembly::every_assembly()
        .into_iter()
        .map(|(name, assembled)| (name.to_owned(), assembled.source().to_string()))
        .chain(
            [
                (
                    "fullscreen_textured",
                    include_str!("fullscreen_textured.wgsl"),
                ),
                (
                    "four_pass",
                    include_str!("../renderer/frame/four_pass.wgsl"),
                ),
                ("ink_mask", include_str!("../renderer/frame/ink_mask.wgsl")),
                (
                    "offscreen",
                    include_str!("../renderer/frame/offscreen.wgsl"),
                ),
            ]
            .map(|(name, source)| (name.to_owned(), source.to_owned())),
        )
        .collect();
    let wrapped: Vec<(String, String)> = plain
        .iter()
        .map(|(name, source)| (format!("{name} (Apple)"), centre::centred(source)))
        .collect();
    plain.into_iter().chain(wrapped).collect()
}
mod textured;
pub use textured::*;
mod transform;
pub use transform::*;
#[cfg(feature = "genomic")]
mod genomic;
#[cfg(feature = "genomic")]
pub use genomic::*;
/// Without `genomic` no axis compresses (#670).
#[cfg(not(feature = "genomic"))]
pub(crate) fn genomic_compressed(_config: &model::Config) -> bool {
    false
}
mod style;
pub use style::*;
mod value_map;
pub use value_map::*;
mod selection;
pub(crate) use selection::*;
mod line;
pub use line::*;
mod tree;
pub use tree::*;
mod stylized;
pub use stylized::*;
mod scatter;
pub use scatter::*;
mod errorbar;
pub use errorbar::*;
mod bar;
pub use bar::*;
mod field;
pub(crate) mod hex_lattice;
pub use field::*;
pub mod cartoon;
mod contour;
pub mod lighting;
pub mod molecule;
pub mod polygon;
#[cfg(feature = "ribbon")]
pub(crate) mod ribbon;
pub mod surface_mesh;
pub mod ternary_region;
#[cfg(feature = "tile_matrix")]
pub(crate) mod tile_matrix;
pub mod tri_mesh;
pub use contour::*;
mod value_label;
#[cfg(test)]
pub(crate) mod value_label_oracle;
pub use value_label::*;
mod composite;
pub use composite::*;
// The panel draw in slot order lives with the compositor; the name stays
// here for the renderer's own tests.
#[cfg(feature = "test-internals")]
pub use crate::renderer::draw_chart_panel_columnar;
pub mod bar_envelope;
pub mod column_pool;
pub mod line_arc;
pub(crate) mod stream_field;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod stream_point_style_tests;
pub mod vector;
pub use column_pool::{
    AllocError, BOX_PLOT_RECORD, BatchSource, ColumnHandle, ColumnId, ColumnPool, DefragPolicy,
    FishSource, FlowSource, FlowStats, GpuAllocCtx, GrowthPolicy, MAX_RECORD_FIELDS, RaggedSource,
    RecordSchema, RecordSource, RowSetSource, TREE_ROOT, TreeSource, TriangleSource,
};
#[cfg(feature = "test-internals")]
pub use column_pool::{
    ColumnSlot, FishRef, FishStats, FreeRegion, RaggedRef, RaggedStats, RecordRef, RecordStats,
    RowSetRef, RowSetStats, TreeRef, TreeStats, TriangleRef, TriangleStats,
};
pub(crate) use column_pool::{
    ColumnStaging, ColumnStagingError, FlowId, RaggedId, RecordId, TreeId, TriangleId,
};

// Instance, adapter, surface, and device setup.

// Texture upload, samplers, bind groups, and pipelines for the chrome overlay.

// Transform uniform (data-space -> NDC), shared by scatter / line / errorbar.
// Vertex buffers carry data-space values directly; resize/zoom only updates
// this uniform, never the instance data.

// WGSL mirror size guards. Field order and size must remain byte-identical to
// every shader common block before either CPU structure changes.
const _: () = assert!(std::mem::size_of::<ScatterTransform>() == 320);

// Primitive style uniform — color and per-primitive options.
// Bind groups: group(0) = transform (shared), group(1) = style (per primitive).

// Columnar pipelines backed by ColumnPool.
//
// Every column is uploaded once into a ColumnPool buffer; charts draw by
// binding `pool.buffer().slice(handle.byte_range())` into vertex slots.
// Shaders take a single column per slot; lengths and offsets are decided by
// the caller via the slice and draw range.

// Procedural planet-atlas bakes run once per style-set creation; results are
// cached on the GPU and never recomputed per frame.

// Tests.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_gpu::BlockOn as _;

    #[test]
    fn contour_lookup_uses_finite_prefixes_numeric_indices_and_block_metadata() {
        let mut levels: Vec<f32> = (0..35).map(|index| 100.0 - index as f32).collect();
        levels[2] = 50.0;
        levels[3] = 50.0;
        levels[4] = f32::NAN;
        levels[30] = f32::NEG_INFINITY;
        levels[32] = f32::NEG_INFINITY;
        levels[33] = f32::INFINITY;
        let ramp = [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]];
        let lookup = build_field_lookup_tables(&ramp, &levels).unwrap();

        assert_eq!(&lookup.stops[..ramp.len()], &ramp);
        assert_eq!(lookup.stops.len(), ramp.len() + levels.len());
        assert_eq!(
            lookup.metadata,
            vec![
                ContourLookupMetadataGpu {
                    finite_count: 30,
                    negative_infinity_count: 1,
                },
                ContourLookupMetadataGpu {
                    finite_count: 1,
                    negative_infinity_count: 1,
                },
            ]
        );

        let search = &lookup.stops[ramp.len()..];
        let first_finite = &search[..lookup.metadata[0].finite_count as usize];
        assert!(first_finite.windows(2).all(|pair| pair[0][0] <= pair[1][0]));
        assert!(search[30..32].iter().all(|record| *record == [0.0; 4]));
        assert_eq!(search[32][0], levels[34]);
        assert_eq!(search[32][1], 34.0);
        assert!(search[33..35].iter().all(|record| *record == [0.0; 4]));

        let duplicate_indices: Vec<u32> = first_finite
            .iter()
            .filter(|record| record[0] == 50.0)
            .map(|record| record[1] as u32)
            .collect();
        assert_eq!(duplicate_indices, vec![2, 3]);
        for record in first_finite {
            let original = record[1] as usize;
            assert_eq!(record[1], original as f32);
            assert_eq!(record[0], levels[original]);
        }
    }

    #[test]
    fn contour_lookup_pads_empty_metadata_and_preserves_31_32_1023_indices() {
        let empty = build_field_lookup_tables(&[[0.0; 4]], &[]).unwrap();
        assert_eq!(empty.stops, vec![[0.0; 4]]);
        assert_eq!(empty.metadata, vec![ContourLookupMetadataGpu::default()]);

        let allowed = vec![0.0; CONTOUR_LEVEL_LOOKUP_CAPACITY];
        let lookup = build_field_lookup_tables(&[[0.0; 4]], &allowed).unwrap();
        assert_eq!(lookup.stops.len(), 1 + CONTOUR_LEVEL_LOOKUP_CAPACITY);
        assert_eq!(lookup.metadata.len(), CONTOUR_LEVEL_BLOCK_COUNT);
        let search = &lookup.stops[1..];
        for index in [31usize, 32, 1023] {
            let block = index / CONTOUR_LEVEL_BLOCK_SIZE;
            let start = block * CONTOUR_LEVEL_BLOCK_SIZE;
            let end = start + lookup.metadata[block].finite_count as usize;
            let record = search[start..end]
                .iter()
                .find(|record| record[1] == index as f32)
                .unwrap_or_else(|| panic!("numeric original index {index} was not preserved"));
            assert_eq!(record[1].to_bits(), (index as f32).to_bits());
        }

        let rejected = vec![0.0; CONTOUR_LEVEL_LOOKUP_CAPACITY + 1];
        assert!(matches!(
            build_field_lookup_tables(&[[0.0; 4]], &rejected),
            Err(crate::FiggyError::StateAllocationFailed {
                resource: "contour level lookup",
                ..
            })
        ));
    }

    #[test]
    fn contour_lookup_dimensions_match_the_model_and_shader() {
        assert_eq!(CONTOUR_LEVEL_BLOCK_SIZE, 32);
        assert_eq!(CONTOUR_LEVEL_BLOCK_COUNT, 32);
        assert_eq!(
            CONTOUR_LEVEL_LOOKUP_CAPACITY,
            crate::data_config::MAX_CONTOUR_LEVELS
        );

        // The field module's WGSL is left out without the field feature (#620).
        if cfg!(not(feature = "field")) {
            return;
        }
        let shader = FIELD_SHADER.source();
        assert!(shader.contains("const CONTOUR_LEVEL_BLOCK_SIZE: u32 = 32u;"));
        assert!(shader.contains("let original = firstTrailingBit(candidates);"));
        assert!(shader.contains("let original = u32(record.y) - start;"));
        assert!(shader.contains("contour_lookup_metadata[block].finite_count"));
        assert!(shader.contains("metadata.negative_infinity_count"));
        assert!(shader.contains("let search_lo = s.z_lo - margin;"));
        assert!(shader.contains("let search_hi = s.z_hi + margin;"));
        assert!(shader.contains("contour_lower_bound(start, count, search_lo)"));
        assert!(shader.contains("contour_upper_bound(start, count, search_hi)"));
        assert!(
            !shader.contains("for (var i = 0u; i < field.level_count"),
            "contour fragments must not return to a full level scan"
        );
    }

    #[test]
    fn field_table_exact_charge_includes_zero_level_lookup_metadata_padding() {
        let Some((device, _queue)) = shared_device() else {
            return;
        };
        let ledger = std::sync::Arc::new(crate::gpu_memory::GpuLedger::new());
        let layout = create_field_data_bind_group_layout(&device);
        let pool = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("field table charge test pool"),
            size: 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let lookup = build_field_lookup_tables(&[[0.0; 4]], &[]).unwrap();
        let params = <FieldParamsGpu as bytemuck::Zeroable>::zeroed();
        let (_bind_group, charge, _) = create_field_data_bind_group(
            &device,
            &ledger,
            &layout,
            &pool,
            FieldTables {
                grid: &[GridColumnGpu { base: 0, len: 0 }],
                levels: &[0.0],
                stops: &lookup.stops,
                level_colors: &[[0.0; 4]],
                lookup_metadata: &lookup.metadata,
                params: &params,
            },
        )
        .unwrap();

        let expected = std::mem::size_of::<GridColumnGpu>()
            + std::mem::size_of::<f32>()
            + std::mem::size_of::<[f32; 4]>()
            + std::mem::size_of::<[f32; 4]>()
            + std::mem::size_of::<ContourLookupMetadataGpu>()
            + std::mem::size_of::<FieldParamsGpu>();
        // The params grew to 80 bytes with the image lane (#139) and to 144
        // with the cell style (#827).
        assert_eq!(expected, 196);
        assert_eq!(
            ledger
                .snapshot()
                .live_bytes_of(crate::gpu_memory::GpuResourceKind::FieldTable),
            expected as u64
        );
        drop(charge);
        assert_eq!(
            ledger
                .snapshot()
                .live_bytes_of(crate::gpu_memory::GpuResourceKind::FieldTable),
            0
        );
    }

    /// The constellation star picks on the disc its quad inscribes
    /// (SHADER_COMMON.md §5.7): the sprite is zero from 0.98 of the half
    /// width out, so even a bilinear tap a texel further stays inside it.
    #[test]
    fn psf_sprite_is_zero_outside_the_inscribed_disc() {
        let size = 128u32;
        let psf = bake_psf_rgba(size);
        let half = (size as f32 - 1.0) * 0.5;
        for y in 0..size {
            for x in 0..size {
                let dx = (x as f32 - half) / half;
                let dy = (y as f32 - half) / half;
                if (dx * dx + dy * dy).sqrt() >= 0.98 {
                    let i = ((y * size + x) * 4) as usize;
                    assert_eq!((psf[i], psf[i + 1]), (0, 0), "texel ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn psf_sprite_fades_to_zero_at_square_edges() {
        let psf = bake_psf_rgba(128);
        let px = |x: usize, y: usize, c: usize| psf[(y * 128 + x) * 4 + c];

        for i in 0..128 {
            assert_eq!(px(i, 0, 0), 0, "top edge core leaked at x={i}");
            assert_eq!(px(i, 0, 1), 0, "top edge halo leaked at x={i}");
            assert_eq!(px(i, 127, 0), 0, "bottom edge core leaked at x={i}");
            assert_eq!(px(i, 127, 1), 0, "bottom edge halo leaked at x={i}");
            assert_eq!(px(0, i, 0), 0, "left edge core leaked at y={i}");
            assert_eq!(px(0, i, 1), 0, "left edge halo leaked at y={i}");
            assert_eq!(px(127, i, 0), 0, "right edge core leaked at y={i}");
            assert_eq!(px(127, i, 1), 0, "right edge halo leaked at y={i}");
        }
    }

    #[test]
    fn log_transform_guards_manual_range_without_raising_tiny_positive_min() {
        let mut config = crate::default::default_config();
        config.chart_area = crate::layout::ChartArea(Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        });
        config.chart_title.top_margin = 0.0;
        for axis in [
            &mut config.top_x,
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.out_margin = 0.0;
            axis.major_tick_length = 0.0;
        }

        config.bottom_x.scale = crate::config::AxisScale::Logarithmic;
        config.bottom_x.min = 0.0;
        config.bottom_x.max = 1000.0;
        let t = scatter_transform_from_config(&config);
        assert_eq!(t.scale_log[0], 1.0);
        assert!((t.data_min[0] + 12.0).abs() < 1.0e-6, "{:?}", t.data_min);
        assert!((t.data_max[0] - 3.0).abs() < 1.0e-6, "{:?}", t.data_max);

        config.bottom_x.min = 1.0e-15;
        config.bottom_x.max = 1.0e-12;
        let t = scatter_transform_from_config(&config);
        assert!((t.data_min[0] + 15.0).abs() < 1.0e-6, "{:?}", t.data_min);
        assert!((t.data_max[0] + 12.0).abs() < 1.0e-6, "{:?}", t.data_max);

        config.bottom_x.min = 10.0;
        config.bottom_x.max = 1.0;
        let t = scatter_transform_from_config(&config);
        assert!((t.data_min[0] - 1.0).abs() < 1.0e-6, "{:?}", t.data_min);
        assert!((t.data_max[0] - 2.0).abs() < 1.0e-6, "{:?}", t.data_max);
    }

    #[test]
    fn scatter_transform_inverted_axes_swap_final_ranges() {
        let mut config = crate::default::default_config();
        config.chart_area = crate::layout::ChartArea(Rect {
            x: 0,
            y: 0,
            width: 160,
            height: 120,
        });
        config.chart_title.top_margin = 0.0;
        for axis in [
            &mut config.top_x,
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.out_margin = 8.0;
            axis.major_tick_length = 0.0;
        }
        config.bottom_x.scale = crate::config::AxisScale::Logarithmic;
        config.bottom_x.min = 1.0;
        config.bottom_x.max = 100.0;
        config.left_y.min = -5.0;
        config.left_y.max = 5.0;

        let normal = scatter_transform_from_config(&config);
        config.bottom_x.inverted = true;
        config.left_y.inverted = true;
        let inverted = scatter_transform_from_config(&config);

        assert_eq!(inverted.scale_log, normal.scale_log);
        assert!((inverted.data_min[0] - normal.data_max[0]).abs() < 1.0e-6);
        assert!((inverted.data_max[0] - normal.data_min[0]).abs() < 1.0e-6);
        assert!((inverted.data_min[1] - normal.data_max[1]).abs() < 1.0e-6);
        assert!((inverted.data_max[1] - normal.data_min[1]).abs() < 1.0e-6);
        for v in inverted.data_min.into_iter().chain(inverted.data_max) {
            assert!(v.is_finite(), "{inverted:?}");
        }
    }

    #[test]
    fn gpu_transform_uses_auto_fit_ssot_bounds_bit_for_bit() {
        let mut config = crate::default::default_config();
        config.chart_area = crate::layout::ChartArea(Rect {
            x: 17,
            y: 29,
            width: 900,
            height: 600,
        });
        let x_extent = crate::chart::FitExtent {
            min: 1_700_000_000_000.125,
            max: 1_700_000_000_009.875,
            min_positive: Some(1_700_000_000_000.125),
        };
        let y_extent = crate::chart::FitExtent {
            min: -3.25,
            max: 8.75,
            min_positive: Some(0.125),
        };
        crate::chart::apply_auto_fit_all(&mut config, &x_extent, &y_extent, 0.05);

        let transform = scatter_transform_from_config(&config);
        let x_min = crate::data::split_f64_to_f32_pair(config.bottom_x.min);
        let x_max = crate::data::split_f64_to_f32_pair(config.bottom_x.max);
        let y_min = crate::data::split_f64_to_f32_pair(config.left_y.min);
        let y_max = crate::data::split_f64_to_f32_pair(config.left_y.max);
        assert_eq!(
            [transform.data_min[0], transform.data_min_lo[0]],
            [x_min.0, x_min.1]
        );
        assert_eq!(
            [transform.data_max[0], transform.data_max_lo[0]],
            [x_max.0, x_max.1]
        );
        assert_eq!(
            [transform.data_min[1], transform.data_min_lo[1]],
            [y_min.0, y_min.1]
        );
        assert_eq!(
            [transform.data_max[1], transform.data_max_lo[1]],
            [y_max.0, y_max.1]
        );

        // Layout changes only the panel affine. They can no longer manufacture
        // a second, margin-extended axis range behind Config's back.
        let mut different_layout = config.clone();
        different_layout.bottom_x.out_margin += 40.0;
        different_layout.left_y.out_margin += 30.0;
        let moved = scatter_transform_from_config(&different_layout);
        assert_eq!(moved.data_min, transform.data_min);
        assert_eq!(moved.data_max, transform.data_max);
        assert_eq!(moved.data_min_lo, transform.data_min_lo);
        assert_eq!(moved.data_max_lo, transform.data_max_lo);
        assert_ne!(moved.data_to_panel_offset, transform.data_to_panel_offset);
        assert_ne!(moved.data_to_panel_scale, transform.data_to_panel_scale);
    }

    /// Smoke-test the texture-upload API path (no readback). Validation
    /// would surface here if the call shape were wrong.
    #[test]
    fn rgba_texture_upload_roundtrips_api() {
        let Some((device, queue)) = shared_device() else {
            println!("no adapter — skipping texture upload test");
            return;
        };

        // 2x2 checkerboard: 4 RGBA pixels = 16 bytes.
        let rgba: [u8; 16] = [
            255, 0, 0, 255, // red
            0, 255, 0, 255, // green
            0, 0, 255, 255, // blue
            255, 255, 0, 255, // yellow
        ];
        let tex = upload_rgba_texture(
            &device,
            &queue,
            device.limits().max_texture_dimension_2d,
            2,
            2,
            &rgba,
        )
        .expect("upload texture");

        // Wait for the queued write_texture to complete; validation errors
        // surface during this poll.
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        });

        assert_eq!(tex.width(), 2);
        assert_eq!(tex.height(), 2);
        assert_eq!(tex.format(), wgpu::TextureFormat::Rgba8Unorm);
    }

    /// Compile the WGSL and build the fullscreen textured pipeline. Shader
    /// or layout mismatches would panic during creation.
    #[test]
    fn fullscreen_textured_pipeline_compiles_and_creates() {
        let Some((device, _queue)) = shared_device() else {
            println!("no adapter — skipping pipeline test");
            return;
        };

        let bgl = create_texture_bind_group_layout(&device);
        let pipeline = create_fullscreen_textured_pipeline(
            &device,
            None,
            &bgl,
            // Same non-sRGB format the surface picks at runtime.
            wgpu::TextureFormat::Bgra8Unorm,
        );

        let _ = pipeline;
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        });
    }

    #[test]
    fn streamed_point_style_map_reuses_rows_and_charges_only_meta() {
        let (device, _queue) = shared_device().expect("streamed point style map GPU adapter");
        let layout = create_per_point_style_map_bind_group_layout(&device);
        let map = create_scatter_style_map(
            &device,
            &layout,
            &[ScatterStyleSlotGpu {
                color_premul: [1.0, 0.0, 0.0, 1.0],
                meta: [3.0, 0.0, 1.0, 0.0],
                outline_premul: [0.0; 4],
                ground_premul: [0.0; 4],
            }],
            &[ScatterStyleOverrideGpu {
                point_index: 17,
                _pad: [0; 3],
                color_premul: [0.0, 1.0, 0.0, 1.0],
                meta: [3.0, 0.0, 1.0, 0.0],
                outline_premul: [0.0; 4],
                ground_premul: [0.0; 4],
            }],
            ScatterStyleMapMeta {
                style_count: 1,
                override_count: 1,
                has_index: 1,
                _pad: 0,
            },
        )
        .unwrap();
        assert_eq!(map.meta._pad, 0);
        let tally = crate::gpu_memory::ChargeTally::new();
        let streamed = map.stream_bind_group(&device, &layout, 17, &tally).unwrap();
        assert_eq!(tally.bytes(), 16);
        drop(map);
        let _ = streamed;
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        });
    }

    /// Compile the scatter WGSL entries added outside the common block for
    /// per-point style mapping and picked-point decoration. This catches WGSL
    /// syntax/layout drift without running a full render snapshot.
    #[test]
    fn scatter_mapped_and_pick_ring_pipelines_compile() {
        let Some((device, _queue)) = shared_device() else {
            println!("no adapter ??skipping scatter entry pipeline test");
            return;
        };
        let transform_bgl = create_scatter_transform_bind_group_layout(&device);
        let style_bgl = create_style_bind_group_layout(&device);
        let style_map_bgl = create_per_point_style_map_bind_group_layout(&device);
        let value_map_bgl = create_point_value_map_bind_group_layout(&device);
        let mut shaders = ShaderModules::new(&device, crate::shader_assembly::AssemblySet::Full);

        let mapped_bgls = [&transform_bgl, &style_bgl, &style_map_bgl, &value_map_bgl];
        let mapped = create_scatter_mapped_pipeline(
            &device,
            None,
            shaders.scatter(),
            mapped_bgls,
            wgpu::TextureFormat::Bgra8Unorm,
            1,
            (
                "vs_mapped",
                "fs_mapped",
                "figgy scatter mapped pipeline test",
            ),
            false,
            None,
            SlotLanes::PAIRS,
        );
        let picked = create_scatter_pipeline(
            &device,
            None,
            shaders.scatter(),
            [&transform_bgl, &style_bgl],
            wgpu::TextureFormat::Bgra8Unorm,
            1,
            (
                "vs_pick_ring",
                "fs_pick_ring",
                "figgy picked point ring pipeline test",
            ),
            None,
            false,
            None,
            SlotLanes::PAIRS,
        );
        let picked_mapped = create_scatter_mapped_pipeline(
            &device,
            None,
            shaders.scatter(),
            mapped_bgls,
            wgpu::TextureFormat::Bgra8Unorm,
            1,
            (
                "vs_pick_ring_mapped",
                "fs_pick_ring",
                "figgy picked point mapped ring pipeline test",
            ),
            false,
            None,
            SlotLanes::PAIRS,
        );
        let errorbar_mapped = create_errorbar_mapped_pipeline(
            &device,
            None,
            shaders.errorbar(),
            &transform_bgl,
            &style_bgl,
            &style_map_bgl,
            wgpu::TextureFormat::Bgra8Unorm,
            1,
            SlotLanes::PAIRS,
        );
        // The bar module's WGSL is left out without bar and radial (#620).
        if cfg!(any(feature = "bar", feature = "radial")) {
            let bar_mapped = create_bar_pipeline(
                &device,
                None,
                shaders.bar(),
                &transform_bgl,
                &style_bgl,
                Some(&style_map_bgl),
                wgpu::TextureFormat::Bgra8Unorm,
                1,
                (
                    "vs_envelope_mapped_bars",
                    "figgy mapped bar columnar pipeline",
                ),
                SlotLanes::PAIRS,
            );
            let _ = bar_mapped;
        }

        let _ = (mapped, picked, picked_mapped, errorbar_mapped);
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        });
    }

    /// Wire up sampler + bind-group layout + bind group end-to-end; a
    /// slot-type mismatch would panic in `create_bind_group`.
    #[test]
    fn texture_sampler_bind_group_wires_up() {
        let Some((device, queue)) = shared_device() else {
            println!("no adapter — skipping bind group test");
            return;
        };

        let rgba: [u8; 16] = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ];
        let texture = upload_rgba_texture(
            &device,
            &queue,
            device.limits().max_texture_dimension_2d,
            2,
            2,
            &rgba,
        )
        .expect("upload texture");
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let sampler = create_linear_sampler(&device);
        let layout = create_texture_bind_group_layout(&device);
        let _bind_group = create_texture_bind_group(&device, &layout, &view, &sampler);

        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        });
    }

    /// Open a device + queue without a surface and print the adapter and a
    /// few limits (useful locally with `cargo test -- --nocapture`).
    /// Fails when no adapter is available.
    #[test]
    fn device_request_opens_device_and_queue() {
        let instance = create_instance();
        let adapter = request_adapter_async(&instance)
            .block_on()
            .expect("required GPU test: adapter initialization failed");
        let info = adapter.get_info();
        println!("adapter name    : {}", info.name);
        println!("adapter backend : {:?}", info.backend);
        println!("adapter type    : {:?}", info.device_type);
        println!("adapter driver  : {} / {}", info.driver, info.driver_info);
        match request_device_async(&adapter).block_on() {
            Ok((device, _queue)) => {
                let limits = device.limits();
                println!("device opened OK");
                println!(
                    "  max_texture_dim_2d     : {}",
                    limits.max_texture_dimension_2d
                );
                println!("  max_buffer_size        : {}", limits.max_buffer_size);
                println!("  max_bind_groups        : {}", limits.max_bind_groups);
            }
            Err(e) => panic!("request_device failed on available adapter: {e}"),
        }
    }

    /// The device asks for what the adapter supports, not the WebGPU
    /// baseline (#107 R9): the largest column the pool can hold is the
    /// hardware's.
    #[test]
    fn request_device_takes_the_adapters_limits() {
        let instance = create_instance();
        let adapter = request_adapter_async(&instance)
            .block_on()
            .expect("required GPU test: adapter initialization failed");
        let (device, _queue) = request_device_async(&adapter)
            .block_on()
            .expect("required GPU test: device initialization failed");
        let (supported, granted) = (adapter.limits(), device.limits());
        assert_eq!(granted.max_buffer_size, supported.max_buffer_size);
        assert_eq!(
            granted.max_storage_buffer_binding_size,
            supported.max_storage_buffer_binding_size
        );
        assert_eq!(
            granted.max_texture_dimension_2d,
            supported.max_texture_dimension_2d
        );
    }

    /// A pool column handle for the lane mask tests (#630).
    fn lane_handle(lanes: crate::ColumnLanes) -> ColumnHandle {
        ColumnHandle {
            generation: 0,
            offset: 16,
            byte_size: 32,
            len_values: 4,
            lanes,
            first: 0,
        }
    }

    /// Each layer's mask names the lanes of the column each slot binds, as
    /// its draw binds them (#630).
    #[test]
    fn layer_lane_masks_follow_the_slots_their_draws_bind() {
        use crate::ColumnLanes::{Pair, Single};
        let (single, pair) = (lane_handle(Single), lane_handle(Pair));
        let bits = |lanes: SlotLanes| lanes.0;
        assert_eq!(bits(bar_lanes(&single, &pair)), 0b011);
        assert_eq!(bits(bar_lanes(&pair, &single)), 0b100);
        assert_eq!(bits(bar_lanes(&pair, &pair)), 0);
        // A solid stroke reads its filler from x, at stride 0 when single;
        // a dashed one reads the arc pairs there.
        assert_eq!(bits(line_lanes(&single, &pair, false, None)), 0b11_0101);
        assert_eq!(bits(line_lanes(&single, &pair, true, None)), 0b00_0101);
        assert_eq!(bits(line_lanes(&pair, &single, true, None)), 0b00_1010);
        assert_eq!(
            bits(line_lanes(&pair, &pair, true, Some(&single))),
            0b1100_0000
        );
        assert_eq!(bits(line_lanes(&pair, &pair, false, Some(&pair))), 0);
        // A mapped marker's absent maps bind x as filler.
        assert_eq!(
            bits(scatter_lanes([&single, &pair], true, [None; 3], None)),
            0b11_1010
        );
        assert_eq!(
            bits(scatter_lanes(
                [&pair, &pair],
                true,
                [Some(single), None, Some(single)],
                Some(single)
            )),
            0b110_1000
        );
        assert_eq!(
            bits(scatter_lanes(
                [&pair, &single],
                false,
                [Some(single); 3],
                Some(single)
            )),
            0b1100
        );
        assert_eq!(
            SlotLanes(0b1111_1111).stride(3),
            crate::data::COLUMN_SINGLE_LANE_BYTES as u64
        );
        assert_eq!(
            SlotLanes::PAIRS.stride(3),
            crate::data::COLUMN_VALUE_BYTES as u64
        );
    }

    /// Every vertex-buffer family compiles its single-lane variants: a
    /// one-component format into the two-component input, and the line's
    /// stride-0 filler (#630). wgpu panics on a validation error.
    #[test]
    fn single_lane_variants_compile_for_every_vertex_family() {
        let Some((device, _queue)) = shared_device() else {
            println!("no adapter, skipping the lane variant test");
            return;
        };
        let transform_bgl = create_scatter_transform_bind_group_layout(&device);
        let style_bgl = create_style_bind_group_layout(&device);
        let style_map_bgl = create_per_point_style_map_bind_group_layout(&device);
        let value_map_bgl = create_point_value_map_bind_group_layout(&device);
        let mut shaders = ShaderModules::new(&device, crate::shader_assembly::AssemblySet::Full);
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let blend = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        for lanes in [
            SlotLanes(u8::MAX),
            SlotLanes(0b0101_0101),
            SlotLanes(0b0011_0000),
        ] {
            let _ = create_line_pipeline(
                &device,
                None,
                shaders.line(),
                &[Some(&transform_bgl), Some(&style_bgl)],
                LINE_SLOTS,
                format,
                1,
                ("vs_main", "fs_main", "lane test line"),
                blend,
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                lanes,
            );
            let _ = create_line_pipeline(
                &device,
                None,
                shaders.line(),
                &[
                    Some(&transform_bgl),
                    Some(&style_bgl),
                    Some(&value_map_bgl),
                    Some(&value_map_bgl),
                ],
                LINE_MAPPED_SLOTS,
                format,
                1,
                ("vs_main_mapped", "fs_main_mapped", "lane test mapped line"),
                blend,
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                lanes,
            );
            let _ = create_line_area_pipeline_with_sample_count(
                &device,
                None,
                shaders.line(),
                &transform_bgl,
                &style_bgl,
                format,
                1,
                lanes,
            );
            let _ = create_scatter_pipeline(
                &device,
                None,
                shaders.scatter(),
                [&transform_bgl, &style_bgl],
                format,
                1,
                ("vs_main", "fs_main", "lane test scatter"),
                None,
                false,
                None,
                lanes,
            );
            let _ = create_scatter_mapped_pipeline(
                &device,
                None,
                shaders.scatter(),
                [&transform_bgl, &style_bgl, &style_map_bgl, &value_map_bgl],
                format,
                1,
                ("vs_mapped", "fs_mapped", "lane test mapped scatter"),
                false,
                None,
                lanes,
            );
            let _ = create_errorbar_pipeline(
                &device,
                None,
                shaders.errorbar(),
                [&transform_bgl, &style_bgl],
                format,
                1,
                ("vs_main", "fs_main", "lane test errorbar"),
                blend,
                lanes,
            );
            let _ = create_errorbar_mapped_pipeline(
                &device,
                None,
                shaders.errorbar(),
                &transform_bgl,
                &style_bgl,
                &style_map_bgl,
                format,
                1,
                lanes,
            );
            #[cfg(feature = "bar")]
            let _ = create_bar_pipeline(
                &device,
                None,
                shaders.bar(),
                &transform_bgl,
                &style_bgl,
                None,
                format,
                1,
                ("vs_envelope_bars", "lane test bar"),
                lanes,
            );
        }
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        });
    }
}
