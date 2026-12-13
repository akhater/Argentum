//! AI masks stay on their subject when the photo's geometry changes after
//! them, as the drawn masks do (`mods/mask_anchor.rs`).
//!
//! An AI mask (Subject, Foreground, Sky, Depth, Quick Erase and the one-click
//! selections stored as them) is a bitmap the model found on the photo after
//! its warp (lens correction, perspective) and before its turns, and its
//! parameters keep the turns it was found under (`rotation`, the flips,
//! `orientationSteps`), which the render applies. So a later rotation or flip
//! left it where it was on screen and off its subject. Now:
//!
//! - its turns become the edit's, so the bitmap turns with the photo;
//! - its subject box and Object clicks (prompts in the displayed photo) move
//!   through the old geometry and out through the new one, as strokes do;
//! - the warp it was found under is kept ([`BITMAP_WARP`]), and while the edit's
//!   warp differs a render reads each pixel of the bitmap where that part of the
//!   photo was then: a grid of the map ([`Rewarp`]), never a rewritten bitmap,
//!   so the stored mask is not resampled again at every change.
//!
//! An AI mask with no anchor (any edit saved before this) is never moved.
//!
//! Copied from RapidRAW 8fca73832 ("keep ai subject boxes on their subject
//! after rotating, flipping or warping"): `src-tauri/src/masks/anchor.rs`
//! `move_box`, and 067526501's handling of bitmaps (`BITMAPS`, the frame keys
//! set to the target's, `sourceWarp`). Changes from the source: the warp
//! difference is read through a grid in the render instead of their GPU
//! re-warp; no box space (our boxes are in the displayed photo's pixels).

use serde_json::{Map, Value, json};

use crate::mods::geometry_point::Point;

/// The sub-mask kinds that are a bitmap found by a model.
// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `BITMAPS`
pub const BITMAPS: [&str; 5] = [
    "ai-subject",
    "ai-foreground",
    "ai-sky",
    "ai-depth",
    "quick-eraser",
];

/// The warp a bitmap was found under: the anchor's keys other than the turns,
/// by path, kept when the anchor first moves.
// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `SOURCE_WARP`
pub const BITMAP_WARP: &str = "bitmapWarp";

/// A render's own: the grid that reads the bitmap on the edit's warp. Never stored.
pub const REWARP: &str = "agRewarp";

/// Nodes on each side of the [`Rewarp`] grid: a lens or perspective warp bends
/// slowly. Measured on a 6000 x 4000 photo under a radial warp that moves the
/// corners by 5% of the half-diagonal (a strong lens correction): 65 x 65
/// stays within 0.09 px of the exact map, 33 x 33 only within 0.34 px. The
/// error falls with the square of the node count; the grid's cost rises with it.
pub const GRID: usize = 65;

/// The quarter turns, flips and straightening: what moves a mask without the warp.
/// The one list of them; [`turns`] and the anchor's keys are built from it.
pub const FRAME_KEYS: [&str; 4] = [
    "rotation",
    "flipHorizontal",
    "flipVertical",
    "orientationSteps",
];

/// The turns a bitmap's parameters keep, with the values an edit without them has.
pub fn turns() -> [(&'static str, Value); 4] {
    FRAME_KEYS.map(|key| {
        let none = match key {
            "rotation" => json!(0.0),
            "orientationSteps" => json!(0),
            _ => Value::Bool(false),
        };
        (key, none)
    })
}

/// Moves an AI mask onto the edit's geometry: `point` carries a displayed
/// point of the old geometry to the new one, `now` is the edit's geometry by
/// path and `warp` the warp the anchor kept (recorded if the bitmap has none).
pub fn move_bitmap(
    params: &mut Map<String, Value>,
    now: &Value,
    warp: Map<String, Value>,
    point: impl Fn(Point) -> Point,
) {
    params
        .entry(BITMAP_WARP)
        .or_insert_with(|| Value::Object(warp));
    move_box(params, &point);
    if let Some(bounds) = params.get_mut("agBounds").and_then(Value::as_object_mut) {
        move_box(bounds, &point);
    }
    for click in params
        .get_mut("agClicks")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        if let (Some(x), Some(y)) = (number(click, "x"), number(click, "y")) {
            let (x, y) = point((x, y));
            click.insert("x".into(), json!(x));
            click.insert("y".into(), json!(y));
        }
    }
    for (key, none) in turns() {
        let value = now.get(key).filter(|v| !v.is_null()).unwrap_or(&none);
        params.insert(key.into(), value.clone());
    }
}

fn number(params: &Map<String, Value>, key: &str) -> Option<f64> {
    params.get(key).and_then(Value::as_f64)
}

/// A box carried over: centred where its centre goes, around where its
/// corners go. RapidRAW's box around the corners alone drifts off the subject
/// under a perspective change (4 px on a 140 px box in the tests).
// RapidRAW 8fca73832: src-tauri/src/masks/anchor.rs `move_box`
fn move_box(params: &mut Map<String, Value>, point: &impl Fn(Point) -> Point) {
    const KEYS: [&str; 4] = ["startX", "startY", "endX", "endY"];
    let [Some(sx), Some(sy), Some(ex), Some(ey)] = KEYS.map(|key| number(params, key)) else {
        return;
    };
    let centre = point(((sx + ex) / 2.0, (sy + ey) / 2.0));
    let half = [(sx, sy), (ex, sy), (sx, ey), (ex, ey)]
        .map(point)
        .iter()
        .fold((0.0_f64, 0.0_f64), |half, p| {
            (
                half.0.max((p.0 - centre.0).abs()),
                half.1.max((p.1 - centre.1).abs()),
            )
        });
    let corners = [
        centre.0 - half.0,
        centre.1 - half.1,
        centre.0 + half.0,
        centre.1 + half.1,
    ];
    for (key, value) in KEYS.iter().zip(corners) {
        params.insert(key.to_string(), json!(value));
    }
}

/// The [`REWARP`] grid for a photo of `size` pixels: `then` carries a point
/// of the photo after the edit's warp to where it was after the bitmap's.
pub fn rewarp_grid(size: Point, then: impl Fn(Point) -> Point) -> Value {
    let step = |i: usize, side: f64| side * i as f64 / (GRID - 1) as f64;
    let mut points = Vec::with_capacity(GRID * GRID * 2);
    for j in 0..GRID {
        for i in 0..GRID {
            let (x, y) = then((step(i, size.0), step(j, size.1)));
            points.push(json!(x / size.0));
            points.push(json!(y / size.1));
        }
    }
    json!({ "n": GRID, "points": points })
}

/// Where the bitmap's pixels are on the edit's warp, as a render reads them.
#[derive(Debug, Clone)]
pub struct Rewarp {
    n: usize,
    /// Per node, row by row: the node's place on the bitmap, from 0 to 1.
    points: Vec<(f32, f32)>,
}

impl Rewarp {
    /// The grid a render put in `params`, if the bitmap is on another warp.
    pub fn of(params: &Value) -> Option<Self> {
        let grid = params.get(REWARP)?;
        let n = grid.get("n")?.as_u64()? as usize;
        let flat = grid.get("points")?.as_array()?;
        (n >= 2 && flat.len() == n * n * 2).then_some(())?;
        let points = flat
            .chunks(2)
            .map(|p| Some((p[0].as_f64()? as f32, p[1].as_f64()? as f32)))
            .collect::<Option<Vec<_>>>()?;
        Some(Self { n, points })
    }

    /// A point of the photo on the edit's warp, in pixels of a bitmap of
    /// `size`, to where the bitmap holds it.
    pub fn apply(&self, (x, y): (f32, f32), (w, h): (u32, u32)) -> (f32, f32) {
        let last = (self.n - 1) as f32;
        let (u, v) = (
            (x / w as f32 * last).clamp(0.0, last),
            (y / h as f32 * last).clamp(0.0, last),
        );
        let (i, j) = ((u as usize).min(self.n - 2), (v as usize).min(self.n - 2));
        let (fu, fv) = (u - i as f32, v - j as f32);
        let at = |i: usize, j: usize| self.points[j * self.n + i];
        let lerp =
            |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let top = lerp(at(i, j), at(i + 1, j), fu);
        let bottom = lerp(at(i, j + 1), at(i + 1, j + 1), fu);
        let (nx, ny) = lerp(top, bottom, fv);
        (nx * w as f32, ny * h as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_and_its_clicks_move_and_the_turns_become_the_edits() {
        let mut params = json!({
            "startX": 10.0, "startY": 20.0, "endX": 30.0, "endY": 60.0,
            "agBounds": { "startX": 1.0, "startY": 2.0, "endX": 3.0, "endY": 4.0 },
            "agClicks": [{ "x": 5.0, "y": 6.0, "positive": true }],
            "rotation": 3.0, "flipHorizontal": true,
        });
        let now = json!({ "orientationSteps": 1, "rotation": null });
        let warp = json!({ "transformVertical": 5.0 })
            .as_object()
            .unwrap()
            .clone();
        // A mirror: x turns over.
        move_bitmap(params.as_object_mut().unwrap(), &now, warp, |(x, y)| {
            (100.0 - x, y)
        });
        assert_eq!(
            (params["startX"].as_f64(), params["endX"].as_f64()),
            (Some(70.0), Some(90.0))
        );
        assert_eq!(params["agBounds"]["startX"], json!(97.0));
        assert_eq!(
            params["agClicks"][0],
            json!({ "x": 95.0, "y": 6.0, "positive": true })
        );
        assert_eq!(params["rotation"], json!(0.0));
        assert_eq!(params["flipHorizontal"], json!(false));
        assert_eq!(params["orientationSteps"], json!(1));
        assert_eq!(params[BITMAP_WARP], json!({ "transformVertical": 5.0 }));
    }

    #[test]
    fn the_warp_a_bitmap_was_found_on_is_kept_once() {
        let mut params = json!({ BITMAP_WARP: { "transformVertical": 5.0 } });
        let later = json!({ "transformVertical": 9.0 })
            .as_object()
            .unwrap()
            .clone();
        move_bitmap(params.as_object_mut().unwrap(), &json!({}), later, |p| p);
        assert_eq!(params[BITMAP_WARP], json!({ "transformVertical": 5.0 }));
    }

    #[test]
    fn the_grid_reads_the_map_between_its_nodes() {
        let size = (1200.0, 800.0);
        let then = |(x, y): Point| (x * 0.9 + 30.0, y + 0.0002 * x * x);
        let grid = Rewarp::of(&json!({ REWARP: rewarp_grid(size, then) })).unwrap();
        for p in [(0.0, 0.0), (613.0, 401.0), (1199.0, 799.0), (77.7, 512.3)] {
            let got = grid.apply(((p.0 / 2.0) as f32, (p.1 / 2.0) as f32), (600, 400));
            let want = then(p);
            let half = ((want.0 / 2.0) as f32, (want.1 / 2.0) as f32);
            assert!(
                (got.0 - half.0).abs() < 0.05 && (got.1 - half.1).abs() < 0.05,
                "{p:?}: {got:?} vs {half:?}"
            );
        }
    }

    #[test]
    fn no_grid_no_rewarp() {
        assert!(Rewarp::of(&json!({})).is_none());
        assert!(Rewarp::of(&json!({ REWARP: { "n": 3, "points": [0.0] } })).is_none());
    }
}
