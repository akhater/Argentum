//! `rm_local_tone`, the tool, held to what it drew when the app's hand local tone was still there
//! to compare with, on the parity picture (the photo measured by the tool itself, its map and
//! curves handed to the pass as data, `Tool::pixel_data`): the tool's output for each case is
//! recorded as block means in `tests/rm_local_tone.tsv` and `tests/rm_local_tone_dehaze.tsv`
//! (`common::held`), and the tool must give them again. At the last commit with both, the tool and
//! the hand function agreed to a mean ΔE00 under 0.1 and a 99th percentile under 0.5 on every
//! case. Then the measurement's behaviour: made once and sent to the GPU once across 20 ticks,
//! again when Exposure or a setting it reads moves, its real bytes counted. After a change meant
//! to move the render, record again: `AG_RECORD=1 cargo test --test rm_local_tone_tool`.

mod common;

use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab, luma};
use argentum_engine::rm_local_tone::{Fit, LocalTone, layout};
use argentum_engine::tools::rm_dehaze::RmDehaze;
use argentum_engine::tools::rm_local_tone::RmLocalTone;
use argentum_engine::{
    Anchor, GpuSlot, MeasuredInput, Measurements, Pipeline, Registry, Rgb, app_data_measured,
    app_params_measured,
};

const SETTINGS: [(f32, f32); 8] = [
    (50.0, 0.0),
    (100.0, 0.0),
    (-100.0, 0.0),
    (0.0, 60.0),
    (0.0, -100.0),
    (80.0, -60.0),
    (-50.0, 100.0),
    (40.0, 40.0),
];

fn scene(w: usize, h: usize) -> Rgb {
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let level = 0.004 + 0.9 * x * x + 0.05 * ((x * 13.0).sin() * (y * 9.0).cos()).abs();
            let noise = 1.0 + 0.08 * ((i * 7919 % 1013) as f32 / 1013.0 - 0.5);
            common::half_exact([level * noise, level * 0.9 * (1.0 - 0.3 * y), level * 0.8])
        })
        .collect();
    Rgb::new(w, h, pixels)
}

fn anchor(exposure: f32) -> Anchor {
    Anchor {
        exposure,
        ..Anchor::default()
    }
}

/// The twin's map for `rgb` as the app makes it: the luminance of the copy, Exposure in.
fn twin(rgb: &Rgb, rendered: bool, exposure: f32, fit: Fit) -> LocalTone {
    let (lum, w, h) = LocalTone::reduce(rgb.width, rgb.height, |x, y| {
        f32::exp2(exposure) * luma(rgb.pixels[y * rgb.width + x])
    });
    LocalTone::new(&lum, w, h, rendered, exposure, fit)
}

fn pipeline(gpu: Arc<argentum_engine::Gpu>, patch: serde_json::Value, dehaze: bool) -> Pipeline {
    let registry = if dehaze {
        Registry::new().with::<RmLocalTone>().with::<RmDehaze>()
    } else {
        Registry::new().with::<RmLocalTone>()
    };
    let mut p = Pipeline::with_gpu(Arc::new(registry), GpuSlot::with(gpu)).unwrap();
    p.apply(&serde_json::from_value(patch).unwrap()).unwrap();
    p
}

/// The effect of `ours` on `rgb`: the mean ΔE00 between them.
fn effect(rgb: &Rgb, ours: &Rgb) -> f64 {
    let pos = |v: [f32; 3]| v.map(|c| c.max(0.0));
    rgb.pixels
        .iter()
        .zip(&ours.pixels)
        .map(|(i, o)| delta_e2000(lab(pos(*i)), lab(pos(*o))))
        .sum::<f64>()
        / ours.pixels.len() as f64
}

fn shown(ours: &Rgb) -> Vec<[f32; 3]> {
    ours.pixels.iter().map(|p| p.map(|v| v.max(0.0))).collect()
}

#[test]
fn the_tools_local_tone_is_the_recorded_one() {
    let Some(gpu) = common::gpu("the_tools_local_tone_is_the_recorded_one") else {
        return;
    };
    let source = common::source(64, 48);
    let mut cases = Vec::new();
    for (w, h) in [(300, 200), (1200, 800)] {
        let rgb = scene(w, h);
        for (rendered, model) in [(false, "skies"), (true, "skies"), (false, "v0_11")] {
            for exposure in [0.0, 1.0] {
                for (s, hl) in SETTINGS {
                    let kind = if rendered { "rendered" } else { "raw" };
                    let mut p = pipeline(
                        gpu.clone(),
                        serde_json::json!({ "rm_local_tone": {
                            "shadows": s, "highlights": hl, "model": model, "kind": kind } }),
                        false,
                    );
                    p.set_anchor(anchor(exposure));
                    let ours = p.run_pixel_tools(&source, &rgb).unwrap();
                    assert!(
                        effect(&rgb, &ours) > 0.02,
                        "{w}x{h} {kind} {model} {s} {hl}: no effect"
                    );
                    cases.push((
                        format!("{w}x{h} {kind} {model} exposure {exposure} S {s} H {hl}"),
                        common::grid_of(&shown(&ours), w, h),
                    ));
                }
            }
        }
    }
    common::held("rm_local_tone.tsv", &cases);
}

/// Dehaze follows the gain local tone applied (the airlight is multiplied by it).
#[test]
fn dehaze_follows_the_gain_local_tone_applied() {
    let Some(gpu) = common::gpu("dehaze_follows_the_gain_local_tone_applied") else {
        return;
    };
    let (rgb, source) = (scene(300, 200), common::source(64, 48));
    let mut cases = Vec::new();
    for exposure in [0.0, 1.0] {
        for (s, hl, dehaze) in [(60.0, 0.0, 50.0), (-40.0, 70.0, -50.0), (0.0, 0.0, 60.0)] {
            let mut p = pipeline(
                gpu.clone(),
                serde_json::json!({
                    "rm_local_tone": { "shadows": s, "highlights": hl },
                    "rm_dehaze": { "dehaze": dehaze },
                }),
                true,
            );
            p.set_anchor(anchor(exposure));
            let ours = p.run_pixel_tools(&source, &rgb).unwrap();
            cases.push((
                format!("exposure {exposure} S {s} H {hl} Dehaze {dehaze}"),
                common::grid_of(&shown(&ours), rgb.width, rgb.height),
            ));
        }
    }
    common::held("rm_local_tone_dehaze.tsv", &cases);
}

#[test]
fn the_map_is_made_and_sent_once_across_twenty_ticks_and_again_when_exposure_moves() {
    let Some(gpu) = common::gpu("the_map_is_made_and_sent_once_across_twenty_ticks") else {
        return;
    };
    let (rgb, source) = (scene(400, 300), common::source(64, 48));
    let mut p = pipeline(
        gpu,
        serde_json::json!({ "rm_local_tone": { "shadows": 10 } }),
        false,
    );
    let set = |p: &mut Pipeline, patch: serde_json::Value| {
        p.apply(&serde_json::from_value(serde_json::json!({ "rm_local_tone": patch })).unwrap())
            .unwrap();
        p.run_pixel_tools(&source, &rgb).unwrap();
    };
    for i in 1..=20 {
        set(
            &mut p,
            serde_json::json!({ "shadows": i * 4, "highlights": -i }),
        );
    }
    assert_eq!(p.data_uploads(), 1, "one map, one upload");
    // A 400 x 300 picture is its own copy: the header, the curves and the pair,
    // and four grids of its size.
    let expected = 4 * (layout::GRIDS_AT + 4 * 400 * 300);
    // Beside it, the measurement copy the picture is reduced to, shared by every tool.
    let copy = 4 * 3 * 400 * 300;
    assert_eq!(p.measured_bytes(), expected + copy);
    // Exposure is the luminance's: another map.
    p.set_anchor(anchor(1.0));
    p.run_pixel_tools(&source, &rgb).unwrap();
    assert_eq!(p.data_uploads(), 2);
    assert_eq!(p.measured_bytes(), 2 * expected + copy);
    // The fit is read by the curves: another.
    set(&mut p, serde_json::json!({ "model": "v0_11" }));
    assert_eq!(p.data_uploads(), 3);
}

fn doc(patch: serde_json::Value) -> argentum_engine::contract::EditDocument {
    let mut p = Pipeline::new(Registry::new().with::<RmLocalTone>()).unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "rm_local_tone": patch })).unwrap())
        .unwrap();
    p.edit().unwrap()
}

#[test]
fn the_app_gets_the_map_by_slots_and_a_mask_alone_asks_for_it() {
    let registry = Registry::new().with::<RmLocalTone>();
    let (m, rgb) = (Measurements::default(), scene(400, 300));
    let input = MeasuredInput {
        key: 1,
        rgb: &rgb,
        anchor: anchor(0.0),
        laplacian: None,
    };
    let ask = |global: serde_json::Value, masks: &[serde_json::Value]| {
        let masks: Vec<_> = masks.iter().cloned().map(doc).collect();
        let params =
            app_params_measured(&registry, &doc(global.clone()), &masks, &m, &input).unwrap();
        let data = app_data_measured(&registry, &doc(global), &masks, &m, &input).unwrap();
        (params, data)
    };
    let (params, data) = ask(serde_json::json!({}), &[serde_json::json!({})]);
    assert!(params.iter().all(|v| *v == [0.0; 4]) && data.is_empty());
    assert_eq!(m.len(), 0);
    // A mask alone: the map, and the global sliders slot 0.
    let (params, data) = ask(
        serde_json::json!({}),
        &[serde_json::json!({ "shadows": 40 })],
    );
    assert_eq!(params.len(), 2);
    assert_eq!(params[0], [0.0; 4]);
    assert_eq!(params[1][0], 1.0, "a map is handed over");
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].0, "rm_local_tone");
    assert_eq!(data[0].1.len(), layout::GRIDS_AT + 4 * 400 * 300);
    assert_eq!(m.len(), 2, "the map and the measurement copy");
    // The edit's own sliders decide slot 0.
    let (own, _) = ask(
        serde_json::json!({ "shadows": -30, "highlights": 20 }),
        &[serde_json::json!({ "shadows": 40 })],
    );
    assert!((own[0][0] + 0.30).abs() < 1e-6 && (own[0][1] - 0.20).abs() < 1e-6);
}

#[test]
fn the_tool_declares_the_most_the_app_lays_out() {
    let pixel = <RmLocalTone as argentum_engine::Tool>::PIXEL.unwrap();
    assert_eq!(pixel.data, layout::LEN);
    assert_eq!(pixel.params, 2);
    let slots = argentum_engine::app_slots(&argentum_engine::standard());
    let mine = slots.iter().find(|s| s.tool == "rm_local_tone").unwrap();
    assert_eq!(mine.data.len(), layout::LEN);
    assert_eq!(mine.additive, vec![mine.slots.start]);
}

#[test]
fn the_budget_holds_two_photos_with_every_map_at_its_largest() {
    // The most one photo keeps: Local tone's map at the copy's largest (a square at
    // 512 px) and a rendered file's haze, the two larger measurements; Blacks and
    // Whites keep a few hundred bytes each.
    let bytes = |floats: usize| floats * std::mem::size_of::<f32>();
    // And the measurement copy they are laid out from, three planes of the same cells.
    let copy = 3 * bytes(argentum_engine::rm_local_tone::MAP_EDGE.pow(2));
    let photo = bytes(layout::LEN) + bytes(argentum_engine::rm_haze::layout::LEN) + copy;
    eprintln!("  one photo, every map at its largest: {photo} bytes");
    assert!(2 * photo <= argentum_engine::MEASURED_BUDGET_BYTES);
}

/// The map for `anchor` as the app asks for it, the data the tool hands over.
fn map_at(
    m: &Measurements,
    rgb: &Rgb,
    anchor: Anchor,
    laplacian: Option<&argentum_engine::HostLaplacian>,
) -> argentum_engine::Data {
    let registry = Registry::new().with::<RmLocalTone>();
    let input = MeasuredInput {
        key: 1,
        rgb,
        anchor,
        laplacian,
    };
    let mut got = app_data_measured(
        &registry,
        &doc(serde_json::json!({ "shadows": 40, "highlights": -30 })),
        &[],
        m,
        &input,
    )
    .unwrap();
    got.pop().expect("a map").1
}

/// While a slider is dragged the photo's last map stands in for one at the new
/// Exposure (what the render showed before), nothing is made or kept; the render that ends
/// the drag has its own, exactly; and the next drag reads the newest.
#[test]
fn a_drag_reads_the_last_map_and_the_render_after_it_its_own() {
    let (m, rgb) = (Measurements::default(), scene(400, 300));
    let at = |exposure: f32, drag: bool| Anchor {
        drag,
        ..anchor(exposure)
    };
    let first = map_at(&m, &rgb, at(0.0, false), None);
    assert_eq!(m.len(), 2, "the map and the measurement copy");
    let held = m.used_bytes();
    // Dragged to other Exposures: the same map, the same bytes, nothing made.
    for e in [0.4, 1.0, -1.5] {
        let got = map_at(&m, &rgb, at(e, true), None);
        assert!(Arc::ptr_eq(&got, &first), "Exposure {e}");
    }
    assert_eq!((m.len(), m.used_bytes()), (2, held));
    // The render that ends the drag is exact: the twin's map at that Exposure.
    let settled = map_at(&m, &rgb, at(1.0, false), None);
    assert!(!Arc::ptr_eq(&settled, &first));
    assert_eq!(*settled, twin(&rgb, false, 1.0, Fit::LATEST).gpu_data());
    assert_eq!(m.len(), 3);
    // The next drag reads the newest made, not the oldest, and not a hit's.
    let _ = map_at(&m, &rgb, at(0.0, false), None);
    let got = map_at(&m, &rgb, at(2.0, true), None);
    assert!(Arc::ptr_eq(&got, &settled));
    // Dragged with nothing kept: made, as a render of its own.
    let fresh = Measurements::default();
    let made = map_at(&fresh, &rgb, at(1.0, true), None);
    assert_eq!(*made, twin(&rgb, false, 1.0, Fit::LATEST).gpu_data());
    // A drag reads its own picture's maps only.
    let other = scene(400, 300);
    let registry = Registry::new().with::<RmLocalTone>();
    let input = MeasuredInput {
        key: 2,
        rgb: &other,
        anchor: at(5.0, true),
        laplacian: None,
    };
    let own = app_data_measured(
        &registry,
        &doc(serde_json::json!({ "shadows": 40 })),
        &[],
        &m,
        &input,
    )
    .unwrap();
    assert!(!Arc::ptr_eq(&own[0].1, &first) && !Arc::ptr_eq(&own[0].1, &settled));
}

/// The host's local Laplacian filter is the one that makes the map when it gives
/// a result, the CPU's when it gives none, and the map is the same either way.
#[test]
fn the_hosts_laplacian_filter_makes_the_map_when_it_gives_one() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let rgb = scene(400, 300);
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let host = move |logs: &[f32], w: usize, h: usize, levels: usize, sym: bool| {
        assert!(!sym);
        assert_eq!(
            levels,
            argentum_engine::rm_local_tone::laplacian_levels(w, h)
        );
        counted.fetch_add(1, Ordering::SeqCst);
        // Stands for the GPU's: the same values.
        Some(argentum_engine::rm_local_tone::laplacian_base(logs, w, h))
    };
    let declined = |_: &[f32], _: usize, _: usize, _: usize, _: bool| None;
    let cpu = map_at(&Measurements::default(), &rgb, anchor(0.0), None);
    let with_host = map_at(&Measurements::default(), &rgb, anchor(0.0), Some(&host));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(*cpu, *with_host);
    let fell_back = map_at(&Measurements::default(), &rgb, anchor(0.0), Some(&declined));
    assert_eq!(*cpu, *fell_back);
    // Kept: another tick asks the host for nothing.
    let m = Measurements::default();
    map_at(&m, &rgb, anchor(0.0), Some(&host));
    map_at(&m, &rgb, anchor(0.0), Some(&host));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// The measurement copy is made once for the photo and every tool is laid out from
/// it, whatever its anchor: Local tone at three Exposures and Dehaze together
/// reduce the picture once.
#[test]
fn the_tools_share_one_measurement_copy() {
    let (m, rgb) = (Measurements::default(), scene(1200, 800));
    let registry = Registry::new().with::<RmLocalTone>().with::<RmDehaze>();
    let edit = doc(serde_json::json!({ "shadows": 40 }));
    let _ = edit;
    for e in [0.0, 0.5, 1.0] {
        map_at(&m, &rgb, anchor(e), None);
    }
    let with_haze = {
        let mut p = Pipeline::new(Registry::new().with::<RmDehaze>()).unwrap();
        p.apply(
            &serde_json::from_value(serde_json::json!({ "rm_dehaze": { "dehaze": 30 } })).unwrap(),
        )
        .unwrap();
        p.edit().unwrap()
    };
    let input = MeasuredInput {
        key: 1,
        rgb: &rgb,
        anchor: anchor(0.0),
        laplacian: None,
    };
    let data = app_data_measured(&registry, &with_haze, &[], &m, &input).unwrap();
    assert_eq!(data.len(), 1);
    // Three maps, one haze, one copy of the picture: 2.1 MB (512 x 341 x 3 floats).
    assert_eq!(m.len(), 5);
    let (w, h) = LocalTone::map_size(1200, 800);
    let copy = 3 * w * h * 4;
    let maps = 3 * 4 * (layout::GRIDS_AT + 4 * w * h);
    let haze = 4 * data[0].1.len();
    assert_eq!(m.used_bytes(), copy + maps + haze);
}

/// What a tick costs the host's thread at 6960x4640, on the CPU: the first
/// measurement of a photo (the copy, then the map), the tick that moves Exposure
/// while dragged, the one that ends the drag, and Dehaze beside them. Run with
/// `cargo test --profile measure --test rm_local_tone_tool -- --ignored --nocapture`.
#[test]
#[ignore = "timing; run by hand"]
fn what_a_measured_tick_costs_at_full_size() {
    use std::time::Instant;
    let (w, h) = (6960usize, 4640usize);
    let pixels = (0..w * h)
        .map(|i| {
            let v = 0.004 + 0.9 * ((i % w) as f32 / w as f32).powi(2);
            [v, v * 0.9, v * 0.8]
        })
        .collect();
    let rgb = Rgb::new(w, h, pixels);
    let m = Measurements::default();
    let registry = Registry::new().with::<RmLocalTone>().with::<RmDehaze>();
    let edit = {
        let mut p =
            Pipeline::new(Registry::new().with::<RmLocalTone>().with::<RmDehaze>()).unwrap();
        p.apply(
            &serde_json::from_value(serde_json::json!({
                "rm_local_tone": { "shadows": 40, "highlights": -30 },
                "rm_dehaze": { "dehaze": 30 }
            }))
            .unwrap(),
        )
        .unwrap();
        p.edit().unwrap()
    };
    let tick = |exposure: f32, drag: bool| {
        let input = MeasuredInput {
            key: 1,
            rgb: &rgb,
            anchor: Anchor {
                drag,
                ..anchor(exposure)
            },
            laplacian: None,
        };
        let started = Instant::now();
        app_data_measured(&registry, &edit, &[], &m, &input).unwrap();
        started.elapsed().as_secs_f64() * 1e3
    };
    println!("first render (copy, map, haze): {:.1} ms", tick(0.0, false));
    for e in [0.2, 0.4, 0.6] {
        println!("dragged tick at Exposure {e}: {:.2} ms", tick(e, true));
    }
    println!("tick that ends the drag: {:.1} ms", tick(0.6, false));
    println!("held: {} bytes", m.used_bytes());
}
