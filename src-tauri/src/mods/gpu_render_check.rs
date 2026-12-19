//! A render that hit a GPU error fails, instead of its tiles being written
//! as they came. RapidRAW's, as ours.
//!
//! A GPU error that nothing is waiting for is only logged (the device's
//! `on_uncaptured_error`), and the render goes on and hands back pixels the
//! GPU never finished: an export would write them. Every render runs inside
//! error scopes; an error caught there makes it an error, and the kept
//! processor and image cache are dropped, so the next render builds them
//! again.

use crate::AppState;

// RapidRAW 7ad221218: src-tauri/src/render/gpu/context.rs (capture_errors)
fn capture_errors<T>(device: &wgpu::Device, run: impl FnOnce() -> T) -> (T, Option<wgpu::Error>) {
    let out_of_memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let output = run();
    let internal = pollster::block_on(internal.pop());
    let invalid = pollster::block_on(invalid.pop());
    let error = pollster::block_on(out_of_memory.pop())
        .or(invalid)
        .or(internal);
    (output, error)
}

/// `render`'s result, or the GPU error it ran into: then `discard` is called
/// (to drop what the render left on the GPU) and the render's own result,
/// good or not, is thrown away.
// RapidRAW 7ad221218: src-tauri/src/render/gpu/output.rs (checked)
pub fn checked<T>(
    device: &wgpu::Device,
    render: impl FnOnce() -> Result<T, String>,
    discard: impl FnOnce(),
) -> Result<T, String> {
    match capture_errors(device, render) {
        (_, Some(error)) => {
            log::error!("Discarding a GPU render that failed: {}", error);
            discard();
            Err(error.to_string())
        }
        (result, None) => result,
    }
}

/// Drops the kept processor and image cache, with the turn held (mods/gl_turn.rs).
pub fn reset_render_state(device: &wgpu::Device, state: &tauri::State<AppState>) {
    let _turn = crate::mods::gl_turn::take(device);
    *crate::gpu_processing::lock_processor(state) = None;
    crate::mods::gl_turn::clear_image_cache(state);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A buffer no usage is asked of: the GPU's validation refuses it, and
    /// nothing but an error scope would hear.
    fn a_validation_error(device: &wgpu::Device) {
        let _ = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("refused"),
            size: 16,
            usage: wgpu::BufferUsages::empty(),
            mapped_at_creation: false,
        });
    }

    #[test]
    fn a_render_that_hit_a_gpu_error_fails_though_it_returned_pixels() {
        let Some(gpu) = crate::mods::capture_bake::test_device() else {
            eprintln!("no GPU here: skipped");
            return;
        };
        let mut discarded = false;
        let failed = checked(
            &gpu.device,
            || {
                a_validation_error(&gpu.device);
                Ok(vec![1u8, 2, 3])
            },
            || discarded = true,
        );
        assert!(failed.is_err(), "the render went on with a GPU error");
        assert!(discarded, "what the render left was kept");
    }

    #[test]
    fn a_render_without_a_gpu_error_is_untouched() {
        let Some(gpu) = crate::mods::capture_bake::test_device() else {
            eprintln!("no GPU here: skipped");
            return;
        };
        let ok = checked(&gpu.device, || Ok(vec![1u8, 2, 3]), || panic!("discarded"));
        assert_eq!(ok.unwrap(), vec![1, 2, 3]);
        let own_error = checked::<()>(&gpu.device, || Err("its own".into()), || panic!());
        assert_eq!(own_error.unwrap_err(), "its own");
    }
}
