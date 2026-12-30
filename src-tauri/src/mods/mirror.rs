//! Our own copies of every file Argentum downloads. Ours.
//!
//! Each file Argentum fetches, at build time or in the app, was published on
//! someone else's server: when that server goes, the build or the feature goes
//! with it. So each is also kept, byte for byte and under its published name,
//! in two places of our own: the Hugging Face repository
//! `akhater77/argentum-models`, and a release of the GitHub repository
//! `akhater/argentum-models`. Both have the same folders, and both say where
//! every file came from and its licence.
//!
//! The app tries Hugging Face, then GitHub, then the original address
//! (`model_catalog::File::urls`). The build tries GitHub first
//! (`build_ort::Runtime::urls`): every CI job downloads there, and Hugging Face
//! limits downloads per address, which CI machines share. All are checked
//! against the same pinned SHA-256, so none can hand over anything else.
//!
//! ADDING A FILE
//!
//! Upload it to both, then set the commit in `hugging_face!` to the upload's:
//! a pinned commit goes on serving the files an older Argentum asks for,
//! whatever is changed there later. Never rename or remove an asset of a
//! GitHub release, for the same reason.
//!
//! `build.rs` includes this file with `#[path]` too, so the addresses are
//! written here once for the build and the app.
//!
//! Its test keeps `download-addresses.tsv` (beside `Cargo.toml`): every address
//! the build and the app download from, with the file's checksum, which `npm
//! run check:downloads` asks each week whether it still serves that file.

/// Our Hugging Face copies: `hugging_face!()` is every folder's parent,
/// `hugging_face!(folder)` one folder, `hugging_face!(folder, file)` one file.
macro_rules! hugging_face {
    () => {
        "https://huggingface.co/akhater77/argentum-models/resolve/99f055960493048dadbbd3d83a082e8cfb88d3b8/"
    };
    ($folder:literal $(, $file:literal)?) => {
        concat!(hugging_face!(), $folder, "/" $(, $file)?)
    };
}
pub(crate) use hugging_face;

/// Our GitHub copies, a release for each folder: the same three forms.
macro_rules! github {
    () => {
        "https://github.com/akhater/argentum-models/releases/download/"
    };
    ($folder:literal $(, $file:literal)?) => {
        concat!(github!(), $folder, "/" $(, $file)?)
    };
}
pub(crate) use github;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{build_ort, gpu_runtime, model_catalog};

    /// Every address Argentum downloads from, for `npm run check:downloads`
    /// (scripts/check-downloads.mjs), beside `Cargo.toml`.
    const LIST: &str = "download-addresses.tsv";

    /// `name<TAB>address<TAB>SHA-256` for every address, each file's in the order tried:
    /// the build's ONNX Runtime, the DirectML package, every catalogued model.
    fn every_address() -> Vec<String> {
        let mut lines = Vec::new();
        for runtime in build_ort::RUNTIMES {
            for url in runtime.urls() {
                lines.push(format!("{}\t{url}\t{}", runtime.file, runtime.sha256));
            }
        }
        let files = std::iter::once(gpu_runtime::PACKAGE).chain(
            model_catalog::CATALOGUE
                .iter()
                .flat_map(|m| m.stored.files()),
        );
        for file in files {
            for url in file.urls() {
                let line = format!("{}\t{url}\t{}", file.name, file.sha256);
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
        lines
    }

    /// The check asks the addresses the build and the app use, never a copy
    /// kept by hand: the committed list is the one these lists make. When it
    /// differs it is rewritten here, and this fails until that is committed.
    #[test]
    fn the_address_list_is_current() {
        let made = format!(
            "# Every address Argentum downloads from, written by a test in src/mods/mirror.rs.\n{}\n",
            every_address().join("\n")
        );
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(LIST);
        let committed = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        if committed != made {
            std::fs::write(&path, made).expect("write the address list");
            panic!("{LIST} was out of date and has been rewritten: commit it");
        }
    }
}
