//! How big a non-RAW image may be before we refuse to decode it.
//!
//! Decoders size their buffers from the header, before any pixel is read, so a
//! small file that declares enormous dimensions would ask for tens of gigabytes
//! and abort the process. Every place that decodes a photo the user did not
//! make themselves goes through here: `image_loader::load_image_with_orientation`.
//!
//! The budget is 400 megapixels: above the largest cameras (a 150 MP medium
//! format body, 400 MP multi-shot files) and the 150 MP HEIC cap in
//! `mods/heic.rs`, and large enough for stitched panoramas, while the
//! allocation it implies stays within what a machine that can edit such a file
//! has. A file over it fails with an ordinary error, shown as "cannot open".

use image::Limits;

/// The most pixels (width x height) we decode. Defined once, here.
pub const MAX_DECODE_PIXELS: u64 = 400_000_000;

/// Bytes per pixel of the widest integer format the decoders produce
/// (16-bit RGBA); the allocation budget is the pixel budget times this.
const MAX_BYTES_PER_PIXEL: u64 = 8;

/// The most bytes a decode, or a set of decoded layers held together, may take.
pub const MAX_ALLOC_BYTES: u64 = MAX_DECODE_PIXELS * MAX_BYTES_PER_PIXEL;

/// The limits to give every `image` reader. Width and height are left open
/// (a 100000 x 4000 panorama is within budget); `check_pixels` bounds their
/// product, and `max_alloc` bounds what a decoder may reserve.
pub fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC_BYTES);
    limits
}

/// `Ok` when a decoder's output buffer (`total_bytes`) is within the allocation
/// budget. `ImageReader::into_decoder` does not apply `max_alloc` to it (only
/// `decode` does), and a float image takes twice the bytes a pixel of the
/// integer formats does.
pub fn check_bytes(width: u32, height: u32, total_bytes: u64) -> Result<(), String> {
    if total_bytes <= MAX_ALLOC_BYTES {
        return Ok(());
    }
    Err(format!(
        "Image is too large to open ({width}x{height} needs {} MB; the limit is {} MB).",
        total_bytes / 1_000_000,
        MAX_ALLOC_BYTES / 1_000_000
    ))
}

/// `Ok` when a `width` x `height` image is within the pixel budget.
pub fn check_pixels(width: u32, height: u32) -> Result<(), String> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels <= MAX_DECODE_PIXELS {
        return Ok(());
    }
    Err(format!(
        "Image is too large to open ({width}x{height}, {} megapixels; the limit is {}).",
        pixels / 1_000_000,
        MAX_DECODE_PIXELS / 1_000_000
    ))
}

/// What a render of `width` x `height` (a Core Image extent, which is a
/// float) needs for an RGBA f32 buffer: `(width, height, row bytes, f32s)`.
/// An extent that is not finite, is empty, is over the pixel budget, or whose
/// size does not fit in memory arithmetic is an error and not a wrapped,
/// smaller buffer that the renderer would write past.
#[cfg(any(target_os = "macos", test))]
pub fn rgba_f32_buffer(width: f64, height: f64) -> Result<(usize, usize, usize, usize), String> {
    if !width.is_finite() || !height.is_finite() {
        return Err("The render has no finite size".to_string());
    }
    let (width, height) = (width.round(), height.round());
    if width < 1.0 || height < 1.0 {
        return Err("The render has an empty extent".to_string());
    }
    let limit = f64::from(u32::MAX);
    if width > limit || height > limit {
        return Err(format!("The render is too large ({width}x{height})"));
    }
    let (width, height) = (width as u32, height as u32);
    check_pixels(width, height)?;
    let too_large = || format!("The render is too large ({width}x{height})");
    let (w, h) = (width as usize, height as usize);
    let row_bytes = w
        .checked_mul(4 * std::mem::size_of::<f32>())
        .ok_or_else(too_large)?;
    let len = w
        .checked_mul(h)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(too_large)?;
    Ok((w, h, row_bytes, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_at_the_budget_is_accepted() {
        assert!(check_pixels(20_000, 20_000).is_ok());
        assert!(check_pixels(100_000, 4_000).is_ok());
        assert!(check_pixels(65_535, 6_103).is_ok());
    }

    #[test]
    fn an_image_over_the_budget_is_refused() {
        assert!(check_pixels(20_001, 20_000).is_err());
        assert!(check_pixels(60_000, 60_000).is_err());
        assert!(check_pixels(u32::MAX, u32::MAX).is_err());
    }

    #[test]
    fn a_decoder_output_over_the_allocation_budget_is_refused() {
        assert!(check_bytes(20_000, 20_000, 20_000 * 20_000 * 8).is_ok());
        assert!(check_bytes(20_000, 10_000, 20_000 * 10_000 * 16).is_ok());
        assert!(check_bytes(20_000, 20_000, 20_000 * 20_000 * 16).is_err());
        assert!(check_bytes(1, 1, u64::MAX).is_err());
    }

    #[test]
    fn the_allocation_limit_follows_the_budget() {
        assert_eq!(limits().max_alloc, Some(3_200_000_000));
    }

    #[test]
    fn a_render_buffer_is_sized_with_checked_arithmetic() {
        assert_eq!(
            rgba_f32_buffer(6000.4, 4000.0),
            Ok((6000, 4000, 96_000, 96_000_000))
        );
        for (w, h) in [
            (f64::INFINITY, 10.0),
            (10.0, f64::NAN),
            (0.0, 10.0),
            (-5.0, 10.0),
            (3e9, 3e9),
            (1e300, 1.0),
            (u32::MAX as f64, 2.0),
            (20_001.0, 20_000.0),
        ] {
            assert!(rgba_f32_buffer(w, h).is_err(), "{w}x{h}");
        }
    }
}
