//! Positive Whites as Camera Raw renders it, for edits made since the whites rule.
//!
//! The engine's `rm_whites` holds the response: a stretch toward the photo's brightest
//! level, from RAWmakase's tables measured on Camera Raw 18.7. This module measures the
//! photo on local tone's copy of the picture (`local_tone::copy_of`), in the values the
//! shader has at its local tone anchor (the camera profile and white balance) taken to
//! linear ProPhoto, at Exposure 0, and hands the shader the gains for the render's
//! Exposure after the Blacks gains in `ag_local_tone` (`local_tone::WHITES_AT`).
//!
//! The sensor's white, which the response follows, is where a neutral's last channel
//! clips: the decode keeps each channel white-balanced, so that is the as-shot white
//! balance's largest coefficient over its smallest ([`sensor_white`]), carried to the
//! anchor through its matrix.
//!
//! Only Whites above 0, and only on RAW files: the shader takes a pixel's Whites (a
//! mask's added in) from RapidRAW's curve when it is positive and leaves a negative one
//! to it (`ag_take_whites`). Edits made before the rule keep RapidRAW's Whites at every
//! value: the photo's mark says which (`highlight_rule::Rule::whites_by_rule`).
//!
//! The measures are taken once per picture, profile and white balance, the last few
//! kept; an Exposure tick only lays the gains out again.

use std::sync::{Arc, Mutex};

use argentum_engine::colour::{SRGB_TO_PROPHOTO, mul};
use argentum_engine::rm_whites::{Measures, Whites, luminance};
use image::DynamicImage;

use super::local_tone::{Prepared, anchor, copy_of};
use crate::image_processing::AllAdjustments;

/// A copy's measures, by what they were measured from: the copy's key, the anchor's
/// matrix and the sensor's white.
type KeptMeasures = Vec<((u64, u32, u32, u32), [u32; 10], Measures)>;
/// The gains laid out, by the measures and the Exposure they were laid out for.
type KeptGains = Vec<(([u32; 4], u32), Arc<Prepared>)>;

static MEASURES: Mutex<KeptMeasures> = Mutex::new(Vec::new());
static GAINS: Mutex<KeptGains> = Mutex::new(Vec::new());
/// How many are kept: a white balance's or an Exposure's few last positions.
const KEEP: usize = 4;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The sensor's white for a neutral in the decoded picture, log2: the decode
/// white-balances each channel, which clips at its coefficient over the smallest, so a
/// neutral's last channel clips at the largest over the smallest (RAWmakase's
/// `photo_measures`, "the level at which its last channel clips"). 0 for a file with no
/// white balance.
pub fn sensor_white(shot: &crate::as_shot::AsShot) -> f32 {
    let wb = &shot.wb_coeffs[..3];
    if wb.iter().any(|c| !c.is_finite() || *c <= 0.0) {
        return 0.0;
    }
    let (lo, hi) = wb.iter().fold((f32::INFINITY, 0f32), |(lo, hi), c| {
        (lo.min(*c), hi.max(*c))
    });
    (hi / lo).log2()
}

/// The measures of `image` at the anchor of `adjustments`, at Exposure 0. `picture`
/// names the picture as the GPU's image cache does; one with none (an export's) is
/// measured fresh and not kept.
fn measures(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Measures> {
    let global = &adjustments.global;
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    let key = (picture.unwrap_or(0), width, height, 0);
    let to_anchor = anchor(global);
    // The sensor's white is the decode's neutral at it, carried to the anchor.
    let white = mul(SRGB_TO_PROPHOTO, (to_anchor * glam::Vec3::ONE).to_array());
    let sensor = global.ag_local_tone.sensor_white + luminance(white).max(1e-6).log2();
    let mut setting = [0u32; 10];
    setting[..9].copy_from_slice(&to_anchor.to_cols_array().map(f32::to_bits));
    setting[9] = sensor.to_bits();
    let kept = picture.is_some();
    if kept
        && let Some((_, _, m)) = lock(&MEASURES)
            .iter()
            .find(|(k, s, _)| *k == key && *s == setting)
    {
        return Some(*m);
    }
    let copy = copy_of(image, key, kept)?;
    let n = copy.width * copy.height;
    let rgb = |i: usize| glam::Vec3::new(copy.rgb[0][i], copy.rgb[1][i], copy.rgb[2][i]);
    let scene: Vec<[f32; 3]> = (0..n)
        .map(|i| mul(SRGB_TO_PROPHOTO, (to_anchor * rgb(i)).to_array()))
        .collect();
    // Flat cells are found before the white balance the user set.
    let flat: Vec<f32> = (0..n)
        .map(|i| luminance(mul(SRGB_TO_PROPHOTO, rgb(i).to_array())))
        .collect();
    let measures = Measures::of(&scene, &flat, copy.width, copy.height, sensor);
    if kept {
        let mut all = lock(&MEASURES);
        all.retain(|(k, s, _)| !(*k == copy.key && *s == setting));
        all.insert(0, (copy.key, setting, measures));
        all.truncate(KEEP);
    }
    Some(measures)
}

/// The gains a render of `image` with `adjustments` reads, when its
/// `ag_local_tone.whites` is on.
pub fn prepare(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Arc<Prepared>> {
    if adjustments.global.ag_local_tone.whites == 0 {
        return None;
    }
    let measures = measures(image, picture, adjustments)?;
    let exposure = adjustments.global.exposure;
    let id = (
        [
            measures.sensor_white,
            measures.max,
            measures.whites_p99,
            measures.whites_p01,
        ]
        .map(f32::to_bits),
        exposure.to_bits(),
    );
    if let Some((_, p)) = lock(&GAINS).iter().find(|(k, _)| *k == id) {
        return Some(p.clone());
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let prepared = Arc::new(Prepared {
        id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        data: Whites::new(measures, exposure).gpu_data().to_vec(),
    });
    let mut all = lock(&GAINS);
    all.retain(|(k, _)| *k != id);
    all.insert(0, (id, prepared.clone()));
    all.truncate(KEEP);
    Some(prepared)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::highlight_rule::Rule;
    use crate::mods::local_tone::Params;

    fn adjustments(js: serde_json::Value) -> AllAdjustments {
        crate::image_processing::get_all_adjustments_from_json(
            &js,
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        )
    }

    /// Mid tones under a bright sky, both softly textured: no area is flat, as none
    /// is in a photo but a blown one.
    fn picture(scale: u32) -> DynamicImage {
        DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(
            96 * scale,
            64 * scale,
            |x, y| {
                let (x, y) = (x as f32 / scale as f32, y as f32 / scale as f32);
                let ripple = 1.0 + 0.1 * (x * 0.7).sin() * (y * 0.5).cos();
                let v = if y < 20.0 {
                    0.3 * ripple + 0.002 * x
                } else {
                    (0.02 + 0.002 * x) * ripple
                };
                image::Rgb([v, v * 1.02, v * 0.97])
            },
        ))
    }

    #[test]
    fn the_sensor_white_is_where_a_neutrals_last_channel_clips() {
        let mut shot = crate::as_shot::AsShot::reference();
        assert_eq!(sensor_white(&shot), 0.0);
        shot.wb_coeffs = [2.0, 1.0, 1.5, f32::NAN];
        assert!((sensor_white(&shot) - 1.0).abs() < 1e-6);
        // Scaled to anything but green at 1, the same.
        shot.wb_coeffs = [4.0, 2.0, 3.0, f32::NAN];
        assert!((sensor_white(&shot) - 1.0).abs() < 1e-6);
        shot.wb_coeffs = [f32::NAN; 4];
        assert_eq!(sensor_white(&shot), 0.0);
    }

    #[test]
    fn the_params_take_positive_whites_only_for_the_rule_on_raws() {
        let mut all = adjustments(serde_json::json!({ "whites": 30 }));
        let of = |all: &AllAdjustments, rule| Params::of(rule, &all.global, &[]);
        assert_eq!(of(&all, Rule::LATEST).whites, 1);
        assert_eq!(of(&all, Rule::LATEST).blacks, 0);
        let before =
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks;
        assert_eq!(of(&all, before).whites, 0);
        // Negative Whites stays RapidRAW's.
        all.global.whites = -0.5;
        assert_eq!(of(&all, Rule::LATEST).whites, 0);
        // A mask's positive Whites needs the gains, whatever the global one.
        let mut mask = crate::image_processing::MaskAdjustments::default();
        mask.whites = 0.5;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[mask]).whites, 1);
        // A rendered file keeps RapidRAW's.
        all.global.whites = 0.5;
        all.global.is_raw_image = 0;
        assert_eq!(of(&all, Rule::LATEST).whites, 0);
    }

    /// The measures are taken once per picture and profile; an Exposure tick lays the
    /// gains out again from the kept measures, and the same Exposure reads the same
    /// gains.
    #[test]
    fn the_measures_are_kept_and_the_gains_follow_exposure() {
        let image = picture(1);
        let id = Some(0x5EED_3417);
        let at = |exposure: f32| {
            let mut all = adjustments(serde_json::json!({ "whites": 60 }));
            all.global.exposure = exposure;
            all
        };
        let rest = prepare(&image, id, &at(0.0)).unwrap();
        assert_eq!(prepare(&image, id, &at(0.0)).unwrap().id, rest.id);
        let brighter = prepare(&image, id, &at(1.0)).unwrap();
        assert_ne!(brighter.id, rest.id);
        assert_eq!(rest.data.len(), argentum_engine::rm_whites::layout::LEN);
        // An edit made before the rule gets none.
        let mut old = at(0.0);
        old.global.ag_local_tone.whites = 0;
        assert!(prepare(&image, id, &old).is_none());
    }

    /// The shader reads the gains as the engine lays them out, and takes the slider
    /// over 100.
    #[test]
    fn the_shader_reads_the_gains_where_they_are_laid_out() {
        use argentum_engine::rm_whites::layout;
        let wgsl = include_str!("../shaders/modules.wgsl");
        let constant = |name: &str| -> f64 {
            let line = wgsl
                .lines()
                .find(|l| l.starts_with(&format!("const {name} = ")))
                .unwrap_or_else(|| panic!("modules.wgsl has no {name}"));
            let value = line.split('=').nth(1).unwrap();
            let value = value
                .split(';')
                .next()
                .unwrap()
                .trim()
                .trim_end_matches('u');
            value.parse().unwrap()
        };
        assert_eq!(constant("AG_WH_SAMPLES") as usize, layout::SAMPLES);
        assert_eq!(constant("AG_WH_FIRST") as f32, layout::FIRST);
        assert_eq!(constant("AG_WH_STEP") as f32, layout::STEP);
        // Eight rows from 0 to 1, the first all 1.
        assert_eq!(layout::ROWS, 9);
        let all = adjustments(serde_json::json!({ "whites": 50 }));
        let slider = constant("AG_WH_SLIDER") as f32;
        assert!((all.global.whites * slider - 0.5).abs() < 1e-6);
    }

    /// A mask's Whites adds to the global one, pixel by pixel, and the sum decides:
    /// above 0 the rule's response, below 0 RapidRAW's curve. Global −50 under a mask
    /// at +100 renders as global +50 alone (by the rule), and global −50 under a mask
    /// at +30 as global −20 alone (RapidRAW's); an edit made before the rule takes
    /// RapidRAW's for both.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_masks_whites_adds_to_the_global_one() {
        use crate::gpu_processing::RenderRequest;
        let ctx = super::super::render_check::device();
        let (w, h) = (64u32, 8u32);
        let image = DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(w, h, |x, _| {
            let v = 2f32.powf(-8.0 + 8.5 * x as f32 / (w - 1) as f32);
            image::Rgb([v, v * 0.9, v * 0.8])
        }));
        let full = Arc::new(image::GrayImage::from_pixel(w, h, image::Luma([255u8])));
        let render = |global: f32, mask: Option<f32>, rule: bool| -> Vec<f32> {
            let mut all = adjustments(serde_json::json!({ "whites": global }));
            let masks: Vec<_> = mask.iter().map(|_| full.clone()).collect();
            if let Some(m) = mask {
                all.mask_count = 1;
                all.mask_adjustments[0].whites = m / 40.0;
            }
            let rule = if rule {
                Rule::LATEST
            } else {
                Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks
            };
            all.global.ag_local_tone = Params::of(
                rule,
                &all.global,
                &all.mask_adjustments[..all.mask_count as usize],
            );
            let out = crate::mods::export_precision::render_high_precision(
                &ctx,
                &image,
                RenderRequest {
                    adjustments: all,
                    mask_bitmaps: &masks,
                    lut: None,
                    roi: None,
                },
            )
            .expect("renders")
            .to_rgb32f();
            (0..w).flat_map(|x| out.get_pixel(x, h / 2).0).collect()
        };
        let worst = |a: &[f32], b: &[f32]| {
            a.iter()
                .zip(b)
                .map(|(x, y)| (x - y).abs())
                .fold(0f32, f32::max)
        };
        let new_plus = render(-50.0, Some(100.0), true);
        assert!(worst(&new_plus, &render(50.0, None, true)) < 2e-3);
        assert!(worst(&render(-50.0, Some(30.0), true), &render(-20.0, None, true)) < 2e-3);
        let old_plus = render(-50.0, Some(100.0), false);
        assert!(worst(&old_plus, &render(50.0, None, false)) < 2e-3);
        // And the two rules differ where the sum is positive.
        assert!(worst(&new_plus, &old_plus) > 0.02);
    }

    /// A thumbnail, the preview and an export render the same picture at different
    /// sizes, all larger than the 128 px the levels are read at: each measures on a
    /// copy of 512 px at most, so all three read the same gains, within a hundredth
    /// of a stop (`scene_tone_measure` measures it on photos).
    #[test]
    fn thumbnail_preview_and_export_read_the_same_gains() {
        let all = adjustments(serde_json::json!({ "whites": 80 }));
        let gains: Vec<Vec<f32>> = [6, 12, 36]
            .iter()
            .map(|&scale| prepare(&picture(scale), None, &all).unwrap().data.clone())
            .collect();
        // The gains run up to about 4: compared in stops. Each size's copy is
        // resampled from its own picture, which moves the brightest 128 px box by a
        // few thousandths of a stop (0.006 here, where the picture peaks at its edge).
        for g in &gains[1..] {
            let worst = g
                .iter()
                .zip(&gains[0])
                .map(|(a, b)| (a / b).log2().abs())
                .fold(0f32, f32::max);
            assert!(worst < 0.01, "{worst} EV");
        }
    }
}
