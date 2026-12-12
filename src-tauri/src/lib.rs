#[cfg(not(all(target_os = "windows", target_arch = "aarch64")))]
use mimalloc::MiMalloc;

#[cfg(not(any(test, all(target_os = "windows", target_arch = "aarch64"))))]
#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

// The lib's tests run mimalloc under a counter (`mods/mem_probe.rs`), which
// counts nothing until a test measures.
#[cfg(test)]
#[global_allocator]
static GLOBAL: mods::mem_probe::Counting = mods::mem_probe::Counting(
    #[cfg(not(all(target_os = "windows", target_arch = "aarch64")))]
    MiMalloc,
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    std::alloc::System,
);

// Like println!/eprintln!, but ignores write errors: when stdout/stderr is a
// closed pipe (e.g. `RapidRAW export ... | head`), println! panics, which
// left headless exports hanging.
macro_rules! cli_println {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

macro_rules! cli_eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

mod adjustment_utils;
mod ai_commands;
mod ai_connector;
mod ai_processing;
mod app_settings;
mod app_state;
mod apple_raw;
mod as_shot;
mod auto_straighten;
mod baseline_exposure;
mod cache_utils;
mod camera_tethering;
mod denoising;
mod effect_maps;
mod exif_processing;
mod export_processing;
mod file_management;
mod focus_stacking;
mod fog;
mod formats;
mod gpu_processing;
mod guided_perspective;
mod hdr_deghosting;
mod image_loader;
mod image_processing;
mod inpainting;
mod launch_request;
mod lens_blur;
mod lens_correction;
mod lut_processing;
mod mask_generation;
mod mods;
mod multi_exposure;
mod negative_conversion;
mod panorama_stitching;
mod panorama_utils;
mod preset_converter;
mod raw_processing;
mod relight;
mod tagging;
mod white_balance;
mod window_customizer;

use std::collections::{HashMap, hash_map::DefaultHasher};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GenericImageView, ImageBuffer, ImageFormat, Luma, RgbImage};
use image_hdr::hdr_merge_images;
use image_hdr::input::HDRInput;
use imgref::ImgRef;
use mozjpeg_rs::{Encoder, Preset};
use rgb::{FromSlice, RGBA8};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{Emitter, Manager, ipc::Response};
use tempfile::NamedTempFile;
use tokio::sync::Mutex as TokioMutex;

use crate::cache_utils::{
    DecodedImageCache, calculate_full_job_hash, calculate_geometry_hash, calculate_transform_hash,
    calculate_visual_hash,
};
use crate::file_management::{parse_virtual_path, read_file_mapped};
use crate::formats::is_raw_file;
use crate::hdr_deghosting::{align_hdr_frames, assert_uniform_dimensions, load_hdr_frames};
use crate::image_loader::{composite_patches_on_image, load_and_composite};
use crate::image_processing::{
    Crop, RenderRequest, apply_coarse_rotation, apply_flip, apply_geometry_warp,
    apply_linear_to_srgb, downscale_f32_image, get_all_adjustments_from_json,
    get_or_init_gpu_context, process_and_get_dynamic_image, resolve_render_options,
    resolve_render_options_from_handle, warp_image_geometry,
};
use crate::mask_generation::{
    MaskDefinition, WarpedSource, build_full_warped_image, build_warped_image_for_masks,
    generate_mask_bitmap, generate_mask_bitmap_from, get_cached_or_generate_mask,
    resolve_warped_image_for_masks,
};
use crate::window_customizer::PinchZoomDisablePlugin;
pub use adjustment_utils::*;
pub use app_settings::*;
pub use app_state::*;
pub use launch_request::*;

#[cfg(target_os = "macos")]
extern "C" fn force_exit(_signal: libc::c_int) {
    unsafe {
        libc::_exit(process_exit_code());
    }
}

#[cfg(target_os = "macos")]
pub fn register_exit_handler() {
    unsafe {
        libc::signal(libc::SIGABRT, force_exit as *const () as libc::sighandler_t);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn register_exit_handler() {}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CommunityPreset {
    pub name: String,
    pub creator: String,
    pub adjustments: Value,
    #[serde(rename = "includeMasks")]
    pub include_masks: Option<bool>,
    #[serde(rename = "includeCropTransform")]
    pub include_crop_transform: Option<bool>,
}

#[derive(serde::Serialize)]
struct ImageDimensions {
    width: u32,
    height: u32,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WgpuTransformPayload {
    pub window_width: f32,
    pub window_height: f32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub clip_x: f32,
    pub clip_y: f32,
    pub clip_width: f32,
    pub clip_height: f32,
    pub bg_primary: [f32; 4],
    pub bg_secondary: [f32; 4],
    pub pixelated: bool,
}

pub fn generate_transformed_preview(
    state: &tauri::State<AppState>,
    loaded_image: &LoadedImage,
    adjustments: &serde_json::Value,
    preview_dim: u32,
) -> Result<TransformedPreview, String> {
    // Argentum: the rule of the photo's edit (mods/highlight_rule.rs).
    let rule = crate::mods::highlight_rule::rule_for(Some(&loaded_image.path));
    let cache_key = crate::mods::cache_key::transformed_key(
        &loaded_image.path,
        rule,
        calculate_transform_hash(adjustments),
        preview_dim,
    );

    let mut cache_lock = state
        .full_transformed_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    if let Some((hash, img, scale, offset)) = cache_lock.as_ref()
        && *hash == cache_key
    {
        return Ok((Arc::clone(img), *scale, *offset));
    }

    let (preview, scale_for_gpu, unscaled_crop_offset) =
        compute_transformed_preview(state, loaded_image, adjustments, preview_dim)?;
    *cache_lock = Some((
        cache_key,
        Arc::clone(&preview),
        scale_for_gpu,
        unscaled_crop_offset,
    ));

    Ok((preview, scale_for_gpu, unscaled_crop_offset))
}

fn get_or_compute_stage(
    cache: &Mutex<Option<(u64, Arc<DynamicImage>)>>,
    key: u64,
    compute: impl FnOnce() -> Result<Arc<DynamicImage>, String>,
) -> Result<Arc<DynamicImage>, String> {
    let mut cache_lock = cache.lock().unwrap_or_else(|e| e.into_inner());

    if let Some((hash, img)) = cache_lock.as_ref()
        && *hash == key
    {
        return Ok(Arc::clone(img));
    }

    let img = compute()?;
    *cache_lock = Some((key, Arc::clone(&img)));
    Ok(img)
}

fn compute_transformed_preview(
    state: &tauri::State<AppState>,
    loaded_image: &LoadedImage,
    adjustments: &serde_json::Value,
    preview_dim: u32,
) -> Result<TransformedPreview, String> {
    // Argentum: the rule of the photo's edit (mods/highlight_rule.rs).
    let rule = crate::mods::highlight_rule::rule_for(Some(&loaded_image.path));
    let warped_key = crate::mods::cache_key::warped_key(
        &loaded_image.path,
        rule,
        calculate_geometry_hash(adjustments),
    );

    let warped = get_or_compute_stage(&state.patched_warped_cache, warped_key, || {
        compute_patched_and_warped(state, loaded_image, adjustments, rule)
    })?;
    // Argentum: sharpening measures the preview on the full-resolution picture it
    // is a copy of (mods/input_stage.rs), which this staged preview no longer makes.
    // Argentum: keyed as the preview's render keys its lookup (new_transform_hash).
    let transform_hash =
        crate::mods::cache_key::preview_transform_hash(&loaded_image.path, adjustments);
    crate::mods::input_stage::keep_full_picture(&loaded_image.path, transform_hash, || {
        match crate::adjustment_utils::apply_spatial_transformations(Cow::Borrowed(warped.as_ref()), adjustments).0 {
            Cow::Borrowed(_) => Arc::clone(&warped),
            Cow::Owned(img) => Arc::new(img),
        }
    });

    let (warped_w, warped_h) = warped.dimensions();
    let orientation_steps = adjustments["orientationSteps"].as_u64().unwrap_or(0);
    let (oriented_w, oriented_h) = if orientation_steps % 2 == 1 {
        (warped_h as f64, warped_w as f64)
    } else {
        (warped_w as f64, warped_h as f64)
    };

    let crop: Option<Crop> = serde_json::from_value(adjustments["crop"].clone()).ok();
    let (full_w, full_h) = crop
        .as_ref()
        .and_then(|c| {
            let (x, y) = (c.x.round().max(0.0), c.y.round().max(0.0));
            let (w, h) = (c.width.round(), c.height.round());
            (w > 0.0 && h > 0.0 && x < oriented_w && y < oriented_h)
                .then(|| ((oriented_w - x).min(w), (oriented_h - y).min(h)))
        })
        .unwrap_or((oriented_w, oriented_h));

    let target_scale = (preview_dim as f64 / full_w.max(full_h)).min(1.0);

    let working = if target_scale < 1.0 {
        let working_w = ((warped_w as f64 * target_scale).round() as u32).max(1);
        let working_h = ((warped_h as f64 * target_scale).round() as u32).max(1);

        let mut hasher = DefaultHasher::new();
        warped_key.hash(&mut hasher);
        (working_w, working_h).hash(&mut hasher);

        get_or_compute_stage(&state.working_cache, hasher.finish(), || {
            Ok(Arc::new(downscale_f32_image(&warped, working_w, working_h)))
        })?
    } else {
        Arc::clone(&warped)
    };

    let working_scale = working.width() as f64 / warped_w.max(1) as f64;

    let mut hasher = DefaultHasher::new();
    warped_key.hash(&mut hasher);
    working.dimensions().hash(&mut hasher);
    crate::cache_utils::calculate_effects_hash(adjustments).hash(&mut hasher);

    let effected = get_or_compute_stage(&state.effects_cache, hasher.finish(), || {
        let relit = crate::relight::apply_relight(Cow::Borrowed(working.as_ref()), adjustments, rule);
        let fogged = crate::fog::apply_fog(relit, adjustments, rule);
        let blurred = crate::lens_blur::apply_lens_blur(fogged, adjustments, rule);
        Ok(match blurred {
            Cow::Borrowed(_) => Arc::clone(&working),
            Cow::Owned(img) => Arc::new(img),
        })
    })?;

    let max_dim = preview_dim as f64;
    let spatial_adjustments = serde_json::json!({
        "orientationSteps": adjustments["orientationSteps"],
        "rotation": adjustments["rotation"],
        "flipHorizontal": adjustments["flipHorizontal"],
        "flipVertical": adjustments["flipVertical"],
        "crop": crop.as_ref().map(|c| Crop {
            x: c.x * working_scale,
            y: c.y * working_scale,
            width: (c.width * working_scale).min(max_dim),
            height: (c.height * working_scale).min(max_dim),
        }),
    });

    let (transformed, _) = crate::adjustment_utils::apply_spatial_transformations(
        Cow::Borrowed(effected.as_ref()),
        &spatial_adjustments,
    );

    let preview = match transformed {
        Cow::Borrowed(_) => Arc::clone(&effected),
        Cow::Owned(img) => Arc::new(img),
    };

    let scale_for_gpu = if full_w > 0.0 {
        (preview.width() as f64 / full_w) as f32
    } else {
        1.0
    };
    let unscaled_crop_offset = crop.map_or((0.0, 0.0), |c| (c.x as f32, c.y as f32));

    Ok((preview, scale_for_gpu, unscaled_crop_offset))
}

fn compute_patched_and_warped(
    state: &tauri::State<AppState>,
    loaded_image: &LoadedImage,
    adjustments: &serde_json::Value,
    rule: crate::mods::highlight_rule::Rule,
) -> Result<Arc<DynamicImage>, String> {
    let mut hasher = DefaultHasher::new();
    loaded_image.path.hash(&mut hasher);
    rule.hash(&mut hasher);
    crate::cache_utils::calculate_patch_hash(adjustments).hash(&mut hasher);

    let patched = get_or_compute_stage(&state.patched_cache, hasher.finish(), || {
        let has_patches = adjustments
            .get("aiPatches")
            .and_then(|v| v.as_array())
            .is_some_and(|a| !a.is_empty());
        // RapidRAW's live AI denoise is not taken (release review 1.6.6).
        if has_patches {
            Ok(Arc::new(
                composite_patches_on_image(&loaded_image.image, adjustments, rule)
                    .map_err(|e| format!("Failed to composite AI patches: {}", e))?,
            ))
        } else {
            Ok(Arc::clone(&loaded_image.image))
        }
    })?;

    Ok(
        match apply_geometry_warp(Cow::Borrowed(patched.as_ref()), adjustments, rule) {
            Cow::Borrowed(_) => Arc::clone(&patched),
            Cow::Owned(img) => Arc::new(img),
        },
    )
}

#[tauri::command]
fn get_image_dimensions(path: String) -> Result<ImageDimensions, String> {
    let (source_path, _) = parse_virtual_path(&path);
    image::image_dimensions(&source_path)
        .map(|(width, height)| ImageDimensions { width, height })
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_thumbnail_generation(
    state: tauri::State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    state
        .thumbnail_cancellation_token
        .store(true, Ordering::SeqCst);

    let mut tracker = state.thumbnail_progress.lock().unwrap();
    tracker.total = 0;
    tracker.completed = 0;
    drop(tracker);

    let _ = app_handle.emit(
        "thumbnail-progress",
        serde_json::json!({ "current": 0, "total": 0 }),
    );
    Ok(())
}

pub fn get_cached_full_warped_image(
    state: &tauri::State<AppState>,
    js_adjustments: &serde_json::Value,
) -> Result<Arc<DynamicImage>, String> {
    get_cached_full_warped_image_for_path(state, None, js_adjustments)
}

pub fn get_cached_full_warped_image_for_path(
    state: &tauri::State<AppState>,
    path: Option<&str>,
    js_adjustments: &serde_json::Value,
) -> Result<Arc<DynamicImage>, String> {
    let loaded_image = state
        .original_image
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or("No original image loaded")?;

    if let Some(path) = path
        && parse_virtual_path(path).0 != parse_virtual_path(&loaded_image.path).0
    {
        return Err(format!("'{}' is not the loaded image", path));
    }

    let rule = crate::mods::highlight_rule::rule_for(Some(&loaded_image.path)); // Argentum
    // Argentum: the rule is in the key (mods/cache_key.rs).
    let cache_key = crate::mods::cache_key::warped_key(
        &loaded_image.path,
        rule,
        calculate_geometry_hash(js_adjustments),
    );

    {
        let cache_lock = state
            .full_warped_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((hash, img)) = cache_lock.as_ref()
            && *hash == cache_key
        {
            return Ok(Arc::clone(img));
        }
    }

    let warped_arc = Arc::new(
        build_full_warped_image(&loaded_image.image, loaded_image.is_raw, js_adjustments, rule)
            .into_owned(),
    );

    {
        let mut cache_lock = state
            .full_warped_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *cache_lock = Some((cache_key, Arc::clone(&warped_arc)));
    }

    Ok(warped_arc)
}

#[tauri::command]
async fn update_wgpu_transform(
    payload: WgpuTransformPayload,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let context = match state
        .gpu_context
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        Some(c) => c.clone(),
        None => return Ok(()),
    };

    tokio::task::spawn_blocking(move || {
        // Argentum: asked before the lock, as it waits for the UI thread - see mods/ui_thread.rs
        let display_rows = crate::mods::display_monitor::shader_rows_for_main_window();
        let _gl_turn = crate::mods::gl_turn::take(&context.device); // before the display (mods/gl_turn.rs)
        let mut display_lock = context.display.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(display) = display_lock.as_mut() {
            display.latest_transform.rect = [payload.x, payload.y, payload.width, payload.height];
            display.latest_transform.clip = [
                payload.clip_x,
                payload.clip_y,
                payload.clip_width,
                payload.clip_height,
            ];
            display.latest_transform.window = [payload.window_width, payload.window_height];
            display.latest_transform.bg_primary = payload.bg_primary;
            display.latest_transform.bg_secondary = payload.bg_secondary;
            display.latest_transform.pixelated = if payload.pixelated { 1.0 } else { 0.0 };
            display.latest_transform.ag_display_matrix = display_rows; // Argentum: sRGB to whichever screen the window is on

            context.queue.write_buffer(
                &display.transform_buffer,
                0,
                bytemuck::bytes_of(&display.latest_transform),
            );
            display.render(&context.device, &context.queue);
        }
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_preview_job(
    app_handle: &tauri::AppHandle,
    state: tauri::State<AppState>,
    mut adjustments_json: serde_json::Value,
    is_interactive: bool,
    target_resolution: Option<u32>,
    roi: Option<(f32, f32, f32, f32)>,
    request_analytics: bool,
    compute_waveform: bool,
    active_waveform_channel: Option<&str>,
) -> Result<Vec<u8>, String> {
    let fn_start = std::time::Instant::now();
    let context = get_or_init_gpu_context(&state, app_handle)?;
    hydrate_adjustments(&state, &mut adjustments_json);
    let adjustments_clone = adjustments_json;

    let loaded_image_guard = state.original_image.lock().unwrap();
    let loaded_image = loaded_image_guard
        .as_ref()
        .ok_or("No original image loaded")?
        .clone();
    drop(loaded_image_guard);

    // Argentum: with the photo's rule (mods/cache_key.rs).
    let new_transform_hash =
        crate::mods::cache_key::preview_transform_hash(&loaded_image.path, &adjustments_clone);
    let settings = load_settings(app_handle.clone()).unwrap_or_default();
    let live_quality = settings.live_preview_quality.as_deref().unwrap_or("high");

    let default_preview_dim = settings
        .editor_preview_resolution
        .unwrap_or(DEFAULT_EDITOR_PREVIEW_PX);
    let preview_dim = target_resolution.unwrap_or(default_preview_dim);
    #[cfg(not(target_os = "linux"))]
    let use_wgpu_renderer = settings.use_wgpu_renderer.unwrap_or(true);
    #[cfg(target_os = "linux")]
    let use_wgpu_renderer = false;

    let has_roi = roi.is_some();
    let (interactive_divisor, interactive_quality) = match live_quality {
        "full" => (1.0_f32, 85_u8),
        "performance" => (if has_roi { 1.8_f32 } else { 1.5_f32 }, 65_u8),
        _ => (if has_roi { 1.4_f32 } else { 1.0_f32 }, 75_u8),
    };

    let mut cached_preview_lock = state
        .cached_preview
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let base_valid = cached_preview_lock
        .as_ref()
        .is_some_and(|c| c.transform_hash == new_transform_hash && c.preview_dim == preview_dim);
    let small_valid = base_valid
        && cached_preview_lock
            .as_ref()
            .is_some_and(|c| c.interactive_divisor == interactive_divisor);

    let (final_preview_base, scale_for_gpu, unscaled_crop_offset) = if base_valid {
        let cached = cached_preview_lock.as_ref().unwrap();
        (
            Arc::clone(&cached.image),
            cached.scale,
            cached.unscaled_crop_offset,
        )
    } else {
        crate::mods::gl_turn::clear_image_cache(&state);

        let (base, scale, offset) =
            generate_transformed_preview(&state, &loaded_image, &adjustments_clone, preview_dim)?;
        (base, scale, offset)
    };

    let small_preview_base = if small_valid {
        Arc::clone(&cached_preview_lock.as_ref().unwrap().small_image)
    } else {
        let small = if interactive_divisor > 1.0 {
            let target_size = (preview_dim as f32 / interactive_divisor) as u32;
            let (w, h) = final_preview_base.dimensions();
            let (small_w, small_h) = if w > h {
                let ratio = h as f32 / w as f32;
                (target_size, (target_size as f32 * ratio) as u32)
            } else {
                let ratio = w as f32 / h as f32;
                ((target_size as f32 * ratio) as u32, target_size)
            };
            Arc::new(image_processing::downscale_f32_image(
                &final_preview_base,
                small_w,
                small_h,
            ))
        } else {
            Arc::clone(&final_preview_base)
        };

        if is_interactive && base_valid {
            crate::mods::gl_turn::clear_image_cache(&state);
        }

        small
    };

    *cached_preview_lock = Some(CachedPreview {
        image: Arc::clone(&final_preview_base),
        small_image: Arc::clone(&small_preview_base),
        transform_hash: new_transform_hash,
        scale: scale_for_gpu,
        unscaled_crop_offset,
        preview_dim,
        interactive_divisor,
    });

    drop(cached_preview_lock);

    let (processing_image, effective_scale, jpeg_quality) = if is_interactive {
        let orig_w = final_preview_base.width() as f32;
        let small_w = small_preview_base.width() as f32;
        let scale_factor = if orig_w > 0.0 { small_w / orig_w } else { 1.0 };
        let new_scale = scale_for_gpu * scale_factor;
        (small_preview_base, new_scale, interactive_quality)
    } else {
        (final_preview_base, scale_for_gpu, 94)
    };

    let (preview_width, preview_height) = processing_image.dimensions();

    let pixel_roi = if is_interactive {
        roi.map(|(nx, ny, nw, nh)| crate::gpu_processing::Roi {
            x: (nx * preview_width as f32).round() as u32,
            y: (ny * preview_height as f32).round() as u32,
            width: (nw * preview_width as f32).round() as u32,
            height: (nh * preview_height as f32).round() as u32,
        })
    } else {
        None
    };

    // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
    let mask_definitions: Vec<MaskDefinition> = crate::mods::mask_anchor::mask_definitions(
        &adjustments_clone,
        crate::mods::highlight_rule::rule_for(Some(&loaded_image.path)),
    );

    let scaled_crop_offset = (
        unscaled_crop_offset.0 * effective_scale,
        unscaled_crop_offset.1 * effective_scale,
    );

    let mask_bitmaps: Vec<Arc<ImageBuffer<Luma<u8>, Vec<u8>>>> = mask_definitions
        .iter()
        .filter_map(|def| {
            get_cached_or_generate_mask(
                &state,
                &loaded_image.path,
                def,
                preview_width,
                preview_height,
                effective_scale,
                scaled_crop_offset,
                &adjustments_clone,
            )
        })
        .collect();

    let is_raw = loaded_image.is_raw;
    let render = resolve_render_options_from_handle(app_handle, is_raw);
    let mut final_adjustments = get_all_adjustments_from_json(
        &adjustments_clone,
        is_raw,
        loaded_image.as_shot,
        render,
        Some(loaded_image.path.as_str()),
    );
    // Argentum: a dragged render may read the picture's last Shadows and Highlights map
    // (mods/local_tone.rs); the render that ends the drag reads its own.
    final_adjustments.global.ag_local_tone.drag = u32::from(is_interactive);
    let lut = crate::mods::provider_look::lut_of_edit(&state, &adjustments_clone, &loaded_image.path);

    let wants_analytics = !(is_interactive && pixel_roi.is_some()) && request_analytics;
    let channel_filter = if is_interactive {
        active_waveform_channel.map(|s| s.to_string())
    } else {
        None
    };

    let analytics_config = if wants_analytics {
        state
            .analytics_worker_tx
            .lock()
            .unwrap()
            .clone()
            .map(|tx| crate::AnalyticsConfig {
                path: loaded_image.path.clone(),
                compute_waveform,
                active_waveform_channel: channel_filter,
                sender: tx,
            })
    } else {
        None
    };

    let final_processed_image_result =
        crate::image_processing::process_and_get_dynamic_image_with_analytics(
            &context,
            &state,
            &processing_image,
            new_transform_hash,
            RenderRequest {
                adjustments: final_adjustments,
                mask_bitmaps: &mask_bitmaps,
                lut,
                roi: pixel_roi,
            },
            "apply_adjustments",
            use_wgpu_renderer,
            analytics_config,
        );

    if let Ok(final_processed_image) = final_processed_image_result {
        if use_wgpu_renderer {
            let gl_turn = crate::mods::gl_turn::take(&context.device);
            let _ = context.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_millis(500)),
            });
            drop(gl_turn);
            let _ = app_handle.emit(
                "wgpu-frame-ready",
                serde_json::json!({ "path": loaded_image.path }),
            );
            return Ok(b"WGPU_RENDER".to_vec());
        }

        let final_processed_image = Arc::new(final_processed_image);
        let final_rgba_image = match &*final_processed_image {
            DynamicImage::ImageRgba8(img) => img,
            _ => return Err("Expected Rgba8 image from GPU for encoding".to_string()),
        };

        let raw_bytes: &[u8] = final_rgba_image.as_raw();
        let rgba8_pixels: &[RGBA8] = raw_bytes.as_rgba();

        let img_ref = ImgRef::new(
            rgba8_pixels,
            final_rgba_image.width() as usize,
            final_rgba_image.height() as usize,
        );

        let step_start = std::time::Instant::now();

        // RapidRAW 35fdc7c9: src-tauri/src/lib.rs
        let encode_result = crate::mods::preview_jpeg::encode_rgba(img_ref, jpeg_quality, true);

        match encode_result {
            Ok(jpeg_bytes) => {
                if is_interactive {
                    let (roi_w, roi_h) = final_rgba_image.dimensions();
                    let (rx, ry) = if let Some(r) = pixel_roi {
                        (r.x, r.y)
                    } else {
                        (0, 0)
                    };

                    let mut response = Vec::with_capacity(24 + jpeg_bytes.len());
                    response.extend_from_slice(&rx.to_le_bytes());
                    response.extend_from_slice(&ry.to_le_bytes());
                    response.extend_from_slice(&roi_w.to_le_bytes());
                    response.extend_from_slice(&roi_h.to_le_bytes());
                    response.extend_from_slice(&preview_width.to_le_bytes());
                    response.extend_from_slice(&preview_height.to_le_bytes());
                    response.extend_from_slice(&jpeg_bytes);

                    log::info!(
                        "[process_preview_job] interactive ROI {}x{} encode in {:.2?}, total {:.2?}",
                        roi_w,
                        roi_h,
                        step_start.elapsed(),
                        fn_start.elapsed()
                    );
                    Ok(response)
                } else {
                    let (width, height) = final_rgba_image.dimensions();
                    log::info!(
                        "[process_preview_job] full {}x{} q={} encode in {:.2?}, total {:.2?}",
                        width,
                        height,
                        jpeg_quality,
                        step_start.elapsed(),
                        fn_start.elapsed()
                    );
                    Ok(jpeg_bytes)
                }
            }
            Err(e) => Err(format!("Failed to encode preview: {}", e)),
        }
    } else {
        log::error!(
            "[process_preview_job] processing failed after {:.2?}",
            fn_start.elapsed()
        );
        Err("Processing failed".to_string())
    }
}

fn start_analytics_worker(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<AppState>();
    let (tx, rx): (Sender<AnalyticsJob>, Receiver<AnalyticsJob>) = mpsc::channel();
    *state.analytics_worker_tx.lock().unwrap() = Some(tx);

    std::thread::spawn(move || {
        while let Ok(mut job) = rx.recv() {
            while let Ok(latest) = rx.try_recv() {
                job = latest;
            }

            // Argentum: the histogram of the picture judged in Melissa RGB, counted on
            // the GPU (mods/judge.rs).
            let histogram_data = job.counts.as_ref().map(image_processing::histogram_of_counts);

            // RapidRAW cc8200a9: src-tauri/src/lib.rs - read where the frame is.
            let waveform_data = match &job.frame {
                Some(frame) if job.compute_waveform => image_processing::calculate_waveform(
                    frame,
                    job.active_waveform_channel.as_deref(),
                )
                .ok(),
                _ => None,
            };

            if histogram_data.is_some() || waveform_data.is_some() {
                let _ = app_handle.emit(
                    "analytics-update",
                    serde_json::json!({
                        "path": job.path,
                        "histogram": histogram_data,
                        "waveform": waveform_data,
                    }),
                );
            }
        }
    });
}

fn start_preview_worker(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<AppState>();
    let (tx, rx): (Sender<PreviewJob>, Receiver<PreviewJob>) = mpsc::channel();

    *state.preview_worker_tx.lock().unwrap() = Some(tx);

    std::thread::spawn(move || {
        crate::mods::preview_worker::serve_latest(rx, |job: PreviewJob| {
            let state = app_handle.state::<AppState>();
            let responder = job.responder;
            match process_preview_job(
                &app_handle,
                state,
                job.adjustments,
                job.is_interactive,
                job.target_resolution,
                job.roi,
                job.request_analytics,
                job.compute_waveform,
                job.active_waveform_channel.as_deref(),
            ) {
                Ok(bytes) => {
                    let _ = responder.send(bytes);
                }
                Err(e) => {
                    log::error!("Preview worker error: {}", e);
                }
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn apply_adjustments(
    js_adjustments: serde_json::Value,
    is_interactive: bool,
    target_resolution: Option<u32>,
    roi: Option<(f32, f32, f32, f32)>,
    request_analytics: bool,
    compute_waveform: bool,
    active_waveform_channel: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<Response, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();

    {
        let tx_guard = state.preview_worker_tx.lock().unwrap();
        if let Some(worker_tx) = tx_guard.as_ref() {
            let job = PreviewJob {
                adjustments: js_adjustments,
                is_interactive,
                target_resolution,
                roi,
                request_analytics,
                compute_waveform,
                active_waveform_channel,
                responder: tx,
            };
            worker_tx
                .send(job)
                .map_err(|e| format!("Failed to send to preview worker: {}", e))?;
        } else {
            return Err("Preview worker not running".to_string());
        }
    }

    match rx.await {
        Ok(bytes) => Ok(Response::new(bytes)),
        Err(_) => Err("Superseded or worker failed".to_string()),
    }
}

#[tauri::command]
async fn generate_uncropped_preview(
    js_adjustments: serde_json::Value,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    let context = get_or_init_gpu_context(&state, &app_handle)?;
    let mut adjustments_clone = js_adjustments.clone();
    hydrate_adjustments(&state, &mut adjustments_clone);

    let loaded_image = state
        .original_image
        .lock()
        .unwrap()
        .clone()
        .ok_or("No original image loaded")?;

    tokio::task::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        let path = loaded_image.path.clone();
        let is_raw = loaded_image.is_raw;
        let settings = load_settings(app_handle.clone()).unwrap_or_default();
        let target_dim = (settings
            .editor_preview_resolution
            .unwrap_or(DEFAULT_EDITOR_PREVIEW_PX) as f32) as u32;
        let rule = crate::mods::highlight_rule::rule_for(Some(&path)); // Argentum
        // RapidRAW 346a49eab: src-tauri/src/lib.rs (the preview size is part of the key)
        let base_key = crate::mods::cache_key::uncropped_base_key(
            calculate_visual_hash(&path, &adjustments_clone),
            rule,
            target_dim,
        );

        let pre_geometry_base = {
            let mut cache = state.geometry_cache.lock().unwrap();
            if let Some(cached) = cache.get(&base_key).cloned() {
                cached
            } else {
                let has_patches = adjustments_clone
                    .get("aiPatches")
                    .and_then(|v| v.as_array())
                    .is_some_and(|a| !a.is_empty());
                let patched_image = if has_patches {
                    Cow::Owned(
                        composite_patches_on_image(&loaded_image.image, &adjustments_clone, rule)
                            .unwrap_or_else(|_| loaded_image.image.as_ref().clone()),
                    )
                } else {
                    Cow::Borrowed(loaded_image.image.as_ref())
                };

                let relit_image = crate::relight::apply_relight(patched_image, &adjustments_clone, rule);
                let fogged_image = crate::fog::apply_fog(relit_image, &adjustments_clone, rule);
                let blurred_image =
                    crate::lens_blur::apply_lens_blur(fogged_image, &adjustments_clone, rule);

                let downscaled = downscale_f32_image(&blurred_image, target_dim, target_dim);

                if cache.len() > 5 {
                    cache.clear();
                }
                cache.insert(base_key, downscaled.clone());
                downscaled
            }
        };

        let scale_for_gpu = if loaded_image.image.width() > 0 {
            pre_geometry_base.width() as f32 / loaded_image.image.width() as f32
        } else {
            1.0
        };

        // The base is the linear image, as in the edit render, so lens vignetting is
        // corrected at its full amount here too. The old 0.4 / 0.8 damping was for a
        // gamma-baked base this preview no longer uses (issue #529).
        // RapidRAW f9d95eaa7: src-tauri/src/lib.rs (same removal upstream).
        let params = crate::image_processing::get_geometry_params_from_json(&adjustments_clone, rule);

        let warped_image = warp_image_geometry(&pre_geometry_base, params);
        let orientation_steps = adjustments_clone["orientationSteps"].as_u64().unwrap_or(0) as u8;
        let flipped_image = apply_flip(
            apply_coarse_rotation(Cow::Owned(warped_image), orientation_steps),
            adjustments_clone["flipHorizontal"]
                .as_bool()
                .unwrap_or(false),
            adjustments_clone["flipVertical"].as_bool().unwrap_or(false),
        )
        .into_owned();

        let (preview_width, preview_height) = flipped_image.dimensions();

        // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
        let mask_definitions: Vec<MaskDefinition> =
            crate::mods::mask_anchor::mask_definitions(&adjustments_clone, rule);

        let mask_bitmaps: Vec<Arc<ImageBuffer<Luma<u8>, Vec<u8>>>> = mask_definitions
            .iter()
            .filter_map(|def| {
                get_cached_or_generate_mask(
                    &state,
                    &path,
                    def,
                    preview_width,
                    preview_height,
                    scale_for_gpu,
                    (0.0, 0.0),
                    &adjustments_clone,
                )
            })
            .collect();

        let render = resolve_render_options_from_handle(&app_handle, is_raw);
        let mut uncropped_adjustments = get_all_adjustments_from_json(
            &adjustments_clone,
            is_raw,
            loaded_image.as_shot,
            render,
            Some(path.as_str()),
        );
        uncropped_adjustments.global.show_clipping = 0;
        let lut = crate::mods::provider_look::lut_of_edit(&state, &adjustments_clone, &path);

        let full_hash = calculate_full_job_hash(&path, &adjustments_clone);

        if let Ok(processed_image) = process_and_get_dynamic_image(
            &context,
            &state,
            &flipped_image,
            full_hash,
            RenderRequest {
                adjustments: uncropped_adjustments,
                mask_bitmaps: &mask_bitmaps,
                lut,
                roi: None,
            },
            "generate_uncropped_preview",
        ) {
            let (width, height) = processed_image.dimensions();
            let rgb_pixels = processed_image.to_rgb8().into_vec();

            if let Ok(bytes) = Encoder::new(Preset::BaselineFastest)
                .quality(80)
                .encode_rgb(&rgb_pixels, width, height)
            {
                let base64_str = general_purpose::STANDARD.encode(&bytes);
                let data_url = format!("data:image/jpeg;base64,{}", base64_str);
                return Ok(data_url);
            }
        }

        Err("Failed to process uncropped preview".to_string())
    })
    .await
    .map_err(|e| format!("Task execution failed: {}", e))?
}

pub fn get_original_image(
    state: &tauri::State<AppState>,
) -> Result<(std::sync::Arc<image::DynamicImage>, bool), String> {
    let original_image_lock = state.original_image.lock().unwrap();
    let loaded_image = original_image_lock
        .as_ref()
        .ok_or("No original image loaded")?;
    Ok((
        std::sync::Arc::clone(&loaded_image.image),
        loaded_image.is_raw,
    ))
}

// Argentum: off the UI thread, it waits for a render - see mods/ui_thread.rs
#[tauri::command]
async fn generate_preset_preview(
    js_adjustments: serde_json::Value,
    app_handle: tauri::AppHandle,
) -> Result<Response, String> {
    tokio::task::spawn_blocking(move || {
        render_preset_preview(js_adjustments, app_handle.state(), app_handle.clone())
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))?
}

fn render_preset_preview(
    js_adjustments: serde_json::Value,
    state: tauri::State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<Response, String> {
    let context = get_or_init_gpu_context(&state, &app_handle)?;

    let loaded_image = state
        .original_image
        .lock()
        .unwrap()
        .clone()
        .ok_or("No original image loaded for preset preview")?;
    let is_raw = loaded_image.is_raw;
    let unique_hash = calculate_full_job_hash(&loaded_image.path, &js_adjustments);

    const PRESET_PREVIEW_DIM: u32 = 400;

    let (preview_image, scale_for_gpu, unscaled_crop_offset) =
        generate_transformed_preview(&state, &loaded_image, &js_adjustments, PRESET_PREVIEW_DIM)?;

    let (img_w, img_h) = preview_image.dimensions();

    // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
    let mask_definitions: Vec<MaskDefinition> =
        crate::mods::mask_anchor::mask_definitions(&js_adjustments, crate::mods::highlight_rule::rule_for(Some(&loaded_image.path)));

    let scaled_crop_offset = (
        unscaled_crop_offset.0 * scale_for_gpu,
        unscaled_crop_offset.1 * scale_for_gpu,
    );

    let mask_bitmaps: Vec<Arc<ImageBuffer<Luma<u8>, Vec<u8>>>> = mask_definitions
        .iter()
        .filter_map(|def| {
            get_cached_or_generate_mask(
                &state,
                &loaded_image.path,
                def,
                img_w,
                img_h,
                scale_for_gpu,
                scaled_crop_offset,
                &js_adjustments,
            )
        })
        .collect();

    let render = resolve_render_options_from_handle(&app_handle, is_raw);
    let mut all_adjustments = get_all_adjustments_from_json(
        &js_adjustments,
        is_raw,
        loaded_image.as_shot,
        render,
        Some(loaded_image.path.as_str()),
    );
    all_adjustments.global.show_clipping = 0;
    let lut = crate::mods::provider_look::lut_of_edit(&state, &js_adjustments, &loaded_image.path);

    let processed_image = process_and_get_dynamic_image(
        &context,
        &state,
        &preview_image,
        unique_hash,
        RenderRequest {
            adjustments: all_adjustments,
            mask_bitmaps: &mask_bitmaps,
            lut,
            roi: None,
        },
        "generate_preset_preview",
    )?;

    let mut buf = Cursor::new(Vec::new());
    processed_image
        .to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut buf, 80))
        .map_err(|e| e.to_string())?;

    Ok(Response::new(buf.into_inner()))
}

#[tauri::command]
async fn fetch_community_presets() -> Result<Vec<CommunityPreset>, String> {
    let client = reqwest::Client::new();
    let url = "https://raw.githubusercontent.com/CyberTimon/RapidRAW-Presets/main/manifest.json";

    let response = client
        .get(url)
        .header("User-Agent", mods::app_stamp::APP_NAME)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch manifest from GitHub: {}", e))?;

    if !response.status().is_success() {
        return Err(format!("GitHub returned an error: {}", response.status()));
    }

    let presets: Vec<CommunityPreset> = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse manifest.json: {}", e))?;

    Ok(presets)
}

#[tauri::command]
async fn generate_all_community_previews(
    image_paths: Vec<String>,
    presets: Vec<CommunityPreset>,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<HashMap<String, Vec<u8>>, String> {
    let context = get_or_init_gpu_context(&state, &app_handle)?;
    let mut results: HashMap<String, Vec<u8>> = HashMap::new();

    const TILE_DIM: u32 = 360;
    const PROCESSING_DIM: u32 = TILE_DIM * 2;

    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    let mut base_thumbnails: Vec<(DynamicImage, bool, crate::as_shot::AsShot, f32, String)> = Vec::new(); // Argentum: and which photo each came from
    for image_path in image_paths.iter() {
        let (source_path, _) = parse_virtual_path(image_path);
        let source_path_str = source_path.to_string_lossy().to_string();
        let image_bytes = fs::read(&source_path).map_err(|e| e.to_string())?;
        let original_image = crate::image_loader::load_base_image_from_bytes(
            &image_bytes,
            &source_path_str,
            true,
            &settings,
            None,
        )
        .map_err(|e| e.to_string())?;

        let is_raw = is_raw_file(&source_path_str);
        let (orig_w, orig_h) = original_image.dimensions();
        let (base_image, base_scale) = if orig_w > PROCESSING_DIM || orig_h > PROCESSING_DIM {
            let downscaled = downscale_f32_image(&original_image, PROCESSING_DIM, PROCESSING_DIM);
            let scale = downscaled.width() as f32 / orig_w as f32;
            (downscaled, scale)
        } else {
            (original_image, 1.0)
        };

        base_thumbnails.push((
            base_image,
            is_raw,
            crate::as_shot::as_shot(&source_path_str),
            base_scale,
            source_path_str, // Argentum
        ));
    }

    for preset in presets.iter() {
        let mut processed_tiles: Vec<RgbImage> = Vec::new();
        let js_adjustments = &preset.adjustments;

        let mut preset_hasher = DefaultHasher::new();
        preset.name.hash(&mut preset_hasher);
        let preset_hash = preset_hasher.finish();

        for (i, (base_image, is_raw, as_shot, base_scale, tile_path)) in
            base_thumbnails.iter().enumerate()
        {
            let mut scaled_adjustments = js_adjustments.clone();
            if let Some(crop_val) = scaled_adjustments.get_mut("crop")
                && let Ok(c) = serde_json::from_value::<Crop>(crop_val.clone())
            {
                *crop_val = serde_json::to_value(Crop {
                    x: c.x * (*base_scale as f64),
                    y: c.y * (*base_scale as f64),
                    width: c.width * (*base_scale as f64),
                    height: c.height * (*base_scale as f64),
                })
                .unwrap_or(serde_json::Value::Null);
            }

            let rule = crate::mods::highlight_rule::rule_for(Some(tile_path));
            let (transformed_image, _scaled_crop_offset) = crate::apply_all_transformations(
                Cow::Borrowed(base_image),
                &scaled_adjustments,
                rule,
            );
            let (img_w, img_h) = transformed_image.dimensions();

            // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
            let mask_definitions: Vec<MaskDefinition> =
                crate::mods::mask_anchor::mask_definitions(&scaled_adjustments, rule);

            let unscaled_crop_offset = js_adjustments
                .get("crop")
                .and_then(|c| serde_json::from_value::<Crop>(c.clone()).ok())
                .map_or((0.0, 0.0), |c| (c.x as f32, c.y as f32));
            let actual_scaled_crop_offset = (
                unscaled_crop_offset.0 * base_scale,
                unscaled_crop_offset.1 * base_scale,
            );

            // RapidRAW 26dbfbaf9: src-tauri/src/library/presets.rs (generate_all_community_previews).
            // Colour and luminance masks need the warped photo; without it they came out empty.
            let warped_image = build_warped_image_for_masks(
                base_image,
                *is_raw,
                &scaled_adjustments,
                &mask_definitions,
                rule,
            );
            let mask_bitmaps: Vec<Arc<ImageBuffer<Luma<u8>, Vec<u8>>>> = mask_definitions
                .iter()
                .filter_map(|def| {
                    generate_mask_bitmap_from(
                        def,
                        img_w,
                        img_h,
                        *base_scale,
                        actual_scaled_crop_offset,
                        warped_image.as_deref().map(|image| WarpedSource {
                            image,
                            units: *base_scale,
                        }),
                    )
                })
                .map(Arc::new)
                .collect();

            let render = resolve_render_options_from_handle(&app_handle, *is_raw);
            let all_adjustments = get_all_adjustments_from_json(
                &scaled_adjustments,
                *is_raw,
                *as_shot,
                render,
                Some(tile_path.as_str()),
            );
            let lut = crate::mods::provider_look::lut_of_edit(&state, js_adjustments, tile_path);

            let unique_hash = preset_hash.wrapping_add(i as u64);

            let processed_image_dynamic = crate::image_processing::process_and_get_dynamic_image(
                &context,
                &state,
                transformed_image.as_ref(),
                unique_hash,
                RenderRequest {
                    adjustments: all_adjustments,
                    mask_bitmaps: &mask_bitmaps,
                    lut,
                    roi: None,
                },
                "generate_all_community_previews",
            )?;

            let processed_image = processed_image_dynamic.to_rgb8();

            let (proc_w, proc_h) = processed_image.dimensions();
            let size = proc_w.min(proc_h);
            let cropped_processed_image = image::imageops::crop_imm(
                &processed_image,
                (proc_w - size) / 2,
                (proc_h - size) / 2,
                size,
                size,
            )
            .to_image();

            let final_tile = image::imageops::resize(
                &cropped_processed_image,
                TILE_DIM,
                TILE_DIM,
                image::imageops::FilterType::Lanczos3,
            );
            processed_tiles.push(final_tile);
        }

        let final_image_buffer = match processed_tiles.len() {
            1 => processed_tiles.remove(0),
            2 => {
                let mut canvas = RgbImage::new(TILE_DIM * 2, TILE_DIM);
                image::imageops::overlay(&mut canvas, &processed_tiles[0], 0, 0);
                image::imageops::overlay(&mut canvas, &processed_tiles[1], TILE_DIM as i64, 0);
                canvas
            }
            4 => {
                let mut canvas = RgbImage::new(TILE_DIM * 2, TILE_DIM * 2);
                image::imageops::overlay(&mut canvas, &processed_tiles[0], 0, 0);
                image::imageops::overlay(&mut canvas, &processed_tiles[1], TILE_DIM as i64, 0);
                image::imageops::overlay(&mut canvas, &processed_tiles[2], 0, TILE_DIM as i64);
                image::imageops::overlay(
                    &mut canvas,
                    &processed_tiles[3],
                    TILE_DIM as i64,
                    TILE_DIM as i64,
                );
                canvas
            }
            _ => continue,
        };

        let mut buf = Cursor::new(Vec::new());
        if final_image_buffer
            .write_with_encoder(JpegEncoder::new_with_quality(&mut buf, 75))
            .is_ok()
        {
            results.insert(preset.name.clone(), buf.into_inner());
        }
    }

    Ok(results)
}

#[tauri::command]
async fn save_temp_file(bytes: Vec<u8>) -> Result<String, String> {
    let mut temp_file = NamedTempFile::new().map_err(|e| e.to_string())?;
    temp_file.write_all(&bytes).map_err(|e| e.to_string())?;
    let (_file, path) = temp_file.keep().map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
async fn merge_hdr(
    paths: Vec<String>,
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    if paths.len() < 2 {
        return Err("Please select at least two images to merge.".to_string());
    }

    let hdr_result_handle = state.hdr_result.clone();
    let started = crate::mods::merge_results::generation();
    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    let mut frames = load_hdr_frames(&paths, &app_handle, &settings)?;
    assert_uniform_dimensions(&frames)?;
    align_hdr_frames(&mut frames, &app_handle);

    let images: Vec<HDRInput> = frames
        .iter()
        .map(|(path, img, exposure, gains)| {
            HDRInput::with_image(img, *exposure, *gains)
                .map_err(|e| format!("Failed to prepare HDR input for {}: {}", path, e))
        })
        .collect::<Result<Vec<HDRInput>, String>>()?;

    log::info!("Starting HDR merge of {} images", images.len());
    let mut hdr_merged = hdr_merge_images(&mut images.into()).map_err(|e| e.to_string())?;
    hdr_merged =
        image_hdr::stretch::apply_histogram_stretch(&hdr_merged).map_err(|e| e.to_string())?;
    hdr_merged = apply_linear_to_srgb(hdr_merged);
    log::info!("HDR merge completed");

    let mut buf = Cursor::new(Vec::new());
    if let Err(e) = hdr_merged.to_rgb8().write_to(&mut buf, ImageFormat::Png) {
        return Err(format!("Failed to encode hdr preview: {}", e));
    }

    let base64_str = general_purpose::STANDARD.encode(buf.get_ref());
    let final_base64 = format!("data:image/png;base64,{}", base64_str);

    let _ = app_handle.emit("hdr-progress", "Creating preview...");

    // Closed without saving meanwhile: nothing to keep or show.
    if !crate::mods::merge_results::store_if_current(&hdr_result_handle, started, hdr_merged) {
        return Ok(());
    }

    let _ = app_handle.emit(
        "hdr-complete",
        serde_json::json!({
            "base64": final_base64,
        }),
    );
    Ok(())
}

#[tauri::command]
async fn save_hdr(
    first_path_str: String,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let hdr_image = state.hdr_result.lock().unwrap().take().ok_or_else(|| {
        "No hdr image found in memory to save. It might have already been saved.".to_string()
    })?;

    let (first_path, _) = parse_virtual_path(&first_path_str);
    let parent_dir = first_path
        .parent()
        .ok_or_else(|| "Could not determine parent directory of the first image.".to_string())?;
    // RapidRAW 5e7882fe7: src-tauri/src/merge/mod.rs (a name that is not valid Unicode)
    let stem = crate::mods::merge_results::output_stem(&first_path, "hdr");

    let (extension, format, image_to_save) = if hdr_image.color().has_alpha() {
        (
            "png",
            ImageFormat::Png,
            DynamicImage::ImageRgba8(hdr_image.to_rgba8()),
        )
    } else if hdr_image.as_rgb32f().is_some() {
        ("tiff", ImageFormat::Tiff, hdr_image)
    } else {
        (
            "png",
            ImageFormat::Png,
            DynamicImage::ImageRgb8(hdr_image.to_rgb8()),
        )
    };

    // RapidRAW ea319a90: src-tauri/src/lib.rs (save_hdr through write_unique_output)
    let output_path = crate::mods::generated_image::save(
        parent_dir,
        &format!("{}_Hdr", stem),
        extension,
        &image_to_save,
        format,
        &first_path,
    )
    .map_err(|e| format!("Failed to save hdr image: {}", e))?;

    let (real_path, _) = crate::file_management::parse_virtual_path(&first_path_str);
    let _ =
        crate::exif_processing::write_rrexif_sidecar(&real_path.to_string_lossy(), &output_path);

    Ok(output_path.to_string_lossy().to_string())
}

#[tauri::command]
async fn save_collage(base64_data: String, first_path_str: String) -> Result<String, String> {
    let data_url_prefix = "data:image/png;base64,";
    if !base64_data.starts_with(data_url_prefix) {
        return Err("Invalid base64 data format".to_string());
    }
    let encoded_data = &base64_data[data_url_prefix.len()..];

    let decoded_bytes = general_purpose::STANDARD
        .decode(encoded_data)
        .map_err(|e| format!("Failed to decode base64: {}", e))?;

    let (first_path, _) = parse_virtual_path(&first_path_str);
    let parent_dir = first_path
        .parent()
        .ok_or_else(|| "Could not determine parent directory of the first image.".to_string())?;
    // RapidRAW 5e7882fe7: src-tauri/src/merge/mod.rs (a name that is not valid Unicode)
    let stem = crate::mods::merge_results::output_stem(&first_path, "collage");

    // RapidRAW ea319a90: src-tauri/src/lib.rs (save_collage through write_unique_output)
    let output_path = crate::mods::file_ops::write_unique_output(
        parent_dir,
        &format!("{}_Collage", stem),
        "png",
        |file| file.write_all(&decoded_bytes),
    )
    .map_err(|e| format!("Failed to save collage image: {}", e))?;

    Ok(output_path.to_string_lossy().to_string())
}

#[tauri::command]
async fn generate_preview_for_path(
    path: String,
    js_adjustments: Value,
    app_handle: tauri::AppHandle,
) -> Result<Response, String> {
    tokio::task::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        let context = get_or_init_gpu_context(&state, &app_handle)?;
        let (source_path, _) = parse_virtual_path(&path);
        let source_path_str = source_path.to_string_lossy().to_string();
        let is_raw = is_raw_file(&source_path_str);
        let settings = load_settings(app_handle.clone()).unwrap_or_default();
        let rule = crate::mods::highlight_rule::rule_for(Some(&path)); // Argentum

        let base_image = match read_file_mapped(&source_path) {
            Ok(mmap) => load_and_composite(
                &mmap,
                &source_path_str,
                &js_adjustments,
                false,
                &settings,
                None,
            )
            .map_err(|e| e.to_string())?,
            Err(e) => {
                log::warn!(
                    "Failed to memory-map file '{}': {}. Falling back to standard read.",
                    source_path_str,
                    e
                );
                let bytes = fs::read(&source_path).map_err(|io_err| io_err.to_string())?;
                load_and_composite(
                    &bytes,
                    &source_path_str,
                    &js_adjustments,
                    false,
                    &settings,
                    None,
                )
                .map_err(|e| e.to_string())?
            }
        };

        let (transformed_image, unscaled_crop_offset) =
            apply_all_transformations(Cow::Borrowed(&base_image), &js_adjustments, rule);
        let (img_w, img_h) = transformed_image.dimensions();
        // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
        let mask_definitions: Vec<MaskDefinition> =
            crate::mods::mask_anchor::mask_definitions(&js_adjustments, rule);

        let warped_image =
            build_warped_image_for_masks(&base_image, is_raw, &js_adjustments, &mask_definitions, rule);
        let mask_bitmaps: Vec<Arc<ImageBuffer<Luma<u8>, Vec<u8>>>> = mask_definitions
            .iter()
            .filter_map(|def| {
                generate_mask_bitmap(
                    def,
                    img_w,
                    img_h,
                    1.0,
                    unscaled_crop_offset,
                    warped_image.as_deref(),
                )
            })
            .map(Arc::new)
            .collect();

        let render = resolve_render_options(&settings, is_raw);
        let mut all_adjustments = get_all_adjustments_from_json(
            &js_adjustments,
            is_raw,
            crate::as_shot::as_shot(&source_path_str),
            render,
            Some(source_path_str.as_str()),
        );
        all_adjustments.global.show_clipping = 0;
        let lut = crate::mods::provider_look::lut_of_edit(&state, &js_adjustments, &source_path_str);
        let unique_hash = calculate_full_job_hash(&source_path_str, &js_adjustments);

        let final_image = process_and_get_dynamic_image(
            &context,
            &state,
            transformed_image.as_ref(),
            unique_hash,
            RenderRequest {
                adjustments: all_adjustments,
                mask_bitmaps: &mask_bitmaps,
                lut,
                roi: None,
            },
            "generate_preview_for_path",
        )?;

        // RapidRAW 35fdc7c9: src-tauri/src/lib.rs
        let rgba = final_image.into_rgba8();
        let (width, height) = rgba.dimensions();
        let pixels = ImgRef::new(rgba.as_raw().as_rgba(), width as usize, height as usize);
        let bytes = crate::mods::preview_jpeg::encode_rgba(pixels, 92, false)
            .map_err(|e| format!("Failed to encode with mozjpeg-rs: {}", e))?;

        Ok(Response::new(bytes))
    })
    .await
    .map_err(|e| format!("Task execution failed: {}", e))?
}

/// The open app's log, in the app's log folder.
const LOG_FILE: &str = "app.log";
/// A headless export's: it may run beside the open app, and must not empty its log.
const HEADLESS_LOG_FILE: &str = "headless-export.log";
const PREVIOUS_LOG_FILE: &str = "app.previous.log";

fn setup_logging(app_handle: &tauri::AppHandle, headless: bool) {
    let log_dir = match app_handle.path().app_log_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("Failed to get app log directory: {}", e);
            return;
        }
    };

    if let Err(e) = fs::create_dir_all(&log_dir) {
        eprintln!("Failed to create log directory at {:?}: {}", log_dir, e);
    }

    let log_file_path = log_dir.join(if headless {
        HEADLESS_LOG_FILE
    } else {
        LOG_FILE
    });

    if !headless {
        // Argentum: the last session's log, kept for when it ended without a word (mods/exit_trace.rs).
        let _ = fs::rename(&log_file_path, log_dir.join(PREVIOUS_LOG_FILE));
    }
    let log_file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&log_file_path)
        .ok();

    let var = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string());
    let level: log::LevelFilter = var.parse().unwrap_or(log::LevelFilter::Info);

    let mut dispatch = fern::Dispatch::new()
        .format(|out, message, record| {
            out.finish(format_args!(
                "{} [{}] {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.level(),
                message
            ))
        })
        .level(level)
        // fern panics when a stderr write fails (e.g. output piped into `head`),
        // and the panic hook below logs again, which aborts the process.
        .chain(fern::Output::call(|record| {
            let _ = writeln!(std::io::stderr(), "{}", record.args());
        }));

    if let Some(file) = log_file {
        dispatch = dispatch.chain(file);
    } else {
        eprintln!(
            "Failed to open log file at {:?}. Logging to console only.",
            log_file_path
        );
    }

    if let Err(e) = dispatch.apply() {
        eprintln!("Failed to apply logger configuration: {}", e);
    }

    mods::crash_log::install(&log_dir, headless);

    log::info!(
        "Logger initialized successfully. Log file at: {:?}",
        log_file_path
    );
}

#[tauri::command]
fn get_log_file_path(app_handle: tauri::AppHandle) -> Result<String, String> {
    let log_dir = app_handle.path().app_log_dir().map_err(|e| e.to_string())?;
    let log_file_path = log_dir.join(LOG_FILE);
    Ok(log_file_path.to_string_lossy().to_string())
}

#[tauri::command]
fn frontend_log(level: String, message: String) -> Result<(), String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let log_line = |line: &str| match level.to_lowercase().as_str() {
        "error" => log::error!("[frontend] {}", line),
        "warn" => log::warn!("[frontend] {}", line),
        "debug" => log::debug!("[frontend] {}", line),
        "trace" => log::trace!("[frontend] {}", line),
        _ => log::info!("[frontend] {}", line),
    };

    for line in trimmed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        log_line(line);
    }

    Ok(())
}

#[derive(Clone, Copy, Debug)]
struct MonitorBounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

fn available_monitor_bounds(window: &tauri::WebviewWindow) -> Vec<MonitorBounds> {
    window
        .available_monitors()
        .map(|monitors| {
            monitors
                .into_iter()
                .map(|monitor| {
                    let position = monitor.position();
                    let size = monitor.size();
                    MonitorBounds {
                        x: position.x,
                        y: position.y,
                        width: size.width,
                        height: size.height,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn saved_window_state_is_usable(
    state: &WindowState,
    monitors: &[MonitorBounds],
    scale_factor: f64,
) -> bool {
    let min_w = (800.0 * scale_factor) as u32;
    let min_h = (600.0 * scale_factor) as u32;

    if state.width < min_w || state.height < min_h {
        return false;
    }

    if monitors.is_empty() {
        return true;
    }

    let window_left = state.x as i64;
    let window_top = state.y as i64;
    let window_right = window_left + state.width as i64;
    let window_bottom = window_top + state.height as i64;

    monitors.iter().any(|monitor| {
        let monitor_left = monitor.x as i64;
        let monitor_top = monitor.y as i64;
        let monitor_right = monitor_left + monitor.width as i64;
        let monitor_bottom = monitor_top + monitor.height as i64;

        let overlap_width = window_right.min(monitor_right) - window_left.max(monitor_left);
        let overlap_height = window_bottom.min(monitor_bottom) - window_top.max(monitor_top);

        overlap_width >= 100 && overlap_height >= 100
    })
}

#[tauri::command]
fn frontend_ready(
    app_handle: tauri::AppHandle,
    window: tauri::Window,
    state: tauri::State<AppState>,
) -> Result<LaunchPayload, String> {
    let is_first_run = !state
        .window_setup_complete
        .swap(true, std::sync::atomic::Ordering::Relaxed);

    {
        #[cfg(any(windows, target_os = "linux"))]
        let mut should_maximize = false;
        #[cfg(any(windows, target_os = "linux"))]
        let mut should_fullscreen = false;
        #[cfg(not(any(windows, target_os = "linux")))]
        let _ = (&app_handle, is_first_run);

        #[cfg(any(windows, target_os = "linux"))]
        if is_first_run && let Ok(config_dir) = app_handle.path().app_config_dir() {
            let path = config_dir.join("window_state.json");

            if let Ok(contents) = std::fs::read_to_string(&path)
                && let Ok(saved_state) = serde_json::from_str::<WindowState>(&contents)
            {
                should_maximize = saved_state.maximized;
                should_fullscreen = saved_state.fullscreen;
            }
        }

        if let Err(e) = window.show() {
            log::error!("Failed to show window: {}", e);
        }
        // The window is up: parse the lens database now so the first photo rarely waits for it.
        // Tauri's runtime, not `tokio::` directly: this runs on the main thread, outside any
        // Tokio context, where `tokio::task::spawn_blocking` panics at start.
        if is_first_run {
            let app_handle = app_handle.clone();
            tauri::async_runtime::spawn_blocking(move || {
                app_handle.state::<AppState>().lens_db.get();
            });
        }
        if let Err(e) = window.set_focus() {
            log::error!("Failed to focus window: {}", e);
        }
        #[cfg(any(windows, target_os = "linux"))]
        if is_first_run {
            if should_maximize {
                let _ = window.maximize();
            }
            if should_fullscreen {
                let _ = window.set_fullscreen(true);
            }
        }
        // scripts/launch-check.mjs (CI) waits for this exact line.
        if is_first_run {
            log::info!("Launch check: frontend ready, window shown");
        }
    }

    let open_with_file = state.initial_file_path.lock().unwrap().take();
    let edit_session = state.pending_edit_session.lock().unwrap().take();
    if let Some(path) = &open_with_file {
        log::info!("Frontend is ready, returning initial path: {}", path);
    }
    if let Some(session) = &edit_session {
        log::info!(
            "Frontend is ready, returning external edit session for: {}",
            session.source
        );
    }
    Ok(LaunchPayload {
        open_with_file,
        edit_session,
        gpu_fallback: state.gpu_setup_mark.take_notice(),
    })
}

/// Runs the app; a panic that ends it shows where its crash log is.
pub fn run() {
    // RapidRAW fd48c2dc: src-tauri/src/lib.rs. Before any thread starts: ONNX reads floats in the C locale.
    mods::c_numeric_locale::force();
    mods::crash_log::run_catching(run_app);
}

fn run_app() {
    mods::startup_marks::begin();
    let _ = rayon::ThreadPoolBuilder::new()
        .stack_size(8 * 1024 * 1024)
        .build_global();

    let args: Vec<String> = std::env::args().skip(1).collect();
    // RapidRAW e6289a0c: src-tauri/src/lib.rs. A relative photo path opens from the caller's folder.
    let launch_req = resolve_gui_launch_paths(
        parse_launch_args(&args),
        &std::env::current_dir().unwrap_or_default(),
    );
    if let LaunchRequest::InvalidHeadless(error) = &launch_req {
        eprintln!("Headless export failed: {}", error);
        std::process::exit(2);
    }
    let is_headless = matches!(launch_req, LaunchRequest::HeadlessExport(_));
    mods::startup_marks::mark("args");

    let mut builder = tauri::Builder::default();

    #[cfg(target_os = "linux")]
    {
        if !is_headless {
            builder = builder.plugin(tauri_plugin_wayland_nvidia_quirk::init());
        }
    }

    {
        if !is_headless {
            builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
                log::info!(
                    "New instance launched with args: {:?}. Focusing main window.",
                    argv
                );
                if let Some(window) = app.get_webview_window("main") {
                    if let Err(e) = window.unminimize() {
                        log::error!("Failed to unminimize window: {}", e);
                    }
                    if let Err(e) = window.set_focus() {
                        log::error!("Failed to set focus on window: {}", e);
                    }
                }

                let forwarded_args = argv.get(1..).unwrap_or(&[]);
                // RapidRAW e6289a0c: src-tauri/src/lib.rs. Resolved against the second launch's folder.
                emit_launch_request(
                    app,
                    resolve_gui_launch_paths(
                        parse_launch_args(forwarded_args),
                        std::path::Path::new(&cwd),
                    ),
                );
            }));
        }
    }

    builder
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(PinchZoomDisablePlugin)
        .on_window_event(|window, event| if let tauri::WindowEvent::Resized(size) = event {
            mods::viewer_surface::apply_window_resize(window, *size); // Argentum: keeps the photo across minimise and restore
        })
        .setup(move |app| {
            #[cfg(feature = "tethering")]
            {
                std::thread::spawn(|| {
                    match gphoto2::Context::new() {
                        Ok(context) => {
                            log::info!("gphoto2 context initialized successfully.");
                            match gphoto2::Camera::autodetect(&context) {
                                Ok(cameras) => {
                                    log::info!("Found {} attached camera(s)", cameras.len());
                                }
                                Err(e) => log::warn!("Failed to autodetect cameras: {}", e),
                            }
                        }
                        Err(e) => log::error!("Failed to initialize gphoto2 context: {}", e),
                    }
                });
            }

            let state = app.state::<AppState>();

            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            {
                match launch_req.clone() {
                    LaunchRequest::EditSession(session) => {
                        log::info!("Initial launch with external edit session for: {}", session.source);
                        *state.pending_edit_session.lock().unwrap() = Some(session);
                    }
                    LaunchRequest::OpenFile(path) => {
                        log::info!("Initial open: Storing path {} for later.", path);
                        *state.initial_file_path.lock().unwrap() = Some(path);
                    }
                    _ => {}
                }
            }

            let app_handle = app.handle().clone();

            mods::startup::init(&app_handle, is_headless);
            mods::startup_marks::mark("startup init");

            if let Ok(cache_dir) = app_handle.path().app_cache_dir() {
                crate::exif_processing::initialize_cache_dir(cache_dir);
            }

            {
                let disks_app_handle = app_handle.clone();
                std::thread::spawn(move || {
                    let disks = sysinfo::Disks::new_with_refreshed_list();
                    let state = disks_app_handle.state::<AppState>();
                    *state.disks_cache.lock().unwrap() = Some(disks);
                });
            }

            let config_dir = app_handle.path().app_config_dir().expect("Failed to get config dir");

            {
                let state = app.state::<AppState>();
                state.gpu_setup_mark.set_path(config_dir.join(".gpu_init_crash_flag"));
            }

            let mut settings: AppSettings = load_settings(app_handle.clone()).unwrap_or_default();

            {
                let state = app.state::<AppState>();
                state.decoded_image_cache.lock().unwrap().set_budget_bytes(
                    mods::photo_cache_budget::budget_bytes(settings.decoded_photo_cache_mb),
                );
            }

            let last_gpu_run = {
                let state = app.state::<AppState>();
                state.gpu_setup_mark.check_last_run(settings.processing_backend.as_deref())
            };
            if matches!(last_gpu_run.fallback, Some(mods::gpu_setup_mark::Fallback::Saved { .. })) {
                settings.processing_backend = Some("gl".to_string());
                let _ = crate::save_settings(settings.clone(), app_handle.clone());
            }
            let gpu_backend = app.state::<AppState>().gpu_setup_mark.running_backend().to_string();

            // Only where the files are; they are parsed on first use (mods/lens_db.rs).
            app.state::<AppState>()
                .lens_db
                .set_dir(lens_correction::lensfun_db_dir(&app_handle));

            unsafe {
                if is_headless {
                    mods::headless_gpu::mark_headless(); // Argentum: picks its own backend
                } else if gpu_backend != "auto" {
                    std::env::set_var("WGPU_BACKEND", &gpu_backend);
                }

                #[cfg(target_os = "linux")]
                {
                    if settings.linux_gpu_optimization.unwrap_or(false) {
                        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
                        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
                        std::env::set_var("NODEVICE_SELECT", "1");
                    }
                }

                {
                    let resource_path = app_handle
                        .path()
                        .resolve("resources", tauri::path::BaseDirectory::Resource)
                        .expect("failed to resolve resource directory");

                    let ort_library_name = {
                        #[cfg(target_os = "windows")]
                        { "onnxruntime.dll" }
                        #[cfg(target_os = "linux")]
                        { "libonnxruntime.so" }
                        #[cfg(target_os = "macos")]
                        { "libonnxruntime.dylib" }
                        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
                        { "libonnxruntime.so" }
                    };
                    let ort_library_path = resource_path.join(ort_library_name);
                    std::env::set_var("ORT_DYLIB_PATH", &ort_library_path);
                    cli_eprintln!("Set ORT_DYLIB_PATH to: {}", ort_library_path.display());
                }
            }

            setup_logging(&app_handle, is_headless);
            if !is_headless && let Ok(log_dir) = app_handle.path().app_log_dir() {
                mods::exit_trace::begin(&log_dir, &format!("backend {gpu_backend}"));
            }
            mods::startup_marks::mark("settings and logging");

            if let Some(note) = last_gpu_run.note {
                log::warn!("{}", note);
                if let Ok(log_dir) = app_handle.path().app_log_dir()
                    && let Err(e) = mods::gpu_setup_mark::keep_record(&log_dir, &note)
                {
                    log::warn!("Could not keep the GPU fallback record: {}", e);
                }
            }

            if gpu_backend != "auto" {
                log::info!("Applied processing backend: {}", gpu_backend);
            }

            #[cfg(target_os = "linux")]
            if settings.linux_gpu_optimization.unwrap_or(false) {
                log::info!("Applied Linux Compatibility Mode (forced software compositing).");
            } else {
                log::info!(
                    "Wayland Nvidia quirk status: {:?}",
                    tauri_plugin_wayland_nvidia_quirk::status()
                );
            }

            // RapidRAW d01150362: src-tauri/src/lib.rs (before the headless branch, so a
            // command-line export can read a .jxl)
            jxl_oxide::integration::register_image_decoding_hook();

            match launch_req {
                LaunchRequest::HeadlessExport(session) => {
                    let app_handle_clone = app_handle.clone();
                    tauri::async_runtime::spawn(async move {
                        match crate::export_processing::run_headless_export(session, app_handle_clone.clone()).await {
                            Ok(_) => {
                                cli_eprintln!("Headless export completed successfully.");
                                app_handle_clone.exit(0);
                            }
                            Err(e) => {
                                cli_eprintln!("Headless export failed: {}", e);
                                set_process_exit_code(1);
                                app_handle_clone.exit(1);
                            }
                        }
                    });

                    return Ok(());
                }
                LaunchRequest::InvalidHeadless(_) => unreachable!("invalid headless arguments exit before app setup"),
                _ => {}
            }

            start_preview_worker(app_handle.clone());
            start_analytics_worker(app_handle.clone());
            file_management::start_thumbnail_workers(app_handle.clone());
            file_management::start_metadata_workers(app_handle.clone());
            mods::startup_marks::mark("workers");

            let window_cfg = app.config().app.windows.first().unwrap().clone();
            let decorations = settings.decorations.unwrap_or(window_cfg.decorations);

            let main_window_cfg = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .expect("Main window config not found")
                .clone();

            // Argentum: a run that died can still hold the WebView2 profile (mods/window_build.rs).
            let webview_profile = mods::window_build::profile_dir(
                &app.path().app_local_data_dir().unwrap_or_default(),
            );
            let window = mods::window_build::build_with_recovery(
                &webview_profile,
                || {
                    tauri::WebviewWindowBuilder::from_config(app.handle(), &main_window_cfg)?
                        .decorations(decorations)
                        .visible(false)
                        .build()
                },
                mods::window_build::close_leftovers,
                mods::window_build::WAIT,
            )
            .expect("Failed to build window");
            mods::startup_marks::mark("window built");

            {
                let app_state = app.state::<AppState>();
                if let Err(error) = get_or_init_gpu_context(&app_state, app.handle()) {
                    log::warn!(
                        "GPU pre-initialization failed (editing and thumbnails may be degraded): {}",
                        error
                    );
                }
                mods::startup_marks::mark("gpu context");

                let scale = window.scale_factor().unwrap_or(1.0);
                let default_w = (1280.0 * scale) as u32;
                let default_h = (720.0 * scale) as u32;

                let mut initial_normal_rect = (default_w, default_h, 100i32, 100i32);
                let mut state_loaded = false;

                if let Ok(config_dir) = app.path().app_config_dir() {
                    let path = config_dir.join("window_state.json");
                    if let Ok(contents) = std::fs::read_to_string(&path)
                        && let Ok(state) = serde_json::from_str::<WindowState>(&contents)
                    {
                        let monitor_bounds = available_monitor_bounds(&window);
                        let monitor_size = window.current_monitor().ok().flatten().map(|m| *m.size());

                        let is_maximized_size = monitor_size.map(|m| {
                            state.width >= m.width.saturating_sub(60) && state.height >= m.height.saturating_sub(60)
                        }).unwrap_or(false);

                        if saved_window_state_is_usable(&state, &monitor_bounds, scale) && !is_maximized_size {
                            initial_normal_rect = (state.width, state.height, state.x, state.y);
                            state_loaded = true;

                            let _ = window.set_size(tauri::Size::Physical(
                                tauri::PhysicalSize::new(state.width, state.height),
                            ));
                            let _ = window.set_position(tauri::Position::Physical(
                                tauri::PhysicalPosition::new(state.x, state.y),
                            ));
                        }
                    }
                }

                if !state_loaded {
                    let (mut w, mut h) = (1280.0_f64, 720.0_f64);
                    if let Some(m) = window.current_monitor().ok().flatten() {
                        let ms = m.size().to_logical::<f64>(m.scale_factor());
                        w = w.min(ms.width - 80.0).max(800.0);
                        h = h.min(ms.height - 120.0).max(600.0);
                    }

                    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(w, h)));
                    let _ = window.center();

                    initial_normal_rect.0 = (w * scale) as u32;
                    initial_normal_rect.1 = (h * scale) as u32;
                    if let Ok(pos) = window.outer_position() {
                        initial_normal_rect.2 = pos.x;
                        initial_normal_rect.3 = pos.y;
                    }
                }

                let window_failsafe = window.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                    if let Ok(false) = window_failsafe.is_visible() {
                        log::warn!(
                            "Frontend failed to report ready within timeout. Forcing window visibility."
                        );
                        let _ = window_failsafe.show();
                        let _ = window_failsafe.set_focus();
                    }
                });

                let pending_window_state = Arc::new(Mutex::new(None::<WindowState>));
                let pending_state_for_saver = Arc::clone(&pending_window_state);
                let app_handle_for_saver = app.handle().clone();

                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_millis(500)).await;

                        let state_to_save = {
                            let mut lock = pending_state_for_saver.lock().unwrap();
                            lock.take()
                        };

                        if let Some(state) = state_to_save
                            && let Ok(config_dir) = app_handle_for_saver.path().app_config_dir()
                        {
                            let path = config_dir.join("window_state.json");
                            let _ = std::fs::create_dir_all(&config_dir);
                            if let Ok(json) = serde_json::to_string(&state) {
                                let _ = crate::mods::atomic_write::write_atomic(&path, json);
                            }
                        }
                    }
                });

                let window_for_handler = window.clone();
                let pending_state_for_handler = Arc::clone(&pending_window_state);
                let last_normal_rect = Arc::new(Mutex::new(initial_normal_rect));
                let last_normal_rect_handler = Arc::clone(&last_normal_rect);

                window.on_window_event(move |event| match event {
                    tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
                        mods::display_monitor::refresh_after_window_change(); // Argentum: the window may be on another screen now
                        #[cfg(any(windows, target_os = "linux"))]
                        let maximized = window_for_handler.is_maximized().unwrap_or(false);
                        #[cfg(not(any(windows, target_os = "linux")))]
                        let maximized = false;

                        #[cfg(any(windows, target_os = "linux"))]
                        let fullscreen = window_for_handler.is_fullscreen().unwrap_or(false);
                        #[cfg(not(any(windows, target_os = "linux")))]
                        let fullscreen = false;

                        if window_for_handler.is_minimized().unwrap_or(false) {
                            return;
                        }

                        let mut normal = last_normal_rect_handler.lock().unwrap();

                        if !maximized && !fullscreen {
                            let (curr_w, curr_h) = window_for_handler
                                .outer_size()
                                .map(|s| (s.width, s.height))
                                .unwrap_or((0, 0));

                            let event_scale = window_for_handler.scale_factor().unwrap_or(1.0);
                            let min_w = (800.0 * event_scale) as u32;
                            let min_h = (600.0 * event_scale) as u32;

                            let is_maximize_in_progress = window_for_handler
                                .current_monitor()
                                .ok()
                                .flatten()
                                .map(|m| {
                                    let ms = m.size();
                                    curr_w >= ms.width.saturating_sub(20) && curr_h >= ms.height.saturating_sub(20)
                                })
                                .unwrap_or(false);

                            if !is_maximize_in_progress && curr_w >= min_w && curr_h >= min_h {
                                normal.0 = curr_w;
                                normal.1 = curr_h;

                                if let Ok(position) = window_for_handler.outer_position() {
                                    normal.2 = position.x;
                                    normal.3 = position.y;
                                }
                            }
                        }

                        let state = WindowState {
                            width: normal.0,
                            height: normal.1,
                            x: normal.2,
                            y: normal.3,
                            maximized,
                            fullscreen,
                        };

                        *pending_state_for_handler.lock().unwrap() = Some(state);
                    }
                    tauri::WindowEvent::CloseRequested { .. } => {
                        mods::exit_trace::note("close requested");
                        mods::close_failsafe::arm(&window_for_handler); // Argentum: the page may not answer
                    }
                    tauri::WindowEvent::Destroyed => mods::exit_trace::note("window destroyed"),
                    _ => {}
                });
            }

            mods::startup_marks::mark("window state");
            mods::startup_marks::report();
            crate::register_exit_handler();
            Ok(())
        })
        .manage(AppState {
            window_setup_complete: AtomicBool::new(false),
            gpu_setup_mark: Default::default(),
            original_image: Mutex::new(None),
            cached_preview: Mutex::new(None),
            gpu_context: Mutex::new(None),
            gpu_image_cache: Mutex::new(None),
            gpu_processor: Mutex::new(None),
            ai_state: Mutex::new(None),
            ai_init_lock: TokioMutex::new(()),
            active_ai_tasks: Mutex::new(HashMap::new()),
            export_task_token: Arc::new(Mutex::new(None)),
            hdr_result: Arc::new(Mutex::new(None)),
            panorama_result: Arc::new(Mutex::new(None)),
            focus_stack_result: Arc::new(Mutex::new(None)),
            lut_cache: Mutex::new(mods::lut_cache::LutCache::default()),
            initial_file_path: Mutex::new(None),
            pending_edit_session: Mutex::new(None),
            thumbnail_cancellation_token: Arc::new(AtomicBool::new(false)),
            thumbnail_progress: Mutex::new(ThumbnailProgressTracker { total: 0, completed: 0 }),
            preview_worker_tx: Mutex::new(None),
            analytics_worker_tx: Mutex::new(None),
            mask_cache: Mutex::new(crate::mods::mask_cache::MaskCache::default()),
            patch_cache: Mutex::new(HashMap::new()),
            geometry_cache: Mutex::new(HashMap::new()),
            thumbnail_geometry_cache: Mutex::new(Default::default()),
            lens_db: Default::default(),
            load_image_generation: Arc::new(AtomicUsize::new(0)),
            full_warped_cache: Mutex::new(None),
            patched_cache: Mutex::new(None),
            patched_warped_cache: Mutex::new(None),
            working_cache: Mutex::new(None),
            effects_cache: Mutex::new(None),
            full_transformed_cache: Mutex::new(None),
            decoded_image_cache: Mutex::new(DecodedImageCache::new(mods::photo_cache_budget::budget_bytes(None))),
            thumbnail_manager: ThumbnailManager::new(),
            metadata_manager: MetadataManager::new(),
            disks_cache: Mutex::new(None),
            disks_cache_refreshing: AtomicBool::new(false),
            camera_session: Mutex::new(camera_tethering::CameraSession::new()),
        })
        .invoke_handler(tauri::generate_handler![
            apply_adjustments,
            generate_preview_for_path,
            generate_preset_preview,
            generate_uncropped_preview,
            get_log_file_path,
            frontend_log,
            save_collage,
            merge_hdr,
            save_hdr,
            mods::merge_results::discard_merge_results,
            lut_processing::load_and_parse_lut,
            lut_processing::list_luts,
            lut_processing::list_lut_libraries,
            lut_processing::create_lut_library,
            lut_processing::rename_lut_library,
            lut_processing::delete_lut_library,
            lut_processing::set_lut_library,
            lut_processing::import_luts,
            lut_processing::remove_lut,
            lut_processing::generate_lut_previews,
            fetch_community_presets,
            generate_all_community_previews,
            save_temp_file,
            get_image_dimensions,
            frontend_ready,
            cancel_thumbnail_generation,
            update_wgpu_transform,
            cache_utils::clear_session_caches,
            cache_utils::clear_image_caches,
            app_settings::load_settings,
            app_settings::save_settings,
            app_settings::is_tethering_supported,
            ai_commands::generate_ai_subject_mask,
            mods::dispatch::ag,
            ai_commands::precompute_ai_subject_mask,
            ai_commands::generate_ai_foreground_mask,
            ai_commands::generate_ai_sky_mask,
            ai_commands::generate_ai_depth_mask,
            ai_commands::check_ai_connector_status,
            ai_commands::test_ai_connector_connection,
            ai_commands::generate_full_image_depth_map,
            ai_commands::generate_relight_normal_map,
            ai_commands::cancel_ai_task,
            apple_raw::is_raw9_available,
            inpainting::invoke_generative_replace_with_mask_def,
            inpainting::generate_manual_cleanup_patch,
            inpainting::generate_liquify_patch,
            inpainting::generate_retouch_patch,
            focus_stacking::stitch_focus_stack,
            focus_stacking::save_focus_stack,
            image_loader::load_image,
            image_loader::is_image_cached,
            panorama_stitching::stitch_panorama,
            panorama_stitching::save_panorama,
            export_processing::export_images,
            export_processing::cancel_export,
            export_processing::estimate_export_sizes,
            image_processing::calculate_auto_adjustments,
            image_processing::sample_white_balance,
            auto_straighten::calculate_auto_straighten,
            file_management::apply_auto_straighten_to_paths,
            mask_generation::generate_mask_overlay,
            file_management::update_exif_fields,
            file_management::get_supported_file_types,
            file_management::read_exif_for_paths,
            file_management::list_images_in_dir,
            file_management::list_images_recursive,
            file_management::get_folder_tree,
            file_management::get_folder_children,
            file_management::get_pinned_folder_trees,
            file_management::update_thumbnail_queue,
            file_management::create_folder,
            file_management::delete_folder,
            file_management::copy_files,
            file_management::move_files,
            file_management::rename_folder,
            file_management::rename_files,
            file_management::duplicate_file,
            file_management::show_in_finder,
            file_management::delete_files_from_disk,
            file_management::delete_permanently,
            file_management::delete_files_with_associated,
            file_management::save_metadata_and_update_thumbnail,
            file_management::apply_adjustments_to_paths,
            file_management::load_metadata,
            file_management::load_presets,
            file_management::save_presets,
            file_management::reset_adjustments_for_paths,
            file_management::apply_auto_lens_correction_to_paths,
            file_management::apply_auto_adjustments_to_paths,
            file_management::handle_import_presets_from_file,
            file_management::handle_import_legacy_presets_from_file,
            file_management::handle_import_presets_from_files,
            file_management::handle_export_presets_to_file,
            file_management::save_community_preset,
            file_management::clear_all_sidecars,
            file_management::clear_thumbnail_cache,
            file_management::set_color_label_for_paths,
            file_management::set_rating_for_paths,
            file_management::set_flag_for_paths,
            file_management::create_virtual_copy,
            tagging::add_tag_for_paths,
            tagging::remove_tag_for_paths,
            lens_correction::get_lensfun_makers,
            lens_correction::get_lensfun_lenses_for_maker,
            lens_correction::autodetect_lens,
            lens_correction::get_lens_distortion_params,
            negative_conversion::preview_negative_conversion,
            negative_conversion::convert_negatives,
            camera_tethering::tether_list_cameras,
            camera_tethering::tether_connect,
            camera_tethering::tether_get_settings,
            camera_tethering::tether_set_setting,
            camera_tethering::tether_capture,
            camera_tethering::tether_get_preview,
            camera_tethering::tether_autofocus,
            guided_perspective::calculate_guided_perspective,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(#[allow(unused_variables)] |app_handle, event| {
            match event {
                #[cfg(target_os = "macos")]
				tauri::RunEvent::Opened { urls } => {
				    if let Some(url) = urls.first()
				        && let Ok(path) = url.to_file_path()
				        && let Some(path_str) = path.to_str()
				    {
				        let state = app_handle.state::<AppState>();

				        if state
				            .window_setup_complete
				            .load(std::sync::atomic::Ordering::Relaxed)
				        {
				            if let Some(window) = app_handle.get_webview_window("main") {
				                let _ = window.unminimize();
				                let _ = window.show();
				                let _ = window.set_focus();
				            }

				            log::info!("macOS runtime open: Opening {}.", path_str);

				            emit_launch_request(
				                app_handle,
				                LaunchRequest::OpenFile(path_str.to_string()),
				            );
				        } else {
				            *state.initial_file_path.lock().unwrap() =
				                Some(path_str.to_string());

				            log::info!(
				                "macOS initial open: Stored path {} for later.",
				                path_str
				            );
				        }
				    }
				}
                tauri::RunEvent::ExitRequested { api, code, .. } => {
                    api.prevent_exit();
                    let code = resolve_exit_code(code, process_exit_code());
                    mods::exit_trace::note("exit requested");
                    mods::lut_provider::stop_all();
                    mods::exit_trace::exited(code); // last: a hang above is not a clean exit

                    #[cfg(target_os = "macos")]
                    unsafe { libc::_exit(code); }

                    #[cfg(not(target_os = "macos"))]
                    std::process::exit(code);
                }
                tauri::RunEvent::Exit => {
                    let code = process_exit_code();
                    mods::lut_provider::stop_all();
                    mods::exit_trace::exited(code); // last: a hang above is not a clean exit

                    #[cfg(target_os = "macos")]
                    unsafe { libc::_exit(code); }

                    #[cfg(not(target_os = "macos"))]
                    std::process::exit(code);
                }
                _ => {}
            }
        });
}
