//! One writer at a time for the files the library reads, changes and writes
//! back. Ours, after RapidRAW.
//!
//! Each write is atomic (`mods/atomic_write.rs`), so no file is ever left half
//! written; but two read-change-write passes that overlap each read the old
//! file, and the second write drops the first one's change. These locks make
//! the passes take turns:
//!
//! - [`lock_sidecar`] / [`update_sidecar`]: one pass at a time per `.agdata`
//!   (a rating, a tag, the editor's save and its History all write the same
//!   file). Striped: 64 locks shared by path hash, so the lock table stays
//!   bounded however many photos a library has.
//! - [`lock_sidecar_layout`]: one pass at a time changes which of a photo's
//!   sidecars exist (an emptied edit removed, a virtual copy made).
//! - [`lock_xmp`]: one XMP write at a time. A RAW and its JPEG share
//!   `IMG.xmp`, and a paste writes them from parallel threads.
//! - [`apply_changes`]: long work runs outside a lock, on a snapshot.
//!
//! Lock order, where two are held: sidecar, then layout or XMP. None of them
//! stays poisoned: a panic under one does not stop every later save.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::image_processing::ImageMetadata;

// RapidRAW 922fb901: src-tauri/src/exif_processing.rs (SIDECAR_LOCKS, lock_sidecar)
const SIDECAR_STRIPES: usize = 64;
static SIDECAR_LOCKS: [Mutex<()>; SIDECAR_STRIPES] = [const { Mutex::new(()) }; SIDECAR_STRIPES];

fn stripe_of(sidecar: &Path) -> usize {
    let mut hasher = DefaultHasher::new();
    sidecar.hash(&mut hasher);
    hasher.finish() as usize % SIDECAR_STRIPES
}

fn lock_stripe(stripe: usize) -> MutexGuard<'static, ()> {
    SIDECAR_LOCKS[stripe]
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Held while one pass reads, changes and writes `sidecar`.
pub fn lock_sidecar(sidecar: &Path) -> MutexGuard<'static, ()> {
    lock_stripe(stripe_of(sidecar))
}

/// Held while a move or other pass handles all of `sidecars` (a photo's edit and
/// its virtual copies'). Two sidecars on one stripe are locked once (a second
/// take would wait for itself) and stripes are taken in order, so two such
/// passes never wait for each other. Ours.
pub fn lock_sidecars<'a>(
    sidecars: impl IntoIterator<Item = &'a Path>,
) -> Vec<MutexGuard<'static, ()>> {
    let mut stripes: Vec<usize> = sidecars.into_iter().map(stripe_of).collect();
    stripes.sort_unstable();
    stripes.dedup();
    stripes.into_iter().map(lock_stripe).collect()
}

/// Reads `sidecar`, applies `update` and writes it back, with no other pass on
/// the same sidecar in between. Returns what was written.
// RapidRAW 922fb901: src-tauri/src/exif_processing.rs (update_sidecar)
pub fn update_sidecar(
    sidecar: &Path,
    source: &Path,
    update: impl FnOnce(&mut ImageMetadata),
) -> std::io::Result<ImageMetadata> {
    let _sidecar = lock_sidecar(sidecar);
    let mut metadata = crate::exif_processing::try_load_sidecar(sidecar)?;
    update(&mut metadata);
    crate::exif_processing::write_sidecar(sidecar, source, &metadata)?;
    Ok(metadata)
}

/// Writes a user's edit to `sidecar` and says whether it was saved. A failure is
/// logged with the path, so a batch can leave that photo out of its follow-up
/// work (the XMP, the redrawn thumbnail) instead of going on as if it saved.
/// The caller holds the sidecar's lock. Ours.
pub fn write_edit_or_log(sidecar: &Path, source: &Path, metadata: &ImageMetadata) -> bool {
    match crate::exif_processing::write_sidecar(sidecar, source, metadata) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("Could not save the edit to {}: {}", sidecar.display(), e);
            false
        }
    }
}

/// Writes into `current` the settings that `after` changed from `before`: work too
/// long to hold a sidecar's lock (an analysis of the photo) runs on the edit as
/// read, and only what it changed lands on the edit as it is now. Ours.
pub fn apply_changes(
    current: &mut serde_json::Value,
    before: &serde_json::Value,
    after: &serde_json::Value,
) {
    let (Some(current), Some(before), Some(after)) = (
        current.as_object_mut(),
        before.as_object(),
        after.as_object(),
    ) else {
        return;
    };
    for (key, value) in after {
        if before.get(key) != Some(value) {
            current.insert(key.clone(), value.clone());
        }
    }
    for key in before.keys().filter(|key| !after.contains_key(*key)) {
        current.remove(key);
    }
}

// RapidRAW ad1dc9b9: src-tauri/src/metadata/sidecar.rs (SIDECAR_LAYOUT_LOCK)
static SIDECAR_LAYOUT_LOCK: Mutex<()> = Mutex::new(());

/// Held while a pass changes which of a photo's sidecars exist: an edit put
/// back to default removed, a virtual copy made. A panic under it does not
/// make every later save panic.
pub fn lock_sidecar_layout() -> MutexGuard<'static, ()> {
    SIDECAR_LAYOUT_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

// RapidRAW ad1dc9b9: src-tauri/src/metadata/xmp.rs (XMP_LOCK)
static XMP_LOCK: Mutex<()> = Mutex::new(());

/// Held while one pass reads, changes and writes an XMP.
pub fn lock_xmp() -> MutexGuard<'static, ()> {
    XMP_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_management::{sidecar_for, sync_metadata_to_xmp};

    fn edited() -> ImageMetadata {
        ImageMetadata {
            rating: 3,
            ..ImageMetadata::default()
        }
    }

    #[test]
    fn a_sidecar_that_cannot_be_written_is_reported_and_leaves_no_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        std::fs::write(&photo, "raw").unwrap();
        // The sidecar's parent is a file, so it can never be written.
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, "file").unwrap();
        let sidecar = blocker.join("IMG.CR2.agdata");

        let metadata = edited();
        let saved = write_edit_or_log(&sidecar, &photo, &metadata);
        if saved {
            sync_metadata_to_xmp(&photo, &sidecar, &metadata, true);
        }

        assert!(!saved);
        assert!(!dir.path().join("IMG.xmp").exists());
    }

    #[test]
    fn a_sidecar_that_is_written_is_reported_saved() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        std::fs::write(&photo, "raw").unwrap();
        let sidecar = sidecar_for(&photo, None);

        let metadata = edited();
        assert!(write_edit_or_log(&sidecar, &photo, &metadata));
        assert_eq!(crate::exif_processing::load_sidecar(&sidecar).rating, 3);
        sync_metadata_to_xmp(&photo, &sidecar, &metadata, true);
        assert!(dir.path().join("IMG.xmp").exists());
    }

    #[test]
    fn a_panic_under_the_layout_lock_does_not_stop_later_saves() {
        let _ = std::thread::spawn(|| {
            let _layout = lock_sidecar_layout();
            panic!("a pass fails under the layout lock");
        })
        .join();

        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        std::fs::write(&photo, "raw").unwrap();
        let sidecar = sidecar_for(&photo, None);
        crate::exif_processing::write_sidecar(&sidecar, &photo, &edited()).unwrap();

        // An edit put back to default removes the sidecar, under the layout lock.
        crate::exif_processing::write_sidecar(&sidecar, &photo, &ImageMetadata::default())
            .unwrap();
        assert!(!sidecar.exists());
    }

    #[test]
    fn work_done_on_a_snapshot_keeps_a_change_made_meanwhile() {
        let before = serde_json::json!({ "exposure": 0.0, "contrast": 0.0, "vignette": 5 });
        let after = serde_json::json!({ "exposure": 0.7, "contrast": 0.0 });
        let mut current = serde_json::json!({ "exposure": 0.0, "contrast": 30, "vignette": 5 });
        apply_changes(&mut current, &before, &after);
        assert_eq!(
            current,
            serde_json::json!({ "exposure": 0.7, "contrast": 30 })
        );
    }

    #[test]
    fn changes_to_one_sidecar_made_at_once_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        std::fs::write(&photo, "raw").unwrap();
        let sidecar = sidecar_for(&photo, None);

        std::thread::scope(|scope| {
            for thread in 0..8 {
                let (photo, sidecar) = (&photo, &sidecar);
                scope.spawn(move || {
                    for tag in 0..20 {
                        update_sidecar(sidecar, photo, |metadata| {
                            metadata
                                .tags
                                .get_or_insert_with(Vec::new)
                                .push(format!("{thread}-{tag}"));
                        })
                        .unwrap();
                    }
                });
            }
        });

        let kept = crate::exif_processing::load_sidecar(&sidecar);
        assert_eq!(kept.tags.map(|tags| tags.len()), Some(160));
    }

    #[test]
    fn an_xmp_written_by_a_raw_and_its_jpeg_at_once_stays_whole() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("IMG.CR2");
        let jpeg = dir.path().join("IMG.jpg");
        let xmp = dir.path().join("IMG.xmp");
        for round in 0..30 {
            let _ = std::fs::remove_file(&xmp);
            std::thread::scope(|scope| {
                for thread in 0..8 {
                    let photo = if thread % 2 == 0 { &raw } else { &jpeg };
                    scope.spawn(move || {
                        let metadata = ImageMetadata {
                            rating: 1 + (thread % 5) as u8,
                            tags: Some(vec![format!("t{thread}")]),
                            ..ImageMetadata::default()
                        };
                        sync_metadata_to_xmp(photo, &sidecar_for(photo, None), &metadata, true);
                    });
                }
            });
            let content = std::fs::read_to_string(&xmp).unwrap();
            assert_eq!(
                content.matches("<xmp:Rating>").count(),
                1,
                "round {round}: {content}"
            );
            assert_eq!(
                content.matches("<dc:subject>").count(),
                1,
                "round {round}: {content}"
            );
        }
    }
}
