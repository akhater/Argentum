//! Dehaze by RAWmakase's haze model, for edits made since it.
//!
//! The engine's `rm_haze` holds the model: the photo's airlight and haze density,
//! measured on a small copy of the picture at Exposure 0, applied per pixel at the
//! render's Exposure. This module measures it from local tone's copy of the picture
//! (`local_tone::copy_of`), in the values the shader has at its local tone anchor
//! (the camera profile and white balance) taken to linear ProPhoto, and hands the
//! shader the haze after the map and curves in `ag_local_tone`
//! (`local_tone::HAZE_AT`). Edits made before the model keep RapidRAW's Dehaze: the
//! photo's mark says which (`highlight_rule::Rule::dehazes_by_rule`).
//!
//! The haze does not move with Exposure, so a Dehaze or Exposure tick only sends the
//! shader its sliders; it is measured again for a new profile or white balance, the
//! last few kept. While a slider is dragged (`Params::drag`) and the haze for the
//! render's profile and white balance is not kept, the render reads the picture's
//! last one, as local tone does with its map.

use std::sync::{Arc, Mutex};

use argentum_engine::colour::{SRGB_TO_PROPHOTO, mul};
use argentum_engine::rm_haze::Haze;
use image::DynamicImage;

use super::local_tone::{Prepared, anchor, copy_of};
use crate::image_processing::AllAdjustments;

/// A copy's haze, by what it was measured from: the copy's key and the anchor's
/// matrix.
type Kept = Vec<((u64, u32, u32, u32), [u32; 9], Arc<Prepared>)>;

static KEPT: Mutex<Kept> = Mutex::new(Vec::new());
/// How many are kept: a white balance's few last positions.
const KEEP: usize = 4;

/// The haze a render of `image` with `adjustments` reads, when its
/// `ag_local_tone.dehaze` is on. `picture` names the picture as the GPU's image
/// cache does (its transform hash); one with none (an export's) is measured fresh
/// and not kept.
pub fn prepare(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Arc<Prepared>> {
    // Under the GPU turn, the processor and its image cache: all of it, the copy and the
    // measures too, off rayon's global pool (mods/gpu_side_pool.rs).
    super::gpu_side_pool::install(|| made(image, picture, adjustments))
}

fn made(
    image: &DynamicImage,
    picture: Option<u64>,
    adjustments: &AllAdjustments,
) -> Option<Arc<Prepared>> {
    let global = &adjustments.global;
    if global.ag_local_tone.dehaze == 0 {
        return None;
    }
    let rendered = global.is_raw_image == 0;
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    let key = (picture.unwrap_or(0), width, height, u32::from(rendered));
    let to_anchor = anchor(global);
    let setting = to_anchor.to_cols_array().map(f32::to_bits);
    let lock = || {
        KEPT.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    let kept = picture.is_some();
    if kept {
        let all = lock();
        if let Some((_, _, p)) = all.iter().find(|(k, s, _)| *k == key && *s == setting) {
            return Some(p.clone());
        }
        // Dragged: the picture's last haze, at whatever size its render was.
        let same_picture = |k: &(u64, u32, u32, u32)| k.0 == key.0 && k.3 == key.3;
        if global.ag_local_tone.drag != 0
            && let Some((_, _, p)) = all.iter().find(|(k, _, _)| same_picture(k))
        {
            return Some(p.clone());
        }
    }
    let copy = copy_of(image, key, kept)?;
    let scene: Vec<[f32; 3]> = (0..copy.width * copy.height)
        .map(|i| {
            let rgb = glam::Vec3::new(copy.rgb[0][i], copy.rgb[1][i], copy.rgb[2][i]);
            mul(SRGB_TO_PROPHOTO, (to_anchor * rgb).to_array())
        })
        .collect();
    let haze = Haze::new(&scene, copy.width, copy.height, rendered);
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let prepared = Arc::new(Prepared {
        id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        data: haze.gpu_data(),
    });
    if kept {
        let mut all = lock();
        all.retain(|(k, s, _)| !(*k == copy.key && *s == setting));
        all.insert(0, (copy.key, setting, prepared.clone()));
        all.truncate(KEEP);
    }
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

    /// A hazy picture: dark ground under a bright veil that thickens upward.
    fn hazy() -> DynamicImage {
        DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(96, 64, |x, y| {
            let t = 0.3 + 0.6 * y as f32 / 64.0;
            let ground = if (x / 8) % 2 == 0 { 0.02 } else { 0.2 };
            let v = |air: f32| ground * t + air * (1.0 - t);
            image::Rgb([v(0.6), v(0.65), v(0.75)])
        }))
    }

    #[test]
    fn the_params_take_dehaze_only_for_the_rule_and_a_slider() {
        let mut all = adjustments(serde_json::json!({ "dehaze": 30 }));
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).dehaze, 1);
        // Shadows and Highlights stay off: Dehaze alone is not a tone.
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).on, 0);
        let before = Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloats;
        assert_eq!(Params::of(before, &all.global, &[]).dehaze, 0);
        all.global.dehaze = 0.0;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[]).dehaze, 0);
        let mut mask = crate::image_processing::MaskAdjustments::default();
        mask.dehaze = -0.1;
        assert_eq!(Params::of(Rule::LATEST, &all.global, &[mask]).dehaze, 1);
    }

    /// Preparing Dehaze goes on while every worker of rayon's global pool waits on a
    /// lock, as batch thumbnails do on the GPU turn: the caller holds the turn, the
    /// processor and its image cache (mods/gpu_side_pool.rs).
    #[test]
    fn prepares_while_the_global_pool_waits() {
        let image = hazy();
        let all = adjustments(serde_json::json!({ "dehaze": 50 }));
        assert!(
            crate::mods::gpu_side_pool::tests::finishes_while_the_global_pool_waits(move || {
                assert!(prepare(&image, None, &all).is_some());
            })
        );
    }

    /// The haze is measured once per picture and profile: Exposure and Dehaze ticks
    /// read the kept one, a dragged white balance the last one, an export its own.
    #[test]
    fn the_haze_is_kept_across_exposure_and_read_last_while_dragged() {
        let image = hazy();
        let picture = Some(0x5EED_D001);
        let at = |exposure: f32, wb: f32, drag: bool| {
            let mut all = adjustments(serde_json::json!({ "dehaze": 50 }));
            assert_eq!(all.global.ag_local_tone.dehaze, 1);
            all.global.exposure = exposure;
            all.global.wb_log_gain_l = wb;
            all.global.ag_local_tone.drag = u32::from(drag);
            all
        };
        let rest = prepare(&image, picture, &at(0.0, 0.0, false)).unwrap();
        assert_eq!(
            prepare(&image, picture, &at(0.7, 0.0, false)).unwrap().id,
            rest.id
        );
        // White balance moves while dragged: the last haze, not a new one.
        assert_eq!(
            prepare(&image, picture, &at(0.0, 0.2, true)).unwrap().id,
            rest.id
        );
        // At rest: its own, measured now.
        let own = prepare(&image, picture, &at(0.0, 0.2, false)).unwrap();
        assert_ne!(own.id, rest.id);
        assert_ne!(own.data, rest.data);
        // An export's is its own, and the same.
        let export = prepare(&image, None, &at(0.0, 0.2, true)).unwrap();
        assert_ne!(export.id, own.id);
        assert_eq!(export.data, own.data);
        // The haze is the picture's: denser at the top.
        let w = rest.data[0] as usize;
        let density =
            |y: usize| rest.data[argentum_engine::rm_haze::layout::DENSITY_AT + y * w + w / 2];
        assert!(density(2) > density(60), "{} {}", density(2), density(60));
    }

    #[test]
    fn the_shader_reads_the_haze_where_it_is_laid_out() {
        use argentum_engine::rm_haze::layout;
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
        assert_eq!(constant("AG_DH_AIR_AT") as usize, layout::AIR_AT);
        assert_eq!(constant("AG_DH_DENSITY_AT") as usize, layout::DENSITY_AT);
        // Their t_dehaze is the slider over SCALES' 750; the rule takes it over 100.
        let all = adjustments(serde_json::json!({ "dehaze": 50 }));
        let slider = constant("AG_DH_SLIDER") as f32;
        assert!((all.global.dehaze * slider - 0.5).abs() < 1e-6);
    }
}
