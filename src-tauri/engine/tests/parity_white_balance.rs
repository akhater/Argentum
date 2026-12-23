//! `rr_white_balance` against the app's white balance.
//!
//! The app's side is its own files: `white_balance.rs` and
//! `raw_processing.rs`, compiled unchanged by the reference crate.
//!
//! - The as-shot light, read from the same RAW: identical, every bit.
//! - Kelvin and tint to cone gains, and the RGB-to-LMS matrix: identical.
//! - The pixels, held to what they were when the app's `apply_white_balance` shader function was
//!   still there to compare with (2 parts in 10^6 of the pixel's largest channel): the engine's
//!   output is recorded as block means in `tests/rr_white_balance.tsv` (`common::held`); record
//!   again with `AG_RECORD=1 cargo test --test parity_white_balance`.

mod common;

use argentum_engine::tools::rr_white_balance::{self, RrWhiteBalance, WhiteBalance};
use argentum_engine::{Context, GpuSlot, Source, Tool};
use argentum_engine_reference::raw_processing as app_raw;
use argentum_engine_reference::white_balance as app;

fn theirs(wb: WhiteBalance) -> app::WhiteBalance {
    app::WhiteBalance {
        temperature: wb.temperature,
        tint: wb.tint,
    }
}

#[test]
fn the_as_shot_light_is_the_apps() {
    eprintln!();
    for path in common::raws("the_as_shot_light_is_the_apps") {
        let bytes = std::fs::read(&path).unwrap();
        let source = Source::decode(&bytes).unwrap();
        // Since RapidRAW 1.6.6 the app reads its light along with the photo's
        // exposure facts, and puts in D65 itself where there is no reading:
        // what compares is the light each one starts from.
        let shot = rr_white_balance::as_shot(&source.raw).unwrap_or_else(WhiteBalance::reference);
        let app = app_raw::read_as_shot(&bytes)
            .map_or_else(app::WhiteBalance::reference, |a| a.white_balance);
        let name = path.file_name().unwrap().to_string_lossy();
        eprintln!("  {name:<52} ours {shot:?}, the app's {app:?}");
        assert_eq!(
            (shot.temperature.to_bits(), shot.tint.to_bits()),
            (app.temperature.to_bits(), app.tint.to_bits()),
            "{name}"
        );
        // And it is where a photo starts.
        let edit = argentum_engine::standard().defaults_for(&source).unwrap();
        let start = &edit.tools["rr_white_balance"].settings;
        assert_eq!(
            start["temperature_k"].as_f64(),
            Some(shot.temperature.clamp(2000.0, 50000.0))
        );
    }
    // A sensor with no colour matrix has no reading: D65, as in the app.
    assert_eq!(rr_white_balance::as_shot(&common::scene(64, 48)), None);
}

#[test]
fn kelvin_and_tint_to_cone_gains_are_the_apps() {
    let lights = [
        (2000.0, -150.0),
        (2856.0, 0.0),
        (3200.0, 12.5),
        (4150.0, -30.0),
        (5003.0, 10.0),
        (6504.0, 0.0),
        (7500.0, 40.0),
        (12000.0, -80.0),
        (50000.0, 150.0),
    ];
    for &(t1, n1) in &lights {
        for &(t2, n2) in &lights {
            let (a, b) = (
                WhiteBalance {
                    temperature: t1,
                    tint: n1,
                },
                WhiteBalance {
                    temperature: t2,
                    tint: n2,
                },
            );
            let ours = rr_white_balance::adaptation_log_gains(a, b);
            let app = app::adaptation_log_gains(theirs(a), theirs(b));
            assert_eq!(
                ours.map(f32::to_bits),
                app.map(f32::to_bits),
                "{a:?} -> {b:?}"
            );
        }
        let (x, y) = WhiteBalance {
            temperature: t1,
            tint: n1,
        }
        .to_xy();
        let app_back = app::WhiteBalance::from_xy(x, y);
        let ours_back = WhiteBalance::from_xy(x, y);
        assert_eq!(
            (ours_back.temperature.to_bits(), ours_back.tint.to_bits()),
            (app_back.temperature.to_bits(), app_back.tint.to_bits())
        );
    }
    assert_eq!(
        rr_white_balance::rgb_to_lms()
            .to_cols_array()
            .map(f32::to_bits),
        app::rgb_to_lms().to_cols_array().map(f32::to_bits)
    );
}

#[test]
fn the_pixels_are_the_recorded_ones() {
    let Some(gpu) = common::gpu("the_pixels_are_the_recorded_ones") else {
        return;
    };
    let rgb = common::colours();
    // A sensor with no colour matrix: the light it was shot in reads as D65.
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let mut cases = Vec::new();
    for (t, tint) in [
        (2400.0, 0.0),
        (3800.0, 21.0),
        (5200.0, -40.0),
        (9000.0, 10.0),
        (30000.0, -120.0),
    ] {
        let ours = common::only::<RrWhiteBalance>(
            gpu.clone(),
            serde_json::json!({ "temperature_k": t, "tint": tint }),
        )
        .run_pixel_tools(&source, &rgb)
        .unwrap();
        cases.push((
            format!("{t} K tint {tint}"),
            common::grid_of(&ours.pixels, rgb.width, rgb.height),
        ));
    }
    common::held("rr_white_balance.tsv", &cases);
}

#[test]
fn the_cameras_own_light_changes_nothing() {
    let Some(path) = common::raw("the_cameras_own_light_changes_nothing") else {
        return;
    };
    let source = common::open(&path);
    let wb = RrWhiteBalance::default();
    let settings = wb.defaults_for(&source);
    let slot = GpuSlot::new();
    let cx = Context::new::<RrWhiteBalance>(&source, 0, &slot);
    assert!(wb.pixel_params(&settings, &cx).is_none());
}
