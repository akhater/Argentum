//! The engine's path through the app's main shader, behind one switch
//! (DEC-46, step 1.2a). Ours.
//!
//! `ProcessingEngine::Classic` is today's shader, untouched: same text, same
//! bindings. `Argentum` swaps the hand-written global part of Exposure for the

//! Exposure, colour calibration, the HSL panel, Hue, Saturation and Vibrance for now), fed through one more storage binding, `ag_params`.
//! The masks' part is the plan's way (DEC-46, 2.0b): a tool declared
//! `Masks::Additive` has its packed parameters of every mask added, weighted by
//! the mask's influence at the pixel, to the global ones, and the anchor runs
//! once on the sum. The app's `ag_param(i)` is the storage read plus that sum
//! for the slots `argentum_engine::app_slots` marks additive; just before each
//! anchor's call the shader makes the sum in a pass over the masks of its own
//! (`mask_sums`), as the shader's own loop does for what it keeps by hand.
//!
//! The switch lives in the pipeline cache (`PipelineCache::select`), is never
//! read from the environment, and nothing in a release path turns it on yet:
//! the tests and `render_ab` do, and step 1.2b's setting will.
//!
//! The parameters are the render's resolved values (Exposure in stops, Hue in
//! degrees, Saturation and Vibrance as the shader takes them), put back on the sliders by
//! `engine_adapter::edit_of_resolved` and packed by the engine
//! (`argentum_engine::app_params`): the global edit's, and each mask's own.
//!
//! `ag_params` is one buffer: the global slots, then `MAX_MASKS` rows of the
//! additive slots, one row per mask. (A buffer of its own for the masks would
//! be the eighth storage buffer of the main pass, the least a GL device has.)

use argentum_engine::tools::ag_exposure::AgExposure;
use argentum_engine::tools::rr_color_calibration::RrColorCalibration;
use argentum_engine::tools::rr_hsl::RrHsl;
use argentum_engine::tools::rr_hue::RrHue;
use argentum_engine::tools::rr_presence::RrPresence;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use argentum_engine::{AppSlots, Registry, Stage, app_params, app_slots, app_source};
use serde::{Deserialize, Serialize};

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
    static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
        Registry::new()
            .with::<AgExposure>()
            .with::<RrColorCalibration>()
            .with::<RrHsl>()
            .with::<RrHue>()
            .with::<RrPresence>()
    });
    &REGISTRY
}

/// The hand-written call the engine's takes the place of.
const HAND_CALL: &str =
    "var processed_rgb = apply_linear_exposure(locally_contrasted_rgb, t_exposure);";

/// The engine's call: the whole of Exposure, masks included.
const ENGINE_CALL: &str = "var processed_rgb = ag_engine_scene_linear(locally_contrasted_rgb, Px(absolute_coord, color_from_texture, 0u));";

/// One hand-written call the engine's anchor takes the place of: the call
/// the shader has, what stands there instead, and the anchor it is.
struct Swap {
    hand: &'static str,
    engine: &'static str,
    stage: Stage,
}

/// Exposure (`ag_exposure`, `SceneLinear`).
const EXPOSURE: Swap = Swap {
    hand: HAND_CALL,
    engine: ENGINE_CALL,
    stage: Stage::SceneLinear,
};

/// Colour calibration, the HSL panel, Hue, then Saturation and Vibrance
/// (`rr_color_calibration`, `rr_hsl`, `rr_hue`, `rr_presence`, `Color`): the
/// anchor takes the four calls' place, in the app's order (the registry's
/// order at an anchor); the sums the hand code kept for them, global and each
/// mask's part, go, the engine's replacing both.
const COLOR: Swap = Swap {
    hand: "    composite_rgb_linear = apply_color_calibration(composite_rgb_linear, adjustments.global.color_calibration);
    composite_rgb_linear = apply_hsl_panel(composite_rgb_linear, final_hsl, absolute_coord_i);
    composite_rgb_linear = apply_hue_shift(composite_rgb_linear, t_hue);
    composite_rgb_linear = apply_creative_color(composite_rgb_linear, t_saturation, t_vibrance);",
    engine: "    composite_rgb_linear = ag_engine_color(composite_rgb_linear, Px(absolute_coord, color_from_texture, 0u));",
    stage: Stage::Color,
};
fn color_hand_lines() -> Vec<String> {
    let mut lines: Vec<String> = [
        "    var t_saturation = adjustments.global.saturation;
",
        "    var t_vibrance = adjustments.global.vibrance;
",
        "            t_saturation += m.saturation * influence;
",
        "            t_vibrance += m.vibrance * influence;
",
        "    var t_hue = adjustments.global.hue;
",
        "            t_hue += m.hue * influence;
",
    ]
    .map(String::from)
    .into();
    // The HSL panel's eight bands: the sums, global and each mask's part, and
    // the struct the call takes them in.
    for b in 0..8 {
        lines.push(format!(
            "    var h{b}_h = adjustments.global.hsl[{b}].hue; var h{b}_s = adjustments.global.hsl[{b}].saturation; var h{b}_l = adjustments.global.hsl[{b}].luminance;
"
        ));
        lines.push(format!(
            "            h{b}_h += m.hsl[{b}].hue * influence; h{b}_s += m.hsl[{b}].saturation * influence; h{b}_l += m.hsl[{b}].luminance * influence;
"
        ));
    }
    lines.push(
        "    let final_hsl = HslBands(
        vec4<f32>(h0_h, h1_h, h2_h, h3_h), vec4<f32>(h4_h, h5_h, h6_h, h7_h),
        vec4<f32>(h0_s, h1_s, h2_s, h3_s), vec4<f32>(h4_s, h5_s, h6_s, h7_s),
        vec4<f32>(h0_l, h1_l, h2_l, h3_l), vec4<f32>(h4_l, h5_l, h6_l, h7_l)
    );
"
        .into(),
    );
    lines
}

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

/// The module-scope variables for the masks' summed share of each additive
/// slot, and `ag_param`: the storage read, plus the sum for the slot.
fn accessor(layout: &Layout) -> String {
    assert!(
        layout.per_mask > 0,
        "a registry with nothing additive has no masks' part"
    );
    let mut out: String = (0..layout.per_mask)
        .map(|n| {
            format!(
                "var<private> ag_msum_{n}: vec4<f32>;
"
            )
        })
        .collect();
    out.push_str(
        "fn ag_param(i: u32) -> vec4<f32> {
    var v = ag_params[i];
",
    );
    for (held, slot) in additive(layout).map(|(_, held, slot)| (held, slot)) {
        out.push_str(&format!(
            "    if (i == {slot}u) {{ v += ag_msum_{held}; }}
"
        ));
    }
    out.push_str(
        "    return v;
}
",
    );
    out
}

/// Each additive slot: the anchor it runs at, its place in a mask's row, and
/// its place in `ag_params`' global slots.
fn additive(layout: &Layout) -> impl Iterator<Item = (Stage, usize, usize)> + '_ {
    layout
        .slots
        .iter()
        .filter(|s| s.additive)
        .flat_map(|s| s.slots.clone().map(move |slot| (s.stage, slot)))
        .enumerate()
        .map(|(held, (stage, slot))| (stage, held, slot))
}

/// The masks' share of the slots of the tools at `stage`, summed where the
/// anchor is called: its own pass over the masks, weighted by the influence
/// at the pixel, as the shader's mask loop does for what it keeps by hand.
///
/// THE RULE: no mask sum may live from the shader's mask loop to a later
/// anchor. What FXC (DirectX 12 on WARP, the CI's software device) does with
/// it: with the sums made in the mask loop and read at the colour anchor,
/// 1700 lines further down in `main`, the picture of an edit with no mask at
/// all came out wrong (the manual chromatic aberration check read 0.99 where
/// 0.71 was the brightest neighbour; a variant read black), though the same
/// text is right on Vulkan, Metal, Mesa, DirectX 12 on a GPU and in Classic.
/// Keeping the sums in locals, in module-scope variables, written in the loop
/// or published just before the call made no difference; only a short pass
/// of its own right before each anchor's call did. The price is a lookup per
/// mask for each anchor that has an additive tool, where a render has masks.
///
/// THE FORM: one loop per anchor, however many slots it holds, and no branch
/// in it: the weight is `select(0.0, influence, influence > 0.001)` and each
/// sum is `s = s + row * w`. With an `if (influence > 0.001) { s += ... }`
/// around two or more sums in one loop, FXC on WARP rendered a flat picture
/// (the mask's own noise reduction check); a loop per slot worked but cost a
/// lookup per mask more for each slot. The weight is the same as the hand
/// loop's, 0 below its threshold, so a render gives the same numbers.
/// `the_engine_path_agrees_with_classic` (mods/engine_params.rs) holds this
/// on every backend, masks and all.
fn mask_sums(layout: &Layout, stage: Stage) -> String {
    let (base, k) = (layout.global, layout.per_mask);
    let held: Vec<usize> = additive(layout)
        .filter(|(s, ..)| *s == stage)
        .map(|(_, held, _)| held)
        .collect();
    if held.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for h in &held {
        out.push_str(&format!(
            "    var ag_s{h} = vec4<f32>(0.0);
"
        ));
    }
    out.push_str(
        "    for (var i = 0u; AG_MASKS && i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        let w = select(0.0, influence, influence > 0.001);
",
    );
    for h in &held {
        out.push_str(&format!(
            "        ag_s{h} = ag_s{h} + ag_params[{base}u + i * {k}u + {h}u] * w;
"
        ));
    }
    out.push_str(
        "    }
",
    );
    for h in &held {
        out.push_str(&format!(
            "    ag_msum_{h} = ag_s{h};
"
        ));
    }
    out
}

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
    // A checkout may have CRLF line endings (a Windows runner's does); the
    // swaps below match whole lines. Classic's own text is never touched.
    let mut swapped = classic.replace("\r\n", "\n");
    for swap in [&EXPOSURE, &COLOR] {
        let call = format!("{}{}", mask_sums(&layout, swap.stage), swap.engine);
        swapped = replaced(&swapped, swap.hand, &call)?;
    }
    for line in color_hand_lines() {
        swapped = replaced(&swapped, &line, "")?;
    }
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
    let g = &adjustments.global;
    packed_by_engine(&g.into())
}

/// The same for one mask's own adjustments: all the slots, of which the
/// additive ones are its row.
pub fn mask_params_of(mask: &MaskAdjustments) -> Vec<[f32; 4]> {
    packed_by_engine(&mask.into())
}

fn packed_by_engine(resolved: &crate::mods::engine_adapter::Resolved) -> Vec<[f32; 4]> {
    let doc = crate::mods::engine_adapter::edit_of_resolved(resolved);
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
pub(crate) mod tests {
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
            assert!(source.contains("fn ag_engine_color("));
            assert_eq!(source.matches("@binding(27)").count(), 1);
            compiles(&source);
        }
    }

    #[test]
    fn a_crlf_checkout_composes_the_same_source() {
        let lf = SHADER_SOURCE.replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        let from_crlf = argentum_source(&crlf).unwrap();
        assert_eq!(from_crlf, argentum_source(&lf).unwrap());
        assert!(!from_crlf.contains('\r'));
        compiles(&from_crlf);
    }

    #[test]
    fn the_engine_replaces_the_hand_call_once() {
        let source = argentum_source(SHADER_SOURCE).unwrap();
        assert!(!source.contains(EXPOSURE.hand));
        assert_eq!(source.matches("ag_engine_scene_linear(").count(), 2);
        assert!(!source.contains(COLOR.hand));
        assert_eq!(source.matches("ag_engine_color(").count(), 2);
        for line in color_hand_lines() {
            assert!(!source.contains(&line), "{line}");
        }
        assert!(
            source.contains("apply_creative_color(processed_color,"),
            "the centre's own call stays by hand"
        );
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

    /// What a backend makes of the engine path's masks: a picture with the
    /// edit's own Exposure, Saturation and Vibrance and two masks that carry
    /// theirs, through Classic and through the engine, the same to within
    /// rounding. (A flat or black picture from one of them is what a compiler
    /// that miscompiles the shader gives; WARP's did.)
    pub(crate) fn the_engine_path_agrees_with_classic(ctx: &crate::image_processing::GpuContext) {
        let (w, h) = (64u32, 16u32);
        let image = image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(w, h, |x, y| {
            image::Rgb([
                0.1 + 0.8 * x as f32 / w as f32,
                0.2 + 0.5 * y as f32 / h as f32,
                0.15 + 0.3 * ((x + y) % 7) as f32 / 7.0,
            ])
        }));
        let fade = std::sync::Arc::new(image::GrayImage::from_fn(w, h, |x, _| {
            image::Luma([(255 * x / w) as u8])
        }));
        let inverse = std::sync::Arc::new(image::GrayImage::from_fn(w, h, |x, _| {
            image::Luma([255 - (255 * x / w) as u8])
        }));
        let mask = |id: &str, adjustments: serde_json::Value| {
            serde_json::json!({
                "id": id, "name": id, "visible": true, "invert": false,
                "adjustments": adjustments,
                "subMasks": [{ "id": "s", "type": "radial", "visible": true,
                               "mode": "additive", "parameters": {} }],
            })
        };
        let edit = serde_json::json!({
            "exposure": 0.3, "saturation": 25, "vibrance": 35, "hue": 40,
            "colorCalibration": { "redHue": 40, "greenSaturation": -30, "shadowsTint": 25, "blueHue": -35 },
            "hsl": { "reds": { "hue": 30, "saturation": -20 }, "greens": { "luminance": 40 }, "blues": { "hue": -50, "saturation": 35 } },
            "masks": [
                mask("a", serde_json::json!({ "exposure": 0.8, "saturation": -40, "vibrance": 30, "hue": -70, "hsl": { "reds": { "hue": -40, "luminance": 30 }, "yellows": { "saturation": 60 } } })),
                mask("b", serde_json::json!({ "saturation": 60, "vibrance": -50, "hue": 90, "hsl": { "greens": { "hue": 50, "saturation": -50 }, "blues": { "luminance": -40 } } })),
            ],
        });
        let render = |engine| {
            ctx.pipelines.select(engine);
            let all = crate::image_processing::get_all_adjustments_from_json(
                &edit,
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            assert_eq!(all.mask_count, 2);
            crate::mods::export_precision::render_high_precision(
                ctx,
                &image,
                crate::gpu_processing::RenderRequest {
                    adjustments: all,
                    mask_bitmaps: &[fade.clone(), inverse.clone()],
                    lut: None,
                    roi: None,
                },
            )
            .unwrap()
            .to_rgb32f()
            .into_raw()
        };
        let classic = render(ProcessingEngine::Classic);
        let engine = render(ProcessingEngine::Argentum);
        ctx.pipelines.select(ProcessingEngine::Classic);
        let worst = classic
            .iter()
            .zip(&engine)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 2e-3,
            "the engine path differs from Classic by {worst}"
        );
        let spread = classic.iter().cloned().fold(0.0f32, f32::max)
            - classic.iter().cloned().fold(1.0f32, f32::min);
        assert!(spread > 0.2, "a picture, not a flat one: {spread}");
    }

    /// What packing the buffer costs a render with the most masks, by hand.
    #[test]
    #[ignore = "timing; run by hand"]
    fn packing_thirty_two_masks_takes_microseconds() {
        let edit = serde_json::json!({
            "exposure": 0.3, "saturation": 20, "vibrance": 10,
            "masks": (0..MAX_MASKS).map(|i| serde_json::json!({
                "id": format!("m{i}"), "name": "m", "visible": true, "invert": false,
                "adjustments": { "exposure": 0.1, "saturation": 5, "vibrance": 5 },
                "subMasks": [{ "id": "s", "type": "radial", "visible": true,
                               "mode": "additive", "parameters": {} }],
            })).collect::<Vec<_>>(),
        });
        let all = crate::image_processing::get_all_adjustments_from_json(
            &edit,
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert_eq!(all.mask_count as usize, MAX_MASKS);
        let layout = layout();
        let _ = packed(&all, &layout);
        let mut times: Vec<f64> = (0..200)
            .map(|_| {
                let started = std::time::Instant::now();
                std::hint::black_box(packed(std::hint::black_box(&all), &layout));
                started.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        times.sort_by(f64::total_cmp);
        eprintln!(
            "packing {MAX_MASKS} masks: median {:.0} us, max {:.0} us",
            times[100], times[199]
        );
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
                let mut want = app_params(registry(), &doc).unwrap();
                if all.global.ag_black_white.is_on() {
                    // Black & white leaves Hue, Saturation and Vibrance out of
                    // the render (mods/black_white.rs): the render's number is
                    // the truth.
                    for slot in &mut want[3..] {
                        *slot = [0.0; 4];
                    }
                }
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
                mask("a", serde_json::json!({ "exposure": -1.6, "saturation": 35, "vibrance": -20, "hue": 25, "hsl": { "reds": { "hue": 10, "saturation": -20 }, "blues": { "luminance": 50 } } })),
                mask("b", serde_json::json!({ "exposure": 2.0, "saturation": 50, "hue": -40, "sectionVisibility": { "basic": false } })),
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
        assert_eq!((layout.global, layout.per_mask), (11, 9));
        let buffer = packed(&all, &layout);
        assert_eq!(buffer.len(), 11 + 9 * MAX_MASKS);
        near(&buffer[..11], &params_of(&all), "the global slots");
        let row = |i: usize| &buffer[11 + i * 9..20 + i * 9];
        near(
            row(0),
            &[
                [-2.0, 0.0, 0.0, 0.0],
                // The panel: hues, saturations, luminances, bands 0-3 then 4-7.
                [3.0, 0.0, 0.0, 0.0],
                [0.0; 4],
                [-0.2, 0.0, 0.0, 0.0],
                [0.0; 4],
                [0.0; 4],
                [0.0, 0.5, 0.0, 0.0],
                [25.0, 0.0, 0.0, 0.0],
                [0.35, -0.2, 0.0, 0.0],
            ],
            "a slider unit is 1.25 stops",
        );
        // Basic's eye is off: no exposure, no saturation; Hue's is Color's.
        near(
            row(1),
            &[
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [-40.0, 0.0, 0.0, 0.0],
                [0.0; 4],
            ],
            "Basic's eye is off",
        );
        assert_eq!(row(3), [[0.0; 4]; 9], "no mask there");
    }

    /// The accessor and the loop's two calls come from the registry's slots,
    /// and the shader says so once each.
    #[test]
    fn the_masks_part_comes_from_the_registrys_slots() {
        let source = argentum_source(SHADER_SOURCE).unwrap();
        // One pass over the masks before each of the two anchors, and none else.
        for held in 0..9 {
            let sum = format!("ag_s{held} = ag_s{held} + ag_params[11u + i * 9u + {held}u] * w;");
            assert_eq!(source.matches(&sum).count(), 1);
            assert_eq!(
                source
                    .matches(&format!("ag_msum_{held} = ag_s{held};"))
                    .count(),
                1
            );
        }
        assert!(source.contains("if (i == 0u) { v += ag_msum_0; }"));
        // Calibration holds slots 1 and 2 and sums nothing: the next sum is slot 3.
        assert!(source.contains("if (i == 3u) { v += ag_msum_1; }"));
        assert!(!source.contains("if (i == 1u) {"));
        assert!(source.contains("if (i == 10u) { v += ag_msum_8; }"));
        assert!(!source.contains("t_exposure - adjustments.global.exposure"));
    }
}
