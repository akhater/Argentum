//! Dehaze as Camera Raw 18.7 renders it: one dark-channel haze model for both
//! signs, fitted to it (RAWmakase's rule), from the photo's airlight and haze
//! density measured on a 512 px copy.
//!
//! The response and its measurement are `rm_haze.rs` of the engine, and the
//! shader function is the app's `rm_dehaze` in `src-tauri/src/shaders/modules.wgsl`,
//! here reading the haze from the tool's data (`ag_data`) instead of
//! `ag_local_tone`. The photo is measured once (`Context::measured`): the haze
//! is the data, kept as it is measured and sent to the GPU once while it stays.
//! The airlight follows Exposure, which is one number per tick in the
//! parameters.
//!
//! The app's shader runs it in the local tone stage, after Local tone and before
//! Whites: so it sits after `rr_white_balance` and before `rm_whites`. Its
//! airlight also follows the local tone gain of the pixel; with no Local tone
//! tool in front of it that gain is 1, and a Local tone tool will hand it on.
//!
//! The app has one epoch of it (`Rule::dehazes_by_rule`): an edit made before it
//! has RapidRAW's Dehaze, which is not this tool's, so it has no `model`.
//!
//! `rendered` is the photo's kind, as the app reads it (`is_raw_image`): a JPEG,
//! PNG or TIFF has its own tables and a guided density.
//!
//! Masks: the slider is the one slot a mask adds to (`Masks::AdditiveSlots`), the
//! app's `t_dehaze` sum; the rule is the shader's on the sum. The haze is the
//! edit's own, laid out for the first mask that asks when the edit itself leaves
//! Dehaze at rest.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::rm_haze::{Haze, layout};
use crate::{Context, Data, Field, Masks, Pixel, Section, Stage, Tool};

/// The slider over 100 is the rule's Dehaze, -1 to 1.
const SLIDER_SCALE: f32 = 100.0;
const RAW: &str = "raw";
const RENDERED: &str = "rendered";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// -100 to 100: how much haze is taken away (positive) or put in.
    pub dehaze: f32,
    /// The photo's kind: `raw`, or `rendered` for a JPEG, PNG or TIFF.
    pub kind: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dehaze: 0.0,
            kind: RAW.into(),
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("dehaze").range(-100.0, 100.0).step(1.0),
        Field::new("kind").choices(&[RAW, RENDERED]),
    ];
}

#[derive(Default)]
pub struct RmDehaze;

impl RmDehaze {
    /// The haze of the photo, made once and kept: its `gpu_data`.
    fn haze(settings: &Settings, cx: &Context) -> Option<Data> {
        let rendered = settings.kind == RENDERED;
        let mut h = DefaultHasher::new();
        rendered.hash(&mut h);
        // Dragged (white balance moves it), the photo's last haze stands in, as the app's.
        cx.measured_family(h.finish(), h.finish(), |_, anchor| {
            let reduced = cx.reduced().expect("a measurement has a picture");
            let (scene, _, w, h) = crate::measure::anchored_copy(&reduced, anchor);
            let data = Haze::new(&scene, w, h, rendered).gpu_data();
            let bytes = data.len() * std::mem::size_of::<f32>();
            (data, bytes)
        })
    }
}

impl Tool for RmDehaze {
    const ID: &'static str = "rm_dehaze";
    const STAGE: Stage = Stage::SceneLinear;
    const SECTION: Section = Section::Basic;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 2,
        detail: false,
        masks: Masks::AdditiveSlots(&[0]),
        data: layout::LEN,
    });
    type Settings = Settings;

    /// At rest, nothing: no measurement is made for an untouched tool.
    fn pixel_params(&self, settings: &Settings, cx: &Context) -> Option<Vec<[f32; 4]>> {
        if settings.dehaze == 0.0 {
            return None;
        }
        // The slider alone in the slot a mask adds to. The second slot: what the
        // airlight has been multiplied by since it was measured at Exposure 0 (this
        // render's Exposure; the local tone gain will join it), and 1 when a haze is
        // handed over (0 for a call with no photo, a mask's own).
        let gain = cx.anchor().exposure.exp2();
        let handed = f32::from(u8::from(Self::haze(settings, cx).is_some()));
        Some(vec![
            [settings.dehaze / SLIDER_SCALE, 0.0, 0.0, 0.0],
            [gain, handed, 0.0, 0.0],
        ])
    }

    fn pixel_data(&self, settings: &Settings, cx: &Context) -> Option<Data> {
        if settings.dehaze == 0.0 {
            return None;
        }
        Self::haze(settings, cx)
    }
}

const WGSL: &str = r#"
// `rm_dehaze` of src-tauri/src/shaders/modules.wgsl and its `rm_haze_*` helpers,
// the haze read from the tool's data: `ag_data(AG_DATA_AT_RM_DEHAZE + k)` holds the
// grid's width and height, whether the photo is rendered, the airlight, then the
// density (`Haze::gpu_data`). `ag_param(p)` holds the summed slider, Dehaze over
// 100 (x, the global edit's and each mask's share); `ag_param(p + 1)` the gain
// the airlight has had since (x) and 1 when a haze is handed over (y).
// One exit per function, one density read for both signs, as the app's (WARP).
const RM_DEHAZE_AT: u32 = AG_DATA_AT_RM_DEHAZE;
const RM_DEHAZE_AIR_AT: u32 = 4u;
const RM_DEHAZE_DENSITY_AT: u32 = 8u;
const RM_DEHAZE_LW = vec3<f32>(0.2880402, 0.7118741, 0.0000857);

const RM_DEHAZE_TO_PRO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);
const RM_DEHAZE_FROM_PRO = mat3x3<f32>(
    vec3<f32>(2.0340764, -0.2288134, -0.0085698),
    vec3<f32>(-0.7273343, 1.2317302, -0.1532866),
    vec3<f32>(-0.3067417, -0.0029169, 1.1618564),
);

fn rm_dehaze_omega(s_in: f32) -> f32 {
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

fn rm_dehaze_omega_rendered(s_in: f32) -> f32 {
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

fn rm_dehaze_neg_strength(mag_in: f32) -> f32 {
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

fn rm_dehaze_neg_strength_rendered(mag_in: f32) -> f32 {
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

fn rm_dehaze_dark_weight(y: f32) -> f32 {
    let u = clamp((y - 0.0005) / (0.003 - 0.0005), 0.0, 1.0);
    return u * u * (3.0 - 2.0 * u);
}

fn rm_dehaze_grid_sample(base: u32, w: u32, ix: u32, iy: u32, jx: u32, jy: u32, tx: f32, ty: f32) -> f32 {
    let top = ag_data(base + iy * w + ix) * (1.0 - tx) + ag_data(base + iy * w + jx) * tx;
    let bottom = ag_data(base + jy * w + ix) * (1.0 - tx) + ag_data(base + jy * w + jx) * tx;
    return top * (1.0 - ty) + bottom * ty;
}

fn rm_dehaze_density(pos: vec2<f32>, size: vec2<f32>, y_rel: f32) -> f32 {
    let w = max(u32(ag_data(RM_DEHAZE_AT)), 1u);
    let h = max(u32(ag_data(RM_DEHAZE_AT + 1u)), 1u);
    let fx = clamp((pos.x + 0.5) * (f32(w) / size.x) - 0.5, 0.0, f32(w - 1u));
    let fy = clamp((pos.y + 0.5) * (f32(h) / size.y) - 0.5, 0.0, f32(h - 1u));
    let ix = u32(fx);
    let iy = u32(fy);
    let jx = min(ix + 1u, w - 1u);
    let jy = min(iy + 1u, h - 1u);
    let tx = fx - f32(ix);
    let ty = fy - f32(iy);
    let base = RM_DEHAZE_AT + RM_DEHAZE_DENSITY_AT;
    var density = rm_dehaze_grid_sample(base, w, ix, iy, jx, jy, tx, ty);
    if (ag_data(RM_DEHAZE_AT + 2u) != 0.0) {
        let second = rm_dehaze_grid_sample(base + w * h, w, ix, iy, jx, jy, tx, ty);
        density = clamp(density * clamp(y_rel, 0.0, 2.0) + second, 0.0, 1.0);
    }
    return density;
}

fn rm_dehaze(c: vec3<f32>, px: Px) -> vec3<f32> {
    let head = ag_param(px.p);
    let aux = ag_param(px.p + 1u);
    let s = head.x;
    let pos = vec2<f32>(px.coord);
    let size = ag_size();
    let pro = RM_DEHAZE_TO_PRO * c;
    let rendered = ag_data(RM_DEHAZE_AT + 2u) != 0.0;
    let positive = s > 0.0;
    let air0 = vec3<f32>(
        ag_data(RM_DEHAZE_AT + RM_DEHAZE_AIR_AT),
        ag_data(RM_DEHAZE_AT + RM_DEHAZE_AIR_AT + 1u),
        ag_data(RM_DEHAZE_AT + RM_DEHAZE_AIR_AT + 2u),
    );
    // Positive Dehaze keeps the airlight above 1e-9, negative does not.
    let air = select(air0 * aux.x * exp2(ag_log_gain), max(air0 * aux.x * exp2(ag_log_gain), vec3<f32>(1e-9)), positive);
    let y = max(dot(pro, RM_DEHAZE_LW), 0.0);
    let y_rel = y / max(dot(air, RM_DEHAZE_LW), 1e-9);
    // One density read for both signs: positive Dehaze reads it at y_rel only for
    // a rendered file.
    let density = rm_dehaze_density(pos, size, select(y_rel, select(0.0, y_rel, rendered), positive));
    let dark = rm_dehaze_dark_weight(y);
    var out: vec3<f32>;
    if (positive) {
        let pixel_dc = max(min(min(pro.x / air.x, pro.y / air.y), pro.z / air.z), 0.0);
        let d = min(density, pixel_dc) * dark;
        let omega = select(rm_dehaze_omega(s), rm_dehaze_omega_rendered(s), rendered);
        let drop = min(omega * d, 1.0 - 0.28);
        let t = 1.0 - drop;
        let j = (pro - drop * air) / t;
        // No channel below half the colour scaled by the luminance's change.
        let ratio = max(dot(j, RM_DEHAZE_LW), 0.0) / max(y, 1e-9);
        out = max(j, 0.5 * pro * ratio);
    } else {
        let d = min(density, y_rel) * dark;
        let k = select(rm_dehaze_neg_strength(-s), rm_dehaze_neg_strength_rendered(-s), rendered);
        let t = select(exp(-k * d), 1.0 / (1.0 + k * d), rendered);
        out = t * pro + (1.0 - t) * air;
    }
    return select(c, RM_DEHAZE_FROM_PRO * out, aux.y > 0.0 && s != 0.0);
}
"#;
