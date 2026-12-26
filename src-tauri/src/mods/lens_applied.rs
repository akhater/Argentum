//! A DNG whose distortion is already corrected. Ours, on RAWmakase's rule.
//!
//! A panorama Lightroom stitched is already straight and says so in its XMP
//! (`aux:DistortionCorrectionAlreadyApplied="True"`), yet keeps the lens's
//! name, so a lens profile would bend it again. The flag goes into the edit
//! as [`KEY`], and `lens_builtin::with_lensfun` then corrects no distortion
//! from a profile. Vignetting, colour fringing, the manual Distortion slider
//! and the DNG's own opcodes stay. As RAWmakase: the sibling vignette and
//! chromatic aberration flags are not read.
//!
//! The key is added where an edit is read from its sidecar (so a saved edit,
//! its export and its thumbnail follow) and by `argentum/lensBuiltin.ts` when
//! a photo opens (an edit not saved yet).

use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;
use rawler::formats::tiff::reader::TiffReader;
use rawler::formats::tiff::{GenericTiffReader, Value as TiffValue};
use rawler::tags::DngTag;
use serde_json::Value;

/// The edit's key: present and true only for such a file.
pub const KEY: &str = "lensDistortionApplied";

/// TIFF's XMP tag, in a DNG's first directory.
const XMP_TAG: u16 = 700;

const RDF: &[u8] = b"http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const AUX: &[u8] = b"http://ns.adobe.com/exif/1.0/aux/";
const META: &[u8] = b"adobe:ns:meta/";
const PROPERTY: &[u8] = b"DistortionCorrectionAlreadyApplied";

/// Adds [`KEY`] to the edit read from `sidecar` when the edit corrects a lens
/// and its photo is such a DNG.
pub fn mark(adjustments: &mut Value, sidecar: &Path) {
    let Some(edit) = adjustments.as_object_mut() else {
        return;
    };
    let corrects_a_lens = edit
        .get("lensDistortionParams")
        .is_some_and(|v| !v.is_null())
        || edit.get(crate::mods::lens_builtin::KEYS[0]) == Some(&Value::Bool(true));
    if edit.contains_key(KEY) || !corrects_a_lens {
        return;
    }
    let photo = sidecar
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(crate::file_management::parse_sidecar_name)
        .map(|(photo, _)| sidecar.with_file_name(photo));
    if photo.is_some_and(|photo| of_file(&photo)) {
        edit.insert(KEY.to_string(), Value::Bool(true));
    }
}

/// Whether the DNG at `photo` says so. False for any other file, and for one
/// only in the cloud, which reading would download.
fn of_file(photo: &Path) -> bool {
    photo
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dng"))
        && !crate::file_management::is_cloud_placeholder(photo)
        && crate::file_management::read_file_mapped(photo).is_ok_and(|bytes| in_file(&bytes))
}

/// Whether `file` is a DNG whose XMP says distortion is already corrected.
pub fn in_file(file: &[u8]) -> bool {
    // A file that is not what it says gives no flag, not a panic out of the
    // parser (as in photo_frame.rs).
    std::panic::catch_unwind(|| {
        if !(file.starts_with(b"II") || file.starts_with(b"MM")) {
            return false;
        }
        let Ok(tiff) = GenericTiffReader::new_with_buffer(file, 0, 0, Some(0)) else {
            return false;
        };
        let root = tiff.root_ifd();
        if root.get_entry(DngTag::DNGVersion).is_none() {
            return false;
        }
        match root.entries.get(&XMP_TAG).map(|entry| &entry.value) {
            Some(TiffValue::Byte(packet) | TiffValue::Undefined(packet)) => {
                std::str::from_utf8(packet).is_ok_and(declares)
            }
            Some(TiffValue::Ascii(text)) => text.strings().first().is_some_and(|s| declares(s)),
            _ => false,
        }
    })
    .unwrap_or(false)
}

#[derive(Clone, Copy, PartialEq)]
enum Element {
    Meta,
    Rdf,
    Description,
    Flag,
    Other,
}

#[derive(Default)]
struct Description {
    about: String,
    attribute: Option<String>,
    child: Option<String>,
}

// RAWmakase 63ff8c1ca, 6ed882c68: crates/rawmakase-model/src/dng.rs
// `xmp_distortion_correction_already_applied`, on quick-xml.
/// The flag on the image's own top-level `rdf:Description`s (those of the
/// subject `rdf:about=""`, else of the first one's), as an attribute or a
/// plain-text child element, which wins. Descriptions nested in a property
/// (history records) are not the image's. Invalid XML says nothing.
fn declares(packet: &str) -> bool {
    let mut reader = NsReader::from_str(packet.trim_end_matches('\0'));
    reader.config_mut().expand_empty_elements = true;
    let mut open: Vec<Element> = Vec::new();
    let mut descriptions: Vec<Description> = Vec::new();
    // The flag element's text, `None` once it turns out not to be plain.
    let mut text: Option<String> = None;
    loop {
        let Ok(event) = reader.read_event() else {
            return false;
        };
        match event {
            Event::Start(e) => {
                let (namespace, name) = reader.resolver().resolve_element(e.name());
                let is = |ns: &[u8], local: &[u8]| {
                    matches!(namespace, ResolveResult::Bound(n) if n.as_ref() == ns)
                        && name.as_ref() == local
                };
                let element = match open.last() {
                    None | Some(Element::Meta) if is(RDF, b"RDF") => Element::Rdf,
                    None if is(META, b"xmpmeta") || is(META, b"xapmeta") => Element::Meta,
                    None => return false,
                    Some(Element::Rdf) if is(RDF, b"Description") => {
                        descriptions.push(described(&reader, &e));
                        Element::Description
                    }
                    Some(Element::Description) if is(AUX, PROPERTY) && !has_rdf(&reader, &e) => {
                        text = Some(String::new());
                        Element::Flag
                    }
                    Some(Element::Flag) => {
                        text = None;
                        Element::Other
                    }
                    _ => Element::Other,
                };
                open.push(element);
            }
            Event::Text(t) if open.last() == Some(&Element::Flag) => {
                if let Some(text) = text.as_mut() {
                    text.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Event::End(_) => {
                if open.pop() == Some(Element::Flag)
                    && let Some(value) = text.take().filter(|t| !t.is_empty())
                    && let Some(description) = descriptions.last_mut()
                {
                    description.child = Some(value);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !open.is_empty() {
        return false;
    }
    let subject = match descriptions.iter().any(|d| d.about.is_empty()) {
        true => "",
        false => descriptions.first().map_or("", |d| &d.about),
    };
    let own = || descriptions.iter().filter(|d| d.about == subject);
    own()
        .filter_map(|d| d.child.as_deref())
        .next_back()
        .or_else(|| own().filter_map(|d| d.attribute.as_deref()).next_back())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
}

/// A top-level description's subject and its flag attribute.
fn described<R>(reader: &NsReader<R>, element: &BytesStart) -> Description {
    let mut description = Description::default();
    for attribute in element.attributes().flatten() {
        let (namespace, name) = reader.resolver().resolve_attribute(attribute.key);
        let ResolveResult::Bound(namespace) = namespace else {
            continue;
        };
        let value = || String::from_utf8_lossy(&attribute.value).into_owned();
        if namespace.as_ref() == RDF && name.as_ref() == b"about" {
            description.about = value();
        } else if namespace.as_ref() == AUX && name.as_ref() == PROPERTY {
            description.attribute = Some(value());
        }
    }
    description
}

/// An element with `rdf:` attributes is a structured value, not plain text.
fn has_rdf<R>(reader: &NsReader<R>, element: &BytesStart) -> bool {
    element.attributes().flatten().any(|a| {
        matches!(reader.resolver().resolve_attribute(a.key).0,
            ResolveResult::Bound(n) if n.as_ref() == RDF)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HEAD: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#;
    const TAIL: &str = "</rdf:RDF></x:xmpmeta>";
    const AUX_NS: &str = r#"xmlns:aux="http://ns.adobe.com/exif/1.0/aux/""#;

    fn packet(body: &str) -> String {
        format!("<?xpacket begin=''?>\n{HEAD}{body}{TAIL}\n<?xpacket end='w'?>")
    }

    fn flag(value: &str) -> String {
        packet(&format!(
            r#"<rdf:Description rdf:about="" {AUX_NS} aux:DistortionCorrectionAlreadyApplied="{value}"/>"#
        ))
    }

    /// A little-endian TIFF of one directory: DNGVersion, unless `dng` is
    /// false, and `xmp` in tag 700.
    fn tiff(dng: bool, xmp: &str) -> Vec<u8> {
        let entries: u16 = 1 + u16::from(dng);
        let at = 8 + 2 + u32::from(entries) * 12 + 4;
        let mut file = b"II*\0\x08\0\0\0".to_vec();
        file.extend(entries.to_le_bytes());
        let mut entry = |tag: u16, kind: u16, count: u32, value: [u8; 4]| {
            file.extend(tag.to_le_bytes());
            file.extend(kind.to_le_bytes());
            file.extend(count.to_le_bytes());
            file.extend(value);
        };
        entry(XMP_TAG, 1, xmp.len() as u32, at.to_le_bytes());
        if dng {
            entry(50706, 1, 4, [1, 4, 0, 0]);
        }
        file.extend([0; 4]);
        file.extend(xmp.as_bytes());
        file
    }

    // RAWmakase 63ff8c1ca, 6ed882c68: crates/rawmakase-model/src/dng.rs
    // `reads_distortion_correction_already_applied_from_embedded_xmp`.
    #[test]
    fn reads_the_flag_from_the_images_own_description() {
        let true_flag = flag("True");
        let element = packet(&format!(
            "<rdf:Description rdf:about='' {AUX_NS}><aux:DistortionCorrectionAlreadyApplied> true </aux:DistortionCorrectionAlreadyApplied></rdf:Description>"
        ));
        let bare = format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description {AUX_NS} aux:DistortionCorrectionAlreadyApplied="True"/></rdf:RDF>"#
        );
        let uuid = packet(&format!(
            r#"<rdf:Description rdf:about="uuid:1" {AUX_NS} aux:DistortionCorrectionAlreadyApplied="True"/>"#
        ));
        let padded = format!("{true_flag}\0\0");
        for xmp in [&true_flag, &element, &bare, &uuid, &padded] {
            assert!(in_file(&tiff(true, xmp)), "{xmp}");
        }

        let overridden = packet(&format!(
            "<rdf:Description {AUX_NS} aux:DistortionCorrectionAlreadyApplied='True'><aux:DistortionCorrectionAlreadyApplied>False</aux:DistortionCorrectionAlreadyApplied></rdf:Description>"
        ));
        let history = packet(&format!(
            "<rdf:Description {AUX_NS}><aux:History><rdf:Seq><rdf:li><rdf:Description aux:DistortionCorrectionAlreadyApplied='True'/></rdf:li></rdf:Seq></aux:History></rdf:Description>"
        ));
        let other_subject = packet(&format!(
            "<rdf:Description rdf:about='' {AUX_NS}/><rdf:Description rdf:about='other' {AUX_NS} aux:DistortionCorrectionAlreadyApplied='True'/>"
        ));
        let other_namespace = packet(
            "<rdf:Description xmlns:aux='http://example.com/' aux:DistortionCorrectionAlreadyApplied='True'/>",
        );
        let cut_off = &true_flag[..true_flag.find(TAIL).unwrap()];
        let absent = packet(&format!("<rdf:Description rdf:about='' {AUX_NS}/>"));
        for xmp in [
            &flag("False"),
            &absent,
            &overridden,
            &history,
            &other_subject,
            &other_namespace,
            &cut_off.to_string(),
            &"not xml at all".to_string(),
            &String::new(),
        ] {
            assert!(!in_file(&tiff(true, xmp)), "{xmp}");
        }
        assert!(!in_file(&tiff(false, &true_flag)), "not a DNG");
        assert!(!in_file(b"II*\0 cut"));
    }

    #[test]
    fn a_saved_edit_of_such_a_dng_is_marked_as_it_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = tiff(true, &flag("True"));
        let edit = json!({ "lensDistortionParams": { "k1": -0.05 } });
        for (name, applies) in [("pano.DNG", true), ("pano.NEF", false)] {
            std::fs::write(dir.path().join(name), &file).unwrap();
            // A virtual copy's sidecar is of the same photo.
            for sidecar in [format!("{name}.agdata"), format!("{name}.a1b2c3.agdata")] {
                let mut read = edit.clone();
                mark(&mut read, &dir.path().join(sidecar));
                assert_eq!(read[KEY] == json!(true), applies, "{name}");
            }
        }
        std::fs::write(dir.path().join("plain.dng"), tiff(true, &flag("False"))).unwrap();
        for (sidecar, edit) in [
            ("plain.dng.agdata", edit.clone()),
            ("pano.DNG.agdata", json!({ "exposure": 1.0 })),
        ] {
            let mut read = edit.clone();
            mark(&mut read, &dir.path().join(sidecar));
            assert_eq!(read, edit, "{sidecar}");
        }
        // Through the sidecar readers the screen, exports and thumbnails use.
        let sidecar = dir.path().join("pano.DNG.agdata");
        let saved = json!({ "version": 1, "rating": 0, "adjustments": edit });
        std::fs::write(&sidecar, saved.to_string()).unwrap();
        let loaded = crate::exif_processing::load_sidecar(&sidecar);
        assert_eq!(loaded.adjustments[KEY], json!(true));
        let peeked = crate::exif_processing::peek_sidecar(&sidecar).unwrap();
        assert_eq!(peeked.adjustments[KEY], json!(true));
    }
}
