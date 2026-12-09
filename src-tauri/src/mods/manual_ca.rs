//! The manual Chromatic Aberration sliders (Crop panel, "Manual fringe") through
//! the main shader. RapidRAW 68504f7f8 samples red and blue bilinearly at the
//! shifted position; before it they were read at the rounded whole pixel, so a
//! shift under half a pixel did nothing and larger ones stepped. Edits made since
//! the fringe rule (`highlight_rule.rs`) take the fraction; those before keep the
//! whole pixel, so their renders stay as they were.

#[cfg(test)]
pub(crate) mod tests {
    use crate::image_processing::GpuContext;

    const W: u32 = 64;
    const H: u32 = 8;
    /// The red step: 0.2 left of it, 0.8 from it on. Green and blue are flat.
    const EDGE: u32 = 48;

    /// The middle row (no vertical shift there) with the two sliders at `rc` and `by`,
    /// through the plain tone mapper so each channel stays its own, by the latest rule.
    fn row(ctx: &GpuContext, rc: i32, by: i32) -> Vec<[f32; 3]> {
        row_by(ctx, rc, by, true)
    }

    fn row_by(ctx: &GpuContext, rc: i32, by: i32, by_fraction: bool) -> Vec<[f32; 3]> {
        let image = image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(W, H, |x, _| {
            image::Rgb([if x < EDGE { 0.2 } else { 0.8 }, 0.4, 0.3])
        }));
        let mut all = crate::image_processing::get_all_adjustments_from_json(
            &serde_json::json!({
                "chromaticAberrationRedCyan": rc,
                "chromaticAberrationBlueYellow": by,
            }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        all.global.raw_tone_mode = 0;
        all.global.tonemapper_mode = 0;
        assert_eq!(
            all.global.ag_fringe_by_fraction, 1,
            "a new edit takes the fraction"
        );
        all.global.ag_fringe_by_fraction = u32::from(by_fraction);
        let out = crate::mods::export_precision::render_high_precision(
            ctx,
            &image,
            crate::gpu_processing::RenderRequest {
                adjustments: all,
                mask_bitmaps: &[],
                lut: None,
                roi: None,
            },
        )
        .expect("renders")
        .to_rgb32f();
        (0..W).map(|x| out.get_pixel(x, H / 2).0).collect()
    }

    /// The pixel at the step sits 16 px right of the centre. Red/Cyan +20 shifts red
    /// there by 0.032 px, which the rounded read lost; +100 by 0.16 px. Both now take
    /// a fraction of the darker neighbour, more for the larger shift, and green and
    /// blue stay put. −100 pulls red from the right (0.15 px at the pixel before the
    /// step), and Blue/Yellow leaves red alone. An edit made before the fringe rule
    /// still rounds: +20 leaves the pixel as it was, +100 too (0.16 px rounds to 0),
    /// and a 1.6 px shift (+1000 is past the slider, but the shader takes it) takes
    /// the whole pixel two to the left.
    pub(crate) fn a_sub_pixel_shift_moves_colour_by_a_fraction(ctx: &GpuContext) {
        let off = row(ctx, 0, 0);
        let (dark, bright) = (off[EDGE as usize - 1][0], off[EDGE as usize][0]);
        assert!(bright - dark > 0.1, "the step renders: {dark} -> {bright}");

        let small = row(ctx, 20, 0)[EDGE as usize];
        let large = row(ctx, 100, 0)[EDGE as usize];
        assert!(
            small[0] < bright - 1e-3 && small[0] > dark,
            "a 0.03 px shift moves red a little: {dark} < {} < {bright}",
            small[0]
        );
        assert!(
            large[0] < small[0] - 1e-3 && large[0] > dark,
            "a 0.16 px shift moves it further, still part way: {}",
            large[0]
        );
        for got in [small, large] {
            assert!((got[1] - off[EDGE as usize][1]).abs() < 1e-6, "green stays");
            assert!((got[2] - off[EDGE as usize][2]).abs() < 1e-6, "blue stays");
        }

        let pulled = row(ctx, -100, 0)[EDGE as usize - 1][0];
        assert!(
            pulled > dark + 1e-3 && pulled < bright,
            "−100 takes part of the brighter pixel: {pulled}"
        );
        let blue_only = row(ctx, 0, 100);
        assert!((blue_only[EDGE as usize][0] - bright).abs() < 1e-6);

        for rc in [20, 100] {
            let old = row_by(ctx, rc, 0, false);
            assert_eq!(
                old[EDGE as usize], off[EDGE as usize],
                "an older edit at {rc}"
            );
        }
        let stepped = row_by(ctx, 1000, 0, false)[EDGE as usize];
        let two_left = off[EDGE as usize - 2][0];
        assert!(
            (stepped[0] - two_left).abs() < 1e-6,
            "a whole-pixel step: {} against {two_left}",
            stepped[0]
        );
    }

    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_sub_pixel_shift_moves_colour_by_a_fraction() {
        a_sub_pixel_shift_moves_colour_by_a_fraction(&super::super::render_check::device());
    }
}
