//! Everything Argentum does to a RAW as it is decoded. One anchor.
//!
//! `raw_processing.rs` calls `on_raw_decoded` once, immediately after rawler
//! hands back the decoded image and before anything is done with it. Every
//! decode-level fix is a step here, so the function every RAW passes through
//! keeps a single call.
//!
//! ORDER IS THE CONTRACT
//!
//! Steps run top to bottom as written here. Anything that corrects *levels* has
//! to come before anything that reads pixel values, because the levels decide
//! what those values mean.

use rawler::rawimage::RawImage;

/// Called once per decoded RAW, before its pixels are used for anything.
///
/// `file_bytes` is the original file, because most of what has to be corrected
/// at this stage is written in the maker's own metadata rather than in anything
/// rawler exposes.
///
/// `rule` is the highlight rule the photo's edit renders with
/// (`highlights::rule_for`).
pub fn on_raw_decoded(
    raw: &mut RawImage,
    file_bytes: &[u8],
    photo_path: Option<&str>,
    rule: super::highlight_rule::Rule,
) -> Report {
    on_raw_decoded_watched(raw, file_bytes, photo_path, rule, &mut |_, _| {})
}

/// What the decode did to one photo. The develop reads `pull` and
/// `ceilings`; the look check (mods/look_check.rs) records the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct Report {
    /// DNG GainMap opcodes applied (`dng_gain_map::apply`).
    pub gain_maps: usize,
    /// Where each colour stopped being data (`highlights::ceilings`).
    pub ceilings: Option<[f32; 4]>,
    /// Whether recovery was in charge of the clipped photosites.
    pub rebuilt: bool,
    /// Whether the clipped highlights are left to the pull after demosaic
    /// (`highlight_pull.rs`), which the develop then runs: the photo's rule
    /// is the pull and recovery is on. Nothing here rewrote them.
    pub pull: bool,
}

/// The points between the steps that rewrite photosites, where a watcher is
/// shown the mosaic as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    /// The ceilings are judged on this; recovery has not run.
    Judged,
    /// After `highlights::recover`.
    Recovered,
    /// After `highlights::settle_blown`.
    Settled,
}

/// `on_raw_decoded`, step for step, with `watch` shown the mosaic between the
/// steps that rewrite photosites, and what the steps did. The look check
/// counts what each step rewrote from it; the app passes a watcher that does
/// nothing. One function, so the order stays defined in one place.
pub fn on_raw_decoded_watched(
    raw: &mut RawImage,
    file_bytes: &[u8],
    photo_path: Option<&str>,
    rule: super::highlight_rule::Rule,
    watch: &mut dyn FnMut(Watch, &RawImage),
) -> Report {
    // RapidRAW 3bb441705: src-tauri/src/decode/raw_processing.rs (`is_floating_point`)
    // A float RAW (an HDR or panorama merge saved as a float DNG) was never
    // clipped by a sensor: its values above white are light, not a ceiling.
    // Read before anything below can turn integers into floats. An edit saved
    // before the float rule keeps its float RAW judged as clipped.
    let keeps_float_highlights = rule.keeps_float_highlights()
        && matches!(raw.data, rawler::rawimage::RawImageData::Float(_));

    // Canon sRAW / mRAW: black already subtracted, white level in the file.
    // Must be first — it decides what every pixel value means.
    super::sraw_levels::fix(raw, file_bytes);

    // A DNG's lens shading, as phones record it (GainMap opcodes): the
    // corners' gain, on the samples around their black. After the levels it
    // works around, before anything reads a sample as light - the highlights
    // below must see a corner the gain pushed to white as clipped. The
    // engine's decode does the same, from the same code.
    let gain_maps = argentum_engine::dng_gain_map::apply(raw, file_bytes);

    // Canon bodies older than ColorData keep their white balance somewhere
    // rawler looks for it but cannot reach. Before the highlights, which read
    // pixels, and before the matrix, which multiplies whatever they are.
    super::canon_old_wb::fix(raw, file_bytes);

    // How soft the sharpest edge is, for capture sharpening's auto radius.
    // On the mosaic as the sensor wrote it: after the levels, which say what
    // a value means, and before recovery rewrites the clipped photosites the
    // measurement is careful to skip.
    super::sharpen::record_raw(raw, photo_path);

    // Where each colour stopped being data. Judged once, on the photosites as
    // decoded, before recovery rewrites the ones it is judged on, so recovery
    // and the step after it agree on what is clipped.
    let ceilings = if keeps_float_highlights {
        None
    } else {
        super::highlights::ceilings(raw)
    };
    watch(Watch::Judged, raw);

    // An edit made since the pull leaves the clipped photosites as they are:
    // the pull, after demosaic, makes a clipped channel the mean of the
    // others and a blown pixel neutral. With recovery off, or for an edit
    // saved before it, the two steps below run as they always did.
    let pull = rule.pulls() && super::highlights::enabled();

    // Put back the channels the sensor could not record. After the levels,
    // because it is the levels that say which values are at the ceiling, and
    // before anything reads a pixel as colour.
    let rebuilt = !pull && super::highlights::recover(raw, ceilings);
    watch(Watch::Recovered, raw);

    // And make what it could not record at all come out white rather than
    // magenta. Not behind recovery's switch: with recovery off a blown window
    // still has to be white. The white balance is the one rawler will develop
    // with, including RapidRAW's multi-exposure exception, because neutral is
    // only neutral after the balance that is actually applied.
    if !pull {
        let wb = crate::multi_exposure::neutralize_wb_if_multiexposure(raw.wb_coeffs, file_bytes);
        super::highlights::settle_blown(raw, wb, rebuilt, ceilings);
    }
    watch(Watch::Settled, raw);

    // Remember the matrix rawler will use, so the GPU can correct off it.
    apply_camera_profile(raw, photo_path);

    Report {
        gain_maps,
        ceilings,
        rebuilt,
        pull,
    }
}

/// Record the matrix rawler is about to use, for the profile correction.
///
/// The profile itself is not applied here. Every other adjustment is applied
/// per frame on the GPU, so there is no mechanism for a setting that needs the
/// file read again; substituting the profile's matrix during the decode would
/// need one. darktable and RawTherapee both apply the input profile in the
/// pipeline rather than at load.
///
/// What is done here is the one thing only the decode knows: which matrix was
/// used, so the correction can be worked out later. See
/// mods/profile_correction.rs.
fn apply_camera_profile(raw: &mut RawImage, photo_path: Option<&str>) {
    // The matrix rawler will *actually* develop with, not the first one in the
    // map.
    //
    // `color_matrix` is a HashMap, so `.values().next()` is whichever entry the
    // hasher happens to yield — and for a camera carrying two illuminants that
    // is not reliably the one used. `develop_intermediate` looks for D65 and
    // falls back to the first entry only if there is none, so recording
    // anything else means the correction inverts a transform that was never
    // applied. Silent, and wrong in colour rather than in behaviour.
    //
    // Kept deliberately identical to rawler's rule rather than merely similar:
    // this value is only meaningful if it is the same matrix.
    let built_in = raw
        .color_matrix
        .iter()
        .find(|(illuminant, _)| **illuminant == rawler::imgop::xyz::Illuminant::D65)
        .or_else(|| raw.color_matrix.iter().next())
        .map(|(_, m)| m)
        .filter(|m| m.len() >= 9)
        .map(|m| {
            let mut flat = [0.0f32; 9];
            flat.copy_from_slice(&m[..9]);
            flat
        });

    match built_in {
        Some(matrix) => {
            super::profile_correction::remember_built_in(photo_path, matrix);
            super::profile_correction::remember_camera(
                photo_path,
                &raw.clean_make,
                &raw.clean_model,
            );
        }
        // Nothing to correct against; a profile will simply not apply.
        None => super::profile_correction::forget_built_in(photo_path),
    }
}

/// Roughly how warm an EXIF light source is, in kelvin.
///
/// Only the daylight-ish ones a profile actually uses, and only well enough to
/// rank them: the answer here decides which of two matrices is nearer D65, not
/// anything that is then computed with.
fn kelvin_of(illuminant: u16) -> Option<f32> {
    Some(match illuminant {
        17 => 2856.0,         // Standard A, tungsten
        18 => 4874.0,         // B
        19 => 6774.0,         // C
        20 => 5503.0,         // D55
        21 => 6504.0,         // D65
        22 => 7504.0,         // D75
        23 => 5003.0,         // D50
        24 => 3200.0,         // ISO studio tungsten
        1 | 9 | 10 => 6504.0, // daylight, fine weather, cloudy: treat as D65
        _ => return None,
    })
}

/// The profile's matrices for the illuminant closest to daylight.
///
/// A dual-illuminant profile has a pair for each: the colour matrix and the
/// forward matrix belong together and must not be taken from different
/// illuminants. Returns both, with the illuminant that chose them.
pub type Matrices = (u16, [f32; 9], Option<[f32; 9]>);

pub fn daylight_matrix(profile: &super::dcp::Profile) -> Option<Matrices> {
    const TARGET: f32 = 6504.0;

    let mut best: Option<(f32, Matrices)> = None;
    let mut consider = |illuminant: u16, colour: [f32; 9], forward: Option<[f32; 9]>| {
        // An unknown illuminant is still usable — better a matrix measured on
        // this body than none — but anything named beats it.
        let distance = kelvin_of(illuminant).map_or(f32::MAX / 2.0, |k| (k - TARGET).abs());
        if best.as_ref().is_none_or(|(d, _)| distance < *d) {
            best = Some((distance, (illuminant, colour, forward)));
        }
    };

    consider(
        profile.illuminant1,
        profile.colour_matrix1,
        profile.forward_matrix1,
    );
    if let (Some(illuminant), Some(colour)) = (profile.illuminant2, profile.colour_matrix2) {
        consider(illuminant, colour, profile.forward_matrix2);
    }

    best.map(|(_, matrices)| matrices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::dcp::Profile;

    /// A three-colour float mosaic, as an HDR or panorama merge saved as a
    /// float DNG holds it: values well above its white level are light the
    /// merge recorded, not a sensor that clipped.
    fn float_merge() -> RawImage {
        use rawler::rawimage::{
            BlackLevel, RawImageData, RawPhotometricInterpretation, WhiteLevel,
        };
        let (w, h) = (4usize, 2usize);
        let pixel = [3.0f32, 1.5, 2.25];
        let mut raw = RawImage::new(
            rawler::decoders::Camera::new(),
            rawler::pixarray::PixU16::new_with(vec![0u16; w * h * 3], w * 3, h),
            3,
            [2.0, 1.0, 1.5, f32::NAN],
            RawPhotometricInterpretation::LinearRaw,
            Some(BlackLevel::new(&[0u32], 1, 1, 1)),
            Some(WhiteLevel::new(vec![1])),
            false,
        );
        raw.width = w;
        raw.height = h;
        raw.data = RawImageData::Float(pixel.repeat(w * h));
        raw
    }

    /// The develop of each RAW in AG_RAWS (';'-separated), checked against a
    /// run before a decode change: AG_OUT gets each develop's digest and a
    /// quarter-size copy; with AG_BEFORE (an earlier AG_OUT) it prints whether
    /// the digests match and the ΔE2000 between the quarter-size copies.
    #[test]
    #[ignore = "reads local RAWs; run by hand around a decode change"]
    fn sheet_raws_develop_as_before() {
        use std::hash::{Hash, Hasher};
        let (Ok(raws), Ok(out)) = (std::env::var("AG_RAWS"), std::env::var("AG_OUT")) else {
            eprintln!("set AG_RAWS and AG_OUT");
            return;
        };
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let before = std::env::var("AG_BEFORE")
            .ok()
            .map(std::path::PathBuf::from);
        for (n, path) in raws.split(';').filter(|p| !p.trim().is_empty()).enumerate() {
            let bytes = std::fs::read(path).expect("read raw");
            let developed = crate::raw_processing::develop_raw_image(
                &bytes,
                false,
                2.5,
                "default".to_string(),
                None,
                Some(path),
            )
            .expect("develops")
            .to_rgb32f();
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            for v in developed.as_raw() {
                v.to_bits().hash(&mut hasher);
            }
            let digest = format!("{:016x}", hasher.finish());
            let (w, h) = (developed.width() / 4, developed.height() / 4);
            let small =
                image::imageops::resize(&developed, w, h, image::imageops::FilterType::Triangle);
            let small_bytes: Vec<u8> = small
                .as_raw()
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect();
            std::fs::write(out.join(format!("{n}.digest")), &digest).unwrap();
            std::fs::write(out.join(format!("{n}.f32")), &small_bytes).unwrap();
            let Some(before) = &before else {
                println!("{n}: {path}: {digest}");
                continue;
            };
            let old_digest = std::fs::read_to_string(before.join(format!("{n}.digest"))).unwrap();
            let old_bytes = std::fs::read(before.join(format!("{n}.f32"))).unwrap();
            let old: Vec<f32> = old_bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            assert_eq!(old.len(), small.as_raw().len(), "{path}: size changed");
            let mut de: Vec<f64> = (old.as_chunks::<3>().0.iter())
                .zip(small.as_raw().as_chunks::<3>().0)
                .map(|(a, b)| {
                    let c = |p: &[f32; 3]| p.map(|v| v.clamp(0., 1.));
                    argentum_engine::colour::delta_e2000(
                        argentum_engine::colour::lab(c(a)),
                        argentum_engine::colour::lab(c(b)),
                    )
                })
                .collect();
            de.sort_by(f64::total_cmp);
            println!(
                "{n}: {path}: digest {} ; ΔE2000 mean {:.4}, p99 {:.4}, max {:.4}",
                if old_digest == digest {
                    "identical"
                } else {
                    "differs"
                },
                de.iter().sum::<f64>() / de.len() as f64,
                de[de.len() * 99 / 100],
                de[de.len() - 1],
            );
        }
    }

    // RapidRAW 3bb441705: src-tauri/src/decode/raw_processing.rs (`is_floating_point`)
    /// Float data is not sensor-clipped: in an edit made since the float rule
    /// nothing is judged clipped, rebuilt or settled.
    #[test]
    fn a_float_raw_keeps_its_highlights_as_merged() {
        use crate::mods::highlight_rule::Rule;
        let rule = Rule::LATEST;
        assert!(rule.keeps_float_highlights());
        let mut raw = float_merge();
        let before = raw.data.as_f32().into_owned();
        let report = on_raw_decoded(&mut raw, &[], None, rule);
        assert_eq!(report.ceilings, None);
        assert_eq!(raw.data.as_f32().into_owned(), before);
    }

    /// An edit saved before the float rule keeps the look it was made with:
    /// its float RAW is judged, rebuilt and settled as it always was.
    #[test]
    fn a_float_raw_edited_before_the_float_rule_keeps_its_old_highlights() {
        use crate::mods::highlight_rule::Rule;
        let judged = super::super::highlights::ceilings(&float_merge());
        assert!(judged.is_some(), "the float merge has ceilings to judge");
        for rule in [
            Rule::Rebuild,
            Rule::Pull,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreen,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies,
        ] {
            assert!(!rule.keeps_float_highlights(), "{rule:?}");
            let mut raw = float_merge();
            let report = on_raw_decoded(&mut raw, &[], None, rule);
            assert_eq!(report.ceilings, judged, "{rule:?}");
        }
        let mut raw = float_merge();
        let before = raw.data.as_f32().into_owned();
        let report = on_raw_decoded(&mut raw, &[], None, Rule::Rebuild);
        assert!(
            report.rebuilt || raw.data.as_f32().into_owned() != before,
            "the rebuild still rewrites what it judged clipped"
        );
    }

    fn profile(i1: u16, m1: f32, i2: Option<u16>, m2: Option<f32>) -> Profile {
        Profile {
            name: None,
            camera: None,
            illuminant1: i1,
            illuminant2: i2,
            colour_matrix1: [m1; 9],
            colour_matrix2: m2.map(|v| [v; 9]),
            // Marked so a test can tell which illuminant's pair came back.
            forward_matrix1: Some([m1 + 100.0; 9]),
            forward_matrix2: m2.map(|v| [v + 100.0; 9]),
        }
    }

    /// The case that shipped wrong: a real Canon profile carries illuminant A
    /// first and D50 second, and A is tungsten. Picking the first one means
    /// rendering daylight through a tungsten characterisation.
    #[test]
    fn it_prefers_daylight_over_tungsten() {
        let p = profile(17, 1.0, Some(23), Some(2.0));
        let (illuminant, colour, forward) = daylight_matrix(&p).expect("a matrix");
        assert_eq!(illuminant, 23, "picked the tungsten matrix");
        assert_eq!(colour[0], 2.0);
        assert_eq!(
            forward.expect("a forward matrix")[0],
            102.0,
            "matrices came from different illuminants"
        );
    }

    /// Order in the file must not decide it.
    #[test]
    fn the_order_in_the_file_does_not_matter() {
        let p = profile(23, 2.0, Some(17), Some(1.0));
        assert_eq!(daylight_matrix(&p).expect("a matrix").0, 23);
    }

    #[test]
    fn d65_beats_d50_when_both_are_there() {
        let p = profile(23, 1.0, Some(21), Some(2.0));
        assert_eq!(daylight_matrix(&p).expect("a matrix").0, 21);
    }

    /// A single-matrix profile is used whatever its illuminant — a matrix
    /// measured on this body beats a generic one.
    #[test]
    fn one_matrix_is_always_used() {
        let p = profile(17, 1.0, None, None);
        assert_eq!(daylight_matrix(&p).expect("a matrix").0, 17);
    }

    /// An unnamed illuminant is a last resort, never a preference.
    #[test]
    fn a_named_illuminant_wins_over_an_unknown_one() {
        let p = profile(0, 1.0, Some(23), Some(2.0));
        assert_eq!(daylight_matrix(&p).expect("a matrix").0, 23);
    }
}
