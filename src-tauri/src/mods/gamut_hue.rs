//! A colour the camera matrix puts outside ProPhoto, brought back in with its
//! hue. From RAWmakase 51416770 (MIT): `clamp_gamut_hue_preserving` in
//! crates/rawmakase-model/src/camera_profiles/mod.rs.
//!
//! WHAT CHANGES
//!
//! The camera matrix turns saturated narrowband light (purple and blue LEDs,
//! amber, stage light) into a colour with a negative channel even in linear
//! ProPhoto. Clipping each channel at zero turns it toward another hue: purple
//! and blue go electric blue, amber goes yellow. Here, as in RAWmakase, such a
//! colour is pulled in ProPhoto along the line toward the grey of its largest
//! channel, just far enough that no channel is negative: the largest channel
//! stays, and so does the hue. It then goes to sRGB as every colour does, each
//! channel clipped at zero.
//!
//! WHICH PIXELS
//!
//! Only a colour outside ProPhoto: one inside it (every ordinary saturated
//! colour, bright reds, greens and skies included) is not touched, as in
//! RAWmakase. And only a colour the sensor measured: every channel at or below
//! white (1.0 in the decode, the sensor's clip). A pixel over white is the
//! sensor's clip or the highlight pull's rebuild (mods/highlight_pull.rs),
//! whose colour was never measured, so it has no hue to keep; it clips as
//! before.
//!
//! WHICH PHOTOS
//!
//! Edits made since the gamut rule (`highlight_rule::Rule::keeps_gamut_hue`),
//! read by the decode: the rawler fork's `keep_negative_colour` leaves the
//! matrix's negative channels in, and `raw_processing` brings each pixel in
//! here once it is on the scale where 1.0 is white.

use argentum_engine::colour::{PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, mul};

/// `rgb` (linear sRGB, 1.0 white) with no negative channel: a measured colour
/// outside ProPhoto pulled there toward the grey of its largest channel,
/// keeping its hue; then, as every other colour, each sRGB channel clipped at
/// zero.
pub fn into_gamut(rgb: [f32; 3]) -> [f32; 3] {
    let measured = rgb[0].max(rgb[1]).max(rgb[2]) <= 1.0;
    let pro = mul(SRGB_TO_PROPHOTO, rgb);
    let rgb = if measured && pro.iter().any(|c| *c < 0.0) {
        mul(PROPHOTO_TO_SRGB, toward_grey(pro))
    } else {
        rgb
    };
    rgb.map(|c| c.max(0.0))
}

/// RAWmakase's `clamp_gamut_hue_preserving`, on linear ProPhoto: a colour with a
/// negative channel pulled toward the grey of its largest channel until the
/// smallest is zero; any other colour unchanged.
pub fn toward_grey(pro: [f32; 3]) -> [f32; 3] {
    let max = pro[0].max(pro[1]).max(pro[2]);
    let min = pro[0].min(pro[1]).min(pro[2]);
    if min < 0.0 && max > 0.0 {
        let span = max - min;
        if span > 0.0 && span.is_finite() {
            let keep = max / span;
            return pro.map(|c| (max - (max - c) * keep).max(0.0));
        }
    }
    pro
}

#[cfg(test)]
mod tests {
    use super::{into_gamut, toward_grey};
    use argentum_engine::colour::{SRGB_TO_PROPHOTO, mul};

    /// RAWmakase 51416770's test: no negative channel, the largest where it was,
    /// the middle one at the same place between the others, and the result
    /// scales with exposure.
    #[test]
    fn the_pull_keeps_the_hue() {
        let purple = [0.161, -0.172, 0.617];
        let q = toward_grey(purple);
        assert!(q.iter().all(|v| *v >= 0.0) && q[1].abs() < 1e-6, "{q:?}");
        assert_eq!(q[2], purple[2]);
        let place = |p: [f32; 3]| (p[0] - p[1]) / (p[2] - p[1]);
        assert!(
            (place(q) - place(purple)).abs() < 1e-5,
            "{purple:?} -> {q:?}"
        );
        let half = toward_grey(purple.map(|v| v * 0.5));
        for c in 0..3 {
            assert!((half[c] - 0.5 * q[c]).abs() < 1e-6, "{half:?} vs {q:?}");
        }
        assert_eq!(toward_grey([0.2, 0.0, 0.4]), [0.2, 0.0, 0.4]);
    }

    /// A colour outside ProPhoto moves; one outside sRGB but inside ProPhoto, or
    /// over white, clips each channel as before.
    #[test]
    fn only_colours_outside_prophoto_move() {
        // A deep blue LED: negative in ProPhoto too.
        let led = [0.02, -0.05, 0.6];
        assert!(mul(SRGB_TO_PROPHOTO, led).iter().any(|c| *c < 0.0));
        let kept = into_gamut(led);
        assert!(kept.iter().all(|c| *c >= 0.0), "{kept:?}");
        assert_ne!(kept, [0.02, 0.0, 0.6]);
        // A saturated red: outside sRGB, inside ProPhoto.
        let red = [0.7, -0.03, 0.02];
        assert!(mul(SRGB_TO_PROPHOTO, red).iter().all(|c| *c >= 0.0));
        assert_eq!(into_gamut(red), [0.7, 0.0, 0.02]);
        for inside in [[0.18, 0.20, 0.16], [0.0, 0.3, 0.9], [2.0, 1.5, 0.0]] {
            assert_eq!(into_gamut(inside), inside);
        }
        assert_eq!(into_gamut([1.6, -0.5, 0.9]), [1.6, 0.0, 0.9]);
        assert_eq!(into_gamut([-0.1, -0.2, 0.0]), [0.0, 0.0, 0.0]);
    }
}
