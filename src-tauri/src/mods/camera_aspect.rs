//! The aspect ratio chosen on the camera (1:1, 4:3, 16:9 in its menu), read
//! from the RAW. darktable's reader.
//!
//! A camera set to another aspect ratio still records its whole sensor in the
//! RAW, and notes the chosen shape in its maker note; its own JPEG is cropped
//! to it. darktable 5.8.0 reads that note and opens the photo cropped to the
//! shape, the whole image still there to reframe in (`src/common/exif.cc`
//! `_camera_aspect_canon` and `src/iop/crop.c` `reload_defaults` @
//! 04fa46790eb2, GPL-3.0). This is its reader; the crop itself is made where a
//! photo with no saved edit opens (`src/argentum/cameraAspect.ts`).
//!
//! Only the ratio is kept, as in darktable: the box the camera records is
//! centred on the camera's own output area, which is not quite the developed
//! image.
//!
//! WHAT CHANGED IN THE COPY
//!
//! - Canon only. darktable also reads Olympus (ImageProcessing 0x1112).
//! - Code 12 is not read as 1.85:1. ExifTool names 12 and 13 the APS-H and
//!   APS-C crop modes (`lib/Image/ExifTool/Canon.pm` `AspectInfo`, 13.71),
//!   which is how `canon_crop_mode` reads them, and both are 3:2.

/// Width to height, in the sensor's own orientation.
pub type Aspect = [u32; 2];

/// The aspect ratio a RAW's camera was set to, when it is not the sensor's own.
pub fn read(file_bytes: &[u8]) -> Option<Aspect> {
    canon(&super::canon_crop_mode::aspect_info(file_bytes)?)
}

// darktable 04fa46790eb2: src/common/exif.cc (_camera_aspect_canon)
/// The ratio Canon's AspectInfo names: (ratio code, width, height, left, top).
fn canon(info: &[u32]) -> Option<Aspect> {
    let &[code, _, _, left, top] = info else {
        return None;
    };
    // a box sitting at the origin covers the full frame, nothing was cropped
    if left == 0 && top == 0 {
        return None;
    }
    match code {
        1 => Some([1, 1]),
        2 => Some([4, 3]),
        7 => Some([16, 9]),
        // 0 is native, the rest is unknown
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The codes darktable reads (`_camera_aspect_canon` @ 04fa46790eb2),
    /// named the same by ExifTool 13.71 (`Canon.pm` `AspectInfo`: 1 = 1:1,
    /// 2 = 4:3, 7 = 16:9). The boxes are those shapes centred in an EOS R6's
    /// 5472 x 3648 image.
    #[test]
    fn each_code_names_its_ratio() {
        assert_eq!(canon(&[1, 3648, 3648, 912, 0]), Some([1, 1]));
        assert_eq!(canon(&[2, 4864, 3648, 304, 0]), Some([4, 3]));
        assert_eq!(canon(&[7, 5472, 3072, 0, 288]), Some([16, 9]));
    }

    /// ExifTool's 0 (3:2), and a box at the origin whatever its code.
    #[test]
    fn the_sensor_s_own_shape_is_no_ratio() {
        assert_eq!(canon(&[0, 5472, 3648, 0, 0]), None);
        assert_eq!(canon(&[0, 0, 0, 0, 0]), None);
        assert_eq!(canon(&[7, 5472, 3648, 0, 0]), None);
    }

    /// ExifTool's other codes: 8 (4:5) and 258 (4:3 crop), which darktable
    /// does not read, and the 3:2 crop modes 12 (APS-H) and 13 (APS-C).
    #[test]
    fn a_code_darktable_does_not_read_is_no_ratio() {
        for code in [8, 12, 13, 258, 99] {
            assert_eq!(canon(&[code, 3424, 2280, 1024, 684]), None, "{code}");
        }
    }

    /// AspectInfo is five values, as darktable requires.
    #[test]
    fn another_count_is_not_aspect_info() {
        assert_eq!(canon(&[]), None);
        assert_eq!(canon(&[1, 3648, 3648, 912]), None);
        assert_eq!(canon(&[1, 3648, 3648, 912, 0, 0]), None);
    }

    #[test]
    fn bytes_that_are_no_canon_file_give_none() {
        assert_eq!(read(&[]), None);
        assert_eq!(read(b"II*\0 not a raw file at all"), None);
    }

    /// The photos named in AG_RAWS, shot at their sensor's own shape: none
    /// records a ratio, so each opens as it always did.
    ///
    /// ```text
    /// AG_RAWS=...;... cargo test --lib camera_aspect::tests::named_raws_record_no_ratio -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "reads AG_RAWS"]
    fn named_raws_record_no_ratio() {
        let raws = std::env::var("AG_RAWS").expect("AG_RAWS");
        for photo in raws.split(';').filter(|p| !p.is_empty()) {
            let bytes = std::fs::read(photo).expect("a photo");
            let name = photo.rsplit(['/', '\\']).next().unwrap_or(photo);
            let info = crate::mods::canon_crop_mode::aspect_info(&bytes);
            println!("{name}: AspectInfo {info:?}, ratio {:?}", read(&bytes));
            assert_eq!(read(&bytes), None, "{name}");
        }
    }
}
