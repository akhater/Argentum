//! Decodes the next photo, in the direction the user is going, while they look
//! at this one, so the arrow key finds it in the decoded-photo cache. Ours,
//! after RapidRAW 9aae4523 (src-tauri/src/image_preload.rs,
//! src/hooks/useImagePreloader.ts), kept lean:
//!
//! - One photo. The one before is already kept (`ALWAYS_KEPT_PHOTOS`).
//! - Never evicts: it is kept only when it fits the cache's budget beside what
//!   the cache holds, and as its oldest entry, the first to go.
//! - Never risks memory: a decode briefly holds about twice its result
//!   (`DECODE_PEAK_OVER_RESULT`), so it waits for free memory to cover that.
//! - Never two decodes of one file: `load_image` of the photo being preloaded
//!   waits for it, and `load_image` of any other photo cancels it, with a
//!   generation token like `load_image`'s own.
//! - Yields: it runs on a pool of half the cores, so a slider drag keeps the
//!   rest, on every OS alike.
//!
//! The interface asks for it (`src/argentum/preloadNext.ts`) after the open
//! photo's first frame and a quiet moment. Settings > Processing > Decoded
//! Image Cache governs it: no setting of its own.

use crate::app_settings::load_settings;
use crate::app_state::AppState;
use crate::cache_utils::{DecodeFingerprint, DecodedImageCache};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// How far a RAW decode's transient peak goes over the photo it makes:
/// rawler's `develop_intermediate_owned` moves the demosaiced photo into the
/// develop and calibrates it where it is, so the peak is the photo and its
/// result's own copy: measured at 1.22 times the result on a Bayer mosaic and
/// 1.38 on X-Trans (`decode_memory`), 2 to cover the rest. A photo saved under
/// the oldest rule, X-Trans on rawler's own demosaic, peaks at 3.2, which the
/// margin below covers up to 40 MP. (It was 4 while the develop copied the
/// photo three times beside the result: 3.8 measured.)
pub const DECODE_PEAK_OVER_RESULT: u64 = 2;
/// Free memory left over beyond that peak, for the rest of the app and the system.
pub const FREE_MEMORY_MARGIN_BYTES: u64 = 1_000_000_000;

type CancelToken = Option<(Arc<AtomicUsize>, usize)>;

/// Whether a photo of `estimate_bytes` may be decoded ahead: the cache has
/// room for it beside what it holds, and `available_memory` covers the
/// decode's peak plus the margin.
pub fn may_preload(cache: &DecodedImageCache, estimate_bytes: u64, available_memory: u64) -> bool {
    cache.has_room_for(estimate_bytes)
        && available_memory
            >= estimate_bytes
                .saturating_mul(DECODE_PEAK_OVER_RESULT)
                .saturating_add(FREE_MEMORY_MARGIN_BYTES)
}

/// The one preload under way.
struct Flight {
    path: String,
    /// When its decode began, once it has (it may wait for a cancelled one to stop).
    started: Arc<OnceLock<Instant>>,
    /// Turns true once the photo is in the cache, or never will be.
    done: watch::Receiver<bool>,
}

impl Flight {
    /// A flight whose job ended without a word (a panic) is over too.
    fn is_live(&self) -> bool {
        self.done.has_changed().is_ok() && !*self.done.borrow()
    }
}

/// A preload claimed by `claim`, for `run`.
struct Claim {
    path: String,
    generation: usize,
    started: Arc<OnceLock<Instant>>,
    done: watch::Sender<bool>,
}

pub struct Preloader {
    generation: Arc<AtomicUsize>,
    flight: Mutex<Option<Flight>>,
    /// One decode at a time: a cancelled one finishes stopping first.
    running: Mutex<()>,
    /// How long `load_image`'s last decode took on all the cores, in ms; 0 before the first.
    full_speed_ms: AtomicU64,
}

impl Preloader {
    fn new() -> Self {
        Self {
            generation: Arc::new(AtomicUsize::new(0)),
            flight: Mutex::new(None),
            running: Mutex::new(()),
            full_speed_ms: AtomicU64::new(0),
        }
    }

    /// Records how long `load_image` took to decode a photo on all the cores.
    pub fn note_full_speed_decode(&self, took: Duration) {
        self.full_speed_ms
            .store(took.as_millis() as u64, Ordering::Relaxed);
    }

    /// Stops a preload of any photo but `path`. `load_image` calls it first.
    pub fn cancel_unless(&self, path: &str) {
        let mut flight = self.flight.lock().unwrap_or_else(|e| e.into_inner());
        if flight.as_ref().is_some_and(|f| f.path != path) {
            self.generation.fetch_add(1, Ordering::SeqCst);
            *flight = None;
        }
    }

    /// What `load_image` does with a preload of `path` under way: waits for
    /// it to end in the cache when that is the quicker way, else cancels it
    /// and decodes on all the cores. Waiting is never slower once the preload
    /// has run as long as a decode on all the cores takes: on half of them it
    /// has done at least half the work, and the rest takes at most twice as
    /// long. Before any decode has been timed, it waits.
    pub async fn finish_or_cancel(&self, path: &str) {
        let mut done = {
            let mut flight = self.flight.lock().unwrap_or_else(|e| e.into_inner());
            let Some(f) = flight.as_ref().filter(|f| f.path == path) else {
                return;
            };
            let ran = f.started.get().map_or(Duration::ZERO, Instant::elapsed);
            let full_speed = Duration::from_millis(self.full_speed_ms.load(Ordering::Relaxed));
            if ran < full_speed {
                self.generation.fetch_add(1, Ordering::SeqCst);
                *flight = None;
                return;
            }
            f.done.clone()
        };
        // An error is a job that ended without a word: over too.
        let _ = done.wait_for(|over| *over).await;
    }

    /// Takes the one slot for `path`, cancelling a preload of another photo.
    /// None when `path` is already under way.
    fn claim(&self, path: &str) -> Option<Claim> {
        let mut flight = self.flight.lock().unwrap_or_else(|e| e.into_inner());
        if flight
            .as_ref()
            .is_some_and(|f| f.path == path && f.is_live())
        {
            return None;
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let (done, receiver) = watch::channel(false);
        let started = Arc::new(OnceLock::new());
        *flight = Some(Flight {
            path: path.to_string(),
            started: started.clone(),
            done: receiver,
        });
        Some(Claim {
            path: path.to_string(),
            generation,
            started,
            done,
        })
    }

    /// Decodes the claimed photo and hands it to `keep`, then frees the slot
    /// and wakes whoever waits. A cancelled decode keeps nothing, and so does
    /// one that panics: uncaught, a panic in `POOL.spawn` ends the app.
    fn run<T>(
        &self,
        claim: Claim,
        decode: impl FnOnce(CancelToken) -> Option<T>,
        keep: impl FnOnce(T),
    ) {
        let cancelled = || self.generation.load(Ordering::SeqCst) != claim.generation;
        let finished = catch_unwind(AssertUnwindSafe(|| {
            let _one_at_a_time = self.running.lock().unwrap_or_else(|e| e.into_inner());
            claim.started.get_or_init(Instant::now);
            if !cancelled()
                && let Some(photo) = decode(Some((self.generation.clone(), claim.generation)))
                && !cancelled()
            {
                keep(photo);
            }
        }));
        if finished.is_err() {
            log::error!("Preloading '{}' panicked; skipped", claim.path);
        }
        self.release(claim);
    }

    /// Frees the slot if it is still the claim's, and wakes whoever waits.
    fn release(&self, claim: Claim) {
        let mut flight = self.flight.lock().unwrap_or_else(|e| e.into_inner());
        let still_ours = self.generation.load(Ordering::SeqCst) == claim.generation;
        if still_ours && flight.as_ref().is_some_and(|f| f.path == claim.path) {
            *flight = None;
        }
        let _ = claim.done.send(true);
    }
}

pub static PRELOADER: LazyLock<Preloader> = LazyLock::new(Preloader::new);

/// Half the cores, at least one: the rest stay with the editor.
static POOL: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    rayon::ThreadPoolBuilder::new()
        .num_threads((cores / 2).max(1))
        .thread_name(|i| format!("preload-{i}"))
        .build()
        .expect("the preload pool")
});

/// Starts decoding `path` ahead of its opening, when it is worth it and safe:
/// not the open photo, not held already, not in the cloud only, and within
/// `may_preload`. The open photo's size stands for the next one's: neighbours
/// mostly come from one camera.
pub fn preload_next(state: &AppState, app: &tauri::AppHandle, path: &str) {
    use tauri::Manager;

    let (source_path, _) = crate::file_management::parse_virtual_path(path);
    let source = source_path.to_string_lossy().to_string();
    // `load_image` empties it first thing, so None also means a photo is opening.
    let open_photo_bytes = || {
        let open = state
            .original_image
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        open.as_ref()
            .filter(|open| crate::file_management::parse_virtual_path(&open.path).0 != source_path)
            .map(|open| open.image.as_bytes().len() as u64)
    };
    let Some(estimate) = open_photo_bytes() else {
        return;
    };
    if crate::file_management::is_cloud_placeholder(&source_path) {
        return;
    }
    let Ok(settings) = load_settings(app.clone())
        .inspect_err(|e| log::warn!("Not preloading, settings unreadable: {e}"))
    else {
        return;
    };
    let Some(fingerprint) = DecodeFingerprint::for_file(&source_path, &settings) else {
        return;
    };
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    {
        let cache = state
            .decoded_image_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if cache.contains(&source, &fingerprint)
            || !may_preload(&cache, estimate, system.available_memory())
        {
            return;
        }
    }
    let Some(claim) = PRELOADER.claim(&source) else {
        return;
    };
    // A `load_image` that began before the claim did not see it and decodes
    // on its own; one that begins after waits for it.
    if open_photo_bytes().is_none() {
        PRELOADER.release(claim);
        return;
    }
    let app = app.clone();
    POOL.spawn(move || {
        PRELOADER.run(
            claim,
            |token| crate::image_loader::decode_for_editor(&source, &settings, token).ok(),
            |(image, exif)| {
                let state = app.state::<AppState>();
                let mut cache = state
                    .decoded_image_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if !cache.insert_ahead(source.clone(), fingerprint, Arc::new(image), exif) {
                    log::info!("Preloaded '{source}' did not fit the cache; dropped");
                }
            },
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_settings::AppSettings;
    use crate::cache_utils::DecodedImageCache;
    use image::DynamicImage;
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::atomic::AtomicU32;

    const GB: u64 = 1_000_000_000;

    fn fingerprint() -> DecodeFingerprint {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let path = dir.join("photo");
        std::fs::write(&path, b"raw bytes").unwrap();
        DecodeFingerprint::for_file(&path, &AppSettings::default()).unwrap()
    }

    /// A decoded photo of `side` x `side` pixels: 12 bytes a pixel.
    fn photo(side: u32) -> Arc<DynamicImage> {
        Arc::new(DynamicImage::new_rgb32f(side, side))
    }

    fn leaked() -> &'static Preloader {
        Box::leak(Box::new(Preloader::new()))
    }

    #[test]
    fn it_waits_for_room_in_the_cache_and_in_memory() {
        let fp = fingerprint();
        let mut cache = DecodedImageCache::new(3_000);
        cache.insert("open".into(), fp, photo(10), HashMap::new()); // 1,200 bytes
        assert!(may_preload(&cache, 1_200, 16 * GB));
        assert!(
            !may_preload(&cache, 1_900, 16 * GB),
            "over the budget beside what is held"
        );
        // 61 MP (732 MB) on a 1.5 GB default budget holding the open one: no room.
        let mut cache = DecodedImageCache::new(1_536_000_000);
        cache.insert("open".into(), fingerprint(), photo(10), HashMap::new());
        assert!(may_preload(&cache, 288_000_000, 16 * GB));
        assert!(
            !may_preload(&cache, 288_000_000, 1_500_000_000),
            "2 x 288 MB + 1 GB is more than 1.5 GB free"
        );
        assert!(may_preload(&cache, 288_000_000, 1_600_000_000));
    }

    /// A photo preloaded into a full cache is dropped, not kept by pushing
    /// out the ones the user opened; one that fits goes in as the oldest.
    #[test]
    fn it_never_evicts_and_never_passes_the_budget() {
        let fp = fingerprint();
        let mut cache = DecodedImageCache::new(3_000);
        cache.insert("a".into(), fp.clone(), photo(10), HashMap::new());
        cache.insert("b".into(), fp.clone(), photo(10), HashMap::new());
        assert!(!cache.insert_ahead("next".into(), fp.clone(), photo(10), HashMap::new()));
        assert!(cache.contains("a", &fp) && cache.contains("b", &fp));
        assert!(!cache.contains("next", &fp));

        let mut cache = DecodedImageCache::new(4_000);
        cache.insert("a".into(), fp.clone(), photo(10), HashMap::new());
        cache.insert("b".into(), fp.clone(), photo(10), HashMap::new());
        assert!(cache.insert_ahead("next".into(), fp.clone(), photo(10), HashMap::new()));
        assert!(
            cache.has_room_for(400) && !cache.has_room_for(401),
            "3,600 of 4,000 bytes held, and nothing evicted"
        );
        // As the oldest, the preloaded photo is the first to go.
        cache.insert("c".into(), fp.clone(), photo(10), HashMap::new());
        assert!(!cache.contains("next", &fp));
        assert!(cache.contains("a", &fp) && cache.contains("b", &fp) && cache.contains("c", &fp));
    }

    /// Asking twice for one photo decodes it once, and `load_image` of it
    /// waits for that decode instead of starting its own.
    #[tokio::test]
    async fn each_photo_is_decoded_once() {
        let preloader = leaked();
        let decodes = Arc::new(AtomicU32::new(0));
        let cache = Arc::new(Mutex::new(DecodedImageCache::new(u64::MAX)));
        let fp = fingerprint();
        let (go, wait) = std::sync::mpsc::channel::<()>();

        let claim = preloader.claim("next").unwrap();
        assert!(preloader.claim("next").is_none(), "already under way");
        let (counted, kept, fp2) = (decodes.clone(), cache.clone(), fp.clone());
        let job = std::thread::spawn(move || {
            preloader.run(
                claim,
                |_| {
                    wait.recv().unwrap();
                    counted.fetch_add(1, Ordering::SeqCst);
                    Some(photo(10))
                },
                |image| {
                    kept.lock()
                        .unwrap()
                        .insert_ahead("next".into(), fp2, image, HashMap::new());
                },
            )
        });
        preloader.cancel_unless("next"); // load_image of the same photo
        go.send(()).unwrap();
        preloader.finish_or_cancel("next").await;
        assert!(
            cache.lock().unwrap().contains("next", &fp),
            "there once the wait ends"
        );
        job.join().unwrap();
        assert_eq!(decodes.load(Ordering::SeqCst), 1);
        assert!(preloader.claim("next").is_some(), "the slot is free again");
    }

    /// `load_image` of another photo stops the preload, which keeps nothing.
    #[tokio::test]
    async fn opening_another_photo_cancels_it() {
        let preloader = leaked();
        let claim = preloader.claim("next").unwrap();
        preloader.cancel_unless("other");
        let mut kept = false;
        preloader.run(
            claim,
            |token| {
                let (tracker, generation) = token.unwrap();
                (tracker.load(Ordering::SeqCst) == generation).then_some(())
            },
            |_| kept = true,
        );
        assert!(!kept);
        preloader.finish_or_cancel("next").await; // nothing under way: returns at once
    }

    /// Opening the photo early in its preload cancels it and decodes on all
    /// the cores: on half of them, the rest could take up to twice as long.
    #[tokio::test]
    async fn opening_it_early_decodes_at_full_speed_instead() {
        let preloader = leaked();
        preloader.note_full_speed_decode(Duration::from_secs(60));
        let claim = preloader.claim("next").unwrap();
        claim.started.get_or_init(Instant::now);
        let token = claim.generation;
        preloader.finish_or_cancel("next").await; // returns at once
        assert_ne!(
            preloader.generation.load(Ordering::SeqCst),
            token,
            "the preload stops"
        );
        assert!(preloader.claim("next").is_some(), "and leaves the slot");
    }

    /// A rayon `spawn` that panics ends the process, so a corrupt neighbour
    /// must not get that far: the slot comes free and the photo opens as usual.
    #[tokio::test]
    async fn a_decode_that_panics_leaves_the_app_running() {
        let preloader = leaked();
        let claim = preloader.claim("next").unwrap();
        let (over, ended) = std::sync::mpsc::channel();
        POOL.spawn(move || {
            preloader.run(claim, |_| -> Option<()> { panic!("corrupt file") }, |_| {});
            over.send(()).unwrap();
        });
        ended
            .recv_timeout(Duration::from_secs(30))
            .expect("the job returns");
        assert!(preloader.flight.lock().unwrap().is_none(), "slot released");
        preloader.finish_or_cancel("next").await; // load_image: returns at once

        let mut kept = false;
        let claim = preloader.claim("next").unwrap();
        preloader.run(claim, |_| Some(()), |_| kept = true);
        assert!(kept, "the next decode of it is kept");
    }

    /// North star 5: what a preload holds at once is the one photo it
    /// decodes, and nothing at all when there is no room for it.
    #[test]
    fn memory_held_is_the_one_photo() {
        let fp = fingerprint();
        let side = 1_000; // 12 MB
        let photo_bytes = 12_000_000u64;
        for (budget, fits) in [(40_000_000u64, true), (20_000_000, false)] {
            let preloader = leaked();
            let mut cache = DecodedImageCache::new(budget);
            cache.insert("open".into(), fp.clone(), photo(side), HashMap::new());
            let cache = Mutex::new(cache);
            let ((), peak) = crate::mods::mem_probe::peak_bytes(|| {
                if !may_preload(&cache.lock().unwrap(), photo_bytes, 16 * GB) {
                    return;
                }
                let claim = preloader.claim("next").unwrap();
                preloader.run(
                    claim,
                    |_| Some(photo(side)),
                    |image| {
                        cache.lock().unwrap().insert_ahead(
                            "next".into(),
                            fp.clone(),
                            image,
                            HashMap::new(),
                        );
                    },
                );
            });
            let cache = cache.into_inner().unwrap();
            assert_eq!(cache.contains("next", &fp), fits);
            assert!(
                cache.has_room_for(0) && !cache.has_room_for(budget),
                "within the budget"
            );
            let allowed = if fits {
                photo_bytes + 1_000_000
            } else {
                1_000_000
            };
            assert!(
                peak as u64 <= allowed,
                "{peak} bytes held at once, allowed {allowed}"
            );
        }
    }

    fn median(mut ms: Vec<f64>) -> f64 {
        ms.sort_by(f64::total_cmp);
        ms[ms.len() / 2]
    }

    /// Cold (decode) against warm (cache hit) for the arrow key's `load_image`,
    /// on copies of real RAWs (a decode writes a sidecar next to the photo).
    /// `AG_RAWS='a.CR3;b.CR2' cargo test --profile measure --lib mods::preload::tests::open_cold_and_warm -- --ignored --nocapture`
    #[test]
    #[ignore = "timing on local RAWs, run by hand"]
    fn open_cold_and_warm() {
        let raws = std::env::var("AG_RAWS").expect("AG_RAWS");
        let settings = AppSettings::default();
        let mut gaps = Vec::new();
        for path in raws.split(';').filter(|p| !p.is_empty()) {
            let cold: Vec<f64> = (0..3)
                .map(|_| {
                    let at = Instant::now();
                    std::hint::black_box(
                        crate::image_loader::decode_for_editor(path, &settings, None).unwrap(),
                    );
                    at.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            let (image, exif) =
                crate::image_loader::decode_for_editor(path, &settings, None).unwrap();
            let fingerprint = DecodeFingerprint::for_file(Path::new(path), &settings).unwrap();
            let mut cache = DecodedImageCache::new(u64::MAX);
            cache.insert(path.to_string(), fingerprint, Arc::new(image), exif);
            let warm: Vec<f64> = (0..9)
                .map(|_| {
                    let at = Instant::now();
                    let fingerprint =
                        DecodeFingerprint::for_file(Path::new(path), &settings).unwrap();
                    std::hint::black_box(cache.get(path, &fingerprint).unwrap());
                    at.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            let (cold, warm) = (median(cold), median(warm));
            gaps.push(cold - warm);

            // Preloaded on the pool, then opened: `load_image`'s wait and lookup.
            let preloader = leaked();
            let cache = Arc::new(Mutex::new(DecodedImageCache::new(u64::MAX)));
            let claim = preloader.claim(path).unwrap();
            let (p, s, kept) = (path.to_string(), settings.clone(), cache.clone());
            let at = Instant::now();
            POOL.spawn(move || {
                preloader.run(
                    claim,
                    |token| crate::image_loader::decode_for_editor(&p, &s, token).ok(),
                    |(image, exif)| {
                        let fp = DecodeFingerprint::for_file(Path::new(&p), &s).unwrap();
                        kept.lock()
                            .unwrap()
                            .insert_ahead(p.clone(), fp, Arc::new(image), exif);
                    },
                )
            });
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            runtime.block_on(preloader.finish_or_cancel(path));
            let preload = at.elapsed().as_secs_f64() * 1e3;
            let at = Instant::now();
            runtime.block_on(preloader.finish_or_cancel(path));
            let fingerprint = DecodeFingerprint::for_file(Path::new(path), &settings).unwrap();
            assert!(cache.lock().unwrap().get(path, &fingerprint).is_some());
            let after_preload = at.elapsed().as_secs_f64() * 1e3;
            println!(
                "{:>9.1} ms cold {:>7.2} ms warm {:>9.1} ms preload (half the cores) {:>7.2} ms open after it  {}",
                cold,
                warm,
                preload,
                after_preload,
                Path::new(path).file_name().unwrap().to_string_lossy()
            );
        }
        println!("median gap {:.1} ms", median(gaps));
    }
}
