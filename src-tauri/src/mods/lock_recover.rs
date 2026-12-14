//! One way to take a `std::sync::Mutex` whose holder may have panicked. Ours.
//!
//! `lock().unwrap()` panics on a poisoned lock, so after one worker thread panics while
//! holding it, every later command that takes the same lock panics too, until the app
//! restarts. For a cache, a queue, a handle or a counter the value behind the lock is still
//! usable, so it is taken back instead.
//!
//! Not for a lock guarding several fields that must change together, where a panic halfway
//! leaves a state nothing should read: those keep `unwrap`.

use std::sync::{Mutex, MutexGuard, PoisonError};

pub trait LockRecover<T> {
    /// The guard, whether or not a thread panicked while holding the lock.
    fn lock_or_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockRecover<T> for Mutex<T> {
    fn lock_or_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_mutex_poisoned_by_a_panicking_thread_still_gives_its_data() {
        let shared = Arc::new(Mutex::new(vec![1, 2, 3]));
        let held = Arc::clone(&shared);
        let result = std::thread::spawn(move || {
            let mut guard = held.lock().unwrap();
            guard.push(4);
            panic!("worker died holding the lock");
        })
        .join();
        assert!(result.is_err());
        assert!(shared.is_poisoned());
        assert!(shared.lock().is_err());
        assert_eq!(*shared.lock_or_recover(), vec![1, 2, 3, 4]);
    }

    #[test]
    fn an_unpoisoned_mutex_is_taken_as_usual() {
        let m = Mutex::new(7);
        *m.lock_or_recover() += 1;
        assert_eq!(*m.lock_or_recover(), 8);
    }
}
