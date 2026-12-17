//! Today's adjustments JSON as the engine's edit document (DEC-46): the one
//! reader of an edit for each tool the engine has taken over. Exposure only
//! for now; `LEFT_OUT` lists the keys of the other registered tools, which
//! each move here in their own step.
//!
//! The one unit conversion lives here: the app's Exposure slider over
//! `EXPOSURE_SCALE` (a slider unit is 1.25 stops) is the engine's stops.
//!
//! Nothing calls this yet. It takes neither the photo's rule nor its source:
//! Exposure reads neither. The next tool that does adds the parameter.

// Nothing calls this until the engine setting (DEC-46, step 1.2) does.
#![allow(dead_code)]

use argentum_engine::contract::{EDIT_VERSION, EditDocument, ToolEdit};
use argentum_engine::tools::ag_exposure::{AgExposure, Settings};
use argentum_engine::{Settings as _, Tool};
use serde_json::{Value, json};

use crate::image_processing::{EXPOSURE_SCALE, is_section_visible};

/// Keys of the engine's other registered tools, not mapped yet. Moving one
/// here is a line off this list and a mapping below.
pub const LEFT_OUT: &[&str] = &[
    "temperature",
    "tint",
    "contrast",
    "highlights",
    "shadows",
    "whites",
    "blacks",
    "saturation",
    "vibrance",
    "baselineExposure",
];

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
    doc
}

/// The edit for a render's resolved Exposure, in stops: the sliders' number
/// back through `edit_of`, so a tool has one mapping. A section's eye and the
/// mods' own changes are in the number already, so none is mapped here.
pub fn edit_of_resolved(exposure: f32) -> EditDocument {
    edit_of(&json!({ "exposure": (exposure * EXPOSURE_SCALE) as f64 }))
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
    fn resolved_stops_map_as_the_slider_does() {
        let near = |doc: &EditDocument, want: f64| {
            (doc.tools["ag_exposure"].settings["exposure_ev"]
                .as_f64()
                .unwrap()
                - want)
                .abs()
                < 1e-4
        };
        assert!(near(&edit_of_resolved(1.25), 1.25));
        assert!(near(&edit_of_resolved(-6.25), -6.25));
        assert!(edit_of_resolved(0.0).tools.is_empty());
    }

    #[test]
    fn what_is_left_out_is_not_exposure() {
        assert!(!LEFT_OUT.contains(&"exposure"));
        let doc = edit_of(&json!({ "exposure": 0.4, "contrast": 30, "tint": 5 }));
        assert_eq!(doc.tools.keys().collect::<Vec<_>>(), ["ag_exposure"]);
    }
}
