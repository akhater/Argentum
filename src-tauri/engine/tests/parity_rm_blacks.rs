//! `rm_blacks` against the app's shader: `Blacks::at`, the CPU twin, and `rm_blacks`
//! in the app's modules.wgsl, reading the twin's own `gpu_data` where the app puts it
//! in `ag_local_tone`, on the same picture.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile under
//! 0.5, shown through the sRGB curve, at Blacks −12.5 to −100 and between the rows,
//! with the gains of the blacks rule and of the white roll rule.

mod common;

use argentum_engine::colour::{PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, delta_e2000, lab, mul};
use argentum_engine::rm_blacks::{Blacks, Keys};
use argentum_engine::rm_haze::layout as haze;
use argentum_engine::rm_local_tone::layout as tone;
use argentum_engine::rm_whites::{DefaultWhite, Measures, luminance};
use argentum_engine::{Pipeline, Registry, Rgb, Size};
use common::app_shader::{AppShader, Job};

/// The app's Blacks on element `i` at Blacks `ag_test_params[0].x` (−1 to 0).
const APP_BLACKS: &str = r#"
    return vec4<f32>(rm_blacks(v.xyz, ag_test_params[0].x), 0.0);
"#;

/// Blacks over 100: on the rows, and between them.
const SETTINGS: [f32; 6] = [-0.125, -0.25, -0.4, -0.5, -0.77, -1.0];

/// The data the shader reads: the local tone's and the haze's room left empty, then
/// the gains.
fn gpu_data(blacks: &Blacks) -> Vec<f32> {
    let mut v = vec![0f32; tone::LEN + haze::LEN];
    v.extend(blacks.gpu_data());
    v
}

/// The keys of `rgb` (linear sRGB) at Exposure 0, in linear ProPhoto.
fn keys_of(rgb: &Rgb) -> Keys {
    let scene: Vec<[f32; 3]> = rgb
        .pixels
        .iter()
        .map(|p| mul(SRGB_TO_PROPHOTO, *p))
        .collect();
    Keys::of(&scene)
}

/// The Whites measures of `rgb` (linear sRGB) at Exposure 0, for a sensor white of 2.
fn measures_of(rgb: &Rgb) -> Measures {
    let scene: Vec<[f32; 3]> = rgb
        .pixels
        .iter()
        .map(|p| mul(SRGB_TO_PROPHOTO, *p))
        .collect();
    let lum: Vec<f32> = scene.iter().map(|p| luminance(*p)).collect();
    Measures::of(&scene, &lum, rgb.width, rgb.height, 1.0)
}

/// Mean and 99th percentile ΔE00 between the twin and the shader, and the mean the
/// setting makes, so a twin and a shader that both did nothing cannot pass.
/// `rolled` for gains laid out through Camera Raw's default white curve, which the
/// shader reads above 1 too (its `ag_local_tone.blacks` at 2).
fn compare(
    rgb: &Rgb,
    blacks: &Blacks,
    shader: &AppShader,
    s: f32,
    rolled: bool,
) -> (f64, f64, f64) {
    let inputs = common::elements(rgb);
    let data = gpu_data(blacks);
    let flag: &[&str] = &["global", "ag_local_tone", "blacks"];
    let adjustments = [(flag, (1u32 + u32::from(rolled)).to_le_bytes().to_vec())];
    let theirs = shader.run(&Job {
        inputs: &inputs,
        params: &[[s, 0.0, 0.0, 0.0]],
        adjustments: &adjustments,
        input_size: (rgb.width as u32, rgb.height as u32),
        local_tone: &data,
        ..Default::default()
    });
    let mut errors = Vec::with_capacity(rgb.pixels.len());
    let mut effect = 0f64;
    for (p, g) in rgb.pixels.iter().zip(&theirs) {
        let ours = mul(PROPHOTO_TO_SRGB, blacks.at(mul(SRGB_TO_PROPHOTO, *p), s));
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

/// Deep shadows to highlights, in colour, with a few values over 1.
fn scene(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let level = (2f32).powf(-12.0 + 13.0 * x);
            let tint = [1.0 + 0.4 * y, 1.0, 1.0 - 0.5 * y];
            common::half_exact(tint.map(|t| level * t))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

#[test]
fn blacks_is_the_apps_on_a_picture() {
    let Some(gpu) = common::gpu("blacks_is_the_apps_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_BLACKS);
    let rgb = scene(400, 60);
    for exposure in [0.0, 1.5] {
        let keys = keys_of(&rgb);
        let white = DefaultWhite::new(measures_of(&rgb), exposure, 0.3);
        for (rolled, blacks) in [
            (false, Blacks::new(keys, exposure)),
            (true, Blacks::rolled(keys, exposure, 0.3, &white)),
        ] {
            for s in SETTINGS {
                let (mean, p99, effect) = compare(&rgb, &blacks, &shader, s, rolled);
                eprintln!(
                    "  exposure {exposure} rolled {rolled} Blacks {s}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})"
                );
                assert!(
                    mean < 0.1 && p99 < 0.5,
                    "exposure {exposure} {rolled} Blacks {s}"
                );
                assert!(
                    effect > 0.3,
                    "exposure {exposure} {rolled} Blacks {s}: no effect"
                );
            }
        }
    }
}

/// The five sheet RAWs, at preview size: `AG_RAWS`.
#[test]
fn blacks_is_the_apps_on_real_photos() {
    let raws = common::raws("blacks_is_the_apps_on_real_photos");
    if raws.is_empty() {
        return;
    }
    let Some(gpu) = common::gpu("blacks_is_the_apps_on_real_photos") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_BLACKS);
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
        let blacks = Blacks::new(keys_of(&rgb), 0.0);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for s in SETTINGS {
            let (mean, p99, effect) = compare(&rgb, &blacks, &shader, s, false);
            eprintln!("  {name} {s}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})");
            assert!(mean < 0.1 && p99 < 0.5, "{name} {s}");
        }
    }
}
