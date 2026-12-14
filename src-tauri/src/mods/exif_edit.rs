//! Editing EXIF fields of several photos (the Metadata panel): each photo is
//! its own outcome, so the ones that worked are kept and the ones that did
//! not are named. Ours.
//!
//! A photo whose stored EXIF cannot be found anywhere, with its original
//! unreadable too, is skipped: saving only the typed fields would replace the
//! EXIF it has.

use std::collections::HashMap;
use std::path::Path;

use rayon::prelude::*;

use crate::mods::super_resolution::BatchOutcome;

/// Set (or, for an empty value, remove) `updates` in every photo's EXIF.
/// `saved` is the sidecar written; `error` says why a photo was not.
pub fn apply(paths: &[String], updates: &HashMap<String, String>) -> Vec<BatchOutcome> {
    paths
        .par_iter()
        .map(|path| {
            let (saved, error) = match apply_one(Path::new(path), path, updates) {
                Ok(sidecar) => (Some(sidecar), None),
                Err(error) => (None, Some(error)),
            };
            BatchOutcome {
                path: path.clone(),
                saved,
                error,
            }
        })
        .collect()
}

fn apply_one(
    original: &Path,
    path: &str,
    updates: &HashMap<String, String>,
) -> Result<String, String> {
    let sidecar = crate::file_management::sidecar_for(original, None);
    let mut exif = stored_exif(original, path, &sidecar)?;
    for (key, value) in updates {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            exif.remove(key);
        } else {
            exif.insert(key.clone(), trimmed.to_string());
        }
    }
    crate::mods::write_locks::update_sidecar(&sidecar, original, |metadata| {
        metadata.exif = Some(exif);
    })
    .map_err(|e| format!("The edit could not be saved: {e}"))?;
    Ok(sidecar.to_string_lossy().into_owned())
}

/// The EXIF the photo has now: the sidecar's, the cache's, or the original's.
fn stored_exif(
    original: &Path,
    path: &str,
    sidecar: &Path,
) -> Result<HashMap<String, String>, String> {
    if let Some(exif) = crate::exif_processing::load_sidecar(sidecar).exif {
        return Ok(exif);
    }
    if let Some(exif) = crate::exif_processing::read_rrexif_sidecar(original) {
        return Ok(exif);
    }
    if let Ok(mapped) = crate::file_management::read_file_mapped(original) {
        return Ok(crate::exif_processing::read_exif_data_from_bytes(
            path, &mapped,
        ));
    }
    match std::fs::read(original) {
        Ok(bytes) => Ok(crate::exif_processing::read_exif_data_from_bytes(
            path, &bytes,
        )),
        Err(e) => Err(format!(
            "The photo could not be read, so its stored EXIF was left as it was: {e}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(lens: &str) -> HashMap<String, String> {
        HashMap::from([("LensModel".to_string(), lens.to_string())])
    }

    fn exif_of(photo: &Path) -> Option<HashMap<String, String>> {
        let sidecar = crate::file_management::sidecar_for(photo, None);
        crate::exif_processing::load_sidecar(&sidecar).exif
    }

    #[test]
    fn a_photo_that_cannot_be_saved_is_named_and_the_others_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.jpg");
        let blocked = dir.path().join("blocked.jpg");
        let also_good = dir.path().join("also.jpg");
        for photo in [&good, &blocked, &also_good] {
            std::fs::write(photo, b"not a real photo").unwrap();
        }
        // Something the new sidecar cannot replace sits where it goes.
        let in_the_way = crate::file_management::sidecar_for(&blocked, None);
        std::fs::create_dir_all(in_the_way.join("keep")).unwrap();

        let paths: Vec<String> = [&good, &blocked, &also_good]
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let outcomes = apply(&paths, &typed("  50mm  "));

        assert_eq!(outcomes.len(), 3);
        assert!(outcomes[0].error.is_none() && outcomes[0].saved.is_some());
        assert!(outcomes[1].error.is_some() && outcomes[1].saved.is_none());
        assert_eq!(outcomes[1].path, paths[1]);
        assert!(outcomes[2].error.is_none());
        assert_eq!(exif_of(&good).unwrap()["LensModel"], "50mm");
        assert_eq!(exif_of(&also_good).unwrap()["LensModel"], "50mm");
        assert!(in_the_way.join("keep").is_dir(), "what was there is kept");
    }

    #[test]
    fn a_photo_whose_original_cannot_be_read_keeps_its_stored_exif() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("offline.jpg"); // never created
        let outcomes = apply(&[gone.to_string_lossy().into_owned()], &typed("50mm"));
        assert!(outcomes[0].error.is_some(), "{outcomes:?}");
        assert!(
            !crate::file_management::sidecar_for(&gone, None).exists(),
            "nothing written for a photo that cannot be read"
        );
    }

    #[test]
    fn a_photo_with_stored_exif_is_edited_without_reading_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("offline.jpg"); // never created
        let sidecar = crate::file_management::sidecar_for(&gone, None);
        crate::mods::write_locks::update_sidecar(&sidecar, &gone, |m| {
            m.exif = Some(HashMap::from([("Model".to_string(), "X100".to_string())]));
        })
        .unwrap();
        let outcomes = apply(&[gone.to_string_lossy().into_owned()], &typed("23mm"));
        assert!(outcomes[0].error.is_none(), "{outcomes:?}");
        let exif = exif_of(&gone).unwrap();
        assert_eq!(exif["Model"], "X100", "the stored fields stay");
        assert_eq!(exif["LensModel"], "23mm");
    }
}
