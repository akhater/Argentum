//! `rr_hue` through its pixel pass on a picture of every colour, held to what it drew when the
//! app's `apply_hue_shift` (`shaders/shader.wgsl`) was still there to compare with (2 parts in
//! 10^5 of the value, or 10^-6 absolute near zero): the output of each case is recorded as block
//! means in `tests/rr_hue.tsv` (`common::held`); record again with `AG_RECORD=1 cargo test --test
//! parity_hue`. At rest the result is the input, exactly.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::rr_hue::RrHue;

#[test]
fn hue_is_the_recorded_one() {
    let Some(gpu) = common::gpu("hue_is_the_recorded_one") else {
        return;
    };
    let rgb = common::colours();
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let mut held = Vec::new();
    // The slider's ends, a few in between, and one that wraps the wheel.
    for hue in [-180.0, -120.0, -45.0, -1.0, 1.0, 30.0, 90.0, 179.0, 180.0] {
        let ours = common::only::<RrHue>(gpu.clone(), serde_json::json!({ "hue": hue }))
            .run_pixel_tools(&source, &rgb)
            .unwrap();
        held.push((
            format!("hue {hue}"),
            common::grid_of(&ours.pixels, rgb.width, rgb.height),
        ));
    }
    common::held("rr_hue.tsv", &held);
}

#[test]
fn at_rest_it_changes_nothing() {
    let Some(gpu) = common::gpu("at_rest_it_changes_nothing") else {
        return;
    };
    let rgb = common::colours();
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let ours = common::only::<RrHue>(gpu, serde_json::json!({ "hue": 0.0 }))
        .run_pixel_tools(&source, &rgb)
        .unwrap();
    assert_eq!(ours.pixels, rgb.pixels);
}
