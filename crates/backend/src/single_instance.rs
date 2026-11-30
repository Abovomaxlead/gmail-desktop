//! Single-instance guard (Electron's `requestSingleInstanceLock` +
//! `second-instance`): the first launch owns the app; a later launch (for
//! example the OS invoking us again for a `mailto:` link) hands its argv to the
//! running instance and exits.
//!
//! The first instance listens on an ephemeral `127.0.0.1` port and publishes
//! `port` + a random token in `instance.port` inside the data dir; a second
//! launch connects, presents the token and sends its argv as one JSON line. On
//! Windows a named mutex decides *who is first* atomically (so two simultaneous
//! launches cannot both win); elsewhere the decision is "can I reach a live
//! instance through the port file".
//!
//! Threads: one listener thread per owning instance.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::options::default_data_dir;

const PORT_FILE: &str = "instance.port";
const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// A second launch may race a first launch that has the mutex but has not yet
/// published its port: retry for up to this long.
const FORWARD_RETRIES: u32 = 40;
const FORWARD_RETRY_GAP: Duration = Duration::from_millis(100);
const MAX_ARGV_BYTES: u64 = 64 * 1024;

/// Keeps this process the owner of the app. Dropping it (at exit) releases the
/// lock and stops the listener.
pub struct InstanceGuard {
    stop: Arc<AtomicBool>,
    addr: SocketAddr,
    port_file: PathBuf,
    listener: Option<JoinHandle<()>>,
    #[cfg(windows)]
    _mutex: win::OwnedMutex,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.addr, IO_TIMEOUT); // unblock accept()
        if let Some(handle) = self.listener.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.port_file);
    }
}

/// Becomes the owning instance, or forwards this process's argv to the owner.
///
/// `Some(guard)`: we are first; `on_second(argv)` is called (on the listener
/// thread) for the argv of every later launch. `None`: another instance owns the
/// app and has received our argv — exit now.
pub fn acquire_single_instance(on_second: impl Fn(Vec<String>) + Send + 'static) -> Option<InstanceGuard> {
    acquire_single_instance_in(&default_data_dir(), on_second)
}

/// [`acquire_single_instance`] for an explicit data dir (the port file lives there).
pub fn acquire_single_instance_in(dir: &Path, on_second: impl Fn(Vec<String>) + Send + 'static) -> Option<InstanceGuard> {
    acquire_with(dir, std::env::args().collect(), on_second)
}

pub(crate) fn acquire_with(dir: &Path, argv: Vec<String>, on_second: impl Fn(Vec<String>) + Send + 'static) -> Option<InstanceGuard> {
    if let Err(e) = std::fs::create_dir_all(dir) {
        log::warn!("[instance] cannot create {}: {e}; running without a single-instance lock", dir.display());
    }
    let port_file = dir.join(PORT_FILE);

    #[cfg(windows)]
    let mutex = match win::OwnedMutex::acquire(&mutex_name(dir)) {
        Ok(win::Acquired::First(m)) => m,
        Ok(win::Acquired::AlreadyRunning) => {
            if !forward(&port_file, &argv, FORWARD_RETRIES) {
                log::warn!("[instance] another instance is running but did not answer; exiting");
            }
            return None;
        }
        Err(e) => {
            log::warn!("[instance] cannot create the instance mutex ({e}); falling back to the port file");
            if forward(&port_file, &argv, 1) {
                return None;
            }
            win::OwnedMutex::none()
        }
    };
    #[cfg(not(windows))]
    if forward(&port_file, &argv, 1) {
        return None;
    }

    let token = random_token();
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
        Ok(l) => l,
        Err(e) => {
            log::warn!("[instance] cannot listen for second launches: {e}");
            return None;
        }
    };
    let addr = listener.local_addr().ok()?;
    if let Err(e) = std::fs::write(&port_file, format!("{}\n{token}\n", addr.port())) {
        log::warn!("[instance] cannot publish {}: {e}", port_file.display());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let handle = {
        let stop = stop.clone();
        std::thread::Builder::new()
            .name("gn-single-instance".into())
            .spawn(move || serve(&listener, &token, &stop, &on_second))
            .map_err(|e| log::warn!("[instance] cannot start the listener thread: {e}"))
            .ok()
    };
    Some(InstanceGuard {
        stop,
        addr,
        port_file,
        listener: handle,
        #[cfg(windows)]
        _mutex: mutex,
    })
}

fn serve(listener: &TcpListener, token: &str, stop: &AtomicBool, on_second: &impl Fn(Vec<String>)) {
    for conn in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(mut conn) = conn else { continue };
        match read_request(&mut conn, token) {
            Some(argv) => {
                let _ = conn.write_all(b"ok\n");
                on_second(argv);
            }
            None => {
                let _ = conn.write_all(b"denied\n");
            }
        }
    }
}

/// `<token>\n<json array of strings>\n`; `None` for a wrong token or garbage.
fn read_request(conn: &mut TcpStream, token: &str) -> Option<Vec<String>> {
    conn.set_read_timeout(Some(IO_TIMEOUT)).ok()?;
    conn.set_write_timeout(Some(IO_TIMEOUT)).ok()?;
    let mut reader = BufReader::new(conn.take(MAX_ARGV_BYTES));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    if line.trim_end() != token {
        return None;
    }
    line.clear();
    reader.read_line(&mut line).ok()?;
    serde_json::from_str(line.trim_end()).ok()
}

/// Sends `argv` to the instance published in `port_file`. Retries while the port
/// file is not there yet (the owner is still starting).
fn forward(port_file: &Path, argv: &[String], retries: u32) -> bool {
    for attempt in 0..retries.max(1) {
        if attempt > 0 {
            std::thread::sleep(FORWARD_RETRY_GAP);
        }
        let Ok(published) = std::fs::read_to_string(port_file) else { continue };
        let mut lines = published.lines();
        let (Some(port), Some(token)) = (lines.next().and_then(|p| p.parse::<u16>().ok()), lines.next()) else {
            continue;
        };
        if send(SocketAddr::from((Ipv4Addr::LOCALHOST, port)), token, argv).is_some() {
            return true;
        }
    }
    false
}

fn send(addr: SocketAddr, token: &str, argv: &[String]) -> Option<()> {
    let mut conn = TcpStream::connect_timeout(&addr, IO_TIMEOUT).ok()?;
    conn.set_read_timeout(Some(IO_TIMEOUT)).ok()?;
    conn.set_write_timeout(Some(IO_TIMEOUT)).ok()?;
    writeln!(conn, "{token}\n{}", serde_json::to_string(argv).ok()?).ok()?;
    let mut reply = String::new();
    BufReader::new(conn).read_line(&mut reply).ok()?;
    (reply.trim_end() == "ok").then_some(())
}

fn random_token() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // No OS randomness: fall back to a time-derived token (still unguessable enough
        // for a loopback-only convenience channel that can only open a composer).
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        bytes = t.to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(windows)]
fn mutex_name(dir: &Path) -> String {
    // FNV-1a of the data dir, so two data dirs (tests, side-by-side profiles) don't collide.
    let hash = dir.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("Local\\GmailNativeSingleInstance-{hash:016x}")
}

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::HSTRING;

    pub enum Acquired {
        First(OwnedMutex),
        AlreadyRunning,
    }

    /// A named mutex handle (stored as an integer so the guard stays `Send`).
    pub struct OwnedMutex(isize);

    impl OwnedMutex {
        pub fn none() -> Self {
            Self(0)
        }

        pub fn acquire(name: &str) -> windows::core::Result<Acquired> {
            // SAFETY: plain FFI; the name is a valid NUL-terminated wide string for the call.
            let handle = unsafe { CreateMutexW(None, false, &HSTRING::from(name))? };
            // SAFETY: read immediately after CreateMutexW, before any other API call.
            let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
            if already {
                // SAFETY: `handle` is the valid handle just returned to us.
                let _ = unsafe { CloseHandle(handle) };
                return Ok(Acquired::AlreadyRunning);
            }
            Ok(Acquired::First(Self(handle.0 as isize)))
        }
    }

    impl Drop for OwnedMutex {
        fn drop(&mut self) {
            if self.0 != 0 {
                // SAFETY: the handle was returned by CreateMutexW and is closed exactly once.
                let _ = unsafe { CloseHandle(HANDLE(self.0 as *mut _)) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gn-instance-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_first_instance_owns_the_app_and_receives_later_argv() {
        let dir = temp_dir("first");
        let (tx, rx) = mpsc::channel();
        let tx = parking_lot::Mutex::new(tx);
        let guard = acquire_with(&dir, argv(&["app.exe"]), move |a| tx.lock().send(a).unwrap());
        assert!(guard.is_some());

        let second = acquire_with(&dir, argv(&["app.exe", "mailto:bob@x.com?subject=Hi"]), |_| panic!("never owner"));
        assert!(second.is_none(), "a second launch must hand over and exit");
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), argv(&["app.exe", "mailto:bob@x.com?subject=Hi"]));

        // And again: the owner keeps serving.
        assert!(acquire_with(&dir, argv(&["app.exe", "mailto:c@x.com"]), |_| ()).is_none());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), argv(&["app.exe", "mailto:c@x.com"]));
        drop(guard);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dropping_the_guard_releases_the_app_to_the_next_launch() {
        let dir = temp_dir("release");
        let first = acquire_with(&dir, argv(&["app.exe"]), |_| ()).expect("first instance");
        drop(first);
        assert!(!dir.join(PORT_FILE).exists(), "the port file is removed on exit");
        let again = acquire_with(&dir, argv(&["app.exe"]), |_| ());
        assert!(again.is_some(), "after the owner exited, a new launch becomes the owner");
        drop(again);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_wrong_token_is_denied_and_never_reaches_the_callback() {
        let dir = temp_dir("token");
        let (tx, rx) = mpsc::channel();
        let tx = parking_lot::Mutex::new(tx);
        let guard = acquire_with(&dir, argv(&["app.exe"]), move |a| tx.lock().send(a).unwrap()).unwrap();
        assert!(send(guard.addr, "not-the-token", &argv(&["x"])).is_none());
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        let published = std::fs::read_to_string(dir.join(PORT_FILE)).unwrap();
        let token = published.lines().nth(1).unwrap();
        assert!(send(guard.addr, token, &argv(&["y"])).is_some());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), argv(&["y"]));
        drop(guard);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn different_data_dirs_are_independent_instances() {
        let (a, b) = (temp_dir("indep-a"), temp_dir("indep-b"));
        let first = acquire_with(&a, argv(&["app.exe"]), |_| ());
        let other = acquire_with(&b, argv(&["app.exe"]), |_| ());
        assert!(first.is_some() && other.is_some());
        drop((first, other));
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
    }

    #[test]
    fn tokens_are_random_hex() {
        let (a, b) = (random_token(), random_token());
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
