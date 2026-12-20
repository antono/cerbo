//! `cerbo:` links from the rest of the system (spec `os-link-handler`).
//!
//! The desktop file makes `cerbo-desktop %u` the handler of `cerbo:` URLs.
//! A launch with a link first tries to hand it to a running app over a Unix
//! socket in Cerbo's cache directory ([`hand_off`]); when nothing listens, the
//! app starts and keeps the link until the frontend takes it ([`link_take`]).
//! The running app listens on that socket ([`listen`]), keeps each link it
//! receives the same way and tells the frontend with a `link-open` event
//! (design D2, D3). A launch without a link never touches the socket, so
//! Cerbo still starts a second window when asked to.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The event that tells the frontend a link waits in [`PendingLink`].
pub const EVENT: &str = "link-open";

/// The socket under `cache_dir` (`$XDG_CACHE_HOME/cerbo`).
pub fn socket_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("desktop-links.sock")
}

/// The link the frontend has not opened yet: from the command line, or the
/// last one handed over. A newer link replaces an older one not yet taken.
#[derive(Default)]
pub struct PendingLink(pub Mutex<Option<String>>);

impl PendingLink {
    pub fn new(link: Option<String>) -> Self {
        Self(Mutex::new(link))
    }

    fn set(&self, link: String) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(link);
    }

    fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// Take the link waiting to be opened, if any.
#[tauri::command]
pub fn link_take(state: tauri::State<'_, PendingLink>) -> Option<String> {
    state.take()
}

/// Hand `link` to the app listening under `cache_dir`. True when an app took
/// it; false when none listens (then the caller starts the app itself).
#[cfg(unix)]
pub fn hand_off(cache_dir: &Path, link: &str) -> bool {
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    let Ok(mut stream) = UnixStream::connect(socket_path(cache_dir)) else {
        return false;
    };
    // A link is one line; a newline inside it would split it.
    let line = link.replace(['\r', '\n'], "");
    stream.write_all(format!("{line}\n").as_bytes()).and_then(|()| stream.flush()).is_ok()
}

#[cfg(not(unix))]
pub fn hand_off(_cache_dir: &Path, _link: &str) -> bool {
    false
}

/// Listen under `cache_dir` for links handed over by later launches and call
/// `on_link` with each, on a thread of its own. `Ok(false)` when another app
/// already listens there (it gets the links); a socket file nobody listens on
/// is left by an app that died and is replaced.
#[cfg(unix)]
pub fn listen(cache_dir: &Path, on_link: impl Fn(String) + Send + 'static) -> Result<bool, String> {
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::{UnixListener, UnixStream};
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("{}: {e}", cache_dir.display()))?;
    let path = socket_path(cache_dir);
    if path.exists() {
        if UnixStream::connect(&path).is_ok() {
            return Ok(false);
        }
        std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let listener = UnixListener::bind(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    std::thread::Builder::new()
        .name("link-handler".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_ok() {
                    let link = line.trim();
                    if !link.is_empty() {
                        on_link(link.to_string());
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(true)
}

/// Start listening for the app: keep each link, tell the frontend, and
/// bring the window to the front.
#[cfg(all(unix, desktop))]
pub fn start(app: &tauri::AppHandle, cache_dir: &Path) {
    use tauri::{Emitter, Manager};
    let handle = app.clone();
    let result = listen(cache_dir, move |link| {
        handle.state::<PendingLink>().set(link);
        if let Some(window) = handle.webview_windows().into_values().next() {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        let _ = handle.emit(EVENT, ());
    });
    if let Err(e) = result {
        eprintln!("Warning: cerbo: links from other applications will not reach this window: {e}");
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_running_app_receives_the_link_and_a_second_one_does_not_listen() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!hand_off(dir.path(), "cerbo:///x"), "nothing listens yet");

        let (tx, rx) = mpsc::channel();
        assert!(listen(dir.path(), move |link| tx.send(link).unwrap()).unwrap());
        assert!(!listen(dir.path(), |_| {}).unwrap(), "the first app keeps the socket");

        assert!(hand_off(dir.path(), "cerbo://v/p\n"));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "cerbo://v/p");
    }

    #[test]
    fn a_stale_socket_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        // A socket file left by an app that died: bound, then nobody listens.
        drop(std::os::unix::net::UnixListener::bind(socket_path(dir.path())).unwrap());
        assert!(socket_path(dir.path()).exists());
        assert!(!hand_off(dir.path(), "cerbo:///x"));

        let (tx, rx) = mpsc::channel();
        assert!(listen(dir.path(), move |link| tx.send(link).unwrap()).unwrap());
        assert!(hand_off(dir.path(), "cerbo:///x"));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "cerbo:///x");
    }

    #[test]
    fn a_pending_link_is_taken_once() {
        let pending = PendingLink::new(Some("cerbo:///a".into()));
        pending.set("cerbo:///b".into());
        assert_eq!(pending.take().as_deref(), Some("cerbo:///b"));
        assert_eq!(pending.take(), None);
    }
}
