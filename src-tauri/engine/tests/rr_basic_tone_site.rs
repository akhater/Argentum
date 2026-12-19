//! `rr_basic_tone` as the app calls it: the tool's generated source
//! (`app_source_sited`, the tool called by the host) inside the app's own shader,
//! and `rr_basic_tone_apply` on the values the app's `main` holds, against the
//! app's `apply_tonal_adjustments` and `apply_highlights_adjustment` called
//! one after the other with the same values.
//!
//! Each pixel has its own detail and its own sliders (the residual values the
//! earlier pieces leave), as the app's calls do, so nothing here reads the
//! engine's guided filter or its parameters: the stubs the app's template
//! would give are zeros. Contrast, Highlights, Shadows, Whites and Blacks are
//! at each end, in the middle and combined, on a picture from deep shadow to
//! well above white.
//!
//! Stated tolerance: ΔE00 over the picture, mean under 0.1 and 99th percentile
//! under 0.5.

mod common;

use argentum_engine::colour::{delta_e2000, lab};
use argentum_engine::tools::rr_basic_tone::RrBasicTone;
use argentum_engine::{Registry, app_source_sited};
use common::app_shader::{AppShader, Job};

/// What the app's template gives the generated half (`Px`, the readers of its
/// parameters, its picture's size and the detail), as stubs: the test calls the
/// tool's function with its own values.
const TEMPLATE: &str = r#"
struct Px {
    coord: vec2<u32>,
    input: vec3<f32>,
    p: u32,
}
fn ag_param(i: u32) -> vec4<f32> { return vec4<f32>(0.0); }
fn ag_size() -> vec2<f32> { return vec2<f32>(1.0); }
fn ag_data(i: u32) -> f32 { return 0.0; }
fn ag_tonal_detail(px: Px) -> vec2<f32> { return vec2<f32>(0.0); }
"#;

/// The element's colour and detail, its mid detail and its sliders (contrast,
/// shadows, whites, blacks, highlights) in the shader's units.
const ARGS: &str = r#"
    let a = ag_test_params[2u * i];
    let b = ag_test_params[2u * i + 1u];
    let local = v.w;
    let mid = a.x;
    let con = a.y;
    let sh = a.z;
    let wh = a.w;
    let bl = b.x;
    let hi = b.y;
"#;

const THE_TOOL: &str =
    "return vec4<f32>(rr_basic_tone_apply(v.xyz, local, mid, con, sh, wh, bl, hi), 0.0);";

const THE_APP: &str = r#"
    let toned = apply_tonal_adjustments(v.xyz, local, mid, 1u, con, sh, wh, bl);
    return vec4<f32>(apply_highlights_adjustment(toned, local, mid, 1u, hi), 0.0);
"#;

/// Contrast, shadows, whites, blacks, highlights: the values the shader takes
/// (the sliders over `SCALES`), at the ends, in the middle and combined.
const SLIDERS: [[f32; 5]; 14] = [
    [0.0; 5],
    [1.0, 0.0, 0.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0, 0.0, 0.0],
    [0.4, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0 / 1.2, 0.0, 0.0, 0.0],
    [0.0, -1.0 / 1.2, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, -1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, -1.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 1.0 / 1.2],
    [0.0, 0.0, 0.0, 0.0, -1.0 / 1.2],
    [0.25, -0.375, 0.875, 0.5, -0.125],
    [-0.6, 0.5, -0.5, -0.7, 0.4],
];

/// A pixel's colour, its detail and its mid detail: every hue, from deep shadow
/// to well above white, with the detail a guided filter finds (about plus or
/// minus a stop) from a hash of the place.
fn pixel(i: usize, w: usize, h: usize) -> ([f32; 3], f32, f32) {
    let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
    let hue = x * 6.0;
    let k = |n: f32| (((hue + n) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    let sat = 0.1 + 0.8 * (1.0 - y);
    let value = 0.002 + 3.0 * (0.5 + 0.5 * (y * 7.0 + x * 11.0).sin()).powi(3);
    let hash = |s: f32| ((i as f32 * 12.9898 + s).sin() * 43758.547).fract();
    (
        common::half_exact([k(0.0), k(4.0), k(2.0)].map(|c| ((1.0 - sat) + sat * c) * value)),
        (hash(1.0) - 0.5) * 3.0,
        (hash(7.0) - 0.5) * 2.0,
    )
}

#[test]
fn the_tool_called_by_the_host_is_the_apps_two_calls() {
    let Some(gpu) = common::gpu("the_tool_called_by_the_host_is_the_apps_two_calls") else {
        return;
    };
    let extra = format!(
        "{TEMPLATE}{}",
        app_source_sited(&Registry::new().with::<RrBasicTone>(), &["rr_basic_tone"])
    );
    let tool = AppShader::with_extra(gpu.clone(), &extra, &format!("{ARGS}{THE_TOOL}"));
    let app = AppShader::new(gpu, &format!("{ARGS}{THE_APP}"));
    for (w, h) in [(300, 200), (1200, 800)] {
        let n = w * h;
        let mut inputs = Vec::with_capacity(n);
        let mut details = Vec::with_capacity(n);
        for i in 0..n {
            let (c, local, mid) = pixel(i, w, h);
            inputs.push([c[0], c[1], c[2], local]);
            details.push(mid);
        }
        for (s, sliders) in SLIDERS.iter().enumerate() {
            let [con, sh, wh, bl, hi] = *sliders;
            let params: Vec<[f32; 4]> = details
                .iter()
                .flat_map(|mid| [[*mid, con, sh, wh], [bl, hi, 0.0, 0.0]])
                .collect();
            let job = Job {
                inputs: &inputs,
                params: &params,
                input_size: (w as u32, h as u32),
                ..Default::default()
            };
            let (ours, theirs) = (tool.run(&job), app.run(&job));
            let pos = |v: [f32; 4]| [v[0], v[1], v[2]].map(|c| c.clamp(0.0, 1.0));
            let mut errors: Vec<f64> = ours
                .iter()
                .zip(&theirs)
                .map(|(a, b)| delta_e2000(lab(pos(*a)), lab(pos(*b))))
                .collect();
            let effect = inputs
                .iter()
                .zip(&theirs)
                .map(|(i, o)| delta_e2000(lab(pos(*i)), lab(pos(*o))))
                .sum::<f64>()
                / n as f64;
            errors.sort_by(f64::total_cmp);
            let mean = errors.iter().sum::<f64>() / n as f64;
            let p99 = errors[(n - 1) * 99 / 100];
            eprintln!(
                "  {w}x{h} sliders {s}: ΔE00 mean {mean:.4}, p99 {p99:.4} (effect {effect:.2})"
            );
            assert!(mean < 0.1 && p99 < 0.5, "{w}x{h} sliders {s}");
            assert_eq!(
                effect > 0.05,
                s != 0,
                "{w}x{h} sliders {s}: effect {effect}"
            );
        }
    }
}
