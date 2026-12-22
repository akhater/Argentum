// ============================================================================
// Argentum's harvested shader maths.
//
// Ours alone — upstream RapidRAW has never seen this file, so it can never
// conflict on a merge. It is glued in front of their shader.wgsl at build time
// by gpu_processing.rs, so anything declared here is visible to their code.
//
// Their file gets one call line per tool, nothing more. See CLAUDE.md,
// "HARD RULE: mergeability".
//
// Naming: functions carry the prefix of where the maths came from —
//   dt_    darktable
//   rt_    RawTherapee
//   gimp_  GIMP / GEGL
//   paper_ a published paper with no reference implementation
// ============================================================================


// ---------------------------------------------------------------------------
// White balance is RapidRAW's, from 1.6.5.
//
// dt_white_balance lived here from 26.37.2: the slider turned into an
// illuminant on the daylight locus and the image was adapted from it to D65 in
// Bradford cone space. RapidRAW 1.6.5 shipped the same idea, done further -
// Bradford gains in log-LMS, a Kelvin mode read from the camera's as-shot data,
// white balance per mask, and a picker that averages an area of the original -
// so theirs runs and this was retired rather than kept as a second engine.
//
// Ours also decoded the RAW a second time before adapting, on the belief that
// the shader was fed the preview encode. It is not: the render input is the
// decoder's scene-linear output, which is what theirs assumes. See the
// RapidRAW 1.6.5 review of 2026-10-07 (docs/UPSTREAM_CATCHUP.md, in git
// history).
//
// Auto white balance survives, in mods/auto_wb.rs: it detects the illuminant
// and hands it to their white_balance::pick_white_balance, so the wand and
// their picker answer in the same units. Old edits made with the retired
// sliders are converted on load by mods/wb_legacy.rs.
// ---------------------------------------------------------------------------


// ============================================================================
// THE PIPELINE ANCHOR
//
// One call into shader.wgsl, forever.
//
// Every harvested tool used to cost a line of their shader: one call, one more
// line, one more place an upstream release can collide with us. Ten tools is
// ten lines and looks harmless. A hundred is a hundred lines in the file that
// *is* RapidRAW's image engine, and the merge stops being worth doing.
//
// So their shader calls this and nothing else. Adding a tool means adding a
// line *here*, in our file, which costs their side nothing.
//
// STAGES
//
// Five of them, because tools genuinely belong at different points and pretending
// otherwise would be worse than the line it saves:
//
//   ag_stage_scene_linear  before the tone curve, on linear data. Colour work
//                          lives here: white balance, calibration, anything
//                          involving a matrix.
//   ag_stage_color         after their colour controls, before their Color
//                          Grading: B&W.
//   ag_stage_tone          right after their tone mapper, which it can replace
//                          for a RAW: the RAW tone renderings (see below).
//   ag_stage_grade         after the Curves panel and a LUT, before grain:
//                          a provider look's grain, then Lightroom's colour
//                          grading (see below).
//   ag_stage_display       after tone mapping, on display-referred data.
//
// A tool joins the stage it belongs to here, so adding it never touches their
// file, which is the whole point.
//
// ORDER IS THE CONTRACT
//
// Tools run top to bottom as written. A tool that needs another's output goes
// below it. Keep that explicit rather than relying on where a call happens to
// have been inserted.
// ============================================================================

/// Sharpening's settings, as `mods/sharpen.rs` lays them out.
///
/// This shader never reads them: sharpening is whole-image passes, run by
/// `mods/input_stage.rs` before this shader starts, and what arrives here as
/// `input_texture` is already sharpened. The struct exists so their
/// `GlobalAdjustments` has the same layout on both sides of the buffer -
/// 560 bytes, field for field with `sharpen::Params`.
struct AgSharpen {
    capture_amount: f32,
    capture_radius: f32,
    capture_corner: f32,
    capture_iterations: u32,
    usm_amount: f32,
    usm_radius: f32,
    usm_threshold: f32,
    contrast: f32,
    flags: u32,
    usm_contrast: f32,
    local_auto: u32,
    local_show: u32,
    local: array<f32, 32>,
    local_radius: array<f32, 32>,
    local_threshold: array<f32, 32>,
    local_contrast: array<f32, 32>,
}

/// B&W's settings, as `mods/black_white.rs` lays them out (`Params`, 48
/// bytes). The shader reads `enabled`; the grid made from `mix` is in
/// `ag_gray_grid`.
struct AgBlackWhite {
    enabled: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    mix: array<f32, 8>,
}

/// The camera profile, as a correction on already-decoded pixels.
///
/// The decode has already turned camera RGB into sRGB using rawler's own matrix
/// for this body. This is the difference between that and the profile's — see
/// mods/profile_correction.rs for the derivation — so applying it here gives
/// the same result as decoding with the profile, without decoding again.
///
/// Identity when no profile is chosen, which is not a special case: the matrix
/// really is the identity and this really does multiply by it, so a photo
/// without a profile is bit-for-bit what it was.
fn ag_camera_profile(color: vec3<f32>, r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(r0.xyz, color),
        dot(r1.xyz, color),
        dot(r2.xyz, color),
    );
}

/// Scene-linear stage: everything Argentum does before the tone curve.
///
/// Order matters. The profile comes first because it decides what the colours
/// *are*; white balance then decides what the light was. Doing it the other way
/// would balance one rendering and then swap the rendering underneath it.
fn ag_stage_scene_linear(
    color: vec3<f32>,
    profile_r0: vec4<f32>,
    profile_r1: vec4<f32>,
    profile_r2: vec4<f32>,
) -> vec3<f32> {
    var c = color;
    c = ag_camera_profile(c, profile_r0, profile_r1, profile_r2);
    return c;
}


// ============================================================================
// THE LOCAL TONE ANCHOR: Shadows and Highlights (mods/local_tone.rs)
//
// For edits made since RAWmakase's rule (highlight_rule::Rule::tones_by_rule):
// a luminance gain per pixel from a smooth base level, read off curves made
// for the photo by small networks fitted to Camera Raw 18.7. It takes the
// place of their apply_tonal_adjustments' Shadows and their
// apply_highlights_adjustment, at the same point of their shader (scene
// linear, after white balance, before Whites, Blacks and the tone mapper):
// it applies the gain and hands them Shadows and Highlights at 0. Older
// edits keep theirs: `on` is 0.
//
// The engine's rm_local_tone.rs `LocalTone::log_gain` is its CPU twin, and
// `gpu_data` lays out `ag_local_tone` (tests/parity_rm_local_tone.rs holds
// them together).
//
// from RAWmakase crates/rawmakase-engine/src/develop/gpu/develop.wgsl @
// 0170c9c9 (v0.12.0, the same as at v0.11.0 9f6a5033, MIT): `local_curve`,
// `pair_ramp` and `local_gain`'s path for a pixel's own Shadows and
// Highlights (c57b4d1f, 79738a3f, 0669bbee). Its loop over the four map corners is written out, as
// rm_look_lookup's is, for DirectX 12's WARP.
// ============================================================================

/// Whether a render takes Shadows and Highlights by the rule, as
/// `local_tone::Params` lays it out (16 bytes).
struct AgLocalTone {
    on: u32,
    drag: u32,               // read by mods/local_tone.rs, not here
    fit_v0_11: u32,          // read by mods/local_tone.rs, not here
    dehaze: u32,             // 1: Dehaze by the rule (mods/dehaze.rs), its haze at AG_DH_AT
    blacks: u32,             // 1: negative Blacks by the rule (mods/blacks.rs), its gains at AG_BK_AT
    whites: u32,             // 1: positive Whites by the rule (mods/whites.rs), its shares at AG_WH_AT
    sensor_white: f32,       // read by mods/whites.rs, not here
    mask_tone: u32,          // 1: a mask's Shadows and Highlights through ag_mask_tone
}

/// The photo's map and curves, as rm_local_tone.rs `layout` lays them out.
/// Written by gpu_processing.rs when `on` is 1.
@group(0) @binding(25) var<storage, read> ag_local_tone: array<f32>;

const AG_LT_CURVE = 50u;       // lo, hi, 48 values
const AG_LT_CURVES_AT = 4u;
const AG_LT_PIX_AT = 204u;
const AG_LT_PAIR_AT = 404u;
const AG_LT_GRIDS_AT = 420u;
const AG_LT_FLOOR = 6.1035156e-5;
const AG_LT_SAME_POWER = 1.7;
const AG_LT_OPPOSITE_RATE = 2.4;
/// Their t_shadows and t_highlights are the slider over SCALES' 120; the rule
/// takes it over 100.
const AG_LT_SLIDER = 1.2;
const AG_MASK_TONE_BOW = 0.35;

/// A mask's Shadows or Highlights, in their units (the slider over 120), as the
/// global slider value it applies, before the mask's influence: Camera Raw's
/// mask curve, mods/local_tone.rs `mask_tone` (from RAWmakase 992eabdc, MIT,
/// `masks/local.rs`). ±50 applies 0.59 of ±100; 0 and ±100 stay.
fn ag_mask_tone(v: f32) -> f32 {
    let s = v * AG_LT_SLIDER;
    return s * (1.0 + AG_MASK_TONE_BOW * max(1.0 - abs(s), 0.0)) / AG_LT_SLIDER;
}

/// `Curve::eval` of the curve at `at`.
fn rm_lt_curve(at: u32, x: f32) -> f32 {
    let lo = ag_local_tone[at];
    let hi = ag_local_tone[at + 1u];
    let f = clamp((x - lo) / (hi - lo) * 48.0 - 0.5, 0.0, 47.0);
    let j = min(u32(f), 46u);
    let a = ag_local_tone[at + 2u + j];
    return a + (ag_local_tone[at + 3u + j] - a) * (f - f32(j));
}

/// `ramp`: how much of a slider's fraction applies when the other slider is
/// `ratio` of it.
fn rm_lt_ramp(ratio: f32, same: bool) -> f32 {
    let r = clamp(ratio, 0.0, 1.0);
    if (same) {
        return pow(r, AG_LT_SAME_POWER);
    }
    return (1.0 - exp(-AG_LT_OPPOSITE_RATE * r)) / (1.0 - exp(-AG_LT_OPPOSITE_RATE));
}

/// One map cell's prediction of the base level at `l` (`MapBase::base`).
fn rm_lt_corner(idx: u32, cells: u32, l: f32) -> f32 {
    let g = AG_LT_GRIDS_AT + idx;
    let lap_hat = ag_local_tone[g] * l + ag_local_tone[g + cells];
    let d = ag_local_tone[g + 2u * cells] * l + ag_local_tone[g + 3u * cells];
    return l + exp(-0.5 * d * d) * (lap_hat - l);
}

/// `LocalTone::log_gain`: the log2 gain of the pixel at `coord` of a picture
/// `size` big, whose scene luminance is `lum`, at Shadows `s` and Highlights
/// `h` (-1 to 1).
fn rm_local_tone_log_gain(coord: vec2<f32>, size: vec2<f32>, lum: f32, s: f32, h: f32) -> f32 {
    if (s == 0.0 && h == 0.0) {
        return 0.0;
    }
    let own = log2(clamp(lum, AG_LT_FLOOR, 1e12));
    let w = u32(ag_local_tone[0]);
    let ht = u32(ag_local_tone[1]);
    let fx = clamp((coord.x + 0.5) * (f32(w) / size.x) - 0.5, 0.0, f32(w - 1u));
    let fy = clamp((coord.y + 0.5) * (f32(ht) / size.y) - 0.5, 0.0, f32(ht - 1u));
    let ix = u32(fx);
    let iy = u32(fy);
    let jx = min(ix + 1u, w - 1u);
    let jy = min(iy + 1u, ht - 1u);
    let tx = fx - f32(ix);
    let ty = fy - f32(iy);
    let cells = w * ht;
    let base = (1.0 - tx) * (1.0 - ty) * rm_lt_corner(iy * w + ix, cells, own)
        + tx * (1.0 - ty) * rm_lt_corner(iy * w + jx, cells, own)
        + (1.0 - tx) * ty * rm_lt_corner(jy * w + ix, cells, own)
        + tx * ty * rm_lt_corner(jy * w + jx, cells, own);
    // With both set, each curve is blended toward a uniform gain at its
    // extreme (`Pair::at`): its fraction for the sliders' signs, ramped in
    // over the other slider's share of it.
    var blend = vec4<f32>(0.0);
    var pair_shift = 0.0;
    if (s != 0.0 && h != 0.0) {
        let same = (s > 0.0) == (h > 0.0);
        let c = select(select(3u, 1u, h < 0.0), select(2u, 0u, h > 0.0), s > 0.0);
        let a = min(abs(s), 1.0);
        let b = min(abs(h), 1.0);
        let lo = min(a, b);
        let hi = max(a, b);
        blend = vec4<f32>(
            ag_local_tone[AG_LT_PAIR_AT + 4u + 2u * c] * rm_lt_ramp(b / a, same),
            ag_local_tone[AG_LT_PAIR_AT + select(2u, 0u, s > 0.0)],
            ag_local_tone[AG_LT_PAIR_AT + 5u + 2u * c] * rm_lt_ramp(a / b, same),
            ag_local_tone[AG_LT_PAIR_AT + select(1u, 3u, h > 0.0)],
        );
        pair_shift = ag_local_tone[AG_LT_PAIR_AT + 12u + c] * lo * rm_lt_ramp(lo / hi, same);
    }
    var sg = 0.0;
    if (s != 0.0) {
        let k = select(2u, 0u, s > 0.0);
        let g = rm_lt_curve(AG_LT_CURVES_AT + k * AG_LT_CURVE, base);
        let pg = rm_lt_curve(AG_LT_PIX_AT + k * AG_LT_CURVE, own);
        sg = (g + blend.x * (blend.y - g) + pg) * min(abs(s), 1.0);
    }
    var hg = 0.0;
    if (h != 0.0) {
        let k = select(1u, 3u, h > 0.0);
        let g = rm_lt_curve(AG_LT_CURVES_AT + k * AG_LT_CURVE, base);
        let pg = rm_lt_curve(AG_LT_PIX_AT + k * AG_LT_CURVE, own);
        hg = (g + blend.z * (blend.w - g) + pg) * min(abs(h), 1.0);
    }
    return sg + hg + pair_shift;
}

/// Local tone stage: Shadows and Highlights by the rule, for a render whose
/// `on` is 1, then Dehaze by the rule, for one whose `dehaze` is 1, then
/// positive Whites by the rule, for one whose `whites` is 1, then negative Blacks
/// by the rule, for one whose `blacks` is 1, in the order of RAWmakase's scene
/// stage. Their Shadows and Highlights (a mask's added in)
/// are taken from `shadows` and `highlights`, which it leaves at 0 for their
/// functions; their Dehaze was taken before their apply_dehaze (`ag_take_dehaze`)
/// and arrives as `dehaze` (-1 to 1). `exposure` is the pixel's Exposure in stops
/// (a mask's added in), which the photo's airlight follows. A negative Blacks was
/// taken from their apply_tonal_adjustments (`ag_take_blacks`) and arrives as
/// `blacks` (-1 to 0); a positive Whites likewise (`ag_take_whites`), as `whites`
/// (0 to 1).
fn ag_stage_local_tone(
    color: vec3<f32>,
    coord: vec2<u32>,
    shadows: ptr<function, f32>,
    highlights: ptr<function, f32>,
    exposure: f32,
    dehaze: f32,
    whites: f32,
    blacks: f32,
) -> vec3<f32> {
    var c = color;
    var log_gain = 0.0;
    let size = vec2<f32>(textureDimensions(input_texture));
    if (adjustments.global.ag_local_tone.on != 0u) {
        let s = *shadows * AG_LT_SLIDER;
        let h = *highlights * AG_LT_SLIDER;
        *shadows = 0.0;
        *highlights = 0.0;
        if (s != 0.0 || h != 0.0) {
            log_gain = rm_local_tone_log_gain(vec2<f32>(coord), size, get_luma(c), s, h);
            c *= exp2(log_gain);
        }
    }
    // A haze handed over: its width is not 0. One exit per function on this
    // path, no early return: FXC's code for one made the whole shader time out on
    // DirectX 12's WARP.
    if (dehaze != 0.0 && ag_local_tone[AG_DH_AT] >= 1.0) {
        c = rm_dehaze(c, vec2<f32>(coord), size, dehaze, exp2(exposure + log_gain));
    }
    // Shares handed over: their header starts with 1, not the buffer's 0. Read
    // whatever the setting and kept by `select`: WARP renders black with this and
    // Blacks below both behind an `if` of their own.
    let handed = whites > 0.0 && ag_local_tone[AG_WH_AT] == 1.0;
    c = select(c, rm_whites(c, whites), handed);
    // Gains handed over: their Blacks 0 row is 1, not the buffer's 0.
    if (blacks < 0.0 && ag_local_tone[AG_BK_AT + AG_BK_ZERO_AT] == 1.0) {
        c = rm_blacks(c, blacks);
    }
    return c;
}

// ============================================================================
// Dehaze by RAWmakase's rule (mods/dehaze.rs), in the local tone stage.
//
// For edits made since it (highlight_rule::Rule::dehazes_by_rule): one
// dark-channel haze model for both signs, fitted to Camera Raw 18.7, from the
// photo's airlight and haze density measured on a 512 px copy. Their
// apply_dehaze, before the camera profile, gets Dehaze at 0 (`ag_take_dehaze`).
//
// The engine's rm_haze.rs `Dehazing::at` is its CPU twin, and `Haze::gpu_data`
// lays out the haze, at AG_DH_AT in `ag_local_tone` (tests/parity_rm_haze.rs
// holds them together).
//
// from RAWmakase crates/rawmakase-engine/src/develop/gpu/develop.wgsl @
// 0170c9c9 (v0.12.0, MIT): `haze_omega`, `haze_omega_rendered`,
// `haze_neg_strength`, `haze_neg_strength_rendered`, `haze_dark_weight`,
// `haze_grid_sample`, `haze_density`, `dehaze_positive` and
// `dehaze_negative` (a42d327a), on linear ProPhoto as theirs.
// ============================================================================

/// Where the haze starts in `ag_local_tone`: after the most the map and curves
/// take (rm_local_tone.rs `layout::LEN`), laid out as rm_haze.rs `layout`.
const AG_DH_AT = 1048996u;
const AG_DH_AIR_AT = 4u;
const AG_DH_DENSITY_AT = 8u;
/// Their t_dehaze is the slider over SCALES' 750; the rule takes it over 100.
const AG_DH_SLIDER = 7.5;
/// rm_haze.rs `luminance`: linear ProPhoto's Y, at RAWmakase's haze precision
/// (7 digits). Dehaze keeps it so it matches their rule (parity_rm_haze). Two
/// more ProPhoto Y weights exist, each at its own source's precision and kept
/// apart so no pixel moves: AG_PROPHOTO_Y below (histogram) and `luminance` in
/// engine/src/rm_camera_look/pairs.rs (alignment).
const AG_DH_LW = vec3<f32>(0.2880402, 0.7118741, 0.0000857);

/// Takes Dehaze (a mask's added in) from their apply_dehaze for a render that
/// dehazes by the rule, leaving it at 0 for them; returns it over 100, or 0.
fn ag_take_dehaze(dehaze: ptr<function, f32>) -> f32 {
    var s = 0.0;
    if (adjustments.global.ag_local_tone.dehaze != 0u) {
        s = *dehaze * AG_DH_SLIDER;
        *dehaze = 0.0;
    }
    return s;
}

fn rm_haze_omega(s_in: f32) -> f32 {
    let s = clamp(s_in, 0.0, 1.0);
    var v = 0.46 + (0.88 - 0.46) * (s - 0.5) / 0.5;
    if (s <= 0.5) {
        v = 0.23 + (0.46 - 0.23) * (s - 0.2) / 0.3;
    }
    if (s <= 0.2) {
        v = 1.15 * s;
    }
    return v;
}

fn rm_haze_omega_rendered(s_in: f32) -> f32 {
    let s = clamp(s_in, 0.0, 1.0);
    var v = 0.72 + (0.88 - 0.72) * (s - 0.75) / 0.25;
    if (s <= 0.75) {
        v = 0.50 + (0.72 - 0.50) * (s - 0.50) / 0.25;
    }
    if (s <= 0.50) {
        v = 0.26 + (0.50 - 0.26) * (s - 0.25) / 0.25;
    }
    if (s <= 0.25) {
        v = 0.26 * s / 0.25;
    }
    return v;
}

fn rm_haze_neg_strength(mag_in: f32) -> f32 {
    let s = clamp(mag_in, 0.0, 1.0);
    var v = 2.30 + (4.30 - 2.30) * (s - 0.75) / 0.25;
    if (s <= 0.75) {
        v = 1.25 + (2.30 - 1.25) * (s - 0.50) / 0.25;
    }
    if (s <= 0.50) {
        v = 0.50 + (1.25 - 0.50) * (s - 0.25) / 0.25;
    }
    if (s <= 0.25) {
        v = 0.50 * s / 0.25;
    }
    return v;
}

fn rm_haze_neg_strength_rendered(mag_in: f32) -> f32 {
    let s = clamp(mag_in, 0.0, 1.0);
    var v = 3.00 + (6.50 - 3.00) * (s - 0.75) / 0.25;
    if (s <= 0.75) {
        v = 1.45 + (3.00 - 1.45) * (s - 0.50) / 0.25;
    }
    if (s <= 0.50) {
        v = 0.55 + (1.45 - 0.55) * (s - 0.25) / 0.25;
    }
    if (s <= 0.25) {
        v = 0.55 * s / 0.25;
    }
    return v;
}

fn rm_haze_dark_weight(y: f32) -> f32 {
    let u = clamp((y - 0.0005) / (0.003 - 0.0005), 0.0, 1.0);
    return u * u * (3.0 - 2.0 * u);
}

fn rm_haze_grid_sample(base: u32, w: u32, ix: u32, iy: u32, jx: u32, jy: u32, tx: f32, ty: f32) -> f32 {
    let top = ag_local_tone[base + iy * w + ix] * (1.0 - tx) + ag_local_tone[base + iy * w + jx] * tx;
    let bottom = ag_local_tone[base + jy * w + ix] * (1.0 - tx) + ag_local_tone[base + jy * w + jx] * tx;
    return top * (1.0 - ty) + bottom * ty;
}

/// `Dehazing::density` at position `pos` of a picture `size` big.
fn rm_haze_density(pos: vec2<f32>, size: vec2<f32>, y_rel: f32) -> f32 {
    let w = u32(ag_local_tone[AG_DH_AT]);
    let h = u32(ag_local_tone[AG_DH_AT + 1u]);
    let fx = clamp((pos.x + 0.5) * (f32(w) / size.x) - 0.5, 0.0, f32(w - 1u));
    let fy = clamp((pos.y + 0.5) * (f32(h) / size.y) - 0.5, 0.0, f32(h - 1u));
    let ix = u32(fx);
    let iy = u32(fy);
    let jx = min(ix + 1u, w - 1u);
    let jy = min(iy + 1u, h - 1u);
    let tx = fx - f32(ix);
    let ty = fy - f32(iy);
    let base = AG_DH_AT + AG_DH_DENSITY_AT;
    var density = rm_haze_grid_sample(base, w, ix, iy, jx, jy, tx, ty);
    if (ag_local_tone[AG_DH_AT + 2u] != 0.0) {
        let second = rm_haze_grid_sample(base + w * h, w, ix, iy, jx, jy, tx, ty);
        density = clamp(density * clamp(y_rel, 0.0, 2.0) + second, 0.0, 1.0);
    }
    return density;
}

/// `Dehazing::at`: Dehaze `s` (-1 to 1) on `color` (linear sRGB, taken to
/// ProPhoto and back) at position `pos` of a picture `size` big; `gain` is
/// what the airlight, measured at Exposure 0, has been multiplied by since:
/// Exposure and the local tone gain.
fn rm_dehaze(color: vec3<f32>, pos: vec2<f32>, size: vec2<f32>, s: f32, gain: f32) -> vec3<f32> {
    let pro = AG_SRGB_TO_PROPHOTO * color;
    let rendered = ag_local_tone[AG_DH_AT + 2u] != 0.0;
    let positive = s > 0.0;
    let air0 = vec3<f32>(
        ag_local_tone[AG_DH_AT + AG_DH_AIR_AT],
        ag_local_tone[AG_DH_AT + AG_DH_AIR_AT + 1u],
        ag_local_tone[AG_DH_AT + AG_DH_AIR_AT + 2u],
    );
    // Positive Dehaze keeps the airlight above 1e-9 (`Dehazing::apply`), negative
    // does not (`apply_negative`).
    let air = select(air0 * gain, max(air0 * gain, vec3<f32>(1e-9)), positive);
    let y = max(dot(pro, AG_DH_LW), 0.0);
    let y_rel = y / max(dot(air, AG_DH_LW), 1e-9);
    // One density read for both signs (FXC's code for two made the shader time out
    // on DirectX 12's WARP): positive Dehaze reads it at y_rel only for a rendered
    // file.
    let density = rm_haze_density(pos, size, select(y_rel, select(0.0, y_rel, rendered), positive));
    let dark = rm_haze_dark_weight(y);
    var out: vec3<f32>;
    if (positive) {
        let pixel_dc = max(min(min(pro.x / air.x, pro.y / air.y), pro.z / air.z), 0.0);
        let d = min(density, pixel_dc) * dark;
        let omega = select(rm_haze_omega(s), rm_haze_omega_rendered(s), rendered);
        let drop = min(omega * d, 1.0 - 0.28);
        let t = 1.0 - drop;
        let j = (pro - drop * air) / t;
        // No channel below half the colour scaled by the luminance's change.
        let ratio = max(dot(j, AG_DH_LW), 0.0) / max(y, 1e-9);
        out = max(j, 0.5 * pro * ratio);
    } else {
        let d = min(density, y_rel) * dark;
        let k = select(rm_haze_neg_strength(-s), rm_haze_neg_strength_rendered(-s), rendered);
        let t = select(exp(-k * d), 1.0 / (1.0 + k * d), rendered);
        out = t * pro + (1.0 - t) * air;
    }
    return AG_PROPHOTO_TO_SRGB * out;
}


// ============================================================================
// Negative Blacks by Camera Raw's response (mods/blacks.rs), in the local tone
// stage, after Dehaze.
//
// For edits made since it (highlight_rule::Rule::blacks_by_rule): a gain per
// channel in linear ProPhoto, read from the photo's gains (rm_blacks.rs
// `Blacks::gpu_data`, at AG_BK_AT in `ag_local_tone`): a row of samples over
// log2 values -16 to 6 for each Blacks from -1 to 0 in eighths. Values at or
// above 1 keep theirs, but for edits made since the white roll rule
// (Rule::rolls_blacks, `blacks` 2), whose gains read Camera Raw's default white
// curve and reach on. Their apply_tonal_adjustments gets a negative Blacks at 0
// (`ag_take_blacks`); a positive one stays theirs.
//
// The engine's rm_blacks.rs `Blacks::at` is its CPU twin
// (tests/parity_rm_blacks.rs holds them together). The response is RAWmakase
// v0.12.1's tables (dadf8d0b, MIT), `scene_tone/blacks.bin` and
// `default_black.bin`, laid out per photo on the CPU.
// ============================================================================

/// Where the Blacks gains start in `ag_local_tone`: after the haze's most
/// (rm_haze.rs `layout::LEN`), laid out as rm_blacks.rs `layout`.
const AG_BK_AT = 1573292u;
const AG_BK_SAMPLES = 177u;
const AG_BK_FIRST = -16.0;
const AG_BK_STEP = 0.125;
/// The first gain of the Blacks 0 row, always 1.
const AG_BK_ZERO_AT = 1416u;
/// Their t_blacks is the slider over SCALES' 40; the rule takes it over 100.
const AG_BK_SLIDER = 0.4;

/// Takes a negative Blacks (a mask's added in) from their apply_tonal_adjustments
/// for a render that takes it by the rule, leaving it at 0 for them; returns it
/// over 100 (-1 to 0), or 0. A positive Blacks stays theirs.
fn ag_take_blacks(blacks: ptr<function, f32>) -> f32 {
    var s = 0.0;
    if (adjustments.global.ag_local_tone.blacks != 0u && *blacks < 0.0) {
        s = max(*blacks * AG_BK_SLIDER, -1.0);
        *blacks = 0.0;
    }
    return s;
}

/// The gain of row `r` at sample `k` and `t` of the way to the next.
fn rm_blacks_sample(r: u32, k: u32, t: f32) -> f32 {
    let at = AG_BK_AT + r * AG_BK_SAMPLES + k;
    return ag_local_tone[at] * (1.0 - t) + ag_local_tone[at + 1u] * t;
}

/// `Blacks::at`: Blacks `s` (-1 to 0) on `color` (linear sRGB, taken to
/// ProPhoto and back). One exit, no branch around a read (WARP, engine README).
fn rm_blacks(color: vec3<f32>, s: f32) -> vec3<f32> {
    let pro = AG_SRGB_TO_PROPHOTO * color;
    let fs = clamp((s + 1.0) * 8.0, 0.0, 8.0);
    let r = min(u32(fs), 7u);
    let ts = fs - f32(r);
    let fy = clamp(
        (log2(max(pro, vec3<f32>(1e-30))) - AG_BK_FIRST) / AG_BK_STEP,
        vec3<f32>(0.0),
        vec3<f32>(f32(AG_BK_SAMPLES - 1u)),
    );
    let k = min(vec3<u32>(fy), vec3<u32>(AG_BK_SAMPLES - 2u));
    let ty = fy - vec3<f32>(k);
    let lo = vec3<f32>(
        rm_blacks_sample(r, k.x, ty.x),
        rm_blacks_sample(r, k.y, ty.y),
        rm_blacks_sample(r, k.z, ty.z),
    );
    let hi = vec3<f32>(
        rm_blacks_sample(r + 1u, k.x, ty.x),
        rm_blacks_sample(r + 1u, k.y, ty.y),
        rm_blacks_sample(r + 1u, k.z, ty.z),
    );
    // Values at and above 1 keep theirs, but for an edit that reads Blacks' input
    // through Camera Raw's default white curve (`blacks` 2), whose gains reach on.
    let top = select(1.0, 3.0e38, adjustments.global.ag_local_tone.blacks == 2u);
    let gain = select(lo * (1.0 - ts) + hi * ts, vec3<f32>(1.0), pro >= vec3<f32>(top));
    return AG_PROPHOTO_TO_SRGB * (pro * gain);
}

// ============================================================================
// Positive Whites by Camera Raw's response (mods/whites.rs), in the local tone
// stage, after Dehaze and before Blacks.
//
// For edits made since it (highlight_rule::Rule::whites_by_rule), on RAW files: a
// value takes the share of its room to the rendering's white that Camera Raw's
// Whites takes of its own, read from the photo's shares (rm_whites.rs
// `Whites::gpu_data`, at AG_WH_AT in `ag_local_tone`): the white, then a row of
// samples over log2 values -10 to 8 for each Whites from 0 to 1 in eighths,
// applied DNG RGBTone fashion in linear ProPhoto. Their
// apply_tonal_adjustments gets a positive Whites at 0 (`ag_take_whites`); a
// negative one stays theirs.
//
// The engine's rm_whites.rs `Whites::at` is its CPU twin
// (tests/parity_rm_whites.rs holds them together). The response is RAWmakase
// v0.12.1's tables (dadf8d0b, MIT), `scene_tone/white3.bin` and `white.bin`,
// laid out per photo on the CPU.
// ============================================================================

/// Where the Whites shares start in `ag_local_tone`: after the Blacks gains
/// (rm_blacks.rs `layout::LEN`), laid out as rm_whites.rs `layout`: 1, the white,
/// two unused, then the rows from AG_WH_ROWS_AT.
const AG_WH_AT = 1574885u;
const AG_WH_ROWS_AT = 4u;
const AG_WH_SAMPLES = 289u;
const AG_WH_FIRST = -10.0;
const AG_WH_STEP = 0.0625;
/// Their t_whites is the slider over SCALES' 40; the rule takes it over 100.
const AG_WH_SLIDER = 0.4;

/// Takes a positive Whites (a mask's added in) from their apply_tonal_adjustments
/// for a render that takes it by the rule, leaving it at 0 for them; returns it
/// over 100 (0 to 1), or 0. A negative Whites stays theirs.
fn ag_take_whites(whites: ptr<function, f32>) -> f32 {
    var s = 0.0;
    if (adjustments.global.ag_local_tone.whites != 0u && *whites > 0.0) {
        s = min(*whites * AG_WH_SLIDER, 1.0);
        *whites = 0.0;
    }
    return s;
}

/// The share of row `r` at sample `k` and `t` of the way to the next
/// (`Whites::share`).
fn rm_whites_sample(r: u32, k: u32, t: f32) -> f32 {
    let at = AG_WH_AT + AG_WH_ROWS_AT + r * AG_WH_SAMPLES + k;
    return ag_local_tone[at] * (1.0 - t) + ag_local_tone[at + 1u] * t;
}

/// `Whites::at`: Whites `s` (0 to 1) on `color` (linear sRGB, taken to ProPhoto
/// and back), RGBTone: the darkest and brightest channel take the share of their
/// room to the white, the middle one keeps its place between them. One exit, no
/// branch around a read (WARP, engine README).
fn rm_whites(color: vec3<f32>, s: f32) -> vec3<f32> {
    let pro = AG_SRGB_TO_PROPHOTO * color;
    let fs = clamp(s * 8.0, 0.0, 8.0);
    let r = min(u32(fs), 7u);
    let ts = fs - f32(r);
    let ends = vec2<f32>(min(pro.x, min(pro.y, pro.z)), max(pro.x, max(pro.y, pro.z)));
    let fy = clamp(
        (log2(max(ends, vec2<f32>(1e-30))) - AG_WH_FIRST) / AG_WH_STEP,
        vec2<f32>(0.0),
        vec2<f32>(f32(AG_WH_SAMPLES - 1u)),
    );
    let k = min(vec2<u32>(fy), vec2<u32>(AG_WH_SAMPLES - 2u));
    let ty = fy - vec2<f32>(k);
    let lo = vec2<f32>(rm_whites_sample(r, k.x, ty.x), rm_whites_sample(r, k.y, ty.y));
    let hi = vec2<f32>(rm_whites_sample(r + 1u, k.x, ty.x), rm_whites_sample(r + 1u, k.y, ty.y));
    let white = ag_local_tone[AG_WH_AT + 1u];
    let added = max(vec2<f32>(white) - ends, vec2<f32>(0.0)) * (lo * (1.0 - ts) + hi * ts);
    let span = ends.y - ends.x;
    let t = select(vec3<f32>(1.0), (pro - vec3<f32>(ends.x)) / max(span, 1e-30), span > 1e-12);
    return AG_PROPHOTO_TO_SRGB * (pro + vec3<f32>(added.x) + vec3<f32>(added.y - added.x) * t);
}

// ============================================================================
// THE COLOUR ANCHOR
//
// After their colour controls (Color Mixer, Hue, Saturation, Vibrance) and
// before their Color Grading: where Lightroom turns a photo black and white,
// so that grading tints the grey. The fourth call into shader.wgsl, taken
// 2026-10-20 for B&W, once their shader had joined the render path (DEC-36).
// ============================================================================

/// B&W's grid (mods/black_white.rs `gray_grid`): for each cell of the mix's
/// 36 hues x 6 saturations x 6 values, log2 of the grey's luminance over the
/// colour's. Written by gpu_processing.rs when a render asks for B&W.
@group(0) @binding(14) var<storage, read> ag_gray_grid: array<f32>;

// from RAWmakase crates/rawmakase-engine/src/develop/gpu/develop.wgsl @ a8c5d6d7
// (v0.4.0, MIT), `rem_euclid`.
fn rm_rem_euclid(a: f32, b: f32) -> f32 {
    return a - b * floor(a / b);
}

// from RAWmakase crates/rawmakase-engine/src/develop/gpu/develop.wgsl @ a8c5d6d7
// (v0.4.0, MIT): `mixer`, with only the value change its black & white grid
// holds, and `adjust`'s black & white step. The colour (linear sRGB) is placed
// in the grid by its hue, saturation and value in linear ProPhoto, and its
// luminance is scaled by the cell it falls in. Returns linear luminance.
// mods/black_white.rs `gray` is its CPU twin.
fn rm_gray(rgb_in: vec3<f32>) -> f32 {
    let rgb = max(rgb_in, vec3<f32>(0.0));
    let luminance = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let q = max(AG_SRGB_TO_PROPHOTO * rgb, vec3<f32>(0.0));
    let max_v = max(max(q.x, q.y), q.z);
    if (max_v <= 1.0e-6) {
        return luminance;
    }
    let d = max_v - min(min(q.x, q.y), q.z);
    var hue = 0.0;
    if (d >= 1.0e-9) {
        if (max_v == q.x) {
            hue = rm_rem_euclid((q.y - q.z) / d, 6.0) / 6.0;
        } else if (max_v == q.y) {
            hue = ((q.z - q.x) / d + 2.0) / 6.0;
        } else {
            hue = ((q.x - q.y) / d + 4.0) / 6.0;
        }
    }
    let fh = rm_rem_euclid(hue, 1.0) * 36.0 - 0.5;
    let fs = clamp(sqrt(clamp(d / max_v, 0.0, 1.0)) * 6.0 - 0.5, 0.0, 5.0);
    let fv = clamp(pow(clamp(max_v, 0.0, 1.0), 0.45) * 6.0 - 0.5, 0.0, 5.0);
    let h0 = floor(fh);
    let th = fh - h0;
    let ts = fract(fs);
    let tv = fract(fv);
    let s0 = u32(fs);
    let v0 = u32(fv);
    let s1 = min(s0 + 1u, 5u);
    let v1 = min(v0 + 1u, 5u);
    var dv = 0.0;
    for (var dh = 0; dh < 2; dh++) {
        let hi = u32(rm_rem_euclid(h0 + f32(dh), 36.0));
        let wh = select(1.0 - th, th, dh == 1);
        for (var k = 0u; k < 2u; k++) {
            let si = select(s0, s1, k == 1u);
            let ws = select(1.0 - ts, ts, k == 1u);
            for (var m = 0u; m < 2u; m++) {
                let vi = select(v0, v1, m == 1u);
                let wv = select(1.0 - tv, tv, m == 1u);
                dv += ag_gray_grid[(hi * 6u + si) * 6u + vi] * (wh * ws * wv);
            }
        }
    }
    return max(luminance * exp2(dv), 0.0);
}

/// Colour stage: everything Argentum does between their colour controls and
/// their Color Grading. B&W (mods/black_white.rs) turns the photo grey; the
/// renderer has already left the colour controls out while it is on.
fn ag_stage_color(color: vec3<f32>) -> vec3<f32> {
    if (adjustments.global.ag_black_white.enabled == 0u) {
        return color;
    }
    return vec3<f32>(rm_gray(color));
}


// ============================================================================
// THE TONE ANCHOR
//
// Their tone mapper runs first, untouched, then this. For a RAW with a RAW tone
// rendering chosen (mods/raw_tone.rs) ours replaces its result; for anything
// else theirs passes straight through.
//
// The third call into shader.wgsl, taken 2026-10-17 by a recorded decision
// (DEC-27).
// Until then the RAW tone rendering lived as two blocks inside their main(),
// a condition on their tone-mapper chain and a per-channel curve after it, and
// DNG Standard needs more than a per-channel curve can give. The blocks came
// out; their chain is theirs again, line for line.
//
//   mode 1 Base Curve, 2 Auto-Matched   sRGB, then the curve on each channel
//   mode 3 DNG Standard                 the curve applied as Adobe applies it
//   mode 4 Linear                       the same, its curve the exposure offset alone
//   mode 5 Camera Look                  DNG Standard with a look fitted to the camera's JPEG,
//                                       or a Fuji-ish film look (mods/fuji_ish.rs)
//
// Their struct carries the mode and the photo's 16 points; this reads them
// from `adjustments` directly, so the call line in their file never has to
// change when a mode is added.
//
// `judging`: the judged pass (mods/judge.rs), which takes `linear` in ProPhoto
// and ends in Melissa RGB.
// ============================================================================

fn ag_stage_tone(theirs: vec3<f32>, linear: vec3<f32>, judging: bool) -> vec3<f32> {
    let mode = adjustments.global.raw_tone_mode;
    let count = adjustments.global.raw_tone_curve_count;
    if (adjustments.global.is_raw_image != 1u || mode == 0u || count < 2u) {
        return theirs;
    }
    if (mode == 3u || mode == 4u || mode == 5u) {
        return ag_dng_standard_hand(linear, count, mode == 5u, judging);
    }
    let encoded = linear_to_srgb(ag_judged_linear(linear, judging));
    return vec3<f32>(
        apply_curve(encoded.r, CURVE_SRC_RAW_TONE, 0u, count),
        apply_curve(encoded.g, CURVE_SRC_RAW_TONE, 0u, count),
        apply_curve(encoded.b, CURVE_SRC_RAW_TONE, 0u, count),
    );
}

// Linear sRGB (D65) and linear ProPhoto RGB (ROMM, D50), Bradford-adapted:
// sRGB -> XYZ -> D65 to D50 -> ProPhoto, with Lindbloom's matrices. Each row
// sums to one, so white stays white. Built column by column, as WGSL does.
const AG_SRGB_TO_PROPHOTO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);
const AG_PROPHOTO_TO_SRGB = mat3x3<f32>(
    vec3<f32>(2.0340764, -0.2288134, -0.0085698),
    vec3<f32>(-0.7273343, 1.2317302, -0.1532866),
    vec3<f32>(-0.3067417, -0.0029169, 1.1618564),
);

fn ag_srgb_encode(v: f32) -> f32 {
    let c = clamp(v, 0.0, 1.0);
    return select(1.055 * pow(c, 1.0 / 2.4) - 0.055, c * 12.92, c <= 0.0031308);
}

fn ag_srgb_decode(e: f32) -> f32 {
    return select(pow((e + 0.055) / 1.055, 2.4), e / 12.92, e <= 0.04045);
}

/// One channel through the photo's curve, linear light in and out. The points
/// are on sRGB-encoded values, as every RAW tone curve is stored.
fn ag_dng_tone(v: f32, count: u32) -> f32 {
    return ag_srgb_decode(apply_curve(ag_srgb_encode(v), CURVE_SRC_RAW_TONE, 0u, count));
}

// from RawTherapee rtengine/curves.h @ 46b92d8e, AdobeToneCurve::Apply and
// AdobeToneCurve::RGBTone - their port of the DNG SDK's RefBaselineRGBTone.
//
// The largest and smallest channel go through the curve; the middle one keeps
// its place between them. RawTherapee writes out the six orderings; one line
// does all of them, because c - lo, scaled by how much the span grew, sends the
// largest to its toned value, the smallest to its own, and the middle where
// RGBTone puts it. Equal channels are a grey and take the curve directly.
fn rt_rgb_tone(c: vec3<f32>, count: u32) -> vec3<f32> {
    let hi = max(c.r, max(c.g, c.b));
    let lo = min(c.r, min(c.g, c.b));
    let hi_toned = ag_dng_tone(hi, count);
    if (hi - lo <= 1.0e-6) {
        return vec3<f32>(hi_toned);
    }
    let lo_toned = ag_dng_tone(lo, count);
    return vec3<f32>(lo_toned) + (c - vec3<f32>(lo)) * ((hi_toned - lo_toned) / (hi - lo));
}

/// The picture in linear ProPhoto, each channel capped at the sensor's white:
/// where DNG Standard's curve starts, and what makes a blown highlight white
/// whatever colour the decode left in it. A film look starts here too.
fn ag_prophoto_to_white(linear: vec3<f32>) -> vec3<f32> {
    return clamp(AG_SRGB_TO_PROPHOTO * linear, vec3<f32>(0.0), vec3<f32>(1.0));
}

/// DNG Standard (mods/dng_standard.rs): the curve applied in linear ProPhoto,
/// as Adobe and RawTherapee apply a profile's tone curve, then back to sRGB.
/// Colours beyond sRGB are clipped channel by channel by linear_to_srgb.
///
/// With `look`, Camera Look (mods/camera_look.rs): the look's gains before the
/// cap, its table before the curve and its own curve after. One path for both,
/// because WARP, the DirectX 12 software adapter, returned a blank image for
/// every render when the main shader carried a second copy of this one.
/// Without `look` the gains are exactly one and nothing else runs, so DNG
/// Standard is unchanged.
///
/// `judging` (mods/judge.rs): the toned ProPhoto in Melissa RGB, never clipped by sRGB.
fn ag_dng_standard_hand(linear: vec3<f32>, count: u32, look: bool, judging: bool) -> vec3<f32> {
    var gains = vec3<f32>(1.0);
    if (look) {
        gains = vec3<f32>(
            ag_camera_look[AG_LOOK_GAINS_AT],
            ag_camera_look[AG_LOOK_GAINS_AT + 1u],
            ag_camera_look[AG_LOOK_GAINS_AT + 2u],
        );
    }
    var pro = clamp((AG_SRGB_TO_PROPHOTO * linear) * gains, vec3<f32>(0.0), vec3<f32>(1.0));
    if (look) {
        pro = clamp(rm_look_table(pro), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    var toned = rt_rgb_tone(pro, count);
    if (look) {
        toned = rm_look_curve(toned);
    }
    if (judging) {
        return ag_melissa(toned);
    }
    return linear_to_srgb(AG_PROPHOTO_TO_SRGB * toned);
}

// ============================================================================
// CAMERA LOOK: mode 5 of the tone anchor (mods/camera_look.rs)
//
// A look fitted to the photo's embedded JPEG over DNG Standard: gains on
// grey, an HSV table, DNG Standard's curve, then the look's own curve. The
// engine's rm_camera_look/look.rs `Look::render` is its CPU twin, which the
// fit is solved against.
//
// from RAWmakase crates/rawmakase-model/src/camera_profiles/mod.rs @ 78069aa3
// (v0.7.1, MIT): `Table::apply` and `Table::lookup` (the DNG SDK's HSV table,
// value sRGB-encoded; RawTherapee's rtengine/dcp.cc `hsdApply` @ ca9234b1 is
// the same lookup), and enhanced.rs `apply_curve`. Each channel is a scalar
// of its own, as rm_grade_channel's comment explains for DirectX 12.
// ============================================================================

/// Which look a render uses, as `camera_look::Params` lays it out (16 bytes).
/// This shader never reads it: gpu_processing.rs fills `ag_camera_look` from it.
struct AgCameraLook {
    look: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

/// The look as `Look::to_gpu` lays it out: 72 x 8 x 8 nodes of (hue shift in
/// degrees, saturation scale, value scale), value outermost, then hue, then
/// saturation; the curve's 4097 samples; the three gains; 1 when the look has
/// red, green and blue curves (a Fuji-ish film look, mods/fuji_ish.rs), and
/// their 4097 samples each. Written when a render asks for a look.
@group(0) @binding(19) var<storage, read> ag_camera_look: array<f32>;

const AG_LOOK_HUES = 72u;
const AG_LOOK_SATS = 8u;
const AG_LOOK_VALS = 8u;
const AG_LOOK_CURVE_AT = 13824u;   // 72 * 8 * 8 nodes of three
const AG_LOOK_CURVE_STEPS = 4096u;
const AG_LOOK_GAINS_AT = 17921u;   // the curve's 4097 samples after it
const AG_LOOK_CHANNELS_AT = 17924u; // after the three gains: 1 when the channel curves follow

/// The table's three channels at node (`h`, `s`, `v`).
fn rm_look_node(h: u32, s: u32, v: u32) -> vec3<f32> {
    let i = ((v * AG_LOOK_HUES + h) * AG_LOOK_SATS + s) * 3u;
    return vec3<f32>(ag_camera_look[i], ag_camera_look[i + 1u], ag_camera_look[i + 2u]);
}

/// `Table::lookup`: trilinear between the eight nodes around hue `fh`,
/// saturation `fs` and value `fv`, in node units, for all three channels.
///
/// Changed from theirs: their three nested loops over the corners, run once
/// per channel, are one pass written out in the same order. WARP, the
/// DirectX 12 software adapter Windows falls back to, returned a blank image
/// for every render with the looped version in the main shader, even when
/// Camera Look was off.
fn rm_look_lookup(fh: f32, fs: f32, fv: f32) -> vec3<f32> {
    let h0 = u32(floor(fh));
    let s0 = u32(floor(fs));
    let v0 = u32(floor(fv));
    let th = fh - f32(h0);
    let ts = fs - f32(s0);
    let tv = fv - f32(v0);
    let ha = h0 % AG_LOOK_HUES;
    let hb = (h0 + 1u) % AG_LOOK_HUES;
    let sa = min(s0, AG_LOOK_SATS - 1u);
    let sb = min(s0 + 1u, AG_LOOK_SATS - 1u);
    let va = min(v0, AG_LOOK_VALS - 1u);
    let vb = min(v0 + 1u, AG_LOOK_VALS - 1u);
    var out = vec3<f32>(0.0);
    out += rm_look_node(ha, sa, va) * ((1.0 - th) * (1.0 - ts) * (1.0 - tv));
    out += rm_look_node(hb, sa, va) * (th * (1.0 - ts) * (1.0 - tv));
    out += rm_look_node(ha, sb, va) * ((1.0 - th) * ts * (1.0 - tv));
    out += rm_look_node(hb, sb, va) * (th * ts * (1.0 - tv));
    out += rm_look_node(ha, sa, vb) * ((1.0 - th) * (1.0 - ts) * tv);
    out += rm_look_node(hb, sa, vb) * (th * (1.0 - ts) * tv);
    out += rm_look_node(ha, sb, vb) * ((1.0 - th) * ts * tv);
    out += rm_look_node(hb, sb, vb) * (th * ts * tv);
    return out;
}

/// `Table::apply`: linear ProPhoto (0 to 1) through the table.
fn rm_look_table(rgb: vec3<f32>) -> vec3<f32> {
    let max_v = max(max(rgb.r, rgb.g), rgb.b);
    let min_v = max(min(min(rgb.r, rgb.g), rgb.b), 0.0);
    let d = max_v - min_v;
    var hue = 0.0;
    if (d >= 1.0e-9) {
        if (max_v == rgb.r) {
            hue = rm_rem_euclid((rgb.g - rgb.b) / d, 6.0) / 6.0;
        } else if (max_v == rgb.g) {
            hue = ((rgb.b - rgb.r) / d + 2.0) / 6.0;
        } else {
            hue = ((rgb.r - rgb.g) / d + 4.0) / 6.0;
        }
    }
    let sat = select(0.0, d / max_v, max_v > 0.0);
    let encoded = ag_srgb_encode(max_v);
    let fh = rm_rem_euclid(hue, 1.0) * f32(AG_LOOK_HUES);
    let fs = clamp(sat, 0.0, 1.0) * f32(AG_LOOK_SATS - 1u);
    let fv = clamp(encoded, 0.0, 1.0) * f32(AG_LOOK_VALS - 1u);
    let shift = rm_look_lookup(fh, fs, fv);
    let h = rm_rem_euclid(hue + shift.x / 360.0, 1.0) * 6.0;
    let s = clamp(sat * shift.y, 0.0, 1.0);
    let v = ag_srgb_decode(encoded * shift.z);
    let c = v * s;
    let x = c * (1.0 - abs(rm_rem_euclid(h, 2.0) - 1.0));
    let m = v - c;
    let sextant = u32(h);
    var out = vec3<f32>(c, 0.0, x);
    if (sextant == 0u) {
        out = vec3<f32>(c, x, 0.0);
    } else if (sextant == 1u) {
        out = vec3<f32>(x, c, 0.0);
    } else if (sextant == 2u) {
        out = vec3<f32>(0.0, c, x);
    } else if (sextant == 3u) {
        out = vec3<f32>(0.0, x, c);
    } else if (sextant == 4u) {
        out = vec3<f32>(x, 0.0, c);
    }
    return out + vec3<f32>(m);
}

/// The look's curve at encoded `e`, linearly between its samples.
fn rm_look_curve_at(e: f32) -> f32 {
    let p = clamp(e, 0.0, 1.0) * f32(AG_LOOK_CURVE_STEPS);
    let i = min(u32(p), AG_LOOK_CURVE_STEPS - 1u);
    let a = ag_camera_look[AG_LOOK_CURVE_AT + i];
    let b = ag_camera_look[AG_LOOK_CURVE_AT + i + 1u];
    return a + (b - a) * (p - f32(i));
}

/// Channel curve `c` (0 red, 1 green, 2 blue) at encoded `e`, as
/// `rm_look_curve_at` reads the look's own.
fn rm_look_channel_at(c: u32, e: f32) -> f32 {
    let p = clamp(e, 0.0, 1.0) * f32(AG_LOOK_CURVE_STEPS);
    let i = min(u32(p), AG_LOOK_CURVE_STEPS - 1u);
    let at = AG_LOOK_CHANNELS_AT + 1u + c * (AG_LOOK_CURVE_STEPS + 1u) + i;
    let a = ag_camera_look[at];
    let b = ag_camera_look[at + 1u];
    return a + (b - a) * (p - f32(i));
}

/// enhanced.rs `apply_curve`: the curve on the darkest and brightest
/// sRGB-encoded channels, the middle one kept in its place between them;
/// then a look's red, green and blue curves, if it has them, each on its own
/// channel (RAWmakase v0.10.0 `Enhanced::channels`).
fn rm_look_curve(rgb: vec3<f32>) -> vec3<f32> {
    let e = vec3<f32>(ag_srgb_encode(rgb.r), ag_srgb_encode(rgb.g), ag_srgb_encode(rgb.b));
    let lo = min(e.r, min(e.g, e.b));
    let hi = max(e.r, max(e.g, e.b));
    let a = rm_look_curve_at(lo);
    let b = rm_look_curve_at(hi);
    var out = vec3<f32>(a);
    if (hi - lo > 1.0e-8) {
        out = vec3<f32>(a) + (e - vec3<f32>(lo)) * ((b - a) / (hi - lo));
    }
    if (ag_camera_look[AG_LOOK_CHANNELS_AT] > 0.5) {
        out = vec3<f32>(rm_look_channel_at(0u, out.r), rm_look_channel_at(1u, out.g), rm_look_channel_at(2u, out.b));
    }
    return vec3<f32>(ag_srgb_decode(out.r), ag_srgb_decode(out.g), ag_srgb_decode(out.b));
}


// ============================================================================
// THE FILM LOOK INPUT
//
// A film look that comes with the app is a spektrafilm LUT, made for V-Log
// over V-Gamut primaries (mods/film_lut.rs). Their scene-referred LUT path
// encodes the scene-linear picture with the V-Log curve; this hands it the
// picture in V-Gamut first, and a RAW at the camera's exposure offset, as its
// rendering would have shown it. An edit that put a film look on before this
// carries no mark, and is handed the working RGB, as it was.
// ============================================================================

// Linear sRGB (D65) to linear V-Gamut (D65), through XYZ, from V-Gamut's
// primaries in Panasonic's V-Log/V-Gamut Reference Manual (2014). Each row
// sums to one, so white stays white. Built column by column, as WGSL does;
// mods/film_lut.rs checks it against the primaries.
const AG_SRGB_TO_V_GAMUT = mat3x3<f32>(
    vec3<f32>(0.5851961, 0.0785886, 0.0227942),
    vec3<f32>(0.3226416, 0.8196271, 0.1142170),
    vec3<f32>(0.0921622, 0.1017843, 0.8629887),
);

/// Blown highlights reach the film as DNG Standard shows them: capped at the
/// sensor's white (`ag_prophoto_to_white`), so a clipped area the decode
/// could not settle to neutral (highlights::settle_blown) prints white, not
/// in the magenta white balance left in it. Then the camera's offset, then
/// V-Gamut.
fn ag_film_lut_input(linear: vec3<f32>) -> vec3<f32> {
    if (adjustments.global.ag_film_lut_input == 0u) {
        return linear;
    }
    let at_white = AG_PROPHOTO_TO_SRGB * ag_prophoto_to_white(linear);
    return AG_SRGB_TO_V_GAMUT * (at_white * exp2(adjustments.global.ag_film_lut_ev));
}

/// Where a look takes the picture in, for the white and black point views
/// (`ag_point_view`), sRGB-encoded so the views' limits mean the same here as
/// on screen. A channel at 1 is detail no setting of the look brings back; one
/// at 0 is black before the look lifts it to its own darkest.
///
/// - A LUT after the Curves - every LUT imported into Looks - is handed the
///   display picture, `display`, and loses what lies outside 0 to 1.
/// - A film look that comes with the app, fed its declared input, is handed
///   `scene_linear` capped at white in ProPhoto (`ag_prophoto_to_white`). The
///   camera's offset is left out: it is applied after the cap, into V-Log,
///   which keeps what it lifts.
///
/// Mid grey, which no limit catches, with no look, with one at 0%, or for a
/// film look put on before the mark, which is handed the working RGB uncapped.
fn ag_look_entry(scene_linear: vec3<f32>, display: vec3<f32>) -> vec3<f32> {
    if (adjustments.global.has_lut != 1u || adjustments.global.lut_intensity <= 0.0) {
        return vec3<f32>(0.5);
    }
    if (adjustments.global.lut_is_scene_referred == 0u) {
        return display;
    }
    if (adjustments.global.ag_film_lut_input == 0u) {
        return vec3<f32>(0.5);
    }
    let prophoto = AG_SRGB_TO_PROPHOTO * scene_linear;
    return vec3<f32>(ag_srgb_encode(prophoto.r), ag_srgb_encode(prophoto.g), ag_srgb_encode(prophoto.b));
}

// ============================================================================
// THE GRADING ANCHOR
//
// Lightroom's colour grading (mods/color_grade.rs): after the tone curve, the
// Curves panel and a LUT, where Camera Raw grades, on display-referred linear
// sRGB. Blocks not marked as Lightroom's keep RapidRAW's grading, earlier in
// their main(); for a marked block Rust has taken the settings out of their
// uniforms, so theirs adds nothing.
// ============================================================================

/// Which blocks are Lightroom's, as `color_grade::Params` lays them out.
struct AgGrade {
    global: u32,  // 1 when the photo's own block is
    masks: u32,   // bit i: mask i's
    _pad0: u32,
    _pad1: u32,
}

/// The marked blocks' curves (mods/color_grade.rs `move_to_curves`): a slot
/// per block, the photo's then each mask's, of 64 gains for each channel of
/// linear ProPhoto RGB, sample by sample. Written when a render has a
/// Lightroom block.
@group(0) @binding(15) var<storage, read> ag_grade_curves: array<f32>;

/// Gains per channel in each slot of `ag_grade_curves`.
const RM_GRADE_BINS = 64u;

// from RAWmakase crates/rawmakase-engine/src/develop/gpu/develop.wgsl @ 5a2414b4
// (v0.4.1, MIT), `grade`, with its curves in slot `slot`. Each channel of
// linear ProPhoto RGB is scaled by its gain at its own value, sampled at
// x^(1/2.2). The engine's rm_color_grade.rs `apply` is its CPU twin.
//
// Changed from theirs: their loop over the channels wrote `out[c]`, and FXC,
// the HLSL compiler DirectX 12 uses, cannot write a vector through an index
// known only when it runs. It unrolled that loop and then could not unroll
// the per-mask loop in ag_stage_grade, so the shader failed to build on
// DirectX 12. Here each channel is a call and the vector is built from the
// three; the arithmetic and its order are theirs.
fn rm_grade_channel(v: f32, c: u32, base: u32) -> f32 {
    let f = pow(clamp(v, 0.0, 1.0), 1.0 / 2.2) * f32(RM_GRADE_BINS - 1u);
    let i = min(u32(f), RM_GRADE_BINS - 2u);
    let t = f - f32(i);
    let g = ag_grade_curves[base + i * 3u + c] * (1.0 - t)
        + ag_grade_curves[base + (i + 1u) * 3u + c] * t;
    return v * g;
}

fn rm_grade(rgb: vec3<f32>, slot: u32) -> vec3<f32> {
    let base = slot * RM_GRADE_BINS * 3u;
    let q = AG_SRGB_TO_PROPHOTO * rgb;
    return AG_PROPHOTO_TO_SRGB * vec3<f32>(
        rm_grade_channel(q.x, 0u, base),
        rm_grade_channel(q.y, 1u, base),
        rm_grade_channel(q.z, 2u, base),
    );
}

// ============================================================================
// A PROVIDER LOOK'S GRAIN - ours (mods/look_grain.rs)
//
// Three layers of normal noise on a lattice tied to the frame, smoothed with
// [1, 7, 1] / sqrt(51), enlarged with bicubic and scaled to measure 1 at the
// lattice's size; the map, indexed by the colour right after the LUT, says how
// much of each layer each channel gets. The smoothed lattice is made once for a
// photo's seed and size (shaders/look_grain.wgsl), so every render of a photo
// has the same grain and a render reads 16 of its nodes a pixel.
// ============================================================================

/// As `look_grain::Params` lays it out, 48 bytes.
struct AgLookGrain {
    on: u32,
    seed: u32,
    amount: f32,
    norm: f32,
    frame_x: f32,
    frame_y: f32,
    cells_x: f32,
    cells_y: f32,
    map: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

/// Both cubes of the map, cube 2 (e, f, g) above cube 1 (a, b, d) in depth,
/// in output units per unit of noise.
@group(0) @binding(16) var ag_grain_map: texture_3d<f32>;
@group(0) @binding(17) var ag_grain_sampler: sampler;
/// The smoothed lattice, layers A, B and C; texel (0, 0) is node (-2, -2).
@group(0) @binding(18) var ag_grain_lattice: texture_2d<f32>;

/// `look_grain::bicubic`: OpenCV's (A = -0.75), the weights of the nodes at
/// -1, 0, 1 and 2 for `t` past a node.
fn ag_grain_bicubic(t: f32) -> array<f32, 4> {
    let a = -0.75;
    let n0 = t + 1.0;
    let n1 = t;
    let n2 = 1.0 - t;
    let c0 = ((a * n0 - 5.0 * a) * n0 + 8.0 * a) * n0 - 4.0 * a;
    let c1 = ((a + 2.0) * n1 - (a + 3.0)) * n1 * n1 + 1.0;
    let c2 = ((a + 2.0) * n2 - (a + 3.0)) * n2 * n2 + 1.0;
    return array<f32, 4>(c0, c1, c2, 1.0 - c0 - c1 - c2);
}

/// Layers A, B and C at pixel `coord` of the frame, each measuring 1.
fn ag_grain_noise(coord: vec2<u32>, g: AgLookGrain) -> vec3<f32> {
    let cells = vec2<f32>(g.cells_x, g.cells_y);
    let at = (vec2<f32>(coord) + 0.5) * cells / vec2<f32>(g.frame_x, g.frame_y) - 0.5;
    let node = floor(at);
    var wx = ag_grain_bicubic(at.x - node.x);
    var wy = ag_grain_bicubic(at.y - node.y);
    // Node floor(at) - 1 is texel floor(at) + 1.
    let first = vec2<i32>(node) + 1;
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 4; j = j + 1) {
        var row = vec3<f32>(0.0);
        for (var i = 0; i < 4; i = i + 1) {
            row += wx[i] * textureLoad(ag_grain_lattice, first + vec2<i32>(i, j), 0).rgb;
        }
        sum += wy[j] * row;
    }
    return sum * g.norm;
}

/// The grain over `srgb`, the colour right after the LUT, then a clip:
/// R += k a A, G += k (b A + d B), B += k (e A + f B + g C).
fn ag_look_grain(srgb: vec3<f32>, coord: vec2<u32>) -> vec3<f32> {
    let g = adjustments.global.ag_look_grain;
    if (g.on == 0u) {
        return srgb;
    }
    let n = ag_grain_noise(coord, g);
    // Texel centres of each 64-step cube, so cube 1 and cube 2 never blend.
    let at = (clamp(srgb, vec3<f32>(0.0), vec3<f32>(1.0)) * 63.0 + 0.5) / vec3<f32>(64.0, 64.0, 128.0);
    let abd = textureSampleLevel(ag_grain_map, ag_grain_sampler, at, 0.0).rgb;
    let efg = textureSampleLevel(ag_grain_map, ag_grain_sampler, at + vec3<f32>(0.0, 0.0, 0.5), 0.0).rgb;
    let grain = vec3<f32>(abd.x * n.x, abd.y * n.x + abd.z * n.y, efg.x * n.x + efg.y * n.y + efg.z * n.z);
    return clamp(srgb + g.amount * grain, vec3<f32>(0.0), vec3<f32>(1.0));
}

/// Grading stage: `color` is display-encoded, as the Curves panel and a LUT
/// leave it. A provider look's grain goes on first, right after its LUT. Then
/// the photo's block grades it, and each marked mask's block is mixed in by
/// the mask's influence, as their grading does.
fn ag_stage_grade(color: vec3<f32>, coord: vec2<u32>) -> vec3<f32> {
    let srgb = ag_look_grain(color, coord);
    let marked = adjustments.global.ag_grade;
    if (marked.global == 0u && marked.masks == 0u) {
        return srgb;
    }
    var linear = srgb_to_linear(srgb);
    if (marked.global != 0u) {
        linear = rm_grade(linear, 0u);
    }
    for (var i = 0u; AG_MASKS && i < adjustments.mask_count; i = i + 1u) {
        if (((marked.masks >> i) & 1u) == 0u) {
            continue;
        }
        let influence = get_mask_influence(i, coord);
        if (influence > 0.001) {
            linear = mix(linear, rm_grade(linear, i + 1u), influence);
        }
    }
    return linear_to_srgb_extended(linear);
}


/// Where every clipping view draws the line, on values in the sRGB curve (the
/// judged picture's Melissa RGB, mods/judge.rs): above `AG_CLIP_HIGH` a channel
/// is blown, below `AG_CLIP_LOW` it is crushed.
const AG_CLIP_HIGH: f32 = 0.998;
const AG_CLIP_LOW: f32 = 0.002;

/// The clipping view, in whichever mode the button has been cycled to.
///
/// Red is a blown highlight and blue is a crushed shadow, in every mode. What
/// changes is which channels are being asked: mode 1 looks at all three, and
/// modes 2, 3 and 4 look at red, green and blue on their own.
///
/// That matters because a highlight where only green has gone still holds two
/// channels of real data, and one where all three have gone holds nothing.
/// Stepping through the channels is how you tell those apart.
///
/// `seen` is what is judged: the picture in Melissa RGB, so a saturated colour
/// the screen's sRGB clips is not marked (mods/judge.rs). The channels are
/// ProPhoto's, as Lightroom's are. `color` shows where nothing is marked.
fn ag_clipping_view(color: vec3<f32>, seen: vec3<f32>, mode: u32) -> vec3<f32> {
    if (mode == 0u) {
        return color;
    }

    let high = AG_CLIP_HIGH;
    let low = AG_CLIP_LOW;

    var v = 0.0;
    var check_all = false;
    if (mode == 1u) {
        check_all = true;
    } else if (mode == 2u) {
        v = seen.r;
    } else if (mode == 3u) {
        v = seen.g;
    } else {
        v = seen.b;
    }

    var over = v > high;
    var under = v < low;
    if (check_all) {
        over = seen.r > high || seen.g > high || seen.b > high;
        under = seen.r < low || seen.g < low || seen.b < low;
    }

    if (over) {
        return vec3<f32>(1.0, 0.0, 0.0);
    }
    if (under) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    return color;
}

/// Setting a white point (mode 5) or a black point (mode 6), held with Ctrl
/// while dragging a tone slider (thresholdSliders.ts). Everything that
/// is not at the limit goes away, so the only thing on screen is what you are
/// about to lose — which is the whole reason to look.
///
/// A channel is at the limit in the picture as judged (`color`, Melissa RGB:
/// mods/judge.rs), or where a look takes the picture in (`entry`, from `ag_look_entry`; mid grey without one). A faded
/// look never prints black or white — one prints black as 17% grey — so
/// judged on screen alone these views showed nothing at any setting.
/// Lightroom's shows nothing there too; this shows what the photo loses
/// before the look does. The screen is still asked as well, so a curve after
/// the look that crushes black still shows.
///
/// The colour is which channels went, because on the way to a white point
/// the channels do not arrive together: red first on warm light, blue first
/// on cold. Seeing one channel go is the signal to stop. Where it is a
/// built-in film look's input that went, the channels are ProPhoto's: near
/// enough to say which went first.
fn ag_point_view(color: vec3<f32>, entry: vec3<f32>, mode: u32) -> vec3<f32> {
    if (mode == 5u) {
        let over = (color > vec3<f32>(AG_CLIP_HIGH)) | (entry > vec3<f32>(AG_CLIP_HIGH));
        return select(vec3<f32>(0.0), vec3<f32>(1.0), over);
    }
    // On white, a crushed channel is *taken away* rather than added.
    //
    // The first version added them, the same way the white point view does
    // on black — so a pixel with all three channels crushed came out white,
    // on a white background, and setting a black point showed nothing at
    // all. Removing them means all three gone is black, which is the thing
    // you are looking for, and one gone is its complement: lose red and the
    // pixel goes cyan.
    let under = (color < vec3<f32>(AG_CLIP_LOW)) | (entry < vec3<f32>(AG_CLIP_LOW));
    return select(vec3<f32>(1.0), vec3<f32>(0.0), under);
}


/// Display-referred stage: everything Argentum does after tone mapping.
///
/// It was empty, held open for the first tool that needed to run here so that
/// tool would cost nothing upstream. The clipping view is that tool, and the
/// one line in their file is the whole of what it cost. The next one costs
/// nothing.
///
/// `mode` is their `show_clipping` uniform, which was already a `u32` holding
/// nothing but 0 and 1 — see mods/clipping.rs.
///
/// Modes 7, 8 and 9 are the sharpening masks: capture's, the manual
/// sharpen's and a photo mask's own. The input stage has already written the
/// mask into this render's input in place of the photo, so it is read back
/// here, at this pixel, exactly as written: every adjustment in between has
/// been run on it and is thrown away, because a mask that went through the
/// tone curve would no longer say how strongly each pixel is sharpened.
///
/// `scene_linear` and `lut_input` are what a film look that comes with the
/// app and a LUT after the Curves are handed, for the white and black point
/// views (`ag_point_view`); read only in those modes, so no other render pays.
///
/// `judged` is the picture in Melissa RGB, which every clipping view judges
/// when the render judges it (mods/judge.rs); one that does not judges `color`.
fn ag_stage_display(color: vec3<f32>, mode: u32, coord: vec2<u32>, scene_linear: vec3<f32>, lut_input: vec3<f32>, judged: vec3<f32>) -> vec3<f32> {
    if (mode == 7u || mode == 8u || mode == 9u) {
        return textureLoad(input_texture, coord, 0).rgb;
    }
    let seen = select(color, judged, adjustments.global.ag_judge.on != 0u);
    if (mode == 5u || mode == 6u) {
        return ag_point_view(seen, ag_look_entry(scene_linear, lut_input), mode);
    }
    return ag_clipping_view(color, seen, mode);
}


// ============================================================================
// THE JUDGED PICTURE: Melissa RGB for the clipping views and the histogram
// (mods/judge.rs)
//
// RAWmakase 9964cc43 (v0.13.0, #1526 and #1527, MIT):
// crates/rawmakase-engine/src/develop/gpu/present.wgsl `melissa`, `luminance`
// and `count`. Lightroom judges in Melissa RGB: ProPhoto's primaries with the
// sRGB curve. Main's display chain runs a second time when `on`, on the same
// scene-linear picture in ProPhoto; these are where a step takes it and hands
// it on.
// ============================================================================

/// What a render judges, as `judge::Params` lays it out (32 bytes).
struct AgJudge {
    on: u32,      // 1: the display chain runs a second time, in ProPhoto
    count: u32,   // 1: and counts the judged picture into ag_bins
    _pad0: u32,
    _pad1: u32,
    x0: u32,      // the tile's own pixels, in the tile: x0 <= x < x1, y0 <= y < y1
    y0: u32,
    x1: u32,
    y1: u32,
}

/// Red, green, blue and luminance, 256 bins each: `judge::Bins`.
@group(0) @binding(26) var<storage, read_write> ag_bins: array<atomic<u32>>;

/// Where the chain takes the scene-linear picture: as it is, or in the judged
/// pass in linear ProPhoto, unclamped, so the chain ends in Melissa RGB.
fn ag_judged_linear(linear: vec3<f32>, judging: bool) -> vec3<f32> {
    if (!judging) {
        return linear;
    }
    return AG_SRGB_TO_PROPHOTO * linear;
}

/// RAWmakase `color::melissa` for linear ProPhoto: each channel in the sRGB
/// curve, clipped on its own.
fn ag_melissa(prophoto: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(ag_srgb_encode(prophoto.r), ag_srgb_encode(prophoto.g), ag_srgb_encode(prophoto.b));
}

/// A step's result in the screen's sRGB (0 to 1, encoded), handed on: as it is,
/// or to the judged pass in Melissa RGB. For the steps that hold a space of their
/// own, AgX and a LUT, whose colours are inside sRGB already.
fn ag_judged_srgb(encoded: vec3<f32>, judging: bool) -> vec3<f32> {
    if (!judging) {
        return encoded;
    }
    let e = clamp(encoded, vec3<f32>(0.0), vec3<f32>(1.0));
    return ag_melissa(AG_SRGB_TO_PROPHOTO * vec3<f32>(ag_srgb_decode(e.r), ag_srgb_decode(e.g), ag_srgb_decode(e.b)));
}

/// RAWmakase present.wgsl `luminance` in ProPhoto: the Y row of ProPhoto RGB to XYZ,
/// at that file's precision. It differs from AG_DH_LW (haze) in the fifth
/// decimal on purpose: each follows its own RAWmakase source; see AG_DH_LW.
const AG_PROPHOTO_Y = vec3<f32>(0.28807113, 0.7118432, 0.000085654);

/// RAWmakase present.wgsl `count`: the judged pixel at `local` in the tile into
/// ag_bins, when the render counts and it is one of the tile's own pixels on an
/// even row and column of the photo (`absolute`). Bins by rounding, as the
/// frame's 8-bit values were binned.
fn ag_count_judged(local: vec2<u32>, absolute: vec2<u32>, judged: vec3<f32>) {
    let j = adjustments.global.ag_judge;
    if (j.count == 0u || ((absolute.x | absolute.y) & 1u) != 0u) {
        return;
    }
    if (local.x < j.x0 || local.y < j.y0 || local.x >= j.x1 || local.y >= j.y1) {
        return;
    }
    let v = clamp(judged, vec3<f32>(0.0), vec3<f32>(1.0));
    let bins = min(vec3<u32>(v * 255.0 + 0.5), vec3<u32>(255u));
    atomicAdd(&ag_bins[bins.r], 1u);
    atomicAdd(&ag_bins[256u + bins.g], 1u);
    atomicAdd(&ag_bins[512u + bins.b], 1u);
    atomicAdd(&ag_bins[768u + min(u32(dot(v, AG_PROPHOTO_Y) * 255.0 + 0.5), 255u)], 1u);
}
