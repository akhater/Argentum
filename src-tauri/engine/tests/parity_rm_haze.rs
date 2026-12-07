//! `rm_haze` against the app's shader: `Dehazing::at`, the CPU twin, and `rm_dehaze`
//! in the app's modules.wgsl, reading the twin's own `gpu_data` where the app puts
//! it in `ag_local_tone`, on the same picture.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile under
//! 0.5, shown through the sRGB curve. On the five sheet RAWs (`AG_RAWS`) at preview
//! size, at Dehaze ±25, ±50 and ±100, it prints the numbers.

mod common;

use argentum_engine::colour::{PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, delta_e2000, lab, mul};
use argentum_engine::rm_haze::{Dehazing, Haze};
use argentum_engine::rm_local_tone::{LocalTone, layout};
use argentum_engine::{Pipeline, Registry, Rgb, Size};
use common::app_shader::{AppShader, Job};

/// The app's Dehaze on element `i` of a picture `ag_test_params[0].zw` big, at
/// Dehaze `ag_test_params[0].x` (−1 to 1), the airlight times `.y`.
const APP_DEHAZE: &str = r#"
    let p = ag_test_params[0];
    let width = u32(p.z);
    let coord = vec2<f32>(f32(i % width), f32(i / width));
    return vec4<f32>(rm_dehaze(v.xyz, coord, p.zw, p.x, p.y), 0.0);
"#;

/// Dehaze over 100 and the gain since the haze was measured (Exposure, local tone).
const SETTINGS: [(f32, f32); 8] = [
    (0.25, 1.0),
    (0.5, 1.0),
    (1.0, 1.0),
    (-0.25, 1.0),
    (-0.5, 1.0),
    (-1.0, 1.0),
    (0.6, 2.0),
    (-0.6, 0.5),
];

struct Parity {
    mean: f64,
    p99: f64,
    /// The mean ΔE00 the setting makes, so a twin and a shader that both did
    /// nothing cannot pass.
    effect: f64,
}

/// The haze of `rgb` (linear sRGB) as the app measures it: a copy of 512 px on the
/// long edge, in linear ProPhoto.
fn haze_of(rgb: &Rgb, rendered: bool) -> Haze {
    let channel = |k: usize| {
        LocalTone::reduce(rgb.width, rgb.height, |x, y| {
            mul(SRGB_TO_PROPHOTO, rgb.pixels[y * rgb.width + x])[k]
        })
    };
    let ((r, w, h), (g, ..), (b, ..)) = (channel(0), channel(1), channel(2));
    let scene: Vec<[f32; 3]> = (0..w * h).map(|i| [r[i], g[i], b[i]]).collect();
    Haze::new(&scene, w, h, rendered)
}

/// The data the shader reads: the local tone's room left empty, then the haze.
fn gpu_data(haze: &Haze) -> Vec<f32> {
    let mut v = vec![0f32; layout::LEN];
    v.extend(haze.gpu_data());
    v
}

fn compare(rgb: &Rgb, haze: &Haze, shader: &AppShader, (s, gain): (f32, f32)) -> Parity {
    let (w, ht) = (rgb.width, rgb.height);
    let inputs = common::elements(rgb);
    let data = gpu_data(haze);
    let theirs = shader.run(&Job {
        inputs: &inputs,
        params: &[[s, gain, w as f32, ht as f32]],
        input_size: (w as u32, ht as u32),
        local_tone: &data,
        ..Default::default()
    });
    // The CPU twin at Exposure 0 with the gain as the local tone's: the airlight
    // follows the product either way.
    let dehazing = Dehazing::new(haze, [w, ht], 0.0);
    let mut errors: Vec<f64> = Vec::with_capacity(w * ht);
    let mut effect = 0f64;
    for (i, (p, g)) in rgb.pixels.iter().zip(&theirs).enumerate() {
        let pos = [(i % w) as f32, (i / w) as f32];
        let ours = dehazing.at(mul(SRGB_TO_PROPHOTO, *p), s, pos, gain);
        let a = mul(PROPHOTO_TO_SRGB, ours).map(|v| v.max(0.0));
        let b = [g[0].max(0.0), g[1].max(0.0), g[2].max(0.0)];
        errors.push(delta_e2000(lab(a), lab(b)));
        effect += delta_e2000(lab(p.map(|v| v.max(0.0))), lab(a));
    }
    errors.sort_by(f64::total_cmp);
    Parity {
        mean: errors.iter().sum::<f64>() / errors.len() as f64,
        p99: errors[(errors.len() - 1) * 99 / 100],
        effect: effect / errors.len() as f64,
    }
}

/// A hazy picture: dark-to-mid surfaces, colour and edges, through a veil of bright
/// bluish air that thickens toward the top, in values a half float holds.
fn scene(w: usize, h: usize) -> Rgb {
    let air = [0.6, 0.65, 0.75];
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let mut surface = [0.02 + 0.3 * x, 0.015 + 0.25 * x, 0.01 + 0.2 * x];
            if ((x * 9.0) as i32 + (y * 7.0) as i32) % 3 == 0 {
                surface = [0.004, 0.05 * y, 0.002];
            }
            let t = 0.35 + 0.6 * y;
            let noise = 1.0 + 0.1 * ((i * 7919 % 1013) as f32 / 1013.0 - 0.5);
            common::half_exact(std::array::from_fn(|c| {
                (surface[c] * t + air[c] * (1.0 - t)) * noise
            }))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

#[test]
fn dehaze_is_the_apps_on_a_picture() {
    let Some(gpu) = common::gpu("dehaze_is_the_apps_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_DEHAZE);
    // Smaller than the copy, and larger, so the copy is the picture itself and reduced.
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = scene(w, h);
        for rendered in [false, true] {
            let haze = haze_of(&rgb, rendered);
            for setting in SETTINGS {
                let p = compare(&rgb, &haze, &shader, setting);
                eprintln!(
                    "  {w}x{h} rendered {rendered} {setting:?}: ΔE00 mean {:.4}, p99 {:.4} (effect {:.2})",
                    p.mean, p.p99, p.effect
                );
                assert!(
                    p.mean < 0.1 && p.p99 < 0.5,
                    "{w}x{h} rendered {rendered} {setting:?}"
                );
                assert!(
                    p.effect > 0.5,
                    "{w}x{h} rendered {rendered} {setting:?}: no effect"
                );
            }
        }
    }
}

/// The five sheet RAWs, at preview size: `AG_RAWS`.
#[test]
fn dehaze_is_the_apps_on_real_photos() {
    let raws = common::raws("dehaze_is_the_apps_on_real_photos");
    if raws.is_empty() {
        return;
    }
    let Some(gpu) = common::gpu("dehaze_is_the_apps_on_real_photos") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_DEHAZE);
    let mut worst = (0f64, 0f64);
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
        let haze = haze_of(&rgb, false);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for setting in SETTINGS {
            let p = compare(&rgb, &haze, &shader, setting);
            eprintln!(
                "  {name} {setting:?}: ΔE00 mean {:.4}, p99 {:.4} (effect {:.2})",
                p.mean, p.p99, p.effect
            );
            worst = (worst.0.max(p.mean), worst.1.max(p.p99));
            assert!(p.mean < 0.1 && p.p99 < 0.5, "{name} {setting:?}");
        }
    }
    eprintln!("  worst: mean {:.4}, p99 {:.4}", worst.0, worst.1);
}
