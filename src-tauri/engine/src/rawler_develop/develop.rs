//! `RawDevelop::develop_intermediate` of our fork at 4412445, with its patches (see mod.rs).

use std::sync::Arc;

use rawler::imgop::{Dim2, Point, Rect};
use rawler::rawimage::{RawImage, RawImageData, RawPhotometricInterpretation};

use super::bayer::{
    Demosaic,
    bilinear::Bilinear4Channel,
    ppg::PPGDemosaic,
    superpixel::{Superpixel4Channel, SuperpixelQuarterRes3Channel},
};
use super::pixarray::{Color2D, PixF32};
use super::raw::{clip_at_black_balanced, clip_negative, map_3ch_to_rgb_in_place, map_4ch_to_rgb};
use super::scaling::{apply_scaling, into_f32};
use super::xtrans::{XTransDemosaic, XTransSuperpixelDemosaic};

/// `samples` as three-sample pixels, without a copy when the allocation allows
/// (its capacity a multiple of three, as it is for a buffer made of pixels), by
/// a copy otherwise. A trailing partial pixel is dropped either way.
fn into_pixels3(samples: Vec<f32>) -> Vec<[f32; 3]> {
    match bytemuck::allocation::try_cast_vec::<f32, [f32; 3]>(samples) {
        Ok(pixels) => pixels,
        Err((_, samples)) => samples
            .chunks_exact(3)
            .map(|x| [x[0], x[1], x[2]])
            .collect(),
    }
}

/// `into_pixels3` for four samples.
fn into_pixels4(samples: Vec<f32>) -> Vec<[f32; 4]> {
    match bytemuck::allocation::try_cast_vec::<f32, [f32; 4]>(samples) {
        Ok(pixels) => pixels,
        Err((_, samples)) => samples
            .chunks_exact(4)
            .map(|x| [x[0], x[1], x[2], x[3]])
            .collect(),
    }
}
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub enum ProcessingStep {
    Rescale,
    Demosaic,
    CropActiveArea,
    WhiteBalance,
    Calibrate,
    CropDefault,
    SRgb,
}

/// The demosaicing algorithm to use.
#[derive(PartialEq, Eq, Debug, Clone, Copy, Default)]
pub enum DemosaicAlgorithm {
    /// High-quality demosaicing (PPG for Bayer, Full-Res for X-Trans).
    #[default]
    Quality,
    /// High-speed demosaicing using a superpixel algorithm (e.g. for thumbnails).
    /// This reduces image dimensions by a factor of four (quarter width and height).
    Speed,
}

pub struct RawDevelopBuilder {}

#[derive(Clone)]
pub enum Intermediate {
    Monochrome(PixF32),
    ThreeColor(Color2D<f32, 3>),
    FourColor(Color2D<f32, 4>),
}

impl Intermediate {
    pub fn dim(&self) -> Dim2 {
        match self {
            Intermediate::Monochrome(pixels) => pixels.dim(),
            Intermediate::ThreeColor(pixels) => pixels.dim(),
            Intermediate::FourColor(pixels) => pixels.dim(),
        }
    }

    pub fn rect(&self) -> Rect {
        match self {
            Intermediate::Monochrome(pixels) => pixels.rect(),
            Intermediate::ThreeColor(pixels) => pixels.rect(),
            Intermediate::FourColor(pixels) => pixels.rect(),
        }
    }
}

/// A step of the caller's own on a three-colour picture as calibration is about to
/// take it: demosaiced, its noise below black clipped, still in camera space, and
/// given the white balance calibration will apply to it. For work that has to see
/// each channel's own level, such as highlight reconstruction.
pub type BeforeWhiteBalance = Arc<dyn Fn(&mut Color2D<f32, 3>, &[f32; 4]) + Send + Sync>;

#[derive(Clone)]
pub struct RawDevelop {
    pub steps: Vec<ProcessingStep>,
    pub demosaic_algorithm: DemosaicAlgorithm,
    /// Runs before calibration's white balance on a three-colour picture; nothing
    /// runs there when it is `None`, the default.
    pub before_white_balance: Option<BeforeWhiteBalance>,
    /// A full-size Bayer picture's pixels below black keep their own colour, judged
    /// with the white balance calibration applies (`raw::clip_at_black`), instead of
    /// each channel being clipped at zero. Off by default: every develop is unchanged.
    pub keep_colour_below_black: bool,
    /// The channels the camera matrix makes negative (a colour outside sRGB) are
    /// left in, for the caller to bring into gamut, instead of each being clipped at
    /// zero. Off by default: every develop is unchanged.
    pub keep_negative_colour: bool,
}

impl Default for RawDevelop {
    fn default() -> Self {
        Self {
            steps: vec![
                ProcessingStep::Rescale,
                ProcessingStep::Demosaic,
                ProcessingStep::CropActiveArea,
                ProcessingStep::WhiteBalance,
                ProcessingStep::Calibrate,
                ProcessingStep::CropDefault,
                ProcessingStep::SRgb,
            ],
            demosaic_algorithm: DemosaicAlgorithm::default(),
            before_white_balance: None,
            keep_colour_below_black: false,
            keep_negative_colour: false,
        }
    }
}

impl RawDevelop {
    /// The white balance calibration applies to `rawimage`: its coefficients, or none
    /// when the develop has no white balance or calibration step, or the file has none.
    fn calibration_white_balance(&self, rawimage: &RawImage) -> [f32; 4] {
        let balances = self.steps.contains(&ProcessingStep::WhiteBalance)
            && self.steps.contains(&ProcessingStep::Calibrate);
        if !balances || rawimage.wb_coeffs[0].is_nan() {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            rawimage.wb_coeffs
        }
    }

    /// Develop raw image and write result into TIFF.
    /// If demosaic is disabled or camera raw is monochrome, the TIFF
    /// has only one color channel.
    pub fn develop_intermediate(&self, rawimage: &RawImage) -> Result<Intermediate, String> {
        self.develop_intermediate_owned(rawimage.clone())
    }

    /// `develop_intermediate`, taking the raw image by value: its samples become
    /// the intermediate's pixels without a copy, and calibration works in place,
    /// so a three-colour picture is held about twice (the samples, then the
    /// calibrated pixels) instead of four times. The result is the same, bit for bit.
    pub fn develop_intermediate_owned(
        &self,
        mut rawimage: RawImage,
    ) -> Result<Intermediate, String> {
        if self.steps.contains(&ProcessingStep::Rescale) {
            apply_scaling(&mut rawimage)?;
        }

        // The samples are moved out of the image, which keeps its geometry and metadata.
        let samples = into_f32(std::mem::replace(
            &mut rawimage.data,
            RawImageData::Float(Vec::new()),
        ));
        let mut intermediate = match rawimage.cpp {
            1 => {
                Intermediate::Monochrome(PixF32::new_with(samples, rawimage.width, rawimage.height))
            }
            3 => Intermediate::ThreeColor(Color2D::<f32, 3>::new_with(
                into_pixels3(samples),
                rawimage.width,
                rawimage.height,
            )),
            4 => Intermediate::FourColor(Color2D::<f32, 4>::new_with(
                into_pixels4(samples),
                rawimage.width,
                rawimage.height,
            )),
            _ => todo!(),
        };

        let mut full_size_bayer = false;
        if self.steps.contains(&ProcessingStep::Demosaic) {
            intermediate = match &rawimage.photometric {
                RawPhotometricInterpretation::Cfa(config) => {
                    log::info!(
                        "Demosaicing check for '{} {}': CFA name='{}', width={}, height={}, is_rgb={}",
                        rawimage.clean_make,
                        rawimage.clean_model,
                        config.cfa.name,
                        config.cfa.width,
                        config.cfa.height,
                        config.cfa.is_rgb()
                    );
                    if let Intermediate::Monochrome(ref pixels) = intermediate {
                        let roi = if self.steps.contains(&ProcessingStep::CropActiveArea) {
                            rawimage.active_area.unwrap_or(pixels.rect())
                        } else {
                            pixels.rect()
                        };
                        if config.cfa.is_rgb() {
                            // Check if this is an X-Trans sensor (6x6 pattern)
                            if super::raw::is_xtrans(&config.cfa) {
                                log::info!(
                                    "X-Trans pattern (6x6) detected. Applying X-Trans demosaicing ({:?}).",
                                    self.demosaic_algorithm
                                );
                                match self.demosaic_algorithm {
                                    DemosaicAlgorithm::Quality => {
                                        let xtrans_demosaic = XTransDemosaic::new();
                                        Intermediate::ThreeColor(xtrans_demosaic.demosaic(
                                            pixels,
                                            &config.cfa,
                                            &config.colors,
                                            roi,
                                        ))
                                    }
                                    DemosaicAlgorithm::Speed => {
                                        let xtrans_demosaic = XTransSuperpixelDemosaic::new();
                                        Intermediate::ThreeColor(xtrans_demosaic.demosaic(
                                            pixels,
                                            &config.cfa,
                                            &config.colors,
                                            roi,
                                        ))
                                    }
                                }
                            } else {
                                log::info!(
                                    "RGB Bayer-like pattern detected. Applying Bayer demosaicing."
                                );
                                match self.demosaic_algorithm {
                                    DemosaicAlgorithm::Quality => {
                                        full_size_bayer = true;
                                        let ppg = PPGDemosaic::new();
                                        Intermediate::ThreeColor(ppg.demosaic(
                                            pixels,
                                            &config.cfa,
                                            &config.colors,
                                            roi,
                                        ))
                                    }
                                    DemosaicAlgorithm::Speed => {
                                        let superpixel = SuperpixelQuarterRes3Channel::new();
                                        Intermediate::ThreeColor(superpixel.demosaic(
                                            pixels,
                                            &config.cfa,
                                            &config.colors,
                                            roi,
                                        ))
                                    }
                                }
                            }
                        } else if config.cfa.unique_colors() == 4 {
                            log::info!("4-Color pattern detected. Applying 4-channel demosaicing.");
                            match self.demosaic_algorithm {
                                DemosaicAlgorithm::Quality => {
                                    let linear = Bilinear4Channel::new();
                                    Intermediate::FourColor(linear.demosaic(
                                        &pixels,
                                        &config.cfa,
                                        &config.colors,
                                        roi,
                                    ))
                                }
                                DemosaicAlgorithm::Speed => {
                                    let superpixel = Superpixel4Channel::new();
                                    Intermediate::FourColor(superpixel.demosaic(
                                        &pixels,
                                        &config.cfa,
                                        &config.colors,
                                        roi,
                                    ))
                                }
                            }
                        } else {
                            log::warn!(
                                "Unsupported CFA pattern '{}' for demosaicing. Passing through without demosaicing.",
                                config.cfa.name
                            );
                            Intermediate::Monochrome(pixels.clone())
                        }
                    } else {
                        intermediate
                    }
                }
                _ => intermediate,
            };
        }

        // Noise below black is clipped here, once, not sample by sample: an interpolated
        // sample averages its neighbours' noise, so a dark noisy area's mean rises less, and
        // white balance scales less of that rise into a colour cast. RAWmakase 4d3f6f8c:
        // crates/rawmakase-decode/src/demosaic.rs. X-Trans still clips each sample first.
        // With keep_colour_below_black, a full-size Bayer pixel keeps its own colour
        // (RAWmakase 23d6c1c4); the quarter-size picture keeps the clip of each channel, as
        // RAWmakase's draft does.
        match &mut intermediate {
            Intermediate::Monochrome(pixels) => pixels.for_each(|v| v.max(0.0)),
            Intermediate::ThreeColor(pixels) if self.keep_colour_below_black && full_size_bayer => {
                let wb = self.calibration_white_balance(&rawimage);
                pixels.for_each(move |p| clip_at_black_balanced(&p, &wb))
            }
            Intermediate::ThreeColor(pixels) => pixels.for_each(|p| clip_negative(&p)),
            Intermediate::FourColor(pixels) => pixels.for_each(|p| clip_negative(&p)),
        };

        if self.steps.contains(&ProcessingStep::Calibrate) {
            // The matrix rawler developed with: D65 when the camera has one, else the first it has.
            let found_matrix = rawimage.best_color_matrix();

            if let Some((_illuminant, color_matrix)) = found_matrix {
                // Safety check: ensure matrix is valid length
                if color_matrix.len() % 3 == 0 {
                    let mut xyz2cam: [[f32; 3]; 4] = [[0.0; 3]; 4];
                    let components = color_matrix.len() / 3;
                    for i in 0..components {
                        for j in 0..3 {
                            xyz2cam[i][j] = color_matrix[i * 3 + j];
                        }
                    }

                    let wb = self.calibration_white_balance(&rawimage);

                    log::info!(
                        "Applying calibration with wb: {:?}, xyz2cam: {:?}",
                        wb,
                        xyz2cam
                    );

                    if let (Some(step), Intermediate::ThreeColor(pixels)) =
                        (&self.before_white_balance, &mut intermediate)
                    {
                        step(pixels, &wb);
                    }

                    intermediate = match intermediate {
                        Intermediate::Monochrome(_) => intermediate,
                        Intermediate::ThreeColor(mut pixels) => {
                            map_3ch_to_rgb_in_place(
                                &mut pixels,
                                &wb,
                                xyz2cam,
                                self.keep_negative_colour,
                            );
                            Intermediate::ThreeColor(pixels)
                        }
                        Intermediate::FourColor(pixels) => Intermediate::ThreeColor(
                            map_4ch_to_rgb(&pixels, &wb, xyz2cam, self.keep_negative_colour),
                        ),
                    };
                } else {
                    log::warn!("Color matrix found but has invalid length. Skipping calibration.");
                }
            } else {
                log::warn!(
                    "Illuminant matrix D65 not found and no fallback available. Skipping calibration."
                );
            }
        }

        if self.steps.contains(&ProcessingStep::CropDefault) {
            if let Some(mut crop) = rawimage.crop_area {
                if self.steps.contains(&ProcessingStep::Demosaic)
                    && self.steps.contains(&ProcessingStep::CropActiveArea)
                {
                    if let Some(active_area) = rawimage.active_area {
                        let intersection = rect_intersection(&crop, &active_area);
                        crop = rect_adapt(&intersection, &active_area);
                    }
                }
                let original_width = rawimage
                    .active_area
                    .map(|area| area.d.w)
                    .unwrap_or(rawimage.dim().w);
                if original_width > 0 {
                    let scale_factor = intermediate.dim().w as f32 / original_width as f32;
                    if (scale_factor - 1.0).abs() > 1e-6 {
                        rect_scale(&mut crop, scale_factor);
                    }
                }
                if !crop.is_empty() && crop.d != intermediate.dim() {
                    log::info!(
                        "crop: {:?}, intermediate dim: {:?}, rawimage: {:?}",
                        crop,
                        intermediate.dim(),
                        rawimage.dim()
                    );
                    intermediate = match intermediate {
                        Intermediate::Monochrome(pixels) => {
                            Intermediate::Monochrome(pixels.crop(crop))
                        }
                        Intermediate::ThreeColor(pixels) => {
                            Intermediate::ThreeColor(pixels.crop(crop))
                        }
                        Intermediate::FourColor(pixels) => {
                            Intermediate::FourColor(pixels.crop(crop))
                        }
                    };
                }
            }
        }

        // ProcessingStep::SRgb (the display gamma) is not done here: every caller took it out of its steps.

        Ok(intermediate)
    }
}

/// `Rect::intersection` of our fork: the overlap, or an empty rectangle.
pub fn rect_intersection(a: &Rect, b: &Rect) -> Rect {
    let x1 = a.p.x.max(b.p.x);
    let y1 = a.p.y.max(b.p.y);
    let x2 = (a.p.x + a.d.w).min(b.p.x + b.d.w);
    let y2 = (a.p.y + a.d.h).min(b.p.y + b.d.h);
    if x1 >= x2 || y1 >= y2 {
        Rect::new(Point::zero(), Dim2::new(0, 0))
    } else {
        Rect::new(Point::new(x1, y1), Dim2::new(x2 - x1, y2 - y1))
    }
}

/// `Rect::adapt` of our fork: `a` in the coordinates of `master`, which holds it.
pub fn rect_adapt(a: &Rect, master: &Rect) -> Rect {
    assert!(
        a.p.x >= master.p.x && a.p.y >= master.p.y && a.d.w <= master.d.w && a.d.h <= master.d.h
    );
    Rect::new(Point::new(a.p.x - master.p.x, a.p.y - master.p.y), a.d)
}

/// `Rect::scale` of our fork.
pub fn rect_scale(r: &mut Rect, scale: f32) {
    r.d.w = ((r.d.w as f32) * scale) as usize;
    r.d.h = ((r.d.h as f32) * scale) as usize;
    r.p.x = ((r.p.x as f32) * scale) as usize;
    r.p.y = ((r.p.y as f32) * scale) as usize;
}
