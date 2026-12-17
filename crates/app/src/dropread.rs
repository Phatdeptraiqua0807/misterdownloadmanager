//! What was dropped on MDM, looked at beside the window.
//!
//! A dropped internet shortcut (a Windows `.url`, a Linux desktop's `.desktop` link, #2684) is a
//! file to read, and a dropped list of addresses (.txt, .ef2, .htm, .csv) a file to look for: both
//! are file calls, which the window's thread never makes (diskwatch.rs). A shortcut on a network
//! share that doesn't answer, or on a drive waking up, held the window for as long. Each drop is
//! looked at on a thread of its own now, and the window takes what was found on a later frame, in
//! the order the drops came (`App::dropped`).

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// What one drop was found to hold, in the order dropped.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The lists of addresses dropped (files to import).
    pub lists: Vec<String>,
    /// Everything else that goes on: addresses, magnet links and files as dropped, a shortcut's
    /// address in its place.
    pub items: Vec<String>,
    /// The shortcuts not followed, each with why, for the user.
    pub refused: Vec<String>,
}

/// The drops being looked at. Never waits: [`DropReads::take`] gives what has come.
#[derive(Default)]
pub struct DropReads {
    /// Oldest first: a drop is taken only after every one before it.
    queue: VecDeque<Receiver<Found>>,
}

impl DropReads {
    /// Look at `dropped` with `look` on a thread of its own; `wake` when it is done (the window's
    /// repaint, so that it takes it).
    pub fn look(
        &mut self,
        dropped: Vec<String>,
        look: impl FnOnce(Vec<String>) -> Found + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) {
        let (tx, rx) = channel();
        crate::launch::spawn("dropped files", move || {
            if tx.send(look(dropped)).is_ok() {
                wake();
            }
        });
        self.queue.push_back(rx);
    }

    /// The drops looked at since the last call, in the order they came: one still being looked
    /// at holds back those after it.
    pub fn take(&mut self) -> Vec<Found> {
        let mut out = Vec::new();
        while let Some(rx) = self.queue.front() {
            match rx.try_recv() {
                Ok(found) => out.push(found),
                Err(TryRecvError::Empty) => break,
                // Its thread couldn't start (logged by `launch::spawn`), or ended without an answer.
                Err(TryRecvError::Disconnected) => {
                    tracing::warn!("a drop was not looked at: no answer from its thread");
                }
            }
            self.queue.pop_front();
        }
        out
    }

    /// Whether a drop is still being looked at.
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        !self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn found(item: &str) -> Found {
        Found {
            items: vec![item.to_owned()],
            ..Default::default()
        }
    }

    fn wait_for(reads: &mut DropReads, n: usize) -> Vec<Found> {
        let until = Instant::now() + Duration::from_secs(10);
        let mut got = Vec::new();
        while got.len() < n && Instant::now() < until {
            got.extend(reads.take());
            // sleep-ok: a pause between polls, bounded by the deadline above.
            std::thread::sleep(Duration::from_millis(5));
        }
        got
    }

    /// A drop that takes its time (a shortcut on a share that doesn't answer) holds up neither
    /// the caller nor the order: the drops after it come after it.
    #[test]
    fn drops_come_in_the_order_dropped_and_never_wait() {
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let mut reads = DropReads::default();
        let at = Instant::now();
        let slow = gate.clone();
        reads.look(
            vec!["first".into()],
            move |d| {
                drop(slow.lock().unwrap());
                found(&d[0])
            },
            || {},
        );
        let (woke, second_done) = std::sync::mpsc::channel();
        reads.look(
            vec!["second".into()],
            |d| found(&d[0]),
            move || {
                let _ = woke.send(());
            },
        );
        assert!(
            at.elapsed() < Duration::from_secs(1),
            "looking doesn't wait"
        );
        // The second has been looked at (its wake came after its answer was sent).
        second_done
            .recv_timeout(Duration::from_secs(10))
            .expect("the second drop was looked at");
        assert!(reads.take().is_empty(), "the second waits for the first");
        assert!(reads.busy());
        drop(held);
        let got = wait_for(&mut reads, 2);
        assert_eq!(got, vec![found("first"), found("second")]);
        assert!(!reads.busy());
    }
}
