//! The native preview surface, configured, and told what its colours are.
//!
//! The preview shader writes sRGB-encoded colours (on Windows converted to
//! the screen's profile first, `display_monitor.rs`). On macOS the surface is
//! a Metal layer, and a layer that names no colour space is shown as the
//! screen's own numbers: on a Display P3 MacBook or iMac every colour came out
//! more saturated than it is. Tagged sRGB, the system converts it to the
//! screen, as it does every other window. Elsewhere nothing changes.
//!
//! Every configure goes through here, so the tag follows every resize and
//! every reconfigure.
//!
//! From RapidRAW `12a47cf3` and `941d9eb7` (`src-tauri/src/platform/monitor.rs`:
//! the macOS `tag_surface`, cut to sRGB, the only space our preview writes;
//! `src-tauri/src/render/gpu/display.rs`: `configure_surface`).

/// Configures `surface` with `config`, then says its colours are sRGB.
pub fn configure(
    surface: &wgpu::Surface<'_>,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) {
    surface.configure(device, config);
    #[cfg(target_os = "macos")]
    tag_srgb(surface);
}

// RapidRAW 941d9eb7: src-tauri/src/platform/monitor.rs (`tag_surface`)
/// The Metal layer under `surface` is tagged sRGB, so macOS converts it to
/// the screen. A surface that is not Metal is left as it is.
#[cfg(target_os = "macos")]
fn tag_srgb(surface: &wgpu::Surface<'_>) {
    use objc2_core_graphics::{CGColorSpace, kCGColorSpaceSRGB};
    // SAFETY: a constant CoreGraphics defines.
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    // SAFETY: the Metal surface is only borrowed for its layer, which wgpu
    // keeps behind a lock, and not kept past this call.
    if let Some(surface) = unsafe { surface.as_hal::<wgpu::hal::api::Metal>() } {
        surface.render_layer().lock().setColorspace(srgb.as_deref());
        // SAFETY: a class method with no arguments; it commits the layer
        // change now rather than at the next run-loop turn.
        unsafe {
            let () = objc2::msg_send![objc2::class!(CATransaction), flush];
        }
    }
}
