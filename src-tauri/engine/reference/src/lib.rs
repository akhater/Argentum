//! Today's app code, compiled outside the app.
//!
//! The engine's tools are copies of modules the app still runs. The parity
//! tests have to compare each copy with the original on the same input, and
//! building the app to do that would defeat the point of a crate that tests
//! on its own. So the original files are compiled here as they are, byte for
//! byte, straight out of `src-tauri/src/` - nothing is copied into this crate.
//!
//! The few things those files reach for in the rest of the app are stood in
//! for below, by name only: a GPU context with a device and a queue, settings
//! and file functions the tests never call, sRGB's primaries, and the
//! multi-exposure exception, which the engine leaves out too. When one of
//! those files changes what it imports, this crate stops compiling, which is
//! the right moment to look at whether the engine's copy has fallen behind.
//!
//! The app's shader functions are not here: the parity tests compile
//! `src-tauri/src/shaders/` themselves and run them on the GPU
//! (`tests/common/app_shader.rs`).
//!
//! Test-only. Nothing in the engine depends on it.

// Someone else's files, compiled for their behaviour and not linted here.
#![allow(warnings)]

#[path = "../../../src/mods/ag_settings.rs"]
pub mod ag_settings;
#[path = "../../../src/as_shot.rs"]
pub mod as_shot;
#[path = "../../../src/baseline_exposure.rs"]
pub mod baseline_exposure;
#[path = "../../../src/mods/highlights.rs"]
pub mod highlights;
#[path = "../../../src/raw_processing.rs"]
pub mod raw_processing;
#[path = "../../../src/mods/sharpen.rs"]
pub mod sharpen;
#[path = "../../../src/mods/sharpen_gpu.rs"]
pub mod sharpen_gpu;
#[path = "../../../src/white_balance.rs"]
pub mod white_balance;

/// `crate::mods`, for the files that live there and name each other by it.
///
/// The path names the app's `mods/` folder for the files declared inside.
/// Paths on those files themselves would start from `reference/src/mods/`,
/// which does not exist: Windows lets a `..` step out of a missing folder,
/// Linux does not.
#[path = "../../../src/mods"]
pub mod mods {
    pub mod dcp;
    pub mod dng_standard;
    pub mod gamut_hue;
    pub mod highlight_protection;
    pub mod highlight_pull;
    pub mod profiles;
    pub mod raw_tone;
    pub mod rt_profiles;
    pub mod salvage;
    pub mod stamped_cache;

    /// `mods::atomic_write`: how the preferences file is saved, which the
    /// parity tests never do.
    pub mod atomic_write {
        pub fn write_atomic(
            path: &std::path::Path,
            contents: impl AsRef<[u8]>,
        ) -> std::io::Result<()> {
            std::fs::write(path, contents)
        }
    }

    /// `mods::highlight_rule`: which decode rule a photo's edit takes. The
    /// tests hand no path, and the decode hook below rewrites nothing. The
    /// rule is the pull's, not the latest: the engine's `develop` copies the
    /// app's without the decode rules, so it clips each channel at black.
    pub mod highlight_rule {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Rule {
            Rebuild,
            Pull,
            PullShadows,
        }

        impl Rule {
            pub fn keeps_shadow_colour(self) -> bool {
                self == Rule::PullShadows
            }

            pub fn demosaics_rapidraw(self) -> bool {
                false
            }

            pub fn fixes_dark_green(self) -> bool {
                false
            }

            /// The engine's develop clips each channel after the camera
            /// matrix, so the reference does too.
            pub fn keeps_gamut_hue(self) -> bool {
                false
            }

            /// The table's rows, as the engine's `ag_dng_standard` reads them.
            pub fn takes_new_baselines(self) -> bool {
                true
            }
        }

        pub fn rule_for(_photo: Option<&str>) -> Rule {
            Rule::Pull
        }
    }

    /// `mods::rr_demosaic`: RapidRAW's demosaic, which the stand-in rule
    /// above never asks for: the engine's own develop (`develop.rs`) still
    /// demosaics with rawler's, so the parity tests compare like with like.
    pub mod rr_demosaic {
        pub fn demosaic_in_place(
            _raw: &mut rawler::rawimage::RawImage,
            _white: f32,
            _keep_colour_below_black: bool,
            _dark_green_fixed: bool,
        ) -> bool {
            false
        }
    }

    /// `mods::auto_matched`: Auto-Matched's fit against the camera's JPEG,
    /// which `raw_tone` asks for and the parity tests never reach.
    pub mod auto_matched {
        pub fn curve(
            _raw: &image::DynamicImage,
            _bytes: &[u8],
            _path: &str,
        ) -> Result<Vec<super::raw_tone::ToneCurvePoint>, String> {
            Err("the reference build matches no JPEG".into())
        }
    }

    /// `mods::camera_look`: Camera Look's fit, which `raw_tone` asks for and
    /// the parity tests never reach.
    pub mod camera_look {
        pub const MODE: &str = "cameraLook";

        #[derive(Debug, Clone, Copy, Default, PartialEq)]
        pub struct Params {
            pub look: u32,
        }

        impl Params {
            pub fn of(look: u32) -> Self {
                Self { look }
            }
        }

        pub enum Rendering {
            Look(u32),
            Fallback(Vec<super::raw_tone::ToneCurvePoint>),
            Standard,
        }

        pub fn rendering_for(_photo: Option<&str>) -> Rendering {
            Rendering::Standard
        }
    }

    /// `mods::fuji_ish`: the Fuji-ish film looks, which `raw_tone` asks for
    /// and the parity tests never reach.
    pub mod fuji_ish {
        pub struct FilmLook;

        pub fn is_fuji_look(rendering: &str) -> bool {
            rendering.starts_with("fujiLook:")
        }

        pub fn chosen(_js: &serde_json::Value) -> Option<&'static FilmLook> {
            None
        }

        pub fn curve_for_photo(_photo: Option<&str>) -> Vec<super::raw_tone::ToneCurvePoint> {
            Vec::new()
        }

        pub fn number_of(_look: &FilmLook) -> u32 {
            0
        }
    }

    /// `mods::decode`: the decode hook and the profile's daylight matrix,
    /// neither of which the tests reach.
    pub mod decode {
        use rawler::rawimage::RawImage;

        pub type Matrices = (u16, [f32; 9], Option<[f32; 9]>);

        pub fn daylight_matrix(_profile: &super::dcp::Profile) -> Option<Matrices> {
            None
        }

        /// What the decode did: here, nothing, so the pull is not in charge.
        #[derive(Default)]
        pub struct Report {
            pub ceilings: Option<[f32; 4]>,
            pub pull: bool,
        }

        pub fn on_raw_decoded(
            _raw: &mut RawImage,
            _file_bytes: &[u8],
            _photo_path: Option<&str>,
            _rule: super::highlight_rule::Rule,
        ) -> Report {
            Report::default()
        }
    }

    /// `mods::dng_colour` and `mods::profile_correction`: what the decode
    /// remembers for the camera colour the DNG way, a correction after the decode
    /// that the parity tests do not reach.
    pub mod dng_colour {
        use rawler::rawimage::RawImage;

        pub struct Inputs;

        pub fn inputs_of(_raw: &RawImage, _calibrated: bool) -> Option<Inputs> {
            None
        }
    }

    pub mod profile_correction {
        pub fn remember_colour(_path: Option<&str>, _colour: Option<super::dng_colour::Inputs>) {}
    }

    /// `mods::raw_decoder`: rawler, the app's default decoder, which the
    /// parity tests measure against.
    pub mod raw_decoder {
        use rawler::decoders::{Decoder, RawDecodeParams};
        use rawler::rawimage::RawImage;
        use rawler::rawsource::RawSource;

        pub fn raw_image(
            source: &RawSource,
            decoder: &dyn Decoder,
            _file_bytes: &[u8],
            _photo_path: Option<&str>,
        ) -> rawler::Result<RawImage> {
            decoder.raw_image(source, &RawDecodeParams::default(), false)
        }
    }
}

/// `crate::image_processing`: the GPU context `sharpen_gpu.rs` reads, and
/// sRGB's primaries and white for `white_balance.rs`, as
/// `src-tauri/src/image_processing.rs` defines them.
pub mod image_processing {
    use std::sync::Arc;

    use glam::{Mat3, Vec2, Vec3};
    use image::DynamicImage;
    use rawler::decoders::Orientation;

    pub struct GpuContext {
        pub device: Arc<wgpu::Device>,
        pub queue: Arc<wgpu::Queue>,
    }

    pub(crate) const WP_D65: Vec2 = Vec2::new(0.3127, 0.3290);
    pub(crate) const PRIMARIES_SRGB: [Vec2; 3] = [
        Vec2::new(0.64, 0.33),
        Vec2::new(0.30, 0.60),
        Vec2::new(0.15, 0.06),
    ];

    fn xy_to_xyz(xy: Vec2) -> Vec3 {
        if xy.y < 1e-6 {
            Vec3::ZERO
        } else {
            Vec3::new(xy.x / xy.y, 1.0, (1.0 - xy.x - xy.y) / xy.y)
        }
    }

    pub(crate) fn primaries_to_xyz_matrix(primaries: &[Vec2; 3], white_point: Vec2) -> Mat3 {
        let r_xyz = xy_to_xyz(primaries[0]);
        let g_xyz = xy_to_xyz(primaries[1]);
        let b_xyz = xy_to_xyz(primaries[2]);
        let primaries_matrix = Mat3::from_cols(r_xyz, g_xyz, b_xyz);
        let white_point_xyz = xy_to_xyz(white_point);
        let s = primaries_matrix.inverse() * white_point_xyz;
        Mat3::from_cols(r_xyz * s.x, g_xyz * s.y, b_xyz * s.z)
    }

    /// Never reached: the tests develop nothing through the app.
    pub fn apply_orientation(image: DynamicImage, _orientation: Orientation) -> DynamicImage {
        image
    }

    /// Never reached: `raw_tone`'s matching against the camera's JPEG.
    pub fn downscale_f32_image(image: &DynamicImage, _nwidth: u32, _nheight: u32) -> DynamicImage {
        image.clone()
    }
}

/// `crate::multi_exposure`: the as-shot white balance's exception for
/// in-camera multiple exposures, left out here as the engine leaves it out.
pub mod multi_exposure {
    pub fn neutralize_wb_if_multiexposure(wb_coeffs: [f32; 4], _file_bytes: &[u8]) -> [f32; 4] {
        wb_coeffs
    }
}

/// `crate::file_management`, as the app's files name it. The tests hand
/// those files bytes and decoded images, never a path.
pub mod file_management {
    use std::path::{Path, PathBuf};

    pub fn parse_virtual_path(virtual_path: &str) -> (PathBuf, PathBuf) {
        (PathBuf::from(virtual_path), PathBuf::new())
    }

    pub fn read_file_mapped(_path: &Path) -> Result<Vec<u8>, String> {
        Err("the reference build reads no files".into())
    }
}

/// `crate::formats`, never reached.
pub mod formats {
    pub fn is_raw_file<P: AsRef<std::path::Path>>(_path: P) -> bool {
        false
    }
}

/// `crate::image_loader`, never reached.
pub mod image_loader {
    pub fn embedded_preview_fallback(_bytes: &[u8]) -> Option<image::DynamicImage> {
        None
    }
}

/// `crate::app_settings`, as `sharpen::retire_presharpening_once` and
/// `raw_tone`'s JPEG matching name it. Both need the running app and are never
/// called here.
pub mod app_settings {
    pub struct AppSettings {
        pub raw_preprocessing_sharpening: Option<f32>,
        pub raw_highlight_compression: Option<f32>,
        pub linear_raw_mode: String,
    }

    pub fn load_settings(_app: tauri::AppHandle) -> Result<AppSettings, String> {
        Err("the app's settings are not part of the reference build".into())
    }

    pub fn save_settings(_settings: AppSettings, _app: tauri::AppHandle) -> Result<(), String> {
        Err("the app's settings are not part of the reference build".into())
    }
}
