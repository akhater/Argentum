//! `rm_camera_look`, the tool, against the app's look path (`rm_look_table` and
//! `rm_look_curve` of modules.wgsl, as `ag_dng_standard` calls them) on a
//! picture of every hue, saturation and value, at two sizes, for film looks:
//! the engine's pixel pass with the look as the tool's data, the app's shader
//! reading the same `Look::to_gpu` from `ag_camera_look`. The tool's own call has
//! no DNG Standard tone between the table and the curve, so the app's body leaves
//! it out too.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile
//! under 0.5 (the outputs read through the sRGB curve).

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::rm_film_looks;
use argentum_engine::tools::rm_camera_look::{MAX_FILM_LOOKS, RmCameraLook};
use argentum_engine::{GpuSlot, Pipeline, Registry, Rgb};
use common::app_shader::{AppShader, Job};

const APP_LOOK: &str = r#"
    let gains = vec3<f32>(
        ag_camera_look[AG_LOOK_GAINS_AT],
        ag_camera_look[AG_LOOK_GAINS_AT + 1u],
        ag_camera_look[AG_LOOK_GAINS_AT + 2u],
    );
    let pro = clamp((AG_SRGB_TO_PROPHOTO * v.xyz) * gains, vec3<f32>(0.0), vec3<f32>(1.0));
    let looked = rm_look_curve(clamp(rm_look_table(pro), vec3<f32>(0.0), vec3<f32>(1.0)));
    return vec4<f32>(AG_PROPHOTO_TO_SRGB * looked, 0.0);
"#;

/// A linear picture of every hue, saturation and value.
fn picture(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let hue = x * 6.0;
            let k = |n: f32| (((hue + n) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
            let sat = 0.05 + 0.95 * (1.0 - y);
            let value = 0.01 + 0.98 * (0.5 + 0.5 * (y * 9.0 + x * 5.0).sin()).powi(2);
            common::half_exact([k(0.0), k(4.0), k(2.0)].map(|c| ((1.0 - sat) + sat * c) * value))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

fn pipeline(gpu: Arc<argentum_engine::Gpu>, patch: serde_json::Value) -> Pipeline {
    let mut p = Pipeline::with_gpu(
        Arc::new(Registry::new().with::<RmCameraLook>()),
        GpuSlot::with(gpu),
    )
    .unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_camera_look": patch })).unwrap())
        .unwrap();
    p
}

/// The looks the parity runs: the first, the first with channel curves, a middle
/// one and the last, by place from 1.
fn tested() -> Vec<u32> {
    let all = rm_film_looks::looks();
    let channels = all
        .iter()
        .position(|l| l.look.channels.is_some())
        .expect("one look has channel curves") as u32
        + 1;
    vec![1, channels, all.len() as u32 / 2, all.len() as u32]
}

#[test]
fn the_tool_is_the_apps_look_on_a_picture() {
    let Some(gpu) = common::gpu("the_tool_is_the_apps_look_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu.clone(), APP_LOOK);
    let source = common::source(64, 48);
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        let inputs = common::elements(&rgb);
        for n in tested() {
            let look = &rm_film_looks::looks()[n as usize - 1].look;
            let theirs = shader.run(&Job {
                inputs: &inputs,
                camera_look: &look.to_gpu(),
                input_size: (w as u32, h as u32),
                ..Default::default()
            });
            let ours = pipeline(gpu.clone(), serde_json::json!({ "film_look": n }))
                .run_pixel_tools(&source, &rgb)
                .unwrap();
            let pos = |v: [f32; 3]| v.map(|c| c.max(0.0));
            let mut errors: Vec<f64> = ours
                .pixels
                .iter()
                .zip(&theirs)
                .map(|(a, g)| delta_e2000(lab(pos(*a)), lab(pos([g[0], g[1], g[2]]))))
                .collect();
            let effect = rgb
                .pixels
                .iter()
                .zip(&ours.pixels)
                .map(|(i, o)| delta_e2000(lab(pos(*i)), lab(pos(*o))))
                .sum::<f64>()
                / errors.len() as f64;
            errors.sort_by(f64::total_cmp);
            let mean = errors.iter().sum::<f64>() / errors.len() as f64;
            let p99 = errors[(errors.len() - 1) * 99 / 100];
            eprintln!("  {w}x{h} look {n}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})");
            assert!(mean < 0.1 && p99 < 0.5, "{w}x{h} look {n}");
            assert!(effect > 0.5, "{w}x{h} look {n}: no effect");
        }
    }
}

#[test]
fn a_look_is_sent_once_and_none_leaves_the_picture_alone() {
    let Some(gpu) = common::gpu("a_look_is_sent_once_and_none_leaves_the_picture_alone") else {
        return;
    };
    let (rgb, source) = (picture(200, 150), common::source(64, 48));
    let mut p = pipeline(gpu.clone(), serde_json::json!({ "film_look": 2 }));
    for _ in 0..5 {
        p.run_pixel_tools(&source, &rgb).unwrap();
    }
    assert_eq!(p.data_uploads(), 1);
    // Off, and a fitted look the host has not handed to this pass, change nothing
    // the tool is asked for: off is the identity.
    let off = pipeline(gpu, serde_json::json!({ "film_look": 0 }))
        .run_pixel_tools(&source, &rgb)
        .unwrap();
    assert_eq!(off.pixels, rgb.pixels);
}

#[test]
fn the_shipped_looks_fit_the_setting_and_the_data_is_the_declared_size() {
    use argentum_engine::Masks;
    assert!(rm_film_looks::looks().len() as u32 <= MAX_FILM_LOOKS);
    let pixel = <RmCameraLook as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(pixel.masks, Masks::None);
    assert_eq!(pixel.data, argentum_engine::rm_camera_look::GPU_LEN);
    assert!(
        rm_film_looks::looks()
            .iter()
            .all(|l| l.look.to_gpu().len() == pixel.data)
    );
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rm_camera_look").unwrap();
    assert_eq!((mine.slots.len(), mine.data.len()), (1, pixel.data));
    assert!(mine.additive.is_empty());
}
