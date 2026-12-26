//! Negative Blacks as Camera Raw 18.7 renders it, from RAWmakase's measured tables.
//!
//! Camera Raw's Blacks below 0 is a black point that follows the photo: the darker the
//! photo's darkest level (its black key), the lower the point. At −100 it ranges from
//! about 3% of white on a photo whose darkest level is 2⁻⁸ to about 40% on one whose
//! darkest level is 2⁻². A fixed black point cannot do both (measured on Camera Raw's
//! ramps, 2026-12-08: 0.14 EV off on the dark ramp, 1.2 EV on the bright one).
//!
//! RAWmakase measured the response on neutral ramps (`blacks.bin`): Camera Raw's default
//! render's output to its Blacks render's output, per black key and Blacks. Its input is
//! the default render's output, which carries Camera Raw's default black (a toe that
//! follows the photo's 0.1th percentile, its dark key: `default_black.bin`). The app has
//! no default black and keeps its own default look, so a pixel's value `v` is placed
//! where Camera Raw's default render would have it, `D(v)`, and takes the gain Camera
//! Raw's Blacks gives there:
//!
//! ```text
//! gain(v) = blacks(D(v)) / D(v)
//! ```
//!
//! per channel in linear ProPhoto, as RAWmakase applies Blacks. Blacks 0 is exactly 1,
//! and so is every value at or above 1 (the tables end at 1, where both curves are 1).
//! On Camera Raw's two black ramps the effect of −50 and −100 lands within 0.13 EV of
//! Camera Raw's (`scene_tone_measure` in the app holds the measurement).
//!
//! Camera Raw's default render also rolls a photo's brightest tones off toward its white
//! before Blacks reads them, so on a photo whose highlights reach its sensor's white the
//! default black alone places bright values too high (0.13 EV off on the bright ramp at
//! −100). [`Blacks::rolled`] places them through Camera Raw's default white curve
//! first (`rm_whites::DefaultWhite`), then the photo's default black in place of the
//! one the white tables carry (RAWmakase's `black_correction`), as Camera Raw does:
//! within 0.04 EV on that ramp. Its gains reach on above 1, where the white curve still
//! rolls values under white.
//!
//! [`Blacks::new`] lays the gain out per photo for the nine slider positions from −1 to
//! 0, over log2 values −16 to 0 in eighth stops ([`layout`]); [`Blacks::at`] is the CPU
//! twin of `rm_blacks` in the app's `shaders/modules.wgsl`, which reads the same
//! samples ([`Blacks::gpu_data`]).
//!
//! FROM RAWMAKASE
//!
//! RAWmakase v0.12.1 (dadf8d0b, MIT), `crates/rawmakase-engine/src/develop/scene_tone/`:
//! `blacks.bin` and `default_black.bin` copied byte for byte (`rm_blacks/`; v0.13.1, v0.14.0 and v0.15.0
//! have the same bytes, and their Source lines are in `rm_scene_tone.source`, written and
//! checked by `scripts/rawmakase-tone-rule.mjs`; a test below pins their FNV-1a 64
//! hashes), and from `global.rs` their layout constants,
//! `bracket`, `bracket_in`, `evaluate`, `blacks_corners` and `default_black`, and the
//! black key and dark key from `measures.rs` and `pipeline/tone.rs` (`photo_measures`:
//! the minimum and the 0.1th percentile of the measured copy's luminance).
//!
//! WHAT CHANGED
//!
//! - Only negative Blacks. Positive Blacks, Whites, the white point and the default
//!   black itself are not rendered: the default black (and, for [`Blacks::rolled`], the
//!   default white curve) only places the input.
//! - Gains applied to the app's scene values instead of RAWmakase's curves applied to
//!   its default render's output.
//! - The keys are measured on the app's 512 px copy at its local tone anchor, in linear
//!   ProPhoto, as for Dehaze (`rm_haze`).

/// Camera Raw's default render's output to its Blacks render's, per black key and
/// Blacks −1 to 1 in eighths, at [`Y_SAMPLES`] log2 outputs, f32 little-endian.
use crate::rm_whites::DefaultWhite;

static BLACKS: &[u8] = include_bytes!("rm_blacks/blacks.bin");
/// Camera Raw's default black (DefaultBlackRender None → Auto) per dark key, at
/// [`Y_SAMPLES`] log2 outputs, f32 little-endian.
static DEFAULT_BLACK: &[u8] = include_bytes!("rm_blacks/default_black.bin");

/// `blacks.bin`'s black keys: log2 of the photo's darkest level.
const BLACK_KEYS: [f32; 11] = [-8., -6.5, -6., -5.5, -5., -4.5, -4., -3.5, -3., -2.5, -2.];
/// `blacks.bin`'s sliders: −1 to 1 in steps of [`SLIDER_STEP`].
const SLIDERS: usize = 17;
const SLIDER_STEP: f32 = 0.125;
/// `default_black.bin`'s dark keys: log2 of the photo's 0.1th percentile, −14 to −7 in
/// half stops; the response stops changing above −7.
const DEFAULT_BLACK_KEYS: [f32; 15] = [
    -14., -13.5, -13., -12.5, -12., -11.5, -11., -10.5, -10., -9.5, -9., -8.5, -8., -7.5, -7.,
];
/// Both tables' samples: log2 values from [`Y_FIRST`] in [`Y_STEP`]s.
const Y_FIRST: f32 = -16.;
const Y_STEP: f32 = 0.125;
const Y_SAMPLES: usize = 129;

/// What [`Blacks::gpu_data`] holds: a row of [`SAMPLES`] gains for each of [`ROWS`]
/// Blacks positions, −1 to 0 in eighths, the last all 1. The shader reads it at
/// The app's shader no longer reads it.
pub mod layout {
    pub const ROWS: usize = 9;
    /// log2 of the first sample's value, the step between samples and the last's: the
    /// tables' own samples to 1, then on to the brightest sensor white the white
    /// tables hold, which [`super::Blacks::rolled`] reaches.
    pub const FIRST: f32 = super::Y_FIRST;
    pub const STEP: f32 = super::Y_STEP;
    pub const LAST: f32 = 6.0;
    pub const SAMPLES: usize = ((LAST - FIRST) / STEP) as usize + 1;
    pub const LEN: usize = ROWS * SAMPLES;
}

fn value(data: &[u8], i: usize) -> f32 {
    f32::from_le_bytes([
        data[4 * i],
        data[4 * i + 1],
        data[4 * i + 2],
        data[4 * i + 3],
    ])
}

/// The two measured positions around `v` in `values`, clamped to them, and the weight
/// of the upper one (RAWmakase's `bracket_in`).
fn bracket_in(values: &[f32], v: f32) -> (usize, f32) {
    let v = v.clamp(values[0], values[values.len() - 1]);
    let i = values
        .windows(2)
        .position(|w| v <= w[1])
        .unwrap_or(values.len() - 2);
    (i, (v - values[i]) / (values[i + 1] - values[i]))
}

/// A curve sampled at log2 inputs [`Y_FIRST`], [`Y_FIRST`] + [`Y_STEP`], …: linear
/// below the first sample, constant above the last (RAWmakase's `evaluate`).
fn evaluate(at: impl Fn(usize) -> f32, x: f32) -> f32 {
    let low = Y_FIRST.exp2();
    if x <= low {
        return x * at(0) / low;
    }
    let f = (x.log2() - Y_FIRST) / Y_STEP;
    if f >= (Y_SAMPLES - 1) as f32 {
        return at(Y_SAMPLES - 1);
    }
    let i = f as usize;
    let t = f - i as f32;
    at(i) * (1. - t) + at(i + 1) * t
}

/// Camera Raw's default black at dark key `key`, at `x` (RAWmakase's `default_black`).
fn default_black(key: f32, x: f32) -> f32 {
    let (b, t) = bracket_in(&DEFAULT_BLACK_KEYS, key);
    let row = |b: usize| move |k: usize| value(DEFAULT_BLACK, b * Y_SAMPLES + k);
    evaluate(row(b), x) * (1. - t) + evaluate(row(b + 1), x) * t
}

/// Camera Raw's Blacks render's output at black key `key` and slider row `slider`
/// (−1 + `slider` eighths), for the default render's output `x`.
fn blacks(key: f32, slider: usize, x: f32) -> f32 {
    let (b, t) = bracket_in(&BLACK_KEYS, key);
    let row = |b: usize| move |k: usize| value(BLACKS, (b * SLIDERS + slider) * Y_SAMPLES + k);
    evaluate(row(b), x) * (1. - t) + evaluate(row(b + 1), x) * t
}

/// The output without a default black that the None → Auto transfer `calibration` (at
/// [`Y_SAMPLES`] log2 outputs) maps to `y` (RAWmakase's `without_black`).
fn without_black(calibration: &[f32], y: f32) -> f32 {
    if y < calibration[0] {
        return y / calibration[0].max(1e-12) * Y_FIRST.exp2();
    }
    let j = calibration
        .partition_point(|v| *v < y)
        .clamp(1, Y_SAMPLES - 1);
    let t =
        ((y - calibration[j - 1]) / (calibration[j] - calibration[j - 1]).max(1e-12)).clamp(0., 1.);
    (Y_FIRST + (j as f32 - 1. + t) * Y_STEP).exp2()
}

/// RAWmakase's scene luminance: linear ProPhoto's Y.
pub use crate::rm_haze::luminance;

/// What Blacks follows in a photo, measured on its copy at Exposure 0: log2 of its
/// darkest level (the black key) and of its 0.1th percentile (the dark key).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keys {
    pub black: f32,
    pub dark: f32,
}

impl Keys {
    /// The keys of a copy's pixels, linear ProPhoto at Exposure 0 (RAWmakase's
    /// `photo_measures`: `min` and `dark`, floored at 2⁻²⁰).
    pub fn of(scene: &[[f32; 3]]) -> Self {
        let mut lum: Vec<f32> = scene.iter().map(|p| luminance(*p)).collect();
        if lum.is_empty() {
            return Self {
                black: -12.,
                dark: -12.,
            };
        }
        let min = lum.iter().copied().fold(f32::INFINITY, f32::min);
        let k = (lum.len() - 1) / 1000;
        let dark = *lum.select_nth_unstable_by(k, f32::total_cmp).1;
        let floor = 2f32.powi(-20);
        Self {
            black: min.max(floor).log2(),
            dark: dark.max(floor).log2(),
        }
    }
}

/// A photo's negative Blacks: its gains, per slider row and sample.
#[derive(Debug, Clone, PartialEq)]
pub struct Blacks {
    gains: Vec<f32>,
    /// Laid out through Camera Raw's default white curve ([`Self::rolled`]): values
    /// at and above 1 take their gain too.
    rolled: bool,
}

impl Blacks {
    /// The gains of a photo with `keys` (at Exposure 0) rendered at `exposure` stops:
    /// the keys follow Exposure, as Camera Raw's do.
    pub fn new(keys: Keys, exposure: f32) -> Self {
        let black = keys.black + exposure;
        let dark = keys.dark + exposure;
        let mut gains = Vec::with_capacity(layout::LEN);
        for row in 0..layout::ROWS {
            // The last row is Blacks 0: exactly the identity; values at and above 1
            // keep theirs (`gain`), so their samples are 1 too.
            let slider = row;
            for k in 0..layout::SAMPLES {
                if row == layout::ROWS - 1 || k >= Y_SAMPLES {
                    gains.push(1.0);
                    continue;
                }
                let y = (Y_FIRST + k as f32 * Y_STEP).exp2();
                let placed = default_black(dark, y).max(1e-12);
                gains.push(blacks(black, slider, placed) / placed);
            }
        }
        Self {
            gains,
            rolled: false,
        }
    }

    /// The gains for edits made since the white roll rule: a value is placed where
    /// Camera Raw's default render puts it, its default white curve (`white`, which
    /// rolls bright values off toward white) and then the photo's default black in
    /// place of the one its calibration carries (RAWmakase's `black_correction`), so
    /// Blacks reads what Camera Raw's Blacks reads, values above 1 included. `offset`
    /// is how far the app's values sit below Camera Raw's ([`DefaultWhite`]).
    pub fn rolled(keys: Keys, exposure: f32, offset: f32, white: &DefaultWhite) -> Self {
        let e = exposure + offset;
        let (black, dark) = (keys.black + e, keys.dark + e);
        let calibration: Vec<f32> = (0..Y_SAMPLES)
            .map(|k| {
                default_black(
                    white.calibration_key(),
                    (Y_FIRST + k as f32 * Y_STEP).exp2(),
                )
            })
            .collect();
        let placed = |x: f32| {
            let y = white.at(x);
            let input = without_black(&calibration, y);
            let before = evaluate(|k| calibration[k], input);
            let after = default_black(dark, input);
            (y + (after - before)).max(1e-12)
        };
        let mut gains = Vec::with_capacity(layout::LEN);
        for row in 0..layout::ROWS {
            for k in 0..layout::SAMPLES {
                if row == layout::ROWS - 1 {
                    gains.push(1.0);
                    continue;
                }
                let d = placed((layout::FIRST + k as f32 * layout::STEP).exp2());
                gains.push(if d < 1.0 {
                    blacks(black, row, d) / d
                } else {
                    1.0
                });
            }
        }
        Self {
            gains,
            rolled: true,
        }
    }

    /// The gain at Blacks `s` (−1 to 0) for a channel value `v`: the first sample's
    /// below it, the last's above it, linear between samples in log2 and between rows;
    /// 1 at and above 1 unless [`Self::rolled`].
    pub fn gain(&self, s: f32, v: f32) -> f32 {
        let fs = ((s + 1.0) / SLIDER_STEP).clamp(0.0, (layout::ROWS - 1) as f32);
        let r = (fs as usize).min(layout::ROWS - 2);
        let ts = fs - r as f32;
        let fy = ((v.max(1e-30).log2() - layout::FIRST) / layout::STEP)
            .clamp(0.0, (layout::SAMPLES - 1) as f32);
        let k = (fy as usize).min(layout::SAMPLES - 2);
        let ty = fy - k as f32;
        let at = |row: usize| {
            let g = &self.gains[row * layout::SAMPLES..];
            g[k] * (1.0 - ty) + g[k + 1] * ty
        };
        let g = at(r) * (1.0 - ts) + at(r + 1) * ts;
        if v >= 1.0 && !self.rolled { 1.0 } else { g }
    }

    /// Blacks `s` (−1 to 0) on `p`, linear ProPhoto, channel by channel.
    pub fn at(&self, p: [f32; 3], s: f32) -> [f32; 3] {
        p.map(|v| v * self.gain(s, v))
    }

    /// The gains as the shader reads them ([`layout`]).
    pub fn gpu_data(&self) -> &[f32] {
        &self.gains
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables are RAWmakase's, byte for byte: their FNV-1a 64 hashes
    /// (SHA-256 947e6b1d… and db2f7ef0… for a check by hand; `rm_scene_tone.source`
    /// names them in full, and the script's test compares the files with RAWmakase's).
    #[test]
    fn the_tables_are_rawmakases() {
        let fnv = |data: &[u8]| {
            data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
            })
        };
        assert_eq!(fnv(BLACKS), 0xb375_3501_6689_daa4);
        assert_eq!(fnv(DEFAULT_BLACK), 0x07a8_2ab5_73e1_c1b2);
        assert_eq!(BLACKS.len(), 4 * BLACK_KEYS.len() * SLIDERS * Y_SAMPLES);
        assert_eq!(
            DEFAULT_BLACK.len(),
            4 * DEFAULT_BLACK_KEYS.len() * Y_SAMPLES
        );
    }

    fn keys(black: f32, dark: f32) -> Keys {
        Keys { black, dark }
    }

    #[test]
    fn blacks_zero_and_values_at_white_are_untouched() {
        let b = Blacks::new(keys(-6.0, -9.0), 0.0);
        for v in [1e-6, 0.001, 0.01, 0.2, 0.99, 1.0, 3.0] {
            assert_eq!(b.gain(0.0, v), 1.0, "{v}");
        }
        for s in [-1.0, -0.5, -0.1] {
            assert_eq!(b.gain(s, 1.0), 1.0);
            assert_eq!(b.gain(s, 4.0), 1.0);
            // Just below 1 it meets 1: no step at white.
            assert!((b.gain(s, 0.999) - 1.0).abs() < 0.01, "{s}");
        }
    }

    /// More negative is darker, and darker values lose more.
    #[test]
    fn blacks_pull_down_more_with_the_slider_and_in_the_shadows() {
        let b = Blacks::new(keys(-6.0, -9.0), 0.0);
        for v in [0.06f32, 0.1, 0.2] {
            let g: Vec<f32> = [-0.25, -0.5, -1.0].iter().map(|&s| b.gain(s, v)).collect();
            assert!(g[0] < 1.0 && g[1] < g[0] && g[2] < g[1], "{v}: {g:?}");
        }
        assert!(b.gain(-0.5, 0.02) < b.gain(-0.5, 0.2));
    }

    /// A photo with brighter darkest tones gets a higher black point: Camera Raw's
    /// −100 clears far more of a flat, bright photo.
    #[test]
    fn the_black_point_follows_the_photos_darkest_level() {
        let dark = Blacks::new(keys(-8.0, -8.0), 0.0);
        let flat = Blacks::new(keys(-4.0, -4.0), 0.0);
        assert!(flat.gain(-1.0, 0.1) < dark.gain(-1.0, 0.1));
        // And the keys follow Exposure.
        assert_eq!(
            Blacks::new(keys(-5.0, -8.0), 1.0),
            Blacks::new(keys(-4.0, -7.0), 0.0)
        );
    }

    /// Camera Raw's black ramps (RAWmakase's `scene-probes.json`, `black-8` and
    /// `black-4`): patch values and Camera Raw 18.7's scene output at Blacks 0 and −100,
    /// a few patches each. The effect, log2(−100 / 0), within 0.25 EV of Camera Raw's
    /// on each (the means over all patches are in the app's `scene_tone_measure`).
    #[test]
    fn minus_one_hundred_follows_camera_raws_ramps() {
        // (key, value, Camera Raw at 0, at −100)
        let patches: [(f32, f32, f32, f32); 6] = [
            (-8.0, 0.04574, 0.04215, 0.00704),
            (-8.0, 0.08416, 0.08051, 0.03979),
            (-8.0, 0.15485, 0.15127, 0.10798),
            (-4.0, 0.22098, 0.21732, 0.04190),
            (-4.0, 0.29974, 0.29194, 0.11070),
            (-4.0, 0.40657, 0.38035, 0.20669),
        ];
        for (key, v, cr0, cr) in patches {
            let b = Blacks::new(keys(key, key), 0.0);
            let ours = b.gain(-1.0, v).log2();
            let theirs = (cr / cr0).log2();
            assert!(
                (ours - theirs).abs() < 0.25,
                "key {key}, {v}: {ours:.3} EV, Camera Raw {theirs:.3}"
            );
        }
    }

    /// Camera Raw's default white curve for a photo whose maximum is its sensor's
    /// white at 4 (the bright black ramp).
    fn bright_ramp_white() -> DefaultWhite {
        use crate::rm_whites::Measures;
        let m = Measures {
            sensor_white: 2.0,
            max: 2.0,
            whites_p99: 1.0,
            whites_p01: -4.0,
        };
        DefaultWhite::new(m, 0.0, 0.0)
    }

    /// Through Camera Raw's default white curve, Blacks 0 is still exactly the
    /// identity, and values above 1, which Camera Raw rolls off below white before its
    /// Blacks reads them, take a gain too; the blacks rule leaves them.
    #[test]
    fn rolled_blacks_reach_above_one() {
        let keys = keys(-4.0, -4.0);
        let rolled = Blacks::rolled(keys, 0.0, 0.0, &bright_ramp_white());
        for v in [1e-4, 0.01, 0.3, 1.0, 2.0, 3.5] {
            assert_eq!(rolled.gain(0.0, v), 1.0, "{v}");
        }
        assert!(rolled.gain(-1.0, 1.5) < 0.95, "{}", rolled.gain(-1.0, 1.5));
        assert_eq!(Blacks::new(keys, 0.0).gain(-1.0, 1.5), 1.0);
        // More negative is darker there too.
        assert!(rolled.gain(-1.0, 1.5) < rolled.gain(-0.5, 1.5));
    }

    /// On the bright black ramp's brightest patches Camera Raw's default render has
    /// rolled them off toward white, so its Blacks −100 takes them further down than
    /// the default black alone says: the rolled gains are darker there.
    #[test]
    fn the_white_roll_darkens_the_bright_ramps_bright_patches_more() {
        let keys = keys(-4.0, -4.0);
        let rolled = Blacks::rolled(keys, 0.0, 0.0, &bright_ramp_white());
        let plain = Blacks::new(keys, 0.0);
        for v in [0.3f32, 0.5, 0.8] {
            assert!(rolled.gain(-1.0, v) < plain.gain(-1.0, v), "{v}");
        }
    }

    #[test]
    fn the_keys_are_the_minimum_and_the_tenth_of_a_percent() {
        let mut scene = vec![[0.25f32; 3]; 4000];
        scene[7] = [2f32.powi(-9); 3];
        for p in scene.iter_mut().take(4) {
            *p = [2f32.powi(-7); 3];
        }
        scene[3000] = [0.0; 3];
        let k = Keys::of(&scene);
        assert_eq!(k.black, -20.0, "floored");
        assert!((k.dark - -7.0).abs() < 1e-3, "{k:?}");
    }
}
