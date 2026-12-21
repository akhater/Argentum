//! Positive Whites as Camera Raw 18.7 renders it, from RAWmakase's measured tables.
//!
//! Camera Raw's Whites above 0 stretches the photo's brightest tones toward white: the
//! level it stretches toward follows the photo (twice its 99th percentile of textured
//! luminance, lifted for a photo of narrow range, capped near the sensor's white), and
//! the shape follows the sensor's white and the photo's maximum. At +100 it lifts
//! near-white tones by up to about two stops.
//!
//! RAWmakase measured the response on neutral ramps (`white3.bin`, `white.bin`): Camera
//! Raw's white curve per sensor white, maximum and Whites. Camera Raw's Whites lifts its
//! default output `d(x)` (Whites 0) to `r_s(x)`, at most to its white, 1. The app keeps
//! its own default look, which reaches white at its own level `W` (where its tone curve
//! reaches the top). Below Camera Raw's shoulder a value takes Camera Raw's lift in
//! stops, `x · r_s / d`; near its white it takes the share of the room left to `W` that
//! Camera Raw's Whites takes of its own, `(r_s − d) / (1 − d)`, so what Camera Raw takes
//! to white comes to `W` and nothing passes it. One blend between the two, as `d` goes
//! from [`SHOULDER`] to [`NEAR_WHITE`] ([`Whites::new`]). `r_s` and `d` are read at
//! Camera Raw's scene value, the app's raised by the exposure offset the app's
//! rendering carries after this stage. Whites 0 leaves every value. It is applied DNG
//! RGBTone fashion, as Camera Raw's white curve is: the brightest and darkest channel are
//! curved and the middle one keeps its place between them, so hues keep. On Camera Raw's
//! three white ramps the effect of +50 and +100 lands within 0.02 EV of Camera Raw's
//! (`scene_tone_measure` in the app holds the measurement).
//!
//! [`Whites::new`] lays the share out per photo for the nine slider positions from 0 to
//! 1, over log2 values [`layout::FIRST`] to [`layout::LAST`] in sixteenth stops, after
//! a header holding `W` ([`layout`]); at and below the first the share is 0, where the
//! tables' 16-bit samples no longer resolve one. [`Whites::at`] is the CPU twin of
//! `rm_whites` in the app's `shaders/modules.wgsl`, which reads the same samples
//! ([`Whites::gpu_data`]).
//!
//! FROM RAWMAKASE
//!
//! RAWmakase v0.12.1 (dadf8d0b, MIT), `crates/rawmakase-engine/src/develop/scene_tone/`:
//! `white3.bin` and `white.bin` copied byte for byte (`rm_whites/`; v0.13.1 and v0.14.0 have the same
//! bytes, and their Source lines are in `rm_scene_tone.source`, written and checked by
//! `scripts/rawmakase-tone-rule.mjs`; a test below pins their FNV-1a 64 hashes), and from `global.rs` their layout constants,
//! `POS_WHITES_EXTRAP_ALPHA`, `bracket`, `evaluate`, and from `GlobalTone::new` the
//! white rows (`white_row`, `neg_white_at`, `curve_at`, the positive rows and their
//! monotone pass) and `sdr_white_at`; `rgb_tone` (RGBTone); from `measures.rs`
//! `white_point` and `whites_top`; from `pipeline/tone.rs` `photo_measures`' maximum,
//! `whites_p99` and `whites_p01` (with `median_3x3` and `box_reduce`).
//!
//! WHAT CHANGED
//!
//! - Only positive Whites, as Camera Raw's lift below its shoulder and its share of the
//!   room to the app's own white near it: Camera Raw's default white curve, negative
//!   Whites and the white point are not rendered.
//! - A profile with Camera Raw's default black point (its toe is not divided out), a RAW
//!   (not their rendered-file rule), no print curve, SDR.
//! - The measures are taken on the app's 512 px copy at its local tone anchor, in linear
//!   ProPhoto at Exposure 0; the sensor's white comes from the app (its white balance).
//! - The shares are laid out on a fixed grid of the app's scene values; where Camera
//!   Raw's default is at white already the share is all of the room, and the share is
//!   held where the room narrows so the curve never turns down.

/// Camera Raw's white curve per sensor white, stops the maximum is below it and Whites,
/// at log2(x / maximum) [`U_FIRST`] to 0 in [`U_STEP`]s; 16-bit, 0–65535 for 0–1.
static WHITE3: &[u8] = include_bytes!("rm_whites/white3.bin");
/// Camera Raw's white curve per white point W* and Whites, at log2 scene values
/// [`T_FIRST`] to 6 in [`T_STEP`]s, f32 little-endian.
static WHITE: &[u8] = include_bytes!("rm_whites/white.bin");

/// How far each positive Whites row (0 to +100 in eighths) shifts per stop the
/// stretch level is below `white3.bin`'s five (their `POS_WHITES_EXTRAP_ALPHA`).
const POS_WHITES_EXTRAP_ALPHA: [f32; 9] = [0., 0.002, 0.015, 0.063, 0.209, 0.426, 0.646, 0.814, 1.];
/// `white3.bin`'s log2 sensor whites and the stops below them.
const SENSOR_FIRST: f32 = -3.;
const SENSOR_STEP: f32 = 0.5;
const SENSORS: usize = 15;
const BELOW_STEP: f32 = 0.5;
const BELOWS: usize = 11;
/// log2(x / maximum) of `white3.bin`'s samples.
const U_FIRST: f32 = -14.;
const U_STEP: f32 = 0.125;
const U_SAMPLES: usize = 113;
/// log2 W* of `white.bin`'s first white point and the step between them.
const WHITE_FIRST: f32 = -1.;
const WHITE_STEP: f32 = 0.25;
const WHITE_POINTS: usize = 25;
/// Whites −1 to 1 in eighths; the middle one is 0.
const SLIDERS: usize = 17;
const ZERO: usize = SLIDERS / 2;
/// log2 scene values of `white.bin`'s samples.
const T_FIRST: f32 = -16.;
const T_STEP: f32 = 0.125;
const T_SAMPLES: usize = 177;
/// Long edge of the copy the maximum and the stretch level are taken on (their
/// `MAX_EDGE`).
const MAX_EDGE: usize = 128;

/// What [`Whites::gpu_data`] holds: [`HEADER`] values (1, the photo's white, 0, 0),
/// then a row of [`SAMPLES`] shares for each of [`ROWS`] Whites positions, 0 to 1 in
/// eighths, the first all 0. The shader reads it at `AG_WH_AT` in `ag_local_tone`.
pub mod layout {
    pub const HEADER: usize = 4;
    pub const ROWS: usize = 9;
    /// log2 of the first sample's value, the step between samples and the last's.
    pub const FIRST: f32 = -10.;
    pub const STEP: f32 = 0.0625;
    pub const LAST: f32 = 8.;
    pub const SAMPLES: usize = ((LAST - FIRST) / STEP) as usize + 1;
    pub const LEN: usize = HEADER + ROWS * SAMPLES;
}

fn value(data: &[u8], i: usize) -> f32 {
    f32::from_le_bytes([
        data[4 * i],
        data[4 * i + 1],
        data[4 * i + 2],
        data[4 * i + 3],
    ])
}

fn value16(data: &[u8], i: usize) -> f32 {
    f32::from(u16::from_le_bytes([data[2 * i], data[2 * i + 1]])) / 65535.
}

/// The two measured positions around `v` on a grid from `first` in `step`s of `n`
/// positions (clamped to it), and the weight of the upper one (their `bracket`).
fn bracket(v: f32, first: f32, step: f32, n: usize) -> (usize, f32) {
    let f = ((v - first) / step).clamp(0., (n - 1) as f32);
    let i = (f as usize).min(n - 2);
    (i, f - i as f32)
}

/// A curve sampled at log2 inputs `first`, `first + step`, …: linear below the first
/// sample, constant above the last (their `evaluate`).
fn evaluate(samples: &[f32], first: f32, step: f32, x: f32) -> f32 {
    let low = first.exp2();
    if x <= low {
        return x * samples[0] / low;
    }
    let f = (x.log2() - first) / step;
    let n = samples.len();
    if f >= (n - 1) as f32 {
        return samples[n - 1];
    }
    let i = f as usize;
    let t = f - i as f32;
    samples[i] * (1. - t) + samples[i + 1] * t
}

/// `white.bin`'s row at white point `w` and slider `s`, sample `k`.
fn row_at(w: usize, s: usize, k: usize) -> f32 {
    value(WHITE, (w * SLIDERS + s) * T_SAMPLES + k)
}

/// The Whites `s` row at a negative white point `wp` (W* in [−1, 0)), read at log2
/// scene value `log`: two rows interpolated geometrically at fixed `log − W*` (their
/// `neg_white_at`).
fn neg_white_at(wp: f32, s: usize) -> impl Fn(f32) -> f32 {
    let (w, tw) = bracket(wp, WHITE_FIRST, WHITE_STEP, WHITE_POINTS);
    let wp0 = WHITE_FIRST + w as f32 * WHITE_STEP;
    let wp1 = wp0 + WHITE_STEP;
    let r0: Vec<f32> = (0..T_SAMPLES).map(|k| row_at(w, s, k)).collect();
    let r1: Vec<f32> = (0..T_SAMPLES).map(|k| row_at(w + 1, s, k)).collect();
    move |log: f32| {
        if tw == 0. {
            return evaluate(&r0, T_FIRST, T_STEP, log.exp2());
        }
        let u = log - wp;
        let y0 = evaluate(&r0, T_FIRST, T_STEP, (wp0 + u).exp2());
        let y1 = evaluate(&r1, T_FIRST, T_STEP, (wp1 + u).exp2());
        if y0 > 0. && y1 > 0. {
            y0.powf(1. - tw) * y1.powf(tw)
        } else {
            y0 * (1. - tw) + y1 * tw
        }
    }
}

/// The default (Whites 0) curve at white point `wp` over `white.bin`'s samples (their
/// `white_row`).
fn white_row(wp: f32) -> Vec<f32> {
    if wp < 0. {
        let eval = neg_white_at(wp, ZERO);
        (0..T_SAMPLES)
            .map(|k| eval(T_FIRST + k as f32 * T_STEP))
            .collect()
    } else {
        let (w, tw) = bracket(wp, WHITE_FIRST, WHITE_STEP, WHITE_POINTS);
        (0..T_SAMPLES)
            .map(|k| row_at(w, ZERO, k) * (1. - tw) + row_at(w + 1, ZERO, k) * tw)
            .collect()
    }
}

/// `white3.bin`'s curves around sensor white `s_val` and maximum `max` at Whites row `s`,
/// read at log2 scene value `log` (relative to each curve's own maximum) and blended;
/// above a curve's maximum it rolls on to white with `tail` (their `curve_at`).
fn curve_at(s_val: f32, max: f32, s: usize, log: f32, tail: &dyn Fn(f32) -> f32) -> f32 {
    let (i, ti) = bracket(s_val, SENSOR_FIRST, SENSOR_STEP, SENSORS);
    let (j, tj) = bracket(s_val - max, 0., BELOW_STEP, BELOWS);
    let at = |i: usize, j: usize| {
        let corner = SENSOR_FIRST + i as f32 * SENSOR_STEP - j as f32 * BELOW_STEP;
        let base = ((i * BELOWS + j) * SLIDERS + s) * U_SAMPLES;
        let f = (log - corner - U_FIRST) / U_STEP;
        if f > (U_SAMPLES - 1) as f32 {
            let at_top = value16(WHITE3, base + U_SAMPLES - 1);
            let (r, rm) = (tail(log), tail(corner));
            return if rm < 1. {
                at_top + (1. - at_top) * ((r - rm) / (1. - rm)).clamp(0., 1.)
            } else {
                at_top
            };
        }
        let f = f.max(0.);
        let n = (f as usize).min(U_SAMPLES - 2);
        let t = f - n as f32;
        value16(WHITE3, base + n) * (1. - t) + value16(WHITE3, base + n + 1) * t
    };
    (at(i, j) * (1. - tj) + at(i, j + 1) * tj) * (1. - ti)
        + (at(i + 1, j) * (1. - tj) + at(i + 1, j + 1) * tj) * ti
}

/// Camera Raw's white curves for one photo at one Exposure: Whites 0 to 1 in eighths,
/// over log2 x from `top` + [`U_FIRST`] to `top`, then the default curve's roll-off
/// above `top` (their `GlobalTone::new` for a RAW with a default black point, positive
/// rows only).
#[derive(Debug, Clone, PartialEq)]
struct Curves {
    top: f32,
    rows: Vec<[f32; U_SAMPLES]>,
    tail: Vec<f32>,
}

impl Curves {
    /// For the sensor's white, the photo's maximum, the level positive Whites stretches
    /// toward and the white point (log2, at the render's Exposure).
    fn new([sensor, top, stretch, white_point]: [f32; 4]) -> Self {
        let last = SENSOR_FIRST + (SENSORS - 1) as f32 * SENSOR_STEP;
        let max_below = (BELOWS - 1) as f32 * BELOW_STEP;
        let raw_sensor = sensor;
        let sensor = sensor.clamp(SENSOR_FIRST, last);
        let within = |t: f32| sensor - (sensor - t).clamp(0., max_below);
        let top = within(top);
        let tail = white_row(white_point);
        let tail_at = |log: f32| evaluate(&tail, T_FIRST, T_STEP, log.exp2());
        let w_neg = raw_sensor.clamp(-1., 0.);
        let m_norm = (stretch - w_neg).min(sensor.max(1.));
        let s_ref = sensor.clamp(m_norm, m_norm + max_below).clamp(0., last);
        let m_clamped = m_norm.max(-max_below);
        let extra = (-max_below - m_norm).max(0.);
        let ref_tail = white_row(if w_neg < 0. {
            s_ref
        } else {
            white_point.max(s_ref)
        });
        let ref_tail_at = |log: f32| evaluate(&ref_tail, T_FIRST, T_STEP, log.exp2());
        let neg_white = (w_neg < 0.).then(|| white_row(w_neg));
        let neg_eval = (w_neg < 0.).then(|| neg_white_at(w_neg, ZERO));
        let rows = (ZERO..SLIDERS)
            .map(|s| {
                let mut row: [f32; U_SAMPLES] = std::array::from_fn(|k| {
                    let log = top + U_FIRST + k as f32 * U_STEP;
                    let default = match &neg_eval {
                        Some(eval) => eval(log),
                        None => curve_at(sensor, top, ZERO, log, &tail_at),
                    };
                    if s == ZERO {
                        return default;
                    }
                    let log_norm = log - w_neg;
                    let ref_s = curve_at(
                        s_ref,
                        m_clamped,
                        s,
                        log_norm + POS_WHITES_EXTRAP_ALPHA[s - ZERO] * extra,
                        &ref_tail_at,
                    );
                    let ref_0 = curve_at(s_ref, m_clamped, ZERO, log_norm, &ref_tail_at);
                    match &neg_white {
                        Some(neg_row) => {
                            let scale = w_neg.exp2();
                            let y_s = evaluate(neg_row, T_FIRST, T_STEP, scale * ref_s);
                            let y_0 = evaluate(neg_row, T_FIRST, T_STEP, scale * ref_0);
                            (default + y_s - y_0).max(0.)
                        }
                        None => (default + ref_s - ref_0).max(0.),
                    }
                });
                // The stretch's difference, added to the default curve, can dip where
                // the stretch level is below the photo's maximum; the curve never
                // decreases.
                for k in 1..U_SAMPLES {
                    row[k] = row[k].max(row[k - 1]);
                }
                row
            })
            .collect();
        Self { top, rows, tail }
    }

    /// Row `r` (Whites `r` eighths) at scene value `x` (their `sdr_white_at`).
    fn white_at(&self, r: usize, x: f32) -> f32 {
        let curve = &self.rows[r];
        let top = self.top.exp2();
        if x <= top {
            return evaluate(curve, self.top + U_FIRST, U_STEP, x);
        }
        // Specks brighter than the maximum roll on to white with the default curve; a
        // curve Whites has already stretched past white stays there.
        let at_top = curve[U_SAMPLES - 1];
        let r = evaluate(&self.tail, T_FIRST, T_STEP, x);
        let rm = evaluate(&self.tail, T_FIRST, T_STEP, top);
        if rm < 1. && at_top < 1. {
            at_top + (1. - at_top) * ((r - rm) / (1. - rm)).clamp(0., 1.)
        } else {
            at_top
        }
    }
}

/// RAWmakase's scene luminance: linear ProPhoto's Y.
pub use crate::rm_haze::luminance;

/// What positive Whites follows in a photo, measured on its copy at Exposure 0 (log2
/// scene values; their `PhotoMeasures`' white fields).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    /// The sensor's white for a neutral: the level at which its last channel clips.
    pub sensor_white: f32,
    /// The brightest channel's maximum on the copy reduced to 128 px, at most the
    /// sensor's white: bright areas count, specks do not.
    pub max: f32,
    /// The 99th percentile of luminance over the textured cells of the copy reduced to
    /// 128 px: a stop below the level Whites stretches toward.
    pub whites_p99: f32,
    /// The 1st percentile of luminance over every cell: under five stops of range
    /// between the two, the level is lifted.
    pub whites_p01: f32,
}

impl Measures {
    /// The measures of a copy, `width` × `height`: `scene` in linear ProPhoto at
    /// Exposure 0, `flat` the luminance the flat cells are found on (the copy before
    /// the white balance the user set, so a Temp drag cannot flip a cell), and the
    /// sensor's white (log2) as the app knows it (their `photo_measures`).
    pub fn of(
        scene: &[[f32; 3]],
        flat: &[f32],
        width: usize,
        height: usize,
        sensor_white: f32,
    ) -> Self {
        assert_eq!(scene.len(), width * height);
        assert_eq!(flat.len(), width * height);
        let white = sensor_white.exp2();
        let max = box_reduce(scene, width, height)
            .into_iter()
            .flatten()
            .fold(f32::MIN_POSITIVE, f32::max);
        let lum: Vec<f32> = scene.iter().map(|p| luminance(*p)).collect();
        let (p99, p01) = whites_levels(&lum, flat, width, height);
        Self {
            sensor_white,
            max: max.min(white).log2(),
            whites_p99: crate::rm_local_tone::level(p99),
            whites_p01: crate::rm_local_tone::level(p01),
        }
    }

    /// The white point (log2 W*) at `exposure` stops: the sensor's white, limited to
    /// twice the photo's maximum but not below 1; with the sensor's white below 1, that
    /// white but not below 0.5 (their `white_point`).
    pub fn white_point(&self, exposure: f32) -> f32 {
        let sensor = self.sensor_white + exposure;
        if sensor < 0. {
            sensor.max(-1.)
        } else {
            sensor.min((self.max + exposure + 1.).max(0.))
        }
    }

    /// The level positive Whites stretches toward (log2) at `exposure` stops: twice the
    /// 99th percentile of textured luminance, lifted by `0.2 · (5 − range)` when the
    /// photo's range is under five stops, capped at the sensor's white but no lower
    /// than its stop above 0.5 (their `whites_top`).
    pub fn whites_top(&self, exposure: f32) -> f32 {
        let sensor = self.sensor_white + exposure;
        let cap = sensor.max(sensor.clamp(-1., 0.) + 1.);
        let range = (self.whites_p99 - self.whites_p01).max(0.);
        (self.whites_p99 + exposure + 1. + 0.2 * (5. - range).max(0.)).min(cap)
    }
}

/// 3×3 median of a `w` × `h` plane, edges clamped (their `median_3x3`).
fn median_3x3(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let (ym, yp) = (y.saturating_sub(1), (y + 1).min(h - 1));
        for x in 0..w {
            let (xm, xp) = (x.saturating_sub(1), (x + 1).min(w - 1));
            let mut win = [
                src[ym * w + xm],
                src[ym * w + x],
                src[ym * w + xp],
                src[y * w + xm],
                src[y * w + x],
                src[y * w + xp],
                src[yp * w + xm],
                src[yp * w + x],
                src[yp * w + xp],
            ];
            win.select_nth_unstable_by(4, f32::total_cmp);
            out[y * w + x] = win[4];
        }
    }
    out
}

/// The reduced copy's size and each box's bounds: the long edge at [`MAX_EDGE`].
fn boxes(width: usize, height: usize) -> impl Iterator<Item = [usize; 4]> {
    let scale = (MAX_EDGE as f32 / width.max(height) as f32).min(1.);
    let (bw, bh) = (
        ((width as f32 * scale).round() as usize).max(1),
        ((height as f32 * scale).round() as usize).max(1),
    );
    (0..bw * bh).map(move |i| {
        let (bx, by) = (i % bw, i / bw);
        let x0 = bx * width / bw;
        let y0 = by * height / bh;
        [
            x0,
            y0,
            ((bx + 1) * width / bw).max(x0 + 1),
            ((by + 1) * height / bh).max(y0 + 1),
        ]
    })
}

/// `pixels` averaged into boxes so the long edge is [`MAX_EDGE`] (their `box_reduce`).
fn box_reduce(pixels: &[[f32; 3]], width: usize, height: usize) -> Vec<[f32; 3]> {
    boxes(width, height)
        .map(|[x0, y0, x1, y1]| {
            let mut sum = [0f32; 3];
            for y in y0..y1 {
                for p in &pixels[y * width + x0..y * width + x1] {
                    (0..3).for_each(|c| sum[c] += p[c]);
                }
            }
            sum.map(|v| v / ((x1 - x0) * (y1 - y0)) as f32)
        })
        .collect()
}

/// The 99th percentile of luminance over the cells that are not flat, and the 1st
/// over every cell, on the copy median-filtered and reduced to [`MAX_EDGE`] (their
/// `photo_measures`' `whites_p99` and `whites_p01`).
fn whites_levels(lum: &[f32], flat: &[f32], width: usize, height: usize) -> (f32, f32) {
    if lum.is_empty() {
        return (0.5, FALLBACK_P01);
    }
    let median = width.max(height) > MAX_EDGE && width >= 3 && height >= 3;
    let (lum, flat) = if median {
        (
            std::borrow::Cow::Owned(median_3x3(lum, width, height)),
            std::borrow::Cow::Owned(median_3x3(flat, width, height)),
        )
    } else {
        (
            std::borrow::Cow::Borrowed(lum),
            std::borrow::Cow::Borrowed(flat),
        )
    };
    let mut all_cells = Vec::new();
    let mut kept = Vec::new();
    for [x0, y0, x1, y1] in boxes(width, height) {
        let count = (x1 - x0) * (y1 - y0);
        let (mut sum, mut sum_a) = (0f32, 0f32);
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for y in y0..y1 {
            for i in y * width + x0..y * width + x1 {
                sum += lum[i];
                sum_a += flat[i];
                lo = lo.min(flat[i]);
                hi = hi.max(flat[i]);
            }
        }
        let mean = sum / count as f32;
        all_cells.push(mean);
        let is_flat = if count > 1 {
            hi - lo <= 1e-4 * (sum_a / count as f32).max(1e-6)
        } else {
            let i = y0 * width + x0;
            let a = flat[i];
            let mut diff = 0f32;
            if y0 > 0 {
                diff = diff.max((a - flat[i - width]).abs());
            }
            if y0 + 1 < height {
                diff = diff.max((a - flat[i + width]).abs());
            }
            if x0 > 0 {
                diff = diff.max((a - flat[i - 1]).abs());
            }
            if x0 + 1 < width {
                diff = diff.max((a - flat[i + 1]).abs());
            }
            diff <= 1e-4 * a.max(1e-6)
        };
        if !is_flat {
            kept.push(mean);
        }
    }
    let total = all_cells.len();
    let k01 = (total - 1) / 100;
    let p01 = *all_cells
        .clone()
        .select_nth_unstable_by(k01, f32::total_cmp)
        .1;
    let sample = if kept.len() >= 100 && kept.len() * 50 >= total {
        &mut kept
    } else {
        &mut all_cells
    };
    let k99 = (sample.len() - 1) * 99 / 100;
    let p99 = *sample.select_nth_unstable_by(k99, f32::total_cmp).1;
    (p99, p01)
}

/// An empty copy's 1st percentile: as dark as the levels go.
const FALLBACK_P01: f32 = 0.;

/// Camera Raw's default white curve for a photo (Whites 0), for what reads Camera Raw's
/// default render as its input: negative Blacks (`rm_blacks`).
#[derive(Debug, Clone, PartialEq)]
pub struct DefaultWhite {
    curves: Curves,
    offset: f32,
}

impl DefaultWhite {
    /// For a photo with `measures` (at Exposure 0, in the app's scene values) rendered
    /// at `exposure` stops, for an app whose values sit `offset` stops below Camera
    /// Raw's ([`Whites::new`]).
    pub fn new(measures: Measures, exposure: f32, offset: f32) -> Self {
        let e = exposure + offset;
        Self {
            curves: Curves::new([
                measures.sensor_white + e,
                measures.max + e,
                measures.whites_top(e),
                measures.white_point(e),
            ]),
            offset,
        }
    }

    /// Camera Raw's default white curve's output for the app's value `v`: its scene
    /// value rolled off toward its white, with the black response of its calibration
    /// ([`Self::calibration_key`]) still in it.
    pub fn at(&self, v: f32) -> f32 {
        self.curves.white_at(0, v * self.offset.exp2())
    }

    /// log2 of the dark key whose default black the white tables carry: their darkest
    /// patch, 14 stops below the photo's maximum (RAWmakase's `top − 14`).
    pub fn calibration_key(&self) -> f32 {
        self.curves.top + U_FIRST
    }
}

/// Camera Raw's default output at which its highlights start to roll off toward white:
/// below it Whites follows Camera Raw's lift in stops.
pub const SHOULDER: f32 = 0.5;
/// Camera Raw's default output from which Whites takes Camera Raw's share of the room
/// to white.
pub const NEAR_WHITE: f32 = 0.9;

/// A photo's positive Whites: Camera Raw's curves for it, and the share of each value's
/// headroom its Whites takes, per slider row and sample, as the shader reads them.
#[derive(Debug, Clone, PartialEq)]
pub struct Whites {
    data: Vec<f32>,
    white: f32,
    offset: f32,
    curves: Curves,
}

impl Whites {
    /// The shares of a photo with `measures` (at Exposure 0, in the app's scene values)
    /// rendered at `exposure` stops, for an app whose values sit `offset` stops below
    /// Camera Raw's (the camera's exposure offset the rendering carries after this
    /// stage) and whose rendering reaches white at `white`. The measures follow
    /// Exposure, as Camera Raw's do.
    ///
    /// Camera Raw's Whites `s` lifts its default output `d(x)` to `r_s(x)`. Below its
    /// shoulder a value here takes the same lift in stops, `x · r_s / d`; near Camera
    /// Raw's white it takes the same share of the room left to `white` that Camera
    /// Raw's takes of its own, `(r_s − d) / (1 − d)`, so what Camera Raw takes to white
    /// comes to `white` and nothing passes it. Written as a share of the room either
    /// way, and blended between the two as `d` goes from [`SHOULDER`] to
    /// [`NEAR_WHITE`]:
    ///
    /// ```text
    /// ratio(x)    = x · (r_s/d − 1) / (white − x)      (at most 1)
    /// headroom(x) = (r_s − d) / (1 − d)
    /// out(x)      = x + (white − x) · mix(ratio, headroom, smoothstep(SHOULDER, NEAR_WHITE, d))
    /// ```
    pub fn new(measures: Measures, exposure: f32, offset: f32, white: f32) -> Self {
        let e = exposure + offset;
        let curves = Curves::new([
            measures.sensor_white + e,
            measures.max + e,
            measures.whites_top(e),
            measures.white_point(e),
        ]);
        let mut data = vec![1.0, white, 0.0, 0.0];
        for row in 0..layout::ROWS {
            // The previous sample's value and share.
            let (mut x0, mut s0) = (0f32, 0f32);
            for k in 0..layout::SAMPLES {
                let x = (layout::FIRST + k as f32 * layout::STEP).exp2();
                // Whites 0, and the first sample of every row, leave the value: below it
                // the tables' 16-bit samples no longer resolve a share.
                let share = if row == 0 || k == 0 {
                    0.0
                } else {
                    let at = x * offset.exp2();
                    let d = curves.white_at(0, at);
                    let lifted = curves.white_at(row, at);
                    // Where Camera Raw is at white already its room is gone: the
                    // share's limit there is all of it.
                    let headroom = if d < 1.0 {
                        ((lifted - d) / (1.0 - d)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let ratio = if x < white && d > 0.0 {
                        (x * (lifted / d - 1.0) / (white - x)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let t = ((d - SHOULDER) / (NEAR_WHITE - SHOULDER)).clamp(0.0, 1.0);
                    let near = t * t * (3.0 - 2.0 * t);
                    let share = ratio + (headroom - ratio) * near;
                    // Camera Raw's curve never turns down; the share of a room that
                    // narrows can. Between two samples `out` rises slowest at the first
                    // when the share falls, so holding its slope there at 0 or more holds
                    // `out` rising all the way.
                    if x0 < white {
                        let slope = std::f32::consts::LN_2 * layout::STEP * x0;
                        share.max(s0 - slope * (1.0 - s0) / (white - x0))
                    } else {
                        share
                    }
                };
                (x0, s0) = (x, share);
                data.push(share);
            }
        }
        Self {
            data,
            white,
            offset,
            curves,
        }
    }

    /// The share of its headroom a channel value `v` takes at Whites `s` (0 to 1): 0 at
    /// and below 2^[`layout::FIRST`], the last sample's above 2^[`layout::LAST`], linear
    /// between samples in log2 and between rows.
    pub fn share(&self, s: f32, v: f32) -> f32 {
        let fs = (s * 8.0).clamp(0.0, (layout::ROWS - 1) as f32);
        let r = (fs as usize).min(layout::ROWS - 2);
        let ts = fs - r as f32;
        let fy = ((v.max(1e-30).log2() - layout::FIRST) / layout::STEP)
            .clamp(0.0, (layout::SAMPLES - 1) as f32);
        let k = (fy as usize).min(layout::SAMPLES - 2);
        let ty = fy - k as f32;
        let at = |row: usize| {
            let g = &self.data[layout::HEADER + row * layout::SAMPLES..];
            g[k] * (1.0 - ty) + g[k + 1] * ty
        };
        at(r) * (1.0 - ts) + at(r + 1) * ts
    }

    /// What Whites `s` adds to a channel value `v`: its share of the room to white.
    fn added(&self, s: f32, v: f32) -> f32 {
        (self.white - v).max(0.0) * self.share(s, v)
    }

    /// Whites `s` (0 to 1) on `p`, linear ProPhoto, DNG RGBTone fashion: the brightest
    /// and darkest channel take the curve, the middle one keeps its place between them
    /// (their `rgb_tone`). Written as what the curve adds, so a pixel whose channels it
    /// leaves comes back exactly.
    pub fn at(&self, p: [f32; 3], s: f32) -> [f32; 3] {
        let lo = p[0].min(p[1]).min(p[2]);
        let hi = p[0].max(p[1]).max(p[2]);
        let (a, b) = (self.added(s, lo), self.added(s, hi));
        let span = hi - lo;
        p.map(|v| {
            let t = if span > 1e-12 { (v - lo) / span } else { 1.0 };
            v + a + (b - a) * t
        })
    }

    /// Camera Raw's own output at Whites `s` for the app's value `v` (its white is 1):
    /// what reaches 1 is what Camera Raw clips.
    pub fn camera_raw(&self, s: f32, v: f32) -> f32 {
        let fs = (s * 8.0).clamp(0.0, (layout::ROWS - 1) as f32);
        let r = (fs as usize).min(layout::ROWS - 2);
        let ts = fs - r as f32;
        let at = v * self.offset.exp2();
        self.curves.white_at(r, at) * (1.0 - ts) + self.curves.white_at(r + 1, at) * ts
    }

    /// The shares as the shader reads them ([`layout`]).
    pub fn gpu_data(&self) -> &[f32] {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables are RAWmakase's, byte for byte: their FNV-1a 64 hashes
    /// (SHA-256 42ad51c6… and 73d0700c… for a check by hand; `rm_scene_tone.source`
    /// names them in full, and the script's test compares the files with RAWmakase's).
    #[test]
    fn the_tables_are_rawmakases() {
        let fnv = |data: &[u8]| {
            data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
            })
        };
        assert_eq!(WHITE3.len(), 2 * SENSORS * BELOWS * SLIDERS * U_SAMPLES);
        assert_eq!(WHITE.len(), 4 * WHITE_POINTS * SLIDERS * T_SAMPLES);
        assert_eq!(fnv(WHITE3), WHITE3_FNV);
        assert_eq!(fnv(WHITE), WHITE_FNV);
    }
    const WHITE3_FNV: u64 = 0x3d13_c496_464d_5a73;
    const WHITE_FNV: u64 = 0x1048_9750_ae5e_03f4;

    /// Camera Raw's white ramps' measures (`scene-probes.json`'s `white+2` and
    /// `white+4`, sensor whites 4 and 16, measured on the ramps rebuilt as pictures).
    const RAMP_2: Measures = Measures {
        sensor_white: 2.0,
        max: 2.0,
        whites_p99: 0.969_318_5,
        whites_p01: -11.560_209,
    };
    const RAMP_4: Measures = Measures {
        sensor_white: 4.0,
        max: 4.0,
        whites_p99: 2.958_919_3,
        whites_p01: -9.560_209,
    };

    /// A photo reaching a sensor white of 1, its textured highlights two stops below.
    fn ordinary() -> Measures {
        Measures {
            sensor_white: 1.0,
            max: 1.0,
            whites_p99: -1.5,
            whites_p01: -11.0,
        }
    }

    #[test]
    fn whites_zero_and_the_deepest_values_are_untouched() {
        for (m, offset) in [
            (ordinary(), 0.0),
            (ordinary(), 0.5),
            (RAMP_2, 0.0),
            (RAMP_4, 0.0),
        ] {
            let w = Whites::new(m, 0.0, offset, 1.0);
            for v in [1e-6, 0.001, 0.05, 0.5, 1.0, 4.0, 100.0] {
                assert_eq!(w.share(0.0, v), 0.0, "{v}");
            }
            // At and below 2^-10 the tables' 16-bit samples no longer resolve a share.
            for s in [0.25, 0.5, 1.0] {
                for v in [-0.01, 0.0, 1e-5, 2f32.powi(-10)] {
                    assert_eq!(w.share(s, v), 0.0, "{s} {v}");
                }
            }
            // A pixel whose channels it leaves comes back bit for bit.
            let deep = [2e-4, -3e-4, 9e-4];
            assert_eq!(w.at(deep, 1.0), deep);
            let p = [0.3, 0.2, 0.05];
            assert_eq!(w.at(p, 0.0), p);
        }
    }

    /// More Whites is brighter a stop and a half below the level it stretches toward,
    /// the curve never turns down, and nothing passes the app's white.
    #[test]
    fn whites_lift_more_with_the_slider_never_fold_and_stop_at_white() {
        for (m, offset) in [
            (ordinary(), 0.0),
            (ordinary(), 0.5),
            (RAMP_2, 0.0),
            (RAMP_4, 0.0),
        ] {
            for exposure in [-2.0, 0.0, 1.5] {
                for white in [0.6, 1.0] {
                    let w = Whites::new(m, exposure, offset, white);
                    let out = |s: f32, v: f32| w.at([v; 3], s)[0];
                    let x = (m.whites_top(exposure + offset) - offset - 1.5).exp2();
                    let g: Vec<f32> = [0.25, 0.5, 1.0].iter().map(|&s| out(s, x)).collect();
                    // Within the measured sensor whites (up to 16).
                    let measured = m.sensor_white + exposure + offset <= 4.0;
                    assert!(
                        !measured || x >= white || (g[0] > x && g[1] > g[0] && g[2] > g[1]),
                        "{m:?} {exposure} {white}: {x} -> {g:?}"
                    );
                    let mut worst = 0f32;
                    for s in 1..=8 {
                        let s = s as f32 / 8.0;
                        let mut last = 0f32;
                        for k in 0..=2000 {
                            let v = (-11.0 + k as f32 * 0.01).exp2();
                            let o = out(s, v);
                            worst = worst.max(last - o);
                            assert!(o <= white.max(v) + 1e-6, "{m:?} {exposure} {s} at {v}: {o}");
                            last = o;
                        }
                    }
                    // Float rounding only.
                    assert!(
                        worst <= 1e-6 * white,
                        "{m:?} {exposure} {offset} {white}: {worst}"
                    );
                }
            }
        }
    }

    /// Camera Raw's white ramps (RAWmakase's `scene-probes.json`): patch values and
    /// Camera Raw 18.7's effect of Whites +100, log2(+100 / 0), on a few patches below
    /// the shoulder, rendered with white at 1 and no offset, as the ramps are. Ours within 0.01 EV on each (the means over all patches are in the
    /// app's `scene_tone_measure`).
    #[test]
    fn plus_one_hundred_follows_camera_raws_ramps() {
        // (measures, value, Camera Raw's effect in EV)
        let patches = [
            (RAMP_2, 0.058_97f32, 0.230f32),
            (RAMP_2, 0.108_50, 0.380),
            (RAMP_2, 0.199_63, 0.594),
            (RAMP_4, 0.128_22, 0.432),
        ];
        for (m, v, theirs) in patches {
            let ours = (Whites::new(m, 0.0, 0.0, 1.0).at([v; 3], 1.0)[0] / v).log2();
            assert!(
                (ours - theirs).abs() < 0.01,
                "{m:?} {v}: {ours:.3} EV, Camera Raw {theirs}"
            );
        }
    }

    /// The measures follow Exposure as Camera Raw's do.
    #[test]
    fn the_shares_follow_exposure() {
        let m = ordinary();
        let lifted = Measures {
            sensor_white: m.sensor_white + 1.0,
            max: m.max + 1.0,
            whites_p99: m.whites_p99 + 1.0,
            whites_p01: m.whites_p01 + 1.0,
        };
        assert_eq!(
            Whites::new(m, 1.0, 0.0, 1.0),
            Whites::new(lifted, 0.0, 0.0, 1.0)
        );
    }

    /// Their `whites_stretch_toward_twice_the_99th_percentile`.
    #[test]
    fn whites_stretch_toward_twice_the_99th_percentile() {
        let measures = |max: f32, p99: f32| Measures {
            sensor_white: 1.,
            max,
            whites_p99: p99,
            whites_p01: -12.,
        };
        // A specular highlight at the sensor's white does not hold Whites back.
        assert_eq!(measures(1., -3.).whites_top(0.), -2.);
        // Capped at `sensor.clamp(-1, 0) + 1`; Exposure moves it.
        assert_eq!(measures(1., 0.5).whites_top(0.), 1.);
        assert_eq!(measures(1., -3.).whites_top(-1.), -3.);
        // Narrow dynamic range (< 5 stops) lifts the stretch target by 0.2 * (5 - dr).
        let narrow = Measures {
            sensor_white: 0.,
            max: -1.,
            whites_p99: -1.,
            whites_p01: -3.,
        };
        assert!((narrow.whites_top(0.) - 0.6).abs() < 1e-6);
    }

    /// Their `the_white_point_follows_the_rule_measured_on_probes`.
    #[test]
    fn the_white_point_follows_the_rule_measured_on_probes() {
        let white = |sensor: f32, max: f32, exposure: f32| {
            Measures {
                sensor_white: sensor.log2(),
                max: max.log2(),
                whites_p99: -1.,
                whites_p01: -12.,
            }
            .white_point(exposure)
            .exp2()
        };
        // A photo reaching its sensor's white keeps it as the white point.
        assert!((white(4., 4., 0.) - 4.).abs() < 1e-5);
        // A dim photo: twice its maximum.
        assert!((white(4., 1., 0.) - 2.).abs() < 1e-5);
        // Never below 1 while the sensor's white is above it.
        assert!((white(4., 0.25, 0.) - 1.).abs() < 1e-5);
        // Negative Exposure: the sensor's white, expanded by at most a stop.
        assert!((white(1., 1., -1.) - 0.5).abs() < 1e-5);
        assert!((white(1., 1., -2.) - 0.5).abs() < 1e-5);
        // Exposure moves the sensor's white and the photo together.
        assert!((white(2., 2., 1.) - 4.).abs() < 1e-5);
    }

    /// The level Whites stretches toward ignores flat areas (a blown sky), and the
    /// maximum stops at the sensor's white (their
    /// `photo_measures_p99_ignores_flat_clipped_highlights_but_keeps_dark_scenes`).
    #[test]
    fn flat_clipped_areas_do_not_move_the_stretch_level() {
        let (w, h) = (256usize, 160usize);
        let mut scene = vec![[0f32; 3]; w * h];
        for (i, p) in scene.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let v = if y < 20 {
                4.0
            } else {
                0.125 * (1.0 + 0.3 * (((x * 13 + y * 7) % 17) as f32 / 17.0))
            };
            *p = [v; 3];
        }
        let lum: Vec<f32> = scene.iter().map(|p| luminance(*p)).collect();
        let m = Measures::of(&scene, &lum, w, h, 1.0);
        assert!(m.whites_p99 < -2.5, "{m:?}");
        assert_eq!(m.max, 1.0, "at most the sensor's white");
        assert!(m.whites_p01 < -2.7 && m.whites_p01 > -3.0, "{m:?}");
    }
}
