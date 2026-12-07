//! The rayon pool for CPU work done while holding the GPU turn or a GPU lock. Ours.
//!
//! THE RULE
//!
//! No call on rayon's global pool while holding the GPU turn (`mods/gl_turn.rs`), the
//! processor (`AppState::gpu_processor`), its image cache or the viewer's display. Parallel
//! work done there goes through `install`.
//!
//! WHY
//!
//! Batch thumbnail jobs run on the global pool (`file_management.rs`, `run_batch_workers`
//! and the fast decode's `par_iter`), and each one waits for the turn and the processor
//! before it renders. A worker waiting on a lock takes no other work. A thread outside the
//! pool that holds the lock and hands work to the global pool (a `par_chunks` while
//! converting the photo for upload, say) queues it behind them, and once every worker is
//! waiting nothing runs again: the preview, thumbnails and exports stop until a restart.
//! After pasting edits onto more photos than there are cores, opening a photo was enough.
//!
//! No thread of this pool ever waits for a GPU lock, so work handed to it always runs. It has
//! as many threads as the global pool, so the work is no slower; they sleep when idle.

use std::sync::LazyLock;

static POOL: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
    rayon::ThreadPoolBuilder::new()
        .num_threads(rayon::current_num_threads())
        .thread_name(|i| format!("gpu-side-{i}"))
        .build()
        .expect("the GPU-side pool")
});

/// Runs `work` on this pool, and any rayon call inside it too, and waits for it.
pub fn install<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    POOL.install(work)
}

#[cfg(test)]
pub(crate) mod tests {
    use rayon::prelude::*;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    /// Runs `work` on a thread outside every pool while all of the global pool's workers wait
    /// on a lock, as batch thumbnails do on the turn. Whether `work` finished before the lock
    /// was let go. The workers wait only until `work` is done, or `PARKED` when it cannot
    /// finish: a passing test holds the other tests up for milliseconds, a failing one for
    /// `PARKED`, and none hangs. (A plain `par_iter` from such a thread stalls for `PARKED`:
    /// that is the freeze this pool is for.)
    pub(crate) fn finishes_while_the_global_pool_waits(
        work: impl FnOnce() + Send + 'static,
    ) -> bool {
        const PARKED: Duration = Duration::from_secs(2);
        // One test parks the pool at a time, or one would wait behind the other.
        static SERIAL: Mutex<()> = Mutex::new(());
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let lock = Arc::new(Mutex::new(()));
        let held = lock.lock().unwrap();
        let (parked, all_parked) = mpsc::channel();
        let workers = rayon::current_num_threads();
        for _ in 0..workers {
            let lock = Arc::clone(&lock);
            let parked = parked.clone();
            rayon::spawn(move || {
                let _ = parked.send(());
                drop(lock.lock());
            });
        }
        for _ in 0..workers {
            // Another test may keep a worker busy for a while first.
            all_parked
                .recv_timeout(Duration::from_secs(60))
                .expect("a global worker never started");
        }
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            work();
            let _ = done.send(());
        });
        let in_time = finished.recv_timeout(PARKED).is_ok();
        drop(held);
        in_time
    }

    fn sum() -> u64 {
        (0..10_000u64).into_par_iter().sum()
    }

    #[test]
    fn this_pool_runs_while_the_global_one_waits() {
        assert!(finishes_while_the_global_pool_waits(|| {
            assert_eq!(super::install(sum), 49_995_000);
        }));
    }
}
