//! Hot pixels: single stuck bright photosites, repaired on the mosaic before
//! anything reads it.
//!
//! One bright photosite demosaics into a coloured cross, shows in a long
//! exposure and marks a clean frame as clipped. A photosite is one when it
//! stands two stops above every photosite of the 5 x 5 square around it, of
//! any colour; it takes the median of those of its own colour. A star or a
//! sharp edge spills into a neighbour and is kept.
//!
//! FROM RAWMAKASE
//!
//! `crates/rawmakase-decode/src/raw/hot_pixels.rs` @ 7b23d0861 (MIT): the
//! floor, the two-stop rule, the signed median, deciding every repair from
//! the unchanged mosaic and leaving a two-photosite border, with its tests.
//!
//! WHAT CHANGED IN THE COPY
//!
//! RAWmakase keeps its mosaic as floats, black taken off and white at 1.0.
//! Here the mosaic is rawler's integers, so each sample is read on that scale
//! (with the levels the develop uses) and a repair is written back in the
//! sensor's own units. Only the active area is judged. The decode cannot be
//! cancelled here, and an integer sample cannot be non-finite, so those two
//! guards and their tests are gone.
//!
//! Bayer and X-Trans mosaics. Nothing for an image of more than one value a
//! pixel (linear DNG, sRAW), a monochrome one, or a float one (a merge,
//! whose frames were repaired as they were decoded).

use rawler::cfa::CFA;
use rawler::rawimage::{RawImage, RawImageData, RawPhotometricInterpretation};
use rayon::prelude::*;

use crate::rawler_develop::scaling::black_as_bayer_array;

/// A spike six stops below sensor white can still show up in lifted shadows.
/// At high ISO the surrounding noise sets a higher threshold.
const FLOOR: f32 = 1. / 64.;

/// How far around a photosite its neighbours are read, and so the border that
/// is left alone, px.
const REACH: usize = 2;

/// The mosaic as the rule reads it: black 0, white 1, by the levels of each
/// photosite's place in the 2 x 2 block.
struct Mosaic<'a> {
    data: &'a [u16],
    stride: usize,
    cfa: &'a CFA,
    black: [f32; 4],
    range: [f32; 4],
}

impl Mosaic<'_> {
    fn level(&self, row: usize, col: usize) -> f32 {
        let p = (row % 2) * 2 + col % 2;
        (f32::from(self.data[row * self.stride + col]) - self.black[p]) / self.range[p]
    }

    /// The photosite's colour; a second green counts as green.
    fn colour(&self, row: usize, col: usize) -> usize {
        match self.cfa.color_at(row, col) {
            3 => 1,
            c => c,
        }
    }

    /// The sample that replaces the one at `row`, `col`, if it is a hot pixel.
    fn replacement(&self, row: usize, col: usize) -> Option<u16> {
        let peak = self.level(row, col);
        if peak <= FLOOR {
            return None;
        }
        // Stars and sharp edges can have support in another color. Require two
        // stops of separation from every neighbor, counting noise of either
        // sign. Most daylight samples fail on the first of the four nearest.
        let quiet = |v: f32| v.abs() < peak * 0.25;
        let nearest = [
            (row, col - 1),
            (row, col + 1),
            (row - 1, col),
            (row + 1, col),
        ];
        if !nearest.into_iter().all(|(r, c)| quiet(self.level(r, c))) {
            return None;
        }
        let channel = self.colour(row, col);
        let mut same = [0f32; 24];
        let mut n = 0;
        for r in row - REACH..=row + REACH {
            for c in col - REACH..=col + REACH {
                if r == row && c == col {
                    continue;
                }
                let v = self.level(r, c);
                if !quiet(v) {
                    return None;
                }
                if self.colour(r, c) == channel {
                    same[n] = v;
                    n += 1;
                }
            }
        }
        if n == 0 {
            return None;
        }
        // Keep the median signed, as the demosaic keeps noise below black.
        same[..n].sort_unstable_by(f32::total_cmp);
        let median = same[(n - 1) / 2].midpoint(same[n / 2]);
        let p = (row % 2) * 2 + col % 2;
        // `as` saturates at the ends of u16.
        Some((self.black[p] + median * self.range[p]).round() as u16)
    }
}

/// Repairs the hot pixels of a decoded mosaic and says how many. Every repair
/// is decided on the mosaic as it came in: one repair must not make a nearby
/// sample look isolated.
pub fn suppress(raw: &mut RawImage) -> usize {
    let RawPhotometricInterpretation::Cfa(config) = &raw.photometric else {
        return 0;
    };
    let RawImageData::Integer(data) = &raw.data else {
        return 0;
    };
    let (width, height) = (raw.width, raw.height);
    if raw.cpp != 1 || raw.blacklevel.levels.is_empty() || data.len() < width * height {
        return 0;
    }
    let (left, top, right, bottom) = raw.active_area.map_or((0, 0, width, height), |a| {
        (
            a.p.x,
            a.p.y,
            (a.p.x + a.d.w).min(width),
            (a.p.y + a.d.h).min(height),
        )
    });
    if right < left + 2 * REACH + 1 || bottom < top + 2 * REACH + 1 {
        return 0;
    }
    let black = black_as_bayer_array(&raw.blacklevel);
    let white = raw.whitelevel.as_bayer_array();
    let range: [f32; 4] = std::array::from_fn(|i| white[i] - black[i]);
    if range.iter().any(|&r| r <= 0.0) {
        return 0;
    }
    let mosaic = Mosaic {
        data,
        stride: width,
        cfa: &config.cfa,
        black,
        range,
    };
    let repairs: Vec<(usize, u16)> = (top + REACH..bottom - REACH)
        .into_par_iter()
        .flat_map_iter(|row| {
            let mosaic = &mosaic;
            (left + REACH..right - REACH)
                .filter_map(move |col| mosaic.replacement(row, col).map(|v| (row * width + col, v)))
        })
        .collect();
    let RawImageData::Integer(data) = &mut raw.data else {
        return 0;
    };
    for &(i, value) in &repairs {
        data[i] = value;
    }
    repairs.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rawler::decoders::Camera;
    use rawler::pixarray::PixU16;
    use rawler::rawimage::{BlackLevel, CFAConfig, WhiteLevel};

    const BAYER: &str = "RGGB";
    const XTRANS: &str = "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG";

    const BLACK: u16 = 512;
    const RANGE: u16 = 1024;

    /// The sample that reads as `level` on the 0..1 scale.
    fn sample(level: f32) -> u16 {
        (f32::from(BLACK) + level * f32::from(RANGE)).round() as u16
    }

    fn mosaic(pattern: &str, size: usize, value: impl Fn(usize) -> u16) -> RawImage {
        let cfa = CFA::new(pattern);
        let data: Vec<u16> = (0..size * size)
            .map(|i| value(cfa.color_at(i / size, i % size)))
            .collect();
        RawImage::new(
            Camera::new(),
            PixU16::new_with(data, size, size),
            1,
            [2.0, 1.0, 1.5, f32::NAN],
            RawPhotometricInterpretation::Cfa(CFAConfig::new(&cfa, &Default::default())),
            Some(BlackLevel::new(&[u32::from(BLACK)], 1, 1, 1)),
            Some(WhiteLevel::new(vec![u32::from(BLACK + RANGE)])),
            false,
        )
    }

    /// Dark noise, a different value for each colour, some below black.
    fn dark(pattern: &str, size: usize) -> RawImage {
        mosaic(pattern, size, |colour| {
            [BLACK - 2, BLACK + 3, BLACK + 5][colour]
        })
    }

    fn samples(raw: &mut RawImage) -> &mut Vec<u16> {
        match &mut raw.data {
            RawImageData::Integer(v) => v,
            RawImageData::Float(_) => unreachable!("built from integers"),
        }
    }

    #[test]
    fn isolated_spikes_take_their_own_color_at_every_phase() {
        for pattern in [BAYER, XTRANS] {
            let mut raw = dark(pattern, 43);
            let clean = samples(&mut raw).clone();
            // Seven steps visit each phase of both patterns without overlapping windows.
            let mut spikes = 0;
            for y in (3..40).step_by(7) {
                for x in (3..40).step_by(7) {
                    samples(&mut raw)[y * 43 + x] = sample(if x < 20 { 0.03 } else { 1. });
                    spikes += 1;
                }
            }
            assert_eq!(suppress(&mut raw), spikes, "{pattern}");
            assert_eq!(*samples(&mut raw), clean, "{pattern}");
        }
    }

    #[test]
    fn the_median_keeps_below_black_noise_signed() {
        let mut raw = dark(BAYER, 5);
        for (i, v) in [0, 2, 4, 10, 14, 20, 22, 24]
            .into_iter()
            .zip([-9i16, -7, -4, -3, -1, 2, 5, 20])
        {
            samples(&mut raw)[i] = BLACK.wrapping_add_signed(v);
        }
        samples(&mut raw)[12] = sample(0.5);
        assert_eq!(suppress(&mut raw), 1);
        assert_eq!(samples(&mut raw)[12], BLACK - 2);
    }

    #[test]
    fn a_weak_spike_must_still_clear_the_noise_floor() {
        let mut raw = mosaic(BAYER, 9, |_| BLACK + 1);
        samples(&mut raw)[2 * 9 + 2] = BLACK + RANGE / 64;
        samples(&mut raw)[6 * 9 + 6] = sample(0.02);
        assert_eq!(suppress(&mut raw), 1);
        assert_eq!(samples(&mut raw)[2 * 9 + 2], BLACK + RANGE / 64);
        assert_eq!(samples(&mut raw)[6 * 9 + 6], BLACK + 1);
    }

    #[test]
    fn stars_edges_and_shadow_noise_survive() {
        let mut raw = dark(BAYER, 25);
        let mut set = |x: usize, y: usize, v: f32| samples(&mut raw)[y * 25 + x] = sample(v);
        set(4, 4, 0.07);
        set(5, 4, 0.03);
        set(12, 4, 1.);
        set(13, 5, 0.25);
        set(20, 4, 0.6);
        set(22, 6, 0.4);
        for x in 2..23 {
            set(x, 12, if x % 2 == 0 { 0.7 } else { 0.01 });
        }
        set(12, 20, -0.1);
        set(20, 20, 0.04);
        set(20, 19, -0.012);
        set(1, 1, 1.);
        let original = samples(&mut raw).clone();
        assert_eq!(suppress(&mut raw), 0);
        assert_eq!(*samples(&mut raw), original);
    }

    #[test]
    fn a_mosaic_smaller_than_the_window_is_unchanged() {
        for size in 2..5 {
            let mut raw = dark(BAYER, size);
            samples(&mut raw)[size * size / 2] = sample(1.);
            let original = samples(&mut raw).clone();
            assert_eq!(suppress(&mut raw), 0);
            assert_eq!(*samples(&mut raw), original);
        }
    }

    #[test]
    fn a_repair_does_not_expose_a_second_peak() {
        let mut raw = dark(BAYER, 7);
        samples(&mut raw)[24] = sample(0.8);
        samples(&mut raw)[25] = sample(0.04);
        assert_eq!(suppress(&mut raw), 1);
        assert_eq!(samples(&mut raw)[24], BLACK + 5);
        assert_eq!(samples(&mut raw)[25], sample(0.04));
    }

    /// What a night sky and a fine pattern keep: stars of one, two and three
    /// photosites, and a checker of single photosites. Only the lone one goes.
    #[test]
    fn stars_of_two_photosites_and_a_fine_checker_are_kept() {
        let size = 64;
        let mut raw = dark(BAYER, size);
        // A star of one photosite, of two side by side, of two on a diagonal
        // and of three in a corner shape.
        let lone = [(8, 8)];
        let stars: [&[(usize, usize)]; 3] = [
            &[(24, 8), (24, 9)],
            &[(40, 8), (41, 9)],
            &[(8, 24), (8, 25), (9, 24)],
        ];
        for &(row, col) in lone.iter().chain(stars.into_iter().flatten()) {
            samples(&mut raw)[row * size + col] = sample(0.9);
        }
        // A checker one photosite fine, and one of 2 x 2 squares.
        for row in 40..56 {
            for col in 4..20 {
                if (row + col) % 2 == 0 {
                    samples(&mut raw)[row * size + col] = sample(0.8);
                }
                if (row / 2 + col / 2) % 2 == 0 {
                    samples(&mut raw)[row * size + col + 24] = sample(0.8);
                }
            }
        }
        let original = samples(&mut raw).clone();
        assert_eq!(suppress(&mut raw), 1);
        let changed: Vec<usize> = samples(&mut raw)
            .iter()
            .zip(&original)
            .enumerate()
            .filter_map(|(i, (a, b))| (a != b).then_some(i))
            .collect();
        assert_eq!(changed, [8 * size + 8]);
    }
}
