//! The preview worker's loop. Ours.
//!
//! One thread renders every editor preview, one job at a time, skipping to the
//! newest job waiting. A render that panicked used to end that thread: the
//! editor stopped updating until the app was restarted. Now the panic is
//! caught, the job it was rendering goes unanswered, and the worker takes the
//! next one.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

/// Takes jobs from `jobs` until every sender is gone, skipping to the newest
/// one waiting, and runs each through `render`. A render that panics is
/// logged and the loop goes on.
pub fn serve_latest<J>(jobs: Receiver<J>, mut render: impl FnMut(J)) {
    while let Ok(mut job) = jobs.recv() {
        while let Ok(latest) = jobs.try_recv() {
            job = latest;
        }
        // RapidRAW cc480a4e2: src-tauri/src/lib.rs `start_preview_worker`
        if catch_unwind(AssertUnwindSafe(|| render(job))).is_err() {
            log::error!("Preview worker error: Preview rendering panicked");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::serve_latest;
    use std::sync::mpsc;
    use std::time::Duration;

    type Job = Box<dyn FnOnce() + Send>;

    #[test]
    fn a_render_that_panics_does_not_end_the_worker() {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let worker = std::thread::spawn(move || serve_latest(inbox, |job| job()));

        let (started, panicking) = mpsc::channel();
        jobs.send(Box::new(move || {
            started.send(()).unwrap();
            panic!("a render that panics");
        }))
        .unwrap();
        panicking
            .recv_timeout(Duration::from_secs(5))
            .expect("the first job ran");

        let (done, rendered) = mpsc::channel();
        // Sent after the panic began; a dead worker leaves it unanswered.
        let _ = jobs.send(Box::new(move || done.send(()).unwrap()));
        rendered
            .recv_timeout(Duration::from_secs(5))
            .expect("the worker rendered the job after the panic");

        drop(jobs);
        worker
            .join()
            .expect("the worker ends when the senders are gone");
    }

    #[test]
    fn only_the_newest_waiting_job_is_rendered() {
        let (jobs, inbox) = mpsc::channel();
        for n in 1..=3 {
            jobs.send(n).unwrap();
        }
        drop(jobs);
        let mut rendered = Vec::new();
        serve_latest(inbox, |n| rendered.push(n));
        assert_eq!(rendered, [3]);
    }
}
