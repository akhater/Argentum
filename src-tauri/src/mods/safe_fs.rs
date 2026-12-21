//! Writing beside a photo without following a link. Ours.
//!
//! A photo folder can come from somewhere else: an extracted archive, a shared
//! or synced folder. It can hold a symbolic link (or, on Windows, a junction or
//! another reparse point) named like one of the files we write beside a photo:
//! a sidecar, an XMP, a look file, a backup. `fs::copy` and `fs::write` open
//! their target with create-and-truncate and follow such a link, so the file the
//! link points to, anywhere the user can write, ends up with our bytes. And a
//! read through a link copies what it points to into the folder.
//!
//! So a file we create next to a photo is created new (`create_new`, which
//! refuses anything already there, a link included, and never follows one), and
//! a file we carry from beside a photo is not carried when it is a link.
//! `exists()` follows links; a dangling one reads as absent, so "is the name
//! free" is asked with `taken`, which does not.
//!
//! Every function here works the same on every OS; what counts as a link is
//! what `std` calls one (on Windows that is a symbolic link or a junction; a
//! OneDrive placeholder is a file and is left alone).

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Why a file next to a photo was not read or written.
#[derive(Debug)]
pub enum SafeFsError {
    /// The path is a link, and a link is not followed.
    Link(PathBuf),
    /// Something is already at the path of a file that must be new.
    Taken(PathBuf),
    Io(io::Error),
}

impl fmt::Display for SafeFsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Link(path) => write!(
                f,
                "{} is a link; links beside a photo are not followed",
                path.display()
            ),
            Self::Taken(path) => write!(f, "{} already exists", path.display()),
            Self::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SafeFsError {}

impl From<io::Error> for SafeFsError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<SafeFsError> for String {
    fn from(e: SafeFsError) -> Self {
        e.to_string()
    }
}

/// The most a sidecar (`.agdata`) is read: far more than any edit holds. A larger
/// file is read as one that cannot be read, never into memory.
pub const MAX_SIDECAR_BYTES: u64 = 1024 * 1024 * 1024;

/// The most an external `.xmp` is read (the embedded-packet scan stops at the same size).
pub const MAX_XMP_BYTES: u64 = 16 * 1024 * 1024;

/// The bytes of `path`, or an `InvalidData` error when there are more than `cap`.
/// Never reads more than `cap` + 1 bytes, whatever the file is (a device, a huge file).
pub fn read_capped(path: &Path, cap: u64) -> io::Result<Vec<u8>> {
    use io::Read;
    let mut bytes = Vec::new();
    File::open(path)?.take(cap + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > cap {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is larger than {cap} bytes", path.display()),
        ));
    }
    Ok(bytes)
}

/// [`read_capped`] as text; bytes that are not UTF-8 are `InvalidData` as in `fs::read_to_string`.
pub fn read_to_string_capped(path: &Path, cap: u64) -> io::Result<String> {
    String::from_utf8(read_capped(path, cap)?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Whether `path` is itself a link (not what it points to).
pub fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Whether anything is at `path`, a dangling link included.
pub fn taken(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Whether `path` is a regular file and not a link: a file that is safe to
/// read as ours and to carry along with its photo.
pub fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

/// A new file at `path`: refused when anything is there, a link included.
pub fn create_new(path: &Path) -> Result<File, SafeFsError> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                SafeFsError::Taken(path.to_path_buf())
            } else {
                SafeFsError::Io(e)
            }
        })
}

/// `fs::copy` to a file that must be new. The copy keeps the source's
/// permissions and modified time, as `fs::copy` does, and is removed again when it fails
/// part-way.
pub fn copy_new(from: &Path, to: &Path) -> Result<u64, SafeFsError> {
    let mut source = File::open(from)?;
    let meta = source.metadata()?;
    let permissions = meta.permissions();
    let mut dest = create_new(to)?;
    let copied = io::copy(&mut source, &mut dest).and_then(|n| {
        // `fs::copy` keeps the modified time, and so does this: a duplicate
        // sorts by date where its photo does. (Alternate data streams, which
        // `CopyFileEx` also carries on Windows, are not copied.)
        if let Ok(modified) = meta.modified() {
            dest.set_modified(modified)?;
        }
        dest.sync_all()?;
        Ok(n)
    });
    drop(dest);
    match copied {
        Ok(n) => {
            let _ = fs::set_permissions(to, permissions);
            Ok(n)
        }
        Err(e) => {
            let _ = fs::remove_file(to);
            Err(e.into())
        }
    }
}

/// Copy a file that is carried along with its photo, to a name that must be
/// free. A source that is a link is refused.
pub fn carry_new(from: &Path, to: &Path) -> Result<u64, SafeFsError> {
    if is_link(from) {
        return Err(SafeFsError::Link(from.to_path_buf()));
    }
    copy_new(from, to)
}

/// Write `bytes` to `path` as a new file, replacing a file already there. What
/// is there is removed first, and when it is a link it is the link that goes,
/// not the file it points to; the write itself is `create_new`.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), SafeFsError> {
    use io::Write;
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let mut file = create_new(path)?;
    if let Err(e) = file.write_all(bytes) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link to `target` at `link`; `false` where the OS refuses to make one
    /// (Windows without developer mode or the privilege).
    fn link(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, link);
        made.is_ok()
    }

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn a_plain_file_is_not_a_link() {
        let d = dir();
        let file = d.path().join("a.xmp");
        fs::write(&file, "x").unwrap();
        assert!(!is_link(&file));
        assert!(is_regular_file(&file));
        assert!(taken(&file));
        assert!(!taken(&d.path().join("nothing")));
    }

    #[test]
    fn a_dangling_link_is_taken_and_not_followed() {
        let d = dir();
        let outside = d.path().join("outside.txt");
        let planted = d.path().join("IMG_copy.CR2.agdata");
        if !link(&outside, &planted) {
            return;
        }
        assert!(!planted.exists(), "exists() follows the link");
        assert!(taken(&planted));
        assert!(is_link(&planted));
        assert!(!is_regular_file(&planted));
    }

    #[test]
    fn copy_new_does_not_write_through_a_link() {
        let d = dir();
        let source = d.path().join("a.agdata");
        let outside = d.path().join("outside.txt");
        let planted = d.path().join("b.agdata");
        fs::write(&source, "sidecar").unwrap();
        if !link(&outside, &planted) {
            return;
        }
        let err = copy_new(&source, &planted).unwrap_err();
        assert!(matches!(err, SafeFsError::Taken(_)), "{err}");
        assert!(!outside.exists(), "the link's target was created");
    }

    #[test]
    fn copy_new_refuses_a_file_that_is_there() {
        let d = dir();
        let source = d.path().join("a");
        let dest = d.path().join("b");
        fs::write(&source, "new").unwrap();
        fs::write(&dest, "old").unwrap();
        assert!(matches!(
            copy_new(&source, &dest),
            Err(SafeFsError::Taken(_))
        ));
        assert_eq!(fs::read_to_string(&dest).unwrap(), "old");
    }

    #[test]
    fn copy_new_keeps_the_modified_time() {
        let d = dir();
        let source = d.path().join("a");
        let dest = d.path().join("b");
        fs::write(&source, "bytes").unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_300_000_000);
        File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_modified(old)
            .unwrap();
        copy_new(&source, &dest).unwrap();
        assert_eq!(fs::metadata(&dest).unwrap().modified().unwrap(), old);
    }

    #[test]
    fn a_read_over_the_cap_is_refused_without_reading_it_all() {
        let d = dir();
        let file = d.path().join("big");
        fs::write(&file, vec![b'a'; 11]).unwrap();
        let error = read_capped(&file, 10).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(read_capped(&file, 11).unwrap().len(), 11);
        assert_eq!(read_to_string_capped(&file, 11).unwrap(), "a".repeat(11));
        fs::write(&file, [0xff, 0xfe]).unwrap();
        assert_eq!(
            read_to_string_capped(&file, 10).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            read_capped(&d.path().join("none"), 10).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn copy_new_copies() {
        let d = dir();
        let source = d.path().join("a");
        let dest = d.path().join("b");
        fs::write(&source, "bytes").unwrap();
        assert_eq!(copy_new(&source, &dest).unwrap(), 5);
        assert_eq!(fs::read_to_string(&dest).unwrap(), "bytes");
    }

    #[test]
    fn carry_new_refuses_a_linked_source() {
        let d = dir();
        let secret = d.path().join("secret.txt");
        let shared = d.path().join("IMG.xmp");
        fs::write(&secret, "private").unwrap();
        if !link(&secret, &shared) {
            return;
        }
        let dest = d.path().join("new.xmp");
        let err = carry_new(&shared, &dest).unwrap_err();
        assert!(matches!(err, SafeFsError::Link(_)), "{err}");
        assert!(!dest.exists(), "the link's target was copied");
    }

    #[test]
    fn write_replacing_replaces_the_link_not_its_target() {
        let d = dir();
        let victim = d.path().join("profile");
        let backup = d.path().join("IMG.agdata.bak");
        fs::write(&victim, "mine").unwrap();
        if !link(&victim, &backup) {
            return;
        }
        write_replacing(&backup, b"damaged sidecar").unwrap();
        assert_eq!(fs::read_to_string(&victim).unwrap(), "mine");
        assert!(!is_link(&backup));
        assert_eq!(fs::read_to_string(&backup).unwrap(), "damaged sidecar");
    }

    #[test]
    fn write_replacing_replaces_a_plain_file() {
        let d = dir();
        let backup = d.path().join("x.bak");
        fs::write(&backup, "old").unwrap();
        write_replacing(&backup, b"new").unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), "new");
    }
}
