//! A per-pixel tool that measures the photo once, for `tests/measured.rs`.
//!
//! Its parameter is the picture's mean red times `gain`. The mean is the
//! measurement: it is taken through `Context::measured`, counted each time it
//! is made, and reports `bytes` as what it holds. `depends` is the one
//! setting the measurement reads; `gain` is not, so it can move without a new
//! measurement.

use std::sync::atomic::{AtomicUsize, Ordering};

use argentum_engine::{Context, Field, Masks, Pixel, Section, Stage, Tool};
use serde::{Deserialize, Serialize};

/// How many times a measurement was made, in this test binary.
pub static MADE: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub gain: f32,
    pub depends: f32,
    pub bytes: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gain: 1.0,
            depends: 0.0,
            bytes: 100.0,
        }
    }
}

impl argentum_engine::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("gain").range(0.0, 4.0).step(0.01),
        Field::new("depends").range(0.0, 100.0).step(1.0),
        Field::new("bytes").range(0.0, 1.0e9).step(1.0),
    ];
}

#[derive(Default)]
pub struct AgMeasured;

impl Tool for AgMeasured {
    const ID: &'static str = "ag_measured";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 1,
        detail: false,
        masks: Masks::None,
    });
    type Settings = Settings;

    fn pixel_params(&self, s: &Settings, cx: &Context) -> Option<Vec<[f32; 4]>> {
        let bytes = s.bytes as usize;
        let mean = cx.measured(s.depends.to_bits().into(), |rgb, anchor| {
            MADE.fetch_add(1, Ordering::SeqCst);
            let sum: f32 = rgb.pixels.iter().map(|p| p[0]).sum();
            (
                sum / rgb.pixels.len().max(1) as f32 + anchor.exposure,
                bytes,
            )
        })?;
        Some(vec![[*mean * s.gain, 0.0, 0.0, 0.0]])
    }
}

const WGSL: &str = r#"
fn ag_measured(c: vec3<f32>, px: Px) -> vec3<f32> {
    return c * (1.0 + 0.0 * ag_params[px.p].x);
}
"#;
