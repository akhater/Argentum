//! Merged images waiting to be saved: a panorama, an HDR merge, a focus stack.
//! Ours.
//!
//! Each merge keeps its full-size result in memory until the user saves it
//! (often well over a gigabyte for a float panorama). Closing the window
//! without saving used to keep it there until the next photo or merge, and a
//! merge that finished after its window was closed stored its result all the
//! same. Closing now discards the results, and a merge started before the
//! last discard drops its result instead of storing it.

use image::DynamicImage;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::app_state::AppState;

/// Moves on at every discard: a merge stores its result only while it has not.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Taken when a merge starts, handed back to [`store_if_current`].
pub fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

/// Puts `result` in `slot` unless the results were discarded since the merge
/// began at `started`; then it is dropped. True when stored.
pub fn store_if_current<T>(slot: &Mutex<Option<T>>, started: u64, result: T) -> bool {
    // Checked under the slot's lock: a discard that moves the generation on
    // first finds the slot empty or this result in it, which it then drops.
    let mut held = slot.lock().unwrap_or_else(|e| e.into_inner());
    if GENERATION.load(Ordering::SeqCst) != started {
        return false;
    }
    *held = Some(result);
    true
}

/// Empties every slot, and makes a merge still running drop its result.
fn discard<T>(slots: &[&Mutex<Option<T>>]) {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    for slot in slots {
        // Dropped outside the lock.
        let _gone = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

// RapidRAW 5e7882fe7: src-tauri/src/merge/panorama/mod.rs `discard_panorama`;
// RapidRAW 3bb441705: src-tauri/src/merge/mod.rs `discard_merge` (for all three)
/// Frees the panorama, HDR and focus stack results left unsaved.
#[tauri::command]
pub fn discard_merge_results(state: tauri::State<'_, AppState>) {
    discard::<DynamicImage>(&[
        &state.panorama_result,
        &state.hdr_result,
        &state.focus_stack_result,
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    // The generation is shared by every test in this process, so each test
    // works on its own slots and only asserts on them.

    #[test]
    fn a_discard_empties_every_slot() {
        let (a, b) = (Mutex::new(Some(1)), Mutex::new(Some(2)));
        discard(&[&a, &b]);
        assert_eq!(*a.lock().unwrap(), None);
        assert_eq!(*b.lock().unwrap(), None);
    }

    #[test]
    fn a_merge_that_finishes_after_a_discard_drops_its_result() {
        let slot = Mutex::new(None);
        let started = generation();
        discard::<u8>(&[]);
        assert!(!store_if_current(&slot, started, 7));
        assert_eq!(*slot.lock().unwrap(), None);
    }

    #[test]
    fn a_merge_with_no_discard_since_it_began_keeps_its_result() {
        let slot = Mutex::new(None);
        // Retried: another test may discard between the two lines.
        let stored = (0..100).any(|_| store_if_current(&slot, generation(), 7));
        assert!(stored);
        assert_eq!(*slot.lock().unwrap(), Some(7));
    }
}
