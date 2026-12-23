//! `rr_hsl` through its pixel pass on a picture of every colour, held to what it drew when the
//! app's `apply_hsl_panel` (`shaders/shader.wgsl`) was still there to compare with (2 parts in 10^5
//! of the value, or 10^-6 absolute near zero): the output of each case is recorded as block means
//! in `tests/rr_hsl.tsv` (`common::held`); record again with `AG_RECORD=1 cargo test --test
//! parity_hsl`. At rest the result is the input, exactly.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::rr_hsl::RrHsl;

const BANDS: [&str; 8] = [
    "red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta",
];

/// The slider values as the app's shader takes them: hue x 0.3, the others
/// over 100, laid out as `HslBands`' six `vec4`s.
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
fn the_hsl_panel_is_the_recorded_one() {
    let Some(gpu) = common::gpu("the_hsl_panel_is_the_recorded_one") else {
        return;
    };
    let rgb = common::colours();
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
    let mut held = Vec::new();
    for (name, values) in &cases {
        let ours = common::only::<RrHsl>(gpu.clone(), patch(values))
            .run_pixel_tools(&source, &rgb)
            .unwrap();
        held.push((
            name.clone(),
            common::grid_of(&ours.pixels, rgb.width, rgb.height),
        ));
    }
    common::held("rr_hsl.tsv", &held);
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
