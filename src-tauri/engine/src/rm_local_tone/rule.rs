//! The global rule of Shadows and Highlights: Camera Raw's gain for a base level is a
//! function of where that level sits in the photo's histogram of base levels and of
//! how textured the photo is there, read by small networks fitted to Camera Raw 18.7
//! (RAWmakase's measurements on flat-patch mosaics and linear-profile photos).
//!
//! RAWmakase v0.12.0 (0170c9c9; the same as at v0.11.0, 9f6a5033),
//! `crates/rawmakase-engine/src/develop/local_tone_rule.rs`
//! as written there (global rule a18f09cd and its refits through f317e3ba; `G_pix(l)`
//! and the local Laplacian base c57b4d1f; Pair interaction 79738a3f), with `Curve`
//! and `Curve::eval` from `local_tone.rs`. Left out: the developer's rule dump.
//!
//! Positive Shadows and negative Highlights are the mean of four networks
//! (`data_first.rs`, or v0.11.0's `data_first_v0_11.rs` for the edits that keep it:
//! [`Fit`]); negative Shadows and positive Highlights of a second four
//! (`data_ext.rs`), which also read the level and the photo's top, median and mean.
//! Each is evaluated once per photo at [`LEVELS`] base levels, which gives a [`Curve`]
//! the per-pixel code and the GPU read alike. With both sliders set, each curve is
//! blended toward a uniform gain at its extreme ([`Pair`], `data_pair.rs`).

use super::data_ext as ext;
use super::data_first::{FEATURES, HIDDEN, MEMBERS};
use super::data_pair as pair;
use super::map::blur;

/// Levels at which the curves sample the rule.
pub const LEVELS: usize = 48;

/// A gain curve over log2 levels: [`LEVELS`] samples spread evenly over `lo..hi`,
/// held at its ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub lo: f32,
    pub hi: f32,
    pub table: [f32; LEVELS],
}

impl Curve {
    pub fn eval(&self, base: f32) -> f32 {
        let f = ((base - self.lo) / (self.hi - self.lo) * LEVELS as f32 - 0.5)
            .clamp(0., (LEVELS - 1) as f32);
        let i = (f as usize).min(LEVELS - 2);
        self.table[i] + (self.table[i + 1] - self.table[i]) * (f - i as f32)
    }
}

/// Which fit of the first ensemble (positive Shadows, negative Highlights) a photo
/// reads. RAWmakase refits it on new measurements; an edit keeps the fit it was made
/// with, so it looks the same after the refit as before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fit {
    /// RAWmakase v0.11.0's (`data_first_v0_11.rs`): Shadows and Highlights as first
    /// ported.
    V0_11,
    /// RAWmakase v0.12.0's (`data_first.rs`, 01ba9a5d): refitted on synthetic scenes
    /// without a flat clipped maximum and with a camera's white balance, which ends
    /// Highlights −100 darkening bright and clipped skies 0.2–0.7 EV more than
    /// Camera Raw.
    Skies,
}

impl Fit {
    /// The fit of a new edit.
    pub const LATEST: Fit = Fit::Skies;

    fn first(self) -> &'static First {
        /// One data file's first ensemble. Both files have the shapes of
        /// `data_first.rs`: a different shape does not compile.
        macro_rules! first {
            ($m:ident) => {
                First {
                    mu: &super::$m::MU,
                    sd: &super::$m::SD,
                    base: Networks {
                        w1: &super::$m::W1,
                        b1: &super::$m::B1,
                        w2: &super::$m::W2,
                        b2: &super::$m::B2,
                        w3: &super::$m::W3,
                        b3: &super::$m::B3,
                    },
                    pix: Networks {
                        w1: &super::$m::PW1,
                        b1: &super::$m::PB1,
                        w2: &super::$m::PW2,
                        b2: &super::$m::PB2,
                        w3: &super::$m::PW3,
                        b3: &super::$m::PB3,
                    },
                }
            };
        }
        static V0_11: First = first!(data_first_v0_11);
        static SKIES: First = first!(data_first);
        match self {
            Fit::V0_11 => &V0_11,
            Fit::Skies => &SKIES,
        }
    }
}

/// The first ensemble of one fit: its inputs' means and deviations, and the networks
/// of the base level (`G_base`) and of the pixel's own level (`G_pix`).
struct First {
    mu: &'static [f32; FEATURES],
    sd: &'static [f32; FEATURES],
    base: Networks,
    pix: Networks,
}

/// Four networks of two hidden layers: their weights and biases, layer by layer.
struct Networks {
    w1: &'static [[[f32; FEATURES]; HIDDEN]; MEMBERS],
    b1: &'static [[f32; HIDDEN]; MEMBERS],
    w2: &'static [[[f32; HIDDEN]; HIDDEN]; MEMBERS],
    b2: &'static [[f32; HIDDEN]; MEMBERS],
    w3: &'static [[[f32; HIDDEN]; 2]; MEMBERS],
    b3: &'static [[f32; 2]; MEMBERS],
}

impl Networks {
    /// The mean of their two outputs for the standardised inputs `z`.
    fn mean(&self, z: &[f32; FEATURES]) -> [f32; 2] {
        ensemble(z, self.w1, self.b1, self.w2, self.b2, self.w3, self.b3)
    }
}

/// Number of histogram-relative features produced by [`RuleStats::features`].
const HIST_FEATURES: usize = 28;

/// The controls the rule has a curve for, in the order of [`RuleStats`]' gains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleCurve {
    /// Shadows +100.
    ShadowsUp,
    /// Highlights −100.
    HighlightsDown,
    /// Shadows −100.
    ShadowsDown,
    /// Highlights +100.
    HighlightsUp,
}

impl RuleCurve {
    pub const ALL: [Self; 4] = [
        Self::ShadowsUp,
        Self::HighlightsDown,
        Self::ShadowsDown,
        Self::HighlightsUp,
    ];
    /// Its place in [`Self::ALL`], which orders every table of the four curves.
    fn index(self) -> usize {
        self as usize
    }
    /// Whether the curve is one of Shadows' (else of Highlights').
    fn shadows(self) -> bool {
        matches!(self, Self::ShadowsUp | Self::ShadowsDown)
    }
}

/// Radius (map pixels) of the mean whose residual measures texture.
const TEXTURE_RADIUS: usize = 2;
/// How far below the top (stops) texture is measured for `tex_top`.
const TOP_BAND: f32 = 2.;
/// Texture beyond this (log2 RMS) counts no further: the inputs are clamped rather
/// than extrapolated.
const TEX_CLAMP: f32 = 0.6;
const TEX_TOP_CLAMP: f32 = 0.05;
/// Per-level texture: the median absolute fine (radius [`TEXTURE_RADIUS`]) and coarse
/// ([`COARSE_RADIUS`]) residual of the pixels whose base lies within [`LEVEL_WINDOW`] of
/// the level, clamped at [`TEX_AT_CLAMP`]. Levels with fewer than [`LEVEL_MIN`] pixels
/// take the photo's median.
const COARSE_RADIUS: usize = 12;
const LEVEL_WINDOW: f32 = 0.5;
const TEX_AT_CLAMP: f32 = 1.0;
const LEVEL_MIN: usize = 50;
/// How far under the 10th percentile (stops) the bottom the second ensemble reads may
/// sit: a tiny black area or a black border cannot set it.
const BOTTOM_GAP: f32 = 3.5;
/// The histogram's levels are the log map's under a box blur of this radius in map
/// pixels: Camera Raw counts a region in its curve from about 1.5% of the frame's
/// width, whatever the frame's size.
const STAT_BLUR: usize = 4;

/// Histogram statistics of a photo's base levels (its reduced copy).
pub(crate) struct RuleStats {
    /// The base levels in order: the per-level texture and the pair model read them.
    sorted: Vec<f32>,
    /// The levels the histogram is read from, in order: the log map under a box blur
    /// of radius [`STAT_BLUR`].
    levels: Vec<f32>,
    top: f32,
    bot: f32,
    mean: f32,
    /// Log2 of the linear-light mean of the blurred levels.
    lin_mean: f32,
    q01: f32,
    q10: f32,
    q25: f32,
    q50: f32,
    q75: f32,
    q90: f32,
    q99: f32,
    /// Fraction of the map within one and two stops of the top.
    m_top1: f32,
    m_top2: f32,
    tex: f32,
    tex_top: f32,
    /// Absolute fine and coarse residuals of every map pixel, in order of its base level.
    fine_by_level: Vec<f32>,
    coarse_by_level: Vec<f32>,
    fine_median: f32,
    coarse_median: f32,
    /// The curves' extent and the ensembles' gains at [`LEVELS`] levels across it, in
    /// [`RuleCurve::ALL`]'s order.
    lo: f32,
    hi: f32,
    gains: [[f32; 4]; LEVELS],
    /// Pixel-level contrast curves (`G_pix(l)`) sampled over `[pix_lo, pix_hi]` =
    /// `[bot, top]`, in [`RuleCurve::ALL`]'s order.
    pix_lo: f32,
    pix_hi: f32,
    pix_gains: [[f32; 4]; LEVELS],
    /// Whether this photo is a rendered file (a JPEG, PNG or TIFF), which trims the
    /// deep-shadow toe of Shadows +100 and the near-white lift of Highlights +100.
    rendered: bool,
    /// Exposure (EV) already in the levels, to anchor those trims to the file's levels.
    exposure: f32,
    /// The first ensemble's fit.
    first: &'static First,
}

impl RuleStats {
    /// Statistics from the map's log2 luminance and base level, `w` × `h`.
    pub(crate) fn new_for(
        logs: &[f32],
        base: &[f32],
        w: usize,
        h: usize,
        rendered: bool,
        exposure: f32,
        fit: Fit,
    ) -> Self {
        let mut order: Vec<u32> = (0..base.len() as u32).collect();
        // Rayon's sorts: the same order as theirs (a stable sort, and equal levels are
        // the same bits), on every thread.
        {
            use rayon::slice::ParallelSliceMut;
            order.par_sort_by(|&a, &b| base[a as usize].total_cmp(&base[b as usize]));
        }
        let sorted: Vec<f32> = order.iter().map(|&i| base[i as usize]).collect();
        let n = sorted.len();
        let mut levels = blur(logs, w, h, STAT_BLUR);
        rayon::slice::ParallelSliceMut::par_sort_by(&mut levels[..], f32::total_cmp);
        let q = |p: f32| levels[((p * (n - 1) as f32) as usize).min(n - 1)];
        let mean = (levels.iter().map(|v| *v as f64).sum::<f64>() / n as f64) as f32;
        let lin_mean =
            (levels.iter().map(|v| f64::from(*v).exp2()).sum::<f64>() / n as f64).log2() as f32;
        // The maximum, not a percentile: a bright object sets the top, and the mass
        // features then see it as a small mass.
        let stat_top = levels[n - 1];
        // The band the top's texture is read in is the base's.
        let top = sorted[n - 1];
        let smooth = blur(logs, w, h, TEXTURE_RADIUS);
        let (mut sum, mut sum_top, mut count_top) = (0f64, 0f64, 0usize);
        for ((l, s), b) in logs.iter().zip(&smooth).zip(base) {
            let d = f64::from(l - s) * f64::from(l - s);
            sum += d;
            if *b > top - TOP_BAND {
                sum_top += d;
                count_top += 1;
            }
        }
        let tex = (sum / n as f64).sqrt() as f32;
        let tex_top = if count_top > 0 {
            (sum_top / count_top as f64).sqrt() as f32
        } else {
            tex
        };
        let coarse = blur(logs, w, h, COARSE_RADIUS);
        let fine_by_level: Vec<f32> = order
            .iter()
            .map(|&i| (logs[i as usize] - smooth[i as usize]).abs())
            .collect();
        let coarse_by_level: Vec<f32> = order
            .iter()
            .map(|&i| (logs[i as usize] - coarse[i as usize]).abs())
            .collect();
        let fine_median = median(&fine_by_level);
        let coarse_median = median(&coarse_by_level);
        let (base_lo, base_hi) = (sorted[0], top);
        let top = stat_top;
        let mut stats = Self {
            top,
            bot: q(0.001),
            mean,
            lin_mean,
            q01: q(0.01),
            q10: q(0.1),
            q25: q(0.25),
            q50: q(0.5),
            q75: q(0.75),
            q90: q(0.9),
            q99: q(0.99),
            m_top1: 1. - levels.partition_point(|v| *v <= top - 1.) as f32 / n as f32,
            m_top2: 1. - levels.partition_point(|v| *v <= top - 2.) as f32 / n as f32,
            tex,
            tex_top,
            sorted,
            levels,
            fine_by_level,
            coarse_by_level,
            fine_median,
            coarse_median,
            lo: 0.,
            hi: 0.,
            gains: [[0.; 4]; LEVELS],
            pix_lo: 0.,
            pix_hi: 0.,
            pix_gains: [[0.; 4]; LEVELS],
            rendered,
            exposure,
            first: fit.first(),
        };
        // The curves span the base levels too: a small region's level lies outside the
        // blurred histogram's ends, and the rule was fitted at such levels as they are.
        stats.lo = stats.bot.min(base_lo) - 1.;
        stats.hi = stats.top.max(base_hi) + 1.;
        stats.pix_lo = stats.bot;
        stats.pix_hi = stats.top.max(stats.bot + 1e-3);
        // Each level's gains read the statistics alone, so the levels are evaluated
        // in parallel (theirs runs them in turn; the values are the same).
        let step = (stats.hi - stats.lo) / LEVELS as f32;
        let pix_step = (stats.pix_hi - stats.pix_lo) / LEVELS as f32;
        let (gains, pix_gains) = {
            use rayon::prelude::*;
            let s = &stats;
            rayon::join(
                || {
                    (0..LEVELS)
                        .into_par_iter()
                        .map(|i| s.gain(s.lo + (i as f32 + 0.5) * step))
                        .collect::<Vec<_>>()
                },
                || {
                    (0..LEVELS)
                        .into_par_iter()
                        .map(|i| s.gain_pix(s.pix_lo + (i as f32 + 0.5) * pix_step))
                        .collect::<Vec<_>>()
                },
            )
        };
        stats.gains = std::array::from_fn(|i| gains[i]);
        stats.pix_gains = std::array::from_fn(|i| pix_gains[i]);
        stats
    }

    /// Fine and coarse texture of the pixels within [`LEVEL_WINDOW`] of base level `x`.
    fn texture_at(&self, x: f32) -> (f32, f32) {
        let lo = self.sorted.partition_point(|v| *v < x - LEVEL_WINDOW);
        let hi = self.sorted.partition_point(|v| *v <= x + LEVEL_WINDOW);
        if hi - lo < LEVEL_MIN {
            return (
                self.fine_median.min(TEX_AT_CLAMP),
                self.coarse_median.min(TEX_AT_CLAMP),
            );
        }
        (
            median(&self.fine_by_level[lo..hi]).min(TEX_AT_CLAMP),
            median(&self.coarse_by_level[lo..hi]).min(TEX_AT_CLAMP),
        )
    }

    /// Fraction of the histogram's levels at or below `x`.
    fn cdf(&self, x: f32) -> f32 {
        self.levels.partition_point(|v| *v <= x) as f32 / self.levels.len() as f32
    }

    /// The descriptors of base level `x`, with the histogram's bottom at `bot`
    /// (`scene-tone-rule.py`'s `FEAT`, in order).
    fn features(&self, x: f32, bot: f32) -> [f32; HIST_FEATURES] {
        let m = |lo: f32, hi: f32| self.cdf(x + hi) - self.cdf(x + lo);
        let (fine, coarse) = self.texture_at(x);
        [
            self.top - x,
            x - bot,
            self.mean - x,
            self.q50 - x,
            self.q75 - x,
            self.q90 - x,
            self.q25 - x,
            self.q10 - x,
            self.cdf(x),
            self.top - bot,
            m(0., 1.),
            m(1., 2.),
            m(2., 3.),
            m(3., 5.),
            m(-1., 0.),
            m(-2., -1.),
            m(-3., -2.),
            m(-5., -3.),
            self.tex.min(TEX_CLAMP),
            self.tex_top.min(TEX_TOP_CLAMP) / TEX_TOP_CLAMP,
            fine,
            coarse,
            // How sparse the top is: a small bright spot sets the maximum.
            self.m_top1,
            self.m_top2,
            self.lin_mean - x,
            self.q99 - x,
            x - self.q01,
            self.lin_mean - self.mean,
        ]
    }

    /// Standardised exposure-invariant inputs of the first ensemble.
    fn features_first_z(&self, x: f32) -> [f32; FEATURES] {
        let f = self.features(x, self.bot);
        let first = self.first;
        std::array::from_fn(|i| (f[i] - first.mu[i]) / first.sd[i])
    }

    /// Standardised inputs of the second ensemble (`[28 hist, top, q50, mean, x]`),
    /// with the bottom held within [`BOTTOM_GAP`] of the 10th percentile.
    fn features_ext_z(&self, x: f32) -> [f32; ext::FEATURES] {
        let floor = self.bot.max(self.q10 - BOTTOM_GAP);
        let (x, f) = if floor > self.bot {
            let x = x.max(floor);
            (x, self.features(x, floor))
        } else {
            (x, self.features(x, self.bot))
        };
        let absolute = [self.top, self.q50, self.mean, x];
        std::array::from_fn(|i| {
            let v = if i < HIST_FEATURES {
                f[i]
            } else {
                absolute[i - HIST_FEATURES]
            };
            (v - ext::MU[i]) / ext::SD[i]
        })
    }

    /// Log2 gain at base level `x`, in [`RuleCurve::ALL`]'s order (each ensemble's mean).
    fn gain(&self, x: f32) -> [f32; 4] {
        let z = self.features_first_z(x);
        let [up, down] = self.first.base.mean(&z);
        let z_ext = self.features_ext_z(x);
        let [shadows_down, highlights_up] = ensemble(
            &z_ext,
            &ext::W1,
            &ext::B1,
            &ext::W2,
            &ext::B2,
            &ext::W3,
            &ext::B3,
        );
        [up, down, shadows_down, highlights_up]
    }

    /// Pixel-level contrast gain `G_pix(l)` at log2 luminance `x`, in [`RuleCurve::ALL`]'s order.
    fn gain_pix(&self, x: f32) -> [f32; 4] {
        let z = self.features_first_z(x);
        let [up, down] = self.first.pix.mean(&z);
        let z_ext = self.features_ext_z(x);
        let [shadows_down, highlights_up] = ensemble(
            &z_ext,
            &ext::PW1,
            &ext::PB1,
            &ext::PW2,
            &ext::PB2,
            &ext::PW3,
            &ext::PB3,
        );
        [up, down, shadows_down, highlights_up]
    }

    /// The curve of one control at full strength over the photo's base levels: from a
    /// stop below the bottom to a stop above the top, held outside.
    pub(crate) fn curve(&self, kind: RuleCurve) -> Curve {
        let (lo, hi) = (self.lo, self.hi);
        let step = (hi - lo) / LEVELS as f32;
        let k = kind.index();
        let mut table: [f32; LEVELS] = std::array::from_fn(|i| self.gains[i][k]);
        if self.rendered {
            for (i, g) in table.iter_mut().enumerate() {
                let x_pre = lo + (i as f32 + 0.5) * step - self.exposure;
                match kind {
                    // Rendered files have no default black toe, so Shadows +100 does not
                    // need the extra deep-shadow lift fitted to compensate for it.
                    RuleCurve::ShadowsUp => {
                        let u = ((x_pre - (-11.0)) / (-7.0 - (-11.0))).clamp(0., 1.);
                        let w = 0.65 + 0.35 * (u * u * (3. - 2. * u));
                        *g *= w;
                    }
                    // Rendered files have no highlight shoulder, so Highlights +100 trims
                    // the extra near-white lift fitted against one.
                    RuleCurve::HighlightsUp => {
                        let u = ((x_pre - (-2.5)) / (0.0 - (-2.5))).clamp(0., 1.);
                        let w = 1.0 - 0.20 * (u * u * (3. - 2. * u));
                        *g *= w;
                    }
                    RuleCurve::HighlightsDown | RuleCurve::ShadowsDown => {}
                }
            }
        }
        monotone(&mut table, step);
        Curve { lo, hi, table }
    }

    /// Pixel-level contrast curve (`G_pix(l)`) of one control at full strength over
    /// `[bot, top]`, held flat outside, projected so both `l + G_pix(l)` and
    /// `l + G_base(l) + G_pix(l)` stay nondecreasing.
    pub(crate) fn curve_pix(&self, kind: RuleCurve, base: &Curve) -> Curve {
        let k = kind.index();
        let (lo, hi) = (self.pix_lo, self.pix_hi);
        let step = (hi - lo) / LEVELS as f32;
        let mut table: [f32; LEVELS] = std::array::from_fn(|i| self.pix_gains[i][k]);
        let mut pos = [0f32; LEVELS];
        let mut prev_base = base.eval(lo + 0.5 * step);
        for i in 1..LEVELS {
            let cur_base = base.eval(lo + (i as f32 + 0.5) * step);
            let delta = step.min(step + (cur_base - prev_base)).max(0.);
            pos[i] = pos[i - 1] + delta;
            prev_base = cur_base;
        }
        monotone_pos(&mut table, &pos);
        Curve { lo, hi, table }
    }

    /// How Shadows and Highlights act together on this photo, from its four unit
    /// curves `units` ([`RuleCurve::ALL`]'s order).
    pub(crate) fn pair(&self, units: [&Curve; 4]) -> Pair {
        let n = self.sorted.len();
        let level = |q: f32| self.sorted[((n - 1) as f32 * q) as usize];
        let (low, high) = (level(PAIR_LOW), level(PAIR_HIGH));
        let extremes: [f32; 4] = std::array::from_fn(|k| {
            units[k].eval(if RuleCurve::ALL[k].shadows() {
                low
            } else {
                high
            })
        });
        // How much of the photo each curve reaches: the mean over the map of its gain
        // as a fraction of the extreme's.
        let reach: [f32; 4] = std::array::from_fn(|k| {
            if extremes[k] == 0. {
                return 0.;
            }
            let sum: f64 = self
                .sorted
                .iter()
                .map(|b| f64::from((units[k].eval(*b) / extremes[k]).clamp(0., 1.)))
                .sum();
            (sum / n as f64) as f32
        });
        let mut fractions = [[0f32; 2]; 4];
        let mut shifts = [0f32; 4];
        for c in 0..4 {
            let [s, h] = Pair::KINDS[c].map(RuleCurve::index);
            let size = |k: usize| extremes[k].abs();
            let x = [
                reach[s],
                reach[h],
                size(s),
                size(h),
                1. / size(s).max(PAIR_EXTREME_MIN),
                1. / size(h).max(PAIR_EXTREME_MIN),
                self.top,
                self.q50,
                self.mean,
                self.bot,
                self.top - self.q50,
                self.q50 - self.bot,
                self.q90 - self.q10,
                self.lin_mean - self.mean,
            ];
            let eval = |row: usize| {
                let w = &pair::BETA[c][row];
                x.iter()
                    .zip(&pair::MU[c])
                    .zip(&pair::SD[c])
                    .zip(&w[1..])
                    .fold(w[0], |sum, (((&v, &mu), &sd), &w)| {
                        let z = ((v - mu) / sd).clamp(-PAIR_Z_CLAMP, PAIR_Z_CLAMP);
                        sum + w * z
                    })
            };
            fractions[c] = [eval(0).clamp(0., 1.), eval(1).clamp(0., 1.)];
            shifts[c] = eval(2).clamp(-PAIR_SHIFT_MAX, PAIR_SHIFT_MAX);
        }
        Pair {
            extremes,
            fractions,
            shifts,
        }
    }
}

/// The quantiles of the map's base levels at which a Shadows curve and a Highlights
/// curve are read for their extreme ([`Pair::extremes`]).
const PAIR_LOW: f32 = 0.01;
const PAIR_HIGH: f32 = 0.99;
/// The smallest extreme (stops) the fractions' fit divides by.
const PAIR_EXTREME_MIN: f32 = 0.05;
/// Standardised input clamp for [`Pair`].
const PAIR_Z_CLAMP: f32 = 4.;
/// Largest magnitude (stops) of [`Pair::shifts`] at equal full sliders.
const PAIR_SHIFT_MAX: f32 = 1.5;
/// How a slider's fraction sets in with the other slider's share of it
/// ([`Pair::at`]): as this power of the ratio for two sliders of one sign.
pub const PAIR_SAME_POWER: f32 = 1.7;
/// And for sliders of opposite signs, as 1 − e^(−rate × ratio), scaled to reach 1 at
/// equal sliders.
pub const PAIR_OPPOSITE_RATE: f32 = 2.4;

/// Shadows and Highlights together: Camera Raw's render of the two is not the
/// product of their single gains. With both set, each slider's curve is blended
/// toward a uniform gain at its extreme, `(1 − f) · curve(level) + f · extreme`, plus
/// a photo-dependent uniform shift.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    /// Each unit curve's gain at the photo's extreme for its control, in
    /// [`RuleCurve::ALL`]'s order.
    pub extremes: [f32; 4],
    /// Per sign combination ([`Self::combination`]): Shadows' and Highlights' fraction
    /// at equal sliders.
    pub fractions: [[f32; 2]; 4],
    /// Per sign combination: uniform log2 gain shift at equal full sliders.
    pub shifts: [f32; 4],
}

impl Pair {
    /// The curves of each sign combination, Shadows' then Highlights': both up, both
    /// down, Shadows up with Highlights down, Shadows down with Highlights up.
    const KINDS: [[RuleCurve; 2]; 4] = [
        [RuleCurve::ShadowsUp, RuleCurve::HighlightsUp],
        [RuleCurve::ShadowsDown, RuleCurve::HighlightsDown],
        [RuleCurve::ShadowsUp, RuleCurve::HighlightsDown],
        [RuleCurve::ShadowsDown, RuleCurve::HighlightsUp],
    ];

    /// The sign combination of two sliders, neither 0: an index into [`Self::KINDS`].
    pub fn combination(shadows: f32, highlights: f32) -> usize {
        match (shadows > 0., highlights > 0.) {
            (true, true) => 0,
            (false, false) => 1,
            (true, false) => 2,
            (false, true) => 3,
        }
    }

    /// For Shadows and for Highlights at these slider values (−1 to 1): each slider's
    /// blend fraction and unit extreme, plus the uniform log2 gain shift. None with
    /// either slider at 0, where each renders as it does alone.
    pub fn at(&self, shadows: f32, highlights: f32) -> Option<([[f32; 2]; 2], f32)> {
        if shadows == 0. || highlights == 0. {
            return None;
        }
        let c = Self::combination(shadows, highlights);
        let same = c < 2;
        let (s, h) = (shadows.abs().min(1.), highlights.abs().min(1.));
        let lo = s.min(h);
        let hi = s.max(h);
        let extreme = |slider: usize| self.extremes[Self::KINDS[c][slider].index()];
        Some((
            [
                [self.fractions[c][0] * ramp(h / s, same), extreme(0)],
                [self.fractions[c][1] * ramp(s / h, same), extreme(1)],
            ],
            self.shifts[c] * lo * ramp(lo / hi, same),
        ))
    }
}

/// How much of a slider's fraction applies when the other slider is `ratio` of it
/// (magnitudes): all of it from equal sliders on.
fn ramp(ratio: f32, same: bool) -> f32 {
    let r = ratio.clamp(0., 1.);
    if same {
        r.powf(PAIR_SAME_POWER)
    } else {
        (1. - (-PAIR_OPPOSITE_RATE * r).exp()) / (1. - (-PAIR_OPPOSITE_RATE).exp())
    }
}

/// Projects the output log luminance (`pos[i] + table[i]`) of a 48-column table onto
/// nondecreasing values, by pooled adjacent violators: a brighter level never renders
/// darker than a dimmer one.
fn monotone_pos(table: &mut [f32; LEVELS], pos: &[f32; LEVELS]) {
    let mut sums = [0f32; LEVELS];
    let mut counts = [0usize; LEVELS];
    let mut blocks = 0;
    for (i, g) in table.iter().enumerate() {
        sums[blocks] = g + pos[i];
        counts[blocks] = 1;
        blocks += 1;
        while blocks > 1
            && sums[blocks - 2] / counts[blocks - 2] as f32
                > sums[blocks - 1] / counts[blocks - 1] as f32
        {
            sums[blocks - 2] += sums[blocks - 1];
            counts[blocks - 2] += counts[blocks - 1];
            blocks -= 1;
        }
    }
    let mut i = 0;
    for block in 0..blocks {
        for _ in 0..counts[block] {
            if counts[block] > 1 {
                table[i] = sums[block] / counts[block] as f32 - pos[i];
            }
            i += 1;
        }
    }
}

fn monotone(table: &mut [f32; LEVELS], step: f32) {
    let pos: [f32; LEVELS] = std::array::from_fn(|i| i as f32 * step);
    monotone_pos(table, &pos);
}

/// The median of `values`: the mean of the two middle values of an even count, as
/// `numpy.median` computes the training inputs.
fn median(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.;
    }
    let mut v = values.to_vec();
    let n = v.len();
    let (lower, upper, _) = v.select_nth_unstable_by(n / 2, f32::total_cmp);
    if n % 2 == 1 {
        return *upper;
    }
    let below = lower.iter().copied().fold(f32::MIN, f32::max);
    (below + *upper) / 2.
}

fn silu(x: f32) -> f32 {
    x / (1. + (-x).exp())
}

/// The mean of an ensemble's two outputs for the standardised inputs `z`: `M` networks
/// of two hidden layers of `H` units.
fn ensemble<const F: usize, const H: usize, const M: usize>(
    z: &[f32; F],
    w1: &[[[f32; F]; H]; M],
    b1: &[[f32; H]; M],
    w2: &[[[f32; H]; H]; M],
    b2: &[[f32; H]; M],
    w3: &[[[f32; H]; 2]; M],
    b3: &[[f32; 2]; M],
) -> [f32; 2] {
    // Each sum starts from its bias and adds the products in order, as theirs does.
    let dot = |input: &[f32], weights: &[f32], bias: f32| {
        input.iter().zip(weights).fold(bias, |s, (v, w)| s + w * v)
    };
    let mut sum = [0f32; 2];
    for m in 0..M {
        let h1: [f32; H] = std::array::from_fn(|j| silu(dot(z, &w1[m][j], b1[m][j])));
        let h2: [f32; H] = std::array::from_fn(|j| silu(dot(&h1, &w2[m][j], b2[m][j])));
        for (k, out) in sum.iter_mut().enumerate() {
            *out += dot(&h2, &w3[m][k], b3[m][k]);
        }
    }
    sum.map(|v| v / M as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> Pair {
        Pair {
            extremes: [2., -1., -3., 1.5],
            fractions: [[0.1, 0.4], [0.2, 0.3], [0.12, 0.25], [0.08, 0.35]],
            shifts: [0.3, -0.2, 0.05, 0.15],
        }
    }

    #[test]
    fn a_pair_leaves_a_single_slider_alone() {
        assert_eq!(pair().at(0.7, 0.), None);
        assert_eq!(pair().at(0., -1.), None);
    }

    #[test]
    fn a_pair_reads_its_sign_combinations_curves() {
        let p = pair();
        assert_eq!(p.at(1., 1.), Some(([[0.1, 2.], [0.4, 1.5]], 0.3)));
        assert_eq!(p.at(-0.5, -0.5), Some(([[0.2, -3.], [0.3, -1.]], -0.1)));
    }

    #[test]
    fn monotone_projection_leaves_rising_tables_alone_and_pools_a_dip() {
        let step = 0.25;
        let mut rising: [f32; LEVELS] = std::array::from_fn(|i| i as f32 * 0.01);
        let before = rising;
        monotone(&mut rising, step);
        assert_eq!(rising, before);
        let mut dip = [0f32; LEVELS];
        dip[10] = -1.0;
        monotone(&mut dip, step);
        for i in 1..LEVELS {
            assert!(dip[i] + i as f32 * step >= dip[i - 1] + (i - 1) as f32 * step - 1e-5);
        }
    }

    /// `Curve::eval` against its formula with the numbers written out.
    #[test]
    fn a_curve_reads_its_48_samples() {
        let curve = Curve {
            lo: -9.,
            hi: 3.,
            table: std::array::from_fn(|i| ((i * i) % 17) as f32 * 0.3 - 1.),
        };
        for step in -1100..=500 {
            let base = step as f32 * 0.01;
            let f = ((base - curve.lo) / (curve.hi - curve.lo) * 48. - 0.5).clamp(0., 47.);
            let i = (f as usize).min(46);
            let old = curve.table[i] + (curve.table[i + 1] - curve.table[i]) * (f - i as f32);
            assert_eq!(curve.eval(base).to_bits(), old.to_bits());
        }
    }

    /// A curve's index is its place in `ALL`.
    #[test]
    fn a_curves_index_is_its_place_in_all() {
        for (place, kind) in RuleCurve::ALL.into_iter().enumerate() {
            assert_eq!(kind.index(), place);
        }
    }

    #[test]
    fn the_median_is_numpys() {
        assert_eq!(median(&[3., 1., 2.]), 2.);
        assert_eq!(median(&[4., 1., 2., 3.]), 2.5);
    }
}
