//! `RawImage::apply_scaling` of our fork at 4412445: the samples to floats, the black level taken
//! off and the white level made 1.0, a Bayer sample below black left negative.

use rawler::formats::tiff::Rational;
use rawler::rawimage::{BlackLevel, RawImage, RawImageData, RawPhotometricInterpretation};

use super::raw::{correct_blacklevel_cfa, correct_blacklevel_pattern};

/// The black level of a mosaic as the four levels of its 2 x 2 block, or its one level four times.
pub fn black_as_bayer_array(black: &BlackLevel) -> [f32; 4] {
    if black.levels.len() == 4 {
        [
            black.levels[0].as_f32(),
            black.levels[1].as_f32(),
            black.levels[2].as_f32(),
            black.levels[3].as_f32(),
        ]
    } else {
        [black.levels[0].as_f32(); 4]
    }
}

/// The samples of `data` as floats, unscaled; a float image is moved, not copied.
pub fn into_f32(data: RawImageData) -> Vec<f32> {
    match data {
        RawImageData::Integer(samples) => samples.iter().map(|&v| v as f32).collect(),
        RawImageData::Float(samples) => samples,
    }
}

/// Our fork's `RawImage::apply_scaling`.
pub fn apply_scaling(raw: &mut RawImage) -> Result<(), String> {
    // The samples are taken out of the image and put back, so a float image is
    // scaled where it is and not copied first.
    let mut pixels = into_f32(std::mem::replace(
        &mut raw.data,
        RawImageData::Float(Vec::new()),
    ));
    let scaled = match &raw.photometric {
        RawPhotometricInterpretation::BlackIsZero => {
            Err("monochrome BlackIsZero data is not scaled".to_string())
        }
        RawPhotometricInterpretation::Cfa(config) => {
            correct_blacklevel_cfa(
                &mut pixels,
                raw.width,
                raw.height,
                &black_as_bayer_array(&raw.blacklevel),
                &raw.whitelevel.as_bayer_array(),
                !config.cfa.is_rgb() || super::raw::is_xtrans(&config.cfa),
            );
            Ok(())
        }
        RawPhotometricInterpretation::LinearRaw => correct_blacklevel_pattern(
            &mut pixels,
            raw.width,
            raw.cpp,
            &raw.blacklevel,
            &raw.whitelevel,
        ),
    };
    raw.data = RawImageData::Float(pixels);
    scaled?;
    raw.blacklevel
        .levels
        .iter_mut()
        .for_each(|x| *x = Rational::new(0, 1));
    raw.whitelevel.0.iter_mut().for_each(|x| *x = 1);
    Ok(())
}
