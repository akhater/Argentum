//! The GPU state a processor runs with that does not depend on its size:
//! the compute pipelines, their bind group layouts, the samplers and the
//! one-pixel placeholder textures.
//!
//! A processor is rebuilt whenever an image needs bigger textures than the
//! one kept (a zoom to 100%, a portrait after landscapes, an export). These are
//! built once per GPU context and precision and shared, so a rebuild only
//! allocates textures and buffers. Precision::High (16-bit TIFF export) has its
//! own set, built on the first such export and kept for the next.

use std::sync::{Arc, Mutex, OnceLock};

use crate::mods::engine_params::ProcessingEngine;
use crate::mods::export_precision::Precision;

// RapidRAW 2c1dca20: src-tauri/src/gpu_processing.rs
pub struct GpuPipelines {
    pub(crate) blur_bgl: wgpu::BindGroupLayout,
    pub(crate) h_blur_pipeline: wgpu::ComputePipeline,
    pub(crate) v_blur_pipeline: wgpu::ComputePipeline,
    pub(crate) flare_bgl_0: wgpu::BindGroupLayout,
    pub(crate) flare_bgl_1: wgpu::BindGroupLayout,
    pub(crate) flare_threshold_pipeline: wgpu::ComputePipeline,
    pub(crate) flare_ghosts_pipeline: wgpu::ComputePipeline,
    pub(crate) flare_sampler: wgpu::Sampler,
    pub(crate) gf_bgl: wgpu::BindGroupLayout,
    pub(crate) gf_downsample_pipeline: wgpu::ComputePipeline,
    pub(crate) gf_box_down_pipeline: wgpu::ComputePipeline,
    pub(crate) gf_blur_h_pipeline: wgpu::ComputePipeline,
    pub(crate) gf_blur_v_pipeline: wgpu::ComputePipeline,
    pub(crate) gf_coeffs_pipeline: wgpu::ComputePipeline,
    pub(crate) gf_pack_pipeline: wgpu::ComputePipeline,
    pub(crate) main_bgl: wgpu::BindGroupLayout,
    /// Argentum: which path these pipelines are for (mods/engine_params.rs).
    pub(crate) engine: ProcessingEngine,
    pub(crate) main_pipeline: wgpu::ComputePipeline,
    /// Argentum: `main_pipeline` with its mask loops compiled out (`AG_MASKS` in shader.wgsl),
    /// for the preview's renders without masks; set once it has compiled, on a thread of its
    /// own, so no render waits for it. About a tenth off a 24 MP render on DirectX 12 and
    /// Vulkan (sharpen_gpu.rs `what_the_pipeline_without_masks_saves`). Not for a 16-bit export, which
    /// renders once; never on OpenGL, where the compile holds the one GL context, and the
    /// preview with it, for longer than the variant saves (about 6% a render).
    pub(crate) plain_pipeline: Arc<OnceLock<wgpu::ComputePipeline>>,
    /// Argentum: the main pass compiled for what the edit uses (mods/pipeline_variants.rs).
    pub(crate) variants: crate::mods::pipeline_variants::Variants<wgpu::ComputePipeline>,
    pub(crate) dummy_blur_view: wgpu::TextureView,
    pub(crate) dummy_lut_view: wgpu::TextureView,
    pub(crate) dummy_lut_sampler: wgpu::Sampler,
    pub(crate) dummy_mask_view: wgpu::TextureView,
    /// Argentum: Shadows and Highlights' map filtered on the GPU, for the preview
    /// (mods/local_laplacian_gpu.rs). None for a 16-bit export's set: an export builds
    /// one map, which the CPU makes in about the time the GPU's pipelines compile.
    pub(crate) laplacian: Option<Arc<crate::mods::local_laplacian_gpu::Shared>>,
}

/// One set of pipelines per precision, made on first use. One per GPU
/// context (`GpuContext::pipelines`): pipelines belong to the device that
/// made them.
#[derive(Default)]
pub struct PipelineCache {
    by_precision: Mutex<[Option<Arc<GpuPipelines>>; 2 * ProcessingEngine::COUNT]>,
    // Argentum: which engine path new processors take (mods/engine_params.rs).
    engine: std::sync::atomic::AtomicU8,
    /// Test only: how many sets of pipelines this cache built.
    #[cfg(test)]
    pub(crate) builds: std::sync::atomic::AtomicUsize,
}

impl PipelineCache {
    /// Chooses the path processors made from now on take. Classic until asked.
    pub fn select(&self, engine: ProcessingEngine) {
        self.engine
            .store(engine.slot() as u8, std::sync::atomic::Ordering::Relaxed);
    }

    /// Test only: let go of every set built, so the next ask builds again (a cold start).
    #[cfg(test)]
    pub(crate) fn forget(&self) {
        *self.by_precision.lock().unwrap() = Default::default();
    }

    /// Starts building the preview pipelines on a thread of its own, so they are ready, or
    /// nearly, when the first photo is asked for: building them takes seconds on DirectX 12
    /// and is the first render's wait. A render that comes meanwhile asks `get`, which waits
    /// for this same build, never a second one; a failed build is left to that render to try
    /// again, as it always did. Not on OpenGL, where one context serves every thread.
    ///
    /// RapidRAW 59278099: src-tauri/src/render/gpu/context.rs - warms its pipelines on a
    /// thread when the GPU context is made.
    pub fn warm(self: &Arc<Self>, device: &Arc<wgpu::Device>) {
        if device.adapter_info().backend == wgpu::Backend::Gl {
            return;
        }
        let (cache, device) = (Arc::clone(self), Arc::clone(device));
        let spawned = std::thread::Builder::new()
            .name("pipeline-warm".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                match cache.get(&device, Precision::Preview) {
                    Ok(_) => log::info!(
                        "The preview pipelines are ready after {:?}",
                        started.elapsed()
                    ),
                    Err(err) => log::warn!("The first render builds the pipelines: {err}"),
                }
            });
        if let Err(err) = spawned {
            log::warn!("The first render builds the pipelines: {err}");
        }
    }

    /// Test only: whether the pipelines for `precision` are built.
    #[cfg(test)]
    pub(crate) fn is_built(&self, precision: Precision) -> bool {
        let slot = self.engine().slot() * 2 + usize::from(precision == Precision::High);
        self.by_precision.lock().unwrap_or_else(|e| e.into_inner())[slot].is_some()
    }

    pub fn engine(&self) -> ProcessingEngine {
        match self.engine.load(std::sync::atomic::Ordering::Relaxed) {
            1 => ProcessingEngine::Argentum,
            _ => ProcessingEngine::Classic,
        }
    }

    /// The pipelines for `precision`, built now if this is the first ask.
    pub fn get(
        &self,
        device: &wgpu::Device,
        precision: Precision,
    ) -> Result<Arc<GpuPipelines>, String> {
        let engine = self.engine();
        let slot = engine.slot() * 2
            + match precision {
                Precision::Preview => 0,
                Precision::High => 1,
            };
        let mut sets = self.by_precision.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(set) = &sets[slot] {
            return Ok(Arc::clone(set));
        }
        #[cfg(test)]
        self.builds
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let set = Arc::new(GpuPipelines::build(device, precision, engine)?);
        sets[slot] = Some(Arc::clone(&set));
        Ok(set)
    }
}

/// The main shader's pipeline constant that compiles its mask loops out (`AG_MASKS` in
/// shader.wgsl).
pub const MASKS_OVERRIDE: &str = "AG_MASKS";

impl GpuPipelines {
    /// The main pipeline a render with `mask_count` masks runs: the one without mask
    /// loops when there are none and it has compiled.
    pub(crate) fn main_for(&self, mask_count: u32) -> &wgpu::ComputePipeline {
        match self.plain_pipeline.get() {
            Some(plain) if mask_count == 0 => plain,
            _ => &self.main_pipeline,
        }
    }

    /// Argentum: the pass compiled for the sites `live` names, when it is ready (the render
    /// that asked started its compile and runs the full one).
    pub(crate) fn variant_for(
        &self,
        mask_count: u32,
        live: crate::mods::engine_params::Live,
    ) -> Option<wgpu::ComputePipeline> {
        let key = crate::mods::pipeline_variants::Key {
            live: live.grouped(),
            masks: mask_count > 0,
        };
        #[cfg(test)]
        if crate::mods::pipeline_variants::synchronous() {
            return self.variants.pick_sync(key);
        }
        let picked = self.variants.pick(key, std::time::Instant::now());
        #[cfg(test)]
        crate::mods::pipeline_variants::count_served(picked.is_some());
        picked
    }

    /// Waits until the pipeline without masks has compiled, for tests of a preview set;
    /// false where it is never built (OpenGL).
    #[cfg(test)]
    pub(crate) fn wait_for_plain(&self, device: &wgpu::Device) -> bool {
        if device.adapter_info().backend == wgpu::Backend::Gl {
            return false;
        }
        let started = std::time::Instant::now();
        while self.plain_pipeline.get().is_none() {
            assert!(started.elapsed().as_secs() < 900, "still compiling");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        true
    }
    // RapidRAW 2c1dca20: src-tauri/src/gpu_processing.rs - moved out of GpuProcessor::new.
    fn build(
        device: &wgpu::Device,
        precision: Precision,
        engine: ProcessingEngine,
    ) -> Result<Self, String> {
        const MAX_MASK_BINDINGS: u32 = 1;

        let blur_shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Blur Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/blur.wgsl").into()),
        });

        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Blur BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let blur_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Blur Pipeline Layout"),
            bind_group_layouts: &[Some(&blur_bgl)],
            immediate_size: 0,
        });

        let h_blur_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Horizontal Blur Pipeline"),
            layout: Some(&blur_pipeline_layout),
            module: &blur_shader_module,
            entry_point: Some("horizontal_blur"),
            compilation_options: Default::default(),
            cache: None,
        });

        let v_blur_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Vertical Blur Pipeline"),
            layout: Some(&blur_pipeline_layout),
            module: &blur_shader_module,
            entry_point: Some("vertical_blur"),
            compilation_options: Default::default(),
            cache: None,
        });

        let flare_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Flare Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/flare.wgsl").into()),
        });

        let flare_bgl_0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Flare BGL 0"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let flare_bgl_1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Flare BGL 1"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });

        let flare_threshold_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Flare Threshold Layout"),
                bind_group_layouts: &[Some(&flare_bgl_0)],
                immediate_size: 0,
            });

        let flare_ghosts_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Flare Ghosts Layout"),
            bind_group_layouts: &[Some(&flare_bgl_0), Some(&flare_bgl_1)],
            immediate_size: 0,
        });

        let flare_threshold_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Flare Threshold Pipeline"),
                layout: Some(&flare_threshold_layout),
                module: &flare_shader,
                entry_point: Some("threshold_main"),
                compilation_options: Default::default(),
                cache: None,
            });

        let flare_ghosts_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Flare Ghosts Pipeline"),
                layout: Some(&flare_ghosts_layout),
                module: &flare_shader,
                entry_point: Some("ghosts_main"),
                compilation_options: Default::default(),
                cache: None,
            });

        let flare_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Flare Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let gf_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Guided Filter Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/guided.wgsl").into()),
        });

        let gf_texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };

        let gf_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Guided Filter BGL"),
            entries: &[
                gf_texture_entry(0),
                gf_texture_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba32Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let gf_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Guided Filter Pipeline Layout"),
            bind_group_layouts: &[Some(&gf_bgl)],
            immediate_size: 0,
        });

        let gf_pipeline = |entry: &'static str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&gf_layout),
                module: &gf_shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };

        let gf_downsample_pipeline = gf_pipeline("gf_downsample");
        let gf_box_down_pipeline = gf_pipeline("gf_box_down");
        let gf_blur_h_pipeline = gf_pipeline("gf_blur_h");
        let gf_blur_v_pipeline = gf_pipeline("gf_blur_v");
        let gf_coeffs_pipeline = gf_pipeline("gf_coeffs");
        let gf_pack_pipeline = gf_pipeline("gf_pack");

        let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Image Processing Shader"),
            source: wgpu::ShaderSource::Wgsl(precision.shader_source(engine)?),
        });

        let mut bind_group_layout_entries = vec![
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: precision.storage_format(),
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ];

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 3 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 4 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 5 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 6 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 7 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 8 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 9 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 10 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 11 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });

        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 12 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        // Argentum: Lightroom's grading curves, ag_grade_curves in modules.wgsl.
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 14 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        // Argentum: B&W's grid, ag_gray_grid in modules.wgsl.
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 13 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });

        // Argentum: a provider look's grain map, ag_grain_map in modules.wgsl.
        bind_group_layout_entries.extend(crate::mods::look_grain::Gpu::layout_entries());
        // Argentum: the Camera Look, ag_camera_look in modules.wgsl.
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 18 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        // Argentum: Shadows and Highlights by RAWmakase's rule, ag_local_tone in
        // modules.wgsl (mods/local_tone.rs).
        bind_group_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 24 + MAX_MASK_BINDINGS,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });

        // Argentum: the judged picture's histogram, ag_bins in modules.wgsl (mods/judge.rs).
        bind_group_layout_entries.push(crate::mods::judge::Bins::layout_entry(
            25 + MAX_MASK_BINDINGS,
        ));

        // Argentum: the engine's parameters, ag_params (mods/engine_params.rs).
        if engine == ProcessingEngine::Argentum {
            bind_group_layout_entries.extend(crate::mods::engine_params::Params::layout_entries());
        }

        let main_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Main BGL"),
            entries: &bind_group_layout_entries,
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Pipeline Layout"),
            bind_group_layouts: &[Some(&main_bgl)],
            immediate_size: 0,
        });

        let main_constants = crate::mods::judge::shader_constants(
            precision.shader_constants(),
            &device.adapter_info(),
        );
        let main_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader_module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &main_constants,
                ..Default::default()
            },
            cache: None,
        });
        let plain_pipeline = Arc::new(OnceLock::new());
        if precision == Precision::Preview && device.adapter_info().backend != wgpu::Backend::Gl {
            let (slot, device) = (Arc::clone(&plain_pipeline), device.clone());
            let (layout, module) = (pipeline_layout.clone(), shader_module.clone());
            let mut constants = main_constants.clone();
            constants.push((MASKS_OVERRIDE, 0.0));
            let spawned = std::thread::Builder::new()
                .name("plain-pipeline-compile".into())
                .spawn(move || {
                    let pipeline =
                        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                            label: Some("Compute Pipeline without masks"),
                            layout: Some(&layout),
                            module: &module,
                            entry_point: Some("main"),
                            compilation_options: wgpu::PipelineCompilationOptions {
                                constants: &constants,
                                ..Default::default()
                            },
                            cache: None,
                        });
                    let _ = slot.set(pipeline);
                });
            if let Err(err) = spawned {
                log::warn!("Renders without masks use the full pipeline: {err}");
            }
        }

        let variants = {
            let (device, layout, constants) = (
                device.clone(),
                pipeline_layout.clone(),
                main_constants.clone(),
            );
            // Tests only: AG_NO_VARIANTS=1 measures the engine's full pass alone.
            #[cfg(test)]
            let variants_allowed = std::env::var_os("AG_NO_VARIANTS").is_none();
            #[cfg(not(test))]
            let variants_allowed = true;
            let enabled = engine == ProcessingEngine::Argentum
                && precision == Precision::Preview
                && variants_allowed
                && device.adapter_info().backend != wgpu::Backend::Gl;
            crate::mods::pipeline_variants::Variants::new(enabled, move |key| {
                let source = precision.argentum_source_for(key.live).ok()?;
                let bytes = source.len();
                let started = std::time::Instant::now();
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Image Processing Shader, specialised"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
                let mut constants = constants.clone();
                if !key.masks {
                    constants.push((MASKS_OVERRIDE, 0.0));
                }
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("Compute Pipeline, specialised"),
                    layout: Some(&layout),
                    module: &module,
                    entry_point: Some("main"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    cache: None,
                });
                log::debug!("a pass for {:?} compiled in {:?}", key, started.elapsed());
                #[cfg(test)]
                crate::mods::pipeline_variants::count_compile(started.elapsed());
                Some((pipeline, bytes))
            })
        };

        let dummy_texture_desc = wgpu::TextureDescriptor {
            label: Some("Dummy Texture"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let dummy_blur_texture = device.create_texture(&dummy_texture_desc);
        let dummy_blur_view = dummy_blur_texture.create_view(&Default::default());

        let dummy_lut_texture = device.create_texture(&wgpu::TextureDescriptor {
            dimension: wgpu::TextureDimension::D3,
            ..dummy_texture_desc
        });
        let dummy_lut_view = dummy_lut_texture.create_view(&Default::default());
        let dummy_lut_sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
        // RapidRAW 7d6dd5c0: src-tauri/src/gpu_processing.rs
        let dummy_mask_view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Dummy Mask Texture Array"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 2,
                },
                format: wgpu::TextureFormat::R8Unorm,
                ..dummy_texture_desc
            })
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });

        Ok(Self {
            blur_bgl,
            h_blur_pipeline,
            v_blur_pipeline,
            flare_bgl_0,
            flare_bgl_1,
            flare_threshold_pipeline,
            flare_ghosts_pipeline,
            flare_sampler,
            gf_bgl,
            gf_downsample_pipeline,
            gf_box_down_pipeline,
            gf_blur_h_pipeline,
            gf_blur_v_pipeline,
            gf_coeffs_pipeline,
            gf_pack_pipeline,
            main_bgl,
            engine,
            main_pipeline,
            plain_pipeline,
            variants,
            dummy_blur_view,
            dummy_lut_view,
            dummy_lut_sampler,
            dummy_mask_view,
            laplacian: (precision == Precision::Preview)
                .then(|| crate::mods::local_laplacian_gpu::Shared::start(device)),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::gpu_processing::{GpuProcessor, RenderRequest};
    use crate::image_processing::GpuContext;
    use image::{DynamicImage, ImageBuffer, Rgb};

    /// A photo-like picture at `w` x `h`, a processor of each kind for it, and what
    /// a render reads.
    pub(crate) struct Scene {
        ctx: GpuContext,
        input: wgpu::TextureView,
        gf: wgpu::TextureView,
        dehaze: wgpu::TextureView,
        w: u32,
        h: u32,
    }

    impl Scene {
        pub(crate) fn new(ctx: GpuContext, w: u32, h: u32) -> (Self, GpuProcessor) {
            let base = DynamicImage::ImageRgb32F(ImageBuffer::from_fn(w, h, |x, y| {
                let v = 0.2
                    + 0.1 * ((x as f32 * 0.7).sin() * (y as f32 * 0.4).cos())
                    + 0.05 * (((x * 7919 + y * 104_729) % 97) as f32 / 97.0);
                Rgb([v, v * 0.9, v * 1.1])
            }));
            let processor = GpuProcessor::new(ctx.clone(), (w + 255) & !255, (h + 255) & !255)
                .expect("processor");
            let input = crate::mods::gpu_upload::upload(
                &ctx.device,
                &ctx.queue,
                &base,
                "Input Texture",
                wgpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default());
            let (gf, dehaze) = processor.build_guided_coeffs(&input, w, h, 1);
            let scene = Self {
                ctx,
                input,
                gf,
                dehaze,
                w,
                h,
            };
            (scene, processor)
        }

        /// A render without masks, read back unless `display`.
        pub(crate) fn render(&self, processor: &GpuProcessor, display: bool) -> Vec<u8> {
            let adjustments = crate::image_processing::get_all_adjustments_from_json(
                &serde_json::json!({ "exposure": 0.3, "contrast": 20, "saturation": 10, "shadows": 30 }),
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            assert_eq!(adjustments.mask_count, 0);
            let request = RenderRequest {
                adjustments,
                mask_bitmaps: &[],
                lut: None,
                roi: None,
            };
            let (pixels, ..) = processor
                .run(
                    &self.input,
                    &self.gf,
                    &self.dehaze,
                    self.w,
                    self.h,
                    request,
                    display,
                )
                .expect("renders");
            pixels
        }
    }

    /// A render without masks gives the same pixels on the variant compiled without them
    /// as on the full pipeline.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_pipeline_without_masks_renders_the_same() {
        let ctx = crate::mods::render_check::device();
        let (scene, plain) = Scene::new(ctx, 301, 203);
        if !plain.pipelines().wait_for_plain(&scene.ctx.device) {
            return;
        }
        let full = GpuProcessor::new(scene.ctx.clone(), 512, 256).expect("processor");
        full.full_pipeline_only();
        assert!(scene.render(&plain, false) == scene.render(&full, false));
    }
}
