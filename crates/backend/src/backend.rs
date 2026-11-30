//! [`Backend`]: the `MailBackend` implementation. Every method is a port of the
//! matching `ipc.ts` handler (same server-first ordering, same broadcasts), plus
//! the wiring `index.ts` did at startup: the sync loop, the outbox sender and
//! the transfer worker.
//!
//! Threads spawned by [`Backend::start`]: the sync ticker (+ its short-lived
//! per-account workers, see `gn_sync::sync_loop`), `gn-sender` (outbox) and
//! `gn-transfers`. [`Backend::shutdown`] stops them.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use crossbeam_channel::{Receiver, Sender, unbounded};
use gn_core::notify_gate::{NotifyGateSettings, notifications_allowed};
use gn_core::scope::{SettingsOutcome, SettingsScopeState};
use gn_core::search::parse_query;
use gn_core::send_as::{SendAsAlias, is_sendable_from};
use gn_core::settings::{InboxType, NotifClick, Settings};
use gn_core::sound::NotifySoundId;
use gn_core::types::*;
use gn_core::{BackendEvent, MailBackend};
use gn_google::auth::{OAuthClient, TokenCipher, TokenRefresher, default_cipher, load_oauth_config, perform_reconnect};
use gn_google::avatar::fetch_avatar;
use gn_google::calendar::FreeBusyClient;
use gn_google::drive::DriveClient;
use gn_google::gmail::api_types::{GmailLabelBody, GmailLabelColor, GmailLabelPatch};
use gn_google::gmail::{SettingsCache, SettingsService};
use gn_google::people::DirectoryClient;
use gn_google::scope_outcome;
use gn_store::contacts::{DEFAULT_SUGGESTION_LIMIT, rank_suggestions};
use gn_store::transfers::EnqueueTransfer;
use gn_store::{PendingKind, Store, now_ms};
use gn_sync::actions::{move_remove_labels, untrash_thread_action};
use gn_sync::bulk::bulk_modify;
use gn_sync::drafts::{discard_draft, refresh_drafts, save_draft};
use gn_sync::inbox::{open_thread, refresh_inbox, refresh_label_view};
use gn_sync::label_copy::{enumerate_label_message_ids, label_color_pair, preview_label_copy, resolve_target_label_id};
use gn_sync::labels::sync_labels;
use gn_sync::offline_actions::{Mutation, run_or_queue};
use gn_sync::search_remote::{DEFAULT_MAX, remote_search_paged};
use gn_sync::sender::process_outbox;
use gn_sync::snooze::{snooze_thread_action, unsnooze_thread_action};
use gn_sync::transfer::process_transfers;
use gn_sync::{ClientFor, GmailApi, NewInboxMessage, SyncHooks, SyncLoop, SyncLoopConfig};
use parking_lot::Mutex;

use crate::caches::{Caches, ContactEntry};
use crate::clients::{AuthDriver, Broadcast, Clients, GoogleAuth, MissingOAuth};
use crate::events::EventBus;
use crate::loops::{PERIOD, SenderMsg, TransferMsg, run_sender_loop, run_transfer_loop};
use crate::notify::{Notifier, NotifierDeps, Toaster, default_toaster};
use crate::options::{BackendOptions, DB_FILE, find_oauth_dir};
use crate::os::{OsIntegration, SystemOs};
use crate::remote_image::fetch_remote_image;
use crate::shell_mailto::seed_from_argv;

/// Extra time past the undo-send window before the sender looks at a new message,
/// so the item is certainly due.
const SEND_GRACE: Duration = Duration::from_millis(500);

/// Writes the settings service's confirmed values into the offline caches.
struct StoreSettingsCache(Arc<Store>);

impl SettingsCache for StoreSettingsCache {
    fn store_send_as(&self, account_id: i64, aliases: &[SendAsAlias]) {
        if let Err(e) = self.0.set_send_as_cache(account_id, aliases) {
            log::warn!("[settings] cannot cache send-as aliases of account {account_id}: {e}");
        }
    }

    fn store_signature(&self, account_id: i64, html: &str) {
        if let Err(e) = self.0.set_signature_cache(account_id, html) {
            log::warn!("[settings] cannot cache the signature of account {account_id}: {e}");
        }
    }
}

struct Shared {
    store: Arc<Store>,
    bus: Arc<EventBus>,
    caches: Arc<Caches>,
    clients: Arc<Clients>,
    auth: Arc<dyn AuthDriver>,
    cipher: Arc<dyn TokenCipher>,
    os: Arc<dyn OsIntegration>,
    sync: SyncLoop,
    settings: SettingsService,
    directory: DirectoryClient,
    broadcast: Broadcast,
    sender_tx: Sender<SenderMsg>,
    transfer_tx: Sender<TransferMsg>,
    /// Taken by `start()`.
    receivers: Mutex<Option<(Receiver<SenderMsg>, Receiver<TransferMsg>)>>,
    started: AtomicBool,
    #[cfg(test)]
    notifier: Arc<Notifier>,
    data_dir: PathBuf,
    oauth_error: Option<String>,
}

/// The backend the UI talks to. Cheap to share (`Arc<Backend>`); clones of the
/// inner state are held by the worker threads.
pub struct Backend {
    shared: Arc<Shared>,
}

impl Backend {
    /// Opens (creating and migrating) the database in `opts.data_dir`, loads the
    /// OAuth client file (a missing file is not fatal: adding an account then fails
    /// with a descriptive error), recovers interrupted sends/transfers and wires
    /// everything up. Nothing runs in the background until [`Backend::start`].
    pub fn open(opts: BackendOptions) -> Result<Arc<Self>> {
        let BackendOptions { data_dir, oauth_dirs, overrides } = opts;
        std::fs::create_dir_all(&data_dir).with_context(|| format!("cannot create {}", data_dir.display()))?;
        let store = Arc::new(Store::open(data_dir.join(DB_FILE)).with_context(|| format!("cannot open {DB_FILE}"))?);
        store.recover_interrupted()?;
        store.recover_interrupted_transfers()?;

        let oauth: Result<Arc<OAuthClient>, String> = match find_oauth_dir(&oauth_dirs) {
            Some(dir) => load_oauth_config(dir).map(|cfg| Arc::new(OAuthClient::new(cfg))).map_err(|e| e.to_string()),
            None => Err(format!(
                "Cannot find oauth.client.json (looked in {}) — create it with {{\"clientId\": \"...\", \"clientSecret\": \"...\"}}",
                oauth_dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", ")
            )),
        };
        let oauth_error = oauth.as_ref().err().cloned();
        if let Some(e) = &oauth_error {
            log::warn!("[auth] {e}");
        }
        let refresher: Arc<dyn TokenRefresher> = match (&overrides.refresher, &oauth) {
            (Some(r), _) => r.clone(),
            (None, Ok(client)) => client.clone(),
            (None, Err(e)) => Arc::new(MissingOAuth(e.clone())),
        };
        let auth: Arc<dyn AuthDriver> = overrides.auth.unwrap_or_else(|| Arc::new(GoogleAuth::new(oauth)));
        let cipher = overrides.cipher.unwrap_or_else(default_cipher);
        let os: Arc<dyn OsIntegration> = overrides.os.unwrap_or_else(|| Arc::new(SystemOs));
        let toaster: Arc<dyn Toaster> = overrides.toaster.unwrap_or_else(|| {
            if let Err(e) = crate::os::register_app_user_model_id() {
                log::warn!("[notify] cannot register the toast identity: {e}");
            }
            default_toaster()
        });

        let bus = Arc::new(EventBus::default());
        let caches = Arc::new(Caches::default());
        // Every store-changed event passes through here: a `threads` change also marks
        // the account's recipient-autocomplete aggregate stale (rate limited).
        let broadcast: Broadcast = {
            let (bus, caches) = (bus.clone(), caches.clone());
            Arc::new(move |ev| {
                if ev.scope == StoreScope::Threads
                    && let Some(account_id) = ev.account_id
                {
                    caches.invalidate_contacts(account_id, now_ms());
                }
                bus.emit(BackendEvent::StoreChanged(ev));
            })
        };

        let clients = Arc::new(Clients::new(
            store.clone(),
            refresher,
            cipher.clone(),
            broadcast.clone(),
            overrides.gmail_base_url,
        ));
        let notifier = Arc::new(build_notifier(&store, &bus, toaster));
        let sync = build_sync_loop(&store, &clients, &broadcast, &notifier, overrides.sync.unwrap_or_default());
        let settings = {
            let clients = clients.clone();
            SettingsService::new(move |id| Ok(clients.settings(id))).with_cache(Arc::new(StoreSettingsCache(store.clone())))
        };

        let (sender_tx, sender_rx) = unbounded();
        let (transfer_tx, transfer_rx) = unbounded();
        let shared = Shared {
            store,
            bus,
            caches,
            clients,
            auth,
            cipher,
            os,
            sync,
            settings,
            directory: DirectoryClient::new(),
            broadcast,
            sender_tx,
            transfer_tx,
            receivers: Mutex::new(Some((sender_rx, transfer_rx))),
            started: AtomicBool::new(false),
            #[cfg(test)]
            notifier,
            data_dir,
            oauth_error,
        };
        Ok(Arc::new(Self { shared: Arc::new(shared) }))
    }

    /// Starts the background work: reconciles the autostart registration with the
    /// OS, then spawns the sync loop (immediate pass, then periodic), the outbox
    /// sender and the transfer worker. Idempotent.
    pub fn start(&self) {
        let s = &self.shared;
        if s.started.swap(true, Ordering::SeqCst) {
            return;
        }
        // Reconcile with the OS on every startup (the exe may have moved).
        match s.store.get_settings() {
            Ok(settings) => {
                if let Err(e) = s.os.apply_auto_start(settings.auto_start) {
                    log::warn!("[os] cannot apply the autostart setting: {e}");
                }
            }
            Err(e) => log::warn!("[os] cannot read settings for the autostart reconcile: {e}"),
        }
        s.sync.start();

        let Some((sender_rx, transfer_rx)) = s.receivers.lock().take() else { return };
        let me = s.clone();
        spawn("gn-sender", move || {
            run_sender_loop(&sender_rx, PERIOD, |account| me.process_outboxes(account));
        });
        let me = s.clone();
        spawn("gn-transfers", move || {
            run_transfer_loop(&transfer_rx, PERIOD, || me.drain_transfers());
        });
    }

    /// Stops the loops. The sync ticker is joined; the sender and transfer
    /// workers are told to stop and finish the request they are in.
    pub fn shutdown(&self) {
        let s = &self.shared;
        s.sync.shutdown();
        let _ = s.sender_tx.send(SenderMsg::Shutdown);
        let _ = s.transfer_tx.send(TransferMsg::Shutdown);
    }

    /// The folder holding the database and the single-instance port file.
    pub fn data_dir(&self) -> &Path {
        &self.shared.data_dir
    }

    /// Why `oauth.client.json` could not be loaded, if it could not (the UI can
    /// show this on the add-account screen).
    pub fn oauth_config_error(&self) -> Option<&str> {
        self.shared.oauth_error.as_deref()
    }

    /// The compose seed carried by this process's own argv (first launch via a
    /// `mailto:` link), for `main.rs` to open a composer with. Deliberately not an
    /// event: the UI has not subscribed yet at that point.
    pub fn initial_mailto_seed<S: AsRef<str>>(argv: &[S]) -> Option<ComposeSeed> {
        seed_from_argv(argv)
    }

    /// Feeds the argv of a later launch (from the single-instance guard) in:
    /// raises the window and, when a `mailto:` link is among the args, opens a
    /// composer for it. Returns whether a composer seed was delivered.
    pub fn on_second_instance<S: AsRef<str>>(&self, argv: &[S]) -> bool {
        self.shared.bus.emit(BackendEvent::FocusWindow);
        match seed_from_argv(argv) {
            Some(seed) => {
                self.shared.bus.emit(BackendEvent::MailtoSeed(Box::new(seed)));
                true
            }
            None => false,
        }
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.to_owned()).spawn(f) {
        log::error!("[backend] cannot start the {name} thread: {e}");
    }
}

fn build_notifier(store: &Arc<Store>, bus: &Arc<EventBus>, toaster: Arc<dyn Toaster>) -> Notifier {
    // Settings are read fresh from the store at each dispatch (not a cached copy)
    // so a DND flip or quiet-hours edit takes effect immediately.
    Notifier::new(NotifierDeps {
        toaster,
        is_allowed: {
            let store = store.clone();
            Box::new(move || {
                let gate = store.get_settings().map(|s| NotifyGateSettings::from(&s)).unwrap_or_default();
                notifications_allowed(&gate, &chrono::Local::now())
            })
        },
        notify_marketing: {
            let store = store.clone();
            Box::new(move || store.get_settings().map(|s| s.notify_marketing).unwrap_or(true))
        },
        emit_sound: {
            let bus = bus.clone();
            Box::new(move |account| bus.emit(BackendEvent::NotificationSound(account.notify_sound)))
        },
        // Read per click (not captured at construction) so a setting change takes
        // effect for notifications already on screen. 'focus' just raises the window;
        // 'open' (default) also switches account and opens the thread.
        on_activate: {
            let (store, bus) = (store.clone(), bus.clone());
            Arc::new(move |account_id, thread_id| {
                let click = store.get_settings().map(|s| s.notif_click).unwrap_or_default();
                bus.emit(BackendEvent::FocusWindow);
                if click == NotifClick::Open {
                    bus.emit(BackendEvent::OpenThread { account_id, thread_id: thread_id.to_owned() });
                }
            })
        },
        now: Box::new(now_ms),
    })
}

fn build_sync_loop(
    store: &Arc<Store>,
    clients: &Arc<Clients>,
    broadcast: &Broadcast,
    notifier: &Arc<Notifier>,
    cfg: SyncLoopConfig,
) -> SyncLoop {
    let client_for: ClientFor = {
        let clients = clients.clone();
        Arc::new(move |id| clients.gmail(id) as Arc<dyn GmailApi>)
    };
    let account_of = {
        let store = store.clone();
        move |id: i64| store.list_accounts().ok().and_then(|all| all.into_iter().find(|a| a.id == id))
    };
    let hooks = SyncHooks {
        on_new_mail: {
            let (account_of, notifier) = (account_of.clone(), notifier.clone());
            Box::new(move |account_id, news| {
                if let Some(account) = account_of(account_id) {
                    notifier.notify(&account, news);
                }
            })
        },
        // A woken snooze notifies like new mail, with a synthetic sender.
        on_snooze_wake: {
            let notifier = notifier.clone();
            Box::new(move |account_id, thread_id, subject| {
                if let Some(account) = account_of(account_id) {
                    let wake = NewInboxMessage {
                        thread_id: thread_id.to_owned(),
                        message_id: String::new(),
                        from: "⏰ Snoozed".to_owned(),
                        subject: subject.to_owned(),
                        snippet: "is back in your inbox".to_owned(),
                        date: now_ms(),
                        label_ids: Vec::new(),
                    };
                    notifier.notify(&account, &[wake]);
                }
            })
        },
    };
    SyncLoop::new(store.clone(), client_for, broadcast.clone(), hooks, cfg)
}

impl Shared {
    fn emit(&self, scope: StoreScope, account_id: Option<i64>) {
        (self.broadcast)(StoreChangedEvent { scope, account_id });
    }

    fn gmail(&self, account_id: i64) -> Arc<gn_google::gmail::GmailClient> {
        self.clients.gmail(account_id)
    }

    fn accounts_changed(&self) {
        self.emit(StoreScope::Accounts, None);
    }

    fn evict_account(&self, account_id: i64) {
        self.clients.evict(account_id);
        self.caches.evict_account(account_id);
    }

    /// Thread mutations all route through `run_or_queue`: server-first, but a
    /// failure that is plainly transport (offline, 429, 5xx) applies the change
    /// locally and queues it for the sync loop to replay, instead of rolling the
    /// user's action back. The returned `queued` lets the UI say "waiting to sync".
    fn mutate(&self, account_id: i64, thread_id: &str, kind: PendingKind, add: &[&str], remove: &[&str]) -> Result<Queued> {
        let to_vec = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (add, remove) = (to_vec(add), to_vec(remove));
        run_or_queue(
            &self.store,
            account_id,
            &Mutation { thread_id, kind, add: &add, remove: &remove },
            self.gmail(account_id).as_ref(),
            &|| self.emit(StoreScope::Threads, Some(account_id)),
        )
    }

    fn relabel(&self, account_id: i64) -> Result<()> {
        sync_labels(&self.store, account_id, self.gmail(account_id).as_ref(), &|| {
            self.emit(StoreScope::Labels, Some(account_id));
        })
    }

    /// Drains the outbox of one account, or of every connected account (`None`).
    fn process_outboxes(&self, account: Option<i64>) {
        let ids: Vec<i64> = match account {
            Some(id) => vec![id],
            None => match self.store.list_accounts() {
                Ok(all) => all.into_iter().filter(|a| a.connection_state == ConnectionState::Connected).map(|a| a.id).collect(),
                Err(e) => {
                    log::warn!("[sender] cannot list accounts: {e}");
                    return;
                }
            },
        };
        for id in ids {
            let result = process_outbox(&self.store, id, self.gmail(id).as_ref(), &|| self.emit(StoreScope::Outbox, Some(id)), now_ms());
            if let Err(e) = result {
                log::warn!("[sender] account {id}: {e}");
            }
        }
    }

    /// One drain of the transfer queue (the worker's job). A finished copy raises
    /// `TransferDone` right away; the target inboxes are refreshed once per drain
    /// so the copied mail appears within seconds instead of waiting for the target
    /// account's next delta tick (one refresh per target, not one per message).
    fn drain_transfers(&self) {
        let finished: Mutex<Vec<i64>> = Mutex::default();
        let client_for = |id: i64| self.gmail(id) as Arc<dyn GmailApi>;
        let result = process_transfers(
            &self.store,
            &client_for,
            &|| self.emit(StoreScope::Transfers, None),
            now_ms(),
            Some(&|item: &TransferRow| {
                let target_email = self
                    .store
                    .get_account(item.target_account_id)
                    .ok()
                    .flatten()
                    .map(|a| a.email)
                    .unwrap_or_default();
                self.bus.emit(BackendEvent::TransferDone { subject: item.thread_subject.clone(), target_email });
                let mut targets = finished.lock();
                if !targets.contains(&item.target_account_id) {
                    targets.push(item.target_account_id);
                }
            }),
            // Moving mail may create labels on the target; refresh so they appear in
            // the sidebar and a later move reuses them instead of creating duplicates.
            Some(&|account_id| {
                if let Err(e) = self.relabel(account_id) {
                    log::warn!("[transfer] label refresh for account {account_id}: {e}");
                }
            }),
        );
        if let Err(e) = result {
            log::warn!("[transfer] {e}");
        }
        for target in finished.into_inner() {
            let refreshed = refresh_inbox(&self.store, target, self.gmail(target).as_ref(), &|| {
                self.emit(StoreScope::Threads, Some(target));
            });
            if let Err(e) = refreshed {
                log::warn!("[transfer] refresh target inbox {target}: {e}");
            }
        }
    }

    fn wake_transfers(&self) {
        let _ = self.transfer_tx.send(TransferMsg::Wake);
    }

    fn drive(&self, account_id: i64) -> DriveClient {
        DriveClient::new(self.clients.provider(account_id))
    }

    fn label_color(color_bg: Option<&str>, color_text: Option<&str>) -> Option<GmailLabelColor> {
        color_bg.filter(|bg| !bg.is_empty()).map(|bg| GmailLabelColor {
            background_color: bg.to_owned(),
            text_color: color_text.unwrap_or("#ffffff").to_owned(),
        })
    }
}

impl MailBackend for Backend {
    fn subscribe(&self) -> Receiver<BackendEvent> {
        self.shared.bus.subscribe()
    }

    // --- accounts -----------------------------------------------------------

    fn list_accounts(&self) -> Result<Vec<AccountRow>> {
        self.shared.store.list_accounts()
    }

    /// Also usable for one-click reconnect: re-running the flow upserts by email.
    fn add_account(&self) -> Result<AccountRow> {
        let s = &self.shared;
        let tokens = s.auth.run_flow(None)?;
        let email = s.auth.fetch_email(&tokens.access_token)?;
        let account = s.store.upsert_account(&email, &s.cipher.encrypt(&tokens.refresh_token)?)?;
        // Any cached token machinery for this account still holds the previously-minted
        // access token — narrower-scoped and valid for up to ~1h — so settings calls
        // would keep 403ing after a successful re-consent. Evict it so the next call
        // rebuilds a provider that mints a token from the freshly-stored refresh token.
        s.evict_account(account.id);
        s.accounts_changed();
        Ok(account)
    }

    /// Targeted reconnect for an account Google has disconnected. Unlike
    /// `add_account` this passes the account's own address as login hint and
    /// verifies the result, so signing in as somebody else cannot quietly add a
    /// second account while the broken one stays broken.
    fn reconnect_account(&self, account_id: i64) -> Result<ReconnectResult> {
        let s = &self.shared;
        let Some(account) = s.store.get_account(account_id)? else {
            return Ok(ReconnectResult::UnknownAccount);
        };
        let persist_error: RefCell<Option<String>> = RefCell::new(None);
        let result = perform_reconnect(
            &account.email,
            |hint| s.auth.run_flow(Some(hint)),
            |access_token| s.auth.fetch_email(access_token),
            // Persist under the stored address (not Google's spelling of it): the match was
            // case-insensitive, and upserting by a differently-cased email would add a second row.
            |_actual_email, refresh_token| {
                let saved = s.cipher.encrypt(refresh_token).and_then(|enc| s.store.upsert_account(&account.email, &enc));
                match saved {
                    // Same eviction as add_account: the cached provider still holds the
                    // pre-reconnect access token.
                    Ok(row) => s.evict_account(row.id),
                    Err(e) => *persist_error.borrow_mut() = Some(e.to_string()),
                }
            },
        );
        if let Some(message) = persist_error.into_inner() {
            return Ok(ReconnectResult::Failed { message });
        }
        if matches!(result, ReconnectResult::Ok { .. }) {
            s.accounts_changed();
        }
        Ok(result)
    }

    /// Local sign-out only. Drops the cached clients too, since they hold a token
    /// keyed by this id.
    fn remove_account(&self, account_id: i64) -> Result<()> {
        let s = &self.shared;
        s.evict_account(account_id);
        s.store.clear_send_as_cache(account_id)?;
        s.store.clear_actions_for_account(account_id)?;
        s.store.remove_account(account_id)?;
        s.accounts_changed();
        Ok(())
    }

    fn reorder_accounts(&self, ordered_ids: &[i64]) -> Result<()> {
        self.shared.store.reorder_accounts(ordered_ids)?;
        self.shared.accounts_changed();
        Ok(())
    }

    fn set_muted(&self, account_id: i64, muted: bool) -> Result<()> {
        self.shared.store.set_notifications_muted(account_id, muted)?;
        self.shared.accounts_changed();
        Ok(())
    }

    fn set_account_color(&self, account_id: i64, color: Option<String>) -> Result<()> {
        self.shared.store.set_color(account_id, color.as_deref())?;
        self.shared.accounts_changed();
        Ok(())
    }

    fn set_account_badge_enabled(&self, account_id: i64, enabled: bool) -> Result<()> {
        self.shared.store.set_badge_enabled(account_id, enabled)?;
        self.shared.accounts_changed();
        Ok(())
    }

    fn set_notify_sound(&self, account_id: i64, sound: NotifySoundId) -> Result<()> {
        self.shared.store.set_notify_sound(account_id, sound)?;
        self.shared.accounts_changed();
        Ok(())
    }

    // --- thread listing & reading -------------------------------------------

    fn refresh_inbox(&self, account_id: i64) -> Result<()> {
        let s = &self.shared;
        refresh_inbox(&s.store, account_id, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
        })
    }

    /// Offset pagination: the total is the store's label-predicate-unified thread
    /// count for the view — NOT the unread count, which stays reserved for the
    /// sidebar's unread badge.
    fn list_threads(&self, account_id: i64, offset: u32, limit: Option<u32>, sort: InboxType) -> Result<ThreadPage> {
        let store = &self.shared.store;
        Ok(ThreadPage {
            threads: store.list_threads(account_id, limit.unwrap_or(THREADS_PAGE_SIZE), offset, sort)?,
            total: store.count_threads_by_label(account_id, "INBOX")?,
        })
    }

    fn list_labels(&self, account_id: i64) -> Result<Vec<LabelRow>> {
        self.shared.store.list_label_rows(account_id)
    }

    fn list_threads_by_label(&self, account_id: i64, label_id: &str, offset: u32, limit: Option<u32>) -> Result<ThreadPage> {
        let store = &self.shared.store;
        Ok(ThreadPage {
            threads: store.list_threads_by_label(
                account_id,
                label_id,
                limit.unwrap_or(THREADS_PAGE_SIZE),
                offset,
                InboxType::Default,
            )?,
            total: store.count_threads_by_label(account_id, label_id)?,
        })
    }

    fn refresh_label(&self, account_id: i64, label_id: &str) -> Result<()> {
        let s = &self.shared;
        refresh_label_view(&s.store, account_id, label_id, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
        })
    }

    /// The account's own address resolves `from:me` / `to:me` (what the dropdown's
    /// "From me" chip inserts) against the local store, which matches addresses literally.
    fn search_local(&self, account_id: i64, query: &str, limit: Option<u32>) -> Result<Vec<ThreadRow>> {
        let store = &self.shared.store;
        let own = store.get_account(account_id)?.map(|a| a.email);
        let parsed = parse_query(query, now_ms(), own.as_deref());
        store.search_threads(account_id, &parsed, limit.unwrap_or(50))
    }

    /// Paged: Gmail's first page is 50 threads, and a search that stops there
    /// silently hides older mail. `capped` tells the UI more exists.
    fn search_remote(&self, account_id: i64, query: &str) -> Result<RemoteSearchResult> {
        let s = &self.shared;
        remote_search_paged(&s.store, account_id, query, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
        }, DEFAULT_MAX)
    }

    fn open_thread(&self, account_id: i64, thread_id: &str) -> Result<OpenedThread> {
        let s = &self.shared;
        open_thread(&s.store, account_id, thread_id, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
        })?;
        let thread = s
            .store
            .get_thread(account_id, thread_id)?
            .ok_or_else(|| anyhow!("thread {thread_id} is not available after fetching it"))?;
        Ok(OpenedThread { thread, messages: s.store.get_messages(account_id, thread_id)? })
    }

    fn get_attachment(&self, account_id: i64, message_id: &str, attachment_id: &str) -> Result<Vec<u8>> {
        Ok(self.shared.gmail(account_id).get_attachment_bytes(message_id, attachment_id)?)
    }

    fn is_image_allowed(&self, account_id: i64, sender_email: &str) -> Result<bool> {
        self.shared.store.is_image_allowed(account_id, sender_email)
    }

    fn allow_images(&self, account_id: i64, sender_email: &str) -> Result<()> {
        self.shared.store.allow_images(account_id, sender_email)
    }

    fn fetch_remote_image(&self, url: &str) -> Result<AvatarImage> {
        fetch_remote_image(url)
    }

    // --- thread mutations ---------------------------------------------------

    fn archive_thread(&self, account_id: i64, thread_id: &str) -> Result<Queued> {
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, &[], &["INBOX"])
    }

    fn trash_thread(&self, account_id: i64, thread_id: &str) -> Result<Queued> {
        self.shared.mutate(account_id, thread_id, PendingKind::Trash, &[], &[])
    }

    /// Undoing a trash needs a re-fetch rather than a label write, so it bypasses the queue.
    fn untrash_thread(&self, account_id: i64, thread_id: &str) -> Result<()> {
        let s = &self.shared;
        untrash_thread_action(&s.store, account_id, thread_id, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
        })
    }

    fn set_thread_read(&self, account_id: i64, thread_id: &str, read: bool) -> Result<Queued> {
        let (add, remove): (&[&str], &[&str]) = if read { (&[], &["UNREAD"]) } else { (&["UNREAD"], &[]) };
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, add, remove)
    }

    fn bulk_modify(&self, account_id: i64, thread_ids: &[String], action: BulkAction) -> Result<BulkModifyResult> {
        let s = &self.shared;
        Ok(bulk_modify(&s.store, account_id, thread_ids, action, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
        }))
    }

    fn set_thread_labels(&self, account_id: i64, thread_id: &str, add: &[String], remove: &[String]) -> Result<Queued> {
        let (add, remove): (Vec<&str>, Vec<&str>) =
            (add.iter().map(String::as_str).collect(), remove.iter().map(String::as_str).collect());
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, &add, &remove)
    }

    fn set_thread_starred(&self, account_id: i64, thread_id: &str, starred: bool) -> Result<Queued> {
        let (add, remove): (&[&str], &[&str]) = if starred { (&["STARRED"], &[]) } else { (&[], &["STARRED"]) };
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, add, remove)
    }

    /// Spam and mute also remove INBOX — Gmail's own semantic, not app policy.
    fn report_spam(&self, account_id: i64, thread_id: &str) -> Result<Queued> {
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, &["SPAM"], &["INBOX"])
    }

    fn mute_thread(&self, account_id: i64, thread_id: &str) -> Result<Queued> {
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, &["MUTE"], &["INBOX"])
    }

    fn set_thread_important(&self, account_id: i64, thread_id: &str, important: bool) -> Result<Queued> {
        let (add, remove): (&[&str], &[&str]) = if important { (&["IMPORTANT"], &[]) } else { (&[], &["IMPORTANT"]) };
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, add, remove)
    }

    /// A move to Trash is Gmail's trash endpoint, not a label write; everything
    /// else is an add/remove pair.
    fn move_thread(&self, account_id: i64, thread_id: &str, target: &str, remove_label: Option<&str>) -> Result<Queued> {
        if target == "TRASH" {
            return self.shared.mutate(account_id, thread_id, PendingKind::Trash, &[], &[]);
        }
        let remove = move_remove_labels(target, remove_label);
        let remove: Vec<&str> = remove.iter().map(String::as_str).collect();
        self.shared.mutate(account_id, thread_id, PendingKind::Modify, &[target], &remove)
    }

    fn snooze_thread(&self, account_id: i64, thread_id: &str, wake_at: i64) -> Result<()> {
        let s = &self.shared;
        snooze_thread_action(&s.store, account_id, thread_id, wake_at, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
            s.emit(StoreScope::Snoozes, Some(account_id));
        })
    }

    fn unsnooze_thread(&self, account_id: i64, thread_id: &str) -> Result<()> {
        let s = &self.shared;
        unsnooze_thread_action(&s.store, account_id, thread_id, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Threads, Some(account_id));
            s.emit(StoreScope::Snoozes, Some(account_id));
        })
    }

    fn list_snoozed(&self, account_id: i64) -> Result<Vec<SnoozedThread>> {
        self.shared.store.list_snoozed_threads(account_id)
    }

    // --- labels -------------------------------------------------------------

    fn create_label(&self, account_id: i64, name: &str, color_bg: Option<&str>, color_text: Option<&str>) -> Result<()> {
        let s = &self.shared;
        let body = GmailLabelBody { name: name.to_owned(), color: Shared::label_color(color_bg, color_text) };
        s.gmail(account_id).create_label(&body)?;
        s.relabel(account_id)
    }

    fn update_label(&self, account_id: i64, label_id: &str, name: &str, color_bg: Option<&str>, color_text: Option<&str>) -> Result<()> {
        let s = &self.shared;
        let patch = GmailLabelPatch {
            name: Some(name.to_owned()),
            color: Shared::label_color(color_bg, color_text),
            ..Default::default()
        };
        s.gmail(account_id).update_label(label_id, &patch)?;
        s.relabel(account_id)
    }

    fn update_label_visibility(
        &self,
        account_id: i64,
        label_id: &str,
        list: LabelListVisibility,
        message: MessageListVisibility,
    ) -> Result<()> {
        let s = &self.shared;
        let name = s.store.list_label_rows(account_id)?.into_iter().find(|l| l.id == label_id).map(|l| l.name);
        let patch = GmailLabelPatch {
            name,
            label_list_visibility: Some(list),
            message_list_visibility: Some(message),
            ..Default::default()
        };
        s.gmail(account_id).update_label(label_id, &patch)?;
        // Update the local row immediately, then broadcast so the sidebar re-renders
        // without waiting for a full label resync.
        s.store.set_label_visibility(account_id, label_id, list, message)?;
        s.emit(StoreScope::Labels, Some(account_id));
        Ok(())
    }

    fn delete_label(&self, account_id: i64, label_id: &str) -> Result<()> {
        let s = &self.shared;
        s.gmail(account_id).delete_label(label_id)?;
        s.relabel(account_id)?;
        // Forget any cross-account copy history recorded under this label so a future
        // re-drag of the same label copies afresh (no mail is deleted).
        s.store.forget_transfers_for_label(account_id, label_id)?;
        s.emit(StoreScope::Threads, Some(account_id)); // threads lose the label remotely; deltas will reconcile rows
        s.emit(StoreScope::Transfers, None); // any removed in-flight rows leave the strip
        Ok(())
    }

    // --- contacts -----------------------------------------------------------

    /// Recipient autocomplete: builds (and caches) the account's contact aggregate
    /// on first use, then re-ranks per keystroke against the cache.
    fn suggest_contacts(&self, account_id: i64, query: &str) -> Result<Vec<ContactSuggestion>> {
        let s = &self.shared;
        s.caches.with_contacts(
            account_id,
            || {
                let email = s.store.account_email_by_id(account_id)?;
                Ok(ContactEntry { contacts: s.store.aggregate_contacts(account_id, &email)?, email })
            },
            |entry| rank_suggestions(&entry.contacts, &entry.email, query, DEFAULT_SUGGESTION_LIMIT),
        )
    }

    /// Every failure degrades to `[]` so the composer keeps working on local
    /// history alone; sub-2-char queries never hit the network.
    fn search_directory(&self, account_id: i64, query: &str) -> Result<Vec<DirectoryPerson>> {
        let s = &self.shared;
        let q = query.trim().to_lowercase();
        if q.chars().count() < 2 {
            return Ok(Vec::new());
        }
        if let Some(hit) = s.caches.directory_get(account_id, &q, now_ms()) {
            return Ok(hit);
        }
        match s.clients.access_token(account_id).and_then(|token| s.directory.search_directory(&token, &q)) {
            Ok(people) => {
                s.caches.directory_put(account_id, &q, people.clone(), now_ms());
                Ok(people)
            }
            Err(e) => {
                if s.caches.first_directory_failure(account_id) {
                    log::warn!("[directory] account {account_id} search failed (logged once per session): {e}");
                }
                Ok(Vec::new())
            }
        }
    }

    /// Recipient-suggestion avatars: fetched with the account's bearer token and
    /// handed back as bytes, never a hotlinked Google URL or a token. The
    /// security-relevant work (host allowlist, timeout, failure -> `None`) lives in
    /// `fetch_avatar`; this adds the per-account LRU cache.
    fn avatar_get(&self, account_id: i64, url: &str) -> Result<Option<AvatarImage>> {
        let s = &self.shared;
        if let Some(cached) = s.caches.avatar_get(account_id, url) {
            return Ok(cached);
        }
        // A token mint failure degrades to the initials fallback too.
        let image = s.clients.access_token(account_id).ok().and_then(|token| fetch_avatar(&token, url));
        s.caches.avatar_put(account_id, url, image.clone());
        Ok(image)
    }

    // --- compose, outbox, drafts, templates ---------------------------------

    fn send(&self, account_id: i64, payload: ComposePayload) -> Result<()> {
        let s = &self.shared;
        // Refuse a From address this account may not send from. Gmail would reject the
        // send anyway, but only after the composer has closed and the message is queued
        // — so validate against the cached verified aliases up front and let the
        // composer surface it while the draft is still on screen.
        if let Some(account) = s.store.get_account(account_id)?
            && !is_sendable_from(&s.store.get_send_as_cache(account_id)?, &account.email, &payload.from)
        {
            bail!("Cannot send from {}: not a verified send-as address for {}", payload.from, account.email);
        }
        // Fresh read: the undo window reflects the current "Undo send window" setting.
        let undo_ms = s.store.undo_window_ms()?;
        s.store.enqueue(account_id, &payload, undo_ms, now_ms())?;
        s.emit(StoreScope::Outbox, Some(account_id));
        // Delay the send by the undo window; the 15 s sender tick is the safety net.
        let deadline = Instant::now() + Duration::from_millis(undo_ms.max(0) as u64) + SEND_GRACE;
        let _ = s.sender_tx.send(SenderMsg::At(deadline, account_id));
        Ok(())
    }

    fn list_outbox(&self, account_id: i64) -> Result<Vec<OutboxRow>> {
        self.shared.store.list_outbox(account_id)
    }

    fn retry_outbox(&self, account_id: i64, id: i64) -> Result<()> {
        let s = &self.shared;
        s.store.retry_outbox_item(id)?;
        s.emit(StoreScope::Outbox, Some(account_id));
        let _ = s.sender_tx.send(SenderMsg::Now(account_id));
        Ok(())
    }

    fn cancel_outbox(&self, account_id: i64, id: i64) -> Result<Option<ComposePayload>> {
        let payload = self.shared.store.cancel_pending(id)?;
        self.shared.emit(StoreScope::Outbox, Some(account_id));
        Ok(payload)
    }

    fn discard_outbox(&self, account_id: i64, id: i64) -> Result<()> {
        self.shared.store.discard_outbox_item(id)?;
        self.shared.emit(StoreScope::Outbox, Some(account_id));
        Ok(())
    }

    fn save_draft(&self, account_id: i64, draft_id: Option<&str>, payload: ComposePayload) -> Result<String> {
        let s = &self.shared;
        save_draft(&s.store, account_id, draft_id, &payload, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Drafts, Some(account_id));
        })
    }

    fn list_drafts(&self, account_id: i64) -> Result<Vec<DraftRow>> {
        self.shared.store.list_draft_rows(account_id)
    }

    fn refresh_drafts(&self, account_id: i64) -> Result<()> {
        let s = &self.shared;
        refresh_drafts(&s.store, account_id, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Drafts, Some(account_id));
        })
    }

    fn discard_draft(&self, account_id: i64, draft_id: &str) -> Result<()> {
        let s = &self.shared;
        discard_draft(&s.store, account_id, draft_id, s.gmail(account_id).as_ref(), &|| {
            s.emit(StoreScope::Drafts, Some(account_id));
        })
    }

    fn list_templates(&self) -> Result<Vec<ComposeTemplate>> {
        self.shared.store.list_templates()
    }

    fn create_template(&self, name: &str, html: &str) -> Result<ComposeTemplate> {
        self.shared.store.create_template(name, html)
    }

    fn rename_template(&self, id: i64, name: &str) -> Result<()> {
        self.shared.store.rename_template(id, name)
    }

    fn delete_template(&self, id: i64) -> Result<()> {
        self.shared.store.delete_template(id)
    }

    // --- counts & sync ------------------------------------------------------

    fn unread_counts(&self) -> Result<BTreeMap<i64, u32>> {
        let store = &self.shared.store;
        let mut counts = BTreeMap::new();
        for account in store.list_accounts()? {
            counts.insert(account.id, store.inbox_unread_count(account.id)?);
        }
        Ok(counts)
    }

    /// Per-account sidebar counts (inbox unread + total-thread counts elsewhere).
    fn view_counts(&self, account_id: i64) -> Result<ViewCounts> {
        self.shared.store.get_view_counts(account_id)
    }

    fn sync_status(&self, account_id: i64) -> Result<SyncStatus> {
        let store = &self.shared.store;
        Ok(SyncStatus {
            backfill_done: store.get_sync_state(account_id)?.backfill_done,
            // Thread actions applied locally that have not reached Gmail yet (offline).
            pending_actions: store.count_pending_actions(account_id)?,
        })
    }

    /// F9 / sync-now: fire-and-forget — the pass broadcasts store-changed events as
    /// results land, exactly like a scheduled one.
    fn sync_now(&self) -> Result<()> {
        self.shared.sync.tick_now();
        Ok(())
    }

    // --- cross-account transfers --------------------------------------------

    fn transfer_thread(&self, source_account_id: i64, thread_id: &str, target_account_id: i64) -> Result<()> {
        let s = &self.shared;
        let mut messages = s.store.get_messages(source_account_id, thread_id)?;
        if messages.is_empty() {
            open_thread(&s.store, source_account_id, thread_id, s.gmail(source_account_id).as_ref(), &|| {})?;
            messages = s.store.get_messages(source_account_id, thread_id)?;
        }
        let thread = s.store.get_thread(source_account_id, thread_id)?;
        let rows: Vec<EnqueueTransfer> = messages
            .iter()
            .map(|m| EnqueueTransfer {
                source_account_id,
                target_account_id,
                message_id: m.id.clone(),
                thread_subject: thread.as_ref().map_or_else(|| m.subject.clone(), |t| t.subject.clone()),
                target_label_id: "INBOX".to_owned(),
                unread: thread.as_ref().is_some_and(|t| t.unread),
                kind: TransferKind::Copy,
                target_message_id: None,
            })
            .collect();
        s.store.enqueue_transfers(&rows)?;
        s.emit(StoreScope::Transfers, None);
        s.wake_transfers();
        Ok(())
    }

    fn list_transfers(&self) -> Result<Vec<TransferRow>> {
        self.shared.store.list_active_transfers()
    }

    fn retry_transfer(&self, id: i64) -> Result<()> {
        self.shared.store.retry_transfer(id)?;
        self.shared.emit(StoreScope::Transfers, None);
        self.shared.wake_transfers();
        Ok(())
    }

    fn discard_transfer(&self, id: i64) -> Result<()> {
        self.shared.store.discard_transfer(id)?;
        self.shared.emit(StoreScope::Transfers, None);
        Ok(())
    }

    fn preview_label_copy(&self, source_account_id: i64, label_id: &str, target_account_id: i64) -> Result<LabelCopyPreview> {
        let s = &self.shared;
        preview_label_copy(&s.store, s.gmail(source_account_id).as_ref(), source_account_id, target_account_id, label_id)
    }

    fn start_label_copy(&self, source_account_id: i64, label_id: &str, label_name: &str, target_account_id: i64) -> Result<u32> {
        let s = &self.shared;
        let all = enumerate_label_message_ids(s.gmail(source_account_id).as_ref(), label_id)?;
        if all.is_empty() {
            return Ok(0);
        }
        // Resolve the target label by name (create if missing), carrying the source
        // label's color — Gmail only accepts its own palette; the store keeps the
        // backgroundColor. Refresh the target's labels so a freshly created one is
        // live for the partition below and shows in the sidebar.
        let source_color = s
            .store
            .list_label_rows(source_account_id)?
            .into_iter()
            .find(|l| l.id == label_id)
            .and_then(|l| l.color);
        let target_label_id = resolve_target_label_id(
            &s.store,
            s.gmail(target_account_id).as_ref(),
            target_account_id,
            label_name,
            label_color_pair(source_color.as_deref()),
        )?;
        s.relabel(target_account_id)?;
        // Split the label's mail: import what the target lacks; for mail it already has
        // under another label, just add this label to the existing copy (no duplicate);
        // leave mail already under this label alone.
        let plan = s.store.plan_label_targets(source_account_id, target_account_id, &all, &target_label_id)?;
        let total = plan.to_import.len() + plan.to_apply.len();
        if total == 0 {
            return Ok(0);
        }
        let row = |message_id: String, kind: TransferKind, target_message_id: Option<String>| EnqueueTransfer {
            source_account_id,
            target_account_id,
            message_id,
            thread_subject: label_name.to_owned(),
            target_label_id: target_label_id.clone(),
            unread: false,
            kind,
            target_message_id,
        };
        let mut rows: Vec<EnqueueTransfer> =
            plan.to_import.into_iter().map(|id| row(id, TransferKind::Copy, None)).collect();
        rows.extend(plan.to_apply.into_iter().map(|a| row(a.message_id, TransferKind::Label, a.target_message_id)));
        s.store.enqueue_transfers(&rows)?;
        s.emit(StoreScope::Transfers, None);
        s.wake_transfers();
        Ok(total as u32)
    }

    // --- app settings & OS integration --------------------------------------

    fn get_settings(&self) -> Result<Settings> {
        self.shared.store.get_settings()
    }

    fn set_settings(&self, settings: Settings) -> Result<Settings> {
        let s = &self.shared;
        let previous = s.store.get_settings()?;
        s.store.set_settings(&settings)?;
        if previous.auto_start != settings.auto_start {
            // A failing registry write must not lose the user's other settings.
            if let Err(e) = s.os.apply_auto_start(settings.auto_start) {
                log::warn!("[os] cannot apply the autostart setting: {e}");
            }
        }
        s.emit(StoreScope::Settings, None);
        s.store.get_settings()
    }

    fn is_default_mail_app(&self) -> Result<bool> {
        self.shared.os.is_default_mail_app()
    }

    fn set_default_mail_app(&self) -> Result<bool> {
        self.shared.os.set_default_mail_app()
    }

    // --- Gmail settings parity (server-first) -------------------------------

    fn gmail_settings_scope_state(&self, account_id: i64) -> Result<SettingsScopeState> {
        Ok(self.shared.settings.scope_state(account_id))
    }

    fn get_vacation(&self, account_id: i64) -> Result<SettingsOutcome<VacationSettings>> {
        Ok(self.shared.settings.get_vacation(account_id)?)
    }

    fn set_vacation(&self, account_id: i64, v: VacationSettings) -> Result<SettingsOutcome<VacationSettings>> {
        Ok(self.shared.settings.set_vacation(account_id, &v)?)
    }

    fn get_signature(&self, account_id: i64) -> Result<SettingsOutcome<String>> {
        Ok(self.shared.settings.get_signature(account_id)?)
    }

    /// Server-first, then the confirmed server value is cached (by the settings
    /// service's cache hook) — only when the write actually reached Gmail: a scope
    /// error or no-primary (`Unavailable`) leaves the legacy/local fallback untouched.
    fn set_signature(&self, account_id: i64, html: &str) -> Result<SettingsOutcome<String>> {
        Ok(self.shared.settings.set_signature(account_id, html)?)
    }

    fn get_signature_cache(&self, account_id: i64) -> Result<Option<String>> {
        self.shared.store.get_signature_cache(account_id)
    }

    /// Refreshes from Gmail and caches the result (by the settings service's cache
    /// hook), so the composer's From picker can open from cache — instant, and works
    /// offline. A scope error leaves the existing cache alone.
    fn list_send_as(&self, account_id: i64) -> Result<SettingsOutcome<Vec<SendAsAlias>>> {
        Ok(self.shared.settings.list_send_as(account_id)?)
    }

    fn get_send_as_cache(&self, account_id: i64) -> Result<Vec<SendAsAlias>> {
        self.shared.store.get_send_as_cache(account_id)
    }

    fn list_filters(&self, account_id: i64) -> Result<SettingsOutcome<Vec<FilterRow>>> {
        Ok(self.shared.settings.list_filters(account_id)?)
    }

    fn create_filter(&self, account_id: i64, spec: FilterSpec) -> Result<SettingsOutcome<FilterRow>> {
        Ok(self.shared.settings.create_filter(account_id, &spec)?)
    }

    fn delete_filter(&self, account_id: i64, id: &str) -> Result<SettingsOutcome<()>> {
        Ok(self.shared.settings.delete_filter(account_id, id)?)
    }

    fn get_imap(&self, account_id: i64) -> Result<SettingsOutcome<bool>> {
        Ok(self.shared.settings.get_imap(account_id)?)
    }

    fn set_imap(&self, account_id: i64, enabled: bool) -> Result<SettingsOutcome<bool>> {
        Ok(self.shared.settings.set_imap(account_id, enabled)?)
    }

    fn get_pop(&self, account_id: i64) -> Result<SettingsOutcome<bool>> {
        Ok(self.shared.settings.get_pop(account_id)?)
    }

    fn set_pop(&self, account_id: i64, enabled: bool) -> Result<SettingsOutcome<bool>> {
        Ok(self.shared.settings.set_pop(account_id, enabled)?)
    }

    fn get_language(&self, account_id: i64) -> Result<SettingsOutcome<String>> {
        Ok(self.shared.settings.get_language(account_id)?)
    }

    fn set_language(&self, account_id: i64, display_language: &str) -> Result<SettingsOutcome<String>> {
        Ok(self.shared.settings.set_language(account_id, display_language)?)
    }

    fn get_auto_forwarding(&self, account_id: i64) -> Result<SettingsOutcome<AutoForwardingStatus>> {
        Ok(self.shared.settings.get_auto_forwarding(account_id)?)
    }

    // --- Drive picker & calendar (read-only) --------------------------------
    // Accounts connected before the Drive / Calendar scopes were added keep tokens
    // without them until reconnect, so a 403-insufficient-scope failure returns the
    // typed `ScopeError` instead of failing; any other 403 is a genuine permission
    // denial and still fails (the picker renders it as a load failure).

    fn drive_list_recent(&self, account_id: i64) -> Result<SettingsOutcome<Vec<DriveFile>>> {
        Ok(scope_outcome(self.shared.drive(account_id).list_recent(None))?)
    }

    fn drive_search(&self, account_id: i64, query: &str) -> Result<SettingsOutcome<Vec<DriveFile>>> {
        Ok(scope_outcome(self.shared.drive(account_id).search(query, None))?)
    }

    fn drive_list_folder(&self, account_id: i64, parent_id: &str) -> Result<SettingsOutcome<Vec<DriveFile>>> {
        Ok(scope_outcome(self.shared.drive(account_id).list_folder(parent_id, None))?)
    }

    fn drive_list_shared_with_me(&self, account_id: i64) -> Result<SettingsOutcome<Vec<DriveFile>>> {
        Ok(scope_outcome(self.shared.drive(account_id).list_shared_with_me(None))?)
    }

    fn drive_list_shared_drive_folders(&self, account_id: i64) -> Result<SettingsOutcome<Vec<DriveFile>>> {
        Ok(scope_outcome(self.shared.drive(account_id).list_shared_drive_folders())?)
    }

    fn drive_list_in_drive(&self, account_id: i64, drive_id: &str, parent_id: Option<&str>) -> Result<SettingsOutcome<Vec<DriveFile>>> {
        Ok(scope_outcome(self.shared.drive(account_id).list_in_drive(drive_id, parent_id, None))?)
    }

    /// Compose "propose times": free/busy over the next seven workdays, read-only.
    fn calendar_open_slots(&self, account_id: i64) -> Result<SettingsOutcome<Vec<Interval>>> {
        let client = FreeBusyClient::new(self.shared.clients.provider(account_id));
        Ok(scope_outcome(client.propose_slots(now_ms()))?)
    }
}

#[cfg(test)]
mod tests;
