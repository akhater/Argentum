//! What a library file operation touches, decided before anything on disk
//! changes. Ours.
//!
//! A photo travels with its files: its edits (`IMG.CR2.agdata`, and one
//! `IMG.CR2.<id>.agdata` per virtual copy), its EXIF cache (`IMG.CR2.agexif`),
//! its XMP (`IMG.xmp`) and its look files (`IMG.CR2.<camera>.<look>.lut.png`,
//! with a marker before `.lut.png` for a look made with options or for a white
//! balance of its own).
//! Delete, copy, move and rename in `file_management.rs` ask this module which
//! files those are and where they go, and do only the disk work themselves:
//!
//! - [`is_sidecar_of`]: which `.agdata` files hold a photo's edits.
//! - [`look_file_for`], [`is_look_file_of`], [`look_files_of`] and
//!   [`look_file_copies`]: which `.lut.png` files are a photo's, and where a
//!   copy's go. Such a file is never a photo, and it being there applies nothing.
//! - [`files_to_delete_with_associated`]: what "Delete with associated" trashes.
//! - [`xmp_still_used`] and [`xmp_after_rename`]: the XMP a RAW and its JPEG
//!   share stays with the one that stays (ours).
//! - [`Destinations`]: no file of one copy or move lands on a file already
//!   there or on another file of the same operation.
//! - [`same_folder_copy`]: the names of a photo duplicated in its own folder.
//! - [`paths_after_rename`]: the selection after a rename, one path per input.
//! - [`xmp_text`] and [`xmp_text_read`]: tag and label text as XMP stores it.
//! - [`shares_the_xmp`]: only a photo's own edits meet its XMP, never a
//!   virtual copy's.
//! - [`is_case_only_rename`]: `img_1.jpg` to `IMG_1.jpg` is no clash.
//! - [`write_unique_output`]: a generated file
//!   (HDR, panorama, focus stack, collage, denoise, positive, restore or
//!   enlargement) gets a name of its own, never an earlier result's or one
//!   whose edits or EXIF cache are still beside it.
//!
//! The rules follow RapidRAW 1.6.7's fixes to `src-tauri/src/file_management.rs`
//! (fefb6a1b, 4f64511a); each copied rule names its commit.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::file_management::{
    VIRTUAL_COPY, parse_sidecar_name, parse_virtual_path, sidecar_for, split_virtual_path,
};
use crate::formats::is_supported_image_file;
use crate::white_balance::WhiteBalance;

/// Why a file operation stopped before writing anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOpError {
    /// A file is already at the destination. Nothing is overwritten.
    DestinationExists(PathBuf),
    /// Two different files of one copy or move would land on the same path,
    /// such as two `IMG_0001.CR2` from different folders.
    SameDestination {
        first: PathBuf,
        second: PathBuf,
        destination: PathBuf,
    },
    /// The path has no file name to build a new one from.
    NoFileName(PathBuf),
}

impl fmt::Display for FileOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DestinationExists(path) => {
                write!(f, "File already exists at destination: {}", path.display())
            }
            Self::SameDestination {
                first,
                second,
                destination,
            } => write!(
                f,
                "{} and {} would both be written to {}",
                first.display(),
                second.display(),
                destination.display()
            ),
            Self::NoFileName(path) => {
                write!(f, "Could not read the file name of {}", path.display())
            }
        }
    }
}

impl std::error::Error for FileOpError {}

/// Whether the file `file_name` holds edits of the photo `image_name` beside
/// it: `IMG.CR2.agdata`, or a virtual copy's `IMG.CR2.a1b2c3.agdata`. The
/// edits of `IMG.CR2.jpg` (`IMG.CR2.jpg.agdata`) are not `IMG.CR2`'s.
// RapidRAW 4f64511a: src-tauri/src/file_management.rs (sidecars matched with parse_sidecar_name)
pub fn is_sidecar_of(file_name: &str, image_name: &str) -> bool {
    parse_sidecar_name(file_name).is_some_and(|(name, _)| name == image_name)
}

/// Whether `part` can be the camera or look in a look file's name:
/// `^[a-z0-9][a-z0-9-]{0,15}$`.
pub fn is_look_name_part(part: &str) -> bool {
    let alphanumeric = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    part.len() <= 16
        && part.starts_with(alphanumeric)
        && part.chars().all(|c| alphanumeric(c) || c == '-')
}

/// The options a look file was made with, by id: only those away from their
/// default, so a look with every option at its default has none.
pub type LookOptions = BTreeMap<String, bool>;

/// A white balance as a look file is named for it: whole kelvin and whole tint,
/// finer than a step of either slider, so equal ones give one name on every run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LookWb {
    pub temperature: i32,
    pub tint: i32,
}

impl LookWb {
    pub fn of(white: WhiteBalance) -> Self {
        Self {
            temperature: white.temperature.round() as i32,
            tint: white.tint.round() as i32,
        }
    }

    pub fn white(self) -> WhiteBalance {
        WhiteBalance {
            temperature: self.temperature.into(),
            tint: self.tint.into(),
        }
    }
}

/// A look whose option has it follow the photo's white balance.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OwnWb {
    /// The option that asks for it. It tells no files apart: at the camera's white
    /// balance the look is the one without it, in the same file.
    pub option: String,
    /// What the file was made for; None for the camera's.
    pub wb: Option<LookWb>,
}

/// The look file of `photo` for this camera and look, beside it, the only
/// place that writes such a name. None when `camera` or `look` could not be
/// part of one.
pub fn look_file_for(
    photo: &Path,
    camera: &str,
    look: &str,
    options: &LookOptions,
    own_wb: Option<&OwnWb>,
) -> Option<PathBuf> {
    let photo_name = photo.file_name()?.to_str()?;
    (is_look_name_part(camera) && is_look_name_part(look)).then(|| {
        let name = format!("{photo_name}.{camera}.{look}");
        photo.with_file_name(match options_mark(options, own_wb) {
            Some(mark) => format!("{name}.{mark}.lut.png"),
            None => format!("{name}.lut.png"),
        })
    })
}

const MARK_START: &str = "opt_";
const MARK_HEX_CHARS: usize = 8;

/// The part of a look file's name that tells `options` and a white balance of
/// its own apart: `opt_` and a hash, so an id from an edit never reaches a file
/// name, and `_`, which no camera or look can hold, so the name reads only one
/// way. None when neither is there, so the camera's white balance keeps the
/// plain name.
fn options_mark(options: &LookOptions, own_wb: Option<&OwnWb>) -> Option<String> {
    let shaping = options
        .iter()
        .filter(|(id, _)| own_wb.is_none_or(|own| own.option != **id))
        .map(|(id, value)| format!("{id}={value}\n"));
    let wb = own_wb
        .and_then(|own| own.wb)
        .map(|wb| format!("wb={},{}\n", wb.temperature, wb.tint));
    let lines: String = shaping.chain(wb).collect();
    if lines.is_empty() {
        return None;
    }
    let hex = blake3::hash(lines.as_bytes()).to_hex();
    Some(format!("{MARK_START}{}", &hex[..MARK_HEX_CHARS]))
}

fn is_options_mark(part: &str) -> bool {
    part.strip_prefix(MARK_START).is_some_and(|hex| {
        hex.len() == MARK_HEX_CHARS
            && hex
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    })
}

/// The photo `file_name` is a look file of, the only place that reads such a
/// name: `IMG.CR2` for `IMG.CR2.cam1.abc.lut.png`. None for any other file,
/// such as `my.film.lut.png`, which names no photo. A marker before the ending
/// changes nothing: `IMG.CR2.cam1.abc.opt_0a1b2c3d.lut.png` is `IMG.CR2`'s too.
pub fn photo_of_look_file(file_name: &str) -> Option<&str> {
    let name = file_name.strip_suffix(".lut.png")?;
    let name = match name.rsplit_once('.') {
        Some((rest, mark)) if is_options_mark(mark) => rest,
        _ => name,
    };
    let (rest, look) = name.rsplit_once('.')?;
    let (photo, camera) = rest.rsplit_once('.')?;
    (is_look_name_part(camera) && is_look_name_part(look) && is_supported_image_file(photo))
        .then_some(photo)
}

/// Whether the file `file_name` is a look file of the photo `image_name`
/// beside it. The look file of `IMG.CR2` (`IMG.CR2.cam1.abc.lut.png`) is not
/// `IMG.CR2.jpg`'s.
pub fn is_look_file_of(file_name: &str, image_name: &str) -> bool {
    photo_of_look_file(file_name) == Some(image_name)
}

/// Every look file of `photo` beside it, whichever camera, look, options and
/// white balance made it. The names decide, so a look its provider no longer lists counts.
pub fn look_files_of(photo: &Path) -> Vec<PathBuf> {
    let (Some(folder), Some(photo_name)) = (
        photo.parent(),
        photo.file_name().and_then(|name| name.to_str()),
    ) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            let file_name = entry.file_name();
            file_name
                .to_str()
                .is_some_and(|name| is_look_file_of(name, photo_name))
        })
        .map(|entry| entry.path())
        .filter(|file| file.is_file())
        .collect()
}

/// Where each look file of `photo` goes when `photo` is copied to `copy` in
/// the same folder or another.
pub fn look_file_copies(photo: &Path, copy: &Path) -> Vec<(PathBuf, PathBuf)> {
    let (Some(photo_name), Some(copy_name)) = (
        photo.file_name().and_then(|name| name.to_str()),
        copy.file_name().and_then(|name| name.to_str()),
    ) else {
        return Vec::new();
    };
    look_files_of(photo)
        .into_iter()
        .filter_map(|file| {
            let new_name = file
                .file_name()?
                .to_str()?
                .replacen(photo_name, copy_name, 1);
            let to = copy.with_file_name(new_name);
            Some((file, to))
        })
        .collect()
}

/// The name without extension that ties `file_name` to a photo for "Delete
/// with associated": `IMG` for `IMG.CR2`, `IMG.jpg`, `IMG.xmp`,
/// `IMG.CR2.agexif`, `IMG.CR2.agdata`, `IMG.CR2.a1b2c3.agdata` and
/// `IMG.CR2.cam1.abc.lut.png`. None for a file that is neither a photo nor one
/// of its sidecars, which is never deleted.
// RapidRAW 52138689 (1.6.6): src-tauri/src/file_management.rs `deletion_stem_for`;
// its virtual copy rule is now parse_sidecar_name's.
fn delete_stem(file_name: &str) -> Option<&str> {
    let image_name = photo_of_edits_file(file_name)
        .or_else(|| photo_of_look_file(file_name))
        .or_else(|| file_name.strip_suffix(".xmp"))
        .or_else(|| file_name.strip_suffix(".XMP"))
        .or_else(|| is_supported_image_file(file_name).then_some(file_name))?;
    Path::new(image_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
}

/// Every file "Delete with associated" moves to the trash for the photos
/// `paths` (a virtual copy counts as its photo): in each photo's own folder,
/// the photos and sidecars sharing its name without extension. Names are
/// matched per folder, so deleting `/a/IMG_1.CR2` with `/b/IMG_2.CR2` leaves
/// `/a/IMG_2.CR2` and `/b/IMG_1.CR2` alone. Sorted, each file once.
// RapidRAW fefb6a1b: src-tauri/src/file_management.rs (stems matched per folder)
pub fn files_to_delete_with_associated(paths: &[String]) -> Vec<PathBuf> {
    let mut names_by_folder: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    for path in paths {
        let (photo, _) = parse_virtual_path(path);
        if let (Some(folder), Some(name)) = (
            photo.parent(),
            photo.file_stem().and_then(|stem| stem.to_str()),
        ) {
            names_by_folder
                .entry(folder.to_path_buf())
                .or_default()
                .insert(name.to_string());
        }
    }

    let mut files = Vec::new();
    for (folder, names) in &names_by_folder {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
            if is_file
                && entry
                    .file_name()
                    .to_str()
                    .and_then(delete_stem)
                    .is_some_and(|stem| names.contains(stem))
            {
                files.push(entry.path());
            }
        }
    }
    files.sort();
    files.dedup();
    files
}

/// Whether `file` is an XMP, `IMG.xmp`: named after the photo's stem, so
/// `IMG.CR2` and `IMG.jpg` share it.
pub fn is_xmp(file: &Path) -> bool {
    file.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xmp"))
}

/// Whether a photo other than those in `leaving` still uses `xmp`: a photo
/// in its folder with its stem. Deleting, moving or renaming the RAW of a
/// RAW + JPEG pair leaves the JPEG its XMP. Names compare without case, and a
/// folder that cannot be read counts as using it: keeping the XMP is the safe
/// side.
pub fn xmp_still_used(xmp: &Path, leaving: &HashSet<PathBuf>) -> bool {
    let (Some(folder), Some(stem)) = (xmp.parent(), xmp.file_stem().and_then(|s| s.to_str()))
    else {
        return false;
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return true;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let path = entry.path();
        entry
            .file_name()
            .to_str()
            .is_some_and(is_supported_image_file)
            && path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(stem))
            && !leaving.contains(&path)
    })
}

/// Whether `sidecar` is `photo`'s own edit file, the one whose rating, label
/// and tags the photo's XMP shares. A virtual copy's are its own: writing them
/// would overwrite the photo's XMP, and reading it would give the copy the
/// photo's.
// RapidRAW 5720d633: src-tauri/src/file_management.rs (XMP sync for the primary sidecar only)
pub fn shares_the_xmp(photo: &Path, sidecar: &Path) -> bool {
    sidecar == sidecar_for(photo, None)
}

/// Whether renaming `from` to `to` changes only the case of its name, on a
/// disk that does not tell the two apart: `to` seems to exist because it is
/// `from`. A folder holding a file named exactly `to` is a real clash.
// RapidRAW ad1dc9b9: src-tauri/src/library/file_ops.rs (case-only rename allowed)
pub fn is_case_only_rename(from: &Path, to: &Path) -> bool {
    from != to
        && from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase()
        && !to
            .parent()
            .and_then(|folder| fs::read_dir(folder).ok())
            .is_some_and(|entries| {
                entries
                    .filter_map(Result::ok)
                    .any(|entry| Some(entry.file_name().as_os_str()) == to.file_name())
            })
}

/// How an XMP reaches one of its photos' new names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    Copy,
    Move,
}

/// What renaming photos does to the XMP they share: one file at each of
/// `targets`, the new names in order. Each but the last is a copy; the last
/// takes the file itself, unless a photo that kept the old name still uses it.
pub fn xmp_after_rename(targets: &[PathBuf], still_used: bool) -> Vec<(PathBuf, Carry)> {
    let mut unique: Vec<&PathBuf> = Vec::new();
    for target in targets {
        if !unique.contains(&target) {
            unique.push(target);
        }
    }
    let last = unique.len().saturating_sub(1);
    unique
        .into_iter()
        .enumerate()
        .map(|(i, target)| {
            let carry = if i == last && !still_used {
                Carry::Move
            } else {
                Carry::Copy
            };
            (target.clone(), carry)
        })
        .collect()
}

/// The files one copy or move will write, by destination. Each destination
/// takes one source: a path already on disk, or planned for another source of
/// the same operation, is refused, never overwritten.
#[derive(Debug, Default)]
pub struct Destinations {
    planned: HashMap<String, PathBuf>,
}

impl Destinations {
    /// Destinations compare without case: on Windows and macOS `IMG.CR2` and
    /// `img.CR2` are one file. Where they are two, refusing is the safe side.
    fn key(destination: &Path) -> String {
        destination.to_string_lossy().to_lowercase()
    }

    /// Whether anything is at `destination` on disk (a broken link counts), or
    /// a file of this operation is planned there.
    pub fn is_taken(&self, destination: &Path) -> bool {
        self.planned.contains_key(&Self::key(destination))
            || fs::symlink_metadata(destination).is_ok()
    }

    /// Plans `source` to be written at `destination`. `Ok(true)` when newly
    /// planned; `Ok(false)` when this same source is planned there already, as
    /// the `.xmp` a RAW and its JPEG share is when both are selected.
    // RapidRAW fefb6a1b: src-tauri/src/file_management.rs (destinations planned earlier are refused too)
    pub fn claim(&mut self, source: &Path, destination: &Path) -> Result<bool, FileOpError> {
        let key = Self::key(destination);
        match self.planned.get(&key) {
            Some(planned) if planned == source => Ok(false),
            Some(planned) => Err(FileOpError::SameDestination {
                first: planned.clone(),
                second: source.to_path_buf(),
                destination: destination.to_path_buf(),
            }),
            None if fs::symlink_metadata(destination).is_ok() => {
                Err(FileOpError::DestinationExists(destination.to_path_buf()))
            }
            None => {
                self.planned.insert(key, source.to_path_buf());
                Ok(true)
            }
        }
    }
}

/// The name of `file_name`, one of `photo`'s files, for the photo's copy
/// `copy`: `IMG.CR2.agdata` becomes `IMG_copy_1.CR2.agdata`, and the XMP,
/// named after the stem alone (`IMG.xmp`), becomes `IMG_copy_1.xmp`. None for
/// a file named after neither, which is left out rather than written over
/// itself.
fn companion_name(file_name: &str, photo: &FileName, copy: &FileName) -> Option<String> {
    if let Some(rest) = file_name.strip_prefix(photo.name.as_str()) {
        return Some(format!("{}{rest}", copy.name));
    }
    file_name
        .strip_prefix(photo.stem.as_str())
        .filter(|rest| rest.starts_with('.'))
        .map(|rest| format!("{}{rest}", copy.stem))
}

/// A file name and its stem.
struct FileName {
    name: String,
    stem: String,
}

/// Where each of `files` goes when `photo` is duplicated in its own folder.
/// `files` are the photo and its own files, as `find_all_associated_files`
/// lists them. The copy is `<stem>_copy_<n>`, at the first `n` where neither
/// the photo nor any of its files is taken, so the copy never lands on another
/// photo's sidecar or XMP, and the XMP is never copied onto itself. Each
/// destination is claimed in `destinations`.
pub fn same_folder_copy(
    photo: &Path,
    files: &[PathBuf],
    destinations: &mut Destinations,
) -> Result<Vec<(PathBuf, PathBuf)>, FileOpError> {
    let no_name = || FileOpError::NoFileName(photo.to_path_buf());
    let folder = photo.parent().ok_or_else(no_name)?;
    let original = FileName {
        name: photo
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(no_name)?
            .to_string(),
        stem: photo
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(no_name)?
            .to_string(),
    };
    let extension = photo
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");

    let mut n: usize = 1;
    loop {
        let stem = format!("{}_copy_{n}", original.stem);
        let copy = FileName {
            name: format!("{stem}.{extension}"),
            stem,
        };
        let plan: Vec<(PathBuf, PathBuf)> = files
            .iter()
            .filter_map(|file| {
                let name = file.file_name()?.to_str()?;
                let destination = folder.join(companion_name(name, &original, &copy)?);
                Some((file.clone(), destination))
            })
            .collect();
        if plan
            .iter()
            .all(|(_, destination)| !destinations.is_taken(destination))
        {
            for (source, destination) in &plan {
                destinations.claim(source, destination)?;
            }
            return Ok(plan);
        }
        n += 1;
    }
}

/// The selection after a rename: one path per path in `inputs`, in order. A
/// renamed photo takes its new path, a virtual copy keeps its `?vc=` id, and a
/// photo that was not renamed keeps its path, so the interface can map the
/// result back to its selection by index.
// RapidRAW 4f64511a: src-tauri/src/file_management.rs (rename_files returns one path per input)
pub fn paths_after_rename(inputs: &[String], renames: &HashMap<String, String>) -> Vec<String> {
    inputs
        .iter()
        .map(|input| {
            let (photo, copy_id) = split_virtual_path(input);
            let renamed = renames.get(photo).map_or(photo, String::as_str);
            match copy_id {
                Some(id) => format!("{renamed}{VIRTUAL_COPY}{id}"),
                None => renamed.to_string(),
            }
        })
        .collect()
}

/// `text` as XMP stores it in an element or attribute value: `R&D` is written
/// `R&amp;D`, so the file stays valid XML.
// RapidRAW fefb6a1b: src-tauri/src/file_management.rs (escape on write)
pub fn xmp_text(text: &str) -> Cow<'_, str> {
    quick_xml::escape::escape(text)
}

/// Text read from an XMP element or attribute value: `R&amp;D` is `R&D`. Text
/// that is not valid escaped XML, such as a bare `&` written before tags were
/// escaped, is kept as written.
// RapidRAW fefb6a1b: src-tauri/src/file_management.rs (unescape on read)
pub fn xmp_text_read(raw: &str) -> String {
    quick_xml::escape::unescape(raw).map_or_else(|_| raw.to_string(), Cow::into_owned)
}

/// The photo whose edits or EXIF cache `file_name` holds: `IMG.CR2` for
/// `IMG.CR2.agdata`, `IMG.CR2.a1b2c3.agdata` and `IMG.CR2.agexif`.
fn photo_of_edits_file(file_name: &str) -> Option<&str> {
    parse_sidecar_name(file_name)
        .map(|(name, _)| name)
        .or_else(|| file_name.strip_suffix(".agexif"))
}

/// Writes a generated file into `dir` as `stem.extension`, or
/// `stem_N.extension` with the first N that is free, and returns its path.
/// `write` fills a temporary file in `dir` first; only a complete file gets
/// its name, and a failed write leaves nothing behind. A name is free when no
/// file has it (in any letter case, as the file system decides) and no edits
/// (`.agdata`, a virtual copy's included) or EXIF cache (`.agexif`) of that
/// name is left beside it, so a new result never replaces an earlier one or
/// opens with its edits. Two saves at once each keep their file.
// RapidRAW ea319a90: src-tauri/src/output_files.rs `write_unique_output`
// (moved into file_management.rs by ec3ad01a); here it takes a writer, so an
// image is encoded straight into the file instead of into a second buffer.
pub fn write_unique_output(
    dir: &Path,
    stem: &str,
    extension: &str,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<PathBuf> {
    write_unique_output_with(dir, stem, extension, write, fs::File::sync_all)
}

/// [`write_unique_output`] with the full flush passed in, so a test can make
/// the disk refuse it.
fn write_unique_output_with(
    dir: &Path,
    stem: &str,
    extension: &str,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
    full_flush: impl FnOnce(&fs::File) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".ag-output-").suffix(".tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temporary = builder.tempfile_in(dir)?;
    write(temporary.as_file_mut())?;
    // RapidRAW 9be11cd8c: src-tauri/src/file_management.rs `write_unique_output`
    // (a disk that refuses the full flush still gets the file)
    super::atomic_write::flush(temporary.as_file(), full_flush)?;

    let mut edited_names = HashSet::new();
    for entry in fs::read_dir(dir)? {
        if let Some(name) = entry?.file_name().to_str() {
            let name = name.to_lowercase();
            if let Some(photo) = photo_of_edits_file(&name) {
                edited_names.insert(photo.to_owned());
            }
        }
    }

    let mut counter = 0_u64;
    loop {
        let name = if counter == 0 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem}_{counter}.{extension}")
        };
        let path = dir.join(&name);
        let mut has_edits = edited_names.contains(&name.to_lowercase());
        // Direct checks also follow the file system's case and Unicode rules.
        for suffix in [".agdata", ".agexif"] {
            if has_edits {
                break;
            }
            let mut sidecar = path.as_os_str().to_owned();
            sidecar.push(suffix);
            has_edits = Path::new(&sidecar).try_exists()?;
        }
        if !has_edits {
            // No-clobber: another save taking this name after the scan loses
            // nothing, this one moves on to the next number.
            match temporary.persist_noclobber(&path) {
                Ok(_) => return Ok(path),
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                    temporary = error.file;
                }
                Err(error) if is_exclusive_rename_unsupported(&error.error) => {
                    match persist_through_placeholder(error.file, &path)? {
                        None => return Ok(path),
                        Some(file) => temporary = file,
                    }
                }
                Err(error) => return Err(error.error),
            }
        }
        counter = counter
            .checked_add(1)
            .ok_or_else(|| io::Error::other("No available output file name"))?;
    }
}

// RapidRAW 7af29d6f: src-tauri/src/library/file_ops.rs `is_exclusive_rename_unsupported`.
/// Whether a no-clobber rename failed because the drive cannot do one, not
/// because of the name: exFAT and network shares on macOS answer os error 45.
fn is_exclusive_rename_unsupported(error: &io::Error) -> bool {
    match error.kind() {
        io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied => true,
        #[cfg(unix)]
        _ => matches!(
            error.raw_os_error(),
            Some(code) if code == libc::ENOTSUP || code == libc::EOPNOTSUPP
        ),
        #[cfg(not(unix))]
        _ => false,
    }
}

// RapidRAW 7af29d6f: src-tauri/src/library/file_ops.rs `write_unique_output`.
/// Saves `temporary` at `path` on a drive with no exclusive rename: claims the
/// name with an exclusive create, then renames over that empty placeholder.
/// Gives the file back when the name is already taken.
fn persist_through_placeholder(
    temporary: tempfile::NamedTempFile,
    path: &Path,
) -> io::Result<Option<tempfile::NamedTempFile>> {
    let claimed = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path);
    match claimed {
        // The placeholder's handle is closed before the rename replaces it.
        Ok(placeholder) => drop(placeholder),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(Some(temporary)),
        Err(error) => return Err(error),
    }
    if let Err(error) = temporary.persist(path) {
        let _ = fs::remove_file(path);
        return Err(error.error);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_management::{
        copy_files_on_disk, duplicate_file_on_disk, files_to_delete_from_disk,
        find_all_associated_files, move_files_on_disk, rename_files_on_disk,
        sync_metadata_from_xmp, sync_metadata_to_xmp,
    };
    use crate::image_processing::ImageMetadata;

    fn is_sidecar(path: &Path) -> bool {
        path.extension()
            .is_some_and(|e| e == crate::file_management::SIDECAR_EXTENSION)
    }

    /// A sidecar is written as a real one, carrying `text` as its tag, because a
    /// sidecar that does not read gets a rescue copy beside it (mods/salvage.rs).
    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = if is_sidecar(path) {
            serde_json::json!({ "version": 1, "rating": 0, "adjustments": {}, "tags": [text] })
                .to_string()
        } else {
            text.to_string()
        };
        fs::write(path, text).unwrap();
    }

    /// The text `write` was given.
    fn read(path: &Path) -> String {
        let text = fs::read_to_string(path).unwrap();
        if !is_sidecar(path) {
            return text;
        }
        let meta: ImageMetadata = serde_json::from_str(&text).unwrap();
        meta.tags.unwrap().remove(0)
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn no_options() -> LookOptions {
        LookOptions::new()
    }

    fn options(entries: &[(&str, bool)]) -> LookOptions {
        entries
            .iter()
            .map(|(id, value)| (id.to_string(), *value))
            .collect()
    }

    /// A look file with an option away from its default, as `look_file_for`
    /// names one.
    const WITH_OPTION: &str = "IMG.CR2.cam1.x.opt_0a1b2c3d.lut.png";

    #[test]
    fn a_look_files_name_is_read_back_as_its_photos() {
        let photo = Path::new("/photos/IMG.CR2");
        let file = look_file_for(photo, "cam-1", "abc", &no_options(), None).expect("a name");
        assert_eq!(file, Path::new("/photos/IMG.CR2.cam-1.abc.lut.png"));
        let name = file.file_name().and_then(|n| n.to_str()).expect("a name");
        assert!(is_look_file_of(name, "IMG.CR2"));
        assert_eq!(
            look_file_for(photo, "../x", "abc", &no_options(), None),
            None
        );
        assert_eq!(look_file_for(photo, "cam1", "A", &no_options(), None), None);
    }

    #[test]
    fn a_photos_look_files_are_all_of_its_own_and_nothing_else() {
        let dir = tempfile::tempdir().expect("folder");
        let photo = dir.path().join("IMG.CR2");
        let own = [
            "IMG.CR2.cam1.abc.lut.png",
            "IMG.CR2.cam2.gone.lut.png",
            WITH_OPTION,
        ];
        for name in own {
            write(&dir.path().join(name), "look");
        }
        for name in [
            "IMG.CR2",
            "IMG.CR2.agdata",
            "IMG.CR2.agexif",
            "my.film.lut.png",
            "IMG.CR2.jpg.cam1.abc.lut.png",
            "IMG.CR3.cam1.abc.lut.png",
            "OTHER.CR2.cam1.abc.lut.png",
            "notes.txt",
        ] {
            write(&dir.path().join(name), "other");
        }
        fs::create_dir(dir.path().join("IMG.CR2.cam1.dir.lut.png")).expect("folder");

        let mut found = look_files_of(&photo);
        found.sort();
        let mut want = own.map(|name| dir.path().join(name)).to_vec();
        want.sort();
        assert_eq!(found, want);
    }

    #[test]
    fn a_photo_in_a_folder_that_will_not_read_has_no_look_files() {
        let dir = tempfile::tempdir().expect("folder");
        assert!(look_files_of(&dir.path().join("gone").join("IMG.CR2")).is_empty());
    }

    #[test]
    fn a_look_file_with_an_option_keeps_its_start_and_end_and_is_read_back() {
        let photo = Path::new("/photos/IMG.CR2");
        let file = look_file_for(photo, "cam1", "abc", &options(&[("optionA", true)]), None)
            .expect("a name");
        let name = file.file_name().and_then(|n| n.to_str()).expect("a name");
        assert!(name.starts_with("IMG.CR2.cam1.abc."), "{name}");
        assert!(name.ends_with(".lut.png"), "{name}");
        assert_ne!(name, "IMG.CR2.cam1.abc.lut.png");
        assert!(is_look_file_of(name, "IMG.CR2"));
    }

    /// On and off must not overwrite each other, and the name must not change
    /// with the order a map came in.
    #[test]
    fn each_set_of_options_has_its_own_name() {
        let photo = Path::new("/photos/IMG.CR2");
        let name_of = |set: &LookOptions| look_file_for(photo, "cam1", "abc", set, None);
        let names = [
            name_of(&no_options()),
            name_of(&options(&[("optionA", true)])),
            name_of(&options(&[("optionA", false)])),
            name_of(&options(&[("optionB", true)])),
            name_of(&options(&[("optionA", true), ("optionB", true)])),
        ];
        for (i, one) in names.iter().enumerate() {
            for other in &names[i + 1..] {
                assert_ne!(one, other);
            }
        }
        assert_eq!(
            name_of(&options(&[("optionA", true), ("optionB", true)])),
            name_of(&options(&[("optionB", true), ("optionA", true)]))
        );
    }

    fn follow(wb: Option<LookWb>) -> OwnWb {
        OwnWb {
            option: "optionW".to_string(),
            wb,
        }
    }

    const WARM: LookWb = LookWb {
        temperature: 4300,
        tint: -12,
    };

    /// The option alone changes nothing: at the camera's white balance the look
    /// is the one without it.
    #[test]
    fn the_cameras_white_balance_keeps_todays_name() {
        let photo = Path::new("/photos/IMG.CR2");
        let today = look_file_for(photo, "cam1", "abc", &no_options(), None);
        let set = options(&[("optionW", true)]);
        let own = follow(None);
        assert_eq!(look_file_for(photo, "cam1", "abc", &set, Some(&own)), today);
        assert_eq!(
            today.expect("a name"),
            Path::new("/photos/IMG.CR2.cam1.abc.lut.png")
        );
    }

    #[test]
    fn with_another_option_the_cameras_white_balance_keeps_that_options_name() {
        let photo = Path::new("/photos/IMG.CR2");
        let other = options(&[("optionA", true)]);
        let both = options(&[("optionA", true), ("optionW", true)]);
        assert_eq!(
            look_file_for(photo, "cam1", "abc", &both, Some(&follow(None))),
            look_file_for(photo, "cam1", "abc", &other, None)
        );
    }

    #[test]
    fn each_white_balance_has_its_own_name_with_or_without_other_options() {
        let photo = Path::new("/photos/IMG.CR2");
        let name_of = |set: &LookOptions, own: Option<&OwnWb>| {
            look_file_for(photo, "cam1", "abc", set, own).expect("a name")
        };
        let (plain, other) = (no_options(), options(&[("optionA", true)]));
        let cooler = LookWb {
            temperature: 6500,
            ..WARM
        };
        let tinted = LookWb { tint: 12, ..WARM };
        let names = [
            name_of(&plain, None),
            name_of(&other, None),
            name_of(&plain, Some(&follow(Some(WARM)))),
            name_of(&plain, Some(&follow(Some(cooler)))),
            name_of(&plain, Some(&follow(Some(tinted)))),
            name_of(&other, Some(&follow(Some(WARM)))),
        ];
        for (i, one) in names.iter().enumerate() {
            for other in &names[i + 1..] {
                assert_ne!(one, other);
            }
            let name = one.file_name().and_then(|n| n.to_str()).expect("a name");
            assert!(is_look_file_of(name, "IMG.CR2"), "{name}");
            assert!(name.starts_with("IMG.CR2.cam1.abc."), "{name}");
            assert!(name.ends_with(".lut.png"), "{name}");
        }
    }

    /// Equal white balances give one name, on this run and on every later one.
    #[test]
    fn the_name_of_a_white_balance_never_changes() {
        let own = follow(Some(WARM));
        let set = options(&[("optionW", true)]);
        assert_eq!(
            look_file_for(Path::new("IMG.CR2"), "cam1", "abc", &set, Some(&own)),
            Some(PathBuf::from("IMG.CR2.cam1.abc.opt_95a686a3.lut.png"))
        );
    }

    #[test]
    fn a_white_balance_rounds_to_whole_units_either_way() {
        let of = |temperature, tint| LookWb::of(WhiteBalance { temperature, tint });
        assert_eq!(of(4299.6, -11.6), WARM);
        assert_eq!(of(4300.4, -12.4), WARM);
        assert_eq!(of(4300.0, -0.2), of(4300.0, 0.2));
        assert_eq!(LookWb::of(WARM.white()), WARM);
    }

    /// A name written today must still be found by every later version.
    #[test]
    fn the_name_of_a_set_of_options_never_changes() {
        let file = look_file_for(
            Path::new("IMG.CR2"),
            "cam1",
            "abc",
            &options(&[("optionA", true), ("optionB", false)]),
            None,
        );
        assert_eq!(
            file.expect("a name"),
            Path::new("IMG.CR2.cam1.abc.opt_688a154f.lut.png")
        );
    }

    /// An option's id can hold anything an edit file says; what reaches the
    /// disk is the marker alone.
    #[test]
    fn an_options_id_never_reaches_the_file_name() {
        let photo = Path::new("/photos/IMG.CR2");
        let set = options(&[(r"..\..\evil/name", true)]);
        let file = look_file_for(photo, "cam1", "abc", &set, None).expect("a name");
        assert_eq!(file.parent(), Some(Path::new("/photos")));
        let name = file.file_name().and_then(|n| n.to_str()).expect("a name");
        assert!(is_look_file_of(name, "IMG.CR2"), "{name}");
    }

    #[test]
    fn a_marked_look_file_belongs_to_the_photo_with_exactly_that_name() {
        assert!(is_look_file_of(WITH_OPTION, "IMG.CR2"));
        assert!(!is_look_file_of(WITH_OPTION, "IMG.CR2.jpg"));
        assert!(!is_look_file_of(WITH_OPTION, "IMG.CR3"));
        let of_jpeg = "IMG.CR2.jpg.cam1.x.opt_0a1b2c3d.lut.png";
        assert!(is_look_file_of(of_jpeg, "IMG.CR2.jpg"));
        assert!(!is_look_file_of(of_jpeg, "IMG.CR2"));
    }

    /// A look's id can't hold `_`, so a marked name can't be read as the plain
    /// name of a longer photo.
    #[test]
    fn a_marker_could_not_be_a_look() {
        assert!(!is_look_name_part("opt_0a1b2c3d"));
        assert!(!is_look_file_of(
            "IMG.CR2.cam1.opt_0a1b2c3d.lut.png",
            "IMG.CR2"
        ));
    }

    #[test]
    fn a_marker_must_be_exact() {
        for name in [
            "IMG.CR2.cam1.x.opt_.lut.png",
            "IMG.CR2.cam1.x.opt_0a1b2c3.lut.png",
            "IMG.CR2.cam1.x.opt_0a1b2c3d4.lut.png",
            "IMG.CR2.cam1.x.opt_0A1B2C3D.lut.png",
            "IMG.CR2.cam1.x.opt_0a1b2c3g.lut.png",
            "IMG.CR2.cam1.x.opt-0a1b2c3d.lut.png",
            "IMG.CR2.cam1.x.opt_0a1b2c3d.opt_0a1b2c3d.lut.png",
            "IMG.CR2.more.cam1.x.opt_0a1b2c3d.lut.png",
        ] {
            assert!(!is_look_file_of(name, "IMG.CR2"), "{name}");
        }
    }

    #[test]
    fn a_marked_look_file_is_not_a_photo() {
        assert!(!is_supported_image_file(WITH_OPTION));
        assert!(!is_supported_image_file(format!("/p/{WITH_OPTION}")));
    }

    #[test]
    fn a_moved_photo_takes_its_marked_look_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join(WITH_OPTION), "look");
        write(
            &folder.join("OTHER.CR2.cam1.x.opt_0a1b2c3d.lut.png"),
            "other",
        );
        fs::create_dir_all(&target).unwrap();

        move_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(&target)).unwrap();

        assert_eq!(names_in(&target), ["IMG.CR2", WITH_OPTION]);
        assert_eq!(names_in(&folder), ["OTHER.CR2.cam1.x.opt_0a1b2c3d.lut.png"]);
    }

    #[test]
    fn a_copied_photo_takes_its_marked_look_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join(WITH_OPTION), "look");
        fs::create_dir_all(&target).unwrap();

        copy_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(&target)).unwrap();

        assert_eq!(names_in(&target), ["IMG.CR2", WITH_OPTION]);
        assert_eq!(read(&target.join(WITH_OPTION)), "look");
    }

    #[test]
    fn a_renamed_photo_takes_its_marked_look_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join(WITH_OPTION), "look");

        rename_files_on_disk(&[text(&folder.join("IMG.CR2"))], "trip").unwrap();

        assert_eq!(
            names_in(folder),
            ["trip.CR2", "trip.CR2.cam1.x.opt_0a1b2c3d.lut.png"]
        );
    }

    #[test]
    fn a_deleted_photo_takes_its_marked_look_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join(WITH_OPTION), "look");

        assert_eq!(
            files_to_delete_from_disk(&[text(&folder.join("IMG.CR2"))]),
            [folder.join("IMG.CR2"), folder.join(WITH_OPTION)]
        );
        assert_eq!(
            files_to_delete_with_associated(&[text(&folder.join("IMG.CR2"))]),
            [folder.join("IMG.CR2"), folder.join(WITH_OPTION)]
        );
    }

    #[test]
    fn sidecars_belong_to_the_photo_with_exactly_that_name() {
        assert!(is_sidecar_of("IMG.CR2.agdata", "IMG.CR2"));
        assert!(is_sidecar_of("IMG.CR2.a1b2c3.agdata", "IMG.CR2"));
        assert!(!is_sidecar_of("IMG.CR2.jpg.agdata", "IMG.CR2"));
        assert!(!is_sidecar_of("IMG.CR2.jpg.a1b2c3.agdata", "IMG.CR2"));
        assert!(is_sidecar_of("IMG.CR2.jpg.a1b2c3.agdata", "IMG.CR2.jpg"));
        assert!(!is_sidecar_of("IMG.CR2.agexif", "IMG.CR2"));
        assert!(!is_sidecar_of("IMG.CR2", "IMG.CR2"));
    }

    #[test]
    fn look_files_belong_to_the_photo_with_exactly_that_name() {
        assert!(is_look_file_of("IMG.CR2.cam1.abc.lut.png", "IMG.CR2"));
        assert!(is_look_file_of("IMG.CR2.cam-2.look-2.lut.png", "IMG.CR2"));
        assert!(is_look_file_of(
            "IMG.CR2.a234567890123456.b234567890123456.lut.png",
            "IMG.CR2"
        ));
        assert!(is_look_file_of("IMG.CR2.jpg.cam1.x.lut.png", "IMG.CR2.jpg"));
        assert!(!is_look_file_of("IMG.CR2.cam1.x.lut.png", "IMG.CR2.jpg"));
        assert!(!is_look_file_of("IMG.CR2.jpg.cam1.x.lut.png", "IMG.CR2"));
        assert!(!is_look_file_of("IMG.CR2.cam1.x.lut.png", "IMG.CR3"));
        assert!(!is_look_file_of("IMG.CR2.agdata", "IMG.CR2"));
        assert!(!is_look_file_of("IMG.CR2", "IMG.CR2"));
    }

    #[test]
    fn a_look_file_needs_both_parts_valid_and_the_exact_ending() {
        for name in [
            "IMG.CR2.lut.png",
            "IMG.CR2..lut.png",
            "IMG.CR2..abc.lut.png",
            "IMG.CR2.cam1..lut.png",
            "IMG.CR2.-cam.abc.lut.png",
            "IMG.CR2.cam1.-abc.lut.png",
            "IMG.CR2.CAM.abc.lut.png",
            "IMG.CR2.cam1.ABC.lut.png",
            "IMG.CR2.a_b.abc.lut.png",
            "IMG.CR2.cam1.a b.lut.png",
            "IMG.CR2.cam1.é.lut.png",
            "IMG.CR2.a2345678901234567.abc.lut.png",
            "IMG.CR2.cam1.a2345678901234567.lut.png",
            "IMG.CR2.cam1.abc.LUT.PNG",
            "IMG.CR2.cam1.abc.lut.jpg",
            "IMG.CR2.cam1.abc.png",
            "IMG.CR2.more.cam1.abc.lut.png",
        ] {
            assert!(!is_look_file_of(name, "IMG.CR2"), "{name}");
        }
    }

    #[test]
    fn a_name_with_one_part_is_not_a_look_file() {
        assert!(!is_look_file_of("IMG.CR2.abc.lut.png", "IMG.CR2"));
        assert!(!is_look_file_of("IMG.cr2.abc.lut.png", "IMG.cr2"));
        assert!(is_supported_image_file("IMG.CR2.abc.lut.png"));
        assert!(is_supported_image_file("IMG.cr2.abc.lut.png"));
    }

    #[test]
    fn a_look_file_is_not_a_photo_however_it_is_asked() {
        // By name, as `list_images_in_dir` asks, and by whole path, as
        // `list_images_recursive` and the counts do.
        assert!(!is_supported_image_file("IMG.CR2.cam1.abc.lut.png"));
        assert!(!is_supported_image_file("/p/IMG.CR2.cam1.abc.lut.png"));
        assert!(!is_supported_image_file(Path::new(
            "/p/IMG.CR2.cam1.abc.lut.png"
        )));
    }

    #[test]
    fn a_png_that_names_no_photo_stays_a_photo() {
        for name in [
            "IMG.png",
            "IMG.CR2.png",
            "film.lut.png",
            "my.film.lut.png",
            "an.other.film.lut.png",
            "IMG.CR2.cam1.ABC.lut.png",
            "unknown.ext.cam1.abc.lut.png",
        ] {
            assert!(is_supported_image_file(name), "{name}");
        }
    }

    #[test]
    fn a_photos_look_files_are_found_with_its_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.cam1.x.lut.png",
            "IMG.CR2.cam1.y.lut.png",
            "IMG.CR2.jpg",
            "IMG.CR2.jpg.cam-2.z.lut.png",
        ] {
            write(&folder.join(name), name);
        }
        let found = |photo: &str| {
            let mut names: Vec<String> = find_all_associated_files(&folder.join(photo))
                .unwrap()
                .iter()
                .map(|file| file.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };

        assert_eq!(
            found("IMG.CR2"),
            [
                "IMG.CR2",
                "IMG.CR2.cam1.x.lut.png",
                "IMG.CR2.cam1.y.lut.png"
            ]
        );
        assert_eq!(
            found("IMG.CR2.jpg"),
            ["IMG.CR2.jpg", "IMG.CR2.jpg.cam-2.z.lut.png"]
        );
    }

    #[test]
    fn a_moved_photo_takes_its_look_files_and_leaves_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        for name in [
            "IMG.CR2",
            "IMG.CR2.cam1.x.lut.png",
            "IMG.jpg",
            "IMG.jpg.cam1.x.lut.png",
            "OTHER.CR2.cam1.x.lut.png",
        ] {
            write(&folder.join(name), name);
        }
        fs::create_dir_all(&target).unwrap();

        move_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(&target)).unwrap();

        assert_eq!(names_in(&target), ["IMG.CR2", "IMG.CR2.cam1.x.lut.png"]);
        assert_eq!(
            read(&target.join("IMG.CR2.cam1.x.lut.png")),
            "IMG.CR2.cam1.x.lut.png"
        );
        assert_eq!(
            names_in(&folder),
            [
                "IMG.jpg",
                "IMG.jpg.cam1.x.lut.png",
                "OTHER.CR2.cam1.x.lut.png"
            ]
        );
    }

    #[test]
    fn a_look_file_already_at_the_destination_stops_the_move() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.CR2.cam1.x.lut.png"), "new");
        write(&target.join("IMG.CR2.cam1.x.lut.png"), "already there");

        let moved = move_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(&target));

        assert!(
            moved
                .unwrap_err()
                .contains("File already exists at destination")
        );
        assert_eq!(
            read(&target.join("IMG.CR2.cam1.x.lut.png")),
            "already there"
        );
        assert_eq!(names_in(&folder), ["IMG.CR2", "IMG.CR2.cam1.x.lut.png"]);
    }

    #[test]
    fn a_copied_photo_takes_its_look_files_to_another_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        for name in [
            "IMG.CR2",
            "IMG.CR2.cam1.x.lut.png",
            "IMG.CR2.jpg.cam1.x.lut.png",
        ] {
            write(&folder.join(name), name);
        }
        fs::create_dir_all(&target).unwrap();

        copy_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(&target)).unwrap();

        assert_eq!(names_in(&target), ["IMG.CR2", "IMG.CR2.cam1.x.lut.png"]);
        assert_eq!(
            read(&target.join("IMG.CR2.cam1.x.lut.png")),
            "IMG.CR2.cam1.x.lut.png"
        );
        assert_eq!(names_in(&folder).len(), 3);
    }

    #[test]
    fn a_photo_copied_in_its_folder_gets_its_own_look_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.CR2.cam1.x.lut.png"), "look");
        // A leftover of a deleted first copy: its name is taken.
        write(&folder.join("IMG_copy_1.CR2.cam1.x.lut.png"), "leftover");

        copy_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(folder)).unwrap();

        assert_eq!(read(&folder.join("IMG_copy_2.CR2.cam1.x.lut.png")), "look");
        assert_eq!(read(&folder.join("IMG.CR2.cam1.x.lut.png")), "look");
        assert_eq!(
            read(&folder.join("IMG_copy_1.CR2.cam1.x.lut.png")),
            "leftover"
        );
    }

    #[test]
    fn a_duplicated_photo_gets_its_own_look_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.cam1.x.lut.png",
            "IMG.CR2.cam1.y.lut.png",
            "IMG.CR2.jpg.cam-2.z.lut.png",
        ] {
            write(&folder.join(name), name);
        }

        let copy = duplicate_file_on_disk(&text(&folder.join("IMG.CR2"))).unwrap();

        assert_eq!(copy, text(&folder.join("IMG_copy.CR2")));
        assert_eq!(
            names_in(folder),
            [
                "IMG.CR2",
                "IMG.CR2.cam1.x.lut.png",
                "IMG.CR2.cam1.y.lut.png",
                "IMG.CR2.jpg.cam-2.z.lut.png",
                "IMG_copy.CR2",
                "IMG_copy.CR2.cam1.x.lut.png",
                "IMG_copy.CR2.cam1.y.lut.png",
            ]
        );
        assert_eq!(
            read(&folder.join("IMG_copy.CR2.cam1.y.lut.png")),
            "IMG.CR2.cam1.y.lut.png"
        );
    }

    /// A link at `link` to `target`; false where the OS will not make one.
    fn plant(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, link);
        made.is_ok()
    }

    #[test]
    fn a_duplicate_is_not_written_through_a_planted_link() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("photos");
        let outside = dir.path().join("outside.txt");
        write(&folder.join("IMG.CR2"), "photo");
        write(&folder.join("IMG.CR2.agdata"), "edit");
        write(&folder.join("IMG.CR2.cam1.x.lut.png"), "look");
        for planted in [
            "IMG_copy.CR2",
            "IMG_copy.CR2.agdata",
            "IMG_copy.CR2.cam1.x.lut.png",
        ] {
            if !plant(&outside, &folder.join(planted)) {
                return;
            }
            let copy = duplicate_file_on_disk(&text(&folder.join("IMG.CR2"))).unwrap();
            assert!(!outside.exists(), "{planted}: written through the link");
            // The name with the link is passed over, and the copy is whole.
            assert_eq!(copy, text(&folder.join("IMG_copy_1.CR2")));
            assert_eq!(read(&folder.join("IMG_copy_1.CR2.agdata")), "edit");
            assert_eq!(read(&folder.join("IMG_copy_1.CR2.cam1.x.lut.png")), "look");
            for made in [
                "IMG_copy_1.CR2",
                "IMG_copy_1.CR2.agdata",
                "IMG_copy_1.CR2.cam1.x.lut.png",
            ] {
                fs::remove_file(folder.join(made)).unwrap();
            }
            fs::remove_file(folder.join(planted)).unwrap();
        }
    }

    #[test]
    fn a_photo_that_is_itself_a_link_still_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("photos");
        let real = dir.path().join("elsewhere.CR2");
        fs::write(&real, "pixels").unwrap();
        fs::create_dir_all(&folder).unwrap();
        if !plant(&real, &folder.join("IMG.CR2")) {
            return;
        }
        let copy = duplicate_file_on_disk(&text(&folder.join("IMG.CR2"))).unwrap();
        assert_eq!(copy, text(&folder.join("IMG_copy.CR2")));
        assert_eq!(fs::read_to_string(&copy).unwrap(), "pixels");
        assert!(!safe_fs_is_link(&folder.join("IMG_copy.CR2")));
    }

    fn safe_fs_is_link(path: &Path) -> bool {
        crate::mods::safe_fs::is_link(path)
    }

    #[test]
    fn a_copy_is_not_written_through_a_link_that_appears_at_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        let outside = dir.path().join("outside.txt");
        write(&from.join("IMG.CR2"), "photo");
        write(&from.join("IMG.CR2.agdata"), "edit");
        fs::create_dir_all(&to).unwrap();
        if !plant(&outside, &to.join("IMG.CR2.agdata")) {
            return;
        }
        // The link is there when the copy is planned, so the copy is refused;
        // nothing is written through it.
        assert!(copy_files_on_disk(&[text(&from.join("IMG.CR2"))], &text(&to)).is_err());
        assert!(!outside.exists());
    }

    #[test]
    fn a_linked_companion_stops_a_copy_before_anything_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        let secret = dir.path().join("secret.txt");
        fs::write(&secret, "private").unwrap();
        write(&from.join("IMG.CR2"), "photo");
        fs::create_dir_all(&to).unwrap();
        if !plant(&secret, &from.join("IMG.CR2.agdata")) {
            return;
        }
        let error = copy_files_on_disk(&[text(&from.join("IMG.CR2"))], &text(&to)).unwrap_err();
        assert!(error.contains("is a link"), "{error}");
        assert!(names_in(&to).is_empty());
    }

    #[test]
    fn a_linked_sidecar_stops_a_duplicate_before_anything_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("photos");
        let secret = dir.path().join("secret.txt");
        fs::write(&secret, "private").unwrap();
        write(&folder.join("IMG.CR2"), "photo");
        if !plant(&secret, &folder.join("IMG.CR2.agdata")) {
            return;
        }
        let error = duplicate_file_on_disk(&text(&folder.join("IMG.CR2"))).unwrap_err();
        assert!(error.contains("is a link"), "{error}");
        assert_eq!(names_in(&folder), ["IMG.CR2", "IMG.CR2.agdata"]);
    }

    #[test]
    fn a_shared_xmp_is_not_carried_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("photos");
        let outside = dir.path().join("outside.txt");
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.JPG"), "jpeg");
        write(&folder.join("IMG.xmp"), "xmp");
        if !plant(&outside, &folder.join("trip.xmp")) {
            return;
        }
        rename_files_on_disk(&[text(&folder.join("IMG.CR2"))], "trip").unwrap();
        assert!(!outside.exists(), "the XMP was written through the link");
        assert_eq!(read(&folder.join("IMG.xmp")), "xmp");
    }

    #[test]
    fn a_linked_xmp_is_not_copied_on_rename_nor_read() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("photos");
        let secret = dir.path().join("secret.txt");
        fs::write(&secret, "private").unwrap();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.JPG"), "jpeg");
        if !plant(&secret, &folder.join("IMG.xmp")) {
            return;
        }
        assert_eq!(
            crate::file_management::resolve_xmp_path(&folder.join("IMG.CR2")),
            None
        );
        rename_files_on_disk(&[text(&folder.join("IMG.CR2"))], "trip").unwrap();
        assert!(
            !folder.join("trip.xmp").exists(),
            "the link target was copied"
        );
    }

    #[test]
    fn a_renamed_photo_takes_its_look_files_and_leaves_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.cam1.x.lut.png",
            "IMG.CR2.jpg",
            "IMG.CR2.jpg.cam1.x.lut.png",
            "OTHER.CR2.cam1.x.lut.png",
        ] {
            write(&folder.join(name), name);
        }

        rename_files_on_disk(&[text(&folder.join("IMG.CR2"))], "trip").unwrap();

        assert_eq!(
            names_in(folder),
            [
                "IMG.CR2.jpg",
                "IMG.CR2.jpg.cam1.x.lut.png",
                "OTHER.CR2.cam1.x.lut.png",
                "trip.CR2",
                "trip.CR2.cam1.x.lut.png",
            ]
        );
        assert_eq!(
            read(&folder.join("trip.CR2.cam1.x.lut.png")),
            "IMG.CR2.cam1.x.lut.png"
        );
    }

    /// A photo open in another program keeps its name, so its look file must
    /// too.
    #[cfg(windows)]
    #[test]
    fn a_photo_that_cannot_be_renamed_keeps_its_look_files() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.CR2.cam1.x.lut.png"), "look");

        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(folder.join("IMG.CR2"))
            .unwrap();
        rename_files_on_disk(&[text(&folder.join("IMG.CR2"))], "trip").unwrap();
        drop(held);

        assert_eq!(names_in(folder), ["IMG.CR2", "IMG.CR2.cam1.x.lut.png"]);
    }

    #[test]
    fn a_deleted_photo_takes_its_look_files_and_a_virtual_copy_leaves_them() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.a1b2c3.agdata",
            "IMG.CR2.cam1.x.lut.png",
            "IMG.CR2.jpg.cam1.x.lut.png",
        ] {
            write(&folder.join(name), name);
        }
        let photo = text(&folder.join("IMG.CR2"));

        assert_eq!(
            files_to_delete_from_disk(&[format!("{photo}?vc=a1b2c3")]),
            [folder.join("IMG.CR2.a1b2c3.agdata")]
        );
        assert_eq!(
            files_to_delete_from_disk(&[photo]),
            [
                folder.join("IMG.CR2"),
                folder.join("IMG.CR2.a1b2c3.agdata"),
                folder.join("IMG.CR2.cam1.x.lut.png"),
            ]
        );
    }

    #[test]
    fn delete_with_associated_takes_the_look_files_of_every_photo_of_that_name() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.cam1.x.lut.png",
            "IMG.jpg",
            "IMG.jpg.cam-2.look-2.lut.png",
            "IMG.CR2.jpg",
            "IMG.CR2.jpg.cam1.x.lut.png",
            "OTHER.CR2.cam1.x.lut.png",
            "IMG.lut.png",
            "IMG.cam1.x.lut.png",
        ] {
            write(&folder.join(name), name);
        }

        let trashed = files_to_delete_with_associated(&[text(&folder.join("IMG.CR2"))]);

        let mut expected = vec![
            folder.join("IMG.CR2"),
            folder.join("IMG.CR2.cam1.x.lut.png"),
            folder.join("IMG.jpg"),
            folder.join("IMG.jpg.cam-2.look-2.lut.png"),
        ];
        expected.sort();
        assert_eq!(trashed, expected);
    }

    #[test]
    fn delete_with_associated_leaves_a_look_file_of_a_shorter_named_photo() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2.jpg",
            "IMG.CR2.jpg.cam1.x.lut.png",
            "IMG.CR2.cam1.x.lut.png",
        ] {
            write(&folder.join(name), name);
        }

        let trashed = files_to_delete_with_associated(&[text(&folder.join("IMG.CR2.jpg"))]);

        assert_eq!(
            trashed,
            [
                folder.join("IMG.CR2.jpg"),
                folder.join("IMG.CR2.jpg.cam1.x.lut.png")
            ]
        );
    }

    #[test]
    fn a_photo_named_like_another_with_more_on_the_end_keeps_its_edits() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.agdata",
            "IMG.CR2.a1b2c3.agdata",
            "IMG.CR2.agexif",
            "IMG.xmp",
            "IMG.CR2.jpg",
            "IMG.CR2.jpg.agdata",
            "IMG.CR2.jpg.b2c3d4.agdata",
        ] {
            write(&folder.join(name), name);
        }

        let mut found = find_all_associated_files(&folder.join("IMG.CR2")).unwrap();
        found.sort();
        let mut expected: Vec<PathBuf> = [
            "IMG.CR2",
            "IMG.CR2.agdata",
            "IMG.CR2.a1b2c3.agdata",
            "IMG.CR2.agexif",
            "IMG.xmp",
        ]
        .iter()
        .map(|name| folder.join(name))
        .collect();
        expected.sort();
        assert_eq!(found, expected);
    }

    #[test]
    fn delete_with_associated_matches_names_folder_by_folder() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        for path in [
            a.join("IMG_1.CR2"),
            a.join("IMG_1.jpg"),
            a.join("IMG_1.CR2.agdata"),
            a.join("IMG_1.CR2.a1b2c3.agdata"),
            a.join("IMG_2.CR2"),
            a.join("IMG_2.CR2.agdata"),
            a.join("notes.txt"),
            b.join("IMG_1.CR2"),
            b.join("IMG_1.xmp"),
            b.join("IMG_2.CR2"),
            b.join("IMG_2.xmp"),
            b.join("IMG_2.CR2.agexif"),
        ] {
            write(&path, "x");
        }

        let trashed = files_to_delete_with_associated(&[
            text(&a.join("IMG_1.CR2")),
            format!("{}?vc=a1b2c3", text(&b.join("IMG_2.CR2"))),
        ]);

        let mut expected = vec![
            a.join("IMG_1.CR2"),
            a.join("IMG_1.jpg"),
            a.join("IMG_1.CR2.agdata"),
            a.join("IMG_1.CR2.a1b2c3.agdata"),
            b.join("IMG_2.CR2"),
            b.join("IMG_2.xmp"),
            b.join("IMG_2.CR2.agexif"),
        ];
        expected.sort();
        assert_eq!(trashed, expected);
    }

    #[test]
    fn a_destination_is_taken_once_whatever_its_case() {
        let dir = tempfile::tempdir().unwrap();
        let mut destinations = Destinations::default();
        let first = dir.path().join("a").join("IMG.CR2");
        let second = dir.path().join("b").join("img.CR2");
        let destination = dir.path().join("c").join("IMG.CR2");

        assert_eq!(destinations.claim(&first, &destination), Ok(true));
        assert_eq!(destinations.claim(&first, &destination), Ok(false));
        assert_eq!(
            destinations.claim(&second, &dir.path().join("c").join("img.cr2")),
            Err(FileOpError::SameDestination {
                first: first.clone(),
                second: second.clone(),
                destination: dir.path().join("c").join("img.cr2"),
            })
        );

        write(&dir.path().join("c").join("other.jpg"), "there");
        assert_eq!(
            destinations.claim(&first, &dir.path().join("c").join("other.jpg")),
            Err(FileOpError::DestinationExists(
                dir.path().join("c").join("other.jpg")
            ))
        );
    }

    #[test]
    fn copying_two_same_named_photos_into_one_folder_overwrites_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a").join("IMG.CR2");
        let b = dir.path().join("b").join("IMG.CR2");
        let target = dir.path().join("target");
        write(&a, "photo a");
        write(&b, "photo b");
        write(&dir.path().join("b").join("IMG.CR2.agdata"), "edits b");
        fs::create_dir_all(&target).unwrap();

        let result = copy_files_on_disk(&[text(&a), text(&b)], &text(&target));

        let error = result.unwrap_err();
        assert!(error.contains("would both be written to"), "{error}");
        assert!(names_in(&target).is_empty());
        assert_eq!(read(&a), "photo a");
        assert_eq!(read(&b), "photo b");
    }

    #[test]
    fn moving_two_same_named_photos_into_one_folder_overwrites_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a").join("IMG.CR2");
        let b = dir.path().join("b").join("IMG.CR2");
        let target = dir.path().join("target");
        write(&a, "photo a");
        write(&b, "photo b");
        fs::create_dir_all(&target).unwrap();

        let result = move_files_on_disk(&[text(&a), text(&b)], &text(&target));

        assert!(result.is_err());
        assert!(names_in(&target).is_empty());
        assert_eq!(read(&a), "photo a");
        assert_eq!(read(&b), "photo b");
    }

    #[test]
    fn two_moves_at_once_into_one_folder_overwrite_nothing() {
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            let a = dir.path().join("a").join("IMG.CR2");
            let b = dir.path().join("b").join("IMG.CR2");
            let target = dir.path().join("target");
            write(&a, "photo a");
            write(&b, "photo b");
            fs::create_dir_all(&target).unwrap();
            let start = std::sync::Barrier::new(2);

            let (first, second) = std::thread::scope(|scope| {
                let one = scope.spawn(|| {
                    start.wait();
                    move_files_on_disk(&[text(&a)], &text(&target))
                });
                let two = scope.spawn(|| {
                    start.wait();
                    move_files_on_disk(&[text(&b)], &text(&target))
                });
                (one.join().unwrap(), two.join().unwrap())
            });

            // One of them lands; the other is refused and stays where it was.
            assert_eq!(first.is_ok() as u8 + second.is_ok() as u8, 1);
            let landed = read(&target.join("IMG.CR2"));
            let kept = if first.is_ok() { &b } else { &a };
            assert_eq!(landed, if first.is_ok() { "photo a" } else { "photo b" });
            assert_eq!(
                read(kept),
                if first.is_ok() { "photo b" } else { "photo a" }
            );
        }
    }

    #[test]
    fn a_file_already_at_the_destination_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a").join("IMG.CR2");
        let target = dir.path().join("target");
        write(&photo, "new");
        write(&target.join("IMG.CR2"), "already there");

        let copied = copy_files_on_disk(&[text(&photo)], &text(&target));
        let moved = move_files_on_disk(&[text(&photo)], &text(&target));

        assert!(
            copied
                .unwrap_err()
                .contains("File already exists at destination")
        );
        assert!(
            moved
                .unwrap_err()
                .contains("File already exists at destination")
        );
        assert_eq!(read(&target.join("IMG.CR2")), "already there");
        assert_eq!(read(&photo), "new");
    }

    #[test]
    fn a_rename_that_changes_only_the_case_is_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("img_1.jpg");
        write(&photo, "jpeg");
        write(&dir.path().join("img_1.jpg.agdata"), "edits");
        write(&dir.path().join("img_1.xmp"), "xmp");

        let (paths, _) = rename_files_on_disk(&[text(&photo)], "IMG_1").unwrap();

        assert_eq!(paths, [text(&dir.path().join("IMG_1.jpg"))]);
        assert_eq!(
            names_in(dir.path()),
            ["IMG_1.jpg", "IMG_1.jpg.agdata", "IMG_1.xmp"]
        );
        assert_eq!(read(&dir.path().join("IMG_1.xmp")), "xmp");
    }

    #[test]
    fn a_case_only_rename_onto_a_file_of_that_exact_name_is_a_clash() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("img_1.jpg");
        write(&from, "jpeg");
        assert!(is_case_only_rename(&from, &dir.path().join("IMG_1.jpg")));
        assert!(!is_case_only_rename(&from, &from));
        assert!(!is_case_only_rename(&from, &dir.path().join("img_2.jpg")));
        // Only a disk that tells the two apart can hold both.
        let exact = dir.path().join("IMG_1.jpg");
        if fs::write(&exact, "other").is_ok() && names_in(dir.path()).len() == 2 {
            assert!(!is_case_only_rename(&from, &exact));
        }
    }

    // RapidRAW ad1dc9b9: src-tauri/src/library/file_ops.rs (what a partial move moved)
    #[test]
    fn a_move_that_stops_halfway_names_the_photos_it_moved() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        let (a, b) = (folder.join("a.CR2"), folder.join("b.CR2"));
        write(&a, "photo a");
        write(&b, "photo b");
        fs::create_dir_all(&target).unwrap();

        let plan =
            crate::file_management::plan_move(&[text(&a), text(&b)], &text(&target)).unwrap();
        // Gone between the plan and the move: the move stops there.
        fs::remove_file(&b).unwrap();
        let (renames, result) = plan.carry_out();

        assert!(result.is_err());
        assert_eq!(read(&target.join("a.CR2")), "photo a");
        assert_eq!(
            renames,
            HashMap::from([(text(&a), text(&target.join("a.CR2")))])
        );
    }

    #[test]
    fn a_raw_and_its_jpeg_sharing_one_xmp_move_together() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.jpg"), "jpeg");
        write(&folder.join("IMG.xmp"), "xmp");
        write(&folder.join("IMG.CR2.agdata"), "edits");
        fs::create_dir_all(&target).unwrap();

        let renames = move_files_on_disk(
            &[text(&folder.join("IMG.CR2")), text(&folder.join("IMG.jpg"))],
            &text(&target),
        )
        .unwrap();

        assert_eq!(
            names_in(&target),
            ["IMG.CR2", "IMG.CR2.agdata", "IMG.jpg", "IMG.xmp"]
        );
        assert_eq!(read(&target.join("IMG.xmp")), "xmp");
        assert!(names_in(&folder).is_empty());
        assert_eq!(
            renames.get(&text(&folder.join("IMG.CR2"))),
            Some(&text(&target.join("IMG.CR2")))
        );
    }

    #[test]
    fn a_photo_duplicated_in_its_folder_gets_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.CR2.agdata"), "edits");
        write(&folder.join("IMG.xmp"), "xmp");
        // A leftover sidecar of a deleted first copy: its name is taken.
        write(&folder.join("IMG_copy_1.CR2.agdata"), "leftover");

        copy_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(folder)).unwrap();

        assert_eq!(read(&folder.join("IMG_copy_2.CR2")), "raw");
        assert_eq!(read(&folder.join("IMG_copy_2.CR2.agdata")), "edits");
        assert_eq!(read(&folder.join("IMG_copy_2.xmp")), "xmp");
        assert_eq!(read(&folder.join("IMG.xmp")), "xmp");
        assert_eq!(read(&folder.join("IMG_copy_1.CR2.agdata")), "leftover");
        assert!(!folder.join("IMG_copy_1.CR2").exists());
    }

    #[test]
    fn the_selection_after_a_rename_has_one_path_per_input() {
        let renames = HashMap::from([("/p/a.CR2".to_string(), "/p/trip_1.CR2".to_string())]);
        let inputs = [
            "/p/a.CR2".to_string(),
            "/p/a.CR2?vc=a1b2c3".to_string(),
            "/p/b.CR2".to_string(),
        ];
        assert_eq!(
            paths_after_rename(&inputs, &renames),
            ["/p/trip_1.CR2", "/p/trip_1.CR2?vc=a1b2c3", "/p/b.CR2"]
        );
    }

    #[test]
    fn a_rename_moves_only_the_photos_own_edits_and_counts_each_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.agdata",
            "IMG.CR2.a1b2c3.agdata",
            "IMG.CR2.agexif",
            "IMG.CR2.jpg",
            "IMG.CR2.jpg.agdata",
            "OTHER.CR2",
        ] {
            write(&folder.join(name), name);
        }
        let photo = text(&folder.join("IMG.CR2"));
        let inputs = [
            photo.clone(),
            format!("{photo}?vc=a1b2c3"),
            text(&folder.join("OTHER.CR2")),
        ];

        let (new_paths, _) = rename_files_on_disk(&inputs, "trip_{sequence}").unwrap();

        assert_eq!(
            new_paths,
            [
                text(&folder.join("trip_1.CR2")),
                format!("{}?vc=a1b2c3", text(&folder.join("trip_1.CR2"))),
                text(&folder.join("trip_2.CR2")),
            ]
        );
        assert_eq!(
            names_in(folder),
            [
                "IMG.CR2.jpg",
                "IMG.CR2.jpg.agdata",
                "trip_1.CR2",
                "trip_1.CR2.a1b2c3.agdata",
                "trip_1.CR2.agdata",
                "trip_1.CR2.agexif",
                "trip_2.CR2",
            ]
        );
        assert_eq!(read(&folder.join("trip_1.CR2.agdata")), "IMG.CR2.agdata");
        assert_eq!(
            read(&folder.join("IMG.CR2.jpg.agdata")),
            "IMG.CR2.jpg.agdata"
        );
    }

    /// A photo open in another program cannot be renamed on Windows. Its edits
    /// must keep its name too, or the photo shows unedited.
    #[cfg(windows)]
    #[test]
    fn a_photo_that_cannot_be_renamed_keeps_its_edits() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.CR2.agdata"), "edits");
        let photo = text(&folder.join("IMG.CR2"));

        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(folder.join("IMG.CR2"))
            .unwrap();
        let (new_paths, _) = rename_files_on_disk(std::slice::from_ref(&photo), "trip").unwrap();
        drop(held);

        assert_eq!(new_paths, [photo]);
        assert_eq!(names_in(folder), ["IMG.CR2", "IMG.CR2.agdata"]);
    }

    /// A RAW and its JPEG share `IMG.xmp`: deleting one leaves it to the other.
    #[test]
    fn deleting_the_raw_of_a_pair_leaves_the_jpeg_its_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        for name in [
            "IMG.CR2",
            "IMG.CR2.agdata",
            "IMG.CR2.agexif",
            "IMG.jpg",
            "IMG.xmp",
            "OTHER.CR2",
            "OTHER.xmp",
        ] {
            write(&folder.join(name), name);
        }
        let files =
            |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|n| folder.join(n)).collect() };

        assert_eq!(
            files_to_delete_from_disk(&[text(&folder.join("IMG.CR2"))]),
            files(&["IMG.CR2", "IMG.CR2.agdata", "IMG.CR2.agexif"])
        );
        assert_eq!(
            files_to_delete_from_disk(&[
                text(&folder.join("IMG.CR2")),
                text(&folder.join("IMG.jpg"))
            ]),
            files(&[
                "IMG.CR2",
                "IMG.CR2.agdata",
                "IMG.CR2.agexif",
                "IMG.jpg",
                "IMG.xmp"
            ])
        );
        assert_eq!(
            files_to_delete_from_disk(&[text(&folder.join("OTHER.CR2"))]),
            files(&["OTHER.CR2", "OTHER.xmp"])
        );
    }

    #[test]
    fn moving_the_raw_of_a_pair_copies_the_xmp_it_shares() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        let target = dir.path().join("target");
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.jpg"), "jpeg");
        write(&folder.join("IMG.xmp"), "xmp");
        fs::create_dir_all(&target).unwrap();

        move_files_on_disk(&[text(&folder.join("IMG.CR2"))], &text(&target)).unwrap();

        assert_eq!(names_in(&target), ["IMG.CR2", "IMG.xmp"]);
        assert_eq!(names_in(&folder), ["IMG.jpg", "IMG.xmp"]);
        assert_eq!(read(&target.join("IMG.xmp")), "xmp");
    }

    #[test]
    fn a_renamed_photo_takes_its_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.xmp"), "xmp");

        rename_files_on_disk(&[text(&folder.join("IMG.CR2"))], "trip").unwrap();

        assert_eq!(names_in(folder), ["trip.CR2", "trip.xmp"]);
        assert_eq!(read(&folder.join("trip.xmp")), "xmp");
    }

    #[test]
    fn renaming_the_raw_of_a_pair_copies_the_xmp_and_leaves_it_to_the_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.jpg"), "jpeg");
        write(&folder.join("IMG.xmp"), "xmp");

        rename_files_on_disk(&[text(&folder.join("IMG.CR2"))], "trip").unwrap();

        assert_eq!(
            names_in(folder),
            ["IMG.jpg", "IMG.xmp", "trip.CR2", "trip.xmp"]
        );
        assert_eq!(read(&folder.join("trip.xmp")), "xmp");
    }

    #[test]
    fn a_pair_renamed_apart_gives_each_photo_the_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        write(&folder.join("IMG.CR2"), "raw");
        write(&folder.join("IMG.jpg"), "jpeg");
        write(&folder.join("IMG.xmp"), "xmp");

        rename_files_on_disk(
            &[text(&folder.join("IMG.CR2")), text(&folder.join("IMG.jpg"))],
            "trip_{sequence}",
        )
        .unwrap();

        assert_eq!(
            names_in(folder),
            ["trip_1.CR2", "trip_1.xmp", "trip_2.jpg", "trip_2.xmp"]
        );
        assert_eq!(read(&folder.join("trip_2.xmp")), "xmp");
    }

    #[test]
    fn the_last_new_name_takes_the_xmp_unless_the_old_one_is_still_used() {
        let (a, b) = (PathBuf::from("a.xmp"), PathBuf::from("b.xmp"));
        assert_eq!(
            xmp_after_rename(&[a.clone(), a.clone(), b.clone()], false),
            [(a.clone(), Carry::Copy), (b.clone(), Carry::Move)]
        );
        assert_eq!(
            xmp_after_rename(&[a.clone(), b.clone()], true),
            [(a, Carry::Copy), (b, Carry::Copy)]
        );
        assert!(xmp_after_rename(&[], false).is_empty());
    }

    #[test]
    fn xmp_text_escapes_and_reads_back() {
        assert_eq!(xmp_text("R&D <b> \"q\""), "R&amp;D &lt;b&gt; &quot;q&quot;");
        assert_eq!(xmp_text_read("R&amp;D &lt;b&gt;"), "R&D <b>");
        assert_eq!(xmp_text_read("R&D"), "R&D");
        assert_eq!(xmp_text_read("$1 fee"), "$1 fee");
    }

    #[test]
    fn tags_with_xml_characters_and_dollars_survive_the_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.jpg");
        write(&photo, "jpeg");
        let with_tags = |tags: &[&str]| ImageMetadata {
            tags: Some(tags.iter().map(|tag| tag.to_string()).collect()),
            ..ImageMetadata::default()
        };

        // The first write creates the subject list and the label; the second
        // replaces them, which is where a `$1` used to be expanded.
        let own = sidecar_for(&photo, None);
        sync_metadata_to_xmp(&photo, &own, &with_tags(&["old", "color:red"]), true);
        sync_metadata_to_xmp(
            &photo,
            &own,
            &with_tags(&["R&D", "$1 fee", "<b>", "color:r&d"]),
            true,
        );

        let xmp = read(&dir.path().join("IMG.xmp"));
        assert!(xmp.contains("<rdf:li>R&amp;D</rdf:li>"), "{xmp}");
        assert!(xmp.contains("<rdf:li>$1 fee</rdf:li>"), "{xmp}");
        assert!(xmp.contains("<rdf:li>&lt;b&gt;</rdf:li>"), "{xmp}");
        assert!(xmp.contains("<xmp:Label>R&amp;d</xmp:Label>"), "{xmp}");
        assert!(!xmp.contains("old"), "{xmp}");

        let mut read_back = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(&photo, &own, &mut read_back, false));
        let tags = read_back.tags.unwrap();
        for tag in ["R&D", "$1 fee", "<b>", "color:r&d"] {
            assert!(tags.iter().any(|t| t == tag), "{tag} missing from {tags:?}");
        }
    }

    // RapidRAW 5720d633: src-tauri/src/file_management.rs (XMP sync for the primary sidecar only)
    #[test]
    fn a_virtual_copy_keeps_its_rating_label_and_tags_out_of_the_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        write(&photo, "raw");
        let xmp = dir.path().join("IMG.xmp");
        let rated = |rating: u8, tags: &[&str]| ImageMetadata {
            rating,
            tags: Some(tags.iter().map(|tag| tag.to_string()).collect()),
            ..ImageMetadata::default()
        };
        sync_metadata_to_xmp(
            &photo,
            &sidecar_for(&photo, None),
            &rated(2, &["own"]),
            true,
        );
        let before = read(&xmp);

        // Rating or tagging the copy leaves the photo's XMP as it was.
        let copy = sidecar_for(&photo, Some("a1b2c3"));
        sync_metadata_to_xmp(&photo, &copy, &rated(5, &["copy", "color:red"]), true);
        assert_eq!(read(&xmp), before);

        // Listing the folder gives the copy nothing of the photo's XMP.
        let mut copy_meta = ImageMetadata::default();
        assert!(!sync_metadata_from_xmp(&photo, &copy, &mut copy_meta, true));
        assert_eq!((copy_meta.rating, copy_meta.tags), (0, None));

        // The photo itself still reads it back.
        let mut own_meta = ImageMetadata::default();
        assert!(sync_metadata_from_xmp(
            &photo,
            &sidecar_for(&photo, None),
            &mut own_meta,
            false
        ));
        assert_eq!(own_meta.rating, 2);
    }

    /// A sidecar with one key this version cannot read (here, snapshots in an
    /// old shape) still has its edit: the thumbnail key must come from that
    /// edit (what the peek gives it), as the editor reads it, not from "no edit".
    #[test]
    fn a_thumbnail_key_reads_the_edit_of_a_sidecar_with_one_bad_key() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        let sidecar = dir.path().join("IMG.CR2.agdata");
        fs::write(&photo, "raw").unwrap();

        fs::write(
            &sidecar,
            r#"{ "version": 1, "rating": 4, "adjustments": { "exposure": 0.7 },
                "agSnapshots": { "not": "a list" } }"#,
        )
        .unwrap();
        let with_bad_key = crate::exif_processing::peek_sidecar(&sidecar).map(|m| m.adjustments);

        fs::write(
            &sidecar,
            r#"{ "version": 1, "rating": 4, "adjustments": { "exposure": 0.7 } }"#,
        )
        .unwrap();
        let clean = crate::exif_processing::peek_sidecar(&sidecar).map(|m| m.adjustments);

        assert!(clean.is_some());
        assert_eq!(with_bad_key, clean);
    }

    /// Working out a thumbnail's key only looks: no rescue copy, no rewrite of
    /// a sidecar with oversized EXIF values, whatever the sidecar holds.
    #[test]
    fn a_thumbnail_key_writes_nothing_beside_the_photo() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        let sidecar = dir.path().join("IMG.CR2.agdata");
        fs::write(&photo, "raw").unwrap();
        let long = "x".repeat(600);
        for text in [
            r#"{ "version": 1, "adjustments": {}, "agSnapshots": { "not": "a list" } }"#
                .to_string(),
            format!(r#"{{ "version": 1, "adjustments": {{}}, "exif": {{ "Note": "{long}" }} }}"#),
        ] {
            fs::write(&sidecar, &text).unwrap();
            crate::exif_processing::peek_sidecar(&sidecar);
            assert_eq!(fs::read_to_string(&sidecar).unwrap(), text);
            assert_eq!(names_in(dir.path()), ["IMG.CR2", "IMG.CR2.agdata"]);
        }
    }
}

// RapidRAW ea319a90: src-tauri/src/output_files.rs (tests), names moved to ours.
#[cfg(test)]
mod unique_output_tests {
    use super::*;
    use std::io::Write;
    use std::sync::{Arc, Barrier};

    fn write_bytes(dir: &Path, stem: &str, extension: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        write_unique_output(dir, stem, extension, |file| file.write_all(bytes))
    }

    #[test]
    fn writes_complete_contents_without_overwriting_existing_results() {
        let dir = tempfile::tempdir().unwrap();
        let original = write_bytes(dir.path(), "IMG_Hdr", "tiff", b"first").unwrap();
        let second = write_bytes(dir.path(), "IMG_Hdr", "tiff", b"second").unwrap();
        assert_eq!(original.file_name().unwrap(), "IMG_Hdr.tiff");
        assert_eq!(second.file_name().unwrap(), "IMG_Hdr_1.tiff");
        assert_eq!(fs::read(original).unwrap(), b"first");
        assert_eq!(fs::read(second).unwrap(), b"second");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn skips_orphaned_edits_virtual_copy_edits_and_exif_cache() {
        let dir = tempfile::tempdir().unwrap();
        let sidecars = [
            "IMG_Pano.tiff.agdata",
            "IMG_Pano_1.tiff.a1b2c3.agdata",
            "IMG_Pano_2.tiff.agexif",
        ];
        for name in sidecars {
            fs::write(dir.path().join(name), b"old metadata").unwrap();
        }
        let output = write_bytes(dir.path(), "IMG_Pano", "tiff", b"new image").unwrap();
        assert_eq!(output.file_name().unwrap(), "IMG_Pano_3.tiff");
        for name in sidecars {
            assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"old metadata");
        }
    }

    #[test]
    fn reserves_names_whose_sidecars_differ_only_in_case() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("img_hdr.TIFF.AGDATA"), b"edits").unwrap();
        fs::write(
            dir.path().join("img_hdr_1.TIFF.A1B2C3.agdata"),
            b"copy edits",
        )
        .unwrap();
        let output = write_bytes(dir.path(), "IMG_Hdr", "tiff", b"image").unwrap();
        assert_eq!(output.file_name().unwrap(), "IMG_Hdr_2.tiff");
    }

    #[test]
    fn another_images_sidecar_does_not_reserve_the_name() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("IMG_Stacked.tiff.jpg.agdata"), b"edits").unwrap();
        let output = write_bytes(dir.path(), "IMG_Stacked", "tiff", b"new image").unwrap();
        assert_eq!(output.file_name().unwrap(), "IMG_Stacked.tiff");
    }

    #[test]
    fn concurrent_saves_keep_every_result() {
        let dir = tempfile::tempdir().unwrap();
        let barrier = Arc::new(Barrier::new(8));
        let threads: Vec<_> = (0_u8..8)
            .map(|id| {
                let path = dir.path().to_owned();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    let output = write_bytes(&path, "IMG_Collage", "png", &[id]).unwrap();
                    (output, id)
                })
            })
            .collect();
        let outputs: Vec<_> = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect();
        let distinct: HashSet<_> = outputs.iter().map(|(path, _)| path).collect();
        assert_eq!(distinct.len(), 8);
        for (path, id) in outputs {
            assert_eq!(fs::read(path).unwrap(), [id]);
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 8);
    }

    #[test]
    fn keeps_unicode_names() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("résultats_写真");
        fs::create_dir(&parent).unwrap();
        fs::write(parent.join("星空_Hdr.tiff.agdata"), b"edits").unwrap();
        let output = write_bytes(&parent, "星空_Hdr", "tiff", b"image").unwrap();
        assert_eq!(output, parent.join("星空_Hdr_1.tiff"));
    }

    #[test]
    fn a_failed_save_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(write_bytes(dir.path(), "missing/IMG", "png", b"image").is_err());
        let failed_write = write_unique_output(dir.path(), "IMG", "png", |file| {
            file.write_all(b"half")?;
            Err(io::Error::other("encoder failed"))
        });
        assert!(failed_write.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// macOS SMB and NFS shares and some exFAT drives refuse the full flush as
    /// unsupported: an HDR, panorama or stack is saved there anyway.
    #[cfg(unix)]
    #[test]
    fn a_disk_that_refuses_the_flush_still_gets_the_generated_file() {
        for code in [libc::ENOTSUP, libc::EOPNOTSUPP] {
            let dir = tempfile::tempdir().unwrap();
            let output = write_unique_output_with(
                dir.path(),
                "IMG_Hdr",
                "tiff",
                |file| file.write_all(b"image"),
                |_| Err(io::Error::from_raw_os_error(code)),
            )
            .unwrap();
            assert_eq!(output, dir.path().join("IMG_Hdr.tiff"));
            assert_eq!(fs::read(&output).unwrap(), b"image");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    /// Only "not supported" is let through: any other flush error fails the
    /// save and leaves nothing behind.
    #[test]
    fn another_flush_error_still_fails_the_generated_file() {
        let dir = tempfile::tempdir().unwrap();
        let failed = write_unique_output_with(
            dir.path(),
            "IMG_Hdr",
            "tiff",
            |file| file.write_all(b"image"),
            |_| Err(io::Error::other("the disk failed")),
        );
        assert!(failed.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_drive_without_exclusive_rename_is_told_apart_from_a_taken_name() {
        let unsupported = |kind| is_exclusive_rename_unsupported(&io::Error::from(kind));
        assert!(unsupported(io::ErrorKind::Unsupported));
        assert!(unsupported(io::ErrorKind::PermissionDenied));
        assert!(!unsupported(io::ErrorKind::AlreadyExists));
        assert!(!unsupported(io::ErrorKind::NotFound));
        #[cfg(unix)]
        {
            // macOS answers os error 45 (ENOTSUP) on exFAT and network shares.
            let code = |code| is_exclusive_rename_unsupported(&io::Error::from_raw_os_error(code));
            assert!(code(libc::ENOTSUP));
            assert!(code(libc::EOPNOTSUPP));
            assert!(!code(libc::EEXIST));
        }
    }

    #[test]
    fn the_placeholder_route_saves_into_a_free_name_and_gives_the_file_back_on_a_taken_one() {
        let dir = tempfile::tempdir().unwrap();
        let temporary = |bytes: &[u8]| {
            let mut file = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            file.write_all(bytes).unwrap();
            file
        };

        let free = dir.path().join("IMG_Pano.tiff");
        assert!(
            persist_through_placeholder(temporary(b"pano"), &free)
                .unwrap()
                .is_none()
        );
        assert_eq!(fs::read(&free).unwrap(), b"pano");

        let returned = persist_through_placeholder(temporary(b"second"), &free)
            .unwrap()
            .expect("a taken name gives the file back");
        assert_eq!(fs::read(&free).unwrap(), b"pano");
        assert_eq!(fs::read(returned.path()).unwrap(), b"second");
        drop(returned);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn output_permissions_follow_normal_file_creation_and_umask() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let control = dir.path().join("control");
        fs::write(&control, b"control").unwrap();
        let output = write_bytes(dir.path(), "IMG_Hdr", "tiff", b"image").unwrap();
        assert_eq!(
            output.metadata().unwrap().permissions().mode() & 0o777,
            control.metadata().unwrap().permissions().mode() & 0o777,
        );
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_or_replace_a_dangling_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("missing-target");
        let link = dir.path().join("IMG_Hdr.tiff");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let output = write_bytes(dir.path(), "IMG_Hdr", "tiff", b"image").unwrap();
        assert_eq!(output.file_name().unwrap(), "IMG_Hdr_1.tiff");
        assert_eq!(fs::read_link(link).unwrap(), target);
        assert!(!target.exists());
    }
}
