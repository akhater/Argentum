//! Shutter speeds EXIF stores in APEX units. Ours.
//!
//! `ExposureTime` holds seconds; `ShutterSpeedValue` holds Tv = -log2(t), so
//! 1/250 s is stored as about 7.97 and 2 s as -1. A photo without
//! `ExposureTime` used to have its Tv read as seconds: 1/250 s became 8 s, and
//! anything over a second went negative, which panicked the HDR merge. The
//! merge weighs its frames by these times.

use std::collections::HashMap;

// RapidRAW 8e84c0aa3: src-tauri/src/metadata/exif_processing.rs `apex_seconds`
/// The exposure time an APEX shutter speed value stands for, in seconds.
pub fn apex_seconds(shutter_speed_value: f32) -> f32 {
    2f32.powf(-shutter_speed_value)
}

// RapidRAW 8e84c0aa3: src-tauri/src/metadata/exif_processing.rs `exposure_time_in`
/// The exposure time in an EXIF list: `ExposureTime` ("1/250 s", "2 s"), or
/// else `ShutterSpeedValue` as APEX.
pub fn exposure_time_in(map: &HashMap<String, String>) -> Option<f32> {
    let Some(text) = map.get("ExposureTime") else {
        return map
            .get("ShutterSpeedValue")?
            .trim_end_matches("EV")
            .trim()
            .parse::<f32>()
            .ok()
            .map(apex_seconds);
    };
    let cleaned = text.replace(" s", "");
    match cleaned.split_once('/') {
        Some((num, den)) => {
            let (num, den) = (num.parse::<f32>().ok()?, den.parse::<f32>().ok()?);
            (den != 0.0).then(|| num / den)
        }
        None => cleaned.parse::<f32>().ok(),
    }
}

/// An exposure time `seconds` as a duration, or None when it is not one (not
/// a number, negative, too long): `Duration::from_secs_f32` panics on those.
pub fn exposure_duration(seconds: f32) -> Option<std::time::Duration> {
    std::time::Duration::try_from_secs_f32(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exif_processing::read_exposure_time_secs;
    use exif::experimental::Writer;
    use exif::{Field, In, SRational, Tag, Value};
    use std::io::Cursor;

    fn close(seconds: Option<f32>, expected: f32) -> bool {
        seconds.is_some_and(|s| (s - expected).abs() <= expected * 0.01)
    }

    fn list(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_list_with_only_a_shutter_speed_value_reads_it_as_apex() {
        let fast = exposure_time_in(&list(&[("ShutterSpeedValue", "7.97")]));
        assert!(close(fast, 1.0 / 250.0), "{fast:?}");
        let slow = exposure_time_in(&list(&[("ShutterSpeedValue", "-1")]));
        assert!(close(slow, 2.0), "{slow:?}");
    }

    #[test]
    fn exposure_time_comes_first_and_reads_as_seconds() {
        let both = list(&[("ExposureTime", "1/125 s"), ("ShutterSpeedValue", "7.97")]);
        assert!(close(exposure_time_in(&both), 1.0 / 125.0));
        assert!(close(
            exposure_time_in(&list(&[("ExposureTime", "2 s")])),
            2.0
        ));
        assert_eq!(exposure_time_in(&list(&[("ExposureTime", "1/0 s")])), None);
    }

    /// A TIFF whose only shutter field is a signed APEX ShutterSpeedValue.
    fn tiff_with_shutter_speed(num: i32, denom: i32) -> Vec<u8> {
        let field = Field {
            tag: Tag::ShutterSpeedValue,
            ifd_num: In::PRIMARY,
            value: Value::SRational(vec![SRational { num, denom }]),
        };
        let mut writer = Writer::new();
        writer.push_field(&field);
        let mut bytes = Cursor::new(Vec::new());
        writer.write(&mut bytes, true).expect("a TIFF");
        bytes.into_inner()
    }

    #[test]
    fn a_file_with_only_a_shutter_speed_value_gives_its_seconds() {
        let fast = read_exposure_time_secs("photo.tif", &tiff_with_shutter_speed(797, 100));
        assert!(close(fast, 1.0 / 250.0), "{fast:?}");
        let slow = read_exposure_time_secs("photo.tif", &tiff_with_shutter_speed(-1, 1));
        assert!(close(slow, 2.0), "{slow:?}");
    }

    #[test]
    fn a_time_that_is_no_duration_is_none_not_a_panic() {
        assert_eq!(exposure_duration(-1.0), None);
        assert_eq!(exposure_duration(f32::NAN), None);
        assert_eq!(
            exposure_duration(0.5),
            Some(std::time::Duration::from_millis(500))
        );
    }
}
