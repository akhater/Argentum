//! What a scene tone slider ported from Camera Raw's measurements for new edits changes,
//! run by hand: it reads local RAWs and RAWmakase's Camera Raw references.
//!
//! `AG_SLIDER` names the slider (`dehaze`, `blacks`, `whites`). Two measurements:
//!
//! - `against_todays_render`: `AG_RAWS` (`;`-separated), rendered as the app exports
//!   them at `AG_WIDTH` (1600 by default) at each of the slider's states, once as an
//!   edit made before the rule (RapidRAW's) and once as a new edit, compared pixel by
//!   pixel in CIEDE2000, with the share of pixels each render takes below L* 2 and
//!   above L* 98.
//!   `AG_PRESET=<file.rrpreset>|<preset name>` or `AG_PRESET=<file.xmp>` renders that
//!   preset's edit (its LUT too) instead of the slider's states, old against new;
//!   `AG_BEFORE=blacks` takes the blacks rule for "today" (Blacks against the white
//!   roll rule);
//!   `AG_PRESET=auto` each photo's Auto Adjust edit. With `AG_REVALUE=0,4,8` the new
//!   render also takes the preset with its slider at each of those values, against
//!   today's render of the preset as it is: what to re-value it to.
//!   For Whites it also prints how far a thumbnail, the preview and an export read
//!   apart, and with `AG_DIAGNOSE` only where the pixels +50 and +100 newly take to
//!   white sit (tone against gamut).
//! - `against_camera_raw`: `AG_PROBES`, a folder holding RAWmakase's `tests/corpus`
//!   (`camera-raw/scene-probes.json`, Camera Raw 18.7's renders of its probes, and
//!   `scene-probes/scene*.dng`). Each case of the slider is rendered both ways and
//!   scored as RAWmakase's `tests/color/scene_probes.rs` scores it: the mean error, in
//!   stops, of the setting's effect, `log2(case / default)` of each block's (scene
//!   probes) or patch's (ramps) value, against Camera Raw's. Camera Raw's numbers are
//!   its scene stage, before the profile's tone curve, so the app's render is read back
//!   through the inverse of its plain tone mapper (no profile curve). Dehaze reads the
//!   scene probes; Blacks the two black ramps and Whites the three white ramps,
//!   rebuilt as linear pictures of neutral patches as their
//!   `scene_probes_do_not_regress` builds them, at the sensor white their baseline
//!   exposure gives. A ramp patch the app renders at display white cannot be read back,
//!   so the read-back columns leave out patches at 0.95 or brighter in either render
//!   (the twin's column keeps them).
//! - `mask_tone_against_todays_render`: `AG_RAWS` as above, what Camera Raw's mask
//!   curve (`local_tone::mask_tone`) changes for a whole-frame mask's Shadows or
//!   Highlights at ±25, ±50 and ±75 with the global sliders at 0. Such a mask hands
//!   the shader its value as the global slider would (influence 1), so it is rendered
//!   as that global value before and as the curved value after.
//! - `blacks_and_dehaze_across_sizes`: `AG_RAWS` as above, how far a thumbnail's and
//!   the preview's Blacks keys and haze sit from the export's, and what that moves.
//!
//! ```bash
//! AG_SLIDER=dehaze AG_RAWS="a.CR3;b.CR2" cargo test --lib scene_tone_measure -- --ignored --nocapture
//! AG_SLIDER=blacks AG_PROBES=<rawmakase>/tests/corpus cargo test --lib scene_tone_measure -- --ignored --nocapture
//! ```

use std::path::Path;
use std::sync::Arc;

use argentum_engine::colour::{delta_e2000, lab, srgb_decode};
use image::DynamicImage;
use serde_json::{Value, json};

use super::render_check::{device, open};
use crate::image_processing::AllAdjustments;

/// A slider whose new edits take a rule fitted to Camera Raw.
#[derive(Clone, Copy, Debug)]
enum Slider {
    Dehaze,
    Blacks,
    Whites,
}

impl Slider {
    fn from_env() -> Self {
        match std::env::var("AG_SLIDER").as_deref() {
            Ok("dehaze") | Err(_) => Slider::Dehaze,
            Ok("blacks") => Slider::Blacks,
            Ok("whites") => Slider::Whites,
            Ok(other) => panic!("AG_SLIDER={other}: one of dehaze, blacks, whites"),
        }
    }

    /// The app's word for it in an edit.
    fn key(self) -> &'static str {
        match self {
            Slider::Dehaze => "dehaze",
            Slider::Blacks => "blacks",
            Slider::Whites => "whites",
        }
    }

    /// Camera Raw's word for it in the probe cases.
    fn camera_raw(self) -> &'static str {
        match self {
            Slider::Dehaze => "Dehaze",
            Slider::Blacks => "Blacks2012",
            Slider::Whites => "Whites2012",
        }
    }

    /// The probes Camera Raw's cases of it were rendered on.
    fn probes(self) -> &'static [&'static str] {
        match self {
            Slider::Dehaze => &["scene1", "scene3", "scene4"],
            Slider::Blacks => &["black-8", "black-4"],
            Slider::Whites => &["white+0", "white+2", "white+4"],
        }
    }

    /// The states compared on photos.
    fn states(self) -> &'static [i32] {
        match self {
            Slider::Dehaze => &[-100, -50, -25, 25, 50, 100],
            Slider::Blacks => &[-100, -50, -25, -15, 25, 50],
            Slider::Whites => &[-50, -15, 0, 15, 30, 50, 100],
        }
    }

    /// The rule's scene stage on `picture` (linear, as decoded) at `value`, by its CPU
    /// twin: what the app's shader hands on from its local tone anchor for an edit
    /// with no profile, white balance or Exposure, at sensor white `sensor` (log2).
    fn twin(
        self,
        picture: &image::Rgb32FImage,
        value: f64,
        sensor: f32,
        white: f32,
    ) -> image::Rgb32FImage {
        use argentum_engine::colour::{PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, mul};
        use argentum_engine::rm_haze::{Dehazing, Haze};
        use argentum_engine::rm_local_tone::LocalTone;
        let (w, h) = (picture.width() as usize, picture.height() as usize);
        let pro =
            |x: usize, y: usize| mul(SRGB_TO_PROPHOTO, picture.get_pixel(x as u32, y as u32).0);
        let channel = |k: usize| LocalTone::reduce(w, h, |x, y| pro(x, y)[k]);
        let ((r, cw, chh), (g, ..), (b, ..)) = (channel(0), channel(1), channel(2));
        let copy: Vec<[f32; 3]> = (0..cw * chh).map(|i| [r[i], g[i], b[i]]).collect();
        let s = value as f32 / 100.0;
        let each = |f: &dyn Fn([f32; 3], u32, u32) -> [f32; 3]| {
            image::ImageBuffer::from_fn(picture.width(), picture.height(), |x, y| {
                image::Rgb(mul(PROPHOTO_TO_SRGB, f(pro(x as usize, y as usize), x, y)))
            })
        };
        match self {
            Slider::Dehaze => {
                let haze = Haze::new(&copy, cw, chh, false);
                let dehazing = Dehazing::new(&haze, [w, h], 0.0);
                each(&|p, x, y| dehazing.at(p, s, [x as f32, y as f32], 1.0))
            }
            Slider::Blacks => {
                use argentum_engine::rm_blacks::{Blacks, Keys};
                use argentum_engine::rm_whites::{DefaultWhite, Measures, luminance};
                let lum: Vec<f32> = copy.iter().map(|p| luminance(*p)).collect();
                let measures = Measures::of(&copy, &lum, cw, chh, sensor);
                let white = DefaultWhite::new(measures, 0.0, 0.0);
                let blacks = Blacks::rolled(Keys::of(&copy), 0.0, 0.0, &white);
                each(&|p, _, _| if s < 0.0 { blacks.at(p, s) } else { p })
            }
            Slider::Whites => {
                use argentum_engine::rm_whites::{Measures, Whites, luminance};
                let lum: Vec<f32> = copy.iter().map(|p| luminance(*p)).collect();
                let whites =
                    Whites::new(Measures::of(&copy, &lum, cw, chh, sensor), 0.0, 0.0, white);
                each(&|p, _, _| if s > 0.0 { whites.at(p, s) } else { p })
            }
        }
    }

    /// Renders `adjustments` by the rule (`true`) or RapidRAW's.
    fn by_rule(self, adjustments: &mut AllAdjustments, rule: bool) {
        let flag = match self {
            Slider::Dehaze => &mut adjustments.global.ag_local_tone.dehaze,
            Slider::Blacks => &mut adjustments.global.ag_local_tone.blacks,
            Slider::Whites => &mut adjustments.global.ag_local_tone.whites,
        };
        // A new edit's flag is on, but for positive Blacks and negative Whites, which
        // stay RapidRAW's.
        if rule && matches!(self, Slider::Dehaze) {
            assert_eq!(*flag, 1, "a new edit's");
        }
        // With `AG_BEFORE=blacks`, today is the blacks rule (its default black alone)
        // and the rule is the white roll rule's.
        let before = std::env::var("AG_BEFORE").is_ok_and(|b| b == "blacks");
        *flag = match (rule, *flag, self) {
            (true, flag, _) => flag,
            (false, 0, _) => 0,
            (false, _, Slider::Blacks) if before => 1,
            (false, _, _) => 0,
        };
    }
}

/// A render of `image` with the edit `js`, as the app exports it; `plain` reads it
/// through the plain tone mapper, with no profile curve.
fn render(
    ctx: &crate::image_processing::GpuContext,
    image: &DynamicImage,
    shot: crate::as_shot::AsShot,
    js: &Value,
    pick: impl FnOnce(&mut AllAdjustments),
    plain: bool,
) -> image::Rgb32FImage {
    // No photo: the latest rule, whatever sidecar the RAW has beside it.
    let mut adjustments = crate::image_processing::get_all_adjustments_from_json(
        js,
        true,
        shot,
        Default::default(),
        None,
    );
    if plain {
        adjustments.global.raw_tone_mode = 0;
        adjustments.global.tonemapper_mode = 0;
    }
    pick(&mut adjustments);
    let lut = js["lutPath"]
        .as_str()
        .filter(|p| !p.is_empty())
        .map(|p| Arc::new(crate::lut_processing::parse_lut_file(p).expect("the edit's LUT reads")));
    crate::mods::export_precision::render_high_precision(
        ctx,
        image,
        crate::gpu_processing::RenderRequest {
            adjustments,
            mask_bitmaps: &[],
            lut,
            roi: None,
        },
    )
    .expect("renders")
    .to_rgb32f()
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p) as usize]
}

/// The edit `AG_PRESET` names (`<file.rrpreset>|<preset name>`), if it is set.
fn preset_from_env() -> Option<(String, Value)> {
    let spec = std::env::var("AG_PRESET").ok().filter(|s| s != "auto")?;
    // A Lightroom preset, as the app imports it.
    if spec.to_ascii_lowercase().ends_with(".xmp") {
        let xmp = std::fs::read_to_string(&spec).expect("the preset file");
        let preset = crate::preset_converter::convert_xmp_to_preset(&xmp).expect("converts");
        return Some((preset.name, preset.adjustments));
    }
    let (file, name) = spec.split_once('|').expect("AG_PRESET=<file>|<name>");
    let all: Value =
        serde_json::from_slice(&std::fs::read(file).expect("the preset file")).expect("json");
    fn find(node: &Value, name: &str) -> Option<Value> {
        if !node.is_object() {
            return None;
        }
        if node["name"] == name && node["adjustments"].is_object() {
            return Some(node["adjustments"].clone());
        }
        let children = ["presets", "children"]
            .iter()
            .flat_map(|k| node[*k].as_array().into_iter().flatten());
        let wrapped = ["folder", "preset"].iter().map(|k| &node[*k]);
        children.chain(wrapped).find_map(|child| find(child, name))
    }
    let edit = find(&all, name).unwrap_or_else(|| panic!("no preset {name} in {file}"));
    Some((name.to_string(), edit))
}

#[test]
#[ignore = "reads RAW files; run by hand"]
fn against_todays_render() {
    let slider = Slider::from_env();
    let raws = std::env::var("AG_RAWS").expect("set AG_RAWS");
    let long: u32 = std::env::var("AG_WIDTH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1600);
    let preset = preset_from_env();
    let auto = std::env::var("AG_PRESET").is_ok_and(|s| s == "auto");
    let ctx = device();
    println!(
        "photo | {} | mean | p95 | p99 | max | share > 2 | L*<2 today | L*<2 rule | L*>98 today | L*>98 rule | at white today | at white rule | Camera Raw at white",
        slider.key()
    );
    for path in raws.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let photo = open(path);
        let image = crate::image_processing::downscale_f32_image(&photo.full, long, long);
        if matches!(slider, Slider::Whites) {
            whites_across_sizes(&photo, path);
            if std::env::var("AG_DIAGNOSE").is_ok() {
                println!("{path}:");
                for value in [50.0, 100.0] {
                    whites_diagnose(&ctx, &image, photo.shot, value);
                }
                continue;
            }
        }
        let labs = |rendered: image::Rgb32FImage| -> Vec<[f64; 3]> {
            rendered
                .pixels()
                .map(|p| lab(p.0.map(|v| srgb_decode(v.clamp(0.0, 1.0)))))
                .collect()
        };
        let name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let revalue: Vec<f64> = std::env::var("AG_REVALUE")
            .ok()
            .map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect())
            .unwrap_or_default();
        let edits: Vec<(String, Value)> = match &preset {
            Some((name, edit)) => std::iter::once((name.clone(), edit.clone()))
                .chain(revalue.iter().map(|v| {
                    let mut moved = edit.clone();
                    moved[slider.key()] = json!(v);
                    (format!("{name} as {v:+}"), moved)
                }))
                .collect(),
            None if auto => {
                let edit = crate::image_processing::auto_results_to_json(
                    &crate::image_processing::perform_auto_analysis(&photo.full),
                );
                vec![(
                    format!("auto {:+.1}", edit["blacks"].as_f64().unwrap_or(0.0)),
                    edit,
                )]
            }
            None => slider
                .states()
                .iter()
                .map(|v| (format!("{v:+}"), json!({ slider.key(): v })))
                .collect(),
        };
        // The share of a render's pixels at the top 8-bit step in a channel.
        let at_white = |rendered: &image::Rgb32FImage| {
            let top = 1.0 - 0.5 / 255.0;
            100.0
                * rendered
                    .pixels()
                    .filter(|p| p.0.iter().any(|v| *v >= top))
                    .count() as f64
                / f64::from(rendered.width() * rendered.height())
        };
        for (label, js) in &edits {
            // A re-valued preset against today's render of the preset as it is.
            let as_it_is = &edits[0].1;
            let today_js = if label.contains(" as ") { as_it_is } else { js };
            let today = render(
                &ctx,
                &image,
                photo.shot,
                today_js,
                |a| slider.by_rule(a, false),
                false,
            );
            let rule = render(
                &ctx,
                &image,
                photo.shot,
                js,
                |a| slider.by_rule(a, true),
                false,
            );
            let (white_today, white_rule) = (at_white(&today), at_white(&rule));
            let (today, rule) = (labs(today), labs(rule));
            let mut de: Vec<f64> = today
                .iter()
                .zip(&rule)
                .map(|(a, b)| delta_e2000(*a, *b))
                .collect();
            let over = de.iter().filter(|d| **d > 2.0).count() as f64 / de.len() as f64;
            let crushed = |labs: &[[f64; 3]]| {
                100.0 * labs.iter().filter(|l| l[0] < 2.0).count() as f64 / labs.len() as f64
            };
            let (crushed_today, crushed_rule) = (crushed(&today), crushed(&rule));
            let clipped = |labs: &[[f64; 3]]| {
                100.0 * labs.iter().filter(|l| l[0] > 98.0).count() as f64 / labs.len() as f64
            };
            let (clipped_today, clipped_rule) = (clipped(&today), clipped(&rule));
            let camera_raw = match slider {
                Slider::Whites if js["whites"].as_f64().is_some_and(|w| w > 0.0) => {
                    format!("{:.2}%", camera_raw_clipped(&image, photo.shot, js))
                }
                _ => String::new(),
            };
            let mean = de.iter().sum::<f64>() / de.len() as f64;
            de.sort_by(f64::total_cmp);
            println!(
                "{name} | {label} | {mean:.2} | {:.2} | {:.2} | {:.2} | {:.1}% | {crushed_today:.2}% | {crushed_rule:.2}% | {clipped_today:.2}% | {clipped_rule:.2}% | {white_today:.2}% | {white_rule:.2}% | {camera_raw}",
                percentile(&de, 0.95),
                percentile(&de, 0.99),
                de[de.len() - 1],
                over * 100.0,
            );
        }
    }
}

/// The Whites +100 shares a thumbnail, the preview (1600 px, a copy of the full picture
/// the input stage keeps) and an export (the full picture) of a photo read: the most
/// they move a value apart, in stops. A thumbnail of the open photo measures on the full
/// picture; one of another photo (720 px) on its own.
fn whites_across_sizes(photo: &super::render_check::Photo, path: &str) {
    let js = json!({ "whites": 100 });
    let all = crate::image_processing::get_all_adjustments_from_json(
        &js,
        true,
        photo.shot,
        Default::default(),
        None,
    );
    let shares = |image: &DynamicImage, picture: Option<u64>| {
        crate::mods::whites::prepare(image, picture, &all)
            .expect("shares")
            .data
            .clone()
    };
    let small = |long: u32| crate::image_processing::downscale_f32_image(&photo.full, long, long);
    let export = shares(&photo.full, None);
    let elsewhere = shares(&small(720), Some(1));
    let transform = crate::mods::cache_key::preview_transform_hash(path, &js);
    super::input_stage::keep_full_picture(path, transform, || Arc::new(photo.full.clone()));
    let preview = shares(&small(1600), Some(transform));
    let key = super::input_stage::photo_key_of(path, &js);
    let open = crate::mods::whites::rendering_photo(key, || shares(&small(720), Some(2)));
    let worst = crate::mods::whites::tests::worst_stops;
    println!(
        "{path}: Whites +100 against the export: preview {:.5} EV, thumbnail of the open photo {:.5} EV, of another {:.5} EV",
        worst(&preview, &export),
        worst(&open, &export),
        worst(&elsewhere, &export),
    );
}

/// Where the pixels Whites newly takes to the top 8-bit step sit, for `AG_DIAGNOSE`:
/// those a render at `value` has at white and one at Whites 0 does not, split by
/// whether Camera Raw takes them to 1 too, whether their brightest channel at the
/// anchor reaches the white, and by `x / W` against Camera Raw's default `d`.
fn whites_diagnose(
    ctx: &crate::image_processing::GpuContext,
    image: &DynamicImage,
    shot: crate::as_shot::AsShot,
    value: f64,
) {
    let js = json!({ "whites": value });
    let all = crate::image_processing::get_all_adjustments_from_json(
        &js,
        true,
        shot,
        Default::default(),
        None,
    );
    let s = (all.global.whites * 0.4).min(1.0);
    let white = crate::mods::whites::rendering_white(&all.global);
    let response = crate::mods::whites::response(image, None, &all).expect("a response");
    let to_anchor = super::local_tone::anchor(&all.global);
    let top = 1.0 - 0.5 / 255.0;
    let at_white = |p: &image::Rgb<f32>| p.0.iter().any(|v| *v >= top);
    let zero = render(ctx, image, shot, &json!({ "whites": 0 }), |_| {}, false);
    let lifted = render(ctx, image, shot, &js, |_| {}, false);
    let picture = image.to_rgb32f();
    let band = |v: f32| -> usize {
        [0.5f32, 0.7, 0.8, 0.9, 0.95, 1.0]
            .iter()
            .position(|b| v < *b)
            .unwrap_or(6)
    };
    let mut new = 0usize;
    let mut camera_raw_too = 0usize;
    let mut channel_at_white = 0usize;
    let mut grid = [[0usize; 7]; 7];
    let mut saturation = Vec::new();
    for ((p, z), l) in picture.pixels().zip(zero.pixels()).zip(lifted.pixels()) {
        if at_white(z) || !at_white(l) {
            continue;
        }
        new += 1;
        let pro = argentum_engine::colour::mul(
            argentum_engine::colour::SRGB_TO_PROPHOTO,
            (to_anchor * glam::Vec3::from_array(p.0)).to_array(),
        );
        let hi = pro[0].max(pro[1]).max(pro[2]);
        let lo = pro[0].min(pro[1]).min(pro[2]).max(1e-6);
        if response.camera_raw(s, hi) >= 0.999 {
            camera_raw_too += 1;
            continue;
        }
        let out = response.at([hi; 3], s)[0];
        if out >= 0.99 * white {
            channel_at_white += 1;
        }
        grid[band(hi / white)][band(response.camera_raw(0.0, hi))] += 1;
        saturation.push(hi / lo);
    }
    let n = f64::from(picture.width() * picture.height());
    saturation.sort_by(f32::total_cmp);
    let median = saturation.get(saturation.len() / 2).copied().unwrap_or(0.0);
    println!(
        "  Whites {value:+}: newly at white {:.2}% of the picture; Camera Raw takes {:.2}% of the picture to 1 there too; of the rest {:.2}% reach 0.99 W in their brightest channel, median brightest/darkest channel {median:.2}",
        100.0 * new as f64 / n,
        100.0 * camera_raw_too as f64 / n,
        100.0 * channel_at_white as f64 / n,
    );
    println!(
        "  x/W (rows) against Camera Raw's default d (columns), % of the picture; bands <0.5 <0.7 <0.8 <0.9 <0.95 <1 >=1"
    );
    for (i, row) in grid.iter().enumerate() {
        let cells: Vec<String> = row
            .iter()
            .map(|c| format!("{:.2}", 100.0 * *c as f64 / n))
            .collect();
        println!("    x/W band {i}: {}", cells.join(" "));
    }
}

/// The share of `image`'s pixels Camera Raw takes to white with the edit `js`: those
/// whose brightest channel its curve, at the photo's measures, takes to 1 (the
/// rule's CPU twin, `Whites::camera_raw`).
fn camera_raw_clipped(image: &DynamicImage, shot: crate::as_shot::AsShot, js: &Value) -> f64 {
    let all = crate::image_processing::get_all_adjustments_from_json(
        js,
        true,
        shot,
        Default::default(),
        None,
    );
    let s = (all.global.whites * 0.4).min(1.0);
    let response = crate::mods::whites::response(image, None, &all).expect("a response");
    let to_anchor = super::local_tone::anchor(&all.global);
    let picture = image.to_rgb32f();
    let clipped = picture
        .pixels()
        .filter(|p| {
            let pro = argentum_engine::colour::mul(
                argentum_engine::colour::SRGB_TO_PROPHOTO,
                (to_anchor * glam::Vec3::from_array(p.0)).to_array(),
            );
            let hi = pro[0].max(pro[1]).max(pro[2]);
            response.camera_raw(s, hi) >= 0.999
        })
        .count();
    100.0 * clipped as f64 / f64::from(picture.width() * picture.height())
}

/// Linear from a display value of the plain tone mapper (shader.wgsl's chain for a
/// RAW with tone mapper 0 and no profile curve: sRGB, a 1.1 gamma, then 75% of a
/// smoothstep).
fn plain_untone(out: f32) -> f32 {
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        let s = mid;
        let v = s + (s * s * (3.0 - 2.0 * s) - s) * 0.75;
        if v < out {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    srgb_decode((0.5 * (lo + hi)).powf(1.1))
}

/// How a probe is laid out, and so measured.
enum Probe {
    /// A committed probe DNG, measured as blocks (across, down) of luminance.
    Scene { blocks: [u32; 2] },
    /// Neutral patches on a background (their scene-tone-tables.py `Grid`), each
    /// measured as the mean of its channels inside an inset.
    Ramp {
        values: Vec<f32>,
        cols: u32,
        patch: u32,
        gap: u32,
        margin: u32,
        inset: u32,
    },
}

impl Probe {
    fn of(json: &Value) -> Self {
        if let Some(blocks) = json["blocks"].as_array() {
            return Probe::Scene {
                blocks: [
                    blocks[0].as_u64().unwrap() as u32,
                    blocks[1].as_u64().unwrap() as u32,
                ],
            };
        }
        let grid = &json["grid"];
        let at = |k: &str| grid[k].as_u64().unwrap() as u32;
        Probe::Ramp {
            values: json["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap() as f32)
                .collect(),
            cols: at("cols"),
            patch: at("patch"),
            gap: at("gap"),
            margin: at("margin"),
            inset: at("inset"),
        }
    }

    /// Where patch `i` starts (their `Grid::position`).
    fn position(&self, i: usize) -> (u32, u32) {
        let Probe::Ramp {
            cols,
            patch,
            gap,
            margin,
            ..
        } = self
        else {
            unreachable!()
        };
        let (r, c) = (i as u32 / cols, i as u32 % cols);
        (margin + c * (patch + gap), margin + r * (patch + gap))
    }

    /// A ramp as a linear picture (their `scene_probes_do_not_regress`).
    fn picture(&self, background: f32) -> image::Rgb32FImage {
        let Probe::Ramp {
            values,
            cols,
            patch,
            gap,
            margin,
            ..
        } = self
        else {
            unreachable!()
        };
        let rows = (values.len() as u32).div_ceil(*cols);
        let w = 2 * margin + cols * patch + (cols - 1) * gap;
        let h = 2 * margin + rows * patch + (rows - 1) * gap;
        let mut out =
            image::ImageBuffer::from_pixel(w + w % 2, h + h % 2, image::Rgb([background; 3]));
        for (i, v) in values.iter().enumerate() {
            let (x0, y0) = self.position(i);
            for y in y0..y0 + patch {
                for x in x0..x0 + patch {
                    out.put_pixel(x, y, image::Rgb([*v; 3]));
                }
            }
        }
        out
    }

    /// The probe's values in a linear picture.
    fn measure(&self, picture: &image::Rgb32FImage) -> Vec<f64> {
        match self {
            Probe::Scene { blocks } => block_luminance_linear(picture, *blocks),
            Probe::Ramp {
                values,
                patch,
                inset,
                ..
            } => (0..values.len())
                .map(|i| {
                    let (x0, y0) = self.position(i);
                    let side = patch - 2 * inset;
                    let mut sum = 0f64;
                    for y in y0 + inset..y0 + inset + side {
                        for x in x0 + inset..x0 + inset + side {
                            let p = picture.get_pixel(x, y).0;
                            sum += f64::from(p[0] + p[1] + p[2]) / 3.0;
                        }
                    }
                    sum / f64::from(side * side)
                })
                .collect(),
        }
    }

    /// The probe's values in a render through the plain tone mapper.
    fn measure_plain(&self, render: &image::Rgb32FImage) -> Vec<f64> {
        let linear = image::ImageBuffer::from_fn(render.width(), render.height(), |x, y| {
            image::Rgb(render.get_pixel(x, y).0.map(plain_untone))
        });
        self.measure(&linear)
    }
}

/// Mean luminance of each of `blocks` of a linear picture.
fn block_luminance_linear(picture: &image::Rgb32FImage, blocks: [u32; 2]) -> Vec<f64> {
    let render = picture;
    let (bw, bh) = (render.width() / blocks[0], render.height() / blocks[1]);
    let mut out = Vec::new();
    for by in 0..blocks[1] {
        for bx in 0..blocks[0] {
            let mut sum = 0f64;
            for y in by * bh..(by + 1) * bh {
                for x in bx * bw..(bx + 1) * bw {
                    let p = render.get_pixel(x, y).0;
                    sum += f64::from(0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]);
                }
            }
            out.push(sum / f64::from(bw * bh));
        }
    }
    out
}

/// RAWmakase's `errors(..).effect`: blocks darker than 1/4096 in any render, or
/// that Camera Raw renders at 0.9 or brighter, are left out; with `read`, the two
/// renders read back through the display, also those either renders at 0.95 or
/// brighter (display white, which no read-back undoes); and with `shoulder`, those
/// Camera Raw's default renders at it or brighter. The mean, and over how many.
fn effect_error(
    ours: &[f64],
    ours0: &[f64],
    cr: &[f64],
    cr0: &[f64],
    read: Option<(&[f64], &[f64])>,
    shoulder: f64,
) -> (f64, usize) {
    let e: Vec<f64> = (0..ours.len())
        .filter(|&i| {
            [ours[i], cr[i], ours0[i], cr0[i]]
                .iter()
                .all(|&v| v > 1.0 / 4096.0)
                && cr[i].max(cr0[i]) < 0.9
                && read.is_none_or(|(a, b)| a[i].max(b[i]) < 0.95)
                && cr0[i] < shoulder
        })
        .map(|i| ((ours[i] / ours0[i]).log2() - (cr[i] / cr0[i]).log2()).abs())
        .collect();
    assert!(!e.is_empty(), "no blocks to compare");
    (e.iter().sum::<f64>() / e.len() as f64, e.len())
}

#[test]
#[ignore = "reads RAWmakase's Camera Raw references; run by hand"]
fn against_camera_raw() {
    let slider = Slider::from_env();
    let corpus = std::path::PathBuf::from(std::env::var("AG_PROBES").expect("set AG_PROBES"));
    let refs: Value = serde_json::from_slice(
        &std::fs::read(corpus.join("camera-raw/scene-probes.json")).expect("scene-probes.json"),
    )
    .expect("json");
    let ctx = device();

    let cases = refs["cases"].as_object().expect("cases");
    // The app's render is read back through the inverse of its plain tone mapper;
    // the chain after the scene stage also scales each colour by a gain of its own,
    // which a block's effect (a ratio) mostly cancels. The rule's CPU twin, which
    // stops at the scene stage, says how much is left: its column and the rule's
    // read-back must agree.
    // Where Camera Raw's default curve starts to roll its highlights off toward white
    // (Whites below it follows the scene value; above it, Camera Raw's own default
    // look, which the app does not take).
    const SHOULDER: f64 = 0.5;
    println!(
        "case | settings | RapidRAW (today) | the rule (new edits) | rule's CPU twin | twin on the rule's patches | rule below the shoulder | EV (patches)"
    );
    let (mut sum_today, mut sum_rule, mut n) = (0.0, 0.0, 0);
    let mut worst_read_back = 0f64;
    for &name in slider.probes() {
        let json = &refs["probes"][name];
        let probe = Probe::of(json);
        // The sensor's white Whites follows: a ramp's is its baseline exposure.
        let mut sensor = json["baseline_exposure"].as_f64().unwrap_or(0.0) as f32;
        let (full, shot) = match &probe {
            Probe::Scene { .. } => {
                let photo = open(
                    &corpus
                        .join(json["file"].as_str().unwrap())
                        .to_string_lossy(),
                );
                sensor = crate::mods::whites::sensor_white(&photo.shot);
                (photo.full, photo.shot)
            }
            Probe::Ramp { .. } => (
                DynamicImage::ImageRgb32F(
                    probe.picture(json["background"].as_f64().unwrap() as f32),
                ),
                crate::as_shot::AsShot::reference(),
            ),
        };
        let decoded = full.to_rgb32f();
        let twin0 = probe.measure(&decoded);
        let cr_values = |case: &Value| -> Vec<f64> {
            case["camera_raw"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect()
        };
        let cr0 = cr_values(&cases[&format!("{name}/default")]);
        let plain0 = probe.measure_plain(&render(&ctx, &full, shot, &json!({}), |_| {}, true));
        // The white the plain read-back renders reaches (mods/whites.rs).
        let white = {
            let mut plain = crate::image_processing::get_all_adjustments_from_json(
                &json!({}),
                true,
                shot,
                Default::default(),
                None,
            );
            plain.global.raw_tone_mode = 0;
            plain.global.tonemapper_mode = 0;
            crate::mods::whites::rendering_white(&plain.global)
        };
        for (case_name, case) in cases
            .iter()
            .filter(|(k, _)| k.starts_with(&format!("{name}/")))
        {
            let settings = case["settings"].as_object().unwrap();
            let Some(value) = settings.get(slider.camera_raw()) else {
                continue;
            };
            assert_eq!(settings.len(), 1, "{case_name}: one slider");
            let value: f64 = value.as_str().unwrap().parse().unwrap();
            // Negative Whites stays RapidRAW's: nothing of this rule to measure.
            if matches!(slider, Slider::Whites) && value < 0.0 {
                continue;
            }
            let js = json!({ slider.key(): value });
            let ramp = matches!(probe, Probe::Ramp { .. });
            let at = |rule: bool| {
                probe.measure_plain(&render(
                    &ctx,
                    &full,
                    shot,
                    &js,
                    |a| {
                        slider.by_rule(a, rule);
                        if ramp {
                            a.global.ag_local_tone.sensor_white = sensor;
                        }
                    },
                    true,
                ))
            };
            let (today, rule) = (at(false), at(true));
            let twin = probe.measure(&slider.twin(&decoded, value, sensor, white));
            let cr = cr_values(case);
            let all = f64::INFINITY;
            let ((t, tn), (r, rn), (c, cn), (cr_, _), (rs, rsn)) = (
                effect_error(&today, &plain0, &cr, &cr0, Some((&today, &plain0)), all),
                effect_error(&rule, &plain0, &cr, &cr0, Some((&rule, &plain0)), all),
                effect_error(&twin, &twin0, &cr, &cr0, None, all),
                effect_error(&twin, &twin0, &cr, &cr0, Some((&rule, &plain0)), all),
                effect_error(&rule, &plain0, &cr, &cr0, Some((&rule, &plain0)), SHOULDER),
            );
            if std::env::var("AG_VERBOSE").is_ok() {
                for i in 0..cr.len() {
                    println!(
                        "  {i} | default {:.4} | Camera Raw {:+.3} EV | rule {:+.3} EV | twin {:+.3} EV",
                        cr0[i],
                        (cr[i] / cr0[i]).log2(),
                        (rule[i] / plain0[i]).log2(),
                        (twin[i] / twin0[i]).log2(),
                    );
                }
            }
            // Positive Blacks stays RapidRAW's: the twin has nothing to say there.
            if !(matches!(slider, Slider::Blacks) && value > 0.0) {
                worst_read_back = worst_read_back.max((r - cr_).abs());
            }
            println!(
                "{case_name} | {} {value:+} | {t:.4} ({tn}) | {r:.4} ({rn}) | {c:.4} ({cn}) | {cr_:.4} | {rs:.4} ({rsn})",
                slider.camera_raw()
            );
            sum_today += t;
            sum_rule += r;
            n += 1;
        }
    }
    assert!(n > 0, "no Camera Raw case for {}", slider.camera_raw());
    println!(
        "mean of {n} cases | | {:.4} | {:.4}",
        sum_today / f64::from(n),
        sum_rule / f64::from(n)
    );
    println!("read-back against the twin: within {worst_read_back:.4} EV");
}

#[test]
#[ignore = "reads RAW files; run by hand"]
fn mask_tone_against_todays_render() {
    let raws = std::env::var("AG_RAWS").expect("set AG_RAWS");
    let long: u32 = std::env::var("AG_WIDTH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1600);
    let ctx = device();
    println!("photo | mask slider | mean | p95 | p99 | max | share > 2");
    for path in raws.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let photo = open(path);
        let image = crate::image_processing::downscale_f32_image(&photo.full, long, long);
        let name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let labs = |rendered: image::Rgb32FImage| -> Vec<[f64; 3]> {
            rendered
                .pixels()
                .map(|p| lab(p.0.map(|v| srgb_decode(v.clamp(0.0, 1.0)))))
                .collect()
        };
        for key in ["shadows", "highlights"] {
            for v in [-75, -50, -25, 25, 50, 75] {
                let curved = 100.0 * super::local_tone::mask_tone(v as f32 / 100.0);
                let today = render(&ctx, &image, photo.shot, &json!({ key: v }), |_| {}, false);
                let new = render(
                    &ctx,
                    &image,
                    photo.shot,
                    &json!({ key: curved }),
                    |_| {},
                    false,
                );
                let mut de: Vec<f64> = labs(today)
                    .iter()
                    .zip(&labs(new))
                    .map(|(a, b)| delta_e2000(*a, *b))
                    .collect();
                let over = de.iter().filter(|d| **d > 2.0).count() as f64 / de.len() as f64;
                let mean = de.iter().sum::<f64>() / de.len() as f64;
                de.sort_by(f64::total_cmp);
                println!(
                    "{name} | {key} {v:+} -> {curved:+.1} | {mean:.2} | {:.2} | {:.2} | {:.2} | {:.1}%",
                    percentile(&de, 0.95),
                    percentile(&de, 0.99),
                    de[de.len() - 1],
                    over * 100.0,
                );
            }
        }
    }
}

/// What Blacks and Dehaze measure on `image` (`mods/blacks.rs`, `mods/dehaze.rs`):
/// its copy at the anchor of `all`, linear ProPhoto at Exposure 0, with its size.
fn measured_scene(image: &DynamicImage, all: &AllAdjustments) -> (Vec<[f32; 3]>, usize, usize) {
    use argentum_engine::colour::{SRGB_TO_PROPHOTO, mul};
    let to_anchor = super::local_tone::anchor(&all.global);
    let key = (0, image.width(), image.height(), 0);
    let copy = super::local_tone::copy_of(image, key, false).expect("a copy");
    let scene = (0..copy.width * copy.height)
        .map(|i| {
            let rgb = glam::Vec3::new(copy.rgb[0][i], copy.rgb[1][i], copy.rgb[2][i]);
            mul(SRGB_TO_PROPHOTO, (to_anchor * rgb).to_array())
        })
        .collect();
    (scene, copy.width, copy.height)
}

/// How far a smaller render of a photo and its export read apart, for the two
/// measures taken on the picture a render is handed: Blacks' keys and Dehaze's haze.
///
/// `AG_RAWS` (`;`-separated). For a thumbnail (720 px) and the editor's preview
/// (1920 px), each a smaller copy of the full picture an export renders:
///
/// - the keys and the airlight each reads, against the export's, in stops;
/// - what that moves: every pixel of the smaller picture through the engine's own
///   Blacks −50 and −100 and Dehaze +50, once with its own measure and once with
///   the export's. The difference in stops (the mean and the most over the darkest
///   1% of pixels, the 99th percentile and the most over all), and in CIEDE2000
///   with the scene values read as display values, no tone curve after them.
///
/// The two renders are not compared pixel by pixel: a render of a smaller picture
/// is not a smaller render, and they differ by more than this with every slider at 0.
///
/// ```bash
/// AG_RAWS="a.CR3;b.CR2" cargo test --lib scene_tone_measure::blacks_and_dehaze_across_sizes -- --ignored --nocapture
/// ```
#[test]
#[ignore = "reads RAW files; run by hand"]
fn blacks_and_dehaze_across_sizes() {
    use argentum_engine::colour::{PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, mul};
    use argentum_engine::rm_blacks::{Blacks, Keys};
    use argentum_engine::rm_haze::{Dehazing, Haze, luminance};
    use argentum_engine::rm_whites::DefaultWhite;
    let raws = std::env::var("AG_RAWS").expect("set AG_RAWS");
    let stops = |a: [f32; 3], b: [f32; 3]| {
        f64::from(
            (luminance(a).max(1e-9) / luminance(b).max(1e-9))
                .log2()
                .abs(),
        )
    };
    for path in raws.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let photo = open(path);
        let name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let all = |js: &Value| {
            crate::image_processing::get_all_adjustments_from_json(
                js,
                true,
                photo.shot,
                Default::default(),
                None,
            )
        };
        let plain = all(&json!({ "blacks": -100 }));
        let to_anchor = super::local_tone::anchor(&plain.global);
        let (scene, w, h) = measured_scene(&photo.full, &plain);
        let export_keys = Keys::of(&scene);
        let export_haze = Haze::new(&scene, w, h, false);
        // Camera Raw's default white curve under Blacks reads the full picture at
        // every size already (`whites::measured`).
        let measures = crate::mods::whites::measured(&photo.full, None, &plain).expect("measures");
        let offset = crate::mods::whites::rendering_offset(&plain.global);
        let white = DefaultWhite::new(measures, 0.0, offset);
        println!(
            "{name} ({}x{}): export black key {:.4}, dark key {:.4}, airlight {:?}",
            photo.full.width(),
            photo.full.height(),
            export_keys.black,
            export_keys.dark,
            export_haze.air
        );
        for long in [720u32, 1920] {
            let small = crate::image_processing::downscale_f32_image(&photo.full, long, long);
            let (scene, w, h) = measured_scene(&small, &plain);
            let keys = Keys::of(&scene);
            let haze = Haze::new(&scene, w, h, false);
            let air = (0..3)
                .map(|c| (haze.air[c] / export_haze.air[c]).log2().abs())
                .fold(0f32, f32::max);
            println!(
                "  {long} px: black key {:+.4} EV, dark key {:+.4} EV, airlight {air:.4} EV",
                keys.black - export_keys.black,
                keys.dark - export_keys.dark,
            );
            // The smaller picture's pixels at the anchor, darkest first.
            let pixels: Vec<[f32; 3]> = small
                .to_rgb32f()
                .pixels()
                .map(|p| {
                    mul(
                        SRGB_TO_PROPHOTO,
                        (to_anchor * glam::Vec3::from(p.0)).to_array(),
                    )
                })
                .collect();
            let size = [small.width() as usize, small.height() as usize];
            let at = |i: usize| [(i % size[0]) as f32, (i / size[0]) as f32];
            let mut order: Vec<usize> = (0..pixels.len()).collect();
            order.sort_by(|a, b| luminance(pixels[*a]).total_cmp(&luminance(pixels[*b])));
            let report = |label: &str, pair: &dyn Fn(usize, [f32; 3]) -> [[f32; 3]; 2]| {
                let moved = |i: &usize| {
                    let [own, exports] = pair(*i, pixels[*i]);
                    let seen =
                        |p: [f32; 3]| lab(mul(PROPHOTO_TO_SRGB, p).map(|v| v.clamp(0.0, 1.0)));
                    (stops(own, exports), delta_e2000(seen(own), seen(exports)))
                };
                let (mut ev, mut de): (Vec<f64>, Vec<f64>) = order.iter().map(moved).unzip();
                let darkest = &ev[..ev.len() / 100];
                let (dark_mean, dark_most) = (
                    darkest.iter().sum::<f64>() / darkest.len() as f64,
                    darkest.iter().copied().fold(0.0, f64::max),
                );
                let mean = de.iter().sum::<f64>() / de.len() as f64;
                ev.sort_by(f64::total_cmp);
                de.sort_by(f64::total_cmp);
                println!(
                    "    {label}: darkest 1% mean {dark_mean:.5} EV, most {dark_most:.5} EV; all pixels p99 {:.5} EV, most {:.5} EV; ΔE00 mean {mean:.4}, p99 {:.4}, most {:.4}",
                    percentile(&ev, 0.99),
                    ev[ev.len() - 1],
                    percentile(&de, 0.99),
                    de[de.len() - 1],
                );
            };
            let (own, exports) = (
                Blacks::rolled(keys, 0.0, offset, &white),
                Blacks::rolled(export_keys, 0.0, offset, &white),
            );
            for s in [-0.5f32, -1.0] {
                report(&format!("Blacks {:+}", s * 100.0), &|_, p| {
                    [own.at(p, s), exports.at(p, s)]
                });
            }
            let (own, exports) = (
                Dehazing::new(&haze, size, 0.0),
                Dehazing::new(&export_haze, size, 0.0),
            );
            report("Dehaze +50", &|i, p| {
                [own.at(p, 0.5, at(i), 1.0), exports.at(p, 0.5, at(i), 1.0)]
            });
        }
    }
}
