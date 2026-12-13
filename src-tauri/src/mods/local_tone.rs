//! Shadows and Highlights by RAWmakase's rule, for edits made since it.
//!
//! The engine's `rm_local_tone` holds the rule: a base map of a small copy of the
//! picture and curves made for it by networks fitted to Camera Raw 18.7. This module
//! makes that copy from the picture the shader renders, in the values the shader has
//! at its local tone anchor (`ag_stage_local_tone` in modules.wgsl: after Exposure,
//! the camera profile and white balance), and hands the shader the map and curves
//! (`ag_local_tone`). Edits made before the rule keep RapidRAW's Shadows and
//! Highlights: the photo's mark says which (`highlight_rule::Rule::tones_by_rule`).
//! The mark also says which fit of the rule's weights an edit reads
//! (`Rule::refits_skies`, `rm_local_tone::Fit`): one made before RAWmakase v0.12.0's
//! refit keeps v0.11.0's.
//!
//! The copy is made once per picture; the map and curves once per Exposure, profile
//! and white balance, the last few kept, so a Shadows or Highlights tick only sends
//! the shader its sliders. While a slider is dragged (`Params::drag`) and the map for
//! the render's Exposure, profile and white balance is not kept, the render reads the
//! picture's last one instead of stopping the drag to make it (45 ms on a 512 px copy):
//! the render that ends the drag is never a dragged one, so the picture at rest always
//! reads its own map.

use std::sync::{Arc, Mutex};

use argentum_engine::rm_local_tone::{Fit, LocalTone, layout};
use image::DynamicImage;

use crate::image_processing::AllAdjustments;
use crate::mods::recent::remember;

/// What the shader reads in `ag_local_tone`, in `f32`s at most: the map and curves,
/// then from [`HAZE_AT`] the photo's haze (`mods/dehaze.rs`), then from
/// [`BLACKS_AT`] its Blacks gains (`mods/blacks.rs`), then from [`WHITES_AT`] its
/// Whites gains (`mods/whites.rs`).
pub const GPU_LEN: usize = WHITES_AT + argentum_engine::rm_whites::layout::LEN;
/// Where the haze starts in `ag_local_tone` (`AG_DH_AT` in modules.wgsl).
pub const HAZE_AT: usize = layout::LEN;
/// Where the Blacks gains start in `ag_local_tone` (`AG_BK_AT` in modules.wgsl).
pub const BLACKS_AT: usize = HAZE_AT + argentum_engine::rm_haze::layout::LEN;
/// Where the Whites gains start in `ag_local_tone` (`AG_WH_AT` in modules.wgsl).
pub const WHITES_AT: usize = BLACKS_AT + argentum_engine::rm_blacks::layout::LEN;

/// Whether a render takes Shadows and Highlights by the rule, as `AgLocalTone` in
/// modules.wgsl lays it out (32 bytes).
#[repr(C)]
#[derive(
    Debug,
    Clone,
    Copy,
    serde::Serialize,
    serde::Deserialize,
    bytemuck::Pod,
    bytemuck::Zeroable,
    Default,
    PartialEq,
)]
pub struct Params {
    pub on: u32,
    /// 1 while a slider is dragged (`process_preview_job`'s `is_interactive`): the
    /// render may read the picture's last map ([`prepare`]). The shader never reads it.
    pub drag: u32,
    /// 1 when the edit keeps RAWmakase v0.11.0's weights, made before v0.12.0's
    /// refit; 0 for the latest, so a new edit's words are as before ([`Params::fit`]).
    /// Read by [`prepare`]; the shader never reads it.
    pub fit_v0_11: u32,
    /// 1 when the render takes Dehaze by RAWmakase's haze model (`mods/dehaze.rs`):
    /// the shader takes it from RapidRAW's and reads the haze at [`HAZE_AT`].
    pub dehaze: u32,
    /// 1 when the render takes negative Blacks by Camera Raw's response
    /// (`mods/blacks.rs`): the shader takes a pixel's negative Blacks from RapidRAW's
    /// and reads the gains at [`BLACKS_AT`]; 2 when it also reads its input through
    /// Camera Raw's default white curve, which gives values at and above 1 a gain too.
    pub blacks: u32,
    /// 1 when the render takes positive Whites by Camera Raw's response
    /// (`mods/whites.rs`): the shader takes a pixel's positive Whites from RapidRAW's
    /// and reads the gains at [`WHITES_AT`].
    pub whites: u32,
    /// The sensor's white for a neutral at the anchor, log2 at Exposure 0, which
    /// positive Whites and Camera Raw's default white curve follow (`mods/whites.rs`);
    /// 0 when neither `whites` nor `blacks` 2 reads it. The shader never reads it.
    pub sensor_white: f32,
    /// 1 when the rule takes Shadows and Highlights and a mask's go through Camera
    /// Raw's mask curve first ([`mask_tone`], `ag_mask_tone` in modules.wgsl), for
    /// edits made since the mask tone rule (`Rule::curves_mask_tone`).
    pub mask_tone: u32,
}

impl Params {
    /// On for a photo whose rule takes the tones by RAWmakase's, when Shadows or
    /// Highlights is set, globally or in one of the `masks`; `dehaze` for one whose
    /// rule takes Dehaze by RAWmakase's, when Dehaze is set.
    pub fn of(
        rule: crate::mods::highlight_rule::Rule,
        global: &crate::image_processing::GlobalAdjustments,
        masks: &[crate::image_processing::MaskAdjustments],
    ) -> Self {
        let set = global.shadows != 0.0
            || global.highlights != 0.0
            || masks
                .iter()
                .any(|m| m.shadows != 0.0 || m.highlights != 0.0);
        let on = rule.tones_by_rule() && set;
        let dehaze = global.dehaze != 0.0 || masks.iter().any(|m| m.dehaze != 0.0);
        // A pixel's Blacks is the global one with its masks' added in: any negative
        // one may make it negative.
        let blacks = global.blacks < 0.0 || masks.iter().any(|m| m.blacks < 0.0);
        // And Whites the same, above 0; a rendered file keeps RapidRAW's.
        let whites = global.whites > 0.0 || masks.iter().any(|m| m.whites > 0.0);
        let raw = global.is_raw_image != 0;
        Self {
            on: u32::from(on),
            fit_v0_11: u32::from(on && !rule.refits_skies()),
            dehaze: u32::from(rule.dehazes_by_rule() && dehaze),
            blacks: match (rule.blacks_by_rule() && blacks, rule.rolls_blacks()) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => 2,
            },
            whites: u32::from(rule.whites_by_rule() && whites && raw),
            mask_tone: u32::from(on && rule.curves_mask_tone()),
            ..Self::default()
        }
    }

    /// The weights the edit's curves are read with.
    pub fn fit(&self) -> Fit {
        if self.fit_v0_11 != 0 {
            Fit::V0_11
        } else {
            Fit::LATEST
        }
    }
}

/// A mask's Shadows or Highlights (−1 to 1 for −100 to 100) as the global slider value
/// it applies: Camera Raw maps a mask's tone sliders through a curve of its own, before
/// the mask's weight. ±25, ±50 and ±75 apply about 0.32, 0.59 and 0.81 of ±100, the
/// same for both sliders and both signs; ±100 and 0 stay where they are. The mask's
/// influence (its feather and opacity) scales the result, as Camera Raw's weight does.
/// `ag_mask_tone` in modules.wgsl is its twin, on the shader's slider units.
///
/// From RAWmakase 992eabdc (MIT), `crates/rawmakase-engine/src/develop/masks/local.rs`:
/// `mask_tone` and `MASK_TONE_BOW`, measured there with Lightroom Classic 16.0.1 on 13
/// photos (docs/records/hdr-stage1-results.md#mask-highlights).
/// The renderer runs the shader twin; this one checks it and measures the change.
#[cfg(test)]
pub fn mask_tone(v: f32) -> f32 {
    v * (1.0 + MASK_TONE_BOW * (1.0 - v.abs()).max(0.0))
}

/// How far [`mask_tone`] bows above the identity: ±50 applies 1 + 0.35 / 2 times itself.
#[cfg(test)]
const MASK_TONE_BOW: f32 = 0.35;

/// The map and curves of one picture at one Exposure, profile and white balance,
/// as the shader reads them.
pub struct Prepared {
    /// Which this is, so the buffer is written only when it changes.
    pub id: u64,
    pub data: Vec<f32>,
}

/// The picture's copy: the mean linear RGB of each of its cells.
pub(super) struct Copy {
    pub(super) key: (u64, u32, u32, u32),
    pub(super) rgb: [Vec<f32>; 3],
    pub(super) width: usize,
    pub(super) height: usize,
}

/// A copy's map and curves, by what they were made from.
type Kept = Vec<((u64, u32, u32, u32), [u32; 5], Arc<Prepared>)>;

static COPY: Mutex<Option<Arc<Copy>>> = Mutex::new(None);
static PREPARED: Mutex<Kept> = Mutex::new(Vec::new());

/// The map and curves a render of `image` with `adjustments` reads, when its
/// `ag_local_tone` is on. `picture` names the picture as the GPU's image cache does
/// (its transform hash); one with none (an export's) is made fresh and not kept.
/// `filter` runs the map's local Laplacian filter (the processor's GPU one,
/// `mods/local_laplacian_gpu.rs`), the CPU's when it gives none.
pub fn prepare(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
    filter: Option<&mut argentum_engine::rm_local_tone::LaplacianFn<'_>>,
) -> Option<Arc<Prepared>> {
    // Under the GPU turn, the processor and its image cache: all of it, the copy and the
    // measures too, off rayon's global pool (mods/gpu_side_pool.rs).
    super::gpu_side_pool::install(|| made(image, picture, adjustments, filter))
}

fn made(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
    filter: Option<&mut argentum_engine::rm_local_tone::LaplacianFn<'_>>,
) -> Option<Arc<Prepared>> {
    let global = &adjustments.global;
    if global.ag_local_tone.on == 0 {
        return None;
    }
    let rendered = global.is_raw_image == 0;
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    let key = (picture.unwrap_or(0), width, height, u32::from(rendered));
    // The luminance at the anchor is linear in the picture's: Exposure, then the
    // profile's rows, then white balance, read through the shader's luminance.
    let weights = anchor_luminance(global);
    let exposure = global.exposure;
    let setting = [
        weights[0].to_bits(),
        weights[1].to_bits(),
        weights[2].to_bits(),
        exposure.to_bits(),
        global.ag_local_tone.fit_v0_11,
    ];
    let lock = || {
        PREPARED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    let kept = picture.is_some();
    if kept {
        let maps = lock();
        if let Some((_, _, p)) = maps.iter().find(|(k, s, _)| *k == key && *s == setting) {
            return Some(p.clone());
        }
        // Dragged: the picture's last map, at whatever size its render was.
        let same_picture = |k: &(u64, u32, u32, u32)| k.0 == key.0 && k.3 == key.3;
        if global.ag_local_tone.drag != 0
            && let Some((_, _, p)) = maps.iter().find(|(k, _, _)| same_picture(k))
        {
            return Some(p.clone());
        }
    }
    let copy = copy_of(image, key, kept)?;
    let scale = exposure.exp2();
    let lum: Vec<f32> = (0..copy.width * copy.height)
        .map(|i| {
            scale
                * (weights[0] * copy.rgb[0][i]
                    + weights[1] * copy.rgb[1][i]
                    + weights[2] * copy.rgb[2][i])
        })
        .collect();
    let fit = global.ag_local_tone.fit();
    let tone = LocalTone::new_with(
        &lum,
        copy.width,
        copy.height,
        rendered,
        exposure,
        fit,
        filter,
    );
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let prepared = Arc::new(Prepared {
        id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        data: tone.gpu_data(),
    });
    if kept {
        let mut kept = lock();
        remember(
            &mut kept,
            (copy.key, setting, prepared.clone()),
            |(k, s, _)| *k == copy.key && *s == setting,
        );
    }
    Some(prepared)
}

/// The shader's luminance (`get_luma`) of a pixel at the anchor, as weights on its
/// linear RGB before Exposure: `ag_camera_profile`'s rows, then `apply_white_balance`.
fn anchor_luminance(global: &crate::image_processing::GlobalAdjustments) -> [f32; 3] {
    let luma = glam::Vec3::new(0.2126, 0.7152, 0.0722);
    let weights = anchor(global).transpose() * luma;
    weights.to_array()
}

/// A pixel at the anchor from its linear RGB before Exposure: `ag_camera_profile`'s
/// rows, then `apply_white_balance`.
pub(super) fn anchor(global: &crate::image_processing::GlobalAdjustments) -> glam::Mat3 {
    use glam::{Mat3, Vec3};
    let luma = Vec3::new(0.2126, 0.7152, 0.0722);
    let rows = [
        global.ag_profile_row0,
        global.ag_profile_row1,
        global.ag_profile_row2,
    ];
    let profile = Mat3::from_cols(
        Vec3::new(rows[0][0], rows[1][0], rows[2][0]),
        Vec3::new(rows[0][1], rows[1][1], rows[2][1]),
        Vec3::new(rows[0][2], rows[1][2], rows[2][2]),
    );
    let log_gains = Vec3::new(
        global.wb_log_gain_l,
        global.wb_log_gain_m,
        global.wb_log_gain_s,
    );
    let balance = if log_gains == Vec3::ZERO {
        Mat3::IDENTITY
    } else {
        // The matrices get_global_adjustments_from_json hands the shader.
        let to_lms = crate::white_balance::rgb_to_lms();
        let from_lms = to_lms.inverse();
        let gains = Mat3::from_diagonal(Vec3::new(
            log_gains.x.exp(),
            log_gains.y.exp(),
            log_gains.z.exp(),
        ));
        let m = from_lms * gains * to_lms;
        m * (1.0 / luma.dot(m * Vec3::ONE))
    };
    balance * profile
}

/// The copy of `image`, `key` (picture, width, height, rendered), made unless it is
/// the one kept. One that is not to be `kept` is made and not kept.
pub(super) fn copy_of(
    image: &DynamicImage,
    key: (u64, u32, u32, u32),
    kept: bool,
) -> Option<Arc<Copy>> {
    let (width, height) = (key.1 as usize, key.2 as usize);
    let rendered = key.3 != 0;
    let lock = || {
        COPY.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some(c) = lock().as_ref().filter(|c| kept && c.key == key) {
        return Some(c.clone());
    }
    let owned;
    let (pixels, channels): (&[f32], usize) = match image {
        DynamicImage::ImageRgb32F(b) => (b.as_raw(), 3),
        DynamicImage::ImageRgba32F(b) => (b.as_raw(), 4),
        other => {
            owned = other.to_rgb32f();
            (owned.as_raw(), 3)
        }
    };
    // The shader reads a rendered file's values as sRGB-encoded (`srgb_to_linear`).
    let linear = |v: f32| {
        if !rendered {
            v
        } else if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let channel = |k: usize| {
        LocalTone::reduce(width, height, |x, y| {
            linear(pixels[(y * width + x) * channels + k])
        })
    };
    let (r, w, h) = channel(0);
    let copy = Arc::new(Copy {
        key,
        rgb: [r, channel(1).0, channel(2).0],
        width: w,
        height: h,
    });
    if kept {
        *lock() = Some(copy.clone());
    }
    Some(copy)
}

/// The number a `const NAME = …;` line of modules.wgsl holds (a trailing `u`
/// allowed): what the tests of the four local-tone caches tie to their layouts.
#[cfg(test)]
pub(super) fn wgsl_constant(name: &str) -> f64 {
    let wgsl = include_str!("../shaders/modules.wgsl");
    let line = wgsl
        .lines()
        .find(|l| l.starts_with(&format!("const {name} = ")))
        .unwrap_or_else(|| panic!("modules.wgsl has no {name}"));
    let value = line.split('=').nth(1).unwrap().trim();
    let value = value
        .split(';')
        .next()
        .unwrap()
        .trim()
        .trim_end_matches('u');
    value.parse().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weights are the shader's luminance through the profile and white
    /// balance: identity rows and no white balance leave `get_luma`'s.
    #[test]
    fn the_anchor_luminance_is_the_shaders() {
        let all = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({}),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        let w = anchor_luminance(&all.global);
        for (a, b) in w.iter().zip([0.2126f32, 0.7152, 0.0722]) {
            assert!((a - b).abs() < 1e-5, "{w:?}");
        }
    }

    #[test]
    fn the_params_are_on_only_for_the_rule_and_a_slider() {
        use crate::mods::highlight_rule::Rule;
        let mut all = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({ "shadows": 40 }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).on, 1);
        assert_eq!(
            Params::of(Rule::PullShadowsDemosaicProfiles, &all.global, &[]).on,
            0
        );
        // An edit made before RAWmakase v0.12.0's refit keeps v0.11.0's weights.
        // A new edit's words are as they were before the refit.
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).fit_v0_11, 0);
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).fit(), Fit::Skies);
        let before = Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens;
        assert_eq!(Params::of(before, &all.global, &[]).on, 1);
        assert_eq!(Params::of(before, &all.global, &[]).fit(), Fit::V0_11);
        all.global.shadows = 0.0;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).on, 0);
        let mut mask = crate::image_processing::MaskAdjustments::default();
        mask.highlights = -0.3;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[mask]).on, 1);
        // A new edit's masks take Camera Raw's mask curve; one made before keeps
        // them as they are, and nothing curves where the rule is off.
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[mask]).mask_tone, 1);
        let fringe = Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe;
        assert_eq!(Params::of(fringe, &all.global, &[mask]).mask_tone, 0);
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).mask_tone, 0);
        assert_eq!(
            Params::of(Rule::PullShadowsDemosaicProfiles, &all.global, &[mask]).mask_tone,
            0
        );
    }

    /// RAWmakase 992eabdc's test of `mask_tone`: Camera Raw's measured ratios, odd,
    /// rising, and along the identity past ±100.
    #[test]
    // 0.318 is a measured ratio, not 1/π.
    #[allow(clippy::approx_constant)]
    fn a_masks_tone_follows_camera_raws_curve() {
        for (v, want) in [(0.25f32, 0.318f32), (0.5, 0.586), (0.75, 0.811), (1., 1.)] {
            assert!((mask_tone(v) - want).abs() < 0.005, "{v}: {}", mask_tone(v));
            assert_eq!(mask_tone(-v), -mask_tone(v));
        }
        assert_eq!(mask_tone(0.), 0.);
        let mut last = -3f32;
        for i in -200..=200 {
            let v = mask_tone(i as f32 / 100.);
            assert!(v > last, "{i}");
            last = v;
        }
        assert_eq!(mask_tone(1.5), 1.5);
    }

    /// The shader's twin renders the same curve: a grey ramp through a full mask at a
    /// slider value looks as the same ramp does through the rule before the curve
    /// existed, with the value [`mask_tone`] gives (the shader reads the slider over
    /// 120, and applies the curve to it times 1.2).
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_shaders_mask_curve_is_the_same() {
        use crate::gpu_processing::RenderRequest;
        use crate::mods::highlight_rule::Rule;
        let ctx = super::super::render_check::device();
        let (w, h) = (64u32, 8u32);
        let image = DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(w, h, |x, _| {
            let v = 2f32.powf(-8.0 + 8.0 * x as f32 / (w - 1) as f32);
            image::Rgb([v, v * 0.9, v * 0.8])
        }));
        let full = Arc::new(image::GrayImage::from_pixel(w, h, image::Luma([255u8])));
        let render = |rule: Rule, shadows: f32, highlights: f32| -> Vec<f32> {
            let mut all = crate::image_processing::get_all_adjustments_from_json(
                &serde_json::json!({}),
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            all.mask_count = 1;
            all.mask_adjustments[0].shadows = shadows;
            all.mask_adjustments[0].highlights = highlights;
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
                    mask_bitmaps: std::slice::from_ref(&full),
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
        let before = Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe;
        for v in [0.3f32, 0.5, -0.4] {
            let curved = mask_tone(v * 1.2) / 1.2;
            for (shadows, highlights, by_rust) in [(v, 0.0, (curved, 0.0)), (0.0, v, (0.0, curved))]
            {
                let shader = render(Rule::LATEST, shadows, highlights);
                let rust = render(before, by_rust.0, by_rust.1);
                let raw = render(before, shadows, highlights);
                assert!(
                    worst(&shader, &rust) < 2e-3,
                    "{v}: {}",
                    worst(&shader, &rust)
                );
                // The curve moves the render, so agreeing is not the same as ignoring it.
                assert!(worst(&shader, &raw) > 5e-3, "{v}: {}", worst(&shader, &raw));
            }
        }
    }

    /// Preparing Shadows and Highlights goes on while every worker of rayon's global pool waits on a
    /// lock, as batch thumbnails do on the GPU turn: the caller holds the turn, the
    /// processor and its image cache (mods/gpu_side_pool.rs).
    #[test]
    fn prepares_while_the_global_pool_waits() {
        let image = DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(96, 64, |x, y| {
            let v = if (x / 8 + y / 8) % 2 == 0 { 0.6 } else { 0.03 };
            image::Rgb([v, v * 0.9, v * 0.8])
        }));
        let all = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({ "shadows": 50 }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert!(
            crate::mods::gpu_side_pool::tests::finishes_while_the_global_pool_waits(move || {
                assert!(prepare(&image, None, &all, None).is_some());
            })
        );
    }

    /// A dragged render reads the picture's last map when its own is not kept; the
    /// render at rest always reads its own; an export's is always its own.
    #[test]
    fn a_drag_reads_the_last_map_and_the_render_at_rest_its_own() {
        let image = DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(96, 64, |x, y| {
            let v = if (x / 8 + y / 8) % 2 == 0 { 0.6 } else { 0.03 };
            image::Rgb([v, v * 0.9, v * 0.8])
        }));
        let picture = Some(0x5EED_0001);
        let at = |exposure: f32, drag: bool| {
            let mut all = crate::image_processing::get_all_adjustments_from_json(
                &serde_json::json!({ "shadows": 50 }),
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            all.global.exposure = exposure;
            all.global.ag_local_tone.drag = u32::from(drag);
            all
        };
        let rest = prepare(&image, picture, &at(0.0, false), None).unwrap();
        // Exposure moves while dragged: the last map, not a new one.
        assert_eq!(
            prepare(&image, picture, &at(0.3, true), None).unwrap().id,
            rest.id
        );
        // At rest at the same Exposure: its own map, made now.
        let own = prepare(&image, picture, &at(0.3, false), None).unwrap();
        assert_ne!(own.id, rest.id);
        assert_ne!(own.data, rest.data);
        // And kept: the same again, dragged or not.
        assert_eq!(
            prepare(&image, picture, &at(0.3, true), None).unwrap().id,
            own.id
        );
        assert_eq!(
            prepare(&image, picture, &at(0.0, false), None).unwrap().id,
            rest.id
        );
        // A picture that is not kept (an export) always gets its own.
        let export = prepare(&image, None, &at(0.3, true), None).unwrap();
        assert_eq!(export.data, own.data);
        assert_ne!(export.id, own.id);
    }

    /// An edit made before RAWmakase v0.12.0's refit and one made since read the
    /// same picture through different weights, so neither reads the other's map.
    #[test]
    fn each_fit_makes_its_own_map() {
        let image = DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(96, 64, |x, y| {
            let v = if y < 20 {
                0.9
            } else if (x / 8) % 2 == 0 {
                0.2
            } else {
                0.02
            };
            image::Rgb([v, v * 0.95, v * 0.9])
        }));
        let picture = Some(0x5EED_0002);
        let at = |fit_v0_11: u32| {
            let mut all = crate::image_processing::get_all_adjustments_from_json(
                &serde_json::json!({ "highlights": -100 }),
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            all.global.ag_local_tone.fit_v0_11 = fit_v0_11;
            all
        };
        let skies = prepare(&image, picture, &at(0), None).unwrap();
        let before = prepare(&image, picture, &at(1), None).unwrap();
        assert_ne!(skies.id, before.id);
        assert_ne!(skies.data, before.data);
        // An export, kept nowhere, reads the same weights as the editor.
        assert_eq!(
            prepare(&image, None, &at(1), None).unwrap().data,
            before.data
        );
    }

    #[test]
    fn the_shader_reads_the_data_where_it_is_laid_out() {
        let wgsl = include_str!("../shaders/modules.wgsl");
        let constant = wgsl_constant;
        assert_eq!(constant("AG_LT_CURVE") as usize, layout::CURVE);
        // `rm_lt_curve` writes the level count of `Curve::eval` as numbers.
        let levels = argentum_engine::rm_local_tone::LEVELS;
        for text in [
            format!("* {levels}.0 - 0.5, 0.0, {}.0);", levels - 1),
            format!("min(u32(f), {}u);", levels - 2),
        ] {
            assert!(wgsl.contains(&text), "modules.wgsl has no `{text}`");
        }
        assert_eq!(constant("AG_LT_CURVES_AT") as usize, layout::CURVES_AT);
        assert_eq!(constant("AG_LT_PIX_AT") as usize, layout::PIX_AT);
        assert_eq!(constant("AG_LT_PAIR_AT") as usize, layout::PAIR_AT);
        assert_eq!(constant("AG_LT_GRIDS_AT") as usize, layout::GRIDS_AT);
        assert_eq!(constant("AG_DH_AT") as usize, HAZE_AT);
        assert_eq!(constant("AG_BK_AT") as usize, BLACKS_AT);
        assert_eq!(constant("AG_WH_AT") as usize, WHITES_AT);
        assert_eq!(
            constant("AG_LT_FLOOR") as f32,
            argentum_engine::rm_local_tone::FLOOR
        );
        assert_eq!(
            constant("AG_LT_SAME_POWER") as f32,
            argentum_engine::rm_local_tone::PAIR_SAME_POWER
        );
        assert_eq!(
            constant("AG_LT_OPPOSITE_RATE") as f32,
            argentum_engine::rm_local_tone::PAIR_OPPOSITE_RATE
        );
        // Their t_shadows and t_highlights are the slider over SCALES' 120.
        let all = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({ "shadows": 50, "highlights": -100 }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        let slider = constant("AG_LT_SLIDER") as f32;
        assert!((all.global.shadows * slider - 0.5).abs() < 1e-6);
        assert!((all.global.highlights * slider + 1.0).abs() < 1e-6);
    }
}
