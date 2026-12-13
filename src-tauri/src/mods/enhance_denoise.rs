//! Enhance's first step: Denoise, before Reduce shake, Restore and Enlarge
//! (`super_resolution.rs`), so the new file is one file. Ours; the denoisers
//! are the Denoise dialog's (`denoising.rs`, `ai_processing::run_ai_denoise`),
//! given the same values that dialog gave them.
//!
//! The dialog denoised a RAW as decoded, in linear light. Enhance works on
//! the framed photo, which a RAW holds encoded with the sRGB curve for
//! reopening (`encode_for_reopening`), so a RAW is taken back to linear light
//! for the denoiser and encoded again after it.
//!
//! Apple RAW 9 (macOS) is different: Apple's decoder denoises while it
//! develops the RAW, so it replaces the decode (`Recipe::raw9_decode` in
//! `super_resolution.rs`) and everything else runs on its result.

use std::borrow::Cow;
use std::sync::Arc;

use argentum_engine::colour::{srgb_decode, srgb_encode};
use image::Rgb32FImage;
use rayon::prelude::*;
use serde::Deserialize;
use tauri::{Emitter, Manager};

use crate::mods::ai_provider::Model;

/// How Denoise works: the AI model (NIND); BM3D, which needs no AI and is
/// what AI-Free mode offers; or Apple RAW 9's decoder on macOS, where
/// `apple_raw::is_raw9_available` says the photos can take it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum DenoiseMethod {
    Ai,
    Bm3d,
    Raw9,
}

impl DenoiseMethod {
    /// Denoised while the RAW is decoded, not afterwards.
    pub fn at_decode(self) -> bool {
        self == Self::Raw9
    }
}

/// Denoise as the window asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DenoiseStep {
    pub method: DenoiseMethod,
    /// The window's slider, 0..1: BM3D's strength; NIND's quality, which
    /// picks its tile size.
    pub intensity: f32,
}

impl DenoiseStep {
    /// The slider held to 0..1; anything that is not a number is the middle.
    pub fn clamped(self) -> Self {
        let intensity = if self.intensity.is_finite() {
            self.intensity.clamp(0.0, 1.0)
        } else {
            0.5
        };
        Self { intensity, ..self }
    }
}

/// The AI model a step needs, loaded (and downloaded, once) before any work.
/// None for BM3D.
pub async fn model_for(
    app_handle: &tauri::AppHandle,
    step: DenoiseStep,
) -> Result<Option<Arc<Model>>, String> {
    if step.method != DenoiseMethod::Ai {
        return Ok(None);
    }
    let state = app_handle.state::<crate::app_state::AppState>();
    crate::ai_processing::get_or_init_denoise_model(
        app_handle,
        &state.ai_state,
        &state.ai_init_lock,
    )
    .await
    .map(Some)
    .map_err(|error| format!("Cannot prepare Denoise: {error}"))
}

/// The framed photo denoised. `raw` when it is a RAW, held sRGB-encoded.
pub fn denoise(
    framed: &Rgb32FImage,
    raw: bool,
    step: DenoiseStep,
    model: Option<&Model>,
    app_handle: &tauri::AppHandle,
) -> Result<Rgb32FImage, String> {
    let progress = |message: String| {
        let _ = app_handle.emit(crate::mods::events::SUPER_RESOLUTION_PROGRESS, message);
    };
    progress("Denoising…".to_string());
    let input = denoiser_input(framed, raw);
    let output = match (step.method, model) {
        (DenoiseMethod::Ai, Some(model)) => {
            crate::ai_processing::run_ai_denoise(&input, step.intensity, model, &|done| {
                progress(format!("Denoising… {:.0}%", done * 100.0))
            })
            .map_err(|error| format!("Denoise failed: {error}"))?
        }
        (DenoiseMethod::Ai, None) => return Err("Denoise's AI model is not loaded".to_string()),
        (DenoiseMethod::Bm3d, _) => crate::denoising::run_bm3d(&input, step.intensity, &|done| {
            progress(format!("Denoising… {:.0}%", done * 100.0))
        })?,
        (DenoiseMethod::Raw9, _) => {
            return Err("Apple RAW 9 denoises while decoding, not afterwards".to_string());
        }
    }
    .into_rgb32f();
    Ok(if raw {
        mapped(&output, srgb_encode)
    } else {
        output
    })
}

/// What the denoiser reads: a RAW decoded to linear light, anything else as it
/// is. Borrowed for a non-RAW: a copy would hold 12 bytes per pixel for the
/// whole denoise.
fn denoiser_input(framed: &Rgb32FImage, raw: bool) -> Cow<'_, Rgb32FImage> {
    if raw {
        Cow::Owned(mapped(framed, srgb_decode))
    } else {
        Cow::Borrowed(framed)
    }
}

/// Every channel of every pixel through `curve`.
fn mapped(image: &Rgb32FImage, curve: fn(f32) -> f32) -> Rgb32FImage {
    let mut out = image.clone();
    out.par_iter_mut()
        .for_each(|channel| *channel = curve(*channel));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_raw_is_denoised_without_copying_the_frame() {
        let image = Rgb32FImage::new(2, 1);
        assert!(
            matches!(denoiser_input(&image, false), Cow::Borrowed(b) if std::ptr::eq(b, &image))
        );
        assert!(matches!(denoiser_input(&image, true), Cow::Owned(_)));
    }

    #[test]
    fn the_slider_stays_between_0_and_1() {
        let step = |intensity| {
            DenoiseStep {
                method: DenoiseMethod::Bm3d,
                intensity,
            }
            .clamped()
            .intensity
        };
        assert_eq!(step(0.15), 0.15);
        assert_eq!(step(-1.0), 0.0);
        assert_eq!(step(3.0), 1.0);
        assert_eq!(step(f32::NAN), 0.5);
    }

    /// A RAW goes back to the linear light the dialog denoised it in, and
    /// returns encoded as it came.
    #[test]
    fn a_raw_is_denoised_in_linear_light_and_encoded_again() {
        let mut image = Rgb32FImage::new(2, 1);
        image.put_pixel(0, 0, image::Rgb([0.0, 0.5, 1.0]));
        image.put_pixel(1, 0, image::Rgb([0.2, 0.04, 0.8]));
        let linear = mapped(&image, srgb_decode);
        assert!((linear.get_pixel(0, 0)[1] - 0.214).abs() < 0.001);
        let back = mapped(&linear, srgb_encode);
        for (a, b) in image.iter().zip(back.iter()) {
            assert!((a - b).abs() < 1e-5, "{a} came back as {b}");
        }
    }

    #[test]
    fn methods_cross_the_boundary_by_name() {
        let step: DenoiseStep =
            serde_json::from_str(r#"{ "method": "bm3d", "intensity": 0.15 }"#).unwrap();
        assert_eq!(step.method, DenoiseMethod::Bm3d);
        let ai: DenoiseMethod = serde_json::from_str(r#""ai""#).unwrap();
        assert_eq!(ai, DenoiseMethod::Ai);
        let raw9: DenoiseMethod = serde_json::from_str(r#""raw9""#).unwrap();
        assert!(raw9.at_decode());
        assert!(!DenoiseMethod::Ai.at_decode() && !DenoiseMethod::Bm3d.at_decode());
    }
}
