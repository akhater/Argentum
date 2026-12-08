//! The Fuji-ish film looks: "Provia-ish", "Classic Chrome-ish" and the other
//! looks RAWmakase measured from a Fujifilm X100F's and X100VI's film
//! simulations, as
//! looks over DNG Standard that the RAW tone stage renders the way it renders
//! a fitted Camera Look (`rm_camera_look::Look`, mode 5 of `ag_stage_tone`).
//!
//! FROM RAWMAKASE
//!
//! RAWmakase `v0.12.0` @ 0170c9c9 (MIT), first shipped in 36e6e4ea ("Build in
//! Fuji-ish film looks measured from an X100F", #1413, v0.10.0); the X100VI's
//! five (Classic Neg-ish, Eterna-ish, Eterna Bleach Bypass-ish, Nostalgic
//! Neg-ish, Reala Ace-ish) and the Nikon Z f's correction (d69b5110) in v0.11.0;
//! the X-T30 II's and X100VI's offsets moved down by as much as their camera
//! table rows rose (d67b5602) in v0.12.0, which edits the app saved before its
//! baseline rule do not take (`exposure_offset_before`):
//! - `assets/looks/fuji-ish/*.xmp`: each look's curves, kept in
//!   `rm_film_looks.tsv` with the camera each was measured on, and its HSV
//!   table, kept in `rm_film_looks.bin`; scripts/rawmakase-film-looks.mjs
//!   writes both from them (DEC-34).
//! - `crates/rawmakase-model/src/camera_profiles/film_looks.rs`: the looks'
//!   names and order; `EXPOSURE`, the Fujifilm bodies whose JPEGs sit above
//!   the X100F's for the same raw data; and `MATRIX`, other makes' bodies
//!   whose colours are brought to where a Fujifilm's land before the look.
//! - `.../camera_profiles/enhanced.rs` `expand` and `decode_table`: the table
//!   attribute's encoding (Adobe's base 85 over zlib) and its layout, which
//!   the script expands as written.
//! - `crates/rawmakase-model/src/color/curve.rs` `NaturalSpline` and
//!   `CurveLut::new`: how a look's curve points become its curve, as written.
//!
//! WHAT CHANGED IN THE COPY
//!
//! - The base is the app's DNG Standard for the photo (as for Camera Look),
//!   with its colour as rawler develops it: one D65 matrix at every white,
//!   which is what RAWmakase's base keeps (`film_looks::base`). The app
//!   handles that, the exposure offset and the colour correction
//!   (src-tauri/src/mods/fuji_ish.rs). RAWmakase multiplies a body's
//!   forward matrix by its correction, in XYZ D50; the app develops to linear
//!   sRGB, so `colour_correction` is the same 3 x 3 carried into linear sRGB.
//! - The red, green and blue curves (Sepia-ish's, Classic Neg-ish's and
//!   Nostalgic Neg-ish's) apply right after the look's own curve.
//!   RAWmakase, as Camera Raw, applies them after the user's Exposure,
//!   Contrast and point curves; with those at rest it is the same render.
//! - No Profile Amount: a look renders at 100%, where RAWmakase's starts.
//! - The tables are kept as fixed point, not as RAWmakase's 32-bit floats:
//!   hue shifts to 1/64 of a degree, saturation and value scales to 1/4096.
//!   As text they cost 0.64 MB compressed in every installer; the rounding
//!   moved no pixel of any look on five test RAWs by more than 0.02 ΔE00.

use crate::rm_camera_look::{CURVE_SAMPLES, Look, TABLE_DIMS};
use std::sync::OnceLock;

/// The group the looks are listed under, as RAWmakase names it.
pub const GROUP: &str = "Fuji-ish";

/// A look RAWmakase ships, by the name its file gives it, and the Fujifilm
/// camera it was measured on.
#[derive(Clone, Debug)]
pub struct FilmLook {
    pub name: String,
    pub camera: String,
    pub look: Look,
}

/// Every look, in RAWmakase's order. Empty only if the table does not read,
/// which the tests catch.
pub fn looks() -> &'static [FilmLook] {
    &data().looks
}

/// The look named `name`, if RAWmakase ships one.
pub fn find(name: &str) -> Option<&'static FilmLook> {
    looks().iter().find(|l| l.name == name)
}

/// The EV a body's JPEGs sit above the X100F's, which the looks were
/// measured on, for the same raw data: RAWmakase `film_looks::exposure`.
/// Only Fujifilm's bodies RAWmakase measured have one; every other is 0.
pub fn exposure_offset(make: &str, model: &str) -> f32 {
    if !make.trim().eq_ignore_ascii_case("Fujifilm") {
        return 0.;
    }
    data()
        .exposure
        .iter()
        .find(|(body, _)| body.eq_ignore_ascii_case(model.trim()))
        .map_or(0., |(_, ev)| *ev)
}

/// The EV an edit the app saved before its baseline rule takes for a body:
/// the older release's (the table's `before` lines), which sat on that
/// release's camera-table offset, or `exposure_offset` where it did not move.
pub fn exposure_offset_before(make: &str, model: &str) -> f32 {
    if !make.trim().eq_ignore_ascii_case("Fujifilm") {
        return 0.;
    }
    data()
        .before
        .iter()
        .find(|(body, _)| body.eq_ignore_ascii_case(model.trim()))
        .map_or_else(|| exposure_offset(make, model), |(_, ev)| *ev)
}

/// The 3 x 3 on linear sRGB (D65) that brings a body's colours to where a
/// Fujifilm's land before the looks: RAWmakase `film_looks::correction`,
/// which is in XYZ D50, carried into linear sRGB through Bradford. Only the
/// bodies RAWmakase measured against a Fujifilm have one.
pub fn colour_correction(make: &str, model: &str) -> Option<[[f32; 3]; 3]> {
    let xyz = data()
        .matrix
        .iter()
        .find(|(m, b, _)| {
            m.eq_ignore_ascii_case(make.trim()) && b.eq_ignore_ascii_case(model.trim())
        })?
        .2;
    let rows = |m: [[f32; 3]; 3]| glam::Mat3::from_cols_array_2d(&m).transpose();
    let to_xyz = rows(crate::colour::BRADFORD_D65_TO_D50) * rows(crate::colour::SRGB_TO_XYZ_D65);
    let m = to_xyz.inverse() * rows(xyz) * to_xyz;
    Some(m.transpose().to_cols_array_2d())
}

struct Data {
    looks: Vec<FilmLook>,
    exposure: Vec<(String, f32)>,
    /// The offsets an edit saved before the app's baseline rule keeps.
    before: Vec<(String, f32)>,
    /// Make, body and the correction in XYZ D50, row by row.
    matrix: Vec<(String, String, [[f32; 3]; 3])>,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        loaded(parse(
            include_str!("rm_film_looks.tsv"),
            include_bytes!("rm_film_looks.bin"),
        ))
    })
}

/// The table as parsed, or an empty one with the error logged, so a bad table
/// loses its film looks without a silent failure.
fn loaded(parsed: Result<Data, String>) -> Data {
    parsed.unwrap_or_else(|err| {
        eprintln!("rm_film_looks: the film look table did not parse, no film looks load: {err}");
        Data {
            looks: Vec::new(),
            exposure: Vec::new(),
            before: Vec::new(),
            matrix: Vec::new(),
        }
    })
}

/// The table's rows: `look` rows as `FilmLook`s, each with the next of
/// `tables`' HSV tables, `exposure` and `before` rows as offsets.
fn parse(text: &str, tables: &[u8]) -> Result<Data, String> {
    let mut tables = decode_tables(tables)?.into_iter();
    let mut data = Data {
        looks: Vec::new(),
        exposure: Vec::new(),
        before: Vec::new(),
        matrix: Vec::new(),
    };
    for (i, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let row: Vec<&str> = line.split('\t').collect();
        let at = |e: String| format!("rm_film_looks.tsv line {}: {e}", i + 1);
        match row.as_slice() {
            ["look", name, camera, curve, red, green, blue] => {
                let table = tables
                    .next()
                    .ok_or_else(|| at("the look has no table".into()))?;
                let look = look_of(curve, [red, green, blue], table).map_err(at)?;
                data.looks.push(FilmLook {
                    name: (*name).into(),
                    camera: (*camera).into(),
                    look,
                });
            }
            ["matrix", make, model, values] => {
                let v: Vec<f32> = values
                    .split(' ')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|e: std::num::ParseFloatError| at(e.to_string()))?;
                let m: [f32; 9] = v
                    .try_into()
                    .map_err(|_| at("a correction is nine values".into()))?;
                let rows = [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]];
                data.matrix.push(((*make).into(), (*model).into(), rows));
            }
            ["exposure", model, ev] => {
                let ev = ev.parse::<f32>().map_err(|e| at(e.to_string()))?;
                data.exposure.push(((*model).into(), ev));
            }
            ["before", model, ev] => {
                let ev = ev.parse::<f32>().map_err(|e| at(e.to_string()))?;
                data.before.push(((*model).into(), ev));
            }
            _ => return Err(at("not a row of this table".into())),
        }
    }
    if tables.next().is_some() {
        return Err("rm_film_looks.bin has more tables than the table has looks".into());
    }
    Ok(data)
}

/// A look from its row's curves and table.
fn look_of(curve: &str, channels: [&str; 3], table: Vec<[f32; 3]>) -> Result<Look, String> {
    let curve = points(curve)?.ok_or("the look has no tone curve")?;
    let channels: Vec<Option<Vec<[f32; 2]>>> = channels
        .iter()
        .map(|c| points(c))
        .collect::<Result<_, _>>()?;
    // A channel the look leaves out is the identity, and so are the three when
    // none of them moves anything (RAWmakase `LookFile::parse`).
    let channels = (!channels.iter().flatten().all(|p| is_identity(p))).then(|| {
        Box::new(std::array::from_fn(|c| match &channels[c] {
            Some(p) => sampled(p),
            None => sampled(&[[0., 0.], [1., 1.]]),
        }))
    });
    let look = Look {
        table,
        curve: sampled(&curve),
        gains: [1.; 3],
        channels,
    };
    if !look.is_whole() {
        return Err("the look is not whole".into());
    }
    Ok(look)
}

/// A curve's points as the table writes them ("x,y" on 0-255, by spaces) on
/// 0..1, or none for "-".
fn points(text: &str) -> Result<Option<Vec<[f32; 2]>>, String> {
    if text == "-" {
        return Ok(None);
    }
    let points = text
        .split(' ')
        .map(|p| {
            let (x, y) = p.split_once(',').ok_or(format!("{p} is not a point"))?;
            let read = |v: &str| v.parse::<f32>().map_err(|e| format!("{p}: {e}"));
            Ok([read(x)? / 255., read(y)? / 255.])
        })
        .collect::<Result<Vec<_>, String>>()?;
    let ordered = points.windows(2).all(|w| w[1][0] > w[0][0]);
    let inside = points.iter().flatten().all(|v| (0. ..=1.).contains(v));
    if points.len() < 2 || !ordered || !inside {
        return Err(format!("{text} is not a curve"));
    }
    Ok(Some(points))
}

/// RAWmakase `ToneCurve::is_identity`: points on the diagonal from black to white.
fn is_identity(points: &[[f32; 2]]) -> bool {
    points.first() == Some(&[0., 0.])
        && points.last() == Some(&[1., 1.])
        && points.iter().all(|p| p[0] == p[1])
}

/// The curve through `points` sampled at `CURVE_SAMPLES` inputs: RAWmakase
/// `CurveLut::new` for a natural, smooth curve, a look's.
fn sampled(points: &[[f32; 2]]) -> Vec<f32> {
    let spline = NaturalSpline::new(points);
    (0..CURVE_SAMPLES)
        .map(|i| spline.evaluate(i as f32 / (CURVE_SAMPLES - 1) as f32))
        .collect()
}

/// Natural cubic spline: zero second derivatives at the two end points,
/// clipped to the output range: RAWmakase `color/curve.rs` `NaturalSpline`.
struct NaturalSpline {
    points: Vec<[f64; 2]>,
    second: Vec<f64>,
}

impl NaturalSpline {
    fn new(points: &[[f32; 2]]) -> Self {
        let points: Vec<_> = points.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        let n = points.len();
        let mut second = vec![0.; n];
        let mut upper = vec![0.; n];
        for i in 1..n - 1 {
            let left = points[i][0] - points[i - 1][0];
            let right = points[i + 1][0] - points[i][0];
            let diagonal = 2. * (left + right) - left * upper[i - 1];
            let rhs = 6.
                * ((points[i + 1][1] - points[i][1]) / right
                    - (points[i][1] - points[i - 1][1]) / left);
            upper[i] = right / diagonal;
            second[i] = (rhs - left * second[i - 1]) / diagonal;
        }
        for i in (1..n - 1).rev() {
            second[i] -= upper[i] * second[i + 1];
        }
        Self { points, second }
    }

    fn evaluate(&self, x: f32) -> f32 {
        let x = x as f64;
        let last = self.points.len() - 1;
        if x <= self.points[0][0] {
            return self.points[0][1] as f32;
        }
        if x >= self.points[last][0] {
            return self.points[last][1] as f32;
        }
        let i = self
            .points
            .partition_point(|p| p[0] <= x)
            .saturating_sub(1)
            .min(last - 1);
        let h = self.points[i + 1][0] - self.points[i][0];
        let a = (self.points[i + 1][0] - x) / h;
        let b = (x - self.points[i][0]) / h;
        (a * self.points[i][1]
            + b * self.points[i + 1][1]
            + ((a * a * a - a) * self.second[i] + (b * b * b - b) * self.second[i + 1]) * h * h
                / 6.)
            .clamp(0., 1.) as f32
    }
}

/// The looks' HSV tables, `rm_film_looks.bin` as scripts/rawmakase-film-looks.mjs
/// `encodeTables` writes it: "AgFL", layout 1, the number of looks, and the
/// fixed-point steps per degree of hue shift and per unit of saturation and
/// value scale (u16); then each look's three planes, hue shift, saturation
/// scale and value scale, a node for each of the table's 72 x 8 x 8 in its
/// order (value, hue, then saturation fastest), stored as the difference
/// from `predict` (16 bits, wrapping), all the high bytes and then all the
/// low bytes.
fn decode_tables(bytes: &[u8]) -> Result<Vec<Vec<[f32; 3]>>, String> {
    let (header, body) = bytes
        .split_at_checked(10)
        .ok_or("rm_film_looks.bin is cut short")?;
    if &header[..5] != b"AgFL\x01" {
        return Err("rm_film_looks.bin is not a layout this engine reads".into());
    }
    let looks = usize::from(header[5]);
    let scale = u16::from_le_bytes([header[8], header[9]]);
    let steps = [u16::from_le_bytes([header[6], header[7]]), scale, scale].map(f32::from);
    let count = TABLE_DIMS.iter().product::<usize>();
    let total = looks * 3 * count;
    if body.len() != total * 2 || steps.contains(&0.) {
        return Err("rm_film_looks.bin is the wrong size".into());
    }
    let (high, low) = body.split_at(total);
    let mut tables = vec![vec![[0f32; 3]; count]; looks];
    let mut plane = vec![0i16; count];
    for (p, (high, low)) in high.chunks(count).zip(low.chunks(count)).enumerate() {
        for n in 0..count {
            plane[n] = i16::from_be_bytes([high[n], low[n]]).wrapping_add(predict(&plane, n));
        }
        let c = p % 3;
        for (node, q) in tables[p / 3].iter_mut().zip(&plane) {
            node[c] = f32::from(*q) / steps[c];
        }
    }
    Ok(tables)
}

/// What node `n` of a plane is predicted to be from the nodes before it:
/// the one at the previous saturation plus the one at the previous hue, less
/// the one at both (the script's `predict`).
fn predict(plane: &[i16], n: usize) -> i16 {
    let [hues, sats, _] = TABLE_DIMS;
    match (!n.is_multiple_of(sats), !(n / sats).is_multiple_of(hues)) {
        (true, true) => plane[n - 1]
            .wrapping_add(plane[n - sats])
            .wrapping_sub(plane[n - sats - 1]),
        (true, false) => plane[n - 1],
        (false, true) => plane[n - sats],
        (false, false) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RAWmakase's twenty, in its order (film_looks.rs `FILES`).
    const NAMES: [&str; 20] = [
        "Provia-ish",
        "Velvia-ish",
        "Astia-ish",
        "Classic Chrome-ish",
        "Pro Neg Hi-ish",
        "Pro Neg Std-ish",
        "Monochrome-ish",
        "Monochrome +Ye-ish",
        "Monochrome +R-ish",
        "Monochrome +G-ish",
        "Acros-ish",
        "Acros +Ye-ish",
        "Acros +R-ish",
        "Acros +G-ish",
        "Sepia-ish",
        "Classic Neg-ish",
        "Eterna-ish",
        "Eterna Bleach Bypass-ish",
        "Nostalgic Neg-ish",
        "Reala Ace-ish",
    ];

    /// Every look reads and is whole, under the name it is listed by.
    #[test]
    fn every_look_reads() {
        let names: Vec<&str> = looks().iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, NAMES);
        assert_eq!(data().exposure.len(), 16);
        for (i, l) in looks().iter().enumerate() {
            assert!(l.look.is_whole(), "{}", l.name);
            assert_eq!(
                l.camera,
                if i < 15 { "X100F" } else { "X100VI" },
                "{}",
                l.name
            );
        }
    }

    /// Every node reads back as a whole number of its fixed-point steps, one
    /// table for each look.
    #[test]
    fn tables_read_back_in_fixed_point_steps() {
        let tables = decode_tables(include_bytes!("rm_film_looks.bin")).unwrap();
        assert_eq!(tables.len(), NAMES.len());
        for (table, look) in tables.iter().zip(looks()) {
            assert_eq!(table, &look.look.table, "{}", look.name);
            for node in table {
                for (v, steps) in node.iter().zip([64., 4096., 4096.]) {
                    assert_eq!((v * steps).fract(), 0., "{} {v}", look.name);
                }
            }
        }
    }

    /// The black and white looks take saturation to 0 (the colour filter is
    /// in their value scales); the colour ones keep colour. Sepia-ish, Classic
    /// Neg-ish and Nostalgic Neg-ish have red, green and blue curves
    /// (RAWmakase's `every_look_parses_and_composes`).
    #[test]
    fn black_and_white_looks_are_grey_and_only_sepia_tints() {
        for l in looks() {
            let grey = l.name.starts_with("Monochrome")
                || l.name.starts_with("Acros")
                || l.name.starts_with("Sepia");
            let colourless = l.look.table.iter().all(|n| n[1] == 0.);
            assert_eq!(grey, colourless, "{}", l.name);
            let tinted = matches!(
                l.name.as_str(),
                "Classic Neg-ish" | "Nostalgic Neg-ish" | "Sepia-ish"
            );
            assert_eq!(l.look.channels.is_some(), tinted, "{}", l.name);
        }
        // Sepia's tint is warm: its red curve lifts mid grey above its blue.
        let sepia = &find("Sepia-ish").unwrap().look;
        let curves = sepia.channels.as_deref().unwrap();
        let mid = CURVE_SAMPLES / 2;
        assert!(
            curves[0][mid] > curves[2][mid] + 0.02,
            "{} {}",
            curves[0][mid],
            curves[2][mid]
        );
    }

    /// Provia-ish's curve goes through its file's points, between which the
    /// natural spline runs.
    #[test]
    fn a_curve_goes_through_its_points() {
        let provia = &find("Provia-ish").unwrap().look;
        let at = |x: f32| {
            let p = x * (CURVE_SAMPLES - 1) as f32;
            let i = p as usize;
            provia.curve[i] + (provia.curve[i + 1] - provia.curve[i]) * (p - i as f32)
        };
        for (x, y) in [(18.054, 7.709), (124.885, 123.076), (226.176, 228.442)] {
            assert!((at(x / 255.) - y / 255.).abs() < 1e-4, "{x} {y}");
        }
        assert_eq!(provia.curve[0], 0.);
        assert_eq!(provia.curve[CURVE_SAMPLES - 1], 1.);
    }

    #[test]
    fn listed_fujifilm_bodies_take_their_offset_and_others_none() {
        assert_eq!(exposure_offset("FUJIFILM", "X-T5"), 0.25);
        assert_eq!(exposure_offset("Fujifilm", " X-T30 II "), 0.25);
        assert_eq!(exposure_offset("FUJIFILM", "X100VI"), 0.2);
        assert_eq!(exposure_offset("FUJIFILM", "X100F"), 0.);
        assert_eq!(exposure_offset("Canon", "X-T5"), 0.);
    }

    /// An edit saved before the app's baseline rule keeps v0.11.0's offsets
    /// where v0.12.0 moved them, and takes the others as they are.
    #[test]
    fn edits_before_the_baseline_rule_keep_the_older_offsets() {
        assert_eq!(exposure_offset_before("Fujifilm", " X-T30 II "), 0.4);
        assert_eq!(exposure_offset_before("FUJIFILM", "X100VI"), 0.25);
        assert_eq!(exposure_offset_before("FUJIFILM", "X-T5"), 0.25);
        assert_eq!(exposure_offset_before("FUJIFILM", "X100F"), 0.);
        assert_eq!(exposure_offset_before("Canon", "X100VI"), 0.);
    }

    /// The Nikon Z f's correction, carried into linear sRGB, keeps white and
    /// moves colours as RAWmakase's does in XYZ: the same map either way.
    #[test]
    fn a_measured_body_s_correction_keeps_white() {
        let m = colour_correction("Nikon", " Z f ").unwrap();
        let white = crate::colour::mul(m, [1., 1., 1.]);
        assert!(white.iter().all(|v| (v - 1.).abs() < 2e-3), "{white:?}");
        let red = crate::colour::mul(m, [0.5, 0.1, 0.1]);
        assert!(
            red.iter()
                .zip([0.5, 0.1, 0.1])
                .any(|(a, b)| (a - b).abs() > 1e-3)
        );
        // The same as RAWmakase's correction applied in XYZ D50.
        let xyz = |p| {
            crate::colour::mul(
                crate::colour::BRADFORD_D65_TO_D50,
                crate::colour::mul(crate::colour::SRGB_TO_XYZ_D65, p),
            )
        };
        let theirs = crate::colour::mul(data().matrix[0].2, xyz([0.5, 0.1, 0.1]));
        let ours = xyz(red);
        assert!(
            ours.iter().zip(theirs).all(|(a, b)| (a - b).abs() < 1e-4),
            "{ours:?} {theirs:?}"
        );
        assert!(colour_correction("FUJIFILM", "X-T5").is_none());
    }

    #[test]
    fn a_damaged_row_or_tables_file_is_refused() {
        let none = b"AgFL\x01\x00\x40\x00\x00\x10";
        let bin = include_bytes!("rm_film_looks.bin");
        assert!(parse("look\tA\tX100F\t0,0 255,255\t-\t-\t-", none).is_err());
        assert!(parse("look\tA\tX100F\t0,0\t-\t-\t-", bin).is_err());
        assert!(parse("matrix\tNikon\tZ f\t1 0 0", none).is_err());
        assert!(parse("exposure\tX-T5\tlots", none).is_err());
        assert!(parse("anything", none).is_err());
        assert!(parse("", none).is_ok());
        // More tables than looks, a cut file, another layout.
        assert!(parse("", bin).is_err());
        assert!(decode_tables(&bin[..bin.len() - 1]).is_err());
        assert!(decode_tables(b"AgFL\x02\x00\x40\x00\x00\x10").is_err());
    }

    /// A table that does not parse loads no film looks, and does not panic.
    #[test]
    fn a_malformed_table_loads_no_looks() {
        let bin = include_bytes!("rm_film_looks.bin");
        let parsed = parse("look\tnot a row", &bin[..bin.len() - 1]);
        assert!(parsed.is_err());
        let empty = loaded(parsed);
        assert!(empty.looks.is_empty());
        assert!(empty.exposure.is_empty());
        assert!(empty.before.is_empty());
        assert!(empty.matrix.is_empty());
    }
}
