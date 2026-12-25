//! Saturation curve: darktable 5.8.0's `satcurvergb` module. Saturation and
//! brilliance change with how saturated a colour already is, so vivid colours
//! can be held back, or dull ones lifted, and the rest left alone.
//!
//! A pixel's saturation is measured in darktable UCS 22 (its uniform colour
//! space) and divided by the most that space allows at the pixel's hue and
//! lightness inside the working gamut: 0 is grey, 1 the gamut's edge. Two
//! curves over that number give a factor each, 0 to 2: one for saturation, one
//! for brilliance (brightness and chroma together). Whatever a curve asks for,
//! saturation is rolled off above 80 % of the gamut's edge and never passes it.
//!
//! From darktable `release-5.8.0` (f3d05307): `src/iop/satcurvergb.c`
//! (`process`, `pixel_s_in_norm_ucs`, `apply_sat_and_brilliance_ucs`,
//! `satcurve_ucs_gamut_saturation`, `satcurve_lookup_gamut`,
//! `satcurve_soft_clip`, `lookup_lut`, `curve_to_factor`),
//! `src/common/colorspaces_inline_conversions.h` (the dt UCS conversions),
//! `src/common/darktable_ucs_22_helpers.h` (`dt_UCS_22_build_gamut_LUT`) and
//! `src/common/curve_tools.c` (`monotone_hermite_set`, `catmull_rom_val`,
//! `CurveDataSample`).
//!
//! What is here and what is not:
//! - darktable's default formula, dt UCS. Its JzAzBz formula is not ported.
//! - Its guided filter, near-neutral protection and noise protection are not
//!   ported: each pixel is read on its own, as darktable does with them off.
//! - darktable's curves are drawn by hand, up to 20 nodes each. Here each
//!   curve is three of its nodes, placed by the settings: `(0, muted)`,
//!   `(pivot, neutral)` and `(1, vivid)` for saturation, `(0, neutral)`,
//!   `(pivot, neutral)` and `(1, vivid)` for brilliance, through the same
//!   monotone Hermite spline, sampled as darktable samples it. A side left at
//!   0 is a flat stretch of the curve, which changes nothing.
//! - The working gamut is linear Rec. 2020, darktable's default working
//!   profile. The pass's colour is linear sRGB: it is taken to Rec. 2020 and
//!   back, so a colour outside sRGB arrives unclipped. Negative values are
//!   clipped in Rec. 2020 on the way in and out, as darktable clips them in
//!   its working profile.
//!
//! The two curves and the gamut's edge by hue are the tool's data
//! (`Tool::pixel_data`): 256 values a curve, then 512 for the gamut.
//!
//! Masks: `Masks::None`: the curves are not linear in the sliders.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

use crate::{Context, Data, Field, Masks, Pixel, Section, Stage, Tool};

/// Samples of a curve: `DT_IOP_SATCURVE_RES`.
pub const CURVE_RES: usize = 256;
/// Hues of the gamut table: `LUT_ELEM` (`src/common/math.h`).
pub const GAMUT_RES: usize = 512;
/// The tool's data: the saturation curve, the brilliance curve, the gamut.
pub const DATA: usize = 2 * CURVE_RES + GAMUT_RES;

/// A curve's value that changes nothing: a factor of 1 (`reset_channel_curve`).
const NEUTRAL: f32 = 0.5;
/// What a slider at 100 adds to a curve's node: the curve runs 0 to 1.
const SLIDER_SCALE: f32 = 200.0;

/// Linear Rec. 2020 to CIE XYZ (D65), row by row, from the primaries.
pub const REC2020_TO_XYZ: [[f32; 3]; 3] = [
    [0.636_958_05, 0.144_616_9, 0.168_880_98],
    [0.262_700_2, 0.677_998_07, 0.059_301_716],
    [0.0, 0.028_072_693, 1.060_985_1],
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Saturation of the most saturated colours, -100 (grey) to 100 (twice).
    pub vivid_saturation: f32,
    /// Saturation of the least saturated colours, likewise.
    pub muted_saturation: f32,
    /// Brilliance of the most saturated colours, likewise.
    pub vivid_brilliance: f32,
    /// Where vivid starts and muted ends, in percent of the gamut's edge.
    pub pivot: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vivid_saturation: 0.0,
            muted_saturation: 0.0,
            vivid_brilliance: 0.0,
            pivot: 30.0,
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("vivid_saturation")
            .range(-100.0, 100.0)
            .step(1.0),
        Field::new("muted_saturation")
            .range(-100.0, 100.0)
            .step(1.0),
        Field::new("vivid_brilliance")
            .range(-100.0, 100.0)
            .step(1.0),
        Field::new("pivot").range(5.0, 95.0).step(1.0).unit("%"),
    ];
}

impl Settings {
    fn is_rest(&self) -> bool {
        self.vivid_saturation == 0.0 && self.muted_saturation == 0.0 && self.vivid_brilliance == 0.0
    }

    /// The saturation curve's nodes and the brilliance curve's.
    pub fn nodes(&self) -> [[(f32, f32); 3]; 2] {
        let y = |slider: f32| (NEUTRAL + slider / SLIDER_SCALE).clamp(0.0, 1.0);
        let pivot = (self.pivot / 100.0).clamp(0.05, 0.95);
        [
            [
                (0.0, y(self.muted_saturation)),
                (pivot, NEUTRAL),
                (1.0, y(self.vivid_saturation)),
            ],
            [
                (0.0, NEUTRAL),
                (pivot, NEUTRAL),
                (1.0, y(self.vivid_brilliance)),
            ],
        ]
    }
}

// darktable f3d05307: src/common/curve_tools.c
// `monotone_hermite_set`: the tangents of a monotone Hermite spline through
// `nodes`, whose x rise strictly. One more than the nodes, as there.
fn monotone_hermite_set(nodes: &[(f32, f32)]) -> Vec<f32> {
    let n = nodes.len();
    let mut delta = vec![0.0f32; n];
    let mut m = vec![0.0f32; n + 1];
    for i in 0..n - 1 {
        delta[i] = (nodes[i + 1].1 - nodes[i].1) / (nodes[i + 1].0 - nodes[i].0);
    }
    delta[n - 1] = delta[n - 2];
    m[0] = delta[0];
    m[n - 1] = delta[n - 1];
    for i in 1..n - 1 {
        m[i] = (delta[i - 1] + delta[i]) * 0.5;
    }
    for i in 0..n {
        if delta[i].abs() < 2.0 * f32::MIN_POSITIVE {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let alpha = m[i] / delta[i];
            let beta = m[i + 1] / delta[i];
            let tau = alpha * alpha + beta * beta;
            if tau > 9.0 {
                m[i] = 3.0 * alpha * delta[i] / tau.sqrt();
                m[i + 1] = 3.0 * beta * delta[i] / tau.sqrt();
            }
        }
    }
    m
}

// darktable f3d05307: src/common/curve_tools.c
// `catmull_rom_val`, which evaluates a monotone Hermite spline too
// (`spline_val`): the cubic's weights in double precision, as C promotes them.
fn catmull_rom_val(nodes: &[(f32, f32)], xval: f32, tangents: &[f32]) -> f32 {
    let n = nodes.len();
    let ival = (0..n - 2).find(|&i| xval < nodes[i + 1].0).unwrap_or(n - 2);
    let (m0, m1) = (tangents[ival], tangents[ival + 1]);
    let h = nodes[ival + 1].0 - nodes[ival].0;
    let dx = (xval - nodes[ival].0) / h;
    let dx2 = dx * dx;
    let dx3 = dx * dx2;
    let (d2, d3) = (dx2 as f64, dx3 as f64);
    let h00 = ((2.0 * d3) - (3.0 * d2) + 1.0) as f32;
    let h10 = (d3 - (2.0 * d2) + dx as f64) as f32;
    let h01 = ((-2.0 * d3) + (3.0 * d2)) as f32;
    let h11 = (d3 - d2) as f32;
    (h00 * nodes[ival].1) + (h10 * h * m0) + (h01 * nodes[ival + 1].1) + (h11 * h * m1)
}

// darktable f3d05307: src/common/curve_tools.c, src/gui/draw.h
// `CurveDataSample` as `dt_draw_curve_calc_values` calls it for the module's
// table (`sync_channel_curve`): `CURVE_RES` samples over 0 to 1, each rounded
// to one of 65,536 levels and read back over 65,536
// (`dt_draw_curve_smaple_values`). The nodes here start at 0 and end at 1, so
// no sample lies outside them.
pub fn curve_lut(nodes: &[(f32, f32)]) -> Vec<f32> {
    const OUTPUT_MAX: f32 = 65535.0;
    let tangents = monotone_hermite_set(nodes);
    let res = (1.0 / (CURVE_RES - 1) as f64) as f32;
    (0..CURVE_RES)
        .map(|i| {
            let value = catmull_rom_val(nodes, i as f32 * res, &tangents);
            let level = ((value * OUTPUT_MAX) as f64 + 0.5) as i32;
            level.clamp(0, OUTPUT_MAX as i32) as f32 * (1.0 / 65536.0)
        })
        .collect()
}

// darktable f3d05307: src/common/darktable_ucs_22_helpers.h
// `Delta_H`: the difference of two angles, in -pi to pi.
fn delta_h(h_1: f32, h_2: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let mut diff = h_1 - h_2;
    if diff < -PI {
        diff += TAU;
    }
    if diff > PI {
        diff -= TAU;
    }
    diff
}

// darktable f3d05307: src/common/colorspaces_inline_conversions.h
// `xyY_to_dt_UCS_UV`: a chromaticity as dt UCS 22's U*' and V*'.
fn xy_to_ucs_uv(x: f32, y: f32) -> [f32; 2] {
    let u = -0.783_941 * x + 0.277_513 * y + 0.153_836_58;
    let v = 0.745_273_53 * x - 0.205_375_87 * y - 0.165_478_38;
    let d = 0.318_707_3 * x + 2.167_437 * y + 0.291_320_56;
    let div = if d >= 0.0 {
        d.max(f32::MIN_POSITIVE)
    } else {
        d.min(-f32::MIN_POSITIVE)
    };
    let (u, v) = (u / div, v / div);
    let u_star = 1.396_562_2 * u / (u.abs() + 1.492_173_6);
    let v_star = 1.451_395_4 * v / (v.abs() + 1.524_886_4);
    [
        -1.124_983_9 * u_star - 0.980_483_7 * v_star,
        1.863_233_2 * u_star + 1.971_853_1 * v_star,
    ]
}

// darktable f3d05307: src/common/darktable_ucs_22_helpers.h
// `dt_UCS_22_build_gamut_LUT`: for each of `GAMUT_RES` hues of dt UCS, the
// square of the colourfulness at the edge of the RGB space `to_xyz` (RGB to
// XYZ D65, row by row) describes. The edge is walked in CIE xy, around the
// triangle of the primaries, in steps of a fiftieth of a table cell.
pub fn gamut_lut(to_xyz: [[f32; 3]; 3]) -> Vec<f32> {
    use std::f32::consts::{PI, TAU};
    // D65xyY, src/common/colorspaces.h.
    const D65: [f32; 2] = [0.312_71, 0.329_02];
    let xy = |c: usize| {
        let (x, y, z) = (to_xyz[0][c], to_xyz[1][c], to_xyz[2][c]);
        let sum = x + y + z;
        [x / sum, y / sum]
    };
    let (red, green, blue) = (xy(0), xy(1), xy(2));
    let hue = |p: [f32; 2]| (p[1] - D65[1]).atan2(p[0] - D65[0]);
    let (h_red, h_green, h_blue) = (hue(red), hue(green), hue(blue));
    // Where the ray from white at `tan` crosses the edge from `a` to `b`.
    let cross = |a: [f32; 2], b: [f32; 2], tan: f32| {
        let t = (D65[1] - a[1] + tan * (a[0] - D65[0])) / (b[1] - a[1] + tan * (a[0] - b[0]));
        [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
    };
    let within = |t: f32| (0.0..=1.0).contains(&t);

    let mut lut = vec![0.0f32; GAMUT_RES];
    let mut count = vec![0.0f32; GAMUT_RES];
    let steps = 50 * GAMUT_RES;
    for i in 0..steps {
        let angle = -PI + i as f32 / steps as f32 * TAU;
        let tan = angle.tan();
        let t_1 = delta_h(angle, h_blue) / delta_h(h_red, h_blue);
        let t_2 = delta_h(angle, h_red) / delta_h(h_green, h_red);
        let t_3 = delta_h(angle, h_green) / delta_h(h_blue, h_green);
        let edge = if within(t_1) {
            cross(blue, red, tan)
        } else if within(t_2) {
            cross(red, green, tan)
        } else if within(t_3) {
            cross(green, blue, tan)
        } else {
            [0.0, 0.0]
        };
        let uv = xy_to_ucs_uv(edge[0], edge[1]);
        let h = uv[1].atan2(uv[0]);
        let mut index = ((GAMUT_RES - 1) as f32 * (h + PI) / TAU).round() as i32;
        if index < 0 {
            index += GAMUT_RES as i32;
        }
        if index >= GAMUT_RES as i32 {
            index -= GAMUT_RES as i32;
        }
        // The square of the colourfulness, as darktable stores it.
        lut[index as usize] += uv[0] * uv[0] + uv[1] * uv[1];
        count[index as usize] += 1.0;
    }
    lut.iter().zip(&count).map(|(v, n)| v / n.max(1.0)).collect()
}

/// The gamut table of the working space, made once.
fn working_gamut() -> &'static [f32] {
    static GAMUT: OnceLock<Vec<f32>> = OnceLock::new();
    GAMUT.get_or_init(|| gamut_lut(REC2020_TO_XYZ))
}

/// The data last made and the settings it was made for: the same settings hand
/// the pass the same `Arc`, which it then sends to the GPU once.
#[derive(Default)]
pub struct DtSaturationCurve {
    kept: Mutex<Option<([u32; 4], Data)>>,
}

impl Tool for DtSaturationCurve {
    const ID: &'static str = "dt_saturation_curve";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 1,
        detail: false,
        masks: Masks::None,
        data: DATA,
    });
    type Settings = Settings;

    /// One slot saying it is on; nothing while every slider is at 0.
    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        (!settings.is_rest()).then(|| vec![[1.0, 0.0, 0.0, 0.0]])
    }

    fn pixel_data(&self, settings: &Settings, _cx: &Context) -> Option<Data> {
        if settings.is_rest() {
            return None;
        }
        let key = [
            settings.vivid_saturation,
            settings.muted_saturation,
            settings.vivid_brilliance,
            settings.pivot,
        ]
        .map(f32::to_bits);
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((k, data)) = kept.as_ref()
            && *k == key
        {
            return Some(data.clone());
        }
        let [saturation, brilliance] = settings.nodes();
        let mut data = curve_lut(&saturation);
        data.extend(curve_lut(&brilliance));
        data.extend_from_slice(working_gamut());
        let data = Arc::new(data);
        *kept = Some((key, data.clone()));
        Some(data)
    }
}

const WGSL: &str = r#"
// darktable f3d05307: src/iop/satcurvergb.c and
// src/common/colorspaces_inline_conversions.h, the dt UCS formula of `process`
// with the guided filter off, written for one pixel. The tool's data is the
// saturation curve (256 values), the brilliance curve (256) and the gamut
// table (512). `ag_param(p).x` is 1 when the tool is on.
const DT_SATURATION_CURVE_BRILLIANCE_AT: u32 = 256u;
const DT_SATURATION_CURVE_GAMUT_AT: u32 = 512u;
const DT_SATURATION_CURVE_FLT_MIN: f32 = 1.1754944e-38;
// `Y_to_dt_UCS_L_star(1)`: the lightness of white, `L_white` in `process`.
const DT_SATURATION_CURVE_L_WHITE: f32 = 0.98805058;

// Linear sRGB to linear Rec. 2020 and back, then Rec. 2020 to XYZ (D65) and
// back, from the primaries; used as `v * M`, so each vec3 is a row.
const DT_SATURATION_CURVE_TO_2020 = mat3x3<f32>(
    vec3<f32>(0.627403896, 0.329283038, 0.043313066),
    vec3<f32>(0.069097289, 0.919540395, 0.011362316),
    vec3<f32>(0.016391439, 0.088013308, 0.895595253),
);
const DT_SATURATION_CURVE_FROM_2020 = mat3x3<f32>(
    vec3<f32>(1.660491002, -0.587641139, -0.072849863),
    vec3<f32>(-0.124550475, 1.132899897, -0.008349423),
    vec3<f32>(-0.018150763, -0.100578898, 1.118729661),
);
const DT_SATURATION_CURVE_TO_XYZ = mat3x3<f32>(
    vec3<f32>(0.636958048, 0.144616904, 0.168880975),
    vec3<f32>(0.262700212, 0.677998072, 0.059301716),
    vec3<f32>(0.0, 0.028072693, 1.060985058),
);
const DT_SATURATION_CURVE_FROM_XYZ = mat3x3<f32>(
    vec3<f32>(1.716651188, -0.355670784, -0.253366281),
    vec3<f32>(-0.666684352, 1.616481237, 0.015768546),
    vec3<f32>(0.017639857, -0.042770613, 0.942103121),
);

// `lookup_lut`, the clamp of `eval_curve_factors` and `curve_to_factor`: the
// curve starting at `at`, read at `x`, as a factor 0 to 2.
fn dt_saturation_curve_factor(at: u32, x: f32) -> f32 {
    let position = clamp(x, 0.0, 1.0) * 255.0;
    let i = min(u32(position), 254u);
    let lo = ag_data(AG_DATA_AT_DT_SATURATION_CURVE + at + i);
    let hi = ag_data(AG_DATA_AT_DT_SATURATION_CURVE + at + i + 1u);
    return max(2.0 * clamp(lo + (position - f32(i)) * (hi - lo), 0.0, 1.0), 0.0);
}

// `satcurve_lookup_gamut`: the gamut table at hue `h`, -pi to pi.
fn dt_saturation_curve_gamut(h: f32) -> f32 {
    let position = (h + 3.14159265358979) * 512.0 / 6.28318530717959;
    let bin0 = u32(i32(floor(position)) & 511);
    let bin1 = (bin0 + 1u) & 511u;
    let f = position - floor(position);
    let at = AG_DATA_AT_DT_SATURATION_CURVE + DT_SATURATION_CURVE_GAMUT_AT;
    return ag_data(at + bin0) * (1.0 - f) + ag_data(at + bin1) * f;
}

// `satcurve_soft_clip`.
fn dt_saturation_curve_soft_clip(x: f32, knee: f32, maximum: f32) -> f32 {
    let range = maximum - knee;
    let soft = knee + range * (1.0 - exp(-(x - knee) / max(range, DT_SATURATION_CURVE_FLT_MIN)));
    return select(select(soft, maximum, range <= 0.0), x, x <= knee);
}

// `satcurve_ucs_gamut_saturation`, given the gamut table's value at the hue:
// the saturation (dt UCS HSB) of the gamut's edge at lightness `j`.
fn dt_saturation_curve_gamut_saturation(j: f32, max_colorfulness: f32) -> f32 {
    let l_white = DT_SATURATION_CURVE_L_WHITE;
    let max_chroma = 15.932993652962535 * pow(j / l_white, 0.6523997524738018)
        * pow(max_colorfulness, 0.6007557017508491) / l_white;
    // dt_UCS_JCH_to_HSB
    let brightness = j * (pow(max_chroma, 1.33654221029386) + 1.0);
    let s = select(0.0, max_chroma / max(brightness, DT_SATURATION_CURVE_FLT_MIN), brightness > 0.0);
    return max(s, DT_SATURATION_CURVE_FLT_MIN);
}

// `process`'s loop body for the dt UCS formula: `pixel_s_in_norm_ucs`, then
// `apply_sat_and_brilliance_ucs`. `c` is linear sRGB.
fn dt_saturation_curve_apply(c: vec3<f32>) -> vec3<f32> {
    let l_white = DT_SATURATION_CURVE_L_WHITE;
    let tiny = DT_SATURATION_CURVE_FLT_MIN;
    // dt_vector_clipneg in the working profile, then to XYZ D65.
    let rgb = max(c * DT_SATURATION_CURVE_TO_2020, vec3<f32>(0.0));
    let xyz = max(rgb * DT_SATURATION_CURVE_TO_XYZ, vec3<f32>(0.0));

    // dt_D65_XYZ_to_xyY
    let sum = xyz.x + xyz.y + xyz.z;
    let lit = sum > 0.0;
    let x = select(0.31271, xyz.x / max(sum, tiny), lit);
    let y = select(0.32902, xyz.y / max(sum, tiny), lit);

    // xyY_to_dt_UCS_UV
    let uvd = vec3<f32>(
        -0.783941002840055 * x + 0.277512987809202 * y + 0.153836578598858,
        0.745273540913283 * x - 0.205375866083878 * y - 0.165478376301988,
        0.318707282433486 * x + 2.16743692732158 * y + 0.291320554395942,
    );
    let div = select(min(-tiny, uvd.z), max(tiny, uvd.z), uvd.z >= 0.0);
    let ud = uvd.xy / div;
    let uv_star = vec2<f32>(1.39656225667, 1.4513954287) * ud
        / (abs(ud) + vec2<f32>(1.49217352929, 1.52488637914));
    let uv = vec2<f32>(
        -1.124983854323892 * uv_star.x - 0.980483721769325 * uv_star.y,
        1.86323315098672 * uv_star.x + 1.971853092390862 * uv_star.y,
    );

    // Y_to_dt_UCS_L_star and dt_UCS_LUV_to_JCH
    let y_hat = pow(xyz.y, 0.631651345306265);
    let l_star = 2.098883786377 * y_hat / (y_hat + 1.12426773749357);
    let j = l_star / l_white;
    let chroma = 15.932993652962535 * pow(l_star, 0.6523997524738018)
        * pow(dot(uv, uv), 0.6007557017508491) / l_white;
    let grey = uv.x == 0.0 && uv.y == 0.0;
    let h = atan2(uv.y, select(uv.x, 1.0, grey));

    // dt_UCS_JCH_to_HCB, and the saturation of HSB
    let brightness = j * (pow(chroma, 1.33654221029386) + 1.0);
    let s = select(0.0, chroma / max(brightness, tiny), brightness > 0.0);

    // pixel_s_in_norm_ucs: the saturation over the gamut's at this hue and lightness
    let max_colorfulness = max(dt_saturation_curve_gamut(h), tiny);
    let gamut_s = dt_saturation_curve_gamut_saturation(j, max_colorfulness);
    let s_norm = s / gamut_s;
    let sat_factor = dt_saturation_curve_factor(0u, s_norm);
    let bri_factor = dt_saturation_curve_factor(DT_SATURATION_CURVE_BRILLIANCE_AT, s_norm);

    // apply_sat_and_brilliance_ucs: saturation, at the same brightness
    let s1 = dt_saturation_curve_soft_clip(max(s * sat_factor, 0.0), 0.8 * gamut_s, gamut_s);
    // dt_UCS_HSB_to_JCH, dt_UCS_JCH_to_HCB
    let c1 = s1 * brightness;
    let j1 = brightness / (pow(c1, 1.33654221029386) + 1.0);
    let b1 = j1 * (pow(c1, 1.33654221029386) + 1.0);
    // brilliance: chroma and brightness together
    let c2 = max(c1 * bri_factor, 0.0);
    let b2 = max(b1 * bri_factor, 0.0);
    // dt_UCS_HCB_to_JCH
    let j2 = b2 / (pow(c2, 1.33654221029386) + 1.0);
    let gamut_s_out = dt_saturation_curve_gamut_saturation(j2, max_colorfulness);
    let s2 = dt_saturation_curve_soft_clip(
        select(0.0, c2 / max(b2, tiny), b2 > 0.0), 0.8 * gamut_s_out, gamut_s_out);
    // dt_UCS_HSB_to_JCH
    let c3 = s2 * b2;
    let j3 = b2 / (pow(c3, 1.33654221029386) + 1.0);

    // dt_UCS_JCH_to_xyY
    let l3 = clamp(j3 * l_white, 0.0, 2.09885);
    let m = select(
        0.0,
        pow(c3 * l_white / max(15.932993652962535 * pow(l3, 0.6523997524738018), tiny),
            0.8322850678616855),
        l3 != 0.0,
    );
    let up = m * cos(h);
    let vp = m * sin(h);
    let uv_star_out = vec2<f32>(
        -5.037522385190711 * up - 2.504856328185843 * vp,
        4.760029407436461 * up + 2.874012963239247 * vp,
    );
    let uv_out = -vec2<f32>(1.49217352929, 1.52488637914) * uv_star_out
        / (abs(uv_star_out) - vec2<f32>(1.39656225667, 1.4513954287));
    let xyd = vec3<f32>(
        0.167171472114775 * uv_out.x + 0.141299802443708 * uv_out.y - 0.00801531300850582,
        -0.150959086409163 * uv_out.x - 0.155185060382272 * uv_out.y - 0.00843312433578007,
        0.940254742367256 * uv_out.x + uv_out.y - 0.0256325967652889,
    );
    let div_out = select(min(-tiny, xyd.z), max(tiny, xyd.z), xyd.z >= 0.0);
    let x_out = xyd.x / div_out;
    let y_out = xyd.y / div_out;
    // dt_UCS_L_star_to_Y
    let big_y = pow(1.12426773749357 * l3 / (2.098883786377 - l3), 1.5831518565279648);

    // dt_xyY_to_XYZ
    let safe_y = select(y_out, 1.0, y_out == 0.0);
    let xyz_out = select(
        vec3<f32>(big_y * x_out / safe_y, big_y, big_y * (1.0 - x_out - y_out) / safe_y),
        vec3<f32>(0.0),
        y_out == 0.0,
    );
    // The working profile, clipped as `process` clips it, and back to sRGB.
    // Black stays black whatever a backend makes of a power of 0.
    let out = max(xyz_out * DT_SATURATION_CURVE_FROM_XYZ, vec3<f32>(0.0));
    return select(vec3<f32>(0.0), out * DT_SATURATION_CURVE_FROM_2020, xyz.y > 0.0);
}

fn dt_saturation_curve(c: vec3<f32>, px: Px) -> vec3<f32> {
    var out = c;
    if (ag_param(px.p).x > 0.0) {
        out = dt_saturation_curve_apply(c);
    }
    return out;
}
"#;
