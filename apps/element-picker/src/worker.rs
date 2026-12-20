//! UI Automation runs on its own thread: its calls can reach back into the
//! windows of the process being read, including this app's own panel, so
//! the UI thread never makes them and never waits for them.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use element_picker_core::Pick;
use element_picker_uia::desktop::Window;
use element_picker_uia::{Hover, Uia};

pub enum Job {
    Hover(i32, i32),
    Pick(i32, i32),
}

pub enum Done {
    Hover(Option<Hover>),
    Pick(Box<Result<Pick, String>>),
}

pub struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl Worker {
    /// Starts the thread; each finished job posts app message `n` to `notify`.
    pub fn spawn(notify: Window, n: u32) -> Worker {
        let (jobs, job_rx) = channel::<Job>();
        let (done_tx, done) = channel::<Done>();
        thread::Builder::new()
            .name("ui-automation".into())
            .spawn(move || {
                let uia = Uia::new().map_err(|e| e.to_string());
                while let Ok(first) = job_rx.recv() {
                    // Only the latest hover matters; a pick wins over hovers.
                    let mut job = first;
                    while let Ok(next) = job_rx.try_recv() {
                        if !matches!(job, Job::Pick(..)) || matches!(next, Job::Pick(..)) {
                            job = next;
                        }
                    }
                    let result = match (&uia, job) {
                        (Ok(u), Job::Hover(x, y)) => Done::Hover(u.hover_at(x, y).ok()),
                        (Ok(u), Job::Pick(x, y)) => Done::Pick(Box::new(u.pick_at(x, y).map_err(|e| e.to_string()))),
                        (Err(_), Job::Hover(..)) => Done::Hover(None),
                        (Err(e), Job::Pick(..)) => Done::Pick(Box::new(Err(e.clone()))),
                    };
                    if done_tx.send(result).is_err() {
                        break;
                    }
                    notify.post(n, 0, 0);
                }
            })
            .expect("start the UI Automation thread");
        Worker { jobs, done }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    pub fn take(&self) -> Vec<Done> {
        self.done.try_iter().collect()
    }
}
