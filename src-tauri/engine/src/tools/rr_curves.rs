//! Curves: the Curves panel's luma, red, green and blue curves, from RapidRAW's
//! shader (`apply_curve`, `apply_all_curves` of `src-tauri/src/shaders/shader.wgsl`).
//!
//! Each curve is up to 16 points (`x`, `y`, 0 to 255) through a monotone cubic
//! (Fritsch and Carlson). A curve of fewer than two points, or a straight line
//! from 0,0 to 255,255 (every point within half a level of x = y), changes
//! nothing and is handed as no points, as the app's `shader_curve` does. The
//! points are the tool's parameters: slot 0 holds the four counts (luma, red,
//! green, blue), then each curve's points two to a slot (`[x, y, x', y']`), eight
//! slots a curve, 33 in all. The app thins a curve of more than 16 points before
//! it comes here.
//!
//! The function is `apply_all_curves` on the colour the host hands it: the
//! luma curve on red, green and blue, then each channel's own, six steps from
//! one `apply_curve` call site (six inlined curve walks made DirectX 12's
//! software renderer, WARP, compile a shader that wrote nothing). The colour is
//! display-referred, 0 to 1 and sRGB-encoded, as the app holds it after the tone
//! curve and a film look. The host clamps to 0 to 1 as it does today; the tool
//! does not, so a tool at rest passes any value through.
//!
//! The engine's own pixel pass runs on linear light and takes no tool at the
//! display stages, so the tool is registered at `Color`, the nearest stage, and
//! the host calls it at its own site (`site_call`) for the photo, then
//! (`site_call_at`) with each mask's own points, mixed in by influence.
//!
//! Masks: `Masks::None`. A mask's curves are applied to the colour so far and
//! mixed in by the mask's influence; they are not added to the photo's.

use serde::{Deserialize, Serialize};

use crate::{Context, Field, Masks, Pixel, Section, Stage, Tool};

/// The most points a curve holds, as the app's shader does.
pub const MAX_POINTS: usize = 16;
/// The curves: luma, red, green, blue.
pub const CURVES: usize = 4;
/// Parameter slots: the counts, then eight a curve.
pub const SLOTS: usize = 1 + CURVES * MAX_POINTS / 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub luma_count: u32,
    pub luma_x1: f32,
    pub luma_y1: f32,
    pub luma_x2: f32,
    pub luma_y2: f32,
    pub luma_x3: f32,
    pub luma_y3: f32,
    pub luma_x4: f32,
    pub luma_y4: f32,
    pub luma_x5: f32,
    pub luma_y5: f32,
    pub luma_x6: f32,
    pub luma_y6: f32,
    pub luma_x7: f32,
    pub luma_y7: f32,
    pub luma_x8: f32,
    pub luma_y8: f32,
    pub luma_x9: f32,
    pub luma_y9: f32,
    pub luma_x10: f32,
    pub luma_y10: f32,
    pub luma_x11: f32,
    pub luma_y11: f32,
    pub luma_x12: f32,
    pub luma_y12: f32,
    pub luma_x13: f32,
    pub luma_y13: f32,
    pub luma_x14: f32,
    pub luma_y14: f32,
    pub luma_x15: f32,
    pub luma_y15: f32,
    pub luma_x16: f32,
    pub luma_y16: f32,
    pub red_count: u32,
    pub red_x1: f32,
    pub red_y1: f32,
    pub red_x2: f32,
    pub red_y2: f32,
    pub red_x3: f32,
    pub red_y3: f32,
    pub red_x4: f32,
    pub red_y4: f32,
    pub red_x5: f32,
    pub red_y5: f32,
    pub red_x6: f32,
    pub red_y6: f32,
    pub red_x7: f32,
    pub red_y7: f32,
    pub red_x8: f32,
    pub red_y8: f32,
    pub red_x9: f32,
    pub red_y9: f32,
    pub red_x10: f32,
    pub red_y10: f32,
    pub red_x11: f32,
    pub red_y11: f32,
    pub red_x12: f32,
    pub red_y12: f32,
    pub red_x13: f32,
    pub red_y13: f32,
    pub red_x14: f32,
    pub red_y14: f32,
    pub red_x15: f32,
    pub red_y15: f32,
    pub red_x16: f32,
    pub red_y16: f32,
    pub green_count: u32,
    pub green_x1: f32,
    pub green_y1: f32,
    pub green_x2: f32,
    pub green_y2: f32,
    pub green_x3: f32,
    pub green_y3: f32,
    pub green_x4: f32,
    pub green_y4: f32,
    pub green_x5: f32,
    pub green_y5: f32,
    pub green_x6: f32,
    pub green_y6: f32,
    pub green_x7: f32,
    pub green_y7: f32,
    pub green_x8: f32,
    pub green_y8: f32,
    pub green_x9: f32,
    pub green_y9: f32,
    pub green_x10: f32,
    pub green_y10: f32,
    pub green_x11: f32,
    pub green_y11: f32,
    pub green_x12: f32,
    pub green_y12: f32,
    pub green_x13: f32,
    pub green_y13: f32,
    pub green_x14: f32,
    pub green_y14: f32,
    pub green_x15: f32,
    pub green_y15: f32,
    pub green_x16: f32,
    pub green_y16: f32,
    pub blue_count: u32,
    pub blue_x1: f32,
    pub blue_y1: f32,
    pub blue_x2: f32,
    pub blue_y2: f32,
    pub blue_x3: f32,
    pub blue_y3: f32,
    pub blue_x4: f32,
    pub blue_y4: f32,
    pub blue_x5: f32,
    pub blue_y5: f32,
    pub blue_x6: f32,
    pub blue_y6: f32,
    pub blue_x7: f32,
    pub blue_y7: f32,
    pub blue_x8: f32,
    pub blue_y8: f32,
    pub blue_x9: f32,
    pub blue_y9: f32,
    pub blue_x10: f32,
    pub blue_y10: f32,
    pub blue_x11: f32,
    pub blue_y11: f32,
    pub blue_x12: f32,
    pub blue_y12: f32,
    pub blue_x13: f32,
    pub blue_y13: f32,
    pub blue_x14: f32,
    pub blue_y14: f32,
    pub blue_x15: f32,
    pub blue_y15: f32,
    pub blue_x16: f32,
    pub blue_y16: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            luma_count: 0,
            luma_x1: 0.0,
            luma_y1: 0.0,
            luma_x2: 0.0,
            luma_y2: 0.0,
            luma_x3: 0.0,
            luma_y3: 0.0,
            luma_x4: 0.0,
            luma_y4: 0.0,
            luma_x5: 0.0,
            luma_y5: 0.0,
            luma_x6: 0.0,
            luma_y6: 0.0,
            luma_x7: 0.0,
            luma_y7: 0.0,
            luma_x8: 0.0,
            luma_y8: 0.0,
            luma_x9: 0.0,
            luma_y9: 0.0,
            luma_x10: 0.0,
            luma_y10: 0.0,
            luma_x11: 0.0,
            luma_y11: 0.0,
            luma_x12: 0.0,
            luma_y12: 0.0,
            luma_x13: 0.0,
            luma_y13: 0.0,
            luma_x14: 0.0,
            luma_y14: 0.0,
            luma_x15: 0.0,
            luma_y15: 0.0,
            luma_x16: 0.0,
            luma_y16: 0.0,
            red_count: 0,
            red_x1: 0.0,
            red_y1: 0.0,
            red_x2: 0.0,
            red_y2: 0.0,
            red_x3: 0.0,
            red_y3: 0.0,
            red_x4: 0.0,
            red_y4: 0.0,
            red_x5: 0.0,
            red_y5: 0.0,
            red_x6: 0.0,
            red_y6: 0.0,
            red_x7: 0.0,
            red_y7: 0.0,
            red_x8: 0.0,
            red_y8: 0.0,
            red_x9: 0.0,
            red_y9: 0.0,
            red_x10: 0.0,
            red_y10: 0.0,
            red_x11: 0.0,
            red_y11: 0.0,
            red_x12: 0.0,
            red_y12: 0.0,
            red_x13: 0.0,
            red_y13: 0.0,
            red_x14: 0.0,
            red_y14: 0.0,
            red_x15: 0.0,
            red_y15: 0.0,
            red_x16: 0.0,
            red_y16: 0.0,
            green_count: 0,
            green_x1: 0.0,
            green_y1: 0.0,
            green_x2: 0.0,
            green_y2: 0.0,
            green_x3: 0.0,
            green_y3: 0.0,
            green_x4: 0.0,
            green_y4: 0.0,
            green_x5: 0.0,
            green_y5: 0.0,
            green_x6: 0.0,
            green_y6: 0.0,
            green_x7: 0.0,
            green_y7: 0.0,
            green_x8: 0.0,
            green_y8: 0.0,
            green_x9: 0.0,
            green_y9: 0.0,
            green_x10: 0.0,
            green_y10: 0.0,
            green_x11: 0.0,
            green_y11: 0.0,
            green_x12: 0.0,
            green_y12: 0.0,
            green_x13: 0.0,
            green_y13: 0.0,
            green_x14: 0.0,
            green_y14: 0.0,
            green_x15: 0.0,
            green_y15: 0.0,
            green_x16: 0.0,
            green_y16: 0.0,
            blue_count: 0,
            blue_x1: 0.0,
            blue_y1: 0.0,
            blue_x2: 0.0,
            blue_y2: 0.0,
            blue_x3: 0.0,
            blue_y3: 0.0,
            blue_x4: 0.0,
            blue_y4: 0.0,
            blue_x5: 0.0,
            blue_y5: 0.0,
            blue_x6: 0.0,
            blue_y6: 0.0,
            blue_x7: 0.0,
            blue_y7: 0.0,
            blue_x8: 0.0,
            blue_y8: 0.0,
            blue_x9: 0.0,
            blue_y9: 0.0,
            blue_x10: 0.0,
            blue_y10: 0.0,
            blue_x11: 0.0,
            blue_y11: 0.0,
            blue_x12: 0.0,
            blue_y12: 0.0,
            blue_x13: 0.0,
            blue_y13: 0.0,
            blue_x14: 0.0,
            blue_y14: 0.0,
            blue_x15: 0.0,
            blue_y15: 0.0,
            blue_x16: 0.0,
            blue_y16: 0.0,
        }
    }
}

impl crate::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("luma_count").range(0.0, 16.0).step(1.0),
        Field::new("luma_x1").range(0.0, 255.0).step(1.0),
        Field::new("luma_y1").range(0.0, 255.0).step(1.0),
        Field::new("luma_x2").range(0.0, 255.0).step(1.0),
        Field::new("luma_y2").range(0.0, 255.0).step(1.0),
        Field::new("luma_x3").range(0.0, 255.0).step(1.0),
        Field::new("luma_y3").range(0.0, 255.0).step(1.0),
        Field::new("luma_x4").range(0.0, 255.0).step(1.0),
        Field::new("luma_y4").range(0.0, 255.0).step(1.0),
        Field::new("luma_x5").range(0.0, 255.0).step(1.0),
        Field::new("luma_y5").range(0.0, 255.0).step(1.0),
        Field::new("luma_x6").range(0.0, 255.0).step(1.0),
        Field::new("luma_y6").range(0.0, 255.0).step(1.0),
        Field::new("luma_x7").range(0.0, 255.0).step(1.0),
        Field::new("luma_y7").range(0.0, 255.0).step(1.0),
        Field::new("luma_x8").range(0.0, 255.0).step(1.0),
        Field::new("luma_y8").range(0.0, 255.0).step(1.0),
        Field::new("luma_x9").range(0.0, 255.0).step(1.0),
        Field::new("luma_y9").range(0.0, 255.0).step(1.0),
        Field::new("luma_x10").range(0.0, 255.0).step(1.0),
        Field::new("luma_y10").range(0.0, 255.0).step(1.0),
        Field::new("luma_x11").range(0.0, 255.0).step(1.0),
        Field::new("luma_y11").range(0.0, 255.0).step(1.0),
        Field::new("luma_x12").range(0.0, 255.0).step(1.0),
        Field::new("luma_y12").range(0.0, 255.0).step(1.0),
        Field::new("luma_x13").range(0.0, 255.0).step(1.0),
        Field::new("luma_y13").range(0.0, 255.0).step(1.0),
        Field::new("luma_x14").range(0.0, 255.0).step(1.0),
        Field::new("luma_y14").range(0.0, 255.0).step(1.0),
        Field::new("luma_x15").range(0.0, 255.0).step(1.0),
        Field::new("luma_y15").range(0.0, 255.0).step(1.0),
        Field::new("luma_x16").range(0.0, 255.0).step(1.0),
        Field::new("luma_y16").range(0.0, 255.0).step(1.0),
        Field::new("red_count").range(0.0, 16.0).step(1.0),
        Field::new("red_x1").range(0.0, 255.0).step(1.0),
        Field::new("red_y1").range(0.0, 255.0).step(1.0),
        Field::new("red_x2").range(0.0, 255.0).step(1.0),
        Field::new("red_y2").range(0.0, 255.0).step(1.0),
        Field::new("red_x3").range(0.0, 255.0).step(1.0),
        Field::new("red_y3").range(0.0, 255.0).step(1.0),
        Field::new("red_x4").range(0.0, 255.0).step(1.0),
        Field::new("red_y4").range(0.0, 255.0).step(1.0),
        Field::new("red_x5").range(0.0, 255.0).step(1.0),
        Field::new("red_y5").range(0.0, 255.0).step(1.0),
        Field::new("red_x6").range(0.0, 255.0).step(1.0),
        Field::new("red_y6").range(0.0, 255.0).step(1.0),
        Field::new("red_x7").range(0.0, 255.0).step(1.0),
        Field::new("red_y7").range(0.0, 255.0).step(1.0),
        Field::new("red_x8").range(0.0, 255.0).step(1.0),
        Field::new("red_y8").range(0.0, 255.0).step(1.0),
        Field::new("red_x9").range(0.0, 255.0).step(1.0),
        Field::new("red_y9").range(0.0, 255.0).step(1.0),
        Field::new("red_x10").range(0.0, 255.0).step(1.0),
        Field::new("red_y10").range(0.0, 255.0).step(1.0),
        Field::new("red_x11").range(0.0, 255.0).step(1.0),
        Field::new("red_y11").range(0.0, 255.0).step(1.0),
        Field::new("red_x12").range(0.0, 255.0).step(1.0),
        Field::new("red_y12").range(0.0, 255.0).step(1.0),
        Field::new("red_x13").range(0.0, 255.0).step(1.0),
        Field::new("red_y13").range(0.0, 255.0).step(1.0),
        Field::new("red_x14").range(0.0, 255.0).step(1.0),
        Field::new("red_y14").range(0.0, 255.0).step(1.0),
        Field::new("red_x15").range(0.0, 255.0).step(1.0),
        Field::new("red_y15").range(0.0, 255.0).step(1.0),
        Field::new("red_x16").range(0.0, 255.0).step(1.0),
        Field::new("red_y16").range(0.0, 255.0).step(1.0),
        Field::new("green_count").range(0.0, 16.0).step(1.0),
        Field::new("green_x1").range(0.0, 255.0).step(1.0),
        Field::new("green_y1").range(0.0, 255.0).step(1.0),
        Field::new("green_x2").range(0.0, 255.0).step(1.0),
        Field::new("green_y2").range(0.0, 255.0).step(1.0),
        Field::new("green_x3").range(0.0, 255.0).step(1.0),
        Field::new("green_y3").range(0.0, 255.0).step(1.0),
        Field::new("green_x4").range(0.0, 255.0).step(1.0),
        Field::new("green_y4").range(0.0, 255.0).step(1.0),
        Field::new("green_x5").range(0.0, 255.0).step(1.0),
        Field::new("green_y5").range(0.0, 255.0).step(1.0),
        Field::new("green_x6").range(0.0, 255.0).step(1.0),
        Field::new("green_y6").range(0.0, 255.0).step(1.0),
        Field::new("green_x7").range(0.0, 255.0).step(1.0),
        Field::new("green_y7").range(0.0, 255.0).step(1.0),
        Field::new("green_x8").range(0.0, 255.0).step(1.0),
        Field::new("green_y8").range(0.0, 255.0).step(1.0),
        Field::new("green_x9").range(0.0, 255.0).step(1.0),
        Field::new("green_y9").range(0.0, 255.0).step(1.0),
        Field::new("green_x10").range(0.0, 255.0).step(1.0),
        Field::new("green_y10").range(0.0, 255.0).step(1.0),
        Field::new("green_x11").range(0.0, 255.0).step(1.0),
        Field::new("green_y11").range(0.0, 255.0).step(1.0),
        Field::new("green_x12").range(0.0, 255.0).step(1.0),
        Field::new("green_y12").range(0.0, 255.0).step(1.0),
        Field::new("green_x13").range(0.0, 255.0).step(1.0),
        Field::new("green_y13").range(0.0, 255.0).step(1.0),
        Field::new("green_x14").range(0.0, 255.0).step(1.0),
        Field::new("green_y14").range(0.0, 255.0).step(1.0),
        Field::new("green_x15").range(0.0, 255.0).step(1.0),
        Field::new("green_y15").range(0.0, 255.0).step(1.0),
        Field::new("green_x16").range(0.0, 255.0).step(1.0),
        Field::new("green_y16").range(0.0, 255.0).step(1.0),
        Field::new("blue_count").range(0.0, 16.0).step(1.0),
        Field::new("blue_x1").range(0.0, 255.0).step(1.0),
        Field::new("blue_y1").range(0.0, 255.0).step(1.0),
        Field::new("blue_x2").range(0.0, 255.0).step(1.0),
        Field::new("blue_y2").range(0.0, 255.0).step(1.0),
        Field::new("blue_x3").range(0.0, 255.0).step(1.0),
        Field::new("blue_y3").range(0.0, 255.0).step(1.0),
        Field::new("blue_x4").range(0.0, 255.0).step(1.0),
        Field::new("blue_y4").range(0.0, 255.0).step(1.0),
        Field::new("blue_x5").range(0.0, 255.0).step(1.0),
        Field::new("blue_y5").range(0.0, 255.0).step(1.0),
        Field::new("blue_x6").range(0.0, 255.0).step(1.0),
        Field::new("blue_y6").range(0.0, 255.0).step(1.0),
        Field::new("blue_x7").range(0.0, 255.0).step(1.0),
        Field::new("blue_y7").range(0.0, 255.0).step(1.0),
        Field::new("blue_x8").range(0.0, 255.0).step(1.0),
        Field::new("blue_y8").range(0.0, 255.0).step(1.0),
        Field::new("blue_x9").range(0.0, 255.0).step(1.0),
        Field::new("blue_y9").range(0.0, 255.0).step(1.0),
        Field::new("blue_x10").range(0.0, 255.0).step(1.0),
        Field::new("blue_y10").range(0.0, 255.0).step(1.0),
        Field::new("blue_x11").range(0.0, 255.0).step(1.0),
        Field::new("blue_y11").range(0.0, 255.0).step(1.0),
        Field::new("blue_x12").range(0.0, 255.0).step(1.0),
        Field::new("blue_y12").range(0.0, 255.0).step(1.0),
        Field::new("blue_x13").range(0.0, 255.0).step(1.0),
        Field::new("blue_y13").range(0.0, 255.0).step(1.0),
        Field::new("blue_x14").range(0.0, 255.0).step(1.0),
        Field::new("blue_y14").range(0.0, 255.0).step(1.0),
        Field::new("blue_x15").range(0.0, 255.0).step(1.0),
        Field::new("blue_y15").range(0.0, 255.0).step(1.0),
        Field::new("blue_x16").range(0.0, 255.0).step(1.0),
        Field::new("blue_y16").range(0.0, 255.0).step(1.0),
    ];
}

impl Settings {
    /// Each curve's points, as many as it counts.
    pub fn curves(&self) -> [Vec<[f32; 2]>; CURVES] {
        [
            [[self.luma_x1, self.luma_y1], [self.luma_x2, self.luma_y2], [self.luma_x3, self.luma_y3], [self.luma_x4, self.luma_y4], [self.luma_x5, self.luma_y5], [self.luma_x6, self.luma_y6], [self.luma_x7, self.luma_y7], [self.luma_x8, self.luma_y8], [self.luma_x9, self.luma_y9], [self.luma_x10, self.luma_y10], [self.luma_x11, self.luma_y11], [self.luma_x12, self.luma_y12], [self.luma_x13, self.luma_y13], [self.luma_x14, self.luma_y14], [self.luma_x15, self.luma_y15], [self.luma_x16, self.luma_y16], ]
            .into_iter()
            .take((self.luma_count as usize).min(MAX_POINTS))
            .collect(),
            [[self.red_x1, self.red_y1], [self.red_x2, self.red_y2], [self.red_x3, self.red_y3], [self.red_x4, self.red_y4], [self.red_x5, self.red_y5], [self.red_x6, self.red_y6], [self.red_x7, self.red_y7], [self.red_x8, self.red_y8], [self.red_x9, self.red_y9], [self.red_x10, self.red_y10], [self.red_x11, self.red_y11], [self.red_x12, self.red_y12], [self.red_x13, self.red_y13], [self.red_x14, self.red_y14], [self.red_x15, self.red_y15], [self.red_x16, self.red_y16], ]
            .into_iter()
            .take((self.red_count as usize).min(MAX_POINTS))
            .collect(),
            [[self.green_x1, self.green_y1], [self.green_x2, self.green_y2], [self.green_x3, self.green_y3], [self.green_x4, self.green_y4], [self.green_x5, self.green_y5], [self.green_x6, self.green_y6], [self.green_x7, self.green_y7], [self.green_x8, self.green_y8], [self.green_x9, self.green_y9], [self.green_x10, self.green_y10], [self.green_x11, self.green_y11], [self.green_x12, self.green_y12], [self.green_x13, self.green_y13], [self.green_x14, self.green_y14], [self.green_x15, self.green_y15], [self.green_x16, self.green_y16], ]
            .into_iter()
            .take((self.green_count as usize).min(MAX_POINTS))
            .collect(),
            [[self.blue_x1, self.blue_y1], [self.blue_x2, self.blue_y2], [self.blue_x3, self.blue_y3], [self.blue_x4, self.blue_y4], [self.blue_x5, self.blue_y5], [self.blue_x6, self.blue_y6], [self.blue_x7, self.blue_y7], [self.blue_x8, self.blue_y8], [self.blue_x9, self.blue_y9], [self.blue_x10, self.blue_y10], [self.blue_x11, self.blue_y11], [self.blue_x12, self.blue_y12], [self.blue_x13, self.blue_y13], [self.blue_x14, self.blue_y14], [self.blue_x15, self.blue_y15], [self.blue_x16, self.blue_y16], ]
            .into_iter()
            .take((self.blue_count as usize).min(MAX_POINTS))
            .collect(),
        ]
    }
}

/// A curve as the shader takes it: no points when it changes nothing (fewer
/// than two, or a straight line from 0,0 to 255,255), as the app's
/// `shader_curve` decides.
pub fn shader_points(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let len = points.len();
    let straight = len >= 2
        && points.iter().all(|p| (p[0] - p[1]).abs() <= 0.5)
        && points[0][0].abs() < 0.1
        && points[0][1].abs() < 0.1
        && (points[len - 1][0] - 255.0).abs() < 0.1
        && (points[len - 1][1] - 255.0).abs() < 0.1;
    if len < 2 || straight {
        Vec::new()
    } else {
        points.to_vec()
    }
}

/// The tool's parameters for these curves, as `SLOTS` slots; nothing when no
/// curve changes anything.
pub fn slots(curves: &[Vec<[f32; 2]>; CURVES]) -> Option<Vec<[f32; 4]>> {
    let curves: Vec<_> = curves.iter().map(|c| shader_points(c)).collect();
    if curves.iter().all(Vec::is_empty) {
        return None;
    }
    let mut out = vec![[0.0; 4]; SLOTS];
    for (ch, points) in curves.iter().enumerate() {
        out[0][ch] = points.len() as f32;
        for (i, p) in points.iter().enumerate().take(MAX_POINTS) {
            let slot = &mut out[1 + ch * MAX_POINTS / 2 + i / 2];
            slot[(i % 2) * 2] = p[0];
            slot[(i % 2) * 2 + 1] = p[1];
        }
    }
    Some(out)
}

#[derive(Default)]
pub struct RrCurves;

impl Tool for RrCurves {
    const ID: &'static str = "rr_curves";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: SLOTS,
        detail: false,
        masks: Masks::None,
        data: 0,
    });
    type Settings = Settings;

    fn pixel_params(&self, settings: &Settings, _cx: &Context) -> Option<Vec<[f32; 4]>> {
        slots(&settings.curves())
    }
}

const WGSL: &str = r#"
// `apply_curve` and `apply_all_curves` of src-tauri/src/shaders/shader.wgsl, the
// points read from the tool's parameters: slot 0 the four counts, then each
// curve's eight slots of two points. One `rr_curves_apply` call site steps
// through the six passes (WARP compiled six inlined walks to a shader that
// wrote nothing); at rest every count is 0 and the colour passes unchanged. The
// points are read from `ag_params` itself, not through `ag_param`: no mask adds to
// these slots, and a function around the reads costs and, on WARP, was too much
// for FXC (the same as Colour grading's table).
fn rr_curves_point(ch: u32, i: u32, p: u32) -> vec2<f32> {
    let v = ag_params[p + 1u + ch * 8u + i / 2u];
    return select(v.xy, v.zw, (i & 1u) == 1u);
}

fn rr_curves_count(ch: u32, p: u32) -> u32 {
    let n = ag_params[p];
    return u32(select(select(select(n.w, n.z, ch == 2u), n.y, ch == 1u), n.x, ch == 0u));
}

fn rr_curves_hermite(x: f32, p1: vec2<f32>, p2: vec2<f32>, m1: f32, m2: f32) -> f32 {
    let dx = p2.x - p1.x;
    if (dx <= 0.0) { return p1.y; }
    let t = (x - p1.x) / dx;
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    return h00 * p1.y + h10 * m1 * dx + h01 * p2.y + h11 * m2 * dx;
}

fn rr_curves_apply(val: f32, ch: u32, count: u32, p: u32) -> f32 {
    if (count < 2u) { return val; }
    let x = val * 255.0;
    let first = rr_curves_point(ch, 0u, p);
    if (x <= first.x) { return first.y / 255.0; }
    let last = rr_curves_point(ch, count - 1u, p);
    if (x >= last.x) { return last.y / 255.0; }
    for (var i = 0u; i < 15u; i = i + 1u) {
        if (i >= count - 1u) { break; }
        let p2 = rr_curves_point(ch, i + 1u, p);
        if (x <= p2.x) {
            let p1 = rr_curves_point(ch, i, p);
            let p0 = rr_curves_point(ch, select(i - 1u, 0u, i == 0u), p);
            let p3 = rr_curves_point(ch, min(count - 1u, i + 2u), p);
            let delta_before = (p1.y - p0.y) / max(0.001, p1.x - p0.x);
            let delta_current = (p2.y - p1.y) / max(0.001, p2.x - p1.x);
            let delta_after = (p3.y - p2.y) / max(0.001, p3.x - p2.x);
            var tangent_at_p1: f32;
            var tangent_at_p2: f32;
            if (i == 0u) { tangent_at_p1 = delta_current; } else {
                if (delta_before * delta_current <= 0.0) { tangent_at_p1 = 0.0; } else { tangent_at_p1 = (delta_before + delta_current) / 2.0; }
            }
            if (i + 1u == count - 1u) { tangent_at_p2 = delta_current; } else {
                if (delta_current * delta_after <= 0.0) { tangent_at_p2 = 0.0; } else { tangent_at_p2 = (delta_current + delta_after) / 2.0; }
            }
            if (delta_current != 0.0) {
                let alpha = tangent_at_p1 / delta_current;
                let beta = tangent_at_p2 / delta_current;
                if (alpha * alpha + beta * beta > 9.0) {
                    let tau = 3.0 / sqrt(alpha * alpha + beta * beta);
                    tangent_at_p1 = tangent_at_p1 * tau;
                    tangent_at_p2 = tangent_at_p2 * tau;
                }
            }
            let result_y = rr_curves_hermite(x, p1, p2, tangent_at_p1, tangent_at_p2);
            return clamp(result_y / 255.0, 0.0, 1.0);
        }
    }
    return last.y / 255.0;
}

fn rr_curves(c: vec3<f32>, px: Px) -> vec3<f32> {
    var rgb = c;
    for (var step = 0u; step < 6u; step = step + 1u) {
        let ch = select(step - 2u, 0u, step < 3u);
        let k = step % 3u;
        let v = rr_curves_apply(select(select(rgb.b, rgb.g, k == 1u), rgb.r, k == 0u), ch, rr_curves_count(ch, px.p), px.p);
        rgb = select(rgb, vec3<f32>(v), vec3<bool>(k == 0u, k == 1u, k == 2u));
    }
    return rgb;
}
"#;
