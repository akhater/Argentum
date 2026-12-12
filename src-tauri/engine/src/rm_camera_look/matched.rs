//! Auto-Matched's tone curve: the camera's own tone, read from a photo and
//! the JPEG the camera embedded in it. Ours, on RAWmakase's pairs (`pairs.rs`)
//! and its quantile curve (`solve.rs`).
//!
//! WHY NOT TWO WHOLE HISTOGRAMS
//!
//! RawTherapee's Auto-Matched Tone Curve (rtengine/histmatching.cc, Alberto
//! Griggio, 2018) matches the brightness histogram of the whole RAW to the
//! whole JPEG's, and the app's first fit did the same at 13 quantiles
//! (`whole_frame_curve` in the app's mods/raw_tone.rs, still the fallback).
//! Two histograms give the camera's tone only when tone is all that differs
//! between the two pictures, and it is not: the camera corrects its lens in
//! the JPEG and not in the RAW. Where a lens darkens the corners by a stop or
//! two, the RAW's histogram is the scene's stretched downwards, and the curve
//! matched to it lifts and flattens the photo: a plain wall comes out a flat
//! light grey, once the photo's own lens correction has brightened its
//! corners too. RawTherapee corrects the lens on neither side for the match
//! and has the same weakness.
//!
//! WHAT IS MATCHED HERE
//!
//! - The same pixels on both sides: the JPEG aligned with the photo; clipped
//!   pixels, strong edges and the far corners left out (`pairs`). A crop, a
//!   letterbox or a blown sky is no longer read as tone.
//! - The photo as the camera's JPEG saw it: the shading the camera took out
//!   of its JPEG is measured from the pairs ([`shading`]) and given to the
//!   photo's values before the histograms are matched. It is measured, not
//!   read from the file, so it holds for any camera, whatever lens data the
//!   file carries and whether or not the camera's correction was switched on.
//! - The curve runs from black to white, (0, 0) to (1, 1), as RawTherapee's
//!   does. The first fit's ended at the darkest and the brightest luminance
//!   of the photo, and since the curve is applied to each channel, a channel
//!   beyond them (any saturated colour in a low-contrast scene) was held at
//!   the end's value.
//!
//! The curve is the camera's tone alone. What the lens does to the photo is
//! the lens correction's to undo, in every rendering alike.

use super::pairs::{self, Preview, REACH};
use super::solve::{monotone_knots, quantile};
use super::{Refusal, Stage, refuse};
use crate::colour::{PROPHOTO_TO_SRGB, luma, mul, srgb_decode, srgb_encode};

/// The curve Auto-Matched renders with, and what the fit measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Matched {
    /// The curve's knots on sRGB-encoded values, the photo's in and the
    /// JPEG's out, rising from (0, 0) to (1, 1).
    pub knots: Vec<(f32, f32)>,
    /// How much brighter than the photo the camera made its JPEG at
    /// [`REACH`] of the half-diagonal, against the centre, in EV, as
    /// measured: the lens shading it took out. The curve is matched with it
    /// given back to the photo from [`LEAST_EV`] up. 0 when the pairs could
    /// not tell.
    pub shading_ev: f32,
    /// The pairs the curve was fitted to.
    pub pairs: usize,
}

/// One usable pixel of the proxy, on both sides.
struct Pair {
    /// The radius over the half-diagonal, squared.
    radius2: f32,
    /// The photo's luminance, linear.
    photo: f32,
    /// The JPEG's luminance, sRGB-encoded.
    jpeg: f32,
}

/// The fewest pairs a curve is fitted to, as a look's fit asks.
const LEAST_PAIRS: usize = 256;

/// The first curve is matched inside this radius (over the half-diagonal),
/// where a lens shades least.
const CENTRE: f32 = 0.5;

/// The quantiles matched: the first fit's, without its two ends (the darkest
/// and the brightest pixel), which the curve's own ends replace.
const QUANTILES: [f32; 11] = [
    0.01, 0.03, 0.07, 0.15, 0.27, 0.42, 0.58, 0.73, 0.85, 0.93, 0.99,
];

/// Quantiles closer than this (encoded) make one knot, at their mean: the
/// spread inside a patch of one tone is noise, which the camera smoothed in
/// its JPEG and not in the RAW, and would otherwise be drawn as a flat step.
const KNOT_GAP: f32 = 0.02;

/// The shading the camera took out of its JPEG, as the gain it gave: EV over
/// the squared radius u (over the half-diagonal), `a·u + b·u²`, none at the
/// centre.
#[derive(Clone, Copy, Debug)]
struct Shading {
    a: f64,
    b: f64,
}

/// The most gain a shading is taken to give, in EV.
const MOST_EV: f64 = 3.;

/// The least gain at [`REACH`] that counts as shading, in EV.
const LEAST_EV: f64 = 0.1;

impl Shading {
    /// The gain measured at the squared radius `radius2`, in EV.
    fn ev(&self, radius2: f32) -> f64 {
        let u = f64::from(radius2);
        self.a * u + self.b * u * u
    }
    /// The gain given back to the photo there: never a loss, [`MOST_EV`] at most.
    fn gain(&self, radius2: f32) -> f32 {
        self.ev(radius2).clamp(0., MOST_EV).exp2() as f32
    }
}

/// The pairs of `stage` and `preview`, aligned and masked as a look's fit
/// takes them.
fn pairs_of(stage: &Stage, preview: Preview) -> Result<Vec<Pair>, Refusal> {
    let proxy = pairs::proxy(stage);
    let (w, h) = (proxy.width, proxy.height);
    let preview = pairs::to_aspect(preview, w, h);
    let (sampled, _) = pairs::align(&preview, &proxy)?;
    let usable = pairs::usable(&proxy, &sampled);
    let half_diagonal2 = (w * w + h * h) as f32 / 4.;
    Ok((0..w * h)
        .filter(|i| usable[*i as usize])
        .map(|i| {
            let (dx, dy) = (
                (i % w) as f32 + 0.5 - w as f32 / 2.,
                (i / w) as f32 + 0.5 - h as f32 / 2.,
            );
            let i = i as usize;
            Pair {
                radius2: (dx * dx + dy * dy) / half_diagonal2,
                photo: luma(proxy.linear[i]).max(0.),
                jpeg: srgb_encode(luma(mul(PROPHOTO_TO_SRGB, sampled.pro[i]))),
            }
        })
        .collect())
}

/// The curve that takes the photo's histogram to the JPEG's over the pairs
/// within `radius2`, the photo's values lifted by `shading` first.
fn curve(pairs: &[Pair], shading: Option<Shading>, radius2: f32) -> Vec<(f32, f32)> {
    let within = || pairs.iter().filter(|p| p.radius2 <= radius2);
    let mut xs: Vec<f32> = within()
        .map(|p| srgb_encode(p.photo * shading.map_or(1., |s| s.gain(p.radius2))))
        .collect();
    let mut ys: Vec<f32> = within().map(|p| p.jpeg).collect();
    xs.sort_by(f32::total_cmp);
    ys.sort_by(f32::total_cmp);
    // Runs of quantiles within KNOT_GAP of their first, as (sum x, sum y, count).
    let mut runs: Vec<(f32, [f32; 3])> = Vec::new();
    for q in QUANTILES {
        let (x, y) = (quantile(&xs, q), quantile(&ys, q));
        match runs.last_mut() {
            Some((first, sum)) if x - *first < KNOT_GAP => {
                *sum = [sum[0] + x, sum[1] + y, sum[2] + 1.];
            }
            _ => runs.push((x, [x, y, 1.])),
        }
    }
    monotone_knots(runs.iter().map(|(_, s)| (s[0] / s[2], s[1] / s[2])))
}

/// The encoded value `knots` take to `y`, where the curve is steep enough to
/// tell: a flat stretch gives every value of it the same `y`.
fn inverse(knots: &[(f32, f32)], y: f32) -> Option<f32> {
    const LEAST_SLOPE: f32 = 0.3;
    knots.windows(2).find_map(|k| {
        let ((x0, y0), (x1, y1)) = (k[0], k[1]);
        let slope = (y1 - y0) / (x1 - x0);
        (y >= y0 && y <= y1 && slope >= LEAST_SLOPE).then(|| x0 + (y - y0) / slope)
    })
}

/// The shading the camera took out of its JPEG, measured from the pairs: at
/// each, the gain the photo's value needs for `knots` to give the JPEG's,
/// then its median in ten rings of equal area, then `a·u + b·u²` (and a
/// constant, which is the curve's to hold) through the rings by least
/// squares. Shading grows toward the corner, so a fit that turns on the way
/// is taken again with `a·u` alone. None when the rings do not span the
/// photo.
fn shading(pairs: &[Pair], knots: &[(f32, f32)]) -> Option<Shading> {
    const RINGS: usize = 10;
    const LEAST_IN_RING: usize = 24;
    const LEAST_RINGS: usize = 6;
    let reach2 = REACH * REACH;
    let mut rings: Vec<(f64, Vec<f32>)> = vec![(0., Vec::new()); RINGS];
    for p in pairs {
        // Mid-tones, where the curve is surest and neither side is near a clip.
        if !(0.2..=0.8).contains(&p.jpeg) || p.photo < 0.002 {
            continue;
        }
        let Some(x) = inverse(knots, p.jpeg) else {
            continue;
        };
        let ev = (srgb_decode(x) / p.photo).log2();
        if ev.is_finite() {
            let ring = ((p.radius2 / reach2 * RINGS as f32) as usize).min(RINGS - 1);
            rings[ring].0 += f64::from(p.radius2);
            rings[ring].1.push(ev);
        }
    }
    // Each ring's mean u, median EV and weight.
    let mut rows: Vec<[f64; 3]> = Vec::new();
    let (mut innermost, mut outermost) = (RINGS, 0);
    for (i, (sum_u, evs)) in rings.iter_mut().enumerate() {
        if evs.len() < LEAST_IN_RING {
            continue;
        }
        evs.sort_by(f32::total_cmp);
        let n = evs.len() as f64;
        rows.push([*sum_u / n, f64::from(evs[evs.len() / 2]), n]);
        innermost = innermost.min(i);
        outermost = i;
    }
    if rows.len() < LEAST_RINGS || innermost > 1 || outermost < RINGS - 2 {
        return None;
    }
    least_squares::<3>(&rows)
        .map(|c| Shading { a: c[1], b: c[2] })
        // One way all the way from the centre (u = 0) to the corner (u = 1).
        .filter(|s| s.a * (s.a + 2. * s.b) >= 0.)
        .or_else(|| least_squares::<2>(&rows).map(|c| Shading { a: c[1], b: 0. }))
}

/// The polynomial of `N` terms in u through `rows` (u, value, weight) by
/// weighted least squares, its coefficients from the constant up; none when
/// the rows do not determine it.
fn least_squares<const N: usize>(rows: &[[f64; 3]]) -> Option<[f64; N]> {
    let mut m = [[0f64; N]; N];
    let mut v = [0f64; N];
    for [u, value, weight] in rows {
        let powers: [f64; N] = std::array::from_fn(|i| u.powi(i as i32));
        for (i, p) in powers.iter().enumerate() {
            v[i] += weight * p * value;
            for (j, q) in powers.iter().enumerate() {
                m[i][j] += weight * p * q;
            }
        }
    }
    // Gaussian elimination with partial pivoting.
    for col in 0..N {
        let pivot = (col..N).max_by(|a, b| m[*a][col].abs().total_cmp(&m[*b][col].abs()))?;
        if m[pivot][col].abs() < 1e-12 {
            return None;
        }
        m.swap(col, pivot);
        v.swap(col, pivot);
        let pivot_row = m[col];
        for row in col + 1..N {
            let f = m[row][col] / pivot_row[col];
            for (cell, p) in m[row].iter_mut().zip(pivot_row).skip(col) {
                *cell -= f * p;
            }
            v[row] -= f * v[col];
        }
    }
    let mut out = [0f64; N];
    for row in (0..N).rev() {
        let rest: f64 = (row + 1..N).map(|k| m[row][k] * out[k]).sum();
        out[row] = (v[row] - rest) / m[row][row];
    }
    out.iter().all(|c| c.is_finite()).then_some(out)
}

/// The camera's tone curve for `stage`, the photo as the RAW tone stage
/// receives it, from `preview`, its embedded JPEG; or why it can't be read
/// (the JPEG does not line up with the photo, or too little of it is usable).
///
/// The first curve is matched in the centre, where a lens shades least; the
/// shading is measured against it, the curve matched again over the whole
/// photo with the shading given back, and both once more.
pub fn matched_tone(stage: &Stage, preview: Preview) -> Result<Matched, Refusal> {
    let pairs = pairs_of(stage, preview)?;
    if pairs.len() < LEAST_PAIRS {
        return Err(refuse(format!("Only {} pairs to match", pairs.len())));
    }
    let centre2 = CENTRE * CENTRE;
    let central = pairs.iter().filter(|p| p.radius2 <= centre2).count();
    let everywhere = f32::INFINITY;
    let mut knots = curve(
        &pairs,
        None,
        if central >= LEAST_PAIRS {
            centre2
        } else {
            everywhere
        },
    );
    let reach2 = REACH * REACH;
    let mut measured = None;
    for _ in 0..2 {
        measured = shading(&pairs, &knots);
        let given_back = measured.filter(|s| s.ev(reach2) >= LEAST_EV);
        knots = curve(&pairs, given_back, everywhere);
        if given_back.is_none() {
            break;
        }
    }
    Ok(Matched {
        knots,
        shading_ev: measured.map_or(0., |s| s.ev(reach2) as f32),
        pairs: pairs.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rm_camera_look::Rgb;
    use crate::rm_camera_look::solve::interpolate as at;

    /// A camera's tone: brighter mid-tones and more contrast, on linear light.
    fn camera(p: Rgb) -> Rgb {
        p.map(|v| {
            let e = srgb_encode(v).powf(0.8);
            srgb_decode(e * e * (3. - 2. * e) * 0.5 + e * 0.5)
        })
    }
    /// The same on an encoded value.
    fn camera_encoded(x: f32) -> f32 {
        srgb_encode(camera([srgb_decode(x); 3])[0])
    }

    /// `stage` as a lens that loses `corner_ev` at the corner delivers it.
    fn shaded(stage: &Stage, corner_ev: f32) -> Stage {
        let (w, h) = (stage.width as f32, stage.height as f32);
        let linear = stage
            .linear
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (dx, dy) = (
                    (i as u32 % stage.width) as f32 + 0.5 - w / 2.,
                    (i as u32 / stage.width) as f32 + 0.5 - h / 2.,
                );
                let u = (dx * dx + dy * dy) / ((w * w + h * h) / 4.);
                p.map(|v| v * (-corner_ev * (0.6 * u + 0.4 * u * u)).exp2())
            })
            .collect();
        Stage {
            width: stage.width,
            height: stage.height,
            clipped: stage.clipped.clone(),
            linear,
        }
    }

    /// A plain wall with a little texture and a stack of coloured cups at
    /// the right: a scene of one tone, where two histograms say least.
    fn wall(width: u32, height: u32) -> Stage {
        let cups: [Rgb; 4] = [
            [0.45, 0.06, 0.05],
            [0.05, 0.25, 0.4],
            [0.5, 0.42, 0.06],
            [0.04, 0.3, 0.1],
        ];
        let linear = (0..width * height)
            .map(|i| {
                let (x, y) = ((i % width) as f32, (i / width) as f32);
                let (fx, fy) = (x / width as f32, y / height as f32);
                if (0.72..0.86).contains(&fx) && (0.3..0.8).contains(&fy) {
                    let cup = (((fy - 0.3) / 0.5 * 4.) as usize).min(3);
                    let light = 0.8 + 0.4 * ((fx - 0.72) / 0.14);
                    return cups[cup].map(|v| v * light);
                }
                let texture = 0.012 * (x * 0.21).sin() * (y * 0.17).cos()
                    + 0.008 * (x * 0.05 + y * 0.09).sin();
                [0.2 + texture; 3]
            })
            .collect::<Vec<Rgb>>();
        Stage {
            width,
            height,
            clipped: vec![false; linear.len()],
            linear,
        }
    }

    /// How far `knots` are from the camera's curve over the encoded values
    /// `range`, at worst.
    fn worst(knots: &[(f32, f32)], range: std::ops::RangeInclusive<f32>) -> f32 {
        (0..=100)
            .map(|i| range.start() + (range.end() - range.start()) * i as f32 / 100.)
            .map(|x| (at(knots, x) - camera_encoded(x)).abs())
            .fold(0., f32::max)
    }

    /// The camera's curve is read from a photo whose lens shades nothing, and
    /// no shading is found in it.
    #[test]
    fn the_cameras_curve_is_read_from_the_pairs() {
        let stage = pairs::tests::stage_of_blobs(768, 512);
        let preview = pairs::tests::preview_through(&stage, camera);
        let matched = matched_tone(&stage, preview).unwrap_or_else(|e| panic!("{}", e.reason));
        assert!(matched.shading_ev.abs() < 0.05, "{matched:?}");
        assert_eq!(matched.knots.first(), Some(&(0., 0.)));
        assert_eq!(matched.knots.last(), Some(&(1., 1.)));
        assert!(
            matched
                .knots
                .windows(2)
                .all(|k| k[0].0 < k[1].0 && k[0].1 <= k[1].1)
        );
        assert!(worst(&matched.knots, 0.3..=0.7) < 0.03, "{matched:?}");
    }

    /// A lens that loses 1.5 EV at the corner, corrected in the camera's
    /// JPEG and not in the photo: the shading is measured, and the curve is
    /// the camera's all the same.
    #[test]
    fn the_cameras_curve_is_read_through_the_lens_shading() {
        let scene = pairs::tests::stage_of_blobs(768, 512);
        let preview = pairs::tests::preview_through(&scene, camera);
        let photo = shaded(&scene, 1.5);
        let matched = matched_tone(&photo, preview).unwrap_or_else(|e| panic!("{}", e.reason));
        // 1.5 EV at the corner is 0.6 u + 0.4 u² of it at REACH.
        let u = REACH * REACH;
        let at_reach = 1.5 * (0.6 * u + 0.4 * u * u);
        assert!((matched.shading_ev - at_reach).abs() < 0.1, "{matched:?}");
        assert!(worst(&matched.knots, 0.3..=0.7) < 0.03, "{matched:?}");
    }

    /// The plain wall behind a lens that loses 2 EV at the corner: the wall's
    /// one tone goes to the JPEG's, and the curve around it keeps its slope.
    /// Two whole histograms flatten it (the app's mods/raw_tone.rs holds that
    /// against this).
    #[test]
    fn a_plain_wall_behind_a_shading_lens_keeps_its_contrast() {
        let scene = wall(768, 512);
        let preview = pairs::tests::preview_through(&scene, camera);
        let photo = shaded(&scene, 2.);
        let matched = matched_tone(&photo, preview).unwrap_or_else(|e| panic!("{}", e.reason));
        assert!(matched.shading_ev > 1., "{matched:?}");
        let wall = srgb_encode(0.2);
        assert!(
            (at(&matched.knots, wall) - camera_encoded(wall)).abs() < 0.02,
            "{matched:?}"
        );
        // Half a stop either side of the wall is still told apart.
        let (darker, brighter) = (srgb_encode(0.14), srgb_encode(0.28));
        let step = at(&matched.knots, brighter) - at(&matched.knots, darker);
        let cameras = camera_encoded(brighter) - camera_encoded(darker);
        assert!(
            step > 0.6 * cameras,
            "{step} against {cameras}: {matched:?}"
        );
    }

    /// A JPEG of another picture is refused, as a look's fit refuses it.
    #[test]
    fn another_picture_is_refused() {
        let stage = pairs::tests::stage_of_blobs(768, 512);
        let other = pairs::tests::stage_of_stripes(768, 512);
        let preview = pairs::tests::preview_through(&other, |p| p);
        let refused = matched_tone(&stage, preview).expect_err("refused");
        assert!(refused.reason.contains("line up"), "{}", refused.reason);
    }

    /// The same fit twice is the same to the bit.
    #[test]
    fn a_fit_is_the_same_twice() {
        let scene = pairs::tests::stage_of_blobs(768, 512);
        let preview = pairs::tests::preview_through(&scene, camera);
        let photo = shaded(&scene, 1.);
        let first =
            matched_tone(&photo, preview.clone()).unwrap_or_else(|e| panic!("{}", e.reason));
        let again = matched_tone(&photo, preview).unwrap_or_else(|e| panic!("{}", e.reason));
        assert_eq!(first, again);
    }
}
