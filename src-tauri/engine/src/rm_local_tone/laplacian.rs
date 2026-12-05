//! One channel of a Laplacian pyramid: the 5-tap binomial reduce and expand.
//!
//! RAWmakase v0.12.0 (0170c9c9; the same as at v0.11.0, 9f6a5033),
//! `crates/rawmakase-engine/src/develop/laplacian.rs`:
//! `Plane`, `TAPS`, `EVEN`, `ODD`, `mirror`, `Plane::down` and `Plane::up` as
//! written there (c57b4d1f), less the cancellation their renders check: the base
//! map is built once per photo and setting, off the slider tick.

use rayon::prelude::*;

/// One channel at one pyramid level.
pub(crate) struct Plane {
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) data: Vec<f32>,
}

/// The 5-tap binomial filter, and its expanding weights for even and odd samples.
const TAPS: [f32; 5] = [1. / 16., 4. / 16., 6. / 16., 4. / 16., 1. / 16.];
const EVEN: [f32; 3] = [TAPS[0] * 2., TAPS[2] * 2., TAPS[4] * 2.];
const ODD: f32 = TAPS[1] * 2.;

/// `v` reflected into `0..n` about its ends, without repeating them.
fn mirror(v: isize, n: usize) -> usize {
    let n = n as isize;
    let v = v.abs();
    (if v >= n { 2 * n - 2 - v } else { v }).clamp(0, n - 1) as usize
}

impl Plane {
    /// Blurred and halved.
    pub(crate) fn down(&self) -> Self {
        let (w, h) = (self.w.div_ceil(2), self.h.div_ceil(2));
        let mut wide = vec![0.; w * self.h];
        wide.par_chunks_mut(w)
            .zip(self.data.par_chunks(self.w))
            .for_each(|(out, row)| {
                for (x, o) in out.iter_mut().enumerate() {
                    *o = (0..5)
                        .map(|k| row[mirror(2 * x as isize + k - 2, self.w)] * TAPS[k as usize])
                        .sum();
                }
            });
        let mut data = vec![0.; w * h];
        data.par_chunks_mut(w).enumerate().for_each(|(y, out)| {
            let rows: [&[f32]; 5] = std::array::from_fn(|k| {
                let r = mirror(2 * y as isize + k as isize - 2, self.h);
                &wide[r * w..(r + 1) * w]
            });
            for (x, o) in out.iter_mut().enumerate() {
                *o = (0..5).map(|k| rows[k][x] * TAPS[k]).sum();
            }
        });
        Plane { w, h, data }
    }

    /// Doubled to `w` × `h` and blurred, as a Laplacian pyramid expands a level.
    pub(crate) fn up(&self, w: usize, h: usize) -> Self {
        let expand = |i: usize, at: &dyn Fn(isize) -> f32| -> f32 {
            let c = (i / 2) as isize;
            if i.is_multiple_of(2) {
                at(c - 1) * EVEN[0] + at(c) * EVEN[1] + at(c + 1) * EVEN[2]
            } else {
                (at(c) + at(c + 1)) * ODD
            }
        };
        let mut wide = vec![0.; w * self.h];
        wide.par_chunks_mut(w)
            .zip(self.data.par_chunks(self.w))
            .for_each(|(out, row)| {
                for (x, o) in out.iter_mut().enumerate() {
                    *o = expand(x, &|c| row[mirror(c, self.w)]);
                }
            });
        let mut data = vec![0.; w * h];
        data.par_chunks_mut(w).enumerate().for_each(|(y, out)| {
            let row = |c: isize| {
                let r = mirror(c, self.h);
                &wide[r * w..(r + 1) * w]
            };
            for (x, o) in out.iter_mut().enumerate() {
                *o = expand(y, &|c| row(c)[x]);
            }
        });
        Plane { w, h, data }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_stays_constant_down_and_up() {
        let p = Plane {
            w: 7,
            h: 5,
            data: vec![2.5; 35],
        };
        let d = p.down();
        assert_eq!((d.w, d.h), (4, 3));
        assert!(d.data.iter().all(|v| (v - 2.5).abs() < 1e-6));
        let u = d.up(7, 5);
        assert!(u.data.iter().all(|v| (v - 2.5).abs() < 1e-6));
    }
}
