//! Where a Clone or Heal spot takes its pixels from.
//!
//! The editor draws a spot's source as a line from the centre of the brush
//! strokes to the chosen source point, both in the displayed photo (after
//! rotation, flips, perspective and lens correction). The patch is cut from the
//! photo's own pixels, so both ends are mapped back before taking their
//! difference. 1.6.6 measured from the centre of the spot's mask after mapping
//! it back instead: on a rotated or warped photo that centre is not where the
//! stroke centre lands, and the source came out a few pixels off the line.
//!
//! Copied from RapidRAW 19427777f ("rework clone and heal ...",
//! `src-tauri/src/inpainting.rs` `stroke_anchor` and the offset in
//! `generate_manual_cleanup_patch`). Not taken: the automatically found source
//! and the one-spot-per-stroke rework of the same commit.

use serde_json::Value;

use crate::image_processing::inverse_transform_point;
use crate::mask_generation::SubMask;

/// Centre of the bounding box of every brush point in `sub_masks`, in the
/// displayed photo: where the editor starts the source line. None with no points.
// RapidRAW 19427777f: src-tauri/src/inpainting.rs `stroke_anchor`
pub fn stroke_anchor(sub_masks: &[SubMask]) -> Option<(f64, f64)> {
    let mut bounds = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    let points = sub_masks
        .iter()
        .filter_map(|sm| sm.parameters.get("lines").and_then(|v| v.as_array()))
        .flatten()
        .filter_map(|line| line.get("points").and_then(|v| v.as_array()))
        .flatten();
    for point in points {
        if let (Some(x), Some(y)) = (
            point.get("x").and_then(|v| v.as_f64()),
            point.get("y").and_then(|v| v.as_f64()),
        ) {
            bounds = (
                bounds.0.min(x),
                bounds.1.max(x),
                bounds.2.min(y),
                bounds.3.max(y),
            );
        }
    }
    bounds
        .0
        .is_finite()
        .then(|| ((bounds.0 + bounds.1) / 2.0, (bounds.2 + bounds.3) / 2.0))
}

/// The source point a Clone or Heal sub-mask keeps (`sourceX`, `sourceY`), in
/// the displayed photo.
pub fn source_point(sub_masks: &[SubMask]) -> Option<(f64, f64)> {
    sub_masks.iter().find_map(|sm| {
        let at = |key: &str| sm.parameters.get(key).and_then(Value::as_f64);
        Some((at("sourceX")?, at("sourceY")?))
    })
}

/// Offset in the photo's own pixels from a spot to its source, given the stroke
/// centre `anchor` and the `source` point, both in the displayed photo of
/// `displayed_size`.
// RapidRAW 19427777f: src-tauri/src/inpainting.rs (`raw_anchor`, offset from the picked source)
pub fn source_offset_px(
    anchor: (f64, f64),
    source: (f64, f64),
    displayed_size: (f64, f64),
    adjustments: &Value,
    rule: crate::mods::highlight_rule::Rule,
) -> (i32, i32) {
    let (w, h) = displayed_size;
    let raw_anchor = inverse_transform_point(anchor.0, anchor.1, w, h, adjustments, rule);
    let raw_source = inverse_transform_point(source.0, source.1, w, h, adjustments, rule);
    (
        (raw_source.0 - raw_anchor.0).round() as i32,
        (raw_source.1 - raw_anchor.1).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::highlight_rule::Rule;
    use serde_json::json;

    fn brush(lines: Value) -> SubMask {
        serde_json::from_value(json!({
            "id": "s1", "type": "heal", "visible": true, "mode": "additive",
            "parameters": { "lines": lines }
        }))
        .unwrap()
    }

    #[test]
    fn anchor_is_the_centre_of_every_stroke() {
        let spot = brush(json!([
            { "points": [{ "x": 10.0, "y": 20.0 }, { "x": 30.0, "y": 22.0 }] },
            { "points": [{ "x": 20.0, "y": 60.0 }] }
        ]));
        assert_eq!(stroke_anchor(&[spot]), Some((20.0, 40.0)));
    }

    #[test]
    fn no_points_no_anchor() {
        assert_eq!(stroke_anchor(&[brush(json!([]))]), None);
        assert_eq!(stroke_anchor(&[brush(json!([{ "points": [] }]))]), None);
    }

    #[test]
    fn unrotated_offset_is_the_displayed_one() {
        let offset = source_offset_px(
            (100.0, 80.0),
            (160.0, 50.0),
            (400.0, 300.0),
            &json!({}),
            Rule::LATEST,
        );
        assert_eq!(offset, (60, -30));
    }

    #[test]
    fn rotated_offset_lands_the_stroke_centre_on_the_source() {
        let adjustments = json!({ "rotation": 12.0 });
        let size = (4000.0, 3000.0);
        let (anchor, source) = ((900.0, 2100.0), (1500.0, 1700.0));
        let (dx, dy) = source_offset_px(anchor, source, size, &adjustments, Rule::LATEST);
        let raw_anchor = inverse_transform_point(
            anchor.0,
            anchor.1,
            size.0,
            size.1,
            &adjustments,
            Rule::LATEST,
        );
        let raw_source = inverse_transform_point(
            source.0,
            source.1,
            size.0,
            size.1,
            &adjustments,
            Rule::LATEST,
        );
        assert!((raw_anchor.0 + dx as f64 - raw_source.0).abs() <= 0.5);
        assert!((raw_anchor.1 + dy as f64 - raw_source.1).abs() <= 0.5);
        // The displayed offset is not the photo's one once the photo is rotated.
        assert_ne!((dx, dy), (600, -400));
    }
}
