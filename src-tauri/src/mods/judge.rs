//! The picture judged in Melissa RGB: what the clipping views and the histogram
//! read. Ours, on RAWmakase's rule.
//!
//! RAWmakase 9964cc43 (v0.13.0, #1526 and #1527, MIT):
//! crates/rawmakase-model/src/rendered.rs `Judged`, `ClipSide`, and
//! crates/rawmakase-engine/src/develop/gpu/present.wgsl `melissa`, `luminance` and
//! `count`. Lightroom judges its histogram and its clipping warnings in Melissa
//! RGB: ProPhoto's primaries with the sRGB curve. A colour beyond sRGB is clipped
//! only by its conversion to sRGB for the screen, not by the edit, so a saturated
//! flower the screen shows with a channel at 0 or 255 is not clipped there. Judged
//! on the screen's sRGB, as every view here was until now, it showed as clipped.
//!
//! HOW OURS DOES IT
//!
//! RAWmakase's develop keeps the picture unclamped in linear sRGB to its very end,
//! then encodes it in sRGB for the screen, or in ProPhoto to judge, in a second
//! develop pass over the same samples. Our display chain clamps to sRGB at the tone
//! stage, so our second pass starts there: when a render judges ([`Params::on`]),
//! the main shader runs its display chain (tone mapper, RAW tone, looks, Curves,
//! grading, grain) once for the picture, then once more on the same scene-linear
//! picture in ProPhoto primaries, which leaves it in Melissa RGB. A step that holds
//! a space of its own (DNG Standard's tone in ProPhoto, AgX, a LUT) runs there and
//! hands its result to the second pass in Melissa (`ag_judged_*` in modules.wgsl).
//! Both passes are one loop in the shader, so the chain is in it once: WARP, the
//! DirectX 12 software adapter, blanked every render when the shader carried a
//! second copy of a step (modules.wgsl, `ag_dng_standard`).
//!
//! The judged picture never shows: the photo's pixels are the same with it on or
//! off, and a render that neither shows a clipping view nor counts runs one pass.
//!
//! THE HISTOGRAM
//!
//! With [`Params::count`] on, the main shader counts the judged picture as it
//! renders, into [`Bins`] on the GPU, as RAWmakase's present pass counts its own:
//! every other pixel of every other row (the frame's histogram took one pixel in
//! two), each tile its own pixels only. The 4 KB of counts are read back in place
//! of the whole frame, which is now read back only for the waveform.

use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

use crate::mods::clipping;

/// What a render judges, as `AgJudge` in modules.wgsl lays it out (32 bytes).
#[repr(C)]
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Pod, Zeroable, Default, PartialEq)]
pub struct Params {
    /// 1 when the display chain runs a second time, in ProPhoto, for the views
    /// and the count to judge.
    pub on: u32,
    /// 1 when the judged picture is counted into [`Bins`].
    pub count: u32,
    _pad0: u32,
    _pad1: u32,
    /// The tile's own pixels, in the tile: `x0 <= x < x1`, `y0 <= y < y1`. A tile
    /// renders an overlap around them that the next tile renders as its own.
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Params {
    /// What a render shown in `show_clipping` judges, counting when `count`.
    pub fn of_render(show_clipping: u32, count: bool) -> Self {
        Self {
            on: u32::from(judges(show_clipping) || count),
            count: u32::from(count),
            ..Self::default()
        }
    }

    /// The same for the tile whose own pixels are `[x0, y0, x1, y1]` within it.
    pub fn for_tile(self, [x0, y0, x1, y1]: [u32; 4]) -> Self {
        Self {
            x0,
            y0,
            x1,
            y1,
            ..self
        }
    }
}

/// Whether the view `show_clipping` judges the picture: the clipping warnings
/// and the white and black point views, not the sharpening masks.
pub fn judges(show_clipping: u32) -> bool {
    (clipping::ALL..=clipping::BLACK_POINT).contains(&show_clipping)
}

/// The main shader's pipeline constant that lets the second pass run
/// (`AG_JUDGE` in shader.wgsl).
pub const OVERRIDE: &str = "AG_JUDGE";

/// Whether the second pass can run on this adapter. Not on WARP, the DirectX
/// 12 software adapter a Windows computer without a graphics driver falls back
/// to: it returned a black image for every render with the masks' loops nested
/// in the loop of two passes, and timed out with the chain written twice. There
/// the shader is built without it, as one pass, and the views and the histogram
/// judge the picture on screen, as they did before.
pub fn runs_on(info: &wgpu::AdapterInfo) -> bool {
    !(info.backend == wgpu::Backend::Dx12 && info.device_type == wgpu::DeviceType::Cpu)
}

/// The main pipeline's constants: `theirs`, and the second pass turned off
/// where it cannot run.
pub fn shader_constants(
    theirs: &[(&'static str, f64)],
    info: &wgpu::AdapterInfo,
) -> Vec<(&'static str, f64)> {
    let mut constants = theirs.to_vec();
    if !runs_on(info) {
        constants.push((OVERRIDE, 0.0));
    }
    constants
}

/// Bins per channel.
pub const LEVELS: usize = 256;
/// Red, green, blue and their luminance, as the histogram panel draws them.
pub const CHANNELS: usize = 4;
/// The counts' size on the GPU and in their readback.
pub const BYTES: u64 = (CHANNELS * LEVELS * std::mem::size_of::<u32>()) as u64;

/// The counts, `ag_bins` in modules.wgsl: one buffer per processor, cleared by a
/// render that counts.
pub struct Bins {
    buffer: wgpu::Buffer,
}

impl Bins {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Judged Histogram Bins"),
                size: BYTES,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    /// Its entry in the main shader's layout, at `binding`.
    pub fn layout_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
        wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(BYTES),
            },
            count: None,
        }
    }

    /// Its entry in the main shader's bind group, at `binding`.
    pub fn bind_entry(&self, binding: u32) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding,
            resource: self.buffer.as_entire_binding(),
        }
    }

    /// Empties it, before the first tile of a render that counts.
    pub fn clear(&self, queue: &wgpu::Queue) {
        queue.write_buffer(&self.buffer, 0, &[0u8; BYTES as usize]);
    }

    /// Copies the counts into `readback`, [`BYTES`] long.
    pub fn copy_to(&self, encoder: &mut wgpu::CommandEncoder, readback: &wgpu::Buffer) {
        encoder.copy_buffer_to_buffer(&self.buffer, 0, readback, 0, BYTES);
    }
}

#[cfg(test)]
impl Bins {
    /// The counts now, read back and waited for: for tests.
    pub fn read(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> [[u32; LEVELS]; CHANNELS] {
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Judged Histogram Bins Test Readback"),
            size: BYTES,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        self.copy_to(&mut encoder, &readback);
        queue.submit(Some(encoder.finish()));
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.expect("maps"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("polls");
        let counts = counts_of(&readback.slice(..).get_mapped_range());
        readback.unmap();
        counts
    }
}

/// The counts as read back, one `[u32; LEVELS]` per channel.
pub fn counts_of(bytes: &[u8]) -> [[u32; LEVELS]; CHANNELS] {
    let mut out = [[0u32; LEVELS]; CHANNELS];
    for (i, word) in bytes
        .as_chunks::<4>()
        .0
        .iter()
        .take(CHANNELS * LEVELS)
        .enumerate()
    {
        out[i / LEVELS][i % LEVELS] = u32::from_le_bytes(*word);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout `AgJudge` in modules.wgsl reads: eight words.
    #[test]
    fn only_warp_builds_the_shader_without_the_second_pass() {
        let info = |backend, device_type| wgpu::AdapterInfo {
            backend,
            device_type,
            name: String::new(),
            vendor: 0,
            device: 0,
            device_pci_bus_id: String::new(),
            driver: String::new(),
            driver_info: String::new(),
            subgroup_min_size: 4,
            subgroup_max_size: 4,
            transient_saves_memory: false,
        };
        let warp = info(wgpu::Backend::Dx12, wgpu::DeviceType::Cpu);
        assert_eq!(
            shader_constants(&[("X", 1.0)], &warp),
            [("X", 1.0), (OVERRIDE, 0.0)]
        );
        for judged in [
            info(wgpu::Backend::Dx12, wgpu::DeviceType::IntegratedGpu),
            info(wgpu::Backend::Vulkan, wgpu::DeviceType::Cpu),
            info(wgpu::Backend::Metal, wgpu::DeviceType::IntegratedGpu),
            info(wgpu::Backend::Gl, wgpu::DeviceType::DiscreteGpu),
        ] {
            assert!(shader_constants(&[], &judged).is_empty(), "{judged:?}");
        }
    }

    #[test]
    fn the_params_are_the_shaders_eight_words() {
        assert_eq!(std::mem::size_of::<Params>(), 32);
        let p = Params::of_render(clipping::ALL, true).for_tile([1, 2, 3, 4]);
        let words: &[u32] = bytemuck::cast_slice(std::slice::from_ref(&p));
        assert_eq!(words, [1, 1, 0, 0, 1, 2, 3, 4]);
    }

    /// The warnings and the point views judge; off and the sharpening masks
    /// don't, and a render judges only when one of them shows or it counts.
    #[test]
    fn only_the_clipping_views_and_the_count_judge() {
        for mode in [
            clipping::ALL,
            clipping::RED,
            clipping::GREEN,
            clipping::BLUE,
            clipping::WHITE_POINT,
            clipping::BLACK_POINT,
        ] {
            assert!(judges(mode), "{mode}");
            assert_eq!(Params::of_render(mode, false).on, 1);
        }
        for mode in [
            clipping::OFF,
            clipping::SHARPEN_MASK,
            clipping::SHARPEN_MASK_USM,
            clipping::SHARPEN_MASK_LOCAL,
        ] {
            assert!(!judges(mode), "{mode}");
            assert_eq!(Params::of_render(mode, false), Params::default());
            assert_eq!(Params::of_render(mode, true).on, 1, "counting judges");
        }
    }

    #[test]
    fn counts_come_back_by_channel() {
        let mut words = vec![0u32; CHANNELS * LEVELS];
        words[3] = 7;
        words[LEVELS + 255] = 2;
        words[3 * LEVELS] = 9;
        let counts = counts_of(bytemuck::cast_slice(&words));
        assert_eq!(counts[0][3], 7);
        assert_eq!(counts[1][255], 2);
        assert_eq!(counts[3][0], 9);
        assert_eq!(counts.iter().flatten().sum::<u32>(), 18);
    }
}

/// Through the real shader, on a GPU: `cargo test --lib judge::gpu -- --ignored`.
#[cfg(test)]
mod gpu {
    use super::*;
    use crate::image_processing::GpuContext;
    use crate::mods::dng_standard::gpu::{centre, device, image_of};
    use crate::mods::export_precision::HighPrecisionRenderer;
    use serde_json::json;

    /// Black, blown, mid grey, then saturated colours inside ProPhoto that the
    /// screen's sRGB clips: a deep red with no blue in sRGB, a bright red past
    /// sRGB's red, a green with no blue, a blue with no red.
    const PATCHES: [[f32; 3]; 7] = [
        [0.0, 0.0, 0.0],
        [3.0, 3.0, 3.0],
        [0.18, 0.18, 0.18],
        [0.5, 0.02, 0.0],
        [1.5, 0.1, 0.05],
        [0.02, 0.5, 0.0],
        [0.0, 0.02, 0.6],
    ];
    const BLACK: usize = 0;
    const BLOWN: usize = 1;
    const GREY: usize = 2;
    const SATURATED: std::ops::Range<usize> = 3..7;

    /// The edit, in `view`, counting when `count`; the picture and the counts.
    fn render(
        (ctx, renderer): &(GpuContext, HighPrecisionRenderer),
        view: u32,
        count: bool,
    ) -> (Vec<[f32; 3]>, [[u32; LEVELS]; CHANNELS]) {
        let image = image_of(&PATCHES);
        let mut adjustments = crate::image_processing::get_all_adjustments_from_json(
            &json!({
                "rawToneRendering": "default",
                "agSharpen": { "capture": false, "amount": 0 },
                "showClipping": view,
            }),
            true,
            crate::as_shot::AsShot::reference(),
            Default::default(),
            None,
        );
        adjustments.global.ag_judge.count = u32::from(count);
        let out = renderer
            .render(
                &image,
                crate::gpu_processing::RenderRequest {
                    adjustments,
                    mask_bitmaps: &[],
                    lut: None,
                    roi: None,
                },
            )
            .expect("renders")
            .to_rgba32f();
        let counts = renderer.processor().ag_bins.read(&ctx.device, &ctx.queue);
        (
            (0..PATCHES.len()).map(|i| centre(&out, i)).collect(),
            counts,
        )
    }

    fn renderer() -> (GpuContext, HighPrecisionRenderer) {
        let ctx = device().expect("no wgpu adapter");
        let renderer = HighPrecisionRenderer::new(&ctx, 64, 8).expect("renderer");
        (ctx, renderer)
    }

    fn clipped_on_screen(c: [f32; 3]) -> bool {
        c.iter().any(|&v| !(0.002..=0.998).contains(&v))
    }

    /// The reported case: a saturated colour the screen clips is not marked, as
    /// it is not clipped in Melissa RGB, while black and a blown white still are.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_saturated_colours_inside_prophoto_are_not_marked() {
        let renderer = renderer();
        let (screen, _) = render(&renderer, clipping::OFF, false);
        let (warned, _) = render(&renderer, clipping::ALL, false);
        for i in SATURATED {
            assert!(
                clipped_on_screen(screen[i]),
                "patch {i} is not clipped on screen ({:?}): this proves nothing",
                screen[i]
            );
            assert_eq!(warned[i], screen[i], "patch {i} marked as clipped");
        }
        assert_eq!(warned[GREY], screen[GREY]);
        assert_eq!(warned[BLACK], [0.0, 0.0, 1.0], "black is crushed");
        assert_eq!(warned[BLOWN], [1.0, 0.0, 0.0], "white is blown");

        // The white and black point views judge the same way.
        let (white, _) = render(&renderer, clipping::WHITE_POINT, false);
        let (black, _) = render(&renderer, clipping::BLACK_POINT, false);
        for i in SATURATED.chain([GREY]) {
            assert_eq!(white[i], [0.0; 3], "patch {i} lit in the white point view");
            assert_eq!(black[i], [1.0; 3], "patch {i} lit in the black point view");
        }
        assert_eq!(white[BLOWN], [1.0; 3]);
        assert_eq!(black[BLACK], [0.0; 3]);
    }

    /// The photo's own pixels are the same whether the render judges it or not.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_judging_leaves_the_photo_as_it_was() {
        let renderer = renderer();
        let (plain, _) = render(&renderer, clipping::OFF, false);
        let (counted, _) = render(&renderer, clipping::OFF, true);
        assert_eq!(plain, counted);
    }

    /// The histogram counts every other pixel of every other row in Melissa RGB:
    /// a grey where the screen has it, and only black at 0 and only the blown
    /// white at 255, where the screen's sRGB put the saturated colours there too.
    #[test]
    #[ignore = "needs a GPU; run with --ignored"]
    fn gpu_the_histogram_counts_the_judged_picture() {
        let renderer = renderer();
        let (screen, counts) = render(&renderer, clipping::OFF, true);
        let per_patch = 4 * 4;
        let total = per_patch * PATCHES.len() as u32;
        for (c, channel) in counts.iter().enumerate() {
            assert_eq!(channel.iter().sum::<u32>(), total, "channel {c}");
        }
        for c in 0..3 {
            assert_eq!(counts[c][0], per_patch, "channel {c} at 0: black alone");
            assert_eq!(counts[c][255], per_patch, "channel {c} at 255: white alone");
            let grey = (screen[GREY][c] * 255.0).round() as usize;
            assert!(
                counts[c][grey] >= per_patch,
                "channel {c}: grey not at the screen's {grey}"
            );
        }
        let (_, again) = render(&renderer, clipping::OFF, false);
        assert_eq!(
            again, counts,
            "a render that does not count leaves the counts"
        );
    }
}
