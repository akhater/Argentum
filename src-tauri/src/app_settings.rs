use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::app_state::AppState;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SortCriteria {
    pub key: String,
    pub order: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FilterCriteria {
    pub rating: i8,
    pub raw_status: String,
    #[serde(default)]
    pub edited_status: Option<String>,
    #[serde(default)]
    pub flag_status: Option<String>,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub rating_operator: Option<String>,
}

impl Default for FilterCriteria {
    fn default() -> Self {
        Self {
            rating: 0,
            raw_status: "all".to_string(),
            edited_status: Some("all".to_string()),
            flag_status: None,
            colors: Vec::new(),
            rating_operator: None,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderTreeSort {
    pub key: String,
    pub order: String,
}

impl Default for FolderTreeSort {
    fn default() -> Self {
        Self {
            key: "name".to_string(),
            order: "asc".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LastFolderState {
    #[serde(default)]
    pub current_folder_path: Option<String>,
    #[serde(default)]
    pub expanded_folders: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MyLens {
    pub maker: String,
    pub model: String,
    /// Argentum: new photos from this lens open corrected (argentum/newPhotoDefaults.ts).
    #[serde(default, rename = "correctNew", skip_serializing_if = "Option::is_none")]
    pub correct_new: Option<bool>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CustomAspectRatio {
    pub width: f64,
    pub height: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PasteMode {
    Merge,
    Replace,
}

pub fn all_available_adjustments() -> HashSet<String> {
    [
        "exposure",
        "brightness",
        "contrast",
        "curves",
        "pointCurves",
        "parametricCurve",
        "curveMode",
        "highlights",
        "shadows",
        "whites",
        "blacks",
        "toneMapper",
        "temperature",
        "tint",
        "whiteBalance",
        "saturation",
        "vibrance",
        // Argentum: Muted colours and Vivid colours (src/argentum/saturationCurve.ts).
        "mutedSaturation",
        "vividSaturation",
        "hsl",
        "hue",
        "colorGrading",
        "colorCalibration",
        "clarity",
        "structure",
        "dehaze",
        "sharpness",
        "sharpnessThreshold",
        "centré",
        "centréX",
        "centréY",
        "lumaNoiseReduction",
        "colorNoiseReduction",
        "chromaticAberrationRedCyan",
        "chromaticAberrationBlueYellow",
        "vignetteAmount",
        "vignetteFeather",
        "vignetteMidpoint",
        "vignetteRoundness",
        "vignetteCenterX",
        "vignetteCenterY",
        "grainAmount",
        "grainRoughness",
        "grainSize",
        "lutIntensity",
        "lutName",
        "lutPath",
        "lutSize",
        "lutData",
        "lutIsSceneReferred",
        "glowAmount",
        "halationAmount",
        "flareAmount",
        "crop",
        "aspectRatio",
        "rotation",
        "flipHorizontal",
        "flipVertical",
        "orientationSteps",
        "transformDistortion",
        "transformVertical",
        "transformHorizontal",
        "transformRotate",
        "transformAspect",
        "transformScale",
        "transformXOffset",
        "transformYOffset",
        "masks",
        "lensCorrectionMode",
        "lensMaker",
        "lensModel",
        "lensDistortionAmount",
        "lensVignetteAmount",
        "lensTcaAmount",
        "lensDistortionEnabled",
        "lensTcaEnabled",
        "lensVignetteEnabled",
        "guidedPerspective",
        "cameraProfile", // Argentum: our keys that Copy settings carries, mods/copy_keys.rs
        "rawToneRendering",
        "agSharpen",
        "whiteBalanceAuto", "agBlackWhite", "agLutDeclaredInput", "agProviderLook",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

pub fn default_included_adjustments() -> HashSet<String> {
    let mut defaults = all_available_adjustments();

    let off_by_default = [
        "crop",
        "aspectRatio",
        "rotation",
        "flipHorizontal",
        "flipVertical",
        "orientationSteps",
        "transformDistortion",
        "transformVertical",
        "transformHorizontal",
        "transformRotate",
        "transformAspect",
        "transformScale",
        "transformXOffset",
        "transformYOffset",
        "masks",
        "lensCorrectionMode",
        "lensMaker",
        "lensModel",
        "lensDistortionAmount",
        "lensVignetteAmount",
        "lensTcaAmount",
        "lensDistortionEnabled",
        "lensTcaEnabled",
        "lensVignetteEnabled",
        "guidedPerspective",
    ];

    for item in off_by_default.iter() {
        defaults.remove(*item);
    }

    defaults
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CopyPasteSettings {
    pub mode: PasteMode,
    #[serde(default = "default_included_adjustments")]
    pub included_adjustments: HashSet<String>,
    #[serde(default)]
    pub known_adjustments: HashSet<String>,
    #[serde(default)]
    pub auto_sync: bool,
}

impl Default for CopyPasteSettings {
    fn default() -> Self {
        Self {
            mode: PasteMode::Merge,
            included_adjustments: default_included_adjustments(),
            known_adjustments: all_available_adjustments(),
            auto_sync: false,
        }
    }
}

/// What the export panel fills in and the settings file stores: the TypeScript
/// `ExportPreset` is generated from this (`mods/ag_contract.rs`).
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExportPreset {
    pub id: String,
    pub name: String,
    pub file_format: String,
    pub jpeg_quality: u8,
    /// Missing in a preset saved before this existed: the panel reads that as 300.
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub dpi: Option<u16>,
    pub enable_resize: bool,
    pub resize_mode: String,
    pub resize_value: u32,
    pub dont_enlarge: bool,
    pub keep_metadata: bool,
    pub strip_gps: bool,
    pub filename_template: String,
    pub enable_watermark: bool,
    #[cfg_attr(test, ts(optional = nullable))]
    pub watermark_path: Option<String>,
    #[cfg_attr(test, ts(optional = nullable))]
    pub watermark_anchor: Option<String>,
    pub watermark_scale: u32,
    pub watermark_spacing: u32,
    pub watermark_opacity: u32,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub export_masks: Option<bool>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub preserve_folders: Option<bool>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub enable_pad: Option<bool>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub pad_ratio_width: Option<f32>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub pad_ratio_height: Option<f32>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub pad_color: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub enable_border: Option<bool>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub border_basis: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub border_horizontal_percent: Option<f32>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub border_vertical_percent: Option<f32>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub border_color: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub last_export_path: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub destination_type: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub subfolder: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub tiff_bit_depth: Option<u8>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub preserve_timestamps: Option<bool>,
    /// Sharpening after the resize (mods/rm_output_sharpening.rs). Missing in
    /// a preset saved before it existed, which reads as off.
    #[serde(default)]
    #[cfg_attr(test, ts(type = "Partial<OutputSharpening> | null", optional))]
    pub output_sharpening: Option<crate::mods::rm_output_sharpening::OutputSharpening>,
    /// The numbers of the Resize to Fit sizes beyond a single edge (export_processing.rs
    /// `FitValues`). Missing in a preset saved before, which reads as none.
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable))]
    pub resize_fit: Option<crate::export_processing::FitValues>,
}

pub fn default_export_presets() -> Vec<ExportPreset> {
    vec![
        ExportPreset {
            id: "default-hq".to_string(),
            name: "High Quality".to_string(),
            file_format: "jpeg".to_string(),
            jpeg_quality: 95,
            dpi: None,
            enable_resize: false,
            resize_mode: "longEdge".to_string(),
            resize_value: 2048,
            dont_enlarge: true,
            keep_metadata: true,
            strip_gps: false,
            filename_template: "{original_filename}".to_string(),
            enable_watermark: false,
            watermark_path: None,
            watermark_anchor: Some("bottomRight".to_string()),
            watermark_scale: 10,
            watermark_spacing: 5,
            watermark_opacity: 75,
            export_masks: Some(false),
            preserve_folders: Some(false),
            enable_pad: Some(false),
            pad_ratio_width: Some(1.0),
            pad_ratio_height: Some(1.0),
            pad_color: Some("#ffffff".to_string()),
            enable_border: Some(false),
            border_basis: Some("longEdge".to_string()),
            border_horizontal_percent: Some(2.0),
            border_vertical_percent: Some(2.0),
            border_color: Some("#ffffff".to_string()),
            last_export_path: None,
            destination_type: Some("customFolder".to_string()),
            subfolder: Some("".to_string()),
            tiff_bit_depth: Some(16),
            preserve_timestamps: Some(false),
            output_sharpening: None,
            resize_fit: None,
        },
        ExportPreset {
            id: "default-fast".to_string(),
            name: "Fast (Web)".to_string(),
            file_format: "jpeg".to_string(),
            jpeg_quality: 80,
            dpi: None,
            enable_resize: true,
            resize_mode: "width".to_string(),
            resize_value: 2048,
            dont_enlarge: true,
            keep_metadata: false,
            strip_gps: true,
            filename_template: "{original_filename}_web".to_string(),
            enable_watermark: false,
            watermark_path: None,
            watermark_anchor: Some("bottomRight".to_string()),
            watermark_scale: 10,
            watermark_spacing: 5,
            watermark_opacity: 75,
            export_masks: Some(false),
            preserve_folders: Some(false),
            enable_pad: Some(false),
            pad_ratio_width: Some(1.0),
            pad_ratio_height: Some(1.0),
            pad_color: Some("#ffffff".to_string()),
            enable_border: Some(false),
            border_basis: Some("longEdge".to_string()),
            border_horizontal_percent: Some(2.0),
            border_vertical_percent: Some(2.0),
            border_color: Some("#ffffff".to_string()),
            last_export_path: None,
            destination_type: Some("customFolder".to_string()),
            subfolder: Some("".to_string()),
            tiff_bit_depth: Some(16),
            preserve_timestamps: Some(false),
            output_sharpening: None,
            resize_fit: None,
        },
    ]
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AdjustmentLayout {
    pub section_order: Vec<String>,
    pub hidden_sections: Vec<String>,
    pub open_sections: BTreeMap<String, bool>,
    pub tool_order: HashMap<String, Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_tools: Option<Vec<String>>,
    pub collapsed_tools: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceState {
    pub left_panel_width: u32,
    pub right_panel_width: u32,
}

/// Starting width of the left column (the Modern window's design): `DEFAULT_LEFT_PANEL_WIDTH` in
/// src/store/useUIStore.ts, kept equal by a test below (the generated contract carries types,
/// not constants).
pub const DEFAULT_LEFT_PANEL_WIDTH_PX: u32 = 268;
/// Starting width of the right panel, the same way as `DEFAULT_LEFT_PANEL_WIDTH_PX`.
pub const DEFAULT_RIGHT_PANEL_WIDTH_PX: u32 = 330;
/// Long side of the editor preview when the setting holds none.
pub const DEFAULT_EDITOR_PREVIEW_PX: u32 = 1920;

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            left_panel_width: DEFAULT_LEFT_PANEL_WIDTH_PX,
            right_panel_width: DEFAULT_RIGHT_PANEL_WIDTH_PX,
        }
    }
}

/// The widths an earlier release wrote on every fresh install, both columns at 320. A workspace
/// still holding exactly this pair was never touched, so it moves to the designed widths.
/// A pair with either column changed is the user's own and stays. (The interface's old 350
/// default is a separate, per-column rule in src/store/useUIStore.ts, LEGACY_PANEL_WIDTHS_PX.)
const LEGACY_FRESH_WORKSPACE_WIDTHS_PX: (u32, u32) = (320, 320);

/// Moves an untouched workspace to the designed widths, once. Returns true when the settings
/// changed. Once `panel_widths_migrated_v1` is set (after the first load), nothing here runs
/// again, so a 320 / 320 the user sets later is kept.
pub fn migrate_panel_widths(settings: &mut AppSettings) -> bool {
    if settings.panel_widths_migrated_v1.unwrap_or(false) {
        return false;
    }
    let workspace = &mut settings.workspace;
    if (workspace.left_panel_width, workspace.right_panel_width) == LEGACY_FRESH_WORKSPACE_WIDTHS_PX {
        workspace.left_panel_width = DEFAULT_LEFT_PANEL_WIDTH_PX;
        workspace.right_panel_width = DEFAULT_RIGHT_PANEL_WIDTH_PX;
    }
    settings.panel_widths_migrated_v1 = Some(true);
    true
}

/// Fit renders at the screen's own pixels by default (High-DPI Rendering on), as
/// Lightroom and darktable do; an earlier release defaulted it off. Every settings
/// file from then holds `false`, written at first start, so an untouched one cannot
/// be told from one turned off on purpose: each moves on, once. A `true` is the
/// user's own and stays. Once `full_dpi_rendering_migrated_v1` is set, nothing here
/// runs again, so a later choice of off is kept. Returns true when the settings changed.
pub fn migrate_full_dpi_rendering(settings: &mut AppSettings) -> bool {
    if settings.full_dpi_rendering_migrated_v1.unwrap_or(false) {
        return false;
    }
    if settings.use_full_dpi_rendering != Some(true) {
        settings.use_full_dpi_rendering = Some(true);
    }
    settings.full_dpi_rendering_migrated_v1 = Some(true);
    true
}

pub fn default_linear_raw_mode() -> String {
    "auto".to_string()
}

pub fn default_open_tree_sections() -> Vec<String> {
    vec!["current".to_string()]
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub last_root_path: Option<String>,
    #[serde(default)]
    pub root_folders: Vec<String>,
    #[serde(default)]
    pub pinned_folders: Vec<String>,
    pub editor_preview_resolution: Option<u32>,
    #[serde(default)]
    pub small_thumbnail_resolution: Option<u32>,
    #[serde(default)]
    pub medium_thumbnail_resolution: Option<u32>,
    #[serde(default)]
    pub enable_zoom_hifi: Option<bool>,
    #[serde(default)]
    pub use_full_dpi_rendering: Option<bool>,
    #[serde(default)]
    pub full_dpi_rendering_migrated_v1: Option<bool>,
    #[serde(default)]
    pub high_res_zoom_multiplier: Option<f32>,
    #[serde(default)]
    pub enable_live_previews: Option<bool>,
    #[serde(default)]
    pub live_preview_quality: Option<String>,
    pub sort_criteria: Option<SortCriteria>,
    pub filter_criteria: Option<FilterCriteria>,
    pub theme: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
    pub decorations: Option<bool>,
    #[serde(alias = "comfyuiAddress")]
    pub ai_connector_address: Option<String>,
    pub last_folder_state: Option<LastFolderState>,
    pub ui_visibility: Option<Value>,
    pub thumbnail_size: Option<String>,
    pub thumbnail_aspect_ratio: Option<String>,
    pub ai_provider: Option<String>,
    #[serde(default = "default_open_tree_sections")]
    pub open_tree_sections: Vec<String>,
    #[serde(default)]
    pub copy_paste_settings: CopyPasteSettings,
    #[serde(default)]
    pub raw_highlight_compression: Option<f32>,
    #[serde(default)]
    pub processing_backend: Option<String>,
    #[serde(default)]
    pub linux_gpu_optimization: Option<bool>,
    #[serde(default)]
    pub linux_gpu_optimization_migrated_v1: Option<bool>,
    /// Set once the side-panel widths were checked against the designed defaults (see
    /// `migrate_panel_widths`); after that a width the user sets is never moved by the migration.
    #[serde(default)]
    pub panel_widths_migrated_v1: Option<bool>,
    #[serde(default)]
    pub library_view_mode: Option<String>,
    #[serde(default = "default_export_presets")]
    pub export_presets: Vec<ExportPreset>,
    #[serde(default)]
    pub my_lenses: Option<Vec<MyLens>>,
    #[serde(default)]
    pub enable_folder_image_counts: Option<bool>,
    #[serde(default)]
    pub display_edit_icon: Option<bool>,
    #[serde(default = "default_linear_raw_mode")]
    pub linear_raw_mode: String,
    #[serde(default)]
    pub enable_xmp_sync: Option<bool>,
    #[serde(default)]
    pub create_xmp_if_missing: Option<bool>,
    #[serde(default)]
    pub is_waveform_visible: Option<bool>,
    #[serde(default)]
    pub waveform_height: Option<u32>,
    #[serde(default)]
    pub active_waveform_channel: Option<String>,
    #[serde(default)]
    pub use_wgpu_renderer: Option<bool>,
    #[serde(default)]
    pub editor_neutral_grey_bg: Option<bool>,
    #[serde(default)]
    pub canvas_input_mode: Option<String>,
    #[serde(default)]
    pub white_balance_mode: Option<String>,
    #[serde(default)]
    pub zoom_speed_multiplier: Option<f32>,
    #[serde(default)]
    pub zoom_photo_to_pixel_click: Option<bool>,
    #[serde(default)]
    pub keybinds: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub thumbnail_worker_threads: Option<u32>,
    #[serde(default)]
    /// Megabytes the decoded-photo cache may hold (mods/photo_cache_budget.rs).
    /// Replaces the stored count `imageCacheSize`.
    pub decoded_photo_cache_mb: Option<u32>,
    #[serde(default)]
    pub tonemapper_override_enabled: Option<bool>,
    #[serde(default)]
    pub default_raw_tonemapper: Option<String>,
    #[serde(default)]
    pub default_non_raw_tonemapper: Option<String>,
    #[serde(default)]
    pub enable_focus_mode: Option<bool>,
    #[serde(default)]
    pub enable_tool_focus_mode: Option<bool>,
    #[serde(default)]
    pub folder_icons: Option<HashMap<String, String>>,
    #[serde(default)]
    pub raw_preprocessing_color_nr: Option<f32>,
    #[serde(default)]
    pub raw_preprocessing_sharpening: Option<f32>,
    #[serde(default)]
    pub apply_preprocessing_to_non_raws: Option<bool>,
    #[serde(default)]
    pub use_apple_raw9: Option<bool>,
    #[serde(default)]
    pub exif_overlay: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub folder_tree_sort: Option<FolderTreeSort>,
    #[serde(default)]
    pub grouping: Option<String>,
    #[serde(default, skip_serializing)] // legacy
    #[allow(dead_code)]
    pub group_associated_files: Option<bool>,
    #[serde(default, skip_serializing)] // legacy
    #[allow(dead_code)]
    pub group_preferred_type: Option<String>,
    #[serde(default)]
    pub always_decode_raw_thumbnails: Option<bool>,
    #[serde(default)]
    pub custom_aspect_ratios: Vec<CustomAspectRatio>,
    #[serde(default)]
    pub adjustment_layout: AdjustmentLayout,
    #[serde(default)]
    pub workspace: WorkspaceState,
    /// Top-level keys this release does not know: a newer release wrote them,
    /// the interface carries them untouched, and a save writes them back as
    /// they were (after the keys above).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            last_root_path: None,
            root_folders: Vec::new(),
            pinned_folders: Vec::new(),
            small_thumbnail_resolution: Some(480),
            medium_thumbnail_resolution: Some(1280),
            editor_preview_resolution: Some(DEFAULT_EDITOR_PREVIEW_PX),
            enable_zoom_hifi: Some(true),
            use_full_dpi_rendering: Some(true),
            full_dpi_rendering_migrated_v1: Some(true),
            enable_live_previews: Some(true),
            live_preview_quality: Some("high".to_string()),
            sort_criteria: None,
            filter_criteria: None,
            theme: Some("dark".to_string()),
            font_family: None,
            decorations: Some(false),
            ai_connector_address: None,
            last_folder_state: None,
            ui_visibility: None,
            thumbnail_size: Some("medium".to_string()),
            thumbnail_aspect_ratio: Some("contain".to_string()),
            ai_provider: Some("cpu".to_string()),
            open_tree_sections: default_open_tree_sections(),
            copy_paste_settings: CopyPasteSettings::default(),
            raw_highlight_compression: Some(2.5),
            processing_backend: Some("auto".to_string()),
            linux_gpu_optimization: Some(false),
            linux_gpu_optimization_migrated_v1: Some(true),
            panel_widths_migrated_v1: Some(true),
            library_view_mode: Some("flat".to_string()),
            export_presets: default_export_presets(),
            my_lenses: Some(Vec::new()),
            high_res_zoom_multiplier: Some(1.0),
            enable_folder_image_counts: Some(false),
            display_edit_icon: Some(true),
            linear_raw_mode: default_linear_raw_mode(),
            enable_xmp_sync: Some(true),
            create_xmp_if_missing: Some(false),
            is_waveform_visible: Some(false),
            waveform_height: Some(220),
            active_waveform_channel: Some("luma".to_string()),
            #[cfg(target_os = "linux")]
            use_wgpu_renderer: Some(false),
            #[cfg(not(target_os = "linux"))]
            use_wgpu_renderer: Some(true),
            editor_neutral_grey_bg: Some(false),
            canvas_input_mode: Some("mouse".to_string()),
            white_balance_mode: None,
            zoom_speed_multiplier: Some(1.0),
            zoom_photo_to_pixel_click: Some(false),
            keybinds: HashMap::new(),
            thumbnail_worker_threads: Some(4),
            decoded_photo_cache_mb: None,
            tonemapper_override_enabled: Some(false),
            default_raw_tonemapper: Some("agx".to_string()),
            default_non_raw_tonemapper: Some("basic".to_string()),
            enable_focus_mode: Some(false),
            enable_tool_focus_mode: Some(false),
            folder_icons: Some(HashMap::new()),
            raw_preprocessing_color_nr: Some(0.5),
            raw_preprocessing_sharpening: Some(0.35),
            apply_preprocessing_to_non_raws: Some(false),
            use_apple_raw9: Some(false),
            exif_overlay: Some("off".to_string()),
            language: Some("en".to_string()),
            folder_tree_sort: Some(FolderTreeSort::default()),
            grouping: Some("off".to_string()),
            group_associated_files: Some(false),
            group_preferred_type: Some("raw".to_string()),
            always_decode_raw_thumbnails: Some(false),
            custom_aspect_ratios: Vec::new(),
            adjustment_layout: AdjustmentLayout::default(),
            workspace: WorkspaceState::default(),
            extra: serde_json::Map::new(),
        }
    }
}

pub fn get_settings_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let settings_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?;

    if !settings_dir.exists() {
        fs::create_dir_all(&settings_dir).map_err(|e| e.to_string())?;
    }

    Ok(settings_dir.join("settings.json"))
}

#[tauri::command]
pub fn is_tethering_supported() -> bool {
    cfg!(feature = "tethering")
}

/// A stored "cloud" provider goes back to the built-in one. Returns whether it changed.
fn retire_cloud_provider(settings: &mut AppSettings) -> bool {
    if settings.ai_provider.as_deref() == Some("cloud") {
        settings.ai_provider = Some("cpu".to_string());
        return true;
    }
    false
}

#[tauri::command]
pub fn load_settings(app_handle: AppHandle) -> Result<AppSettings, String> {
    let path = get_settings_path(&app_handle)?;

    let mut settings: AppSettings = if path.exists() {
        let content = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        crate::mods::salvage::read_or_keep(&path, &content, serde_json::Map::new)
    } else {
        AppSettings::default()
    };

    // The stored count of photos becomes a size, once, before its key is retired.
    let mut settings_modified = crate::mods::photo_cache_budget::fill(
        &mut settings.decoded_photo_cache_mb,
        &settings.extra,
        crate::mods::photo_cache_budget::installed_memory_bytes(),
    );

    // A key this release retired is not kept for a newer one (mods/retired_keys.rs).
    settings_modified |= crate::mods::retired_keys::strip(
        &mut settings.extra,
        crate::mods::retired_keys::SETTINGS,
    );

    let all_current_keys = all_available_adjustments();
    let default_included = default_included_adjustments();

    if settings.root_folders.is_empty()
        && let Some(last) = &settings.last_root_path
    {
        settings.root_folders.push(last.clone());
        settings_modified = true;
    }

    // Argentum: there is no Cloud provider (src/argentum/noCloud.ts). Its tile
    // showed in Settings by mistake, so a "cloud" saved then goes back to the
    // built-in AI rather than routing edits to a service that never answers.
    if retire_cloud_provider(&mut settings) {
        settings_modified = true;
    }

    if crate::mods::retired_keys::forget_albums(&mut settings) {
        settings_modified = true;
    }

    if migrate_panel_widths(&mut settings) {
        settings_modified = true;
    }

    if migrate_full_dpi_rendering(&mut settings) {
        settings_modified = true;
    }

    #[cfg(target_os = "linux")]
    if !settings.linux_gpu_optimization_migrated_v1.unwrap_or(false) {
        if settings.linux_gpu_optimization == Some(true) {
            settings.linux_gpu_optimization = Some(false);
        }
        settings.linux_gpu_optimization_migrated_v1 = Some(true);
        settings_modified = true;
    }

    let is_first_migration = settings.copy_paste_settings.known_adjustments.is_empty();

    if is_first_migration {
        settings.copy_paste_settings.included_adjustments = default_included;
        settings.copy_paste_settings.known_adjustments = all_current_keys.clone();
        settings_modified = true;
    } else {
        let new_features: Vec<String> = all_current_keys
            .difference(&settings.copy_paste_settings.known_adjustments)
            .cloned()
            .collect();

        if !new_features.is_empty() {
            for feature in new_features {
                if default_included.contains(&feature) {
                    settings
                        .copy_paste_settings
                        .included_adjustments
                        .insert(feature.clone());
                }
                settings
                    .copy_paste_settings
                    .known_adjustments
                    .insert(feature);
            }
            settings_modified = true;
        }
    }

    if settings_modified
        && let Ok(json_string) = serde_json::to_string_pretty(&settings)
        && let Err(e) = crate::mods::atomic_write::write_atomic(&path, json_string)
    {
        log::warn!("Could not save the migrated settings: {}", e);
    }

    Ok(settings)
}

#[tauri::command]
pub fn save_settings(settings: AppSettings, app_handle: AppHandle) -> Result<(), String> {
    let path = get_settings_path(&app_handle)?;
    let json_string = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    crate::mods::atomic_write::write_atomic(&path, json_string).map_err(|e| e.to_string())?;

    let state = app_handle.state::<AppState>();
    state
        .decoded_image_cache
        .lock()
        .unwrap()
        .set_budget_bytes(crate::mods::photo_cache_budget::budget_bytes(
            settings.decoded_photo_cache_mb,
        ));
    Ok(())
}

#[cfg(test)]
mod cloud_provider_tests {
    use super::*;

    #[test]
    fn stored_cloud_provider_resolves_to_the_built_in_one() {
        let mut s = AppSettings {
            ai_provider: Some("cloud".to_string()),
            ..Default::default()
        };
        assert!(retire_cloud_provider(&mut s));
        assert_eq!(s.ai_provider.as_deref(), Some("cpu"));
    }

    #[test]
    fn other_providers_are_left_alone() {
        for p in ["cpu", "ai-connector"] {
            let mut s = AppSettings {
                ai_provider: Some(p.to_string()),
                ..Default::default()
            };
            assert!(!retire_cloud_provider(&mut s));
            assert_eq!(s.ai_provider.as_deref(), Some(p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fit at screen pixels: on in a new file, on once in an earlier one, and a later
    /// off kept.
    #[test]
    fn full_dpi_rendering_is_on_by_default_and_a_later_off_stays() {
        assert_eq!(AppSettings::default().use_full_dpi_rendering, Some(true));
        assert!(!migrate_full_dpi_rendering(&mut AppSettings::default()));
        for earlier in [Some(false), None, Some(true)] {
            let mut settings = AppSettings {
                use_full_dpi_rendering: earlier,
                full_dpi_rendering_migrated_v1: None,
                ..AppSettings::default()
            };
            assert!(migrate_full_dpi_rendering(&mut settings));
            assert_eq!(settings.use_full_dpi_rendering, Some(true));
            settings.use_full_dpi_rendering = Some(false);
            assert!(!migrate_full_dpi_rendering(&mut settings));
            assert_eq!(settings.use_full_dpi_rendering, Some(false));
        }
    }

    #[test]
    fn the_editor_preview_is_1920_px_by_default() {
        assert_eq!(AppSettings::default().editor_preview_resolution, Some(1920));
    }

    /// A settings file with one export preset, as the panel writes it, with `extra` keys inside it.
    fn settings_text_with_preset(extra: &str) -> String {
        format!(
            r#"{{ "exportPresets": [{{
                "id": "p1", "name": "Print", "fileFormat": "tiff", "jpegQuality": 90,
                "enableResize": false, "resizeMode": "longEdge", "resizeValue": 2048,
                "dontEnlarge": true, "keepMetadata": true, "stripGps": false,
                "filenameTemplate": "{{original_filename}}", "enableWatermark": false,
                "watermarkPath": null, "watermarkAnchor": "bottomRight",
                "watermarkScale": 10, "watermarkSpacing": 5, "watermarkOpacity": 75
                {extra} }}] }}"#
        )
    }

    /// As `load_settings` reads the file and `save_settings` writes it.
    fn through_the_settings_file(text: &str) -> AppSettings {
        let loaded: AppSettings = serde_json::from_str(text).unwrap();
        let written = serde_json::to_string_pretty(&loaded).unwrap();
        serde_json::from_str(&written).unwrap()
    }

    #[test]
    fn an_export_preset_keeps_its_dpi_through_save_and_load() {
        for dpi in [72, 300, 600, 65535] {
            let text = settings_text_with_preset(&format!(r#", "dpi": {dpi}"#));
            let settings = through_the_settings_file(&text);
            assert_eq!(settings.export_presets[0].dpi, Some(dpi));
        }
    }

    #[test]
    fn an_export_preset_keeps_each_tiff_bit_depth_through_save_and_load() {
        for depth in [8, 16] {
            let text = settings_text_with_preset(&format!(r#", "tiffBitDepth": {depth}"#));
            let settings = through_the_settings_file(&text);
            assert_eq!(settings.export_presets[0].tiff_bit_depth, Some(depth));
        }
    }

    #[test]
    fn an_export_preset_saved_before_dpi_existed_loads_without_one() {
        // The panel reads a missing dpi as DEFAULT_EXPORT_DPI (300), so None keeps it.
        let settings = through_the_settings_file(&settings_text_with_preset(""));
        let preset = &settings.export_presets[0];
        assert_eq!(preset.dpi, None);
        assert_eq!(preset.tiff_bit_depth, None);
        assert_eq!(preset.preserve_timestamps, None);
    }

    #[test]
    fn an_export_preset_keeps_its_output_sharpening_through_save_and_load() {
        let text = settings_text_with_preset(
            r#", "outputSharpening": { "enabled": true, "media": "MattePaper", "amount": "High" }"#,
        );
        let settings = through_the_settings_file(&text);
        let kept = settings.export_presets[0].output_sharpening.expect("kept");
        assert!(kept.enabled);
        assert_eq!(kept.media, crate::mods::rm_output_sharpening::SharpenMedia::MattePaper);
        assert_eq!(kept.amount, crate::mods::rm_output_sharpening::SharpenAmount::High);
    }

    #[test]
    fn an_export_preset_saved_before_output_sharpening_existed_reads_as_off() {
        let settings = through_the_settings_file(&settings_text_with_preset(""));
        assert!(settings.export_presets[0].output_sharpening.is_none());
        // And what the panel then sends for the export is the default: off.
        let none = settings.export_presets[0].output_sharpening.unwrap_or_default();
        assert!(!none.enabled);
    }

    #[test]
    fn an_export_preset_keeps_its_resize_fit_numbers_and_an_old_one_has_none() {
        let text = settings_text_with_preset(
            r#", "resizeFit": { "widthMm": 150.0, "heightMm": 100.0 }"#,
        );
        let settings = through_the_settings_file(&text);
        let fit = settings.export_presets[0].resize_fit.clone().expect("kept");
        assert_eq!((fit.width_mm, fit.height_mm), (Some(150.0), Some(100.0)));
        let old = through_the_settings_file(&settings_text_with_preset(""));
        assert!(old.export_presets[0].resize_fit.is_none());
        // And the mode and value a preset always had still read as they did.
        assert_eq!(old.export_presets[0].resize_mode, "longEdge");
        assert_eq!(old.export_presets[0].resize_value, 2048);
    }

    /// The number after `export const <name> =` in src/store/useUIStore.ts.
    fn interface_constant(name: &str) -> u32 {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/store/useUIStore.ts");
        let source = std::fs::read_to_string(path).unwrap();
        let prefix = format!("export const {name} =");
        let line = source.lines().find(|l| l.starts_with(&prefix)).unwrap();
        line.split('=')
            .nth(1)
            .unwrap()
            .trim()
            .trim_end_matches(';')
            .trim()
            .parse()
            .unwrap()
    }

    #[test]
    fn default_panel_widths_equal_the_ones_in_the_interface() {
        let workspace = WorkspaceState::default();
        assert_eq!(interface_constant("DEFAULT_LEFT_PANEL_WIDTH_PX"), workspace.left_panel_width);
        assert_eq!(interface_constant("DEFAULT_RIGHT_PANEL_WIDTH_PX"), workspace.right_panel_width);
        assert_eq!(workspace.left_panel_width, DEFAULT_LEFT_PANEL_WIDTH_PX);
        assert_eq!(workspace.right_panel_width, DEFAULT_RIGHT_PANEL_WIDTH_PX);
    }

    fn settings_with_widths(left: u32, right: u32, migrated: Option<bool>) -> AppSettings {
        AppSettings {
            workspace: WorkspaceState {
                left_panel_width: left,
                right_panel_width: right,
            },
            panel_widths_migrated_v1: migrated,
            ..Default::default()
        }
    }

    #[test]
    fn a_fresh_default_is_the_designed_pair() {
        let settings = AppSettings::default();
        assert_eq!(settings.workspace.left_panel_width, 268);
        assert_eq!(settings.workspace.right_panel_width, 330);
        assert_eq!(settings.panel_widths_migrated_v1, Some(true));
    }

    #[test]
    fn an_untouched_320_pair_moves_to_the_designed_widths_once() {
        let mut settings = settings_with_widths(320, 320, None);
        assert!(migrate_panel_widths(&mut settings));
        assert_eq!(settings.workspace.left_panel_width, 268);
        assert_eq!(settings.workspace.right_panel_width, 330);
        assert_eq!(settings.panel_widths_migrated_v1, Some(true));
    }

    #[test]
    fn a_320_pair_the_user_set_after_the_migration_stays() {
        let mut settings = settings_with_widths(320, 320, None);
        migrate_panel_widths(&mut settings);
        settings.workspace.left_panel_width = 320;
        settings.workspace.right_panel_width = 320;
        assert!(!migrate_panel_widths(&mut settings));
        assert_eq!(settings.workspace.left_panel_width, 320);
        assert_eq!(settings.workspace.right_panel_width, 320);
    }

    /// The settings file 26.44.1 wrote: it predates the flag, so the migration must run on it.
    fn shipped_26_44_1_settings() -> AppSettings {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/compat/26.44.1/settings.json");
        let text = std::fs::read_to_string(path).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn a_shipped_settings_file_without_the_flag_migrates_once() {
        let mut settings = shipped_26_44_1_settings();
        assert_eq!(settings.panel_widths_migrated_v1, None);
        // The shipped file's own widths are the user's: they stay.
        let (left, right) = (settings.workspace.left_panel_width, settings.workspace.right_panel_width);
        assert!(migrate_panel_widths(&mut settings));
        assert_eq!(settings.panel_widths_migrated_v1, Some(true));
        assert_eq!((settings.workspace.left_panel_width, settings.workspace.right_panel_width), (left, right));
        assert!(!migrate_panel_widths(&mut settings));
    }

    #[test]
    fn a_shipped_settings_file_at_the_old_default_moves_to_the_designed_widths() {
        let mut settings = shipped_26_44_1_settings();
        settings.workspace = WorkspaceState {
            left_panel_width: 320,
            right_panel_width: 320,
        };
        assert!(migrate_panel_widths(&mut settings));
        assert_eq!(settings.workspace.left_panel_width, 268);
        assert_eq!(settings.workspace.right_panel_width, 330);
    }

    #[test]
    fn a_pair_with_one_column_changed_stays() {
        let mut settings = settings_with_widths(320, 400, None);
        assert!(migrate_panel_widths(&mut settings));
        assert_eq!(settings.workspace.left_panel_width, 320);
        assert_eq!(settings.workspace.right_panel_width, 400);
        assert_eq!(settings.panel_widths_migrated_v1, Some(true));
    }

    #[test]
    fn the_legacy_350_is_left_to_the_interface() {
        let mut settings = settings_with_widths(350, 350, None);
        assert!(migrate_panel_widths(&mut settings));
        assert_eq!(settings.workspace.left_panel_width, 350);
        assert_eq!(settings.workspace.right_panel_width, 350);
    }
}
