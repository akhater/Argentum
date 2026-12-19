//! Output sharpening: a sharpening step on the finished export, after the
//! resize, tuned for a screen or for paper.
//!
//! RAWmakase 0.14.0's, from `crates/rawmakase-model/src/model/output_sharpening.rs`
//! (the presets and the shaping) and `crates/rawmakase-engine/src/develop/quality/detail.rs`
//! `output_sharpen` (the kernel), at a5ed45fd: the numbers and the formula are
//! theirs. It runs on the picture as it will be written, in its output
//! colour space, so what is sharpened is what the screen or the paper gets.
//!
//! WHAT IT DOES
//!
//! The luminance (Rec. 709 weights on the encoded values, the sRGB export's)
//! is blurred with a Gaussian of `sigma` output pixels. The difference `d`
//! between a pixel's luminance and the blur is the detail. A delta is made
//! from it and added equally to red, green and blue, so the colour is not
//! pushed, and the result is held to 0..1:
//!
//! - below `threshold` the detail fades out (`|d| / threshold`), so noise and
//!   smooth gradients are left alone;
//! - `d / (1 + (|d| / halo)^3)` is the shaped detail: small detail passes as
//!   it is, a large step is cut back, so an edge gets a lift of at most
//!   about `0.53 * amount * halo` and no wide halo;
//! - dark side halos are `dark` (0.65) of the light ones.
//!
//! Screen has one radius per strength. Paper media scale the radius with the
//! export's resolution (300 ppi is the reference, 72 to 1200 is the range):
//! a print is looked at from further off and its ink spreads, so it takes a
//! wider, stronger sharpening than a screen at the same pixel count.
//!
//! WHERE IT RUNS
//!
//! `export_processing::apply_export_geometry`, right after the photo is at its
//! final size and before a border, pad or watermark: those are not sharpened.
//! It is an export choice (`ExportSettings::output_sharpening`), off unless
//! asked for: an export that does not ask for it is not touched, not by a
//! byte. It is never saved with an edit.
//!
//! MEMORY
//!
//! One `f32` per pixel (4 bytes) for the horizontally blurred luminance; the
//! luminance itself is read from the pixel when needed, and the pixels are
//! changed in place. A 24 megapixel export needs 96 MB more while it runs.
//!
//! WHAT IS NOT HERE
//!
//! RAWmakase's GPU twin (`export_finish.wgsl`) and its HDR exports. Ours
//! runs on the CPU, on the picture the export already holds.

use image::DynamicImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Custom amount, as RAWmakase's Capture One scale: 0 is off.
pub const CUSTOM_AMOUNT_MAX: f32 = 300.0;
pub const CUSTOM_AMOUNT_DEFAULT: f32 = 60.0;
/// Custom radius, in output pixels.
pub const CUSTOM_RADIUS_MIN: f32 = 0.2;
pub const CUSTOM_RADIUS_MAX: f32 = 3.0;
pub const CUSTOM_RADIUS_DEFAULT: f32 = 0.6;
/// Custom threshold: 0 sharpens all detail.
pub const CUSTOM_THRESHOLD_MAX: f32 = 10.0;
pub const CUSTOM_THRESHOLD_DEFAULT: f32 = 2.0;
/// The widest sigma any medium or resolution resolves to.
pub const MAX_SIGMA: f32 = 3.5;
/// What paper media take when the export names no resolution.
pub const DEFAULT_PPI: u32 = 300;

/// What the export is sharpened for. The interface's type is generated from this.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum SharpenMedia {
    #[default]
    Screen,
    MattePaper,
    GlossyPaper,
    Custom,
}

/// A preset's strength.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum SharpenAmount {
    Low,
    #[default]
    Standard,
    High,
}

/// The export's output sharpening choice. Off by default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct OutputSharpening {
    pub enabled: bool,
    pub media: SharpenMedia,
    pub amount: SharpenAmount,
    /// Custom strength, 0 to 300.
    pub custom_amount: f32,
    /// Custom Gaussian radius in output pixels, 0.2 to 3.
    pub custom_radius: f32,
    /// Custom threshold, 0 to 10.
    pub custom_threshold: f32,
}

impl Default for OutputSharpening {
    fn default() -> Self {
        Self {
            enabled: false,
            media: SharpenMedia::Screen,
            amount: SharpenAmount::Standard,
            custom_amount: CUSTOM_AMOUNT_DEFAULT,
            custom_radius: CUSTOM_RADIUS_DEFAULT,
            custom_threshold: CUSTOM_THRESHOLD_DEFAULT,
        }
    }
}

/// The resolved unsharp mask.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Gaussian sigma, in output pixels.
    pub sigma: f32,
    /// Multiplier on the shaped detail.
    pub amount: f32,
    /// Detail below which the sharpening fades out (0: none).
    pub threshold: f32,
    /// The knee of the halo shaping, in encoded luminance.
    pub halo: f32,
    /// Dark halos relative to light ones.
    pub dark: f32,
}

impl OutputSharpening {
    /// What the headless `export` command's `--sharpen-for` and
    /// `--sharpen-amount` name: `screen`, `matte` or `glossy` (and `off`), and
    /// `low`, `standard` or `high`.
    pub fn from_flags(for_: Option<&str>, amount: Option<&str>) -> Result<Self, String> {
        let mut choice = Self::default();
        match for_.map(str::to_ascii_lowercase).as_deref() {
            None | Some("off") => {}
            Some("screen") => (choice.enabled, choice.media) = (true, SharpenMedia::Screen),
            Some("matte") => (choice.enabled, choice.media) = (true, SharpenMedia::MattePaper),
            Some("glossy") => (choice.enabled, choice.media) = (true, SharpenMedia::GlossyPaper),
            Some(other) => {
                return Err(format!(
                    "Invalid --sharpen-for '{other}'; expected off, screen, matte or glossy."
                ));
            }
        }
        match amount.map(str::to_ascii_lowercase).as_deref() {
            None => {}
            Some("low") => choice.amount = SharpenAmount::Low,
            Some("standard") => choice.amount = SharpenAmount::Standard,
            Some("high") => choice.amount = SharpenAmount::High,
            Some(other) => {
                return Err(format!(
                    "Invalid --sharpen-amount '{other}'; expected low, standard or high."
                ));
            }
        }
        Ok(choice)
    }

    /// The mask for an export at `ppi` pixels per inch; `None` when off or
    /// when a custom amount of 0 asks for nothing.
    pub fn resolve(self, ppi: u32) -> Option<Params> {
        if !self.enabled {
            return None;
        }
        let ppi_scale = ppi.clamp(72, 1200) as f32 / 300.0;
        let preset = |sigma: f32, amount: f32, threshold: f32, halo: f32| Params {
            sigma,
            amount,
            threshold,
            halo,
            dark: 0.65,
        };
        use SharpenAmount::{High, Low, Standard};
        Some(match (self.media, self.amount) {
            (SharpenMedia::Screen, Low) => preset(0.55, 0.55, 0.008, 0.10),
            (SharpenMedia::Screen, Standard) => preset(0.65, 0.90, 0.006, 0.10),
            (SharpenMedia::Screen, High) => preset(0.75, 1.35, 0.004, 0.11),
            (SharpenMedia::GlossyPaper, Low) => {
                preset((0.90 * ppi_scale).clamp(0.45, 3.0), 0.85, 0.008, 0.12)
            }
            (SharpenMedia::GlossyPaper, Standard) => {
                preset((1.10 * ppi_scale).clamp(0.50, 3.0), 1.30, 0.006, 0.12)
            }
            (SharpenMedia::GlossyPaper, High) => {
                preset((1.30 * ppi_scale).clamp(0.55, 3.0), 1.85, 0.004, 0.13)
            }
            (SharpenMedia::MattePaper, Low) => {
                preset((1.20 * ppi_scale).clamp(0.55, MAX_SIGMA), 1.05, 0.008, 0.13)
            }
            (SharpenMedia::MattePaper, Standard) => {
                preset((1.45 * ppi_scale).clamp(0.60, MAX_SIGMA), 1.60, 0.006, 0.13)
            }
            (SharpenMedia::MattePaper, High) => {
                preset((1.70 * ppi_scale).clamp(0.65, MAX_SIGMA), 2.25, 0.004, 0.14)
            }
            (SharpenMedia::Custom, _) => {
                let finite = |v: f32, default: f32| if v.is_finite() { v } else { default };
                let amount = finite(self.custom_amount, 0.0).clamp(0.0, CUSTOM_AMOUNT_MAX);
                if amount <= 0.0 {
                    return None;
                }
                let radius = finite(self.custom_radius, CUSTOM_RADIUS_DEFAULT)
                    .clamp(CUSTOM_RADIUS_MIN, CUSTOM_RADIUS_MAX);
                let threshold = finite(self.custom_threshold, CUSTOM_THRESHOLD_DEFAULT)
                    .clamp(0.0, CUSTOM_THRESHOLD_MAX);
                preset(radius, amount / 100.0 * 1.5, threshold / 100.0 * 0.3, 0.11)
            }
        })
    }
}

impl Params {
    /// The change to the luminance for the detail `d` (luminance minus blur).
    #[inline]
    pub fn delta(&self, d: f32) -> f32 {
        let mask = if self.threshold == 0.0 {
            1.0
        } else {
            (d.abs() / self.threshold).clamp(0.0, 1.0)
        };
        let r = d.abs() / self.halo;
        let shaped = d / (1.0 + r * r * r);
        self.amount
            * mask
            * if shaped < 0.0 {
                shaped * self.dark
            } else {
                shaped
            }
    }
}

/// The Gaussian's half width and weights, which add up to 1.
fn gaussian(sigma: f32) -> (usize, Vec<f32>) {
    if sigma < 0.5 {
        let side = sigma * sigma / 2.0;
        return (1, vec![side, 1.0 - 2.0 * side, side]);
    }
    let radius = (sigma * 3.0).ceil() as i32;
    let weights: Vec<f32> = (-radius..=radius)
        .map(|x| (-0.5 * (x as f32 / sigma).powi(2)).exp())
        .collect();
    let sum: f32 = weights.iter().sum();
    (
        radius as usize,
        weights.into_iter().map(|w| w / sum).collect(),
    )
}

/// A colour channel as a number from 0 to 1 and back.
trait Channel: Copy + Send + Sync {
    fn unit(self) -> f32;
    fn from_unit(v: f32) -> Self;
}

impl Channel for u8 {
    fn unit(self) -> f32 {
        self as f32 / 255.0
    }
    fn from_unit(v: f32) -> Self {
        (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
    }
}

impl Channel for u16 {
    fn unit(self) -> f32 {
        self as f32 / 65535.0
    }
    fn from_unit(v: f32) -> Self {
        (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16
    }
}

impl Channel for f32 {
    fn unit(self) -> f32 {
        self
    }
    fn from_unit(v: f32) -> Self {
        v.clamp(0.0, 1.0)
    }
}

#[inline]
fn luminance(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Sharpens `samples`, `width` pixels of `stride` channels per row, whose
/// first three channels are red, green and blue; any more are left alone.
fn sharpen_samples<T: Channel>(samples: &mut [T], width: usize, stride: usize, params: &Params) {
    if width == 0 || samples.is_empty() {
        return;
    }
    let height = samples.len() / (width * stride);
    let (radius, weights) = gaussian(params.sigma);
    let lum_at = |row: &[T], x: usize| {
        let p = &row[x * stride..];
        luminance(p[0].unit(), p[1].unit(), p[2].unit())
    };

    // The luminance blurred along each row.
    let mut horizontal = vec![0.0f32; width * height];
    horizontal
        .par_chunks_mut(width)
        .zip(samples.par_chunks(width * stride))
        .for_each(|(out, row)| {
            let lum: Vec<f32> = (0..width).map(|x| lum_at(row, x)).collect();
            for (x, o) in out.iter_mut().enumerate() {
                let mut sum = 0.0;
                for (k, w) in weights.iter().enumerate() {
                    let xx = (x + k).saturating_sub(radius).min(width - 1);
                    sum += lum[xx] * w;
                }
                *o = sum;
            }
        });

    // Down the columns, and the change added to the pixel.
    samples
        .par_chunks_mut(width * stride)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width {
                let mut blur = 0.0;
                for (k, w) in weights.iter().enumerate() {
                    let yy = (y + k).saturating_sub(radius).min(height - 1);
                    blur += horizontal[yy * width + x] * w;
                }
                let delta = params.delta(lum_at(row, x) - blur);
                for c in &mut row[x * stride..x * stride + 3] {
                    *c = T::from_unit(c.unit() + delta);
                }
            }
        });
}

/// Sharpens the picture with `params`. A picture with no colour channels in
/// one of the usual layouts is made 8-bit RGB first.
pub fn sharpen(image: DynamicImage, params: &Params) -> DynamicImage {
    match image {
        DynamicImage::ImageRgb8(mut b) => {
            let w = b.width() as usize;
            sharpen_samples(&mut b, w, 3, params);
            DynamicImage::ImageRgb8(b)
        }
        DynamicImage::ImageRgba8(mut b) => {
            let w = b.width() as usize;
            sharpen_samples(&mut b, w, 4, params);
            DynamicImage::ImageRgba8(b)
        }
        DynamicImage::ImageRgb16(mut b) => {
            let w = b.width() as usize;
            sharpen_samples(&mut b, w, 3, params);
            DynamicImage::ImageRgb16(b)
        }
        DynamicImage::ImageRgba16(mut b) => {
            let w = b.width() as usize;
            sharpen_samples(&mut b, w, 4, params);
            DynamicImage::ImageRgba16(b)
        }
        DynamicImage::ImageRgb32F(mut b) => {
            let w = b.width() as usize;
            sharpen_samples(&mut b, w, 3, params);
            DynamicImage::ImageRgb32F(b)
        }
        DynamicImage::ImageRgba32F(mut b) => {
            let w = b.width() as usize;
            sharpen_samples(&mut b, w, 4, params);
            DynamicImage::ImageRgba32F(b)
        }
        other => sharpen(DynamicImage::ImageRgb8(other.to_rgb8()), params),
    }
}

/// The export's choice applied to the picture at its final size: the picture
/// as it was when nothing is asked for.
pub fn apply(image: DynamicImage, choice: &OutputSharpening, ppi: Option<u16>) -> DynamicImage {
    match choice.resolve(ppi.map_or(DEFAULT_PPI, u32::from)) {
        Some(params) => sharpen(image, &params),
        None => image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn on(media: SharpenMedia, amount: SharpenAmount) -> OutputSharpening {
        OutputSharpening {
            enabled: true,
            media,
            amount,
            ..Default::default()
        }
    }

    /// A soft vertical edge from `lo` to `hi`, 3 pixels across, with a little
    /// texture on each side, `w` x 32.
    fn soft_edge(w: u32, lo: u8, hi: u8) -> image::RgbImage {
        ImageBuffer::from_fn(w, 32, |x, y| {
            let mid = w as f32 / 2.0;
            let t = ((x as f32 - mid) / 3.0 + 0.5).clamp(0.0, 1.0);
            let base = lo as f32 + (hi as f32 - lo as f32) * t;
            let grain = (((x * 31 + y * 17) % 7) as f32 - 3.0) * 0.4;
            let v = (base + grain).round().clamp(0.0, 255.0) as u8;
            Rgb([v, v, v])
        })
    }

    fn acutance(img: &image::RgbImage) -> f64 {
        // Mean squared horizontal step of the green channel.
        let mut sum = 0.0;
        for y in 0..img.height() {
            for x in 1..img.width() {
                let d = img.get_pixel(x, y)[1] as f64 - img.get_pixel(x - 1, y)[1] as f64;
                sum += d * d;
            }
        }
        sum / ((img.width() - 1) * img.height()) as f64
    }

    fn mean(img: &image::RgbImage) -> f64 {
        img.as_raw().iter().map(|&v| v as f64).sum::<f64>() / img.as_raw().len() as f64
    }

    #[test]
    fn the_headless_flags_name_the_choice() {
        assert_eq!(
            OutputSharpening::from_flags(None, None).unwrap(),
            OutputSharpening::default()
        );
        let matte = OutputSharpening::from_flags(Some("Matte"), Some("high")).unwrap();
        assert_eq!(
            (matte.enabled, matte.media, matte.amount),
            (true, SharpenMedia::MattePaper, SharpenAmount::High)
        );
        // An amount alone does not turn it on.
        assert!(
            !OutputSharpening::from_flags(None, Some("low"))
                .unwrap()
                .enabled
        );
        assert!(OutputSharpening::from_flags(Some("print"), None).is_err());
        assert!(OutputSharpening::from_flags(Some("screen"), Some("max")).is_err());
    }

    #[test]
    fn a_saved_choice_reads_back_and_an_old_one_without_it_is_off() {
        let on = OutputSharpening::from_flags(Some("glossy"), Some("low")).unwrap();
        let json = serde_json::to_string(&on).unwrap();
        assert!(json.contains("GlossyPaper"), "{json}");
        assert_eq!(serde_json::from_str::<OutputSharpening>(&json).unwrap(), on);
        assert_eq!(
            serde_json::from_str::<OutputSharpening>("{}").unwrap(),
            OutputSharpening::default()
        );
    }

    #[test]
    fn it_is_off_unless_asked_for() {
        assert!(!OutputSharpening::default().enabled);
        assert_eq!(OutputSharpening::default().resolve(300), None);
        let custom_nothing = OutputSharpening {
            enabled: true,
            media: SharpenMedia::Custom,
            custom_amount: 0.0,
            ..Default::default()
        };
        assert_eq!(custom_nothing.resolve(300), None);
    }

    #[test]
    fn off_leaves_every_byte_as_it_was() {
        let img = DynamicImage::ImageRgb8(soft_edge(64, 30, 220));
        let before = img.as_bytes().to_vec();
        let after = apply(img, &OutputSharpening::default(), None);
        assert_eq!(after.as_bytes(), &before[..]);
    }

    #[test]
    fn presets_get_stronger_and_paper_widens_with_the_resolution() {
        let screen: Vec<Params> = [
            SharpenAmount::Low,
            SharpenAmount::Standard,
            SharpenAmount::High,
        ]
        .iter()
        .map(|a| on(SharpenMedia::Screen, *a).resolve(72).unwrap())
        .collect();
        assert!(screen[0].amount < screen[1].amount && screen[1].amount < screen[2].amount);
        assert_eq!(
            screen[1],
            on(SharpenMedia::Screen, SharpenAmount::Standard)
                .resolve(1200)
                .unwrap()
        );
        for media in [SharpenMedia::GlossyPaper, SharpenMedia::MattePaper] {
            let at = |ppi| {
                on(media, SharpenAmount::Standard)
                    .resolve(ppi)
                    .unwrap()
                    .sigma
            };
            assert!(at(240) < at(300) && at(300) < at(600) && at(600) <= MAX_SIGMA);
        }
        // Matte takes more than glossy, which takes more than a screen.
        let std_amount = |m| on(m, SharpenAmount::Standard).resolve(300).unwrap().amount;
        assert!(std_amount(SharpenMedia::Screen) < std_amount(SharpenMedia::GlossyPaper));
        assert!(std_amount(SharpenMedia::GlossyPaper) < std_amount(SharpenMedia::MattePaper));
    }

    #[test]
    fn the_custom_defaults_are_the_standard_screen_strength() {
        let custom = OutputSharpening {
            enabled: true,
            media: SharpenMedia::Custom,
            ..Default::default()
        }
        .resolve(300)
        .unwrap();
        let screen = on(SharpenMedia::Screen, SharpenAmount::Standard)
            .resolve(300)
            .unwrap();
        assert!((custom.amount - screen.amount).abs() < 1e-6);
        assert!((custom.threshold - screen.threshold).abs() < 1e-6);
    }

    #[test]
    fn a_soft_edge_gets_sharper_by_a_measured_amount_with_no_wide_halo() {
        for (media, amount, min_gain) in [
            (SharpenMedia::Screen, SharpenAmount::Low, 1.03),
            (SharpenMedia::Screen, SharpenAmount::Standard, 1.08),
            (SharpenMedia::Screen, SharpenAmount::High, 1.25),
            (SharpenMedia::GlossyPaper, SharpenAmount::Standard, 1.4),
            (SharpenMedia::MattePaper, SharpenAmount::Standard, 1.7),
        ] {
            let choice = on(media, amount);
            let params = choice.resolve(300).unwrap();
            let src = soft_edge(96, 60, 190);
            let out = apply(DynamicImage::ImageRgb8(src.clone()), &choice, Some(300)).to_rgb8();

            let gain = acutance(&out) / acutance(&src);
            assert!(
                gain >= min_gain,
                "{media:?} {amount:?}: acutance x{gain:.2}"
            );

            // The most the shaped detail can lift an edge is at its peak at
            // `halo * 2^(-1/3)`: amount * halo * 0.529. That is the halo
            // RAWmakase's own shaping allows; the overshoot past the edge's
            // levels must stay within it (plus two levels for the texture
            // and the rounding).
            let bound = (params.amount * params.halo * 0.529 * 255.0).ceil() + 2.0;
            let over = out
                .pixels()
                .map(|p| p[1] as f32 - 190.0)
                .fold(f32::MIN, f32::max);
            let under = out
                .pixels()
                .map(|p| 60.0 - p[1] as f32)
                .fold(f32::MIN, f32::max);
            assert!(
                over <= bound,
                "{media:?} {amount:?}: light halo {over} > {bound}"
            );
            assert!(
                under <= bound,
                "{media:?} {amount:?}: dark halo {under} > {bound}"
            );
            // The halo is narrow: ten pixels from the edge is as it was.
            let mid = 48;
            for y in 0..32 {
                for x in [mid - 12, mid + 12] {
                    let (s, o) = (src.get_pixel(x, y)[1] as i32, out.get_pixel(x, y)[1] as i32);
                    assert!((s - o).abs() <= 2, "{media:?} {amount:?}: x={x} {s} -> {o}");
                }
            }
            println!(
                "measured {media:?} {amount:?}: acutance x{gain:.2}, light halo {over:.0}, dark halo {under:.0} levels (bound {bound:.0})"
            );
        }
    }

    #[test]
    fn the_mean_brightness_moves_by_a_hair_at_most() {
        // Edges both ways and texture. The dark halos are 0.65 of the light
        // ones (RAWmakase's choice), so the mean rises a little with the
        // strongest preset on hard bars; the bound is 1 % of the range.
        let img = ImageBuffer::from_fn(256, 64, |x, y| {
            let band = ((x / 32) % 2) as f32;
            let soft = 70.0 + 110.0 * band + ((x * 13 + y * 7) % 11) as f32;
            let v = soft.clamp(0.0, 255.0) as u8;
            Rgb([v, v.saturating_sub(10), v / 2 + 20])
        });
        for (media, amount) in [
            (SharpenMedia::Screen, SharpenAmount::Standard),
            (SharpenMedia::MattePaper, SharpenAmount::High),
        ] {
            let out = apply(
                DynamicImage::ImageRgb8(img.clone()),
                &on(media, amount),
                Some(300),
            )
            .to_rgb8();
            let shift = (mean(&out) - mean(&img)).abs();
            println!(
                "measured mean brightness shift {media:?} {amount:?}: {shift:.3} of 255 levels"
            );
            assert!(shift < 2.55, "{media:?} {amount:?}: mean moved by {shift}");
        }
    }

    #[test]
    fn flat_areas_and_the_alpha_are_left_alone() {
        let flat = image::RgbaImage::from_pixel(40, 40, image::Rgba([120, 80, 200, 77]));
        let out = apply(
            DynamicImage::ImageRgba8(flat.clone()),
            &on(SharpenMedia::Screen, SharpenAmount::High),
            None,
        )
        .to_rgba8();
        assert_eq!(out, flat);
    }

    #[test]
    fn sixteen_bit_and_float_pictures_are_sharpened_alike() {
        let src8 = soft_edge(96, 60, 190);
        let choice = on(SharpenMedia::Screen, SharpenAmount::Standard);
        let want = apply(DynamicImage::ImageRgb8(src8.clone()), &choice, None).to_rgb8();
        let out16 = apply(
            DynamicImage::ImageRgb16(DynamicImage::ImageRgb8(src8.clone()).to_rgb16()),
            &choice,
            None,
        )
        .to_rgb8();
        let out32 = apply(
            DynamicImage::ImageRgb32F(DynamicImage::ImageRgb8(src8).to_rgb32f()),
            &choice,
            None,
        )
        .to_rgb8();
        for (a, b) in [(&want, &out16), (&want, &out32)] {
            let worst = a
                .as_raw()
                .iter()
                .zip(b.as_raw())
                .map(|(x, y)| (*x as i32 - *y as i32).abs())
                .max()
                .unwrap();
            assert!(worst <= 1, "depths differ by {worst} levels");
        }
    }
}
