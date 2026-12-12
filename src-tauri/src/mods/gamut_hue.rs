//! A colour the camera matrix puts outside sRGB, brought back in with its hue.
//! From RAWmakase 51416770 (MIT): `clamp_gamut_hue_preserving` in
//! crates/rawmakase-model/src/camera_profiles/mod.rs.
//!
//! WHAT CHANGES
//!
//! The camera matrix turns saturated narrowband light (purple and blue LEDs,
//! amber, stage light) into a colour with a negative channel. Clipping each
//! channel at zero turns it toward another hue: purple and blue go electric
//! blue, amber goes yellow. Here such a colour is pulled along the line toward
//! the grey of its largest channel, just far enough that no channel is
//! negative: the largest channel stays, and so does the hue.
//!
//! WHICH PIXELS
//!
//! Only a colour the sensor measured: every channel at or below white (1.0 in
//! the decode, the sensor's clip). A pixel over white is the sensor's clip or
//! the highlight pull's rebuild (mods/highlight_pull.rs), whose colour was
//! never measured, so it has no hue to keep. Pulling it would only brighten
//! it, and Whites and Highlights read the top of the picture from such pixels,
//! so every pixel of an edit using them would move. It clips each channel, as
//! before.
//!
//! WHICH PHOTOS
//!
//! Edits made since the gamut rule (`highlight_rule::Rule::keeps_gamut_hue`),
//! read by the decode: the rawler fork's `keep_negative_colour` leaves the
//! matrix's negative channels in, and `raw_processing` brings each pixel in
//! here once it is on the scale where 1.0 is white.

/// `rgb` (linear, 1.0 white) with no negative channel: a measured colour
/// pulled toward the grey of its largest channel, keeping its hue; one over
/// white, or one the pull cannot place, clipped channel by channel.
pub fn into_gamut(rgb: [f32; 3]) -> [f32; 3] {
    let max = rgb[0].max(rgb[1]).max(rgb[2]);
    let min = rgb[0].min(rgb[1]).min(rgb[2]);
    if min < 0.0 && max > 0.0 && max <= 1.0 {
        let keep = max / (max - min);
        return rgb.map(|c| (max - (max - c) * keep).max(0.0));
    }
    rgb.map(|c| c.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::into_gamut;

    /// RAWmakase 51416770's test, on linear sRGB: no negative channel, the
    /// largest where it was, the middle one at the same place between the
    /// others, and the result scales with exposure.
    #[test]
    fn a_measured_colour_keeps_its_hue() {
        let purple = [0.161, -0.172, 0.617];
        let q = into_gamut(purple);
        assert!(q.iter().all(|v| *v >= 0.0) && q[1].abs() < 1e-6, "{q:?}");
        assert_eq!(q[2], purple[2]);
        let place = |p: [f32; 3]| (p[0] - p[1]) / (p[2] - p[1]);
        assert!(
            (place(q) - place(purple)).abs() < 1e-5,
            "{purple:?} -> {q:?}"
        );
        let half = into_gamut(purple.map(|v| v * 0.5));
        for c in 0..3 {
            assert!((half[c] - 0.5 * q[c]).abs() < 1e-6, "{half:?} vs {q:?}");
        }
    }

    /// Inside the gamut nothing moves; over white, or with nothing positive to
    /// pull toward, each channel clips as before.
    #[test]
    fn the_rest_is_as_before() {
        for inside in [[0.18, 0.20, 0.16], [0.0, 0.3, 0.9], [2.0, 1.5, 0.0]] {
            assert_eq!(into_gamut(inside), inside);
        }
        assert_eq!(into_gamut([1.6, 0.9, -0.2]), [1.6, 0.9, 0.0]);
        assert_eq!(into_gamut([-0.1, -0.2, 0.0]), [0.0, 0.0, 0.0]);
    }
}
