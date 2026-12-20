//! `rm_dehaze`, the tool, against the app's `rm_dehaze` shader function on the
//! parity fixture of `parity_rm_haze.rs`: the photo measured by the tool
//! itself (`Context::measured`), its haze handed to the pass as data
//! (`Tool::pixel_data`), the engine's pixel pass against the app's shader
//! reading the twin's haze. Then the measurement's own behaviour: made once
//! and sent to the GPU once across 20 ticks of the slider, again when a
//! setting it reads changes, its real bytes counted.
//!
//! Stated tolerance: the parity test's, ΔE00 over the picture mean under 0.1
//! and 99th percentile under 0.5.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{SRGB_TO_PROPHOTO, delta_e2000, lab, mul};
use argentum_engine::rm_haze::{Haze, layout};
use argentum_engine::rm_local_tone::{LocalTone, layout as tone};
use argentum_engine::tools::rm_dehaze::RmDehaze;
use argentum_engine::{
    Anchor, GpuSlot, MeasuredInput, Measurements, Pipeline, Registry, Rgb, app_data_measured,
    app_params_measured,
};
use common::app_shader::{AppShader, Job};

const APP_DEHAZE: &str = r#"
    let p = ag_test_params[0];
    let width = u32(p.z);
    let coord = vec2<f32>(f32(i % width), f32(i / width));
    return vec4<f32>(rm_dehaze(v.xyz, coord, p.zw, p.x, p.y), 0.0);
"#;

const SLIDERS: [f32; 6] = [25.0, 60.0, 100.0, -25.0, -60.0, -100.0];

fn scene(w: usize, h: usize) -> Rgb {
    let air = [0.6, 0.65, 0.75];
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let mut surface = [0.02 + 0.3 * x, 0.015 + 0.25 * x, 0.01 + 0.2 * x];
            if ((x * 9.0) as i32 + (y * 7.0) as i32) % 3 == 0 {
                surface = [0.004, 0.05 * y, 0.002];
            }
            let t = 0.35 + 0.6 * y;
            let noise = 1.0 + 0.1 * ((i * 7919 % 1013) as f32 / 1013.0 - 0.5);
            common::half_exact(std::array::from_fn(|c| {
                (surface[c] * t + air[c] * (1.0 - t)) * noise
            }))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

/// The twin's haze for `rgb`, as the app lays it out.
fn twin(rgb: &Rgb, rendered: bool) -> Haze {
    let channel = |k: usize| {
        LocalTone::reduce(rgb.width, rgb.height, |x, y| {
            mul(SRGB_TO_PROPHOTO, rgb.pixels[y * rgb.width + x])[k]
        })
    };
    let ((r, w, h), (g, ..), (b, ..)) = (channel(0), channel(1), channel(2));
    let scene: Vec<[f32; 3]> = (0..w * h).map(|i| [r[i], g[i], b[i]]).collect();
    Haze::new(&scene, w, h, rendered)
}

fn anchor(exposure: f32) -> Anchor {
    Anchor {
        exposure,
        ..Anchor::default()
    }
}

fn pipeline(gpu: Arc<argentum_engine::Gpu>, patch: serde_json::Value) -> Pipeline {
    let mut p = Pipeline::with_gpu(
        Arc::new(Registry::new().with::<RmDehaze>()),
        GpuSlot::with(gpu),
    )
    .unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_dehaze": patch })).unwrap())
        .unwrap();
    p
}

#[test]
fn the_tool_is_the_apps_rm_dehaze_on_a_picture() {
    let Some(gpu) = common::gpu("the_tool_is_the_apps_rm_dehaze_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu.clone(), APP_DEHAZE);
    let source = common::source(64, 48);
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = scene(w, h);
        let inputs = common::elements(&rgb);
        for rendered in [false, true] {
            let mut data = vec![0f32; tone::LEN];
            data.extend(twin(&rgb, rendered).gpu_data());
            for exposure in [0.0, 1.0] {
                for slider in SLIDERS {
                    let theirs = shader.run(&Job {
                        inputs: &inputs,
                        params: &[[slider / 100.0, f32::exp2(exposure), w as f32, h as f32]],
                        input_size: (w as u32, h as u32),
                        local_tone: &data,
                        ..Default::default()
                    });
                    let kind = if rendered { "rendered" } else { "raw" };
                    let mut p = pipeline(
                        gpu.clone(),
                        serde_json::json!({ "dehaze": slider, "kind": kind }),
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
                    let effect: f64 = rgb
                        .pixels
                        .iter()
                        .zip(&ours.pixels)
                        .map(|(i, o)| {
                            delta_e2000(lab(i.map(|v| v.max(0.0))), lab(o.map(|v| v.max(0.0))))
                        })
                        .sum::<f64>()
                        / errors.len() as f64;
                    errors.sort_by(f64::total_cmp);
                    let mean = errors.iter().sum::<f64>() / errors.len() as f64;
                    let p99 = errors[(errors.len() - 1) * 99 / 100];
                    eprintln!(
                        "  {w}x{h} {kind} exposure {exposure} Dehaze {slider}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})"
                    );
                    assert!(
                        mean < 0.1 && p99 < 0.5,
                        "{w}x{h} {kind} {exposure} {slider}"
                    );
                    assert!(
                        effect > 0.05,
                        "{w}x{h} {kind} {exposure} {slider}: no effect"
                    );
                }
            }
        }
    }
}

#[test]
fn the_haze_is_made_and_sent_once_across_twenty_ticks_and_again_when_the_kind_moves() {
    let Some(gpu) = common::gpu("the_haze_is_made_and_sent_once_across_twenty_ticks") else {
        return;
    };
    let (rgb, source) = (scene(400, 300), common::source(64, 48));
    let mut p = pipeline(gpu, serde_json::json!({ "dehaze": 10 }));
    for i in 1..=20 {
        p.apply(
            &serde_json::from_value(serde_json::json!({ "rm_dehaze": { "dehaze": i * 4 } }))
                .unwrap(),
        )
        .unwrap();
        p.run_pixel_tools(&source, &rgb).unwrap();
    }
    assert_eq!(p.data_uploads(), 1, "one haze, one upload");
    // The real bytes: the header and one plane of the copy (a 400 x 300 picture is
    // its own copy, under the 512 px edge).
    // Beside it, the measurement copy every tool is laid out from.
    let copy = 4 * 3 * 400 * 300;
    let expected = 4 * (layout::DENSITY_AT + 400 * 300) + copy;
    assert_eq!(p.measured_bytes(), expected);
    // Exposure only moves the gain, a number in the parameters.
    p.set_anchor(anchor(1.0));
    p.run_pixel_tools(&source, &rgb).unwrap();
    assert_eq!(p.data_uploads(), 1);
    assert_eq!(p.measured_bytes(), expected);
    // The kind is read by the measurement: another haze, with its two planes.
    p.apply(
        &serde_json::from_value(serde_json::json!({ "rm_dehaze": { "kind": "rendered" } }))
            .unwrap(),
    )
    .unwrap();
    p.run_pixel_tools(&source, &rgb).unwrap();
    assert_eq!(p.data_uploads(), 2);
    assert_eq!(
        p.measured_bytes(),
        expected + 4 * (layout::DENSITY_AT + 2 * 400 * 300)
    );
}

fn doc(patch: serde_json::Value) -> argentum_engine::contract::EditDocument {
    let mut p = Pipeline::new(Registry::new().with::<RmDehaze>()).unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_dehaze": patch })).unwrap())
        .unwrap();
    p.edit().unwrap()
}

#[test]
fn the_app_gets_the_haze_by_slots_and_a_mask_alone_asks_for_it() {
    let registry = Registry::new().with::<RmDehaze>();
    let (m, rgb) = (Measurements::default(), scene(400, 300));
    let input = MeasuredInput {
        key: 1,
        rgb: &rgb,
        anchor: anchor(0.0),
        laplacian: None,
    };
    let ask = |global: serde_json::Value, masks: &[serde_json::Value]| {
        let masks: Vec<_> = masks.iter().cloned().map(doc).collect();
        let params =
            app_params_measured(&registry, &doc(global.clone()), &masks, &m, &input).unwrap();
        let data = app_data_measured(&registry, &doc(global), &masks, &m, &input).unwrap();
        (params, data)
    };
    // At rest everywhere: nothing, and nothing measured.
    let (params, data) = ask(serde_json::json!({}), &[serde_json::json!({})]);
    assert!(params.iter().all(|v| *v == [0.0; 4]) && data.is_empty());
    assert_eq!(m.len(), 0);
    // A mask alone: the haze, and the global slider slot 0.
    let (params, data) = ask(
        serde_json::json!({}),
        &[serde_json::json!({ "dehaze": 40 })],
    );
    assert_eq!(params.len(), 2);
    assert_eq!(params[0], [0.0; 4]);
    assert_eq!(params[1][1], 1.0, "a haze is handed over");
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].0, "rm_dehaze");
    assert_eq!(data[0].1.len(), layout::DENSITY_AT + 400 * 300);
    assert_eq!(m.len(), 2);
    // The edit's own Dehaze decides its slot.
    let (own, _) = ask(
        serde_json::json!({ "dehaze": -30 }),
        &[serde_json::json!({ "dehaze": 40 })],
    );
    assert!((own[0][0] + 0.30).abs() < 1e-6);
}

#[test]
fn the_tool_declares_the_most_the_app_lays_out() {
    let pixel = <RmDehaze as argentum_engine::Tool>::PIXEL.unwrap();
    // A rendered file's two planes of the largest copy, and the header.
    assert_eq!(pixel.data, layout::LEN);
    assert_eq!(pixel.params, 2);
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rm_dehaze").unwrap();
    assert_eq!(mine.data.len(), layout::LEN);
    assert_eq!(mine.additive, vec![mine.slots.start]);
}
