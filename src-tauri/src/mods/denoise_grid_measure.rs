//! Measurements behind `denoise_grid.rs` and the tiler's new margins, run by
//! hand. None of it runs in CI: it needs the NIND model, ONNX Runtime and
//! local photos.
//!
//! `AG_NIND` is `nind_denoise_utnet_684.onnx`, `ORT_DYLIB_PATH` the runtime.
//! `AG_PNGS` (`;`-separated) are noisy sRGB crops, denoised as they are.
//! `AG_RAWS` (`;`-separated) are clean RAWs: a centre crop of each is
//! darkened, given synthetic shot and read noise, and denoised, so the clean
//! crop is the truth. Before = the old tiler (margin 12, overlap 64, nothing
//! after it); after = the new tiler and `clean_nind_output`.
//!
//! Numbers, all in linear light:
//! - **lattice**: in flat windows, the 16 px-periodic part of the error
//!   (output minus truth, or output minus its own 16 px mean for real crops),
//!   as a ratio to what white noise of the same strength gives (1 = none),
//!   and its amplitude above that (x 1e-4).
//! - **cast**: mean signed error per channel in dark windows (x 1e-4), and the
//!   largest channel's departure from the mean of the three (the colour part).
//! - **detail**: in textured windows, how much of the truth's fine detail
//!   (3 x 3 high-pass) the output keeps (1 = all), and the PSNR.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use image::Rgb32FImage;
use ort::session::Session;

use crate::ai_processing::{TileParams, run_native_denoise};
use crate::app_settings::AppSettings;

use super::denoise_grid::{GRID_PERIOD, clean_nind_output};

const BEFORE: TileParams = TileParams {
    cs: 504,
    margin: 12,
    overlap: 64,
};
const AFTER: TileParams = TileParams {
    cs: 504,
    margin: 40,
    overlap: 56,
};
const WINDOW: usize = 64;

fn list(var: &str) -> Vec<PathBuf> {
    std::env::var(var)
        .unwrap_or_default()
        .split(';')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// xorshift64* and Box-Muller: repeatable noise without a crate.
struct Noise(u64);
impl Noise {
    fn uniform(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 + 0.5) / (1u64 << 24) as f32
    }
    fn gauss(&mut self) -> f32 {
        let (u, v) = (self.uniform(), self.uniform());
        (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
    }
}

fn luma(p: &[f32]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

struct Window {
    x: usize,
    y: usize,
    mean: f32,
    /// Standard deviation of the reference's 5 x 5 mean: texture, not noise.
    texture: f32,
}

/// 64 px windows at a 32 px stride, described by `reference`.
fn windows(reference: &Rgb32FImage) -> Vec<Window> {
    let (w, h) = (reference.width() as usize, reference.height() as usize);
    let mut lum: Vec<f32> = reference
        .as_raw()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| luma(p))
        .collect();
    super::denoise_grid::box_filter(&mut lum, w, h, 1, 2, 2);
    let mut out = Vec::new();
    let mut y = 0;
    while y + WINDOW <= h {
        let mut x = 0;
        while x + WINDOW <= w {
            let (mut s, mut s2) = (0.0f64, 0.0f64);
            for yy in y..y + WINDOW {
                for xx in x..x + WINDOW {
                    let v = lum[yy * w + xx] as f64;
                    s += v;
                    s2 += v * v;
                }
            }
            let n = (WINDOW * WINDOW) as f64;
            let mean = s / n;
            out.push(Window {
                x,
                y,
                mean: mean as f32,
                texture: (s2 / n - mean * mean).max(0.0).sqrt() as f32,
            });
            x += WINDOW / 2;
        }
        y += WINDOW / 2;
    }
    out
}

/// (ratio to white noise, excess amplitude) of the 16 px-periodic part of
/// `err` (one channel plane) over the windows, averaged.
fn lattice(err: &[f32], w: usize, wins: &[&Window]) -> (f64, f64) {
    let periods = (WINDOW / GRID_PERIOD).pow(2) as f64;
    let (mut ratio, mut excess, mut n) = (0.0f64, 0.0f64, 0.0f64);
    for win in wins {
        let mut fold = [0.0f64; GRID_PERIOD * GRID_PERIOD];
        let (mut s, mut s2) = (0.0f64, 0.0f64);
        for y in 0..WINDOW {
            for x in 0..WINDOW {
                let v = err[(win.y + y) * w + win.x + x] as f64;
                fold[(y % GRID_PERIOD) * GRID_PERIOD + x % GRID_PERIOD] += v / periods;
                s += v;
                s2 += v * v;
            }
        }
        let count = (WINDOW * WINDOW) as f64;
        let mean = s / count;
        let total = s2 / count - mean * mean;
        let lat = fold.iter().map(|f| (f - mean).powi(2)).sum::<f64>() / fold.len() as f64;
        if total > 0.0 {
            ratio += lat * periods / total;
            excess += (lat - total / periods).max(0.0).sqrt();
            n += 1.0;
        }
    }
    (ratio / n.max(1.0), excess / n.max(1.0) * 1e4)
}

fn plane(img: &Rgb32FImage, c: usize) -> Vec<f32> {
    img.as_raw()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| p[c])
        .collect()
}

fn high_pass(p: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut low = p.to_vec();
    super::denoise_grid::box_filter(&mut low, w, h, 1, 1, 1);
    p.iter().zip(low).map(|(a, b)| a - b).collect()
}

struct Report {
    lattice_ratio: f64,
    lattice_amp: f64,
    cast: [f64; 3],
    detail: f64,
    psnr: f64,
}

/// `truth` is the clean image when there is one; for a real crop it is the
/// noisy source, and the lattice is read off the output itself.
fn measure(out: &Rgb32FImage, truth: &Rgb32FImage, synthetic: bool) -> Report {
    let (w, h) = (out.width() as usize, out.height() as usize);
    let wins = windows(truth);
    // Synthetic crops are darkened to a known level; a real crop's darkest
    // third stands in for its shadows.
    let mut dark: Vec<&Window> = if synthetic {
        wins.iter().filter(|v| v.mean < 0.02).collect()
    } else {
        let mut by_mean: Vec<&Window> = wins.iter().collect();
        by_mean.sort_by(|a, b| a.mean.total_cmp(&b.mean));
        by_mean.truncate(by_mean.len().div_ceil(3));
        by_mean
    };
    dark.sort_by(|a, b| a.texture.total_cmp(&b.texture));
    let flat: Vec<&Window> = dark.iter().take(dark.len().div_ceil(2)).copied().collect();
    let mut by_texture: Vec<&Window> = wins.iter().collect();
    by_texture.sort_by(|a, b| b.texture.total_cmp(&a.texture));
    let textured: Vec<&Window> = by_texture
        .iter()
        .take(by_texture.len().div_ceil(4))
        .copied()
        .collect();

    let (mut lr, mut la) = (0.0, 0.0);
    let mut cast = [0.0f64; 3];
    let (mut kept_num, mut kept_den) = (0.0f64, 0.0f64);
    for (c, cast_c) in cast.iter_mut().enumerate() {
        let o = plane(out, c);
        let t = plane(truth, c);
        let err: Vec<f32> = if synthetic {
            o.iter().zip(&t).map(|(a, b)| a - b).collect()
        } else {
            o.clone()
        };
        let (r, a) = lattice(&err, w, &flat);
        lr += r / 3.0;
        la += a / 3.0;

        let (mut s, mut n) = (0.0f64, 0.0f64);
        for win in &dark {
            for y in win.y..win.y + WINDOW {
                for x in win.x..win.x + WINDOW {
                    s += (o[y * w + x] - t[y * w + x]) as f64;
                    n += 1.0;
                }
            }
        }
        *cast_c = s / n.max(1.0) * 1e4;

        if synthetic {
            let (ho, ht) = (high_pass(&o, w, h), high_pass(&t, w, h));
            for win in &textured {
                for y in win.y..win.y + WINDOW {
                    for x in win.x..win.x + WINDOW {
                        let i = y * w + x;
                        kept_num += (ho[i] * ht[i]) as f64;
                        kept_den += (ht[i] * ht[i]) as f64;
                    }
                }
            }
        } else {
            let ho = high_pass(&o, w, h);
            for win in &textured {
                for y in win.y..win.y + WINDOW {
                    for x in win.x..win.x + WINDOW {
                        kept_num += (ho[y * w + x] as f64).powi(2);
                    }
                }
            }
            kept_den = 1.0;
        }
    }
    let mse = out
        .as_raw()
        .iter()
        .zip(truth.as_raw())
        .map(|(a, b)| ((a.clamp(0.0, 1.0) - b.clamp(0.0, 1.0)) as f64).powi(2))
        .sum::<f64>()
        / out.as_raw().len() as f64;
    Report {
        lattice_ratio: lr,
        lattice_amp: la,
        cast,
        detail: kept_num / kept_den.max(1e-30),
        psnr: 10.0 * (1.0 / mse.max(1e-12)).log10(),
    }
}

fn run(session: &Mutex<Session>, input: &Rgb32FImage, after: bool) -> (Rgb32FImage, f32) {
    let started = Instant::now();
    let mut out = run_native_denoise(input, session, if after { AFTER } else { BEFORE }, &|_| {})
        .expect("denoise");
    if after {
        clean_nind_output(&mut out, input);
    }
    (out, started.elapsed().as_secs_f32())
}

fn print(name: &str, label: &str, r: &Report, secs: f32, synthetic: bool) {
    let detail = if synthetic {
        format!("detail kept {:.3}  PSNR {:.2} dB", r.detail, r.psnr)
    } else {
        format!("detail energy {:.4e}", r.detail)
    };
    let mean = (r.cast[0] + r.cast[1] + r.cast[2]) / 3.0;
    let colour = r.cast.iter().map(|c| (c - mean).abs()).fold(0.0, f64::max);
    println!(
        "{name:<28} {label:<6} lattice x{:.2} (+{:.2})  cast R {:+.2} G {:+.2} B {:+.2} (colour {:.2})  {detail}  {secs:.1} s",
        r.lattice_ratio, r.lattice_amp, r.cast[0], r.cast[1], r.cast[2], colour
    );
}

#[test]
#[ignore = "needs the NIND model, a runtime and local photos"]
fn nind_lattice_cast_and_detail_before_after() {
    let model = std::env::var("AG_NIND").expect("set AG_NIND");
    let session = Mutex::new(
        crate::mods::ai_session::session_builder()
            .unwrap()
            .commit_from_file(model)
            .unwrap(),
    );
    let out_dir = std::env::var("AG_OUT").ok().map(PathBuf::from);

    for png in list("AG_PNGS") {
        let name = png.file_stem().unwrap().to_string_lossy().to_string();
        let rgb = image::open(&png).unwrap().to_rgb8();
        let input = Rgb32FImage::from_fn(rgb.width(), rgb.height(), |x, y| {
            let p = rgb.get_pixel(x, y).0;
            image::Rgb(p.map(|v| srgb_to_linear(v as f32 / 255.0)))
        });
        for after in [false, true] {
            let (out, secs) = run(&session, &input, after);
            let label = if after { "after" } else { "before" };
            print(&name, label, &measure(&out, &input, false), secs, false);
            if let Some(dir) = &out_dir {
                save(&out, &dir.join(format!("{name}-{label}.png")));
            }
        }
    }

    let (cw, ch) = (1536u32, 1152u32);
    for raw in list("AG_RAWS") {
        let name = raw.file_stem().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(&raw).unwrap();
        let path = raw.to_string_lossy();
        let img = crate::image_loader::load_base_image_from_bytes(
            &bytes,
            &path,
            false,
            &AppSettings::default(),
            None,
        )
        .unwrap()
        .to_rgb32f();
        let (lo, hi) = img
            .as_raw()
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        println!(
            "{name}: decoded {}x{}, values {lo:.4}..{hi:.4}",
            img.width(),
            img.height()
        );
        let (x0, y0) = ((img.width() - cw) / 2, (img.height() - ch) / 2);
        // A quarter of the exposure, so most of the crop is shadow.
        let clean = Rgb32FImage::from_fn(cw, ch, |x, y| {
            image::Rgb(
                img.get_pixel(x0 + x, y0 + y)
                    .0
                    .map(|v| v.clamp(0.0, 1.0) * 0.25),
            )
        });
        let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
        let noisy = Rgb32FImage::from_fn(cw, ch, |x, y| {
            let p = clean.get_pixel(x, y).0;
            image::Rgb(p.map(|v| v + (0.004 * v + 1.6e-5).sqrt() * noise.gauss()))
        });
        let r = measure(&noisy, &clean, true);
        print(&name, "noisy", &r, 0.0, true);
        for after in [false, true] {
            let (out, secs) = run(&session, &noisy, after);
            let label = if after { "after" } else { "before" };
            print(&name, label, &measure(&out, &clean, true), secs, true);
            if let Some(dir) = &out_dir {
                save(&out, &dir.join(format!("{name}-{label}.png")));
            }
        }
    }
}

fn save(img: &Rgb32FImage, path: &std::path::Path) {
    let rgb = image::RgbImage::from_fn(img.width(), img.height(), |x, y| {
        image::Rgb(img.get_pixel(x, y).0.map(|v| {
            let v = v.clamp(0.0, 1.0);
            let s = if v <= 0.0031308 {
                12.92 * v
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            (s * 255.0).round() as u8
        }))
    });
    rgb.save(path).unwrap();
}
