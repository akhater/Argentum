use crate::Cursor;
use crate::app_settings::{AppSettings, load_settings};
use crate::app_state::{AppState, LoadedImage};
use crate::cache_utils::DecodeFingerprint;
use crate::exif_processing;
use crate::file_management::{parse_virtual_path, read_file_mapped};
use crate::formats::is_raw_file;
use crate::image_processing::ImageMetadata;
use crate::image_processing::{
    apply_orientation, apply_srgb_to_linear,
    remove_raw_artifacts_and_enhance,
};
use crate::mask_generation::{MaskDefinition, SubMask, generate_mask_bitmap};
use crate::mods::folder_walk::{System, THIS_SYSTEM};
use crate::white_balance::WhiteBalance;
use anyhow::{Context, Result, anyhow};
use base64::{Engine as _, engine::general_purpose};
use exif::{Reader as ExifReader, Tag};
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageReader, imageops};
use rawler::Orientation;
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::panic;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

#[derive(serde::Serialize)]
pub struct LoadImageResult {
    pub width: u32,
    pub height: u32,
    pub metadata: ImageMetadata,
    pub exif: HashMap<String, String>,
    pub is_raw: bool,
    pub as_shot_white_balance: WhiteBalance,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PatchMaskInfo {
    id: String,
    name: String,
    #[serde(default)]
    invert: bool,
    #[serde(default)]
    sub_masks: Vec<SubMask>,
}

fn srgb_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut lut = [0.0f32; 256];
        for (i, v) in lut.iter_mut().enumerate() {
            *v = argentum_engine::colour::srgb_decode(i as f32 / 255.0);
        }
        lut
    })
}

pub fn load_and_composite(
    base_image: &[u8],
    path: &str,
    adjustments: &Value,
    use_fast_raw_dev: bool,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DynamicImage> {
    let use_fast_raw_dev = use_fast_raw_dev && adjustments["aiPatches"][0].is_null(); // Argentum
    let base_image =
        load_base_image_from_bytes(base_image, path, use_fast_raw_dev, settings, cancel_token)?;
    composite_patches_on_image(&base_image, adjustments, crate::mods::highlight_rule::rule_for(Some(path)))
}

pub fn load_base_image_from_bytes(
    bytes: &[u8],
    path_for_ext_check: &str,
    use_fast_raw_dev: bool,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DynamicImage> {
    // Argentum: a setting read here goes in `cache_utils::DecodeFingerprint` too,
    // or a photo decoded before it changed is served from memory unchanged.
    let highlight_compression = settings.raw_highlight_compression.unwrap_or(2.5);
    let linear_mode = settings.linear_raw_mode.clone();
    let color_nr_setting = settings.raw_preprocessing_color_nr.unwrap_or(0.5);
    let color_nr_amount = if color_nr_setting <= 0.0 {
        0.0
    } else {
        let x = color_nr_setting.clamp(0.01, 1.0);
        (12.0 / x - 10.0).max(0.1)
    };
    let sharpening_amount = settings.raw_preprocessing_sharpening.unwrap_or(0.35);
    let apply_to_non_raws = settings.apply_preprocessing_to_non_raws.unwrap_or(false);

    crate::exif_processing::persist_exif_if_missing(
        Path::new(path_for_ext_check),
        path_for_ext_check,
        bytes,
    );

    if is_raw_file(path_for_ext_check)
        && !use_fast_raw_dev
        && settings.use_apple_raw9.unwrap_or(false)
    {
        if let Some((tracker, generation)) = &cancel_token
            && tracker.load(Ordering::SeqCst) != *generation
        {
            return Err(anyhow!("Load cancelled"));
        }

        match crate::apple_raw::develop_raw9(
            bytes,
            path_for_ext_check,
            &crate::apple_raw::Raw9Options::for_loading(),
        ) {
            Ok(image) => return Ok(image),
            Err(e) => log::warn!(
                "Apple RAW 9 unavailable for '{}', falling back to rawler: {}",
                path_for_ext_check,
                e
            ),
        }
    }

    if is_raw_file(path_for_ext_check) {
        match panic::catch_unwind(move || {
            crate::raw_processing::develop_raw_image(
                bytes,
                use_fast_raw_dev,
                highlight_compression,
                linear_mode,
                cancel_token,
                Some(path_for_ext_check), // Argentum
            )
        }) {
            Ok(Ok(mut image)) => {
                if !use_fast_raw_dev && (color_nr_amount > 0.0 || sharpening_amount > 0.0) {
                    let start = Instant::now();
                    remove_raw_artifacts_and_enhance(
                        &mut image,
                        color_nr_amount,
                        sharpening_amount,
                    );
                    let duration = start.elapsed();
                    log::info!(
                        "Raw enhancing for '{}' took {:?}",
                        path_for_ext_check,
                        duration
                    );
                }
                Ok(image)
            }
            Ok(Err(e)) => {
                let classified = classify_raw_develop_error(path_for_ext_check, e);

                if classified.to_string().contains("Load cancelled") {
                    return Err(classified);
                }

                log::warn!(
                    "Error developing RAW file '{}': {}",
                    path_for_ext_check,
                    classified
                );
                if let Some(preview) = safe_embedded_preview_fallback(bytes, path_for_ext_check) {
                    log::warn!(
                        "Using embedded preview fallback for '{}' ({}x{})",
                        path_for_ext_check,
                        preview.width(),
                        preview.height()
                    );

                    return Ok(linearize_embedded_preview(preview));
                }
                Err(classified)
            }
            Err(_) => {
                log::error!("Panic while processing RAW file: {}", path_for_ext_check);
                if let Some(preview) = safe_embedded_preview_fallback(bytes, path_for_ext_check) {
                    log::warn!(
                        "Using embedded preview fallback for '{}' after RAW decoder panic ({}x{})",
                        path_for_ext_check,
                        preview.width(),
                        preview.height()
                    );

                    return Ok(linearize_embedded_preview(preview));
                }
                Err(anyhow!(
                    "Failed to process RAW file: {}",
                    path_for_ext_check
                ))
            }
        }
    } else {
        let rule = crate::mods::highlight_rule::rule_for(Some(path_for_ext_check)); // Argentum
        // Argentum: a fast load is a thumbnail or a preview: a large HEIC is
        // then decoded alone (mods/heic.rs).
        let purpose = if use_fast_raw_dev {
            crate::mods::heic::Purpose::Thumbnail
        } else {
            crate::mods::heic::Purpose::Open
        };
        let mut image = load_image_with_orientation(bytes, cancel_token, rule, purpose)?;

        if apply_to_non_raws
            && !use_fast_raw_dev
            && (color_nr_amount > 0.0 || sharpening_amount > 0.0)
        {
            let start = Instant::now();
            remove_raw_artifacts_and_enhance(&mut image, color_nr_amount, sharpening_amount);
            let duration = start.elapsed();
            log::info!(
                "Enhancing non-RAW '{}' took {:?}",
                path_for_ext_check,
                duration
            );
        }

        Ok(image)
    }
}

fn classify_raw_develop_error(path: &str, err: anyhow::Error) -> anyhow::Error {
    let error_text = err.to_string();
    let lowered = error_text.to_ascii_lowercase();
    let unsupported_compression =
        lowered.contains("nef compression") && lowered.contains("not supported");

    if unsupported_compression {
        return anyhow!(
            "Unsupported RAW compression format for '{}'. Original error: {}",
            path,
            error_text
        );
    }

    err
}

/// The most sub-IFD offsets waiting to be read at once.
const MAX_QUEUED_IFDS: usize = 256;

fn largest_tiff_jpeg_preview(buf: &[u8]) -> Option<DynamicImage> {
    let le = match buf.get(..4)? {
        [0x49, 0x49, 0x2A, 0x00] => true,
        [0x4D, 0x4D, 0x00, 0x2A] => false,
        _ => return None,
    };
    let rd16 = |o: usize| -> Option<u64> {
        let b: [u8; 2] = buf.get(o..o + 2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        } as u64)
    };
    let rd32 = |o: usize| -> Option<u64> {
        let b: [u8; 4] = buf.get(o..o + 4)?.try_into().ok()?;
        Some(if le {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        } as u64)
    };

    let mut candidates: Vec<(u64, u64)> = Vec::new();
    let mut queue: Vec<u64> = vec![rd32(4)?];
    let mut seen = HashMap::new();

    while let Some(ifd) = queue.pop() {
        // At most 64 IFDs are read, and the set and the queue stay about that size.
        if seen.contains_key(&ifd) || seen.len() >= 64 {
            continue;
        }
        seen.insert(ifd, ());
        let Some(n) = rd16(ifd as usize) else {
            continue;
        };

        let mut compression: u64 = 0;
        let mut strip: Option<(u64, u64)> = None;
        let mut old_jpeg: Option<(u64, u64)> = None;

        for i in 0..n {
            let e = ifd as usize + 2 + (i as usize) * 12;
            let (Some(tag), Some(count), Some(val)) = (rd16(e), rd32(e + 4), rd32(e + 8)) else {
                continue;
            };
            match tag {
                259 => compression = val,
                273 if count == 1 => strip = Some((val, strip.map_or(0, |s| s.1))),
                279 if count == 1 => strip = strip.map(|s| (s.0, val)).or(Some((0, val))),
                513 => old_jpeg = Some((val, old_jpeg.map_or(0, |s| s.1))),
                514 => old_jpeg = old_jpeg.map(|s| (s.0, val)).or(Some((0, val))),
                330 => {
                    if count == 1 {
                        if queue.len() < MAX_QUEUED_IFDS {
                            queue.push(val);
                        }
                    } else {
                        for j in 0..count.min(8) {
                            if let Some(p) = rd32(val as usize + (j as usize) * 4)
                                && queue.len() < MAX_QUEUED_IFDS
                            {
                                queue.push(p);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if matches!(compression, 6 | 7)
            && let Some(s) = strip
        {
            candidates.push(s);
        }
        if let Some(oj) = old_jpeg {
            candidates.push(oj);
        }
        if let Some(next) = rd32(ifd as usize + 2 + (n as usize) * 12)
            && next != 0
        {
            queue.push(next);
        }
    }

    candidates.sort_by_key(|&(_, len)| std::cmp::Reverse(len));

    for (off, len) in candidates {
        if let Some(bytes) = buf.get(off as usize..(off + len) as usize)
            && let Ok(img) = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
        {
            return Some(img);
        }
    }

    None
}

pub(crate) fn embedded_preview_fallback(bytes: &[u8]) -> Option<DynamicImage> {
    let Some(img) = largest_tiff_jpeg_preview(bytes) else {
        return crate::raw_processing::extract_embedded_preview(bytes);
    };

    let orientation = ExifReader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()
        .and_then(|exif| {
            exif.get_field(Tag::Orientation, exif::In::PRIMARY)?
                .value
                .get_uint(0)
        });

    Some(match orientation {
        Some(o) if o > 1 => apply_orientation(img, Orientation::from_u16(o as u16).unwrap_or(Orientation::Normal)),
        _ => img,
    })
}

pub fn safe_embedded_preview_fallback(bytes: &[u8], path: &str) -> Option<DynamicImage> {
    match panic::catch_unwind(panic::AssertUnwindSafe(|| embedded_preview_fallback(bytes))) {
        Ok(preview) => preview,
        Err(_) => {
            log::warn!("Embedded RAW preview extraction panicked for '{}'", path);
            None
        }
    }
}

fn linearize_embedded_preview(preview: DynamicImage) -> DynamicImage {
    let preview = DynamicImage::ImageRgb32F(preview.to_rgb32f());
    let mut linear_preview = apply_srgb_to_linear(preview).into_rgb32f();
    for pixel in linear_preview.pixels_mut() {
        pixel[0] *= 0.4;
        pixel[1] *= 0.4;
        pixel[2] *= 0.4;
    }
    DynamicImage::ImageRgb32F(linear_preview)
}

pub fn load_image_with_orientation(
    bytes: &[u8],
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
    rule: crate::mods::highlight_rule::Rule, // Argentum: whether its colour profile is read
    purpose: crate::mods::heic::Purpose,     // Argentum: what a HEIC is decoded for
) -> Result<DynamicImage> {
    let check_cancel = || -> Result<()> {
        if let Some((tracker, generation)) = &cancel_token
            && tracker.load(Ordering::SeqCst) != *generation
        {
            return Err(anyhow!("Load cancelled"));
        }
        Ok(())
    };

    // Argentum: a HEIC, which `image` can't read, is decoded by the system,
    // and comes back upright and in sRGB like everything below.
    if crate::mods::heic::is_heif(bytes) {
        check_cancel()?;
        let image = crate::mods::heic::decode(bytes, rule, purpose)?;
        check_cancel()?;
        return Ok(image);
    }

    let cursor = Cursor::new(bytes);
    let mut reader = ImageReader::new(cursor.clone())
        .with_guessed_format()
        .context("Failed to guess image format")?;

    // Argentum: sensible limits instead of RapidRAW's `no_limits()`
    // (mods/decode_limits.rs): the header's size is checked before any buffer
    // is allocated from it.
    reader.limits(crate::mods::decode_limits::limits());

    check_cancel()?;

    // RapidRAW 47e6274b: src-tauri/src/image_loader.rs
    let mut decoder = reader.into_decoder().context("Failed to decode image")?;
    let (width, height) = decoder.dimensions();
    crate::mods::decode_limits::check_pixels(width, height).map_err(|e| anyhow!(e))?;
    // Argentum: `into_decoder` skips the allocation budget `decode` applies.
    crate::mods::decode_limits::check_bytes(width, height, decoder.total_bytes())
        .map_err(|e| anyhow!(e))?;
    let icc_profile = decoder.icc_profile().ok().flatten();
    let decoded_colour = decoder.color_type(); // Argentum: for a linear float, below
    let image = DynamicImage::from_decoder(decoder).context("Failed to decode image")?;
    check_cancel()?;

    let exif = ExifReader::new()
        .read_from_container(&mut cursor.clone())
        .ok();
    let orientation = exif.as_ref().and_then(|exif| {
        exif.get_field(Tag::Orientation, exif::In::PRIMARY)?
            .value
            .get_uint(0)
    });
    let oriented_image = match orientation {
        Some(orientation) => apply_orientation(
            image,
            Orientation::from_u16(orientation as u16).unwrap_or(Orientation::Normal),
        ),
        None => image,
    };

    let mut rgb = oriented_image.to_rgb32f();
    // Argentum: in mods/icc_input.rs, for photos whose rule reads profiles.
    let source_profile = rule
        .reads_colour_profiles()
        .then(|| crate::mods::icc_input::source_profile(icc_profile.as_deref(), exif.as_ref()))
        .flatten();
    // Argentum: an EXR, Radiance HDR or float TIFF holds linear light, for
    // photos whose rule reads it so (mods/icc_input.rs, from RapidRAW a3307960).
    if rule.reads_linear_floats()
        && crate::mods::icc_input::is_linear_float(decoded_colour, source_profile.as_ref())
    {
        check_cancel()?;
        crate::mods::icc_input::convert_linear_to_srgb(rgb.as_mut(), source_profile.as_ref());
    } else if let Some(profile) = source_profile {
        check_cancel()?;
        if let Err(e) = crate::mods::icc_input::convert_to_srgb(rgb.as_mut(), &profile) {
            log::warn!("Unsupported embedded colour profile ({e}), assuming sRGB");
        }
    }

    Ok(DynamicImage::ImageRgb32F(rgb))
}

pub fn composite_patches_on_image(
    base_image: &DynamicImage,
    current_adjustments: &Value,
    rule: crate::mods::highlight_rule::Rule,
) -> Result<DynamicImage> {
    composite_patches_on_image_within(
        base_image,
        current_adjustments,
        rule,
        crate::mods::decode_limits::MAX_ALLOC_BYTES,
    )
}

/// What a patch holds once decoded, in bytes (4 a pixel, mask and colour): at
/// its own size when it is cropped, at the photo's otherwise. Read from its
/// image's header, before any of it is decoded.
fn patch_cost(patch_obj: &Value, base_w: u32, base_h: u32) -> Result<u64> {
    let patch_data = patch_obj.get("patchData").context("Missing patchData")?;
    let cropped = patch_data.get("offsetX").and_then(|v| v.as_u64()).is_some()
        && patch_data.get("offsetY").and_then(|v| v.as_u64()).is_some();
    let (w, h) = if cropped {
        let color = patch_data.get("color").and_then(|v| v.as_str()).unwrap_or("");
        let bytes = general_purpose::STANDARD.decode(color)?;
        image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()?
            .into_dimensions()?
    } else {
        (base_w, base_h)
    };
    Ok(u64::from(w) * u64::from(h) * 4)
}

/// The patches of an edit laid down in their stored order, a few at a time: each
/// batch is decoded, composited and dropped before the next, so no more than
/// `budget` bytes of decoded patches are held at once, however many patches
/// there are. The pixels are those of laying them all down together.
fn composite_patches_on_image_within(
    base_image: &DynamicImage,
    current_adjustments: &Value,
    rule: crate::mods::highlight_rule::Rule,
    budget: u64,
) -> Result<DynamicImage> {
    let patches_val = match current_adjustments.get("aiPatches") {
        Some(val) => val,
        None => return Ok(base_image.clone()),
    };

    let patches_arr = match patches_val.as_array() {
        Some(arr) if !arr.is_empty() => arr,
        _ => return Ok(base_image.clone()),
    };

    let visible_patches: Vec<&Value> = patches_arr
        .par_iter()
        .filter(|patch_obj| {
            let is_visible = patch_obj
                .get("visible")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if !is_visible {
                return false;
            }
            patch_obj
                .get("patchData")
                .and_then(|data| data.get("color"))
                .and_then(|color| color.as_str())
                .is_some_and(|s| !s.is_empty())
        })
        .collect();

    if visible_patches.is_empty() {
        return Ok(base_image.clone());
    }

    let (base_w, base_h) = base_image.dimensions();
    let mut batches: Vec<Vec<&Value>> = Vec::new();
    let mut held = 0u64;
    for patch in visible_patches {
        let cost = patch_cost(patch, base_w, base_h)?;
        if cost > budget {
            return Err(anyhow!(
                "An AI patch of this edit needs more memory than the {} MB limit",
                budget / 1_000_000
            ));
        }
        if batches.is_empty() || held + cost > budget {
            batches.push(Vec::new());
            held = 0;
        }
        held += cost;
        if let Some(batch) = batches.last_mut() {
            batch.push(patch);
        }
    }
    let mut composited: Option<DynamicImage> = None;
    for batch in &batches {
        let next = composite_batch(
            composited.as_ref().unwrap_or(base_image),
            batch,
            current_adjustments,
            rule,
        )?;
        composited = Some(next);
    }
    Ok(composited.unwrap_or_else(|| base_image.clone()))
}

/// `visible_patches` decoded together and laid over `base_image`.
fn composite_batch(
    base_image: &DynamicImage,
    visible_patches: &[&Value],
    current_adjustments: &Value,
    rule: crate::mods::highlight_rule::Rule,
) -> Result<DynamicImage> {
    let (base_w, base_h) = base_image.dimensions();

    struct DecodedPatch {
        offset_x: Option<u32>,
        offset_y: Option<u32>,
        mask: image::GrayImage,
        color: image::RgbImage,
        is_srgb_encoded: bool,
    }

    let decoded_patches: Result<Vec<DecodedPatch>> = visible_patches
        .par_iter()
        .map(|patch_obj| {
            let patch_data = patch_obj.get("patchData").context("Missing patchData")?;
            let offset_x = patch_data
                .get("offsetX")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let offset_y = patch_data
                .get("offsetY")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let is_cropped = offset_x.is_some() && offset_y.is_some();

            let is_srgb_encoded = patch_data
                .get("isSrgbEncoded")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let mask_bitmap = if let Some(mask_b64) = patch_data
                .get("mask")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                let mask_bytes = general_purpose::STANDARD.decode(mask_b64)?;
                let mask_img = image::load_from_memory(&mask_bytes)?.to_luma8();
                if !is_cropped && (mask_img.width() != base_w || mask_img.height() != base_h) {
                    imageops::resize(&mask_img, base_w, base_h, imageops::FilterType::Lanczos3)
                } else {
                    mask_img
                }
            } else {
                // Argentum: its strokes on the edit's geometry (mods/mask_anchor.rs).
                let mut patch = (*patch_obj).clone();
                crate::mods::mask_anchor::anchored_container(&mut patch, current_adjustments, rule);
                let patch_info: PatchMaskInfo = serde_json::from_value(patch)
                    .context("Failed to deserialize patch info for mask generation")?;

                let mask_def = MaskDefinition {
                    id: patch_info.id,
                    name: patch_info.name,
                    visible: true,
                    invert: patch_info.invert,
                    opacity: 100.0,
                    adjustments: Value::Null,
                    sub_masks: patch_info.sub_masks,
                };

                let orientation_steps = current_adjustments
                    .get("orientationSteps")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u8;
                let (trans_w, trans_h) = if orientation_steps % 2 == 1 {
                    (base_h, base_w)
                } else {
                    (base_w, base_h)
                };

                let mut gen_mask =
                    generate_mask_bitmap(&mask_def, trans_w, trans_h, 1.0, (0.0, 0.0), None)
                        .context("Failed to generate mask from sub_masks for compositing")?;

                gen_mask =
                    crate::image_processing::inverse_transform_mask(gen_mask, current_adjustments, rule);

                if let (Some(ox), Some(oy)) = (offset_x, offset_y) {
                    let w = patch_data
                        .get("width")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as u32)
                        .unwrap_or(base_w);
                    let h = patch_data
                        .get("height")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as u32)
                        .unwrap_or(base_h);
                    let crop_w = w.min(base_w.saturating_sub(ox));
                    let crop_h = h.min(base_h.saturating_sub(oy));
                    gen_mask = imageops::crop_imm(&gen_mask, ox, oy, crop_w, crop_h).to_image();
                }
                gen_mask
            };

            let color_b64 = patch_data
                .get("color")
                .and_then(|v| v.as_str())
                .context("Missing color data")?;
            let color_bytes = general_purpose::STANDARD.decode(color_b64)?;
            let color_image_u8 = image::load_from_memory(&color_bytes)?.to_rgb8();

            // The colour is read with the mask's own width, so it is the mask's
            // size (a patch that was cropped is saved at the same size as its mask).
            let (patch_w, patch_h) = color_image_u8.dimensions();
            let (want_w, want_h) = if is_cropped {
                mask_bitmap.dimensions()
            } else {
                (base_w, base_h)
            };
            let final_color = if want_w != patch_w || want_h != patch_h {
                imageops::resize(
                    &color_image_u8,
                    want_w,
                    want_h,
                    imageops::FilterType::Lanczos3,
                )
            } else {
                color_image_u8
            };

            Ok(DecodedPatch {
                offset_x,
                offset_y,
                mask: mask_bitmap,
                color: final_color,
                is_srgb_encoded,
            })
        })
        .collect();

    let decoded_patches = decoded_patches?;

    let mut composited_image = base_image.clone();
    let lut = srgb_to_linear_lut();

    let get_color = |patch: &DecodedPatch, r: u8, g: u8, b: u8| -> (f32, f32, f32) {
        if patch.is_srgb_encoded {
            (lut[r as usize], lut[g as usize], lut[b as usize])
        } else {
            (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
        }
    };

    match &mut composited_image {
        DynamicImage::ImageRgb32F(img_buf) => {
            for patch in decoded_patches {
                let mask_raw = patch.mask.as_raw();
                let color_raw = patch.color.as_raw();
                let patch_w = patch.mask.width() as usize;

                if let (Some(ox), Some(oy)) = (patch.offset_x, patch.offset_y) {
                    let max_x = (ox + patch.mask.width()).min(base_w);
                    let max_y = (oy + patch.mask.height()).min(base_h);

                    let crop_w = max_x.saturating_sub(ox) as usize;
                    let crop_h = max_y.saturating_sub(oy) as usize;

                    if crop_w == 0 || crop_h == 0 {
                        continue;
                    }

                    let base_w_usize = base_w as usize;
                    let ox_usize = ox as usize;
                    let oy_usize = oy as usize;

                    img_buf
                        .par_chunks_mut(base_w_usize * 3)
                        .enumerate()
                        .skip(oy_usize)
                        .take(crop_h)
                        .for_each(|(y, row)| {
                            let py = y - oy_usize;
                            let patch_row_start = py * patch_w;

                            for x in ox_usize..(ox_usize + crop_w) {
                                let px = x - ox_usize;
                                let mask_idx = patch_row_start + px;
                                let mask_value = mask_raw[mask_idx];

                                if mask_value > 0 {
                                    let color_idx = mask_idx * 3;
                                    let pr_u8 = color_raw[color_idx];
                                    let pg_u8 = color_raw[color_idx + 1];
                                    let pb_u8 = color_raw[color_idx + 2];

                                    let (pr, pg, pb) = get_color(&patch, pr_u8, pg_u8, pb_u8);

                                    let alpha = mask_value as f32 / 255.0;
                                    let one_minus_alpha = 1.0 - alpha;

                                    let base_idx = x * 3;
                                    row[base_idx] = pr * alpha + row[base_idx] * one_minus_alpha;
                                    row[base_idx + 1] =
                                        pg * alpha + row[base_idx + 1] * one_minus_alpha;
                                    row[base_idx + 2] =
                                        pb * alpha + row[base_idx + 2] * one_minus_alpha;
                                }
                            }
                        });
                } else {
                    img_buf
                        .par_chunks_mut((base_w * 3) as usize)
                        .enumerate()
                        .for_each(|(y, row)| {
                            let patch_row_start = y * patch_w;
                            for x in 0..base_w as usize {
                                let mask_idx = patch_row_start + x;
                                let mask_value = mask_raw[mask_idx];
                                if mask_value > 0 {
                                    let color_idx = mask_idx * 3;
                                    let pr_u8 = color_raw[color_idx];
                                    let pg_u8 = color_raw[color_idx + 1];
                                    let pb_u8 = color_raw[color_idx + 2];

                                    let (pr, pg, pb) = get_color(&patch, pr_u8, pg_u8, pb_u8);

                                    let alpha = mask_value as f32 / 255.0;
                                    let one_minus_alpha = 1.0 - alpha;

                                    row[x * 3] = pr * alpha + row[x * 3] * one_minus_alpha;
                                    row[x * 3 + 1] = pg * alpha + row[x * 3 + 1] * one_minus_alpha;
                                    row[x * 3 + 2] = pb * alpha + row[x * 3 + 2] * one_minus_alpha;
                                }
                            }
                        });
                }
            }
        }
        DynamicImage::ImageRgba32F(img_buf) => {
            for patch in decoded_patches {
                let mask_raw = patch.mask.as_raw();
                let color_raw = patch.color.as_raw();
                let patch_w = patch.mask.width() as usize;

                if let (Some(ox), Some(oy)) = (patch.offset_x, patch.offset_y) {
                    let max_x = (ox + patch.mask.width()).min(base_w);
                    let max_y = (oy + patch.mask.height()).min(base_h);

                    let crop_w = max_x.saturating_sub(ox) as usize;
                    let crop_h = max_y.saturating_sub(oy) as usize;

                    if crop_w == 0 || crop_h == 0 {
                        continue;
                    }

                    let base_w_usize = base_w as usize;
                    let ox_usize = ox as usize;
                    let oy_usize = oy as usize;

                    img_buf
                        .par_chunks_mut(base_w_usize * 4)
                        .enumerate()
                        .skip(oy_usize)
                        .take(crop_h)
                        .for_each(|(y, row)| {
                            let py = y - oy_usize;
                            let patch_row_start = py * patch_w;

                            for x in ox_usize..(ox_usize + crop_w) {
                                let px = x - ox_usize;
                                let mask_idx = patch_row_start + px;
                                let mask_value = mask_raw[mask_idx];

                                if mask_value > 0 {
                                    let color_idx = mask_idx * 3;
                                    let pr_u8 = color_raw[color_idx];
                                    let pg_u8 = color_raw[color_idx + 1];
                                    let pb_u8 = color_raw[color_idx + 2];

                                    let (pr, pg, pb) = get_color(&patch, pr_u8, pg_u8, pb_u8);
                                    let alpha = mask_value as f32 / 255.0;
                                    let one_minus_alpha = 1.0 - alpha;

                                    let base_idx = x * 4;
                                    row[base_idx] = pr * alpha + row[base_idx] * one_minus_alpha;
                                    row[base_idx + 1] =
                                        pg * alpha + row[base_idx + 1] * one_minus_alpha;
                                    row[base_idx + 2] =
                                        pb * alpha + row[base_idx + 2] * one_minus_alpha;
                                }
                            }
                        });
                } else {
                    img_buf
                        .par_chunks_mut((base_w * 4) as usize)
                        .enumerate()
                        .for_each(|(y, row)| {
                            let patch_row_start = y * patch_w;
                            for x in 0..base_w as usize {
                                let mask_idx = patch_row_start + x;
                                let mask_value = mask_raw[mask_idx];
                                if mask_value > 0 {
                                    let color_idx = mask_idx * 3;
                                    let pr_u8 = color_raw[color_idx];
                                    let pg_u8 = color_raw[color_idx + 1];
                                    let pb_u8 = color_raw[color_idx + 2];

                                    let (pr, pg, pb) = get_color(&patch, pr_u8, pg_u8, pb_u8);

                                    let alpha = mask_value as f32 / 255.0;
                                    let one_minus_alpha = 1.0 - alpha;

                                    row[x * 4] = pr * alpha + row[x * 4] * one_minus_alpha;
                                    row[x * 4 + 1] = pg * alpha + row[x * 4 + 1] * one_minus_alpha;
                                    row[x * 4 + 2] = pb * alpha + row[x * 4 + 2] * one_minus_alpha;
                                }
                            }
                        });
                }
            }
        }
        _ => {
            let mut rgba32_img = composited_image.to_rgba32f();
            for patch in decoded_patches {
                let mask_raw = patch.mask.as_raw();
                let color_raw = patch.color.as_raw();
                let patch_w = patch.mask.width() as usize;

                if let (Some(ox), Some(oy)) = (patch.offset_x, patch.offset_y) {
                    let max_x = (ox + patch.mask.width()).min(base_w);
                    let max_y = (oy + patch.mask.height()).min(base_h);

                    let crop_w = max_x.saturating_sub(ox) as usize;
                    let crop_h = max_y.saturating_sub(oy) as usize;

                    if crop_w == 0 || crop_h == 0 {
                        continue;
                    }

                    let base_w_usize = base_w as usize;
                    let ox_usize = ox as usize;
                    let oy_usize = oy as usize;

                    rgba32_img
                        .par_chunks_mut(base_w_usize * 4)
                        .enumerate()
                        .skip(oy_usize)
                        .take(crop_h)
                        .for_each(|(y, row)| {
                            let py = y - oy_usize;
                            let patch_row_start = py * patch_w;

                            for x in ox_usize..(ox_usize + crop_w) {
                                let px = x - ox_usize;
                                let mask_idx = patch_row_start + px;
                                let mask_value = mask_raw[mask_idx];

                                if mask_value > 0 {
                                    let color_idx = mask_idx * 3;
                                    let pr_u8 = color_raw[color_idx];
                                    let pg_u8 = color_raw[color_idx + 1];
                                    let pb_u8 = color_raw[color_idx + 2];

                                    let (pr, pg, pb) = get_color(&patch, pr_u8, pg_u8, pb_u8);
                                    let alpha = mask_value as f32 / 255.0;
                                    let one_minus_alpha = 1.0 - alpha;

                                    let base_idx = x * 4;
                                    row[base_idx] = pr * alpha + row[base_idx] * one_minus_alpha;
                                    row[base_idx + 1] =
                                        pg * alpha + row[base_idx + 1] * one_minus_alpha;
                                    row[base_idx + 2] =
                                        pb * alpha + row[base_idx + 2] * one_minus_alpha;
                                }
                            }
                        });
                } else {
                    rgba32_img
                        .par_chunks_mut((base_w * 4) as usize)
                        .enumerate()
                        .for_each(|(y, row)| {
                            let patch_row_start = y * patch_w;
                            for x in 0..base_w as usize {
                                let mask_idx = patch_row_start + x;
                                let mask_value = mask_raw[mask_idx];
                                if mask_value > 0 {
                                    let color_idx = mask_idx * 3;
                                    let pr_u8 = color_raw[color_idx];
                                    let pg_u8 = color_raw[color_idx + 1];
                                    let pb_u8 = color_raw[color_idx + 2];

                                    let (pr, pg, pb) = get_color(&patch, pr_u8, pg_u8, pb_u8);
                                    let alpha = mask_value as f32 / 255.0;
                                    let one_minus_alpha = 1.0 - alpha;

                                    row[x * 4] = pr * alpha + row[x * 4] * one_minus_alpha;
                                    row[x * 4 + 1] = pg * alpha + row[x * 4 + 1] * one_minus_alpha;
                                    row[x * 4 + 2] = pb * alpha + row[x * 4 + 2] * one_minus_alpha;
                                }
                            }
                        });
                }
            }
            composited_image = DynamicImage::ImageRgba32F(rgba32_img);
        }
    }

    Ok(composited_image)
}

#[tauri::command]
pub fn is_image_cached(
    path: String,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> bool {
    let (source_path, _) = parse_virtual_path(&path);
    let source_path_str = source_path.to_string_lossy().to_string();
    // RapidRAW e11750e7: only a decode of the file as it is now counts.
    let settings = load_settings(app_handle).unwrap_or_default();
    let Some(fingerprint) = DecodeFingerprint::for_file(&source_path, &settings) else {
        return false;
    };
    state
        .decoded_image_cache
        .lock()
        .unwrap()
        .get(&source_path_str, &fingerprint)
        .is_some()
}

/// Why this photo cannot be opened yet. Opening is the user's act, so on Windows
/// the read fetches an online-only photo, as opening it in Explorer does. On a
/// Mac that read froze the app (RapidRAW 1f152fa3), so Finder fetches it first.
fn open_refusal(system: System, source_path: &Path) -> Option<String> {
    (system == System::Mac && crate::file_management::is_cloud_placeholder(source_path)).then(|| {
        format!(
            "'{}' is stored in iCloud and hasn't been downloaded yet. Download it in Finder, then try again.",
            source_path.display()
        )
    })
}

/// Reads and decodes `path` at full size, with its EXIF: what `load_image` does
/// on a cache miss, and what the next-photo preload does ahead of it
/// (mods/preload.rs). Gives up with "Load cancelled" once `cancel_token` moves on.
pub(crate) fn decode_for_editor(
    path: &str,
    settings: &AppSettings,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<(DynamicImage, HashMap<String, String>), String> {
    let cancelled = || {
        cancel_token
            .as_ref()
            .is_some_and(|(tracker, generation)| tracker.load(Ordering::SeqCst) != *generation)
    };
    if cancelled() {
        return Err("Load cancelled".to_string());
    }
    let mapped = read_file_mapped(Path::new(path));
    let read;
    let bytes: &[u8] = match &mapped {
        Ok(mmap) => mmap,
        Err(e) => {
            log::warn!(
                "Failed to memory-map file '{}': {}. Falling back to standard read.",
                path,
                e
            );
            read = fs::read(path)
                .map_err(|io_err| format!("Fallback read failed for {}: {}", path, io_err))?;
            &read
        }
    };
    if cancelled() {
        return Err("Load cancelled".to_string());
    }
    let img = load_base_image_from_bytes(bytes, path, false, settings, cancel_token)
        .map_err(|e| e.to_string())?;
    let exif = exif_processing::read_exif_data(path, bytes);
    Ok((img, exif))
}

#[tauri::command]
pub async fn load_image(
    path: String,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<LoadImageResult, String> {
    let my_generation = state.load_image_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let cancel_token = Some((state.load_image_generation.clone(), my_generation));

    {
        *state
            .original_image
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        *state
            .cached_preview
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        crate::mods::gl_turn::clear_image_cache(&state);
        *state
            .full_warped_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        crate::cache_utils::clear_preview_stage_caches(&state);

        state
            .mask_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        state
            .patch_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        state
            .geometry_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();

        *state.hdr_result.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *state
            .panorama_result
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }

    let (source_path, sidecar_path) = parse_virtual_path(&path);
    let source_path_str = source_path.to_string_lossy().to_string();
    let preloader = &crate::mods::preload::PRELOADER;
    preloader.cancel_unless(&source_path_str);

    let metadata: ImageMetadata = crate::exif_processing::load_sidecar(&sidecar_path);

    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    let path_clone = source_path_str.clone();

    // RapidRAW e11750e7: taken before the decode, so a setting changed while it
    // runs leaves an entry that no longer matches rather than old pixels.
    let fingerprint = DecodeFingerprint::for_file(&source_path, &settings);
    // A preload of this photo under way ends in the cache, or makes way for a decode on all the cores.
    preloader.finish_or_cancel(&source_path_str).await;
    let cached_data = fingerprint.as_ref().and_then(|fingerprint| {
        state
            .decoded_image_cache
            .lock()
            .unwrap()
            .get(&source_path_str, fingerprint)
    });

    let (pristine_arc, exif_data) = if let Some((cached_img, cached_exif)) = cached_data {
        (cached_img, cached_exif)
    } else {
        if let Some(refusal) = open_refusal(THIS_SYSTEM, &source_path) {
            return Err(refusal);
        }

        let decode_began = Instant::now();
        let (pristine_img, exif_data_loaded) = tokio::task::spawn_blocking(move || {
            decode_for_editor(&path_clone, &settings, cancel_token)
        })
        .await
        .map_err(|e| e.to_string())??;
        preloader.note_full_speed_decode(decode_began.elapsed());

        let arc_img = Arc::new(pristine_img);

        if let Some(fingerprint) = fingerprint {
            state.decoded_image_cache.lock().unwrap().insert(
                source_path_str.clone(),
                fingerprint,
                arc_img.clone(),
                exif_data_loaded.clone(),
            );
        }

        (arc_img, exif_data_loaded)
    };

    if state.load_image_generation.load(Ordering::SeqCst) != my_generation {
        return Err("Load cancelled".to_string());
    }

    let is_raw = is_raw_file(&source_path_str);

    if state.load_image_generation.load(Ordering::SeqCst) != my_generation {
        return Err("Load cancelled".to_string());
    }

    let (orig_width, orig_height) = pristine_arc.dimensions();
    let as_shot = crate::as_shot::as_shot(&source_path_str);
    if is_raw {
        log::info!(
            "Baseline exposure for '{}': DNG baseline {:+.2} EV, highlight preservation {:+.2} EV",
            source_path_str,
            as_shot.exposure.dng_baseline,
            as_shot.exposure.highlight_preservation
        );
    }

    *state.original_image.lock().unwrap() = Some(LoadedImage {
        path,
        image: pristine_arc,
        is_raw,
        as_shot,
    });

    Ok(LoadImageResult {
        width: orig_width,
        height: orig_height,
        metadata,
        exif: exif_data,
        is_raw,
        as_shot_white_balance: as_shot.white_balance,
    })
}

#[cfg(test)]
mod ifd_tests {
    use super::*;

    /// One IFD of 65535 entries, each a tag-330 list of 8 offsets that all point back at it.
    #[test]
    fn a_tiff_made_of_sub_ifd_lists_is_scanned_for_a_bounded_number_of_offsets() {
        let entries = 65_535usize;
        let list_at = 10 + entries * 12;
        let mut tiff = vec![b'I', b'I', 42, 0, 8, 0, 0, 0];
        tiff.extend_from_slice(&(entries as u16).to_le_bytes());
        for _ in 0..entries {
            tiff.extend_from_slice(&330u16.to_le_bytes());
            tiff.extend_from_slice(&4u16.to_le_bytes());
            tiff.extend_from_slice(&8u32.to_le_bytes());
            tiff.extend_from_slice(&(list_at as u32).to_le_bytes());
        }
        tiff.extend_from_slice(&[0; 4]);
        for _ in 0..8 {
            tiff.extend_from_slice(&8u32.to_le_bytes());
        }
        assert!(largest_tiff_jpeg_preview(&tiff).is_none());
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_a_mac_refuses_to_open_an_online_only_photo() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a.jpg");
        fs::write(&photo, b"x").unwrap();
        let marked = std::process::Command::new("attrib")
            .arg("+O")
            .arg(&photo)
            .status()
            .unwrap();
        assert!(marked.success());

        assert_eq!(open_refusal(System::Windows, &photo), None);
        assert!(open_refusal(System::Mac, &photo).is_some());
    }
}

#[cfg(test)]
mod decode_limit_tests {
    use super::*;
    use crate::mods::highlight_rule::Rule;

    /// A PNG signature and header declaring `width` x `height`, with no pixel data.
    fn png_header_only(width: u32, height: u32) -> Vec<u8> {
        let mut chunk = b"IHDR".to_vec();
        chunk.extend_from_slice(&width.to_be_bytes());
        chunk.extend_from_slice(&height.to_be_bytes());
        chunk.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(&chunk);
        png.extend_from_slice(&crc32fast::hash(&chunk).to_be_bytes());
        png
    }

    #[test]
    fn a_header_declaring_a_huge_image_is_refused_quickly() {
        let bytes = png_header_only(60_000, 60_000);
        let started = std::time::Instant::now();
        let result = load_image_with_orientation(
            &bytes,
            None,
            Rule::Rebuild,
            crate::mods::heic::Purpose::Open,
        );
        assert!(result.is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn a_small_image_still_decodes_to_the_same_pixels() {
        let source = image::RgbImage::from_fn(5, 3, |x, y| {
            image::Rgb([(x * 50) as u8, (y * 80) as u8, 200])
        });
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(source.clone())
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let loaded =
            load_image_with_orientation(&png, None, Rule::Rebuild, crate::mods::heic::Purpose::Open)
            .unwrap()
            .to_rgb8();
        assert_eq!(loaded, source);
    }

    /// An EXR, a Radiance HDR and a float TIFF hold linear light: mid-grey
    /// 0.18 shows as sRGB 0.461, and two stops over stays above one. An edit
    /// made before the linear rule keeps reading the numbers as they are.
    #[test]
    fn linear_float_files_are_read_as_linear_light_in_new_edits() {
        let image = DynamicImage::ImageRgb32F(image::Rgb32FImage::from_fn(4, 2, |x, _| {
            let v = if x == 0 { 4.0 } else { 0.18 };
            image::Rgb([v, v, v])
        }));
        for format in [
            image::ImageFormat::OpenExr,
            image::ImageFormat::Hdr,
            image::ImageFormat::Tiff,
        ] {
            let mut bytes = Vec::new();
            image
                .write_to(&mut Cursor::new(&mut bytes), format)
                .unwrap();
            let load = |rule| {
                load_image_with_orientation(&bytes, None, rule, crate::mods::heic::Purpose::Open)
                    .unwrap()
                    .to_rgb32f()
            };
            let new = load(Rule::LATEST);
            assert!(
                (new.get_pixel(1, 0)[1] - 0.4614).abs() < 2e-3,
                "{format:?}: {:?}",
                new.get_pixel(1, 0)
            );
            assert!(new.get_pixel(0, 0)[1] > 1.8, "{format:?}");
            let before = load(Rule::PullShadowsDemosaicProfiles);
            assert!(
                (before.get_pixel(1, 0)[1] - 0.18).abs() < 2e-3,
                "{format:?}: {:?}",
                before.get_pixel(1, 0)
            );
        }
    }
}

#[cfg(test)]
mod patch_tests {
    use super::*;
    use std::io::Cursor;

    fn png_of(image: DynamicImage) -> String {
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        general_purpose::STANDARD.encode(bytes.get_ref())
    }

    fn patch(mask_side: u32, color_side: u32, offset: Option<u32>) -> Value {
        let mask = image::GrayImage::from_pixel(mask_side, mask_side, image::Luma([255]));
        let color = image::RgbImage::from_pixel(color_side, color_side, image::Rgb([200, 40, 40]));
        let mut data = serde_json::json!({
            "mask": png_of(DynamicImage::ImageLuma8(mask)),
            "color": png_of(DynamicImage::ImageRgb8(color)),
        });
        if let Some(offset) = offset {
            data["offsetX"] = offset.into();
            data["offsetY"] = offset.into();
        }
        serde_json::json!({ "visible": true, "patchData": data })
    }

    fn base() -> DynamicImage {
        DynamicImage::ImageRgb32F(image::Rgb32FImage::from_pixel(8, 8, image::Rgb([0.1; 3])))
    }

    fn composite(patches: Vec<Value>) -> DynamicImage {
        let edit = serde_json::json!({ "aiPatches": patches });
        composite_patches_on_image(&base(), &edit, crate::mods::highlight_rule::Rule::LATEST)
            .unwrap()
    }

    #[test]
    fn a_cropped_patch_whose_colour_is_smaller_than_its_mask_does_not_panic() {
        let out = composite(vec![patch(4, 1, Some(0))]).to_rgb32f();
        assert!(
            out.get_pixel(1, 1)[0] > 0.1,
            "the patch is laid over the photo"
        );
        assert_eq!(out.get_pixel(6, 6)[0], 0.1, "and only where its mask is");
    }

    #[test]
    fn a_cropped_patch_with_matching_sizes_composites_as_before() {
        let same = composite(vec![patch(4, 4, Some(2))]).to_rgb32f();
        assert_eq!(same.get_pixel(0, 0)[0], 0.1);
        assert!(same.get_pixel(3, 3)[0] > 0.1);
    }

    /// Patches of different sizes and places, some uncropped, overlapping.
    fn mixed_edit() -> Value {
        let patches = vec![
            patch(8, 8, None),
            patch(4, 4, Some(0)),
            patch(3, 2, Some(2)),
            patch(2, 2, Some(1)),
            patch(8, 8, None),
        ];
        serde_json::json!({ "aiPatches": patches })
    }

    #[test]
    fn patches_laid_down_in_batches_are_the_pixels_of_laying_them_all_down_together() {
        let rule = crate::mods::highlight_rule::Rule::LATEST;
        let all = composite_patches_on_image_within(&base(), &mixed_edit(), rule, u64::MAX).unwrap();
        // The smallest budget that takes the largest patch: one or two at a time.
        for budget in [8 * 8 * 4, 8 * 8 * 4 + 4 * 4 * 4, 8 * 8 * 4 * 2] {
            let batched =
                composite_patches_on_image_within(&base(), &mixed_edit(), rule, budget).unwrap();
            assert_eq!(batched.to_rgb32f().as_raw(), all.to_rgb32f().as_raw(), "{budget}");
        }
    }

    #[test]
    fn hundreds_of_patches_pass_and_only_one_over_the_budget_by_itself_is_an_error() {
        let patches: Vec<Value> = (0..500).map(|_| patch(2, 2, Some(0))).collect();
        assert!(composite(patches.clone()).to_rgb32f().get_pixel(0, 0)[0] > 0.1);
        let edit = serde_json::json!({ "aiPatches": patches });
        let rule = crate::mods::highlight_rule::Rule::LATEST;
        // A budget that holds one patch at a time (16 bytes) renders all 500.
        assert!(composite_patches_on_image_within(&base(), &edit, rule, 16).is_ok());
        let error = composite_patches_on_image_within(&base(), &edit, rule, 15).unwrap_err();
        assert!(error.to_string().contains("more memory"), "{error}");
    }
}
