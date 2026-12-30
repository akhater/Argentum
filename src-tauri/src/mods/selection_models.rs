//! The selection models' files: where they live, whether they are all there,
//! and fetching the ones that are not.
//!
//! They live in the app's model folder under `rawmakase-selection/`, all five
//! in one folder because RAWmakase's loader reads them from one
//! (rm_selection `Subject::load_with`). A copy already on the disk can be
//! hard-linked there, and then nothing is fetched.
//!
//! Fetching follows RAWmakase's installer (src/app/subject_mask/models.rs @
//! 7c3c81a): nothing downloads unless asked, and the size is given first. Every
//! file comes from our two copies first (`mirror`), then from the two addresses
//! RAWmakase's own list gives it: its mirror and the original repository. The download itself is `model_download`'s, shared with
//! Settings > General > AI Models, where these five are the "Selection masks"
//! entry (`model_catalog::SELECTION`): each file is written beside its final
//! name and moved into place only once its SHA-256 matches. Not yet taken from
//! RAWmakase: resuming a half-finished file, and the lock between two running
//! copies of the app.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use rm_selection::manifest::all_files;
use tauri::AppHandle;

use super::mirror::{github, hugging_face};
use super::model_catalog::{File, SELECTION};
use super::model_download::{self, Progress, Status, fetch_missing};

/// Their folder inside the models folder.
pub const FOLDER: &str = "rawmakase-selection";

/// Where the five files live.
pub fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::model_manager::models_dir(app)?.join(FOLDER))
}

/// Made once from RAWmakase's list, so a file it adds gets our addresses with it.
static FILES: LazyLock<Vec<File>> = LazyLock::new(|| {
    let ours = |folder: &str, name: &str| -> &'static str { format!("{folder}{name}").leak() };
    all_files()
        .into_iter()
        .map(|f| File {
            name: f.name,
            ours: [
                ours(hugging_face!("selection-v1"), f.name),
                ours(github!("selection-v1"), f.name),
            ],
            originals: Vec::leak(vec![f.url, f.fallback]),
            sha256: f.sha256,
            bytes: f.size_bytes,
        })
        .collect()
});

/// The five, as the catalogue and the downloader describe a file.
pub fn files() -> Vec<File> {
    FILES.clone()
}

/// Whether the models are there, and how much is left to fetch. By size
/// alone: cheap enough to ask before every selection.
pub fn status(dir: &Path) -> Status {
    model_download::status(dir, &files())
}

/// The folder last found whole (`model_download::verify`).
static VERIFIED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Every file there and every checksum right.
pub fn verify(dir: &Path) -> Result<(), String> {
    model_download::verify(dir, &files(), &VERIFIED)
}

/// Fetch whatever is missing or wrong, then check all five.
pub async fn download(dir: &Path, progress: impl Fn(&Progress)) -> Result<(), String> {
    fetch_missing(dir, SELECTION, &files(), progress).await?;
    *VERIFIED.lock().map_err(|e| e.to_string())? = None;
    verify(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rm_selection::manifest::total_bytes;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ag-selection-models-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An empty folder lacks everything; the size is RAWmakase's 271 MB.
    #[test]
    fn an_empty_folder_needs_every_file() {
        let dir = scratch("empty");
        let status = status(&dir);
        assert!(!status.installed);
        assert_eq!(status.missing_bytes, total_bytes());
        assert_eq!(status.total_bytes, 184_115_050 + 86_559_030);
        assert!(verify(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file of the right size with the wrong bytes is not taken as installed.
    /// The smallest file is enough to show it, without writing 271 MB.
    #[test]
    fn the_right_size_with_the_wrong_bytes_fails_the_check() {
        let dir = scratch("wrong");
        let first = all_files()[0];
        let f = std::fs::File::create(dir.join(first.name)).unwrap();
        f.set_len(first.size_bytes).unwrap();
        drop(f);
        assert_eq!(status(&dir).missing_bytes, total_bytes() - first.size_bytes);
        let err = verify(&dir).unwrap_err();
        assert!(err.contains("checksum"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
