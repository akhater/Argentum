//! `ag_dng_standard`, the tool, against the app's RAW tone stage in the app's
//! own shader: `ag_stage_tone` in modes 3 (DNG Standard) and 4 (Linear), with
//! the 16 points of the curve the app's `mods/dng_standard.rs` makes, handed
//! as the app hands them (`raw_tone_curve`).
//!
//! - The points the tool hands are the app's, bit for bit (the reference crate
//!   compiles the app's file unchanged).
//! - The pixels: the engine's pixel pass against the app's stage, on a picture
//!   of every hue, saturation and value, at two sizes, for both modes and a
//!   range of offsets. Stated tolerance: ΔE00 mean under 0.1 and 99th
//!   percentile under 0.5.
//! - Rest: `enabled` off hands no parameters and the colour passes unchanged.
//!   The tool is on by default (DNG Standard is the app's rendering), so settings
//!   at zero are not at rest; the flag in parameter 0 is.

mod common;

use argentum_engine::colour::{delta_e2000, lab, srgb_decode, srgb_encode};
use argentum_engine::tools::ag_dng_standard::{self, AgDngStandard, Settings};
use argentum_engine::{Context, GpuSlot, Masks, Rgb, Source, Tool};
use argentum_engine_reference::mods::dng_standard as app;
use common::app_shader::{AppShader, Job};

const OFFSETS: [f32; 6] = [-0.75, -0.3, 0.0, 0.15, 0.5, 0.8];

fn picture(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let hue = x * 6.0;
            let k = |n: f32| (((hue + n) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
            let sat = 0.05 + 0.95 * (1.0 - y);
            let value = 0.01 + 1.5 * (0.5 + 0.5 * (y * 9.0 + x * 5.0).sin()).powi(2);
            common::half_exact([k(0.0), k(4.0), k(2.0)].map(|c| ((1.0 - sat) + sat * c) * value))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

fn pack(settings: &Settings) -> Option<Vec<[f32; 4]>> {
    let source = Source::blank();
    let slot = GpuSlot::new();
    let cx = Context::new::<AgDngStandard>(&source, 0, &slot);
    AgDngStandard.pixel_params(settings, &cx)
}

fn settings(ev: f32, linear: bool) -> Settings {
    Settings {
        enabled: true,
        baseline_exposure_ev: ev,
        linear,
    }
}

#[test]
fn the_points_are_the_apps() {
    for ev in OFFSETS {
        for linear in [false, true] {
            let params = pack(&settings(ev, linear)).unwrap();
            assert_eq!(params.len(), 17);
            assert_eq!(params[0], [1.0, 16.0, 0.0, 0.0]);
            let theirs = if linear {
                app::linear_points(ev)
            } else {
                app::curve_points(ev)
            };
            let ours = &params[1..];
            assert_eq!(theirs.len(), ours.len());
            for (a, b) in theirs.iter().zip(ours) {
                assert_eq!(
                    [a.x.to_bits(), a.y.to_bits()],
                    [b[0].to_bits(), b[1].to_bits()],
                    "{ev:+} EV, linear {linear}"
                );
            }
            assert_eq!(
                ag_dng_standard::curve_points(ev)
                    .iter()
                    .map(|p| p.map(f32::to_bits))
                    .collect::<Vec<_>>(),
                app::curve_points(ev)
                    .iter()
                    .map(|p| [p.x.to_bits(), p.y.to_bits()])
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn at_rest_nothing_is_handed_and_masks_are_none() {
    assert!(
        pack(&Settings {
            enabled: false,
            ..Settings::default()
        })
        .is_none()
    );
    let pixel = <AgDngStandard as Tool>::PIXEL.unwrap();
    assert_eq!(pixel.masks, Masks::None);
    assert_eq!(pixel.params, 17);
    // On by default, so settings at their defaults are a rendering, not rest.
    assert!(pack(&Settings::default()).is_some());
}

#[test]
fn the_pixels_are_the_apps_tone_stage() {
    let Some(gpu) = common::gpu("the_pixels_are_the_apps_tone_stage") else {
        return;
    };
    let shader = AppShader::new(
        gpu.clone(),
        "return vec4<f32>(ag_stage_tone(v.xyz, v.xyz, false), 0.0);",
    );
    let source = common::source(64, 48);
    let u32s = |v: u32| v.to_le_bytes().to_vec();
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        let inputs = common::elements(&rgb);
        for linear in [false, true] {
            for ev in OFFSETS {
                // The larger picture on WARP is slow: two offsets of the six.
                if w > 300 && ![-0.3, 0.5].contains(&ev) {
                    continue;
                }
                let points: Vec<u8> = if linear {
                    app::linear_points(ev)
                } else {
                    app::curve_points(ev)
                }
                .iter()
                .flat_map(|p| [p.x, p.y, 0.0, 0.0])
                .flat_map(f32::to_le_bytes)
                .collect();
                let theirs = shader.run(&Job {
                    inputs: &inputs,
                    adjustments: &[
                        (&["global", "is_raw_image"][..], u32s(1)),
                        (
                            &["global", "raw_tone_mode"][..],
                            u32s(if linear { 4 } else { 3 }),
                        ),
                        (&["global", "raw_tone_curve_count"][..], u32s(16)),
                        (&["global", "raw_tone_curve"][..], points),
                    ],
                    input_size: (w as u32, h as u32),
                    ..Default::default()
                });
                let ours = common::only::<AgDngStandard>(
                    gpu.clone(),
                    serde_json::json!({
                        "enabled": true,
                        "baseline_exposure_ev": ev,
                        "linear": linear,
                    }),
                )
                .run_pixel_tools(&source, &rgb)
                .unwrap();
                // The app's stage returns sRGB-encoded values; the engine's pass
                // leaves linear light for the frame's own encode.
                let to_lab = |v: [f32; 3]| lab(v.map(|c| c.clamp(0.0, 1.0)));
                let mut errors: Vec<f64> = ours
                    .pixels
                    .iter()
                    .zip(&theirs)
                    .map(|(a, g)| {
                        let encoded = a.map(srgb_encode);
                        let theirs_linear = [g[0], g[1], g[2]].map(srgb_decode);
                        delta_e2000(to_lab(encoded.map(srgb_decode)), to_lab(theirs_linear))
                    })
                    .collect();
                let effect = rgb
                    .pixels
                    .iter()
                    .zip(&theirs)
                    .map(|(i, g)| {
                        delta_e2000(to_lab(*i), to_lab([g[0], g[1], g[2]].map(srgb_decode)))
                    })
                    .sum::<f64>()
                    / errors.len() as f64;
                errors.sort_by(f64::total_cmp);
                let mean = errors.iter().sum::<f64>() / errors.len() as f64;
                let p99 = errors[(errors.len() - 1) * 99 / 100];
                eprintln!(
                    "  {w}x{h} linear {linear} {ev:+.2} EV: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})"
                );
                assert!(mean < 0.1 && p99 < 0.5, "{w}x{h} linear {linear} {ev}");
                assert!(effect > 0.1, "{w}x{h} linear {linear} {ev}: no effect");
            }
        }
    }
}
