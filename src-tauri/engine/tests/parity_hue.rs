//! `rr_hue` against the app's `apply_hue_shift` (`shaders/shader.wgsl`): the
//! engine's through its pixel pass, the app's as it is, on the same GPU and
//! the same half-float input.
//!
//! Stated tolerance: 2 parts in 10^5 of the value, or 10^-6 absolute near
//! zero. Both run the same WGSL in different shaders, which the GPU's
//! compiler may arrange differently. At rest the result is the input,
//! exactly.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::rr_hue::RrHue;
use common::app_shader::{AppShader, Job};

#[test]
fn hue_is_the_apps_shader() {
    let Some(gpu) = common::gpu("hue_is_the_apps_shader") else {
        return;
    };
    let shader = AppShader::new(
        gpu.clone(),
        "return vec4<f32>(apply_hue_shift(v.xyz, ag_test_params[0].x), 0.0);",
    );
    let rgb = common::colours();
    let inputs = common::elements(&rgb);
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let mut worst = 0.0f32;
    // The slider's ends, a few in between, and one that wraps the wheel.
    for hue in [-180.0, -120.0, -45.0, -1.0, 1.0, 30.0, 90.0, 179.0, 180.0] {
        let theirs = shader.run(&Job {
            inputs: &inputs,
            params: &[[hue, 0.0, 0.0, 0.0]],
            ..Default::default()
        });
        let ours = common::only::<RrHue>(gpu.clone(), serde_json::json!({ "hue": hue }))
            .run_pixel_tools(&source, &rgb)
            .unwrap();
        for ((p, ours), b) in rgb.pixels.iter().zip(&ours.pixels).zip(&theirs) {
            for c in 0..3 {
                let miss = (ours[c] - b[c]).abs();
                let allowed = b[c].abs() * 2e-5 + 1e-6;
                worst = worst.max(miss / allowed);
                assert!(
                    miss <= allowed,
                    "hue {hue}, {p:?}: ours {ours:?}, the app's {b:?}"
                );
            }
        }
    }
    eprintln!("\n  worst miss: {worst:.2} of the tolerance");
}

#[test]
fn at_rest_it_changes_nothing() {
    let Some(gpu) = common::gpu("at_rest_it_changes_nothing") else {
        return;
    };
    let rgb = common::colours();
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let ours = common::only::<RrHue>(gpu, serde_json::json!({ "hue": 0.0 }))
        .run_pixel_tools(&source, &rgb)
        .unwrap();
    assert_eq!(ours.pixels, rgb.pixels);
}
