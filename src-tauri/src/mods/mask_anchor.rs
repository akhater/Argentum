//! Masks stay on what they were drawn on when the photo's geometry changes
//! after them: a later rotation, flip, straightening, crop, lens correction or
//! perspective moves them with the picture instead of leaving them on the
//! screen where they were.
//!
//! A mask's numbers (a radial's centre, a gradient's ends, a brush's points)
//! are in the displayed photo: after the warp, the turns and the
//! straightening, before the crop (`mask_generation.rs`). So a mask drawn and
//! then rotated stayed put on screen and slid off its subject. Each sub-mask
//! now keeps, as `parameters.anchor`, the photo's geometry it was drawn under
//! (`{ size, edit }`: the photo's size and the edit's geometry keys, [`KEYS`]).
//! When the edit's geometry is no longer that, its points go through the old
//! geometry back to the photo's own pixels and out through the new one
//! (`mods/geometry_point.rs`), sizes scale with the local stretch, a mirrored
//! gradient swaps its ends, and the anchor becomes the new geometry.
//!
//! A mask with no anchor (any edit saved before this) is never moved: it
//! renders exactly as before. The editor stamps an anchor on a sub-mask when
//! it is drawn or changed (`src/argentum/maskAnchor.ts`); the renders resolve
//! stale ones as they read the masks ([`mask_definitions`]) and the editor
//! moves the ones it shows (`reanchor_sub_masks` in `mods/dispatch.rs`).
//! A crop moves nothing: masks are drawn on the photo before its crop.
//!
//! The strokes of Clone, Heal, Liquify, Retouch and Remove spots are kept the
//! same way. A spot's finished pixels are already in the photo's own pixels and
//! never moved; its strokes and source point are, so its handles stay on it and
//! a spot made again lands where it was ([`anchored_patch`] in the patch
//! commands, [`anchored_container`] where a patch's mask is drawn again).
//!
//! Copied from RapidRAW 067526501 ("rebuild retouch tools ... anchored to
//! image content"): `src-tauri/src/masks/anchor.rs` (`snapshot`, `Reanchor`,
//! `move_lines`, `move_shape`, `move_linear`, the colour target moved by the
//! warp alone), with 26dbfbaf9's exact warp (here solved on our own map).
//! Changes from the source: the anchor keeps the photo's size, so resolving
//! needs only the edit; old masks with no anchor are left alone (theirs
//! stamps them on the next change); the keys are the ones our geometry hash
//! already lists (`cache_utils::GEOMETRY_KEYS`); their live GPU retouch is
//! not taken.

use std::borrow::Cow;

use serde_json::{Map, Value, json};

use crate::cache_utils::GEOMETRY_KEYS;
use crate::mask_generation::{AiPatchDefinition, MaskDefinition};
use crate::mods::bitmap_anchor::{self, BITMAP_WARP, BITMAPS, FRAME_KEYS, REWARP};
use crate::mods::geometry_point::{Frame, Point, ToRaw};
use crate::mods::highlight_rule::Rule;

/// The sub-mask parameter that holds its anchor.
pub const ANCHOR: &str = "anchor";

/// The camera's own lens correction switch (`mods/lens_builtin.rs`).
const BUILTIN_SWITCH: &str = crate::mods::lens_builtin::KEYS[0];
/// The Lens Correction eye: closed, the warp is undone.
const LENS_EYE: &str = "sectionVisibility.lens";

/// The edit's geometry an anchor keeps, as paths (`a.b` is `b` inside `a`):
/// the frame, what the geometry hash lists as warping the photo, the camera's
/// correction switch and the Lens Correction eye.
pub fn keys() -> impl Iterator<Item = &'static str> {
    FRAME_KEYS
        .into_iter()
        .chain(GEOMETRY_KEYS.iter().copied())
        .chain([BUILTIN_SWITCH, LENS_EYE])
}

/// What the geometry also reads of the photo itself, not kept in an anchor:
/// the camera's correction tables, the same for every edit of the photo.
// Read by the generated TS contract (`ag_contract.rs`), which only tests build.
#[cfg_attr(not(test), allow(dead_code))]
pub const PHOTO_KEYS: [&str; 1] = [crate::mods::lens_builtin::KEYS[1]];

fn pick<'a>(adjustments: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(adjustments, |value, key| value.get(key))
}

/// The geometry `adjustments` renders with, as an anchor keeps it.
pub fn geometry_of(adjustments: &Value) -> Value {
    Value::Object(
        keys()
            .map(|key| {
                (
                    key.to_string(),
                    pick(adjustments, key).cloned().unwrap_or(Value::Null),
                )
            })
            .collect(),
    )
}

/// The anchor of a mask drawn now on a photo of `size` pixels (before its turns):
/// what the editor stamps (`src/argentum/maskAnchor.ts` `anchorOf`).
#[cfg(test)]
fn anchor_of(adjustments: &Value, size: (u32, u32)) -> Value {
    json!({ "size": [size.0, size.1], "edit": geometry_of(adjustments) })
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() <= 1e-9,
        _ => a == b,
    }
}

/// Whether the anchor's geometry `kept` is `now`'s, over the keys it kept
/// (a key it does not have is taken as unchanged), `skip` aside.
fn same_geometry(kept: &Map<String, Value>, now: &Value, skip: &[&str]) -> bool {
    kept.iter()
        .filter(|(key, _)| !skip.contains(&key.as_str()))
        .all(|(key, value)| same_value(value, now.get(key).unwrap_or(&Value::Null)))
}

/// An edit to read a geometry from: `photo`'s, with the anchor's keys over it.
fn edit_from(kept: &Map<String, Value>, photo: &Value) -> Value {
    let mut edit = photo.clone();
    for (path, value) in kept {
        let mut at = &mut edit;
        let mut parts = path.split('.').peekable();
        while let Some(part) = parts.next() {
            if !at.is_object() {
                *at = Value::Object(Map::new());
            }
            let object = at.as_object_mut().expect("just made an object");
            if parts.peek().is_none() {
                if value.is_null() {
                    object.remove(part);
                } else {
                    object.insert(part.to_string(), value.clone());
                }
                break;
            }
            at = object
                .entry(part)
                .or_insert_with(|| Value::Object(Map::new()));
        }
    }
    edit
}

/// An anchor as stored: the photo's size and the geometry's keys.
struct Anchor<'a> {
    size: Point,
    edit: &'a Map<String, Value>,
}

impl<'a> Anchor<'a> {
    fn read(params: &'a Map<String, Value>) -> Option<Self> {
        let anchor = params.get(ANCHOR)?;
        let size = anchor.get("size")?.as_array()?;
        let (w, h) = (size.first()?.as_f64()?, size.get(1)?.as_f64()?);
        (w > 0.0 && h > 0.0).then_some(())?;
        Some(Self {
            size: (w, h),
            edit: anchor.get("edit")?.as_object()?,
        })
    }
}

/// The sub-mask kinds that follow the photo here: masks, the strokes of
/// Clone, Heal, Liquify and Retouch spots, and AI masks
/// ([`bitmap_anchor::BITMAPS`]).
pub const KINDS: [&str; 15] = [
    "radial",
    "linear",
    "brush",
    "flow",
    "color",
    "luminance",
    "retouch",
    "clone",
    "heal",
    "liquify",
    "ai-subject",
    "ai-foreground",
    "ai-sky",
    "ai-depth",
    "quick-eraser",
];

/// A Liquify stroke drawn on the photo the other way round from how it shows
/// now: its twirl turns the other way on screen to turn the same way on the
/// photo (`mods/touch_up.rs` `liquify_strokes`).
// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `MIRRORED`
pub const MIRRORED: &str = "mirrored";

/// One geometry, read once for every point that goes through it.
struct Geometry {
    to_raw: ToRaw,
}

impl Geometry {
    fn new(edit: &Value, rule: Rule, raw: Point) -> Self {
        Self {
            to_raw: ToRaw::exact(edit, rule, Frame::displayed_size(edit, raw)),
        }
    }
}

/// From one geometry to another.
// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `Reanchor`
struct Reanchor<'a> {
    from: &'a Geometry,
    to: &'a Geometry,
    /// The warp is the same in both: only the turns, flips and straightening moved.
    same_warp: bool,
}

/// The step of the local stretch, in displayed pixels.
// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `STEP`
const STEP: f64 = 2.0;

impl Reanchor<'_> {
    /// A displayed point of the old geometry where the new one shows the same pixel.
    fn point(&self, p: Point) -> Point {
        let warped = self.from.to_raw.frame.to_warped(p);
        if self.same_warp {
            return self.to.to_raw.frame.to_displayed(warped);
        }
        let raw = self.from.to_raw.raw(p);
        self.to
            .to_raw
            .displayed(raw)
            .unwrap_or_else(|| self.to.to_raw.frame.to_displayed(warped))
    }

    /// A point of the old warped photo (before its turns) on the new one.
    fn warped(&self, warped: Point) -> Point {
        if self.same_warp {
            return warped;
        }
        let shown = self.from.to_raw.frame.to_displayed(warped);
        let raw = self.from.to_raw.raw(shown);
        self.to
            .to_raw
            .displayed(raw)
            .map_or(warped, |p| self.to.to_raw.frame.to_warped(p))
    }

    /// Where the centre of an ellipse's coverage lands: its falloff sampled on a grid,
    /// each sample carried through and weighted as the mask paints it, by the area it covers now. A turn, flip
    /// or straightening keeps an ellipse's centre, so then only the centre is carried.
    fn carried(&self, (cx, cy): Point, (rx, ry): Point, (sin, cos): Point, feather: f64) -> Point {
        const STEPS: i32 = 10;
        if self.same_warp {
            return self.point((cx, cy));
        }
        let inner = 1.0 - feather.clamp(0.0, 1.0);
        let (mut sx, mut sy, mut total) = (0.0, 0.0, 0.0);
        for i in -STEPS..=STEPS {
            for j in -STEPS..=STEPS {
                let (u, v) = (
                    f64::from(i) / f64::from(STEPS),
                    f64::from(j) / f64::from(STEPS),
                );
                let reach = u.hypot(v);
                let ramp = 1.0 - (reach - inner) / (1.0 - inner).max(0.01);
                let weight = f64::from(crate::mods::mask_falloff::radial(ramp as f32));
                if reach > 1.0 || weight <= 0.0 {
                    continue;
                }
                let (dx, dy) = (u * rx, v * ry);
                let at = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
                // Weighed by the area the sample covers now, as the screen shows it.
                let weight = weight * self.determinant(at).abs();
                let q = self.point(at);
                (sx, sy, total) = (sx + weight * q.0, sy + weight * q.1, total + weight);
            }
        }
        if total > 0.0 {
            (sx / total, sy / total)
        } else {
            self.point((cx, cy))
        }
    }

    /// The map near `p`, as a 2x2 matrix of how a step moves.
    fn local(&self, p: Point) -> [[f64; 2]; 2] {
        let difference = |(dx, dy): Point| {
            let ahead = self.point((p.0 + dx, p.1 + dy));
            let behind = self.point((p.0 - dx, p.1 - dy));
            (
                (ahead.0 - behind.0) / (2.0 * STEP),
                (ahead.1 - behind.1) / (2.0 * STEP),
            )
        };
        let (column_x, column_y) = (difference((STEP, 0.0)), difference((0.0, STEP)));
        [[column_x.0, column_y.0], [column_x.1, column_y.1]]
    }

    fn determinant(&self, p: Point) -> f64 {
        let m = self.local(p);
        m[0][0] * m[1][1] - m[0][1] * m[1][0]
    }

    /// How much a length near `p` grows.
    fn scale(&self, p: Point) -> f64 {
        self.determinant(p).abs().sqrt()
    }

    /// Whether the map turns the photo over (one flip more or less).
    fn mirrors(&self, p: Point) -> bool {
        self.determinant(p) < 0.0
    }
}

fn number(params: &Map<String, Value>, key: &str) -> Option<f64> {
    params.get(key).and_then(Value::as_f64)
}

fn set_point(params: &mut Map<String, Value>, (kx, ky): (&str, &str), (x, y): Point) {
    params.insert(kx.into(), json!(x));
    params.insert(ky.into(), json!(y));
}

fn scale_value(params: &mut Map<String, Value>, key: &str, factor: f64) {
    if let Some(value) = number(params, key) {
        params.insert(key.into(), json!(value * factor));
    }
}

// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `move_lines`
fn move_lines(params: &mut Map<String, Value>, map: &Reanchor) {
    let Some(lines) = params.get_mut("lines").and_then(Value::as_array_mut) else {
        return;
    };
    for line in lines.iter_mut().filter_map(Value::as_object_mut) {
        let Some(points) = line.get_mut("points").and_then(Value::as_array_mut) else {
            continue;
        };
        let (mut sum, mut count) = ((0.0, 0.0), 0.0);
        for point in points.iter_mut().filter_map(Value::as_object_mut) {
            if let (Some(x), Some(y)) = (number(point, "x"), number(point, "y")) {
                (sum, count) = ((sum.0 + x, sum.1 + y), count + 1.0);
                set_point(point, ("x", "y"), map.point((x, y)));
            }
        }
        if count > 0.0 {
            scale_value(line, "brushSize", map.scale((sum.0 / count, sum.1 / count)));
        }
    }
}

/// Where a stroke starts: where a mirror is judged (the flips turn the whole photo over).
fn first_point(params: &Map<String, Value>) -> Option<Point> {
    let point = params.get("lines")?.get(0)?.get("points")?.get(0)?;
    Some((point.get("x")?.as_f64()?, point.get("y")?.as_f64()?))
}

// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `move_shape` (their plane aside)
fn move_radial(params: &mut Map<String, Value>, map: &Reanchor) {
    let (Some(cx), Some(cy)) = (number(params, "centerX"), number(params, "centerY")) else {
        return;
    };
    let (sin, cos) = number(params, "rotation")
        .unwrap_or(0.0)
        .to_radians()
        .sin_cos();
    let (sx, sy) = (
        number(params, "radiusX").unwrap_or(0.0),
        number(params, "radiusY").unwrap_or(0.0),
    );
    let span = |(dx, dy): Point| {
        let (ahead, behind) = (map.point((cx + dx, cy + dy)), map.point((cx - dx, cy - dy)));
        (
            ((ahead.0 - behind.0) / 2.0, (ahead.1 - behind.1) / 2.0),
            ((ahead.0 + behind.0) / 2.0, (ahead.1 + behind.1) / 2.0),
        )
    };
    let (along, _) = span((cos * sx, sin * sx));
    let (across, _) = span((-sin * sy, cos * sy));
    // Argentum: RapidRAW puts the centre midway between the moved ends of the axes,
    // which a keystone or barrel pulls off the subject (2 px at preview size in
    // the tests). The centre of what the mask covers, carried through, stays on it.
    let feather = number(params, "feather").unwrap_or(0.0);
    let center = map.carried((cx, cy), (sx, sy), (sin, cos), feather);
    set_point(params, ("centerX", "centerY"), center);
    params.insert("radiusX".into(), json!(along.0.hypot(along.1)));
    params.insert("radiusY".into(), json!(across.0.hypot(across.1)));
    params.insert(
        "rotation".into(),
        json!(along.1.atan2(along.0).to_degrees()),
    );
}

// RapidRAW 067526501: src-tauri/src/masks/anchor.rs `move_linear`
fn move_linear(params: &mut Map<String, Value>, map: &Reanchor) {
    let ends = ["startX", "startY", "endX", "endY"].map(|key| number(params, key));
    let [Some(sx), Some(sy), Some(ex), Some(ey)] = ends else {
        return;
    };
    let middle = ((sx + ex) / 2.0, (sy + ey) / 2.0);
    let factor = map.scale(middle);
    let (start, end) = (map.point((sx, sy)), map.point((ex, ey)));
    let (start, end) = if map.mirrors(middle) {
        (end, start)
    } else {
        (start, end)
    };
    set_point(params, ("startX", "startY"), start);
    set_point(params, ("endX", "endY"), end);
    scale_value(params, "range", factor);
}

/// A colour or luminance mask: its target is a point of the warped photo
/// (`generate_color_bitmap` reads it there) and its own turns say how the
/// selection is laid on the displayed photo, so the target moves with the
/// warp alone and the turns become the new ones.
// RapidRAW 067526501: src-tauri/src/masks/anchor.rs (`"color" | "luminance"`, frame keys)
fn move_sampled(params: &mut Map<String, Value>, map: &Reanchor, now: &Value) {
    if let (Some(x), Some(y)) = (number(params, "targetX"), number(params, "targetY")) {
        set_point(params, ("targetX", "targetY"), map.warped((x, y)));
    }
    for key in FRAME_KEYS {
        params.insert(key.into(), now.get(key).cloned().unwrap_or(Value::Null));
    }
}

/// A geometry met, by the edit it was read from and the photo size.
type Met = ((Value, (u64, u64)), Geometry);

/// The geometries met while resolving one edit's masks, each read once.
struct Resolver<'a> {
    photo: &'a Value,
    now: Value,
    rule: Rule,
    geometries: Vec<Met>,
}

impl<'a> Resolver<'a> {
    fn new(photo: &'a Value, rule: Rule) -> Self {
        Self {
            photo,
            now: geometry_of(photo),
            rule,
            geometries: Vec::new(),
        }
    }

    fn geometry(&mut self, edit: Value, size: Point) -> usize {
        let key = (edit, (size.0.to_bits(), size.1.to_bits()));
        if let Some(i) = self.geometries.iter().position(|(k, _)| *k == key) {
            return i;
        }
        let geometry = Geometry::new(&key.0, self.rule, size);
        self.geometries.push((key, geometry));
        self.geometries.len() - 1
    }

    fn stale(&self, sub_mask: &Value) -> bool {
        let kind = sub_mask["type"].as_str().unwrap_or_default();
        KINDS.contains(&kind)
            && sub_mask["parameters"]
                .as_object()
                .and_then(Anchor::read)
                .is_some_and(|anchor| !same_geometry(anchor.edit, &self.now, &[]))
    }

    /// An AI mask's bitmap and its anchor, when the bitmap was found under
    /// another warp than the edit's.
    fn other_warp<'p>(&self, sub_mask: &'p Value) -> Option<(&'p Map<String, Value>, Point)> {
        let kind = sub_mask["type"].as_str().unwrap_or_default();
        let params = sub_mask["parameters"].as_object()?;
        let warp = params.get(BITMAP_WARP)?.as_object()?;
        let anchor = Anchor::read(params)?;
        (BITMAPS.contains(&kind) && !same_geometry(warp, &self.now, &FRAME_KEYS))
            .then_some((warp, anchor.size))
    }

    /// For a render: the grid that reads an AI mask found under another warp
    /// on the edit's (`mods/bitmap_anchor.rs`).
    fn rewarp(&mut self, sub_mask: &mut Value) -> bool {
        let Some((warp, size)) = self.other_warp(sub_mask).map(|(w, s)| (w.clone(), s)) else {
            return false;
        };
        let now = self.now.as_object().expect("an object").clone();
        let from = self.geometry(edit_from(&now, self.photo), size);
        let to = self.geometry(edit_from(&warp, self.photo), size);
        let map = Reanchor {
            from: &self.geometries[from].1,
            to: &self.geometries[to].1,
            same_warp: false,
        };
        let grid = bitmap_anchor::rewarp_grid(size, |p| map.warped(p));
        sub_mask["parameters"][REWARP] = grid;
        true
    }

    /// What a render reads: the sub-mask moved, and an AI mask's grid.
    fn resolve_for_render(&mut self, sub_mask: &mut Value) -> bool {
        self.resolve(sub_mask) | self.rewarp(sub_mask)
    }

    /// Moves `sub_mask` onto the edit's geometry if it was drawn under another.
    fn resolve(&mut self, sub_mask: &mut Value) -> bool {
        if !self.stale(sub_mask) {
            return false;
        }
        let kind = sub_mask["type"].as_str().unwrap_or_default().to_string();
        let Some(params) = sub_mask
            .get_mut("parameters")
            .and_then(Value::as_object_mut)
        else {
            return false;
        };
        let Some(anchor) = Anchor::read(params) else {
            return false;
        };
        let (size, kept) = (anchor.size, anchor.edit.clone());
        let same_warp = same_geometry(&kept, &self.now, &FRAME_KEYS);
        let from = self.geometry(edit_from(&kept, self.photo), size);
        let to = self.geometry(
            edit_from(self.now.as_object().expect("an object"), self.photo),
            size,
        );
        let map = Reanchor {
            from: &self.geometries[from].1,
            to: &self.geometries[to].1,
            same_warp,
        };
        match kind.as_str() {
            "radial" => move_radial(params, &map),
            "linear" => move_linear(params, &map),
            "brush" | "flow" | "retouch" => move_lines(params, &map),
            // RapidRAW 067526501: src-tauri/src/masks/anchor.rs `move_parameters`
            "clone" | "heal" => {
                move_lines(params, &map);
                if let (Some(x), Some(y)) = (number(params, "sourceX"), number(params, "sourceY")) {
                    set_point(params, ("sourceX", "sourceY"), map.point((x, y)));
                }
            }
            "liquify" => {
                let at = first_point(params);
                move_lines(params, &map);
                if at.is_some_and(|p| map.mirrors(p)) {
                    let mirrored = params.get(MIRRORED).and_then(Value::as_bool) == Some(true);
                    params.insert(MIRRORED.into(), json!(!mirrored));
                }
            }
            "color" | "luminance" => move_sampled(params, &map, &self.now),
            kind if BITMAPS.contains(&kind) => {
                let warp = kept
                    .iter()
                    .filter(|(key, _)| !FRAME_KEYS.contains(&key.as_str()))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                bitmap_anchor::move_bitmap(params, &self.now, warp, |p| map.point(p));
            }
            _ => {}
        }
        params.insert(
            ANCHOR.into(),
            json!({ "size": [size.0, size.1], "edit": self.now.clone() }),
        );
        true
    }
}

fn mask_sub_masks(adjustments: &Value) -> impl Iterator<Item = &Value> {
    adjustments["masks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|container| container["subMasks"].as_array())
        .flatten()
}

/// `adjustments` with every mask drawn under another geometry moved onto its
/// own; borrowed as it is when none was (an edit with no anchors, always).
pub fn anchored(adjustments: &Value, rule: Rule) -> Cow<'_, Value> {
    let resolver = Resolver::new(adjustments, rule);
    if !mask_sub_masks(adjustments)
        .any(|sub_mask| resolver.stale(sub_mask) || resolver.other_warp(sub_mask).is_some())
    {
        return Cow::Borrowed(adjustments);
    }
    let mut resolver = Resolver::new(adjustments, rule);
    let mut owned = adjustments.clone();
    if let Some(containers) = owned.get_mut("masks").and_then(Value::as_array_mut) {
        for container in containers {
            for sub_mask in container
                .get_mut("subMasks")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                resolver.resolve_for_render(sub_mask);
            }
        }
    }
    Cow::Owned(owned)
}

/// The masks of `adjustments` (an edit under `rule`), each on the edit's own geometry.
///
/// Only the first `MAX_MASKS` masks that are drawn (visible, with a sub-mask)
/// are kept, which is all the renderer reads; the others are not turned into a
/// bitmap each. A mask that is not drawn stays, so the ones after it count as before.
pub fn mask_definitions(adjustments: &Value, rule: Rule) -> Vec<MaskDefinition> {
    let mut masks: Vec<MaskDefinition> = anchored(adjustments, rule)
        .get("masks")
        .and_then(|m| serde_json::from_value(m.clone()).ok())
        .unwrap_or_default();
    let mut drawn = 0;
    masks.retain(|mask| {
        if !mask.visible || mask.sub_masks.is_empty() {
            return true;
        }
        drawn += 1;
        drawn <= crate::image_processing::MAX_MASKS
    });
    masks
}

/// One mask container (a mask's own overlay, a patch) on the geometry of
/// `adjustments`; whether any of its sub-masks moved.
pub fn anchored_container(container: &mut Value, adjustments: &Value, rule: Rule) -> bool {
    let mut resolver = Resolver::new(adjustments, rule);
    container
        .get_mut("subMasks")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .fold(false, |moved, sub_mask| {
            resolver.resolve_for_render(sub_mask) | moved
        })
}

/// A Clone, Heal, Liquify, Retouch or Remove patch the editor sent, on the
/// geometry of `adjustments`, and whether it moved.
// RapidRAW 067526501: src-tauri/src/retouch/inpainting.rs `anchored_definition`
pub fn anchored_patch(
    patch: AiPatchDefinition,
    adjustments: &Value,
    rule: Rule,
) -> (AiPatchDefinition, bool) {
    let Ok(mut value) = serde_json::to_value(&patch) else {
        return (patch, false);
    };
    if !anchored_container(&mut value, adjustments, rule) {
        return (patch, false);
    }
    match serde_json::from_value(value) {
        Ok(moved) => (moved, true),
        Err(_) => (patch, false),
    }
}

/// The sub-masks `reanchor_sub_masks` moved, or none when none needed it.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Reanchored {
    #[cfg_attr(test, ts(type = "Array<unknown> | null"))]
    pub sub_masks: Option<Vec<Value>>,
}

/// The sub-masks the editor shows, moved onto `geometry` (the open edit's
/// [`keys`] and [`PHOTO_KEYS`], by path as an anchor keeps them); `None` when none moved.
pub fn reanchored(mut sub_masks: Vec<Value>, geometry: &Value, rule: Rule) -> Option<Vec<Value>> {
    let photo = geometry.as_object().map_or(Value::Null, |by_path| {
        edit_from(by_path, &Value::Object(Map::new()))
    });
    let mut resolver = Resolver::new(&photo, rule);
    let moved = sub_masks
        .iter_mut()
        .fold(false, |moved, sub_mask| resolver.resolve(sub_mask) | moved);
    moved.then_some(sub_masks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask_generation::generate_mask_bitmap;
    use image::GrayImage;

    const RULE: Rule = Rule::LATEST;

    fn plain_mask(id: usize, visible: bool, drawn: bool) -> Value {
        let sub = json!({ "id": "s", "type": "radial", "visible": true, "mode": "additive",
            "invert": false, "opacity": 100.0, "parameters": {} });
        json!({ "id": format!("m{id}"), "name": "m", "visible": visible, "invert": false,
            "opacity": 100.0, "adjustments": {}, "subMasks": if drawn { vec![sub] } else { vec![] } })
    }

    /// The renderer reads the first MAX_MASKS masks that are drawn; the rest
    /// are not made into bitmaps, and a mask that is not drawn does not count.
    #[test]
    fn only_the_masks_the_renderer_reads_are_kept() {
        let max = crate::image_processing::MAX_MASKS;
        let mut masks = vec![plain_mask(0, false, true), plain_mask(1, true, false)];
        masks.extend((2..max + 40).map(|i| plain_mask(i, true, true)));
        let edit = json!({ "masks": masks });
        let kept = mask_definitions(&edit, RULE);
        let drawn: Vec<&str> = kept
            .iter()
            .filter(|m| m.visible && !m.sub_masks.is_empty())
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(drawn.len(), max);
        assert_eq!(drawn[0], "m2");
        assert_eq!(drawn[max - 1], format!("m{}", max + 1));
        assert_eq!(kept.len(), max + 2, "the two that are not drawn stay");
        let few = json!({ "masks": [plain_mask(0, true, true), plain_mask(1, true, true)] });
        assert_eq!(mask_definitions(&few, RULE).len(), 2);
    }

    /// A sixth AI mask kind added to `BITMAPS` must follow the photo too.
    #[test]
    fn every_ai_mask_kind_follows_the_photo() {
        for kind in BITMAPS {
            assert!(KINDS.contains(&kind), "{kind} is not in KINDS");
        }
    }

    /// The turns a bitmap keeps are exactly the anchor's frame keys, with the
    /// values an edit without them has.
    #[test]
    fn the_turns_a_bitmap_keeps_are_the_frame_keys() {
        let turns = bitmap_anchor::turns();
        let keys: Vec<&str> = turns.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, FRAME_KEYS);
        assert_eq!(turns[0].1, json!(0.0));
        assert_eq!(turns[1].1, json!(false));
        assert_eq!(turns[3].1, json!(0));
    }

    /// The photo, before its turns.
    const RAW: (u32, u32) = (1200, 800);

    fn edit(geometry: Value) -> Value {
        let mut edit = json!({ "masks": [] });
        for (key, value) in geometry.as_object().unwrap() {
            edit[key] = value.clone();
        }
        edit
    }

    fn with_mask(mut edit: Value, kind: &str, parameters: Value, drawn_on: &Value) -> Value {
        let mut parameters = parameters;
        parameters[ANCHOR] = anchor_of(drawn_on, RAW);
        edit["masks"] = json!([{
            "id": "m", "name": "m", "visible": true, "invert": false, "opacity": 100.0,
            "adjustments": {},
            "subMasks": [{ "id": "s", "type": kind, "visible": true, "mode": "additive",
                           "invert": false, "opacity": 100.0, "parameters": parameters }]
        }]);
        edit
    }

    /// The mask at preview `scale` of the photo as `edit` shows it, before its crop.
    fn render(edit: &Value, scale: f32) -> GrayImage {
        let defs = mask_definitions(edit, RULE);
        let (w, h) = Frame::displayed_size(edit, (RAW.0 as f64, RAW.1 as f64));
        let (w, h) = ((w * scale as f64) as u32, (h * scale as f64) as u32);
        generate_mask_bitmap(&defs[0], w, h, scale, (0.0, 0.0), None).expect("a mask")
    }

    /// The mask's centre in pixel indices, the units mask numbers are in.
    fn centroid(mask: &GrayImage) -> Point {
        let (mut sx, mut sy, mut total) = (0.0, 0.0, 0.0);
        for (x, y, p) in mask.enumerate_pixels() {
            let v = p[0] as f64;
            (sx, sy, total) = (sx + v * x as f64, sy + v * y as f64, total + v);
        }
        assert!(total > 0.0, "an empty mask");
        (sx / total, sy / total)
    }

    /// Where the photo pixel under the mask's centre when it was drawn shows now.
    fn followed(drawn: &Value, now: &Value, centre_then: Point, scale: f64) -> Point {
        let raw = (RAW.0 as f64, RAW.1 as f64);
        let then = ToRaw::exact(drawn, RULE, Frame::displayed_size(drawn, raw));
        let now_map = ToRaw::exact(now, RULE, Frame::displayed_size(now, raw));
        let pixel = then.raw((centre_then.0 / scale, centre_then.1 / scale));
        let shown = now_map.displayed(pixel).expect("on the photo");
        (shown.0 * scale, shown.1 * scale)
    }

    /// Where the photo under the whole mask shows now: each pixel's weight carried
    /// through the geometry it was drawn on and back out through the new one,
    /// weighed by the area it covers there.
    fn carried(drawn: &Value, now: &Value, mask: &GrayImage, scale: f64) -> Point {
        let raw = (RAW.0 as f64, RAW.1 as f64);
        let then = ToRaw::exact(drawn, RULE, Frame::displayed_size(drawn, raw));
        let now_map = ToRaw::exact(now, RULE, Frame::displayed_size(now, raw));
        let (mut sx, mut sy, mut total) = (0.0, 0.0, 0.0);
        let carry = |p: Point| now_map.displayed(then.raw(p)).expect("on the photo");
        for (x, y, p) in mask.enumerate_pixels().filter(|(_, _, p)| p[0] > 0) {
            let at = (x as f64 / scale, y as f64 / scale);
            let shown = carry(at);
            // Each pixel weighed by the area it covers now, as the screen shows it.
            let (right, down) = (carry((at.0 + 1.0, at.1)), carry((at.0, at.1 + 1.0)));
            let area = ((right.0 - shown.0) * (down.1 - shown.1)
                - (right.1 - shown.1) * (down.0 - shown.0))
                .abs();
            let v = p[0] as f64 * area;
            (sx, sy, total) = (sx + v * shown.0, sy + v * shown.1, total + v);
        }
        (sx / total * scale, sy / total * scale)
    }

    const PREVIEW: f32 = 0.5;

    fn assert_follows(kind: &str, parameters: Value, changes: &[Value]) {
        let scale = PREVIEW as f64;
        let drawn = edit(json!({}));
        let before = with_mask(drawn.clone(), kind, parameters.clone(), &drawn);
        let mask_then = render(&before, PREVIEW);
        for change in changes {
            let mut now = edit(change.clone());
            now["masks"] = before["masks"].clone();
            let mut got = centroid(&render(&now, PREVIEW));
            if kind == "radial" {
                // `generate_radial_bitmap` puts the centre on a whole pixel, as 1.6.6
                // did: add back what it cut so the test sees where the mask is meant to be.
                let resolved = anchored(&now, RULE).into_owned();
                let p = &resolved["masks"][0]["subMasks"][0]["parameters"];
                let (cx, cy) = (
                    p["centerX"].as_f64().unwrap() * scale,
                    p["centerY"].as_f64().unwrap() * scale,
                );
                got = (got.0 + cx.fract(), got.1 + cy.fract());
            }
            let want = carried(&drawn, &now, &mask_then, scale);
            let miss = (got.0 - want.0).hypot(got.1 - want.1);
            assert!(
                miss < 1.0,
                "{kind} after {change}: centre at {got:?}, content at {want:?} ({miss:.2} px)"
            );
        }
    }

    fn changes() -> Vec<Value> {
        vec![
            json!({ "orientationSteps": 1 }),
            json!({ "orientationSteps": 3, "flipHorizontal": true }),
            json!({ "flipVertical": true }),
            json!({ "rotation": 8.0 }),
            json!({ "crop": { "x": 100.0, "y": 50.0, "width": 600.0, "height": 400.0 } }),
            json!({ "transformVertical": 25.0, "transformHorizontal": -12.0, "transformScale": 90.0 }),
            json!({ "transformDistortion": 30.0 }),
            json!({ "lensDistortionParams": { "k1": -0.08, "k2": 0.02, "k3": 0.0, "model": 0 } }),
            json!({ "rotation": -5.0, "orientationSteps": 2, "transformVertical": 15.0, "transformDistortion": -20.0 }),
        ]
    }

    #[test]
    fn a_radial_mask_stays_on_its_subject() {
        let radial = json!({ "centerX": 820.0, "centerY": 260.0, "radiusX": 90.0, "radiusY": 50.0,
                             "rotation": 20.0, "feather": 0.3 });
        assert_follows("radial", radial, &changes());
    }

    #[test]
    fn a_brush_mask_stays_on_its_subject() {
        let brush = json!({ "lines": [{ "tool": "brush", "brushSize": 40.0, "feather": 0.5,
            "points": [{ "x": 300.0, "y": 550.0 }, { "x": 360.0, "y": 580.0 }, { "x": 420.0, "y": 560.0 }] }] });
        // Turns, flips and crops move a stroke whole. A warp stretches it
        // unevenly while a stroke keeps one width (RapidRAW's `move_lines` too),
        // so its painted centre drifts a few pixels; each point it passes
        // through follows exactly (below).
        assert_follows("brush", brush.clone(), &changes()[..5]);
        // Each point the stroke passes through lands where its photo pixel shows now.
        let drawn = edit(json!({}));
        let before = with_mask(drawn.clone(), "brush", brush.clone(), &drawn);
        let scale = PREVIEW as f64;
        for change in changes() {
            let mut now = edit(change.clone());
            now["masks"] = before["masks"].clone();
            let resolved = anchored(&now, RULE).into_owned();
            let points = &resolved["masks"][0]["subMasks"][0]["parameters"]["lines"][0]["points"];
            for (i, then) in brush["lines"][0]["points"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                let then = (
                    then["x"].as_f64().unwrap() * scale,
                    then["y"].as_f64().unwrap() * scale,
                );
                let got = (
                    points[i]["x"].as_f64().unwrap() * scale,
                    points[i]["y"].as_f64().unwrap() * scale,
                );
                let want = followed(&drawn, &now, then, scale);
                let miss = (got.0 - want.0).hypot(got.1 - want.1);
                assert!(
                    miss < 0.1,
                    "brush point {i} after {change}: at {got:?}, content at {want:?} ({miss:.2} px)"
                );
            }
            centroid(&render(&now, PREVIEW));
        }
    }

    #[test]
    fn a_gradient_stays_on_its_subject() {
        // A gradient fills half the photo, so its centre is the photo's shape too: follow its line.
        let drawn = edit(json!({}));
        let line = json!({ "startX": 400.0, "startY": 300.0, "endX": 700.0, "endY": 380.0, "range": 60.0 });
        let before = with_mask(drawn.clone(), "linear", line, &drawn);
        for change in changes() {
            let mut now = edit(change.clone());
            now["masks"] = before["masks"].clone();
            let p = &anchored(&now, RULE).into_owned()["masks"][0]["subMasks"][0]["parameters"];
            for (key, then) in [
                (("startX", "startY"), (400.0, 300.0)),
                (("endX", "endY"), (700.0, 380.0)),
            ] {
                let want = followed(&drawn, &now, then, 1.0);
                let ends = [
                    (p["startX"].as_f64().unwrap(), p["startY"].as_f64().unwrap()),
                    (p["endX"].as_f64().unwrap(), p["endY"].as_f64().unwrap()),
                ];
                // A mirroring change swaps the ends; either end lands on the content.
                let miss = ends
                    .iter()
                    .map(|e| (e.0 - want.0).hypot(e.1 - want.1))
                    .fold(f64::MAX, f64::min);
                assert!(miss < 0.5, "{key:?} after {change}: {miss:.2} px off");
            }
        }
    }

    #[test]
    fn a_mask_with_no_anchor_renders_as_before() {
        let radial = json!({ "centerX": 820.0, "centerY": 260.0, "radiusX": 90.0, "radiusY": 50.0,
                             "rotation": 20.0, "feather": 0.3 });
        let mut old = with_mask(edit(json!({})), "radial", radial, &json!({}));
        old["masks"][0]["subMasks"][0]["parameters"]
            .as_object_mut()
            .unwrap()
            .remove(ANCHOR);
        for change in changes() {
            let mut now = edit(change);
            now["masks"] = old["masks"].clone();
            assert!(matches!(anchored(&now, RULE), Cow::Borrowed(_)));
            let plain: Vec<MaskDefinition> = serde_json::from_value(now["masks"].clone()).unwrap();
            let (w, h) = Frame::displayed_size(&now, (RAW.0 as f64, RAW.1 as f64));
            let (w, h) = ((w * 0.5) as u32, (h * 0.5) as u32);
            let then = generate_mask_bitmap(&plain[0], w, h, 0.5, (0.0, 0.0), None).unwrap();
            assert_eq!(then.as_raw(), render(&now, 0.5).as_raw(), "{now}");
        }
    }

    #[test]
    fn a_mask_drawn_under_the_same_geometry_is_not_touched() {
        let now =
            edit(json!({ "rotation": 4.0, "orientationSteps": 1, "transformVertical": 10.0 }));
        let mask = with_mask(
            now.clone(),
            "radial",
            json!({ "centerX": 1.0, "centerY": 2.0,
            "radiusX": 3.0, "radiusY": 4.0, "rotation": 0.0, "feather": 0.5 }),
            &now,
        );
        assert!(matches!(anchored(&mask, RULE), Cow::Borrowed(_)));
    }

    #[test]
    fn a_resolved_mask_carries_the_new_anchor_and_settles() {
        let drawn = edit(json!({}));
        let now = edit(json!({ "orientationSteps": 1, "transformVertical": 20.0 }));
        let mut mask = with_mask(
            drawn.clone(),
            "radial",
            json!({ "centerX": 500.0, "centerY": 300.0,
            "radiusX": 30.0, "radiusY": 30.0, "rotation": 0.0, "feather": 0.5 }),
            &drawn,
        );
        mask["orientationSteps"] = json!(1);
        mask["transformVertical"] = json!(20.0);
        let once = anchored(&mask, RULE).into_owned();
        assert_eq!(
            once["masks"][0]["subMasks"][0]["parameters"][ANCHOR]["edit"],
            geometry_of(&now)
        );
        assert!(
            matches!(anchored(&once, RULE), Cow::Borrowed(_)),
            "resolved once, settled"
        );
    }

    #[test]
    fn a_colour_target_moves_with_the_warp_and_takes_the_new_turns() {
        let drawn = edit(json!({}));
        let picked = with_mask(
            drawn.clone(),
            "color",
            json!({ "targetX": 300.0, "targetY": 200.0,
            "tolerance": 20.0, "rotation": 0.0, "flipHorizontal": false, "flipVertical": false,
            "orientationSteps": 0 }),
            &drawn,
        );
        let mut turned = picked.clone();
        turned["orientationSteps"] = json!(1);
        turned["rotation"] = json!(3.0);
        let p =
            anchored(&turned, RULE).into_owned()["masks"][0]["subMasks"][0]["parameters"].clone();
        assert_eq!(
            (p["targetX"].as_f64(), p["targetY"].as_f64()),
            (Some(300.0), Some(200.0))
        );
        assert_eq!(
            (p["orientationSteps"].as_u64(), p["rotation"].as_f64()),
            (Some(1), Some(3.0))
        );
    }

    #[test]
    fn the_editor_gets_back_only_what_moved() {
        let drawn = edit(json!({}));
        let mask = with_mask(drawn.clone(), "brush", json!({ "lines": [] }), &drawn);
        let sub_masks = mask["masks"][0]["subMasks"].as_array().unwrap().clone();
        assert!(reanchored(sub_masks.clone(), &geometry_of(&drawn), RULE).is_none());
        let moved = reanchored(
            sub_masks,
            &geometry_of(&json!({ "orientationSteps": 2 })),
            RULE,
        );
        assert_eq!(
            moved.unwrap()[0]["parameters"][ANCHOR]["edit"]["orientationSteps"],
            json!(2)
        );
    }

    /// A spot's strokes in their sub-mask, as the editor sends a patch.
    fn spot(kind: &str, drawn_on: &Value, extra: Value) -> Value {
        let mut parameters = json!({ "lines": [{ "tool": "brush", "brushSize": 30.0, "feather": 0.5,
            "points": [{ "x": 700.0, "y": 300.0 }, { "x": 740.0, "y": 320.0 }] }] });
        for (key, value) in extra.as_object().unwrap() {
            parameters[key] = value.clone();
        }
        parameters[ANCHOR] = anchor_of(drawn_on, RAW);
        json!({ "id": "p", "name": "p", "visible": true, "invert": false, "prompt": "",
                "subMasks": [{ "id": "s", "type": kind, "visible": true, "mode": "additive",
                               "invert": false, "opacity": 100.0, "parameters": parameters }] })
    }

    #[test]
    fn a_clone_spot_and_its_source_stay_on_their_subject() {
        let source = json!({ "sourceX": 560.0, "sourceY": 420.0 });
        let parameters = spot("clone", &json!({}), source)["subMasks"][0]["parameters"].clone();
        assert_follows("clone", parameters.clone(), &changes());
        let drawn = edit(json!({}));
        let scale = PREVIEW as f64;
        for change in changes() {
            let now = edit(change.clone());
            let patch: AiPatchDefinition = serde_json::from_value(spot(
                "clone",
                &drawn,
                json!({ "sourceX": 560.0, "sourceY": 420.0 }),
            ))
            .unwrap();
            let (patch, moved) = anchored_patch(patch, &now, RULE);
            let source = crate::mods::clone_source::source_point(&patch.sub_masks).unwrap();
            let got = (source.0 * scale, source.1 * scale);
            let want = followed(&drawn, &now, (560.0 * scale, 420.0 * scale), scale);
            let miss = (got.0 - want.0).hypot(got.1 - want.1);
            assert!(
                moved || change.get("crop").is_some(),
                "clone after {change} did not move"
            );
            assert!(
                miss < 0.1,
                "clone source after {change}: at {got:?}, content at {want:?} ({miss:.2} px)"
            );
        }
    }

    #[test]
    fn a_heal_spot_and_retouch_strokes_follow_too() {
        let heal = spot(
            "heal",
            &json!({}),
            json!({ "sourceX": 560.0, "sourceY": 420.0 }),
        );
        assert_follows(
            "heal",
            heal["subMasks"][0]["parameters"].clone(),
            &changes(),
        );
        let retouch = spot("retouch", &json!({}), json!({ "intensity": 50.0 }));
        assert_follows(
            "retouch",
            retouch["subMasks"][0]["parameters"].clone(),
            &changes(),
        );
    }

    #[test]
    fn a_liquify_twirl_keeps_its_turn_on_the_photo_after_a_flip() {
        let drawn = edit(json!({}));
        let raw = (RAW.0 as f64, RAW.1 as f64);
        let strokes = |patch: &AiPatchDefinition, now: &Value| {
            let (w, h) = Frame::displayed_size(now, raw);
            let strokes = crate::mods::touch_up::liquify_strokes(&patch.sub_masks, |x, y| {
                crate::image_processing::inverse_transform_point(x, y, w, h, now, RULE)
            });
            let p = &strokes[0].points[0];
            (p.x, p.y, p.radius, p.handedness)
        };
        let patch: AiPatchDefinition =
            serde_json::from_value(spot("liquify", &drawn, json!({ "liquifyMode": "twirl" })))
                .unwrap();
        let before = strokes(&patch, &drawn);
        for change in [
            json!({ "flipHorizontal": true }),
            json!({ "flipVertical": true, "orientationSteps": 1 }),
            json!({ "orientationSteps": 2 }),
        ] {
            let now = edit(change.clone());
            let (moved, _) = anchored_patch(patch.clone(), &now, RULE);
            let after = strokes(&moved, &now);
            assert_eq!(after.3, before.3, "twirl after {change}");
            // `inverse_transform_point` keeps 1.6.6's pixel edges (W - x); the
            // render's are pixel indices (W - 1 - x): a flip is one pixel apart.
            let miss = ((after.0 - before.0) as f64).hypot((after.1 - before.1) as f64);
            assert!(
                miss <= 1.5,
                "liquify after {change}: {miss:.2} px from where it was drawn"
            );
            assert!((after.2 - before.2).abs() < 1e-3);
        }
    }

    #[test]
    fn a_patch_with_no_anchor_is_left_as_it_was_sent() {
        let mut sent = spot(
            "clone",
            &json!({}),
            json!({ "sourceX": 560.0, "sourceY": 420.0 }),
        );
        sent["subMasks"][0]["parameters"]
            .as_object_mut()
            .unwrap()
            .remove(ANCHOR);
        let patch: AiPatchDefinition = serde_json::from_value(sent.clone()).unwrap();
        let (patch, moved) = anchored_patch(patch, &edit(json!({ "orientationSteps": 1 })), RULE);
        assert!(!moved);
        assert_eq!(
            serde_json::to_value(&patch.sub_masks).unwrap(),
            sent["subMasks"]
        );
    }

    /// What a model hands back for a subject at (820, 260): a disc on the
    /// photo after its warp, before its turns, as a PNG data URL.
    fn subject_bitmap() -> String {
        use base64::Engine as _;
        let mask = GrayImage::from_fn(RAW.0, RAW.1, |x, y| {
            let (dx, dy) = (x as f64 - 820.0, y as f64 - 260.0);
            image::Luma([if dx.hypot(dy) < 70.0 { 255 } else { 0 }])
        });
        let mut png = Vec::new();
        mask.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        )
    }

    fn subject() -> Value {
        json!({ "maskDataBase64": subject_bitmap(), "rotation": 0.0, "flipHorizontal": false,
                "flipVertical": false, "orientationSteps": 0,
                "startX": 750.0, "startY": 190.0, "endX": 890.0, "endY": 330.0 })
    }

    #[test]
    fn an_ai_mask_stays_on_its_subject() {
        assert_follows("ai-subject", subject(), &changes());
    }

    #[test]
    fn an_ai_subject_box_stays_around_its_subject() {
        let drawn = edit(json!({}));
        let before = with_mask(drawn.clone(), "ai-subject", subject(), &drawn);
        for change in changes() {
            let mut now = edit(change.clone());
            now["masks"] = before["masks"].clone();
            let resolved = anchored(&now, RULE).into_owned();
            let p = &resolved["masks"][0]["subMasks"][0]["parameters"];
            let [sx, sy, ex, ey] =
                ["startX", "startY", "endX", "endY"].map(|k| p[k].as_f64().unwrap());
            let centre = ((sx + ex) / 2.0, (sy + ey) / 2.0);
            let want = followed(&drawn, &now, (820.0, 260.0), 1.0);
            let miss = (centre.0 - want.0).hypot(centre.1 - want.1);
            assert!(
                miss < 0.1,
                "box after {change}: centre at {centre:?}, subject at {want:?} ({miss:.2} px)"
            );
            assert!(sx < want.0 && want.0 < ex && sy < want.1 && want.1 < ey);
            assert_eq!(
                p["orientationSteps"],
                now.get("orientationSteps").cloned().unwrap_or(json!(0))
            );
        }
    }

    #[test]
    fn an_ai_mask_with_no_anchor_is_left_as_it_was() {
        let mut now = edit(json!({ "orientationSteps": 1, "transformVertical": 20.0 }));
        let drawn = edit(json!({}));
        now["masks"] = with_mask(drawn.clone(), "ai-subject", subject(), &drawn)["masks"].clone();
        now["masks"][0]["subMasks"][0]["parameters"]
            .as_object_mut()
            .unwrap()
            .remove(ANCHOR);
        assert!(matches!(anchored(&now, RULE), Cow::Borrowed(_)));
    }

    #[test]
    fn the_editor_gets_an_ai_mask_back_without_a_grid() {
        let drawn = edit(json!({}));
        let sent =
            with_mask(drawn.clone(), "ai-subject", subject(), &drawn)["masks"][0]["subMasks"]
                .clone();
        let geometry = json!({ "transformVertical": 20.0, "orientationSteps": 1 });
        let moved = reanchored(serde_json::from_value(sent).unwrap(), &geometry, RULE).unwrap();
        let p = &moved[0]["parameters"];
        assert!(p.get(REWARP).is_none());
        assert_eq!(p["orientationSteps"], json!(1));
        assert!(p[BITMAP_WARP].is_object());
    }

    /// A 24 MP photo with one AI mask found before the warp changed, as the
    /// editor keeps it after moving it (`reanchored`): the edit, and the same
    /// photo on the warp the bitmap was found under.
    fn photo_with_a_subject_on_another_warp() -> (Value, Value) {
        use base64::Engine as _;
        let (w, h) = (6000u32, 4000u32);
        // A soft-edged subject, as a segmentation model hands one back.
        let mask = GrayImage::from_fn(w, h, |x, y| {
            let (dx, dy) = (x as f32 - 3400.0, y as f32 - 1900.0);
            let edge = 1100.0 + 90.0 * (dy.atan2(dx) * 9.0).sin() + 6.0 * ((x ^ y) % 7) as f32;
            let v = (edge - dx.hypot(dy)) / 40.0 + 0.5;
            image::Luma([(v.clamp(0.0, 1.0) * 255.0) as u8])
        });
        let mut png = Vec::new();
        mask.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let bitmap = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        let found = edit(json!({}));
        let mut parameters = json!({ "maskDataBase64": bitmap, "rotation": 0.0,
            "flipHorizontal": false, "flipVertical": false, "orientationSteps": 0,
            "startX": 2300.0, "startY": 800.0, "endX": 4500.0, "endY": 3000.0 });
        parameters[ANCHOR] = anchor_of(&found, (w, h));
        let sub_mask = json!({ "id": "s", "type": "ai-subject", "visible": true,
            "mode": "additive", "invert": false, "opacity": 100.0, "parameters": parameters });
        let warp = json!({ "transformVertical": 15.0, "transformDistortion": -20.0,
            "lensDistortionParams": { "k1": -0.08, "k2": 0.02, "k3": 0.0, "model": 0 } });
        let container = |sub_masks: Value| {
            json!([{ "id": "m", "name": "m", "visible": true, "invert": false,
                     "opacity": 100.0, "adjustments": {}, "subMasks": sub_masks }])
        };
        let mut then = found;
        then["masks"] = container(json!([sub_mask.clone()]));
        let mut now = edit(warp);
        let moved = reanchored(vec![sub_mask], &geometry_of(&now), RULE).expect("moved");
        now["masks"] = container(Value::Array(moved));
        (now, then)
    }

    /// What a render's `mask_definitions` costs on a 24 MP photo with one AI
    /// mask, on the warp it was found under and on another, against its budget
    /// (`speed_budgets::MASK_REWARP_MS`). Run by hand on the laptop the
    /// budgets come from (docs/RELEASING.md).
    /// `cargo test --profile measure --lib mods::mask_anchor::tests::rewarp_within_budget -- --ignored --nocapture`
    #[test]
    #[ignore = "timing against the reference laptop's budgets; run by hand"]
    fn rewarp_within_budget() {
        use crate::mods::speed_budgets;
        speed_budgets::full_speed::hold();
        let (now, then) = photo_with_a_subject_on_another_warp();
        let best = |f: &mut dyn FnMut()| {
            (0..20)
                .map(|_| {
                    let at = std::time::Instant::now();
                    f();
                    at.elapsed().as_secs_f64() * 1e3
                })
                .fold(f64::INFINITY, f64::min)
        };
        assert!(matches!(anchored(&then, RULE), Cow::Borrowed(_)));
        assert!(matches!(anchored(&now, RULE), Cow::Owned(_)));
        let bytes = serde_json::to_string(&now).unwrap().len();
        let same = best(&mut || {
            std::hint::black_box(mask_definitions(&then, RULE));
        });
        let other = best(&mut || {
            std::hint::black_box(mask_definitions(&now, RULE));
        });
        let clone = best(&mut || {
            std::hint::black_box(now.clone());
        });
        let resolved = best(&mut || {
            std::hint::black_box(anchored(&now, RULE));
        });
        let sub_mask = now["masks"][0]["subMasks"][0].clone();
        let grid = best(&mut || {
            let mut sub_mask = sub_mask.clone();
            Resolver::new(&now, RULE).rewarp(&mut sub_mask);
            std::hint::black_box(sub_mask);
        });
        let with_grid = anchored(&now, RULE).into_owned();
        let params = &with_grid["masks"][0]["subMasks"][0]["parameters"];
        let read = best(&mut || {
            std::hint::black_box(bitmap_anchor::Rewarp::of(params));
        });
        println!(
            "edit {bytes} bytes: mask_definitions {same:.2} ms on the bitmap's warp, {other:.2} ms on another \
             (anchored {resolved:.2} ms: clone {clone:.2} ms, grid with a sub-mask clone {grid:.2} ms; grid read back {read:.2} ms)"
        );
        let breach = speed_budgets::mask_rewarp_breach(other as f32);
        speed_budgets::assert_none(&breach.into_iter().collect::<Vec<_>>());
    }
}
