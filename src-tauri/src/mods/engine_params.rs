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
//! The switch lives in the pipeline cache (`PipelineCache::select`). The app
//! selects `Argentum`, the engine, whenever it makes a GPU context; there is no
//! setting for it. Classic stays in the code only as our test reference: the
//! tests and `render_ab` select it on their own pipelines, and a debug build
//! reads `AG_ENGINE=classic` (`selected`). A release build never reads it.
//!
//! The parameters are the render's resolved values (Exposure in stops, Hue in
//! degrees, Saturation and Vibrance as the shader takes them), put back on the sliders by
//! `engine_adapter::edit_of_resolved` and packed by the engine
//! (`argentum_engine::app_params`): the global edit's, and each mask's own.
//!
//! `ag_params` is one buffer: the global slots, then `MAX_MASKS` rows of the
//! additive slots, one row per mask. (A buffer of its own for the masks would
//! be the eighth storage buffer of the main pass, the least a GL device has.)

use argentum_engine::tools::ag_dng_standard::AgDngStandard;
use argentum_engine::tools::ag_exposure::AgExposure;
use argentum_engine::tools::rm_black_white::RmBlackWhite;
use argentum_engine::tools::rm_blacks::RmBlacks;
use argentum_engine::tools::rm_camera_look::RmCameraLook;
use argentum_engine::tools::rm_color_grade::RmColorGrade;
use argentum_engine::tools::rm_dehaze::RmDehaze;
use argentum_engine::tools::rm_local_tone::RmLocalTone;
use argentum_engine::tools::rm_whites::RmWhites;
use argentum_engine::tools::rr_basic_tone::RrBasicTone;
use argentum_engine::tools::rr_color_calibration::RrColorCalibration;
use argentum_engine::tools::rr_curves::RrCurves;
use argentum_engine::tools::rr_hsl::RrHsl;
use argentum_engine::tools::rr_hue::RrHue;
use argentum_engine::tools::rr_presence::RrPresence;
use argentum_engine::tools::rr_white_balance::RrWhiteBalance;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use argentum_engine::{
    Anchor, AppSlots, Data, HostLaplacian, MeasuredInput, Measurements, Registry, Rgb, Stage,
    app_data, app_data_measured, app_params, app_params_measured, app_slots, app_source_sited,
    site_call, site_call_at,
};
use image::DynamicImage;

use crate::image_processing::{AllAdjustments, GlobalAdjustments, MAX_MASKS, MaskAdjustments};
use crate::mods::engine_adapter::{Resolved, edit_of_resolved};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Which path a render takes through the main shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessingEngine {
    /// The app's own hand-written stages: our test reference, until its removal.
    Classic,
    /// The engine's tools, where it has taken one over. What the app runs.
    #[default]
    Argentum,
}

impl ProcessingEngine {
    pub(crate) const COUNT: usize = 2;

    pub(crate) fn slot(self) -> usize {
        self as usize
    }
}

/// The key the removed "RAW engine" setting was stored under, in our preferences
/// file beside the profile library (mods/ag_settings.rs).
const RETIRED_KEY: &str = "processingEngine";

/// The engine renders go through: Argentum. A debug build (the tests, a
/// developer's run) reads `AG_ENGINE=classic` to compare against Classic; a
/// release build has no such switch.
pub fn selected() -> ProcessingEngine {
    #[cfg(debug_assertions)]
    if std::env::var("AG_ENGINE").is_ok_and(|v| v.eq_ignore_ascii_case("classic")) {
        return ProcessingEngine::Classic;
    }
    ProcessingEngine::Argentum
}

/// The choice is gone, so a value stored by an earlier release is removed at
/// startup: nobody stays on Classic by a stored "classic", and a name reused
/// later does not come back with its old value.
pub fn retire_stored_choice(library: &Path) {
    if let Err(e) = super::ag_settings::remove(library, RETIRED_KEY) {
        log::warn!("Could not remove the retired {RETIRED_KEY} preference: {e}");
    }
}

/// `ag_params` in the main shader's bind group, after `ag_bins` (26).
pub const BINDING: u32 = 27;

/// `ag_data`, the data of the tools that read some: one buffer for all of them, after
/// `ag_params`. The eighth storage buffer of the main pass, the least a GL device has.
pub const DATA_BINDING: u32 = 28;

/// The registry the app's Argentum variant runs: the tools it has taken over.
fn registry() -> &'static Registry {
    static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
        Registry::new()
            .with::<AgExposure>()
            .with::<RmBlacks>()
            .with::<RrColorCalibration>()
            .with::<RrHsl>()
            .with::<RrHue>()
            .with::<RrPresence>()
            .with::<RmBlackWhite>()
            .with::<RmWhites>()
            .with::<RmDehaze>()
            .with::<RmColorGrade>()
            .with::<RmLocalTone>()
            .with::<RrBasicTone>()
            .with::<RrCurves>()
            .with::<RrWhiteBalance>()
            .with::<AgDngStandard>()
            .with::<RmCameraLook>()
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

/// The tools the shader calls at their own site, not at their anchor: Blacks, where
/// the hand rule runs, in the local tone stage (`BLACKS`), Whites, Dehaze and Local tone likewise, and Colour Grading
/// in the grading stage (`GRADE_GLOBAL`, `GRADE_MASK`).
const SITED: &[&str] = &[
    "rm_blacks",
    "rm_whites",
    "rm_dehaze",
    "rm_color_grade",
    "rm_local_tone",
    "rr_basic_tone",
    "rr_curves",
    "rr_white_balance",
    "ag_dng_standard",
    "rm_camera_look",
];

/// Tools whose slots a mask adds to but that no site sums: the shader calls
/// `rr_basic_tone_apply` itself, on the values it holds (the masks' share already in them),
/// so the tool's own parameters are never read. Their slots are in no mask's row.
const UNSUMMED: &[&str] = &["rr_basic_tone", "rr_white_balance"];

/// The slots of `s` a mask's row holds.
fn summed(s: &AppSlots) -> &[usize] {
    if UNSUMMED.contains(&s.tool) {
        &[]
    } else {
        &s.additive
    }
}

/// The tools a mask calls with parameters of its own, all of them (a mask's grade is
/// mixed in by its influence, not added to the photo's): each mask has a block of the
/// whole tool's slots after the masks' additive rows.
const MASKED: &[&str] = &["rm_color_grade", "rr_curves"];

/// Colour grading in `ag_stage_grade` (modules.wgsl): the photo's block, and each marked
/// mask's mixed in by its influence. The hand function `rm_grade` and its gains
/// buffer stay for Classic.
/// Curves in the main pass: the photo's, then each mask's, mixed in by its influence. The
/// shader holds the two places with the picture as it is; a site on puts the tool's call
/// there. The engine's call is one call site that walks six curve passes (the luma curve on
/// red, green and blue, then each channel's own, the order the version they come from ran
/// them in): six inlined curve walks inside the mask loop made DirectX 12's software
/// renderer (WARP) compile a shader that wrote nothing at all.
const CURVES_GLOBAL: &str = "        var pass_rgb = base_srgb;";
const CURVES_MASK: &str = "                let mask_curved_srgb = pass_rgb;";
/// The RAW rendering (DNG Standard, Linear, Camera Look and the film looks) in `ag_stage_tone`:
/// the hand function is renamed, since the tool has a function of its name, and the stage calls
/// one that draws the same stage from the tools' steps with the look's two halves between them.
/// Modes 1 and 2 (a curve on each channel) stay as they are.
const DNG_HAND_HEADER: &str = DNG_HAND_RENAMED;
const DNG_HAND_CALL: &str =
    "        return ag_dng_standard_hand(linear, count, mode == 5u, judging);";
const DNG_ENGINE_FN: &str = "/// Argentum: the RAW rendering as the engine's tools draw it (ag_dng_standard, rm_camera_look).
fn ag_dng_standard_engine(linear: vec3<f32>, look: bool, judging: bool) -> vec3<f32> {
    let px = Px(vec2<u32>(0u, 0u), linear, AG_AT_RM_CAMERA_LOOK);
    var pro = ag_dng_standard_to_prophoto(linear);
    if (look) {
        pro = rm_camera_look_table(AG_SRGB_TO_PROPHOTO * linear, px);
    }
    var toned = ag_dng_standard_tone(pro, AG_AT_AG_DNG_STANDARD);
    if (look) {
        toned = rm_camera_look_curve(toned, px);
    }
    if (judging) {
        return ag_melissa(toned);
    }
    return linear_to_srgb(ag_dng_standard_from_prophoto(toned));
}

";
const DNG_HAND_RENAMED: &str = "fn ag_dng_standard_hand(linear: vec3<f32>, count: u32, look: bool, judging: bool) -> vec3<f32> {";
const GRADE_GLOBAL: &str = "        linear = rm_grade(linear, 0u);";
const GRADE_MASK: &str = "            linear = mix(linear, rm_grade(linear, i + 1u), influence);";

/// Whose sums a pass makes: every tool at an anchor the anchor calls, or one tool.
#[derive(Clone, Copy)]
enum Sums<'a> {
    Anchor(Stage),
    Tool(&'a str),
}

/// Negative Blacks by Camera Raw's response (`rm_blacks`): the engine's call in
/// the local tone stage where the hand rule has its own, after Whites. The call
/// is gated by the hand take (`blacks`, the summed slider below 0 under a rule
/// that takes it), which also leaves a positive Blacks, and any Blacks under
/// the old look, to the hand tone call. The hand function keeps its text under
/// another name, the engine's taking `rm_blacks`.
const BLACKS_HAND: &str = "    // Gains handed over: their Blacks 0 row is 1, not the buffer's 0.
    if (blacks < 0.0 && ag_local_tone[AG_BK_AT + AG_BK_ZERO_AT] == 1.0) {
        c = rm_blacks(c, blacks);
    }";
const BLACKS_FN: &str = "fn rm_blacks(color: vec3<f32>, s: f32) -> vec3<f32> {";
const BLACKS_FN_RENAMED: &str = "fn rm_blacks_hand(color: vec3<f32>, s: f32) -> vec3<f32> {";

/// Positive Whites by Camera Raw's response (`rm_whites`): the engine's call where the hand
/// rule has its own, before Blacks, gated by the hand take (`whites`, the summed slider
/// above 0 under a rule that takes it), which leaves a negative Whites and any Whites under
/// the old look to the hand tone call.
const WHITES_HAND: &str = "    let handed = whites > 0.0 && ag_local_tone[AG_WH_AT] == 1.0;
    c = select(c, rm_whites(c, whites), handed);";
const WHITES_FN: &str = "fn rm_whites(color: vec3<f32>, s: f32) -> vec3<f32> {";
const WHITES_FN_RENAMED: &str = "fn rm_whites_hand(color: vec3<f32>, s: f32) -> vec3<f32> {";

/// Shadows and Highlights by RAWmakase's rule (`rm_local_tone`): the engine's call where
/// the hand rule has its own, first in the stage, inside the hand take (the summed
/// sliders, taken when the rule is on and either is set). The map and curves are the
/// tool's data; the gain, log2, is left in `ag_log_gain` for Dehaze, as the hand rule's
/// `log_gain` is.
const LOCAL_TONE_HAND: &str =
    "            log_gain = rm_local_tone_log_gain(vec2<f32>(coord), size, get_luma(c), s, h);
            c *= exp2(log_gain);";

/// White balance as the engine's `rr_white_balance_apply`: the hand call (`apply_white_balance`) is
/// one call to it, on the summed log gains the shader holds (the photo's and the masks', from the
/// app's own reading of the photo's light) and the two matrices the uniform carries. The function
/// is the same text; the tool's own parameters are not read.
const WB_HAND: &str =
    "    composite_rgb_linear = apply_white_balance(composite_rgb_linear, t_wb_log_gains);";
const WB_ENGINE: &str = "    composite_rgb_linear = rr_white_balance_apply(composite_rgb_linear, t_wb_log_gains, adjustments.global.wb_rgb_to_lms_matrix, adjustments.global.wb_lms_to_rgb_matrix);";

/// Contrast, Highlights, Shadows, Whites and Blacks as the engine's `rr_basic_tone_apply`: the two
/// hand calls (`apply_tonal_adjustments`, `apply_highlights_adjustment`) are one call to it, on the
/// detail and the sliders the shader holds at that point (the earlier pieces have taken theirs, a
/// mask's are added in). The functions are the same text; the tool's own parameters are not read.
const TONE_HAND: &str = "    composite_rgb_linear = apply_tonal_adjustments(composite_rgb_linear, tonal_log_detail, tonal_mid_detail, is_raw, t_contrast, t_shadows, t_whites, t_blacks);
    composite_rgb_linear = apply_highlights_adjustment(composite_rgb_linear, tonal_log_detail, tonal_mid_detail, is_raw, t_highlights);";
const TONE_ENGINE: &str = "    composite_rgb_linear = rr_basic_tone_apply(composite_rgb_linear, tonal_log_detail, tonal_mid_detail, t_contrast, t_shadows, t_whites, t_blacks, t_highlights);";

/// Dehaze by RAWmakase's model (`rm_dehaze`): the engine's call where the hand rule has
/// its own, first of the three, gated by the hand take (`dehaze`, the summed slider, 0
/// when the model does not take it). The haze is the tool's data (`ag_data`), the picture's
/// size `ag_size()`, and `ag_log_gain` what the airlight has been multiplied by since it was
/// measured, beyond the render's Exposure that the tool's parameters hold: the local tone
/// gain and the pixel's Exposure from masks.
const DEHAZE_HAND: &str = "    if (dehaze != 0.0 && ag_local_tone[AG_DH_AT] >= 1.0) {
        c = rm_dehaze(c, vec2<f32>(coord), size, dehaze, exp2(exposure + log_gain));
    }";
const DEHAZE_FN: &str = "fn rm_dehaze(color: vec3<f32>, pos: vec2<f32>, size: vec2<f32>, s: f32, gain: f32) -> vec3<f32> {";
const DEHAZE_FN_RENAMED: &str = "fn rm_dehaze_hand(color: vec3<f32>, pos: vec2<f32>, size: vec2<f32>, s: f32, gain: f32) -> vec3<f32> {";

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
/// The hand stage of B&W, after the colour controls (`ag_stage_color`).
const BLACK_WHITE_HAND: &str = "    composite_rgb_linear = ag_stage_color(composite_rgb_linear);  // Argentum: the colour anchor, see modules.wgsl
";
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
    /// The values of data all the tools read, in all.
    data: usize,
    /// Each `MASKED` tool: its slots among the global ones, and where in a mask's
    /// block they start. The blocks follow the masks' additive rows.
    blocks: Vec<(&'static str, std::ops::Range<usize>, usize)>,
    block_len: usize,
}

impl Layout {
    /// Where the first mask's block starts.
    fn blocks_at(&self) -> usize {
        self.global + MAX_MASKS * self.per_mask
    }

    /// The buffer's length in slots.
    fn len(&self) -> usize {
        self.blocks_at() + MAX_MASKS * self.block_len
    }
}

fn layout() -> Layout {
    let slots = app_slots(registry());
    let global = slots.last().map_or(0, |s| s.slots.end);
    let per_mask = slots.iter().map(|s| summed(s).len()).sum();
    let data = slots.iter().map(|s| s.data.end).max().unwrap_or(0);
    let mut blocks = Vec::new();
    let mut block_len = 0;
    for tool in MASKED {
        let s = slots
            .iter()
            .find(|s| s.tool == *tool)
            .expect("a masked tool is in the registry");
        blocks.push((*tool, s.slots.clone(), block_len));
        block_len += s.slots.len();
    }
    Layout {
        slots,
        global,
        per_mask,
        data,
        blocks,
        block_len,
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
    for (held, slot) in additive(layout).map(|(_, _, held, slot)| (held, slot)) {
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
fn additive(layout: &Layout) -> impl Iterator<Item = (Stage, &'static str, usize, usize)> + '_ {
    layout
        .slots
        .iter()
        .flat_map(|s| summed(s).iter().map(move |slot| (s.stage, s.tool, *slot)))
        .enumerate()
        .map(|(held, (stage, tool, slot))| (stage, tool, held, slot))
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
/// `the_engine_render_is_the_recorded_one` (mods/engine_params.rs) holds this
/// on every backend, masks and all.
fn mask_sums(layout: &Layout, at: Sums, coord: &str) -> String {
    let (base, k) = (layout.global, layout.per_mask);
    let held: Vec<usize> = additive(layout)
        .filter(|(stage, tool, ..)| match at {
            Sums::Anchor(s) => *stage == s && !SITED.contains(tool),
            Sums::Tool(id) => *tool == id,
        })
        .map(|(_, _, held, _)| held)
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
        &"    for (var i = 0u; AG_MASKS && i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, COORD);
        let w = select(0.0, influence, influence > 0.001);
"
        .replace("COORD", coord),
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

/// The sites of the generated shader, each one tool or anchor the shader calls where the
/// hand code was: what the picture's edit uses decides which of them are compiled in. A
/// site left out is not called, which is what it comes to when its parameters are at rest;
/// the kernel without it is smaller (fewer registers, the largest cost of the engine path).
pub const SITE_NAMES: [&str; 11] = [
    "exposure",
    "color",
    "blacks",
    "whites",
    "dehaze",
    "tone",
    "wb",
    "local_tone",
    "grade",
    "curves",
    "rendering",
];

/// The sites that are compiled in together: the first group always, the others when any of
/// their sites is used. A site not in a group (none now) stands alone; a test holds every
/// site to one group.
pub const SITE_GROUPS: [&[&str]; 4] = [
    &["exposure", "tone", "wb"],
    &["blacks", "whites", "dehaze", "local_tone"],
    &["color", "grade", "rendering"],
    &["curves"],
];

/// The set of sites compiled in: one bit per entry of [`SITE_NAMES`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Live(u16);

impl Live {
    /// Every site: the full kernel.
    pub const ALL: Live = Live((1 << SITE_NAMES.len()) - 1);

    fn bit(site: &str) -> u16 {
        let at = SITE_NAMES.iter().position(|n| *n == site);
        1 << at.unwrap_or_else(|| panic!("no site called {site}"))
    }

    pub fn has(self, site: &str) -> bool {
        self.0 & Self::bit(site) != 0
    }

    pub fn with(self, site: &str) -> Live {
        Live(self.0 | Self::bit(site))
    }

    /// This set without `site`.
    #[cfg(test)]
    fn without(self, site: &str) -> Live {
        Live(self.0 & !Self::bit(site))
    }

    /// Whether this set has every site `other` has.
    pub fn covers(self, other: Live) -> bool {
        self.0 & other.0 == other.0
    }

    pub const NONE: Live = Live(0);

    /// How many sites.
    pub fn count(self) -> u32 {
        self.0.count_ones()
    }

    /// The sites of every group this set touches, and the basic group always: the variant
    /// key a render takes, so that a session settles on a few passes however its sliders
    /// move (compiling one takes seconds on DirectX 12).
    pub fn grouped(self) -> Live {
        let mut out = Live::NONE;
        for (n, group) in SITE_GROUPS.iter().enumerate() {
            let touched = n == 0 || group.iter().any(|s| self.has(s));
            if touched {
                out = group.iter().fold(out, |l, s| l.with(s));
            }
        }
        out
    }
}

/// The text of one change to the shader: the hand code it replaces, what stands there with
/// its site compiled in, and what stands there without it.
struct Change {
    site: &'static str,
    hand: &'static str,
    on: String,
    off: &'static str,
}

/// The main shader with the engine's tools in it, all of them compiled in. `Err` when a line
/// it changes is not found exactly once, as for the export variant.
#[cfg(test)]
pub fn argentum_source(classic: &str) -> Result<String, String> {
    argentum_source_for(classic, Live::ALL)
}

/// The same with only the sites of `live` compiled in: the other sites' calls are left out.
pub fn argentum_source_for(classic: &str, live: Live) -> Result<String, String> {
    let layout = layout();
    // A checkout may have CRLF line endings (a Windows runner's does); the
    // swaps below match whole lines. Classic's own text is never touched.
    let mut swapped = classic.replace("\r\n", "\n");
    let anchor = |swap: &Swap| {
        format!(
            "{}{}",
            mask_sums(&layout, Sums::Anchor(swap.stage), "absolute_coord"),
            swap.engine
        )
    };
    let local_tone_on = format!(
        "{}            {}
            log_gain = ag_log_gain;",
        mask_sums(&layout, Sums::Tool("rm_local_tone"), "coord"),
        site_call("rm_local_tone", "coord", "c"),
    );
    let at_of = |tool: &str| {
        layout
            .blocks
            .iter()
            .find(|(t, ..)| *t == tool)
            .map(|(_, _, at)| *at)
            .unwrap_or_else(|| panic!("the {tool} block"))
    };
    let grade_call = |slot: &str| {
        format!(
            "var c = linear;
        {}",
            site_call_at("rm_color_grade", "coord", "linear", slot)
        )
    };
    let mask_slot = |at: usize| {
        format!(
            "{}u + i * {}u + {}u",
            layout.blocks_at(),
            layout.block_len,
            at
        )
    };
    let changes = [
        Change {
            site: "exposure",
            hand: EXPOSURE.hand,
            on: anchor(&EXPOSURE),
            off: "var processed_rgb = locally_contrasted_rgb;",
        },
        Change {
            site: "color",
            hand: COLOR.hand,
            on: anchor(&COLOR),
            off: "",
        },
        Change {
            site: "blacks",
            hand: BLACKS_HAND,
            on: format!(
                "    if (blacks < 0.0) {{
{}        {}
    }}",
                mask_sums(&layout, Sums::Tool("rm_blacks"), "coord"),
                site_call("rm_blacks", "coord", "c"),
            ),
            off: "",
        },
        Change {
            site: "whites",
            hand: WHITES_HAND,
            on: format!(
                "    if (whites > 0.0) {{
{}        {}
    }}",
                mask_sums(&layout, Sums::Tool("rm_whites"), "coord"),
                site_call("rm_whites", "coord", "c"),
            ),
            off: "",
        },
        Change {
            site: "dehaze",
            hand: DEHAZE_HAND,
            on: format!(
                "    if (dehaze != 0.0) {{
{}        ag_log_gain = log_gain + exposure - adjustments.global.exposure;
        {}
    }}",
                mask_sums(&layout, Sums::Tool("rm_dehaze"), "coord"),
                site_call("rm_dehaze", "coord", "c"),
            ),
            off: "",
        },
        Change {
            site: "tone",
            hand: TONE_HAND,
            on: TONE_ENGINE.into(),
            off: "",
        },
        Change {
            site: "wb",
            hand: WB_HAND,
            on: WB_ENGINE.into(),
            off: "",
        },
        Change {
            site: "grade",
            hand: GRADE_GLOBAL,
            on: format!(
                "        {{
        {}
        linear = c;
        }}",
                grade_call("AG_AT_RM_COLOR_GRADE")
            ),
            off: "",
        },
        Change {
            site: "grade",
            hand: GRADE_MASK,
            on: format!(
                "            {{
            {}
            linear = mix(linear, c, influence);
            }}",
                grade_call(&mask_slot(at_of("rm_color_grade")))
            ),
            off: "",
        },
        Change {
            site: "local_tone",
            hand: LOCAL_TONE_HAND,
            on: local_tone_on,
            off: "",
        },
        Change {
            site: "curves",
            hand: CURVES_GLOBAL,
            on: format!(
                "        var pass_rgb = base_srgb;
        {{
        var c = pass_rgb;
        {}
        pass_rgb = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
        }}",
                site_call_at("rr_curves", "absolute_coord", "c", "AG_AT_RR_CURVES")
            ),
            off: CURVES_GLOBAL,
        },
        Change {
            site: "curves",
            hand: CURVES_MASK,
            on: format!(
                "                var mask_curved_srgb = pass_rgb;
                {{
                var c = pass_rgb;
                {}
                mask_curved_srgb = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
                }}",
                site_call_at(
                    "rr_curves",
                    "absolute_coord",
                    "c",
                    &mask_slot(at_of("rr_curves"))
                )
            ),
            off: CURVES_MASK,
        },
        // The RAW rendering: the hand function is renamed either way, since the tool has a
        // function of its name; with the site on the tone stage calls the one the tools'
        // steps make, with it off the hand one it always called.
        Change {
            site: "rendering",
            hand: DNG_HAND_HEADER,
            on: format!("{DNG_ENGINE_FN}{DNG_HAND_RENAMED}"),
            off: DNG_HAND_RENAMED,
        },
        Change {
            site: "rendering",
            hand: DNG_HAND_CALL,
            on: "        return ag_dng_standard_engine(linear, mode == 5u, judging);".into(),
            off: DNG_HAND_CALL,
        },
    ];
    for change in &changes {
        let text = if live.has(change.site) {
            change.on.as_str()
        } else {
            change.off
        };
        swapped = replaced(&swapped, change.hand, text)?;
    }
    // The hand functions the engine's tools take the names of keep their text, renamed.
    swapped = replaced(&swapped, BLACKS_FN, BLACKS_FN_RENAMED)?;
    swapped = replaced(&swapped, WHITES_FN, WHITES_FN_RENAMED)?;
    swapped = replaced(&swapped, DEHAZE_FN, DEHAZE_FN_RENAMED)?;
    for line in color_hand_lines() {
        swapped = replaced(&swapped, &line, "")?;
    }
    // B&W is the Color anchor's last tool: the hand stage that turned the photo grey stands
    // aside for it.
    swapped = replaced(&swapped, BLACK_WHITE_HAND, "")?;
    Ok(format!(
        "struct Px {{ coord: vec2<u32>, input: vec3<f32>, p: u32, }}
         @group(0) @binding({BINDING}) var<storage, read> ag_params: array<vec4<f32>>;
         @group(0) @binding({DATA_BINDING}) var<storage, read> ag_data_buffer: array<f32>;
         var<private> ag_log_gain: f32;
         fn ag_data(i: u32) -> f32 {{ return ag_data_buffer[i]; }}
         fn ag_size() -> vec2<f32> {{ return vec2<f32>(textureDimensions(input_texture)); }}
         fn ag_tonal_detail(px: Px) -> vec2<f32> {{ return vec2<f32>(0.0); }}
         {}{}
{swapped}",
        accessor(&layout),
        app_source_sited(registry(), SITED),
    ))
}

/// The tools each site calls.
const SITE_TOOLS: [(&str, &[&str]); 10] = [
    ("exposure", &["ag_exposure"]),
    (
        "color",
        &[
            "rr_color_calibration",
            "rr_hsl",
            "rr_hue",
            "rr_presence",
            "rm_black_white",
        ],
    ),
    ("blacks", &["rm_blacks"]),
    ("whites", &["rm_whites"]),
    ("dehaze", &["rm_dehaze"]),
    ("tone", &["rr_basic_tone"]),
    ("wb", &["rr_white_balance"]),
    ("local_tone", &["rm_local_tone"]),
    ("grade", &["rm_color_grade"]),
    ("curves", &["rr_curves"]),
];

/// The sites an edit needs compiled in: a site is live when any of its tools has a value
/// that is not at rest, in the photo's settings or in any mask's. A tool whose parameters the
/// shader does not read (the basic tone's and White balance's: it calls them on the values it
/// holds) is live when those values are not at rest. The test is on the settings alone, never
/// on a measurement, so it is the same for a render and for the one before it.
pub fn live_of(adjustments: &AllAdjustments) -> Live {
    let layout = layout();
    let global = &adjustments.global;
    let rest = packed_by_engine(&Resolved::default());
    let have = params_of(adjustments);
    let masks: Vec<_> = adjustments
        .mask_adjustments
        .iter()
        .take((adjustments.mask_count as usize).min(MAX_MASKS))
        .enumerate()
        .map(|(i, m)| {
            let graded = global.ag_grade.masks >> i & 1 != 0;
            (
                m,
                mask_params_of(m, global, graded),
                mask_params_of(&MaskAdjustments::default(), global, graded),
            )
        })
        .collect();
    let moved = |tool: &str| {
        let slots = layout
            .slots
            .iter()
            .find(|s| s.tool == tool)
            .map_or(0..0, |s| s.slots.clone());
        have[slots.clone()] != rest[slots.clone()]
            || masks
                .iter()
                .any(|(_, own, at_rest)| own[slots.clone()] != at_rest[slots.clone()])
    };
    let held = |site: &str| match site {
        "tone" => {
            let set = |c: f32, s: f32, w: f32, b: f32, h: f32| {
                (c, s, w, b, h) != (0.0, 0.0, 0.0, 0.0, 0.0)
            };
            set(
                global.contrast,
                global.shadows,
                global.whites,
                global.blacks,
                global.highlights,
            ) || masks
                .iter()
                .any(|(m, ..)| set(m.contrast, m.shadows, m.whites, m.blacks, m.highlights))
        }
        "wb" => {
            let set = |l: f32, m: f32, s: f32| (l, m, s) != (0.0, 0.0, 0.0);
            set(
                global.wb_log_gain_l,
                global.wb_log_gain_m,
                global.wb_log_gain_s,
            ) || masks
                .iter()
                .any(|(m, ..)| set(m.wb_log_gain_l, m.wb_log_gain_m, m.wb_log_gain_s))
        }
        _ => false,
    };
    SITE_TOOLS
        .iter()
        .filter(|(site, tools)| held(site) || tools.iter().any(|t| moved(t)))
        .fold(Live::NONE, |live, (site, _)| live.with(site))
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
pub fn mask_params_of(
    mask: &MaskAdjustments,
    global: &GlobalAdjustments,
    graded: bool,
) -> Vec<[f32; 4]> {
    packed_by_engine(&Resolved::from(mask).under(global).marked(graded))
}

/// The fitted Camera Look numbered `number`, as the shader's buffer holds it, kept so that the
/// same look is the same `Arc` and is sent once.
fn fitted_look_data(number: u32) -> Option<Data> {
    static KEPT: Mutex<Option<(u32, Data)>> = Mutex::new(None);
    let mut kept = lock(&KEPT);
    if let Some((n, data)) = kept.as_ref()
        && *n == number
    {
        return Some(data.clone());
    }
    let data: Data = Arc::new(crate::mods::camera_look::gpu_data(number)?);
    *kept = Some((number, data.clone()));
    Some(data)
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
fn packed(
    adjustments: &AllAdjustments,
    layout: &Layout,
    measured: Option<Vec<[f32; 4]>>,
) -> Vec<[f32; 4]> {
    let mut out = measured.unwrap_or_else(|| params_of(adjustments));
    out.resize(layout.len(), [0.0; 4]);
    let masks = adjustments
        .mask_adjustments
        .iter()
        .take((adjustments.mask_count as usize).min(MAX_MASKS));
    for (i, mask) in masks.enumerate() {
        let graded = adjustments.global.ag_grade.masks >> i & 1 != 0;
        let all = mask_params_of(mask, &adjustments.global, graded);
        let row = layout.slots.iter().flat_map(|s| summed(s).to_vec());
        for (n, slot) in row.enumerate() {
            out[layout.global + i * layout.per_mask + n] = all[slot];
        }
        for (_, slots, at) in &layout.blocks {
            let from = layout.blocks_at() + i * layout.block_len + at;
            out[from..from + slots.len()].copy_from_slice(&all[slots.clone()]);
        }
    }
    out
}

/// `ag_params`: the engine's tools' parameters, global and each mask's.
pub struct Params {
    buffer: wgpu::Buffer,
    /// `ag_data`, and which data of which tool it holds now.
    data: wgpu::Buffer,
    data_held: Mutex<Vec<(&'static str, Data)>>,
    layout: Layout,
    measuring: Measuring,
}

/// What `prepare` laid out: the values it is for, the global slots and the tools' data.
type Handed = (Vec<[f32; 4]>, Vec<(&'static str, Data)>);
type Prepared = (Resolved, Vec<[f32; 4]>, Vec<(&'static str, Data)>);

/// What the measured tools read and keep for the render in hand.
#[derive(Default)]
pub(crate) struct Measuring {
    /// What they have measured: kept by the picture, within the engine's budget
    /// (`Measurements`). An export (no picture) keeps nothing.
    measured: Measurements,
    /// The picture they read, as the engine takes it, by its key.
    input: Mutex<Option<(u64, Arc<Rgb>)>>,
    /// The global slots `prepare` laid out for the render about to be written, and
    /// the values they are for.
    prepared: Mutex<Option<Prepared>>,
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
            data: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Engine Data"),
                size: Self::data_bytes(&layout),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            data_held: Mutex::new(Vec::new()),
            layout,
            measuring: Measuring::default(),
        }
    }

    fn bytes(layout: &Layout) -> u64 {
        16 * layout.len() as u64
    }

    /// At least one value: a buffer cannot be empty.
    fn data_bytes(layout: &Layout) -> u64 {
        4 * layout.data.max(1) as u64
    }

    /// Its entries in the main shader's layout: the parameters and the data.
    pub fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 2] {
        let entry = |binding, bytes| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(bytes),
            },
            count: None,
        };
        let layout = layout();
        [
            entry(BINDING, Self::bytes(&layout)),
            entry(DATA_BINDING, Self::data_bytes(&layout)),
        ]
    }

    pub fn bind_entries(&self) -> [wgpu::BindGroupEntry<'_>; 2] {
        [
            wgpu::BindGroupEntry {
                binding: BINDING,
                resource: self.buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: DATA_BINDING,
                resource: self.data.as_entire_binding(),
            },
        ]
    }

    /// Writes this render's parameters, before its first tile: the whole
    /// buffer, a few hundred bytes, with the other per-render uniforms. No
    /// picture or bitmap goes with it.
    pub fn write(&self, queue: &wgpu::Queue, adjustments: &AllAdjustments) {
        let (measured, data) = self
            .measuring
            .take_for(&Resolved::from(&adjustments.global))
            .unzip();
        let mut data = data.unwrap_or_default();
        // The data a tool makes from its settings alone (B&W's grid), kept by the tool: the
        // same settings give the same data, which is sent once.
        let look = adjustments.global.ag_camera_look.look;
        if (adjustments.global.ag_black_white.is_on() || look != 0)
            && let Ok(own) = app_data(
                registry(),
                &edit_of_resolved(&Resolved::from(&adjustments.global)),
            )
        {
            let have: Vec<_> = data.iter().map(|(t, _)| *t).collect();
            data.extend(own.into_iter().filter(|(tool, _)| !have.contains(tool)));
        }
        // A fitted Camera Look is the photo's own, made by the app from its camera JPEG: the tool
        // hands none, the host writes it. A film look is the tool's.
        if look != 0
            && crate::mods::fuji_ish::index_of(look).is_none()
            && let Some(fit) = fitted_look_data(look)
        {
            data.retain(|(tool, _)| *tool != "rm_camera_look");
            data.push(("rm_camera_look", fit));
        }
        self.write_data(queue, data);
        queue.write_buffer(
            &self.buffer,
            0,
            bytemuck::cast_slice(&packed(adjustments, &self.layout, measured)),
        );
    }

    /// Each tool's data to its place in `ag_data`, unless the buffer holds it already
    /// (the same measurement, kept: one allocation). A tool the render gives none leaves
    /// the buffer as it was: its parameters say none is handed.
    fn write_data(&self, queue: &wgpu::Queue, given: Vec<(&'static str, Data)>) {
        let mut held = lock(&self.data_held);
        for (tool, data) in given {
            let Some(slots) = self.layout.slots.iter().find(|s| s.tool == tool) else {
                continue;
            };
            let kept = held.iter().position(|(t, _)| *t == tool);
            if kept.is_some_and(|i| Arc::ptr_eq(&held[i].1, &data)) {
                continue;
            }
            let values = &data[..data.len().min(slots.data.len())];
            queue.write_buffer(
                &self.data,
                (slots.data.start * std::mem::size_of::<f32>()) as u64,
                bytemuck::cast_slice(values),
            );
            match kept {
                Some(i) => held[i].1 = data,
                None => held.push((tool, data)),
            }
        }
    }

    /// [`Measuring::prepare_with`] for this render, with the host's local Laplacian filter
    /// for the map of Shadows and Highlights (the CPU's runs without or when it gives none).
    pub fn prepare(
        &self,
        image: &DynamicImage,
        picture: Option<u64>,
        adjustments: &AllAdjustments,
        laplacian: Option<&HostLaplacian<'_>>,
    ) -> bool {
        self.measuring
            .prepare_with(image, picture, adjustments, laplacian)
    }
}

impl Measuring {
    /// What `prepare` laid out is for one render: taken once, and only for the values
    /// it was made for.
    fn take_for(&self, global: &Resolved) -> Option<Handed> {
        lock(&self.prepared)
            .take()
            .and_then(|(of, params, data)| (of == *global).then_some((params, data)))
    }

    /// The memory the kept measurements hold now.
    #[cfg(test)]
    pub(crate) fn measured_bytes(&self) -> usize {
        self.measured.used_bytes()
    }

    /// Measures `image` for the render's tools that read it (Blacks, Whites), before
    /// `write`: their tables are laid out for this render's values, the masks'
    /// included. `picture` names the picture as the GPU's image cache does; one with
    /// none (an export's) is measured and not kept. `false` when the picture could
    /// not be measured: the render then takes the tools as at rest (the caller
    /// clears `ag_local_tone.blacks` and `.whites`, as the hand rules' are). It runs
    /// on the GPU-side pool, as the hand rules' do (mods/gpu_side_pool.rs).
    #[cfg(test)]
    pub(crate) fn prepare(
        &self,
        image: &DynamicImage,
        picture: Option<u64>,
        adjustments: &AllAdjustments,
    ) -> bool {
        self.prepare_with(image, picture, adjustments, None)
    }

    /// [`Self::prepare`] with the host's local Laplacian filter.
    pub(crate) fn prepare_with(
        &self,
        image: &DynamicImage,
        picture: Option<u64>,
        adjustments: &AllAdjustments,
        laplacian: Option<&HostLaplacian<'_>>,
    ) -> bool {
        super::whites::on_side_pool(|| self.laid_out(image, picture, adjustments, laplacian))
    }

    fn laid_out(
        &self,
        image: &DynamicImage,
        picture: Option<u64>,
        adjustments: &AllAdjustments,
        laplacian: Option<&HostLaplacian<'_>>,
    ) -> bool {
        *lock(&self.prepared) = None;
        let global = &adjustments.global;
        let resolved = Resolved::from(global);
        let masks: Vec<Resolved> = adjustments
            .mask_adjustments
            .iter()
            .take((adjustments.mask_count as usize).min(MAX_MASKS))
            .enumerate()
            .map(|(i, m)| {
                Resolved::from(m)
                    .under(global)
                    .marked(global.ag_grade.masks >> i & 1 != 0)
            })
            .collect();
        // Nothing measured unless a rule is on and its slider acts: Blacks below 0,
        // Whites above.
        let blacks = global.ag_local_tone.blacks != 0
            && (resolved.blacks < 0.0 || masks.iter().any(|m| m.blacks < 0.0));
        let whites = global.ag_local_tone.whites != 0
            && (resolved.whites > 0.0 || masks.iter().any(|m| m.whites > 0.0));
        // Dehaze: a slider that acts under the model.
        let dehaze = global.ag_local_tone.dehaze != 0
            && (resolved.dehaze != 0.0 || masks.iter().any(|m| m.dehaze != 0.0));
        // Shadows and Highlights: either slider set, globally or in a mask.
        let tones = global.ag_local_tone.on != 0
            && (resolved.shadows != 0.0
                || resolved.highlights != 0.0
                || masks
                    .iter()
                    .any(|m| m.shadows != 0.0 || m.highlights != 0.0));
        if !blacks && !whites && !dehaze && !tones {
            return true;
        }
        let Some((key, rgb)) = self.input_of(image, picture, global) else {
            return false;
        };
        let anchor = Anchor {
            matrix: super::local_tone::anchor(global)
                .transpose()
                .to_cols_array_2d(),
            exposure: global.exposure,
            sensor_white: super::whites::anchored_sensor_white(global),
            offset: super::whites::rendering_offset(global),
            // A dragged slider reads the picture's last measurement, as the hand rules do.
            drag: global.ag_local_tone.drag != 0,
        };
        let input = MeasuredInput {
            key,
            rgb: &rgb,
            anchor,
            laplacian,
        };
        let throwaway;
        let store = if picture.is_some() {
            &self.measured
        } else {
            throwaway = Measurements::new(0);
            &throwaway
        };
        let docs: Vec<_> = masks.iter().map(edit_of_resolved).collect();
        let doc = edit_of_resolved(&resolved);
        let params = app_params_measured(registry(), &doc, &docs, store, &input);
        let data = app_data_measured(registry(), &doc, &docs, store, &input);
        match (params, data) {
            (Ok(params), Ok(data)) => {
                *lock(&self.prepared) = Some((resolved, params, data));
                true
            }
            _ => false,
        }
    }

    /// The picture's measurement copy (`local_tone::copy_of`, the pixels the hand
    /// rule measures) as the engine's `Rgb`, with its key; kept for the last picture.
    fn input_of(
        &self,
        image: &DynamicImage,
        picture: Option<u64>,
        global: &GlobalAdjustments,
    ) -> Option<(u64, Arc<Rgb>)> {
        // What the hand rules measure: the full picture the preview is a copy of, when
        // it is kept (mods/whites.rs `source_of`), else `image`.
        let full = super::whites::source_of(image, picture);
        let image = full.as_deref().unwrap_or(image);
        let (width, height) = (image.width(), image.height());
        if width == 0 || height == 0 {
            return None;
        }
        let rendered = u32::from(global.is_raw_image == 0);
        let key = (picture.unwrap_or(0), width, height, rendered);
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        let hash = hasher.finish();
        if picture.is_some()
            && let Some((k, rgb)) = lock(&self.input).as_ref()
            && *k == hash
        {
            return Some((hash, rgb.clone()));
        }
        let copy = super::local_tone::copy_of(image, key, picture.is_some())?;
        let pixels = (0..copy.width * copy.height)
            .map(|i| [copy.rgb[0][i], copy.rgb[1][i], copy.rgb[2][i]])
            .collect();
        let rgb = Arc::new(Rgb::new(copy.width, copy.height, pixels));
        if picture.is_some() {
            *lock(&self.input) = Some((hash, rgb.clone()));
        }
        Some((hash, rgb))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mods::export_precision::{Precision, SHADER_SOURCE, export_shader_source};

    /// What every measuring tool shares and keeps once: the picture's 512 px copy
    /// (`Context::reduced()`), so a count of what is kept is the tools' own plus this.
    const SHARED_COPY: usize = 1;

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
        assert_eq!(ProcessingEngine::default(), ProcessingEngine::Argentum);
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
    fn the_engine_is_argentum_and_a_stored_choice_is_removed() {
        // No stored value, "classic" or an unknown one: the engine is Argentum, and
        // only the retired key goes from the file at startup.
        assert_eq!(selected(), ProcessingEngine::Argentum);
        let dir = std::env::temp_dir().join(format!("ag-engine-setting-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("argentum-processing.json");
        for stored in [r#""classic""#, r#""argentum""#, r#""future""#] {
            std::fs::write(
                &file,
                format!(r#"{{"processingEngine":{stored},"tiffBitDepth":8}}"#),
            )
            .unwrap();
            retire_stored_choice(&dir);
            let kept: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            assert_eq!(kept, serde_json::json!({ "tiffBitDepth": 8 }), "{stored}");
            assert_eq!(selected(), ProcessingEngine::Argentum);
        }
        // Nothing stored: the file is not touched, or made.
        std::fs::remove_file(&file).unwrap();
        retire_stored_choice(&dir);
        assert!(!file.exists());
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

    /// The picture as a grid of block means (8 by 4 blocks, three channels): what is recorded
    /// of a render, so that no picture is kept in the repository.
    fn grid_of(pixels: &[f32], w: u32, h: u32) -> Vec<f32> {
        let (bx, by) = (8u32, 4u32);
        let mut sum = vec![0.0f64; (bx * by * 3) as usize];
        let mut count = vec![0u32; (bx * by) as usize];
        for y in 0..h {
            for x in 0..w {
                let b = ((y * by / h) * bx + x * bx / w) as usize;
                count[b] += 1;
                for c in 0..3 {
                    sum[b * 3 + c] += pixels[((y * w + x) * 3) as usize + c] as f64;
                }
            }
        }
        sum.iter()
            .enumerate()
            .map(|(i, s)| (s / count[i / 3] as f64) as f32)
            .collect()
    }

    fn renders_path() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/engine/renders.tsv")
    }

    /// Each case's grid against the recorded one, to the 2e-3 the Classic comparison held
    /// (a backend's rounding is far below it). `AG_ENGINE_RECORD=1` records them again, on
    /// a backend that renders as the reference does.
    fn held_grids(grids: &[(String, Vec<f32>)]) {
        let text: String = grids
            .iter()
            .map(|(n, g)| {
                format!(
                    "{n}\t{}\n",
                    g.iter()
                        .map(|v| format!("{v:.5}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            })
            .collect();
        if std::env::var("AG_ENGINE_RECORD").is_ok() {
            std::fs::write(renders_path(), text).unwrap();
            return;
        }
        let recorded = std::fs::read_to_string(renders_path()).expect("tests/engine/renders.tsv");
        for (name, grid) in grids {
            let line = recorded
                .lines()
                .find_map(|l| l.split_once('\t').filter(|(n, _)| n == name))
                .unwrap_or_else(|| panic!("{name}: no recorded render"));
            let want: Vec<f32> = line.1.split(' ').map(|v| v.parse().unwrap()).collect();
            assert_eq!(want.len(), grid.len(), "{name}");
            let worst = want
                .iter()
                .zip(grid)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert!(
                worst < 2e-3,
                "{name}: the render differs from the recorded one by {worst}"
            );
        }
    }

    /// What a backend makes of the engine path's masks: a picture with the
    /// edit's own Exposure, Saturation and Vibrance and two masks that carry
    /// theirs, through the engine, the same as the recorded render to within
    /// rounding. (A flat or black picture from one of them is what a compiler
    /// that miscompiles the shader gives; WARP's did.)
    pub(crate) fn the_engine_render_is_the_recorded_one(ctx: &crate::image_processing::GpuContext) {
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
        let colour_edit = serde_json::json!({
            "exposure": 0.3, "saturation": 25, "vibrance": 35, "hue": 40, "blacks": -55,
            "colorCalibration": { "redHue": 40, "greenSaturation": -30, "shadowsTint": 25, "blueHue": -35 },
            "hsl": { "reds": { "hue": 30, "saturation": -20 }, "greens": { "luminance": 40 }, "blues": { "hue": -50, "saturation": 35 } },
            "masks": [
                mask("a", serde_json::json!({ "exposure": 0.8, "blacks": -40, "saturation": -40, "vibrance": 30, "hue": -70, "hsl": { "reds": { "hue": -40, "luminance": 30 }, "yellows": { "saturation": 60 } } })),
                mask("b", serde_json::json!({ "blacks": 25, "saturation": 60, "vibrance": -50, "hue": 90, "hsl": { "greens": { "hue": 50, "saturation": -50 }, "blues": { "luminance": -40 } } })),
            ],
        });
        // The same picture and masks, in black & white with a mix: the grid is the tool's data.
        let mut grey_edit = colour_edit.clone();
        grey_edit["agBlackWhite"] = serde_json::json!({ "enabled": true, "reds": 40, "oranges": 30,
            "yellows": -20, "greens": 60, "aquas": -50, "blues": -80, "purples": 25, "magentas": 100 });
        // The same, under the Curves panel's curves: the photo's, and each mask's own.
        let mut curved_edit = colour_edit.clone();
        curved_edit["curves"] = crate::mods::render_ab::curves_preset(2);
        curved_edit["masks"][0]["adjustments"]["curves"] = crate::mods::render_ab::curves_preset(1);
        curved_edit["masks"][1]["adjustments"]["curves"] = crate::mods::render_ab::curves_preset(3);
        // The same again under each RAW rendering: DNG Standard, Linear, a film look, and a
        // fitted Camera Look kept for a file as a render finds it (the fit itself needs the
        // camera's JPEG).
        let rendered = |name: &str, points: Vec<crate::mods::raw_tone::ToneCurvePoint>| {
            let mut edit = colour_edit.clone();
            edit["rawToneRendering"] = serde_json::json!(name);
            edit["rawToneCurve"] = points
                .iter()
                .map(|p| serde_json::json!({ "x": p.x, "y": p.y }))
                .collect();
            edit
        };
        let standard_edit = rendered(
            crate::mods::dng_standard::MODE,
            crate::mods::dng_standard::curve_points(0.5),
        );
        let linear_edit = rendered(
            crate::mods::dng_standard::LINEAR_MODE,
            crate::mods::dng_standard::linear_points(-0.3),
        );
        let film_edit = rendered(
            &format!(
                "{}{}",
                crate::mods::fuji_ish::PREFIX,
                crate::mods::fuji_ish::names()[1]
            ),
            crate::mods::dng_standard::curve_points(0.3),
        );
        let fitted_edit = rendered(
            crate::mods::camera_look::MODE,
            crate::mods::dng_standard::curve_points(0.3),
        );
        // A file to key the fit by, as the app keys it by the photo's.
        let fitted_file =
            std::env::temp_dir().join(format!("argentum-fitted-look-{}.bin", std::process::id()));
        std::fs::write(&fitted_file, b"a photo").unwrap();
        let fitted_path = fitted_file.to_string_lossy().to_string();
        let render = |engine, edit: &serde_json::Value| {
            ctx.pipelines.select(engine);
            let fitted = edit["rawToneRendering"] == crate::mods::camera_look::MODE;
            let all = crate::image_processing::get_all_adjustments_from_json(
                edit,
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                fitted.then_some(fitted_path.as_str()),
            );
            let mut all = all;
            // The rule the photo's edit was made under: Blacks by Camera Raw's response.
            all.global.ag_local_tone = crate::mods::local_tone::Params::of(
                crate::mods::highlight_rule::Rule::LATEST,
                &all.global,
                &all.mask_adjustments[..all.mask_count as usize],
            );
            assert_ne!(
                all.global.ag_local_tone.blacks, 0,
                "Blacks by the rule is on"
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
        let mut grids: Vec<(String, Vec<f32>)> = Vec::new();
        for (what, edit) in [
            ("colour", &colour_edit),
            ("black & white", &grey_edit),
            ("curves", &curved_edit),
            ("DNG Standard", &standard_edit),
            ("Linear", &linear_edit),
            ("a film look", &film_edit),
            ("a fitted look", &fitted_edit),
            ("a fitted look, replaced", &fitted_edit),
        ] {
            // The fit kept for the file: the next one replaces it.
            if what.starts_with("a fitted look") {
                crate::mods::camera_look::keep_fitted_for_test(
                    &fitted_path,
                    crate::mods::render_ab::fitted_look(if what.ends_with("replaced") {
                        2
                    } else {
                        1
                    }),
                );
            }
            let engine = render(ProcessingEngine::Argentum, edit);
            ctx.pipelines.select(ProcessingEngine::Classic);
            grids.push((what.to_string(), grid_of(&engine, w, h)));
        }
        let _ = std::fs::remove_file(&fitted_file);
        let classic = render(ProcessingEngine::Argentum, &colour_edit);
        ctx.pipelines.select(ProcessingEngine::Classic);
        held_grids(&grids);
        let spread = classic.iter().cloned().fold(0.0f32, f32::max)
            - classic.iter().cloned().fold(1.0f32, f32::min);
        assert!(spread > 0.2, "a picture, not a flat one: {spread}");
    }

    /// The shader with any one site left out, and with none of them, is a valid shader, and the
    /// sites left out are not called.
    #[test]
    fn a_shader_without_a_site_is_valid_and_does_not_call_it() {
        let calls = |source: &str, tool: &str| source.contains(&format!("{tool}(c, Px("));
        for site in SITE_NAMES {
            let source = argentum_source_for(SHADER_SOURCE, Live::ALL.without(site)).unwrap();
            compiles(&source);
            assert_ne!(source, argentum_source(SHADER_SOURCE).unwrap(), "{site}");
        }
        let none = Live::ALL
            .without("exposure")
            .without("color")
            .without("blacks")
            .without("whites")
            .without("dehaze")
            .without("tone")
            .without("wb")
            .without("local_tone")
            .without("grade")
            .without("curves")
            .without("rendering");
        let source = argentum_source_for(SHADER_SOURCE, none).unwrap();
        compiles(&source);
        for tool in [
            "rm_blacks",
            "rm_whites",
            "rm_dehaze",
            "rm_local_tone",
            "rr_curves",
        ] {
            assert!(
                !calls(&source, tool),
                "{tool} is called with its site left out"
            );
        }
        assert!(!source.contains("rr_white_balance_apply(composite"));
        assert!(!source.contains("rr_basic_tone_apply(composite"));
        assert!(calls(&argentum_source(SHADER_SOURCE).unwrap(), "rm_dehaze"));
    }

    /// The edits the identity tests render: a name, the edit, and how many masks of the two it has.
    fn identity_edits() -> Vec<(&'static str, serde_json::Value)> {
        let mask = |adjustments: serde_json::Value| {
            serde_json::json!({
                "id": "m", "name": "m", "visible": true, "invert": false,
                "adjustments": adjustments,
                "subMasks": [{ "id": "s", "type": "radial", "visible": true,
                               "mode": "additive", "parameters": {} }],
            })
        };
        let grading = serde_json::json!({ "agLightroom": 1, "blending": 50, "balance": -15,
            "shadows": { "hue": 220, "saturation": 21, "luminance": 4 },
            "midtones": { "hue": 200, "saturation": 9, "luminance": -3 },
            "highlights": { "hue": 55, "saturation": 18, "luminance": 6 },
            "global": { "hue": 40, "saturation": 12, "luminance": -5 } });
        vec![
            ("rest", serde_json::json!({})),
            ("exposure", serde_json::json!({ "exposure": 0.3 })),
            ("dehaze", serde_json::json!({ "dehaze": 40 })),
            ("whites", serde_json::json!({ "whites": 40 })),
            ("blacks", serde_json::json!({ "blacks": -40 })),
            (
                "shadows and highlights",
                serde_json::json!({ "shadows": 40, "highlights": -30 }),
            ),
            ("contrast", serde_json::json!({ "contrast": 30 })),
            (
                "light",
                serde_json::json!({ "whiteBalance": { "temperature": 3200.0, "tint": 10.0 } }),
            ),
            (
                "colour",
                serde_json::json!({ "saturation": 25, "vibrance": 35, "hue": 40,
                "hsl": { "reds": { "hue": 30 } }, "colorCalibration": { "redHue": 40 } }),
            ),
            ("grading", serde_json::json!({ "colorGrading": grading })),
            (
                "curves",
                serde_json::json!({ "curves": crate::mods::render_ab::curves_preset(2) }),
            ),
            (
                "black & white",
                serde_json::json!({ "agBlackWhite": { "enabled": true, "reds": 40,
                "oranges": 30, "yellows": -20, "greens": 60, "aquas": -50, "blues": -80,
                "purples": 25, "magentas": 100 } }),
            ),
            (
                "a mask's exposure",
                serde_json::json!({ "masks": [mask(serde_json::json!({ "exposure": 0.8 }))] }),
            ),
            (
                "a mask's dehaze and whites",
                serde_json::json!({ "masks": [mask(serde_json::json!({ "dehaze": 40, "whites": 30 }))] }),
            ),
            (
                "a mask's light",
                serde_json::json!({ "masks": [mask(serde_json::json!({ "whiteBalance": { "temperature": 3200.0, "tint": 10.0 } }))] }),
            ),
            (
                "a mask's curves and grading",
                serde_json::json!({ "masks": [mask(serde_json::json!({ "curves": crate::mods::render_ab::curves_preset(1), "colorGrading": grading }))] }),
            ),
            (
                "everything, two masks",
                serde_json::json!({ "exposure": 0.3, "saturation": 25, "dehaze": 20,
                "contrast": 20, "curves": crate::mods::render_ab::curves_preset(2),
                "masks": [mask(serde_json::json!({ "exposure": 0.8, "blacks": -40, "saturation": -40 })),
                          mask(serde_json::json!({ "whites": 25, "contrast": -30, "curves": crate::mods::render_ab::curves_preset(3) }))] }),
            ),
        ]
    }

    /// The sites an edit uses, by name.
    fn sites_of(live: Live) -> Vec<&'static str> {
        SITE_NAMES.iter().copied().filter(|s| live.has(s)).collect()
    }

    #[test]
    fn every_site_is_in_one_group_and_a_session_settles_on_few_keys() {
        let mut seen = Vec::new();
        for group in SITE_GROUPS {
            seen.extend(group.iter().copied());
        }
        seen.sort_unstable();
        let mut names = SITE_NAMES.to_vec();
        names.sort_unstable();
        assert_eq!(seen, names, "every site is in exactly one group");
        assert_eq!(Live::ALL.grouped(), Live::ALL);
        assert!(Live::NONE.grouped().covers(Live::NONE.with("exposure")));
        // Ten sliders in turn make three keys, however they are dragged.
        let mut keys = Vec::new();
        let mut live = Live::NONE;
        for site in [
            "exposure", "tone", "dehaze", "whites", "blacks", "tone", "color", "color", "color",
            "tone",
        ] {
            live = live.with(site);
            let key = live.grouped();
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn the_sites_an_edit_uses_follow_its_settings() {
        for (what, edit) in identity_edits() {
            let mut all = crate::image_processing::get_all_adjustments_from_json(
                &edit,
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            if what == "a mask's light" {
                all.mask_adjustments[0].wb_log_gain_l = 0.15;
            }
            let expected: &[&str] = match what {
                "rest" => &[],
                "exposure" | "a mask's exposure" => &["exposure"],
                "dehaze" => &["dehaze"],
                "whites" => &["whites", "tone"],
                "blacks" => &["blacks", "tone"],
                "shadows and highlights" => &["tone", "local_tone"],
                "contrast" => &["tone"],
                "light" | "a mask's light" => &["wb"],
                "colour" | "black & white" => &["color"],
                "grading" => &["grade"],
                "curves" => &["curves"],
                "a mask's dehaze and whites" => &["whites", "dehaze", "tone"],
                "a mask's curves and grading" => &["grade", "curves"],
                _ => &[
                    "exposure", "color", "blacks", "whites", "dehaze", "tone", "curves",
                ],
            };
            let mut sites = sites_of(live_of(&all));
            sites.sort_unstable();
            let mut expected = expected.to_vec();
            expected.sort_unstable();
            assert_eq!(sites, expected, "{what}");
        }
    }

    /// The pass compiled for what an edit uses gives the full pass's pixels, bit for bit:
    /// the sites left out are the ones at rest. Run on every backend by
    /// `every_backend_we_offer`.
    pub(crate) fn the_specialised_pass_is_the_full_one(ctx: &crate::image_processing::GpuContext) {
        use crate::mods::pipeline_variants::set_synchronous;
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
        ctx.pipelines.select(ProcessingEngine::Argentum);
        for (what, edit) in identity_edits() {
            let mut all = crate::image_processing::get_all_adjustments_from_json(
                &edit,
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            // A mask's light is the cone gains the app reads from the photo, set here.
            if what == "a mask's light" {
                let own = &mut all.mask_adjustments[0];
                [own.wb_log_gain_l, own.wb_log_gain_m, own.wb_log_gain_s] = [0.15, -0.05, -0.2];
            }
            all.global.ag_local_tone = crate::mods::local_tone::Params::of(
                crate::mods::highlight_rule::Rule::LATEST,
                &all.global,
                &all.mask_adjustments[..all.mask_count as usize],
            );
            let live = live_of(&all);
            let masks: Vec<_> = (0..all.mask_count).map(|_| fade.clone()).collect();
            let render = |specialised: bool| {
                set_synchronous(specialised);
                let out = crate::mods::export_precision::render_high_precision(
                    ctx,
                    &image,
                    crate::gpu_processing::RenderRequest {
                        adjustments: all,
                        mask_bitmaps: &masks,
                        lut: None,
                        roi: None,
                    },
                )
                .unwrap()
                .to_rgb32f()
                .into_raw();
                set_synchronous(false);
                out
            };
            let full = render(false);
            let started = std::time::Instant::now();
            let specialised = render(true);
            eprintln!(
                "variant for {what} ({} sites): compiled and rendered in {:.0} ms",
                live.count(),
                started.elapsed().as_secs_f64() * 1000.0
            );
            ctx.pipelines.select(ProcessingEngine::Classic);
            let worst = full
                .iter()
                .zip(&specialised)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            // Bit for bit on every GPU, WARP and OpenGL. Mesa's software Vulkan (llvmpipe) compiles
            // each kernel on its own and, in the loop over the masks, rounds one multiply-add
            // differently in some kernels: measured on CI, up to 5.96e-8 (one step of a float
            // near 1) on 644 to 903 of 3072 values for the edits with a mask of their own, 0
            // for the rest, and the same on every run. The bound is twice that.
            let software = ctx
                .device
                .adapter_info()
                .name
                .to_lowercase()
                .contains("llvmpipe");
            eprintln!("variant for {what}: largest difference {worst:e}");
            assert!(
                full == specialised || (software && worst <= 1.2e-7),
                "{what}: the pass for {live:?} is not the full pass (largest difference {worst:e})"
            );
            ctx.pipelines.select(ProcessingEngine::Argentum);
            if what == "rest" {
                assert_eq!(live, Live::NONE, "an empty edit uses no site");
            } else {
                assert_ne!(live, Live::NONE, "{what} uses a site");
            }
        }
        ctx.pipelines.select(ProcessingEngine::Classic);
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
        let _ = packed(&all, &layout, None);
        let mut times: Vec<f64> = (0..200)
            .map(|_| {
                let started = std::time::Instant::now();
                std::hint::black_box(packed(std::hint::black_box(&all), &layout, None));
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
        for (n, (g, w)) in got.iter().zip(want).enumerate() {
            for c in 0..4 {
                assert!(
                    (g[c] - w[c]).abs() <= 1e-5 * w[c].abs().max(1.0),
                    "{what}: slot {n}: {g:?} vs {w:?}"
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
                // The rule Blacks was made under is the render's, not a slider.
                let mut edit = edit.clone();
                edit["blacksModel"] = all.global.ag_local_tone.blacks.into();
                edit["whitesRule"] = all.global.ag_local_tone.whites.into();
                edit["whitesWhite"] = crate::mods::engine_adapter::Resolved::from(&all.global)
                    .white
                    .into();
                edit["dehazeRule"] = all.global.ag_local_tone.dehaze.into();
                edit["rendered"] = (all.global.is_raw_image == 0).into();
                edit["agRendering"] =
                    crate::mods::engine_adapter::Resolved::from(&all.global).rendering_block();
                edit["tonesRule"] = all.global.ag_local_tone.on.into();
                edit["tonesModel"] = all.global.ag_local_tone.fit_v0_11.into();
                let doc = crate::mods::engine_adapter::edit_of(&edit);
                let mut want = app_params(registry(), &doc).unwrap();
                if all.global.ag_black_white.is_on() {
                    let calibration_end = layout()
                        .slots
                        .iter()
                        .find(|s| s.tool == "rr_color_calibration")
                        .unwrap()
                        .slots
                        .end;
                    // Black & white leaves Hue, Saturation and Vibrance out of
                    // the render (mods/black_white.rs): the render's number is
                    // the truth.
                    // Black & white itself is the render's: its slot stays.
                    let grade_start = layout()
                        .slots
                        .iter()
                        .find(|s| s.tool == "rm_black_white")
                        .unwrap()
                        .slots
                        .start;
                    for slot in &mut want[calibration_end..grade_start] {
                        *slot = [0.0; 4];
                    }
                }
                near(&params_of(&all), &want, &format!("{release} {name}"));
            }
        }
    }

    /// Colour grading: the photo's block is the engine's own slots, a marked mask's
    /// block its own whole run of them after the additive rows, an unmarked one
    /// (RapidRAW's own grading) nothing; and the shader calls the tool at the two
    /// places the hand function was called.
    #[test]
    fn a_marked_masks_grading_is_a_block_of_its_own() {
        let grading = |sat: i32| serde_json::json!({ "agLightroom": 1, "blending": 60, "shadows": { "hue": 210, "saturation": sat, "luminance": 5 } });
        let mask = |id: &str, adjustments: serde_json::Value| {
            serde_json::json!({
                "id": id, "name": id, "visible": true, "invert": false,
                "adjustments": adjustments,
                "subMasks": [{ "id": "s", "type": "radial", "visible": true,
                               "mode": "additive", "parameters": {} }],
            })
        };
        let edit = serde_json::json!({
            "colorGrading": grading(30),
            "masks": [
                mask("a", serde_json::json!({ "colorGrading": grading(70) })),
                mask("b", serde_json::json!({ "colorGrading": { "shadows": { "hue": 10, "saturation": 40 } } })),
            ],
        });
        let all = crate::image_processing::get_all_adjustments_from_json(
            &edit,
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        let layout = layout();
        let (_, slots, at) = layout.blocks[0].clone();
        let buffer = packed(&all, &layout, None);
        assert_eq!(buffer.len(), layout.len());
        let want = |adjustments: &serde_json::Value| {
            app_params(
                registry(),
                &crate::mods::engine_adapter::edit_of(adjustments),
            )
            .unwrap()[slots.clone()]
            .to_vec()
        };
        near(&buffer[slots.clone()], &want(&edit), "the photo's grade");
        let block = |i: usize| {
            let from = layout.blocks_at() + i * layout.block_len + at;
            &buffer[from..from + slots.len()]
        };
        near(block(0), &want(&edit["masks"][0]["adjustments"]), "mask a");
        assert!(block(0).iter().any(|s| s[3] == 1.0), "mask a grades");
        assert!(
            block(1).iter().all(|s| *s == [0.0; 4]),
            "mask b is RapidRAW's own"
        );
        assert!(
            block(5).iter().all(|s| *s == [0.0; 4]),
            "a mask that is not there"
        );
        let source = argentum_source(SHADER_SOURCE).unwrap();
        assert!(!source.contains("rm_grade(linear, 0u)"));
        assert!(!source.contains("rm_grade(linear, i + 1u)"));
        assert_eq!(
            source
                .matches("rm_color_grade(c, Px(coord, linear, AG_AT_RM_COLOR_GRADE))")
                .count(),
            1
        );
        let at_mask = format!(
            "rm_color_grade(c, Px(coord, linear, {}u + i * {}u + {}u))",
            layout.blocks_at(),
            layout.block_len,
            at
        );
        assert_eq!(source.matches(&at_mask).count(), 1);
        // The hand function stays for Classic.
        assert!(source.contains("fn rm_grade("));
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
                &mask_params_of(&all.mask_adjustments[i], &all.global, false),
                &want,
                &format!("mask {i}"),
            );
        }
        let layout = layout();
        assert_eq!((layout.global, layout.per_mask), (1195, 13));
        let buffer = packed(&all, &layout, None);
        assert_eq!(buffer.len(), 1195 + 13 * MAX_MASKS + 97 * MAX_MASKS);
        near(&buffer[..1195], &params_of(&all), "the global slots");
        let row = |i: usize| &buffer[1195 + i * 13..1208 + i * 13];
        near(
            row(0),
            &[
                [-2.0, 0.0, 0.0, 0.0],
                // Blacks: none in this mask.
                [0.0; 4],
                // Whites: none in this mask.
                [0.0; 4],
                // Dehaze: none in this mask.
                [0.0; 4],
                // Shadows and Highlights: none in this mask.
                [0.0; 4],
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
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [-40.0, 0.0, 0.0, 0.0],
                [0.0; 4],
            ],
            "Basic's eye is off",
        );
        assert_eq!(row(3), [[0.0; 4]; 13], "no mask there");
    }

    /// The adjustments of an edit with Blacks `global` and, optionally, one mask's, the
    /// rule the photo's edit was made under being the latest.
    fn blacks_adjustments(global: f64, mask: Option<f32>) -> AllAdjustments {
        use crate::mods::highlight_rule::Rule;
        let mut all = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({ "blacks": global }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        if let Some(m) = mask {
            all.mask_count = 1;
            all.mask_adjustments[0].blacks = m / crate::image_processing::BLACKS_SCALE;
        }
        all.global.ag_local_tone = crate::mods::local_tone::Params::of(
            Rule::LATEST,
            &all.global,
            &all.mask_adjustments[..all.mask_count as usize],
        );
        all
    }

    /// A dark ground with a few deep shadows, under a sky.
    fn dark_picture() -> DynamicImage {
        DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(96, 64, |x, y| {
            let v = if y < 20 {
                0.6
            } else if (x / 8 + y / 8) % 5 == 0 {
                0.004
            } else {
                0.05 + 0.002 * x as f32
            };
            image::Rgb([v, v * 1.02, v * 0.97])
        }))
    }

    /// Where Blacks' parameters start in `ag_params`.
    fn blacks_slots() -> std::ops::Range<usize> {
        layout()
            .slots
            .iter()
            .find(|s| s.tool == "rm_blacks")
            .unwrap()
            .slots
            .clone()
    }

    /// The table is measured once across slider ticks, a mask's sign decides what the
    /// edit's slider is added to, and an export keeps nothing.
    #[test]
    fn the_blacks_table_is_measured_once_and_an_export_keeps_nothing() {
        let image = dark_picture();
        let at = blacks_slots().start;
        let measuring = Measuring::default();
        // At rest: nothing measured.
        let rest = blacks_adjustments(0.0, None);
        assert!(measuring.prepare(&image, Some(7), &rest));
        assert!(measuring.take_for(&Resolved::from(&rest.global)).is_none());
        assert_eq!(measuring.measured.len(), 0);
        // Twenty ticks: one measurement, the slider in the first slot, the table behind it.
        for tick in 1..=20_i16 {
            let all = blacks_adjustments(-f64::from(tick) * 4.0, None);
            assert!(measuring.prepare(&image, Some(7), &all));
            let slots = measuring
                .take_for(&Resolved::from(&all.global))
                .expect("laid out")
                .0;
            assert!((slots[at][0] + f32::from(tick) * 4.0 / 100.0).abs() < 1e-6);
            assert_eq!(slots[at + 1][0], 2.0, "the white roll model, handed over");
            assert!(slots[at + 2..].iter().any(|v| *v != [0.0; 4]));
        }
        assert_eq!(measuring.measured.len(), SHARED_COPY + 1);
        // A positive edit with a mask below 0: the table, and the edit's own share kept.
        let mixed = blacks_adjustments(30.0, Some(-50.0));
        assert!(measuring.prepare(&image, Some(7), &mixed));
        let slots = measuring
            .take_for(&Resolved::from(&mixed.global))
            .expect("laid out")
            .0;
        assert!((slots[at][0] - 0.30).abs() < 1e-6, "{:?}", slots[at]);
        assert!(slots[at + 2..].iter().any(|v| *v != [0.0; 4]));
        assert_eq!(measuring.measured.len(), SHARED_COPY + 1);
        // A positive edit alone asks for nothing.
        let positive = blacks_adjustments(30.0, None);
        assert!(measuring.prepare(&image, Some(7), &positive));
        assert!(
            measuring
                .take_for(&Resolved::from(&positive.global))
                .is_none()
        );
        // What was laid out is for the values it was made for, and for one write.
        let all = blacks_adjustments(-40.0, None);
        assert!(measuring.prepare(&image, Some(7), &all));
        let other = blacks_adjustments(-41.0, None);
        assert!(measuring.take_for(&Resolved::from(&other.global)).is_none());
        assert!(measuring.take_for(&Resolved::from(&all.global)).is_none());
        // An export (no picture) measures and keeps nothing.
        let export = Measuring::default();
        let all = blacks_adjustments(-40.0, Some(-20.0));
        assert!(export.prepare(&image, None, &all));
        assert!(export.take_for(&Resolved::from(&all.global)).is_some());
        assert_eq!(export.measured_bytes(), 0);
        assert_eq!(export.measured.len(), 0);
        assert!(export.input.lock().unwrap().is_none());
    }

    /// The adjustments of an edit with Whites `global` and, optionally, one mask's, under
    /// the latest rule.
    fn whites_adjustments(global: f64, mask: Option<f32>) -> AllAdjustments {
        let mut all = blacks_adjustments(0.0, None);
        all.global.whites = global as f32 / crate::image_processing::WHITES_SCALE;
        if let Some(m) = mask {
            all.mask_count = 1;
            all.mask_adjustments[0].whites = m / crate::image_processing::WHITES_SCALE;
        }
        all.global.ag_local_tone = crate::mods::local_tone::Params::of(
            crate::mods::highlight_rule::Rule::LATEST,
            &all.global,
            &all.mask_adjustments[..all.mask_count as usize],
        );
        all
    }

    /// Whites measures once across ticks, only above 0 (a mask above 0 included), keeps
    /// nothing for an export, and leaves an edit made before the rule to the hand path.
    #[test]
    fn the_whites_table_is_measured_once_and_only_above_zero() {
        let image = dark_picture();
        let at = layout()
            .slots
            .iter()
            .find(|s| s.tool == "rm_whites")
            .unwrap()
            .slots
            .start;
        let measuring = Measuring::default();
        for tick in 1..=20_i16 {
            let all = whites_adjustments(f64::from(tick) * 4.0, None);
            assert!(measuring.prepare(&image, Some(9), &all));
            let slots = measuring
                .take_for(&Resolved::from(&all.global))
                .expect("laid out")
                .0;
            assert!(
                (slots[at][0] - f32::from(tick) * 4.0 / 100.0).abs() < 1e-6,
                "{tick}: {:?}",
                slots[at]
            );
            assert!(slots[at + 2..].iter().any(|v| *v != [0.0; 4]));
        }
        assert_eq!(measuring.measured.len(), SHARED_COPY + 1);
        // Below 0 alone asks for nothing; a mask above 0 over it asks for the table.
        let negative = whites_adjustments(-30.0, None);
        assert!(measuring.prepare(&image, Some(9), &negative));
        assert!(
            measuring
                .take_for(&Resolved::from(&negative.global))
                .is_none()
        );
        let mixed = whites_adjustments(-30.0, Some(50.0));
        assert_eq!(
            mixed.global.ag_local_tone.whites, 1,
            "a mask above 0 turns the rule on"
        );
        assert!(measuring.prepare(&image, Some(9), &mixed));
        let slots = measuring
            .take_for(&Resolved::from(&mixed.global))
            .unwrap()
            .0;
        assert!((slots[at][0] + 0.30).abs() < 1e-6, "{:?}", slots[at]);
        assert!(slots[at + 2..].iter().any(|v| *v != [0.0; 4]));
        // An export keeps nothing.
        let export = Measuring::default();
        let all = whites_adjustments(40.0, None);
        assert!(export.prepare(&image, None, &all));
        assert!(export.take_for(&Resolved::from(&all.global)).is_some());
        assert_eq!(export.measured.len(), 0);
        // An edit made before the rule has no Whites for the engine.
        let mut old = whites_adjustments(40.0, Some(20.0));
        old.global.ag_local_tone.whites = 0;
        assert!(measuring.prepare(&image, Some(9), &old));
        assert_eq!(params_of(&old)[at], [0.0; 4]);
    }

    /// The adjustments of an edit with Dehaze `global` and, optionally, one mask's, under
    /// the latest rule.
    fn dehaze_adjustments(global: f64, mask: Option<f32>) -> AllAdjustments {
        let mut all = blacks_adjustments(0.0, None);
        all.global.dehaze = global as f32 / crate::image_processing::DEHAZE_SCALE;
        if let Some(m) = mask {
            all.mask_count = 1;
            all.mask_adjustments[0].dehaze = m / crate::image_processing::DEHAZE_SCALE;
        }
        all.global.ag_local_tone = crate::mods::local_tone::Params::of(
            crate::mods::highlight_rule::Rule::LATEST,
            &all.global,
            &all.mask_adjustments[..all.mask_count as usize],
        );
        all
    }

    /// Dehaze measures the photo once across ticks, hands the same haze each time (one
    /// allocation), for either sign and for a mask over an edit at rest, and keeps
    /// nothing for an export.
    #[test]
    fn the_haze_is_measured_once_and_handed_over_for_either_sign() {
        let image = dark_picture();
        let handed = |at: &AllAdjustments, measuring: &Measuring, picture| {
            assert!(measuring.prepare(&image, picture, at));
            measuring.take_for(&Resolved::from(&at.global))
        };
        let slots = layout()
            .slots
            .iter()
            .find(|s| s.tool == "rm_dehaze")
            .unwrap()
            .clone();
        let measuring = Measuring::default();
        let mut first = None;
        for tick in 1..=20_i16 {
            let sign = if tick % 2 == 0 { -1.0 } else { 1.0 };
            let all = dehaze_adjustments(sign * f64::from(tick) * 4.0, None);
            let (params, data) = handed(&all, &measuring, Some(11)).expect("laid out");
            assert!(
                (params[slots.slots.start][0] - sign as f32 * f32::from(tick) * 4.0 / 100.0).abs()
                    < 1e-6
            );
            assert_eq!(
                params[slots.slots.start + 1][1],
                1.0,
                "a haze is handed over"
            );
            let (tool, haze) = &data[0];
            assert_eq!(*tool, "rm_dehaze");
            assert!(haze.len() > 8);
            assert!(
                Arc::ptr_eq(first.get_or_insert(haze.clone()), haze),
                "one haze"
            );
        }
        assert_eq!(measuring.measured.len(), SHARED_COPY + 1);
        // A mask alone over an edit at rest asks for it.
        let mask = dehaze_adjustments(0.0, Some(60.0));
        assert!(handed(&mask, &measuring, Some(11)).is_some());
        assert_eq!(measuring.measured.len(), SHARED_COPY + 1);
        // At rest: nothing.
        let rest = dehaze_adjustments(0.0, None);
        assert!(handed(&rest, &measuring, Some(11)).is_none());
        // An export keeps nothing.
        let export = Measuring::default();
        let all = dehaze_adjustments(40.0, None);
        assert!(handed(&all, &export, None).is_some());
        assert_eq!(export.measured.len(), 0);
    }

    /// Dragging Exposure does not measure Blacks or Whites again: their 512 px copy is
    /// the picture's, kept; only the table built from it follows Exposure.
    #[test]
    fn an_exposure_drag_measures_blacks_and_whites_once() {
        let image = dark_picture();
        let measuring = Measuring::default();
        for tick in 0..12 {
            let mut all = blacks_adjustments(-40.0, None);
            all.global.whites = 30.0 / crate::image_processing::WHITES_SCALE;
            all.global.exposure = tick as f32 * 0.07;
            all.global.ag_local_tone = crate::mods::local_tone::Params::of(
                crate::mods::highlight_rule::Rule::LATEST,
                &all.global,
                &all.mask_adjustments[..0],
            );
            assert!(measuring.prepare(&image, Some(21), &all));
            assert!(measuring.take_for(&Resolved::from(&all.global)).is_some());
        }
        assert_eq!(
            measuring.measured.len(),
            SHARED_COPY + 2,
            "one each, whatever Exposure did"
        );
    }

    /// The engine's measuring goes on while every worker of rayon's global pool waits
    /// on a lock, as the hand rules' does (mods/gpu_side_pool.rs).
    #[test]
    fn the_engines_measuring_goes_on_while_the_global_pool_waits() {
        let image = dark_picture();
        let all = whites_adjustments(40.0, None);
        assert!(
            crate::mods::gpu_side_pool::tests::finishes_while_the_global_pool_waits(move || {
                assert!(Measuring::default().prepare(&image, None, &all));
            })
        );
    }

    /// An edit made before the rule has no Blacks for the engine: the hand path keeps it.
    #[test]
    fn an_old_looks_blacks_is_left_to_the_hand_path() {
        let mut all = blacks_adjustments(-60.0, Some(-30.0));
        all.global.ag_local_tone.blacks = 0;
        let measuring = Measuring::default();
        assert!(measuring.prepare(&dark_picture(), Some(1), &all));
        assert_eq!(measuring.measured.len(), 0);
        let at = blacks_slots().start;
        let slots = params_of(&all);
        assert_eq!(slots[at], [0.0; 4]);
        assert_eq!(
            mask_params_of(&all.mask_adjustments[0], &all.global, false)[at],
            [0.0; 4]
        );
    }

    /// Black & white: the photo's switch is the tool's one slot, its grid the tool's data
    /// (the same as the app's own `gray_grid` to within the slider's round trip), the
    /// colour controls the app leaves out stay out, and the hand stage that made the photo
    /// grey is gone from the engine's source.
    #[test]
    fn black_and_white_is_one_slot_and_a_grid_from_the_edit() {
        let edit = serde_json::json!({ "saturation": 30, "hue": 20, "agBlackWhite": {
            "enabled": true, "reds": 40, "oranges": 30, "yellows": -20, "greens": 60,
            "aquas": -50, "blues": -80, "purples": 25, "magentas": 100 } });
        let all = crate::image_processing::get_all_adjustments_from_json(
            &edit,
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert!(all.global.ag_black_white.is_on());
        assert_eq!((all.global.saturation, all.global.hue), (0.0, 0.0));
        let at = layout()
            .slots
            .iter()
            .find(|s| s.tool == "rm_black_white")
            .expect("the tool is registered")
            .slots
            .start;
        let params = params_of(&all);
        assert_eq!(params[at], [1.0, 0.0, 0.0, 0.0]);
        let doc = edit_of_resolved(&Resolved::from(&all.global));
        let data = app_data(registry(), &doc).unwrap();
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].0, "rm_black_white");
        let want = crate::mods::black_white::gray_grid(all.global.ag_black_white.mix);
        assert_eq!(data[0].1.len(), want.len());
        let worst = data[0]
            .1
            .iter()
            .zip(want.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-5, "{worst}");
        // The same switch and mix hand the same grid again: sent to the GPU once.
        let again = app_data(registry(), &doc).unwrap();
        assert!(Arc::ptr_eq(&data[0].1, &again[0].1));
        // In colour: no slot, no data.
        let colour = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({}),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert_eq!(params_of(&colour)[at], [0.0; 4]);
        assert!(
            app_data(
                registry(),
                &edit_of_resolved(&Resolved::from(&colour.global))
            )
            .unwrap()
            .is_empty()
        );
        let source = argentum_source(SHADER_SOURCE).unwrap();
        assert!(!source.contains(BLACK_WHITE_HAND));
        assert!(source.contains("rm_black_white("));
    }

    /// The Curves panel's curves are the tool's slots for the photo and a block of its own
    /// for each mask, read from `ag_params` at the two sites; the hand calls are gone.
    #[test]
    fn curves_are_slots_and_a_block_per_mask() {
        let mut edit = serde_json::json!({ "masks": [{
            "id": "a", "name": "a", "visible": true, "invert": false,
            "adjustments": {}, "subMasks": [{ "id": "s", "type": "radial", "visible": true,
                                              "mode": "additive", "parameters": {} }] }] });
        edit["curves"] = crate::mods::render_ab::curves_preset(2);
        edit["masks"][0]["adjustments"]["curves"] = crate::mods::render_ab::curves_preset(1);
        let all = crate::image_processing::get_all_adjustments_from_json(
            &edit,
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        let layout = layout();
        let slots = layout.slots.iter().find(|s| s.tool == "rr_curves").unwrap();
        let photo = &params_of(&all)[slots.slots.clone()];
        // The counts: luma none (a straight line), red three, green three, blue two.
        assert_eq!(photo[0], [0.0, 3.0, 3.0, 2.0]);
        let (_, block, at) = layout
            .blocks
            .iter()
            .find(|b| b.0 == "rr_curves")
            .unwrap()
            .clone();
        assert_eq!(block, slots.slots);
        let buffer = packed(&all, &layout, None);
        let mask = layout.blocks_at() + at;
        // The mask's luma has four points, and no channel has any.
        assert_eq!(buffer[mask], [4.0, 0.0, 0.0, 0.0]);
        assert_eq!(buffer[mask + 1], [0.0, 0.0, 64.0, 48.0]);
        // The second mask's block is its own.
        assert_eq!(buffer[mask + layout.block_len][0], 0.0);
        let source = argentum_source(SHADER_SOURCE).unwrap();
        assert!(!source.contains("apply_all_curves(base_srgb"));
        assert!(!source.contains("apply_all_curves(pass_rgb"));
        // The function and its two calls: the photo's and the masks'.
        assert_eq!(source.matches("rr_curves(").count(), 3);
    }

    /// The RAW rendering is the tools' slots, a film look is the tool's own data and a fitted
    /// Camera Look the host's; the stage calls the engine's function, the hand one renamed.
    #[test]
    fn the_rendering_is_the_tools_and_a_look_is_their_data() {
        let layout = layout();
        let slots = |tool: &str| {
            layout
                .slots
                .iter()
                .find(|s| s.tool == tool)
                .unwrap()
                .clone()
        };
        let mut all = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({ "rawToneRendering": "dngStandard" }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert_eq!(all.global.raw_tone_mode, 3);
        let standard = slots("ag_dng_standard");
        let params = params_of(&all);
        // On, with the 16 points of the photo's curve; no look.
        assert_eq!(params[standard.slots.start], [1.0, 16.0, 0.0, 0.0]);
        assert_eq!(params[slots("rm_camera_look").slots.start], [0.0; 4]);
        // Another rendering turns the tool off, which is on without a word.
        all.global.raw_tone_mode = 1;
        assert_eq!(params_of(&all)[standard.slots.start], [0.0; 4]);
        // A film look: its slot is on, and its data is the look's own, the same the app hands
        // its shader for the look's number.
        let look = crate::mods::fuji_ish::names()[2].clone();
        let film = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({ "rawToneRendering": format!("{}{look}", crate::mods::fuji_ish::PREFIX) }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        let number = film.global.ag_camera_look.look;
        assert_ne!(number, 0);
        assert_eq!(crate::mods::fuji_ish::index_of(number), Some(3));
        assert_eq!(
            params_of(&film)[slots("rm_camera_look").slots.start][0],
            1.0
        );
        let own = app_data(registry(), &edit_of_resolved(&Resolved::from(&film.global))).unwrap();
        let (_, data) = own.iter().find(|(t, _)| *t == "rm_camera_look").unwrap();
        assert_eq!(**data, crate::mods::camera_look::gpu_data(number).unwrap());
        // The host's copy of a look is kept: the same number is the same `Arc`.
        let a = fitted_look_data(number).unwrap();
        assert!(Arc::ptr_eq(&a, &fitted_look_data(number).unwrap()));
        let source = argentum_source(SHADER_SOURCE).unwrap();
        assert!(source.contains("return ag_dng_standard_engine(linear, mode == 5u, judging);"));
        assert!(source.contains("fn ag_dng_standard_hand("));
        assert!(!source.contains("return ag_dng_standard(linear"));
    }

    /// The accessor and the loop's two calls come from the registry's slots,
    /// and the shader says so once each.
    #[test]
    fn the_masks_part_comes_from_the_registrys_slots() {
        let source = argentum_source(SHADER_SOURCE).unwrap();
        // One pass over the masks before each of the two anchors, and none else.
        for held in 0..13 {
            let sum =
                format!("ag_s{held} = ag_s{held} + ag_params[1195u + i * 13u + {held}u] * w;");
            assert_eq!(source.matches(&sum).count(), 1);
            assert_eq!(
                source
                    .matches(&format!("ag_msum_{held} = ag_s{held};"))
                    .count(),
                1
            );
        }
        assert!(source.contains("if (i == 0u) { v += ag_msum_0; }"));
        // Blacks holds slots 1 to 401 and sums its slider, the first; Whites 402 to 1054, the
        // same, and Dehaze the next two, the first; Calibration holds the two after and sums
        // nothing, and Contrast/tone (`rr_basic_tone`) the two after that, which no mask sums, and White balance (`rr_white_balance`) the eight after, likewise.
        assert!(source.contains("if (i == 1u) { v += ag_msum_1; }"));
        assert!(source.contains("if (i == 402u) { v += ag_msum_2; }"));
        assert!(source.contains("if (i == 1055u) { v += ag_msum_3; }"));
        assert!(source.contains("if (i == 1057u) { v += ag_msum_4; }"));
        assert!(source.contains("if (i == 1089u) { v += ag_msum_5; }"));
        assert!(!source.contains("if (i == 403u)"));
        assert!(!source.contains("if (i == 1059u)"));
        assert!(source.contains("if (i == 1096u) { v += ag_msum_12; }"));
        assert!(!source.contains("t_exposure - adjustments.global.exposure"));
    }
}
