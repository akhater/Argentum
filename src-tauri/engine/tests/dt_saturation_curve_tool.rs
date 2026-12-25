//! `dt_saturation_curve`, darktable 5.8.0's saturation curve as a per-pixel tool.
//!
//! - At rest it gives the picture back bit for bit.
//! - Its curve table and its gamut table are held to values worked out by hand from
//!   darktable's source (`src/common/curve_tools.c`, `darktable_ucs_22_helpers.h`).
//! - Its pixels are held to `reference`, darktable's `process` for one pixel written out
//!   in double precision from `src/iop/satcurvergb.c` and
//!   `src/common/colorspaces_inline_conversions.h` at `release-5.8.0` (f3d05307), each
//!   step naming the lines it comes from; and to what that formula must do: greys stay
//!   grey, hue stays, a colour under the pivot stays, nothing passes the gamut's edge.
//! - What it draws on a picture of every hue is recorded as block means in
//!   `tests/dt_saturation_curve.tsv` (`common::held`); record again with `AG_RECORD=1`.
//! - On real photos (`AG_RAWS`) it prints what a "hold back the vivid colours" setting
//!   does: pixels outside sRGB before and after, and how far the colours under the pivot
//!   moved (CIEDE2000), beside Vibrance and Saturation turned down.

mod common;

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::tools::dt_saturation_curve::{
    CURVE_RES, DATA, DtSaturationCurve, GAMUT_RES, REC2020_TO_XYZ, Settings, curve_lut, gamut_lut,
};
use argentum_engine::{Gpu, Pipeline, Rgb, Size};
use serde_json::json;

type M3 = [[f64; 3]; 3];

fn inverse(m: M3) -> M3 {
    let [[a, b, c], [d, e, f], [g, h, i]] = m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    [
        [
            (e * i - f * h) / det,
            (c * h - b * i) / det,
            (b * f - c * e) / det,
        ],
        [
            (f * g - d * i) / det,
            (a * i - c * g) / det,
            (c * d - a * f) / det,
        ],
        [
            (d * h - e * g) / det,
            (b * g - a * h) / det,
            (a * e - b * d) / det,
        ],
    ]
}

fn mul(m: M3, v: [f64; 3]) -> [f64; 3] {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}

/// RGB to XYZ from the primaries' chromaticities and D65 (0.3127, 0.3290).
fn from_primaries(p: [[f64; 2]; 3]) -> M3 {
    let col = |[x, y]: [f64; 2]| [x / y, 1.0, (1.0 - x - y) / y];
    let c = p.map(col);
    let m: M3 = [0, 1, 2].map(|i| [c[0][i], c[1][i], c[2][i]]);
    let s = mul(inverse(m), col([0.3127, 0.3290]));
    m.map(|r| [r[0] * s[0], r[1] * s[1], r[2] * s[2]])
}

fn rec2020() -> M3 {
    from_primaries([[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]])
}

fn rec709() -> M3 {
    from_primaries([[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]])
}

// --- darktable's formulas for one pixel, in double precision ---

const L_STAR_RANGE: f64 = 2.098883786377;

/// `Y_to_dt_UCS_L_star`, colorspaces_inline_conversions.h:1279.
fn l_star(y: f64) -> f64 {
    let y_hat = y.powf(0.631651345306265);
    L_STAR_RANGE * y_hat / (y_hat + 1.12426773749357)
}

/// `L_white` of `process`, satcurvergb.c:792.
fn l_white() -> f64 {
    l_star(1.0)
}

/// `xyY_to_dt_UCS_UV`, colorspaces_inline_conversions.h:1291.
fn ucs_uv(x: f64, y: f64) -> [f64; 2] {
    let u = -0.783941002840055 * x + 0.277512987809202 * y + 0.153836578598858;
    let v = 0.745273540913283 * x - 0.205375866083878 * y - 0.165478376301988;
    let d = 0.318707282433486 * x + 2.16743692732158 * y + 0.291320554395942;
    let (u, v) = (u / d, v / d);
    let us = 1.39656225667 * u / (u.abs() + 1.49217352929);
    let vs = 1.4513954287 * v / (v.abs() + 1.52488637914);
    [
        -1.124983854323892 * us - 0.980483721769325 * vs,
        1.86323315098672 * us + 1.971853092390862 * vs,
    ]
}

/// A colour in dt UCS: lightness, chroma, hue, and HSB's brightness and saturation.
#[derive(Clone, Copy, Debug)]
struct Ucs {
    j: f64,
    c: f64,
    h: f64,
    b: f64,
    s: f64,
}

/// `dt_D65_XYZ_to_xyY` (:151), `xyY_to_dt_UCS_JCH` (:1330), `dt_UCS_LUV_to_JCH` (:1319)
/// and `dt_UCS_JCH_to_HCB` (:1410), with HSB's saturation as satcurvergb.c:514 takes it.
fn to_ucs(xyz: [f64; 3]) -> Ucs {
    let xyz = xyz.map(|v| v.max(0.0));
    let sum = xyz[0] + xyz[1] + xyz[2];
    let (x, y) = if sum > 0.0 {
        (xyz[0] / sum, xyz[1] / sum)
    } else {
        (0.31271, 0.32902)
    };
    let uv = ucs_uv(x, y);
    let l = l_star(xyz[1]);
    let m2 = uv[0] * uv[0] + uv[1] * uv[1];
    let j = l / l_white();
    let c =
        15.932993652962535 * l.powf(0.6523997524738018) * m2.powf(0.6007557017508491) / l_white();
    let h = uv[1].atan2(uv[0]);
    let b = j * (c.powf(1.33654221029386) + 1.0);
    let s = if b > 0.0 { c / b } else { 0.0 };
    Ucs { j, c, h, b, s }
}

/// `dt_UCS_JCH_to_xyY` (:1348) and `dt_xyY_to_XYZ` (:177).
fn from_jch(j: f64, c: f64, h: f64) -> [f64; 3] {
    let l = (j * l_white()).clamp(0.0, 2.09885);
    let m = if l != 0.0 {
        (c * l_white() / (15.932993652962535 * l.powf(0.6523997524738018))).powf(0.8322850678616855)
    } else {
        0.0
    };
    let (up, vp) = (m * h.cos(), m * h.sin());
    let us = -5.037522385190711 * up - 2.504856328185843 * vp;
    let vs = 4.760029407436461 * up + 2.874012963239247 * vp;
    let u = -1.49217352929 * us / (us.abs() - 1.39656225667);
    let v = -1.52488637914 * vs / (vs.abs() - 1.4513954287);
    let x = 0.167171472114775 * u + 0.141299802443708 * v - 0.00801531300850582;
    let y = -0.150959086409163 * u - 0.155185060382272 * v - 0.00843312433578007;
    let d = 0.940254742367256 * u + v - 0.0256325967652889;
    let (x, y) = (x / d, y / d);
    let big_y = (1.12426773749357 * l / (L_STAR_RANGE - l)).powf(1.5831518565279648);
    if y == 0.0 {
        [0.0; 3]
    } else {
        [big_y * x / y, big_y, big_y * (1.0 - x - y) / y]
    }
}

/// `satcurve_lookup_gamut`, satcurvergb.c:273.
fn lookup_gamut(gamut: &[f32], h: f64) -> f64 {
    let position = (h + PI) * GAMUT_RES as f64 / TAU;
    let bin0 = (position.floor() as i64 & (GAMUT_RES as i64 - 1)) as usize;
    let bin1 = (bin0 + 1) & (GAMUT_RES - 1);
    let f = position - position.floor();
    gamut[bin0] as f64 * (1.0 - f) + gamut[bin1] as f64 * f
}

/// `satcurve_ucs_gamut_saturation`, satcurvergb.c:346.
fn gamut_saturation(j: f64, h: f64, gamut: &[f32]) -> f64 {
    let max_colorfulness = lookup_gamut(gamut, h).max(f32::MIN_POSITIVE as f64);
    let max_chroma = 15.932993652962535
        * (j / l_white()).powf(0.6523997524738018)
        * max_colorfulness.powf(0.6007557017508491)
        / l_white();
    let b = j * (max_chroma.powf(1.33654221029386) + 1.0);
    let s = if b > 0.0 { max_chroma / b } else { 0.0 };
    s.max(f32::MIN_POSITIVE as f64)
}

/// `satcurve_soft_clip`, satcurvergb.c:282.
fn soft_clip(x: f64, knee: f64, maximum: f64) -> f64 {
    if x <= knee {
        return x;
    }
    let range = maximum - knee;
    if range <= 0.0 {
        return maximum;
    }
    knee + range * (1.0 - (-(x - knee) / range).exp())
}

/// `lookup_lut` (:261), the clamp of `eval_curve_factors` (:421) and `curve_to_factor`
/// (:268).
fn factor(lut: &[f32], x: f64) -> f64 {
    let position = x.clamp(0.0, 1.0) * (CURVE_RES - 1) as f64;
    let i = (position as usize).min(CURVE_RES - 2);
    let c = lut[i] as f64 + (position - i as f64) * (lut[i + 1] as f64 - lut[i] as f64);
    (2.0 * c.clamp(0.0, 1.0)).max(0.0)
}

/// The tool's data, as the reference reads it.
struct Tables {
    saturation: Vec<f32>,
    brilliance: Vec<f32>,
    gamut: Vec<f32>,
}

impl Tables {
    fn of(settings: &Settings) -> Self {
        let [saturation, brilliance] = settings.nodes();
        Self {
            saturation: curve_lut(&saturation),
            brilliance: curve_lut(&brilliance),
            gamut: gamut_lut(REC2020_TO_XYZ),
        }
    }
}

/// The pixel in the working profile, as `process` reads it (satcurvergb.c:871-874), and
/// `pixel_s_in_norm_ucs` (:360): its saturation over the gamut's.
fn s_norm(c: [f32; 3], gamut: &[f32]) -> (Ucs, f64) {
    let to_2020 = |v| mul(inverse(rec2020()), mul(rec709(), v));
    let rgb = to_2020(c.map(|v| v as f64)).map(|v| v.max(0.0));
    let ucs = to_ucs(mul(rec2020(), rgb));
    (ucs, ucs.s / gamut_saturation(ucs.j, ucs.h, gamut))
}

/// `process`'s loop body with the guided filter off (satcurvergb.c:868-906) and
/// `apply_sat_and_brilliance_ucs` (:500-550), on linear sRGB `c`.
fn reference(c: [f32; 3], t: &Tables) -> [f64; 3] {
    let (ucs, s_norm) = s_norm(c, &t.gamut);
    let gamut_s = gamut_saturation(ucs.j, ucs.h, &t.gamut);
    let (sat, bri) = (factor(&t.saturation, s_norm), factor(&t.brilliance, s_norm));
    // :526-527
    let s1 = soft_clip((ucs.s * sat).max(0.0), 0.8 * gamut_s, gamut_s);
    // :529-530, dt_UCS_HSB_to_JCH (:1402) and dt_UCS_JCH_to_HCB (:1410)
    let c1 = s1 * ucs.b;
    let j1 = ucs.b / (c1.powf(1.33654221029386) + 1.0);
    let b1 = j1 * (c1.powf(1.33654221029386) + 1.0);
    // :532-535
    let (c2, b2) = ((c1 * bri).max(0.0), (b1 * bri).max(0.0));
    let j2 = b2 / (c2.powf(1.33654221029386) + 1.0);
    // :537-545
    let gamut_s_out = gamut_saturation(j2, ucs.h, &t.gamut);
    let s2 = soft_clip(
        if b2 > 0.0 { c2 / b2 } else { 0.0 },
        0.8 * gamut_s_out,
        gamut_s_out,
    );
    // :547-549
    let c3 = s2 * b2;
    let j3 = b2 / (c3.powf(1.33654221029386) + 1.0);
    let xyz = from_jch(j3, c3, ucs.h);
    // :901-902, then back to sRGB
    let out = mul(inverse(rec2020()), xyz).map(|v| v.max(0.0));
    mul(inverse(rec709()), mul(rec2020(), out))
}

// --- pictures and pipelines ---

/// A linear picture of every hue, at saturations from grey to past sRGB's edge (a
/// negative channel, as a camera matrix leaves it), dark to bright.
fn picture(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let hue = x * 6.0;
            let k = |n: f32| (((hue + n) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
            let sat = 1.2 * (1.0 - y);
            let value = 0.005 + 0.95 * (0.5 + 0.5 * (y * 9.0 + x * 5.0).sin()).powi(2);
            common::half_exact([k(0.0), k(4.0), k(2.0)].map(|c| ((1.0 - sat) + sat * c) * value))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

fn run(gpu: &Arc<Gpu>, patch: serde_json::Value, rgb: &Rgb) -> Rgb {
    common::only::<DtSaturationCurve>(gpu.clone(), patch)
        .run_pixel_tools(&common::source(64, 48), rgb)
        .unwrap()
}

fn settings(patch: &serde_json::Value) -> Settings {
    serde_json::from_value(patch.clone()).unwrap()
}

fn cases() -> Vec<serde_json::Value> {
    vec![
        json!({ "vivid_saturation": -60.0 }),
        json!({ "vivid_saturation": 100.0, "pivot": 20.0 }),
        json!({ "muted_saturation": 60.0 }),
        json!({ "muted_saturation": -100.0, "vivid_saturation": 40.0, "pivot": 50.0 }),
        json!({ "vivid_brilliance": -50.0 }),
        json!({ "vivid_saturation": -30.0, "muted_saturation": 30.0, "vivid_brilliance": 40.0, "pivot": 15.0 }),
    ]
}

fn delta_e(a: [f64; 3], b: [f64; 3]) -> f64 {
    let pos = |v: [f64; 3]| v.map(|c| c.max(0.0) as f32);
    delta_e2000(lab(pos(a)), lab(pos(b)))
}

fn wide(p: [f32; 3]) -> [f64; 3] {
    p.map(|v| v as f64)
}

// --- the tests ---

#[test]
fn at_rest_the_picture_comes_back_bit_for_bit() {
    let Some(gpu) = common::gpu("at_rest_the_picture_comes_back_bit_for_bit") else {
        return;
    };
    let rgb = picture(300, 200);
    for patch in [json!({}), json!({ "pivot": 70.0 })] {
        assert_eq!(run(&gpu, patch, &rgb).pixels, rgb.pixels);
    }
    let colours = common::colours();
    assert_eq!(run(&gpu, json!({}), &colours).pixels, colours.pixels);
}

/// curve_tools.c: `monotone_hermite_set` gives the node between a flat stretch and a
/// slope a tangent of 0, and the last node the slope of its stretch; `catmull_rom_val`
/// is the cubic Hermite through them; `CurveDataSample` rounds each of 256 samples to a
/// 65,536th. So for nodes (0, 1/2), (p, 1/2), (1, e), by hand:
/// under p the table is 1/2; past it, with t = (x - p) / (1 - p) and d = e - 1/2, it is
/// 1/2 + d (3t^2 - 2t^3) + d (t^3 - t^2) = 1/2 + d t^2 (2 - t); at 1 it is e.
#[test]
fn the_curve_table_is_darktables_monotone_hermite() {
    let step = 1.0 / 65536.0;
    for (pivot, end) in [(0.3f32, 0.25f32), (0.3, 1.0), (0.5, 0.0), (0.15, 0.7)] {
        let lut = curve_lut(&[(0.0, 0.5), (pivot, 0.5), (1.0, end)]);
        assert_eq!(lut.len(), CURVE_RES);
        for (i, v) in lut.iter().enumerate() {
            let x = i as f64 / 255.0;
            let t = ((x - pivot as f64) / (1.0 - pivot as f64)).max(0.0);
            let want = 0.5 + (end as f64 - 0.5) * t * t * (2.0 - t);
            // Rounded to a level, then read over 65,536 where it was rounded over 65,535.
            let want = (want * 65535.0 + 0.5).floor() / 65536.0;
            assert!(
                (*v as f64 - want).abs() <= 1.5 * step,
                "pivot {pivot} end {end} sample {i}: {v} for {want}"
            );
        }
        // The flat stretch is a factor of 1 to within one level: darktable's table holds
        // 32768/65536 there, or one level under where the cubic's weights round down.
        let flat = (pivot * 255.0).floor() as usize;
        assert!(
            lut[..=flat]
                .iter()
                .all(|v| (0.5 - *v as f64) <= step && *v <= 0.5)
        );
        assert_eq!(lut[0], 0.5);
    }
    // A straight line of two nodes' worth: the three nodes on one slope are that line.
    let line = curve_lut(&[(0.0, 0.2), (0.5, 0.5), (1.0, 0.8)]);
    for (i, v) in line.iter().enumerate() {
        let want = 0.2 + 0.6 * i as f64 / 255.0;
        assert!((*v as f64 - want).abs() < 2.0 * step, "{i}: {v} for {want}");
    }
}

/// darktable_ucs_22_helpers.h `dt_UCS_22_build_gamut_LUT`: the table holds, by hue, the
/// square of the colourfulness (U*'^2 + V*'^2) of the gamut's edge. At a primary's own
/// hue that is the primary's, worked out here straight from its chromaticity; and sRGB's
/// edge lies inside Rec. 2020's at every hue.
#[test]
fn the_gamut_table_is_the_edge_of_the_working_space() {
    let gamut = gamut_lut(REC2020_TO_XYZ);
    assert_eq!(gamut.len(), GAMUT_RES);
    assert!(gamut.iter().all(|v| v.is_finite() && *v > 0.0));
    for [x, y] in [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]] {
        let uv = ucs_uv(x, y);
        let m2 = uv[0] * uv[0] + uv[1] * uv[1];
        let at = lookup_gamut(&gamut, uv[1].atan2(uv[0]));
        // A primary is a corner: its cell is the mean of the edge a little way to each side.
        assert!(
            (at / m2 - 1.0).abs() < 0.08,
            "primary {x} {y}: {at} for {m2}"
        );
    }
    let srgb = gamut_lut(argentum_engine::colour::SRGB_TO_XYZ_D65);
    for (i, (narrow, wide)) in srgb.iter().zip(&gamut).enumerate() {
        assert!(narrow <= &(wide * 1.02), "hue {i}: {narrow} past {wide}");
    }
    let mean = |t: &[f32]| t.iter().sum::<f32>() / t.len() as f32;
    assert!(mean(&srgb) < 0.7 * mean(&gamut));
}

/// The gamut's edge reads as 1: a Rec. 2020 primary, dim or bright, has a normalised
/// saturation of about 1, an sRGB one clearly less, a grey 0.
#[test]
fn saturation_is_measured_against_the_gamuts_edge() {
    let gamut = gamut_lut(REC2020_TO_XYZ);
    let from_2020 = |v: [f64; 3]| mul(inverse(rec709()), mul(rec2020(), v)).map(|c| c as f32);
    for value in [0.02, 0.18, 0.8] {
        for p in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            let (_, s) = s_norm(from_2020(p.map(|c: f64| c * value)), &gamut);
            assert!((0.9..1.05).contains(&s), "Rec. 2020 {p:?} at {value}: {s}");
        }
        for p in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0f32]] {
            let (_, s) = s_norm(p.map(|c| c * value as f32), &gamut);
            assert!((0.3..0.95).contains(&s), "sRGB {p:?} at {value}: {s}");
        }
        let (_, s) = s_norm([value as f32; 3], &gamut);
        assert!(s < 0.01, "grey at {value}: {s}");
    }
}

#[test]
fn the_pixels_are_darktables_formula() {
    let Some(gpu) = common::gpu("the_pixels_are_darktables_formula") else {
        return;
    };
    let rgb = picture(360, 240);
    for patch in cases() {
        let tables = Tables::of(&settings(&patch));
        let ours = run(&gpu, patch.clone(), &rgb);
        let (mut worst, mut worst_de, mut effect) = (0.0f64, 0.0f64, 0.0f64);
        for (i, o) in rgb.pixels.iter().zip(&ours.pixels) {
            let want = reference(*i, &tables);
            assert!(o.iter().all(|v| v.is_finite()), "{patch}: {i:?} gave {o:?}");
            for c in 0..3 {
                worst = worst.max((o[c] as f64 - want[c]).abs());
            }
            worst_de = worst_de.max(delta_e(wide(*o), want));
            effect += delta_e(wide(*o), wide(*i));
        }
        let effect = effect / rgb.pixels.len() as f64;
        eprintln!(
            "  {patch}: worst channel {worst:.2e}, worst dE00 {worst_de:.4}, mean effect {effect:.2} dE00"
        );
        assert!(worst < 2e-4, "{patch}: {worst} from darktable's formula");
        assert!(worst_de < 0.05, "{patch}: dE00 {worst_de}");
        assert!(effect > 0.5, "{patch}: no effect");
    }
}

/// What the formula has to do, whatever the numbers: read off the tool's own output.
#[test]
fn greys_and_hues_stay_and_nothing_passes_the_gamuts_edge() {
    let Some(gpu) = common::gpu("greys_and_hues_stay_and_nothing_passes_the_gamuts_edge") else {
        return;
    };
    let gamut = gamut_lut(REC2020_TO_XYZ);
    let rgb = picture(360, 240);
    // Saturation alone: brightness (dt UCS HSB) and hue stay, and greys stay grey.
    for patch in [
        json!({ "vivid_saturation": -80.0 }),
        json!({ "vivid_saturation": 100.0, "muted_saturation": 100.0 }),
    ] {
        let ours = run(&gpu, patch.clone(), &rgb);
        for (i, o) in rgb.pixels.iter().zip(&ours.pixels) {
            let ((a, _), (b, s_out)) = (s_norm(*i, &gamut), s_norm(*o, &gamut));
            assert!(s_out <= 1.0 + 1e-3, "{patch}: {i:?} left at {s_out}");
            if a.b > 0.02 {
                assert!((b.b / a.b - 1.0).abs() < 2e-3, "{patch}: brightness {i:?}");
            }
            if a.c > 0.02 && b.c > 0.02 {
                let turn = (a.h - b.h + PI).rem_euclid(TAU) - PI;
                assert!(turn.abs() < 2e-3, "{patch}: hue of {i:?} turned {turn}");
            }
        }
        let greys = Rgb::new(
            64,
            1,
            (0..64)
                .map(|i| common::half_exact([0.002 * 1.12f32.powi(i); 3]))
                .collect(),
        );
        let out = run(&gpu, patch.clone(), &greys);
        for (i, o) in greys.pixels.iter().zip(&out.pixels) {
            assert!(
                delta_e(wide(*i), wide(*o)) < 0.02,
                "{patch}: grey {i:?} {o:?}"
            );
        }
    }
    // The vivid side alone: a colour under the pivot, and a table cell clear of it, stays.
    let patch = json!({ "vivid_saturation": -100.0, "vivid_brilliance": -100.0, "pivot": 40.0 });
    let ours = run(&gpu, patch, &rgb);
    let (mut under, mut worst, mut moved) = (0usize, 0.0f64, 0.0f64);
    for (i, o) in rgb.pixels.iter().zip(&ours.pixels) {
        let (_, s) = s_norm(*i, &gamut);
        let de = delta_e(wide(*i), wide(*o));
        if s < 0.40 - 1.0 / 255.0 {
            under += 1;
            worst = worst.max(de);
        } else if s > 0.6 {
            moved = moved.max(de);
        }
    }
    eprintln!(
        "  under the pivot: {under} pixels, worst dE00 {worst:.4}; over it, up to {moved:.1}"
    );
    assert!(under > 10_000);
    assert!(worst < 0.02, "a colour under the pivot moved by {worst}");
    assert!(moved > 10.0);
}

#[test]
fn the_tools_picture_is_the_recorded_one() {
    let Some(gpu) = common::gpu("the_tools_picture_is_the_recorded_one") else {
        return;
    };
    let mut held = Vec::new();
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        for (n, patch) in cases().into_iter().enumerate() {
            let ours = run(&gpu, patch, &rgb);
            held.push((
                format!("{w}x{h} case {n}"),
                common::grid_of(&ours.pixels, w, h),
            ));
        }
    }
    common::held("dt_saturation_curve.tsv", &held);
}

#[test]
fn the_tables_are_made_once_and_sent_once() {
    let Some(gpu) = common::gpu("the_tables_are_made_once_and_sent_once") else {
        return;
    };
    let (rgb, source) = (picture(200, 150), common::source(64, 48));
    let mut p = common::only::<DtSaturationCurve>(gpu, json!({ "vivid_saturation": -40.0 }));
    for _ in 0..5 {
        p.run_pixel_tools(&source, &rgb).unwrap();
    }
    assert_eq!(p.data_uploads(), 1);
    p.apply(
        &serde_json::from_value(json!({ "dt_saturation_curve": { "vivid_saturation": 0.0 } }))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(p.run_pixel_tools(&source, &rgb).unwrap().pixels, rgb.pixels);
}

#[test]
fn masks_are_none_and_the_tables_are_the_declared_data() {
    use argentum_engine::{Masks, Tool};
    let pixel = DtSaturationCurve::PIXEL.unwrap();
    assert_eq!(pixel.masks, Masks::None);
    assert_eq!(pixel.data, DATA);
    assert_eq!(DATA, 2 * CURVE_RES + GAMUT_RES);
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots
        .iter()
        .find(|s| s.tool == "dt_saturation_curve")
        .unwrap();
    assert_eq!(mine.data.len(), DATA);
    assert!(mine.additive.is_empty());
}

// --- real photos ---

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// How many pixels have a channel under 0 (outside sRGB) and how many one at or under 0
/// (outside it or clipped to its edge).
fn outside(pixels: &[[f32; 3]]) -> (usize, usize) {
    let min = |p: &[f32; 3]| p[0].min(p[1]).min(p[2]);
    (
        pixels.iter().filter(|p| min(p) < -1e-4).count(),
        pixels.iter().filter(|p| min(p) <= 0.0).count(),
    )
}

#[test]
fn on_real_photos_the_vivid_colours_come_in_and_the_rest_stays() {
    let raws = common::raws("on_real_photos_the_vivid_colours_come_in_and_the_rest_stays");
    if raws.is_empty()
        || common::gpu("on_real_photos_the_vivid_colours_come_in_and_the_rest_stays").is_none()
    {
        return;
    }
    let gamut = gamut_lut(REC2020_TO_XYZ);
    let pivot = Settings::default().pivot as f64 / 100.0;
    let edits = [
        (
            "saturation curve, vivid -60",
            json!({ "dt_saturation_curve": { "vivid_saturation": -60.0 } }),
        ),
        (
            "saturation curve, vivid -100",
            json!({ "dt_saturation_curve": { "vivid_saturation": -100.0 } }),
        ),
        (
            "Vibrance -60",
            json!({ "rr_presence": { "vibrance": -60.0 } }),
        ),
        (
            "Saturation -30",
            json!({ "rr_presence": { "saturation": -30.0 } }),
        ),
        ("HSL, every band's saturation -40", {
            let mut bands = serde_json::Map::new();
            for band in [
                "red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta",
            ] {
                bands.insert(format!("{band}_saturation"), json!(-40.0));
            }
            json!({ "rr_hsl": bands })
        }),
        (
            "saturation curve, muted +60",
            json!({ "dt_saturation_curve": { "muted_saturation": 60.0 } }),
        ),
        (
            "Vibrance +60",
            json!({ "rr_presence": { "vibrance": 60.0 } }),
        ),
    ];
    for path in raws {
        let source = common::open(&path);
        let mut p = Pipeline::standard().unwrap();
        let defaults = p.registry().defaults_for(&source).unwrap();
        p.set_edit(&defaults).unwrap();
        let render = |p: &mut Pipeline| {
            let image = p.render(&source, Size::Fit(1600, 1600)).unwrap();
            image.as_rgb().unwrap().pixels.clone()
        };
        let before = render(&mut p);
        let n = before.len();
        let s: Vec<f64> = before.iter().map(|c| s_norm(*c, &gamut).1).collect();
        let mut sorted = s.clone();
        sorted.sort_by(f64::total_cmp);
        let (neg, edge) = outside(&before);
        let over = s.iter().filter(|v| **v >= pivot).count();
        eprintln!(
            "\n{}: {n} pixels\n  saturation over the gamut's edge: median {:.3}, 90% {:.3}, 99% {:.3}, 99.9% {:.3}, most {:.3}; {:.2}% at or over the pivot ({pivot})\n  before: {neg} outside sRGB ({:.3}%), {edge} outside or on its edge ({:.3}%)",
            path.file_name().unwrap().to_string_lossy(),
            percentile(&sorted, 0.5),
            percentile(&sorted, 0.9),
            percentile(&sorted, 0.99),
            percentile(&sorted, 0.999),
            percentile(&sorted, 1.0),
            100.0 * over as f64 / n as f64,
            100.0 * neg as f64 / n as f64,
            100.0 * edge as f64 / n as f64,
        );
        for (name, patch) in &edits {
            p.set_edit(&defaults).unwrap();
            p.apply(&serde_json::from_value(patch.clone()).unwrap())
                .unwrap();
            let after = render(&mut p);
            let (neg, edge) = outside(&after);
            let (mut under, mut vivid) = (Vec::new(), Vec::new());
            for ((b, a), s) in before.iter().zip(&after).zip(&s) {
                let de = delta_e(wide(*b), wide(*a));
                if *s < pivot - 1.0 / 255.0 {
                    under.push(de);
                } else if *s >= pivot {
                    vivid.push(de);
                }
            }
            under.sort_by(f64::total_cmp);
            vivid.sort_by(f64::total_cmp);
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
            eprintln!(
                "  {name:<34} outside sRGB {neg:>7}, outside or on edge {edge:>7} | under the pivot dE00 mean {:.4} 99% {:.4} most {:.4} | at or over it mean {:.2} 99% {:.2}",
                mean(&under),
                percentile(&under, 0.99),
                percentile(&under, 1.0),
                mean(&vivid),
                percentile(&vivid, 0.99),
            );
            if name.starts_with("saturation curve, vivid") {
                assert!(
                    percentile(&under, 1.0) < 0.05,
                    "{name}: a colour under the pivot moved"
                );
            }
        }
    }
}
