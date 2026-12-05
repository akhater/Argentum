//! Builds the main window, recovering when its webview profile is held at start.
//! Ours: neither RapidRAW nor RAWmakase handles this.
//!
//! When Argentum is killed or crashes, the webview's helper processes can live on and keep its
//! profile folder locked; a brand-new profile can also be held for a moment. The next start then
//! failed to build its window ("The requested resource is in use", HRESULT 0x800700AA, seen with
//! WebView2) and showed the crash box. Now, on every platform, an error that says the profile is
//! busy is retried; before each retry, any leftover process started on Argentum's own profile
//! folder is closed. By the time the window is built, the single-instance plugin has already
//! handed a second start to a live Argentum, so such a process belongs to a run that is gone.

use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tries at building the window before the error is final.
pub const ATTEMPTS: u32 = 5;
/// Pause after closing leftovers, so the system releases the folder.
pub const WAIT: Duration = Duration::from_millis(500);

/// The webview profile folder of the app whose local data folder is `app_local_data`
/// (Tauri's default; on systems whose webview keeps no folder there, nothing ever names it).
pub fn profile_dir(app_local_data: &Path) -> PathBuf {
    app_local_data.join("EBWebView")
}

/// True when a window-build error says the webview profile is held by another process.
pub fn is_profile_in_use(error_debug: &str) -> bool {
    let error = error_debug.to_ascii_lowercase();
    [
        "0x800700aa",
        "requested resource is in use",
        "being used by another process",
        "resource busy",
    ]
    .iter()
    .any(|sign| error.contains(sign))
}

/// True when the command line `cmdline` starts a process on the profile folder `profile`
/// (`--user-data-dir=<profile>`, quoted or not). Only a full path matches: a bare folder
/// name (no data folder found) could otherwise match another app's processes.
pub fn uses_profile(cmdline: &str, profile: &Path) -> bool {
    if !profile.is_absolute() {
        return false;
    }
    let profile = profile.to_string_lossy().to_lowercase();
    let cmdline = cmdline.to_lowercase();
    ["--user-data-dir=", "--user-data-dir=\""]
        .iter()
        .any(|flag| {
            let wanted = format!("{flag}{profile}");
            cmdline.match_indices(&wanted).any(|(at, _)| {
                // The folder itself, not a longer one that starts with it.
                !cmdline[at + wanted.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '.')
            })
        })
}

/// Builds with `build`; while it fails because the profile is busy, closes the leftover
/// processes on `profile` with `close_leftovers` and tries again, up to [`ATTEMPTS`].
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
                    "Webview profile {} is in use (attempt {attempt}): closed {closed} leftover process(es), building the window again",
                    profile.display()
                );
                std::thread::sleep(wait);
                attempt += 1;
            }
            result => return result,
        }
    }
}

/// Closes every other process started on `profile`; returns how many were closed.
pub fn close_leftovers(profile: &Path) -> usize {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let me = sysinfo::Pid::from_u32(std::process::id());
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    system
        .processes()
        .values()
        .filter(|process| process.pid() != me)
        .filter(|process| {
            let cmdline = process
                .cmd()
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            uses_profile(&cmdline, profile)
        })
        .filter(|process| process.kill())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The error 26.49.2 showed, as `expect` printed it.
    const IN_USE: &str = r#"Runtime(CreateWebview(WebView2Error(WindowsError(Error { code: HRESULT(0x800700AA), message: "The requested resource is in use." }))))"#;

    /// An absolute profile folder on whatever system runs the test.
    fn profile_of(app: &str) -> PathBuf {
        profile_dir(&std::env::temp_dir().join(app))
    }

    #[test]
    fn a_busy_profile_is_recognised_and_other_errors_are_not() {
        assert!(is_profile_in_use(IN_USE));
        assert!(is_profile_in_use("hresult(0x800700aa)"));
        assert!(is_profile_in_use(
            "Os { code: 16, kind: ResourceBusy, message: \"Device or resource busy\" }"
        ));
        assert!(!is_profile_in_use(
            r#"Runtime(CreateWebview(WebView2Error(WindowsError(Error { code: HRESULT(0x80070005), message: "Access is denied." }))))"#
        ));
    }

    #[test]
    fn only_a_process_on_this_exact_profile_matches() {
        let profile = profile_of("co.argentum.editor");
        let path = profile.display();
        let quoted = format!(
            r#""msedgewebview2.exe" --embedded-browser-webview=1 --user-data-dir="{path}" --type=renderer"#
        );
        let bare = format!("msedgewebview2.exe --user-data-dir={path} --type=gpu-process");
        assert!(uses_profile(&quoted, &profile));
        assert!(uses_profile(&bare, &profile));
        assert!(uses_profile(&quoted.to_uppercase(), &profile));
        // Another app, a profile whose name starts with ours, or the path not as the profile.
        let test_profile = format!(
            "--user-data-dir={}",
            profile_of("co.argentum.editor.test").display()
        );
        assert!(!uses_profile(&test_profile, &profile));
        assert!(!uses_profile(&format!("--user-data-dir={path}2"), &profile));
        assert!(!uses_profile(&format!("notepad {path}"), &profile));
        // No data folder: a bare folder name never matches.
        assert!(!uses_profile(&quoted, &profile_dir(Path::new(""))));
    }

    #[test]
    fn a_busy_profile_is_cleared_and_the_window_built() {
        let tries = Cell::new(0);
        let closes = Cell::new(0);
        let result: Result<&str, String> = build_with_recovery(
            &profile_of("co.argentum.editor"),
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
            &profile_of("co.argentum.editor"),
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
    fn a_profile_that_stays_busy_gives_up_after_the_last_attempt() {
        let tries = Cell::new(0);
        let result: Result<(), String> = build_with_recovery(
            &profile_of("co.argentum.editor"),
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

    #[test]
    fn nothing_is_closed_when_no_process_uses_the_profile() {
        // Nothing runs on a profile no process was started on: nothing is closed.
        assert_eq!(
            close_leftovers(&profile_of("co.argentum.editor.no-such-test-app")),
            0
        );
    }
}
