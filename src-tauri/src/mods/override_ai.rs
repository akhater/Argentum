//! The AI masks and effect maps of an edit a command-line export gives every
//! photo (`--adjustments`), made for each photo. Ours, on RapidRAW d01150362.
//!
//! That edit was made on one photo: an AI mask's outline is that photo's
//! sky, and a Lens blur, Fog or Relight map is its depth or surfaces. The
//! export used them as they were on every photo of the batch, and an edit
//! made from a preset has none at all, so those masks and effects did
//! nothing. RapidRAW 1.7 makes them for each photo before the render
//! (d01150362: ai_jobs.rs `resolve_detached`, export_processing.rs). Ours
//! does what the editor does when a preset goes on: our selections are found
//! again on the photo (argentum/selection/foundAgain.ts, selection_again.rs),
//! and the maps a preset never carries (editSections.ts `PER_PHOTO_MAPS`) are
//! made from it by the editor's own commands' models (ai_commands.rs). A
//! selection that fails leaves its mask empty and an effect whose models are
//! not on this computer has no map: the rest of the edit still applies, and
//! the export says which.

use image::DynamicImage;
use serde_json::Value;

use super::selection::{Bounds, Click};
use super::selection_again::{Ask, Found, MadeOn, Wanted};

const PNG_DATA: &str = "data:image/png;base64,";

/// An effect that needs a map of the photo it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectMap {
    LensBlurDepth,
    FogDepth,
    RelightNormals,
}

impl EffectMap {
    // Argentum: editSections.ts `PER_PHOTO_MAPS`, readoutRequest.ts `EFFECT_OF_MAP`.
    const ALL: [EffectMap; 3] = [Self::LensBlurDepth, Self::FogDepth, Self::RelightNormals];

    /// The edit's key for the map.
    pub fn key(self) -> &'static str {
        match self {
            Self::LensBlurDepth => "lensBlurDepthMap",
            Self::FogDepth => "fogDepthMap",
            Self::RelightNormals => "relightNormalMap",
        }
    }

    /// The effect's tool and its switch (`is_effect_enabled`).
    fn switch(self) -> (&'static str, &'static str) {
        match self {
            Self::LensBlurDepth => ("lensBlur", "lensBlurEnabled"),
            Self::FogDepth => ("fog", "fogEnabled"),
            Self::RelightNormals => ("relight", "relightEnabled"),
        }
    }

    /// The models its map is made with (model_catalog.rs ids), as
    /// argentum/effects/effectMap.ts asks for them.
    pub fn models(self) -> &'static [&'static str] {
        match self {
            Self::LensBlurDepth | Self::FogDepth => &["subject", "foreground", "sky", "depth"],
            Self::RelightNormals => &["relight"],
        }
    }
}

/// A PNG's size, read from its header (IHDR, bytes 16 to 24) without
/// decoding it. foundAgain.ts `pngSize`.
fn png_size(data_url: &str) -> Option<(u32, u32)> {
    use base64::Engine as _;
    let head = data_url.strip_prefix(PNG_DATA)?.get(..32)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(head)
        .ok()?;
    let at = |i: usize| Some(u32::from_be_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
    Some((at(16)?, at(20)?))
}

/// What a sub-mask is found from, if it is one of our selections with enough
/// to find it again. foundAgain.ts `wantedOf`.
fn wanted_of(p: &Value) -> Option<Wanted> {
    match p["agSelection"].as_str()? {
        "subject" => Some(Wanted::Subject),
        "sky" => Some(Wanted::Sky),
        "background" => Some(Wanted::Background),
        "text" => {
            let words = p["agWords"].as_str()?.trim();
            (!words.is_empty()).then(|| Wanted::Text {
                words: words.to_string(),
            })
        }
        "face" => {
            let parts: Vec<String> = serde_json::from_value(p["agParts"].clone()).ok()?;
            (!parts.is_empty()).then_some(Wanted::Face { parts })
        }
        "object" => {
            let (width, height) = png_size(p["maskDataBase64"].as_str()?)?;
            let clicks: Vec<Click> =
                serde_json::from_value(p["agClicks"].clone()).unwrap_or_default();
            let bounds: Option<Bounds> = serde_json::from_value(p["agBounds"].clone()).ok();
            (!clicks.is_empty() || bounds.is_some()).then(|| Wanted::Object {
                clicks,
                bounds,
                from: MadeOn {
                    width,
                    height,
                    orientation_steps: p["orientationSteps"].as_u64().unwrap_or(0) as u8,
                },
            })
        }
        _ => None,
    }
}

fn sub_masks_mut(edit: &mut Value) -> impl Iterator<Item = &mut Value> {
    edit["masks"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter_map(|container| container["subMasks"].as_array_mut())
        .flatten()
}

/// Every sub-mask of the edit to find again on another photo.
/// foundAgain.ts `asksOf`.
pub fn asks_of(edit: &Value) -> Vec<Ask> {
    edit["masks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|container| container["subMasks"].as_array())
        .flatten()
        .filter_map(|sub_mask| {
            Some(Ask {
                id: sub_mask["id"].as_str()?.to_string(),
                wanted: wanted_of(&sub_mask["parameters"])?,
            })
        })
        .collect()
}

/// Puts each found outline in its sub-mask and empties the other asked ones,
/// whose outline was another photo's. foundAgain.ts `withoutOutlines` and
/// `withOutlines` together.
pub fn put_outlines(edit: &mut Value, found: &[Found]) {
    for sub_mask in sub_masks_mut(edit) {
        let Some(answer) = sub_mask["id"]
            .as_str()
            .and_then(|id| found.iter().find(|f| f.id == id))
        else {
            continue;
        };
        let Some(parameters) = sub_mask["parameters"].as_object_mut() else {
            continue;
        };
        parameters.insert("maskDataBase64".into(), Value::Null);
        if let Some(Value::Object(outline)) = answer
            .selection
            .as_ref()
            .and_then(|s| serde_json::to_value(s).ok())
        {
            parameters.extend(outline.into_iter().filter(|(key, _)| key != "found"));
        }
    }
}

/// The maps this edit's effects need: one per effect that is on.
pub fn maps_wanted(edit: &Value) -> Vec<EffectMap> {
    EffectMap::ALL
        .into_iter()
        .filter(|map| {
            let (tool, switch) = map.switch();
            crate::image_processing::is_effect_enabled(edit, tool, switch)
        })
        .collect()
}

/// Makes the edit's AI masks and effect maps for this photo: `find` finds the
/// asked selections on it, `make_map` makes one map from it (none when it
/// cannot). Every map the edit carried is another photo's and goes. Returns
/// what could not be made, to say so.
pub fn make_for_photo(
    edit: &mut Value,
    find: impl FnOnce(&[Ask]) -> Vec<Found>,
    mut make_map: impl FnMut(EffectMap) -> Result<String, String>,
) -> Vec<String> {
    let mut missing = Vec::new();
    let asks = asks_of(edit);
    if !asks.is_empty() {
        let found = find(&asks);
        missing.extend(found.iter().filter(|f| f.selection.is_none()).map(|f| {
            format!(
                "AI mask {} could not be made for this photo, left empty",
                f.id
            )
        }));
        put_outlines(edit, &found);
    }

    let wanted = maps_wanted(edit);
    if let Some(edit) = edit.as_object_mut() {
        for map in EffectMap::ALL {
            edit.remove(map.key());
        }
        for map in wanted {
            match make_map(map) {
                Ok(data) => {
                    edit.insert(map.key().into(), Value::String(data));
                }
                Err(e) => missing.push(format!("{}: {e}", map.key())),
            }
        }
    }
    missing
}

/// `make_for_photo` for the photo at `path`, with the app's models; a
/// warning per mask or map that could not be made.
pub fn make_in_app(
    app: &tauri::AppHandle,
    path: &str,
    settings: &crate::app_settings::AppSettings,
    edit: &mut Value,
) -> Result<(), String> {
    use tauri::Manager;
    if asks_of(edit).is_empty() && maps_wanted(edit).is_empty() {
        return Ok(());
    }
    let decoded = super::warped_photo::decode(path, settings)?;
    let models_dir = super::model_manager::models_dir(app)?;
    let selection_dir = super::selection_models::dir(app)?;
    let state = app.state::<crate::AppState>();
    let is_raw = crate::formats::is_raw_file(&crate::file_management::parse_virtual_path(path).0);
    let mut depth: Option<String> = None;

    let warped_edit = edit.clone();
    let find = |asks: &[Ask]| {
        let picture = match super::warped_photo::warped(path, &decoded, &warped_edit) {
            Ok(picture) => std::sync::Arc::new(picture),
            Err(e) => {
                log::warn!("AI masks not found again on {path}: {e}");
                return asks
                    .iter()
                    .map(|a| Found {
                        id: a.id.clone(),
                        selection: None,
                    })
                    .collect();
            }
        };
        let dirs = super::selection_again::ModelDirs {
            selection: &selection_dir,
            masks: &models_dir,
        };
        let key = super::selection::picture_key(path, &warped_edit);
        let frame = super::selection_again::frame_of(&warped_edit);
        super::selection_again::find_all(&dirs, &picture, key, frame, asks)
    };
    let make_map = |map: EffectMap| -> Result<String, String> {
        let listing = super::model_manager::list(&models_dir);
        let absent: Vec<&str> =
            map.models()
                .iter()
                .copied()
                .filter(|id| {
                    !listing.models.iter().any(|m| {
                        m.id == *id && m.on_disk == super::model_manager::OnDisk::Downloaded
                    })
                })
                .collect();
        if !absent.is_empty() {
            return Err(format!("models not downloaded ({})", absent.join(", ")));
        }
        if map != EffectMap::RelightNormals
            && let Some(depth) = &depth
        {
            return Ok(depth.clone());
        }
        let source = crate::mask_generation::build_full_source_image(&decoded, is_raw);
        let made = match map {
            EffectMap::RelightNormals => {
                let session =
                    tauri::async_runtime::block_on(crate::ai_processing::get_or_init_normal_model(
                        app,
                        &state.ai_state,
                        &state.ai_init_lock,
                    ))
                    .map_err(|e| e.to_string())?;
                let normals = crate::ai_processing::run_normal_model(source.as_ref(), &session)
                    .map_err(|e| e.to_string())?;
                crate::effect_maps::encode_source_space_map(&DynamicImage::ImageRgba8(normals))?
            }
            EffectMap::LensBlurDepth | EffectMap::FogDepth => {
                let models =
                    tauri::async_runtime::block_on(crate::ai_processing::get_or_init_ai_models(
                        app,
                        &state.ai_state,
                        &state.ai_init_lock,
                    ))
                    .map_err(|e| e.to_string())?;
                let map = crate::ai_processing::run_depth_anything_model(
                    source.as_ref(),
                    &models.depth_anything,
                )
                .map_err(|e| e.to_string())?;
                let made =
                    crate::effect_maps::encode_source_space_map(&DynamicImage::ImageLuma8(map))?;
                depth = Some(made.clone());
                made
            }
        };
        Ok(made)
    };

    for warning in make_for_photo(edit, find, make_map) {
        log::warn!("{path}: {warning}");
        cli_eprintln!("Warning: {path}: {warning}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::selection::Selection;
    use serde_json::json;

    /// A PNG's first 24 bytes (signature and IHDR), as a data URL: enough for
    /// its size. foundAgain.test.ts `pngOf`.
    fn png_of(width: u32, height: u32) -> String {
        use base64::Engine as _;
        let mut bytes = vec![
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52,
        ];
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 0, 0, 0, 0, 0, 0, 0]);
        format!(
            "{PNG_DATA}{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    }

    fn sub_mask(id: &str, kind: &str, parameters: Value) -> Value {
        json!({ "id": id, "type": kind, "visible": true, "invert": false, "opacity": 100,
                "mode": "additive", "parameters": parameters })
    }

    /// An edit made on one photo: its Sky's outline is that photo's sky.
    fn override_edit() -> Value {
        json!({
            "exposure": 0.5,
            "masks": [
                { "id": "sky", "visible": true, "adjustments": { "exposure": -1 }, "subMasks": [
                    sub_mask("sky1", "ai-sky", json!({ "agSelection": "sky", "maskDataBase64": png_of(600, 400) })),
                    sub_mask("grad", "linear", json!({ "startX": 0, "startY": 0, "endX": 10, "endY": 10 })),
                ]},
                { "id": "people", "visible": true, "adjustments": {}, "subMasks": [
                    sub_mask("car", "ai-foreground", json!({ "agSelection": "text", "agWords": " car " })),
                    sub_mask("lips", "ai-foreground", json!({ "agSelection": "face", "agParts": [] })),
                    sub_mask("obj", "ai-foreground", json!({ "agSelection": "object",
                        "agClicks": [{ "x": 1.0, "y": 2.0, "positive": true }],
                        "maskDataBase64": png_of(300, 200), "orientationSteps": 1 })),
                    sub_mask("theirs", "ai-subject", json!({ "maskDataBase64": png_of(10, 10) })),
                ]},
            ],
        })
    }

    fn parameters<'e>(edit: &'e Value, id: &str) -> &'e Value {
        edit["masks"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|c| c["subMasks"].as_array().unwrap())
            .find(|s| s["id"] == id)
            .map(|s| &s["parameters"])
            .unwrap()
    }

    fn outline(data: &str) -> Selection {
        Selection {
            mask_data_base64: data.into(),
            rotation: 0.0,
            flip_horizontal: false,
            flip_vertical: false,
            orientation_steps: 0,
            found: true,
        }
    }

    #[test]
    fn a_png_size_is_read_from_its_header() {
        assert_eq!(png_size(&png_of(600, 400)), Some((600, 400)));
        assert_eq!(png_size("data:image/jpeg;base64,AAAA"), None);
        assert_eq!(png_size(PNG_DATA), None);
    }

    #[test]
    fn asks_for_each_of_our_selections_as_the_editor_does() {
        let asks = asks_of(&override_edit());
        let ids: Vec<&str> = asks.iter().map(|a| a.id.as_str()).collect();
        // Face with no parts, the linear mask and RapidRAW's own AI mask are not asked.
        assert_eq!(ids, ["sky1", "car", "obj"]);
        assert!(matches!(asks[0].wanted, Wanted::Sky));
        assert!(matches!(&asks[1].wanted, Wanted::Text { words } if words == "car"));
        assert!(matches!(
            &asks[2].wanted,
            Wanted::Object { clicks, from, .. }
                if clicks.len() == 1 && (from.width, from.height, from.orientation_steps) == (300, 200, 1)
        ));
    }

    #[test]
    fn found_outlines_replace_the_carried_ones_and_a_failed_one_empties_its_mask() {
        let mut edit = override_edit();
        let found = [
            Found {
                id: "sky1".into(),
                selection: Some(outline("data:image/png;base64,THISPHOTO")),
            },
            Found {
                id: "car".into(),
                selection: None,
            },
        ];
        put_outlines(&mut edit, &found);
        let sky = parameters(&edit, "sky1");
        assert_eq!(sky["maskDataBase64"], "data:image/png;base64,THISPHOTO");
        assert_eq!(sky["agSelection"], "sky");
        assert!(sky.get("found").is_none());
        assert!(parameters(&edit, "car")["maskDataBase64"].is_null());
        // Not asked: carried as it is.
        assert_eq!(
            parameters(&edit, "theirs")["maskDataBase64"],
            png_of(10, 10)
        );
    }

    #[test]
    fn each_effect_that_is_on_gets_this_photos_map_and_a_carried_one_goes() {
        let mut edit = json!({
            "lensBlurEnabled": true, "lensBlurDepthMap": "data:other-photo",
            "fogEnabled": false, "fogDepthMap": "data:other-photo",
            "relightEnabled": true,
        });
        let mut asked = Vec::new();
        let missing = make_for_photo(
            &mut edit,
            |_| unreachable!("no masks to find"),
            |map| {
                asked.push(map);
                match map {
                    EffectMap::LensBlurDepth => Ok("data:this-photo-depth".into()),
                    _ => Err("models not downloaded (relight)".into()),
                }
            },
        );
        assert_eq!(asked, [EffectMap::LensBlurDepth, EffectMap::RelightNormals]);
        assert_eq!(edit["lensBlurDepthMap"], "data:this-photo-depth");
        assert!(edit.get("fogDepthMap").is_none());
        assert!(edit.get("relightNormalMap").is_none());
        assert_eq!(
            missing,
            ["relightNormalMap: models not downloaded (relight)"]
        );
    }

    #[test]
    fn an_edit_with_nothing_to_make_is_left_as_it_is() {
        let mut edit = json!({ "exposure": 1.0, "masks": [] });
        let before = edit.clone();
        let missing = make_for_photo(&mut edit, |_| unreachable!(), |_| unreachable!());
        assert!(missing.is_empty());
        assert_eq!(edit, before);
    }

    /// The export's mask step (export_processing.rs
    /// `process_image_for_export_pipeline`: `generate_mask_bitmap`) on an
    /// override whose Sky mask was found on another photo: before, it masked
    /// that photo's sky; after, this one's.
    #[test]
    fn the_export_masks_this_photos_sky_not_the_one_the_edit_was_made_on() {
        use crate::mask_generation::{MaskDefinition, generate_mask_bitmap};
        use image::{GrayImage, Luma};

        let png = |sky_rows: std::ops::Range<u32>| {
            let mask = GrayImage::from_fn(60, 40, |_, y| {
                Luma([if sky_rows.contains(&y) { 255 } else { 0 }])
            });
            let mut buf = std::io::Cursor::new(Vec::new());
            DynamicImage::ImageLuma8(mask)
                .write_to(&mut buf, image::ImageFormat::Png)
                .unwrap();
            use base64::Engine as _;
            format!(
                "{PNG_DATA}{}",
                base64::engine::general_purpose::STANDARD.encode(buf.get_ref())
            )
        };
        // The photo the edit was made on: sky in the bottom half (a lake shot
        // upside down will do). This photo: sky in the top half.
        let their_sky = png(20..40);
        let our_sky = png(0..20);
        let edit = json!({ "masks": [{ "id": "sky", "name": "Sky", "visible": true, "invert": false,
        "opacity": 100, "adjustments": { "exposure": -1 }, "subMasks": [
            sub_mask("sky1", "ai-sky", json!({ "agSelection": "sky", "maskDataBase64": their_sky }))
        ]}]});
        let coverage = |edit: &Value| {
            let defs: Vec<MaskDefinition> = serde_json::from_value(edit["masks"].clone()).unwrap();
            let bitmap = generate_mask_bitmap(&defs[0], 60, 40, 1.0, (0.0, 0.0), None).unwrap();
            let mean = |rows: std::ops::Range<u32>| {
                let n = rows.len() as f64 * 60.0;
                rows.flat_map(|y| (0..60).map(move |x| (x, y)))
                    .map(|(x, y)| bitmap.get_pixel(x, y)[0] as f64)
                    .sum::<f64>()
                    / n
            };
            (mean(0..20), mean(20..40))
        };

        let (top, bottom) = coverage(&edit);
        assert!(top < 5.0 && bottom > 250.0, "before: {top} {bottom}");

        let mut made = edit.clone();
        make_for_photo(
            &mut made,
            |asks| {
                asks.iter()
                    .map(|a| Found {
                        id: a.id.clone(),
                        selection: Some(outline(&our_sky)),
                    })
                    .collect()
            },
            |_| unreachable!("no effect is on"),
        );
        let (top, bottom) = coverage(&made);
        assert!(top > 250.0 && bottom < 5.0, "after: {top} {bottom}");
    }

    /// By hand, on a real photo: a command-line override whose Sky mask
    /// (exposure -2) was found on another photo, rendered as the editor and
    /// the export do, with no mask, with the carried outline and with this
    /// photo's sky found again. Prints how much each darkens this photo's sky
    /// and the rest.
    ///
    /// ```text
    /// RAWMAKASE_ORT_LIB=<src-tauri/resources/onnxruntime.dll> AG_RAW=<a RAW with sky> \
    ///   AG_SELECTION_MODELS=<folder with the five selection files> \
    ///   cargo test --lib mods::override_ai::tests::a_cli_override -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "reads a RAW and the selection models and needs a GPU; run by hand"]
    fn a_cli_override_sky_mask_darkens_this_photos_sky() {
        use crate::mask_generation::{MaskDefinition, generate_mask_bitmap};
        use crate::mods::render_check::{Bench, device, film_lut, open};
        use image::GenericImageView;
        use std::sync::Arc;

        let photo = open(&std::env::var("AG_RAW").expect("set AG_RAW"));
        let models = std::path::PathBuf::from(
            std::env::var("AG_SELECTION_MODELS").expect("set AG_SELECTION_MODELS"),
        );
        // Another photo's sky: its lower half.
        let carried = {
            use base64::Engine as _;
            let mask = image::GrayImage::from_fn(600, 400, |_, y| {
                image::Luma([if y >= 200 { 255 } else { 0 }])
            });
            let mut buf = std::io::Cursor::new(Vec::new());
            DynamicImage::ImageLuma8(mask)
                .write_to(&mut buf, image::ImageFormat::Png)
                .unwrap();
            format!(
                "{PNG_DATA}{}",
                base64::engine::general_purpose::STANDARD.encode(buf.get_ref())
            )
        };
        let edit = json!({ "masks": [{ "id": "sky", "name": "Sky", "visible": true, "invert": false,
        "opacity": 100, "adjustments": { "exposure": -2.0 }, "subMasks": [
            sub_mask("sky1", "ai-sky", json!({ "agSelection": "sky", "maskDataBase64": carried }))
        ]}]});
        let mut made = edit.clone();
        let picture = Arc::new(photo.full.clone());
        let missing = make_for_photo(
            &mut made,
            |asks| {
                let dirs = crate::mods::selection_again::ModelDirs {
                    selection: &models,
                    masks: &models,
                };
                let frame = crate::mods::selection_again::frame_of(&edit);
                crate::mods::selection_again::find_all(&dirs, &picture, 7, frame, asks)
            },
            |_| unreachable!("no effect is on"),
        );
        assert!(missing.is_empty(), "{missing:?}");

        let ctx = device();
        let bench = Bench::new(&ctx, &photo, 1920, 11);
        let lut = film_lut("K-Portra 400.cube");
        let (w, h) =
            crate::image_processing::downscale_f32_image(&photo.full, 1920, 1920).dimensions();
        let scale = w as f32 / photo.full.width() as f32;
        let bitmaps = |edit: &Value| -> Vec<Arc<image::GrayImage>> {
            let defs: Vec<MaskDefinition> =
                serde_json::from_value(edit["masks"].clone()).unwrap_or_default();
            defs.iter()
                .filter_map(|d| generate_mask_bitmap(d, w, h, scale, (0.0, 0.0), None))
                .map(Arc::new)
                .collect()
        };
        let render = |edit: &Value| {
            let masks = bitmaps(edit);
            bench.render(bench.request(edit, &masks, &lut, None), false)
        };
        let none = render(&json!({ "masks": [] }));
        let with_carried = render(&edit);
        let with_made = render(&made);
        let sky = bitmaps(&made).remove(0);
        // Mean 8-bit darkening against no mask, inside this photo's sky or
        // clearly outside it.
        let darkening = |pixels: &[u8], in_sky: bool| {
            let (mut sum, mut n) = (0.0f64, 0usize);
            for (i, (a, b)) in none.chunks(4).zip(pixels.chunks(4)).enumerate() {
                let v = sky.get_pixel(i as u32 % w, i as u32 / w)[0];
                if (in_sky && v > 250) || (!in_sky && v < 5) {
                    sum += (0..3).map(|c| a[c] as f64 - b[c] as f64).sum::<f64>() / 3.0;
                    n += 1;
                }
            }
            sum / n.max(1) as f64
        };
        let share = sky.pixels().filter(|p| p[0] > 250).count() as f64 / (w * h) as f64;
        println!("{w}x{h}, sky found on {:.1}% of the photo", share * 100.0);
        println!("mean darkening in 8-bit levels, this photo's sky / the rest:");
        for (name, pixels) in [
            ("carried outline", &with_carried),
            ("found again", &with_made),
        ] {
            println!(
                "  {name}: {:.1} / {:.1}",
                darkening(pixels, true),
                darkening(pixels, false)
            );
        }
        assert!(share > 0.02, "no sky found");
        assert!(darkening(&with_made, true) > 10.0);
        assert!(darkening(&with_made, false).abs() < 1.0);
    }
}
