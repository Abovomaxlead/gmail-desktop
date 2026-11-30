//! The security surface of the embedded Google panes: which URLs a pane may navigate to, the federated
//! sign-in ("auth chain") state machine, the Meet meeting-room bounce to the browser, and which
//! permissions each Google origin may hold. Pure port of the predicates in `src/main/shell/panes.ts`
//! (`isAllowedPaneUrl`, `isMeetUrl`, `isMeetMeetingUrl`, `navDecision`, `shouldBounceMeetExternal`,
//! `permissionDecision`) plus the per-view clock wrapper (`attachNavGuard`'s `step`). Everything
//! wry-specific lives in `super::view`.

use std::time::{Duration, Instant};

use gn_core::Pane;
use url::Url;

/// URL substrings Google appends to accounts.google.com when it refuses an embedded/unsupported user
/// agent. Seeing one means the embedded login wall was hit and we offer "open in browser".
const LOGIN_WALL_MARKERS: [&str; 2] = ["deniedsigninrejected", "disallowed_useragent"];

/// How long an armed auth chain stays trusted. A federated sign-in never takes this long; a chain
/// still armed after it has almost certainly been abandoned (or is being abused to keep hopping to
/// arbitrary https hosts in-pane), so we stop trusting it and fall back to strict policy.
pub const AUTH_MAX: Duration = Duration::from_secs(10 * 60);

/// The page a pane loads. `None` for the mail pane (it is native, never a web view).
pub fn pane_url(pane: Pane) -> Option<&'static str> {
    match pane {
        Pane::Chat => Some("https://chat.google.com"),
        Pane::Meet => Some("https://meet.google.com"),
        Pane::Calendar => Some("https://calendar.google.com"),
        Pane::Mail => None,
    }
}

fn parse(url: &str) -> Option<Url> {
    Url::parse(url).ok()
}

/// Lower-cased host of `url` (empty when unparseable or host-less).
pub fn host_of(url: &str) -> String {
    parse(url).and_then(|u| u.host_str().map(str::to_lowercase)).unwrap_or_default()
}

fn is_google_host(host: &str) -> bool {
    host == "google.com" || host.ends_with(".google.com")
}

/// May a pane navigate to this URL in place? Only https on google.com or a `*.google.com` subdomain.
/// Parsing via the URL API neutralises `userinfo@` tricks (the credential host is not the host) and
/// the leading-dot check on the suffix defeats look-alikes like `evil-google.com`.
pub fn is_allowed_pane_url(url: &str) -> bool {
    parse(url).is_some_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| is_google_host(&h.to_lowercase())))
}

/// Is this the Google Meet host? Exactly `meet.google.com` over https (not a subdomain, not another app).
pub fn is_meet_url(url: &str) -> bool {
    parse(url).is_some_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h.eq_ignore_ascii_case("meet.google.com")))
}

/// Does this url point at an actual Meet MEETING room (as opposed to the Meet app/home)? A room is
/// `meet.google.com/<code>` where the code is Google's `xxx-yyyy-zzz` format; the Meet home (`/`) and
/// app routes (`/landing`, `/new`, ...) do not match. This is the "joining a call" signal that sends
/// only the call, not the whole Meet app, to the external browser.
pub fn is_meet_meeting_url(url: &str) -> bool {
    if !is_meet_url(url) {
        return false;
    }
    let Some(u) = parse(url) else { return false };
    let Some(code) = u.path().strip_prefix('/') else { return false };
    let groups: Vec<&str> = code.split('-').collect();
    let shape = [3usize, 4, 3];
    groups.len() == 3 && groups.iter().zip(shape).all(|(g, n)| g.len() == n && g.bytes().all(|b| b.is_ascii_lowercase()))
}

/// Does this accounts.google.com URL carry one of the "embedded sign-in blocked" markers?
pub fn is_login_wall(url: &str) -> bool {
    if host_of(url) != "accounts.google.com" {
        return false;
    }
    let lower = url.to_lowercase();
    LOGIN_WALL_MARKERS.iter().any(|m| lower.contains(m))
}

/// Whether a view is currently traversing a (possibly federated) sign-in chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavState {
    Auth,
    Strict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavAction {
    Allow,
    External,
    Deny,
}

/// Given the view's auth state and the URL it wants to navigate to, decides what to do and what the
/// view's next auth state becomes.
///
/// A Google Workspace sign-in can FEDERATE to an arbitrary corporate IdP (Entra, ADFS, Okta, ...). Once
/// accounts.google.com hands off to that IdP the chain traverses hosts we do not own and carries POST
/// continuations; bouncing those to the default browser replays a mid-auth URL as a bare GET, which the
/// IdP rejects. So while in the auth chain every https hop stays IN the pane.
///
/// ```text
/// strict + google (non-accounts)      -> allow / strict
/// strict + accounts.google.com        -> allow / auth      (arm the chain)
/// strict + other https / non-https    -> external / strict
/// auth   + any https                  -> allow / auth      (stay in the chain)
/// auth   + google (non-accounts)      -> allow / strict    (chain landed home)
/// auth   + non-https                  -> deny  / auth      (never leave https)
/// ```
///
/// `armed_exceeded` collapses a stale auth chain back to strict (see [`AUTH_MAX`]).
pub fn nav_decision(state: NavState, url: &str, armed_exceeded: bool) -> (NavAction, NavState) {
    let effective = if state == NavState::Auth && armed_exceeded { NavState::Strict } else { state };
    let Some(parsed) = parse(url) else {
        // Unparseable: outside the chain this matches the strict "not an allowed Google URL -> hand to
        // the browser" policy; inside the chain we refuse to hand off at all, so deny.
        return if effective == NavState::Auth { (NavAction::Deny, NavState::Auth) } else { (NavAction::External, NavState::Strict) };
    };
    let is_https = parsed.scheme() == "https";
    let is_accounts = parsed.host_str().is_some_and(|h| h.eq_ignore_ascii_case("accounts.google.com"));
    let allowed_google = is_allowed_pane_url(url);

    if effective == NavState::Auth {
        if !is_https {
            return (NavAction::Deny, NavState::Auth);
        }
        // Landing back on a non-accounts Google host means the federated round-trip is done: disarm.
        if allowed_google && !is_accounts {
            return (NavAction::Allow, NavState::Strict);
        }
        return (NavAction::Allow, NavState::Auth);
    }
    if allowed_google {
        return (NavAction::Allow, if is_accounts { NavState::Auth } else { NavState::Strict });
    }
    (NavAction::External, NavState::Strict)
}

/// Should a would-be in-pane navigation be bounced to the external browser instead of joining the call
/// in the app? Meet stays usable in-app for browsing, but JOINING a meeting room opens in the real
/// browser. Gated on strict state (never mid-auth), the action being `Allow`, and a meeting-room URL.
pub fn should_bounce_meet_external(prev: NavState, action: NavAction, url: &str) -> bool {
    prev == NavState::Strict && action == NavAction::Allow && is_meet_meeting_url(url)
}

/// What a page asks for, reduced to the classes the policy distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanePermission {
    /// Camera / microphone.
    Media,
    Notifications,
    Other,
}

/// Should the session grant `permission` to a request from `host`? media: Meet only; notifications:
/// Chat/Mail/Calendar only AND the notification gate (DND, quiet hours) is open; everything else denied.
pub fn permission_decision(permission: PanePermission, host: &str, notifications_open: bool) -> bool {
    let h = host.to_lowercase();
    match permission {
        PanePermission::Media => h == "meet.google.com",
        PanePermission::Notifications => matches!(h.as_str(), "chat.google.com" | "mail.google.com" | "calendar.google.com") && notifications_open,
        PanePermission::Other => false,
    }
}

/// May this URL be handed to the system handler? Only web and mail links ever leave the app: an
/// arbitrary scheme (`file:`, `ms-msdt:`, custom protocols) from page content is never launched.
pub fn is_openable_externally(url: &str) -> bool {
    parse(url).is_some_and(|u| matches!(u.scheme(), "https" | "http" | "mailto"))
}

/// The result of feeding one navigation to a [`NavGuard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavStep {
    pub action: NavAction,
    /// The state the hop was evaluated in (before it was applied).
    pub prev: NavState,
}

/// The per-view auth-chain state machine: [`nav_decision`] plus the arming clock.
#[derive(Debug)]
pub struct NavGuard {
    state: NavState,
    armed_at: Option<Instant>,
}

impl NavGuard {
    pub fn strict() -> Self {
        Self { state: NavState::Strict, armed_at: None }
    }

    pub fn state(&self) -> NavState {
        self.state
    }

    /// Advances the machine for one hop, applying the disarm cap: an auth chain armed longer than
    /// [`AUTH_MAX`] is evaluated under strict policy, and whenever we (re)enter auth mode the clock is
    /// reset so a fresh, legitimate sign-in gets its full window.
    pub fn step(&mut self, url: &str, now: Instant) -> NavStep {
        let exceeded = self.state == NavState::Auth && self.armed_at.is_some_and(|t| now.duration_since(t) > AUTH_MAX);
        let prev = self.state;
        let (action, next) = nav_decision(self.state, url, exceeded);
        if next == NavState::Auth && (self.state != NavState::Auth || exceeded) {
            self.armed_at = Some(now);
        }
        self.state = next;
        NavStep { action, prev }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_urls_are_https_google_only() {
        for ok in ["https://chat.google.com", "https://calendar.google.com/calendar/r", "https://google.com", "https://accounts.google.com/x?y=1", "HTTPS://Meet.Google.com/"] {
            assert!(is_allowed_pane_url(ok), "{ok}");
        }
        for bad in [
            "http://chat.google.com",
            "https://evil-google.com",
            "https://google.com.evil.example",
            "https://chat.google.com@evil.example/",
            "https://evil.example/https://chat.google.com",
            "https://notgoogle.com",
            "javascript:alert(1)",
            "file:///c:/x",
            "not a url",
            "",
        ] {
            assert!(!is_allowed_pane_url(bad), "{bad}");
        }
    }

    #[test]
    fn userinfo_host_is_the_real_host() {
        assert!(is_allowed_pane_url("https://evil.example@chat.google.com/"));
        assert!(!is_allowed_pane_url("https://chat.google.com:pw@evil.example/"));
    }

    #[test]
    fn meet_host_is_exact() {
        assert!(is_meet_url("https://meet.google.com/"));
        assert!(!is_meet_url("https://foo.meet.google.com/"));
        assert!(!is_meet_url("http://meet.google.com/"));
        assert!(!is_meet_url("https://chat.google.com/"));
    }

    #[test]
    fn meeting_rooms_need_the_code_shape() {
        assert!(is_meet_meeting_url("https://meet.google.com/abc-defg-hij"));
        assert!(is_meet_meeting_url("https://meet.google.com/abc-defg-hij?authuser=1"));
        for no in [
            "https://meet.google.com/",
            "https://meet.google.com/landing",
            "https://meet.google.com/new",
            "https://meet.google.com/abc-defg-hi",
            "https://meet.google.com/ABC-DEFG-HIJ",
            "https://meet.google.com/abc-defg-hij/extra",
            "https://chat.google.com/abc-defg-hij",
        ] {
            assert!(!is_meet_meeting_url(no), "{no}");
        }
    }

    #[test]
    fn strict_policy() {
        use NavAction::*;
        use NavState::*;
        assert_eq!(nav_decision(Strict, "https://calendar.google.com/x", false), (Allow, Strict));
        assert_eq!(nav_decision(Strict, "https://accounts.google.com/signin", false), (Allow, Auth));
        assert_eq!(nav_decision(Strict, "https://example.com", false), (External, Strict));
        assert_eq!(nav_decision(Strict, "http://calendar.google.com", false), (External, Strict));
        assert_eq!(nav_decision(Strict, "garbage", false), (External, Strict));
    }

    #[test]
    fn auth_chain_stays_in_pane_over_https() {
        use NavAction::*;
        use NavState::*;
        assert_eq!(nav_decision(Auth, "https://login.microsoftonline.com/x", false), (Allow, Auth));
        assert_eq!(nav_decision(Auth, "https://accounts.google.com/o/saml2", false), (Allow, Auth));
        assert_eq!(nav_decision(Auth, "https://calendar.google.com/", false), (Allow, Strict));
        assert_eq!(nav_decision(Auth, "http://idp.example/", false), (Deny, Auth));
        assert_eq!(nav_decision(Auth, "garbage", false), (Deny, Auth));
    }

    #[test]
    fn expired_chain_is_strict() {
        use NavAction::*;
        use NavState::*;
        assert_eq!(nav_decision(Auth, "https://login.microsoftonline.com/x", true), (External, Strict));
        assert_eq!(nav_decision(Auth, "https://accounts.google.com/x", true), (Allow, Auth));
    }

    #[test]
    fn guard_expires_and_rearms() {
        let t0 = Instant::now();
        let mut g = NavGuard::strict();
        assert_eq!(g.step("https://accounts.google.com/signin", t0).action, NavAction::Allow);
        assert_eq!(g.state(), NavState::Auth);
        // Within the window a foreign IdP is allowed in-pane...
        let s = g.step("https://idp.example/", t0 + Duration::from_secs(60));
        assert_eq!((s.action, s.prev), (NavAction::Allow, NavState::Auth));
        // ...but a chain armed longer than AUTH_MAX no longer is.
        let s = g.step("https://idp.example/", t0 + AUTH_MAX + Duration::from_secs(1));
        assert_eq!(s.action, NavAction::External);
        assert_eq!(g.state(), NavState::Strict);
        // Landing home disarms.
        g.step("https://accounts.google.com/signin", t0 + AUTH_MAX + Duration::from_secs(2));
        let s = g.step("https://calendar.google.com/", t0 + AUTH_MAX + Duration::from_secs(3));
        assert_eq!((s.action, s.prev), (NavAction::Allow, NavState::Auth));
        assert_eq!(g.state(), NavState::Strict);
    }

    #[test]
    fn meet_bounce_only_in_strict_for_rooms() {
        use NavAction::*;
        use NavState::*;
        let room = "https://meet.google.com/abc-defg-hij";
        assert!(should_bounce_meet_external(Strict, Allow, room));
        assert!(!should_bounce_meet_external(Auth, Allow, room));
        assert!(!should_bounce_meet_external(Strict, External, room));
        assert!(!should_bounce_meet_external(Strict, Allow, "https://meet.google.com/"));
    }

    #[test]
    fn permissions() {
        use PanePermission::*;
        assert!(permission_decision(Media, "meet.google.com", true));
        assert!(!permission_decision(Media, "chat.google.com", true));
        assert!(permission_decision(Notifications, "calendar.google.com", true));
        assert!(permission_decision(Notifications, "CHAT.google.com", true));
        assert!(!permission_decision(Notifications, "calendar.google.com", false));
        assert!(!permission_decision(Notifications, "meet.google.com", true));
        assert!(!permission_decision(Other, "meet.google.com", true));
    }

    #[test]
    fn login_wall_markers() {
        assert!(is_login_wall("https://accounts.google.com/signin/rejected?x=disallowed_useragent"));
        assert!(is_login_wall("https://accounts.google.com/v3/signin/DeniedSigninRejected"));
        assert!(!is_login_wall("https://accounts.google.com/signin"));
        assert!(!is_login_wall("https://calendar.google.com/?disallowed_useragent"));
    }

    #[test]
    fn external_schemes_are_limited() {
        assert!(is_openable_externally("https://example.com"));
        assert!(is_openable_externally("mailto:a@b.c"));
        assert!(!is_openable_externally("file:///c:/windows/system32/calc.exe"));
        assert!(!is_openable_externally("ms-msdt:/id"));
        assert!(!is_openable_externally("data:text/html,x"));
    }
}
