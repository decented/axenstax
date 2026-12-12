//! Completion receipts for guardian copy workers. The queue retains no
//! message body, relay address, event ID or identity. Jobs run concurrently,
//! and waiting on exit spends one budget across them all.

use crate::server_identity::admin_relay::PublishReceipt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub(super) type Outcome = Result<PublishReceipt, ()>;

#[derive(Default)]
pub(super) struct Pending {
    jobs: Vec<Receiver<Outcome>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Report {
    pub(super) accepted: usize,
    pub(super) unconfirmed: usize,
    pub(super) failed: usize,
    pub(super) waiting: usize,
}

impl Pending {
    pub(super) fn start(&mut self, deliver: impl FnOnce() -> Outcome + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("guardian-copy".into())
            .spawn(move || {
                let _ = tx.send(deliver());
            });
        if worker.is_ok() {
            self.jobs.push(rx);
        } else {
            log::warn!("[guardian-copy] could not start the worker");
        }
    }

    /// Zero budget polls without blocking. Each completion is counted once.
    pub(super) fn collect(&mut self, budget: Duration) -> Report {
        let mut report = Report::default();
        if self.jobs.is_empty() {
            return report;
        }
        let deadline = Instant::now() + budget;
        self.jobs.retain(|job| {
            match job.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Ok(PublishReceipt::Accepted)) => report.accepted += 1,
                Ok(Ok(PublishReceipt::Unconfirmed)) => report.unconfirmed += 1,
                Ok(Err(())) | Err(RecvTimeoutError::Disconnected) => report.failed += 1,
                Err(RecvTimeoutError::Timeout) => return true,
            }
            false
        });
        report.waiting = self.jobs.len();
        if report.failed != 0 || report.unconfirmed != 0 {
            log::warn!("[guardian-copy] some batches lacked relay confirmation");
        }
        if report.accepted != 0 {
            log::debug!("[guardian-copy] relay accepted a batch");
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Copier, said_line};
    use super::*;

    fn enabled_copier() -> Copier {
        let mut copier = Copier::default();
        let guardian = (
            nostr::Keys::generate().public_key(),
            vec!["wss://family.example".into()],
        );
        copier.set_line(Some(&guardian));
        copier
    }

    #[test]
    fn leave_queues_a_partial_batch_and_exit_waits_without_resending() {
        let mut copier = enabled_copier();
        let (release, wait) = std::sync::mpsc::channel();
        copier.test_send = Some(Box::new(move |_| {
            wait.recv_timeout(Duration::from_secs(5)).map_err(|_| ())?;
            Ok(PublishReceipt::Accepted)
        }));
        copier.copy(said_line("bye", 10));
        copier.flush(); // Ordinary world leave returns while the worker is still waiting.
        copier.finish_within(Duration::ZERO);
        assert_eq!(
            copier.jobs.collect(Duration::ZERO).waiting,
            1,
            "the exit budget can expire"
        );
        release.send(()).unwrap();
        copier.finish_within(Duration::from_secs(2));
        assert_eq!(copier.jobs.collect(Duration::ZERO), Report::default());
        assert_eq!(copier.sent.len(), 1, "no duplicate on exit");
    }

    #[test]
    fn quitting_directly_dispatches_the_last_batch_and_consumes_its_receipt() {
        let mut copier = enabled_copier();
        copier.test_send = Some(Box::new(|_| Ok(PublishReceipt::Accepted)));
        copier.copy(said_line("bye", 1));
        copier.finish_within(Duration::from_secs(2));
        assert_eq!(copier.sent.len(), 1);
        assert_eq!(copier.pending(), 0);
        assert_eq!(copier.jobs.collect(Duration::ZERO), Report::default());
    }

    #[test]
    fn only_positive_replies_count_as_relay_acceptance() {
        let mut jobs = Pending::default();
        jobs.start(|| Ok(PublishReceipt::Unconfirmed));
        jobs.start(|| Ok(PublishReceipt::Accepted));
        jobs.start(|| Err(()));
        assert_eq!(
            jobs.collect(Duration::from_secs(5)),
            Report {
                accepted: 1,
                unconfirmed: 1,
                failed: 1,
                waiting: 0
            }
        );
        assert_eq!(jobs.collect(Duration::ZERO), Report::default());
    }
}
