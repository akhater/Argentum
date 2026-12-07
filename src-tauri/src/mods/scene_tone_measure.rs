//! What a scene tone slider ported from RAWmakase for new edits changes, run by hand:
//! it reads local RAWs and RAWmakase's Camera Raw references.
//!
//! `AG_SLIDER` names the slider (`dehaze`). Two measurements:
//!
//! - `against_todays_render`: `AG_RAWS` (`;`-separated), rendered as the app exports
//!   them at `AG_WIDTH` (1600 by default) at each of the slider's states, once as an
//!   edit made before the rule (RapidRAW's) and once as a new edit (RAWmakase's),
//!   compared pixel by pixel in CIEDE2000.
//! - `against_camera_raw`: `AG_PROBES`, a folder holding RAWmakase's `tests/corpus`
//!   (`camera-raw/scene-probes.json`, Camera Raw 18.7's renders of its probe scenes, and
//!   `scene-probes/scene*.dng`). Each case of the slider is rendered both ways and
//!   scored as RAWmakase's `tests/color/scene_probes.rs` scores it: the mean error, in
//!   stops, of the setting's effect, `log2(case / default)` of each block's
//!   luminance, against Camera Raw's. Camera Raw's numbers are its scene stage, before
//!   the profile's tone curve, so the app's render is read back through the inverse of
//!   its plain tone mapper (no profile curve), checked on a ramp first.
//!
//! ```bash
//! AG_SLIDER=dehaze AG_RAWS="a.CR3;b.CR2" cargo test --lib scene_tone_measure -- --ignored --nocapture
//! AG_SLIDER=dehaze AG_PROBES=<rawmakase>/tests/corpus cargo test --lib scene_tone_measure -- --ignored --nocapture
//! ```

use std::path::Path;

use argentum_engine::colour::{delta_e2000, lab, srgb_decode};
use image::DynamicImage;
use serde_json::{Value, json};

use super::render_check::{device, open};
use crate::image_processing::AllAdjustments;

/// A slider whose new edits take RAWmakase's rule.
#[derive(Clone, Copy, Debug)]
enum Slider {
    Dehaze,
}

impl Slider {
    fn from_env() -> Self {
        match std::env::var("AG_SLIDER").as_deref() {
            Ok("dehaze") | Err(_) => Slider::Dehaze,
            Ok(other) => panic!("AG_SLIDER={other}: one of dehaze"),
        }
    }

    /// The app's word for it in an edit.
    fn key(self) -> &'static str {
        match self {
            Slider::Dehaze => "dehaze",
        }
    }

    /// Camera Raw's word for it in the probe cases.
    fn camera_raw(self) -> &'static str {
        match self {
            Slider::Dehaze => "Dehaze",
        }
    }

    /// The states compared on photos.
    fn states(self) -> &'static [i32] {
        match self {
            Slider::Dehaze => &[-100, -50, -25, 25, 50, 100],
        }
    }

    /// The rule's scene stage on `picture` (linear, as decoded) at `value`, by its CPU
    /// twin: what the app's shader hands on from its local tone anchor for an edit
    /// with no profile, white balance or Exposure.
    fn twin(self, picture: &image::Rgb32FImage, value: f64) -> image::Rgb32FImage {
        use argentum_engine::colour::{PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, mul};
        use argentum_engine::rm_haze::{Dehazing, Haze};
        use argentum_engine::rm_local_tone::LocalTone;
        let (w, h) = (picture.width() as usize, picture.height() as usize);
        let pro =
            |x: usize, y: usize| mul(SRGB_TO_PROPHOTO, picture.get_pixel(x as u32, y as u32).0);
        match self {
            Slider::Dehaze => {
                let channel = |k: usize| LocalTone::reduce(w, h, |x, y| pro(x, y)[k]);
                let ((r, cw, chh), (g, ..), (b, ..)) = (channel(0), channel(1), channel(2));
                let copy: Vec<[f32; 3]> = (0..cw * chh).map(|i| [r[i], g[i], b[i]]).collect();
                let haze = Haze::new(&copy, cw, chh, false);
                let dehazing = Dehazing::new(&haze, [w, h], 0.0);
                image::ImageBuffer::from_fn(picture.width(), picture.height(), |x, y| {
                    let p = pro(x as usize, y as usize);
                    let out = dehazing.at(p, value as f32 / 100.0, [x as f32, y as f32], 1.0);
                    image::Rgb(mul(PROPHOTO_TO_SRGB, out))
                })
            }
        }
    }

    /// Renders `adjustments` by RAWmakase's rule (`true`) or RapidRAW's.
    fn by_rule(self, adjustments: &mut AllAdjustments, rule: bool) {
        match self {
            Slider::Dehaze => {
                assert_eq!(adjustments.global.ag_local_tone.dehaze, 1, "a new edit's");
                adjustments.global.ag_local_tone.dehaze = u32::from(rule);
            }
        }
    }
}

/// A render of `image` with the edit `js`, as the app exports it; `plain` reads it
/// through the plain tone mapper, with no profile curve.
fn render(
    ctx: &crate::image_processing::GpuContext,
    image: &DynamicImage,
    shot: crate::as_shot::AsShot,
    js: &Value,
    pick: impl FnOnce(&mut AllAdjustments),
    plain: bool,
) -> image::Rgb32FImage {
    // No photo: the latest rule, whatever sidecar the RAW has beside it.
    let mut adjustments = crate::image_processing::get_all_adjustments_from_json(
        js,
        true,
        shot,
        Default::default(),
        None,
    );
    if plain {
        adjustments.global.raw_tone_mode = 0;
        adjustments.global.tonemapper_mode = 0;
    }
    pick(&mut adjustments);
    crate::mods::export_precision::render_high_precision(
        ctx,
        image,
        crate::gpu_processing::RenderRequest {
            adjustments,
            mask_bitmaps: &[],
            lut: None,
            roi: None,
        },
    )
    .expect("renders")
    .to_rgb32f()
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p) as usize]
}

#[test]
#[ignore = "reads RAW files; run by hand"]
fn against_todays_render() {
    let slider = Slider::from_env();
    let raws = std::env::var("AG_RAWS").expect("set AG_RAWS");
    let long: u32 = std::env::var("AG_WIDTH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1600);
    let ctx = device();
    println!(
        "photo | {} | mean | p95 | p99 | max | share > 2",
        slider.key()
    );
    for path in raws.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let photo = open(path);
        let image = crate::image_processing::downscale_f32_image(&photo.full, long, long);
        let labs = |rendered: image::Rgb32FImage| -> Vec<[f64; 3]> {
            rendered
                .pixels()
                .map(|p| lab(p.0.map(|v| srgb_decode(v.clamp(0.0, 1.0)))))
                .collect()
        };
        let name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        for &value in slider.states() {
            let js = json!({ slider.key(): value });
            let today = labs(render(
                &ctx,
                &image,
                photo.shot,
                &js,
                |a| slider.by_rule(a, false),
                false,
            ));
            let rule = labs(render(
                &ctx,
                &image,
                photo.shot,
                &js,
                |a| slider.by_rule(a, true),
                false,
            ));
            let mut de: Vec<f64> = today
                .iter()
                .zip(&rule)
                .map(|(a, b)| delta_e2000(*a, *b))
                .collect();
            let over = de.iter().filter(|d| **d > 2.0).count() as f64 / de.len() as f64;
            let mean = de.iter().sum::<f64>() / de.len() as f64;
            de.sort_by(f64::total_cmp);
            println!(
                "{name} | {value:+} | {mean:.2} | {:.2} | {:.2} | {:.2} | {:.1}%",
                percentile(&de, 0.95),
                percentile(&de, 0.99),
                de[de.len() - 1],
                over * 100.0,
            );
        }
    }
}

/// Linear from a display value of the plain tone mapper (shader.wgsl's chain for a
/// RAW with tone mapper 0 and no profile curve: sRGB, a 1.1 gamma, then 75% of a
/// smoothstep).
fn plain_untone(out: f32) -> f32 {
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        let s = mid;
        let v = s + (s * s * (3.0 - 2.0 * s) - s) * 0.75;
        if v < out {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    srgb_decode((0.5 * (lo + hi)).powf(1.1))
}

/// Mean linear luminance of each of `blocks` (across, down) of a plain render.
fn block_luminance(render: &image::Rgb32FImage, blocks: [u32; 2]) -> Vec<f64> {
    let linear = image::ImageBuffer::from_fn(render.width(), render.height(), |x, y| {
        image::Rgb(render.get_pixel(x, y).0.map(plain_untone))
    });
    block_luminance_linear(&linear, blocks)
}

/// Mean luminance of each of `blocks` of a linear picture.
fn block_luminance_linear(picture: &image::Rgb32FImage, blocks: [u32; 2]) -> Vec<f64> {
    let render = picture;
    let (bw, bh) = (render.width() / blocks[0], render.height() / blocks[1]);
    let mut out = Vec::new();
    for by in 0..blocks[1] {
        for bx in 0..blocks[0] {
            let mut sum = 0f64;
            for y in by * bh..(by + 1) * bh {
                for x in bx * bw..(bx + 1) * bw {
                    let p = render.get_pixel(x, y).0;
                    sum += f64::from(0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]);
                }
            }
            out.push(sum / f64::from(bw * bh));
        }
    }
    out
}

/// RAWmakase's `errors(..).effect`: blocks darker than 1/4096 in any render, or
/// that Camera Raw renders at 0.9 or brighter, are left out.
fn effect_error(ours: &[f64], ours0: &[f64], cr: &[f64], cr0: &[f64]) -> f64 {
    let e: Vec<f64> = (0..ours.len())
        .filter(|&i| {
            [ours[i], cr[i], ours0[i], cr0[i]]
                .iter()
                .all(|&v| v > 1.0 / 4096.0)
                && cr[i].max(cr0[i]) < 0.9
        })
        .map(|i| ((ours[i] / ours0[i]).log2() - (cr[i] / cr0[i]).log2()).abs())
        .collect();
    assert!(!e.is_empty(), "no blocks to compare");
    e.iter().sum::<f64>() / e.len() as f64
}

#[test]
#[ignore = "reads RAWmakase's Camera Raw references; run by hand"]
fn against_camera_raw() {
    let slider = Slider::from_env();
    let corpus = std::path::PathBuf::from(std::env::var("AG_PROBES").expect("set AG_PROBES"));
    let refs: Value = serde_json::from_slice(
        &std::fs::read(corpus.join("camera-raw/scene-probes.json")).expect("scene-probes.json"),
    )
    .expect("json");
    let ctx = device();

    let cases = refs["cases"].as_object().expect("cases");
    // The app's render is read back through the inverse of its plain tone mapper;
    // the chain after the scene stage also scales each colour by a gain of its own,
    // which a block's effect (a ratio) mostly cancels. The rule's CPU twin, which
    // stops at the scene stage, says how much is left: its column and the rule's
    // read-back must agree.
    println!(
        "case | settings | RapidRAW (today) | RAWmakase's rule (new edits) | rule's CPU twin | EV"
    );
    let (mut sum_today, mut sum_rule, mut n) = (0.0, 0.0, 0);
    let mut worst_read_back = 0f64;
    for scene in ["scene1", "scene3", "scene4"] {
        let probe = &refs["probes"][scene];
        let file = corpus.join(probe["file"].as_str().unwrap());
        let blocks = [
            probe["blocks"][0].as_u64().unwrap() as u32,
            probe["blocks"][1].as_u64().unwrap() as u32,
        ];
        let photo = open(&file.to_string_lossy());
        let decoded = photo.full.to_rgb32f();
        let twin0 = block_luminance_linear(&decoded, blocks);
        let cr_values = |case: &Value| -> Vec<f64> {
            case["camera_raw"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect()
        };
        let cr0 = cr_values(&cases[&format!("{scene}/default")]);
        let plain0 = block_luminance(
            &render(&ctx, &photo.full, photo.shot, &json!({}), |_| {}, true),
            blocks,
        );
        for (name, case) in cases
            .iter()
            .filter(|(k, _)| k.starts_with(&format!("{scene}/")))
        {
            let settings = case["settings"].as_object().unwrap();
            let Some(value) = settings.get(slider.camera_raw()) else {
                continue;
            };
            assert_eq!(settings.len(), 1, "{name}: one slider");
            let value: f64 = value.as_str().unwrap().parse().unwrap();
            let js = json!({ slider.key(): value });
            let today = block_luminance(
                &render(
                    &ctx,
                    &photo.full,
                    photo.shot,
                    &js,
                    |a| slider.by_rule(a, false),
                    true,
                ),
                blocks,
            );
            let rule = block_luminance(
                &render(
                    &ctx,
                    &photo.full,
                    photo.shot,
                    &js,
                    |a| slider.by_rule(a, true),
                    true,
                ),
                blocks,
            );
            let twin = block_luminance_linear(&slider.twin(&decoded, value), blocks);
            let cr = cr_values(case);
            let (t, r, c) = (
                effect_error(&today, &plain0, &cr, &cr0),
                effect_error(&rule, &plain0, &cr, &cr0),
                effect_error(&twin, &twin0, &cr, &cr0),
            );
            worst_read_back = worst_read_back.max((r - c).abs());
            println!(
                "{name} | {} {value:+} | {t:.4} | {r:.4} | {c:.4}",
                slider.camera_raw()
            );
            sum_today += t;
            sum_rule += r;
            n += 1;
        }
    }
    assert!(n > 0, "no Camera Raw case for {}", slider.camera_raw());
    println!(
        "mean of {n} cases | | {:.4} | {:.4}",
        sum_today / f64::from(n),
        sum_rule / f64::from(n)
    );
    println!("read-back against the twin: within {worst_read_back:.4} EV");
}
