//! How far a long command has got, and whether whoever waits for it has given up: what a front end shows while it opens a big
//! project on a thread of its own, and its Cancel. A session holds one ([`crate::engine::Session::progress`]); a command that
//! reads a file passes it to the read's [`crate::memory::Budget`], so every place a read checks its memory is a place it stops
//! when cancelled, with nothing changed.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What a cancelled command says.
pub const CANCELLED: &str = "cancelled";

/// Work measured within the current stage. Some stages have no known total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub stage: &'static str,
    pub done: u64,
    pub total: Option<u64>,
    pub read_bytes: u64,
    pub unpacked_bytes: u64,
}

/// A long command's progress: the stage it is at, how much of it is done of how much, and whether to stop.
#[derive(Debug, Default)]
pub struct Progress {
    stage: Mutex<&'static str>,
    done: AtomicU64,
    total: AtomicU64,
    read_bytes: AtomicU64,
    unpacked_bytes: AtomicU64,
    cancel: AtomicBool,
}

impl Progress {
    pub fn new() -> Progress {
        Progress::default()
    }

    /// A new stage, `total` steps long (0: not counted).
    pub fn stage(&self, stage: &'static str, total: u64) {
        if let Ok(mut s) = self.stage.lock() {
            *s = stage;
            self.done.store(0, Ordering::Relaxed);
            self.total.store(total, Ordering::Relaxed);
            self.read_bytes.store(0, Ordering::Relaxed);
            self.unpacked_bytes.store(0, Ordering::Relaxed);
        }
    }

    /// `n` more steps of the stage done.
    pub fn step(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
    }

    pub fn add_read_bytes(&self, n: u64) {
        self.read_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn add_unpacked_bytes(&self, n: u64) {
        self.unpacked_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> Snapshot {
        let stage = self.stage.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let total = self.total.load(Ordering::Relaxed);
        Snapshot {
            stage: *stage,
            done: self.done.load(Ordering::Relaxed),
            total: (total != 0).then_some(total),
            read_bytes: self.read_bytes.load(Ordering::Relaxed),
            unpacked_bytes: self.unpacked_bytes.load(Ordering::Relaxed),
        }
    }

    /// The stage, and how far through it: a fraction from 0 to 1, none where it isn't counted.
    pub fn now(&self) -> (&'static str, Option<f32>) {
        let Snapshot { stage, done, total, .. } = self.snapshot();
        (stage, total.map(|total| (done.min(total) as f64 / total as f64) as f32))
    }

    /// Asks the command to stop at the next place it looks.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// An error once cancelled.
    pub fn check(&self) -> Result<(), String> {
        if self.cancelled() { Err(CANCELLED.into()) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_keeps_real_counts_even_without_a_total() {
        let p = Progress::new();
        p.stage("Decoding", 0);
        p.step(3);
        p.add_read_bytes(1024);
        p.add_unpacked_bytes(4096);
        assert_eq!(p.snapshot(), Snapshot { stage: "Decoding", done: 3, total: None, read_bytes: 1024, unpacked_bytes: 4096 });
        assert_eq!(p.now(), ("Decoding", None));
        p.stage("Checking", 10);
        assert_eq!(p.snapshot(), Snapshot { stage: "Checking", done: 0, total: Some(10), read_bytes: 0, unpacked_bytes: 0 });
    }

    #[test]
    fn progress_says_its_stage_and_fraction_and_stops_once_cancelled() {
        let p = Progress::new();
        assert_eq!(p.now(), ("", None));
        p.stage("Reading elements", 4);
        p.step(1);
        assert_eq!(p.now(), ("Reading elements", Some(0.25)));
        p.step(10);
        assert_eq!(p.now().1, Some(1.0), "never past the whole");
        assert!(p.check().is_ok());
        p.cancel();
        assert_eq!(p.check(), Err(CANCELLED.to_string()));
    }
}
