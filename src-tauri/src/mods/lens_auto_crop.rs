//! The zoom that keeps a lens-corrected or Distortion-warped photo free of
//! black edges.
//!
//! RapidRAW 1.6.6 read the warp at eight points of the frame (the corners and
//! the middle of each edge) and zoomed by the largest stretch it found. That
//! reads the warp at the frame's edge instead of solving for the zoom, so it
//! zooms in too far on a barrel correction (at a barrel term of 0.15, 1.150
//! where 1.124 is enough), and it misses a mustache profile whose stretch
//! peaks between those points, leaving black slivers along the edges.
//!
//! RapidRAW f9d95eaa7 (`src-tauri/src/image_processing.rs`,
//! `WarpModel::compute_auto_crop_scale`) solves it instead: a table of how far
//! out each output radius reaches in the photo, and for 65 distances from the
//! centre to the frame's edge, the output radius that first reaches it. Edits
//! made since the lens rule (`highlight_rule::Rule::exact_lens_geometry`) take
//! it; edits saved before keep the eight points.

use crate::image_processing::GeometryParams;
use crate::mods::lens_radial::{LensGeometry, Radial};

/// The zoom of `params` on a `width` x `height` photo: 1 when nothing needs
/// cropping, otherwise just past the largest stretch.
pub fn scale(params: &GeometryParams, width: f32, height: f32) -> f64 {
    let cx = (width / 2.0) as f64;
    let cy = (height / 2.0) as f64;
    let half_diagonal = (cx * cx + cy * cy).sqrt();
    let radial = Radial::new(params, half_diagonal, 1.0 / (cx * cx + cy * cy));
    if !radial.is_active() {
        return 1.0;
    }
    match radial.geometry {
        LensGeometry::Legacy => eight_points(&radial, cx, cy),
        LensGeometry::Exact => exact(cx, cy, |r| radial.factor(r)),
    }
}

/// RapidRAW 1.6.6's: the largest stretch at the corners and the middle of
/// each edge.
fn eight_points(radial: &Radial, cx: f64, cy: f64) -> f64 {
    let (width, height) = (2.0 * cx, 2.0 * cy);
    let sample_points: [(f64, f64); 8] = [
        (cx, 0.0),
        (cx, height),
        (0.0, cy),
        (width, cy),
        (0.0, 0.0),
        (width, 0.0),
        (0.0, height),
        (width, height),
    ];

    let mut max_scale: f64 = 1.0;
    for &(px, py) in &sample_points {
        let dx = px - cx;
        let dy = py - cy;
        let ru = (dx * dx + dy * dy).sqrt();
        if ru < 1e-6 {
            continue;
        }

        let mut mapped_dx = dx;
        let mut mapped_dy = dy;
        if let Some(scale) = radial.lens_scale(dx, dy) {
            mapped_dx *= scale;
            mapped_dy *= scale;
        }
        if radial.has_user() {
            let f = radial.user_scale(mapped_dx, mapped_dy);
            mapped_dx *= f;
            mapped_dy *= f;
        }

        let mapped_ru = (mapped_dx * mapped_dx + mapped_dy * mapped_dy).sqrt();
        max_scale = max_scale.max(mapped_ru / ru);
    }

    if max_scale > 1.0 {
        max_scale * 1.002
    } else {
        max_scale
    }
}

// RapidRAW f9d95eaa7: src-tauri/src/image_processing.rs
/// The exact zoom for a radial warp whose source radius over output radius is
/// `radial_factor`, on a frame of half-width `cx` and half-height `cy`.
pub fn exact(cx: f64, cy: f64, radial_factor: impl Fn(f64) -> f64) -> f64 {
    const RADIUS_STEPS: usize = 512;
    const BORDER_SAMPLES: usize = 64;

    let half_diagonal = cx.hypot(cy);
    let mut furthest = 0.0f64;
    let reach: Vec<(f64, f64)> = (0..=RADIUS_STEPS)
        .map(|i| {
            let radius = half_diagonal * i as f64 / RADIUS_STEPS as f64;
            furthest = furthest.max(radius * radial_factor(radius));
            (radius, furthest)
        })
        .collect();

    let shortest = cx.min(cy);
    let scale = (0..=BORDER_SAMPLES)
        .filter_map(|j| {
            let border = shortest + (half_diagonal - shortest) * j as f64 / BORDER_SAMPLES as f64;
            let i = reach.partition_point(|&(_, source)| source < border);
            let ((r0, s0), (r1, s1)) = (*reach.get(i.checked_sub(1)?)?, *reach.get(i)?);
            Some(border / (r0 + (border - s0) / (s1 - s0) * (r1 - r0)))
        })
        .fold(1.0f64, f64::max);

    if scale > 1.0 { scale * 1.002 } else { 1.0 }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::image_processing::{
        get_geometry_params_from_json, inverse_transform_point, unwarp_image_geometry,
        warp_image_geometry,
    };
    use crate::mods::highlight_rule::Rule;
    use serde_json::json;

    /// The rule of an edit saved before the lens rule.
    const BEFORE: Rule = Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone;

    /// An image's values, each to five significant digits, as one FNV-1a hash
    /// (as `lens_builtin`'s pinned warps).
    fn digest(image: &image::DynamicImage) -> u64 {
        let text: String = (image.to_rgb32f().iter())
            .map(|v| format!("{v:.4e},"))
            .collect();
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
    }

    fn gradient(w: u32, h: u32) -> image::DynamicImage {
        image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_fn(w, h, |x, y| {
            image::Rgb([
                x as f32 / w as f32,
                y as f32 / h as f32,
                (x + y) as f32 / (w + h) as f32,
            ])
        }))
    }

    /// A mustache profile whose stretch peaks at 0.7 of the half-diagonal,
    /// between the eight points 1.6.6 read on a 3:2 frame (0.55, 0.83 and 1).
    fn mustache() -> serde_json::Value {
        json!({ "lensDistortionParams": { "k1": 0.0392, "k2": -0.04, "k3": 0.0, "model": 0 } })
    }

    /// The smallest zoom with every output point of the frame inside the
    /// photo, by brute force: rays through 401 points of each of the top
    /// and right edges of a quarter frame (the corner included; the warp is
    /// radial, so a quarter is all of it), 1,000 points on each ray, and
    /// bisection on the zoom.
    pub(crate) fn dense_scale(cx: f64, cy: f64, factor: impl Fn(f64) -> f64) -> f64 {
        let border: Vec<(f64, f64)> = (0..=400)
            .flat_map(|i| {
                let t = i as f64 / 400.0;
                [(cx * t, cy), (cx, cy * t)]
            })
            .collect();
        let inside = |zoom: f64| {
            border.iter().all(|&(bx, by)| {
                (1..=1000).all(|i| {
                    let t = i as f64 / 1000.0 / zoom;
                    let f = factor(t * bx.hypot(by));
                    (t * f * bx).abs() <= cx + 1e-9 && (t * f * by).abs() <= cy + 1e-9
                })
            })
        };
        if inside(1.0) {
            return 1.0;
        }
        let (mut low, mut high) = (1.0, 4.0);
        for _ in 0..40 {
            let mid = (low + high) / 2.0;
            if inside(mid) { high = mid } else { low = mid }
        }
        high
    }

    /// Edits saved before the lens rule keep their framing and pixels: the
    /// warp, its inverse and the point map, pinned before the port.
    #[test]
    fn an_edit_saved_before_keeps_its_framing_and_pixels() {
        let image = gradient(60, 40);
        let cases = [
            (
                "barrel, Distortion +30",
                json!({ "lensDistortionParams": { "k1": -0.02, "k2": 0.004, "k3": 0.0, "model": 0 }, "transformDistortion": 30 }),
                [16_781_966_457_420_064_463, 5_505_897_010_194_914_483],
                (48.026084, 8.463306),
            ),
            (
                "pincushion, Distortion -40",
                json!({ "lensDistortionParams": { "k1": 0.03, "k2": 0.0, "k3": 0.0, "model": 0 }, "transformDistortion": -40 }),
                [6_076_588_636_092_586_871, 1_988_160_497_240_866_106],
                (36.611460, 15.768666),
            ),
            (
                "ptlens, Distortion +20",
                json!({ "lensDistortionParams": { "k1": -0.01, "k2": 0.03, "k3": -0.03, "model": 1 }, "transformDistortion": 20 }),
                [10_173_482_539_302_749_953, 14_177_699_184_554_225_463],
                (49.184196, 7.722114),
            ),
            (
                "mustache",
                json!({ "lensDistortionParams": { "k1": -0.05, "k2": 0.06, "k3": 0.0, "model": 0 } }),
                [5_243_643_354_792_211_796, 13_572_485_626_549_733_139],
                (53.893824, 4.707953),
            ),
            (
                "Distortion -50 alone",
                json!({ "transformDistortion": -50 }),
                [17_661_787_070_721_260_493, 6_727_248_443_023_360_654],
                (33.822115, 17.553846),
            ),
        ];
        for (name, edit, want, point) in cases {
            let params = get_geometry_params_from_json(&edit, BEFORE);
            let warped = warp_image_geometry(&image, params.clone());
            let back = unwarp_image_geometry(&warped, params);
            assert_eq!([digest(&warped), digest(&back)], want, "{name}");
            let (x, y) = inverse_transform_point(55.0, 4.0, 60.0, 40.0, &edit, BEFORE);
            assert!(
                (x - point.0).abs() < 1e-4 && (y - point.1).abs() < 1e-4,
                "{name}: ({x}, {y})"
            );
        }
    }

    /// The share of a warped white frame's pixels left black (sampled outside
    /// the photo).
    fn black_share(edit: &serde_json::Value, rule: Rule) -> f64 {
        let white = image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_pixel(
            600,
            400,
            image::Rgb([1.0, 1.0, 1.0]),
        ));
        let warped = warp_image_geometry(&white, get_geometry_params_from_json(edit, rule));
        let warped = warped.to_rgb32f();
        let black = warped.pixels().filter(|p| p.0[1] < 0.5).count();
        black as f64 / (600.0 * 400.0)
    }

    /// A new edit with a mustache profile has no black edge; 1.6.6's eight
    /// points left slivers on it.
    #[test]
    fn a_new_edit_has_no_black_edge_on_a_mustache_profile() {
        assert!(
            black_share(&mustache(), BEFORE) > 0.0,
            "1.6.6 leaves slivers"
        );
        assert_eq!(black_share(&mustache(), Rule::LATEST), 0.0);
        let mut slider = mustache();
        slider["transformDistortion"] = json!(-30);
        assert_eq!(black_share(&slider, Rule::LATEST), 0.0, "with the slider");
    }

    /// The exact crop is never short of the dense scan, and at most its 0.2%
    /// margin over it (and a hundredth of a percent for its table's linear
    /// interpolation), on barrel, pincushion, mustache and ptlens profiles,
    /// with and without the slider.
    #[test]
    fn the_crop_is_no_larger_than_the_dense_scan_says() {
        let lenses = [
            json!({ "k1": -0.03, "k2": 0.0, "k3": 0.0, "model": 0 }),
            json!({ "k1": 0.025, "k2": 0.0, "k3": 0.0, "model": 0 }),
            json!({ "k1": 0.0392, "k2": -0.04, "k3": 0.0, "model": 0 }),
            json!({ "k1": -0.05, "k2": 0.06, "k3": 0.0, "model": 0 }),
            json!({ "k1": -0.01, "k2": 0.03, "k3": -0.03, "model": 1 }),
        ];
        for lens in lenses {
            for slider in [0, 25, -25] {
                let edit = json!({ "lensDistortionParams": lens, "transformDistortion": slider });
                let params = get_geometry_params_from_json(&edit, Rule::LATEST);
                let (w, h) = (600.0f32, 400.0f32);
                let zoom = scale(&params, w, h);
                let (cx, cy) = (300.0, 200.0);
                let radial = Radial::new(&params, f64::hypot(cx, cy), 1.0 / (cx * cx + cy * cy));
                let dense = dense_scale(cx, cy, |r| radial.factor(r));
                assert!(
                    zoom >= dense - 1e-6 && zoom <= dense * 1.0021,
                    "{lens} slider {slider}: {zoom} against {dense}"
                );
            }
        }
    }
}
