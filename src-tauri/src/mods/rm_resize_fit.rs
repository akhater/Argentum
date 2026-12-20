//! Export's "Resize to Fit" sizes beyond a long edge, short edge, width or
//! height: a box, megapixels, a percentage and a print size. RAWmakase's.
//!
//! Taken from RAWmakase 0.14.0 (`6c24b086`, `crates/rawmakase-interop/src/
//! export_settings/fit.rs`: `Fit::scale`, `Fit::max_edge`, `Fit::size` and
//! `SizeUnit::pixels_per`), kept as it works there:
//!
//! * every mode keeps the photo's aspect ratio;
//! * the scale is applied to the long edge, which is rounded, and the other
//!   edge is rounded from that, so a mode's own edge comes out exactly (a
//!   short edge of 1080 is 1080, not 1079);
//! * a print size is millimetres here (RAWmakase keeps inches or
//!   centimetres): it becomes pixels at the export's resolution, `mm / 25.4
//!   * ppi`.
//!
//! One difference, on purpose: RAWmakase never enlarges. Argentum's export
//! has a "don't enlarge" switch, so `may_enlarge` says whether a scale above 1
//! stands; with it off the photo is exported at its own size, as in RAWmakase.
//!
//! The size is all this does: no pixels, no settings. The export's own size
//! limit (`mods/export_limits.rs`) still judges the result.

/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

/// Smallest and largest megapixels RAWmakase offers.
pub const MEGAPIXELS_MIN: f64 = 0.01;
pub const MEGAPIXELS_MAX: f64 = 900.0;
/// The percentage's bounds: up to 100 when the photo may not be enlarged.
pub const PERCENT_MIN: f64 = 1.0;
pub const PERCENT_MAX_ENLARGING: f64 = 1000.0;

/// What the photo is fitted to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// Within a box `width_px` wide and `height_px` tall, as given.
    WidthHeight { width_px: u32, height_px: u32 },
    /// Within a box of `width_px` x `height_px` either way round: 1080 x 1350
    /// takes a portrait and a landscape photo alike.
    Dimensions { width_px: u32, height_px: u32 },
    /// To `megapixels` million pixels.
    Megapixels { megapixels: f64 },
    /// To `percent` of the photo's own size.
    Percent { percent: f64 },
    /// Within a print of `width_mm` x `height_mm` either way round, at the
    /// export's resolution.
    Print { width_mm: f64, height_mm: f64 },
}

/// Pixels in `mm` millimetres at `ppi` pixels per inch.
pub fn px_from_mm(mm: f64, ppi: u32) -> f64 {
    mm / MM_PER_INCH * f64::from(ppi)
}

impl Fit {
    /// Why this fit cannot be exported, if it cannot.
    pub fn validate(&self, may_enlarge: bool) -> Result<(), String> {
        let positive = |name: &str, v: f64| {
            if v.is_finite() && v > 0.0 {
                Ok(())
            } else {
                Err(format!("The {name} must be more than 0."))
            }
        };
        match *self {
            Self::WidthHeight {
                width_px,
                height_px,
            }
            | Self::Dimensions {
                width_px,
                height_px,
            } => {
                if width_px == 0 || height_px == 0 {
                    return Err("The width and height must be at least 1 pixel.".into());
                }
                Ok(())
            }
            Self::Megapixels { megapixels } => {
                if (MEGAPIXELS_MIN..=MEGAPIXELS_MAX).contains(&megapixels) {
                    Ok(())
                } else {
                    Err(format!(
                        "Megapixels must be {MEGAPIXELS_MIN} to {MEGAPIXELS_MAX}."
                    ))
                }
            }
            Self::Percent { percent } => {
                let max = if may_enlarge {
                    PERCENT_MAX_ENLARGING
                } else {
                    100.0
                };
                if (PERCENT_MIN..=max).contains(&percent) {
                    Ok(())
                } else {
                    Err(format!("The percentage must be {PERCENT_MIN} to {max}."))
                }
            }
            Self::Print {
                width_mm,
                height_mm,
            } => {
                positive("print width", width_mm)?;
                positive("print height", height_mm)
            }
        }
    }

    /// The scale a `src_w` x `src_h` photo is exported at, with a print size
    /// taken at `ppi`. Not limited to 1; see [`Self::size_px`].
    fn scale(&self, src_w: u32, src_h: u32, ppi: u32) -> f64 {
        let (w, h) = (f64::from(src_w.max(1)), f64::from(src_h.max(1)));
        let (long, short) = (w.max(h), w.min(h));
        let either = |a: f64, b: f64| (a.max(b) / long).min(a.min(b) / short);
        match *self {
            Self::WidthHeight {
                width_px,
                height_px,
            } => (f64::from(width_px) / w).min(f64::from(height_px) / h),
            Self::Dimensions {
                width_px,
                height_px,
            } => either(f64::from(width_px), f64::from(height_px)),
            Self::Megapixels { megapixels } => (megapixels * 1e6 / (w * h)).sqrt(),
            Self::Percent { percent } => percent / 100.0,
            Self::Print {
                width_mm,
                height_mm,
            } => either(px_from_mm(width_mm, ppi), px_from_mm(height_mm, ppi)),
        }
    }

    /// The size, in pixels, a `src_w` x `src_h` photo is exported at. Without
    /// `may_enlarge` a photo already within the size keeps its own.
    pub fn size_px(&self, src_w: u32, src_h: u32, ppi: u32, may_enlarge: bool) -> (u32, u32) {
        let mut scale = self.scale(src_w, src_h, ppi);
        if !scale.is_finite() {
            return (src_w, src_h);
        }
        if !may_enlarge {
            scale = scale.min(1.0);
        }
        if scale == 1.0 {
            return (src_w, src_h);
        }
        let long = src_w.max(src_h);
        let long_px = ((f64::from(long) * scale).round() as u32).max(1);
        let scale = f64::from(long_px) / f64::from(long.max(1));
        let round = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
        (round(src_w), round(src_h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PPI: u32 = 300;

    fn size(fit: Fit, w: u32, h: u32) -> (u32, u32) {
        fit.size_px(w, h, PPI, false)
    }

    #[test]
    fn a_box_as_given_fits_inside_and_keeps_the_aspect_ratio() {
        let fit = Fit::WidthHeight {
            width_px: 1080,
            height_px: 1350,
        };
        // Landscape 6000 x 4000: the width binds.
        assert_eq!(size(fit, 6000, 4000), (1080, 720));
        // Portrait 4000 x 6000: the height binds, 4000/6000 * 1350 = 900.
        assert_eq!(size(fit, 4000, 6000), (900, 1350));
    }

    #[test]
    fn dimensions_takes_either_orientation_alike() {
        let fit = Fit::Dimensions {
            width_px: 1080,
            height_px: 1350,
        };
        assert_eq!(size(fit, 4000, 6000), (900, 1350));
        // The same box, the long side 1350: 6000 x 4000 -> 1350 x 900.
        assert_eq!(size(fit, 6000, 4000), (1350, 900));
        assert_eq!(size(fit, 6000, 4000), size(fit, 4000, 6000).tuple_swap());
    }

    trait Swap {
        fn tuple_swap(self) -> Self;
    }
    impl Swap for (u32, u32) {
        fn tuple_swap(self) -> Self {
            (self.1, self.0)
        }
    }

    #[test]
    fn megapixels_gives_about_that_many_pixels() {
        let (w, h) = size(Fit::Megapixels { megapixels: 12.0 }, 8000, 6000);
        let mp = f64::from(w) * f64::from(h) / 1e6;
        assert!((mp - 12.0).abs() < 0.01, "{w} x {h} = {mp}");
        assert!((w * 3).abs_diff(h * 4) <= 4, "aspect kept: {w} x {h}");
    }

    #[test]
    fn a_percentage_scales_both_edges_and_rounds_the_other_from_the_long_one() {
        assert_eq!(
            size(Fit::Percent { percent: 50.0 }, 6000, 4000),
            (3000, 2000)
        );
        // 33 % of 6001 x 4001: long edge 1980.33 -> 1980, the short from it.
        assert_eq!(
            size(Fit::Percent { percent: 33.0 }, 6001, 4001),
            (1980, 1320)
        );
    }

    #[test]
    fn a_print_size_is_pixels_at_the_resolution() {
        // 10 x 15 cm at 300 ppi is 1181.1 x 1771.7 px: 1772 on the long side.
        let fit = Fit::Print {
            width_mm: 100.0,
            height_mm: 150.0,
        };
        assert_eq!(size(fit, 6000, 4000), (1772, 1181));
        assert_eq!(size(fit, 4000, 6000), (1181, 1772));
        // Twice the resolution, twice the pixels.
        assert_eq!(fit.size_px(6000, 4000, 600, false), (3543, 2362));
        // 4 x 6 in is 25.4 mm steps: exactly 1200 x 1800 at 300 ppi.
        let inches = Fit::Print {
            width_mm: 4.0 * 25.4,
            height_mm: 6.0 * 25.4,
        };
        assert_eq!(size(inches, 6000, 4000), (1800, 1200));
    }

    #[test]
    fn a_short_edge_comes_out_exact() {
        // The reason the long edge is rounded first and the rest from it.
        let (w, h) = size(
            Fit::Dimensions {
                width_px: 1620,
                height_px: 1080,
            },
            6000,
            4000,
        );
        assert_eq!((w, h), (1620, 1080));
    }

    #[test]
    fn a_photo_already_within_the_size_is_not_enlarged() {
        for fit in [
            Fit::WidthHeight {
                width_px: 5000,
                height_px: 5000,
            },
            Fit::Dimensions {
                width_px: 5000,
                height_px: 5000,
            },
            Fit::Megapixels { megapixels: 50.0 },
            Fit::Percent { percent: 100.0 },
            Fit::Print {
                width_mm: 1000.0,
                height_mm: 1000.0,
            },
        ] {
            assert_eq!(size(fit, 1200, 800), (1200, 800), "{fit:?}");
        }
    }

    #[test]
    fn it_enlarges_only_when_the_export_allows_it() {
        let fit = Fit::Percent { percent: 200.0 };
        assert_eq!(fit.size_px(1200, 800, PPI, false), (1200, 800));
        assert_eq!(fit.size_px(1200, 800, PPI, true), (2400, 1600));
        let boxed = Fit::Dimensions {
            width_px: 3000,
            height_px: 2000,
        };
        assert_eq!(boxed.size_px(1200, 800, PPI, true), (3000, 2000));
    }

    #[test]
    fn what_cannot_be_exported_is_refused_with_a_reason() {
        assert!(
            Fit::WidthHeight {
                width_px: 0,
                height_px: 10
            }
            .validate(false)
            .is_err()
        );
        assert!(Fit::Megapixels { megapixels: 0.0 }.validate(false).is_err());
        assert!(Fit::Megapixels { megapixels: 12.0 }.validate(false).is_ok());
        assert!(Fit::Percent { percent: 150.0 }.validate(false).is_err());
        assert!(Fit::Percent { percent: 150.0 }.validate(true).is_ok());
        assert!(Fit::Percent { percent: 0.5 }.validate(true).is_err());
        assert!(
            Fit::Print {
                width_mm: f64::NAN,
                height_mm: 10.0
            }
            .validate(false)
            .is_err()
        );
        assert!(
            Fit::Print {
                width_mm: 100.0,
                height_mm: -1.0
            }
            .validate(false)
            .is_err()
        );
    }

    #[test]
    fn a_degenerate_scale_leaves_the_photo_alone() {
        let nan = Fit::Percent { percent: f64::NAN };
        assert_eq!(nan.size_px(1200, 800, PPI, true), (1200, 800));
    }
}
