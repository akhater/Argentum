//! DNG Standard: the picture a DNG renderer makes of a RAW by default.
//! Argentum's own default rendering, as the app has it since 26.41.13.
//!
//! Two things, in the order a DNG renderer does them, at the end of the
//! scene-linear tools:
//!
//! 1. **A per-camera exposure offset**, the BaselineExposure Camera Raw gives
//!    each body. It comes from the app's table (`mods/dng_baseline.tsv`,
//!    itself from RAWmakase), by make and model. A brighter body's
//!    highlights roll off above a knee rather than clip.
//! 2. **Adobe's default tone curve**, the DNG SDK's "ACR3" curve, applied in
//!    linear ProPhoto RGB to each pixel's largest and smallest channel, with
//!    the middle one kept in its place between them - Adobe's RGBTone - so a
//!    colour keeps its hue as the curve brightens it.
//!
//! The result is linear sRGB again; the frame's sRGB encode clips what lies
//! outside it, as the app's `linear_to_srgb` does.
//!
//! THE APP'S STAGE
//!
//! This is the app's RAW tone stage in its DNG Standard and Linear modes
//! (3 and 4 of `ag_stage_tone`, `src-tauri/src/shaders/modules.wgsl`): linear
//! sRGB to linear ProPhoto, capped at white, RGBTone through the photo's
//! 16-point curve, back to linear sRGB. `linear` is mode 4: the curve of the
//! offset alone, without Adobe's.
//!
//! - Rest: `enabled` off. The tool then hands no parameters, the flag in
//!   parameter 0 is 0 and the colour passes unchanged. The tool is on by default
//!   (it is the app's rendering), so settings at zero are a rendering, not rest.
//! - Masks: `Masks::None`. The tone stage is the photo's; a mask adds nothing.
//! - Where the app calls it: `ag_stage_tone`, right after its tone mapper. The
//!   host decides which mode runs (`raw_tone_mode`, RAW photos only) and hands
//!   the photo's offset as `baseline_exposure_ev`.
//! - The tool's own call, `ag_dng_standard(c, px)`, is the whole stage on linear
//!   sRGB (without the frame's encode). For Camera Look (mode 5) the host calls
//!   its three steps itself, `rm_camera_look`'s two halves between them, as the
//!   app's `ag_dng_standard` does with a look:
//!   `ag_dng_standard_to_prophoto(c)`, `ag_dng_standard_tone(c, slot)` (the
//!   curve; `slot` is `AG_AT_AG_DNG_STANDARD`) and `ag_dng_standard_from_prophoto(c)`.
//!   The app's own function of that name is its to rename when it takes the
//!   tool over.
//!
//! COPIED FROM THE APP @ c786c146
//!
//! - The ACR3 curve, the knee, the offset's tone and the table lookup:
//!   `src-tauri/src/mods/dng_standard.rs`. The curve itself is RawTherapee's
//!   copy (`rtengine/dcp.cc` @ ca9234b1) of the Adobe DNG SDK's
//!   (`dng_render.cpp`), under the DNG SDK licence
//!   (docs/licenses/Adobe-DNG-SDK.txt).
//! - Model names compared in full: `same_model` in
//!   `src-tauri/src/mods/profiles.rs`.
//! - RGBTone and the ProPhoto matrices: `rt_rgb_tone` (RawTherapee
//!   `rtengine/curves.h` @ 46b92d8e, their port of the DNG SDK's
//!   `RefBaselineRGBTone`) and `ag_dng_standard` in
//!   `src-tauri/src/shaders/modules.wgsl`, run in the pixel pass.
//!
//! WHAT CHANGED IN THE COPY
//!
//! - The curve is the app's own 16 points (`curve_points`, or `linear_points`
//!   for Linear, copied below), handed as parameters and splined by the same
//!   `apply_curve`, so the tool is the app's tone stage in modes 3 and 4 to the
//!   last bit of the points. An exact 1025-sample curve was drawn here before,
//!   within half an 8-bit level of the app's spline: close, not the same.
//! - The offset is a setting, the photo's own by default (`defaults_for`),
//!   so an edit keeps it when the table changes, as the app keeps its curve
//!   in the edit.
//! - The photo's levels, for a row that holds its sample's (Canon), are
//!   taken from the decoded image (`decoded_levels`), as the app takes them
//!   from rawler without decoding the pixels: the same numbers.
//! - Not yet read: a DNG's own BaselineExposure and the ISO (below a body's
//!   lowest native ISO the app takes a stop off). The engine's `Source`
//!   carries the decoded image, not the file's metadata; until it does, every
//!   file takes its body's row.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::{Context, Field, Masks, Pixel, Section, Source, Stage, Tool};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Off leaves the scene-linear picture as it is, encoded as plain sRGB.
    pub enabled: bool,
    /// The body's exposure offset, before the curve.
    pub baseline_exposure_ev: f32,
    /// Linear, the mode of the app's tone stage with the offset alone: no Adobe curve.
    pub linear: bool,
}

/// The table's median offset, as the app takes a photo it cannot read. A
/// photo's own starting point is its body's (`Tool::defaults_for`).
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            baseline_exposure_ev: baseline("", "", None),
            linear: false,
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("enabled"),
        Field::new("linear"),
        Field::new("baseline_exposure_ev")
            .range(-3.0, 3.0)
            .step(0.01)
            .unit("EV")
            .advanced(),
    ];
}

#[derive(Default)]
pub struct AgDngStandard;

impl Tool for AgDngStandard {
    const ID: &'static str = "ag_dng_standard";
    const STAGE: Stage = Stage::SceneLinear;
    const SECTION: Section = Section::Tone;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 1 + POINTS,
        detail: false,
        masks: Masks::None,
        data: 0,
    });
    type Settings = Settings;

    fn defaults_for(&self, source: &Source) -> Settings {
        Settings {
            baseline_exposure_ev: baseline(
                &source.raw.clean_make,
                &source.raw.clean_model,
                decoded_levels(&source.raw),
            ),
            ..Settings::default()
        }
    }

    /// The app's own 16 points (`curve_points`, or `linear_points` for
    /// Linear), as its shader takes them: a header of the flag and the count,
    /// then a point to a parameter.
    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        if !settings.enabled {
            return None;
        }
        let ev = settings.baseline_exposure_ev;
        let points = if settings.linear {
            linear_points(ev)
        } else {
            curve_points(ev)
        };
        let mut params = vec![[1.0, points.len() as f32, 0.0, 0.0]];
        params.extend(points.iter().map(|[x, y]| [*x, *y, 0.0, 0.0]));
        Some(params)
    }
}

/// How many points the app's shader reads a tone curve by.
const POINTS: usize = 16;

const KNEE: f32 = 0.5;

/// Adobe's curve, by straight-line interpolation: `acr3` of the app's
/// `mods/dng_standard.rs`.
fn acr3(v: f32) -> f32 {
    let table = &ADOBE_CAMERA_RAW_DEFAULT_CURVE;
    let x = v.clamp(0.0, 1.0) * (table.len() - 1) as f32;
    let i = (x as usize).min(table.len() - 2);
    let f = x - i as f32;
    table[i] + (table[i + 1] - table[i]) * f
}

/// Linear light, before the offset, to linear light out: `tone`.
fn tone(v: f32, ev: f32) -> f32 {
    acr3(exposed(v, ev))
}

/// Linear light, before the offset, to linear light after it, no tone curve:
/// `exposed`.
fn exposed(v: f32, ev: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    let gain = ev.exp2();
    if ev >= 0.0 {
        shoulder(v * gain, gain)
    } else {
        gain * v + (1.0 - gain) * v.powi(3)
    }
}

/// Untouched up to the knee, then compressed so that `white` lands on 1:
/// `shoulder`.
fn shoulder(x: f32, white: f32) -> f32 {
    if white <= 1.0 || x <= KNEE {
        return x.min(1.0);
    }
    let room_in = white - KNEE;
    let room_out = 1.0 - KNEE;
    let squeeze = (room_in - room_out) / (room_in * room_out);
    let above = x - KNEE;
    (KNEE + above / (1.0 + above * squeeze)).min(1.0)
}

/// The photo's curve as the app hands its shader: 16 points on sRGB-encoded
/// values, `x` and `y` in 0 to 255 (`curve_points`).
pub fn curve_points(ev: f32) -> Vec<[f32; 2]> {
    sixteen_points(|v| tone(v, ev))
}

/// The same 16 points without Adobe's curve, the offset alone
/// (`linear_points`).
pub fn linear_points(ev: f32) -> Vec<[f32; 2]> {
    sixteen_points(|v| exposed(v, ev))
}

/// `sixteen_points`: spaced as the 1.3rd power of an even step, crowding the
/// shadows, where the curve bends most per code value.
fn sixteen_points(curve: impl Fn(f32) -> f32) -> Vec<[f32; 2]> {
    (0..POINTS)
        .map(|i| {
            let x = (i as f32 / (POINTS - 1) as f32).powf(1.3);
            [
                x * 255.0,
                crate::colour::srgb_encode(curve(crate::colour::srgb_decode(x))) * 255.0,
            ]
        })
        .collect()
}

/// Adobe's default tone curve: 1025 samples of linear light in [0, 1], linear
/// light out, read by straight-line interpolation as the DNG SDK reads it.
/// Copyright Adobe Inc., distributed under the DNG SDK licence:
/// docs/licenses/Adobe-DNG-SDK.txt.
// Measured samples: 0.70711 is the curve at one point, not 1/sqrt(2).
#[rustfmt::skip]
#[allow(clippy::approx_constant)]
const ADOBE_CAMERA_RAW_DEFAULT_CURVE: [f32; 1025] = [
    0.00000, 0.00078, 0.00160, 0.00242, 0.00314, 0.00385, 0.00460, 0.00539,
    0.00623, 0.00712, 0.00806, 0.00906, 0.01012, 0.01122, 0.01238, 0.01359,
    0.01485, 0.01616, 0.01751, 0.01890, 0.02033, 0.02180, 0.02331, 0.02485,
    0.02643, 0.02804, 0.02967, 0.03134, 0.03303, 0.03475, 0.03648, 0.03824,
    0.04002, 0.04181, 0.04362, 0.04545, 0.04730, 0.04916, 0.05103, 0.05292,
    0.05483, 0.05675, 0.05868, 0.06063, 0.06259, 0.06457, 0.06655, 0.06856,
    0.07057, 0.07259, 0.07463, 0.07668, 0.07874, 0.08081, 0.08290, 0.08499,
    0.08710, 0.08921, 0.09134, 0.09348, 0.09563, 0.09779, 0.09996, 0.10214,
    0.10433, 0.10652, 0.10873, 0.11095, 0.11318, 0.11541, 0.11766, 0.11991,
    0.12218, 0.12445, 0.12673, 0.12902, 0.13132, 0.13363, 0.13595, 0.13827,
    0.14061, 0.14295, 0.14530, 0.14765, 0.15002, 0.15239, 0.15477, 0.15716,
    0.15956, 0.16197, 0.16438, 0.16680, 0.16923, 0.17166, 0.17410, 0.17655,
    0.17901, 0.18148, 0.18395, 0.18643, 0.18891, 0.19141, 0.19391, 0.19641,
    0.19893, 0.20145, 0.20398, 0.20651, 0.20905, 0.21160, 0.21416, 0.21672,
    0.21929, 0.22185, 0.22440, 0.22696, 0.22950, 0.23204, 0.23458, 0.23711,
    0.23963, 0.24215, 0.24466, 0.24717, 0.24967, 0.25216, 0.25465, 0.25713,
    0.25961, 0.26208, 0.26454, 0.26700, 0.26945, 0.27189, 0.27433, 0.27676,
    0.27918, 0.28160, 0.28401, 0.28641, 0.28881, 0.29120, 0.29358, 0.29596,
    0.29833, 0.30069, 0.30305, 0.30540, 0.30774, 0.31008, 0.31241, 0.31473,
    0.31704, 0.31935, 0.32165, 0.32395, 0.32623, 0.32851, 0.33079, 0.33305,
    0.33531, 0.33756, 0.33981, 0.34205, 0.34428, 0.34650, 0.34872, 0.35093,
    0.35313, 0.35532, 0.35751, 0.35969, 0.36187, 0.36404, 0.36620, 0.36835,
    0.37050, 0.37264, 0.37477, 0.37689, 0.37901, 0.38112, 0.38323, 0.38533,
    0.38742, 0.38950, 0.39158, 0.39365, 0.39571, 0.39777, 0.39982, 0.40186,
    0.40389, 0.40592, 0.40794, 0.40996, 0.41197, 0.41397, 0.41596, 0.41795,
    0.41993, 0.42191, 0.42388, 0.42584, 0.42779, 0.42974, 0.43168, 0.43362,
    0.43554, 0.43747, 0.43938, 0.44129, 0.44319, 0.44509, 0.44698, 0.44886,
    0.45073, 0.45260, 0.45447, 0.45632, 0.45817, 0.46002, 0.46186, 0.46369,
    0.46551, 0.46733, 0.46914, 0.47095, 0.47275, 0.47454, 0.47633, 0.47811,
    0.47989, 0.48166, 0.48342, 0.48518, 0.48693, 0.48867, 0.49041, 0.49214,
    0.49387, 0.49559, 0.49730, 0.49901, 0.50072, 0.50241, 0.50410, 0.50579,
    0.50747, 0.50914, 0.51081, 0.51247, 0.51413, 0.51578, 0.51742, 0.51906,
    0.52069, 0.52232, 0.52394, 0.52556, 0.52717, 0.52878, 0.53038, 0.53197,
    0.53356, 0.53514, 0.53672, 0.53829, 0.53986, 0.54142, 0.54297, 0.54452,
    0.54607, 0.54761, 0.54914, 0.55067, 0.55220, 0.55371, 0.55523, 0.55673,
    0.55824, 0.55973, 0.56123, 0.56271, 0.56420, 0.56567, 0.56715, 0.56861,
    0.57007, 0.57153, 0.57298, 0.57443, 0.57587, 0.57731, 0.57874, 0.58017,
    0.58159, 0.58301, 0.58443, 0.58583, 0.58724, 0.58864, 0.59003, 0.59142,
    0.59281, 0.59419, 0.59556, 0.59694, 0.59830, 0.59966, 0.60102, 0.60238,
    0.60373, 0.60507, 0.60641, 0.60775, 0.60908, 0.61040, 0.61173, 0.61305,
    0.61436, 0.61567, 0.61698, 0.61828, 0.61957, 0.62087, 0.62216, 0.62344,
    0.62472, 0.62600, 0.62727, 0.62854, 0.62980, 0.63106, 0.63232, 0.63357,
    0.63482, 0.63606, 0.63730, 0.63854, 0.63977, 0.64100, 0.64222, 0.64344,
    0.64466, 0.64587, 0.64708, 0.64829, 0.64949, 0.65069, 0.65188, 0.65307,
    0.65426, 0.65544, 0.65662, 0.65779, 0.65897, 0.66013, 0.66130, 0.66246,
    0.66362, 0.66477, 0.66592, 0.66707, 0.66821, 0.66935, 0.67048, 0.67162,
    0.67275, 0.67387, 0.67499, 0.67611, 0.67723, 0.67834, 0.67945, 0.68055,
    0.68165, 0.68275, 0.68385, 0.68494, 0.68603, 0.68711, 0.68819, 0.68927,
    0.69035, 0.69142, 0.69249, 0.69355, 0.69461, 0.69567, 0.69673, 0.69778,
    0.69883, 0.69988, 0.70092, 0.70196, 0.70300, 0.70403, 0.70506, 0.70609,
    0.70711, 0.70813, 0.70915, 0.71017, 0.71118, 0.71219, 0.71319, 0.71420,
    0.71520, 0.71620, 0.71719, 0.71818, 0.71917, 0.72016, 0.72114, 0.72212,
    0.72309, 0.72407, 0.72504, 0.72601, 0.72697, 0.72794, 0.72890, 0.72985,
    0.73081, 0.73176, 0.73271, 0.73365, 0.73460, 0.73554, 0.73647, 0.73741,
    0.73834, 0.73927, 0.74020, 0.74112, 0.74204, 0.74296, 0.74388, 0.74479,
    0.74570, 0.74661, 0.74751, 0.74842, 0.74932, 0.75021, 0.75111, 0.75200,
    0.75289, 0.75378, 0.75466, 0.75555, 0.75643, 0.75730, 0.75818, 0.75905,
    0.75992, 0.76079, 0.76165, 0.76251, 0.76337, 0.76423, 0.76508, 0.76594,
    0.76679, 0.76763, 0.76848, 0.76932, 0.77016, 0.77100, 0.77183, 0.77267,
    0.77350, 0.77432, 0.77515, 0.77597, 0.77680, 0.77761, 0.77843, 0.77924,
    0.78006, 0.78087, 0.78167, 0.78248, 0.78328, 0.78408, 0.78488, 0.78568,
    0.78647, 0.78726, 0.78805, 0.78884, 0.78962, 0.79040, 0.79118, 0.79196,
    0.79274, 0.79351, 0.79428, 0.79505, 0.79582, 0.79658, 0.79735, 0.79811,
    0.79887, 0.79962, 0.80038, 0.80113, 0.80188, 0.80263, 0.80337, 0.80412,
    0.80486, 0.80560, 0.80634, 0.80707, 0.80780, 0.80854, 0.80926, 0.80999,
    0.81072, 0.81144, 0.81216, 0.81288, 0.81360, 0.81431, 0.81503, 0.81574,
    0.81645, 0.81715, 0.81786, 0.81856, 0.81926, 0.81996, 0.82066, 0.82135,
    0.82205, 0.82274, 0.82343, 0.82412, 0.82480, 0.82549, 0.82617, 0.82685,
    0.82753, 0.82820, 0.82888, 0.82955, 0.83022, 0.83089, 0.83155, 0.83222,
    0.83288, 0.83354, 0.83420, 0.83486, 0.83552, 0.83617, 0.83682, 0.83747,
    0.83812, 0.83877, 0.83941, 0.84005, 0.84069, 0.84133, 0.84197, 0.84261,
    0.84324, 0.84387, 0.84450, 0.84513, 0.84576, 0.84639, 0.84701, 0.84763,
    0.84825, 0.84887, 0.84949, 0.85010, 0.85071, 0.85132, 0.85193, 0.85254,
    0.85315, 0.85375, 0.85436, 0.85496, 0.85556, 0.85615, 0.85675, 0.85735,
    0.85794, 0.85853, 0.85912, 0.85971, 0.86029, 0.86088, 0.86146, 0.86204,
    0.86262, 0.86320, 0.86378, 0.86435, 0.86493, 0.86550, 0.86607, 0.86664,
    0.86720, 0.86777, 0.86833, 0.86889, 0.86945, 0.87001, 0.87057, 0.87113,
    0.87168, 0.87223, 0.87278, 0.87333, 0.87388, 0.87443, 0.87497, 0.87552,
    0.87606, 0.87660, 0.87714, 0.87768, 0.87821, 0.87875, 0.87928, 0.87981,
    0.88034, 0.88087, 0.88140, 0.88192, 0.88244, 0.88297, 0.88349, 0.88401,
    0.88453, 0.88504, 0.88556, 0.88607, 0.88658, 0.88709, 0.88760, 0.88811,
    0.88862, 0.88912, 0.88963, 0.89013, 0.89063, 0.89113, 0.89163, 0.89212,
    0.89262, 0.89311, 0.89360, 0.89409, 0.89458, 0.89507, 0.89556, 0.89604,
    0.89653, 0.89701, 0.89749, 0.89797, 0.89845, 0.89892, 0.89940, 0.89987,
    0.90035, 0.90082, 0.90129, 0.90176, 0.90222, 0.90269, 0.90316, 0.90362,
    0.90408, 0.90454, 0.90500, 0.90546, 0.90592, 0.90637, 0.90683, 0.90728,
    0.90773, 0.90818, 0.90863, 0.90908, 0.90952, 0.90997, 0.91041, 0.91085,
    0.91130, 0.91173, 0.91217, 0.91261, 0.91305, 0.91348, 0.91392, 0.91435,
    0.91478, 0.91521, 0.91564, 0.91606, 0.91649, 0.91691, 0.91734, 0.91776,
    0.91818, 0.91860, 0.91902, 0.91944, 0.91985, 0.92027, 0.92068, 0.92109,
    0.92150, 0.92191, 0.92232, 0.92273, 0.92314, 0.92354, 0.92395, 0.92435,
    0.92475, 0.92515, 0.92555, 0.92595, 0.92634, 0.92674, 0.92713, 0.92753,
    0.92792, 0.92831, 0.92870, 0.92909, 0.92947, 0.92986, 0.93025, 0.93063,
    0.93101, 0.93139, 0.93177, 0.93215, 0.93253, 0.93291, 0.93328, 0.93366,
    0.93403, 0.93440, 0.93478, 0.93515, 0.93551, 0.93588, 0.93625, 0.93661,
    0.93698, 0.93734, 0.93770, 0.93807, 0.93843, 0.93878, 0.93914, 0.93950,
    0.93986, 0.94021, 0.94056, 0.94092, 0.94127, 0.94162, 0.94197, 0.94231,
    0.94266, 0.94301, 0.94335, 0.94369, 0.94404, 0.94438, 0.94472, 0.94506,
    0.94540, 0.94573, 0.94607, 0.94641, 0.94674, 0.94707, 0.94740, 0.94774,
    0.94807, 0.94839, 0.94872, 0.94905, 0.94937, 0.94970, 0.95002, 0.95035,
    0.95067, 0.95099, 0.95131, 0.95163, 0.95194, 0.95226, 0.95257, 0.95289,
    0.95320, 0.95351, 0.95383, 0.95414, 0.95445, 0.95475, 0.95506, 0.95537,
    0.95567, 0.95598, 0.95628, 0.95658, 0.95688, 0.95718, 0.95748, 0.95778,
    0.95808, 0.95838, 0.95867, 0.95897, 0.95926, 0.95955, 0.95984, 0.96013,
    0.96042, 0.96071, 0.96100, 0.96129, 0.96157, 0.96186, 0.96214, 0.96242,
    0.96271, 0.96299, 0.96327, 0.96355, 0.96382, 0.96410, 0.96438, 0.96465,
    0.96493, 0.96520, 0.96547, 0.96574, 0.96602, 0.96629, 0.96655, 0.96682,
    0.96709, 0.96735, 0.96762, 0.96788, 0.96815, 0.96841, 0.96867, 0.96893,
    0.96919, 0.96945, 0.96971, 0.96996, 0.97022, 0.97047, 0.97073, 0.97098,
    0.97123, 0.97149, 0.97174, 0.97199, 0.97223, 0.97248, 0.97273, 0.97297,
    0.97322, 0.97346, 0.97371, 0.97395, 0.97419, 0.97443, 0.97467, 0.97491,
    0.97515, 0.97539, 0.97562, 0.97586, 0.97609, 0.97633, 0.97656, 0.97679,
    0.97702, 0.97725, 0.97748, 0.97771, 0.97794, 0.97817, 0.97839, 0.97862,
    0.97884, 0.97907, 0.97929, 0.97951, 0.97973, 0.97995, 0.98017, 0.98039,
    0.98061, 0.98082, 0.98104, 0.98125, 0.98147, 0.98168, 0.98189, 0.98211,
    0.98232, 0.98253, 0.98274, 0.98295, 0.98315, 0.98336, 0.98357, 0.98377,
    0.98398, 0.98418, 0.98438, 0.98458, 0.98478, 0.98498, 0.98518, 0.98538,
    0.98558, 0.98578, 0.98597, 0.98617, 0.98636, 0.98656, 0.98675, 0.98694,
    0.98714, 0.98733, 0.98752, 0.98771, 0.98789, 0.98808, 0.98827, 0.98845,
    0.98864, 0.98882, 0.98901, 0.98919, 0.98937, 0.98955, 0.98973, 0.98991,
    0.99009, 0.99027, 0.99045, 0.99063, 0.99080, 0.99098, 0.99115, 0.99133,
    0.99150, 0.99167, 0.99184, 0.99201, 0.99218, 0.99235, 0.99252, 0.99269,
    0.99285, 0.99302, 0.99319, 0.99335, 0.99351, 0.99368, 0.99384, 0.99400,
    0.99416, 0.99432, 0.99448, 0.99464, 0.99480, 0.99495, 0.99511, 0.99527,
    0.99542, 0.99558, 0.99573, 0.99588, 0.99603, 0.99619, 0.99634, 0.99649,
    0.99664, 0.99678, 0.99693, 0.99708, 0.99722, 0.99737, 0.99751, 0.99766,
    0.99780, 0.99794, 0.99809, 0.99823, 0.99837, 0.99851, 0.99865, 0.99879,
    0.99892, 0.99906, 0.99920, 0.99933, 0.99947, 0.99960, 0.99974, 0.99987,
    1.00000,
];

// ---------------------------------------------------------------------------
// The offset: from src-tauri/src/mods/dng_standard.rs and
// src-tauri/src/mods/profiles.rs @ c786c146.
// ---------------------------------------------------------------------------

/// A body's offset: its row, moved by `white_shift` when the row holds its
/// sample's levels; else the median of its make's rows, else the median of
/// every row. `baseline_in` in the app, given the make, the model and the
/// photo's black and white as decoded (`decoded_levels`).
pub fn baseline(make: &str, model: &str, levels: Option<[f32; 2]>) -> f32 {
    let rows = rows();
    let of_make = |row: &&Row| same_make(&row.make, make);
    let listed = rows.iter().filter(of_make).find(|row| {
        row.names.iter().any(|name| {
            same_model(name, model) || same_model(&format!("{} {}", row.make, name), model)
        })
    });
    if let Some(row) = listed {
        return row.ev + white_shift(row.levels, levels);
    }
    // A body not listed is predicted better by its own make than by every row.
    if let Some(ev) = median(rows.iter().filter(of_make).map(|row| row.ev)) {
        return ev;
    }
    median(rows.iter().map(|row| row.ev)).unwrap_or(0.0)
}

/// How much more of the samples' range, in EV, a photo's levels take than
/// those of the sample its row was read from. Adobe takes a Canon's white
/// level by ISO speed and moves its BaselineExposure with it, so a picture
/// stays referenced to the samples' full range; a photo scaled by other
/// levels takes the difference. Since `photo` is what the photo is actually
/// scaled by, this holds whichever white level the decoder picks (rawler's
/// SpecularWhiteLevel, Adobe's NormalWhiteLevel).
///
/// From RAWmakase `white_shift`, `crates/rawmakase-model/src/
/// camera_profiles/reference.rs` @ a8c5d6d7 (v0.4.0, MIT), with the photo's
/// maximum taken as its sample's (same body, same bit depth). 0 without both.
pub fn white_shift(sample: Option<[f32; 3]>, photo: Option<[f32; 2]>) -> f32 {
    let (Some([sample_black, sample_white, maximum]), Some([black, white])) = (sample, photo)
    else {
        return 0.0;
    };
    let part = |black: f32, white: f32| {
        let (range, full) = (white - black, maximum - black);
        (range > 0.0 && full > 0.0).then(|| (range / full).log2())
    };
    match (part(black, white), part(sample_black, sample_white)) {
        (Some(photo), Some(sample)) => photo - sample,
        _ => 0.0,
    }
}

/// The black and white level a mosaic is scaled by, as decoded: the first
/// of each, as the app's develop takes them. None for sRAW and mRAW (three
/// values a pixel), whose levels mean something else.
pub fn decoded_levels(raw: &rawler::rawimage::RawImage) -> Option<[f32; 2]> {
    if raw.cpp != 1 {
        return None;
    }
    let black = raw.blacklevel.levels.first().map_or(0.0, |v| v.as_f32());
    let white = *raw.whitelevel.0.first()? as f32;
    Some([black, white])
}

/// One body of the table.
struct Row {
    make: String,
    /// The model and its other names.
    names: Vec<String>,
    ev: f32,
    /// The black, white and maximum of the sample `ev` was read from (Canon).
    levels: Option<[f32; 3]>,
}

/// The app's table, read once: one definition for both. Its fourth column,
/// the lowest native ISO, is for the ISO rule the engine cannot apply yet.
/// Its `before` lines are the offsets the app's edits saved before its
/// baseline rule keep; an engine edit keeps its own offset as a setting, so
/// a new one takes the rows.
fn rows() -> &'static [Row] {
    static ROWS: OnceLock<Vec<Row>> = OnceLock::new();
    ROWS.get_or_init(|| parse_rows(include_str!("../../../src/mods/dng_baseline.tsv")))
}

fn parse_rows(text: &str) -> Vec<Row> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        // An older edit's offset (the app's `with_before_lines`), not a body.
        .filter(|line| !line.starts_with("before	"))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [make, names, ev, _lowest_iso, levels] = fields[..] else {
                return None;
            };
            Some(Row {
                make: make.to_string(),
                names: names.split('|').map(str::to_string).collect(),
                ev: ev.parse().ok()?,
                levels: parse_levels(levels),
            })
        })
        .collect()
}

/// "black,white,maximum", or nothing.
fn parse_levels(text: &str) -> Option<[f32; 3]> {
    let values: Vec<f32> = text
        .split(',')
        .map(|v| v.trim().parse().ok())
        .collect::<Option<_>>()?;
    values.try_into().ok()
}

/// Makers are written many ways: "NIKON CORPORATION", "Nikon"; "OM Digital",
/// "OM Digital Solutions". Letters and digits only, and one may lead the other.
fn same_make(a: &str, b: &str) -> bool {
    let squash = |s: &str| -> String {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let (a, b) = (squash(a), squash(b));
    !a.is_empty() && !b.is_empty() && (a.starts_with(&b) || b.starts_with(&a))
}

fn median(values: impl Iterator<Item = f32>) -> Option<f32> {
    let mut values: Vec<f32> = values.collect();
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

/// Do two names refer to the same body? Whole normalised names, never a
/// prefix: EOS 7D must not match EOS 7D Mark II.
fn same_model(a: &str, b: &str) -> bool {
    let (a, b) = (normalise(a), normalise(b));
    !a.is_empty() && a == b
}

/// Lower-case, alphanumeric only, and the maker's name not repeated.
fn normalise(model: &str) -> String {
    let lower = model.trim().to_ascii_lowercase();
    // Company words carry no information about which body this is.
    const FILLER: [&str; 7] = ["corporation", "corp", "company", "co", "ltd", "inc", "co."];
    let mut words: Vec<&str> = lower
        .split_whitespace()
        .filter(|w| !FILLER.contains(w))
        .collect();
    // "canon canon eos 5d" -> "canon eos 5d", again after a filler word goes.
    while words.len() >= 2 && words[0] == words[1] {
        words.remove(0);
    }
    words
        .join("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

const WGSL: &str = r#"
// The app's RAW tone stage in DNG Standard and Linear (modes 3 and 4):
// `ag_dng_standard`, `rt_rgb_tone`, `ag_dng_tone` and `apply_curve` of
// src-tauri/src/shaders/modules.wgsl and shader.wgsl @ c786c146, reading the
// curve from the tool's parameters rather than the app's adjustments:
// `ag_param(p)` holds the flag (x) and the point count (y); the points follow,
// a point (x, y in 0 to 255) to a parameter. The host's tone stage still
// decides whether the mode is on.
const AG_DNG_STANDARD_SRGB_TO_PROPHOTO = mat3x3<f32>(
    vec3<f32>(0.5293458, 0.0983744, 0.0168832),
    vec3<f32>(0.3300728, 0.8734610, 0.1176725),
    vec3<f32>(0.1405813, 0.0281647, 0.8654443),
);
const AG_DNG_STANDARD_PROPHOTO_TO_SRGB = mat3x3<f32>(
    vec3<f32>(2.0340764, -0.2288134, -0.0085698),
    vec3<f32>(-0.7273343, 1.2317302, -0.1532866),
    vec3<f32>(-0.3067417, -0.0029169, 1.1618564),
);

fn ag_dng_standard_encode(v: f32) -> f32 {
    let c = clamp(v, 0.0, 1.0);
    return select(1.055 * pow(c, 1.0 / 2.4) - 0.055, c * 12.92, c <= 0.0031308);
}

fn ag_dng_standard_decode(e: f32) -> f32 {
    return select(pow((e + 0.055) / 1.055, 2.4), e / 12.92, e <= 0.04045);
}

fn ag_dng_standard_point(i: u32, p: u32) -> vec2<f32> {
    return ag_params[p + 1u + i].xy;
}

fn ag_dng_standard_hermite(x: f32, p1: vec2<f32>, p2: vec2<f32>, m1: f32, m2: f32) -> f32 {
    let dx = p2.x - p1.x;
    if (dx <= 0.0) { return p1.y; }
    let t = (x - p1.x) / dx;
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    return h00 * p1.y + h10 * m1 * dx + h01 * p2.y + h11 * m2 * dx;
}

// `apply_curve` of the app's shader.wgsl, for the photo's one curve.
fn ag_dng_standard_curve(val: f32, count: u32, p: u32) -> f32 {
    if (count < 2u) { return val; }
    let x = val * 255.0;
    let first = ag_dng_standard_point(0u, p);
    if (x <= first.x) { return first.y / 255.0; }
    let last = ag_dng_standard_point(count - 1u, p);
    if (x >= last.x) { return last.y / 255.0; }
    for (var i = 0u; i < 15u; i = i + 1u) {
        if (i >= count - 1u) { break; }
        let p2 = ag_dng_standard_point(i + 1u, p);
        if (x <= p2.x) {
            let p1 = ag_dng_standard_point(i, p);
            let p0 = ag_dng_standard_point(select(i - 1u, 0u, i == 0u), p);
            let p3 = ag_dng_standard_point(min(count - 1u, i + 2u), p);
            let delta_before = (p1.y - p0.y) / max(0.001, p1.x - p0.x);
            let delta_current = (p2.y - p1.y) / max(0.001, p2.x - p1.x);
            let delta_after = (p3.y - p2.y) / max(0.001, p3.x - p2.x);
            var tangent_at_p1: f32;
            var tangent_at_p2: f32;
            if (i == 0u) { tangent_at_p1 = delta_current; } else {
                if (delta_before * delta_current <= 0.0) { tangent_at_p1 = 0.0; } else { tangent_at_p1 = (delta_before + delta_current) / 2.0; }
            }
            if (i + 1u == count - 1u) { tangent_at_p2 = delta_current; } else {
                if (delta_current * delta_after <= 0.0) { tangent_at_p2 = 0.0; } else { tangent_at_p2 = (delta_current + delta_after) / 2.0; }
            }
            if (delta_current != 0.0) {
                let alpha = tangent_at_p1 / delta_current;
                let beta = tangent_at_p2 / delta_current;
                if (alpha * alpha + beta * beta > 9.0) {
                    let tau = 3.0 / sqrt(alpha * alpha + beta * beta);
                    tangent_at_p1 = tangent_at_p1 * tau;
                    tangent_at_p2 = tangent_at_p2 * tau;
                }
            }
            let result_y = ag_dng_standard_hermite(x, p1, p2, tangent_at_p1, tangent_at_p2);
            return clamp(result_y / 255.0, 0.0, 1.0);
        }
    }
    return last.y / 255.0;
}

/// One channel through the photo's curve, linear light in and out.
fn ag_dng_standard_channel(v: f32, count: u32, p: u32) -> f32 {
    return ag_dng_standard_decode(ag_dng_standard_curve(ag_dng_standard_encode(v), count, p));
}

// `rt_rgb_tone`, from RawTherapee rtengine/curves.h @ 46b92d8e (AdobeToneCurve::
// RGBTone): the largest and smallest channel go through the curve, the middle
// one keeps its place between them. On linear ProPhoto in 0 to 1.
fn ag_dng_standard_tone(c: vec3<f32>, p: u32) -> vec3<f32> {
    let count = u32(ag_param(p).y);
    let hi = max(c.r, max(c.g, c.b));
    let lo = min(c.r, min(c.g, c.b));
    let hi_toned = ag_dng_standard_channel(hi, count, p);
    if (hi - lo <= 1.0e-6) {
        return vec3<f32>(hi_toned);
    }
    let lo_toned = ag_dng_standard_channel(lo, count, p);
    return vec3<f32>(lo_toned) + (c - vec3<f32>(lo)) * ((hi_toned - lo_toned) / (hi - lo));
}

/// The picture in linear ProPhoto, each channel capped at the sensor's white:
/// where the curve starts, and where a film look starts too.
fn ag_dng_standard_to_prophoto(c: vec3<f32>) -> vec3<f32> {
    return clamp(AG_DNG_STANDARD_SRGB_TO_PROPHOTO * c, vec3<f32>(0.0), vec3<f32>(1.0));
}

/// Linear sRGB again; the frame's encode clips what lies outside it.
fn ag_dng_standard_from_prophoto(c: vec3<f32>) -> vec3<f32> {
    return AG_DNG_STANDARD_PROPHOTO_TO_SRGB * c;
}

// `ag_dng_standard` of modules.wgsl without a look and `judging`, less its sRGB
// encode, which the pixel pass does at the end. With a look the host calls the
// three steps itself, the look's two halves between them.
fn ag_dng_standard(c: vec3<f32>, px: Px) -> vec3<f32> {
    if (ag_param(px.p).x == 0.0) {
        return c;
    }
    return ag_dng_standard_from_prophoto(ag_dng_standard_tone(ag_dng_standard_to_prophoto(c), px.p));
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// A `before` line is never a body, however many columns it has; every
    /// other line of the app's table is one.
    #[test]
    fn before_lines_are_not_bodies() {
        assert!(parse_rows("before	Nikon	5	0.3	
").is_empty());
        let bodies = include_str!("../../../src/mods/dng_baseline.tsv")
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#') && !l.starts_with("before	"))
            .count();
        assert_eq!(rows().len(), bodies);
    }

    #[test]
    fn the_curve_is_adobes() {
        let table = &ADOBE_CAMERA_RAW_DEFAULT_CURVE;
        assert_eq!((table[0], table[1024]), (0.0, 1.0));
        // Middle grey comes out about a stop brighter.
        let at = 0.18 * 1024.0;
        let (i, f) = (at as usize, at - (at as usize) as f32);
        let grey = table[i] + (table[i + 1] - table[i]) * f;
        assert!((grey - 0.388).abs() < 0.001, "{grey}");
        assert!(table.windows(2).all(|w| w[0] <= w[1]), "only rises");
    }

    #[test]
    fn bodies_are_found_by_any_of_their_names() {
        assert_eq!(rows().len(), 280);
        assert_eq!(baseline("Canon", "EOS R6 Mark III", None), 0.25);
        assert_eq!(baseline("CANON", "EOS REBEL T3", None), -0.5);
        assert_eq!(baseline("Canon", "Canon EOS R6 Mark III", None), 0.25);
        // EOS R6 is listed, and is not EOS R6 Mark III.
        assert_eq!(baseline("Canon", "EOS R6", None), 0.35);
        // RAWmakase v0.4.6 added the R8 Mark II; it is not the R8.
        assert_eq!(baseline("Canon", "EOS R8 Mark II", None), 0.25);
        // Not listed: the table's median.
        assert_eq!(baseline("Nobody", "X1", None), 0.15);
    }

    #[test]
    fn canon_rows_carry_their_samples_levels() {
        assert_eq!(rows().iter().filter(|r| r.levels.is_some()).count(), 59);
        // The R6 Mark III's sample: black 512, white 13995. A photo decoded at
        // black 2048, white 14351 takes 0.0146 EV more; a Nikon row has no
        // levels and takes none.
        let r6 = baseline("Canon", "EOS R6 Mark III", Some([2048.0, 14351.0]));
        assert!((r6 - 0.2646).abs() < 0.001, "{r6}");
        assert_eq!(baseline("Nikon", "Z 6", Some([600.0, 15000.0])), 0.2);
    }

    /// RAWmakase's own case: the EOS 1100D's offset is -0.5 at its ISO 160
    /// sample's white of 11222 (black 2047), about 0 at ISO 400's 15000.
    #[test]
    fn a_photo_scaled_by_other_levels_takes_the_difference() {
        let sample = Some([2047.0, 11222.0, 16383.0]);
        assert_eq!(white_shift(sample, Some([2047.0, 11222.0])), 0.0);
        let iso_400 = -0.5 + white_shift(sample, Some([2047.0, 15000.0]));
        assert!(iso_400.abs() < 0.01, "{iso_400}");
        // A white nearer the top of the range is a darker scale, so more offset.
        assert!(white_shift(sample, Some([2047.0, 16000.0])) > 0.0);
        // A photo of the R6 Mark III as rawler decodes it: black 2048, white
        // 14351, against the sample's 512 and 13995.
        let r6 = white_shift(Some([512.0, 13995.0, 16383.0]), Some([2048.0, 14351.0]));
        assert!((r6 - 0.0146).abs() < 0.001, "{r6}");
        // Without both, or with levels that make no range, nothing.
        assert_eq!(white_shift(sample, None), 0.0);
        assert_eq!(white_shift(None, Some([0.0, 1.0])), 0.0);
        assert_eq!(white_shift(sample, Some([16000.0, 15000.0])), 0.0);
    }

    #[test]
    fn levels_are_read_whole_or_not_at_all() {
        assert_eq!(
            parse_levels("512,13995,16383"),
            Some([512.0, 13995.0, 16383.0])
        );
        assert_eq!(parse_levels(""), None);
        assert_eq!(parse_levels("512,13995"), None);
        assert_eq!(parse_levels("512,x,16383"), None);
    }
}
