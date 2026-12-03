//! An HDR photo's light, made SDR: PQ and HLG code values to linear light,
//! and the light above white rolled off into it.
//!
//! A HEIF from a phone or camera set to HDR (PQ, as an iPhone video still or
//! a Sony HIF in HDR10; HLG, as a Sony or Panasonic HIF in HLG) codes light
//! up to 1,000 nits or more, against SDR white's 203 (ITU-R BT.2408). Shown
//! by an SDR editor, everything above white has to fit under it: here the
//! brightest channel above 80% of white bends smoothly toward white, reaching
//! it at the photo's peak, and hue is kept (all three channels scale alike).
//! Below 80% of white nothing moves.
//!
//! From RapidRAW `3e854111` (`src-tauri/src/decode/hdr_source.rs`:
//! `HdrTransfer`, `hlg_to_relative`, `pq_to_relative`, `pq_from_nits`,
//! `sdr_rolloff`; `src-tauri/src/render/hdr.rs`: `REFERENCE_WHITE_NITS`,
//! `SDR_ROLLOFF_KNEE`). Not taken: their HDR display path (Argentum's
//! preview is SDR), JXL and AVIF sources, and gain maps.

/// SDR white, in nits (ITU-R BT.2408): what 1.0 is in this module's light.
pub const REFERENCE_WHITE_NITS: f32 = 203.0;

/// Where the roll-off starts, as a fraction of white.
const SDR_ROLLOFF_KNEE: f32 = 0.8;

/// PQ codes up to this many nits.
const PQ_PEAK_NITS: f32 = 10000.0;

/// A PQ photo's peak when it does not say: an HDR10 grade's usual 1,000 nits.
const PQ_UNKNOWN_PEAK_NITS: f32 = 1000.0;

/// HLG's nominal peak, and the system gamma that goes with it (BT.2100).
const HLG_PEAK_NITS: f32 = 1000.0;
const HLG_SYSTEM_GAMMA: f32 = 1.2;

/// The HDR transfers, by their CICP code: 16 is PQ (SMPTE ST 2084), 18 HLG.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HdrTransfer {
    Pq,
    Hlg,
}

impl HdrTransfer {
    /// The transfer CICP `code` names, if it is an HDR one.
    pub fn from_cicp(code: u16) -> Option<Self> {
        match code {
            16 => Some(Self::Pq),
            18 => Some(Self::Hlg),
            _ => None,
        }
    }

    /// The brightest light a photo in this transfer holds, relative to white,
    /// when it does not say.
    pub fn default_peak(self) -> f32 {
        match self {
            Self::Pq => PQ_UNKNOWN_PEAK_NITS / REFERENCE_WHITE_NITS,
            Self::Hlg => HLG_PEAK_NITS / REFERENCE_WHITE_NITS,
        }
    }

    /// One pixel's code values, 0 to 1, as linear light relative to white.
    pub fn to_relative(self, rgb: [f32; 3]) -> [f32; 3] {
        match self {
            Self::Pq => rgb.map(pq_to_relative),
            Self::Hlg => hlg_to_relative(rgb),
        }
    }
}

// RapidRAW 3e854111: src-tauri/src/decode/hdr_source.rs
/// HLG's inverse OETF, then its OOTF at a 1,000-nit peak (BT.2100), with
/// BT.2020's luminance weights.
fn hlg_to_relative(rgb: [f32; 3]) -> [f32; 3] {
    const A: f32 = 0.178_832_77;
    const B: f32 = 0.284_668_92;
    const C: f32 = 0.559_910_7;
    let inverse_oetf = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.5 {
            v * v / 3.0
        } else {
            (((v - C) / A).exp() + B) / 12.0
        }
    };
    let scene = rgb.map(inverse_oetf);
    let luminance = 0.2627 * scene[0] + 0.6780 * scene[1] + 0.0593 * scene[2];
    let gain = HLG_PEAK_NITS * luminance.max(1e-6).powf(HLG_SYSTEM_GAMMA - 1.0);
    scene.map(|c| c * gain / REFERENCE_WHITE_NITS)
}

const PQ_M1: f32 = 2610.0 / 16384.0;
const PQ_M2: f32 = 2523.0 / 4096.0 * 128.0;
const PQ_C1: f32 = 3424.0 / 4096.0;
const PQ_C2: f32 = 2413.0 / 4096.0 * 32.0;
const PQ_C3: f32 = 2392.0 / 4096.0 * 32.0;

// RapidRAW 3e854111: src-tauri/src/decode/hdr_source.rs
/// A PQ code value, 0 to 1, as linear light relative to white.
fn pq_to_relative(encoded: f32) -> f32 {
    let power = encoded.clamp(0.0, 1.0).powf(1.0 / PQ_M2);
    let linear = ((power - PQ_C1).max(0.0) / (PQ_C2 - PQ_C3 * power)).powf(1.0 / PQ_M1);
    linear * PQ_PEAK_NITS / REFERENCE_WHITE_NITS
}

// RapidRAW 3e854111: src-tauri/src/decode/hdr_source.rs
/// The PQ code value, 0 to 1, of light of `nits`. Only the Windows decoder
/// codes light back to PQ (`heic/wic.rs`).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pq_from_nits(nits: f32) -> f32 {
    let power = (nits / PQ_PEAK_NITS).clamp(0.0, 1.0).powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * power) / (1.0 + PQ_C3 * power)).powf(PQ_M2)
}

// RapidRAW 3e854111: src-tauri/src/decode/hdr_source.rs
/// One pixel's linear light, relative to white, with everything up to `peak`
/// fitted under white: the brightest channel above the knee bends toward
/// white, reaching it at `peak`, and the other two follow it so hue is kept.
pub fn sdr_rolloff(rgb: [f32; 3], peak: f32) -> [f32; 3] {
    const KNEE: f32 = SDR_ROLLOFF_KNEE;
    let brightest = rgb[0].max(rgb[1]).max(rgb[2]);
    if peak <= 1.0 || brightest <= KNEE {
        return rgb.map(|c| c.min(1.0));
    }
    let span = 1.0 - KNEE;
    let t = (brightest - KNEE) / span;
    let t_peak = ((peak - KNEE) / span).max(1.0);
    let mapped = (KNEE + span * t * (1.0 + t / (t_peak * t_peak)) / (1.0 + t)).min(1.0);
    rgb.map(|c| c * mapped / brightest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PQ codes nits and back; HDR reference white (203 nits) is 1.0 in both
    /// transfers: PQ's by definition, HLG's at a 75% signal (BT.2408).
    #[test]
    fn white_is_one_in_both_transfers() {
        for nits in [0.5, 18.0, 203.0, 1000.0, 4000.0] {
            let light = HdrTransfer::Pq.to_relative([pq_from_nits(nits); 3])[0];
            assert!(
                (light * REFERENCE_WHITE_NITS / nits - 1.0).abs() < 1e-3,
                "{nits}"
            );
        }
        let hlg = HdrTransfer::Hlg.to_relative([0.75; 3]);
        assert!(hlg.iter().all(|c| (c - 1.0).abs() < 0.01), "{hlg:?}");
        assert_eq!(HdrTransfer::from_cicp(16), Some(HdrTransfer::Pq));
        assert_eq!(HdrTransfer::from_cicp(18), Some(HdrTransfer::Hlg));
        assert_eq!(HdrTransfer::from_cicp(13), None);
    }

    /// Below the knee nothing moves; above it, brighter stays brighter, the
    /// peak lands on white, and the channels keep their ratios (hue).
    #[test]
    fn the_roll_off_bends_only_the_top_and_keeps_hue() {
        let peak = HdrTransfer::Pq.default_peak();
        assert_eq!(sdr_rolloff([0.5, 0.2, 0.1], peak), [0.5, 0.2, 0.1]);
        let mut last = 0.0;
        for i in 0..=100 {
            let v = 0.8 + (peak - 0.8) * i as f32 / 100.0;
            let out = sdr_rolloff([v; 3], peak)[0];
            assert!(out >= last && out <= 1.0, "{v}: {out}");
            last = out;
        }
        assert!((last - 1.0).abs() < 1e-5);
        let orange = sdr_rolloff([2.0, 1.0, 0.5], peak);
        assert!((orange[1] / orange[0] - 0.5).abs() < 1e-5, "{orange:?}");
        assert!((orange[2] / orange[0] - 0.25).abs() < 1e-5, "{orange:?}");
        // An SDR photo (peak at white) is only clipped.
        assert_eq!(sdr_rolloff([1.5, 0.5, 0.2], 1.0), [1.0, 0.5, 0.2]);
    }
}
