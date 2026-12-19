//! Shake Reduction: sharpens a photo blurred by handheld camera shake.
//!
//! RapidRAW 1.7.3's, from `src-tauri/src/ai/shake_reduction.rs` (ed0b35bc2,
//! with b4dd01980 and 43c642976 at v1.7.3 b47d0f17): everything around the
//! model, unchanged. It runs from the Restore & Enlarge window, before Restore
//! and an enlargement; `super_resolution.rs` loads the model, runs its tiles
//! and saves the file, as it does for Restore.
//!
//! THE MODEL
//!
//! FFTformer (Kong et al., "Efficient Frequency Domain-based Transformer for
//! High-Quality Image Deblurring", CVPR 2023, github.com/kkkls/FFTformer, MIT)
//! trained on RealBlur-J (Rim et al., ECCV 2020, CC BY 4.0), fine-tuned and
//! exported to ONNX by RapidRAW (`fftformer_realblur_j_rapidraw_fp16.onnx`,
//! the half-precision file they made safe for DirectML). It takes 384 px
//! tiles of sRGB-like (gamma 2.2) values.
//!
//! WHAT IS AROUND IT
//!
//! Shake blur is many pixels wide, so the model runs at half size, where it
//! is half as wide and the work a quarter. The exposure is set so the
//! photo's whites sit where the training photos' did. Afterwards the source's
//! colour, its 16 px means and its local contrast are put back where the
//! model drifted from them, and only the model's correction is doubled back
//! up and added to the full-size photo, so the photo's own fine detail and
//! grain stay. Clipped highlights, which the model cannot read, keep the source.

use argentum_engine::colour::LUMA;
use image::Rgb32FImage;
use rayon::prelude::*;

use super::super_resolution::{decode_srgb_in_place, encode_srgb_in_place};

use crate::ai_processing::box_mean;
use crate::mods::denoise_grid::restore_low_frequencies;

/// The square tile the model is run on (their `SHAKE_REDUCTION_TILE.cs`).
pub const TILE: u32 = 384;
/// Capture sharpening's radius on a steadied photo: the camera's own radius
/// measured the blur that has now gone (their `SHARPEN_RADIUS`).
pub const SHARPEN_RADIUS: f32 = 1.0;

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
const GAMMA: f32 = 2.2;
const COLOUR_RADIUS: usize = 2;
const CONTRAST_RADIUS: usize = 8;
const HIGHLIGHT: f32 = 0.89;
const HIGHLIGHT_REACH: usize = 3;
const HIGHLIGHT_FEATHER: usize = 2;
const CATMULL_ROM: [f32; 4] = [-0.0703125, 0.8671875, 0.2265625, -0.0234375];
const WHITE: f32 = 0.4;
const WHITE_SHARE: f32 = 0.999;
const MIN_GAIN: f32 = 0.25;
const MAX_GAIN: f32 = 64.0;
const SAMPLE_STEP: usize = 7;

/// `source` steadied. `source` is the window's framed photo, sRGB-encoded
/// (`super_resolution::encode_for_reopening`); so is the result, same size.
/// `model` runs the network over a whole image and returns one the same size.
///
/// Their code works on the linear base; the photo is decoded to linear light
/// first and encoded back after, so every step sees what it saw there.
pub fn steady(
    source: &Rgb32FImage,
    model: impl FnOnce(&Rgb32FImage) -> anyhow::Result<Rgb32FImage>,
) -> anyhow::Result<Rgb32FImage> {
    let mut linear = source.clone();
    decode_srgb_in_place(&mut linear);
    let mut steadied = run(linear, model)?;
    encode_srgb_in_place(&mut steadied);
    Ok(steadied)
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs `run_shake_reduction`,
// with the base already linear floats and the model passed in.
fn run(
    mut source: Rgb32FImage,
    model: impl FnOnce(&Rgb32FImage) -> anyhow::Result<Rgb32FImage>,
) -> anyhow::Result<Rgb32FImage> {
    let full_width = source.width() as usize;
    let gain = exposure_gain(&source);
    let small = halve(&source);
    let (half_w, half_h) = small.dimensions();
    let encoded: Vec<f32> = small
        .as_raw()
        .par_iter()
        .map(|&v| (v * gain).clamp(0.0, 1.0).powf(1.0 / GAMMA))
        .collect();
    let encoded = Rgb32FImage::from_raw(half_w, half_h, encoded)
        .ok_or_else(|| anyhow::anyhow!("Shake reduction input does not match its dimensions"))?;

    let mut steadied = model(&encoded)?;
    if steadied.dimensions() != encoded.dimensions() {
        anyhow::bail!(
            "The Shake Reduction model returned {:?} for {:?}",
            steadied.dimensions(),
            encoded.dimensions()
        );
    }
    let half = (half_w as usize, half_h as usize);
    restore_colour(encoded.as_raw(), &mut steadied, half.0, half.1);
    restore_low_frequencies(&mut steadied, &encoded);
    keep_contrast(encoded.as_raw(), &mut steadied, half.0, half.1);
    drop(encoded);

    let ceiling = 1.0 / gain;
    steadied
        .par_iter_mut()
        .zip(small.as_raw().par_iter())
        // RapidRAW ad1d9c3ed: the power of a negative number is NaN; the steps above
        // can leave a value a little below 0.
        .for_each(|(v, &src)| *v = v.max(0.0).powf(GAMMA) * ceiling + (src - ceiling).max(0.0));
    restore_low_frequencies(&mut steadied, &small);
    let trust = highlight_trust(small.as_raw(), gain, half.0, half.1);
    let correction: Vec<f32> = steadied
        .as_raw()
        .par_chunks_exact(3)
        .zip(small.as_raw().par_chunks_exact(3))
        .zip(trust.par_iter())
        .flat_map_iter(|((s, b), &t)| (0..3).map(move |c| (s[c] - b[c]) * t))
        .collect();
    drop(steadied);
    add_doubled(&mut source, &correction, full_width, half);
    Ok(source)
}

fn luma(px: &[f32]) -> f32 {
    LUMA[0] * px[0] + LUMA[1] * px[1] + LUMA[2] * px[2]
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
fn exposure_gain(image: &Rgb32FImage) -> f32 {
    let mut peaks: Vec<f32> = image
        .as_raw()
        .par_chunks_exact(3)
        .step_by(SAMPLE_STEP)
        .map(|px| px[0].max(px[1]).max(px[2]))
        .collect();
    if peaks.is_empty() {
        return 1.0;
    }
    let at = ((peaks.len() - 1) as f32 * WHITE_SHARE) as usize;
    let (_, white, _) = peaks.select_nth_unstable_by(at, f32::total_cmp);
    (WHITE / white.max(f32::EPSILON)).clamp(MIN_GAIN, MAX_GAIN)
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
fn halve(image: &Rgb32FImage) -> Rgb32FImage {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (half_w, half_h) = (w.div_ceil(2), h.div_ceil(2));
    let src = image.as_raw();
    let mut out = vec![0.0f32; half_w * half_h * 3];
    out.par_chunks_exact_mut(half_w * 3)
        .enumerate()
        .for_each(|(y, row)| {
            let rows = [(2 * y).min(h - 1), (2 * y + 1).min(h - 1)];
            for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                for sy in rows {
                    for sx in [(2 * x).min(w - 1), (2 * x + 1).min(w - 1)] {
                        let at = (sy * w + sx) * 3;
                        for c in 0..3 {
                            px[c] += src[at + c] * 0.25;
                        }
                    }
                }
            }
        });
    Rgb32FImage::from_raw(half_w as u32, half_h as u32, out)
        .expect("halved buffer matches its shape")
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
fn doubling_taps(o: usize, len: usize) -> [(usize, f32); 4] {
    let i = (o / 2) as isize;
    let (start, flip) = if o.is_multiple_of(2) {
        (i - 2, true)
    } else {
        (i - 1, false)
    };
    std::array::from_fn(|k| {
        let at = (start + k as isize).clamp(0, len as isize - 1) as usize;
        (at, CATMULL_ROM[if flip { 3 - k } else { k }])
    })
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
/// Adds `src` (`half_w` x `half_h`), doubled with Catmull-Rom, to `dst`
/// (`w` wide).
fn add_doubled(dst: &mut [f32], src: &[f32], w: usize, (half_w, half_h): (usize, usize)) {
    let columns: Vec<_> = (0..w).map(|x| doubling_taps(x, half_w)).collect();
    let mut wide = vec![0.0f32; w * half_h * 3];
    wide.par_chunks_exact_mut(w * 3)
        .zip(src.par_chunks_exact(half_w * 3))
        .for_each(|(out, row)| {
            for (px, taps) in out.as_chunks_mut::<3>().0.iter_mut().zip(&columns) {
                for &(x, k) in taps {
                    for c in 0..3 {
                        px[c] += row[x * 3 + c] * k;
                    }
                }
            }
        });
    dst.par_chunks_exact_mut(w * 3)
        .enumerate()
        .for_each(|(y, out)| {
            for (row, k) in doubling_taps(y, half_h) {
                for (v, &add) in out.iter_mut().zip(&wide[row * w * 3..(row + 1) * w * 3]) {
                    *v += add * k;
                }
            }
        });
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
/// 1 where the model's correction is kept, falling to 0 around clipped light.
fn highlight_trust(small: &[f32], gain: f32, w: usize, h: usize) -> Vec<f32> {
    let clipped: Vec<f32> = small
        .par_chunks_exact(3)
        .map(|px| {
            ((px[0].max(px[1]).max(px[2]) * gain - HIGHLIGHT) / (1.0 - HIGHLIGHT)).clamp(0.0, 1.0)
        })
        .collect();
    let window = ((2 * HIGHLIGHT_REACH + 1) * (2 * HIGHLIGHT_REACH + 1)) as f32;
    let near: Vec<f32> = box_mean(&clipped, w, h, HIGHLIGHT_REACH)
        .par_iter()
        .map(|v| (v * window).min(1.0))
        .collect();
    box_mean(&near, w, h, HIGHLIGHT_FEATHER)
        .par_iter()
        .map(|v| 1.0 - v)
        .collect()
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
// Argentum: Rec. 709 luminance, the weights of the linear sRGB the window
// holds (theirs is their Rec. 2020 working space's).
fn restore_colour(source: &[f32], steadied: &mut [f32], w: usize, h: usize) {
    let drift: Vec<Vec<f32>> = (0..3)
        .map(|c| {
            let plane: Vec<f32> = source
                .par_chunks_exact(3)
                .zip(steadied.par_chunks_exact(3))
                .map(|(i, o)| (o[c] - luma(o)) - (i[c] - luma(i)))
                .collect();
            box_mean(&box_mean(&plane, w, h, COLOUR_RADIUS), w, h, COLOUR_RADIUS)
        })
        .collect();
    steadied
        .par_chunks_exact_mut(3)
        .enumerate()
        .for_each(|(i, px)| {
            for (v, drift) in px.iter_mut().zip(&drift) {
                *v = (*v - drift[i]).clamp(0.0, 1.0);
            }
        });
}

// RapidRAW 1.7.3: src-tauri/src/ai/shake_reduction.rs
fn local_contrast(plane: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mean = box_mean(plane, w, h, CONTRAST_RADIUS);
    let detail: Vec<f32> = plane
        .par_iter()
        .zip(&mean)
        .map(|(v, m)| (v - m) * (v - m))
        .collect();
    box_mean(&detail, w, h, CONTRAST_RADIUS)
}

// RapidRAW 1.7.3 (b4dd01980): src-tauri/src/ai/shake_reduction.rs
/// Where the model flattened local contrast (grain, fine texture), lean back
/// to the source by as much.
fn keep_contrast(source: &[f32], steadied: &mut [f32], w: usize, h: usize) {
    let before: Vec<f32> = source.par_chunks_exact(3).map(luma).collect();
    let after: Vec<f32> = steadied.par_chunks_exact(3).map(luma).collect();
    let (before, after) = (local_contrast(&before, w, h), local_contrast(&after, w, h));
    steadied
        .par_chunks_exact_mut(3)
        .zip(source.par_chunks_exact(3))
        .enumerate()
        .for_each(|(i, (px, src))| {
            let trust = (after[i] / before[i].max(1e-10)).min(1.0);
            for (v, &s) in px.iter_mut().zip(src) {
                *v = s + (*v - s) * trust;
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use argentum_engine::colour::srgb_encode;

    /// A photo with texture, gradients and a clipped patch, sRGB-encoded.
    fn photo(w: u32, h: u32) -> Rgb32FImage {
        Rgb32FImage::from_fn(w, h, |x, y| {
            let t = ((x as f32 * 0.37).sin() * (y as f32 * 0.23).cos()) * 0.15;
            let base = 0.2 + 0.5 * x as f32 / w as f32;
            if (20..40).contains(&x) && (10..30).contains(&y) {
                image::Rgb([1.0, 1.0, 1.0])
            } else {
                image::Rgb([base + t, (base * 0.8 + t).max(0.0), 0.3 + t])
            }
        })
    }

    fn worst(a: &Rgb32FImage, b: &Rgb32FImage) -> f32 {
        a.as_raw()
            .iter()
            .zip(b.as_raw())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_model_that_changes_nothing_leaves_the_photo_as_it_was() {
        let source = photo(161, 97);
        let mut seen = None;
        let out = steady(&source, |half| {
            seen = Some(half.dimensions());
            Ok(half.clone())
        })
        .unwrap();
        // Run at half size, rounded up.
        assert_eq!(seen, Some((81, 49)));
        assert_eq!(out.dimensions(), source.dimensions());
        assert!(worst(&out, &source) < 1e-4, "{}", worst(&out, &source));
    }

    // RapidRAW ad1d9c3ed: src-tauri/src/ai/shake_reduction.rs - the model's output can
    // come back a little below 0 in dark areas, and a negative number to the power
    // 2.2 is NaN, which renders black and spreads into blocks.
    #[test]
    fn a_model_that_answers_below_zero_in_the_dark_leaves_no_nan() {
        let source = Rgb32FImage::from_fn(200, 120, |x, y| {
            let v = if x < 100 {
                0.002
            } else {
                0.2 + 0.3 * y as f32 / 120.0
            };
            image::Rgb([v, v * 0.9, v * 0.8])
        });
        // A model that lights a dark picture in a checkerboard: the means are put
        // back after its output is clamped, which takes the dark squares below 0.
        let lights_the_dark = |half: &Rgb32FImage| {
            let mut out = half.clone();
            for (x, y, p) in out.enumerate_pixels_mut() {
                let v = if (x + y) % 2 == 0 { 0.0 } else { 0.4 };
                p.0 = [v, v, v];
            }
            Ok(out)
        };
        let out = steady(&source, lights_the_dark).unwrap();
        let bad = out.as_raw().iter().filter(|v| !v.is_finite()).count();
        assert_eq!(bad, 0, "{bad} values are not finite");
    }

    #[test]
    fn clipped_light_keeps_the_source() {
        // A dim photo with a small clipped light: past its whites, so the
        // model cannot read it.
        let source = Rgb32FImage::from_fn(400, 300, |x, y| {
            if (200..210).contains(&x) && (150..160).contains(&y) {
                image::Rgb([1.0, 1.0, 1.0])
            } else {
                let v = 0.2 + 0.3 * x as f32 / 400.0 + ((x + y) % 3) as f32 * 0.02;
                image::Rgb([v, v * 0.9, v * 0.8])
            }
        });
        // A model that adds fine detail everywhere: the light's middle does not move.
        let detailed = |half: &Rgb32FImage| {
            let mut out = half.clone();
            for (x, y, p) in out.enumerate_pixels_mut() {
                let d = if (x + y) % 2 == 0 { 0.1 } else { -0.1 };
                p.0.iter_mut().for_each(|v| *v = (*v + d).clamp(0.0, 1.0));
            }
            Ok(out)
        };
        let out = steady(&source, detailed).unwrap();
        for y in 153..157 {
            for x in 203..207 {
                let (o, s) = (out.get_pixel(x, y), source.get_pixel(x, y));
                assert!((o[0] - s[0]).abs() < 1e-4, "({x}, {y}): {o:?} vs {s:?}");
            }
        }
        // And away from it, the model's detail does arrive.
        assert!(worst(&out, &source) > 0.02, "{}", worst(&out, &source));
    }

    #[test]
    fn a_sharper_edge_comes_through() {
        // A soft step; the "model" returns the hard step at half size.
        let (w, h) = (128u32, 64u32);
        let soft = Rgb32FImage::from_fn(w, h, |x, _| {
            let t = ((x as f32 - 64.0) / 12.0).clamp(-1.0, 1.0) * 0.5 + 0.5;
            let v = srgb_encode(0.05 + 0.25 * t);
            image::Rgb([v, v, v])
        });
        let out = steady(&soft, |half| {
            Ok(Rgb32FImage::from_fn(half.width(), half.height(), |x, y| {
                let left = half.get_pixel(0, y)[0];
                let right = half.get_pixel(half.width() - 1, y)[0];
                let v = if x < half.width() / 2 { left } else { right };
                image::Rgb([v, v, v])
            }))
        })
        .unwrap();
        let slope = |img: &Rgb32FImage| img.get_pixel(66, 32)[0] - img.get_pixel(62, 32)[0];
        assert!(
            slope(&out) > slope(&soft) * 1.3,
            "{} vs {}",
            slope(&out),
            slope(&soft)
        );
    }

    #[test]
    fn a_model_that_fails_or_answers_another_size_is_an_error() {
        let source = photo(64, 64);
        assert!(steady(&source, |_| anyhow::bail!("out of memory")).is_err());
        assert!(steady(&source, |_| Ok(Rgb32FImage::new(10, 10))).is_err());
    }

    #[test]
    fn doubling_a_flat_correction_adds_it_everywhere() {
        let (w, h) = (9usize, 7usize);
        let half = (w.div_ceil(2), h.div_ceil(2));
        let mut dst = vec![0.0f32; w * h * 3];
        add_doubled(&mut dst, &vec![0.25; half.0 * half.1 * 3], w, half);
        assert!(dst.iter().all(|v| (v - 0.25).abs() < 1e-6), "{dst:?}");
    }
}
