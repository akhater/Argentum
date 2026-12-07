//! Numbers in the C locale, whatever the user's language.
//!
//! RapidRAW fd48c2dc: src-tauri/src/lib.rs (`force_c_numeric_locale`). On Linux the window toolkit
//! calls `setlocale(LC_ALL, "")`, so a decimal-comma locale (de_DE, fr_FR, ...) reaches the C
//! library's number parsing, and ONNX Runtime then misreads the floats in its models: the AI sky,
//! subject, face and text masks break. Setting `LC_NUMERIC=C` before anything starts keeps the
//! user's language for everything else. `LC_ALL` would override it, so its value moves to `LANG`.
//!
//! Only where the toolkit sets the process locale from the environment: Windows and macOS leave the
//! C library in the "C" locale, so nothing changes there.

use std::ffi::OsString;

#[derive(Debug, PartialEq)]
pub enum EnvChange {
    Set(&'static str, OsString),
    Remove(&'static str),
}

/// What to change in the environment, given the current `LC_ALL`.
pub fn changes(lc_all: Option<OsString>) -> Vec<EnvChange> {
    let mut out = Vec::new();
    if let Some(all) = lc_all.filter(|v| !v.is_empty()) {
        out.push(EnvChange::Set("LANG", all));
        out.push(EnvChange::Remove("LC_ALL"));
    }
    out.push(EnvChange::Set("LC_NUMERIC", OsString::from("C")));
    out
}

/// Applies `changes` to this process. Call first thing in `run`, before any thread starts.
pub fn force() {
    if !cfg!(all(unix, not(target_os = "macos"))) {
        return;
    }
    for change in changes(std::env::var_os("LC_ALL")) {
        // SAFETY: called at the very start of `run`, before the app starts any thread, so nothing
        // reads the environment while it changes.
        unsafe {
            match change {
                EnvChange::Set(key, value) => std::env::set_var(key, value),
                EnvChange::Remove(key) => std::env::remove_var(key),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EnvChange, changes};
    use std::ffi::OsString;

    #[test]
    fn numbers_use_the_c_locale() {
        assert_eq!(
            changes(None),
            vec![EnvChange::Set("LC_NUMERIC", OsString::from("C"))]
        );
    }

    #[test]
    fn lc_all_moves_to_lang_so_lc_numeric_counts() {
        assert_eq!(
            changes(Some(OsString::from("de_DE.UTF-8"))),
            vec![
                EnvChange::Set("LANG", OsString::from("de_DE.UTF-8")),
                EnvChange::Remove("LC_ALL"),
                EnvChange::Set("LC_NUMERIC", OsString::from("C")),
            ]
        );
    }

    #[test]
    fn an_empty_lc_all_is_left_alone() {
        assert_eq!(
            changes(Some(OsString::new())),
            vec![EnvChange::Set("LC_NUMERIC", OsString::from("C"))]
        );
    }
}
