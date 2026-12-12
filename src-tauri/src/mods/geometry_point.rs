//! Where a point of the displayed photo comes from in the photo's own pixels,
//! and back. Ours, around 1.6.6's `inverse_transform_point`.
//!
//! The displayed photo is the photo after the geometry warp (lens correction,
//! perspective, the Transform sliders), the quarter turns, the flips and the
//! straightening, before the crop: the frame masks, spots and strokes are
//! drawn in. [`ToRaw::raw`] is the renderer's own map, the one
//! `warp_image_geometry` samples with, moved here unchanged from
//! `inverse_transform_point` (now a wrapper over it). [`ToRaw::displayed`]
//! goes the other way by solving that same map, so both directions are one
//! definition and agree to a thousandth of a pixel.
// RapidRAW 26dbfbaf9: src-tauri/src/render/geometry.rs (`WarpModel::raw_point`,
// `warped_point`: the exact warp, solved for the way back), on our warp.

use std::borrow::Cow;

use argentum_engine::rm_lens_builtin::LensMap;
use nalgebra::{Matrix3, Vector3};
use serde_json::Value;

use crate::image_processing::{
    GeometryParams, build_transform_matrices, get_geometry_params_from_json,
};
use crate::mods::highlight_rule::Rule;
use crate::mods::lens_auto_crop;
use crate::mods::lens_radial::Radial;

/// A point, in pixels.
pub type Point = (f64, f64);

/// The quarter turns, flips and straightening of an edit, on a displayed photo
/// of `displayed` pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Turns and flips as the render makes them, pixel for pixel (a flip sends
    /// pixel `x` to `w - 1 - x`); 1.6.6's map, which point offsets were
    /// built on, sends it to `w - x`.
    exact: bool,
    steps: u8,
    flip_h: bool,
    flip_v: bool,
    rotation_deg: f64,
    displayed: Point,
}

impl Frame {
    /// 1.6.6's frame: a flip or turn sends pixel `x` to `w - x`.
    pub fn of(adjustments: &Value, displayed: Point) -> Self {
        Self {
            exact: false,
            steps: (adjustments
                .get("orientationSteps")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                % 4) as u8,
            flip_h: adjustments
                .get("flipHorizontal")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            flip_v: adjustments
                .get("flipVertical")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            rotation_deg: adjustments
                .get("rotation")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            displayed,
        }
    }

    /// The frame the render makes: a flip or turn sends pixel `x` to `w - 1 - x`.
    pub fn exact(adjustments: &Value, displayed: Point) -> Self {
        Self {
            exact: true,
            ..Self::of(adjustments, displayed)
        }
    }

    /// One pixel less from the far edge in [`Self::exact`].
    fn edge(&self) -> f64 {
        if self.exact { 1.0 } else { 0.0 }
    }

    /// The displayed size of a photo of `raw` pixels, turned `adjustments`' quarter turns.
    pub fn displayed_size(adjustments: &Value, raw: Point) -> Point {
        let steps = adjustments
            .get("orientationSteps")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if steps % 2 == 1 { (raw.1, raw.0) } else { raw }
    }

    /// The size of the warped photo before its quarter turns.
    pub fn warped_size(&self) -> Point {
        if self.steps % 2 == 1 {
            (self.displayed.1, self.displayed.0)
        } else {
            self.displayed
        }
    }

    /// A displayed point on the warped photo, before its turns, flips and
    /// straightening: 1.6.6's `inverse_transform_point`, first half.
    pub fn to_warped(self, (mut x, mut y): Point) -> Point {
        let (mut curr_w, mut curr_h) = self.displayed;
        if self.rotation_deg.abs() > 1e-5 {
            let cx = curr_w / 2.0;
            let cy = curr_h / 2.0;
            let theta_rad = -self.rotation_deg * std::f64::consts::PI / 180.0;
            let cos_t = theta_rad.cos();
            let sin_t = theta_rad.sin();

            let dx = x - cx;
            let dy = y - cy;
            x = cx + dx * cos_t - dy * sin_t;
            y = cy + dx * sin_t + dy * cos_t;
        }
        let edge = self.edge();
        if self.flip_h {
            x = curr_w - edge - x;
        }
        if self.flip_v {
            y = curr_h - edge - y;
        }
        let inverse_steps = (4 - self.steps) % 4;
        for _ in 0..inverse_steps {
            let new_x = curr_h - edge - y;
            let new_y = x;
            x = new_x;
            y = new_y;
            std::mem::swap(&mut curr_w, &mut curr_h);
        }
        (x, y)
    }

    /// [`Self::to_warped`] the other way: a point of the warped photo turned,
    /// flipped and straightened as the render does it.
    pub fn to_displayed(self, (mut x, mut y): Point) -> Point {
        let (mut curr_w, mut curr_h) = self.warped_size();
        let edge = self.edge();
        for _ in 0..self.steps {
            let new_x = curr_h - edge - y;
            let new_y = x;
            x = new_x;
            y = new_y;
            std::mem::swap(&mut curr_w, &mut curr_h);
        }
        if self.flip_h {
            x = curr_w - edge - x;
        }
        if self.flip_v {
            y = curr_h - edge - y;
        }
        if self.rotation_deg.abs() > 1e-5 {
            let cx = curr_w / 2.0;
            let cy = curr_h / 2.0;
            let theta_rad = self.rotation_deg * std::f64::consts::PI / 180.0;
            let (sin_t, cos_t) = theta_rad.sin_cos();
            let dx = x - cx;
            let dy = y - cy;
            x = cx + dx * cos_t - dy * sin_t;
            y = cy + dx * sin_t + dy * cos_t;
        }
        (x, y)
    }
}

/// The geometry warp of an edit, read once for many points: a point of the
/// warped photo to the photo's own pixel it shows.
pub struct Unwarp {
    inv: Matrix3<f32>,
    cx: f64,
    cy: f64,
    radial: Radial,
    auto_crop_scale: f64,
    builtin: Option<LensMap<'static>>,
}

impl Unwarp {
    /// The warp of `adjustments` (an edit under `rule`) on a warped photo of `size` pixels.
    pub fn new(adjustments: &Value, rule: Rule, size: Point) -> Self {
        Self::of(&get_geometry_params_from_json(adjustments, rule), size)
    }

    fn of(params: &GeometryParams, (w, h): Point) -> Self {
        let (width, height) = (w as f32, h as f32);
        let (forward_transform, cx_f32, cy_f32, hd) =
            build_transform_matrices(params, width, height);
        let cx = cx_f32 as f64;
        let cy = cy_f32 as f64;
        // The camera's built-in correction, its map made once: the same one each
        // point made for itself before.
        let builtin = params.lens_builtin.as_ref().map(|b| {
            let map = b.map(width, height);
            LensMap {
                lens: Cow::Owned(map.lens.into_owned()),
                amounts: map.amounts,
                centre: map.centre,
                half: map.half,
                fill: map.fill,
            }
        });
        Self {
            inv: forward_transform
                .try_inverse()
                .unwrap_or(Matrix3::identity()),
            cx,
            cy,
            radial: Radial::new(params, hd, 1.0 / (cx * cx + cy * cy)),
            auto_crop_scale: lens_auto_crop::scale(params, width, height),
            builtin,
        }
    }

    /// 1.6.6's `inverse_transform_point`, second half; `None` where the
    /// perspective sends the point to infinity.
    pub fn raw(&self, (x, y): Point) -> Option<Point> {
        let (cx, cy) = (self.cx, self.cy);
        let vec = self.inv * Vector3::new(x as f32, y as f32, 1.0);
        if vec.z.abs() <= 1e-6 {
            return None;
        }
        let inv_z = 1.0 / (vec.z as f64);
        let mut src_x = (vec.x as f64) * inv_z;
        let mut src_y = (vec.y as f64) * inv_z;

        // Argentum: the profile's distortion and the Distortion slider (mods/lens_radial.rs).
        let radial = &self.radial;
        if self.auto_crop_scale > 1.0 {
            src_x = cx + (src_x - cx) / self.auto_crop_scale;
            src_y = cy + (src_y - cy) / self.auto_crop_scale;
        }

        // Argentum: the Distortion slider, before the profile in new edits
        // and after it in edits saved before (mods/lens_radial.rs).
        let distort = |src_x: &mut f64, src_y: &mut f64| {
            if radial.has_user() {
                let dx = *src_x - cx;
                let dy = *src_y - cy;
                let f = radial.user_scale(dx, dy);
                *src_x = cx + (dx * f);
                *src_y = cy + (dy * f);
            }
        };
        let distortion_first = radial.geometry.distortion_first();
        if distortion_first {
            distort(&mut src_x, &mut src_y);
        }

        if let Some(scale) = radial.lens_scale(src_x - cx, src_y - cy) {
            src_x = cx + ((src_x - cx) * scale);
            src_y = cy + ((src_y - cy) * scale);
        }

        // Argentum: the camera's built-in correction (mods/lens_builtin.rs).
        if let Some(map) = &self.builtin {
            let [dx, dy] = map.forward((src_x - cx) as f32, (src_y - cy) as f32);
            src_x = cx + dx as f64;
            src_y = cy + dy as f64;
        }

        if !distortion_first {
            distort(&mut src_x, &mut src_y);
        }

        Some((src_x, src_y))
    }
}

/// An edit's whole map from the displayed photo to the photo's own pixels,
/// read once for many points.
pub struct ToRaw {
    pub frame: Frame,
    unwarp: Unwarp,
}

/// How close [`ToRaw::displayed`] lands, in pixels of the photo.
const SOLVED_PX: f64 = 1e-3;
/// The step of the slopes [`ToRaw::displayed`] follows, in displayed pixels.
const SLOPE_STEP_PX: f64 = 0.5;

impl ToRaw {
    /// The map of `adjustments` (an edit under `rule`) on a displayed photo of `displayed` pixels.
    pub fn new(adjustments: &Value, rule: Rule, displayed: Point) -> Self {
        Self::with_frame(adjustments, rule, Frame::of(adjustments, displayed))
    }

    /// As [`Self::new`], turned and flipped pixel for pixel as the render does ([`Frame::exact`]).
    pub fn exact(adjustments: &Value, rule: Rule, displayed: Point) -> Self {
        Self::with_frame(adjustments, rule, Frame::exact(adjustments, displayed))
    }

    fn with_frame(adjustments: &Value, rule: Rule, frame: Frame) -> Self {
        Self {
            unwarp: Unwarp::new(adjustments, rule, frame.warped_size()),
            frame,
        }
    }

    /// The photo's own pixel the displayed point `p` shows.
    pub fn raw(&self, p: Point) -> Point {
        let warped = self.frame.to_warped(p);
        self.unwarp.raw(warped).unwrap_or(warped)
    }

    /// The displayed point that shows the photo's own pixel `raw`: [`Self::raw`]
    /// solved by Newton's method from where the turns alone would put it.
    /// `None` when it does not settle (a point the warp sends off the photo).
    pub fn displayed(&self, raw: Point) -> Option<Point> {
        let mut p = self.frame.to_displayed(raw);
        for _ in 0..40 {
            let at = self.raw(p);
            let miss = (at.0 - raw.0, at.1 - raw.1);
            if miss.0.hypot(miss.1) < SOLVED_PX {
                return Some(p);
            }
            let h = SLOPE_STEP_PX;
            let (ax, ay) = (self.raw((p.0 + h, p.1)), self.raw((p.0 - h, p.1)));
            let (bx, by) = (self.raw((p.0, p.1 + h)), self.raw((p.0, p.1 - h)));
            let j = [
                [(ax.0 - ay.0) / (2.0 * h), (bx.0 - by.0) / (2.0 * h)],
                [(ax.1 - ay.1) / (2.0 * h), (bx.1 - by.1) / (2.0 * h)],
            ];
            let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            if det.abs() < 1e-12 || !det.is_finite() {
                return None;
            }
            let step = (
                (j[1][1] * miss.0 - j[0][1] * miss.1) / det,
                (-j[1][0] * miss.0 + j[0][0] * miss.1) / det,
            );
            p = (p.0 - step.0, p.1 - step.1);
            if !(p.0.is_finite() && p.1.is_finite()) {
                return None;
            }
        }
        None
    }
}

/// 1.6.6's `inverse_transform_point`: the photo's own pixel the displayed
/// point (`x`, `y`) of a `curr_w` x `curr_h` displayed photo shows.
pub fn to_raw_point(
    x: f64,
    y: f64,
    curr_w: f64,
    curr_h: f64,
    adjustments: &Value,
    rule: Rule,
) -> Point {
    ToRaw::new(adjustments, rule, (curr_w, curr_h)).raw((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const RULE: Rule = Rule::LATEST;

    fn warped_edit() -> Value {
        json!({
            "rotation": 7.5,
            "orientationSteps": 1,
            "flipHorizontal": true,
            "transformVertical": 18.0,
            "transformHorizontal": -9.0,
            "transformRotate": 2.0,
            "transformDistortion": 14.0,
            "transformScale": 92.0,
            "lensDistortionParams": { "k1": -0.06, "k2": 0.01, "k3": 0.0, "model": 0 },
        })
    }

    #[test]
    fn the_way_back_lands_on_the_same_displayed_point() {
        let edit = warped_edit();
        let displayed = Frame::displayed_size(&edit, (3000.0, 2000.0));
        let map = ToRaw::new(&edit, RULE, displayed);
        for (x, y) in [
            (500.0, 400.0),
            (1000.0, 1500.0),
            (1900.0, 2800.0),
            (100.0, 2900.0),
        ] {
            let raw = map.raw((x, y));
            let back = map.displayed(raw).expect("settles");
            assert!(
                (back.0 - x).hypot(back.1 - y) < 0.01,
                "({x}, {y}) came back at {back:?}"
            );
        }
    }

    #[test]
    fn the_frame_turns_back_exactly() {
        for steps in 0..4 {
            for flip in [false, true] {
                let edit =
                    json!({ "orientationSteps": steps, "flipVertical": flip, "rotation": -3.0 });
                let frame = Frame::exact(&edit, Frame::displayed_size(&edit, (600.0, 400.0)));
                let p = (123.0, 77.0);
                let back = frame.to_warped(frame.to_displayed(p));
                assert!(
                    (back.0 - p.0).hypot(back.1 - p.1) < 1e-9,
                    "{steps} {flip}: {back:?}"
                );
            }
        }
    }

    #[test]
    fn the_exact_frame_turns_and_flips_pixels_as_the_render_does() {
        use image::{DynamicImage, GenericImageView, Luma};
        let mut photo = image::GrayImage::new(7, 4);
        photo.put_pixel(1, 3, Luma([255]));
        for steps in 0..4u8 {
            for (flip_h, flip_v) in [(false, false), (true, false), (false, true), (true, true)] {
                let shown = crate::image_processing::apply_flip(
                    crate::image_processing::apply_coarse_rotation(
                        DynamicImage::ImageLuma8(photo.clone()),
                        steps,
                    ),
                    flip_h,
                    flip_v,
                );
                let lit = shown
                    .pixels()
                    .find(|(_, _, p)| p[0] == 255)
                    .map(|(x, y, _)| (x as f64, y as f64))
                    .unwrap();
                let edit = json!({ "orientationSteps": steps, "flipHorizontal": flip_h, "flipVertical": flip_v });
                let (w, h) = shown.dimensions();
                let frame = Frame::exact(&edit, (w as f64, h as f64));
                assert_eq!(frame.to_displayed((1.0, 3.0)), lit, "{edit}");
                assert_eq!(frame.to_warped(lit), (1.0, 3.0), "{edit}");
            }
        }
    }

    #[test]
    fn the_moved_map_is_what_inverse_transform_point_gave() {
        // Its values before the move (taken from 1.6.6's body, still in place then),
        // for this edit under today's rule and an older edit's: unchanged to the bit.
        let edit = warped_edit();
        let old_rule = Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone;
        let cases = [
            (
                RULE,
                (700.0, 1200.0),
                (0x40937c1fb18a9d54_u64, 0x4085a8fe34b11796_u64),
            ),
            (
                old_rule,
                (1500.0, 300.0),
                (0x406b2e4cfc8d21f8, 0x4095cc351dc9b776),
            ),
        ];
        for (rule, (x, y), bits) in cases {
            let got =
                crate::image_processing::inverse_transform_point(x, y, 2000.0, 3000.0, &edit, rule);
            assert_eq!((got.0.to_bits(), got.1.to_bits()), bits);
        }
    }
}
