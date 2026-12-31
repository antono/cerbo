//! `cerbo://` links from the operating system: one running app, and a socket
//! through which a second start hands its link over. A start without a link
//! never touches the socket, so a second window still opens when asked for.

use super::lock;
use crate::{AppEvent, ServiceResult, Services};
use cerbo_core::CerboContext;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn socket_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("desktop-links.sock")
}

/// Hand `link` to an app that already runs, before `Services::start`. `true`:
/// it took the link, so this process has nothing left to do.
pub fn hand_over(ctx: &CerboContext, link: &str) -> ServiceResult<bool> {
    let Ok(mut stream) = UnixStream::connect(socket_path(&ctx.cache_dir)) else { return Ok(false) };
    // A link is one line; a newline inside it would split it.
    let line = link.replace(['\r', '\n'], "");
    Ok(stream.write_all(format!("{line}\n").as_bytes()).and_then(|()| stream.flush()).is_ok())
}

/// The socket this app listens on.
pub(crate) struct Listener {
    path: PathBuf,
    stopped: Arc<AtomicBool>,
}

impl Listener {
    /// `None` when another app already listens there: it gets the links. A
    /// socket file nobody listens on was left by an app that died.
    fn start(cache_dir: &Path, on_link: impl Fn(String) + Send + 'static) -> Result<Option<Self>, String> {
        std::fs::create_dir_all(cache_dir).map_err(|e| format!("{}: {e}", cache_dir.display()))?;
        let path = socket_path(cache_dir);
        let failed = |e: std::io::Error| format!("{}: {e}", path.display());
        if path.exists() {
            if UnixStream::connect(&path).is_ok() {
                return Ok(None);
            }
            std::fs::remove_file(&path).map_err(failed)?;
        }
        let listener = UnixListener::bind(&path).map_err(failed)?;
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopped);
        std::thread::Builder::new()
            .name("cerbo-links".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let mut line = String::new();
                    if BufReader::new(stream).read_line(&mut line).is_ok() && !line.trim().is_empty() {
                        on_link(line.trim().to_string());
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Some(Self { path, stopped }))
    }

    pub fn stop(self) {
        self.stopped.store(true, Ordering::SeqCst);
        // Wake the thread, which waits for a connection.
        let _ = UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Services {
    /// Listen for later starts; a link becomes `AppEvent::LinkArrived`. Done by
    /// `Services::start`; a second call changes nothing.
    pub fn link_listen(&self) -> ServiceResult<()> {
        let mut links = lock(&self.local.links);
        if links.is_none() {
            let sink = Arc::clone(&self.sink);
            *links = Listener::start(&self.context().cache_dir, move |link| sink(AppEvent::LinkArrived(link)))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn ctx(dir: &Path) -> CerboContext {
        CerboContext { config_dir: dir.join("config"), cache_dir: dir.to_path_buf() }
    }

    #[test]
    fn a_running_app_receives_the_link_and_a_second_one_does_not_listen() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        assert!(!hand_over(&ctx, "cerbo:///x").unwrap(), "nothing listens yet");

        let (tx, rx) = mpsc::channel();
        let first = Listener::start(dir.path(), move |link| tx.send(link).unwrap()).unwrap().unwrap();
        assert!(Listener::start(dir.path(), |_| {}).unwrap().is_none(), "the first app keeps the socket");

        assert!(hand_over(&ctx, "cerbo://v/p\n").unwrap());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "cerbo://v/p");

        first.stop();
        assert!(!hand_over(&ctx, "cerbo:///x").unwrap(), "an app that quit takes no links");
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_err());
    }

    #[test]
    fn a_stale_socket_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        drop(UnixListener::bind(socket_path(dir.path())).unwrap());
        assert!(socket_path(dir.path()).exists());
        assert!(!hand_over(&ctx(dir.path()), "cerbo:///x").unwrap());

        let (tx, rx) = mpsc::channel();
        let listener = Listener::start(dir.path(), move |link| tx.send(link).unwrap()).unwrap().unwrap();
        assert!(hand_over(&ctx(dir.path()), "cerbo:///x").unwrap());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "cerbo:///x");
        listener.stop();
    }
}
