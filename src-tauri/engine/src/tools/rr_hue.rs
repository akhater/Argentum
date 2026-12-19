//! Hue: RapidRAW's, as the app runs it.
//!
//! Turns every pixel's hue round the colour wheel by the slider's number of
//! degrees, in sRGB's HSV, keeping its saturation and value.
//!
//! From the app @ c3c07e2eb: `apply_hue_shift` in
//! `src-tauri/src/shaders/shader.wgsl`, run in the pixel pass as written.
//! The slider is in degrees, -180 to 180, and the app's scale for it is 1
//! (`get_val("color", "hue", 1.0, None)` in `src-tauri/src/image_processing.rs`).
//!
//! The app's shader calls it after the colour calibration and the HSL panel
//! and before `apply_creative_color`, so it sits right before `rr_presence`.

use serde::{Deserialize, Serialize};

use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Degrees round the wheel.
    pub hue: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { hue: 0.0 }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[Field::new("hue").range(-180.0, 180.0).step(1.0)];
}

#[derive(Default)]
pub struct RrHue;

impl Tool for RrHue {
    const ID: &'static str = "rr_hue";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Basic;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 1,
        detail: false,
        masks: Masks::Additive,
        data: 0,
    });
    type Settings = Settings;

    /// The shift in degrees, as the shader takes it.
    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        (settings.hue != 0.0).then(|| vec![[settings.hue, 0.0, 0.0, 0.0]])
    }
}

const WGSL: &str = r#"
// apply_hue_shift (here rr_hue_shift, so the app's own can sit beside it),
// src-tauri/src/shaders/shader.wgsl @ c3c07e2eb
// (RapidRAW), as written there.
fn rr_hue_shift(color: vec3<f32>, shift_degrees: f32) -> vec3<f32> {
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

fn rr_hue(c: vec3<f32>, px: Px) -> vec3<f32> {
    let a = ag_param(px.p);
    return rr_hue_shift(c, a.x);
}
"#;
