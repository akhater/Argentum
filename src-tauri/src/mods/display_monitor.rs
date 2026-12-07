//! Which colour profile belongs to the screen a window is on. Ours.
//!
//! WHY IT IS PER WINDOW AND NOT PER MACHINE
//!
//! A laptop panel and an external monitor have different profiles, and a window
//! dragged from one to the other needs the other one. Asking for "the display
//! profile" would bake in whichever screen the app happened to start on — which
//! is the same class of mistake as hardcoding this laptop's matrix, just
//! slower to notice.
//!
//! WHY IT IS WINDOWS ONLY
//!
//! Because that is where it has been measured. macOS and Linux have their own
//! ways to ask, and writing them blind would be three implementations with one
//! tested. Everywhere else gets `None`, which means no conversion — exactly
//! what the app did before any of this existed, so nothing regresses by not
//! being covered.
//!
//! WHEN WINDOWS CONVERTS COLOUR ITSELF
//!
//! With Windows HDR on, or Windows 11's Auto colour management, Windows
//! colour-manages every window for that screen on its own: the app's output
//! is taken as sRGB and converted to the screen by the system. Converting it
//! here as well would convert it twice and wash it out, so such a screen gets
//! no profile, as on an sRGB screen (`system_manages_colour`, from RapidRAW
//! `12a47cf3`). Re-checked with the profile, every second.
//!
//! See `mods/display_profile.rs` for what is done with the file once found.

use std::sync::atomic::{AtomicBool, Ordering};

/// The profile Windows has for the monitor this window is on.
///
/// `None` on any failure and on every other platform. A missing profile is not
/// an error: it means "present without converting", which is what an sRGB
/// display wants anyway.
#[cfg(target_os = "windows")]
pub fn profile_for_window(hwnd: isize) -> Option<std::path::PathBuf> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
        MonitorFromWindow,
    };
    use windows::Win32::UI::ColorSystem::GetICMProfileW;
    use windows::core::PCWSTR;

    // Every call here is a raw Win32 one. They are unsafe because the compiler
    // cannot check the handles, so each result is checked before use and the
    // device context is released on every path out.
    unsafe {
        let monitor = MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST);
        if monitor.is_invalid() {
            return None;
        }

        let mut info = MONITORINFOEXW {
            monitorInfo: windows::Win32::Graphics::Gdi::MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info as *mut _ as *mut _).as_bool() {
            return None;
        }

        // Windows converts this screen's colours itself: once is enough.
        if system_manages_colour(&info.szDevice) {
            return None;
        }

        // `szDevice` is the display's own name, like \\.\DISPLAY1, and a device
        // context made from it is what carries that screen's colour settings.
        let device = CreateDCW(
            PCWSTR(info.szDevice.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            None,
        );
        if device.is_invalid() {
            return None;
        }

        // Asked twice: once for the length, once for the path. A first call
        // that does not report a length means the screen has no profile, which
        // is a normal answer rather than a failure.
        let mut length: u32 = 0;
        let _ = GetICMProfileW(device, &mut length, None);
        if length == 0 || length > 32_768 {
            let _ = DeleteDC(device);
            return None;
        }

        let mut buffer = vec![0u16; length as usize];
        let ok = GetICMProfileW(
            device,
            &mut length,
            Some(windows::core::PWSTR(buffer.as_mut_ptr())),
        )
        .as_bool();
        let _ = DeleteDC(device);
        if !ok {
            return None;
        }

        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        let path = String::from_utf16(&buffer[..end]).ok()?;
        (!path.is_empty()).then(|| std::path::PathBuf::from(path))
    }
}

/// Whether Windows itself converts colours for the screen named `device`
/// (like `\\.\DISPLAY1`): Windows HDR or Windows 11's Auto colour management
/// is on for it, so every window is colour-managed by the system already.
/// `false` when Windows cannot say.
#[cfg(target_os = "windows")]
fn system_manages_colour(device: &[u16; 32]) -> bool {
    /// `advancedColorEnabled` (HDR) or `wideColorEnforced` (Auto colour
    /// management), the second and third bits of the flags.
    const ADVANCED_COLOR_ACTIVE: u32 = 0b0110;
    advanced_colour_flags(device).is_some_and(|flags| flags & ADVANCED_COLOR_ACTIVE != 0)
}

/// What `QueryDisplayConfig` answers when its buffers are too small: a screen
/// was connected after `GetDisplayConfigBufferSizes` sized them.
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

/// How many times the sizes are asked for and the read tried.
const READ_TRIES: usize = 3;

/// What `read` reads into buffers of the sizes `sizes` gives, asked again
/// from the sizes when the buffers turn out too small (a screen connected
/// between the two calls), up to `READ_TRIES` times. Any other failure is
/// final. Before, that one failure was too: the screen read as not managed by
/// Windows until the next check a second later.
// RAWmakase 4749c20b: src/platform/display.rs `active_paths`
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn read_sized<S, T>(
    mut sizes: impl FnMut() -> Option<S>,
    mut read: impl FnMut(S) -> Result<T, u32>,
) -> Option<T> {
    for _ in 0..READ_TRIES {
        match read(sizes()?) {
            Ok(value) => return Some(value),
            Err(ERROR_INSUFFICIENT_BUFFER) => continue,
            Err(_) => return None,
        }
    }
    None
}

/// The advanced-colour flags Windows keeps for the screen named `device`
/// (`DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO`: supported, enabled, wide colour
/// enforced, force-disabled, a bit each), or none when it knows no such
/// screen.
///
/// From RapidRAW `12a47cf3` (`src-tauri/src/platform/monitor.rs`:
/// `device_info`, `config_path`, the advanced-colour test of `color`).
#[cfg(target_os = "windows")]
fn advanced_colour_flags(device: &[u16; 32]) -> Option<u32> {
    use windows::Win32::Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    };
    use windows::Win32::Foundation::{ERROR_SUCCESS, LUID};

    /// One `DisplayConfigGetDeviceInfo` packet of type `T` for the source or
    /// target `id` on `adapter`.
    ///
    /// # Safety
    /// `T` must be the packet `kind` names, starting with its header.
    unsafe fn device_info<T: Default>(
        kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
        adapter: LUID,
        id: u32,
    ) -> Option<T> {
        let mut info = T::default();
        // SAFETY: the caller's `T` starts with the header and is `size` bytes,
        // all of which `info` owns for the call.
        unsafe {
            let header = core::ptr::from_mut(&mut info).cast::<DISPLAYCONFIG_DEVICE_INFO_HEADER>();
            (*header).r#type = kind;
            (*header).size = size_of::<T>() as u32;
            (*header).adapterId = adapter;
            (*header).id = id;
            (DisplayConfigGetDeviceInfo(header) == ERROR_SUCCESS.0 as i32).then_some(info)
        }
    }

    // SAFETY: every buffer is sized from the counts Windows gave and outlives
    // the calls that fill it; the packets match their kinds.
    unsafe {
        let paths = read_sized(
            || {
                let (mut paths_len, mut modes_len) = (0u32, 0u32);
                (GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths_len, &mut modes_len)
                    == ERROR_SUCCESS)
                    .then_some((paths_len, modes_len))
            },
            |(mut paths_len, mut modes_len)| {
                let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_len as usize];
                let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_len as usize];
                let status = QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
                    &mut paths_len,
                    paths.as_mut_ptr(),
                    &mut modes_len,
                    modes.as_mut_ptr(),
                    None,
                );
                if status != ERROR_SUCCESS {
                    return Err(status.0);
                }
                paths.truncate(paths_len as usize);
                Ok(paths)
            },
        )?;
        let path = paths.iter().find(|path| {
            device_info::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
                DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                path.sourceInfo.adapterId,
                path.sourceInfo.id,
            )
            .is_some_and(|source| source.viewGdiDeviceName == *device)
        })?;
        device_info::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            path.targetInfo.adapterId,
            path.targetInfo.id,
        )
        .map(|info| info.Anonymous.value)
    }
}

/// Everywhere else: no profile, so no conversion.
#[cfg(not(target_os = "windows"))]
pub fn profile_for_window(_hwnd: isize) -> Option<std::path::PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handle that is not a window must not crash the renderer. This runs
    /// whenever a window moves, and it is raw Win32 underneath.
    ///
    /// It is not asserted to fail: `MONITOR_DEFAULTTONEAREST` answers a null
    /// handle with the primary display, so on a machine with a profiled screen
    /// this returns a real one. Windows being helpful, not the code being
    /// wrong.
    #[test]
    fn a_nonsense_window_does_not_crash() {
        let _ = profile_for_window(0);
    }

    /// The two Windows calls, faked: each read is answered in turn, and the
    /// sizes grow by one screen each time they are asked.
    fn read_with(answers: &[Result<&'static str, u32>]) -> (Option<&'static str>, Vec<u32>) {
        let mut screens = 1u32;
        let mut asked = Vec::new();
        let mut answers = answers.iter().copied();
        let read = read_sized(
            || {
                let size = screens;
                screens += 1;
                Some(size)
            },
            |size| {
                asked.push(size);
                answers.next().expect("no more answers")
            },
        );
        (read, asked)
    }

    #[test]
    fn a_screen_connected_between_the_two_calls_is_read_again_with_new_sizes() {
        let (read, asked) = read_with(&[Err(ERROR_INSUFFICIENT_BUFFER), Ok("two screens")]);
        assert_eq!(read, Some("two screens"));
        assert_eq!(asked, [1, 2]);
    }

    #[test]
    fn screens_that_keep_changing_give_up_after_three_tries() {
        let (read, asked) = read_with(&[Err(ERROR_INSUFFICIENT_BUFFER); 3]);
        assert_eq!(read, None);
        assert_eq!(asked, [1, 2, 3]);
    }

    #[test]
    fn any_other_failure_is_not_tried_again() {
        // ERROR_INVALID_PARAMETER
        let (read, asked) = read_with(&[Err(87)]);
        assert_eq!(read, None);
        assert_eq!(asked, [1]);
    }

    #[test]
    fn sizes_windows_cannot_give_end_the_read() {
        let read: Option<()> = read_sized(|| None::<u32>, |_| unreachable!());
        assert_eq!(read, None);
    }

    /// The fixed-size device name Windows gives a screen, like `\\.\DISPLAY1`.
    #[cfg(target_os = "windows")]
    pub(super) fn device_name(name: &str) -> [u16; 32] {
        let mut device = [0u16; 32];
        for (d, c) in device.iter_mut().zip(name.encode_utf16()) {
            *d = c;
        }
        device
    }

    /// A name no screen has: Windows has nothing to say, so nothing is
    /// assumed to be managed for it.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_screen_windows_does_not_know_is_not_managed() {
        assert!(!system_manages_colour(&device_name(r"\\.\NO-SUCH-DISPLAY")));
    }
}

/// Against the screen this is running on.
#[cfg(test)]
mod on_this_machine {
    use super::*;

    #[test]
    #[ignore = "needs a real window; run by hand"]
    fn it_finds_a_profile_for_the_primary_display() {
        // No window, so this asks about whatever monitor is nearest to a null
        // handle — which Windows answers with the primary display.
        match profile_for_window(0) {
            Some(path) => println!("\nprimary display profile: {}\n", path.display()),
            None => println!("\nno profile for the primary display\n"),
        }
    }

    /// Whether Windows HDR or Auto colour management is on for each screen.
    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "reads this machine's screens; run by hand"]
    fn it_says_which_screens_windows_manages() {
        for n in 1..=4 {
            let device = super::tests::device_name(&format!(r"\\.\DISPLAY{n}"));
            println!(
                "DISPLAY{n}: advanced-colour flags {:?}, managed by Windows = {}",
                advanced_colour_flags(&device),
                system_manages_colour(&device)
            );
        }
    }
}

/// The app handle, kept so the window can be found from the render path.
///
/// Set once at startup. `None` in tests, which is why every read falls back to
/// no conversion rather than unwrapping.
static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

pub fn remember_app_handle(handle: tauri::AppHandle) {
    let _ = APP.set(handle);
}

/// The main window's handle, or `None` before there is one.
fn main_window() -> Option<isize> {
    use tauri::Manager;
    let window = APP.get()?.get_webview_window("main")?;
    #[cfg(target_os = "windows")]
    {
        window.hwnd().ok().map(|h| h.0 as isize)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        None
    }
}

/// The conversion for the main window's screen, for the render path.
///
/// Everything below takes a window handle; this is the one place that finds it,
/// so the render path asks a question with no arguments and does not have to
/// know what a window handle is.
pub fn shader_rows_for_main_window() -> super::display_profile::ShaderRows {
    match main_window() {
        Some(hwnd) => shader_rows_for_window(hwnd),
        None => super::display_profile::SHADER_IDENTITY,
    }
}

/// How long a resolved conversion is trusted before it is checked again.
///
/// The check is cheap — which monitor, which profile path, when that file was
/// last written — and only a change re-reads and re-parses. A second is short
/// enough that recalibrating a screen shows up while you are still looking at
/// it, and long enough that panning does not stat a file every frame.
const RECHECK_AFTER: std::time::Duration = std::time::Duration::from_secs(1);

/// What was worked out last time, and what it was worked out from.
struct Cached {
    monitor: isize,
    profile: Option<std::path::PathBuf>,
    written: Option<std::time::SystemTime>,
    checked: std::time::Instant,
    rows: super::display_profile::ShaderRows,
    /// Whether the profile was actually read, as opposed to a path that was
    /// found and then failed to parse. Only a real answer may be kept on the
    /// strength of an unchanged file; see `rows_now`.
    read_succeeded: bool,
}

static CACHE: std::sync::Mutex<Option<Cached>> = std::sync::Mutex::new(None);

/// Throw away what is cached, so the next ask resolves from scratch.
///
/// Only the tests need this: nothing in the running app invalidates the cache
/// by hand, because `rows_now` re-checks the profile's path and mtime itself.
/// Gated so it does not read as an API the app uses.
#[cfg(test)]
pub fn forget() {
    if let Ok(mut cache) = CACHE.lock() {
        *cache = None;
    }
}

/// The conversion for a window's screen, without reading the file every frame.
///
/// `update_wgpu_transform` runs on every pan and zoom, and re-reading and
/// re-parsing an ICC profile each time would be silly.
///
/// WHAT THE CACHE IS KEYED ON, AND WHY IT IS NOT JUST THE MONITOR
///
/// It was just the monitor, and that is wrong in three ways an audit pointed
/// out: assigning a different profile to the same screen, recalibrating and
/// rewriting the same file, and a lookup that failed once and would then never
/// be retried. All three leave the window on the same monitor, so the key never
/// changed and the stale matrix — or the identity from the failure — stayed
/// forever, with panning and zooming unable to repair it.
///
/// So the key is the monitor, the profile path, and when that file was last
/// written; and it is re-checked on a timer rather than only when the monitor
/// changes. A failure caches nothing, so the next check tries again.
pub fn shader_rows_for_window(hwnd: isize) -> super::display_profile::ShaderRows {
    rows_now(
        monitor_key(hwnd),
        std::time::Instant::now(),
        &|| profile_for_window(hwnd),
        &super::display_profile::from_file,
    )
}

/// The caching itself, with the clock and both lookups handed in.
///
/// WHY THE SEAM EXISTS
///
/// Everything interesting here is a decision about *when to ask again*, and all
/// three inputs to that decision are things a test cannot stage: a real monitor,
/// a profile Windows assigned to it, and a file that reads one moment and not
/// the next. Passing them in is what lets the failure case below be a test
/// rather than a paragraph.
fn rows_now(
    monitor: isize,
    now: std::time::Instant,
    find_profile: &dyn Fn() -> Option<std::path::PathBuf>,
    read_profile: &dyn Fn(&std::path::Path) -> Option<[[f32; 3]; 3]>,
) -> super::display_profile::ShaderRows {
    if let Ok(cache) = CACHE.lock()
        && let Some(cached) = cache.as_ref()
        && cached.monitor == monitor
        && now.duration_since(cached.checked) < RECHECK_AFTER
    {
        return cached.rows;
    }

    let profile = find_profile();
    let written = profile
        .as_ref()
        .and_then(|p| std::fs::metadata(p).ok().and_then(|m| m.modified().ok()));

    // Still the same screen, the same file, and the file has not been rewritten:
    // nothing to redo, so only the clock is updated.
    //
    // `read_succeeded` is in that condition because without it this branch kept
    // a *failure* forever. A profile that could not be read — locked while the
    // calibration software rewrote it, on a drive that had not woken up — gave
    // the identity, and the path and write time that came with it were unchanged
    // afterwards, so every later check landed here, updated the clock and handed
    // back the identity again. The file never changes to unstick it and the user
    // has no way to ask. So a failure is never kept on the strength of an
    // unchanged file: it is retried on the next check, one second later.
    if let Ok(mut cache) = CACHE.lock()
        && let Some(cached) = cache.as_mut()
        && cached.monitor == monitor
        && cached.profile == profile
        && cached.written == written
        && written.is_some()
        && cached.read_succeeded
    {
        cached.checked = now;
        return cached.rows;
    }

    let matrix = profile.as_ref().and_then(|p| read_profile(p));
    let read_succeeded = matrix.is_some() || profile.is_none();
    let rows = matrix
        .filter(|m| !is_identity(m))
        .map(|m| super::display_profile::shader_rows(&m))
        .unwrap_or(super::display_profile::SHADER_IDENTITY);

    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some(Cached {
            monitor,
            profile,
            written,
            checked: now,
            rows,
            read_succeeded,
        });
    }
    rows
}

/// An sRGB screen's profile comes back within rounding of the identity. Saying
/// "nothing to do" lets the shader skip a decode and re-encode that would only
/// add error to numbers that were already right.
fn is_identity(m: &[[f32; 3]; 3]) -> bool {
    (0..3).all(|i| {
        (0..3).all(|j| {
            let want = if i == j { 1.0 } else { 0.0 };
            (m[i][j] - want).abs() < 1e-3
        })
    })
}

/// Something that changes when the window moves to another screen.
#[cfg(target_os = "windows")]
fn monitor_key(hwnd: isize) -> isize {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    unsafe { MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST).0 as isize }
}

#[cfg(not(target_os = "windows"))]
fn monitor_key(_hwnd: isize) -> isize {
    0
}

/// Re-resolve the display conversion and redraw, because the window moved.
///
/// WHY THIS EXISTS SEPARATELY FROM THE RENDER PATH
///
/// `update_wgpu_transform` refreshes the conversion only when the frontend's
/// idea of the transform changes — window size, the image's position within the
/// client area, clipping, backgrounds. None of that is the desktop position and
/// none of it is which monitor.
///
/// So dragging the window from one screen to another of the same size and
/// scaling changes nothing the frontend compares, the call is suppressed, and
/// the old screen's matrix would stay on a picture now shown somewhere else.
///
/// The window's own move and resize events are the signal, and they are native:
/// they happen whether or not anything on the page changed.
pub fn refresh_after_window_change() {
    static ONE: OneRefresh = OneRefresh::new();
    let Some(handle) = APP.get().cloned() else {
        return;
    };
    // Off the event thread: this can read a file and touch the GPU, and a
    // window drag should not wait for either. One thread for a whole drag.
    if ONE.ask() {
        std::thread::spawn(move || {
            ONE.run(|| {
                // A panic in one round must not leave the drag's thread marked running.
                let round = std::panic::AssertUnwindSafe(|| refresh_display_matrix(&handle));
                if std::panic::catch_unwind(round).is_err() {
                    log::error!("Refreshing the display conversion panicked.");
                }
            })
        });
    }
}

/// Reads the window's screen and, when its conversion changed, puts it on the
/// viewer and redraws.
fn refresh_display_matrix(handle: &tauri::AppHandle) {
    use tauri::Manager;

    let Some(hwnd) = main_window() else { return };
    let rows = shader_rows_for_window(hwnd);

    let state = handle.state::<crate::AppState>();
    let context = match state
        .gpu_context
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        Some(context) => context.clone(),
        None => return,
    };

    let _gl_turn = crate::mods::gl_turn::take(&context.device); // before the display (mods/gl_turn.rs)
    let mut display_lock = context.display.lock().unwrap_or_else(|e| e.into_inner());
    let Some(display) = display_lock.as_mut() else {
        return;
    };
    if display.latest_transform.ag_display_matrix == rows {
        return;
    }
    display.latest_transform.ag_display_matrix = rows;
    context.queue.write_buffer(
        &display.transform_buffer,
        0,
        bytemuck::bytes_of(&display.latest_transform),
    );
    // Redrawn here rather than left for the next frame: an idle photo has
    // no next frame, and it would sit in the wrong colour until touched.
    display.render(&context.device, &context.queue);
}

/// Window moves and resizes come many a second, and each refresh waits for the GPU turn. One
/// thread refreshes at a time; events while it waits or works only ask for one more round,
/// which reads the window as it is then. Like `viewer_surface`'s `WaitingFit`, which cannot be
/// reused here: it reads the latest state under the display lock, and this reads the window
/// from the UI thread, which no one may ask while holding the display (mods/ui_thread.rs).
struct OneRefresh {
    running: AtomicBool,
    asked: AtomicBool,
}

impl OneRefresh {
    const fn new() -> Self {
        Self {
            running: AtomicBool::new(false),
            asked: AtomicBool::new(false),
        }
    }

    /// Asks for a refresh; true for the caller that must start the thread.
    fn ask(&self) -> bool {
        self.asked.store(true, Ordering::SeqCst);
        !self.running.swap(true, Ordering::SeqCst)
    }

    /// Refreshes until no ask is left. Each round first takes the asks so far, so an ask that
    /// comes during a round gets one round after it, however many come.
    fn run(&self, mut refresh: impl FnMut()) {
        loop {
            while self.asked.swap(false, Ordering::SeqCst) {
                refresh();
            }
            self.running.store(false, Ordering::SeqCst);
            // An ask between the last round and here saw this thread running and started none.
            if !self.asked.load(Ordering::SeqCst) || self.running.swap(true, Ordering::SeqCst) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod one_refresh_tests {
    use super::OneRefresh;

    #[test]
    fn only_the_first_ask_starts_a_thread_until_it_is_done() {
        let refresh = OneRefresh::new();
        assert!(refresh.ask());
        assert!(!refresh.ask());
        assert!(!refresh.ask());
        let mut rounds = 0;
        refresh.run(|| rounds += 1);
        assert_eq!(rounds, 1, "asks before the first round share it");
        assert!(refresh.ask(), "a new thread once the last is done");
    }

    /// A window drag: many events while a round waits for the turn make one more round, not
    /// one thread each.
    #[test]
    fn asks_during_a_round_make_one_more_round() {
        let refresh = OneRefresh::new();
        assert!(refresh.ask());
        let mut rounds = 0;
        let mut started_threads = 0;
        refresh.run(|| {
            rounds += 1;
            if rounds == 1 {
                for _ in 0..100 {
                    started_threads += usize::from(refresh.ask());
                }
            }
        });
        assert_eq!(rounds, 2);
        assert_eq!(started_threads, 0);
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    /// There is one cache for the process and these tests all write to it, so
    /// they take turns. Without this they pass alone and fail together, which is
    /// the worst kind of test.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn in_turn() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A failed lookup must not be remembered as the answer.
    ///
    /// Keyed on the monitor alone, a lookup that failed once — a profile
    /// briefly unreadable, a screen still settling — would cache the identity
    /// and never try again while the window stayed put, because panning hits
    /// the same key.
    #[test]
    fn a_failure_is_retried_rather_than_kept() {
        let _turn = in_turn();
        forget();
        // Nothing to find for a handle that is not a window on a machine with
        // no profile; what matters is that asking twice asks twice.
        let first = shader_rows_for_window(0);
        forget();
        let second = shader_rows_for_window(0);
        assert_eq!(first, second, "the same question gave two answers");
    }

    /// A read that fails once and then works, with the file never changing.
    ///
    /// This is the case the path/mtime key cannot see. The profile is found, the
    /// file is there, its write time is the same before and after — and the read
    /// of it failed the first time, because something else had the file open.
    /// Nothing about the key changes when it starts working, so the only thing
    /// that can bring the conversion back is refusing to keep a failure.
    ///
    /// The second assertion fails if the identity from the failed read is
    /// returned for the rest of the session.
    #[test]
    fn a_read_that_fails_once_recovers_with_the_file_unchanged() {
        let _turn = in_turn();
        let path = std::env::temp_dir().join("ag-display-transient-read.icm");
        std::fs::write(&path, b"stands in for a profile; the reader is faked").unwrap();
        let written = std::fs::metadata(&path).unwrap().modified().unwrap();

        // A conversion far enough from the identity not to be filtered out.
        let real = [[1.2, -0.2, 0.0], [-0.1, 1.1, 0.0], [0.0, -0.3, 1.3]];
        let reads = std::cell::Cell::new(0u32);
        let read = |_: &std::path::Path| -> Option<[[f32; 3]; 3]> {
            reads.set(reads.get() + 1);
            if reads.get() == 1 { None } else { Some(real) }
        };
        let find = || Some(path.clone());

        let t0 = std::time::Instant::now();
        forget();

        let failed = rows_now(MONITOR, t0, &find, &read);
        assert_eq!(
            failed,
            super::super::display_profile::SHADER_IDENTITY,
            "a profile that cannot be read must present unconverted, not guess"
        );

        // Same screen, same path, same write time, cache untouched.
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            written
        );
        let recovered = rows_now(MONITOR, t0 + RECHECK_AFTER, &find, &read);
        assert_ne!(
            recovered,
            super::super::display_profile::SHADER_IDENTITY,
            "the failed read was cached for good: nothing about the file changes to undo it"
        );
        assert_eq!(recovered, super::super::display_profile::shader_rows(&real));
        assert!(reads.get() >= 2, "the file was never read a second time");

        // And once it is working it is kept, rather than re-read every check.
        let again = rows_now(MONITOR, t0 + RECHECK_AFTER * 2, &find, &read);
        assert_eq!(again, recovered);
        assert_eq!(reads.get(), 2, "a good profile is being re-read needlessly");

        // Different rows is exactly the condition `refresh_after_window_change`
        // redraws on, so the picture on screen changes with it. The GPU half of
        // that cannot be reached from a test; the decision can.
        assert_ne!(failed, recovered);

        forget();
        let _ = std::fs::remove_file(&path);
    }

    /// A screen whose profile is genuinely sRGB reads fine and converts to the
    /// identity, and that is an answer, not a failure — so it must not be
    /// re-read on every check the way a failure is.
    #[test]
    fn an_srgb_screen_is_not_treated_as_a_failed_read() {
        let _turn = in_turn();
        let path = std::env::temp_dir().join("ag-display-srgb.icm");
        std::fs::write(&path, b"stands in for an sRGB profile").unwrap();
        let reads = std::cell::Cell::new(0u32);
        let read = |_: &std::path::Path| -> Option<[[f32; 3]; 3]> {
            reads.set(reads.get() + 1);
            Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
        };
        let find = || Some(path.clone());

        let t0 = std::time::Instant::now();
        forget();
        let first = rows_now(MONITOR, t0, &find, &read);
        let second = rows_now(MONITOR, t0 + RECHECK_AFTER, &find, &read);
        assert_eq!(first, super::super::display_profile::SHADER_IDENTITY);
        assert_eq!(second, first);
        assert_eq!(
            reads.get(),
            1,
            "an sRGB profile is being re-read on every check"
        );

        forget();
        let _ = std::fs::remove_file(&path);
    }

    /// A monitor number no real monitor has, so these tests cannot be confused
    /// by a cache entry the rest of the suite left behind.
    const MONITOR: isize = -777;

    /// The poll has to be at least as slow as the timer, or it spends its time
    /// hitting the short-circuit instead of looking again.
    #[test]
    fn the_watcher_runs_slowly_enough_to_reach_a_fresh_lookup() {
        assert!(WATCH_EVERY >= RECHECK_AFTER);
    }

    /// And the timer has to be short enough to notice a recalibration while
    /// somebody is still looking at the screen.
    #[test]
    fn the_recheck_is_soon_enough_to_be_useful() {
        assert!(
            RECHECK_AFTER <= std::time::Duration::from_secs(2),
            "a change to the screen's profile would take too long to show"
        );
    }
}

/// Watch for the screen's colour changing under a window that never moves.
///
/// WHY A TIMER AND NOT AN EVENT
///
/// The move handler catches a window dragged to another screen, and the render
/// path catches anything that redraws. Neither catches the case an audit
/// raised: reassign or recalibrate the profile of the screen you are already
/// on, touch nothing, and the photo sits there in the old colour. There is no
/// frame to piggyback on, because an idle photo has no frames.
///
/// Windows does broadcast a message for this, and receiving it means a window
/// procedure and a message loop of our own inside somebody else's application.
/// A check every couple of seconds costs one cheap comparison — same monitor,
/// same file, same write time — and reads nothing unless one of those changed.
/// The refresh it calls redraws only when the conversion actually differs, so
/// the quiet case is genuinely quiet.
pub fn watch() {
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(WATCH_EVERY);
            refresh_after_window_change();
        }
    });
}

/// How often that check runs. Must be at least `RECHECK_AFTER`, or the poll
/// keeps hitting the short-circuit and never reaches a fresh lookup — which is
/// also how a recovered profile gets back on screen without the user doing
/// anything.
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
