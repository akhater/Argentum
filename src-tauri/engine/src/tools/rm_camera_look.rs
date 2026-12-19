//! Camera Look and the film looks: a look over DNG Standard, as the app's RAW
//! tone stage renders it (`ag_dng_standard` with `look`, mode 5 of
//! `ag_stage_tone` in `src-tauri/src/shaders/modules.wgsl`).
//!
//! A look is gains on grey, an HSV table (72 x 8 x 8), and a tone curve with
//! optional red, green and blue curves; `Look::to_gpu` lays it out as
//! `GPU_LEN` floats, which are the tool's data (`ag_data`). The film looks
//! (`rm_film_looks`) and a fitted Camera Look are the same shader on different
//! data, so they are one tool: `film_look` picks one of the film looks, in
//! `rm_film_looks::looks()` order (0 is none), and the engine hands its data.
//! A fitted look is the photo's own fit, made by the app from the camera's
//! JPEG (`rm_camera_look::fit`), which the engine's `Source` cannot make: with
//! `fitted` set the host writes the fit's `to_gpu()` where `AppSlots::data`
//! says, and the tool hands none.
//!
//! The look straddles DNG Standard's tone curve, so the tool is two halves the
//! host calls at its own sites in `ag_dng_standard`, on linear ProPhoto RGB:
//! `rm_camera_look_table` (the gains, then the table) before `rt_rgb_tone`, and
//! `rm_camera_look_curve` after it. Both are called with the tool's own slot
//! (`site_call_at`, `AG_AT_RM_CAMERA_LOOK`). The tool's own call in the engine's
//! pass, `rm_camera_look`, is linear sRGB in and out: the table then the curve,
//! with no tone curve between (the engine's DNG Standard is a tool of its own).
//! It is registered at `SceneLinear`, where DNG Standard is, the nearest stage.
//!
//! The exposure offset and colour correction of a film look (`fuji_ish.rs`) stay
//! the app's. At rest, or with `fitted` unset and no film look, the flag in
//! slot 0 is 0 and every function returns its colour unchanged.
//!
//! Masks: `Masks::None`; the look is the photo's.

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, PoisonError};

use crate::rm_camera_look::GPU_LEN;
use crate::rm_film_looks;
use crate::{Context, Data, Field, Masks, Pixel, Section, Stage, Tool};

/// The most film looks the setting allows for; a test holds the shipped ones to it.
pub const MAX_FILM_LOOKS: u32 = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    /// A film look, by its place in `rm_film_looks::looks()` from 1; 0 is none.
    pub film_look: u32,
    /// The photo's fitted Camera Look, whose data the host hands.
    pub fitted: bool,
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("film_look")
            .range(0.0, MAX_FILM_LOOKS as f64)
            .step(1.0),
        Field::new("fitted"),
    ];
}

#[derive(Default)]
pub struct RmCameraLook {
    /// The look's data as last handed, so a run that picks the same one hands
    /// the same `Arc` and uploads nothing.
    kept: Mutex<Option<(u32, Data)>>,
}

impl Tool for RmCameraLook {
    const ID: &'static str = "rm_camera_look";
    const STAGE: Stage = Stage::SceneLinear;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 1,
        detail: false,
        masks: Masks::None,
        data: GPU_LEN,
    });
    type Settings = Settings;

    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        (settings.fitted || film(settings.film_look).is_some()).then(|| vec![[1.0, 0.0, 0.0, 0.0]])
    }

    fn pixel_data(&self, settings: &Settings, _cx: &Context) -> Option<Data> {
        film(settings.film_look)?;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((n, data)) = kept.as_ref()
            && *n == settings.film_look
        {
            return Some(data.clone());
        }
        let data = Arc::new(film(settings.film_look)?.look.to_gpu());
        *kept = Some((settings.film_look, data.clone()));
        Some(data)
    }
}

/// The film look at `n` (from 1), if there is one.
fn film(n: u32) -> Option<&'static rm_film_looks::FilmLook> {
    rm_film_looks::looks().get((n as usize).checked_sub(1)?)
}

const WGSL: &str = r#"
// The app's `ag_dng_standard` look path and `rm_look_*` (modules.wgsl, from
// RAWmakase `Table::apply` and `Table::lookup`, `apply_curve`), the look read
// from the tool's data laid out as `Look::to_gpu` does: the table's nodes
// (72 x 8 x 8 of three), the curve's 4097 samples, the three gains, 1 when
// channel curves follow, and their 4097 samples each. Slot 0 holds 1 when a look
// is handed; at rest every function returns its colour.
const RM_CAMERA_LOOK_HUES = 72u;
const RM_CAMERA_LOOK_SATS = 8u;
const RM_CAMERA_LOOK_VALS = 8u;
const RM_CAMERA_LOOK_CURVE_AT = 13824u;
const RM_CAMERA_LOOK_STEPS = 4096u;
const RM_CAMERA_LOOK_GAINS_AT = 17921u;
const RM_CAMERA_LOOK_CHANNELS_AT = 17924u;
const RM_CAMERA_LOOK_TO_PRO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);
const RM_CAMERA_LOOK_FROM_PRO = mat3x3<f32>(
    vec3<f32>(2.0340764, -0.2288134, -0.0085698),
    vec3<f32>(-0.7273343, 1.2317302, -0.1532866),
    vec3<f32>(-0.3067417, -0.0029169, 1.1618564),
);

fn rm_camera_look_at(i: u32) -> f32 {
    return ag_data(AG_DATA_AT_RM_CAMERA_LOOK + i);
}

fn rm_camera_look_encode(v: f32) -> f32 {
    let c = clamp(v, 0.0, 1.0);
    return select(1.055 * pow(c, 1.0 / 2.4) - 0.055, c * 12.92, c <= 0.0031308);
}

fn rm_camera_look_decode(e: f32) -> f32 {
    return select(pow((e + 0.055) / 1.055, 2.4), e / 12.92, e <= 0.04045);
}

fn rm_camera_look_rem(a: f32, b: f32) -> f32 {
    return a - b * floor(a / b);
}

fn rm_camera_look_node(h: u32, s: u32, v: u32) -> vec3<f32> {
    let i = ((v * RM_CAMERA_LOOK_HUES + h) * RM_CAMERA_LOOK_SATS + s) * 3u;
    return vec3<f32>(rm_camera_look_at(i), rm_camera_look_at(i + 1u), rm_camera_look_at(i + 2u));
}

fn rm_camera_look_lookup(fh: f32, fs: f32, fv: f32) -> vec3<f32> {
    let h0 = u32(floor(fh));
    let s0 = u32(floor(fs));
    let v0 = u32(floor(fv));
    let th = fh - f32(h0);
    let ts = fs - f32(s0);
    let tv = fv - f32(v0);
    let ha = h0 % RM_CAMERA_LOOK_HUES;
    let hb = (h0 + 1u) % RM_CAMERA_LOOK_HUES;
    let sa = min(s0, RM_CAMERA_LOOK_SATS - 1u);
    let sb = min(s0 + 1u, RM_CAMERA_LOOK_SATS - 1u);
    let va = min(v0, RM_CAMERA_LOOK_VALS - 1u);
    let vb = min(v0 + 1u, RM_CAMERA_LOOK_VALS - 1u);
    var out = vec3<f32>(0.0);
    out += rm_camera_look_node(ha, sa, va) * ((1.0 - th) * (1.0 - ts) * (1.0 - tv));
    out += rm_camera_look_node(hb, sa, va) * (th * (1.0 - ts) * (1.0 - tv));
    out += rm_camera_look_node(ha, sb, va) * ((1.0 - th) * ts * (1.0 - tv));
    out += rm_camera_look_node(hb, sb, va) * (th * ts * (1.0 - tv));
    out += rm_camera_look_node(ha, sa, vb) * ((1.0 - th) * (1.0 - ts) * tv);
    out += rm_camera_look_node(hb, sa, vb) * (th * (1.0 - ts) * tv);
    out += rm_camera_look_node(ha, sb, vb) * ((1.0 - th) * ts * tv);
    out += rm_camera_look_node(hb, sb, vb) * (th * ts * tv);
    return out;
}

fn rm_camera_look_apply_table(rgb: vec3<f32>) -> vec3<f32> {
    let max_v = max(max(rgb.r, rgb.g), rgb.b);
    let min_v = max(min(min(rgb.r, rgb.g), rgb.b), 0.0);
    let d = max_v - min_v;
    var hue = 0.0;
    if (d >= 1.0e-9) {
        if (max_v == rgb.r) {
            hue = rm_camera_look_rem((rgb.g - rgb.b) / d, 6.0) / 6.0;
        } else if (max_v == rgb.g) {
            hue = ((rgb.b - rgb.r) / d + 2.0) / 6.0;
        } else {
            hue = ((rgb.r - rgb.g) / d + 4.0) / 6.0;
        }
    }
    let sat = select(0.0, d / max_v, max_v > 0.0);
    let encoded = rm_camera_look_encode(max_v);
    let fh = rm_camera_look_rem(hue, 1.0) * f32(RM_CAMERA_LOOK_HUES);
    let fs = clamp(sat, 0.0, 1.0) * f32(RM_CAMERA_LOOK_SATS - 1u);
    let fv = clamp(encoded, 0.0, 1.0) * f32(RM_CAMERA_LOOK_VALS - 1u);
    let shift = rm_camera_look_lookup(fh, fs, fv);
    let h = rm_camera_look_rem(hue + shift.x / 360.0, 1.0) * 6.0;
    let s = clamp(sat * shift.y, 0.0, 1.0);
    let v = rm_camera_look_decode(encoded * shift.z);
    let c = v * s;
    let x = c * (1.0 - abs(rm_camera_look_rem(h, 2.0) - 1.0));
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

fn rm_camera_look_curve_at(e: f32) -> f32 {
    let p = clamp(e, 0.0, 1.0) * f32(RM_CAMERA_LOOK_STEPS);
    let i = min(u32(p), RM_CAMERA_LOOK_STEPS - 1u);
    let a = rm_camera_look_at(RM_CAMERA_LOOK_CURVE_AT + i);
    let b = rm_camera_look_at(RM_CAMERA_LOOK_CURVE_AT + i + 1u);
    return a + (b - a) * (p - f32(i));
}

fn rm_camera_look_channel_at(c: u32, e: f32) -> f32 {
    let p = clamp(e, 0.0, 1.0) * f32(RM_CAMERA_LOOK_STEPS);
    let i = min(u32(p), RM_CAMERA_LOOK_STEPS - 1u);
    let at = RM_CAMERA_LOOK_CHANNELS_AT + 1u + c * (RM_CAMERA_LOOK_STEPS + 1u) + i;
    let a = rm_camera_look_at(at);
    let b = rm_camera_look_at(at + 1u);
    return a + (b - a) * (p - f32(i));
}

fn rm_camera_look_apply_curve(rgb: vec3<f32>) -> vec3<f32> {
    let e = vec3<f32>(rm_camera_look_encode(rgb.r), rm_camera_look_encode(rgb.g), rm_camera_look_encode(rgb.b));
    let lo = min(e.r, min(e.g, e.b));
    let hi = max(e.r, max(e.g, e.b));
    let a = rm_camera_look_curve_at(lo);
    let b = rm_camera_look_curve_at(hi);
    var out = vec3<f32>(a);
    if (hi - lo > 1.0e-8) {
        out = vec3<f32>(a) + (e - vec3<f32>(lo)) * ((b - a) / (hi - lo));
    }
    if (rm_camera_look_at(RM_CAMERA_LOOK_CHANNELS_AT) > 0.5) {
        out = vec3<f32>(rm_camera_look_channel_at(0u, out.r), rm_camera_look_channel_at(1u, out.g), rm_camera_look_channel_at(2u, out.b));
    }
    return vec3<f32>(rm_camera_look_decode(out.r), rm_camera_look_decode(out.g), rm_camera_look_decode(out.b));
}

fn rm_camera_look_gains() -> vec3<f32> {
    return vec3<f32>(
        rm_camera_look_at(RM_CAMERA_LOOK_GAINS_AT),
        rm_camera_look_at(RM_CAMERA_LOOK_GAINS_AT + 1u),
        rm_camera_look_at(RM_CAMERA_LOOK_GAINS_AT + 2u),
    );
}

// Linear ProPhoto in: the gains, then the table, before DNG Standard's tone.
fn rm_camera_look_table(c: vec3<f32>, px: Px) -> vec3<f32> {
    let pro = clamp(c * rm_camera_look_gains(), vec3<f32>(0.0), vec3<f32>(1.0));
    let looked = clamp(rm_camera_look_apply_table(pro), vec3<f32>(0.0), vec3<f32>(1.0));
    return select(c, looked, ag_param(px.p).x > 0.5);
}

// Linear ProPhoto in: the look's curve, after DNG Standard's tone.
fn rm_camera_look_curve(c: vec3<f32>, px: Px) -> vec3<f32> {
    return select(c, rm_camera_look_apply_curve(c), ag_param(px.p).x > 0.5);
}

// Linear sRGB in and out: the table then the curve, with no tone between.
fn rm_camera_look(c: vec3<f32>, px: Px) -> vec3<f32> {
    let pro = rm_camera_look_table(RM_CAMERA_LOOK_TO_PRO * c, px);
    let looked = RM_CAMERA_LOOK_FROM_PRO * rm_camera_look_curve(pro, px);
    return select(c, looked, ag_param(px.p).x > 0.5);
}
"#;
