//! How many thumbnails wait in the queue. Ours.
//!
//! The library sends the photos it wants thumbnails for; the queue keeps at
//! most [`MAX_QUEUED_THUMBNAILS`], the oldest requests going first. A request
//! of more than that many photos on its own used to empty the queue and then
//! keep popping an empty queue forever, holding its lock: thumbnails stopped
//! for good. Now the request itself is cut to the limit first.

use std::collections::{HashSet, VecDeque};
use std::sync::{Mutex, PoisonError};

/// The most thumbnail requests that wait at once.
pub const MAX_QUEUED_THUMBNAILS: usize = 500;

// RapidRAW 9036822f: src-tauri/src/library/thumbnails.rs `update_thumbnail_queue`
/// Makes room in `queue` for `incoming`: `incoming` is cut to
/// [`MAX_QUEUED_THUMBNAILS`], then the oldest waiting requests go until both
/// fit.
pub fn make_room(queue: &mut VecDeque<String>, incoming: &mut Vec<String>) {
    incoming.truncate(MAX_QUEUED_THUMBNAILS);
    while queue.len() + incoming.len() > MAX_QUEUED_THUMBNAILS && queue.pop_front().is_some() {}
}

/// Works on `path`, which this worker claimed in `claimed` (`processing_now`), and lets the
/// claim go however `work` ends. Whether `work` finished.
///
/// A panic in one photo's thumbnail is caught and logged here, as the preview worker does
/// (RapidRAW cc480a4e): it ends that thumbnail, not the worker thread, and with the claim gone
/// the photo can be asked for again. Before, the worker ended for the session and the photo
/// stayed claimed, so it never got a thumbnail until a restart.
pub fn work_on_claimed(path: &str, claimed: &Mutex<HashSet<String>>, work: impl FnOnce()) -> bool {
    let finished = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_ok();
    if !finished {
        log::error!("The thumbnail of {path} panicked; its worker goes on.");
    }
    claimed
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(path);
    finished
}

#[cfg(test)]
mod tests {
    use super::{MAX_QUEUED_THUMBNAILS, make_room, work_on_claimed};
    use std::collections::HashSet;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::mpsc;
    use std::time::Duration;

    fn paths(prefix: &str, count: usize) -> Vec<String> {
        (0..count).map(|n| format!("{prefix}{n}.raf")).collect()
    }

    /// `make_room` on another thread, given a few seconds: the spin it replaces
    /// never returned.
    fn make_room_in_time(
        mut queue: VecDeque<String>,
        mut incoming: Vec<String>,
    ) -> (VecDeque<String>, Vec<String>) {
        let (done, result) = mpsc::channel();
        std::thread::spawn(move || {
            make_room(&mut queue, &mut incoming);
            let _ = done.send((queue, incoming));
        });
        result
            .recv_timeout(Duration::from_secs(5))
            .expect("make_room never returned")
    }

    #[test]
    fn a_request_over_the_limit_is_cut_and_returns() {
        let (queue, incoming) = make_room_in_time(
            paths("old", 10).into(),
            paths("new", MAX_QUEUED_THUMBNAILS + 1),
        );
        assert!(queue.is_empty());
        assert_eq!(incoming, paths("new", MAX_QUEUED_THUMBNAILS));
    }

    #[test]
    fn the_oldest_waiting_requests_make_room() {
        let (queue, incoming) = make_room_in_time(paths("old", 300).into(), paths("new", 250));
        assert_eq!(queue.len(), 250);
        assert_eq!(queue.front().map(String::as_str), Some("old50.raf"));
        assert_eq!(incoming.len(), 250);
    }

    #[test]
    fn requests_that_fit_keep_everything() {
        let (queue, incoming) = make_room_in_time(paths("old", 3).into(), paths("new", 2));
        assert_eq!(queue.len(), 3);
        assert_eq!(incoming.len(), 2);
    }

    fn claimed(path: &str) -> Mutex<HashSet<String>> {
        Mutex::new(HashSet::from([path.to_string()]))
    }

    #[test]
    fn a_finished_thumbnail_lets_its_claim_go() {
        let claimed = claimed("a.raf");
        assert!(work_on_claimed("a.raf", &claimed, || {}));
        assert!(claimed.lock().unwrap().is_empty());
    }

    /// A panic in one photo's thumbnail ends that thumbnail, not the worker, and the photo can be
    /// asked for again.
    #[test]
    fn a_panicking_thumbnail_lets_its_claim_go_and_the_worker_goes_on() {
        let claimed = claimed("a.raf");
        let finished = work_on_claimed("a.raf", &claimed, || panic!("a bad photo"));
        assert!(!finished);
        assert!(claimed.lock().unwrap().is_empty());
    }
}
