//! The base level Shadows and Highlights read: a local Laplacian filter of a small
//! copy's log2 luminance, and the guided upsampling that carries it back to every
//! pixel.
//!
//! RAWmakase v0.12.0 (0170c9c9; the same as at v0.11.0, 9f6a5033),
//! `crates/rawmakase-engine/src/develop/local_tone.rs`:
//! `MAP_EDGE`, `FLOOR`, `LAPLACIAN_SIGMA`, `UPSAMPLE_RADIUS`, `UPSAMPLE_EPSILON`,
//! `LAPLACIAN_STEP`, `level`, `laplacian_base`, `blur`, `MapBase::guided` and
//! `LocalToneMap::base` as written there (local Laplacian base c57b4d1f, per-corner
//! guided upsampling 0669bbee). The guided coefficients are built with the map
//! rather than lazily: every map built here is for Shadows or Highlights.

use rayon::prelude::*;

use super::laplacian::Plane;

/// Long edge of the reduced copy the base level is computed on.
pub const MAP_EDGE: usize = 512;
/// The darkest scene luminance the map tells apart (−14 stops).
pub const FLOOR: f32 = 6.103_515_6e-5;
/// The local Laplacian filter's detail width, in stops: about a reference level `g`
/// a sample `i` is remapped to `w·g + (1 − w)·i` with `w` a Gaussian of `i − g` this
/// wide, so detail within it keeps its contrast and a larger difference follows the
/// curve as an edge does.
pub const LAPLACIAN_SIGMA: f32 = 1.5;
/// Radius (map cells) of the local linear fit that upsamples the base.
const UPSAMPLE_RADIUS: usize = 1;
/// Variance regularisation (log2 units squared) of the upsampling slope
/// `a = (cov / (var + UPSAMPLE_EPSILON)).clamp(0, 1)`.
const UPSAMPLE_EPSILON: f32 = 0.05;
/// Spacing, in stops, of the reference levels the filter is sampled at.
const LAPLACIAN_STEP: f32 = 0.5;

/// log2 of a scene luminance, as the map reads it.
pub fn level(y: f32) -> f32 {
    const CEIL: f32 = 1e12;
    if y.is_finite() {
        y.clamp(FLOOR, CEIL).log2()
    } else if y.is_infinite() && y.is_sign_positive() {
        CEIL.log2()
    } else {
        FLOOR.log2()
    }
}

/// What a map takes from the photo, whatever the slider values: the copy's log2
/// luminance, its local Laplacian base level and the guided upsampling coefficients
/// (`lap ≈ a·l + b` and the self-guided remapping `sg·l + og`) on the same grid.
pub(crate) struct MapBase {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) logs: Vec<f32>,
    pub(crate) laplacian: Vec<f32>,
    pub(crate) a: Vec<f32>,
    pub(crate) b: Vec<f32>,
    pub(crate) sg: Vec<f32>,
    pub(crate) og: Vec<f32>,
}

/// Another way to run [`laplacian_base`]'s filter, such as the app's GPU one: given
/// `logs`, `w`, `h`, the pyramid's `levels` and `sym` (always `false` here: the
/// symmetric full-depth filter is RAWmakase's positive Clarity, which Argentum does
/// not take), the base level, or `None` to run it here on the CPU.
///
/// RAWmakase b7741a7d (MIT), `crates/rawmakase-engine/src/develop/local_tone.rs`
/// (`LaplacianFn`, `laplacian_base_with`).
/// `Send`, so the app can build the map on a pool of its own (`mods/gpu_side_pool.rs`).
pub type LaplacianFn<'a> =
    dyn FnMut(&[f32], usize, usize, usize, bool) -> Option<Vec<f32>> + Send + 'a;

impl MapBase {
    /// From scene luminance `lum` on a `width` × `height` grid, the local Laplacian
    /// filter run by `filter` when it gives one ([`LaplacianFn`]).
    pub(crate) fn new(
        lum: &[f32],
        width: usize,
        height: usize,
        filter: Option<&mut LaplacianFn<'_>>,
    ) -> Self {
        let logs: Vec<f32> = lum.iter().map(|y| level(*y)).collect();
        let laplacian = laplacian_base_with(&logs, width, height, filter);
        let (a, b, sg, og) = guided(&logs, &laplacian, width, height);
        Self {
            width,
            height,
            logs,
            laplacian,
            a,
            b,
            sg,
            og,
        }
    }

    /// The base level of a pixel at grid position `fx`, `fy` (already clamped to the
    /// grid) whose own log2 luminance is `l`: each of the four surrounding cells
    /// predicts the local Laplacian level at `l` with its 3×3 linear model, remapped
    /// by [`LAPLACIAN_SIGMA`] for detail finer than the map, and the four predictions
    /// are blended bilinearly (`LocalToneMap::base`).
    pub(crate) fn base(&self, fx: f32, fy: f32, l: f32) -> f32 {
        let (w, h) = (self.width, self.height);
        let (ix, iy) = (fx as usize, fy as usize);
        let (jx, jy) = ((ix + 1).min(w - 1), (iy + 1).min(h - 1));
        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
        let corners = [
            (iy * w + ix, (1. - tx) * (1. - ty)),
            (iy * w + jx, tx * (1. - ty)),
            (jy * w + ix, (1. - tx) * ty),
            (jy * w + jx, tx * ty),
        ];
        let mut out = 0f32;
        for (idx, sw) in corners {
            let lap_hat = self.a[idx] * l + self.b[idx];
            let d = self.sg[idx] * l + self.og[idx];
            out += sw * (l + (-0.5 * d * d).exp() * (lap_hat - l));
        }
        out
    }
}

/// The guided upsampling coefficients `a`, `b`, `sg`, `og` of `logs` and its base
/// (`MapBase::guided`).
fn guided(
    logs: &[f32],
    laplacian: &[f32],
    w: usize,
    h: usize,
) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = logs.len();
    if w == 0 || h == 0 || n == 0 {
        return Default::default();
    }
    let mean = |x: &[f32]| blur(x, w, h, UPSAMPLE_RADIUS);
    let gg: Vec<f32> = logs.iter().map(|v| v * v).collect();
    let gl: Vec<f32> = logs.iter().zip(laplacian).map(|(g, lp)| g * lp).collect();
    let ((mg, ml), (mgg, mgl)) = rayon::join(
        || rayon::join(|| mean(logs), || mean(laplacian)),
        || rayon::join(|| mean(&gg), || mean(&gl)),
    );
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    let mut sg = Vec::with_capacity(n);
    let mut og = Vec::with_capacity(n);
    for i in 0..n {
        let var = (mgg[i] - mg[i] * mg[i]).max(0.);
        let denom = var + UPSAMPLE_EPSILON;
        let cov = mgl[i] - mg[i] * ml[i];
        let ai = (cov / denom).clamp(0., 1.);
        // Self-guided prediction of `logs`: `g_hat = a_g·l + (1 − a_g)·mg` with
        // `a_g = var / (var + ε)`, so `(l − g_hat) / σ = (ε / (var + ε))·(l − mg) / σ`.
        let sgi = (UPSAMPLE_EPSILON / denom) / LAPLACIAN_SIGMA;
        a.push(ai);
        b.push(ml[i] - ai * mg[i]);
        sg.push(sgi);
        og.push(-sgi * mg[i]);
    }
    (a, b, sg, og)
}

/// The local Laplacian base level of `logs` (`w` × `h` log2 luminance): each
/// coefficient of the output's Laplacian pyramid is that of the map remapped about
/// the Gaussian pyramid's value there, interpolated between the reference levels the
/// remapping is sampled at; the coarsest level is the map's own.
pub fn laplacian_base(logs: &[f32], w: usize, h: usize) -> Vec<f32> {
    laplacian_base_with(logs, w, h, None)
}

/// The pyramid's depth for a `w` × `h` map: stopped at
/// `ilog2(min(w, h).max(4)) − 1` levels (e.g. `4×3` on a `512×342` map).
pub fn laplacian_levels(w: usize, h: usize) -> usize {
    (w.min(h).max(4).ilog2() as usize).saturating_sub(1).max(1)
}

/// [`laplacian_base`], run by `filter` when it gives a result of the map's size.
fn laplacian_base_with(
    logs: &[f32],
    w: usize,
    h: usize,
    filter: Option<&mut LaplacianFn<'_>>,
) -> Vec<f32> {
    let levels = laplacian_levels(w, h);
    if w == 0 || h == 0 {
        return logs.to_vec();
    }
    if let Some(f) = filter
        && let Some(out) = f(logs, w, h, levels, false)
        && out.len() == logs.len()
    {
        return out;
    }
    let pyramid = |data: Vec<f32>| {
        let mut p = vec![Plane { w, h, data }];
        for _ in 0..levels {
            let next = p[p.len() - 1].down();
            p.push(next);
        }
        p
    };
    let (lo, hi) = logs
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return logs.to_vec();
    }
    let gauss = pyramid(logs.to_vec());
    let first = (lo / LAPLACIAN_STEP).floor() * LAPLACIAN_STEP;
    let count = (((hi - first) / LAPLACIAN_STEP).ceil().clamp(0., 256.) as usize).saturating_add(1);
    let zero = || -> Vec<Vec<f32>> {
        gauss[..levels]
            .iter()
            .map(|g| vec![0.; g.data.len()])
            .collect()
    };
    let detail = (0..count)
        .into_par_iter()
        .map(|j| {
            let k = first + j as f32 * LAPLACIAN_STEP;
            let mut out = zero();
            let near = |v: &f32| (v - k).abs() < LAPLACIAN_STEP;
            if !gauss[..levels].iter().any(|g| g.data.iter().any(near)) {
                return out;
            }
            let remapped = pyramid(
                logs.iter()
                    .map(|l| {
                        let d = (l - k) / LAPLACIAN_SIGMA;
                        l + (-0.5 * d * d).exp() * (k - l)
                    })
                    .collect(),
            );
            for (l, out) in out.iter_mut().enumerate() {
                let g = &gauss[l];
                let up = remapped[l + 1].up(g.w, g.h);
                for (i, o) in out.iter_mut().enumerate() {
                    let weight = (1. - (g.data[i] - k).abs() / LAPLACIAN_STEP).max(0.);
                    if weight > 0. {
                        *o = weight * (remapped[l].data[i] - up.data[i]);
                    }
                }
            }
            out
        })
        .reduce(zero, |mut a, b| {
            for (a, b) in a.iter_mut().zip(&b) {
                for (a, b) in a.iter_mut().zip(b) {
                    *a += b;
                }
            }
            a
        });
    let mut out = Plane {
        w: gauss[levels].w,
        h: gauss[levels].h,
        data: gauss[levels].data.clone(),
    };
    for l in (0..levels).rev() {
        out = out.up(gauss[l].w, gauss[l].h);
        for (o, d) in out.data.iter_mut().zip(&detail[l]) {
            *o += d;
        }
    }
    out.data
}

/// Mean over a (2r+1)² window, clamped at the borders, via running sums.
pub(crate) fn blur(x: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    // One line: `out[i]` for `len` values read through `get`; lines are independent,
    // so they run in parallel with the same arithmetic.
    let line = |len: usize, get: &dyn Fn(usize) -> f32| -> Vec<f32> {
        let get = |i: isize| get(i.clamp(0, len as isize - 1) as usize) as f64;
        let mut out = vec![0.; len];
        let mut sum: f64 = (-(r as isize)..=r as isize).map(get).sum();
        for (i, v) in out.iter_mut().enumerate() {
            *v = (sum / (2 * r + 1) as f64) as f32;
            sum += get(i as isize + r as isize + 1) - get(i as isize - r as isize);
        }
        out
    };
    let rows: Vec<f32> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| line(w, &|i| x[y * w + i]))
        .collect();
    let columns: Vec<Vec<f32>> = (0..w)
        .into_par_iter()
        .map(|c| line(h, &|i| rows[i * w + c]))
        .collect();
    let mut out = vec![0.; x.len()];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (c, v) in row.iter_mut().enumerate() {
            *v = columns[c][y];
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_preserves_constants_and_means() {
        let (w, h) = (9, 7);
        let x: Vec<f32> = (0..w * h).map(|i| (i % 5) as f32).collect();
        let c = blur(&vec![3.; w * h], w, h, 2);
        assert!(c.iter().all(|v| (v - 3.).abs() < 1e-6));
        let b = blur(&x, w, h, 1);
        assert_eq!(b.len(), x.len());
    }

    #[test]
    fn a_flat_map_is_its_own_base() {
        let (w, h) = (64, 40);
        let m = MapBase::new(&vec![0.18; w * h], w, h, None);
        let l = level(0.18);
        assert!(m.laplacian.iter().all(|v| (v - l).abs() < 1e-5));
        assert!((m.base(10.3, 20.7, l) - l).abs() < 1e-5);
    }

    #[test]
    fn non_finite_luminance_does_not_overflow_the_base() {
        let (w, h) = (32, 32);
        let mut lum = vec![0.2; w * h];
        lum[5] = f32::INFINITY;
        lum[6] = f32::NAN;
        lum[7] = -1.;
        let m = MapBase::new(&lum, w, h, None);
        assert!(m.laplacian.iter().all(|v| v.is_finite()));
    }
}
