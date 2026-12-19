//! Contrast, highlights, shadows, whites and blacks: RapidRAW's, as the app
//! runs them.
//!
//! Each works on luminance and keeps colour: a pixel is scaled by how far
//! its luminance moved. Highlights, shadows, whites and blacks move the light
//! a pixel sits in rather than its texture - RapidRAW's guided filter on log
//! luminance says which is which - and put the texture back on top, so
//! lifting the shadows does not flatten them. Contrast is an S-curve around
//! middle grey, leaving values above white alone.
//!
//! From the app @ c786c146: `apply_tonal_adjustments`,
//! `apply_highlights_adjustment`, `shape_detail` and `sample_gf_tex` in
//! `src-tauri/src/shaders/shader.wgsl` - the first two since with RapidRAW
//! 1.6.7's Highlights fix (faf039cf) and Whites range (9fc41e4a), as the app
//! took them - and the part of its `main` that measures each pixel's detail,
//! in `tone.wgsl`, run in the pixel pass; the sliders' scale (`SCALES` in
//! `src-tauri/src/image_processing.rs`). The settings are the app's slider
//! values, -100 to 100.
//! In the engine's own pass the detail is measured with a guided filter of the
//! pass's input, before exposure and white balance (`ag_tonal_detail` of
//! `pass.wgsl`, taken after capture sharpening), and the sliders are the
//! settings. The app's two calls (`apply_tonal_adjustments`, then
//! `apply_highlights_adjustment`) take what its `main` holds at that point: the
//! detail of its own guided filter, after clarity, and the sliders as the earlier
//! pieces leave them (Shadows and Highlights after the local tone anchor, Whites
//! and Blacks after `ag_take_whites` and `ag_take_blacks`), a mask's added in.
//! So the app calls `rr_basic_tone_apply(c, local, mid, con, sh, wh, bl, hi)` itself,
//! with those values: the tool needs no binding the app does not have, but the
//! host defines `ag_tonal_detail(px) -> vec2<f32>`, which the tool's own call reads
//! (the app's may return its two values, and its sited call ignores it).

use serde::{Deserialize, Serialize};

use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

/// The app's slider value that means 1 in the shader, per slider (`SCALES`).
const CONTRAST_SCALE: f32 = 100.0;
const HIGHLIGHTS_SCALE: f32 = 120.0;
const SHADOWS_SCALE: f32 = 120.0;
const WHITES_SCALE: f32 = 40.0;
const BLACKS_SCALE: f32 = 40.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("contrast").range(-100.0, 100.0).step(1.0),
        Field::new("highlights").range(-100.0, 100.0).step(1.0),
        Field::new("shadows").range(-100.0, 100.0).step(1.0),
        Field::new("whites").range(-100.0, 100.0).step(1.0),
        Field::new("blacks").range(-100.0, 100.0).step(1.0),
    ];
}

#[derive(Default)]
pub struct RrBasicTone;

impl Tool for RrBasicTone {
    const ID: &'static str = "rr_basic_tone";
    const STAGE: Stage = Stage::SceneLinear;
    const SECTION: Section = Section::Basic;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: include_str!("tone.wgsl"),
        params: 2,
        detail: true,
        masks: Masks::Additive,
        data: 0,
    });
    type Settings = Settings;

    /// The sliders as the shader takes them: contrast, shadows, whites and
    /// blacks, then highlights.
    fn pixel_params(&self, s: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        if *s == Settings::default() {
            return None;
        }
        Some(vec![
            [
                s.contrast / CONTRAST_SCALE,
                s.shadows / SHADOWS_SCALE,
                s.whites / WHITES_SCALE,
                s.blacks / BLACKS_SCALE,
            ],
            [s.highlights / HIGHLIGHTS_SCALE, 0.0, 0.0, 0.0],
        ])
    }
}
