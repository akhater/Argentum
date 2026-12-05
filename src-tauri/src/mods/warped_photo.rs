//! The picture of a photo that is not open, as the editor's own measurements
//! and masks read the open one. Ours.
//!
//! The photo is decoded as for an export, its inpainted areas composited and
//! its geometry applied through `build_full_warped_image`, which is what
//! `get_cached_full_warped_image` builds for the open photo. Restore & Enlarge
//! loads one the same way (super_resolution.rs `load_source`). Used by Auto
//! white balance on pasted photos (auto_wb_photo.rs) and by AI masks found
//! again on each photo a preset or a paste reaches (selection_again.rs), or a
//! command-line export's edit (override_ai.rs, with that edit's geometry).

use image::DynamicImage;

use crate::app_settings::AppSettings;

/// The photo at `path` (a virtual copy's path included) and the edit in its
/// sidecar, which the picture's geometry comes from.
pub fn load(
    path: &str,
    settings: &AppSettings,
) -> Result<(DynamicImage, serde_json::Value), String> {
    let (_, sidecar_path) = crate::file_management::parse_virtual_path(path);
    let adjustments = crate::exif_processing::load_sidecar(&sidecar_path).adjustments;
    let picture = warped(path, &decode(path, settings)?, &adjustments)?;
    Ok((picture, adjustments))
}

/// The photo's file at `path`, decoded as for an export.
pub fn decode(path: &str, settings: &AppSettings) -> Result<DynamicImage, String> {
    let (source_path, _) = crate::file_management::parse_virtual_path(path);
    let source = source_path.to_string_lossy();
    let bytes = std::fs::read(&source_path).map_err(|e| format!("Could not read {source}: {e}"))?;
    crate::image_loader::load_base_image_from_bytes(&bytes, &source, false, settings, None)
        .map_err(|e| format!("Could not decode {source}: {e}"))
}

/// `decoded`, the photo at `path`, with the inpainted areas and the geometry
/// of `adjustments`.
pub fn warped(
    path: &str,
    decoded: &DynamicImage,
    adjustments: &serde_json::Value,
) -> Result<DynamicImage, String> {
    let rule = crate::mods::highlight_rule::rule_for(Some(path)); // Argentum: the rule of the photo's edit
    let patched = crate::image_loader::composite_patches_on_image(decoded, adjustments, rule)
        .map_err(|e| format!("Could not apply the inpainted areas: {e}"))?;
    let is_raw = crate::formats::is_raw_file(&crate::file_management::parse_virtual_path(path).0);
    Ok(
        crate::mask_generation::build_full_warped_image(&patched, is_raw, adjustments, rule)
            .into_owned(),
    )
}
