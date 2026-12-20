//! The develop of rawler's fork at 4412445 ("RawDevelop"), as the app and the engine have used it, kept on
//! our side so rawler itself can follow dnglab without our patches: the black-level scaling, the
//! PPG, superpixel, bilinear and X-Trans demosaics, the camera matrix and the crops, bit for bit.
//!
//! FROM RAPIDRAW-DNGLAB (rawler 0.7.1, LGPL-2.1, Copyright Daniel Vogelbacher and the dnglab
//! contributors, with RapidRAW's changes), copied from our fork's commit 4412445 (`rawler/src/imgop/develop.rs`,
//! `raw.rs`, `sensor/`, `pixarray.rs`), with our fork's patches in them (noise below black clipped after
//! the demosaic, `keep_colour_below_black`, `keep_negative_colour`, `before_white_balance`, the develop by value).
//! dnglab rewrote its develop (`imgop/render`), so these are no longer rawler's to carry.

// Copied code, kept as it was so the pixels stay bit for bit: style lints are not applied to it.
#![allow(
    clippy::chunks_exact_to_as_chunks,
    clippy::needless_range_loop,
    clippy::needless_borrow,
    clippy::collapsible_if
)]

pub mod bayer;
pub mod develop;
pub mod pixarray;
pub mod raw;
pub mod scaling;
pub mod xtrans;

pub use develop::{
    BeforeWhiteBalance, DemosaicAlgorithm, Intermediate, ProcessingStep, RawDevelop,
};

use rawler::imgop::xyz::Illuminant;
use rawler::rawimage::RawImage;

/// The camera's colour matrix (XYZ to camera) for `illuminant`, if it has one. Where our fork's RawImage
/// had a `color_matrix` map by illuminant, dnglab's keeps camera profiles with slots.
pub fn color_matrix_for(raw: &RawImage, illuminant: Illuminant) -> Option<&Vec<f32>> {
    let profile = raw.as_shot_camera_profile()?;
    profile.color_matrix[profile.slot_of(illuminant)?].as_ref()
}

/// The matrix rawler develops with: D65 when the camera has one, else the first it has.
pub fn color_matrix_of(raw: &RawImage) -> Option<(Illuminant, &Vec<f32>)> {
    raw.best_color_matrix()
}
