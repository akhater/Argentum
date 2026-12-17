//! `rr_color_calibration` against the app's `apply_color_calibration`
//! (`shaders/shader.wgsl`): the engine's through its pixel pass, the app's as
//! it is, on the same GPU and the same half-float input.
//!
//! Stated tolerance: 2 parts in 10^5 of the value, or 10^-6 absolute near
//! zero. Both run the same WGSL in different shaders, which the GPU's
//! compiler may arrange differently. At rest the result is the input,
//! exactly.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::rr_color_calibration::RrColorCalibration;
use common::app_shader::{AppShader, Job};

/// Slider values in the order the settings struct holds them: shadows tint,
/// then hue and saturation of red, green and blue.
const KEYS: [&str; 7] = [
    "shadows_tint",
    "red_hue",
    "red_saturation",
    "green_hue",
    "green_saturation",
    "blue_hue",
    "blue_saturation",
];

/// As the app's shader takes them: the tint and hues over 400, saturations
/// over 120, laid out as `ColorCalibrationSettings`.
fn app_params(v: &[f32; 7]) -> [[f32; 4]; 2] {
    [
        [v[0] / 400.0, v[1] / 400.0, v[2] / 120.0, v[3] / 400.0],
        [v[4] / 120.0, v[5] / 400.0, v[6] / 120.0, 0.0],
    ]
}

#[test]
fn colour_calibration_is_the_apps_shader() {
    let Some(gpu) = common::gpu("colour_calibration_is_the_apps_shader") else {
        return;
    };
    let shader = AppShader::new(
        gpu.clone(),
        "return vec4<f32>(apply_color_calibration(v.xyz, ColorCalibrationSettings(ag_test_params[0].x, ag_test_params[0].y, ag_test_params[0].z, ag_test_params[0].w, ag_test_params[1].x, ag_test_params[1].y, ag_test_params[1].z, ag_test_params[1].w)), 0.0);",
    );
    let rgb = common::colours();
    let inputs = common::elements(&rgb);
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let mut cases: Vec<(String, [f32; 7])> = Vec::new();
    // Each slider alone, at both ends and in the middle.
    for (i, key) in KEYS.iter().enumerate() {
        for x in [-100.0, -40.0, 25.0, 100.0] {
            let mut v = [0.0; 7];
            v[i] = x;
            cases.push((format!("{key} {x}"), v));
        }
    }
    cases.push((
        "all, spread".into(),
        [30.0, -60.0, 45.0, 80.0, -20.0, -90.0, 70.0],
    ));
    cases.push((
        "all, ends".into(),
        [100.0, 100.0, 100.0, 100.0, 100.0, 100.0, 100.0],
    ));
    cases.push((
        "all, other ends".into(),
        [-100.0, -100.0, -100.0, -100.0, -100.0, -100.0, -100.0],
    ));
    let mut worst = 0.0f32;
    for (name, v) in &cases {
        let theirs = shader.run(&Job {
            inputs: &inputs,
            params: &app_params(v),
            ..Default::default()
        });
        let patch: serde_json::Map<String, serde_json::Value> = KEYS
            .iter()
            .zip(v)
            .map(|(k, x)| (k.to_string(), (*x).into()))
            .collect();
        let ours = common::only::<RrColorCalibration>(gpu.clone(), patch.into())
            .run_pixel_tools(&source, &rgb)
            .unwrap();
        for ((p, ours), b) in rgb.pixels.iter().zip(&ours.pixels).zip(&theirs) {
            for c in 0..3 {
                let miss = (ours[c] - b[c]).abs();
                let allowed = b[c].abs() * 2e-5 + 1e-6;
                worst = worst.max(miss / allowed);
                assert!(
                    miss <= allowed,
                    "{name}, {p:?}: ours {ours:?}, the app's {b:?}"
                );
            }
        }
    }
    eprintln!(
        "\n  {} cases, worst miss: {worst:.2} of the tolerance",
        cases.len()
    );
}

#[test]
fn at_rest_it_changes_nothing() {
    let Some(gpu) = common::gpu("at_rest_it_changes_nothing") else {
        return;
    };
    let rgb = common::colours();
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let ours = common::only::<RrColorCalibration>(gpu, serde_json::json!({}))
        .run_pixel_tools(&source, &rgb)
        .unwrap();
    assert_eq!(ours.pixels, rgb.pixels);
}
