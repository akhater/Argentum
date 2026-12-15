//! The HDR merge of aligned frames into one picture. Taken out of the
//! `merge_hdr` command so the memory it holds can be measured and held
//! (audit 2026-12-14, H3).

use crate::hdr_deghosting::HdrFrame;
use crate::image_processing::apply_linear_to_srgb;
use image::DynamicImage;
use image_hdr::hdr_merge_images;
use image_hdr::input::HDRInput;

/// Merges the frames into one display-referred picture.
///
/// Takes the frames, not a borrow: `HDRInput::with_image` copies a frame into
/// an ndarray (12 bytes a pixel), so each frame is released as its input is
/// built and the copies are not held twice through the merge.
pub fn merge_frames(frames: Vec<HdrFrame>) -> Result<DynamicImage, String> {
    let mut images: Vec<HDRInput> = Vec::with_capacity(frames.len());
    for (path, img, exposure, gain) in frames {
        let input = HDRInput::with_image(&img, exposure, gain)
            .map_err(|e| format!("Failed to prepare HDR input for {}: {}", path, e))?;
        images.push(input);
        // `img` goes out of scope here, before the next frame is copied.
    }

    log::info!("Starting HDR merge of {} images", images.len());
    let mut hdr_merged = hdr_merge_images(&mut images.into()).map_err(|e| e.to_string())?;
    hdr_merged =
        image_hdr::stretch::apply_histogram_stretch(&hdr_merged).map_err(|e| e.to_string())?;
    hdr_merged = apply_linear_to_srgb(hdr_merged);
    log::info!("HDR merge completed");
    Ok(hdr_merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb32FImage;
    use std::hash::{Hash, Hasher};
    use std::time::Duration;

    const W: u32 = 500;
    const H: u32 = 400;

    /// Three exposures of one scene, as the loader hands them over.
    fn frames() -> Vec<HdrFrame> {
        [(10u64, 1.0f32), (20, 1.0), (40, 1.0)]
            .iter()
            .enumerate()
            .map(|(k, &(ms, gain))| {
                let scale = 0.25 * (1 << k) as f32;
                let img = Rgb32FImage::from_fn(W, H, |x, y| {
                    let base = ((x * 7 + y * 3) % 251) as f32 / 251.0;
                    let v = (0.02 + base * scale).min(1.0);
                    image::Rgb([v, v * 0.9 + 0.01, v * 0.8 + 0.02])
                });
                (
                    format!("frame{k}.tif"),
                    DynamicImage::ImageRgb32F(img),
                    Duration::from_millis(ms),
                    gain,
                )
            })
            .collect()
    }

    /// The merge as the command did it before the frames were consumed: the
    /// frames stay alive, borrowed, until the end.
    fn merge_keeping_frames(frames: &[HdrFrame]) -> DynamicImage {
        let images: Vec<HDRInput> = frames
            .iter()
            .map(|(_, img, exposure, gains)| HDRInput::with_image(img, *exposure, *gains).unwrap())
            .collect();
        let mut merged = hdr_merge_images(&mut images.into()).unwrap();
        merged = image_hdr::stretch::apply_histogram_stretch(&merged).unwrap();
        apply_linear_to_srgb(merged)
    }

    fn fingerprint(image: &DynamicImage) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        image.dimensions_hash(&mut hasher);
        hasher.finish()
    }

    trait Fingerprint {
        fn dimensions_hash(&self, hasher: &mut impl Hasher);
    }
    impl Fingerprint for DynamicImage {
        fn dimensions_hash(&self, hasher: &mut impl Hasher) {
            (self.width(), self.height()).hash(hasher);
            for v in self.to_rgb32f().as_raw() {
                v.to_bits().hash(hasher);
            }
        }
    }

    #[test]
    fn the_merged_picture_is_what_it_was() {
        let kept = merge_keeping_frames(&frames());
        let consumed = merge_frames(frames()).unwrap();
        assert_eq!(fingerprint(&consumed), fingerprint(&kept));
    }

    #[test]
    fn a_bad_exposure_names_its_frame() {
        let mut bad = frames();
        bad[1].2 = Duration::ZERO;
        let err = merge_frames(bad).unwrap_err();
        assert!(err.contains("frame1.tif"), "{err}");
    }

    /// Runs `work` with every parallel loop in it on one thread, so the peak
    /// it holds is the same on every run (the library merges with `rayon`,
    /// and how many working copies exist at once otherwise depends on timing).
    /// Its thread is counted like `peak_bytes`'s own.
    fn on_one_thread(work: impl FnOnce() -> DynamicImage + Send) -> DynamicImage {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .start_handler(|_| crate::mods::mem_probe::count_this_thread())
            .build()
            .unwrap();
        pool.install(work)
    }

    /// Peak over building three frames and merging them, on one thread. The
    /// old way keeps the frames alive to the end (`before`); this way each is
    /// released as its input is built (`after`), so the peak drops by the
    /// three frames (12 B/px each) and the inputs, the library's own working
    /// copies and the result remain. Both numbers are exact, run to run.
    #[test]
    fn merging_does_not_hold_the_frames_beside_their_inputs() {
        let px = (W * H) as usize;
        let frame_bytes = 12 * px;
        let (_, before) = crate::mods::mem_probe::peak_bytes(|| {
            on_one_thread(|| merge_keeping_frames(&frames()))
        });
        let (_, after) = crate::mods::mem_probe::peak_bytes(|| {
            on_one_thread(|| merge_frames(frames()).unwrap())
        });
        println!("PEAK before {before} after {after}");
        // Three frames are no longer held beside their inputs; a frame of
        // slack for the allocator's bookkeeping.
        assert!(
            after + 2 * frame_bytes <= before,
            "{after} bytes held, the frames kept gave {before}"
        );
        assert!(
            after <= 120 * px,
            "{after} bytes held, allowed {}",
            120 * px
        );
    }
}
