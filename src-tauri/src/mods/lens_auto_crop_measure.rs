//! Measurements behind the lens geometry of RapidRAW f9d95eaa7
//! (`lens_auto_crop.rs`, `lens_radial.rs`), run by hand:
//!
//! ```text
//! AG_OUT=<dir> [AG_RAWS=<a>;<b>;...] cargo test --lib lens_auto_crop_measure -- --ignored --nocapture
//! ```
//!
//! 1. Every distortion row of the bundled lensfun database, at its calibrated
//!    focal length, on a 3:2 photo of the profile's own frame and on a 1.6x
//!    body: the crop 1.6.6 took (eight points), RapidRAW f9d95eaa7's (exact),
//!    and a dense border scan (`lens_auto_crop::tests::dense_scale`). How many
//!    rows 1.6.6 crops short (a black edge, and how many of a 6000 x 4000
//!    frame's edge pixels sample outside the photo), and how far each crops
//!    past the scan (`sweep.tsv` in AG_OUT).
//! 2. The photos named in AG_RAWS, each with its own lens: the zoom before and
//!    after, how far the corner moves (pixels at full size), and ΔE2000 per
//!    pixel between the edit saved before and a new edit (decoded, linear,
//!    1600 px), with the lens alone and with Distortion at +20 and -20.

use crate::image_processing::{GeometryParams, get_geometry_params_from_json, warp_image_geometry};
use crate::lens_correction::{CalibrationElement as E, LensDatabase};
use crate::mods::highlight_rule::Rule;
use crate::mods::lens_auto_crop::{scale, tests::dense_scale};
use crate::mods::lens_radial::{LensGeometry, Radial};

const BEFORE: Rule = Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone;

fn database() -> LensDatabase {
    crate::lens_correction::read_lensfun_dir(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/lensfun_db"
    )))
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() as f64 * p) as usize).min(sorted.len() - 1)]
}

/// The dense scan at the sweep's scale: every edge pixel's distance from
/// the centre (the top and right edges of a quarter frame; the warp is
/// radial), against how far out the warp reaches from each of 100,000
/// radii, the reach read on the safe side. Checked against the brute force
/// (`dense_scale`) on the first rows.
fn fine_scale(cx: f64, cy: f64, factor: impl Fn(f64) -> f64) -> f64 {
    const STEPS: usize = 100_000;
    let hd = cx.hypot(cy);
    let mut furthest = 0.0f64;
    let reach: Vec<f64> = (0..=STEPS)
        .map(|i| {
            let r = hd * i as f64 / STEPS as f64;
            furthest = furthest.max(r * factor(r));
            furthest
        })
        .collect();
    let border = (0..=cx as usize)
        .map(|x| (x as f64).hypot(cy))
        .chain((0..=cy as usize).map(|y| cx.hypot(y as f64)));
    border
        .filter_map(|b| {
            let i = reach.partition_point(|&s| s <= b);
            (i <= STEPS).then(|| b / (hd * (i - 1) as f64 / STEPS as f64))
        })
        .fold(1.0, f64::max)
}

/// How many edge pixels of a `w` x `h` frame sample outside the photo at
/// `zoom`.
fn edge_pixels_outside(w: f64, h: f64, zoom: f64, factor: impl Fn(f64) -> f64) -> usize {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let edge = (0..w as usize)
        .flat_map(|x| [(x as f64 + 0.5, 0.5), (x as f64 + 0.5, h - 0.5)])
        .chain((0..h as usize).flat_map(|y| [(0.5, y as f64 + 0.5), (w - 0.5, y as f64 + 0.5)]));
    edge.filter(|&(x, y)| {
        let (dx, dy) = ((x - cx) / zoom, (y - cy) / zoom);
        let f = factor(dx.hypot(dy));
        (dx * f).abs() > cx || (dy * f).abs() > cy
    })
    .count()
}

#[test]
#[ignore = "measurement over the bundled database; writes to AG_OUT"]
fn every_profile_and_the_sheet_raws() {
    use std::fmt::Write as _;
    let db = database();
    let out = std::path::PathBuf::from(std::env::var("AG_OUT").expect("AG_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let (w, h) = (6000.0f64, 4000.0f64);
    let (cx, cy) = (w / 2.0, h / 2.0);

    let mut report = String::from(
        "lens\tfocal\tmodel\tframe\tdense\tours\ttheirs\tours_over_%\ttheirs_over_%\tours_edge_px_outside\n",
    );
    for (frame, body) in [("own 3:2", None), ("1.6x body", Some(1.6f64))] {
        let (mut rows, mut short, mut short_px) = (0usize, 0usize, Vec::new());
        let (mut ours_over, mut theirs_over) = (Vec::new(), Vec::new());
        let mut theirs_short = 0usize;
        for lens in &db.lenses {
            let Some(cal) = &lens.calibration else {
                continue;
            };
            let frame_scale = match body {
                None => 1.0,
                Some(crop) => match lens.cropfactor {
                    Some(own) if f64::from(own) / crop <= 1.0 + 1e-3 => f64::from(own) / crop,
                    _ => continue,
                },
            };
            for e in &cal.elements {
                let E::Distortion(d) = e else { continue };
                if !matches!(d.model.as_str(), "poly3" | "poly5" | "ptlens") {
                    continue;
                }
                let Some(raw) = lens.get_distortion_params(d.focal, None, None) else {
                    continue;
                };
                let p = crate::mods::lens_units::in_renderer_units(raw, lens, frame_scale);
                if [p.k1, p.k2, p.k3].iter().all(|k| k.abs() <= 1e-6) {
                    continue;
                }
                let params = |lens_geometry| GeometryParams {
                    lens_dist_k1: p.k1 as f32,
                    lens_dist_k2: p.k2 as f32,
                    lens_dist_k3: p.k3 as f32,
                    lens_model: p.model,
                    lens_geometry,
                    ..GeometryParams::default()
                };
                let legacy = params(LensGeometry::Legacy);
                let exact = params(LensGeometry::Exact);
                let radial = Radial::new(&exact, cx.hypot(cy), 1.0 / (cx * cx + cy * cy));
                let factor = |r: f64| radial.factor(r);
                let dense = fine_scale(cx, cy, factor);
                if rows < 20 {
                    let brute = dense_scale(cx, cy, factor);
                    assert!(
                        (dense / brute - 1.0).abs() < 2e-4,
                        "{dense} against {brute}"
                    );
                }
                let ours = scale(&legacy, w as f32, h as f32);
                let theirs = scale(&exact, w as f32, h as f32);
                rows += 1;
                let outside = edge_pixels_outside(w, h, ours, factor);
                if outside > 0 {
                    short += 1;
                    short_px.push(outside as f64);
                }
                if edge_pixels_outside(w, h, theirs, factor) > 0 {
                    theirs_short += 1;
                }
                let over = |z: f64| (z / dense - 1.0) * 100.0;
                ours_over.push(over(ours));
                theirs_over.push(over(theirs));
                writeln!(
                    report,
                    "{}\t{}\t{}\t{frame}\t{dense:.5}\t{ours:.5}\t{theirs:.5}\t{:.3}\t{:.3}\t{outside}",
                    lens.get_full_model_name(),
                    d.focal,
                    d.model,
                    over(ours),
                    over(theirs),
                )
                .unwrap();
            }
        }
        ours_over.sort_by(f64::total_cmp);
        theirs_over.sort_by(f64::total_cmp);
        short_px.sort_by(f64::total_cmp);
        let stats = |v: &[f64]| {
            format!(
                "median {:.3}%, p95 {:.3}%, max {:.3}%, {:.1}% of rows over 0.5%",
                percentile(v, 0.5),
                percentile(v, 0.95),
                v[v.len() - 1],
                v.iter().filter(|x| **x > 0.5).count() as f64 * 100.0 / v.len() as f64
            )
        };
        println!("{frame}: {rows} distortion rows");
        println!(
            "  1.6.6 (eight points): {short} rows ({:.1}%) short of the scan, a black edge; edge pixels outside of 20,000: median {}, max {}",
            short as f64 * 100.0 / rows as f64,
            if short_px.is_empty() {
                0.0
            } else {
                percentile(&short_px, 0.5)
            },
            short_px.last().copied().unwrap_or(0.0),
        );
        println!("  1.6.6 over the scan: {}", stats(&ours_over));
        println!(
            "  f9d95eaa7 (exact): {theirs_short} rows short; over the scan: {}",
            stats(&theirs_over)
        );
    }
    std::fs::write(out.join("sweep.tsv"), &report).unwrap();

    let Ok(raws) = std::env::var("AG_RAWS") else {
        return;
    };
    for photo in raws.split(';').filter(|p| !p.is_empty()) {
        sheet_raw(&db, photo);
    }
}

/// One photo with its own lens, an edit saved before against a new edit.
fn sheet_raw(db: &LensDatabase, photo: &str) {
    let bytes = std::fs::read(photo).expect("a photo");
    let exif = crate::mods::lens_name::with_lens(
        crate::exif_processing::read_exif_data_from_bytes(photo, &bytes),
        &bytes,
    );
    let get = |k: &str| exif.get(k).cloned().unwrap_or_default();
    let name = photo.rsplit(['/', '\\']).next().unwrap_or(photo);
    let Some((maker, display)) = crate::lens_correction::find_best_lens_match(
        db,
        &get("Make"),
        &get("LensModel"),
        &get("Model"),
        &crate::mods::lens_shot::MatchShot::from_exif(&exif),
    ) else {
        println!("{name}: no lens");
        return;
    };
    let Some(params) = crate::lens_correction::resolve_lens_params(db, &maker, &display, &exif)
    else {
        println!("{name}: {display}, no profile at its focal length");
        return;
    };
    let image = crate::image_loader::load_base_image_from_bytes(
        &bytes,
        photo,
        false,
        &crate::app_settings::AppSettings::default(),
        None,
    )
    .expect("decodes");
    let (full_w, full_h) = (image.width() as f64, image.height() as f64);
    let small = image.resize(1600, 1600, image::imageops::FilterType::Triangle);
    let (sw, sh) = (small.width() as f32, small.height() as f32);
    for slider in [0, 20, -20] {
        let edit = serde_json::json!({
            "lensMaker": maker,
            "lensModel": display,
            "lensCorrectionMode": "auto",
            "lensDistortionParams": params,
            "transformDistortion": slider,
        });
        let before = get_geometry_params_from_json(&edit, BEFORE);
        let now = get_geometry_params_from_json(&edit, Rule::LATEST);
        let (z_before, z_now) = (scale(&before, sw, sh), scale(&now, sw, sh));
        // Where the frame's corner samples the photo, as a share of the
        // half-diagonal, and how far that moves at full size.
        let corner = |p: &GeometryParams, zoom: f64| {
            let (cx, cy) = (sw as f64 / 2.0, sh as f64 / 2.0);
            let hd = cx.hypot(cy);
            let radial = Radial::new(p, hd, 1.0 / (cx * cx + cy * cy));
            radial.factor(hd / zoom) / zoom
        };
        let shift_px = (corner(&now, z_now) - corner(&before, z_before)).abs()
            * (full_w / 2.0).hypot(full_h / 2.0);
        let a = warp_image_geometry(&small, before).to_rgb32f();
        let b = warp_image_geometry(&small, now).to_rgb32f();
        let mut de: Vec<f64> = a
            .pixels()
            .zip(b.pixels())
            .map(|(a, b)| {
                let c = |p: &image::Rgb<f32>| p.0.map(|v| v.clamp(0., 1.));
                argentum_engine::colour::delta_e2000(
                    argentum_engine::colour::lab(c(a)),
                    argentum_engine::colour::lab(c(b)),
                )
            })
            .collect();
        de.sort_by(f64::total_cmp);
        let n = de.len() as f64;
        println!(
            "{name} | {} | Distortion {slider:+}: zoom {z_before:.4} -> {z_now:.4}; corner moves {shift_px:.1} px; ΔE2000 mean {:.3}, p99 {:.3}, max {:.3}, {:.1}% of pixels over 1",
            display,
            de.iter().sum::<f64>() / n,
            percentile(&de, 0.99),
            de[de.len() - 1],
            de.iter().filter(|v| **v > 1.0).count() as f64 * 100.0 / n,
        );
    }
}
