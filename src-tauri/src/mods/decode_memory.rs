//! What a RAW decode holds at its peak, over the photo it makes
//! (`preload::DECODE_PEAK_OVER_RESULT`, which the preload and the thumbnail
//! workers size their memory by).
//!
//! A 4 MP synthetic RGGB mosaic goes through the whole develop
//! (`raw_processing::develop_decoded`, at the newest rule: RapidRAW's
//! demosaic, the camera matrix, the gamut rule). One thread, so the number
//! is exact from run to run, as in `hdr_merge`'s memory test.

#[cfg(test)]
mod tests {
    use crate::mods::highlight_rule::Rule;
    use image::DynamicImage;
    use rawler::cfa::CFA;
    use rawler::imgop::xyz::Illuminant;
    use rawler::rawimage::{
        BlackLevel, CFAConfig, RawImage, RawPhotometricInterpretation, WhiteLevel,
    };

    const SIDE: usize = 2048;
    const PIXELS: usize = SIDE * SIDE;

    fn mosaic(pattern: &str) -> RawImage {
        let cfa = CFA::new(pattern);
        let data: Vec<u16> = (0..PIXELS)
            .map(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                let (fx, fy) = (x as f32 / 97.0, y as f32 / 71.0);
                let fine = 0.05 * ((x as f32 * 0.9).sin() * (y as f32 * 1.3).cos());
                let noise = ((x * 7919 + y * 104729) % 997) as f32 / 997.0 * 0.01;
                let rgb = [
                    0.30 + 0.20 * fx.sin(),
                    0.40 + 0.15 * (fx + fy).cos(),
                    0.25 + 0.10 * fy.sin(),
                ];
                let v = rgb[cfa.color_at(y, x).min(2)] + fine + noise;
                (512.0 + v * 13000.0) as u16
            })
            .collect();
        let mut raw = RawImage::new(
            rawler::decoders::Camera::new(),
            rawler::pixarray::PixU16::new_with(data, SIDE, SIDE),
            1,
            [2.0, 1.0, 1.5, f32::NAN],
            RawPhotometricInterpretation::Cfa(CFAConfig::new(&cfa, &Default::default())),
            Some(BlackLevel::new(&[512u32], 1, 1, 1)),
            Some(WhiteLevel::new(vec![16383])),
            false,
        );
        let mut matrices = std::collections::HashMap::new();
        matrices.insert(
            Illuminant::D65,
            vec![
                0.8309, -0.1786, -0.1095, -0.4851, 1.2736, 0.2353, -0.0956, 0.1911, 0.5534,
            ],
        );
        raw.camera_profiles =
            rawler::camera_profile::CameraProfile::from_catalog(&matrices, &Default::default())
                .into_iter()
                .collect();
        raw
    }

    const XTRANS: &str = "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG";

    fn develop(raw: RawImage, fast: bool, rule: Rule) -> DynamicImage {
        crate::raw_processing::develop_decoded(
            raw,
            &[],
            fast,
            &crate::app_settings::AppSettings::default().linear_raw_mode,
            None,
            None,
            rule,
        )
        .expect("develop")
    }

    /// The develop on one thread, counted like `peak_bytes`'s own.
    fn on_one_thread<R: Send>(work: impl FnOnce() -> R + Send) -> R {
        rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .start_handler(|_| crate::mods::mem_probe::count_this_thread())
            .build()
            .unwrap()
            .install(work)
    }

    /// The bits of every sample, as one number: equal when two develops agree
    /// to the last bit.
    fn digest(image: &DynamicImage) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for v in image.as_rgb32f().expect("Rgb32F").as_raw() {
            v.to_bits().hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Every way a RAW is developed: the pattern, the quarter-size draft, the
    /// demosaic of the newest rule and rawler's own of the oldest.
    const CASES: [(&str, &str, bool, Rule); 5] = [
        ("Bayer, RapidRAW's demosaic", "RGGB", false, Rule::LATEST),
        ("X-Trans, RapidRAW's demosaic", XTRANS, false, Rule::LATEST),
        ("Bayer, quarter size", "RGGB", true, Rule::LATEST),
        ("Bayer, rawler's demosaic", "RGGB", false, Rule::Rebuild),
        ("X-Trans, rawler's demosaic", XTRANS, false, Rule::Rebuild),
    ];

    /// Peak over the result of each way, and the digest of its pixels.
    fn peaks() -> Vec<(&'static str, usize, usize, u64)> {
        CASES
            .iter()
            .map(|&(name, pattern, fast, rule)| {
                let raw = mosaic(pattern);
                let (image, peak) = crate::mods::mem_probe::peak_bytes(|| {
                    on_one_thread(|| develop(raw, fast, rule))
                });
                let result = image.as_rgb32f().expect("Rgb32F").as_raw().len() * 4;
                println!(
                    "DECODE {name}: peak {peak} result {result} ratio {:.3} digest {:016x}",
                    peak as f64 / result as f64,
                    digest(&image)
                );
                (name, peak, result, digest(&image))
            })
            .collect()
    }

    /// Measured on 4 MP, one thread, exact from run to run (2026-12-17, with
    /// the develop taking the raw image by value; before it, 3.83 / 3.83 /
    /// 12.7 per quarter-size result / 2.33 / 3.67):
    /// Bayer 1.22, X-Trans 1.38, quarter size 4.0 bytes a pixel of the photo,
    /// rawler's Bayer demosaic 1.17, rawler's X-Trans demosaic 3.17.
    /// The bounds sit a little above.
    #[test]
    fn a_decode_holds_about_its_result_and_never_what_the_copies_took() {
        let peaks = peaks();
        let ratio = |n: usize| peaks[n].1 as f64 / peaks[n].2 as f64;
        assert!(ratio(0) <= 1.3, "Bayer: {:.3} times the result", ratio(0));
        assert!(ratio(1) <= 1.5, "X-Trans: {:.3} times the result", ratio(1));
        assert!(ratio(3) <= 1.3, "Bayer, rawler's: {:.3}", ratio(3));
        // The oldest rule on X-Trans is rawler's own demosaic, whose working
        // copies are its own (it measured 3.67 before this change).
        assert!(ratio(4) <= 3.3, "X-Trans, rawler's: {:.3}", ratio(4));
        // What preload sizes a decode by holds for every pattern of the
        // newest rule and for a Bayer photo of the oldest.
        for n in [0, 1, 3] {
            assert!(
                ratio(n) <= crate::mods::preload::DECODE_PEAK_OVER_RESULT as f64,
                "{}: {:.3}",
                peaks[n].0,
                ratio(n)
            );
        }
        // A thumbnail worker holds the photo's mosaic (2 bytes a pixel) beside
        // the quarter-size decode; the budget counts that.
        let quarter = peaks[2].1 + 2 * PIXELS;
        assert!(
            quarter as u64
                <= crate::mods::worker_budget::THUMBNAIL_PEAK_BYTES_PER_PIXEL * PIXELS as u64,
            "{quarter} bytes for a {PIXELS} pixel photo's thumbnail"
        );
        assert!(peaks[2].1 <= 42 * PIXELS / 10, "{} bytes", peaks[2].1);
    }
}
