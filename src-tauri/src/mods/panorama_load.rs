//! Loading the frames of a panorama: decode, keep the colour picture, find the
//! features and the low-detail mask. Moved out of `panorama_stitching.rs` so
//! the memory it holds can be measured and held (audit 2026-12-14, H2).

use crate::app_settings::AppSettings;
use crate::formats::is_raw_file;
use crate::image_processing::apply_cpu_default_raw_processing;
use crate::panorama_stitching::ImageInfo;
use crate::panorama_utils::processing;
use image::Rgb32FImage;
use nalgebra::Point2;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Frames decoded at once. Each one in flight holds the decode, its 8-bit and
/// gray copies and the mask's integral images, several times the photo, so
/// the count is fixed, not one per core. Two loader threads take the frames;
/// each frame's own parallel work still runs on the global pool. (A two-thread
/// rayon pool, as `file_management.rs` uses for full decodes, also confined
/// that inner work to two threads: loading four RAWs took 21.9 s against 9.8 s.)
const FRAME_LOAD_WORKERS: usize = 2;

/// A loader thread decodes RAWs: room for the decoders' stack use.
const LOADER_STACK_BYTES: usize = 16 << 20;

type BriefPairs = [(Point2<i32>, Point2<i32>)];

/// Loads every frame, in the order given, at most `FRAME_LOAD_WORKERS` at a time.
pub fn load_frames(
    image_paths: &[String],
    settings: &AppSettings,
    progress: &(dyn Fn(String) + Sync),
) -> Vec<Result<ImageInfo, String>> {
    load_frames_with(FRAME_LOAD_WORKERS, image_paths, settings, progress)
}

/// `workers` loader threads of our own take the frames in turn; each frame's
/// inner parallel work (decode, demosaic, mask) runs on the global pool, so a
/// frame keeps every core while no more than `workers` are in flight.
fn load_frames_with(
    workers: usize,
    image_paths: &[String],
    settings: &AppSettings,
    progress: &(dyn Fn(String) + Sync),
) -> Vec<Result<ImageInfo, String>> {
    let brief_pairs = processing::generate_brief_pairs();
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Result<ImageInfo, String>>>> =
        image_paths.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..workers.min(image_paths.len()) {
            let worker = || {
                #[cfg(test)]
                crate::mods::mem_probe::count_this_thread();
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(path) = image_paths.get(i) else {
                        break;
                    };
                    let result = load_frame(i, path, settings, &brief_pairs, progress);
                    *slots[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                }
            };
            let spawned = std::thread::Builder::new()
                .stack_size(LOADER_STACK_BYTES)
                .spawn_scoped(scope, worker);
            if spawned.is_err() {
                break;
            }
        }
    });
    // A frame no thread could be started for is loaded here, in order.
    image_paths
        .iter()
        .enumerate()
        .zip(slots)
        .map(|((i, path), slot)| {
            let done = slot.into_inner().unwrap_or_else(|e| e.into_inner());
            done.unwrap_or_else(|| load_frame(i, path, settings, &brief_pairs, progress))
        })
        .collect()
}

fn load_frame(
    i: usize,
    filename: &str,
    settings: &AppSettings,
    brief_pairs: &BriefPairs,
    progress: &(dyn Fn(String) + Sync),
) -> Result<ImageInfo, String> {
    progress(format!(
        "Processing '{}'",
        Path::new(filename)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
    ));
    println!("  - Processing '{}'", filename);

    let file_bytes =
        fs::read(filename).map_err(|e| format!("Failed to read image {}: {}", filename, e))?;

    let mut dynamic_image = crate::image_loader::load_base_image_from_bytes(
        &file_bytes,
        filename,
        false,
        settings,
        None,
    )
    .map_err(|e| format!("Failed to load image {}: {}", filename, e))?;
    drop(file_bytes);

    if is_raw_file(filename) {
        apply_cpu_default_raw_processing(&mut dynamic_image);
    }

    // The gray picture first; then the colour one is taken over as it is.
    // `into_rgb32f` moves an image that is already Rgb32F, where `to_rgb32f`
    // copied it (12 bytes a pixel) while the decode was still held.
    let gray_full = {
        let color_full_u8 = dynamic_image.to_rgb8();
        image::imageops::colorops::grayscale(&color_full_u8)
    };
    let image_f32: Rgb32FImage = dynamic_image.into_rgb32f();

    let (w, h) = gray_full.dimensions();
    let (new_w, new_h, scale_factor) = processing::calculate_downscale_dimensions(w, h);

    let gray_small = image::imageops::resize(
        &gray_full,
        new_w,
        new_h,
        image::imageops::FilterType::Triangle,
    );

    let low_detail_mask = processing::generate_low_detail_mask(&gray_full);

    let features = processing::find_features(&gray_small, brief_pairs);
    println!("    Found {} features in '{}'", features.len(), filename);

    Ok(ImageInfo {
        id: i,
        filename: filename.to_string(),
        image: image_f32,
        low_detail_mask,
        scale_factor,
        features,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of a scene with flat and textured patches, as files, shifted along x.
    fn write_frames(dir: &Path, count: usize, w: u32, h: u32) -> Vec<String> {
        let _ = fs::create_dir_all(dir);
        (0..count)
            .map(|k| {
                let mut seed = 12345u32 + k as u32;
                let img = image::RgbImage::from_fn(w, h, |x, y| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let n = (seed >> 24) as u8 & 7;
                    let gx = x + 40 * k as u32;
                    let textured = (gx / 64 + y / 64).is_multiple_of(2);
                    let base = ((gx * 3 + y * 2) % 256) as u8;
                    let v = if textured {
                        base.wrapping_add(n * 9)
                    } else {
                        128 + n
                    };
                    image::Rgb([v, v.wrapping_add(20), 255 - v])
                });
                let path = dir.join(format!("frame{k}.png"));
                img.save(&path).unwrap();
                path.to_string_lossy().to_string()
            })
            .collect()
    }

    /// A frame as the loader built it before the memory change: the colour
    /// picture copied with `to_rgb32f`, and the low-detail mask from integral
    /// images held as `u64` sums and `u128` squares.
    fn old_frame(path: &str, brief_pairs: &BriefPairs) -> ImageInfo {
        let bytes = fs::read(path).unwrap();
        let dynamic = crate::image_loader::load_base_image_from_bytes(
            &bytes,
            path,
            false,
            &AppSettings::default(),
            None,
        )
        .unwrap();
        let image = dynamic.to_rgb32f();
        let gray_full = image::imageops::colorops::grayscale(&dynamic.to_rgb8());
        let (w, h) = gray_full.dimensions();
        let (new_w, new_h, scale_factor) = processing::calculate_downscale_dimensions(w, h);
        let gray_small = image::imageops::resize(
            &gray_full,
            new_w,
            new_h,
            image::imageops::FilterType::Triangle,
        );
        ImageInfo {
            id: 0,
            filename: path.to_string(),
            image,
            low_detail_mask: old_low_detail_mask(&gray_full),
            scale_factor,
            features: processing::find_features(&gray_small, brief_pairs),
        }
    }

    fn old_low_detail_mask(gray: &image::GrayImage) -> image::GrayImage {
        let (width, height) = gray.dimensions();
        let at = |x: u32, y: u32| (y * width + x) as usize;
        let mut sat = vec![0u64; (width * height) as usize];
        let mut sat_sq = vec![0u128; sat.len()];
        for y in 0..height {
            let (mut row, mut row_sq) = (0u64, 0u128);
            for x in 0..width {
                let v = gray.get_pixel(x, y)[0] as u64;
                row += v;
                row_sq += v as u128 * v as u128;
                sat[at(x, y)] = row + if y > 0 { sat[at(x, y - 1)] } else { 0 };
                sat_sq[at(x, y)] = row_sq + if y > 0 { sat_sq[at(x, y - 1)] } else { 0 };
            }
        }
        let r = processing::LOW_DETAIL_WINDOW_RADIUS as i32;
        let get = |t: &[u64], x: i32, y: i32| {
            if x < 0 || y < 0 {
                0
            } else {
                t[at(x as u32, y as u32)]
            }
        };
        let get_sq = |t: &[u128], x: i32, y: i32| {
            if x < 0 || y < 0 {
                0
            } else {
                t[at(x as u32, y as u32)]
            }
        };
        let mut mask = image::GrayImage::new(width, height);
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let (x1, y1) = (x - r - 1, y - r - 1);
                let (x2, y2) = (
                    (x + r).min(width as i32 - 1),
                    (y + r).min(height as i32 - 1),
                );
                let n = ((x2 - x1) * (y2 - y1)) as f64;
                let sum =
                    get(&sat, x2, y2) + get(&sat, x1, y1) - get(&sat, x2, y1) - get(&sat, x1, y2);
                let sum_sq = get_sq(&sat_sq, x2, y2) + get_sq(&sat_sq, x1, y1)
                    - get_sq(&sat_sq, x2, y1)
                    - get_sq(&sat_sq, x1, y2);
                let mean = sum as f64 / n;
                let variance = (sum_sq as f64 / n) - mean.powi(2);
                let flat = variance < processing::LOW_DETAIL_VARIANCE_THRESHOLD;
                mask.put_pixel(
                    x as u32,
                    y as u32,
                    image::Luma([if flat { 255 } else { 0 }]),
                );
            }
        }
        mask
    }

    /// Frames, masks and features are exactly what the code before the memory
    /// change made of the same files.
    #[test]
    fn loaded_frames_are_what_they_were() {
        let dir = std::env::temp_dir().join("argentum-pano-load-golden");
        let paths = write_frames(&dir, 4, 600, 400);
        // Under the probe only to take its turn: this test's pool threads must
        // not be counted into another test's measurement.
        let (frames, _) = crate::mods::mem_probe::peak_bytes(|| {
            load_frames(&paths, &AppSettings::default(), &|_| {})
        });
        let brief_pairs = processing::generate_brief_pairs();
        let mut flat = 0;
        for (i, (frame, path)) in frames.iter().zip(&paths).enumerate() {
            let new = frame.as_ref().unwrap();
            let old = old_frame(path, &brief_pairs);
            assert_eq!(new.id, i);
            assert_eq!(&new.filename, path);
            assert_eq!(new.image.dimensions(), old.image.dimensions());
            assert!(
                new.image
                    .as_raw()
                    .iter()
                    .zip(old.image.as_raw())
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "colour picture of frame {i}"
            );
            assert_eq!(
                new.low_detail_mask.as_raw(),
                old.low_detail_mask.as_raw(),
                "mask of frame {i}"
            );
            assert_eq!(new.scale_factor.to_bits(), old.scale_factor.to_bits());
            assert_eq!(new.features.len(), old.features.len());
            for (a, b) in new.features.iter().zip(&old.features) {
                assert_eq!((a.keypoint.x, a.keypoint.y), (b.keypoint.x, b.keypoint.y));
                assert_eq!(a.descriptor, b.descriptor);
            }
            flat += new.low_detail_mask.pixels().filter(|p| p[0] == 255).count();
        }
        let _ = fs::remove_dir_all(&dir);
        // The test scene has both flat and textured parts.
        assert!(flat > 0 && flat < 4 * 600 * 400);
    }

    /// Four frames are held when it ends; while loading, no more than two
    /// frames' working copies exist at once. The working copies of one frame
    /// are measured by loading it alone (peak minus what it keeps), so the
    /// budget follows the code, not a guess at its copies.
    #[test]
    fn loading_holds_four_frames_and_two_in_flight() {
        let dir = std::env::temp_dir().join("argentum-pano-load-memory");
        let (w, h) = (1200, 800);
        let paths = write_frames(&dir, 4, w, h);
        let settings = AppSettings::default();
        let px = (w * h) as usize;
        let kept_per_frame = 13 * px; // Rgb32F 12 B/px + mask 1 B/px
        let (_one, alone) = crate::mods::mem_probe::peak_bytes(|| {
            load_frames_with(1, &paths[..1], &settings, &|_| {})
        });
        let transient = alone.saturating_sub(kept_per_frame);
        let (frames, peak) = crate::mods::mem_probe::peak_bytes(|| {
            load_frames_with(FRAME_LOAD_WORKERS, &paths, &settings, &|_| {})
        });
        let (_all, unbounded) =
            crate::mods::mem_probe::peak_bytes(|| load_frames_with(4, &paths, &settings, &|_| {}));
        let _ = fs::remove_dir_all(&dir);
        assert!(frames.iter().all(|f| f.is_ok()));
        let budget = 4 * kept_per_frame + 2 * transient + 4 * 1024 * 1024;
        println!(
            "PEAK alone {alone} transient {transient} two {peak} four {unbounded} budget {budget}"
        );
        assert!(peak <= budget, "{peak} bytes held, allowed {budget}");
    }

    /// Time and peak of loading real RAWs at a bound of two and of every core:
    /// `AG_RAWS=a.CR3;b.CR3;c.CR3;d.CR3 cargo test --lib panorama_load::tests::load_timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn load_timing() {
        let Ok(raws) = std::env::var("AG_RAWS") else {
            eprintln!("set AG_RAWS");
            return;
        };
        let paths: Vec<String> = raws.split(';').map(str::to_string).collect();
        let settings = AppSettings::default();
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        for round in 0..2 {
            for workers in [cores, 3, FRAME_LOAD_WORKERS] {
                let started = std::time::Instant::now();
                let (frames, peak) = crate::mods::mem_probe::peak_bytes(|| {
                    load_frames_with(workers, &paths, &settings, &|_| {})
                });
                let secs = started.elapsed().as_secs_f64();
                assert!(frames.iter().all(|f| f.is_ok()));
                eprintln!(
                    "TIMING round {round} {workers} at once: {secs:.2} s, peak {} MB",
                    peak >> 20
                );
            }
        }
    }
}
