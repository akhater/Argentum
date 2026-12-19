//! `rr_white_balance`, the tool, against the app's white balance as its `main`
//! applies it: the photo's log gains plus each mask's, summed, through
//! `apply_white_balance`.
//!
//! - A photo's gains run from the light it was shot in, which the host hands in
//!   the settings (`app_params` has no photo to read it from).
//! - A mask's share is the move from the photo's light to the light its relative
//!   sliders shift it to, the app's `shifted`, in its own slot, which the host
//!   weights by the mask's influence and sums.
//! - The pixels: the engine's pixel pass with both slots at full influence, and
//!   the app's shader given the sum of the app's own gains, on a picture of
//!   every hue, at two sizes. Stated tolerance: ΔE00 mean under 0.1 and 99th
//!   percentile under 0.5.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::tools::rr_white_balance::{RrWhiteBalance, Settings, WhiteBalance};
use argentum_engine::{Context, GpuSlot, Masks, Pipeline, Registry, Rgb, Source, Tool};
use argentum_engine_reference::white_balance as app;
use common::app_shader::{AppShader, Job, mat3_bytes};

fn theirs(wb: WhiteBalance) -> app::WhiteBalance {
    app::WhiteBalance {
        temperature: wb.temperature,
        tint: wb.tint,
    }
}

/// A linear picture of every hue, saturation and value.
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

/// The settings of one case: the photo's light, the one set, a mask's shifts.
struct Case {
    shot: (f64, f64),
    set: (f64, f64),
    shift: (f64, f64),
}

const CASES: [Case; 5] = [
    Case {
        shot: (5200.0, 8.0),
        set: (3800.0, 21.0),
        shift: (0.0, 0.0),
    },
    Case {
        shot: (5200.0, 8.0),
        set: (5200.0, 8.0),
        shift: (30.0, 0.0),
    },
    Case {
        shot: (6504.0, 0.0),
        set: (4300.0, -15.0),
        shift: (-40.0, 25.0),
    },
    Case {
        shot: (3200.0, -10.0),
        set: (9000.0, 10.0),
        shift: (100.0, -100.0),
    },
    Case {
        shot: (6504.0, 0.0),
        set: (6504.0, 0.0),
        shift: (0.0, 60.0),
    },
];

fn settings(c: &Case, with_global: bool) -> Settings {
    Settings {
        temperature_k: c.set.0,
        tint: c.set.1,
        shift_temperature: c.shift.0,
        shift_tint: c.shift.1,
        as_shot_temperature_k: if with_global { c.shot.0 } else { c.set.0 },
        as_shot_tint: if with_global { c.shot.1 } else { c.set.1 },
    }
}

fn pack(s: &Settings) -> Option<Vec<[f32; 4]>> {
    let source = Source::blank();
    let slot = GpuSlot::new();
    let cx = Context::new::<RrWhiteBalance>(&source, 0, &slot);
    RrWhiteBalance::default().pixel_params(s, &cx)
}

#[test]
fn the_photos_gains_and_a_masks_are_the_apps() {
    for c in &CASES {
        let (shot, set) = (
            WhiteBalance {
                temperature: c.shot.0,
                tint: c.shot.1,
            },
            WhiteBalance {
                temperature: c.set.0,
                tint: c.set.1,
            },
        );
        let (app_shot, app_set) = (theirs(shot), theirs(set));
        let own = app::adaptation_log_gains(app_shot, app_set);
        let mask = app::adaptation_log_gains(app_set, app_set.shifted(c.shift.0, c.shift.1));
        let bits = |v: [f32; 3]| v.map(f32::to_bits);
        match pack(&settings(c, true)) {
            Some(p) => {
                assert_eq!(p.len(), 8);
                assert_eq!(bits([p[6][0], p[6][1], p[6][2]]), bits(own));
                assert_eq!(bits([p[7][0], p[7][1], p[7][2]]), bits(mask));
            }
            None => assert!(own == [0.0; 3] && mask == [0.0; 3]),
        }
        // A mask's document carries the photo's light (its own set light, with
        // nothing shot-to-set of its own to add): its share is the move alone.
        let masks = pack(&settings(c, false));
        if let Some(p) = masks {
            assert_eq!(p[6][..3], [0.0; 3], "no photo gains in a mask's document");
            assert_eq!(bits([p[7][0], p[7][1], p[7][2]]), bits(mask));
        } else {
            assert_eq!(mask, [0.0; 3]);
        }
    }
}

#[test]
fn the_pixels_with_a_mask_summed_are_the_apps() {
    let Some(gpu) = common::gpu("the_pixels_with_a_mask_summed_are_the_apps") else {
        return;
    };
    let shader = AppShader::new(
        gpu.clone(),
        "return vec4<f32>(apply_white_balance(v.xyz, ag_test_params[0].xyz), 0.0);",
    );
    let to_lms = app::rgb_to_lms();
    let rows = |m: glam::Mat3| [0, 1, 2].map(|r| [0, 1, 2].map(|c| m.col(c)[r]));
    let matrices = [
        (
            &["global", "wb_rgb_to_lms_matrix"][..],
            mat3_bytes(rows(to_lms)),
        ),
        (
            &["global", "wb_lms_to_rgb_matrix"][..],
            mat3_bytes(rows(to_lms.inverse())),
        ),
    ];
    let source = common::source(64, 48);
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        let inputs = common::elements(&rgb);
        for (n, c) in CASES.iter().enumerate() {
            let (app_shot, app_set) = (
                app::WhiteBalance {
                    temperature: c.shot.0,
                    tint: c.shot.1,
                },
                app::WhiteBalance {
                    temperature: c.set.0,
                    tint: c.set.1,
                },
            );
            let own = app::adaptation_log_gains(app_shot, app_set);
            let mask = app::adaptation_log_gains(app_set, app_set.shifted(c.shift.0, c.shift.1));
            let sum = [0, 1, 2].map(|i| own[i] + mask[i]);
            let theirs = shader.run(&Job {
                inputs: &inputs,
                params: &[[sum[0], sum[1], sum[2], 0.0]],
                adjustments: &matrices,
                input_size: (w as u32, h as u32),
                ..Default::default()
            });
            let mut p = Pipeline::with_gpu(
                Arc::new(Registry::new().with::<RrWhiteBalance>()),
                GpuSlot::with(gpu.clone()),
            )
            .unwrap();
            p.apply(
                &serde_json::from_value(serde_json::json!({
                    "rr_white_balance": settings(c, true)
                }))
                .unwrap(),
            )
            .unwrap();
            let ours = p.run_pixel_tools(&source, &rgb).unwrap();
            let pos = |v: [f32; 3]| v.map(|c| c.clamp(0.0, 1.0));
            let mut errors: Vec<f64> = ours
                .pixels
                .iter()
                .zip(&theirs)
                .map(|(a, g)| delta_e2000(lab(pos(*a)), lab(pos([g[0], g[1], g[2]]))))
                .collect();
            let effect = rgb
                .pixels
                .iter()
                .zip(&ours.pixels)
                .map(|(i, o)| delta_e2000(lab(pos(*i)), lab(pos(*o))))
                .sum::<f64>()
                / errors.len() as f64;
            errors.sort_by(f64::total_cmp);
            let mean = errors.iter().sum::<f64>() / errors.len() as f64;
            let p99 = errors[(errors.len() - 1) * 99 / 100];
            eprintln!("  {w}x{h} case {n}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})");
            assert!(mean < 0.1 && p99 < 0.5, "{w}x{h} case {n}");
            assert!(effect > 0.1, "{w}x{h} case {n}: no effect");
        }
    }
}

#[test]
fn a_mask_adds_to_the_second_gain_slot_only_and_the_tool_is_at_rest_at_the_shot_light() {
    let pixel = <RrWhiteBalance as Tool>::PIXEL.unwrap();
    assert_eq!(pixel.masks, Masks::AdditiveSlots(&[7]));
    assert_eq!(pixel.params, 8);
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rr_white_balance").unwrap();
    assert_eq!(mine.slots.len(), 8);
    assert_eq!(mine.additive, [mine.slots.start + 7]);
    // The light the photo was shot in, set again, with no shift: nothing to hand.
    let rest = Settings {
        temperature_k: 5200.0,
        tint: 8.0,
        as_shot_temperature_k: 5200.0,
        as_shot_tint: 8.0,
        ..Settings::default()
    };
    assert!(pack(&rest).is_none());
}
