//! Auto-Matched's curve from a photo and the JPEG its camera embedded in it,
//! matched pixel for pixel: the app's side of the engine's fit
//! (`rm_camera_look::matched_tone`). `raw_tone` matches the two frame to
//! frame when this cannot line them up.

use crate::mods::camera_look::{preview, stage_of};
use crate::mods::raw_tone::ToneCurvePoint;
use argentum_engine::rm_camera_look::{Preview, matched_tone};
use image::DynamicImage;

/// The camera's tone curve for the photo at `path`, from `raw`, the photo
/// as it decodes, and the JPEG embedded in `bytes`; or why the two can't be
/// matched pixel for pixel.
pub fn curve(raw: &DynamicImage, bytes: &[u8], path: &str) -> Result<Vec<ToneCurvePoint>, String> {
    matched_curve(raw, preview(bytes, path)?, path)
}

/// The camera's tone curve from `raw`, the photo at `path` as it decodes,
/// and `jpeg`, the camera's JPEG of it: the engine's fit
/// (`rm_camera_look::matched_tone`), on the photo as the RAW tone stage
/// receives it; or why the two can't be matched pixel for pixel.
fn matched_curve(
    raw: &DynamicImage,
    jpeg: Preview,
    path: &str,
) -> Result<Vec<ToneCurvePoint>, String> {
    let stage = stage_of(raw, path);
    let matched = matched_tone(&stage, jpeg).map_err(|e| e.reason)?;
    log::info!(
        "Auto-Matched: {path} matched on {} pixels, lens shading in the JPEG's favour {:+.2} EV",
        matched.pairs,
        matched.shading_ev
    );
    Ok(matched
        .knots
        .into_iter()
        .map(|(x, y)| ToneCurvePoint {
            x: x * 255.0,
            y: y * 255.0,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_settings::AppSettings;
    use crate::mods::raw_tone::whole_frame_curve;
    use serde_json::{Value, json};

    /// The camera's tone on linear light: brighter mid-tones, more contrast.
    fn camera(v: f32) -> f32 {
        use argentum_engine::colour::{srgb_decode, srgb_encode};
        let e = srgb_encode(v).powf(0.8);
        srgb_decode(e * e * (3. - 2. * e) * 0.5 + e * 0.5)
    }

    /// A plain grey wall with a little texture and a stack of coloured cups
    /// at the right, linear sRGB: a scene of one tone.
    fn wall(width: u32, height: u32) -> image::Rgb32FImage {
        const CUPS: [[f32; 3]; 4] = [
            [0.45, 0.06, 0.05],
            [0.05, 0.25, 0.4],
            [0.5, 0.42, 0.06],
            [0.04, 0.3, 0.1],
        ];
        image::Rgb32FImage::from_fn(width, height, |x, y| {
            let (fx, fy) = (x as f32 / width as f32, y as f32 / height as f32);
            if (0.72..0.86).contains(&fx) && (0.3..0.8).contains(&fy) {
                let cup = (((fy - 0.3) / 0.5 * 4.) as usize).min(3);
                let light = 0.8 + 0.4 * ((fx - 0.72) / 0.14);
                return image::Rgb(CUPS[cup].map(|v| v * light));
            }
            // The texture at the stage's size, which is half this one's.
            let (x, y) = (x as f32 / 2., y as f32 / 2.);
            let texture =
                0.012 * (x * 0.21).sin() * (y * 0.17).cos() + 0.008 * (x * 0.05 + y * 0.09).sin();
            image::Rgb([0.2 + texture; 3])
        })
    }

    /// `scene` as a lens that loses `corner_ev` at the corner delivers it.
    fn shaded(scene: &image::Rgb32FImage, corner_ev: f32) -> image::Rgb32FImage {
        let (w, h) = (scene.width() as f32, scene.height() as f32);
        image::Rgb32FImage::from_fn(scene.width(), scene.height(), |x, y| {
            let (dx, dy) = (x as f32 + 0.5 - w / 2., y as f32 + 0.5 - h / 2.);
            let u = (dx * dx + dy * dy) / ((w * w + h * h) / 4.);
            let loss = (-corner_ev * (0.6 * u + 0.4 * u * u)).exp2();
            image::Rgb(scene.get_pixel(x, y).0.map(|v| v * loss))
        })
    }

    /// The camera's JPEG of `scene`: its tone, 8-bit sRGB.
    fn jpeg_of(scene: &image::Rgb32FImage) -> image::RgbImage {
        image::RgbImage::from_fn(scene.width(), scene.height(), |x, y| {
            image::Rgb(
                scene
                    .get_pixel(x, y)
                    .0
                    .map(|v| (argentum_engine::colour::srgb_encode(camera(v)) * 255. + 0.5) as u8),
            )
        })
    }

    /// How far from the camera's `jpeg` Auto-Matched draws `photo` through
    /// `curve`: the mean difference of encoded luminance, of 1. The curve on
    /// each encoded channel is mode 2 of the tone stage (modules.wgsl).
    fn off_the_jpeg(
        photo: &image::Rgb32FImage,
        jpeg: &image::RgbImage,
        curve: &[ToneCurvePoint],
    ) -> f32 {
        use argentum_engine::colour::{luma, srgb_encode};
        let points: Vec<(f32, f32)> = curve.iter().map(|p| (p.x, p.y)).collect();
        let sum: f32 = photo
            .pixels()
            .zip(jpeg.pixels())
            .map(|(p, j)| {
                let drawn = p
                    .0
                    .map(|v| crate::mods::super_resolution::apply_curve(srgb_encode(v), &points));
                (luma(drawn) - luma(j.0.map(|v| f32::from(v) / 255.))).abs()
            })
            .sum();
        sum / (photo.width() * photo.height()) as f32
    }

    /// The camera's JPEG of `scene` as the fit takes it.
    fn preview_of(jpeg: &image::RgbImage) -> argentum_engine::rm_camera_look::Preview {
        argentum_engine::rm_camera_look::Preview::from_rgb8(
            jpeg.width(),
            jpeg.height(),
            jpeg.as_raw(),
            argentum_engine::rm_camera_look::pairs::Space::Srgb,
        )
    }

    /// A plain wall through a lens that loses 2 EV at the corner, which the
    /// camera corrected in its JPEG: with the photo's own lens correction on,
    /// Auto-Matched draws it as the camera did. Matched frame to frame, the
    /// shaded RAW's histogram is the wall's stretched downwards, and the
    /// curve from it draws the corrected wall flat and washed out.
    #[test]
    fn a_shading_lens_does_not_flatten_a_plain_wall() {
        let scene = wall(1536, 1024);
        let jpeg = jpeg_of(&scene);
        let raw = DynamicImage::ImageRgb32F(shaded(&scene, 2.));
        let matched = matched_curve(&raw, preview_of(&jpeg), "wall.ARW").unwrap();
        let whole = whole_frame_curve(raw, DynamicImage::ImageRgb8(jpeg.clone())).unwrap();
        // The photo with its lens corrected is the scene.
        let (new, old) = (
            off_the_jpeg(&scene, &jpeg, &matched),
            off_the_jpeg(&scene, &jpeg, &whole),
        );
        assert!(new < 0.02, "matched: {new} off the JPEG ({matched:?})");
        assert!(old > 3. * new, "frame to frame: {old}, matched: {new}");
        assert!(matched.len() <= crate::mods::curve_limit::MAX_CURVE_POINTS);
    }

    /// With no lens shading between them, the curve is the camera's just the same.
    #[test]
    fn a_photo_no_lens_shades_is_matched_to_its_jpeg() {
        let scene = wall(1536, 1024);
        let jpeg = jpeg_of(&scene);
        let raw = DynamicImage::ImageRgb32F(scene.clone());
        let matched = matched_curve(&raw, preview_of(&jpeg), "wall.ARW").unwrap();
        let off = off_the_jpeg(&scene, &jpeg, &matched);
        assert!(off < 0.02, "{off} off the JPEG ({matched:?})");
    }

    /// A JPEG that does not line up with the RAW is not matched pixel for
    /// pixel: Auto-Matched then matches frame to frame, as before.
    #[test]
    fn a_jpeg_of_another_shape_is_not_matched_pixel_for_pixel() {
        let scene = wall(1536, 1024);
        let raw = DynamicImage::ImageRgb32F(scene.clone());
        let square = jpeg_of(&wall(1024, 1024));
        let refused = matched_curve(&raw, preview_of(&square), "wall.ARW").unwrap_err();
        assert!(!refused.is_empty());
        assert!(whole_frame_curve(raw, DynamicImage::ImageRgb8(square)).is_ok());
    }

    /// The Lensfun profile Auto finds for the photo, as its name and the edit
    /// that turns it on.
    fn lensfun_edit(
        db: &crate::lens_correction::LensDatabase,
        path: &str,
        bytes: &[u8],
    ) -> Option<(String, Value)> {
        let exif = crate::exif_processing::read_exif_data_from_bytes(path, bytes);
        let text = |key: &str| exif.get(key).map_or("", |v| v.trim()).to_string();
        let (maker, model) = crate::lens_correction::find_best_lens_match(
            db,
            &text("Make"),
            &text("LensModel"),
            &text("Model"),
            &crate::mods::lens_shot::MatchShot::from_exif(&exif),
        )?;
        let profile = crate::lens_correction::resolve_lens_params(db, &maker, &model, &exif)?;
        Some((
            format!(
                "{maker} {model} at {}, {}",
                text("FocalLength"),
                text("FNumber")
            ),
            json!({
                "lensCorrectionMode": "auto",
                "lensDistortionParams": profile,
            }),
        ))
    }

    fn lensfun_db() -> crate::lens_correction::LensDatabase {
        crate::lens_correction::load_lensfun_dir(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lensfun_db"),
        )
    }

    /// The old fit and the new on real RAWs, against the camera's JPEG: ΔE00
    /// of the GPU's Auto-Matched render, old curve then new, for the photo
    /// as it decodes, with its lens corrected as Auto lens correction opens
    /// it (the camera's own correction where that starts on, and the Lensfun
    /// profile found for it), and behind a lens that loses `AG_SHADE_EV` (1.5) at the corner whose shading the
    /// camera took out of its JPEG: the lens corrected in the render, then
    /// left in. Last, the shading the new fit measured in the photo as it
    /// decodes.
    ///
    /// ```text
    /// AG_RAWS="a.CR3;b.CR2" cargo test --lib mods::auto_matched::tests::sheet -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn sheet() {
        use crate::mods::camera_look::stage_of;
        use crate::mods::look_check::render_tier;
        use argentum_engine::colour::srgb_decode;
        use argentum_engine::rm_camera_look as engine;
        let raws = std::env::var("AG_RAWS").expect("AG_RAWS");
        let lens_ev: f32 = std::env::var("AG_SHADE_EV")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.5);
        let settings = AppSettings::default();
        let db = lensfun_db();
        let (ctx, _) = render_tier::device().expect("a GPU");
        let lut = std::sync::Arc::new(crate::lut_processing::Lut {
            size: 0,
            data: Vec::new(),
        });
        println!(
            "ΔE00 to the JPEG, Auto-Matched, old then new | as decoded | lens corrected as Auto opens it | a lens losing {lens_ev} EV, corrected | left in | shading measured"
        );
        for path in raws.split(';').filter(|p| !p.is_empty()) {
            let name = std::path::Path::new(path)
                .file_name()
                .unwrap()
                .to_string_lossy();
            let bytes = std::fs::read(path).unwrap();
            let decoded = crate::image_loader::load_base_image_from_bytes(
                &bytes, path, false, &settings, None,
            )
            .unwrap();
            let jpeg = crate::image_loader::embedded_preview_fallback(&bytes).unwrap();
            let lined_up = preview(&bytes, path).unwrap();
            let stage = stage_of(&decoded, path);
            let renderer = crate::mods::export_precision::HighPrecisionRenderer::new(
                &ctx,
                stage.width,
                stage.height,
            )
            .unwrap();
            let render = |photo: &DynamicImage, curve: &[ToneCurvePoint]| -> Vec<[f32; 3]> {
                let photo =
                    crate::image_processing::downscale_f32_image(photo, stage.width, stage.height);
                let edit = render_tier::merged(
                    &render_tier::opening_edit(&bytes),
                    &json!({
                        "rawToneRendering": "autoMatched",
                        "rawToneCurve": curve,
                        "rawToneCurveMode": "autoMatched",
                    }),
                );
                let out = render_tier::render(
                    &renderer,
                    &photo,
                    render_tier::request(&edit, &bytes, path, &settings, &lut),
                )
                .unwrap();
                out.pixels()
                    .map(|p| [p[0], p[1], p[2]].map(srgb_decode))
                    .collect()
            };
            // The curves fitted to `fitted`, old and new, drawn on each of `shown`.
            let de = |fitted: &DynamicImage, shown: &[&DynamicImage]| -> (Vec<String>, f32) {
                let old = whole_frame_curve(fitted.clone(), jpeg.clone()).unwrap();
                let fit = engine::matched_tone(&stage_of(fitted, path), lined_up.clone()).unwrap();
                let new: Vec<ToneCurvePoint> = fit
                    .knots
                    .iter()
                    .map(|(x, y)| ToneCurvePoint {
                        x: x * 255.,
                        y: y * 255.,
                    })
                    .collect();
                let renders: Vec<_> = shown
                    .iter()
                    .flat_map(|photo| [render(photo, &old), render(photo, &new)])
                    .collect();
                let scores = engine::measure(&stage, lined_up.clone(), &renders).unwrap();
                let cells = scores
                    .chunks(2)
                    .map(|s| format!("{:.2}, {:.2}", s[0][0].de00, s[1][0].de00))
                    .collect();
                (cells, fit.shading_ev)
            };
            let rule = crate::mods::highlight_rule::rule_for(Some(path));
            let opened = lensfun_edit(&db, path, &bytes).map(|(_, edit)| {
                let edit = render_tier::merged(&render_tier::opening_edit(&bytes), &edit);
                let geometry = crate::image_processing::get_geometry_params_from_json(&edit, rule);
                crate::image_processing::warp_image_geometry(&decoded, geometry)
            });
            let mut shown = vec![&decoded];
            shown.extend(opened.as_ref());
            let (as_shot, ev) = de(&decoded, &shown);
            let behind = DynamicImage::ImageRgb32F(shaded(&decoded.to_rgb32f(), lens_ev));
            let (simulated, _) = de(&behind, &[&decoded, &behind]);
            println!(
                "{name} | {} | {} | {} | {} | {ev:+.2} EV",
                as_shot[0],
                as_shot.get(1).map_or("no profile", |s| s.as_str()),
                simulated[0],
                simulated[1],
            );
        }
    }

    /// How much of the lens shading the camera took out of its JPEG is left
    /// in the photo, at 0.85 of the half-diagonal, in EV (the fit's
    /// `shading_ev`): as it decodes, with the Lensfun profile Auto finds for
    /// it, with the camera's own correction where the file carries one, and
    /// as Auto lens correction opens it (the camera's own where that starts
    /// on, the profile for the rest).
    /// Above zero, the photo's edge is darker than the JPEG's.
    ///
    /// ```text
    /// AG_RAWS="a.CR3;b.CR2" cargo test --lib mods::auto_matched::tests::lens_shading_sheet -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn lens_shading_sheet() {
        use crate::mods::camera_look::stage_of;
        use argentum_engine::rm_camera_look as engine;
        let raws = std::env::var("AG_RAWS").expect("AG_RAWS");
        let settings = AppSettings::default();
        let db = lensfun_db();
        for path in raws.split(';').filter(|p| !p.is_empty()) {
            let name = std::path::Path::new(path)
                .file_name()
                .unwrap()
                .to_string_lossy();
            let bytes = std::fs::read(path).unwrap();
            let decoded = crate::image_loader::load_base_image_from_bytes(
                &bytes, path, false, &settings, None,
            )
            .unwrap();
            let lined_up = preview(&bytes, path).unwrap();
            let rule = crate::mods::highlight_rule::rule_for(Some(path));
            let left = |edit: Option<Value>| -> String {
                let Some(edit) = edit else {
                    return "none".into();
                };
                let geometry = crate::image_processing::get_geometry_params_from_json(&edit, rule);
                let corrected = crate::image_processing::warp_image_geometry(&decoded, geometry);
                match engine::matched_tone(&stage_of(&corrected, path), lined_up.clone()) {
                    Ok(m) => format!("{:+.2} EV", m.shading_ev),
                    Err(e) => format!("not measured ({})", e.reason),
                }
            };
            let (lens, lensfun) = lensfun_edit(&db, path, &bytes).unzip();
            let opened = crate::mods::look_check::render_tier::merged(
                &crate::mods::look_check::render_tier::opening_edit(&bytes),
                lensfun
                    .as_ref()
                    .unwrap_or(&json!({"lensCorrectionMode": "auto"})),
            );
            let builtin = argentum_engine::rm_lens_builtin::read(&bytes).map(|c| {
                json!({
                    "lensCorrectionMode": "auto",
                    crate::mods::lens_builtin::KEYS[0]: true,
                    crate::mods::lens_builtin::KEYS[1]: c,
                })
            });
            println!(
                "{name} | Lensfun: {} | shading left against the JPEG: as decoded {}, Lensfun {}, the camera's own {}, as Auto opens it {}",
                lens.unwrap_or_else(|| "no profile".into()),
                left(Some(json!({}))),
                left(lensfun),
                left(builtin),
                left(Some(opened)),
            );
        }
    }
}
