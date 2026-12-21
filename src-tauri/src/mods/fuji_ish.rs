//! The Fuji-ish film looks as RAW renderings: RAWmakase's twenty looks
//! measured from a Fujifilm X100F and X100VI (`argentum_engine::rm_film_looks`), picked
//! under Rendering as "Provia-ish", "Classic Chrome-ish" and the rest.
//!
//! An edit names one in `rawToneRendering` as `fujiLook:<name>`, so Copy
//! settings, presets and the edit's history carry it as they carry any
//! rendering, and an edit made before it existed is untouched. It renders as
//! Camera Look does (mode 5 of `ag_stage_tone`): the look's table and curves
//! over DNG Standard, its data in the same GPU buffer (`gpu_data`). Three
//! things of RAWmakase's base (`film_looks::base`) come with it:
//!
//! - **The colour as rawler develops it**: the camera's D65 matrix at every
//!   white (`profile_correction::rows_for` skips the DNG colour correction,
//!   which adapts the as-shot white by Bradford and moved RAWmakase's looks
//!   2.5-4.4 ΔE00 from the camera under tungsten). A chosen camera profile
//!   still applies.
//! - **The body's exposure offset**: Fujifilm bodies whose JPEGs sit above
//!   the X100F's take it on top of DNG Standard's (`curve_for_photo`).
//! - **The body's colour correction**: another make's body RAWmakase
//!   measured against a Fujifilm (the Nikon Z f) has its colours brought to
//!   where the Fujifilm's land before the look (`colour_correction`).

use crate::mods::raw_tone::ToneCurvePoint;
use crate::mods::stamped_cache::{PHOTO_FACTS_KEPT, StampedCache};
use argentum_engine::rm_film_looks::{self, FilmLook};
use serde_json::Value;
use std::sync::OnceLock;

/// What `rawToneRendering` starts with for a Fuji-ish look; its name follows.
pub const PREFIX: &str = "fujiLook:";

/// Whether a `rawToneRendering` value names a Fuji-ish look, known or not.
pub fn is_fuji_look(rendering: &str) -> bool {
    rendering.starts_with(PREFIX)
}

/// The look an edit's rendering names, if it names one this app ships.
pub fn chosen(js: &Value) -> Option<&'static FilmLook> {
    let name = js.get("rawToneRendering")?.as_str()?.strip_prefix(PREFIX)?;
    rm_film_looks::find(name)
}

/// The looks' names, in RAWmakase's order, for the Rendering menu.
pub fn names() -> Vec<String> {
    rm_film_looks::looks()
        .iter()
        .map(|l| l.name.clone())
        .collect()
}

/// Each look's number, as `camera_look::Params::look` carries it: a hash of
/// its GPU data, never 0, so it never takes a fitted look's.
fn numbers() -> &'static [u32] {
    static NUMBERS: OnceLock<Vec<u32>> = OnceLock::new();
    NUMBERS.get_or_init(|| {
        rm_film_looks::looks()
            .iter()
            .map(|l| {
                let bytes: Vec<u8> = l
                    .look
                    .to_gpu()
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect();
                let hash = blake3::hash(&bytes);
                u32::from_le_bytes(hash.as_bytes()[..4].try_into().expect("4 bytes")).max(1)
            })
            .collect()
    })
}

/// The place of the film look numbered `number` in `rm_film_looks::looks()`, from 1: what the
/// engine's `film_look` setting counts by. `None` for a fitted look's number or 0.
pub fn index_of(number: u32) -> Option<u32> {
    let at = numbers().iter().position(|n| *n == number && number != 0)?;
    Some(at as u32 + 1)
}

/// The number a render of `look` carries.
pub fn number_of(look: &FilmLook) -> u32 {
    rm_film_looks::looks()
        .iter()
        .position(|l| std::ptr::eq(l, look))
        .map_or(0, |i| numbers()[i])
}

/// The look numbered `number`, as the shader's buffer holds it.
pub fn gpu_data(number: u32) -> Option<Vec<f32>> {
    let i = numbers().iter().position(|n| *n == number && number != 0)?;
    Some(rm_film_looks::looks()[i].look.to_gpu())
}

/// The DNG Standard curve a look goes over for `photo`: the photo's exposure
/// offset plus its body's (`rm_film_looks::exposure_offset`).
pub fn curve_for_photo(photo: Option<&str>) -> Vec<ToneCurvePoint> {
    let ev = crate::mods::dng_standard::offset_for_photo(photo) + body_offset(photo);
    crate::mods::dng_standard::curve_points(ev)
}

/// The 3 x 3 on linear sRGB a look's base takes for `photo`'s body, if
/// RAWmakase measured it against a Fujifilm (`rm_film_looks::colour_correction`).
pub fn colour_correction(photo: Option<&str>) -> Option<[[f32; 3]; 3]> {
    body(photo).correction
}

/// The body's offset the edit of `photo` takes: one saved before the
/// baseline rule keeps the older release's, as it keeps the camera table's
/// (`dng_standard::offset_for_photo`), since one sits on the other.
fn body_offset(photo: Option<&str>) -> f32 {
    let body = body(photo);
    let new = photo.is_none_or(|photo| {
        crate::mods::highlight_rule::rule_for(Some(photo)).takes_new_baselines()
    });
    if new { body.ev } else { body.ev_before }
}

/// What the looks' base takes from a photo's body.
#[derive(Clone, Copy, Default)]
struct Body {
    ev: f32,
    /// The offset an edit saved before the baseline rule takes.
    ev_before: f32,
    correction: Option<[[f32; 3]; 3]>,
}

/// The photo's body's offset and correction, read from its metadata once per
/// file and kept, since every render asks again (`stamped_cache`: a file
/// replaced at the same path is read again; the last `PHOTO_FACTS_KEPT`
/// files kept).
fn body(photo: Option<&str>) -> Body {
    static KEPT: StampedCache<Body> = StampedCache::new(PHOTO_FACTS_KEPT);
    let Some(photo) = photo else {
        return Body::default();
    };
    let (source, _) = crate::file_management::parse_virtual_path(photo);
    let found = KEPT.get_or_read(&source, || {
        let bytes = crate::file_management::read_file_mapped(&source).map_err(|e| e.to_string())?;
        let facts = crate::mods::dng_standard::facts(&bytes)?;
        Ok(Body {
            ev: rm_film_looks::exposure_offset(&facts.make, &facts.model),
            ev_before: rm_film_looks::exposure_offset_before(&facts.make, &facts.model),
            correction: rm_film_looks::colour_correction(&facts.make, &facts.model),
        })
    });
    match found {
        Ok(found) => found,
        // Not kept: a file that is busy now is read again on the next render.
        Err(e) => {
            log::warn!("Fuji-ish looks: {e}; nothing of the body's for now");
            Body::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_edit_names_a_look_by_prefix_and_name() {
        let js = json!({ "rawToneRendering": "fujiLook:Classic Chrome-ish" });
        assert_eq!(chosen(&js).unwrap().name, "Classic Chrome-ish");
        assert!(chosen(&json!({ "rawToneRendering": "fujiLook:Nostalgic Neg-ish" })).is_some());
        assert!(chosen(&json!({ "rawToneRendering": "fujiLook:Superia-ish" })).is_none());
        assert!(chosen(&json!({ "rawToneRendering": "cameraLook" })).is_none());
        assert!(chosen(&json!({})).is_none());
        assert!(is_fuji_look("fujiLook:anything") && !is_fuji_look("dngStandard"));
        assert_eq!(names().len(), 20);
    }

    /// Every look has a number of its own that finds its data.
    #[test]
    fn each_look_has_its_own_number_and_data() {
        let mut seen = std::collections::HashSet::new();
        for look in rm_film_looks::looks() {
            let n = number_of(look);
            assert!(n != 0 && seen.insert(n), "{}", look.name);
            assert_eq!(gpu_data(n).unwrap(), look.look.to_gpu());
        }
        assert!(gpu_data(0).is_none());
    }

    /// The interface writes a look's rendering with the same prefix.
    #[test]
    fn the_interface_uses_the_same_prefix() {
        let ts = include_str!("../../../src/argentum/editSections.ts");
        assert!(ts.contains(&format!("FUJI_LOOK_PREFIX = '{PREFIX}'")));
    }

    /// Each look rendered by the GPU against its CPU twin (`Look::render`
    /// over the same base), sharpening off, on real RAWs: ΔE00 mean and p99
    /// per look.
    ///
    /// ```text
    /// AG_RAWS="a.CR3;b.CR2" cargo test --lib mods::fuji_ish::tests::sheet_renders_match_the_cpu_twin -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "reads local photos and needs a GPU"]
    fn sheet_renders_match_the_cpu_twin() {
        use crate::mods::camera_look::{stage_for, tone_of};
        use crate::mods::look_check::render_tier;
        use argentum_engine::colour::{
            PROPHOTO_TO_SRGB, SRGB_TO_PROPHOTO, delta_e2000, lab, mul, srgb_decode,
        };
        use std::sync::Arc;
        let raws = std::env::var("AG_RAWS").expect("AG_RAWS");
        let settings = crate::app_settings::AppSettings::default();
        let (ctx, _) = render_tier::device().expect("a GPU");
        let lut = Arc::new(crate::lut_processing::Lut {
            size: 0,
            data: Vec::new(),
        });
        let mut worst = (0f64, 0f64);
        for path in raws.split(';').filter(|p| !p.is_empty()) {
            let name = std::path::Path::new(path)
                .file_name()
                .unwrap()
                .to_string_lossy();
            let bytes = std::fs::read(path).unwrap();
            let decoded = crate::image_loader::load_base_image_from_bytes(
                &bytes, path, false, &settings, None,
            )
            .unwrap();
            let base = tone_of(&curve_for_photo(Some(path)));
            println!("{name}: body offset {:+.2} EV", body_offset(Some(path)));
            for look in rm_film_looks::looks() {
                let keys = json!({
                    "rawToneRendering": format!("{PREFIX}{}", look.name),
                    "agSharpen": { "enabled": false },
                });
                let edit = render_tier::merged(&render_tier::opening_edit(&bytes), &keys);
                let stage = stage_for(&decoded, path, &edit);
                let small = crate::image_processing::downscale_f32_image(
                    &decoded,
                    stage.width,
                    stage.height,
                );
                let renderer = crate::mods::export_precision::HighPrecisionRenderer::new(
                    &ctx,
                    stage.width,
                    stage.height,
                )
                .unwrap();
                let out = render_tier::render(
                    &renderer,
                    &small,
                    render_tier::request(&edit, &bytes, path, &settings, &lut),
                )
                .unwrap();
                let gpu: Vec<[f32; 3]> = out
                    .pixels()
                    .map(|p| [p[0], p[1], p[2]].map(srgb_decode))
                    .collect();
                let mut des: Vec<f64> = gpu
                    .iter()
                    .zip(&stage.linear)
                    .map(|(g, q)| {
                        let model = mul(
                            PROPHOTO_TO_SRGB,
                            look.look.render(&base, mul(SRGB_TO_PROPHOTO, *q)),
                        );
                        delta_e2000(lab(*g), lab(model.map(|v| v.clamp(0., 1.))))
                    })
                    .collect();
                let mean = des.iter().sum::<f64>() / des.len() as f64;
                des.sort_by(f64::total_cmp);
                let p99 = des[des.len() * 99 / 100];
                worst = (worst.0.max(mean), worst.1.max(p99));
                println!(
                    "  {:<20} GPU vs CPU ΔE00 mean {mean:.3}, p99 {p99:.3}",
                    look.name
                );
            }
        }
        println!("worst: mean {:.3}, p99 {:.3}", worst.0, worst.1);
    }

    /// Without a photo there is no body offset: DNG Standard's own curve.
    #[test]
    fn without_a_photo_the_curve_is_dng_standard_s() {
        assert_eq!(
            curve_for_photo(None),
            crate::mods::dng_standard::curve_for_photo(None)
        );
    }
}
