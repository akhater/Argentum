//! Negative Blacks as Camera Raw renders it, for edits made since the blacks rule.
//!
//! The engine's `rm_blacks` holds the response: a black point that follows the photo's
//! darkest level, from RAWmakase's tables measured on Camera Raw 18.7. This module
//! measures the photo's keys on local tone's copy of the picture (`local_tone::copy_of`),
//! in the values the shader has at its local tone anchor (the camera profile and white
//! balance) taken to linear ProPhoto, at Exposure 0, and hands the shader the gains for
//! the render's Exposure after the haze in `ag_local_tone` (`local_tone::BLACKS_AT`).
//!
//! Only Blacks below 0: the shader takes a pixel's Blacks (a mask's added in) from
//! RapidRAW's curve when it is negative and leaves a positive one to it
//! (`ag_take_blacks`). Edits made before the rule keep RapidRAW's Blacks at every
//! value: the photo's mark says which (`highlight_rule::Rule::blacks_by_rule`).
//!
//! Edits made since the white roll rule (`Rule::rolls_blacks`) place the input where
//! Camera Raw's default render puts it, its default white curve included
//! (`rm_blacks::Blacks::rolled`, with the photo's measures from `whites.rs`): Camera
//! Raw rolls a bright value off toward white before its Blacks reads it, so on a photo
//! with its brightest tones near its sensor's white Blacks darkens them more, and
//! values above 1 take a gain too. Edits made between the two rules keep the default
//! black alone.
//!
//! The keys are measured once per picture, profile and white balance, the last few
//! kept; an Exposure tick only lays the gains out again (1,593 values).

use std::sync::{Arc, Mutex};

use argentum_engine::colour::{SRGB_TO_PROPHOTO, mul};
use argentum_engine::rm_blacks::{Blacks, Keys};
use argentum_engine::rm_whites::DefaultWhite;
use image::DynamicImage;

use super::local_tone::{Prepared, anchor, copy_of};
use crate::image_processing::AllAdjustments;

/// A copy's keys, by what they were measured from: the copy's key and the anchor's
/// matrix.
type KeptKeys = Vec<((u64, u32, u32, u32), [u32; 9], Keys)>;
/// The gains laid out, by the keys, the Exposure, and the rule with Camera Raw's
/// default white curve's measures and offset they were laid out for.
type KeptGains = Vec<(([u32; 2], u32, (u32, [u32; 5])), Arc<Prepared>)>;

static KEYS: Mutex<KeptKeys> = Mutex::new(Vec::new());
static GAINS: Mutex<KeptGains> = Mutex::new(Vec::new());
/// How many are kept: a white balance's or an Exposure's few last positions.
const KEEP: usize = 4;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The keys of `image` at the anchor of `adjustments`, at Exposure 0. `picture` names
/// the picture as the GPU's image cache does; one with none (an export's) is measured
/// fresh and not kept.
fn keys(image: &DynamicImage, picture: Option<u64>, adjustments: &AllAdjustments) -> Option<Keys> {
    let global = &adjustments.global;
    let rendered = global.is_raw_image == 0;
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    let key = (picture.unwrap_or(0), width, height, u32::from(rendered));
    let to_anchor = anchor(global);
    let setting = to_anchor.to_cols_array().map(f32::to_bits);
    let kept = picture.is_some();
    if kept
        && let Some((_, _, k)) = lock(&KEYS)
            .iter()
            .find(|(k, s, _)| *k == key && *s == setting)
    {
        return Some(*k);
    }
    let copy = copy_of(image, key, kept)?;
    let scene: Vec<[f32; 3]> = (0..copy.width * copy.height)
        .map(|i| {
            let rgb = glam::Vec3::new(copy.rgb[0][i], copy.rgb[1][i], copy.rgb[2][i]);
            mul(SRGB_TO_PROPHOTO, (to_anchor * rgb).to_array())
        })
        .collect();
    let keys = Keys::of(&scene);
    if kept {
        let mut all = lock(&KEYS);
        all.retain(|(k, s, _)| !(*k == copy.key && *s == setting));
        all.insert(0, (copy.key, setting, keys));
        all.truncate(KEEP);
    }
    Some(keys)
}

/// The gains a render of `image` with `adjustments` reads, when its
/// `ag_local_tone.blacks` is on.
pub fn prepare(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Arc<Prepared>> {
    // Under the GPU turn, the processor and its image cache: all of it, the copy and the
    // measures too, off rayon's global pool (mods/gpu_side_pool.rs).
    super::whites::on_side_pool(|| made(image, picture, adjustments))
}

fn made(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Arc<Prepared>> {
    if adjustments.global.ag_local_tone.blacks == 0 {
        return None;
    }
    let global = &adjustments.global;
    let keys = keys(image, picture, adjustments)?;
    let exposure = global.exposure;
    // Since the white roll rule, Camera Raw's default white curve places the input too.
    let rolled = if global.ag_local_tone.blacks == 2 {
        let measures = super::whites::measured(image, picture, adjustments)?;
        let offset = super::whites::rendering_offset(global);
        Some((measures, offset))
    } else {
        None
    };
    let white_bits = rolled.map_or([0; 5], |(m, offset)| {
        [m.sensor_white, m.max, m.whites_p99, m.whites_p01, offset].map(f32::to_bits)
    });
    let id = (
        [keys.black.to_bits(), keys.dark.to_bits()],
        exposure.to_bits(),
        (global.ag_local_tone.blacks, white_bits),
    );
    if let Some((_, p)) = lock(&GAINS).iter().find(|(k, _)| *k == id) {
        return Some(p.clone());
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let prepared = Arc::new(Prepared {
        id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        data: match rolled {
            Some((measures, offset)) => {
                let white = DefaultWhite::new(measures, exposure, offset);
                Blacks::rolled(keys, exposure, offset, &white)
            }
            None => Blacks::new(keys, exposure),
        }
        .gpu_data()
        .to_vec(),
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

    /// A dark ground with a few deep shadows, under a sky.
    fn picture(scale: u32) -> DynamicImage {
        DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(
            96 * scale,
            64 * scale,
            |x, y| {
                let (x, y) = (x / scale, y / scale);
                let v = if y < 20 {
                    0.6
                } else if (x / 8 + y / 8) % 5 == 0 {
                    0.004
                } else {
                    0.05 + 0.002 * x as f32
                };
                image::Rgb([v, v * 1.02, v * 0.97])
            },
        ))
    }

    /// The kept gains are shared by these tests: one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// Preparing negative Blacks goes on while every worker of rayon's global pool waits on a
    /// lock, as batch thumbnails do on the GPU turn: the caller holds the turn, the
    /// processor and its image cache (mods/gpu_side_pool.rs).
    #[test]
    fn prepares_while_the_global_pool_waits() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let image = picture(1);
        let all = adjustments(serde_json::json!({ "blacks": -60 }));
        assert!(
            crate::mods::gpu_side_pool::tests::finishes_while_the_global_pool_waits(move || {
                assert!(prepare(&image, None, &all).is_some());
            })
        );
    }

    #[test]
    fn the_params_take_negative_blacks_only_for_the_rule() {
        let mut all = adjustments(serde_json::json!({ "blacks": -30 }));
        // A new edit reads Blacks' input through the white curve; one made between the
        // blacks rule and the white roll rule reads the default black alone.
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).blacks, 2);
        let between =
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites;
        assert_eq!(Params::of(between, &all.global, &[]).blacks, 1);
        assert!(
            all.global.ag_local_tone.sensor_white == 0.0 || all.global.ag_local_tone.blacks == 2
        );
        // Blacks alone is not a tone or a haze.
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).on, 0);
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).dehaze, 0);
        let before =
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze;
        assert_eq!(Params::of(before, &all.global, &[]).blacks, 0);
        // Positive Blacks stays RapidRAW's.
        all.global.blacks = 0.5;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).blacks, 0);
        // A mask's negative Blacks needs the gains, whatever the global one.
        let mut mask = crate::image_processing::MaskAdjustments::default();
        mask.blacks = -0.5;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[mask]).blacks, 2);
        all.global.blacks = 0.0;
        mask.blacks = 0.3;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[mask]).blacks, 0);
    }

    /// The keys are measured once per picture and profile; an Exposure tick lays the
    /// gains out again from the kept keys, and the same Exposure reads the same gains.
    #[test]
    fn the_keys_are_kept_and_the_gains_follow_exposure() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let image = picture(1);
        let id = Some(0x5EED_B1AC);
        let at = |exposure: f32| {
            let mut all = adjustments(serde_json::json!({ "blacks": -60 }));
            all.global.exposure = exposure;
            all
        };
        let rest = prepare(&image, id, &at(0.0)).unwrap();
        assert_eq!(prepare(&image, id, &at(0.0)).unwrap().id, rest.id);
        let brighter = prepare(&image, id, &at(1.0)).unwrap();
        assert_ne!(brighter.id, rest.id);
        assert_eq!(rest.data.len(), argentum_engine::rm_blacks::layout::LEN);
        // An edit made before the rule gets none.
        let mut old = at(0.0);
        old.global.ag_local_tone.blacks = 0;
        assert!(prepare(&image, id, &old).is_none());
    }

    /// The shader reads the gains as the engine lays them out, and takes the slider
    /// over 100.
    #[test]
    fn the_shader_reads_the_gains_where_they_are_laid_out() {
        use argentum_engine::rm_blacks::layout;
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
        assert_eq!(constant("AG_BK_SAMPLES") as usize, layout::SAMPLES);
        assert_eq!(
            constant("AG_BK_ZERO_AT") as usize,
            (layout::ROWS - 1) * layout::SAMPLES
        );
        assert_eq!(constant("AG_BK_FIRST") as f32, layout::FIRST);
        assert_eq!(constant("AG_BK_STEP") as f32, layout::STEP);
        // Eight rows from -1 to 0.
        assert_eq!(layout::ROWS, 9);
        let all = adjustments(serde_json::json!({ "blacks": -50 }));
        let slider = constant("AG_BK_SLIDER") as f32;
        assert!((all.global.blacks * slider + 0.5).abs() < 1e-6);
    }

    /// A mask's Blacks adds to the global one, pixel by pixel, and the sum decides:
    /// below 0 the rule's response, above 0 RapidRAW's curve. Global +50 under a mask
    /// at −100 renders as global −50 alone (by the rule), and global +50 under a mask
    /// at −30 as global +20 alone (RapidRAW's); an edit made before the rule takes
    /// RapidRAW's for both.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_masks_blacks_adds_to_the_global_one() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gpu_processing::RenderRequest;
        let ctx = super::super::render_check::device();
        let (w, h) = (64u32, 8u32);
        let image = DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(w, h, |x, _| {
            let v = 2f32.powf(-11.0 + 11.0 * x as f32 / (w - 1) as f32);
            image::Rgb([v, v * 0.9, v * 0.8])
        }));
        let full = Arc::new(image::GrayImage::from_pixel(w, h, image::Luma([255u8])));
        let render = |global: f32, mask: Option<f32>, rule: bool| -> Vec<f32> {
            let mut all = adjustments(serde_json::json!({ "blacks": global }));
            let masks: Vec<_> = mask.iter().map(|_| full.clone()).collect();
            if let Some(m) = mask {
                all.mask_count = 1;
                all.mask_adjustments[0].blacks = m / 40.0;
            }
            let rule = if rule {
                Rule::LATEST
            } else {
                Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze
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
        let new_minus = render(50.0, Some(-100.0), true);
        assert!(worst(&new_minus, &render(-50.0, None, true)) < 2e-3);
        assert!(worst(&render(50.0, Some(-30.0), true), &render(20.0, None, true)) < 2e-3);
        let old_minus = render(50.0, Some(-100.0), false);
        assert!(worst(&old_minus, &render(-50.0, None, false)) < 2e-3);
        // And the two rules differ where the sum is negative.
        assert!(worst(&new_minus, &old_minus) > 0.02);
    }

    /// A photo-like picture: a noisy dark ground with small deep shadows that sit on
    /// no grid, under a sky.
    fn noisy_picture(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(width, height, |x, y| {
            let noise = {
                let h = (x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B))
                    .wrapping_mul(0xC2B2_AE35);
                (h >> 8) as f32 / (1u32 << 24) as f32
            };
            let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
            let shadow = ((u * 37.3).sin() * (v * 23.7).cos()).powi(8);
            let ground = if v < 0.3 {
                0.6
            } else {
                0.05 + 0.2 * u - 0.046 * shadow
            };
            let value = ground * (0.9 + 0.2 * noise);
            image::Rgb([value, value * 1.02, value * 0.97])
        }))
    }

    /// The most two layouts of gains move a value apart, in stops, over the values
    /// neither takes to black.
    fn worst_stops(a: &[f32], b: &[f32]) -> f32 {
        a.iter()
            .zip(b)
            .filter(|(a, b)| a.min(**b) > 1e-3)
            .map(|(a, b)| (a / b).log2().abs())
            .fold(0f32, f32::max)
    }

    /// A thumbnail and the preview are smaller copies of the picture an export
    /// renders, and each measures its keys on its own picture: a minimum, which
    /// moves with the size it is taken at. On a picture with a photo's noise and
    /// detail the gains land within a tenth of a stop of the export's (0.09 EV for
    /// the thumbnail, 0.06 EV for the preview), as on photos
    /// (`scene_tone_measure::blacks_and_dehaze_across_sizes` measures those). They
    /// do not read the same: a picture made larger by repeating its pixels would,
    /// and would hide a measure that follows the size.
    #[test]
    fn thumbnail_preview_and_export_read_close_gains() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let all = adjustments(serde_json::json!({ "blacks": -80 }));
        let full = noisy_picture(3000, 2000);
        let gains = |image: &DynamicImage| prepare(image, None, &all).unwrap().data.clone();
        let export = gains(&full);
        for (long, within) in [(720, 0.15), (1920, 0.1)] {
            let small = crate::image_processing::downscale_f32_image(&full, long, long);
            let worst = worst_stops(&gains(&small), &export);
            assert!(worst < within, "{long} px: {worst} EV");
        }
    }
}
