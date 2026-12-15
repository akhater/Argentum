//! What RAWmakase v0.12.0's refit of Shadows and Highlights (01ba9a5d,
//! `rm_local_tone::Fit::Skies`) changes on real photos, against v0.11.0's
//! weights (`Fit::V0_11`), which edits made before it keep. Run by hand: it
//! reads local RAWs.
//!
//! `AG_RAWS` is a `;`-separated list of RAWs; `AG_WIDTH` the long side they are
//! rendered at (1600 by default). Each is rendered as the app exports it at
//! each slider state below, once per fit, and the two renders compared pixel by
//! pixel in CIEDE2000: over the whole frame, and over its brightest tenth (by
//! the photo's L* with no slider set), where the refit is meant to act.
//!
//! ```bash
//! AG_RAWS="a.CR3;b.CR2" cargo test --lib local_tone_refit_measure -- --ignored --nocapture
//! ```

use argentum_engine::colour::{delta_e2000, lab, srgb_decode};
use image::DynamicImage;
use serde_json::{Value, json};

use super::render_check::{device, open};

/// The slider states compared.
fn states() -> Vec<(&'static str, Value)> {
    vec![
        ("highlights-100", json!({ "highlights": -100 })),
        ("highlights-50", json!({ "highlights": -50 })),
        ("shadows+100", json!({ "shadows": 100 })),
        ("shadows+50", json!({ "shadows": 50 })),
        (
            "shadows+50 highlights-50",
            json!({ "shadows": 50, "highlights": -50 }),
        ),
    ]
}

/// CIELAB of every pixel of a render (display sRGB, read as linear sRGB).
pub(super) fn labs(image: &DynamicImage) -> Vec<[f64; 3]> {
    image
        .to_rgb32f()
        .pixels()
        .map(|p| lab(p.0.map(|v| srgb_decode(v.clamp(0.0, 1.0)))))
        .collect()
}

pub(super) fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p) as usize]
}

#[test]
#[ignore = "reads RAW files; run by hand"]
fn refit_against_v0_11() {
    use crate::mods::local_tone::Params;
    let raws = std::env::var("AG_RAWS").expect("set AG_RAWS");
    let long: u32 = std::env::var("AG_WIDTH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1600);
    let ctx = device();
    println!(
        "photo | state | frame mean | p95 | p99 | max | share > 2 | top tenth mean | top tenth dL* (new - old)"
    );
    for path in raws.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let photo = open(path);
        let image = crate::image_processing::downscale_f32_image(&photo.full, long, long);
        let render = |js: &Value, fit_v0_11: Option<u32>| {
            // No photo: the latest rule, whatever sidecar the RAW has beside it.
            let mut adjustments = crate::image_processing::get_all_adjustments_from_json(
                js,
                true,
                photo.shot,
                Default::default(),
                None,
            );
            if let Some(old) = fit_v0_11 {
                adjustments.global.ag_local_tone.fit_v0_11 = old;
                assert_eq!(adjustments.global.ag_local_tone.on, 1);
            }
            let fit = Params::fit(&adjustments.global.ag_local_tone);
            let rendered = crate::mods::export_precision::render_high_precision(
                &ctx,
                &image,
                crate::gpu_processing::RenderRequest {
                    adjustments,
                    mask_bitmaps: &[],
                    lut: None,
                    roi: None,
                },
            )
            .expect("renders");
            (labs(&rendered), fit)
        };
        let (plain, _) = render(&json!({}), None);
        let mut by_l: Vec<f64> = plain.iter().map(|l| l[0]).collect();
        by_l.sort_by(f64::total_cmp);
        let top_l = percentile(&by_l, 0.9);
        let name = std::path::Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        for (state, js) in states() {
            let (old, old_fit) = render(&js, Some(1));
            let (new, new_fit) = render(&js, Some(0));
            assert_eq!(
                (old_fit, new_fit),
                (
                    argentum_engine::rm_local_tone::Fit::V0_11,
                    argentum_engine::rm_local_tone::Fit::Skies
                )
            );
            let mut de: Vec<f64> = old
                .iter()
                .zip(&new)
                .map(|(a, b)| delta_e2000(*a, *b))
                .collect();
            let (mut top_de, mut top_dl, mut top_n) = (0.0, 0.0, 0usize);
            for ((p, (a, b)), d) in plain.iter().zip(old.iter().zip(&new)).zip(&de) {
                if p[0] >= top_l {
                    top_de += d;
                    top_dl += b[0] - a[0];
                    top_n += 1;
                }
            }
            let over = de.iter().filter(|d| **d > 2.0).count() as f64 / de.len() as f64;
            let mean = de.iter().sum::<f64>() / de.len() as f64;
            de.sort_by(f64::total_cmp);
            let n = top_n.max(1) as f64;
            println!(
                "{name} | {state} | {mean:.3} | {:.3} | {:.3} | {:.3} | {:.2}% | {:.3} | {:+.3}",
                percentile(&de, 0.95),
                percentile(&de, 0.99),
                de[de.len() - 1],
                over * 100.0,
                top_de / n,
                top_dl / n,
            );
        }
    }
}
