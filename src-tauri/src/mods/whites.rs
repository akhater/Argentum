//! Positive Whites as Camera Raw renders it, for edits made since the whites rule.
//!
//! The engine's `rm_whites` holds the response: a stretch toward the photo's brightest
//! level, from RAWmakase's tables measured on Camera Raw 18.7, taken as the share of
//! each value's room to white that Camera Raw's Whites takes of its own. This module
//! measures the photo on one copy of its picture, in the values the shader has at its
//! local tone anchor (the camera profile and white balance) taken to linear ProPhoto, at
//! Exposure 0, and hands the shader the shares for the render's Exposure after the
//! Blacks gains in `ag_local_tone` (`local_tone::WHITES_AT`).
//!
//! WHAT IT READS
//!
//! - The sensor's white, which the response follows: where a neutral's last channel
//!   clips. The decode keeps each channel white-balanced, so that is the as-shot white
//!   balance's largest coefficient over its smallest ([`sensor_white`]), carried to the
//!   anchor through its matrix.
//! - The rendering's white ([`rendering_white`]): the value at the anchor the photo's
//!   tone rendering (DNG Standard and the other RAW curves, or RapidRAW's tone mapper)
//!   takes to the top 8-bit step. Exposure is applied before the anchor, so it does not
//!   move it. A value never passes it.
//! - The rendering's exposure offset ([`rendering_offset`]): DNG Standard's and
//!   Linear's camera offset, applied after the anchor in their curve, where Camera Raw's
//!   scene values already carry it; the response is read at the value raised by it.
//!
//! ONE COPY PER PICTURE
//!
//! The levels are read on a copy of 512 px in boxes of whole pixels, as RAWmakase's
//! measurement copy is made (`local_tone::copy_of`). The
//! editor's preview is a smaller copy of the full picture the input stage keeps
//! (`input_stage::full_picture_under`), which is what an export renders, so the preview
//! measures on the full picture and reads the export's shares; so does a thumbnail of
//! the open photo ([`rendering_photo`]). A thumbnail of another photo has only its own
//! smaller picture to measure, which lands within a few hundredths of a stop. The
//! measures are kept per picture, whatever size it renders at.
//!
//! Only Whites above 0, and only on RAW files: the shader takes a pixel's Whites (a
//! mask's added in) from RapidRAW's curve when it is positive and leaves a negative one
//! to it (`ag_take_whites`). Edits made before the rule keep RapidRAW's Whites at every
//! value: the photo's mark says which (`highlight_rule::Rule::whites_by_rule`).

use std::sync::{Arc, Mutex};

use argentum_engine::colour::{SRGB_TO_PROPHOTO, mul, srgb_encode};
use argentum_engine::rm_whites::{Measures, Whites, luminance};
use image::DynamicImage;

use super::local_tone::{Prepared, anchor, copy_of};
use crate::image_processing::{AllAdjustments, GlobalAdjustments};

/// A picture's measures, by what they were measured from: the picture and whether on
/// the full picture, the anchor's matrix and the sensor's white.
type KeptMeasures = Vec<((u64, bool), [u32; 10], Measures)>;
/// The shares laid out, by the measures, the Exposure, the offset and the white.
type KeptShares = Vec<(([u32; 4], [u32; 3]), Arc<Prepared>)>;

static MEASURES: Mutex<KeptMeasures> = Mutex::new(Vec::new());
static SHARES: Mutex<KeptShares> = Mutex::new(Vec::new());
/// How many are kept: a white balance's or an Exposure's few last positions.
const KEEP: usize = 4;
/// A display value at the top 8-bit step.
const DISPLAY_WHITE: f32 = 1.0 - 0.5 / 255.0;
/// AgX's white: its log encoding stops 5 stops over middle grey (shader.wgsl
/// `AGX_MAX_EV`).
const AGX_WHITE: f32 = 0.18 * 32.0;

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

/// The photo's tone curve, as the shader reads it: on sRGB-encoded values, 0-255.
fn tone_points(global: &GlobalAdjustments) -> Vec<(f32, f32)> {
    let count = (global.raw_tone_curve_count as usize).min(global.raw_tone_curve.len());
    global.raw_tone_curve[..count]
        .iter()
        .map(crate::image_processing::Point::xy)
        .collect()
}

/// The neutral value at the anchor a RAW's rendering takes to white, linear: where
/// `ag_stage_tone` (modules.wgsl) reaches the top 8-bit step. The RAW tone curves
/// read the value sRGB-encoded and capped at 1; with none, RapidRAW's tone mapper
/// renders (its plain chain: sRGB, a 1.1 gamma, 75% of a smoothstep; or AgX).
pub fn rendering_white(global: &GlobalAdjustments) -> f32 {
    let points = tone_points(global);
    let plain = global.raw_tone_mode == 0 || points.len() < 2;
    if plain && global.tonemapper_mode == 1 {
        return AGX_WHITE;
    }
    let display = |v: f32| {
        let e = srgb_encode(v.clamp(0.0, 1.0));
        if plain {
            let s = e.powf(1.0 / 1.1);
            s + (s * s * (3.0 - 2.0 * s) - s) * 0.75
        } else {
            super::super_resolution::apply_curve(e, &points)
        }
    };
    if display(1.0) < DISPLAY_WHITE {
        return 1.0;
    }
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if display(mid) < DISPLAY_WHITE {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// The camera's exposure offset a RAW's rendering applies after the anchor, in EV:
/// DNG Standard's and Linear's, read back from their curve (`film_lut::rendering_ev`
/// reads the same from the edit); 0 for the others.
pub fn rendering_offset(global: &GlobalAdjustments) -> f32 {
    use super::raw_tone;
    let mode = global.raw_tone_mode;
    let points: Vec<raw_tone::ToneCurvePoint> = tone_points(global)
        .into_iter()
        .map(|(x, y)| raw_tone::ToneCurvePoint { x, y })
        .collect();
    if !raw_tone::is_camera_raw_style(mode) || points.len() < 2 {
        return 0.0;
    }
    let linear = mode == raw_tone::mode_index(super::dng_standard::LINEAR_MODE);
    super::dng_standard::offset_of(&points, linear).unwrap_or(0.0)
}

thread_local! {
    /// The photo a render is of (`input_stage::photo_key_of`), for a render that
    /// is not the editor's preview: a thumbnail ([`rendering_photo`]).
    static PHOTO: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Run `render` as a render of the photo `key` names, so that while it is the photo
/// open in the editor its measures come from the full picture the preview and an
/// export read (a thumbnail of it renders a smaller picture of its own).
pub fn rendering_photo<R>(key: u64, render: impl FnOnce() -> R) -> R {
    let previous = PHOTO.replace(Some(key));
    let result = render();
    PHOTO.set(previous);
    result
}

/// Runs `work` on the GPU-side pool as the render it is called from: the photo a
/// thumbnail render is of ([`rendering_photo`]) is this thread's, so it goes along.
pub(super) fn on_side_pool<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    let photo = PHOTO.get();
    super::gpu_side_pool::install(move || {
        let previous = PHOTO.replace(photo);
        let result = work();
        PHOTO.set(previous);
        result
    })
}

/// The picture to measure `image` on: the full picture the editor's preview is a copy
/// of, when `picture` is the preview's or the render is of the open photo
/// ([`rendering_photo`]) and the kept one has its shape; else none, and `image`
/// itself is measured.
fn source_of(image: &DynamicImage, picture: Option<u64>) -> Option<Arc<DynamicImage>> {
    use super::input_stage::{full_picture_of_photo, full_picture_under};
    let full = picture
        .and_then(full_picture_under)
        .or_else(|| PHOTO.get().and_then(full_picture_of_photo))?;
    let aspect = |i: &DynamicImage| i.width() as f32 / i.height().max(1) as f32;
    ((aspect(&full) / aspect(image) - 1.0).abs() < 0.01).then_some(full)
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
    if image.width() == 0 || image.height() == 0 {
        return None;
    }
    let to_anchor = anchor(global);
    // The sensor's white is the decode's neutral at it, carried to the anchor.
    let white = mul(SRGB_TO_PROPHOTO, (to_anchor * glam::Vec3::ONE).to_array());
    let sensor = global.ag_local_tone.sensor_white + luminance(white).max(1e-6).log2();
    let mut setting = [0u32; 10];
    setting[..9].copy_from_slice(&to_anchor.to_cols_array().map(f32::to_bits));
    setting[9] = sensor.to_bits();
    let full = source_of(image, picture);
    let kept = picture.map(|p| (p, full.is_some()));
    if let Some(key) = kept
        && let Some((_, _, m)) = lock(&MEASURES)
            .iter()
            .find(|(k, s, _)| *k == key && *s == setting)
    {
        return Some(*m);
    }
    let source = full.as_deref().unwrap_or(image);
    // RAWmakase's measurement copy: boxes of whole pixels, 512 px on the long edge.
    let key = (picture.unwrap_or(0), source.width(), source.height(), 0);
    let copy = copy_of(source, key, false)?;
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
    if let Some(key) = kept {
        let mut all = lock(&MEASURES);
        all.retain(|(k, s, _)| !(*k == key && *s == setting));
        all.insert(0, (key, setting, measures));
        all.truncate(KEEP);
    }
    Some(measures)
}

/// The response a render of `image` with `adjustments` takes, when its
/// `ag_local_tone.whites` is on: for what it measures (`scene_tone_measure`).
#[cfg(test)]
pub(crate) fn response(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Whites> {
    let global = &adjustments.global;
    Some(Whites::new(
        measures(image, picture, adjustments)?,
        global.exposure,
        rendering_offset(global),
        rendering_white(global),
    ))
}

/// The measures a render of `image` with `adjustments` reads, kept per picture: for
/// Camera Raw's default white curve under negative Blacks too (`mods/blacks.rs`).
pub(crate) fn measured(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Measures> {
    measures(image, picture, adjustments)
}

/// The shares a render of `image` with `adjustments` reads, when its
/// `ag_local_tone.whites` is on.
pub fn prepare(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Arc<Prepared>> {
    // Under the GPU turn, the processor and its image cache: all of it, the copy and the
    // measures too, off rayon's global pool (mods/gpu_side_pool.rs).
    on_side_pool(|| made(image, picture, adjustments))
}

fn made(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Arc<Prepared>> {
    let global = &adjustments.global;
    if global.ag_local_tone.whites == 0 {
        return None;
    }
    let measures = measures(image, picture, adjustments)?;
    let (exposure, offset, white) = (
        global.exposure,
        rendering_offset(global),
        rendering_white(global),
    );
    let id = (
        [
            measures.sensor_white,
            measures.max,
            measures.whites_p99,
            measures.whites_p01,
        ]
        .map(f32::to_bits),
        [exposure, offset, white].map(f32::to_bits),
    );
    if let Some((_, p)) = lock(&SHARES).iter().find(|(k, _)| *k == id) {
        return Some(p.clone());
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let prepared = Arc::new(Prepared {
        id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        data: Whites::new(measures, exposure, offset, white)
            .gpu_data()
            .to_vec(),
    });
    let mut all = lock(&SHARES);
    all.retain(|(k, _)| *k != id);
    all.insert(0, (id, prepared.clone()));
    all.truncate(KEEP);
    Some(prepared)
}

#[cfg(test)]
pub(crate) mod tests {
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

    /// The kept shares and the input stage's one full picture are shared by these
    /// tests: one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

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

    /// Preparing positive Whites goes on while every worker of rayon's global pool waits on a
    /// lock, as batch thumbnails do on the GPU turn: the caller holds the turn, the
    /// processor and its image cache (mods/gpu_side_pool.rs).
    #[test]
    fn prepares_while_the_global_pool_waits() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let image = picture(1);
        let all = adjustments(serde_json::json!({ "whites": 60 }));
        assert!(
            crate::mods::gpu_side_pool::tests::finishes_while_the_global_pool_waits(move || {
                assert!(prepare(&image, None, &all).is_some());
            })
        );
    }

    /// The measures are taken once per picture and profile, whatever size it renders
    /// at; an Exposure tick lays the shares out again from the kept measures, and the
    /// same Exposure reads the same shares.
    #[test]
    fn the_measures_are_kept_and_the_shares_follow_exposure() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let image = picture(1);
        let id = Some(0x5EED_3417);
        let at = |exposure: f32| {
            let mut all = adjustments(serde_json::json!({ "whites": 60 }));
            all.global.exposure = exposure;
            all
        };
        let rest = prepare(&image, id, &at(0.0)).unwrap();
        assert_eq!(prepare(&image, id, &at(0.0)).unwrap().id, rest.id);
        // Kept by picture: the same picture at another size reads them.
        assert_eq!(prepare(&picture(2), id, &at(0.0)).unwrap().id, rest.id);
        let brighter = prepare(&image, id, &at(1.0)).unwrap();
        assert_ne!(brighter.id, rest.id);
        assert_eq!(rest.data.len(), argentum_engine::rm_whites::layout::LEN);
        // An edit made before the rule gets none.
        let mut old = at(0.0);
        old.global.ag_local_tone.whites = 0;
        assert!(prepare(&image, id, &old).is_none());
    }

    /// The shader reads the shares as the engine lays them out, and takes the slider
    /// over 100.
    #[test]
    fn the_shader_reads_the_shares_where_they_are_laid_out() {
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
        assert_eq!(constant("AG_WH_ROWS_AT") as usize, layout::HEADER);
        assert_eq!(constant("AG_WH_SAMPLES") as usize, layout::SAMPLES);
        assert_eq!(constant("AG_WH_FIRST") as f32, layout::FIRST);
        assert_eq!(constant("AG_WH_STEP") as f32, layout::STEP);
        // Eight rows from 0 to 1, the first all 0.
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
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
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

    /// The edit's rendering and the white it reaches: DNG Standard at three camera
    /// offsets, Linear, and RapidRAW's tone mapper (plain and AgX).
    fn rendered_by(rendering: &str, ev: f32) -> AllAdjustments {
        let points = match rendering {
            "linear" => crate::mods::dng_standard::linear_points(ev),
            _ => crate::mods::dng_standard::curve_points(ev),
        };
        adjustments(serde_json::json!({
            "rawToneRendering": rendering,
            "rawToneCurveMode": rendering,
            "rawToneCurve": points
                .iter()
                .map(|p| serde_json::json!({ "x": p.x, "y": p.y }))
                .collect::<Vec<_>>(),
        }))
    }

    /// The white is the least value the rendering takes to the top 8-bit step, and the
    /// offset is the one the curve was made with. A larger offset brightens the
    /// rendering, so it reaches white sooner; DNG Standard rolls the offset into its
    /// highlights, so only by a little (0.98, 0.94, 0.88 at 0, 0.5 and 1 EV).
    #[test]
    fn the_rendering_white_and_offset_are_the_curves() {
        let top = |all: &AllAdjustments, v: f32| {
            let points = tone_points(&all.global);
            super::super::super_resolution::apply_curve(srgb_encode(v.min(1.0)), &points)
        };
        let mut whites = Vec::new();
        for ev in [0.0f32, 0.5, 1.0] {
            let all = rendered_by("dngStandard", ev);
            let white = rendering_white(&all.global);
            assert!(top(&all, white) >= DISPLAY_WHITE, "{ev}: {white}");
            assert!(top(&all, white * 0.999) < DISPLAY_WHITE, "{ev}: {white}");
            assert!((rendering_offset(&all.global) - ev).abs() < 0.01, "{ev}");
            whites.push(white);
        }
        assert!(
            whites[0] > whites[1] && whites[1] > whites[2] && whites[2] > 0.8,
            "{whites:?}"
        );
        let linear = rendered_by("linear", 0.5);
        assert!((rendering_offset(&linear.global) - 0.5).abs() < 0.01);
        let white = rendering_white(&linear.global);
        assert!(white > 0.5 && white <= 1.0, "{white}");
        // RapidRAW's plain tone mapper reaches the top just under 1; AgX at 5 stops
        // over middle grey; neither carries an offset.
        let mut plain = rendered_by("dngStandard", 0.0);
        plain.global.raw_tone_mode = 0;
        let white = rendering_white(&plain.global);
        assert!(white > 0.9 && white <= 1.0, "{white}");
        assert_eq!(rendering_offset(&plain.global), 0.0);
        plain.global.tonemapper_mode = 1;
        assert!(rendering_white(&plain.global) > 1.0);
    }

    /// A constant of the main shader, at any indent (`const NAME: f32 = 1.1;`).
    fn shader_constant(name: &str) -> f32 {
        let wgsl = include_str!("../shaders/shader.wgsl");
        let line = wgsl
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(&format!("const {name}:")))
            .unwrap_or_else(|| panic!("shader.wgsl has no {name}"));
        let value = line.split('=').nth(1).unwrap().split(';').next().unwrap();
        value.trim().parse().unwrap()
    }

    /// The Rust copies of the shader's tone mapper are the shader's: the plain
    /// chain's gamma and contrast mix, and AgX's range over middle grey.
    #[test]
    fn the_rendering_white_uses_the_shaders_constants() {
        let gamma = shader_constant("BRIGHTNESS_GAMMA");
        let mix = shader_constant("CONTRAST_MIX");
        let mut plain = rendered_by("dngStandard", 0.0);
        plain.global.raw_tone_mode = 0;
        let display = |v: f32| {
            let s = srgb_encode(v).powf(1.0 / gamma);
            s + (s * s * (3.0 - 2.0 * s) - s) * mix
        };
        let white = rendering_white(&plain.global);
        assert!(display(white) >= DISPLAY_WHITE, "{white}");
        assert!(display(white * 0.9999) < DISPLAY_WHITE, "{white}");
        plain.global.tonemapper_mode = 1;
        let agx = 0.18 * shader_constant("AGX_MAX_EV").exp2();
        assert_eq!(rendering_white(&plain.global), agx);
    }

    /// The white really is where the app's render reaches the top: a flat grey just
    /// under it renders below the top 8-bit step, one at it on it. DNG Standard at an
    /// offset, and RapidRAW's plain tone mapper.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_rendering_white_is_where_the_render_reaches_the_top() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = super::super::render_check::device();
        for (plain, agx) in [(false, false), (true, false), (true, true)] {
            let mut all = rendered_by("dngStandard", 0.4);
            if plain {
                all.global.raw_tone_mode = 0;
                all.global.raw_tone_curve_count = 0;
            }
            if agx {
                all.global.tonemapper_mode = 1;
            }
            let white = rendering_white(&all.global);
            let render = |v: f32| {
                let image = DynamicImage::ImageRgb32F(image::ImageBuffer::from_pixel(
                    16,
                    16,
                    image::Rgb([v; 3]),
                ));
                crate::mods::export_precision::render_high_precision(
                    &ctx,
                    &image,
                    crate::gpu_processing::RenderRequest {
                        adjustments: all,
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    },
                )
                .expect("renders")
                .to_rgb32f()
                .get_pixel(8, 8)
                .0[1]
            };
            let at = render(white);
            assert!(
                at >= DISPLAY_WHITE - 1e-3,
                "plain {plain} agx {agx}: {white} -> {at}"
            );
            // AgX's curve rolls off well before its encoding's top (it reaches the top
            // step near 1.3), so below the white only the other two renders are tight.
            if !agx {
                let under = render(white * 0.97);
                assert!(under < DISPLAY_WHITE, "plain {plain}: {white} -> {under}");
            }
        }
    }

    /// The preview is a smaller copy of the full picture the input stage keeps, which
    /// an export renders: the preview measures on that picture, so the two read the
    /// same shares exactly.
    #[test]
    fn the_preview_reads_the_exports_shares() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let all = adjustments(serde_json::json!({ "whites": 80 }));
        let full = picture(24);
        let hash = 0x5EED_0F0F_u64;
        super::super::input_stage::keep_full_picture("whites-parity.CR3", hash, || {
            Arc::new(full.clone())
        });
        let preview = crate::image_processing::downscale_f32_image(&full, 600, 600);
        let export = prepare(&full, None, &all).unwrap();
        let shown = prepare(&preview, Some(hash), &all).unwrap();
        assert_eq!(shown.data, export.data);
    }

    /// A thumbnail of the photo open in the editor measures on the full picture the
    /// preview and an export read, so all three read the same shares; a thumbnail of
    /// another photo has only its own smaller picture, and lands within a few
    /// thousandths of a stop (`scene_tone_measure` measures it on photos).
    #[test]
    fn a_thumbnail_reads_the_exports_shares() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let js = serde_json::json!({ "whites": 100 });
        let all = adjustments(js.clone());
        let full = picture(24);
        let thumbnail = crate::image_processing::downscale_f32_image(&full, 720, 720);
        let export = prepare(&full, None, &all).unwrap();
        let path = "whites-thumbnail.CR3";
        let transform = crate::mods::cache_key::preview_transform_hash(path, &js);
        super::super::input_stage::keep_full_picture(path, transform, || Arc::new(full.clone()));
        let photo = super::super::input_stage::photo_key_of(path, &js);
        let open = rendering_photo(photo, || prepare(&thumbnail, Some(0x7B), &all)).unwrap();
        assert_eq!(open.data, export.data);
        let other = prepare(&thumbnail, Some(0x7C), &all).unwrap();
        let worst = worst_stops(&other.data, &export.data);
        assert!(worst < 0.005, "{worst} EV");
    }

    /// The most two layouts of shares move a value apart, in stops, over the samples
    /// below the white.
    pub(crate) fn worst_stops(a: &[f32], b: &[f32]) -> f32 {
        use argentum_engine::rm_whites::layout;
        let white = a[1];
        let mut worst = 0f32;
        for row in 0..layout::ROWS {
            for k in 0..layout::SAMPLES {
                let x = (layout::FIRST + k as f32 * layout::STEP).exp2();
                if x >= white {
                    continue;
                }
                let i = layout::HEADER + row * layout::SAMPLES + k;
                let out = |d: &[f32]| x + (d[1] - x) * d[i];
                worst = worst.max((out(a) / out(b)).log2().abs());
            }
        }
        worst
    }
}
