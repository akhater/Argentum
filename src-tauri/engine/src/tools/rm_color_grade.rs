//! Colour Grading by the rule: Lightroom's Color Grading as Camera Raw 18.7
//! renders it, measured (`rm_color_grade.rs` of the engine).
//!
//! The four wheels (Shadows, Midtones, Highlights, Global) and Blending and
//! Balance become, once per edit, 64 gains per channel of linear ProPhoto RGB
//! (`rm_color_grade::gains`); the shader scales each channel by its gain at its
//! own value. The gains are the tool's parameters, 64 slots of `[r, g, b, 1]`, the 1 saying a grading is handed (a tool at rest is called with zeros),
//! so nothing is measured and nothing is handed as data.
//!
//! The shader function is the app's `rm_grade` in `src-tauri/src/shaders/modules.wgsl`,
//! on linear sRGB in and out: the colour `ag_stage_grade` holds between its
//! `srgb_to_linear` and `linear_to_srgb_extended`, display-referred, after the
//! tone curve, the Curves panel and a LUT. The engine's own pixel pass runs on
//! linear light and takes no tool at `Grade`, so the tool is registered at `Color`,
//! the nearest stage, and the app calls it at its own site (`site_call`) in
//! `ag_stage_grade`, where `rm_grade` is called today.
//!
//! Units are the panel's: hue in degrees, saturation 0 to 100, luminance -100
//! to 100 per wheel; Blending 0 to 100 (Lightroom's default is 50); Balance
//! -100 to 100.
//!
//! Masks: `Masks::None`. A mask's own block is not added to the photo's: the app
//! mixes its grade in by the mask's influence (`mix(linear, rm_grade(linear,
//! slot), influence)`), so the host calls the tool at that site with the mask's
//! own gains. The tool declares no share a mask adds to.

use serde::{Deserialize, Serialize};

use crate::rm_color_grade::{Grading, SAMPLES, gains};
use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shadows_hue: f32,
    pub shadows_saturation: f32,
    pub shadows_luminance: f32,
    pub midtones_hue: f32,
    pub midtones_saturation: f32,
    pub midtones_luminance: f32,
    pub highlights_hue: f32,
    pub highlights_saturation: f32,
    pub highlights_luminance: f32,
    pub global_hue: f32,
    pub global_saturation: f32,
    pub global_luminance: f32,
    pub blending: f32,
    pub balance: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shadows_hue: 0.0,
            shadows_saturation: 0.0,
            shadows_luminance: 0.0,
            midtones_hue: 0.0,
            midtones_saturation: 0.0,
            midtones_luminance: 0.0,
            highlights_hue: 0.0,
            highlights_saturation: 0.0,
            highlights_luminance: 0.0,
            global_hue: 0.0,
            global_saturation: 0.0,
            global_luminance: 0.0,
            blending: 50.0,
            balance: 0.0,
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("shadows_hue").range(0.0, 360.0).step(1.0),
        Field::new("shadows_saturation").range(0.0, 100.0).step(1.0),
        Field::new("shadows_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("midtones_hue").range(0.0, 360.0).step(1.0),
        Field::new("midtones_saturation").range(0.0, 100.0).step(1.0),
        Field::new("midtones_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("highlights_hue").range(0.0, 360.0).step(1.0),
        Field::new("highlights_saturation").range(0.0, 100.0).step(1.0),
        Field::new("highlights_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("global_hue").range(0.0, 360.0).step(1.0),
        Field::new("global_saturation").range(0.0, 100.0).step(1.0),
        Field::new("global_luminance").range(-100.0, 100.0).step(1.0),
        Field::new("blending").range(0.0, 100.0).step(1.0),
        Field::new("balance").range(-100.0, 100.0).step(1.0),
    ];
}

impl Settings {
    /// The grading in Lightroom's units, as `lightroom_grading` of the app makes it.
    pub fn grading(&self) -> Grading {
        let region = |hue: f32, saturation: f32, luminance: f32| {
            [hue / 360.0, saturation / 100.0, luminance / 100.0]
        };
        Grading {
            regions: [
                region(
                    self.shadows_hue,
                    self.shadows_saturation,
                    self.shadows_luminance,
                ),
                region(
                    self.midtones_hue,
                    self.midtones_saturation,
                    self.midtones_luminance,
                ),
                region(
                    self.highlights_hue,
                    self.highlights_saturation,
                    self.highlights_luminance,
                ),
                region(
                    self.global_hue,
                    self.global_saturation,
                    self.global_luminance,
                ),
            ],
            blending: self.blending / 100.0,
            balance: self.balance / 100.0,
        }
    }
}

#[derive(Default)]
pub struct RmColorGrade;

impl Tool for RmColorGrade {
    const ID: &'static str = "rm_color_grade";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: SAMPLES,
        detail: false,
        masks: Masks::None,
        data: 0,
    });
    type Settings = Settings;

    /// The gains, a slot per sample; nothing when the grading changes nothing.
    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        let gains = gains(&settings.grading())?;
        Some(gains.iter().map(|g| [g[0], g[1], g[2], 1.0]).collect())
    }
}

const WGSL: &str = r#"
// `rm_grade` of src-tauri/src/shaders/modules.wgsl (RAWmakase develop.wgsl
// `grade`, v0.4.1): the colour is linear sRGB, graded as linear ProPhoto RGB. The
// gains are read from the tool's parameters (from `ag_params` itself, not through `ag_param`: no mask adds to these slots, and a function around the table's reads, six a pixel, costs and, on WARP, was too much for FXC), slot `i` holding sample `i`'s
// `[r, g, b, 1]`; at rest the slots are zeros and the colour passes unchanged. Each channel is a call (the app's comment on FXC): `sel` picks
// its component without an index known only when it runs.
const RM_COLOR_GRADE_BINS: u32 = 64u;
const RM_COLOR_GRADE_TO_PRO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);
const RM_COLOR_GRADE_FROM_PRO = mat3x3<f32>(
    vec3<f32>(2.0340764, -0.2288134, -0.0085698),
    vec3<f32>(-0.7273343, 1.2317302, -0.1532866),
    vec3<f32>(-0.3067417, -0.0029169, 1.1618564),
);

fn rm_color_grade_channel(v: f32, sel: vec4<f32>, p: u32) -> f32 {
    let f = pow(clamp(v, 0.0, 1.0), 1.0 / 2.2) * f32(RM_COLOR_GRADE_BINS - 1u);
    let i = min(u32(f), RM_COLOR_GRADE_BINS - 2u);
    let t = f - f32(i);
    let g = dot(ag_params[p + i], sel) * (1.0 - t) + dot(ag_params[p + i + 1u], sel) * t;
    return v * g;
}

fn rm_color_grade(c: vec3<f32>, px: Px) -> vec3<f32> {
    let q = RM_COLOR_GRADE_TO_PRO * c;
    let graded = RM_COLOR_GRADE_FROM_PRO * vec3<f32>(
        rm_color_grade_channel(q.x, vec4<f32>(1.0, 0.0, 0.0, 0.0), px.p),
        rm_color_grade_channel(q.y, vec4<f32>(0.0, 1.0, 0.0, 0.0), px.p),
        rm_color_grade_channel(q.z, vec4<f32>(0.0, 0.0, 1.0, 0.0), px.p),
    );
    return select(c, graded, ag_params[px.p].w > 0.5);
}
"#;
