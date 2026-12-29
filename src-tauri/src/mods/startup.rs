//! Everything Argentum does when the app starts. One anchor.
//!
//! `lib.rs` calls `init` once, and every piece of startup work is a step in it,
//! so `lib.rs` keeps a single call.
//!
//! It takes the app handle rather than a path because different things want
//! different directories, and resolving them here keeps that decision on our
//! side. It matters: the thumbnail check works on the *cache* directory, which
//! is disposable by definition, while imported camera profiles are the user's
//! own files and must not live somewhere a cleaner may empty.

use tauri::{AppHandle, Manager};

/// Called once, early, before any photo is opened.
///
/// Best-effort throughout. A directory that cannot be resolved disables the
/// feature that needed it; none of them is a reason to stop the app starting.
/// `headless` is a command-line export, which may start while the app is open.
pub fn init(app: &AppHandle, headless: bool) {
    // Models deleted in Settings last run that could not go while it was
    // running. Now, while nothing has loaded them — and before the graphics
    // card runtime is pinned, which is one of them.
    if let Ok(models) = super::model_manager::models_dir(app) {
        super::model_manager::finish_pending_removals(&models);
    }

    // First, before anything can run a model: once ONNX Runtime has loaded,
    // which build it is can no longer change.
    super::gpu_runtime::pin_if_installed(app);

    // Kept so the camera-profile table can ask which photo is open and never
    // throw that one away.
    super::profile_correction::remember_app_handle(app.clone());
    // And so the display conversion can find the window, to find its screen.
    super::display_monitor::remember_app_handle(app.clone());
    // And notice if that screen's profile is changed under a window that never
    // moves — there is no frame to catch it on.
    super::display_monitor::watch();
    // Unload AI models nothing is using, hand freed memory back, and log where
    // the memory is whenever the total moves.
    super::memory::watch(app.clone());

    if let Ok(cache) = app.path().app_cache_dir() {
        super::cache_version::clear_thumbnails_if_pipeline_changed(&cache);
        super::camera_look::initialize_cache_dir(&cache);
        if let Ok(settings) = crate::app_settings::get_settings_path(app) {
            super::camera_look::remember_settings_file(settings);
        }
        // Temporary files the last run could not clear, if it crashed. Not in
        // a headless export: the app may be open beside it, using them.
        if !headless {
            super::lut_provider::clear_leftovers(&cache);
            super::thumbnail_upkeep::prune_after_start(
                cache.join(crate::file_management::THUMBNAIL_DIR),
            );
        }
    }

    // Imported profiles are user data, not cache.
    if let Ok(data) = app.path().app_data_dir()
        && let Ok(library) = super::profiles::library_dir(&data)
    {
        // Highlight recovery's on/off lives beside them, for the same reason:
        // it is ours, and it is a preference rather than a cache. So does the
        // TIFF export depth.
        super::highlights::load(&library);
        super::export_precision::load(&library);
        super::raw_decoder::load(&library);
        super::engine_params::retire_stored_choice(&library);
        // Presets saved before RapidRAW 1.6.5's white balance, once.
        super::wb_legacy::migrate_presets_once(&data, &library);
        // Their base pre-sharpening to 0, once: capture sharpening replaces it.
        super::sharpen::retire_presharpening_once(app, &library);
        super::profiles::set_library(library);
    }
}
