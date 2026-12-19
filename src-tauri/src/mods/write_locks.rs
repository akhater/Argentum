//! One writer at a time for the files the library reads, changes and writes
//! back. Ours, after RapidRAW.
//!
//! Each write is atomic (`mods/atomic_write.rs`), so no file is ever left half
//! written; but two read-change-write passes that overlap each read the old
//! file, and the second write drops the first one's change. These locks make
//! the passes take turns:
//!
//! - [`lock_sidecar`] / [`update_sidecar`]: one pass at a time per `.agdata`
//!   (a rating, a tag, the editor's save and its History, and the photo's
//!   EXIF copied in all write the same file). Striped: 64 locks shared by
//!   path hash, so the lock table stays bounded however many photos a
//!   library has. Code that runs under one only reads the photo's EXIF
//!   (`exif_processing::extract_exif`): a copy into the sidecar would wait
//!   for the lock its own pass holds.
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
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};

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

/// `lock_sidecar`, or `None` when a pass holds `sidecar` now (this thread's
/// own included). For work that can wait for the next read: healing an
/// over-long EXIF value.
// RapidRAW 922fb901: src-tauri/src/exif_processing.rs (load_sidecar, try_lock)
pub fn try_lock_sidecar(sidecar: &Path) -> Option<MutexGuard<'static, ()>> {
    match SIDECAR_LOCKS[stripe_of(sidecar)].try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// `lock_sidecar` for `other`, taken by a pass that holds `held`'s: none to
/// take when the two share a lock (this pass holds it), and an error when
/// another pass holds it past about a second. It never waits for good: that
/// pass may be waiting for `held`'s (`lock_sidecars` takes them in order).
pub fn lock_sidecar_beside(
    held: &Path,
    other: &Path,
) -> std::io::Result<Option<MutexGuard<'static, ()>>> {
    let stripe = stripe_of(other);
    if stripe == stripe_of(held) {
        return Ok(None);
    }
    for attempt in 0..50 {
        match SIDECAR_LOCKS[stripe].try_lock() {
            Ok(guard) => return Ok(Some(guard)),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(Some(poisoned.into_inner())),
            Err(TryLockError::WouldBlock) if attempt < 49 => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(TryLockError::WouldBlock) => {}
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::WouldBlock,
        format!("{} is being written", other.display()),
    ))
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

/// `update_sidecar` for what is copied into a photo's own sidecar (its EXIF):
/// written as a sidecar for a new file is (mods/highlight_rule.rs), and with
/// `create` false only into a sidecar that is there, checked under the lock.
/// Says whether it wrote.
// RapidRAW ad1dc9b9: src-tauri/src/metadata/sidecar.rs (update_primary_metadata)
pub fn update_own_sidecar(
    photo: &Path,
    create: bool,
    update: impl FnOnce(&mut ImageMetadata),
) -> std::io::Result<bool> {
    let sidecar = crate::file_management::sidecar_for(photo, None);
    let _sidecar = lock_sidecar(&sidecar);
    if !create && !sidecar.exists() {
        return Ok(false);
    }
    let mut metadata = crate::exif_processing::try_load_sidecar(&sidecar)?;
    update(&mut metadata);
    crate::exif_processing::save_primary_metadata(photo, &metadata)?;
    Ok(true)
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

    /// A second sidecar's lock is taken, or found held by this pass already,
    /// and a pass that keeps it is given up on rather than waited for.
    #[test]
    fn a_lock_beside_one_held_never_waits_for_good() {
        let held = Path::new("/p/IMG.CR2.a1b2c3.agdata");
        let shared = (0..)
            .map(|i| std::path::PathBuf::from(format!("/p/{i}.agdata")))
            .find(|p| stripe_of(p) == stripe_of(held))
            .unwrap();
        assert!(
            lock_sidecar_beside(held, &shared).unwrap().is_none(),
            "held already"
        );
        let other = (0..)
            .map(|i| std::path::PathBuf::from(format!("/q/{i}.agdata")))
            .find(|p| stripe_of(p) != stripe_of(held))
            .unwrap();
        // The stripes are one table for the whole process, and the crate's other
        // tests run alongside and hold them (a save, an EXIF copy waiting for one):
        // a stripe found held is asked for again, as a pass that can wait would,
        // until whoever holds it lets go. What is asserted is unchanged: a stripe
        // that is free is taken, not given up on.
        let taken_when_free = (0..60).find_map(|_| match lock_sidecar_beside(held, &other) {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => None,
            result => Some(result),
        });
        drop(
            taken_when_free
                .expect("held for a minute")
                .unwrap()
                .expect("taken"),
        );

        let (taken, release) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        let keeper = {
            let other = other.clone();
            std::thread::spawn(move || {
                let _kept = lock_sidecar(&other);
                taken.0.send(()).unwrap();
                release.1.recv().unwrap();
            })
        };
        taken.1.recv().unwrap();
        assert!(lock_sidecar_beside(held, &other).is_err(), "given up on");
        release.0.send(()).unwrap();
        keeper.join().unwrap();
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

    /// A TIFF whose EXIF names the camera `make`.
    fn tiff_naming(make: &str) -> Vec<u8> {
        let field = exif::Field {
            tag: exif::Tag::Make,
            ifd_num: exif::In::PRIMARY,
            value: exif::Value::Ascii(vec![make.as_bytes().to_vec()]),
        };
        let mut writer = exif::experimental::Writer::new();
        writer.push_field(&field);
        let mut bytes = std::io::Cursor::new(Vec::new());
        writer.write(&mut bytes, true).expect("a TIFF");
        bytes.into_inner()
    }

    /// Runs `copy_exif` on a photo while a save holds the photo's sidecar: the
    /// copy waits for the save, and the sidecar keeps both the save's rating and
    /// the EXIF.
    fn assert_the_exif_copy_keeps_a_save_made_at_once(
        copy_exif: impl FnOnce(&std::path::Path) + Send + 'static,
    ) {
        use crate::exif_processing::{load_sidecar, try_load_sidecar, write_sidecar};
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.tif");
        std::fs::write(&photo, tiff_naming("Argentum test")).unwrap();
        let sidecar = sidecar_for(&photo, None);
        write_sidecar(&sidecar, &photo, &edited()).unwrap();

        let save = lock_sidecar(&sidecar);
        let mut saving = try_load_sidecar(&sidecar).unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let copier = {
            let photo = photo.clone();
            std::thread::spawn(move || {
                copy_exif(&photo);
                let _ = done_tx.send(());
            })
        };
        assert!(
            done_rx
                .recv_timeout(std::time::Duration::from_millis(500))
                .is_err(),
            "the EXIF copy did not wait for the save"
        );
        saving.rating = 5;
        write_sidecar(&sidecar, &photo, &saving).unwrap();
        drop(save);
        copier.join().unwrap();

        let kept = load_sidecar(&sidecar);
        assert_eq!(kept.rating, 5);
        let make = kept.exif.and_then(|exif| exif.get("Make").cloned());
        assert_eq!(make.as_deref(), Some("Argentum test"));
    }

    #[test]
    fn exif_read_on_open_keeps_a_save_made_at_once() {
        assert_the_exif_copy_keeps_a_save_made_at_once(|photo| {
            let bytes = std::fs::read(photo).unwrap();
            crate::exif_processing::read_exif_data(&photo.to_string_lossy(), &bytes);
        });
    }

    #[test]
    fn exif_kept_when_missing_keeps_a_save_made_at_once() {
        assert_the_exif_copy_keeps_a_save_made_at_once(|photo| {
            let bytes = std::fs::read(photo).unwrap();
            crate::exif_processing::persist_exif_if_missing(
                photo,
                &photo.to_string_lossy(),
                &bytes,
            );
        });
    }

    #[test]
    fn exif_copied_from_another_photo_keeps_a_save_made_at_once() {
        assert_the_exif_copy_keeps_a_save_made_at_once(|photo| {
            let original = photo.with_file_name("original.tif");
            std::fs::write(&original, tiff_naming("Argentum test")).unwrap();
            crate::exif_processing::write_rrexif_sidecar(&original.to_string_lossy(), photo)
                .unwrap();
        });
    }

    #[test]
    fn a_bloated_sidecar_is_not_healed_over_a_save_in_progress() {
        use crate::exif_processing::{load_sidecar, write_sidecar};
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR2");
        std::fs::write(&photo, "raw").unwrap();
        let sidecar = sidecar_for(&photo, None);
        let bloated = ImageMetadata {
            exif: Some([("MakerNote".to_string(), "x".repeat(2000))].into()),
            ..edited()
        };
        write_sidecar(&sidecar, &photo, &bloated).unwrap();
        let written = std::fs::read(&sidecar).unwrap();

        let save = lock_sidecar(&sidecar);
        std::thread::scope(|scope| {
            scope.spawn(|| load_sidecar(&sidecar));
        });
        assert!(
            std::fs::read(&sidecar).unwrap() == written,
            "the sidecar was rewritten while a save held it"
        );
        drop(save);

        // The heal gives way to any pass holding this sidecar's lock stripe,
        // and the stripes are shared by every sidecar in the process, so a
        // test running alongside can hold it. The next read heals it.
        let mut healed = false;
        for _ in 0..200 {
            load_sidecar(&sidecar);
            if std::fs::read(&sidecar).unwrap().len() < written.len() {
                healed = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(healed, "the bloated sidecar was not healed");
    }

    /// The editor's save holds the sidecar's lock and reads the photo's EXIF:
    /// that read must not wait for the lock it holds.
    #[test]
    fn a_save_that_reads_the_photos_exif_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.tif");
        std::fs::write(&photo, tiff_naming("Argentum test")).unwrap();
        let sidecar = sidecar_for(&photo, None);
        crate::exif_processing::write_sidecar(&sidecar, &photo, &edited()).unwrap();

        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let saved = crate::file_management::save_edit(
                &photo,
                &sidecar,
                serde_json::json!({ "exposure": 0.5 }),
                None,
            );
            let _ = done_tx.send(saved);
        });
        let saved = done_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the save waited for itself")
            .unwrap();
        let make = saved.exif.and_then(|exif| exif.get("Make").cloned());
        assert_eq!(make.as_deref(), Some("Argentum test"));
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
        crate::exif_processing::write_sidecar(&sidecar, &photo, &ImageMetadata::default()).unwrap();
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
