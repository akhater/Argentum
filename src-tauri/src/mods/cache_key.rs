//! Cache keys of ours, and regression tests for the inherited ones. Ours.
//!
//! The inherited functions under test are in `cache_utils.rs` and are `pub`,
//! so the tests live here, apart from that file.
//!
//! THE PHOTO'S RULE IS IN EVERY STAGE KEY
//!
//! A photo's decode rule (`highlight_rule.rs`) changes how its stages render
//! (the decode, the lens warp) and can change mid-session while the edit and
//! the geometry stay the same: a sidecar written back to nothing starts again
//! as new. A stage cache keyed by the edit alone would then serve the picture
//! made under the old rule. So every stage key carries the rule: the ones
//! below.
//!
//! THE BUG THESE GUARD
//!
//! `calculate_transform_hash` identified an AI patch by the *length* of its
//! base64 rather than its contents:
//!
//! ```text
//! let data_len = patch.get("patchDataBase64")...len();
//! data_len.hash(&mut hasher);
//! ```
//!
//! Two different patches of the same base64 length therefore hashed the same,
//! and the cache served whichever arrived first — the wrong picture, with no
//! error anywhere. Base64 of a fixed-size region is very often the same length,
//! so this is not a remote possibility.
//!
//! Reported upstream as part of RapidRAW PR #1307; fixed here on 2026-09-13
//! rather than waiting, because it produces visibly wrong output.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::mods::highlight_rule::Rule;

/// Key of the Crop view's uncropped base (`geometry_cache`): the visual hash,
/// the photo's rule, and the preview size it was scaled to, so a changed
/// editor preview resolution is not served the base made at the old size.
// RapidRAW 346a49eab: src-tauri/src/lib.rs `generate_uncropped_preview` (target_dim in the key)
pub fn uncropped_base_key(visual_hash: u64, rule: Rule, target_dim: u32) -> u64 {
    let mut hasher = DefaultHasher::new();
    visual_hash.hash(&mut hasher);
    rule.hash(&mut hasher);
    target_dim.hash(&mut hasher);
    hasher.finish()
}

/// Key of the full-size warped photo (`full_warped_cache`, and
/// `patched_warped_cache` for the one with its patches): the photo, its rule,
/// and its geometry (`calculate_geometry_hash`).
pub fn warped_key(path: &str, rule: Rule, geometry_hash: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    rule.hash(&mut hasher);
    geometry_hash.hash(&mut hasher);
    hasher.finish()
}

/// Key of the transformed editor preview (`full_transformed_cache`): the
/// photo, its rule, the edit's transform (`calculate_transform_hash`) and the
/// preview size.
pub fn transformed_key(path: &str, rule: Rule, transform_hash: u64, preview_dim: u32) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    rule.hash(&mut hasher);
    transform_hash.hash(&mut hasher);
    preview_dim.hash(&mut hasher);
    hasher.finish()
}

/// The editor preview's transform hash (`CachedPreview::transform_hash`,
/// which also keys the GPU's base texture and the full picture sharpening
/// measures on): the edit's transform (`calculate_transform_hash`) and the
/// rule of `photo`.
pub fn preview_transform_hash(photo: &str, adjustments: &serde_json::Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    crate::cache_utils::calculate_transform_hash(adjustments).hash(&mut hasher);
    crate::mods::highlight_rule::rule_for(Some(photo)).hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache_utils::calculate_transform_hash;
    use serde_json::json;

    /// Two patches, same base64 length, different contents.
    #[test]
    fn patches_of_equal_length_do_not_share_a_hash() {
        let a = json!({ "aiPatches": [{ "id": "p1", "visible": true, "patchDataBase64": "AAAABBBB" }] });
        let b = json!({ "aiPatches": [{ "id": "p1", "visible": true, "patchDataBase64": "CCCCDDDD" }] });

        assert_eq!(
            a["aiPatches"][0]["patchDataBase64"].as_str().unwrap().len(),
            b["aiPatches"][0]["patchDataBase64"].as_str().unwrap().len(),
            "the test is meaningless unless the two are the same length",
        );
        assert_ne!(
            calculate_transform_hash(&a),
            calculate_transform_hash(&b),
            "two different patches of equal length must not share a cache key",
        );
    }

    /// The same, for the colour and mask halves of an unpacked patch.
    #[test]
    fn patch_colour_and_mask_are_hashed_by_content() {
        let base = |color: &str, mask: &str| {
            json!({ "aiPatches": [{
                "id": "p1",
                "visible": true,
                "patchData": { "color": color, "mask": mask },
            }] })
        };

        assert_ne!(
            calculate_transform_hash(&base("AAAA", "MMMM")),
            calculate_transform_hash(&base("BBBB", "MMMM")),
            "a different colour of the same length must change the key",
        );
        assert_ne!(
            calculate_transform_hash(&base("AAAA", "MMMM")),
            calculate_transform_hash(&base("AAAA", "NNNN")),
            "a different mask of the same length must change the key",
        );
    }

    /// And the obvious half: identical input still hashes identically, or the
    /// cache would never hit at all.
    #[test]
    fn identical_patches_still_share_a_hash() {
        let p = json!({ "aiPatches": [{ "id": "p1", "visible": true, "patchDataBase64": "AAAABBBB" }] });
        assert_eq!(
            calculate_transform_hash(&p),
            calculate_transform_hash(&p.clone())
        );
    }

    // RapidRAW 346a49eab: the Crop view's base is kept per preview size.
    #[test]
    fn uncropped_base_differs_by_preview_size() {
        use crate::cache_utils::calculate_visual_hash;
        let visual = calculate_visual_hash("/photos/a.raf", &json!({ "exposure": 0.5 }));
        assert_ne!(
            uncropped_base_key(visual, Rule::LATEST, 1920),
            uncropped_base_key(visual, Rule::LATEST, 3840)
        );
        assert_eq!(
            uncropped_base_key(visual, Rule::LATEST, 1920),
            uncropped_base_key(visual, Rule::LATEST, 1920)
        );
    }

    /// A photo whose rule changes mid-session with the same edit and geometry
    /// (its sidecar written back to nothing, then saved again) gets new keys
    /// for its warped photo, its Crop view base and its preview.
    #[test]
    fn every_stage_key_moves_with_the_photo_s_rule() {
        let before = Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone;
        assert_ne!(
            warped_key("/photos/a.raf", before, 7),
            warped_key("/photos/a.raf", Rule::LATEST, 7)
        );
        assert_ne!(
            uncropped_base_key(7, before, 1920),
            uncropped_base_key(7, Rule::LATEST, 1920)
        );

        let dir = std::env::temp_dir().join("argentum-cache-key-rule");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("IMG_1.CR3");
        let path = photo.to_string_lossy().to_string();
        let edit = json!({ "rotation": 1.5 });
        let new = preview_transform_hash(&path, &edit);
        std::fs::write(
            crate::file_management::sidecar_for(&photo, None),
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone"}"#,
        )
        .unwrap();
        assert_ne!(preview_transform_hash(&path, &edit), new);
        assert_eq!(
            preview_transform_hash(&path, &edit),
            preview_transform_hash(&path, &edit.clone()),
            "the same photo, rule and edit share it"
        );
    }

    /// The two keys `lib.rs` built by hand for the editor preview: the same
    /// values hashed in the same order, written out here as they stood there.
    #[test]
    fn preview_keys_are_the_ones_lib_rs_built_by_hand() {
        // `LoadedImage::path` is a `String`.
        let path = String::from("/photos/a.raf");
        for rule in [
            Rule::LATEST,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone,
        ] {
            for (hash, preview_dim) in [(0_u64, 1920_u32), (u64::MAX, 3840)] {
                let mut hasher = DefaultHasher::new();
                path.hash(&mut hasher);
                rule.hash(&mut hasher);
                hash.hash(&mut hasher);
                preview_dim.hash(&mut hasher);
                assert_eq!(
                    transformed_key(&path, rule, hash, preview_dim),
                    hasher.finish()
                );

                let mut hasher = DefaultHasher::new();
                path.hash(&mut hasher);
                rule.hash(&mut hasher);
                hash.hash(&mut hasher);
                assert_eq!(warped_key(&path, rule, hash), hasher.finish());
            }
        }
    }
}
