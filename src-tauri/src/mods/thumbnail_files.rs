//! The files a cached thumbnail is kept in, and what made it. Ours.
//!
//! A RAW nobody has edited shows the JPEG its camera put in it; every other
//! thumbnail is rendered by us. Only the second kind looks different when our
//! rendering changes, so the file name says which kind it is and
//! `cache_version` drops the rendered ones alone. Before, one new rendering
//! step redrew every thumbnail of the library, the camera's own included, to
//! the same picture as before.
//!
//! The name starts with the photo, not its path, so a photo moved to another
//! folder keeps its thumbnail, and one that is deleted can be found by it
//! (`thumbnail_upkeep`).

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Where a thumbnail's picture came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The JPEG the camera put in the RAW: no code of ours changes it.
    Camera,
    /// Our render of the photo.
    Rendered,
}

const SMALL: &str = "_small.jpg";
const MEDIUM: &str = "_medium.jpg";
const CAMERA: &str = "_camera";

/// The two sizes of one cached thumbnail.
#[derive(Debug, PartialEq, Eq)]
pub struct ThumbnailFiles {
    pub small: PathBuf,
    pub medium: PathBuf,
}

impl ThumbnailFiles {
    pub fn new(folder: &Path, key: &str, source: Source) -> Self {
        let mark = match source {
            Source::Camera => CAMERA,
            Source::Rendered => "",
        };
        Self {
            small: folder.join(format!("{key}{mark}{SMALL}")),
            medium: folder.join(format!("{key}{mark}{MEDIUM}")),
        }
    }

    pub fn exist(&self) -> bool {
        self.small.exists() && self.medium.exists()
    }

    /// Its files' time is when it was last used, which `thumbnail_upkeep`
    /// goes by. Written at most once a day.
    fn mark_used(&self) {
        let used = std::fs::metadata(&self.small).and_then(|file| file.modified());
        if used.is_ok_and(|used| used.elapsed().is_ok_and(|ago| ago < USED_EVERY)) {
            return;
        }
        for path in [&self.small, &self.medium] {
            let marked = std::fs::File::options()
                .write(true)
                .open(path)
                .and_then(|file| file.set_modified(SystemTime::now()));
            if let Err(e) = marked {
                log::debug!("{} could not be marked as used: {e}", path.display());
            }
        }
    }

    /// Best effort: a file that stays is only an older picture of the photo.
    pub fn remove(&self) {
        let _ = std::fs::remove_file(&self.small);
        let _ = std::fs::remove_file(&self.medium);
    }
}

/// Whether `name` is a thumbnail we rendered, which a change to our rendering
/// makes stale. A camera's own is not, nor is any other file.
pub fn is_rendered_thumbnail(name: &str) -> bool {
    key_of(name).is_some_and(|key| !key.ends_with(CAMERA))
}

/// How long a thumbnail's time may lag behind its last use.
const USED_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Hex digits of a photo's id and of a state's: 128 bits.
const ID_LEN: usize = 32;

fn hex_id(hasher: &blake3::Hasher) -> String {
    hasher.finalize().to_hex()[..ID_LEN].to_string()
}

/// Which photo a thumbnail is of, whatever folder it is in: its file name,
/// size and modification time, which moving it keeps. No file is read, so a
/// photo that is only in the cloud is not downloaded. In seconds, as some
/// disks and shares keep no finer time.
pub fn photo_id(file_name: &str, file: &Metadata) -> Option<String> {
    let modified = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(file_name.as_bytes());
    hasher.update(&[0]);
    hasher.update(&file.len().to_le_bytes());
    hasher.update(&modified.as_secs().to_le_bytes());
    Some(hex_id(&hasher))
}

/// What a thumbnail shows of its photo, as an id: the parts that change it.
pub fn state_id(parts: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    hex_id(&hasher)
}

/// The key in a cached thumbnail's file name: the name without its size. None
/// for any other file.
pub fn key_of(name: &str) -> Option<&str> {
    [SMALL, MEDIUM]
        .iter()
        .find_map(|size| name.strip_suffix(size))
}

/// The photo id a key starts with; its virtual copies share it. None for the
/// keys of 26.53.1 and before.
pub fn photo_of(key: &str) -> Option<&str> {
    let id = key.get(..ID_LEN)?;
    key[ID_LEN..].starts_with(['-', '.']).then_some(id)
}

/// The photo and virtual copy a key starts with, up to its state.
pub fn owner_of(key: &str) -> Option<&str> {
    photo_of(key)?;
    key.split_once('-').map(|(owner, _)| owner)
}

/// The cache keys of one photo's thumbnail: `<photo id>[.<copy id>]-<state id>`.
#[derive(Debug, PartialEq, Eq)]
pub struct ThumbnailKeys {
    /// For the camera's JPEG: it does not hold the edit rule, which changes
    /// only what we render.
    pub camera: String,
    pub rendered: String,
    /// The keys 26.53.1 and before gave this photo at this path, so their
    /// thumbnails are taken over instead of made again.
    pub earlier: EarlierKeys,
}

#[derive(Debug, PartialEq, Eq)]
pub struct EarlierKeys {
    pub camera: String,
    pub rendered: String,
}

impl ThumbnailKeys {
    pub fn new(
        photo: &str,
        copy: Option<&str>,
        camera_state: &str,
        rendered_state: &str,
        earlier: EarlierKeys,
    ) -> Self {
        let owner = match copy {
            Some(copy) => format!("{photo}.{copy}"),
            None => photo.to_string(),
        };
        Self {
            camera: format!("{owner}-{camera_state}"),
            rendered: format!("{owner}-{rendered_state}"),
            earlier,
        }
    }

    pub fn files(&self, folder: &Path, source: Source) -> ThumbnailFiles {
        let key = match source {
            Source::Camera => &self.camera,
            Source::Rendered => &self.rendered,
        };
        ThumbnailFiles::new(folder, key, source)
    }

    /// The thumbnail kept for this photo, if there is one, noted as used. A
    /// rendered one first: storing either kind removes the other
    /// (`Self::other_files`).
    pub fn find_and_mark_used(&self, folder: &Path) -> Option<ThumbnailFiles> {
        let sources = [Source::Rendered, Source::Camera];
        let found = sources
            .into_iter()
            .map(|source| self.files(folder, source))
            .find(ThumbnailFiles::exist)
            .or_else(|| {
                sources
                    .into_iter()
                    .find_map(|source| self.take_over_earlier(folder, source))
            })?;
        found.mark_used();
        Some(found)
    }

    fn take_over_earlier(&self, folder: &Path, source: Source) -> Option<ThumbnailFiles> {
        let key = match source {
            Source::Camera => &self.earlier.camera,
            Source::Rendered => &self.earlier.rendered,
        };
        let earlier = ThumbnailFiles::new(folder, key, source);
        if !earlier.exist() {
            return None;
        }
        let files = self.files(folder, source);
        std::fs::rename(&earlier.small, &files.small).ok()?;
        std::fs::rename(&earlier.medium, &files.medium).ok()?;
        Some(files)
    }

    /// The files of the kind that is not `source`.
    pub fn other_files(&self, folder: &Path, source: Source) -> ThumbnailFiles {
        self.files(
            folder,
            match source {
                Source::Camera => Source::Rendered,
                Source::Rendered => Source::Camera,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn keys() -> ThumbnailKeys {
        ThumbnailKeys::new(
            &"a".repeat(ID_LEN),
            None,
            "camera",
            "rendered",
            EarlierKeys {
                camera: "old-camera".into(),
                rendered: "old-rendered".into(),
            },
        )
    }

    fn write(files: &ThumbnailFiles) {
        fs::write(&files.small, b"small").expect("small");
        fs::write(&files.medium, b"medium").expect("medium");
    }

    fn set_age(path: &Path, age: Duration) {
        let file = fs::File::options().write(true).open(path).expect("open");
        file.set_modified(SystemTime::now() - age).expect("time");
    }

    fn age(path: &Path) -> Duration {
        let used = fs::metadata(path).and_then(|f| f.modified()).expect("time");
        used.elapsed().unwrap_or_default()
    }

    #[test]
    fn only_our_renders_are_told_as_rendered() {
        let name = |source| {
            let files = ThumbnailFiles::new(Path::new(""), "abc", source);
            [files.small, files.medium].map(|f| f.to_string_lossy().into_owned())
        };
        assert!(
            name(Source::Rendered)
                .iter()
                .all(|n| is_rendered_thumbnail(n))
        );
        assert!(
            !name(Source::Camera)
                .iter()
                .any(|n| is_rendered_thumbnail(n))
        );
        assert!(!is_rendered_thumbnail("photo.jpg"));
    }

    /// Moving a photo keeps its id; another name, size or second is another.
    #[test]
    fn a_photo_id_is_not_tied_to_a_folder() {
        let dir = tempfile::tempdir().expect("folder");
        let photo = dir.path().join("IMG.CR3");
        fs::write(&photo, b"photo").expect("photo");
        set_age(&photo, Duration::from_secs(5000));
        let id = |path: &Path, name: &str| photo_id(name, &fs::metadata(path).expect("file"));
        let before = id(&photo, "IMG.CR3");

        fs::create_dir(dir.path().join("filed")).expect("folder");
        let moved = dir.path().join("filed").join("IMG.CR3");
        fs::rename(&photo, &moved).expect("move");
        assert_eq!(id(&moved, "IMG.CR3"), before);

        assert_ne!(id(&moved, "IMG_2.CR3"), before);
        set_age(&moved, Duration::from_secs(4000));
        assert_ne!(id(&moved, "IMG.CR3"), before);
        fs::write(&moved, b"longer photo").expect("photo");
        set_age(&moved, Duration::from_secs(5000));
        assert_ne!(id(&moved, "IMG.CR3"), before);
    }

    #[test]
    fn a_thumbnail_is_found_whichever_made_it() {
        let dir = tempfile::tempdir().expect("folder");
        assert_eq!(keys().find_and_mark_used(dir.path()), None);
        let camera = keys().files(dir.path(), Source::Camera);
        write(&camera);
        assert_eq!(keys().find_and_mark_used(dir.path()), Some(camera));
        let rendered = keys().files(dir.path(), Source::Rendered);
        write(&rendered);
        assert_eq!(keys().find_and_mark_used(dir.path()), Some(rendered));
    }

    #[test]
    fn half_a_thumbnail_is_none() {
        let dir = tempfile::tempdir().expect("folder");
        let files = keys().files(dir.path(), Source::Camera);
        fs::write(&files.small, b"x").expect("small");
        assert_eq!(keys().find_and_mark_used(dir.path()), None);
    }

    /// A thumbnail kept by 26.53.1 is renamed, not made again.
    #[test]
    fn an_earlier_thumbnail_is_taken_over() {
        for (key, source) in [
            ("old-camera", Source::Camera),
            ("old-rendered", Source::Rendered),
        ] {
            let dir = tempfile::tempdir().expect("folder");
            let earlier = ThumbnailFiles::new(dir.path(), key, source);
            write(&earlier);
            let found = keys().find_and_mark_used(dir.path()).expect("found");
            assert_eq!(found, keys().files(dir.path(), source));
            assert_eq!(fs::read(&found.small).expect("small"), b"small");
            assert_eq!(fs::read(&found.medium).expect("medium"), b"medium");
            assert!(!earlier.small.exists() && !earlier.medium.exists());
        }
    }

    #[test]
    fn use_is_noted_once_a_day() {
        let dir = tempfile::tempdir().expect("folder");
        let files = keys().files(dir.path(), Source::Camera);
        write(&files);
        let hour = Duration::from_secs(3600);
        for path in [&files.small, &files.medium] {
            set_age(path, 2 * hour);
        }
        keys().find_and_mark_used(dir.path());
        assert!(
            age(&files.small) > hour,
            "used within the day: left as it was"
        );
        for path in [&files.small, &files.medium] {
            set_age(path, 48 * hour);
        }
        keys().find_and_mark_used(dir.path());
        assert!(age(&files.small) < hour && age(&files.medium) < hour);
    }

    #[test]
    fn a_key_tells_its_photo_and_its_copy() {
        let id = "b".repeat(ID_LEN);
        let earlier = || EarlierKeys {
            camera: String::new(),
            rendered: String::new(),
        };
        let photo = ThumbnailKeys::new(&id, None, "s", "s", earlier());
        let copy = ThumbnailKeys::new(&id, Some("a1b2c3"), "s", "s", earlier());
        assert_eq!(photo_of(&photo.camera), Some(id.as_str()));
        assert_eq!(photo_of(&copy.camera), Some(id.as_str()));
        assert_ne!(owner_of(&photo.camera), owner_of(&copy.camera));
        assert_eq!(photo_of(&"c".repeat(64)), None, "a key of 26.53.1");
    }
}
