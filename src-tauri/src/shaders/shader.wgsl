struct Point {
    x: f32,
    y: f32,
    _pad1: f32,
    _pad2: f32,
}

struct HslColor {
    hue: f32,
    saturation: f32,
    luminance: f32,
    _pad: f32,
}

struct ColorGradeSettings {
    hue: f32,
    saturation: f32,
    luminance: f32,
    _pad: f32,
}

struct ColorCalibrationSettings {
    shadows_tint: f32,
    red_hue: f32,
    red_saturation: f32,
    green_hue: f32,
    green_saturation: f32,
    blue_hue: f32,
    blue_saturation: f32,
    _pad1: f32,
}

struct GlobalAdjustments {
    exposure: f32,
    brightness: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
    saturation: f32,
    vibrance: f32,
    hue: f32,
    wb_log_gain_l: f32,
    wb_log_gain_m: f32,
    wb_log_gain_s: f32,
    centre_x: f32,
    centre_y: f32,

    sharpness: f32,
    luma_noise_reduction: f32,
    color_noise_reduction: f32,
    clarity: f32,
    dehaze: f32,
    structure: f32,
    centre: f32,
    vignette_amount: f32,
    vignette_midpoint: f32,
    vignette_roundness: f32,
    vignette_feather: f32,
    grain_amount: f32,
    grain_size: f32,
    grain_roughness: f32,

    chromatic_aberration_red_cyan: f32,
    chromatic_aberration_blue_yellow: f32,
    show_clipping: u32,
    is_raw_image: u32,
    ag_fringe_by_fraction: u32,

    has_lut: u32,
    lut_intensity: f32,
    tonemapper_mode: u32,
    lut_is_scene_referred: u32,
    vignette_center_x: f32,
    vignette_center_y: f32,
    _pad_lut5: f32,

    _pad_agx1: f32,
    _pad_agx2: f32,
    _pad_agx3: f32,
    agx_pipe_to_rendering_matrix: mat3x3<f32>,
    agx_rendering_to_pipe_matrix: mat3x3<f32>,
    wb_rgb_to_lms_matrix: mat3x3<f32>,
    wb_lms_to_rgb_matrix: mat3x3<f32>,

    _pad_cg1: f32,
    _pad_cg2: f32,
    _pad_cg3: f32,
    _pad_cg4: f32,
    color_grading_shadows: ColorGradeSettings,
    color_grading_midtones: ColorGradeSettings,
    color_grading_highlights: ColorGradeSettings,
    color_grading_global: ColorGradeSettings,
    color_grading_blending: f32,
    color_grading_balance: f32,
    _pad2: f32,
    _pad3: f32,

    color_calibration: ColorCalibrationSettings,

    hsl: array<HslColor, 8>,
    luma_curve: array<Point, 16>,
    red_curve: array<Point, 16>,
    green_curve: array<Point, 16>,
    blue_curve: array<Point, 16>,
    luma_curve_count: u32,
    red_curve_count: u32,
    green_curve_count: u32,
    blue_curve_count: u32,
    _pad_end1: f32,
    _pad_end2: f32,
    _pad_end3: f32,
    _pad_end4: f32,

    glow_amount: f32,
    halation_amount: f32,
    flare_amount: f32,
    sharpness_threshold: f32,
    ag_profile_row0: vec4<f32>,  // Argentum: camera profile, see modules.wgsl
    ag_profile_row1: vec4<f32>,
    ag_profile_row2: vec4<f32>,

    raw_tone_mode: u32,          // Argentum: 0 default, 1 base curve, 2 auto-matched, 3 DNG standard, 4 linear, 5 camera look
    raw_tone_curve_count: u32,
    ag_film_lut_input: u32,      // Argentum: 1 when a film look is fed what it declares, see modules.wgsl
    ag_film_lut_ev: f32,         // Argentum: the exposure it takes the picture at
    raw_tone_curve: array<Point, 16>,
    ag_sharpen: AgSharpen,       // Argentum: read before this shader runs, see modules.wgsl
    ag_grade: AgGrade,           // Argentum: Lightroom's colour grading, see modules.wgsl
    ag_black_white: AgBlackWhite, // Argentum: B&W, see modules.wgsl
    ag_look_grain: AgLookGrain,  // Argentum: a provider look's grain, see modules.wgsl
    ag_camera_look: AgCameraLook, // Argentum: read before this shader runs, see modules.wgsl
    ag_local_tone: AgLocalTone,  // Argentum: Shadows and Highlights by RAWmakase's rule, see modules.wgsl
    ag_judge: AgJudge,           // Argentum: the picture judged in Melissa RGB, see modules.wgsl
}

struct MaskAdjustments {
    exposure: f32,
    brightness: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
    saturation: f32,
    vibrance: f32,

    sharpness: f32,
    luma_noise_reduction: f32,
    color_noise_reduction: f32,
    clarity: f32,
    dehaze: f32,
    structure: f32,

    glow_amount: f32,
    halation_amount: f32,
    flare_amount: f32,
    sharpness_threshold: f32,

    hue: f32,
    wb_log_gain_l: f32,
    wb_log_gain_m: f32,
    wb_log_gain_s: f32,
    _pad_wb: f32,
    color_grading_shadows: ColorGradeSettings,
    color_grading_midtones: ColorGradeSettings,
    color_grading_highlights: ColorGradeSettings,
    color_grading_global: ColorGradeSettings,
    color_grading_blending: f32,
    color_grading_balance: f32,
    _pad5: f32,
    _pad6: f32,

    hsl: array<HslColor, 8>,
    luma_curve: array<Point, 16>,
    red_curve: array<Point, 16>,
    green_curve: array<Point, 16>,
    blue_curve: array<Point, 16>,
    luma_curve_count: u32,
    red_curve_count: u32,
    green_curve_count: u32,
    blue_curve_count: u32,
    _pad_end4: f32,
    _pad_end5: f32,
    _pad_end6: f32,
    _pad_end7: f32,
}

// The last of mask_adjustments' 32 slots (MAX_MASKS in image_processing.rs).
const LAST_MASK_SLOT: u32 = 31u;

struct AllAdjustments {
    global: GlobalAdjustments,
    mask_adjustments: array<MaskAdjustments, 32>,
    mask_count: u32,
    tile_offset_x: u32,
    tile_offset_y: u32,
    mask_atlas_cols: u32,
}

struct HslRange {
    center: f32,
    width: f32,
}

const HSL_RANGES: array<HslRange, 8> = array<HslRange, 8>(
    HslRange(358.0, 35.0),  // Red
    HslRange(25.0, 45.0),   // Orange
    HslRange(60.0, 40.0),   // Yellow
    HslRange(115.0, 90.0),  // Green
    HslRange(180.0, 60.0),  // Aqua
    HslRange(225.0, 60.0),  // Blue
    HslRange(280.0, 55.0),  // Purple
    HslRange(330.0, 50.0)   // Magenta
);

@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<storage, read> adjustments: AllAdjustments;

// upstream #1466
// Set from the pipeline when the render target is not 8-bit. The idea of gating
// the dither on a pipeline constant is dimafa's; if their pull request lands this
// block converges with theirs instead of conflicting.
override HIGH_PRECISION_OUTPUT: bool = false;
// end upstream #1466

// Argentum: false where the second pass of the display chain cannot run (mods/judge.rs,
// `judge::OVERRIDE`): the chain then runs once, and the clipping views and the histogram
// judge the picture on screen.
override AG_JUDGE: bool = true;

// Argentum: false in the main pipeline's variant for a render without masks
// (mods/gpu_pipelines.rs `plain_pipeline`). Its mask loops compile out, and the smaller
// program runs faster: about a tenth off a 24 MP render on DirectX 12 and Vulkan.
// RAWmakase b7741a7d specialises its develop shader the same way (`Variant::masks`).
override AG_MASKS: bool = true;

@group(0) @binding(3) var mask_textures: texture_2d_array<f32>;

@group(0) @binding(4) var lut_texture: texture_3d<f32>;
@group(0) @binding(5) var lut_sampler: sampler;

@group(0) @binding(6) var sharpness_blur_texture: texture_2d<f32>;
@group(0) @binding(7) var tonal_blur_texture: texture_2d<f32>;
@group(0) @binding(8) var clarity_blur_texture: texture_2d<f32>;
@group(0) @binding(9) var structure_blur_texture: texture_2d<f32>;

@group(0) @binding(10) var flare_texture: texture_2d<f32>;
@group(0) @binding(11) var flare_sampler: sampler;

@group(0) @binding(12) var gf_coeffs_texture: texture_2d<f32>;
@group(0) @binding(13) var gf_dehaze_texture: texture_2d<f32>;

const GF_LUMA_FLOOR: f32 = 1.0e-4;
const GF_DETAIL_SIGMA: f32 = 1.5;
const SHARPEN_EDGE_SIGMA: f32 = 0.12;
const SHARPEN_DARK_SCALE: f32 = 0.55;
const GF_REINJECT_SIGMA: f32 = 0.8;
const DEHAZE_STRENGTH: f32 = 1.5;
const GF_CLARITY_GAIN: f32 = 1.8;
const GF_STRUCTURE_GAIN: f32 = 1.8;
const GF_NEG_GAIN: f32 = 1.0;
const GF_BRIGHT_SIGMA: f32 = 0.8;
const GF_NOISE_LO: f32 = 0.0;
const GF_NOISE_HI: f32 = 0.01;

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let c_clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let cutoff = vec3<f32>(0.0031308);
    let a = vec3<f32>(0.055);
    let higher = (1.0 + a) * pow(c_clamped, vec3<f32>(1.0 / 2.4)) - a;
    let lower = c_clamped * 12.92;
    return select(higher, lower, c_clamped <= cutoff);
}

fn linear_to_vlog(c: vec3<f32>) -> vec3<f32> {
    let safe_c = max(c, vec3<f32>(0.0));
    let low = 5.6 * safe_c + 0.125;
    let log10_val = log2(safe_c + 0.00873) * 0.30102999566398;
    let high = 0.241514 * log10_val + 0.598206;
    return select(high, low, safe_c <= vec3<f32>(0.01));
}

fn rgb_to_hsv(c: vec3<f32>) -> vec3<f32> {
    let c_max = max(c.r, max(c.g, c.b));
    let c_min = min(c.r, min(c.g, c.b));
    let delta = c_max - c_min;
    var h: f32 = 0.0;
    if (delta > 0.0) {
        if (c_max == c.r) { h = 60.0 * (((c.g - c.b) / delta) % 6.0); }
        else if (c_max == c.g) { h = 60.0 * (((c.b - c.r) / delta) + 2.0); }
        else { h = 60.0 * (((c.r - c.g) / delta) + 4.0); }
    }
    if (h < 0.0) { h += 360.0; }
    let s = select(0.0, delta / c_max, c_max > 0.0);
    return vec3<f32>(h, s, c_max);
}

fn hsv_to_rgb(c: vec3<f32>) -> vec3<f32> {
    let h = c.x; let s = c.y; let v = c.z;
    let C = v * s;
    let X = C * (1.0 - abs((h / 60.0) % 2.0 - 1.0));
    let m = v - C;
    var rgb_prime: vec3<f32>;
    if (h < 60.0) { rgb_prime = vec3<f32>(C, X, 0.0); }
    else if (h < 120.0) { rgb_prime = vec3<f32>(X, C, 0.0); }
    else if (h < 180.0) { rgb_prime = vec3<f32>(0.0, C, X); }
    else if (h < 240.0) { rgb_prime = vec3<f32>(0.0, X, C); }
    else if (h < 300.0) { rgb_prime = vec3<f32>(X, 0.0, C); }
    else { rgb_prime = vec3<f32>(C, 0.0, X); }
    return rgb_prime + vec3<f32>(m, m, m);
}

fn apply_hue_shift(color: vec3<f32>, shift_degrees: f32) -> vec3<f32> {
    if (abs(shift_degrees) < 0.01) {
        return color;
    }
    let srgb_color = linear_to_srgb_extended(color);
    let hsv = rgb_to_hsv(srgb_color);
    var shifted_h = hsv.x + shift_degrees;
    shifted_h = (shifted_h + 360.0) % 360.0;
    let shifted_srgb = hsv_to_rgb(vec3<f32>(shifted_h, hsv.y, hsv.z));
    return srgb_to_linear(shifted_srgb);
}

fn gradient_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);

    let ga = vec2<f32>(hash(i + vec2(0.0, 0.0)), hash(i + vec2(0.0, 0.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
    let gb = vec2<f32>(hash(i + vec2(1.0, 0.0)), hash(i + vec2(1.0, 0.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
    let gc = vec2<f32>(hash(i + vec2(0.0, 1.0)), hash(i + vec2(0.0, 1.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
    let gd = vec2<f32>(hash(i + vec2(1.0, 1.0)), hash(i + vec2(1.0, 1.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;

    let dot_00 = dot(ga, f - vec2(0.0, 0.0));
    let dot_10 = dot(gb, f - vec2(1.0, 0.0));
    let dot_01 = dot(gc, f - vec2(0.0, 1.0));
    let dot_11 = dot(gd, f - vec2(1.0, 1.0));

    let bottom_interp = mix(dot_00, dot_10, u.x);
    let top_interp = mix(dot_01, dot_11, u.x);

    return mix(bottom_interp, top_interp, u.y);
}

fn dither(coords: vec2<u32>) -> f32 {
    let p = vec2<f32>(coords);
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
}

fn interpolate_cubic_hermite(x: f32, p1: Point, p2: Point, m1: f32, m2: f32) -> f32 {
    let dx = p2.x - p1.x;
    if (dx <= 0.0) { return p1.y; }
    let t = (x - p1.x) / dx;
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    return h00 * p1.y + h10 * m1 * dx + h01 * p2.y + h11 * m2 * dx;
}

// Argentum: from RapidRAW cc8200a9, src-tauri/src/shaders/shader.wgsl - a curve
// is read point by point from `adjustments`, never passed as an array. An array
// argument indexed in a loop is copied to the stack for every pixel; on Intel's
// Vulkan and DirectX 12 drivers that copy was most of the render.
// CURVE_SRC_RAW_TONE is ours: the photo's RAW tone curve (modules.wgsl).
const CURVE_SRC_GLOBAL: u32 = 0xFFFFFFFFu;
const CURVE_SRC_RAW_TONE: u32 = 0xFFFFFFFEu;

fn curve_point(src: u32, ch: u32, i: u32) -> Point {
    if (src == CURVE_SRC_RAW_TONE) {
        return adjustments.global.raw_tone_curve[i];
    }
    if (src == CURVE_SRC_GLOBAL) {
        switch ch {
            case 0u: { return adjustments.global.luma_curve[i]; }
            case 1u: { return adjustments.global.red_curve[i]; }
            case 2u: { return adjustments.global.green_curve[i]; }
            default: { return adjustments.global.blue_curve[i]; }
        }
    }
    // RapidRAW 4a11c30b: an index past the array reads nothing on GL, which left the photo black.
    let mask = min(src, LAST_MASK_SLOT);
    switch ch {
        case 0u: { return adjustments.mask_adjustments[mask].luma_curve[i]; }
        case 1u: { return adjustments.mask_adjustments[mask].red_curve[i]; }
        case 2u: { return adjustments.mask_adjustments[mask].green_curve[i]; }
        default: { return adjustments.mask_adjustments[mask].blue_curve[i]; }
    }
}

fn curve_count(src: u32, ch: u32) -> u32 {
    if (src == CURVE_SRC_GLOBAL) {
        switch ch {
            case 0u: { return adjustments.global.luma_curve_count; }
            case 1u: { return adjustments.global.red_curve_count; }
            case 2u: { return adjustments.global.green_curve_count; }
            default: { return adjustments.global.blue_curve_count; }
        }
    }
    // RapidRAW 4a11c30b: an index past the array reads nothing on GL, which left the photo black.
    let mask = min(src, LAST_MASK_SLOT);
    switch ch {
        case 0u: { return adjustments.mask_adjustments[mask].luma_curve_count; }
        case 1u: { return adjustments.mask_adjustments[mask].red_curve_count; }
        case 2u: { return adjustments.mask_adjustments[mask].green_curve_count; }
        default: { return adjustments.mask_adjustments[mask].blue_curve_count; }
    }
}

fn apply_curve(val: f32, src: u32, ch: u32, count: u32) -> f32 {
    if (count < 2u) { return val; }
    let x = val * 255.0;
    let first = curve_point(src, ch, 0u);
    if (x <= first.x) { return first.y / 255.0; }
    let last = curve_point(src, ch, count - 1u);
    if (x >= last.x) { return last.y / 255.0; }
    for (var i = 0u; i < 15u; i = i + 1u) {
        if (i >= count - 1u) { break; }
        let p2 = curve_point(src, ch, i + 1u);
        if (x <= p2.x) {
            let p1 = curve_point(src, ch, i);
            let p0 = curve_point(src, ch, select(i - 1u, 0u, i == 0u));
            let p3 = curve_point(src, ch, min(count - 1u, i + 2u));
            let delta_before = (p1.y - p0.y) / max(0.001, p1.x - p0.x);
            let delta_current = (p2.y - p1.y) / max(0.001, p2.x - p1.x);
            let delta_after = (p3.y - p2.y) / max(0.001, p3.x - p2.x);
            var tangent_at_p1: f32;
            var tangent_at_p2: f32;
            if (i == 0u) { tangent_at_p1 = delta_current; } else {
                if (delta_before * delta_current <= 0.0) { tangent_at_p1 = 0.0; } else { tangent_at_p1 = (delta_before + delta_current) / 2.0; }
            }
            if (i + 1u == count - 1u) { tangent_at_p2 = delta_current; } else {
                if (delta_current * delta_after <= 0.0) { tangent_at_p2 = 0.0; } else { tangent_at_p2 = (delta_current + delta_after) / 2.0; }
            }
            if (delta_current != 0.0) {
                let alpha = tangent_at_p1 / delta_current;
                let beta = tangent_at_p2 / delta_current;
                if (alpha * alpha + beta * beta > 9.0) {
                    let tau = 3.0 / sqrt(alpha * alpha + beta * beta);
                    tangent_at_p1 = tangent_at_p1 * tau;
                    tangent_at_p2 = tangent_at_p2 * tau;
                }
            }
            let result_y = interpolate_cubic_hermite(x, p1, p2, tangent_at_p1, tangent_at_p2);
            return clamp(result_y / 255.0, 0.0, 1.0);
        }
    }
    return last.y / 255.0;
}

fn apply_tonal_adjustments(
    color: vec3<f32>,
    local_log_detail: f32,
    mid_log_detail: f32,
    is_raw: u32,
    con: f32,
    sh: f32,
    wh: f32,
    bl: f32
) -> vec3<f32> {
    var rgb = color;

    if (wh != 0.0) {
        let w_luma = max(get_luma(max(rgb, vec3<f32>(0.0))), 0.0001);
        let w_base = max(w_luma * exp2(-clamp(local_log_detail + mid_log_detail, -3.0, 3.0)), 0.0001);
        let t_w = pow(w_base, 0.4545);
        // RapidRAW 9fc41e4a: more range on Whites - the pivot 0.45 -> 0.4, the
        // push 0.25 -> 0.35, the ramp from 0.25 -> 0.1.
        let w_pivot = 0.4;
        let u = max(t_w - w_pivot, 0.0);

        var t_new = t_w;
        if (wh > 0.0) {
            t_new = t_w + wh * 0.35 * (u * u) / (1.0 + u * u);
        } else if (u > 0.0) {
            t_new = w_pivot + u / (1.0 + (-wh) * 0.3 * u);
        }
        let w_ramp = smoothstep(0.1, 0.9, t_w);
        t_new = mix(t_w, t_new, w_ramp);

        let w_amount = abs(t_new - t_w) * w_ramp;
        rgb *= pow(t_new, 2.2) / w_base;

        let w_log_d = local_log_detail * 0.4545;
        let w_safe_detail = exp2(w_log_d / (1.0 + abs(w_log_d) * 0.4));
        let w_corr = pow(w_safe_detail, 1.0 + w_amount * 1.0) / w_safe_detail;
        rgb *= pow(w_corr, 2.2);
        rgb *= exp2(shape_detail(mid_log_detail, GF_REINJECT_SIGMA) * w_amount * 4.0);
    }

    let pixel_luma = get_luma(max(rgb, vec3<f32>(0.0)));

    let safe_pixel_luma = max(pixel_luma, 0.0001);

    if (sh != 0.0 || bl != 0.0) {
        let t_pixel = pow(safe_pixel_luma, 0.4545);
        let t_detail = exp2(local_log_detail * 0.4545);
        let t_blurred = t_pixel / max(t_detail, 0.0001);

        let shadow_lift = sh * t_pixel * pow(max(1.0 - t_pixel, 0.0), 4.5);
        let black_lift = bl * t_pixel * pow(max(1.0 - t_pixel, 0.0), 12.0);
        let lift_amount = max(shadow_lift + black_lift, 0.0);

        let t_pixel_curved = max(t_pixel + shadow_lift + black_lift, 0.0);

        let shadow_pivot = 0.2;
        let stretch_focus = 1.0 - smoothstep(0.1, 0.85, t_pixel);
        let detail_focus = 1.0 - smoothstep(0.05, 0.55, t_pixel);
        let stretch_factor = 1.0 + (lift_amount * stretch_focus * 4.4);
        let contrasted_t = shadow_pivot + (t_pixel_curved - shadow_pivot) * stretch_factor;

        let final_t = max(contrasted_t, 0.0);
        let curved_luma = pow(final_t, 2.2);

        let luma_ratio = curved_luma / safe_pixel_luma;
        rgb *= luma_ratio;

        let log_d = log2(max(t_detail, 0.0001));
        let safe_detail = exp2(log_d / (1.0 + abs(log_d) * 0.4));

        let noise_protection = smoothstep(0.0, 0.1, t_blurred);

        let detail_amp = 1.0 + (lift_amount * detail_focus * 1.5 * noise_protection);

        let enhanced_detail = pow(safe_detail, detail_amp);
        let detail_correction = enhanced_detail / safe_detail;

        let linear_correction = pow(detail_correction, 2.2);
        rgb *= linear_correction;

        let lift_structure = lift_amount * detail_focus * noise_protection * 6.0;
        rgb *= exp2(shape_detail(mid_log_detail, GF_REINJECT_SIGMA) * lift_structure);

        if (luma_ratio > 1.0) {
            let recovered_luma = get_luma(rgb);
            let boost_amount = clamp((luma_ratio - 1.0) * 0.05, 0.0, 0.12);
            rgb = mix(rgb, vec3<f32>(recovered_luma), boost_amount);
        }
    }

    if (con != 0.0) {
        let safe_rgb = max(rgb, vec3<f32>(0.0));
        let g = 2.2;
        let perceptual = pow(safe_rgb, vec3<f32>(1.0 / g));
        let clamped_perceptual = clamp(perceptual, vec3<f32>(0.0), vec3<f32>(1.0));
        let strength = pow(2.0, con * 1.25);
        let condition = clamped_perceptual < vec3<f32>(0.5);
        let high_part = 1.0 - 0.5 * pow(2.0 * (1.0 - clamped_perceptual), vec3<f32>(strength));
        let low_part = 0.5 * pow(2.0 * clamped_perceptual, vec3<f32>(strength));
        let curved_perceptual = select(high_part, low_part, condition);
        let contrast_adjusted_rgb = pow(curved_perceptual, vec3<f32>(g));
        let mix_factor = smoothstep(vec3<f32>(1.0), vec3<f32>(1.01), safe_rgb);
        rgb = mix(contrast_adjusted_rgb, rgb, mix_factor);
    }
    return rgb;
}

fn apply_highlights_adjustment(
    color_in: vec3<f32>,
    local_log_detail: f32,
    mid_log_detail: f32,
    is_raw: u32,
    highlights_adj: f32
) -> vec3<f32> {
    if (abs(highlights_adj) < 0.001) {
        return color_in;
    }

    let pixel_luma = get_luma(max(color_in, vec3<f32>(0.0)));
    if (pixel_luma < 0.0001) {
        return color_in;
    }

    const l_pivot: f32 = 0.06;
    if (pixel_luma <= l_pivot) {
        return color_in;
    }

    let luma_base = pixel_luma * exp2(-local_log_detail);
    let detail_ratio = pixel_luma / max(luma_base, 1e-4);
    // RapidRAW faf039cf: the slider no longer jumps when it leaves zero. The
    // base moves by the change alone, and the texture's own detail is faded
    // into the reshaped detail as the slider moves, instead of swapped at once.
    let orig_log_detail = log2(max(detail_ratio, 1e-4));

    let safe_detail = clamp(detail_ratio, 0.65, 1.55);

    let log_detail = log2(safe_detail);
    let soft_log_detail = log_detail / (1.0 + abs(log_detail) * 0.40);

    // RapidRAW faf039cf
    let k_abs = min(abs(highlights_adj), 1.0);
    let detail_ramp = k_abs * (2.0 - k_abs);

    var target_luma: f32 = pixel_luma;

    if (highlights_adj < 0.0) {
        let k = -highlights_adj;
        let delta_base = max(luma_base - l_pivot, 0.0);

        let compression_strength = k * 2.2;
        let compressed_delta = delta_base / (1.0 + compression_strength * (delta_base / (1.0 + delta_base * 0.35)));
        let target_base = luma_base + (compressed_delta - delta_base); // RapidRAW faf039cf

        let neg_soft_detail = local_log_detail / (1.0 + abs(local_log_detail) * 0.80);
        let restoration_gain = 1.0 + k * 0.3;
        let structure_gain = shape_detail(mid_log_detail, GF_REINJECT_SIGMA) * k * 0.6;
        // RapidRAW faf039cf
        let recovered_log = mix(orig_log_detail, neg_soft_detail * restoration_gain, detail_ramp);
        let recovered_detail = exp2(recovered_log + structure_gain);

        let recovered_target = target_base * recovered_detail;

        let blend = smoothstep(l_pivot, l_pivot + 0.22, pixel_luma);
        target_luma = mix(pixel_luma, recovered_target, blend);

    } else {
        let boost = highlights_adj * 0.70;
        let delta_base = max(luma_base - l_pivot, 0.0);
        let boosted_delta = delta_base * (1.0 + boost / (1.0 + delta_base * 0.25));
        let target_base = luma_base + (boosted_delta - delta_base); // RapidRAW faf039cf

        // RapidRAW faf039cf
        let boosted_log = mix(orig_log_detail, soft_log_detail * (1.0 + highlights_adj * 0.20), detail_ramp);
        let detail_boost = exp2(boosted_log);
        let boosted_target = target_base * detail_boost;

        let blend = smoothstep(l_pivot, l_pivot + 0.22, pixel_luma);
        target_luma = mix(pixel_luma, boosted_target, blend);
    }

    let luma_ratio = target_luma / pixel_luma;
    var final_color = color_in * luma_ratio;

    if (highlights_adj < 0.0 && pixel_luma > 1.0) {
        let blowout = smoothstep(1.0, 3.5, pixel_luma) * (-highlights_adj) * 0.40;
        final_color = mix(final_color, vec3<f32>(target_luma), blowout);
    }

    return final_color;
}

fn apply_linear_exposure(color_in: vec3<f32>, exposure_adj: f32) -> vec3<f32> {
    if (exposure_adj == 0.0) {
        return color_in;
    }
    return color_in * pow(2.0, exposure_adj);
}

fn apply_filmic_exposure(color_in: vec3<f32>, brightness_adj: f32) -> vec3<f32> {
    if (brightness_adj == 0.0) {
        return color_in;
    }
    const RATIONAL_CURVE_MIX: f32 = 1.0;
    const MIDTONE_STRENGTH: f32 = 1.2;
    const TOP_ANCHOR: f32 = 1.0;

    let original_luma = get_luma(color_in);
    if (abs(original_luma) < 0.00001) {
        return color_in;
    }

    let direct_adj = brightness_adj * (1.0 - RATIONAL_CURVE_MIX);
    let rational_adj = brightness_adj * RATIONAL_CURVE_MIX;
    let scale = pow(2.0, direct_adj);
    let k = pow(2.0, -rational_adj * MIDTONE_STRENGTH);
    let luma_abs = abs(original_luma);

    var shaped_luma_abs: f32;
    if (luma_abs <= TOP_ANCHOR) {
        let luma_norm = luma_abs / TOP_ANCHOR;
        let shaped_norm = luma_norm / (luma_norm + (1.0 - luma_norm) * k);
        shaped_luma_abs = shaped_norm * TOP_ANCHOR;
    } else {
        shaped_luma_abs = TOP_ANCHOR + (luma_abs - TOP_ANCHOR) * k;
    }

    let new_luma_abs = shaped_luma_abs * scale;
    let new_luma = sign(original_luma) * new_luma_abs;
    let chroma = color_in - vec3<f32>(original_luma);

    let total_luma_scale = new_luma_abs / luma_abs;
    let luma_weight = clamp(new_luma_abs, 0.0, 2.0) * 0.5;
    let dynamic_exp = mix(0.95, 0.65, luma_weight);
    let base_chroma_scale = pow(total_luma_scale, dynamic_exp);

    let highlight_rolloff = clamp((1.05 - new_luma_abs) / max(1.05 - original_luma, 1e-4), 0.0, 1.0);
    let chroma_scale = base_chroma_scale * mix(1.0, highlight_rolloff, clamp(abs(brightness_adj), 0.0, 1.0));

    return vec3<f32>(new_luma) + chroma * chroma_scale;
}

fn apply_color_calibration(color: vec3<f32>, cal: ColorCalibrationSettings) -> vec3<f32> {
    let h_r = cal.red_hue;
    let h_g = cal.green_hue;
    let h_b = cal.blue_hue;
    let r_prime = vec3<f32>(1.0 - abs(h_r), max(0.0, h_r), max(0.0, -h_r));
    let g_prime = vec3<f32>(max(0.0, -h_g), 1.0 - abs(h_g), max(0.0, h_g));
    let b_prime = vec3<f32>(max(0.0, h_b), max(0.0, -h_b), 1.0 - abs(h_b));
    let hue_matrix = mat3x3<f32>(r_prime, g_prime, b_prime);
    var c = hue_matrix * color;

    let luma = get_luma(max(vec3(0.0), c));
    let desaturated_color = vec3<f32>(luma);
    let sat_vector = c - desaturated_color;

    let color_sum = c.r + c.g + c.b;
    var masks = vec3<f32>(0.0);
    if (color_sum > 0.001) {
        masks = c / color_sum;
    }

    let total_sat_adjustment =
        masks.r * cal.red_saturation +
        masks.g * cal.green_saturation +
        masks.b * cal.blue_saturation;

    c += sat_vector * total_sat_adjustment;

    let st = cal.shadows_tint;
    if (abs(st) > 0.001) {
        let shadow_luma = get_luma(max(vec3(0.0), c));
        let mask = 1.0 - smoothstep(0.0, 0.3, shadow_luma);
        let tint_mult = vec3<f32>(1.0 + st * 0.25, 1.0 - st * 0.25, 1.0 + st * 0.25);
        c = mix(c, c * tint_mult, mask);
    }

    return c;
}

fn apply_white_balance(color: vec3<f32>, log_gains: vec3<f32>) -> vec3<f32> {
    if (all(log_gains == vec3<f32>(0.0))) {
        return color;
    }
    let rgb_to_lms = adjustments.global.wb_rgb_to_lms_matrix;
    let lms_to_rgb = adjustments.global.wb_lms_to_rgb_matrix;
    let gains = exp(log_gains);
    let white = lms_to_rgb * (gains * (rgb_to_lms * vec3<f32>(1.0)));
    return lms_to_rgb * (gains * (rgb_to_lms * color)) / get_luma(white);
}

fn apply_creative_color(color: vec3<f32>, sat: f32, vib: f32) -> vec3<f32> {
    if (sat == 0.0 && vib == 0.0) {
        return color;
    }

    var processed = color;
    let luma = get_luma(max(processed, vec3<f32>(0.0)));

    let srgb = linear_to_srgb_extended(max(processed, vec3<f32>(0.0)));
    let hsv = rgb_to_hsv(srgb);
    let current_sat = hsv.y;
    let hue = hsv.x;

    var vib_factor: f32 = 0.0;
    if (vib != 0.0) {
        if (vib > 0.0) {
            let sat_weight = pow(max(1.0 - current_sat, 0.0), 1.25);
            let skin_center = 25.0;
            let hue_dist = min(abs(hue - skin_center), 360.0 - abs(hue - skin_center));
            let is_skin = 1.0 - smoothstep(12.0, 38.0, hue_dist);
            let skin_dampener = mix(1.0, 0.50, is_skin);

            vib_factor = vib * sat_weight * skin_dampener * 1.5;
        } else {
            let desat_weight = smoothstep(0.05, 0.75, current_sat);
            vib_factor = vib * desat_weight;
        }
    }

    let sat_scale = max(1.0 + sat, 0.0);
    let vib_scale = max(1.0 + vib_factor, 0.0);
    let final_mult = sat_scale * vib_scale;

    processed = mix(vec3<f32>(luma), processed, final_mult);

    return max(processed, vec3<f32>(0.0));
}

// Argentum: the eight bands travel as two vec4s per channel (bands 0-3 and
// 4-7), never as an array. An array argument indexed in a loop is copied to the
// stack for every pixel, and on Intel's Vulkan and DirectX 12 drivers that copy
// cost more than all the colour work. Same arithmetic in the same order as
// their loops; with every band moved, at most one level in 8 bits changed, on
// a few hundred of 7.4 million pixels.
struct HslBands {
    hue_lo: vec4<f32>, hue_hi: vec4<f32>,
    sat_lo: vec4<f32>, sat_hi: vec4<f32>,
    lum_lo: vec4<f32>, lum_hi: vec4<f32>,
}

fn get_raw_hsl_influence4(hue: f32, center: vec4<f32>, width: vec4<f32>) -> vec4<f32> {
    let d = abs(vec4<f32>(hue) - center);
    let dist = min(d, vec4<f32>(360.0) - d);
    const sharpness = 1.5;
    let falloff = dist / (width * 0.5);
    return exp(-sharpness * falloff * falloff);
}

/// The eight lanes added in band order, as their loop added them.
fn sum_bands(lo: vec4<f32>, hi: vec4<f32>) -> f32 {
    return ((((((lo.x + lo.y) + lo.z) + lo.w) + hi.x) + hi.y) + hi.z) + hi.w;
}

fn apply_hsl_panel(color: vec3<f32>, bands: HslBands, coords_i: vec2<i32>) -> vec3<f32> {
    let eps = vec4<f32>(0.0001);
    let has_adjustments =
        any(abs(bands.hue_lo) > eps) || any(abs(bands.hue_hi) > eps) ||
        any(abs(bands.sat_lo) > eps) || any(abs(bands.sat_hi) > eps) ||
        any(abs(bands.lum_lo) > eps) || any(abs(bands.lum_hi) > eps);
    if (!has_adjustments) {
        return color;
    }

    let safe_color = max(color, vec3<f32>(0.0));
    if (distance(safe_color.r, safe_color.g) < 0.001 && distance(safe_color.g, safe_color.b) < 0.001) {
        return safe_color;
    }
    let original_hsv = rgb_to_hsv(linear_to_srgb_extended(safe_color));
    let original_luma = get_luma(safe_color);

    let saturation_mask = smoothstep(0.05, 0.20, original_hsv.y);
    let luminance_weight = smoothstep(0.0, 1.0, original_hsv.y);

    if (saturation_mask < 0.001 && luminance_weight < 0.001) {
        return safe_color;
    }

    let original_hue = original_hsv.x;

    let raw_lo = get_raw_hsl_influence4(
        original_hue,
        vec4<f32>(HSL_RANGES[0].center, HSL_RANGES[1].center, HSL_RANGES[2].center, HSL_RANGES[3].center),
        vec4<f32>(HSL_RANGES[0].width, HSL_RANGES[1].width, HSL_RANGES[2].width, HSL_RANGES[3].width),
    );
    let raw_hi = get_raw_hsl_influence4(
        original_hue,
        vec4<f32>(HSL_RANGES[4].center, HSL_RANGES[5].center, HSL_RANGES[6].center, HSL_RANGES[7].center),
        vec4<f32>(HSL_RANGES[4].width, HSL_RANGES[5].width, HSL_RANGES[6].width, HSL_RANGES[7].width),
    );
    let total_raw_influence = sum_bands(raw_lo, raw_hi);

    let norm_lo = raw_lo / total_raw_influence;
    let norm_hi = raw_hi / total_raw_influence;
    let hue_sat_lo = norm_lo * saturation_mask;
    let hue_sat_hi = norm_hi * saturation_mask;
    let luma_lo = norm_lo * luminance_weight;
    let luma_hi = norm_hi * luminance_weight;

    let total_hue_shift = sum_bands(bands.hue_lo * 2.0 * hue_sat_lo, bands.hue_hi * 2.0 * hue_sat_hi);
    let total_sat_multiplier = sum_bands(bands.sat_lo * hue_sat_lo, bands.sat_hi * hue_sat_hi);
    let total_lum_adjust = sum_bands(bands.lum_lo * luma_lo, bands.lum_hi * luma_hi);

    if (original_hsv.y * (1.0 + total_sat_multiplier) < 0.0001) {
        let final_luma = original_luma * (1.0 + total_lum_adjust);
        return vec3<f32>(final_luma);
    }
    var hsv = original_hsv;
    hsv.x = (hsv.x + total_hue_shift + 360.0) % 360.0;
    hsv.y = clamp(hsv.y * (1.0 + total_sat_multiplier), 0.0, 1.0);
    let hs_shifted_rgb = srgb_to_linear(hsv_to_rgb(vec3<f32>(hsv.x, hsv.y, original_hsv.z)));
    let new_luma = get_luma(hs_shifted_rgb);
    let target_luma = original_luma * (1.0 + total_lum_adjust);
    if (new_luma < 0.0001) {
        return vec3<f32>(max(0.0, target_luma));
    }
    let final_color = hs_shifted_rgb * (target_luma / new_luma);
    return final_color;
}

fn apply_color_grading(color: vec3<f32>, shadows: ColorGradeSettings, midtones: ColorGradeSettings, highlights: ColorGradeSettings, global: ColorGradeSettings, blending: f32, balance: f32) -> vec3<f32> {
    let luma = get_luma(max(vec3(0.0), color));
    let base_shadow_crossover = 0.1;
    let base_highlight_crossover = 0.5;
    let balance_range = 0.5;
    let shadow_crossover = base_shadow_crossover + max(0.0, -balance) * balance_range;
    let highlight_crossover = base_highlight_crossover - max(0.0, balance) * balance_range;
    let feather = 0.2 * blending;
    let final_shadow_crossover = min(shadow_crossover, highlight_crossover - 0.01);
    let shadow_mask = 1.0 - smoothstep(final_shadow_crossover - feather, final_shadow_crossover + feather, luma);
    let highlight_mask = smoothstep(highlight_crossover - feather, highlight_crossover + feather, luma);
    let midtone_mask = max(0.0, 1.0 - shadow_mask - highlight_mask);
    let global_mask = 1.0;
    var graded_color = color;
    let shadow_sat_strength = 0.1;
    let shadow_lum_strength = 0.5;
    let midtone_sat_strength = 0.6;
    let midtone_lum_strength = 0.8;
    let highlight_sat_strength = 0.8;
    let highlight_lum_strength = 1.0;
    let global_sat_strength = 1.0;
    let global_lum_strength = 1.0;
    if (shadows.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(shadows.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * shadows.saturation * shadow_mask * shadow_sat_strength; }
    graded_color += shadows.luminance * shadow_mask * shadow_lum_strength;
    if (midtones.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(midtones.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * midtones.saturation * midtone_mask * midtone_sat_strength; }
    graded_color += midtones.luminance * midtone_mask * midtone_lum_strength;
    if (highlights.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(highlights.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * highlights.saturation * highlight_mask * highlight_sat_strength; }
    graded_color += highlights.luminance * highlight_mask * highlight_lum_strength;
    if (global.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(global.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * global.saturation * global_mask * global_sat_strength; }
    graded_color += global.luminance * global_mask * global_lum_strength;
    return graded_color;
}

fn sample_gf_tex(tex: texture_2d<f32>, abs_coord: vec2<u32>) -> vec4<f32> {
    let full = vec2<f32>(textureDimensions(input_texture));
    let low_i = vec2<i32>(textureDimensions(tex));
    let p = (vec2<f32>(abs_coord) + 0.5) / full * vec2<f32>(low_i) - 0.5;
    let fl = floor(p);
    let w = p - fl;
    let max_idx = low_i - vec2<i32>(1);
    let c0 = clamp(vec2<i32>(fl), vec2<i32>(0), max_idx);
    let c1 = clamp(vec2<i32>(fl) + vec2<i32>(1), vec2<i32>(0), max_idx);
    let v00 = textureLoad(tex, c0, 0);
    let v10 = textureLoad(tex, vec2<i32>(c1.x, c0.y), 0);
    let v01 = textureLoad(tex, vec2<i32>(c0.x, c1.y), 0);
    let v11 = textureLoad(tex, c1, 0);
    return mix(mix(v00, v10, w.x), mix(v01, v11, w.x), w.y);
}

fn sample_gf_coeffs(abs_coord: vec2<u32>) -> vec4<f32> {
    return sample_gf_tex(gf_coeffs_texture, abs_coord);
}

fn refined_dark_channel(abs_coord: vec2<u32>, is_raw: u32) -> f32 {
    var rgb = clamp(textureLoad(input_texture, abs_coord, 0).rgb, vec3<f32>(0.0), vec3<f32>(65504.0));
    if (is_raw == 0u) {
        rgb = srgb_to_linear(rgb);
    }
    let dark_i = log2(max(min(rgb.r, min(rgb.g, rgb.b)), GF_LUMA_FLOOR));
    let ab = sample_gf_tex(gf_dehaze_texture, abs_coord).zw;
    return exp2(ab.x * dark_i + ab.y);
}

fn shape_detail(d: f32, sigma: f32) -> f32 {
    let x = d / sigma;
    return d / (1.0 + x * x);
}

fn shape_detail_gf(d: f32) -> f32 {
    return shape_detail(d, select(GF_DETAIL_SIGMA, GF_BRIGHT_SIGMA, d > 0.0));
}

fn centre_clarity_strength(centre_amount: f32, centre_pos: vec2<f32>, coords_i: vec2<i32>) -> f32 {
    if (centre_amount == 0.0) {
        return 0.0;
    }
    let full_dims_f = vec2<f32>(textureDimensions(input_texture));
    let coord_f = vec2<f32>(coords_i);
    let midpoint = 0.4;
    let feather = 0.375;
    let aspect = full_dims_f.y / full_dims_f.x;
    let uv_centered = (coord_f / full_dims_f - centre_pos) * 2.0;
    let d = length(uv_centered * vec2<f32>(1.0, aspect)) * 0.5;
    let vignette_mask = smoothstep(midpoint - feather, midpoint + feather, d);
    let centre_mask = 1.0 - vignette_mask;

    const CLARITY_SCALE: f32 = 0.9;
    return centre_amount * (2.0 * centre_mask - 1.0) * CLARITY_SCALE;
}

fn sharpen_perc(c: vec3<f32>, is_raw: u32) -> f32 {
    let y = max(get_luma(c), 0.0);
    if (is_raw == 1u) { return sqrt(y); }
    return y;
}

fn sharpen_tap(coords: vec2<i32>, max_idx: vec2<i32>, is_raw: u32) -> f32 {
    let c = clamp(coords, vec2<i32>(0), max_idx);
    return sharpen_perc(textureLoad(input_texture, vec2<u32>(c), 0).rgb, is_raw);
}

fn sharpen_tap_bilinear(p: vec2<f32>, max_idx: vec2<i32>, is_raw: u32) -> f32 {
    let fl = floor(p);
    let w = p - fl;
    let b = vec2<i32>(fl);
    let s00 = sharpen_tap(b, max_idx, is_raw);
    let s10 = sharpen_tap(b + vec2<i32>(1, 0), max_idx, is_raw);
    let s01 = sharpen_tap(b + vec2<i32>(0, 1), max_idx, is_raw);
    let s11 = sharpen_tap(b + vec2<i32>(1, 1), max_idx, is_raw);
    return mix(mix(s00, s10, w.x), mix(s01, s11, w.x), w.y);
}

fn sharpen_soft_limit(v: f32, lo: f32, hi: f32, margin: f32) -> f32 {
    let m = max(margin, 1e-5);
    if (v > hi) {
        let e = v - hi;
        return hi + e / (1.0 + e / m);
    }
    if (v < lo) {
        let e = lo - v;
        return lo - e / (1.0 + e / m);
    }
    return v;
}

fn apply_sharpen(
    color: vec3<f32>,
    b1_in: vec3<f32>,
    b2_in: vec3<f32>,
    coords_i: vec2<i32>,
    amount: f32,
    threshold: f32,
    is_raw: u32
) -> vec3<f32> {
    if (abs(amount) < 0.0005) {
        return color;
    }

    if (amount < 0.0) {
        var b1_lin = b1_in;
        if (is_raw == 0u) { b1_lin = srgb_to_linear(b1_in); }
        return mix(color, b1_lin, clamp(-amount * 0.5, 0.0, 1.0));
    }

    var color_enc = color;
    if (is_raw == 0u) {
        color_enc = linear_to_srgb_extended(color);
    }
    let l = select(get_luma(color_enc), sqrt(max(get_luma(color), 0.0)), is_raw == 1u);
    let l1 = sharpen_perc(b1_in, is_raw);
    let l2 = sharpen_perc(b2_in, is_raw);

    let d0 = l  - l1;
    let d1 = l1 - l2;

    let t = max(threshold * 0.15, 1e-4);
    let g0 = smoothstep(t * 0.20, t * 0.85, abs(d0));
    let g1 = smoothstep(t * 0.12, t * 0.55, abs(d1));

    let d0_s = shape_detail(d0, SHARPEN_EDGE_SIGMA);
    let d1_s = shape_detail(d1, SHARPEN_EDGE_SIGMA * 0.8);
    let boost = (d0_s * 1.25 * g0 + d1_s * 0.25 * g1) * amount;

    let dims = vec2<i32>(textureDimensions(input_texture));
    let max_idx = dims - vec2<i32>(1);
    let kw = array<f32, 5>(0.01853, -0.21023, 1.38348, -0.21023, 0.01853);

    var acc = 0.0;
    var center_tap = 0.0;
    var lo = 1.0e9;
    var hi = -1.0e9;
    var gx = 0.0;
    var gy = 0.0;

    for (var iy = 0; iy < 5; iy = iy + 1) {
        let oy = iy - 2;
        let ky = kw[iy];
        let cy = clamp(coords_i.y + oy, 0, max_idx.y);
        for (var ix = 0; ix < 5; ix = ix + 1) {
            let ox = ix - 2;
            let cx = clamp(coords_i.x + ox, 0, max_idx.x);
            let sl = sharpen_perc(textureLoad(input_texture, vec2<u32>(vec2<i32>(cx, cy)), 0).rgb, is_raw);

            acc += sl * kw[ix] * ky;
            lo = min(lo, sl);
            hi = max(hi, sl);

            if (ox == 0 && oy == 0) { center_tap = sl; }

            if (abs(ox) <= 1 && abs(oy) <= 1) {
                gx += sl * f32(ox) * (2.0 - abs(f32(oy)));
                gy += sl * f32(oy) * (2.0 - abs(f32(ox)));
            }
        }
    }

    let deconv_delta = shape_detail(acc - center_tap, SHARPEN_EDGE_SIGMA) * clamp(amount * 0.60, 0.0, 1.0);
    let range = max(hi - lo, 1e-5);
    let edge_ratio = smoothstep(0.06, 0.28, range);
    let dark_scale = mix(SHARPEN_DARK_SCALE, 0.1, edge_ratio);
    let sharpen_delta = boost + deconv_delta;
    var l_new = l + select(sharpen_delta, sharpen_delta * dark_scale, sharpen_delta < 0.0);

    l_new = sharpen_soft_limit(
        l_new,
        lo - range * 0.01,
        hi + range * 0.10,
        range * 0.12
    );

    let g2 = gx * gx + gy * gy;
    if (g2 > 1e-6) {
        let diagonality = clamp(2.0 * abs(gx * gy) / g2, 0.0, 1.0);
        let edge_present = smoothstep(t * 0.5, t * 2.5, sqrt(g2) * 0.25);
        let aa = 0.90 * diagonality * edge_present;

        if (aa > 0.002) {
            let inv_g = inverseSqrt(g2);

            let tang = vec2<f32>(-gy, gx) * inv_g * 0.75;
            let p = vec2<f32>(coords_i) + vec2<f32>(0.5);

            let tp = sharpen_tap_bilinear(p + tang - vec2<f32>(0.5), max_idx, is_raw);
            let tn = sharpen_tap_bilinear(p - tang - vec2<f32>(0.5), max_idx, is_raw);

            let safe_tp = max(tp, l * 0.6);
            let safe_tn = max(tn, l * 0.6);

            let l_tan = (safe_tp + safe_tn + l * 2.0) * 0.25;

            let l_aa = l_tan + (l_new - l);

            l_new = mix(l_new, l_aa, min(aa, 0.5));
        }
    }

    let shadow_floor = select(0.03, 0.10, is_raw == 1u);
    let prot = smoothstep(0.0, shadow_floor, l) * (1.0 - smoothstep(0.92, 1.0, l));
    l_new = max(mix(l, l_new, prot), 0.0);
    l_new = max(l_new, l * 0.70);

    let ratio = l_new / max(l, 1e-4);
    if (is_raw == 1u) {
        return color * (ratio * ratio);
    }
    return srgb_to_linear(max(color_enc * ratio, vec3<f32>(0.0)));
}

fn apply_centre_tonal_and_color(
    color_in: vec3<f32>,
    centre_amount: f32,
    centre_pos: vec2<f32>,
    coords_i: vec2<i32>
) -> vec3<f32> {
    if (centre_amount == 0.0) {
        return color_in;
    }
    let full_dims_f = vec2<f32>(textureDimensions(input_texture));
    let coord_f = vec2<f32>(coords_i);
    let midpoint = 0.4;
    let feather = 0.375;
    let aspect = full_dims_f.y / full_dims_f.x;
    let uv_centered = (coord_f / full_dims_f - centre_pos) * 2.0;
    let d = length(uv_centered * vec2<f32>(1.0, aspect)) * 0.5;
    let vignette_mask = smoothstep(midpoint - feather, midpoint + feather, d);
    let centre_mask = 1.0 - vignette_mask;

    const EXPOSURE_SCALE: f32 = 0.5;
    const VIBRANCE_SCALE: f32 = 0.4;
    const SATURATION_CENTER_SCALE: f32 = 0.3;
    const SATURATION_EDGE_SCALE: f32 = 0.8;

    var processed_color = color_in;

    let exposure_boost = centre_mask * centre_amount * EXPOSURE_SCALE;
    processed_color = apply_linear_exposure(processed_color, exposure_boost);

    let vibrance_center_boost = centre_mask * centre_amount * VIBRANCE_SCALE;
    let saturation_center_boost = centre_mask * centre_amount * SATURATION_CENTER_SCALE;
    let saturation_edge_effect = -(1.0 - centre_mask) * centre_amount * SATURATION_EDGE_SCALE;
    let total_saturation_effect = saturation_center_boost + saturation_edge_effect;
    processed_color = apply_creative_color(processed_color, total_saturation_effect, vibrance_center_boost);

    return processed_color;
}

fn apply_dehaze(
    color: vec3<f32>,
    blurred_color_input_space: vec3<f32>,
    refined_dark: f32,
    is_raw: u32,
    amount: f32
) -> vec3<f32> {
    if (amount == 0.0) { return color; }

    let atmospheric_light = vec3<f32>(0.95, 0.97, 1.0);

    if (amount > 0.0) {
        let safe_dark = max(refined_dark - 0.02, 0.0);
        let mapped_haze = safe_dark / (safe_dark + 0.2);
        let t = max(1.0 - amount * mapped_haze * DEHAZE_STRENGTH, 0.08);
        var recovered = (color - atmospheric_light) / t + atmospheric_light;
        let rec_luma = get_luma(max(recovered, vec3<f32>(0.0)));
        let shadow_lift = smoothstep(0.1, 0.0, rec_luma) * (1.0 - t) * 0.15;
        recovered += shadow_lift;
        let haze_removed = 1.0 - t;
        let sat_boost = haze_removed * 0.5;
        let final_luma = get_luma(max(recovered, vec3<f32>(0.0)));
        recovered = mix(vec3<f32>(final_luma), recovered, 1.0 + sat_boost);
        return max(recovered, vec3<f32>(0.0));
    } else {
        var blurred_linear = blurred_color_input_space;
        if (is_raw == 0u) {
            blurred_linear = srgb_to_linear(blurred_color_input_space);
        }
        let regional_dark = min(blurred_linear.r, min(blurred_linear.g, blurred_linear.b));
        let safe_dark = max(regional_dark - 0.02, 0.0);
        let mapped_depth = safe_dark / (safe_dark + 0.2);
        let depth_factor = mix(0.4, 1.0, mapped_depth);
        return mix(color, atmospheric_light, abs(amount) * 0.7 * depth_factor);
    }
}

// RapidRAW 68504f7f8: src-tauri/src/shaders/shader.wgsl (`ca_load_linear`,
// `sample_ca_bilinear`, `apply_ca_correction`): red and blue are sampled
// bilinearly at the shifted position instead of at the rounded whole pixel, so
// a shift under half a pixel takes effect and larger ones no longer step. Taps
// are linearised before mixing, as upstream does. Edits made before the fringe
// rule (mods/highlight_rule.rs) read the rounded position, where every weight is
// 0: the same pixels as before, through the same reads (WARP: one exit, no
// branch around the reads, and a guarded division instead of the early return
// at the centre pixel).
fn ca_load_linear(coords: vec2<i32>, max_coords: vec2<i32>, is_raw: u32) -> vec3<f32> {
    let c = textureLoad(input_texture, vec2<u32>(clamp(coords, vec2<i32>(0), max_coords)), 0).rgb;
    return select(srgb_to_linear(c), c, is_raw != 0u);
}

fn sample_ca_bilinear(position: vec2<f32>, max_coords: vec2<i32>, is_raw: u32) -> vec3<f32> {
    let p = clamp(position, vec2<f32>(0.0), vec2<f32>(max_coords));
    let lo = vec2<i32>(floor(p));
    let hi = min(lo + vec2<i32>(1), max_coords);
    let weight = p - vec2<f32>(lo);
    let top = mix(ca_load_linear(lo, max_coords, is_raw),
                  ca_load_linear(vec2<i32>(hi.x, lo.y), max_coords, is_raw), weight.x);
    let bottom = mix(ca_load_linear(vec2<i32>(lo.x, hi.y), max_coords, is_raw),
                     ca_load_linear(hi, max_coords, is_raw), weight.x);
    return mix(top, bottom, weight.y);
}

fn apply_ca_correction(coords: vec2<u32>, ca_rc: f32, ca_by: f32, is_raw: u32, by_fraction: bool) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(input_texture));
    let center = dims / 2.0;
    let current_pos = vec2<f32>(coords);
    let to_center = current_pos - center;
    let dist = length(to_center);
    // At the centre `to_center` is 0, so the shifts are 0 and the pixel itself is read.
    let dir = to_center / max(dist, 1.0e-20);
    let max_coords = vec2<i32>(dims - 1.0);

    let red_at = current_pos - dir * dist * ca_rc;
    let blue_at = current_pos - dir * dist * ca_by;
    let r = sample_ca_bilinear(select(round(red_at), red_at, by_fraction), max_coords, is_raw).r;
    let g = ca_load_linear(vec2<i32>(coords), max_coords, is_raw).g;
    let b = sample_ca_bilinear(select(round(blue_at), blue_at, by_fraction), max_coords, is_raw).b;

    return vec3<f32>(r, g, b);
}

const AGX_EPSILON: f32 = 1.0e-6;
const AGX_MIN_EV: f32 = -15.2;
const AGX_MAX_EV: f32 = 5.0;
const AGX_RANGE_EV: f32 = AGX_MAX_EV - AGX_MIN_EV;
const AGX_GAMMA: f32 = 2.4;
const AGX_SLOPE: f32 = 2.3843;
const AGX_TOE_POWER: f32 = 1.5;
const AGX_SHOULDER_POWER: f32 = 1.5;
const AGX_TOE_TRANSITION_X: f32 = 0.6060606;
const AGX_TOE_TRANSITION_Y: f32 = 0.43446;
const AGX_SHOULDER_TRANSITION_X: f32 = 0.6060606;
const AGX_SHOULDER_TRANSITION_Y: f32 = 0.43446;
const AGX_INTERCEPT: f32 = -1.0112;
const AGX_TOE_SCALE: f32 = -1.0359;
const AGX_SHOULDER_SCALE: f32 = 1.3475;
const AGX_TARGET_BLACK_PRE_GAMMA: f32 = 0.0;
const AGX_TARGET_WHITE_PRE_GAMMA: f32 = 1.0;

fn agx_sigmoid(x: f32, power: f32) -> f32 {
    return x / pow(1.0 + pow(x, power), 1.0 / power);
}

fn agx_scaled_sigmoid(x: f32, scale: f32, slope: f32, power: f32, transition_x: f32, transition_y: f32) -> f32 {
    return scale * agx_sigmoid(slope * (x - transition_x) / scale, power) + transition_y;
}

fn agx_apply_curve_channel(x: f32) -> f32 {
    var result: f32 = 0.0;
    if (x < AGX_TOE_TRANSITION_X) {
        result = agx_scaled_sigmoid(x, AGX_TOE_SCALE, AGX_SLOPE, AGX_TOE_POWER, AGX_TOE_TRANSITION_X, AGX_TOE_TRANSITION_Y);
    } else if (x <= AGX_SHOULDER_TRANSITION_X) {
        result = AGX_SLOPE * x + AGX_INTERCEPT;
    } else {
        result = agx_scaled_sigmoid(x, AGX_SHOULDER_SCALE, AGX_SLOPE, AGX_SHOULDER_POWER, AGX_SHOULDER_TRANSITION_X, AGX_SHOULDER_TRANSITION_Y);
    }
    return clamp(result, AGX_TARGET_BLACK_PRE_GAMMA, AGX_TARGET_WHITE_PRE_GAMMA);
}

fn agx_compress_gamut(c: vec3<f32>) -> vec3<f32> {
    let min_c = min(c.r, min(c.g, c.b));
    if (min_c < 0.0) {
        return c - min_c;
    }
    return c;
}

fn agx_tonemap(c: vec3<f32>) -> vec3<f32> {
    let x_relative = max(c / 0.18, vec3<f32>(AGX_EPSILON));
    let log_encoded = (log2(x_relative) - AGX_MIN_EV) / AGX_RANGE_EV;
    let mapped = clamp(log_encoded, vec3<f32>(0.0), vec3<f32>(1.0));

    var curved: vec3<f32>;
    curved.r = agx_apply_curve_channel(mapped.r);
    curved.g = agx_apply_curve_channel(mapped.g);
    curved.b = agx_apply_curve_channel(mapped.b);

    let final_color = pow(max(curved, vec3<f32>(0.0)), vec3<f32>(AGX_GAMMA));

    return final_color;
}

fn agx_full_transform(color_in: vec3<f32>) -> vec3<f32> {
    let compressed_color = agx_compress_gamut(color_in);
    let color_in_agx_space = adjustments.global.agx_pipe_to_rendering_matrix * compressed_color;
    let tonemapped_agx = agx_tonemap(color_in_agx_space);
    let final_color = adjustments.global.agx_rendering_to_pipe_matrix * tonemapped_agx;
    return final_color;
}

// Argentum: one apply_curve call site, stepping through the six curve passes:
// the luma curve on red, green and blue, then each channel's own curve, which is
// the order their version ran them in. A straight-line curve arrives with no
// points (image_processing.rs, shader_curve), so apply_curve passes the value
// through and their per-pixel is_default_curve check is gone. Six inlined curve
// walks inside the mask loop made DirectX 12's software renderer (WARP) compile
// a shader that wrote nothing at all.
fn apply_all_curves(color: vec3<f32>, src: u32) -> vec3<f32> {
    var rgb = color;
    for (var step = 0u; step < 6u; step = step + 1u) {
        let ch = select(step - 2u, 0u, step < 3u);
        let c = step % 3u;
        let v = apply_curve(select(select(rgb.b, rgb.g, c == 1u), rgb.r, c == 0u), src, ch, curve_count(src, ch));
        rgb = select(rgb, vec3<f32>(v), vec3<bool>(c == 0u, c == 1u, c == 2u));
    }
    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn get_mask_influence(mask_index: u32, coords: vec2<u32>) -> f32 {
    return textureLoad(mask_textures, vec2<i32>(coords), i32(mask_index), 0).r;
}

fn sample_lut_tetrahedral(uv: vec3<f32>) -> vec3<f32> {
    let dims = vec3<f32>(textureDimensions(lut_texture));
    let size = dims - vec3<f32>(1.0);
    let scaled = clamp(uv, vec3<f32>(0.0), vec3<f32>(1.0)) * size;
    let i_base = floor(scaled);
    let f = scaled - i_base;
    let coord0 = vec3<i32>(i_base);
    let coord1 = min(coord0 + vec3<i32>(1), vec3<i32>(dims) - vec3<i32>(1));
    let c000 = textureLoad(lut_texture, coord0, 0).rgb;
    let c111 = textureLoad(lut_texture, coord1, 0).rgb;

    var res = vec3<f32>(0.0);

    if (f.r > f.g) {
        if (f.g > f.b) {
            let c100 = textureLoad(lut_texture, vec3<i32>(coord1.x, coord0.y, coord0.z), 0).rgb;
            let c110 = textureLoad(lut_texture, vec3<i32>(coord1.x, coord1.y, coord0.z), 0).rgb;

            res = c000 * (1.0 - f.r) +
                  c100 * (f.r - f.g) +
                  c110 * (f.g - f.b) +
                  c111 * (f.b);
        } else if (f.r > f.b) {
            let c100 = textureLoad(lut_texture, vec3<i32>(coord1.x, coord0.y, coord0.z), 0).rgb;
            let c101 = textureLoad(lut_texture, vec3<i32>(coord1.x, coord0.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.r) +
                  c100 * (f.r - f.b) +
                  c101 * (f.b - f.g) +
                  c111 * (f.g);
        } else {
            let c001 = textureLoad(lut_texture, vec3<i32>(coord0.x, coord0.y, coord1.z), 0).rgb;
            let c101 = textureLoad(lut_texture, vec3<i32>(coord1.x, coord0.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.b) +
                  c001 * (f.b - f.r) +
                  c101 * (f.r - f.g) +
                  c111 * (f.g);
        }
    } else {
        if (f.b > f.g) {
            let c001 = textureLoad(lut_texture, vec3<i32>(coord0.x, coord0.y, coord1.z), 0).rgb;
            let c011 = textureLoad(lut_texture, vec3<i32>(coord0.x, coord1.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.b) +
                  c001 * (f.b - f.g) +
                  c011 * (f.g - f.r) +
                  c111 * (f.r);
        } else if (f.b > f.r) {
            let c010 = textureLoad(lut_texture, vec3<i32>(coord0.x, coord1.y, coord0.z), 0).rgb;
            let c011 = textureLoad(lut_texture, vec3<i32>(coord0.x, coord1.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.g) +
                  c010 * (f.g - f.b) +
                  c011 * (f.b - f.r) +
                  c111 * (f.r);
        } else {
            let c010 = textureLoad(lut_texture, vec3<i32>(coord0.x, coord1.y, coord0.z), 0).rgb;
            let c110 = textureLoad(lut_texture, vec3<i32>(coord1.x, coord1.y, coord0.z), 0).rgb;

            res = c000 * (1.0 - f.g) +
                  c010 * (f.g - f.r) +
                  c110 * (f.r - f.b) +
                  c111 * (f.b);
        }
    }

    return res;
}

fn apply_glow_bloom(
    color: vec3<f32>,
    blurred_color_input_space: vec3<f32>,
    amount: f32,
    is_raw: u32,
    exp: f32, bright: f32, con: f32, wh: f32
) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }

    var blurred_linear: vec3<f32>;
    if (is_raw == 1u) {
        blurred_linear = blurred_color_input_space;
    } else {
        blurred_linear = srgb_to_linear(blurred_color_input_space);
    }

    blurred_linear = apply_linear_exposure(blurred_linear, exp);
    blurred_linear = apply_filmic_exposure(blurred_linear, bright);
    blurred_linear = apply_tonal_adjustments(blurred_linear, 0.0, 0.0, is_raw, 0.0, 0.0, wh, 0.0);

    let linear_luma = get_luma(max(blurred_linear, vec3<f32>(0.0)));

    var perceptual_luma: f32;
    if (linear_luma <= 1.0) {
        perceptual_luma = pow(max(linear_luma, 0.0), 1.0 / 2.2);
    } else {
        perceptual_luma = 1.0 + pow(linear_luma - 1.0, 1.0 / 2.2);
    }

    let luma_cutoff = mix(0.75, 0.08, clamp(amount, 0.0, 1.0));

    let cutoff_fade = smoothstep(
        luma_cutoff,
        luma_cutoff + 0.15,
        perceptual_luma
    );

    let excess = max(perceptual_luma - luma_cutoff, 0.0);

    let falloff_range = 5.5;
    let normalized = excess / falloff_range;

    let bloom_intensity =
        pow(smoothstep(0.0, 1.0, normalized), 0.45);

    var bloom_color: vec3<f32>;
    if (linear_luma > 0.01) {
        let color_ratio = blurred_linear / linear_luma;
        let warm_tint = vec3<f32>(1.03, 1.0, 0.97);
        bloom_color = color_ratio * warm_tint;
    } else {
        bloom_color = vec3<f32>(1.0, 0.99, 0.98);
    }

    let luma_factor = pow(linear_luma, 0.6);

    let black_gate_width = 0.5;
    let black_gate_raw = smoothstep(0.0, black_gate_width, linear_luma);
    let black_gate = pow(black_gate_raw, 0.5);

    bloom_color *= bloom_intensity * luma_factor * cutoff_fade * black_gate;

    let current_luma = get_luma(max(color, vec3<f32>(0.0)));
    let protection = 1.0 - smoothstep(1.0, 2.2, current_luma);

    return color + bloom_color * amount * 3.8 * protection;
}

fn apply_halation(
    color: vec3<f32>,
    blurred_color_input_space: vec3<f32>,
    amount: f32,
    is_raw: u32,
    exp: f32, bright: f32, con: f32, wh: f32
) -> vec3<f32> {
    if (amount <= 0.0) { return color; }

    var blurred_linear: vec3<f32>;
    if (is_raw == 1u) {
        blurred_linear = blurred_color_input_space;
    } else {
        blurred_linear = srgb_to_linear(blurred_color_input_space);
    }

    blurred_linear = apply_linear_exposure(blurred_linear, exp);
    blurred_linear = apply_filmic_exposure(blurred_linear, bright);
    blurred_linear = apply_tonal_adjustments(blurred_linear, 0.0, 0.0, is_raw, 0.0, 0.0, wh, 0.0);

    let linear_luma = get_luma(max(blurred_linear, vec3<f32>(0.0)));

    var perceptual_luma: f32;
    if (linear_luma <= 1.0) {
        perceptual_luma = pow(max(linear_luma, 0.0), 1.0 / 2.2);
    } else {
        perceptual_luma = 1.0 + pow(linear_luma - 1.0, 1.0 / 2.2);
    }

    let luma_cutoff = mix(0.85, 0.1, clamp(amount, 0.0, 1.0));

    if (perceptual_luma <= luma_cutoff) { return color; }

    let excess = perceptual_luma - luma_cutoff;
    let range = max(1.5 - luma_cutoff, 0.1);
    let halation_mask = smoothstep(0.0, range * 0.6, excess);

    let halation_core = vec3<f32>(1.0, 0.15, 0.03);
    let halation_fringe = vec3<f32>(1.0, 0.32, 0.10);

    let intensity_blend = smoothstep(0.0, 0.7, halation_mask);
    let halation_tint = mix(halation_fringe, halation_core, intensity_blend);

    let glow_intensity = halation_mask * linear_luma;
    let halation_glow = halation_tint * glow_intensity;

    let color_luma = get_luma(max(color, vec3<f32>(0.0)));
    let desat_strength = halation_mask * 0.12;
    let affected_color = mix(color, vec3<f32>(color_luma), desat_strength);

    let contrast_reduced = mix(vec3<f32>(0.5), affected_color, 1.0 - halation_mask * 0.06);

    return contrast_reduced + halation_glow * amount * 2.5;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let out_dims = vec2<u32>(textureDimensions(output_texture));
    if (id.x >= out_dims.x || id.y >= out_dims.y) { return; }

    let full_dims = vec2<f32>(textureDimensions(input_texture));
    let scale = reference_scale(min(full_dims.x, full_dims.y));

    let absolute_coord = id.xy + vec2<u32>(adjustments.tile_offset_x, adjustments.tile_offset_y);
    let absolute_coord_i = vec2<i32>(absolute_coord);

    let ca_rc = adjustments.global.chromatic_aberration_red_cyan;
    let ca_by = adjustments.global.chromatic_aberration_blue_yellow;
    let color_from_texture = textureLoad(input_texture, absolute_coord, 0).rgb;
    let original_alpha = textureLoad(input_texture, absolute_coord, 0).a;

    var initial_linear_rgb: vec3<f32>;
    let is_raw = adjustments.global.is_raw_image;
    if (is_raw == 0u) {
        initial_linear_rgb = srgb_to_linear(color_from_texture);
    } else {
        initial_linear_rgb = color_from_texture;
    }
    // RapidRAW 68504f7f8: src-tauri/src/shaders/shader.wgsl - any non-zero
    // slider applies (the 1e-6 dead zone is gone).
    if (ca_rc != 0.0 || ca_by != 0.0) {
        initial_linear_rgb = apply_ca_correction(
            absolute_coord,
            ca_rc,
            ca_by,
            is_raw,
            adjustments.global.ag_fringe_by_fraction != 0u,
        );
    }

    var t_exposure = adjustments.global.exposure;
    var t_brightness = adjustments.global.brightness;
    var t_contrast = adjustments.global.contrast;
    var t_highlights = adjustments.global.highlights;
    var t_shadows = adjustments.global.shadows;
    var t_whites = adjustments.global.whites;
    var t_blacks = adjustments.global.blacks;
    var t_saturation = adjustments.global.saturation;
    var t_wb_log_gains = vec3<f32>(adjustments.global.wb_log_gain_l, adjustments.global.wb_log_gain_m, adjustments.global.wb_log_gain_s);
    var t_vibrance = adjustments.global.vibrance;
    var t_luma_nr = adjustments.global.luma_noise_reduction;
    var t_color_nr = adjustments.global.color_noise_reduction;
    var t_clarity = adjustments.global.clarity;
    var t_dehaze = adjustments.global.dehaze;
    var t_structure = adjustments.global.structure;
    var t_glow = adjustments.global.glow_amount;
    var t_halation = adjustments.global.halation_amount;
    var t_flare = adjustments.global.flare_amount;
    var t_sharpness = adjustments.global.sharpness;
    var t_sharp_thresh = adjustments.global.sharpness_threshold;
    var t_hue = adjustments.global.hue;

    var h0_h = adjustments.global.hsl[0].hue; var h0_s = adjustments.global.hsl[0].saturation; var h0_l = adjustments.global.hsl[0].luminance;
    var h1_h = adjustments.global.hsl[1].hue; var h1_s = adjustments.global.hsl[1].saturation; var h1_l = adjustments.global.hsl[1].luminance;
    var h2_h = adjustments.global.hsl[2].hue; var h2_s = adjustments.global.hsl[2].saturation; var h2_l = adjustments.global.hsl[2].luminance;
    var h3_h = adjustments.global.hsl[3].hue; var h3_s = adjustments.global.hsl[3].saturation; var h3_l = adjustments.global.hsl[3].luminance;
    var h4_h = adjustments.global.hsl[4].hue; var h4_s = adjustments.global.hsl[4].saturation; var h4_l = adjustments.global.hsl[4].luminance;
    var h5_h = adjustments.global.hsl[5].hue; var h5_s = adjustments.global.hsl[5].saturation; var h5_l = adjustments.global.hsl[5].luminance;
    var h6_h = adjustments.global.hsl[6].hue; var h6_s = adjustments.global.hsl[6].saturation; var h6_l = adjustments.global.hsl[6].luminance;
    var h7_h = adjustments.global.hsl[7].hue; var h7_s = adjustments.global.hsl[7].saturation; var h7_l = adjustments.global.hsl[7].luminance;

    for (var i = 0u; AG_MASKS && i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let m = adjustments.mask_adjustments[i];

            t_exposure += m.exposure * influence;
            t_brightness += m.brightness * influence;
            t_contrast += m.contrast * influence;
            // A new edit's mask Shadows and Highlights through Camera Raw's mask
            // curve (ag_mask_tone, RAWmakase 992eabdc), before the influence.
            let mask_tone = adjustments.global.ag_local_tone.mask_tone != 0u;
            t_highlights += select(m.highlights, ag_mask_tone(m.highlights), mask_tone) * influence;
            t_shadows += select(m.shadows, ag_mask_tone(m.shadows), mask_tone) * influence;
            t_whites += m.whites * influence;
            t_blacks += m.blacks * influence;

            t_saturation += m.saturation * influence;
            t_wb_log_gains += vec3<f32>(m.wb_log_gain_l, m.wb_log_gain_m, m.wb_log_gain_s) * influence;
            t_vibrance += m.vibrance * influence;

            t_luma_nr += m.luma_noise_reduction * influence;
            t_color_nr += m.color_noise_reduction * influence;
            t_clarity += m.clarity * influence;
            t_dehaze += m.dehaze * influence;
            t_structure += m.structure * influence;

            t_glow += m.glow_amount * influence;
            t_halation += m.halation_amount * influence;
            t_flare += m.flare_amount * influence;
            t_hue += m.hue * influence;
            t_sharpness += m.sharpness * influence;

            h0_h += m.hsl[0].hue * influence; h0_s += m.hsl[0].saturation * influence; h0_l += m.hsl[0].luminance * influence;
            h1_h += m.hsl[1].hue * influence; h1_s += m.hsl[1].saturation * influence; h1_l += m.hsl[1].luminance * influence;
            h2_h += m.hsl[2].hue * influence; h2_s += m.hsl[2].saturation * influence; h2_l += m.hsl[2].luminance * influence;
            h3_h += m.hsl[3].hue * influence; h3_s += m.hsl[3].saturation * influence; h3_l += m.hsl[3].luminance * influence;
            h4_h += m.hsl[4].hue * influence; h4_s += m.hsl[4].saturation * influence; h4_l += m.hsl[4].luminance * influence;
            h5_h += m.hsl[5].hue * influence; h5_s += m.hsl[5].saturation * influence; h5_l += m.hsl[5].luminance * influence;
            h6_h += m.hsl[6].hue * influence; h6_s += m.hsl[6].saturation * influence; h6_l += m.hsl[6].luminance * influence;
            h7_h += m.hsl[7].hue * influence; h7_s += m.hsl[7].saturation * influence; h7_l += m.hsl[7].luminance * influence;
        }
    }

    let final_hsl = HslBands(
        vec4<f32>(h0_h, h1_h, h2_h, h3_h), vec4<f32>(h4_h, h5_h, h6_h, h7_h),
        vec4<f32>(h0_s, h1_s, h2_s, h3_s), vec4<f32>(h4_s, h5_s, h6_s, h7_s),
        vec4<f32>(h0_l, h1_l, h2_l, h3_l), vec4<f32>(h4_l, h5_l, h6_l, h7_l)
    );

    // Argentum: the global amounts ran before sharpening when they were on
    // (mods/denoise_gpu.rs) and arrive here as 0; a mask adds its own here.
    initial_linear_rgb = apply_noise_reduction(
        initial_linear_rgb, absolute_coord_i,
        t_luma_nr, t_color_nr, nr_res_factor(scale), is_raw
    );

    let sharpness_blurred = textureLoad(sharpness_blur_texture, id.xy, 0).rgb;
    let tonal_blurred = textureLoad(tonal_blur_texture, id.xy, 0).rgb;
    let clarity_blurred = textureLoad(clarity_blur_texture, id.xy, 0).rgb;
    let structure_blurred = textureLoad(structure_blur_texture, id.xy, 0).rgb;

    var locally_contrasted_rgb = initial_linear_rgb;

    locally_contrasted_rgb = apply_sharpen(
        locally_contrasted_rgb,
        sharpness_blurred, tonal_blurred,
        absolute_coord_i, t_sharpness, t_sharp_thresh, is_raw
    );

    let gf = sample_gf_coeffs(absolute_coord);
    let gf_luma = max(get_luma(max(locally_contrasted_rgb, vec3<f32>(0.0))), GF_LUMA_FLOOR);
    let gf_i = log2(gf_luma);
    let detail_clarity = gf_i - (gf.x * gf_i + gf.y);
    var detail_structure = 0.0;
    if (t_structure != 0.0) {
        let gf_s = sample_gf_tex(gf_dehaze_texture, absolute_coord).xy;
        detail_structure = gf_i - (gf_s.x * gf_i + gf_s.y);
    }

    var lc_gate = smoothstep(GF_NOISE_LO, GF_NOISE_HI, gf_luma);
    if (is_raw == 0u) {
        lc_gate *= 1.0 - smoothstep(0.9, 1.0, gf_luma);
    }

    let clarity_total = t_clarity + centre_clarity_strength(adjustments.global.centre, vec2<f32>(adjustments.global.centre_x, adjustments.global.centre_y), absolute_coord_i);
    let structure_smooth = clamp(-t_structure, 0.0, 1.0);
    let clarity_overlap = select(1.0, 1.0 - structure_smooth, clarity_total < 0.0);
    let clarity_term = shape_detail_gf(detail_clarity)
                       * clarity_total * clarity_overlap
                       * select(GF_NEG_GAIN, GF_CLARITY_GAIN, clarity_total > 0.0);
    let structure_term = shape_detail_gf(detail_structure)
                       * t_structure * select(GF_NEG_GAIN, GF_STRUCTURE_GAIN, t_structure > 0.0);

    let lc_log_gain = clarity_term * select(lc_gate, 1.0, clarity_total < 0.0)
                    + structure_term * select(lc_gate, 1.0, t_structure < 0.0);
    locally_contrasted_rgb *= exp2(lc_log_gain);

    var processed_rgb = apply_linear_exposure(locally_contrasted_rgb, t_exposure);

    if (t_glow > 0.0) {
        processed_rgb = apply_glow_bloom(
            processed_rgb, structure_blurred, t_glow, is_raw,
            t_exposure, t_brightness, t_contrast, t_whites
        );
    }
    if (t_halation > 0.0) {
        processed_rgb = apply_halation(
            processed_rgb, clarity_blurred, t_halation, is_raw,
            t_exposure, t_brightness, t_contrast, t_whites
        );
    }
    if (t_flare > 0.0) {
        let uv = vec2<f32>(absolute_coord) / full_dims;
        var flare_color = textureSampleLevel(flare_texture, flare_sampler, uv, 0.0).rgb;
        flare_color *= 1.4;
        flare_color = flare_color * flare_color;
        let linear_luma = get_luma(max(processed_rgb, vec3<f32>(0.0)));
        var perceptual_luma: f32;
        if (linear_luma <= 1.0) {
            perceptual_luma = pow(max(linear_luma, 0.0), 1.0 / 2.2);
        } else {
            perceptual_luma = 1.0 + pow(linear_luma - 1.0, 1.0 / 2.2);
        }
        let protection = 1.0 - smoothstep(0.7, 1.8, perceptual_luma);
        processed_rgb += flare_color * t_flare * protection;
    }

    let ag_dehaze = ag_take_dehaze(&t_dehaze);  // Argentum: Dehaze by RAWmakase's rule, see modules.wgsl
    let ag_blacks = ag_take_blacks(&t_blacks);  // Argentum: negative Blacks by Camera Raw's response, see modules.wgsl
    let ag_whites = ag_take_whites(&t_whites);  // Argentum: positive Whites by Camera Raw's response, see modules.wgsl
    var dehaze_dark = 0.0;
    if (t_dehaze > 0.0) {
        dehaze_dark = refined_dark_channel(absolute_coord, is_raw);
    }
    var composite_rgb_linear = apply_dehaze(processed_rgb, structure_blurred, dehaze_dark, is_raw, t_dehaze);
    composite_rgb_linear = ag_stage_scene_linear(composite_rgb_linear, adjustments.global.ag_profile_row0, adjustments.global.ag_profile_row1, adjustments.global.ag_profile_row2);  // Argentum: the single anchor, see modules.wgsl
    composite_rgb_linear = apply_white_balance(composite_rgb_linear, t_wb_log_gains);
    composite_rgb_linear = apply_centre_tonal_and_color(composite_rgb_linear, adjustments.global.centre, vec2<f32>(adjustments.global.centre_x, adjustments.global.centre_y), absolute_coord_i);
    composite_rgb_linear = ag_stage_local_tone(composite_rgb_linear, absolute_coord, &t_shadows, &t_highlights, t_exposure, ag_dehaze, ag_whites, ag_blacks);  // Argentum: the local tone anchor, see modules.wgsl
    var tonal_log_detail = 0.0;
    var tonal_mid_detail = 0.0;
    if (t_shadows != 0.0 || t_blacks != 0.0 || t_highlights != 0.0 || t_whites != 0.0) {
        tonal_log_detail = (gf_i - (gf.z * gf_i + gf.w)) + lc_log_gain;
        let gf_broad = sample_gf_tex(gf_dehaze_texture, absolute_coord).xy;
        tonal_mid_detail = (gf.z * gf_i + gf.w) - (gf_broad.x * gf_i + gf_broad.y);
    }
    composite_rgb_linear = apply_tonal_adjustments(composite_rgb_linear, tonal_log_detail, tonal_mid_detail, is_raw, t_contrast, t_shadows, t_whites, t_blacks);
    composite_rgb_linear = apply_highlights_adjustment(composite_rgb_linear, tonal_log_detail, tonal_mid_detail, is_raw, t_highlights);
    composite_rgb_linear = apply_color_calibration(composite_rgb_linear, adjustments.global.color_calibration);
    composite_rgb_linear = apply_hsl_panel(composite_rgb_linear, final_hsl, absolute_coord_i);
    composite_rgb_linear = apply_hue_shift(composite_rgb_linear, t_hue);
    composite_rgb_linear = apply_creative_color(composite_rgb_linear, t_saturation, t_vibrance);
    composite_rgb_linear = ag_stage_color(composite_rgb_linear);  // Argentum: the colour anchor, see modules.wgsl

    composite_rgb_linear = apply_color_grading(
        composite_rgb_linear,
        adjustments.global.color_grading_shadows,
        adjustments.global.color_grading_midtones,
        adjustments.global.color_grading_highlights,
        adjustments.global.color_grading_global,
        adjustments.global.color_grading_blending,
        adjustments.global.color_grading_balance
    );

    for (var i = 0u; AG_MASKS && i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let m = adjustments.mask_adjustments[i];
            let mask_graded = apply_color_grading(
                composite_rgb_linear,
                m.color_grading_shadows, m.color_grading_midtones, m.color_grading_highlights, m.color_grading_global, m.color_grading_blending, m.color_grading_balance
            );
            composite_rgb_linear = mix(composite_rgb_linear, mask_graded, influence);
        }
    }

    if (adjustments.global.vignette_amount != 0.0) {
        let full_dims_f = vec2<f32>(textureDimensions(input_texture));
        let coord_f = vec2<f32>(absolute_coord);
        let v_amount = adjustments.global.vignette_amount;
        let v_mid = adjustments.global.vignette_midpoint;
        let v_round = 1.0 - adjustments.global.vignette_roundness;
        let v_feather = adjustments.global.vignette_feather * 0.5;
        let aspect = full_dims_f.y / full_dims_f.x;
        let v_center = vec2<f32>(adjustments.global.vignette_center_x, adjustments.global.vignette_center_y);
        let uv_centered = (coord_f / full_dims_f - v_center) * 2.0;
        let uv_round = sign(uv_centered) * pow(abs(uv_centered), vec2<f32>(v_round, v_round));
        let d = length(uv_round * vec2<f32>(1.0, aspect)) * 0.5;
        let vignette_mask = smoothstep(v_mid - v_feather, v_mid + v_feather, d);
        if (v_amount < 0.0) {
            composite_rgb_linear *= (1.0 + v_amount * vignette_mask);
        } else {
            composite_rgb_linear = mix(composite_rgb_linear, vec3<f32>(1.0), v_amount * vignette_mask);
        }
    }

    // Argentum: the display chain runs once for the picture and, when the render judges
    // it (mods/judge.rs), once more for the same picture in ProPhoto, which ends in
    // Melissa RGB for the clipping views and the histogram. One loop, so the chain is
    // in the shader once. `judging` changes only where a step takes the picture and
    // hands it on (ag_judged_linear, ag_judged_srgb in modules.wgsl).
    var final_rgb: vec3<f32>;
    var ag_lut_input: vec3<f32>;  // Argentum: what a LUT after the Curves is handed, for the white and black point views, see modules.wgsl
    var ag_judged: vec3<f32>;
    let ag_judging = AG_JUDGE && adjustments.global.ag_judge.on != 0u;
    let ag_passes = select(1u, 2u, ag_judging);
    for (var ag_pass = 0u; ag_pass < ag_passes; ag_pass = ag_pass + 1u) {
        let judging = ag_pass == 1u;
        let tone_in = ag_judged_linear(composite_rgb_linear, judging);

        var default_tonemapped: vec3<f32>;
        if (adjustments.global.tonemapper_mode == 1u) {
            default_tonemapped = ag_judged_srgb(agx_full_transform(composite_rgb_linear), judging);
        } else if (is_raw == 1u) {
            var srgb_emulated = linear_to_srgb(tone_in);
            const BRIGHTNESS_GAMMA: f32 = 1.1;
            srgb_emulated = pow(srgb_emulated, vec3<f32>(1.0 / BRIGHTNESS_GAMMA));
            const CONTRAST_MIX: f32 = 0.75;
            let contrast_curve = srgb_emulated * srgb_emulated * (3.0 - 2.0 * srgb_emulated);
            default_tonemapped = mix(srgb_emulated, contrast_curve, CONTRAST_MIX);
        } else {
            default_tonemapped = linear_to_srgb(tone_in);
        }
        default_tonemapped = ag_stage_tone(default_tonemapped, composite_rgb_linear, judging);  // Argentum: the tone anchor, see modules.wgsl
        var base_srgb: vec3<f32>;
        let is_scene_lut = (adjustments.global.has_lut == 1u && adjustments.global.lut_is_scene_referred == 1u);

        if (is_scene_lut) {
            let vlog_encoded = linear_to_vlog(ag_film_lut_input(composite_rgb_linear));  // Argentum: what the film look declares, see modules.wgsl
            let lut_color = ag_judged_srgb(sample_lut_tetrahedral(vlog_encoded), judging);
            base_srgb = mix(default_tonemapped, lut_color, adjustments.global.lut_intensity);
        } else {
            base_srgb = default_tonemapped;
        }

        base_srgb = apply_filmic_exposure(base_srgb, t_brightness);

        var pass_rgb = apply_all_curves(base_srgb, CURVE_SRC_GLOBAL);

        for (var i = 0u; AG_MASKS && i < adjustments.mask_count; i = i + 1u) {
            let influence = get_mask_influence(i, absolute_coord);
            if (influence > 0.001) {
                let mask_curved_srgb = apply_all_curves(pass_rgb, i);
                pass_rgb = mix(pass_rgb, mask_curved_srgb, influence);
            }
        }

        let lut_input = pass_rgb;
        if (adjustments.global.has_lut == 1u && adjustments.global.lut_is_scene_referred == 0u) {
            // The judged pass is handed the LUT's colour for the picture's own input.
            let lut_color = ag_judged_srgb(sample_lut_tetrahedral(select(pass_rgb, ag_lut_input, judging)), judging);
            pass_rgb = mix(pass_rgb, lut_color, adjustments.global.lut_intensity);
        }
        pass_rgb = ag_stage_grade(pass_rgb, absolute_coord);  // Argentum: the grading anchor, see modules.wgsl

        if (adjustments.global.grain_amount > 0.0) {
            let coord = vec2<f32>(absolute_coord_i);
            let amount = adjustments.global.grain_amount * 0.5;
            let grain_frequency = (1.0 / max(adjustments.global.grain_size, 0.1)) / scale;
            let roughness = adjustments.global.grain_roughness;
            let luma = max(0.0, get_luma(pass_rgb));
            let luma_mask = smoothstep(0.0, 0.15, luma) * (1.0 - smoothstep(0.6, 1.0, luma));
            let base_coord = coord * grain_frequency;
            let rough_coord = coord * grain_frequency * 0.6;
            let noise_base = gradient_noise(base_coord);
            let noise_rough = gradient_noise(rough_coord + vec2<f32>(5.2, 1.3));
            let noise_val = mix(noise_base, noise_rough, roughness);
            pass_rgb += vec3<f32>(noise_val) * amount * luma_mask;
        }

        if (judging) {
            ag_judged = pass_rgb;
        } else {
            final_rgb = pass_rgb;
            ag_lut_input = lut_input;
        }
    }
    if (!ag_judging) {
        ag_judged = final_rgb;
    }
    ag_count_judged(id.xy, absolute_coord, ag_judged);  // Argentum: the histogram, see modules.wgsl

    final_rgb = ag_stage_display(final_rgb, adjustments.global.show_clipping, absolute_coord, composite_rgb_linear, ag_lut_input, ag_judged);  // Argentum: the display-referred anchor, see modules.wgsl

    // upstream #1466
    if (!HIGH_PRECISION_OUTPUT) {
        let dither_amount = 1.0 / 255.0;
        final_rgb += dither(id.xy) * dither_amount;
    }
    // end upstream #1466

    textureStore(output_texture, id.xy, vec4<f32>(clamp(final_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), original_alpha));
}
