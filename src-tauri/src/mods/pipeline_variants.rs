//! The main pass compiled for what the edit uses (Argentum).
//!
//! The engine path's shader holds a call for every tool, each behind a test of its
//! settings; the sites that are not set still cost registers on the GPU, about a fifth of
//! the pass (sharpen_gpu.rs `what_compiling_out_unused_sites_buys`, in the commit that
//! added this). A variant is the same shader with only the sites the edit uses
//! (`engine_params::live_of`), which gives the same pixels bit for bit.
//!
//! No render ever waits for a variant. A render asks `pick`: it gets the smallest variant
//! that has every site the edit uses, or none (the caller then runs the full pipeline), and
//! the variant it would have is compiled on a thread of its own, one at a time, the latest
//! wish first. Moving a slider off zero is one new key; scrubbing through zero returns to
//! variants already compiled, so a drag compiles at most once per distinct key. When a
//! larger variant already serves, the exact one is compiled only after the request has
//! held for [`SETTLE`]: a drag that crosses rest does not start a compile on the way.
//!
//! At most [`MAX_VARIANTS`] are kept, the least recently used going first, and the sum of
//! their shader text is bounded too ([`MAX_SOURCE_BYTES`]).

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::mods::engine_params::Live;

// Tests: every render takes the variant for its edit, compiled on the spot, on any backend
// and precision.
#[cfg(test)]
thread_local! {
    static SYNCHRONOUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tests: turn it on or off for renders made on this thread.
#[cfg(test)]
pub fn set_synchronous(on: bool) {
    SYNCHRONOUS.with(|s| s.set(on));
}

#[cfg(test)]
pub fn synchronous() -> bool {
    SYNCHRONOUS.with(|s| s.get())
}

/// How many variants are kept compiled.
pub const MAX_VARIANTS: usize = 6;
/// The most shader text the kept variants hold, in bytes (a variant is about 0.2 MB).
pub const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
/// How long a request must hold before the exact variant is compiled while a larger
/// one serves.
pub const SETTLE: Duration = Duration::from_millis(400);

/// What a variant is for: the sites compiled in, and whether it has the mask loops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    pub live: Live,
    pub masks: bool,
}

impl Key {
    /// Whether a variant of this key renders what `wanted` needs: every site, and the
    /// mask loops if the render has masks.
    fn serves(self, wanted: Key) -> bool {
        self.live.covers(wanted.live) && (self.masks || !wanted.masks)
    }

    /// Smaller is cheaper to run: fewer sites, then no mask loops.
    fn weight(self) -> (u32, bool) {
        (self.live.count(), self.masks)
    }
}

struct Ready<T> {
    key: Key,
    pipeline: T,
    source_bytes: usize,
    used: u64,
}

struct State<T> {
    ready: Vec<Ready<T>>,
    compiling: bool,
    /// The last key asked for, and since when it has been.
    wanted: Option<(Key, Instant)>,
    tick: u64,
}

/// Compiles a variant: the pipeline and the shader text's length, `None` when it cannot.
type Make<T> = dyn Fn(Key) -> Option<(T, usize)> + Send + Sync;

pub struct Variants<T> {
    state: Arc<Mutex<State<T>>>,
    make: Arc<Make<T>>,
    enabled: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keeps a compiled variant, dropping the least recently used while a bound is over.
fn keep<T>(state: &mut State<T>, key: Key, pipeline: T, source_bytes: usize) {
    state.tick += 1;
    let used = state.tick;
    state.ready.retain(|r| r.key != key);
    state.ready.push(Ready {
        key,
        pipeline,
        source_bytes,
        used,
    });
    while state.ready.len() > MAX_VARIANTS
        || state.ready.iter().map(|r| r.source_bytes).sum::<usize>() > MAX_SOURCE_BYTES
    {
        let oldest = (0..state.ready.len())
            .min_by_key(|i| state.ready[*i].used)
            .expect("something to drop");
        state.ready.remove(oldest);
    }
}

impl<T: Clone + Send + 'static> Variants<T> {
    pub fn new(
        enabled: bool,
        make: impl Fn(Key) -> Option<(T, usize)> + Send + Sync + 'static,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                ready: Vec::new(),
                compiling: false,
                wanted: None,
                tick: 0,
            })),
            make: Arc::new(make),
            enabled,
        }
    }

    /// The variant to render `wanted` with, if one is ready; starts the compile of the
    /// one it wants when none is running and the rule above allows.
    pub fn pick(&self, wanted: Key, now: Instant) -> Option<T> {
        if !self.enabled {
            return None;
        }
        let mut state = lock(&self.state);
        state.tick += 1;
        let tick = state.tick;
        let best = state
            .ready
            .iter()
            .enumerate()
            .filter(|(_, r)| r.key.serves(wanted))
            .min_by_key(|(_, r)| r.key.weight())
            .map(|(i, r)| (i, r.key == wanted));
        if best.is_some_and(|(_, exact)| exact) {
            state.wanted = None;
        } else {
            if state.wanted.map(|(k, _)| k) != Some(wanted) {
                state.wanted = Some((wanted, now));
            }
            let since = state.wanted.map_or(now, |(_, at)| at);
            let settled = now.saturating_duration_since(since) >= SETTLE;
            if !state.compiling && (best.is_none() || settled) {
                state.compiling = true;
                self.spawn(wanted);
            }
        }
        best.map(|(i, _)| {
            state.ready[i].used = tick;
            state.ready[i].pipeline.clone()
        })
    }

    fn spawn(&self, key: Key) {
        let (state, make) = (Arc::clone(&self.state), Arc::clone(&self.make));
        let spawned = std::thread::Builder::new()
            .name("pipeline-variant-compile".into())
            .spawn(move || {
                let made = make(key);
                let mut state = lock(&state);
                state.compiling = false;
                if let Some((pipeline, source_bytes)) = made {
                    keep(&mut state, key, pipeline, source_bytes);
                }
            });
        if spawned.is_err() {
            lock(&self.state).compiling = false;
        }
    }

    /// Tests: the variant for `key`, compiled now if not kept, whatever the set is enabled for.
    #[cfg(test)]
    pub fn pick_sync(&self, key: Key) -> Option<T> {
        if let Some(r) = lock(&self.state).ready.iter().find(|r| r.key == key) {
            return Some(r.pipeline.clone());
        }
        let (pipeline, bytes) = (self.make)(key)?;
        keep(&mut lock(&self.state), key, pipeline.clone(), bytes);
        Some(pipeline)
    }

    #[cfg(test)]
    /// How many variants are kept, and the shader text they hold.
    pub fn held(&self) -> (usize, usize) {
        let state = lock(&self.state);
        (
            state.ready.len(),
            state.ready.iter().map(|r| r.source_bytes).sum(),
        )
    }

    /// Waits until no compile is running, for tests.
    #[cfg(test)]
    pub fn wait_idle(&self) {
        let started = Instant::now();
        while lock(&self.state).compiling {
            assert!(started.elapsed().as_secs() < 300, "still compiling");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// Tests: what the variants cost and served, counted over a run.
#[cfg(test)]
pub static COMPILES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
pub static COMPILE_MICROS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
pub static SERVED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
pub static FULL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
pub fn count_compile(took: Duration) {
    use std::sync::atomic::Ordering::Relaxed;
    COMPILES.fetch_add(1, Relaxed);
    COMPILE_MICROS.fetch_add(took.as_micros() as u64, Relaxed);
}

#[cfg(test)]
pub fn count_served(variant: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if variant { &SERVED } else { &FULL }.fetch_add(1, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn key(sites: &[&str], masks: bool) -> Key {
        Key {
            live: sites.iter().fold(Live::NONE, |l, s| l.with(s)),
            masks,
        }
    }

    /// A variants set that "compiles" a key into its own weight, counting the compiles.
    fn counting() -> (Variants<u32>, Arc<AtomicUsize>) {
        let made = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&made);
        let variants = Variants::new(true, move |k: Key| {
            count.fetch_add(1, Ordering::SeqCst);
            Some((k.live.count(), 1000))
        });
        (variants, made)
    }

    #[test]
    fn a_render_never_waits_and_the_variant_arrives() {
        let (variants, made) = counting();
        let (rest, now) = (key(&["exposure"], false), Instant::now());
        assert_eq!(variants.pick(rest, now), None, "nothing is ready yet");
        variants.wait_idle();
        assert_eq!(variants.pick(rest, now), Some(1));
        assert_eq!(made.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn scrubbing_through_zero_compiles_each_key_once() {
        let (variants, made) = counting();
        let (off, on) = (
            key(&["exposure"], false),
            key(&["exposure", "dehaze"], false),
        );
        let mut now = Instant::now();
        for key in [off, on] {
            variants.pick(key, now);
            variants.wait_idle();
        }
        let before = made.load(Ordering::SeqCst);
        // A drag across zero, many ticks, each a few milliseconds apart.
        for tick in 0..200 {
            now += Duration::from_millis(5);
            let key = if tick % 2 == 0 { off } else { on };
            assert!(variants.pick(key, now).is_some());
        }
        variants.wait_idle();
        assert_eq!(made.load(Ordering::SeqCst), before, "no compile on the way");
    }

    #[test]
    fn a_larger_variant_serves_and_the_exact_one_waits_for_the_settle() {
        let (variants, made) = counting();
        let (big, small) = (
            key(&["exposure", "dehaze"], false),
            key(&["exposure"], false),
        );
        let mut now = Instant::now();
        variants.pick(big, now);
        variants.wait_idle();
        assert_eq!(variants.pick(small, now), Some(2), "the larger one serves");
        variants.wait_idle();
        assert_eq!(made.load(Ordering::SeqCst), 1, "not yet");
        now += SETTLE + Duration::from_millis(1);
        assert_eq!(variants.pick(small, now), Some(2));
        variants.wait_idle();
        assert_eq!(made.load(Ordering::SeqCst), 2, "settled: the exact one");
        assert_eq!(variants.pick(small, now), Some(1));
    }

    #[test]
    fn the_cache_is_bounded_in_count_and_bytes_and_drops_the_least_recently_used() {
        let variants = Variants::new(true, |k: Key| Some((k.live.count(), MAX_SOURCE_BYTES / 4)));
        let sites = [
            "exposure", "color", "blacks", "whites", "dehaze", "tone", "wb",
        ];
        let mut now = Instant::now();
        for n in 1..=sites.len() {
            let wanted = key(&sites[..n], false);
            variants.pick(wanted, now);
            variants.wait_idle();
            now += Duration::from_millis(1);
            let (count, bytes) = variants.held();
            assert!(
                count <= MAX_VARIANTS && bytes <= MAX_SOURCE_BYTES,
                "{count} {bytes}"
            );
        }
        let (count, bytes) = variants.held();
        assert_eq!(
            (count, bytes),
            (4, MAX_SOURCE_BYTES),
            "bytes are the binding bound here"
        );
    }

    #[test]
    fn masks_need_a_variant_with_the_mask_loops() {
        let (variants, _) = counting();
        let now = Instant::now();
        variants.pick(key(&["exposure"], false), now);
        variants.wait_idle();
        assert_eq!(variants.pick(key(&["exposure"], true), now), None);
        variants.wait_idle();
        assert!(variants.pick(key(&["exposure"], true), now).is_some());
        // The one with the loops serves a render without masks too, when nothing smaller is.
        assert!(variants.pick(key(&["exposure"], false), now).is_some());
    }

    #[test]
    fn a_disabled_set_never_compiles() {
        let variants = Variants::new(false, |_k: Key| -> Option<(u32, usize)> {
            panic!("not to be compiled")
        });
        assert_eq!(
            variants.pick(key(&["exposure"], false), Instant::now()),
            None
        );
    }
}
