//! Builds the main window, recovering when a run that died still holds the WebView2 profile.
//! Ours: neither RapidRAW nor RAWmakase handles this.
//!
//! When Argentum is killed or crashes, its `msedgewebview2.exe` processes can live on and keep
//! the profile folder (`<app local data>\EBWebView`) locked. The next start then failed to build
//! its window with HRESULT 0x800700AA, "The requested resource is in use", and showed the crash
//! box. By the time the window is built, the single-instance plugin has already handed a second
//! start to a live Argentum, so a WebView2 process on our own profile here belongs to a run that
//! is gone: it is closed, and the window is built again.

use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tries at building the window before the error is final.
pub const ATTEMPTS: u32 = 5;
/// Pause after closing leftovers, so Windows releases the folder.
pub const WAIT: Duration = Duration::from_millis(500);

/// The WebView2 profile folder of the app whose local data folder is `app_local_data`.
pub fn profile_dir(app_local_data: &Path) -> PathBuf {
    app_local_data.join("EBWebView")
}

/// True when a window-build error is WebView2's profile being held by another process.
pub fn is_profile_in_use(error_debug: &str) -> bool {
    let error = error_debug.to_ascii_lowercase();
    error.contains("0x800700aa") || error.contains("requested resource is in use")
}

/// True when a process named `name` with command line `cmdline` is WebView2 running on `profile`.
/// Only a full path matches: a bare "EBWebView" (no data folder found) would match other apps.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn uses_profile(name: &str, cmdline: &str, profile: &Path) -> bool {
    if !profile.is_absolute() {
        return false;
    }
    let profile = profile.to_string_lossy().to_ascii_lowercase();
    name.eq_ignore_ascii_case("msedgewebview2.exe")
        && cmdline
            .to_ascii_lowercase()
            .match_indices(&profile)
            // The folder itself, not a longer one that starts with it.
            .any(|(at, _)| {
                !cmdline[at + profile.len()..]
                    .starts_with(|c: char| c.is_alphanumeric() || c == '.')
            })
}

/// Builds with `build`; while it fails because the profile is in use, closes the leftover
/// WebView2 processes on `profile` with `close_leftovers` and tries again, up to [`ATTEMPTS`].
pub fn build_with_recovery<T, E: Debug>(
    profile: &Path,
    mut build: impl FnMut() -> Result<T, E>,
    mut close_leftovers: impl FnMut(&Path) -> usize,
    wait: Duration,
) -> Result<T, E> {
    let mut attempt = 1;
    loop {
        match build() {
            Err(error) if attempt < ATTEMPTS && is_profile_in_use(&format!("{error:?}")) => {
                let closed = close_leftovers(profile);
                log::warn!(
                    "WebView2 profile {} is in use (attempt {attempt}): closed {closed} leftover WebView2 process(es), building the window again",
                    profile.display()
                );
                std::thread::sleep(wait);
                attempt += 1;
            }
            result => return result,
        }
    }
}

/// Closes every WebView2 process running on `profile`; returns how many were closed.
#[cfg(windows)]
pub fn close_leftovers(profile: &Path) -> usize {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    system
        .processes()
        .values()
        .filter(|process| {
            let cmdline = process
                .cmd()
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            uses_profile(&process.name().to_string_lossy(), &cmdline, profile)
        })
        .filter(|process| process.kill())
        .count()
}

/// Only WebView2 on Windows locks its profile this way.
#[cfg(not(windows))]
pub fn close_leftovers(_profile: &Path) -> usize {
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The error 26.49.2 showed, as `expect` printed it.
    const IN_USE: &str = r#"Runtime(CreateWebview(WebView2Error(WindowsError(Error { code: HRESULT(0x800700AA), message: "The requested resource is in use." }))))"#;
    const PROFILE: &str = r"C:\Users\someone\AppData\Local\co.argentum.editor\EBWebView";

    #[test]
    fn the_in_use_error_is_recognised_and_others_are_not() {
        assert!(is_profile_in_use(IN_USE));
        assert!(is_profile_in_use("hresult(0x800700aa)"));
        assert!(!is_profile_in_use(
            r#"Runtime(CreateWebview(WebView2Error(WindowsError(Error { code: HRESULT(0x80070005), message: "Access is denied." }))))"#
        ));
    }

    // Windows paths: only absolute, and only joined with ``, on Windows.
    #[cfg(windows)]
    #[test]
    fn only_webview2_on_this_exact_profile_matches() {
        let profile = Path::new(PROFILE);
        let ours = format!(
            r#""msedgewebview2.exe" --embedded-browser-webview=1 --user-data-dir="{PROFILE}" --type=renderer"#
        );
        assert!(uses_profile("msedgewebview2.exe", &ours, profile));
        assert!(uses_profile(
            "MSEDGEWEBVIEW2.EXE",
            &ours.to_uppercase(),
            profile
        ));
        // Another app, or a test profile whose name starts with ours.
        let other =
            r#"--user-data-dir="C:\Users\someone\AppData\Local\co.argentum.editor.test\EBWebView""#;
        assert!(!uses_profile("msedgewebview2.exe", other, profile));
        let longer = format!(r#"--user-data-dir="{PROFILE}2""#);
        assert!(!uses_profile("msedgewebview2.exe", &longer, profile));
        // Not WebView2, even with the path on its command line.
        assert!(!uses_profile("Argentum.exe", &ours, profile));
        assert!(!uses_profile("msedgewebview2.exe", &ours, Path::new("")));
        // No data folder: the bare folder name must never match another app's WebView2.
        assert!(!uses_profile(
            "msedgewebview2.exe",
            &ours,
            &profile_dir(Path::new(""))
        ));
    }

    #[test]
    fn an_in_use_profile_is_cleared_and_the_window_built() {
        let tries = Cell::new(0);
        let closes = Cell::new(0);
        let result: Result<&str, String> = build_with_recovery(
            Path::new(PROFILE),
            || {
                tries.set(tries.get() + 1);
                if tries.get() < 3 {
                    Err(IN_USE.to_string())
                } else {
                    Ok("window")
                }
            },
            |_| {
                closes.set(closes.get() + 1);
                4
            },
            Duration::ZERO,
        );
        assert_eq!(result, Ok("window"));
        assert_eq!((tries.get(), closes.get()), (3, 2));
    }

    #[test]
    fn any_other_error_is_returned_at_once() {
        let closes = Cell::new(0);
        let result: Result<(), String> = build_with_recovery(
            Path::new(PROFILE),
            || Err("Access is denied.".to_string()),
            |_| {
                closes.set(closes.get() + 1);
                0
            },
            Duration::ZERO,
        );
        assert_eq!(result, Err("Access is denied.".to_string()));
        assert_eq!(closes.get(), 0);
    }

    #[test]
    fn a_profile_that_stays_in_use_gives_up_after_the_last_attempt() {
        let tries = Cell::new(0);
        let result: Result<(), String> = build_with_recovery(
            Path::new(PROFILE),
            || {
                tries.set(tries.get() + 1);
                Err(IN_USE.to_string())
            },
            |_| 0,
            Duration::ZERO,
        );
        assert!(result.is_err());
        assert_eq!(tries.get(), ATTEMPTS);
    }

    #[cfg(windows)]
    #[test]
    fn the_profile_is_ebwebview_under_the_local_data_folder() {
        assert_eq!(
            profile_dir(Path::new(
                r"C:\Users\someone\AppData\Local\co.argentum.editor"
            )),
            Path::new(PROFILE)
        );
    }
}
