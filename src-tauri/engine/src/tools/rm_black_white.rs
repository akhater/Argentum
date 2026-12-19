//! Black & white by the rule: the grey Camera Raw makes of each colour,
//! measured (`rm_black_white.rs` of the engine), with each of Lightroom's
//! eight bands' slider on top.
//!
//! The mix becomes, once per edit, a grid of 36 hues x 6 saturations x 6 values
//! (`rm_black_white::gray_grid`, 1,296 values): for each cell, log2 of the grey's
//! luminance over the colour's. It is the tool's data (`Tool::pixel_data`): the
//! pass reads the grid through `ag_data`, so nothing is measured on the photo.
//! The shader function is the app's `rm_gray`, in `src-tauri/src/shaders/modules.wgsl`,
//! with `ag_stage_color`'s `vec3(rm_gray(color))` (the colour is linear sRGB).
//!
//! The app's Auto mix (`mods/black_white.rs` `auto`) measures the open photo once,
//! when the user asks, and writes the eight bands into the edit: it is not part of
//! the render, so the tool takes the bands as they stand.
//!
//! In the app's shader B&W runs last in the Color anchor, after the colour
//! controls and before Color Grading; the app leaves those controls out of the
//! render while B&W is on (`leave_out_colour_controls`), which the host does as it
//! does today.
//!
//! Masks: `Masks::None`: B&W is the photo's, the app's masks carry none.

use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::rm_black_white::{BANDS, CELLS, gray_grid};
use crate::{Context, Data, Field, Masks, Pixel, Section, Stage, Tool};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether the photo is black and white; at a zero mix it still is.
    pub enabled: bool,
    pub reds: f32,
    pub oranges: f32,
    pub yellows: f32,
    pub greens: f32,
    pub aquas: f32,
    pub blues: f32,
    pub purples: f32,
    pub magentas: f32,
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("enabled"),
        Field::new("reds").range(-100.0, 100.0).step(1.0),
        Field::new("oranges").range(-100.0, 100.0).step(1.0),
        Field::new("yellows").range(-100.0, 100.0).step(1.0),
        Field::new("greens").range(-100.0, 100.0).step(1.0),
        Field::new("aquas").range(-100.0, 100.0).step(1.0),
        Field::new("blues").range(-100.0, 100.0).step(1.0),
        Field::new("purples").range(-100.0, 100.0).step(1.0),
        Field::new("magentas").range(-100.0, 100.0).step(1.0),
    ];
}

impl Settings {
    /// Each band over 100, -1 to 1, in `BANDS` order.
    fn mix(&self) -> [f32; BANDS] {
        [
            self.reds,
            self.oranges,
            self.yellows,
            self.greens,
            self.aquas,
            self.blues,
            self.purples,
            self.magentas,
        ]
        .map(|v| (v / 100.0).clamp(-1.0, 1.0))
    }
}

/// The grid last made and the mix it was made for: the same mix hands the pass the
/// same `Arc`, so the pass sends it to the GPU once while the mix stays.
#[derive(Default)]
pub struct RmBlackWhite {
    grid: Mutex<Option<([u32; BANDS], Data)>>,
}

impl Tool for RmBlackWhite {
    const ID: &'static str = "rm_black_white";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 1,
        detail: false,
        masks: Masks::None,
        data: CELLS,
    });
    type Settings = Settings;

    /// One slot saying it is on; nothing when the photo is in colour.
    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        settings.enabled.then(|| vec![[1.0, 0.0, 0.0, 0.0]])
    }

    fn pixel_data(&self, settings: &Settings, _cx: &Context) -> Option<Data> {
        if !settings.enabled {
            return None;
        }
        let mix = settings.mix();
        let key = mix.map(f32::to_bits);
        let mut kept = self.grid.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((k, grid)) = kept.as_ref()
            && *k == key
        {
            return Some(grid.clone());
        }
        let grid = Arc::new(gray_grid(mix));
        *kept = Some((key, grid.clone()));
        Some(grid)
    }
}

const WGSL: &str = r#"
// `rm_gray` of src-tauri/src/shaders/modules.wgsl (RAWmakase develop.wgsl
// `mixer`, v0.4.0), the grid read from the tool's data: `ag_data(AG_DATA_AT_RM_BLACK_WHITE
// + cell)`. The colour is linear sRGB and leaves as its grey, as `ag_stage_color`
// returns it. `ag_param(p).x` is 1 when the photo is black and white.
fn rm_black_white_rem_euclid(a: f32, b: f32) -> f32 {
    return a - b * floor(a / b);
}

fn rm_black_white_gray(rgb_in: vec3<f32>) -> f32 {
    let rgb = max(rgb_in, vec3<f32>(0.0));
    let luminance = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let q = max(RM_BLACK_WHITE_TO_PRO * rgb, vec3<f32>(0.0));
    let max_v = max(max(q.x, q.y), q.z);
    if (max_v <= 1.0e-6) {
        return luminance;
    }
    let d = max_v - min(min(q.x, q.y), q.z);
    var hue = 0.0;
    if (d >= 1.0e-9) {
        if (max_v == q.x) {
            hue = rm_black_white_rem_euclid((q.y - q.z) / d, 6.0) / 6.0;
        } else if (max_v == q.y) {
            hue = ((q.z - q.x) / d + 2.0) / 6.0;
        } else {
            hue = ((q.x - q.y) / d + 4.0) / 6.0;
        }
    }
    let fh = rm_black_white_rem_euclid(hue, 1.0) * 36.0 - 0.5;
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
        let hi = u32(rm_black_white_rem_euclid(h0 + f32(dh), 36.0));
        let wh = select(1.0 - th, th, dh == 1);
        for (var k = 0u; k < 2u; k++) {
            let si = select(s0, s1, k == 1u);
            let ws = select(1.0 - ts, ts, k == 1u);
            for (var m = 0u; m < 2u; m++) {
                let vi = select(v0, v1, m == 1u);
                let wv = select(1.0 - tv, tv, m == 1u);
                dv += ag_data(AG_DATA_AT_RM_BLACK_WHITE + (hi * 6u + si) * 6u + vi) * (wh * ws * wv);
            }
        }
    }
    return max(luminance * exp2(dv), 0.0);
}

const RM_BLACK_WHITE_TO_PRO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);

fn rm_black_white(c: vec3<f32>, px: Px) -> vec3<f32> {
    return select(c, vec3<f32>(rm_black_white_gray(c)), ag_param(px.p).x > 0.0);
}
"#;
