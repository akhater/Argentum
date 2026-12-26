use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::file_management;
use crate::formats::is_raw_file;
use crate::image_processing::{ImageFlag, ImageMetadata};
use crate::mods::apex_aperture::apex_aperture_text;
use crate::tagging::{COLOR_TAG_PREFIX, USER_TAG_PREFIX};
use chrono::{DateTime, Local, LocalResult, NaiveDateTime, TimeZone, Utc};
use exif::{Exif, In, Value};
use image::ImageDecoder;
use little_exif::exif_tag::ExifTag;
use little_exif::filetype::FileExtension;
use little_exif::ifd::ExifTagGroup;
use little_exif::metadata::Metadata;
use little_exif::rational::{iR64, uR64};
use quick_xml::escape::{escape, unescape};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use rawler::decoders::RawMetadata;
use rawler::exif::ExifGPS;
use rawler::lens::LensDescription;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
struct CachedExifEntry {
    mtime_ns: u128,
    size: u64,
    data: HashMap<String, String>,
}

struct ExifCacheState {
    cache: HashMap<PathBuf, HashMap<String, CachedExifEntry>>,
    dirty: HashSet<PathBuf>,
    cache_dir: Option<PathBuf>,
}

impl ExifCacheState {
    fn get_cache_file_path(&self, folder: &Path) -> Option<PathBuf> {
        let base_dir = self.cache_dir.as_ref()?;
        let hash = blake3::hash(folder.to_string_lossy().as_bytes())
            .to_hex()
            .to_string();
        Some(base_dir.join(format!("{}.json", hash)))
    }
}

fn get_exif_cache() -> &'static Mutex<ExifCacheState> {
    static EXIF_CACHE: OnceLock<Mutex<ExifCacheState>> = OnceLock::new();
    EXIF_CACHE.get_or_init(|| {
        std::thread::spawn(|| {
            loop {
                std::thread::sleep(Duration::from_secs(3));
                flush_all_dirty_caches();
            }
        });

        Mutex::new(ExifCacheState {
            cache: HashMap::new(),
            dirty: HashSet::new(),
            cache_dir: None,
        })
    })
}

pub fn initialize_cache_dir(cache_dir: PathBuf) {
    let dir = cache_dir.join("exif");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut state) = get_exif_cache().lock() {
        state.cache_dir = Some(dir);
    }
}

pub fn flush_all_dirty_caches() {
    flush_dirty(get_exif_cache());
}

fn flush_dirty(cache: &Mutex<ExifCacheState>) {
    let mut state = match cache.lock() {
        Ok(s) => s,
        Err(_) => return,
    };

    let dirty_folders: Vec<PathBuf> = state.dirty.drain().collect();
    let mut to_write = Vec::new();

    for folder in &dirty_folders {
        if let Some(folder_map) = state.cache.get(folder)
            && !folder_map.is_empty()
            && let Some(cache_path) = state.get_cache_file_path(folder)
        {
            to_write.push((cache_path, folder_map.clone()));
        }
    }

    drop(state);

    for (path, map) in to_write {
        write_cache_file(&path, &map);
    }
}

/// A folder's EXIF cache, whole or not at all. Only a cache (rebuilt from the
/// photos), so a failure is logged and the flush goes on.
// RapidRAW 922fb901: src-tauri/src/exif_processing.rs (flush_all_dirty_caches)
fn write_cache_file(path: &Path, map: &HashMap<String, CachedExifEntry>) {
    let written = serde_json::to_string(map)
        .map_err(std::io::Error::other)
        .and_then(|json| crate::mods::atomic_write::write_atomic(path, json));
    if let Err(e) = written {
        log::warn!("Could not write the EXIF cache {}: {}", path.display(), e);
    }
}

#[cfg(test)]
mod cache_file_tests {
    /// What was read since the last timed flush reaches the disk when the
    /// flush is called, as it is on quit.
    #[test]
    fn a_flush_writes_the_folders_read_since_the_last_one() {
        use super::{CachedExifEntry, ExifCacheState};
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("photos");
        // Its own state, so no other test shares the cache or its directory.
        let mut state = ExifCacheState {
            cache: Default::default(),
            dirty: Default::default(),
            cache_dir: Some(dir.path().join("cache")),
        };
        std::fs::create_dir_all(state.cache_dir.as_ref().unwrap()).unwrap();
        state.cache.entry(folder.clone()).or_default().insert(
            "a.jpg".to_string(),
            CachedExifEntry {
                mtime_ns: 1,
                size: 1,
                data: [("Make".to_string(), "Test".to_string())].into(),
            },
        );
        state.dirty.insert(folder);
        let state = std::sync::Mutex::new(state);

        super::flush_dirty(&state);

        let written = std::fs::read_dir(dir.path().join("cache")).unwrap().count();
        assert_eq!(written, 1);
        assert!(state.lock().unwrap().dirty.is_empty());
    }

    /// A folder's EXIF cache that cannot be replaced is left as it was, with
    /// no temporary file beside it.
    #[test]
    fn a_cache_file_that_cannot_be_replaced_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the cache file goes: it can never be replaced.
        let cache = dir.path().join("folder.json");
        std::fs::create_dir(&cache).unwrap();
        std::fs::write(cache.join("inside"), "x").unwrap();

        super::write_cache_file(&cache, &std::collections::HashMap::new());

        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("folder.json")]);
    }
}

fn load_rrcache_for_folder(folder: &Path) {
    let mut cache_path = None;

    if let Ok(state) = get_exif_cache().lock() {
        if state.cache.contains_key(folder) {
            return;
        }
        cache_path = state.get_cache_file_path(folder);
    }

    let Some(path) = cache_path else {
        return;
    };

    let loaded_map = if let Ok(content) = std::fs::read_to_string(&path) {
        serde_json::from_str::<HashMap<String, CachedExifEntry>>(&content).unwrap_or_default()
    } else {
        HashMap::new()
    };

    if let Ok(mut state) = get_exif_cache().lock() {
        state
            .cache
            .entry(folder.to_path_buf())
            .or_insert(loaded_map);
    }
}

fn get_file_stamp(path: &Path) -> Option<(u128, u64)> {
    let meta = fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((mtime_ns, meta.len()))
}

fn get_exif_from_rrcache(image_path: &Path) -> Option<HashMap<String, String>> {
    let folder = image_path.parent()?;
    let filename = image_path.file_name()?.to_string_lossy().to_string();

    let (current_mtime, current_size) = get_file_stamp(image_path)?;

    load_rrcache_for_folder(folder);

    let mut state = get_exif_cache().lock().ok()?;
    let folder_map = state.cache.get_mut(folder)?;

    if let Some(entry) = folder_map.get(&filename) {
        if entry.mtime_ns == current_mtime && entry.size == current_size {
            return Some(entry.data.clone());
        }

        folder_map.remove(&filename);
        state.dirty.insert(folder.to_path_buf());
    }

    None
}

fn save_exif_to_rrcache(image_path: &Path, exif: HashMap<String, String>) {
    let Some(folder) = image_path.parent() else {
        return;
    };
    let Some(filename) = image_path.file_name() else {
        return;
    };

    let Some((mtime_ns, size)) = get_file_stamp(image_path) else {
        return;
    };

    load_rrcache_for_folder(folder);

    let mut state = match get_exif_cache().lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    let folder_map = state.cache.entry(folder.to_path_buf()).or_default();
    folder_map.insert(
        filename.to_string_lossy().to_string(),
        CachedExifEntry {
            mtime_ns,
            size,
            data: exif,
        },
    );
    state.dirty.insert(folder.to_path_buf());
}

pub fn truncate_large_exif(value: &str) -> String {
    if value.len() <= 500 {
        return value.to_string();
    }

    let mut start_idx = 200;
    while !value.is_char_boundary(start_idx) {
        start_idx -= 1;
    }

    let mut end_idx = value.len() - 200;
    while !value.is_char_boundary(end_idx) {
        end_idx += 1;
    }

    if start_idx < end_idx {
        let start_str = &value[..start_idx];
        let end_str = &value[end_idx..];
        return format!("{}...{}", start_str, end_str);
    }

    value.to_string()
}

/// What an unreadable sidecar's readable keys are laid over.
fn sidecar_base() -> serde_json::Map<String, serde_json::Value> {
    match serde_json::to_value(ImageMetadata::default()) {
        Ok(serde_json::Value::Object(base)) => base,
        _ => serde_json::Map::new(),
    }
}

/// A photo's sidecar as far as it reads, writing nothing: no rescue copy, no
/// heal. For code that only looks (a thumbnail and its cache key); anything
/// that may save reads with `load_sidecar`. `None` when there is none or it
/// does not read at all.
pub fn peek_sidecar(sidecar_path: &Path) -> Option<ImageMetadata> {
    let content = crate::mods::safe_fs::read_to_string_capped(
        sidecar_path,
        crate::mods::safe_fs::MAX_SIDECAR_BYTES,
    )
    .ok()?;
    let (mut meta, _): (ImageMetadata, _) =
        crate::mods::salvage::readable(&content, sidecar_base)?;
    crate::mods::lens_applied::mark(&mut meta.adjustments, sidecar_path);
    Some(meta)
}

/// A photo's sidecar for code that only shows it: an empty edit when there is
/// none or it cannot be read. Anything that writes the sidecar back reads with
/// `try_load_sidecar` (mods/sidecar_read.rs).
pub fn load_sidecar(sidecar_path: &Path) -> ImageMetadata {
    try_load_sidecar(sidecar_path)
        .unwrap_or_else(|e| crate::mods::sidecar_read::shown_empty(sidecar_path, &e))
}

/// A photo's sidecar: an empty edit when there is none, read as far as it goes
/// when it is there, an error when it is there but cannot be read, so a pass
/// that writes it back writes nothing.
pub fn try_load_sidecar(sidecar_path: &Path) -> std::io::Result<ImageMetadata> {
    let (meta, healed) = read_sidecar(sidecar_path)?;
    if healed {
        heal_sidecar(sidecar_path);
    }
    Ok(meta)
}

/// Writes a sidecar's over-long EXIF values back shortened, only when no pass
/// holds the sidecar: a write here would undo that pass's change, and a pass
/// that saves writes them shortened anyway.
// RapidRAW 922fb901: src-tauri/src/exif_processing.rs (load_sidecar)
fn heal_sidecar(sidecar_path: &Path) {
    let Some(_sidecar) = crate::mods::write_locks::try_lock_sidecar(sidecar_path) else {
        return;
    };
    let Ok((current, true)) = read_sidecar(sidecar_path) else {
        return;
    };
    let written = serde_json::to_string_pretty(&current)
        .map_err(std::io::Error::other)
        .and_then(|json| crate::mods::atomic_write::write_atomic(sidecar_path, json));
    match written {
        Ok(()) => log::info!(
            "Auto-healed bloated sidecar for: {}",
            sidecar_path.display()
        ),
        Err(e) => log::warn!("Could not rewrite {}: {}", sidecar_path.display(), e),
    }
}

/// `try_load_sidecar` without the heal's write: the sidecar, and whether an
/// over-long EXIF value was shortened in it.
fn read_sidecar(sidecar_path: &Path) -> std::io::Result<(ImageMetadata, bool)> {
    let Some(content) = crate::mods::sidecar_read::read_text(sidecar_path)? else {
        return Ok((ImageMetadata::default(), false));
    };

    // A sidecar that does not read is kept aside and read key by key, so a
    // later save cannot write a blank edit over it (mods/salvage.rs).
    let mut meta: ImageMetadata =
        crate::mods::salvage::read_or_keep(sidecar_path, &content, sidecar_base);
    let mut healed = false;
    // A key this release retired is not kept for a newer one (mods/retired_keys.rs).
    crate::mods::retired_keys::strip(&mut meta.extra, crate::mods::retired_keys::EDIT);

    if let Some(ref mut exif_map) = meta.exif {
        for val in exif_map.values_mut() {
            if val.len() > 500 {
                *val = truncate_large_exif(val);
                healed = true;
            }
        }
    }

    crate::mods::lens_applied::mark(&mut meta.adjustments, sidecar_path);

    Ok((meta, healed))
}

/// `try_load_sidecar`, with the photo's EXIF when the sidecar has none. Runs
/// under the sidecar's lock, so it only reads the EXIF: the caller writes it.
pub fn try_load_sidecar_with_exif(
    sidecar_path: &Path,
    source_path: &Path,
) -> std::io::Result<ImageMetadata> {
    let mut meta = try_load_sidecar(sidecar_path)?;

    if meta.exif.is_none() {
        if let Some(cached_exif) = read_rrexif_sidecar(source_path) {
            meta.exif = Some(cached_exif);
        } else {
            // RapidRAW 922fb901: src-tauri/src/exif_processing.rs (fill_missing_exif)
            let source_path_str = source_path.to_string_lossy();
            let extracted_exif =
                if let Ok(mmap) = crate::file_management::read_file_mapped(source_path) {
                    extract_exif(&source_path_str, &mmap)
                } else if let Ok(bytes) = std::fs::read(source_path) {
                    extract_exif(&source_path_str, &bytes)
                } else {
                    std::collections::HashMap::new()
                };

            if !extracted_exif.is_empty() {
                meta.exif = Some(extracted_exif);
            }
        }
    }

    Ok(meta)
}

pub fn write_sidecar(
    sidecar_path: &Path,
    source_path: &Path,
    metadata: &ImageMetadata,
) -> std::io::Result<()> {
    if is_default_sidecar(sidecar_path, source_path, metadata) {
        // RapidRAW ad1dc9b9: src-tauri/src/metadata/sidecar.rs (not poisoned by a panic)
        let _layout = crate::mods::write_locks::lock_sidecar_layout();
        if !has_virtual_copy_sidecars(source_path) {
            return match fs::remove_file(sidecar_path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
    }

    // Argentum: the photo's highlight rule, from the sidecar this replaces
    // (mods/highlight_rule.rs). A virtual copy's sidecar carries none: the
    // decode reads the photo's own, stamped before a copy's first edit is
    // saved (`keep_for_copy`). One that can't be read now fails the save.
    let own = sidecar_path == crate::file_management::sidecar_for(source_path, None);
    let mark = if own {
        crate::mods::highlight_rule::stamped(sidecar_path)?
    } else {
        if !metadata.holds_no_edit() {
            crate::mods::highlight_rule::keep_for_copy(source_path, sidecar_path);
        }
        None
    };
    let stamped;
    let metadata = if metadata.ag_highlights == mark {
        metadata
    } else {
        stamped = ImageMetadata {
            ag_highlights: mark,
            ..metadata.clone()
        };
        &stamped
    };

    let json = serde_json::to_string_pretty(metadata).map_err(std::io::Error::other)?;
    crate::mods::atomic_write::write_atomic(sidecar_path, json)
}

fn has_virtual_copy_sidecars(source_path: &Path) -> bool {
    let (Some(parent), Some(file_name)) = (source_path.parent(), source_path.file_name()) else {
        return true;
    };
    let file_name = file_name.to_string_lossy();
    file_management::virtual_copy_sidecars_in(parent)
        .map_or(true, |copies| copies.iter().any(|(photo, _)| *photo == file_name))
}

fn is_default_sidecar(sidecar_path: &Path, source_path: &Path, metadata: &ImageMetadata) -> bool {
    if sidecar_path != crate::file_management::sidecar_for(source_path, None) {
        return false;
    }
    if metadata.rating != 0
        || metadata.flag.is_some()
        || metadata.tags.as_ref().is_some_and(|tags| !tags.is_empty())
        || !metadata.holds_no_edit()
    {
        return false;
    }

    let Some(sidecar_exif) = &metadata.exif else {
        return true;
    };

    if file_management::is_cloud_placeholder(source_path) {
        return false;
    }
    let source_path_str = source_path.to_string_lossy();
    let file_exif = if let Ok(mmap) = file_management::read_file_mapped(source_path) {
        read_exif_data_from_bytes(&source_path_str, &mmap)
    } else if let Ok(bytes) = fs::read(source_path) {
        read_exif_data_from_bytes(&source_path_str, &bytes)
    } else {
        return false;
    };

    !file_exif.is_empty() && &file_exif == sidecar_exif
}

fn to_ur64(val: &exif::Rational) -> uR64 {
    uR64 {
        nominator: val.num,
        denominator: val.denom,
    }
}

fn to_ir64(val: &exif::SRational) -> iR64 {
    iR64 {
        nominator: val.num,
        denominator: val.denom,
    }
}

fn rawler_to_ur64(val: rawler::formats::tiff::Rational) -> uR64 {
    uR64 {
        nominator: val.n,
        denominator: val.d,
    }
}

fn rawler_to_ir64(val: rawler::formats::tiff::SRational) -> iR64 {
    iR64 {
        nominator: val.n,
        denominator: val.d,
    }
}

fn clean_creation_datetime_str(s: &str) -> &str {
    s.trim().trim_matches('"').trim_matches('\'').trim()
}

const EXIF_DATETIME_FORMAT: &str = "%Y:%m:%d %H:%M:%S";

fn format_creation_datetime(s: &str, format: &str) -> String {
    if let Some(dt) = parse_creation_datetime(s) {
        return dt.format(format).to_string();
    }
    clean_creation_datetime_str(s).to_string()
}

fn fmt_date_str(s: String) -> String {
    format_creation_datetime(&s, "%Y-%m-%d %H:%M:%S")
}

fn normalize_creation_datetime(s: &str) -> Option<String> {
    let normalized = s.replace('T', " ");
    let (date, time) = normalized.split_once(' ')?;
    Some(format!("{} {}", date.replace(':', "-"), time))
}

fn parse_creation_datetime(s: &str) -> Option<NaiveDateTime> {
    let clean = clean_creation_datetime_str(s);
    if clean.is_empty() {
        return None;
    }

    let normalized = normalize_creation_datetime(clean);
    for candidate in std::iter::once(clean).chain(normalized.as_deref()) {
        for format in [
            "%Y:%m:%d %H:%M:%S",
            "%Y:%m:%d %H:%M:%S%.f",
            "%Y-%m-%d %H:%M:%S",
            "%Y-%m-%d %H:%M:%S%.f",
        ] {
            if let Ok(dt) = NaiveDateTime::parse_from_str(candidate, format) {
                return Some(dt);
            }
        }
    }

    None
}

fn creation_datetime_to_utc(dt: NaiveDateTime) -> DateTime<Utc> {
    match Local.from_local_datetime(&dt) {
        LocalResult::Single(local_dt) | LocalResult::Ambiguous(local_dt, _) => {
            local_dt.with_timezone(&Utc)
        }
        LocalResult::None => DateTime::from_naive_utc_and_offset(dt, Utc),
    }
}

fn parse_creation_field(field: &exif::Field) -> Option<DateTime<Utc>> {
    parse_creation_datetime(&field.display_value().to_string()).map(creation_datetime_to_utc)
}

fn parse_raw_creation_date(date_str: Option<&str>) -> Option<DateTime<Utc>> {
    parse_creation_datetime(date_str?).map(creation_datetime_to_utc)
}

fn clean_ascii_value(value: &exif::Value) -> Option<String> {
    let exif::Value::Ascii(ref components) = *value else {
        return None;
    };

    let cleaned: Vec<String> = components
        .iter()
        .map(|c| {
            String::from_utf8_lossy(c)
                .trim_matches(char::from(0))
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect();

    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.join(" "))
    }
}

fn rational_to_f32_checked(r: &exif::Rational) -> Option<f32> {
    if r.denom == 0 {
        None
    } else {
        Some(r.num as f32 / r.denom as f32)
    }
}

/// ApertureValue or MaxApertureValue as kamadak reads it, listed as an f-number.
/// None for any other tag or a value that is not a number.
fn apex_aperture_field_text(field: &exif::Field) -> Option<String> {
    if !matches!(
        field.tag,
        exif::Tag::ApertureValue | exif::Tag::MaxApertureValue
    ) {
        return None;
    }
    let exif::Value::Rational(ref v) = field.value else {
        return None;
    };
    v.first()
        .and_then(rational_to_f32_checked)
        .and_then(apex_aperture_text)
}

fn rawler_rational_to_f32_checked(r: &rawler::formats::tiff::Rational) -> Option<f32> {
    if r.d == 0 {
        None
    } else {
        Some(r.n as f32 / r.d as f32)
    }
}

fn format_min_max(min: f32, max: f32, tolerance: f32) -> String {
    if (min - max).abs() < tolerance {
        format!("{min}")
    } else {
        format!("{min}-{max}")
    }
}

fn format_lens_spec(focal_min: f32, focal_max: f32, aperture: Option<(f32, f32)>) -> String {
    let mut spec = format!("{} mm", format_min_max(focal_min, focal_max, 0.01));
    if let Some((amin, amax)) = aperture {
        spec.push_str(&format!(", f/{}", format_min_max(amin, amax, 0.01)));
    }
    spec
}

fn format_lens_specification(components: &[exif::Rational]) -> Option<String> {
    if components.len() < 4 {
        return None;
    }

    let focal_min = rational_to_f32_checked(&components[0])?;
    let focal_max = rational_to_f32_checked(&components[1])?;
    let aperture =
        rational_to_f32_checked(&components[2]).zip(rational_to_f32_checked(&components[3]));

    Some(format_lens_spec(focal_min, focal_max, aperture))
}

pub fn read_exif(file_bytes: &[u8]) -> Option<Exif> {
    let exifreader = exif::Reader::new();
    exifreader
        .read_from_container(&mut Cursor::new(file_bytes))
        .ok()
}

pub fn read_raw_metadata(file_bytes: &[u8]) -> Option<RawMetadata> {
    raw_metadata_from_source(&rawler::rawsource::RawSource::new_from_slice(file_bytes))
}

fn read_raw_metadata_from_path(path_str: &str) -> Option<RawMetadata> {
    raw_metadata_from_source(&rawler::rawsource::RawSource::new(Path::new(path_str)).ok()?)
}

fn raw_metadata_from_source(raw_source: &rawler::rawsource::RawSource) -> Option<RawMetadata> {
    let loader = rawler::RawLoader::new();
    let decoder = loader.get_decoder(raw_source).ok()?;
    decoder.raw_metadata(raw_source, &Default::default()).ok()
}

fn insert_missing_lens_fields(map: &mut HashMap<String, String>, lens: &LensDescription) {
    let rat =
        |r: &rawler::formats::tiff::Rational| rawler_rational_to_f32_checked(r).unwrap_or(0.0);

    let aperture = (rat(&lens.aperture_range[0]), rat(&lens.aperture_range[1]));
    let spec = format_lens_spec(
        rat(&lens.focal_range[0]),
        rat(&lens.focal_range[1]),
        Some(aperture).filter(|(amin, amax)| *amin > 0.0 || *amax > 0.0),
    );

    for (key, val) in [
        ("LensModel", lens.lens_model.as_str()),
        ("LensMake", lens.lens_make.as_str()),
        ("LensSpecification", spec.as_str()),
    ] {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            map.entry(key.to_string())
                .or_insert_with(|| truncate_large_exif(trimmed));
        }
    }
}

// RapidRAW 8e84c0aa3: src-tauri/src/metadata/exif_processing.rs (ShutterSpeedValue is
// APEX, not seconds: mods/apex_exposure.rs)
pub fn read_exposure_time_secs(path: &str, file_bytes: &[u8]) -> Option<f32> {
    use crate::mods::apex_exposure::{apex_seconds, exposure_time_in};

    if let Some(map) = read_rrexif_sidecar(Path::new(path))
        && let Some(seconds) = exposure_time_in(&map)
    {
        return Some(seconds);
    }

    if is_raw_file(path)
        && let Some(meta) = read_raw_metadata(file_bytes)
    {
        if let Some(r) = meta.exif.exposure_time {
            return if r.d == 0 {
                None
            } else {
                Some(r.n as f32 / r.d as f32)
            };
        } else if let Some(r) = meta.exif.shutter_speed_value {
            return if r.d == 0 {
                None
            } else {
                Some(apex_seconds(r.n as f32 / r.d as f32))
            };
        }
    }

    if let Some(exif) = read_exif(file_bytes) {
        if let Some(exposure) = exif.get_field(exif::Tag::ExposureTime, In::PRIMARY) {
            if let Value::Rational(ref r) = exposure.value {
                let val = r.first()?;

                return if val.denom == 0 {
                    None
                } else {
                    Some(val.num as f32 / val.denom as f32)
                };
            }
        } else if let Some(shutter_speed) =
            exif.get_field(exif::Tag::ShutterSpeedValue, In::PRIMARY)
            && let Value::SRational(ref r) = shutter_speed.value
        {
            let val = r.first()?;

            return if val.denom == 0 {
                None
            } else {
                Some(apex_seconds(val.num as f32 / val.denom as f32))
            };
        }
    }
    None
}

pub fn read_iso(path: &str, file_bytes: &[u8]) -> Option<u32> {
    if let Some(map) = read_rrexif_sidecar(Path::new(path))
        && let Some(val_str) = map
            .get("ISOSpeed")
            .or(map.get("PhotographicSensitivity"))
            .or(map.get("ISOSpeedRatings"))
        && let Ok(val) = val_str.parse::<u32>()
    {
        return Some(val);
    }

    if is_raw_file(path)
        && let Some(meta) = read_raw_metadata(file_bytes)
    {
        if let Some(r) = meta.exif.iso_speed {
            return Some(r);
        } else if let Some(r) = meta.exif.iso_speed_ratings {
            return Some(r as u32);
        }
    }

    if let Some(exif) = read_exif(file_bytes) {
        if let Some(r) = exif.get_field(exif::Tag::ISOSpeed, In::PRIMARY) {
            return r.value.get_uint(0);
        } else if let Some(r) = exif.get_field(exif::Tag::PhotographicSensitivity, In::PRIMARY) {
            return r.value.get_uint(0);
        }
    }
    None
}

pub fn extract_metadata(file_bytes: &[u8]) -> Option<HashMap<String, String>> {
    let mut map = HashMap::new();

    if let Some(exif_obj) = read_exif(file_bytes) {
        for field in exif_obj.fields() {
            match field.tag {
                exif::Tag::ExposureTime => {
                    if let exif::Value::Rational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let r = &v[0];
                        if r.num == 1 && r.denom > 1 {
                            map.insert("ExposureTime".to_string(), format!("1/{} s", r.denom));
                        } else {
                            let val = r.num as f32 / r.denom as f32;
                            if val < 1.0 && val > 0.0 {
                                map.insert(
                                    "ExposureTime".to_string(),
                                    format!("1/{} s", (1.0 / val).round()),
                                );
                            } else {
                                map.insert("ExposureTime".to_string(), format!("{} s", val));
                            }
                        }
                    }
                }
                exif::Tag::ShutterSpeedValue => {
                    if let exif::Value::SRational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let val = v[0].num as f32 / v[0].denom as f32;
                        map.insert("ShutterSpeedValue".to_string(), val.to_string());
                    }
                }
                exif::Tag::FNumber => {
                    if let exif::Value::Rational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let val = v[0].num as f32 / v[0].denom as f32;
                        map.insert("FNumber".to_string(), format!("f/{}", val));
                    }
                }
                exif::Tag::ApertureValue | exif::Tag::MaxApertureValue
                    if let Some(text) = apex_aperture_field_text(field) =>
                {
                    map.insert(field.tag.to_string(), text);
                }
                exif::Tag::FocalLength => {
                    if let exif::Value::Rational(ref v) = field.value
                        && !v.is_empty()
                    {
                        let val = v[0].num as f32 / v[0].denom as f32;
                        map.insert("FocalLength".to_string(), val.to_string());
                    }
                }
                exif::Tag::PhotographicSensitivity | exif::Tag::ISOSpeed => {
                    map.insert(
                        "PhotographicSensitivity".to_string(),
                        field.display_value().to_string(),
                    );
                    map.insert("ISOSpeed".to_string(), field.display_value().to_string());
                }
                exif::Tag::DateTimeOriginal => {
                    map.insert(
                        "DateTimeOriginal".to_string(),
                        fmt_date_str(field.display_value().to_string()),
                    );
                }
                exif::Tag::DateTime => {
                    map.insert(
                        "CreateDate".to_string(),
                        fmt_date_str(field.display_value().to_string()),
                    );
                }
                exif::Tag::DateTimeDigitized => {
                    map.insert(
                        "ModifyDate".to_string(),
                        fmt_date_str(field.display_value().to_string()),
                    );
                }
                exif::Tag::LensSpecification => {
                    if let exif::Value::Rational(ref v) = field.value
                        && v.len() >= 4
                        && let (Some(focal_min), Some(focal_max)) = (
                            rational_to_f32_checked(&v[0]),
                            rational_to_f32_checked(&v[1]),
                        )
                    {
                        let aperture = match (
                            rational_to_f32_checked(&v[2]),
                            rational_to_f32_checked(&v[3]),
                        ) {
                            (Some(amin), Some(amax)) => Some((amin, amax)),
                            _ => read_raw_metadata(file_bytes).and_then(|meta| {
                                let lens_desc = meta.lens?;
                                let amin =
                                    rawler_rational_to_f32_checked(&lens_desc.aperture_range[0])?;
                                let amax =
                                    rawler_rational_to_f32_checked(&lens_desc.aperture_range[1])?;
                                Some((amin, amax))
                            }),
                        };

                        let aperture = aperture.filter(|(amin, amax)| *amin > 0.0 || *amax > 0.0);

                        map.insert(
                            "LensSpecification".to_string(),
                            format_lens_spec(focal_min, focal_max, aperture),
                        );
                    }
                }
                _ => match &field.value {
                    exif::Value::Ascii(_) => {
                        if let Some(val) = clean_ascii_value(&field.value) {
                            map.insert(field.tag.to_string(), truncate_large_exif(&val));
                        }
                    }
                    _ => {
                        let val = field.display_value().with_unit(&exif_obj).to_string();
                        if !val.trim().is_empty() {
                            map.insert(field.tag.to_string(), truncate_large_exif(&val));
                        }
                    }
                },
            }
        }
    }

    if !map.is_empty() {
        if !map.contains_key("LensModel")
            && let Some(lens) = read_raw_metadata(file_bytes).and_then(|meta| meta.lens)
        {
            insert_missing_lens_fields(&mut map, &lens);
        }
        return Some(map);
    }

    Some(map_from_raw_metadata(read_raw_metadata(file_bytes)?))
}

/// The EXIF list from rawler's reading, for a RAW kamadak cannot open (CR3, RAF).
pub(crate) fn map_from_raw_metadata(metadata: RawMetadata) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let exif = metadata.exif;

    let fmt_rat = |r: &rawler::formats::tiff::Rational| -> f32 {
        if r.d == 0 {
            0.0
        } else {
            r.n as f32 / r.d as f32
        }
    };

    let fmt_srat = |r: &rawler::formats::tiff::SRational| -> f32 {
        if r.d == 0 {
            0.0
        } else {
            r.n as f32 / r.d as f32
        }
    };

    let mut insert_if_present = |key: &str, val: String| {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            map.insert(key.to_string(), truncate_large_exif(trimmed));
        }
    };

    insert_if_present("Make", metadata.make);
    insert_if_present("Model", metadata.model);

    if let Some(v) = exif.artist {
        insert_if_present("Artist", v);
    }
    if let Some(v) = exif.copyright {
        insert_if_present("Copyright", v);
    }
    if let Some(v) = exif.owner_name {
        insert_if_present("OwnerName", v);
    }
    if let Some(v) = exif.serial_number {
        insert_if_present("SerialNumber", v);
    }
    if let Some(v) = exif.image_number {
        insert_if_present("ImageNumber", v.to_string());
    }
    if let Some(v) = exif.user_comment {
        insert_if_present("UserComment", v);
    }

    if let Some(v) = exif.date_time_original {
        insert_if_present("DateTimeOriginal", fmt_date_str(v));
    }
    if let Some(v) = exif.create_date {
        insert_if_present("CreateDate", fmt_date_str(v));
    }
    if let Some(v) = exif.modify_date {
        insert_if_present("ModifyDate", fmt_date_str(v));
    }

    if let Some(v) = exif.offset_time {
        insert_if_present("OffsetTime", v);
    }
    if let Some(v) = exif.offset_time_original {
        insert_if_present("OffsetTimeOriginal", v);
    }
    if let Some(v) = exif.offset_time_digitized {
        insert_if_present("OffsetTimeDigitized", v);
    }
    if let Some(v) = exif.sub_sec_time {
        insert_if_present("SubSecTime", v);
    }
    if let Some(v) = exif.sub_sec_time_original {
        insert_if_present("SubSecTimeOriginal", v);
    }
    if let Some(v) = exif.sub_sec_time_digitized {
        insert_if_present("SubSecTimeDigitized", v);
    }

    if let Some(v) = exif.lens_model {
        insert_if_present("LensModel", v);
    }

    if let Some(v) = exif.lens_make {
        insert_if_present("LensMake", v);
    }

    if let Some(v) = exif.lens_serial_number {
        insert_if_present("LensSerialNumber", v);
    }

    if let Some(v) = exif.orientation {
        insert_if_present("Orientation", v.to_string());
    }

    if let Some(r) = exif.fnumber {
        let val = fmt_rat(&r);
        insert_if_present("FNumber", format!("f/{}", val));
    }

    for (key, av) in [
        ("ApertureValue", exif.aperture_value),
        ("MaxApertureValue", exif.max_aperture_value),
    ] {
        if let Some(text) = av
            .as_ref()
            .and_then(rawler_rational_to_f32_checked)
            .and_then(apex_aperture_text)
        {
            insert_if_present(key, text);
        }
    }

    if let Some(r) = exif.exposure_time {
        if r.n == 1 && r.d > 1 {
            insert_if_present("ExposureTime", format!("1/{} s", r.d));
        } else {
            let val = fmt_rat(&r);
            if val < 1.0 && val > 0.0 {
                insert_if_present("ExposureTime", format!("1/{} s", (1.0 / val).round()));
            } else {
                insert_if_present("ExposureTime", format!("{} s", val));
            }
        }
    }

    if let Some(r) = exif.shutter_speed_value {
        insert_if_present("ShutterSpeedValue", fmt_srat(&r).to_string());
    }

    if let Some(v) = exif.iso_speed {
        insert_if_present("PhotographicSensitivity", v.to_string());
        insert_if_present("ISOSpeed", v.to_string());
    } else if let Some(v) = exif.iso_speed_ratings {
        insert_if_present("PhotographicSensitivity", v.to_string());
        insert_if_present("ISOSpeedRatings", v.to_string());
    }

    if let Some(v) = exif.recommended_exposure_index {
        insert_if_present("RecommendedExposureIndex", v.to_string());
    }
    if let Some(v) = exif.sensitivity_type {
        insert_if_present("SensitivityType", v.to_string());
    }

    if let Some(r) = exif.focal_length {
        let val = fmt_rat(&r);
        insert_if_present("FocalLength", val.to_string());
    }

    if let Some(r) = exif.exposure_bias {
        insert_if_present("ExposureBiasValue", fmt_srat(&r).to_string());
    }

    if let Some(v) = exif.metering_mode {
        insert_if_present("MeteringMode", v.to_string());
    }
    if let Some(v) = exif.light_source {
        insert_if_present("LightSource", v.to_string());
    }
    if let Some(v) = exif.flash {
        insert_if_present("Flash", v.to_string());
    }
    if let Some(v) = exif.white_balance {
        insert_if_present("WhiteBalance", v.to_string());
    }
    if let Some(v) = exif.exposure_program {
        insert_if_present("ExposureProgram", v.to_string());
    }
    if let Some(v) = exif.exposure_mode {
        insert_if_present("ExposureMode", v.to_string());
    }
    if let Some(v) = exif.scene_capture_type {
        insert_if_present("SceneCaptureType", v.to_string());
    }
    if let Some(v) = exif.color_space {
        insert_if_present("ColorSpace", v.to_string());
    }
    if let Some(r) = exif.flash_energy {
        insert_if_present("FlashEnergy", fmt_rat(&r).to_string());
    }
    if let Some(r) = exif.brightness_value {
        insert_if_present("BrightnessValue", fmt_srat(&r).to_string());
    }

    if let Some(r) = exif.subject_distance {
        insert_if_present("SubjectDistance", fmt_rat(&r).to_string());
    }
    if let Some(v) = exif.subject_distance_range {
        insert_if_present("SubjectDistanceRange", v.to_string());
    }

    if let Some(gps) = exif.gps {
        let fmt_gps_coord = |coords: &[rawler::formats::tiff::Rational; 3]| -> String {
            format!(
                "{} deg {} min {} sec",
                fmt_rat(&coords[0]),
                fmt_rat(&coords[1]),
                fmt_rat(&coords[2])
            )
        };

        if let Some(lat) = gps.gps_latitude {
            insert_if_present("GPSLatitude", fmt_gps_coord(&lat));
        }
        if let Some(lat_ref) = gps.gps_latitude_ref {
            insert_if_present("GPSLatitudeRef", lat_ref);
        }
        if let Some(lon) = gps.gps_longitude {
            insert_if_present("GPSLongitude", fmt_gps_coord(&lon));
        }
        if let Some(lon_ref) = gps.gps_longitude_ref {
            insert_if_present("GPSLongitudeRef", lon_ref);
        }
        if let Some(alt) = gps.gps_altitude {
            insert_if_present("GPSAltitude", fmt_rat(&alt).to_string());
        }
        if let Some(alt_ref) = gps.gps_altitude_ref {
            insert_if_present("GPSAltitudeRef", alt_ref.to_string());
        }
        if let Some(v) = gps.gps_img_direction {
            insert_if_present("GPSImgDirection", fmt_rat(&v).to_string());
        }
        if let Some(v) = gps.gps_img_direction_ref {
            insert_if_present("GPSImgDirectionRef", v);
        }
        if let Some(v) = gps.gps_speed {
            insert_if_present("GPSSpeed", fmt_rat(&v).to_string());
        }
        if let Some(v) = gps.gps_speed_ref {
            insert_if_present("GPSSpeedRef", v);
        }
        if let Some(v) = gps.gps_status {
            insert_if_present("GPSStatus", v);
        }
        if let Some(v) = gps.gps_measure_mode {
            insert_if_present("GPSMeasureMode", v);
        }
        if let Some(v) = gps.gps_dop {
            insert_if_present("GPSDOP", fmt_rat(&v).to_string());
        }
        if let Some(v) = gps.gps_map_datum {
            insert_if_present("GPSMapDatum", v);
        }
    }

    if let Some(lens) = &metadata.lens {
        insert_missing_lens_fields(&mut map, lens);
    }

    map
}

pub fn get_creation_date_from_path(path: &Path) -> DateTime<Utc> {
    if let Some(dt) = try_get_exif_creation_date(path) {
        return dt;
    }

    fs::metadata(path)
        .ok()
        .and_then(|m| m.created().ok())
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now)
}

pub fn try_get_exif_creation_date(path: &Path) -> Option<DateTime<Utc>> {
    if let Some(map) = read_rrexif_sidecar(path)
        && let Some(dt_str) = map.get("DateTimeOriginal").or(map.get("CreateDate"))
        && let Some(dt) = parse_creation_datetime(dt_str)
    {
        return Some(creation_datetime_to_utc(dt));
    }

    if let Ok(file) = std::fs::File::open(path) {
        let mut bufreader = BufReader::new(&file);
        let exifreader = exif::Reader::new();

        if let Ok(exif_obj) = exifreader.read_from_container(&mut bufreader) {
            for tag in [exif::Tag::DateTimeOriginal, exif::Tag::DateTime] {
                if let Some(field) = exif_obj.get_field(tag, exif::In::PRIMARY)
                    && let Some(dt) = parse_creation_field(field)
                {
                    return Some(dt);
                }
            }
        }
    }

    if is_raw_file(path) {
        let loader = rawler::RawLoader::new();
        if let Ok(raw_source) = rawler::rawsource::RawSource::new(path)
            && let Ok(decoder) = loader.get_decoder(&raw_source)
            && let Ok(metadata) = decoder.raw_metadata(&raw_source, &Default::default())
        {
            if let Some(dt) = parse_raw_creation_date(metadata.exif.date_time_original.as_deref()) {
                return Some(dt);
            }
            if let Some(dt) = parse_raw_creation_date(metadata.exif.create_date.as_deref()) {
                return Some(dt);
            }
        }
    }

    None
}

/// The 35 mm equivalent focal length the camera recorded in `path`'s own EXIF, if it did.
// RapidRAW e2381070f: src-tauri/src/metadata/export_metadata.rs
fn recorded_focal_length_35mm(path: &Path) -> Option<u16> {
    let file = std::fs::File::open(path).ok()?;
    let exif = exif::Reader::new()
        .read_from_container(&mut std::io::BufReader::new(&file))
        .ok()?;
    let field = exif.get_field(exif::Tag::FocalLengthIn35mmFilm, exif::In::PRIMARY)?;
    u16::try_from(field.value.get_uint(0)?).ok()
}

/// The most tags copied from one directory of a source. Real files hold a few
/// dozen (a camera JPEG: 11 in the main directory, 37 in the Exif one; a TIFF
/// with its own tags: 23), and each tag copied costs a pass over those already
/// copied, so a directory of tens of thousands is not worth the time.
const MAX_COPIED_TAGS_PER_IFD: usize = 1000;

fn copy_full_exif_from_source(
    metadata: &mut Metadata,
    original_path: &Path,
    strip_gps: bool,
) -> bool {
    let Ok(source_metadata) = Metadata::new_from_path(original_path) else {
        return false;
    };

    let mut copied_any = false;
    for ifd in source_metadata.get_ifds() {
        if ifd.get_generic_ifd_nr() != 0 {
            continue;
        }
        if strip_gps && ifd.get_ifd_type() == ExifTagGroup::GPS {
            continue;
        }
        for (seen, tag) in ifd.get_tags().iter().enumerate() {
            if seen >= MAX_COPIED_TAGS_PER_IFD {
                log::warn!(
                    "{}: a directory of metadata holds more than {MAX_COPIED_TAGS_PER_IFD} tags, the rest are not copied",
                    original_path.display()
                );
                break;
            }
            // RapidRAW 7d29a368: src-tauri/src/exif_processing.rs
            // `copy_full_exif_from_source`: a source's own pixel layout (a TIFF
            // carries all of it) would be wrong in the exported file, so it is
            // skipped here instead of skipping TIFF sources whole. So are the
            // source's own profile, XMP, IPTC and Photoshop blocks (Argentum).
            if !tag.is_writable()
                || crate::mods::export_metadata::is_never_copied(tag.as_u16())
            {
                continue;
            }
            metadata.set_tag(tag.clone());
            copied_any = true;
        }
    }
    copied_any
}

// RapidRAW 797cf5421: src-tauri/src/metadata/export_metadata.rs (encode_user_comment)
/// EXIF UserComment as the spec stores it: an 8-byte character code, then the
/// text. Without the code other apps drop the comment or garble it.
fn encode_user_comment(comment: &str) -> Vec<u8> {
    if comment.is_ascii() {
        let mut bytes = b"ASCII\0\0\0".to_vec();
        bytes.extend_from_slice(comment.as_bytes());
        bytes
    } else {
        let mut bytes = b"UNICODE\0".to_vec();
        bytes.extend(comment.encode_utf16().flat_map(u16::to_le_bytes));
        bytes
    }
}

/// The UserComment tag for a stored value, or none when the value is no
/// comment: empty, the "..." placeholder, or the `0x...` hex text a reader
/// makes of an UNDEFINED field (a camera's block of zero bytes or spaces).
fn user_comment_tag(value: &str) -> Option<ExifTag> {
    let value = value.replace('"', "").trim().to_string();
    if value.is_empty() || value == "..." || value.starts_with("0x") {
        return None;
    }
    Some(ExifTag::UserComment(encode_user_comment(&value)))
}

fn apply_sidecar_field_overrides(metadata: &mut Metadata, map: &HashMap<String, String>) {
    let clean_s = |s: &String| s.replace('"', "").trim().to_string();
    let is_user_edit = |s: &str| !s.is_empty() && s != "...";

    match map.get("Artist").map(clean_s) {
        Some(val) => {
            if is_user_edit(&val) {
                metadata.set_tag(ExifTag::Artist(val));
            }
        }
        None => {
            metadata.remove_tag(ExifTag::Artist(String::new()));
        }
    }
    match map.get("Copyright").map(clean_s) {
        Some(val) => {
            if is_user_edit(&val) {
                metadata.set_tag(ExifTag::Copyright(val));
            }
        }
        None => {
            metadata.remove_tag(ExifTag::Copyright(String::new()));
        }
    }
    match map.get("ImageDescription").map(clean_s) {
        Some(val) => {
            if is_user_edit(&val) {
                metadata.set_tag(ExifTag::ImageDescription(val));
            }
        }
        None => {
            metadata.remove_tag(ExifTag::ImageDescription(String::new()));
        }
    }
    match map.get("UserComment") {
        Some(val) => {
            if let Some(tag) = user_comment_tag(val) {
                metadata.set_tag(tag);
            }
        }
        None => {
            metadata.remove_tag(ExifTag::UserComment(Vec::new()));
        }
    }
}

fn apply_exif_from_rawler(metadata: &mut Metadata, meta: &RawMetadata) {
    if !meta.make.is_empty() {
        metadata.set_tag(ExifTag::Make(meta.make.clone()));
    }
    if !meta.model.is_empty() {
        metadata.set_tag(ExifTag::Model(meta.model.clone()));
    }
    let exif = &meta.exif;
    if let Some(artist) = &exif.artist {
        metadata.set_tag(ExifTag::Artist(artist.clone()));
    }
    if let Some(copyright) = &exif.copyright {
        metadata.set_tag(ExifTag::Copyright(copyright.clone()));
    }
    // RapidRAW 98580422e: src-tauri/src/metadata/export_metadata.rs (apply_exif_from_rawler):
    // ModifyDate, OffsetTime, SubSecTime and SubSecTimeDigitized were dropped.
    if let Some(dt) = &exif.modify_date {
        metadata.set_tag(ExifTag::ModifyDate(dt.clone()));
    }
    if let Some(dt) = &exif.date_time_original {
        metadata.set_tag(ExifTag::DateTimeOriginal(dt.clone()));
    }
    if let Some(dt) = &exif.create_date {
        metadata.set_tag(ExifTag::CreateDate(dt.clone()));
    }
    if let Some(offset) = &exif.offset_time {
        metadata.set_tag(ExifTag::OffsetTime(offset.clone()));
    }
    if let Some(offset) = &exif.offset_time_original {
        metadata.set_tag(ExifTag::OffsetTimeOriginal(offset.clone()));
    }
    if let Some(offset) = &exif.offset_time_digitized {
        metadata.set_tag(ExifTag::OffsetTimeDigitized(offset.clone()));
    }
    if let Some(sub_sec) = &exif.sub_sec_time {
        metadata.set_tag(ExifTag::SubSecTime(sub_sec.clone()));
    }
    if let Some(sub_sec) = &exif.sub_sec_time_original {
        metadata.set_tag(ExifTag::SubSecTimeOriginal(sub_sec.clone()));
    }
    if let Some(sub_sec) = &exif.sub_sec_time_digitized {
        metadata.set_tag(ExifTag::SubSecTimeDigitized(sub_sec.clone()));
    }
    if let Some(lens_make) = &exif.lens_make {
        metadata.set_tag(ExifTag::LensMake(lens_make.clone()));
    }
    if let Some(lens_model) = &exif.lens_model {
        metadata.set_tag(ExifTag::LensModel(lens_model.clone()));
    }
    if let Some(lens_spec) = exif.lens_spec {
        metadata.set_tag(ExifTag::LensInfo(lens_spec.map(rawler_to_ur64).to_vec()));
    }
    if let Some(f) = exif.fnumber {
        metadata.set_tag(ExifTag::FNumber(vec![rawler_to_ur64(f)]));
    }
    if let Some(a) = exif.aperture_value {
        metadata.set_tag(ExifTag::ApertureValue(vec![rawler_to_ur64(a)]));
    }
    if let Some(t) = exif.exposure_time {
        metadata.set_tag(ExifTag::ExposureTime(vec![rawler_to_ur64(t)]));
    }
    if let Some(s) = exif.shutter_speed_value {
        metadata.set_tag(ExifTag::ShutterSpeedValue(vec![rawler_to_ir64(s)]));
    }
    if let Some(fl) = exif.focal_length {
        metadata.set_tag(ExifTag::FocalLength(vec![rawler_to_ur64(fl)]));
    }
    if let Some(iso) = exif.iso_speed {
        metadata.set_tag(ExifTag::ISO(vec![iso as u16]));
    } else if let Some(iso) = exif.iso_speed_ratings {
        metadata.set_tag(ExifTag::ISO(vec![iso]));
    }
    if let Some(ev) = exif.exposure_bias {
        metadata.set_tag(ExifTag::ExposureCompensation(vec![rawler_to_ir64(ev)]));
    }
    if let Some(flash) = exif.flash {
        metadata.set_tag(ExifTag::Flash(vec![flash]));
    }
    if let Some(metering) = exif.metering_mode {
        metadata.set_tag(ExifTag::MeteringMode(vec![metering]));
    }
    if let Some(wb) = exif.white_balance {
        metadata.set_tag(ExifTag::WhiteBalance(vec![wb]));
    }
    if let Some(prog) = exif.exposure_program {
        metadata.set_tag(ExifTag::ExposureProgram(vec![prog]));
    }
}

fn apply_gps_from_kamadak(metadata: &mut Metadata, original_path: &Path) {
    let Ok(file) = std::fs::File::open(original_path) else {
        return;
    };
    let mut bufreader = std::io::BufReader::new(&file);
    let exifreader = exif::Reader::new();
    let Ok(exif_obj) = exifreader.read_from_container(&mut bufreader) else {
        return;
    };

    let get_string_val = |field: &exif::Field| -> String {
        match &field.value {
            exif::Value::Ascii(vec) => vec
                .iter()
                .map(|v| {
                    String::from_utf8_lossy(v)
                        .trim_matches(char::from(0))
                        .to_string()
                })
                .collect::<Vec<String>>()
                .join(" "),
            _ => field
                .display_value()
                .to_string()
                .replace("\"", "")
                .trim()
                .to_string(),
        }
    };

    if let Some(f) = exif_obj.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)
        && let exif::Value::Rational(v) = &f.value
        && v.len() >= 3
    {
        metadata.set_tag(ExifTag::GPSLatitude(vec![
            to_ur64(&v[0]),
            to_ur64(&v[1]),
            to_ur64(&v[2]),
        ]));
    }
    if let Some(f) = exif_obj.get_field(exif::Tag::GPSLatitudeRef, exif::In::PRIMARY) {
        metadata.set_tag(ExifTag::GPSLatitudeRef(get_string_val(f)));
    }
    if let Some(f) = exif_obj.get_field(exif::Tag::GPSLongitude, exif::In::PRIMARY)
        && let exif::Value::Rational(v) = &f.value
        && v.len() >= 3
    {
        metadata.set_tag(ExifTag::GPSLongitude(vec![
            to_ur64(&v[0]),
            to_ur64(&v[1]),
            to_ur64(&v[2]),
        ]));
    }
    if let Some(f) = exif_obj.get_field(exif::Tag::GPSLongitudeRef, exif::In::PRIMARY) {
        metadata.set_tag(ExifTag::GPSLongitudeRef(get_string_val(f)));
    }
    if let Some(f) = exif_obj.get_field(exif::Tag::GPSAltitude, exif::In::PRIMARY)
        && let exif::Value::Rational(v) = &f.value
        && !v.is_empty()
    {
        metadata.set_tag(ExifTag::GPSAltitude(vec![to_ur64(&v[0])]));
    }
    if let Some(f) = exif_obj.get_field(exif::Tag::GPSAltitudeRef, exif::In::PRIMARY)
        && let Some(val) = f.value.get_uint(0)
    {
        metadata.set_tag(ExifTag::GPSAltitudeRef(vec![val as u8]));
    }
}

fn apply_gps_from_rawler(metadata: &mut Metadata, gps: ExifGPS) {
    if let Some(lat) = gps.gps_latitude {
        metadata.set_tag(ExifTag::GPSLatitude(lat.map(rawler_to_ur64).to_vec()));
    }
    if let Some(lat_ref) = gps.gps_latitude_ref {
        metadata.set_tag(ExifTag::GPSLatitudeRef(lat_ref));
    }
    if let Some(lon) = gps.gps_longitude {
        metadata.set_tag(ExifTag::GPSLongitude(lon.map(rawler_to_ur64).to_vec()));
    }
    if let Some(lon_ref) = gps.gps_longitude_ref {
        metadata.set_tag(ExifTag::GPSLongitudeRef(lon_ref));
    }
    if let Some(alt) = gps.gps_altitude {
        metadata.set_tag(ExifTag::GPSAltitude(vec![rawler_to_ur64(alt)]));
    }
    if let Some(alt_ref) = gps.gps_altitude_ref {
        metadata.set_tag(ExifTag::GPSAltitudeRef(vec![alt_ref]));
    }
}

pub fn write_image_with_metadata(
    image_bytes: &mut Vec<u8>,
    original_path_str: &str,
    output_format: &str,
    keep_metadata: bool,
    strip_gps: bool,
    xmp: &ExportXmp,
    dpi: Option<u16>,
) -> Result<(), String> {
    // FIXME: temporary solution until I find a way to write metadata to TIFF
    if !keep_metadata || output_format.to_lowercase() == "tiff" {
        return Ok(());
    }

    let file_type = match output_format.to_lowercase().as_str() {
        "jpg" | "jpeg" => FileExtension::JPEG,
        "png" => FileExtension::PNG {
            as_zTXt_chunk: true,
        },
        "tiff" => FileExtension::TIFF,
        "webp" => FileExtension::WEBP,
        // RapidRAW 898e4775: src-tauri/src/metadata/export_metadata.rs
        "jxl" => FileExtension::JXL,
        _ => return Ok(()),
    };

    if file_type == FileExtension::WEBP {
        convert_webp_to_extended(image_bytes);
    }
    write_exif_metadata(image_bytes, original_path_str, file_type, strip_gps, dpi)?;
    embed_xmp(image_bytes, original_path_str, file_type, strip_gps, xmp);

    Ok(())
}

fn write_exif_metadata(
    image_bytes: &mut Vec<u8>,
    original_path_str: &str,
    file_type: FileExtension,
    strip_gps: bool,
    dpi: Option<u16>,
) -> Result<(), String> {
    let original_path = Path::new(original_path_str);
    if !original_path.exists() {
        return Ok(());
    }

    let mut metadata = Metadata::new();

    let full_exif_copied = !is_raw_file(original_path_str)
        && copy_full_exif_from_source(&mut metadata, original_path, strip_gps);
    let mut source_read_success = full_exif_copied;

    let is_raw = is_raw_file(original_path_str);
    let raw_metadata = if is_raw {
        read_raw_metadata_from_path(original_path_str)
    } else {
        None
    };
    if let Some(meta) = &raw_metadata {
        apply_exif_from_rawler(&mut metadata, meta);
    }

    if !source_read_success && let Some(map) = read_rrexif_sidecar(original_path) {
        source_read_success = true;

        let clean_s = |s: &String| s.replace('"', "").trim().to_string();

        let parse_ur64 = |s: &str| -> Option<uR64> {
            let cleaned_string = s
                .replace("f/", "")
                .replace(" s", "")
                .replace(" mm", "")
                .replace("\"", "");

            let val = cleaned_string.trim();

            if val.contains('/') {
                let parts: Vec<&str> = val.split('/').collect();
                if parts.len() == 2
                    && let (Ok(n), Ok(d)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>())
                {
                    return Some(uR64 {
                        nominator: n,
                        denominator: d,
                    });
                }
            } else if let Ok(f) = val.parse::<f32>() {
                return Some(uR64 {
                    nominator: (f * 1000.0) as u32,
                    denominator: 1000,
                });
            }
            None
        };
        if let Some(val) = map.get("Make") {
            metadata.set_tag(ExifTag::Make(clean_s(val)));
        }
        if let Some(val) = map.get("Model") {
            metadata.set_tag(ExifTag::Model(clean_s(val)));
        }
        if let Some(val) = map.get("LensMake") {
            metadata.set_tag(ExifTag::LensMake(clean_s(val)));
        }
        if let Some(val) = map.get("LensModel") {
            metadata.set_tag(ExifTag::LensModel(clean_s(val)));
        }
        if let Some(val) = map.get("Artist") {
            metadata.set_tag(ExifTag::Artist(clean_s(val)));
        }
        if let Some(val) = map.get("Copyright") {
            metadata.set_tag(ExifTag::Copyright(clean_s(val)));
        }
        if let Some(tag) = map.get("UserComment").and_then(|val| user_comment_tag(val)) {
            metadata.set_tag(tag);
        }
        if let Some(val) = map.get("ImageDescription") {
            metadata.set_tag(ExifTag::ImageDescription(clean_s(val)));
        }
        if let Some(val) = map.get("DateTimeOriginal") {
            metadata.set_tag(ExifTag::DateTimeOriginal(format_creation_datetime(
                val,
                EXIF_DATETIME_FORMAT,
            )));
        }
        if let Some(val) = map.get("CreateDate") {
            metadata.set_tag(ExifTag::CreateDate(format_creation_datetime(
                val,
                EXIF_DATETIME_FORMAT,
            )));
        }
        if let Some(val) = map.get("FNumber")
            && let Some(ur) = parse_ur64(val)
        {
            metadata.set_tag(ExifTag::FNumber(vec![ur]));
        }
        if let Some(val) = map.get("ExposureTime")
            && let Some(ur) = parse_ur64(val)
        {
            metadata.set_tag(ExifTag::ExposureTime(vec![ur]));
        }
        if let Some(val) = map.get("FocalLength")
            && let Some(ur) = parse_ur64(val)
        {
            metadata.set_tag(ExifTag::FocalLength(vec![ur]));
        }
        // RapidRAW e2381070f: a RAW's 35 mm equivalent is read from the file below, never
        // taken from this list, where older sidecars hold the focal length copied.
        if !is_raw && let Some(val) = map.get("FocalLengthIn35mmFilm") {
            let cleaned = val.replace(" mm", "").replace("\"", "");
            let trimmed = cleaned.trim();
            if let Ok(f_val) = trimmed.parse::<f32>() {
                metadata.set_tag(ExifTag::FocalLengthIn35mmFormat(vec![f_val.round() as u16]));
            }
        }
        if let Some(val) = map.get("ISOSpeed").or(map.get("PhotographicSensitivity"))
            && let Ok(iso) = val.replace('"', "").trim().parse::<u16>()
        {
            metadata.set_tag(ExifTag::ISO(vec![iso]));
        }
    }

    if !source_read_success && let Ok(file) = std::fs::File::open(original_path) {
        let mut bufreader = std::io::BufReader::new(&file);
        let exifreader = exif::Reader::new();

        if let Ok(exif_obj) = exifreader.read_from_container(&mut bufreader) {
            let get_string_val = |field: &exif::Field| -> String {
                match &field.value {
                    exif::Value::Ascii(vec) => vec
                        .iter()
                        .map(|v| {
                            String::from_utf8_lossy(v)
                                .trim_matches(char::from(0))
                                .to_string()
                        })
                        .collect::<Vec<String>>()
                        .join(" "),
                    _ => field
                        .display_value()
                        .to_string()
                        .replace("\"", "")
                        .trim()
                        .to_string(),
                }
            };

            if let Some(f) = exif_obj.get_field(exif::Tag::Make, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::Make(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::Model, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::Model(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::LensMake, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::LensMake(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::LensModel, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::LensModel(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::Artist, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::Artist(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::Copyright, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::Copyright(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::DateTimeOriginal(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::DateTime, exif::In::PRIMARY) {
                metadata.set_tag(ExifTag::CreateDate(get_string_val(f)));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::FNumber, exif::In::PRIMARY)
                && let exif::Value::Rational(v) = &f.value
                && !v.is_empty()
            {
                metadata.set_tag(ExifTag::FNumber(vec![to_ur64(&v[0])]));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::ExposureTime, exif::In::PRIMARY)
                && let exif::Value::Rational(v) = &f.value
                && !v.is_empty()
            {
                metadata.set_tag(ExifTag::ExposureTime(vec![to_ur64(&v[0])]));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::FocalLength, exif::In::PRIMARY)
                && let exif::Value::Rational(v) = &f.value
                && !v.is_empty()
            {
                metadata.set_tag(ExifTag::FocalLength(vec![to_ur64(&v[0])]));
            }
            if let Some(f) = exif_obj.get_field(exif::Tag::ExposureBiasValue, exif::In::PRIMARY) {
                match &f.value {
                    exif::Value::SRational(v) if !v.is_empty() => {
                        metadata.set_tag(ExifTag::ExposureCompensation(vec![to_ir64(&v[0])]));
                    }
                    exif::Value::Rational(v) if !v.is_empty() => {
                        metadata.set_tag(ExifTag::ExposureCompensation(vec![iR64 {
                            nominator: v[0].num as i32,
                            denominator: v[0].denom as i32,
                        }]));
                    }
                    _ => {}
                }
            }
            if let Some(f) =
                exif_obj.get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY)
            {
                if let Some(val) = f.value.get_uint(0) {
                    metadata.set_tag(ExifTag::ISO(vec![val as u16]));
                }
            } else if let Some(f) = exif_obj.get_field(exif::Tag::ISOSpeed, exif::In::PRIMARY)
                && let Some(val) = f.value.get_uint(0)
            {
                metadata.set_tag(ExifTag::ISO(vec![val as u16]));
            }
        }
    }

    // RapidRAW e2381070f: the 35 mm equivalent the camera recorded, and only that: a RAW has
    // it in its own EXIF, which the list above does not carry.
    if (is_raw || !source_read_success)
        && let Some(val) = recorded_focal_length_35mm(original_path)
    {
        metadata.set_tag(ExifTag::FocalLengthIn35mmFormat(vec![val]));
    }

    if !strip_gps {
        if is_raw_file(original_path_str) {
            if let Some(gps) = raw_metadata.and_then(|meta| meta.exif.gps) {
                apply_gps_from_rawler(&mut metadata, gps);
            }
        } else {
            apply_gps_from_kamadak(&mut metadata, original_path);
        }
    }

    if full_exif_copied && let Some(map) = read_rrexif_sidecar(original_path) {
        apply_sidecar_field_overrides(&mut metadata, &map);
    }

    metadata.set_tag(ExifTag::Software(
        crate::mods::app_stamp::APP_NAME.to_string(),
    ));
    metadata.set_tag(ExifTag::Orientation(vec![1u16]));
    metadata.set_tag(ExifTag::ColorSpace(vec![1u16]));
    metadata.set_tag(ExifTag::ExifVersion(b"0232".to_vec()));
    metadata.set_tag(ExifTag::FlashpixVersion(b"0100".to_vec()));
    if matches!(file_type, FileExtension::JPEG) {
        metadata.set_tag(ExifTag::ComponentsConfiguration(vec![1, 2, 3, 0]));
    }

    if let Some(dpi) = dpi {
        let resolution = vec![uR64 {
            nominator: dpi.into(),
            denominator: 1,
        }];
        metadata.set_tag(ExifTag::XResolution(resolution.clone()));
        metadata.set_tag(ExifTag::YResolution(resolution));
        metadata.set_tag(ExifTag::ResolutionUnit(vec![2u16]));
    }

    if let Ok(reader) =
        image::ImageReader::new(Cursor::new(image_bytes.as_slice())).with_guessed_format()
        && let Ok((width, height)) = reader.into_dimensions()
    {
        metadata.set_tag(ExifTag::ExifImageWidth(vec![width]));
        metadata.set_tag(ExifTag::ExifImageHeight(vec![height]));
    }

    // Argentum: a JPEG's EXIF has to fit one segment (mods/jpeg_exif_fit.rs).
    if matches!(file_type, FileExtension::JPEG) {
        crate::mods::jpeg_exif_fit::fit_for_jpeg(&mut metadata, original_path_str);
    }

    if let Err(e) = metadata.write_to_vec(image_bytes, file_type) {
        log::warn!("Failed to write metadata: {}", e);
    }

    Ok(())
}

pub struct ExportXmp {
    keywords: Vec<String>,
    rating: Option<String>,
    label: Option<String>,
}

impl ExportXmp {
    pub fn from_metadata(metadata: &ImageMetadata) -> Self {
        let tags = metadata.tags.as_deref().unwrap_or_default();
        let mut keywords = Vec::new();
        for tag in tags.iter().filter(|t| !t.starts_with(COLOR_TAG_PREFIX)) {
            push_keyword(
                &mut keywords,
                tag.strip_prefix(USER_TAG_PREFIX).unwrap_or(tag),
            );
        }
        Self {
            keywords,
            rating: (metadata.rating > 0 || metadata.flag == Some(ImageFlag::Reject))
                .then(|| file_management::xmp_rating(metadata)),
            label: file_management::xmp_label(tags),
        }
    }
}

fn push_keyword(keywords: &mut Vec<String>, keyword: &str) {
    let keyword = keyword.trim();
    if !keyword.is_empty() && !keywords.iter().any(|k| k == keyword) {
        keywords.push(keyword.to_string());
    }
}

fn embed_xmp(
    image_bytes: &mut Vec<u8>,
    original_path_str: &str,
    file_type: FileExtension,
    strip_gps: bool,
    xmp: &ExportXmp,
) {
    let source_xmp = if strip_gps || is_raw_file(original_path_str) {
        None
    } else {
        read_source_xmp(Path::new(original_path_str))
    };
    let Some(packet) = build_export_xmp(xmp, source_xmp.as_deref()) else {
        return;
    };

    match file_type {
        FileExtension::JPEG => embed_jpeg_xmp(image_bytes, &packet),
        FileExtension::PNG { .. } => embed_png_xmp(image_bytes, &packet),
        FileExtension::WEBP => embed_webp_xmp(image_bytes, &packet),
        FileExtension::JXL => crate::mods::jxl_export::embed_xmp(image_bytes, &packet),
        _ => {}
    }
}

fn read_source_xmp(path: &Path) -> Option<String> {
    let mut decoder = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    String::from_utf8(decoder.xmp_metadata().ok()??).ok()
}

fn build_export_xmp(xmp: &ExportXmp, source_xmp: Option<&str>) -> Option<String> {
    let mut keywords = xmp.keywords.clone();
    for tag in source_xmp
        .map(file_management::extract_xmp_tags)
        .unwrap_or_default()
    {
        push_keyword(
            &mut keywords,
            &unescape(&tag).unwrap_or(Cow::Borrowed(&tag)),
        );
    }

    let description = export_xmp_description(xmp, &keywords);
    if let Some(merged) = source_xmp.and_then(|source| merge_source_xmp(source, &description, xmp))
    {
        return Some(merged);
    }
    if description.is_empty() {
        return None;
    }

    Some(format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
{}\n \
<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
{} </rdf:RDF>\n\
</x:xmpmeta>\n\
<?xpacket end=\"w\"?>",
        crate::mods::app_stamp::xmpmeta_open(),
        description
    ))
}

fn export_xmp_description(xmp: &ExportXmp, keywords: &[String]) -> String {
    let mut properties = String::new();
    if let Some(rating) = &xmp.rating {
        properties.push_str(&format!("   <xmp:Rating>{}</xmp:Rating>\n", rating));
    }
    if let Some(label) = &xmp.label {
        properties.push_str(&format!(
            "   <xmp:Label>{}</xmp:Label>\n",
            escape(label.as_str())
        ));
    }
    if !keywords.is_empty() {
        let escaped: Vec<Cow<str>> = keywords.iter().map(|k| escape(k.as_str())).collect();
        properties.push_str(&format!(
            "   {}\n",
            file_management::xmp_subject_bag(&escaped)
        ));
    }
    if properties.is_empty() {
        return properties;
    }

    format!(
        "  <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n    xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n{}  </rdf:Description>\n",
        properties
    )
}

fn is_replaced_xmp_property(name: &[u8], xmp: &ExportXmp) -> bool {
    name.starts_with(b"crs:")
        || matches!(
            name,
            b"dc:subject"
                | b"tiff:Orientation"
                | b"tiff:ImageWidth"
                | b"tiff:ImageLength"
                | b"exif:PixelXDimension"
                | b"exif:PixelYDimension"
                | b"xmpNote:HasExtendedXMP"
        )
        || (xmp.rating.is_some() && name == b"xmp:Rating")
        || (xmp.label.is_some() && name == b"xmp:Label")
}

fn without_replaced_attributes(element: &BytesStart, xmp: &ExportXmp) -> BytesStart<'static> {
    let mut kept = BytesStart::new(String::from_utf8_lossy(element.name().as_ref()).into_owned());
    for attribute in element.attributes().with_checks(false).flatten() {
        if !is_replaced_xmp_property(attribute.key.as_ref(), xmp) {
            kept.push_attribute(attribute);
        }
    }
    kept
}

fn merge_source_xmp(source: &str, description: &str, xmp: &ExportXmp) -> Option<String> {
    let mut reader = Reader::from_str(source);
    let mut writer = Writer::new(Vec::new());
    let mut inserted = false;

    loop {
        match reader.read_event().ok()? {
            Event::Eof => break,
            Event::Start(e) if is_replaced_xmp_property(e.name().as_ref(), xmp) => {
                reader.read_to_end(e.name()).ok()?;
            }
            Event::Empty(e) if is_replaced_xmp_property(e.name().as_ref(), xmp) => {}
            Event::Start(e) => writer
                .write_event(Event::Start(without_replaced_attributes(&e, xmp)))
                .ok()?,
            Event::Empty(e) => writer
                .write_event(Event::Empty(without_replaced_attributes(&e, xmp)))
                .ok()?,
            Event::End(e) if e.name().as_ref() == b"rdf:RDF" => {
                writer
                    .write_event(Event::Text(BytesText::from_escaped(description)))
                    .ok()?;
                writer.write_event(Event::End(e)).ok()?;
                inserted = true;
            }
            event => writer.write_event(event).ok()?,
        }
    }

    if !inserted {
        return None;
    }
    String::from_utf8(writer.into_inner()).ok()
}

fn embed_jpeg_xmp(image_bytes: &mut Vec<u8>, packet: &str) {
    const XMP_NAMESPACE: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

    if !image_bytes.starts_with(&[0xFF, 0xD8]) {
        return;
    }
    let Ok(segment_len) = u16::try_from(2 + XMP_NAMESPACE.len() + packet.len()) else {
        log::warn!("Skipping XMP metadata: packet exceeds JPEG segment size");
        return;
    };

    let mut insert_at = 2;
    while insert_at + 4 <= image_bytes.len()
        && image_bytes[insert_at] == 0xFF
        && (0xE0..=0xEF).contains(&image_bytes[insert_at + 1])
    {
        let len = u16::from_be_bytes([image_bytes[insert_at + 2], image_bytes[insert_at + 3]]);
        insert_at += 2 + len as usize;
    }
    if insert_at > image_bytes.len() {
        return;
    }

    let mut segment = Vec::with_capacity(2 + segment_len as usize);
    segment.extend_from_slice(&[0xFF, 0xE1]);
    segment.extend_from_slice(&segment_len.to_be_bytes());
    segment.extend_from_slice(XMP_NAMESPACE);
    segment.extend_from_slice(packet.as_bytes());
    image_bytes.splice(insert_at..insert_at, segment);
}

fn embed_png_xmp(image_bytes: &mut Vec<u8>, packet: &str) {
    let mut data = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    data.extend_from_slice(packet.as_bytes());
    insert_png_chunk(image_bytes, b"iTXt", &data);
}

pub fn insert_png_chunk(image_bytes: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    const IHDR_END: usize = 33;

    if image_bytes.len() < IHDR_END || &image_bytes[12..16] != b"IHDR" {
        return;
    }

    let mut crc = crc32fast::Hasher::new();
    crc.update(chunk_type);
    crc.update(data);

    let mut chunk = Vec::with_capacity(data.len() + 12);
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(chunk_type);
    chunk.extend_from_slice(data);
    chunk.extend_from_slice(&crc.finalize().to_be_bytes());
    image_bytes.splice(IHDR_END..IHDR_END, chunk);
}

fn embed_webp_xmp(image_bytes: &mut Vec<u8>, packet: &str) {
    const VP8X_FLAGS: usize = 20;
    const XMP_FLAG: u8 = 0x04;

    if image_bytes.len() <= VP8X_FLAGS
        || &image_bytes[0..4] != b"RIFF"
        || &image_bytes[12..16] != b"VP8X"
    {
        return;
    }

    image_bytes[VP8X_FLAGS] |= XMP_FLAG;
    image_bytes.extend_from_slice(b"XMP ");
    image_bytes.extend_from_slice(&(packet.len() as u32).to_le_bytes());
    image_bytes.extend_from_slice(packet.as_bytes());
    if !packet.len().is_multiple_of(2) {
        image_bytes.push(0);
    }
    update_riff_size(image_bytes);
}

fn convert_webp_to_extended(image_bytes: &mut Vec<u8>) {
    const VP8_FRAME: usize = 20;

    if image_bytes.len() < VP8_FRAME + 10
        || &image_bytes[0..4] != b"RIFF"
        || &image_bytes[12..16] != b"VP8 "
        || image_bytes[VP8_FRAME + 3..VP8_FRAME + 6] != [0x9D, 0x01, 0x2A]
    {
        return;
    }

    let dimension = |offset: usize| {
        u32::from(u16::from_le_bytes([image_bytes[offset], image_bytes[offset + 1]]) & 0x3FFF)
            .saturating_sub(1)
    };
    let width = dimension(VP8_FRAME + 6);
    let height = dimension(VP8_FRAME + 8);

    let mut vp8x = Vec::with_capacity(18);
    vp8x.extend_from_slice(b"VP8X");
    vp8x.extend_from_slice(&10u32.to_le_bytes());
    vp8x.extend_from_slice(&[0; 4]);
    vp8x.extend_from_slice(&width.to_le_bytes()[..3]);
    vp8x.extend_from_slice(&height.to_le_bytes()[..3]);
    image_bytes.splice(12..12, vp8x);
    update_riff_size(image_bytes);
}

fn update_riff_size(image_bytes: &mut [u8]) {
    let riff_size = (image_bytes.len() - 8) as u32;
    image_bytes[4..8].copy_from_slice(&riff_size.to_le_bytes());
}

pub fn get_rrexif_path(image_path: &Path) -> PathBuf {
    let mut filename = image_path.file_name().unwrap_or_default().to_os_string();
    filename.push(".agexif");
    image_path.with_file_name(filename)
}

fn load_primary_metadata(image_path: &Path) -> std::io::Result<ImageMetadata> {
    let primary = crate::file_management::sidecar_for(image_path, None);
    try_load_sidecar(&primary)
}

/// Writes `metadata` as the photo's own sidecar. The caller holds the
/// sidecar's lock (`write_locks::update_own_sidecar`).
pub(crate) fn save_primary_metadata(
    image_path: &Path,
    metadata: &ImageMetadata,
) -> std::io::Result<()> {
    let primary = crate::file_management::sidecar_for(image_path, None);
    // Argentum: stamped as `write_sidecar` stamps: a sidecar this makes for a
    // new file (a denoised DNG, a panorama) marks it new (mods/highlight_rule.rs).
    let metadata = ImageMetadata {
        ag_highlights: crate::mods::highlight_rule::stamped(&primary)?,
        ..metadata.clone()
    };
    let json = serde_json::to_string_pretty(&metadata).map_err(std::io::Error::other)?;
    crate::mods::atomic_write::write_atomic(&primary, json)
}

pub fn read_rrexif_sidecar(image_path: &Path) -> Option<HashMap<String, String>> {
    let primary = crate::file_management::sidecar_for(image_path, None);

    if primary.exists()
        && let Ok(metadata) = load_primary_metadata(image_path)
        && let Some(exif) = metadata.exif
    {
        return Some(exif);
    }

    if let Some(exif) = get_exif_from_rrcache(image_path) {
        return Some(exif);
    }

    let legacy = get_rrexif_path(image_path);
    if legacy.exists()
        && let Ok(content) = fs::read_to_string(&legacy)
        && let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&content)
    {
        save_exif_to_rrcache(image_path, map.clone());
        let _ = fs::remove_file(&legacy);
        return Some(map);
    }

    None
}

pub fn read_exif_data_from_bytes(path: &str, file_bytes: &[u8]) -> HashMap<String, String> {
    if is_raw_file(path)
        && let Some(map) = extract_metadata(file_bytes)
    {
        return map;
    }

    let mut exif_data = HashMap::new();
    if let Some(exif) = read_exif(file_bytes) {
        for field in exif.fields() {
            let raw_val = match &field.value {
                exif::Value::Ascii(_) => match clean_ascii_value(&field.value) {
                    Some(v) => v,
                    None => continue,
                },
                exif::Value::Rational(v) if field.tag == exif::Tag::LensSpecification => {
                    match format_lens_specification(v) {
                        Some(s) => s,
                        None => continue,
                    }
                }
                _ => apex_aperture_field_text(field)
                    .unwrap_or_else(|| field.display_value().with_unit(&exif).to_string()),
            };
            exif_data.insert(field.tag.to_string(), truncate_large_exif(&raw_val));
        }
    }
    exif_data
}

/// The photo's EXIF as its file holds it, with what only its maker note or
/// raw frame records. Reads only: `read_exif_data` also keeps it.
pub fn extract_exif(path: &str, file_bytes: &[u8]) -> HashMap<String, String> {
    let mut exif_map = crate::mods::lens_name::with_lens(read_exif_data_from_bytes(path, file_bytes), file_bytes);
    // Argentum: a Canon crop mode, which only the maker note records (mods/canon_crop_mode.rs).
    crate::mods::canon_crop_mode::fill(&mut exif_map, file_bytes);
    // Argentum: a raw's frame, for choosing its lens (mods/photo_frame.rs).
    if is_raw_file(path) {
        crate::mods::photo_frame::fill(&mut exif_map, file_bytes);
    }
    exif_map
}

/// The photo's EXIF, kept in its sidecar when it has one (a sidecar that does
/// not read is left as it is), else in the folder's EXIF cache.
pub fn read_exif_data(path: &str, file_bytes: &[u8]) -> HashMap<String, String> {
    let source_path = Path::new(path);

    if let Some(cached_exif) = read_rrexif_sidecar(source_path) {
        return cached_exif;
    }

    let exif_map = extract_exif(path, file_bytes);
    // RapidRAW 922fb901 + ad1dc9b9: src-tauri/src/metadata/sidecar.rs (read_exif_data):
    // under the sidecar's lock, so a save made at the same moment is kept.
    if !exif_map.is_empty()
        && let Ok(false) = crate::mods::write_locks::update_own_sidecar(source_path, false, |metadata| {
            metadata.exif = Some(exif_map.clone());
        })
    {
        save_exif_to_rrcache(source_path, exif_map.clone());
    }

    exif_map
}

pub fn persist_exif_if_missing(source_path: &Path, source_path_str: &str, file_bytes: &[u8]) {
    if read_rrexif_sidecar(source_path).is_some() {
        return;
    }

    let exif_map = read_exif_data_from_bytes(source_path_str, file_bytes);
    if exif_map.is_empty() {
        return;
    }

    // RapidRAW 922fb901 + ad1dc9b9: src-tauri/src/metadata/sidecar.rs (persist_exif_if_missing)
    if let Ok(false) = crate::mods::write_locks::update_own_sidecar(source_path, false, |metadata| {
        metadata.exif.get_or_insert_with(|| exif_map.clone());
    }) {
        save_exif_to_rrcache(source_path, exif_map);
    }
}

pub fn write_rrexif_sidecar(source_path_str: &str, target_image_path: &Path) -> Result<(), String> {
    let source_path = Path::new(source_path_str);

    let exif_data = if let Some(existing) = read_rrexif_sidecar(source_path) {
        existing
    } else if let Ok(bytes) = fs::read(source_path) {
        read_exif_data_from_bytes(source_path_str, &bytes)
    } else {
        return Ok(());
    };

    if exif_data.is_empty() {
        return Ok(());
    }

    // RapidRAW 922fb901: src-tauri/src/exif_processing.rs (write_rrexif_sidecar)
    crate::mods::write_locks::update_own_sidecar(target_image_path, true, |metadata| {
        metadata.exif = Some(exif_data);
    })
    .map(|_| ())
    .map_err(|e| format!("Failed to save the EXIF into the sidecar: {}", e))
}

#[cfg(test)]
mod highlight_mark_tests {
    /// Argentum: a sidecar made for a new file through the EXIF copy (a
    /// denoised DNG, a panorama) marks it new, as `write_sidecar` would.
    #[test]
    fn a_sidecar_made_for_a_new_file_takes_the_latest_rule() {
        use crate::mods::highlight_rule::{Rule, rule_for};
        let dir = std::env::temp_dir().join("argentum-primary-mark");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("out.dng");
        super::save_primary_metadata(&image, &super::ImageMetadata::default()).unwrap();
        assert_eq!(rule_for(image.to_str()), Rule::LATEST);
    }
}

#[cfg(test)]
mod app_stamp_tests {
    use super::*;

    /// The export packet names this application as its toolkit and is
    /// otherwise the packet it always was.
    #[test]
    fn the_export_xmp_packet_names_argentum_and_is_otherwise_unchanged() {
        let xmp = ExportXmp {
            keywords: Vec::new(),
            rating: Some("3".to_string()),
            label: None,
        };
        let packet = build_export_xmp(&xmp, None).expect("a rating makes a packet");
        let expected = "<?xpacket begin=\"﻿\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Argentum\">
 <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">
  <rdf:Description rdf:about=\"\"
    xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"
    xmlns:dc=\"http://purl.org/dc/elements/1.1/\">
   <xmp:Rating>3</xmp:Rating>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end=\"w\"?>";
        assert_eq!(packet, expected);
        assert!(!packet.contains("RapidRAW"));
    }
}

#[cfg(test)]
mod raw_time_tag_tests {
    use super::*;

    /// RapidRAW 98580422e: an export from a RAW keeps every time tag rawler
    /// reads, not only the capture date.
    #[test]
    fn an_export_from_a_raw_keeps_its_time_tags() {
        let mut meta = RawMetadata {
            exif: Default::default(),
            model: String::new(),
            make: String::new(),
            lens: None,
            unique_image_id: None,
            rating: None,
        };
        meta.exif.modify_date = Some("2026:12:01 10:00:05".into());
        meta.exif.date_time_original = Some("2026:12:01 09:59:58".into());
        meta.exif.offset_time = Some("+01:00".into());
        meta.exif.sub_sec_time = Some("12".into());
        meta.exif.sub_sec_time_digitized = Some("34".into());
        let mut metadata = Metadata::new();
        apply_exif_from_rawler(&mut metadata, &meta);

        let has = |tag: ExifTag| metadata.get_tag(&tag).next().cloned();
        assert_eq!(
            has(ExifTag::ModifyDate(String::new())),
            Some(ExifTag::ModifyDate("2026:12:01 10:00:05".into()))
        );
        assert_eq!(
            has(ExifTag::OffsetTime(String::new())),
            Some(ExifTag::OffsetTime("+01:00".into()))
        );
        assert_eq!(
            has(ExifTag::SubSecTime(String::new())),
            Some(ExifTag::SubSecTime("12".into()))
        );
        assert_eq!(
            has(ExifTag::SubSecTimeDigitized(String::new())),
            Some(ExifTag::SubSecTimeDigitized("34".into()))
        );
        assert_eq!(
            has(ExifTag::DateTimeOriginal(String::new())),
            Some(ExifTag::DateTimeOriginal("2026:12:01 09:59:58".into()))
        );
    }
}

#[cfg(test)]
mod user_comment_tests {
    use super::*;

    fn written_comment(map: &HashMap<String, String>) -> Option<Vec<u8>> {
        let mut metadata = Metadata::new();
        apply_sidecar_field_overrides(&mut metadata, map);
        match metadata.get_tag(&ExifTag::UserComment(Vec::new())).next() {
            Some(ExifTag::UserComment(bytes)) => Some(bytes.clone()),
            _ => None,
        }
    }

    /// RapidRAW 797cf5421: a plain comment carries the ASCII character code.
    #[test]
    fn an_ascii_comment_is_written_with_its_character_code() {
        let map = HashMap::from([("UserComment".to_string(), "Shot at dusk".to_string())]);
        assert_eq!(
            written_comment(&map).as_deref(),
            Some(&b"ASCII\0\0\0Shot at dusk"[..])
        );
    }

    /// A comment outside ASCII is written as UTF-16LE under the Unicode code,
    /// so it reads back as the same text.
    #[test]
    fn a_non_ascii_comment_is_written_as_unicode() {
        let map = HashMap::from([("UserComment".to_string(), "Café à l'aube".to_string())]);
        let bytes = written_comment(&map).expect("comment written");
        assert_eq!(&bytes[..8], b"UNICODE\0");
        let units: Vec<u16> = bytes[8..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        assert_eq!(String::from_utf16(&units).unwrap(), "Café à l'aube");
    }
}

#[cfg(test)]
mod raw_export_user_comment_tests {
    use super::*;

    /// Exports a tiny JPEG for a RAW whose sidecar holds `comment` under
    /// `UserComment` (as `extract_metadata` fills it) and returns the
    /// UserComment bytes in the exported file, if any.
    fn exported_comment(name: &str, comment: &str) -> Option<Vec<u8>> {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join(name);
        std::fs::write(&raw, b"not a real raw").unwrap();
        let meta = ImageMetadata {
            exif: Some(HashMap::from([(
                "UserComment".to_string(),
                comment.to_string(),
            )])),
            ..ImageMetadata::default()
        };
        save_primary_metadata(&raw, &meta).unwrap();

        let mut jpeg = Vec::new();
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        write_exif_metadata(
            &mut jpeg,
            raw.to_str().unwrap(),
            FileExtension::JPEG,
            true,
            None,
        )
        .unwrap();

        let exif = exif::Reader::new()
            .read_from_container(&mut Cursor::new(&jpeg))
            .ok()?;
        match &exif.get_field(exif::Tag::UserComment, exif::In::PRIMARY)?.value {
            exif::Value::Undefined(bytes, _) => Some(bytes.clone()),
            _ => None,
        }
    }

    #[test]
    fn a_raw_whose_comment_was_read_as_hex_exports_no_comment() {
        // Canon pads the field with zero bytes, Nikon with spaces; the stored
        // map shows an UNDEFINED value as `0x` and hex.
        for hex in ["0x0000000000000000", "0x2020202020202020", "0x"] {
            assert_eq!(exported_comment("a.nef", hex), None, "{hex}");
        }
    }

    #[test]
    fn a_raw_with_an_empty_or_placeholder_comment_exports_no_comment() {
        for value in ["", "...", "\"\"", "  "] {
            assert_eq!(exported_comment("b.nef", value), None, "{value:?}");
        }
    }

    #[test]
    fn a_raw_with_a_typed_comment_exports_it() {
        assert_eq!(
            exported_comment("c.nef", "Shot at dusk").as_deref(),
            Some(&b"ASCII\0\0\0Shot at dusk"[..])
        );
        let bytes = exported_comment("d.nef", "Café à l'aube").expect("comment written");
        assert_eq!(&bytes[..8], b"UNICODE\0");
    }
}

// RapidRAW e2381070f: a RAW's 35 mm equivalent is the one the camera recorded, never its
// focal length copied.
#[cfg(test)]
mod focal_length_35mm_tests {
    use super::*;

    /// A TIFF whose EXIF holds a focal length and, when given, a 35 mm equivalent.
    fn tiff(focal: u32, equivalent: Option<u16>) -> Vec<u8> {
        let mut fields = vec![exif::Field {
            tag: exif::Tag::FocalLength,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Rational(vec![exif::Rational {
                num: focal,
                denom: 1,
            }]),
        }];
        if let Some(e) = equivalent {
            fields.push(exif::Field {
                tag: exif::Tag::FocalLengthIn35mmFilm,
                ifd_num: exif::In::PRIMARY,
                value: exif::Value::Short(vec![e]),
            });
        }
        let mut writer = exif::experimental::Writer::new();
        for field in &fields {
            writer.push_field(field);
        }
        let mut bytes = Cursor::new(Vec::new());
        writer.write(&mut bytes, true).expect("a TIFF");
        bytes.into_inner()
    }

    #[test]
    fn reading_a_file_does_not_make_up_a_35mm_equivalent() {
        let map = read_exif_data_from_bytes("a.tif", &tiff(50, None));
        assert!(map["FocalLength"].starts_with("50"), "{map:?}");
        assert!(!map.contains_key("FocalLengthIn35mmFilm"), "{map:?}");
        let map = read_exif_data_from_bytes("b.tif", &tiff(50, Some(75)));
        assert!(map["FocalLengthIn35mmFilm"].starts_with("75"), "{map:?}");
    }

    #[test]
    fn the_recorded_equivalent_is_read_from_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let with = dir.path().join("with.tif");
        let without = dir.path().join("without.tif");
        std::fs::write(&with, tiff(50, Some(75))).unwrap();
        std::fs::write(&without, tiff(50, None)).unwrap();
        assert_eq!(recorded_focal_length_35mm(&with), Some(75));
        assert_eq!(recorded_focal_length_35mm(&without), None);
        assert_eq!(recorded_focal_length_35mm(&dir.path().join("none")), None);
    }

    /// Exports a tiny JPEG for the file `name` holding `bytes`, whose sidecar says the
    /// focal length was 50 mm and the 35 mm equivalent 50 (copied, as older sidecars
    /// hold it), and returns the 35 mm equivalent in the exported file.
    fn exported_equivalent(name: &str, bytes: &[u8]) -> Option<u32> {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join(name);
        std::fs::write(&photo, bytes).unwrap();
        let meta = ImageMetadata {
            exif: Some(HashMap::from([
                ("FocalLength".to_string(), "50".to_string()),
                ("FocalLengthIn35mmFilm".to_string(), "50".to_string()),
            ])),
            ..ImageMetadata::default()
        };
        save_primary_metadata(&photo, &meta).unwrap();
        let mut jpeg = Vec::new();
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        write_exif_metadata(
            &mut jpeg,
            photo.to_str().unwrap(),
            FileExtension::JPEG,
            true,
            None,
        )
        .unwrap();
        let exif = exif::Reader::new()
            .read_from_container(&mut Cursor::new(&jpeg))
            .ok()?;
        exif.get_field(exif::Tag::FocalLengthIn35mmFilm, exif::In::PRIMARY)?
            .value
            .get_uint(0)
    }

    #[test]
    fn a_raw_export_carries_the_recorded_equivalent_or_none_never_the_focal_length() {
        // No equivalent in the file: none is written, though the sidecar holds a copy.
        assert_eq!(exported_equivalent("a.dng", &tiff(50, None)), None);
        // One recorded: that one.
        assert_eq!(exported_equivalent("b.dng", &tiff(50, Some(75))), Some(75));
    }

    #[test]
    fn a_non_raw_export_still_takes_the_sidecar_when_the_file_cannot_be_copied() {
        assert_eq!(exported_equivalent("c.xyz", b"not an image"), Some(50));
    }
}

#[cfg(test)]
mod copied_tag_limit_tests {
    use super::*;

    /// A little endian TIFF whose first directory holds `count` tags of a kind no
    /// reader knows, each one SHORT.
    fn tiff_with_unknown_tags(count: u16) -> Vec<u8> {
        let mut bytes = vec![0x49, 0x49, 0x2a, 0x00, 8, 0, 0, 0];
        bytes.extend_from_slice(&count.to_le_bytes());
        for i in 0..count {
            bytes.extend_from_slice(&(0xF000 + i).to_le_bytes());
            bytes.extend_from_slice(&3u16.to_le_bytes());
            bytes.extend_from_slice(&1u32.to_le_bytes());
            bytes.extend_from_slice(&[1, 0, 0, 0]);
        }
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes
    }

    fn copied_from(count: u16) -> usize {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.tif");
        std::fs::write(&path, tiff_with_unknown_tags(count)).unwrap();
        let mut metadata = Metadata::new();
        copy_full_exif_from_source(&mut metadata, &path, false);
        metadata
            .get_ifds()
            .iter()
            .filter(|ifd| ifd.get_generic_ifd_nr() == 0)
            .map(|ifd| ifd.get_tags().len())
            .sum()
    }

    #[test]
    fn a_directory_of_a_few_tags_is_copied_whole_and_one_of_thousands_is_cut() {
        assert_eq!(copied_from(60), 60);
        assert_eq!(copied_from(1500), MAX_COPIED_TAGS_PER_IFD);
    }
}
