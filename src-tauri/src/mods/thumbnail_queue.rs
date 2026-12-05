//! How many thumbnails wait in the queue. Ours.
//!
//! The library sends the photos it wants thumbnails for; the queue keeps at
//! most [`MAX_QUEUED_THUMBNAILS`], the oldest requests going first. A request
//! of more than that many photos on its own used to empty the queue and then
//! keep popping an empty queue forever, holding its lock: thumbnails stopped
//! for good. Now the request itself is cut to the limit first.

use std::collections::VecDeque;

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

#[cfg(test)]
mod tests {
    use super::{MAX_QUEUED_THUMBNAILS, make_room};
    use std::collections::VecDeque;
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
}
