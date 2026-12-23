//! `rr_presence` through its pixel pass on a picture of every colour, held to what it drew when the
//! app's `apply_creative_color` (`shaders/shader.wgsl`) was still there to compare with (2 parts
//! in 10^5 of the value, or 10^-6 absolute near zero): the output of each case is recorded as block
//! means in `tests/rr_presence.tsv` (`common::held`); record again with `AG_RECORD=1 cargo test
//! --test parity_presence`.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::rr_presence::RrPresence;

#[test]
fn vibrance_and_saturation_are_the_recorded_ones() {
    let Some(gpu) = common::gpu("vibrance_and_saturation_are_the_recorded_ones") else {
        return;
    };
    let rgb = common::colours();
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let mut held = Vec::new();
    for (vibrance, saturation) in [
        (60.0, 0.0),
        (-70.0, 0.0),
        (0.0, 45.0),
        (0.0, -100.0),
        (35.0, -20.0),
        (100.0, 100.0),
    ] {
        let ours = common::only::<RrPresence>(
            gpu.clone(),
            serde_json::json!({ "vibrance": vibrance, "saturation": saturation }),
        )
        .run_pixel_tools(&source, &rgb)
        .unwrap();
        held.push((
            format!("vibrance {vibrance} saturation {saturation}"),
            common::grid_of(&ours.pixels, rgb.width, rgb.height),
        ));
    }
    common::held("rr_presence.tsv", &held);
}
