//! `rr_basic_tone` on a picture, held to what it drew when the app's own tone sliders (the hand
//! `apply_tonal_adjustments` and `apply_highlights_adjustment`, with the guided filter's passes
//! restated beside them) were still there to compare with: the tool's output for each case is
//! recorded as block means in `tests/rr_basic_tone.tsv` (`common::held`), and the tool must give
//! them again. At the last commit with both, the two agreed to 2 parts in 10^5 of the pixel's
//! largest channel, or 10^-6 absolute. After a change meant to move the render, record again:
//! `AG_RECORD=1 cargo test --test parity_basic_tone`.

mod common;

use argentum_engine::tools::rr_basic_tone::RrBasicTone;
use argentum_engine::{Rgb, Source};

/// Contrast, highlights, shadows, whites, blacks, as the app's sliders.
const SLIDERS: [[f32; 5]; 9] = [
    [40.0, 0.0, 0.0, 0.0, 0.0],
    [-60.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, -80.0, 0.0, 0.0, 0.0],
    [0.0, 70.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 90.0, 0.0, 0.0],
    [0.0, 0.0, -50.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 60.0, -40.0],
    [0.0, 0.0, 0.0, -70.0, 55.0],
    [25.0, -45.0, 35.0, 20.0, -15.0],
];

#[test]
fn the_sliders_are_the_recorded_ones_on_a_picture() {
    let Some(gpu) = common::gpu("the_sliders_are_the_recorded_ones_on_a_picture") else {
        return;
    };
    let source = Source::new(0, common::bayer(16, 16, |_, _| 0));
    let mut cases = Vec::new();
    // Below 1080 on the short side, and above it, where the filter works on a smaller copy.
    for (w, h) in [(640, 400), (1500, 1200)] {
        let rgb = scene(w, h);
        for sliders in SLIDERS {
            let ours = common::only::<RrBasicTone>(
                gpu.clone(),
                serde_json::json!({
                    "contrast": sliders[0],
                    "highlights": sliders[1],
                    "shadows": sliders[2],
                    "whites": sliders[3],
                    "blacks": sliders[4],
                }),
            )
            .run_pixel_tools(&source, &rgb)
            .unwrap();
            cases.push((
                format!("{w}x{h} {sliders:?}"),
                common::grid_of(&ours.pixels, w, h),
            ));
        }
    }
    common::held("rr_basic_tone.tsv", &cases);
}

/// A picture with light, shade, edges and texture, its values ones a half
/// float holds exactly, as the app's input texture does.
fn scene(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let mut v = 0.02 + 0.5 * x * x + 0.1 * y;
            if ((x * 9.0) as i32 + (y * 7.0) as i32) % 2 == 0 {
                v *= 2.5;
            }
            v *= 1.0 + 0.15 * ((i * 7919 % 1013) as f32 / 1013.0 - 0.5);
            let c = [v * 1.1, v, v * 0.8 + 0.05 * y];
            c.map(|v| half::f16::from_f32(v).to_f32())
        })
        .collect();
    Rgb::new(w, h, pixels)
}
