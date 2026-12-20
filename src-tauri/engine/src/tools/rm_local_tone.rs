//! Shadows and Highlights as RAWmakase renders them: a luminance gain per pixel
//! from a smooth, edge-aware base level of the photo (its local Laplacian map),
//! read off curves fitted to Camera Raw 18.7 (`rm_local_tone.rs` of the engine).
//!
//! The shader function is the app's `rm_local_tone_log_gain` in
//! `src-tauri/src/shaders/modules.wgsl` with `ag_stage_local_tone`'s
//! `c *= exp2(log_gain)`, here reading the map and curves from the tool's data
//! (`ag_data`) instead of `ag_local_tone`. The photo is measured once
//! (`Context::measured`): the map of its 512 px copy, with the curves, is the
//! data, kept as it is measured and sent to the GPU once while it stays. It
//! follows Exposure (the copy's luminance is the Exposure's), so another
//! Exposure is another map.
//!
//! The app runs it first in its local tone stage, after Exposure and white
//! balance and before Dehaze: so it sits after `rr_white_balance` and before
//! `rm_dehaze`. Dehaze's airlight follows the gain this tool applied to the
//! pixel: the tool leaves it, as a log2 gain, in `ag_log_gain`, a private
//! variable of the pass that `rm_dehaze` reads (0 when no tool wrote it). The tool
//! writes it on every pixel, at rest too, so it stands only for the pixel in hand.
//!
//! Epochs: `model` is the app's fit for the photo's edit (`Rule::refits_skies`):
//! - `skies`: the newest, and the default.
//! - `v0_11`: before the refit, v0.11.0's weights.
//!
//! An edit made before the rule (`tones_by_rule`) has RapidRAW's Shadows and
//! Highlights, which are `rr_basic_tone`'s, so the tool does not take them.
//!
//! `kind` is the photo's kind (`is_raw_image`): a JPEG, PNG or TIFF has its own
//! trims.
//!
//! Masks: the sliders are one slot a mask adds to (`Masks::AdditiveSlots`), the
//! app's `t_shadows` and `t_highlights` sums, over 100. A mask's own sliders go
//! through Camera Raw's mask curve (`ag_mask_tone`) before they are added in, in
//! the app: that is the wiring's, applied to the values it puts in a mask's
//! document, as the sliders are not the mask's own for any other tool. The tool's
//! map is the edit's own, laid out for the first mask that asks when the edit
//! itself leaves both at rest.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::colour::{luma, mul};
use crate::rm_local_tone::{Fit, LocalTone, layout};
use crate::{Anchor, Context, Data, Field, Masks, Pixel, Section, Stage, Tool};

/// The sliders over 100 are the rule's, -1 to 1.
const SLIDER_SCALE: f32 = 100.0;
const SKIES: &str = "skies";
const V0_11: &str = "v0_11";
const RAW: &str = "raw";
const RENDERED: &str = "rendered";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// -100 to 100: how far the shadows are lifted (positive) or deepened.
    pub shadows: f32,
    /// -100 to 100: how far the highlights are lifted (positive) or pulled down.
    pub highlights: f32,
    /// The fit the edit was made under: `skies` or `v0_11`.
    pub model: String,
    /// The photo's kind: `raw`, or `rendered` for a JPEG, PNG or TIFF.
    pub kind: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shadows: 0.0,
            highlights: 0.0,
            model: SKIES.into(),
            kind: RAW.into(),
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("shadows").range(-100.0, 100.0).step(1.0),
        Field::new("highlights").range(-100.0, 100.0).step(1.0),
        Field::new("model").choices(&[SKIES, V0_11]),
        Field::new("kind").choices(&[RAW, RENDERED]),
    ];
}

#[derive(Default)]
pub struct RmLocalTone;

impl RmLocalTone {
    /// The map and curves of the photo, made once and kept: their `gpu_data`.
    fn map(settings: &Settings, cx: &Context) -> Option<Data> {
        let rendered = settings.kind == RENDERED;
        let fit = if settings.model == V0_11 {
            Fit::V0_11
        } else {
            Fit::LATEST
        };
        // The luminance carries Exposure, and Exposure is what the curves are read at.
        let exposure = cx.anchor().exposure;
        let mut family = DefaultHasher::new();
        (rendered, fit == Fit::V0_11).hash(&mut family);
        let mut h = DefaultHasher::new();
        (rendered, fit == Fit::V0_11, exposure.to_bits()).hash(&mut h);
        // Dragged, the photo's last map stands in for one at this Exposure (the app's
        // rule), and nothing is made.
        cx.measured_family(family.finish(), h.finish(), |_, anchor| {
            let reduced = cx.reduced().expect("a measurement has a picture");
            let (lum, w, h) = anchored_luminance(&reduced, anchor);
            // The host's GPU filter when it lent one, the CPU's otherwise.
            let host = cx.laplacian();
            let mut gpu = |l: &[f32], w, h, levels, sym| host.and_then(|f| f(l, w, h, levels, sym));
            let data = LocalTone::new_with(
                &lum,
                w,
                h,
                rendered,
                anchor.exposure,
                fit,
                host.map(|_| &mut gpu as &mut crate::rm_local_tone::LaplacianFn<'_>),
            )
            .gpu_data();
            let bytes = data.len() * std::mem::size_of::<f32>();
            (data, bytes)
        })
    }
}

/// The scene luminance of the measurement copy at the anchor, Exposure in: the
/// shader's luminance of each box's mean colour taken through the anchor's matrix.
fn anchored_luminance(reduced: &crate::Reduced, anchor: &Anchor) -> (Vec<f32>, usize, usize) {
    let (r, g, b) = (&reduced.r, &reduced.g, &reduced.b);
    let (w, h) = (reduced.width, reduced.height);
    let scale = anchor.exposure.exp2();
    let lum = (0..w * h)
        .map(|i| scale * luma(mul(anchor.matrix, [r[i], g[i], b[i]])))
        .collect();
    (lum, w, h)
}

impl Tool for RmLocalTone {
    const ID: &'static str = "rm_local_tone";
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
        if settings.shadows == 0.0 && settings.highlights == 0.0 {
            return None;
        }
        // The sliders alone in the slot a mask adds to. The second slot says a map
        // is handed over (0 for a call with no photo, a mask's own).
        let handed = f32::from(u8::from(Self::map(settings, cx).is_some()));
        Some(vec![
            [
                settings.shadows / SLIDER_SCALE,
                settings.highlights / SLIDER_SCALE,
                0.0,
                0.0,
            ],
            [handed, 0.0, 0.0, 0.0],
        ])
    }

    fn pixel_data(&self, settings: &Settings, cx: &Context) -> Option<Data> {
        if settings.shadows == 0.0 && settings.highlights == 0.0 {
            return None;
        }
        Self::map(settings, cx)
    }
}

const WGSL: &str = r#"
// `rm_local_tone_log_gain` of src-tauri/src/shaders/modules.wgsl, and
// `ag_stage_local_tone`'s `c *= exp2(log_gain)`, the map and curves read from the
// tool's data: `ag_data(AG_DATA_AT_RM_LOCAL_TONE + k)` is `LocalTone::gpu_data`.
// `ag_param(p)` holds the summed sliders, Shadows (x) and Highlights (y) over 100
// (the global edit's and each mask's share); `ag_param(p + 1)` holds 1 (x) when a
// map is handed over. The gain, log2, is left in `ag_log_gain` for the tools after.
// One exit per function; the app's shader runs the same on WARP.
const RM_LOCAL_TONE_AT: u32 = AG_DATA_AT_RM_LOCAL_TONE;
const RM_LOCAL_TONE_CURVE: u32 = 50u;
const RM_LOCAL_TONE_CURVES_AT: u32 = 4u;
const RM_LOCAL_TONE_PIX_AT: u32 = 204u;
const RM_LOCAL_TONE_PAIR_AT: u32 = 404u;
const RM_LOCAL_TONE_GRIDS_AT: u32 = 420u;
const RM_LOCAL_TONE_FLOOR: f32 = 6.1035156e-5;
const RM_LOCAL_TONE_SAME_POWER: f32 = 1.7;
const RM_LOCAL_TONE_OPPOSITE_RATE: f32 = 2.4;

fn rm_local_tone_curve(at: u32, x: f32) -> f32 {
    let lo = ag_data(RM_LOCAL_TONE_AT + at);
    let hi = ag_data(RM_LOCAL_TONE_AT + at + 1u);
    let f = clamp((x - lo) / (hi - lo) * 48.0 - 0.5, 0.0, 47.0);
    let j = min(u32(f), 46u);
    let a = ag_data(RM_LOCAL_TONE_AT + at + 2u + j);
    return a + (ag_data(RM_LOCAL_TONE_AT + at + 3u + j) - a) * (f - f32(j));
}

fn rm_local_tone_ramp(ratio: f32, same: bool) -> f32 {
    let r = clamp(ratio, 0.0, 1.0);
    if (same) {
        return pow(r, RM_LOCAL_TONE_SAME_POWER);
    }
    return (1.0 - exp(-RM_LOCAL_TONE_OPPOSITE_RATE * r)) / (1.0 - exp(-RM_LOCAL_TONE_OPPOSITE_RATE));
}

fn rm_local_tone_corner(idx: u32, cells: u32, l: f32) -> f32 {
    let g = RM_LOCAL_TONE_AT + RM_LOCAL_TONE_GRIDS_AT + idx;
    let lap_hat = ag_data(g) * l + ag_data(g + cells);
    let d = ag_data(g + 2u * cells) * l + ag_data(g + 3u * cells);
    return l + exp(-0.5 * d * d) * (lap_hat - l);
}

fn rm_local_tone_gain_at(coord: vec2<f32>, size: vec2<f32>, lum: f32, s: f32, h: f32) -> f32 {
    if (s == 0.0 && h == 0.0) {
        return 0.0;
    }
    let own = log2(clamp(lum, RM_LOCAL_TONE_FLOOR, 1e12));
    let w = max(u32(ag_data(RM_LOCAL_TONE_AT)), 1u);
    let ht = max(u32(ag_data(RM_LOCAL_TONE_AT + 1u)), 1u);
    let fx = clamp((coord.x + 0.5) * (f32(w) / size.x) - 0.5, 0.0, f32(w - 1u));
    let fy = clamp((coord.y + 0.5) * (f32(ht) / size.y) - 0.5, 0.0, f32(ht - 1u));
    let ix = u32(fx);
    let iy = u32(fy);
    let jx = min(ix + 1u, w - 1u);
    let jy = min(iy + 1u, ht - 1u);
    let tx = fx - f32(ix);
    let ty = fy - f32(iy);
    let cells = w * ht;
    let base = (1.0 - tx) * (1.0 - ty) * rm_local_tone_corner(iy * w + ix, cells, own)
        + tx * (1.0 - ty) * rm_local_tone_corner(iy * w + jx, cells, own)
        + (1.0 - tx) * ty * rm_local_tone_corner(jy * w + ix, cells, own)
        + tx * ty * rm_local_tone_corner(jy * w + jx, cells, own);
    var blend = vec4<f32>(0.0);
    var pair_shift = 0.0;
    if (s != 0.0 && h != 0.0) {
        let same = (s > 0.0) == (h > 0.0);
        let c = select(select(3u, 1u, h < 0.0), select(2u, 0u, h > 0.0), s > 0.0);
        let a = min(abs(s), 1.0);
        let b = min(abs(h), 1.0);
        let lo = min(a, b);
        let hi = max(a, b);
        let pair = RM_LOCAL_TONE_AT + RM_LOCAL_TONE_PAIR_AT;
        blend = vec4<f32>(
            ag_data(pair + 4u + 2u * c) * rm_local_tone_ramp(b / a, same),
            ag_data(pair + select(2u, 0u, s > 0.0)),
            ag_data(pair + 5u + 2u * c) * rm_local_tone_ramp(a / b, same),
            ag_data(pair + select(1u, 3u, h > 0.0)),
        );
        pair_shift = ag_data(pair + 12u + c) * lo * rm_local_tone_ramp(lo / hi, same);
    }
    var sg = 0.0;
    if (s != 0.0) {
        let k = select(2u, 0u, s > 0.0);
        let g = rm_local_tone_curve(RM_LOCAL_TONE_CURVES_AT + k * RM_LOCAL_TONE_CURVE, base);
        let pg = rm_local_tone_curve(RM_LOCAL_TONE_PIX_AT + k * RM_LOCAL_TONE_CURVE, own);
        sg = (g + blend.x * (blend.y - g) + pg) * min(abs(s), 1.0);
    }
    var hg = 0.0;
    if (h != 0.0) {
        let k = select(1u, 3u, h > 0.0);
        let g = rm_local_tone_curve(RM_LOCAL_TONE_CURVES_AT + k * RM_LOCAL_TONE_CURVE, base);
        let pg = rm_local_tone_curve(RM_LOCAL_TONE_PIX_AT + k * RM_LOCAL_TONE_CURVE, own);
        hg = (g + blend.z * (blend.w - g) + pg) * min(abs(h), 1.0);
    }
    return sg + hg + pair_shift;
}

fn rm_local_tone(c: vec3<f32>, px: Px) -> vec3<f32> {
    let head = ag_param(px.p);
    let aux = ag_param(px.p + 1u);
    let handed = aux.x > 0.0;
    let gain = rm_local_tone_gain_at(
        vec2<f32>(px.coord),
        ag_size(),
        dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)),
        select(0.0, head.x, handed),
        select(0.0, head.y, handed),
    );
    ag_log_gain = gain;
    return c * exp2(gain);
}
"#;
