//! `rr_hsl` against the app's `apply_hsl_panel` (`shaders/shader.wgsl`): the
//! engine's through its pixel pass, the app's as it is, on the same GPU and
//! the same half-float input. (The app's function takes the pixel's
//! coordinates and never reads them; the test passes zeros.)
//!
//! Stated tolerance: 2 parts in 10^5 of the value, or 10^-6 absolute near
//! zero. Both run the same WGSL in different shaders, which the GPU's
//! compiler may arrange differently. At rest the result is the input,
//! exactly.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::rr_hsl::RrHsl;
use common::app_shader::{AppShader, Job};

const BANDS: [&str; 8] = [
    "red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta",
];

/// The slider values as the app's shader takes them: hue x 0.3, the others
/// over 100, laid out as `HslBands`' six `vec4`s.
fn app_params(values: &[[f32; 3]; 8]) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0f32; 4]; 6];
    for (i, v) in values.iter().enumerate() {
        out[i / 4][i % 4] = v[0] * 0.3;
        out[2 + i / 4][i % 4] = v[1] / 100.0;
        out[4 + i / 4][i % 4] = v[2] / 100.0;
    }
    out
}

fn patch(values: &[[f32; 3]; 8]) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (band, v) in BANDS.iter().zip(values) {
        for (kind, x) in ["hue", "saturation", "luminance"].iter().zip(v) {
            map.insert(format!("{band}_{kind}"), (*x).into());
        }
    }
    serde_json::Value::Object(map)
}

fn one(band: usize, v: [f32; 3]) -> [[f32; 3]; 8] {
    let mut all = [[0.0; 3]; 8];
    all[band] = v;
    all
}

#[test]
fn the_hsl_panel_is_the_apps_shader() {
    let Some(gpu) = common::gpu("the_hsl_panel_is_the_apps_shader") else {
        return;
    };
    let shader = AppShader::new(
        gpu.clone(),
        "return vec4<f32>(apply_hsl_panel(v.xyz, HslBands(ag_test_params[0], ag_test_params[1], ag_test_params[2], ag_test_params[3], ag_test_params[4], ag_test_params[5]), vec2<i32>(0, 0)), 0.0);",
    );
    let rgb = common::colours();
    let inputs = common::elements(&rgb);
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let mut cases: Vec<(String, [[f32; 3]; 8])> = Vec::new();
    // Each band alone, at the slider's ends and in the middle, for each of
    // its three sliders.
    for (band, name_of_band) in BANDS.iter().enumerate() {
        for (name, v) in [
            ("hue +100", [100.0, 0.0, 0.0]),
            ("hue -100", [-100.0, 0.0, 0.0]),
            ("sat +100", [0.0, 100.0, 0.0]),
            ("sat -100", [0.0, -100.0, 0.0]),
            ("lum +100", [0.0, 0.0, 100.0]),
            ("lum -100", [0.0, 0.0, -100.0]),
            ("mixed", [35.0, -45.0, 25.0]),
        ] {
            cases.push((format!("{name_of_band} {name}"), one(band, v)));
        }
    }
    // Every band at once, at the ends and in between.
    let mut all = [[0.0; 3]; 8];
    let mut ends = [[0.0; 3]; 8];
    for (i, (a, e)) in all.iter_mut().zip(ends.iter_mut()).enumerate() {
        *a = [
            (i as f32 * 29.0 % 200.0) - 100.0,
            (i as f32 * 53.0 % 200.0) - 100.0,
            (i as f32 * 71.0 % 200.0) - 100.0,
        ];
        *e = [100.0, -100.0, 100.0];
    }
    cases.push(("all bands, spread".into(), all));
    cases.push(("all bands, ends".into(), ends));
    cases.push(("all bands, other ends".into(), ends.map(|v| v.map(|x| -x))));
    let mut worst = 0.0f32;
    for (name, values) in &cases {
        let theirs = shader.run(&Job {
            inputs: &inputs,
            params: &app_params(values),
            ..Default::default()
        });
        let ours = common::only::<RrHsl>(gpu.clone(), patch(values))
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
    let ours = common::only::<RrHsl>(gpu, serde_json::json!({}))
        .run_pixel_tools(&source, &rgb)
        .unwrap();
    assert_eq!(ours.pixels, rgb.pixels);
}
