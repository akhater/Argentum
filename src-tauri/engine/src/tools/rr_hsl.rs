//! HSL panel: RapidRAW's colour mixer, as the app runs it.
//!
//! Eight colour bands (red, orange, yellow, green, aqua, blue, purple,
//! magenta), each with a hue, a saturation and a luminance slider. A pixel's
//! own hue says how much of each band applies; the bands' shares are
//! normalised and weighted by how saturated the pixel is, and the three sums
//! move its hue, saturation and luminance. Greys are left alone.
//!
//! From the app @ c3c07e2eb: `apply_hsl_panel` and its helpers in
//! `src-tauri/src/shaders/shader.wgsl`, run in the pixel pass as written but
//! for the names (see the WGSL), and the sliders' scale (`SCALES` in
//! `src-tauri/src/image_processing.rs`). The settings are the app's slider
//! values, -100 to 100.
//!
//! The app's function also takes the pixel's coordinates and never reads
//! them (no dither, no noise: `coords_i` is unused in its body), so this
//! copy does not take them.
//!
//! The app's shader calls it after the colour calibration and before the hue
//! shift. The eight bands arrive as the shader's six `vec4`s: hue, saturation
//! and luminance, bands 0-3 then 4-7. Masks add: the app sums each band's
//! three values over the masks' shares.

use serde::{Deserialize, Serialize};

use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

/// The app's slider value that means a hue of 0.3 degrees of shift (`SCALES`:
/// `hsl_hue_multiplier`).
const HUE_MULTIPLIER: f32 = 0.3;
/// The app's slider values that mean a factor of 1 (`SCALES`).
const SATURATION_SCALE: f32 = 100.0;
const LUMINANCE_SCALE: f32 = 100.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub red_hue: f32,
    pub red_saturation: f32,
    pub red_luminance: f32,
    pub orange_hue: f32,
    pub orange_saturation: f32,
    pub orange_luminance: f32,
    pub yellow_hue: f32,
    pub yellow_saturation: f32,
    pub yellow_luminance: f32,
    pub green_hue: f32,
    pub green_saturation: f32,
    pub green_luminance: f32,
    pub aqua_hue: f32,
    pub aqua_saturation: f32,
    pub aqua_luminance: f32,
    pub blue_hue: f32,
    pub blue_saturation: f32,
    pub blue_luminance: f32,
    pub purple_hue: f32,
    pub purple_saturation: f32,
    pub purple_luminance: f32,
    pub magenta_hue: f32,
    pub magenta_saturation: f32,
    pub magenta_luminance: f32,
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("red_hue").range(-100.0, 100.0).step(1.0),
        Field::new("red_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("red_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("orange_hue").range(-100.0, 100.0).step(1.0),
        Field::new("orange_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("orange_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("yellow_hue").range(-100.0, 100.0).step(1.0),
        Field::new("yellow_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("yellow_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("green_hue").range(-100.0, 100.0).step(1.0),
        Field::new("green_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("green_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("aqua_hue").range(-100.0, 100.0).step(1.0),
        Field::new("aqua_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("aqua_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("blue_hue").range(-100.0, 100.0).step(1.0),
        Field::new("blue_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("blue_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("purple_hue").range(-100.0, 100.0).step(1.0),
        Field::new("purple_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("purple_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("magenta_hue").range(-100.0, 100.0).step(1.0),
        Field::new("magenta_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("magenta_luminance").range(-100.0, 100.0).step(1.0),
    ];
}

impl Settings {
    /// The eight bands' values, one row per band: hue, saturation, luminance.
    fn bands(&self) -> [[f32; 3]; 8] {
        [
            [self.red_hue, self.red_saturation, self.red_luminance],
            [self.orange_hue, self.orange_saturation, self.orange_luminance],
            [self.yellow_hue, self.yellow_saturation, self.yellow_luminance],
            [self.green_hue, self.green_saturation, self.green_luminance],
            [self.aqua_hue, self.aqua_saturation, self.aqua_luminance],
            [self.blue_hue, self.blue_saturation, self.blue_luminance],
            [self.purple_hue, self.purple_saturation, self.purple_luminance],
            [self.magenta_hue, self.magenta_saturation, self.magenta_luminance],
        ]
    }
}

#[derive(Default)]
pub struct RrHsl;

impl Tool for RrHsl {
    const ID: &'static str = "rr_hsl";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 6,
        detail: false,
        masks: Masks::Additive,
        data: 0,
    });
    type Settings = Settings;

    /// The shader's `HslBands`: hue, saturation, luminance, each as two
    /// `vec4`s (bands 0-3, bands 4-7), in the app's units: the hue slider
    /// times 0.3, the others over 100.
    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        let bands = settings.bands();
        if bands.iter().flatten().all(|v| *v == 0.0) {
            return None;
        }
        let mut out = vec![[0.0f32; 4]; 6];
        for (i, [hue, saturation, luminance]) in bands.into_iter().enumerate() {
            let (half, lane) = (i / 4, i % 4);
            out[half][lane] = hue * HUE_MULTIPLIER;
            out[2 + half][lane] = saturation / SATURATION_SCALE;
            out[4 + half][lane] = luminance / LUMINANCE_SCALE;
        }
        Some(out)
    }
}

const WGSL: &str = r#"
// apply_hsl_panel and its helpers, src-tauri/src/shaders/shader.wgsl @ c3c07e2eb
// (RapidRAW, with Argentum's two-vec4 bands), as written there, but for:
// every name is prefixed rr_hsl_ so the app's own can sit beside them;
// HSL_RANGES' table is written out as the constants it holds; and the unused
// coordinates parameter is left out.
struct rr_hsl_bands {
    hue_lo: vec4<f32>, hue_hi: vec4<f32>,
    sat_lo: vec4<f32>, sat_hi: vec4<f32>,
    lum_lo: vec4<f32>, lum_hi: vec4<f32>,
}

fn rr_hsl_influence4(hue: f32, center: vec4<f32>, width: vec4<f32>) -> vec4<f32> {
    let d = abs(vec4<f32>(hue) - center);
    let dist = min(d, vec4<f32>(360.0) - d);
    const sharpness = 1.5;
    let falloff = dist / (width * 0.5);
    return exp(-sharpness * falloff * falloff);
}

/// The eight lanes added in band order, as their loop added them.
fn rr_hsl_sum_bands(lo: vec4<f32>, hi: vec4<f32>) -> f32 {
    return ((((((lo.x + lo.y) + lo.z) + lo.w) + hi.x) + hi.y) + hi.z) + hi.w;
}

fn rr_hsl_panel(color: vec3<f32>, bands: rr_hsl_bands) -> vec3<f32> {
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

    // HSL_RANGES: Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta.
    let raw_lo = rr_hsl_influence4(
        original_hue,
        vec4<f32>(358.0, 25.0, 60.0, 115.0),
        vec4<f32>(35.0, 45.0, 40.0, 90.0),
    );
    let raw_hi = rr_hsl_influence4(
        original_hue,
        vec4<f32>(180.0, 225.0, 280.0, 330.0),
        vec4<f32>(60.0, 60.0, 55.0, 50.0),
    );
    let total_raw_influence = rr_hsl_sum_bands(raw_lo, raw_hi);

    let norm_lo = raw_lo / total_raw_influence;
    let norm_hi = raw_hi / total_raw_influence;
    let hue_sat_lo = norm_lo * saturation_mask;
    let hue_sat_hi = norm_hi * saturation_mask;
    let luma_lo = norm_lo * luminance_weight;
    let luma_hi = norm_hi * luminance_weight;

    let total_hue_shift = rr_hsl_sum_bands(bands.hue_lo * 2.0 * hue_sat_lo, bands.hue_hi * 2.0 * hue_sat_hi);
    let total_sat_multiplier = rr_hsl_sum_bands(bands.sat_lo * hue_sat_lo, bands.sat_hi * hue_sat_hi);
    let total_lum_adjust = rr_hsl_sum_bands(bands.lum_lo * luma_lo, bands.lum_hi * luma_hi);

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

fn rr_hsl(c: vec3<f32>, px: Px) -> vec3<f32> {
    let bands = rr_hsl_bands(
        ag_param(px.p), ag_param(px.p + 1u),
        ag_param(px.p + 2u), ag_param(px.p + 3u),
        ag_param(px.p + 4u), ag_param(px.p + 5u),
    );
    return rr_hsl_panel(c, bands);
}
"#;
