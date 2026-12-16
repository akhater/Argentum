//! The engine's path through the app's main shader, behind one switch
//! (DEC-46, step 1.2a). Ours.
//!
//! `ProcessingEngine::Classic` is today's shader, untouched: same text, same
//! bindings. `Argentum` swaps the hand-written global part of Exposure for the
//! engine's generated `ag_engine_scene_linear` (`argentum_engine::app_source`,
//! Exposure only for now), fed through one more storage binding, `ag_params`.
//! The masks' part of Exposure is still added by hand after it: 2^(g+m) =
//! 2^g * 2^m, so a photo with masks renders as before.
//!
//! The switch lives in the pipeline cache (`PipelineCache::select`), is never
//! read from the environment, and nothing in a release path turns it on yet:
//! the tests and `render_ab` do, and step 1.2b's setting will.
//!
//! The parameter is the render's global Exposure in stops
//! (`GlobalAdjustments::exposure`, the slider over `EXPOSURE_SCALE`), packed
//! as the engine's `ag_exposure` packs it: `[ev, 0, 0, 0]`. `engine_adapter`
//! maps an edit to the same number; a test holds the two together.

use argentum_engine::tools::ag_exposure::AgExposure;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use argentum_engine::{Registry, app_source};
use serde::{Deserialize, Serialize};

use crate::image_processing::AllAdjustments;

/// Which path a render takes through the main shader. Settings > Processing >
/// RAW engine; the interface's type is generated from this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ProcessingEngine {
    /// The app's own hand-written stages.
    #[default]
    Classic,
    /// The engine's tools, where it has taken one over.
    Argentum,
}

impl ProcessingEngine {
    pub(crate) const COUNT: usize = 2;

    pub(crate) fn slot(self) -> usize {
        self as usize
    }
}

/// The setting, in our preferences file beside the profile library
/// (mods/ag_settings.rs), as `raw_decoder` does it. A file without the key, or
/// with a value this version does not know, reads as Classic.
const SETTING: super::ag_settings::Setting<ProcessingEngine> =
    super::ag_settings::Setting::new("processingEngine");

static ARGENTUM: AtomicBool = AtomicBool::new(false);

/// The engine renders go through now.
pub fn selected() -> ProcessingEngine {
    if ARGENTUM.load(Ordering::Relaxed) {
        ProcessingEngine::Argentum
    } else {
        ProcessingEngine::Classic
    }
}

/// Read the choice at startup.
pub fn load(library: &Path) {
    let saved = SETTING.load(library).unwrap_or_default();
    ARGENTUM.store(saved == ProcessingEngine::Argentum, Ordering::Relaxed);
}

/// Saves the choice, and puts it in force for the next render: the live GPU
/// context's pipelines choose it, and what was built for the other path is let
/// go - the editor's processor and the stage caches, so the next render is
/// made by the new path from the start. Thumbnails and exports build their
/// processors from the same pipelines, so they follow it too.
pub fn save(
    library: &Path,
    engine: ProcessingEngine,
    state: &crate::app_state::AppState,
) -> Result<(), String> {
    SETTING.save(library, &engine)?;
    ARGENTUM.store(engine == ProcessingEngine::Argentum, Ordering::Relaxed);
    apply(state, engine);
    Ok(())
}

/// Puts `engine` in force on the live context, if there is one.
fn apply(state: &crate::app_state::AppState, engine: ProcessingEngine) {
    use crate::mods::lock_recover::LockRecover;
    let device = state.gpu_context.lock_or_recover().as_ref().map(|context| {
        context.pipelines.select(engine);
        std::sync::Arc::clone(&context.device)
    });
    // Dropping the processor frees textures: on OpenGL that needs the turn (mods/gl_turn.rs).
    let _turn = device.as_deref().map(crate::mods::gl_turn::take);
    *state.gpu_processor.lock_or_recover() = None;
    *state.cached_preview.lock_or_recover() = None;
    crate::cache_utils::clear_preview_stage_caches(state);
}

/// `ag_params` in the main shader's bind group, after `ag_bins` (26).
pub const BINDING: u32 = 27;

/// The hand-written call the engine's takes the place of.
const HAND_CALL: &str =
    "var processed_rgb = apply_linear_exposure(locally_contrasted_rgb, t_exposure);";

/// The engine's call, then the masks' part by hand.
const ENGINE_CALL: &str = "var processed_rgb = ag_engine_scene_linear(locally_contrasted_rgb, Px(absolute_coord, color_from_texture, 0u));
    processed_rgb = apply_linear_exposure(processed_rgb, t_exposure - adjustments.global.exposure);";

/// The main shader with the engine's Exposure in it. `Err` when the hand
/// call is not found exactly once, as for the export variant.
pub fn argentum_source(classic: &str) -> Result<String, String> {
    let hits = classic.matches(HAND_CALL).count();
    if hits != 1 {
        return Err(format!(
            "expected exactly one `{HAND_CALL}` in the shader, found {hits}"
        ));
    }
    let registry = Registry::new().with::<AgExposure>();
    Ok(format!(
        "struct Px {{ coord: vec2<u32>, input: vec3<f32>, p: u32, }}\n\
         @group(0) @binding({BINDING}) var<storage, read> ag_params: array<vec4<f32>>;\n\
         fn ag_param(i: u32) -> vec4<f32> {{ return ag_params[i]; }}\n\
         {}\n{}",
        app_source(&registry),
        classic.replace(HAND_CALL, ENGINE_CALL)
    ))
}

/// The engine's parameters of a render, as the buffer holds them.
pub fn params_of(adjustments: &AllAdjustments) -> [f32; 4] {
    [adjustments.global.exposure, 0.0, 0.0, 0.0]
}

/// `ag_params`: one `vec4` of the engine's tools' parameters.
pub struct Params {
    buffer: wgpu::Buffer,
}

impl Params {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Engine Params"),
                size: 16,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    /// Its entry in the main shader's layout.
    pub fn layout_entry() -> wgpu::BindGroupLayoutEntry {
        wgpu::BindGroupLayoutEntry {
            binding: BINDING,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(16),
            },
            count: None,
        }
    }

    pub fn bind_entry(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: BINDING,
            resource: self.buffer.as_entire_binding(),
        }
    }

    /// Writes this render's parameters, before its first tile.
    pub fn write(&self, queue: &wgpu::Queue, adjustments: &AllAdjustments) {
        queue.write_buffer(
            &self.buffer,
            0,
            bytemuck::cast_slice(&params_of(adjustments)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::export_precision::{Precision, SHADER_SOURCE, export_shader_source};

    fn compiles(source: &str) {
        let module = wgpu::naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    }

    #[test]
    fn classic_is_the_shader_it_always_was() {
        let preview = Precision::Preview.shader_source(ProcessingEngine::Classic);
        assert!(matches!(preview, Ok(std::borrow::Cow::Borrowed(s)) if s == SHADER_SOURCE));
        assert_eq!(
            Precision::High
                .shader_source(ProcessingEngine::Classic)
                .unwrap(),
            export_shader_source().unwrap()
        );
        assert_eq!(ProcessingEngine::default(), ProcessingEngine::Classic);
    }

    #[test]
    fn the_engine_variants_compile() {
        for precision in [Precision::Preview, Precision::High] {
            let source = precision.shader_source(ProcessingEngine::Argentum).unwrap();
            assert!(source.contains("fn ag_engine_scene_linear("));
            assert_eq!(source.matches("@binding(27)").count(), 1);
            compiles(&source);
        }
    }

    #[test]
    fn the_engine_replaces_the_hand_call_once() {
        let source = argentum_source(SHADER_SOURCE).unwrap();
        assert!(!source.contains(HAND_CALL));
        assert_eq!(source.matches("ag_engine_scene_linear(").count(), 2);
        assert!(argentum_source("fn main() {}").is_err());
    }

    #[test]
    fn the_setting_reads_leniently_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("ag-engine-setting-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("argentum-processing.json");
        let read = |text: Option<&str>| {
            match text {
                Some(t) => std::fs::write(&file, t).unwrap(),
                None => drop(std::fs::remove_file(&file)),
            }
            SETTING.load(&dir).unwrap_or_default()
        };
        assert_eq!(read(None), ProcessingEngine::Classic);
        assert_eq!(read(Some("{}")), ProcessingEngine::Classic);
        assert_eq!(
            read(Some(r#"{"processingEngine":"argentum"}"#)),
            ProcessingEngine::Argentum
        );
        assert_eq!(
            read(Some(r#"{"processingEngine":"classic"}"#)),
            ProcessingEngine::Classic
        );
        assert_eq!(
            read(Some(r#"{"processingEngine":"future"}"#)),
            ProcessingEngine::Classic
        );
        SETTING.save(&dir, &ProcessingEngine::Argentum).unwrap();
        assert_eq!(SETTING.load(&dir), Some(ProcessingEngine::Argentum));
        assert_eq!(
            serde_json::to_string(&ProcessingEngine::Argentum).unwrap(),
            "\"argentum\""
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A render after the switch is made by the new path: the processors and
    /// the pipelines they take, the export path's too (thumbnails and exports
    /// build theirs from the same cache), with the same picture either way.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_render_after_the_switch_uses_the_new_variant() {
        let ctx = crate::mods::render_check::device();
        let image =
            image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(32, 16, |x, y| {
                image::Rgb([x as f32 / 32.0, y as f32 / 16.0, 0.3])
            }));
        let render = || {
            let all = crate::image_processing::get_all_adjustments_from_json(
                &serde_json::json!({ "exposure": 1.5 }),
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            crate::mods::export_precision::render_high_precision(
                &ctx,
                &image,
                crate::gpu_processing::RenderRequest {
                    adjustments: all,
                    mask_bitmaps: &[],
                    lut: None,
                    roi: None,
                },
            )
            .unwrap()
            .to_rgb32f()
            .into_raw()
        };
        let engine_of = || {
            crate::gpu_processing::GpuProcessor::new(ctx.clone(), 32, 16)
                .unwrap()
                .engine()
        };
        let held = |engine| {
            ctx.pipelines.select(engine);
            ctx.pipelines
                .get(&ctx.device, crate::mods::export_precision::Precision::High)
                .unwrap()
                .engine
        };
        assert_eq!(engine_of(), ProcessingEngine::Classic);
        let classic = render();
        ctx.pipelines.select(ProcessingEngine::Argentum);
        assert_eq!(engine_of(), ProcessingEngine::Argentum);
        assert_eq!(held(ProcessingEngine::Argentum), ProcessingEngine::Argentum);
        assert_eq!(render(), classic, "the same picture through the engine");
        ctx.pipelines.select(ProcessingEngine::Classic);
        assert_eq!(engine_of(), ProcessingEngine::Classic);
        assert_eq!(held(ProcessingEngine::Classic), ProcessingEngine::Classic);
    }

    /// The number the render feeds the engine is the one the adapter maps an
    /// edit to, for every stored edit.
    #[test]
    fn the_params_are_what_the_adapter_maps() {
        use crate::mods::compat_corpus::{edits_of, read, releases};
        for release in releases() {
            let metadata: crate::image_processing::ImageMetadata =
                serde_json::from_str(&read(&release, "photo.agdata")).unwrap();
            for (name, edit) in edits_of(&metadata) {
                let all = crate::image_processing::get_all_adjustments_from_json(
                    edit,
                    true,
                    crate::as_shot::AsShot::reference(),
                    Default::default(),
                    None,
                );
                let doc = crate::mods::engine_adapter::edit_of(edit);
                let ev = doc
                    .tools
                    .get("ag_exposure")
                    .map_or(0.0, |t| t.settings["exposure_ev"].as_f64().unwrap() as f32);
                assert_eq!(params_of(&all)[0], ev, "{release} {name}");
            }
        }
    }
}
