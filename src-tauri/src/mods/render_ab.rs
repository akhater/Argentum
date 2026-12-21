//! A/B measure of the render: the same photo and edit rendered through
//! `render_high_precision` under two configurations, compared pixel by pixel in
//! CIEDE2000 (mean, p95, max), with a sheet to look at. Ours, test-only.
//!
//! A configuration is what one side is rendered with (`Config`). Today it is an
//! edit; the settings that choose the render path join it when they exist, and
//! the same comparison then measures them.
//!
//! ```bash
//! AG_RAWS="a.CR3;b.CR2" AG_OUT=out cargo test --lib mods::render_ab:: -- --ignored --nocapture
//! ```
//!
//! `AG_RAWS`: RAWs separated by ';'. `AG_OUT`: where the sheet goes (a folder
//! in the system's temp folder by default). `AG_WIDTH`: long side rendered
//! (1600 by default). The edit is the newest `fixtures/compat` release's.

use argentum_engine::colour::delta_e2000;
use image::DynamicImage;
use serde_json::{Value, json};
use std::path::Path;

use super::local_tone_refit_measure::{labs, percentile};
use super::render_check::{Photo, device, open};
use crate::image_processing::GpuContext;
use crate::mods::engine_params::ProcessingEngine;

/// What one side of the comparison is rendered with.
pub(super) struct Config {
    pub(super) name: String,
    pub(super) edit: Value,
    /// Which path the main shader takes.
    pub(super) engine: ProcessingEngine,
    /// Masks over the whole picture, each fading left to right (or right to
    /// left, if inverted), carrying adjustments of its own.
    pub(super) masks: Vec<MaskSpec>,
}

/// One mask of a configuration, its adjustments in slider units.
#[derive(Clone, Copy, Default)]
pub(super) struct MaskSpec {
    pub(super) exposure: f32,
    pub(super) saturation: f32,
    pub(super) vibrance: f32,
    pub(super) hue: f32,
    /// The HSL panel's bands, each hue, saturation, luminance, in slider units.
    pub(super) hsl: [[f32; 3]; 8],
    /// Blacks, in slider units.
    pub(super) blacks: f32,
    /// Whites, in slider units.
    pub(super) whites: f32,
    /// Dehaze, in slider units.
    pub(super) dehaze: f32,
    /// Colour grading, when the mask's block is Lightroom's: the wheels' hue,
    /// saturation, luminance (shadows, midtones, highlights, global), then
    /// Blending and Balance, in slider units.
    pub(super) grade: Option<[f32; 14]>,
    /// Shadows and Highlights, in slider units.
    pub(super) shadows: f32,
    pub(super) highlights: f32,
    /// Contrast, in slider units.
    pub(super) contrast: f32,
    /// The Curves panel's curves of this mask, a preset of `curves_preset` (0 for none).
    pub(super) curves: u8,
    /// The light moved, as the cone log gains a mask adds (long, medium, short).
    pub(super) wb: [f32; 3],
    pub(super) invert: bool,
}

/// The RAW rendering a measure case asks for.
#[derive(Clone, Copy)]
enum Rendering {
    Standard,
    Linear,
    Film(usize),
    /// A fitted Camera Look made here, of this variant (`fitted_look`), kept for the photo as
    /// a fit is.
    Fitted(u32),
}

/// A look a fit could have made, of no built-in look's: its table's hue, saturation and value
/// at each node moved by a different amount for each variant, a smooth S-shaped curve (not
/// steeper than it can be and still nondecreasing), gains off one, and no channel curves.
pub(crate) fn fitted_look(variant: u32) -> argentum_engine::rm_camera_look::Look {
    let v = variant as f32;
    let mut look = argentum_engine::rm_camera_look::Look::identity();
    for (i, node) in look.table.iter_mut().enumerate() {
        let i = i as f32;
        *node = [
            8.0 * (0.37 * i + v).sin(),
            1.0 + 0.2 * (0.11 * i + 2.0 * v).sin(),
            1.0 + 0.1 * (0.05 * i + 3.0 * v).sin(),
        ];
    }
    let steps = look.curve.len() - 1;
    for (i, y) in look.curve.iter_mut().enumerate() {
        let t = i as f32 / steps as f32;
        *y = (t - (0.1 + 0.03 * v) * (std::f32::consts::TAU * t).sin() / std::f32::consts::TAU)
            .clamp(0.0, 1.0);
    }
    look.gains = [1.0 + 0.03 * v, 1.0, 1.0 - 0.04 * v];
    assert!(look.is_valid());
    look
}

/// The Curves panel's four curves for a preset, as the edit stores them (x and y on 0 to 255):
/// 1 a luma S-curve, 2 a colour cast through the three channels, 3 a luma curve that is not
/// monotone, with its ends off the corners, 4 sixteen points on the luma curve.
pub(super) fn curves_preset(preset: u8) -> Value {
    let pts =
        |p: &[(f64, f64)]| -> Value { p.iter().map(|(x, y)| json!({ "x": x, "y": y })).collect() };
    let line = [(0.0, 0.0), (255.0, 255.0)];
    type Points = Vec<(f64, f64)>;
    let (luma, red, green, blue): (Points, Points, Points, Points) = match preset {
        1 => (
            vec![(0.0, 0.0), (64.0, 48.0), (192.0, 208.0), (255.0, 255.0)],
            line.to_vec(),
            line.to_vec(),
            line.to_vec(),
        ),
        2 => (
            line.to_vec(),
            vec![(0.0, 10.0), (128.0, 140.0), (255.0, 255.0)],
            vec![(0.0, 0.0), (100.0, 90.0), (255.0, 250.0)],
            vec![(0.0, 20.0), (255.0, 235.0)],
        ),
        3 => (
            vec![
                (10.0, 5.0),
                (40.0, 60.0),
                (70.0, 50.0),
                (100.0, 120.0),
                (130.0, 110.0),
                (160.0, 180.0),
                (190.0, 170.0),
                (220.0, 230.0),
                (250.0, 240.0),
            ],
            line.to_vec(),
            line.to_vec(),
            line.to_vec(),
        ),
        4 => (
            (0..16)
                .map(|i| {
                    let x = i as f64 * 17.0;
                    (x, (x + 20.0 * (i as f64 * 0.9).sin()).clamp(0.0, 255.0))
                })
                .collect(),
            line.to_vec(),
            line.to_vec(),
            line.to_vec(),
        ),
        _ => (line.to_vec(), line.to_vec(), line.to_vec(), line.to_vec()),
    };
    json!({ "luma": pts(&luma), "red": pts(&red), "green": pts(&green), "blue": pts(&blue) })
}

pub(super) struct Difference {
    pub(super) mean: f64,
    pub(super) p95: f64,
    pub(super) max: f64,
}

/// CIEDE2000 between two renders of one size.
pub(super) fn difference(a: &DynamicImage, b: &DynamicImage) -> Difference {
    let mut de: Vec<f64> = labs(a)
        .iter()
        .zip(labs(b))
        .map(|(x, y)| delta_e2000(*x, y))
        .collect();
    let mean = de.iter().sum::<f64>() / de.len().max(1) as f64;
    de.sort_by(f64::total_cmp);
    Difference {
        mean,
        p95: percentile(&de, 0.95),
        max: de.last().copied().unwrap_or(0.0),
    }
}

fn render(ctx: &GpuContext, photo: &Photo, image: &DynamicImage, config: &Config) -> DynamicImage {
    // A photo's own fitted Camera Look is found by its path, as the app finds it.
    let fitted = config.edit["rawToneRendering"] == crate::mods::camera_look::MODE;
    let mut adjustments = crate::image_processing::get_all_adjustments_from_json(
        &config.edit,
        true,
        photo.shot,
        Default::default(),
        fitted.then_some(photo.path.as_str()),
    );
    let (w, h) = (image.width(), image.height());
    let fade = std::sync::Arc::new(image::GrayImage::from_fn(w, h, |x, _| {
        image::Luma([(255 * x / w.max(1)) as u8])
    }));
    let inverted = std::sync::Arc::new(image::GrayImage::from_fn(w, h, |x, _| {
        image::Luma([255 - (255 * x / w.max(1)) as u8])
    }));
    let masks: Vec<_> = config
        .masks
        .iter()
        .map(|mask| {
            if mask.invert {
                inverted.clone()
            } else {
                fade.clone()
            }
        })
        .collect();
    adjustments.mask_count = masks.len() as u32;
    for (i, mask) in config.masks.iter().enumerate() {
        use crate::image_processing::{EXPOSURE_SCALE, SATURATION_SCALE, VIBRANCE_SCALE};
        let own = &mut adjustments.mask_adjustments[i];
        own.exposure = mask.exposure / EXPOSURE_SCALE;
        own.saturation = mask.saturation / SATURATION_SCALE;
        own.vibrance = mask.vibrance / VIBRANCE_SCALE;
        own.hue = mask.hue;
        own.blacks = mask.blacks / crate::image_processing::BLACKS_SCALE;
        own.whites = mask.whites / crate::image_processing::WHITES_SCALE;
        own.dehaze = mask.dehaze / crate::image_processing::DEHAZE_SCALE;
        if let Some(g) = mask.grade {
            use crate::image_processing::{
                GRADING_BALANCE_SCALE, GRADING_BLENDING_SCALE, GRADING_LUMINANCE_SCALE,
                GRADING_SATURATION_SCALE,
            };
            let wheel = |at: usize| {
                crate::image_processing::ColorGradeSettings::new(
                    g[at],
                    g[at + 1] / GRADING_SATURATION_SCALE,
                    g[at + 2] / GRADING_LUMINANCE_SCALE,
                )
            };
            own.color_grading_shadows = wheel(0);
            own.color_grading_midtones = wheel(3);
            own.color_grading_highlights = wheel(6);
            own.color_grading_global = wheel(9);
            own.color_grading_blending = g[12] / GRADING_BLENDING_SCALE;
            own.color_grading_balance = g[13] / GRADING_BALANCE_SCALE;
            adjustments.global.ag_grade.masks |= 1 << i;
        }
        own.shadows = mask.shadows / crate::image_processing::SHADOWS_SCALE;
        own.highlights = mask.highlights / crate::image_processing::HIGHLIGHTS_SCALE;
        own.contrast = mask.contrast / crate::image_processing::CONTRAST_SCALE;
        if mask.curves != 0 {
            let curves = curves_preset(mask.curves);
            let take = |name: &str| {
                crate::image_processing::shader_curve(curves[name].as_array().cloned().unwrap())
            };
            (own.luma_curve, own.luma_curve_count) = take("luma");
            (own.red_curve, own.red_curve_count) = take("red");
            (own.green_curve, own.green_curve_count) = take("green");
            (own.blue_curve, own.blue_curve_count) = take("blue");
        }
        [own.wb_log_gain_l, own.wb_log_gain_m, own.wb_log_gain_s] = mask.wb;
        for (band, [h, s, l]) in own.hsl.iter_mut().zip(mask.hsl) {
            band.hue = h * crate::image_processing::HSL_HUE_MULTIPLIER;
            band.saturation = s / crate::image_processing::HSL_SATURATION_SCALE;
            band.luminance = l / crate::image_processing::HSL_LUMINANCE_SCALE;
        }
    }
    ctx.pipelines.select(config.engine);
    crate::mods::export_precision::render_high_precision(
        ctx,
        image,
        crate::gpu_processing::RenderRequest {
            adjustments,
            mask_bitmaps: &masks,
            lut: None,
            roi: None,
        },
    )
    .expect("renders")
}

/// The edit of the newest compat fixture, without masks and patches (their
/// bitmaps are not rendered here) and without the clipping view the fixture
/// sets: that view is Classic's own, a threshold on a channel (below 0.002 it
/// paints the pixel blue), so a pixel whose channel sits within a few 1e-8 of
/// the threshold in one renderer and just under it in the other flips from
/// its colour to blue: 24 ΔE for a difference of 5e-8 (the grading case's
/// pixel (826, 951) of the first photo). The measure compares colours.
fn fixture_edit() -> Value {
    let release = super::compat_corpus::releases()
        .pop()
        .expect("a compat fixture");
    let text = std::fs::read_to_string(
        super::compat_corpus::root()
            .join(release)
            .join("photo.agdata"),
    )
    .expect("the fixture reads");
    let mut edit = serde_json::from_str::<Value>(&text).expect("json")["adjustments"].clone();
    for key in ["masks", "aiPatches"] {
        edit[key] = json!([]);
    }
    edit["showClipping"] = json!(0);
    edit
}

/// 24-bit BMP, what every browser opens. From the engine's golden test
/// (src-tauri/engine/tests/golden.rs, `write_bmp`).
fn write_bmp(path: &Path, image: &DynamicImage) {
    let rgb = image.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut out = Vec::with_capacity(size);
    out.extend(b"BM");
    out.extend((size as u32).to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend([0u8; 24]);
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let p = rgb.get_pixel(x as u32, y as u32).0;
            out.extend([p[2], p[1], p[0]]);
        }
        out.resize(start + row, 0);
    }
    std::fs::write(path, out).unwrap();
}

/// Renders `a` and `b` of every photo and reports how far apart they are;
/// writes both renders and a `sheet.html` (style from the golden test's).
fn compare(raws: &[String], long: u32, a: &Config, b: &Config, out: &Path) -> Vec<Difference> {
    let ctx = device();
    std::fs::create_dir_all(out).unwrap();
    let mut sheet = String::from(
        "<!doctype html><meta charset=utf-8><title>Render A/B</title><style>\
         body{background:#1b1b1b;color:#ddd;font:13px system-ui;margin:16px}\
         .row{display:flex;flex-wrap:wrap;gap:8px;margin:0 0 24px}figure{margin:0;width:48%}\
         img{width:100%;display:block}figcaption{padding:3px 0}</style>",
    );
    let mut found = Vec::new();
    for (i, path) in raws.iter().enumerate() {
        let photo = open(path);
        let image = crate::image_processing::downscale_f32_image(&photo.full, long, long);
        let (ra, rb) = (
            render(&ctx, &photo, &image, a),
            render(&ctx, &photo, &image, b),
        );
        let d = difference(&ra, &rb);
        // Photos are named by position: nothing about one leaves this run.
        println!(
            "photo {i} | {} vs {} | mean {:.4} | p95 {:.4} | max {:.4}",
            a.name, b.name, d.mean, d.p95, d.max
        );
        sheet += &format!(
            "<h3>photo {i}: mean {:.4}, p95 {:.4}, max {:.4}</h3><div class=row>",
            d.mean, d.p95, d.max
        );
        for (side, config, render) in [("a", a, &ra), ("b", b, &rb)] {
            write_bmp(&out.join(format!("{i}_{side}.bmp")), render);
            sheet += &format!(
                "<figure><img src='{i}_{side}.bmp'><figcaption>{}</figcaption></figure>",
                config.name
            );
        }
        sheet += "</div>";
        found.push(d);
    }
    std::fs::write(out.join("sheet.html"), sheet).unwrap();
    found
}

#[test]
#[ignore = "reads RAW files and needs a GPU; run by hand"]
fn ab_measure() {
    let Ok(raws) = std::env::var("AG_RAWS") else {
        println!(
            "render_ab: set AG_RAWS (RAWs separated by ';', C:/... paths) and optionally AG_OUT, AG_WIDTH:\n  \
             AG_RAWS=\"a.CR3;b.CR2\" AG_OUT=out cargo test --lib mods::render_ab:: -- --ignored --nocapture"
        );
        return;
    };
    let raws: Vec<String> = raws
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    let long = std::env::var("AG_WIDTH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1600);
    let out = std::env::var_os("AG_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("ag-render-ab"));
    let edit = fixture_edit();
    let config = |name: &str, edit: Value| Config {
        name: name.into(),
        edit,
        engine: ProcessingEngine::Classic,
        masks: Vec::new(),
    };

    // (a) The same configuration twice differs nowhere.
    let same = compare(
        &raws,
        long,
        &config("edit", edit.clone()),
        &config("edit again", edit.clone()),
        &out.join("same"),
    );
    assert!(
        same.iter().all(|d| d.max == 0.0),
        "the same render twice differs"
    );

    // (b) A deliberate difference is seen, and is small: 0.01 EV.
    let mut brighter = edit.clone();
    brighter["exposure"] = json!(edit["exposure"].as_f64().unwrap_or(0.0) + 0.01);
    let moved = compare(
        &raws,
        long,
        &config("edit", edit),
        &config("edit + 0.01 EV", brighter),
        &out.join("exposure"),
    );
    for d in &moved {
        assert!(d.max > 0.0 && d.max < 1.0, "0.01 EV moved by {}", d.max);
    }
}

#[test]
fn difference_of_a_render_with_itself_is_zero() {
    let image = DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 8, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 30) as u8, 90])
    }));
    let d = difference(&image, &image);
    assert_eq!((d.mean, d.p95, d.max), (0.0, 0.0, 0.0));
}

/// Classic against the engine path (`ProcessingEngine::Argentum`), per photo,
/// at Exposure 0 and several slider values, the ends included, and with a mask
/// carrying an Exposure of its own. At rest the two must be identical; the
/// rest must differ by less than 0.5 ΔE2000 at the worst pixel.
///
/// ```bash
/// AG_RAWS="a.CR3;b.CR2" cargo test --lib mods::render_ab::engine_ab_measure -- --ignored --nocapture
/// ```
/// Colour grading values for the measure: every wheel at its end, and a mid look.
const GRADE_ENDS: [f64; 14] = [
    360.0, 100.0, 100.0, 120.0, -100.0, -100.0, 240.0, 100.0, 100.0, 30.0, 100.0, -100.0, 100.0,
    -100.0,
];
const GRADE_MID: [f64; 14] = [
    220.0, 21.0, 4.0, 200.0, 9.0, -3.0, 55.0, 18.0, 6.0, 40.0, 12.0, -5.0, 65.0, -15.0,
];
const GRADE_ENDS_F: [f32; 14] = [
    360.0, 100.0, 100.0, 120.0, -100.0, -100.0, 240.0, 100.0, 100.0, 30.0, 100.0, -100.0, 100.0,
    -100.0,
];
const GRADE_MID_F: [f32; 14] = [
    220.0, 21.0, 4.0, 200.0, 9.0, -3.0, 55.0, 18.0, 6.0, 40.0, 12.0, -5.0, 65.0, -15.0,
];

#[test]
#[ignore = "reads RAW files and needs a GPU; run by hand"]
fn engine_ab_measure() {
    let Ok(raws) = std::env::var("AG_RAWS") else {
        println!("render_ab: set AG_RAWS (RAWs separated by ';', C:/... paths)");
        return;
    };
    let long = std::env::var("AG_WIDTH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1600);
    let ctx = device();
    // The edit's sliders (Exposure, Saturation, Vibrance) and its masks'.
    struct Case {
        name: &'static str,
        sliders: [f64; 3],
        masks: Vec<MaskSpec>,
        /// The fixture's edit is black & white; colour is what these cases test. `Some`
        /// turns the treatment on, with the mix's eight bands in slider units.
        black_white: Option<[f64; 8]>,
        /// Hue's degrees.
        hue: f32,
        /// The HSL panel's bands, in slider units.
        hsl: [[f32; 3]; 8],
        /// Colour calibration: shadows tint, then red, green, blue hue and saturation.
        calibration: [f32; 7],
        /// Blacks, in slider units.
        blacks: f64,
        /// Whites, in slider units.
        whites: f64,
        /// Dehaze, in slider units.
        dehaze: f64,
        /// Colour grading of the photo, when Lightroom's: the wheels' hue, saturation,
        /// luminance (shadows, midtones, highlights, global), Blending, Balance.
        grade: Option<[f64; 14]>,
        /// Shadows and Highlights, in slider units.
        shadows: f64,
        highlights: f64,
        /// Contrast, in slider units.
        contrast: f64,
        /// The photo's Curves, a preset of `curves_preset` (0 for the fixture's).
        curves: u8,
        /// The light set, kelvin and tint (the photo's own when none).
        light: Option<[f64; 2]>,
        /// The RAW rendering, when the case sets one (the fixture's is Base Curve): its
        /// kind, and the exposure offset in EV its curve is made with. A film look is named
        /// by its place among `fuji_ish::names()`, from 1.
        rendering: Option<(Rendering, f32)>,
    }
    let case = |name, sliders, masks| Case {
        name,
        sliders,
        masks,
        black_white: None,
        hue: 0.0,
        hsl: [[0.0; 3]; 8],
        calibration: [0.0; 7],
        blacks: 0.0,
        whites: 0.0,
        dehaze: 0.0,
        grade: None,
        shadows: 0.0,
        highlights: 0.0,
        contrast: 0.0,
        curves: 0,
        light: None,
        rendering: None,
    };
    let bands = |set: &[(usize, [f32; 3])]| {
        let mut all = [[0.0; 3]; 8];
        for (band, values) in set {
            all[*band] = *values;
        }
        all
    };
    let hsl_mask = move |set: &[(usize, [f32; 3])], invert| MaskSpec {
        hsl: bands(set),
        invert,
        ..Default::default()
    };
    let hue_mask = |hue, invert| MaskSpec {
        hue,
        invert,
        ..Default::default()
    };
    let exposure = |exposure, invert| MaskSpec {
        exposure,
        invert,
        ..Default::default()
    };
    let blacks_mask = |blacks, invert| MaskSpec {
        blacks,
        invert,
        ..Default::default()
    };
    let whites_mask = |whites, invert| MaskSpec {
        whites,
        invert,
        ..Default::default()
    };
    let dehaze_mask = |dehaze, invert| MaskSpec {
        dehaze,
        invert,
        ..Default::default()
    };
    let grade_mask = |grade: [f32; 14], invert| MaskSpec {
        grade: Some(grade),
        invert,
        ..Default::default()
    };
    let tone_mask = |shadows, highlights, invert| MaskSpec {
        shadows,
        highlights,
        invert,
        ..Default::default()
    };
    let contrast_mask = |contrast, invert| MaskSpec {
        contrast,
        invert,
        ..Default::default()
    };
    let light_mask = |wb, invert| MaskSpec {
        wb,
        invert,
        ..Default::default()
    };
    let colour = |saturation, vibrance, invert| MaskSpec {
        saturation,
        vibrance,
        invert,
        ..Default::default()
    };
    let cases: Vec<Case> = vec![
        case("rest", [0.0; 3], vec![]),
        case("+0.5", [0.5, 0.0, 0.0], vec![]),
        case("-1.7", [-1.7, 0.0, 0.0], vec![]),
        case("+3.2", [3.2, 0.0, 0.0], vec![]),
        case("+5 (end)", [5.0, 0.0, 0.0], vec![]),
        case("-5 (end)", [-5.0, 0.0, 0.0], vec![]),
        case("mask +1.2 over 0", [0.0; 3], vec![exposure(1.2, false)]),
        case(
            "mask -2 over +0.4",
            [0.4, 0.0, 0.0],
            vec![exposure(-2.0, false)],
        ),
        case(
            "mask +5 over -5",
            [-5.0, 0.0, 0.0],
            vec![exposure(5.0, false)],
        ),
        case(
            "inverted mask +1.5",
            [0.3, 0.0, 0.0],
            vec![exposure(1.5, true)],
        ),
        case(
            "two masks, +1.5 and -1.5 inverted",
            [0.0; 3],
            vec![exposure(1.5, false), exposure(-1.5, true)],
        ),
        case(
            "two masks, +3 and -3, over +1",
            [1.0, 0.0, 0.0],
            vec![exposure(3.0, false), exposure(-3.0, false)],
        ),
        case(
            "32 masks of +0.2",
            [0.0; 3],
            vec![exposure(0.2, false); crate::image_processing::MAX_MASKS],
        ),
        case("saturation +100 (end)", [0.0, 100.0, 0.0], vec![]),
        case("saturation -100 (end)", [0.0, -100.0, 0.0], vec![]),
        case("saturation +35", [0.0, 35.0, 0.0], vec![]),
        case("saturation -40", [0.0, -40.0, 0.0], vec![]),
        case("vibrance +100 (end)", [0.0, 0.0, 100.0], vec![]),
        case("vibrance -100 (end)", [0.0, 0.0, -100.0], vec![]),
        case("vibrance +45", [0.0, 0.0, 45.0], vec![]),
        case("vibrance -30", [0.0, 0.0, -30.0], vec![]),
        case("saturation +30 and vibrance +50", [0.0, 30.0, 50.0], vec![]),
        case(
            "saturation -20 and vibrance +60, with exposure +1",
            [1.0, -20.0, 60.0],
            vec![],
        ),
        case(
            "mask saturation +40 over 0",
            [0.0; 3],
            vec![colour(40.0, 0.0, false)],
        ),
        case(
            "mask vibrance -50 over +30",
            [0.0, 0.0, 30.0],
            vec![colour(0.0, -50.0, false)],
        ),
        case(
            "inverted mask saturation -60, vibrance +40",
            [0.0, 20.0, 0.0],
            vec![colour(-60.0, 40.0, true)],
        ),
        case(
            "two masks, saturation +50 and -50 inverted, over +10",
            [0.0, 10.0, 0.0],
            vec![colour(50.0, 0.0, false), colour(-50.0, 0.0, true)],
        ),
        case(
            "masks of exposure, saturation and vibrance together",
            [0.5, 15.0, -10.0],
            vec![
                MaskSpec {
                    exposure: 1.0,
                    saturation: 30.0,
                    vibrance: 40.0,
                    hue: 0.0,
                    hsl: [[0.0; 3]; 8],
                    invert: false,
                    blacks: 0.0,
                    whites: 0.0,
                    dehaze: 0.0,
                    grade: None,
                    shadows: 0.0,
                    highlights: 0.0,
                    contrast: 0.0,
                    curves: 0,
                    wb: [0.0; 3],
                },
                MaskSpec {
                    exposure: -1.0,
                    saturation: -30.0,
                    vibrance: 20.0,
                    hue: 0.0,
                    hsl: [[0.0; 3]; 8],
                    invert: true,
                    blacks: 0.0,
                    whites: 0.0,
                    dehaze: 0.0,
                    grade: None,
                    shadows: 0.0,
                    highlights: 0.0,
                    contrast: 0.0,
                    curves: 0,
                    wb: [0.0; 3],
                },
            ],
        ),
        Case {
            rendering: Some((Rendering::Standard, 0.7)),
            ..case("rendering, DNG Standard at +0.7 EV", [0.0; 3], vec![])
        },
        Case {
            rendering: Some((Rendering::Standard, -0.4)),
            ..case("rendering, DNG Standard at -0.4 EV", [0.0; 3], vec![])
        },
        Case {
            rendering: Some((Rendering::Linear, 0.5)),
            ..case("rendering, Linear at +0.5 EV", [0.0; 3], vec![])
        },
        Case {
            rendering: Some((Rendering::Linear, -0.3)),
            ..case("rendering, Linear at -0.3 EV", [0.0; 3], vec![])
        },
        Case {
            rendering: Some((Rendering::Film(1), 0.3)),
            ..case("rendering, the first film look", [0.0; 3], vec![])
        },
        Case {
            rendering: Some((
                Rendering::Film(crate::mods::fuji_ish::names().len() / 2 + 1),
                0.3,
            )),
            ..case("rendering, a middle film look", [0.0; 3], vec![])
        },
        Case {
            rendering: Some((Rendering::Standard, 0.4)),
            curves: 1,
            contrast: 30.0,
            shadows: 40.0,
            highlights: -40.0,
            grade: Some(GRADE_MID),
            ..case(
                "rendering, DNG Standard with exposure, tones, grading and curves",
                [0.7, 20.0, 10.0],
                vec![],
            )
        },
        Case {
            rendering: Some((Rendering::Film(2), 0.3)),
            black_white: Some([40.0, 30.0, -20.0, 60.0, -50.0, -80.0, 25.0, 100.0]),
            ..case(
                "rendering, a film look over black & white",
                [0.3, 0.0, 0.0],
                vec![MaskSpec {
                    exposure: 0.5,
                    saturation: 30.0,
                    ..Default::default()
                }],
            )
        },
        Case {
            rendering: Some((Rendering::Fitted(1), 0.3)),
            ..case("rendering, a fitted look", [0.0; 3], vec![])
        },
        // The next fit replaces the kept one: both paths must draw the new look.
        Case {
            rendering: Some((Rendering::Fitted(2), 0.3)),
            ..case(
                "rendering, a fitted look replaced by another",
                [0.0; 3],
                vec![],
            )
        },
        Case {
            rendering: Some((Rendering::Fitted(1), 0.3)),
            ..case(
                "rendering, the first fitted look again, under a mask",
                [0.2, 0.0, 0.0],
                vec![MaskSpec {
                    exposure: 0.5,
                    saturation: 30.0,
                    ..Default::default()
                }],
            )
        },
        Case {
            rendering: Some((Rendering::Fitted(2), 0.3)),
            curves: 1,
            contrast: 20.0,
            ..case(
                "rendering, a fitted look with curves and contrast, under an inverted mask",
                [0.4, 10.0, 5.0],
                vec![MaskSpec {
                    exposure: -0.5,
                    invert: true,
                    ..Default::default()
                }],
            )
        },
        Case {
            curves: 1,
            ..case("curves, a luma S-curve", [0.0; 3], vec![])
        },
        Case {
            curves: 2,
            ..case(
                "curves, a colour cast through the channels",
                [0.0; 3],
                vec![],
            )
        },
        Case {
            curves: 3,
            ..case(
                "curves, a luma curve that is not monotone",
                [0.0; 3],
                vec![],
            )
        },
        Case {
            curves: 4,
            ..case("curves, sixteen points", [0.0; 3], vec![])
        },
        Case {
            curves: 1,
            contrast: 30.0,
            shadows: 40.0,
            highlights: -40.0,
            whites: 20.0,
            grade: Some(GRADE_MID),
            ..case(
                "curves after exposure, contrast, tones and grading",
                [0.7, 20.0, 10.0],
                vec![],
            )
        },
        Case {
            black_white: Some([40.0, 30.0, -20.0, 60.0, -50.0, -80.0, 25.0, 100.0]),
            curves: 2,
            ..case("curves over black & white", [0.0; 3], vec![])
        },
        case(
            "a mask of curves over none",
            [0.0; 3],
            vec![MaskSpec {
                curves: 1,
                ..Default::default()
            }],
        ),
        Case {
            curves: 2,
            ..case(
                "a mask of curves over curves, one inverted, with exposure",
                [0.0; 3],
                vec![
                    MaskSpec {
                        curves: 1,
                        exposure: 0.5,
                        ..Default::default()
                    },
                    MaskSpec {
                        curves: 3,
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        case(
            "32 masks of saturation +3 and vibrance +2",
            [0.0; 3],
            vec![colour(3.0, 2.0, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            hue: 180.0,
            ..case("hue +180 (end)", [0.0; 3], vec![])
        },
        Case {
            hue: -180.0,
            ..case("hue -180 (end)", [0.0; 3], vec![])
        },
        Case {
            hue: 40.0,
            ..case("hue +40", [0.0; 3], vec![])
        },
        Case {
            hue: -75.0,
            ..case("hue -75", [0.0; 3], vec![])
        },
        Case {
            hue: 60.0,
            ..case(
                "hue +60 with saturation +30, vibrance +50 and exposure +1",
                [1.0, 30.0, 50.0],
                vec![],
            )
        },
        case("mask hue +90 over 0", [0.0; 3], vec![hue_mask(90.0, false)]),
        Case {
            hue: 30.0,
            ..case(
                "inverted mask hue -120 over +30",
                [0.0; 3],
                vec![hue_mask(-120.0, true)],
            )
        },
        Case {
            hue: 10.0,
            ..case(
                "two masks, hue +70 and -50 inverted, with exposure, saturation",
                [0.4, 20.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.5,
                        saturation: 20.0,
                        hue: 70.0,
                        ..Default::default()
                    },
                    hue_mask(-50.0, true),
                ],
            )
        },
        case(
            "32 masks of hue +5",
            [0.0; 3],
            vec![hue_mask(5.0, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            hsl: bands(&[(0, [100.0, 0.0, 0.0])]),
            ..case("hsl red hue +100 (end)", [0.0; 3], vec![])
        },
        Case {
            hsl: bands(&[(0, [-100.0, 0.0, 0.0])]),
            ..case("hsl red hue -100 (end)", [0.0; 3], vec![])
        },
        Case {
            hsl: bands(&[(3, [0.0, 100.0, 0.0])]),
            ..case("hsl green saturation +100 (end)", [0.0; 3], vec![])
        },
        Case {
            hsl: bands(&[(3, [0.0, -100.0, 0.0])]),
            ..case("hsl green saturation -100 (end)", [0.0; 3], vec![])
        },
        Case {
            hsl: bands(&[(5, [0.0, 0.0, 100.0])]),
            ..case("hsl blue luminance +100 (end)", [0.0; 3], vec![])
        },
        Case {
            hsl: bands(&[(5, [0.0, 0.0, -100.0])]),
            ..case("hsl blue luminance -100 (end)", [0.0; 3], vec![])
        },
        Case {
            hsl: bands(&[(1, [30.0, -40.0, 20.0]), (4, [-25.0, 35.0, -15.0])]),
            ..case("hsl orange and aqua, mid", [0.0; 3], vec![])
        },
        Case {
            hsl: bands(&[
                (0, [40.0, 30.0, -20.0]),
                (1, [-30.0, 20.0, 25.0]),
                (2, [20.0, -50.0, 10.0]),
                (3, [-60.0, 40.0, -30.0]),
                (4, [50.0, -20.0, 40.0]),
                (5, [-10.0, 60.0, -50.0]),
                (6, [70.0, -30.0, 20.0]),
                (7, [-80.0, 50.0, -10.0]),
            ]),
            ..case("hsl all bands together", [0.0; 3], vec![])
        },
        Case {
            hue: 30.0,
            hsl: bands(&[(2, [35.0, 45.0, -25.0]), (5, [-45.0, -35.0, 30.0])]),
            ..case(
                "hsl with hue +30, saturation +20, vibrance +10 and exposure +0.5",
                [0.5, 20.0, 10.0],
                vec![],
            )
        },
        case(
            "mask hsl red and green over 0",
            [0.0; 3],
            vec![hsl_mask(
                &[(0, [50.0, 40.0, -30.0]), (3, [-40.0, -30.0, 20.0])],
                false,
            )],
        ),
        Case {
            hsl: bands(&[(4, [20.0, 30.0, 10.0])]),
            ..case(
                "two masks, hsl +/- over a global band",
                [0.0; 3],
                vec![
                    hsl_mask(&[(1, [60.0, 50.0, 30.0]), (5, [-50.0, 40.0, -20.0])], false),
                    hsl_mask(&[(1, [-40.0, -60.0, 20.0]), (6, [30.0, 30.0, 30.0])], true),
                ],
            )
        },
        case(
            "32 masks of hsl yellow +4 +3 -2",
            [0.0; 3],
            vec![hsl_mask(&[(2, [4.0, 3.0, -2.0])], false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            calibration: [100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ..case("calibration shadows tint +100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [-100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ..case("calibration shadows tint -100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ..case("calibration red hue +100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, -100.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ..case("calibration red hue -100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 100.0, 0.0, 0.0, 0.0, 0.0],
            ..case("calibration red saturation +100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, -100.0, 0.0, 0.0, 0.0, 0.0],
            ..case("calibration red saturation -100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, 100.0, 0.0, 0.0, 0.0],
            ..case("calibration green hue +100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, -100.0, 0.0, 0.0, 0.0],
            ..case("calibration green hue -100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, 0.0, 100.0, 0.0, 0.0],
            ..case("calibration green saturation +100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, 0.0, -100.0, 0.0, 0.0],
            ..case("calibration green saturation -100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, 0.0, 0.0, 100.0, 0.0],
            ..case("calibration blue hue +100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, 0.0, 0.0, -100.0, 0.0],
            ..case("calibration blue hue -100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 100.0],
            ..case("calibration blue saturation +100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -100.0],
            ..case("calibration blue saturation -100 (end)", [0.0; 3], vec![])
        },
        Case {
            calibration: [-30.0, 45.0, -40.0, -25.0, 60.0, 35.0, -50.0],
            ..case("calibration all together", [0.0; 3], vec![])
        },
        Case {
            calibration: [20.0, -35.0, 25.0, 40.0, -30.0, -20.0, 30.0],
            hue: 25.0,
            hsl: bands(&[(0, [30.0, 20.0, -15.0]), (5, [-40.0, 30.0, 20.0])]),
            ..case(
                "calibration with hsl, hue +25, saturation +20, vibrance -10 and exposure +0.5",
                [0.5, 20.0, -10.0],
                vec![],
            )
        },
        Case {
            calibration: [35.0, 30.0, -20.0, -40.0, 25.0, 50.0, 30.0],
            hsl: bands(&[(2, [20.0, 30.0, 10.0])]),
            ..case(
                "calibration under two masks of exposure, saturation, hue and hsl",
                [0.2, 10.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.8,
                        saturation: 25.0,
                        hue: 40.0,
                        hsl: bands(&[(0, [30.0, -30.0, 20.0])]),
                        ..Default::default()
                    },
                    MaskSpec {
                        exposure: -0.6,
                        hue: -30.0,
                        hsl: bands(&[(5, [-30.0, 40.0, -20.0])]),
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        Case {
            calibration: [10.0, 15.0, 10.0, -10.0, 20.0, -15.0, 10.0],
            ..case(
                "calibration under 32 masks of saturation +3",
                [0.0; 3],
                vec![colour(3.0, 0.0, false); crate::image_processing::MAX_MASKS],
            )
        },
        Case {
            whites: 100.0,
            ..case("whites +100 (end)", [0.0; 3], vec![])
        },
        Case {
            whites: 45.0,
            ..case("whites +45", [0.0; 3], vec![])
        },
        Case {
            whites: 5.0,
            ..case("whites +5", [0.0; 3], vec![])
        },
        Case {
            whites: -60.0,
            ..case("whites -60 (the tone tool's)", [0.0; 3], vec![])
        },
        Case {
            whites: 70.0,
            hue: 20.0,
            calibration: [10.0, 15.0, 10.0, -10.0, 20.0, -15.0, 10.0],
            ..case(
                "whites +70 with exposure +0.7, saturation +20, hue and calibration",
                [0.7, 20.0, 0.0],
                vec![],
            )
        },
        Case {
            whites: 60.0,
            ..case("whites +60 with exposure -1.2", [-1.2, 0.0, 0.0], vec![])
        },
        Case {
            whites: 60.0,
            blacks: -60.0,
            ..case("whites +60 and blacks -60", [0.3, 0.0, 0.0], vec![])
        },
        case(
            "mask whites +50 over 0",
            [0.0; 3],
            vec![whites_mask(50.0, false)],
        ),
        Case {
            whites: -30.0,
            ..case(
                "mask whites +50 over -30",
                [0.0; 3],
                vec![whites_mask(50.0, false)],
            )
        },
        Case {
            whites: 40.0,
            ..case(
                "mask whites -60 over +40",
                [0.0; 3],
                vec![whites_mask(-60.0, false)],
            )
        },
        Case {
            whites: 20.0,
            ..case(
                "inverted mask whites +80 over +20",
                [0.3, 0.0, 0.0],
                vec![whites_mask(80.0, true)],
            )
        },
        case(
            "two overlapping masks, whites +60 and +30 inverted",
            [0.0; 3],
            vec![whites_mask(60.0, false), whites_mask(30.0, true)],
        ),
        Case {
            whites: -25.0,
            ..case(
                "two masks of exposure and whites, over -25",
                [0.4, 0.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.8,
                        whites: 70.0,
                        ..Default::default()
                    },
                    MaskSpec {
                        exposure: -0.5,
                        whites: 35.0,
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        case(
            "32 masks of whites +3",
            [0.0; 3],
            vec![whites_mask(3.0, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            dehaze: 100.0,
            ..case("dehaze +100 (end)", [0.0; 3], vec![])
        },
        Case {
            dehaze: 50.0,
            ..case("dehaze +50", [0.0; 3], vec![])
        },
        Case {
            dehaze: 12.0,
            ..case("dehaze +12", [0.0; 3], vec![])
        },
        Case {
            dehaze: -100.0,
            ..case("dehaze -100 (end)", [0.0; 3], vec![])
        },
        Case {
            dehaze: -40.0,
            ..case("dehaze -40", [0.0; 3], vec![])
        },
        Case {
            dehaze: -8.0,
            ..case("dehaze -8", [0.0; 3], vec![])
        },
        Case {
            dehaze: 60.0,
            ..case("dehaze +60 with exposure +1.1", [1.1, 0.0, 0.0], vec![])
        },
        Case {
            dehaze: -50.0,
            whites: 40.0,
            ..case("dehaze -50 and whites +40", [-0.6, 0.0, 0.0], vec![])
        },
        case(
            "mask dehaze +60 over 0",
            [0.0; 3],
            vec![dehaze_mask(60.0, false)],
        ),
        Case {
            dehaze: -30.0,
            ..case(
                "mask dehaze +50 over -30",
                [0.0; 3],
                vec![dehaze_mask(50.0, false)],
            )
        },
        Case {
            dehaze: 40.0,
            ..case(
                "mask dehaze -80 over +40",
                [0.0; 3],
                vec![dehaze_mask(-80.0, false)],
            )
        },
        Case {
            dehaze: 20.0,
            ..case(
                "inverted mask dehaze +70 over +20",
                [0.0; 3],
                vec![dehaze_mask(70.0, true)],
            )
        },
        Case {
            dehaze: 25.0,
            ..case(
                "two masks of exposure and dehaze, over +25",
                [0.4, 0.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.9,
                        dehaze: 60.0,
                        ..Default::default()
                    },
                    MaskSpec {
                        exposure: -0.7,
                        dehaze: -45.0,
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        case(
            "32 masks of dehaze +3",
            [0.0; 3],
            vec![dehaze_mask(3.0, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            shadows: 100.0,
            ..case("shadows +100 (end)", [0.0; 3], vec![])
        },
        Case {
            shadows: 40.0,
            ..case("shadows +40", [0.0; 3], vec![])
        },
        Case {
            shadows: -60.0,
            ..case("shadows -60", [0.0; 3], vec![])
        },
        Case {
            highlights: -100.0,
            ..case("highlights -100 (end)", [0.0; 3], vec![])
        },
        Case {
            highlights: 50.0,
            ..case("highlights +50", [0.0; 3], vec![])
        },
        Case {
            highlights: -35.0,
            ..case("highlights -35", [0.0; 3], vec![])
        },
        Case {
            shadows: 60.0,
            highlights: -60.0,
            ..case("shadows +60 and highlights -60", [0.0; 3], vec![])
        },
        Case {
            shadows: 50.0,
            highlights: 30.0,
            ..case("shadows +50 and highlights +30", [0.0; 3], vec![])
        },
        Case {
            shadows: 70.0,
            highlights: -20.0,
            ..case(
                "shadows +70, highlights -20 with exposure +0.9",
                [0.9, 0.0, 0.0],
                vec![],
            )
        },
        Case {
            shadows: 55.0,
            dehaze: 60.0,
            ..case(
                "shadows +55 and dehaze +60 with exposure -0.5",
                [-0.5, 0.0, 0.0],
                vec![],
            )
        },
        Case {
            highlights: -40.0,
            dehaze: -50.0,
            whites: 30.0,
            ..case(
                "highlights -40, dehaze -50 and whites +30",
                [0.3, 0.0, 0.0],
                vec![],
            )
        },
        case(
            "mask shadows +50 over 0",
            [0.0; 3],
            vec![tone_mask(50.0, 0.0, false)],
        ),
        Case {
            highlights: 20.0,
            ..case(
                "mask highlights -60 over +20",
                [0.0; 3],
                vec![tone_mask(0.0, -60.0, false)],
            )
        },
        Case {
            shadows: -30.0,
            highlights: 25.0,
            ..case(
                "inverted mask shadows +80, highlights -40 over -30 and +25",
                [0.0; 3],
                vec![tone_mask(80.0, -40.0, true)],
            )
        },
        Case {
            shadows: 25.0,
            dehaze: 30.0,
            ..case(
                "two masks of exposure, shadows and dehaze, over +25",
                [0.4, 0.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.8,
                        shadows: 60.0,
                        dehaze: 40.0,
                        ..Default::default()
                    },
                    MaskSpec {
                        exposure: -0.6,
                        highlights: -50.0,
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        case(
            "32 masks of shadows +3",
            [0.0; 3],
            vec![tone_mask(3.0, 0.0, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            contrast: 100.0,
            ..case("contrast +100 (end)", [0.0; 3], vec![])
        },
        Case {
            contrast: -100.0,
            ..case("contrast -100 (end)", [0.0; 3], vec![])
        },
        Case {
            contrast: 35.0,
            ..case("contrast +35", [0.0; 3], vec![])
        },
        Case {
            contrast: -45.0,
            ..case("contrast -45", [0.0; 3], vec![])
        },
        Case {
            contrast: 40.0,
            ..case("contrast +40 with exposure +0.8", [0.8, 0.0, 0.0], vec![])
        },
        Case {
            contrast: -30.0,
            shadows: 40.0,
            highlights: -30.0,
            whites: 20.0,
            blacks: -20.0,
            ..case(
                "contrast -30 with shadows, highlights, whites and blacks",
                [-0.4, 0.0, 0.0],
                vec![],
            )
        },
        Case {
            contrast: 25.0,
            highlights: -60.0,
            ..case("contrast +25 and highlights -60", [0.0; 3], vec![])
        },
        case(
            "mask contrast +60 over 0",
            [0.0; 3],
            vec![contrast_mask(60.0, false)],
        ),
        Case {
            contrast: -30.0,
            ..case(
                "mask contrast +50 over -30",
                [0.0; 3],
                vec![contrast_mask(50.0, false)],
            )
        },
        Case {
            contrast: 40.0,
            ..case(
                "inverted mask contrast -70 over +40",
                [0.0; 3],
                vec![contrast_mask(-70.0, true)],
            )
        },
        Case {
            contrast: 20.0,
            ..case(
                "two masks of exposure, contrast and shadows, over +20",
                [0.2, 0.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.5,
                        contrast: 45.0,
                        ..Default::default()
                    },
                    MaskSpec {
                        exposure: -0.6,
                        contrast: -35.0,
                        shadows: 30.0,
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        case(
            "32 masks of contrast +3",
            [0.0; 3],
            vec![contrast_mask(3.0, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            light: Some([3200.0, 0.0]),
            ..case("light 3200 K", [0.0; 3], vec![])
        },
        Case {
            light: Some([9500.0, 0.0]),
            ..case("light 9500 K", [0.0; 3], vec![])
        },
        Case {
            light: Some([2000.0, 150.0]),
            ..case("light 2000 K, tint +150 (end)", [0.0; 3], vec![])
        },
        Case {
            light: Some([50000.0, -150.0]),
            ..case("light 50000 K, tint -150 (end)", [0.0; 3], vec![])
        },
        Case {
            light: Some([5600.0, 45.0]),
            ..case(
                "light 5600 K, tint +45 with exposure +0.6",
                [0.6, 0.0, 0.0],
                vec![],
            )
        },
        Case {
            light: Some([4300.0, -30.0]),
            ..case(
                "light 4300 K, tint -30 and saturation +30",
                [0.0, 30.0, 0.0],
                vec![],
            )
        },
        case(
            "mask light warmer over the photo's own",
            [0.0; 3],
            vec![light_mask([0.12, -0.03, -0.2], false)],
        ),
        Case {
            light: Some([7000.0, 20.0]),
            ..case(
                "inverted mask light cooler over 7000 K",
                [0.0; 3],
                vec![light_mask([-0.1, 0.02, 0.15], true)],
            )
        },
        Case {
            light: Some([3800.0, -15.0]),
            ..case(
                "two masks of exposure and light over 3800 K",
                [0.2, 0.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.4,
                        wb: [0.08, 0.0, -0.1],
                        ..Default::default()
                    },
                    MaskSpec {
                        exposure: -0.5,
                        wb: [-0.15, 0.04, 0.12],
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        case(
            "32 masks of light",
            [0.0; 3],
            vec![light_mask([0.01, 0.0, -0.01], false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            blacks: -100.0,
            ..case("blacks -100 (end)", [0.0; 3], vec![])
        },
        Case {
            blacks: -45.0,
            ..case("blacks -45", [0.0; 3], vec![])
        },
        Case {
            blacks: -5.0,
            ..case("blacks -5", [0.0; 3], vec![])
        },
        Case {
            blacks: 60.0,
            ..case("blacks +60 (the tone tool's)", [0.0; 3], vec![])
        },
        Case {
            blacks: -70.0,
            hue: 20.0,
            calibration: [10.0, 15.0, 10.0, -10.0, 20.0, -15.0, 10.0],
            ..case(
                "blacks -70 with exposure +0.7, saturation +20, hue and calibration",
                [0.7, 20.0, 0.0],
                vec![],
            )
        },
        Case {
            blacks: -60.0,
            ..case("blacks -60 with exposure -1.2", [-1.2, 0.0, 0.0], vec![])
        },
        case(
            "mask blacks -50 over 0",
            [0.0; 3],
            vec![blacks_mask(-50.0, false)],
        ),
        Case {
            blacks: 30.0,
            ..case(
                "mask blacks -50 over +30",
                [0.0; 3],
                vec![blacks_mask(-50.0, false)],
            )
        },
        Case {
            blacks: -40.0,
            ..case(
                "mask blacks +60 over -40",
                [0.0; 3],
                vec![blacks_mask(60.0, false)],
            )
        },
        Case {
            blacks: -20.0,
            ..case(
                "inverted mask blacks -80 over -20",
                [0.3, 0.0, 0.0],
                vec![blacks_mask(-80.0, true)],
            )
        },
        case(
            "two overlapping masks, blacks -60 and -30 inverted",
            [0.0; 3],
            vec![blacks_mask(-60.0, false), blacks_mask(-30.0, true)],
        ),
        Case {
            blacks: 25.0,
            ..case(
                "two masks of exposure and blacks, over +25",
                [0.4, 0.0, 0.0],
                vec![
                    MaskSpec {
                        exposure: 0.8,
                        blacks: -70.0,
                        ..Default::default()
                    },
                    MaskSpec {
                        exposure: -0.5,
                        blacks: -35.0,
                        invert: true,
                        ..Default::default()
                    },
                ],
            )
        },
        case(
            "32 masks of blacks -3",
            [0.0; 3],
            vec![blacks_mask(-3.0, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            grade: Some(GRADE_ENDS),
            ..case("grading at the ends", [0.0; 3], vec![])
        },
        Case {
            grade: Some(GRADE_MID),
            ..case("grading mid", [0.0; 3], vec![])
        },
        Case {
            grade: Some(GRADE_MID),
            blacks: -30.0,
            hue: 20.0,
            ..case(
                "grading with exposure +0.6, saturation +25, blacks and hue",
                [0.6, 25.0, 0.0],
                vec![],
            )
        },
        case(
            "mask grading over none",
            [0.0; 3],
            vec![grade_mask(GRADE_MID_F, false)],
        ),
        Case {
            grade: Some(GRADE_ENDS),
            ..case(
                "mask grading over the photo's",
                [0.0; 3],
                vec![grade_mask(GRADE_MID_F, false)],
            )
        },
        case(
            "inverted mask grading at the ends",
            [0.0; 3],
            vec![grade_mask(GRADE_ENDS_F, true)],
        ),
        Case {
            grade: Some(GRADE_MID),
            ..case(
                "two overlapping masks, grading and exposure, one inverted",
                [0.0; 3],
                vec![
                    MaskSpec {
                        exposure: 0.7,
                        grade: Some(GRADE_MID_F),
                        ..Default::default()
                    },
                    grade_mask(GRADE_ENDS_F, true),
                ],
            )
        },
        case(
            "32 masks of grading",
            [0.0; 3],
            vec![grade_mask(GRADE_MID_F, false); crate::image_processing::MAX_MASKS],
        ),
        Case {
            black_white: Some([0.0; 8]),
            ..case(
                "black & white, saturation +60 and vibrance +40",
                [0.0, 60.0, 40.0],
                vec![colour(30.0, 30.0, false)],
            )
        },
        Case {
            black_white: Some([40.0, 30.0, -20.0, 60.0, -50.0, -80.0, 25.0, 100.0]),
            ..case("black & white, a mix", [0.0; 3], vec![])
        },
        Case {
            black_white: Some([-100.0, 100.0, -100.0, 100.0, -100.0, 100.0, -100.0, 100.0]),
            ..case("black & white, a mix at its ends", [0.0; 3], vec![])
        },
        Case {
            black_white: Some([40.0, 30.0, -20.0, 60.0, -50.0, -80.0, 25.0, 100.0]),
            hue: 40.0,
            calibration: [10.0, 30.0, 20.0, -30.0, 40.0, 50.0, -60.0],
            blacks: -40.0,
            grade: Some(GRADE_MID),
            ..case(
                "black & white, a mix, with exposure, hue, calibration, blacks and grading",
                [0.7, 30.0, 20.0],
                vec![],
            )
        },
        Case {
            black_white: Some([40.0, 30.0, -20.0, 60.0, -50.0, -80.0, 25.0, 100.0]),
            grade: Some(GRADE_ENDS),
            ..case(
                "black & white, a mix, under two masks of exposure, saturation and hue, one graded",
                [0.0; 3],
                vec![
                    MaskSpec {
                        exposure: 0.7,
                        saturation: 40.0,
                        hue: 60.0,
                        ..Default::default()
                    },
                    grade_mask(GRADE_MID_F, true),
                ],
            )
        },
    ];
    println!("case | photo | mean | p95 | max");
    let mut worst: f64 = 0.0;
    for (i, path) in raws
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .enumerate()
    {
        let photo = open(path);
        let image = crate::image_processing::downscale_f32_image(&photo.full, long, long);
        let mut at_rest: Option<DynamicImage> = None;
        let mut standard: Option<DynamicImage> = None;
        let mut fitted_one: Option<DynamicImage> = None;
        for Case {
            name,
            sliders,
            masks,
            black_white,
            hue,
            hsl,
            calibration,
            blacks,
            whites,
            dehaze,
            grade,
            shadows,
            highlights,
            contrast,
            curves,
            light,
            rendering,
        } in &cases
        {
            let name = *name;
            let mut edit = fixture_edit();
            edit["exposure"] = json!(sliders[0]);
            edit["saturation"] = json!(sliders[1]);
            edit["vibrance"] = json!(sliders[2]);
            edit["hue"] = json!(*hue);
            edit["blacks"] = json!(*blacks);
            edit["whites"] = json!(*whites);
            edit["dehaze"] = json!(*dehaze);
            edit["shadows"] = json!(*shadows);
            edit["highlights"] = json!(*highlights);
            edit["contrast"] = json!(*contrast);
            edit["curves"] = curves_preset(*curves);
            if let Some((rendering, ev)) = rendering {
                let (name, points) = match rendering {
                    Rendering::Standard => (
                        crate::mods::dng_standard::MODE.to_string(),
                        crate::mods::dng_standard::curve_points(*ev),
                    ),
                    Rendering::Linear => (
                        crate::mods::dng_standard::LINEAR_MODE.to_string(),
                        crate::mods::dng_standard::linear_points(*ev),
                    ),
                    Rendering::Fitted(variant) => {
                        crate::mods::camera_look::keep_fitted_for_test(
                            &photo.path,
                            fitted_look(*variant),
                        );
                        (
                            crate::mods::camera_look::MODE.to_string(),
                            crate::mods::dng_standard::curve_points(*ev),
                        )
                    }
                    Rendering::Film(n) => (
                        format!(
                            "{}{}",
                            crate::mods::fuji_ish::PREFIX,
                            crate::mods::fuji_ish::names()[*n - 1]
                        ),
                        crate::mods::dng_standard::curve_points(*ev),
                    ),
                };
                edit["rawToneRendering"] = json!(name);
                edit["rawToneCurveMode"] = json!(name);
                edit["rawToneCurve"] = points
                    .iter()
                    .map(|p| json!({ "x": p.x, "y": p.y }))
                    .collect();
            }
            if let Some([kelvin, tint]) = light {
                edit["whiteBalance"] = json!({ "temperature": kelvin, "tint": tint });
            }
            edit["colorCalibration"] = {
                let keys = [
                    "shadowsTint",
                    "redHue",
                    "redSaturation",
                    "greenHue",
                    "greenSaturation",
                    "blueHue",
                    "blueSaturation",
                ];
                let mut all = serde_json::Map::new();
                for (key, v) in keys.iter().zip(calibration) {
                    all.insert(key.to_string(), json!(v));
                }
                serde_json::Value::Object(all)
            };
            edit["hsl"] = {
                let keys = [
                    "reds", "oranges", "yellows", "greens", "aquas", "blues", "purples", "magentas",
                ];
                let mut all = serde_json::Map::new();
                for (key, [h, s, l]) in keys.iter().zip(hsl) {
                    all.insert(
                        key.to_string(),
                        json!({ "hue": h, "saturation": s, "luminance": l }),
                    );
                }
                serde_json::Value::Object(all)
            };
            edit["colorGrading"] = match grade {
                Some(g) => {
                    let wheel = |at: usize| json!({ "hue": g[at], "saturation": g[at + 1], "luminance": g[at + 2] });
                    json!({
                        "agLightroom": 1,
                        "shadows": wheel(0), "midtones": wheel(3), "highlights": wheel(6), "global": wheel(9),
                        "blending": g[12], "balance": g[13],
                    })
                }
                // RapidRAW's own block, at rest.
                None => json!({}),
            };
            edit["agBlackWhite"]["enabled"] = json!(black_white.is_some());
            if let Some(mix) = black_white {
                for (band, v) in crate::mods::black_white::BANDS.iter().zip(mix) {
                    edit["agBlackWhite"][*band] = json!(v);
                }
            }
            let side = |engine| Config {
                name: name.into(),
                edit: edit.clone(),
                engine,
                masks: masks.clone(),
            };
            let a = render(&ctx, &photo, &image, &side(ProcessingEngine::Classic));
            // The cases that move a colour do move it, or "equal" proves nothing.
            if name == "rest" {
                at_rest = Some(a.clone());
            } else if name == "calibration red hue +100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(
                    moved.max > 0.3,
                    "calibration red hue moved by {}",
                    moved.max
                );
            } else if name == "hsl red hue +100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 0.5, "hsl red hue moved by {}", moved.max);
            } else if name == "hue +180 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "hue +180 moved by {}", moved.max);
            } else if name.starts_with("curves, ") || name.starts_with("rendering, ") {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "{name} moved by {}", moved.max);
                // A fitted look is drawn, not a fallback (which would be the same picture for
                // both): the look that replaced it draws another picture at the same offset.
                match name {
                    "rendering, DNG Standard at +0.7 EV" => standard = Some(a.clone()),
                    "rendering, a fitted look" => {
                        let own = difference(standard.as_ref().expect("DNG Standard first"), &a);
                        assert!(
                            own.max > 1.0,
                            "a fitted look drew as DNG Standard: {}",
                            own.max
                        );
                        fitted_one = Some(a.clone());
                    }
                    "rendering, a fitted look replaced by another" => {
                        let other = difference(fitted_one.as_ref().expect("the first fit"), &a);
                        assert!(other.max > 1.0, "the replaced look was kept: {}", other.max);
                    }
                    _ => {}
                }
            } else if name == "whites +100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "whites +100 moved by {}", moved.max);
            } else if name == "dehaze +100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "dehaze +100 moved by {}", moved.max);
            } else if name == "dehaze -100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "dehaze -100 moved by {}", moved.max);
            } else if name == "shadows +100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "shadows +100 moved by {}", moved.max);
            } else if name == "highlights -100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "highlights -100 moved by {}", moved.max);
            } else if name == "blacks -100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "blacks -100 moved by {}", moved.max);
            } else if name == "grading mid" || name == "mask grading over none" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "{name} moved by {}", moved.max);
            } else if name == "saturation +100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &a);
                assert!(moved.max > 1.0, "saturation +100 moved by {}", moved.max);
            }
            let b = render(&ctx, &photo, &image, &side(ProcessingEngine::Argentum));
            if name == "whites +100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &b);
                assert!(
                    moved.max > 1.0,
                    "the engine's whites +100 moved by {}",
                    moved.max
                );
            }
            if [
                "dehaze +100 (end)",
                "dehaze -100 (end)",
                "grading mid",
                "mask grading over none",
                "shadows +100 (end)",
                "highlights -100 (end)",
            ]
            .contains(&name)
            {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &b);
                assert!(
                    moved.max > 1.0,
                    "the engine's {name} moved by {}",
                    moved.max
                );
            }
            if name == "blacks -100 (end)" {
                let moved = difference(at_rest.as_ref().expect("rest comes first"), &b);
                assert!(
                    moved.max > 1.0,
                    "the engine's blacks -100 moved by {}",
                    moved.max
                );
            }
            let d = difference(&a, &b);
            println!(
                "{name} | photo {i} | {:.5} | {:.5} | {:.5}",
                d.mean, d.p95, d.max
            );
            if name == "rest" {
                assert_eq!(d.max, 0.0, "{name} on photo {i} is not identical");
            }
            worst = worst.max(d.max);
        }
    }
    // The engine's pipelines were built, not Classic's again.
    ctx.pipelines.select(ProcessingEngine::Argentum);
    let built = ctx
        .pipelines
        .get(&ctx.device, crate::mods::export_precision::Precision::High);
    assert_eq!(built.unwrap().engine, ProcessingEngine::Argentum);
    ctx.pipelines.select(ProcessingEngine::Classic);
    assert!(worst < 0.5, "the worst pixel moved {worst} ΔE2000");
}

#[test]
fn the_measure_compares_colours_not_the_clipping_view() {
    // The newest fixture sets a clipping view; left on, a channel within 5e-8 of its
    // threshold in one renderer and under it in the other is 24 ΔE (see `fixture_edit`).
    assert_eq!(fixture_edit()["showClipping"], json!(0));
}
