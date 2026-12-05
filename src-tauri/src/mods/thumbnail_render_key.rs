//! The render settings a cached thumbnail depends on.
//!
//! Thumbnails are cached under a hash of the photo's path, its modification
//! time and its edit (`compute_thumbnail_cache_hash` in `file_management.rs`).
//! Two settings change how a thumbnail renders without touching any of those:
//! the tone-mapper override and "always decode RAW thumbnails". Changing either
//! kept serving the thumbnails made before.
//!
//! RapidRAW 49beb4314 adds both to the hash. Here they are added only when one
//! is not at its default, so a library that never changed them keeps its cache
//! (no thumbnail regenerates for it), and switching a setting back returns to
//! the thumbnails made with it off.

use crate::app_settings::AppSettings;
use crate::image_processing::resolve_tonemapper_override;

/// Bytes for the thumbnail cache key; empty with both settings at their defaults.
// RapidRAW 49beb4314: src-tauri/src/file_management.rs `compute_thumbnail_cache_hash` (render_key)
pub fn thumbnail_render_key(settings: &AppSettings, is_raw: bool) -> String {
    let tonemapper = resolve_tonemapper_override(settings, is_raw);
    let always_decode = is_raw && settings.always_decode_raw_thumbnails.unwrap_or(false);
    if tonemapper.is_none() && !always_decode {
        return String::new();
    }
    format!("render:{tonemapper:?}:{always_decode}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_leave_the_key_as_it_was() {
        let settings = AppSettings::default();
        assert_eq!(thumbnail_render_key(&settings, true), "");
        assert_eq!(thumbnail_render_key(&settings, false), "");
    }

    #[test]
    fn each_tone_mapper_override_has_its_own_key() {
        let agx = AppSettings {
            tonemapper_override_enabled: Some(true),
            default_raw_tonemapper: Some("agx".into()),
            ..AppSettings::default()
        };
        let basic = AppSettings {
            default_raw_tonemapper: Some("basic".into()),
            ..agx.clone()
        };
        assert_ne!(thumbnail_render_key(&agx, true), "");
        assert_ne!(
            thumbnail_render_key(&agx, true),
            thumbnail_render_key(&basic, true)
        );
    }

    #[test]
    fn always_decoding_raws_changes_only_raw_keys() {
        let settings = AppSettings {
            always_decode_raw_thumbnails: Some(true),
            ..AppSettings::default()
        };
        assert_ne!(thumbnail_render_key(&settings, true), "");
        assert_eq!(thumbnail_render_key(&settings, false), "");
    }
}
