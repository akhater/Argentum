//! A HEIC's pixels decoded by Windows Imaging Component, whose HEIF decoder
//! and HEVC decoder are Microsoft's, so Argentum ships none there.
//!
//! Both come from the Microsoft Store, as the HEIF Image Extensions and the
//! HEVC Video Extensions, and a PC may lack either: then WIC can't decode the
//! file, and the error says what to install.
//!
//! WIC's frame is converted to 8- or 16-bit RGB, the depth the header says,
//! and read as it is: in the colour space of the file, unturned; the caller
//! crops, turns and converts it.
//!
//! HDR (PQ or HLG) is decoded otherwise: WIC tone-maps and re-primaries an
//! HDR image as it decodes it, so its `nclx` is first told PQ over BT.709,
//! the image decoded to scRGB floats (linear, 1.0 at 80 nits), and each
//! sample coded back to PQ: the code values the file holds, whatever their
//! real transfer and primaries, for the caller to read (`hdr_transfer.rs`).
//! From RapidRAW `3e854111` (`src-tauri/src/decode/heic.rs`: `wic_decode`,
//! `decode_pixels`). A WIC that does not decode it to floats gives its
//! 16-bit samples, read the same way.
//!
//! Adapted from RAWmakase v0.4.12 (`704ab207`),
//! `crates/rawmakase-decode/src/raster/heic/wic.rs`: read from memory here,
//! through a WIC stream, rather than from an open file.
use super::{Header, HeicError, Pixels};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat24bppRGB, GUID_WICPixelFormat48bppRGB,
    GUID_WICPixelFormat128bppRGBAFloat, IWICImagingFactory, IWICPixelFormatInfo2,
    WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
    WICPixelFormatNumericRepresentationFloat,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::Interface;

/// What to install, said when WIC can't decode a HEIC.
const INSTALL: &str = "HEIC photos need Microsoft's HEIF Image Extensions and HEVC Video \
     Extensions, from the Microsoft Store";

/// COM on this thread for as long as it lives: initialized here unless the
/// thread already was, in another mode, which serves as well.
struct Com(bool);

impl Com {
    fn init() -> Self {
        // SAFETY: no reserved pointer; balanced by `drop` when it succeeds.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx in `init`.
            unsafe { CoUninitialize() }
        }
    }
}

/// scRGB's white, in nits: what 1.0 is in WIC's floats.
const SCRGB_WHITE_NITS: f32 = 80.0;

/// CICP primaries BT.709 (0, 1) and transfer PQ (0, 16), as an `nclx` holds
/// them.
const TOLD_PQ_BT709: [u8; 4] = [0, 1, 0, 16];

pub(super) fn pixels(header: &Header, bytes: &[u8]) -> Result<Pixels, HeicError> {
    match &header.hdr {
        Some(hdr) => {
            // RapidRAW 3e854111: src-tauri/src/decode/heic.rs (decode_pixels)
            let mut told = bytes.to_vec();
            for &at in &hdr.code_points {
                told[at..at + 4].copy_from_slice(&TOLD_PQ_BT709);
            }
            decode(header, &told, true)
        }
        None => decode(header, bytes, false),
    }
}

/// The frame of `bytes`, as the header says (`hdr`: its `nclx` told PQ).
fn decode(header: &Header, bytes: &[u8], hdr: bool) -> Result<Pixels, HeicError> {
    // Declared first, so dropped after every COM object below.
    let _com = Com::init();
    let missing = |e: windows::core::Error| {
        HeicError::NoDecoder(format!(
            "Windows could not decode this HEIC photo ({}). {INSTALL}.",
            e.message().trim_end_matches(['.', '\r', '\n'])
        ))
    };
    // SAFETY: COM is initialized on this thread; the factory is an
    // in-process server.
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .map_err(missing)?;
    // SAFETY: a live factory.
    let stream = unsafe { factory.CreateStream() }.map_err(missing)?;
    // SAFETY: `bytes` outlive the stream and every object made from it, all
    // dropped at the end of this function; WIC only reads them.
    unsafe { stream.InitializeFromMemory(bytes) }.map_err(missing)?;
    // SAFETY: a live stream over `bytes`; no vendor is preferred.
    let decoder = unsafe {
        factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
    }
    .map_err(missing)?;
    // SAFETY: frame 0 is the primary image.
    let frame = unsafe { decoder.GetFrame(0) }.map_err(missing)?;
    // RapidRAW 3e854111: src-tauri/src/decode/heic.rs (wic_decode)
    // SAFETY: a live factory and frame; the GUID outlives the call.
    let floats = hdr
        && unsafe {
            factory
                .CreateComponentInfo(&frame.GetPixelFormat().map_err(missing)?)
                .and_then(|info| info.cast::<IWICPixelFormatInfo2>())
                .and_then(|info| info.GetNumericRepresentation())
        }
        .is_ok_and(|kind| kind == WICPixelFormatNumericRepresentationFloat);
    let (format, pixel) = if floats {
        (GUID_WICPixelFormat128bppRGBAFloat, 16)
    } else if header.deep {
        (GUID_WICPixelFormat48bppRGB, 6)
    } else {
        (GUID_WICPixelFormat24bppRGB, 3)
    };
    // SAFETY: the format is a WIC pixel format GUID that outlives the call.
    let rgb_source = unsafe { WICConvertBitmapSource(&format, &frame) }.map_err(missing)?;
    let (mut width, mut height) = (0, 0);
    // SAFETY: both pointers are to live locals.
    unsafe { rgb_source.GetSize(&mut width, &mut height) }.map_err(missing)?;
    if !header.expects(width, height) {
        return Err(HeicError::Corrupt("the picture is not the size it says"));
    }
    let stride = width
        .checked_mul(pixel)
        .ok_or(HeicError::Corrupt("the picture is too large"))?;
    let mut rgb = vec![0u8; stride as usize * height as usize];
    // SAFETY: a null rectangle copies the whole image, `height` rows of
    // `stride` bytes, which `rgb` holds.
    unsafe { rgb_source.CopyPixels(std::ptr::null(), stride, &mut rgb) }.map_err(missing)?;
    if floats {
        rgb = coded_back_to_pq(&rgb, header.deep);
    }
    Ok(Pixels { width, height, rgb })
}

/// RGBA scRGB floats (little-endian) as the PQ code values they were decoded
/// from, RGB only, as [`Pixels`] holds them: 16-bit when `deep`, else 8-bit.
fn coded_back_to_pq(rgba: &[u8], deep: bool) -> Vec<u8> {
    use super::super::hdr_transfer::pq_from_nits;
    let mut out = Vec::with_capacity(rgba.len() / 16 * if deep { 6 } else { 3 });
    for pixel in rgba.as_chunks::<16>().0 {
        for sample in &pixel.as_chunks::<4>().0[..3] {
            let code = pq_from_nits(f32::from_le_bytes(*sample) * SCRGB_WHITE_NITS);
            if deep {
                out.extend(((code * 65535.0).round() as u16).to_ne_bytes());
            } else {
                out.push((code * 255.0).round() as u8);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::hdr_transfer::pq_from_nits;

    /// scRGB floats come back as the PQ codes they were decoded from, at
    /// either depth, alpha dropped.
    #[test]
    fn floats_are_coded_back_to_pq() {
        let nits = [0.0f32, 92.0, 203.0, 1000.0];
        let rgba: Vec<u8> = nits
            .iter()
            .flat_map(|n| [n / SCRGB_WHITE_NITS, n / SCRGB_WHITE_NITS, 0.0, 1.0])
            .flat_map(f32::to_le_bytes)
            .collect();
        let deep = coded_back_to_pq(&rgba, true);
        let shallow = coded_back_to_pq(&rgba, false);
        assert_eq!((deep.len(), shallow.len()), (4 * 6, 4 * 3));
        for (k, n) in nits.iter().enumerate() {
            let want = pq_from_nits(*n);
            let got = f32::from(u16::from_ne_bytes([deep[k * 6], deep[k * 6 + 1]])) / 65535.0;
            assert!((got - want).abs() < 1e-4, "{n} nits: {got} not {want}");
            assert!((f32::from(shallow[k * 3]) / 255.0 - want).abs() < 2.5e-3);
            assert_eq!(shallow[k * 3 + 2], 0, "blue");
        }
    }
}
