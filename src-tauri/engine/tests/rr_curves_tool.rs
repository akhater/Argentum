//! `rr_curves`, the tool, against the app's `apply_all_curves` as the display
//! passes call it: the photo's curves (`CURVE_SRC_GLOBAL`), then a mask's mixed
//! in by its influence, on a picture of every hue, saturation and value, at
//! two sizes. The engine's pixel pass has the points as the tool's parameters;
//! the app's shader reads the same points from its `adjustments` uniform.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile
//! under 0.5 (the colours are display-referred values, read through the sRGB
//! curve).

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::tools::rr_curves::{CURVES, RrCurves, SLOTS, shader_points, slots};
use argentum_engine::{GpuSlot, Pipeline, Registry, Rgb};
use common::app_shader::{AppShader, Job};
use serde_json::{Value, json};

const APP_GLOBAL: &str = r#"
    return vec4<f32>(apply_all_curves(v.xyz, CURVE_SRC_GLOBAL), 0.0);
"#;

/// The photo's curves, then mask 0's, mixed in by an influence of 0.6, as the
/// display pass does.
const APP_MASKED: &str = r#"
    let photo = apply_all_curves(v.xyz, CURVE_SRC_GLOBAL);
    let masked = apply_all_curves(photo, 0u);
    return vec4<f32>(mix(photo, masked, 0.6), 0.0);
"#;

const CHANNELS: [&str; CURVES] = ["luma", "red", "green", "blue"];

type Curve = Vec<[f32; 2]>;

/// A picture of every hue, saturation and value, 0 to 1.
fn picture(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let hue = x * 6.0;
            let k = |n: f32| (((hue + n) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
            let sat = 0.1 + 0.9 * (1.0 - y);
            let value = 0.01 + 0.98 * (0.5 + 0.5 * (y * 9.0 + x * 5.0).sin());
            common::half_exact([k(0.0), k(4.0), k(2.0)].map(|c| ((1.0 - sat) + sat * c) * value))
        })
        .collect();
    Rgb::new(w, h, pixels)
}

/// Four curves, as the sets the tests run: an S on luma, a lift on red alone,
/// three points on blue, a straight line, a curve that clips at both ends, and
/// sixteen points.
fn sets() -> Vec<[Curve; CURVES]> {
    let none = || Vec::new();
    let straight = || vec![[0.0, 0.0], [128.0, 128.0], [255.0, 255.0]];
    vec![
        [
            vec![[0.0, 0.0], [64.0, 44.0], [192.0, 212.0], [255.0, 255.0]],
            none(),
            none(),
            none(),
        ],
        [none(), vec![[0.0, 30.0], [255.0, 255.0]], none(), none()],
        [
            none(),
            none(),
            none(),
            vec![[0.0, 0.0], [100.0, 140.0], [255.0, 235.0]],
        ],
        [straight(), straight(), straight(), straight()],
        [
            vec![[20.0, 40.0], [128.0, 128.0], [230.0, 200.0]],
            vec![[0.0, 0.0], [255.0, 180.0]],
            none(),
            vec![[10.0, 0.0], [90.0, 60.0], [160.0, 210.0], [255.0, 255.0]],
        ],
        [
            (0..16)
                .map(|i| {
                    let x = i as f32 * 17.0;
                    [x, (x + 20.0 * (i as f32 * 0.9).sin()).clamp(0.0, 255.0)]
                })
                .collect(),
            vec![[0.0, 0.0], [60.0, 90.0], [255.0, 255.0]],
            vec![[0.0, 10.0], [255.0, 245.0]],
            none(),
        ],
    ]
}

/// The tool's settings for four curves.
fn settings(curves: &[Curve; CURVES]) -> Value {
    let mut out = serde_json::Map::new();
    for (name, points) in CHANNELS.iter().zip(curves) {
        out.insert(format!("{name}_count"), json!(points.len()));
        for (i, p) in points.iter().enumerate() {
            out.insert(format!("{name}_x{}", i + 1), json!(p[0]));
            out.insert(format!("{name}_y{}", i + 1), json!(p[1]));
        }
    }
    Value::Object(out)
}

/// Their `Point`s of one curve, 16 of them, and its count, as bytes.
fn curve_bytes(points: &Curve) -> (Vec<u8>, Vec<u8>) {
    let points = shader_points(points);
    let mut bytes = Vec::new();
    for i in 0..16 {
        let [x, y] = points.get(i).copied().unwrap_or([0.0, 0.0]);
        bytes.extend_from_slice(bytemuck::cast_slice(&[x, y, 0.0f32, 0.0f32]));
    }
    (bytes, (points.len() as u32).to_le_bytes().to_vec())
}

/// Fields of their `adjustments` that hold these curves, under `prefix`.
fn adjustments<'a>(
    curves: &[Curve; CURVES],
    names: &'a [[&'a [&'a str]; 2]; CURVES],
) -> Vec<(&'a [&'a str], Vec<u8>)> {
    let mut out = Vec::new();
    for (curve, [points, count]) in curves.iter().zip(names) {
        let (bytes, n) = curve_bytes(curve);
        out.push((*points, bytes));
        out.push((*count, n));
    }
    out
}

const GLOBAL: [[&[&str]; 2]; CURVES] = [
    [&["global", "luma_curve"], &["global", "luma_curve_count"]],
    [&["global", "red_curve"], &["global", "red_curve_count"]],
    [&["global", "green_curve"], &["global", "green_curve_count"]],
    [&["global", "blue_curve"], &["global", "blue_curve_count"]],
];

const MASK: [[&[&str]; 2]; CURVES] = [
    [
        &["mask_adjustments", "0", "luma_curve"],
        &["mask_adjustments", "0", "luma_curve_count"],
    ],
    [
        &["mask_adjustments", "0", "red_curve"],
        &["mask_adjustments", "0", "red_curve_count"],
    ],
    [
        &["mask_adjustments", "0", "green_curve"],
        &["mask_adjustments", "0", "green_curve_count"],
    ],
    [
        &["mask_adjustments", "0", "blue_curve"],
        &["mask_adjustments", "0", "blue_curve_count"],
    ],
];

fn run_tool(gpu: &Arc<argentum_engine::Gpu>, curves: &[Curve; CURVES], rgb: &Rgb) -> Rgb {
    let mut p = Pipeline::with_gpu(
        Arc::new(Registry::new().with::<RrCurves>()),
        GpuSlot::with(gpu.clone()),
    )
    .unwrap();
    p.apply(&serde_json::from_value(json!({ "rr_curves": settings(curves) })).unwrap())
        .unwrap();
    p.run_pixel_tools(&common::source(64, 48), rgb).unwrap()
}

/// The mean and 99th percentile ΔE00 between two pictures read as sRGB.
fn compare(ours: &[[f32; 3]], theirs: &[[f32; 4]]) -> (f64, f64) {
    let linear = |v: [f32; 3]| v.map(|c| c.clamp(0.0, 1.0));
    let mut errors: Vec<f64> = ours
        .iter()
        .zip(theirs)
        .map(|(a, g)| delta_e2000(lab(linear(*a)), lab(linear([g[0], g[1], g[2]]))))
        .collect();
    errors.sort_by(f64::total_cmp);
    let mean = errors.iter().sum::<f64>() / errors.len() as f64;
    (mean, errors[(errors.len() - 1) * 99 / 100])
}

fn effect(input: &Rgb, ours: &[[f32; 3]]) -> f64 {
    input
        .pixels
        .iter()
        .zip(ours)
        .map(|(i, o)| delta_e2000(lab(*i), lab(*o)))
        .sum::<f64>()
        / ours.len() as f64
}

#[test]
fn the_tool_is_the_apps_curves_on_a_picture() {
    let Some(gpu) = common::gpu("the_tool_is_the_apps_curves_on_a_picture") else {
        return;
    };
    let _one = common::one_big_compile();
    let shader = AppShader::new(gpu.clone(), APP_GLOBAL);
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        let inputs = common::elements(&rgb);
        for (n, curves) in sets().iter().enumerate() {
            let theirs = shader.run(&Job {
                inputs: &inputs,
                adjustments: &adjustments(curves, &GLOBAL),
                input_size: (w as u32, h as u32),
                ..Default::default()
            });
            let ours = run_tool(&gpu, curves, &rgb);
            let (mean, p99) = compare(&ours.pixels, &theirs);
            let moved = effect(&rgb, &ours.pixels);
            eprintln!(
                "  {w}x{h} curves {n}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {moved:.2})"
            );
            assert!(mean < 0.1 && p99 < 0.5, "{w}x{h} curves {n}");
            // The straight set changes nothing, and the tool says so.
            assert_eq!(moved > 0.1, n != 3, "{w}x{h} curves {n}: effect {moved}");
        }
    }
}

#[test]
fn a_masks_curves_mixed_in_by_influence_are_the_apps() {
    let Some(gpu) = common::gpu("a_masks_curves_mixed_in_by_influence_are_the_apps") else {
        return;
    };
    let _one = common::one_big_compile();
    let shader = AppShader::new(gpu.clone(), APP_MASKED);
    let all = sets();
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = picture(w, h);
        let inputs = common::elements(&rgb);
        for (n, (photo, mask)) in all.iter().zip(all.iter().cycle().skip(1)).enumerate() {
            let mut fields = adjustments(photo, &GLOBAL);
            fields.extend(adjustments(mask, &MASK));
            let theirs = shader.run(&Job {
                inputs: &inputs,
                adjustments: &fields,
                input_size: (w as u32, h as u32),
                ..Default::default()
            });
            // The host calls the tool on the photo's points, then on the mask's.
            let first = run_tool(&gpu, photo, &rgb);
            let second = run_tool(&gpu, mask, &first);
            let mixed: Vec<[f32; 3]> = first
                .pixels
                .iter()
                .zip(&second.pixels)
                .map(|(a, b)| [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * 0.6))
                .collect();
            let (mean, p99) = compare(&mixed, &theirs);
            eprintln!("  {w}x{h} photo {n} and mask: ΔE00 mean {mean:.4}, p99 {p99:.4}");
            assert!(mean < 0.1 && p99 < 0.5, "{w}x{h} photo {n} and mask");
        }
    }
}

#[test]
fn a_tool_at_rest_passes_any_value_through() {
    let Some(gpu) = common::gpu("a_tool_at_rest_passes_any_value_through") else {
        return;
    };
    let rgb = Rgb::new(
        2,
        2,
        vec![
            [2.5, -0.25, 0.5],
            [0.0, 1.0, 7.0],
            [0.125, 0.25, 0.375],
            [-1.0, 3.0, 0.9],
        ],
    );
    let none: [Curve; CURVES] = Default::default();
    let out = run_tool(&gpu, &none, &rgb);
    assert_eq!(out.pixels, rgb.pixels);
}

#[test]
fn the_points_are_handed_two_to_a_slot_after_the_counts() {
    let curves = sets().remove(4);
    let got = slots(&curves).unwrap();
    assert_eq!(got.len(), SLOTS);
    assert_eq!(got[0], [3.0, 2.0, 0.0, 4.0]);
    // Luma's second point is the first slot's second half; red starts at slot 9.
    assert_eq!(got[1], [20.0, 40.0, 128.0, 128.0]);
    assert_eq!(got[2], [230.0, 200.0, 0.0, 0.0]);
    assert_eq!(got[9], [0.0, 0.0, 255.0, 180.0]);
    assert_eq!(got[25], [10.0, 0.0, 90.0, 60.0]);
    // Nothing that changes nothing is handed: a straight line, one point, none.
    assert!(slots(&sets().remove(3)).is_none());
    let lone: [Curve; CURVES] = [vec![[10.0, 200.0]], vec![], vec![], vec![]];
    assert!(slots(&lone).is_none());
    // Within half a level of the diagonal is straight, a whole level is not.
    assert!(shader_points(&[[0.0, 0.05], [255.0, 255.0]]).is_empty());
    assert_eq!(
        shader_points(&[[0.0, 0.0], [100.0, 101.0], [255.0, 255.0]]).len(),
        3
    );
}

#[test]
fn masks_are_declared_as_none_and_the_points_sit_in_thirty_three_slots() {
    use argentum_engine::Masks;
    let pixel = <RrCurves as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(pixel.masks, Masks::None);
    assert_eq!((pixel.params, pixel.data), (SLOTS, 0));
    assert_eq!(SLOTS, 33);
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rr_curves").unwrap();
    assert_eq!(mine.slots.len(), 33);
    assert!(mine.additive.is_empty());
}
