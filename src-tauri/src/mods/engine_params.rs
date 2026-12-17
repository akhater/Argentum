//! The engine's path through the app's main shader, behind one switch
//! (DEC-46, step 1.2a). Ours.
//!
//! `ProcessingEngine::Classic` is today's shader, untouched: same text, same
//! bindings. `Argentum` swaps the hand-written global part of Exposure for the
//! engine's generated `ag_engine_scene_linear` (`argentum_engine::app_source`,
//! Exposure only for now), fed through one more storage binding, `ag_params`.
//! The masks' part is the plan's way (DEC-46, 2.0b): a tool declared
//! `Masks::Additive` has its packed parameters of every mask added, weighted by
//! the mask's influence at the pixel, to the global ones, and the anchor runs
//! once on the sum. The app's `ag_param(i)` is the storage read plus that sum
//! for the slots `argentum_engine::app_slots` marks additive; the shader's mask
//! loop fills the sum (`ag_mask_add`) before the anchor is called.
//!
//! The switch lives in the pipeline cache (`PipelineCache::select`), is never
//! read from the environment, and nothing in a release path turns it on yet:
//! the tests and `render_ab` do, and step 1.2b's setting will.
//!
//! The parameter is the render's Exposure in stops (`GlobalAdjustments::exposure`
//! and each mask's `MaskAdjustments::exposure`, the slider over
//! `EXPOSURE_SCALE`), packed as the engine's `ag_exposure` packs it:
//! `[ev, 0, 0, 0]`. `engine_adapter` maps an edit, and a mask's adjustments,
//! to the same number; a test holds them together.
//!
//! `ag_params` is one buffer: the global slots, then `MAX_MASKS` rows of the
//! additive slots, one row per mask. (A buffer of its own for the masks would
//! be the eighth storage buffer of the main pass, the least a GL device has.)

use argentum_engine::tools::ag_exposure::AgExposure;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use argentum_engine::{AppSlots, Registry, app_params, app_slots, app_source};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use crate::image_processing::{AllAdjustments, MAX_MASKS, MaskAdjustments};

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

/// The registry the app's Argentum variant runs: the tools it has taken over.
fn registry() -> &'static Registry {
    static REGISTRY: LazyLock<Registry> = LazyLock::new(|| Registry::new().with::<AgExposure>());
    &REGISTRY
}

/// The hand-written call the engine's takes the place of.
const HAND_CALL: &str =
    "var processed_rgb = apply_linear_exposure(locally_contrasted_rgb, t_exposure);";

/// The engine's call: the whole of Exposure, masks included.
const ENGINE_CALL: &str = "var processed_rgb = ag_engine_scene_linear(locally_contrasted_rgb, Px(absolute_coord, color_from_texture, 0u));";

/// The mask loop's own line for Exposure, and the line the sum is cleared
/// after: the shader's one place for the masks' part of what the engine took.
const LOOP_LINE: &str = "            t_exposure += m.exposure * influence;";
const CLEAR_LINE: &str = "    var t_exposure = adjustments.global.exposure;";

/// Where the global slots end and the masks' rows start, and how many additive
/// slots a mask has: from the registry, never written by hand.
struct Layout {
    slots: Vec<AppSlots>,
    global: usize,
    per_mask: usize,
}

fn layout() -> Layout {
    let slots = app_slots(registry());
    let global = slots.last().map_or(0, |s| s.slots.end);
    let per_mask = slots
        .iter()
        .filter(|s| s.additive)
        .map(|s| s.slots.len())
        .sum();
    Layout {
        slots,
        global,
        per_mask,
    }
}

/// The app's `ag_param`: the storage read, plus the masks' summed share for
/// each additive slot, and the two functions of the mask loop. Every index is
/// a constant, written out slot by slot: FXC on WARP ran loops over the private
/// array wrongly (the picture came out flat).
fn accessor(layout: &Layout) -> String {
    let (base, k) = (layout.global, layout.per_mask);
    assert!(k > 0, "a registry with nothing additive has no masks' part");
    let (mut adds, mut clear, mut add) = (String::new(), String::new(), String::new());
    let mut at = 0;
    for s in layout.slots.iter().filter(|s| s.additive) {
        for (n, slot) in s.slots.clone().enumerate() {
            let held = at + n;
            adds.push_str(&format!(
                "    if (i == {slot}u) {{ v += ag_msum_{held}; }}
"
            ));
            clear.push_str(&format!(
                "    ag_msum_{held} = vec4<f32>(0.0);
"
            ));
            add.push_str(&format!(
                "    ag_msum_{held} += ag_params[{base}u + m * {k}u + {held}u] * influence;
"
            ));
        }
        at += s.slots.len();
    }
    let vars: String = (0..k)
        .map(|n| {
            format!(
                "var<private> ag_msum_{n}: vec4<f32>;
"
            )
        })
        .collect();
    format!(
        "{vars}fn ag_param(i: u32) -> vec4<f32> {{
    var v = ag_params[i];
{adds}    return v;
}}
         fn ag_mask_clear() {{
{clear}}}
         fn ag_mask_add(m: u32, influence: f32) {{
{add}}}
"
    )
}

/// `classic` with `old` replaced by `new`, which must be there exactly once.
fn replaced(classic: &str, old: &str, new: &str) -> Result<String, String> {
    let hits = classic.matches(old).count();
    if hits != 1 {
        return Err(format!(
            "expected exactly one `{old}` in the shader, found {hits}"
        ));
    }
    Ok(classic.replace(old, new))
}

/// The main shader with the engine's Exposure in it. `Err` when a line it
/// changes is not found exactly once, as for the export variant.
pub fn argentum_source(classic: &str) -> Result<String, String> {
    let layout = layout();
    let swapped = replaced(classic, HAND_CALL, ENGINE_CALL)?;
    let swapped = replaced(
        &swapped,
        LOOP_LINE,
        &format!(
            "{LOOP_LINE}
            ag_mask_add(i, influence);"
        ),
    )?;
    let swapped = replaced(
        &swapped,
        CLEAR_LINE,
        &format!(
            "{CLEAR_LINE}
    ag_mask_clear();"
        ),
    )?;
    Ok(format!(
        "struct Px {{ coord: vec2<u32>, input: vec3<f32>, p: u32, }}
         @group(0) @binding({BINDING}) var<storage, read> ag_params: array<vec4<f32>>;
         {}{}
{swapped}",
        accessor(&layout),
        app_source(registry()),
    ))
}

/// The engine's parameters of the render's global adjustments, laid out by
/// `app_slots`: the engine packs them, from the edit the adapter makes of the
/// resolved values.
pub fn params_of(adjustments: &AllAdjustments) -> Vec<[f32; 4]> {
    packed_by_engine(adjustments.global.exposure)
}

/// The same for one mask's own adjustments: all the slots, of which the
/// additive ones are its row.
pub fn mask_params_of(mask: &MaskAdjustments) -> Vec<[f32; 4]> {
    packed_by_engine(mask.exposure)
}

fn packed_by_engine(exposure: f32) -> Vec<[f32; 4]> {
    let doc = crate::mods::engine_adapter::edit_of_resolved(exposure);
    app_params(registry(), &doc).unwrap_or_else(|e| {
        // The adapter's own document: it reads. Rest, rather than a panic in a render.
        debug_assert!(false, "the adapter's edit does not read: {e}");
        vec![[0.0; 4]; layout().global]
    })
}

/// The buffer's whole contents for a render: the global slots, then each
/// mask's row of additive slots, as many rows as the app has masks at most.
fn packed(adjustments: &AllAdjustments, layout: &Layout) -> Vec<[f32; 4]> {
    let mut out = params_of(adjustments);
    out.resize(layout.global + MAX_MASKS * layout.per_mask, [0.0; 4]);
    let masks = adjustments
        .mask_adjustments
        .iter()
        .take((adjustments.mask_count as usize).min(MAX_MASKS));
    for (i, mask) in masks.enumerate() {
        let all = mask_params_of(mask);
        let row = layout
            .slots
            .iter()
            .filter(|s| s.additive)
            .flat_map(|s| s.slots.clone());
        for (n, slot) in row.enumerate() {
            out[layout.global + i * layout.per_mask + n] = all[slot];
        }
    }
    out
}

/// `ag_params`: the engine's tools' parameters, global and each mask's.
pub struct Params {
    buffer: wgpu::Buffer,
    layout: Layout,
}

impl Params {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = layout();
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Engine Params"),
                size: Self::bytes(&layout),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layout,
        }
    }

    fn bytes(layout: &Layout) -> u64 {
        16 * (layout.global + MAX_MASKS * layout.per_mask) as u64
    }

    /// Its entry in the main shader's layout.
    pub fn layout_entry() -> wgpu::BindGroupLayoutEntry {
        wgpu::BindGroupLayoutEntry {
            binding: BINDING,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(Self::bytes(&layout())),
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

    /// Writes this render's parameters, before its first tile: the whole
    /// buffer, a few hundred bytes, with the other per-render uniforms. No
    /// picture or bitmap goes with it.
    pub fn write(&self, queue: &wgpu::Queue, adjustments: &AllAdjustments) {
        queue.write_buffer(
            &self.buffer,
            0,
            bytemuck::cast_slice(&packed(adjustments, &self.layout)),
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

    /// Two packings agree to the last float but one: the render's resolved
    /// numbers go back through the sliders' scale.
    fn near(got: &[[f32; 4]], want: &[[f32; 4]], what: &str) {
        assert_eq!(got.len(), want.len(), "{what}");
        for (g, w) in got.iter().zip(want) {
            for c in 0..4 {
                assert!(
                    (g[c] - w[c]).abs() <= 1e-5 * w[c].abs().max(1.0),
                    "{what}: {g:?} vs {w:?}"
                );
            }
        }
    }

    /// The numbers the render feeds the engine are the ones the adapter maps
    /// an edit to, for every stored edit.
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
                let want = app_params(registry(), &doc).unwrap();
                near(&params_of(&all), &want, &format!("{release} {name}"));
            }
        }
    }

    /// A mask's own adjustments map to the number the render packs for it, and
    /// the buffer holds the global slot, then each mask's row.
    #[test]
    fn a_masks_params_are_what_the_adapter_maps() {
        let mask = |id: &str, adjustments: serde_json::Value| {
            serde_json::json!({
                "id": id, "name": id, "visible": true, "invert": false,
                "adjustments": adjustments,
                "subMasks": [{ "id": "s", "type": "radial", "visible": true,
                               "mode": "additive", "parameters": {} }],
            })
        };
        let edit = serde_json::json!({
            "exposure": 0.4,
            "masks": [
                mask("a", serde_json::json!({ "exposure": -1.6 })),
                mask("b", serde_json::json!({ "exposure": 2.0, "sectionVisibility": { "basic": false } })),
                mask("c", serde_json::json!({ "contrast": 20 })),
            ],
        });
        let all = crate::image_processing::get_all_adjustments_from_json(
            &edit,
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert_eq!(all.mask_count, 3);
        for (i, mask) in edit["masks"].as_array().unwrap().iter().enumerate() {
            let doc = crate::mods::engine_adapter::edit_of(&mask["adjustments"]);
            let want = app_params(registry(), &doc).unwrap();
            near(
                &mask_params_of(&all.mask_adjustments[i]),
                &want,
                &format!("mask {i}"),
            );
        }
        let layout = layout();
        assert_eq!((layout.global, layout.per_mask), (1, 1));
        let buffer = packed(&all, &layout);
        assert_eq!(buffer.len(), 1 + MAX_MASKS);
        near(&buffer[..1], &params_of(&all), "the global slot");
        near(
            &buffer[1..2],
            &[[-2.0, 0.0, 0.0, 0.0]],
            "a slider unit is 1.25 stops",
        );
        assert_eq!(buffer[2][0], 0.0, "Basic's eye is off");
        assert_eq!(buffer[4][0], 0.0, "no mask there");
    }

    /// The accessor and the loop's two calls come from the registry's slots,
    /// and the shader says so once each.
    #[test]
    fn the_masks_part_comes_from_the_registrys_slots() {
        let source = argentum_source(SHADER_SOURCE).unwrap();
        assert_eq!(source.matches("ag_mask_add(i, influence);").count(), 1);
        assert_eq!(source.matches("    ag_mask_clear();").count(), 1);
        assert!(source.contains("if (i == 0u) { v += ag_msum_0; }"));
        assert!(source.contains("ag_params[1u + m * 1u + 0u]"));
        assert!(!source.contains("t_exposure - adjustments.global.exposure"));
    }
}
