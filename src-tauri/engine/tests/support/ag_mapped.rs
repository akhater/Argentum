//! A per-pixel tool that reads a table through `ag_data`, for
//! `tests/pixel_data.rs`.
//!
//! The table is four factors, one for each quadrant of the picture, made once
//! through `Context::measured` and handed to the pass as it is kept. A pixel
//! takes its quadrant's factor, as far as `gain` says (0: not at all).
//! `version` is the one setting the table reads, so it can move without a new
//! table; `extra` makes the tool give more than it declared.

use argentum_engine::{Context, Data, Field, Masks, Pixel, Section, Stage, Tool};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub gain: f32,
    pub version: f32,
    pub extra: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gain: 0.0,
            version: 0.0,
            extra: 0.0,
        }
    }
}

impl argentum_engine::Settings for Settings {
    const VERSION: u32 = 1;
    const FIELDS: &'static [Field] = &[
        Field::new("gain").range(0.0, 1.0).step(0.01),
        Field::new("version").range(0.0, 100.0).step(1.0),
        Field::new("extra").range(0.0, 1.0).step(1.0),
    ];
}

#[derive(Default)]
pub struct AgMapped;

impl Tool for AgMapped {
    const ID: &'static str = "ag_mapped";
    const STAGE: Stage = Stage::Color;
    const SECTION: Section = Section::Color;
    const PIXEL: Option<Pixel> = Some(Pixel {
        wgsl: WGSL,
        params: 1,
        detail: false,
        masks: Masks::None,
        data: 4,
    });
    type Settings = Settings;

    fn pixel_params(&self, s: &Settings, _: &Context) -> Option<Vec<[f32; 4]>> {
        (s.gain > 0.0).then(|| vec![[s.gain, 0.0, 0.0, 0.0]])
    }

    fn pixel_data(&self, s: &Settings, cx: &Context) -> Option<Data> {
        if s.gain <= 0.0 {
            return None;
        }
        let version = s.version;
        let table: Option<Data> = cx.measured(u64::from(version.to_bits()), |_, _| {
            let table = vec![2.0 + version, 3.0, 4.0, 5.0];
            let bytes = table.len() * 4;
            (table, bytes)
        });
        if s.extra > 0.0 {
            return Some(std::sync::Arc::new(vec![0.0; 5]));
        }
        table
    }
}

const WGSL: &str = r#"
fn ag_mapped(c: vec3<f32>, px: Px) -> vec3<f32> {
    let size = textureDimensions(ag_input);
    let quarter = u32(px.coord.x >= size.x / 2u) + 2u * u32(px.coord.y >= size.y / 2u);
    let factor = ag_data(AG_DATA_AT_AG_MAPPED + quarter);
    let gain = ag_param(px.p).x;
    return c * (1.0 + gain * (factor - 1.0));
}
"#;
