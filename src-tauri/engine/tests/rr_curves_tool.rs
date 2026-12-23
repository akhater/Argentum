//! `rr_curves`, the tool, held to what it drew when the app's hand curves pass was still there
//! to compare with (the photo's curves, then a mask's mixed in by its influence, on a picture of
//! every hue, saturation and value): the tool's output on the same picture and curve sets is
//! recorded as block means in `tests/rr_curves.tsv`, and the tool must give them again.
//! At the last commit with both, the tool and the app's pass agreed to a mean ΔE00 under 0.1
//! and a 99th percentile under 0.5 on every case below, at two sizes.
//!
//! This holds the tool against drift, backends against each other (2e-3 on a block mean), not
//! against the picture's meaning. After a change meant to move it, record again:
//! `AG_RECORD=1 cargo test --test rr_curves_tool`.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::tools::rr_curves::{CURVES, RrCurves, SLOTS, shader_points, slots};
use argentum_engine::{GpuSlot, Pipeline, Registry, Rgb};
use serde_json::{Value, json};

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

fn effect(input: &Rgb, ours: &[[f32; 3]]) -> f64 {
    input
        .pixels
        .iter()
        .zip(ours)
        .map(|(i, o)| delta_e2000(lab(*i), lab(*o)))
        .sum::<f64>()
        / ours.len() as f64
}

/// The picture as 8 by 6 blocks of mean colour: what is recorded of a render.
fn grid_of(pixels: &[[f32; 3]], w: usize, h: usize) -> Vec<f32> {
    let (bx, by) = (8usize, 6usize);
    let mut sum = vec![0.0f64; bx * by * 3];
    let mut count = vec![0u32; bx * by];
    for y in 0..h {
        for x in 0..w {
            let b = (y * by / h) * bx + x * bx / w;
            count[b] += 1;
            for c in 0..3 {
                sum[b * 3 + c] += pixels[y * w + x][c] as f64;
            }
        }
    }
    sum.iter()
        .enumerate()
        .map(|(i, s)| (s / count[i / 3] as f64) as f32)
        .collect()
}

#[test]
fn the_tools_curves_are_the_recorded_ones() {
    let Some(gpu) = common::gpu("the_tools_curves_are_the_recorded_ones") else {
        return;
    };
    let (w, h) = (300, 200);
    let rgb = picture(w, h);
    let all = sets();
    let mut cases: Vec<(String, Vec<f32>)> = Vec::new();
    for (n, curves) in all.iter().enumerate() {
        let ours = run_tool(&gpu, curves, &rgb);
        // The straight set changes nothing, and the tool says so.
        let moved = effect(&rgb, &ours.pixels);
        assert_eq!(moved > 0.1, n != 3, "curves {n}: effect {moved}");
        cases.push((format!("curves {n}"), grid_of(&ours.pixels, w, h)));
    }
    for (n, (photo, mask)) in all.iter().zip(all.iter().cycle().skip(1)).enumerate() {
        // The host calls the tool on the photo's points, then on the mask's, and mixes by 0.6.
        let first = run_tool(&gpu, photo, &rgb);
        let second = run_tool(&gpu, mask, &first);
        let mixed: Vec<[f32; 3]> = first
            .pixels
            .iter()
            .zip(&second.pixels)
            .map(|(a, b)| [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * 0.6))
            .collect();
        cases.push((format!("photo {n} and mask"), grid_of(&mixed, w, h)));
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/rr_curves.tsv");
    let text: String = cases
        .iter()
        .map(|(name, g)| {
            let values: Vec<String> = g.iter().map(|v| format!("{v:.5}")).collect();
            format!("{name}\t{}\n", values.join(" "))
        })
        .collect();
    if std::env::var("AG_RECORD").is_ok() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(&path).expect("tests/rr_curves.tsv");
    for (name, grid) in &cases {
        let line = recorded
            .lines()
            .find_map(|l| l.split_once('\t').filter(|(n, _)| n == name))
            .unwrap_or_else(|| panic!("{name}: no recorded render"));
        let want: Vec<f32> = line.1.split(' ').map(|v| v.parse().unwrap()).collect();
        assert_eq!(want.len(), grid.len(), "{name}");
        let worst = want
            .iter()
            .zip(grid)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 2e-3,
            "{name}: differs from the recorded one by {worst}"
        );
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
