// The tone sliders on one pixel: RapidRAW's, from
// src-tauri/src/shaders/shader.wgsl @ c786c146. `rr_basic_tone_shape`,
// `rr_basic_tone_tonal` and `rr_basic_tone_highlights` are
// `shape_detail`, `apply_tonal_adjustments` and `apply_highlights_adjustment`
// as written, with RapidRAW 1.6.7's Highlights fix (faf039cf) and Whites range
// (9fc41e4a) as the app has them, under names of the tool's own.
//
// `rr_basic_tone_apply` is the app's two calls, one after the other, on the
// values the host hands: the detail (`local`, `mid`) and the sliders as
// the shader takes them (`con`, `sh`, `wh`, `bl`, `hi`). The app's are what
// the earlier pieces leave (Shadows and Highlights after the local tone
// anchor, Whites and Blacks after `ag_take_whites` and `ag_take_blacks`) and
// its detail is its own, so the app calls this function itself, per pixel.
// `rr_basic_tone` is the tool's own call in the engine's pass: its sliders
// are the parameters and its detail is `ag_tonal_detail`, which the host
// defines (the engine's pass measures it with a guided filter of its input).

const RR_BASIC_TONE_REINJECT_SIGMA: f32 = 0.8;

fn rr_basic_tone_shape(d: f32, sigma: f32) -> f32 {
    let x = d / sigma;
    return d / (1.0 + x * x);
}

fn rr_basic_tone_tonal(
    color: vec3<f32>,
    local_log_detail: f32,
    mid_log_detail: f32,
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
        rgb *= exp2(rr_basic_tone_shape(mid_log_detail, RR_BASIC_TONE_REINJECT_SIGMA) * w_amount * 4.0);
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
        rgb *= exp2(rr_basic_tone_shape(mid_log_detail, RR_BASIC_TONE_REINJECT_SIGMA) * lift_structure);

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

fn rr_basic_tone_highlights(
    color_in: vec3<f32>,
    local_log_detail: f32,
    mid_log_detail: f32,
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
        let structure_gain = rr_basic_tone_shape(mid_log_detail, RR_BASIC_TONE_REINJECT_SIGMA) * k * 0.6;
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


// The app's two calls in the order its `main` makes them.
fn rr_basic_tone_apply(
    c: vec3<f32>,
    local_detail: f32,
    mid_detail: f32,
    con: f32,
    sh: f32,
    wh: f32,
    bl: f32,
    hi: f32,
) -> vec3<f32> {
    let toned = rr_basic_tone_tonal(c, local_detail, mid_detail, con, sh, wh, bl);
    return rr_basic_tone_highlights(toned, local_detail, mid_detail, hi);
}

fn rr_basic_tone(c: vec3<f32>, px: Px) -> vec3<f32> {
    // Contrast, shadows, whites, blacks; then highlights.
    let a = ag_param(px.p);
    let highlights = ag_param(px.p + 1u).x;
    var detail = vec2<f32>(0.0);
    if (a.y != 0.0 || a.w != 0.0 || highlights != 0.0 || a.z != 0.0) {
        detail = ag_tonal_detail(px);
    }
    return rr_basic_tone_apply(c, detail.x, detail.y, a.x, a.y, a.z, a.w, highlights);
}
