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
        use rawler::decoders::{Camera, Orientation};
        use rawler::rawimage::{BlackLevel, CFAConfig, RawPhotometricInterpretation, WhiteLevel};
        let cfa = CFA::new("RGGB");
        let camera = Camera {
            cfa: cfa.clone(),
            ..Default::default()
        };
        let raw = RawImage {
            camera,
            make: String::new(),
            model: String::new(),
            clean_make: String::new(),
            clean_model: String::new(),
            width: 2,
            height: 2,
            cpp: 1,
            bps: 14,
            wb_coeffs: [1.0, 1.0, 1.0, f32::NAN],
            whitelevel: WhiteLevel::new(vec![15000]),
            blacklevel: BlackLevel::new(&[0u32], 1, 1, 1),
            xyz_to_cam: [[0.0; 3]; 4],
            photometric: RawPhotometricInterpretation::Cfa(CFAConfig::new(
                &cfa,
                &PlaneColor::new("RGB"),
            )),
            active_area: None,
            crop_area: None,
            blackareas: Vec::new(),
            orientation: Orientation::Normal,
            data: RawImageData::Integer(vec![0; 4]),
            color_matrix: Default::default(),
            dng_tags: Default::default(),
        };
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
