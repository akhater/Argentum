//! Locks a caught panic can poison are taken back, not unwrapped. Ours; tests only.
//!
//! The preview worker catches a panic in a render (RapidRAW cc480a4e) and goes on. A render
//! that panics while it holds `cached_preview` leaves that lock poisoned, so after it a plain
//! `.unwrap()` panics on every call (the export size estimate stopped working for the
//! session) and an `if let Ok(..)` silently skips its work (the preview cache stopped
//! clearing). Every taker recovers the value with `unwrap_or_else(PoisonError::into_inner)`;
//! the cache is rebuilt from scratch on a mismatch anyway.

use super::ui_thread::{flat, sources};

/// Locks held across a render whose panic is caught.
const HELD_ACROSS_A_CAUGHT_PANIC: [&str; 1] = [".cached_preview.lock()"];

#[test]
fn every_lock_a_caught_panic_can_poison_is_recovered() {
    let mut caught = Vec::new();
    for (path, source) in sources() {
        if path.ends_with("lock_recovery_scan.rs") {
            continue;
        }
        let code = flat(&source);
        for lock in HELD_ACROSS_A_CAUGHT_PANIC {
            for (at, _) in code.match_indices(lock) {
                if !code[at + lock.len()..].starts_with(".unwrap_or_else(") {
                    let from = at.saturating_sub(40);
                    let line = code.get(from..at + lock.len() + 20).unwrap_or(lock);
                    caught.push(format!("{}: {line}", path.display()));
                }
            }
        }
    }
    assert!(caught.is_empty(), "not recovered: {caught:#?}");
}
