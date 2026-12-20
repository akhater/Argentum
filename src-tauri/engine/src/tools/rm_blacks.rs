//! Negative Blacks as Camera Raw 18.7 renders it: a black point that follows
//! the photo's darkest level (RAWmakase's measured tables).
//!
//! The response and its measurement are `rm_blacks.rs` and `rm_whites.rs` of
//! the engine, and the shader function is the app's `rm_blacks` in
//! `src-tauri/src/shaders/modules.wgsl`, here reading its gains from the
//! tool's parameters instead of `ag_local_tone`. The photo is measured once
//! (`Context::measured`): the black key and dark key of its 512 px copy at
//! Exposure 0, and for the white roll the measures of Camera Raw's default
//! white curve. The gains for the render's Exposure are laid out from those
//! on each tick, 1,593 values.
//!
//! Masks: the slider is the one slot a mask adds to (`Masks::AdditiveSlots`), the
//! app's `t_blacks` sum, and the clamp and the rule are the shader's on the sum;
//! the table is the edit's, laid out for the first mask that asks when the edit
//! itself leaves Blacks at rest. The sum's sign decides which tool acts: this
//! one below 0, `rr_basic_tone` above (see the wiring note in the pull request).
//!
//! Only Blacks below 0. A positive Blacks, and RapidRAW's own negative one
//! for an edit made before the rule, are `rr_basic_tone`'s.
//!
//! The app's shader runs it in the local tone stage, after Dehaze and Whites
//! and before `apply_tonal_adjustments`, which is `rr_basic_tone`: so it sits
//! after `rr_white_balance` and before `rr_basic_tone`.
//!
//! `model` is the app's `Rule` for the photo's edit:
//! - `rolled`: since `Rule::rolls_blacks` (`ag_local_tone.blacks` 2), the
//!   input placed through Camera Raw's default white curve, values above 1
//!   included. The newest, and the default.
//! - `rule`: since `Rule::blacks_by_rule` (`blacks` 1), the default black
//!   alone; values at and above 1 keep theirs.
//!
//! Before the rule (`blacks` 0) the negative Blacks is RapidRAW's, in
//! `rr_basic_tone`.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::rm_blacks::{Blacks, Keys, layout};
use crate::rm_whites::{DefaultWhite, Measures};
use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

/// The newest model.
const ROLLED: &str = "rolled";
/// The slider over 100 is the rule's Blacks, -1 to 0.
const SLIDER_SCALE: f32 = 100.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// -100 to 100: how far the black point is pulled down below 0. Above 0 is
    /// `rr_basic_tone`'s: it acts nothing here, and is carried so that a sum of
    /// the edit's and the masks' sliders keeps its sign (`Masks::AdditiveSlots`).
    pub blacks: f32,
    /// Which rule the photo's edit was made under: `rolled` or `rule`.
    pub model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            blacks: 0.0,
            model: ROLLED.into(),
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("blacks").range(-100.0, 100.0).step(1.0),
        Field::new("model").choices(&[ROLLED, "rule"]),
    ];
}

/// What is measured: the keys, and for `rolled` the white curve's measures.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Measured {
    keys: Keys,
    measures: Option<Measures>,
}

#[derive(Default)]
pub struct RmBlacks;

/// How many parameters the tool takes: two of its own, then the gains, four to one.
const PARAMS: usize = 2 + layout::LEN.div_ceil(4);

impl Tool for RmBlacks {
    const ID: &'static str = "rm_blacks";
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
        if settings.blacks == 0.0 {
            return None;
        }
        // Above 0: the slider alone, for a sum that a mask may take below 0; no
        // table, the photo is not measured for it.
        if settings.blacks > 0.0 {
            let mut params = vec![[0.0; 4]; PARAMS];
            params[0][0] = settings.blacks / SLIDER_SCALE;
            return Some(params);
        }
        let rolled = settings.model == ROLLED;
        let anchor = cx.anchor();
        // The measurement reads the model, and the sensor's white for the roll.
        let mut h = DefaultHasher::new();
        (rolled, rolled.then(|| anchor.sensor_white.to_bits())).hash(&mut h);
        let measured = cx.measured(h.finish(), |_, anchor| {
            let reduced = cx.reduced().expect("a measurement has a picture");
            let (scene, flat, w, h) = crate::measure::anchored_copy(&reduced, anchor);
            let measured = Measured {
                keys: Keys::of(&scene),
                measures: rolled.then(|| Measures::of(&scene, &flat, w, h, anchor.sensor_white)),
            };
            (measured, std::mem::size_of::<Measured>())
        });
        // The gains for this Exposure, from the kept keys; none for a call with no
        // photo (a mask's own), which lays out the slider alone.
        let gains = measured.as_deref().map(|measured| match measured.measures {
            Some(m) if rolled => {
                let white = DefaultWhite::new(m, anchor.exposure, anchor.offset);
                Blacks::rolled(measured.keys, anchor.exposure, anchor.offset, &white)
            }
            _ => Blacks::new(measured.keys, anchor.exposure),
        });
        // The slider alone in the slot a mask adds to; the rule and the clamp are
        // the shader's. The second slot says the model: 1 the rule, 2 the white
        // roll, 0 when no table is handed over.
        let model = if gains.is_none() {
            0.0
        } else if rolled {
            2.0
        } else {
            1.0
        };
        let mut params = vec![
            [settings.blacks / SLIDER_SCALE, 0.0, 0.0, 0.0],
            [model, 0.0, 0.0, 0.0],
        ];
        let table = gains.map_or_else(|| vec![0.0; layout::LEN], |g| g.gpu_data().to_vec());
        params.extend(table.chunks(4).map(|four| {
            let mut v = [0.0; 4];
            v[..four.len()].copy_from_slice(four);
            v
        }));
        Some(params)
    }
}

const WGSL: &str = r#"
// `rm_blacks` of src-tauri/src/shaders/modules.wgsl, the gains read from the
// tool's parameters: `ag_param(p)` holds the summed slider, Blacks over 100
// (x, the global edit's and each mask's share, clamped here), `ag_param(p + 1)` the
// model (x; 0 with no table handed over, 1 the rule, 2 the white roll), and the gains follow, four to
// a parameter, a row of 177 samples for each of Blacks -1 to 0 in eighths.
// One exit, no branch around a read, as the app's (WARP).
const RM_BLACKS_SAMPLES: u32 = 177u;
const RM_BLACKS_FIRST: f32 = -16.0;
const RM_BLACKS_STEP: f32 = 0.125;

const RM_BLACKS_TO_PRO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);
const RM_BLACKS_FROM_PRO = mat3x3<f32>(
    vec3<f32>(2.0340764, -0.2288134, -0.0085698),
    vec3<f32>(-0.7273343, 1.2317302, -0.1532866),
    vec3<f32>(-0.3067417, -0.0029169, 1.1618564),
);

// The table is read from `ag_params` itself, not through `ag_param`: a function around the read, called two dozen times a pixel, costs the app's shader 5 to 9 % on DX12 (measured), and no mask adds to these slots.
fn rm_blacks_gain_at(p: u32, i: u32) -> f32 {
    return ag_params[p + 2u + i / 4u][i % 4u];
}

/// The gain of row `r` at sample `k` and `t` of the way to the next.
fn rm_blacks_row_sample(p: u32, r: u32, k: u32, t: f32) -> f32 {
    let i = r * RM_BLACKS_SAMPLES + k;
    return rm_blacks_gain_at(p, i) * (1.0 - t) + rm_blacks_gain_at(p, i + 1u) * t;
}

fn rm_blacks(c: vec3<f32>, px: Px) -> vec3<f32> {
    let head = ag_param(px.p);
    let aux = ag_param(px.p + 1u);
    let s = clamp(head.x, -1.0, 0.0);
    let pro = RM_BLACKS_TO_PRO * c;
    let fs = clamp((s + 1.0) * 8.0, 0.0, 8.0);
    let r = min(u32(fs), 7u);
    let ts = fs - f32(r);
    let fy = clamp(
        (log2(max(pro, vec3<f32>(1e-30))) - RM_BLACKS_FIRST) / RM_BLACKS_STEP,
        vec3<f32>(0.0),
        vec3<f32>(f32(RM_BLACKS_SAMPLES - 1u)),
    );
    let k = min(vec3<u32>(fy), vec3<u32>(RM_BLACKS_SAMPLES - 2u));
    let ty = fy - vec3<f32>(k);
    let lo = vec3<f32>(
        rm_blacks_row_sample(px.p, r, k.x, ty.x),
        rm_blacks_row_sample(px.p, r, k.y, ty.y),
        rm_blacks_row_sample(px.p, r, k.z, ty.z),
    );
    let hi = vec3<f32>(
        rm_blacks_row_sample(px.p, r + 1u, k.x, ty.x),
        rm_blacks_row_sample(px.p, r + 1u, k.y, ty.y),
        rm_blacks_row_sample(px.p, r + 1u, k.z, ty.z),
    );
    // Values at and above 1 keep theirs, but under the white roll, whose gains reach on.
    let top = select(1.0, 3.0e38, aux.x == 2.0);
    let gain = select(lo * (1.0 - ts) + hi * ts, vec3<f32>(1.0), pro >= vec3<f32>(top));
    let out = RM_BLACKS_FROM_PRO * (pro * gain);
    return select(c, out, aux.x > 0.0 && head.x < 0.0);
}
"#;
