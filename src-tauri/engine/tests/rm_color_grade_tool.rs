//! `rm_color_grade`, the tool, against the app's `rm_grade` as `ag_stage_grade`
//! calls it (linear sRGB in and out, the photo's gains in slot 0) on a
//! picture of every hue, at two sizes: the engine's pixel pass with the gains
//! as the tool's parameters, the app's shader reading the same gains from
//! `ag_grade_curves`.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile
//! under 0.5 (the outputs read through the sRGB curve).

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::rm_color_grade::{self, SAMPLES};
use argentum_engine::tools::rm_color_grade::RmColorGrade;
use argentum_engine::{GpuSlot, Pipeline, Registry, Rgb};
use common::app_shader::{AppShader, Job};

const APP_GRADE: &str = r#"
    return vec4<f32>(rm_grade(v.xyz, 0u), 0.0);
"#;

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
fn the_tool_is_the_apps_grade_on_a_picture() {
    let Some(gpu) = common::gpu("the_tool_is_the_apps_grade_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu.clone(), APP_GRADE);
    let source = common::source(64, 48);
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        let inputs = common::elements(&rgb);
        for (n, patch) in gradings().into_iter().enumerate() {
            let gains = rm_color_grade::gains(&settings(&patch).grading()).unwrap();
            let theirs = shader.run(&Job {
                inputs: &inputs,
                grade_curves: gains.as_flattened(),
                input_size: (w as u32, h as u32),
                ..Default::default()
            });
            let ours = pipeline(gpu.clone(), patch)
                .run_pixel_tools(&source, &rgb)
                .unwrap();
            let linear = |v: [f32; 3]| v.map(|c| c.max(0.0));
            let mut errors: Vec<f64> = ours
                .pixels
                .iter()
                .zip(&theirs)
                .map(|(a, g)| delta_e2000(lab(linear(*a)), lab(linear([g[0], g[1], g[2]]))))
                .collect();
            let effect = rgb
                .pixels
                .iter()
                .zip(&ours.pixels)
                .map(|(i, o)| delta_e2000(lab(linear(*i)), lab(linear(*o))))
                .sum::<f64>()
                / errors.len() as f64;
            errors.sort_by(f64::total_cmp);
            let mean = errors.iter().sum::<f64>() / errors.len() as f64;
            let p99 = errors[(errors.len() - 1) * 99 / 100];
            eprintln!(
                "  {w}x{h} grading {n}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})"
            );
            assert!(mean < 0.1 && p99 < 0.5, "{w}x{h} grading {n}");
            assert!(effect > 0.1, "{w}x{h} grading {n}: no effect");
        }
    }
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
