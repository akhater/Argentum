//! How the last session ended, for when the window goes without a word. Ours.
//!
//! WHY
//!
//! 26.49.4's window vanished mid-session and left nothing: no panic in `crash.log`, no crash
//! report from the system, and `app.log` was emptied by the next launch. None of the ways out of
//! the app wrote a line, so a close could not be told from the process being ended from outside.
//!
//! WHAT IS KEPT
//!
//! `sessions.log` beside `app.log`: a line when the editor starts, and one for each step on the
//! way out, appended as it happens (a written line survives the process being killed right
//! after). The next launch reads the last session; when no line says it exited, the launch says
//! so in `app.log` and here. That session's own log is kept as `app.previous.log`
//! (`lib.rs`, `setup_logging`), so its last lines say what it was doing.
//!
//! READING IT
//!
//! - `close requested` ... `exited`: closed - the title bar, Alt+F4, the taskbar, or another
//!   program asking the window to close.
//! - `window destroyed` without `close requested`: the page or the system destroyed the window.
//! - `exited` without `exit requested`: the system ended the session (shutdown, sign-out, an
//!   installer closing apps through Restart Manager); tao exits on `WM_ENDSESSION` by itself.
//! - nothing after `started`: no code of ours ran on the way out. The process was ended by a
//!   driver or another program; a panic would be in `crash.log`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const FILE: &str = "sessions.log";
const STARTED: &str = "started";
const EXITED: &str = "exited";

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Starts this session's record in `log_dir`, after saying in `app.log` how the last one ended
/// if it did not exit. `about` goes on the start line (the version, the GPU backend).
pub fn begin(log_dir: &Path, about: &str) {
    let path = log_dir.join(FILE);
    if let Some(start) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| unfinished(&text).map(str::to_string))
    {
        let note = format!(
            "The previous session ({start}) ended without exiting: no close, no exit ran. \
             The process was ended from outside or by a driver; its log is app.previous.log, \
             and a panic would be in crash.log."
        );
        log::warn!("{note}");
        write(&path, &format!("{} {note}", now()));
    }
    let _ = PATH.set(path.clone());
    write(
        &path,
        &format!(
            "{} {STARTED}: Argentum {} ({} {}), pid {}, {about}",
            now(),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::process::id(),
        ),
    );
}

/// Records a step on the way out, in `sessions.log` and `app.log`. Nothing before `begin`
/// (a headless export keeps no record).
pub fn note(step: &str) {
    if let Some(path) = PATH.get() {
        log::info!("[exit] {step}");
        write(path, &format!("{} {step}", now()));
    }
}

/// Records the exit itself, last thing before the process ends with `code`.
pub fn exited(code: i32) {
    note(&format!("{EXITED}, code {code}"));
}

/// The start line of the last session in `text` when no line after it says it exited.
fn unfinished(text: &str) -> Option<&str> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().rposition(|line| is_step(line, STARTED))?;
    let exited = lines[start + 1..].iter().any(|line| is_step(line, EXITED));
    (!exited).then(|| lines[start])
}

/// Whether `line` (time, then the step) records `step`.
fn is_step(line: &str, step: &str) -> bool {
    line.split_once(' ')
        .is_some_and(|(_, rest)| rest.starts_with(step))
}

fn now() -> String {
    chrono::Local::now().to_rfc3339()
}

fn write(path: &Path, line: &str) {
    // Nothing to report a failure to: the log may be what failed.
    let _ = super::crash_log::append(path, &format!("{line}\n"));
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str =
        "2026-12-06T20:50:59+02:00 started: Argentum 26.49.4 (windows x86_64), pid 1, backend gl";

    #[test]
    fn a_session_that_exited_is_finished() {
        let text = format!(
            "{START}\n2026-12-06T20:52:00+02:00 close requested\n\
             2026-12-06T20:52:00+02:00 exit requested, code 0\n\
             2026-12-06T20:52:00+02:00 exited, code 0\n"
        );
        assert_eq!(unfinished(&text), None);
    }

    #[test]
    fn a_session_with_nothing_after_its_start_is_unfinished() {
        assert_eq!(unfinished(&format!("{START}\n")), Some(START));
        // Steps that are not the exit itself do not finish it.
        let text = format!("{START}\n2026-12-06T20:52:00+02:00 close requested\n");
        assert_eq!(unfinished(&text), Some(START));
    }

    #[test]
    fn only_the_last_session_counts() {
        let text = format!(
            "2026-12-05T10:00:00+02:00 started: Argentum 26.49.3\n{START}\n\
             2026-12-06T20:52:00+02:00 exited, code 0\n"
        );
        assert_eq!(unfinished(&text), None);
        let text = format!("{START}\n2026-12-06T20:52:00+02:00 exited, code 0\n{START}\n");
        assert_eq!(unfinished(&text), Some(START));
        assert_eq!(unfinished(""), None);
    }

    #[test]
    fn the_next_launch_reports_a_session_that_never_exited() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(&path, format!("{START}\n")).unwrap();
        // `begin` sets the process-wide path once, so the reading is checked through the file.
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(unfinished(&text), Some(START));
        write(&path, "2026-12-06T21:00:00+02:00 exited, code 0");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("exited, code 0\n"), "{text}");
        assert_eq!(unfinished(&text), None);
    }

    /// `exited` is the last line before the process ends: written after the LUT provider
    /// stops, so a hang while it stops is not logged as a clean exit.
    #[test]
    fn exited_is_written_after_everything_that_could_hang() {
        let lib = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"),
        )
        .unwrap();
        let code: String = lib.split_whitespace().collect();
        let exits: Vec<usize> = code
            .match_indices("mods::exit_trace::exited(")
            .map(|(at, _)| at)
            .collect();
        assert!(exits.len() >= 2, "both exit paths write it");
        for at in exits {
            let rest = &code[at..];
            let end = rest
                .find("process::exit(")
                .expect("the process ends after it");
            assert!(
                !rest[..end].contains("stop_all"),
                "something that can hang runs after `exited`: {}",
                &rest[..end]
            );
        }
    }
}
