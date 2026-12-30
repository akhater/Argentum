//! Keeps the thumbnail cache to the photos there are. Ours.
//!
//! A thumbnail used to stay for good: each saved edit left the one before it,
//! and a deleted or moved photo left all of its own. Now a saved edit removes
//! the photo's older ones, deleting a photo in the app removes its thumbnails
//! and renaming it renames them. What happens outside the app is not seen, and
//! a photo that is not found may be on a drive that is not plugged in, so
//! those go by use: [`prune`] removes thumbnails nobody has looked at for
//! [`UNUSED_FOR`], and the least recently used over [`MOST_BYTES`].

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use walkdir::WalkDir;

use crate::mods::thumbnail_files::{key_of, owner_of, photo_id, photo_of};

/// A thumbnail not used for this long goes. Longer than a drive is usually
/// away; making one again takes a moment.
const UNUSED_FOR: Duration = Duration::from_secs(90 * 24 * 60 * 60);

/// The most the cache holds, about 28,000 photos at the 0.15 MB each measured
/// on a library of 24 and 32 megapixel photos.
const MOST_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// A saved edit leaves thumbnails younger than this: another save's, running
/// beside it, may be the one on screen.
const SETTLED: Duration = Duration::from_secs(10);

/// Past this many thumbnails, more than half of them unused at once means a
/// clock that jumped or times that cannot be written, not a tidy-up.
const FEW: usize = 200;

/// After the start, when the first folder's thumbnails are done.
const START_DELAY: Duration = Duration::from_secs(60);

/// One file of the cache.
struct Cached {
    key: String,
    path: PathBuf,
    used: SystemTime,
    bytes: u64,
}

/// The thumbnails in `folder`; any other file is left out.
fn cached_in(folder: &Path) -> Vec<Cached> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let key = key_of(entry.file_name().to_str()?)?.to_string();
            let file = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some(Cached {
                key,
                path: entry.path(),
                used: file.modified().ok()?,
                bytes: file.len(),
            })
        })
        .collect()
}

/// Removes the thumbnails of earlier edits of the photo that `kept`, a
/// thumbnail just made, is of. Its virtual copies keep theirs.
pub fn drop_older_states(folder: &Path, kept: &Path) {
    let Some(kept) = kept.file_name().and_then(|n| n.to_str()).and_then(key_of) else {
        return;
    };
    let Some(owner) = owner_of(kept) else {
        return;
    };
    let settled = |file: &Cached| file.used.elapsed().is_ok_and(|ago| ago >= SETTLED);
    for file in cached_in(folder) {
        if file.key != kept && owner_of(&file.key) == Some(owner) && settled(&file) {
            let _ = fs::remove_file(&file.path);
        }
    }
}

/// Runs `delete` on `paths` (photos, or folders of them), then removes the
/// thumbnails of the photos that are gone. A photo the delete refused keeps
/// its own.
pub fn with_thumbnails_dropped<T>(
    folder: Option<&Path>,
    paths: &[PathBuf],
    delete: impl FnOnce() -> T,
) -> T {
    let Some(folder) = folder else {
        return delete();
    };
    let photos: Vec<(PathBuf, String)> = paths
        .iter()
        .flat_map(|path| WalkDir::new(path).into_iter().flatten())
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let id = photo_id(
                &entry.file_name().to_string_lossy(),
                &entry.metadata().ok()?,
            )?;
            Some((entry.into_path(), id))
        })
        .collect();

    let outcome = delete();

    let gone: HashSet<&str> = photos
        .iter()
        .filter(|(path, _)| path.try_exists().is_ok_and(|there| !there))
        .map(|(_, id)| id.as_str())
        .collect();
    if !gone.is_empty() {
        for file in cached_in(folder) {
            if photo_of(&file.key).is_some_and(|id| gone.contains(id)) {
                let _ = fs::remove_file(&file.path);
            }
        }
    }
    outcome
}

/// Gives the thumbnails of renamed photos their new name's id. `renames` is
/// each file's old path and new one, already carried out.
pub fn carry_renamed(folder: &Path, renames: &HashMap<String, String>) {
    let ids: HashMap<String, String> = renames
        .iter()
        .filter_map(|(old, new)| {
            let file = fs::metadata(new).ok()?;
            let id = |path: &str| photo_id(Path::new(path).file_name()?.to_str()?, &file);
            Some((id(old)?, id(new)?))
        })
        .collect();
    if ids.is_empty() {
        return;
    }
    for file in cached_in(folder) {
        let Some(old) = photo_of(&file.key) else {
            continue;
        };
        if let (Some(new), Some(name)) = (ids.get(old), file.path.file_name()) {
            let name = name.to_string_lossy().replacen(old, new, 1);
            let _ = fs::rename(&file.path, folder.join(name));
        }
    }
}

/// Prunes `folder` once, a while after the start, off the interface thread.
pub fn prune_after_start(folder: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("ag-thumbnail-upkeep".into())
        .spawn(move || {
            std::thread::sleep(START_DELAY);
            let removed = prune(&folder, SystemTime::now(), MOST_BYTES);
            if removed > 0 {
                log::info!("removed {removed} thumbnails unused for long or over the size limit");
            }
        });
    if let Err(e) = spawned {
        log::warn!("the thumbnail upkeep did not start: {e}");
    }
}

/// Removes the thumbnails unused for [`UNUSED_FOR`] and, over `most_bytes`,
/// the least recently used down to nine tenths of it. How many went.
fn prune(folder: &Path, now: SystemTime, most_bytes: u64) -> usize {
    // Both sizes of a thumbnail go together, by the later use of the two.
    let mut by_key: HashMap<String, Vec<Cached>> = HashMap::new();
    for file in cached_in(folder) {
        by_key.entry(file.key.clone()).or_default().push(file);
    }
    let mut thumbnails: Vec<(SystemTime, u64, Vec<Cached>)> = by_key
        .into_values()
        .filter_map(|files| {
            let used = files.iter().map(|file| file.used).max()?;
            Some((used, files.iter().map(|file| file.bytes).sum(), files))
        })
        .collect();
    thumbnails.sort_by_key(|(used, ..)| *used);

    let unused = |used: &SystemTime| now.duration_since(*used).is_ok_and(|ago| ago > UNUSED_FOR);
    let mut going = thumbnails.iter().filter(|(used, ..)| unused(used)).count();
    if thumbnails.len() > FEW && going * 2 > thumbnails.len() {
        log::warn!(
            "{going} of {} thumbnails look unused for long; none removed for that",
            thumbnails.len()
        );
        going = 0;
    }
    let mut left: u64 = thumbnails[going..].iter().map(|(_, bytes, _)| bytes).sum();
    if left > most_bytes {
        while left > most_bytes / 10 * 9 && going < thumbnails.len() {
            left -= thumbnails[going].1;
            going += 1;
        }
    }

    let mut removed = 0;
    for (_, _, files) in &thumbnails[..going] {
        // One used since the list was made stays.
        let used_since = files.iter().any(|file| {
            fs::metadata(&file.path)
                .and_then(|now| now.modified())
                .is_ok_and(|used| used != file.used)
        });
        if used_since {
            continue;
        }
        for file in files {
            let _ = fs::remove_file(&file.path);
        }
        removed += 1;
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::thumbnail_files::{EarlierKeys, Source, ThumbnailFiles, ThumbnailKeys};

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    struct World {
        dir: tempfile::TempDir,
        cache: PathBuf,
    }

    impl World {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("folder");
            let cache = dir.path().join("thumbnails");
            fs::create_dir(&cache).expect("cache");
            Self { dir, cache }
        }

        fn photo(&self, name: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            fs::create_dir_all(path.parent().expect("folder")).expect("folder");
            fs::write(&path, name).expect("photo");
            path
        }

        /// A cached thumbnail of `photo`, last used `ago`.
        fn thumbnail(
            &self,
            photo: &Path,
            copy: Option<&str>,
            state: &str,
            ago: Duration,
        ) -> ThumbnailFiles {
            let name = photo.file_name().expect("name").to_string_lossy();
            let id = photo_id(&name, &fs::metadata(photo).expect("photo")).expect("id");
            let earlier = EarlierKeys {
                camera: String::new(),
                rendered: String::new(),
            };
            let files = ThumbnailKeys::new(&id, copy, state, state, earlier)
                .files(&self.cache, Source::Rendered);
            for path in [&files.small, &files.medium] {
                fs::write(path, [0; 100]).expect("thumbnail");
                let file = fs::File::options().write(true).open(path).expect("open");
                file.set_modified(SystemTime::now() - ago).expect("time");
            }
            files
        }
    }

    #[test]
    fn a_saved_edit_leaves_one_thumbnail_of_the_photo() {
        let world = World::new();
        let photo = world.photo("a.cr3");
        let older = world.thumbnail(&photo, None, "one", DAY);
        let other_save = world.thumbnail(&photo, None, "two", Duration::ZERO);
        let kept = world.thumbnail(&photo, None, "three", Duration::ZERO);
        let copy = world.thumbnail(&photo, Some("a1b2c3"), "one", DAY);
        let other = world.thumbnail(&world.photo("b.cr3"), None, "one", DAY);

        drop_older_states(&world.cache, &kept.small);

        assert!(!older.small.exists() && !older.medium.exists());
        assert!(kept.exist() && copy.exist() && other.exist());
        assert!(other_save.exist(), "one made this moment may be on screen");
    }

    #[test]
    fn a_deleted_photo_takes_its_thumbnails_with_it() {
        let world = World::new();
        let (gone, refused) = (world.photo("a.cr3"), world.photo("b.cr3"));
        let photo = world.thumbnail(&gone, None, "one", DAY);
        let copy = world.thumbnail(&gone, Some("a1b2c3"), "one", DAY);
        let kept = world.thumbnail(&refused, None, "one", DAY);

        let paths = [gone.clone(), refused];
        with_thumbnails_dropped(Some(&world.cache), &paths, || {
            fs::remove_file(&gone).expect("delete")
        });

        assert!(!photo.small.exists() && !photo.medium.exists());
        assert!(!copy.small.exists() && !copy.medium.exists());
        assert!(kept.exist(), "a photo the bin refused keeps its thumbnail");
    }

    #[test]
    fn a_deleted_folder_takes_its_photos_thumbnails_with_it() {
        let world = World::new();
        let inside = world.thumbnail(&world.photo("trip/day/a.cr3"), None, "one", DAY);
        let outside = world.thumbnail(&world.photo("b.cr3"), None, "one", DAY);
        let folder = world.dir.path().join("trip");
        with_thumbnails_dropped(Some(&world.cache), std::slice::from_ref(&folder), || {
            fs::remove_dir_all(&folder).expect("delete")
        });
        assert!(!inside.small.exists() && outside.exist());
    }

    /// The keys the library asks for: a photo filed in another folder, its edit
    /// beside it, keeps them; another edit does not, nor does a rating count
    /// as one.
    #[test]
    fn filing_a_photo_elsewhere_keeps_its_keys() {
        use crate::app_settings::AppSettings;
        use crate::file_management::{compute_thumbnail_cache_keys, sidecar_for};
        let world = World::new();
        let settings = AppSettings::default();
        let keys = |photo: &Path, edit: &[u8]| {
            let keys = compute_thumbnail_cache_keys(&photo.to_string_lossy(), edit, &settings);
            let keys = keys.expect("keys");
            (keys.camera, keys.rendered)
        };
        let inbox = world.photo("_Inbox/2026/a.cr3");
        let unedited = keys(&inbox, b"");
        assert_eq!(keys(&inbox, b"null").0, unedited.0, "a rating is no edit");

        let edit = br#"{"exposure":1.0}"#;
        let sidecar = r#"{"version":1,"rating":0,"adjustments":{"exposure":1.0}}"#;
        fs::write(sidecar_for(&inbox, None), sidecar).expect("sidecar");
        let edited = keys(&inbox, edit);
        assert_ne!(edited, unedited);

        let filed = world.dir.path().join("2026/a.cr3");
        fs::create_dir_all(filed.parent().expect("folder")).expect("folder");
        fs::rename(&inbox, &filed).expect("move");
        fs::rename(sidecar_for(&inbox, None), sidecar_for(&filed, None)).expect("move");
        assert_eq!(keys(&filed, edit), edited);
    }

    #[test]
    fn a_renamed_photo_keeps_its_thumbnails() {
        let world = World::new();
        let old = world.photo("a.cr3");
        let before = world.thumbnail(&old, None, "one", DAY);
        let copy = world.thumbnail(&old, Some("a1b2c3"), "one", DAY);
        let new = world.dir.path().join("trip_1.cr3");
        fs::rename(&old, &new).expect("rename");

        let text = |path: &Path| path.to_string_lossy().into_owned();
        carry_renamed(&world.cache, &HashMap::from([(text(&old), text(&new))]));

        assert!(!before.small.exists() && !copy.small.exists());
        let names: Vec<String> = cached_in(&world.cache).into_iter().map(|f| f.key).collect();
        assert_eq!(names.len(), 4);
        let id = photo_id("trip_1.cr3", &fs::metadata(&new).expect("photo")).expect("id");
        assert!(names.iter().all(|key| photo_of(key) == Some(id.as_str())));
    }

    #[test]
    fn unused_thumbnails_go_and_nothing_else_does() {
        let world = World::new();
        let photo = world.photo("a.cr3");
        let unused = world.thumbnail(&photo, None, "one", UNUSED_FOR + DAY);
        let used = world.thumbnail(&photo, None, "two", UNUSED_FOR - DAY);
        let note = world.cache.join("notes.txt");
        fs::write(&note, b"x").expect("note");

        assert_eq!(prune(&world.cache, SystemTime::now(), MOST_BYTES), 1);

        assert!(!unused.small.exists() && !unused.medium.exists());
        assert!(used.exist() && note.exists());
    }

    #[test]
    fn over_the_limit_the_least_recently_used_go() {
        let world = World::new();
        let photo = world.photo("a.cr3");
        let made: Vec<ThumbnailFiles> = (0..20)
            .map(|n| world.thumbnail(&photo, None, &format!("s{n}"), DAY * (n + 1)))
            .collect();
        // 20 thumbnails of 200 bytes; nine tenths of 2,000 is nine of them.
        assert_eq!(prune(&world.cache, SystemTime::now(), 2000), 11);
        assert!(made[..9].iter().all(ThumbnailFiles::exist));
        assert!(made[9..].iter().all(|files| !files.small.exists()));
    }

    /// A clock that jumps must not throw the whole cache away.
    #[test]
    fn a_cache_that_looks_unused_as_a_whole_is_kept() {
        let world = World::new();
        let photo = world.photo("a.cr3");
        for n in 0..=FEW {
            world.thumbnail(&photo, None, &format!("s{n}"), DAY);
        }
        let much_later = SystemTime::now() + UNUSED_FOR * 4;
        assert_eq!(prune(&world.cache, much_later, MOST_BYTES), 0);
    }
}
