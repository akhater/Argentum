//! What a per-pixel tool measures once from the photo: made on the first
//! tick, kept across the rest, made again when its input, its anchor or what
//! it names as its dependency changes, never when an unrelated setting does,
//! and held to a byte budget.
//!
//! The tool is `support/ag_measured.rs`, which counts its measurements. The
//! tests ask for the app's parameters as the app does (`app_params_measured`),
//! so none needs a GPU.

#[path = "support/ag_measured.rs"]
mod ag_measured;
mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use ag_measured::{AgMeasured, MADE};
use argentum_engine::contract::EditDocument;
use argentum_engine::{
    Anchor, GpuSlot, MEASURED_BUDGET_BYTES, MeasuredInput, Measurements, Pipeline, Registry, Rgb,
    app_params, app_params_measured, standard,
};

/// One test at a time: they share the counter.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn registry() -> Registry {
    standard().with::<AgMeasured>()
}

fn edit(gain: f32, depends: f32, bytes: f32) -> EditDocument {
    let mut p = argentum_engine::Pipeline::new(registry()).unwrap();
    p.apply(
        &serde_json::from_value(serde_json::json!({
            "ag_measured": { "gain": gain, "depends": depends, "bytes": bytes }
        }))
        .unwrap(),
    )
    .unwrap();
    p.edit().unwrap()
}

fn picture(red: f32) -> Rgb {
    Rgb::new(4, 4, vec![[red, 0.0, 0.0]; 16])
}

/// The tool's parameter, the last of the packed parameters.
fn last(params: &[[f32; 4]]) -> f32 {
    params.last().unwrap()[0]
}

fn tick(
    r: &Registry,
    doc: &EditDocument,
    m: &Measurements,
    key: u64,
    rgb: &Rgb,
    anchor: Anchor,
) -> f32 {
    let input = MeasuredInput {
        key,
        rgb,
        anchor,
        laplacian: None,
    };
    last(&app_params_measured(r, doc, &[], m, &input).unwrap())
}

#[test]
fn it_is_measured_once_across_many_ticks() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, m, rgb) = (registry(), Measurements::default(), picture(0.5));
    MADE.store(0, Ordering::SeqCst);
    // A slider ticking: the tool's gain moves every time.
    for i in 1..=20 {
        let gain = i as f32 * 0.1;
        let got = tick(&r, &edit(gain, 0.0, 100.0), &m, 1, &rgb, Anchor::default());
        assert!((got - 0.5 * gain).abs() < 1e-6, "{got}");
    }
    assert_eq!(MADE.load(Ordering::SeqCst), 1);
    assert_eq!(m.used_bytes(), 100);
}

#[test]
fn it_is_measured_again_when_the_input_the_anchor_or_a_dependency_changes() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, m, rgb) = (registry(), Measurements::default(), picture(0.5));
    let doc = edit(1.0, 0.0, 100.0);
    MADE.store(0, Ordering::SeqCst);
    tick(&r, &doc, &m, 1, &rgb, Anchor::default());
    // Another input key: another photo, or the same one rendered at another size.
    let other = picture(0.25);
    assert!((tick(&r, &doc, &m, 2, &other, Anchor::default()) - 0.25).abs() < 1e-6);
    assert_eq!(MADE.load(Ordering::SeqCst), 2);
    // Another anchor matrix on the first input.
    let matrix = Anchor {
        matrix: [[2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        ..Anchor::default()
    };
    tick(&r, &doc, &m, 1, &rgb, matrix);
    assert_eq!(MADE.load(Ordering::SeqCst), 3);
    // A setting the measurement names.
    tick(&r, &edit(1.0, 7.0, 100.0), &m, 1, &rgb, Anchor::default());
    assert_eq!(MADE.load(Ordering::SeqCst), 4);
    // And back to where each one was: all four are still kept.
    tick(&r, &doc, &m, 1, &rgb, Anchor::default());
    tick(&r, &doc, &m, 2, &other, Anchor::default());
    tick(&r, &doc, &m, 1, &rgb, matrix);
    assert_eq!(MADE.load(Ordering::SeqCst), 4);
    assert_eq!(m.len(), 4);
}

/// Exposure, the sensor white and the offset reach the tool but are not part
/// of the key: a tick that moves one measures nothing again, unless the
/// measurement names it.
#[test]
fn the_rest_of_the_anchor_is_not_hashed_unless_the_tool_names_it() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, m, rgb) = (registry(), Measurements::default(), picture(0.5));
    let at = |exposure: f32| Anchor {
        exposure,
        sensor_white: exposure,
        offset: exposure,
        ..Anchor::default()
    };
    MADE.store(0, Ordering::SeqCst);
    let doc = edit(1.0, 0.0, 100.0);
    for i in 0..20 {
        let e = i as f32 * 0.1;
        // The per-tick part, laid out from the kept measurement, follows it.
        let got = tick(&r, &doc, &m, 1, &rgb, at(e));
        assert!((got - (0.5 + e)).abs() < 1e-5, "{got}");
    }
    assert_eq!(MADE.load(Ordering::SeqCst), 1);
    // A measurement that reads the Exposure names it: it measures again when it moves.
    let mut p = argentum_engine::Pipeline::new(registry()).unwrap();
    p.apply(
        &serde_json::from_value(serde_json::json!({ "ag_measured": { "reads_exposure": 1 } }))
            .unwrap(),
    )
    .unwrap();
    let reading = p.edit().unwrap();
    MADE.store(0, Ordering::SeqCst);
    tick(&r, &reading, &m, 1, &rgb, at(0.0));
    tick(&r, &reading, &m, 1, &rgb, at(0.0));
    assert_eq!(MADE.load(Ordering::SeqCst), 1);
    tick(&r, &reading, &m, 1, &rgb, at(1.0));
    assert_eq!(MADE.load(Ordering::SeqCst), 2);
}

#[test]
fn an_unrelated_setting_does_not_measure_again() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, m, rgb) = (registry(), Measurements::default(), picture(0.5));
    MADE.store(0, Ordering::SeqCst);
    tick(&r, &edit(1.0, 0.0, 100.0), &m, 1, &rgb, Anchor::default());
    // Another tool's setting, and the tool's own that the measurement does not read.
    let mut p = argentum_engine::Pipeline::new(registry()).unwrap();
    p.apply(
        &serde_json::from_value(serde_json::json!({
            "rr_presence": { "saturation": 30 }, "ag_measured": { "gain": 2.0 }
        }))
        .unwrap(),
    )
    .unwrap();
    tick(&r, &p.edit().unwrap(), &m, 1, &rgb, Anchor::default());
    assert_eq!(MADE.load(Ordering::SeqCst), 1);
}

#[test]
fn without_a_picture_the_tool_is_not_measured() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let r = registry();
    MADE.store(0, Ordering::SeqCst);
    // `app_params`, which reads no photo, leaves the measured tool at rest.
    let params = app_params(&r, &edit(1.0, 0.0, 100.0)).unwrap();
    assert_eq!(params.last().unwrap(), &[0.0; 4]);
    assert_eq!(MADE.load(Ordering::SeqCst), 0);
}

#[test]
fn many_photos_never_take_more_than_the_budget() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, rgb) = (registry(), picture(0.5));
    let m = Measurements::new(1000);
    for key in 0..50 {
        tick(&r, &edit(1.0, 0.0, 300.0), &m, key, &rgb, Anchor::default());
        assert!(m.used_bytes() <= 1000, "{}", m.used_bytes());
    }
    assert_eq!((m.len(), m.used_bytes()), (3, 900));
    // The most recent are the ones kept: 49 is, 0 is not.
    MADE.store(0, Ordering::SeqCst);
    tick(&r, &edit(1.0, 0.0, 300.0), &m, 49, &rgb, Anchor::default());
    assert_eq!(MADE.load(Ordering::SeqCst), 0);
    tick(&r, &edit(1.0, 0.0, 300.0), &m, 0, &rgb, Anchor::default());
    assert_eq!(MADE.load(Ordering::SeqCst), 1);
    // One bigger than the whole budget is handed back and not kept.
    let before = m.used_bytes();
    tick(&r, &edit(1.0, 0.0, 5000.0), &m, 99, &rgb, Anchor::default());
    assert!(m.used_bytes() <= before);
    // The budget the pipeline starts with is a number, and holds.
    assert_eq!(MEASURED_BUDGET_BYTES, 20 << 20);
    m.set_budget_bytes(300);
    assert!(m.used_bytes() <= 300);
}

#[test]
fn a_photo_let_go_takes_its_measurements_with_it() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, m, rgb) = (registry(), Measurements::default(), picture(0.5));
    let doc = edit(1.0, 0.0, 100.0);
    // The app's path names the photo by the input's key.
    tick(&r, &doc, &m, 1, &rgb, Anchor::default());
    tick(&r, &doc, &m, 2, &rgb, Anchor::default());
    m.forget(1);
    assert_eq!((m.len(), m.used_bytes()), (1, 100));
    m.forget(2);
    assert_eq!((m.len(), m.used_bytes()), (0, 0));
}

#[test]
fn the_pipeline_lends_the_pass_input_and_drops_it_with_the_photo() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(gpu) = common::gpu("the_pipeline_lends_the_pass_input_and_drops_it_with_the_photo")
    else {
        return;
    };
    let source = common::source(64, 48);
    let mut p = Pipeline::with_gpu(Arc::new(registry()), GpuSlot::with(gpu)).unwrap();
    let rgb = picture(0.5);
    MADE.store(0, Ordering::SeqCst);
    for gain in [1.0, 1.5, 2.0] {
        p.apply(
            &serde_json::from_value(serde_json::json!({ "ag_measured": { "gain": gain } }))
                .unwrap(),
        )
        .unwrap();
        p.run_pixel_tools(&source, &rgb).unwrap();
    }
    assert_eq!(MADE.load(Ordering::SeqCst), 1);
    assert_eq!(p.measured_bytes(), 100);
    p.forget(source.key);
    assert_eq!(p.measured_bytes(), 0);
}
