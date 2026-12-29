//! The render settings a cached thumbnail depends on.
//!
//! Thumbnails are cached under a hash of the photo's name, size, modification
//! time and its edit (`compute_thumbnail_cache_keys` in `file_management.rs`).
//! Two settings change how a thumbnail renders without touching any of those:
//! the tone-mapper override and "always decode RAW thumbnails". Changing either
//! kept serving the thumbnails made before.
//!
//! RapidRAW 49beb4314 adds both to the hash. Here they are added only when one
//! is not at its default, so a library that never changed them keeps its cache
//! (no thumbnail regenerates for it), and switching a setting back returns to
//! the thumbnails made with it off, but for a photo whose edit was saved since
//! (`thumbnail_upkeep::drop_older_states`).

use crate::app_settings::AppSettings;
use crate::image_processing::resolve_tonemapper_override;

/// Bytes for the thumbnail cache key of `photo` (a file, or a virtual copy's
/// path); empty with both settings at their defaults. Whether it is a RAW is
/// the file's, as the render decides it: a virtual copy's path ends in its id,
/// not the file's extension.
// RapidRAW 49beb4314: src-tauri/src/file_management.rs `compute_thumbnail_cache_keys` (render_key)
pub fn thumbnail_render_key(settings: &AppSettings, photo: &str) -> String {
    let (source, _) = crate::file_management::split_virtual_path(photo);
    let is_raw = crate::formats::is_raw_file(source);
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

    const RAW: &str = "/photos/IMG_1.CR2";
    const JPEG: &str = "/photos/IMG_1.JPG";

    /// A virtual copy of a RAW is a RAW: its key moves with the RAW settings
    /// as the photo's does, and a JPEG's copy does not. Its path ends in the
    /// copy's id, which an extension check alone reads as no RAW.
    #[test]
    fn a_virtual_copy_keys_as_its_photo() {
        let copy = |photo: &str| format!("{photo}{}a1b2c3", crate::file_management::VIRTUAL_COPY);
        assert!(!crate::formats::is_raw_file(copy(RAW)), "the trap");
        let always = AppSettings {
            always_decode_raw_thumbnails: Some(true),
            ..AppSettings::default()
        };
        assert_ne!(thumbnail_render_key(&always, &copy(RAW)), "");
        assert_eq!(
            thumbnail_render_key(&always, &copy(RAW)),
            thumbnail_render_key(&always, RAW)
        );
        assert_eq!(thumbnail_render_key(&always, &copy(JPEG)), "");
        let agx = AppSettings {
            tonemapper_override_enabled: Some(true),
            default_raw_tonemapper: Some("agx".into()),
            ..AppSettings::default()
        };
        assert_eq!(
            thumbnail_render_key(&agx, &copy(RAW)),
            thumbnail_render_key(&agx, RAW)
        );
        assert_eq!(
            thumbnail_render_key(&agx, &copy(JPEG)),
            thumbnail_render_key(&agx, JPEG)
        );
    }

    #[test]
    fn defaults_leave_the_key_as_it_was() {
        let settings = AppSettings::default();
        assert_eq!(thumbnail_render_key(&settings, RAW), "");
        assert_eq!(thumbnail_render_key(&settings, JPEG), "");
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
        assert_ne!(thumbnail_render_key(&agx, RAW), "");
        assert_ne!(
            thumbnail_render_key(&agx, RAW),
            thumbnail_render_key(&basic, RAW)
        );
    }

    #[test]
    fn always_decoding_raws_changes_only_raw_keys() {
        let settings = AppSettings {
            always_decode_raw_thumbnails: Some(true),
            ..AppSettings::default()
        };
        assert_ne!(thumbnail_render_key(&settings, RAW), "");
        assert_eq!(thumbnail_render_key(&settings, JPEG), "");
    }
}
