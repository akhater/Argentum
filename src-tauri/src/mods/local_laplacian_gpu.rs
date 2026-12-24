//! Shadows and Highlights' base map filtered on the GPU: the local Laplacian filter of
//! the engine's `rm_local_tone` (`map.rs` `laplacian_base`), every reference level at
//! once, in one submission. A map it cannot take (past the device's limits) or a GPU
//! error falls back to the CPU's filter, which gives the same values (the test below
//! holds them together).
//!
//! On the 512 px map a slider that moves Exposure makes again, this is where most of
//! the map's time went on the CPU (see the PR's measurements, and `where_the_time_goes`
//! in sharpen_gpu.rs: "local tone first" and "Exposure moved").
//!
//! RAWmakase b7741a7d (MIT), `crates/rawmakase-engine/src/develop/gpu/local_laplacian.rs`
//! and `local_laplacian.wgsl` (`shaders/local_laplacian.wgsl` here), as written there,
//! with `LocalLaplacianParams` from their `gpu/uniforms.rs`. Changed in the copy: their
//! submit and wait helpers (`submit_on`, `wait_on`, their surface lock) are a plain
//! submit and [`wait`]; their buffer-dropping hook on a device cache clear is not
//! needed (one [`Shared`] runner per GPU context, made with its pipelines).

use anyhow::{Context, Result};
use std::sync::mpsc;
use std::time::Duration;

const STEP: f32 = 0.5;
const INV_STEP: f32 = 1.0 / STEP;
const NEG_HALF_INV_SIGMA2: f32 = -0.5
    / (argentum_engine::rm_local_tone::LAPLACIAN_SIGMA
        * argentum_engine::rm_local_tone::LAPLACIAN_SIGMA);

/// `Params` in `local_laplacian.wgsl` (64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct LocalLaplacianParams {
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    src_off: u32,
    dst_off: u32,
    src_stride: u32,
    dst_stride: u32,
    aux_off: u32,
    count: u32,
    sym: u32,
    pad0: u32,
    first: f32,
    step: f32,
    inv_step: f32,
    neg_half_inv_sigma2: f32,
}

/// Waits for `submission` in waits of a fifth of a second at most, two seconds in all.
fn wait(device: &wgpu::Device, submission: wgpu::SubmissionIndex) -> Result<()> {
    let started = std::time::Instant::now();
    loop {
        match device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission.clone()),
            timeout: Some(Duration::from_millis(200)),
        }) {
            Err(wgpu::PollError::Timeout) if started.elapsed() < Duration::from_secs(2) => {}
            Err(err) => return Err(anyhow::anyhow!("Local Laplacian GPU wait: {err:?}")),
            Ok(_) => return Ok(()),
        }
    }
}

/// The filter one GPU context's preview processors share (`GpuPipelines::laplacian`).
/// Its pipelines compile on a thread of their own when the context's pipelines are
/// built, so no render waits for them: until they are ready, or once the GPU filter
/// has failed, every map is filtered on the CPU.
#[derive(Default)]
pub struct Shared {
    runner: std::sync::OnceLock<std::sync::Mutex<LocalLaplacian>>,
    off: std::sync::atomic::AtomicBool,
}

impl Shared {
    /// A filter whose pipelines start compiling now, on `device`.
    pub fn start(device: &wgpu::Device) -> std::sync::Arc<Self> {
        let shared = std::sync::Arc::new(Self::default());
        let (slot, device) = (std::sync::Arc::clone(&shared), device.clone());
        let spawned = std::thread::Builder::new()
            .name("local-laplacian-compile".into())
            .spawn(move || {
                // Compiling is GPU use (mods/gl_turn.rs).
                let _turn = crate::mods::gl_turn::take(&device);
                let _ = slot
                    .runner
                    .set(std::sync::Mutex::new(LocalLaplacian::new(&device)));
            });
        if let Err(err) = spawned {
            log::warn!("Shadows and Highlights' map on the CPU: {err}");
            shared.off.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        shared
    }

    /// The filtered map, or `None` for the CPU's: not compiled yet, past the device's
    /// limits, or the GPU failed (and every later map is the CPU's).
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        logs: &[f32],
        w: usize,
        h: usize,
        levels: usize,
        sym: bool,
    ) -> Option<Vec<f32>> {
        use std::sync::atomic::Ordering::Relaxed;
        if self.off.load(Relaxed) {
            return None;
        }
        let mut runner = self
            .runner
            .get()?
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match runner.run(device, queue, logs, w, h, levels, sym) {
            Ok(out) => out,
            Err(err) => {
                log::warn!("Shadows and Highlights' map on the CPU from now on: {err:#}");
                self.off.store(true, Relaxed);
                None
            }
        }
    }

    /// Waits until the pipelines are compiled, for tests that time or compare the GPU
    /// filter.
    #[cfg(test)]
    pub fn wait_until_ready(&self) {
        let started = std::time::Instant::now();
        while self.runner.get().is_none() {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "still compiling"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

struct Buffers {
    gauss: wgpu::Buffer,
    remapped: wgpu::Buffer,
    scratch: wgpu::Buffer,
    ping: wgpu::Buffer,
    pong: wgpu::Buffer,
    readback: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    /// Cached bind groups for each distinct `(buf0, buf1, buf2, buf3)` role:
    /// 0: gauss down_h (`gauss -> scratch`)
    /// 1: gauss down_v (`scratch -> gauss`)
    /// 2: remap (`gauss -> remapped`)
    /// 3: remapped down_h (`remapped -> scratch`)
    /// 4: remapped down_v (`scratch -> remapped`)
    /// 5: collapse initial (`gauss, remapped, gauss -> pong`)
    /// 6: collapse pong->ping (`gauss, remapped, pong -> ping`)
    /// 7: collapse ping->pong (`gauss, remapped, ping -> pong`)
    groups: [wgpu::BindGroup; 8],
}

pub struct LocalLaplacian {
    layout: wgpu::BindGroupLayout,
    remap: wgpu::ComputePipeline,
    down_h: wgpu::ComputePipeline,
    down_v: wgpu::ComputePipeline,
    collapse: wgpu::ComputePipeline,
    uniform_align: u32,
    buffers: Option<Buffers>,
}

impl LocalLaplacian {
    pub fn new(device: &wgpu::Device) -> Self {
        let storage = |binding, read_only| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let uniform_size =
            wgpu::BufferSize::new(std::mem::size_of::<LocalLaplacianParams>() as u64);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Local Laplacian bindings"),
            entries: &[
                storage(0, true),
                storage(1, true),
                storage(2, true),
                storage(3, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: uniform_size,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Local Laplacian pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Local Laplacian shader"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../shaders/local_laplacian.wgsl").into(),
            ),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let min_align = device.limits().min_uniform_buffer_offset_alignment.max(1);
        let uniform_align =
            (std::mem::size_of::<LocalLaplacianParams>() as u32).next_multiple_of(min_align);
        Self {
            layout,
            remap: pipeline("remap"),
            down_h: pipeline("down_h"),
            down_v: pipeline("down_v"),
            collapse: pipeline("collapse_level"),
            uniform_align,
            buffers: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ensure_buffers(
        &mut self,
        device: &wgpu::Device,
        gauss_bytes: u64,
        remapped_bytes: u64,
        scratch_bytes: u64,
        plane_bytes: u64,
        uniform_bytes: u64,
    ) {
        let fits = self.buffers.as_ref().is_some_and(|b| {
            b.gauss.size() >= gauss_bytes
                && b.remapped.size() >= remapped_bytes
                && b.scratch.size() >= scratch_bytes
                && b.ping.size() >= plane_bytes
                && b.pong.size() >= plane_bytes
                && b.readback.size() >= plane_bytes
                && b.uniforms.size() >= uniform_bytes
        });
        if !fits {
            // Preserve existing buffers that already fit so a slightly higher `count`
            // only reallocates the buffers that actually grew, and drop replaced ones
            // before allocating to avoid doubling peak VRAM.
            let prev = self.buffers.take();
            let reuse_or =
                |old: Option<wgpu::Buffer>, need: u64, label: &str, usage: wgpu::BufferUsages| {
                    if let Some(b) = old
                        && b.size() >= need
                    {
                        return b;
                    }
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some(label),
                        size: need.next_multiple_of(4).max(16),
                        usage,
                        mapped_at_creation: false,
                    })
                };
            let (p_gauss, p_rem, p_scr, p_ping, p_pong, p_rb, p_uni) = match prev {
                Some(b) => (
                    Some(b.gauss),
                    Some(b.remapped),
                    Some(b.scratch),
                    Some(b.ping),
                    Some(b.pong),
                    Some(b.readback),
                    Some(b.uniforms),
                ),
                None => (None, None, None, None, None, None, None),
            };
            let rw = wgpu::BufferUsages::STORAGE;
            let gauss = reuse_or(
                p_gauss,
                gauss_bytes,
                "Local Laplacian gauss",
                rw | wgpu::BufferUsages::COPY_DST,
            );
            let remapped = reuse_or(p_rem, remapped_bytes, "Local Laplacian remapped", rw);
            let scratch = reuse_or(p_scr, scratch_bytes, "Local Laplacian scratch", rw);
            let ping = reuse_or(
                p_ping,
                plane_bytes,
                "Local Laplacian ping",
                rw | wgpu::BufferUsages::COPY_SRC,
            );
            let pong = reuse_or(
                p_pong,
                plane_bytes,
                "Local Laplacian pong",
                rw | wgpu::BufferUsages::COPY_SRC,
            );
            let readback = reuse_or(
                p_rb,
                plane_bytes,
                "Local Laplacian readback",
                wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            );
            let uniforms = reuse_or(
                p_uni,
                uniform_bytes,
                "Local Laplacian uniforms",
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            );
            let uniform_binding = wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &uniforms,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<LocalLaplacianParams>() as u64),
            });
            let make_group = |label: &str,
                              b0: &wgpu::Buffer,
                              b1: &wgpu::Buffer,
                              b2: &wgpu::Buffer,
                              b3: &wgpu::Buffer| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: b0.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: b1.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: b2.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: b3.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: uniform_binding.clone(),
                        },
                    ],
                })
            };
            // Bindings 1 and 2 are unused by `remap`/`down_h`/`down_v`; bind non-aliasing
            // read-only buffers (`ping`/`pong`) so wgpu's hazard tracker sees no conflict.
            let groups = [
                make_group("LL gauss down_h", &gauss, &ping, &pong, &scratch),
                make_group("LL gauss down_v", &scratch, &ping, &pong, &gauss),
                make_group("LL remap", &gauss, &ping, &pong, &remapped),
                make_group("LL remapped down_h", &remapped, &ping, &pong, &scratch),
                make_group("LL remapped down_v", &scratch, &ping, &pong, &remapped),
                make_group("LL collapse init", &gauss, &remapped, &gauss, &pong),
                make_group("LL collapse pong->ping", &gauss, &remapped, &pong, &ping),
                make_group("LL collapse ping->pong", &gauss, &remapped, &ping, &pong),
            ];
            self.buffers = Some(Buffers {
                gauss,
                remapped,
                scratch,
                ping,
                pong,
                readback,
                uniforms,
                groups,
            });
        }
    }

    /// Runs `laplacian_filter(logs, w, h, levels, sym)` on the GPU. Returns `Ok(None)` if
    /// the problem exceeds device limits so the caller can fall back to CPU transparently.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        logs: &[f32],
        w: usize,
        h: usize,
        levels: usize,
        sym: bool,
    ) -> Result<Option<Vec<f32>>> {
        if w == 0 || h == 0 || levels == 0 || logs.len() != w * h {
            return Ok(Some(logs.to_vec()));
        }
        let (lo, hi) = logs
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        if !lo.is_finite() || !hi.is_finite() || hi <= lo {
            return Ok(Some(logs.to_vec()));
        }
        let first = (lo / STEP).floor() * STEP;
        let count = (((hi - first) / STEP).ceil().clamp(0., 256.) as usize).saturating_add(1);

        // Compute pyramid dimensions and per-level offsets within one slice.
        let mut dims = Vec::with_capacity(levels + 1);
        let mut offs = Vec::with_capacity(levels + 1);
        let (mut cw, mut ch) = (w as u32, h as u32);
        let mut slice_len = 0u64;
        for _ in 0..=levels {
            dims.push((cw, ch));
            offs.push(slice_len as u32);
            slice_len += cw as u64 * ch as u64;
            cw = cw.div_ceil(2);
            ch = ch.div_ceil(2);
        }

        let limits = device.limits();
        let max_binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let max_wg = limits.max_compute_workgroups_per_dimension;
        let plane_elems = w as u64 * h as u64;
        let gauss_bytes = slice_len * 4;
        let remapped_bytes = count as u64 * slice_len * 4;
        let scratch_elems = dims[1].0 as u64 * dims[0].1 as u64;
        let scratch_bytes = count as u64 * scratch_elems * 4;
        let plane_bytes = plane_elems * 4;
        if count as u32 > max_wg
            || (w as u32).div_ceil(16) > max_wg
            || (h as u32).div_ceil(16) > max_wg
            || remapped_bytes > max_binding
            || scratch_bytes > max_binding
            || gauss_bytes > max_binding
            || plane_bytes > max_binding
            || slice_len * count as u64 > u32::MAX as u64
        {
            return Ok(None);
        }

        // Build the dynamic uniform table for every dispatch in one contiguous upload.
        let total_dispatches = levels * 2 + 1 + levels * 2 + levels;
        let align = self.uniform_align as usize;
        let mut uniform_bytes = vec![0u8; total_dispatches * align];
        let mut slot = 0usize;
        let mut push_u = |p: LocalLaplacianParams| -> u32 {
            let off = slot * align;
            let bytes = bytemuck::bytes_of(&p);
            uniform_bytes[off..off + bytes.len()].copy_from_slice(bytes);
            slot += 1;
            off as u32
        };

        let sym_u = sym as u32;
        let base_params = LocalLaplacianParams {
            sym: sym_u,
            first,
            step: STEP,
            inv_step: INV_STEP,
            neg_half_inv_sigma2: NEG_HALF_INV_SIGMA2,
            ..Default::default()
        };

        let mut gauss_down_offs = Vec::with_capacity(levels);
        for l in 0..levels {
            let (sw, sh) = dims[l];
            let (dw, dh) = dims[l + 1];
            let h_off = push_u(LocalLaplacianParams {
                src_w: sw,
                src_h: sh,
                dst_w: dw,
                dst_h: sh,
                src_off: offs[l],
                dst_off: 0,
                src_stride: 0,
                dst_stride: 0,
                count: 1,
                ..base_params
            });
            let v_off = push_u(LocalLaplacianParams {
                src_w: dw,
                src_h: sh,
                dst_w: dw,
                dst_h: dh,
                src_off: 0,
                dst_off: offs[l + 1],
                src_stride: 0,
                dst_stride: 0,
                count: 1,
                ..base_params
            });
            gauss_down_offs.push((h_off, v_off));
        }

        let remap_off = push_u(LocalLaplacianParams {
            src_w: w as u32,
            src_h: h as u32,
            dst_w: w as u32,
            dst_h: h as u32,
            src_off: 0,
            dst_off: 0,
            src_stride: 0,
            dst_stride: slice_len as u32,
            count: count as u32,
            ..base_params
        });

        let mut rem_down_offs = Vec::with_capacity(levels);
        for l in 0..levels {
            let (sw, sh) = dims[l];
            let (dw, dh) = dims[l + 1];
            let scr_stride = dw * sh;
            let h_off = push_u(LocalLaplacianParams {
                src_w: sw,
                src_h: sh,
                dst_w: dw,
                dst_h: sh,
                src_off: offs[l],
                dst_off: 0,
                src_stride: slice_len as u32,
                dst_stride: scr_stride,
                count: count as u32,
                ..base_params
            });
            let v_off = push_u(LocalLaplacianParams {
                src_w: dw,
                src_h: sh,
                dst_w: dw,
                dst_h: dh,
                src_off: 0,
                dst_off: offs[l + 1],
                src_stride: scr_stride,
                dst_stride: slice_len as u32,
                count: count as u32,
                ..base_params
            });
            rem_down_offs.push((h_off, v_off));
        }

        let mut collapse_offs = Vec::with_capacity(levels);
        for (step, l) in (0..levels).rev().enumerate() {
            let (dw, dh) = dims[l];
            let (sw, sh) = dims[l + 1];
            let c_off = push_u(LocalLaplacianParams {
                src_w: sw,
                src_h: sh,
                dst_w: dw,
                dst_h: dh,
                src_off: offs[l + 1],
                dst_off: offs[l],
                src_stride: slice_len as u32,
                dst_stride: 0,
                aux_off: if step == 0 { offs[levels] } else { 0 },
                count: count as u32,
                ..base_params
            });
            collapse_offs.push((step, l, c_off));
        }

        self.ensure_buffers(
            device,
            gauss_bytes,
            remapped_bytes,
            scratch_bytes,
            plane_bytes,
            uniform_bytes.len() as u64,
        );
        let buffers = self.buffers.as_ref().expect("initialized above");
        queue.write_buffer(&buffers.gauss, 0, bytemuck::cast_slice(logs));
        queue.write_buffer(&buffers.uniforms, 0, &uniform_bytes);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Local Laplacian"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Local Laplacian pass"),
                timestamp_writes: None,
            });
            // 1. Gaussian pyramid of `logs`.
            for (l, &(h_off, v_off)) in gauss_down_offs.iter().enumerate() {
                let (_, sh) = dims[l];
                let (dw, dh) = dims[l + 1];
                pass.set_pipeline(&self.down_h);
                pass.set_bind_group(0, &buffers.groups[0], &[h_off]);
                pass.dispatch_workgroups(dw.div_ceil(16), sh.div_ceil(16), 1);
                pass.set_pipeline(&self.down_v);
                pass.set_bind_group(0, &buffers.groups[1], &[v_off]);
                pass.dispatch_workgroups(dw.div_ceil(16), dh.div_ceil(16), 1);
            }
            // 2. Remap `logs` about all `count` reference levels.
            pass.set_pipeline(&self.remap);
            pass.set_bind_group(0, &buffers.groups[2], &[remap_off]);
            pass.dispatch_workgroups(
                (w as u32).div_ceil(16),
                (h as u32).div_ceil(16),
                count as u32,
            );
            // 3. Downsample all `count` remapped pyramids.
            for (l, &(h_off, v_off)) in rem_down_offs.iter().enumerate() {
                let (_, sh) = dims[l];
                let (dw, dh) = dims[l + 1];
                pass.set_pipeline(&self.down_h);
                pass.set_bind_group(0, &buffers.groups[3], &[h_off]);
                pass.dispatch_workgroups(dw.div_ceil(16), sh.div_ceil(16), count as u32);
                pass.set_pipeline(&self.down_v);
                pass.set_bind_group(0, &buffers.groups[4], &[v_off]);
                pass.dispatch_workgroups(dw.div_ceil(16), dh.div_ceil(16), count as u32);
            }
            // 4. Bottom-up fused collapse.
            pass.set_pipeline(&self.collapse);
            for &(step, l, c_off) in &collapse_offs {
                let (dw, dh) = dims[l];
                let group = if step == 0 {
                    &buffers.groups[5]
                } else if step % 2 == 1 {
                    &buffers.groups[6]
                } else {
                    &buffers.groups[7]
                };
                pass.set_bind_group(0, group, &[c_off]);
                pass.dispatch_workgroups(dw.div_ceil(16), dh.div_ceil(16), 1);
            }
        }
        let final_buf = if (levels - 1).is_multiple_of(2) {
            &buffers.pong
        } else {
            &buffers.ping
        };
        encoder.copy_buffer_to_buffer(final_buf, 0, &buffers.readback, 0, plane_bytes);

        // Argentum: submitted and waited for here, in short waits so OpenGL's one context
        // is let go between them (mods/gl_turn.rs, sharpen_gpu.rs wait_briefly).
        let submission = queue.submit(Some(encoder.finish()));
        let (tx, rx) = mpsc::channel();
        buffers
            .readback
            .slice(..plane_bytes)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        let mapped: Result<()> = wait(device, submission).and_then(|_| {
            rx.recv_timeout(Duration::from_secs(1))
                .context("Local Laplacian GPU readback timed out")??;
            Ok(())
        });
        if let Err(err) = mapped {
            buffers.readback.unmap();
            return Err(err);
        }
        let out = {
            let bytes = buffers.readback.slice(..plane_bytes).get_mapped_range();
            bytemuck::cast_slice::<u8, f32>(&bytes[..]).to_vec()
        };
        buffers.readback.unmap();
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use argentum_engine::rm_local_tone::{laplacian_base, laplacian_levels, level};

    /// A device of the first adapter there is; `None` on a machine with none.
    fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::new(argentum_engine::gpu_instance::instance_descriptor());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .ok()
    }

    /// A map's log2 luminance with a photo's range: a sky to a deep shadow, with
    /// edges and fine texture, 13 stops.
    fn photo_logs(w: usize, h: usize) -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                let sky = if y < h as f32 * 0.4 { 0.6 } else { 0.02 };
                let sun = if (x - w as f32 * 0.7).hypot(y - h as f32 * 0.25) < 20. {
                    8.
                } else {
                    0.
                };
                let texture = 1. + 0.3 * ((x * 0.9).sin() * (y * 1.3).cos());
                let shade = if x < w as f32 * 0.2 { 0.003 } else { 1. };
                level((sky + sun) * texture * shade)
            })
            .collect()
    }

    #[test]
    fn the_gpu_filter_gives_the_cpu_s_base() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU adapter: skipped");
            return;
        };
        let mut gpu = LocalLaplacian::new(&device);
        for (w, h) in [(512, 341), (341, 512), (97, 61), (5, 4)] {
            let logs = photo_logs(w, h);
            let cpu = laplacian_base(&logs, w, h);
            let out = gpu
                .run(&device, &queue, &logs, w, h, laplacian_levels(w, h), false)
                .expect("runs")
                .expect("fits");
            let worst = cpu
                .iter()
                .zip(&out)
                .map(|(a, b)| (a - b).abs())
                .fold(0f32, f32::max);
            eprintln!("{w}x{h}: worst difference {worst:.2e} stops");
            assert!(worst < 1e-3, "{w}x{h}: {worst} stops apart");
        }
    }

    #[test]
    fn a_flat_map_comes_back_as_it_was() {
        let Some((device, queue)) = device() else {
            return;
        };
        let logs = vec![level(0.18); 64 * 40];
        let out = LocalLaplacian::new(&device)
            .run(
                &device,
                &queue,
                &logs,
                64,
                40,
                laplacian_levels(64, 40),
                false,
            )
            .expect("runs")
            .expect("fits");
        assert_eq!(out, logs);
    }

    #[test]
    fn params_are_the_shader_s_size() {
        assert_eq!(std::mem::size_of::<LocalLaplacianParams>(), 64);
        let shader = include_str!("../shaders/local_laplacian.wgsl");
        let fields = shader
            .split("struct Params {")
            .nth(1)
            .and_then(|s| s.split('}').next())
            .expect("Params")
            .lines()
            .filter(|l| l.contains(':'))
            .count();
        assert_eq!(fields, 16);
    }

    /// The map's filter alone, the CPU's against the GPU's on each backend: a 512 px
    /// map as a 3:2 photo makes it, the two run in turn, best and median of 25. Run by
    /// hand; the best of many holds up on a busy machine better than one render does.
    #[test]
    #[ignore = "timing; run by hand"]
    fn what_the_map_filter_costs() {
        use std::time::Instant;
        let (w, h) = (512, 341);
        let logs = photo_logs(w, h);
        let levels = laplacian_levels(w, h);
        let stats = |mut t: Vec<f32>| {
            t.sort_by(f32::total_cmp);
            (t[0], t[t.len() / 2])
        };
        for (name, backends) in [
            ("DirectX 12", wgpu::Backends::DX12),
            ("Vulkan", wgpu::Backends::VULKAN),
            ("Metal", wgpu::Backends::METAL),
            ("OpenGL", wgpu::Backends::GL),
        ] {
            let mut desc = argentum_engine::gpu_instance::instance_descriptor();
            desc.backends = backends;
            let instance = wgpu::Instance::new(desc);
            let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default()))
            else {
                continue;
            };
            let Ok((device, queue)) =
                pollster::block_on(adapter.request_device(&Default::default()))
            else {
                continue;
            };
            let started = Instant::now();
            let mut gpu = LocalLaplacian::new(&device);
            let _ = gpu.run(&device, &queue, &logs, w, h, levels, false);
            let compile = started.elapsed().as_secs_f32() * 1000.0;
            let (mut on_cpu, mut on_gpu) = (Vec::new(), Vec::new());
            for _ in 0..25 {
                let started = Instant::now();
                std::hint::black_box(laplacian_base(&logs, w, h));
                on_cpu.push(started.elapsed().as_secs_f32() * 1000.0);
                let started = Instant::now();
                std::hint::black_box(gpu.run(&device, &queue, &logs, w, h, levels, false).ok());
                on_gpu.push(started.elapsed().as_secs_f32() * 1000.0);
            }
            let ((cpu_best, cpu_mid), (gpu_best, gpu_mid)) = (stats(on_cpu), stats(on_gpu));
            println!(
                "{name}: map filter CPU best {cpu_best:.1} ms (median {cpu_mid:.1}), GPU best {gpu_best:.1} ms (median {gpu_mid:.1}); first GPU run with its compile {compile:.0} ms"
            );
        }
    }

    /// The GPU filter's renders against the CPU's on real photos, as the preview makes
    /// them: CIEDE2000 per pixel, mean, p99 and worst, and the most any 8-bit level
    /// moved, for Shadows and Highlights at three exposures. Run by hand: `AG_RAWS` is
    /// a `;`-separated list of RAWs, rendered at a 1600 px long side.
    #[test]
    #[ignore = "reads RAW files; run by hand"]
    fn renders_match_the_cpu_filter_on_real_photos() {
        use crate::gpu_processing::GpuProcessor;
        use crate::mods::render_check::{device, open};
        use argentum_engine::colour::{delta_e2000, lab, srgb_decode};
        let raws = std::env::var("AG_RAWS").expect("set AG_RAWS");
        let ctx = device();
        println!("photo | edit | dE2000 mean | p99 | worst | most levels moved");
        for path in raws.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            let photo = open(path);
            let image = crate::image_processing::downscale_f32_image(&photo.full, 1600, 1600);
            let (w, h) = (image.width(), image.height());
            let processor = || {
                GpuProcessor::new(ctx.clone(), (w + 255) & !255, (h + 255) & !255)
                    .expect("processor")
            };
            let (gpu, cpu) = (processor(), processor());
            gpu.wait_for_gpu_laplacian();
            cpu.laplacian_on_cpu();
            let input = crate::mods::gpu_upload::upload(
                &ctx.device,
                &ctx.queue,
                &image,
                "Input Texture",
                wgpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default());
            let (gf, dehaze) = gpu.build_guided_coeffs(&input, w, h, 1);
            let name = std::path::Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            for (edit, js) in [
                (
                    "S+50 H-50",
                    serde_json::json!({ "shadows": 50, "highlights": -50 }),
                ),
                (
                    "S+50 H-50 Exp+1",
                    serde_json::json!({ "shadows": 50, "highlights": -50, "exposure": 1.0 }),
                ),
                (
                    "S+100 Exp-1",
                    serde_json::json!({ "shadows": 100, "exposure": -1.0 }),
                ),
            ] {
                let render = |processor: &GpuProcessor| {
                    let adjustments = crate::image_processing::get_all_adjustments_from_json(
                        &js,
                        true,
                        photo.shot,
                        Default::default(),
                        None,
                    );
                    let mut request = crate::gpu_processing::RenderRequest {
                        adjustments,
                        mask_bitmaps: &[],
                        lut: None,
                        roi: None,
                    };
                    // No picture: each map made fresh, none kept between the two.
                    processor.prepare_local_tone(&image, None, &mut request);
                    assert_eq!(request.adjustments.global.ag_local_tone.on, 1);
                    let (bytes, ..) = processor
                        .run(&input, &gf, &dehaze, w, h, request, false)
                        .expect("renders");
                    bytes
                };
                let (a, b) = (render(&gpu), render(&cpu));
                assert_eq!(
                    (a.len(), b.len()),
                    ((w * h * 4) as usize, (w * h * 4) as usize)
                );
                let moved = a
                    .iter()
                    .zip(&b)
                    .map(|(p, q)| p.abs_diff(*q))
                    .max()
                    .unwrap_or(0);
                let labs = |px: &[u8]| -> Vec<[f64; 3]> {
                    px.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|p| lab([0, 1, 2].map(|c| srgb_decode(f32::from(p[c]) / 255.0))))
                        .collect()
                };
                let mut de: Vec<f64> = labs(&a)
                    .iter()
                    .zip(&labs(&b))
                    .map(|(p, q)| delta_e2000(*p, *q))
                    .collect();
                let mean = de.iter().sum::<f64>() / de.len() as f64;
                de.sort_by(f64::total_cmp);
                println!(
                    "{name} | {edit} | {mean:.4} | {:.4} | {:.4} | {moved}",
                    de[(de.len() - 1) * 99 / 100],
                    de[de.len() - 1]
                );
            }
        }
    }
}
