//! Small facts read from a photo's file (its body's exposure offset, its
//! colour correction), kept per file *as it is now* and bounded. Ours.
//!
//! Every render asks for them, so they are kept; but a path names a file
//! only until it is replaced. A cache keyed by path alone kept the old file's
//! facts after a new one was saved at the same path. Here the key is the
//! file's stamp (`file_stamp`: path, length and modified time), the way
//! `camera_look`'s kept outcomes and `exif_processing`'s EXIF cache know a
//! file, and the most recently used `most` are kept.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

/// The most photos a cache of small per-photo facts keeps: a few dozen bytes
/// each, so enough for every photo of a long session.
pub const PHOTO_FACTS_KEPT: usize = 256;

/// A file's path, length and modified time: which file, as it is now.
pub fn file_stamp(source: &Path) -> Option<String> {
    let meta = std::fs::metadata(source).ok()?;
    let nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some(format!(
        "{}\0{}\0{nanos}",
        source.to_string_lossy(),
        meta.len()
    ))
}

/// Values read from files, at most `most`, the least recently used dropped
/// first.
pub struct StampedCache<V> {
    most: usize,
    /// (stamp, value), most recently used last.
    kept: Mutex<VecDeque<(String, V)>>,
}

impl<V: Clone> StampedCache<V> {
    pub const fn new(most: usize) -> Self {
        Self {
            most,
            kept: Mutex::new(VecDeque::new()),
        }
    }

    /// The value kept for `source` as it is now, or `read()`'s, kept when it
    /// succeeds. A failed read is not kept (a busy file is read again next
    /// time), nor is a file that can't be stamped.
    pub fn get_or_read(
        &self,
        source: &Path,
        read: impl FnOnce() -> Result<V, String>,
    ) -> Result<V, String> {
        let Some(stamp) = file_stamp(source) else {
            return read();
        };
        {
            let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(i) = kept.iter().position(|(s, _)| *s == stamp) {
                let entry = kept.remove(i).expect("found");
                let value = entry.1.clone();
                kept.push_back(entry);
                return Ok(value);
            }
        }
        let value = read()?;
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if !kept.iter().any(|(s, _)| *s == stamp) {
            kept.push_back((stamp, value.clone()));
            while kept.len() > self.most {
                kept.pop_front();
            }
        }
        Ok(value)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn folder(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "argentum-stamped-cache-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Reads the file's length, counting the reads.
    fn length<'a>(
        path: &'a Path,
        reads: &'a Cell<u32>,
    ) -> impl FnOnce() -> Result<u64, String> + 'a {
        move || {
            reads.set(reads.get() + 1);
            std::fs::metadata(path)
                .map(|m| m.len())
                .map_err(|e| e.to_string())
        }
    }

    #[test]
    fn a_file_is_read_once_until_it_is_replaced() {
        let dir = folder("replaced");
        let photo = dir.join("a.RAF");
        std::fs::write(&photo, b"old body").unwrap();
        let cache = StampedCache::new(4);
        let reads = Cell::new(0);
        assert_eq!(cache.get_or_read(&photo, length(&photo, &reads)), Ok(8));
        assert_eq!(cache.get_or_read(&photo, length(&photo, &reads)), Ok(8));
        assert_eq!(reads.get(), 1, "kept, not read again");

        // Another file saved at the same path.
        std::fs::write(&photo, b"a new body, longer").unwrap();
        assert_eq!(cache.get_or_read(&photo, length(&photo, &reads)), Ok(18));
        assert_eq!(reads.get(), 2, "the new file is read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn at_most_the_bound_are_kept_the_least_recently_used_dropped() {
        let dir = folder("bound");
        let paths: Vec<_> = (0..3)
            .map(|i| {
                let p = dir.join(format!("{i}.NEF"));
                std::fs::write(&p, vec![0u8; i + 1]).unwrap();
                p
            })
            .collect();
        let cache = StampedCache::new(2);
        let reads = Cell::new(0);
        cache
            .get_or_read(&paths[0], length(&paths[0], &reads))
            .unwrap();
        cache
            .get_or_read(&paths[1], length(&paths[1], &reads))
            .unwrap();
        // 0 is used again, so 1 is the least recently used when 2 comes.
        cache
            .get_or_read(&paths[0], length(&paths[0], &reads))
            .unwrap();
        cache
            .get_or_read(&paths[2], length(&paths[2], &reads))
            .unwrap();
        assert_eq!((cache.len(), reads.get()), (2, 3));
        cache
            .get_or_read(&paths[0], length(&paths[0], &reads))
            .unwrap();
        assert_eq!(reads.get(), 3, "0 was kept");
        cache
            .get_or_read(&paths[1], length(&paths[1], &reads))
            .unwrap();
        assert_eq!(reads.get(), 4, "1 was dropped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_read_and_a_missing_file_are_not_kept() {
        let dir = folder("failed");
        let photo = dir.join("busy.CR3");
        std::fs::write(&photo, b"x").unwrap();
        let cache: StampedCache<u64> = StampedCache::new(4);
        assert!(cache.get_or_read(&photo, || Err("busy".into())).is_err());
        assert!(
            cache
                .get_or_read(&dir.join("gone.CR3"), || Err("missing".into()))
                .is_err()
        );
        assert_eq!(cache.len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
