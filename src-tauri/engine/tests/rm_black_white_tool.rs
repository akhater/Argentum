//! `rm_black_white`, the tool (linear sRGB in, the grey out), on a picture of every hue, saturation
//! and value, at two sizes: the engine's pixel pass with the grid as the tool's data, held to what
//! it drew when the app's `rm_gray` was still there to compare with (ΔE00 mean under 0.1, 99th
//! percentile under 0.5). The output of each case is recorded as block means in
//! `tests/rm_black_white.tsv` (`common::held`); record again with `AG_RECORD=1`.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::rm_black_white::{BANDS, CELLS};
use argentum_engine::tools::rm_black_white::RmBlackWhite;
use argentum_engine::{GpuSlot, Pipeline, Registry, Rgb};
/// A linear picture of every hue, saturation and value.
fn picture(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let hue = x * 6.0;
            let k = |n: f32| (((hue + n) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
            let sat = 0.1 + 0.9 * (1.0 - y);
            let value = 0.005 + 0.95 * (0.5 + 0.5 * (y * 9.0 + x * 5.0).sin()).powi(2);
            common::half_exact([k(0.0), k(4.0), k(2.0)].map(|c| ((1.0 - sat) + sat * c) * value))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

/// The bands, as the edit names them, with the settings' mixes.
const MIXES: [[f32; BANDS]; 4] = [
    [0.0; BANDS],
    [40.0, 0.0, -30.0, 0.0, 0.0, 60.0, 0.0, 0.0],
    [-100.0, 100.0, -100.0, 100.0, -100.0, 100.0, -100.0, 100.0],
    [25.0, -50.0, 75.0, -10.0, 30.0, -60.0, 90.0, -20.0],
];

const NAMES: [&str; BANDS] = [
    "reds", "oranges", "yellows", "greens", "aquas", "blues", "purples", "magentas",
];

fn patch(mix: [f32; BANDS]) -> serde_json::Value {
    let mut p = serde_json::json!({ "enabled": true });
    for (name, v) in NAMES.iter().zip(mix) {
        p[*name] = serde_json::json!(v);
    }
    p
}

fn pipeline(gpu: Arc<argentum_engine::Gpu>, patch: serde_json::Value) -> Pipeline {
    let mut p = Pipeline::with_gpu(
        Arc::new(Registry::new().with::<RmBlackWhite>()),
        GpuSlot::with(gpu),
    )
    .unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_black_white": patch })).unwrap())
        .unwrap();
    p
}

#[test]
fn the_tools_gray_is_the_recorded_one_on_a_picture() {
    let Some(gpu) = common::gpu("the_tools_gray_is_the_recorded_one_on_a_picture") else {
        return;
    };
    let mut held = Vec::new();
    let source = common::source(64, 48);
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        for (n, mix) in MIXES.into_iter().enumerate() {
            let ours = pipeline(gpu.clone(), patch(mix))
                .run_pixel_tools(&source, &rgb)
                .unwrap();
            let pos = |v: [f32; 3]| v.map(|c| c.max(0.0));
            let effect = rgb
                .pixels
                .iter()
                .zip(&ours.pixels)
                .map(|(i, o)| delta_e2000(lab(pos(*i)), lab(pos(*o))))
                .sum::<f64>()
                / ours.pixels.len() as f64;
            assert!(effect > 1.0, "{w}x{h} mix {n}: no effect");
            held.push((
                format!("{w}x{h} mix {n}"),
                common::grid_of(
                    &ours.pixels.iter().map(|p| pos(*p)).collect::<Vec<_>>(),
                    w,
                    h,
                ),
            ));
        }
    }
    common::held("rm_black_white.tsv", &held);
}

#[test]
fn the_grid_is_made_once_and_sent_once_and_a_colour_photo_gets_nothing() {
    let Some(gpu) = common::gpu("the_grid_is_made_once_and_sent_once") else {
        return;
    };
    let (rgb, source) = (picture(200, 150), common::source(64, 48));
    let mut p = pipeline(gpu, patch(MIXES[1]));
    p.run_pixel_tools(&source, &rgb).unwrap();
    // The same mix again: the grid is the same one, sent once.
    for _ in 0..5 {
        p.run_pixel_tools(&source, &rgb).unwrap();
    }
    assert_eq!(p.data_uploads(), 1);
    // The photo back in colour: the pass is the identity.
    p.apply(
        &serde_json::from_value(serde_json::json!({ "rm_black_white": { "enabled": false } }))
            .unwrap(),
    )
    .unwrap();
    let out = p.run_pixel_tools(&source, &rgb).unwrap();
    assert_eq!(out.pixels, rgb.pixels);
}

#[test]
fn masks_are_none_and_the_grid_is_the_declared_data() {
    use argentum_engine::Masks;
    let pixel = <RmBlackWhite as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(pixel.masks, Masks::None);
    assert_eq!(pixel.data, CELLS);
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rm_black_white").unwrap();
    assert_eq!(mine.data.len(), CELLS);
    assert!(mine.additive.is_empty());
}
