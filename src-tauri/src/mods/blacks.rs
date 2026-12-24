//! Tests of negative Blacks as the engine renders it (the engine's `rm_blacks`): which edits take
//! the response, and how a mask's Blacks adds to the global one.

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use image::DynamicImage;

    use crate::image_processing::AllAdjustments;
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

    /// The kept gains are shared by these tests: one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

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
}
