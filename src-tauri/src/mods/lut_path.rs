//! Which LUT paths may be opened. Ours.
//!
//! A LUT path comes from an edit, and an edit can come from anywhere: a
//! sidecar next to a shared photo, an imported preset file, a community
//! preset. Opening `\\host\share\look.cube` makes Windows connect to that
//! host (and offer the user's credentials to it), and a preview of a preset
//! in the Looks panel opens the file without a click. So a path that is not on
//! a disk of this computer is refused, in every spelling Windows reads as one:
//!
//! - `\\host\share\x`, `//host/share/x`, and mixes of the two slashes;
//! - the device forms `\\.\x` and `\\?\x` other than `\\?\C:\x`, among them
//!   `\\?\UNC\host\share\x` and `\\?\GLOBALROOT\x`;
//! - the NT form `\??\x`, including `\??\UNC\host\share\x`;
//! - `/net/<host>/...`, where macOS mounts the NFS export of `<host>` when a
//!   path under it is opened.
//!
//! The check is on the text and is the same on every OS. A path that is not
//! one of these is not vouched for: the LUT loader still refuses `..` and
//! files that are not LUTs.

use serde_json::Value;

/// Why a LUT path is refused.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Network,
    Device,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network => f.write_str("Network paths (UNC) are not allowed for LUTs"),
            Self::Device => f.write_str("Device paths are not allowed for LUTs"),
        }
    }
}

impl std::error::Error for Refused {}

/// `Ok` when `path` may be opened as a LUT file.
pub fn check(path: &str) -> Result<(), Refused> {
    // Windows reads both slashes as one.
    let path = path.replace('/', "\\");
    if path.starts_with("\\??\\") {
        return Err(Refused::Device);
    }
    if let Some(rest) = path.strip_prefix("\\\\?\\") {
        // `\\?\C:\x` is what a path looks like after `canonicalize`.
        return match rest.as_bytes() {
            [drive, b':', ..] if drive.is_ascii_alphabetic() => Ok(()),
            _ if rest
                .get(..4)
                .is_some_and(|s| s.eq_ignore_ascii_case("UNC\\")) =>
            {
                Err(Refused::Network)
            }
            _ => Err(Refused::Device),
        };
    }
    if path.starts_with("\\\\") {
        return Err(Refused::Network);
    }
    // The automounter's `/net`: a host the edit names is contacted on open.
    if path
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("\\net\\"))
    {
        return Err(Refused::Network);
    }
    Ok(())
}

/// Takes `lutPath` out of an edit (a preset's adjustments) when it names a
/// place that [`check`] refuses; the preset keeps everything else.
pub fn drop_if_refused(adjustments: &mut Value) {
    let refused = adjustments
        .get("lutPath")
        .and_then(Value::as_str)
        .is_some_and(|path| check(path).is_err());
    if refused && let Some(map) = adjustments.as_object_mut() {
        map.remove("lutPath");
        log::warn!("A preset's LUT is on a network or device path and was left out");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn local_paths_pass() {
        for path in [
            r"C:\LUTs\look.cube",
            "C:/LUTs/look.cube",
            r"\\?\C:\LUTs\look.cube",
            "/home/me/luts/look.cube",
            "/Users/me/look.cube",
            "provider-look",
            "luts/look.cube",
        ] {
            assert_eq!(check(path), Ok(()), "{path}");
        }
    }

    #[test]
    fn the_automounted_net_folder_is_refused_and_a_look_of_that_name_is_not() {
        for path in [
            "/net/host/export/look.cube",
            "/NET/host/look.cube",
            r"\net\host\look.cube",
        ] {
            assert_eq!(check(path), Err(Refused::Network), "{path}");
        }
        for path in [
            "/network/look.cube",
            "/netflix/look.cube",
            "/home/me/net/look.cube",
            "net/look.cube",
        ] {
            assert_eq!(check(path), Ok(()), "{path}");
        }
    }

    #[test]
    fn network_and_device_forms_are_refused() {
        for path in [
            r"\\host\share\look.cube",
            "//host/share/look.cube",
            r"\/host\share\look.cube",
            r"/\host/share/look.cube",
            r"\\?\UNC\host\share\look.cube",
            r"\\?\unc\host\share\look.cube",
            r"\\?/UNC/host/share/look.cube",
            r"\??\UNC\host\share\look.cube",
            r"\??\C:\look.cube",
            "/??/UNC/host/share/look.cube",
            r"\\.\pipe\x",
            r"\\?\GLOBALROOT\Device\x",
            r"\\?\Volume{1234}\look.cube",
        ] {
            assert!(check(path).is_err(), "{path}");
        }
    }

    #[test]
    fn a_refused_lut_path_is_dropped_from_a_preset_and_the_rest_kept() {
        let mut preset =
            json!({ "lutPath": r"\??\UNC\h\s\x.cube", "lutIntensity": 80, "exposure": 0.5 });
        drop_if_refused(&mut preset);
        assert_eq!(preset, json!({ "lutIntensity": 80, "exposure": 0.5 }));
    }

    #[test]
    fn a_local_lut_path_stays_in_a_preset() {
        let mut preset = json!({ "lutPath": r"C:\LUTs\look.cube" });
        let before = preset.clone();
        drop_if_refused(&mut preset);
        assert_eq!(preset, before);
    }
}
