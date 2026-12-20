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
        &[],
        m,
        &MeasuredInput {
            key: 1,
            rgb,
            anchor: a,
            laplacian: None,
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
        assert_eq!(got.len(), 653);
        assert!((got[0][0] - i as f32 / 100.0).abs() < 1e-6);
        assert_eq!(got[1][1], 1.0);
    }
    eprintln!(
        "  20 ticks, the first measuring a 24,000 px copy: {:?}",
        started.elapsed()
    );
    assert_eq!(m.len(), 2);
    // Beside the measurement copy every tool is laid out from.
    let bytes = m.used_bytes() - argentum_engine::Reduced::of(&rgb).bytes();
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
    assert_eq!(m.len(), 2);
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
    assert_eq!(m.len(), 3);
}

#[test]
fn the_share_table_takes_six_hundred_and_fifty_three_parameters() {
    let pixel = <RmWhites as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(pixel.params, 653);
    // The app's slots for it are 653 and a mask adds to the first alone: its
    // row is one slot, not a table.
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rm_whites").unwrap();
    assert_eq!(mine.slots.len(), 653);
    assert_eq!(mine.additive, vec![mine.slots.start]);
    assert_eq!(
        pixel.params,
        2 + (layout::ROWS * layout::SAMPLES).div_ceil(4)
    );
}

fn doc(patch: serde_json::Value) -> argentum_engine::contract::EditDocument {
    let mut p = Pipeline::new(Registry::new().with::<RmWhites>()).unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_whites": patch })).unwrap())
        .unwrap();
    p.edit().unwrap()
}

fn with_masks(
    m: &Measurements,
    rgb: &Rgb,
    global: serde_json::Value,
    masks: &[serde_json::Value],
) -> Vec<[f32; 4]> {
    let registry = Registry::new().with::<RmWhites>();
    let masks: Vec<_> = masks.iter().cloned().map(doc).collect();
    app_params_measured(
        &registry,
        &doc(global),
        &masks,
        m,
        &MeasuredInput {
            key: 1,
            rgb,
            anchor: anchor(0.0),
            laplacian: None,
        },
    )
    .unwrap()
}

#[test]
fn a_mask_alone_gets_the_table_and_the_global_share_stays_zero() {
    let (m, rgb) = (Measurements::default(), scene(400, 60));
    // The edit's own Whites is at rest, a mask's is not: the table is laid out,
    // for the mask's settings, and the slot a mask adds to is the edit's own, 0.
    let got = with_masks(
        &m,
        &rgb,
        serde_json::json!({}),
        &[serde_json::json!({ "whites": 40 })],
    );
    assert_eq!(got.len(), 653);
    assert_eq!(got[0], [0.0; 4]);
    assert_eq!(got[1][1], 1.0, "a table is handed over");
    assert!(got[2..].iter().any(|v| *v != [0.0; 4]));
    assert_eq!(m.len(), 2);
    // The edit's own Whites decides its own slot, and the table is the same.
    let own = with_masks(
        &m,
        &rgb,
        serde_json::json!({ "whites": 30 }),
        &[serde_json::json!({ "whites": 40 })],
    );
    assert!((own[0][0] - 0.30).abs() < 1e-6);
    assert_eq!(own[1..], got[1..]);
    // Nothing at rest anywhere: nothing laid out, nothing measured.
    let fresh = Measurements::default();
    let rest = with_masks(
        &fresh,
        &rgb,
        serde_json::json!({}),
        &[serde_json::json!({})],
    );
    assert!(rest.iter().all(|v| *v == [0.0; 4]));
    assert_eq!(fresh.len(), 0);
}

/// What a mask carries for the measured tools: its slider, not their tables.
#[test]
fn a_masks_row_holds_the_sliders_and_no_table() {
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let row = |id: &str| slots.iter().find(|s| s.tool == id).unwrap();
    let (whites, blacks) = (row("rm_whites"), row("rm_blacks"));
    assert_eq!(whites.additive.len() + blacks.additive.len(), 2);
    let tables = whites.slots.len() + blacks.slots.len();
    assert_eq!(tables, 653 + 401);
    // Each slot is a vec4 of 16 bytes: a mask's row grows by 32 bytes, not by 16,864.
    assert_eq!(16 * (whites.additive.len() + blacks.additive.len()), 32);
    assert_eq!(16 * tables, 16_864);
}

/// The slider is signed so a sum of the edit's and the masks' keeps its sign:
/// a negative global Whites is `rr_basic_tone`'s and acts nothing here, but it is
/// the global share of the sum a mask's positive Whites is added to.
#[test]
fn a_negative_global_whites_is_the_global_share_and_a_masks_table_is_still_laid_out() {
    let (m, rgb) = (Measurements::default(), scene(400, 60));
    // Alone: the slider, no table, nothing measured.
    let alone = with_masks(&m, &rgb, serde_json::json!({ "whites": -30 }), &[]);
    assert_eq!(alone.len(), 653);
    assert!((alone[0][0] + 0.30).abs() < 1e-6);
    assert!(alone[1..].iter().all(|v| *v == [0.0; 4]));
    assert_eq!(m.len(), 0);
    // A mask above 0: its table, with the edit's -0.30 kept as the global share.
    let got = with_masks(
        &m,
        &rgb,
        serde_json::json!({ "whites": -30 }),
        &[
            serde_json::json!({ "whites": -10 }),
            serde_json::json!({ "whites": 40 }),
        ],
    );
    assert!((got[0][0] + 0.30).abs() < 1e-6);
    assert_eq!(got[1][1], 1.0, "a table is handed over");
    assert!(got[2..].iter().any(|v| *v != [0.0; 4]));
    assert_eq!(m.len(), 2);
    // A mask's own call (no photo): its slider, positive or negative, and no table.
    let own = argentum_engine::app_params(
        &Registry::new().with::<RmWhites>(),
        &doc(serde_json::json!({ "whites": -10 })),
    )
    .unwrap();
    assert!((own[0][0] + 0.10).abs() < 1e-6);
    assert!(own[1..].iter().all(|v| *v == [0.0; 4]));
}
