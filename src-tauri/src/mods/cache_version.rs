//! Throw away cached thumbnails when our decode changes.
//!
//! THE PROBLEM
//!
//! Thumbnails are cached to disk under a hash of the photo's name, size,
//! modification time and the adjustments applied to it — see
//! `compute_thumbnail_cache_keys` in `file_management.rs`. Nothing in that hash
//! describes *how the photo was decoded*.
//!
//! That is fine for RapidRAW, whose decode never changes. It is wrong for us:
//! every fix in `mods/` changes what a correct thumbnail looks like, and the
//! hash does not move, so the app finds the old file and never regenerates it.
//! The library keeps showing pictures rendered by code we have already deleted,
//! while the editor shows the new rendering — the same photo, two colours,
//! depending on where you look at it.
//!
//! It cost real time: the sRAW levels fix landed and the library still showed
//! the green cast, which reads exactly like the fix not working.
//!
//! WHY NOT JUST DELETE THEM BY HAND
//!
//! Because remembering is not a mechanism. It has to happen because the code
//! changed, not because someone thought of it.
//!
//! WHY NOT PUT THE VERSION IN THE HASH
//!
//! That is the better fix and it is one line in `file_management.rs`. This
//! does the same job from our own module, with the same effect.
//!
//! Deleting the files is enough on its own. The thumbnails are served over
//! `http://asset.localhost/...` with no cache headers, and the webview was
//! measured re-reading a file whose bytes had changed underneath it, so there
//! is no second copy hiding in the webview to worry about.

use std::path::{Path, PathBuf};

use crate::mods::thumbnail_files::is_rendered_thumbnail;

#[cfg(test)]
use crate::mods::highlight_rule::Rule;

/// Bump this whenever a change in `mods/` alters how a photo renders.
///
/// Not the app version: this tracks the *pixels*, and most releases do not
/// change them. A new number means every cached thumbnail we rendered is made
/// again once, when its folder is next opened. An unedited RAW that shows its
/// camera's JPEG keeps its thumbnail.
///
/// 1. sRAW black and white levels (`mods/sraw_levels.rs`), and the removal of
///    the D50/D65 matrix correction that had been compensating for them.
/// 2. Blown highlights come out white instead of magenta
///    (`highlights::settle_blown`). Thumbnails made since 2026-09-23 are pink.
/// 3. With recovery on, rebuilt highlights reach neutral half a stop above the
///    clip instead of keeping a lavender cast (`highlights::FADE_SPAN`).
/// 4. RapidRAW 1.6.5: their white balance, guided-filter shadows, highlights,
///    whites, clarity and dehaze, and old white balance edits converted by
///    `mods/wb_legacy.rs`.
/// 5. Linear and radial masks fade with an S-curve instead of a straight ramp
///    (`mods/mask_falloff.rs`).
/// 6. A RAW nobody has edited starts in DNG Standard, with its Sharpen
///    (`mods/dng_standard.rs`, `raw_tone::mode_of`).
/// 7. Inpainted areas sit where they were painted. Their pixels are stored at
///    full size, and were pasted unscaled onto the half-size RAW a thumbnail
///    decodes; a photo with any now decodes at full size for its thumbnail
///    (`image_loader::load_and_composite`).
/// 8. RapidRAW 1.6.7's Highlights (no jump when the slider leaves zero) and
///    Whites (more range), in `shaders/shader.wgsl`.
/// 9. RapidRAW 1.6.7's Relight on a rotated or warped photo: its normals turn
///    with the picture (`effect_maps.rs`).
/// 10. RapidRAW 1.6.7's camera colour the DNG way for photos with no edit yet
///     (`mods/dng_colour.rs`); edits saved before keep theirs.
/// 11. Noise below black is clipped after demosaicing on Bayer sensors, so very
///     high ISO shadows carry less of a red and blue cast (rawler fork, from
///     RAWmakase 4d3f6f8c: `crates/rawmakase-decode/src/demosaic.rs`).
/// 12. Edits saved before 10 take the camera colour the DNG way too
///     (`mods/dng_colour.rs`).
/// 13. Linear DNGs with a black level for each sample of a repeating pattern,
///     such as phone DNGs, are scaled to their white level instead of coming
///     out white (rawler fork, following dnglab 0f645aa6).
/// 14. Photos with no edit yet reconstruct clipped highlights by RAWmakase's
///     pull after demosaic (`mods/highlight_pull.rs`, from RAWmakase 8665ebda);
///     edits saved before keep theirs (`mods/highlight_rule.rs`).
/// 15. Photos with no edit yet keep the colour of very high ISO deep shadows:
///     a full-size Bayer pixel below black is pulled toward grey instead of each
///     channel being clipped at zero (rawler fork, from RAWmakase 23d6c1c4);
///     edits saved before keep theirs (`mods/highlight_rule.rs`).
/// 16. Photos with no edit yet are demosaiced by RapidRAW 1.7.0's RCD and
///     residual interpolation, or Markesteijn on X-Trans (`mods/rr_demosaic.rs`);
///     edits saved before keep rawler's (`mods/highlight_rule.rs`).
/// 17. Photos with no edit yet show a JPEG, TIFF, PNG or HEIC in the colour
///     space its embedded profile (or EXIF) names (`mods/icc_input.rs`);
///     edits saved before keep theirs (`mods/highlight_rule.rs`).
/// 18. Photos with no edit yet read an EXR, a Radiance HDR or a float TIFF with
///     no profile (or a linear one) as linear light (`mods/icc_input.rs`);
///     edits saved before keep theirs (`mods/highlight_rule.rs`).
/// 19. Photos with no edit yet take RapidRAW 1.7.2's fix to the demosaic's
///     green near black (`mods/rr_demosaic.rs`, ffaa8793); edits saved
///     before keep 1.7.0's (`mods/highlight_rule.rs`).
/// 20. Photos with no edit yet take Shadows and Highlights by RAWmakase's rule
///     (`mods/local_tone.rs`); edits saved before keep RapidRAW's
///     (`mods/highlight_rule.rs`).
/// 22. Photos with no edit yet take RAWmakase 0.12.0's exposure offsets for
///     twelve bodies and the Fuji-ish offsets that sit on them
///     (`mods/dng_baseline.tsv`, `engine/src/rm_film_looks.tsv`); edits saved
///     before keep the older ones (`mods/highlight_rule.rs`).
/// 23. Photos with no edit yet read Shadows and Highlights with RAWmakase
///     v0.12.0's refit (`engine/src/rm_local_tone/data_first.rs`, 01ba9a5d);
///     edits saved before keep v0.11.0's weights (`mods/highlight_rule.rs`).
/// 24. AI masks drawn below full size (thumbnails, the preview, a headless export
///     developed at its output size) average their edge pixels instead of taking
///     the nearest one (`mask_generation.rs`, RapidRAW b6365892b).
/// 25. Edits saved before the float rule judge, rebuild and settle a float RAW's
///     highlights as clipped again, as they did before RapidRAW 3bb441705 was
///     taken; photos with no edit yet keep them as merged
///     (`mods/decode.rs`, `mods/highlight_rule.rs`).
/// 26. Photos with no sidecar yet take Dehaze by RAWmakase's haze model
///     (the engine's `rm_dehaze`); edits saved before keep RapidRAW's.
/// 27. Photos with no sidecar yet keep the hue of a measured colour the camera
///     matrix puts outside ProPhoto, pulled toward grey instead of clipped per
///     channel (`mods/gamut_hue.rs`, `raw_processing.rs`); edits saved before
///     keep theirs (`mods/highlight_rule.rs`).
/// 28. Edits saved before the float rule leave a float RAW's highlights as
///     merged too, as photos with no edit yet do: the float rule is retired
///     (`mods/decode.rs`, `mods/highlight_rule.rs`).
/// 29. Edits saved before the dark-green rule take RapidRAW 1.7.2's fix to the
///     demosaic's green near black too, as photos with no edit yet do: the
///     dark-green rule is retired (`mods/rr_demosaic.rs`,
///     `engine/src/rr_demosaic.rs`, `mods/highlight_rule.rs`).
/// 30. Edits saved before the shadow rule keep the colour of very high ISO deep
///     shadows too, as photos with no edit yet do: the shadow rule is retired
///     (`mods/rr_demosaic.rs`, `raw_processing.rs`, `mods/highlight_rule.rs`).
/// 31. The RAW reader follows dnglab 70760326: the camera colour matrices it
///     brings (41 bodies: 8 corrected main matrices, 33 with a second illuminant,
///     the Sony ILCE-7M4 among them) and the Canon EOS R6 Mark III's even active area change a few
///     pixels and the colour of those bodies (`Cargo.toml`, `engine/src/rawler_develop`).
/// 32. A rotated or transformed photo is sampled from the start of each row,
///     not by adding a step pixel after pixel: the rounding no longer adds up
///     towards the right edge (`image_processing::warp_image_geometry`,
///     `mods/warp_precision.rs`).
pub const PIPELINE: u32 = 32;

/// What covers the thumbnail of a photo with no sidecar, for each rule added
/// since 26: the `PIPELINE` that draws it again, or `None` and why none is
/// needed. Such a photo takes `Rule::LATEST` and `highlight_rule::
/// thumbnail_key` adds nothing to its cache key, so a rule that changes how it
/// renders must bump `PIPELINE` and be entered here; the test below fails for
/// a latest rule that is not.
#[cfg(test)]
const RULE_COVERAGE: &[(Rule, Option<u32>, &str)] = &[
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks,
        None,
        "negative Blacks: the slider is 0 on a photo with no edit",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming,
        None,
        "frames the camera's built-in lens correction, which a photo switches on only when opened (newPhotoDefaults.ts)",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites,
        None,
        "positive Whites: the slider is 0 on a photo with no edit",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll,
        None,
        "negative Blacks again: the slider is 0 on a photo with no edit",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe,
        None,
        "manual Chromatic Aberration: the sliders are 0 on a photo with no edit",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone,
        None,
        "a mask's Shadows and Highlights: a photo with no edit has no mask",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut,
        Some(27),
        "decode: a colour outside ProPhoto keeps its hue instead of clipping per channel",
    ),
];

/// Name of the stamp left beside the thumbnails recording what made them.
const STAMP: &str = "argentum-pipeline";

/// Clear the rendered thumbnails if they were made by a different decode.
///
/// Takes the app cache directory, which is where `get_thumb_cache_dir`
/// puts `thumbnails/`. Silent and best-effort: a cache that cannot be read or
/// cleared is not a reason to stop the app starting, it just means some
/// thumbnails stay stale until the user regenerates them.
pub fn clear_thumbnails_if_pipeline_changed(cache_dir: &Path) {
    let stamp = cache_dir.join(STAMP);
    let current = PIPELINE.to_string();

    if std::fs::read_to_string(&stamp).is_ok_and(|found| found.trim() == current) {
        return;
    }

    let thumbnails = cache_dir.join(crate::file_management::THUMBNAIL_DIR);
    let removed = remove_cached_images(&thumbnails);
    if removed > 0 {
        log::info!("decode pipeline is now v{PIPELINE}; dropped {removed} stale thumbnails");
    }

    let _ = std::fs::create_dir_all(cache_dir);
    let _ = std::fs::write(&stamp, current);
}

/// Delete the cached images, and only those.
///
/// Deliberately not `remove_dir_all` on a path assembled from a handle: this
/// removes files it recognises and leaves anything else alone, so a wrong path
/// or a future neighbour file cannot turn into data loss.
fn remove_cached_images(thumbnails: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(thumbnails) else {
        return 0;
    };

    let mut removed = 0;
    for entry in entries.flatten() {
        let path: PathBuf = entry.path();
        if is_cached_render(&path) && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// A thumbnail we rendered. The camera's own JPEG of an unedited RAW stays:
/// no code of ours changes it (`mods/thumbnail_files.rs`).
fn is_cached_render(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    is_rendered_thumbnail(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A photo with no sidecar is drawn again only by `PIPELINE`, so the
    /// latest rule must say which bump covers it, or why none is needed.
    #[test]
    fn the_latest_rule_says_how_its_thumbnails_are_redrawn() {
        let (_, covered_by, why) = RULE_COVERAGE
            .iter()
            .find(|(rule, ..)| *rule == Rule::LATEST)
            .expect("Rule::LATEST has no entry in RULE_COVERAGE: does it change a photo with no edit? bump PIPELINE");
        assert!(!why.is_empty());
        if let Some(version) = covered_by {
            assert!(
                *version <= PIPELINE,
                "covered by v{version}, PIPELINE is v{PIPELINE}"
            );
        }
    }

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("argentum-cache-version-{label}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("thumbnails")).expect("scratch dir");
        dir
    }

    fn touch(path: &Path, name: &str) {
        std::fs::write(path.join(name), b"x").expect("write");
    }

    /// A cache with no stamp is from before this existed, so it must go.
    #[test]
    fn an_unstamped_cache_is_cleared() {
        let dir = scratch("unstamped");
        touch(&dir.join("thumbnails"), "abc_small.jpg");
        touch(&dir.join("thumbnails"), "abc_medium.jpg");

        clear_thumbnails_if_pipeline_changed(&dir);

        assert!(!dir.join("thumbnails/abc_small.jpg").exists());
        assert!(!dir.join("thumbnails/abc_medium.jpg").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join(STAMP)).unwrap(),
            PIPELINE.to_string()
        );
    }

    /// Once stamped, a second start must leave the cache alone — otherwise
    /// every launch throws away work.
    #[test]
    fn a_matching_stamp_keeps_the_cache() {
        let dir = scratch("matching");
        std::fs::write(dir.join(STAMP), PIPELINE.to_string()).expect("stamp");
        touch(&dir.join("thumbnails"), "abc_small.jpg");

        clear_thumbnails_if_pipeline_changed(&dir);

        assert!(dir.join("thumbnails/abc_small.jpg").exists());
    }

    /// An older stamp means the decode moved on.
    #[test]
    fn an_older_stamp_clears_the_cache() {
        let dir = scratch("older");
        std::fs::write(dir.join(STAMP), "0").expect("stamp");
        touch(&dir.join("thumbnails"), "abc_medium.jpg");

        clear_thumbnails_if_pipeline_changed(&dir);

        assert!(!dir.join("thumbnails/abc_medium.jpg").exists());
    }

    /// The camera's own JPEG is the same picture whatever we render, so it
    /// outlives the change that redraws ours.
    #[test]
    fn a_camera_preview_outlives_a_pipeline_change() {
        use crate::mods::thumbnail_files::{Source, ThumbnailFiles};
        let dir = scratch("camera");
        std::fs::write(dir.join(STAMP), "0").expect("stamp");
        let thumbs = dir.join("thumbnails");
        let camera = ThumbnailFiles::new(&thumbs, "abc", Source::Camera);
        let rendered = ThumbnailFiles::new(&thumbs, "def", Source::Rendered);
        for file in [
            &camera.small,
            &camera.medium,
            &rendered.small,
            &rendered.medium,
        ] {
            std::fs::write(file, b"x").expect("write");
        }

        clear_thumbnails_if_pipeline_changed(&dir);

        assert!(camera.exist());
        assert!(!rendered.small.exists() && !rendered.medium.exists());
    }

    /// Nothing but thumbnails is touched, whatever else lives in there.
    #[test]
    fn leaves_everything_else_alone() {
        let dir = scratch("bystanders");
        let thumbs = dir.join("thumbnails");
        touch(&thumbs, "abc_small.jpg");
        touch(&thumbs, "notes.txt");
        touch(&thumbs, "photo.jpg");
        std::fs::create_dir_all(thumbs.join("subdir")).expect("subdir");

        clear_thumbnails_if_pipeline_changed(&dir);

        assert!(!thumbs.join("abc_small.jpg").exists());
        assert!(thumbs.join("notes.txt").exists(), "unrelated file removed");
        assert!(
            thumbs.join("photo.jpg").exists(),
            "a real photo was removed"
        );
        assert!(thumbs.join("subdir").is_dir(), "a directory was removed");
    }

    /// A cache directory that does not exist yet is not an error, and still
    /// gets stamped so the next start is a no-op.
    #[test]
    fn a_missing_cache_is_fine() {
        let dir = std::env::temp_dir().join("argentum-cache-version-missing");
        let _ = std::fs::remove_dir_all(&dir);

        clear_thumbnails_if_pipeline_changed(&dir);

        assert_eq!(
            std::fs::read_to_string(dir.join(STAMP)).unwrap(),
            PIPELINE.to_string()
        );
    }
}
