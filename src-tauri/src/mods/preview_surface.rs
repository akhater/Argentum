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

/// On a bare Metal layer, no window: wgpu alone leaves it untagged (the
/// bug), our configure tags it sRGB, and a second configure keeps the tag.
#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2_core_graphics::{CGColorSpace, kCGColorSpaceSRGB};
    use objc2_quartz_core::CAMetalLayer;

    #[test]
    fn the_metal_layer_is_tagged_srgb_through_every_configure() {
        let layer = CAMetalLayer::new();
        let mut desc = argentum_engine::gpu_instance::instance_descriptor();
        desc.backends = wgpu::Backends::METAL;
        let instance = wgpu::Instance::new(desc);
        // SAFETY: `layer` is a live CAMetalLayer that outlives the surface,
        // dropped at the end of this test after it.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(
                objc2::rc::Retained::as_ptr(&layer).cast_mut().cast(),
            ))
        }
        .expect("a surface on the layer");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("a Metal adapter");
        let (device, _queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("a device");
        let caps = surface.get_capabilities(&adapter);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: caps.formats[0],
            width: 64,
            height: 64,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        // SAFETY: a constant CoreGraphics defines.
        let srgb = unsafe { kCGColorSpaceSRGB }.to_string();
        let tag = || {
            layer
                .colorspace()
                .and_then(|space| CGColorSpace::name(Some(&*space)))
                .map(|name| name.to_string())
        };

        surface.configure(&device, &config);
        assert_eq!(tag(), None, "wgpu alone tags nothing");
        super::configure(&surface, &device, &config);
        assert_eq!(tag().as_deref(), Some(srgb.as_str()), "tagged sRGB");
        let config = wgpu::SurfaceConfiguration {
            width: 128,
            height: 96,
            ..config
        };
        super::configure(&surface, &device, &config);
        assert_eq!(
            tag().as_deref(),
            Some(srgb.as_str()),
            "still sRGB after a resize"
        );
        drop(surface);
    }
}
