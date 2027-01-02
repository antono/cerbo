//! The notification of the desktop about new commits on a remote: one per
//! vault, changed in place, sent by a thread of its own because the desktop
//! may be slow to answer.

use std::sync::mpsc::{Receiver, Sender, channel};

// Nobody reads them on Android.
#[cfg_attr(target_os = "android", allow(dead_code))]
enum Ask {
    Show {
        vault: String,
        title: String,
        text: String,
    },
    Withdraw(String),
}

#[derive(Default)]
pub struct Notifications {
    /// `None` until the first one is shown.
    thread: Option<Sender<Ask>>,
}

impl Notifications {
    pub fn show(&mut self, vault: &str, title: String, text: String) {
        let ask = Ask::Show {
            vault: vault.to_owned(),
            title,
            text,
        };
        let thread = self.thread.get_or_insert_with(|| {
            let (sender, asked) = channel();
            std::thread::Builder::new()
                .name("notifications".into())
                .spawn(move || serve(&asked))
                .expect("the system can start a thread");
            sender
        });
        thread.send(ask).ok();
    }

    pub fn withdraw(&self, vault: &str) {
        if let Some(thread) = &self.thread {
            thread.send(Ask::Withdraw(vault.to_owned())).ok();
        }
    }
}

/// None on Android yet: the window tells about the commits.
#[cfg(target_os = "android")]
fn serve(asked: &Receiver<Ask>) {
    while asked.recv().is_ok() {}
}

#[cfg(not(target_os = "android"))]
fn serve(asked: &Receiver<Ask>) {
    use std::collections::HashMap;

    use notify_rust::{Notification, NotificationHandle};

    // A handle holds the connection that sent its notification: some desktops
    // close a notification when its sender is gone.
    let mut shown: HashMap<String, NotificationHandle> = HashMap::new();
    while let Ok(ask) = asked.recv() {
        match ask {
            Ask::Show { vault, title, text } => {
                if let Some(handle) = shown.get_mut(&vault) {
                    handle.summary(&title).body(&text);
                    if handle.update().is_ok() {
                        continue;
                    }
                    shown.remove(&vault);
                }
                let sent = Notification::new()
                    .appname("Cerbo")
                    .summary(&title)
                    .body(&text)
                    .auto_icon()
                    .show();
                match sent {
                    Ok(handle) => drop(shown.insert(vault, handle)),
                    // The window shows the same, so nobody misses anything.
                    Err(e) => eprintln!("cerbruno: no notification: {e}"),
                }
            }
            Ask::Withdraw(vault) => {
                if let Some(handle) = shown.remove(&vault) {
                    handle.close();
                }
            }
        }
    }
}
