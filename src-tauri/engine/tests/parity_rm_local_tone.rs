//! `rm_local_tone` against the app's shader: `LocalTone::log_gain`, the CPU twin,
//! and `rm_local_tone_log_gain` in the app's modules.wgsl, reading the twin's own
//! `gpu_data`, on the same picture.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile
//! under 0.5, with the gain applied to the picture as the app applies it, shown
//! through the sRGB curve. On the five sheet RAWs (`AG_RAWS`) at preview size, at
//! Shadows and Highlights ±50 and ±100 and the two together, it prints the numbers.

mod common;

use argentum_engine::colour::{delta_e2000, lab, luma};
use argentum_engine::rm_local_tone::{Fit, LocalTone};
use argentum_engine::{Pipeline, Registry, Rgb, Size};
use common::app_shader::{AppShader, Job};

/// The app's gain on element `i` of a picture `ag_test_params[1].xy` big, at
/// Shadows `ag_test_params[0].x` and Highlights `.y` (−1 to 1).
const APP_LOCAL_TONE: &str = r#"
    let p = ag_test_params[0];
    let q = ag_test_params[1];
    let width = u32(q.x);
    let coord = vec2<f32>(f32(i % width), f32(i / width));
    let g = rm_local_tone_log_gain(coord, q.xy, get_luma(v.xyz), p.x, p.y);
    return vec4<f32>(v.xyz * exp2(g), g);
"#;

/// Shadows and Highlights, as the rule takes them.
const SETTINGS: [(f32, f32); 10] = [
    (0.5, 0.0),
    (1.0, 0.0),
    (-0.5, 0.0),
    (-1.0, 0.0),
    (0.0, 0.5),
    (0.0, 1.0),
    (0.0, -0.5),
    (0.0, -1.0),
    (0.8, -0.6),
    (-0.5, 1.0),
];

/// Mean and 99th percentile ΔE00 between two linear pictures, and the largest
/// difference of the two gains in stops.
struct Parity {
    mean: f64,
    p99: f64,
    gain: f32,
}

fn compare(rgb: &Rgb, tone: &LocalTone, shader: &AppShader, (s, h): (f32, f32)) -> Parity {
    let (w, ht) = (rgb.width, rgb.height);
    let inputs = common::elements(rgb);
    let data = tone.gpu_data();
    let theirs = shader.run(&Job {
        inputs: &inputs,
        params: &[[s, h, 0.0, 0.0], [w as f32, ht as f32, 0.0, 0.0]],
        input_size: (w as u32, ht as u32),
        local_tone: &data,
        ..Default::default()
    });
    let mut errors: Vec<f64> = Vec::with_capacity(w * ht);
    let mut gain = 0f32;
    for (i, (p, g)) in rgb.pixels.iter().zip(&theirs).enumerate() {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        let ours = tone.log_gain(x, y, [w, ht], luma(*p), s, h);
        gain = gain.max((ours - g[3]).abs());
        let a = p.map(|v| (v * ours.exp2()).max(0.0));
        let b = [g[0].max(0.0), g[1].max(0.0), g[2].max(0.0)];
        errors.push(delta_e2000(lab(a), lab(b)));
    }
    errors.sort_by(f64::total_cmp);
    Parity {
        mean: errors.iter().sum::<f64>() / errors.len() as f64,
        p99: errors[(errors.len() - 1) * 99 / 100],
        gain,
    }
}

fn tone_of(rgb: &Rgb) -> LocalTone {
    let (lum, w, h) = LocalTone::reduce(rgb.width, rgb.height, |x, y| {
        luma(rgb.pixels[y * rgb.width + x])
    });
    LocalTone::new(&lum, w, h, false, 0.0, Fit::LATEST)
}

/// A picture with light, shade, edges and texture, in values a half float holds.
fn scene(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let mut v = 0.004 + 0.9 * x * x * (1.0 - 0.5 * y);
            if ((x * 9.0) as i32 + (y * 7.0) as i32) % 3 == 0 {
                v *= 0.15;
            }
            v *= 1.0 + 0.2 * ((i * 7919 % 1013) as f32 / 1013.0 - 0.5);
            common::half_exact([v * 1.1, v, v * 0.8 + 0.02 * y])
        })
        .collect();
    Rgb::new(w, h, pixels)
}

#[test]
fn the_gain_is_the_apps_on_a_picture() {
    let Some(gpu) = common::gpu("the_gain_is_the_apps_on_a_picture") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_LOCAL_TONE);
    // Smaller than the map, and larger, so the map is the picture's own and reduced.
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = scene(w, h);
        let tone = tone_of(&rgb);
        for setting in SETTINGS {
            let p = compare(&rgb, &tone, &shader, setting);
            eprintln!(
                "  {w}x{h} {setting:?}: ΔE00 mean {:.4}, p99 {:.4}; gain within {:.2e} EV",
                p.mean, p.p99, p.gain
            );
            assert!(p.mean < 0.1 && p.p99 < 0.5, "{w}x{h} {setting:?}");
            assert!(p.gain < 1e-3, "{w}x{h} {setting:?}: gain {}", p.gain);
        }
    }
}

/// The five sheet RAWs, at preview size: `AG_RAWS`.
#[test]
fn the_gain_is_the_apps_on_real_photos() {
    let raws = common::raws("the_gain_is_the_apps_on_real_photos");
    if raws.is_empty() {
        return;
    }
    let Some(gpu) = common::gpu("the_gain_is_the_apps_on_real_photos") else {
        return;
    };
    let shader = AppShader::new(gpu, APP_LOCAL_TONE);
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
        let tone = tone_of(&rgb);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for setting in SETTINGS {
            let p = compare(&rgb, &tone, &shader, setting);
            eprintln!(
                "  {name} {setting:?}: ΔE00 mean {:.4}, p99 {:.4}; gain within {:.2e} EV",
                p.mean, p.p99, p.gain
            );
            worst = (worst.0.max(p.mean), worst.1.max(p.p99));
            assert!(p.mean < 0.1 && p.p99 < 0.5, "{name} {setting:?}");
        }
    }
    eprintln!("  worst: mean {:.4}, p99 {:.4}", worst.0, worst.1);
}
