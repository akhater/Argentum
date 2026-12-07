//! A photo onto the GPU as the half-float RGBA texture every render reads,
//! a strip of rows at a time.
//!
//! RapidRAW 83c62cb7: src-tauri/src/render/gpu/compute.rs `upload_image` -
//! the source is converted and written in strips of about 16 MB instead of
//! one half-float copy of the whole photo (8 bytes a pixel: 192 MB at 24 MP,
//! 800 MB at 100 MP) handed to `create_texture_with_data`, which also staged
//! all of it at once. Each strip is submitted on its own, so the queue can
//! release its staging memory as the GPU takes it.
//!
//! Values are `gpu_processing::to_rgba_f16`'s, texel for texel: the same
//! `f16::from_f32` of the same f32 samples, alpha 1 where the photo has none.
//! Ours: the conversion is a function of its own so it can be held to that
//! without a GPU, and every upload of a full photo (the preview and 8-bit
//! export input, the 16-bit export, Capture sharpening before enlarging)
//! goes through this one.

use half::f16;
use image::{DynamicImage, GenericImageView};
use rayon::prelude::*;

/// RapidRAW 83c62cb7's strip size: about 16 MB of half floats a strip.
pub const STRIP_BYTES: usize = 16 << 20;

const BYTES_PER_TEXEL: usize = 4 * std::mem::size_of::<f16>();

/// Rows of `width` texels that fit in `strip_bytes`, at least one, at most
/// the photo's height.
fn strip_rows(width: u32, height: u32, strip_bytes: usize) -> u32 {
    let per_row = (width as usize * BYTES_PER_TEXEL).max(1);
    (strip_bytes / per_row).clamp(1, height.max(1) as usize) as u32
}

/// `rows` rows of `image` from row `y`, as half-float RGBA into `out`
/// (exactly `width * rows * 4` long).
fn convert_rows(image: &DynamicImage, y: u32, rows: u32, out: &mut [f16]) {
    let width = image.width() as usize;
    let start = y as usize * width;
    let end = start + rows as usize * width;
    let fill = |src: &[f32], channels: usize, out: &mut [f16]| {
        out.par_chunks_exact_mut(width * 4)
            .zip(src.par_chunks_exact(width * channels))
            .for_each(|(dst, row)| {
                for (texel, px) in dst
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(row.chunks_exact(channels))
                {
                    texel[0] = f16::from_f32(px[0]);
                    texel[1] = f16::from_f32(px[1]);
                    texel[2] = f16::from_f32(px[2]);
                    texel[3] = if channels == 4 {
                        f16::from_f32(px[3])
                    } else {
                        f16::ONE
                    };
                }
            });
    };
    match image {
        DynamicImage::ImageRgb32F(buffer) => fill(&buffer.as_raw()[start * 3..end * 3], 3, out),
        DynamicImage::ImageRgba32F(buffer) => fill(&buffer.as_raw()[start * 4..end * 4], 4, out),
        other => {
            // Only these rows, in their own format, then to f32 as the whole
            // photo's `to_rgba32f` would make them.
            let part = other.crop_imm(0, y, other.width(), rows).to_rgba32f();
            fill(part.as_raw(), 4, out)
        }
    }
}

/// Every strip of `image` in turn: its first row, its row count and its
/// half-float RGBA texels. One strip's buffer, reused.
pub(crate) fn for_each_strip(
    image: &DynamicImage,
    strip_bytes: usize,
    mut write: impl FnMut(u32, u32, &[f16]),
) {
    let (width, height) = image.dimensions();
    let step = strip_rows(width, height, strip_bytes);
    let mut halves = vec![f16::ZERO; width as usize * 4 * step as usize];
    for y in (0..height).step_by(step as usize) {
        let rows = step.min(height - y);
        let strip = &mut halves[..width as usize * 4 * rows as usize];
        // Its caller holds the GPU turn or the processor: off rayon's global pool
        // (mods/gpu_side_pool.rs).
        super::gpu_side_pool::install(|| convert_rows(image, y, rows, strip));
        write(y, rows, strip);
    }
}

/// `image` as an `Rgba16Float` texture with `usage` (plus `COPY_DST`).
pub fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &DynamicImage,
    label: &str,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    upload_in_strips(device, queue, image, label, usage, STRIP_BYTES)
}

fn upload_in_strips(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &DynamicImage,
    label: &str,
    usage: wgpu::TextureUsages,
    strip_bytes: usize,
) -> wgpu::Texture {
    let (width, height) = image.dimensions();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: usage | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    // RapidRAW 83c62cb7: src-tauri/src/render/gpu/compute.rs - one write and
    // one submit a strip.
    for_each_strip(image, strip_bytes, |y, rows, strip| {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(strip),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * BYTES_PER_TEXEL as u32),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([]);
    });
    texture
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::mem_probe::peak_bytes;
    use image::{ImageBuffer, Rgb32FImage, Rgba, Rgba32FImage};

    /// What the probe and a strip's bookkeeping may add (rayon's per-call
    /// structures, the closure's captures).
    const MARGIN: usize = 256 << 10;

    fn photos(w: u32, h: u32) -> Vec<DynamicImage> {
        let f = |x: u32, y: u32, c: u32| {
            // Over 1 and below 0 too: a render input is not clamped.
            ((x * 7 + y * 13 + c * 31) % 1000) as f32 / 400.0 - 0.5
        };
        vec![
            DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(w, h, |x, y| {
                image::Rgb([f(x, y, 0), f(x, y, 1), f(x, y, 2)])
            })),
            DynamicImage::ImageRgba32F(Rgba32FImage::from_fn(w, h, |x, y| {
                Rgba([f(x, y, 0), f(x, y, 1), f(x, y, 2), f(x, y, 3)])
            })),
            DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
                image::Rgb([(x * 3) as u8, (y * 5) as u8, (x ^ y) as u8])
            })),
            DynamicImage::ImageRgba16(ImageBuffer::from_fn(w, h, |x, y| {
                Rgba([(x * 300) as u16, (y * 500) as u16, (x * y) as u16, 40000])
            })),
        ]
    }

    /// Converting for an upload goes on while every worker of rayon's global pool waits on a
    /// lock, as batch thumbnails do on the GPU turn: the caller holds the turn or the processor
    /// (mods/gpu_side_pool.rs).
    #[test]
    fn converts_while_the_global_pool_waits() {
        let photo = photos(64, 48).remove(0);
        let three_rows = 64 * BYTES_PER_TEXEL * 3;
        assert!(
            super::super::gpu_side_pool::tests::finishes_while_the_global_pool_waits(move || {
                for_each_strip(&photo, three_rows, |_, _, _| {})
            })
        );
    }

    /// Strips of 3 rows, the last one short: the same texels as the whole
    /// photo converted at once, in every format a photo arrives in.
    #[test]
    fn strips_carry_the_texels_of_the_whole_photo() {
        let (w, h) = (37, 11);
        for photo in photos(w, h) {
            let mut joined = Vec::new();
            let mut starts = Vec::new();
            for_each_strip(
                &photo,
                w as usize * BYTES_PER_TEXEL * 3,
                |y, rows, strip| {
                    starts.push((y, rows));
                    joined.extend_from_slice(strip);
                },
            );
            assert_eq!(starts, [(0, 3), (3, 3), (6, 3), (9, 2)]);
            let whole = crate::gpu_processing::to_rgba_f16(&photo);
            assert_eq!(
                bytemuck::cast_slice::<f16, u16>(&joined),
                bytemuck::cast_slice::<f16, u16>(&whole),
                "{:?}",
                photo.color()
            );
        }
    }

    #[test]
    fn a_strip_is_at_least_one_row_and_at_most_the_photo() {
        assert_eq!(strip_rows(1 << 22, 10, STRIP_BYTES), 1);
        assert_eq!(strip_rows(100, 10, STRIP_BYTES), 10);
        assert_eq!(strip_rows(6000, 4000, STRIP_BYTES), 349);
    }

    /// The budget (North star 5, memory): converting a 24 MP photo for the GPU
    /// holds one strip, not a half-float copy of the photo. Measured
    /// 2026-12-03: 192 MB before (`to_rgba_f16`, the whole photo), one 16 MB
    /// strip after. Allowed: a strip, plus the margin.
    #[test]
    fn converting_a_24_mp_photo_holds_one_strip() {
        let (w, h) = (6000u32, 4000u32);
        let photo = DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(w, h, |x, _| {
            image::Rgb([x as f32 / w as f32, 0.5, 0.25])
        }));
        let (sum, peak) = peak_bytes(|| {
            let mut sum = 0u64;
            for_each_strip(&photo, STRIP_BYTES, |_, _, strip| {
                sum += strip.len() as u64;
            });
            sum
        });
        assert_eq!(sum, w as u64 * h as u64 * 4);
        eprintln!("  strips of a {w}x{h} photo: {peak} bytes at the peak");
        assert!(
            peak <= STRIP_BYTES + MARGIN,
            "{peak} bytes held to convert, allowed {}",
            STRIP_BYTES + MARGIN
        );
    }

    fn read_back(ctx: &crate::image_processing::GpuContext, texture: &wgpu::Texture) -> Vec<u8> {
        let (w, h) = (texture.width(), texture.height());
        let row = w * BYTES_PER_TEXEL as u32;
        let padded =
            row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("upload readback"),
            size: (padded * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            texture.size(),
        );
        ctx.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        ctx.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the readback finishes");
        let mapped = buffer.slice(..).get_mapped_range();
        mapped
            .chunks(padded as usize)
            .flat_map(|r| &r[..row as usize])
            .copied()
            .collect()
    }

    /// The texture the strips make, read back from the GPU, is the one the
    /// whole-photo upload made: several strips with a short last one, and
    /// one strip of the real size.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_strip_upload_is_the_whole_upload() {
        let Some(ctx) = crate::mods::capture_bake::test_device() else {
            panic!("no wgpu adapter - this test cannot tell you anything on this machine");
        };
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        for photo in photos(301, 67) {
            let whole = crate::gpu_processing::to_rgba_f16(&photo);
            for strip_bytes in [301 * BYTES_PER_TEXEL * 5, STRIP_BYTES] {
                let texture = upload_in_strips(
                    &ctx.device,
                    &ctx.queue,
                    &photo,
                    "strip test",
                    usage,
                    strip_bytes,
                );
                assert_eq!(
                    read_back(&ctx, &texture),
                    bytemuck::cast_slice::<f16, u8>(&whole),
                    "{:?} in strips of {strip_bytes} bytes",
                    photo.color()
                );
            }
        }
    }
}
