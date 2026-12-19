//! Colour calibration: RapidRAW's, as the app runs it.
//!
//! Moves where each of the camera's three primaries sits (hue) and how
//! saturated each is (saturation), and tints the shadows. The hue sliders
//! mix a primary into its neighbours with a 3 x 3 matrix on linear colour;
//! each primary's saturation then acts in proportion to how much of that
//! primary a pixel holds; the shadow tint warms or cools the darkest tones.
//!
//! From the app @ c3c07e2eb: `apply_color_calibration` and its
//! `ColorCalibrationSettings` in `src-tauri/src/shaders/shader.wgsl`, run in
//! the pixel pass as written but for the names (see the WGSL), and the
//! sliders' scales (`SCALES` in `src-tauri/src/image_processing.rs`). The
//! settings are the app's slider values, -100 to 100.
//!
//! The app's shader calls it first of the colour tools, before the HSL panel,
//! the hue shift and `apply_creative_color`, so it sits right before
//! `rr_hsl`. It is global only: the app's masks carry no calibration, so the
//! tool takes no mask share (`Masks::None`).

use serde::{Deserialize, Serialize};

use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

/// The app's slider value that means 1 for the three hue sliders and the
/// shadow tint (`SCALES`: `color_calibration_hue`).
const HUE_SCALE: f32 = 400.0;
/// The app's slider value that means a factor of 1 for the saturation
/// sliders (`SCALES`: `color_calibration_saturation`).
const SATURATION_SCALE: f32 = 120.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub shadows_tint: f32,
    pub red_hue: f32,
    pub red_saturation: f32,
    pub green_hue: f32,
    pub green_saturation: f32,
    pub blue_hue: f32,
    pub blue_saturation: f32,
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("shadows_tint").range(-100.0, 100.0).step(1.0),
        Field::new("red_hue").range(-100.0, 100.0).step(1.0),
        Field::new("red_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("green_hue").range(-100.0, 100.0).step(1.0),
        Field::new("green_saturation").range(-100.0, 100.0).step(1.0),
        Field::new("blue_hue").range(-100.0, 100.0).step(1.0),
        Field::new("blue_saturation").range(-100.0, 100.0).step(1.0),
    ];
}

#[derive(Default)]
pub struct RrColorCalibration;

impl Tool for RrColorCalibration {
    const ID: &'static str = "rr_color_calibration";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 2,
        detail: false,
        masks: Masks::None,
        data: 0,
    });
    type Settings = Settings;

    /// The shader's `ColorCalibrationSettings`, in its field order and the
    /// app's units: the tint and the hues over 400, the saturations over 120.
    fn pixel_params(&self, s: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        let packed = vec![
            [
                s.shadows_tint / HUE_SCALE,
                s.red_hue / HUE_SCALE,
                s.red_saturation / SATURATION_SCALE,
                s.green_hue / HUE_SCALE,
            ],
            [
                s.green_saturation / SATURATION_SCALE,
                s.blue_hue / HUE_SCALE,
                s.blue_saturation / SATURATION_SCALE,
                0.0,
            ],
        ];
        packed.iter().flatten().any(|v| *v != 0.0).then_some(packed)
    }
}

const WGSL: &str = r#"
// apply_color_calibration and ColorCalibrationSettings,
// src-tauri/src/shaders/shader.wgsl @ c3c07e2eb (RapidRAW), as written
// there, but for the names, which carry rr_calibration_ so the app's own
// can sit beside them.
struct rr_calibration_settings {
    shadows_tint: f32,
    red_hue: f32,
    red_saturation: f32,
    green_hue: f32,
    green_saturation: f32,
    blue_hue: f32,
    blue_saturation: f32,
    _pad1: f32,
}

fn rr_calibration_apply(color: vec3<f32>, cal: rr_calibration_settings) -> vec3<f32> {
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

fn rr_color_calibration(c: vec3<f32>, px: Px) -> vec3<f32> {
    let a = ag_param(px.p);
    let b = ag_param(px.p + 1u);
    return rr_calibration_apply(c, rr_calibration_settings(a.x, a.y, a.z, a.w, b.x, b.y, b.z, b.w));
}
"#;
