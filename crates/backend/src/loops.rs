//! Scheduling of the two background workers that are not part of the sync loop:
//!
//! * the **outbox sender**: a periodic safety net every 15 s, plus per-account
//!   wake-ups — `At(deadline)` scheduled by `send` for the end of the undo-send
//!   window (+500 ms), and `Now` for a manual retry;
//! * the **transfer worker**: drains the cross-account transfer queue every 15 s
//!   and whenever something was enqueued.
//!
//! Both are plain `recv_timeout` loops over a crossbeam channel; the work itself
//! is a callback, so the scheduling is testable without a backend.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError};

/// Period of both safety-net ticks.
pub(crate) const PERIOD: Duration = Duration::from_secs(15);

pub(crate) enum SenderMsg {
    /// Process this account's outbox now.
    Now(i64),
    /// Process this account's outbox at `deadline` (end of the undo-send window).
    At(Instant, i64),
    Shutdown,
}

pub(crate) enum TransferMsg {
    Wake,
    Shutdown,
}

/// Runs until `Shutdown` (or every sender is dropped). `work(Some(account))` for a
/// targeted wake-up, `work(None)` for the periodic pass over all accounts.
pub(crate) fn run_sender_loop(rx: &Receiver<SenderMsg>, period: Duration, mut work: impl FnMut(Option<i64>)) {
    let mut due: BinaryHeap<Reverse<(Instant, i64)>> = BinaryHeap::new();
    let mut next_periodic = Instant::now() + period;
    loop {
        let next = due.peek().map_or(next_periodic, |Reverse((at, _))| (*at).min(next_periodic));
        match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(SenderMsg::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(SenderMsg::Now(account)) => {
                work(Some(account));
                continue;
            }
            Ok(SenderMsg::At(at, account)) => {
                due.push(Reverse((at, account)));
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        let mut accounts: Vec<i64> = Vec::new();
        while let Some(Reverse((at, account))) = due.peek().copied() {
            if at > now {
                break;
            }
            due.pop();
            if !accounts.contains(&account) {
                accounts.push(account);
            }
        }
        for account in accounts {
            work(Some(account));
        }
        if now >= next_periodic {
            next_periodic = now + period;
            work(None);
        }
    }
}

/// Runs until `Shutdown`; `drain()` on every wake-up and every `period`.
pub(crate) fn run_transfer_loop(rx: &Receiver<TransferMsg>, period: Duration, mut drain: impl FnMut()) {
    loop {
        match rx.recv_timeout(period) {
            Ok(TransferMsg::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(TransferMsg::Wake) | Err(RecvTimeoutError::Timeout) => drain(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crossbeam_channel::unbounded;
    use parking_lot::Mutex;

    use super::*;

    const LONG: Duration = Duration::from_secs(3600);

    /// The sender channel, what the loop worked on (`Some(account)` / `None` = periodic) and its thread.
    type Harness = (crossbeam_channel::Sender<SenderMsg>, Arc<Mutex<Vec<Option<i64>>>>, std::thread::JoinHandle<()>);

    fn sender(period: Duration) -> Harness {
        let (tx, rx) = unbounded();
        let seen: Arc<Mutex<Vec<Option<i64>>>> = Arc::default();
        let sink = seen.clone();
        let handle = std::thread::spawn(move || run_sender_loop(&rx, period, |a| sink.lock().push(a)));
        (tx, seen, handle)
    }

    fn wait_for(seen: &Mutex<Vec<Option<i64>>>, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while seen.lock().len() < n {
            assert!(Instant::now() < deadline, "sender work not reached");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_send_is_processed_when_its_undo_window_ends_and_not_before() {
        let (tx, seen, handle) = sender(LONG);
        tx.send(SenderMsg::At(Instant::now() + Duration::from_millis(300), 7)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(seen.lock().is_empty(), "must hold the message during the undo window");
        wait_for(&seen, 1);
        assert_eq!(*seen.lock(), [Some(7)]);
        tx.send(SenderMsg::Shutdown).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn several_sends_for_one_account_collapse_into_one_pass_per_wakeup() {
        let (tx, seen, handle) = sender(LONG);
        let at = Instant::now() + Duration::from_millis(100);
        tx.send(SenderMsg::At(at, 1)).unwrap();
        tx.send(SenderMsg::At(at, 1)).unwrap();
        tx.send(SenderMsg::At(at, 2)).unwrap();
        wait_for(&seen, 2);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(*seen.lock(), [Some(1), Some(2)]);
        tx.send(SenderMsg::Shutdown).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn a_retry_is_processed_immediately() {
        let (tx, seen, handle) = sender(LONG);
        tx.send(SenderMsg::Now(3)).unwrap();
        wait_for(&seen, 1);
        assert_eq!(*seen.lock(), [Some(3)]);
        tx.send(SenderMsg::Shutdown).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn the_periodic_safety_net_runs_over_all_accounts() {
        let (tx, seen, handle) = sender(Duration::from_millis(50));
        wait_for(&seen, 2);
        assert!(seen.lock().iter().all(Option::is_none));
        tx.send(SenderMsg::Shutdown).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn dropping_every_sender_stops_the_loop() {
        let (tx, _seen, handle) = sender(LONG);
        drop(tx);
        handle.join().unwrap();
    }

    #[test]
    fn the_transfer_loop_drains_on_wake_and_on_the_period() {
        let (tx, rx) = unbounded();
        let count = Arc::new(Mutex::new(0usize));
        let c = count.clone();
        let handle = std::thread::spawn(move || run_transfer_loop(&rx, Duration::from_millis(80), || *c.lock() += 1));
        tx.send(TransferMsg::Wake).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while *count.lock() < 3 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        tx.send(TransferMsg::Shutdown).unwrap();
        handle.join().unwrap();
    }
}
