//! On OpenGL, one GPU user at a time. Ours.
//!
//! WHY
//!
//! wgpu's OpenGL backend has one GL context per device, and every call takes it: making a
//! buffer, a submit, a shader compile, a blocking poll (held until the GPU is done). A thread
//! that waits for it longer than wgpu allows panics, "Could not lock adapter context": 1 s with
//! WGL (Windows), 6 s with EGL (Linux) - `CONTEXT_LOCK_TIMEOUT_SECS` in wgpu-hal 29's
//! `gles/wgl.rs` and `gles/egl.rs`. 26.49.4 hit it on Windows: compiling the processor's shaders
//! held the context for seconds while a thread outside the processor's lock made a buffer.
//! Vulkan, DirectX 12 and Metal have no such lock.
//!
//! So on OpenGL every GPU user takes this turn first and waits here, as long as it takes, never
//! inside wgpu. On any other backend `take` returns at once and holds nothing.
//! Whoever holds the turn hands no work to rayon's global pool: its workers may all be waiting
//! for the turn (mods/gpu_side_pool.rs).
//!
//! THE ORDER
//!
//! The turn comes before every other GPU lock: the processor (`AppState::gpu_processor`), its
//! image cache, and the viewer's display (`GpuContext::display`). A thread holding one of those
//! never waits for the turn, so no two threads can each hold what the other wants. The event
//! thread never waits for it either; it uses `try_take`, as it does for the display.
//!
//! The thread holding the turn may take it again (it re-enters), so one GPU user calling
//! another cannot block itself.
//!
//! One lock comes before the turn on purpose: `export_precision`'s `ONE_AT_A_TIME`, which keeps
//! 16-bit exports to one at a time for their memory. Its holder gives the turn back after the
//! readback and converts the pixels with the lock still held, and no thread holding the turn
//! ever waits for it. Taken after the turn, the next export would hold the turn, and keep the
//! preview waiting, through the last one's conversion.
//!
//! Freeing GPU resources is GPU use: dropping a texture destroys it at once, on the GL context.
//! The image cache is emptied through `clear_image_cache` for that reason, and
//! `mods/gl_turn_scan.rs` fails any function that touches the processor or its cache before
//! it has the turn.

use parking_lot::{ReentrantMutex, ReentrantMutexGuard, const_reentrant_mutex};
use std::sync::{Arc, Mutex, PoisonError};

static TURN: ReentrantMutex<()> = const_reentrant_mutex(());

/// A turn at the GPU, held until dropped. Holds nothing off OpenGL.
#[must_use = "the turn ends when this is dropped"]
pub struct GlTurn(#[allow(dead_code)] Option<ReentrantMutexGuard<'static, ()>>);

/// Waits for the turn when `device` runs on OpenGL; otherwise returns at once.
pub fn take(device: &wgpu::Device) -> GlTurn {
    take_on(device.adapter_info().backend)
}

/// The turn if no other thread holds it now. Off OpenGL, always.
pub fn try_take(device: &wgpu::Device) -> Option<GlTurn> {
    try_take_on(device.adapter_info().backend)
}

fn takes_turns(backend: wgpu::Backend) -> bool {
    backend == wgpu::Backend::Gl
}

fn take_on(backend: wgpu::Backend) -> GlTurn {
    GlTurn(takes_turns(backend).then(|| TURN.lock()))
}

fn try_take_on(backend: wgpu::Backend) -> Option<GlTurn> {
    if !takes_turns(backend) {
        return Some(GlTurn(None));
    }
    TURN.try_lock().map(|guard| GlTurn(Some(guard)))
}

/// Empties the processor's image cache (`AppState::gpu_image_cache`) with the turn held.
///
/// Every place that drops the cache comes here. Not the cache's own `Drop`: that runs
/// wherever the cache is dropped, which is under the cache's lock, and waiting for the turn
/// there would turn THE ORDER around against a render that holds the turn and wants the cache.
pub fn clear_image_cache(state: &crate::AppState) {
    let device = state
        .gpu_context
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|context| Arc::clone(&context.device));
    clear_under_turn(device.as_deref(), &state.gpu_image_cache);
}

/// Empties `slot`, a lock holding GPU resources, with the turn held when `device` runs on
/// OpenGL: dropping a texture frees it at once, and freeing it uses the GL context. The turn
/// is taken before the slot's lock, as THE ORDER says. No device, no GPU: emptied at once.
fn clear_under_turn<T>(device: Option<&wgpu::Device>, slot: &Mutex<Option<T>>) {
    clear_on(device.map(|d| d.adapter_info().backend), slot);
}

fn clear_on<T>(backend: Option<wgpu::Backend>, slot: &Mutex<Option<T>>) {
    let _turn = backend.map(take_on);
    let stale = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(stale);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    /// Only one test holds the real turn at a time, or they would wait on each other.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn only_opengl_takes_turns() {
        let _serial = serial();
        for backend in [
            wgpu::Backend::Vulkan,
            wgpu::Backend::Dx12,
            wgpu::Backend::Metal,
            wgpu::Backend::Noop,
        ] {
            assert!(take_on(backend).0.is_none(), "{backend:?}");
        }
        assert!(take_on(wgpu::Backend::Gl).0.is_some());
    }

    #[test]
    fn the_thread_holding_the_turn_takes_it_again() {
        let _serial = serial();
        let outer = take_on(wgpu::Backend::Gl);
        let inner = take_on(wgpu::Backend::Gl);
        assert!(try_take_on(wgpu::Backend::Gl).is_some());
        drop((inner, outer));
    }

    #[test]
    fn another_thread_waits_for_the_turn_and_gets_it_after() {
        let _serial = serial();
        let held = take_on(wgpu::Backend::Gl);
        let (told, heard) = mpsc::channel();
        let other = thread::spawn(move || {
            told.send(try_take_on(wgpu::Backend::Gl).is_none()).unwrap();
            let _turn = take_on(wgpu::Backend::Gl);
            told.send(true).unwrap();
        });
        assert!(heard.recv().unwrap(), "the turn was free while held");
        assert!(
            heard.recv_timeout(Duration::from_millis(200)).is_err(),
            "took the turn while another thread held it"
        );
        drop(held);
        assert!(heard.recv_timeout(Duration::from_secs(5)).unwrap());
        other.join().unwrap();
        // Off OpenGL nobody waits, even while the turn is held.
        let _held = take_on(wgpu::Backend::Gl);
        thread::spawn(|| assert!(try_take_on(wgpu::Backend::Vulkan).is_some()))
            .join()
            .unwrap();
    }

    /// A GPU resource in a test: says, as it is dropped, whether this thread held the turn.
    struct Texture(mpsc::Sender<bool>);

    impl Drop for Texture {
        fn drop(&mut self) {
            let _ = self.0.send(TURN.is_owned_by_current_thread());
        }
    }

    #[test]
    fn the_image_cache_is_emptied_with_the_turn_held() {
        let _serial = serial();
        let (told, heard) = mpsc::channel();
        let slot = Mutex::new(Some(Texture(told)));
        clear_on(Some(wgpu::Backend::Gl), &slot);
        assert!(slot.lock().unwrap().is_none());
        assert!(heard.recv().unwrap(), "dropped without the turn");
    }

    #[test]
    fn off_opengl_and_without_a_device_the_cache_is_emptied_at_once() {
        let _serial = serial();
        let _held_elsewhere = take_on(wgpu::Backend::Gl);
        for backend in [Some(wgpu::Backend::Vulkan), None] {
            let (told, heard) = mpsc::channel();
            let slot = Arc::new(Mutex::new(Some(Texture(told))));
            let other = Arc::clone(&slot);
            thread::spawn(move || clear_on(backend, &other))
                .join()
                .unwrap();
            assert!(slot.lock().unwrap().is_none(), "{backend:?}");
            assert!(!heard.recv().unwrap(), "{backend:?}");
        }
    }

    /// The turn first, then the cache's lock: a render holding the turn can still take the
    /// cache while a clear waits.
    #[test]
    fn a_clear_waits_for_the_turn_before_it_locks_the_cache() {
        let _serial = serial();
        let (told, heard) = mpsc::channel();
        let slot = Arc::new(Mutex::new(Some(Texture(told))));
        let held = take_on(wgpu::Backend::Gl);
        let other = Arc::clone(&slot);
        let clearer = thread::spawn(move || clear_on(Some(wgpu::Backend::Gl), &other));
        thread::sleep(Duration::from_millis(100));
        assert!(
            slot.try_lock().is_ok_and(|s| s.is_some()),
            "locked the cache to wait"
        );
        drop(held);
        clearer.join().unwrap();
        assert!(slot.lock().unwrap().is_none());
        assert!(heard.recv().unwrap(), "dropped without the turn");
    }

    /// wgpu builds no OpenGL backend on Apple systems (wgpu-hal's `gles` cfg), so the tests that
    /// lock its GL context are built everywhere else.
    #[cfg(not(target_vendor = "apple"))]
    mod on_opengl {
        use super::*;

        /// How long wgpu lets a thread wait for the GL context (wgpu-hal 29 `gles`).
        const WGPU_WAIT: Duration = if cfg!(windows) {
            Duration::from_secs(1)
        } else {
            Duration::from_secs(6)
        };

        fn gl_device() -> Option<wgpu::Device> {
            let mut desc = argentum_engine::gpu_instance::instance_descriptor();
            desc.backends = wgpu::Backends::GL;
            let adapter =
                pollster::block_on(wgpu::Instance::new(desc).request_adapter(&Default::default()))
                    .ok()?;
            let (device, _queue) =
                pollster::block_on(adapter.request_device(&Default::default())).ok()?;
            assert_eq!(device.adapter_info().backend, wgpu::Backend::Gl);
            Some(device)
        }

        /// Holds wgpu's own GL context for longer than wgpu lets another thread wait: what a long
        /// shader compile or a blocking poll does. With `with_turn` this thread holds the turn too,
        /// as every GPU user in the app does.
        fn hold_the_context(device: &wgpu::Device, with_turn: bool) -> mpsc::Receiver<()> {
            let (started, wait_for_it) = mpsc::channel();
            let device = device.clone();
            thread::spawn(move || {
                let _turn = with_turn.then(|| take(&device));
                // SAFETY: the hal device is only borrowed to lock its context, which nothing else
                // uses while this test holds it.
                let hal = unsafe { device.as_hal::<wgpu::hal::api::Gles>() }.expect("a GL device");
                let _context = hal.context().lock();
                started.send(()).unwrap();
                thread::sleep(WGPU_WAIT + Duration::from_millis(500));
            });
            wait_for_it.recv().unwrap();
            wait_for_it
        }

        fn make_a_buffer(device: &wgpu::Device) {
            let _ = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("the other thread"),
                size: 256,
                usage: wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        /// The panic in the 26.49.4 crash log, made on purpose: a thread that waits for the GL
        /// context longer than wgpu allows panics.
        #[test]
        #[ignore = "needs a GPU with OpenGL; run with --ignored"]
        fn opengl_panics_a_thread_kept_waiting_past_wgpus_limit() {
            let _serial = serial();
            let device = gl_device().expect("no OpenGL adapter");
            let _held = hold_the_context(&device, false);
            let waited = thread::spawn(move || make_a_buffer(&device)).join();
            let panic = waited.expect_err("wgpu let the thread wait past its limit");
            let message = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            assert!(
                message.contains("Could not lock adapter context"),
                "{message}"
            );
        }

        /// The same, with both threads taking turns: the second waits here, not in wgpu.
        #[test]
        #[ignore = "needs a GPU with OpenGL; run with --ignored"]
        fn opengl_with_turns_keeps_the_other_thread_alive() {
            let _serial = serial();
            let device = gl_device().expect("no OpenGL adapter");
            let _held = hold_the_context(&device, true);
            thread::spawn(move || {
                let _turn = take(&device);
                make_a_buffer(&device);
            })
            .join()
            .expect("the other thread must not panic");
        }
    }
}
