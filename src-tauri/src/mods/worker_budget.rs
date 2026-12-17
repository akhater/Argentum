//! How many workers the free memory has room for. Ours.
//!
//! A pool of workers each holding a whole photo (an export batch, the
//! thumbnails of edited RAWs) is sized by what the machine has free, not only
//! by a count: sixteen thumbnail workers at 0.5 GB each ask for 8 GB. The
//! rule is one function, [`workers_that_fit`], used by both.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use sysinfo::System;

/// What a thumbnail of an edited RAW holds at its peak, per megapixel of the
/// photo: the quarter-size decode (the RAW, its mosaic and the picture the
/// develop makes) is about 0.49 GB at 61 MP, 8 bytes for every pixel (14
/// before the develop took the raw image by value: `decode_memory` measures
/// 4.0 bytes a pixel beside the 2 of the mosaic, where it measured 9.5).
pub const THUMBNAIL_PEAK_BYTES_PER_PIXEL: u64 = 8;

/// The photo size thumbnail workers plan for: the largest common sensor.
/// Their queue does not know a photo's size before it is decoded.
pub const THUMBNAIL_PLANNING_MEGAPIXELS: u64 = 61;

/// How often a thumbnail worker without room looks again.
const WAIT_FOR_ROOM: Duration = Duration::from_millis(250);

/// Memory the system could give a new program now, in bytes; 0 if it cannot say.
pub fn free_memory_bytes() -> u64 {
    let mut system = System::new();
    system.refresh_memory();
    system.available_memory()
}

/// How much of the free memory one piece of work may count on: 70%, the rest
/// stays for the system and the editor.
const MEMORY_HEADROOM_NUMERATOR: u64 = 7;
const MEMORY_HEADROOM_DENOMINATOR: u64 = 10;

/// Whether `needed` bytes are more than the free memory can give, headroom
/// kept. A free figure of 0 means the system could not say: nothing is refused.
pub fn over_headroom(needed: u64, available: u64) -> bool {
    available > 0 && needed > available * MEMORY_HEADROOM_NUMERATOR / MEMORY_HEADROOM_DENOMINATOR
}

/// Bytes in words for a message: "1.5 KB", "6.4 GB".
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// How many workers of `bytes_per_worker` fit in `free_bytes`, rounded down.
/// 0 when none does; callers keep at least one worker.
pub fn workers_that_fit(free_bytes: u64, bytes_per_worker: u64) -> usize {
    if bytes_per_worker == 0 {
        return usize::MAX;
    }
    usize::try_from(free_bytes / bytes_per_worker).unwrap_or(usize::MAX)
}

/// What one thumbnail worker holds at its peak on a photo of `megapixels`.
pub fn thumbnail_peak_bytes(megapixels: u64) -> u64 {
    megapixels
        .saturating_mul(1_000_000)
        .saturating_mul(THUMBNAIL_PEAK_BYTES_PER_PIXEL)
}

/// The thumbnail workers that may run at once: the user's setting is the upper
/// limit, the memory free before any of them started can lower it, and never
/// below one. A free figure of 0 means the system could not say: the setting
/// stands.
pub fn thumbnail_worker_cap(setting: usize, free_bytes: u64, megapixels: u64) -> usize {
    if free_bytes == 0 {
        return setting.max(1);
    }
    setting
        .min(workers_that_fit(
            free_bytes,
            thumbnail_peak_bytes(megapixels),
        ))
        .max(1)
}

/// Thumbnail workers running now. A worker takes a place with [`Self::enter`]
/// before it starts a photo and gives it back by dropping the guard.
#[derive(Default)]
pub struct ThumbnailRoom {
    running: AtomicUsize,
}

pub struct ThumbnailPlace<'a>(&'a ThumbnailRoom);

impl Drop for ThumbnailPlace<'_> {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::SeqCst);
    }
}

impl ThumbnailRoom {
    /// Waits until the memory has room for one more worker, then takes a place.
    /// The workers running hold part of what is free; it is added back to see
    /// what was free before them. With none running a worker always goes on.
    pub fn enter(&self, setting: usize) -> ThumbnailPlace<'_> {
        loop {
            let running = self.running.load(Ordering::SeqCst);
            let free = free_memory_bytes();
            let before_the_workers = free.saturating_add(
                (running as u64)
                    .saturating_mul(thumbnail_peak_bytes(THUMBNAIL_PLANNING_MEGAPIXELS)),
            );
            let cap =
                thumbnail_worker_cap(setting, before_the_workers, THUMBNAIL_PLANNING_MEGAPIXELS);
            if running < cap
                && self
                    .running
                    .compare_exchange(running, running + 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                return ThumbnailPlace(self);
            }
            std::thread::sleep(WAIT_FOR_ROOM);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn a_61_megapixel_thumbnail_counts_about_half_a_gigabyte() {
        assert_eq!(thumbnail_peak_bytes(61), 488_000_000);
        assert_eq!(thumbnail_peak_bytes(24), 192_000_000);
    }

    #[test]
    fn workers_that_fit_rounds_down() {
        assert_eq!(workers_that_fit(10 * GB, 4 * GB), 2);
        assert_eq!(workers_that_fit(3 * GB, 4 * GB), 0);
        assert_eq!(workers_that_fit(GB, 0), usize::MAX);
    }

    #[test]
    fn the_setting_is_the_upper_limit_and_one_the_lower() {
        // Plenty free: the setting stands.
        assert_eq!(thumbnail_worker_cap(4, 64 * GB, 61), 4);
        assert_eq!(thumbnail_worker_cap(16, 64 * GB, 61), 16);
        // 16 workers of 61 MP want 7.8 GB; 4 GB free allows 8.
        assert_eq!(thumbnail_worker_cap(16, 4 * GB, 61), 8);
        // Smaller photos fit more.
        assert_eq!(thumbnail_worker_cap(16, 4 * GB, 24), 16);
        // Less than one worker's worth free still leaves one.
        assert_eq!(thumbnail_worker_cap(4, GB / 4, 61), 1);
        // The setting is never exceeded, and 0 is read as 1.
        assert_eq!(thumbnail_worker_cap(2, 64 * GB, 61), 2);
        assert_eq!(thumbnail_worker_cap(0, 64 * GB, 61), 1);
        // A system that cannot say leaves the setting alone.
        assert_eq!(thumbnail_worker_cap(8, 0, 61), 8);
    }
}
