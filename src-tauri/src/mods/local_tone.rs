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
pub fn mask_tone(v: f32) -> f32 {
    v * (1.0 + MASK_TONE_BOW * (1.0 - v.abs()).max(0.0))
}

/// How far [`mask_tone`] bows above the identity: ±50 applies 1 + 0.35 / 2 times itself.
const MASK_TONE_BOW: f32 = 0.35;

/// The picture's copy: the mean linear RGB of each of its cells.
pub(super) struct Copy {
    pub(super) key: (u64, u32, u32, u32),
    pub(super) rgb: [Vec<f32>; 3],
    pub(super) width: usize,
    pub(super) height: usize,
}

static COPY: Mutex<Option<Arc<Copy>>> = Mutex::new(None);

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
