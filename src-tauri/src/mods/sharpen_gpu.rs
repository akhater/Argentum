//! The GPU passes behind `sharpen.rs`. Ours.
//!
//! Takes the texture RapidRAW's shader is about to read, and returns a
//! sharpened copy of it - or `None` when there is nothing to do, in which case
//! their texture is used exactly as it was.
//!
//! TILES
//!
//! The image is walked in 1024 px tiles with a 64 px border, and every scratch
//! buffer is one bordered tile. RawTherapee does the same with 32 px tiles and
//! a border of 5 to 8, because Richardson-Lucy converges locally: twenty
//! iterations of a sigma-1 kernel do not carry an edge's influence anywhere
//! near 64 px. Tiling keeps the scratch at 32 MB whether the photo is 2 MP or
//! 100 MP; only the output is full size, and that is the texture their shader
//! would otherwise have read.
//!
//! WHEN IT RUNS
//!
//! Only when its inputs change. The result is kept with everything that went
//! into it - the picture, the settings, the scale - and handed back as is
//! while those match, so dragging Exposure costs nothing here. Dragging a
//! sharpening slider recomputes, and while their render has a region of
//! interest (zoomed in, mid-drag) only that region and a margin is sharpened;
//! the rest is copied across untouched.
//!
//! Zoomed in, the editor alternates between two pictures: a smaller copy of
//! the photo while something moves, and the photo itself once it stops. Two
//! results are kept, one of each, so neither undoes the other. And the kept
//! result remembers which part of it is sharpened: panning sharpens only the
//! strip that comes into view, not the whole view again every frame - which
//! made dragging the photo around at 100% several times slower.
//!
//! ON OPENGL
//!
//! RapidRAW offers OpenGL as a processing backend, and falls back to it on
//! its own after a crash during start-up. Two things differ there, both found
//! on a test machine on 2026-10-10:
//!
//! - A texture with one layer cannot be viewed as an array, so every layered
//!   texture here has at least two (their mask array does the same).
//! - The GL context is one lock for the whole device, and wgpu panics in any
//!   thread that waits more than a second for it - "Could not lock adapter
//!   context. This is most-likely a deadlock." A blocking poll holds it until
//!   the GPU is done, so seconds of deconvolution queued at once meant the next
//!   thread to want the context crashed, and with it their preview worker.
//!   On GL the work goes in small submissions, each waited for without the
//!   lock held for long (`wait_briefly`), so nobody waits behind more than one.
//!
//! WHICH TEXTURE IT WRITES
//!
//! `Target::Kept` reuses one texture between calls. That is only safe where
//! calls cannot overlap - inside `process_and_get_dynamic_image`, which holds
//! RapidRAW's processor lock for the whole render. Anything outside that lock
//! (the 16-bit export) asks for `Target::Fresh`, and gets a texture of its own
//! that dies with the render.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};

use super::sharpen::{FLAG_ITER_CHECK, MAX_LOCAL, Params};
use crate::image_processing::GpuContext;

const TILE: u32 = 1024;
const BORDER: u32 = 64;
const EXT: u32 = TILE + 2 * BORDER;
const STOP_BLOCK: u32 = 32;
const WORKGROUP: u32 = 16;

/// Their render reads up to 128 px past its region of interest (their
/// TILE_OVERLAP). Sharpening that far, plus a little, keeps every texel they
/// read a sharpened one.
const REGION_MARGIN: u32 = 160;

/// Below this sigma, in render pixels, a gaussian is a delta function to the
/// eye: capture sharpening at fit-to-screen. Skipped rather than computed.
const MIN_SIGMA: f32 = 0.25;

/// RawTherapee's clip mask level, 0.95 of white.
const CLIP_LEVEL: f32 = 0.95;

// Flags the shader reads. Matches the constants at the top of sharpen.wgsl.
const FLAG_CAPTURE: u32 = 1;
const FLAG_USM: u32 = 2;
const FLAG_MASK_VIEW: u32 = 4;
const FLAG_ITER: u32 = 8;
const FLAG_MASK: u32 = 16;
const FLAG_USM_MASK: u32 = 32;
const FLAG_CLIP: u32 = 64;
const FLAG_LAYER_MASK: u32 = 128;
/// Ours alone, never read by the shader: some photo mask has a Sharpen of
/// its own to run.
const FLAG_LOCAL: u32 = 256;

/// `Params` in sharpen.wgsl, field for field.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default, Debug, PartialEq)]
struct Uniform {
    img_w: u32,
    img_h: u32,
    origin_x: i32,
    origin_y: i32,
    ext_w: u32,
    ext_h: u32,
    inner_x0: u32,
    inner_y0: u32,
    inner_w: u32,
    inner_h: u32,
    flags: u32,
    is_raw: u32,
    contrast: f32,
    mask_sigma: f32,
    cap_sigma: f32,
    cap_slope: f32,
    cap_amount: f32,
    usm_sigma: f32,
    usm_amount: f32,
    usm_threshold: f32,
    centre_x: f32,
    centre_y: f32,
    clip: f32,
    usm_contrast: f32,
    layer: i32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

/// One of RapidRAW's mask bitmaps, as a render carries them.
pub type MaskBitmap = image::ImageBuffer<image::Luma<u8>, Vec<u8>>;

/// One request to sharpen a texture.
pub struct Job<'a> {
    pub src: &'a wgpu::TextureView,
    /// What the pixels in `src` are, as the caller knows them: the same
    /// number means the same picture whichever texture holds it. 0 is
    /// unknown, and is never reused.
    pub source: u64,
    /// Which photo, at whatever size the render is: the drag preview and the
    /// still one share it. Kept results of any other are dropped.
    pub family: u64,
    pub width: u32,
    pub height: u32,
    pub is_raw: bool,
    pub params: Params,
    /// Capture's contrast threshold, 0..1, already resolved from auto. 0
    /// sharpens everywhere.
    pub contrast: f32,
    /// The manual sharpen's: the same number unless it has its own mask.
    pub usm_contrast: f32,
    /// Each photo mask's own, indexed as `params.local` is.
    pub local_contrast: [f32; MAX_LOCAL],
    /// Render pixels per full-resolution pixel.
    pub px_scale: f32,
    /// Show a mask instead of sharpening.
    pub mask_view: MaskView,
    /// RapidRAW's mask bitmaps for this render, indexed as `params.local` is.
    pub masks: &'a [std::sync::Arc<MaskBitmap>],
    /// Their region of interest, in render pixels: x, y, width, height.
    pub region: Option<[u32; 4]>,
}

#[derive(Clone, Copy)]
pub enum Target {
    Kept,
    Fresh,
}

/// Which mask the eye is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MaskView {
    Off,
    Capture,
    Sharpen,
    /// A photo mask's own, by its index in `params.local`.
    Local(usize),
}

/// What is going to run, worked out before anything touches the GPU.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Plan {
    flags: u32,
    iterations: u32,
    /// The first mask's threshold: capture's, or the manual sharpen's when
    /// capture is not running.
    contrast: f32,
    usm_contrast: f32,
    mask_sigma: f32,
    cap_sigma: f32,
    cap_slope: f32,
    cap_amount: f32,
    usm_sigma: f32,
    usm_amount: f32,
    usm_threshold: f32,
    /// The masks with a Sharpen of their own and their pixels, hashed: a
    /// brush stroke changes the result without changing any setting.
    local_key: u64,
    /// x0, y0, x1, y1 of the area to sharpen, render pixels.
    area: [u32; 4],
}

impl Plan {
    /// The same work, wherever in the picture it is done.
    fn same_work(&self, other: &Plan) -> bool {
        Plan {
            area: other.area,
            ..*self
        } == *other
    }
}

/// What of `area` is not sharpened yet, given that `done` is, as at most four
/// rectangles, and what is sharpened once they are. When taking `area` in
/// would cost more than redoing it, `area` alone is done again: the result
/// is correct either way, since everything outside `done` is the source as it
/// was or sharpened with these same settings.
fn missing(done: [u32; 4], area: [u32; 4]) -> (Vec<[u32; 4]>, [u32; 4]) {
    let b = [
        done[0].min(area[0]),
        done[1].min(area[1]),
        done[2].max(area[2]),
        done[3].max(area[3]),
    ];
    let mut todo = Vec::new();
    if b[1] < done[1] {
        todo.push([b[0], b[1], b[2], done[1]]);
    }
    if done[3] < b[3] {
        todo.push([b[0], done[3], b[2], b[3]]);
    }
    if b[0] < done[0] {
        todo.push([b[0], done[1], done[0], done[3]]);
    }
    if done[2] < b[2] {
        todo.push([done[2], done[1], b[2], done[3]]);
    }
    let size = |r: &[u32; 4]| u64::from(r[2] - r[0]) * u64::from(r[3] - r[1]);
    if todo.iter().map(size).sum::<u64>() > size(&area) {
        (vec![area], area)
    } else {
        (todo, b)
    }
}

/// Whether anything would run - asked before the contrast threshold is
/// measured, since that is a pass over the whole photo.
pub fn needs_work(
    params: &Params,
    width: u32,
    height: u32,
    px_scale: f32,
    mask_view: MaskView,
) -> bool {
    let none = [0.0; MAX_LOCAL];
    plan_for(
        params, width, height, px_scale, mask_view, 0.0, 0.0, &none, None,
    )
    .is_some()
}

fn plan(job: &Job) -> Option<Plan> {
    plan_for(
        &job.params,
        job.width,
        job.height,
        job.px_scale,
        job.mask_view,
        job.contrast,
        job.usm_contrast,
        &job.local_contrast,
        job.region,
    )
    .map(|mut plan| {
        plan.local_key = local_key(&local_layers(job));
        plan
    })
}

/// A photo mask's own Sharpen, as the passes run it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Layer {
    amount: f32,
    /// Render pixels.
    sigma: f32,
    threshold: f32,
    /// 0..1; 0 for no contrast mask, which softening never has.
    contrast: f32,
}

/// Whether mask k's own Sharpen does anything at this scale.
fn runs(p: &Params, k: usize, s: f32) -> bool {
    p.local[k] != 0.0 && p.local_radius[k] * s >= MIN_SIGMA
}

/// The masks whose own Sharpen runs - or the one whose mask is on show - with
/// their bitmap, skipping any whose bitmap is missing or not this render's
/// size, which would mean the indices no longer line up with theirs.
fn local_layers<'a>(job: &'a Job) -> Vec<(&'a MaskBitmap, Layer)> {
    let p = &job.params;
    let s = job.px_scale.clamp(1.0e-3, 1.0);
    (0..MAX_LOCAL)
        .filter(|&k| match job.mask_view {
            MaskView::Off => runs(p, k, s),
            MaskView::Local(shown) => k == shown,
            _ => false,
        })
        .filter_map(|k| {
            let bitmap = &**job.masks.get(k)?;
            let layer = Layer {
                amount: p.local[k],
                sigma: p.local_radius[k] * s,
                threshold: p.local_threshold[k],
                contrast: if p.local[k] < 0.0 {
                    0.0
                } else {
                    job.local_contrast[k]
                },
            };
            (bitmap.width() == job.width && bitmap.height() == job.height)
                .then_some((bitmap, layer))
        })
        .collect()
}

/// Every pixel of every such mask, read at close to memory speed. It runs on
/// every render, kept or not, and SipHash over five masks of a 32 MP photo
/// took a tenth of a second. Four lanes of multiply-rotate: each step is a
/// bijection, so any one changed word changes the key.
fn local_key(layers: &[(&MaskBitmap, Layer)]) -> u64 {
    const K: u64 = 0x517c_c1b7_2722_0a95;
    let step = |h: u64, v: u64| (h.rotate_left(5) ^ v).wrapping_mul(K);
    let mut lanes = [1u64, 2, 3, 4];
    for (bitmap, layer) in layers {
        let raw = bitmap.as_raw();
        for v in [layer.amount, layer.sigma, layer.threshold, layer.contrast] {
            lanes[0] = step(lanes[0], u64::from(v.to_bits()));
        }
        lanes[1] = step(lanes[1], raw.len() as u64);
        let (blocks, rest) = raw.as_chunks::<32>();
        for block in blocks {
            for (lane, word) in lanes.iter_mut().zip(block.as_chunks::<8>().0) {
                *lane = step(*lane, u64::from_le_bytes(*word));
            }
        }
        for &byte in rest {
            lanes[0] = step(lanes[0], u64::from(byte));
        }
    }
    lanes.iter().fold(0, |h, &lane| step(h, lane))
}

#[allow(clippy::too_many_arguments)]
fn plan_for(
    p: &Params,
    width: u32,
    height: u32,
    px_scale: f32,
    mask_view: MaskView,
    contrast: f32,
    usm_contrast: f32,
    local_contrast: &[f32; MAX_LOCAL],
    region: Option<[u32; 4]>,
) -> Option<Plan> {
    let showing = mask_view != MaskView::Off;
    let s = px_scale.clamp(1.0e-3, 1.0);
    let (w, h) = (width as f32, height as f32);

    // RawTherapee's corner boost: the radius at the corners is
    // min(2, radius + boost), reached linearly from the centre.
    let cap_sigma = p.capture_radius * s;
    let corner_sigma = (p.capture_radius + p.capture_corner).min(2.0) * s;
    let corner_distance = ((w * 0.5).powi(2) + (h * 0.5).powi(2)).sqrt().max(1.0);
    let cap_slope = (corner_sigma - cap_sigma) / corner_distance;
    let capture = !showing && p.capture_on() && cap_sigma.max(corner_sigma) >= MIN_SIGMA;

    let usm_sigma = p.usm_radius * s;
    let usm = !showing && p.usm_on() && usm_sigma >= MIN_SIGMA;
    // Each photo mask's own Sharpen is an unsharp mask of its own, whatever
    // the main card says.
    let local = !showing && (0..MAX_LOCAL).any(|k| runs(p, k, s));

    if !capture && !usm && !local && !showing {
        return None;
    }

    // The mask the first passes build: capture's, with its clip guard, unless
    // the manual sharpen is all that runs or its mask is the one on show. A
    // photo mask builds its own, later.
    let (first, clip) = match mask_view {
        MaskView::Capture => (contrast, true),
        MaskView::Sharpen => (usm_contrast, false),
        // Softening has no contrast mask, so neither does its view.
        MaskView::Local(k) if p.local[k] < 0.0 => (0.0, false),
        MaskView::Local(k) => (local_contrast[k], false),
        MaskView::Off if capture => (contrast, true),
        MaskView::Off if usm => (usm_contrast, false),
        MaskView::Off => (0.0, false),
    };

    let mut flags = 0;
    if capture {
        flags |= FLAG_CAPTURE;
        if p.flags & FLAG_ITER_CHECK != 0 {
            flags |= FLAG_ITER;
        }
    }
    if usm {
        flags |= FLAG_USM;
    }
    if local {
        flags |= FLAG_LOCAL;
    }
    if showing {
        flags |= FLAG_MASK_VIEW;
    }
    if first > 0.0 {
        flags |= FLAG_MASK;
        if clip {
            flags |= FLAG_CLIP;
        }
    }
    // Both run and the manual sharpen has a different mask: build it once
    // capture is done with capture's.
    if capture && usm && usm_contrast != contrast {
        flags |= FLAG_USM_MASK;
    }

    let area = match region {
        Some([x, y, rw, rh]) => [
            x.saturating_sub(REGION_MARGIN),
            y.saturating_sub(REGION_MARGIN),
            (x + rw + REGION_MARGIN).min(width),
            (y + rh + REGION_MARGIN).min(height),
        ],
        None => [0, 0, width, height],
    };
    if area[2] <= area[0] || area[3] <= area[1] {
        return None;
    }

    Some(Plan {
        flags,
        iterations: if capture {
            p.capture_iterations.clamp(1, 100)
        } else {
            0
        },
        contrast: first,
        usm_contrast,
        // RawTherapee blurs its mask with sigma 2, at full resolution.
        mask_sigma: (2.0 * s).max(0.3),
        cap_sigma,
        cap_slope,
        cap_amount: p.capture_amount,
        usm_sigma,
        usm_amount: p.usm_amount,
        usm_threshold: p.usm_threshold,
        local_key: 0,
        area,
    })
}

struct Pipelines {
    prep: wgpu::ComputePipeline,
    usm_mask_prep: wgpu::ComputePipeline,
    mask_h: wgpu::ComputePipeline,
    mask_v: wgpu::ComputePipeline,
    tick: wgpu::ComputePipeline,
    rl_blur_est_h: wgpu::ComputePipeline,
    rl_ratio_v: wgpu::ComputePipeline,
    rl_blur_ratio_h: wgpu::ComputePipeline,
    rl_update_v: wgpu::ComputePipeline,
    capture_mix: wgpu::ComputePipeline,
    usm_prep: wgpu::ComputePipeline,
    usm_h: wgpu::ComputePipeline,
    usm_v: wgpu::ComputePipeline,
    compose: wgpu::ComputePipeline,
    passthrough: wgpu::ComputePipeline,
}

/// Everything the passes need, made once per device.
struct Engine {
    device: Arc<wgpu::Device>,
    /// OpenGL: small submissions, waited for without holding its context.
    gl: bool,
    layout: wgpu::BindGroupLayout,
    pipelines: Pipelines,
    uniform: wgpu::Buffer,
    scratch: [wgpu::Buffer; 5],
    stopped: wgpu::Buffer,
    /// The iteration under way, then each block's stop as it began.
    progress: wgpu::Buffer,
    /// Bound when no mask has a Sharpen of its own.
    no_masks: wgpu::TextureView,
    /// Oldest first, at most `KEEP`.
    kept: Vec<Kept>,
}

/// The drag preview, the still one, and the mask while it is on show.
const KEEP: usize = 3;

/// The masks with a Sharpen of their own as one texture, and each layer's
/// settings with the box its pixels are in - kept with a result, so panning
/// does not upload them again.
#[derive(Default)]
struct Local {
    masks: Option<wgpu::TextureView>,
    layers: Vec<(Layer, [u32; 4])>,
}

/// x0, y0, x1, y1 of a mask's pixels that are not zero. Nothing intersects
/// it when there are none.
fn extent(bitmap: &MaskBitmap) -> [u32; 4] {
    let mut b = [u32::MAX, u32::MAX, 0, 0];
    for (y, row) in bitmap
        .as_raw()
        .chunks_exact(bitmap.width() as usize)
        .enumerate()
    {
        if let (Some(x0), Some(x1)) = (
            row.iter().position(|&v| v != 0),
            row.iter().rposition(|&v| v != 0),
        ) {
            b = [
                b[0].min(x0 as u32),
                b[1].min(y as u32),
                b[2].max(x1 as u32 + 1),
                y as u32 + 1,
            ];
        }
    }
    b
}

/// The last result, and what it was made from.
///
/// Keyed by the picture rather than by their texture. Their thumbnail
/// renders replace the texture with one of their own and the preview builds
/// it again from the same pixels, after every edit - and keying on the
/// texture made each of those redo a whole photo's deconvolution, seconds at
/// 100%. Holding no reference to their texture also lets it go when they do.
struct Kept {
    family: u64,
    source: u64,
    size: (u32, u32),
    is_raw: bool,
    plan: Plan,
    /// The part of `view` that is sharpened; the rest is the source as it
    /// was, or sharpened with the same settings earlier.
    done: [u32; 4],
    local: Local,
    view: wgpu::TextureView,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

/// Every write into a result, counted. A texture `run` handed back holds the
/// same pixels for as long as this has not moved: RapidRAW's blurs, which
/// read it, are kept between renders on that (`BlurSource`, gpu_processing.rs).
static WRITES: AtomicU64 = AtomicU64::new(0);

/// How many writes into a result there have been, ever.
pub fn writes() -> u64 {
    WRITES.load(Ordering::Acquire)
}

pub const SHADER: &str = include_str!("../shaders/sharpen.wgsl");

impl Engine {
    fn new(device: &Arc<wgpu::Device>) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Argentum Sharpen Shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let storage = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Argentum Sharpen BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<Uniform>() as u64
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                storage(3),
                storage(4),
                storage(5),
                storage(6),
                storage(7),
                storage(8),
                storage(9),
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Argentum Sharpen Layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipelines = Pipelines {
            prep: pipeline("prep"),
            usm_mask_prep: pipeline("usm_mask_prep"),
            mask_h: pipeline("mask_h"),
            mask_v: pipeline("mask_v"),
            tick: pipeline("tick"),
            rl_blur_est_h: pipeline("rl_blur_est_h"),
            rl_ratio_v: pipeline("rl_ratio_v"),
            rl_blur_ratio_h: pipeline("rl_blur_ratio_h"),
            rl_update_v: pipeline("rl_update_v"),
            capture_mix: pipeline("capture_mix"),
            usm_prep: pipeline("usm_prep"),
            usm_h: pipeline("usm_h"),
            usm_v: pipeline("usm_v"),
            compose: pipeline("compose"),
            passthrough: pipeline("passthrough"),
        };

        let buffer = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let plane = (EXT as u64) * (EXT as u64) * 4;
        let rw = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let blocks = (EXT.div_ceil(STOP_BLOCK) as u64).pow(2) * 4;

        Engine {
            device: Arc::clone(device),
            gl: device.adapter_info().backend == wgpu::Backend::Gl,
            layout,
            pipelines,
            uniform: buffer(
                "Argentum Sharpen Params",
                std::mem::size_of::<Uniform>() as u64,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ),
            scratch: [
                buffer("Argentum Sharpen Y0", plane, rw),
                buffer("Argentum Sharpen Estimate", plane, rw),
                buffer("Argentum Sharpen Tmp", plane, rw),
                buffer("Argentum Sharpen Aux", plane, rw),
                buffer("Argentum Sharpen Blend", plane, rw),
            ],
            stopped: buffer("Argentum Sharpen Stopped", blocks, rw),
            progress: buffer("Argentum Sharpen Progress", 4 + blocks, rw),
            no_masks: device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("Argentum Sharpen No Masks"),
                    // Two: on OpenGL a one-layer texture is not an array.
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 2,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                }),
            kept: Vec::new(),
        }
    }

    /// The masks with a Sharpen of their own, as one layered texture, and
    /// each one's settings in the order of its layer.
    fn local_masks(&self, queue: &wgpu::Queue, job: &Job) -> Local {
        let layers = local_layers(job);
        if layers.is_empty() {
            return Local::default();
        }
        let mut data = Vec::with_capacity(layers.len() * (job.width * job.height) as usize);
        for (bitmap, _) in &layers {
            data.extend_from_slice(bitmap.as_raw());
        }
        // Never one layer: on OpenGL that is a plain texture, not an array.
        // The extra layer is blank and no pass is given its index.
        let depth = layers.len().max(2);
        data.resize(depth * (job.width * job.height) as usize, 0);
        use wgpu::util::DeviceExt;
        let texture = self.device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("Argentum Sharpen Masks"),
                size: wgpu::Extent3d {
                    width: job.width,
                    height: job.height,
                    depth_or_array_layers: depth as u32,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        Local {
            masks: Some(view),
            layers: layers
                .iter()
                .map(|(bitmap, layer)| (*layer, extent(bitmap)))
                .collect(),
        }
    }

    fn output(&self, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Argentum Sharpened Input"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            // COPY_SRC so it can be read back: by the tests, and by
            // capture_bake, which sharpens a photo before it is enlarged.
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    /// Sharpen `areas` of the picture into `dst`, after copying the whole
    /// source across first when `fill` - when `dst` is new or holds other
    /// settings' work, and not all of it is about to be sharpened.
    #[allow(clippy::too_many_arguments)]
    fn encode(
        &self,
        queue: &wgpu::Queue,
        job: &Job,
        plan: &Plan,
        dst: &wgpu::TextureView,
        local: &Local,
        areas: &[[u32; 4]],
        fill: bool,
    ) {
        WRITES.fetch_add(1, Ordering::AcqRel);
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: self.uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(job.src),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(dst),
            },
        ];
        for (i, buffer) in self.scratch.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: 3 + i as u32,
                resource: buffer.as_entire_binding(),
            });
        }
        entries.push(wgpu::BindGroupEntry {
            binding: 8,
            resource: self.stopped.as_entire_binding(),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 9,
            resource: self.progress.as_entire_binding(),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 10,
            resource: wgpu::BindingResource::TextureView(
                local.masks.as_ref().unwrap_or(&self.no_masks),
            ),
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Argentum Sharpen BG"),
            layout: &self.layout,
            entries: &entries,
        });

        let base = Uniform {
            img_w: job.width,
            img_h: job.height,
            flags: plan.flags,
            is_raw: u32::from(job.is_raw),
            contrast: plan.contrast,
            usm_contrast: plan.usm_contrast,
            mask_sigma: plan.mask_sigma,
            cap_sigma: plan.cap_sigma,
            cap_slope: plan.cap_slope,
            cap_amount: plan.cap_amount,
            usm_sigma: plan.usm_sigma,
            usm_amount: plan.usm_amount,
            usm_threshold: plan.usm_threshold,
            centre_x: job.width as f32 * 0.5,
            centre_y: job.height as f32 * 0.5,
            clip: if job.is_raw { CLIP_LEVEL } else { 1.0e30 },
            // A photo mask's own on show: its one layer, for compose.
            layer: match (job.mask_view, &local.masks) {
                (MaskView::Local(_), Some(_)) => 0,
                _ => -1,
            },
            ..Default::default()
        };

        if fill {
            // Only part of the picture is sharpened: the rest has to be there,
            // unchanged, for their passes to read.
            queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&base));
            let mut encoder = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_bind_group(0, &bind_group, &[]);
                pass.set_pipeline(&self.pipelines.passthrough);
                pass.dispatch_workgroups(
                    job.width.div_ceil(WORKGROUP),
                    job.height.div_ceil(WORKGROUP),
                    1,
                );
            }
            let index = queue.submit(Some(encoder.finish()));
            if self.gl {
                wait_briefly(&self.device, index);
            }
        }

        for &[ax0, ay0, ax1, ay1] in areas {
            let mut ty = ay0;
            while ty < ay1 {
                let th = TILE.min(ay1 - ty);
                let mut tx = ax0;
                while tx < ax1 {
                    let tw = TILE.min(ax1 - tx);
                    let ex0 = tx.saturating_sub(BORDER);
                    let ey0 = ty.saturating_sub(BORDER);
                    let ex1 = (tx + tw + BORDER).min(job.width);
                    let ey1 = (ty + th + BORDER).min(job.height);
                    let uniform = Uniform {
                        origin_x: ex0 as i32,
                        origin_y: ey0 as i32,
                        ext_w: ex1 - ex0,
                        ext_h: ey1 - ey0,
                        inner_x0: tx - ex0,
                        inner_y0: ty - ey0,
                        inner_w: tw,
                        inner_h: th,
                        ..base
                    };
                    self.tile(queue, &bind_group, &uniform, plan, &local.layers);
                    tx += TILE;
                }
                ty += TILE;
            }
        }
    }

    /// `Target::Kept`: hand back a kept result, take in what panning brought
    /// into view, or make a new one.
    ///
    /// A kept texture is never being read while this writes it: the caller
    /// holds RapidRAW's processor lock for the whole render.
    fn keep(&mut self, queue: &wgpu::Queue, job: &Job, plan: Plan) -> wgpu::TextureView {
        // A mask on show is kept beside the sharpened result rather than in
        // its place, so turning the eye off hands that back instead of
        // redoing every iteration; the mask itself is a few passes, and goes
        // as soon as it is off. Another photo's results go now, not when they
        // would be evicted: each is a full-size texture.
        let showing = |plan: &Plan| plan.flags & FLAG_MASK_VIEW != 0;
        let on_show = showing(&plan);
        self.kept
            .retain(|k| k.family == job.family && (on_show || !showing(&k.plan)));
        let size = (job.width, job.height);
        let whole = plan.area == [0, 0, job.width, job.height];
        let same_role = |k: &Kept| k.size == size && showing(&k.plan) == on_show;

        let found = self.kept.iter().position(|k| {
            job.source != 0 && k.source == job.source && k.is_raw == job.is_raw && same_role(k)
        });
        if let Some(i) = found {
            let mut kept = self.kept.remove(i);
            if kept.plan.same_work(&plan) {
                let (todo, done) = missing(kept.done, plan.area);
                if !todo.is_empty() {
                    self.encode(queue, job, &plan, &kept.view, &kept.local, &todo, false);
                }
                kept.done = done;
            } else {
                kept.local = self.local_masks(queue, job);
                self.encode(
                    queue,
                    job,
                    &plan,
                    &kept.view,
                    &kept.local,
                    &[plan.area],
                    !whole,
                );
                kept.done = plan.area;
            }
            kept.plan = plan;
            let view = kept.view.clone();
            self.kept.push(kept);
            return view;
        }

        // A picture not kept: it takes the place of an older version of
        // itself - the same size and role - or of the oldest.
        let reuse = match self.kept.iter().position(same_role) {
            Some(i) => Some(self.kept.remove(i).view),
            None => {
                if self.kept.len() >= KEEP {
                    self.kept.remove(0);
                }
                None
            }
        };
        let view = reuse.unwrap_or_else(|| self.output(job.width, job.height).1);
        let local = self.local_masks(queue, job);
        self.encode(queue, job, &plan, &view, &local, &[plan.area], !whole);
        self.kept.push(Kept {
            family: job.family,
            source: job.source,
            size,
            is_raw: job.is_raw,
            plan,
            done: plan.area,
            local,
            view: view.clone(),
        });
        view
    }

    fn tile(
        &self,
        queue: &wgpu::Queue,
        bind_group: &wgpu::BindGroup,
        u: &Uniform,
        plan: &Plan,
        layers: &[(Layer, [u32; 4])],
    ) {
        let whole = (u.ext_w.div_ceil(WORKGROUP), u.ext_h.div_ceil(WORKGROUP));
        let one = (1, 1);
        let p = &self.pipelines;

        // The tile's work as steps, each a few dispatches. On Vulkan and DX12
        // they all go in one submission; on OpenGL each step is its own.
        let mut steps: Vec<Vec<(&wgpu::ComputePipeline, (u32, u32))>> = Vec::new();
        let mut first = vec![(&p.prep, whole)];
        if plan.flags & FLAG_MASK != 0 {
            first.push((&p.mask_h, whole));
            first.push((&p.mask_v, whole));
        }
        steps.push(first);
        if plan.flags & FLAG_CAPTURE != 0 {
            for _ in 0..plan.iterations {
                steps.push(vec![
                    (&p.tick, one),
                    (&p.rl_blur_est_h, whole),
                    (&p.rl_ratio_v, whole),
                    (&p.rl_blur_ratio_h, whole),
                    (&p.rl_update_v, whole),
                ]);
            }
            steps.push(vec![(&p.capture_mix, whole)]);
        }
        if plan.flags & FLAG_USM_MASK != 0 {
            // Capture is done with its mask; the manual sharpen's replaces it.
            steps.push(vec![
                (&p.usm_mask_prep, whole),
                (&p.mask_h, whole),
                (&p.mask_v, whole),
            ]);
        }
        if plan.flags & (FLAG_USM | FLAG_LOCAL) != 0 {
            steps.push(vec![(&p.usm_prep, whole)]);
        }
        if plan.flags & FLAG_USM != 0 {
            steps.push(vec![(&p.usm_h, whole), (&p.usm_v, whole)]);
        }

        // Then each photo mask's own Sharpen in turn, the same passes with
        // its own settings in the uniform - so its own submission - and only
        // in tiles its pixels reach.
        let mut segments = vec![(*u, steps)];
        if plan.flags & FLAG_LOCAL != 0 {
            // What `blend` holds by now, so a mask with the same contrast
            // threshold does not build it again.
            let mut held = if plan.flags & FLAG_USM_MASK != 0 {
                Some(plan.usm_contrast)
            } else if plan.flags & (FLAG_MASK | FLAG_CLIP) == FLAG_MASK {
                Some(plan.contrast)
            } else {
                None
            };
            let (x0, y0) = (u.origin_x as u32, u.origin_y as u32);
            let (x1, y1) = (x0 + u.ext_w, y0 + u.ext_h);
            for (i, (layer, b)) in layers.iter().enumerate() {
                if b[0] >= x1 || b[2] <= x0 || b[1] >= y1 || b[3] <= y0 {
                    continue;
                }
                let mut steps = Vec::new();
                if layer.contrast > 0.0 && held != Some(layer.contrast) {
                    steps.push(vec![
                        (&p.usm_mask_prep, whole),
                        (&p.mask_h, whole),
                        (&p.mask_v, whole),
                    ]);
                    held = Some(layer.contrast);
                }
                steps.push(vec![(&p.usm_h, whole), (&p.usm_v, whole)]);
                let own = Uniform {
                    layer: i as i32,
                    flags: u.flags
                        | if layer.contrast > 0.0 {
                            FLAG_LAYER_MASK
                        } else {
                            0
                        },
                    usm_amount: layer.amount,
                    usm_sigma: layer.sigma,
                    usm_threshold: layer.threshold,
                    usm_contrast: layer.contrast,
                    ..*u
                };
                segments.push((own, steps));
            }
        }
        if let Some((_, steps)) = segments.last_mut() {
            steps.push(vec![(&p.compose, whole)]);
        }

        let mut cleared = false;
        for (uniform, steps) in &segments {
            queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(uniform));
            // On GL a few steps at a time: twelve iterations of a tile is tens
            // of milliseconds, well inside the second GL allows another thread.
            let chunks: Vec<Vec<_>> = if self.gl {
                steps
                    .chunks(12)
                    .map(|group| group.iter().flatten().copied().collect())
                    .collect()
            } else {
                vec![steps.iter().flatten().copied().collect()]
            };
            for chunk in &chunks {
                let mut encoder =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("Argentum Sharpen Tile"),
                        });
                if !cleared {
                    encoder.clear_buffer(&self.stopped, 0, None);
                    encoder.clear_buffer(&self.progress, 0, None);
                    cleared = true;
                }
                {
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("Argentum Sharpen"),
                        timestamp_writes: None,
                    });
                    pass.set_bind_group(0, bind_group, &[]);
                    for (pipeline, groups) in chunk {
                        pass.set_pipeline(pipeline);
                        pass.dispatch_workgroups(groups.0, groups.1, 1);
                    }
                }
                let index = queue.submit(Some(encoder.finish()));
                if self.gl {
                    wait_briefly(&self.device, index);
                }
            }
        }
    }
}

/// Wait for one submission on OpenGL without holding its context long.
///
/// A blocking poll on GL keeps the one context lock until the GPU is done,
/// and every other thread that wants it panics after a second. So the wait
/// is a series of short ones - a fifth of a second at most, after which the
/// lock is let go and anyone waiting gets it - for a submission small enough
/// that the first usually finishes it.
///
/// It waits on the submission rather than polling and sleeping: on Windows a
/// sleep of half a millisecond lasts up to a timer tick, 15 ms, and a 32 MP
/// photo is hundreds of steps: seconds per render at 100%.
fn wait_briefly(device: &wgpu::Device, index: wgpu::SubmissionIndex) {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(30) {
        match device.poll(wgpu::PollType::Wait {
            submission_index: Some(index.clone()),
            timeout: Some(Duration::from_millis(200)),
        }) {
            Err(wgpu::PollError::Timeout) => continue,
            _ => return,
        }
    }
}

/// Forget everything kept, so the next run builds the engine afresh - after a
/// failure that may have left it half way through a job.
pub fn reset() {
    *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Sharpen `job.src`, or say there is nothing to do.
pub fn run(context: &GpuContext, job: &Job, target: Target) -> Option<wgpu::TextureView> {
    let mut slot = ENGINE.lock().unwrap_or_else(|e| e.into_inner());

    let Some(plan) = plan(job) else {
        // Nothing to sharpen: let go of what was kept, full-size textures.
        if let Some(engine) = slot.as_mut() {
            engine.kept.clear();
        }
        return None;
    };

    let device = &context.device;
    if slot
        .as_ref()
        .is_none_or(|e| !Arc::ptr_eq(&e.device, device))
    {
        *slot = Some(Engine::new(device));
    }
    let engine = slot.as_mut()?;

    let started = Instant::now();
    let view = match target {
        Target::Kept => engine.keep(&context.queue, job, plan),
        Target::Fresh => {
            let (_texture, view) = engine.output(job.width, job.height);
            let local = engine.local_masks(&context.queue, job);
            let whole = plan.area == [0, 0, job.width, job.height];
            engine.encode(
                &context.queue,
                job,
                &plan,
                &view,
                &local,
                &[plan.area],
                !whole,
            );
            view
        }
    };
    log::debug!(
        "sharpen: {}x{} area {:?} flags {:#x} iterations {} encoded in {:?}",
        job.width,
        job.height,
        plan.area,
        plan.flags,
        plan.iterations,
        started.elapsed()
    );
    Some(view)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// A RAW edit in RapidRAW's rendering: capture sharpening only. (A RAW
    /// nobody has edited starts in DNG Standard, which adds its Sharpen.)
    fn defaults() -> Params {
        super::super::sharpen::from_json(
            &serde_json::json!({ "rawToneRendering": "default" }),
            true,
            None,
        )
    }

    fn plan_at(params: &Params, scale: f32, mask_view: MaskView) -> Option<Plan> {
        plan_for(
            params,
            6000,
            4000,
            scale,
            mask_view,
            0.1,
            0.1,
            &[0.1; MAX_LOCAL],
            None,
        )
    }

    #[test]
    fn the_uniform_matches_the_shader_struct() {
        // 28 four-byte fields in sharpen.wgsl's Params.
        assert_eq!(std::mem::size_of::<Uniform>(), 112);
    }

    #[test]
    fn capture_sharpening_is_skipped_at_fit_to_screen_and_runs_at_100_percent() {
        let p = defaults();
        // 1920 px of a 6000 px photo: 0.75 * 0.32 = 0.24 px of blur, below
        // anything a screen pixel can show.
        assert!(plan_at(&p, 0.32, MaskView::Off).is_none());
        let full = plan_at(&p, 1.0, MaskView::Off).expect("runs at 1:1");
        assert_eq!(full.flags & FLAG_CAPTURE, FLAG_CAPTURE);
        assert_eq!(
            full.flags & FLAG_ITER,
            FLAG_ITER,
            "with RawTherapee's iteration check"
        );
        assert_eq!(full.iterations, 20);
        assert_eq!(full.cap_sigma, 0.75);
    }

    #[test]
    fn radii_are_scaled_to_the_render() {
        let mut p = defaults();
        p.usm_amount = 0.5;
        p.usm_radius = 2.0;
        let plan = plan_at(&p, 0.5, MaskView::Off).expect("unsharp mask at half size");
        assert_eq!(plan.usm_sigma, 1.0);
        assert_eq!(plan.mask_sigma, 1.0, "RawTherapee's mask blur of 2, halved");
    }

    #[test]
    fn corner_boost_reaches_its_radius_at_the_corner() {
        let mut p = defaults();
        p.capture_corner = 0.4;
        let plan = plan_at(&p, 1.0, MaskView::Off).unwrap();
        let corner = (3000.0f32.powi(2) + 2000.0f32.powi(2)).sqrt();
        assert!((plan.cap_sigma + plan.cap_slope * corner - 1.15).abs() < 1e-4);
        // And never past RawTherapee's ceiling of 2.
        p.capture_radius = 1.9;
        p.capture_corner = 0.5;
        let plan = plan_at(&p, 1.0, MaskView::Off).unwrap();
        assert!((plan.cap_sigma + plan.cap_slope * corner - 2.0).abs() < 1e-4);
    }

    #[test]
    fn the_mask_view_always_runs_and_sharpens_nothing() {
        let p = defaults();
        let plan = plan_at(&p, 0.32, MaskView::Capture).expect("the mask is shown at any zoom");
        assert_eq!(plan.flags & FLAG_MASK_VIEW, FLAG_MASK_VIEW);
        assert_eq!(plan.flags & (FLAG_CAPTURE | FLAG_USM), 0);
    }

    #[test]
    fn nothing_on_means_no_work() {
        assert!(plan_at(&Params::default(), 1.0, MaskView::Off).is_none());
    }

    #[test]
    fn panning_asks_only_for_what_came_into_view() {
        let done = [0, 0, 100, 100];
        assert_eq!(missing(done, [10, 10, 90, 90]), (vec![], done));
        assert_eq!(
            missing(done, [30, 0, 130, 100]),
            (vec![[100, 0, 130, 100]], [0, 0, 130, 100])
        );
        // Diagonally: the strip below, then the one to the right.
        assert_eq!(
            missing(done, [30, 30, 130, 130]),
            (
                vec![[0, 100, 130, 130], [100, 0, 130, 100]],
                [0, 0, 130, 130]
            )
        );
        // Far away: filling the gap would cost more than the view itself.
        let far = [500, 500, 600, 600];
        assert_eq!(missing(done, far), (vec![far], far));
    }

    #[test]
    fn a_region_is_widened_past_their_overlap_and_clamped() {
        let p = defaults();
        let plan = plan_for(
            &p,
            6000,
            4000,
            1.0,
            MaskView::Off,
            0.1,
            0.1,
            &[0.1; MAX_LOCAL],
            Some([100, 3900, 500, 100]),
        )
        .unwrap();
        assert_eq!(plan.area, [0, 3740, 760, 4000]);
    }

    #[test]
    fn the_manual_sharpen_gets_its_own_mask_only_when_it_differs() {
        let mut p = defaults();
        p.usm_amount = 0.5;
        let same = plan_for(
            &p,
            6000,
            4000,
            1.0,
            MaskView::Off,
            0.1,
            0.1,
            &[0.1; MAX_LOCAL],
            None,
        )
        .unwrap();
        assert_eq!(same.flags & FLAG_USM_MASK, 0);
        let own = plan_for(
            &p,
            6000,
            4000,
            1.0,
            MaskView::Off,
            0.1,
            0.4,
            &[0.1; MAX_LOCAL],
            None,
        )
        .unwrap();
        assert_eq!(own.flags & FLAG_USM_MASK, FLAG_USM_MASK);
        assert_eq!((own.contrast, own.usm_contrast), (0.1, 0.4));
        // Capture off: the manual sharpen's mask is the only one, built first,
        // and without capture's clip guard.
        p.capture_amount = 0.0;
        let alone = plan_for(
            &p,
            6000,
            4000,
            1.0,
            MaskView::Off,
            0.1,
            0.4,
            &[0.1; MAX_LOCAL],
            None,
        )
        .unwrap();
        assert_eq!(alone.contrast, 0.4);
        assert_eq!(alone.flags & (FLAG_USM_MASK | FLAG_CLIP), 0);
    }

    #[test]
    fn a_masks_sharpen_runs_with_the_global_amount_at_zero() {
        let mut p = defaults();
        p.capture_amount = 0.0;
        assert!(plan_at(&p, 1.0, MaskView::Off).is_none(), "nothing on");
        p.local[3] = -0.5;
        p.local_radius[3] = 2.0;
        let plan = plan_at(&p, 1.0, MaskView::Off).expect("a mask's own Sharpen runs");
        assert_eq!(plan.flags & (FLAG_LOCAL | FLAG_USM), FLAG_LOCAL);
        // Too fine a radius to see at this scale is skipped, as capture is.
        p.local_radius[3] = 0.2;
        assert!(plan_at(&p, 1.0, MaskView::Off).is_none());
    }

    #[test]
    fn each_eye_shows_its_own_mask() {
        let p = defaults();
        let capture = plan_for(
            &p,
            6000,
            4000,
            0.3,
            MaskView::Capture,
            0.1,
            0.4,
            &[0.1; MAX_LOCAL],
            None,
        )
        .unwrap();
        assert_eq!(capture.contrast, 0.1);
        assert_eq!(capture.flags & FLAG_CLIP, FLAG_CLIP);
        let sharpen = plan_for(
            &p,
            6000,
            4000,
            0.3,
            MaskView::Sharpen,
            0.1,
            0.4,
            &[0.1; MAX_LOCAL],
            None,
        )
        .unwrap();
        assert_eq!(sharpen.contrast, 0.4);
        assert_eq!(sharpen.flags & FLAG_CLIP, 0);
        let mut own = [0.1; MAX_LOCAL];
        own[2] = 0.3;
        let mut p = p;
        p.local[2] = 0.5;
        let local = plan_for(
            &p,
            6000,
            4000,
            0.3,
            MaskView::Local(2),
            0.1,
            0.4,
            &own,
            None,
        )
        .unwrap();
        assert_eq!(local.contrast, 0.3);
        assert_eq!(
            local.flags & (FLAG_CLIP | FLAG_LOCAL),
            0,
            "a view, not a sharpen"
        );
        // Softening has no contrast mask to show: the mask alone.
        p.local[2] = -0.5;
        let soft = plan_for(
            &p,
            6000,
            4000,
            0.3,
            MaskView::Local(2),
            0.1,
            0.4,
            &own,
            None,
        )
        .unwrap();
        assert_eq!(soft.flags & FLAG_MASK, 0);
    }

    #[test]
    fn a_mask_reaches_only_the_tiles_its_pixels_are_in() {
        let corner = MaskBitmap::from_fn(300, 200, |x, y| {
            image::Luma([if (10..20).contains(&x) && (100..150).contains(&y) {
                9
            } else {
                0
            }])
        });
        assert_eq!(extent(&corner), [10, 100, 20, 150]);
        let none = extent(&MaskBitmap::new(300, 200));
        assert!(none[0] >= none[2], "an empty mask reaches nothing");
    }

    #[test]
    fn the_shader_compiles() {
        let module = match wgpu::naga::front::wgsl::parse_str(SHADER) {
            Ok(module) => module,
            Err(e) => panic!(
                "sharpen.wgsl does not parse:
{}",
                e.emit_to_string(SHADER)
            ),
        };
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        );
        if let Err(e) = validator.validate(&module) {
            panic!(
                "sharpen.wgsl does not validate:
{}",
                e.emit_to_string(SHADER)
            );
        }
    }

    /// Every pixel of a block reading the same atomic word, every iteration,
    /// made a first sharpen six times slower on Intel's Vulkan driver: 741 ms
    /// against 113 for the passes alone at 3328x2219 on an Arc 140V. The
    /// stops are read per pixel from tick's plain copy instead.
    #[test]
    fn the_per_pixel_pass_reads_no_atomic() {
        let start = SHADER.find("fn rl_update_v(").expect("rl_update_v");
        let body = &SHADER[start..];
        let body = &body[..body.find("\n}\n").expect("end of rl_update_v")];
        assert!(!body.contains("atomicLoad"), "{body}");
    }

    // ------------------------------------------------------------------
    // On a real device: cargo test --lib sharpen_gpu -- --ignored
    // ------------------------------------------------------------------

    pub(crate) fn device(fallback: bool) -> Option<GpuContext> {
        device_on(
            wgpu::Instance::new(argentum_engine::gpu_instance::instance_descriptor()),
            fallback,
        )
    }

    /// The OpenGL backend, as RapidRAW selects it: WGPU_BACKEND=gl.
    fn gl_device() -> Option<GpuContext> {
        let mut desc = argentum_engine::gpu_instance::instance_descriptor();
        desc.backends = wgpu::Backends::GL;
        let ctx = device_on(wgpu::Instance::new(desc), false)?;
        assert_eq!(ctx.device.adapter_info().backend, wgpu::Backend::Gl);
        Some(ctx)
    }

    pub(crate) fn device_on(instance: wgpu::Instance, fallback: bool) -> Option<GpuContext> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: fallback,
            compatible_surface: None,
        }))
        .ok()?;
        eprintln!("adapter: {:?}", adapter.get_info());
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("sharpen test"),
            required_features: wgpu::Features::empty(),
            required_limits: limits.clone(),
            experimental_features: wgpu::ExperimentalFeatures::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .ok()?;
        Some(GpuContext {
            device: Arc::new(device),
            queue: Arc::new(queue),
            limits,
            display: Arc::new(Mutex::new(None)),
            pipelines: Default::default(),
        })
    }

    pub(crate) fn upload(ctx: &GpuContext, w: u32, h: u32, px: &[[f32; 4]]) -> wgpu::TextureView {
        use wgpu::util::DeviceExt;
        let data: Vec<half::f16> = px
            .iter()
            .flatten()
            .map(|&v| half::f16::from_f32(v))
            .collect();
        let texture = ctx.device.create_texture_with_data(
            &ctx.queue,
            &wgpu::TextureDescriptor {
                label: Some("sharpen test input"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::MipMajor,
            bytemuck::cast_slice(&data),
        );
        texture.create_view(&Default::default())
    }

    pub(crate) fn read(
        ctx: &GpuContext,
        view: &wgpu::TextureView,
        w: u32,
        h: u32,
    ) -> Vec<[f32; 4]> {
        let row = (w * 8).div_ceil(256) * 256;
        let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sharpen test readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            view.texture().as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        ctx.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(120)),
            })
            .expect("poll");
        let bytes = slice.get_mapped_range().to_vec();
        let mut out = Vec::with_capacity((w * h) as usize);
        for y in 0..h as usize {
            let start = y * row as usize;
            let line: &[half::f16] = bytemuck::cast_slice(&bytes[start..start + w as usize * 8]);
            for p in line.chunks(4) {
                out.push([p[0].to_f32(), p[1].to_f32(), p[2].to_f32(), p[3].to_f32()]);
            }
        }
        out
    }

    /// A grey vertical step from 0.05 to 0.4 at x = w / 2, blurred by a
    /// gaussian of `sigma`. Constant down every column.
    fn edge(w: u32, h: u32, sigma: f32) -> Vec<[f32; 4]> {
        let mut row = Vec::with_capacity(w as usize);
        for x in 0..w {
            let mut acc = 0.0f32;
            let mut wsum = 0.0f32;
            for k in -40..=40 {
                let d = k as f32 * 0.25;
                let weight = (-(d * d) / (2.0 * sigma * sigma)).exp();
                acc += weight
                    * if x as f32 + d >= (w / 2) as f32 {
                        0.4
                    } else {
                        0.05
                    };
                wsum += weight;
            }
            let v = acc / wsum;
            row.push([v, v, v, 1.0]);
        }
        (0..h).flat_map(|_| row.clone()).collect()
    }

    fn steepest(row: &[[f32; 4]]) -> f32 {
        row.windows(2)
            .map(|p| (p[1][1] - p[0][1]).abs())
            .fold(0.0, f32::max)
    }

    fn capture_job(src: &wgpu::TextureView, w: u32, h: u32, contrast: f32) -> Job<'_> {
        let mut params = defaults();
        params.capture_radius = 1.2;
        params.flags &= !FLAG_ITER_CHECK;
        Job {
            src,
            source: 0,
            family: 0,
            width: w,
            height: h,
            is_raw: true,
            params,
            contrast,
            usm_contrast: contrast,
            local_contrast: [0.0; MAX_LOCAL],
            px_scale: 1.0,
            mask_view: MaskView::Off,
            masks: &[],
            region: None,
        }
    }

    fn deconvolution_steepens_the_edge(ctx: &GpuContext) {
        let (w, h) = (256, 64);
        let px = edge(w, h, 1.2);
        let src = upload(ctx, w, h, &px);
        let out = run(ctx, &capture_job(&src, w, h, 0.0), Target::Fresh).expect("work to do");
        let got = read(ctx, &out, w, h);
        let mid = (h / 2 * w) as usize;
        let before = steepest(&px[mid..mid + w as usize]);
        let after = steepest(&got[mid..mid + w as usize]);
        assert!(
            after > before * 1.3,
            "steepest step {before} before, {after} after"
        );
        // Far from the edge the picture is flat, and stays where it was.
        for x in [10usize, 60, 200, 245] {
            assert!(
                (got[mid + x][1] - px[mid + x][1]).abs() < 2e-3,
                "x = {x} moved"
            );
        }
        // Grey in, grey out: only the luminance moves.
        let c = got[mid + w as usize / 2];
        assert!((c[0] - c[1]).abs() < 1e-3 && (c[2] - c[1]).abs() < 1e-3);
    }

    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_capture_sharpening_steepens_a_blurred_edge() {
        let ctx = device(false).expect("no wgpu adapter");
        deconvolution_steepens_the_edge(&ctx);
    }

    /// The same on the software adapter Windows gives a machine with no
    /// graphics card (WARP). Every slider in the app already runs that way on
    /// such a machine; this is the proof that sharpening does too.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_capture_sharpening_runs_on_the_software_adapter() {
        let ctx =
            device(true).expect("no software adapter on this machine - nothing proven either way");
        deconvolution_steepens_the_edge(&ctx);
    }

    /// darktable's sharpen worked out here on the CPU from its own formula,
    /// and compared with the shader along a row.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_unsharp_mask_is_darktables() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (128u32, 16u32);
        let px = edge(w, h, 1.5);
        let src = upload(&ctx, w, h, &px);
        let params = Params {
            usm_amount: 0.8,
            usm_radius: 2.0,
            usm_threshold: 0.5,
            ..Params::default()
        };
        let job = Job {
            src: &src,
            source: 0,
            family: 0,
            width: w,
            height: h,
            is_raw: true,
            params,
            contrast: 0.0,
            usm_contrast: 0.0,
            local_contrast: [0.0; MAX_LOCAL],
            px_scale: 1.0,
            mask_view: MaskView::Off,
            masks: &[],
            region: None,
        };
        let got = read(&ctx, &run(&ctx, &job, Target::Fresh).unwrap(), w, h);

        // L* of each pixel, a gaussian of sigma 2 reaching 2.5 sigma
        // (darktable's kernel), the thresholded detail, back to Y. The input
        // as the GPU saw it, through f16.
        let lstar = |y: f32| {
            let f = if y > 216.0 / 24389.0 {
                y.cbrt()
            } else {
                (24389.0 / 27.0 * y + 16.0) / 116.0
            };
            116.0 * f - 16.0
        };
        let y_of = |l: f32| {
            let f = (l + 16.0) / 116.0;
            if f.powi(3) > 216.0 / 24389.0 {
                f.powi(3)
            } else {
                l / (24389.0 / 27.0)
            }
        };
        let row: Vec<f32> = px[..w as usize]
            .iter()
            .map(|p| half::f16::from_f32(p[1]).to_f32())
            .collect();
        let luma = |v: f32| v * (0.212671 + 0.715160 + 0.072169);
        let l: Vec<f32> = row.iter().map(|&v| lstar(luma(v))).collect();
        let r = 5;
        let mid = (h / 2 * w) as usize;
        for x in 0..w as i32 {
            let (mut sum, mut wsum) = (0.0f32, 0.0f32);
            for k in -r..=r {
                let i = (x + k).clamp(0, w as i32 - 1) as usize;
                let weight = (-((k * k) as f32) / 8.0).exp();
                sum += l[i] * weight;
                wsum += weight;
            }
            let lx = l[x as usize];
            let delta = lx - sum / wsum;
            let detail = delta.signum() * (delta.abs() - 0.5).max(0.0);
            let expect = row[x as usize] * y_of(lx + 0.8 * detail) / luma(row[x as usize]);
            let actual = got[mid + x as usize][1];
            assert!(
                (actual - expect).abs() < 2e-3 + expect * 2e-3,
                "x = {x}: darktable gives {expect}, the shader {actual}"
            );
        }
    }

    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_mask_view_shows_edges_white_and_flat_black() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (256, 32);
        let px = edge(w, h, 1.0);
        let src = upload(&ctx, w, h, &px);
        let mut job = capture_job(&src, w, h, 0.1);
        job.mask_view = MaskView::Capture;
        job.px_scale = 0.3; // at any zoom
        let got = read(&ctx, &run(&ctx, &job, Target::Fresh).unwrap(), w, h);
        let mid = (h / 2 * w) as usize;
        assert!(
            got[mid + 20][0] < 0.02,
            "flat area should be black, was {}",
            got[mid + 20][0]
        );
        let at_edge = got[mid + w as usize / 2][0];
        assert!(at_edge > 0.9, "the edge should be white, was {at_edge}");
    }

    // Through RapidRAW's whole render, as an export makes it.

    fn render(ctx: &GpuContext, js: serde_json::Value, show: u32) -> Vec<f32> {
        let (w, h) = (256u32, 32u32);
        let px = edge(w, h, 1.2);
        let buf = image::ImageBuffer::<image::Rgba<f32>, Vec<f32>>::from_raw(
            w,
            h,
            px.iter().flatten().copied().collect(),
        )
        .unwrap();
        let mut all = crate::image_processing::get_all_adjustments_from_json(
            &js,
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        all.global.show_clipping = show;
        let out = crate::mods::export_precision::render_high_precision(
            ctx,
            &image::DynamicImage::ImageRgba32F(buf),
            crate::gpu_processing::RenderRequest {
                adjustments: all,
                mask_bitmaps: &[],
                lut: None,
                roi: None,
            },
        )
        .expect("renders");
        let img = out.as_rgba32f().expect("float").clone();
        (0..w).map(|x| img.get_pixel(x, h / 2)[1]).collect()
    }

    /// Their main shader reads the sharpened texture, and their GPU struct
    /// carries the settings to the stage, in the real pipeline.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_whole_render_comes_out_sharper() {
        let ctx = device(false).expect("no wgpu adapter");
        let off = render(
            &ctx,
            serde_json::json!({ "agSharpen": { "capture": false } }),
            0,
        );
        let on = render(
            &ctx,
            serde_json::json!({ "agSharpen": { "autoRadius": false, "radius": 1.2, "autoContrast": false, "contrast": 0 } }),
            0,
        );
        let steepest = |row: &[f32]| {
            row.windows(2)
                .map(|p| (p[1] - p[0]).abs())
                .fold(0.0, f32::max)
        };
        assert!(
            steepest(&on) > steepest(&off) * 1.15,
            "after the tone curve: {} without, {} with",
            steepest(&off),
            steepest(&on)
        );
    }

    /// Mode 7 reaches the screen as the mask itself, past the tone curve.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_mask_view_survives_the_whole_render() {
        let ctx = device(false).expect("no wgpu adapter");
        let row = render(
            &ctx,
            serde_json::json!({ "agSharpen": { "autoContrast": false, "contrast": 10 } }),
            crate::mods::clipping::SHARPEN_MASK,
        );
        assert!(row[20] < 0.02, "flat should show black, showed {}", row[20]);
        assert!(
            row[128] > 0.9,
            "the edge should show white, showed {}",
            row[128]
        );
    }

    /// Every backend RapidRAW's Settings offers that this machine has -
    /// Vulkan, DirectX 12 (hardware, and WARP, which is what DirectX gives a
    /// machine with no graphics card), OpenGL and Metal (Mac only) - through
    /// the same checks: deconvolution, a single mask's own Sharpen, the mask
    /// view through the whole render, and a second thread on the GPU
    /// meanwhile. `AG_REQUIRE_BACKEND` (comma-separated names as printed)
    /// fails the test when one of those did not run; CI sets it per runner
    /// (.github/workflows/shaders.yml).
    #[test]
    #[ignore = "needs GPUs; run with --ignored"]
    fn every_backend_we_offer() {
        let on = |backends: wgpu::Backends, fallback: bool| {
            let mut desc = argentum_engine::gpu_instance::instance_descriptor();
            desc.backends = backends;
            device_on(wgpu::Instance::new(desc), fallback)
        };
        let candidates = [
            ("Vulkan", on(wgpu::Backends::VULKAN, false)),
            ("DirectX 12", on(wgpu::Backends::DX12, false)),
            ("DirectX 12 WARP", on(wgpu::Backends::DX12, true)),
            ("OpenGL", on(wgpu::Backends::GL, false)),
            ("Metal", on(wgpu::Backends::METAL, false)),
        ];
        let mut ran = Vec::new();
        for (name, ctx) in candidates {
            let Some(ctx) = ctx else {
                eprintln!("{name}: not on this machine");
                continue;
            };
            let info = ctx.device.adapter_info();
            eprintln!("{name}: {} ({:?})", info.name, info.backend);
            all_checks(&ctx);
            // Argentum: the same checks through the engine's path (mods/engine_params.rs).
            ctx.pipelines
                .select(crate::mods::engine_params::ProcessingEngine::Argentum);
            all_checks(&ctx);
            ctx.pipelines
                .select(crate::mods::engine_params::ProcessingEngine::Classic);
            crate::mods::engine_params::tests::the_engine_render_is_the_recorded_one(&ctx);
            crate::mods::engine_params::tests::the_specialised_pass_is_the_full_one(&ctx);
            ran.push(name);
        }
        eprintln!("passed on: {}", ran.join(", "));
        assert!(!ran.is_empty());
        let required = std::env::var("AG_REQUIRE_BACKEND").unwrap_or_default();
        for name in required.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            assert!(
                ran.contains(&name),
                "{name} is required here and did not run (ran: {})",
                ran.join(", ")
            );
        }
    }

    /// What the engine path costs, as a ratio: the same render of the speed
    /// photo timed in turn on Classic's processor and Argentum's (C, A, C, A,
    /// ...), in one process on the Auto backend, and the median of the
    /// per-pair ratio Argentum / Classic, with its quartiles. Every tool the
    /// engine takes over reports it again. The bar: at most 1.01 at
    /// 6960x4640, with no masks and with masks that carry their own values.
    /// Two processors built one after the other differ by 2-3% on their own
    /// (Classic against Classic read 1.03), so each engine gets one built
    /// first and one built second and the pairs of both are pooled. Run it
    /// a few times: one run's median moves by about 2.5%.
    /// `AG_SPEED_BUDGETS=report` prints the table without failing, as the
    /// budget test does; absolute times do not matter, so a busy machine is
    /// fine, but the spread says how far to trust a run.
    #[test]
    #[ignore = "timing; run by hand beside where_the_time_goes"]
    fn the_engine_path_costs_no_more_than_classic() {
        use super::super::engine_params::ProcessingEngine;
        let mut desc = argentum_engine::gpu_instance::instance_descriptor();
        desc.backends = wgpu::Backends::PRIMARY;
        let ctx = device_on(wgpu::Instance::new(desc), false).expect("a GPU");
        eprintln!("{}", ctx.device.adapter_info().name);
        let mut over = Vec::new();
        for &[w, h] in &[[3328u32, 2219u32], [6960, 4640]] {
            ctx.pipelines.select(ProcessingEngine::Classic);
            let classic = speed_photo(&ctx, w, h);
            ctx.pipelines.select(ProcessingEngine::Argentum);
            let engine = speed_photo(&ctx, w, h);
            // A second copy of each, built the other way round: the processor
            // built second reads a few percent slower on its own, so the
            // ratio is taken over both assignments, where that cancels.
            let engine_first = speed_photo(&ctx, w, h);
            ctx.pipelines.select(ProcessingEngine::Classic);
            let classic_second = speed_photo(&ctx, w, h);
            ctx.pipelines.select(ProcessingEngine::Classic);
            let eye = |cx: u32| {
                Arc::new(MaskBitmap::from_fn(w, h, |x, y| {
                    image::Luma([u8::from(x.abs_diff(cx) < 150 && y.abs_diff(h / 3) < 80) * 255])
                }))
            };
            let whole = Arc::new(MaskBitmap::from_pixel(w, h, image::Luma([255])));
            let mut bitmaps = vec![eye(w * 2 / 5), eye(w * 3 / 5)];
            bitmaps.resize(32, whole);
            // Colour grading, Lightroom's: the wheels, Blending and Balance, per row.
            let grading = |g: i64, n: i64| {
                serde_json::json!({ "agLightroom": 1, "blending": 50 + n * 5, "balance": g * -15,
                    "shadows": { "hue": 220, "saturation": g * 21, "luminance": g * 4 },
                    "midtones": { "hue": 200 + n * 10, "saturation": g * 9, "luminance": g * -3 },
                    "highlights": { "hue": 55, "saturation": g * 18, "luminance": g * 6 },
                    "global": { "hue": 40, "saturation": g * 12, "luminance": g * -5 } })
            };
            let mask = |n: usize, colour: i64, graded: i64| {
                let n = n as i64;
                serde_json::json!({ "id": format!("m{n}"), "name": "m", "visible": true,
                    "invert": false, "adjustments": { "exposure": 0.3 + n as f64 * 0.1,
                                   "colorGrading": grading(graded, n),
                                   "saturation": colour * (20 + n * 5), "vibrance": colour * (30 - n * 5),
                                   "hue": colour * (15 + n * 5), "blacks": colour * -(10 + n * 3), "whites": colour * (8 + n * 3), "dehaze": colour * (6 + n * 4), "shadows": colour * (10 + n * 4), "highlights": colour * -(12 + n * 3), "contrast": colour * (7 + n * 5),
                                   "hsl": { "reds": { "hue": colour * (10 + n * 3), "saturation": colour * 20 },
                                            "greens": { "luminance": colour * (-20 + n * 4) },
                                            "blues": { "hue": colour * -15, "saturation": colour * (n * 5) } } },
                    "subMasks": [{ "id": "s", "type": "radial", "visible": true,
                                   "mode": "additive", "parameters": {} }] })
            };
            // (label, masks, whether Saturation, Vibrance, Hue, HSL and Calibration are in the edit,
            // the masks' included)
            for (label, n, colour, blacks, whites, graded, dehaze, shadows, contrast, light) in [
                ("no masks", 0usize, 0i64, 0i64, 0i64, 0, 0, 0, 0, 0),
                ("two eye masks", 2, 0, 0, 0, 0, 0, 0, 0, 0),
                ("whole-frame mask", 3, 0, 0, 0, 0, 0, 0, 0, 0),
                ("eight whole-frame masks", 8, 0, 0, 0, 0, 0, 0, 0, 0),
                ("thirty-two whole-frame masks", 32, 0, 0, 0, 0, 0, 0, 0, 0),
                ("blacks -40 only", 0, 0, -40, 0, 0, 0, 0, 0, 0),
                (
                    "blacks +40 only (the hand call)",
                    0,
                    0,
                    40,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ),
                ("whites +40 only", 0, 0, 0, 40, 0, 0, 0, 0, 0),
                (
                    "whites -40 only (the hand call)",
                    0,
                    0,
                    0,
                    -40,
                    0,
                    0,
                    0,
                    0,
                    0,
                ),
                ("two eye masks and whites +40", 2, 0, 0, 40, 0, 0, 0, 0, 0),
                ("two eye masks and blacks -40", 2, 0, -40, 0, 0, 0, 0, 0, 0),
                ("dehaze +40 only", 0, 0, 0, 0, 0, 40, 0, 0, 0),
                ("dehaze -40 only", 0, 0, 0, 0, 0, -40, 0, 0, 0),
                ("two eye masks and dehaze +40", 2, 0, 0, 0, 0, 40, 0, 0, 0),
                ("shadows +40 only", 0, 0, 0, 0, 0, 0, 40, 0, 0),
                ("two eye masks and shadows +40", 2, 0, 0, 0, 0, 0, 40, 0, 0),
                ("contrast +40 only", 0, 0, 0, 0, 0, 0, 0, 40, 0),
                ("two eye masks and contrast +40", 2, 0, 0, 0, 0, 0, 0, 40, 0),
                ("light only", 0, 0, 0, 0, 0, 0, 0, 0, 1),
                ("two eye masks and light", 2, 0, 0, 0, 0, 0, 0, 0, 1),
                (
                    "no masks, saturation, vibrance, hue, hsl, calibration, blacks, whites, dehaze, shadows and highlights",
                    0,
                    1,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ),
                (
                    "two eye masks, saturation, vibrance, hue, hsl, calibration, blacks, whites, dehaze, shadows and highlights",
                    2,
                    1,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ),
                ("grading only", 0, 0, 0, 0, 1, 0, 0, 0, 0),
                ("two eye masks and grading", 2, 0, 0, 0, 1, 0, 0, 0, 0),
                (
                    "eight whole-frame masks and grading",
                    8,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    0,
                    0,
                ),
                ("black & white only", 0, 0, 0, 0, 0, 0, 0, 0, 0),
                ("two eye masks and black & white", 2, 0, 0, 0, 0, 0, 0, 0, 0),
                (
                    "black & white, grading and the colour controls",
                    0,
                    1,
                    0,
                    0,
                    1,
                    0,
                    0,
                    0,
                    0,
                ),
                ("film look only", 0, 0, 0, 0, 0, 0, 0, 0, 0),
                ("two eye masks and a film look", 2, 0, 0, 0, 0, 0, 0, 0, 0),
                ("curves only", 0, 0, 0, 0, 0, 0, 0, 0, 0),
                ("two eye masks and curves", 2, 0, 0, 0, 0, 0, 0, 0, 0),
                (
                    "curves, grading and the colour controls",
                    0,
                    1,
                    0,
                    0,
                    1,
                    0,
                    0,
                    0,
                    0,
                ),
            ] {
                // AG_PROBE_ONLY=a,b runs the rows whose label contains one of them.
                if let Ok(only) = std::env::var("AG_PROBE_ONLY")
                    && !only.split(',').any(|part| label.contains(part))
                {
                    continue;
                }
                let black_white = label.contains("black & white");
                let mut edit = serde_json::json!({ "exposure": 0.2,
                    "saturation": colour * 25, "vibrance": colour * 35, "hue": colour * 30, "blacks": colour * -40 + blacks, "whites": colour * 35 + whites, "dehaze": colour * 30 + dehaze, "shadows": colour * 45 + shadows, "highlights": colour * -30, "contrast": contrast, "whiteBalance": if light != 0 { serde_json::json!({ "temperature": 3200.0, "tint": 10.0 }) } else { serde_json::Value::Null },
                    "colorCalibration": { "redHue": colour * 40, "blueSaturation": colour * -30, "shadowsTint": colour * 20 },
                    "hsl": { "reds": { "hue": colour * 25 }, "yellows": { "saturation": colour * -30 }, "aquas": { "luminance": colour * 20 } },
                    "colorGrading": grading(graded, 0),
                    "masks": (0..n).map(|i| mask(i, colour, graded)).collect::<Vec<_>>() });
                if label.contains("film look") {
                    edit["rawToneRendering"] = serde_json::json!(format!(
                        "{}{}",
                        crate::mods::fuji_ish::PREFIX,
                        crate::mods::fuji_ish::names()[1]
                    ));
                }
                if label.contains("curves") {
                    edit["curves"] = crate::mods::render_ab::curves_preset(2);
                    for m in edit["masks"].as_array_mut().unwrap() {
                        m["adjustments"]["curves"] = crate::mods::render_ab::curves_preset(1);
                    }
                }
                if black_white {
                    edit["agBlackWhite"] = serde_json::json!({ "enabled": true, "reds": 40, "oranges": 30,
                        "yellows": -20, "greens": 60, "aquas": -50, "blues": -80, "purples": 25, "magentas": 100 });
                }
                let render = |set: &(
                    image::DynamicImage,
                    crate::gpu_processing::GpuProcessor,
                    wgpu::TextureView,
                    wgpu::TextureView,
                    wgpu::TextureView,
                )| {
                    let adjustments = crate::image_processing::get_all_adjustments_from_json(
                        &edit,
                        true,
                        crate::as_shot::AsShot::reference(),
                        Default::default(),
                        None,
                    );
                    let mut adjustments = adjustments;
                    // Blacks by the rule, as the photo's edit was made under it.
                    adjustments.global.ag_local_tone = crate::mods::local_tone::Params::of(
                        crate::mods::highlight_rule::Rule::LATEST,
                        &adjustments.global,
                        &adjustments.mask_adjustments[..adjustments.mask_count as usize],
                    );
                    let mut request = crate::gpu_processing::RenderRequest {
                        adjustments,
                        mask_bitmaps: &bitmaps[..n],
                        lut: None,
                        roi: None,
                    };
                    let started = Instant::now();
                    set.1.hand_local_tone(&set.0, Some(1), &mut request);
                    let prepared = started.elapsed().as_secs_f64() * 1000.0;
                    set.1
                        .run(&set.2, &set.3, &set.4, w, h, request, true)
                        .expect("renders");
                    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
                    (started.elapsed().as_secs_f64() * 1000.0, prepared)
                };
                let pairs = if w == 6960 { 21 } else { 8 };
                let (mut ratios, mut cs, mut es) = (Vec::new(), Vec::new(), Vec::new());
                let (mut cp, mut ep) = (Vec::new(), Vec::new());
                let mut compiled: Vec<f64> = Vec::new();
                // Two built-the-other-way-round pairs of processors; in each,
                // the one that goes first alternates every round.
                for (c_set, e_set) in [(&classic, &engine), (&classic_second, &engine_first)] {
                    for _ in 0..2 {
                        render(c_set);
                        render(e_set);
                    }
                    // The engine's pass for this edit compiles in the background (mods/pipeline_variants.rs):
                    // wait for it, as the frames after the first do.
                    let waited = Instant::now();
                    e_set.1.pipelines().variants.wait_idle();
                    compiled.push(waited.elapsed().as_secs_f64() * 1000.0);
                    render(e_set);
                    for pair in 0..pairs {
                        let (c, e) = if pair % 2 == 0 {
                            let c = render(c_set);
                            (c, render(e_set))
                        } else {
                            let e = render(e_set);
                            (render(c_set), e)
                        };
                        ratios.push(e.0 / c.0);
                        cs.push(c.0);
                        es.push(e.0);
                        cp.push(c.1);
                        ep.push(e.1);
                    }
                }
                let pairs = ratios.len();
                let (kept, bytes) = engine.1.pipelines().variants.held();
                eprintln!(
                    "variants {w}x{h} {label}: waited {:.0} ms for the pass; {kept} kept, {bytes} bytes of shader text",
                    compiled.iter().cloned().fold(0.0, f64::max)
                );
                for v in [&mut ratios, &mut cs, &mut es, &mut cp, &mut ep] {
                    v.sort_by(f64::total_cmp);
                }
                let at = |v: &Vec<f64>, q: usize| v[(v.len() - 1) * q / 100];
                let median = at(&ratios, 50);
                eprintln!(
                    "ratio {w}x{h} {label}: median {median:.3} (quartiles {:.3} - {:.3}; min {:.3}, max {:.3}) of {pairs} pairs; Classic {:.1} ms, Argentum {:.1} ms; CPU before the GPU: Classic {:.2} ms, Argentum {:.2} ms",
                    at(&ratios, 25),
                    at(&ratios, 75),
                    ratios[0],
                    ratios[pairs - 1],
                    at(&cs, 50),
                    at(&es, 50),
                    at(&cp, 50),
                    at(&ep, 50)
                );
                if w == 6960 && median > 1.01 {
                    over.push(format!("{label}: {median:.3}"));
                }
            }
        }
        if std::env::var("AG_SPEED_BUDGETS").as_deref() == Ok("report") {
            eprintln!("ratio, report only: over 1.01 at 6960x4640: {over:?}");
        } else {
            assert!(
                over.is_empty(),
                "the engine path costs more than 1.01 x Classic: {over:?}"
            );
        }
    }

    /// A 100% view of an R6 Mark III photo with three masks, through their
    /// own processor the way their preview builds it, with and without
    /// sharpening: every GPU error, and how much is allocated.
    /// DirectX 12, by hand: what compiling the pass costs (full and per variant), what a render
    /// costs while a variant compiles, and what a sequence of edits is served with.
    #[test]
    #[ignore = "timing; run by hand"]
    fn what_the_variants_cost_on_directx_12() {
        use super::super::engine_params::{Live, ProcessingEngine};
        use super::super::export_precision::Precision;
        use super::super::pipeline_variants::{self as pv, Key};
        use std::sync::atomic::Ordering::Relaxed;
        let mut desc = argentum_engine::gpu_instance::instance_descriptor();
        desc.backends = wgpu::Backends::DX12;
        let ctx = device_on(wgpu::Instance::new(desc), false).expect("DirectX 12");
        eprintln!("DX12 {:?}", ctx.device.adapter_info());
        let median = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        // The Classic pass, for comparison.
        ctx.pipelines.forget();
        let started = Instant::now();
        ctx.pipelines
            .get(&ctx.device, Precision::Preview)
            .expect("pipelines");
        eprintln!(
            "dx12 build of the Classic pipelines: {:.1} s",
            started.elapsed().as_secs_f64()
        );
        // (1) Compile times.
        ctx.pipelines.forget();
        ctx.pipelines.select(ProcessingEngine::Argentum);
        let started = Instant::now();
        let pipelines = ctx
            .pipelines
            .get(&ctx.device, Precision::Preview)
            .expect("pipelines");
        eprintln!(
            "dx12 build of all the pipelines, full pass included: {:.1} s",
            started.elapsed().as_secs_f64()
        );
        let started = Instant::now();
        pipelines.wait_for_plain(&ctx.device);
        eprintln!(
            "dx12 then waited {:.1} s more for the pass without masks (compiled beside)",
            started.elapsed().as_secs_f64()
        );
        let sites = |names: &[&str]| names.iter().fold(Live::NONE, |l, s| l.with(s));
        for (what, live, masks) in [
            ("exposure only", sites(&["exposure"]), false),
            ("exposure only, masks", sites(&["exposure"]), true),
            ("dehaze", sites(&["exposure", "dehaze"]), false),
            ("tone", sites(&["exposure", "tone"]), false),
            ("three tools", sites(&["exposure", "tone", "color"]), false),
            ("all sites, no masks", Live::ALL, false),
            ("all sites, masks", Live::ALL, true),
        ] {
            let started = Instant::now();
            let pipeline = pipelines.variants.pick_sync(Key { live, masks });
            eprintln!(
                "dx12 compile of {what}: {:.1} s ({})",
                started.elapsed().as_secs_f64(),
                pipeline.is_some()
            );
        }
        // (2) A render while a variant compiles.
        let (w, h) = (6960u32, 4640u32);
        let set = speed_photo(&ctx, w, h);
        set.1.full_pipeline_only();
        let adjustments = |edit: &serde_json::Value| {
            let mut all = crate::image_processing::get_all_adjustments_from_json(
                edit,
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            all.global.ag_local_tone = crate::mods::local_tone::Params::of(
                crate::mods::highlight_rule::Rule::LATEST,
                &all.global,
                &all.mask_adjustments[..0],
            );
            all
        };
        let tick = |set: &(
            image::DynamicImage,
            crate::gpu_processing::GpuProcessor,
            wgpu::TextureView,
            wgpu::TextureView,
            wgpu::TextureView,
        ),
                    edit: &serde_json::Value| {
            let mut request = crate::gpu_processing::RenderRequest {
                adjustments: adjustments(edit),
                mask_bitmaps: &[],
                lut: None,
                roi: None,
            };
            let started = Instant::now();
            set.1.hand_local_tone(&set.0, Some(1), &mut request);
            set.1
                .run(&set.2, &set.3, &set.4, w, h, request, true)
                .expect("renders");
            let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
            started.elapsed().as_secs_f64() * 1000.0
        };
        let drag = |i: usize| serde_json::json!({ "exposure": 0.1 + (i % 20) as f64 * 0.02 });
        for i in 0..4 {
            tick(&set, &drag(i));
        }
        let mut quiet: Vec<f64> = (0..30).map(|i| tick(&set, &drag(i))).collect();
        // A compile of a key nothing has made: every site, with masks, on a pass built just now.
        ctx.pipelines.forget();
        ctx.pipelines.select(ProcessingEngine::Argentum);
        let fresh = ctx
            .pipelines
            .get(&ctx.device, Precision::Preview)
            .expect("pipelines");
        fresh.wait_for_plain(&ctx.device);
        let compiles_before = pv::COMPILES.load(Relaxed);
        let _ = fresh.variants.pick(
            Key {
                live: sites(&["exposure", "dehaze", "tone", "color", "wb"]),
                masks: true,
            },
            Instant::now(),
        );
        let mut busy = Vec::new();
        let started = Instant::now();
        while started.elapsed().as_secs() < 600 {
            busy.push(tick(&set, &drag(busy.len())));
            if pv::COMPILES.load(Relaxed) > compiles_before {
                break;
            }
        }
        let compile_s = started.elapsed().as_secs_f64();
        let mut after: Vec<f64> = (0..30).map(|i| tick(&set, &drag(i))).collect();
        let (q, b, a) = (
            median(&mut quiet),
            median(&mut busy.clone()),
            median(&mut after),
        );
        eprintln!(
            "dx12 exposure-drag tick at 6960x4640, full pass: {q:.1} ms before, {b:.1} ms while a variant compiled ({} ticks in {compile_s:.1} s; worst {:.1} ms), {a:.1} ms after; while/(before+after)/2 = {:.3}",
            busy.len(),
            busy.iter().cloned().fold(0.0, f64::max),
            b / ((q + a) / 2.0)
        );
        // (3) Ten sliders, one after another, each dragged for two seconds and left, three seconds apart.
        pv::COMPILES.store(0, Relaxed);
        pv::COMPILE_MICROS.store(0, Relaxed);
        pv::SERVED.store(0, Relaxed);
        pv::FULL.store(0, Relaxed);
        ctx.pipelines.forget();
        ctx.pipelines.select(ProcessingEngine::Argentum);
        let (w, h) = (3328u32, 2219u32);
        let live_set = speed_photo(&ctx, w, h);
        let tick = |edit: &serde_json::Value| {
            let mut request = crate::gpu_processing::RenderRequest {
                adjustments: adjustments(edit),
                mask_bitmaps: &[],
                lut: None,
                roi: None,
            };
            let started = Instant::now();
            live_set
                .1
                .hand_local_tone(&live_set.0, Some(1), &mut request);
            live_set
                .1
                .run(&live_set.2, &live_set.3, &live_set.4, w, h, request, true)
                .expect("renders");
            let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
            started.elapsed().as_secs_f64() * 1000.0
        };
        let sliders: [(&str, f64); 10] = [
            ("exposure", 0.4),
            ("contrast", 30.0),
            ("dehaze", 30.0),
            ("whites", 30.0),
            ("blacks", -30.0),
            ("shadows", 30.0),
            ("saturation", 25.0),
            ("vibrance", 30.0),
            ("hue", 20.0),
            ("highlights", -30.0),
        ];
        let session = Instant::now();
        let mut edit = serde_json::json!({});
        let mut renders = 0usize;
        let mut times = Vec::new();
        for (name, target) in sliders {
            let drag_for = Instant::now();
            let mut n = 0;
            while drag_for.elapsed().as_secs_f64() < 2.0 {
                n += 1;
                edit[name] = serde_json::json!(target * (n as f64 / 20.0).min(1.0));
                times.push(tick(&edit));
                renders += 1;
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
        let wall = session.elapsed().as_secs_f64();
        let (served, full) = (pv::SERVED.load(Relaxed), pv::FULL.load(Relaxed));
        eprintln!(
            "dx12 ten sliders over {wall:.0} s: {renders} renders; {} compiles started, {:.1} s of compile; {:.0}% of renders on a variant, {:.0}% on the full pass; render median {:.1} ms",
            pv::COMPILES.load(Relaxed),
            pv::COMPILE_MICROS.load(Relaxed) as f64 / 1e6,
            100.0 * served as f64 / (served + full).max(1) as f64,
            100.0 * full as f64 / (served + full).max(1) as f64,
            median(&mut times)
        );
        // (4) What a ready variant is worth here: exposure drag at full size, the full pass against the variant for exposure.
        ctx.pipelines.forget();
        ctx.pipelines.select(ProcessingEngine::Argentum);
        let (w, h) = (6960u32, 4640u32);
        let big = speed_photo(&ctx, w, h);
        let run = |n: usize| -> Vec<f64> {
            (0..n)
                .map(|i| {
                    let mut request = crate::gpu_processing::RenderRequest {
                        adjustments: adjustments(&drag(i)),
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    };
                    let started = Instant::now();
                    big.1.hand_local_tone(&big.0, Some(1), &mut request);
                    big.1
                        .run(&big.2, &big.3, &big.4, w, h, request, true)
                        .expect("renders");
                    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
                    started.elapsed().as_secs_f64() * 1000.0
                })
                .collect()
        };
        run(2);
        pv::set_synchronous(true);
        let started = Instant::now();
        run(1);
        eprintln!(
            "dx12 first exposure tick waiting for its variant: {:.1} s",
            started.elapsed().as_secs_f64()
        );
        pv::set_synchronous(false);
        let mut variant_ticks = run(40);
        big.1.full_pipeline_only();
        let mut full_ticks = run(40);
        eprintln!(
            "dx12 full-size exposure drag tick: full pass {:.1} ms; with the variant {:.1} ms",
            median(&mut full_ticks),
            median(&mut variant_ticks),
        );
        fresh.variants.held();
        ctx.pipelines.select(ProcessingEngine::Classic);
    }

    /// The renders right after a cold start, with the engine's variants (the first runs the full
    /// pass while the variant compiles on its thread) and without: what the compile costs them.
    /// Also what `live_of` costs a render, by hand.
    #[test]
    #[ignore = "timing; run by hand"]
    fn the_first_renders_are_not_slower_with_variants() {
        use super::super::engine_params::ProcessingEngine;
        let mut desc = argentum_engine::gpu_instance::instance_descriptor();
        desc.backends = wgpu::Backends::PRIMARY;
        let ctx = device_on(wgpu::Instance::new(desc), false).expect("a GPU");
        eprintln!("{}", ctx.device.adapter_info().name);
        let (w, h) = (6960u32, 4640u32);
        let edit = serde_json::json!({ "exposure": 0.2, "dehaze": 40 });
        let adjustments = || {
            let mut all = crate::image_processing::get_all_adjustments_from_json(
                &edit,
                true,
                crate::as_shot::AsShot::reference(),
                Default::default(),
                None,
            );
            all.global.ag_local_tone = crate::mods::local_tone::Params::of(
                crate::mods::highlight_rule::Rule::LATEST,
                &all.global,
                &all.mask_adjustments[..0],
            );
            all
        };
        let started = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(crate::mods::engine_params::live_of(std::hint::black_box(
                &adjustments(),
            )));
        }
        let with_build = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(adjustments());
        }
        let build = started.elapsed().as_secs_f64() * 1000.0;
        eprintln!(
            "first renders: live_of takes {:.0} us a call",
            (with_build - build).max(0.0)
        );
        let mut runs: [Vec<(f64, f64)>; 2] = [Vec::new(), Vec::new()];
        for round in 0..3 {
            for mode in [round % 2, 1 - round % 2] {
                ctx.pipelines.forget();
                ctx.pipelines.select(ProcessingEngine::Argentum);
                let set = speed_photo(&ctx, w, h);
                assert_eq!(
                    set.1.pipelines().variants.held(),
                    (0, 0),
                    "nothing compiled at start"
                );
                if mode == 0 {
                    set.1.full_pipeline_only();
                }
                let mut times = Vec::new();
                for _ in 0..8 {
                    let mut request = crate::gpu_processing::RenderRequest {
                        adjustments: adjustments(),
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    };
                    let started = Instant::now();
                    set.1.hand_local_tone(&set.0, Some(1), &mut request);
                    set.1
                        .run(&set.2, &set.3, &set.4, w, h, request, true)
                        .expect("renders");
                    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
                    times.push(started.elapsed().as_secs_f64() * 1000.0);
                }
                runs[mode].push((times[0], times.iter().sum()));
            }
        }
        ctx.pipelines.select(ProcessingEngine::Classic);
        for (name, mode) in [("full pass only", 0), ("with variants", 1)] {
            let mut firsts: Vec<f64> = runs[mode].iter().map(|r| r.0).collect();
            let mut sums: Vec<f64> = runs[mode].iter().map(|r| r.1).collect();
            firsts.sort_by(f64::total_cmp);
            sums.sort_by(f64::total_cmp);
            eprintln!(
                "first renders {name}: first {:.1} ms, the first eight {:.0} ms (median of {})",
                firsts[firsts.len() / 2],
                sums[sums.len() / 2],
                firsts.len()
            );
        }
    }

    /// The preview pipelines are built by `warm` with no render asking, and a render that
    /// comes while they build waits for that build instead of making a second one.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_pipelines_are_built_before_a_render_asks() {
        use super::super::export_precision::Precision;
        use std::sync::atomic::Ordering::Relaxed;
        let mut desc = argentum_engine::gpu_instance::instance_descriptor();
        desc.backends = wgpu::Backends::PRIMARY;
        let ctx = device_on(wgpu::Instance::new(desc), false).expect("a GPU");
        if ctx.device.adapter_info().backend == wgpu::Backend::Gl {
            return; // no warm-up there: one context serves every thread
        }
        let pipelines = std::sync::Arc::clone(&ctx.pipelines);
        let before = pipelines.builds.load(Relaxed);
        pipelines.warm(&ctx.device);
        // The render that comes first asks while the thread builds, or after it: the same set.
        let asked = pipelines
            .get(&ctx.device, Precision::Preview)
            .expect("pipelines");
        let again = pipelines
            .get(&ctx.device, Precision::Preview)
            .expect("pipelines");
        assert!(std::sync::Arc::ptr_eq(&asked, &again));
        assert_eq!(
            pipelines.builds.load(Relaxed) - before,
            1,
            "one build for the warm-up and the render"
        );
        // And with nobody asking: a cold start builds on its own.
        pipelines.forget();
        let before = pipelines.builds.load(Relaxed);
        pipelines.warm(&ctx.device);
        let started = Instant::now();
        while !pipelines.is_built(Precision::Preview) {
            assert!(
                started.elapsed().as_secs() < 300,
                "the warm-up never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(pipelines.builds.load(Relaxed) - before, 1);
    }

    /// The identity check of `every_backend_we_offer` on the first GPU alone.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_specialised_pass_is_the_full_one() {
        let mut desc = argentum_engine::gpu_instance::instance_descriptor();
        desc.backends = wgpu::Backends::PRIMARY;
        let ctx = device_on(wgpu::Instance::new(desc), false).expect("a GPU");
        crate::mods::engine_params::tests::the_specialised_pass_is_the_full_one(&ctx);
    }

    #[test]
    #[ignore = "needs a GPU and ~3 GB; run with --ignored"]
    fn a_full_size_preview_with_masks() {
        for (name, backends) in [
            ("Vulkan", wgpu::Backends::VULKAN),
            ("DirectX 12", wgpu::Backends::DX12),
        ] {
            let mut desc = argentum_engine::gpu_instance::instance_descriptor();
            desc.backends = backends;
            let Some(ctx) = device_on(wgpu::Instance::new(desc), false) else {
                continue;
            };
            let errors = Arc::new(Mutex::new(Vec::<String>::new()));
            {
                let errors = Arc::clone(&errors);
                ctx.device
                    .on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
                        errors.lock().unwrap().push(e.to_string());
                    }));
            }
            let (w, h) = (4640u32, 6960u32);
            let base =
                image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(w, h, |x, _| {
                    let v = if x < w / 2 { 0.05 } else { 0.4 };
                    image::Rgb([v, v, v])
                }));
            let masks: Vec<Arc<MaskBitmap>> = (0..3)
                .map(|i| Arc::new(MaskBitmap::from_pixel(w, h, image::Luma([60 * (i + 1)]))))
                .collect();

            for sharpen in [false, true] {
                let processor = crate::gpu_processing::GpuProcessor::new(
                    ctx.clone(),
                    (w + 255) & !255,
                    (h + 255) & !255,
                )
                .expect("processor");
                let texels = crate::gpu_processing::to_rgba_f16(&base);
                use wgpu::util::DeviceExt;
                let input = ctx
                    .device
                    .create_texture_with_data(
                        &ctx.queue,
                        &wgpu::TextureDescriptor {
                            label: Some("Input Texture"),
                            size: wgpu::Extent3d {
                                width: w,
                                height: h,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba16Float,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::COPY_DST,
                            view_formats: &[],
                        },
                        wgpu::util::TextureDataOrder::MipMajor,
                        bytemuck::cast_slice(&texels),
                    )
                    .create_view(&Default::default());
                let (gf, dehaze) = processor.build_guided_coeffs(&input, w, h, 1);
                let adjustments = crate::image_processing::get_all_adjustments_from_json(
                    &serde_json::json!({}),
                    true,
                    crate::as_shot::AsShot::reference(),
                    Default::default(),
                    None,
                );
                let staged = sharpen.then(|| {
                    run(
                        &ctx,
                        &Job {
                            src: &input,
                            source: 0,
                            family: 0,
                            width: w,
                            height: h,
                            is_raw: true,
                            params: adjustments.global.ag_sharpen,
                            contrast: 0.1,
                            usm_contrast: 0.1,
                            local_contrast: [0.0; MAX_LOCAL],
                            px_scale: 1.0,
                            mask_view: MaskView::Off,
                            masks: &masks,
                            region: None,
                        },
                        Target::Kept,
                    )
                    .expect("capture runs at 1:1")
                });
                let request = crate::gpu_processing::RenderRequest {
                    adjustments,
                    mask_bitmaps: &masks,
                    lut: None,
                    roi: None,
                };
                let out = processor.run(
                    staged.as_ref().unwrap_or(&input),
                    &gf,
                    &dehaze,
                    w,
                    h,
                    request,
                    false,
                );
                let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
                let report = ctx.device.generate_allocator_report();
                eprintln!(
                    "{name}, sharpening {}: {} - GPU allocated {:?} MB, errors: {:?}",
                    if sharpen { "on" } else { "off" },
                    if out.is_ok() { "rendered" } else { "FAILED" },
                    report.map(|r| r.total_allocated_bytes / 1_000_000),
                    errors.lock().unwrap()
                );
                assert!(out.is_ok());
                assert!(errors.lock().unwrap().is_empty(), "{name}: GPU errors");
                drop(staged);
                reset();
            }
        }
    }

    /// The picture `where_the_time_goes` renders: texture everywhere, so the
    /// iteration check stops nothing early, uploaded as the preview's input,
    /// with their processor and guided-filter coefficients for it.
    fn speed_photo(
        ctx: &GpuContext,
        w: u32,
        h: u32,
    ) -> (
        image::DynamicImage,
        crate::gpu_processing::GpuProcessor,
        wgpu::TextureView,
        wgpu::TextureView,
        wgpu::TextureView,
    ) {
        let base = image::DynamicImage::ImageRgb32F(image::ImageBuffer::from_fn(w, h, |x, y| {
            let v = 0.2
                + 0.1 * ((x as f32 * 0.7).sin() * (y as f32 * 0.4).cos())
                + 0.05 * (((x * 7919 + y * 104729) % 97) as f32 / 97.0);
            image::Rgb([v, v * 0.9, v * 1.1])
        }));
        let processor = crate::gpu_processing::GpuProcessor::new(
            ctx.clone(),
            (w + 255) & !255,
            (h + 255) & !255,
        )
        .expect("processor");
        let texels = crate::gpu_processing::to_rgba_f16(&base);
        use wgpu::util::DeviceExt;
        let input = ctx
            .device
            .create_texture_with_data(
                &ctx.queue,
                &wgpu::TextureDescriptor {
                    label: Some("Input Texture"),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::MipMajor,
                bytemuck::cast_slice(&texels),
            )
            .create_view(&Default::default());
        let (gf, dehaze) = processor.build_guided_coeffs(&input, w, h, 1);
        (base, processor, input, gf, dehaze)
    }

    /// What the variant without masks saves a render without masks, on each backend:
    /// the two in turn, best and median of 25. Run by hand.
    #[test]
    #[ignore = "timing; run by hand"]
    fn what_the_pipeline_without_masks_saves() {
        for (name, backends) in [
            ("DirectX 12", wgpu::Backends::DX12),
            ("Vulkan", wgpu::Backends::VULKAN),
            ("Metal", wgpu::Backends::METAL),
        ] {
            let mut desc = argentum_engine::gpu_instance::instance_descriptor();
            desc.backends = backends;
            let Some(ctx) = device_on(wgpu::Instance::new(desc), false) else {
                continue;
            };
            for (w, h) in [(3328, 2219), (6960, 4640)] {
                let (scene, plain) =
                    crate::mods::gpu_pipelines::tests::Scene::new(ctx.clone(), w, h);
                plain.pipelines().wait_for_plain(&ctx.device);
                let full = crate::gpu_processing::GpuProcessor::new(
                    ctx.clone(),
                    (w + 255) & !255,
                    (h + 255) & !255,
                )
                .expect("processor");
                full.full_pipeline_only();
                let time = |processor: &crate::gpu_processing::GpuProcessor| {
                    let started = Instant::now();
                    scene.render(processor, true);
                    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
                    started.elapsed().as_secs_f32() * 1000.0
                };
                time(&plain);
                time(&full);
                let (mut a, mut b) = (Vec::new(), Vec::new());
                for _ in 0..25 {
                    a.push(time(&plain));
                    b.push(time(&full));
                }
                a.sort_by(f32::total_cmp);
                b.sort_by(f32::total_cmp);
                println!(
                    "{name} {w}x{h}: without masks best {:.1} ms (median {:.1}), full best {:.1} ms (median {:.1})",
                    a[0], a[12], b[0], b[12]
                );
            }
        }
    }
    /// Where an editor render's time goes: their render alone, the auto
    /// contrast measurement, and sharpening the first time and once kept -
    /// each waited for on the GPU, which their log line is not. Every row is
    /// held to its budget in `speed_budgets.rs`, which are one laptop's:
    /// run there before every release (docs/RELEASING.md). Both values of
    /// Settings > Processing > RAW engine are held to the same budgets, and a
    /// breach names the engine it was measured on. Classic is measured in
    /// three rounds on every backend; Argentum in three rounds on Auto only,
    /// which saves most of a second full run: its path differs from Classic by one
    /// buffer and one call, and the backend checks that run both variants
    /// (`every_backend_we_offer`) cover its spread across backends.
    #[test]
    #[ignore = "timing against the reference laptop's budgets; run by hand"]
    fn where_the_time_goes() {
        use super::super::engine_params::ProcessingEngine;
        use super::super::speed_budgets;
        speed_budgets::full_speed::hold();
        let mut breaches = Vec::new();
        for engine in [ProcessingEngine::Classic, ProcessingEngine::Argentum] {
            eprintln!("engine {engine:?}:");
            breaches.extend(
                time_where_it_goes(engine)
                    .into_iter()
                    .map(|line| format!("[{engine:?}] {line}")),
            );
        }
        speed_budgets::assert_none(&breaches);
    }

    /// One engine's rows against their budgets: the lines over budget.
    fn time_where_it_goes(engine: super::super::engine_params::ProcessingEngine) -> Vec<String> {
        use super::super::engine_params::ProcessingEngine;
        use super::super::speed_budgets;
        let gpu_ms = |ctx: &GpuContext, started: Instant| {
            let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
            started.elapsed().as_secs_f32() * 1000.0
        };
        let all_backends = [
            // What Settings > Processing Backend = Auto asks for on Windows
            // (gpu_processing.rs); the adapter line says which one it got.
            ("Auto", wgpu::Backends::PRIMARY),
            ("DirectX 12", wgpu::Backends::DX12),
            ("OpenGL", wgpu::Backends::GL),
            ("Vulkan", wgpu::Backends::VULKAN),
        ];
        let (all_backends, repeats) = match engine {
            ProcessingEngine::Classic => (all_backends.to_vec(), 3),
            ProcessingEngine::Argentum => (all_backends[..1].to_vec(), 3),
        };
        let sizes = speed_budgets::sizes();
        // Three rounds, each on a device of its own, and each row judged by
        // its fastest: noise only adds time, a slowdown slows all three.
        let mut rounds = Vec::new();
        // A key of its own each time, so the auto contrast cache never hands
        // "measure first" an earlier answer.
        let mut photo = 0u64;
        for (name, backends) in std::iter::repeat_n(all_backends.clone(), repeats).flatten() {
            let mut desc = argentum_engine::gpu_instance::instance_descriptor();
            desc.backends = backends;
            let Some(ctx) = device_on(wgpu::Instance::new(desc), false) else {
                continue;
            };
            ctx.pipelines.select(engine);
            for &[w, h] in &sizes {
                let (base, processor, input, gf, dehaze) = speed_photo(&ctx, w, h);
                let adjustments = || {
                    crate::image_processing::get_all_adjustments_from_json(
                        &serde_json::json!({ "agSharpen": { "amount": 50 } }),
                        true,
                        crate::as_shot::AsShot::reference(),
                        Default::default(),
                        None,
                    )
                };
                let theirs = |staged: Option<&wgpu::TextureView>| {
                    processor
                        .run(
                            staged.unwrap_or(&input),
                            &gf,
                            &dehaze,
                            w,
                            h,
                            crate::gpu_processing::RenderRequest {
                                adjustments: adjustments(),
                                mask_bitmaps: &[],
                                lut: None,
                                roi: None,
                            },
                            // The editor's path: no readback.
                            true,
                        )
                        .expect("renders");
                };
                let _ = gpu_ms(&ctx, Instant::now());
                theirs(None);
                let started = Instant::now();
                theirs(None);
                let alone = gpu_ms(&ctx, started);

                // Theirs with a provider look's grain on, its map already here.
                let grain = super::super::look_grain::tests::speed_params();
                let grained = || {
                    let mut adjustments = adjustments();
                    adjustments.global.ag_look_grain = grain;
                    let request = crate::gpu_processing::RenderRequest {
                        adjustments,
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    };
                    processor
                        .run(&input, &gf, &dehaze, w, h, request, true)
                        .expect("renders");
                };
                grained();
                let started = Instant::now();
                grained();
                let look_grain = gpu_ms(&ctx, started);

                // Theirs with Shadows and Highlights by RAWmakase's rule
                // (local_tone.rs): a tick that makes the photo's map from its
                // picture, one after Exposure moved (the map made again, the
                // picture's copy kept: the render that ends a drag), one that
                // finds both kept, and one while Exposure is dragged, which reads
                // the picture's last map.
                let toned = |picture: u64, exposure: f32, drag: bool| {
                    let mut adjustments = adjustments();
                    adjustments.global.shadows = 0.5;
                    adjustments.global.highlights = -0.4;
                    adjustments.global.exposure = exposure;
                    adjustments.global.ag_local_tone.on = 1;
                    adjustments.global.ag_local_tone.drag = u32::from(drag);
                    let mut request = crate::gpu_processing::RenderRequest {
                        adjustments,
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    };
                    let started = Instant::now();
                    processor.hand_local_tone(&base, Some(picture), &mut request);
                    assert_eq!(request.adjustments.global.ag_local_tone.on, 1);
                    processor
                        .run(&input, &gf, &dehaze, w, h, request, true)
                        .expect("renders");
                    gpu_ms(&ctx, started)
                };
                photo += 1;
                let tone_first = toned(photo, 0.0, false);
                let tone_moved = toned(photo, 0.1, false);
                let tone_kept = toned(photo, 0.1, false);
                let tone_drag = toned(photo, 0.2, true);
                eprintln!(
                    "{name} {w}x{h}: local tone first {tone_first:.0} ms, Exposure moved {tone_moved:.0} ms, kept {tone_kept:.0} ms, Exposure dragged {tone_drag:.0} ms"
                );

                // Theirs with one of the sliders that render by a rule of their own:
                // Dehaze by RAWmakase's model (dehaze.rs), negative Blacks (blacks.rs)
                // and positive Whites (whites.rs) by Camera Raw's response. A tick that
                // measures the photo from its picture, and a tick of the slider that
                // finds the measures kept.
                let slid = |slider: &str, picture: u64, amount: f32, exposure: f32, drag: bool| {
                    let mut adjustments = adjustments();
                    let global = &mut adjustments.global;
                    global.exposure = exposure;
                    global.ag_local_tone.drag = u32::from(drag);
                    match slider {
                        "dehaze" => (global.dehaze, global.ag_local_tone.dehaze) = (amount, 1),
                        "blacks" => (global.blacks, global.ag_local_tone.blacks) = (amount, 1),
                        "whites" => (global.whites, global.ag_local_tone.whites) = (amount, 1),
                        other => panic!("no rule of its own for {other}"),
                    }
                    let mut request = crate::gpu_processing::RenderRequest {
                        adjustments,
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    };
                    let started = Instant::now();
                    processor.hand_local_tone(&base, Some(picture), &mut request);
                    let tone = &request.adjustments.global.ag_local_tone;
                    assert_eq!(
                        match slider {
                            "dehaze" => tone.dehaze,
                            "blacks" => tone.blacks,
                            _ => tone.whites,
                        },
                        1
                    );
                    processor
                        .run(&input, &gf, &dehaze, w, h, request, true)
                        .expect("renders");
                    gpu_ms(&ctx, started)
                };
                photo += 1;
                let dehaze_first = slid("dehaze", photo, 0.04, 0.0, false);
                let dehaze_tick = slid("dehaze", photo, 0.05, 0.0, false);
                let dehaze_drag = slid("dehaze", photo, 0.05, 0.2, true);
                eprintln!(
                    "{name} {w}x{h}: dehaze first {dehaze_first:.0} ms, tick {dehaze_tick:.0} ms, Exposure dragged {dehaze_drag:.0} ms"
                );
                photo += 1;
                let blacks_first = slid("blacks", photo, -1.0, 0.0, false);
                let blacks_tick = slid("blacks", photo, -1.25, 0.0, false);
                let blacks_drag = slid("blacks", photo, -1.25, 0.2, true);
                eprintln!(
                    "{name} {w}x{h}: blacks first {blacks_first:.0} ms, tick {blacks_tick:.0} ms, Exposure dragged {blacks_drag:.0} ms"
                );
                photo += 1;
                let whites_first = slid("whites", photo, 1.0, 0.0, false);
                let whites_tick = slid("whites", photo, 1.25, 0.0, false);
                let whites_drag = slid("whites", photo, 1.25, 0.2, true);
                eprintln!(
                    "{name} {w}x{h}: whites first {whites_first:.0} ms, tick {whites_tick:.0} ms, Exposure dragged {whites_drag:.0} ms"
                );

                // Theirs judging the picture in Melissa RGB (judge.rs): a tick at
                // fit with the clipping warnings on and its histogram counted, the
                // 4 KB of counts read back, as a slider's tick with the histogram
                // showing reads them.
                let judged = || {
                    let mut adjustments = adjustments();
                    adjustments.global.show_clipping = super::super::clipping::ALL;
                    adjustments.global.ag_judge.count = 1;
                    let request = crate::gpu_processing::RenderRequest {
                        adjustments,
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    };
                    let started = Instant::now();
                    processor
                        .run(&input, &gf, &dehaze, w, h, request, true)
                        .expect("renders");
                    let counts = processor.ag_bins.read(&ctx.device, &ctx.queue);
                    let ms = gpu_ms(&ctx, started);
                    let counted: u32 = counts[0].iter().sum();
                    assert_eq!(
                        counted,
                        w.div_ceil(2) * h.div_ceil(2),
                        "every other pixel of every other row"
                    );
                    ms
                };
                judged();
                let judged_tick = judged();
                eprintln!(
                    "{name} {w}x{h}: judged tick {judged_tick:.0} ms (theirs alone {alone:.0} ms)"
                );

                let params = adjustments().global.ag_sharpen;
                photo += 1;
                let started = Instant::now();
                let t = super::super::sharpen::thresholds(&params, &base, photo, true);
                let measure_cold = started.elapsed().as_secs_f32() * 1000.0;
                let started = Instant::now();
                let _ = super::super::sharpen::thresholds(&params, &base, photo, true);
                let measure_warm = started.elapsed().as_secs_f32() * 1000.0;

                let job = Job {
                    src: &input,
                    source: 7,
                    family: 0,
                    width: w,
                    height: h,
                    is_raw: true,
                    params,
                    contrast: t.capture,
                    usm_contrast: t.usm,
                    local_contrast: [0.0; MAX_LOCAL],
                    px_scale: 1.0,
                    mask_view: MaskView::Off,
                    masks: &[],
                    region: None,
                };
                let mut sharpened = Vec::new();
                for _ in 0..2 {
                    let started = Instant::now();
                    let staged = run(&ctx, &job, Target::Kept);
                    theirs(staged.as_ref());
                    sharpened.push(gpu_ms(&ctx, started));
                }
                let times = |job: &Job| {
                    let started = Instant::now();
                    let staged = run(&ctx, job, Target::Kept);
                    theirs(staged.as_ref());
                    gpu_ms(&ctx, started)
                };
                let mask_on = times(&Job {
                    mask_view: MaskView::Capture,
                    ..job
                });
                let mask_off = times(&job);
                let view = |x| Job {
                    region: Some([x, h / 4, w / 3, h / 3]),
                    ..job
                };
                let _ = times(&view(w / 4));
                let pan_step = times(&view(w / 4 + 40));
                eprintln!(
                    "{name} {w}x{h}: mask on {mask_on:.0} ms, off again {mask_off:.0} ms, a pan step {pan_step:.0} ms"
                );

                // Photo masks with a Sharpen of their own, each with its own
                // radius: two eye-sized ones, then one over the whole frame.
                let eye = |cx: u32| {
                    Arc::new(MaskBitmap::from_fn(w, h, |x, y| {
                        image::Luma(
                            [u8::from(x.abs_diff(cx) < 150 && y.abs_diff(h / 3) < 80) * 255],
                        )
                    }))
                };
                let masks = [
                    eye(w * 2 / 5),
                    eye(w * 3 / 5),
                    Arc::new(MaskBitmap::from_pixel(w, h, image::Luma([255]))),
                ];
                let with = |n: usize| {
                    let mut params = params;
                    for k in 0..n {
                        params.local[k] = 0.5;
                        params.local_radius[k] = 1.0 + k as f32;
                        params.local_threshold[k] = 0.5;
                    }
                    times(&Job {
                        params,
                        local_contrast: [t.capture; MAX_LOCAL],
                        masks: &masks,
                        ..job
                    })
                };
                let (eyes, frame) = (with(2), with(3));
                eprintln!(
                    "{name} {w}x{h}: first render with two eye masks {eyes:.0} ms, and a whole-frame one {frame:.0} ms"
                );
                let plan = plan(&job).unwrap();
                eprintln!(
                    "{name} {w}x{h}: theirs {alone:.0} ms | measure {measure_cold:.0} then {measure_warm:.1} ms | \
                     with sharpening {:.0} ms first, {:.0} ms kept (flags {:#x}, {} iterations)",
                    sharpened[0], sharpened[1], plan.flags, plan.iterations
                );
                // In speed_budgets::ROWS order.
                let measured = [
                    alone,
                    measure_cold,
                    measure_warm,
                    sharpened[0],
                    sharpened[1],
                    mask_on,
                    mask_off,
                    pan_step,
                    eyes,
                    frame,
                    look_grain,
                    tone_first,
                    tone_moved,
                    tone_kept,
                    tone_drag,
                    dehaze_first,
                    dehaze_tick,
                    blacks_first,
                    blacks_tick,
                    whites_first,
                    whites_tick,
                    judged_tick,
                    // Noise Reduction's, measured below.
                    0.0,
                    0.0,
                ];
                rounds.push((name, [w, h], measured));
                reset();
            }
        }
        // Noise Reduction's rows, after every other row, on devices of their
        // own: on OpenGL its passes left the driver holding memory, and the
        // next device's first render in the same round (Vulkan's "theirs
        // alone" at 6960 px) took twice as long. One person's app runs on one
        // backend; that was this test's order, not the app's.
        let mut to_fill = rounds.iter_mut();
        for (name, backends) in std::iter::repeat_n(all_backends.clone(), repeats).flatten() {
            let mut desc = argentum_engine::gpu_instance::instance_descriptor();
            desc.backends = backends;
            let Some(ctx) = device_on(wgpu::Instance::new(desc), false) else {
                continue;
            };
            ctx.pipelines.select(engine);
            for &[w, h] in &sizes {
                let (base, processor, input, gf, dehaze) = speed_photo(&ctx, w, h);
                photo += 1;
                // Moved with no region: its pass, sharpening again on what it
                // made, theirs - a tick of its slider at fit, and its release
                // at 100%. Then a tick of its drag at 100%, with a region,
                // which leaves it to theirs (input_stage.rs).
                let staged_ms = |nr: f32, roi: Option<crate::gpu_processing::Roi>| {
                    let mut adjustments = crate::image_processing::get_all_adjustments_from_json(
                        &serde_json::json!({ "agSharpen": { "amount": 50 } }),
                        true,
                        crate::as_shot::AsShot::reference(),
                        Default::default(),
                        None,
                    );
                    adjustments.global.luma_noise_reduction = nr;
                    let at = super::super::input_stage::At {
                        px_scale: 1.0,
                        measure_on: &base,
                        measure_key: photo,
                        source: 7,
                        family: 0,
                    };
                    let request = crate::gpu_processing::RenderRequest {
                        adjustments,
                        mask_bitmaps: &[],
                        lut: None,
                        roi,
                    };
                    let started = Instant::now();
                    let (staged, _) = super::super::input_stage::develop(
                        &ctx,
                        &input,
                        w,
                        h,
                        request,
                        &at,
                        Target::Kept,
                    );
                    processor
                        .run(
                            staged.view.as_ref().unwrap_or(&input),
                            &gf,
                            &dehaze,
                            w,
                            h,
                            staged.request,
                            true,
                        )
                        .expect("renders");
                    gpu_ms(&ctx, started)
                };
                let _ = staged_ms(0.30, None);
                let nr_moved = staged_ms(0.35, None);
                let roi = crate::gpu_processing::Roi {
                    x: w / 4,
                    y: h / 4,
                    width: w / 3,
                    height: h / 3,
                };
                let _ = staged_ms(0.40, Some(roi));
                let nr_drag = staged_ms(0.45, Some(roi));
                eprintln!(
                    "{name} {w}x{h}: noise reduction moved {nr_moved:.0} ms, a tick of its drag {nr_drag:.0} ms"
                );
                let (n, s, measured) = to_fill.next().expect("the same rounds as above");
                assert_eq!((*n, *s), (name, [w, h]), "the same rounds as above");
                let rows = speed_budgets::ROWS.len();
                measured[rows - 2] = nr_moved;
                measured[rows - 1] = nr_drag;
                super::super::input_stage::reset();
            }
        }
        let mut breaches = Vec::new();
        for (name, _) in all_backends.iter().copied() {
            for &size in &sizes {
                let ms: Vec<_> = rounds
                    .iter()
                    .filter(|(n, s, _)| *n == name && *s == size)
                    .map(|(.., ms)| *ms)
                    .collect();
                if ms.is_empty() {
                    breaches.push(format!("{name}: no adapter, so nothing checked"));
                    break;
                }
                let fastest = speed_budgets::fastest_ms(&ms);
                eprintln!(
                    "fastest of {}: {}",
                    ms.len(),
                    speed_budgets::table_line(name, size, &fastest)
                );
                breaches.extend(speed_budgets::breaches(name, size, &fastest));
            }
        }
        breaches
    }

    fn all_checks(ctx: &GpuContext) {
        deconvolution_steepens_the_edge(ctx);
        super::super::input_stage::tests::noise_reduction_runs_before_sharpening(ctx);
        super::super::input_stage::tests::a_masks_own_noise_reduction_still_runs(ctx);
        super::super::input_stage::tests::a_non_raw_photo_keeps_its_encoding(ctx);
        super::super::input_stage::tests::a_noise_reduction_drag_leaves_it_to_their_shader(ctx);
        super::super::manual_ca::tests::a_sub_pixel_shift_moves_colour_by_a_fraction(ctx);

        let (w, h) = (128u32, 32u32);
        let px = edge(w, h, 1.5);
        let src = upload(ctx, w, h, &px);
        let mask = Arc::new(MaskBitmap::from_pixel(w, h, image::Luma([255])));
        let mut local = [0.0; MAX_LOCAL];
        local[0] = 0.8;
        let job = Job {
            src: &src,
            source: 0,
            family: 0,
            width: w,
            height: h,
            is_raw: true,
            params: Params {
                usm_radius: 2.0,
                usm_threshold: 0.5,
                local,
                local_radius: [2.0; MAX_LOCAL],
                local_threshold: [0.5; MAX_LOCAL],
                ..Params::default()
            },
            contrast: 0.0,
            usm_contrast: 0.0,
            local_contrast: [0.0; MAX_LOCAL],
            px_scale: 1.0,
            mask_view: MaskView::Off,
            masks: std::slice::from_ref(&mask),
            region: None,
        };
        let got = read(ctx, &run(ctx, &job, Target::Fresh).unwrap(), w, h);
        let mid = (h / 2 * w) as usize;
        assert!(
            steepest(&got[mid..mid + w as usize]) > steepest(&px[mid..mid + w as usize]) * 1.1,
            "a mask's own Sharpen"
        );

        let off = render(
            ctx,
            serde_json::json!({ "agSharpen": { "capture": false } }),
            0,
        );
        let on = render(
            ctx,
            serde_json::json!({ "agSharpen": { "autoRadius": false, "radius": 1.2, "autoContrast": false, "contrast": 0 } }),
            0,
        );
        let steep = |row: &[f32]| {
            row.windows(2)
                .map(|p| (p[1] - p[0]).abs())
                .fold(0.0, f32::max)
        };
        assert!(
            steep(&on) > steep(&off) * 1.15,
            "the whole render comes out sharper"
        );
        let row = render(
            ctx,
            serde_json::json!({ "agSharpen": { "autoContrast": false, "contrast": 10 } }),
            crate::mods::clipping::SHARPEN_MASK,
        );
        assert!(
            row[20] < 0.02 && row[128] > 0.9,
            "the mask view through the whole render"
        );

        // Another thread on the GPU while a photo-sized job runs.
        let (w, h) = (3000u32, 2000u32);
        let px = edge(w, h, 1.2);
        let src = upload(ctx, w, h, &px);
        let stop = Arc::new(AtomicBool::new(false));
        let other = {
            let ctx = ctx.clone();
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    ctx.queue.submit(None);
                    let _ = ctx.device.poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(Duration::from_secs(60)),
                    });
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
        };
        let job = capture_job(&src, w, h, 0.0);
        let _ = read(ctx, &run(ctx, &job, Target::Fresh).unwrap(), 16, 16);
        stop.store(true, Ordering::Release);
        other.join().expect("the other thread must not panic");
    }

    /// Everything the engine does, on OpenGL: deconvolution, a mask's own
    /// Sharpen with a single mask (one layer, which GL cannot view as an
    /// array unless padded), the mask view, and the whole render.
    #[test]
    #[ignore = "needs a GPU with OpenGL; run with --ignored"]
    fn everything_runs_on_opengl() {
        let ctx = gl_device().expect("no OpenGL adapter");
        deconvolution_steepens_the_edge(&ctx);

        let (w, h) = (128u32, 32u32);
        let px = edge(w, h, 1.5);
        let src = upload(&ctx, w, h, &px);
        let mask = Arc::new(MaskBitmap::from_pixel(w, h, image::Luma([255])));
        let mut local = [0.0; MAX_LOCAL];
        local[0] = 0.8;
        let job = Job {
            src: &src,
            source: 0,
            family: 0,
            width: w,
            height: h,
            is_raw: true,
            params: Params {
                usm_radius: 2.0,
                usm_threshold: 0.5,
                local,
                local_radius: [2.0; MAX_LOCAL],
                local_threshold: [0.5; MAX_LOCAL],
                ..Params::default()
            },
            contrast: 0.0,
            usm_contrast: 0.0,
            local_contrast: [0.0; MAX_LOCAL],
            px_scale: 1.0,
            mask_view: MaskView::Off,
            masks: std::slice::from_ref(&mask),
            region: None,
        };
        let got = read(&ctx, &run(&ctx, &job, Target::Fresh).unwrap(), w, h);
        let mid = (h / 2 * w) as usize;
        assert!(steepest(&got[mid..mid + w as usize]) > steepest(&px[mid..mid + w as usize]) * 1.1);

        let row = render(
            &ctx,
            serde_json::json!({ "agSharpen": { "autoContrast": false, "contrast": 10 } }),
            crate::mods::clipping::SHARPEN_MASK,
        );
        assert!(row[20] < 0.02 && row[128] > 0.9, "the mask view on GL");
    }

    /// What crashed the app on a test machine: another thread wanting the GL
    /// context while sharpening ran. Their readback polls and waits, which
    /// holds the context until the GPU is done; behind a whole photo's
    /// deconvolution that was seconds, and wgpu panics after one.
    #[test]
    #[ignore = "needs a GPU with OpenGL; run with --ignored"]
    fn opengl_survives_another_thread_using_the_gpu() {
        let ctx = gl_device().expect("no OpenGL adapter");
        // A 24 MP photo at 100%: on this machine about two seconds of
        // deconvolution, twice what GL lets another thread wait.
        let (w, h) = (6000u32, 4000u32);
        let px = edge(w, h, 1.2);
        let src = upload(&ctx, w, h, &px);

        let stop = Arc::new(AtomicBool::new(false));
        let other = {
            let ctx = ctx.clone();
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("the other thread"),
                    size: 256,
                    usage: wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let mut rounds = 0;
                while !stop.load(Ordering::Acquire) {
                    ctx.queue.write_buffer(&buffer, 0, &[0u8; 256]);
                    ctx.queue.submit(None);
                    let _ = ctx.device.poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(Duration::from_secs(60)),
                    });
                    rounds += 1;
                    std::thread::sleep(Duration::from_millis(5));
                }
                rounds
            })
        };

        let mut job = capture_job(&src, w, h, 0.0);
        job.params.capture_iterations = 40;
        let started = Instant::now();
        let out = run(&ctx, &job, Target::Fresh).expect("work to do");
        let _ = read(&ctx, &out, 16, 16);
        eprintln!(
            "sharpened {w}x{h}, 40 iterations, on GL in {:?}",
            started.elapsed()
        );

        stop.store(true, Ordering::Release);
        let rounds = other.join().expect("the other thread must not panic");
        assert!(rounds > 0);
    }

    /// Where nothing is sharpened the picture comes back bit for bit.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_pass_that_moves_nothing_changes_nothing() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (64u32, 8u32);
        let px: Vec<[f32; 4]> = (0..w * h).map(|_| [0.05, 0.05, 0.05, 1.0]).collect();
        let src = upload(&ctx, w, h, &px);
        let params = Params {
            usm_amount: 1.0,
            usm_radius: 2.0,
            usm_threshold: 0.5,
            ..Params::default()
        };
        let job = Job {
            src: &src,
            source: 0,
            family: 0,
            width: w,
            height: h,
            is_raw: true,
            params,
            contrast: 0.0,
            usm_contrast: 0.0,
            local_contrast: [0.0; MAX_LOCAL],
            px_scale: 1.0,
            mask_view: MaskView::Off,
            masks: &[],
            region: None,
        };
        let got = read(&ctx, &run(&ctx, &job, Target::Fresh).unwrap(), w, h);
        assert_eq!(
            half::f16::from_f32(got[100][1]),
            half::f16::from_f32(0.05),
            "got {:?}",
            got[100]
        );
    }

    /// A mask's own Sharpen lands inside the mask and nowhere else, and a
    /// negative one softens.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_masks_sharpen_stays_inside_the_mask() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (256u32, 64u32);
        let px = edge(w, h, 1.5);
        let src = upload(&ctx, w, h, &px);
        // The top half of the picture.
        let top = MaskBitmap::from_fn(w, h, |_, y| image::Luma([if y < h / 2 { 255 } else { 0 }]));
        let masks = [Arc::new(top)];
        let run_with = |amount: f32| {
            let mut local = [0.0; MAX_LOCAL];
            local[0] = amount;
            let params = Params {
                usm_radius: 2.0,
                usm_threshold: 0.5,
                local,
                local_radius: [2.0; MAX_LOCAL],
                local_threshold: [0.5; MAX_LOCAL],
                ..Params::default()
            };
            let job = Job {
                src: &src,
                source: 0,
                family: 0,
                width: w,
                height: h,
                is_raw: true,
                params,
                contrast: 0.0,
                usm_contrast: 0.0,
                local_contrast: [0.0; MAX_LOCAL],
                px_scale: 1.0,
                mask_view: MaskView::Off,
                masks: &masks,
                region: None,
            };
            read(
                &ctx,
                &run(&ctx, &job, Target::Fresh).expect("work to do"),
                w,
                h,
            )
        };
        let row = |img: &[[f32; 4]], y: u32| img[(y * w) as usize..((y + 1) * w) as usize].to_vec();
        let original = steepest(&row(&px, 8));

        let sharper = run_with(0.8);
        assert!(
            steepest(&row(&sharper, 8)) > original * 1.1,
            "inside the mask: sharper"
        );
        assert_eq!(
            row(&sharper, 56)
                .iter()
                .map(|p| half::f16::from_f32(p[1]))
                .collect::<Vec<_>>(),
            row(&px, 56)
                .iter()
                .map(|p| half::f16::from_f32(p[1]))
                .collect::<Vec<_>>(),
            "outside the mask: untouched"
        );

        let softer = run_with(-0.8);
        assert!(
            steepest(&row(&softer, 8)) < original * 0.9,
            "a negative amount softens"
        );
    }

    /// Each mask's radius is its own, and its eye shows where it lands:
    /// inside it and nowhere else.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_masks_own_radius_and_its_mask_view() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (256u32, 64u32);
        let px = edge(w, h, 1.5);
        let src = upload(&ctx, w, h, &px);
        let top = MaskBitmap::from_fn(w, h, |_, y| image::Luma([if y < h / 2 { 255 } else { 0 }]));
        let masks = [Arc::new(top)];
        let run_with = |radius: f32, mask_view: MaskView| {
            let mut params = Params::default();
            params.local[0] = 0.8;
            params.local_radius[0] = radius;
            let job = Job {
                src: &src,
                source: 0,
                family: 0,
                width: w,
                height: h,
                is_raw: true,
                params,
                contrast: 0.0,
                usm_contrast: 0.0,
                local_contrast: [0.0; MAX_LOCAL],
                px_scale: 1.0,
                mask_view,
                masks: &masks,
                region: None,
            };
            read(
                &ctx,
                &run(&ctx, &job, Target::Fresh).expect("work to do"),
                w,
                h,
            )
        };
        let row = |img: &[[f32; 4]], y: u32| img[(y * w) as usize..((y + 1) * w) as usize].to_vec();
        // How far from the edge the picture moved.
        let reach = |img: &[[f32; 4]]| {
            row(img, 8)
                .iter()
                .zip(row(&px, 8))
                .filter(|(a, b)| (a[1] - b[1]).abs() > 1e-3)
                .count()
        };
        let (fine, wide) = (
            reach(&run_with(0.5, MaskView::Off)),
            reach(&run_with(4.0, MaskView::Off)),
        );
        assert!(
            wide > fine + 8,
            "radius 4 reaches {wide} px, radius 0.5 {fine}"
        );

        let view = run_with(0.5, MaskView::Local(0));
        assert!(
            row(&view, 8).iter().all(|p| p[0] > 0.99),
            "inside the mask: white"
        );
        assert!(
            row(&view, 56).iter().all(|p| p[0] == 0.0),
            "outside it: black"
        );
    }

    fn textured(w: u32, h: u32) -> Vec<[f32; 4]> {
        (0..h)
            .flat_map(|y| {
                (0..w).map(move |x| {
                    let v = 0.3
                        + 0.2 * ((x as f32 * 0.31).sin() * (y as f32 * 0.17).cos())
                        + 0.1 * f32::from(u8::from((x / 37 + y / 23) % 2 == 0));
                    [v, v, v, 1.0]
                })
            })
            .collect()
    }

    /// Panning sharpens only the strips that come into view, and the result
    /// is the one sharpening the whole picture gives.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_panning_matches_sharpening_it_all_at_once() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (2400u32, 1600u32);
        let px = textured(w, h);
        let src = upload(&ctx, w, h, &px);
        let mut job = capture_job(&src, w, h, 0.0);
        job.source = 5;
        job.family = 5;
        let mut last = None;
        for x in [200, 260, 330, 900] {
            job.region = Some([x, 300, 800, 600]);
            last = run(&ctx, &job, Target::Kept);
        }
        {
            let slot = ENGINE.lock().unwrap();
            let kept = &slot.as_ref().unwrap().kept;
            assert_eq!(kept.len(), 1);
            // Margins of 160 around each view, all four taken in.
            assert_eq!(kept[0].done, [40, 140, 1860, 1060]);
        }
        let panned = read(&ctx, &last.unwrap(), w, h);
        job.region = None;
        let whole = read(&ctx, &run(&ctx, &job, Target::Fresh).unwrap(), w, h);
        let mut worst = 0.0f32;
        for y in 300..900 {
            for x in 200..1700 {
                let i = (y * w + x) as usize;
                worst = worst.max((panned[i][1] - whole[i][1]).abs());
            }
        }
        eprintln!("largest difference from a whole render: {worst}");
        assert!(worst < 2.0e-3, "panned result differs by {worst}");
        reset();
    }

    /// Turning the mask view off hands back the sharpened result kept under
    /// it, and the drag preview and the still one do not evict each other.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_mask_view_and_the_drag_preview_keep_the_result() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (512u32, 256u32);
        let src = upload(&ctx, w, h, &textured(w, h));
        let mut still = capture_job(&src, w, h, 0.1);
        still.source = 7;
        still.family = 7;
        let sharpened = run(&ctx, &still, Target::Kept).unwrap();

        let mut mask = capture_job(&src, w, h, 0.1);
        mask.source = 7;
        mask.family = 7;
        mask.mask_view = MaskView::Capture;
        let shown = run(&ctx, &mask, Target::Kept).unwrap();
        assert!(shown != sharpened, "the mask got a texture of its own");
        assert!(run(&ctx, &still, Target::Kept).unwrap() == sharpened);
        assert_eq!(ENGINE.lock().unwrap().as_ref().unwrap().kept.len(), 1);

        let (sw, sh) = (366u32, 183u32);
        let small_src = upload(&ctx, sw, sh, &textured(sw, sh));
        let mut drag = capture_job(&small_src, sw, sh, 0.1);
        drag.source = 8;
        drag.family = 7;
        let dragged = run(&ctx, &drag, Target::Kept).unwrap();
        assert!(run(&ctx, &still, Target::Kept).unwrap() == sharpened);
        assert!(run(&ctx, &drag, Target::Kept).unwrap() == dragged);

        // Another photo: everything of this one goes.
        still.source = 9;
        still.family = 9;
        let _ = run(&ctx, &still, Target::Kept);
        assert_eq!(ENGINE.lock().unwrap().as_ref().unwrap().kept.len(), 1);
        reset();
    }

    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_a_region_leaves_the_rest_of_the_picture_alone() {
        let ctx = device(false).expect("no wgpu adapter");
        let (w, h) = (1400, 64);
        let px = edge(w, h, 1.2);
        let src = upload(&ctx, w, h, &px);
        // Only the right end, which is nowhere near the edge at x = 700.
        let mut job = capture_job(&src, w, h, 0.0);
        job.region = Some([1300, 0, 100, 64]);
        let got = read(&ctx, &run(&ctx, &job, Target::Fresh).unwrap(), w, h);
        let mid = (h / 2 * w) as usize;
        for x in 690..710usize {
            assert_eq!(
                half::f16::from_f32(got[mid + x][1]),
                half::f16::from_f32(px[mid + x][1]),
                "x = {x} was sharpened outside the region"
            );
        }
    }
}
