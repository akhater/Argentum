//! Today's adjustments JSON as the engine's edit document (DEC-46): the one
//! reader of an edit for each tool the engine has taken over. Exposure only
//! and Saturation and Vibrance for now; `LEFT_OUT` lists the keys of the other registered tools, which
//! each move here in their own step.
//!
//! The unit conversions live here: the app's Exposure slider over
//! `EXPOSURE_SCALE` (a slider unit is 1.25 stops) is the engine's stops, and
//! Saturation and Vibrance are the engine's own slider values, -100 to 100,
//! and Hue is in degrees, as the app's shader takes it.
//!
//! Nothing calls this yet. It takes neither the photo's rule nor its source:
//! Exposure reads neither. The next tool that does adds the parameter.

// Nothing calls this until the engine setting (DEC-46, step 1.2) does.
#![allow(dead_code)]

use argentum_engine::contract::{EDIT_VERSION, EditDocument, ToolEdit};
use argentum_engine::tools::ag_dng_standard::AgDngStandard;
use argentum_engine::tools::ag_exposure::{AgExposure, Settings};
use argentum_engine::tools::dt_saturation_curve::DtSaturationCurve;
use argentum_engine::tools::rm_black_white::RmBlackWhite;
use argentum_engine::tools::rm_blacks::RmBlacks;
use argentum_engine::tools::rm_camera_look::RmCameraLook;
use argentum_engine::tools::rm_color_grade::RmColorGrade;
use argentum_engine::tools::rm_dehaze::RmDehaze;
use argentum_engine::tools::rm_local_tone::RmLocalTone;
use argentum_engine::tools::rm_whites::RmWhites;
use argentum_engine::tools::rr_color_calibration::RrColorCalibration;
use argentum_engine::tools::rr_curves::RrCurves;
use argentum_engine::tools::rr_hsl::RrHsl;
use argentum_engine::tools::rr_hue::RrHue;
use argentum_engine::tools::rr_presence::RrPresence;
use argentum_engine::{Settings as _, Tool};
use serde_json::{Value, json};

use crate::image_processing::{
    BLACKS_SCALE, CALIBRATION_HUE_SCALE, CALIBRATION_SATURATION_SCALE, ColorGradeSettings,
    DEHAZE_SCALE, EXPOSURE_SCALE, GRADING_BALANCE_SCALE, GRADING_BLENDING_SCALE,
    GRADING_LUMINANCE_SCALE, GRADING_SATURATION_SCALE, GlobalAdjustments, HIGHLIGHTS_SCALE,
    HSL_HUE_MULTIPLIER, HSL_LUMINANCE_SCALE, HSL_SATURATION_SCALE, HUE_SCALE, HslColor,
    MaskAdjustments, SATURATION_SCALE, SHADOWS_SCALE, VIBRANCE_SCALE, WHITES_SCALE,
    is_section_visible,
};

/// Keys of the engine's other registered tools, not mapped yet. Moving one
/// here is a line off this list and a mapping below.
pub const LEFT_OUT: &[&str] = &["temperature", "tint", "contrast", "baselineExposure"];

/// The engine's edit for `adjustments`: Exposure, and nothing for a tool at
/// rest, as the engine reads an absent tool.
pub fn edit_of(adjustments: &Value) -> EditDocument {
    let mut doc = EditDocument::new();
    debug_assert_eq!(doc.version, EDIT_VERSION);
    let slider = adjustments["exposure"].as_f64().unwrap_or(0.0) as f32;
    // As `get_val`: Basic's eye off is no exposure.
    if is_section_visible(adjustments, "basic") && slider != 0.0 {
        doc.tools.insert(
            AgExposure::ID.to_string(),
            ToolEdit {
                v: Settings::VERSION,
                settings: [(
                    "exposure_ev".to_string(),
                    json!((slider / EXPOSURE_SCALE) as f64),
                )]
                .into(),
            },
        );
    }
    let slider = |key: &str| adjustments[key].as_f64().unwrap_or(0.0);
    let (saturation, vibrance) = (slider("saturation"), slider("vibrance"));
    // The same eye as Exposure's: they live in Basic.
    if is_section_visible(adjustments, "basic") && (saturation != 0.0 || vibrance != 0.0) {
        doc.tools.insert(
            RrPresence::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rr_presence::Settings as argentum_engine::Settings>::VERSION,
                settings: [
                    ("saturation".to_string(), json!(saturation)),
                    ("vibrance".to_string(), json!(vibrance)),
                ]
                .into(),
            },
        );
    }
    // Muted colours and Vivid colours, under Vibrance in Basic: darktable's saturation
    // curve, its two ends. The pivot and the brilliance keep the tool's defaults.
    let (muted, vivid) = (slider("mutedSaturation"), slider("vividSaturation"));
    if is_section_visible(adjustments, "basic") && (muted != 0.0 || vivid != 0.0) {
        doc.tools.insert(
            DtSaturationCurve::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::dt_saturation_curve::Settings as argentum_engine::Settings>::VERSION,
                settings: [
                    ("muted_saturation".to_string(), json!(muted)),
                    ("vivid_saturation".to_string(), json!(vivid)),
                ]
                .into(),
            },
        );
    }
    // Hue lives in the Color section, its own eye.
    let hue = slider("hue");
    if is_section_visible(adjustments, "color") && hue != 0.0 {
        doc.tools.insert(
            RrHue::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rr_hue::Settings as argentum_engine::Settings>::VERSION,
                settings: [("hue".to_string(), json!(hue))].into(),
            },
        );
    }
    // The HSL panel: the Color section's eye too.
    if is_section_visible(adjustments, "color")
        && let Some(hsl) = adjustments["hsl"].as_object()
    {
        let mut settings = serde_json::Map::new();
        for (key, name) in HSL_BANDS {
            for what in ["hue", "saturation", "luminance"] {
                let v = hsl
                    .get(key)
                    .map_or(0.0, |b| b[what].as_f64().unwrap_or(0.0));
                settings.insert(format!("{name}_{what}"), json!(v));
            }
        }
        if settings.values().any(|v| v.as_f64() != Some(0.0)) {
            doc.tools.insert(
                RrHsl::ID.to_string(),
                ToolEdit {
                    v: <argentum_engine::tools::rr_hsl::Settings as argentum_engine::Settings>::VERSION,
                    settings: settings.into_iter().collect(),
                },
            );
        }
    }
    // Colour calibration: the Color section's eye, global only.
    if is_section_visible(adjustments, "color")
        && let Some(cal) = adjustments["colorCalibration"].as_object()
    {
        let settings: serde_json::Map<String, Value> = CALIBRATION_KEYS
            .iter()
            .map(|(key, name)| {
                let v = cal.get(*key).and_then(Value::as_f64).unwrap_or(0.0);
                (name.to_string(), json!(v))
            })
            .collect();
        if settings.values().any(|v| v.as_f64() != Some(0.0)) {
            doc.tools.insert(
                RrColorCalibration::ID.to_string(),
                ToolEdit {
                    v: <argentum_engine::tools::rr_color_calibration::Settings as argentum_engine::Settings>::VERSION,
                    settings: settings.into_iter().collect(),
                },
            );
        }
    }
    // Blacks, in Basic: the sign is the sum's, so a positive slider is carried too.
    // `blacksModel` is the rule the photo's edit was made under (`ag_local_tone.blacks`:
    // 1 the rule, 2 with the white roll); an edit before the rule has none and keeps
    // RapidRAW's own Blacks.
    let blacks = slider("blacks");
    if is_section_visible(adjustments, "basic")
        && blacks != 0.0
        && let Some(model) = match adjustments["blacksModel"].as_u64() {
            Some(1) => Some("rule"),
            Some(2) => Some("rolled"),
            _ => None,
        }
    {
        doc.tools.insert(
            RmBlacks::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rm_blacks::Settings as argentum_engine::Settings>::VERSION,
                settings: [
                    ("blacks".to_string(), json!(blacks)),
                    ("model".to_string(), json!(model)),
                ]
                .into(),
            },
        );
    }
    // Whites likewise: positive Whites by the rule is the tool's, on RAWs (`whitesRule` 1);
    // `whitesWhite` is where the rendering reaches white, the table's.
    let whites = slider("whites");
    if is_section_visible(adjustments, "basic")
        && whites != 0.0
        && adjustments["whitesRule"].as_u64() == Some(1)
    {
        doc.tools.insert(
            RmWhites::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rm_whites::Settings as argentum_engine::Settings>::VERSION,
                settings: [
                    ("whites".to_string(), json!(whites)),
                    (
                        "white".to_string(),
                        json!(adjustments["whitesWhite"].as_f64().unwrap_or(1.0)),
                    ),
                ]
                .into(),
            },
        );
    }
    // Dehaze: by RAWmakase's model when the edit was made under it (`dehazeRule` 1), on the
    // photo's kind (`dehazeRendered`: a JPEG, PNG or TIFF has its own tables).
    let dehaze = slider("dehaze");
    if is_section_visible(adjustments, "basic")
        && dehaze != 0.0
        && adjustments["dehazeRule"].as_u64() == Some(1)
    {
        let kind = if adjustments["dehazeRendered"].as_bool() == Some(true) {
            "rendered"
        } else {
            "raw"
        };
        doc.tools.insert(
            RmDehaze::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rm_dehaze::Settings as argentum_engine::Settings>::VERSION,
                settings: [
                    ("dehaze".to_string(), json!(dehaze)),
                    ("kind".to_string(), json!(kind)),
                ]
                .into(),
            },
        );
    }
    // Black & white, in the Color section (`agBlackWhite`, mods/black_white.rs): the bands
    // as the panel holds them, -100 to 100.
    if is_section_visible(adjustments, "color")
        && adjustments["agBlackWhite"]["enabled"].as_bool() == Some(true)
    {
        let block = &adjustments["agBlackWhite"];
        let mut settings = serde_json::Map::new();
        settings.insert("enabled".to_string(), json!(true));
        for band in crate::mods::black_white::BANDS {
            settings.insert(band.to_string(), json!(block[band].as_f64().unwrap_or(0.0)));
        }
        doc.tools.insert(
            RmBlackWhite::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rm_black_white::Settings as argentum_engine::Settings>::VERSION,
                settings: settings.into_iter().collect(),
            },
        );
    }
    // Curves, in the Curves section: as the shader takes them (a straight line is none, more
    // points than it holds are thinned: `shader_curve`).
    if is_section_visible(adjustments, "curves") {
        let curve = |name: &str| {
            let points = adjustments["curves"][name]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let (points, count) = crate::image_processing::shader_curve(points);
            (points.map(|p| [p.x(), p.y()]), count)
        };
        let all = ["luma", "red", "green", "blue"].map(curve);
        if let Some(edit) = curves_edit(all.map(|(p, _)| p), all.map(|(_, n)| n)) {
            doc.tools.insert(RrCurves::ID.to_string(), edit);
        }
    }
    // The RAW rendering, as the render resolved it (`agRendering`): the tone stage's.
    for (tool, edit) in rendering_edits(&adjustments["agRendering"]) {
        doc.tools.insert(tool.to_string(), edit);
    }
    // Colour grading, in the Color section: a block Lightroom's rule grades
    // (`agLightroom` 1, mods/color_grade.rs); one saved before keeps RapidRAW's own.
    if is_section_visible(adjustments, "color")
        && let Some(block) = adjustments["colorGrading"].as_object()
        && block.get("agLightroom").and_then(Value::as_f64) == Some(1.0)
    {
        let num = |v: &Value, key: &str| v[key].as_f64().unwrap_or(0.0);
        let mut settings = serde_json::Map::new();
        for (key, name) in GRADING_WHEELS {
            let wheel = block.get(key).cloned().unwrap_or_default();
            for what in ["hue", "saturation", "luminance"] {
                settings.insert(format!("{name}_{what}"), json!(num(&wheel, what)));
            }
        }
        let blending = block
            .get("blending")
            .and_then(Value::as_f64)
            .unwrap_or(50.0);
        settings.insert("blending".to_string(), json!(blending));
        settings.insert(
            "balance".to_string(),
            json!(block.get("balance").and_then(Value::as_f64).unwrap_or(0.0)),
        );
        doc.tools.insert(
            RmColorGrade::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rm_color_grade::Settings as argentum_engine::Settings>::VERSION,
                settings: settings.into_iter().collect(),
            },
        );
    }
    // Shadows and Highlights: by RAWmakase's rule when the edit was made under it (`tonesRule`
    // 1), the fit it was made under (`tonesModel` 1 for v0.11.0's) and on the photo's kind.
    let (shadows, highlights) = (slider("shadows"), slider("highlights"));
    if is_section_visible(adjustments, "basic")
        && (shadows != 0.0 || highlights != 0.0)
        && adjustments["tonesRule"].as_u64() == Some(1)
    {
        let kind = if adjustments["dehazeRendered"].as_bool() == Some(true) {
            "rendered"
        } else {
            "raw"
        };
        let model = if adjustments["tonesModel"].as_u64() == Some(1) {
            "v0_11"
        } else {
            "skies"
        };
        doc.tools.insert(
            RmLocalTone::ID.to_string(),
            ToolEdit {
                v: <argentum_engine::tools::rm_local_tone::Settings as argentum_engine::Settings>::VERSION,
                settings: [
                    ("shadows".to_string(), json!(shadows)),
                    ("highlights".to_string(), json!(highlights)),
                    ("model".to_string(), json!(model)),
                    ("kind".to_string(), json!(kind)),
                ]
                .into(),
            },
        );
    }
    doc
}

/// The Curves tool's edit for curves as the shader takes them (the points of luma, red, green
/// and blue, and how many of each to use); `None` when every curve is straight.
pub fn curves_edit(points: [[[f32; 2]; 16]; 4], counts: [u32; 4]) -> Option<ToolEdit> {
    if counts.iter().all(|n| *n < 2) {
        return None;
    }
    let mut settings = serde_json::Map::new();
    for (c, name) in ["luma", "red", "green", "blue"].into_iter().enumerate() {
        settings.insert(format!("{name}_count"), json!(counts[c]));
        for (i, p) in points[c].iter().enumerate().take(counts[c] as usize) {
            settings.insert(format!("{name}_x{}", i + 1), json!(p[0] as f64));
            settings.insert(format!("{name}_y{}", i + 1), json!(p[1] as f64));
        }
    }
    Some(ToolEdit {
        v: <argentum_engine::tools::rr_curves::Settings as argentum_engine::Settings>::VERSION,
        settings: settings.into_iter().collect(),
    })
}

/// The grading's wheels: the key in the adjustments, the engine's name.
const GRADING_WHEELS: [(&str, &str); 4] = [
    ("shadows", "shadows"),
    ("midtones", "midtones"),
    ("highlights", "highlights"),
    ("global", "global"),
];

/// Colour calibration's sliders: the key in the adjustments, the engine's
/// name, in the order of the shader's settings.
const CALIBRATION_KEYS: [(&str, &str); 7] = [
    ("shadowsTint", "shadows_tint"),
    ("redHue", "red_hue"),
    ("redSaturation", "red_saturation"),
    ("greenHue", "green_hue"),
    ("greenSaturation", "green_saturation"),
    ("blueHue", "blue_hue"),
    ("blueSaturation", "blue_saturation"),
];

/// The app's HSL bands: the key in the adjustments, the engine's name.
const HSL_BANDS: [(&str, &str); 8] = [
    ("reds", "red"),
    ("oranges", "orange"),
    ("yellows", "yellow"),
    ("greens", "green"),
    ("aquas", "aqua"),
    ("blues", "blue"),
    ("purples", "purple"),
    ("magentas", "magenta"),
];

/// The edit for values the render has already resolved: Exposure in stops,
/// Saturation and Vibrance as the shader takes them. A section's eye and the
/// mods' own changes are in those numbers, so this maps no visibility; it
/// puts the numbers back on the sliders and hands them to `edit_of`, so a
/// tool has one mapping.
pub fn edit_of_resolved(resolved: &Resolved) -> EditDocument {
    let mut doc = edit_of(&json!({
        "exposure": (resolved.exposure * EXPOSURE_SCALE) as f64,
        "saturation": (resolved.saturation * SATURATION_SCALE) as f64,
        "vibrance": (resolved.vibrance * VIBRANCE_SCALE) as f64,
        "mutedSaturation": resolved.muted_saturation as f64,
        "vividSaturation": resolved.vivid_saturation as f64,
        "hue": (resolved.hue * HUE_SCALE) as f64,
        "hsl": resolved.hsl_sliders(),
        "colorCalibration": resolved.calibration_sliders(),
        "blacks": (resolved.blacks * BLACKS_SCALE) as f64,
        "blacksModel": resolved.blacks_model,
        "whites": (resolved.whites * WHITES_SCALE) as f64,
        "whitesRule": resolved.whites_rule,
        "whitesWhite": resolved.white,
        "dehaze": (resolved.dehaze * DEHAZE_SCALE) as f64,
        "dehazeRule": resolved.dehaze_rule,
        "dehazeRendered": resolved.rendered,
        "colorGrading": resolved.grading_block(),
        "shadows": (resolved.shadows * SHADOWS_SCALE) as f64,
        "highlights": (resolved.highlights * HIGHLIGHTS_SCALE) as f64,
        "tonesRule": resolved.tones_rule,
        "tonesModel": resolved.tones_model,
        "agBlackWhite": resolved.black_white_block(),
        "agRendering": resolved.rendering_block(),
    }));
    if let Some(edit) = curves_edit(resolved.curve_points, resolved.curve_counts) {
        doc.tools.insert(RrCurves::ID.to_string(), edit);
    }
    doc
}

/// The RAW rendering of a photo as the tone stage draws it: DNG Standard (mode 3), Linear (4),
/// or Camera Look and the film looks (5), which are DNG Standard with a look on it. The
/// offset is read back from the curve the edit holds (`dng_standard::offset_of`), as the
/// app reads it for a film look's input, so the tool draws the same curve. The other modes
/// (Base Curve, Auto-Matched) are a curve on each channel and stay the shader's.
pub fn rendering_edits(block: &Value) -> Vec<(&'static str, ToolEdit)> {
    // A mask has no rendering of its own, and nothing says one of an unresolved value.
    let Some(mode) = block["mode"].as_u64().map(|m| m as u32) else {
        return Vec::new();
    };
    let points: Vec<crate::mods::raw_tone::ToneCurvePoint> = block["points"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|p| {
                    Some(crate::mods::raw_tone::ToneCurvePoint {
                        x: p[0].as_f64()? as f32,
                        y: p[1].as_f64()? as f32,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let look_number = block["look"].as_u64().unwrap_or(0) as u32;
    // The tool is on by default (it is the app's rendering), so a photo with another
    // rendering says so.
    if !(3..=5).contains(&mode) || points.len() < 2 {
        let mut off = serde_json::Map::new();
        off.insert("enabled".into(), json!(false));
        return vec![(
            AgDngStandard::ID,
            ToolEdit {
                v: <argentum_engine::tools::ag_dng_standard::Settings as argentum_engine::Settings>::VERSION,
                settings: off.into_iter().collect(),
            },
        )];
    }
    let linear = mode == 4;
    let version = |v: u32| v;
    let mut out = Vec::new();
    let mut standard = serde_json::Map::new();
    standard.insert("enabled".into(), json!(true));
    standard.insert("linear".into(), json!(linear));
    if let Some(ev) = crate::mods::dng_standard::offset_of(&points, linear) {
        standard.insert("baseline_exposure_ev".into(), json!(ev as f64));
    }
    out.push((
        AgDngStandard::ID,
        ToolEdit {
            v: version(<argentum_engine::tools::ag_dng_standard::Settings as argentum_engine::Settings>::VERSION),
            settings: standard.into_iter().collect(),
        },
    ));
    if mode == 5 && look_number != 0 {
        let mut look = serde_json::Map::new();
        match crate::mods::fuji_ish::index_of(look_number) {
            Some(film) => look.insert("film_look".into(), json!(film)),
            None => look.insert("fitted".into(), json!(true)),
        };
        out.push((
            RmCameraLook::ID,
            ToolEdit {
                v: <argentum_engine::tools::rm_camera_look::Settings as argentum_engine::Settings>::VERSION,
                settings: look.into_iter().collect(),
            },
        ));
    }
    out
}

/// The resolved values of the tools the engine has taken over, as the render
/// holds them: one struct for the global adjustments and for a mask's, so a
/// tool joining the app adds a field and its mapping here, and nothing in
/// `engine_params`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Resolved {
    /// Exposure in stops.
    pub exposure: f32,
    /// Saturation and Vibrance as the shader takes them.
    pub saturation: f32,
    pub vibrance: f32,
    /// Muted colours and Vivid colours, in slider units. The photo's only: a mask has none.
    pub muted_saturation: f32,
    pub vivid_saturation: f32,
    /// Hue in degrees.
    pub hue: f32,
    /// The HSL panel's eight bands, each hue, saturation, luminance, as the
    /// shader takes them.
    pub hsl: [[f32; 3]; 8],
    /// Colour calibration, in `CALIBRATION_KEYS`' order, as the shader takes
    /// it. Global only: a mask has none.
    pub calibration: [f32; 7],
    /// Blacks as the shader takes it (the slider over `BLACKS_SCALE`), and the rule
    /// the edit was made under: `ag_local_tone.blacks`, 0 for none. The rule is the
    /// render's, a mask's included (`Resolved::under`).
    pub blacks: f32,
    pub blacks_model: u32,
    /// Whites as the shader takes it, whether the rule takes it (`ag_local_tone.whites`,
    /// 0 for none) and where the rendering reaches white (`whites::rendering_white`):
    /// the render's, a mask's included.
    pub whites: f32,
    pub whites_rule: u32,
    pub white: f32,
    /// Dehaze as the shader takes it, whether the model takes it (`ag_local_tone.dehaze`) and
    /// whether the photo is a rendered file: the render's, a mask's included.
    pub dehaze: f32,
    pub dehaze_rule: u32,
    pub rendered: bool,
    /// Colour grading in the panel's units: hue, saturation, luminance of the
    /// shadows, midtones, highlights and global wheels, then Blending and
    /// Balance; and whether the block is Lightroom's (`ag_grade`, a mask's bit
    /// is the render's: `Resolved::marked`).
    pub grading: [f32; 14],
    pub graded: bool,
    /// Shadows and Highlights as the shader takes them (a mask's through Camera Raw's mask
    /// curve when the edit was made under it: `Resolved::under`), whether the rule takes them
    /// (`ag_local_tone.on`) and the fit the edit was made under (`fit_v0_11`).
    pub shadows: f32,
    pub highlights: f32,
    pub tones_rule: u32,
    pub tones_model: u32,
    /// Black & white: whether the photo is, and each band over 100 (`ag_black_white`).
    /// The photo's only: a mask carries none.
    pub black_white: bool,
    pub black_white_mix: [f32; 8],
    /// The Curves panel's curves as the shader takes them: luma, red, green, blue, each its
    /// points and how many it uses (0 for a straight line). A mask's own are its.
    pub curve_points: [[[f32; 2]; 16]; 4],
    pub curve_counts: [u32; 4],
    /// The RAW rendering: the tone stage's mode (0 is RapidRAW's own, 1 to 5 as
    /// `raw_tone::mode_index`), the photo's tone curve, how many points it holds, and the
    /// number of the look on it (`camera_look::Params::look`). The photo's only: `None` for
    /// a mask.
    pub tone_mode: Option<u32>,
    pub tone_points: [[f32; 2]; 16],
    pub tone_count: u32,
    pub look: u32,
}

impl Resolved {
    /// A mask's values under the render's rules for Blacks and Whites.
    pub fn under(mut self, global: &GlobalAdjustments) -> Self {
        self.blacks_model = global.ag_local_tone.blacks;
        self.whites_rule = global.ag_local_tone.whites;
        self.white = crate::mods::whites::rendering_white(global);
        self.dehaze_rule = global.ag_local_tone.dehaze;
        self.rendered = global.is_raw_image == 0;
        self.tones_rule = global.ag_local_tone.on;
        self.tones_model = global.ag_local_tone.fit_v0_11;
        if global.ag_local_tone.mask_tone != 0 {
            let through = |v: f32| crate::mods::local_tone::mask_tone(v * 1.2) / 1.2;
            self.shadows = through(self.shadows);
            self.highlights = through(self.highlights);
        }
        self
    }

    /// The rendering back as the adjustments' `agRendering`: the stage's mode, the photo's curve
    /// (its first `tone_count` points) and the look's number; null for a mask.
    pub fn rendering_block(&self) -> Value {
        let Some(mode) = self.tone_mode else {
            return Value::Null;
        };
        let points: Vec<Value> = self.tone_points[..(self.tone_count as usize).min(16)]
            .iter()
            .map(|[x, y]| json!([*x as f64, *y as f64]))
            .collect();
        json!({ "mode": mode, "points": points, "look": self.look })
    }

    /// The treatment back as the adjustments' `agBlackWhite`; null in colour.
    fn black_white_block(&self) -> Value {
        if !self.black_white {
            return Value::Null;
        }
        let mut block = serde_json::Map::new();
        block.insert("enabled".to_string(), json!(true));
        for (band, v) in crate::mods::black_white::BANDS
            .iter()
            .zip(self.black_white_mix)
        {
            block.insert(band.to_string(), json!((v * 100.0) as f64));
        }
        Value::Object(block)
    }

    /// A mask's block, graded by the rule when the render marks it so.
    pub fn marked(mut self, graded: bool) -> Self {
        self.graded = graded;
        self
    }

    /// The grading back as the adjustments' `colorGrading` block; null for a
    /// block RapidRAW's own grading renders.
    fn grading_block(&self) -> Value {
        if !self.graded {
            return Value::Null;
        }
        let g = &self.grading;
        let wheel = |i: usize| json!({ "hue": g[i] as f64, "saturation": g[i + 1] as f64, "luminance": g[i + 2] as f64 });
        json!({
            "agLightroom": 1,
            "shadows": wheel(0), "midtones": wheel(3), "highlights": wheel(6), "global": wheel(9),
            "blending": g[12] as f64, "balance": g[13] as f64,
        })
    }

    /// Calibration back on its sliders: hues and tint over 400, saturations over 120.
    fn calibration_sliders(&self) -> Value {
        let scale = |i: usize| {
            if CALIBRATION_KEYS[i].0.ends_with("Saturation") {
                CALIBRATION_SATURATION_SCALE
            } else {
                CALIBRATION_HUE_SCALE
            }
        };
        Value::Object(
            CALIBRATION_KEYS
                .iter()
                .enumerate()
                .map(|(i, (key, _))| {
                    (
                        key.to_string(),
                        json!((self.calibration[i] * scale(i)) as f64),
                    )
                })
                .collect(),
        )
    }

    /// The bands back on the panel's sliders, as the adjustments hold them.
    fn hsl_sliders(&self) -> Value {
        let bands = HSL_BANDS
            .iter()
            .zip(&self.hsl)
            .map(|((key, _), [h, s, l])| {
                (
                    key.to_string(),
                    json!({
                        "hue": (h / HSL_HUE_MULTIPLIER) as f64,
                        "saturation": (s * HSL_SATURATION_SCALE) as f64,
                        "luminance": (l * HSL_LUMINANCE_SCALE) as f64,
                    }),
                )
            });
        Value::Object(bands.collect())
    }
}

/// A block's grading in the panel's units, from the shader's uniforms.
fn grading_of(regions: [ColorGradeSettings; 4], blending: f32, balance: f32) -> [f32; 14] {
    let mut out = [0.0; 14];
    for (i, r) in regions.iter().enumerate() {
        out[i * 3] = r.hue;
        out[i * 3 + 1] = r.saturation * GRADING_SATURATION_SCALE;
        out[i * 3 + 2] = r.luminance * GRADING_LUMINANCE_SCALE;
    }
    out[12] = blending * GRADING_BLENDING_SCALE;
    out[13] = balance * GRADING_BALANCE_SCALE;
    out
}

fn curve_points_of(curves: [&[crate::image_processing::Point; 16]; 4]) -> [[[f32; 2]; 16]; 4] {
    curves.map(|c| c.map(|p| [p.x(), p.y()]))
}

fn hsl_of(bands: &[HslColor; 8]) -> [[f32; 3]; 8] {
    bands.map(|b| [b.hue, b.saturation, b.luminance])
}

impl From<&GlobalAdjustments> for Resolved {
    fn from(g: &GlobalAdjustments) -> Self {
        Self {
            exposure: g.exposure,
            saturation: g.saturation,
            vibrance: g.vibrance,
            muted_saturation: g.ag_muted_saturation,
            vivid_saturation: g.ag_vivid_saturation,
            hue: g.hue,
            hsl: hsl_of(&g.hsl),
            calibration: {
                let c = &g.color_calibration;
                [
                    c.shadows_tint,
                    c.red_hue,
                    c.red_saturation,
                    c.green_hue,
                    c.green_saturation,
                    c.blue_hue,
                    c.blue_saturation,
                ]
            },
            blacks: g.blacks,
            blacks_model: g.ag_local_tone.blacks,
            whites: g.whites,
            whites_rule: g.ag_local_tone.whites,
            white: if g.ag_local_tone.whites != 0 {
                crate::mods::whites::rendering_white(g)
            } else {
                1.0
            },
            dehaze: g.dehaze,
            dehaze_rule: g.ag_local_tone.dehaze,
            rendered: g.is_raw_image == 0,
            grading: grading_of(
                [
                    g.color_grading_shadows,
                    g.color_grading_midtones,
                    g.color_grading_highlights,
                    g.color_grading_global,
                ],
                g.color_grading_blending,
                g.color_grading_balance,
            ),
            graded: g.ag_grade.global != 0,
            shadows: g.shadows,
            highlights: g.highlights,
            tones_rule: g.ag_local_tone.on,
            tones_model: g.ag_local_tone.fit_v0_11,
            black_white: g.ag_black_white.is_on(),
            black_white_mix: g.ag_black_white.mix,
            curve_points: curve_points_of([
                &g.luma_curve,
                &g.red_curve,
                &g.green_curve,
                &g.blue_curve,
            ]),
            curve_counts: [
                g.luma_curve_count,
                g.red_curve_count,
                g.green_curve_count,
                g.blue_curve_count,
            ],
            tone_mode: Some(if g.is_raw_image == 1 {
                g.raw_tone_mode
            } else {
                0
            }),
            tone_points: g.raw_tone_curve.map(|p| [p.x(), p.y()]),
            tone_count: g.raw_tone_curve_count,
            look: g.ag_camera_look.look,
        }
    }
}

impl From<&MaskAdjustments> for Resolved {
    fn from(m: &MaskAdjustments) -> Self {
        Self {
            exposure: m.exposure,
            saturation: m.saturation,
            vibrance: m.vibrance,
            muted_saturation: 0.0,
            vivid_saturation: 0.0,
            hue: m.hue,
            hsl: hsl_of(&m.hsl),
            calibration: [0.0; 7],
            blacks: m.blacks,
            blacks_model: 0,
            whites: m.whites,
            whites_rule: 0,
            white: 1.0,
            dehaze: m.dehaze,
            dehaze_rule: 0,
            rendered: false,
            grading: grading_of(
                [
                    m.color_grading_shadows,
                    m.color_grading_midtones,
                    m.color_grading_highlights,
                    m.color_grading_global,
                ],
                m.color_grading_blending,
                m.color_grading_balance,
            ),
            graded: false,
            shadows: m.shadows,
            highlights: m.highlights,
            tones_rule: 0,
            tones_model: 0,
            black_white: false,
            black_white_mix: [0.0; 8],
            curve_points: curve_points_of([
                &m.luma_curve,
                &m.red_curve,
                &m.green_curve,
                &m.blue_curve,
            ]),
            curve_counts: [
                m.luma_curve_count,
                m.red_curve_count,
                m.green_curve_count,
                m.blue_curve_count,
            ],
            tone_mode: None,
            tone_points: [[0.0; 2]; 16],
            tone_count: 0,
            look: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::compat_corpus::{edits_of, read, releases};
    use argentum_engine::contract::EditPatch;
    use argentum_engine::standard;

    /// The engine's exposure for `doc`, in EV, as the pipeline reads it.
    fn ev_of(doc: &EditDocument) -> f64 {
        let registry = standard();
        let merged = registry
            .merge(
                doc,
                &EditPatch::default(),
                &registry.default_edit().unwrap(),
            )
            .unwrap();
        merged.tools["ag_exposure"].settings["exposure_ev"]
            .as_f64()
            .unwrap()
    }

    #[test]
    fn every_stored_edit_maps_and_reads_back_in_stops() {
        let mut seen = 0;
        for release in releases() {
            let metadata: crate::image_processing::ImageMetadata =
                serde_json::from_str(&read(&release, "photo.agdata")).unwrap();
            for (name, adjustments) in edits_of(&metadata) {
                let doc = edit_of(adjustments);
                let slider = adjustments["exposure"].as_f64().unwrap_or(0.0) as f32;
                let want = if is_section_visible(adjustments, "basic") {
                    (slider / EXPOSURE_SCALE) as f64
                } else {
                    0.0
                };
                // The engine keeps stops within its own range.
                let got = ev_of(&doc);
                assert!(
                    (got - want).abs() < 1e-6,
                    "{release} {name}: {got} vs {want}"
                );
                seen += 1;
            }
        }
        assert!(seen >= 20, "the corpus has edits: {seen}");
    }

    #[test]
    fn a_slider_unit_is_one_and_a_quarter_stops() {
        let doc = edit_of(&json!({ "exposure": 0.8 }));
        assert_eq!(doc.tools["ag_exposure"].settings["exposure_ev"], json!(1.0));
        assert_eq!(ev_of(&edit_of(&json!({ "exposure": -2.0 }))), -2.5);
    }

    /// The app's Exposure slider reaches 5 (Basic.tsx): its ends are not clamped.
    #[test]
    fn the_sliders_ends_are_not_clamped() {
        for (slider, ev) in [(-5.0, -6.25), (5.0, 6.25)] {
            assert_eq!(ev_of(&edit_of(&json!({ "exposure": slider }))), ev);
        }
        assert_eq!(argentum_engine::tools::ag_exposure::MAX_EV, 6.25);
    }

    #[test]
    fn no_exposure_is_an_empty_edit() {
        for adjustments in [
            json!({}),
            json!({ "exposure": 0.0, "contrast": 20 }),
            json!({ "exposure": 1.5, "sectionVisibility": { "basic": false } }),
        ] {
            assert!(edit_of(&adjustments).tools.is_empty(), "{adjustments}");
        }
        assert_eq!(ev_of(&edit_of(&json!({}))), 0.0);
    }

    #[test]
    fn what_is_left_out_is_not_taken() {
        for taken in [
            "exposure",
            "saturation",
            "vibrance",
            "hue",
            "hsl",
            "colorCalibration",
        ] {
            assert!(!LEFT_OUT.contains(&taken));
        }
        let doc = edit_of(&json!({ "exposure": 0.4, "contrast": 30, "tint": 5 }));
        assert_eq!(doc.tools.keys().collect::<Vec<_>>(), ["ag_exposure"]);
    }

    /// Muted colours and Vivid colours: the saturation curve's two ends, under Basic's eye,
    /// with the pivot and the brilliance left to the tool's defaults.
    #[test]
    fn muted_and_vivid_colours_are_the_saturation_curve_in_basic() {
        let doc = edit_of(&json!({ "mutedSaturation": 35, "vividSaturation": -60 }));
        assert_eq!(
            doc.tools.keys().collect::<Vec<_>>(),
            ["dt_saturation_curve"]
        );
        let settings = &doc.tools["dt_saturation_curve"].settings;
        assert_eq!(settings["muted_saturation"], json!(35.0));
        assert_eq!(settings["vivid_saturation"], json!(-60.0));
        assert_eq!(settings.len(), 2, "no pivot, no brilliance: {settings:?}");
        // The engine reads it, and one slider alone is enough.
        let registry = standard();
        registry
            .merge(
                &edit_of(&json!({ "vividSaturation": -100 })),
                &EditPatch::default(),
                &registry.default_edit().unwrap(),
            )
            .unwrap();
        for rest in [
            json!({ "mutedSaturation": 0, "vividSaturation": 0.0 }),
            json!({ "vividSaturation": -40, "sectionVisibility": { "basic": false } }),
        ] {
            assert!(edit_of(&rest).tools.is_empty(), "{rest}");
        }
    }

    /// From the edit's keys to the render's values and back to the tool: an edit saved before
    /// the sliders has neither key and gets no tool, Basic's eye and B&W leave them out, and a
    /// mask has none.
    #[test]
    fn the_two_sliders_reach_the_render_only_when_set() {
        let global = |edit: Value| {
            crate::image_processing::get_all_adjustments_from_json(
                &edit,
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            )
            .global
        };
        let curve_of = |g: &GlobalAdjustments| {
            edit_of_resolved(&Resolved::from(g))
                .tools
                .get("dt_saturation_curve")
                .map(|t| {
                    (
                        t.settings["muted_saturation"].as_f64().unwrap(),
                        t.settings["vivid_saturation"].as_f64().unwrap(),
                    )
                })
        };
        let set = global(json!({ "mutedSaturation": 35, "vividSaturation": -60 }));
        assert_eq!(curve_of(&set), Some((35.0, -60.0)));
        for (what, edit) in [
            (
                "an edit saved before the sliders",
                json!({ "exposure": 0.5, "vibrance": 20 }),
            ),
            (
                "both at 0",
                json!({ "mutedSaturation": 0, "vividSaturation": 0 }),
            ),
            (
                "Basic's eye closed",
                json!({ "vividSaturation": -60, "sectionVisibility": { "basic": false } }),
            ),
            (
                "black & white",
                json!({ "vividSaturation": -60, "agBlackWhite": { "enabled": true } }),
            ),
        ] {
            let g = global(edit);
            assert_eq!(
                (g.ag_muted_saturation, g.ag_vivid_saturation),
                (0.0, 0.0),
                "{what}"
            );
            assert_eq!(curve_of(&g), None, "{what}");
        }
        let mask = Resolved::from(&MaskAdjustments::default());
        assert_eq!((mask.muted_saturation, mask.vivid_saturation), (0.0, 0.0));
    }

    #[test]
    fn saturation_and_vibrance_are_one_tool_in_basic() {
        let doc = edit_of(&json!({ "saturation": 40, "vibrance": -25 }));
        assert_eq!(doc.tools.keys().collect::<Vec<_>>(), ["rr_presence"]);
        let settings = &doc.tools["rr_presence"].settings;
        assert_eq!(settings["saturation"], json!(40.0));
        assert_eq!(settings["vibrance"], json!(-25.0));
        for rest in [
            json!({ "saturation": 0, "vibrance": 0.0 }),
            json!({ "saturation": 50, "sectionVisibility": { "basic": false } }),
        ] {
            assert!(edit_of(&rest).tools.is_empty(), "{rest}");
        }
    }

    #[test]
    fn hue_is_one_tool_in_color() {
        let doc = edit_of(&json!({ "hue": -45 }));
        assert_eq!(doc.tools.keys().collect::<Vec<_>>(), ["rr_hue"]);
        assert_eq!(doc.tools["rr_hue"].settings["hue"], json!(-45.0));
        for rest in [
            json!({ "hue": 0 }),
            json!({ "hue": 50, "sectionVisibility": { "color": false } }),
        ] {
            assert!(edit_of(&rest).tools.is_empty(), "{rest}");
        }
        // Basic's eye is not Hue's.
        assert!(
            !edit_of(&json!({ "hue": 50, "sectionVisibility": { "basic": false } }))
                .tools
                .is_empty()
        );
    }

    #[test]
    fn calibration_is_one_tool_in_color() {
        let doc = edit_of(&json!({ "colorCalibration": { "greenHue": 20, "shadowsTint": -10 } }));
        assert_eq!(
            doc.tools.keys().collect::<Vec<_>>(),
            ["rr_color_calibration"]
        );
        let settings = &doc.tools["rr_color_calibration"].settings;
        assert_eq!(settings["green_hue"], json!(20.0));
        assert_eq!(settings["shadows_tint"], json!(-10.0));
        assert_eq!(settings["red_hue"], json!(0.0));
        for rest in [
            json!({ "colorCalibration": {} }),
            json!({ "colorCalibration": { "redHue": 0 } }),
            json!({ "colorCalibration": { "redHue": 5 }, "sectionVisibility": { "color": false } }),
        ] {
            assert!(edit_of(&rest).tools.is_empty(), "{rest}");
        }
    }

    #[test]
    fn grading_is_one_tool_in_color_for_a_block_the_rule_grades() {
        let block = json!({
            "agLightroom": 1, "blending": 65, "balance": -15,
            "shadows": { "hue": 220, "saturation": 21, "luminance": 4 },
            "global": { "hue": 40, "saturation": 12, "luminance": -5 },
        });
        let doc = edit_of(&json!({ "colorGrading": block }));
        assert_eq!(doc.tools.keys().collect::<Vec<_>>(), ["rm_color_grade"]);
        let settings = &doc.tools["rm_color_grade"].settings;
        assert_eq!(settings["shadows_hue"], json!(220.0));
        assert_eq!(settings["global_luminance"], json!(-5.0));
        assert_eq!(settings["midtones_hue"], json!(0.0));
        assert_eq!(settings["blending"], json!(65.0));
        assert_eq!(settings["balance"], json!(-15.0));
        // A block saved before the rule keeps RapidRAW's; the Color eye off is no grading.
        for rest in [
            json!({ "colorGrading": { "shadows": { "hue": 220, "saturation": 21 } } }),
            json!({ "colorGrading": { "agLightroom": 0, "global": { "saturation": 9 } } }),
            json!({ "colorGrading": block, "sectionVisibility": { "color": false } }),
        ] {
            assert!(edit_of(&rest).tools.is_empty(), "{rest}");
        }
    }

    /// What the render resolves from the uniforms maps to what the sliders do.
    #[test]
    fn a_resolved_grading_is_the_blocks_sliders() {
        let block = json!({
            "agLightroom": 1, "blending": 65, "balance": -15,
            "shadows": { "hue": 220, "saturation": 21, "luminance": 4 },
            "midtones": { "hue": 200, "saturation": 9, "luminance": -3 },
            "highlights": { "hue": 55, "saturation": 18, "luminance": 6 },
            "global": { "hue": 40, "saturation": 12, "luminance": -5 },
        });
        let all = crate::image_processing::get_all_adjustments_from_json(
            &json!({ "colorGrading": block }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        let resolved = Resolved::from(&all.global);
        assert!(resolved.graded);
        let want = edit_of(&json!({ "colorGrading": block })).tools["rm_color_grade"]
            .settings
            .clone();
        let got = edit_of_resolved(&resolved).tools["rm_color_grade"]
            .settings
            .clone();
        assert_eq!(got.len(), want.len());
        for (key, w) in &want {
            let (g, w) = (got[key].as_f64().unwrap(), w.as_f64().unwrap());
            assert!((g - w).abs() < 1e-4, "{key}: {g} vs {w}");
        }
        // Not marked: the engine has none, whatever the uniforms hold.
        let unmarked = Resolved {
            graded: false,
            ..resolved
        };
        assert!(
            !edit_of_resolved(&unmarked)
                .tools
                .contains_key("rm_color_grade")
        );
    }

    #[test]
    fn the_hsl_panel_is_one_tool_in_color() {
        let doc = edit_of(&json!({ "hsl": { "blues": { "hue": 20, "luminance": -30 } } }));
        assert_eq!(doc.tools.keys().collect::<Vec<_>>(), ["rr_hsl"]);
        let settings = &doc.tools["rr_hsl"].settings;
        assert_eq!(settings["blue_hue"], json!(20.0));
        assert_eq!(settings["blue_luminance"], json!(-30.0));
        assert_eq!(settings["blue_saturation"], json!(0.0));
        for rest in [
            json!({ "hsl": {} }),
            json!({ "hsl": { "reds": { "hue": 0 } } }),
            json!({ "hsl": { "reds": { "hue": 5 } }, "sectionVisibility": { "color": false } }),
        ] {
            assert!(edit_of(&rest).tools.is_empty(), "{rest}");
        }
    }

    #[test]
    fn resolved_values_map_as_the_sliders_do() {
        let doc = edit_of_resolved(&Resolved {
            exposure: 1.25,
            saturation: 0.4,
            vibrance: -0.25,
            hue: 35.0,
            hsl: {
                let mut bands = [[0.0; 3]; 8];
                bands[2] = [3.0, -0.5, 0.25];
                bands
            },
            calibration: [0.0, 0.125, 0.0, 0.0, 0.0, 0.0, -0.5],
            ..Default::default()
        });
        let near = |v: &serde_json::Value, want: f64| (v.as_f64().unwrap() - want).abs() < 1e-4;
        assert!(near(
            &doc.tools["ag_exposure"].settings["exposure_ev"],
            1.25
        ));
        assert!(near(&doc.tools["rr_presence"].settings["saturation"], 40.0));
        assert!(near(&doc.tools["rr_presence"].settings["vibrance"], -25.0));
        assert!(near(&doc.tools["rr_hue"].settings["hue"], 35.0));
        let hsl = &doc.tools["rr_hsl"].settings;
        assert!(near(&hsl["yellow_hue"], 10.0));
        assert!(near(&hsl["yellow_saturation"], -50.0));
        assert!(near(&hsl["yellow_luminance"], 25.0));
        assert!(near(&hsl["red_hue"], 0.0));
        let cal = &doc.tools["rr_color_calibration"].settings;
        assert!(near(&cal["red_hue"], 50.0));
        assert!(near(&cal["blue_saturation"], -60.0));
        assert!(near(&cal["shadows_tint"], 0.0));
        assert!(edit_of_resolved(&Resolved::default()).tools.is_empty());
    }
}
