//! `rm_whites`, the tool, against the app's `rm_whites` shader function on the
//! parity fixture of `parity_rm_whites.rs`: the photo measured by the tool
//! itself (`Context::measured`), the engine's pixel pass against the app's
//! shader reading the twin's shares. Then the measurement's own behaviour: made
//! once across 20 ticks of the slider, again when a setting it reads changes,
//! its bytes counted.
//!
//! Stated tolerance: the parity test's, ΔE00 over the picture mean under 0.1
//! and 99th percentile under 0.5.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{SRGB_TO_PROPHOTO, delta_e2000, lab, mul};
use argentum_engine::rm_blacks::layout as blacks;
use argentum_engine::rm_haze::layout as haze;
use argentum_engine::rm_local_tone::layout as tone;
use argentum_engine::rm_whites::{Measures, Whites, layout, luminance};
use argentum_engine::tools::rm_whites::RmWhites;
use argentum_engine::{
    Anchor, GpuSlot, MeasuredInput, Measurements, Pipeline, Registry, Rgb, app_params_measured,
};
use common::app_shader::{AppShader, Job};

const APP_WHITES: &str = r#"
    return vec4<f32>(rm_whites(v.xyz, ag_test_params[0].x), 0.0);
"#;

const SETTINGS: [f32; 5] = [12.5, 40.0, 50.0, 77.0, 100.0];
const SENSOR_WHITE: f32 = 1.0;
const OFFSET: f32 = 0.3;
const WHITE: f32 = 0.9;

fn scene(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let level = (2f32).powf(-12.0 + 14.0 * x);
            let tint = [1.0 + 0.4 * y, 1.0, 1.0 - 0.5 * y];
            common::half_exact(tint.map(|t| level * t))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

/// The twin's shares for `rgb`, as the app lays them out.
fn twin(rgb: &Rgb, exposure: f32) -> Whites {
    let scene: Vec<[f32; 3]> = rgb
        .pixels
        .iter()
        .map(|p| mul(SRGB_TO_PROPHOTO, *p))
        .collect();
    let lum: Vec<f32> = scene.iter().map(|p| luminance(*p)).collect();
    let m = Measures::of(&scene, &lum, rgb.width, rgb.height, SENSOR_WHITE);
    Whites::new(m, exposure, OFFSET, WHITE)
}

fn anchor(exposure: f32) -> Anchor {
    Anchor {
        exposure,
        sensor_white: SENSOR_WHITE,
        offset: OFFSET,
        ..Anchor::default()
    }
}

fn pipeline(gpu: Arc<argentum_engine::Gpu>, patch: serde_json::Value) -> Pipeline {
    let mut p = Pipeline::with_gpu(
        Arc::new(Registry::new().with::<RmWhites>()),
        GpuSlot::with(gpu),
    )
    .unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_whites": patch })).unwrap())
        .unwrap();
    p
}

#[test]
fn the_tool_is_the_apps_rm_whites_on_a_picture() {
    let Some(gpu) = common::gpu("the_tool_is_the_apps_rm_whites_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu.clone(), APP_WHITES);
    let rgb = scene(400, 60);
    let source = common::source(64, 48);
    let inputs = common::elements(&rgb);
    for exposure in [0.0, 1.5] {
        let whites = twin(&rgb, exposure);
        let mut data = vec![0f32; tone::LEN + haze::LEN + blacks::LEN];
        data.extend(whites.gpu_data());
        for slider in SETTINGS {
            let s = slider / 100.0;
            let theirs = shader.run(&Job {
                inputs: &inputs,
                params: &[[s, 0.0, 0.0, 0.0]],
                input_size: (rgb.width as u32, rgb.height as u32),
                local_tone: &data,
                ..Default::default()
            });
            let mut p = pipeline(
                gpu.clone(),
                serde_json::json!({ "whites": slider, "white": WHITE }),
            );
            p.set_anchor(anchor(exposure));
            let ours = p.run_pixel_tools(&source, &rgb).unwrap();
            let mut errors: Vec<f64> = ours
                .pixels
                .iter()
                .zip(&theirs)
                .map(|(a, g)| {
                    let a = a.map(|v| v.max(0.0));
                    let b = [g[0].max(0.0), g[1].max(0.0), g[2].max(0.0)];
                    delta_e2000(lab(a), lab(b))
                })
                .collect();
            // The tool does something: it is not the input.
            let effect: f64 = rgb
                .pixels
                .iter()
                .zip(&ours.pixels)
                .map(|(i, o)| delta_e2000(lab(i.map(|v| v.max(0.0))), lab(o.map(|v| v.max(0.0)))))
                .sum::<f64>()
                / errors.len() as f64;
            errors.sort_by(f64::total_cmp);
            let mean = errors.iter().sum::<f64>() / errors.len() as f64;
            let p99 = errors[(errors.len() - 1) * 99 / 100];
            eprintln!(
                "  exposure {exposure} Whites {slider}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})"
            );
            assert!(mean < 0.1 && p99 < 0.5, "{exposure} {slider}");
            assert!(effect > 0.1, "{exposure} {slider}: no effect");
        }
    }
}

fn params(
    registry: &Registry,
    m: &Measurements,
    rgb: &Rgb,
    a: Anchor,
    patch: serde_json::Value,
) -> Vec<[f32; 4]> {
    let mut p = Pipeline::new(Registry::new().with::<RmWhites>()).unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_whites": patch })).unwrap())
        .unwrap();
    app_params_measured(
        registry,
        &p.edit().unwrap(),
        m,
        &MeasuredInput {
            key: 1,
            rgb,
            anchor: a,
        },
    )
    .unwrap()
}

#[test]
fn it_is_measured_once_across_twenty_ticks_and_again_when_a_dependency_moves() {
    let registry = Registry::new().with::<RmWhites>();
    let (m, rgb) = (Measurements::default(), scene(400, 60));
    let at = anchor(0.0);
    // At rest: nothing measured, nothing kept.
    let rest = params(&registry, &m, &rgb, at, serde_json::json!({}));
    assert!(rest.iter().all(|v| *v == [0.0; 4]));
    assert_eq!(m.len(), 0);
    // Twenty ticks of its own slider: one measurement.
    let started = std::time::Instant::now();
    for i in 1..=20 {
        let got = params(
            &registry,
            &m,
            &rgb,
            at,
            serde_json::json!({ "whites": i as f32 }),
        );
        assert_eq!(got.len(), 652);
        assert!((got[0][0] - i as f32 / 100.0).abs() < 1e-6);
        assert_eq!(got[0][2], 1.0);
    }
    eprintln!(
        "  20 ticks, the first measuring a 24,000 px copy: {:?}",
        started.elapsed()
    );
    assert_eq!(m.len(), 1);
    let bytes = m.used_bytes();
    assert_eq!(bytes, std::mem::size_of::<Measures>());
    assert!(bytes > 0 && bytes < 256, "{bytes}");
    // Exposure, the offset and the white only lay the shares out again.
    for e in [0.5, 1.0] {
        params(
            &registry,
            &m,
            &rgb,
            anchor(e),
            serde_json::json!({ "whites": 50, "white": 0.8 }),
        );
    }
    assert_eq!(m.len(), 1);
    // The sensor's white is read by the measures: another measurement.
    let other = Anchor {
        sensor_white: 2.0,
        ..at
    };
    params(
        &registry,
        &m,
        &rgb,
        other,
        serde_json::json!({ "whites": 50 }),
    );
    assert_eq!(m.len(), 2);
}

#[test]
fn the_share_table_takes_six_hundred_and_fifty_two_parameters() {
    let pixel = <RmWhites as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(pixel.params, 652);
    // The app's slots for it are all 652, and masks do not add to them.
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rm_whites").unwrap();
    assert_eq!((mine.slots.len(), mine.additive), (652, false));
    assert_eq!(
        pixel.params,
        1 + (layout::ROWS * layout::SAMPLES).div_ceil(4)
    );
}
