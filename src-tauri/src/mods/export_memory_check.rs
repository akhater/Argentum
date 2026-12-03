//! The exports of real photos, byte for byte, and the most memory they hold at
//! once. Ours. Run it before and after a change to the export path that must
//! move no byte; the hash lines must match, the peaks say what it saved:
//!
//! ```text
//! AG_RAWS="a.CR3;b.CR2" cargo test --lib mods::export_memory_check:: -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Each RAW is exported at full size as the app writes it: JPEG and PNG from
//! the 8-bit render (the preview's processor, as `process_and_get_dynamic_image`
//! renders an export), and a 16-bit TIFF from `render_high_precision`. Peaks are
//! the Rust heap counted by `mem_probe` (the GPU driver's own memory is not).

use std::io::Cursor;

use image::{DynamicImage, GenericImageView, RgbaImage};
use serde_json::json;

use super::export_precision::{encode_tiff, render_high_precision};
use super::mem_probe::peak_bytes;
use super::render_check::{Bench, device, film_lut, open};
use crate::export_processing::{ExportSettings, encode_image_to_bytes};

const MB: f64 = (1 << 20) as f64;

fn settings() -> ExportSettings {
    serde_json::from_value(json!({
        "jpegQuality": 90,
        "resize": null,
        "keepMetadata": false,
        "stripGps": false,
        "filenameTemplate": null,
        "watermark": null,
    }))
    .unwrap()
}

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex()[..16].to_string()
}

#[test]
#[ignore = "reads RAW files and needs a GPU; run by hand"]
fn export_bytes() {
    let ctx = device();
    let lut = film_lut("K-Portra 400.cube");
    let settings = settings();
    let raws: Vec<String> = std::env::var("AG_RAWS")
        .expect("set AG_RAWS")
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    let edit = json!({ "exposure": 0.3, "clarity": 20, "dehaze": 10, "sharpness": 30 });
    for (n, path) in raws.iter().enumerate() {
        let photo = open(path);
        let (w, h) = photo.full.dimensions();

        // 8-bit: the input texture, the render, then the encoder.
        let (bench, upload_peak) = peak_bytes(|| Bench::new(&ctx, &photo, w.max(h), n as u64 + 1));
        let pixels = bench.render(bench.request(&edit, &[], &lut, None), false);
        let rendered = DynamicImage::ImageRgba8(
            RgbaImage::from_raw(w, h, pixels).expect("a full-size readback"),
        );
        let request16 = bench.request(&edit, &[], &lut, None);
        drop(bench);
        let (jpg, jpg_peak) = peak_bytes(|| encode_image_to_bytes(&rendered, "jpg", &settings));
        let jpg = jpg.expect("encodes a JPEG");
        let png = encode_image_to_bytes(&rendered, "png", &settings).expect("encodes a PNG");
        drop(rendered);

        // 16-bit TIFF: its own processor, upload and float readback, then the encoder.
        let (tif, tif_peak) = peak_bytes(|| {
            let img = render_high_precision(&ctx, &photo.full, request16).expect("exports");
            let mut out = Cursor::new(Vec::new());
            encode_tiff(&img, &mut out, None).expect("encodes a TIFF");
            out.into_inner()
        });

        println!(
            "photo {} {w}x{h}: jpg {} png {} tif16 {}",
            n + 1,
            hash(&jpg),
            hash(&png),
            hash(&tif)
        );
        println!(
            "photo {} peaks MB: 8-bit setup {:.0} (photo copy {:.0} included), jpg encode {:.0}, tif16 render+encode {:.0}",
            n + 1,
            upload_peak as f64 / MB,
            (w as usize * h as usize * 12) as f64 / MB,
            jpg_peak as f64 / MB,
            tif_peak as f64 / MB
        );
    }
}
