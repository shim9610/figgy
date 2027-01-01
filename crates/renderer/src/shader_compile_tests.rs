use super::*;
use crate::gpu_compile::capture;
use std::collections::HashSet;

/// The annotation layer's fullscreen pipeline builder loads only its own
/// shader module.
#[test]
fn fullscreen_textured_builder_compiles_only_its_shader() {
    let (device, _) = crate::data_render::shared_device().expect("required GPU adapter");
    let session = capture::Session::begin();
    let texture = data_render::create_texture_bind_group_layout(&device);
    let _pipeline = data_render::create_fullscreen_textured_pipeline(
        &device,
        None,
        &texture,
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let captured = session.finish();
    assert_eq!(captured.sources.len(), 1, "loaded unrelated shaders");
    assert_eq!(
        captured
            .timings
            .iter()
            .filter(|r| r["kind"] == "module")
            .count(),
        1
    );
    assert_eq!(captured.pipelines.len(), 1);
}

/// Create every module and pipeline figgy has, through the real
/// constructors: what the shader capture measures and the DX12 shader pack
/// equality test (#975) records.
pub(crate) fn create_every_pipeline(device: &wgpu::Device, gpu: &RendererDevice) {
    // Both shader sets (#299): a new renderer's basic modules, and
    // the full modules of one that has been handed a chart that needs them. The
    // same constructors run for each, so every entry of every module is
    // measured in both.
    for (set, samples) in [
        (AssemblySet::Basic, 1),
        (AssemblySet::Basic, 4),
        (AssemblySet::Mercator, 1),
        (AssemblySet::Mercator, 4),
    ] {
        let mut renderer = Renderer::try_new_with_sample_count(
            gpu.clone(),
            wgpu::TextureFormat::Rgba8Unorm,
            64 * 1024,
            samples,
        )
        .unwrap();
        // A 1-sample host draws offscreen at the preferred count (#986);
        // 1-sample pipelines remain for devices that cannot multisample
        // and for a streaming runtime, and are measured here.
        if samples == 1 {
            renderer.draw_at_host_sample_count().unwrap();
        }
        assert_eq!(renderer.target_sample_count, samples);
        assert_eq!(renderer.pipelines.shaders.set, AssemblySet::Basic);
        renderer.admit_shaders(set);
        assert_eq!(renderer.pipelines.shaders.set, set);
        crate::test_gpu::block_on(renderer.prewarm_all(crate::PrewarmOptions::new())).unwrap();
        // No shader or pipeline creation at all, even a compiler-cache hit.
        let before = capture::counts();
        crate::test_gpu::block_on(renderer.prewarm_all(crate::PrewarmOptions::new())).unwrap();
        assert_eq!(before, capture::counts());
        // The exact pick modules compile on the first pick that needs each;
        // measure every module (with every path) here.
        if samples == 1 {
            let bundle = renderer.picker.ready_bundle().unwrap();
            for shader in crate::gpu_pick::PickShader::EXACT {
                let key = crate::gpu_pick::PickExactKey {
                    shader,
                    ..crate::gpu_pick::PickExactKey::ALL_PATHS
                };
                renderer.picker.exact.ensure(&bundle, key).unwrap();
            }
            // So do the typed data pick kernels (#327).
            let data = renderer.picker.ready_data_bundle().unwrap();
            for kernel in crate::gpu_data_pick::DataPickKernel::ALL {
                renderer.picker.data_kernels.ensure(&data, kernel).unwrap();
            }
            // The nearest-datum kernel in both projections (#381), and a
            // molecule's bond kernel, created on its first pick (#560), and
            // the genomic kernel, created on a genomic chart's first pick
            // (#645).
            let mut nearest = crate::gpu_pick::NearestPickPipelines::new(set);
            nearest.ensure(&bundle);
            nearest.ensure_3d(&bundle);
            nearest.ensure_bonds_3d(&bundle);
            #[cfg(feature = "genomic")]
            nearest.ensure_genomic(&bundle);
            // The region selection kernel (#684), created on the first
            // region selection.
            #[cfg(feature = "region_select")]
            crate::gpu_pick::RegionSelectPipeline::new(set).ensure_for_capture(&bundle);
        }
        // The vector export's marker emit (#752), created by the first
        // export with data marks, in the renderer's set.
        if samples == 1 {
            renderer
                .ensure_vector_emit(crate::renderer::EmitFamilies::ALL)
                .unwrap();
        }
        // The molecule pipelines (#560), created only when a 3D panel draws
        // a molecule and never prewarmed.
        for pass in data_render::molecule::MoleculePass::ALL {
            renderer.pipelines.ensure_molecule_pass(
                &device,
                renderer.pipeline_cache.as_ref(),
                [
                    &renderer.transform_bgl,
                    &renderer.style_bgl,
                    &renderer.molecule_bgl,
                    &renderer.surface_bgl,
                ],
                wgpu::TextureFormat::Rgba8Unorm,
                pass,
            );
        }
        // The cartoon pipelines (#562), likewise.
        for pass in data_render::cartoon::CartoonPass::ALL {
            renderer.pipelines.ensure_cartoon_pass(
                &device,
                renderer.pipeline_cache.as_ref(),
                [
                    &renderer.transform_bgl,
                    &renderer.style_bgl,
                    &renderer.molecule_bgl,
                    &renderer.surface_bgl,
                ],
                wgpu::TextureFormat::Rgba8Unorm,
                pass,
            );
        }
        // The ribbon pipelines (#649), created by the first frame that
        // draws a ribbon and never prewarmed.
        #[cfg(feature = "ribbon")]
        {
            let layouts = PreciseLayouts {
                device: &renderer.device,
                cache: renderer.pipeline_cache.as_ref(),
                transform_bgl: &renderer.transform_bgl,
                style_bgl: &renderer.style_bgl,
                per_point_style_map_bgl: &renderer.per_point_style_map_bgl,
                point_value_map_bgl: &renderer.point_value_map_bgl,
                data_selection_bgl: &renderer.data_selection_bgl,
                field_bgl: &renderer.field_bgl,
                vector_bgl: &renderer.vector_bgl,
                category_bar_data_bgl: &renderer.category_bar_data_bgl,
                parallel_bgl: &renderer.parallel_bgl,
                star_data_bgl: &renderer.star_data_bgl,
                label_pipelines: renderer.contour_label_pipelines.as_ref(),
                surface_format: renderer.surface_format,
            };
            for kind in RibbonPipeline::ALL {
                renderer.pipelines.ensure_ribbon(kind, &layouts);
            }
            // A compressed genomic axis' pipelines (#670), created only by
            // a chart with a compressed axis and never prewarmed.
            #[cfg(feature = "genomic")]
            for kind in crate::renderer::device::GenomicPipeline::ALL {
                if kind.compressed() {
                    renderer.pipelines.ensure_genomic(kind, &layouts);
                }
            }
        }
        // The polygon pipelines (#650), created only when a panel draws a
        // polygon series (the highlight when one is selected), indexed
        // when a polygon of the series can hold a run.
        for (pass, indexed) in data_render::polygon::PolygonPass::ALL
            .into_iter()
            .flat_map(|pass| [(pass, false), (pass, true)])
        {
            renderer.pipelines.ensure_polygon_pass(
                &device,
                renderer.pipeline_cache.as_ref(),
                [
                    &renderer.transform_bgl,
                    &renderer.data_selection_bgl,
                    &renderer.polygon_bgl,
                ],
                wgpu::TextureFormat::Rgba8Unorm,
                pass,
                indexed,
            );
        }
        // The highlighted-row pipelines (#651), created by the first frame
        // that draws a highlight and never prewarmed.
        for kind in crate::renderer::HighlightPipeline::ALL {
            renderer.pipelines.ensure_highlight(
                kind,
                &device,
                renderer.pipeline_cache.as_ref(),
                [
                    &renderer.transform_bgl,
                    &renderer.per_point_style_map_bgl,
                    &renderer.point_value_map_bgl,
                    &renderer.surface_bgl,
                    &renderer.view3d_value_map_bgl,
                ],
                wgpu::TextureFormat::Rgba8Unorm,
            );
        }
        // The annotation marks (#603), created by the first frame that
        // draws an annotation on the target.
        renderer.pipelines.ensure_marks(
            &device,
            renderer.pipeline_cache.as_ref(),
            &renderer.mark_bindings,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        // The 3D lighting pass (#564), created when a 3D panel turns
        // outlines or ambient occlusion on: the single-sample or the
        // multisampled assembly, by the target's sample count.
        renderer.pipelines.ensure_lighting(
            &device,
            renderer.pipeline_cache.as_ref(),
            wgpu::TextureFormat::Rgba8Unorm,
        );
        data_render::stream_field::Pipelines::new(
            &device,
            renderer.pipelines.shaders.field(),
            wgpu::TextureFormat::Rgba8Unorm,
            samples,
        )
        .unwrap();
        streaming_surface::StreamTransfer::new(&device, wgpu::TextureFormat::Rgba8Unorm, samples)
            .unwrap();
        streaming_surface::compile_replay_for_test(
            &device,
            streaming_surface::StreamSurfaceSpec {
                width: 64,
                height: 64,
                format: wgpu::TextureFormat::Rgba8Unorm,
                sample_count: samples,
            },
        );
    }
    // The radial pipelines, created with a renderer's first radial chart
    // (#512), single-sample and for a 4x target (#572).
    #[cfg(feature = "radial")]
    crate::radial::RadialPipelines::create(
        &device,
        gpu.pipeline_cache(),
        wgpu::TextureFormat::Rgba8Unorm,
        4,
    )
    .unwrap();
    // The map pipelines (#699), created with a renderer's first map chart:
    // a single-sample target's and the 4x export's.
    #[cfg(feature = "map")]
    {
        let map = crate::map::MapPipelines::create(
            &device,
            gpu.pipeline_cache(),
            wgpu::TextureFormat::Rgba8Unorm,
            1,
        )
        .unwrap();
        // The label pipelines (#699 phase 5), created by the first frame
        // that places labels.
        crate::map::LabelPipelines::create(&device, gpu.pipeline_cache(), &map);
        // The value variants (#1041), created by the first frame of a chart
        // whose styles map a value.
        let values = map.with_values(&device, gpu.pipeline_cache());
        crate::map::LabelPipelines::create(&device, gpu.pipeline_cache(), &values);
    }
    // The hexagonal lattice check (#692), created by the first hexagonal
    // grid a renderer prepares.
    crate::data_render::hex_lattice::HexLatticePipeline::new(&device, gpu.pipeline_cache())
        .unwrap();
    // The average of the four 1-sample passes (#978), created by an Apple
    // GPU's first flat panel drawn that way.
    super::frame::FourPassAverage::new(
        &device,
        gpu.pipeline_cache(),
        wgpu::TextureFormat::Rgba8Unorm,
    );
    // The blit of a chart drawn offscreen (#987), created by the first
    // prepare on a browser that refuses viewports past the attachment.
    super::frame::OffscreenBlit::new(
        &device,
        gpu.pipeline_cache(),
        wgpu::TextureFormat::Rgba8Unorm,
        1,
    );
}

/// Exercise real constructors rather than a second, approximate list of GPU
/// descriptors. Exporting the capture also drives the WebGPU timing test.
#[test]
fn all_shader_compilation_times_and_entry_coverage() {
    let (device, queue) = crate::data_render::shared_device().expect("required GPU adapter");
    let gpu = RendererDevice::new(device.clone(), queue.clone()).expect("figgy poll thread");
    let session = capture::Session::begin();
    create_every_pipeline(&device, &gpu);
    let capture = session.finish();
    if let Some(path) = std::env::var_os("FIGGY_SHADER_COMPILE_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&capture.json()).unwrap()).unwrap();
    }

    // Every shipped WGSL source must occur in a measured module. This includes
    // templates whose declarations are inserted by the production constructor.
    fn wgsl_files(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                wgsl_files(&path, files);
            } else if path.extension().is_some_and(|e| e == "wgsl") {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    wgsl_files(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        assert!(
            capture
                .sources
                .iter()
                .any(|s| capture::plain_source(s).contains(&source)),
            "Shader missing from compilation test: {}",
            file.display()
        );
    }
    let mut used = HashSet::new();
    for pipeline in &capture.pipelines {
        let compute = &pipeline["descriptor"]["compute"];
        if matches!(
            compute["entryPoint"].as_str(),
            Some(
                "reduce_values"
                    | "reduce_states"
                    | "pick_exact_candidates"
                    | "pick_reduce_candidates"
                    | "pick_histogram_bin"
                    | "pick_category_bar"
                    | "pick_box_plot"
                    | "pick_range_bar"
                    | "pick_range_bar_polar"
                    | "pick_category_bar_errors"
                    | "pick_range_bar_errors"
                    | "pick_ribbon"
                    | "pick_violin"
                    | "pick_value_labels_bars"
                    | "pick_value_labels_boxes"
                    | "pick_value_labels_radar"
                    | "pick_value_labels_range"
                    | "pick_value_labels_flow"
                    | "pick_range_links"
                    | "pick_parallel"
                    | "pick_tri_mesh"
                    | "pick_reduce_data"
                    | "pick_reduce_parallel"
                    | "pick_reduce_tri_mesh"
                    | "pick_tree"
                    | "pick_reduce_tree"
                    | "scan_block"
            )
        ) {
            let explicit =
                compute["constants"]["FIGGY_EXPLICIT_WORKGROUP_ZERO"].as_f64() == Some(1.0);
            assert_eq!(
                explicit,
                cfg!(target_os = "windows") && device.adapter_info().backend == wgpu::Backend::Dx12,
                "incorrect workgroup initialization policy: {compute}"
            );
        }
        for stage in ["compute", "vertex", "fragment"] {
            let s = &pipeline["descriptor"][stage];
            if s.is_object() {
                used.insert((
                    s["module"].as_u64().unwrap() as usize,
                    s["entryPoint"].as_str().unwrap().to_owned(),
                ));
            }
        }
    }
    let mut missing = Vec::new();
    for (index, source) in capture.sources.iter().enumerate() {
        let module = wgpu::naga::front::wgsl::parse_str(source["code"].as_str().unwrap()).unwrap();
        for entry in module.entry_points {
            if !used.contains(&(index, entry.name.clone())) {
                missing.push(format!("{} in {}", entry.name, source["label"]));
            }
        }
    }
    assert!(missing.is_empty(), "Unmeasured entries: {missing:?}");
    // No compiled module, assembled or built at run time (the vector
    // layers, #25), writes a vector component through a run-time index,
    // which FXC cannot compile (#974).
    let mut unaddressable = Vec::new();
    for source in &capture.sources {
        let label = source["label"].to_string();
        let code = source["code"].as_str().unwrap();
        for store in crate::shader_assembly::tests::fxc_unaddressable_stores(&label, code) {
            unaddressable.push(format!("{label}: {store}"));
        }
    }
    assert!(unaddressable.is_empty(), "{unaddressable:#?}");
    // Both assemblies of every module by cuts were compiled.
    for (name, by_set) in crate::shader_assembly::MODULES_BY_SET {
        for (which, assembled) in [("basic", by_set.basic), ("mercator", by_set.mercator)] {
            assert!(
                capture
                    .sources
                    .iter()
                    .any(|s| capture::plain_source(s) == assembled.source()),
                "{name} ({which}) was not compiled"
            );
        }
    }
    // This generated metadata is also the browser prewarm descriptor source.
    // No shader code is duplicated there. A changed shader/layout cannot ship
    // with an obsolete prewarm definition unnoticed.
    let contract = capture.browser_contract();
    // A full module compiles to the same pipeline descriptors as its basic
    // twin, so the contract stores each once,
    // under the basic source (#299): no entry is keyed by a full source,
    // and every basic source that has pipelines is there.
    for (name, by_set) in crate::shader_assembly::MODULES_BY_SET {
        let full_key = crate::gpu_compile::source_key(&by_set.mercator.source());
        let basic_key = crate::gpu_compile::source_key(&by_set.basic.source());
        let keyed = |key: &str| {
            contract["pipelines"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["source"].as_str() == Some(key))
                .count()
        };
        assert_eq!(keyed(&full_key), 0, "{name}");
        assert!(keyed(&basic_key) > 0, "{name}");
    }
    let contract_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shader_pipeline_contract.json");
    if std::env::var_os("FIGGY_UPDATE_SHADER_CONTRACT").as_deref()
        == Some(std::ffi::OsStr::new("1"))
    {
        std::fs::write(
            &contract_path,
            format!("{}\n", serde_json::to_string_pretty(&contract).unwrap()),
        )
        .unwrap();
    }
    let stored: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&contract_path).expect("Generate the shader prewarm contract"),
    )
    .unwrap();
    assert_eq!(
        stored, contract,
        "Prewarm contract differs from actual pipelines; regenerate with FIGGY_UPDATE_SHADER_CONTRACT=1 and rerun without that flag"
    );
    let limit: f64 = std::env::var("FIGGY_SHADER_COMPILE_MAX_MS")
        .map(|v| v.parse().expect("positive milliseconds"))
        .unwrap_or(30_000.0);
    assert!(limit.is_finite() && limit > 0.0);
    for timing in &capture.timings {
        println!("SHADER_COMPILE {timing}");
        assert!(
            timing["ms"].as_f64().unwrap() <= limit,
            "Compilation exceeded {limit}ms: {timing}"
        );
    }
    println!(
        "SHADER_COMPILE_SUMMARY modules={} pipelines={}",
        capture.sources.len(),
        capture.pipelines.len()
    );
}
