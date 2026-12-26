//! Shadows and Highlights as RAWmakase renders them: a luminance gain per pixel from
//! a smooth, edge-aware base level, read off curves that small networks fitted to
//! Camera Raw 18.7 make for each photo.
//!
//! The base level is a local Laplacian filter (σ 1.5 stops) of the log2 luminance of a
//! copy reduced to [`MAP_EDGE`] on the long edge, carried back to every pixel by a
//! per-corner guided upsampling (`map.rs`). The copy's histogram and texture are
//! described for each base level and read by two ensembles of networks, whose weights
//! are RAWmakase's, copied as data by `scripts/rawmakase-tone-rule.mjs` (`data_*.rs`);
//! they give each photo four unit curves (Shadows ±100, Highlights ±100) of the base
//! level and four of the pixel's own level (`rule.rs`). A slider scales its curve;
//! both sliders together blend each curve toward its extreme ([`Pair`]).
//!
//! [`LocalTone::log_gain`] is the CPU twin of the local tone the engine draws, whose data is
//! [`LocalTone::gpu_data`]; the tool's recorded render (`tests/rm_local_tone.tsv`) holds the result.
//!
//! FROM RAWMAKASE
//!
//! RAWmakase v0.12.0 (0170c9c9, MIT; the code as it was at v0.10.0 and v0.11.0, the
//! first ensemble's weights refitted in 01ba9a5d),
//! `crates/rawmakase-engine/src/develop/`:
//! `local_tone.rs` (`LocalToneMap::gain_with`, the map and its upsampling),
//! `local_tone_rule.rs`, `local_tone_rule_*data.rs`, `laplacian.rs`, and
//! `gpu/develop.wgsl` (`local_gain`), from the commits that fitted them to Camera Raw:
//! c57b4d1f (local Laplacian base, additive `G_pix`), f317e3ba (refit), 79738a3f
//! (Shadows with Highlights), 171cd679 and 0669bbee (per-corner guided upsampling,
//! halos), 01ba9a5d (Highlights −100 on bright and clipped skies, [`Fit::Skies`]). Their
//! docs/scene-tone-stage.md describes the measurements. Edits made before that refit
//! keep v0.11.0's weights ([`Fit::V0_11`]), so they look as they did.
//!
//! Read again at v0.13.0 (53b11c69): there these files changed only for speed (the
//! Laplacian pyramids made separable, the rule's statistics in parallel, caches), which
//! keeps every value, and for HDR Highlights, which only an HDR master renders. Again
//! at v0.13.1 (0552795c): only for speed (an optional GPU Laplacian, the floor's
//! texture computed once, the scene stage built once), every value kept. Again at v0.14.0
//! (4f668128): none of these files changed, and `gpu/develop.wgsl`'s `local_gain` is the
//! same; only its rendered-file path and a Rec2020 output are new. Again at v0.15.0
//! (b77a5e37): `local_tone.rs` and `local_gain` changed only for their Highlight Priority
//! vignette, which this app does not copy; every value is kept without it.
//!
//! WHAT CHANGED IN THE COPY
//!
//! - The copy is a box reduction of the picture the app renders, in the app's own
//!   scene-linear values and luminance, where RAWmakase reduces its camera image to
//!   its linear ProPhoto scene values. There is no sensor crop to leave out: the app's
//!   picture is already cropped.
//! - The gain is the same for the global sliders and a mask's: `gain_with`, at the
//!   pixel's own Shadows and Highlights (the app adds a mask's to the global ones).
//! - Not carried: RAWmakase re-keys its default black on the photo as Shadows leaves it
//!   and its white point as Highlights leaves it; Argentum has neither stage.

mod data_ext;
mod data_first;
mod data_first_v0_11;
mod data_pair;
mod laplacian;
mod map;
mod rule;
#[cfg(test)]
mod theirs;

pub(crate) use map::blur;
pub use map::{
    FLOOR, LAPLACIAN_SIGMA, LaplacianFn, MAP_EDGE, laplacian_base, laplacian_levels, level,
};
pub use rule::{Curve, Fit, LEVELS, PAIR_OPPOSITE_RATE, PAIR_SAME_POWER, Pair, RuleCurve};

use map::MapBase;
use rule::RuleStats;

/// Where [`LocalTone::gpu_data`] puts things, in `f32`s: the map's width and height,
/// then the eight curves (each `lo`, `hi` and [`LEVELS`] values; the four base curves
/// in [`RuleCurve::ALL`]'s order, then the four pixel curves), then the pair (the four
/// extremes, the fractions of each sign combination, its shifts), then the four
/// upsampling grids `a`, `b`, `sg`, `og`, each `width × height`. The shader names the
/// same offsets (`AG_LT_*` in modules.wgsl).
pub mod layout {
    use super::LEVELS;
    /// One curve: `lo`, `hi`, then its table.
    pub const CURVE: usize = 2 + LEVELS;
    pub const CURVES_AT: usize = 4;
    pub const PIX_AT: usize = CURVES_AT + 4 * CURVE;
    pub const PAIR_AT: usize = PIX_AT + 4 * CURVE;
    pub const GRIDS_AT: usize = PAIR_AT + 16;
    /// The most the data takes: a square copy at [`super::MAP_EDGE`].
    pub const LEN: usize = GRIDS_AT + 4 * super::MAP_EDGE * super::MAP_EDGE;
}

/// One photo's Shadows and Highlights: its base map and its curves.
pub struct LocalTone {
    map: MapBase,
    units: [Curve; 4],
    pix: [Curve; 4],
    pair: Pair,
}

impl LocalTone {
    /// The copy's size for a `width` × `height` picture: [`MAP_EDGE`] on the long
    /// edge, or the picture's own size when it is smaller.
    pub fn map_size(width: usize, height: usize) -> (usize, usize) {
        let long = width.max(height).max(1);
        if long <= MAP_EDGE {
            return (width.max(1), height.max(1));
        }
        let k = MAP_EDGE as f64 / long as f64;
        let side = |v: usize| ((v as f64 * k).round() as usize).max(1);
        (side(width), side(height))
    }

    /// The mean of `value` over each cell of the copy of a `width` × `height`
    /// picture, row by row ([`Self::map_size`]).
    pub fn reduce(
        width: usize,
        height: usize,
        value: impl Fn(usize, usize) -> f32 + Sync,
    ) -> (Vec<f32>, usize, usize) {
        use rayon::prelude::*;
        let (mw, mh) = Self::map_size(width, height);
        let edge = |i: usize, n: usize, m: usize| i * n / m;
        let cells = (0..mw * mh)
            .into_par_iter()
            .map(|c| {
                let (cx, cy) = (c % mw, c / mw);
                let (x0, x1) = (
                    edge(cx, width, mw),
                    edge(cx + 1, width, mw).max(edge(cx, width, mw) + 1),
                );
                let (y0, y1) = (
                    edge(cy, height, mh),
                    edge(cy + 1, height, mh).max(edge(cy, height, mh) + 1),
                );
                let mut sum = 0f64;
                for y in y0..y1.min(height) {
                    for x in x0..x1.min(width) {
                        sum += f64::from(value(x, y));
                    }
                }
                let n = (y1.min(height) - y0) * (x1.min(width) - x0);
                (sum / n.max(1) as f64) as f32
            })
            .collect();
        (cells, mw, mh)
    }

    /// From the scene luminance `lum` of a `width` × `height` copy ([`Self::reduce`]).
    /// `rendered` for a JPEG, PNG or TIFF; `exposure` (EV) is the Exposure already in
    /// the luminance, which anchors the rendered files' trims to the file's levels.
    /// `fit` is the weights the curves are read with: the edit's.
    pub fn new(
        lum: &[f32],
        width: usize,
        height: usize,
        rendered: bool,
        exposure: f32,
        fit: Fit,
    ) -> Self {
        Self::new_with(lum, width, height, rendered, exposure, fit, None)
    }

    /// [`Self::new`], with the map's local Laplacian filter run by `filter` when it
    /// gives one (the app's GPU filter, [`LaplacianFn`]); the CPU's otherwise.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with(
        lum: &[f32],
        width: usize,
        height: usize,
        rendered: bool,
        exposure: f32,
        fit: Fit,
        filter: Option<&mut LaplacianFn<'_>>,
    ) -> Self {
        let map = MapBase::new(lum, width, height, filter);
        let stats = RuleStats::new_for(
            &map.logs,
            &map.laplacian,
            width,
            height,
            rendered,
            exposure,
            fit,
        );
        let units = RuleCurve::ALL.map(|kind| stats.curve(kind));
        let pix = std::array::from_fn(|k| stats.curve_pix(RuleCurve::ALL[k], &units[k]));
        let pair = stats.pair([&units[0], &units[1], &units[2], &units[3]]);
        Self {
            map,
            units,
            pix,
            pair,
        }
    }

    /// The four unit curves of the base level, in [`RuleCurve::ALL`]'s order.
    pub fn units(&self) -> &[Curve; 4] {
        &self.units
    }

    /// How the two sliders act together on this photo.
    pub fn pair(&self) -> &Pair {
        &self.pair
    }

    /// The log2 gain for the pixel at `x`, `y` of a `width` × `height` picture, whose
    /// own scene luminance is `lum`, at Shadows `shadows` and Highlights `highlights`
    /// (−1 to 1, the slider over 100). RAWmakase's `LocalToneMap::gain_with`, less
    /// Clarity.
    pub fn log_gain(
        &self,
        x: f32,
        y: f32,
        size: [usize; 2],
        lum: f32,
        shadows: f32,
        highlights: f32,
    ) -> f32 {
        if shadows == 0. && highlights == 0. {
            return 0.;
        }
        let own = level(lum);
        let base = self.base_level(x, y, size, own);
        let pair_at = self.pair.at(shadows, highlights);
        let blend = pair_at.map(|(b, _)| b);
        let ruled = |up: RuleCurve, down: RuleCurve, slider: f32, which: usize| {
            if slider == 0. {
                return None;
            }
            let kind = (if slider > 0. { up } else { down }) as usize;
            let gain = self.units[kind].eval(base);
            let gain = match blend {
                Some(b) => gain + b[which][0] * (b[which][1] - gain),
                None => gain,
            };
            Some((gain + self.pix[kind].eval(own)) * slider.abs().min(1.))
        };
        let s = ruled(RuleCurve::ShadowsUp, RuleCurve::ShadowsDown, shadows, 0);
        let hl = ruled(
            RuleCurve::HighlightsUp,
            RuleCurve::HighlightsDown,
            highlights,
            1,
        );
        let pair_shift = match (pair_at, s.is_some() && hl.is_some()) {
            (Some((_, shift)), true) => shift,
            _ => 0.,
        };
        s.unwrap_or(0.) + hl.unwrap_or(0.) + pair_shift
    }

    /// The base level of the pixel at `x`, `y` of a `size` picture whose own log2
    /// luminance is `own` (`LocalToneMap::base`).
    fn base_level(&self, x: f32, y: f32, size: [usize; 2], own: f32) -> f32 {
        let (w, h) = (self.map.width, self.map.height);
        let scale = [w as f32 / size[0] as f32, h as f32 / size[1] as f32];
        let fx = ((x + 0.5) * scale[0] - 0.5).clamp(0., (w - 1) as f32);
        let fy = ((y + 0.5) * scale[1] - 0.5).clamp(0., (h - 1) as f32);
        self.map.base(fx, fy, own)
    }

    /// What the shader reads, laid out as [`layout`] says.
    pub fn gpu_data(&self) -> Vec<f32> {
        let cells = self.map.width * self.map.height;
        let mut v = Vec::with_capacity(layout::GRIDS_AT + 4 * cells);
        v.extend([self.map.width as f32, self.map.height as f32, 0., 0.]);
        for c in self.units.iter().chain(&self.pix) {
            v.extend([c.lo, c.hi]);
            v.extend(c.table);
        }
        v.extend(self.pair.extremes);
        v.extend(self.pair.fractions.iter().flatten());
        v.extend(self.pair.shifts);
        debug_assert_eq!(v.len(), layout::GRIDS_AT);
        for grid in [&self.map.a, &self.map.b, &self.map.sg, &self.map.og] {
            v.extend(grid);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scene of light and shade: a bright sky over darker ground with dark blocks.
    fn scene(w: usize, h: usize) -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let mut v = if y < h / 3 { 0.6 } else { 0.05 };
                if (x / 16 + y / 16) % 3 == 0 {
                    v *= 0.2;
                }
                v * (1. + 0.1 * ((i * 7919 % 101) as f32 / 101. - 0.5))
            })
            .collect()
    }

    #[test]
    fn the_copy_is_512_on_the_long_edge() {
        assert_eq!(LocalTone::map_size(6000, 4000), (512, 341));
        assert_eq!(LocalTone::map_size(4000, 6000), (341, 512));
        assert_eq!(LocalTone::map_size(300, 200), (300, 200));
        let (cells, w, h) = LocalTone::reduce(1024, 512, |x, _| if x < 512 { 1. } else { 3. });
        assert_eq!((w, h), (512, 256));
        assert_eq!(cells[0], 1.);
        assert_eq!(cells[511], 3.);
    }

    #[test]
    fn shadows_lift_the_dark_and_highlights_pull_the_light() {
        let (w, h) = (256, 192);
        let lum = scene(w, h);
        let lt = LocalTone::new(&lum, w, h, false, 0., Fit::LATEST);
        let dark = lt.log_gain(100., 150., [w, h], lum[150 * w + 100], 1., 0.);
        let light = lt.log_gain(100., 10., [w, h], lum[10 * w + 100], 1., 0.);
        assert!(dark > 0.3, "Shadows +100 lifts the ground: {dark}");
        assert!(dark > light, "more than the sky: {dark} {light}");
        let pulled = lt.log_gain(100., 10., [w, h], lum[10 * w + 100], 0., -1.);
        assert!(pulled < -0.1, "Highlights −100 pulls the sky: {pulled}");
        assert_eq!(lt.log_gain(3., 3., [w, h], 0.1, 0., 0.), 0.);
    }

    /// RAWmakase v0.12.0 refitted the first ensemble alone: v0.11.0's weights, which
    /// older edits keep, give other Shadows +100 and Highlights −100 curves and the
    /// same Shadows −100 and Highlights +100.
    #[test]
    fn the_refit_moves_the_first_ensemble_only() {
        let (w, h) = (128, 96);
        let lum = scene(w, h);
        let old = LocalTone::new(&lum, w, h, false, 0., Fit::V0_11);
        let new = LocalTone::new(&lum, w, h, false, 0., Fit::Skies);
        assert_eq!(Fit::LATEST, Fit::Skies);
        for k in [0, 1] {
            assert_ne!(old.units[k], new.units[k], "{:?}", RuleCurve::ALL[k]);
            assert_ne!(old.pix[k], new.pix[k], "{:?}", RuleCurve::ALL[k]);
        }
        for k in [2, 3] {
            assert_eq!(old.units[k], new.units[k], "{:?}", RuleCurve::ALL[k]);
            assert_eq!(old.pix[k], new.pix[k], "{:?}", RuleCurve::ALL[k]);
        }
    }

    #[test]
    fn half_a_slider_is_half_the_gain() {
        let (w, h) = (128, 96);
        let lum = scene(w, h);
        let lt = LocalTone::new(&lum, w, h, false, 0., Fit::LATEST);
        for (x, y) in [(10., 80.), (60., 5.), (100., 50.)] {
            let l = lum[y as usize * w + x as usize];
            let full = lt.log_gain(x, y, [w, h], l, -1., 0.);
            let half = lt.log_gain(x, y, [w, h], l, -0.5, 0.);
            assert!((half - full / 2.).abs() < 1e-5);
        }
    }

    #[test]
    fn the_gpu_data_is_laid_out_as_layout_says() {
        let (w, h) = (64, 48);
        let lt = LocalTone::new(&scene(w, h), w, h, false, 0., Fit::LATEST);
        let v = lt.gpu_data();
        assert_eq!(v.len(), layout::GRIDS_AT + 4 * w * h);
        assert!(v.len() <= layout::LEN);
        assert_eq!((v[0], v[1]), (w as f32, h as f32));
        assert_eq!(v[layout::CURVES_AT], lt.units[0].lo);
        assert_eq!(
            v[layout::PIX_AT + 3 * layout::CURVE + 2],
            lt.pix[3].table[0]
        );
        assert_eq!(v[layout::PAIR_AT + 4 + 2 * 3 + 1], lt.pair.fractions[3][1]);
        assert_eq!(v[layout::PAIR_AT + 12 + 2], lt.pair.shifts[2]);
        assert_eq!(v[layout::GRIDS_AT + 3 * w * h + 5], lt.map.og[5]);
    }
}
