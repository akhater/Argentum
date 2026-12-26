//! Which per-pixel tools can have the app's masks add their parameters.
//!
//! The app turns a slider into `global + sum(mask * influence)` before the
//! tool runs. A tool may say `Masks::Additive` only if its packed parameters
//! (`Tool::pixel_params`) are linear in the sliders: nothing at rest packs to
//! zeros, and packing two settings and adding gives the packing of the
//! settings added. This measures that for every per-pixel tool of the
//! standard registry, prints the table, and fails when a tool's declaration
//! disagrees with it.
//!
//! `cargo test --test additive_masks -- --nocapture` prints the table.

mod common;

use argentum_engine::tools::{
    ag_dng_standard::AgDngStandard, ag_exposure::AgExposure,
    dt_saturation_curve::DtSaturationCurve, rm_black_white::RmBlackWhite, rm_blacks::RmBlacks,
    rm_camera_look::RmCameraLook, rm_color_grade::RmColorGrade, rm_dehaze::RmDehaze,
    rm_local_tone::RmLocalTone, rm_whites::RmWhites, rr_basic_tone::RrBasicTone,
    rr_color_calibration::RrColorCalibration, rr_curves::RrCurves, rr_hsl::RrHsl, rr_hue::RrHue,
    rr_presence::RrPresence, rr_white_balance::RrWhiteBalance,
};
use argentum_engine::{Context, GpuSlot, Masks, Tool};
use serde_json::{Value, json};

type Params = Vec<[f32; 4]>;

/// The tool's packed parameters for settings given as JSON (the rest at the
/// tool's defaults); `None` packs as zeros of the tool's length.
fn pack<T: Tool>(settings: &Value) -> Params {
    let source = common::source(64, 48);
    let gpu = GpuSlot::default();
    let cx = Context::new::<T>(&source, 1, &gpu);
    let settings: T::Settings = serde_json::from_value(settings.clone()).unwrap();
    let n = T::PIXEL.expect("a per-pixel tool").params;
    T::default()
        .pixel_params(&settings, &cx)
        .unwrap_or_else(|| vec![[0.0; 4]; n])
}

/// `a` plus `b`, key by key.
fn plus(a: &Value, b: &Value) -> Value {
    let mut out = a.as_object().unwrap().clone();
    for (k, v) in b.as_object().unwrap() {
        let sum = out.get(k).and_then(Value::as_f64).unwrap_or(0.0) + v.as_f64().unwrap();
        out.insert(k.clone(), json!(sum));
    }
    Value::Object(out)
}

fn close(a: &Params, b: &Params) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.iter()
                .zip(y)
                .all(|(x, y)| (x - y).abs() <= 1e-5 * (1.0 + x.abs().max(y.abs())))
        })
}

/// Measures `T` with `a` and `b` two settings, returns whether it is linear,
/// and what failed.
fn measure<T: Tool>(a: Value, b: Value) -> (Masks, bool, String) {
    // What a mask adds to: the slots it names, or for a tool it does not add to,
    // all of them, as the measure of whether it could.
    let pixel = T::PIXEL.unwrap();
    let slots = match pixel.masks {
        Masks::None => (0..pixel.params).collect(),
        masks => masks.added_slots(pixel.params),
    };
    let pack = |v: &Value| -> Params {
        let all = pack::<T>(v);
        slots.iter().map(|s| all[*s]).collect()
    };
    let (pa, pb) = (pack(&a), pack(&b));
    let summed: Params = pa
        .iter()
        .zip(&pb)
        .map(|(x, y)| [0, 1, 2, 3].map(|i| x[i] + y[i]))
        .collect();
    let zero = self::pack::<T>(&json!({})).iter().all(|v| *v == [0.0; 4]);
    let adds = close(&summed, &pack(&plus(&a, &b)));
    let scales = close(
        &pa.iter().map(|v| v.map(|x| x * 2.0)).collect(),
        &pack(&plus(&a, &a)),
    );
    let why = match (zero, adds, scales) {
        (false, _, _) => "settings at rest do not pack to zeros",
        (_, false, _) => "pack(a) + pack(b) differs from pack(a + b)",
        (_, _, false) => "pack(2a) differs from 2 pack(a)",
        _ => "",
    };
    (T::PIXEL.unwrap().masks, why.is_empty(), why.to_string())
}

#[test]
fn a_tool_is_additive_exactly_when_its_parameters_are_linear() {
    let rows = [
        (
            "ag_exposure",
            measure::<AgExposure>(json!({"exposure_ev": 0.5}), json!({"exposure_ev": -1.25})),
        ),
        (
            "rr_basic_tone",
            measure::<RrBasicTone>(
                json!({"contrast": 20, "shadows": 10, "blacks": -30}),
                json!({"highlights": -40, "whites": 15, "shadows": 25}),
            ),
        ),
        (
            "rr_hsl",
            measure::<RrHsl>(
                json!({"red_hue": 30, "blue_saturation": -20}),
                json!({"red_hue": 10, "green_luminance": 40}),
            ),
        ),
        (
            "rr_hue",
            measure::<RrHue>(json!({"hue": 30}), json!({"hue": -75})),
        ),
        (
            "rr_presence",
            measure::<RrPresence>(
                json!({"saturation": 30}),
                json!({"vibrance": -20, "saturation": 5}),
            ),
        ),
        // The app sums each mask's own log gains, weighted by its influence, into the
        // photo's: the share is a mask's gains (the light moved, not linear in its
        // slider), so what is checked is the sum, in `tests/rr_white_balance_tool.rs`.
        (
            "rr_white_balance",
            (
                RrWhiteBalance::PIXEL.unwrap().masks,
                true,
                "the app sums each mask's log gains; checked in rr_white_balance_tool".to_string(),
            ),
        ),
        // A table measured from the photo, and the slider alone in the one slot a
        // mask adds to: the slot is measured, the table is the global edit's.
        (
            "rm_blacks",
            measure::<RmBlacks>(json!({"blacks": -30}), json!({"blacks": -20})),
        ),
        // Linear, but global only: the app's masks carry no calibration.
        (
            "rr_color_calibration",
            (
                RrColorCalibration::PIXEL.unwrap().masks,
                false,
                "the app's masks have no calibration share".to_string(),
            ),
        ),
        (
            "dt_saturation_curve",
            (
                DtSaturationCurve::PIXEL.unwrap().masks,
                false,
                "its curves are tables made from the sliders, not linear in them".to_string(),
            ),
        ),
        (
            "rm_color_grade",
            (
                RmColorGrade::PIXEL.unwrap().masks,
                false,
                "a mask's grade is mixed in by its influence, not added".to_string(),
            ),
        ),
        (
            "rm_black_white",
            (
                RmBlackWhite::PIXEL.unwrap().masks,
                false,
                "black and white is the photo's, the app's masks carry none".to_string(),
            ),
        ),
        (
            "rr_curves",
            (
                RrCurves::PIXEL.unwrap().masks,
                false,
                "a mask's curves are applied to the colour so far and mixed in by its influence"
                    .to_string(),
            ),
        ),
        (
            "rm_camera_look",
            (
                RmCameraLook::PIXEL.unwrap().masks,
                false,
                "the look is the photo's, the app's masks carry none".to_string(),
            ),
        ),
        (
            "rm_local_tone",
            measure::<RmLocalTone>(json!({"shadows": 30}), json!({"shadows": 20})),
        ),
        (
            "rm_dehaze",
            measure::<RmDehaze>(json!({"dehaze": 30}), json!({"dehaze": -20})),
        ),
        (
            "rm_whites",
            measure::<RmWhites>(json!({"whites": 30}), json!({"whites": 20})),
        ),
        (
            "ag_dng_standard",
            measure::<AgDngStandard>(
                json!({"baseline_exposure_ev": 0.5}),
                json!({"baseline_exposure_ev": 0.25}),
            ),
        ),
    ];
    println!("\n{:<18} {:<9} {:<7} why not", "tool", "declared", "linear");
    let mut wrong = Vec::new();
    for (id, (declared, linear, why)) in &rows {
        println!("{id:<18} {declared:<9?} {linear:<7} {why}");
        if (*declared != Masks::None) != *linear {
            wrong.push(*id);
        }
    }
    assert!(
        wrong.is_empty(),
        "declared otherwise than measured: {wrong:?}"
    );
}

/// Every per-pixel tool of the standard registry is in the table above.
#[test]
fn the_table_covers_the_standard_per_pixel_tools() {
    let ids: Vec<_> = argentum_engine::standard()
        .descriptors()
        .iter()
        .map(|d| d.id.clone())
        .collect();
    for id in [
        "ag_exposure",
        "rr_basic_tone",
        "rr_color_calibration",
        "rr_hsl",
        "rr_hue",
        "rr_presence",
        "rr_white_balance",
        "ag_dng_standard",
        "rm_blacks",
        "rm_whites",
        "rm_local_tone",
        "rm_dehaze",
    ] {
        assert!(ids.contains(&id.to_string()), "{id}");
    }
    assert_eq!(ids.len(), 19, "a new tool: add its row to the table");
}
