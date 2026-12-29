//! The files a cached thumbnail is kept in, and what made it. Ours.
//!
//! A RAW nobody has edited shows the JPEG its camera put in it; every other
//! thumbnail is rendered by us. Only the second kind looks different when our
//! rendering changes, so the file name says which kind it is and
//! `cache_version` drops the rendered ones alone. Before, one new rendering
//! step redrew every thumbnail of the library, the camera's own included, to
//! the same picture as before.

use std::path::{Path, PathBuf};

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

    /// Best effort: a file that stays is only an older picture of the photo.
    pub fn remove(&self) {
        let _ = std::fs::remove_file(&self.small);
        let _ = std::fs::remove_file(&self.medium);
    }
}

/// Whether `name` is a thumbnail we rendered, which a change to our rendering
/// makes stale. A camera's own is not, nor is any other file.
pub fn is_rendered_thumbnail(name: &str) -> bool {
    [SMALL, MEDIUM]
        .iter()
        .find_map(|size| name.strip_suffix(size))
        .is_some_and(|key| !key.ends_with(CAMERA))
}

/// The cache keys of one photo's thumbnail.
#[derive(Debug, PartialEq, Eq)]
pub struct ThumbnailKeys {
    /// For the camera's JPEG: it does not hold the edit rule, which changes
    /// only what we render.
    pub camera: String,
    pub rendered: String,
}

impl ThumbnailKeys {
    pub fn files(&self, folder: &Path, source: Source) -> ThumbnailFiles {
        let key = match source {
            Source::Camera => &self.camera,
            Source::Rendered => &self.rendered,
        };
        ThumbnailFiles::new(folder, key, source)
    }

    /// The thumbnail kept for this photo, if there is one. A rendered one
    /// first: storing either kind removes the other (`Self::other_files`).
    pub fn cached(&self, folder: &Path) -> Option<ThumbnailFiles> {
        [Source::Rendered, Source::Camera]
            .into_iter()
            .map(|source| self.files(folder, source))
            .find(ThumbnailFiles::exist)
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

    fn keys() -> ThumbnailKeys {
        ThumbnailKeys {
            camera: "aaa".into(),
            rendered: "bbb".into(),
        }
    }

    fn write(files: &ThumbnailFiles) {
        std::fs::write(&files.small, b"x").expect("small");
        std::fs::write(&files.medium, b"x").expect("medium");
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

    #[test]
    fn a_thumbnail_is_found_whichever_made_it() {
        let dir = tempfile::tempdir().expect("folder");
        assert_eq!(keys().cached(dir.path()), None);
        let camera = keys().files(dir.path(), Source::Camera);
        write(&camera);
        assert_eq!(keys().cached(dir.path()), Some(camera));
        let rendered = keys().files(dir.path(), Source::Rendered);
        write(&rendered);
        assert_eq!(keys().cached(dir.path()), Some(rendered));
    }

    #[test]
    fn half_a_thumbnail_is_none() {
        let dir = tempfile::tempdir().expect("folder");
        let files = keys().files(dir.path(), Source::Camera);
        std::fs::write(&files.small, b"x").expect("small");
        assert_eq!(keys().cached(dir.path()), None);
    }
}
