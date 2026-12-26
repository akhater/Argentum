//! A decoded photo, and the key that names it.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use rawler::decoders::RawDecodeParams;
use rawler::rawimage::{RawImage, RawImageData};
use rawler::rawsource::RawSource;

use crate::{Error, Result, develop};

pub struct Source {
    /// Same key, same photo. Every cache key starts from it.
    pub key: u64,
    /// The decoded mosaic, shared with the pipeline rather than copied to it.
    pub raw: Arc<RawImage>,
}

impl Source {
    pub fn open(path: impl AsRef<Path>) -> Result<Source> {
        let path = path.as_ref();
        let bytes =
            std::fs::read(path).map_err(|e| Error::Decode(format!("{}: {e}", path.display())))?;
        Self::decode(&bytes)
    }

    /// Decode with rawler, keyed by the file's bytes.
    pub fn decode(bytes: &[u8]) -> Result<Source> {
        let source = RawSource::new_from_slice(bytes);
        let decoder = rawler::get_decoder(&source).map_err(|e| Error::Decode(e.to_string()))?;
        let mut raw = decoder
            .raw_image(&source, &RawDecodeParams::default(), false)
            .map_err(|e| Error::Decode(e.to_string()))?;
        // Canon sRAW: the levels the format has, as the app sets them (sraw_levels.rs), first,
        // since they decide what every sample means.
        crate::sraw_levels::fix(&mut raw, bytes);
        // Stuck bright photosites, before a gain or anything else reads them.
        crate::rm_hot_pixels::suppress(&mut raw);
        // A DNG's lens shading (phones), before anything reads a sample.
        crate::dng_gain_map::apply(&mut raw, bytes);
        let mut key = DefaultHasher::new();
        bytes.hash(&mut key);
        Ok(Self::new(key.finish(), raw))
    }

    /// A photo decoded elsewhere. `key` has to change whenever `raw` does.
    pub fn new(key: u64, raw: RawImage) -> Source {
        Source {
            key,
            raw: Arc::new(raw),
        }
    }

    /// No photo: a 2x2 mosaic, for asking a tool for the parameters of a
    /// per-pixel pass that reads no photo (`Registry::app_params`).
    pub fn blank() -> Source {
        use rawler::cfa::{CFA, PlaneColor};
        use rawler::decoders::Camera;
        use rawler::rawimage::{BlackLevel, CFAConfig, RawPhotometricInterpretation, WhiteLevel};
        let cfa = CFA::new("RGGB");
        let camera = Camera {
            cfa: cfa.clone(),
            ..Default::default()
        };
        let raw = RawImage::new_with_data(
            camera,
            RawImageData::Integer(vec![0; 4]),
            2,
            2,
            1,
            [1.0, 1.0, 1.0, f32::NAN],
            RawPhotometricInterpretation::Cfa(CFAConfig::new(&cfa, &PlaneColor::new("RGB"))),
            Some(BlackLevel::new(&[0u32], 1, 1, 1)),
            Some(WhiteLevel::new(vec![15000])),
            false,
        );
        Self::new(0, raw)
    }

    /// The developed picture's width and height in pixels, without
    /// developing it.
    pub fn size_px(&self) -> (usize, usize) {
        develop::developed_size_px(&self.raw)
    }

    /// The decoded sensor data's size in memory, in bytes.
    pub fn bytes(&self) -> usize {
        match &self.raw.data {
            RawImageData::Integer(v) => std::mem::size_of_val(v.as_slice()),
            RawImageData::Float(v) => std::mem::size_of_val(v.as_slice()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Canon sRAW the harness opens has the levels the app gives it: no black, and the
    /// white the file states, shifted up two bits (rawspeed's rule, `sraw_levels.rs`).
    /// Runs on the sRAWs among the local photos, `AG_RAWS`; none is not a failure.
    #[test]
    fn a_canon_sraw_opens_with_the_levels_the_app_gives_it() {
        let mut seen = 0;
        for path in std::env::var("AG_RAWS").unwrap_or_default().split(';') {
            if path.trim().is_empty() {
                continue;
            }
            let bytes = std::fs::read(path).unwrap();
            let source = Source::decode(&bytes).unwrap();
            let raw = &source.raw;
            if raw.cpp != 3 || !raw.clean_make.eq_ignore_ascii_case("canon") {
                continue;
            }
            seen += 1;
            assert!(
                raw.blacklevel.levels.iter().all(|l| l.as_f32() == 0.0),
                "{path}: black {:?}",
                raw.blacklevel
            );
            let white = crate::sraw_levels::specular_white(&bytes)
                .map(crate::sraw_levels::shift_up_two_bits);
            if let Some(white) = white {
                assert_eq!(raw.whitelevel.0, vec![white; 3], "{path}");
            }
        }
        eprintln!("{seen} Canon sRAW file(s) checked");
    }
}
