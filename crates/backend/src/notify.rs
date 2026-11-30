//! Native notifications for new inbox mail and snooze wake-ups. Filters out
//! self-sent mail, stale backlog (age gate), marketing/social categories (unless
//! opted in), and duplicate notifications for the same thread, then shows one
//! toast per surviving message through a [`Toaster`] (Windows toasts in
//! production) wiring click-to-open, and asks the UI to play the account's
//! chosen tone via `BackendEvent::NotificationSound`.

use std::collections::HashMap;
use std::sync::Arc;

use gn_core::address::email_of;
use gn_core::types::AccountRow;
use gn_core::sound::NotifySoundId;
use gn_sync::NewInboxMessage;
use parking_lot::Mutex;

/// Mail older than this (relative to now) never notifies. Guards against the
/// startup "backlog flood": after the app has been closed for a while, the first
/// history sync returns every message that arrived meanwhile — without this gate
/// they would all pop up at once. Genuinely new mail is at most one poll
/// interval (45 s) old by the time it reaches here.
pub const NOTIFICATION_MAX_AGE_MS: i64 = 5 * 60_000;

/// Gmail category labels treated as "marketing / social". Suppressed unless the
/// user opts back in via the `notify_marketing` setting.
const MARKETING_CATEGORIES: [&str; 2] = ["CATEGORY_PROMOTIONS", "CATEGORY_SOCIAL"];

/// How long a notified thread stays muted for repeat notifications.
const RECENT_TTL_MS: i64 = 60_000;

/// Toasts stay per-message (one per mail, for latency), but the sound must still
/// read as "one tone per batch": notifier calls for the same account within this
/// window (e.g. several messages in one sync tick) coalesce to a single tone.
const SOUND_COALESCE_MS: i64 = 2000;

/// Threads notified in the last minute (`"<account>:<thread>"` -> expiry, epoch ms).
#[derive(Default)]
pub struct RecentlyNotified(HashMap<String, i64>);

impl RecentlyNotified {
    fn contains(&mut self, key: &str, now: i64) -> bool {
        self.0.retain(|_, expires| *expires > now);
        self.0.contains_key(key)
    }

    fn add(&mut self, key: String, now: i64) {
        self.0.insert(key, now + RECENT_TTL_MS);
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SelectOptions {
    /// Epoch ms; defaults to the wall clock.
    pub now: Option<i64>,
    /// Defaults to `true` (everything notifies).
    pub notify_marketing: Option<bool>,
}

pub fn select_notifications(
    account: &AccountRow,
    news: &[NewInboxMessage],
    recent: &mut RecentlyNotified,
    opts: SelectOptions,
) -> Vec<NewInboxMessage> {
    if account.notifications_muted {
        return Vec::new();
    }
    let now = opts.now.unwrap_or_else(gn_store::now_ms);
    let notify_marketing = opts.notify_marketing.unwrap_or(true);
    let own = account.email.to_lowercase();
    let mut out = Vec::new();
    for n in news {
        if email_of(&n.from) == own {
            continue;
        }
        // Stale backlog (e.g. the app was closed for hours) — never notify.
        if now - n.date > NOTIFICATION_MAX_AGE_MS {
            continue;
        }
        // Marketing / social mail — skip unless the user opted in.
        if !notify_marketing && n.label_ids.iter().any(|l| MARKETING_CATEGORIES.contains(&l.as_str())) {
            continue;
        }
        let key = format!("{}:{}", account.id, n.thread_id);
        if recent.contains(&key, now) {
            continue;
        }
        recent.add(key, now);
        out.push(n.clone());
    }
    out
}

/// What a toast shows. Always silent: the account's own synthesized tone plays
/// in the UI instead (or nothing, for `none`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastContent {
    pub title: String,
    /// `subject\nsnippet`.
    pub body: String,
    pub silent: bool,
}

pub fn notification_options(account: &AccountRow, n: &NewInboxMessage) -> ToastContent {
    ToastContent {
        title: format!("{} — {}", n.from, account.email),
        body: format!("{}\n{}", n.subject, n.snippet),
        silent: true,
    }
}

/// What a toast calls when the user clicks it.
pub type ClickFn = Arc<dyn Fn() + Send + Sync>;

/// What the backend does when a toast was clicked: `(account id, thread id)`.
pub type ActivateFn = Arc<dyn Fn(i64, &str) + Send + Sync>;

/// The OS surface that shows a toast and reports a click.
pub trait Toaster: Send + Sync {
    fn show(&self, content: &ToastContent, on_click: ClickFn);
}

/// Shows nothing (platforms without toasts).
pub struct NullToaster;

impl Toaster for NullToaster {
    fn show(&self, content: &ToastContent, _on_click: ClickFn) {
        log::debug!("[notify] (no toast surface) {} / {}", content.title, content.body);
    }
}

/// The Windows toast surface. Needs the AppUserModelID registered
/// ([`crate::os::register_app_user_model_id`]) or Windows drops the toast.
#[cfg(windows)]
pub struct WinToaster;

#[cfg(windows)]
impl Toaster for WinToaster {
    fn show(&self, content: &ToastContent, on_click: ClickFn) {
        let (subject, snippet) = content.body.split_once('\n').unwrap_or((content.body.as_str(), ""));
        let mut toast = tauri_winrt_notification::Toast::new(crate::os::APP_USER_MODEL_ID)
            .title(&content.title)
            .text1(subject)
            .on_activated(move |_| {
                on_click();
                Ok(())
            });
        if !snippet.is_empty() {
            toast = toast.text2(snippet);
        }
        if content.silent {
            toast = toast.sound(None);
        }
        if let Err(e) = toast.show() {
            log::warn!("[notify] cannot show a toast: {e}");
        }
    }
}

/// The toast surface of this platform.
pub fn default_toaster() -> Arc<dyn Toaster> {
    #[cfg(windows)]
    {
        Arc::new(WinToaster)
    }
    #[cfg(not(windows))]
    {
        Arc::new(NullToaster)
    }
}

/// Everything the notifier consults, read fresh on every dispatch so a settings
/// flip takes effect immediately (also for toasts already on screen).
pub struct NotifierDeps {
    pub toaster: Arc<dyn Toaster>,
    /// DND / quiet hours gate.
    pub is_allowed: Box<dyn Fn() -> bool + Send + Sync>,
    pub notify_marketing: Box<dyn Fn() -> bool + Send + Sync>,
    /// Plays the account's chosen sound (the backend emits `NotificationSound`).
    pub emit_sound: Box<dyn Fn(&AccountRow) + Send + Sync>,
    /// A toast was clicked: `(account id, thread id)`. The backend reads
    /// `notif_click` at this moment and raises the window / opens the thread.
    pub on_activate: ActivateFn,
    /// Injected clock, epoch ms (tests).
    pub now: Box<dyn Fn() -> i64 + Send + Sync>,
}

pub struct Notifier {
    deps: NotifierDeps,
    state: Mutex<NotifierState>,
}

#[derive(Default)]
struct NotifierState {
    recent: RecentlyNotified,
    last_sound_at: HashMap<i64, i64>,
}

impl Notifier {
    pub fn new(deps: NotifierDeps) -> Self {
        Self { deps, state: Mutex::default() }
    }

    pub fn notify(&self, account: &AccountRow, news: &[NewInboxMessage]) {
        if !(self.deps.is_allowed)() {
            return;
        }
        let now = (self.deps.now)();
        let selected = {
            let mut st = self.state.lock();
            select_notifications(
                account,
                news,
                &mut st.recent,
                SelectOptions { now: Some(now), notify_marketing: Some((self.deps.notify_marketing)()) },
            )
        };
        for n in &selected {
            let (account_id, thread_id) = (account.id, n.thread_id.clone());
            let on_activate = self.deps.on_activate.clone();
            self.deps
                .toaster
                .show(&notification_options(account, n), Arc::new(move || on_activate(account_id, &thread_id)));
        }
        // One tone per batch that actually surfaced a notification; muted accounts
        // yield an empty `selected` above, so they never reach here. Additionally
        // coalesced per account within SOUND_COALESCE_MS so several notifier calls
        // in quick succession (per-message dispatch) still play a single tone.
        if !selected.is_empty() && account.notify_sound != NotifySoundId::None {
            let play = {
                let mut st = self.state.lock();
                match st.last_sound_at.get(&account.id) {
                    Some(last) if now - last < SOUND_COALESCE_MS => false,
                    _ => {
                        st.last_sound_at.insert(account.id, now);
                        true
                    }
                }
            };
            if play {
                (self.deps.emit_sound)(account);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI64, Ordering};

    use chrono::NaiveTime;
    use gn_core::notify_gate::{NotifyGateSettings, notifications_allowed};
    use gn_core::settings::QuietHours;
    use gn_core::types::ConnectionState;
    use gn_store::Store;

    use super::*;

    fn account() -> AccountRow {
        AccountRow {
            id: 1,
            email: "me@x.com".into(),
            connection_state: ConnectionState::Connected,
            notifications_muted: false,
            color: None,
            badge_enabled: true,
            notify_sound: NotifySoundId::Chime,
        }
    }

    fn mail(thread: &str, over: impl FnOnce(&mut NewInboxMessage)) -> NewInboxMessage {
        let mut m = NewInboxMessage {
            thread_id: thread.into(),
            message_id: "m1".into(),
            from: "Bob <bob@y.com>".into(),
            subject: "Hi".into(),
            snippet: "hello".into(),
            date: gn_store::now_ms(),
            label_ids: vec!["INBOX".into()],
        };
        over(&mut m);
        m
    }

    fn pick(account: &AccountRow, news: &[NewInboxMessage], recent: &mut RecentlyNotified, opts: SelectOptions) -> usize {
        select_notifications(account, news, recent, opts).len()
    }

    #[test]
    fn passes_fresh_mail_from_others() {
        let n = pick(&account(), &[mail("t1", |_| {})], &mut RecentlyNotified::default(), SelectOptions::default());
        assert_eq!(n, 1);
    }

    #[test]
    fn suppresses_stale_backlog_mail_older_than_the_max_age() {
        let now = 1_700_000_000_000;
        let opts = SelectOptions { now: Some(now), ..Default::default() };
        let stale = mail("t1", |m| m.date = now - NOTIFICATION_MAX_AGE_MS - 1);
        assert_eq!(pick(&account(), &[stale], &mut RecentlyNotified::default(), opts), 0);
        let fresh = mail("t1", |m| m.date = now - 1_000);
        assert_eq!(pick(&account(), &[fresh], &mut RecentlyNotified::default(), opts), 1);
    }

    #[test]
    fn suppresses_marketing_and_social_categories_unless_notify_marketing_is_on() {
        let now = 1_700_000_000_000;
        let off = SelectOptions { now: Some(now), notify_marketing: Some(false) };
        let on = SelectOptions { now: Some(now), notify_marketing: Some(true) };
        let labelled = |t: &str, l: &str| mail(t, |m| {
            m.label_ids = vec!["INBOX".into(), l.into()];
            m.date = now;
        });
        let promo = labelled("p", "CATEGORY_PROMOTIONS");
        let social = labelled("s", "CATEGORY_SOCIAL");
        let primary = mail("pr", |m| m.date = now);
        // Off: marketing/social dropped, primary kept.
        assert_eq!(pick(&account(), std::slice::from_ref(&promo), &mut RecentlyNotified::default(), off), 0);
        assert_eq!(pick(&account(), &[social], &mut RecentlyNotified::default(), off), 0);
        assert_eq!(pick(&account(), &[primary], &mut RecentlyNotified::default(), off), 1);
        // Opted in: everything notifies.
        assert_eq!(pick(&account(), &[promo], &mut RecentlyNotified::default(), on), 1);
    }

    #[test]
    fn drops_self_sent_muted_and_already_notified_threads() {
        let none = SelectOptions::default();
        let own = mail("t1", |m| m.from = "Me <me@x.com>".into());
        assert_eq!(pick(&account(), &[own], &mut RecentlyNotified::default(), none), 0);
        let muted = AccountRow { notifications_muted: true, ..account() };
        assert_eq!(pick(&muted, &[mail("t1", |_| {})], &mut RecentlyNotified::default(), none), 0);
        let mut seen = RecentlyNotified::default();
        assert_eq!(pick(&account(), &[mail("t1", |_| {})], &mut seen, none), 1);
        assert_eq!(pick(&account(), &[mail("t1", |m| m.message_id = "m2".into())], &mut seen, none), 0); // same thread
    }

    #[test]
    fn a_thread_may_notify_again_once_the_minute_has_passed() {
        let mut seen = RecentlyNotified::default();
        let at = |now| SelectOptions { now: Some(now), ..Default::default() };
        let m = |now: i64| mail("t1", |m| m.date = now);
        assert_eq!(pick(&account(), &[m(1_000)], &mut seen, at(1_000)), 1);
        assert_eq!(pick(&account(), &[m(60_000)], &mut seen, at(60_999)), 0);
        assert_eq!(pick(&account(), &[m(61_001)], &mut seen, at(61_001)), 1);
    }

    #[test]
    fn builds_a_silent_notification_so_the_own_sound_plays_instead_of_the_os_default() {
        let opts = notification_options(&account(), &mail("t1", |_| {}));
        assert!(opts.silent);
        assert_eq!(opts.title, "Bob <bob@y.com> — me@x.com");
        assert_eq!(opts.body, "Hi\nhello");
    }

    // --- the dispatch seam ---------------------------------------------------

    #[derive(Default)]
    struct FakeToaster {
        shown: Mutex<Vec<(ToastContent, ClickFn)>>,
    }

    impl Toaster for FakeToaster {
        fn show(&self, content: &ToastContent, on_click: ClickFn) {
            self.shown.lock().push((content.clone(), on_click));
        }
    }

    struct Harness {
        notifier: Notifier,
        toaster: Arc<FakeToaster>,
        sounds: Arc<Mutex<Vec<NotifySoundId>>>,
        clicks: Arc<Mutex<Vec<(i64, String)>>>,
        store: Arc<Store>,
        clock: Arc<AtomicI64>,
        /// The local time of day the gate sees.
        time_of_day: Arc<Mutex<NaiveTime>>,
    }

    fn at(hhmm: &str) -> NaiveTime {
        NaiveTime::parse_from_str(hhmm, "%H:%M").unwrap()
    }

    /// Wired like `Backend::open` wires it: the gate and marketing flag are read
    /// live from the settings store, never cached.
    fn harness(time: &str) -> Harness {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let toaster = Arc::new(FakeToaster::default());
        let sounds: Arc<Mutex<Vec<NotifySoundId>>> = Arc::default();
        let clicks: Arc<Mutex<Vec<(i64, String)>>> = Arc::default();
        let clock = Arc::new(AtomicI64::new(gn_store::now_ms()));
        let time_of_day = Arc::new(Mutex::new(at(time)));
        let notifier = Notifier::new(NotifierDeps {
            toaster: toaster.clone(),
            is_allowed: {
                let (store, t) = (store.clone(), time_of_day.clone());
                Box::new(move || notifications_allowed(&NotifyGateSettings::from(&store.get_settings().unwrap()), &*t.lock()))
            },
            notify_marketing: {
                let store = store.clone();
                Box::new(move || store.get_settings().unwrap().notify_marketing)
            },
            emit_sound: {
                let sounds = sounds.clone();
                Box::new(move |a| sounds.lock().push(a.notify_sound))
            },
            on_activate: {
                let clicks = clicks.clone();
                Arc::new(move |acc, thread| clicks.lock().push((acc, thread.to_owned())))
            },
            now: {
                let clock = clock.clone();
                Box::new(move || clock.load(Ordering::SeqCst))
            },
        });
        Harness { notifier, toaster, sounds, clicks, store, clock, time_of_day }
    }

    fn fresh(h: &Harness, thread: &str) -> NewInboxMessage {
        mail(thread, |m| m.date = h.clock.load(Ordering::SeqCst))
    }

    fn shown(h: &Harness) -> usize {
        h.toaster.shown.lock().len()
    }

    fn set_settings(h: &Harness, f: impl FnOnce(&mut gn_core::settings::Settings)) {
        let mut s = h.store.get_settings().unwrap();
        f(&mut s);
        h.store.set_settings(&s).unwrap();
    }

    #[test]
    fn dnd_suppresses_notifications() {
        let h = harness("12:00"); // broad daylight — quiet hours would allow
        set_settings(&h, |s| s.dnd = true);
        h.notifier.notify(&account(), &[fresh(&h, "dnd-1")]);
        assert_eq!(shown(&h), 0);
    }

    #[test]
    fn quiet_hours_suppress_notifications_inside_the_window() {
        let h = harness("23:00"); // inside 22:00-08:00
        set_settings(&h, |s| s.quiet_hours = QuietHours { enabled: true, start: "22:00".into(), end: "08:00".into() });
        h.notifier.notify(&account(), &[fresh(&h, "quiet-1")]);
        assert_eq!(shown(&h), 0);
    }

    #[test]
    fn a_notification_is_emitted_when_allowed() {
        let h = harness("12:00");
        h.notifier.notify(&account(), &[fresh(&h, "allowed-1")]);
        assert_eq!(shown(&h), 1);
    }

    #[test]
    fn the_gate_reads_settings_live_from_the_store_not_a_cached_copy() {
        let h = harness("23:00"); // inside the default quiet-hours window
        // Default settings (dnd off, quiet hours disabled) -> allowed even at 23:00.
        h.notifier.notify(&account(), &[fresh(&h, "live-1")]);
        assert_eq!(shown(&h), 1);

        // Flip quiet hours on via the store, reusing the SAME notifier: the very next
        // dispatch must see the change immediately.
        set_settings(&h, |s| s.quiet_hours = QuietHours { enabled: true, start: "22:00".into(), end: "08:00".into() });
        h.notifier.notify(&account(), &[fresh(&h, "live-2")]);
        assert_eq!(shown(&h), 1);

        // Move the clock outside the window -> allowed again.
        *h.time_of_day.lock() = at("09:00");
        h.notifier.notify(&account(), &[fresh(&h, "live-3")]);
        assert_eq!(shown(&h), 2);

        // DND wins regardless of time.
        set_settings(&h, |s| s.dnd = true);
        h.notifier.notify(&account(), &[fresh(&h, "live-4")]);
        assert_eq!(shown(&h), 2);
    }

    #[test]
    fn marketing_mail_is_suppressed_until_the_setting_opts_in_read_live() {
        let h = harness("12:00");
        let promo = |h: &Harness, t: &str| mail(t, |m| {
            m.label_ids = vec!["INBOX".into(), "CATEGORY_PROMOTIONS".into()];
            m.date = h.clock.load(Ordering::SeqCst);
        });
        // Default: notify_marketing is off, so a promotional message is silenced.
        h.notifier.notify(&account(), &[promo(&h, "promo-1")]);
        assert_eq!(shown(&h), 0);
        // Flip the setting on via the store — the same notifier must see it.
        set_settings(&h, |s| s.notify_marketing = true);
        h.notifier.notify(&account(), &[promo(&h, "promo-2")]);
        assert_eq!(shown(&h), 1);
    }

    #[test]
    fn plays_the_account_sound_when_a_notification_fires() {
        let h = harness("12:00");
        h.notifier.notify(&account(), &[fresh(&h, "snd-1")]);
        assert_eq!(*h.sounds.lock(), [NotifySoundId::Chime]);
    }

    #[test]
    fn no_sound_for_a_muted_account_or_one_that_chose_none() {
        let h = harness("12:00");
        h.notifier.notify(&AccountRow { notifications_muted: true, ..account() }, &[fresh(&h, "snd-2")]);
        h.notifier.notify(&AccountRow { notify_sound: NotifySoundId::None, ..account() }, &[fresh(&h, "snd-3")]);
        assert!(h.sounds.lock().is_empty());
        assert_eq!(shown(&h), 1); // the 'none' account still toasts, silently
    }

    #[test]
    fn coalesces_the_sound_per_account_within_the_window_but_every_message_still_toasts() {
        let h = harness("12:00");
        // Two notifier calls for the same account, close together in injected time.
        h.notifier.notify(&account(), &[fresh(&h, "coal-1")]);
        h.clock.fetch_add(500, Ordering::SeqCst);
        h.notifier.notify(&account(), &[fresh(&h, "coal-2")]);
        assert_eq!(shown(&h), 2); // every message still toasts
        assert_eq!(h.sounds.lock().len(), 1); // sound coalesced to one

        // Advance the clock past the coalescing window: the sound plays again.
        h.clock.fetch_add(2001, Ordering::SeqCst);
        h.notifier.notify(&account(), &[fresh(&h, "coal-3")]);
        assert_eq!(shown(&h), 3);
        assert_eq!(h.sounds.lock().len(), 2);
    }

    #[test]
    fn clicking_a_toast_reports_its_account_and_thread() {
        let h = harness("12:00");
        h.notifier.notify(&account(), &[fresh(&h, "click-1")]);
        let click = h.toaster.shown.lock()[0].1.clone();
        click();
        assert_eq!(*h.clicks.lock(), [(1, "click-1".to_owned())]);
    }
}
