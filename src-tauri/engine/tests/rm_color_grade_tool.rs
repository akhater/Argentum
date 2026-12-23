//! `rm_color_grade`, the tool, held to what it drew when the app's hand `rm_grade` was still
//! there to compare with (linear sRGB in and out, the photo's gains in slot 0): the tool's
//! output on a picture of every hue under five gradings is recorded as block means in
//! `tests/rm_color_grade.tsv`, and the tool must give them again. At the last commit with
//! both, the tool and the hand function agreed to a mean ΔE00 under 0.1 and a 99th percentile
//! under 0.5 on every case, at two sizes. After a change meant to move it, record again:
//! `AG_RECORD=1 cargo test --test rm_color_grade_tool`.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::rm_color_grade::{self, SAMPLES};
use argentum_engine::tools::rm_color_grade::RmColorGrade;
use argentum_engine::{GpuSlot, Pipeline, Registry, Rgb};

/// A linear picture of every hue, saturation and value.
fn picture(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let hue = x * 6.0;
            let k = |n: f32| (((hue + n) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
            let sat = 0.15 + 0.85 * (1.0 - y);
            let value = 0.03 + 0.97 * (0.5 + 0.5 * (y * 9.0 + x * 5.0).sin());
            common::half_exact([k(0.0), k(4.0), k(2.0)].map(|c| ((1.0 - sat) + sat * c) * value))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

/// The settings the grading tests run: a split tone, a global tint, luminance
/// moves, and every wheel at once with Blending and Balance away from rest.
fn gradings() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({ "shadows_hue": 38, "shadows_saturation": 25,
            "highlights_hue": 45, "highlights_saturation": 18 }),
        serde_json::json!({ "global_hue": 200, "global_saturation": 40 }),
        serde_json::json!({ "midtones_luminance": 50, "shadows_luminance": -30 }),
        serde_json::json!({ "highlights_hue": 20, "highlights_saturation": 60,
            "highlights_luminance": -40, "blending": 80, "balance": 50 }),
        serde_json::json!({
            "shadows_hue": 220, "shadows_saturation": 50, "shadows_luminance": 20,
            "midtones_hue": 120, "midtones_saturation": 30, "midtones_luminance": -20,
            "highlights_hue": 40, "highlights_saturation": 70, "highlights_luminance": 30,
            "global_hue": 300, "global_saturation": 20, "global_luminance": 10,
            "blending": 20, "balance": -60 }),
    ]
}

fn pipeline(gpu: Arc<argentum_engine::Gpu>, patch: serde_json::Value) -> Pipeline {
    let mut p = Pipeline::with_gpu(
        Arc::new(Registry::new().with::<RmColorGrade>()),
        GpuSlot::with(gpu),
    )
    .unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_color_grade": patch })).unwrap())
        .unwrap();
    p
}

fn settings(patch: &serde_json::Value) -> argentum_engine::tools::rm_color_grade::Settings {
    serde_json::from_value(patch.clone()).unwrap()
}

#[test]
fn the_tools_grading_is_the_recorded_one() {
    let Some(gpu) = common::gpu("the_tools_grading_is_the_recorded_one") else {
        return;
    };
    let source = common::source(64, 48);
    let (w, h) = (300, 200);
    let rgb = picture(w, h);
    let mut cases = Vec::new();
    for (n, patch) in gradings().into_iter().enumerate() {
        let ours = pipeline(gpu.clone(), patch)
            .run_pixel_tools(&source, &rgb)
            .unwrap();
        let linear = |v: [f32; 3]| v.map(|c| c.max(0.0));
        let effect = rgb
            .pixels
            .iter()
            .zip(&ours.pixels)
            .map(|(i, o)| delta_e2000(lab(linear(*i)), lab(linear(*o))))
            .sum::<f64>()
            / ours.pixels.len() as f64;
        assert!(effect > 0.1, "grading {n}: no effect");
        cases.push((format!("grading {n}"), common::grid_of(&ours.pixels, w, h)));
    }
    common::held("rm_color_grade.tsv", &cases);
}

#[test]
fn a_grading_that_changes_nothing_gives_the_pass_nothing() {
    let rest = <RmColorGrade as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(rest.params, SAMPLES);
    assert_eq!(rest.data, 0);
    // Blending and Balance alone grade nothing.
    let none = settings(&serde_json::json!({ "blending": 10, "balance": 40 }));
    assert!(rm_color_grade::gains(&none.grading()).is_none());
    // A hue without a saturation or luminance neither.
    let hue = settings(&serde_json::json!({ "shadows_hue": 100 }));
    assert!(rm_color_grade::gains(&hue.grading()).is_none());
}

#[test]
fn masks_are_declared_as_none_and_the_gains_sit_in_sixty_four_slots() {
    use argentum_engine::Masks;
    let pixel = <RmColorGrade as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(pixel.masks, Masks::None);
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rm_color_grade").unwrap();
    assert_eq!(mine.slots.len(), 64);
    assert!(mine.additive.is_empty());
}
