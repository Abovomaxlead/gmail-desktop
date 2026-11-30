//! Top-level sync orchestrator for all connected accounts. On a periodic timer
//! (and on demand via [`SyncLoop::tick_now`], e.g. F9), for every connected
//! account it wakes due snoozes, replays any thread actions queued while
//! offline, runs one delta + label sync pass (guarded so overlapping triggers
//! don't double-run), and pumps the per-account backfill queue with a delay
//! between pages until each account catches up on history.
//!
//! Threads: one ticker thread (immediate tick, then every `delta_interval`);
//! each tick fans out short-lived worker threads (snooze wake, one delta pass
//! per account, one backfill pump per account that still needs it).

use std::collections::HashSet;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use gn_core::types::{ConnectionState, StoreChangedEvent, StoreScope};
use gn_store::{Store, now_ms};
use parking_lot::{Condvar, Mutex};

use crate::backfill::{BackfillProgress, backfill_step};
use crate::delta::{NewInboxMessage, run_delta};
use crate::labels::sync_labels;
use crate::offline_actions::process_action_queue;
use crate::snooze::wake_due_snoozes;
use crate::{ClientFor, GmailApi};

pub type Broadcast = Arc<dyn Fn(StoreChangedEvent) + Send + Sync>;

/// New inbox mail arrived for the account (called per message, as it lands).
pub type OnNewMail = Box<dyn Fn(i64, &[NewInboxMessage]) + Send + Sync>;
/// A snoozed thread woke: `(account, thread, subject)`.
pub type OnSnoozeWake = Box<dyn Fn(i64, &str, &str) + Send + Sync>;

/// Callbacks the loop raises for the notification layer.
pub struct SyncHooks {
    pub on_new_mail: OnNewMail,
    pub on_snooze_wake: OnSnoozeWake,
}

impl SyncHooks {
    pub fn none() -> Self {
        Self { on_new_mail: Box::new(|_, _| {}), on_snooze_wake: Box::new(|_, _, _| {}) }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SyncLoopConfig {
    /// Period of the full pass. Default 45 s.
    pub delta_interval: Duration,
    /// Pause between two backfill pages. Default 2 s.
    pub backfill_gap: Duration,
}

impl Default for SyncLoopConfig {
    fn default() -> Self {
        Self { delta_interval: Duration::from_secs(45), backfill_gap: Duration::from_secs(2) }
    }
}

#[derive(Default)]
struct Guards {
    /// Accounts with a delta pass in flight.
    running: HashSet<i64>,
    /// Accounts that were triggered again while in flight: exactly one rerun is owed.
    rerun: HashSet<i64>,
    /// Accounts with a backfill pump alive.
    backfilling: HashSet<i64>,
}

struct Inner {
    store: Arc<Store>,
    client_for: ClientFor,
    broadcast: Broadcast,
    hooks: SyncHooks,
    cfg: SyncLoopConfig,
    guards: Mutex<Guards>,
    stopped: Mutex<bool>,
    stop_signal: Condvar,
}

/// The sync orchestrator. Cheap to clone-share via `Arc`.
pub struct SyncLoop {
    inner: Arc<Inner>,
    ticker: Mutex<Option<JoinHandle<()>>>,
}

impl SyncLoop {
    pub fn new(store: Arc<Store>, client_for: ClientFor, broadcast: Broadcast, hooks: SyncHooks, cfg: SyncLoopConfig) -> Self {
        let inner = Inner {
            store,
            client_for,
            broadcast,
            hooks,
            cfg,
            guards: Mutex::default(),
            stopped: Mutex::new(false),
            stop_signal: Condvar::new(),
        };
        Self { inner: Arc::new(inner), ticker: Mutex::new(None) }
    }

    /// Spawns the ticker thread: one immediate pass, then one every `delta_interval`.
    pub fn start(&self) {
        let mut ticker = self.ticker.lock();
        if ticker.is_some() {
            return;
        }
        let inner = self.inner.clone();
        *ticker = std::thread::Builder::new()
            .name("gn-sync-ticker".into())
            .spawn(move || {
                loop {
                    inner.tick();
                    if !inner.sleep_unless_stopped(inner.cfg.delta_interval) {
                        return;
                    }
                }
            })
            .map_err(|e| log::error!("[sync] cannot start the ticker thread: {e}"))
            .ok();
    }

    /// Runs one full pass now (F9 / sync-now): snooze wake, delta + labels for every
    /// connected account, backfill pump. Returns immediately; the work happens on
    /// worker threads. The per-account guards apply, so a pass already in flight is
    /// not doubled — the demand coalesces into one rerun.
    pub fn tick_now(&self) {
        self.inner.tick();
    }

    /// Runs delta + labels for a single account on demand.
    pub fn tick_account(&self, account_id: i64) {
        self.inner.tick_account(account_id);
    }

    /// Stops the ticker and asks backfill pumps to wind down. Passes already in
    /// flight finish their current request.
    pub fn shutdown(&self) {
        *self.inner.stopped.lock() = true;
        self.inner.stop_signal.notify_all();
        if let Some(handle) = self.ticker.lock().take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SyncLoop {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Releases a guard slot even if the pass panics.
struct RunGuard {
    inner: Arc<Inner>,
    account_id: i64,
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        let rerun = {
            let mut g = self.inner.guards.lock();
            g.running.remove(&self.account_id);
            g.rerun.remove(&self.account_id)
        };
        if rerun && !self.inner.is_stopped() {
            // The rerun re-enters tick_account rather than replaying the finished pass,
            // so connection state is re-checked and an account that disconnected while
            // the first pass was in flight is simply skipped.
            self.inner.tick_account(self.account_id);
        }
    }
}

impl Inner {
    fn is_stopped(&self) -> bool {
        *self.stopped.lock()
    }

    /// Sleeps `d`; returns `false` when shutdown was requested meanwhile.
    fn sleep_unless_stopped(&self, d: Duration) -> bool {
        let deadline = std::time::Instant::now() + d;
        let mut stopped = self.stopped.lock();
        while !*stopped {
            if self.stop_signal.wait_until(&mut stopped, deadline).timed_out() {
                break;
            }
        }
        !*stopped
    }

    fn emit(&self, scope: StoreScope, account_id: Option<i64>) {
        (self.broadcast)(StoreChangedEvent { scope, account_id });
    }

    fn connected_accounts(&self) -> Vec<(i64, String)> {
        match self.store.list_accounts() {
            Ok(accounts) => accounts
                .into_iter()
                .filter(|a| a.connection_state == ConnectionState::Connected)
                .map(|a| (a.id, a.email))
                .collect(),
            Err(e) => {
                log::warn!("[sync] cannot list accounts: {e}");
                Vec::new()
            }
        }
    }

    fn spawn(&self, name: String, f: impl FnOnce() + Send + 'static) -> bool {
        match std::thread::Builder::new().name(name).spawn(f) {
            Ok(_) => true,
            Err(e) => {
                log::error!("[sync] cannot spawn a worker thread: {e}");
                false
            }
        }
    }

    fn tick(self: &Arc<Self>) {
        if self.is_stopped() {
            return;
        }
        let me = self.clone();
        self.spawn("gn-sync-snooze".into(), move || {
            let result = wake_due_snoozes(
                &me.store,
                &|id| (me.client_for)(id),
                &|account_id| {
                    me.emit(StoreScope::Threads, Some(account_id));
                    me.emit(StoreScope::Snoozes, Some(account_id));
                },
                &|account, thread, subject| (me.hooks.on_snooze_wake)(account, thread, subject),
                now_ms(),
            );
            if let Err(e) = result {
                log::warn!("[snooze] {e}");
            }
        });
        // Deliberate fan-out: each connected account ticks independently and
        // concurrently (own per-account guard) — accounts are wholly independent and
        // each has its own Gmail API quota, so there's no benefit to serializing them.
        let accounts = self.connected_accounts();
        for (id, _) in &accounts {
            self.tick_account(*id);
        }
        for (id, email) in accounts {
            self.start_backfill(id, email);
        }
    }

    fn start_backfill(self: &Arc<Self>, account_id: i64, email: String) {
        match self.store.get_sync_state(account_id) {
            Ok(state) if state.backfill_done => return,
            Ok(_) => {}
            Err(e) => {
                log::warn!("[sync] cannot read sync state of {email}: {e}");
                return;
            }
        }
        if !self.guards.lock().backfilling.insert(account_id) {
            return;
        }
        let me = self.clone();
        let spawned = self.spawn(format!("gn-backfill-{account_id}"), move || {
            let outcome = me.pump_backfill(account_id);
            me.guards.lock().backfilling.remove(&account_id);
            match outcome {
                Ok(true) => me.emit(StoreScope::Sync, Some(account_id)),
                Ok(false) => {}
                Err(e) => log::warn!("[sync] backfill paused for {email}: {e}"),
            }
        });
        if !spawned {
            self.guards.lock().backfilling.remove(&account_id);
        }
    }

    /// Pages until the backfill is done (`Ok(true)`) or shutdown interrupts it (`Ok(false)`).
    fn pump_backfill(&self, account_id: i64) -> crate::Result<bool> {
        let client = (self.client_for)(account_id);
        loop {
            let progress = backfill_step(&self.store, account_id, client.as_ref(), &|| {
                self.emit(StoreScope::Threads, Some(account_id));
            })?;
            if progress == BackfillProgress::Done {
                return Ok(true);
            }
            if !self.sleep_unless_stopped(self.cfg.backfill_gap) {
                return Ok(false);
            }
        }
    }

    /// The single per-account concurrency guard shared by every trigger (periodic
    /// interval, tick_now, and any per-account trigger): only one pass may be in
    /// flight for an account at a time. A trigger that arrives while one is in flight
    /// is coalesced into a single pending rerun, which fires once immediately after
    /// the in-flight pass finishes.
    fn tick_account(self: &Arc<Self>, account_id: i64) {
        if self.is_stopped() {
            return;
        }
        let Some((_, email)) = self.connected_accounts().into_iter().find(|(id, _)| *id == account_id) else {
            return;
        };
        {
            let mut g = self.guards.lock();
            if g.running.contains(&account_id) {
                g.rerun.insert(account_id);
                return;
            }
            g.running.insert(account_id);
        }
        let guard = RunGuard { inner: self.clone(), account_id };
        let me = self.clone();
        // If the thread cannot be spawned the closure (and `guard` with it) is dropped,
        // which releases the slot.
        self.spawn(format!("gn-sync-{account_id}"), move || {
            let _guard = guard;
            me.run_account_delta_and_labels(account_id, &email, (me.client_for)(account_id).as_ref());
        });
    }

    /// Runs delta + label sync for a single account, swallowing (and logging)
    /// errors from each phase independently so a delta failure doesn't skip the
    /// label sync and vice versa.
    fn run_account_delta_and_labels(&self, account_id: i64, email: &str, client: &dyn GmailApi) {
        let threads_changed = || self.emit(StoreScope::Threads, Some(account_id));
        // Drain first: actions the user took while offline must reach Gmail before the
        // delta pull, or the pull would hand back the pre-action labels and the local
        // store would appear to undo them.
        if let Err(e) = process_action_queue(&self.store, account_id, client, &threads_changed, now_ms()) {
            log::warn!("[sync] action queue failed for {email}: {e}");
        }
        let on_new = |n: &NewInboxMessage| (self.hooks.on_new_mail)(account_id, std::slice::from_ref(n));
        if let Err(e) = run_delta(&self.store, account_id, client, &threads_changed, Some(&on_new)) {
            log::warn!("[sync] delta failed for {email}: {e}");
        }
        if let Err(e) = sync_labels(&self.store, account_id, client, &|| self.emit(StoreScope::Labels, Some(account_id))) {
            log::warn!("[sync] label sync failed for {email}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;


    use gn_core::types::ConnectionState;
    use gn_google::GoogleResult;
    use gn_google::gmail::api_types::{GmailHistoryResponse, GmailProfile};

    use super::*;
    use crate::testutil::{Gate, account, store, wait_until};

    /// A client whose `list_history` calls `on_history(account)`.
    struct HistoryClient {
        account: i64,
        on_history: Arc<dyn Fn(i64) -> GoogleResult<()> + Send + Sync>,
    }

    impl GmailApi for HistoryClient {
        fn get_profile(&self) -> GoogleResult<GmailProfile> {
            Ok(GmailProfile { email_address: "me@x.com".into(), history_id: Some("1".into()) })
        }
        fn list_history(&self, _start: &str, _page: Option<&str>) -> GoogleResult<GmailHistoryResponse> {
            (self.on_history)(self.account)?;
            Ok(GmailHistoryResponse { history: Some(vec![]), next_page_token: None, history_id: "2".into() })
        }
        fn list_inbox_threads(&self, _max: u32) -> GoogleResult<Vec<gn_google::gmail::api_types::GmailThreadStub>> {
            Ok(vec![])
        }
        fn list_thread_stubs(
            &self,
            _opts: &gn_google::gmail::client::ThreadListOptions,
        ) -> GoogleResult<gn_google::gmail::client::ThreadStubPage> {
            Ok(Default::default())
        }
        fn list_labels(&self) -> GoogleResult<Vec<gn_google::gmail::api_types::GmailApiLabel>> {
            Ok(vec![])
        }
    }

    fn loop_for(
        store: Arc<Store>,
        on_history: impl Fn(i64) -> GoogleResult<()> + Send + Sync + 'static,
        cfg: SyncLoopConfig,
    ) -> SyncLoop {
        let on_history: Arc<dyn Fn(i64) -> GoogleResult<()> + Send + Sync> = Arc::new(on_history);
        let client_for: ClientFor = Arc::new(move |account| {
            Arc::new(HistoryClient { account, on_history: on_history.clone() }) as Arc<dyn GmailApi>
        });
        SyncLoop::new(store, client_for, Arc::new(|_| {}), SyncHooks::none(), cfg)
    }

    const LONG: Duration = Duration::from_secs(1_000_000);
    fn long_cfg() -> SyncLoopConfig {
        SyncLoopConfig { delta_interval: LONG, backfill_gap: LONG }
    }

    #[test]
    fn syncs_only_connected_accounts_and_skips_disconnected_ones() {
        let s = Arc::new(store());
        let a = account(&s, "a@x.com");
        let b = account(&s, "b@x.com");
        s.set_connection_state(b, ConnectionState::ReconnectNeeded).unwrap();
        s.set_history_id(a, "1").unwrap();
        s.set_history_id(b, "1").unwrap();
        let hit = Arc::new(Mutex::new(Vec::<i64>::new()));
        let hit2 = hit.clone();
        let l = loop_for(
            s,
            move |id| {
                hit2.lock().push(id);
                Ok(())
            },
            long_cfg(),
        );
        l.start();
        wait_until(|| !hit.lock().is_empty());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(*hit.lock(), vec![a]);
        l.shutdown();
    }

    #[test]
    fn a_failing_account_does_not_block_the_others() {
        let s = Arc::new(store());
        let a = account(&s, "a@x.com");
        let b = account(&s, "b@x.com");
        s.set_history_id(a, "1").unwrap();
        s.set_history_id(b, "1").unwrap();
        let ok = Arc::new(Mutex::new(Vec::<i64>::new()));
        let ok2 = ok.clone();
        let l = loop_for(
            s,
            move |id| {
                if id == a {
                    return Err(gn_google::GoogleError::other("boom"));
                }
                ok2.lock().push(id);
                Ok(())
            },
            long_cfg(),
        );
        l.start();
        wait_until(|| !ok.lock().is_empty());
        assert_eq!(*ok.lock(), vec![b]);
        l.shutdown();
    }

    /// Gate + counters shared by the overlap tests.
    #[derive(Clone)]
    struct Probe {
        runs: Arc<AtomicUsize>,
        active: Arc<AtomicUsize>,
        max_concurrent: Arc<AtomicUsize>,
        gate: Gate,
    }

    impl Probe {
        fn new() -> Self {
            Self {
                runs: Arc::default(),
                active: Arc::default(),
                max_concurrent: Arc::default(),
                gate: Gate::default(),
            }
        }
        /// Counts the call, then blocks until the gate lets this call through.
        fn enter(&self) {
            self.runs.fetch_add(1, Ordering::SeqCst);
            let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_concurrent.fetch_max(now, Ordering::SeqCst);
            self.gate.pass();
            self.active.fetch_sub(1, Ordering::SeqCst);
        }
        fn runs(&self) -> usize {
            self.runs.load(Ordering::SeqCst)
        }
        fn max(&self) -> usize {
            self.max_concurrent.load(Ordering::SeqCst)
        }
    }

    fn gated_loop(s: Arc<Store>, probe: &Probe, cfg: SyncLoopConfig) -> SyncLoop {
        let p = probe.clone();
        loop_for(
            s,
            move |_| {
                p.enter();
                Ok(())
            },
            cfg,
        )
    }

    #[test]
    fn does_not_start_a_new_delta_pass_while_one_is_still_in_flight() {
        let s = Arc::new(store());
        let a = account(&s, "a@x.com");
        s.set_history_id(a, "1").unwrap();
        let probe = Probe::new();
        // The interval fires every 10 ms while the first pass hangs.
        let l = gated_loop(s, &probe, SyncLoopConfig { delta_interval: Duration::from_millis(10), backfill_gap: LONG });
        l.start();
        wait_until(|| probe.runs() == 1);
        std::thread::sleep(Duration::from_millis(100)); // many interval firings, all coalesced
        assert_eq!(probe.runs(), 1);
        assert_eq!(probe.max(), 1);

        // Let everything through: the coalesced rerun and later interval passes run, never overlapping.
        probe.gate.open();
        wait_until(|| probe.runs() >= 3);
        assert_eq!(probe.max(), 1);
        l.shutdown();
    }

    #[test]
    fn tick_now_runs_a_pass_on_demand_but_never_doubles_one_in_flight() {
        let s = Arc::new(store());
        let a = account(&s, "a@x.com");
        s.set_history_id(a, "1").unwrap();
        let probe = Probe::new();
        let l = gated_loop(s, &probe, long_cfg());
        l.start(); // the initial tick's (hanging) pass
        wait_until(|| probe.runs() == 1);

        l.tick_now(); // coalesced into one pending rerun
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(probe.runs(), 1);
        assert_eq!(probe.max(), 1);

        probe.gate.open();
        wait_until(|| probe.runs() == 2); // the coalesced rerun
        std::thread::sleep(Duration::from_millis(100));
        l.tick_now(); // idle again: a genuinely new, third pass
        wait_until(|| probe.runs() == 3);
        assert_eq!(probe.max(), 1);
        l.shutdown();
    }

    #[test]
    fn tick_account_coalesces_overlapping_triggers_into_one_rerun() {
        let s = Arc::new(store());
        let acc = account(&s, "a@x.com");
        s.set_history_id(acc, "1").unwrap();
        let probe = Probe::new();
        let l = gated_loop(s, &probe, long_cfg()); // never started: only tick_account drives passes

        l.tick_account(acc); // run #1
        wait_until(|| probe.runs() == 1);
        l.tick_account(acc); // in flight -> one rerun queued
        l.tick_account(acc); // still in flight -> same single rerun
        probe.gate.release_one(); // finish run #1
        wait_until(|| probe.runs() == 2);
        probe.gate.release_one(); // finish the single rerun
        std::thread::sleep(Duration::from_millis(150));

        assert_eq!(probe.max(), 1); // never two deltas for one account at once
        assert_eq!(probe.runs(), 2); // original + exactly one coalesced rerun
    }

    #[test]
    fn a_coalesced_rerun_rechecks_connection_state() {
        let s = Arc::new(store());
        let acc = account(&s, "a@x.com");
        s.set_history_id(acc, "1").unwrap();
        let probe = Probe::new();
        let l = gated_loop(s.clone(), &probe, long_cfg());

        l.tick_account(acc);
        wait_until(|| probe.runs() == 1);
        l.tick_account(acc); // queues exactly one rerun
        assert_eq!(probe.runs(), 1);

        // The account disconnects before the in-flight pass finishes.
        s.set_connection_state(acc, ConnectionState::ReconnectNeeded).unwrap();
        probe.gate.release_one();
        std::thread::sleep(Duration::from_millis(200));
        // The rerun re-validated connection state and skipped the account.
        assert_eq!(probe.runs(), 1);
    }

    #[test]
    fn shutdown_stops_the_ticker_promptly() {
        let s = Arc::new(store());
        let l = loop_for(s, |_| Ok(()), long_cfg());
        l.start();
        let t = Instant::now();
        l.shutdown();
        assert!(t.elapsed() < Duration::from_secs(5));
    }
}
