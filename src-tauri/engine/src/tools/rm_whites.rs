//! Positive Whites as Camera Raw 18.7 renders it: a value takes the share of
//! its room to the rendering's white that Camera Raw's Whites takes of its own
//! (RAWmakase's measured tables).
//!
//! The response and its measurement are `rm_whites.rs` of the engine, and the
//! shader function is the app's `rm_whites` in `src-tauri/src/shaders/modules.wgsl`,
//! here reading its shares from the tool's parameters instead of
//! `ag_local_tone`. The photo is measured once (`Context::measured`): the
//! measures of its 512 px copy at Exposure 0. The shares for the render's
//! Exposure, offset and white are laid out from those on each tick, 2,601
//! values.
//!
//! Masks: the slider is the one slot a mask adds to (`Masks::AdditiveSlots`), the
//! app's `t_whites` sum, and the clamp and the rule are the shader's on the sum;
//! the table is the edit's, laid out for the first mask that asks when the edit
//! itself leaves Whites at rest. A mask's own Whites is the slider of the mask's
//! document: its `white` there is the one the table is laid out with.
//!
//! Only Whites above 0. A negative Whites is `rr_basic_tone`'s, as in the app.
//!
//! The app's shader runs it in the local tone stage, after Dehaze and before
//! Blacks, and before `apply_tonal_adjustments`, which is `rr_basic_tone`: so
//! it sits after `rr_white_balance` and before `rm_blacks`.
//!
//! The app has one epoch of it (`Rule::whites_by_rule`): an edit made before
//! it has RapidRAW's Whites, in `rr_basic_tone`, so the tool has no `model`.
//!
//! `white` is the app's `mods::whites::rendering_white`: the neutral value at
//! which its rendering reaches the top 8-bit step, 1 when it clips nothing
//! earlier. The offset is the anchor's.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::rm_whites::{Measures, Whites, layout};
use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

/// The slider over 100 is the rule's Whites, 0 to 1.
const SLIDER_SCALE: f32 = 100.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// -100 to 100: how far the white point is pushed up above 0. Below 0 is
    /// `rr_basic_tone`'s: it acts nothing here, and is carried so that a sum of
    /// the edit's and the masks' sliders keeps its sign (`Masks::AdditiveSlots`).
    pub whites: f32,
    /// Where the rendering reaches white: `mods::whites::rendering_white`.
    pub white: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            whites: 0.0,
            white: 1.0,
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("whites").range(-100.0, 100.0).step(1.0),
        Field::new("white").range(0.1, 2.0).step(0.01),
    ];
}

#[derive(Default)]
pub struct RmWhites;

/// What the rows take: 9 rows of samples, without the header the app keeps.
const ROWS_LEN: usize = layout::ROWS * layout::SAMPLES;
/// How many parameters the tool takes: two of its own, then the rows, four to one.
const PARAMS: usize = 2 + ROWS_LEN.div_ceil(4);

impl Tool for RmWhites {
    const ID: &'static str = "rm_whites";
    const STAGE: Stage = Stage::SceneLinear;
    const SECTION: Section = Section::Basic;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: PARAMS,
        detail: false,
        masks: Masks::AdditiveSlots(&[0]),
        data: 0,
    });
    type Settings = Settings;

    /// At rest, nothing: no measurement is made for an untouched tool.
    fn pixel_params(&self, settings: &Settings, cx: &Context) -> Option<Vec<[f32; 4]>> {
        if settings.whites == 0.0 {
            return None;
        }
        // Below 0: the slider alone, for a sum that a mask may take above 0; no
        // table, the photo is not measured for it.
        if settings.whites < 0.0 {
            let mut params = vec![[0.0; 4]; PARAMS];
            params[0][0] = settings.whites / SLIDER_SCALE;
            return Some(params);
        }
        let anchor = cx.anchor();
        // The slider alone in the slot a mask adds to; the rule and the clamp are the shader's.
        let mut params = vec![
            [settings.whites / SLIDER_SCALE, 0.0, 0.0, 0.0],
            [settings.white, 0.0, 0.0, 0.0],
        ];
        // The measurement reads the sensor's white. A call with no photo (a mask's
        // own) lays out the slider and no table.
        let mut h = DefaultHasher::new();
        anchor.sensor_white.to_bits().hash(&mut h);
        let measures = cx.measured(h.finish(), |_, anchor| {
            let reduced = cx.reduced().expect("a measurement has a picture");
            let (scene, flat, w, h) = crate::measure::anchored_copy(&reduced, anchor);
            let measures = Measures::of(&scene, &flat, w, h, anchor.sensor_white);
            (measures, std::mem::size_of::<Measures>())
        });
        let rows = measures
            .as_deref()
            .map(|m| Whites::new(*m, anchor.exposure, anchor.offset, settings.white))
            .map(|w| w.gpu_data()[layout::HEADER..].to_vec())
            .unwrap_or_else(|| vec![0.0; ROWS_LEN]);
        // The second slot's second number says a table is handed over.
        params[1][1] = f32::from(u8::from(measures.is_some()));
        params.extend(rows.chunks(4).map(|four| {
            let mut v = [0.0; 4];
            v[..four.len()].copy_from_slice(four);
            v
        }));
        Some(params)
    }
}

const WGSL: &str = r#"
// `rm_whites` of src-tauri/src/shaders/modules.wgsl, the shares read from the
// tool's parameters: `ag_param(p)` holds the summed slider, Whites over 100 (x,
// the global edit's and each mask's share, clamped here), `ag_param(p + 1)` the
// white (x) and 1 when a table is handed over (y; 0 at rest), and the shares
// follow, four to a parameter, a row of 289 samples for each of Whites 0 to 1 in
// eighths.
// One exit, no branch around a read, as the app's (WARP).
const RM_WHITES_SAMPLES: u32 = 289u;
const RM_WHITES_FIRST: f32 = -10.0;
const RM_WHITES_STEP: f32 = 0.0625;

const RM_WHITES_TO_PRO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);
const RM_WHITES_FROM_PRO = mat3x3<f32>(
    vec3<f32>(2.0340764, -0.2288134, -0.0085698),
    vec3<f32>(-0.7273343, 1.2317302, -0.1532866),
    vec3<f32>(-0.3067417, -0.0029169, 1.1618564),
);

// The table is read from `ag_params` itself, as rm_blacks': a function around a read made dozens of times a pixel costs the app's shader on DX12, and no mask adds to these slots.
fn rm_whites_share_at(p: u32, i: u32) -> f32 {
    return ag_params[p + 2u + i / 4u][i % 4u];
}

/// The share of row `r` at sample `k` and `t` of the way to the next.
fn rm_whites_row_sample(p: u32, r: u32, k: u32, t: f32) -> f32 {
    let i = r * RM_WHITES_SAMPLES + k;
    return rm_whites_share_at(p, i) * (1.0 - t) + rm_whites_share_at(p, i + 1u) * t;
}

fn rm_whites(c: vec3<f32>, px: Px) -> vec3<f32> {
    let head = ag_param(px.p);
    let aux = ag_param(px.p + 1u);
    let pro = RM_WHITES_TO_PRO * c;
    let fs = clamp(head.x * 8.0, 0.0, 8.0);
    let r = min(u32(fs), 7u);
    let ts = fs - f32(r);
    let ends = vec2<f32>(min(pro.x, min(pro.y, pro.z)), max(pro.x, max(pro.y, pro.z)));
    let fy = clamp(
        (log2(max(ends, vec2<f32>(1e-30))) - RM_WHITES_FIRST) / RM_WHITES_STEP,
        vec2<f32>(0.0),
        vec2<f32>(f32(RM_WHITES_SAMPLES - 1u)),
    );
    let k = min(vec2<u32>(fy), vec2<u32>(RM_WHITES_SAMPLES - 2u));
    let ty = fy - vec2<f32>(k);
    let lo = vec2<f32>(
        rm_whites_row_sample(px.p, r, k.x, ty.x),
        rm_whites_row_sample(px.p, r, k.y, ty.y),
    );
    let hi = vec2<f32>(
        rm_whites_row_sample(px.p, r + 1u, k.x, ty.x),
        rm_whites_row_sample(px.p, r + 1u, k.y, ty.y),
    );
    let added = max(vec2<f32>(aux.x) - ends, vec2<f32>(0.0)) * (lo * (1.0 - ts) + hi * ts);
    let span = ends.y - ends.x;
    let t = select(vec3<f32>(1.0), (pro - vec3<f32>(ends.x)) / max(span, 1e-30), span > 1e-12);
    let out = RM_WHITES_FROM_PRO * (pro + vec3<f32>(added.x) + vec3<f32>(added.y - added.x) * t);
    return select(c, out, aux.y > 0.0 && head.x > 0.0);
}
"#;
