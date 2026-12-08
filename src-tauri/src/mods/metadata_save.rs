//! A rating, flag, colour label or tags written into several photos' sidecars,
//! and which of them could not be saved. Ours.

use std::fmt;
use std::path::PathBuf;

use rayon::prelude::*;

use crate::file_management::{parse_virtual_path, sync_metadata_to_xmp};
use crate::image_processing::ImageMetadata;
use crate::mods::write_locks::update_sidecar;

/// The photos of one change that were not saved. The others were.
#[derive(Debug)]
pub struct Unsaved {
    pub photos: Vec<PathBuf>,
    pub total: usize,
}

impl fmt::Display for Unsaved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let noun = if self.total == 1 { "photo" } else { "photos" };
        let (failed, total) = (self.photos.len(), self.total);
        write!(f, "Could not save {failed} of {total} {noun}")?;
        if failed <= MOST_NAMED {
            let names: Vec<_> = self
                .photos
                .iter()
                .map(|photo| photo.file_name().unwrap_or(photo.as_os_str()))
                .map(|name| name.to_string_lossy())
                .collect();
            write!(f, ": {}", names.join(", "))?;
        }
        Ok(())
    }
}

/// How many failed photos a message still names; past that it only counts.
const MOST_NAMED: usize = 3;

/// Applies `update` to each photo's sidecar and, with `xmp` set (to whether a
/// missing XMP is created), copies what was written into its XMP.
pub fn save_each(
    paths: &[String],
    xmp: Option<bool>,
    update: impl Fn(&mut ImageMetadata) + Sync,
) -> Result<(), Unsaved> {
    let photos: Vec<PathBuf> = paths
        .par_iter()
        .filter_map(|path| {
            let (source_path, sidecar_path) = parse_virtual_path(path);

            let metadata = match update_sidecar(&sidecar_path, &source_path, &update) {
                Ok(metadata) => metadata,
                Err(e) => {
                    log::warn!("Could not save to {}: {}", sidecar_path.display(), e);
                    return Some(source_path);
                }
            };

            if let Some(create_if_missing) = xmp {
                sync_metadata_to_xmp(&source_path, &sidecar_path, &metadata, create_if_missing);
            }
            None
        })
        .collect();

    if photos.is_empty() {
        Ok(())
    } else {
        Err(Unsaved {
            photos,
            total: paths.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exif_processing::load_sidecar;
    use crate::file_management::sidecar_for;

    /// `names` as photos in `dir`; one starting with `stuck` has a folder where
    /// its sidecar goes, so it can never be saved.
    fn photos(dir: &std::path::Path, names: &[&str]) -> Vec<String> {
        names
            .iter()
            .map(|name| {
                let photo = dir.join(name);
                std::fs::write(&photo, "raw").unwrap();
                if name.starts_with("stuck") {
                    std::fs::create_dir(sidecar_for(&photo, None)).unwrap();
                }
                photo.to_string_lossy().into_owned()
            })
            .collect()
    }

    fn rate(paths: &[String]) -> Result<(), Unsaved> {
        save_each(paths, None, |metadata| metadata.rating = 4)
    }

    #[test]
    fn a_photo_that_cannot_be_saved_is_reported_and_the_others_are_saved() {
        let dir = tempfile::tempdir().unwrap();
        let paths = photos(dir.path(), &["a.CR2", "stuck.CR2", "b.CR2"]);

        let unsaved = rate(&paths).expect_err("a failed save was reported as saved");

        assert_eq!(
            unsaved.to_string(),
            "Could not save 1 of 3 photos: stuck.CR2"
        );
        for saved in [&paths[0], &paths[2]] {
            let sidecar = sidecar_for(std::path::Path::new(saved), None);
            assert_eq!(load_sidecar(&sidecar).rating, 4);
        }
    }

    #[test]
    fn many_failures_are_counted_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let paths = photos(
            dir.path(),
            &["stuck1.CR2", "stuck2.CR2", "stuck3.CR2", "stuck4.CR2"],
        );

        let unsaved = rate(&paths).expect_err("a failed save was reported as saved");

        assert_eq!(unsaved.to_string(), "Could not save 4 of 4 photos");
    }

    #[test]
    fn photos_that_are_all_saved_report_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = photos(dir.path(), &["a.CR2", "b.CR2"]);
        assert!(rate(&paths).is_ok());
    }
}
