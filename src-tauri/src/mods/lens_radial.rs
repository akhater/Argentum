//! The radial part of the geometry warp: a lens profile's distortion
//! correction and the Distortion slider, and the order they are composed in.
//!
//! The warp is a backward map: for each output pixel it finds the point of the
//! photo to sample. RapidRAW 1.6.6 took the lens profile first and the
//! Distortion slider second, so the slider bent the uncorrected photo and the
//! profile was read at a radius the slider had not moved. RapidRAW f9d95eaa7
//! (`src-tauri/src/image_processing.rs`, `WarpModel::radial_factor`) takes the
//! slider first and reads the profile at the radius the slider moved the
//! point to: the slider bends the corrected picture. The camera's built-in
//! correction (`lens_builtin.rs`) stands where the profile would.
//!
//! Edits made since the lens rule (`highlight_rule::Rule::
//! exact_lens_geometry`) take that order and the exact crop
//! (`lens_auto_crop.rs`); edits saved before keep both as they were.

use crate::image_processing::GeometryParams;
use crate::mods::highlight_rule::Rule;

/// Which lens geometry an edit renders with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LensGeometry {
    /// RapidRAW 1.6.6's: the profile before the Distortion slider, and the
    /// crop read from eight points.
    #[default]
    Legacy,
    /// RapidRAW f9d95eaa7's: the Distortion slider before the profile, and
    /// the exact crop.
    Exact,
}

impl LensGeometry {
    /// The Distortion slider's term comes before the profile's in the
    /// backward map.
    pub fn distortion_first(self) -> bool {
        self == Self::Exact
    }
}

impl LensGeometry {
    /// The geometry of an edit under `rule`.
    pub fn of(rule: Rule) -> Self {
        if rule.exact_lens_geometry() {
            Self::Exact
        } else {
            Self::Legacy
        }
    }
}

/// A lens profile's distortion terms, as the renderer reads them
/// (`mods/lens_units.rs`).
#[derive(Debug, Clone, Copy)]
struct LensTerms {
    k: [f64; 3],
    ptlens: bool,
    /// The Distortion amount times `lens_units::GAIN`.
    amount: f64,
}

/// The radial warp of one photo size.
#[derive(Debug, Clone, Copy)]
pub struct Radial {
    lens: Option<LensTerms>,
    /// The slider's term, when it is away from zero.
    user_k: Option<f64>,
    /// One over the squared radius the slider's term is read on.
    radius_sq_inv: f64,
    /// The half-diagonal the profile's radius is read on, in pixels.
    half_diagonal: f64,
    pub geometry: LensGeometry,
}

impl Radial {
    /// The warp of `params` on a photo of half-diagonal `half_diagonal`, the
    /// slider read on `radius_sq_inv` (each caller's own, as before).
    pub fn new(params: &GeometryParams, half_diagonal: f64, radius_sq_inv: f64) -> Self {
        let k = [
            params.lens_dist_k1 as f64,
            params.lens_dist_k2 as f64,
            params.lens_dist_k3 as f64,
        ];
        let lens = (params.lens_distortion_enabled && k.iter().any(|t| t.abs() > 1e-6)).then_some(
            LensTerms {
                k,
                ptlens: params.lens_model == 1,
                amount: (params.lens_distortion_amount as f64) * crate::mods::lens_units::GAIN,
            },
        );
        let user_k = (params.distortion as f64 / 100.0) * 2.5;
        Self {
            lens,
            user_k: (user_k.abs() > 1e-5).then_some(user_k),
            radius_sq_inv,
            half_diagonal,
            geometry: params.lens_geometry,
        }
    }

    pub fn has_lens(&self) -> bool {
        self.lens.is_some()
    }

    pub fn has_user(&self) -> bool {
        self.user_k.is_some()
    }

    /// Whether the warp moves anything, and so may need a crop.
    pub fn is_active(&self) -> bool {
        self.has_lens() || self.has_user()
    }

    /// The profile's source radius over the output radius at `ru` pixels from
    /// the centre; none at the centre or with no profile.
    pub fn lens_scale_at(&self, ru: f64) -> Option<f64> {
        let lens = self.lens?;
        if ru <= 1e-6 {
            return None;
        }
        let ru_norm = ru / self.half_diagonal;
        let ru_norm2 = ru_norm * ru_norm;
        let [lk1, lk2, lk3] = lens.k;
        let rd_norm = if lens.ptlens {
            let (a, b, c) = (lk1, lk2, lk3);
            let d = 1.0 - a - b - c;
            ru_norm * (a * ru_norm2 * ru_norm + b * ru_norm2 + c * ru_norm + d)
        } else {
            ru_norm
                * (1.0
                    + lk1 * ru_norm2
                    + lk2 * (ru_norm2 * ru_norm2)
                    + lk3 * (ru_norm2 * ru_norm2 * ru_norm2))
        };
        let effective_r_norm = ru_norm + (rd_norm - ru_norm) * lens.amount;
        Some(effective_r_norm / ru_norm)
    }

    /// [`Self::lens_scale_at`] of the point `(dx, dy)` from the centre.
    pub fn lens_scale(&self, dx: f64, dy: f64) -> Option<f64> {
        self.lens_scale_at((dx * dx + dy * dy).sqrt())
    }

    /// The slider's source radius over the output radius at `(dx, dy)` from
    /// the centre; 1 with the slider at zero.
    pub fn user_scale(&self, dx: f64, dy: f64) -> f64 {
        self.user_k.map_or(1.0, |k| {
            let r2_norm = (dx * dx + dy * dy) * self.radius_sq_inv;
            1.0 + k * r2_norm
        })
    }

    /// The output radius over the source radius the profile maps to `(dx, dy)`:
    /// [`Self::lens_scale`] undone by Newton's method.
    pub fn lens_unscale(&self, dx: f64, dy: f64) -> Option<f64> {
        let lens = self.lens?;
        let rd = (dx * dx + dy * dy).sqrt();
        if rd <= 1e-6 {
            return None;
        }
        let hd = self.half_diagonal;
        let [lk1, lk2, lk3] = lens.k;
        let mut ru = rd;
        for _ in 0..8 {
            let ru_norm = ru / hd;
            let ru_norm2 = ru_norm * ru_norm;

            let (f_val, f_prime) = if lens.ptlens {
                let (a, b, c) = (lk1, lk2, lk3);
                let d = 1.0 - a - b - c;
                let poly = a * ru_norm2 * ru_norm + b * ru_norm2 + c * ru_norm + d;
                let val = ru * poly;
                let prime =
                    4.0 * a * ru_norm2 * ru_norm + 3.0 * b * ru_norm2 + 2.0 * c * ru_norm + d;
                (val, prime)
            } else {
                let poly = 1.0
                    + lk1 * ru_norm2
                    + lk2 * (ru_norm2 * ru_norm2)
                    + lk3 * (ru_norm2 * ru_norm2 * ru_norm2);
                let val = ru * poly;
                let poly_prime = 2.0 * lk1 * ru_norm
                    + 4.0 * lk2 * ru_norm2 * ru_norm
                    + 6.0 * lk3 * (ru_norm2 * ru_norm2) * ru_norm;
                (val, poly + ru_norm * poly_prime)
            };

            let g_val = ru + (f_val - ru) * lens.amount - rd;
            let g_prime = 1.0 + (f_prime - 1.0) * lens.amount;
            if g_prime.abs() < 1e-7 {
                break;
            }
            let delta = g_val / g_prime;
            ru -= delta;
            if delta.abs() < 1e-4 {
                break;
            }
        }
        Some(ru / rd)
    }

    /// The output radius over the source radius the slider maps to `(dx, dy)`.
    pub fn user_unscale(&self, dx: f64, dy: f64) -> Option<f64> {
        let k = self.user_k?;
        let r_distorted = (dx * dx + dy * dy).sqrt();
        if r_distorted <= 1e-6 {
            return None;
        }
        let r_straight = solve_generic_distortion_inv(r_distorted, k * self.radius_sq_inv);
        Some(r_straight / r_distorted)
    }

    /// The whole warp's source radius over the output radius at `radius`, the
    /// two parts composed in this edit's order. Upstream's `radial_factor`.
    pub fn factor(&self, radius: f64) -> f64 {
        let lens_at = |r: f64| self.lens_scale_at(r).unwrap_or(1.0);
        if self.geometry.distortion_first() {
            // RapidRAW f9d95eaa7: src-tauri/src/image_processing.rs
            let user = self.user_scale(radius, 0.0);
            user * lens_at(radius * user)
        } else {
            let lens = lens_at(radius);
            lens * self.user_scale(radius * lens, 0.0)
        }
    }
}

/// The radius `r` with `r + k·r³ = r_target`, by Newton's method.
fn solve_generic_distortion_inv(r_target: f64, k_scaled: f64) -> f64 {
    if k_scaled.abs() < 1e-9 {
        return r_target;
    }

    let mut r = r_target;
    for _ in 0..10 {
        let r2 = r * r;
        let val = k_scaled * r2 * r + r - r_target;
        let slope = 3.0 * k_scaled * r2 + 1.0;

        if slope.abs() < 1e-9 {
            break;
        }
        let delta = val / slope;
        r -= delta;
        if delta.abs() < 1e-6 {
            break;
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_processing::{
        get_geometry_params_from_json, inverse_transform_point, unwarp_image_geometry,
        warp_image_geometry,
    };
    use serde_json::json;

    const BEFORE: Rule = Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone;

    fn edit() -> serde_json::Value {
        json!({
            "lensDistortionParams": { "k1": -0.03, "k2": 0.004, "k3": 0.0, "model": 0 },
            "transformDistortion": 30,
        })
    }

    /// A new edit reads the profile at the radius the slider moved the point
    /// to (RapidRAW f9d95eaa7); one saved before reads it first.
    #[test]
    fn a_new_edit_takes_the_slider_before_the_profile() {
        let (cx, cy) = (60.0, 40.0);
        let radial = |rule| {
            let params = get_geometry_params_from_json(&edit(), rule);
            Radial::new(&params, f64::hypot(cx, cy), 1.0 / (cx * cx + cy * cy))
        };
        let (new, old) = (radial(Rule::LATEST), radial(BEFORE));
        for r in [10.0, 40.0, 72.0] {
            let user = new.user_scale(r, 0.0);
            let lens = |r: f64| new.lens_scale_at(r).unwrap();
            assert!((new.factor(r) - user * lens(r * user)).abs() < 1e-12);
            assert!((old.factor(r) - lens(r) * new.user_scale(r * lens(r), 0.0)).abs() < 1e-12);
        }
        assert!((new.factor(72.0) - old.factor(72.0)).abs() > 1e-3);
    }

    /// In a new edit the warp, its inverse and the point map compose the two
    /// in the same order: an image of its own coordinates warps to the points
    /// the point map gives, and comes back where it was.
    #[test]
    fn the_warp_its_inverse_and_the_point_map_agree_in_a_new_edit() {
        let (w, h) = (120u32, 80u32);
        let coords = image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_fn(w, h, |x, y| {
            image::Rgb([x as f32, y as f32, 0.0])
        }));
        let params = get_geometry_params_from_json(&edit(), Rule::LATEST);
        let warped = warp_image_geometry(&coords, params.clone()).into_rgb32f();
        let mut moved = 0.0f64;
        for (x, y) in [(10, 10), (60, 40), (100, 20), (110, 70), (30, 60)] {
            let [sx, sy, _] = warped.get_pixel(x, y).0;
            let (px, py) = inverse_transform_point(
                x as f64,
                y as f64,
                w as f64,
                h as f64,
                &edit(),
                Rule::LATEST,
            );
            assert!(
                (sx as f64 - px).abs() < 0.02 && (sy as f64 - py).abs() < 0.02,
                "({x}, {y}): warp ({sx}, {sy}), point map ({px}, {py})"
            );
            let (ox, oy) =
                inverse_transform_point(x as f64, y as f64, w as f64, h as f64, &edit(), BEFORE);
            moved = moved.max((px - ox).hypot(py - oy));
        }
        assert!(moved > 0.3, "the order moves the picture: {moved}");
        let back = unwarp_image_geometry(&warped.into(), params).into_rgb32f();
        for (x, y) in [(30, 30), (60, 40), (90, 50)] {
            let [bx, by, _] = back.get_pixel(x, y).0;
            assert!(
                (bx - x as f32).abs() < 0.3 && (by - y as f32).abs() < 0.3,
                "({x}, {y}): back at ({bx}, {by})"
            );
        }
    }
}
