//! `rm_dehaze`, the tool, held to what it drew when the app's hand `rm_dehaze` was still there to
//! compare with, on the scene of the hand parity fixture (the photo measured by the tool itself,
//! its haze handed to the pass as data, `Tool::pixel_data`): the tool's output for each case is
//! recorded as block means in `tests/rm_dehaze.tsv` (`common::held`), and the tool must give them
//! again. At the last commit with both, the tool and the hand function agreed to a mean ΔE00
//! under 0.1 and a 99th percentile under 0.5 on every case. Then the measurement's own
//! behaviour: made once and sent to the GPU once across 20 ticks of the slider, again when a
//! setting it reads changes, its real bytes counted. After a change meant to move the render,
//! record again: `AG_RECORD=1 cargo test --test rm_dehaze_tool`.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::rm_haze::layout;
use argentum_engine::tools::rm_dehaze::RmDehaze;
use argentum_engine::{
    Anchor, GpuSlot, MeasuredInput, Measurements, Pipeline, Registry, Rgb, app_data_measured,
    app_params_measured,
};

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
fn the_tools_dehaze_is_the_recorded_one() {
    let Some(gpu) = common::gpu("the_tools_dehaze_is_the_recorded_one") else {
        return;
    };
    let source = common::source(64, 48);
    let mut cases = Vec::new();
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = scene(w, h);
        for rendered in [false, true] {
            for exposure in [0.0, 1.0] {
                for slider in SLIDERS {
                    let kind = if rendered { "rendered" } else { "raw" };
                    let mut p = pipeline(
                        gpu.clone(),
                        serde_json::json!({ "dehaze": slider, "kind": kind }),
                    );
                    p.set_anchor(anchor(exposure));
                    let ours = p.run_pixel_tools(&source, &rgb).unwrap();
                    let effect: f64 = rgb
                        .pixels
                        .iter()
                        .zip(&ours.pixels)
                        .map(|(i, o)| {
                            delta_e2000(lab(i.map(|v| v.max(0.0))), lab(o.map(|v| v.max(0.0))))
                        })
                        .sum::<f64>()
                        / ours.pixels.len() as f64;
                    assert!(
                        effect > 0.05,
                        "{w}x{h} {kind} {exposure} {slider}: no effect"
                    );
                    let shown: Vec<[f32; 3]> =
                        ours.pixels.iter().map(|p| p.map(|v| v.max(0.0))).collect();
                    cases.push((
                        format!("{w}x{h} {kind} exposure {exposure} Dehaze {slider}"),
                        common::grid_of(&shown, w, h),
                    ));
                }
            }
        }
    }
    common::held("rm_dehaze.tsv", &cases);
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
