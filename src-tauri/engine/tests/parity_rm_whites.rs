//! `rm_whites` against the app's shader: `Whites::at`, the CPU twin, and `rm_whites`
//! in the app's modules.wgsl, reading the twin's own `gpu_data` where the app puts it
//! in `ag_local_tone`, on the same picture.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile under
//! 0.5, shown through the sRGB curve, at Whites +12.5 to +100 and between the rows.

mod common;

use argentum_engine::colour::{PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, delta_e2000, lab, mul};
use argentum_engine::rm_blacks::layout as blacks;
use argentum_engine::rm_haze::layout as haze;
use argentum_engine::rm_local_tone::layout as tone;
use argentum_engine::rm_whites::{Measures, Whites, luminance};
use argentum_engine::{Pipeline, Registry, Rgb, Size};
use common::app_shader::{AppShader, Job};

/// The app's Whites on element `i` at Whites `ag_test_params[0].x` (0 to 1).
const APP_WHITES: &str = r#"
    return vec4<f32>(rm_whites(v.xyz, ag_test_params[0].x), 0.0);
"#;

/// Whites over 100: on the rows, and between them.
const SETTINGS: [f32; 6] = [0.125, 0.25, 0.4, 0.5, 0.77, 1.0];

/// The data the shader reads: the local tone's, the haze's and the Blacks' room
/// left empty, then the white and the shares.
fn gpu_data(whites: &Whites) -> Vec<f32> {
    let mut v = vec![0f32; tone::LEN + haze::LEN + blacks::LEN];
    v.extend(whites.gpu_data());
    v
}

/// The measures of `rgb` (linear sRGB) at Exposure 0, in linear ProPhoto, for a
/// sensor white of `sensor` (log2).
fn measures_of(rgb: &Rgb, sensor: f32) -> Measures {
    let scene: Vec<[f32; 3]> = rgb
        .pixels
        .iter()
        .map(|p| mul(SRGB_TO_PROPHOTO, *p))
        .collect();
    let lum: Vec<f32> = scene.iter().map(|p| luminance(*p)).collect();
    Measures::of(&scene, &lum, rgb.width, rgb.height, sensor)
}

/// Mean and 99th percentile ΔE00 between the twin and the shader, and the mean the
/// setting makes, so a twin and a shader that both did nothing cannot pass.
fn compare(rgb: &Rgb, whites: &Whites, shader: &AppShader, s: f32) -> (f64, f64, f64) {
    let inputs = common::elements(rgb);
    let data = gpu_data(whites);
    let theirs = shader.run(&Job {
        inputs: &inputs,
        params: &[[s, 0.0, 0.0, 0.0]],
        input_size: (rgb.width as u32, rgb.height as u32),
        local_tone: &data,
        ..Default::default()
    });
    let mut errors = Vec::with_capacity(rgb.pixels.len());
    let mut effect = 0f64;
    for (p, g) in rgb.pixels.iter().zip(&theirs) {
        let ours = mul(PROPHOTO_TO_SRGB, whites.at(mul(SRGB_TO_PROPHOTO, *p), s));
        let a = ours.map(|v| v.max(0.0));
        let b = [g[0].max(0.0), g[1].max(0.0), g[2].max(0.0)];
        errors.push(delta_e2000(lab(a), lab(b)));
        effect += delta_e2000(lab(p.map(|v| v.max(0.0))), lab(a));
    }
    errors.sort_by(f64::total_cmp);
    (
        errors.iter().sum::<f64>() / errors.len() as f64,
        errors[(errors.len() - 1) * 99 / 100],
        effect / errors.len() as f64,
    )
}

/// Deep shadows to highlights, in colour, with values up to twice the sensor's white.
fn scene(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let level = (2f32).powf(-12.0 + 14.0 * x);
            let tint = [1.0 + 0.4 * y, 1.0, 1.0 - 0.5 * y];
            common::half_exact(tint.map(|t| level * t))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

#[test]
fn whites_is_the_apps_on_a_picture() {
    let Some(gpu) = common::gpu("whites_is_the_apps_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_WHITES);
    let rgb = scene(400, 60);
    for exposure in [0.0, 1.5] {
        let whites = Whites::new(measures_of(&rgb, 1.0), exposure, 0.3, 0.9);
        for s in SETTINGS {
            let (mean, p99, effect) = compare(&rgb, &whites, &shader, s);
            eprintln!(
                "  exposure {exposure} Whites {s}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})"
            );
            assert!(mean < 0.1 && p99 < 0.5, "exposure {exposure} Whites {s}");
            assert!(effect > 0.1, "exposure {exposure} Whites {s}: no effect");
        }
    }
}

/// The five sheet RAWs, at preview size: `AG_RAWS`.
#[test]
fn whites_is_the_apps_on_real_photos() {
    let raws = common::raws("whites_is_the_apps_on_real_photos");
    if raws.is_empty() {
        return;
    }
    let Some(gpu) = common::gpu("whites_is_the_apps_on_real_photos") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_WHITES);
    for path in raws {
        let source = common::open(&path);
        let mut develop = Pipeline::new(Registry::new()).unwrap();
        let image = develop.render(&source, Size::Fit(1600, 1600)).unwrap();
        let rgb = image.as_rgb().expect("a developed picture");
        let rgb = Rgb::new(
            rgb.width,
            rgb.height,
            rgb.pixels.iter().map(|p| common::half_exact(*p)).collect(),
        );
        let whites = Whites::new(measures_of(&rgb, 1.0), 0.0, 0.0, 1.0);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for s in SETTINGS {
            let (mean, p99, effect) = compare(&rgb, &whites, &shader, s);
            eprintln!("  {name} {s}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})");
            assert!(mean < 0.1 && p99 < 0.5, "{name} {s}");
        }
    }
}
