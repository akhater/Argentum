use crate::mods::lock_recover::LockRecover;
use std::borrow::Cow;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::codecs::png::PngEncoder;
use image::{
    DynamicImage, GenericImageView, GrayImage, ImageBuffer, ImageEncoder, ImageFormat, Luma,
    imageops,
};
use jxl_encoder::{
    LossyConfig, PixelLayout,
    api::{calibrated_jxl_quality, quality_to_distance},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::Emitter;
use tauri::Manager;

use crate::AppState;
use crate::exif_processing;
use crate::file_management::{parse_virtual_path, read_file_mapped, sidecar_for, split_virtual_path};
use crate::formats::is_raw_file;
use crate::image_loader::{composite_patches_on_image, load_and_composite, load_base_image_from_bytes};
use crate::image_processing::{
    AllAdjustments, Crop, GpuContext, RenderOptions, RenderRequest, downscale_f32_image,
    get_all_adjustments_from_json, get_or_init_gpu_context, process_and_get_dynamic_image,
    resolve_render_options_from_handle,
};
use crate::lut_processing::{convert_image_to_cube_lut, generate_identity_lut_image};
use crate::mask_generation::{MaskDefinition, build_warped_image_for_masks, generate_mask_bitmap};

use crate::as_shot::as_shot;
use crate::cache_utils::calculate_full_job_hash;
use crate::mods::{
    export_at_size, export_batch, jxl_export, rm_output_sharpening, rm_resize_fit, worker_budget,
    export_metadata::write_export_metadata,
    export_precision::{
        Precision, TiffDepth, encode_tiff, overlay_preserving_precision, render_for_estimate,
        render_for_export,
        set_runtime_depth,
    },
    provider_look::lut_of_edit,
};
use crate::{
    DEFAULT_EDITOR_PREVIEW_PX, apply_all_transformations, generate_transformed_preview,
    get_cached_or_generate_mask, hydrate_adjustments, load_settings,
};

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ResizeMode {
    #[default]
    LongEdge,
    ShortEdge,
    Width,
    Height,
    // Argentum: RAWmakase's Resize to Fit sizes (mods/rm_resize_fit.rs). The
    // four above are today's, and mean what they always meant.
    /// Within `value` x `height_px` pixels, as given.
    WidthHeight,
    /// Within `value` x `height_px` pixels, either way round.
    Dimensions,
    /// `megapixels` million pixels.
    Megapixels,
    /// `percent` of the photo's own size.
    Percent,
    /// Within `width_mm` x `height_mm` at the export's resolution, either way round.
    PrintSize,
}

/// The numbers the new Resize to Fit sizes take besides `ResizeOptions::value`;
/// the export panel keeps them with its other settings and in presets.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FitValues {
    /// The box's height in pixels (WidthHeight, Dimensions).
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub height_px: Option<u32>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub megapixels: Option<f64>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub percent: Option<f64>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub width_mm: Option<f64>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub height_mm: Option<f64>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResizeOptions {
    pub mode: ResizeMode,
    /// Pixels: the edge, or the box's width. The new sizes that are not
    /// pixels leave it 0.
    pub value: u32,
    pub dont_enlarge: bool,
    /// Flat in the request, as before they were grouped.
    #[serde(flatten)]
    pub fit_values: FitValues,
}

impl ResizeOptions {
    /// What the headless `--fit` flag names: `dimensions:1080x1350` (pixels),
    /// `megapixels:12`, `percent:50` or `print:15x10` (centimetres, at the
    /// export's resolution). Never enlarges, as the headless long edge.
    pub fn from_fit_flag(spec: &str) -> Result<Self, String> {
        let bad = || {
            format!(
                "Invalid --fit '{spec}'; expected dimensions:WxH, megapixels:N, percent:N or print:WxH (cm)."
            )
        };
        let (kind, rest) = spec.split_once(':').ok_or_else(bad)?;
        let pair = |text: &str| -> Option<(f64, f64)> {
            let (a, b) = text.split_once(['x', 'X'])?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        };
        let mut options = Self { dont_enlarge: true, ..Self::default() };
        match kind.to_ascii_lowercase().as_str() {
            "dimensions" => {
                let (w, h) = pair(rest).ok_or_else(bad)?;
                options.mode = ResizeMode::Dimensions;
                options.value = w as u32;
                options.fit_values.height_px = Some(h as u32);
            }
            "megapixels" => {
                options.mode = ResizeMode::Megapixels;
                options.fit_values.megapixels = Some(rest.trim().parse().map_err(|_| bad())?);
            }
            "percent" => {
                options.mode = ResizeMode::Percent;
                options.fit_values.percent = Some(rest.trim().parse().map_err(|_| bad())?);
            }
            "print" => {
                let (w, h) = pair(rest).ok_or_else(bad)?;
                options.mode = ResizeMode::PrintSize;
                options.fit_values.width_mm = Some(w * 10.0);
                options.fit_values.height_mm = Some(h * 10.0);
            }
            _ => return Err(bad()),
        }
        match options.fit() {
            Some(Ok(fit)) => fit.validate(false).map(|()| options),
            _ => Err(bad()),
        }
    }

    /// The Resize to Fit size these ask for, or None for today's four
    /// (an edge, a width, a height). A size that is missing its numbers is an
    /// error, not a default.
    fn fit(&self) -> Option<Result<rm_resize_fit::Fit, String>> {
        use rm_resize_fit::Fit;
        let missing = |what: &str| Err(format!("The resize size needs its {what}."));
        Some(match self.mode {
            ResizeMode::LongEdge | ResizeMode::ShortEdge | ResizeMode::Width | ResizeMode::Height => {
                return None;
            }
            ResizeMode::WidthHeight | ResizeMode::Dimensions => match self.fit_values.height_px {
                None => missing("height"),
                Some(height_px) if matches!(self.mode, ResizeMode::WidthHeight) => {
                    Ok(Fit::WidthHeight { width_px: self.value, height_px })
                }
                Some(height_px) => Ok(Fit::Dimensions { width_px: self.value, height_px }),
            },
            ResizeMode::Megapixels => match self.fit_values.megapixels {
                Some(megapixels) => Ok(Fit::Megapixels { megapixels }),
                None => missing("megapixels"),
            },
            ResizeMode::Percent => match self.fit_values.percent {
                Some(percent) => Ok(Fit::Percent { percent }),
                None => missing("percentage"),
            },
            ResizeMode::PrintSize => match (self.fit_values.width_mm, self.fit_values.height_mm) {
                (Some(width_mm), Some(height_mm)) => Ok(Fit::Print { width_mm, height_mm }),
                _ => missing("width and height"),
            },
        })
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::enum_variant_names)]
pub enum BorderBasis {
    #[default]
    LongEdge,
    ShortEdge,
    EachEdge,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BorderOptions {
    #[serde(default)]
    pub basis: BorderBasis,
    pub horizontal_percent: f32,
    pub vertical_percent: f32,
    pub color: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PadOptions {
    pub ratio_width: f32,
    pub ratio_height: f32,
    pub color: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExportSettings {
    pub jpeg_quality: u8,
    pub resize: Option<ResizeOptions>,
    #[serde(default)]
    pub border: Option<BorderOptions>,
    #[serde(default)]
    pub pad: Option<PadOptions>,
    pub keep_metadata: bool,
    #[serde(default)]
    pub preserve_timestamps: bool,
    pub strip_gps: bool,
    pub filename_template: Option<String>,
    pub watermark: Option<WatermarkSettings>,
    #[serde(default)]
    pub export_masks: bool,
    #[serde(default)]
    pub preserve_folders: bool,
    #[serde(default)]
    pub destination_type: Option<String>,
    #[serde(default)]
    pub subfolder: Option<String>,
    #[serde(default)]
    pub dpi: Option<u16>,
    /// Sharpening for a screen or for paper, after the resize; off unless
    /// asked for (mods/rm_output_sharpening.rs).
    #[serde(default)]
    pub output_sharpening: crate::mods::rm_output_sharpening::OutputSharpening,
    /// Develop the photo at the size it is written rather than at full size
    /// and then shrink it (mods/export_at_size.rs). The headless export's
    /// previews only; the export dialog keeps the full-size render.
    #[serde(skip)]
    pub develop_at_output_size: bool,
}

#[derive(Clone)]
pub(crate) enum ExportAdjustmentsMode {
    UseSidecars {
        active_path: Option<String>,
        active_adjustments: Option<Value>,
    },
    GlobalOverride(Value),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub enum WatermarkAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkSettings {
    pub path: String,
    pub anchor: WatermarkAnchor,
    pub scale: f32,
    pub spacing: f32,
    pub opacity: f32,
}

fn apply_watermark(
    base_image: &mut DynamicImage,
    watermark_settings: &WatermarkSettings,
) -> Result<(), String> {
    // RapidRAW 8e84c0aa3: src-tauri/src/export/watermark.rs (read by content, not
    // by extension)
    let watermark_img = image::ImageReader::open(&watermark_settings.path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|e| e.to_string())
        .and_then(|reader| reader.decode().map_err(|e| e.to_string()))
        .map_err(|e| format!("Failed to open watermark image: {}", e))?;

    let (base_w, base_h) = base_image.dimensions();
    let base_min_dim = base_w.min(base_h) as f32;

    let watermark_scale_factor =
        (base_min_dim * (watermark_settings.scale / 100.0)) / watermark_img.width().max(1) as f32;
    let new_wm_w = (watermark_img.width() as f32 * watermark_scale_factor).round() as u32;
    let new_wm_h = (watermark_img.height() as f32 * watermark_scale_factor).round() as u32;

    if new_wm_w == 0 || new_wm_h == 0 {
        return Ok(());
    }

    let scaled_watermark =
        watermark_img.resize_exact(new_wm_w, new_wm_h, image::imageops::FilterType::Lanczos3);
    let mut scaled_watermark_rgba = scaled_watermark.to_rgba8();

    let opacity_factor = (watermark_settings.opacity / 100.0).clamp(0.0, 1.0);
    for pixel in scaled_watermark_rgba.pixels_mut() {
        pixel[3] = (pixel[3] as f32 * opacity_factor) as u8;
    }
    let final_watermark = DynamicImage::ImageRgba8(scaled_watermark_rgba);

    let spacing_pixels = (base_min_dim * (watermark_settings.spacing / 100.0)) as i64;
    let (wm_w, wm_h) = final_watermark.dimensions();

    let x = match watermark_settings.anchor {
        WatermarkAnchor::TopLeft | WatermarkAnchor::CenterLeft | WatermarkAnchor::BottomLeft => {
            spacing_pixels
        }
        WatermarkAnchor::TopCenter | WatermarkAnchor::Center | WatermarkAnchor::BottomCenter => {
            (base_w as i64 - wm_w as i64) / 2
        }
        WatermarkAnchor::TopRight | WatermarkAnchor::CenterRight | WatermarkAnchor::BottomRight => {
            base_w as i64 - wm_w as i64 - spacing_pixels
        }
    };

    let y = match watermark_settings.anchor {
        WatermarkAnchor::TopLeft | WatermarkAnchor::TopCenter | WatermarkAnchor::TopRight => {
            spacing_pixels
        }
        WatermarkAnchor::CenterLeft | WatermarkAnchor::Center | WatermarkAnchor::CenterRight => {
            (base_h as i64 - wm_h as i64) / 2
        }
        WatermarkAnchor::BottomLeft
        | WatermarkAnchor::BottomCenter
        | WatermarkAnchor::BottomRight => base_h as i64 - wm_h as i64 - spacing_pixels,
    };

    overlay_preserving_precision(base_image, &final_watermark, x, y);

    Ok(())
}

const PAD_RATIO_EPSILON: f64 = 0.001;
const MAX_PAD_DIMENSION: u32 = 65_535;
const MAX_BORDER_PERCENT: f64 = 100.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ExportGeometry {
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub photo_w: u32,
    pub photo_h: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub border_x: u32,
    pub border_y: u32,
}

impl ExportGeometry {
    fn has_border(&self) -> bool {
        self.border_x > 0 || self.border_y > 0
    }

    fn is_identity(&self) -> bool {
        self.canvas_w == self.photo_w && self.canvas_h == self.photo_h
    }
}

fn calculate_resize_target(
    current_w: u32,
    current_h: u32,
    resize_opts: &ResizeOptions,
    ppi: u32,
) -> (u32, u32) {
    // A request with a size missing its numbers is refused before any photo
    // is decoded (check_resize_request); here it leaves the photo as it is.
    if let Some(fit) = resize_opts.fit() {
        return match fit {
            Ok(fit) => fit.size_px(current_w, current_h, ppi, !resize_opts.dont_enlarge),
            Err(_) => (current_w, current_h),
        };
    }
    if resize_opts.dont_enlarge {
        let exceeds = match resize_opts.mode {
            ResizeMode::LongEdge => current_w.max(current_h) > resize_opts.value,
            ResizeMode::ShortEdge => current_w.min(current_h) > resize_opts.value,
            ResizeMode::Width => current_w > resize_opts.value,
            ResizeMode::Height => current_h > resize_opts.value,
            _ => unreachable!("a Resize to Fit size returned above"),
        };
        if !exceeds {
            return (current_w, current_h);
        }
    }

    let fix_width = match resize_opts.mode {
        ResizeMode::LongEdge => current_w >= current_h,
        ResizeMode::ShortEdge => current_w <= current_h,
        ResizeMode::Width => true,
        ResizeMode::Height => false,
        _ => unreachable!("a Resize to Fit size returned above"),
    };

    let value = resize_opts.value;
    if fix_width {
        let h = (value as f32 * (current_h as f32 / current_w as f32)).round() as u32;
        (value, h)
    } else {
        let w = (value as f32 * (current_w as f32 / current_h as f32)).round() as u32;
        (w, value)
    }
}

fn parse_hex_color(hex: &str) -> Option<[u8; 3]> {
    let raw = hex.trim().trim_start_matches('#');
    let normalized: String = match raw.len() {
        3 => raw.chars().flat_map(|c| [c, c]).collect(),
        6 => raw.to_string(),
        8 => raw[..6].to_string(),
        _ => return None,
    };
    Some([
        u8::from_str_radix(&normalized[0..2], 16).ok()?,
        u8::from_str_radix(&normalized[2..4], 16).ok()?,
        u8::from_str_radix(&normalized[4..6], 16).ok()?,
    ])
}

fn fill_color(hex: Option<&str>) -> [u8; 3] {
    hex.and_then(parse_hex_color).unwrap_or([0, 0, 0])
}

fn resize_target(width: u32, height: u32, resize_opts: Option<&ResizeOptions>, ppi: u32) -> (u32, u32) {
    match resize_opts {
        Some(opts) => calculate_resize_target(width, height, opts, ppi),
        None => (width, height),
    }
}

/// The resolution a print size is taken at: the export's, or 300 when it has none.
fn export_ppi(settings: &ExportSettings) -> u32 {
    settings
        .dpi
        .map_or(rm_output_sharpening::DEFAULT_PPI, u32::from)
}

/// Refuses, before anything is allocated, an export that would write an empty
/// photo or one over the limit in `mods/export_limits.rs`.
fn check_export_size(src_w: u32, src_h: u32, settings: &ExportSettings) -> Result<(), String> {
    // Before the geometry: a border or pad clamps a canvas to 1 pixel, which
    // would let a target of 0 through as a 1-pixel photo.
    check_resize_request(settings)?;
    let (width, height) = compute_export_output_size(src_w, src_h, settings);
    crate::mods::export_limits::check_export_size(width, height).map_err(String::from)
}

/// Refuses a resize target no photo could be written at (0, or a side alone over
/// the limit). It does not depend on the photo, so a batch asks it once, before
/// any photo is decoded, and answers with the reason as a single export does.
fn check_resize_request(settings: &ExportSettings) -> Result<(), String> {
    match &settings.resize {
        Some(resize) => match resize.fit() {
            Some(fit) => fit?.validate(!resize.dont_enlarge),
            None => crate::mods::export_limits::check_resize_target(resize.value)
                .map_err(String::from),
        },
        None => Ok(()),
    }
}

/// "N of M exports failed", with the reason when every photo failed for the
/// same one (a size typo refuses each photo alike).
fn failed_exports_message(failed: usize, total: usize, errors: &[String]) -> String {
    match errors.first() {
        Some(first) if failed > 1 && errors.iter().all(|error| error == first) => {
            format!("{failed} of {total} exports failed: {first}")
        }
        _ => format!("{failed} of {total} exports failed"),
    }
}

fn bordered_size(width: u32, height: u32, border_x: u32, border_y: u32) -> (u32, u32) {
    (
        width.saturating_add(border_x.saturating_mul(2)),
        height.saturating_add(border_y.saturating_mul(2)),
    )
}

fn exceeds_max_dimension(label: &str, width: u32, height: u32) -> bool {
    let exceeds = width > MAX_PAD_DIMENSION || height > MAX_PAD_DIMENSION;
    if exceeds {
        log::warn!(
            "{} {}x{} exceeds the maximum supported dimension; skipping.",
            label,
            width,
            height
        );
    }
    exceeds
}

fn calculate_pad_target(current_w: u32, current_h: u32, pad: &PadOptions) -> Option<(u32, u32)> {
    let ratio_w = pad.ratio_width as f64;
    let ratio_h = pad.ratio_height as f64;
    if !ratio_w.is_finite() || !ratio_h.is_finite() || ratio_w <= 0.0 || ratio_h <= 0.0 {
        return None;
    }

    let target_ratio = ratio_w / ratio_h;
    let original_ratio = current_w as f64 / current_h as f64;
    if (original_ratio - target_ratio).abs() < PAD_RATIO_EPSILON {
        return None;
    }

    let (new_w, new_h) = if original_ratio > target_ratio {
        (current_w, (current_w as f64 / target_ratio).round() as u32)
    } else {
        ((current_h as f64 * target_ratio).round() as u32, current_h)
    };

    let new_w = new_w.max(current_w);
    let new_h = new_h.max(current_h);

    if exceeds_max_dimension("Pad target", new_w, new_h)
        || (new_w == current_w && new_h == current_h)
    {
        return None;
    }

    Some((new_w, new_h))
}

fn calculate_border_thickness(
    src_w: u32,
    src_h: u32,
    border: &BorderOptions,
) -> Option<(u32, u32)> {
    let horizontal = border.horizontal_percent as f64;
    let vertical = border.vertical_percent as f64;
    if !horizontal.is_finite() || !vertical.is_finite() {
        return None;
    }

    if horizontal < 0.0
        || vertical < 0.0
        || horizontal > MAX_BORDER_PERCENT
        || vertical > MAX_BORDER_PERCENT
    {
        log::warn!(
            "Border percentages {}/{} are outside 0..={}; skipping border.",
            horizontal,
            vertical,
            MAX_BORDER_PERCENT
        );
        return None;
    }

    let (basis_x, basis_y) = match border.basis {
        BorderBasis::LongEdge => {
            let edge = src_w.max(src_h) as f64;
            (edge, edge)
        }
        BorderBasis::ShortEdge => {
            let edge = src_w.min(src_h) as f64;
            (edge, edge)
        }
        BorderBasis::EachEdge => (src_w as f64, src_h as f64),
    };

    let border_x = (basis_x * horizontal / 100.0).round() as u32;
    let border_y = (basis_y * vertical / 100.0).round() as u32;

    if border_x == 0 && border_y == 0 {
        return None;
    }

    let (bordered_w, bordered_h) = bordered_size(src_w, src_h, border_x, border_y);
    if exceeds_max_dimension("Bordered size", bordered_w, bordered_h) {
        return None;
    }

    Some((border_x, border_y))
}

fn compute_export_geometry(
    src_w: u32,
    src_h: u32,
    settings: &ExportSettings,
) -> Option<ExportGeometry> {
    if src_w == 0 || src_h == 0 {
        return None;
    }

    let border = settings
        .border
        .as_ref()
        .and_then(|border| calculate_border_thickness(src_w, src_h, border));
    let (border_src_x, border_src_y) = border.unwrap_or((0, 0));
    let (bordered_w, bordered_h) = bordered_size(src_w, src_h, border_src_x, border_src_y);

    let pad_target = settings
        .pad
        .as_ref()
        .and_then(|pad| calculate_pad_target(bordered_w, bordered_h, pad));

    if border.is_none() && pad_target.is_none() {
        return None;
    }

    let (canvas_w, canvas_h) = pad_target.unwrap_or((bordered_w, bordered_h));

    Some(compute_fused_geometry(
        src_w,
        src_h,
        border_src_x,
        border_src_y,
        canvas_w,
        canvas_h,
        settings.resize.as_ref(),
        export_ppi(settings),
    ))
}

#[allow(clippy::too_many_arguments)]
fn compute_fused_geometry(
    src_w: u32,
    src_h: u32,
    border_src_x: u32,
    border_src_y: u32,
    canvas_w: u32,
    canvas_h: u32,
    resize_opts: Option<&ResizeOptions>,
    ppi: u32,
) -> ExportGeometry {
    let (final_w, final_h) = resize_target(canvas_w, canvas_h, resize_opts, ppi);
    let (final_w, final_h) = (final_w.max(1), final_h.max(1));

    let photo_w =
        ((src_w as f64 * final_w as f64 / canvas_w as f64).round() as u32).clamp(1, final_w);
    let photo_h =
        ((src_h as f64 * final_h as f64 / canvas_h as f64).round() as u32).clamp(1, final_h);

    let border_x = ((border_src_x as f64 * final_w as f64 / canvas_w as f64).round() as u32)
        .min(final_w.saturating_sub(photo_w) / 2);
    let border_y = ((border_src_y as f64 * final_h as f64 / canvas_h as f64).round() as u32)
        .min(final_h.saturating_sub(photo_h) / 2);

    ExportGeometry {
        canvas_w: final_w,
        canvas_h: final_h,
        photo_w,
        photo_h,
        offset_x: (final_w - photo_w) / 2,
        offset_y: (final_h - photo_h) / 2,
        border_x,
        border_y,
    }
}

fn compute_export_output_size(src_w: u32, src_h: u32, settings: &ExportSettings) -> (u32, u32) {
    match compute_export_geometry(src_w, src_h, settings) {
        Some(geometry) => (geometry.canvas_w, geometry.canvas_h),
        None => resize_target(src_w, src_h, settings.resize.as_ref(), export_ppi(settings)),
    }
}

trait FillChannel: image::Primitive {
    fn from_u8(value: u8) -> Self;
}

impl FillChannel for u8 {
    fn from_u8(value: u8) -> Self {
        value
    }
}

impl FillChannel for u16 {
    fn from_u8(value: u8) -> Self {
        value as u16 * 257
    }
}

impl FillChannel for f32 {
    fn from_u8(value: u8) -> Self {
        value as f32 / 255.0
    }
}

trait SolidFill: image::Pixel + 'static {
    fn from_rgb8(color: [u8; 3]) -> Self;
}

impl<T: FillChannel> SolidFill for image::Rgb<T>
where
    image::Rgb<T>: image::Pixel<Subpixel = T> + 'static,
{
    fn from_rgb8([r, g, b]: [u8; 3]) -> Self {
        image::Rgb([T::from_u8(r), T::from_u8(g), T::from_u8(b)])
    }
}

impl<T: FillChannel> SolidFill for image::Rgba<T>
where
    image::Rgba<T>: image::Pixel<Subpixel = T> + 'static,
{
    fn from_rgb8([r, g, b]: [u8; 3]) -> Self {
        image::Rgba([
            T::from_u8(r),
            T::from_u8(g),
            T::from_u8(b),
            T::DEFAULT_MAX_VALUE,
        ])
    }
}

fn fill_border_frame<P>(
    canvas: &mut ImageBuffer<P, Vec<P::Subpixel>>,
    geometry: &ExportGeometry,
    fill: P,
) where
    P: image::Pixel + 'static,
    P::Subpixel: 'static,
{
    let box_x = geometry.offset_x.saturating_sub(geometry.border_x);
    let box_y = geometry.offset_y.saturating_sub(geometry.border_y);
    let box_w = geometry
        .photo_w
        .saturating_add(geometry.border_x.saturating_mul(2));
    let below_photo = geometry.offset_y.saturating_add(geometry.photo_h);
    let right_of_photo = geometry.offset_x.saturating_add(geometry.photo_w);

    let strips = [
        (box_x, box_y, box_w, geometry.border_y),
        (box_x, below_photo, box_w, geometry.border_y),
        (
            box_x,
            geometry.offset_y,
            geometry.border_x,
            geometry.photo_h,
        ),
        (
            right_of_photo,
            geometry.offset_y,
            geometry.border_x,
            geometry.photo_h,
        ),
    ];

    for (x, y, width, height) in strips {
        let x_end = x.saturating_add(width).min(canvas.width());
        let y_end = y.saturating_add(height).min(canvas.height());
        for row in y..y_end {
            for col in x..x_end {
                canvas.put_pixel(col, row, fill);
            }
        }
    }
}

fn place_photo_on_canvas<P>(
    src: &ImageBuffer<P, Vec<P::Subpixel>>,
    geometry: &ExportGeometry,
    outer_fill: P,
    border_fill: Option<P>,
) -> ImageBuffer<P, Vec<P::Subpixel>>
where
    P: image::Pixel + 'static,
    P::Subpixel: 'static,
{
    let mut canvas = ImageBuffer::from_pixel(geometry.canvas_w, geometry.canvas_h, outer_fill);

    if let Some(fill) = border_fill
        && geometry.has_border()
    {
        fill_border_frame(&mut canvas, geometry, fill);
    }

    imageops::replace(
        &mut canvas,
        src,
        geometry.offset_x as i64,
        geometry.offset_y as i64,
    );
    canvas
}

fn compose_image_on_canvas(
    image: &DynamicImage,
    geometry: &ExportGeometry,
    pad_color: [u8; 3],
    border_color: [u8; 3],
) -> DynamicImage {
    fn compose<P: SolidFill>(
        src: &ImageBuffer<P, Vec<P::Subpixel>>,
        geometry: &ExportGeometry,
        pad_color: [u8; 3],
        border_color: [u8; 3],
    ) -> ImageBuffer<P, Vec<P::Subpixel>>
    where
        P::Subpixel: 'static,
    {
        place_photo_on_canvas(
            src,
            geometry,
            P::from_rgb8(pad_color),
            Some(P::from_rgb8(border_color)),
        )
    }

    match image {
        DynamicImage::ImageRgb8(buffer) => {
            DynamicImage::ImageRgb8(compose(buffer, geometry, pad_color, border_color))
        }
        DynamicImage::ImageRgba8(buffer) => {
            DynamicImage::ImageRgba8(compose(buffer, geometry, pad_color, border_color))
        }
        DynamicImage::ImageRgb16(buffer) => {
            DynamicImage::ImageRgb16(compose(buffer, geometry, pad_color, border_color))
        }
        DynamicImage::ImageRgba16(buffer) => {
            DynamicImage::ImageRgba16(compose(buffer, geometry, pad_color, border_color))
        }
        DynamicImage::ImageRgb32F(buffer) => {
            DynamicImage::ImageRgb32F(compose(buffer, geometry, pad_color, border_color))
        }
        DynamicImage::ImageRgba32F(buffer) => {
            DynamicImage::ImageRgba32F(compose(buffer, geometry, pad_color, border_color))
        }
        other => DynamicImage::ImageRgba8(compose(
            &other.to_rgba8(),
            geometry,
            pad_color,
            border_color,
        )),
    }
}

fn relative_dir_is_safe(rel_dir: &Path) -> bool {
    rel_dir.components().all(|component| {
        matches!(
            component,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    })
}

#[cfg(windows)]
fn component_matches(left: std::path::Component<'_>, right: std::path::Component<'_>) -> bool {
    left.as_os_str()
        .to_string_lossy()
        .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy())
}

#[cfg(not(windows))]
fn component_matches(left: std::path::Component<'_>, right: std::path::Component<'_>) -> bool {
    left == right
}

fn strip_prefix_preserving_source_case(source_path: &Path, base_path: &Path) -> Option<PathBuf> {
    let source_components: Vec<_> = source_path.components().collect();
    let base_components: Vec<_> = base_path.components().collect();

    if base_components.len() > source_components.len() {
        return None;
    }

    if !source_components
        .iter()
        .zip(base_components.iter())
        .all(|(source, base)| component_matches(*source, *base))
    {
        return None;
    }

    Some(source_components[base_components.len()..].iter().collect())
}

fn relative_export_dir_for_preserved_folders(
    source_path: &Path,
    base_origin_folders: &[String],
) -> Option<PathBuf> {
    base_origin_folders
        .iter()
        .filter_map(|base| {
            let base_path = Path::new(base);
            strip_prefix_preserving_source_case(source_path, base_path)
                .map(|rel_path| (base_path.components().count(), rel_path))
        })
        .max_by_key(|(component_count, _)| *component_count)
        .and_then(|(_, rel_path)| {
            let rel_dir = rel_path.parent().unwrap_or_else(|| Path::new(""));
            if relative_dir_is_safe(rel_dir) {
                Some(rel_dir.to_path_buf())
            } else {
                None
            }
        })
}

/// The photo at its final size, sharpened if the export asks for it, before
/// a border, a pad or a watermark (mods/rm_output_sharpening.rs).
fn sharpen_for_output(image: DynamicImage, export_settings: &ExportSettings) -> DynamicImage {
    crate::mods::rm_output_sharpening::apply(
        image,
        &export_settings.output_sharpening,
        export_settings.dpi,
    )
}

fn apply_export_geometry(
    mut image: DynamicImage,
    export_settings: &ExportSettings,
) -> Result<(DynamicImage, ExportGeometry), String> {
    let (src_w, src_h) = image.dimensions();

    match compute_export_geometry(src_w, src_h, export_settings) {
        None => {
            // A Resize to Fit size is relative to the photo (a percentage of it), so
            // it is not worked out twice: developed at the output size, the photo
            // has been written at it already (process_image_for_export_pipeline).
            let written_already = export_settings.develop_at_output_size
                && export_settings.resize.as_ref().is_some_and(|r| r.fit().is_some());
            let (target_w, target_h) = if written_already {
                (src_w, src_h)
            } else {
                resize_target(
                    src_w,
                    src_h,
                    export_settings.resize.as_ref(),
                    export_ppi(export_settings),
                )
            };
            if target_w != src_w || target_h != src_h {
                image = image.resize(target_w, target_h, imageops::FilterType::Lanczos3);
            }
            image = sharpen_for_output(image, export_settings);

            let (width, height) = image.dimensions();
            Ok((
                image,
                ExportGeometry {
                    canvas_w: width,
                    canvas_h: height,
                    photo_w: width,
                    photo_h: height,
                    offset_x: 0,
                    offset_y: 0,
                    border_x: 0,
                    border_y: 0,
                },
            ))
        }
        Some(geometry) => {
            if geometry.photo_w != src_w || geometry.photo_h != src_h {
                image = image.resize_exact(
                    geometry.photo_w,
                    geometry.photo_h,
                    imageops::FilterType::Lanczos3,
                );
            }
            image = sharpen_for_output(image, export_settings);

            let pad_color = fill_color(export_settings.pad.as_ref().map(|pad| pad.color.as_str()));
            let border_color = fill_color(
                export_settings
                    .border
                    .as_ref()
                    .map(|border| border.color.as_str()),
            );

            Ok((
                compose_image_on_canvas(&image, &geometry, pad_color, border_color),
                geometry,
            ))
        }
    }
}

fn apply_export_geometry_and_watermark(
    image: DynamicImage,
    export_settings: &ExportSettings,
) -> Result<(DynamicImage, ExportGeometry), String> {
    let (mut image, geometry) = apply_export_geometry(image, export_settings)?;

    if let Some(watermark_settings) = &export_settings.watermark {
        apply_watermark(&mut image, watermark_settings)?;
    }
    Ok((image, geometry))
}

fn ensure_export_not_cancelled(cancellation_token: &AtomicBool) -> Result<(), String> {
    if cancellation_token.load(Ordering::SeqCst) {
        Err("Export cancelled".to_string())
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportCancellationRequest {
    Requested,
    AlreadyRequested,
    NoActiveTask,
}

struct ExportTaskGuard {
    task_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    cancellation_token: Arc<AtomicBool>,
    app_handle: Option<tauri::AppHandle>,
}

impl ExportTaskGuard {
    fn new(
        task_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
        cancellation_token: Arc<AtomicBool>,
    ) -> Self {
        Self {
            task_token,
            cancellation_token,
            app_handle: None,
        }
    }

    fn with_app_handle(
        task_token: Arc<Mutex<Option<Arc<AtomicBool>>>>,
        cancellation_token: Arc<AtomicBool>,
        app_handle: tauri::AppHandle,
    ) -> Self {
        let mut guard = Self::new(task_token, cancellation_token);
        guard.app_handle = Some(app_handle);
        guard
    }
}

fn register_export_task(
    task_token: &Mutex<Option<Arc<AtomicBool>>>,
) -> Result<Arc<AtomicBool>, String> {
    let mut active_token = task_token.lock_or_recover();
    if active_token.is_some() {
        return Err("An export is already in progress.".to_string());
    }

    let cancellation_token = Arc::new(AtomicBool::new(false));
    *active_token = Some(Arc::clone(&cancellation_token));
    Ok(cancellation_token)
}

fn request_export_cancellation<F>(
    task_token: &Mutex<Option<Arc<AtomicBool>>>,
    on_requested: F,
) -> ExportCancellationRequest
where
    F: FnOnce(),
{
    let active_token = task_token.lock_or_recover();
    let Some(cancellation_token) = active_token.as_ref() else {
        return ExportCancellationRequest::NoActiveTask;
    };

    if cancellation_token.swap(true, Ordering::SeqCst) {
        ExportCancellationRequest::AlreadyRequested
    } else {
        on_requested();
        ExportCancellationRequest::Requested
    }
}

fn finish_export_task<F>(
    task_token: &Mutex<Option<Arc<AtomicBool>>>,
    cancellation_token: &Arc<AtomicBool>,
    on_finish: F,
) -> bool
where
    F: FnOnce(bool),
{
    let mut active_token = task_token.lock_or_recover();
    let Some(current_token) = active_token.as_ref() else {
        return false;
    };
    if !Arc::ptr_eq(current_token, cancellation_token) {
        return false;
    }

    let cancelled = cancellation_token.load(Ordering::SeqCst);
    *active_token = None;

    on_finish(cancelled);
    true
}

impl Drop for ExportTaskGuard {
    fn drop(&mut self) {
        let app_handle = self.app_handle.clone();
        let _ = finish_export_task(
            &self.task_token,
            &self.cancellation_token,
            |cancelled| match (cancelled, app_handle) {
                (true, Some(app_handle)) => {
                    let _ = app_handle.emit("export-cancelled", ());
                }
                (false, Some(app_handle)) => {
                    let _ = app_handle.emit("export-error", "Export task terminated unexpectedly");
                }
                _ => {}
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn process_image_for_export_pipeline(
    path: &str,
    base_image: &DynamicImage,
    js_adjustments: &Value,
    context: &GpuContext,
    state: &tauri::State<AppState>,
    is_raw: bool,
    debug_tag: &str,
    app_handle: &tauri::AppHandle,
    precision: Precision,
    export_settings: &ExportSettings,
) -> Result<DynamicImage, String> {
    let rule = crate::mods::highlight_rule::rule_for(Some(path)); // Argentum: the rule of the photo's edit
    let (transformed_image, unscaled_crop_offset) =
        apply_all_transformations(Cow::Borrowed(base_image), js_adjustments, rule);
    // The size the photo is written at, as the full-size export's resize makes it.
    let (full_w, full_h) = transformed_image.dimensions();
    check_export_size(full_w, full_h, export_settings)?;
    let target = export_photo_size(full_w, full_h, export_settings);
    // A Resize to Fit size is already rounded the way RAWmakase rounds it (the
    // long edge first); fitting its bounds again could move an edge by a pixel.
    let written = if export_settings
        .resize
        .as_ref()
        .is_some_and(|r| r.fit().is_some())
    {
        target
    } else {
        export_at_size::fit_within((full_w, full_h), target)
    };
    let (transformed_image, px_scale) = if export_settings.develop_at_output_size {
        export_at_size::shrink_to(transformed_image, export_at_size::develop_size(written))
    } else {
        (transformed_image, 1.0)
    };
    let crop_offset = (
        unscaled_crop_offset.0 * px_scale,
        unscaled_crop_offset.1 * px_scale,
    );
    let (img_w, img_h) = transformed_image.dimensions();
    if export_settings.develop_at_output_size {
        // One processor for the batch, landscape or portrait: the most any of
        // its photos, all written at this long edge, is developed at.
        let (develop_w, develop_h) = export_at_size::develop_size(written);
        let long_edge = develop_w.max(develop_h).max(img_w).max(img_h);
        crate::gpu_processing::reserve_processor(context, state, long_edge, long_edge)?;
    }

    // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
    let mask_definitions: Vec<MaskDefinition> =
        crate::mods::mask_anchor::mask_definitions(js_adjustments, rule);

    let warped_image =
        build_warped_image_for_masks(base_image, is_raw, js_adjustments, &mask_definitions, rule);
    let mask_bitmaps: Vec<Arc<ImageBuffer<Luma<u8>, Vec<u8>>>> = mask_definitions
        .iter()
        .filter_map(|def| {
            generate_mask_bitmap(
                def,
                img_w,
                img_h,
                px_scale,
                crop_offset,
                warped_image.as_deref(),
            )
        })
        .map(Arc::new)
        .collect();

    let render = resolve_render_options_from_handle(app_handle, is_raw);
    let mut all_adjustments =
        get_all_adjustments_from_json(js_adjustments, is_raw, as_shot(path), render, Some(path));
    all_adjustments.global.show_clipping = 0;

    let lut = lut_of_edit(state, js_adjustments, path);

    let unique_hash = calculate_full_job_hash(path, js_adjustments);

    let request = RenderRequest {
        adjustments: all_adjustments,
        mask_bitmaps: &mask_bitmaps,
        lut,
        roi: None,
    };

    let developed = crate::mods::input_stage::at_export_scale(px_scale, || {
        render_for_export(
            context,
            state,
            transformed_image.as_ref(),
            unique_hash,
            request,
            debug_tag,
            precision,
        )
    })?;
    Ok(if export_settings.develop_at_output_size {
        export_at_size::lanczos3_to(developed, written)
    } else {
        developed
    })
}

/// The size the photo itself is written at. With a border or pad the photo is
/// placed on a canvas at its own size: that render stays full size.
fn export_photo_size(src_w: u32, src_h: u32, settings: &ExportSettings) -> (u32, u32) {
    match compute_export_geometry(src_w, src_h, settings) {
        Some(_) => (src_w, src_h),
        None => resize_target(src_w, src_h, settings.resize.as_ref(), export_ppi(settings)),
    }
}

fn set_timestamps_from_exif(src: &Path, dst: &Path) {
    let capture_dt = exif_processing::get_creation_date_from_path(src);

    if capture_dt.timestamp() <= 0 {
        let now = filetime::FileTime::now();
        if let Err(e) = filetime::set_file_times(dst, now, now) {
            log::warn!("Could not set timestamps on '{}': {}", dst.display(), e);
        }
        return;
    }

    let ft = filetime::FileTime::from_unix_time(
        capture_dt.timestamp(),
        capture_dt.timestamp_subsec_nanos(),
    );
    if let Err(e) = filetime::set_file_times(dst, ft, ft) {
        log::warn!("Could not set timestamps on '{}': {}", dst.display(), e);
    }
}

fn save_image_with_metadata(
    image: &DynamicImage,
    output_path: &std::path::Path,
    source_path_str: &str,
    export_xmp: &exif_processing::ExportXmp,
    export_settings: &ExportSettings,
) -> Result<(), String> {
    let extension = output_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut image_bytes = encode_image_to_bytes(image, &extension, export_settings)?;

    write_export_metadata(
        &mut image_bytes,
        source_path_str,
        &extension,
        export_settings.keep_metadata,
        export_settings.strip_gps,
        export_xmp,
        export_settings.dpi,
    )?;

    crate::mods::atomic_write::write_atomic_shared(output_path, image_bytes)
        .map_err(|e| format!("Failed to write file to '{}': {}", output_path.display(), e))?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_image_for_export(
    path: &str,
    base_image: &DynamicImage,
    js_adjustments: &Value,
    export_settings: &ExportSettings,
    context: &GpuContext,
    state: &tauri::State<AppState>,
    is_raw: bool,
    app_handle: &tauri::AppHandle,
    precision: Precision,
) -> Result<DynamicImage, String> {
    let processed_image = process_image_for_export_pipeline(
        path,
        base_image,
        js_adjustments,
        context,
        state,
        is_raw,
        "process_image_for_export",
        app_handle,
        precision,
        export_settings,
    )?;

    apply_export_geometry_and_watermark(processed_image, export_settings).map(|(image, _)| image)
}

fn build_single_mask_adjustments(all: &AllAdjustments, mask_index: usize) -> AllAdjustments {
    let mut single = AllAdjustments {
        global: all.global,
        mask_adjustments: all.mask_adjustments,
        mask_count: 1,
        tile_offset_x: all.tile_offset_x,
        tile_offset_y: all.tile_offset_y,
        mask_atlas_cols: all.mask_atlas_cols,
    };
    single.mask_adjustments[0] = all.mask_adjustments[mask_index];
    for i in 1..single.mask_adjustments.len() {
        single.mask_adjustments[i] = Default::default();
    }
    single
}

fn encode_grayscale_to_png(bitmap: &GrayImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut cursor = Cursor::new(&mut buf);
    bitmap
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

pub(crate) const SRGB_ICC_PROFILE: &[u8] = include_bytes!("../icc/sRGB-v2-magic.icc");

pub(crate) fn encode_image_to_bytes(
    image: &DynamicImage,
    output_format: &str,
    export_settings: &ExportSettings,
) -> Result<Vec<u8>, String> {
    let jpeg_quality = export_settings.jpeg_quality;
    let mut image_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut image_bytes);

    match output_format.to_lowercase().as_str() {
        "jxl" => {
            let (width, height) = image.dimensions();
            let has_alpha = image.color().has_alpha();

            let jxl_data = if jpeg_quality == 100 {
                if has_alpha {
                    let rgba = image.to_rgba8();
                    jxl_export::lossless()
                        .encode(rgba.as_raw(), width, height, PixelLayout::Rgba8)
                        .map_err(|e| format!("Failed to encode lossless JXL: {}", e))?
                } else {
                    let rgb = image.to_rgb8();
                    jxl_export::lossless()
                        .encode(rgb.as_raw(), width, height, PixelLayout::Rgb8)
                        .map_err(|e| format!("Failed to encode lossless JXL: {}", e))?
                }
            } else {
                let jxl_quality = calibrated_jxl_quality(jpeg_quality as f32);
                let distance = quality_to_distance(jxl_quality);

                if has_alpha {
                    let rgba = image.to_rgba8();
                    LossyConfig::new(distance)
                        .encode(rgba.as_raw(), width, height, PixelLayout::Rgba8)
                        .map_err(|e| format!("Failed to encode lossy JXL: {}", e))?
                } else {
                    let rgb = image.to_rgb8();
                    LossyConfig::new(distance)
                        .encode(rgb.as_raw(), width, height, PixelLayout::Rgb8)
                        .map_err(|e| format!("Failed to encode lossy JXL: {}", e))?
                }
            };

            return Ok(jxl_data);
        }
        "webp" => {
            let encoder = webp::Encoder::from_image(image)
                .map_err(|_| "Failed to create WebP encoder".to_string())?;
            let webp_mem = encoder.encode(jpeg_quality as f32);
            return Ok(webp_mem.to_vec());
        }
        "jpg" | "jpeg" => {
            let mut encoder = JpegEncoder::new_with_quality(&mut cursor, jpeg_quality);
            encoder
                .set_icc_profile(SRGB_ICC_PROFILE.to_vec())
                .map_err(|e| e.to_string())?;
            if let Some(dpi) = export_settings.dpi {
                encoder.set_pixel_density(PixelDensity::dpi(dpi));
            }
            // RapidRAW 83c62cb7: src-tauri/src/export/encode.rs - the 8-bit
            // render is RGBA, and the encoder reads its RGB in place (alpha
            // dropped, as `to_rgb8` dropped it) instead of from a 3-byte copy.
            match image {
                DynamicImage::ImageRgba8(rgba) => encoder.encode_image(rgba),
                DynamicImage::ImageRgb8(rgb) => encoder.encode_image(rgb),
                other => encoder.encode_image(&other.to_rgb8()),
            }
            .map_err(|e| e.to_string())?;
        }
        "png" => {
            let image_to_encode = if image.as_rgb32f().is_some() {
                DynamicImage::ImageRgb16(image.to_rgb16())
            } else {
                image.clone()
            };

            let mut encoder = PngEncoder::new(&mut cursor);
            encoder
                .set_icc_profile(SRGB_ICC_PROFILE.to_vec())
                .map_err(|e| e.to_string())?;
            image_to_encode
                .write_with_encoder(encoder)
                .map_err(|e| e.to_string())?;
            if let Some(dpi) = export_settings.dpi {
                insert_png_phys_chunk(&mut image_bytes, dpi);
            }
        }
        // upstream #1466
        "tif" | "tiff" => encode_tiff(image, &mut cursor, export_settings.dpi)?,
        // end upstream #1466
        "avif" => {
            image
                .write_to(&mut cursor, image::ImageFormat::Avif)
                .map_err(|e| e.to_string())?;
        }
        _ => return Err(format!("Unsupported file format: {}", output_format)),
    };
    Ok(image_bytes)
}

fn insert_png_phys_chunk(image_bytes: &mut Vec<u8>, dpi: u16) {
    let pixels_per_meter = (f64::from(dpi) / 0.0254).round() as u32;
    let mut data = Vec::with_capacity(9);
    data.extend_from_slice(&pixels_per_meter.to_be_bytes());
    data.extend_from_slice(&pixels_per_meter.to_be_bytes());
    data.push(1);
    exif_processing::insert_png_chunk(image_bytes, b"pHYs", &data);
}

#[allow(clippy::too_many_arguments)]
fn export_masks_for_image(
    base_image: &DynamicImage,
    js_adjustments: &Value,
    export_settings: &ExportSettings,
    output_path_obj: &std::path::Path,
    source_path_str: &str,
    export_xmp: &exif_processing::ExportXmp,
    context: &Arc<GpuContext>,
    state: &tauri::State<AppState>,
    is_raw: bool,
    app_handle: &tauri::AppHandle,
    cancellation_token: &AtomicBool,
) -> Result<(), String> {
    ensure_export_not_cancelled(cancellation_token)?;
    let rule = crate::mods::highlight_rule::rule_for(Some(source_path_str)); // Argentum
    let (transformed_image, unscaled_crop_offset) =
        apply_all_transformations(Cow::Borrowed(base_image), js_adjustments, rule);
    ensure_export_not_cancelled(cancellation_token)?;
    let (img_w, img_h) = transformed_image.dimensions();
    // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
    let mask_definitions: Vec<MaskDefinition> =
        crate::mods::mask_anchor::mask_definitions(js_adjustments, rule);

    let warped_image =
        build_warped_image_for_masks(base_image, is_raw, js_adjustments, &mask_definitions, rule);
    let mut mask_bitmaps = Vec::with_capacity(mask_definitions.len());
    for definition in &mask_definitions {
        ensure_export_not_cancelled(cancellation_token)?;
        if let Some(bitmap) = generate_mask_bitmap(
            definition,
            img_w,
            img_h,
            1.0,
            unscaled_crop_offset,
            warped_image.as_deref(),
        ) {
            mask_bitmaps.push(Arc::new(bitmap));
        }
        ensure_export_not_cancelled(cancellation_token)?;
    }

    if !mask_bitmaps.is_empty() {
        let render = resolve_render_options_from_handle(app_handle, is_raw);
        let all_adjustments =
            get_all_adjustments_from_json(js_adjustments, is_raw, as_shot(source_path_str), render, Some(source_path_str));
        let lut = lut_of_edit(state, js_adjustments, source_path_str);
        let unique_hash = calculate_full_job_hash(source_path_str, js_adjustments);
        let output_dir = output_path_obj.parent().unwrap_or(output_path_obj);
        let stem = output_path_obj
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("export");
        let extension = output_path_obj
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("jpg");

        for (i, _) in mask_bitmaps.iter().enumerate() {
            ensure_export_not_cancelled(cancellation_token)?;
            let single_adjustments = build_single_mask_adjustments(&all_adjustments, i);
            let full_white_mask = ImageBuffer::from_fn(img_w, img_h, |_, _| Luma([255u8]));
            let single_bitmaps = vec![Arc::new(full_white_mask)];

            let processed = render_for_export(
                context,
                state,
                transformed_image.as_ref(),
                unique_hash,
                RenderRequest {
                    adjustments: single_adjustments,
                    mask_bitmaps: &single_bitmaps,
                    lut: lut.clone(),
                    roi: None,
                },
                "export_mask_image",
                Precision::for_extension(extension),
            )?;
            ensure_export_not_cancelled(cancellation_token)?;

            let (with_options, geometry) =
                apply_export_geometry_and_watermark(processed, export_settings)?;

            let alpha_scaled = imageops::resize(
                mask_bitmaps[i].as_ref(),
                geometry.photo_w,
                geometry.photo_h,
                imageops::FilterType::Lanczos3,
            );

            let alpha_resized: GrayImage = if geometry.is_identity() {
                alpha_scaled
            } else {
                place_photo_on_canvas(&alpha_scaled, &geometry, Luma([0u8]), None)
            };
            ensure_export_not_cancelled(cancellation_token)?;

            let mask_image_path =
                output_dir.join(format!("{}_mask_{}_image.{}", stem, i, extension));
            let mask_alpha_path = output_dir.join(format!("{}_mask_{}_alpha.png", stem, i));

            save_image_with_metadata(
                &with_options,
                &mask_image_path,
                source_path_str,
                export_xmp,
                export_settings,
            )?;
            ensure_export_not_cancelled(cancellation_token)?;

            if export_settings.preserve_timestamps {
                set_timestamps_from_exif(Path::new(source_path_str), &mask_image_path);
            }

            let alpha_bytes = encode_grayscale_to_png(&alpha_resized)?;
            ensure_export_not_cancelled(cancellation_token)?;
            crate::mods::atomic_write::write_atomic_shared(&mask_alpha_path, alpha_bytes)
                .map_err(|e| e.to_string())?;
            ensure_export_not_cancelled(cancellation_token)?;
        }
    }
    Ok(())
}

/// The edit a LUT export renders on the identity cube: what is the same for every photo.
/// Stages that need the picture (effects, noise, and the measured ones in `ag_local_tone`)
/// are off, since on the cube they would measure the cube.
fn lut_adjustments(
    js_adjustments: &Value,
    as_shot: crate::as_shot::AsShot,
    render: RenderOptions,
    photo: Option<&str>,
) -> AllAdjustments {
    let mut all_adjustments = get_all_adjustments_from_json(js_adjustments, false, as_shot, render, photo);

    all_adjustments.global.show_clipping = 0;
    all_adjustments.global.vignette_amount = 0.0;
    all_adjustments.global.grain_amount = 0.0;
    all_adjustments.global.sharpness = 0.0;
    all_adjustments.global.clarity = 0.0;
    all_adjustments.global.dehaze = 0.0;
    all_adjustments.global.structure = 0.0;
    all_adjustments.global.centré = 0.0;
    all_adjustments.global.glow_amount = 0.0;
    all_adjustments.global.halation_amount = 0.0;
    all_adjustments.global.flare_amount = 0.0;
    all_adjustments.global.luma_noise_reduction = 0.0;
    all_adjustments.global.color_noise_reduction = 0.0;
    all_adjustments.global.chromatic_aberration_red_cyan = 0.0;
    all_adjustments.global.chromatic_aberration_blue_yellow = 0.0;
    // The measured stages (Blacks and Whites by rule, Dehaze, Shadows/Highlights map) read the
    // picture; here the picture is the cube. A LUT holds only what is the same for every photo.
    all_adjustments.global.ag_local_tone = Default::default();
    all_adjustments
}

fn export_adjustments_as_lut(
    js_adjustments: &Value,
    source_path_str: &str,
    context: &Arc<GpuContext>,
    state: &tauri::State<AppState>,
    app_handle: &tauri::AppHandle,
    cancellation_token: &AtomicBool,
) -> Result<Vec<u8>, String> {
    ensure_export_not_cancelled(cancellation_token)?;
    let lut_size = 33;
    let identity_image = generate_identity_lut_image(lut_size);

    let render = RenderOptions {
        ..resolve_render_options_from_handle(app_handle, false)
    };
    let all_adjustments = lut_adjustments(
        js_adjustments,
        as_shot(source_path_str),
        render,
        Some(source_path_str),
    );

    let lut = lut_of_edit(state, js_adjustments, source_path_str);
    let unique_hash = calculate_full_job_hash(source_path_str, js_adjustments);

    let processed_lut = process_and_get_dynamic_image(
        context,
        state,
        &identity_image,
        unique_hash,
        RenderRequest {
            adjustments: all_adjustments,
            mask_bitmaps: &[],
            lut,
            roi: None,
        },
        "export_lut",
    )?;
    ensure_export_not_cancelled(cancellation_token)?;

    let cube_lut = convert_image_to_cube_lut(&processed_lut, lut_size)?;
    ensure_export_not_cancelled(cancellation_token)?;
    Ok(cube_lut)
}

/// One photo of an export: the path it was asked as, and the file written or why not.
pub(crate) struct ExportOutcome {
    pub path: String,
    pub output: Result<PathBuf, String>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn export_images_impl(
    paths: Vec<String>,
    output_folder_or_file: String,
    is_explicit_file_path: bool,
    base_origin_folders: Vec<String>,
    export_settings: ExportSettings,
    output_format: String,
    adjustments_mode: ExportAdjustmentsMode,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
    // Each photo's outcome as soon as it is written; closed when the export ends.
    outcome_tx: Option<tokio::sync::mpsc::UnboundedSender<ExportOutcome>>,
) -> Result<(), String> {
    check_resize_request(&export_settings)?;
    let cancellation_token = register_export_task(&state.export_task_token)?;
    let task_guard = ExportTaskGuard::with_app_handle(
        Arc::clone(&state.export_task_token),
        Arc::clone(&cancellation_token),
        app_handle.clone(),
    );
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;

    if cancellation_token.load(Ordering::SeqCst) {
        return Ok(());
    }

    let context = match get_or_init_gpu_context(&state, &app_handle) {
        Ok(context) => context,
        Err(_) if cancellation_token.load(Ordering::SeqCst) => return Ok(()),
        Err(error) => return Err(error),
    };

    if cancellation_token.load(Ordering::SeqCst) {
        return Ok(());
    }

    let context = Arc::new(context);
    let progress_counter = Arc::new(AtomicUsize::new(0));
    let looks_missing = Arc::new(AtomicUsize::new(0));

    let available_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    let mut sys = sysinfo::System::new();
    sys.refresh_memory();

    let available_ram_gb = sys.available_memory() as f64 / 1024.0 / 1024.0 / 1024.0;
    // Argentum: a photo developed at output size takes less memory, and past
    // two at once only the first photo waits longer (mods/export_at_size.rs).
    let (gb_per_photo, most_at_once) = if export_settings.develop_at_output_size {
        (export_at_size::GB_PER_PHOTO, export_at_size::MOST_AT_ONCE)
    } else {
        (4.0, 4)
    };
    // Argentum: a JPEG XL encoder's own memory (mods/jxl_export.rs).
    let gb_per_photo = gb_per_photo
        + jxl_export::encoder_bytes_per_photo(
            &output_format,
            export_settings.jpeg_quality,
            export_settings.resize.as_ref(),
        ) / 1024.0
            / 1024.0
            / 1024.0;
    let ram_based_limit = worker_budget::workers_that_fit(
        sys.available_memory(),
        (gb_per_photo * 1024.0 * 1024.0 * 1024.0) as u64,
    );

    let num_threads = if paths.len() == 1 {
        1
    } else {
        available_cores.min(ram_based_limit).clamp(1, most_at_once)
    };

    log::info!(
        "Batch Export: {} cores, {:.1} GB free RAM -> {} threads",
        available_cores,
        available_ram_gb,
        num_threads
    );

    let _export_task = tokio::spawn(async move {
        let _task_guard = task_guard;
        let output_folder_path = std::path::Path::new(&output_folder_or_file);
        let total_paths = paths.len();
        let settings = load_settings(app_handle.clone()).unwrap_or_default();

        let copy_numbers = export_batch::copy_numbers(&paths);
        let export_items = paths.into_iter().zip(copy_numbers).enumerate();

        let used_paths = Arc::new(Mutex::new(std::collections::HashSet::new()));
        let semaphore = Arc::new(tokio::sync::Semaphore::new(num_threads));
        let mut join_handles = Vec::new();

        for (global_index, (image_path_str, copy_number)) in export_items {
            if cancellation_token.load(Ordering::SeqCst) {
                break;
            }
            let permit = semaphore.clone().acquire_owned().await.unwrap();
            if cancellation_token.load(Ordering::SeqCst) {
                drop(permit);
                break;
            }

            let app_handle_clone = app_handle.clone();
            let context_clone = Arc::clone(&context);
            let progress_counter_clone = Arc::clone(&progress_counter);
            let looks_missing_clone = Arc::clone(&looks_missing);
            let output_folder_path = output_folder_path.to_path_buf();
            let base_origin_folders = base_origin_folders.clone();
            let export_settings = export_settings.clone();
            let output_format = output_format.clone();
            let settings = settings.clone();
            let cancellation_token_clone = Arc::clone(&cancellation_token);
            let adjustments_mode = adjustments_mode.clone();
            let used_paths_clone = Arc::clone(&used_paths);
            let asked_path = image_path_str.clone();
            let outcome_tx = outcome_tx.clone();

            let handle = tokio::task::spawn_blocking(move || {
                let asked_as = image_path_str.clone();
                // The photo's whole export, as one result to send on (below).
                let output = (move || {
                ensure_export_not_cancelled(&cancellation_token_clone)?;

                let state = app_handle_clone.state::<AppState>();
                let (source_path, sidecar_path) = parse_virtual_path(&image_path_str);
                let source_path_str = source_path.to_string_lossy().to_string();

                let is_current_edit =
                    export_batch::is_open_edit_in(&image_path_str, &adjustments_mode);

                // Argentum: no file is written by a guessed rule (mods/highlight_rule.rs)
                crate::mods::highlight_rule::kept_rule_for(&image_path_str).map_err(|e| {
                    format!("The photo's edit file can't be read right now: {e}")
                })?;

                let sidecar = crate::exif_processing::load_sidecar(&sidecar_path);
                let export_xmp = crate::exif_processing::ExportXmp::from_metadata(&sidecar);

                let mut js_adjustments = export_batch::adjustments_for(
                    &image_path_str,
                    &adjustments_mode,
                    sidecar.adjustments,
                );
                // RapidRAW d01150362: src-tauri/src/export_processing.rs
                if matches!(adjustments_mode, ExportAdjustmentsMode::GlobalOverride(_)) {
                    crate::mods::override_ai::make_in_app(
                        &app_handle_clone,
                        &image_path_str,
                        &settings,
                        &mut js_adjustments,
                    )?;
                }

                hydrate_adjustments(&state, &mut js_adjustments);
                if !crate::mods::lut_provider::look_file_ready(
                    &app_handle_clone,
                    &js_adjustments,
                    &image_path_str,
                    &cancellation_token_clone,
                ) {
                    looks_missing_clone.fetch_add(1, Ordering::SeqCst);
                }
                let is_raw = is_raw_file(&source_path_str);
                let new_stem = export_batch::export_file_stem(
                    export_settings.filename_template.as_deref(),
                    std::path::Path::new(&source_path_str),
                    global_index + 1,
                    total_paths,
                    copy_number,
                );

                let new_filename = format!("{}.{}", new_stem, output_format);

                let mut output_path =
                    if export_settings.destination_type.as_deref() == Some("originalFolder") {
                        let mut dir = source_path
                            .parent()
                            .unwrap_or(std::path::Path::new(""))
                            .to_path_buf();
                        if let Some(sub) = &export_settings.subfolder {
                            let mut trimmed = sub.trim();

                            while trimmed.starts_with('/') || trimmed.starts_with('\\') {
                                trimmed = &trimmed[1..];
                            }

                            if !trimmed.is_empty() {
                                dir = dir.join(trimmed);
                            }
                        }

                        if let Err(e) = std::fs::create_dir_all(&dir) {
                            return Err(format!(
                                "Failed to create export subdirectory '{}': {}",
                                dir.display(),
                                e
                            ));
                        }

                        dir.join(&new_filename)
                    } else if is_explicit_file_path && total_paths == 1 {
                        output_folder_path.clone()
                    } else if export_settings.preserve_folders {
                        if let Some(rel_dir) = relative_export_dir_for_preserved_folders(
                            source_path.as_path(),
                            &base_origin_folders,
                        ) {
                            let full_dir = output_folder_path.join(rel_dir);
                            if let Err(e) = std::fs::create_dir_all(&full_dir) {
                                return Err(format!(
                                    "Failed to create export subdirectory '{}': {}",
                                    full_dir.display(),
                                    e
                                ));
                            }
                            full_dir.join(&new_filename)
                        } else {
                            output_folder_path.join(&new_filename)
                        }
                    } else {
                        output_folder_path.join(&new_filename)
                    };

                let extension = output_format.to_lowercase();

                if !(is_explicit_file_path && total_paths == 1) {
                    let mut used = used_paths_clone.lock_or_recover();
                    let parent_dir = output_path
                        .parent()
                        .unwrap_or(std::path::Path::new(""))
                        .to_path_buf();
                    let mut counter = 1;

                    while output_path.exists() || used.contains(&output_path) {
                        let incremented_filename =
                            format!("{}_{}.{}", new_stem, counter, extension);
                        output_path = parent_dir.join(&incremented_filename);
                        counter += 1;
                    }
                    used.insert(output_path.clone());
                }
                export_batch::create_output_folders(&output_path)?;

                let result: Result<(), String> = (|| {
                    if extension == "cube" {
                        let cube_bytes = export_adjustments_as_lut(
                            &js_adjustments,
                            &source_path_str,
                            &context_clone,
                            &state,
                            &app_handle_clone,
                            &cancellation_token_clone,
                        )?;
                        ensure_export_not_cancelled(&cancellation_token_clone)?;
                        crate::mods::atomic_write::write_atomic_shared(&output_path, cube_bytes)
                            .map_err(|e| e.to_string())?;
                        ensure_export_not_cancelled(&cancellation_token_clone)?;
                        return Ok(());
                    }

                    let started = std::time::Instant::now();
                    let loaded_image = if is_current_edit {
                        state
                            .original_image
                            .lock_or_recover()
                            .clone()
                            .filter(|loaded| {
                                parse_virtual_path(&loaded.path).0
                                    == parse_virtual_path(&source_path_str).0
                            })
                    } else {
                        None
                    };

                    let base_image = if let Some(loaded_image) = loaded_image {
                        composite_patches_on_image(
                            &loaded_image.image,
                            &js_adjustments,
                            crate::mods::highlight_rule::rule_for(Some(&source_path_str)),
                        )
                        .map_err(|e| format!("Failed to composite AI patches: {}", e))?
                    } else {
                        match read_file_mapped(Path::new(&source_path_str)) {
                            Ok(mmap) => load_and_composite(
                                &mmap,
                                &source_path_str,
                                &js_adjustments,
                                false,
                                &settings,
                                None,
                            )
                            .map_err(|e| format!("Failed to load from mmap: {}", e))?,
                            Err(_) => {
                                let bytes =
                                    fs::read(&source_path_str).map_err(|e| e.to_string())?;
                                load_and_composite(
                                    &bytes,
                                    &source_path_str,
                                    &js_adjustments,
                                    false,
                                    &settings,
                                    None,
                                )
                                .map_err(|e| format!("Failed to load from bytes: {}", e))?
                            }
                        }
                    };
                    ensure_export_not_cancelled(&cancellation_token_clone)?;
                    let decoded = started.elapsed();

                    let mut main_export_adjustments = js_adjustments.clone();
                    if export_settings.export_masks
                        && let Some(obj) = main_export_adjustments.as_object_mut()
                    {
                        obj.insert("masks".to_string(), serde_json::json!([]));
                    }

                    let final_image = process_image_for_export(
                        &source_path_str,
                        &base_image,
                        &main_export_adjustments,
                        &export_settings,
                        &context_clone,
                        &state,
                        is_raw,
                        &app_handle_clone,
                        Precision::for_path(&output_path),
                    )?;
                    ensure_export_not_cancelled(&cancellation_token_clone)?;
                    let developed = started.elapsed();
                    save_image_with_metadata(
                        &final_image,
                        &output_path,
                        &source_path_str,
                        &export_xmp,
                        &export_settings,
                    )?;
                    log::info!(
                        "[export] {}: decode {} ms, develop {} ms, encode and write {} ms",
                        output_path.display(),
                        decoded.as_millis(),
                        (developed - decoded).as_millis(),
                        (started.elapsed() - developed).as_millis(),
                    );
                    ensure_export_not_cancelled(&cancellation_token_clone)?;

                    if export_settings.preserve_timestamps {
                        set_timestamps_from_exif(Path::new(&source_path_str), &output_path);
                    }
                    ensure_export_not_cancelled(&cancellation_token_clone)?;

                    if export_settings.export_masks {
                        export_masks_for_image(
                            &base_image,
                            &js_adjustments,
                            &export_settings,
                            &output_path,
                            &source_path_str,
                            &export_xmp,
                            &context_clone,
                            &state,
                            is_raw,
                            &app_handle_clone,
                            &cancellation_token_clone,
                        )?;
                    }

                    Ok(())
                })();

                if !cancellation_token_clone.load(Ordering::SeqCst) {
                    let current_progress =
                        progress_counter_clone.fetch_add(1, Ordering::SeqCst) + 1;
                    let _ = app_handle_clone.emit(
                        "batch-export-progress",
                        serde_json::json!({
                            "current": current_progress,
                            "total": total_paths,
                            "path": &image_path_str
                        }),
                    );
                }

                drop(permit);
                if cancellation_token_clone.load(Ordering::SeqCst) {
                    Err("Export cancelled".to_string())
                } else {
                    result.map(|()| output_path)
                }
                })();
                // Each photo told the moment it is written, not when the batch ends.
                if let Some(tx) = &outcome_tx {
                    let _ = tx.send(ExportOutcome {
                        path: asked_as,
                        output: output.clone(),
                    });
                }
                output
            });

            join_handles.push((asked_path, handle));
        }

        let mut outcomes = Vec::new();
        for (path, handle) in join_handles {
            let output = match handle.await {
                Ok(output) => output,
                Err(e) => {
                    let crashed = Err(format!("Thread crashed: {}", e));
                    if let Some(tx) = &outcome_tx {
                        let _ = tx.send(ExportOutcome {
                            path: path.clone(),
                            output: crashed.clone(),
                        });
                    }
                    crashed
                }
            };
            outcomes.push(ExportOutcome { path, output });
        }

        let errors: Vec<String> = outcomes
            .iter()
            .filter_map(|outcome| outcome.output.as_ref().err().cloned())
            .collect();
        let error_count = errors.len();
        let export_state = app_handle.state::<AppState>();
        let finalized = finish_export_task(
            &export_state.export_task_token,
            &cancellation_token,
            |cancelled| {
                if cancelled {
                    log::info!("Batch export cancelled and worker cleanup completed");
                    let _ = app_handle.emit("export-cancelled", ());
                    return;
                }

                let looks_missing = looks_missing.load(Ordering::SeqCst);
                if looks_missing > 0 {
                    let _ = app_handle.emit("provider-look-export-missing", looks_missing);
                }

                for error in &errors {
                    log::error!("Export error: {}", error);
                    if total_paths == 1 {
                        let _ = app_handle.emit("export-error", error.clone());
                    }
                }

                if error_count > 0 && total_paths > 1 {
                    let _ = app_handle.emit(
                        "export-error",
                        failed_exports_message(error_count, total_paths, &errors),
                    );
                } else if error_count == 0 {
                    let _ = app_handle.emit(
                        "batch-export-progress",
                        serde_json::json!({ "current": total_paths, "total": total_paths, "path": "" }),
                    );
                    let _ = app_handle.emit("export-complete", ());
                }
            },
        );

        if !finalized {
            log::warn!("Ignoring terminal events from a stale export task");
        }
        // Dropping the sender here closes the channel: the export is over.
        drop(outcome_tx);
    });

    Ok(())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn export_images(
    paths: Vec<String>,
    output_folder_or_file: String,
    is_explicit_file_path: bool,
    base_origin_folders: Vec<String>,
    export_settings: ExportSettings,
    output_format: String,
    current_edit_path: Option<String>,
    current_edit_adjustments: Option<Value>,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    export_images_impl(
        paths,
        output_folder_or_file,
        is_explicit_file_path,
        base_origin_folders,
        export_settings,
        output_format,
        ExportAdjustmentsMode::UseSidecars {
            active_path: current_edit_path,
            active_adjustments: current_edit_adjustments,
        },
        state,
        app_handle,
        None,
    )
    .await
}

/// The paths a folder export renders, and how many `--edited-only` left out.
fn headless_folder_paths(
    images: Vec<crate::file_management::ImageFile>,
    edited_only: bool,
) -> (Vec<String>, usize) {
    let listed = images.len();
    let paths: Vec<String> = images
        .into_iter()
        .filter(|img| !edited_only || img.is_edited())
        .map(|img| img.path)
        .collect();
    let skipped = listed - paths.len();
    (paths, skipped)
}

/// The paths of a `--files` list: one per line, blank lines left out.
fn headless_list_paths(list: &str) -> Vec<String> {
    list.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Why a photo or virtual copy (`IMG.CR3?vc=a1b2c3`) asked for cannot be exported.
fn headless_missing(path: &str) -> Option<String> {
    let (photo, copy_id) = split_virtual_path(path);
    if !Path::new(photo).exists() {
        return Some(format!("Source path does not exist: {}", photo));
    }
    match copy_id {
        Some(id) if !sidecar_for(Path::new(photo), Some(id)).exists() => {
            Some(format!("Virtual copy {} does not exist", id))
        }
        _ => None,
    }
}

/// The JSON line a headless export prints on stdout for each photo asked for.
fn headless_result_line(path: &str, output: &Result<PathBuf, String>) -> String {
    let (source, copy) = split_virtual_path(path);
    let line = match output {
        Ok(file) => serde_json::json!({
            "source": source,
            "copy": copy,
            "output": file.to_string_lossy(),
            "ok": true,
        }),
        Err(error) => serde_json::json!({
            "source": source,
            "copy": copy,
            "ok": false,
            "error": error,
        }),
    };
    line.to_string()
}

pub async fn run_headless_export(
    session: crate::launch_request::HeadlessExportSession,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    cli_eprintln!("Starting headless export...");
    set_runtime_depth(TiffDepth::from_u8(session.tiff_bit_depth));
    let state = app_handle.state::<crate::AppState>();

    let mut paths = Vec::new();
    let mut skipped = 0;
    if let Some(list) = &session.files {
        let content = std::fs::read_to_string(list)
            .map_err(|e| format!("Failed to read file list {}: {}", list, e))?;
        paths = headless_list_paths(&content);
    } else if Path::new(&session.source).is_dir() {
        let images = crate::file_management::list_images_recursive(
            session.source.clone(),
            app_handle.clone(),
        )
        .await?;
        (paths, skipped) = headless_folder_paths(images, session.edited_only);
    } else {
        paths.push(session.source.clone());
    }

    if skipped > 0 {
        cli_eprintln!("Skipped {} unedited images (--edited-only).", skipped);
    }
    // The same names every run: a photo sorts before its copies, which take `_VC01`, `_VC02`...
    paths.sort();
    let asked = paths.len();
    let mut failed = 0;
    paths.retain(|path| match headless_missing(path) {
        None => true,
        Some(error) => {
            cli_println!("{}", headless_result_line(path, &Err(error)));
            failed += 1;
            false
        }
    });
    if paths.is_empty() {
        if failed > 0 {
            return Err(format!("{} of {} exports failed.", failed, asked));
        }
        if skipped > 0 {
            cli_eprintln!("No edited images found at the source path; nothing to export.");
            return Ok(());
        }
        return Err("No supported images found at the source path.".to_string());
    }

    let output_path = std::path::Path::new(&session.output);
    let is_explicit_file_path =
        paths.len() == 1 && output_path.extension().is_some() && !output_path.is_dir();

    if is_explicit_file_path {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output parent directory: {}", e))?;
        }
    } else {
        std::fs::create_dir_all(&session.output)
            .map_err(|e| format!("Failed to create output directory: {}", e))?;
    }

    cli_eprintln!("Found {} images to export. Processing...", paths.len());

    let export_settings = ExportSettings {
        jpeg_quality: session.quality,
        resize: session.fit.clone().or_else(|| {
            session.long_edge.map(|value| ResizeOptions {
                mode: ResizeMode::LongEdge,
                value,
                dont_enlarge: true,
                ..Default::default()
            })
        }),
        border: None,
        pad: None,
        keep_metadata: session.keep_metadata,
        preserve_timestamps: true,
        strip_gps: false,
        filename_template: None,
        watermark: None,
        export_masks: false,
        preserve_folders: true,
        destination_type: None,
        subfolder: None,
        dpi: None,
        output_sharpening: session.output_sharpening,
        develop_at_output_size: true,
    };

    let mut custom_adjustments = None;
    if let Some(adj_path) = &session.adjustments_override {
        let content = std::fs::read_to_string(adj_path)
            .map_err(|e| format!("Failed to read adjustments file: {}", e))?;
        let json: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse adjustments JSON: {}", e))?;
        custom_adjustments = Some(json);
        cli_eprintln!(
            "Loaded custom adjustments to override sidecars from: {}",
            adj_path
        );
    }

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    let mode = if let Some(adj) = custom_adjustments {
        ExportAdjustmentsMode::GlobalOverride(adj)
    } else {
        ExportAdjustmentsMode::UseSidecars {
            active_path: None,
            active_adjustments: None,
        }
    };

    // A list's photos come from anywhere: they all go straight into the output folder.
    let base_origin_folders = match session.files {
        Some(_) => Vec::new(),
        None => vec![session.source],
    };

    let exporting = paths.len();
    export_images_impl(
        paths,
        session.output,
        is_explicit_file_path,
        base_origin_folders,
        export_settings,
        session.format,
        mode,
        state.clone(),
        app_handle.clone(),
        Some(tx),
    )
    .await?;

    // One line per photo as it is written, so Shoebox can show it at once.
    let mut reported = 0;
    while let Some(outcome) = rx.recv().await {
        cli_println!("{}", headless_result_line(&outcome.path, &outcome.output));
        failed += usize::from(outcome.output.is_err());
        reported += 1;
    }
    if reported < exporting {
        return Err("Export task panicked or was cancelled.".to_string());
    }
    if failed > 0 {
        return Err(format!("{} of {} exports failed.", failed, asked));
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_export(
    state: tauri::State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    match request_export_cancellation(&state.export_task_token, || {
        let _ = app_handle.emit("export-cancelling", ());
    }) {
        ExportCancellationRequest::Requested => {
            log::info!("Export cancellation requested; workers will stop at the next checkpoint");
        }
        ExportCancellationRequest::AlreadyRequested => {
            log::info!("Export cancellation was already requested");
        }
        ExportCancellationRequest::NoActiveTask => {
            return Err("No export task is currently running.".to_string());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn estimate_export_sizes(
    paths: Vec<String>,
    export_settings: ExportSettings,
    output_format: String,
    current_edit_path: Option<String>,
    current_edit_adjustments: Option<Value>,
    state: tauri::State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<Option<usize>, String> {
    // `None`: the open photo is still loading, so there is nothing to estimate yet.
    if output_format.to_lowercase() == "cube" {
        return Ok(Some(1_050_000 * paths.len()));
    }

    if paths.is_empty() {
        return Ok(Some(0));
    }

    let first_path = &paths[0];
    let (source_path, sidecar_path) = parse_virtual_path(first_path);
    let rule = crate::mods::highlight_rule::rule_for(Some(first_path)); // Argentum: the rule of the photo's edit
    let source_path_str = source_path.to_string_lossy().to_string();

    // RapidRAW f01c328c: src-tauri/src/export_processing.rs
    let current_edit = match current_edit_adjustments {
        Some(adjustments)
            if export_batch::is_open_edit(first_path, current_edit_path.as_deref()) =>
        {
            let loaded_image = state
                .original_image
                .lock_or_recover()
                .clone()
                .filter(|image| image.path == *first_path);
            match loaded_image {
                Some(loaded_image) => Some((loaded_image, adjustments)),
                None => return Ok(None),
            }
        }
        _ => None,
    };

    let context = get_or_init_gpu_context(&state, &app_handle)?;
    let is_raw = is_raw_file(&source_path_str);
    let settings = load_settings(app_handle.clone()).unwrap_or_default();

    let single_image_extrapolated_size: usize = if let Some((loaded_image, mut adjustments_clone)) =
        current_edit
    {
        hydrate_adjustments(&state, &mut adjustments_clone);

        let new_transform_hash = crate::mods::cache_key::preview_transform_hash(
            &loaded_image.path,
            &adjustments_clone,
        );
        let cached_preview_lock = state
            .cached_preview
            .lock_or_recover();
        let preview_dim = settings
            .editor_preview_resolution
            .unwrap_or(DEFAULT_EDITOR_PREVIEW_PX);

        let (preview_image, scale, unscaled_crop_offset) = if let Some(cached) =
            &*cached_preview_lock
        {
            if cached.transform_hash == new_transform_hash && cached.preview_dim == preview_dim {
                let img = Arc::clone(&cached.image);
                let s = cached.scale;
                let offset = cached.unscaled_crop_offset;
                drop(cached_preview_lock);
                (img, s, offset)
            } else {
                drop(cached_preview_lock);
                generate_transformed_preview(
                    &state,
                    &loaded_image,
                    &adjustments_clone,
                    preview_dim,
                )?
            }
        } else {
            drop(cached_preview_lock);
            generate_transformed_preview(&state, &loaded_image, &adjustments_clone, preview_dim)?
        };

        let (img_w, img_h) = preview_image.dimensions();
        // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
        let mask_definitions: Vec<MaskDefinition> =
            crate::mods::mask_anchor::mask_definitions(&adjustments_clone, crate::mods::highlight_rule::rule_for(Some(&loaded_image.path)));

        let scaled_crop_offset = (
            unscaled_crop_offset.0 * scale,
            unscaled_crop_offset.1 * scale,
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
                    scale,
                    scaled_crop_offset,
                    &adjustments_clone,
                )
            })
            .collect();

        let render = resolve_render_options_from_handle(&app_handle, is_raw);
        let mut all_adjustments =
            get_all_adjustments_from_json(&adjustments_clone, is_raw, loaded_image.as_shot, render, Some(source_path_str.as_str()));
        all_adjustments.global.show_clipping = 0;

        let lut = lut_of_edit(&state, &adjustments_clone, &source_path_str);
        let unique_hash =
            calculate_full_job_hash(&loaded_image.path, &adjustments_clone).wrapping_add(1);

        let processed_preview = render_for_estimate(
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
            "estimate_export_size",
            Precision::for_extension(&output_format),
        )?;

        let preview_bytes =
            encode_image_to_bytes(&processed_preview, &output_format, &export_settings)?;
        let preview_byte_size = preview_bytes.len();

        let (transformed_full_res, _) =
            apply_all_transformations(&loaded_image.image, &adjustments_clone, rule);
        let (full_w, full_h) = transformed_full_res.dimensions();

        let (final_full_w, final_full_h) =
            compute_export_output_size(full_w, full_h, &export_settings);

        let (processed_preview_w, processed_preview_h) = processed_preview.dimensions();
        let pixel_ratio = if processed_preview_w > 0 && processed_preview_h > 0 {
            (final_full_w as f64 * final_full_h as f64)
                / (processed_preview_w as f64 * processed_preview_h as f64)
        } else {
            1.0
        };

        (preview_byte_size as f64 * pixel_ratio) as usize
    } else {
        let metadata = crate::exif_processing::load_sidecar(&sidecar_path);
        let mut js_adjustments = metadata.adjustments;

        const ESTIMATE_DIM: u32 = 1280;

        let file_slice: Vec<u8>;
        let mmap_guard;
        let file_data: &[u8] = match read_file_mapped(Path::new(&source_path_str)) {
            Ok(mmap) => {
                mmap_guard = Some(mmap);
                mmap_guard.as_ref().unwrap()
            }
            Err(_) => {
                file_slice = fs::read(&source_path_str).map_err(|io_err| io_err.to_string())?;
                &file_slice
            }
        };

        let original_image =
            load_base_image_from_bytes(file_data, &source_path_str, true, &settings, None)
                .map_err(|e| e.to_string())?;

        let raw_scale_factor = if is_raw {
            crate::raw_processing::get_fast_demosaic_scale_factor(
                file_data,
                original_image.width(),
                original_image.height(),
            )
        } else {
            1.0
        };

        if let Some(crop_val) = js_adjustments.get_mut("crop")
            && let Ok(c) = serde_json::from_value::<Crop>(crop_val.clone())
        {
            *crop_val = serde_json::to_value(Crop {
                x: c.x * raw_scale_factor as f64,
                y: c.y * raw_scale_factor as f64,
                width: c.width * raw_scale_factor as f64,
                height: c.height * raw_scale_factor as f64,
            })
            .unwrap_or(serde_json::Value::Null);
        }

        let (transformed_shrunk_res, unscaled_crop_offset) =
            apply_all_transformations(Cow::Borrowed(&original_image), &js_adjustments, rule);
        let (shrunk_w, shrunk_h) = transformed_shrunk_res.dimensions();

        let preview_base = if shrunk_w > ESTIMATE_DIM || shrunk_h > ESTIMATE_DIM {
            downscale_f32_image(transformed_shrunk_res.as_ref(), ESTIMATE_DIM, ESTIMATE_DIM)
        } else {
            transformed_shrunk_res.into_owned()
        };

        let (preview_w, preview_h) = preview_base.dimensions();
        let gpu_scale = if shrunk_w > 0 {
            preview_w as f32 / shrunk_w as f32
        } else {
            1.0
        };
        let total_scale = gpu_scale * raw_scale_factor;

        // Argentum: each mask on the edit's geometry (mods/mask_anchor.rs).
        let mask_definitions: Vec<MaskDefinition> =
            crate::mods::mask_anchor::mask_definitions(&js_adjustments, rule);
        let scaled_crop_offset = (
            unscaled_crop_offset.0 * gpu_scale,
            unscaled_crop_offset.1 * gpu_scale,
        );

        let mask_bitmaps: Vec<Arc<ImageBuffer<Luma<u8>, Vec<u8>>>> = mask_definitions
            .iter()
            .filter_map(|def| {
                get_cached_or_generate_mask(
                    &state,
                    &source_path_str,
                    def,
                    preview_w,
                    preview_h,
                    total_scale,
                    scaled_crop_offset,
                    &js_adjustments,
                )
            })
            .collect();

        let render = resolve_render_options_from_handle(&app_handle, is_raw);
        let mut all_adjustments = get_all_adjustments_from_json(
            &js_adjustments,
            is_raw,
            as_shot(&source_path_str),
            render,
            Some(source_path_str.as_str()),
        );
        all_adjustments.global.show_clipping = 0;

        let lut = lut_of_edit(&state, &js_adjustments, &source_path_str);
        let unique_hash =
            calculate_full_job_hash(&source_path_str, &js_adjustments).wrapping_add(1);

        let processed_preview = render_for_estimate(
            &context,
            &state,
            &preview_base,
            unique_hash,
            RenderRequest {
                adjustments: all_adjustments,
                mask_bitmaps: &mask_bitmaps,
                lut,
                roi: None,
            },
            "estimate_batch_export_size",
            Precision::for_extension(&output_format),
        )?;

        let preview_bytes =
            encode_image_to_bytes(&processed_preview, &output_format, &export_settings)?;
        let single_image_estimated_size = preview_bytes.len();

        let full_w = (shrunk_w as f32 / raw_scale_factor).round() as u32;
        let full_h = (shrunk_h as f32 / raw_scale_factor).round() as u32;

        let (final_full_w, final_full_h) =
            compute_export_output_size(full_w, full_h, &export_settings);

        let (processed_preview_w, processed_preview_h) = processed_preview.dimensions();
        let pixel_ratio = if processed_preview_w > 0 && processed_preview_h > 0 {
            (final_full_w as f64 * final_full_h as f64)
                / (processed_preview_w as f64 * processed_preview_h as f64)
        } else {
            1.0
        };

        (single_image_estimated_size as f64 * pixel_ratio) as usize
    };

    Ok(Some(single_image_extrapolated_size * paths.len()))
}

#[cfg(test)]
mod headless_tests {
    use super::{
        headless_folder_paths, headless_list_paths, headless_missing, headless_result_line,
    };
    use crate::file_management::{ImageFile, VIRTUAL_COPY, sidecar_for};
    use serde_json::json;
    use std::path::PathBuf;

    fn image(path: &str, is_edited: bool) -> ImageFile {
        serde_json::from_value(json!({
            "path": path,
            "modified": 0,
            "is_edited": is_edited,
            "has_provider_look": false,
            "rating": 0,
            "is_virtual_copy": false,
            "is_cloud_placeholder": false,
            "is_raw": true,
        }))
        .unwrap()
    }

    fn folder() -> Vec<ImageFile> {
        vec![
            image("a.cr3", true),
            image("b.cr3", false),
            image("c.cr3", true),
        ]
    }

    #[test]
    fn a_folder_exports_every_image_by_default() {
        let (paths, skipped) = headless_folder_paths(folder(), false);
        assert_eq!(paths, ["a.cr3", "b.cr3", "c.cr3"]);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn edited_only_keeps_the_edited_images_and_counts_the_rest() {
        let (paths, skipped) = headless_folder_paths(folder(), true);
        assert_eq!(paths, ["a.cr3", "c.cr3"]);
        assert_eq!(skipped, 1);
    }

    #[test]
    fn edited_only_on_an_unedited_folder_leaves_nothing() {
        let (paths, skipped) = headless_folder_paths(vec![image("b.cr3", false)], true);
        assert!(paths.is_empty());
        assert_eq!(skipped, 1);
    }

    #[test]
    fn a_file_list_reads_one_path_per_line() {
        let list = "\u{feff}C:\\a b\\IMG.CR3\r\n\r\n  D:\\IMG.CR2?vc=a1b2c3  \n";
        assert_eq!(
            headless_list_paths(list),
            ["C:\\a b\\IMG.CR3", "D:\\IMG.CR2?vc=a1b2c3"]
        );
    }

    #[test]
    fn a_missing_photo_or_virtual_copy_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG.CR3");
        let photo_str = photo.to_string_lossy().into_owned();
        assert!(headless_missing(&photo_str).is_some());

        std::fs::write(&photo, b"raw").unwrap();
        let copy = format!("{photo_str}{VIRTUAL_COPY}a1b2c3");
        assert_eq!(headless_missing(&photo_str), None);
        assert_eq!(
            headless_missing(&copy).as_deref(),
            Some("Virtual copy a1b2c3 does not exist")
        );

        std::fs::write(sidecar_for(&photo, Some("a1b2c3")), b"{}").unwrap();
        assert_eq!(headless_missing(&copy), None);
    }

    #[test]
    fn each_photo_gets_a_json_line_naming_its_copy_and_file() {
        let line = headless_result_line(
            &format!("IMG.CR3{VIRTUAL_COPY}a1b2c3"),
            &Ok(PathBuf::from("out/IMG_edited.jpg")),
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&line).unwrap(),
            json!({ "source": "IMG.CR3", "copy": "a1b2c3", "output": "out/IMG_edited.jpg", "ok": true })
        );

        let line = headless_result_line("IMG.CR3", &Err("Failed to load".to_string()));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&line).unwrap(),
            json!({ "source": "IMG.CR3", "copy": null, "ok": false, "error": "Failed to load" })
        );
        assert!(!line.contains('\n'));
    }
}

#[cfg(test)]
mod export_write_tests {
    use super::*;

    /// A watermark saved as a PNG but named .jpg (a common rename) failed the
    /// export: it was opened by its extension.
    #[test]
    fn a_watermark_is_read_by_its_content_not_its_extension() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo.jpg");
        DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 128])))
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        let mut base = DynamicImage::ImageRgb8(image::RgbImage::new(64, 64));
        let settings = WatermarkSettings {
            path: path.to_string_lossy().into_owned(),
            anchor: WatermarkAnchor::Center,
            scale: 25.0,
            spacing: 0.0,
            opacity: 100.0,
        };
        apply_watermark(&mut base, &settings).expect("the watermark applies");
    }

    fn settings() -> ExportSettings {
        serde_json::from_value(serde_json::json!({
            "jpegQuality": 90,
            "resize": null,
            "keepMetadata": false,
            "stripGps": false,
            "filenameTemplate": null,
            "watermark": null,
        }))
        .unwrap()
    }

    fn tiny_image() -> DynamicImage {
        let pixels = image::RgbImage::from_fn(8, 8, |x, y| {
            image::Rgb([(x * 30) as u8, (y * 30) as u8, (x * y) as u8])
        });
        DynamicImage::ImageRgb8(pixels)
    }

    fn save(path: &Path) -> Result<(), String> {
        let xmp = exif_processing::ExportXmp::from_metadata(
            &crate::image_processing::ImageMetadata::default(),
        );
        save_image_with_metadata(&tiny_image(), path, "", &xmp, &settings())
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The bytes the export wrote before it went through a temporary file:
    /// the same encoder and metadata calls, computed on this machine.
    fn bytes_as_before(extension: &str) -> Vec<u8> {
        let settings = settings();
        let mut bytes = encode_image_to_bytes(&tiny_image(), extension, &settings).unwrap();
        let xmp = exif_processing::ExportXmp::from_metadata(
            &crate::image_processing::ImageMetadata::default(),
        );
        write_export_metadata(
            &mut bytes,
            "",
            extension,
            settings.keep_metadata,
            settings.strip_gps,
            &xmp,
            settings.dpi,
        )
        .unwrap();
        bytes
    }

    #[test]
    fn a_finished_export_has_the_bytes_it_always_had() {
        let dir = tempfile::tempdir().unwrap();
        for extension in ["jpg", "png", "tiff"] {
            let path = dir.path().join(format!("IMG.{extension}"));
            save(&path).unwrap();
            assert_eq!(fs::read(&path).unwrap(), bytes_as_before(extension));
        }
        assert_eq!(names_in(dir.path()), ["IMG.jpg", "IMG.png", "IMG.tiff"]);
    }

    #[test]
    fn a_failed_encode_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save(&dir.path().join("IMG.xyz")).is_err());
        assert!(names_in(dir.path()).is_empty());
    }

    #[test]
    fn a_failed_encode_keeps_the_earlier_export() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("IMG.xyz");
        fs::write(&path, b"the earlier export").unwrap();
        assert!(save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"the earlier export");
        assert_eq!(names_in(dir.path()), ["IMG.xyz"]);
    }

    #[test]
    fn a_write_that_cannot_land_leaves_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        // A folder under the export's name: the final rename must fail, after
        // the whole image was written to the temporary file.
        let path = dir.path().join("IMG.jpg");
        fs::create_dir(&path).unwrap();
        assert!(save(&path).is_err());
        assert!(path.is_dir());
        assert_eq!(names_in(dir.path()), ["IMG.jpg"]);
    }

    #[test]
    fn a_new_export_is_readable_by_others_like_any_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("IMG.png");
        save(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let control = dir.path().join("control");
            fs::write(&control, b"x").unwrap();
            assert_eq!(
                path.metadata().unwrap().permissions().mode() & 0o777,
                control.metadata().unwrap().permissions().mode() & 0o777,
            );
        }
    }
}

#[cfg(test)]
mod export_size_limit_tests {
    use super::*;

    fn settings(mode: &str, value: u32, dont_enlarge: bool) -> ExportSettings {
        serde_json::from_value(serde_json::json!({
            "jpegQuality": 90,
            "resize": { "mode": mode, "value": value, "dontEnlarge": dont_enlarge },
            "keepMetadata": false,
            "stripGps": false,
            "filenameTemplate": null,
            "watermark": null,
        }))
        .unwrap()
    }

    fn photo_with_an_edge() -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(240, 160, |x, y| {
            let t = ((x as f32 - 120.0) / 9.0 + 0.5).clamp(0.0, 1.0);
            let v = (60.0 + 130.0 * t + ((x * 5 + y * 3) % 4) as f32) as u8;
            image::Rgb([v, v, v])
        }))
    }

    /// An export that does not ask for output sharpening is the export it
    /// always was, byte for byte, resized or not; asking for it changes it.
    #[test]
    fn output_sharpening_is_off_unless_the_export_asks_and_then_follows_the_resize() {
        let off = settings("longEdge", 120, false);
        assert!(!off.output_sharpening.enabled);
        let (plain, _) = apply_export_geometry(photo_with_an_edge(), &off).unwrap();
        let by_hand = photo_with_an_edge().resize(120, 80, imageops::FilterType::Lanczos3);
        assert_eq!(plain.as_bytes(), by_hand.as_bytes());

        let mut on = settings("longEdge", 120, false);
        on.output_sharpening.enabled = true;
        let (sharp, geometry) = apply_export_geometry(photo_with_an_edge(), &on).unwrap();
        assert_eq!((geometry.canvas_w, geometry.canvas_h), (120, 80));
        assert_ne!(sharp.as_bytes(), plain.as_bytes());
        // Sharpened after the resize: what it equals is the resized picture
        // sharpened, not the full-size picture sharpened and shrunk.
        let want = crate::mods::rm_output_sharpening::apply(by_hand, &on.output_sharpening, None);
        assert_eq!(sharp.as_bytes(), want.as_bytes());

        // A border is not sharpened: the pad colour stays flat.
        let mut padded = with_border_and_pad(settings("longEdge", 120, false));
        padded.output_sharpening.enabled = true;
        let (canvas, geometry) = apply_export_geometry(photo_with_an_edge(), &padded).unwrap();
        let rgb = canvas.to_rgb8();
        let corner = *rgb.get_pixel(0, 0);
        assert!(geometry.canvas_w >= geometry.photo_w);
        assert_eq!(corner, *rgb.get_pixel(1, 1));
    }

    #[test]
    fn a_normal_resize_passes_in_every_mode() {
        for mode in ["longEdge", "shortEdge", "width", "height"] {
            assert!(check_export_size(6000, 4000, &settings(mode, 2048, false)).is_ok());
            assert!(check_export_size(6000, 4000, &settings(mode, 8000, false)).is_ok());
        }
    }

    fn with_resize(resize: serde_json::Value, dpi: Option<u16>) -> ExportSettings {
        serde_json::from_value(serde_json::json!({
            "jpegQuality": 90,
            "resize": resize,
            "dpi": dpi,
            "keepMetadata": false,
            "stripGps": false,
            "filenameTemplate": null,
            "watermark": null,
        }))
        .unwrap()
    }

    #[test]
    fn today_s_four_modes_and_their_saved_form_mean_what_they_meant() {
        // A resize saved before the other sizes existed has only these three keys.
        for (mode, want) in [
            ("longEdge", (2048, 1365)),
            ("shortEdge", (3072, 2048)),
            ("width", (2048, 1365)),
            ("height", (3072, 2048)),
        ] {
            let s = with_resize(serde_json::json!({ "mode": mode, "value": 2048, "dontEnlarge": true }), None);
            assert_eq!(compute_export_output_size(6000, 4000, &s), want, "{mode}");
        }
    }

    #[test]
    fn the_new_sizes_are_set_by_the_export_settings() {
        let boxed = with_resize(
            serde_json::json!({ "mode": "dimensions", "value": 1080, "heightPx": 1350, "dontEnlarge": true }),
            None,
        );
        assert_eq!(compute_export_output_size(6000, 4000, &boxed), (1350, 900));
        let mp = with_resize(serde_json::json!({ "mode": "megapixels", "value": 0, "megapixels": 6.0, "dontEnlarge": true }), None);
        assert_eq!(compute_export_output_size(6000, 4000, &mp), (3000, 2000));
        let pct = with_resize(serde_json::json!({ "mode": "percent", "value": 0, "percent": 25.0, "dontEnlarge": true }), None);
        assert_eq!(compute_export_output_size(6000, 4000, &pct), (1500, 1000));
    }

    #[test]
    fn a_print_size_follows_the_exports_resolution() {
        let print = |dpi| with_resize(
            serde_json::json!({ "mode": "printSize", "value": 0, "widthMm": 100.0, "heightMm": 150.0, "dontEnlarge": true }),
            dpi,
        );
        assert_eq!(compute_export_output_size(6000, 4000, &print(Some(300))), (1772, 1181));
        assert_eq!(compute_export_output_size(6000, 4000, &print(Some(600))), (3543, 2362));
        // A 6960 x 4640 photo (a 32 MP camera): 1771.65 px is the long edge asked for.
        let got = compute_export_output_size(6960, 4640, &print(Some(300)));
        assert_eq!(got, (1772, 1181), "{got:?}");
        // No resolution (a format without one): 300.
        assert_eq!(compute_export_output_size(6000, 4000, &print(None)), (1772, 1181));
    }

    #[test]
    fn the_new_sizes_never_enlarge_unless_the_export_allows_it() {
        let pct = |dont| with_resize(serde_json::json!({ "mode": "percent", "value": 0, "percent": 200.0, "dontEnlarge": dont }), None);
        assert_eq!(compute_export_output_size(1200, 800, &pct(true)), (1200, 800));
        assert_eq!(compute_export_output_size(1200, 800, &pct(false)), (2400, 1600));
    }

    #[test]
    fn a_new_size_missing_its_numbers_or_out_of_range_is_refused_before_any_photo() {
        for bad in [
            serde_json::json!({ "mode": "dimensions", "value": 1080, "dontEnlarge": true }),
            serde_json::json!({ "mode": "megapixels", "value": 0, "dontEnlarge": true }),
            serde_json::json!({ "mode": "megapixels", "value": 0, "megapixels": 0.0, "dontEnlarge": true }),
            serde_json::json!({ "mode": "percent", "value": 0, "percent": 150.0, "dontEnlarge": true }),
            serde_json::json!({ "mode": "printSize", "value": 0, "widthMm": 100.0, "dontEnlarge": true }),
        ] {
            assert!(check_resize_request(&with_resize(bad.clone(), None)).is_err(), "{bad}");
        }
        let fine = serde_json::json!({ "mode": "percent", "value": 0, "percent": 50.0, "dontEnlarge": true });
        assert!(check_resize_request(&with_resize(fine, None)).is_ok());
    }

    #[test]
    fn a_border_is_sized_with_the_photo_by_a_new_size_too() {
        let mut s = with_resize(serde_json::json!({ "mode": "percent", "value": 0, "percent": 50.0, "dontEnlarge": true }), None);
        s.border = serde_json::from_value(serde_json::json!({
            "basis": "longEdge", "horizontalPercent": 10.0, "verticalPercent": 10.0, "color": "#ffffff"
        })).ok();
        let (w, h) = compute_export_output_size(6000, 4000, &s);
        let (bw, bh) = compute_export_output_size(6000, 4000, &{ let mut p = s.clone(); p.border = None; p });
        assert!(w > bw && h > bh, "{w}x{h} vs {bw}x{bh}");
    }

    #[test]
    fn the_headless_fit_flag_names_each_new_size() {
        let size = |spec: &str, dpi| {
            let options = ResizeOptions::from_fit_flag(spec).unwrap();
            let s = with_resize(serde_json::to_value(&options).unwrap(), dpi);
            compute_export_output_size(6000, 4000, &s)
        };
        assert_eq!(size("dimensions:1080x1350", None), (1350, 900));
        assert_eq!(size("megapixels:6", None), (3000, 2000));
        assert_eq!(size("percent:25", None), (1500, 1000));
        assert_eq!(size("print:15x10", Some(300)), (1772, 1181));
        assert!(ResizeOptions::from_fit_flag("print:15").is_err());
        assert!(ResizeOptions::from_fit_flag("percent:150").is_err());
        assert!(ResizeOptions::from_fit_flag("fit:3").is_err());
        assert!(ResizeOptions::from_fit_flag("megapixels:x").is_err());
    }

    #[test]
    fn the_request_is_flat_as_before_and_grouped_in_the_panel_s_preset() {
        let options: ResizeOptions = serde_json::from_value(serde_json::json!({
            "mode": "megapixels", "value": 0, "dontEnlarge": true, "megapixels": 8.0
        }))
        .unwrap();
        assert_eq!(options.fit_values.megapixels, Some(8.0));
        let back = serde_json::to_value(&options).unwrap();
        assert_eq!(back["megapixels"], 8.0);
        assert!(back.get("fitValues").is_none());
    }

    #[test]
    fn a_relative_size_is_not_applied_again_to_a_photo_developed_at_the_output_size() {
        // 25 % of 6000 x 4000 is 1500 x 1000: that photo, written already, must stay so.
        let already = DynamicImage::ImageRgb8(image::RgbImage::new(1500, 1000));
        let mut s = with_resize(
            serde_json::json!({ "mode": "percent", "value": 0, "percent": 25.0, "dontEnlarge": true }),
            None,
        );
        s.develop_at_output_size = true;
        let (out, _) = apply_export_geometry(already.clone(), &s).unwrap();
        assert_eq!(out.dimensions(), (1500, 1000));
        // Rendered at full size instead, the one resize is here.
        s.develop_at_output_size = false;
        let (out, _) = apply_export_geometry(DynamicImage::ImageRgb8(image::RgbImage::new(600, 400)), &s).unwrap();
        assert_eq!(out.dimensions(), (150, 100));
    }

    #[test]
    fn a_zero_target_is_refused_in_every_mode() {
        for mode in ["longEdge", "shortEdge", "width", "height"] {
            for dont_enlarge in [false, true] {
                let result = check_export_size(6000, 4000, &settings(mode, 0, dont_enlarge));
                // "Don't enlarge" with a zero target still resizes down to zero.
                assert!(result.is_err(), "{mode} {dont_enlarge}");
            }
        }
    }

    #[test]
    fn a_square_target_is_refused_just_over_the_limit_and_accepted_just_under() {
        // A 1:1 photo: the long edge is the side, so the limit is 20000 x 20000.
        assert!(check_export_size(1000, 1000, &settings("longEdge", 20_000, false)).is_ok());
        let error =
            check_export_size(1000, 1000, &settings("longEdge", 20_001, false)).unwrap_err();
        assert!(error.contains("20001x20001"), "{error}");
        assert!(error.contains("400 megapixels"), "{error}");
    }

    #[test]
    fn a_runaway_value_is_refused_in_every_mode() {
        for mode in ["longEdge", "shortEdge", "width", "height"] {
            assert!(check_export_size(6000, 4000, &settings(mode, 1_000_000, false)).is_err());
            assert!(check_export_size(6000, 4000, &settings(mode, u32::MAX, false)).is_err());
        }
    }

    #[test]
    fn dont_enlarge_keeps_a_big_target_harmless() {
        assert!(check_export_size(6000, 4000, &settings("longEdge", 1_000_000, true)).is_ok());
    }

    fn with_border_and_pad(mut settings: ExportSettings) -> ExportSettings {
        settings.border = Some(
            serde_json::from_value(serde_json::json!({
                "horizontalPercent": 5.0, "verticalPercent": 5.0, "color": "#ffffff"
            }))
            .unwrap(),
        );
        settings.pad = Some(
            serde_json::from_value(serde_json::json!({
                "ratioWidth": 1.0, "ratioHeight": 1.0, "color": "#000000"
            }))
            .unwrap(),
        );
        settings
    }

    #[test]
    fn a_zero_target_is_refused_with_a_border_or_pad_too() {
        for mode in ["longEdge", "shortEdge", "width", "height"] {
            let error = check_export_size(6000, 4000, &with_border_and_pad(settings(mode, 0, false)))
                .unwrap_err();
            assert!(error.contains("at least 1 pixel"), "{mode}: {error}");
        }
        // The same settings with a real target pass.
        assert!(check_export_size(6000, 4000, &with_border_and_pad(settings("longEdge", 2048, false))).is_ok());
    }

    #[test]
    fn a_batch_asks_for_the_request_once_before_any_photo() {
        assert!(check_resize_request(&settings("width", 2048, false)).is_ok());
        assert!(check_resize_request(&settings("width", 0, false)).is_err());
        assert!(check_resize_request(&settings("height", u32::MAX, false)).is_err());
        let mut none = settings("longEdge", 0, false);
        none.resize = None;
        assert!(check_resize_request(&none).is_ok());
    }

    #[test]
    fn the_batch_summary_names_a_reason_all_photos_share() {
        let same = vec!["too big".to_string(), "too big".to_string()];
        assert_eq!(
            failed_exports_message(2, 5, &same),
            "2 of 5 exports failed: too big"
        );
        let mixed = vec!["too big".to_string(), "disk full".to_string()];
        assert_eq!(failed_exports_message(2, 5, &mixed), "2 of 5 exports failed");
        let one = vec!["too big".to_string()];
        assert_eq!(failed_exports_message(1, 5, &one), "1 of 5 exports failed");
    }

    #[test]
    fn no_resize_leaves_the_photo_as_it_is() {
        let mut none = settings("longEdge", 1, false);
        none.resize = None;
        assert!(check_export_size(6000, 4000, &none).is_ok());
    }

    #[test]
    fn a_lut_export_carries_no_measured_stage() {
        let edit = serde_json::json!({
            "blacks": -40.0, "whites": 30.0, "dehaze": 25.0, "shadows": 35.0, "highlights": -20.0
        });
        let all = lut_adjustments(
            &edit,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        assert_eq!(all.global.ag_local_tone, Default::default());
    }
}
