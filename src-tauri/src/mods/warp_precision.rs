//! Where the geometry warp samples, against the same map worked out in f64.
//!
//! `warp_image_geometry` is the one warp every render goes through (preview,
//! export, masks, effect maps). It once walked each row by adding the row's
//! step to the position of the pixel before, in f32: on a rotated 45 MP frame
//! the position was 2 px off by the right edge, while the point map
//! (`geometry_point.rs`) and the inverse warp, which work each point out on its
//! own, were not. This holds the warp to 0.05 px on a frame of that size.

use crate::image_processing::{
    build_transform_matrices, get_geometry_params_from_json, warp_image_geometry,
};
use crate::mods::highlight_rule::Rule;
use crate::mods::lens_radial::Radial;
use rayon::prelude::*;

const BUDGET_PX: f64 = 0.05;

/// A 45 MP frame: its width is where a row's drift was largest.
const SIZE: (u32, u32) = (8192, 5464);

/// An image whose pixels hold their own coordinates: warped, each pixel reads
/// the position it was sampled at.
fn coordinates((w, h): (u32, u32)) -> image::DynamicImage {
    let mut raw = vec![0.0f32; (w * h * 3) as usize];
    raw.par_chunks_exact_mut(w as usize * 3)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                px[0] = x as f32;
                px[1] = y as f32;
            }
        });
    image::DynamicImage::ImageRgb32F(image::Rgb32FImage::from_vec(w, h, raw).expect("the size"))
}

/// The furthest the warp of `edit` samples from the f64 map, in pixels, over
/// every eighth row of a `SIZE` frame, and how many pixels were compared.
fn furthest_off(edit: &serde_json::Value) -> (f64, usize) {
    let (w, h) = SIZE;
    let params = get_geometry_params_from_json(edit, Rule::LATEST);
    let (forward, cx, cy, half_diagonal) = build_transform_matrices(&params, w as f32, h as f32);
    let inv = forward.try_inverse().expect("an invertible transform");
    let m = |r: usize, c: usize| f64::from(inv[(r, c)]);
    let (cx, cy) = (f64::from(cx), f64::from(cy));
    let radial = Radial::new(&params, half_diagonal, 1.0 / (cx * cx + cy * cy));
    let crop_zoom = crate::mods::lens_auto_crop::scale(&params, w as f32, h as f32).max(1.0);

    let warped = warp_image_geometry(&coordinates(SIZE), params).into_rgb32f();
    (0..h)
        .into_par_iter()
        .step_by(8)
        .map(|y| {
            let (mut worst, mut compared) = (0.0f64, 0usize);
            for x in 0..w {
                let (xf, yf) = (f64::from(x), f64::from(y));
                let z = m(2, 0) * xf + m(2, 1) * yf + m(2, 2);
                let sx = (m(0, 0) * xf + m(0, 1) * yf + m(0, 2)) / z;
                let sy = (m(1, 0) * xf + m(1, 1) * yf + m(1, 2)) / z;
                let (dx, dy) = ((sx - cx) / crop_zoom, (sy - cy) / crop_zoom);
                let scale = radial.lens_scale(dx, dy).unwrap_or(1.0);
                let (rx, ry) = (cx + dx * scale, cy + dy * scale);
                // Only where the warp reads the photo, clear of its edge.
                if rx < 1.0 || ry < 1.0 || rx > f64::from(w) - 2.5 || ry > f64::from(h) - 2.5 {
                    continue;
                }
                let [ox, oy, _] = warped.get_pixel(x, y).0;
                worst = worst.max((f64::from(ox) - rx).hypot(f64::from(oy) - ry));
                compared += 1;
            }
            (worst, compared)
        })
        .reduce(|| (0.0, 0), |a, b| (a.0.max(b.0), a.1 + b.1))
}

#[test]
fn a_rotated_photo_is_sampled_where_the_f64_map_says() {
    // Lensfun's Canon RF 24-105mm F4L IS USM at 24 mm, in the renderer's units.
    let lens =
        serde_json::json!({ "k1": 0.05994542, "k2": -0.11266884, "k3": 0.04734816, "model": 1 });
    let mut over = Vec::new();
    for degrees in [1.3, -7.7] {
        for with_lens in [false, true] {
            let mut edit = serde_json::json!({ "transformRotate": degrees });
            if with_lens {
                edit["lensDistortionParams"] = lens.clone();
            }
            let (worst, compared) = furthest_off(&edit);
            println!("rotate {degrees}, lens {with_lens}: {worst:.5} px over {compared} pixels");
            assert!(
                compared > 4_000_000,
                "rotate {degrees}: {compared} compared"
            );
            if worst >= BUDGET_PX {
                over.push(format!("rotate {degrees}, lens {with_lens}: {worst:.3} px"));
            }
        }
    }
    assert!(over.is_empty(), "over {BUDGET_PX} px: {over:?}");
}

/// Hand-run: the warp's time on a `SIZE` frame (median of 9) and a digest of
/// what it gives, for a photo with a lens profile only and for a rotated one.
/// The first digest must not change: nothing moves on a photo that is not
/// transformed.
///
/// ```text
/// cargo test --profile measure --lib mods::warp_precision::time_and_digest -- --ignored --exact --nocapture
/// ```
#[test]
#[ignore = "measurement"]
fn time_and_digest() {
    use std::hash::{Hash, Hasher};
    let lens =
        serde_json::json!({ "k1": 0.05994542, "k2": -0.11266884, "k3": 0.04734816, "model": 1 });
    let source = coordinates(SIZE);
    for (name, edit) in [
        (
            "lens only",
            serde_json::json!({ "lensDistortionParams": lens }),
        ),
        (
            "distortion slider only",
            serde_json::json!({ "transformDistortion": 30 }),
        ),
        ("rotate 1.3", serde_json::json!({ "transformRotate": 1.3 })),
        (
            "rotate 1.3 + lens",
            serde_json::json!({ "transformRotate": 1.3, "lensDistortionParams": lens }),
        ),
    ] {
        let params = get_geometry_params_from_json(&edit, Rule::LATEST);
        let mut times = Vec::new();
        let mut digest = 0u64;
        for _ in 0..9 {
            let started = std::time::Instant::now();
            let warped = warp_image_geometry(&source, params.clone());
            times.push(started.elapsed());
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            for v in warped.into_rgb32f().as_raw() {
                v.to_bits().hash(&mut hasher);
            }
            digest = hasher.finish();
        }
        times.sort();
        println!("{name}: median {:.1?}, digest {digest:016x}", times[4]);
    }
}
