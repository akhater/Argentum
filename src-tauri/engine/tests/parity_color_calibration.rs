//! `rr_color_calibration` through its pixel pass on a picture of every colour, held to what it
//! drew when the app's `apply_color_calibration` (`shaders/shader.wgsl`) was still there to
//! compare with (2 parts in 10^5 of the value, or 10^-6 absolute near zero): the output of each
//! case is recorded as block means in `tests/rr_color_calibration.tsv` (`common::held`); record
//! again with `AG_RECORD=1 cargo test --test parity_color_calibration`. At rest the result is the
//! input, exactly.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::rr_color_calibration::RrColorCalibration;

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

#[test]
fn colour_calibration_is_the_recorded_one() {
    let Some(gpu) = common::gpu("colour_calibration_is_the_recorded_one") else {
        return;
    };
    let rgb = common::colours();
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
    let mut held = Vec::new();
    for (name, v) in &cases {
        let patch: serde_json::Map<String, serde_json::Value> = KEYS
            .iter()
            .zip(v)
            .map(|(k, x)| (k.to_string(), (*x).into()))
            .collect();
        let ours = common::only::<RrColorCalibration>(gpu.clone(), patch.into())
            .run_pixel_tools(&source, &rgb)
            .unwrap();
        held.push((
            name.clone(),
            common::grid_of(&ours.pixels, rgb.width, rgb.height),
        ));
    }
    common::held("rr_color_calibration.tsv", &held);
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
